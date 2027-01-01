//! Disk-backed CFile and buffered CArchive loads. See
//! fixtures/probe-mfc42-disk for the Windows 98 SE observations.

use super::super::{fatal, kernel32, last_error, seh, set_last_error};
use super::exceptions::{self, Kind};
use super::{Cpu, address, assign, empty, get, index, msvcrt, process, put, release, stubs};

pub(super) fn kernel(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let api = kernel32::DLL.apis.iter().find(|a| a.name == name)?;
    (api.handler)(cpu, args).filter(|_| !cpu.bus.guest_faulted())
}

fn table() -> u32 {
    stubs::var_address(index(), 26)
}

/// CFile's virtual table.
fn file_table() -> u32 {
    stubs::var_address(index(), 37)
}

/// CFile's virtual methods by slot, of those that are built in: the
/// others are GetPosition, GetFileName and more (see
/// fixtures/probe-mfc42-file-table).
const METHODS: [(u32, &str); 6] = [
    (0, "FileClass"),
    (1, "DeleteCFile"),
    (10, "CFile_Open"),
    (14, "CFile_GetLength"),
    (16, "CFile_Write"),
    (21, "CFile_Close"),
];

pub(super) fn is_disk(cpu: &mut Cpu, file: u32) -> bool {
    // A file of an older saved machine has its table before the throw
    // record.
    file != 0 && [file_table(), table()].contains(&get(cpu, file))
}

// MFC throws a pointer. The catch owns the exception object, while
// the pointer itself lives below the stub's return address. Use the
// existing MSVCRT C++ unwinder for pointer matching and cleanups.
// A file's exception comes with its CString and the Windows error.
fn raise_exception(cpu: &mut Cpu, file: Option<(u32, u32)>) -> Option<u32> {
    // Separate type records survive nested throws of the other class.
    let (info, kind, class, size) = if file.is_some() {
        (table() + 32, Kind::File, ".PAVCFileException@@", 20)
    } else {
        let archive = stubs::var_address(index(), 27);
        (archive, Kind::Archive, ".PAVCArchiveException@@", 16)
    };
    let list = info + 16;
    put(cpu, info + 12, list);
    put(cpu, list, 4);
    for (i, name) in [class, ".PAVCException@@", ".PAVCObject@@", ".PAX"]
        .iter()
        .enumerate()
    {
        let ty = list + 20 + i as u32 * 64;
        put(cpu, list + 4 + i as u32 * 4, ty);
        put(cpu, ty, 1);
        put(cpu, ty + 4, ty + 28);
        put(cpu, ty + 12, u32::MAX);
        put(cpu, ty + 20, 4);
        cpu.bus.guest_write_bytes(ty + 36, name.as_bytes());
    }
    let Some(obj) = msvcrt::heap_alloc(cpu, size) else {
        if let Some((name, _)) = file {
            release(cpu, name);
        }
        return None;
    };
    let vtable = exceptions::table(cpu, kind);
    put(cpu, obj, vtable);
    put(cpu, obj + 4, 1);
    let nil = empty(cpu);
    if let Some((name, error)) = file {
        put(cpu, obj + 8, exceptions::cause(error));
        put(cpu, obj + 12, error);
        // Transfer the staged CString to the exception.
        let path = get(cpu, name);
        put(cpu, obj + 16, path);
        put(cpu, name, nil);
    } else {
        put(cpu, obj + 8, 3);
        put(cpu, obj + 12, nil);
    }
    let slot = cpu.esp().wrapping_sub(4);
    put(cpu, slot, obj);
    if cpu.bus.guest_faulted() {
        release(cpu, obj + size - 4);
        msvcrt::heap_free(cpu, obj);
        return None;
    }
    seh::raise_at(cpu, slot, 0xe06d7363, 1, &[0x19930520, slot, info])
}

pub(super) fn delete_exception(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    // Exceptions of older saved machines have the tables after CFile's.
    let old_archive = get(cpu, obj) == table() + 24;
    match exceptions::kind(cpu, obj) {
        Some(Kind::Base) => {}
        Some(Kind::Archive) => release(cpu, obj + 12),
        None if old_archive => release(cpu, obj + 12),
        Some(Kind::File) | None => release(cpu, obj + 16),
    }
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}

