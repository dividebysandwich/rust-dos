//! CreateBindCtx: the bind context that a moniker's binding goes with.
//! It keeps the binding's options, objects under names (its parameters)
//! and the objects bound so far. URLMON's CreateAsyncBindCtx makes one,
//! and MFC's CAsyncMonikerFile opens a `file://` address with it, as
//! LEGO Creator: Knights' Kingdom does when a game starts.
//!
//! The context lives in guest memory: after the interface's header, its
//! references, its BIND_OPTS2, and the heads of two lists, the
//! parameters and the bound objects. A list's node is the address of the
//! next one, the object, and for a parameter its name in UTF-16 with
//! its 0.
//!
//! The results, the references and the order of the calls to the
//! objects are as Windows 98 SE gives them (`fixtures/probe-bind-context`),
//! but for the order in which the last Release lets go of the parameters.

use super::moniker::{get_running_object_table, units_at};
use super::{calls, dll_index, method, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, Guid, IID_IUNKNOWN, S_OK,
};

const IID_IBINDCTX: Guid = Guid::new(0xE, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// The answer for a name that no parameter has.
const E_FAIL: u32 = 0x8000_4005;

/// RevokeObjectBound's answer for an object that isn't bound.
const MK_E_NOTBOUND: u32 = 0x8004_01E9;

/// IUnknown's AddRef and Release.
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;

/// Where the context's fields are, from its interface.
const REFS: u32 = com::HEADER;
const OPTIONS: u32 = com::HEADER + 4;
const PARAMETERS: u32 = OPTIONS + OPTIONS_SIZE;
const BOUND: u32 = PARAMETERS + 4;
const EXTRA: u32 = BOUND + 4 - com::HEADER;

/// The size of BIND_OPTS2, the largest options there are.
const OPTIONS_SIZE: u32 = 32;

/// A new context's BIND_OPTS2: its size, grfFlags, grfMode
/// (STGM_READWRITE), dwTickCountDeadline, dwTrackFlags, dwClassContext
/// (CLSCTX_SERVER), locale and pServerInfo. The locale is US English's, as
/// on an English Windows 98; what it is on others wasn't probed.
const NEW_OPTIONS: [u32; 8] = [OPTIONS_SIZE, 0, 2, 0, 0, 0x15, 0x409, 0];

/// Where a node's object and a parameter's name are.
const OBJECT: u32 = 4;
const KEY: u32 = 8;

fn alloc(cpu: &mut Cpu, size: u32) -> Option<u32> {
    crate::win32::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size))
}

fn free(cpu: &mut Cpu, at: u32) {
    crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, at));
}

fn is_context(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this).is_some_and(|(v, _)| v == vtable("IBindCtx"))
}

/// The nodes of the list whose head is at `head`, each with its object
/// and the address of the pointer to it.
fn nodes(cpu: &mut Cpu, head: u32) -> Vec<(u32, u32, u32)> {
    let mut found = Vec::new();
    let mut link = head;
    loop {
        let node = cpu.bus.guest_read_32(link);
        if node == 0 || !cpu.bus.guest_probe(node, KEY as usize, true) {
            return found;
        }
        found.push((node, cpu.bus.guest_read_32(node + OBJECT), link));
        link = node;
    }
}

/// Take `node`, whose pointer is at `link`, out of its list.
fn remove(cpu: &mut Cpu, node: u32, link: u32) {
    let next = cpu.bus.guest_read_32(node);
    cpu.bus.guest_write_32(link, next);
    free(cpu, node);
}

/// Empty the list at `head`: the objects that were in it.
fn clear(cpu: &mut Cpu, head: u32) -> Vec<u32> {
    let list = nodes(cpu, head);
    cpu.bus.guest_write_32(head, 0);
    list.into_iter()
        .map(|(node, object, _)| {
            free(cpu, node);
            object
        })
        .collect()
}

/// The call of the method `index` of each of `objects`.
fn call_of(cpu: &mut Cpu, objects: &[u32], index: u32) -> Vec<Vec<u32>> {
    objects
        .iter()
        .filter_map(|&o| {
            method(cpu, o, index)
                .filter(|&m| m != 0)
                .map(|m| vec![m, o])
        })
        .collect()
}

