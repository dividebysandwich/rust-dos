//! The end of the session: ExitWindowsEx. Logging off, a shutdown and a
//! restart all end the built-in Windows' session, as nothing starts after
//! it: every process ends and the DOS prompt comes back.
//!
//! The top-level windows are asked with WM_QUERYENDSESSION first, and any
//! of them can refuse. Then each gets WM_ENDSESSION, with what was decided,
//! which is where a program saves its work.
//!
//! The caller is left out: Windows 98 neither asks nor tells it. A Win32
//! caller's whole process is left out, its other threads' windows too
//! (`fixtures/probe-exitwindowsex-caller`): with the calling thread's
//! window refusing, ExitWindowsEx(EWX_REBOOT) on Windows 98 SE asks and
//! tells another process's window, gives neither message to a window of
//! the caller's second thread, and restarts Windows. Acme setups, Close
//! Combat's among them, refuse in their own window when the user didn't
//! end them, and restart Windows this way.
//!
//! A 16-bit task's ExitWindows and ExitWindowsExec leave the calling task
//! out, so a task whose window refuses WM_QUERYENDSESSION, as Microsoft
//! Test's frame does while its script runs, still ends the session (#1542
//! has the probe). The windows of the other tasks that share its process
//! come last, after the other processes have gone, so that a task that
//! ends itself on WM_ENDSESSION doesn't leave them running.
//!
//! Windows returns TRUE from ExitWindowsEx once the shutdown has started,
//! and the caller ends with the session. That can come at any time after
//! the call (after EWX_LOGOFF a probe's caller still ran 20 s later), and
//! the caller gets no WM_ENDSESSION to mark it, so a program can't count
//! on the code after the call. Here it comes at once, and a call that isn't
//! refused doesn't come back.
//!
//! A restart boots the built-in Windows once the session has ended: the
//! work a setup program left for the boot runs then (boot.rs).

use super::message::{WM_ENDSESSION, WM_QUERYENDSESSION, thread_alive};
use super::{TRUE, address_of, current_pid, current_tid, user};
use crate::cpu::Cpu;
use crate::win32::task::{self, Next, Task};

const EWX_SHUTDOWN: u32 = 1;
const EWX_REBOOT: u32 = 2;
const EWX_FORCE: u32 = 4;
const EWX_POWEROFF: u32 = 8;

/// lParam of both messages when the user logs off.
const ENDSESSION_LOGOFF: u32 = 0x8000_0000;

/// SendMessageTimeoutA's flags, none.
const SMTO_NORMAL: u32 = 0;

/// How long a window has to answer, in milliseconds: Windows's default
/// HungAppTimeout. A window that takes longer doesn't stop the session
/// from ending, as the user would end its program there.
const ANSWER_MS: u32 = 5000;

/// The steps of the task.
const QUERY: u16 = 0;
const ANSWER: u16 = 1;
const NOTIFY: u16 = 2;

/// The variables of the task: lParam of the messages, the next window's
/// place, wParam of WM_ENDSESSION, the place of the first window of the
/// caller's process, the calling thread, whether it is a restart, then
/// the windows.
const LPARAM: usize = 0;
const NEXT: usize = 1;
const ENDING: usize = 2;
const OWN: usize = 3;
const CALLER: usize = 4;
const RESTART: usize = 5;
const WINDOWS: usize = 6;

/// ExitWindowsEx(flags, reserved). With EWX_FORCE no window is asked or
/// told. The calling process's windows never are. FALSE when a window
/// refused.
pub fn exit_windows_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    end_session(cpu, args[0], true)
}

/// ExitWindows16(flags): a 16-bit task's ExitWindows and ExitWindowsExec,
/// with ExitWindowsEx's flags. The calling task's windows are left out.
pub fn exit_windows16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    end_session(cpu, args[0], false)
}

