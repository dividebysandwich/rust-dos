//! Low-level I/O: the file descriptors (`_open`, `_read`, `_write`,
//! `_lseek`), each a handle and flags in the blocks `__pioinfo` points
//! to; files, directories and their names (`_stat`, `_findfirst`,
//! `_mkdir`, `_getcwd`).
//!
//! The handles are KERNEL32's: its file objects, opened as CreateFileA
//! opens them, or the standard handles, which are DOS's. They are read,
//! written and moved through DOS's file table (`dos_read`, `dos_write`)
//! as KERNEL32's ReadFile and WriteFile do.

use super::*;
use crate::disk::{CharDevice, DosDirEntry};
use crate::file_trouble::{self, Asked};
use crate::win32::kernel32;
use crate::win32::object::{self, FindEntry, Kind};

/// A descriptor's flags (`ioinfo.osfile`).
pub const FOPEN: u32 = 0x01;
pub const FEOFLAG: u32 = 0x02;
pub const FNOINHERIT: u32 = 0x10;
pub const FAPPEND: u32 = 0x20;
pub const FDEV: u32 = 0x40;
pub const FTEXT: u32 = 0x80;

/// `_open`'s flags.
pub const O_WRONLY: u32 = 0x0001;
pub const O_RDWR: u32 = 0x0002;
pub const O_APPEND: u32 = 0x0008;
const O_TEMPORARY: u32 = 0x0040;
const O_NOINHERIT: u32 = 0x0080;
pub const O_CREAT: u32 = 0x0100;
pub const O_TRUNC: u32 = 0x0200;
pub const O_EXCL: u32 = 0x0400;
pub const O_TEXT: u32 = 0x4000;
pub const O_BINARY: u32 = 0x8000;

/// `_stat`'s modes.
const S_IFDIR: u32 = 0x4000;
const S_IFCHR: u32 = 0x2000;
const S_IFREG: u32 = 0x8000;
const S_IREAD: u32 = 0x0100;
const S_IWRITE: u32 = 0x0080;
const S_IEXEC: u32 = 0x0040;

const EOF: u32 = u32::MAX;

/// Win32's errors.
pub(super) const ERROR_FILE_NOT_FOUND: u32 = 2;
pub(super) const ERROR_NO_MORE_FILES: u32 = 18;
const ERROR_PATH_NOT_FOUND: u32 = 3;
pub(super) const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_BUFFER_OVERFLOW: u32 = 111;
const ERROR_BAD_NETPATH: u32 = 53;
const ERROR_BAD_PATHNAME: u32 = 161;

/// Whether `handle` of `process` is a device (the console, NUL), for the
/// standard descriptors' flags when the process is made.
pub fn is_device(bus: &mut Bus, process: &super::super::Process, handle: u32) -> bool {
    let Some(id) = process.handles.of(handle) else {
        return false;
    };
    let sft = match bus.win32.objects.get(id).map(|o| o.kind.clone()) {
        Some(Kind::File { sft, .. }) => Some(sft),
        Some(Kind::Dos { handle: dos }) => {
            let psp = bus.win32.psp;
            let paging = bus.guest_paging.take();
            let sft = crate::dos_files::sft_of(bus, psp, dos);
            bus.guest_paging = paging;
            sft
        }
        _ => None,
    };
    sft.is_some_and(|sft| bus.disk.handle_device(sft).is_some())
}

// The descriptors, as MSVCRT keeps them: `__pioinfo` points to up to 64
// blocks of 32 `ioinfo`, each the descriptor's handle, its flags
// (`osfile`), the byte a text-mode read looked ahead at (`pipech`, LF for
// none), and a lock that is made when it is first taken. The blocks are on
// the runtime's heap: the first is made with the process, the next ones
// when a descriptor needs them. MSVCIRT reads a descriptor's flags there
// itself, and its entry `__badioinfo` for descriptor -1.

