//! Win16 OLE2's IStream over the same movable global block as ILockBytes.

use super::lock_bytes;
use super::object::{
    E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, add_ref, output_address, return_object, storage,
    write_output,
};
use super::{ole_guid, read_guid};
use crate::cpu::Cpu;
use crate::win16::{read_32, write_32};
use crate::win32::com::S_OK;
use crate::win32::ole32::storage::{
    STG_E_INVALIDFUNCTION, STG_E_INVALIDPOINTER, STG_E_MEDIUMFULL, STG_E_READFAULT,
};

const BYTES: u32 = 8;
const POSITION: u32 = 12;
const IID_ISTREAM: u32 = 0xC;

const METHODS: &[&str] = &[
    "MemoryStreamQueryInterface",
    "ClipboardAddRef",
    "MemoryStreamRelease",
    "MemoryStreamRead",
    "MemoryStreamWrite",
    "MemoryStreamSeek",
    "MemoryStreamSetSize",
    "MemoryStreamCopyTo",
    "MemoryStreamCommit",
    "MemoryStreamRevert",
    "MemoryStreamLockRegion",
    "MemoryStreamUnlockRegion",
    "MemoryStreamStat",
    "MemoryStreamClone",
];

fn open(cpu: &mut Cpu, this: u32) -> Option<(u32, u32, u64)> {
    let (at, size) = storage(cpu, this, METHODS[0])?;
    if size < POSITION + 8 {
        return None;
    }
    let position = wide(read_32(cpu, at + POSITION), read_32(cpu, at + POSITION + 4));
    Some((at, read_32(cpu, at + BYTES), position))
}

fn wide(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

fn set_position(cpu: &mut Cpu, this: u32, position: u64) {
    if let Some((at, _, _)) = open(cpu, this) {
        write_32(cpu, at + POSITION, position as u32);
        write_32(cpu, at + POSITION + 4, (position >> 32) as u32);
    }
}

fn wrap(cpu: &mut Cpu, out: u32, backing: u32, position: u64) -> u32 {
    return_object(
        cpu,
        out,
        METHODS,
        &[backing, position as u32, (position >> 32) as u32],
    )
}

pub(in crate::win16) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, delete_on_release, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let backing = match lock_bytes::make(cpu, handle as u16, delete_on_release) {
        Ok(backing) => backing,
        Err(error) => return Some(error),
    };
    let result = wrap(cpu, out, backing, 0);
    if result != S_OK {
        lock_bytes::abandon(cpu, backing, handle == 0);
    }
    Some(result)
}

pub(in crate::win16) fn get_global(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, backing, _)) = open(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    lock_bytes::get_global(cpu, &[backing, args[1]])
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) || open(cpu, this).is_none() {
        return Some(E_INVALIDARG);
    }
    let Some(iid) = output_address(cpu, iid, 16) else {
        return Some(E_INVALIDARG);
    };
    let iid = read_guid(cpu, iid);
    if iid != ole_guid(0) && iid != ole_guid(IID_ISTREAM) {
        return Some(E_NOINTERFACE);
    }
    if !write_output(cpu, out, &this.to_le_bytes()) {
        return Some(E_INVALIDARG);
    }
    add_ref(cpu, &[this]);
    Some(S_OK)
}

pub(in crate::win16) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, backing, _)) = open(cpu, args[0]) else {
        return Some(0);
    };
    let count = super::object::release(cpu, args)?;
    if count == 0 {
        lock_bytes::release(cpu, &[backing]);
    }
    Some(count)
}

pub(in crate::win16) fn read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, buffer, count, out] = args else {
        unreachable!()
    };
    let Some((_, backing, position)) = open(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let length = u64::from(lock_bytes::len(cpu, backing).unwrap_or_default());
    let result = lock_bytes::read_at(
        cpu,
        &[
            backing,
            position as u32,
            (position >> 32) as u32,
            buffer,
            count,
            out,
        ],
    )?;
    if result == S_OK {
        set_position(
            cpu,
            this,
            position + length.saturating_sub(position).min(count.into()),
        );
    }
    Some(result)
}

pub(in crate::win16) fn write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, buffer, count, out] = args else {
        unreachable!()
    };
    let Some((_, backing, position)) = open(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let result = lock_bytes::write_at(
        cpu,
        &[
            backing,
            position as u32,
            (position >> 32) as u32,
            buffer,
            count,
            out,
        ],
    )?;
    if result == S_OK {
        set_position(cpu, this, position + u64::from(count));
    }
    Some(result)
}

pub(in crate::win16) fn seek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, low, high, origin, out] = args else {
        unreachable!()
    };
    let Some((_, backing, position)) = open(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let base = match origin {
        0 => 0,
        1 => position,
        2 => u64::from(lock_bytes::len(cpu, backing).unwrap_or_default()),
        _ => return Some(STG_E_INVALIDFUNCTION),
    };
    let Some(next) = base.checked_add_signed(wide(low, high) as i64) else {
        return Some(STG_E_INVALIDFUNCTION);
    };
    if out != 0 && !write_output(cpu, out, &next.to_le_bytes()) {
        return Some(STG_E_INVALIDPOINTER);
    }
    set_position(cpu, this, next);
    Some(S_OK)
}

pub(in crate::win16) fn set_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, backing, _)) = open(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    lock_bytes::set_size(cpu, &[backing, args[1], args[2]])
}

fn write_count(cpu: &mut Cpu, out: u32, count: u64) -> bool {
    out == 0 || write_output(cpu, out, &count.to_le_bytes())
}

pub(in crate::win16) fn copy_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, target, low, high, read, written] = args else {
        unreachable!()
    };
    if !write_count(cpu, read, 0) || !write_count(cpu, written, 0) || target == 0 {
        return Some(STG_E_INVALIDPOINTER);
    }
    let Some((_, source, from)) = open(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let Some((_, destination, to)) = open(cpu, target) else {
        return Some(E_NOTIMPL);
    };
    let length = u64::from(lock_bytes::len(cpu, source).unwrap_or_default());
    let count = length.saturating_sub(from).min(wide(low, high));
    if count == 0 {
        return Some(S_OK);
    }
    let Some(data) = lock_bytes::span(cpu, source, from as u32, count as u32) else {
        return Some(STG_E_READFAULT);
    };
    let Ok(start) = u32::try_from(to) else {
        return Some(STG_E_MEDIUMFULL);
    };
    if let Err(error) = lock_bytes::write_span(cpu, destination, start, &data) {
        return Some(error);
    }
    set_position(cpu, this, from + count);
    set_position(cpu, target, to + count);
    write_count(cpu, read, count);
    write_count(cpu, written, count);
    Some(S_OK)
}

pub(in crate::win16) fn no_action(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if open(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn lock_region(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(STG_E_INVALIDFUNCTION)
}

pub(in crate::win16) fn stat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, backing, _)) = open(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    lock_bytes::stat(cpu, &[backing, args[1], args[2]])
}

pub(in crate::win16) fn clone_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let Some((_, backing, position)) = open(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if !lock_bytes::retain(cpu, backing) {
        return Some(E_INVALIDARG);
    }
    let result = wrap(cpu, out, backing, position);
    if result != S_OK {
        lock_bytes::release(cpu, &[backing]);
    }
    Some(result)
}