/// The parameter named `key`: its node, object and pointer.
fn parameter(cpu: &mut Cpu, this: u32, key: &[u16]) -> Option<(u32, u32, u32)> {
    nodes(cpu, this + PARAMETERS)
        .into_iter()
        .find(|&(node, _, _)| units_at(cpu, node + KEY).as_deref() == Some(key))
}

/// A new context with `options` at the start of its BIND_OPTS2, the rest 0,
/// and one reference; also for URLMON's CreateAsyncBindCtx.
pub(in crate::win32) fn new_context(cpu: &mut Cpu, options: &[u32]) -> Option<u32> {
    let this = com::new_interface(cpu, dll_index(), vtable("IBindCtx"), 0, EXTRA)?;
    cpu.bus.guest_write_32(this + REFS, 1);
    for (i, &value) in options.iter().enumerate() {
        cpu.bus.guest_write_32(this + OPTIONS + 4 * i as u32, value);
    }
    Some(this)
}

/// CreateBindCtx(reserved, out): a new context with one reference, on
/// any thread, whether it has initialized COM or not.
pub fn create_bind_ctx(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[reserved, out] = args else {
        unreachable!()
    };
    if out == 0 || reserved != 0 {
        return Some(E_INVALIDARG);
    }
    let Some(this) = new_context(cpu, &NEW_OPTIONS) else {
        com::write_out(cpu, out, 0);
        return Some(E_OUTOFMEMORY);
    };
    if !com::write_out(cpu, out, this) {
        com::free_interface(cpu, this);
        return Some(E_INVALIDARG);
    }
    Some(S_OK)
}

/// QueryInterface(this, iid, out): IUnknown and IBindCtx.
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !is_context(cpu, this) || iid != IID_IUNKNOWN && iid != IID_IBINDCTX {
        return Some(E_NOINTERFACE);
    }
    add_ref(cpu, &[this]);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_context(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS) + 1;
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

/// Release(this): the last reference releases the bound objects, the
/// newest first, then the parameters in the order they were registered,
/// and frees the context. Windows 98 SE releases them in another order
/// (fixtures/probe-bind-context).
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_context(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs != 0 {
        return Some(refs);
    }
    let mut objects = clear(cpu, this + BOUND);
    objects.extend(clear(cpu, this + PARAMETERS));
    com::free_interface(cpu, this);
    let calls = call_of(cpu, &objects, RELEASE);
    calls::call_list(cpu, 0, &calls)
}

/// RegisterObjectBound(this, object): the context holds the object until
/// ReleaseBoundObjects. No object is no error.
pub fn register_object_bound(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, object] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if object == 0 {
        return Some(S_OK);
    }
    let Some(node) = alloc(cpu, KEY) else {
        return Some(E_OUTOFMEMORY);
    };
    // First in the list: ReleaseBoundObjects lets go of the newest first.
    let next = cpu.bus.guest_read_32(this + BOUND);
    cpu.bus.guest_write_32(node, next);
    cpu.bus.guest_write_32(node + OBJECT, object);
    cpu.bus.guest_write_32(this + BOUND, node);
    let calls = call_of(cpu, &[object], ADD_REF);
    calls::call_list(cpu, S_OK, &calls)
}

/// RevokeObjectBound(this, object): the newest registration of the object
/// goes.
pub fn revoke_object_bound(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, object] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) || object == 0 {
        return Some(E_INVALIDARG);
    }
    let found = nodes(cpu, this + BOUND)
        .into_iter()
        .find(|&(_, o, _)| o == object);
    let Some((node, _, link)) = found else {
        return Some(MK_E_NOTBOUND);
    };
    remove(cpu, node, link);
    let calls = call_of(cpu, &[object], RELEASE);
    calls::call_list(cpu, S_OK, &calls)
}

/// ReleaseBoundObjects(this).
pub fn release_bound_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_context(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let objects = clear(cpu, this + BOUND);
    let calls = call_of(cpu, &objects, RELEASE);
    calls::call_list(cpu, S_OK, &calls)
}