/// The bytes of a block of descriptors none of which is open.
pub fn fresh_block() -> Vec<u8> {
    let mut entry = [0u8; IOINFO_SIZE as usize];
    entry[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    entry[5] = b'\n';
    entry.repeat(IOINFO_BLOCK as usize)
}

/// `__badioinfo`'s bytes: those of a descriptor that isn't open.
pub fn bad_ioinfo() -> Vec<u8> {
    fresh_block()[..IOINFO_SIZE as usize].to_vec()
}

/// The address of descriptor `fd`'s `ioinfo`. None for a descriptor past
/// the blocks made so far.
fn entry(cpu: &mut Cpu, fd: u32) -> Option<u32> {
    if fd >= MAX_FDS {
        return None;
    }
    let block = read32(cpu, var_at(V_PIOINFO) + 4 * (fd / IOINFO_BLOCK))?;
    (block != 0).then_some(block + IOINFO_SIZE * (fd % IOINFO_BLOCK))
}

/// The address of descriptor `fd`'s `ioinfo`, with the blocks up to its
/// own made from the heap, as the probe saw MSVCRT 6 make a second block
/// for descriptor 32. None for a descriptor past `MAX_FDS`, or when there
/// is no memory for a block.
fn entry_made(cpu: &mut Cpu, fd: u32) -> Option<u32> {
    if fd >= MAX_FDS {
        return None;
    }
    for i in 0..=fd / IOINFO_BLOCK {
        let slot = var_at(V_PIOINFO) + 4 * i;
        if read32(cpu, slot)? == 0 {
            let block = heap_alloc(cpu, IOINFO_BLOCK * IOINFO_SIZE)?;
            put(cpu, block, &fresh_block())?;
            write32(cpu, slot, block)?;
        }
    }
    entry(cpu, fd)
}

/// The flags of descriptor `fd`, 0 for one that isn't open.
pub fn fd_flags(cpu: &mut Cpu, fd: u32) -> u32 {
    match entry(cpu, fd) {
        Some(at) => {
            let flags = cpu.bus.guest_read_8(at + 4) as u32;
            if cpu.bus.guest_faulted() { 0 } else { flags }
        }
        None => 0,
    }
}

/// The handle and flags of the open descriptor `fd`; None, errno EBADF,
/// if it isn't one.
pub fn fd_info(cpu: &mut Cpu, fd: u32) -> Option<(u32, u32)> {
    let flags = fd_flags(cpu, fd);
    if flags & FOPEN != 0
        && let Some(handle) = entry(cpu, fd).and_then(|at| read32(cpu, at))
    {
        return Some((handle, flags));
    }
    set_errno(cpu, EBADF);
    set_doserrno(cpu, 0);
    None
}

/// The handle and flags of each descriptor in the blocks made so far,
/// open or not, as a child's C runtime inherits them.
pub fn descriptors(cpu: &mut Cpu) -> Vec<(u32, u32)> {
    let mut all = Vec::new();
    for fd in 0..MAX_FDS {
        let Some(at) = entry(cpu, fd) else {
            break;
        };
        let handle = cpu.bus.guest_read_32(at);
        all.push((handle, fd_flags(cpu, fd)));
    }
    all
}

fn set_flags(cpu: &mut Cpu, fd: u32, flags: u32) {
    if let Some(at) = entry(cpu, fd) {
        cpu.bus.guest_write_8(at + 4, flags as u8);
    }
}

/// The handle and flags of the descriptor whose `ioinfo` is at `at`.
fn set_fd(cpu: &mut Cpu, at: u32, handle: u32, flags: u32) {
    cpu.bus.guest_write_32(at, handle);
    cpu.bus.guest_write_8(at + 4, flags as u8);
}

/// A descriptor for `handle` with `flags`: the lowest free one, in a new
/// block when the ones there are are full. None, errno EMFILE, when there
/// is none.
fn new_fd(cpu: &mut Cpu, handle: u32, flags: u32) -> Option<u32> {
    for fd in 0..MAX_FDS {
        let Some(at) = entry_made(cpu, fd) else {
            break;
        };
        if fd_flags(cpu, fd) & FOPEN == 0 {
            set_fd(cpu, at, handle, flags | FOPEN);
            return Some(fd);
        }
    }
    set_errno(cpu, EMFILE);
    set_doserrno(cpu, 0);
    None
}

/// The open file (SFT entry) of the handle `handle`.
fn sft_of(cpu: &mut Cpu, handle: u32) -> Option<u16> {
    kernel32::open_of(cpu, handle).map(|open| open.sft)
}

/// A DOS path as programs write it: slashes either way.
fn dos_path(name: &[u8]) -> String {
    crate::dosstr::from_bytes(name).replace('/', "\\")
}

/// Open the file `path` as CreateFileA does, for reading (`access` 0),
/// writing (1) or both (2), shared as `share` (FILE_SHARE_READ and
/// FILE_SHARE_WRITE) allows; with `create` a missing one is made, with
/// `truncate` one there is emptied, with `exclusive` one there is an
/// error. A new handle of it, or the error.
fn dos_open(
    cpu: &mut Cpu,
    path: &str,
    (access, share): (u8, u32),
    create: bool,
    truncate: bool,
    exclusive: bool,
) -> Result<u32, u32> {
    let access = match access {
        0 => kernel32::GENERIC_READ,
        1 => kernel32::GENERIC_WRITE,
        _ => kernel32::GENERIC_READ | kernel32::GENERIC_WRITE,
    };
    let disposition = match (create, truncate) {
        (true, _) if exclusive => kernel32::CREATE_NEW,
        (true, true) => kernel32::CREATE_ALWAYS,
        (true, false) => kernel32::OPEN_ALWAYS,
        (false, true) => kernel32::TRUNCATE_EXISTING,
        (false, false) => kernel32::OPEN_EXISTING,
    };
    let (sft, _) = kernel32::open_file(cpu, path, access, share, disposition)?;
    Ok(kernel32::new_file(cpu, sft, access, share))
}

/// What a read gives: bytes (none at the end of the file), DOS's error,
/// or that the console has no line yet.
pub enum Read {
    Data(Vec<u8>),
    Error(u32),
    Wait,
}

/// Read up to `count` bytes from `handle`.
fn dos_read(cpu: &mut Cpu, handle: u32, count: u32) -> Read {
    let Some(open) = kernel32::open_of(cpu, handle) else {
        return Read::Error(6);
    };
    let sft = open.sft;
    match cpu.bus.disk.handle_device(sft) {
        Some(CharDevice::Con) => {
            // The key DOS keeps the line being typed under, as KERNEL32's
            // console reads have it.
            let key = (crate::win32::ROM_SEG, 0xFFFF);
            match crate::interrupts::int21::read_console(cpu, count as usize, key) {
                Some(data) => Read::Data(data),
                None => Read::Wait,
            }
        }
        Some(_) => Read::Data(Vec::new()),
        // ReadFile's check of the locks (kernel32/file.rs).
        None if kernel32::io_locked(cpu, open, count, false) => {
            Read::Error(crate::disk::LOCK_VIOLATION as u32)
        }
        None => match crate::interrupts::int21::read_open_file(cpu, sft, count as usize) {
            Ok(data) => Read::Data(data),
            Err(code) => Read::Error(code as u32),
        },
    }
}

/// Write `data` to `handle`: how many bytes were, or DOS's error.
fn dos_write(cpu: &mut Cpu, handle: u32, data: &[u8]) -> Result<u32, u32> {
    let open = kernel32::open_of(cpu, handle).ok_or(6u32)?;
    if open.access & kernel32::GENERIC_WRITE == 0 {
        return Err(5);
    }
    // WriteFile's check of the locks (kernel32/file.rs).
    if !data.is_empty() && kernel32::io_locked(cpu, open, data.len() as u32, true) {
        return Err(crate::disk::LOCK_VIOLATION as u32);
    }
    let mut done = 0;
    for chunk in data.chunks(0x8000) {
        let (dos, sft) = (open.dos, open.sft);
        let result = crate::win32::dos(cpu, |cpu| {
            crate::interrupts::int21::write_open_file(cpu, dos, sft, chunk)
        });
        let n = result.map_err(u32::from)? as usize;
        done += n;
        if n < chunk.len() {
            break;
        }
    }
    Ok(done as u32)
}

/// Move `handle`'s position: from the start, the position or the end
/// (`whence` 0, 1 or 2). The new position, or DOS's error.
fn dos_seek(cpu: &mut Cpu, handle: u32, offset: i64, whence: u32) -> Result<u64, u32> {
    let sft = sft_of(cpu, handle).ok_or(6u32)?;
    if cpu.bus.disk.handle_device(sft).is_some() {
        return Ok(0);
    }
    if whence > 2 {
        return Err(1);
    }
    let base = match whence {
        0 => 0,
        1 => cpu.bus.disk.position(sft).unwrap_or(0) as i64,
        _ => cpu.bus.disk.file_size(sft).map_or(0, i64::from),
    };
    if base + offset < 0 {
        return Err(131);
    }
    cpu.bus
        .disk
        .seek_file(sft, base + offset, 0)
        .map_err(u32::from)
}

/// The size of the file of `handle`.
fn dos_size(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let sft = sft_of(cpu, handle)?;
    cpu.bus.disk.file_size(sft)
}

/// Close `handle`, and with its last handle its file: a standard one's
/// DOS handle here, a file object's in KERNEL32.
fn dos_close(cpu: &mut Cpu, handle: u32) -> bool {
    let Some(id) = object::resolve(cpu, handle) else {
        return false;
    };
    let last = object::objects(cpu).get(id).is_some_and(|o| o.refs == 1);
    if last && let Some(Kind::Dos { handle: dos }) = object::kind_of(cpu, handle) {
        let psp = cpu.bus.win32.psp;
        let _ = crate::win32::dos(cpu, |cpu| crate::dos_files::close(&mut cpu.bus, psp, dos));
    }
    object::close(cpu, handle)
}

/// _open(path, flags, mode) and _sopen(path, flags, share, mode): a
/// descriptor of the file, or -1 with errno set.
pub fn open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let fd = open_path(cpu, &name, args[1]);
    Some(fd.unwrap_or(EOF))
}

pub fn sopen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    // _SH_DENYRW, _SH_DENYWR, _SH_DENYRD, and _SH_DENYNO.
    let share = match args[2] {
        0x10 => 0,
        0x20 => kernel32::FILE_SHARE_READ,
        0x30 => kernel32::FILE_SHARE_WRITE,
        _ => kernel32::FILE_SHARE_READ | kernel32::FILE_SHARE_WRITE,
    };
    Some(open_shared(cpu, &name, args[1], share).unwrap_or(EOF))
}

