//! The multimedia timers: timeGetTime and the others that read the
//! clock, and timeSetEvent's timers, which call a function of the
//! program's or set an event once or every so many milliseconds.
//!
//! A timer's times are by the emulated clock, in microseconds. The first
//! comes at a fixed place in a millisecond (`first_due`). A periodic
//! timer's next time is its last one and a period, whenever the call was
//! made, so it keeps its period without drift; one that fell behind
//! catches up a call at a time. Timers of a process are looked at on its
//! multimedia thread (`poll`), which makes the calls one after another as
//! Windows 95's timer thread did: a callback slower than the period delays
//! the next one, and doesn't run twice at once.
//!
//! A Windows 3.1 program's timers (MMSYSTEM's timeSetEvent) are the same
//! timers, whose function its task calls (`Action::Call16`). Their ids
//! are 16-bit, as Windows 9x's, which MMSYSTEM keeps for WINMM too.

use super::callback::{self, Callback};
use super::{MMSYSERR_INVALPARAM, MMSYSERR_NOERROR};
use crate::cpu::Cpu;
use crate::win32::object::{self, Kind};

pub const TIMERR_NOERROR: u32 = 0;
pub const TIMERR_NOCANDO: u32 = 97;

/// timeSetEvent's flags.
const TIME_PERIODIC: u32 = 0x0001;
const TIME_CALLBACK_EVENT_SET: u32 = 0x0010;
const TIME_CALLBACK_EVENT_PULSE: u32 = 0x0020;

/// The shortest and longest period, in milliseconds, as Windows 95 has
/// them in timeGetDevCaps.
const PERIOD_MIN: u32 = 1;
const PERIOD_MAX: u32 = 1_000_000;
/// The longest delay timeSetEvent takes.
const DELAY_MAX: u32 = 65_535;

/// MMTIME's wType for milliseconds.
const TIME_MS: u32 = 0x0001;

/// What a timer does when its time comes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Action {
    /// Calls the program's function `address` as
    /// `f(id, 0, user, 0, 0)`.
    #[default]
    None,
    Call {
        address: u32,
        user: u32,
    },
    /// Sets the event (by its object, which the timer holds), or pulses
    /// it.
    Set {
        event: u32,
    },
    Pulse {
        event: u32,
    },
    /// Calls a 16-bit program's function at the 16:16 `address`, which
    /// the task whose thread is `tid` calls (`win16::queue_call16`).
    Call16 {
        tid: u32,
        address: u32,
        user: u32,
    },
}

/// A timer timeSetEvent made.
#[derive(Clone, Debug, Default)]
pub struct Timer {
    pub id: u32,
    /// The process it is in.
    pub pid: u32,
    /// Its period (or delay), in microseconds.
    pub period: u64,
    /// When it is next due, by the clock's microseconds.
    pub next: u64,
    pub periodic: bool,
    pub action: Action,
}

/// The timers, and what timeBeginPeriod asked for.
#[derive(Clone, Debug, Default)]
pub struct Timers {
    pub timers: Vec<Timer>,
    /// The id the last timer was given.
    pub last_id: u32,
    /// The periods timeBeginPeriod asked for and timeEndPeriod hasn't
    /// ended, which change nothing: the timers keep their times anyway.
    pub periods: Vec<u32>,
}

fn timers(cpu: &mut Cpu) -> &mut Timers {
    &mut cpu.bus.win32.winmm.timers
}

/// timeGetTime: the milliseconds since Windows started, by the emulated
/// clock. It reads the clock as GetTickCount does, so an idle proof
/// follows it (`idle::tick_count`). A Win16 task with the shim
/// `Win31Ticks` gets Windows 3.1's (`idle::win31_mm_tick_count`).
pub fn time_get_time(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if win31_ticks(cpu) {
        return Some(crate::idle::win31_mm_tick_count(cpu));
    }
    Some(crate::idle::tick_count(cpu))
}

