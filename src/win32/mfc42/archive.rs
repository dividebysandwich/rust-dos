//! CArchive store mode on a growing CMemFile. See the Windows 98 SE
//! observations in fixtures/probe-mfc42-archive.

use super::{Cpu, address, empty, get, msvcrt, put, release, state, string_bytes};

// Position and logical length advance on a commit, whereas the
// allocation also covers the current writable window.
const GROW: u32 = 16;
const POSITION: u32 = 20;
const CAPACITY: u32 = 24;
const LENGTH: u32 = 28;
const DATA: u32 = 32;
const OWNED: u32 = 36;

// Inline archive operators advance CUR in the guest.
const DIRECT: u32 = 24;
const SIZE: u32 = 28;
const FILE: u32 = 32;
const CUR: u32 = 36;
const END: u32 = 40;
const START: u32 = 44;

pub(super) fn mem_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    cpu.bus.guest_fill(file, 40, 0);
    let class = address(cpu, "MemFileClass");
    put(cpu, state() + 0x11d0, class);
    put(cpu, file, state() + 0x11d0);
    let name = empty(cpu);
    put(cpu, file + 12, name);
    put(cpu, file + 4, u32::MAX);
    put(cpu, file + GROW, args[0]);
    put(cpu, file + OWNED, 1);
    Some(file)
}

pub(super) fn detach(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    let data = get(cpu, file + DATA);
    cpu.bus.guest_fill(file + POSITION, 16, 0);
    Some(data)
}

pub(super) fn drop_file(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    let owned = get(cpu, file + OWNED);
    release(cpu, file + 12);
    let data = detach(cpu, &[])?;
    if data != 0 && owned != 0 {
        msvcrt::heap_free(cpu, data);
    }
    Some(0)
}

pub(super) fn length(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let file = cpu.ecx();
    if super::disk::is_disk(cpu, file) {
        return super::disk::length(cpu, file);
    }
    if get(cpu, file) != state() + 0x11d0 {
        super::super::fatal(cpu, "MFC42 CFile length outside CMemFile", None);
        return None;
    }
    Some(get(cpu, file + LENGTH))
}

fn reserve(cpu: &mut Cpu, file: u32, end: u32) -> Option<u32> {
    let data = get(cpu, file + DATA);
    if end <= get(cpu, file + CAPACITY) {
        return Some(data);
    }
    let grow = get(cpu, file + GROW);
    let capacity = end.checked_next_multiple_of(grow)?;
    let data = msvcrt::startup::realloc(cpu, &[data, capacity])?;
    if data == 0 {
        super::super::fatal(cpu, "MFC42 CMemFile growth failed", None);
        return None;
    }
    put(cpu, file + DATA, data);
    put(cpu, file + CAPACITY, capacity);
    Some(data)
}

pub(super) fn archive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[file, mode, size, buffer] = args else {
        unreachable!()
    };
    if mode == 1 && buffer == 0 && super::disk::is_disk(cpu, file) {
        return super::disk::load(cpu, file, size);
    }
    if mode != 0 || buffer != 0 || get(cpu, file) != state() + 0x11d0 || get(cpu, file + GROW) == 0
    {
        super::super::fatal(
            cpu,
            "MFC42 archive outside growing CMemFile store mode",
            None,
        );
        return None;
    }
    let ar = cpu.ecx();
    // The constructor leaves the word at +48 alone. The empty
    // path shares CString's nil data, just like the file name.
    // See the sentinel check in fixtures/probe-mfc42-archive.
    cpu.bus.guest_fill(ar, 48, 0);
    put(cpu, ar + 52, 0);
    put(cpu, ar + 56, 0);
    put(cpu, ar + 60, 16);
    put(cpu, ar + 64, 137);
    let path = empty(cpu);
    put(cpu, ar + 16, path);
    put(cpu, ar + 4, 1);
    put(cpu, ar + 8, 1);
    put(cpu, ar + 12, u32::MAX);
    put(cpu, ar + DIRECT, 1);
    put(cpu, ar + SIZE, size.max(128));
    put(cpu, ar + FILE, file);
    Some(ar)
}

pub(super) fn flush(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    commit(cpu, cpu.ecx())
}

fn commit(cpu: &mut Cpu, ar: u32) -> Option<u32> {
    let file = get(cpu, ar + FILE);
    if file == 0 {
        return Some(0);
    }
    if get(cpu, ar + 20) == 1 {
        return super::disk::rewind(cpu, ar, file);
    }
    let used = get(cpu, ar + CUR).checked_sub(get(cpu, ar + START))?;
    let pos = get(cpu, file + POSITION).checked_add(used)?;
    let size = get(cpu, ar + SIZE);
    let end = pos.checked_add(size)?;
    let data = reserve(cpu, file, end)?;
    let len = get(cpu, file + LENGTH).max(pos);
    put(cpu, file + LENGTH, len);
    put(cpu, file + POSITION, pos);
    put(cpu, ar + START, data + pos);
    put(cpu, ar + CUR, data + pos);
    put(cpu, ar + END, data + end);
    Some(0)
}

pub(super) fn close(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    flush(cpu, &[])?;
    put(cpu, cpu.ecx() + FILE, 0);
    Some(0)
}

pub(super) fn drop_archive(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let closed = close(cpu, &[]);
    let ar = cpu.ecx();
    if get(cpu, ar + 20) == 1 {
        let start = get(cpu, ar + START);
        if start != 0 {
            msvcrt::heap_free(cpu, start);
            put(cpu, ar + START, 0);
        }
    }
    release(cpu, ar + 16);
    closed
}

pub(super) fn write_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ar = args[0];
    let bytes = string_bytes(cpu, args[1])?;
    let len = bytes.len() as u32;
    let mut prefix = vec![len.min(255) as u8];
    if len >= 255 {
        let marker = if len < 65534 { len as u16 } else { 65535 };
        prefix.extend(marker.to_le_bytes());
        if marker == 65535 {
            prefix.extend(len.to_le_bytes());
        }
    }
    if get(cpu, ar + FILE) == 0 || get(cpu, ar + SIZE) == 0 || get(cpu, ar + 20) != 0 {
        super::super::fatal(cpu, "MFC42 write outside an open archive", None);
        return None;
    }
    for mut rest in [prefix.as_slice(), bytes.as_slice()] {
        while !rest.is_empty() {
            let at = get(cpu, ar + CUR);
            let spare = get(cpu, ar + END).checked_sub(at)? as usize;
            if spare == 0 {
                commit(cpu, ar)?;
                continue;
            }
            let n = rest.len().min(spare);
            cpu.bus.guest_write_bytes(at, &rest[..n]);
            put(cpu, ar + CUR, at + n as u32);
            rest = &rest[n..];
            if n == spare {
                commit(cpu, ar)?;
            }
        }
    }
    Some(ar)
}