/// _creat(path, mode): _open with O_CREAT, O_TRUNC and O_RDWR.
pub fn creat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    Some(open_path(cpu, &name, O_CREAT | O_TRUNC | O_RDWR).unwrap_or(EOF))
}

/// Open the file `name` as `_open`'s `flags` say.
pub fn open_path(cpu: &mut Cpu, name: &[u8], flags: u32) -> Option<u32> {
    let share = kernel32::FILE_SHARE_READ | kernel32::FILE_SHARE_WRITE;
    open_shared(cpu, name, flags, share)
}

/// Open the file `name` as `_open`'s `flags` say, shared as `share`
/// allows.
fn open_shared(cpu: &mut Cpu, name: &[u8], flags: u32, share: u32) -> Option<u32> {
    if name.is_empty() {
        set_errno(cpu, ENOENT);
        set_doserrno(cpu, 2);
        return None;
    }
    let path = dos_path(name);
    let access = match flags & 3 {
        0 => 0,
        O_WRONLY => 1,
        _ => 2,
    };
    let opened = dos_open(
        cpu,
        &path,
        (access, share),
        flags & O_CREAT != 0,
        flags & O_TRUNC != 0,
        flags & O_CREAT != 0 && flags & O_EXCL != 0,
    );
    let handle = match opened {
        Ok(handle) => handle,
        Err(code) => {
            set_dos_error(cpu, code);
            return None;
        }
    };
    let text = if flags & O_BINARY != 0 {
        false
    } else if flags & O_TEXT != 0 {
        true
    } else {
        cpu.bus.guest_read_32(var_at(V_FMODE)) & O_BINARY == 0
    };
    let device = sft_of(cpu, handle).is_some_and(|sft| cpu.bus.disk.handle_device(sft).is_some());
    let mut fd_flags = 0;
    if text {
        fd_flags |= FTEXT;
    }
    if flags & O_APPEND != 0 {
        fd_flags |= FAPPEND;
    }
    if device {
        fd_flags |= FDEV;
    }
    if flags & O_NOINHERIT != 0 {
        fd_flags |= FNOINHERIT;
    }
    let _ = flags & O_TEMPORARY;
    match new_fd(cpu, handle, fd_flags) {
        Some(fd) => Some(fd),
        None => {
            dos_close(cpu, handle);
            None
        }
    }
}

/// _close(fd): 0, or -1.
pub fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(close_fd(cpu, args[0]).map_or(EOF, |_| 0))
}

pub fn close_fd(cpu: &mut Cpu, fd: u32) -> Option<()> {
    let (handle, _) = fd_info(cpu, fd)?;
    if let Some(at) = entry(cpu, fd) {
        set_fd(cpu, at, u32::MAX, 0);
    }
    if !dos_close(cpu, handle) {
        set_errno(cpu, EBADF);
        return None;
    }
    Some(())
}

/// What `read_fd` gives.
pub enum FdRead {
    /// Bytes, none at the end of the file.
    Data(Vec<u8>),
    /// -1, with errno set.
    Error,
    /// The console has no line yet: the caller waits (`wait_for_console`).
    Wait,
}

/// Read up to `count` bytes from `fd`, in text mode with CR LF made LF and
/// a Ctrl-Z the end.
pub fn read_fd(cpu: &mut Cpu, fd: u32, count: u32) -> FdRead {
    let Some((handle, flags)) = fd_info(cpu, fd) else {
        return FdRead::Error;
    };
    if count == 0 || flags & FEOFLAG != 0 {
        return FdRead::Data(Vec::new());
    }
    let raw = match dos_read(cpu, handle, count) {
        Read::Data(data) => data,
        Read::Wait => return FdRead::Wait,
        Read::Error(code) => {
            set_dos_error(cpu, code);
            // Reading a file opened for writing only is EBADF.
            if code == 5 {
                set_errno(cpu, EBADF);
            }
            return FdRead::Error;
        }
    };
    if flags & FTEXT == 0 {
        return FdRead::Data(raw);
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            0x1A => {
                // The end, though the file's position stays past what
                // was read after it, as MSVCRT leaves it. A device's
                // reads go on after it.
                if flags & FDEV == 0 {
                    set_flags(cpu, fd, flags | FEOFLAG);
                }
                break;
            }
            b'\r' if i + 1 < raw.len() => {
                if raw[i + 1] == b'\n' {
                    out.push(b'\n');
                    i += 2;
                } else {
                    out.push(b'\r');
                    i += 1;
                }
                continue;
            }
            b'\r' => {
                // A CR at the end: the next byte says what it is.
                let next = match flags & FDEV {
                    0 => match dos_read(cpu, handle, 1) {
                        Read::Data(data) => data.first().copied(),
                        _ => None,
                    },
                    _ => None,
                };
                match next {
                    // The LF is read next time, unless it is all there is.
                    Some(b'\n') if out.is_empty() => out.push(b'\n'),
                    Some(b'\n') => {
                        let _ = dos_seek(cpu, handle, -1, 1);
                    }
                    Some(_) => {
                        out.push(b'\r');
                        let _ = dos_seek(cpu, handle, -1, 1);
                    }
                    None => out.push(b'\r'),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    FdRead::Data(out)
}

/// The function running waits for a key and runs again once it comes:
/// its trap again, with the stack as it was.
pub fn wait_for_console(cpu: &mut Cpu) -> Option<u32> {
    cpu.set_eip(cpu.eip().wrapping_sub(crate::win32::TRAP_LEN));
    cpu.key_wait();
    None
}

/// _read(fd, buffer, count): the bytes read, 0 at the end, -1 on errors.
pub fn read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[fd, buffer, count] = args else {
        unreachable!()
    };
    if !cpu.bus.guest_probe(buffer, count as usize, true) {
        return None;
    }
    match read_fd(cpu, fd, count) {
        FdRead::Data(data) => {
            put(cpu, buffer, &data)?;
            Some(data.len() as u32)
        }
        FdRead::Error => Some(EOF),
        FdRead::Wait => wait_for_console(cpu),
    }
}

/// Write `data` to `fd`, in text mode with LF made CR LF: how many of
/// `data`'s bytes went, or None with errno set.
pub fn write_fd(cpu: &mut Cpu, fd: u32, data: &[u8]) -> Option<u32> {
    let (handle, flags) = fd_info(cpu, fd)?;
    if flags & FAPPEND != 0 {
        let _ = dos_seek(cpu, handle, 0, 2);
    }
    if data.is_empty() {
        return Some(0);
    }
    let raw: Vec<u8> = if flags & FTEXT != 0 {
        let mut out = Vec::with_capacity(data.len() + 16);
        for &b in data {
            if b == b'\n' {
                out.push(b'\r');
            }
            out.push(b);
        }
        out
    } else {
        data.to_vec()
    };
    match dos_write(cpu, handle, &raw) {
        Ok(n) if n as usize == raw.len() => Some(data.len() as u32),
        Ok(n) => {
            // A full disk.
            if n == 0 {
                set_errno(cpu, ENOSPC);
                set_doserrno(cpu, 0);
                return None;
            }
            let lfs = raw[..n as usize].iter().filter(|&&b| b == b'\r').count();
            Some(n - if flags & FTEXT != 0 { lfs as u32 } else { 0 })
        }
        Err(code) => {
            set_dos_error(cpu, code);
            if code == 5 {
                set_errno(cpu, EBADF);
            }
            None
        }
    }
}

/// _write(fd, buffer, count): the bytes written, or -1.
pub fn write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = bytes(cpu, args[1], args[2])?;
    Some(write_fd(cpu, args[0], &data).unwrap_or(EOF))
}

/// Move `fd`'s position: the new one, or None with errno set.
pub fn seek_fd(cpu: &mut Cpu, fd: u32, offset: i64, whence: u32) -> Option<u64> {
    let (handle, flags) = fd_info(cpu, fd)?;
    match dos_seek(cpu, handle, offset, whence) {
        Ok(at) => {
            set_flags(cpu, fd, flags & !FEOFLAG);
            Some(at)
        }
        Err(code) => {
            set_dos_error(cpu, code);
            if code == 1 || code == 131 {
                set_errno(cpu, EINVAL);
            }
            None
        }
    }
}

/// The position of `fd`'s file, which `seek_fd` would give for 0 from
/// the position, but with its end-of-file flag left as it is.
pub fn tell_fd(cpu: &mut Cpu, fd: u32) -> Option<u64> {
    let (handle, _) = fd_info(cpu, fd)?;
    dos_seek(cpu, handle, 0, 1).ok()
}

/// _lseek(fd, offset, whence): the new position, or -1.
pub fn lseek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = seek_fd(cpu, args[0], args[1] as i32 as i64, args[2]);
    Some(at.map_or(EOF, |at| at as u32))
}