/// ExitWindowsEx's task, without the calling process's windows when
/// `whole_process`, else without the calling thread's.
fn end_session(cpu: &mut Cpu, flags: u32, whole_process: bool) -> Option<u32> {
    let logoff = flags & (EWX_SHUTDOWN | EWX_REBOOT | EWX_POWEROFF) == 0;
    let lparam = if logoff { ENDSESSION_LOGOFF } else { 0 };
    let (pid, tid) = (current_pid(cpu), current_tid(cpu));
    let state = user(cpu);
    let (own, others): (Vec<u32>, Vec<u32>) = if flags & EWX_FORCE != 0 {
        Default::default()
    } else {
        state
            .top_levels()
            .into_iter()
            .filter(|&h| {
                state
                    .window(h)
                    .is_none_or(|w| if whole_process { w.pid != pid } else { w.tid != tid })
            })
            .partition(|&h| state.window(h).is_some_and(|w| w.pid == pid))
    };
    let restart = u32::from(flags & EWX_REBOOT != 0);
    let mut vars = vec![lparam, 0, TRUE, others.len() as u32, tid, restart];
    vars.extend(others);
    vars.extend(own);
    // The answer comes back in the scratch space.
    task::start(cpu, task::END_SESSION, vars, 4)
}

/// The call that sends `msg` to `hwnd`, going on at `step`. Its value is 0
/// when no answer came.
fn send(cpu: &Cpu, t: &Task, hwnd: u32, msg: u32, wparam: u32, step: u16) -> Next {
    let args = [
        hwnd,
        msg,
        wparam,
        t.var(LPARAM),
        SMTO_NORMAL,
        ANSWER_MS,
        t.scratch,
    ];
    Next::call(address_of(cpu, "SendMessageTimeoutA"), &args, step)
}

/// The steps of ExitWindowsEx's task.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    loop {
        let at = t.var(NEXT) as usize;
        match t.step {
            QUERY => {
                let Some(&hwnd) = t.vars.get(WINDOWS + at) else {
                    // No window refused: the session ends. A program
                    // that ends itself on WM_ENDSESSION may end it before
                    // this task does.
                    if t.var(RESTART) != 0 {
                        crate::win32::boot::restart(cpu);
                    }
                    crate::win32::boot::session_decided(cpu, true);
                    t.set(NEXT, 0);
                    t.step = NOTIFY;
                    continue;
                };
                t.set(NEXT, at as u32 + 1);
                if user(cpu).is_window(hwnd) {
                    return send(cpu, t, hwnd, WM_QUERYENDSESSION, 0, ANSWER);
                }
            }
            ANSWER => {
                let hwnd = t.vars[WINDOWS + at - 1];
                // A window that went while it was asked answered nothing.
                let refused = value != 0
                    && cpu.bus.guest_read_32(t.scratch) == 0
                    && user(cpu).is_window(hwnd);
                t.step = QUERY;
                if refused {
                    crate::win32::boot::session_decided(cpu, false);
                    // The windows asked before it learn that the session
                    // goes on.
                    t.set(ENDING, 0);
                    t.vars.truncate(WINDOWS + at - 1);
                    t.set(NEXT, 0);
                    t.step = NOTIFY;
                }
            }
            _ => {
                let ending = t.var(ENDING) != 0;
                if ending && at == t.var(OWN) as usize {
                    crate::win32::end_others(cpu);
                    // A 16-bit client task goes with the process it served.
                    if !thread_alive(&cpu.bus.win32, t.var(CALLER)) {
                        crate::win32::exit(cpu, 0);
                        return Next::Stop;
                    }
                }
                let Some(&hwnd) = t.vars.get(WINDOWS + at) else {
                    if ending {
                        crate::win32::exit(cpu, 0);
                        return Next::Stop;
                    }
                    return Next::Done(0);
                };
                t.set(NEXT, at as u32 + 1);
                if user(cpu).is_window(hwnd) {
                    return send(cpu, t, hwnd, WM_ENDSESSION, t.var(ENDING), NOTIFY);
                }
            }
        }
    }
}