// The access, sharing and creation that CFile's mode asks for. The
// Windows 98 SE runtime takes an access of 3 and opens the file for
// neither reading nor writing; 4.21 refuses it. See
// fixtures/probe-mfc42-exceptions.
fn open_mode(mode: u32) -> (u32, u32, u32) {
    let access = match mode & 3 {
        0 => 0x8000_0000,
        1 => 0x4000_0000,
        2 => 0xC000_0000,
        _ => 0,
    };
    let share = match mode & 0x70 {
        0x20 => 1,
        0x30 => 2,
        0x40 => 3,
        _ => 0,
    };
    // OPEN_EXISTING, CREATE_ALWAYS, or OPEN_ALWAYS to keep the bytes.
    let creation = match mode & 0x3000 {
        0x1000 => 2,
        0x3000 => 4,
        _ => 3,
    };
    (access, share, creation)
}

// CFile(): no handle, and an empty name.
pub(super) fn construct(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    for (slot, name) in METHODS {
        let method = address(cpu, name);
        put(cpu, file_table() + slot * 4, method);
    }
    put(cpu, file, file_table());
    put(cpu, file + 4, u32::MAX);
    put(cpu, file + 8, 0);
    let nil = empty(cpu);
    put(cpu, file + 12, nil);
    Some(file)
}

// Opens the constructed `file`, and leaves its full path in it even
// when Windows refuses. The error that refused it.
fn open_file(cpu: &mut Cpu, file: u32, passed: u32, mode: u32) -> Option<Result<(), u32>> {
    let name = file + 12;
    put(cpu, file + 4, u32::MAX);
    put(cpu, file + 8, 0);
    let scratch = msvcrt::heap_alloc(cpu, 260)?;
    let path = kernel(cpu, "GetFullPathNameA", &[passed, 260, scratch, 0]).and_then(|n| {
        if n == 0 || n >= 260 {
            let mut path = msvcrt::cstr(cpu, passed)?;
            path.truncate(259);
            Some(path)
        } else {
            msvcrt::bytes(cpu, scratch, n)
        }
    });
    msvcrt::heap_free(cpu, scratch);
    let path = path?;
    release(cpu, name);
    let nil = empty(cpu);
    put(cpu, name, nil);
    // Resolve and allocate the filename before CREATE_ALWAYS can
    // truncate an existing save.
    assign(cpu, name, &path)?;
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (access, share, creation) = open_mode(mode);
    let args = [passed, access, share, 0, creation, 0x80, 0];
    let handle = kernel(cpu, "CreateFileA", &args)?;
    if handle == u32::MAX {
        return Some(Err(kernel(cpu, "GetLastError", &[])?));
    }
    // modeNoInherit: a child process doesn't get the handle
    // (fixtures/probe-mfc42-file-table).
    if mode & 0x80 != 0 {
        process(cpu).handles.exclude_from_inheritance(handle);
    }
    put(cpu, file + 4, handle);
    put(cpu, file + 8, 1);
    if cpu.bus.guest_faulted() {
        kernel(cpu, "CloseHandle", &[handle]);
        return None;
    }
    Some(Ok(()))
}

// CFile(name, mode): a file that can't be opened throws.
pub(super) fn open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let file = construct(cpu, &[])?;
    let Some(opened) = open_file(cpu, file, args[0], args[1]) else {
        release(cpu, file + 12);
        return None;
    };
    let Err(error) = opened else {
        return Some(file);
    };
    // The exception holds the name as it was passed.
    let passed = msvcrt::cstr(cpu, args[0])?;
    assign(cpu, file + 12, &passed)?;
    raise_exception(cpu, Some((file + 12, error)))
}

// Open(name, mode, exception): FALSE when the file can't be opened, with
// the error and the passed name in the exception, if there is one.
pub(super) fn open_method(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Err(error) = open_file(cpu, cpu.ecx(), args[0], args[1])? else {
        return Some(1);
    };
    let exception = args[2];
    if exception != 0 {
        put(cpu, exception + 8, exceptions::cause(error));
        put(cpu, exception + 12, error);
        let passed = msvcrt::cstr(cpu, args[0])?;
        assign(cpu, exception + 16, &passed)?;
    }
    Some(0)
}

pub(super) fn length(cpu: &mut Cpu, file: u32) -> Option<u32> {
    let h = get(cpu, file + 4);
    kernel(cpu, "GetFileSize", &[h, 0])
}

pub(super) fn close(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let f = cpu.ecx();
    let h = get(cpu, f + 4);
    let closed = if h != u32::MAX && get(cpu, f + 8) != 0 {
        kernel(cpu, "CloseHandle", &[h])
    } else {
        Some(1)
    };
    put(cpu, f + 4, u32::MAX);
    put(cpu, f + 8, 0);
    release(cpu, f + 12);
    let nil = empty(cpu);
    put(cpu, f + 12, nil);
    if closed? == 0 {
        fatal(cpu, "MFC42 CFile close failed", None);
        return None;
    }
    Some(0)
}