/// _lseeki64(fd, offset, whence), the offset 64 bits.
pub fn lseeki64(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let offset = ((args[2] as u64) << 32 | args[1] as u64) as i64;
    let at = seek_fd(cpu, args[0], offset, args[3]);
    ret_u64(cpu, at.unwrap_or(u64::MAX))
}

/// _tell(fd): the position.
pub fn tell(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = seek_fd(cpu, args[0], 0, 1);
    Some(at.map_or(EOF, |at| at as u32))
}

pub fn telli64(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = seek_fd(cpu, args[0], 0, 1);
    ret_u64(cpu, at.unwrap_or(u64::MAX))
}

/// _eof(fd): 1 at the end of the file, 0 before it, -1 on errors.
pub fn eof(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((handle, flags)) = fd_info(cpu, args[0]) else {
        return Some(EOF);
    };
    if flags & FEOFLAG != 0 {
        return Some(1);
    }
    let Ok(at) = dos_seek(cpu, handle, 0, 1) else {
        return Some(EOF);
    };
    let size = dos_size(cpu, handle).unwrap_or(0) as u64;
    Some((at >= size) as u32)
}

/// _filelength(fd): the file's size, or -1.
pub fn filelength(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((handle, _)) = fd_info(cpu, args[0]) else {
        return Some(EOF);
    };
    Some(dos_size(cpu, handle).unwrap_or(EOF))
}

/// _chsize(fd, size): the file cut or grown (with zeros) to `size`
/// bytes, its position kept. 0, or -1.
pub fn chsize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((handle, _)) = fd_info(cpu, args[0]) else {
        return Some(EOF);
    };
    let Some(sft) = sft_of(cpu, handle) else {
        set_errno(cpu, EBADF);
        return Some(EOF);
    };
    // SetEndOfFile's check of the locks (kernel32/file.rs).
    if kernel32::resize_locked(cpu, sft, args[1]) {
        set_dos_error(cpu, crate::disk::LOCK_VIOLATION as u32);
        return Some(EOF);
    }
    match cpu.bus.disk.set_file_size(sft, args[1] as u64) {
        Ok(()) => Some(0),
        Err(code) => {
            set_dos_error(cpu, code as u32);
            Some(EOF)
        }
    }
}

/// _commit(fd): the file's data is on the disk already.
pub fn commit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(fd_info(cpu, args[0]).map_or(EOF, |_| 0))
}

/// _isatty(fd): whether it is a device.
pub fn isatty(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match fd_info(cpu, args[0]) {
        Some((_, flags)) => Some((flags & FDEV != 0) as u32 * FDEV),
        None => Some(0),
    }
}

/// _setmode(fd, mode): text or binary; the mode before.
pub fn setmode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[fd, mode] = args else { unreachable!() };
    let Some((_, flags)) = fd_info(cpu, fd) else {
        return Some(EOF);
    };
    let old = if flags & FTEXT != 0 { O_TEXT } else { O_BINARY };
    match mode {
        O_TEXT => set_flags(cpu, fd, flags | FTEXT),
        O_BINARY => set_flags(cpu, fd, flags & !FTEXT),
        _ => {
            set_errno(cpu, EINVAL);
            return Some(EOF);
        }
    }
    Some(old)
}

/// _get_osfhandle(fd): its handle, or -1.
pub fn get_osfhandle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(fd_info(cpu, args[0]).map_or(EOF, |(handle, _)| handle))
}

/// _open_osfhandle(handle, flags): a descriptor for the handle.
pub fn open_osfhandle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, flags] = args else {
        unreachable!()
    };
    let mut fd_flags = if flags & O_TEXT != 0 { FTEXT } else { 0 };
    if flags & O_APPEND != 0 {
        fd_flags |= FAPPEND;
    }
    if sft_of(cpu, handle).is_some_and(|sft| cpu.bus.disk.handle_device(sft).is_some()) {
        fd_flags |= FDEV;
    }
    Some(new_fd(cpu, handle, fd_flags).unwrap_or(EOF))
}

/// A second handle of the object `handle`, as DuplicateHandle makes.
fn duplicate_handle(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let id = object::resolve(cpu, handle)?;
    object::objects(cpu).hold(id);
    Some(object::new_handle(cpu, id))
}

/// _dup(fd): another descriptor of its file, sharing its position.
pub fn dup(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((handle, flags)) = fd_info(cpu, args[0]) else {
        return Some(EOF);
    };
    let Some(copy) = duplicate_handle(cpu, handle) else {
        set_errno(cpu, EBADF);
        return Some(EOF);
    };
    match new_fd(cpu, copy, flags & !FOPEN) {
        Some(fd) => Some(fd),
        None => {
            dos_close(cpu, copy);
            Some(EOF)
        }
    }
}

/// _dup2(fd, fd2): fd2 made another descriptor of fd's file, closed
/// first if it was open. 0, or -1.
pub fn dup2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[fd, fd2] = args else { unreachable!() };
    let Some((handle, flags)) = fd_info(cpu, fd) else {
        return Some(EOF);
    };
    if fd2 >= MAX_FDS {
        set_errno(cpu, EBADF);
        return Some(EOF);
    }
    // fd2's block, and those before it, are made first.
    let Some(at) = entry_made(cpu, fd2) else {
        set_errno(cpu, ENOMEM);
        return Some(EOF);
    };
    if fd == fd2 {
        return Some(0);
    }
    let Some(copy) = duplicate_handle(cpu, handle) else {
        set_errno(cpu, EBADF);
        return Some(EOF);
    };
    if fd_flags(cpu, fd2) & FOPEN != 0 {
        let _ = close_fd(cpu, fd2);
    }
    set_fd(cpu, at, copy, flags);
    Some(0)
}

