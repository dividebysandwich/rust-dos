//! The callback a program gives a binding: RegisterBindStatusCallback puts
//! it in the bind context, as a parameter under the name `_BSCB_Holder_`.
//! The parameter is an object of URLMON's that holds the callback and
//! passes its IBindStatusCallback calls on. Windows' holder has
//! IServiceProvider, IHttpNegotiate and IAuthenticate as well, which
//! nothing here asks it for.
//!
//! The context is called as any object is, so one that a program made
//! itself works too.

use super::{
    FN_FORWARD, FN_REGISTER, FN_RELEASE, FN_REVOKE, dll_index, failed, method, reach, vtable,
    write_string,
};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN, S_OK,
};
use crate::win32::ole32::{bindctx, stream};
use crate::win32::task::{self, Next, Task};

const KEY: &str = "_BSCB_Holder_";
const FORMATS_KEY: &str = "_EnumFORMATETC_";
/// The bytes that the longer name takes.
pub const KEY_SIZE: u32 = 2 * (FORMATS_KEY.len() as u32 + 1);

const IID_IBINDSTATUSCALLBACK: Guid = Guid::new(
    0x79EA_C9C1,
    0xBAF9,
    0x11CE,
    [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
);
const IID_ISERVICEPROVIDER: Guid = Guid::new(
    0x6D51_40C1,
    0x7436,
    0x11CE,
    [0x80, 0x34, 0x00, 0xAA, 0x00, 0x60, 0x09, 0xFA],
);

// Places in the vtables of IUnknown and IBindCtx.
pub const QUERY_INTERFACE: u32 = 0;
pub const ADD_REF: u32 = 1;
pub const RELEASE: u32 = 2;
const REGISTER_PARAM: u32 = 9;
pub const GET_PARAM: u32 = 10;
const REVOKE_PARAM: u32 = 12;

/// The holder's fields: its references and the callback.
const REFS: u32 = com::HEADER;
const CALLBACK: u32 = com::HEADER + 4;

/// The BIND_OPTS of CreateAsyncBindCtx's context: 16 bytes,
/// BIND_MAYBOTHERUSER, STGM_READWRITE and STGM_SHARE_EXCLUSIVE, and no
/// deadline.
const ASYNC_OPTIONS: [u32; 4] = [16, 1, 0x12, 0];

/// Write the parameter's name at `at`.
pub fn write_key(cpu: &mut Cpu, at: u32) {
    let key: Vec<u16> = KEY.encode_utf16().collect();
    write_string(cpu, at, &key);
}

/// The callback that `holder` holds, if it is a holder.
pub fn held(cpu: &mut Cpu, holder: u32) -> Option<u32> {
    let (v, _) = com::interface_of(cpu, dll_index(), holder)?;
    (v == vtable("IUrlHolder")).then(|| cpu.bus.guest_read_32(holder + CALLBACK))
}

/// The holder's QueryInterface.
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    match Guid::read(cpu, iid) {
        Some(iid)
            if (iid == IID_IUNKNOWN || iid == IID_IBINDSTATUSCALLBACK)
                && held(cpu, this).is_some() =>
        {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => Some(E_NOINTERFACE),
    }
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if held(cpu, args[0]).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(args[0] + REFS) + 1;
    cpu.bus.guest_write_32(args[0] + REFS, refs);
    Some(refs)
}

/// Release: the last one releases the callback.
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let Some(callback) = held(cpu, this) else {
        return Some(0);
    };
    if !reach(cpu, 0, 1) {
        return None;
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs != 0 {
        return Some(refs);
    }
    com::free_interface(cpu, this);
    task::start(cpu, task::URLMON, vec![FN_RELEASE, callback], 0)
}

pub fn release_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    match t.step {
        0 => method(cpu, t.var(1), RELEASE, &[], 1),
        _ => Next::Done(0),
    }
}

/// The method `index` of IBindStatusCallback, passed on to the callback.
pub fn forward(cpu: &mut Cpu, index: u32, args: &[u32]) -> Option<u32> {
    let Some(callback) = held(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !reach(cpu, 0, args.len()) {
        return None;
    }
    let mut vars = vec![FN_FORWARD, callback, index];
    vars.extend_from_slice(&args[1..]);
    task::start(cpu, task::URLMON, vars, 0)
}

pub fn forward_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        0 => method(cpu, t.var(1), t.var(2), &t.vars[3..], 1),
        _ => Next::Done(value),
    }
}

// The registration's scratch space: what QueryInterface and GetObjectParam
// give, the IID it asks for and the parameter's name.
const OUT: u32 = 0;
const IID: u32 = 4;
const NAME: u32 = 20;
const SCRATCH: u32 = NAME + KEY_SIZE;

/// Register `callback` in `context`. The one that was there goes to
/// `previous`, and a context that CreateAsyncBindCtx made to `made`.
fn start_register(
    cpu: &mut Cpu,
    context: u32,
    callback: u32,
    previous: u32,
    made: u32,
    formats: u32,
) -> Option<u32> {
    if !reach(cpu, SCRATCH, 5) {
        return None;
    }
    let vars = vec![
        FN_REGISTER,
        context,
        callback,
        previous,
        made,
        0,
        0,
        formats,
    ];
    task::start(cpu, task::URLMON, vars, SCRATCH)
}

/// RegisterBindStatusCallback(context, callback, previous, reserved): the
/// callback in place of the one that was there, which `previous` gets with
/// a reference, or null.
pub fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[context, callback, previous, _] = args else {
        unreachable!()
    };
    if context == 0 || callback == 0 {
        return Some(E_INVALIDARG);
    }
    if previous != 0 && !cpu.bus.guest_probe(previous, 4, true) {
        return None;
    }
    start_register(cpu, context, callback, previous, 0, 0)
}

