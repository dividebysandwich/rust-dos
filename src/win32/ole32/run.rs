//! OleRun, the helper that puts an OLE object in the running state.

use super::{calls, method};
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, Guid, S_OK};
use crate::win32::task::{Next, Task};

const IID_IRUNNABLEOBJECT: Guid = Guid::new(0x126, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

const QUERY_INTERFACE: u32 = 0;
const RELEASE: u32 = 2;
const RUN: u32 = 4;
const IFACE: u32 = 16;
const UNKNOWN: usize = 1;
const RUNNABLE: usize = 2;
const RESULT: usize = 3;

/// Query the object for IRunnableObject, run it without an IBindCtx,
/// and release the queried interface.
pub(super) fn ole_run(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    calls::start(cpu, vec![calls::RUN_OBJECT, args[0]], IFACE + 4)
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
        1 if hr & 0x8000_0000 != 0 => Next::Done(S_OK),
        1 => {
            let runnable = cpu.bus.guest_read_32(task.scratch + IFACE);
            task.set(RUNNABLE, runnable);
            match method(cpu, runnable, RUN).filter(|&ptr| ptr != 0) {
                Some(run) => Next::call(run, &[runnable, 0], 2),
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
