//! Files: CreateFileA and the functions on the handles it gives, and the
//! 16-bit era's _lopen, _lread and OpenFile on top of them. Files go
//! through DOS's file table (`DiskController`) as INT 21h's do: a file
//! object holds its entry there and closes it when the last handle goes
//! (object.rs). The standard handles are DOS's handles 0, 1 and 2 of the
//! DOS process the programs run in.

use super::path::{self, ERROR_FILE_EXISTS, ERROR_FILENAME_EXCED_RANGE};
use super::virtual_memory::allows;
use super::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_HANDLE,
    ERROR_INVALID_PARAMETER, FALSE, INVALID_HANDLE_VALUE, TRUE, set_error, string_at,
};
use crate::cpu::Cpu;
use crate::disk::{CharDevice, DriveKind};
use crate::file_trouble::{self, Asked};
use crate::win32::object::{self, Kind};
use crate::win32::thread::{self, Wait};

pub(crate) const GENERIC_READ: u32 = 0x8000_0000;
pub(crate) const GENERIC_WRITE: u32 = 0x4000_0000;

/// CreateFileA's dispositions.
pub(crate) const CREATE_NEW: u32 = 1;
pub(crate) const CREATE_ALWAYS: u32 = 2;
pub(crate) const OPEN_EXISTING: u32 = 3;
pub(crate) const OPEN_ALWAYS: u32 = 4;
pub(crate) const TRUNCATE_EXISTING: u32 = 5;

/// FILE_SHARE_READ and FILE_SHARE_WRITE, and DOS's sharing modes.
pub(crate) const FILE_SHARE_READ: u32 = 1;
pub(crate) const FILE_SHARE_WRITE: u32 = 2;

/// GetFileType's answers.
const FILE_TYPE_UNKNOWN: u32 = 0;
const FILE_TYPE_DISK: u32 = 1;
const FILE_TYPE_CHAR: u32 = 2;

const FILE_ATTRIBUTE_READONLY: u32 = 0x01;

const ERROR_INVALID_FUNCTION: u32 = 1;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
pub(super) const ERROR_SHARING_VIOLATION: u32 = 32;
/// FILE_SHARE_DELETE, which Windows 95 doesn't have.
const FILE_SHARE_DELETE: u32 = 4;
const ERROR_LOCK_VIOLATION: u32 = 33;
const ERROR_NEGATIVE_SEEK: u32 = 131;
const ERROR_BAD_NETPATH: u32 = 53;
const ERROR_IO_INCOMPLETE: u32 = 996;
pub(super) const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_BAD_PATHNAME: u32 = 161;
const ERROR_GEN_FAILURE: u32 = 31;
const STATUS_PENDING: u32 = 0x103;

/// What _lopen, _lread and the others return when they fail.
const HFILE_ERROR: u32 = 0xFFFF_FFFF;

/// How much of a read or write goes to DOS at a time: DOS counts bytes
/// in 16 bits, and the program's length is its own.
pub(super) const CHUNK: u32 = 0x8000;

/// How often a thread waiting for a line typed at the console looks for
/// keys, in microseconds.
const KEY_POLL: u64 = 10_000;

/// What a handle of a file or device is.
#[derive(Clone, Copy)]
pub(crate) struct Open {
    /// Its entry in DOS's file table.
    pub sft: u16,
    /// GENERIC_READ and GENERIC_WRITE, as it was opened.
    pub access: u32,
    /// DOS's handle for a standard handle (0, 1 or 2), or 0FFFFh.
    pub dos: u16,
}

/// The open file or device `handle` is a handle of: a file CreateFileA
/// opened or one of DOS's handles.
pub(crate) fn open_of(cpu: &mut Cpu, handle: u32) -> Option<Open> {
    match object::kind_of(cpu, handle)? {
        Kind::File { sft, access, .. } => Some(Open {
            sft,
            access,
            dos: 0xFFFF,
        }),
        Kind::Dos { handle: dos } => {
            let psp = cpu.bus.win32.psp;
            let sft =
                crate::win32::dos(cpu, |cpu| crate::dos_files::sft_of(&mut cpu.bus, psp, dos))?;
            Some(Open {
                sft,
                access: GENERIC_READ | GENERIC_WRITE,
                dos,
            })
        }
        _ => None,
    }
}

/// The open file of `handle`, or with the last error set, None.
fn open_or_fail(cpu: &mut Cpu, handle: u32) -> Option<Open> {
    let open = open_of(cpu, handle);
    if open.is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
    }
    open
}

/// Whether the open file `sft` is the console.
fn is_console(cpu: &Cpu, sft: u16) -> bool {
    cpu.bus.disk.handle_device(sft) == Some(CharDevice::Con)
}

/// Fail with the DOS error `code`, whose Win32 code is the same number
/// (2 file not found, 3 path not found, 5 access denied, ...).
pub(super) fn dos_error(cpu: &mut Cpu, code: u8) -> u32 {
    set_error(cpu, code as u32);
    FALSE
}

/// Open the file `name` through DOS as CreateFileA does, with `access`,
/// `share` and `disposition`, as its file table's entry and whether it was
/// there already; or the error, which is noted (`file_trouble`).
pub(crate) fn open_file(
    cpu: &mut Cpu,
    name: &str,
    access: u32,
    share: u32,
    disposition: u32,
) -> Result<(u16, bool), u32> {
    // The checks before the open and the open itself look the name up once.
    cpu.bus.disk.start_look();
    let opened = open_through_dos(cpu, name, access, share, disposition);
    cpu.bus.disk.end_look();
    if let Err(code) = opened {
        let asked = match disposition {
            CREATE_NEW | CREATE_ALWAYS | OPEN_ALWAYS => Asked::Create,
            _ if access & GENERIC_WRITE != 0 => Asked::Write,
            _ => Asked::Read,
        };
        file_trouble::failed(cpu, asked, name, code);
    }
    opened
}

