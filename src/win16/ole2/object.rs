//! Objects whose vtable and state live in the Win16 task allocator.

use super::{alloc, free};
use crate::cpu::Cpu;
use crate::win16::{builtin, kernel, linear, poke, read_32, write_32};
use crate::win32::com::S_OK;

// Win16 OLE's original HRESULTs predate the Win32 values.
pub(super) const E_NOTIMPL: u32 = 0x8000_0001;
pub(super) const E_OUTOFMEMORY: u32 = 0x8000_0002;
pub(super) const E_INVALIDARG: u32 = 0x8000_0003;
pub(super) const E_NOINTERFACE: u32 = 0x8000_0004;

const REFS: u32 = 4;

/// Put the vtable and its small state in the task allocator's guest
/// memory, so the object and its reference count survive a save state.
pub(super) fn make_object(cpu: &mut Cpu, methods: &[&str], state: &[u32]) -> Result<u32, u32> {
    let vtable_offset = 8 + u32::try_from(state.len())
        .map_err(|_| E_OUTOFMEMORY)?
        .checked_mul(4)
        .ok_or(E_OUTOFMEMORY)?;
    let bytes = vtable_offset + 4 * methods.len() as u32;
    if bytes > u16::MAX.into() {
        return Err(E_OUTOFMEMORY);
    }
    let module = builtin::find("KERNEL").ok_or(E_NOTIMPL)?;
    let addresses: Vec<_> = methods
        .iter()
        .map(|name| builtin::stub_address(cpu, module, name))
        .collect::<Option<_>>()
        .ok_or(E_NOTIMPL)?;
    let object = alloc(cpu, bytes);
    if object == 0 {
        return Err(E_OUTOFMEMORY);
    }
    let at = linear(cpu, object);
    write_32(cpu, at, object + vtable_offset);
    write_32(cpu, at + REFS, 1);
    for (i, &word) in state.iter().chain(&addresses).enumerate() {
        write_32(cpu, at + 8 + 4 * i as u32, word);
    }
    Ok(object)
}

/// The address and size of an object with the named first method.
pub(super) fn storage(cpu: &mut Cpu, object: u32, method: &str) -> Option<(u32, u32)> {
    let size = super::size(cpu, object)?;
    if size < 8 {
        return None;
    }
    let at = linear(cpu, object);
    let query_slot = output_address(cpu, read_32(cpu, at), 4)?;
    let kernel = builtin::find("KERNEL")?;
    let query = builtin::stub_address(cpu, kernel, method)?;
    (read_32(cpu, query_slot) == query).then_some((at, size))
}

pub(super) fn output_address(cpu: &Cpu, out: u32, bytes: u32) -> Option<u32> {
    (!kernel::bad_range(cpu, out, bytes)).then(|| linear(cpu, out))
}

pub(super) fn write_output(cpu: &mut Cpu, out: u32, bytes: &[u8]) -> bool {
    output_address(cpu, out, bytes.len() as u32).is_some_and(|at| poke(cpu, at, bytes))
}

pub(super) fn return_object(cpu: &mut Cpu, out: u32, methods: &[&str], state: &[u32]) -> u32 {
    let object = match make_object(cpu, methods, state) {
        Ok(object) => object,
        Err(status) => return status,
    };
    // Allocating an object can move the Win16 heap that holds the
    // caller's output. Resolve that far pointer after the allocation.
    if write_output(cpu, out, &object.to_le_bytes()) {
        S_OK
    } else {
        free(cpu, object);
        E_INVALIDARG
    }
}

pub(in crate::win16) fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !super::size(cpu, args[0]).is_some_and(|size| size >= 8) {
        return Some(0);
    }
    let at = linear(cpu, args[0]) + REFS;
    let refs = read_32(cpu, at).saturating_add(1);
    write_32(cpu, at, refs);
    Some(refs)
}

pub(in crate::win16) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !super::size(cpu, args[0]).is_some_and(|size| size >= 8) {
        return Some(0);
    }
    let at = linear(cpu, args[0]) + REFS;
    let refs = read_32(cpu, at).saturating_sub(1);
    if refs == 0 {
        free(cpu, args[0]);
    } else {
        write_32(cpu, at, refs);
    }
    Some(refs)
}
