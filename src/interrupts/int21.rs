use std::borrow::Cow;

use chrono::{Datelike, Timelike};
use iced_x86::Register;

use super::utils::{pattern_to_fcb, read_asciiz_string, read_dta_template};
use crate::audio::play_sdl_beep;
use crate::cpu::{Cpu, CpuFlags, CpuState};
use crate::disk::{CharDevice, DriveKind, LOCK_VIOLATION, ends_in_separator, parse_drive_prefix};
use crate::diskio;
use crate::disknoise::Access;
use crate::dos_data;
use crate::dos_files;
use crate::file_trouble::{self, Asked};
use crate::hostfs::Stamp;
use crate::video::console_write;

/// A RETF for the case map routine of the country information.
const CASE_MAP_ROUTINE: usize = 0xFF0FF;
/// Volume serial number of drive A:; each drive's is its number more.
pub const VOLUME_SERIAL: u32 = 0x1234_0000;
/// The emulated time AH=2Ch takes, as DOS asking its CLOCK$ driver and
/// working the time out of the tick count does on a 486. Programs count
/// calls to it to time themselves: Duke Nukem 3D's SETUP counts them for a
/// second, and its delay loop's 32-bit arithmetic overflows past about two
/// million, which a call costing nothing reaches at 50000 cycles.
const GET_TIME_NS: u64 = 10_000;

/// What DOS does on entry to INT 21h, but for the calls `handle` leaves
/// out: save the caller's registers on its stack (AX, BX, CX, DX, SI, DI,
/// BP, DS, ES, below the interrupt's return frame) and SS:SP in the running
/// process's PSP (2Eh), where they are when the process a program makes
/// from it ends (`Cpu::terminate`).
fn save_caller(cpu: &mut Cpu) {
    let psp = cpu.current_psp;
    if psp == 0 || cpu.pm() {
        return;
    }
    let (ss, sp) = (cpu.ss(), cpu.sp().wrapping_sub(18));
    let registers = [cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx(), cpu.si(), cpu.di(), cpu.bp(), cpu.ds(), cpu.es()];
    for (i, value) in registers.into_iter().enumerate() {
        let at = ss as u32 * 16 + sp.wrapping_add(2 * i as u16) as u32;
        cpu.bus.guest_write_16(at, value);
    }
    let base = psp as u32 * 16;
    cpu.bus.guest_write_16(base + 0x2E, sp);
    cpu.bus.guest_write_16(base + 0x30, ss);
}

/// End the running process with exit code `code`, of termination type
/// `kind` (0 normal, 1 Ctrl+C), kept for the parent to retrieve (AH=4Dh)
/// or as the ERRORLEVEL. A process a program made returns with the
/// registers its parent saved.
pub(super) fn exit_process(cpu: &mut Cpu, code: u8, kind: u8) {
    if !cpu.started_by_exec(cpu.current_psp) {
        cpu.terminate(code);
    } else if cpu.terminate(code) {
        cpu.bus.log_string("[DOS] Returning to Parent Process");
        cpu.set_ax(code as u16);
        cpu.set_cpu_flag(CpuFlags::CF, false);
    }
    cpu.last_child_exit = (kind as u16) << 8 | code as u16;
}

/// The owner of a block AH=48h or 4Ah gives the running process. Before
/// any program is running (shell), DOS owns it, so that it isn't confused
/// with a free block.
fn block_owner(cpu: &Cpu) -> u16 {
    if cpu.current_psp != 0 { cpu.current_psp } else { crate::mcb::DOS_OWNER }
}

/// Whether `segment` is the environment of the running program in DOS's
/// environment area, where a program started from the shell has it
/// (`dos_data::Layout`). Its MCB names the program but is not in the
/// chain, and the block after it is the first MCB.
fn is_shell_environment(cpu: &mut Cpu, segment: u16) -> bool {
    let environment = cpu.get_physical_addr(cpu.current_psp, 0x2C);
    segment == crate::dos_data::layout(&cpu.bus).environment
        && cpu.bus.read_16(environment) == segment
}

/// The open file (its System File Table entry) handle `handle` of the
/// running process refers to.
pub(super) fn file_of(cpu: &mut Cpu, handle: u16) -> Option<u16> {
    let psp = cpu.current_psp;
    dos_files::sft_of(&mut cpu.bus, psp, handle)
}

/// Who the running code is to the locks of AH=5Ch and kernel32's
/// LockFile: the running process, or in the built-in Windows the Win16
/// task's current PDB, its own or one it switched to with AH=50h, as
/// SHARE sees the PSP KERNEL made current, or the running Win32 process
/// by its id, as VSHARE tells Windows 95's processes apart
/// (disk/locks.rs). A DOS program a Windows program started runs in a
/// PSP of its own.
pub(crate) fn lock_owner(cpu: &Cpu) -> u32 {
    if let Some(task) = crate::win16::current_task(cpu) {
        let own = cpu.bus.win32.win16.tasks[task].psp;
        let pdb = crate::win16::dos::current_pdb(cpu).unwrap_or(own);
        return crate::disk::TASK_OWNER | pdb as u32;
    }
    match crate::win32::running(cpu) {
        Some(process) if cpu.current_psp == cpu.bus.win32.psp => process.id,
        _ => cpu.current_psp as u32,
    }
}

/// Whether a read (`write` false) or a write of `count` bytes at the
/// position of the open file `sft` by the running code reaches bytes
/// another's lock has (`DiskController::io_locked`). With no locks at
/// all it asks nothing more.
fn sft_locked(cpu: &Cpu, sft: u16, count: u32, write: bool) -> bool {
    cpu.bus.disk.has_locks() && cpu.bus.disk.io_locked(sft, lock_owner(cpu), count, write)
}

/// `sft_locked` for handle `handle` of the running process: false for a
/// handle that refers to nothing.
pub(crate) fn handle_locked(cpu: &mut Cpu, handle: u16, count: u32, write: bool) -> bool {
    cpu.bus.disk.has_locks()
        && file_of(cpu, handle).is_some_and(|sft| sft_locked(cpu, sft, count, write))
}

/// A handle of the running process for the file just opened at `sft`.
fn attach(cpu: &mut Cpu, sft: u16) -> Result<u16, u8> {
    let psp = cpu.current_psp;
    dos_files::attach(&mut cpu.bus, psp, sft)
}

/// Return a result the DOS way: AX and CF clear, or the error code in AX
/// and CF set.
fn set_result(cpu: &mut Cpu, result: Result<u16, u8>) {
    match result {
        Ok(ax) => {
            cpu.set_ax(ax);
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }
        Err(code) => {
            cpu.set_ax(code as u16);
            cpu.set_cpu_flag(CpuFlags::CF, true);
        }
    }
}

/// Write `data` to handle `handle` of the running program: a file, the
/// screen, a serial port or the printer. Returns how many bytes were
/// written, or DOS's error code. Kernel32's WriteFile writes so to the
/// DOS handles it has.
pub(crate) fn write_handle(cpu: &mut Cpu, handle: u16, data: &[u8]) -> Result<u16, u8> {
    let sft = file_of(cpu, handle).ok_or(0x06)?;
    if data.is_empty() {
        return Ok(0);
    }
    write_open_file(cpu, handle, sft, data)
}

/// Whether what goes to `handle` shows on the machine's screen: its file
/// is CON, and no redirection of the shell's takes the output.
pub(crate) fn on_screen(cpu: &mut Cpu, handle: u16) -> bool {
    let device = file_of(cpu, handle).and_then(|sft| cpu.bus.disk.handle_device(sft));
    device == Some(CharDevice::Con) && cpu.stdout_capture.is_none()
}

/// Read up to `count` bytes of the open file `sft` (AH=3Fh on a file),
/// charging the drive for them. Kernel32's ReadFile and the C runtime's
/// reads go so to the files they opened, so that `cycles=auto` sees a
/// Windows program load as it sees a DOS one. A read at the file's end
/// reads nothing and doesn't reach the drive. A file that a game fix
/// patches as it is read (`game_fixes::Kind::FileAtRead`) reads patched.
pub(crate) fn read_open_file(cpu: &mut Cpu, sft: u16, count: usize) -> Result<Vec<u8>, u16> {
    if cpu.bus.disk.handle_device(sft) == Some(CharDevice::Pipe) {
        return Ok(crate::win32::dosvm::standard::read(cpu, sft, count).unwrap_or_default());
    }
    let mut bytes = cpu.bus.disk.read_file(sft, count)?;
    if !bytes.is_empty() {
        patch_read(&mut cpu.bus, sft, &mut bytes);
        file_io(cpu, sft, bytes.len() as u32, Some(false));
    }
    Ok(bytes)
}

/// Patch `bytes`, just read from the open file `sft`, as the game fix of
/// `game_fixes::Kind::FileAtRead` for the file does, if there is one and it
/// is on. The first read of a file that could have one, by its name and
/// size, also reads the bytes that the fix compares, and `Bus::read_fixes`
/// keeps the answer. A read whose bytes show that a file found to be the
/// game's was written since checks the file again. A file whose bytes
/// can't be read is tried again at the next read.
fn patch_read(bus: &mut crate::bus::Bus, sft: u16, bytes: &mut [u8]) {
    if !bus.game_fixes {
        return;
    }
    let Some(size) = bus.disk.file_size(sft) else {
        return;
    };
    let Some(path) = crate::game_fixes::read_candidate(size as u64, || bus.disk.open_path(sft))
    else {
        return;
    };
    let (Some(key), Some(end)) = (bus.disk.handle_key(sft), bus.disk.position(sft)) else {
        return;
    };
    let offset = end.saturating_sub(bytes.len() as u64);
    let fix = match bus.read_fixes.get(&(key, size)).copied() {
        Some(fix)
            if fix.is_none_or(|fix| crate::game_fixes::read_unchanged(fix, offset, bytes)) =>
        {
            fix
        }
        _ => {
            let mut failed = false;
            let fix = crate::game_fixes::read_fix(&path, size as usize, |at, buf| {
                let read = read_at(bus, sft, at, buf);
                failed |= !read;
                read
            });
            if failed {
                return;
            }
            bus.read_fixes.insert((key, size), fix);
            if let Some(fix) = fix.filter(|&fix| bus.game_fix_enabled(fix)) {
                bus.log_string(&format!(
                    "[game fix] {}: {} ({}): {} patched as DOS reads it",
                    fix.name, fix.game, fix.reason, path
                ));
            }
            fix
        }
    };
    let Some(fix) = fix.filter(|&fix| bus.game_fix_enabled(fix)) else {
        return;
    };
    // Named at each read it patches: one that `read_fixes` found to be the
    // game's before, while the fix was off or for a program the prompt
    // started before, patches without the check.
    bus.game_fix_applied(fix.name);
    crate::game_fixes::patch_read(fix, offset, bytes);
}

/// Fill `buf` from `at` in the open file `sft`, without moving its position
/// or charging the drive, and say whether that worked.
fn read_at(bus: &mut crate::bus::Bus, sft: u16, at: usize, buf: &mut [u8]) -> bool {
    let Ok(position) = bus.disk.seek_file(sft, 0, 1) else {
        return false;
    };
    let read = bus
        .disk
        .seek_file(sft, at as i64, 0)
        .and_then(|_| bus.disk.read_file(sft, buf.len()));
    let _ = bus.disk.seek_file(sft, position as i64, 0);
    match read {
        Ok(bytes) if bytes.len() == buf.len() => {
            buf.copy_from_slice(&bytes);
            true
        }
        _ => false,
    }
}

/// Read up to `count` bytes of the open file `sft` from `offset`, charging
/// the drive as `read_open_file` does, and leave the file's position where
/// it was: a page of a file mapping, which Windows reads from the file
/// when the page is first touched.
pub(crate) fn read_file_at(
    bus: &mut crate::bus::Bus,
    sft: u16,
    offset: u32,
    count: usize,
) -> Option<Vec<u8>> {
    let position = bus.disk.seek_file(sft, 0, 1).ok()?;
    let read = bus
        .disk
        .seek_file(sft, offset as i64, 0)
        .and_then(|_| bus.disk.read_file(sft, count));
    // Charged while the position is still just past the bytes read, which
    // tells a CD drive where they are (`DiskController::cd_sectors`).
    if let Ok(bytes) = &read {
        bus_file_io(bus, sft, bytes.len() as u32, Some(false));
    }
    let _ = bus.disk.seek_file(sft, position as i64, 0);
    read.ok()
}

/// Write `data` to the open file `sft`, handle `handle` of the running
/// program (AH=40h with bytes to write). Kernel32's WriteFile writes so
/// to the files it opened, which have no handle (0FFFFh).
pub(crate) fn write_open_file(cpu: &mut Cpu, handle: u16, sft: u16, data: &[u8]) -> Result<u16, u8> {
    let count = data.len();
    let device = cpu.bus.disk.handle_device(sft);
    if let Some(n) = device.and_then(CharDevice::com_port)
        && cpu.bus.serial.ports[n].is_some()
    {
        // A serial port: out through its UART.
        for &byte in data {
            cpu.bus.serial_send(n, byte);
        }
        Ok(count as u16)
    } else if device == Some(CharDevice::Pipe) {
        crate::win32::dosvm::standard::write(cpu, sft, data);
        Ok(count as u16)
    } else if device == Some(CharDevice::Prn) {
        // The printer, or nowhere without one.
        for &byte in data {
            cpu.bus.printer_put(byte);
        }
        Ok(count as u16)
    } else if device == Some(CharDevice::Con) {
        // STDOUT/STDERR, or CON opened by name
        for &byte in data {
            if byte == 0x07 {
                play_sdl_beep(&mut cpu.bus);
            }
        }
        let visible: Vec<u8> = data.iter().copied().filter(|&b| b != 0x07).collect();
        // In raw (binary) mode a tab goes out as it is.
        let visible = if cpu.bus.disk.device_raw(sft) {
            Cow::Borrowed(&visible[..])
        } else {
            expand_tabs(cpu, &visible)
        };
        // Handle 2 is standard error on the host's terminal.
        let stderr = handle == 2;
        if let Some(console) = cpu.host_console.as_mut() {
            console.to_stderr = stderr;
        }
        crate::video::print_console(cpu, &visible);
        if let Some(console) = cpu.host_console.as_mut() {
            console.to_stderr = false;
        }
        Ok(count as u16)
    } else {
        match cpu.bus.disk.write_file(sft, data) {
            Ok(written) => {
                file_io(cpu, sft, written as u32, Some(true));
                Ok(written)
            }
            Err(code) => {
                // e.g. 05h on a file opened read-only (CD-ROM)
                match cpu.bus.disk.open_path(sft) {
                    Some(path) => {
                        file_trouble::failed(cpu, Asked::WriteTo, &path, code as u32);
                    }
                    None => cpu.bus.log_string(&format!(
                        "[DOS] Write Handle {:04X} Failed, Error={:02X}",
                        handle, code
                    )),
                }
                Err(code)
            }
        }
    }
}

/// The country information for the USA: m/d/y dates, "$" currency, ","
/// thousands, "." decimals, 12-hour clock, all 34 bytes. AH=38h copies
/// the 24 before the 10 reserved ones, as MS-DOS does, so a program with
/// a 32-byte buffer, as for DOS 2.0's, keeps what follows it.
fn country_info(cpu: &mut Cpu) -> [u8; 34] {
    let mut info = [0u8; 34];
    info[0] = 0; // date format: USA
    info[2] = b'$';
    info[7] = b',';
    info[9] = b'.';
    info[11] = b'-';
    info[13] = b':';
    info[15] = 0; // currency symbol before the value
    info[16] = 2; // decimal digits
    info[17] = 0; // 12-hour clock
    // Case map routine (far pointer): a RETF.
    cpu.bus.write_rom(CASE_MAP_ROUTINE, &[0xCB]);
    let case_map = ((CASE_MAP_ROUTINE - 0xF0000) as u32) | 0xF000_0000;
    info[18..22].copy_from_slice(&case_map.to_le_bytes());
    info[22] = b',';
    info
}

/// The allocation strategy for what EXEC allocates, the child's environment
/// and its program: the running program's (AH=58h), but upper memory first
/// or only where that is linked. On MS-DOS 6.22 and Windows 98 SE the
/// environment goes to upper memory so even when the program is too big
/// for it (fixtures/probe-dos-resident-child). That the fit counts for the
/// program too, and that upper memory only (0040h) is conventional memory
/// where it isn't linked, wasn't tried there.
fn exec_strategy(cpu: &Cpu) -> u16 {
    if cpu.bus.umb.is_some_and(|u| u.linked) {
        cpu.alloc_strategy
    } else {
        cpu.alloc_strategy & 0x3F
    }
}