fn open_through_dos(
    cpu: &mut Cpu,
    name: &str,
    access: u32,
    share: u32,
    disposition: u32,
) -> Result<(u16, bool), u32> {
    // There is no network, and Windows 95 has no \\?\ or \\.\ namespace
    // for drives; it opens no directory, so a name that ends in a slash
    // is a path that isn't found, but for a drive's root, which is denied.
    if name.starts_with("\\\\") || name.starts_with("//") {
        return Err(ERROR_BAD_NETPATH);
    }
    if name.is_empty() || path::has_bad_characters(cpu, name) {
        return Err(ERROR_BAD_PATHNAME);
    }
    if path::names_wildcards(cpu, name) {
        return Err(path::ERROR_FILE_NOT_FOUND);
    }
    if let [_, b':', b'\\' | b'/'] = name.as_bytes() {
        return Err(ERROR_ACCESS_DENIED);
    }
    if name.ends_with(['\\', '/']) {
        return Err(super::ERROR_PATH_NOT_FOUND);
    }
    let name = path::win32_path(cpu, name);
    let psp = cpu.bus.win32.psp;
    let mut mode = match access & (GENERIC_READ | GENERIC_WRITE) {
        GENERIC_WRITE => 1,
        x if x == GENERIC_READ | GENERIC_WRITE => 2,
        _ => 0,
    };
    // DOS's sharing modes: deny both, deny write, deny read, deny none.
    mode |= match share & (FILE_SHARE_READ | FILE_SHARE_WRITE) {
        0 => 0x10,
        FILE_SHARE_READ => 0x20,
        FILE_SHARE_WRITE => 0x30,
        _ => 0x40,
    };
    let disk = &mut cpu.bus.disk;
    if let Some(device) = disk.device(&name) {
        // A serial port opens through VCOMM: one the machine has, once.
        let port = device.com_port();
        if let Some(n) = port {
            super::comm::may_open(cpu, n)?;
        }
        let sft = cpu
            .bus
            .disk
            .win32_open_call(|disk| disk.open_file(&name, mode, psp))
            .map_err(|e| e as u32)?;
        if let Some(n) = port
            && !super::comm::open(cpu, sft, n)
        {
            cpu.bus.disk.close_file(sft);
            return Err(ERROR_GEN_FAILURE);
        }
        return Ok((sft, true));
    }
    if matches!(disposition, CREATE_NEW | CREATE_ALWAYS | OPEN_ALWAYS) {
        disk.look_again();
    }
    if disk.is_directory(&name) {
        return Err(ERROR_ACCESS_DENIED);
    }
    let exists = disk.is_file(&name);
    // CREATE_NEW fails for the file's being there, open or not, and an open
    // that would write to a read-only file for that attribute. Only then
    // does the sharing count (fixtures/probe-temp-file-name).
    if exists && disposition == CREATE_NEW {
        return Err(ERROR_FILE_EXISTS);
    }
    if exists && sharing_violation(cpu, &name, access, share) {
        return Err(if write_refused(cpu, &name, access, disposition) {
            ERROR_ACCESS_DENIED
        } else {
            ERROR_SHARING_VIOLATION
        });
    }
    let create = match disposition {
        CREATE_NEW | CREATE_ALWAYS => true,
        OPEN_ALWAYS => !exists,
        OPEN_EXISTING | TRUNCATE_EXISTING => false,
        _ => return Err(ERROR_INVALID_PARAMETER),
    };
    // Its files can take entries past DOS's FILES=, as on Windows 9x.
    let result = cpu.bus.disk.win32_open_call(|disk| {
        if create {
            // A new file's name keeps the case it is given, as on
            // Windows 9x.
            return disk.long_name_call(|disk| disk.create_file(&name, psp));
        }
        let sft = disk.open_file(&name, mode, psp)?;
        if disposition == TRUNCATE_EXISTING
            && let Err(e) = disk.set_file_size(sft, 0)
        {
            disk.close_file(sft);
            return Err(e);
        }
        Ok(sft)
    });
    result.map(|sft| (sft, exists)).map_err(|e| e as u32)
}

/// Whether opening the file `name` with `access` and `disposition` fails
/// with access denied whoever has it open: it would write to a read-only
/// file or empty one. On a host folder mounted read-only every file counts
/// as read-only (`DiskController::get_file_attribute`), but an open to read
/// and write opens to read alone there (`open_or_create`), so only the
/// sharing can refuse that one.
pub(super) fn write_refused(cpu: &Cpu, name: &str, access: u32, disposition: u32) -> bool {
    let empties = matches!(disposition, CREATE_ALWAYS | TRUNCATE_EXISTING);
    if access & GENERIC_WRITE == 0 && !empties {
        return false;
    }
    let disk = &cpu.bus.disk;
    let attributes = u32::from(disk.get_file_attribute(name).unwrap_or(0));
    let writable = disk.drive_of(name).is_some_and(|d| disk.is_writable(d));
    attributes & FILE_ATTRIBUTE_READONLY != 0 && (writable || empties || access & GENERIC_READ == 0)
}

/// A handle of a new file object for the open file `sft`.
pub(crate) fn new_file(cpu: &mut Cpu, sft: u16, access: u32, share: u32) -> u32 {
    let kind = Kind::File {
        sft,
        access: access & (GENERIC_READ | GENERIC_WRITE),
        share: share & (FILE_SHARE_READ | FILE_SHARE_WRITE),
        old_locks: Default::default(),
    };
    object::create(cpu, kind, None)
}

/// Whether the file `name` is open with access or sharing that opening it
/// with `access` and `share` conflicts with: each handle's access must be
/// what the others share. Windows 95 takes no access as reading. Files on
/// a CD aren't checked (`DiskController::on_cd`). The file of a program
/// or DLL a process has loaded can't be opened for writing
/// (`loaded_module`), nor without sharing reading, as Windows has it open
/// for reading (fixtures/probe-temp-file-name). An open metafile's file
/// opens without sharing reading: Windows' answer there wasn't probed.
pub(super) fn sharing_violation(cpu: &mut Cpu, name: &str, access: u32, share: u32) -> bool {
    if access & GENERIC_WRITE != 0 && loaded_module(cpu, name) {
        return true;
    }
    let disk = &cpu.bus.disk;
    let drive = disk.drive_of(name);
    let on_cd = drive.and_then(|d| disk.drive_kind(d)) == Some(DriveKind::CdRom);
    if share & FILE_SHARE_READ == 0
        && !on_cd
        && loaded_module(cpu, name)
        && !metafiles_file(cpu, name)
    {
        return true;
    }
    let reading = |access: u32| match access & (GENERIC_READ | GENERIC_WRITE) {
        0 => GENERIC_READ,
        access => access,
    };
    let conflicts = |access: u32, share: u32| {
        (access & GENERIC_READ != 0 && share & FILE_SHARE_READ == 0)
            || (access & GENERIC_WRITE != 0 && share & FILE_SHARE_WRITE == 0)
    };
    let disk = &cpu.bus.disk;
    let key = disk.file_key(name);
    let access = reading(access);
    cpu.bus
        .win32
        .objects
        .objects
        .iter()
        .flatten()
        .any(|o| match o.kind {
            Kind::File {
                sft,
                access: theirs,
                share: their_share,
                ..
            } if disk.handle_device(sft).is_none()
                && !disk.on_cd(sft)
                && disk.handle_key(sft) == Some(key) =>
            {
                conflicts(reading(theirs), share) || conflicts(access, their_share)
            }
            _ => false,
        })
}