/// _locking(fd, mode, bytes): there is one program at a time on DOS's
/// files, so the region is the caller's.
pub fn locking(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(fd_info(cpu, args[0]).map_or(EOF, |_| 0))
}

/// _umask(mode): the mask before.
pub fn umask(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = state(cpu, S_UMASK);
    set_state(cpu, S_UMASK, args[0] & (S_IREAD | S_IWRITE));
    Some(old)
}

/// _pipe: there are no pipes on DOS.
pub fn pipe(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_errno(cpu, EMFILE);
    Some(EOF)
}

/// The entry of the file or directory `path`, which has no wildcards, as
/// FindFirstFileA finds it, by its long name or its 8.3 one, or
/// FindFirstFileA's error; a drive's root is a directory.
fn find_entry(cpu: &mut Cpu, path: &str) -> Result<DosDirEntry, u32> {
    let trimmed = path.trim_end_matches('\\');
    let directory = DosDirEntry {
        filename: String::new(),
        size: 0,
        is_dir: true,
        is_readonly: false,
        dos_time: 0,
        dos_date: 0x21,
        attr: 0x10,
    };
    if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.ends_with(':')) {
        return Ok(directory);
    }
    let found = kernel32::files::find_spec(cpu, trimmed);
    cpu.bus.log_listing_notes();
    let found = found
        .and_then(|entries| entries.into_iter().next().ok_or(ERROR_FILE_NOT_FOUND))
        .map(|e| DosDirEntry {
            size: e.size,
            is_dir: e.attributes & 0x10 != 0,
            is_readonly: e.attributes & 0x01 != 0,
            dos_time: e.time,
            dos_date: e.date,
            attr: e.attributes as u8,
            filename: e.name,
        });
    if cpu.bus.disk.is_directory(trimmed) {
        return Ok(found.ok().filter(|e| e.is_dir).unwrap_or(directory));
    }
    found
}

/// The drive a path is on, 0 for A:.
fn drive_of(cpu: &Cpu, path: &str) -> u32 {
    let disk = &cpu.bus.disk;
    disk.drive_of(path).unwrap_or(disk.get_current_drive()) as u32
}

/// What a `struct _stat` or `struct _stati64` says.
struct Stat {
    device: u32,
    mode: u32,
    size: u32,
    time: u32,
}

/// The structures it is written in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// MSVCRT's `struct _stat`, 36 bytes.
    Msvcrt,
    /// `struct _stati64`, 48 bytes.
    Size64,
    /// CRTDLL's `struct _stat`, 32 bytes.
    Crtdll,
}

/// Fill the structure at `at`. The size field of `struct _stati64` has 64
/// bits, starts at an offset that is a multiple of 8 and moves the times
/// after it. As on Windows 98 SE (fixtures/probe-msvcrt-wide-files), the
/// bytes between the fields stay as they were.
fn write_stat(cpu: &mut Cpu, at: u32, stat: &Stat, layout: Layout) -> Option<()> {
    if layout == Layout::Crtdll {
        return write_crtdll_stat(cpu, at, stat);
    }
    let wide = layout == Layout::Size64;
    let (size, times, len) = if wide { (24, 32, 48) } else { (20, 24, 36) };
    if !cpu.bus.guest_probe(at, len, true) {
        return None;
    }
    // st_dev, st_ino and st_mode, st_nlink, st_uid and st_gid, st_rdev.
    cpu.bus.guest_write_32(at, stat.device);
    cpu.bus.guest_write_16(at + 4, 0);
    cpu.bus.guest_write_16(at + 6, stat.mode as u16);
    cpu.bus.guest_write_32(at + 8, 1);
    cpu.bus.guest_write_16(at + 12, 0);
    cpu.bus.guest_write_32(at + 16, stat.device);
    cpu.bus.guest_write_32(at + size, stat.size);
    if wide {
        cpu.bus.guest_write_32(at + size + 4, 0);
    }
    for field in 0..3 {
        cpu.bus.guest_write_32(at + times + 4 * field, stat.time);
    }
    Some(())
}

/// What _stat says of `entry`, on `drive`.
fn entry_stat(entry: &DosDirEntry, drive: u32, name: &str) -> Stat {
    let mut mode = if entry.is_dir {
        S_IFDIR | S_IEXEC
    } else {
        S_IFREG
    };
    mode |= S_IREAD;
    if !entry.is_readonly && entry.attr & 1 == 0 {
        mode |= S_IWRITE;
    }
    let upper = name.to_ascii_uppercase();
    if [".EXE", ".COM", ".BAT", ".CMD"]
        .iter()
        .any(|e| upper.ends_with(e))
    {
        mode |= S_IEXEC;
    }
    mode |= (mode & 0x1C0) >> 3 | (mode & 0x1C0) >> 6;
    Stat {
        device: drive,
        mode,
        size: entry.size,
        time: super::time::dos_to_time_t(entry.dos_date, entry.dos_time),
    }
}

/// _stat(path, buffer): 0, or -1 with errno ENOENT and the last error
/// that FindFirstFileA left. Only a root and a path up from a folder
/// ("SUB\..\") may end with a slash, and a drive alone ("C:") names
/// nothing.
fn stat_path(cpu: &mut Cpu, args: &[u32], layout: Layout) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let path = dos_path(&name);
    // A root has other spellings (".", "SUB\..\"): its full path tells.
    let full = kernel32::full_path(cpu, &path);
    let root = path.contains(['.', '\\']) && full.len() == 3 && full.ends_with(":\\");
    let found = if path.contains(['*', '?']) || matches!(path.as_bytes(), [_, b':']) {
        // Refused before FindFirstFileA is asked: the last error stays.
        Err(None)
    } else if path.is_empty() || path == "\\\\" {
        Err(Some(ERROR_BAD_PATHNAME))
    } else if matches!(path.as_bytes(), [_, b':', b'\\', b'\\']) {
        Err(Some(ERROR_BAD_NETPATH))
    } else if root || path.ends_with("..\\") {
        let folder = match root {
            true => full.as_str(),
            false => full.trim_end_matches('\\'),
        };
        find_entry(cpu, folder).map_err(Some)
    } else if path.ends_with('\\') {
        Err(Some(ERROR_PATH_NOT_FOUND))
    } else {
        find_entry(cpu, &path).map_err(Some)
    };
    let entry = match found {
        Ok(entry) => entry,
        Err(last) => {
            if let Some(code) = last {
                crate::win32::set_last_error(cpu, code);
            }
            set_errno(cpu, ENOENT);
            set_doserrno(cpu, 2);
            return Some(EOF);
        }
    };
    let drive = drive_of(cpu, &path);
    let mut stat = entry_stat(&entry, drive, &path);
    if root && layout == Layout::Crtdll {
        stat.time = u32::MAX;
    }
    write_stat(cpu, args[1], &stat, layout)?;
    Some(0)
}