/// Whether the running task is a Win16 one with the shim `Win31Ticks`.
fn win31_ticks(cpu: &Cpu) -> bool {
    crate::win16::has_task_shim(cpu, crate::win32::shims::Shim::Win31Ticks)
}

/// The milliseconds since Windows started, as GetTickCount counts them
/// (`idle::windows_millis`).
pub fn now_ms(cpu: &Cpu) -> u32 {
    crate::idle::windows_millis(crate::idle::uptime_ms(cpu), cpu.bus.clock.now_micros())
}

/// timeGetSystemTime(mmtime, size): the same as timeGetTime in an
/// MMTIME, as milliseconds. Microsoft's timeGetSystemTime reference says
/// it "works very much like the timeGetTime function" and returns "the
/// time elapsed since Windows was started" in the MMTIME's `ms`. A task
/// with the shim `Win31Ticks` gets its timeGetTime's count, though no
/// probe shows whether Windows 3.1's follows timeGetTime or GetTickCount
/// (#4042).
pub fn time_get_system_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, size] = args else { unreachable!() };
    if size >= 12 && at != 0 {
        if !cpu.bus.guest_probe(at, 8, true) {
            return None;
        }
        let ms = if win31_ticks(cpu) {
            crate::idle::win31_mm_millis(cpu.bus.clock.now_micros())
        } else {
            now_ms(cpu)
        };
        cpu.bus.guest_write_32(at, TIME_MS);
        cpu.bus.guest_write_32(at + 4, ms);
    }
    Some(MMSYSERR_NOERROR)
}

/// timeGetDevCaps(caps, size): the shortest and longest period. Windows
/// 95 can't do it with a TIMECAPS that is too small or missing.
pub fn time_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, size] = args else { unreachable!() };
    if at == 0 || size < 8 {
        return Some(TIMERR_NOCANDO);
    }
    if !cpu.bus.guest_probe(at, 8, true) {
        return None;
    }
    cpu.bus.guest_write_32(at, PERIOD_MIN);
    cpu.bus.guest_write_32(at + 4, PERIOD_MAX);
    Some(TIMERR_NOERROR)
}

/// The periods timeBeginPeriod asked for and timeEndPeriod hasn't ended.
pub(crate) fn periods(cpu: &Cpu) -> &[u32] {
    &cpu.bus.win32.winmm.timers.periods
}

/// timeBeginPeriod and timeEndPeriod read nothing but their argument,
/// and change nothing but the periods, which an idle proof follows
/// (`idle::changes_periods`): Wages of War begins a period and ends it
/// in every pass of the loop it waits in while a movie plays (#2615).
fn period_call(cpu: &mut Cpu) {
    crate::idle::changes_periods(cpu);
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
}

/// timeBeginPeriod(period).
pub fn time_begin_period(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let period = args[0];
    period_call(cpu);
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&period) {
        return Some(TIMERR_NOCANDO);
    }
    timers(cpu).periods.push(period);
    Some(TIMERR_NOERROR)
}

/// timeEndPeriod(period): ends a timeBeginPeriod of the same period.
pub fn time_end_period(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let period = args[0];
    period_call(cpu);
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&period) {
        return Some(TIMERR_NOCANDO);
    }
    let periods = &mut timers(cpu).periods;
    match periods.iter().position(|&p| p == period) {
        Some(i) => {
            periods.remove(i);
            Some(TIMERR_NOERROR)
        }
        None => Some(TIMERR_NOCANDO),
    }
}