/// Allocate a block for a child process about to be loaded via EXEC: the
/// largest free one, or `wanted` paragraphs of it when that is less.
/// Returns its first usable paragraph (the new PSP segment).
/// The MCB owner is temporarily set to the placeholder 0xFFFF and must be
/// patched to the child's PSP by the caller once the program is loaded.
/// Returns None if no free memory could be allocated.
///
/// With upper memory linked and a strategy that asks for it, a child that
/// upper memory has `needed` paragraphs for goes there, however much more
/// conventional memory has. One it hasn't goes low, or with upper memory
/// only (40h) nowhere (fixtures/probe-dos-resident-child).
fn find_child_load_segment(cpu: &mut Cpu, wanted: Option<u16>, needed: u16) -> Option<u16> {
    let strategy = exec_strategy(cpu);
    if strategy & 0xC0 != 0 {
        let largest = crate::mcb::largest_free_upper(&mut cpu.bus).map_or(0, |(_, size)| size);
        if largest >= needed && largest > 0 {
            let paras = wanted.map_or(largest, |wanted| wanted.min(largest));
            let only_upper = strategy | 0x40;
            return crate::mcb::alloc_strategy(&mut cpu.bus, 0xFFFF, paras, only_upper).ok();
        }
        if strategy & 0x40 != 0 {
            return None;
        }
    }
    // Walk the chain to find the largest free block.
    let chain = crate::mcb::walk(&mut cpu.bus);
    let free = chain.iter().filter(|(_, m)| m.is_free());
    let largest = free.map(|(_, m)| m.size).max().unwrap_or(0);

    if largest == 0 {
        return None;
    }

    // The whole block, unless the program's header asks for less: DOS
    // gives an EXE file no more than its MAXALLOC paragraphs, and a
    // program that counts on that (Millennia's ECGAME.EXE asks for one)
    // never shrinks its block before starting its own children.
    let paras = wanted.map_or(largest, |wanted| wanted.min(largest));
    let fit = crate::mcb::Fit::from_strategy(strategy);
    crate::mcb::alloc_fit(&mut cpu.bus, 0xFFFF, paras, fit).ok()
}

/// 0-based drive for a DOS drive code where 0 = default, 1 = A:, ...
fn dos_drive_number(cpu: &Cpu, code: u8) -> u8 {
    if code == 0 {
        cpu.bus.disk.get_current_drive()
    } else {
        code - 1
    }
}

/// INT 21h AX=440Dh, generic IOCTL for block devices: BL = drive (0 =
/// default), CX = category and function, DS:DX -> parameter block. Get
/// Device Parameters (0860h) and Get Media ID (0866h) are how programs tell
/// floppies from hard disks; the other functions succeed without doing
/// anything. CD-ROMs are redirector drives, which have no block device.
fn generic_block_ioctl(cpu: &mut Cpu) {
    let drive = dos_drive_number(cpu, cpu.get_reg8(Register::BL));
    let (kind, layout) = match (cpu.bus.disk.drive_kind(drive), cpu.bus.disk.layout(drive)) {
        (Some(DriveKind::CdRom), _) => return set_result(cpu, Err(0x01)), // invalid function
        (Some(kind), Some(layout)) => (kind, layout),
        _ => return set_result(cpu, Err(0x0F)), // invalid drive
    };
    let block = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
    match cpu.cx() {
        0x0860 => {
            // 00: special functions, which the caller sets.
            let device_type = match (kind, layout.sectors_per_track) {
                (DriveKind::Floppy, 8 | 9) if layout.cylinders() <= 40 => 0x00, // 320/360 KB
                (DriveKind::Floppy, 15) => 0x01,                               // 1.2 MB
                (DriveKind::Floppy, 9) => 0x02,                                // 720 KB
                (DriveKind::Floppy, 36) => 0x09,                               // 2.88 MB
                (DriveKind::Floppy, _) => 0x07,                                // 1.44 MB
                _ => 0x05,                                                     // fixed disk
            };
            cpu.bus.guest_write_8(block + 0x01, device_type);
            // 02: bit 0 = not removable, bit 1 = the drive has a change
            // line, which MS-DOS sets for a diskette drive when INT 13h
            // AH=15h says so, as the BIOS here does for every one.
            let attributes = match kind {
                DriveKind::Floppy => 0x0002,
                _ if kind.is_removable() => 0x0000,
                _ => 0x0001,
            };
            cpu.bus.guest_write_16(block + 0x02, attributes);
            cpu.bus.guest_write_16(block + 0x04, layout.cylinders());
            cpu.bus.guest_write_8(block + 0x06, 0); // 06: media type, the drive's own
            // 07: the BPB through its 32-bit sector count, 25 bytes, as
            // MS-DOS copies it ("small" BPB_TYPE in its MSIOCTL.INC).
            // The 6 reserved bytes after it stay as the caller left them:
            // Sierra's setup passes a block of 36 bytes, which ends in
            // the middle of them.
            cpu.bus.guest_write_bytes(block + 0x07, &layout.bpb()[..0x19]);
        }
        0x0866 => {
            cpu.bus.guest_write_16(block, 0); // 00: info level
            let serial = cpu.bus.disk.volume_serial(drive).unwrap_or(VOLUME_SERIAL + drive as u32);
            cpu.bus.guest_write_32(block + 0x02, serial);
            let label = cpu.bus.disk.volume_label(drive).unwrap_or_default();
            let label = if label.is_empty() { "NO NAME".to_string() } else { label };
            // One byte per char: a label read off a disk or set by
            // SetVolumeLabelA can hold bytes above 7Fh.
            let padded = crate::dosstr::to_bytes(&label)
                .into_iter()
                .chain(std::iter::repeat(b' '))
                .take(11);
            let bytes: Vec<u8> = padded.chain(layout.fs_type().iter().copied()).collect();
            cpu.bus.guest_write_bytes(block + 0x06, &bytes);
        }
        _ => {}
    }
    set_result(cpu, Ok(0));
}

/// Disk access through an open file: `bytes` moved (`data` tells a read
/// from a write), or a call that moves none. It takes the time the drive's
/// speed says and makes its noise (see `diskio`); devices take none.
fn file_io(cpu: &mut Cpu, handle: u16, bytes: u32, data: Option<bool>) {
    bus_file_io(&mut cpu.bus, handle, bytes, data);
}

/// `file_io`, for work that has only the bus.
pub(crate) fn bus_file_io(bus: &mut crate::bus::Bus, handle: u16, bytes: u32, data: Option<bool>) {
    let disk = &bus.disk;
    let (Some(drive), None, Some(key)) = (
        disk.handle_drive(handle),
        disk.handle_device(handle),
        disk.handle_key(handle),
    ) else {
        return;
    };
    let access = match data {
        Some(write) => Access::File { write, key },
        None => Access::Other,
    };
    bus.drive_activity(drive, bytes, access);
    if data == Some(false) {
        bus.cd_file_read(drive, handle, bytes);
    }
}

/// A character from the keyboard the way DOS's console driver reads it: an
/// extended key (cursor keys, function keys) comes as 00h, and its scan
/// code on the next read.
fn con_read(cpu: &mut Cpu) -> Option<u8> {
    if let Some(scan) = cpu.con_pending_scan.take() {
        return Some(scan);
    }
    let key = crate::keyboard::take_keystroke(&mut cpu.bus)?;
    if extended_key(key) {
        cpu.con_pending_scan = Some((key >> 8) as u8);
        return Some(0);
    }
    Some(key as u8)
}

/// The entry in DOS's file table of the standard input, if that is a file or
/// a pipe: AH=01h, 06h to 08h, 0Ah and 0Bh read it, as on Windows 98 SE
/// (cases p5 and i1 of fixtures/probe-dos-starts-windows).
fn stdin_file(cpu: &mut Cpu) -> Option<u16> {
    let sft = file_of(cpu, 0)?;
    let device = cpu.bus.disk.handle_device(sft);
    matches!(device, None | Some(CharDevice::Pipe)).then_some(sft)
}

/// A character of the standard input: a file's or a pipe's, or a key
/// (`con_read`). At the file's end it is a key too, which is our choice: on
/// Windows 98 SE AH=08h didn't come back there (case i2). None while there
/// is neither.
fn stdin_read(cpu: &mut Cpu) -> Option<u8> {
    let Some(sft) = stdin_file(cpu) else {
        return con_read(cpu);
    };
    let pipe = cpu.bus.disk.handle_device(sft) == Some(CharDevice::Pipe);
    if pipe && !crate::win32::dosvm::standard::ready(cpu, sft) {
        return None;
    }
    let read = read_open_file(cpu, sft, 1).unwrap_or_default();
    read.first().copied().or_else(|| con_read(cpu))
}

/// Echo what `stdin_read` gave: a file's characters go to the standard
/// output (case p5).
fn stdin_echo(cpu: &mut Cpu, text: &[u8]) {
    if stdin_file(cpu).is_some() {
        stdout_bytes(cpu, text, true);
    } else {
        con_echo(cpu, text);
    }
}

/// Whether the keystroke `key` is an extended key, which the console reads
/// as 00h and then its scan code.
fn extended_key(key: u16) -> bool {
    let (scan, ascii) = ((key >> 8) as u8, key as u8);
    ascii == 0 || (ascii == 0xE0 && scan != 0)
}

/// Write a character to standard output (handle 1) raw, as AH=06h does:
/// to the screen (a bell beeps), or to where the command line redirected
/// it.
fn stdout_char(cpu: &mut Cpu, byte: u8) {
    stdout_bytes(cpu, &[byte], false);
}

/// Write `bytes` to standard output as `stdout_char` does. `cooked`
/// output to the screen has its tabs expanded (`expand_tabs`), as
/// AH=02h's and AH=09h's is; AH=06h's is raw.
fn stdout_bytes(cpu: &mut Cpu, bytes: &[u8], cooked: bool) {
    if let Some(sft) = file_of(cpu, 1).filter(|&sft| cpu.bus.disk.handle_device(sft) != Some(CharDevice::Con)) {
        // A pipe, the printer or a port gets them as from AH=40h.
        let _ = match cpu.bus.disk.handle_device(sft) {
            Some(_) => write_open_file(cpu, 1, sft, bytes),
            None => cpu.bus.disk.write_file(sft, bytes),
        };
        return;
    }
    let text = if cooked { expand_tabs(cpu, bytes) } else { Cow::Borrowed(bytes) };
    let mut rest = &text[..];
    while let Some(bell) = rest.iter().position(|&b| b == 0x07) {
        console_write(cpu, &rest[..bell]);
        play_sdl_beep(&mut cpu.bus);
        rest = &rest[bell + 1..];
    }
    console_write(cpu, rest);
}

/// `bytes` with each tab turned into the spaces up to the next column that
/// is a multiple of eight, at least one, as DOS's console output does it:
/// the BIOS would show the tab's character. The columns count from where
/// the output goes on (`console_column`), and go back to 0 at a carriage
/// return and at the end of the line.
fn expand_tabs<'a>(cpu: &mut Cpu, bytes: &'a [u8]) -> Cow<'a, [u8]> {
    if !bytes.contains(&0x09) {
        return Cow::Borrowed(bytes);
    }
    let (mut col, cols) = crate::video::console_column(cpu);
    let mut out = Vec::with_capacity(bytes.len() + 8);
    for &b in bytes {
        match b {
            0x09 => loop {
                out.push(b' ');
                col = (col + 1) % cols;
                if col.is_multiple_of(8) {
                    break;
                }
            },
            b'\r' => {
                out.push(b);
                col = 0;
            }
            0x08 => {
                out.push(b);
                col = col.saturating_sub(1);
            }
            b'\n' | 0x07 => out.push(b),
            _ => {
                out.push(b);
                col = (col + 1) % cols;
            }
        }
    }
    Cow::Owned(out)
}

/// A line being typed at the keyboard for INT 21h AH=0Ah or a read of
/// CON, which waits for more keys until Enter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConLine {
    /// The buffer of the call it is for (DS, DX): another call starts a
    /// new line.
    buffer: (u16, u16),
    text: Vec<u8>,
}

/// Echo a character read from the console at the cursor, as DOS does.
fn con_echo(cpu: &mut Cpu, text: &[u8]) {
    // The host's terminal echoes what is typed at it itself.
    cpu.screen_only(|cpu| console_write(cpu, text));
}

/// Where `edit_line` takes its characters from, and shows them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    /// The console.
    Console,
    /// The standard input and output (`stdin_read`, `stdin_echo`).
    Standard,
}

impl Input {
    fn read(self, cpu: &mut Cpu) -> Option<u8> {
        match self {
            Input::Console => con_read(cpu),
            Input::Standard => stdin_read(cpu),
        }
    }

    fn echo(self, cpu: &mut Cpu, text: &[u8]) {
        match self {
            Input::Console => con_echo(cpu, text),
            Input::Standard => stdin_echo(cpu, text),
        }
    }
}

/// Edit a line from the keyboard as DOS's console does, for AH=0Ah and
/// reads of CON: typed characters are echoed while fewer than `max` are
/// there (a beep past that), Backspace takes one back, and Esc starts the
/// line again after a backslash. The line once Enter is pressed; None
/// while it waits for keys (`hle_wait`), the line so far kept for the call
/// that goes on, which has the same `buffer` (the caller's DS:DX).
fn edit_line(
    cpu: &mut Cpu,
    max: usize,
    buffer: (u16, u16),
    input: Input,
) -> Option<Vec<u8>> {
    let mut line = cpu.con_line.take().filter(|l| l.buffer == buffer).unwrap_or(ConLine { buffer, text: Vec::new() });
    // The keys typed so far, as many as a BIOS buffer holds at a time. A
    // file's line is all there, and keeps its tabs.
    let file = input == Input::Standard && stdin_file(cpu).is_some();
    for _ in 0..if file { usize::MAX } else { BIOS_KEYS } {
        let Some(c) = input.read(cpu) else { break };
        match c {
            0x0D => return Some(line.text),
            0x08 => {
                if line.text.pop().is_some() {
                    input.echo(cpu, b"\x08 \x08");
                }
            }
            0x1B => {
                input.echo(cpu, b"\\\r\n");
                line.text.clear();
            }
            // An extended key: its scan code comes next, and neither is typed.
            0x00 => {
                input.read(cpu);
            }
            _ if c < 0x20 && !(file && c == 0x09) => {}
            _ if line.text.len() < max => {
                line.text.push(c);
                input.echo(cpu, &[c]);
            }
            _ => play_sdl_beep(&mut cpu.bus),
        }
    }
    cpu.con_line = Some(line);
    cpu.key_wait();
    None
}

/// Read at most `count` bytes from the console as a read of CON does: a
/// line at a time, typed and edited at the keyboard until Enter, and
/// handed out with its CR LF over as many reads as it takes. The end of
/// the host's standard input (`rust-dos run`) is the end of the file: no
/// bytes. None while it waits for keys (`edit_line`, with `buffer`).
/// Kernel32's ReadFile and ReadConsoleA and the built-in Windows's C
/// runtime read the console so too.
pub(crate) fn read_console(cpu: &mut Cpu, count: usize, buffer: (u16, u16)) -> Option<Vec<u8>> {
    if cpu.con_pending.is_empty() && count > 0 {
        if cpu.host_console.as_ref().is_some_and(|c| c.input_ended)
            && crate::keyboard::peek_keystroke(&mut cpu.bus).is_none()
        {
            return Some(Vec::new());
        }
        let line = edit_line(cpu, 127, buffer, Input::Console)?;
        con_echo(cpu, b"\r\n");
        cpu.con_pending.extend(line);
        cpu.con_pending.extend([0x0D, 0x0A]);
    }
    Some(cpu.con_pending.drain(..count.min(cpu.con_pending.len())).collect())
}

/// The keystrokes a BIOS keyboard buffer holds: what a call reading the
/// console takes at most before it waits again.
const BIOS_KEYS: usize = 16;

/// The file an open of `filename` with the access `mode` gets, another for
/// the wrong board's Glide overlay, unless it is opened to write. None
/// while the call waits for the player to choose.
fn glide_file(cpu: &mut Cpu, filename: String, mode: u8) -> Option<String> {
    use crate::voodoo::overlay::{Opening, opening};
    if mode & 7 != 0 {
        return Some(filename);
    }
    match opening(cpu, &filename) {
        Opening::Given => Some(filename),
        Opening::Instead(file) => Some(file),
        Opening::Waits => None,
    }
}

pub fn handle(cpu: &mut Cpu) {
    let ah = cpu.get_ah();
    dos_data::enter_dos(cpu);
    // The screen a console function writes is there before it takes a key
    // or writes anything, as it runs again from the start after a fault.
    if writes_console(cpu, ah) && !crate::video::console_ready(cpu) {
        return;
    }
    // Ctrl+C typed: the program's Ctrl+C handler before the call. The
    // keyboard comes first, two reads of the BIOS data in the usual case
    // of no key, as the function's test may look up a handle's file.
    if break_waits(cpu) && checks_break(cpu, ah) {
        crate::keyboard::take_keystroke(&mut cpu.bus);
        dos_data::leave_dos(cpu);
        call_break_handler(cpu);
        return;
    }
    // These DOS runs on the caller's stack, without saving anything.
    if !matches!(ah, 0x33 | 0x50 | 0x51 | 0x62 | 0x64) {
        save_caller(cpu);
    }
    dispatch(cpu, ah);
    // The warnings about host folders the call couldn't list: a search's,
    // and those of an open, an FCB search or a long name call that looked
    // a path up through one.
    cpu.bus.log_listing_notes();
    // Remember the error of a failed handle or file call for AH=59h. The
    // calls in this range that don't report through CF leave it as the
    // caller had it.
    let reports_cf = !matches!(ah, 0x4C | 0x4D | 0x50 | 0x51 | 0x54 | 0x55 | 0x59 | 0x62);
    let reports_cf = reports_cf && (0x39..=0x6C).contains(&ah);
    if reports_cf && !cpu.hle_retry && cpu.get_cpu_flag(CpuFlags::CF) {
        cpu.last_dos_error = cpu.ax();
    }
    dos_data::leave_dos(cpu);
}

