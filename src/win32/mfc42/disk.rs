//! Disk-backed CFile and buffered CArchive loads. See
//! fixtures/probe-mfc42-disk for the Windows 98 SE observations.

use super::super::{fatal, kernel32, seh};
use super::{Cpu, address, assign, empty, get, index, msvcrt, put, release, stubs};

fn kernel(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let api = kernel32::DLL.apis.iter().find(|a| a.name == name)?;
    (api.handler)(cpu, args).filter(|_| !cpu.bus.guest_faulted())
}

fn table() -> u32 {
    stubs::var_address(index(), 26)
}

pub(super) fn is_disk(cpu: &mut Cpu, file: u32) -> bool {
    file != 0 && get(cpu, file) == table()
}

// MFC throws a pointer. The catch owns the exception object, while
// the pointer itself lives below the stub's return address. Use the
// existing MSVCRT C++ unwinder for pointer matching and cleanups.
fn missing(cpu: &mut Cpu, path: &[u8]) -> Option<u32> {
    let info = table() + 32;
    let list = info + 16;
    put(cpu, info + 12, list);
    put(cpu, list, 4);
    for (i, name) in [
        ".PAVCFileException@@",
        ".PAVCException@@",
        ".PAVCObject@@",
        ".PAX",
    ]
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
    let obj = msvcrt::heap_alloc(cpu, 20)?;
    let vtable = table() + 16;
    let delete = address(cpu, "DeleteFileException");
    put(cpu, vtable + 4, delete);
    put(cpu, obj, vtable);
    put(cpu, obj + 4, 1);
    put(cpu, obj + 8, 2);
    put(cpu, obj + 12, 2);
    let nil = empty(cpu);
    put(cpu, obj + 16, nil);
    assign(cpu, obj + 16, path)?;
    let slot = cpu.esp().wrapping_sub(4);
    put(cpu, slot, obj);
    seh::raise_at(cpu, slot, 0xe06d7363, 1, &[0x19930520, slot, info])
}

pub(super) fn delete_exception(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    release(cpu, obj + 16);
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}

pub(super) fn open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    let (access, creation) = match args[1] {
        0 => (0x80000000, 3),
        0x1001 => (0x40000000, 2),
        _ => {
            fatal(cpu, "MFC42 unsupported CFile open mode", None);
            return None;
        }
    };
    let scratch = msvcrt::heap_alloc(cpu, 260)?;
    let n = kernel(cpu, "GetFullPathNameA", &[args[0], 260, scratch, 0])?;
    if n == 0 || n >= 260 {
        msvcrt::heap_free(cpu, scratch);
        fatal(cpu, "MFC42 CFile path resolution", None);
        return None;
    }
    let path = msvcrt::bytes(cpu, scratch, n)?;
    msvcrt::heap_free(cpu, scratch);
    let h = kernel(
        cpu,
        "CreateFileA",
        &[args[0], access, 0, 0, creation, 0x80, 0],
    )?;
    if h == u32::MAX {
        if kernel(cpu, "GetLastError", &[])? == 2 {
            return missing(cpu, &path);
        }
        fatal(cpu, "MFC42 CFile open error", None);
        return None;
    }
    let class = address(cpu, "FileClass");
    put(cpu, table(), class);
    put(cpu, file, table());
    put(cpu, file + 4, h);
    put(cpu, file + 8, 1);
    let nil = empty(cpu);
    put(cpu, file + 12, nil);
    assign(cpu, file + 12, &path)?;
    Some(file)
}

pub(super) fn length(cpu: &mut Cpu, file: u32) -> Option<u32> {
    let h = get(cpu, file + 4);
    kernel(cpu, "GetFileSize", &[h, 0])
}

pub(super) fn close(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let f = cpu.ecx();
    let h = get(cpu, f + 4);
    if h != u32::MAX && get(cpu, f + 8) != 0 {
        kernel(cpu, "CloseHandle", &[h])?;
    }
    put(cpu, f + 4, u32::MAX);
    put(cpu, f + 8, 0);
    release(cpu, f + 12);
    let nil = empty(cpu);
    put(cpu, f + 12, nil);
    Some(0)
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
    let start = msvcrt::heap_alloc(cpu, size)?;
    cpu.bus.guest_fill(ar, 48, 0);
    put(cpu, ar + 4, 1);
    put(cpu, ar + 12, u32::MAX);
    let nil = empty(cpu);
    put(cpu, ar + 16, nil);
    let path = super::string_bytes(cpu, file + 12)?;
    assign(cpu, ar + 16, &path)?;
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
    Some(ar)
}

// Keep the unread tail at the front. The requested count is the
// additional data needed, not the total size of the next window.
fn refill(cpu: &mut Cpu, ar: u32, need: u32) -> Option<u32> {
    let file = get(cpu, ar + 32);
    let size = get(cpu, ar + 28);
    let start = get(cpu, ar + 44);
    let cur = get(cpu, ar + 36);
    let end = get(cpu, ar + 40);
    if !is_disk(cpu, file)
        || get(cpu, ar + 20) != 1
        || cur < start
        || end < cur
        || end - start > size
    {
        fatal(cpu, "MFC42 invalid CArchive read window", None);
        return None;
    }
    let left = end - cur;
    if left != 0 {
        let tail = msvcrt::bytes(cpu, cur, left)?;
        cpu.bus.guest_write_bytes(start, &tail);
    }
    let added = transfer(cpu, file, "ReadFile", start + left, size - left)?;
    put(cpu, ar + 36, start);
    put(cpu, ar + 40, start + left + added);
    if added < need {
        fatal(cpu, "MFC42 unexpected end of archive", None);
        return None;
    }
    Some(0)
}

pub(super) fn fill(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    refill(cpu, cpu.ecx(), args[0])
}

pub(super) fn rewind(cpu: &mut Cpu, ar: u32, file: u32) -> Option<u32> {
    let end = get(cpu, ar + 40);
    let cur = get(cpu, ar + 36);
    if cur < end {
        let h = get(cpu, file + 4);
        kernel(cpu, "SetFilePointer", &[h, cur.wrapping_sub(end), 0, 1])?;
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
