//! Win16 OLE2's ILockBytes over a moveable global block.

use super::object::{
    E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, add_ref, make_object, output_address, storage,
    write_output,
};
use super::{current, ole_guid, read_guid};
use crate::cpu::Cpu;
use crate::win16::{global, peek, poke, read_32, write_32};
use crate::win32::com::S_OK;
use crate::win32::ole32::storage::{
    STG_E_INVALIDPOINTER, STG_E_MEDIUMFULL, STG_E_READFAULT, STG_E_WRITEFAULT,
};

const HANDLE: u32 = 8;
const DELETE: u32 = 12;
const LENGTH: u32 = 16;
const IID_ILOCKBYTES: u32 = 0xA;

const METHODS: &[&str] = &[
    "LockBytesQueryInterface",
    "ClipboardAddRef",
    "LockBytesRelease",
    "LockBytesReadAt",
    "LockBytesWriteAt",
    "LockBytesFlush",
    "LockBytesSetSize",
    "LockBytesLockRegion",
    "LockBytesUnlockRegion",
    "LockBytesStat",
];

fn backing(cpu: &mut Cpu, this: u32) -> Option<(u32, u16, u32)> {
    let (at, size) = storage(cpu, this, METHODS[0])?;
    if size < LENGTH + 4 {
        return None;
    }
    let handle = read_32(cpu, at + HANDLE) as u16;
    let length = read_32(cpu, at + LENGTH);
    Some((at, handle, length))
}

pub(super) fn make(cpu: &mut Cpu, input: u16, delete_on_release: u32) -> Result<u32, u32> {
    let (handle, length) = if input == 0 {
        let owner = current(cpu);
        let handle = global::alloc(cpu, global::GMEM_MOVEABLE, 0, owner, false);
        if handle == 0 {
            return Err(E_OUTOFMEMORY);
        }
        (handle, 0)
    } else {
        let block = global::get(cpu, input).ok_or(E_INVALIDARG)?;
        (block.handle, global::size(cpu, input))
    };
    let result = make_object(cpu, METHODS, &[handle.into(), delete_on_release, length]);
    if result.is_err() && input == 0 {
        global::free(cpu, handle);
    }
    result
}

pub(super) fn abandon(cpu: &mut Cpu, this: u32, owns_handle: bool) {
    if owns_handle
        && let Some((_, handle, _)) = backing(cpu, this)
    {
        global::free(cpu, handle);
    }
    super::free(cpu, this);
}

pub(in crate::win16) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, delete_on_release, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let this = match make(cpu, handle as u16, delete_on_release) {
        Ok(this) => this,
        Err(error) => return Some(error),
    };
    if write_output(cpu, out, &this.to_le_bytes()) {
        Some(S_OK)
    } else {
        abandon(cpu, this, handle == 0);
        Some(E_INVALIDARG)
    }
}

pub(in crate::win16) fn get_global(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let Some((_, handle, _)) = backing(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    Some(if write_output(cpu, out, &handle.to_le_bytes()) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) || backing(cpu, this).is_none() {
        return Some(E_INVALIDARG);
    }
    let Some(iid) = output_address(cpu, iid, 16) else {
        return Some(E_INVALIDARG);
    };
    let guid = read_guid(cpu, iid);
    if guid != ole_guid(0) && guid != ole_guid(IID_ILOCKBYTES) {
        return Some(E_NOINTERFACE);
    }
    if !write_output(cpu, out, &this.to_le_bytes()) {
        return Some(E_INVALIDARG);
    }
    add_ref(cpu, &[this]);
    Some(S_OK)
}

pub(crate) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((at, handle, _)) = backing(cpu, args[0]) else {
        return Some(0);
    };
    let delete = read_32(cpu, at + DELETE) != 0;
    let refs = super::object::release(cpu, args)?;
    if delete && refs == 0 {
        global::free(cpu, handle);
    }
    Some(refs)
}

fn resized(cpu: &mut Cpu, this: u32, length: u32) -> Result<u16, u32> {
    let Some((_, mut handle, previous)) = backing(cpu, this) else {
        return Err(E_INVALIDARG);
    };
    if length != previous {
        handle = global::realloc(cpu, handle, length, 0);
        if handle == 0 {
            return Err(STG_E_MEDIUMFULL);
        }
        let (at, _, _) = backing(cpu, this).ok_or(E_INVALIDARG)?;
        write_32(cpu, at + HANDLE, handle.into());
        write_32(cpu, at + LENGTH, length);
    }
    Ok(handle)
}

fn address(cpu: &Cpu, handle: u16, offset: u32, count: u32) -> Option<u32> {
    let block = global::get(cpu, handle)?;
    let end = offset.checked_add(count)?;
    (block.base != 0 && end <= block.size).then(|| block.base + offset)
}

/// Keep the memory object for a compound file that writes into it.
pub(crate) fn retain(cpu: &mut Cpu, this: u32) -> bool {
    backing(cpu, this).is_some() && add_ref(cpu, &[this]).is_some_and(|count| count != 0)
}