/// Whether the file `name` is that of a program or DLL a process has
/// loaded from it. Windows 9x keeps those open while they are loaded, and
/// opening one for writing fails with ERROR_SHARING_VIOLATION: Windows 98
/// SE's IMAGEHLP can't rebase a DLL the program has loaded
/// (`win32_imagehlp_tests.rs`). Deleting or renaming one fails with
/// access denied, through KERNEL32 and DOS alike, and so does a DOS open
/// for writing (fixtures/probe-delete-running-program). The built-in
/// DLLs aren't loaded from their files.
///
/// The same goes for the file of a metafile GetEnhMetaFileA opened, until
/// its handle is deleted (fixtures/probe-enh-metafile).
///
/// `name` is found as the call running now finds it, and a module's path,
/// which has long names as GetModuleFileNameA gives it, as a long-name
/// call finds it: a DOS call's "C:\PROGRA~1\GAME\GAME.EXE" is the file
/// of a module loaded as "C:\Program Files\Game\GAME.EXE".
///
/// DOS's creates, deletes, renames and opens for writing ask this too,
/// so while no process has a module from a file, as while a DOS program
/// runs alone, the name isn't looked up on the disk at all.
pub(crate) fn loaded_module(cpu: &mut Cpu, name: &str) -> bool {
    let bus = &mut cpu.bus;
    let paths = bus
        .win32
        .processes
        .iter()
        .flat_map(|p| &p.modules)
        .filter(|m| m.flags & crate::win32::loader::BUILTIN == 0)
        .map(|m| &m.path)
        .chain(crate::win32::gdi32::emf::files(&bus.win32.gdi));
    one_of(&mut bus.disk, name, paths)
}

/// Whether `name` is the file of a metafile GetEnhMetaFileA has open
/// (`loaded_module`).
fn metafiles_file(cpu: &mut Cpu, name: &str) -> bool {
    let bus = &mut cpu.bus;
    let paths = crate::win32::gdi32::emf::files(&bus.win32.gdi);
    one_of(&mut bus.disk, name, paths)
}

/// Whether `name`, found as the call running now finds it, is one of the
/// files `paths`, found as a long-name call finds them
/// (`loaded_module`): not looked up at all without any.
fn one_of<'a>(
    disk: &mut crate::disk::DiskController,
    name: &str,
    paths: impl Iterator<Item = &'a String>,
) -> bool {
    let mut paths = paths.peekable();
    if paths.peek().is_none() {
        return false;
    }
    let key = disk.file_key(name);
    disk.long_name_call(|disk| paths.any(|path| disk.file_key(path) == key))
}

/// CreateFileA(name, access, share, security, disposition, flags,
/// template): a handle of the file or device, or INVALID_HANDLE_VALUE.
/// The last error is ERROR_ALREADY_EXISTS when CREATE_ALWAYS or
/// OPEN_ALWAYS found the file there. The other dispositions leave it as
/// it was (fixtures/probe-temp-file-name), and an empty name gives
/// ERROR_BAD_PATHNAME, as on Windows 98 SE (`fixtures/probe-shlwapi-url`).
/// Windows 95 does no overlapped I/O on files; FILE_FLAG_OVERLAPPED is
/// taken and does nothing.
pub(super) fn create_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, super::ERROR_PATH_NOT_FOUND);
        return Some(INVALID_HANDLE_VALUE);
    }
    let name = string_at(cpu, args[0])?;
    create_file_named(cpu, &name, args)
}

/// CreateFileA of the file `name`, with the other arguments of `args`.
pub(super) fn create_file_named(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let &[_, access, share, _, disposition, flags, _] = args else {
        unreachable!()
    };
    if name.is_empty() {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(INVALID_HANDLE_VALUE);
    }
    // A VxD's name opens it whatever the other arguments say.
    match super::device::open(cpu, name, disposition, flags) {
        Some(crate::win32::vxdldr::Opened::Done(vxd)) => {
            return Some(vxd.unwrap_or_else(|code| {
                set_error(cpu, code);
                INVALID_HANDLE_VALUE
            }));
        }
        // The VxD's code runs; the open returns when it does.
        Some(crate::win32::vxdldr::Opened::Running) => return None,
        None => {}
    }
    if !(CREATE_NEW..=TRUNCATE_EXISTING).contains(&disposition)
        || (disposition == TRUNCATE_EXISTING && access & GENERIC_WRITE == 0)
        || share & FILE_SHARE_DELETE != 0
    {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(INVALID_HANDLE_VALUE);
    }
    match open_file(cpu, name, access, share, disposition) {
        Ok((sft, existed)) => {
            if !existed && flags & FILE_ATTRIBUTE_READONLY != 0 {
                let name = path::win32_path(cpu, name);
                let _ = cpu.bus.disk.set_file_attribute(&name, 0x01);
            }
            if flags & FILE_FLAG_OVERLAPPED != 0 {
                super::comm::set_overlapped(cpu, sft);
            }
            let handle = new_file(cpu, sft, access, share);
            if matches!(disposition, CREATE_ALWAYS | OPEN_ALWAYS) {
                set_error(cpu, if existed { ERROR_ALREADY_EXISTS } else { 0 });
            }
            Some(handle)
        }
        Err(code) => {
            set_error(cpu, code);
            Some(INVALID_HANDLE_VALUE)
        }
    }
}

/// The running thread waits for keys typed at the console, then calls
/// the function again: `read_console` asked for that the DOS way
/// (`hle_wait`), which a Win32 thread does by sleeping.
pub(super) fn wait_for_keys(cpu: &mut Cpu) {
    let deadline = Some(cpu.bus.clock.now_micros() + KEY_POLL);
    retry_at(cpu, deadline);
}

/// The running thread sleeps until `deadline` (the clock's microseconds),
/// then calls the function it is in again.
pub(crate) fn retry_at(cpu: &mut Cpu, deadline: Option<u64>) {
    cpu.hle_retry = false;
    cpu.idle = false;
    cpu.set_eip(cpu.eip().wrapping_sub(crate::win32::TRAP_LEN));
    thread::block(
        cpu,
        Wait {
            deadline,
            ..Wait::default()
        },
    );
}

/// Read at most `n` bytes from the console as a line typed at it: the
/// bytes, or None when the thread waits for keys.
pub(super) fn read_console_line(cpu: &mut Cpu, n: u32) -> Option<Vec<u8>> {
    // The key DOS keeps the line being typed under: no DS:DX of a DOS
    // call is in the ROM.
    let key = (crate::win32::ROM_SEG, 0xFFFF);
    let line = crate::win32::dos(cpu, |cpu| {
        crate::interrupts::int21::read_console(cpu, n as usize, key)
    });
    if line.is_none() {
        wait_for_keys(cpu);
    }
    line
}

