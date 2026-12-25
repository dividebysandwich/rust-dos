//! How WinMM tells the program about its devices (DriverCallback): a
//! message to a window or a thread, an event it sets, or a function of
//! the program's it calls, as the `CALLBACK_` flags of waveOutOpen,
//! midiOutOpen and the others say. timeSetEvent's timers call functions
//! too.
//!
//! A 16-bit program's function is called by its task (`Function16`).
//! Other functions are called on the process's multimedia thread, as on
//! Windows 95, where they ran at interrupt time outside the program's
//! threads: a thread of the process that WinMM makes the first time a
//! device or timer may call one (`ensure_thread`). Its code is a stub of
//! `mm_thread`, a loop: the calls queued for the process (`notify`) are
//! made one at a time, then due work is looked for (`super::poll`), and
//! then the thread waits for the next call queued or the time `poll`
//! asked to be woken at.
//!
//! `notify` may be called when time passes (`super::tick`), whichever
//! process runs then: it only posts, sets or queues.

use super::State;
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::object::{self, Kind};
use crate::win32::task::{self, Next, Task};
use crate::win32::thread::{self, Wait};

/// The kinds of callback, in an open function's flags.
pub const CALLBACK_TYPEMASK: u32 = 0x0007_0000;
pub const CALLBACK_NULL: u32 = 0x0000_0000;
pub const CALLBACK_WINDOW: u32 = 0x0001_0000;
pub const CALLBACK_THREAD: u32 = 0x0002_0000;
pub const CALLBACK_FUNCTION: u32 = 0x0003_0000;
pub const CALLBACK_EVENT: u32 = 0x0005_0000;

/// THREAD_PRIORITY_TIME_CRITICAL.
const TIME_CRITICAL: i32 = 15;

/// MMSYSERR_NOERROR, MMSYSERR_INVALFLAG and MMSYSERR_INVALPARAM.
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_INVALFLAG: u32 = 10;
const MMSYSERR_INVALPARAM: u32 = 11;

/// Where a device's or timer's notices go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Callback {
    #[default]
    None,
    Window {
        hwnd: u32,
    },
    /// A thread, by its id.
    Thread {
        tid: u32,
    },
    /// A function, in the process with this id.
    Function {
        pid: u32,
        address: u32,
    },
    /// An event, by its object, which the callback holds.
    Event {
        id: u32,
    },
    /// A 16-bit program's function, at its 16:16 address, which its task
    /// calls (`win16::queue_call16`): the task by its thread's id.
    Function16 {
        tid: u32,
        address: u32,
    },
}

impl Callback {
    /// The callback an open function's `callback` and `flags` name, for
    /// the running process: an event's handle is taken to its object,
    /// which the callback holds until `release`. Or the MMSYSERR to fail
    /// with.
    pub fn from_open(cpu: &mut Cpu, callback: u32, flags: u32) -> Result<Callback, u32> {
        Ok(match flags & CALLBACK_TYPEMASK {
            CALLBACK_NULL => Callback::None,
            CALLBACK_WINDOW => {
                if callback != 0 && cpu.bus.win32.user.window(callback).is_none() {
                    return Err(MMSYSERR_INVALPARAM);
                }
                Callback::Window { hwnd: callback }
            }
            CALLBACK_THREAD => Callback::Thread { tid: callback },
            CALLBACK_FUNCTION => {
                ensure_thread(cpu).ok_or(MMSYSERR_INVALPARAM)?;
                Callback::Function {
                    pid: crate::win32::user32::current_pid(cpu),
                    address: callback,
                }
            }
            CALLBACK_EVENT => {
                let id = object::resolve(cpu, callback)
                    .filter(|&id| {
                        matches!(
                            object::objects(cpu).get(id).map(|o| &o.kind),
                            Some(Kind::Event { .. })
                        )
                    })
                    .ok_or(MMSYSERR_INVALPARAM)?;
                object::objects(cpu).hold(id);
                Callback::Event { id }
            }
            _ => return Err(MMSYSERR_INVALFLAG),
        })
    }

    /// Give back what the callback holds: an event's object.
    pub fn release(&self, cpu: &mut Cpu) {
        if let Callback::Event { id } = *self {
            object::objects(cpu).release(id);
        }
    }
}

