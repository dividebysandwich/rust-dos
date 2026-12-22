//! The helpers that call an object's IRunnableObject: OleRun, which puts
//! an OLE object in the running state, OleLockRunning, OleIsRunning and
//! OleSetContainedObject. A container of ActiveX controls calls the last
//! two, and Windows Media Player 6.4's control locks itself running as it
//! is activated.
//!
//! The results and the calls that the object gets are as Windows 98 SE
//! gives them: `tests/win32/data/win98-ole-run` for OleRun and
//! `fixtures/probe-bind-context` for the others.

use super::{calls, method};
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, Guid, S_OK};
use crate::win32::task::{Next, Task};

const IID_IRUNNABLEOBJECT: Guid = Guid::new(0x126, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

const QUERY_INTERFACE: u32 = 0;
const RELEASE: u32 = 2;
const RUN: u32 = 4;
const IS_RUNNING: u32 = 5;
const LOCK_RUNNING: u32 = 6;
const SET_CONTAINED_OBJECT: u32 = 7;
const IFACE: u32 = 16;
const UNKNOWN: usize = 1;
const RUNNABLE: usize = 2;
const RESULT: usize = 3;
/// The method to call, the result without the interface, and the
/// method's arguments after `this`.
const METHOD: usize = 4;
const WITHOUT: usize = 5;
const ARGUMENTS: usize = 6;

/// Query the object for IRunnableObject, run it without an IBindCtx,
/// and release the queried interface.
pub(super) fn ole_run(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    call(cpu, args[0], RUN, S_OK, &[0])
}

/// OleLockRunning(unknown, lock, last unlock closes): the object's
/// LockRunning, with the arguments as they are.
pub(super) fn ole_lock_running(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(E_INVALIDARG);
    }
    call(cpu, args[0], LOCK_RUNNING, S_OK, &args[1..3])
}

/// OleIsRunning(object): what the object's IsRunning says, FALSE for no
/// object, and TRUE for an object without IRunnableObject, which always
/// runs.
pub(super) fn ole_is_running(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    call(cpu, args[0], IS_RUNNING, 1, &[])
}

/// OleSetContainedObject(unknown, contained): the object's
/// SetContainedObject.
pub(super) fn ole_set_contained_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(E_INVALIDARG);
    }
    call(cpu, args[0], SET_CONTAINED_OBJECT, S_OK, &args[1..2])
}

/// Query `unknown` for IRunnableObject, call its method `index` with
/// `args`, and release it. The method's value is the result, or
/// `without` for an object that hasn't the interface.
fn call(cpu: &mut Cpu, unknown: u32, index: u32, without: u32, args: &[u32]) -> Option<u32> {
    let mut vars = vec![calls::RUN_OBJECT, unknown, 0, 0, index, without];
    vars.extend_from_slice(args);
    calls::start(cpu, vars, IFACE + 4)
}

pub(super) fn step(cpu: &mut Cpu, task: &mut Task, hr: u32) -> Next {
    match task.step {
        0 => {
            let unknown = task.var(UNKNOWN);
            let Some(query) = method(cpu, unknown, QUERY_INTERFACE).filter(|&ptr| ptr != 0) else {
                return Next::Done(E_INVALIDARG);
            };
            let scratch = task.scratch;
            IID_IRUNNABLEOBJECT.write(cpu, scratch);
            cpu.bus.guest_write_32(scratch + IFACE, 0);
            Next::call(query, &[unknown, scratch, scratch + IFACE], 1)
        }
        // Windows 98 treats a failure to obtain IRunnableObject as
        // a no-op, even when QueryInterface fails with E_FAIL.
        1 if hr & 0x8000_0000 != 0 => Next::Done(task.var(WITHOUT)),
        1 => {
            let runnable = cpu.bus.guest_read_32(task.scratch + IFACE);
            task.set(RUNNABLE, runnable);
            let mut args = vec![runnable];
            // A task from a state saved before there was a method to
            // choose is OleRun's.
            args.extend_from_slice(task.vars.get(ARGUMENTS..).unwrap_or(&[0]));
            let index = task.vars.get(METHOD).copied().unwrap_or(RUN);
            match method(cpu, runnable, index).filter(|&ptr| ptr != 0) {
                Some(run) => Next::call(run, &args, 2),
                None => release_after_run(cpu, task, E_INVALIDARG),
            }
        }
        2 => release_after_run(cpu, task, hr),
        _ => Next::Done(task.var(RESULT)),
    }
}

fn release_after_run(cpu: &mut Cpu, task: &mut Task, hr: u32) -> Next {
    let runnable = task.var(RUNNABLE);
    // Run can change the object's vtable. Look up Release at the call.
    let Some(release) = method(cpu, runnable, RELEASE).filter(|&ptr| ptr != 0) else {
        return Next::Done(E_INVALIDARG);
    };
    task.set(RESULT, hr);
    Next::call(release, &[runnable], 3)
}