/// A bad buffer or invalid handle clears the byte count even when
/// the caller gave an OVERLAPPED (fixtures/probe-win98-pipe).
fn io_failure(cpu: &mut Cpu, done: u32, error: u32) -> Option<u32> {
    if done != 0 {
        cpu.bus.guest_write_32(done, 0);
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    set_error(cpu, error);
    Some(FALSE)
}

/// Windows 98 SE distinguishes an event from a stale handle. Both
/// clear the count. Leave other objects on the existing error path.
fn failed_open(cpu: &mut Cpu, handle: u32, done: u32) -> Option<u32> {
    let Some(id) = object::resolve(cpu, handle).filter(|_| handle != INVALID_HANDLE_VALUE) else {
        return io_failure(cpu, done, ERROR_INVALID_HANDLE);
    };
    if matches!(object::objects(cpu).get(id)?.kind, Kind::Event { .. }) {
        return io_failure(cpu, done, ERROR_ACCESS_DENIED);
    }
    set_error(cpu, ERROR_INVALID_HANDLE);
    Some(FALSE)
}

/// ReadFile(handle, buffer, n, read, overlapped): up to `n` bytes, the
/// count read to `*read`. At the end of a file it reads none and
/// succeeds. From the console it reads a line, as DOS does. Windows 95
/// fails a read with an OVERLAPPED on a file with ERROR_INVALID_PARAMETER.
pub(super) fn read_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, buffer, n, read, overlapped] = args else {
        unreachable!()
    };
    // Windows 9x checks the buffer first, without a page fault.
    if n != 0 && (buffer == 0 || !allows(cpu, buffer, n, true)) {
        return io_failure(cpu, read, ERROR_INVALID_PARAMETER);
    }
    if let Some(id) = super::pipe::endpoint(cpu, handle) {
        return super::pipe::transfer(cpu, id, args, super::pipe::Operation::Read);
    }
    let Some(open) = open_of(cpu, handle) else {
        return failed_open(cpu, handle, read);
    };
    if open.access & GENERIC_READ == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    }
    let device = cpu.bus.disk.handle_device(open.sft);
    if overlapped != 0 && device.is_none() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    if read != 0 && !cpu.bus.guest_probe(read, 4, true) {
        return None;
    }
    // A read of a file at its end reads no bytes and changes nothing but
    // the count it writes, which an idle proof can follow
    // (`idle::pure_call`), as it follows Smacker's read-ahead calling it
    // at the end of a movie until the last frame's time. Not a read that
    // empties a file a create call left for its first use, nor one of a
    // device. It reads nothing but its arguments (`idle::reads_arguments`).
    let follow = *cpu.bus.observe.on && device.is_none() && !cpu.bus.disk.settles(open.sft);
    if !super::comm::can_be_done(cpu, open.sft, overlapped) {
        return None;
    }
    let (count, error) = read_open(cpu, open, buffer, n)?;
    // One of 0 characters leaves it alone (fixtures/probe-comm-events, 6i).
    if n != 0 {
        super::comm::done_in_call(cpu, open.sft, overlapped, count);
    }
    if read != 0 {
        cpu.bus.guest_write_32(read, count);
    }
    if follow && count == 0 && error.is_none() {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
    }
    Some(result(cpu, error))
}

/// TRUE, or with the error `error` set, FALSE.
fn result(cpu: &mut Cpu, error: Option<u32>) -> u32 {
    match error {
        None => TRUE,
        Some(code) => {
            set_error(cpu, code);
            FALSE
        }
    }
}

/// Read up to `n` bytes of the open file `open` to `buffer`: the count
/// read, and the error that stopped it. None if a page isn't there, or
/// the thread waits for keys.
fn read_open(cpu: &mut Cpu, open: Open, buffer: u32, n: u32) -> Option<(u32, Option<u32>)> {
    if !cpu.bus.guest_probe(buffer, n as usize, true) {
        return None;
    }
    if let Some(i) = super::comm::port_of_file(cpu, open.sft) {
        return super::comm::read(cpu, i, buffer, n);
    }
    if is_console(cpu, open.sft) {
        let line = read_console_line(cpu, n)?;
        cpu.bus.guest_write_bytes(buffer, &line);
        return Some((line.len() as u32, None));
    }
    if io_locked(cpu, open, n, false) {
        return Some((0, Some(ERROR_LOCK_VIOLATION)));
    }
    let mut count = 0u32;
    while count < n {
        let len = (n - count).min(CHUNK);
        match crate::interrupts::int21::read_open_file(cpu, open.sft, len as usize) {
            Ok(bytes) => {
                cpu.bus
                    .guest_write_bytes(buffer.wrapping_add(count), &bytes);
                count += bytes.len() as u32;
                if (bytes.len() as u32) < len {
                    break;
                }
            }
            Err(code) => return Some((count, Some(code as u32))),
        }
    }
    Some((count, None))
}

/// WriteConsoleA: Windows 98 SE refuses a pipe even where WriteFile can
/// write to it, and a file (case nc4 of fixtures/probe-dos-starts-windows).
pub(super) fn write_console(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(id) = super::pipe::endpoint(cpu, args[0]) {
        return super::pipe::transfer(cpu, id, args, super::pipe::Operation::Console);
    }
    if open_of(cpu, args[0]).is_some() && super::console::console_of(cpu, args[0]).is_none() {
        return io_failure(cpu, args[3], ERROR_INVALID_HANDLE);
    }
    write_file(cpu, args)
}

