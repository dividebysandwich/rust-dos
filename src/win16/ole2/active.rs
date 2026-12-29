//! The Win16 Automation active-object table.

pub(in crate::win16) mod proxy;

use super::{CO_E_NOTINITIALIZED, Class, call_method, cdecl_words, current, dx_ax};
use super::{guid_dwords, method_address, ole, ole_guid, read_guid, this_task, thunk};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win16::{linear, peek, poke, read_32, write_32};
use crate::win32::com::{E_NOINTERFACE, E_OUTOFMEMORY, S_OK};

const MK_E_UNAVAILABLE: u32 = 0x8004_01E3;
const MK_S_MONIKERALREADYREGISTERED: u32 = 0x0004_01E7;
const E_INVALIDARG16: u32 = 0x8000_0003;
const QUERIES: [u32; 6] = [8, 3, 0x1B, 0, 0x18, 0x19];
const IDENTITY_QUERY: usize = 3;

pub(in crate::win16) fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [object, clsid, _flags, out] = args[..] else {
        unreachable!()
    };
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if out == 0 {
        return Some(E_INVALIDARG16);
    }
    write_32(cpu, out, 0);
    if method_address(cpu, object, 0) == 0 || clsid == 0 || peek(cpu, clsid, 16).is_none() {
        return Some(E_INVALIDARG16);
    }
    let resume = Context::of(cpu);
    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    let Some(sp) = sp.checked_sub(20) else {
        return Some(E_OUTOFMEMORY);
    };
    let scratch = (u32::from(ss) << 16) | u32::from(sp);
    if linear(cpu, scratch) == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let request = Registration {
        object,
        clsid: guid_dwords(read_guid(cpu, clsid)),
        out,
        task: current(cpu),
        scratch,
        identity: 0,
        query: 0,
    };
    request.query(cpu, resume)
}

pub(in crate::win16) fn revoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let task = current(cpu);
    let registrations = &mut ole(cpu).active_objects;
    let Some(index) = registrations
        .iter()
        .position(|entry| entry.task == task && entry.cookie == args[0])
    else {
        return Some(E_INVALIDARG16);
    };
    let entry = registrations.remove(index);
    if registrations
        .iter()
        .any(|remaining| remaining.task == entry.task && remaining.object == entry.object)
    {
        return Some(S_OK);
    }
    call_method(cpu, entry.object, 2, &[], "", Some(S_OK))
}

pub(in crate::win16) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, _reserved, out] = args[..] else {
        unreachable!()
    };
    if !initialized(cpu) && !tearing_down(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if out == 0 {
        return Some(E_INVALIDARG16);
    }
    write_32(cpu, out, 0);
    if clsid == 0 || peek(cpu, clsid, 16).is_none() {
        return Some(E_INVALIDARG16);
    }
    let clsid = guid_dwords(read_guid(cpu, clsid));
    let entry = ole(cpu)
        .active_objects
        .iter()
        .find(|entry| entry.clsid == clsid)
        .cloned();
    let Some(entry) = entry else {
        return Some(MK_E_UNAVAILABLE);
    };
    if entry.task != current(cpu) {
        return proxy::lookup(cpu, &entry, out);
    }
    write_32(cpu, out, entry.object);
    call_method(cpu, entry.object, 1, &[], "", Some(S_OK))
}

fn initialized(cpu: &mut Cpu) -> bool {
    this_task(cpu).is_some_and(|task| task.co_inits != 0)
}

/// COM still answers lookups during the last uninitialize's Release
/// calls. A nested initialization reports S_FALSE and ends with the
/// outer one, as the active-object probe on Windows 98 SE shows.
pub(super) fn tearing_down(cpu: &mut Cpu) -> bool {
    thunk::call16_pending(cpu, thunk::THEN_OLE_ACTIVE_CLEANUP)
}

/// Remove the task's cookies and give back its distinct held references.
pub(super) fn remove_task(cpu: &mut Cpu, task: u16) -> Vec<u32> {
    let mut objects = Vec::new();
    ole(cpu).active_objects.retain(|entry| {
        if entry.task != task {
            return true;
        }
        if !objects.contains(&entry.object) {
            objects.push(entry.object);
        }
        false
    });
    proxy::disconnect_owner(cpu, task, &mut objects);
    proxy::drop_client(cpu, task);
    objects
}


/// The standard object's registration calls QueryInterface in stages.
/// A slot on the caller's stack survives each query and is discarded
/// with the stack if the task exits from a callback.
struct Registration {
    object: u32,
    clsid: [u32; 4],
    out: u32,
    task: u16,
    scratch: u32,
    identity: u32,
    query: usize,
}

impl Registration {
    fn data(&self, releasing: bool) -> Vec<u32> {
        let [a, b, c, d] = self.clsid;
        vec![
            self.object,
            a,
            b,
            c,
            d,
            self.out,
            self.task.into(),
            self.scratch,
            self.identity,
            self.query as u32,
            releasing.into(),
        ]
    }

    fn query(&self, cpu: &mut Cpu, resume: Context) -> Option<u32> {
        let target = method_address(cpu, self.object, 0);
        if target == 0 {
            return self.fail(cpu, resume, E_NOINTERFACE);
        }
        let at = linear(cpu, self.scratch);
        poke(cpu, at, &ole_guid(QUERIES[self.query]));
        write_32(cpu, at + 16, 0);
        let words = cdecl_words(self.object, &[self.scratch, self.scratch + 16], "ll");
        thunk::call16_at(
            cpu,
            target,
            &words,
            0,
            resume,
            thunk::THEN_OLE_ACTIVE_QUERY,
            self.data(false),
            self.stack(),
        );
        None
    }