/// SetBindOptions(this, options): as many bytes as the options' cbStruct
/// says, that field with them, over the context's.
pub fn set_bind_options(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, options] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) || options == 0 || !cpu.bus.guest_probe(options, 4, false) {
        return Some(E_INVALIDARG);
    }
    let size = cpu.bus.guest_read_32(options);
    if size > OPTIONS_SIZE || !cpu.bus.guest_probe(options, size as usize, false) {
        return Some(E_INVALIDARG);
    }
    for i in 0..size {
        let byte = cpu.bus.guest_read_8(options + i);
        cpu.bus.guest_write_8(this + OPTIONS + i, byte);
    }
    Some(S_OK)
}

/// GetBindOptions(this, options): as many bytes as both cbStructs allow.
/// The caller's cbStruct then says how many they are.
pub fn get_bind_options(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, options] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) || options == 0 || !cpu.bus.guest_probe(options, 4, true) {
        return Some(E_INVALIDARG);
    }
    let own = cpu.bus.guest_read_32(this + OPTIONS);
    let size = cpu.bus.guest_read_32(options).min(own).min(OPTIONS_SIZE);
    if !cpu.bus.guest_probe(options, size as usize, true) {
        return Some(E_INVALIDARG);
    }
    for i in 0..size {
        let byte = cpu.bus.guest_read_8(this + OPTIONS + i);
        cpu.bus.guest_write_8(options + i, byte);
    }
    cpu.bus.guest_write_32(options, size);
    Some(S_OK)
}

/// IBindCtx::GetRunningObjectTable(this, out): the process's one.
pub fn running_object_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_running_object_table(cpu, &[0, args[1]])
}

/// RegisterObjectParam(this, key, object): the object under the name,
/// whose case counts, in place of the one that was there. A null name is
/// an access violation in the program, as on Windows 98 SE.
pub fn register_object_param(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, key, object] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) || object == 0 {
        return Some(E_INVALIDARG);
    }
    let name = units_at(cpu, key)?;
    let Some(node) = alloc(cpu, KEY + 2 * (name.len() as u32 + 1)) else {
        return Some(E_OUTOFMEMORY);
    };
    let mut calls = Vec::new();
    if let Some((old, object, link)) = parameter(cpu, this, &name) {
        remove(cpu, old, link);
        calls = call_of(cpu, &[object], RELEASE);
    }
    cpu.bus.guest_write_32(node, 0);
    cpu.bus.guest_write_32(node + OBJECT, object);
    for (i, unit) in name.into_iter().chain([0]).enumerate() {
        cpu.bus.guest_write_16(node + KEY + 2 * i as u32, unit);
    }
    let list = nodes(cpu, this + PARAMETERS);
    let end = list.last().map_or(this + PARAMETERS, |n| n.0);
    cpu.bus.guest_write_32(end, node);
    calls.extend(call_of(cpu, &[object], ADD_REF));
    calls::call_list(cpu, S_OK, &calls)
}

/// GetObjectParam(this, key, out): the object under the name, with a
/// reference for the caller; E_FAIL and null if there is none.
pub fn get_object_param(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, key, out] = args else {
        unreachable!()
    };
    if !is_context(cpu, this) || out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    if key == 0 {
        return Some(E_FAIL);
    }
    let name = units_at(cpu, key)?;
    let Some((_, object, _)) = parameter(cpu, this, &name) else {
        return Some(E_FAIL);
    };
    com::write_out(cpu, out, object);
    let calls = call_of(cpu, &[object], ADD_REF);
    calls::call_list(cpu, S_OK, &calls)
}

/// EnumObjectParam(this, out): E_NOTIMPL, as on Windows 98 SE.
pub fn enum_object_param(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !com::write_out(cpu, args[1], 0) {
        return Some(E_INVALIDARG);
    }
    Some(E_NOTIMPL)
}

/// RevokeObjectParam(this, key): E_FAIL if there is none of that name.
pub fn revoke_object_param(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, key] = args else { unreachable!() };
    if !is_context(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if key == 0 {
        return Some(E_FAIL);
    }
    let name = units_at(cpu, key)?;
    let Some((node, object, link)) = parameter(cpu, this, &name) else {
        return Some(E_FAIL);
    };
    remove(cpu, node, link);
    let calls = call_of(cpu, &[object], RELEASE);
    calls::call_list(cpu, S_OK, &calls)
}
