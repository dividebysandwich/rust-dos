//! CreateOleAdviseHolder: the object an OLE object keeps its advise
//! sinks in, to call their IAdviseSink::OnRename, OnSave and OnClose.
//! MFC's COleControl makes one for its control's IOleObject::Advise;
//! Demise's demiseanim.ocx calls it when its town loads.
//!
//! The holder lives in guest memory: after the interface's header, its
//! references, the number of its slots and the address of their array,
//! each slot a sink or 0. A sink's cookie is its slot's place plus one.
//! The results, cookies and references that
//! `tests/conformance/wine/ole32/advhold.c` checks are as Windows 98 SE
//! gives them (`fixtures/probe-advise-holder-win98`). What a null
//! argument returns, which free slot is reused first and the order of
//! the Send calls have no probe yet (#4070). The slot array and its
//! growth follow Wine's ole32/oleobj.c (LGPL 2.1 or later), a lead only:
//!
//! Copyright 1999 Noel Borthwick

use super::{calls, dll_index, method, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN,
    S_OK,
};
use crate::win32::task::{Next, Task};

const IID_IOLEADVISEHOLDER: Guid =
    Guid::new(0x111, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// IOleAdviseHolder::Unadvise's answer for a cookie that names no sink.
const OLE_E_NOCONNECTION: u32 = 0x8004_0004;

/// IUnknown's AddRef and Release, IAdviseSink's OnRename, OnSave and
/// OnClose.
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
const ON_RENAME: u32 = 5;
const ON_SAVE: u32 = 6;
const ON_CLOSE: u32 = 7;

/// Where the holder's fields are, from its interface.
const REFS: u32 = com::HEADER;
const SLOTS: u32 = com::HEADER + 4;
const ARRAY: u32 = com::HEADER + 8;

/// The slots a new array has, and how many more each growth adds.
const STEP: u32 = 10;

fn alloc(cpu: &mut Cpu, size: u32) -> Option<u32> {
    let at = crate::win32::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size))?;
    cpu.bus.guest_fill(at, size as usize, 0);
    Some(at)
}

fn free(cpu: &mut Cpu, at: u32) {
    crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, at));
}

fn is_holder(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this)
        .is_some_and(|(v, _)| v == vtable("IOleAdviseHolder"))
}

/// The holder's sinks, with their slots' places.
fn sinks(cpu: &mut Cpu, this: u32) -> Vec<(u32, u32)> {
    let slots = cpu.bus.guest_read_32(this + SLOTS);
    let array = cpu.bus.guest_read_32(this + ARRAY);
    (0..slots)
        .map(|i| (i, cpu.bus.guest_read_32(array + 4 * i)))
        .filter(|&(_, sink)| sink != 0)
        .collect()
}

/// CreateOleAdviseHolder(out): a new holder with no sinks and one
/// reference.
pub fn create_ole_advise_holder(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let Some(array) = alloc(cpu, 4 * STEP) else {
        return Some(E_OUTOFMEMORY);
    };
    let Some(this) = com::new_interface(cpu, dll_index(), vtable("IOleAdviseHolder"), 0, 12)
    else {
        free(cpu, array);
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    cpu.bus.guest_write_32(this + SLOTS, STEP);
    cpu.bus.guest_write_32(this + ARRAY, array);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

/// QueryInterface(this, iid, out): IUnknown and IOleAdviseHolder.
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !is_holder(cpu, this) || iid != IID_IUNKNOWN && iid != IID_IOLEADVISEHOLDER {
        return Some(E_NOINTERFACE);
    }
    let refs = cpu.bus.guest_read_32(this + REFS);
    cpu.bus.guest_write_32(this + REFS, refs + 1);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_holder(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS) + 1;
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

/// Release(this): the last reference releases every sink and frees the
/// holder.
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_holder(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs != 0 {
        return Some(refs);
    }
    let calls: Vec<Vec<u32>> = sinks(cpu, this)
        .into_iter()
        .filter_map(|(_, sink)| method(cpu, sink, RELEASE).map(|m| vec![m, sink]))
        .collect();
    let array = cpu.bus.guest_read_32(this + ARRAY);
    free(cpu, array);
    com::free_interface(cpu, this);
    calls::call_list(cpu, 0, &calls)
}

/// Advise(this, sink, out): the sink goes in the first free slot, the
/// array growing when none is, with a reference of the holder's; `out`
/// gets its cookie.
pub fn advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, sink, out] = args else {
        unreachable!()
    };
    if out != 0 {
        com::write_out(cpu, out, 0);
    }
    if !is_holder(cpu, this) || out == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(add_ref) = method(cpu, sink, ADD_REF).filter(|&m| m != 0) else {
        return Some(E_INVALIDARG);
    };
    let slots = cpu.bus.guest_read_32(this + SLOTS);
    let mut array = cpu.bus.guest_read_32(this + ARRAY);
    let free_slot = (0..slots).find(|&i| cpu.bus.guest_read_32(array + 4 * i) == 0);
    let slot = match free_slot {
        Some(slot) => slot,
        None => {
            let Some(grown) = alloc(cpu, 4 * (slots + STEP)) else {
                return Some(E_OUTOFMEMORY);
            };
            for i in 0..slots {
                let sink = cpu.bus.guest_read_32(array + 4 * i);
                cpu.bus.guest_write_32(grown + 4 * i, sink);
            }
            free(cpu, array);
            array = grown;
            cpu.bus.guest_write_32(this + SLOTS, slots + STEP);
            cpu.bus.guest_write_32(this + ARRAY, array);
            slots
        }
    };
    cpu.bus.guest_write_32(array + 4 * slot, sink);
    com::write_out(cpu, out, slot + 1);
    calls::call_list(cpu, S_OK, &[vec![add_ref, sink]])
}