/// Write `stat` as CRTDLL.DLL's `struct _stat`, 32 bytes with a 16-bit
/// st_dev and st_rdev. The two bytes before st_size keep what they had,
/// and a root's times are FFFFFFFFh (fixtures/probe-crtdll-startup).
fn write_crtdll_stat(cpu: &mut Cpu, at: u32, stat: &Stat) -> Option<()> {
    if !cpu.bus.guest_probe(at, 32, true) {
        return None;
    }
    let device = stat.device as u16;
    // st_dev, st_ino, st_mode, st_nlink, st_uid, st_gid and st_rdev.
    let words = [device, 0, stat.mode as u16, 1, 0, 0, device];
    for (at, word) in (at..).step_by(2).zip(words) {
        cpu.bus.guest_write_16(at, word);
    }
    for (at, value) in (at + 16..)
        .step_by(4)
        .zip([stat.size, stat.time, stat.time, stat.time])
    {
        cpu.bus.guest_write_32(at, value);
    }
    Some(())
}

/// CRTDLL's _stat(path, buffer).
pub fn crtdll_stat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_path(cpu, args, Layout::Crtdll)
}

/// _stat(path, buffer).
pub fn stat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_path(cpu, args, Layout::Msvcrt)
}

/// _stati64(path, buffer).
pub fn stati64(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_path(cpu, args, Layout::Size64)
}

/// The error of a call that MSVCRT makes to one of KERNEL32's wide
/// functions, which are stubs on Windows 9x: they fail with
/// ERROR_CALL_NOT_IMPLEMENTED.
fn wide_stub(cpu: &mut Cpu) {
    crate::win32::set_last_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
}

/// _wstat(path, buffer) and _wstati64(path, buffer): -1 with errno ENOENT
/// for every path, as FindFirstFileW fails. A name with wildcards and a
/// drive alone ("C:") are refused before it is asked, so they leave the
/// last error as it was.
pub fn wstat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = wstr(cpu, args[0])?;
    let is = |c: u16, b: u8| c == u16::from(b);
    let wildcards = name.iter().any(|&c| is(c, b'*') || is(c, b'?'));
    let drive_alone = name.len() == 2 && is(name[1], b':');
    if !wildcards && !drive_alone {
        wide_stub(cpu);
    }
    set_errno(cpu, ENOENT);
    set_doserrno(cpu, 2);
    Some(EOF)
}

/// _waccess(path, mode) and _wrename(old, new): -1 with errno EINVAL for
/// every path, as GetFileAttributesW and MoveFileW fail.
pub fn wide_path_call(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    wide_stub(cpu);
    set_dos_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(EOF)
}

/// _wfullpath(buffer, path, size): NULL, as GetFullPathNameW fails. With a
/// buffer of no size it says ERANGE, and with no path, where it asks
/// _wgetcwd, it leaves errno alone.
pub fn wfullpath(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[buffer, path, size] = args else {
        unreachable!()
    };
    let no_path = path == 0 || wstr(cpu, path)?.is_empty();
    wide_stub(cpu);
    if no_path {
        return Some(0);
    }
    if buffer != 0 && size == 0 {
        set_errno(cpu, ERANGE);
    } else {
        set_dos_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    }
    Some(0)
}

/// _wgetdcwd(drive, buffer, size): NULL, as GetCurrentDirectoryW and
/// GetFullPathNameW fail, with errno left alone. A drive that isn't there
/// says what _getdcwd does.
pub fn wgetdcwd(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if drive_directory(cpu, args[0]).is_some() {
        wide_stub(cpu);
    }
    Some(0)
}

/// _kbhit: no key waits. The console's keys come through stdin.
pub fn kbhit(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// _fstat(fd, buffer): what its open file says. A read-only file isn't
/// writable, whatever the descriptor is open for.
fn stat_fd(cpu: &mut Cpu, args: &[u32], layout: Layout) -> Option<u32> {
    let Some((handle, flags)) = fd_info(cpu, args[0]) else {
        return Some(EOF);
    };
    let sft = sft_of(cpu, handle).filter(|_| flags & FDEV == 0);
    let disk = &cpu.bus.disk;
    let stat = match sft.and_then(|sft| Some((disk.sft_entry(sft)?, disk.handle_attributes(sft)))) {
        Some((info, attributes)) => {
            let mode = if attributes.is_some_and(|a| a & 1 != 0) {
                S_IFREG | S_IREAD
            } else {
                S_IFREG | S_IREAD | S_IWRITE
            };
            Stat {
                device: 0,
                mode: mode | (mode & 0x1C0) >> 3 | (mode & 0x1C0) >> 6,
                size: info.size,
                time: super::time::dos_to_time_t(info.date, info.time),
            }
        }
        // A device's: its descriptor, as st_dev and st_rdev.
        None => Stat {
            device: args[0],
            mode: S_IFCHR,
            size: 0,
            time: 0,
        },
    };
    write_stat(cpu, args[1], &stat, layout)?;
    Some(0)
}

/// CRTDLL's _fstat(fd, buffer).
pub fn crtdll_fstat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_fd(cpu, args, Layout::Crtdll)
}

/// _fstat(fd, buffer).
pub fn fstat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_fd(cpu, args, Layout::Msvcrt)
}

/// _fstati64(fd, buffer).
pub fn fstati64(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stat_fd(cpu, args, Layout::Size64)
}

/// _access(path, mode): 0 if the file is there and, for mode 2 or 6,
/// writable; else -1 with errno ENOENT or EACCES. MSVCRT asks
/// GetFileAttributesA, so a long name or its alias names the file, and
/// a failure gives GetFileAttributesA's error as `_dosmaperr` maps it.
pub fn access(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let path = dos_path(&name);
    let found = if path.is_empty() {
        Err(ERROR_BAD_PATHNAME)
    } else {
        kernel32::files::attributes(cpu, &path)
    };
    let attributes = match found {
        Ok(attributes) => attributes,
        Err(code) => {
            crate::win32::set_last_error(cpu, code);
            set_dos_error(cpu, code);
            return Some(EOF);
        }
    };
    // The other bits don't count (fixtures/probe-msvcrt-wide-files, modes
    // 1 and 8).
    if args[1] & 2 != 0 && attributes & 1 != 0 {
        set_errno(cpu, EACCES);
        set_doserrno(cpu, 5);
        return Some(EOF);
    }
    Some(0)
}

/// _chmod(path, mode): read only unless `mode` has _S_IWRITE.
pub fn chmod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let path = dos_path(&name);
    let disk = &cpu.bus.disk;
    let result = disk.get_file_attribute(&path).and_then(|attr| {
        let attr = if args[1] & S_IWRITE != 0 {
            attr & !1
        } else {
            attr | 1
        };
        disk.set_file_attribute(&path, attr)
    });
    match result {
        Ok(()) => Some(0),
        Err(code) => {
            set_dos_error(cpu, code as u32);
            Some(EOF)
        }
    }
}

/// The result of a DOS call on a path: 0, or -1 with errno set.
fn dos_result(cpu: &mut Cpu, result: Result<(), u8>) -> Option<u32> {
    match result {
        Ok(()) => Some(0),
        Err(code) => {
            set_dos_error(cpu, code as u32);
            Some(EOF)
        }
    }
}

/// _unlink(path) and remove(path).
pub fn unlink(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let path = dos_path(&name);
    if cpu.bus.disk.is_directory(&path) {
        return dos_result(cpu, Err(5));
    }
    let result = cpu.bus.disk.delete_file(&path);
    let result = file_trouble::note_dos(cpu, Asked::Delete, &path, result);
    dos_result(cpu, result)
}

