//! INT 21h AX=71xxh: the long file name functions that Windows 95 and 98
//! give the DOS calls of the programs they run, Windows 3.1 programs and
//! DOS boxes alike. They take and give long names; the 8.3 functions
//! they stand beside keep to 8.3 names.
//!
//! The built-in Windows has them while a Windows program runs
//! (`Win32::active`). At the DOS prompt the machine is plain MS-DOS,
//! which answers AX=7100h with CF set, as without Windows. Instalit's
//! setups (Shadow of the Horned Rat's) take a machine that runs Windows
//! 95 programs to have them and use nothing else for their files.

use crate::cpu::{Cpu, CpuFlags};
use crate::win32::convert;
use crate::win32::kernel32::path;
use crate::win32::object::{self, FindEntry, Kind};

/// The size of the find data 714Eh and 714Fh fill in: WIN32_FIND_DATA's,
/// its names in DOS's code page.
const FIND_DATA: usize = 318;
const FIND_NAME: u32 = 44;
const FIND_SHORT_NAME: u32 = 304;

/// The attributes a search finds only when asked for them.
const HIDDEN_SYSTEM_DIRECTORY: u32 = 0x16;
const DIRECTORY: u32 = 0x10;

/// 71A0h's file system flags: case is kept, names are stored in Unicode,
/// and these functions are there (FS_CASE_IS_PRESERVED,
/// FS_UNICODE_STORED_ON_DISK, FS_LFN_APIS), as VFAT's are.
const VFAT_FLAGS: u16 = 0x4006;
/// The longest name and path, NULs included, VFAT takes.
const MAX_NAME: u16 = 255;
const MAX_PATH: u16 = 260;

/// INT 21h AX=71xxh, AL the function.
pub(super) fn call(cpu: &mut Cpu) {
    if !cpu.bus.win32.active() {
        return unsupported(cpu);
    }
    // The calls make and find names as Windows 9x's VFAT does for a
    // long-name call (`DiskController::long_name_call`).
    let was = cpu.bus.disk.set_long_name_call(true);
    let al = cpu.get_al();
    match al {
        // Make, remove and change to a directory (DS:DX).
        0x39 | 0x3A => as_dos(cpu, al, 0),
        0x3B => change_directory(cpu),
        0x41 => delete(cpu),
        0x43 => attributes(cpu),
        0x47 => current_directory(cpu),
        0x4E => find_first(cpu),
        0x4F => find_next(cpu),
        // Rename DS:DX to ES:DI, as AH=56h.
        0x56 => as_dos(cpu, 0x56, 0),
        0x60 => true_name(cpu),
        // Extended open or create (DS:SI, BX, CX, DX), as AX=6C00h.
        0x6C | 0xA9 => as_dos(cpu, 0x6C, 0),
        0xA0 => volume_information(cpu),
        0xA1 => find_close(cpu),
        0xA6 => handle_information(cpu),
        0xA7 => time_conversion(cpu),
        _ => unsupported(cpu),
    }
    cpu.bus.disk.set_long_name_call(was);
}