// The destructor a program calls through the table, with 1 to free the
// object too.
pub(super) fn delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    close(cpu, &[])?;
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, file);
    }
    Some(file)
}

fn transfer(cpu: &mut Cpu, f: u32, op: &str, data: u32, n: u32) -> Option<u32> {
    let h = get(cpu, f + 4);
    let count = msvcrt::heap_alloc(cpu, 4)?;
    let ok = kernel(cpu, op, &[h, data, n, count, 0]);
    let done = get(cpu, count);
    msvcrt::heap_free(cpu, count);
    if ok? == 0 || (op == "WriteFile" && done != n) {
        fatal(cpu, "MFC42 CFile transfer error", None);
        return None;
    }
    Some(done)
}

pub(super) fn write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    transfer(cpu, cpu.ecx(), "WriteFile", args[0], args[1])
}

pub(super) fn load(cpu: &mut Cpu, file: u32, size: u32) -> Option<u32> {
    let ar = cpu.ecx();
    let size = size.max(128);
    let path = super::string_bytes(cpu, file + 12)?;
    cpu.bus.guest_fill(ar, 48, 0);
    put(cpu, ar + 4, 1);
    put(cpu, ar + 12, u32::MAX);
    let nil = empty(cpu);
    put(cpu, ar + 16, nil);
    assign(cpu, ar + 16, &path)?;
    let Some(start) = msvcrt::heap_alloc(cpu, size) else {
        release(cpu, ar + 16);
        return None;
    };
    put(cpu, ar + 20, 1);
    put(cpu, ar + 28, size);
    put(cpu, ar + 32, file);
    put(cpu, ar + 36, start + size);
    put(cpu, ar + 40, start + size);
    put(cpu, ar + 44, start);
    put(cpu, ar + 52, 0);
    put(cpu, ar + 56, 0);
    put(cpu, ar + 60, 64);
    put(cpu, ar + 64, 137);
    if cpu.bus.guest_faulted() {
        msvcrt::heap_free(cpu, start);
        release(cpu, ar + 16);
        return None;
    }
    Some(ar)
}

/// The file of an archive that loads from one, if its window is sound and
/// all of it there: a call that meets a page that isn't runs again, and
/// must not have taken anything from the window by then.
fn check_load(cpu: &mut Cpu, ar: u32) -> Option<u32> {
    let file = get(cpu, ar + 32);
    let size = get(cpu, ar + 28);
    let start = get(cpu, ar + 44);
    let cur = get(cpu, ar + 36);
    let end = get(cpu, ar + 40);
    if !is_disk(cpu, file)
        || get(cpu, ar + 20) != 1
        || size == 0
        || cur < start
        || end < cur
        || end - start > size
    {
        fatal(cpu, "MFC42 invalid CArchive read window", None);
        return None;
    }
    cpu.bus
        .guest_probe(start, size as usize, true)
        .then_some(file)
}

// Keep the unread tail at the front. The requested count is the
// additional data needed, not the total size of the next window.
fn refill(cpu: &mut Cpu, ar: u32, need: u32) -> Option<u32> {
    let file = check_load(cpu, ar)?;
    let size = get(cpu, ar + 28);
    let start = get(cpu, ar + 44);
    let cur = get(cpu, ar + 36);
    let end = get(cpu, ar + 40);
    let left = end - cur;
    if left != 0 {
        let tail = msvcrt::bytes(cpu, cur, left)?;
        cpu.bus.guest_write_bytes(start, &tail);
    }
    let added = transfer(cpu, file, "ReadFile", start + left, size - left)?;
    put(cpu, ar + 36, start);
    put(cpu, ar + 40, start + left + added);
    if added < need {
        // FillBuffer counts newly read bytes. Both the old tail and
        // the bytes read at EOF remain available in the archive.
        return raise_exception(cpu, None);
    }
    Some(0)
}

