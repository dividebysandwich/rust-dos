//! The IStream that a URL moniker's BindToStorage gives for a local file.
//! It reads the file itself, which it keeps open until the last Release,
//! others still free to write it. Everything is in its block in the
//! process heap, and the results are those of `fixtures/probe-url-moniker`.

use super::{FN_COPY, dll_index, reach, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN,
    S_FALSE, S_OK,
};
use crate::win32::kernel32;
use crate::win32::ole32::{
    self,
    stream::{IID_ISTREAM, STATSTG_SIZE, STGTY_STREAM},
};
use crate::win32::task::{self, Next, Task};

const E_FAIL: u32 = 0x8000_4005;
const STG_E_ACCESSDENIED: u32 = 0x8003_0005;
const STG_E_READFAULT: u32 = 0x8003_001E;

const GENERIC_READ: u32 = 0x8000_0000;
const SHARE_ALL: u32 = 3;
const OPEN_EXISTING: u32 = 3;

/// The stream's fields, from its interface: its references, the file's
/// handle, the position, whether the binding was one whose data the
/// program pulls (`bind::BINDF_PULLED`), and the file's path, in ANSI.
const REFS: u32 = com::HEADER;
const HANDLE: u32 = com::HEADER + 4;
const POSITION: u32 = com::HEADER + 8;
const PULLED: u32 = com::HEADER + 12;
const PATH: u32 = com::HEADER + 16;

/// The most CopyTo reads at once.
const CHUNK: u32 = 0x8000;

/// IStream::Write's place in a vtable.
const WRITE: u32 = 4;

/// The file `path` opened to read: its handle and size, or the error.
pub fn open(cpu: &mut Cpu, path: &str) -> Result<(u32, u32), u32> {
    let handle = kernel32::open_handle(cpu, path, GENERIC_READ, SHARE_ALL, OPEN_EXISTING)?;
    match kernel32::seek_file(cpu, handle, 0, 2) {
        Ok(size) => Ok((handle, size)),
        Err(error) => {
            kernel32::files::close(cpu, handle);
            Err(error)
        }
    }
}

/// A stream of the open file `handle`, with one reference. The handle is
/// closed if there is no memory for it.
pub fn new(cpu: &mut Cpu, path: &str, handle: u32, pulled: bool) -> Option<u32> {
    let bytes = crate::dosstr::to_bytes(path);
    let extra = PATH - com::HEADER + bytes.len() as u32 + 1;
    let Some(at) = com::new_interface(cpu, dll_index(), vtable("IUrlStream"), 0, extra) else {
        kernel32::files::close(cpu, handle);
        return None;
    };
    for (field, value) in [(REFS, 1), (HANDLE, handle), (PULLED, pulled as u32)] {
        cpu.bus.guest_write_32(at + field, value);
    }
    cpu.bus.guest_write_bytes(at + PATH, &bytes);
    Some(at)
}

fn is_stream(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this).is_some_and(|(v, _)| v == vtable("IUrlStream"))
}

fn field(cpu: &mut Cpu, this: u32, field: u32) -> u32 {
    cpu.bus.guest_read_32(this + field)
}

/// The file's size now: others can write to it while the stream is there.
fn size(cpu: &mut Cpu, this: u32) -> u32 {
    let handle = field(cpu, this, HANDLE);
    kernel32::seek_file(cpu, handle, 0, 2).unwrap_or(0)
}

fn path(cpu: &mut Cpu, this: u32) -> Vec<u8> {
    cpu.bus.guest_read_asciiz(this + PATH, 0x1000)
}

/// Up to `count` bytes from the position on, which moves past them.
fn take(cpu: &mut Cpu, this: u32, count: u32) -> Result<Vec<u8>, u32> {
    let handle = field(cpu, this, HANDLE);
    let position = field(cpu, this, POSITION);
    kernel32::seek_file(cpu, handle, position.into(), 0)?;
    let mut bytes = Vec::new();
    while (bytes.len() as u32) < count {
        let left = count - bytes.len() as u32;
        let chunk = kernel32::read_file(cpu, handle, left.min(CHUNK))?;
        if chunk.is_empty() {
            break;
        }
        bytes.extend(chunk);
    }
    cpu.bus
        .guest_write_32(this + POSITION, position + bytes.len() as u32);
    Ok(bytes)
}

/// QueryInterface: IUnknown and IStream. Windows' has no
/// ISequentialStream.
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    match Guid::read(cpu, iid) {
        Some(iid) if (iid == IID_IUNKNOWN || iid == IID_ISTREAM) && is_stream(cpu, this) => {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => Some(E_NOINTERFACE),
    }
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_stream(cpu, args[0]) {
        return Some(0);
    }
    let refs = field(cpu, args[0], REFS) + 1;
    cpu.bus.guest_write_32(args[0] + REFS, refs);
    Some(refs)
}

/// Release: the last one closes the file.
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_stream(cpu, this) {
        return Some(0);
    }
    let refs = field(cpu, this, REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        let handle = field(cpu, this, HANDLE);
        kernel32::files::close(cpu, handle);
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// Read(this, buffer, count, read): S_FALSE when nothing was read, at the
/// end or for no bytes.
pub fn read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, buffer, count, read] = args else {
        unreachable!()
    };
    if !is_stream(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let left = size(cpu, this).saturating_sub(field(cpu, this, POSITION));
    let count = count.min(left);
    if read != 0 && !cpu.bus.guest_probe(read, 4, true)
        || count != 0 && !cpu.bus.guest_probe(buffer, count as usize, true)
    {
        return None;
    }
    let Ok(bytes) = take(cpu, this, count) else {
        return Some(STG_E_READFAULT);
    };
    cpu.bus.guest_write_bytes(buffer, &bytes);
    if read != 0 {
        cpu.bus.guest_write_32(read, bytes.len() as u32);
    }
    Some(if bytes.is_empty() { S_FALSE } else { S_OK })
}