/// WriteFile: `n` bytes at `buffer` to `handle`, the count written to
/// `*written` (when it isn't NULL). Writing no bytes to a file sets its
/// end where the file pointer is, as DOS does. A full disk writes fewer
/// bytes, and succeeds.
pub(super) fn write_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, buffer, n, written, overlapped] = args else {
        unreachable!()
    };
    if let Some(id) = super::pipe::endpoint(cpu, handle) {
        if n != 0 && buffer != 0 && !allows(cpu, buffer, n, false) {
            return io_failure(cpu, written, ERROR_INVALID_PARAMETER);
        }
        return super::pipe::transfer(cpu, id, args, super::pipe::Operation::Write);
    }
    // Windows 9x checks the buffer first, without a page fault. It
    // reports writing all of a NULL buffer, and writes nothing here.
    if n != 0 && buffer == 0 && open_or_fail(cpu, handle).is_some() {
        if written != 0 {
            cpu.bus.guest_write_32(written, n);
        }
        return Some(TRUE);
    }
    if n != 0 && buffer != 0 && !allows(cpu, buffer, n, false) {
        return io_failure(cpu, written, ERROR_INVALID_PARAMETER);
    }
    let Some(open) = open_of(cpu, handle) else {
        return failed_open(cpu, handle, written);
    };
    if open.access & GENERIC_WRITE == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    }
    let device = cpu.bus.disk.handle_device(open.sft);
    if overlapped != 0 && device.is_none() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    if written != 0 && !cpu.bus.guest_probe(written, 4, true)
        || !super::comm::can_be_done(cpu, open.sft, overlapped)
    {
        return None;
    }
    let (count, error) = write_open(cpu, open, buffer, n)?;
    // A write of nothing is done in the call and leaves the OVERLAPPED
    // alone (fixtures/probe-comm-events, 6c).
    if n != 0 && super::comm::done_in_call(cpu, open.sft, overlapped, count) {
        // The port's driver sends them after the call.
        if written != 0 {
            cpu.bus.guest_write_32(written, 0);
        }
        set_error(cpu, super::comm::ERROR_IO_PENDING);
        return Some(FALSE);
    }
    if written != 0 {
        cpu.bus.guest_write_32(written, count);
    }
    Some(result(cpu, error))
}

/// Write `n` bytes at `buffer` to the open file `open`, or with none set
/// its end at its pointer: the count written, and the error that stopped
/// it. None if a page isn't there.
fn write_open(cpu: &mut Cpu, open: Open, buffer: u32, n: u32) -> Option<(u32, Option<u32>)> {
    // All of it is there before any of it is written.
    if !cpu.bus.guest_probe(buffer, n as usize, false) {
        return None;
    }
    if let Some(i) = super::comm::port_of_file(cpu, open.sft) {
        return super::comm::write(cpu, i, buffer, n);
    }
    if io_locked(cpu, open, n, true) {
        return Some((0, Some(ERROR_LOCK_VIOLATION)));
    }
    let mut count = 0u32;
    let mut error = None;
    if n == 0 && cpu.bus.disk.handle_device(open.sft).is_none() {
        let disk = &mut cpu.bus.disk;
        let end = disk.position(open.sft).unwrap_or(0);
        if let Err(code) = disk.set_file_size(open.sft, end)
            && code != 0x27
        {
            error = Some(code as u32);
        }
    }
    while count < n {
        let len = (n - count).min(CHUNK);
        let mut data = vec![0u8; len as usize];
        cpu.bus
            .guest_read_bytes(buffer.wrapping_add(count), &mut data);
        if cpu.bus.guest_faulted() {
            return None;
        }
        let (dos, sft) = (open.dos, open.sft);
        let result = crate::win32::dos(cpu, |cpu| {
            crate::interrupts::int21::write_open_file(cpu, dos, sft, &data)
        });
        match result {
            Ok(done) => {
                count += done as u32;
                if (done as u32) < len {
                    break;
                }
            }
            Err(code) => {
                error = Some(code as u32);
                break;
            }
        }
    }
    Some((count, error))
}

/// SetFilePointer(handle, low, high, method): move the file pointer by
/// the distance `low` (with `*high` above it if `high` isn't NULL) from
/// the start, the pointer or the end. Its new place's low 32 bits, and
/// high ones to `*high`; 0FFFFFFFFh with an error.
pub(super) fn set_file_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, low, high, method] = args else {
        unreachable!()
    };
    let Some(open) = open_or_fail(cpu, handle) else {
        return Some(0xFFFF_FFFF);
    };
    let distance = if high == 0 {
        low as i32 as i64
    } else {
        let high = cpu.bus.guest_read_32(high);
        if cpu.bus.guest_faulted() {
            return None;
        }
        ((high as u64) << 32 | low as u64) as i64
    };
    if method > 2 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0xFFFF_FFFF);
    }
    let disk = &mut cpu.bus.disk;
    // A seek that leaves the pointer where it was (a query of it, or a seek
    // to where it is) changes nothing but the last error, which an idle
    // proof can follow (`idle::pure_call`), unless it empties a file a
    // create call left for its first use. Without `high` it reads nothing
    // but its arguments (`idle::reads_arguments`).
    let from = (*cpu.bus.observe.on && !disk.settles(open.sft))
        .then(|| disk.position(open.sft))
        .flatten();
    let base = match method {
        0 => 0,
        1 => disk.position(open.sft).unwrap_or(0) as i64,
        _ => size_of(disk, open.sft) as i64,
    };
    let Some(to) = base.checked_add(distance).filter(|&to| to >= 0) else {
        set_error(cpu, ERROR_NEGATIVE_SEEK);
        return Some(0xFFFF_FFFF);
    };
    match disk.seek_file(open.sft, to, 0) {
        Ok(at) => {
            if high != 0 {
                cpu.bus.guest_write_32(high, (at >> 32) as u32);
            }
            set_error(cpu, 0);
            if from == Some(at) {
                crate::idle::pure_call(cpu, None);
                if high == 0 {
                    crate::idle::reads_arguments(cpu);
                }
            }
            Some(at as u32)
        }
        Err(code) => {
            set_error(cpu, code as u32);
            Some(0xFFFF_FFFF)
        }
    }
}

/// The size of the open file `sft` (`DiskController::file_size`).
fn size_of(disk: &crate::disk::DiskController, sft: u16) -> u32 {
    disk.file_size(sft).unwrap_or(0)
}

/// GetFileSize(handle, high): the size's low 32 bits, its high ones (0)
/// to `*high`.
pub(super) fn get_file_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(0xFFFF_FFFF);
    };
    if args[1] != 0 {
        cpu.bus.guest_write_32(args[1], 0);
    }
    set_error(cpu, 0);
    Some(size_of(&cpu.bus.disk, open.sft))
}

/// Disk files, character devices and anonymous pipes.
pub(super) fn get_file_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::pipe::endpoint(cpu, args[0]).is_some() {
        return Some(3); // FILE_TYPE_PIPE
    }
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(FILE_TYPE_UNKNOWN);
    };
    Some(match cpu.bus.disk.handle_device(open.sft) {
        Some(_) => FILE_TYPE_CHAR,
        None => FILE_TYPE_DISK,
    })
}