/// Whether DOS looks for Ctrl+C on entry to function AH, as MS-DOS does:
/// in the character I/O functions (01h to 0Ch but the direct console
/// I/O, 06h and 07h, which 0Ch can run too) and the reads and writes of
/// the console in cooked mode always, and in the others while BREAK is on
/// (AX=3301h), but for those DOS answers on the caller's stack.
fn checks_break(cpu: &mut Cpu, ah: u8) -> bool {
    let flag = dos_data::address(dos_data::BREAK_FLAG) as u32;
    let break_on = |cpu: &mut Cpu| cpu.bus.guest_read_8(flag) & 1 != 0;
    match ah {
        0x01..=0x05 | 0x08..=0x0B => true,
        0x0C => !matches!(cpu.get_al(), 0x06 | 0x07),
        0x00 | 0x06 | 0x07 | 0x33 | 0x50 | 0x51 | 0x62 | 0x64 => false,
        0x3F | 0x40 => {
            break_on(cpu)
                || file_of(cpu, cpu.bx()).is_some_and(|sft| {
                    cpu.bus.disk.handle_device(sft) == Some(CharDevice::Con)
                        && !cpu.bus.disk.device_raw(sft)
                })
        }
        _ => break_on(cpu),
    }
}

/// Whether a Ctrl+C (03h) or Ctrl+Break (0000h) is the next key the
/// console reads, as DOS's check reads the console's next character and
/// leaves any other, for a program running in real or virtual-8086 mode:
/// Windows' virtual machines have their own check, and the shell takes
/// its Ctrl+C itself.
fn break_waits(cpu: &mut Cpu) -> bool {
    if cpu.current_psp == 0
        || cpu.pm()
        || cpu.bus.guest_paging.is_some()
        || cpu.con_pending_scan.is_some()
    {
        return false;
    }
    crate::keyboard::peek_keystroke(&mut cpu.bus)
        .is_some_and(|key| key & 0xFF == 0x03 || key == 0x0000)
}

/// Run the program's Ctrl+C handler (INT 23h) as MS-DOS does when it finds
/// one typed: echo `^C`, keep the caller's SP (SDA+12h), and call the
/// handler with the caller's registers, its return frame to DOS
/// (`bios::BREAK_RETURN`) under the caller's own. The service returns
/// into the handler: the frame on top is the one its IRET takes.
fn call_break_handler(cpu: &mut Cpu) {
    cpu.screen_only(|cpu| console_write(cpu, b"^C\r\n"));
    cpu.con_line = None;
    let sp = cpu.sp();
    let at = dos_data::address(dos_data::SDA_BREAK_SP) as u32;
    cpu.bus.guest_write_16(at, sp);
    let flags = cpu
        .read_u16(crate::cpu::Seg::SS, sp.wrapping_add(4) as u32)
        .unwrap_or(0x0202);
    cpu.push(flags);
    cpu.push(0xF000);
    cpu.push(crate::bios::BREAK_RETURN);
    let handler = cpu.bus.guest_read_32(0x23 * 4);
    let entry = (CpuFlags::IF | CpuFlags::TF).bits() as u16;
    cpu.push(flags & !entry);
    cpu.push((handler >> 16) as u16);
    cpu.push(handler as u16);
}

/// Whether MS-DOS turns interrupts on before it runs function `ah`. It
/// doesn't for five of those that fixtures/probe-dos-int21-interrupts
/// tried, nor for functions it doesn't have: the last is 6Ch on MS-DOS
/// 6.22 and 73h on Windows 98 SE's DOS. The functions that the probe
/// didn't try are taken to be like the most of them.
pub fn runs_with_interrupts_on(ah: u8, version: crate::config::DosVersion) -> bool {
    let last = if version.at_least(7, 0) { 0x73 } else { 0x6C };
    ah <= last && !matches!(ah, 0x33 | 0x50 | 0x51 | 0x62 | 0x64)
}

/// DOS back from the Ctrl+C handler `call_break_handler` called. With an
/// IRET, or a RETF and CF clear, the call it interrupted runs again from
/// DOS's entry, with the registers the handler left; a RETF with CF set
/// ends the program, as Ctrl+C does (termination type 1, AH=4Dh's AH).
pub fn break_return(cpu: &mut Cpu) {
    let at = dos_data::address(dos_data::SDA_BREAK_SP) as u32;
    let sp = cpu.bus.guest_read_16(at);
    if cpu.sp() == sp.wrapping_sub(2) {
        // A RETF: the flags it left on the stack.
        cpu.pop();
        if cpu.get_cpu_flag(CpuFlags::CF) {
            dos_data::enter_dos(cpu);
            exit_process(cpu, 0, 1);
            dos_data::leave_dos(cpu);
            crate::interrupts::return_from_hle(cpu, 0x21);
            return;
        }
    }
    cpu.set_cs(0xF000);
    cpu.set_ip(crate::bios::hle_trap(0x21));
}

/// Whether the function AH writes to the screen: the console functions
/// that echo or write, and reads and writes of the console by handle.
fn writes_console(cpu: &mut Cpu, ah: u8) -> bool {
    match ah {
        0x01 | 0x02 | 0x09 | 0x0A | 0x0C => true,
        0x06 => cpu.get_dl() != 0xFF,
        0x3F | 0x40 => {
            let handle = cpu.bx();
            file_of(cpu, handle).is_some_and(|sft| cpu.bus.disk.handle_device(sft) == Some(CharDevice::Con))
        }
        _ => false,
    }
}

/// The device information word of AX=4400h for the device `device` open
/// at `sft`, with bit 5 set in raw (binary) mode.
fn device_word(cpu: &Cpu, sft: u16, device: CharDevice) -> u16 {
    if device == CharDevice::Pipe {
        return crate::win32::dosvm::standard::device_word(cpu, sft);
    }
    let raw = if cpu.bus.disk.device_raw(sft) {
        0x20
    } else {
        0
    };
    dos_files::device_info(device, sft) | raw
}

/// The drive number (0=A) of the open file `sft`.
fn file_drive(cpu: &Cpu, sft: u16) -> u16 {
    let disk = &cpu.bus.disk;
    disk.handle_drive(sft).unwrap_or(disk.get_current_drive()) as u16
}

/// The word AX=4400h gives for what is open at `sft`: a device's
/// (`device_word`), or a file's drive with bit 6, not written, which
/// nothing tracks yet.
fn handle_info(cpu: &Cpu, sft: u16, device: Option<CharDevice>) -> u16 {
    match device {
        Some(device) => device_word(cpu, sft, device),
        None => 0x0040 | file_drive(cpu, sft),
    }
}

/// Whether the open file `sft` is ready for output or input, and for input
/// the next character (AX=4406h and 4407h).
///
/// MS-DOS reads a byte of a file and puts the position back, so a file is
/// ready until its end, and a handle open for writing only has nothing to
/// read. The console's status is the keyboard's: the rest of a line a
/// cooked read took isn't in it, and an extended key shows as the 00h a
/// read gets first. Once the host's input has ended (`rust-dos run`) the
/// console is ready, so that a program that polls it goes on to read the
/// end of the file. NUL's driver is never busy, and a serial port answers
/// from its status registers as the AUX driver does from INT 14h, needing
/// DSR, with the character that came. AUX, which goes nowhere here, is
/// what a port with nothing on it is, not ready.
fn io_status(cpu: &mut Cpu, sft: u16, device: Option<CharDevice>, output: bool) -> (bool, u8) {
    match device {
        None if output => (true, 0),
        None if cpu.bus.disk.access_mode(sft) == Some(1) => (false, 0x1A),
        None => {
            let at = cpu.bus.disk.position(sft).unwrap_or(0);
            let next = read_open_file(cpu, sft, 1).ok();
            let _ = cpu.bus.disk.seek_file(sft, at as i64, 0);
            match next.and_then(|bytes| bytes.first().copied()) {
                Some(byte) => (true, byte),
                None => (false, 0x1A),
            }
        }
        Some(CharDevice::Con | CharDevice::Pipe) if output => (true, 0),
        Some(CharDevice::Pipe) => (crate::win32::dosvm::standard::ready(cpu, sft), 0),
        Some(CharDevice::Con) => {
            let key = crate::keyboard::peek_keystroke(&mut cpu.bus);
            let key = key.map(|key| if extended_key(key) { 0 } else { key as u8 });
            match cpu.con_pending_scan.or(key) {
                Some(next) => (true, next),
                None if cpu.host_console.as_ref().is_some_and(|c| c.input_ended) => (true, 0x1A),
                None => (false, 0),
            }
        }
        Some(CharDevice::Nul)
            if cpu
                .bus
                .disk
                .sft_entry(sft)
                .is_some_and(|entry| entry.name.starts_with(b"NUL ")) =>
        {
            (true, 0)
        }
        Some(device) => {
            let port = device.com_port();
            let status = port.and_then(|n| cpu.bus.serial_status(n));
            let (lsr, msr) = status.unwrap_or((0, 0));
            let line = if output { 0x20 } else { 0x01 };
            let ready = lsr & line != 0 && msr & 0x20 != 0;
            let next = port.filter(|_| ready && !output).and_then(|n| cpu.bus.serial_next(n));
            (ready, next.unwrap_or(0))
        }
    }
}