/// rename(old, new): MoveFileA, with its error as `_dosmaperr` maps it. A
/// name that is there gives EEXIST, and an empty one ERROR_BAD_PATHNAME.
pub fn rename(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let from = dos_path(&cstr(cpu, args[0])?);
    let to = dos_path(&cstr(cpu, args[1])?);
    let Err(code) = kernel32::files::move_file(cpu, &from, &to) else {
        return Some(0);
    };
    crate::win32::set_last_error(cpu, code);
    set_dos_error(cpu, code);
    Some(EOF)
}

/// _mkdir(path): calls CreateDirectoryA and maps its error as `rmdir`
/// does (`fixtures/probe-create-directory-ex`).
pub fn mkdir(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if crate::win32::kernel32::files::create_directory_at(cpu, args[0])? {
        return Some(0);
    }
    let code = crate::win32::last_error(cpu);
    set_dos_error(cpu, code);
    Some(EOF)
}

/// _rmdir(path): calls RemoveDirectoryA and maps its Win32 error through
/// `_dosmaperr`, as Windows 98 SE's MSVCRT does
/// (`tests/win32/data/win98-remove-directory.txt`).
pub fn rmdir(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = crate::dosstr::from_bytes(&cstr(cpu, args[0])?);
    match crate::win32::kernel32::files::remove_directory(cpu, &name) {
        Ok(()) => Some(0),
        Err(code) => {
            crate::win32::set_last_error(cpu, code);
            set_dos_error(cpu, code);
            Some(EOF)
        }
    }
}

/// _chdir(path): the current directory of its drive, which becomes the
/// current drive too, as SetCurrentDirectory makes it.
pub fn chdir(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = crate::dosstr::from_bytes(&cstr(cpu, args[0])?);
    if crate::win32::kernel32::change_directory(cpu, &name).is_err() {
        set_errno(cpu, ENOENT);
        set_doserrno(cpu, 3);
        return Some(EOF);
    }
    Some(0)
}

/// The current directory of `drive` (0 for A:), as "C:\DIR", with the
/// long names SetCurrentDirectory or _chdir were given.
fn current_directory(cpu: &Cpu, drive: u8) -> Option<String> {
    cpu.bus.disk.get_current_directory_of(drive)?;
    Some(crate::win32::kernel32::current_directory(cpu, drive))
}

/// Copy `text` into the buffer `at` of `size` bytes, or with no buffer
/// into a block of malloc's at least that big: its address, or 0 with
/// errno ERANGE when it doesn't fit.
fn give_string(cpu: &mut Cpu, text: &[u8], at: u32, size: u32) -> Option<u32> {
    if at == 0 {
        let len = (text.len() as u32 + 1).max(size);
        let Some(block) = heap_alloc(cpu, len) else {
            set_errno(cpu, ENOMEM);
            return Some(0);
        };
        put_cstr(cpu, block, text)?;
        return Some(block);
    }
    if text.len() as u32 >= size {
        set_errno(cpu, ERANGE);
        return Some(0);
    }
    put_cstr(cpu, at, text)?;
    Some(at)
}

/// _getcwd(buffer, size).
pub fn getcwd(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let drive = cpu.bus.disk.get_current_drive();
    let dir = current_directory(cpu, drive).unwrap_or_default();
    give_string(cpu, dir.as_bytes(), args[0], args[1])
}

/// The current directory of `drive`, 1 for A: and 0 for the current drive.
/// None, errno EACCES, for a drive that isn't there, and the last error
/// ERROR_BAD_PATHNAME too for a number that is no drive's.
fn drive_directory(cpu: &mut Cpu, drive: u32) -> Option<String> {
    let dir = match drive {
        0 => current_directory(cpu, cpu.bus.disk.get_current_drive()),
        // Without rust-dos's own drives, such as Z:.
        1..=26 => {
            let drive = (drive - 1) as u8;
            let seen = cpu.bus.disk.windows_drive_kind(drive).is_some();
            seen.then(|| current_directory(cpu, drive)).flatten()
        }
        _ => {
            crate::win32::set_last_error(cpu, ERROR_BAD_PATHNAME);
            None
        }
    };
    if dir.is_none() {
        set_errno(cpu, EACCES);
        set_doserrno(cpu, 15);
    }
    dir
}

/// _getdcwd(drive, buffer, size): 1 is A:, 0 the current drive.
pub fn getdcwd(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dir) = drive_directory(cpu, args[0]) else {
        return Some(0);
    };
    give_string(cpu, dir.as_bytes(), args[1], args[2])
}

/// _getdiskfree(drive, diskfree): the free space of `drive` (0 the
/// current one, 1 for A:) in the `_diskfree_t` at `diskfree`: total and
/// free clusters, sectors per cluster and bytes per sector, as
/// GetDiskFreeSpaceA gives them, and 0. Windows 98 SE's MSVCRT
/// (fixtures/probe-msvcrt-getdiskfree) answers 15 (ERROR_INVALID_DRIVE)
/// for a drive that isn't there and 87 (ERROR_INVALID_PARAMETER) for a
/// number past 26, leaves `diskfree` as it was then, and sets neither
/// errno nor _doserrno.
pub fn getdiskfree(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const ERROR_INVALID_DRIVE: u32 = 15;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    let &[drive, at] = args else { unreachable!() };
    if drive > 26 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let drive = match drive {
        0 => cpu.bus.disk.get_current_drive(),
        n => n as u8 - 1,
    };
    let Some((sectors, free, bytes, total)) = kernel32::free_space(cpu, drive) else {
        return Some(ERROR_INVALID_DRIVE);
    };
    for (i, value) in [total, free, sectors, bytes].into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, value);
    }
    Some(0)
}

/// _getdrive(): the current drive, 1 for A:.
pub fn getdrive(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(cpu.bus.disk.get_current_drive() as u32 + 1)
}

/// _chdrive(drive): 0, or -1 for a drive that isn't there.
pub fn chdrive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let drive = args[0].wrapping_sub(1);
    if drive >= 26 || !cpu.bus.disk.is_mounted(drive as u8) {
        set_errno(cpu, EACCES);
        set_doserrno(cpu, 15);
        return Some(EOF);
    }
    cpu.bus.disk.set_current_drive(drive as u8);
    Some(0)
}

/// _fullpath(buffer, path, size): the path made absolute.
pub fn fullpath(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[buffer, path, size] = args else {
        unreachable!()
    };
    let name = if path == 0 {
        Vec::new()
    } else {
        cstr(cpu, path)?
    };
    // The current directory, or the path made absolute from it as
    // GetFullPathName makes it, in the case it was written in. The drive
    // needn't be there, and one alone ("C:") gives its directory with a
    // backslash (fixtures/probe-msvcrt-wide-files).
    let mut full = if name.is_empty() {
        kernel32::current_directory(cpu, cpu.bus.disk.get_current_drive())
    } else {
        kernel32::full_path(cpu, &dos_path(&name))
    };
    if matches!(name.as_slice(), [_, b':']) && !full.ends_with('\\') {
        full.push('\\');
    }
    let size = if buffer == 0 { 260 } else { size };
    let text = crate::dosstr::to_bytes(&full);
    if buffer != 0 && text.len() as u32 >= size {
        crate::win32::set_last_error(cpu, ERROR_BUFFER_OVERFLOW);
    }
    give_string(cpu, &text, buffer, size)
}