/// CreateAsyncBindCtx(reserved, callback, formats, out): a new context
/// with the callback and the formats registered. The formats change nothing
/// for a file.
pub fn create_async_bind_ctx(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[reserved, callback, formats, out] = args else {
        unreachable!()
    };
    if reserved != 0 || callback == 0 || out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    if !reach(cpu, SCRATCH, 5) {
        return None;
    }
    let Some(context) = bindctx::new_context(cpu, &ASYNC_OPTIONS) else {
        cpu.bus.guest_write_32(out, 0);
        return Some(E_OUTOFMEMORY);
    };
    start_register(cpu, context, callback, 0, out, formats)
}

/// RegisterBindStatusCallback's steps. Variables: 1 the context, 2 the
/// callback, 3 `previous`, 4 CreateAsyncBindCtx's `out`, 5 the new holder,
/// 6 the result, 7 CreateAsyncBindCtx's formats, 0 once they are registered.
pub fn register_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let (context, callback, previous) = (t.var(1), t.var(2), t.var(3));
    let found = cpu.bus.guest_read_32(s + OUT);
    match t.step {
        0 => {
            write_key(cpu, s + NAME);
            IID_ISERVICEPROVIDER.write(cpu, s + IID);
            method(cpu, callback, QUERY_INTERFACE, &[s + IID, s + OUT], 1)
        }
        // Windows keeps the IServiceProvider for its holder's.
        1 if value == S_OK && found != 0 => method(cpu, found, RELEASE, &[], 2),
        1 | 2 => {
            cpu.bus.guest_write_32(s + OUT, 0);
            method(cpu, context, GET_PARAM, &[s + NAME, s + OUT], 3)
        }
        3 => {
            let old = if value == S_OK { found } else { 0 };
            let old_callback = held(cpu, old).unwrap_or(0);
            if previous != 0 {
                cpu.bus.guest_write_32(previous, old_callback);
                if old_callback != 0 {
                    return method(cpu, old_callback, ADD_REF, &[], 4);
                }
            }
            t.step = 4;
            register_step(cpu, t, 0)
        }
        4 if found != 0 => {
            cpu.bus.guest_write_32(s + OUT, 0);
            method(cpu, found, RELEASE, &[], 4)
        }
        4 => match com::new_interface(cpu, dll_index(), vtable("IUrlHolder"), 0, 8) {
            Some(holder) => {
                cpu.bus.guest_write_32(holder + REFS, 1);
                cpu.bus.guest_write_32(holder + CALLBACK, callback);
                t.set(5, holder);
                method(cpu, callback, ADD_REF, &[], 5)
            }
            None => {
                t.set(6, E_OUTOFMEMORY);
                t.step = 7;
                register_step(cpu, t, 0)
            }
        },
        5 => method(cpu, context, REGISTER_PARAM, &[s + NAME, t.var(5)], 6),
        // The context has the holder now.
        6 => {
            t.set(6, value);
            method(cpu, t.var(5), RELEASE, &[], 7)
        }
        7 if t.var(7) != 0 && !failed(t.var(6)) => {
            let formats = t.var(7);
            t.set(7, 0);
            let key: Vec<u16> = FORMATS_KEY.encode_utf16().collect();
            write_string(cpu, s + NAME, &key);
            method(cpu, context, REGISTER_PARAM, &[s + NAME, formats], 9)
        }
        9 => {
            t.set(6, value);
            t.step = 7;
            register_step(cpu, t, 0)
        }
        7 => {
            let made = t.var(4);
            let lost = failed(t.var(6));
            if made != 0 {
                cpu.bus.guest_write_32(made, if lost { 0 } else { context });
                if lost {
                    return method(cpu, context, RELEASE, &[], 8);
                }
            }
            Next::Done(t.var(6))
        }
        _ => Next::Done(t.var(6)),
    }
}

/// RevokeBindStatusCallback(context, callback): S_OK, also for a callback
/// that isn't the one registered, which then stays.
pub fn revoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[context, callback] = args else {
        unreachable!()
    };
    if context == 0 || callback == 0 {
        return Some(E_INVALIDARG);
    }
    if !reach(cpu, SCRATCH, 3) {
        return None;
    }
    let vars = vec![FN_REVOKE, context, callback, 0];
    task::start(cpu, task::URLMON, vars, SCRATCH)
}

/// Its steps. Variables: 1 the context, 2 the callback, 3 the holder that
/// is registered.
pub fn revoke_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    match t.step {
        0 => {
            write_key(cpu, s + NAME);
            method(cpu, t.var(1), GET_PARAM, &[s + NAME, s + OUT], 1)
        }
        1 => {
            let holder = cpu.bus.guest_read_32(s + OUT);
            if value != S_OK || holder == 0 {
                return Next::Done(S_OK);
            }
            t.set(3, holder);
            match held(cpu, holder) == Some(t.var(2)) {
                true => method(cpu, t.var(1), REVOKE_PARAM, &[s + NAME], 2),
                false => method(cpu, holder, RELEASE, &[], 3),
            }
        }
        2 => method(cpu, t.var(3), RELEASE, &[], 3),
        _ => Next::Done(S_OK),
    }
}

/// Whether `this` has a method at `index` to call.
pub fn is_object(cpu: &mut Cpu, this: u32, index: u32) -> bool {
    stream::method(cpu, this, index).is_some_and(|m| m != 0)
}