/// Write: the stream is for reading, and the count stays as it was.
pub fn write(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(STG_E_ACCESSDENIED)
}

/// Seek(this, move (64 bits), origin, position): past the end too, but not
/// before the start, which leaves the position.
pub fn seek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, low, high, origin, out] = args else {
        unreachable!()
    };
    if !is_stream(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if out != 0 && !cpu.bus.guest_probe(out, 8, true) {
        return None;
    }
    let base = match origin {
        0 => Some(0),
        1 => Some(field(cpu, this, POSITION)),
        2 => Some(size(cpu, this)),
        _ => None,
    };
    let by = (i64::from(high as i32) << 32) | i64::from(low);
    let to = base
        .and_then(|base| i64::from(base).checked_add(by))
        .and_then(|to| u32::try_from(to).ok());
    let Some(to) = to else {
        return Some(E_FAIL);
    };
    cpu.bus.guest_write_32(this + POSITION, to);
    if out != 0 {
        cpu.bus.guest_write_32(out, to);
        cpu.bus.guest_write_32(out + 4, 0);
    }
    Some(S_OK)
}

pub fn set_size(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_FAIL)
}

/// Commit, Revert, LockRegion and UnlockRegion.
pub fn not_implemented(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

/// CopyTo(this, target, count (64 bits), read, written).
pub fn copy_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, target, low, high, read, written] = args else {
        unreachable!()
    };
    if !is_stream(cpu, this) || ole32::stream::method(cpu, target, WRITE).is_none() {
        return Some(E_INVALIDARG);
    }
    if !reach(cpu, 4, 4) {
        return None;
    }
    let count = if high != 0 { u32::MAX } else { low };
    let Some(buffer) = kernel32::alloc_pages(cpu, CHUNK) else {
        return Some(E_OUTOFMEMORY);
    };
    let vars = vec![FN_COPY, this, target, count, read, written, buffer, 0, 0];
    task::start(cpu, task::URLMON, vars, 4)
}

/// CopyTo's step: after a Write (step 1), and before the next one.
pub fn copy_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (this, target, buffer) = (t.var(1), t.var(2), t.var(6));
    let mut hr = S_OK;
    if t.step != 0 {
        t.set(8, t.var(8).wrapping_add(cpu.bus.guest_read_32(t.scratch)));
        if super::failed(value) {
            hr = value;
        }
    }
    if hr == S_OK {
        let left = t.var(3) - t.var(7);
        let size = size(cpu, this).saturating_sub(field(cpu, this, POSITION));
        match take(cpu, this, left.min(size).min(CHUNK)) {
            Ok(bytes) if !bytes.is_empty() => {
                let n = bytes.len() as u32;
                cpu.bus.guest_write_bytes(buffer, &bytes);
                cpu.bus.guest_write_32(t.scratch, 0);
                t.set(7, t.var(7) + n);
                if let Some(write) = ole32::stream::method(cpu, target, WRITE) {
                    return Next::call(write, &[target, buffer, n, t.scratch], 1);
                }
                hr = E_INVALIDARG;
            }
            Ok(_) => {}
            Err(_) => hr = STG_E_READFAULT,
        }
    }
    kernel32::free_pages(cpu, buffer);
    for (out, count) in [(t.var(4), t.var(7)), (t.var(5), t.var(8))] {
        if out != 0 && cpu.bus.guest_probe(out, 8, true) {
            cpu.bus.guest_write_32(out, count);
            cpu.bus.guest_write_32(out + 4, 0);
        }
    }
    Next::Done(hr)
}

/// Stat(this, statstg, flags): the file's path as the name, also where the
/// flags ask for none, its times, and IStream's IID as the class. A stream
/// whose data the program pulls says nothing but its type.
pub fn stat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out, _] = args else {
        unreachable!()
    };
    if !is_stream(cpu, this) || out == 0 {
        return Some(E_INVALIDARG);
    }
    if !cpu.bus.guest_probe(out, STATSTG_SIZE, true) {
        return None;
    }
    cpu.bus.guest_fill(out, STATSTG_SIZE, 0);
    cpu.bus.guest_write_32(out + 4, STGTY_STREAM);
    cpu.bus.guest_write_bytes(out + 48, &IID_ISTREAM.0);
    if field(cpu, this, PULLED) != 0 {
        return Some(S_OK);
    }
    let path = path(cpu, this);
    let path = kernel32::ansi_to_wide(cpu, &path);
    let Some(name) = super::task_string(cpu, &path) else {
        return Some(E_OUTOFMEMORY);
    };
    let size = size(cpu, this);
    for (field, value) in [(0, name), (8, size), (40, GENERIC_READ)] {
        cpu.bus.guest_write_32(out + field, value);
    }
    let handle = field(cpu, this, HANDLE);
    kernel32::get_file_time(cpu, &[handle, out + 24, out + 32, out + 16]);
    Some(S_OK)
}

/// Clone(this, out): another stream on the file, at its start.
pub fn clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if !is_stream(cpu, this) || !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let path = crate::dosstr::from_bytes(&path(cpu, this));
    let Ok((handle, _)) = open(cpu, &path) else {
        return Some(E_FAIL);
    };
    let pulled = field(cpu, this, PULLED) != 0;
    let Some(copy) = new(cpu, &path, handle, pulled) else {
        return Some(E_OUTOFMEMORY);
    };
    com::write_out(cpu, out, copy);
    Some(S_OK)
}