/// AX=7100h and CF set: a function that isn't there.
fn unsupported(cpu: &mut Cpu) {
    cpu.set_ax(0x7100);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

fn fail(cpu: &mut Cpu, code: u32) {
    cpu.set_ax(code as u16);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

fn succeed(cpu: &mut Cpu) {
    cpu.set_cpu_flag(CpuFlags::CF, false);
}

/// Run the 8.3 function AH=`ah`, AL=`al` on the same registers, which
/// takes the long names as they are in a long-name call.
fn as_dos(cpu: &mut Cpu, ah: u8, al: u8) {
    cpu.set_ax(u16::from_be_bytes([ah, al]));
    super::int21::dispatch(cpu, ah);
}

/// The name at `seg:off`, in DOS's code page.
fn name_at(cpu: &mut Cpu, seg: u16, off: u16) -> String {
    let at = cpu.get_physical_addr(seg, off);
    let bytes = super::utils::read_asciiz_bytes(&mut cpu.bus, at);
    crate::dosstr::from_bytes(&bytes)
}

/// Write `text` and a NUL at `seg:off`, at most `size` bytes with it.
fn put_name(cpu: &mut Cpu, seg: u16, off: u16, text: &str, size: usize) {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.truncate(size.saturating_sub(1));
    bytes.push(0);
    let at = cpu.get_physical_addr(seg, off) as u32;
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// The full path of `path` with each name its long one, as 7160h CL=02h
/// gives it.
pub(crate) fn long_path(cpu: &Cpu, path: &str) -> String {
    let full = path::full_path(cpu, &path::dos_path(path));
    let mut parts = full.split('\\');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let dir = format!("{out}\\");
        let names = cpu.bus.disk.long_names(&dir).unwrap_or_default();
        // By its 8.3 name or its long one in any case, or by the alias
        // DOSBox's rule gave it (`DiskController::old_alias_entry`): the
        // entry's own long name, as it is on the drive.
        let found = names
            .iter()
            .find(|(long, short)| {
                short.eq_ignore_ascii_case(part) || long.eq_ignore_ascii_case(part)
            })
            .cloned()
            .or_else(|| cpu.bus.disk.old_alias_entry(&dir, part));
        out.push('\\');
        out.push_str(found.as_ref().map_or(part, |(long, _)| long.as_str()));
    }
    if out.len() == 2 {
        out.push('\\');
    }
    out
}

/// 713Bh: change to the directory DS:DX, by its long or its short name,
/// as SetCurrentDirectoryA does, but for the errors that are KERNEL32's
/// own (`path::enter_directory`). As AH=3Bh, it changes the directory of
/// the drive the name is on, and the current drive stays: "D:\SAVES"
/// from C: leaves C: current, where SetCurrentDirectoryA would go to D:.
fn change_directory(cpu: &mut Cpu) {
    let name = name_at(cpu, cpu.ds(), cpu.dx());
    let drive = cpu.bus.disk.get_current_drive();
    match path::enter_directory(cpu, &name) {
        Ok(()) => {
            cpu.bus.disk.set_current_drive(drive);
            succeed(cpu)
        }
        Err(code) => fail(cpu, code),
    }
}

/// 7141h: delete DS:DX. With SI=0 a file, as AH=41h deletes it; with
/// SI=1 every file its wildcards match whose attributes CL allows and
/// that has those CH requires.
fn delete(cpu: &mut Cpu) {
    if cpu.si() == 0 {
        return as_dos(cpu, 0x41, 0);
    }
    let name = path::dos_path(&name_at(cpu, cpu.ds(), cpu.dx()));
    let (allowed, required) = (cpu.cx() as u32 & 0xFF, cpu.cx() as u32 >> 8);
    let entries = match path::find_path(cpu, &name) {
        Ok(entries) => entries,
        Err(code) => return fail(cpu, code),
    };
    let full = path::full_path(cpu, &name);
    let dir = full
        .rsplit_once('\\')
        .map_or("", |(dir, _)| dir)
        .to_string();
    let mut deleted = false;
    for entry in entries
        .iter()
        .filter(|e| e.attributes & DIRECTORY == 0 && wanted(e, allowed, required))
    {
        let file = format!("{dir}\\{}", entry.name);
        // A program's file that a process has loaded stays (AH=41h).
        if crate::win32::kernel32::loaded_module(cpu, &file) {
            return fail(cpu, 0x05);
        }
        if let Err(code) = cpu.bus.disk.delete_file(&file) {
            return fail(cpu, code as u32);
        }
        deleted = true;
    }
    if deleted {
        succeed(cpu)
    } else {
        fail(cpu, 0x02)
    }
}

/// Whether a search with the attributes `allowed` and `required` finds
/// `entry`: hidden and system files and directories only when allowed,
/// and only those with every required attribute.
fn wanted(entry: &FindEntry, allowed: u32, required: u32) -> bool {
    entry.attributes & HIDDEN_SYSTEM_DIRECTORY & !allowed == 0
        && entry.attributes & required == required
}

/// 7143h: the attributes and times of the file DS:DX, by BL: 00h gets the
/// attributes in CX and 01h sets them, as AX=4300h and 4301h; 02h gets
/// its size, compressed as it is not, in DX:AX; 03h sets its last write
/// date and time (DI, CX) and 04h gets them; 05h and 07h set its last
/// access date and its creation time, which a FAT drive here doesn't
/// keep, and 06h and 08h get them as the last write's.
fn attributes(cpu: &mut Cpu) {
    let bl = cpu.bx() as u8;
    if bl <= 1 {
        return as_dos(cpu, 0x43, bl);
    }
    let name = name_at(cpu, cpu.ds(), cpu.dx());
    let full = path::full_path(cpu, &path::dos_path(&name));
    if bl == 3 {
        let (time, date) = (cpu.cx(), cpu.di());
        let psp = cpu.current_psp;
        let disk = &mut cpu.bus.disk;
        let result = disk.open_file(&full, 0x01, psp).and_then(|sft| {
            let set = disk.set_file_time(sft, time, date);
            disk.close_file(sft);
            set
        });
        return match result {
            Ok(()) => succeed(cpu),
            Err(code) => fail(cpu, code as u32),
        };
    }
    let entry = match path::find_path(cpu, &full) {
        Ok(mut entries) if entries.len() == 1 => entries.remove(0),
        Ok(_) => return fail(cpu, 0x02),
        Err(code) => return fail(cpu, code),
    };
    match bl {
        2 => {
            cpu.set_ax(entry.size as u16);
            cpu.set_dx((entry.size >> 16) as u16);
        }
        4 => {
            cpu.set_cx(entry.time);
            cpu.set_di(entry.date);
        }
        5 | 7 => {}
        6 => cpu.set_di(entry.date),
        8 => {
            cpu.set_cx(entry.time);
            cpu.set_di(entry.date);
            cpu.set_si(0);
        }
        _ => return fail(cpu, 0x01),
    }
    succeed(cpu)
}

/// 7147h: drive DL's current directory (0 the current drive), with long
/// names and no drive or first backslash, to DS:SI.
fn current_directory(cpu: &mut Cpu) {
    let drive = match cpu.get_dl() {
        0 => cpu.bus.disk.get_current_drive(),
        n => n - 1,
    };
    if !cpu.bus.disk.is_mounted(drive) {
        return fail(cpu, 0x0F);
    }
    let dir = path::current_directory(cpu, drive);
    let long = long_path(cpu, &dir);
    let rest = long.get(3..).unwrap_or("").to_string();
    put_name(cpu, cpu.ds(), cpu.si(), &rest, MAX_PATH as usize);
    succeed(cpu)
}

/// Write `entry` as the find data at ES:DI, its times as FILETIMEs or,
/// with SI=1, as DOS's time and date in the low double word.
fn put_find_data(cpu: &mut Cpu, entry: &FindEntry) {
    let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
    let mut data = vec![0u8; FIND_DATA];
    data[0..4].copy_from_slice(&entry.attributes.to_le_bytes());
    let time = if cpu.si() == 1 {
        u64::from(entry.time) | u64::from(entry.date) << 16
    } else {
        convert::dos_to_ticks(entry.date, entry.time).unwrap_or(0)
    };
    for i in 0..3 {
        data[4 + 8 * i..12 + 8 * i].copy_from_slice(&time.to_le_bytes());
    }
    data[32..36].copy_from_slice(&entry.size.to_le_bytes());
    let mut name = crate::dosstr::to_bytes(&entry.name);
    name.truncate(MAX_NAME as usize);
    let at_name = FIND_NAME as usize;
    data[at_name..at_name + name.len()].copy_from_slice(&name);
    let mut short = crate::dosstr::to_bytes(&entry.short);
    short.truncate(13);
    let at_short = FIND_SHORT_NAME as usize;
    data[at_short..at_short + short.len()].copy_from_slice(&short);
    cpu.bus.guest_write_bytes(at, &data);
}

/// 714Eh: the first entry the name DS:DX matches whose attributes CL
/// allows and that has those CH requires, to the find data at ES:DI;
/// AX the search's handle for 714Fh and 71A1h, CX 0 (every name came
/// over from Unicode).
fn find_first(cpu: &mut Cpu) {
    // As FindFirstFileA takes it (`path_arg`), as the other calls here do.
    let name = path::dos_path(&name_at(cpu, cpu.ds(), cpu.dx()));
    let (allowed, required) = (cpu.cx() as u32 & 0xFF, cpu.cx() as u32 >> 8);
    let found = path::find_path(cpu, &name);
    cpu.bus.log_listing_notes();
    let mut entries: Vec<FindEntry> = match found {
        Ok(entries) => entries
            .into_iter()
            .filter(|e| wanted(e, allowed, required))
            .collect(),
        Err(code) => return fail(cpu, code),
    };
    if entries.is_empty() {
        return fail(cpu, 0x12);
    }
    let first = entries.remove(0);
    put_find_data(cpu, &first);
    let handle = object::create(cpu, Kind::Find { entries }, None);
    cpu.set_ax(handle as u16);
    cpu.set_cx(0);
    succeed(cpu)
}

/// The entries left of the search BX, or None when BX isn't one.
fn search(cpu: &mut Cpu) -> Option<&mut Vec<FindEntry>> {
    let id = object::resolve(cpu, cpu.bx() as u32)?;
    match object::objects(cpu).get_mut(id) {
        Some(object::Object {
            kind: Kind::Find { entries },
            ..
        }) => Some(entries),
        _ => None,
    }
}

/// 714Fh: the next entry of the search BX to the find data at ES:DI, or
/// error 12h when there are no more.
fn find_next(cpu: &mut Cpu) {
    let next = match search(cpu) {
        None => return fail(cpu, 0x06),
        Some(entries) if entries.is_empty() => return fail(cpu, 0x12),
        Some(entries) => entries.remove(0),
    };
    put_find_data(cpu, &next);
    cpu.set_cx(0);
    succeed(cpu)
}

/// 71A1h: the search BX ends.
fn find_close(cpu: &mut Cpu) {
    if search(cpu).is_none() {
        return fail(cpu, 0x06);
    }
    object::close(cpu, cpu.bx() as u32);
    succeed(cpu)
}

/// 7160h: the full path of DS:SI to ES:DI, by CL: 00h as it is named,
/// 01h with each name its 8.3 one, 02h with each its long one. 01h and
/// 02h read the names on the drive, so they fail for a name that isn't
/// there: error 3 when its directory isn't there either, else error 2.
/// An empty name or one with wildcards names no entry and gets error 2.
/// GetShortPathNameA, which Windows 95 makes of 01h, gives 2 for a
/// missing directory too and 87 for an empty name, and takes a wildcard
/// as the first name that matches it. Instalit's setups keep a string
/// as it is when 01h fails for it: a program item's name ("Uninstall")
/// is no path.
fn true_name(cpu: &mut Cpu) {
    let name = name_at(cpu, cpu.ds(), cpu.si());
    let full = path::full_path(cpu, &path::dos_path(&name));
    let drive = full.as_bytes()[0].to_ascii_uppercase().wrapping_sub(b'A');
    if !cpu.bus.disk.is_mounted(drive) {
        return fail(cpu, 0x0F);
    }
    if matches!(cpu.cx() as u8, 1 | 2) {
        if name.is_empty() || path::has_wildcards(&name) {
            return fail(cpu, 0x02);
        }
        if !cpu.bus.disk.exists(path::trim_slash(&full)) {
            let code = path::not_found(cpu, &full);
            return fail(cpu, code);
        }
    }
    let out = match cpu.cx() as u8 {
        0 => full,
        1 => path::short_path(cpu, &full),
        2 => long_path(cpu, &full),
        _ => return fail(cpu, 0x01),
    };
    put_name(cpu, cpu.es(), cpu.di(), &out, MAX_PATH as usize);
    succeed(cpu)
}

/// 71A0h: the file system of the root DS:DX: its name to ES:DI (CX
/// bytes), its flags in BX, the longest name in CX and path in DX.
fn volume_information(cpu: &mut Cpu) {
    let root = name_at(cpu, cpu.ds(), cpu.dx());
    let drive = match root.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => d.to_ascii_uppercase() - b'A',
        _ => cpu.bus.disk.get_current_drive(),
    };
    let Some(kind) = cpu.bus.disk.drive_kind(drive) else {
        return fail(cpu, 0x0F);
    };
    let name = if kind == crate::disk::DriveKind::CdRom {
        "CDFS"
    } else {
        "FAT"
    };
    let size = cpu.cx() as usize;
    if size > 0 {
        put_name(cpu, cpu.es(), cpu.di(), name, size);
    }
    cpu.set_bx(VFAT_FLAGS);
    cpu.set_cx(MAX_NAME);
    cpu.set_dx(MAX_PATH);
    succeed(cpu)
}

/// 71A6h: BY_HANDLE_FILE_INFORMATION of the file handle BX to DS:DX:
/// its attributes, times, size and one link. The volume's serial number
/// and the file's index are 0.
fn handle_information(cpu: &mut Cpu) {
    let Some(sft) = super::int21::file_of(cpu, cpu.bx()) else {
        return fail(cpu, 0x06);
    };
    let disk = &cpu.bus.disk;
    let (Ok((time, date)), Some(size)) = (disk.file_time(sft), disk.file_size(sft)) else {
        return fail(cpu, 0x06);
    };
    let ticks = convert::dos_to_ticks(date, time).unwrap_or(0);
    let mut data = [0u8; 52];
    data[0..4].copy_from_slice(&0x20u32.to_le_bytes());
    for i in 0..3 {
        data[4 + 8 * i..12 + 8 * i].copy_from_slice(&ticks.to_le_bytes());
    }
    data[36..40].copy_from_slice(&size.to_le_bytes());
    data[40..44].copy_from_slice(&1u32.to_le_bytes());
    let at = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
    cpu.bus.guest_write_bytes(at, &data);
    succeed(cpu)
}

/// 71A7h: BL=00h turns the FILETIME at DS:SI into DOS's time (CX), date
/// (DX) and hundredths of seconds (BH); BL=01h turns those into a
/// FILETIME at ES:DI.
fn time_conversion(cpu: &mut Cpu) {
    match cpu.bx() as u8 {
        0 => {
            let at = cpu.get_physical_addr(cpu.ds(), cpu.si()) as u32;
            let low = cpu.bus.guest_read_32(at) as u64;
            let ticks = low | (cpu.bus.guest_read_32(at + 4) as u64) << 32;
            let Some((date, time)) = convert::ticks_to_dos(ticks) else {
                return fail(cpu, 0x01);
            };
            // The odd second DOS's time leaves out, in hundredths.
            let hundredths = (ticks / 100_000 % 200) as u16;
            cpu.set_cx(time);
            cpu.set_dx(date);
            cpu.set_bx(hundredths << 8 | (cpu.bx() & 0xFF));
        }
        1 => {
            let Some(ticks) = convert::dos_to_ticks(cpu.dx(), cpu.cx()) else {
                return fail(cpu, 0x01);
            };
            let ticks = ticks + u64::from(cpu.bx() >> 8) * 100_000;
            let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
            cpu.bus.guest_write_bytes(at, &ticks.to_le_bytes());
        }
        _ => return fail(cpu, 0x01),
    }
    succeed(cpu)
}