/// Read(data, count): the number of bytes that there were. What the window
/// doesn't have comes straight from the file, in whole windows. Unless
/// that was all the file had, the window is filled anew, also when nothing
/// more is asked for. See fixtures/probe-mfc42-string-list.
pub(super) fn read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[data, count] = args else { unreachable!() };
    let ar = cpu.ecx();
    if count == 0 {
        return Some(0);
    }
    let file = check_load(cpu, ar)?;
    let size = get(cpu, ar + 28);
    // As for the window, before anything is taken: the part of the buffer
    // that the call writes, which can be less than `count` at the file's
    // end (fixtures/probe-mfc42-string-list), or for whole windows all that
    // ReadFile below is asked for.
    let left = get(cpu, ar + 40) - get(cpu, ar + 36);
    let h = get(cpu, file + 4);
    let error = last_error(cpu);
    let at = kernel(cpu, "SetFilePointer", &[h, 0, 0, 1])?;
    let there = left.saturating_add(length(cpu, file)?.saturating_sub(at));
    set_last_error(cpu, error);
    // The queries call themselves pure, but the reads below aren't.
    crate::idle::not_pure(cpu);
    let direct = count.saturating_sub(left) / size * size;
    let written = match direct {
        0 => count.min(there),
        direct => count.min(there).max(left + direct),
    };
    if !cpu.bus.guest_probe(data, written as usize, true) {
        return None;
    }
    let first = copy_window(cpu, ar, data, count)?;
    let rest = count - first;
    if rest == 0 {
        return Some(count);
    }
    let whole = rest / size * size;
    let mut read = 0;
    if whole != 0 {
        read = transfer(cpu, file, "ReadFile", data.wrapping_add(first), whole)?;
    }
    if read == whole {
        let start = get(cpu, ar + 44);
        let filled = transfer(cpu, file, "ReadFile", start, size)?;
        put(cpu, ar + 36, start);
        put(cpu, ar + 40, start + filled);
        let to = data.wrapping_add(first + read);
        read += copy_window(cpu, ar, to, rest - whole)?;
    }
    Some(first + read)
}

/// Copy up to `count` bytes of the window to `to`. How many there were.
fn copy_window(cpu: &mut Cpu, ar: u32, to: u32, count: u32) -> Option<u32> {
    let cur = get(cpu, ar + 36);
    let count = count.min(get(cpu, ar + 40).checked_sub(cur)?);
    let bytes = msvcrt::bytes(cpu, cur, count)?;
    cpu.bus.guest_write_bytes(to, &bytes);
    put(cpu, ar + 36, cur + count);
    Some(count)
}

/// ReadCount(): a word, or a double word after FFFFh. A part that the
/// window has only some of is read with the next bytes of the file, and a
/// file that ends before it throws, as FillBuffer does.
pub(super) fn read_count(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ar = cpu.ecx();
    let word = value(cpu, ar, 2)?;
    if word != 0xffff {
        return Some(word);
    }
    value(cpu, ar, 4)
}

fn value(cpu: &mut Cpu, ar: u32, size: u32) -> Option<u32> {
    check_load(cpu, ar)?;
    let left = get(cpu, ar + 40).checked_sub(get(cpu, ar + 36))?;
    if left < size {
        refill(cpu, ar, size - left)?;
    }
    let cur = get(cpu, ar + 36);
    let mut bytes = [0; 4];
    bytes[..size as usize].copy_from_slice(&msvcrt::bytes(cpu, cur, size)?);
    put(cpu, ar + 36, cur + size);
    Some(u32::from_le_bytes(bytes))
}

pub(super) fn fill(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    refill(cpu, cpu.ecx(), args[0])
}

pub(super) fn rewind(cpu: &mut Cpu, ar: u32, file: u32) -> Option<u32> {
    let end = get(cpu, ar + 40);
    let cur = get(cpu, ar + 36);
    if cur < end {
        let h = get(cpu, file + 4);
        let at = kernel(cpu, "SetFilePointer", &[h, cur.wrapping_sub(end), 0, 1])?;
        if at == u32::MAX && kernel(cpu, "GetLastError", &[])? != 0 {
            fatal(cpu, "MFC42 archive rewind failed", None);
            return None;
        }
        put(cpu, ar + 36, end);
    }
    Some(0)
}

fn take(cpu: &mut Cpu, ar: u32, mut n: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while n != 0 {
        let cur = get(cpu, ar + 36);
        let count = n.min(get(cpu, ar + 40).checked_sub(cur)?);
        if count == 0 {
            refill(cpu, ar, 1)?;
            continue;
        }
        out.extend(msvcrt::bytes(cpu, cur, count)?);
        put(cpu, ar + 36, cur + count);
        n -= count;
    }
    Some(out)
}

pub(super) fn read_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ar = args[0];
    let mut n = take(cpu, ar, 1)?[0] as u32;
    if n == 255 {
        n = u16::from_le_bytes(take(cpu, ar, 2)?.try_into().ok()?) as u32;
        if n == 65534 {
            fatal(cpu, "MFC42 Unicode archive string", None);
            return None;
        }
        if n == 65535 {
            n = u32::from_le_bytes(take(cpu, ar, 4)?.try_into().ok()?);
        }
    }
    let data = take(cpu, ar, n)?;
    assign(cpu, args[1], &data)?;
    Some(ar)
}