/// Tell `callback` about `msg` of the device or timer `handle`: a
/// window's message has the handle in wParam and `p1` in lParam, as
/// MM_WOM_DONE and the others do; a thread's message the same; a
/// function is called as `f(handle, msg, instance, p1, p2)`; an event is
/// set.
pub fn notify(
    cpu: &mut Cpu,
    callback: &Callback,
    handle: u32,
    msg: u32,
    instance: u32,
    p1: u32,
    p2: u32,
) {
    match *callback {
        Callback::None => {}
        Callback::Window { hwnd } => {
            if hwnd != 0 {
                crate::win32::user32::message::post_message(cpu, &[hwnd, msg, handle, p1]);
            }
        }
        Callback::Thread { tid } => {
            crate::win32::user32::message::post_thread_message(cpu, &[tid, msg, handle, p1]);
        }
        Callback::Function { pid, address } => {
            queue_call(cpu, pid, address, [handle, msg, instance, p1, p2]);
        }
        Callback::Event { id } => set_event(cpu, id),
        Callback::Function16 { tid, address } => {
            crate::win16::queue_call16(cpu, tid, address, [handle, msg, instance, p1, p2]);
        }
    }
}

/// Set the event `id`, by its object, as SetEvent does: the waits of the
/// threads it may end, end now (`thread::object_changed`). The system
/// sets events in a multimedia thread's turn (a timer's), in a call of
/// the program (a buffer's Stop) and when time passes; a thread waiting
/// for one goes on from the moment it is set, as on Windows.
pub fn set_event(cpu: &mut Cpu, id: u32) {
    if let Some(o) = object::objects(cpu).get_mut(id)
        && let Kind::Event { signaled, .. } = &mut o.kind
    {
        *signaled = true;
        let now = cpu.bus.clock.now_micros();
        thread::object_changed(&mut cpu.bus.win32, id, now);
    }
}

/// Pulse the event `id`, by its object: the threads waiting for it that
/// it can release go, and it is reset.
pub fn pulse_event(cpu: &mut Cpu, id: u32) {
    set_event(cpu, id);
    thread::wake(cpu);
    if let Some(o) = object::objects(cpu).get_mut(id)
        && let Kind::Event { signaled, .. } = &mut o.kind
    {
        *signaled = false;
    }
}

/// A process's multimedia thread: its id, and the auto-reset event that
/// wakes it, by its object.
#[derive(Clone, Debug, Default)]
pub struct MmThread {
    pub pid: u32,
    pub tid: u32,
    pub wake: u32,
    /// It is in a timer's function.
    pub in_timer: Since<IN_TIMER_SAVED, bool>,
}

/// The first version of the state's Windows part with `in_timer`.
const IN_TIMER_SAVED: u16 = 231;

/// A call of the program's function `address` with `args`, queued for
/// the multimedia thread of the process `pid`.
#[derive(Clone, Debug, Default)]
pub struct Queued {
    pub pid: u32,
    pub address: u32,
    pub args: Vec<u32>,
}

fn state(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.winmm
}

/// Queue the call of `address` with `args` for the multimedia thread of
/// the process `pid`, and wake the thread.
pub fn queue_call(cpu: &mut Cpu, pid: u32, address: u32, args: impl AsRef<[u32]>) {
    let Some(wake) = state(cpu)
        .threads
        .iter()
        .find(|t| t.pid == pid)
        .map(|t| t.wake)
    else {
        return;
    };
    state(cpu).queued.push(Queued {
        pid,
        address,
        args: args.as_ref().to_vec(),
    });
    set_event(cpu, wake);
}

/// A WinMM call queued calls that it waits for, a film's codec's: the
/// multimedia thread makes them now, if its priority is higher than the
/// caller's, and the call returns `result` when that thread waits. True
/// when it took the processor.
pub fn let_thread_run(cpu: &mut Cpu, result: u32) -> bool {
    let pid = crate::win32::user32::current_pid(cpu);
    let winmm = &cpu.bus.win32.winmm;
    let film = |d: &super::mci::Device| {
        let film = d.video.film.as_ref();
        d.pid == pid && film.is_some_and(|f| f.wanted.is_some())
    };
    let waits = winmm.queued.iter().any(|q| q.pid == pid) || winmm.mci.devices.iter().any(film);
    let Some((tid, true)) = pid_thread(cpu, pid) else {
        return false;
    };
    if !waits || cpu.bus.guest_faulted() {
        return false;
    }
    cpu.set_eax(result);
    thread::give_way_to(cpu, tid)
}