/// Unadvise(this, cookie): the sink of the cookie goes, and the holder's
/// reference to it.
pub fn unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, cookie] = args else {
        unreachable!()
    };
    if !is_holder(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let slots = cpu.bus.guest_read_32(this + SLOTS);
    let array = cpu.bus.guest_read_32(this + ARRAY);
    let Some(slot) = cookie.checked_sub(1).filter(|&s| s < slots) else {
        return Some(OLE_E_NOCONNECTION);
    };
    let sink = cpu.bus.guest_read_32(array + 4 * slot);
    if sink == 0 {
        return Some(OLE_E_NOCONNECTION);
    }
    cpu.bus.guest_write_32(array + 4 * slot, 0);
    match method(cpu, sink, RELEASE).filter(|&m| m != 0) {
        Some(release) => calls::call_list(cpu, S_OK, &[vec![release, sink]]),
        None => Some(S_OK),
    }
}

/// EnumAdvise(this, out): E_NOTIMPL, an answer Microsoft's page allows,
/// with no enumerator made (`out` gets null).
pub fn enum_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[1];
    if out != 0 {
        com::write_out(cpu, out, 0);
    }
    Some(E_NOTIMPL)
}

/// Call `index` of each sink with `extra` after the sink, then S_OK.
///
/// A sink's method may change the holder: unadvise a sink, its own or
/// another, which the holder then lets go of, or release the holder's
/// last reference. So each call reads the slots again (`send_step`): a
/// sink no longer in its slot isn't called, and the calls end once the
/// holder is gone, whose last Release let go of the sinks left. No probe
/// has had a sink change the holder during a Send.
fn send(cpu: &mut Cpu, this: u32, index: u32, extra: &[u32]) -> Option<u32> {
    if !is_holder(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let mut vars = vec![calls::ADVISE_SEND, this, index, 0];
    vars.extend_from_slice(extra);
    calls::start(cpu, vars, 0)
}

/// A step of `send`: the holder is variable 1, the method's place in
/// IAdviseSink's vtable variable 2, the next slot to look at variable 3,
/// and the method's arguments after the sink are from variable 4 on.
/// Calls the sink of the first slot from there that has one, or ends.
pub fn send_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let (this, index) = (t.var(1), t.var(2));
    if !is_holder(cpu, this) {
        return Next::Done(S_OK);
    }
    let slots = cpu.bus.guest_read_32(this + SLOTS);
    let array = cpu.bus.guest_read_32(this + ARRAY);
    for slot in t.var(3)..slots {
        let sink = cpu.bus.guest_read_32(array.wrapping_add(slot.wrapping_mul(4)));
        let Some(m) = method(cpu, sink, index).filter(|&m| m != 0) else {
            continue;
        };
        t.set(3, slot + 1);
        let mut args = vec![sink];
        args.extend_from_slice(t.vars.get(4..).unwrap_or_default());
        return Next::call(m, &args, t.step.wrapping_add(1).max(1));
    }
    Next::Done(S_OK)
}

/// SendOnRename(this, moniker): each sink's OnRename(moniker).
pub fn send_on_rename(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    send(cpu, args[0], ON_RENAME, &[args[1]])
}

/// SendOnSave(this): each sink's OnSave.
pub fn send_on_save(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    send(cpu, args[0], ON_SAVE, &[])
}

/// SendOnClose(this): each sink's OnClose.
pub fn send_on_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    send(cpu, args[0], ON_CLOSE, &[])
}