/// timeSetEvent(delay, resolution, proc, user, flags): a timer due in
/// `delay` milliseconds, and every `delay` after that if it is
/// periodic: its id, or 0.
pub fn time_set_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[delay, _resolution, proc, user, flags] = args else {
        unreachable!()
    };
    if !(1..=DELAY_MAX).contains(&delay) {
        return Some(0);
    }
    let action = if flags & (TIME_CALLBACK_EVENT_SET | TIME_CALLBACK_EVENT_PULSE) != 0 {
        let Some(event) = object::resolve(cpu, proc).filter(|&id| {
            matches!(
                object::objects(cpu).get(id).map(|o| &o.kind),
                Some(Kind::Event { .. })
            )
        }) else {
            return Some(0);
        };
        object::objects(cpu).hold(event);
        if flags & TIME_CALLBACK_EVENT_SET != 0 {
            Action::Set { event }
        } else {
            Action::Pulse { event }
        }
    } else {
        Action::Call {
            address: proc,
            user,
        }
    };
    Some(add(cpu, delay, flags & TIME_PERIODIC != 0, action))
}

/// MMSYSTEM's timeSetEvent(delay, resolution, proc, user, flags) for a
/// Windows 3.1 program, whose task's thread is `tid`: a timer whose
/// 16-bit function at the 16:16 `proc` the task calls. Windows 3.1's
/// flags are only TIME_PERIODIC.
pub fn time_set_event16(cpu: &mut Cpu, args: &[u32], tid: u32) -> Option<u32> {
    let &[delay, _resolution, address, user, flags] = args else {
        unreachable!()
    };
    if !(1..=DELAY_MAX).contains(&delay) || address == 0 {
        return Some(0);
    }
    let action = Action::Call16 { tid, address, user };
    Some(add(cpu, delay, flags & TIME_PERIODIC != 0, action))
}

/// The highest id a timer has: ids are 1 to FFFFh.
const ID_MAX: u32 = 0xFFFF;

/// How long before timeGetTime's next step Windows 98 SE makes a timer's
/// call, in microseconds: 120 to 130 on the probe's machine.
const BEFORE_STEP: u64 = 130;

/// When a timer of `delay` milliseconds set at `now` (microseconds of the
/// machine's clock) is first due. In its call timeGetTime has moved on by
/// `delay`, wherever in its own millisecond the timer was set. After
/// timeBeginPeriod(1) (fixtures/probe-timer-phase) the call comes
///
/// - on Windows 98 SE at the end of that millisecond, just before
///   timeGetTime's next step;
/// - on Windows for Workgroups 3.11 (`win31`, a task with the shim
///   `Win31Ticks`) as that millisecond starts, so up to 1 ms before the
///   delay is over.
///
/// Without timeBeginPeriod(1), and with a coarse resolution on 3.11, the
/// calls come later there. Here every timer goes by single milliseconds.
///
/// rust-dos counts 3.1's ticks from a whole millisecond
/// (`idle::win31_tick_start`), so such a task's window timers and these
/// are due at once now and then. Bad Mojo needs that: its films end when
/// QuickTime's work, which such a timer starts, finds a WM_TIMER waiting.
fn first_due(now: u64, delay: u32, win31: bool) -> u64 {
    let start = (now / 1000 + u64::from(delay)) * 1000;
    if win31 {
        start
    } else {
        start + 1000 - BEFORE_STEP
    }
}

/// A timer of the running process due in `delay` milliseconds that does
/// `action`: its id, or 0 when the process's multimedia thread can't be
/// made or every id is in use. Ids go up to FFFFh and then start again,
/// past those in use, so that a 16-bit program can hold them.
fn add(cpu: &mut Cpu, delay: u32, periodic: bool, action: Action) -> u32 {
    if callback::ensure_thread(cpu).is_none() {
        release(cpu, &action);
        return 0;
    }
    let pid = crate::win32::user32::current_pid(cpu);
    let next = first_due(cpu.bus.clock.now_micros(), delay, win31_ticks(cpu));
    let t = timers(cpu);
    // The ids after the last one given, round to it, the first free.
    let last = t.last_id.min(ID_MAX);
    let free = (1..=ID_MAX)
        .map(|n| (last + n - 1) % ID_MAX + 1)
        .find(|&id| !t.timers.iter().any(|timer| timer.id == id));
    let Some(id) = free else {
        release(cpu, &action);
        return 0;
    };
    let t = timers(cpu);
    t.last_id = id;
    let period = delay as u64 * 1000;
    t.timers.push(Timer {
        id,
        pid,
        period,
        next,
        periodic,
        action,
    });
    super::schedule(cpu);
    id
}