/// End a WinMM call that queued a call of the function `callback` for its
/// message, and doesn't wait for it: waveOutOpen, midiOutLongMsg and
/// others. The multimedia thread takes the processor at once if its
/// priority is higher than the caller's, and the call returns when that
/// thread waits or its turn ends. waveOutOpen and midiOutOpen (`opens`)
/// return to a caller of the thread's own priority only after the function
/// has (fixtures/probe-winmm-callbacks).
pub fn posted(cpu: &mut Cpu, callback: &Callback, opens: bool) -> Option<u32> {
    let thread = function_thread(cpu, callback);
    if opens && thread.is_some_and(|(_, higher)| !higher) {
        return finished(cpu, callback);
    }
    // A fault the call left goes to this thread, which has to go on.
    if let Some((tid, true)) = thread
        && !cpu.bus.guest_faulted()
    {
        cpu.set_eax(MMSYSERR_NOERROR);
        if thread::give_way_to(cpu, tid) {
            return None;
        }
    }
    Some(MMSYSERR_NOERROR)
}

/// End a WinMM call that gives the function `callback` its messages before
/// it returns: waveOutReset, waveOutClose, midiOutReset, midiOutClose and
/// midiStreamClose wait until the function has returned from all of them,
/// even when it waits itself (fixtures/probe-winmm-callbacks). Disney's
/// Math Quest with Aladdin counts its blocks in the function and writes
/// the next one right after waveOutReset, and DX-Ball frees its buffers
/// after midiStreamClose.
///
/// The thread waits for an event that the multimedia thread sets when it
/// comes to the entry queued here, after the calls before it. It doesn't
/// wait for a timer's function that waits itself, which has a thread of
/// its own on Windows and might wait for this one (`call_waits`). When the
/// function calls waveOutReset, the calls are made inside that one.
pub fn finished(cpu: &mut Cpu, callback: &Callback) -> Option<u32> {
    let Callback::Function { pid, .. } = *callback else {
        return Some(MMSYSERR_NOERROR);
    };
    // A fault the call left goes to this thread, which has to go on.
    if cpu.bus.guest_faulted() || !busy(cpu, pid) {
        return Some(MMSYSERR_NOERROR);
    }
    let Some((tid, _)) = function_thread(cpu, callback) else {
        // Called from the function itself: the calls are made here.
        return task::start(cpu, task::MM_CALLBACK, vec![FINISHED, pid], 0);
    };
    let caller = crate::win32::user32::current_tid(cpu);
    let done = object::objects(cpu).add(
        Kind::Event {
            manual: true,
            signaled: false,
        },
        None,
    );
    queue_call(cpu, pid, FINISHED, [done, caller, 0, 0, 0]);
    let wait = Wait {
        objects: vec![done],
        ..Wait::default()
    };
    // Ends with WAIT_OBJECT_0, which is MMSYSERR_NOERROR.
    thread::block(cpu, wait);
    // The thread that `block` chose would use up its turn first.
    thread::give_way_to(cpu, tid);
    None
}

/// The address of a queued entry that isn't a call: the event in its first
/// argument is set and released, and the thread in the second, which
/// waited for it, runs next.
const FINISHED: u32 = 0;

/// The multimedia thread that calls the function `callback`, and whether
/// its priority is higher than the running thread's. None for another kind
/// of callback, and when the running thread is that thread.
fn function_thread(cpu: &mut Cpu, callback: &Callback) -> Option<(u32, bool)> {
    let Callback::Function { pid, .. } = *callback else {
        return None;
    };
    pid_thread(cpu, pid)
}