/// PeekNamedPipe(handle, buffer, size, read, available, left): what a
/// pipe holds, without taking it. It fails and writes nothing for handles
/// that aren't pipes (fixtures/probe-kernel32-win98): ERROR_INVALID_HANDLE
/// for a file, the console, the pseudo-handles of GetCurrentThread and
/// GetCurrentProcess and a handle that isn't open; ERROR_ACCESS_DENIED for
/// the other kernel objects, as for an event, a mutex, a semaphore and a
/// file mapping. Windows 98 SE gives it too for an anonymous pipe's write
/// end. The probe didn't try a thread's or a process's own handle, a
/// search's, a change notification's, a snapshot's or a VxD's: a VxD's
/// gets ERROR_INVALID_HANDLE, as CreateFileA opens it as it does a file,
/// and the others ERROR_ACCESS_DENIED.
pub(super) fn peek_named_pipe(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    if let Some(id) = super::pipe::endpoint(cpu, handle) {
        return super::pipe::peek(cpu, id, args);
    }
    let pseudo = handle == object::CURRENT_PROCESS || handle == object::CURRENT_THREAD;
    let error = match object::kind_of(cpu, handle) {
        _ if pseudo => ERROR_INVALID_HANDLE,
        None | Some(Kind::Dos { .. } | Kind::File { .. } | Kind::Vxd { .. }) => {
            ERROR_INVALID_HANDLE
        }
        Some(_) => ERROR_ACCESS_DENIED,
    };
    set_error(cpu, error);
    Some(FALSE)
}

/// Nothing is kept from the disk: there is nothing to write.
pub(super) fn flush_file_buffers(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match open_or_fail(cpu, args[0]) {
        Some(_) => TRUE,
        None => FALSE,
    })
}

/// The file ends where its pointer is: cut there, or grown with zeros.
pub(super) fn set_end_of_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(FALSE);
    };
    if open.access & GENERIC_WRITE == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    }
    if cpu.bus.disk.handle_device(open.sft).is_some() {
        return Some(TRUE);
    }
    let at = cpu.bus.disk.position(open.sft).unwrap_or(0);
    if resize_locked(cpu, open.sft, at.min(u32::MAX as u64) as u32) {
        set_error(cpu, ERROR_LOCK_VIOLATION);
        return Some(FALSE);
    }
    let disk = &mut cpu.bus.disk;
    match disk.set_file_size(open.sft, at) {
        Ok(()) => Some(TRUE),
        Err(code) => Some(dos_error(cpu, code)),
    }
}

/// The FILETIME of the open file `sft`'s DOS time and date.
fn file_ticks(cpu: &Cpu, sft: u16) -> u64 {
    let (time, date) = cpu.bus.disk.file_time(sft).unwrap_or((0, 0x21));
    crate::win32::convert::dos_to_ticks(date, time).unwrap_or(0)
}

fn write_ticks(cpu: &mut Cpu, at: u32, ticks: u64) {
    cpu.bus.guest_write_32(at, ticks as u32);
    cpu.bus.guest_write_32(at + 4, (ticks >> 32) as u32);
}

/// GetFileInformationByHandle(handle, info): BY_HANDLE_FILE_INFORMATION
/// of a disk file. Its times are all the one DOS keeps; its index a
/// number that tells the file apart.
pub(super) fn get_file_information_by_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(FALSE);
    };
    let disk = &cpu.bus.disk;
    let Some(entry) = disk.sft_entry(open.sft).filter(|e| e.device.is_none()) else {
        set_error(cpu, ERROR_INVALID_FUNCTION);
        return Some(FALSE);
    };
    let attributes = disk.handle_attributes(open.sft).unwrap_or(0x20);
    let serial = disk
        .volume_serial(entry.drive)
        .unwrap_or(crate::interrupts::int21::VOLUME_SERIAL + entry.drive as u32);
    let key = disk.handle_key(open.sft).unwrap_or(0);
    let ticks = file_ticks(cpu, open.sft);
    let at = args[1];
    if !cpu.bus.guest_probe(at, 52, true) {
        return None;
    }
    cpu.bus.guest_write_32(at, attributes);
    for time in 0..3 {
        write_ticks(cpu, at + 4 + 8 * time, ticks);
    }
    let fields = [serial, 0, entry.size, 1, (key >> 32) as u32, key as u32];
    for (i, value) in fields.into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 28 + 4 * i as u32, value);
    }
    Some(TRUE)
}

/// GetFileTime(handle, created, accessed, written): the file's one DOS
/// time, for each that isn't NULL.
pub(in crate::win32) fn get_file_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(FALSE);
    };
    let ticks = file_ticks(cpu, open.sft);
    for &at in &args[1..] {
        if at != 0 {
            write_ticks(cpu, at, ticks);
        }
    }
    Some(TRUE)
}

/// SetFileTime(handle, created, accessed, written): the time of the last
/// write becomes the file's DOS time (`DiskController::set_file_time`),
/// which a file on a disk image keeps in its directory entry and a host
/// file as its modification time. The others aren't kept. As on Windows
/// 98 SE, a handle opened without GENERIC_WRITE fails with
/// ERROR_ACCESS_DENIED, the time is rounded up to an even second, as
/// its FAT driver stores it (19:20:01.5 becomes 19:20:02), and a time
/// before 1980 or after 2107 fails with ERROR_INVALID_DATA.
pub(super) fn set_file_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const ERROR_INVALID_DATA: u32 = 13;
    const TWO_SECONDS: u64 = 20_000_000;
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return Some(FALSE);
    };
    if open.access & GENERIC_WRITE == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    }
    if args[3] == 0 {
        return Some(TRUE);
    }
    let low = cpu.bus.guest_read_32(args[3]) as u64;
    let high = cpu.bus.guest_read_32(args[3] + 4) as u64;
    if cpu.bus.guest_faulted() {
        return None;
    }
    let rounded = (high << 32 | low)
        .div_ceil(TWO_SECONDS)
        .checked_mul(TWO_SECONDS);
    let Some((date, time)) = rounded.and_then(crate::win32::convert::ticks_to_dos) else {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(FALSE);
    };
    match cpu.bus.disk.set_file_time(open.sft, time, date) {
        Ok(()) => Some(TRUE),
        Err(code) => Some(dos_error(cpu, code)),
    }
}

/// The range of a lock: Windows 95 locks only below 4 GB, and takes a
/// lock of no bytes and does nothing.
fn lock_range(args: &[u32]) -> Result<Option<(u32, u32)>, u32> {
    let &[_, low, high, len, len_high] = args else {
        unreachable!()
    };
    if high != 0 || len_high != 0 || low.checked_add(len).is_none() {
        return Err(ERROR_INVALID_PARAMETER);
    }
    Ok((len != 0).then_some((low, len)))
}