pub(crate) fn contents(cpu: &mut Cpu, this: u32) -> Option<Vec<u8>> {
    let (_, handle, length) = backing(cpu, this)?;
    if length == 0 {
        return Some(Vec::new());
    }
    let at = address(cpu, handle, 0, length)?;
    peek(cpu, at, length as usize)
}

pub(crate) fn replace(cpu: &mut Cpu, this: u32, data: &[u8]) -> Result<(), u32> {
    let length = u32::try_from(data.len()).map_err(|_| STG_E_MEDIUMFULL)?;
    let handle = resized(cpu, this, length)?;
    if length == 0 {
        return Ok(());
    }
    let at = address(cpu, handle, 0, length).ok_or(STG_E_WRITEFAULT)?;
    poke(cpu, at, data).then_some(()).ok_or(STG_E_WRITEFAULT)
}

pub(super) fn len(cpu: &mut Cpu, this: u32) -> Option<u32> {
    backing(cpu, this).map(|(_, _, length)| length)
}

pub(super) fn span(cpu: &mut Cpu, this: u32, start: u32, count: u32) -> Option<Vec<u8>> {
    let (_, handle, len) = backing(cpu, this)?;
    if start.checked_add(count)? > len {
        return None;
    }
    let at = address(cpu, handle, start, count)?;
    peek(cpu, at, count as usize)
}

pub(super) fn write_span(cpu: &mut Cpu, this: u32, start: u32, bytes: &[u8]) -> Result<(), u32> {
    let count = u32::try_from(bytes.len()).map_err(|_| STG_E_MEDIUMFULL)?;
    let end = start.checked_add(count).ok_or(STG_E_MEDIUMFULL)?;
    let length = len(cpu, this).ok_or(E_INVALIDARG)?;
    let handle = resized(cpu, this, length.max(end))?;
    let at = address(cpu, handle, start, count).ok_or(STG_E_WRITEFAULT)?;
    poke(cpu, at, bytes).then_some(()).ok_or(STG_E_WRITEFAULT)
}

fn transferred(cpu: &mut Cpu, out: u32, count: u32) -> bool {
    out == 0 || write_output(cpu, out, &count.to_le_bytes())
}

pub(in crate::win16) fn read_at(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, offset, high, buffer, count, out] = args else {
        unreachable!()
    };
    let Some((_, handle, length)) = backing(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let count = if high == 0 {
        count.min(length.saturating_sub(offset))
    } else {
        0
    };
    if !transferred(cpu, out, 0) {
        return Some(STG_E_INVALIDPOINTER);
    }
    if count == 0 {
        return Some(S_OK);
    }
    let Some(write) = output_address(cpu, buffer, count) else {
        return Some(STG_E_INVALIDPOINTER);
    };
    let Some(bytes) =
        address(cpu, handle, offset, count).and_then(|at| peek(cpu, at, count as usize))
    else {
        return Some(STG_E_READFAULT);
    };
    Some(
        if poke(cpu, write, &bytes) && transferred(cpu, out, count) {
            S_OK
        } else {
            STG_E_INVALIDPOINTER
        },
    )
}

pub(in crate::win16) fn write_at(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, offset, high, buffer, count, out] = args else {
        unreachable!()
    };
    let Some((_, _, length)) = backing(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if !transferred(cpu, out, 0) {
        return Some(STG_E_INVALIDPOINTER);
    }
    if count == 0 {
        return Some(S_OK);
    }
    let Some(end) = offset
        .checked_add(count)
        .filter(|&end| high == 0 && end <= global::MAX_ALLOC)
    else {
        return Some(STG_E_MEDIUMFULL);
    };
    let Some(bytes) =
        output_address(cpu, buffer, count).and_then(|at| peek(cpu, at, count as usize))
    else {
        return Some(STG_E_INVALIDPOINTER);
    };
    let handle = match resized(cpu, this, length.max(end)) {
        Ok(handle) => handle,
        Err(error) => return Some(error),
    };
    let Some(at) = address(cpu, handle, offset, count) else {
        return Some(STG_E_WRITEFAULT);
    };
    Some(if poke(cpu, at, &bytes) && transferred(cpu, out, count) {
        S_OK
    } else {
        STG_E_WRITEFAULT
    })
}

pub(in crate::win16) fn set_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, length, high] = args else {
        unreachable!()
    };
    if high != 0 {
        return Some(STG_E_MEDIUMFULL);
    }
    Some(resized(cpu, this, length).map_or_else(|error| error, |_| S_OK))
}

pub(in crate::win16) fn no_action(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if backing(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn stat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out, _] = args else {
        unreachable!()
    };
    let Some((_, _, length)) = backing(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let mut stat = [0; 72];
    stat[8..12].copy_from_slice(&length.to_le_bytes());
    Some(if write_output(cpu, out, &stat) {
        S_OK
    } else {
        STG_E_INVALIDPOINTER
    })
}