/// The multimedia thread of the process `pid`, as `function_thread`.
fn pid_thread(cpu: &mut Cpu, pid: u32) -> Option<(u32, bool)> {
    let tid = state(cpu).threads.iter().find(|t| t.pid == pid)?.tid;
    let win32 = &cpu.bus.win32;
    let (p, t) = thread::find(win32, tid)?;
    let (q, u) = thread::caller(win32)?;
    let running = &win32.processes[q].threads[u];
    if win32.processes[p].threads[t].exit_code.is_some() {
        return None;
    }
    let higher = win32.processes[p].threads[t].priority > running.priority;
    (running.id != tid).then_some((tid, higher))
}

/// Whether the multimedia thread of the process `pid` has calls to make
/// that a caller can wait for: any queued, or one it is in, except a
/// timer's that waits.
fn busy(cpu: &mut Cpu, pid: u32) -> bool {
    let winmm = &cpu.bus.win32.winmm;
    let Some(own) = winmm.threads.iter().find(|t| t.pid == pid) else {
        return false;
    };
    let Some((p, t)) = thread::find(&cpu.bus.win32, own.tid) else {
        return false;
    };
    let thread = &cpu.bus.win32.processes[p].threads[t];
    // Here ExitProcess ends the other threads before the DLLs' entry points
    // run, which may close a device.
    if thread.exit_code.is_some() {
        return false;
    }
    match &thread.wait {
        // Its own wait for work, which nothing has ended.
        Some(wait) if wait.objects == [own.wake] => false,
        Some(_) => !*own.in_timer,
        None => true,
    }
}

/// Whether `q` is a timer's call: a device's have a message.
fn is_timer(q: &Queued) -> bool {
    q.address != FINISHED && q.args.get(1) == Some(&0)
}

/// End the waits for the calls of the process `pid` (`finished`).
fn release_waits(cpu: &mut Cpu, pid: u32) {
    let winmm = state(cpu);
    let mut events = Vec::new();
    winmm.queued.retain(|q| {
        let ends = q.pid == pid && q.address == FINISHED;
        if ends {
            events.push(q.args[0]);
        }
        !ends
    });
    for id in events {
        set_event(cpu, id);
        object::objects(cpu).release(id);
    }
}

/// The thread `tid` ended. If it made the process's calls, nobody waits
/// for them any more.
pub fn thread_ended(cpu: &mut Cpu, tid: u32) {
    let threads = &cpu.bus.win32.winmm.threads;
    if let Some(pid) = threads.iter().find(|t| t.tid == tid).map(|t| t.pid) {
        release_waits(cpu, pid);
    }
}

/// The running thread begins to wait (`thread::block`). When a timer's
/// function does on the multimedia thread, the callers that wait for the
/// calls behind it go on: on Windows that function would run on another
/// thread, and here it might wait for one of them.
pub fn call_waits(cpu: &mut Cpu) {
    if !cpu.bus.win32.winmm.threads.iter().any(|t| *t.in_timer) {
        return;
    }
    let win32 = &cpu.bus.win32;
    let running = thread::caller(win32).map(|(p, t)| win32.processes[p].threads[t].id);
    let own = win32.winmm.threads.iter().find(|t| Some(t.tid) == running);
    if let Some(pid) = own.filter(|t| *t.in_timer).map(|t| t.pid) {
        release_waits(cpu, pid);
    }
}

/// Wake the multimedia thread of the process `pid`, if it has one, so it
/// looks for due work (`super::poll`).
pub fn wake_thread(cpu: &mut Cpu, pid: u32) {
    if let Some(wake) = state(cpu)
        .threads
        .iter()
        .find(|t| t.pid == pid)
        .map(|t| t.wake)
    {
        set_event(cpu, wake);
    }
}

/// Make the running process's multimedia thread if it has none. None if
/// it can't be made.
pub fn ensure_thread(cpu: &mut Cpu) -> Option<()> {
    let pid = crate::win32::user32::current_pid(cpu);
    if state(cpu).threads.iter().any(|t| t.pid == pid) {
        return Some(());
    }
    let wake = object::objects(cpu).add(
        Kind::Event {
            manual: false,
            signaled: false,
        },
        None,
    );
    // The thread's code is in WINMM's image, which a program that only
    // uses DirectMusic hasn't mapped.
    crate::win32::loader::map_builtin_named(cpu, "WINMM.DLL")?;
    let start = super::mm_thread_address();
    let Some(tid) = crate::win32::kernel32::create_system_thread(cpu, start) else {
        object::objects(cpu).release(wake);
        return None;
    };
    // It runs at THREAD_PRIORITY_TIME_CRITICAL, as Windows 95's timer
    // callbacks did at interrupt time, ahead of the program's threads.
    if let Some((p, t)) = thread::find(&cpu.bus.win32, tid) {
        cpu.bus.win32.processes[p].threads[t].priority = TIME_CRITICAL;
    }
    state(cpu).threads.push(MmThread {
        pid,
        tid,
        wake,
        ..MmThread::default()
    });
    Some(())
}