/// LockFile and UnlockFile (with `lock` false): lock or unlock the bytes
/// `args` give of the file `args[0]` is a handle of. The locks are DOS's
/// (disk/locks.rs), as on Windows 95 and 98, where VSHARE keeps one set
/// for each file whoever opened it: DOS programs, Win16 tasks and Win32
/// processes. A lock is the process's, through the handle's object: no
/// other lock may have any of its bytes, and other processes, and the
/// process's own other opens of the file, neither read nor write them
/// (ERROR_LOCK_VIOLATION). It goes with UnlockFile of the same range
/// through the same object, when the object closes, and when the process
/// ends.
fn lock_or_unlock(cpu: &mut Cpu, args: &[u32], lock: bool) -> u32 {
    let Some(open) = open_or_fail(cpu, args[0]) else {
        return FALSE;
    };
    let range = match lock_range(args) {
        Ok(range) => range,
        Err(code) => return result(cpu, Some(code)),
    };
    let Some((offset, len)) = range else {
        return TRUE;
    };
    // The standard handles' files aren't locked.
    if open.dos != 0xFFFF {
        return TRUE;
    }
    let owner = crate::interrupts::int21::lock_owner(cpu);
    let disk = &mut cpu.bus.disk;
    // Either fails with DOS's error: an UnlockFile of bytes the process
    // didn't lock so through this object too, with ERROR_LOCK_VIOLATION,
    // as on Windows 98 SE (tests/win32/win32_file_lock_tests.rs).
    let done = if lock {
        disk.lock_region(open.sft, owner, offset, len)
    } else {
        disk.unlock_region(open.sft, owner, offset, len)
    };
    result(cpu, done.err().map(u32::from))
}

/// LockFile(handle, offset, offset high, length, length high).
pub(super) fn lock_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(lock_or_unlock(cpu, args, true))
}

/// UnlockFile: a lock of just these bytes goes.
pub(super) fn unlock_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(lock_or_unlock(cpu, args, false))
}

/// Whether a read (`write` false) or a write of `n` bytes at the pointer
/// of `open` by the running process reaches bytes another holder's lock
/// has: Windows 95 and 98 then fail the whole call with
/// ERROR_LOCK_VIOLATION and move no bytes.
pub(crate) fn io_locked(cpu: &Cpu, open: Open, n: u32, write: bool) -> bool {
    cpu.bus.disk.has_locks() && {
        let owner = crate::interrupts::int21::lock_owner(cpu);
        cpu.bus.disk.io_locked(open.sft, owner, n, write)
    }
}

/// Whether making the file open at `sft` end at `size` (SetEndOfFile,
/// MSVCRT's `_chsize`) reaches bytes another holder's lock has. A cut
/// is checked as WriteFile of no bytes at `size` is, and growing as a
/// write of the zeros from the old end up to `size`.
pub(crate) fn resize_locked(cpu: &Cpu, sft: u16, size: u32) -> bool {
    let disk = &cpu.bus.disk;
    disk.has_locks() && {
        let owner = crate::interrupts::int21::lock_owner(cpu);
        let end = size_of(disk, sft);
        match size.checked_sub(end) {
            Some(grow) if grow > 0 => disk.io_locked_at(sft, owner, end as u64, grow, true),
            _ => disk.io_locked_at(sft, owner, size as u64, 0, true),
        }
    }
}

/// GetOverlappedResult(handle, overlapped, transferred, wait): Windows
/// 95 does overlapped I/O on no files, so only the devices' (none) have
/// results: the handle must be one, and the OVERLAPPED's status says the
/// rest.
pub(super) fn get_overlapped_result(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, overlapped, transferred, _] = args else {
        unreachable!()
    };
    let Some(open) = open_or_fail(cpu, handle) else {
        return Some(FALSE);
    };
    if super::comm::port_of_file(cpu, open.sft).is_some() {
        return super::comm::overlapped_result(cpu, args);
    }
    let status = cpu.bus.guest_read_32(overlapped);
    let count = cpu.bus.guest_read_32(overlapped + 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if status == STATUS_PENDING {
        set_error(cpu, ERROR_IO_INCOMPLETE);
        return Some(FALSE);
    }
    cpu.bus.guest_write_32(transferred, count);
    if status != 0 {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    Some(TRUE)
}

/// ReadFileEx and WriteFileEx: Windows 95 has them for serial ports alone,
/// which have no overlapped I/O here.
pub(super) fn file_ex(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_INVALID_PARAMETER);
    Some(FALSE)
}

/// LockFileEx and UnlockFileEx: Windows 95 has stubs that fail.
pub(super) fn lock_file_ex(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(FALSE)
}

/// Windows 95 gives a process as many handles as it asks for.
pub(super) fn set_handle_count(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0])
}

/// The access _lopen's and OpenFile's modes ask for: OF_READ,
/// OF_WRITE, OF_READWRITE, and FILE_SHARE_* for their sharing modes.
fn of_access(mode: u32) -> (u32, u32) {
    let access = match mode & 3 {
        1 => GENERIC_WRITE,
        2 => GENERIC_READ | GENERIC_WRITE,
        _ => GENERIC_READ,
    };
    let share = match mode & 0x70 {
        0x10 => 0,
        0x20 => FILE_SHARE_READ,
        0x30 => FILE_SHARE_WRITE,
        _ => FILE_SHARE_READ | FILE_SHARE_WRITE,
    };
    (access, share)
}

/// Open `name` for _lopen, _lcreat and OpenFile: a handle, or
/// HFILE_ERROR with the last error set.
fn open_hfile(cpu: &mut Cpu, name: &str, mode: u32, disposition: u32) -> u32 {
    let (access, share) = of_access(mode);
    match open_file(cpu, name, access, share, disposition) {
        Ok((sft, _)) => new_file(cpu, sft, access, share),
        Err(code) => {
            set_error(cpu, code);
            HFILE_ERROR
        }
    }
}

/// _lopen(name, mode): an existing file, for OF_READ, OF_WRITE or
/// OF_READWRITE.
pub(super) fn lopen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[0])?;
    Some(open_hfile(cpu, &name, args[1], OPEN_EXISTING))
}

/// _lcreat(name, attributes): the file made anew, empty, for reading and
/// writing; attribute 1 makes it read-only.
pub(super) fn lcreat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[0])?;
    let path = path::win32_path(cpu, &name);
    let existed = cpu.bus.disk.is_file(&path);
    let handle = open_hfile(cpu, &name, 2, CREATE_ALWAYS);
    if handle != HFILE_ERROR && existed {
        // As CreateFileA does (fixtures/probe-temp-file-name).
        set_error(cpu, ERROR_ALREADY_EXISTS);
    }
    if handle != HFILE_ERROR && args[1] & 1 != 0 {
        let name = path::win32_path(cpu, &name);
        let _ = cpu.bus.disk.set_file_attribute(&name, 0x01);
    }
    Some(handle)
}