    fn stack(&self) -> (u16, u16) {
        ((self.scratch >> 16) as u16, self.scratch as u16)
    }

    fn held(&self, cpu: &mut Cpu) -> bool {
        ole(cpu)
            .active_objects
            .iter()
            .any(|entry| entry.task == self.task && entry.object == self.identity)
    }

    fn complete(&self, cpu: &mut Cpu, resume: Context) -> Option<u32> {
        if current(cpu) != self.task || !initialized(cpu) {
            return self.fail(cpu, resume, CO_E_NOTINITIALIZED);
        }
        let held = self.held(cpu);
        let state = ole(cpu);
        let duplicate = state
            .active_objects
            .iter()
            .any(|entry| entry.clsid == self.clsid);
        state.next_cookie = state.next_cookie.wrapping_add(1).max(1);
        let cookie = state.next_cookie;
        state.active_objects.push(Class {
            clsid: self.clsid,
            object: self.identity,
            cookie,
            task: self.task,
        });
        write_32(cpu, self.out, cookie);
        let result = if duplicate {
            MK_S_MONIKERALREADYREGISTERED
        } else {
            S_OK
        };
        if held {
            return release(cpu, self.identity, resume, result);
        }
        Some(result)
    }

    fn fail(&self, cpu: &mut Cpu, resume: Context, result: u32) -> Option<u32> {
        if self.identity != 0 {
            return release(cpu, self.identity, resume, result);
        }
        Some(result)
    }
}

/// Release objects before the DLLs and allocator of this initialization.
/// The resources are detached from the task while guest Release runs,
/// so a new CoInitialize has its own allocator and library refs.
pub(super) fn finish_task(
    cpu: &mut Cpu,
    resume: Context,
    malloc: u32,
    libraries: &[u16],
    objects: &[u32],
) -> Option<u32> {
    for (index, &object) in objects.iter().enumerate() {
        let target = method_address(cpu, object, 2);
        if target != 0 {
            let words = [(object >> 16) as u16, object as u16];
            let mut data = vec![malloc, libraries.len() as u32];
            data.extend(libraries.iter().copied().map(u32::from));
            data.extend_from_slice(&objects[index + 1..]);
            thunk::call16(
                cpu,
                target,
                &words,
                0,
                resume,
                thunk::THEN_OLE_ACTIVE_CLEANUP,
                data,
            );
            return None;
        }
    }

    // Guest Release callbacks can look up a foreign active object.
    // Drop any proxy they acquired before ending this COM session.
    proxy::drop_client(cpu, current(cpu));
    for &handle in libraries {
        crate::win16::module::release(cpu, handle);
    }
    release(cpu, malloc, resume, 0)
}

pub(in crate::win16) fn then_finish_task(
    cpu: &mut Cpu,
    _: u32,
    data: &[u32],
    ctx: &mut Context,
) -> Option<u32> {
    let (libraries, objects) = data[2..].split_at(data[1] as usize);
    let libraries: Vec<_> = libraries.iter().map(|&handle| handle as u16).collect();
    finish_task(cpu, *ctx, data[0], &libraries, objects).and_then(|result| dx_ax(ctx, result))
}

fn release(cpu: &mut Cpu, object: u32, resume: Context, result: u32) -> Option<u32> {
    let target = method_address(cpu, object, 2);
    if target == 0 {
        return Some(result);
    }
    let words = [(object >> 16) as u16, object as u16];
    thunk::call16(
        cpu,
        target,
        &words,
        0,
        resume,
        thunk::THEN_OLE_METHOD,
        vec![1, result],
    );
    None
}

pub(in crate::win16) fn then_query(
    cpu: &mut Cpu,
    value: u32,
    data: &[u32],
    ctx: &mut Context,
) -> Option<u32> {
    let [
        object,
        a,
        b,
        c,
        d,
        out,
        task,
        scratch,
        identity,
        query,
        releasing,
    ] = data[..]
    else {
        unreachable!()
    };
    let mut request = Registration {
        object,
        clsid: [a, b, c, d],
        out,
        task: task as u16,
        scratch,
        identity,
        query: query as usize,
    };
    if releasing == 0 {
        let interface = read_32(cpu, linear(cpu, scratch) + 16);
        if request.query == IDENTITY_QUERY {
            if value != S_OK || interface == 0 {
                let error = if value == S_OK { E_NOINTERFACE } else { value };
                return request
                    .fail(cpu, *ctx, error)
                    .and_then(|result| dx_ax(ctx, result));
            }
            request.identity = interface;
        } else if value == S_OK && interface != 0 {
            let target = method_address(cpu, interface, 2);
            if target != 0 {
                let words = [(interface >> 16) as u16, interface as u16];
                thunk::call16_at(
                    cpu,
                    target,
                    &words,
                    0,
                    *ctx,
                    thunk::THEN_OLE_ACTIVE_QUERY,
                    request.data(true),
                    request.stack(),
                );
                return None;
            }
        }
    }
    request.query += 1;
    let result = if request.query == QUERIES.len()
        || (request.query == IDENTITY_QUERY + 1 && request.held(cpu))
    {
        request.complete(cpu, *ctx)
    } else {
        request.query(cpu, *ctx)
    };
    result.and_then(|result| dx_ax(ctx, result))
}