/// A process ended: its multimedia thread and calls go.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    release_waits(cpu, pid);
    let winmm = state(cpu);
    winmm.queued.retain(|q| q.pid != pid);
    let gone: Vec<u32> = winmm
        .threads
        .iter()
        .filter(|t| t.pid == pid)
        .map(|t| t.wake)
        .collect();
    winmm.threads.retain(|t| t.pid != pid);
    for wake in gone {
        object::objects(cpu).release(wake);
    }
}

/// The multimedia thread's loop (a stub that jumps back to its trap):
/// the next call queued for the process, else the due work `poll` finds,
/// else a wait until there is some.
pub fn mm_thread(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let pid = crate::win32::user32::current_pid(cpu);
    let Some(wake) = state(cpu)
        .threads
        .iter()
        .find(|t| t.pid == pid)
        .map(|t| t.wake)
    else {
        // Not a multimedia thread: a program that called the stub.
        thread::exit_current(cpu, 0);
        return None;
    };
    // The device's calls that a thread waits for (`finished`) go before the
    // timers': these have a thread of their own on Windows.
    let winmm = state(cpu);
    let own = |q: &Queued| q.pid == pid;
    let waited = winmm.queued.iter().any(|q| own(q) && q.address == FINISHED);
    let next = (winmm.queued.iter()).position(|q| own(q) && !(waited && is_timer(q)));
    let q = next.map(|i| winmm.queued.remove(i));
    if let Some(t) = winmm.threads.iter_mut().find(|t| t.pid == pid) {
        *t.in_timer = q.as_ref().is_some_and(is_timer);
    }
    if let Some(q) = q {
        if q.address == FINISHED {
            set_event(cpu, q.args[0]);
            object::objects(cpu).release(q.args[0]);
            thread::runs_next(&mut cpu.bus.win32, q.args[1]);
            return Some(0);
        }
        let mut vars = vec![q.address];
        vars.extend_from_slice(&q.args);
        return task::start(cpu, task::MM_CALLBACK, vars, 0);
    }
    let now = cpu.bus.clock.now_micros();
    let deadline = super::poll(cpu, pid, now);
    if state(cpu).queued.iter().any(|q| q.pid == pid) {
        // Calls the work queued: around the loop again.
        return Some(0);
    }
    let wait = Wait {
        objects: vec![wake],
        deadline,
        ..Wait::default()
    };
    if thread::wait_now(cpu, &wait).is_some() {
        // Woken meanwhile: around the loop again.
        return Some(0);
    }
    thread::block(cpu, wait);
    None
}

/// The task of a call the multimedia thread makes: its variables are the
/// function and its arguments. With `FINISHED` and a process, it makes the
/// device's calls queued for that one (`finished`).
pub fn step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    if t.var(0) == FINISHED {
        let pid = t.var(1);
        let queued = &mut state(cpu).queued;
        let next = queued
            .iter()
            .position(|q| q.pid == pid && q.address != FINISHED && !is_timer(q));
        return match next.map(|i| queued.remove(i)) {
            Some(q) => Next::call(q.address, &q.args, 0),
            None => Next::Done(MMSYSERR_NOERROR),
        };
    }
    match t.step {
        0 => Next::call(t.var(0), &t.vars[1..], 1),
        _ => Next::Done(0),
    }
}

crate::state_fields!(MmThread {
    pid,
    tid,
    wake,
    in_timer
});
crate::state_fields!(Queued { pid, address, args });
crate::win32::state_variants!(Callback {
    None {},
    Window { hwnd },
    Thread { tid },
    Function { pid, address },
    Event { id },
    Function16 { tid, address },
});
