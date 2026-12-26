//! OLE32's functions that call into the program: methods of other
//! objects the program gave them (a stream's CopyTo writes to the
//! target's Write; PropVariantClear releases the objects it holds,
//! PropVariantCopy adds a reference to them), the calls between
//! processes (rpc.rs, rpc/ndr.rs) and structured storage's helpers
//! (storage.rs, persist.rs). They are one task (task.rs), whose first
//! variable says which function it is.

use crate::cpu::Cpu;
use crate::win32::task::{self, Next, Task};

/// The functions, by the first variable.
pub const COPY_TO: u32 = 0;
pub const CALL_ALL: u32 = 1;
pub const CLASS: u32 = 2;
pub const MARSHAL: u32 = 3;
pub const UNMARSHAL: u32 = 4;
pub const PROXY: u32 = 5;
pub const STUB: u32 = 6;
pub const ACTIVATE: u32 = 7;
pub const STORAGE_COPY: u32 = 8;
pub const PERSIST: u32 = 9;
pub const NDR_LOAD: u32 = 10;
pub const NDR_SEND: u32 = 11;
pub const NDR_STUB: u32 = 12;
pub const NDR_INVOKE: u32 = 13;
pub const RELEASE: u32 = 14;
pub const RUN_OBJECT: u32 = 15;
pub const LOCK: u32 = 16;
pub const CALL_LIST: u32 = 17;
pub const ADVISE_SEND: u32 = 18;
pub const DATA_ADVISE: u32 = 19;
pub const USER_TYPE: u32 = 20;

/// Start the task with `vars` (the function first) and `scratch` bytes of
/// scratch space.
pub fn start(cpu: &mut Cpu, vars: Vec<u32>, scratch: u32) -> Option<u32> {
    task::start(cpu, task::OLE32, vars, scratch)
}

/// The task's step.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        COPY_TO => super::stream::copy_to_step(cpu, t, value),
        CALL_ALL => call_all_step(t),
        CLASS => super::compobj::class_step(cpu, t, value),
        MARSHAL => super::compobj::marshal_step(cpu, t, value),
        UNMARSHAL => super::compobj::unmarshal_step(cpu, t, value),
        PROXY => super::rpc::proxy_step(cpu, t, value),
        STUB => super::rpc::stub_step(cpu, t, value),
        ACTIVATE => super::rpc::activate_step(cpu, t, value),
        STORAGE_COPY => super::storage::copy_step(cpu, t, value),
        PERSIST => super::persist::step(cpu, t, value),
        NDR_LOAD => super::rpc::ndr::load_step(cpu, t, value),
        NDR_SEND => super::rpc::ndr::proxy_step(cpu, t, value),
        NDR_STUB => super::rpc::ndr::stub_step(cpu, t, value),
        NDR_INVOKE => super::rpc::ndr::call_step(cpu, t, value),
        RELEASE => super::rpc::release_step(cpu, t),
        RUN_OBJECT => super::run::step(cpu, t, value),
        LOCK => super::compobj::lock_step(cpu, t, value),
        CALL_LIST => call_list_step(t),
        ADVISE_SEND => super::advise::send_step(cpu, t),
        DATA_ADVISE => super::dataadvise::step(cpu, t, value),
        USER_TYPE => super::usertype::step(cpu, t, value),
        _ => Next::Done(crate::win32::com::E_INVALIDARG),
    }
}

/// Make the calls listed from variable 3 on, one after another, then
/// return variable 1. Each call is its count of arguments, the function
/// and the arguments (the first is `this` for a method); variable 2 is
/// where the next one starts.
fn call_list_step(t: &mut Task) -> Next {
    let i = t.var(2) as usize;
    let n = t.var(i) as usize;
    if i + 1 + n >= t.vars.len() || n == 0 {
        return Next::Done(t.var(1));
    }
    let target = t.var(i + 1);
    let args = t.vars[i + 2..i + 2 + n].to_vec();
    t.set(2, (i + 2 + n) as u32);
    Next::call(target, &args, t.step.wrapping_add(1).max(1))
}

/// Make each call of `calls` (the function, then its arguments, `this`
/// first for a method), then return `hr`.
pub fn call_list(cpu: &mut Cpu, hr: u32, calls: &[Vec<u32>]) -> Option<u32> {
    if calls.is_empty() {
        return Some(hr);
    }
    let mut vars = vec![CALL_LIST, hr, 3];
    for call in calls {
        vars.push(call.len() as u32 - 1);
        vars.extend_from_slice(call);
    }
    start(cpu, vars, 0)
}

/// Call the methods at variables 2 on, each with the interface after it,
/// one after another, then return variable 1.
fn call_all_step(t: &mut Task) -> Next {
    let i = 2 + t.step as usize * 2;
    if i + 1 >= t.vars.len() {
        return Next::Done(t.var(1));
    }
    let (method, this) = (t.var(i), t.var(i + 1));
    Next::call(method, &[this], t.step + 1)
}