/// Let go of the event a timer's action holds.
fn release(cpu: &mut Cpu, action: &Action) {
    if let Action::Set { event } | Action::Pulse { event } = *action {
        object::objects(cpu).release(event);
    }
}

/// timeKillEvent(id).
pub fn time_kill_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = args[0];
    let t = timers(cpu);
    let Some(i) = t.timers.iter().position(|t| t.id == id) else {
        return Some(MMSYSERR_INVALPARAM);
    };
    let timer = t.timers.remove(i);
    // A 16-bit function's call that waits for its task is not made: the
    // program may free the function once timeKillEvent returns.
    if let Action::Call16 { tid, address, .. } = timer.action {
        crate::win16::cancel_timer_calls16(cpu, tid, address, id);
    }
    release(cpu, &timer.action);
    super::schedule(cpu);
    Some(TIMERR_NOERROR)
}

/// The 16-bit task whose thread is `tid` ended: its timers go, as a
/// process's go when it ends (`process_ended`). No task is left to make
/// their calls, and the code of their functions may be gone with it.
/// The other tasks keep the Win16 process, so `process_ended` doesn't
/// see to them, and a periodic timer would go on firing for nothing.
pub fn task_ended16(cpu: &mut Cpu, tid: u32) {
    let t = timers(cpu);
    let before = t.timers.len();
    t.timers
        .retain(|timer| !matches!(timer.action, Action::Call16 { tid: owner, .. } if owner == tid));
    if t.timers.len() != before {
        super::schedule(cpu);
    }
}

/// The timers of the process `pid` that are due at `now` do what they
/// do, each once (the multimedia thread calls this): the calls are
/// queued for the thread. Whether one did.
pub fn poll(cpu: &mut Cpu, pid: u32, now: u64) -> bool {
    let mut fired = Vec::new();
    let t = timers(cpu);
    t.timers.retain_mut(|timer| {
        if timer.pid != pid || timer.next > now {
            return true;
        }
        fired.push((timer.id, timer.action.clone()));
        timer.next += timer.period;
        timer.periodic
    });
    let any = !fired.is_empty();
    for (id, action) in fired {
        let periodic = timers(cpu).timers.iter().any(|t| t.id == id);
        match action {
            Action::None => {}
            Action::Call { address, user } => {
                callback::notify(cpu, &Callback::Function { pid, address }, id, 0, user, 0, 0);
            }
            Action::Set { event } => callback::set_event(cpu, event),
            Action::Pulse { event } => callback::pulse_event(cpu, event),
            Action::Call16 { tid, address, user } => {
                let to = Callback::Function16 { tid, address };
                callback::notify(cpu, &to, id, 0, user, 0, 0);
            }
        }
        if !periodic {
            // A one-shot timer is gone once it fired.
            release(cpu, &action);
        }
    }
    any
}

/// When the next timer is due, if there is one.
pub fn next_due(cpu: &Cpu, pid: Option<u32>) -> Option<u64> {
    let timers = cpu.bus.win32.winmm.timers.timers.iter();
    timers
        .filter(|t| pid.is_none_or(|p| t.pid == p))
        .map(|t| t.next)
        .min()
}

/// A process ended: its timers go.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    let gone: Vec<Timer> = {
        let t = timers(cpu);
        let (gone, kept) = t.timers.drain(..).partition(|t| t.pid == pid);
        t.timers = kept;
        gone
    };
    for timer in gone {
        release(cpu, &timer.action);
    }
}

crate::win32::state_variants!(Action {
    None {},
    Call { address, user },
    Set { event },
    Pulse { event },
    Call16 { tid, address, user },
});
crate::state_fields!(Timer {
    id,
    pid,
    period,
    next,
    periodic,
    action
});
crate::state_fields!(Timers {
    timers,
    last_id,
    periods
});