pub(super) fn dispatch(cpu: &mut Cpu, ah: u8) {
    match ah {
        // AH = 0Eh: Select Default Drive
        0x0E => {
            let drive = cpu.get_dl();
            // set_current_drive returns total logical drives (26)
            let logical_drives = cpu.bus.disk.set_current_drive(drive);
            cpu.set_reg8(Register::AL, logical_drives);
        }

        // AH = 00h: Terminate Program (Legacy Method)
        0x00 => {
            cpu.bus
                .log_string("[DOS] Program Terminated (Legacy INT 20h/21h AH=00).");
            if cpu.terminate(0) {
                cpu.bus
                    .log_string("[DOS] AH=00: Returning to Parent Process");
            }
        }

        // AH=11h (Find First FCB) / AH=12h (Find Next FCB)
        0x11 | 0x12 => super::fcb::find(cpu, ah == 0x11),

        // The FCB file functions of DOS 1, see fcb.rs.
        0x0F | 0x16 => super::fcb::open(cpu, ah == 0x16),
        0x10 => super::fcb::close(cpu),
        0x13 => super::fcb::delete(cpu),
        0x14 | 0x15 => super::fcb::sequential(cpu, ah == 0x15),
        0x17 => super::fcb::rename(cpu),
        0x21 | 0x22 => super::fcb::random(cpu, ah == 0x22),
        0x23 => super::fcb::file_size(cpu),
        0x24 => super::fcb::set_random(cpu),
        0x27 | 0x28 => super::fcb::random_block(cpu, ah == 0x28),

        // AH=1Bh: Allocation info for the default drive; AH=1Ch: for drive DL
        // (0=default, 1=A). Returns AL=sectors per cluster, CX=bytes per
        // sector, DX=total clusters and DS:BX -> media ID byte.
        0x1B | 0x1C => {
            let dl = if ah == 0x1B { 0 } else { cpu.get_dl() };
            let drive = dos_drive_number(cpu, dl);
            match cpu.bus.disk.drive_geometry(drive) {
                Some((spc, bps, total)) => {
                    cpu.set_reg8(Register::AL, spc as u8);
                    cpu.set_cx(bps);
                    cpu.set_dx(total);
                    let media = cpu.bus.disk.media_descriptor(drive);
                    cpu.bus.guest_write_8(dos_data::address(dos_data::MEDIA_ID) as u32, media);
                    cpu.set_ds(dos_data::SEGMENT);
                    cpu.set_bx(dos_data::MEDIA_ID);
                }
                None => cpu.set_reg8(Register::AL, 0xFF), // Invalid drive
            }
        }

        // AH=1Fh: DPB of the default drive; AH=32h: DPB of drive DL
        // (0=default, 1=A). DS:BX -> DPB with AL=00h, or AL=FFh for invalid
        // drives and CD-ROMs (redirector drives have no DPB).
        0x1F | 0x32 => {
            let dl = if ah == 0x1F { 0 } else { cpu.get_dl() };
            let drive = dos_drive_number(cpu, dl);
            match cpu.bus.disk.drive_kind(drive) {
                Some(kind) if kind != DriveKind::CdRom => {
                    cpu.set_reg8(Register::AL, 0x00);
                    cpu.set_ds(dos_data::SEGMENT);
                    cpu.set_bx(dos_data::dpb(drive));
                }
                _ => cpu.set_reg8(Register::AL, 0xFF),
            }
        }

        // AH = 02h: Output Character (DL = Char)
        0x02 => {
            let char_byte = cpu.get_dl();
            stdout_bytes(cpu, &[char_byte], true);
            cpu.set_reg8(Register::AL, char_byte);
        }

        // AH = 05h: Printer Output (DL = Char)
        0x05 => {
            let byte = cpu.get_dl();
            cpu.bus.printer_put(byte);
        }

        // AH = 06h: Direct Console I/O
        0x06 => {
            let dl = cpu.get_reg8(Register::DL);

            if dl == 0xFF {
                // --- INPUT (Non-Blocking) ---
                if let Some(ascii) = stdin_read(cpu) {
                    // Key Available: Return ASCII and Clear Zero Flag
                    cpu.set_reg8(Register::AL, ascii);
                    cpu.set_zflag(false);
                } else {
                    // No Key: Return 0 and Set Zero Flag
                    cpu.set_reg8(Register::AL, 0x00);
                    cpu.set_zflag(true);
                    // A loop polling here waits, as one on INT 16h AH=01h
                    // does: the idle proof may skip its passes.
                    cpu.bus.observe.polled = true;
                }
            } else {
                // --- OUTPUT ---
                // Write character in DL to screen
                stdout_char(cpu, dl);
                // AL is officially undefined on output, but we leave it alone.
            }
        }

        // AH = 01h: Read Character from Standard Input With Echo
        // Blocks until a key is available. Returns AL = ASCII, echoes to STDOUT.
        // If AL == 0 on return, the next call will return the scan code for
        // extended keys (arrows/function keys).
        0x01 => {
            let pending = cpu.con_pending_scan.is_some();
            let from_file = stdin_file(cpu).is_some();
            if let Some(ascii) = stdin_read(cpu) {
                cpu.set_reg8(Register::AL, ascii);
                if from_file {
                    stdin_echo(cpu, &[ascii]);
                } else if ascii != 0 && !pending {
                    // Echoed as AH=02h writes it, a tab as spaces.
                    let echo = [ascii];
                    let echo = expand_tabs(cpu, &echo);
                    console_write(cpu, &echo);
                }
            } else {
                cpu.key_wait();
            }
        }

        // AH = 07h: Direct Console Input Without Echo
        0x07 => {
            if let Some(ascii) = stdin_read(cpu) {
                cpu.set_reg8(Register::AL, ascii);
            } else {
                cpu.key_wait();
            }
        }

        // AH = 08h: Direct Console Input Without Echo (checks Ctrl-Break).
        // Functionally identical to AH=07h for us; we don't model Ctrl-Break.
        0x08 => {
            if let Some(ascii) = stdin_read(cpu) {
                cpu.set_reg8(Register::AL, ascii);
            } else {
                cpu.key_wait();
            }
        }

        // AH = 0Ah: Buffered Keyboard Input into DS:DX: at most (its first
        // byte) - 1 characters, their count at DS:DX+1, and the line with
        // its CR from DS:DX+2. Only the CR is echoed at the end.
        0x0A => {
            let buffer = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
            let max = cpu.bus.guest_read_8(buffer) as usize;
            let key = (cpu.ds(), cpu.dx());
            if max > 0
                && cpu.bus.guest_probe(buffer, max + 2, true)
                && let Some(line) = edit_line(cpu, max - 1, key, Input::Standard)
            {
                stdin_echo(cpu, b"\r");
                cpu.bus.guest_write_8(buffer + 1, line.len() as u8);
                cpu.bus.guest_write_bytes(buffer + 2, &line);
                cpu.bus.guest_write_8(buffer + 2 + line.len() as u32, 0x0D);
            }
        }

        // AH = 0Bh: Check Standard Input Status
        // Returns AL = 0xFF if a character is ready, 0x00 if not.
        0x0B => {
            let file = stdin_file(cpu);
            let waits = match file {
                // As a file's (case i2), a pipe's end has no character, which
                // is our choice.
                Some(sft) if crate::win32::dosvm::standard::ended(cpu, sft) => true,
                Some(sft) => {
                    let device = cpu.bus.disk.handle_device(sft);
                    !io_status(cpu, sft, device, false).0
                }
                None => {
                    crate::keyboard::peek_keystroke(&mut cpu.bus).is_none()
                        && cpu.con_pending_scan.is_none()
                }
            };
            if waits {
                cpu.set_reg8(Register::AL, 0x00);
                cpu.bus.observe.polled = true;
            } else {
                cpu.set_reg8(Register::AL, 0xFF);
            }
        }

        // AH = 09h: Print String (Ends in '$')
        0x09 => {
            let mut text = Vec::new();
            let mut offset = cpu.dx();
            loop {
                let at = cpu.get_physical_addr(cpu.ds(), offset) as u32;
                let char_byte = cpu.bus.guest_read_8(at);
                if char_byte == b'$' || cpu.bus.guest_faulted() || text.len() == 0x10000 {
                    break;
                }
                text.push(char_byte);
                offset = offset.wrapping_add(1);
            }
            if !cpu.bus.guest_faulted() {
                stdout_bytes(cpu, &text, true);
            }
        }

        // AH = 0Ch: Clear Keyboard Buffer and Invoke Keyboard Function
        // AL = Function to execute after clearing (1, 6, 7, 8, 0xA)
        0x0C => {
            let next_fn = cpu.get_al();

            crate::keyboard::clear_keystrokes(&mut cpu.bus);
            cpu.con_pending_scan = None;
            cpu.con_pending.clear();

            match next_fn {
                0x01 | 0x06 | 0x07 | 0x08 | 0x0A => {
                    // Set AH to the next function and recurse
                    cpu.set_reg8(Register::AH, next_fn);
                    handle(cpu);
                }
                _ => {
                    // If AL is 0 or invalid, just return after clearing
                    cpu.set_reg8(Register::AL, 0);
                }
            }
        }

        // AH=19h: Get Current Default Drive
        0x19 => {
            // Return Default Drive (0=A, 1=B, 2=C)
            let drive = cpu.bus.disk.get_current_drive();
            cpu.set_reg8(Register::AL, drive);
        }

        // AH=1Ah: Set Disk Transfer Area (DTA) Address
        0x1A => {
            let ds = cpu.ds();
            let dx = cpu.get_reg16(Register::DX);
            cpu.bus.dta_segment = ds;
            cpu.bus.dta_offset = dx;
        }

        // AH = 29h: Parse Filename
        // AH = 29h: Parse a file name at DS:SI into the FCB at ES:DI.
        0x29 => super::fcb::parse_filename(cpu),

        // AH = 25h: Set Interrupt Vector
        0x25 => {
            // The vector table of the caller's machine.
            let vector = cpu.get_al() as u32 * 4;
            let (new_off, new_seg) = (cpu.dx(), cpu.ds());
            cpu.bus.guest_write_16(vector, new_off);
            cpu.bus.guest_write_16(vector + 2, new_seg);
        }

        // AH = 4Bh: Load and Execute Program (EXEC)
        0x4B => {
            let mode = cpu.get_al();
            let name_addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, name_addr);

            // Helpers that a game fix answers without running them
            // (`game_fixes`: MicroProse's DSWAP.EXE and PLAYER.EXE).
            if mode == 0x00 && cpu.bus.game_fixes {
                let bus = &cpu.bus;
                let skip = crate::game_fixes::skip_at_exec(
                    &filename,
                    |path| bus.disk.is_file(path),
                    |fix| bus.game_fix_enabled(fix),
                );
                if let Some((fix, exit_code)) = skip {
                    cpu.bus.log_string(&format!(
                        "[game fix] {}: {} ({}): EXEC of {} skipped, exit={:02X}",
                        fix.name, fix.game, fix.reason, filename, exit_code
                    ));
                    cpu.bus.game_fix_applied(fix.name);
                    cpu.last_child_exit = exit_code as u16;
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                    cpu.set_reg16(Register::AX, 0x0000);
                    return;
                }
            }

            cpu.bus.log_string(&format!(
                "[DOS] EXEC AH=4B Name='{}' AL={:02X}",
                filename, mode
            ));

            if mode == 0x00 || mode == 0x01 {
                // Load and Execute (AL=00h), or load for a debugger to run
                // (AL=01h). ES:BX points to Parameter Block
                // Offset 00: Segment of environment (word)
                // Offset 02: Pointer to command line (dword) -> Write to PSP 80h
                // Offset 06: Pointer to FCB 1 (dword) -> Write to PSP 5Ch
                // Offset 0A: Pointer to FCB 2 (dword) -> Write to PSP 6Ch

                let param_block = cpu.bx(); // Offset in ES
                let param_seg = cpu.es();
                let param_phys = cpu.get_physical_addr(param_seg, param_block) as u32;

                // Read Environment Segment
                let env_seg = cpu.bus.guest_read_16(param_phys);

                // Read Command Line Pointer
                let cmd_off = cpu.bus.guest_read_16(param_phys + 2);
                let cmd_seg = cpu.bus.guest_read_16(param_phys + 4);

                // Read Enviroment Block
                // If EnvSeg is 0, we should inherit from parent (which means reading *current* PSP's env).
                // If non-zero, read until double-null.

                let actual_env_seg = if env_seg == 0 {
                    // Inherit from current PSP
                    // PSP Offset 0x2C contains the env segment
                    let current_psp = cpu.current_psp;
                    if current_psp == 0 {
                        // Startup case: No parent. Use 0.
                        0
                    } else {
                        let env_ptr = cpu.get_physical_addr(current_psp, 0x2C) as u32;
                        cpu.bus.guest_read_16(env_ptr)
                    }
                } else {
                    env_seg
                };

                let mut env_block = Vec::new();

                if actual_env_seg != 0 {
                    let mut env_phys = cpu.get_physical_addr(actual_env_seg, 0) as u32;
                    loop {
                        let b = cpu.bus.guest_read_8(env_phys);
                        env_block.push(b);
                        env_phys += 1;

                        // Check for Double Null termination
                        if env_block.len() >= 2 {
                            let last = env_block[env_block.len() - 1];
                            let prev = env_block[env_block.len() - 2];
                            if last == 0 && prev == 0 {
                                break;
                            }
                        }
                        // Safety cap
                        if env_block.len() > 32768 {
                            break;
                        }
                    }
                } else {
                    // Start from scratch if 0 (Top level process)
                    let default_env = b"PATH=C:\\\0COMSPEC=COMMAND.COM\0\0";
                    for &b in default_env {
                        env_block.push(b);
                    }
                }

                // Read Command Line Content BEFORE we nuke RAM
                let cmd_phys = cpu.get_physical_addr(cmd_seg, cmd_off) as u32;
                let mut cmd_tail = Vec::new();

                // Command tail format: [LEN][String...][CR]
                let len = cpu.bus.guest_read_8(cmd_phys);
                for i in 0..len {
                    cmd_tail.push(cpu.bus.guest_read_8(cmd_phys + 1 + i as u32));
                }

                // DOS copies all of the 128 bytes that a tail can have.
                let mut tail = [0u8; 0x80];
                cpu.bus.guest_read_bytes(cmd_phys, &mut tail);

                // The two FCBs of the parameter block (at +06h and +0Ah).
                let mut fcbs = [[0u8; 16]; 2];
                for (i, fcb) in fcbs.iter_mut().enumerate() {
                    let pointer = param_phys + 6 + 4 * i as u32;
                    let (off, seg) = (cpu.bus.guest_read_16(pointer), cpu.bus.guest_read_16(pointer + 2));
                    cpu.bus.guest_read_bytes(cpu.get_physical_addr(seg, off) as u32, fcb);
                }
                // A page of what the call hands DOS isn't there: it runs
                // again once it is, and nothing is done before.
                if cpu.bus.guest_faulted() {
                    return;
                }

                let cmd_str = String::from_utf8_lossy(&cmd_tail);
                cpu.bus
                    .log_string(&format!("[DEBUG] EXEC CmdLine: '{}'", cmd_str));

                // The environment ends with a double NUL; the program path
                // goes after it (below, once the program is known).
                if env_block.len() < 2
                    || env_block[env_block.len() - 1] != 0
                    || env_block[env_block.len() - 2] != 0
                {
                    env_block.push(0);
                    if env_block.len() == 1 || env_block[env_block.len() - 2] != 0 {
                        env_block.push(0);
                    }
                }

                // COMMAND.COM, wherever a program looks for it (the COMSPEC,
                // or C:\COMMAND.COM where there is none), is ours on Z:.
                let is_command_com = filename
                    .rsplit(['\\', '/', ':'])
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case("COMMAND.COM"));
                let target_filename = if is_command_com { "Z:\\COMMAND.COM".to_string() } else { filename.clone() };

                // DOS 3.0+ puts a word count of 1 and the program's fully
                // qualified path after the environment. Programs find their
                // own directory with it, and DOS extenders their EXE file.
                env_block.extend_from_slice(&[0x01, 0x00]);
                env_block.extend_from_slice(cpu.program_path(&target_filename).as_bytes());
                env_block.push(0);

                // The child's environment gets a memory block of its own,
                // freed with the child's other memory when it exits.
                let env_paras = env_block.len().div_ceil(16) as u16;
                let strategy = exec_strategy(cpu);
                let env = crate::mcb::alloc_strategy(&mut cpu.bus, 0xFFFF, env_paras, strategy);
                let env_seg = match env {
                    Ok(seg) => seg,
                    Err(_) => {
                        cpu.set_cpu_flag(CpuFlags::CF, true);
                        cpu.set_reg16(Register::AX, 0x08); // Insufficient memory
                        cpu.bus
                            .log_string("[DOS] EXEC: no memory for the environment");
                        return;
                    }
                };

                // Save the parent's full context (registers, SS:SP, CS:IP of
                // the instruction right after the INT 21 that got us here, PSP,
                // heap pointer). When the child calls AH=4Ch, the AH=4Ch
                // handler pops this context back, restoring the parent's stack
                // so the BOP trap's IRET-pop finds the parent's saved flags/CS/IP.
                cpu.save_process_context();
                // The child returns where the parent's INT 21h would.
                let frame = cpu.get_physical_addr(cpu.ss(), cpu.sp()) as u32;
                let return_address = (cpu.bus.guest_read_16(frame), cpu.bus.guest_read_16(frame + 2));

                let parent_psp_before = cpu.current_psp;
                // Allocate the child's block from the largest free one: all
                // of it for a COM file, up to what its header asks for an
                // EXE file.
                let program = cpu.read_program_file(&target_filename);
                let wanted = program.as_deref().and_then(crate::cpu::exec_block_paras);
                let needed = program.as_deref().map_or(0, crate::cpu::program_paras);
                let load_segment = match find_child_load_segment(cpu, wanted, needed) {
                    Some(seg) => seg,
                    None => {
                        let _ = crate::mcb::free(&mut cpu.bus, env_seg);
                        cpu.restore_process_context();
                        cpu.set_cpu_flag(CpuFlags::CF, true);
                        cpu.set_reg16(Register::AX, 0x08); // Insufficient memory
                        cpu.bus
                            .log_string("[DOS] EXEC: no free memory for child");
                        return;
                    }
                };

                let loaded = program
                    .as_deref()
                    .is_some_and(|bytes| cpu.load_child(&target_filename, bytes, load_segment));
                if loaded {
                    let child_at = cpu.psp_address(load_segment);
                    if let Some(context) = cpu.process_stack.last_mut() {
                        context.child = load_segment;
                        context.child_at = child_at;
                    }
                    crate::win32::dosvm::loaded(cpu, load_segment);
                    // Patch the MCB we allocated above with placeholder owner
                    // 0xFFFF so it reflects the child's real PSP segment.
                    let mcb_seg = load_segment.wrapping_sub(1);
                    let m = crate::mcb::read_mcb(&mut cpu.bus, mcb_seg);
                    crate::mcb::write_mcb(
                        &mut cpu.bus,
                        mcb_seg,
                        &crate::mcb::Mcb {
                            signature: m.signature,
                            owner: load_segment,
                            size: m.size,
                        },
                    );
                    crate::mcb::name_program(&mut cpu.bus, load_segment, &target_filename);

                    let psp_phys = cpu.get_physical_addr(load_segment, 0) as u32;

                    // The environment, owned by the child.
                    let env_phys = cpu.get_physical_addr(env_seg, 0) as u32;
                    cpu.bus.guest_write_bytes(env_phys, &env_block);
                    let env_mcb = crate::mcb::read_mcb(&mut cpu.bus, env_seg - 1);
                    crate::mcb::write_mcb(
                        &mut cpu.bus,
                        env_seg - 1,
                        &crate::mcb::Mcb {
                            owner: load_segment,
                            ..env_mcb
                        },
                    );
                    cpu.bus.guest_write_16(psp_phys + 0x2C, env_seg);

                    // Update PSP offset 0x16 (Parent PSP Segment)
                    cpu.bus.guest_write_16(psp_phys + 0x16, parent_psp_before);
                    // Terminate address: DOS points the INT 22h vector at
                    // the parent's return address and keeps it in the PSP
                    // (0Ah). Bureau 13's SETUP reckons the memory free for
                    // the game from that vector's segment.
                    let terminate = (return_address.1 as u32) << 16 | return_address.0 as u32;
                    cpu.bus.guest_write_32(0x22 * 4, terminate);
                    cpu.bus.guest_write_32(psp_phys + 0x0A, terminate);

                    // The two FCBs, and the AX the child starts with: AL
                    // (AH) FFh if the first (second) names a drive that
                    // isn't there.
                    let mut child_ax = 0u16;
                    for (i, fcb) in fcbs.iter().enumerate() {
                        cpu.bus.guest_write_bytes(psp_phys + 0x5C + 0x10 * i as u32, fcb);
                        if fcb[0] != 0 && !cpu.bus.disk.is_mounted(fcb[0].wrapping_sub(1)) {
                            child_ax |= 0xFF << (8 * i);
                        }
                    }

                    // The command tail, as the parent has it: DOS puts no CR
                    // behind it (fixtures/probe-dos-load-memory).
                    cpu.bus.guest_write_bytes(psp_phys + 0x80, &tail);
                    crate::win32::started_by_exec(cpu, &target_filename);

                    if mode == 0x01 {
                        // Hand the child's entry point and stack, with the
                        // initial AX on it, to the debugger in the parameter
                        // block, and go back to it with the child's PSP
                        // current. The parent's context stays saved for when
                        // the child terminates.
                        let (entry, stack) = ((cpu.cs(), cpu.ip()), (cpu.ss(), cpu.sp().wrapping_sub(2)));
                        let top = cpu.get_physical_addr(stack.0, stack.1) as u32;
                        cpu.bus.guest_write_16(top, child_ax);
                        cpu.bus.guest_write_16(param_phys + 0x0E, stack.1);
                        cpu.bus.guest_write_16(param_phys + 0x10, stack.0);
                        cpu.bus.guest_write_16(param_phys + 0x12, entry.1);
                        cpu.bus.guest_write_16(param_phys + 0x14, entry.0);
                        let parent = cpu.process_stack.last().expect("context saved above").regs;
                        let heap_pointer = cpu.heap_pointer;
                        cpu.restore(&parent);
                        cpu.heap_pointer = heap_pointer;
                        cpu.set_cpu_flag(CpuFlags::CF, false);
                        cpu.bus.log_string(&format!(
                            "[DOS] EXEC loaded child PSP {:04X}, entry {:04X}:{:04X}",
                            load_segment, entry.0, entry.1
                        ));
                        return;
                    }

                    // The child starts, without what decodes of the
                    // parent's code counted (`Cpu::code386`).
                    cpu.code386 = 0;

                    // Set up the child's register state per DOS convention.
                    // DS/ES already point to the PSP from load_executable.
                    cpu.set_ax(child_ax);
                    cpu.set_bx(0);
                    cpu.set_cx(0);
                    cpu.set_dx(0);
                    cpu.set_si(0);
                    cpu.set_di(0);
                    cpu.set_bp(0);

                    // Our BOP trap runs an implicit IRET-style pop after this
                    // handler returns: it pops IP, CS, flags from SS:SP. Since
                    // load_executable just switched SS:SP to the child's own
                    // stack, push the child's entry CS:IP plus sane flags so
                    // the pop lands us at the child's entry point rather than
                    // popping zeros off the bottom of its stack.
                    let entry_ip = cpu.ip();
                    let entry_cs = cpu.cs();
                    let entry_flags: u16 = 0x0202; // IF=1, reserved bit 1 always set
                    cpu.push(entry_flags);
                    cpu.push(entry_cs);
                    cpu.push(entry_ip);

                    cpu.bus.log_string(&format!(
                        "[DOS] EXEC transferred to child at {:04X}:{:04X}, parent PSP={:04X}",
                        entry_cs, entry_ip, parent_psp_before
                    ));
                } else {
                    // Load failed — release the MCBs we allocated, pop the
                    // context we just saved, and return an error to the parent.
                    // A program that doesn't fit in the largest free block
                    // (an EXE file with its MINALLOC, a COM file with its
                    // stack) is short of memory (08h), not missing.
                    let block = crate::mcb::read_mcb(&mut cpu.bus, load_segment - 1).size;
                    let short = program
                        .as_deref()
                        .is_some_and(|bytes| block < crate::cpu::program_paras(bytes));
                    let _ = crate::mcb::free(&mut cpu.bus, load_segment);
                    let _ = crate::mcb::free(&mut cpu.bus, env_seg);
                    cpu.restore_process_context();
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    // Insufficient memory, or file not found.
                    cpu.set_reg16(Register::AX, if short { 0x08 } else { 0x02 });
                }
            } else if mode == 0x03 {
                // AL=03h: Load Overlay. Loads an EXE (or raw binary) into
                // caller-provided memory and applies relocations, without
                // changing CS:IP or starting execution. Used by installers and
                // games that page-in optional modules at runtime.
                //
                // Parameter block pointed to by ES:BX:
                //   +0 (word): load segment for the overlay image
                //   +2 (word): relocation factor added to relocation targets
                let param_block = cpu.bx();
                let param_seg = cpu.es();
                let param_phys = cpu.get_physical_addr(param_seg, param_block) as u32;
                let overlay_seg = cpu.bus.guest_read_16(param_phys);
                let reloc_factor = cpu.bus.guest_read_16(param_phys + 2);
                if cpu.bus.guest_faulted() {
                    return;
                }

                if cpu.load_overlay(&filename, overlay_seg, reloc_factor) {
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                } else {
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    cpu.set_reg16(Register::AX, 0x02); // File not found
                }
            } else {
                cpu.bus.log_string(&format!(
                    "[DOS] EXEC Unsupported Mode AL={:02X}",
                    mode
                ));
                cpu.set_cpu_flag(CpuFlags::CF, true);
                cpu.set_reg16(Register::AX, 0x01); // Invalid function
            }
        }

        // AH = 2Ch: Get System Time
        // Returns: CH=Hour, CL=Minute, DH=Second, DL=1/100s
        0x2C => {
            cpu.bus.clock.stall(GET_TIME_NS);
            let now = cpu.bus.cmos.now();

            let hour = now.hour() as u8;
            let minute = now.minute() as u8;
            let second = now.second() as u8;
            // chrono stores nanoseconds. 10,000,000 nanos = 1/100th second.
            let hundredths = (now.nanosecond() / 10_000_000) as u8;

            cpu.set_reg8(Register::CH, hour);
            cpu.set_reg8(Register::CL, minute);
            cpu.set_reg8(Register::DH, second);
            cpu.set_reg8(Register::DL, hundredths);
        }

        // AH=2Fh: Get DTA Address
        0x2F => {
            cpu.set_es(cpu.bus.dta_segment);
            cpu.set_reg16(Register::BX, cpu.bus.dta_offset);
        }

        // AH = 30h: Get DOS Version
        0x30 => {
            cpu.set_reg8(Register::AL, cpu.bus.dos_version.major);
            cpu.set_reg8(Register::AH, cpu.bus.dos_version.minor);
            cpu.set_bx(0xFF00); // OEM ID
            cpu.set_cx(0x0000); // Serial
        }

        // AH = 50h: Set current PSP to BX
        0x50 => {
            cpu.current_psp = cpu.bx();
        }

        // AH = 26h: A new PSP at DX, a copy of the running process's with
        // its handle table as it is.
        0x26 => {
            let parent = cpu.current_psp;
            let (segment, top) = (cpu.dx(), cpu.bus.guest_read_16(parent as u32 * 16 + 2));
            dos_files::new_psp(&mut cpu.bus, segment, parent, top, false);
        }

        // AH = 55h: A PSP at DX for a child of the running process, which
        // inherits its handles as EXEC's children do, with SI the segment
        // its memory ends at (PSP:0002). It becomes the current process
        // (Windows makes its tasks' PSPs so, and Second Reality its parts').
        0x55 => {
            let (segment, parent, top) = (cpu.dx(), cpu.current_psp, cpu.si());
            dos_files::new_psp(&mut cpu.bus, segment, parent, top, true);
            cpu.current_psp = segment;
            cpu.set_reg8(Register::AL, 0xF0);
        }

        // AH = 51h / 62h: Get current PSP into BX
        0x51 | 0x62 => {
            cpu.set_bx(cpu.current_psp);
        }

        // AH = 52h: Get List of Lists. ES:BX -> SYSVARS, first MCB at ES:[BX-2]
        0x52 => {
            cpu.set_es(dos_data::SEGMENT);
            cpu.set_bx(dos_data::SYSVARS);
        }

        // AH = 31h: Terminate and Stay Resident
        0x31 => {
            let return_code = cpu.get_al();
            let paras_to_keep = cpu.get_reg16(Register::DX);
            let tsr_psp = cpu.current_psp;
            dos_data::clear_in_dos(&mut cpu.bus);

            cpu.bus.log_string(&format!(
                "[DOS] TSR Terminate (AH=31h) Code={:02X} Paras={:04X} PSP={:04X}",
                return_code, paras_to_keep, tsr_psp
            ));

            // A PSP a program made (AH=26h, 55h) is no program EXEC
            // started: the one that made it goes on from the terminate
            // address, as Drakkhen's loader does after its driver.
            if cpu.ends_in_its_maker(tsr_psp) {
                cpu.shrink_resident(tsr_psp, paras_to_keep);
                cpu.end_made_process(tsr_psp);
                cpu.last_child_exit = 0x0300 | return_code as u16;
                return;
            }

            cpu.note_exit(return_code, true);
            // Calculate where the resident block ends
            let resident_end = tsr_psp.wrapping_add(paras_to_keep);

            if !cpu.process_stack.is_empty() {
                // The program keeps DX paragraphs (at least its PSP); the
                // rest of its block goes back to the parent, which loaded
                // it (a game loading its sound driver, for one).
                cpu.shrink_resident(tsr_psp, paras_to_keep);
            }
            if cpu.return_to_parent() {
                cpu.bus.log_string(&format!(
                    "[DOS] TSR: Returning to Parent. Resident End={:04X}",
                    resident_end
                ));

                // TSR Logic: Ensure the heap pointer respects the resident memory.
                // If the parent's heap pointer is "behind" the resident block, bump it forward.
                if cpu.heap_pointer < resident_end {
                    cpu.bus.log_string(&format!(
                        "[DOS] TSR: Bumping Heap Pointer from {:04X} to {:04X}",
                        cpu.heap_pointer, resident_end
                    ));
                    cpu.heap_pointer = resident_end;
                }

                cpu.set_ax(return_code as u16); // Set return code (AL)
                cpu.set_cpu_flag(CpuFlags::CF, false);
            } else {
                // Started from the shell: stay resident under the next programs.
                cpu.keep_resident(tsr_psp, paras_to_keep);
                cpu.state = CpuState::RebootShell;
                cpu.errorlevel = return_code;
            }
            cpu.last_child_exit = 0x0300 | return_code as u16;
        }

        // AH = 33h: Get/Set Ctrl-Break Check
        0x33 => {
            let al = cpu.get_al();
            let flag = dos_data::address(dos_data::BREAK_FLAG) as u32;
            if al <= 0x02 {
                // The Ctrl+Break check flag: get it in DL (AL=00h), set it
                // from DL (01h), or both, the old one in DL (02h). It is
                // kept for BREAK and the programs that read it; nothing
                // else here looks at it.
                let old = cpu.bus.guest_read_8(flag) & 1;
                if al != 0x00 {
                    cpu.bus.guest_write_8(flag, cpu.get_reg8(Register::DL) & 1);
                }
                if al != 0x01 {
                    cpu.set_reg8(Register::DL, old);
                }
            } else if al == 0x06 {
                // Get MS-DOS Version (True version)
                let version = cpu.bus.dos_version;
                cpu.set_reg16(Register::BX, u16::from_le_bytes([version.major, version.minor]));
                cpu.set_reg8(Register::DL, 0); // Revision 0
                cpu.set_reg8(Register::DH, 0); // DOS in HMA?
            }
        }

        // AH = 35h: Get Interrupt Vector
        0x35 => {
            let vector = cpu.get_al() as u32 * 4;
            let (offset, segment) = (cpu.bus.guest_read_16(vector), cpu.bus.guest_read_16(vector + 2));
            cpu.set_bx(offset);
            cpu.set_es(segment);
        }

        // AH=36h: Get Disk Free Space
        0x36 => {
            let dl = cpu.get_reg8(Register::DL);
            match cpu.bus.disk.get_disk_free_space(dl) {
                Ok((sectors, available, bytes_per_sec, total)) => {
                    // Values per drive type come from DiskController and
                    // stay small enough for 16-bit free-space math.
                    cpu.set_reg16(Register::AX, sectors);
                    cpu.set_reg16(Register::BX, available);
                    cpu.set_reg16(Register::CX, bytes_per_sec);
                    cpu.set_reg16(Register::DX, total);
                }
                Err(_) => {
                    cpu.set_reg16(Register::AX, 0xFFFF);
                }
            }
        }

        // AH=39h: Create Directory (MKDIR)
        // DS:DX -> ASCIZ directory name
        0x39 => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let path = read_asciiz_string(&mut cpu.bus, addr);
            match cpu.bus.disk.create_directory(&path) {
                Ok(()) => cpu.set_cpu_flag(CpuFlags::CF, false),
                Err(code) => {
                    cpu.set_ax(code as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    file_trouble::failed(cpu, Asked::MakeFolder, &path, code as u32);
                }
            }
        }

        // AH=3Ah: Remove Directory (RMDIR)
        // DS:DX -> ASCIZ directory name
        0x3A => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let path = read_asciiz_string(&mut cpu.bus, addr);
            match cpu.bus.disk.remove_directory(&path) {
                Ok(()) => cpu.set_cpu_flag(CpuFlags::CF, false),
                Err(code) => {
                    cpu.set_ax(code as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    file_trouble::failed(cpu, Asked::RemoveFolder, &path, code as u32);
                }
            }
        }

        // AH=3Bh: Set Current Directory (CHDIR)
        0x3B => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let path = read_asciiz_string(&mut cpu.bus, addr);
            if cpu.bus.disk.set_current_directory(&path) {
                let drive = cpu.bus.disk.drive_of(&path).unwrap_or(cpu.bus.disk.get_current_drive());
                dos_data::write_cds(&mut cpu.bus, drive);
                cpu.set_cpu_flag(CpuFlags::CF, false);
            } else {
                crate::ultrasnd::looked_for(cpu, &path);
                cpu.set_cpu_flag(CpuFlags::CF, true);
                cpu.set_ax(0x03); // Path not found
            }
        }

        // AH=3Ch: Create File
        //
        // An existing file is emptied as in DOS, but on the handle's first
        // use (`DiskController::create_file` lists what counts): an
        // eager truncate wiped user data (roster files, saved games,
        // regn.3dg theatre selection) whenever the program died between
        // the create and its write.
        0x3C => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            // Attributes in CX are ignored for now (TODO)
            let psp = cpu.current_psp;
            // Not over a file a Windows process has loaded (`in_use`).
            let opened = in_use(cpu, &filename)
                .and_then(|()| cpu.bus.disk.create_file(&filename, psp));
            match opened.and_then(|sft| attach(cpu, sft).map(|handle| (sft, handle))) {
                Ok((sft, handle)) => {
                    file_io(cpu, sft, diskio::CREATE_BYTES, None);
                    cpu.set_ax(handle);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(code) => {
                    file_trouble::failed(cpu, Asked::Create, &filename, code as u32);
                    cpu.set_ax(code as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                }
            }
        }

        // AH=3Dh: Open File
        0x3D => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            let mode = cpu.get_al();
            let Some(filename) = glide_file(cpu, filename, mode) else { return };

            let psp = cpu.current_psp;
            // To write, not a file a Windows process has loaded (`in_use`).
            let opened = writing(cpu, &filename, mode)
                .and_then(|()| cpu.bus.disk.open_file(&filename, mode, psp));
            match opened.and_then(|sft| attach(cpu, sft).map(|handle| (sft, handle))) {
                Ok((sft, handle)) => {
                    file_io(cpu, sft, diskio::OPEN_BYTES, None);
                    cpu.set_ax(handle);
                    // In real CPU, clear CF here
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(code) => {
                    cpu.set_ax(code as u16);
                    // In real CPU, set CF here
                    let asked = match mode & 3 {
                        0 => Asked::Read,
                        _ => Asked::Write,
                    };
                    file_trouble::failed(cpu, asked, &filename, code as u32);
                    crate::ultrasnd::looked_for(cpu, &filename);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                }
            }
        }

        // AH = 3Eh: Close File
        0x3E => {
            let (psp, handle) = (cpu.current_psp, cpu.bx());
            match dos_files::close(&mut cpu.bus, psp, handle) {
                Ok(()) => cpu.set_cpu_flag(CpuFlags::CF, false),
                Err(code) => set_result(cpu, Err(code)),
            }
        }

        // AH = 3Fh: Read from File (or Stdin)
        0x3F => {
            let handle = cpu.bx();
            let count = cpu.cx() as usize;
            let buf_addr = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;

            let Some(sft) = file_of(cpu, handle) else {
                return set_result(cpu, Err(0x06));
            };
            // The buffer is all there before the file moves on.
            if !cpu.bus.guest_probe(buf_addr, count, true) {
                return;
            }
            let device = cpu.bus.disk.handle_device(sft);
            if device == Some(CharDevice::Con) {
                let buffer = (cpu.ds(), cpu.dx());
                let Some(taken) = read_console(cpu, count, buffer) else { return };
                cpu.bus.guest_write_bytes(buf_addr, &taken);
                cpu.set_ax(taken.len() as u16);
                cpu.set_cpu_flag(CpuFlags::CF, false);
            } else if device == Some(CharDevice::Pipe) {
                // Until something comes or its writers have gone.
                let Some(bytes) = crate::win32::dosvm::standard::read(cpu, sft, count) else {
                    return cpu.hle_wait();
                };
                cpu.bus.guest_write_bytes(buf_addr, &bytes);
                // At the pipe's end, access denied (case p4 of
                // fixtures/probe-dos-starts-windows).
                let ended = bytes.is_empty() && count != 0;
                let result = if ended { Err(5) } else { Ok(bytes.len() as u16) };
                set_result(cpu, result);
            } else if let Some(n) = device.and_then(CharDevice::com_port)
                && cpu.bus.serial.ports[n].is_some()
            {
                // A serial port: what came through its UART.
                let mut taken = Vec::new();
                while taken.len() < count
                    && let Some(byte) = cpu.bus.serial_receive(n)
                {
                    taken.push(byte);
                }
                cpu.bus.guest_write_bytes(buf_addr, &taken);
                cpu.set_ax(taken.len() as u16);
                cpu.set_cpu_flag(CpuFlags::CF, false);
            } else if sft_locked(cpu, sft, count as u32, false) {
                // Another's lock has some of the bytes. SHARE asks INT 24h
                // first for a file opened in compatibility mode; Fail, what
                // Windows answers for its programs, comes to this.
                set_result(cpu, Err(LOCK_VIOLATION));
            } else {
                match read_open_file(cpu, sft, count) {
                    Ok(bytes) => {
                        cpu.bus.guest_write_bytes(buf_addr, &bytes);
                        cpu.set_ax(bytes.len() as u16);
                        cpu.set_cpu_flag(CpuFlags::CF, false);
                    }
                    Err(e) => {
                        cpu.bus.log_string(&format!(
                            "[DOS] Read Handle {:04X} Failed, Error={:04X}",
                            handle, e
                        ));
                        cpu.set_ax(e);
                        cpu.set_cpu_flag(CpuFlags::CF, true);
                    }
                }
            }
        }

        // AH = 40h: Write to File (or Stdout)
        //
        // With CX=0 the file ends at the current position: DOS cuts it
        // there, or extends it to there. Programs rewrite a file in place
        // and then cut off what the old contents had past the new ones
        // (Conqueror A.D. 1086's CONQUER.INI).
        0x40 => {
            let handle = cpu.bx();
            let count = cpu.cx() as usize;
            let buf_addr = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;

            let Some(sft) = file_of(cpu, handle) else {
                return set_result(cpu, Err(0x06));
            };
            // Another's lock has some of the bytes, as with a read.
            if sft_locked(cpu, sft, count as u32, true) {
                return set_result(cpu, Err(LOCK_VIOLATION));
            }
            // Handles 1 and 2 are the screen unless the command line
            // redirected them.
            let console = cpu.bus.disk.handle_device(sft) == Some(CharDevice::Con);
            if count == 0 && !console {
                let disk = &mut cpu.bus.disk;
                let result = match disk.handle_device(sft) {
                    Some(_) => Ok(()),
                    None => disk.position(sft).ok_or(0x19).and_then(|at| disk.set_file_size(sft, at)),
                };
                if let Err(code) = result {
                    cpu.bus.log_string(&format!(
                        "[DOS] Write of 0 bytes (set the end) on handle {:04X} failed, Error={:02X}",
                        handle, code
                    ));
                }
                // A handle write tells of a full disk only by writing fewer
                // bytes than asked, and here that's 0 either way: no error.
                let result = match result {
                    Ok(()) | Err(0x27) => {
                        file_io(cpu, sft, 0, Some(true));
                        Ok(0)
                    }
                    Err(code) => Err(code),
                };
                return set_result(cpu, result);
            }

            let mut data = vec![0u8; count];
            cpu.bus.guest_read_bytes(buf_addr, &mut data);
            if cpu.bus.guest_faulted() {
                return;
            }
            let result = write_open_file(cpu, handle, sft, &data);
            set_result(cpu, result);
        }

        // AH = 42h: Move File Pointer
        0x42 => {
            let handle = cpu.bx();
            let offset_high = cpu.cx() as u32;
            let offset_low = cpu.dx() as u32;
            let offset = ((offset_high << 16) | offset_low) as i32;
            let whence = cpu.get_al();

            let Some(sft) = file_of(cpu, handle) else {
                return set_result(cpu, Err(0x06));
            };
            match cpu.bus.disk.seek_file(sft, offset as i64, whence) {
                Ok(new_pos) => {
                    file_io(cpu, sft, diskio::SEEK_BYTES, None);
                    cpu.set_dx(((new_pos >> 16) & 0xFFFF) as u16);
                    cpu.set_ax((new_pos & 0xFFFF) as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(e) => {
                    cpu.set_ax(e);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                }
            }
        }

        // AH=43h: Get/Set File Attributes
        // AL=00: Get attributes for file at DS:DX -> CX
        // AL=01: Set attributes (CX = new attributes)
        // Attribute bits: 0x01=R/O, 0x02=Hidden, 0x04=System, 0x10=Directory, 0x20=Archive
        0x43 => {
            let al = cpu.get_reg8(Register::AL);
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            if al <= 0x01 && ends_in_separator(&filename) {
                set_result(cpu, Err(0x03));
                return;
            }
            match al {
                0x00 => match cpu.bus.disk.get_file_attribute(&filename) {
                    // MS-DOS returns the attributes in AX as well.
                    Ok(attr) => {
                        cpu.set_reg16(Register::CX, attr);
                        cpu.set_ax(attr);
                        cpu.set_cpu_flag(CpuFlags::CF, false);
                    }
                    Err(code) => {
                        // DOS/4GW looks for a DLL along the PATH so.
                        crate::voodoo::overlay::looked_for(cpu, &filename);
                        crate::ultrasnd::looked_for(cpu, &filename);
                        cpu.set_ax(code as u16);
                        cpu.set_cpu_flag(CpuFlags::CF, true);
                    }
                },
                0x01 => {
                    let new_attr = cpu.cx();
                    match cpu.bus.disk.set_file_attribute(&filename, new_attr) {
                        Ok(()) => {
                            cpu.set_cpu_flag(CpuFlags::CF, false);
                        }
                        Err(code) => {
                            cpu.set_ax(code as u16);
                            cpu.set_cpu_flag(CpuFlags::CF, true);
                        }
                    }
                }
                _ => {
                    cpu.set_ax(0x01); // invalid function
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                }
            }
        }

        // AH = 44h: IOCTL (I/O Control)
        0x44 => {
            let al = cpu.get_al();
            // The open file of the handle in BX, for the calls that take one.
            let sft = file_of(cpu, cpu.bx());
            let device = sft.and_then(|sft| cpu.bus.disk.handle_device(sft));

            // cpu.bus.log_string(&format!(
            //     "[DOS] IOCTL AH=44h AL={:02X} Handle={:04X}",
            //     al, bx
            // ));

            match al {
                // Get Device Information
                0x00 => {
                    // Bit 7=1 (Char Dev), Bit 6=0 (EOF), Bit 0=1 (Console Input)
                    // For STDIN(0), STDOUT(1), STDERR(2), return 0x80D3 or similar.
                    let Some(sft) = sft else {
                        return set_result(cpu, Err(0x06));
                    };
                    // AX gets the word too, as on Windows 98 SE's MS-DOS
                    // 7.10 (fixtures/probe-vwin32-int21dispatch); Ralf
                    // Brown's list has AX destroyed.
                    let info = handle_info(cpu, sft, device);
                    cpu.set_dx(info);
                    cpu.set_ax(info);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                    // cpu.bus.log_string(&format!("[DOS] IOCTL Get Device Info -> {:04X}", cpu.dx()));
                }
                // Set Device Information: bit 5 of DL puts a device in raw
                // (binary) mode, where its output isn't cooked.
                0x01 if device.is_some() => {
                    if let Some(sft) = sft {
                        let raw = cpu.get_dl() & 0x20 != 0;
                        cpu.bus.disk.set_device_raw(sft, raw);
                    }
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                // Check if Block Device is Removable (BL = drive, 0=default)
                0x08 => {
                    let drive = dos_drive_number(cpu, cpu.get_reg8(Register::BL));
                    match cpu.bus.disk.drive_kind(drive) {
                        None => {
                            cpu.set_ax(0x0F); // Invalid drive
                            cpu.set_cpu_flag(CpuFlags::CF, true);
                        }
                        Some(DriveKind::CdRom) => {
                            // Redirector drives don't support this call
                            cpu.set_ax(0x01);
                            cpu.set_cpu_flag(CpuFlags::CF, true);
                        }
                        Some(kind) => {
                            // AX=0 (Removable), AX=1 (Fixed)
                            cpu.set_ax(if kind.is_removable() { 0 } else { 1 });
                            cpu.set_cpu_flag(CpuFlags::CF, false);
                        }
                    }
                }
                // Check if Block Device is Remote (BL = drive, 0=default).
                // Bit 12 of DX marks a remote (redirected) drive, which is how
                // programs recognise MSCDEX CD-ROM drives. Local drives get
                // the same attribute bits DOSBox reports.
                0x09 => {
                    let drive = dos_drive_number(cpu, cpu.get_reg8(Register::BL));
                    match cpu.bus.disk.drive_kind(drive) {
                        None => {
                            cpu.set_ax(0x0F);
                            cpu.set_cpu_flag(CpuFlags::CF, true);
                        }
                        Some(kind) => {
                            cpu.set_dx(if kind == DriveKind::CdRom { 0x1000 } else { 0x0802 });
                            cpu.set_cpu_flag(CpuFlags::CF, false);
                        }
                    }
                }
                0x0D => generic_block_ioctl(cpu),
                // The expanded memory manager is always ready, which is
                // how programs tell EMMXXXX0 from a file of that name; it
                // hands no control data to programs.
                0x06 | 0x07 if device == Some(CharDevice::Emm) => {
                    cpu.set_reg8(Register::AL, 0xFF);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                // The printer is ready for output while there is one.
                0x07 if device == Some(CharDevice::Prn) => {
                    let ready = if cpu.bus.printer.is_some() { 0xFF } else { 0x00 };
                    set_result(cpu, Ok(0x0100 | ready));
                }
                // What Windows takes expanded memory over with.
                0x02 if device == Some(CharDevice::Emm) => {
                    let (buffer, size) = (cpu.get_physical_addr(cpu.ds(), cpu.dx()), cpu.cx());
                    let result = crate::ems::ioctl_read(&mut cpu.bus, buffer, size);
                    set_result(cpu, result);
                }
                // Input and output status. As in MS-DOS, AL is FFh or 00h
                // and AH what the status call left: the next character for
                // input (1Ah with none in a file), 01h for output.
                0x06 | 0x07 => {
                    let Some(sft) = sft else {
                        return set_result(cpu, Err(0x06));
                    };
                    let output = al == 0x07;
                    let (ready, next) = io_status(cpu, sft, device, output);
                    let high = if output { 0x01 } else { next as u16 };
                    set_result(cpu, Ok(high << 8 | if ready { 0xFF } else { 0x00 }));
                }
                // Is the handle remote: DX is the flags word of the SFT,
                // whose bit 15 marks a file on a redirector, as a CD-ROM
                // drive's are under MSCDEX (see AX=4409h). Unlike AX=4400h
                // it has no driver attribute byte in the high byte, and AX
                // stays as it was.
                0x0A => {
                    let Some(sft) = sft else {
                        return set_result(cpu, Err(0x06));
                    };
                    let drive = file_drive(cpu, sft) as u8;
                    let cd = cpu.bus.disk.drive_kind(drive) == Some(DriveKind::CdRom);
                    let remote = if device.is_none() && cd { 0x8000 } else { 0 };
                    cpu.set_dx(handle_info(cpu, sft, device) & 0x00FF | remote);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                // MS-DOS 7 has subfunctions 00h to 11h and fails any other
                // with error 1, invalid function. Network clients add their
                // own above that, and programs probe for them: Windows 98
                // Setup takes a successful 44E0h for Sun PC-NFS, and a
                // successful 4452h is how DR-DOS is recognised.
                0x12..=0xFF => set_result(cpu, Err(0x01)),
                _ => {
                    // Stub other subfunctions as success
                    cpu.set_ax(0);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
            }
        }
        // AH=47h: Get Current Directory
        0x47 => {
            let dl = cpu.get_dl(); // Drive (0=Default, 1=A, ...)
            let ds = cpu.ds();
            let si = cpu.get_reg16(Register::SI);
            let addr = cpu.get_physical_addr(ds, si) as u32;
            let drive = dos_drive_number(cpu, dl);
            let Some(cwd) = cpu.bus.disk.get_current_directory_of(drive) else {
                cpu.set_ax(0x0F); // Invalid drive
                cpu.set_cpu_flag(CpuFlags::CF, true);
                return;
            };

            // The path and its NUL go to DS:SI. MS-DOS 6.22 leaves the
            // rest of the 64-byte buffer as it was (the probe in
            // tests/dos/data/cwd-probe.c), and Stunt Island keeps its
            // file windows' filter right after its buffer.
            let mut path = cwd.into_bytes();
            path.push(0);
            cpu.bus.guest_write_bytes(addr, &path);
            cpu.set_reg16(Register::AX, 0x0100); // Success
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH = 48h: Allocate Memory (MCB chain, first-fit)
        //   BX = paragraphs requested
        //   Return on success: AX = segment of first usable paragraph,
        //     CF = 0. BX is unchanged.
        //   Return on failure: AX = 0008 (insufficient memory), BX = size of
        //     largest available block, CF = 1.
        0x48 => {
            let requested = cpu.bx();
            let owner = block_owner(cpu);
            match crate::mcb::alloc_strategy(&mut cpu.bus, owner, requested, cpu.alloc_strategy) {
                Ok(segment) => {
                    cpu.set_ax(segment);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(max_free) => {
                    cpu.set_ax(crate::mcb::ERR_INSUFFICIENT as u16);
                    cpu.set_bx(max_free);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    // Programs ask for FFFFh paragraphs to learn the
                    // largest free block, often many times a second.
                    cpu.bus.log_limited(("alloc", requested), || {
                        format!(
                            "[DOS] Alloc {requested:04X} paras failed (max free {max_free:04X})"
                        )
                    });
                }
            }
        }

        // AH = 49h: Free Memory Block
        //   ES = segment returned by AH=48h
        0x49 => {
            let segment_to_free = cpu.es();
            // On DOS the environment is a block of the program's, which it
            // may free, as a TSR does before it stays resident: the free
            // succeeds, its MCB is left free, and the area stays for the
            // next program.
            let freed = if is_shell_environment(cpu, segment_to_free) {
                crate::mcb::free_detached(&mut cpu.bus, segment_to_free)
            } else {
                crate::mcb::free(&mut cpu.bus, segment_to_free)
            };
            match freed {
                Ok(()) => {
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                    cpu.set_ax(0);
                }
                Err(code) => {
                    cpu.set_ax(code as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    cpu.bus.log_string(&format!(
                        "[DOS] Free {:04X} -> Err {:02X}",
                        segment_to_free, code
                    ));
                }
            }
        }

        // AH = 4Ah: Resize Memory Block
        //   ES = segment to resize, BX = new size in paragraphs
        //   On success: AX = ES, the block's segment.
        //   On failure: AX = 0008, BX = largest size the block could be
        //   grown to, or AX = 0007 with BX kept when ES-1 holds no MCB.
        0x4A => {
            let segment = cpu.es();
            let requested_size = cpu.get_reg16(Register::BX);
            let owner = block_owner(cpu);
            let resized = if is_shell_environment(cpu, segment) {
                crate::mcb::set_detached_block(&mut cpu.bus, owner, segment, requested_size)
            } else {
                crate::mcb::set_block(&mut cpu.bus, owner, segment, requested_size)
            };
            match resized {
                // On DOS the block's segment comes back in AX, and a
                // program may read it as the call's plain result. The AX
                // it brought has the function number in AH, so keeping
                // it would hand the program a phantom 4Axx segment.
                Ok(()) => {
                    cpu.set_ax(segment);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(err) => {
                    if let crate::mcb::ResizeError::Insufficient(max) = err {
                        cpu.set_reg16(Register::BX, max);
                    }
                    cpu.set_reg16(Register::AX, err.code() as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                    cpu.bus.log_string(&format!(
                        "[DOS] Resize {:04X} to {:04X} paras -> Err {:02X} (BX {:04X})",
                        segment,
                        requested_size,
                        err.code(),
                        cpu.get_reg16(Register::BX)
                    ));
                }
            }
        }

        // AH = 4Ch: Terminate Program
        // AL = exit code. Record for AH=4Dh (Get Return Code) and free any
        // MCBs owned by the terminating PSP.
        0x4C => {
            let exit_code = cpu.get_al();
            cpu.bus.log_string(&format!(
                "[DOS] Program Terminated (INT 21h, 4Ch). ExitCode={:02X}",
                exit_code
            ));

            exit_process(cpu, exit_code, 0);
        }

        // AH = 4Dh: Get Return Code of child process (ERRORLEVEL)
        //   AL = exit code, AH = termination type (0=normal, 1=Ctrl-C, 2=crit, 3=TSR)
        // Subsequent calls return zero until the next child terminates.
        0x4D => {
            cpu.set_ax(cpu.last_child_exit);
            cpu.last_child_exit = 0;
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH=4Eh (Find First) / AH=4Fh (Find Next)
        0x4E | 0x4F => {
            let dta_seg = cpu.bus.dta_segment;
            let dta_off = cpu.bus.dta_offset;
            let dta_phys = cpu.get_physical_addr(dta_seg, dta_off);
            // The DTA is all there before a search starts or moves on.
            if !cpu.bus.guest_probe(dta_phys as u32, 43, true) {
                return;
            }

            const OFFSET_ATTR_SEARCH: usize = 12;
            const OFFSET_INDEX: usize = 13;

            let (index, search_attr, raw_pattern, search_id) = if ah == 0x4E {
                let name_addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
                let mut pattern = read_asciiz_string(&mut cpu.bus, name_addr);
                // "C:\GAMES\" finds nothing, not even the folder.
                if ends_in_separator(&pattern) {
                    cpu.bus.log_limited(("find", &pattern, 0x03u8), || {
                        format!("[DOS] FindFirst Failed: Pattern='{pattern}' Error=03")
                    });
                    set_result(cpu, Err(0x03));
                    return;
                }

                // Heuristic Fix for d.com (and potentially others):
                // If the search pattern ends with the Current Directory name followed by a wildcard
                // (e.g. "C:\TEXT.*" or "C:\TEXT.???") WITHOUT a path separator, it implies
                // the program intended to search the CONTENTS, but concatenated CWD + wildcard blindly.
                // We detect this and insert the missing separator (e.g. "C:\TEXT\*.*").
                // The CWD is that of the drive the pattern names.
                let spec_drive = parse_drive_prefix(&pattern)
                    .0
                    .unwrap_or(cpu.bus.disk.get_current_drive());
                let cwd = cpu
                    .bus
                    .disk
                    .get_current_directory_of(spec_drive)
                    .unwrap_or_default();

                if !cwd.is_empty() {
                    let pattern_upper = pattern.to_uppercase();
                    let cwd_upper = cwd.to_uppercase();

                    // Check for common malformed patterns
                    // Check for "TEXT.*"
                    let suffix_dot_star = format!("{}.*", cwd_upper);
                    // Check for "TEXT.???"
                    let suffix_dot_ques = format!("{}.???", cwd_upper);

                    if pattern_upper.ends_with(&suffix_dot_star) {
                        // Replace "TEXT.*" with "TEXT\*.*"
                        // We assume .* was intended as *.* because we are fixing a directory listing
                        let broken_len = suffix_dot_star.len();
                        let new_len = pattern.len() - broken_len;
                        pattern.truncate(new_len);
                        pattern.push_str(&cwd); // Original case CWD? Or upper? Disk is case insensitive. taking from bus is safe.
                        pattern.push_str("\\*.*");
                        cpu.bus.log_string(&format!(
                            "[DOS] Heuristic Pattern Fix: Rewrote to '{}'",
                            pattern
                        ));
                    } else if pattern_upper.ends_with(&suffix_dot_ques) {
                        // Replace "TEXT.???" with "TEXT\*.*"
                        let broken_len = suffix_dot_ques.len();
                        let new_len = pattern.len() - broken_len;
                        pattern.truncate(new_len);
                        pattern.push_str(&cwd);
                        pattern.push_str("\\*.*");
                        cpu.bus.log_string(&format!(
                            "[DOS] Heuristic Pattern Fix: Rewrote to '{}'",
                            pattern
                        ));
                    }
                }

                // Create a new Search ID
                cpu.bus.search_serial = cpu.bus.search_serial.wrapping_add(1);
                let sid = cpu.bus.search_serial;
                (0, cpu.cx(), pattern, sid)
            } else {
                let idx = cpu.bus.guest_read_16((dta_phys + OFFSET_INDEX) as u32) as usize;
                let attr = cpu.bus.guest_read_8((dta_phys + OFFSET_ATTR_SEARCH) as u32) as u16;
                // Read Search ID
                let sid_lo = cpu.bus.guest_read_16((dta_phys + 15) as u32) as u32;
                let sid_hi = cpu.bus.guest_read_16((dta_phys + 17) as u32) as u32;
                let sid = (sid_hi << 16) | sid_lo;

                let filename_pattern = read_dta_template(&mut cpu.bus, dta_phys);

                // Retrieve Directory from Bus
                let dir_prefix = cpu
                    .bus
                    .search_handles
                    .get(&sid)
                    .cloned()
                    .unwrap_or_default();

                // Construct full pattern. FindFirst stores a fully qualified
                // directory ("D:\\SUB" or "D:\\"), so later drive or directory
                // changes don't redirect the search.
                let full_pattern = if dir_prefix.is_empty() {
                    filename_pattern
                } else if dir_prefix.ends_with('\\') {
                    format!("{}{}", dir_prefix, filename_pattern)
                } else {
                    format!("{}\\{}", dir_prefix, filename_pattern)
                };

                (idx, attr, full_pattern, sid)
            };

            // Pass the full raw pattern to DiskController.
            // It will handle splitting path and pattern.
            let search_pattern = raw_pattern;

            match cpu
                .bus
                .disk
                .find_entry_from(&search_pattern, index, search_attr)
            {
                Ok((entry, next)) => {
                    // Drive the search runs on (1 = A:)
                    let search_drive = parse_drive_prefix(&search_pattern)
                        .0
                        .unwrap_or(cpu.bus.disk.get_current_drive());
                    cpu.bus.guest_write_8(dta_phys as u32, search_drive + 1);
                    cpu.bus.guest_write_8((dta_phys + OFFSET_ATTR_SEARCH) as u32, search_attr as u8);
                    cpu.bus.guest_write_16((dta_phys + OFFSET_INDEX) as u32, next as u16);

                    // Only write Search Pattern to DTA on FindFirst (AH=4E)
                    // FindNext must NOT overwrite the pattern it uses for searching!
                    if ah == 0x4E {
                        // Extract filename part from search_pattern (which is raw path for 4E)
                        let filename_part = if let Some(idx) = search_pattern.rfind(['\\', '/', ':']) {
                            &search_pattern[idx + 1..]
                        } else {
                            &search_pattern
                        };

                        let fcb_bytes = pattern_to_fcb(filename_part);
                        for (i, &byte) in fcb_bytes.iter().enumerate() {
                            cpu.bus.guest_write_8((dta_phys + 1 + i) as u32, byte);
                        }
                    }

                    // Unique ID / Search Handle generation for FindNext tracking
                    // We store the Search ID in bytes 15-18 (4 bytes)
                    let unique_id = search_id;
                    cpu.bus.guest_write_16((dta_phys + 15) as u32, (unique_id & 0xFFFF) as u16);
                    cpu.bus.guest_write_16((dta_phys + 17) as u32, (unique_id >> 16) as u16);

                    // Store Directory Context if FindFirst (AH=4E), fully
                    // qualified with drive and current directory.
                    if ah == 0x4E
                        && let Some(dir) = cpu.bus.disk.qualify_directory(&search_pattern)
                    {
                        cpu.bus.search_handles.insert(unique_id, dir);
                    }
                    cpu.bus.guest_write_16((dta_phys + 19) as u32, (index as u16).wrapping_mul(3));

                    // File Attributes
                    cpu.bus.guest_write_8((dta_phys + 21) as u32, entry.attr);

                    cpu.bus.guest_write_16((dta_phys + 22) as u32, entry.dos_time);
                    cpu.bus.guest_write_16((dta_phys + 24) as u32, entry.dos_date);
                    cpu.bus.guest_write_16((dta_phys + 26) as u32, (entry.size & 0xFFFF) as u16);
                    cpu.bus.guest_write_16((dta_phys + 28) as u32, (entry.size >> 16) as u16);

                    // Filename at Offset 30
                    let name_start = dta_phys + 30;
                    for i in 0..13 {
                        cpu.bus.guest_write_8((name_start + i) as u32, 0x00);
                    }
                    let name_bytes = entry.filename.as_bytes();
                    let len = std::cmp::min(name_bytes.len(), 12);
                    for (i, &byte) in name_bytes[..len].iter().enumerate() {
                        cpu.bus.guest_write_8((name_start + i) as u32, byte);
                    }

                    cpu.set_reg16(Register::AX, 0);
                    cpu.set_cpu_flag(CpuFlags::CF, false);
                }
                Err(code) => {
                    // A game looking for its save slots on every frame
                    // of a menu asks for the same missing files again.
                    cpu.bus.log_limited(("find", &search_pattern, code), || {
                        format!(
                            "[DOS] FindFirst/Next Failed: Pattern='{search_pattern}' Index={index} Error={code:02X}"
                        )
                    });
                    if ah == 0x4E {
                        crate::ultrasnd::looked_for(cpu, &search_pattern);
                    }
                    cpu.set_reg16(Register::AX, code as u16);
                    cpu.set_cpu_flag(CpuFlags::CF, true);
                }
            }
        }

        // AH = 0Dh: Disk reset (flush buffers). Nothing is buffered.
        0x0D => {}

        // AH = 2Eh: Set the verify flag from bit 0 of AL (00h off, 01h on),
        // as DOS does. It is kept for AH=54h; the drives here write
        // without reading back either way.
        0x2E => {
            let flag = dos_data::address(dos_data::VERIFY_FLAG) as u32;
            cpu.bus.guest_write_8(flag, cpu.get_al() & 1);
        }

        // AH = 54h: Get the verify flag in AL.
        0x54 => {
            let flag = dos_data::address(dos_data::VERIFY_FLAG) as u32;
            let on = cpu.bus.guest_read_8(flag);
            cpu.set_reg8(Register::AL, on);
        }

        // AH = 2Ah: Get date. CX=year, DH=month, DL=day, AL=day of week.
        0x2A => {
            let now = cpu.bus.cmos.now();
            cpu.set_cx(now.year() as u16);
            cpu.set_dx(((now.month() as u16) << 8) | now.day() as u16);
            cpu.set_reg8(Register::AL, now.weekday().num_days_from_sunday() as u8);
        }

        // AH = 2Bh: Set date (CX year, DH month, DL day), AH = 2Dh: Set
        // time (CH hour, CL minute, DH second, DL hundredths): AL=FFh if
        // it isn't one.
        0x2B | 0x2D => {
            let now = cpu.bus.cmos.now();
            let at = if ah == 0x2B {
                chrono::NaiveDate::from_ymd_opt(cpu.cx() as i32, (cpu.dx() >> 8) as u32, cpu.get_dl() as u32)
                    .filter(|d| (1980..=2099).contains(&d.year()))
                    .map(|date| date.and_time(now.time()))
            } else {
                let (h, m) = ((cpu.cx() >> 8) as u32, (cpu.cx() & 0xFF) as u32);
                chrono::NaiveTime::from_hms_milli_opt(h, m, (cpu.dx() >> 8) as u32, cpu.get_dl() as u32 * 10)
                    .filter(|_| cpu.get_dl() < 100)
                    .map(|time| now.date().and_time(time))
            };
            match at {
                Some(at) => {
                    cpu.bus.cmos.set_now(at);
                    // A new time moves the tick count, which programs take
                    // for the time of day, as DOS's clock driver does.
                    if ah == 0x2D {
                        let ticks = crate::bios::ticks_since_midnight(at);
                        crate::interrupts::int1a::set_tick_count(cpu, ticks);
                    }
                    cpu.set_reg8(Register::AL, 0);
                }
                None => cpu.set_reg8(Register::AL, 0xFF),
            }
        }

        // AH = 34h: Address of the InDOS flag. DOS services run in one step
        // here, so it's only set for an interrupt's handler, when the call
        // lets the interrupt in (`interrupts::let_interrupts_in`) or waits
        // for its disk (`diskio::begin_wait`).
        0x34 => {
            cpu.set_es(dos_data::SEGMENT);
            cpu.set_bx(dos_data::INDOS);
        }

        // AX = 5D06h: The swappable data area in DS:SI, its size in CX and
        // the size of the part always swapped in DX.
        0x5D if cpu.get_al() == 0x06 => {
            cpu.set_ds(dos_data::SEGMENT);
            cpu.set_si(dos_data::SDA);
            cpu.set_cx(dos_data::SDA_SIZE);
            cpu.set_dx(dos_data::SDA_ALWAYS);
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH = 37h: Get (AL=00h) or set (AL=01h) the switch character,
        // which stays '/'.
        0x37 => match cpu.get_al() {
            0x00 => {
                cpu.set_reg8(Register::AL, 0);
                cpu.set_reg8(Register::DL, b'/');
            }
            0x01 => cpu.set_reg8(Register::AL, 0),
            _ => cpu.set_reg8(Register::AL, 0xFF),
        },

        // AH = 38h: Get (or with DX=FFFFh set) country information.
        0x38 => {
            if cpu.dx() != 0xFFFF {
                let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
                let info = country_info(cpu);
                cpu.bus.guest_write_bytes(addr, &info[..24]);
            }
            cpu.set_ax(1); // country code: USA, in AX and BX
            cpu.set_bx(1);
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH = 41h: Delete file (DS:DX). Not a program's or DLL's file
        // that a Windows process has loaded (`in_use`).
        0x41 => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            let result = in_use(cpu, &filename)
                .and_then(|()| cpu.bus.disk.delete_file(&filename))
                .map(|_| cpu.ax());
            let result = file_trouble::note_dos(cpu, Asked::Delete, &filename, result);
            set_result(cpu, result);
        }

        // AH = 45h: Duplicate handle BX. AH = 46h: make handle CX refer to
        // the file of handle BX.
        0x45 | 0x46 => {
            let (psp, handle, target, ax) = (cpu.current_psp, cpu.bx(), cpu.cx(), cpu.ax());
            let result = if ah == 0x46 {
                dos_files::force_duplicate(&mut cpu.bus, psp, handle, target).map(|()| ax)
            } else {
                dos_files::duplicate(&mut cpu.bus, psp, handle)
            };
            set_result(cpu, result);
        }

        // AH = 56h: Rename file DS:DX to ES:DI. Not a program's or DLL's
        // file that a Windows process has loaded (`in_use`).
        0x56 => {
            let (from, to) = (cpu.get_physical_addr(cpu.ds(), cpu.dx()), cpu.get_physical_addr(cpu.es(), cpu.di()));
            let (from, to) = (read_asciiz_string(&mut cpu.bus, from), read_asciiz_string(&mut cpu.bus, to));
            let result = in_use(cpu, &from)
                .and_then(|()| cpu.bus.disk.rename_file(&from, &to))
                .map(|_| cpu.ax());
            if let Err(code) = result {
                let (asked, path) = match cpu.bus.disk.exists(&from) {
                    true => (Asked::RenameTo, &to),
                    false => (Asked::Rename, &from),
                };
                file_trouble::failed(cpu, asked, path, code as u32);
            }
            set_result(cpu, result);
        }

        // AH = 57h: Get (AL=0) or set (AL=1) a file's date and time.
        0x57 => {
            // AL=04h to 07h, the last opening's date and the time a file
            // was made, are MS-DOS 7's. DOS 5 and 6 fail them, and AL=02h
            // and 03h (DOS 4's extended attributes), with 01h. DOS tests
            // AL before the handle, so a bad AL fails with 01h whatever BX
            // holds.
            let windows95 = cpu.bus.dos_version.major >= 7;
            let al = cpu.get_al();
            let stamp = match al {
                0x04 | 0x05 => Some(Stamp::Accessed),
                0x06 | 0x07 => Some(Stamp::Created),
                _ => None,
            };
            if al > 0x01 && !(windows95 && stamp.is_some()) {
                return set_result(cpu, Err(0x01));
            }
            let Some(handle) = file_of(cpu, cpu.bx()) else {
                return set_result(cpu, Err(0x06));
            };
            match (al, stamp) {
                (0x00, _) => match cpu.bus.disk.file_time(handle) {
                    Ok((time, date)) => {
                        cpu.set_cx(time);
                        cpu.set_dx(date);
                        cpu.set_cpu_flag(CpuFlags::CF, false);
                    }
                    Err(e) => set_result(cpu, Err(e)),
                },
                (0x01, _) => {
                    let result = cpu.bus.disk.set_file_time(handle, cpu.cx(), cpu.dx());
                    set_result(cpu, result.map(|()| 0));
                }
                // Get: CX = the time (0 for the last opening, which keeps
                // only its date), DX = the date, SI = the hundredths of a
                // second (AL=06h).
                (0x04 | 0x06, Some(which)) if windows95 => {
                    match cpu.bus.disk.file_stamp(handle, which) {
                        Ok((time, date, hundredths)) => {
                            cpu.set_cx(time);
                            cpu.set_dx(date);
                            if which == Stamp::Created {
                                cpu.set_reg16(Register::SI, u16::from(hundredths));
                            }
                            cpu.set_cpu_flag(CpuFlags::CF, false);
                        }
                        Err(e) => set_result(cpu, Err(e)),
                    }
                }
                // Set, from the same registers.
                (0x05 | 0x07, Some(which)) if windows95 => {
                    let hundredths = cpu.get_reg16(Register::SI) as u8;
                    let stamp = (cpu.cx(), cpu.dx(), hundredths);
                    let result = cpu.bus.disk.set_file_stamp(handle, which, stamp);
                    set_result(cpu, result.map(|()| 0));
                }
                _ => set_result(cpu, Err(0x01)),
            }
        }

        // AH = 58h: Get (AL=00h) or set (AL=01h, BX) the memory allocation
        // strategy: first, best or last fit (0-2), in upper memory only
        // (40h) or first (80h); get (AL=02h) or set (AL=03h, BX) whether
        // upper memory is linked to conventional memory.
        0x58 => {
            let ok = match cpu.get_al() {
                0x00 => {
                    cpu.set_ax(cpu.alloc_strategy);
                    true
                }
                0x01 if matches!(cpu.bx() & 0x3F, 0..=2) && matches!(cpu.bx() & !0x3F, 0x00 | 0x40 | 0x80) => {
                    cpu.alloc_strategy = cpu.bx();
                    true
                }
                0x02 => {
                    let linked = cpu.bus.umb.is_some_and(|u| u.linked);
                    cpu.set_ax(linked as u16);
                    true
                }
                0x03 if cpu.bx() <= 1 => {
                    let on = cpu.bx() == 1;
                    crate::mcb::link_upper(&mut cpu.bus, on)
                }
                _ => false,
            };
            if !ok {
                cpu.set_ax(0x01);
            }
            cpu.set_cpu_flag(CpuFlags::CF, !ok);
        }

        // AH = 59h: Extended error information for the last failed call.
        0x59 => {
            let error = cpu.last_dos_error;
            cpu.set_ax(error);
            // Class: file/item not found, or other; action: abort; locus:
            // block device.
            let class = if matches!(error, 2 | 3) { 8 } else { 13 };
            cpu.set_bx((class << 8) | 4);
            cpu.set_reg8(Register::CH, 2);
        }

        // AH = 5Ah: Create a temporary file in the directory at DS:DX,
        // whose name is appended there.
        0x5A => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let mut dir = read_asciiz_string(&mut cpu.bus, addr);
            if !dir.is_empty() && !dir.ends_with('\\') {
                dir.push('\\');
            }
            // The name goes after the directory's in the caller's buffer.
            if !cpu.bus.guest_probe(addr as u32, dir.len() + 13, true) {
                return;
            }
            let psp = cpu.current_psp;
            let created = cpu.bus.disk.create_temp_file(&dir, psp);
            let created = file_trouble::note_dos(cpu, Asked::Create, &dir, created);
            match created.and_then(|(sft, name)| attach(cpu, sft).map(|handle| (sft, handle, name))) {
                Ok((sft, handle, name)) => {
                    file_io(cpu, sft, diskio::CREATE_BYTES, None);
                    let name: Vec<u8> = name.bytes().chain(std::iter::once(0)).collect();
                    cpu.bus.guest_write_bytes(addr as u32, &name);
                    set_result(cpu, Ok(handle));
                }
                Err(e) => set_result(cpu, Err(e)),
            }
        }

        // AH = 5Bh: Create a new file (fails if it exists).
        0x5B => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            let psp = cpu.current_psp;
            let created = cpu.bus.disk.create_new_file(&filename, psp);
            let result = created.and_then(|sft| attach(cpu, sft).map(|handle| (sft, handle)));
            if let Ok((sft, _)) = result {
                file_io(cpu, sft, diskio::CREATE_BYTES, None);
            }
            let result = file_trouble::note_dos(cpu, Asked::Create, &filename, result);
            set_result(cpu, result.map(|(_, handle)| handle));
        }

        // AH = 5Ch: lock (AL=00h) or unlock (AL=01h) the SI:DI bytes from
        // offset CX:DX of handle BX's file, as SHARE does and Windows 95's
        // VSHARE, which is always there (disk/locks.rs). MS-DOS checks AL
        // before the handle. Btrieve for Windows locks bytes past the end
        // of its files to tell other programs it has them open.
        0x5C => {
            let al = cpu.get_al();
            if al > 0x01 {
                return set_result(cpu, Err(0x01));
            }
            let Some(sft) = file_of(cpu, cpu.bx()) else {
                return set_result(cpu, Err(0x06));
            };
            let offset = (cpu.cx() as u32) << 16 | cpu.dx() as u32;
            let len = (cpu.si() as u32) << 16 | cpu.di() as u32;
            let owner = lock_owner(cpu);
            let disk = &mut cpu.bus.disk;
            let result = if al == 0x00 {
                disk.lock_region(sft, owner, offset, len)
            } else {
                disk.unlock_region(sft, owner, offset, len)
            };
            match result {
                Ok(()) => cpu.set_cpu_flag(CpuFlags::CF, false),
                Err(code) => set_result(cpu, Err(code)),
            }
        }

        // AX = 5F07h, 5F08h: enable and disable drive DL (DOS 5+), which
        // DOS does itself, without a network: set or clear the physical
        // drive bit of its CDS. 0Fh for a drive without a DPB.
        0x5F if matches!(cpu.get_al(), 0x07 | 0x08) => {
            let enable = cpu.get_al() == 0x07;
            let drive = cpu.get_dl();
            let done = dos_data::set_drive_enabled(&mut cpu.bus, drive, enable);
            set_result(cpu, if done { Ok(cpu.ax()) } else { Err(0x0F) });
        }
        // AH = 5Fh: the rest go to the network redirector (redirection
        // mode, the redirection list, redirecting and cancelling
        // devices), and there is none: CF set, AX=0001h, as MS-DOS
        // answers without a network and DOSBox does. Left alone, CF
        // stays clear, and Windows 98's DOS Setup, which compares the
        // drive in its buffer with the entry it asked for and finds them
        // the same, takes every drive for a network one and says it
        // cannot create a temporary directory.
        0x5F => set_result(cpu, Err(0x01)),

        // AH = 60h: Canonical ("true") name of DS:SI into ES:DI.
        0x60 => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.si());
            let name = read_asciiz_string(&mut cpu.bus, addr);
            match cpu.bus.disk.qualify_path(&name) {
                Some(mut full) => {
                    // A slash that ends the name stays, as MS-DOS keeps
                    // it: "C:\GAMES\" is C:\GAMES\, "C:\GAMES\." C:\GAMES.
                    if ends_in_separator(&name) && !full.ends_with('\\') {
                        full.push('\\');
                    }
                    let dest = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
                    let full: Vec<u8> = full.bytes().take(127).chain(std::iter::once(0)).collect();
                    cpu.bus.guest_write_bytes(dest, &full);
                    // MS-DOS 6.22 returns with AX=005Ch ('\'), whatever
                    // the name.
                    set_result(cpu, Ok(0x005C));
                }
                None => set_result(cpu, Err(0x03)),
            }
        }

        // AX = 6300h: The lead byte table of double-byte character sets in
        // DS:SI, the ranges after its length word (empty for code page
        // 437). The other subfunctions, the interim console flag of Far
        // East DOS, do nothing in MS-DOS built without DBCS support
        // ($ECS_call in MS-DOS 4's GETSET.ASM): CF clear, AX and DL as
        // they came.
        0x63 => {
            if cpu.get_al() == 0x00 {
                cpu.set_ds(dos_data::SEGMENT);
                cpu.set_si(dos_data::DBCS_TABLE + 2);
            }
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH = 65h: Extended country information and character case
        // conversion.
        0x65 => match cpu.get_al() {
            // The information functions need CX >= 5 bytes of room at
            // ES:DI, or fail with error 1 as MS-DOS's $GetExtCntry does.
            // When they succeed, AX is the active code page (437), as
            // MS-DOS 6.22 and 7.10 return it.
            0x01..=0x1F if cpu.cx() < 5 => set_result(cpu, Err(0x01)),
            0x01 => {
                // Info ID 1, length, country 1, code page 437, then the
                // country information of AH=38h: as much of the 38 bytes
                // after the length word as CX leaves room for, with the
                // length word saying how many.
                let len = (cpu.cx() - 3).min(38);
                let mut data = [0u8; 41];
                data[0] = 0x01;
                data[1..3].copy_from_slice(&len.to_le_bytes());
                data[3..5].copy_from_slice(&1u16.to_le_bytes());
                data[5..7].copy_from_slice(&437u16.to_le_bytes());
                data[7..].copy_from_slice(&country_info(cpu));
                let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
                cpu.bus.guest_write_bytes(at, &data[..3 + len as usize]);
                cpu.set_cx(3 + len);
                set_result(cpu, Ok(437));
            }
            0x07 => {
                // Info ID 7 and a far pointer to the DBCS table, with its
                // length word.
                let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
                cpu.bus.guest_write_8(at, 0x07);
                cpu.bus.guest_write_32(at + 1, dos_data::far(dos_data::DBCS_TABLE));
                cpu.set_cx(5);
                set_result(cpu, Ok(437));
            }
            0x20 => {
                let upper = cpu.get_dl().to_ascii_uppercase();
                cpu.set_reg8(Register::DL, upper);
                cpu.set_cpu_flag(CpuFlags::CF, false);
            }
            0x21 | 0x22 => {
                let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
                let len = if cpu.get_al() == 0x21 { cpu.cx() as usize } else { usize::MAX };
                for i in 0..len {
                    let at = addr.wrapping_add(i as u32);
                    let b = cpu.bus.guest_read_8(at);
                    if (len == usize::MAX && b == 0) || cpu.bus.guest_faulted() {
                        break;
                    }
                    cpu.bus.guest_write_8(at, b.to_ascii_uppercase());
                }
                cpu.set_cpu_flag(CpuFlags::CF, false);
            }
            _ => set_result(cpu, Err(0x01)),
        },

        // AH = 66h: Get (AL=1) or set (AL=2) the global code page.
        0x66 => {
            if cpu.get_al() == 0x01 {
                cpu.set_bx(437);
                cpu.set_dx(437);
            }
            cpu.set_cpu_flag(CpuFlags::CF, false);
        }

        // AH = 67h: Room for BX handles in the running process's table.
        0x67 => {
            let (psp, count) = (cpu.current_psp, cpu.bx());
            let result = dos_files::set_handle_count(&mut cpu.bus, psp, count);
            set_result(cpu, result.map(|()| cpu.ax()));
        }

        // AH = 68h / 6Ah: Commit file. Nothing to do.
        0x68 | 0x6A => cpu.set_cpu_flag(CpuFlags::CF, false),

        // AX = 6C00h: Extended open/create. BL = access mode, DL = action
        // (low nibble: file exists, 0 fail / 1 open / 2 replace; high
        // nibble: file missing, 0 fail / 1 create), DS:SI = name. Returns
        // the handle in AX and the action taken in CX.
        0x6C => {
            let addr = cpu.get_physical_addr(cpu.ds(), cpu.si());
            let filename = read_asciiz_string(&mut cpu.bus, addr);
            // Whatever the action, before the name is looked up.
            if ends_in_separator(&filename) {
                set_result(cpu, Err(0x03));
                return;
            }
            let mode = cpu.get_reg8(Register::BL);
            let action = cpu.get_dl();
            let filename = match action {
                // To open the file there, and only that.
                0x01 => match glide_file(cpu, filename, mode) {
                    Some(filename) => filename,
                    None => return,
                },
                _ => filename,
            };
            if action & 0x0F == 2 || action >> 4 == 1 {
                cpu.bus.disk.look_again();
            }
            let exists = cpu.bus.disk.is_file(&filename);
            let psp = cpu.current_psp;
            // An open to write or a replace isn't for a file a Windows
            // process has loaded (`in_use`).
            let result = match (exists, action & 0x0F, action >> 4) {
                (true, 1, _) => writing(cpu, &filename, mode)
                    .and_then(|()| cpu.bus.disk.open_file(&filename, mode, psp))
                    .map(|h| (h, 1)),
                (true, 2, _) => in_use(cpu, &filename)
                    .and_then(|()| cpu.bus.disk.create_file(&filename, psp))
                    .map(|h| (h, 3)),
                (true, _, _) => Err(0x50),
                (false, _, 1) => cpu.bus.disk.create_file(&filename, psp).map(|h| (h, 2)),
                (false, _, _) => Err(0x02),
            };
            match result.and_then(|(sft, taken)| attach(cpu, sft).map(|handle| (sft, handle, taken))) {
                Ok((sft, handle, taken)) => {
                    let bytes = if taken == 1 { diskio::OPEN_BYTES } else { diskio::CREATE_BYTES };
                    file_io(cpu, sft, bytes, None);
                    cpu.set_cx(taken);
                    set_result(cpu, Ok(handle));
                }
                Err(e) => {
                    let asked = match (action >> 4, mode & 3) {
                        (1, _) => Asked::Create,
                        (_, 0) => Asked::Read,
                        _ => Asked::Write,
                    };
                    file_trouble::failed(cpu, asked, &filename, e as u32);
                    crate::ultrasnd::looked_for(cpu, &filename);
                    set_result(cpu, Err(e));
                }
            }
        }

        // AX = 71xxh: the long file name functions of Windows 95, there
        // while a Windows program runs (`lfn`).
        0x71 => super::lfn::call(cpu),

        // AX = 73xxh: MS-DOS 7's FAT32 functions, from DOS 7.00 on, and at
        // any version while a FAT32 drive is mounted.
        0x73 => fat32_function(cpu, cpu.get_al()),

        _ => {
            // Match DOSBox's default behaviour for unknown INT 21h
            // functions: clear AL, leave AH and CF alone. This keeps
            // callers on the "function not supported" fallback path
            // (including MicroProse's mirror-AX TSR probes, AX=FFFFh /
            // BFBFh). Don't pretend to load files here — that convinces
            // the game its TSR serviced the call and it stops doing the
            // plain INT 21h AH=3Fh reads DOSBox-running VGAME relies on.
            let al_val = cpu.get_al();
            cpu.set_reg8(Register::AL, 0);
            cpu.bus.log_string(&format!(
                "[DOS] Unhandled INT 21h AH={:02X} AL={:02X} BX={:04X} CX={:04X} DX={:04X} DS={:04X} ES={:04X} SI={:04X} DI={:04X}",
                ah,
                al_val,
                cpu.bx(), cpu.cx(), cpu.dx(), cpu.ds(), cpu.es(), cpu.si(), cpu.di()
            ));
        }
    }
}

crate::state_fields!(ConLine { buffer, text });

/// Access denied (05h) for the file `name` while a Windows process has it
/// loaded as its program or a DLL: Windows 98 keeps those files open,
/// and a delete, a rename, a create over it or an open for writing fails,
/// whatever program asks (fixtures/probe-delete-running-program). In
/// compatibility mode (AH=3Ch, AL=01h or 02h of AH=3Dh) DOS asks INT 24h
/// first; Fail, what Windows answers for its programs, comes to this, as
/// the built-in DOS calls no INT 24h handler (#3083). An InstallShield 3
/// setup depends on it: its helper deletes the engine's file in a loop
/// that ends once the engine has, and the engine starts itself again
/// from that file to run another setup.
fn in_use(cpu: &mut Cpu, name: &str) -> Result<(), u8> {
    if crate::win32::kernel32::loaded_module(cpu, name) {
        return Err(0x05);
    }
    Ok(())
}

/// `in_use` for an open with the DOS access mode `mode` (AL of AH=3Dh, BL
/// of AH=6Ch) that writes: write only (1) or read and write (2).
fn writing(cpu: &mut Cpu, name: &str, mode: u8) -> Result<(), u8> {
    if mode & 0x03 == 0 {
        return Ok(());
    }
    in_use(cpu, name)
}

/// INT 21h AX=73xxh, the FAT32 functions of MS-DOS 7: AL=00h locks and
/// flushes a drive, 02h fills in its extended drive parameter block, 03h
/// its free space in 32-bit numbers, and (from 7.10) 05h reads or writes
/// its sectors as INT 25h/26h do. Below DOS 7, AX=7300h and CF set, as
/// DOS 6 answers, and 0018h for what isn't there.
///
/// With a FAT32 drive mounted they are there whatever version programs
/// are told, as MS-DOS 7.1 has them under SETVER: only a DOS with these
/// functions can have such a drive, and its DPB (AH=32h) is MS-DOS 7.1's,
/// with 0 sectors per FAT, which only AX=7302h completes. Windows 98
/// Setup's disk check reads a FAT32 C: this way.
fn fat32_function(cpu: &mut Cpu, al: u8) {
    let version = cpu.bus.dos_version;
    let drive = |cpu: &Cpu, dl: u8| if dl == 0 { cpu.bus.disk.get_current_drive() } else { dl - 1 };
    let fat32 = (0..26).any(|d| cpu.bus.disk.layout(d).is_some_and(|l| l.fat32.is_some()));
    let result: Result<(), u16> = match al {
        _ if !version.at_least(7, 0) && !fat32 => Err(0x7300),
        0x00 if cpu.get_reg8(Register::CL) < 2 => {
            let cl = cpu.get_reg8(Register::CL);
            cpu.set_ax(cl as u16);
            Ok(())
        }
        0x02 => {
            let drive = drive(cpu, cpu.get_reg8(Register::DL));
            extended_dpb(cpu, drive)
        }
        0x03 => extended_free_space(cpu),
        0x05 if cpu.cx() == 0xFFFF && (version.at_least(7, 10) || fat32) => {
            let drive = drive(cpu, cpu.get_reg8(Register::DL));
            super::int25::sector_access(cpu, drive, cpu.si() & 1 != 0, true)
        }
        _ => Err(0x0018),
    };
    match result {
        Ok(()) => cpu.set_cpu_flag(CpuFlags::CF, false),
        Err(error) => {
            cpu.set_ax(error);
            cpu.set_cpu_flag(CpuFlags::CF, true);
        }
    }
}

/// AX=7302h: the extended DPB of `drive` (0 = A:) at ES:DI, CX bytes of
/// room: its length (3Dh), the DPB of DOS 4, and FAT32's fields after it.
fn extended_dpb(cpu: &mut Cpu, drive: u8) -> Result<(), u16> {
    const SIZE: u16 = 0x3D;
    if cpu.cx() < SIZE + 2 {
        return Err(0x0018);
    }
    if matches!(cpu.bus.disk.drive_kind(drive), None | Some(crate::disk::DriveKind::CdRom)) {
        return Err(0x000F);
    }
    let layout = cpu.bus.disk.layout(drive).ok_or(0x000Fu16)?;
    let (free, next_free) = match cpu.bus.disk.fat_volume(drive) {
        Some(volume) => (volume.free_clusters(), volume.next_free()),
        // A hard disk's folder may hold more than its DPB's clusters.
        None => {
            let space = cpu.bus.disk.get_disk_free_space32(drive + 1);
            (
                space.map_or(u32::MAX, |space| space.1.min(layout.clusters)),
                2,
            )
        }
    };
    let mut dpb = [0u8; SIZE as usize + 2];
    dpb[..2].copy_from_slice(&SIZE.to_le_bytes());
    let base = crate::dos_data::address(crate::dos_data::dpb(drive));
    for (i, byte) in dpb[2..2 + 0x18].iter_mut().enumerate() {
        *byte = cpu.bus.read_8(base + i);
    }
    let fat32 = layout.fat32;
    let mut put = |at: usize, bytes: &[u8]| dpb[2 + at..2 + at + bytes.len()].copy_from_slice(bytes);
    put(0x18, &[0]); // accessed
    put(0x19, &u32::MAX.to_le_bytes()); // next DPB
    put(0x1D, &(next_free.min(0xFFFF) as u16).to_le_bytes());
    put(0x1F, &free.to_le_bytes());
    put(0x23, &fat32.map_or(0, |f| f.ext_flags).to_le_bytes());
    put(0x25, &fat32.map_or(0xFFFF, |f| f.fsinfo).to_le_bytes());
    put(0x27, &fat32.map_or(0xFFFF, |f| f.backup_boot).to_le_bytes());
    put(0x29, &layout.first_data_sector().to_le_bytes());
    put(0x2D, &(layout.clusters + 1).to_le_bytes());
    put(0x31, &layout.sectors_per_fat.to_le_bytes());
    put(0x35, &fat32.map_or(0, |f| f.root_cluster).to_le_bytes());
    put(0x39, &next_free.to_le_bytes());
    let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
    cpu.bus.guest_write_bytes(at, &dpb);
    Ok(())
}

/// AX=7303h: the free space of the drive DS:DX names ("C:\\") into the
/// structure at ES:DI, CX bytes of room, in 32-bit numbers.
fn extended_free_space(cpu: &mut Cpu) -> Result<(), u16> {
    const SIZE: usize = 0x2C;
    if (cpu.cx() as usize) < SIZE {
        return Err(0x0018);
    }
    let addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
    let path = read_asciiz_string(&mut cpu.bus, addr);
    let drive = match path.as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => letter.to_ascii_uppercase() - b'A' + 1,
        [b'\\', ..] | [] => 0,
        _ => return Err(0x000F),
    };
    let (spc, free, bps, total) = cpu.bus.disk.get_disk_free_space32(drive)?;
    let mut info = [0u8; SIZE];
    let fields = [spc, bps, free, total, free.saturating_mul(spc), total.saturating_mul(spc), free, total];
    info[..2].copy_from_slice(&(SIZE as u16).to_le_bytes());
    for (i, value) in fields.into_iter().enumerate() {
        info[4 + 4 * i..8 + 4 * i].copy_from_slice(&value.to_le_bytes());
    }
    let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
    cpu.bus.guest_write_bytes(at, &info);
    cpu.set_ax(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::cpu::{Cpu, CpuFlags};
    use std::path::PathBuf;

    #[test]
    fn the_redirector_functions_fail_without_a_network() {
        let mut cpu = Cpu::new(PathBuf::from("."));
        for ax in [0x5F00, 0x5F02, 0x5F03] {
            cpu.set_ax(ax);
            cpu.set_bx(0);
            cpu.set_cpu_flag(CpuFlags::CF, false);
            crate::interrupts::handle_hle(&mut cpu, 0x21);
            assert!(cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", ax);
            assert_eq!(cpu.ax(), 0x0001, "invalid function, AX={:04X}", ax);
        }
    }

    #[test]
    fn enabling_and_disabling_a_drive_needs_no_network() {
        let mut cpu = Cpu::new(PathBuf::from("."));
        crate::dos_data::write(&mut cpu.bus);
        let cds_flags = |cpu: &mut Cpu| {
            cpu.set_ax(0x5200);
            crate::interrupts::handle_hle(cpu, 0x21);
            let lol = cpu.get_physical_addr(cpu.es(), cpu.bx());
            let cds = cpu.bus.read_32(lol + 0x16);
            let at = cpu.get_physical_addr((cds >> 16) as u16, cds as u16);
            cpu.bus.read_16(at + 2 * 0x58 + 0x43)
        };
        for (ax, physical) in [(0x5F08, 0), (0x5F07, 0x4000)] {
            cpu.set_ax(ax);
            cpu.set_dx(2); // C:
            crate::interrupts::handle_hle(&mut cpu, 0x21);
            assert!(!cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", ax);
            assert_eq!(cds_flags(&mut cpu) & 0x4000, physical, "AX={:04X}", ax);
        }
        cpu.set_ax(0x5F07);
        cpu.set_dx(26); // past Z:
        crate::interrupts::handle_hle(&mut cpu, 0x21);
        assert!(cpu.get_cpu_flag(CpuFlags::CF));
        assert_eq!(cpu.ax(), 0x000F, "invalid drive");
    }
}