/// `_finddata_t`'s size, as the search's results are written.
const FINDDATA: u32 = 280;

/// Write the entry `entry` as a `_finddata_t` at `at`.
fn write_finddata(cpu: &mut Cpu, at: u32, entry: &FindEntry) -> Option<()> {
    let mut out = vec![0u8; FINDDATA as usize];
    let time = super::time::dos_to_time_t(entry.date, entry.time);
    out[0..4].copy_from_slice(&entry.attributes.to_le_bytes());
    for field in [4, 8, 12] {
        out[field..field + 4].copy_from_slice(&time.to_le_bytes());
    }
    out[16..20].copy_from_slice(&entry.size.to_le_bytes());
    let name = crate::dosstr::to_bytes(&entry.name);
    let len = name.len().min(259);
    out[20..20 + len].copy_from_slice(&name[..len]);
    put(cpu, at, &out)
}

/// The entries FindFirstFileA and FindNextFileA find for `spec`, which
/// MSVCRT's searches are: "." and ".." first in a directory that isn't
/// a root, a pattern matching long names as well as 8.3 ones, and each
/// entry with its long name. Empty when FindFirstFileA fails.
fn search(cpu: &mut Cpu, spec: &str) -> Vec<FindEntry> {
    let found = kernel32::files::find_spec(cpu, spec).unwrap_or_default();
    cpu.bus.log_listing_notes();
    found
}

/// _findfirst(spec, data): the first entry FindFirstFileA finds for
/// `spec` in `data`, and the search's handle, a FindFirstFileA handle as
/// MSVCRT's is; -1, errno ENOENT, when nothing matches.
pub fn findfirst(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = cstr(cpu, args[0])?;
    let mut entries = search(cpu, &dos_path(&name));
    if entries.is_empty() {
        set_errno(cpu, ENOENT);
        set_doserrno(cpu, 2);
        return Some(EOF);
    }
    let first = entries.remove(0);
    write_finddata(cpu, args[1], &first)?;
    Some(object::create(cpu, Kind::Find { entries }, None))
}

/// The entries the search `handle` has still to give, or None when it
/// isn't a search.
fn search_of(cpu: &mut Cpu, handle: u32) -> Option<&mut Vec<FindEntry>> {
    let id = object::resolve(cpu, handle)?;
    match object::objects(cpu).get_mut(id) {
        Some(object::Object {
            kind: Kind::Find { entries },
            ..
        }) => Some(entries),
        _ => None,
    }
}

/// _findnext(handle, data): the search's next entry, as FindNextFileA
/// gives it, from what the search found at _findfirst, so deleting the
/// entry it gave last skips none; -1, errno ENOENT, past the last.
pub fn findnext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let next = match search_of(cpu, args[0]) {
        None => {
            set_errno(cpu, EINVAL);
            return Some(EOF);
        }
        Some(entries) => entries.first().cloned(),
    };
    let Some(next) = next else {
        set_errno(cpu, ENOENT);
        set_doserrno(cpu, 18);
        return Some(EOF);
    };
    write_finddata(cpu, args[1], &next)?;
    if let Some(entries) = search_of(cpu, args[0]) {
        entries.remove(0);
    }
    Some(0)
}

/// _findclose(handle): FindClose of the search.
pub fn findclose(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if search_of(cpu, args[0]).is_none() {
        set_errno(cpu, EINVAL);
        return Some(EOF);
    }
    object::close(cpu, args[0]);
    Some(0)
}

/// A name for a temporary file in `dir` that no file has, with `prefix`
/// (of at most 5 characters for an 8.3 name).
fn temp_name(cpu: &mut Cpu, dir: &str, prefix: &str) -> String {
    let prefix: String = prefix.chars().take(5).collect();
    loop {
        let n = state(cpu, S_TEMP_COUNT).wrapping_add(1);
        set_state(cpu, S_TEMP_COUNT, n);
        let name = if dir.is_empty() || dir.ends_with('\\') {
            format!("{}{}{}.", dir, prefix, base32(n))
        } else {
            format!("{}\\{}{}.", dir, prefix, base32(n))
        };
        let name = name.trim_end_matches('.').to_string() + ".";
        if !cpu.bus.disk.exists(&name) {
            return name;
        }
    }
}

fn base32(mut n: u32) -> String {
    let digits = b"0123456789abcdefghijklmnopqrstuv";
    let mut out = Vec::new();
    loop {
        out.push(digits[(n % 32) as usize]);
        n /= 32;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// tmpnam(buffer): a file in the root that isn't there, in `buffer` or
/// the thread's own: "\s", the process id and a dot, as MSVCRT names
/// it, with a number after the dot from the second call on.
pub fn tmpnam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let base = format!("\\s{}.", base32(super::super::process(cpu).id));
    let name = loop {
        let n = state(cpu, S_TMPNAM_COUNT);
        set_state(cpu, S_TMPNAM_COUNT, n.wrapping_add(1));
        let name = match n {
            0 => base.clone(),
            n => format!("{}{}", base, base32(n)),
        };
        if !cpu.bus.disk.exists(&name) {
            break name;
        }
    };
    let at = match args[0] {
        0 => thread_field(cpu, T_TMPNAM)?,
        at => at,
    };
    put_cstr(cpu, at, name.as_bytes())?;
    Some(at)
}

/// _tempnam(dir, prefix): a name in TMP's directory, or `dir`, in a
/// block of malloc's.
pub fn tempnam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dir = if args[0] == 0 {
        String::new()
    } else {
        dos_path(&cstr(cpu, args[0])?)
    };
    let prefix = if args[1] == 0 {
        String::new()
    } else {
        crate::dosstr::from_bytes(&cstr(cpu, args[1])?)
    };
    let tmp = super::startup::getenv_value(cpu, "TMP");
    let dir = match tmp {
        Some(tmp) if cpu.bus.disk.is_directory(&tmp) => tmp,
        _ if !dir.is_empty() && cpu.bus.disk.is_directory(&dir) => dir,
        _ => "\\".to_string(),
    };
    let name = temp_name(cpu, &dir, &prefix);
    let name = name.trim_end_matches('.');
    give_string(cpu, name.as_bytes(), 0, 0)
}

/// _mktemp(template): the "XXXXXX" at its end made a letter and the
/// process's number, the first letter that gives a name no file has.
pub fn mktemp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let template = cstr(cpu, args[0])?;
    if template.len() < 6 || !template.ends_with(b"XXXXXX") {
        set_errno(cpu, EINVAL);
        return Some(0);
    }
    let id = super::super::process(cpu).id;
    let digits = format!("{:05}", id % 100_000);
    let mut name = template.clone();
    let at = name.len() - 6;
    name[at + 1..].copy_from_slice(digits.as_bytes());
    for letter in b'a'..=b'z' {
        name[at] = letter;
        if !cpu.bus.disk.exists(&dos_path(&name)) {
            put(cpu, args[0], &name)?;
            return Some(args[0]);
        }
    }
    Some(0)
}