/// _lclose(handle): 0, or HFILE_ERROR.
pub(super) fn lclose(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if object::close(cpu, args[0]) {
        Some(0)
    } else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        Some(HFILE_ERROR)
    }
}

/// _lread and _hread(handle, buffer, n): the count read, or HFILE_ERROR.
pub(super) fn lread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, buffer, n] = args else {
        unreachable!()
    };
    let Some(open) = open_or_fail(cpu, handle) else {
        return Some(HFILE_ERROR);
    };
    if open.access & GENERIC_READ == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(HFILE_ERROR);
    }
    match read_open(cpu, open, buffer, n)? {
        (count, None) => Some(count),
        (_, Some(code)) => {
            set_error(cpu, code);
            Some(HFILE_ERROR)
        }
    }
}

/// _lwrite and _hwrite(handle, buffer, n): the count written, or
/// HFILE_ERROR. No bytes set the file's end at its pointer.
pub(super) fn lwrite(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, buffer, n] = args else {
        unreachable!()
    };
    let Some(open) = open_or_fail(cpu, handle) else {
        return Some(HFILE_ERROR);
    };
    if open.access & GENERIC_WRITE == 0 {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(HFILE_ERROR);
    }
    match write_open(cpu, open, buffer, n)? {
        (count, None) => Some(count),
        (_, Some(code)) => {
            set_error(cpu, code);
            Some(HFILE_ERROR)
        }
    }
}

/// _llseek(handle, offset, origin): the new place, or HFILE_ERROR.
pub(super) fn llseek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_file_pointer(cpu, &[args[0], args[1], 0, args[2]])
}

/// OpenFile's styles.
const OF_PARSE: u32 = 0x0100;
const OF_DELETE: u32 = 0x0200;
const OF_CREATE: u32 = 0x1000;
const OF_EXIST: u32 = 0x4000;
/// OFSTRUCT's size, and the longest path it holds.
const OFSTRUCT: u32 = 136;
const OFS_MAXPATHNAME: usize = 128;

/// OpenFile(name, ofstruct, style): open, make, delete or look for the
/// file, the full path it has to the OFSTRUCT. A name without a
/// directory is looked for where SearchPathA looks. A handle; 1 for
/// OF_EXIST and OF_DELETE, which close the file again; HFILE_ERROR with
/// the error in the OFSTRUCT too, which stays as it was otherwise.
pub(super) fn open_file_16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, of, style] = args else {
        unreachable!()
    };
    let name = string_at(cpu, name)?;
    if name.is_empty() || path::has_bad_characters(cpu, &name) {
        set_error(cpu, ERROR_BAD_PATHNAME);
        cpu.bus.guest_write_16(of + 2, ERROR_BAD_PATHNAME as u16);
        return Some(HFILE_ERROR);
    }
    let found = if style & OF_CREATE == 0 && !name.contains(['\\', '/', ':']) {
        path::search(cpu, None, &name)
    } else {
        None
    };
    let full = found.unwrap_or_else(|| path::full_path(cpu, &name));
    if full.len() >= OFS_MAXPATHNAME {
        set_error(cpu, ERROR_FILENAME_EXCED_RANGE);
        cpu.bus
            .guest_write_16(of + 2, ERROR_FILENAME_EXCED_RANGE as u16);
        return Some(HFILE_ERROR);
    }
    if !cpu.bus.guest_probe(of, OFSTRUCT as usize, true) {
        return None;
    }
    let drive = full.as_bytes()[0].to_ascii_uppercase().wrapping_sub(b'A');
    let fixed = cpu.bus.disk.drive_kind(drive) == Some(DriveKind::HardDisk);
    let mut open_metafile = false;
    let result = if style & OF_PARSE != 0 {
        Ok(0)
    } else if style & OF_DELETE != 0 {
        let path = path::dos_path(&full);
        // The file of a metafile GetEnhMetaFileA has open stays, and
        // Windows 98 SE returns neither 1 nor HFILE_ERROR for it, but 16
        // in one probe and 52 in another, with error 5, and fills the
        // OFSTRUCT as for a deleted file but for nErrCode, 5
        // (fixtures/probe-enh-metafile, "OpenFile OF_DELETE while a
        // handle has it: 16 err 5" in results-win98se-86box.txt; "52 err
        // 00000005 cBytes 136 ... nErrCode 5 ... path "C:\PASS\B.EMF"" in
        // results-pass-win98se-86box.txt). What decides the value
        // wasn't found. Its fFixedDisk (223) and reserved words aren't
        // those of a deleted file, and the emulator puts what it does for
        // a deleted file there.
        if path::has_wildcards(&path) {
            Err(path::ERROR_FILE_NOT_FOUND)
        } else if metafiles_file(cpu, &path) {
            set_error(cpu, ERROR_ACCESS_DENIED);
            open_metafile = true;
            Ok(16)
        // A running program's or loaded DLL's file stays, as it does for
        // DeleteFileA and DOS (`loaded_module`).
        } else if loaded_module(cpu, &path) {
            Err(ERROR_ACCESS_DENIED)
        } else {
            let deleted = cpu.bus.disk.delete_file(&path);
            file_trouble::note_dos(cpu, Asked::Delete, &path, deleted)
                .map(|()| 1)
                .map_err(|e| e as u32)
        }
    } else {
        let disposition = if style & OF_CREATE != 0 {
            CREATE_ALWAYS
        } else {
            OPEN_EXISTING
        };
        // A file OF_CREATE makes is open for reading and writing,
        // whatever access the style asks for.
        let access = if style & OF_CREATE != 0 {
            style & !3 | 2
        } else {
            style
        };
        let handle = open_hfile(cpu, &full, access, disposition);
        if handle == HFILE_ERROR {
            Err(crate::win32::last_error(cpu))
        } else if style & OF_EXIST != 0 {
            object::close(cpu, handle);
            Ok(1)
        } else {
            Ok(handle)
        }
    };
    match result {
        Ok(handle) => {
            cpu.bus.guest_write_8(of, OFSTRUCT as u8);
            cpu.bus.guest_write_8(of + 1, fixed as u8);
            let code = if open_metafile { ERROR_ACCESS_DENIED } else { 0 };
            cpu.bus.guest_write_16(of + 2, code as u16);
            let mut bytes = crate::dosstr::to_bytes(&full);
            bytes.push(0);
            cpu.bus.guest_write_bytes(of + 8, &bytes);
            Some(handle)
        }
        Err(code) => {
            // The structure's size, drive and path stay as they were
            // (tests/win32/data/win98-path-wildcards.txt).
            set_error(cpu, code);
            cpu.bus.guest_write_16(of + 2, code as u16);
            Some(HFILE_ERROR)
        }
    }
}
