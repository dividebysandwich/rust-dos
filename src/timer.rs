//! Emulated time, the 8253 PIT channel 0 (IRQ 0) and CPU speed pacing.
//!
//! Emulated time is derived from the number of executed instructions at a
//! rate of `cycles_per_ms` instructions per emulated millisecond, the way
//! DOSBox counts cycles. Timer interrupts are therefore scheduled at exact
//! instruction counts: a program that reprograms the PIT to 150 Hz gets 150
//! evenly spaced IRQ 0s per emulated second, however the host happens to
//! batch the work between video frames. The `Pacer` keeps emulated time in
//! step with the wall clock.
//!
//! Time is measured in PIT input clock ticks (1.193182 MHz).

use crate::autospeed::{AutoSpeed, Backlog, REAL_HOST_MOST};
use crate::bus::Bus;
use crate::cpu::CoreMode;
use crate::savestate::{Reader, State, Writer};
use crate::soundguard::SoundGuard;
use crate::speedrange::SpeedRange;
use crate::video::crt::CrtTiming;
use std::collections::VecDeque;
use std::num::NonZeroU64;
use std::time::Duration;
use web_time::Instant;

pub use rust_dos_audio_core::{PIT_HZ, mul_div, mul_div_ceil};

/// Emulated milliseconds per host video frame.
pub(crate) const FRAME: Duration = Duration::from_micros(16_667);
/// How far emulated time may fall behind the wall clock before the backlog
/// is dropped rather than caught up.
pub(crate) const MAX_LAG: Duration = Duration::from_millis(50);
/// The emulated time a program can lose to `SoundGuard` before the host has
/// time to spare again. The loads measured (Grom, GLQuake, MechCommander)
/// took up to 0.3 s of it.
const MOST_OWED: Duration = Duration::from_secs(1);
/// A host that shows each frame though it is behind (`Pacer::each_batch`)
/// runs batches at least this many times as long as what each one costs it
/// besides (its picture above all), so that this is about a twentieth of
/// its time at most.
const BATCH_SHARE: u32 = 20;
/// Two backlogs dropped within this time can be a host that is always
/// behind. A single one is a hiccup's.
const DROPS_WITHIN: Duration = Duration::from_secs(10);
/// A backlog of this much is one gap: running frames, it is dropped at
/// `MAX_LAG`. The frontend stopped (a page in the background, a window
/// being dragged, the host asleep), which says nothing of whether the host
/// keeps up with the speed.
pub(crate) const GAP: Duration = Duration::from_secs(2);
/// The frames in a row that ran without the frontend's word on how late the
/// machine is (`Pacer::set_frontend_lag`) before a range goes by the
/// estimate: a pause or a loaded state leaves out one or two. With the
/// sound off, or with run-ahead that loads a state into this machine before
/// each frame, there is none for any.
const UNTOLD: u32 = 10;

/// How many frames of emulated time a frame runs while fast forwarding,
/// as far as the host keeps up.
const FAST_FORWARD_FRAMES: u32 = 8;

/// Speed range accepted for `cycles`, in instructions per emulated ms.
pub const MIN_CYCLES: u32 = 100;
pub const MAX_CYCLES: u32 = 2_000_000;
/// Starting point for `CpuSpeed::Max` before the first adjustment.
const MAX_INITIAL_CYCLES: u32 = 20_000;
/// `CpuSpeed::Auto`'s least speed unless it is given one, which real-mode
/// programs without frames to go by run at, DOSBox's: about a 286 at 12
/// MHz, which the speed-sensitive real-mode games of the 1980s run right
/// at.
pub const AUTO_REAL_MODE_CYCLES: u32 = 3000;
/// Share of each frame that `CpuSpeed::Max` gives to instruction execution.
/// The rest is left for rendering, audio and the host.
const MAX_BUSY_SHARE: f64 = 0.85;
/// Host time the instructions of a measurement of the host's speed take
/// at least. A browser's clock counts in steps of up to a millisecond, in
/// which a whole batch can fit: a batch measured to have taken no time
/// would make the host infinitely fast.
const HOST_SAMPLE: Duration = Duration::from_millis(10);
/// Instructions a frame has to run for a measurement of the host's speed
/// to take it: fewer, and the frame's time is mostly not theirs.
const SAMPLE_INSTRUCTIONS: u64 = 10_000;
/// How much a frame's counts weigh in the busy share of the recent frames
/// (`Pacer::end_cpu_frame`) against the next frame's: about half a second
/// of frames at 60 a second carries most of it.
const BUSY_DECAY: f64 = 0.97;
/// The share of the recent frames' counts the processor halted from which
/// GDI's blits no longer count as the host's work (`Pacer::end_cpu_frame`).
const BLITS_UNTIL_HALTED: f64 = 0.5;
/// How many times `SAMPLE_INSTRUCTIONS` a frame at the least speed `Max`
/// and `Auto` go down to has room for (`Pacer::least_timed`). A frame
/// doesn't run all of it: the guest halts or waits on a device for part
/// of it, and a retrace-paced batch can end early.
const TIMED_HEADROOM: f64 = 2.0;

/// Emulated time an I/O port access takes on the ISA bus, as in DOSBox.
/// Delay loops made of port reads (AdLib detection polls the status port
/// 200 times to wait out an 80 us timer) rely on it.
pub const IO_READ_NS: u64 = 1000;
pub const IO_WRITE_NS: u64 = 750;

fn duration_to_ticks(d: Duration) -> u64 {
    (d.as_nanos() * PIT_HZ as u128 / 1_000_000_000) as u64
}

fn ticks_to_duration(ticks: u64) -> Duration {
    Duration::from_nanos((ticks as u128 * 1_000_000_000 / PIT_HZ as u128) as u64)
}

/// How far past the start of a picture a batch that runs to it ends, so
/// that the display sees the retrace before it whatever the rounding
/// between instructions, ticks and nanoseconds.
const RETRACE_MARGIN_NS: u64 = 1000;

/// How long after a picture's start, in emulated time, the display has
/// taken it when it takes one there (`Pacer::retrace_batch_end`): the
/// margin, and room for up to two ticks of rounding and the instructions
/// a batch can run over. What a program shows for the next picture must
/// not replace it sooner.
pub const PICTURE_TAKEN_NS: u64 = RETRACE_MARGIN_NS + 4000;

/// How long before a frame is due `sleep_until` stops sleeping and spins:
/// a sleep can overshoot by about that much, a millisecond with Windows'
/// timer, a tenth of that elsewhere. (Spinning takes the host's time.)
#[cfg(windows)]
const SPIN: Duration = Duration::from_millis(1);
#[cfg(not(windows))]
const SPIN: Duration = Duration::from_micros(200);

/// Wait until `at`, closer than a sleep alone would.
fn sleep_until(at: Instant) {
    let now = Instant::now();
    if at > now + SPIN {
        std::thread::sleep(at - now - SPIN);
    }
    while Instant::now() < at {
        std::thread::yield_now();
    }
}

/// A video frame (1/60 s) in PIT ticks.
pub fn frame_ticks() -> u64 {
    duration_to_ticks(FRAME)
}

/// Instruction counter and the mapping between instructions and emulated
/// time. The main loop advances `icount` and calls `Bus::service_timers`
/// whenever it reaches `deadline`.
///
/// Translated code adds to `icount` and compares it with `deadline` in
/// every block, so the two start a cache line, which the rest of the clock
/// fills, at the start of `Bus` (`cpu::layout`).
#[repr(C, align(64))]
pub struct Clock {
    /// Instructions executed since start (plus instructions skipped while
    /// the CPU waited for an interrupt).
    pub icount: u64,
    /// The next instruction count at which a timer event is due or the
    /// current execution batch ends, whichever comes first.
    pub deadline: u64,
    /// Instruction counts charged for I/O bus time rather than executed.
    pub stalled: u64,
    /// Instruction counts skipped while the CPU waited for an interrupt.
    pub idle: u64,
    /// Of `stalled`, the counts charged for work the emulator does in its
    /// own code for the emulated machine (the built-in GDI's blits): the
    /// host spends its time on it, as on instructions, so the host's speed
    /// counts them as run: all of them while the recent frames halted
    /// none of their counts, fewer the more they halted, and none from
    /// `BLITS_UNTIL_HALTED` of them (`Pacer::end_cpu_frame`).
    pub offloaded: u64,
    /// Of `idle`, the counts skipped while a disk service waited out the
    /// drive's time (`diskio::wait`), or while no thread of the built-in
    /// Windows could run and one was held for the CD
    /// (`DiskIo::cd_held_until`): the program didn't ask for those.
    /// Only differences between two points count, so a save state leaves
    /// it out.
    pub disk_wait: u64,
    /// Of `idle`, the counts the idle skip skipped in a busy-wait loop of
    /// a Win32 thread while another thread could run
    /// (`win32::thread::others_can_run`). Windows runs such a loop out to
    /// the end of its thread's turn, so the processor didn't wait: more
    /// speed gives the other thread more done, as far as it has work
    /// (`waited`). Only differences between two points count, so a save
    /// state leaves it out.
    pub handed_over: u64,
    /// The deadline, while `deadline` stops translated code earlier
    /// (`stop_here`). Never 0, as a stop comes before it.
    held: Option<NonZeroU64>,
    batch_end: u64,
    cycles_per_ms: u32,
    /// The fraction of an instruction count, in 1/65536ths, that the
    /// charges for video memory's bus time left over
    /// (`bus::video_bus`). It fills the padding after `cycles_per_ms`.
    pub video_frac: u32,
    base_icount: u64,
    base_ticks: u64,
    /// `base_ticks` in nanoseconds, for events finer than a PIT tick
    /// (838 ns), such as the scanlines of the display.
    base_ns: u64,
    /// The time stamp counter's clock.
    pub tsc: Tsc,
}

/// The clock the time stamp counter counts: the instructions (the `cycles`
/// speed), or a fixed rate in emulated time, which a speed that changes as
/// it runs (`cycles=max` and `auto`) needs: a program that measures the
/// counter's rate once and times with it later would otherwise time wrong
/// (3DMark 2000 reported a quarter of its frame rates).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tsc {
    /// The count at instruction count `icount`.
    pub base: u64,
    pub icount: u64,
    /// Counts a second, or None for one an instruction.
    pub hz: Option<NonZeroU64>,
}

impl State for Tsc {
    fn save(&self, w: &mut Writer) {
        self.base.save(w);
        self.icount.save(w);
        self.hz.map(NonZeroU64::get).save(w);
    }

    fn load(&mut self, r: &mut Reader) -> crate::savestate::Result<()> {
        self.base.load(r)?;
        self.icount.load(r)?;
        let mut hz: Option<u64> = None;
        hz.load(r)?;
        self.hz = hz.and_then(NonZeroU64::new);
        Ok(())
    }
}

/// Of the `idle` counts skipped while `ran` counts passed, those the
/// processor waited: less those `handed` over (`Clock::handed_over`), but
/// no more of them than the counts that weren't skipped, the threads'
/// work. A spin handed over is time another thread works in, and at a
/// higher speed it gets more done. Where every thread that can run spins,
/// each hands its turns to the next and none has work: the program waits
/// for something else, as a halted one does, and more speed brings
/// nothing.
pub fn waited(ran: f64, idle: f64, handed: f64) -> f64 {
    let worked = (ran - idle).max(0.0);
    (idle - handed.min(worked)).max(0.0)
}

impl Clock {
    pub fn new(cycles_per_ms: u32) -> Self {
        Self {
            icount: 0,
            deadline: u64::MAX,
            stalled: 0,
            idle: 0,
            offloaded: 0,
            disk_wait: 0,
            handed_over: 0,
            held: None,
            batch_end: u64::MAX,
            cycles_per_ms: cycles_per_ms.clamp(MIN_CYCLES, MAX_CYCLES),
            video_frac: 0,
            base_icount: 0,
            base_ticks: 0,
            base_ns: 0,
            tsc: Tsc::default(),
        }
    }

    pub fn cycles_per_ms(&self) -> u32 {
        self.cycles_per_ms
    }

    fn instructions_per_second(&self) -> u64 {
        self.cycles_per_ms as u64 * 1000
    }

    /// The instructions executed since start: `icount` less the counts
    /// skipped while waiting and charged for I/O.
    pub fn run_count(&self) -> u64 {
        self.icount.saturating_sub(self.idle + self.stalled)
    }

    /// Current emulated time in PIT ticks.
    pub fn now_ticks(&self) -> u64 {
        self.ticks_at(self.icount)
    }

    /// The emulated time in PIT ticks at instruction count `icount`.
    pub fn ticks_at(&self, icount: u64) -> u64 {
        let delta = icount.saturating_sub(self.base_icount);
        self.base_ticks + mul_div(delta, PIT_HZ, self.instructions_per_second())
    }

    /// Current emulated time in nanoseconds.
    pub fn now_ns(&self) -> u64 {
        let delta = self.icount.saturating_sub(self.base_icount);
        self.base_ns + mul_div(delta, 1_000_000, self.cycles_per_ms as u64)
    }

    /// The emulated time in nanoseconds at instruction count `icount`.
    pub fn ns_at(&self, icount: u64) -> u64 {
        let delta = icount.saturating_sub(self.base_icount);
        self.base_ns + mul_div(delta, 1_000_000, self.cycles_per_ms as u64)
    }

    /// The first instruction count at which `now_ns() >= ns`.
    pub fn icount_at_ns(&self, ns: u64) -> u64 {
        let delta = ns.saturating_sub(self.base_ns);
        self.base_icount.saturating_add(mul_div_ceil(delta, self.cycles_per_ms as u64, 1_000_000))
    }

    /// `end`, the instruction count a batch would end at, or the picture's
    /// first line if `end` lies in the blanking after a vertical retrace of
    /// the display (`refresh`'s). The frame is composed from the machine as
    /// the batch left it, all at once, and a program that moves the Start
    /// Address and redraws to match in the blanking has only done half of
    /// that there: Prehistorik 2's difficulty screen showed its text out of
    /// place in such frames, about one in twenty. A monitor shows no
    /// blanking. At most a quarter of a frame is added (`blanking_end`), and
    /// the next batch gives it back, as it runs to the same time it would
    /// have.
    pub fn past_blanking(&self, end: u64, refresh: &CrtTiming) -> u64 {
        refresh.blanking_end(self.ns_at(end)).map_or(end, |ns| self.icount_at_ns(ns))
    }

    /// Current emulated time in microseconds.
    pub fn now_micros(&self) -> u64 {
        mul_div(self.now_ticks(), 1_000_000, PIT_HZ)
    }

    /// The emulated time in microseconds at instruction count `icount`.
    pub fn micros_at(&self, icount: u64) -> u64 {
        mul_div(self.ticks_at(icount), 1_000_000, PIT_HZ)
    }

    /// The first instruction count at which `now_micros() >= micros`.
    pub fn icount_at_micros(&self, micros: u64) -> u64 {
        self.icount_at(mul_div_ceil(micros, PIT_HZ, 1_000_000))
    }

    /// The first instruction count at which `now_ticks() >= ticks`.
    pub fn icount_at(&self, ticks: u64) -> u64 {
        let delta = ticks.saturating_sub(self.base_ticks);
        self.base_icount.saturating_add(mul_div_ceil(delta, self.instructions_per_second(), PIT_HZ))
    }

    /// The first instruction count at which `now_micros() / 1000` is `ms`
    /// or more.
    pub fn icount_at_ms(&self, ms: u64) -> u64 {
        self.icount_at(mul_div_ceil(ms * 1000, PIT_HZ, 1_000_000))
    }

    /// Change the speed from the current instruction onwards. Callers on the
    /// bus must recompute the deadline afterwards (`Bus::set_cycles_per_ms`).
    pub fn set_cycles_per_ms(&mut self, cycles_per_ms: u32) {
        if self.tsc.hz.is_some() {
            self.rebase_tsc();
        }
        self.base_ticks = self.now_ticks();
        self.base_ns = self.now_ns();
        self.base_icount = self.icount;
        self.cycles_per_ms = cycles_per_ms.clamp(MIN_CYCLES, MAX_CYCLES);
    }

    /// The time stamp counter, before the processor's offset: it goes on
    /// while the processor waits for an interrupt.
    pub fn tsc(&self) -> u64 {
        let delta = self.icount.saturating_sub(self.tsc.icount);
        let counts = match self.tsc.hz {
            None => delta,
            Some(hz) => mul_div(delta, hz.get(), self.instructions_per_second()),
        };
        self.tsc.base.wrapping_add(counts)
    }

    /// Make the time stamp counter count `hz` a second of emulated time
    /// from now on, or the instructions (None), going on from where it is.
    pub fn set_tsc_hz(&mut self, hz: Option<u64>) {
        let hz = hz.and_then(NonZeroU64::new);
        if hz != self.tsc.hz {
            self.rebase_tsc();
            self.tsc.hz = hz;
        }
    }

    fn rebase_tsc(&mut self) {
        self.tsc.base = self.tsc();
        self.tsc.icount = self.icount;
    }

    pub fn batch_end(&self) -> u64 {
        self.batch_end
    }

    pub fn set_batch_end(&mut self, batch_end: u64) {
        self.batch_end = batch_end;
    }

    /// Recompute `deadline` from the next timer event (in PIT ticks).
    pub fn schedule(&mut self, next_event: Option<u64>) {
        let event = next_event.map_or(u64::MAX, |t| self.icount_at(t));
        let due = event.min(self.batch_end);
        if self.held.is_some() {
            // The stop stays: a write to a card's memory (a Voodoo's swap)
            // schedules the events anew without ending the block, whose
            // links would then run on past the loop's head.
            self.held = NonZeroU64::new(due);
            self.deadline = self.deadline.min(due);
        } else {
            self.deadline = due;
        }
    }

    /// Have translated code come back to the execution loop before the
    /// next block that checks the deadline, until `release_stop`. Nothing
    /// is due then, so whatever the program could notice goes by `due`.
    pub fn stop_here(&mut self) {
        self.held = NonZeroU64::new(self.deadline);
        self.deadline = self.deadline.min(self.icount);
    }

    /// The end of `stop_here`: the deadline is the next timer event's.
    pub fn release_stop(&mut self) {
        if let Some(deadline) = self.held.take() {
            self.deadline = deadline.get();
        }
    }

    /// Whether `stop_here` has translated code stop before the deadline.
    pub fn stops(&self) -> bool {
        self.held.is_some()
    }

    /// Bring the deadline forward to instruction count `at`, if it is
    /// later: for a service or a device with something to do then.
    pub fn due_by(&mut self, at: u64) {
        self.deadline = self.deadline.min(at);
        self.held = self.held.and_then(|due| NonZeroU64::new(due.get().min(at)));
    }

    /// The deadline, whether or not `stop_here` put a stop before it.
    pub fn due(&self) -> u64 {
        self.held.map_or(self.deadline, NonZeroU64::get)
    }

    /// Let `ns` nanoseconds of emulated time pass without executing
    /// anything, for an I/O port access.
    pub fn stall(&mut self, ns: u64) {
        let n = self.stall_count(ns);
        self.icount += n;
        self.stalled += n;
    }

    /// `stall` for `ns` nanoseconds, `times` over: port accesses made at
    /// once.
    pub fn stall_times(&mut self, ns: u64, times: u64) {
        let n = self.stall_count(ns) * times;
        self.icount += n;
        self.stalled += n;
    }

    /// `stall` for `ns` nanoseconds of work done in the emulator's own code
    /// (`offloaded`).
    pub fn stall_offloaded(&mut self, ns: u64) {
        let n = self.stall_count(ns);
        self.icount += n;
        self.stalled += n;
        self.offloaded += n;
    }

    /// The instruction count `stall` adds for `ns` nanoseconds.
    pub fn stall_count(&self, ns: u64) -> u64 {
        self.cycles_per_ms as u64 * ns / 1_000_000
    }

    /// Let emulated time pass without executing anything until PIT tick
    /// `ticks`, for a device that holds the bus that long.
    pub fn stall_to(&mut self, ticks: u64) {
        let target = self.icount_at(ticks);
        if target > self.icount {
            self.stalled += target - self.icount;
            self.icount = target;
        }
    }

    /// Fast-forward to the deadline, for a CPU that is waiting for an
    /// interrupt. Returns the number of instructions skipped.
    pub fn skip_to_deadline(&mut self) -> u64 {
        let target = self.due().min(self.batch_end);
        let skipped = target.saturating_sub(self.icount);
        self.icount += skipped;
        self.idle += skipped;
        skipped
    }
}

/// An 8254 counter whose gate is always up: channel 0, which drives IRQ 0,
/// and channel 1, the DRAM refresh request. Only the timing is modelled;
/// port-level byte sequencing (LSB/MSB toggles, latches) lives on the bus.
#[derive(Clone, Debug)]
pub struct Pit0 {
    /// Counter mode, 0..=5 (6 and 7 alias 2 and 3).
    mode: u8,
    /// Count loaded at each reload, 1..=65536.
    reload: u32,
    /// Count written while a mode 2/3 period was running. It takes effect
    /// at `pending_at`, as on the 8254: at the end of the current
    /// half-cycle in mode 3, of the current period in mode 2.
    pending_reload: Option<u32>,
    /// False after a control word until the first count is written.
    counting: bool,
    /// Where a control word stopped the count: reads return it until a
    /// count is written.
    stopped: u16,
    /// Whether the counter will raise IRQ 0 at `next_tc`. One-shot modes
    /// disarm after firing until a new count is written.
    armed: bool,
    period_start: u64,
    next_tc: u64,
    /// How far into its period the count was at `period_start`: a mode 3
    /// count loaded at the end of a high half-cycle starts with the low
    /// half. Saved in the 8254 section, as are the next two.
    pub(crate) phase: u64,
    /// The tick `pending_reload` loads at.
    pub(crate) pending_at: u64,
    /// Bits 5-0 of the last control word (access, mode as written and
    /// BCD), which the read-back command's status byte gives back.
    pub(crate) control: u8,
}

impl Default for Pit0 {
    fn default() -> Self {
        Self::new()
    }
}

/// The value a mode 3 count reads `into` ticks into its period. It runs
/// down by two from the count, rounded down to an even number, in each
/// half: an odd count N loads N - 1 and is high for one tick longer than
/// it is low (the 8254 data sheet's mode 3).
fn square_wave_count(reload: u64, into: u64) -> u16 {
    let high = reload.div_ceil(2);
    let into_half = if into < high { into } else { into - high };
    ((reload & !1) - 2 * into_half) as u16
}

impl Pit0 {
    /// Power-on state as left by the BIOS: mode 3, count 65536 (18.2 Hz).
    pub fn new() -> Self {
        Self {
            mode: 3,
            reload: 0x10000,
            pending_reload: None,
            counting: true,
            stopped: 0,
            armed: true,
            period_start: 0,
            next_tc: 0x10000,
            phase: 0,
            pending_at: 0,
            control: 0x36,
        }
    }

    /// Channel 1 as the BIOS leaves it: mode 2, count 18, a refresh
    /// request every 15 microseconds.
    pub fn refresh() -> Self {
        let mut counter = Self::new();
        counter.set_mode(0x14, 0);
        counter.write_count(18, 0);
        counter
    }

    fn periodic(&self) -> bool {
        matches!(self.mode, 2 | 3)
    }

    /// Current reload value, 1..=65536.
    pub fn reload(&self) -> u32 {
        self.reload
    }

    /// Counter mode, 0..=5.
    pub fn mode(&self) -> u8 {
        self.mode
    }

    /// False between a control word and the first count written after it.
    pub fn is_counting(&self) -> bool {
        self.counting
    }

    /// Time of the next IRQ 0 edge, or of the end of the half-cycle a new
    /// mode 3 count loads at, if one is coming. The count programs write
    /// again on every tick, the one already loaded, gets no event of its
    /// own: loading it at the half-cycle changes no edge, and `advance`
    /// or the next count write makes the load.
    pub fn next_event(&self) -> Option<u64> {
        if !(self.counting && self.armed) {
            return None;
        }
        Some(match self.pending_reload {
            Some(reload) if self.pending_at < self.next_tc && reload != self.reload => {
                self.pending_at
            }
            _ => self.next_tc,
        })
    }

    /// Control word for the counter at `now`: set the mode and stop
    /// counting until a count is written. The count stays where it got to
    /// (Future Crew's demos time a frame by stopping the counter so and
    /// reading it). `control` is the control word; its bits 5-0 are kept.
    pub fn set_mode(&mut self, control: u8, now: u64) {
        self.stopped = self.count(now);
        self.control = control & 0x3F;
        let mode = (control >> 1) & 0x07;
        self.mode = if mode >= 6 { mode - 4 } else { mode };
        self.counting = false;
        self.armed = false;
        self.pending_reload = None;
    }

    /// A complete count was written (0 means 65536).
    pub fn write_count(&mut self, count: u16, now: u64) {
        let reload = if count == 0 { 0x10000 } else { count as u32 };
        self.load_at_half_cycle(now);
        if self.counting && self.periodic() {
            let current = self.reload as u64;
            let into = (now.saturating_sub(self.period_start) + self.phase) % current;
            let high = current.div_ceil(2);
            let left = if self.mode == 3 && into < high {
                high - into
            } else {
                current - into
            };
            self.pending_reload = Some(reload);
            self.pending_at = now + left;
            return;
        }
        self.reload = reload;
        self.pending_reload = None;
        self.counting = true;
        self.armed = true;
        self.period_start = now;
        self.phase = 0;
        self.next_tc = now + reload as u64;
    }

    /// Load a mode 3 count written in a high half-cycle if that half has
    /// ended by `now`: it loads where the output goes low, and runs the
    /// low half of its own period first. No event comes at the load, so
    /// whatever changes the counter makes it first.
    fn load_at_half_cycle(&mut self, now: u64) {
        if let Some(reload) = self.pending_reload
            && self.pending_at < self.next_tc
            && self.pending_at <= now
        {
            self.pending_reload = None;
            self.reload = reload;
            self.period_start = self.pending_at;
            self.phase = (reload as u64).div_ceil(2);
            self.next_tc = self.pending_at + reload as u64 - self.phase;
        }
    }

    /// Advance to `now`. Returns true if at least one IRQ 0 edge happened.
    pub fn advance(&mut self, now: u64) -> bool {
        if !(self.counting && self.armed) {
            return false;
        }
        let mut edge = false;
        loop {
            self.load_at_half_cycle(now);
            if self.next_tc > now {
                return edge;
            }
            edge = true;
            if !self.periodic() {
                // One-shot: the output stays high until the next count
                // write, while the count keeps running down through zero.
                self.armed = false;
                return true;
            }
            self.period_start = self.next_tc;
            self.phase = 0;
            if let Some(reload) = self.pending_reload
                && self.pending_at <= self.period_start
            {
                self.pending_reload = None;
                self.reload = reload;
            }
            let reload = self.reload as u64;
            if self.pending_reload.is_none() {
                // Skip whole periods arithmetically; several may have
                // passed.
                let behind = now - self.period_start;
                self.period_start += behind / reload * reload;
            }
            self.next_tc = self.period_start + reload;
        }
    }

    /// This counter with a pending count that is due by `now` loaded.
    fn settled(&self, now: u64) -> Option<Self> {
        let due = self.counting && self.pending_reload.is_some() && self.pending_at <= now;
        due.then(|| {
            let mut settled = self.clone();
            settled.advance(now);
            settled
        })
    }

    /// Ticks into the current period at `now`, for a periodic mode.
    fn period_position(&self, now: u64) -> u64 {
        (now.saturating_sub(self.period_start) + self.phase) % self.reload as u64
    }

    /// The value a counter read returns at `now`. The count runs down from
    /// the reload value; periodic modes restart at each terminal count (the
    /// square wave of mode 3 counts down by two, twice a period, once for
    /// each half of the wave), the one-shot modes wrap to FFFFh and go on.
    pub fn count(&self, now: u64) -> u16 {
        if !self.counting {
            return self.stopped;
        }
        if let Some(settled) = self.settled(now) {
            return settled.count(now);
        }
        if self.periodic() {
            let reload = self.reload as u64;
            let into = self.period_position(now);
            if self.mode == 3 {
                square_wave_count(reload, into)
            } else {
                (reload - into) as u16
            }
        } else {
            // One-shot counters keep counting down through zero.
            let elapsed = now.saturating_sub(self.period_start);
            (self.reload as u64).wrapping_sub(elapsed) as u16
        }
    }

    /// The counter's output at `now`.
    pub fn output(&self, now: u64) -> bool {
        if !self.counting {
            // Mode 0's output goes low at the control word, the others'
            // high.
            return self.mode != 0;
        }
        if let Some(settled) = self.settled(now) {
            return settled.output(now);
        }
        let reload = self.reload as u64;
        let elapsed = now.saturating_sub(self.period_start);
        match self.mode {
            2 => self.period_position(now) != reload - 1,
            3 => self.period_position(now) < reload.div_ceil(2),
            0 | 1 => elapsed >= reload,
            _ => elapsed != reload,
        }
    }

    /// The parts a state saved before the 8254 section lacks: a pending
    /// count loads at the end of the period, as it did then, and the
    /// control word's bits are those `access` and the mode give.
    pub(crate) fn without_8254_state(&mut self, access: u8) {
        self.phase = 0;
        self.pending_at = self.next_tc;
        self.control = access << 4 | self.mode << 1;
    }

    /// The status byte the read-back command latches at `now`: the output,
    /// the null count flag (a count or control word written and not yet
    /// loaded into the counting element) and the control word's bits 5-0.
    pub fn status(&self, now: u64) -> u8 {
        let null = !self.counting || self.pending_reload.is_some() && self.pending_at > now;
        (self.output(now) as u8) << 7 | (null as u8) << 6 | self.control
    }
}

/// How fast the emulated CPU runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuSpeed {
    /// As many instructions per millisecond as the host can sustain in real
    /// time, adjusted every frame.
    Max,
    /// A fixed number of instructions per emulated millisecond.
    Fixed(u32),
    /// The speed the running program needs, found from the frames it
    /// draws and its waiting (see autospeed.rs); at least this, the speed
    /// real-mode programs run at when they show nothing to go by.
    Auto(u32),
    /// `Auto` between two speeds the game was played at: the ideal, or the
    /// most the host holds under it (see speedrange.rs).
    Range(SpeedRange),
}

impl Default for CpuSpeed {
    fn default() -> Self {
        CpuSpeed::Auto(AUTO_REAL_MODE_CYCLES)
    }
}

impl std::fmt::Display for CpuSpeed {
    /// As `parse` reads it.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match *self {
            CpuSpeed::Max => write!(f, "max"),
            CpuSpeed::Fixed(n) => write!(f, "{}", n),
            CpuSpeed::Auto(AUTO_REAL_MODE_CYCLES) => write!(f, "auto"),
            CpuSpeed::Auto(n) => write!(f, "auto {}", n),
            CpuSpeed::Range(range) => write!(f, "auto {}", range),
        }
    }
}

impl CpuSpeed {
    /// Whether the emulator picks the speed for the program that runs.
    pub fn is_auto(self) -> bool {
        matches!(self, CpuSpeed::Auto(_) | CpuSpeed::Range(_))
    }

    /// Parse `max`, `auto`, `auto` with its least speed (`auto 5000`) or
    /// with its least and most (`auto 5000-20000`), or an instruction count
    /// per millisecond.
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let count = |n: &str| match n.parse::<u32>() {
            Ok(n) if (MIN_CYCLES..=MAX_CYCLES).contains(&n) => Some(n),
            _ => None,
        };
        let after_auto = s.get(..5).filter(|w| w.eq_ignore_ascii_case("auto ")).map(|_| &s[5..]);
        if let Some(range) = after_auto.and_then(SpeedRange::parse) {
            return Ok(CpuSpeed::Range(range));
        }
        let mut words = s.split_whitespace();
        let speed = match (words.next(), words.next(), words.next()) {
            (Some(w), None, _) if w.eq_ignore_ascii_case("max") => Some(CpuSpeed::Max),
            (Some(w), None, _) if w.eq_ignore_ascii_case("auto") => Some(CpuSpeed::default()),
            (Some(w), Some(n), None) if w.eq_ignore_ascii_case("auto") => count(n).map(CpuSpeed::Auto),
            (Some(n), None, _) => count(n).map(CpuSpeed::Fixed),
            _ => None,
        };
        speed.ok_or_else(|| {
            format!(
                "invalid cycles '{}': expected auto, max, {}-{}, or auto with a least speed or \
                 a range (auto 10000-60000)",
                s, MIN_CYCLES, MAX_CYCLES
            )
        })
    }

    pub fn initial_cycles(self) -> u32 {
        match self {
            CpuSpeed::Max => MAX_INITIAL_CYCLES,
            CpuSpeed::Fixed(n) | CpuSpeed::Auto(n) => n,
            CpuSpeed::Range(range) => range.minimum(),
        }
    }

    /// The rate the clock goes to when the setting becomes this speed on
    /// a machine that runs at `current`, if it changes at once. At max,
    /// the pacer tunes the speed from the current one, but from no less
    /// than max starts a machine at: a game's profile with `max` starts
    /// from the prompt's 3000 at `auto`, and the faster the host, the
    /// more frames each step up from there takes (`HOST_SAMPLE`). At
    /// auto, the pacer picks the speed at the end of the frame.
    pub fn switched_from(self, current: u32) -> Option<u32> {
        match self {
            CpuSpeed::Fixed(n) => Some(n),
            CpuSpeed::Max => (current < MAX_INITIAL_CYCLES).then_some(MAX_INITIAL_CYCLES),
            CpuSpeed::Auto(_) | CpuSpeed::Range(_) => None,
        }
    }

    /// The speed a step slower or faster (the hotkeys): 10% of the speed
    /// the CPU runs at, `current`, rounded to hundreds. Slower from max or
    /// auto starts from the speed they reached, as does faster from auto;
    /// faster from max stays there.
    pub fn stepped(self, current: u32, faster: bool) -> CpuSpeed {
        if self == CpuSpeed::Max && faster {
            return CpuSpeed::Max;
        }
        let step = (current / 10).max(100);
        let next = if faster { current.saturating_add(step) } else { current.saturating_sub(step) };
        CpuSpeed::Fixed((next.div_ceil(100) * 100).clamp(MIN_CYCLES, MAX_CYCLES))
    }
}

/// The frame rates `auto_fps` takes: the frame rate `CpuSpeed::Auto` aims
/// for in place of the display's refresh rate.
pub const AUTO_FPS_RANGE: std::ops::RangeInclusive<u32> = 10..=240;

/// Parse `auto_fps`: `auto` (None, the display's refresh rate) or a frame
/// rate.
pub fn parse_auto_fps(s: &str) -> Result<Option<u32>, String> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    match s.parse::<u32>() {
        Ok(n) if AUTO_FPS_RANGE.contains(&n) => Ok(Some(n)),
        _ => Err(format!(
            "invalid auto_fps '{}': expected auto or {}-{}",
            s,
            AUTO_FPS_RANGE.start(),
            AUTO_FPS_RANGE.end()
        )),
    }
}

/// `auto_fps` as `parse_auto_fps` reads it.
pub fn auto_fps_text(fps: Option<u32>) -> String {
    fps.map_or("auto".to_string(), |n| n.to_string())
}

/// Keeps emulated time in step with the wall clock, one video frame at a
/// time, and tunes the speed in `CpuSpeed::Max` and `Auto` modes.
pub struct Pacer {
    speed: CpuSpeed,
    /// Finds `Auto`'s speed, and whether the program it measures switched
    /// to protected mode.
    auto: AutoSpeed,
    protected: bool,
    /// As fast as the host keeps up with, estimated from its frames.
    host: HostEstimate,
    /// While the program gets all the host has, whether the last frame
    /// timed said the host can't run the speed it ran at (`cap_boost`).
    boost_short: bool,
    /// The frames measured for the host's speed so far: the instructions
    /// they ran, the time those took and the rest of their work.
    sample: HostSample,
    /// `Clock::offloaded`, `Clock::idle`, `Clock::handed_over`,
    /// `Clock::icount`, `Clock::stalled`, `Bus::charged` and
    /// `Bus::yielded` as the last frame or a jump of the clock left them
    /// (`sync_counts`).
    offloaded: u64,
    charged: u64,
    idle: u64,
    handed_over: u64,
    icount: u64,
    stalled: u64,
    yielded: u64,
    /// The counts of the frame `end_cpu_frame` passes on that stalled
    /// without the host's work (`HostSample::waited`).
    waited: u64,
    /// The counts of the recent frames, those of them the processor
    /// halted, and of those the ones handed over, each frame's weighing
    /// `BUSY_DECAY` times the next one's.
    recent_ran: f64,
    recent_idle: f64,
    recent_handed: f64,
    /// The emulated time dropped behind the wall clock so far
    /// (`MAX_LAG`), stalls and lag alike (`backlog` sorts them for `Auto`).
    /// And the emulated time the last frame ended at, and whether it ran
    /// on from the one before: the backlog after frames of a paused
    /// machine, which the frontend goes on drawing, is the pause's.
    lost_ns: u64,
    last_ns: u64,
    ran: bool,
    /// Of `lost_ns`, what was lag rather than a stall, which `Auto` goes by.
    backlog: Backlog,
    /// The time the last frame spent blocked in the host's file reads that
    /// `Auto` left out of it (`leave_out_blocked`), until the next batch
    /// catches it up or drops it, or a frontend that paces the machine
    /// takes it (`take_blocked`): part of how far behind the wall clock
    /// the frame left the machine, but neither lag nor time lost.
    blocked: Duration,
    /// The emulated time the program lost to `SoundGuard`, less the time
    /// the host has had to spare since (`unwatch_sound`).
    owed: Duration,
    /// The last batch lost some of it.
    slowed: bool,
    /// Whether the frames run by the wall clock (`batch_end`). A frontend
    /// that runs them at its own pace (libretro) says what it lost and how
    /// late it is (`set_frontend_lag`), or where it can't tell, the host
    /// estimate is all there is.
    wall_paced: bool,
    /// How far behind a machine is that a frontend paces, as its sound
    /// buffer tells (`frontendlag.rs`), if it does.
    told: Option<Duration>,
    /// What the late frames of such a machine add up to, and what it has
    /// lost in all, as the frontend said last.
    owes: Duration,
    told_lost: Duration,
    /// In a range, the frames in a row that ran without its word (`UNTOLD`).
    untold: u32,
    /// What the last frame itself took, without the time it was `blocked`.
    took: Duration,
    /// Wall-clock instant that corresponds to emulated time `anchor_ticks`.
    anchor_wall: Instant,
    anchor_ticks: u64,
    next_frame: Instant,
    /// Fast forward (held Alt+F12): emulated time runs ahead of the wall
    /// clock.
    fast_forward: bool,
    /// `--unpaced`: each frame runs this much emulated time, whatever the
    /// wall clock says, and no frame that runs the machine waits for its
    /// turn (`wait_for_next_frame`).
    unpaced: Option<Duration>,
    /// When the frame the batch runs to is due on the wall clock, and the
    /// emulated time it ends at (`retrace_batch_end`).
    deadline: Option<(Instant, u64)>,
    /// Whether this frame was shown at its deadline (`wait_to_present`).
    presented: bool,
    /// The emulated time the batch covers, a frame's.
    period: Duration,
    /// Whether the frontend lets a host that is always behind show each
    /// frame (`show_each_frame`), and whether this one does now
    /// (`each_batch`), what running and pictures cost it, and when it last
    /// dropped a backlog.
    each_frame: bool,
    each_now: bool,
    cost: HostCost,
    dropped: Option<Instant>,
    /// Whether the last batch left a part of the backlog for the next,
    /// which then follows at once.
    more: bool,
    /// Whether the log has said that a fixed or `max` speed is past what
    /// the CPU model ran in real mode (`hint_real_most`), once for each
    /// speed set.
    real_most_hinted: bool,
    /// The most `max` gives the running program: `REAL_HOST_MOST` for an
    /// old one (`Cpu::old_program`) that `core=auto` runs on the
    /// recompiler.
    max_most: u32,
    /// Takes the speed at `max` to what the host's measurements say.
    follow: Follow,
    /// What `max` did with them since start (`Bus::max_counts`).
    max_counts: MaxCounts,
}

/// What the host's time went into over about the last emulated second
/// (`Pacer::frame_took`).
#[derive(Default)]
struct HostCost {
    /// The frames that ran something, the last one last.
    frames: VecDeque<FrameCost>,
    /// The emulated time counted up to, in ns.
    until: u64,
    /// What `frames` come to (`HostCost::load`): the host's time for an
    /// emulated second, and for a batch besides that.
    running: f64,
    batch: Duration,
}

struct FrameCost {
    /// The emulated time run, and the host's time that goes with it.
    ran: Duration,
    running: Duration,
    /// The rest: what a batch costs however little it runs.
    batch: Duration,
}

/// `values` with what the two highest have over the third taken off them:
/// one or two hiccups (the window moved, a disk that stalls) say nothing
/// about the host's speed, while work that comes in bursts has more.
fn without_hiccups(values: impl Iterator<Item = f64> + Clone) -> impl Iterator<Item = f64> {
    let mut top = [0.0f64; 3];
    for value in values.clone() {
        if let Some(at) = top.iter().position(|&t| value > t) {
            top[at..].rotate_right(1);
            top[at] = value;
        }
    }
    values.map(move |value| value.min(top[2]))
}

impl HostCost {
    /// Counting anew from the emulated time `until` (ns).
    fn from(until: u64) -> Self {
        Self {
            until,
            ..Self::default()
        }
    }

    /// A frame ran up to the emulated time `now` (ns).
    fn frame(&mut self, now: u64, running: Duration, batch: Duration) {
        let ran = Duration::from_nanos(now.saturating_sub(self.until));
        self.until = now;
        if ran.is_zero() {
            return;
        }
        self.frames.push_back(FrameCost {
            ran,
            running,
            batch,
        });
        let mut all: Duration = self.frames.iter().map(|f| f.ran).sum();
        while all > Duration::from_secs(1) && self.frames.len() > 1 {
            all -= self.frames.pop_front().map_or(all, |f| f.ran);
        }
        let ran = self.frames.iter().map(|f| f.ran.as_secs_f64());
        let speed = |f: &FrameCost| f.running.as_secs_f64() / f.ran.as_secs_f64();
        let speeds = without_hiccups(self.frames.iter().map(speed));
        let running: f64 = speeds.zip(ran).map(|(speed, ran)| speed * ran).sum();
        self.running = running / all.as_secs_f64();
        let batches = without_hiccups(self.frames.iter().map(|f| f.batch.as_secs_f64()));
        let mean = batches.sum::<f64>() / self.frames.len() as f64;
        self.batch = Duration::from_secs_f64(mean);
    }

    /// Whether the host is behind however few batches it runs: with ones
    /// of `MAX_LAG`, which spread what each costs as far as it goes,
    /// running still takes longer than real time.
    fn too_slow(&self) -> bool {
        self.running + self.batch.as_secs_f64() / MAX_LAG.as_secs_f64() > 1.0
    }
}

impl Pacer {
    pub fn new(speed: CpuSpeed, auto_fps: Option<u32>, now: Instant) -> Self {
        let mut auto = AutoSpeed::new(speed.initial_cycles(), auto_fps);
        if let CpuSpeed::Range(range) = speed {
            auto.set_range(range);
        }
        Self {
            speed,
            auto,
            protected: false,
            host: HostEstimate::default(),
            boost_short: false,
            sample: HostSample::default(),
            offloaded: 0,
            charged: 0,
            idle: 0,
            handed_over: 0,
            icount: 0,
            stalled: 0,
            yielded: 0,
            waited: 0,
            recent_ran: 0.0,
            recent_idle: 0.0,
            recent_handed: 0.0,
            lost_ns: 0,
            last_ns: 0,
            ran: false,
            backlog: Backlog::default(),
            blocked: Duration::ZERO,
            owed: Duration::ZERO,
            slowed: false,
            wall_paced: false,
            told: None,
            owes: Duration::ZERO,
            told_lost: Duration::ZERO,
            untold: 0,
            took: Duration::ZERO,
            anchor_wall: now,
            anchor_ticks: 0,
            next_frame: now,
            fast_forward: false,
            unpaced: None,
            deadline: None,
            presented: false,
            period: FRAME,
            each_frame: false,
            each_now: false,
            cost: HostCost::default(),
            dropped: None,
            more: false,
            real_most_hinted: false,
            max_most: MAX_CYCLES,
            follow: Follow::default(),
            max_counts: MaxCounts::default(),
        }
    }

    /// Let a host that is always behind a fixed speed show each frame
    /// (`each_batch`): for a frontend that starts its next frame when it
    /// is done with one. One whose host calls for the frames (a browser)
    /// needs each batch to catch up with the clock.
    pub fn show_each_frame(&mut self) {
        self.each_frame = true;
    }

    /// The frame just shown took the host `running` for what comes with the
    /// emulated time, and `batch` for the rest of its work, such as the
    /// picture, which it would save with fewer batches.
    pub fn frame_took(&mut self, clock: &Clock, running: Duration, batch: Duration) {
        self.cost.frame(clock.now_ns(), running, batch);
        self.each_now &= self.cost.too_slow();
    }

    /// The host was `behind`, more than `MAX_LAG`, and that backlog is
    /// dropped: for the second time in a while on a host too slow for
    /// the speed, each frame is shown from now on. The backlog after a
    /// pause or a stopped frontend doesn't count (`lose`).
    ///
    /// `max` and `Auto` find a speed that the host keeps up with, and
    /// `Auto` tells one that it doesn't by how long its frames get.
    fn drops(&mut self, behind: u64, now: Instant) {
        if !self.ran || ticks_to_duration(behind) >= GAP {
            return;
        }
        let again = self.dropped.replace(now);
        self.each_now |= self.each_frame
            && matches!(self.speed, CpuSpeed::Fixed(_))
            && again.is_some_and(|at| now.saturating_duration_since(at) < DROPS_WITHIN)
            && self.cost.too_slow();
    }

    /// The longest batch on a host that is always behind. None on any
    /// other, whose batches run all the way to the wall clock.
    ///
    /// Each batch shows one picture. Run to the wall clock, on a host that
    /// is always a little behind each is longer than the one before, up to
    /// `MAX_LAG`: 4 % behind, it showed 37 of 58 frames a second. That
    /// saves the pictures' time, which a host needs where it can catch up
    /// with it, and so such a host never gets here (`too_slow`). Where it
    /// can't, the rest is dropped in the end all the same. So a batch is
    /// one frame, or longer where a picture is dear (`BATCH_SHARE`), and
    /// the next follows without a wait.
    fn each_batch(&self) -> Option<Duration> {
        let most = (self.cost.batch * BATCH_SHARE).max(FRAME);
        (self.each_now && most < MAX_LAG).then_some(most)
    }

    /// Start or stop fast forwarding. When it stops, emulated time goes on
    /// from where it got to, rather than waiting for the wall clock to catch
    /// up with it. `Auto` measures afresh: the program and the host are the
    /// same, so how the host kept up stays.
    pub fn set_fast_forward(&mut self, on: bool, clock: &Clock, now: Instant) {
        if self.fast_forward && !on {
            self.auto.start_over();
            self.backlog.start_over();
            self.anchor_to(clock, now);
        }
        self.fast_forward = on;
    }

    /// Go on from the clock's time as it is now, after it jumped (a save
    /// state loaded): without this, emulated time ahead of the wall clock
    /// would stand still until the wall clock caught up, and time behind it
    /// would race to catch up. `Auto` starts over, and the bus forgets the
    /// speed it had to go back to (`Bus::end_work_boost`) and the status
    /// reads and swap it judges retraces by (`Activity::jumped`).
    pub fn rebase(&mut self, bus: &mut Bus, now: Instant) {
        self.auto.reset();
        // The load's own reads and opens aren't the program's.
        crate::hostio::take();
        self.backlog.start_over();
        bus.activity.work_return = None;
        bus.activity.jumped();
        self.anchor_to(&bus.clock, now);
        // The next frame's counts start from the state's: the jump to them
        // isn't a frame's. Taken as one, a state loaded forward, at the
        // start of a run too, gave a frame whose stalls were all the
        // state's, and the host's speed twice what it runs (`MOST_PER_RUN`).
        self.sync_counts(bus);
        self.waited = 0;
        self.follow = Follow::default();
    }

    /// Take the counts the next frame's are measured from
    /// (`end_cpu_frame`) as `bus` has them now.
    fn sync_counts(&mut self, bus: &Bus) {
        let clock = &bus.clock;
        (self.offloaded, self.idle, self.handed_over) =
            (clock.offloaded, clock.idle, clock.handed_over);
        self.charged = bus.charged;
        (self.icount, self.stalled, self.yielded) = (clock.icount, clock.stalled, bus.yielded);
    }

    /// Make `now` the wall-clock time of the clock's emulated time.
    fn anchor_to(&mut self, clock: &Clock, now: Instant) {
        self.blocked = Duration::ZERO;
        self.cost_anew(clock);
        self.anchor_wall = now;
        self.anchor_ticks = clock.now_ticks();
        self.next_frame = now;
        self.deadline = None;
    }

    /// Measure what the host's time goes into from `clock`'s time on, for
    /// another speed or another place in the program.
    fn cost_anew(&mut self, clock: &Clock) {
        self.cost = HostCost::from(clock.now_ns());
        self.each_now = false;
        self.dropped = None;
        self.more = false;
    }

    pub fn fast_forward(&self) -> bool {
        self.fast_forward
    }

    /// Run each frame `chunk` of emulated time from now on, as fast as the
    /// host can, rather than in step with the wall clock (`--unpaced`).
    /// Deterministic mode still ends each frame at an input tick, so the
    /// run is the same at any speed.
    pub fn set_unpaced(&mut self, chunk: Duration) {
        self.unpaced = Some(chunk);
    }

    /// Change the speed, as from the settings window. The caller sets the
    /// clock's rate (`CpuSpeed::switched_from`).
    pub fn set_speed(&mut self, speed: CpuSpeed) {
        if speed.is_auto() {
            let base = speed.initial_cycles();
            self.auto = self.auto.with(base, self.auto.target_fps());
        }
        if let CpuSpeed::Range(range) = speed {
            self.auto.set_range(range);
        }
        self.speed = speed;
        self.follow = Follow::default();
        self.real_most_hinted = false;
        // What the host's time went into was at the speed before.
        self.cost = HostCost::from(self.cost.until);
        self.each_now = false;
        self.dropped = None;
    }

    /// Change the frame rate `Auto` aims for (`auto_fps`), None for the
    /// display's refresh rate; the search starts over.
    pub fn set_auto_fps(&mut self, fps: Option<u32>) {
        self.auto = self.auto.with(self.auto.base(), fps);
        if let CpuSpeed::Range(range) = self.speed {
            self.auto.set_range(range);
        }
    }

    /// A game starts in a range, or goes on with another renderer or card:
    /// find afresh what the host holds, with nothing left of the limits of
    /// what ran before, and start from `held`, what it held for the game
    /// the last time. The caller sets the clock's rate to what this
    /// returns.
    pub fn start_from(&mut self, held: Option<u32>) -> Option<u32> {
        let CpuSpeed::Range(range) = self.speed else {
            return None;
        };
        self.auto = self.auto.with(range.minimum(), self.auto.target_fps());
        self.auto.set_range(range);
        let speed = range.clamp(held?);
        self.auto.start_from(speed);
        Some(speed)
    }

    /// In a range, the speed this host has held for the game so far, once
    /// it has played for long enough to tell.
    pub fn held_speed(&self) -> Option<u32> {
        self.auto.played.held()
    }

    #[cfg(test)]
    pub(crate) fn played(&mut self) -> &mut crate::speedrange::Played {
        &mut self.auto.played
    }

    /// The game runs badly, in a range whose minimum the host doesn't hold.
    /// Once for each range set and each `start_from`.
    pub fn take_runs_badly(&mut self) -> Option<crate::speedrange::RunsBadly> {
        self.auto.runs_badly.take()
    }

    /// A pacer for `settings`' speed, `auto_fps` and `auto_busy_os`.
    pub fn for_settings(settings: &crate::config::Settings, now: Instant) -> Self {
        let mut pacer = Self::new(settings.cycles, settings.auto_fps, now);
        pacer.set_busy_os(settings.auto_busy_os);
        pacer
    }

    /// Whether `Auto` gives a program that keeps an idling protected-mode
    /// system busy all the host has (`auto_busy_os`).
    pub fn set_busy_os(&mut self, on: bool) {
        self.auto.set_busy_os(on);
    }

    /// Whether the machine's sound is to keep up with the wall clock
    /// through the next batch (`SoundGuard`): at `Auto`, whose speed is the
    /// emulator's to pick, while there is sound to keep going, and in
    /// protected mode. The null output has nobody to hear a gap. A real-
    /// mode program's interrupt handlers may need the speed it has: slower,
    /// one is interrupted by the next until its stack is full.
    pub fn guards_sound(&self, cpu: &crate::cpu::Cpu) -> bool {
        let bus = &cpu.bus;
        self.speed.is_auto()
            && !(self.fast_forward || self.unpaced.is_some() || bus.mixer.unpaced)
            && cpu.pm_latched
            && bus.audio_device.as_ref().is_some_and(|device| device.name() != "null")
            && bus.audio_feed.sounding()
            && self.owed < MOST_OWED
    }

    /// The machine goes on from a state, or at another speed setting: what
    /// `SoundGuard` measured and took before is of another program or speed.
    pub fn forget_held_sound(&mut self, bus: &mut Bus) {
        self.owed = Duration::ZERO;
        bus.audio_feed.held.forget();
    }

    /// Watch the batch that starts at `now`, if it is to be `watched`
    /// (`guards_sound`, with a `soundwatch::Helper` to ask for the looks).
    pub fn watch_sound(&self, bus: &mut Bus, watched: bool, now: Instant) {
        if watched {
            let guard = SoundGuard::new(bus, now, self.auto.least_held());
            bus.audio_feed.looks.begin(guard, now);
        } else {
            bus.audio_feed.held.forget();
        }
    }

    /// The batch is over at `now`: its program goes back to its speed.
    /// Gives the host's time the looks at the sound took, which wasn't the
    /// program's.
    ///
    /// `Auto` doesn't count what the program lost as lag: what a load loses
    /// says nothing of the speed after it, and counted, it set a limit that
    /// kept Grom's level at 105,000 cycles/ms, with 31 frames a second
    /// instead of 59. Nor does it go by the frames of a measurement that
    /// lost much, unless it left out the one before (`autospeed::SLOWED`). A
    /// speed over what the host runs goes on losing time, though, with no
    /// backlog to show it, so past `MOST_OWED` there is no guard, and `Auto`
    /// sees the host fall behind.
    pub fn unwatch_sound(&mut self, bus: &mut Bus, now: Instant) -> Duration {
        let Some((guard, spent)) = bus.audio_feed.looks.end(now, bus.clock.now_ns()) else {
            return Duration::ZERO;
        };
        self.owe(guard.finish(bus, now));
        spent
    }

    /// The last batch's program lost `lost` to `SoundGuard`.
    fn owe(&mut self, lost: Duration) {
        self.owed += lost;
        self.slowed = !lost.is_zero();
    }

    /// `end_frame` for `cpu`'s machine. `Auto` takes its CPU model, whose
    /// clock sets how slow a protected-mode program may go
    /// (`CpuModel::auto_least`) and which the settings window can change,
    /// and whether its system was seen idling (`Cpu::os_idles`, which a
    /// state loaded brings); the machine keeps what `Auto` saw. The
    /// built-in Windows is such a system from the start: its idle loop
    /// halts the processor whenever none of its threads can run, so a
    /// Win32 program that keeps it from halting is at work, even one that
    /// never waits long enough for `Auto` to see the halt. A client of the
    /// emulator's DPMI host has no system under it (`set_dpmi_client`).
    /// `Auto` also counts the DOS programs started and ended
    /// (`set_programs`), and learns how much 32-bit code the real-mode
    /// program runs (`Cpu::code386`). A booted DOS's programs never learn
    /// it: the built-in DOS's EXEC, which starts each program without the
    /// note, doesn't run there, so 386 code that ran once since the boot,
    /// a driver's or a demo's, would count for every program after it.
    pub fn end_cpu_frame(
        &mut self,
        cpu: &mut crate::cpu::Cpu,
        executed: u64,
        exec: Duration,
        overhead: Duration,
    ) -> Option<u32> {
        self.auto.set_protected_least(cpu.model.auto_least());
        self.auto.set_real_most(cpu.model.auto_real_most());
        let old_most = (cpu.dynamic_active() && cpu.old_program()).then_some(REAL_HOST_MOST);
        self.auto.set_old_most(old_most);
        // With `core=dynamic`, `max` is the speed the user asked for.
        let most = old_most.filter(|_| cpu.core == CoreMode::Auto);
        self.max_most = most.unwrap_or(MAX_CYCLES);
        self.auto.set_idles(cpu.os_idles || cpu.bus.win32.active());
        self.auto.set_dpmi_client(cpu.bus.dpmi.active() && !cpu.bus.win32.active());
        self.auto.set_programs(cpu.programs.started + cpu.programs.ended);
        self.auto.set_code386(if cpu.bus.boot.is_none() { cpu.code386 } else { 0 });
        let left = self.leave_out_blocked(cpu, exec);
        // What the idle skip's watching cost (`Observe::take_watched`) is
        // work of the frame's own, as the rest of `overhead` is: counted
        // per instruction, the proofs that come with each timer event would
        // make the host look slower at running code than it is. A frame
        // that ran little but the watched instructions counts as one that
        // hardly ran anything, as a frame of waiting does: it mostly
        // waited, in the passes that were skipped. The time blocked in the
        // host's file reads while watching, where `leave_out_blocked` took
        // it out of `exec` already, doesn't come out of it again.
        let (watched, run, blocked_watching) = cpu.bus.observe.take_watched();
        let watched = if left < exec {
            watched.saturating_sub(blocked_watching)
        } else {
            watched
        };
        let exec = left;
        let watched = watched.min(exec);
        let (executed, exec, overhead) =
            (executed.saturating_sub(run), exec - watched, overhead + watched);
        // The emulated time the built-in GDI's blits took (`Clock::offloaded`)
        // is work the host did in `exec`, in its own code: it runs as many
        // of those counts in that time as of instructions. Left out, the
        // host would look as much slower as the program blits, and a speed
        // it has the time for would never be tried: a game that draws its
        // frames through GDI would leave the host idle the blits' share of
        // the time, at a speed whose blits take longer than the host's.
        //
        // That holds for a program that keeps the processor busy: at a
        // higher speed it draws more frames, and blits in the same share
        // of its work. One that waits between its frames (a movie at its
        // own pace) blits as often at any speed and has time to spare at
        // the speed it runs, so the estimate doesn't hold it back, and its
        // blits say nothing of what a higher speed would bring, which is
        // instructions. Counted in full, the blits of Chaos Overlords'
        // movie, halted 90 % of the time, took the estimate to 2.5 times
        // the speed the host runs the game's next work at, and `Auto` went
        // there when that work began. The blits count in full while the
        // recent frames (about half a second's, as a single frame's would
        // give a movie's frame that decodes and blits) halted none of
        // their counts, not at all once they halted `BLITS_UNTIL_HALTED`
        // of them, and in proportion between. A Win32 thread's spin handed
        // over to one that works isn't halted (`waited`): the blits of a
        // movie decoder whose main thread spins meanwhile follow the speed.
        let clock = &cpu.bus.clock;
        let offloaded = clock.offloaded.saturating_sub(self.offloaded);
        // Time charged for a period PC's own work (`Bus::stall_charged`):
        // its processor was busy then, so the counts are run, as
        // `autospeed`'s busy share has them, but the host ran none of them,
        // so they are neither a wait nor `executed`.
        let charged = cpu.bus.charged.saturating_sub(self.charged);
        let ran = clock.icount.saturating_sub(self.icount);
        let idle = clock.idle.saturating_sub(self.idle).min(ran);
        let handed = clock.handed_over.saturating_sub(self.handed_over).min(idle);
        // The counts that passed with the processor stalled rather than
        // halted (`HostSample::waited`): a device holding the bus, or a
        // 3dfx card's full FIFO behind a swap that waits for the retrace.
        // The blits among them are the host's work, and count as run below
        // as far as `share` lets them. The time a program let pass by
        // saying it is idle (`Bus::yielded`) is a wait as a halt is: a
        // menu that releases its time slice while it waits for a key would
        // otherwise promise `MOST_PER_RUN` times what the host runs, for
        // the work that comes after it.
        let stalled = clock.stalled.saturating_sub(self.stalled);
        let yielded = cpu.bus.yielded.saturating_sub(self.yielded);
        self.waited = stalled
            .saturating_sub(offloaded)
            .saturating_sub(yielded)
            .saturating_sub(charged)
            .min(ran - idle);
        self.sync_counts(&cpu.bus);
        self.recent_ran = self.recent_ran * BUSY_DECAY + ran as f64;
        self.recent_idle = self.recent_idle * BUSY_DECAY + idle as f64;
        self.recent_handed = self.recent_handed * BUSY_DECAY + handed as f64;
        let halted = if self.recent_ran > 0.0 {
            waited(self.recent_ran, self.recent_idle, self.recent_handed) / self.recent_ran
        } else {
            1.0
        };
        let share = (1.0 - halted / BLITS_UNTIL_HALTED).clamp(0.0, 1.0);
        let executed = executed + (offloaded as f64 * share) as u64;
        // The host's time in the built-in Windows' functions is in `exec`
        // too, and goes the same way at `max`: a program that keeps the
        // processor busy calls them more often the faster it runs, so it
        // counts as the instructions' time, but one that waits between its
        // frames calls them as often at any speed, so it is the frame's
        // own work (`overhead`), in the same proportion as the blits.
        // Charged to the few instructions a waiting program runs, the
        // decoding and the blits to the 3dfx card of Omikron's movies on a
        // Voodoo2 machine took the speed to 3,300 to 5,000 cycles/ms, at
        // which the game's copy of each picture took about 10 ms of the 33
        // between them, and Escape freed the surface in the middle of one.
        // A busy program's loop of calls (#1052's) still counts per
        // instruction. Only `max` has the functions timed, from the frame
        // after it is set.
        let timing = matches!(self.speed, CpuSpeed::Max).then_some(Duration::ZERO);
        let service = std::mem::replace(&mut cpu.bus.service_time, timing).unwrap_or_default();
        let (exec, overhead) = match self.speed {
            CpuSpeed::Max => {
                let own = service.min(exec).mul_f64(1.0 - share);
                (exec - own, overhead + own)
            }
            _ => (exec, overhead),
        };
        let next = self.end_frame(&cpu.bus, cpu.pm_latched, executed, exec, overhead);
        cpu.bus.max_counts = self.max_counts;
        self.hint_real_most(cpu, next);
        cpu.os_idles = self.auto.idles();
        // What a device may go back to in the middle of the next frame
        // (`Bus::end_work_boost`): only a speed `Auto` set.
        cpu.bus.activity.work_return = match self.speed {
            CpuSpeed::Auto(_) | CpuSpeed::Range(_) => self.auto.work_return(),
            _ => None,
        };
        cpu.bus.activity.fresh_lags = self.auto.fresh_lags();
        cpu.bus.activity.limits = self.auto.limit_counts();
        next
    }

    /// At `Auto`, the frame's instruction time `exec` without the host's
    /// time blocked in its own file reads and opens (`hostio`), where that
    /// was `HOST_BLOCKED_LEAST` or more. A read of a file the host doesn't
    /// have in its cache can take seconds, inside the frame of the
    /// instruction that called for it. Counted in, it says the host ran
    /// the instructions that much slower: with The Sims 2's files not in
    /// the host's cache (a spinning disk), the frames of its lot's load,
    /// which reads them through `ReadFile`, took the estimate from 352,000
    /// to 8,316 and the speed to 20,000, where most of the load stayed
    /// (#3292). The time is the disk's, as it is on a real PC, whose
    /// processor is no slower while the program waits for its data.
    ///
    /// The time isn't lag either (`blocked`): the frame's lag leaves it
    /// out, and a backlog past `MAX_LAG` that the next batch drops doesn't
    /// count it as lost, so a step up's watch doesn't take it for a host
    /// that can't keep up. The wall clock stays where it is: as on a real
    /// PC, whose timer goes on while the program waits for the disk, the
    /// next batch catches the time up, or drops it with the rest of a
    /// backlog past `MAX_LAG`. Moved on by it instead, the emulated time
    /// would fall behind the wall clock by each wait for good, and a
    /// program streaming its sound from files the host reads from its disk
    /// would play slow and run its sound out. The frames and time left out
    /// are counted in `Bus::host_blocked`.
    fn leave_out_blocked(&mut self, cpu: &mut crate::cpu::Cpu, exec: Duration) -> Duration {
        let blocked = crate::hostio::take();
        // At `max` such a frame counts in full, but says nothing of the
        // host's speed that would call for more than a tenth (`Follow`).
        self.sample.blocked |= blocked >= HOST_BLOCKED_LEAST;
        if !self.speed.is_auto() || blocked < HOST_BLOCKED_LEAST {
            return exec;
        }
        let kept = blocked.min(exec);
        if self.wall_paced || self.ranged() {
            self.blocked += kept;
        }
        cpu.bus.host_blocked.frames += 1;
        cpu.bus.host_blocked.time += kept;
        exec - kept
    }

    /// Say once in the log, for each speed set, that a fixed or `max`
    /// speed runs real-mode code faster than the CPU model ran
    /// (`CpuModel::auto_real_most`). `cycles=auto` keeps a real-mode
    /// program's frames within that, as a game that counts the timer ticks
    /// a pass of its main loop takes can count none past it and fail
    /// (Ultimate Domain divides by the count, #1813). A fixed speed and
    /// `max` are the user's choice and stay as they are.
    fn hint_real_most(&mut self, cpu: &mut crate::cpu::Cpu, next: Option<u32>) {
        if self.real_most_hinted || cpu.pm_latched || self.speed.is_auto() {
            return;
        }
        let Some(most) = cpu.model.auto_real_most() else {
            return;
        };
        let speed = next.unwrap_or_else(|| cpu.bus.clock.cycles_per_ms());
        if speed <= most {
            return;
        }
        self.real_most_hinted = true;
        let setting = match self.speed {
            CpuSpeed::Max => "max".to_string(),
            _ => speed.to_string(),
        };
        cpu.bus.log_string(&format!(
            "[SPEED] cycles={setting} runs real-mode code at {speed} instructions per ms,              more than the {most} cycles=auto gives a {}: a game that times its main              loop by the timer may fail at this speed",
            cpu.model.describe()
        ));
    }

    /// The instruction count the next batch should run to, so emulated time
    /// catches up with the wall clock at `now`. If emulation fell too far
    /// behind (slow host, debugger pause), the backlog is dropped and only
    /// one frame's worth is scheduled.
    pub fn batch_end(&mut self, clock: &Clock, now: Instant) -> u64 {
        self.wall_paced = true;
        self.deadline = None;
        self.period = FRAME;
        let blocked = std::mem::take(&mut self.blocked);
        let emulated = clock.now_ticks();
        if let Some(chunk) = self.unpaced {
            // In nanoseconds, as `Deterministic::frame_end` rounds: a chunk
            // in PIT ticks falls a fraction of a tick short, and a frame of
            // 10 ms would round back to now and run nothing. Saturating, so
            // a chunk too long for a u64 of nanoseconds runs on rather than
            // wrapping to a time before now.
            let chunk_ns = u64::try_from(chunk.as_nanos()).unwrap_or(u64::MAX);
            return clock.icount_at_ns(clock.now_ns().saturating_add(chunk_ns));
        }
        if self.fast_forward {
            return clock.icount_at(emulated + duration_to_ticks(FRAME) * FAST_FORWARD_FRAMES as u64);
        }
        let wall =
            self.anchor_ticks + duration_to_ticks(now.saturating_duration_since(self.anchor_wall));
        self.more = false;
        let target = if wall > emulated + duration_to_ticks(MAX_LAG) {
            self.drops(wall - emulated, now);
            self.anchor_wall = now;
            self.anchor_ticks = emulated + duration_to_ticks(FRAME);
            self.lose(wall - self.anchor_ticks, blocked);
            self.anchor_ticks
        } else {
            let most = self
                .each_batch()
                .map(|most| emulated + duration_to_ticks(most));
            self.more = most.is_some_and(|most| most < wall);
            most.unwrap_or(wall).min(wall).max(emulated)
        };
        clock.icount_at(target)
    }

    /// Like `batch_end`, but on to where the display (`refresh`'s) next
    /// starts a picture after the wall clock, past the vertical retrace that
    /// latched its Start Address, noting when that is due on the wall
    /// clock, which `wait_to_present` waits for: a frame shown for each
    /// retrace, a display with a variable refresh rate refreshes at the
    /// emulated one, 70 Hz or whatever the CRTC's registers make it, rather
    /// than the host's frames'. Ending at the picture's start rather than
    /// the retrace's lets the frame have what programs set during the
    /// retrace for it, such as Jazz Jackrabbit's pixel panning, which goes
    /// with the Start Address it set before. A host that falls behind skips
    /// retraces rather than slowing the machine down.
    pub fn retrace_batch_end(&mut self, clock: &Clock, refresh: &CrtTiming, now: Instant) -> u64 {
        self.wall_paced = true;
        if self.fast_forward {
            return self.batch_end(clock, now);
        }
        let blocked = std::mem::take(&mut self.blocked);
        let emulated = clock.now_ticks();
        let mut wall =
            self.anchor_ticks + duration_to_ticks(now.saturating_duration_since(self.anchor_wall));
        if wall > emulated + duration_to_ticks(MAX_LAG) {
            self.lose(wall - emulated, blocked);
            self.anchor_wall = now;
            self.anchor_ticks = emulated;
            wall = emulated;
        }
        // The picture's start in the display's nanoseconds, which count
        // from where the clock's ticks do.
        let from_ns = clock.now_ns() + ticks_to_duration(wall.saturating_sub(emulated)).as_nanos() as u64;
        let display_ns = refresh.next_display(from_ns) + RETRACE_MARGIN_NS;
        let ahead = (((display_ns - clock.now_ns()) as u128 * PIT_HZ as u128).div_ceil(1_000_000_000)) as u64;
        let target = emulated + ahead;
        self.deadline = Some((self.anchor_wall + ticks_to_duration(target - self.anchor_ticks), target));
        self.period = Duration::from_nanos(refresh.frame_ns());
        clock.icount_at(target)
    }

    /// Emulated time fell `ticks` behind the wall clock, and the backlog is
    /// dropped: lost, unless the machine was paused until now or the
    /// frontend stopped (`GAP`), but for the time the last frame spent
    /// blocked in the host's file reads (`Pacer::blocked`).
    fn lose(&mut self, ticks: u64, blocked: Duration) {
        let backlog = ticks_to_duration(ticks);
        if self.ran && backlog < GAP {
            self.lost_ns += backlog.saturating_sub(blocked).as_nanos() as u64;
        }
    }

    /// The emulated time dropped behind the wall clock so far, stalls and
    /// lag alike: `Auto` goes by the lag only (`Backlog::frame`).
    pub fn lost(&self) -> Duration {
        Duration::from_nanos(self.lost_ns)
    }

    /// Wait for the frame's deadline (`retrace_batch_end`), if the batch
    /// got to it, so it is shown then. Returns how long it waited, which
    /// isn't the emulator's work.
    pub fn wait_to_present(&mut self, clock: &Clock) -> Duration {
        let start = Instant::now();
        if let Some((at, ticks)) = self.deadline.take()
            && clock.now_ticks() >= ticks
        {
            sleep_until(at);
            self.next_frame = at;
            self.presented = true;
        }
        start.elapsed()
    }

    /// Frame bookkeeping after a batch, on `bus` as it is after it. At max,
    /// retune the speed so that executing the instructions of one frame's
    /// worth of counts, those that didn't pass stalled (`waited`, which
    /// `end_cpu_frame` passes on), plus the rest of the frame's work
    /// (`overhead`) fits into `MAX_BUSY_SHARE` of a frame. At auto, the
    /// speed the running program needs (`AutoSpeed`), which each
    /// measurement keeps to what the host's estimate and the emulated time
    /// it dropped allow; `protected` says whether it switched to protected
    /// mode (`Cpu::pm_latched`), and a program starting or ending starts
    /// the search over. `executed` counts only instructions that actually
    /// ran, not ones skipped while waiting for an interrupt.
    /// Returns the new speed if it changed.
    pub fn end_frame(
        &mut self,
        bus: &Bus,
        protected: bool,
        executed: u64,
        exec: Duration,
        overhead: Duration,
    ) -> Option<u32> {
        let current = bus.clock.cycles_per_ms();
        let ns = bus.clock.now_ns();
        self.ran = ns > self.last_ns;
        self.last_ns = ns;
        self.took = exec + overhead;
        let frame_ns = self.period.as_nanos() as f64;
        let waited = std::mem::take(&mut self.waited);
        // A batch slowed down leaves a fifth of its time over by itself
        // (`soundguard::SHARE`), which is no time the host has to spare at
        // the program's speed.
        if !std::mem::take(&mut self.slowed) {
            self.owed = self.owed.saturating_sub(self.period.saturating_sub(exec + overhead));
        }
        let ideal_of = |ns_per_instr: f64, overhead_ns: f64, per_run: f64| {
            let budget_ns = (frame_ns * MAX_BUSY_SHARE - overhead_ns).max(frame_ns * 0.1);
            budget_ns / ns_per_instr / (frame_ns / 1_000_000.0) * per_run
        };
        // At auto, a frame of a stall stays out of the samples
        // (`HostEstimate::outlier`).
        let frame_ideal = (executed >= SAMPLE_INSTRUCTIONS).then(|| {
            ideal_of(
                exec.as_nanos() as f64 / executed as f64,
                overhead.as_nanos() as f64,
                counts_per_run(executed, waited),
            )
        });
        let outlier = self.speed.is_auto()
            && frame_ideal.is_some_and(|ideal| self.host.outlier(ideal));
        // Whether a measurement that this frame completes is its alone,
        // right after the one before.
        let alone = self.sample.frames == 0 && !self.sample.skipped;
        let blocked = self.sample.blocked;
        let most = self.follow.most_frames(current as f64, self.max_most as f64);
        let ideal = if outlier {
            None
        } else {
            self.sample.add(executed, waited, exec, overhead, most).map(
                |(ns_per_instr, overhead_ns, per_run)| ideal_of(ns_per_instr, overhead_ns, per_run),
            )
        };
        match self.speed {
            CpuSpeed::Fixed(_) => None,
            CpuSpeed::Max => {
                let next = match ideal {
                    Some(ideal) if blocked => {
                        // The next one far below the speed is the first.
                        self.follow.short = false;
                        gradual(ideal, current as f64)
                    }
                    // No lower than frames can be timed at.
                    Some(ideal) => {
                        let ideal = ideal.max(self.least_timed() as f64);
                        let fell = self.follow.fell;
                        let next = self.follow.next(ideal, current as f64, alone);
                        self.max_counts.falls += u64::from(self.follow.fell && !fell);
                        next
                    }
                    // A frame that ran something (not one paused in the
                    // settings window), too little for a measurement to
                    // take it, at a speed too low for a frame to have
                    // room for that: nothing would measure the host again,
                    // and a speed that a busy host pushed down this far
                    // would stay. Go up until frames can be timed. Frames
                    // a measurement took and is still adding up don't
                    // count: the measurement decides.
                    None if (1..SAMPLE_INSTRUCTIONS).contains(&executed)
                        && current < self.least_timed() =>
                    {
                        current as f64 * 1.1
                    }
                    None if current > self.max_most => current as f64,
                    None => return None,
                };
                let next = (next as u32).clamp(MIN_CYCLES, self.max_most);
                (next != current).then_some(next)
            }
            CpuSpeed::Auto(_) | CpuSpeed::Range(_) => {
                if let Some(ideal) = ideal {
                    self.host.add(ideal, current);
                }
                self.cap_boost(frame_ideal, current);
                // No lower than frames can be timed at, or a busy host could
                // cap the speed where nothing measures it again (with a base
                // speed below that, as `auto 300` has in real mode).
                let least = self.least_timed();
                let host_max = self
                    .host
                    .max
                    .map_or(MAX_CYCLES, |max| (max as u32).clamp(least, MAX_CYCLES));
                if protected != self.protected {
                    self.protected = protected;
                    // A program switched to protected mode: the search
                    // starts over. The protected-mode program ended (or
                    // the machine rebooted): whatever runs next starts
                    // from the real-mode speed, with no idle loop seen.
                    // A range is the game's in both modes, and the host
                    // the same: it measures afresh and keeps its speed,
                    // but for a load's (`AutoSpeed::update`).
                    if matches!(self.speed, CpuSpeed::Range(_)) {
                        self.auto.start_over();
                    } else if protected {
                        self.auto.reset();
                    } else {
                        self.auto.left_protected_mode();
                        let base = self.auto.base();
                        return (base != current).then_some(base);
                    }
                }
                // Fast forwarding, the host's time says nothing of the
                // program's needs.
                if self.fast_forward {
                    return None;
                }
                if self.knows_lag() {
                    self.untold = 0;
                    let behind_ns = self.behind(bus).as_nanos() as u64;
                    // A frame of a paused machine (the debugger, the
                    // settings window, a rewind) runs nothing and falls
                    // behind the wall clock by the pause: no batch_end
                    // moves the anchor until it resumes.
                    if self.ran {
                        let lag = self.backlog.frame(behind_ns, self.lost_ns, current);
                        let cut = self.auto.falling_behind(bus, lag);
                        // A frontend tells of the frames before this one.
                        // The program's next batch runs for as long as this
                        // one took, and waits for a frame's time to pass: it
                        // is late by what is over that.
                        let took = self.took.as_nanos() as u64;
                        let (behind_ns, late_ns) = match self.told {
                            Some(_) => {
                                let owes = self.owes.as_nanos() as u64;
                                (owes + took, owes)
                            }
                            None => {
                                let frame = self.period.as_nanos() as u64;
                                (behind_ns, behind_ns.saturating_sub(frame))
                            }
                        };
                        let start = self.auto.start_too_fast(
                            bus,
                            protected,
                            behind_ns,
                            late_ns + self.lost_ns,
                            took,
                            host_max,
                        );
                        if let Some(cut) = start.or(cut) {
                            return Some(cut);
                        }
                    }
                    let lag_ns = self.backlog.lag_ns();
                    return self.auto.update(bus, protected, host_max, lag_ns);
                }
                let next = self
                    .auto
                    .update(bus, protected, host_max, self.backlog.lag_ns());
                // The sound buffer says nothing of a paused machine, nor of
                // the first frame after a pause or a loaded state. The speed
                // in a range may be over the estimate: it kept up with it.
                if matches!(self.speed, CpuSpeed::Range(_)) {
                    self.untold = self.untold.saturating_add(u32::from(self.ran));
                    if !self.ran || self.untold <= UNTOLD {
                        return next;
                    }
                }
                // Nothing tells that the host fell behind, but for its
                // estimate: a heavier scene than it keeps up with at this
                // speed.
                let host_max = match self.speed {
                    CpuSpeed::Range(range) => host_max.max(range.minimum()),
                    _ => host_max,
                };
                match next.unwrap_or(current) {
                    speed if speed > host_max && current > host_max => Some(host_max),
                    speed => (speed != current).then_some(speed),
                }
            }
        }
    }

    /// The frontend that paces the machine says how far `late` it is, None
    /// where it can't tell, and how much time it has `lost` in all. In a
    /// range, that is the backlog of a machine that runs by the wall clock.
    /// `owes` is what late frames add up to, also while that does no harm.
    /// What it lost before the range was set isn't the range's.
    ///
    /// Plain `auto` goes by the estimate alone. Its search judges a speed by
    /// the pictures it brings, and without the estimate after each frame, it
    /// kept fewer of them in Doom and Realms of Chaos on an RG35XX Pro.
    pub fn set_frontend_lag(&mut self, late: Option<Duration>, owes: Duration, lost: Duration) {
        let ranged = self.ranged();
        let more = lost.saturating_sub(std::mem::replace(&mut self.told_lost, lost));
        self.told = late.filter(|_| ranged);
        if ranged {
            self.owes = owes;
            self.lost_ns += more.as_nanos() as u64;
        }
    }

    /// Take the time that the last frame spent blocked in the host's file
    /// reads (`leave_out_blocked`). For a frontend that paces the machine:
    /// the time between its frames has it too, and it isn't lateness.
    pub fn take_blocked(&mut self) -> Duration {
        std::mem::take(&mut self.blocked)
    }

    /// Whether `behind` says how far behind the machine is.
    fn knows_lag(&self) -> bool {
        self.wall_paced || (self.told.is_some() && self.ranged())
    }

    fn ranged(&self) -> bool {
        matches!(self.speed, CpuSpeed::Range(_))
    }

    /// How far the emulated time is behind the wall clock now: what the
    /// next batch runs to catch up, as `batch_end` reckons it, but for the
    /// time the frame spent blocked in the host's file reads (`blocked`).
    fn behind(&self, bus: &Bus) -> Duration {
        // With the frame's own time, which the wall clock has below too.
        if let Some(late) = self.told {
            return late + self.took;
        }
        let since = Instant::now().saturating_duration_since(self.anchor_wall);
        let wall = self.anchor_ticks + duration_to_ticks(since);
        ticks_to_duration(wall.saturating_sub(bus.clock.now_ticks())).saturating_sub(self.blocked)
    }

    /// The least speed whose frames have room for `TIMED_HEADROOM` times
    /// the instructions a measurement of the host takes
    /// (`SAMPLE_INSTRUCTIONS`): about 1,200 instructions per ms at 60
    /// frames a second. Below it, frames would hardly ever be timed.
    fn least_timed(&self) -> u32 {
        let frame_ms = self.period.as_secs_f64() * 1000.0;
        let least = (SAMPLE_INSTRUCTIONS as f64 * TIMED_HEADROOM / frame_ms).ceil();
        (least as u32).clamp(MIN_CYCLES, MAX_CYCLES)
    }

    /// While the program gets all the host has (`AutoSpeed::flat_out`),
    /// its speed is the host's estimate and follows it down
    /// (`AutoSpeed::update`), with no room above what the host runs. The
    /// estimate leaves out up to `STALL_FRAMES` slow frames in a row as a
    /// stall's (`HostEstimate::outlier`), and each of those runs as many
    /// times slower than real time as the frame is slower than the
    /// estimate. Zanzarah's intro movie starts right after a load the
    /// estimate was taken on, at 1,074,449, with frames of 250 ms: eight
    /// of them were two seconds of a frozen movie (#1223).
    ///
    /// So from the `TRY_BEHIND_FRAMES`th such frame in a row, as many late
    /// frames as end a step up (`AutoSpeed::falling_behind`), a cap brings
    /// the speed half the way down to that frame's (`HOST_FALL`). From then
    /// on, two frames in a row short of the speed (`HOST_SHORT`) move it
    /// half the way down to the second, as two such samples move the
    /// estimate: one alone may be a present or a shader compiled, which
    /// says nothing of the program's work (`HostEstimate::add`). The
    /// frames are the emulator's, which run whether the program presents
    /// or not, so a load without frames of its own is watched the same way.
    ///
    /// The cap is the boost's (`AutoSpeed::boost_cap`): the next
    /// measurement decides from the estimate and drops it. The estimate
    /// stays as the stall rule keeps it: a load's stall of three frames or
    /// more (a disc read, a shader compiled) says nothing of the host's
    /// speed at what the program does after the load, and an estimate, or
    /// a measurement, taken down by it would start that from too low a
    /// speed.
    fn cap_boost(&mut self, frame_ideal: Option<f64>, current: u32) {
        if !self.auto.flat_out() {
            self.boost_short = false;
            return;
        }
        let Some(ideal) = frame_ideal else {
            return;
        };
        let short = ideal < current as f64 * HOST_SHORT;
        let was_short = std::mem::replace(&mut self.boost_short, short);
        let run = self.host.outliers;
        let from = match self.auto.boost_cap() {
            Some(cap) if short && was_short => cap,
            None if run >= crate::autospeed::TRY_BEHIND_FRAMES => current as f64,
            _ => return,
        };
        if ideal < from {
            // No lower than frames can be timed at (see `end_frame`).
            let cap = (from + (ideal - from) * HOST_FALL).max(self.least_timed() as f64);
            self.auto.cap_boost(cap);
            if crate::autospeed::trace() {
                eprintln!(
                    "[auto] boost capped at {cap:.0}: a frame at {ideal:.0}, {run} stalled \
                     in a row (estimate {:.0})",
                    self.host.max.unwrap_or(0.0)
                );
            }
        }
    }

    /// Sleep until the next video frame is due; fast forwarding, or once
    /// the frame was shown at its deadline (`wait_to_present`), not at all.
    ///
    /// Unpaced, a frame that ran the machine doesn't wait either. A frame
    /// of a machine that is `waiting` (paused, in the settings window,
    /// being rewound) waits a frame through `idle`, as a paced one would:
    /// not waiting, it kept a host processor busy for as long as the
    /// machine stayed paused, and stepped through a rewind at the host's
    /// pace. `idle` may end the wait early; the front end's ends it at the
    /// debug server's next request, since a script that stops the machine
    /// often would otherwise wait a frame for each request.
    pub fn wait_for_next_frame(&mut self, waiting: bool, idle: impl FnOnce(Duration)) {
        if std::mem::take(&mut self.presented) {
            return;
        }
        if self.unpaced.is_some() {
            if waiting {
                idle(FRAME);
            }
            self.next_frame = Instant::now();
            return;
        }
        if self.fast_forward {
            self.next_frame = Instant::now();
            return;
        }
        let wait = self.until_next_frame(Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }

    /// How long after `now` the next video frame is due: at once while the
    /// last batch left a part of the backlog (`batch_end`).
    fn until_next_frame(&mut self, now: Instant) -> Duration {
        if std::mem::take(&mut self.more) {
            self.next_frame = now;
            return Duration::ZERO;
        }
        self.next_frame += FRAME;
        if now.saturating_duration_since(self.next_frame) > FRAME {
            // Too far behind to catch up; start counting from now.
            self.next_frame = now;
        }
        self.next_frame.saturating_duration_since(now)
    }
}

/// Stalls of the host made on purpose, to test how `Auto` takes them:
/// `RUST_DOS_TEST_STALL` lists them as `AT_MS:LENGTH_MS`, separated by
/// commas, and the frame that first runs past each emulated time sleeps
/// for that long while its instructions run, as a read of a file the host
/// doesn't have in its cache does. The variable is read once; without it,
/// no frame sleeps. Returns the stall due by `now_ns`, if one is.
pub fn test_stall(now_ns: u64) -> Option<Duration> {
    use std::sync::{Mutex, OnceLock};
    /// The stalls not yet made, as (emulated ms, length in ms).
    type Stalls = Mutex<Vec<(u64, u64)>>;
    static STALLS: OnceLock<Option<Stalls>> = OnceLock::new();
    let stalls = STALLS.get_or_init(|| {
        let text = std::env::var("RUST_DOS_TEST_STALL").ok()?;
        let mut stalls: Vec<(u64, u64)> = text
            .split(',')
            .filter_map(|stall| {
                let (at, length) = stall.trim().split_once(':')?;
                Some((at.trim().parse().ok()?, length.trim().parse().ok()?))
            })
            .collect();
        // The latest first, so the next due is the last.
        stalls.sort_unstable_by(|a, b| b.cmp(a));
        Some(Mutex::new(stalls))
    });
    let mut stalls = stalls.as_ref()?.lock().ok()?;
    let &(at_ms, length_ms) = stalls.last()?;
    if now_ns < at_ms.saturating_mul(1_000_000) {
        return None;
    }
    stalls.pop();
    Some(Duration::from_millis(length_ms))
}

/// What `max` did with the host's measurements since start, for the debug
/// server.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MaxCounts {
    /// The times the speed went straight down (`Follow`).
    pub falls: u64,
}

/// Below this share of the speed, a measurement of the host is more than
/// the scatter of a program's frames: a breakdown or a hiccup. So is a
/// speed below this share of what the measurement asks for (`Follow`).
const FAR_SHORT: f64 = 0.7;
/// The most frames a measurement adds up right after `max` went straight
/// down (`Follow`). Two stalls of half a second leave a fortieth of the
/// speed, at which it takes half a second to add up `HOST_SAMPLE`, and two
/// seconds where `max_most` held the speed at a quarter of what the host
/// has. In a scene that is still hard, one or two frames are most often
/// enough. A clock that counts in milliseconds can see no time pass in this
/// few: the host is then as fast as before.
const FELL_FRAMES: u32 = 4;
/// The measurements after a quick way back of `max` in which a fall says
/// that it came too soon (`Follow`). Chosen: two seconds, where each frame
/// is a measurement.
const BACK_WATCH: u32 = 120;
/// The most such falls in a row that count: 64 measurements in a row
/// before the speed doubles, in which a tenth at a time makes up any fall.
const MOST_FAILED: u32 = 5;

/// The speed `max` goes to from `current` where the host's measurement
/// asks for `ideal`: by at most a tenth.
fn gradual(ideal: f64, current: f64) -> f64 {
    ideal.clamp(current * 0.9, current * 1.1)
}

/// Takes `max` from its speed to what the host's measurements ask for, by
/// at most a tenth at a time, so that one unusual frame can't swing the
/// speed.
///
/// A program that all at once gets much harder for the host needs more than
/// that. In World Hockey '95 the host goes from 1.5 million instructions a
/// ms to 180,000 within a frame. A tenth at a time took 20 frames to get
/// there, each of them up to nine times as long as it should be, and the
/// sound ran dry (#5545). So the second measurement in a row that is far
/// below the speed takes it there at once. One such measurement alone is
/// most often a hiccup of the host, and lowers the speed by a tenth.
///
/// The second has to be a single frame's, right after the first. One that
/// adds up several (`HostSample`) had quick frames before the slow one, as
/// in a program that waits for most of each frame. Two hiccups there can be
/// a second apart, with no measurement between them. A program that waits
/// for the player runs too little in most frames for a measurement to take
/// them at all, and two clicks that each open a window can be a minute
/// apart.
///
/// A measurement with time blocked in the host's file reads isn't taken
/// for either of them (`Pacer::leave_out_blocked`): that is the disk's
/// time. It moves the speed by a tenth.
///
/// A third in a row, taken at the speed the host just managed, is most
/// often time that doesn't go with the instructions: frames that each stall
/// for 100 ms do so at any speed. Following each of them, four would take
/// the speed to a 450th, where frames are so short that it takes hundreds
/// of them to measure the host again (`HOST_SAMPLE`). So the speed goes on
/// from there by a tenth at a time.
///
/// The way back to the speed before is quick too: from the second
/// measurement in a row that asks for far more, the speed up to doubles
/// each time. One alone can be a light frame in the hard scene, and the
/// frames after it would each take up to twice their time. The speed
/// before stays known however long the scene lasts.
///
/// Work that turns from light to hard every few frames would take the
/// speed up and straight down again each time, with two frames that take
/// far too long at every turn. So where the speed falls soon after a quick
/// way back (`BACK_WATCH`), the speed next doubles only after twice as many
/// measurements in a row, up to `MOST_FAILED` times.
///
/// Where the first measurement after the fall that isn't far below the
/// speed adds up several frames and asks for most of the speed that the
/// fall came from, stalls took it down, however many, and it goes back
/// there at once. That can be well under the speed before, where the stalls
/// come in a scene that is hard already. The frames of a scene that just
/// got hard ask for no more than the speed they run at. Four frames are
/// enough for that measurement (`FELL_FRAMES`), and for those on the way
/// back after it, but where a quick way back just failed: they can be the
/// light ones between two hard ones.
#[derive(Default)]
struct Follow {
    /// The last measurement was far below the speed.
    short: bool,
    /// The speed went straight down since the last measurement that wasn't.
    fell: bool,
    /// The measurements in a row, the last one included, that were far
    /// above the speed.
    over: u32,
    /// The speed before the breakdown, until the speed is back there. 0
    /// for none.
    before: f64,
    /// The speed that the last measurements far below it in a row began at.
    from: f64,
    /// The measurements left in which a fall says that the speed came back
    /// for a light stretch of the hard scene.
    watch: u32,
    /// The falls in a row that came while it was watched.
    failed: u32,
}

impl Follow {
    /// How many frames a measurement adds up at most, at the speed
    /// `current`, which goes no higher than `cap`.
    fn most_frames(&mut self, current: f64, cap: f64) -> u32 {
        self.before = self.before.min(cap);
        let on_its_way = self.over > 0 && self.failed == 0 && current < self.before;
        if self.fell || on_its_way {
            FELL_FRAMES
        } else {
            u32::MAX
        }
    }

    /// The speed after `current` where the host's measurement asks for
    /// `ideal`. `alone` says that it is one frame's, right after the
    /// measurement before.
    fn next(&mut self, ideal: f64, current: f64, alone: bool) -> f64 {
        let gradual = gradual(ideal, current);
        self.watch = self.watch.saturating_sub(1);
        self.over = if current < ideal * FAR_SHORT {
            self.over.saturating_add(1)
        } else {
            0
        };
        if ideal < current * FAR_SHORT {
            let falls = self.short && alone && !self.fell;
            if falls {
                self.failed = if self.watch > 0 {
                    (self.failed + 1).min(MOST_FAILED)
                } else {
                    0
                };
            }
            self.from = if self.short {
                self.from.max(current)
            } else {
                current
            };
            self.short = true;
            self.fell |= falls;
            self.before = self.before.max(current);
            return if falls { ideal } else { gradual };
        }
        self.short = false;
        let fell = std::mem::take(&mut self.fell);
        let stalled = fell && !alone && ideal > self.from * FAR_SHORT;
        let next = if stalled {
            self.watch = BACK_WATCH;
            ideal.min(self.from)
        } else if self.over >= 2 << self.failed && self.before > current {
            self.watch = BACK_WATCH;
            ideal.min(self.before).min(current * 2.0)
        } else {
            gradual
        };
        if next >= self.before * 0.9 {
            self.before = 0.0;
        }
        next
    }
}

/// Frames summed up until their instructions took long enough to time
/// (`HOST_SAMPLE`), or there are as many as one adds up at most.
#[derive(Default)]
struct HostSample {
    executed: u64,
    waited: u64,
    exec: Duration,
    overhead: Duration,
    frames: u32,
    /// A frame that hardly ran anything came since the last measurement.
    skipped: bool,
    /// One spent `HOST_BLOCKED_LEAST` or more in the host's file reads.
    blocked: bool,
}

impl HostSample {
    /// Add a frame that ran `executed` instructions in `exec`, with
    /// `overhead` of other work, and stalled `waited` counts. Once there
    /// are enough, the nanoseconds an instruction took, a frame's other
    /// work and the counts of the speed per instruction run
    /// (`counts_per_run`), and start over: also with `most` frames, whose
    /// instructions may then have taken no time that the host's clock saw.
    /// Frames that hardly ran anything (waiting for an interrupt) don't
    /// count.
    ///
    /// The speed counts the stalls too, which take emulated time and none
    /// of the host's: a 3dfx game whose FIFO fills behind a swap waits for
    /// the retrace, and a port access waits out the bus. As instructions
    /// alone, the host's speed would be short of the speed it keeps up
    /// with by their share. Carmageddon II's race spends 37% of its counts
    /// waiting so at 226,000 and 30 frames a second, where the host ran
    /// its instructions in half of each frame: taken as the speed, its
    /// estimate held the speed there, under the 300,000 at which a frame
    /// of the race fits in a retrace and it draws 60 a second (#3801).
    fn add(
        &mut self,
        executed: u64,
        waited: u64,
        exec: Duration,
        overhead: Duration,
        most: u32,
    ) -> Option<(f64, f64, f64)> {
        if executed < SAMPLE_INSTRUCTIONS {
            self.skipped = true;
            return None;
        }
        self.executed += executed;
        self.waited += waited;
        self.exec += exec;
        self.overhead += overhead;
        self.frames += 1;
        if self.exec < HOST_SAMPLE && self.frames < most {
            return None;
        }
        let sample = std::mem::take(self);
        Some((
            sample.exec.as_nanos() as f64 / sample.executed as f64,
            sample.overhead.as_nanos() as f64 / sample.frames as f64,
            counts_per_run(sample.executed, sample.waited),
        ))
    }
}

/// The counts of the speed per instruction run, of `executed` instructions
/// run and `waited` counts stalled (`HostSample::add`), up to
/// `MOST_PER_RUN`.
fn counts_per_run(executed: u64, waited: u64) -> f64 {
    ((executed + waited) as f64 / executed.max(1) as f64).min(MOST_PER_RUN)
}

/// The most `counts_per_run` gives. A stall's share changes with the
/// speed: a game that waits for the retrace after each frame waits less
/// once its frames fit in fewer retraces, and at the speed its stalls
/// promise, the host can fall behind. Then, at `auto`, the limits of a
/// host that fell behind hold the speed (`AutoSpeed::decide`). At `max`,
/// which has no such limits, the next sample measures the stalls at the
/// speed it went to, and the speed moves back (`Follow`). A program that
/// waits most of the time, polling a port, would promise many times what
/// the host runs. Chosen: twice what it runs, where Carmageddon II's race
/// needs 1.6 times.
const MOST_PER_RUN: f64 = 2.0;

/// `Auto`'s estimate of as fast as the host keeps up with, from the
/// samples of its speed (`HostSample`).
#[derive(Default)]
struct HostEstimate {
    max: Option<f64>,
    /// Whether the last sample said the host can't run the speed it was
    /// taken at.
    short: bool,
    /// The samples taken so far, up to `HOST_SEED`, and the frames in a
    /// row left out as a stall's (`outlier`).
    samples: u32,
    outliers: u32,
}

impl HostEstimate {
    /// Whether a frame whose instructions and other work say the host
    /// keeps up with `ideal` is a stall's, which the samples leave out: a
    /// read of a file the host doesn't have in its cache, done while the
    /// instructions run, or a shader compiled. Its frames are `STALL_COST`
    /// times as slow as the estimate or more, alone or a few in a row
    /// between frames at the host's speed. Grom's loads (#783) read their
    /// files a piece at a time, and with them not in the host's cache every
    /// third frame said 24,000 to 28,000 against an estimate of 230,000:
    /// two such samples in a row move it half the way down each
    /// (`HOST_FALL`), and a few of them took it to 4,500. More such frames
    /// in a row than a stall takes (`STALL_FRAMES`) are the host's speed at
    /// the program's work now, and count.
    ///
    /// A program whose own work makes every few frames that slow reads high
    /// the same way: 2.7 times what the host runs with every third frame
    /// six times as slow, 1.5 times with every tenth. The pace bounds its
    /// speed. A heavy frame drops time only where it ends `MAX_LAG` behind,
    /// and at six times the light frames' cost and 50 frames a second or
    /// more, that takes light frames filling 0.58 of a frame or more. At
    /// half the estimate they fill 0.43 (`MAX_BUSY_SHARE` at all of it), so
    /// the drops come above half the estimate, where a measurement counts
    /// all its lag (`STALLED` in `AutoSpeed::update`), and the limits from
    /// a host that fell behind hold the speed. Frames many times heavier
    /// than that drop time under half the estimate too, which the
    /// measurements leave out as stalls: those can't be told from a load
    /// read cold.
    fn outlier(&mut self, ideal: f64) -> bool {
        let far = self
            .max
            .is_some_and(|max| ideal * crate::autospeed::STALL_COST as f64 <= max);
        if !far {
            self.outliers = 0;
            return false;
        }
        self.outliers = self.outliers.saturating_add(1);
        self.outliers <= crate::autospeed::STALL_FRAMES
    }

    /// Add a sample that says `ideal`, taken at the speed `current`. The
    /// estimate moves a tenth of the way to each sample, so that a light
    /// stretch of the program moves it little. Two samples in a row that
    /// say the host can't run the speed it runs at move it half the way
    /// down: the program went from work the host runs fast (a loading
    /// loop) to work it runs slowly (drawing in a banked VESA window), and
    /// the speed, which follows the estimate down, would otherwise stay
    /// above what the host keeps up with for a dozen slow frames or more, a
    /// second at a third of real time (Shannara's scene changes).
    ///
    /// A sample says that only below `HOST_SHORT` of the speed. A program
    /// that runs flat out runs at the estimate, and samples scatter around
    /// it: half of them fall below it, and half the way down to those
    /// against a tenth up to the others would hold the estimate under what
    /// the host has, by two thirds of the scatter.
    ///
    /// One such sample alone moves it a tenth. A stall of the host, or a
    /// frame whose other work took long (a present, a shader compiled),
    /// shrinks the time a sample's instructions had (`MAX_BUSY_SHARE`, down
    /// to a tenth of a frame), and drops one sample below the speed of any
    /// program running at more than a tenth of what the host has. Half the
    /// way down from there would cut the speed of every program above half
    /// the estimate, for a moment that says nothing of its work.
    ///
    /// The first `HOST_SEED` samples set it to the most of them. Before
    /// them there is nothing to tell a stall by, and the first sample of a
    /// run that a stall fell in said 1,200 to 2,500 where the host ran
    /// 15,000 (Doom with its files not in the host's cache): taken as the
    /// estimate, the first load ran at that, and a tenth of the way up a
    /// sample took seconds to make up for it.
    fn add(&mut self, ideal: f64, current: u32) {
        let short = ideal < current as f64 * HOST_SHORT;
        let was_short = std::mem::replace(&mut self.short, short);
        let seeding = self.samples < HOST_SEED;
        self.samples = (self.samples + 1).min(HOST_SEED);
        self.max = Some(match self.max {
            None => ideal,
            Some(max) if seeding => max.max(ideal),
            Some(max) => {
                let share = if short && was_short && ideal < max {
                    HOST_FALL
                } else {
                    HOST_DRIFT
                };
                max + (ideal - max) * share
            }
        });
    }
}

/// The least time blocked in the host's file reads in a frame that `Auto`
/// leaves out of the host's speed (`Pacer::leave_out_blocked`). Chosen: a
/// quarter of a frame at 60 Hz. Reads from the host's cache don't count
/// at all (`hostio::timed`), however many a frame makes, so a game that
/// reads its data as it plays, from files the host has, never comes near
/// it; a read from a spinning disk that has to seek takes about 10 ms.
const HOST_BLOCKED_LEAST: Duration = Duration::from_millis(4);

/// The share of the way to a sample of the host's speed that `Auto`'s
/// estimate of it moves (`HostEstimate::add`).
const HOST_DRIFT: f64 = 0.1;
/// The share it moves down when two samples in a row say the host can't
/// run the speed it runs at.
const HOST_FALL: f64 = 0.5;
/// The first samples, the most of which is the estimate. Chosen: a sample
/// is a frame, and in Doom's run the first said 1,200 to 2,500 where the
/// host ran 15,000, so the most of three passes over one or two stalled
/// frames. A run whose first three all stall starts low and climbs by
/// `HOST_DRIFT`, as it did without the seed.
const HOST_SEED: u32 = 3;
/// The share of the speed below which a sample says the host can't run
/// it: too far under the speed to be the scatter of samples taken at the
/// estimate.
const HOST_SHORT: f64 = 0.8;

/// PIT channel 2's counter, as programs read it: the count on port 42h
/// and the output on port 61h bit 5. Its gate is port 61h bit 0. Programs
/// time delay loops with it by raising the gate, running the loop, lowering
/// the gate and reading the count that stopped (MS-Kermit), so the gate has
/// to stop and restart the count as on the 8253. Its output, ANDed with
/// port 61h bit 1, drives the PC speaker (`high_ticks`).
#[derive(Clone, Debug)]
pub struct Pit2 {
    /// Counter mode, 0..=5 (6 and 7 alias 2 and 3).
    mode: u8,
    /// Count loaded at each reload, 1..=65536.
    reload: u32,
    /// Count written while a mode 2/3 period was running, and the tick it
    /// takes effect at: the end of the current half-cycle in mode 3, of the
    /// current period in mode 2, as the 8254 data sheet has it.
    pending: Option<(u32, u64)>,
    /// Port 61h bit 0.
    gate: bool,
    /// Tick the count last started from `from`.
    start: u64,
    /// Count at `start`: the reload value, or where a gate in mode 0 or 4
    /// stopped it.
    from: u32,
    /// The count and output while the counter doesn't run: after a control
    /// word until a count is written, with the gate low in modes 0, 2, 3
    /// and 4, and before the gate triggers modes 1 and 5.
    held: Option<(u16, bool)>,
    /// Access mode from the last control word: 1 = LSB only, 2 = MSB only,
    /// 3 = LSB then MSB.
    pub access: u8,
    /// Count frozen by a latch command, read until both bytes are read.
    pub latched: Option<u16>,
    /// A control word came and no count since: the next complete count
    /// loads at once, even into a mode 2 or 3 period that ran on through
    /// the control word. Saved after the PIT2 section's first fields.
    pub count_due: bool,
    /// How far into its period the count was at `start`: a mode 3 count
    /// loaded at the end of a high half-cycle starts with the low half.
    /// Saved in the 8254 section, as are the next two.
    pub(crate) phase: u64,
    /// Bits 5-0 of the last control word (access, mode as written and
    /// BCD), which the read-back command's status byte gives back.
    pub(crate) control: u8,
    /// Status byte latched by a read-back command, which the next read of
    /// port 42h returns before any latched count.
    pub status: Option<u8>,
}

impl Default for Pit2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Pit2 {
    /// Power-on state: mode 3 with the gate low.
    pub fn new() -> Self {
        Self {
            mode: 3,
            reload: 0xFFFF,
            pending: None,
            gate: false,
            start: 0,
            from: 0xFFFF,
            held: Some((0xFFFF, true)),
            access: 3,
            latched: None,
            count_due: false,
            phase: 0,
            control: 0x36,
            status: None,
        }
    }

    fn periodic(&self) -> bool {
        matches!(self.mode, 2 | 3)
    }

    fn gated(&self) -> bool {
        matches!(self.mode, 0 | 2 | 3 | 4)
    }

    pub fn gate(&self) -> bool {
        self.gate
    }

    /// Counter mode, 0..=5.
    pub fn mode(&self) -> u8 {
        self.mode
    }

    /// A count written in mode 2 or 3 while a period ran, taking effect
    /// at the end of the half-cycle or period it was written in. A count
    /// that loads where a mode 3 output goes low starts with the low half
    /// of its own period. With the gate low the counter stops, and the
    /// count loads when the gate triggers it (`set_gate`).
    fn apply_pending(&mut self, now: u64) {
        if let Some((reload, at)) = self.pending
            && at <= now
            && self.held.is_none()
        {
            let current = self.reload as u64;
            let into = (at - self.start + self.phase) % current;
            let low_next = self.mode == 3 && into == current.div_ceil(2);
            self.pending = None;
            self.reload = reload;
            self.from = reload;
            self.start = at;
            self.phase = if low_next {
                (reload as u64).div_ceil(2)
            } else {
                0
            };
        }
    }

    /// Control word for channel 2: set the mode and stop the counter until
    /// a count is written, as the 8254 data sheet has it. `control` is the
    /// control word; its bits 5-0 are kept.
    ///
    /// A mode 2 or 3 count that runs when a control word for the same mode
    /// comes goes on with the count it had. A switch between modes 2 and 3
    /// stops it as any other control word does. Bao Xiao San Guo Zhi
    /// (SANGO.EXE) makes its random numbers with `out 43h,86h; out 43h,B6h`
    /// and two reads of port 42h, never writing a count; a stopped count
    /// gives it the same number every time (DOSBox SVN's "every roll is
    /// 5", DOSBox-X issue 1274).
    pub fn set_mode(&mut self, control: u8, now: u64) {
        self.apply_pending(now);
        let (count, _) = self.read(now);
        let mode = (control >> 1) & 0x07;
        let mode = if mode >= 6 { mode - 4 } else { mode };
        let runs_on = self.held.is_none() && self.periodic() && mode == self.mode;
        self.mode = mode;
        self.access = (control >> 4) & 0x03;
        self.control = control & 0x3F;
        self.pending = None;
        self.latched = None;
        self.status = None;
        self.count_due = true;
        if !runs_on {
            // Mode 0's output goes low at the control word, the others' high.
            self.held = Some((count, self.mode != 0));
        }
    }

    /// A complete count was written (0 means 65536).
    pub fn write_count(&mut self, count: u16, now: u64) {
        let reload = if count == 0 { 0x10000 } else { count as u32 };
        self.apply_pending(now);
        if self.held.is_none() && self.periodic() && !self.count_due {
            let current = self.reload as u64;
            let into = (now - self.start + self.phase) % current;
            let high = current.div_ceil(2);
            let left = if self.mode == 3 && into < high {
                high - into
            } else {
                current - into
            };
            self.pending = Some((reload, now + left));
            return;
        }
        self.count_due = false;
        self.reload = reload;
        self.from = reload;
        self.pending = None;
        self.phase = 0;
        if matches!(self.mode, 1 | 5) {
            // Loaded, but counting waits for the gate to trigger it.
            self.held = Some((reload as u16, true));
        } else if self.gate {
            self.start = now;
            self.held = None;
        } else {
            self.held = Some((reload as u16, self.mode != 0));
        }
    }

    /// Port 61h bit 0 changed to `gate`.
    pub fn set_gate(&mut self, gate: bool, now: u64) {
        if gate == self.gate {
            return;
        }
        self.apply_pending(now);
        self.gate = gate;
        if !gate {
            if self.gated() && self.held.is_none() {
                let (count, out) = self.read(now);
                // Modes 2 and 3 drive their output high while stopped.
                self.held = Some((count, out || self.periodic()));
            }
            return;
        }
        match self.mode {
            // A rising gate reloads the count and starts a new period,
            // with a count written since if there is one.
            1 | 2 | 3 | 5 => {
                if let Some((reload, _)) = self.pending.take() {
                    self.reload = reload;
                }
                self.from = self.reload;
                self.start = now;
                self.phase = 0;
                self.held = None;
            }
            // Modes 0 and 4 go on from where the gate stopped them.
            _ => {
                if let Some((count, _)) = self.held {
                    self.from = if count == 0 { 0x10000 } else { count as u32 };
                    self.start = now;
                    self.held = None;
                }
            }
        }
    }

    /// The count and output at `now`. A count that a mode 2 or 3 period
    /// had pending takes effect here without being stored: the state
    /// changes only at the writes to the channel and its gate, which the
    /// speaker's model (`high_ticks`) follows.
    pub fn read(&self, now: u64) -> (u16, bool) {
        if let Some((_, at)) = self.pending
            && at <= now
        {
            let mut applied = self.clone();
            applied.apply_pending(now);
            return applied.read_applied(now);
        }
        self.read_applied(now)
    }

    fn read_applied(&self, now: u64) -> (u16, bool) {
        if let Some(held) = self.held {
            return held;
        }
        let elapsed = now.saturating_sub(self.start);
        let reload = self.reload as u64;
        match self.mode {
            2 => {
                let into = (elapsed + self.phase) % reload;
                ((reload - into) as u16, into != reload - 1)
            }
            3 => {
                // The count runs down by two, twice a period, high for the
                // first half.
                let into = (elapsed + self.phase) % reload;
                (square_wave_count(reload, into), into < reload.div_ceil(2))
            }
            // One-shot modes count down through zero and wrap: 0 and 1
            // raise their output at the terminal count, 4 and 5 pulse it low
            // for a tick there.
            _ => {
                let count = (self.from as u64).wrapping_sub(elapsed) as u16;
                (count, self.output_at(elapsed))
            }
        }
    }

    /// The parts a state saved before the 8254 section lacks: no status
    /// latched, counts that start their periods from the top, and the
    /// control word's bits those the access and the mode give.
    pub(crate) fn without_8254_state(&mut self) {
        self.phase = 0;
        self.control = self.access << 4 | self.mode << 1;
        self.status = None;
    }

    /// The status byte the read-back command latches at `now`: the output,
    /// the null count flag (a count or control word written and not yet
    /// loaded into the counting element) and the control word's bits 5-0.
    pub fn status(&self, now: u64) -> u8 {
        let (_, out) = self.read(now);
        let pending = self
            .pending
            .is_some_and(|(_, at)| at > now || self.held.is_some());
        let untriggered = matches!(self.mode, 1 | 5) && self.held.is_some();
        let null = self.count_due || pending || untriggered;
        (out as u8) << 7 | (null as u8) << 6 | self.control
    }

    /// The output at `at` ticks into the count's run, counted from the
    /// start of its period in the periodic modes (`start` plus `phase`).
    fn output_at(&self, at: u64) -> bool {
        let reload = self.reload as u64;
        match self.mode {
            2 => at % reload != reload - 1,
            3 => at % reload < reload.div_ceil(2),
            0 | 1 => at >= self.from as u64,
            _ => at != self.from as u64,
        }
    }

    /// How many of the first `at` ticks of the count's run the output is
    /// high, counted as for `output_at`.
    fn high_count(&self, at: u64) -> u64 {
        let reload = self.reload as u64;
        let from = self.from as u64;
        match self.mode {
            // Low for the last tick of each period.
            2 => at - at / reload,
            // High for the first half of each period, the longer one of an
            // odd count.
            3 => {
                let high = reload.div_ceil(2);
                at / reload * high + (at % reload).min(high)
            }
            0 | 1 => at.saturating_sub(from),
            _ => at - (at > from) as u64,
        }
    }

    /// How long the output is high from tick `a` to tick `b`, which can
    /// fall between ticks: the output keeps each tick's level until the
    /// next. The speaker's level is this output (with port 61h bit 1), and
    /// its mean over a mix frame is what the speaker plays (see
    /// `Bus::audio_catch_up`). `a` is no earlier than the last change to
    /// the channel's mode, count or gate.
    pub fn high_ticks(&self, a: f64, b: f64) -> f64 {
        if b <= a {
            return 0.0;
        }
        if let Some((_, at)) = self.pending
            && self.held.is_none()
        {
            let at = at as f64;
            if a < at {
                let mut before = self.clone();
                before.pending = None;
                if b <= at {
                    return before.high_ticks(a, b);
                }
                return before.high_ticks(a, at) + self.applied_at(at).high_ticks(at, b);
            }
            return self.applied_at(a).high_ticks(a, b);
        }
        if let Some((_, out)) = self.held {
            return if out { b - a } else { 0.0 };
        }
        self.high_until(b) - self.high_until(a)
    }

    /// This counter with its pending count, which takes effect by `t`,
    /// loaded.
    fn applied_at(&self, t: f64) -> Self {
        let mut applied = self.clone();
        applied.apply_pending(t.ceil() as u64);
        applied
    }

    /// How long the output is high from `start` to tick `t`, while the
    /// count runs.
    fn high_until(&self, t: f64) -> f64 {
        let at = (t - self.start as f64).max(0.0) + self.phase as f64;
        let whole = at.floor();
        let ticks = whole as u64;
        let part = if self.output_at(ticks) {
            at - whole
        } else {
            0.0
        };
        (self.high_count(ticks) - self.high_count(self.phase)) as f64 + part
    }

    /// The output's level from `now` on while nothing is written to the
    /// channel or its gate, if it holds one: the counter is stopped, or a
    /// one-shot mode is past its terminal count.
    pub fn steady_output(&self, now: u64) -> Option<bool> {
        if let Some((_, out)) = self.held {
            return Some(out);
        }
        let elapsed = now.saturating_sub(self.start);
        let from = self.from as u64;
        match self.mode {
            0 | 1 if elapsed >= from => Some(true),
            4 | 5 if elapsed > from => Some(true),
            _ => None,
        }
    }

    /// The output's level while the counter doesn't run, if it doesn't:
    /// `high_ticks` then gives `b - a` or 0, with no rounding.
    pub fn held_output(&self) -> Option<bool> {
        self.held.map(|(_, out)| out)
    }
}

/// The byte interface of channel 1's port 41h: the access mode, the
/// LSB/MSB flip-flops and the latches. Channels 0 and 2 keep theirs on the
/// bus (`Bus::pit0_access`) and in `Pit2`.
#[derive(Clone, Debug)]
pub struct PitPort {
    /// Access mode from the last control word: 1 = LSB only, 2 = MSB only,
    /// 3 = LSB then MSB.
    pub access: u8,
    write_msb: bool,
    read_msb: bool,
    /// The count as assembled from the bytes written.
    divisor: u16,
    /// Count frozen by a latch command, read until both bytes are read.
    latched: Option<u16>,
    /// Status byte latched by a read-back command, read before the count.
    status: Option<u8>,
}

impl Default for PitPort {
    fn default() -> Self {
        Self::new(3)
    }
}

impl PitPort {
    pub fn new(access: u8) -> Self {
        Self {
            access,
            write_msb: false,
            read_msb: false,
            divisor: 0,
            latched: None,
            status: None,
        }
    }

    /// A control word with `access` (not a latch command): the byte
    /// sequencing starts over and the latches are dropped.
    pub fn control(&mut self, access: u8) {
        *self = Self::new(access);
    }

    /// A latch command, or a read-back command's count latch. A count
    /// latched and not yet read stays: the 8254 ignores the later ones.
    pub fn latch_count(&mut self, count: u16) {
        if self.latched.is_none() {
            self.latched = Some(count);
            self.read_msb = false;
        }
    }

    /// A read-back command's status latch, ignored while one is unread.
    pub fn latch_status(&mut self, status: u8) {
        self.status.get_or_insert(status);
    }

    /// A byte written to the port. Returns the count once it is complete.
    pub fn write(&mut self, value: u8) -> Option<u16> {
        match self.access {
            1 => self.divisor = value as u16,
            2 => self.divisor = (value as u16) << 8,
            _ if !self.write_msb => {
                self.divisor = (self.divisor & 0xFF00) | value as u16;
                self.write_msb = true;
                return None;
            }
            _ => {
                self.divisor = (self.divisor & 0x00FF) | (value as u16) << 8;
                self.write_msb = false;
            }
        }
        Some(self.divisor)
    }

    /// A byte read from the port, with `live` the count at the moment: a
    /// latched status first, then a latched count, else the live one.
    pub fn read(&mut self, live: u16) -> u8 {
        if let Some(status) = self.status.take() {
            return status;
        }
        let count = self.latched.unwrap_or(live);
        match self.access {
            1 => {
                self.latched = None;
                count as u8
            }
            2 => {
                self.latched = None;
                (count >> 8) as u8
            }
            _ if !self.read_msb => {
                self.read_msb = true;
                count as u8
            }
            _ => {
                self.read_msb = false;
                self.latched = None;
                (count >> 8) as u8
            }
        }
    }
}

crate::state_fields!(Pit0 { mode, reload, pending_reload, counting, stopped, armed, period_start, next_tc } skip { phase, pending_at, control });
crate::state_fields!(Pit2 { mode, reload, pending, gate, start, from, held, access, latched } skip { count_due, phase, control, status });
crate::state_fields!(PitPort {
    access,
    write_msb,
    read_msb,
    divisor,
    latched,
    status
});
crate::state_fields!(Clock { icount, deadline, stalled, idle, batch_end, cycles_per_ms, base_icount, base_ticks, base_ns } skip { tsc, offloaded, disk_wait, handed_over, held, video_frac });

#[cfg(test)]
mod tests {
    use super::*;

    /// The host estimate `Auto` keeps to, after `frames` of `executed`
    /// instructions, `offloaded` counts of GDI's blits and `halted` counts
    /// the processor waited, each 8 ms of the host's time, run `times`.
    fn estimate_of(frames: &[(u64, u64, u64)], times: usize) -> f64 {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        for &(executed, offloaded, halted) in frames.iter().cycle().take(frames.len() * times) {
            let cycles = cpu.bus.clock.cycles_per_ms() as u64;
            cpu.bus
                .clock
                .stall_offloaded(offloaded * 1_000_000 / cycles);
            cpu.bus.clock.icount += executed + halted;
            cpu.bus.clock.idle += halted;
            let ms = Duration::from_millis;
            pacer.end_cpu_frame(&mut cpu, executed, ms(8), Duration::ZERO);
        }
        pacer.host.max.unwrap()
    }

    fn host_estimate(executed: u64, offloaded: u64, halted: u64) -> f64 {
        estimate_of(&[(executed, offloaded, halted)], 4)
    }

    /// A blit's emulated time is work the host did, in its own code, in
    /// the frame's time: a host that runs half the instructions and blits
    /// the rest in the same time keeps up with the same speed, where
    /// leaving the blits out would halve it.
    #[test]
    fn the_hosts_speed_counts_blits_as_work() {
        let all = host_estimate(200_000, 0, 0);
        let half = host_estimate(100_000, 0, 0);
        let blitting = host_estimate(100_000, 100_000, 0);
        assert!((half / all - 0.5).abs() < 0.01, "{half} against {all}");
        assert!(
            (blitting / all - 1.0).abs() < 0.01,
            "{blitting} against {all}"
        );
    }

    /// The host estimate after four frames of 100,000 instructions in
    /// 8 ms of the host's time, each with `counts` more of emulated time
    /// passed by `stall`.
    fn estimate_with(counts: u64, stall: fn(&mut Bus, u64)) -> f64 {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        for _ in 0..4 {
            let cycles = cpu.bus.clock.cycles_per_ms() as u64;
            stall(&mut cpu.bus, counts * 1_000_000 / cycles);
            cpu.bus.clock.icount += 100_000;
            pacer.end_cpu_frame(&mut cpu, 100_000, Duration::from_millis(8), Duration::ZERO);
        }
        pacer.host.max.unwrap()
    }

    /// Time charged for a period PC's own work (`Bus::stall_charged`)
    /// leaves the host's speed where the frame's instructions put it.
    /// The same counts as a blit's (`offloaded`) say the host ran them
    /// too, which took `Auto` to three times its speed as Deadlock II
    /// loaded its pictures.
    #[test]
    fn charged_time_leaves_the_hosts_speed_alone() {
        let plain = estimate_with(0, Bus::stall_charged);
        let charged = estimate_with(100_000, Bus::stall_charged);
        let offloaded = estimate_with(100_000, |bus, ns| bus.clock.stall_offloaded(ns));
        assert!(
            (charged / plain - 1.0).abs() < 0.01,
            "{charged} against {plain}"
        );
        assert!(offloaded / plain > 1.5, "{offloaded} against {plain}");
    }

    /// A program that uploads a picture each frame is busy for the
    /// upload's charged time, as a period PC's processor was, and its
    /// halted share counts it as run: 5,000 instructions, 5,000 halted and
    /// 40,000 charged a frame is a tenth halted. Left out, the frames
    /// would read half halted, and the blits it makes would count for
    /// less than its work.
    #[test]
    fn charged_time_counts_as_busy_in_the_halted_share() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        for _ in 0..8 {
            let cycles = cpu.bus.clock.cycles_per_ms() as u64;
            cpu.bus.stall_charged(40_000 * 1_000_000 / cycles);
            cpu.bus.clock.icount += 10_000;
            cpu.bus.clock.idle += 5_000;
            pacer.end_cpu_frame(&mut cpu, 5_000, Duration::from_millis(8), Duration::ZERO);
        }
        let (ran, idle, handed) = (pacer.recent_ran, pacer.recent_idle, pacer.recent_handed);
        let halted = waited(ran, idle, handed) / ran;
        assert!((halted - 0.1).abs() < 0.01, "{halted}");
    }

    /// A program that waits between its frames blits as often at any
    /// speed: its blits count less the more it halts, and not at all from
    /// `BLITS_UNTIL_HALTED`, where it gets the estimate of its
    /// instructions.
    #[test]
    fn a_waiting_programs_blits_count_as_its_busy_share() {
        let all = host_estimate(200_000, 0, 0);
        let half = host_estimate(100_000, 0, 0);
        // A quarter of the counts halted: half the blits.
        let quarter_halted = host_estimate(100_000, 100_000, 200_000 / 3);
        let waiting = host_estimate(100_000, 100_000, 200_000);
        let expected = (100_000.0 + 100_000.0 * 0.5) / 200_000.0;
        assert!(
            (quarter_halted / all - expected).abs() < 0.02,
            "{quarter_halted} against {all}"
        );
        assert!(
            (waiting / half - 1.0).abs() < 0.01,
            "{waiting} against {half}"
        );
    }

    /// A movie's frame that decodes and blits, among frames that wait for
    /// the next: the share halted is the recent frames', so its blits
    /// don't count.
    #[test]
    fn a_movies_blitting_frame_counts_in_the_movies_busy_share() {
        let waiting = (20_000, 0, 1_000_000);
        let frames = |blits| {
            [
                waiting,
                waiting,
                waiting,
                waiting,
                waiting,
                (100_000, blits, 0),
            ]
        };
        let plain = estimate_of(&frames(0), 10);
        let movie = estimate_of(&frames(100_000), 10);
        // Counted in full for its own frame, the blits would add half.
        assert!(
            (movie / plain - 1.0).abs() < 0.01,
            "{movie} against {plain}"
        );
    }

    #[test]
    fn the_host_estimate_falls_fast_when_the_host_cannot_run_the_speed() {
        // Shannara: a loading loop takes the estimate and the speed to
        // 1,135,918, then the drawing that follows runs at 250,000.
        let mut host = HostEstimate {
            max: Some(1_135_918.0),
            samples: HOST_SEED,
            ..HostEstimate::default()
        };
        let mut frames = 0;
        while let Some(max) = host.max.filter(|&max| max > 250_000.0 * 1.25) {
            host.add(250_000.0, max as u32);
            frames += 1;
        }
        // A tenth of the way each frame took 26. The first sample below
        // the speed moves it a tenth, the ones after it half the way.
        assert_eq!(frames, 5);
    }

    #[test]
    fn the_host_estimate_drifts_where_the_host_keeps_up() {
        let estimate = |max: Option<f64>, short: bool, ideal: f64, current: u32| {
            let mut host = HostEstimate {
                max,
                short,
                samples: HOST_SEED,
                ..HostEstimate::default()
            };
            host.add(ideal, current);
            host.max.unwrap()
        };
        // A sample below the estimate at a speed the host still runs
        // moves it a tenth of the way, as one above it does.
        assert_eq!(
            estimate(Some(400_000.0), true, 300_000.0, 200_000),
            390_000.0
        );
        assert_eq!(
            estimate(Some(400_000.0), true, 500_000.0, 450_000),
            410_000.0
        );
        assert_eq!(estimate(None, false, 500_000.0, 3000), 500_000.0);
        // One sample below the speed it runs at, a stall of the host or a
        // long present: a tenth of the way.
        assert_eq!(
            estimate(Some(400_000.0), false, 200_000.0, 400_000),
            380_000.0
        );
        // The second in a row: half the way.
        assert_eq!(
            estimate(Some(400_000.0), true, 200_000.0, 400_000),
            300_000.0
        );
    }

    #[test]
    fn a_stall_moves_the_host_estimate_a_tenth() {
        // A program at 300,000 under an estimate of 400,000; one sample
        // of a frame that stalled says 50,000, and the next ones the
        // host's speed again.
        let mut host = HostEstimate::default();
        for _ in 0..HOST_SEED {
            host.add(400_000.0, 300_000);
        }
        host.add(50_000.0, 300_000);
        assert_eq!(host.max, Some(365_000.0));
        host.add(400_000.0, 300_000);
        assert!(!host.short);
        assert_eq!(host.max, Some(368_500.0));
    }

    /// The host estimate after frames of 200,000 instructions that take the
    /// host the milliseconds of `frames_ms` each, in turn.
    fn estimate_after(frames_ms: &[u64]) -> f64 {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        for &ms in frames_ms {
            cpu.bus.clock.icount += 200_000;
            let exec = Duration::from_millis(ms);
            pacer.end_cpu_frame(&mut cpu, 200_000, exec, Duration::ZERO);
        }
        pacer.host.max.unwrap()
    }

    #[test]
    fn a_stall_in_the_first_samples_does_not_set_the_host_estimate() {
        // Doom's first frames with its files not in the host's cache: the
        // first sample says a tenth of what the host runs.
        let mut host = HostEstimate::default();
        host.add(1_500.0, 3000);
        host.add(15_000.0, 3000);
        assert_eq!(host.max, Some(15_000.0));
        // From then on the estimate moves by shares.
        host.add(15_000.0, 3000);
        host.add(25_000.0, 3000);
        assert_eq!(host.max, Some(16_000.0));
    }

    #[test]
    fn the_frames_of_a_stall_stay_out_of_the_host_estimate() {
        let steady = estimate_after(&[10; 30]);
        // Frames of 200 and 120 ms, alone and a few in a row among frames
        // of 10, leave the estimate where it was.
        let mut frames = vec![10; 20];
        for _ in 0..4 {
            frames.extend([200, 10, 10, 120, 120, 120, 10]);
        }
        let stalled = estimate_after(&frames);
        assert!(
            (stalled / steady - 1.0).abs() < 0.01,
            "{stalled} against {steady}"
        );
        // More of them in a row than a stall takes are the host's speed
        // now.
        let mut frames = vec![10; 20];
        frames.extend([200; 14]);
        let slow = estimate_after(&frames);
        assert!(slow < steady / 4.0, "{slow} against {steady}");
    }

    #[test]
    fn a_heavy_frame_every_few_frames_stays_out_of_the_host_estimate() {
        // A program whose every Nth frame costs the host a little over six
        // times what the others do: each such frame is alone between frames
        // at the host's speed, so all of them stay out, and the estimate
        // reads what the light frames ran at. Averaged over all frames the
        // host runs 2.7 times fewer instructions a ms than that with every
        // third frame heavy, and 1.51 times with every tenth
        // (`HostEstimate::outlier` says what bounds the speed then).
        let steady = estimate_after(&[10; 30]);
        for (every, high) in [(3, 2.7), (10, 1.51)] {
            let mut frames = vec![10; 20];
            for i in 1..=60 {
                frames.push(if i % every == 0 { 61 } else { 10 });
            }
            let mixed = estimate_after(&frames);
            assert!(
                (mixed / steady - 1.0).abs() < 0.01,
                "{mixed} against {steady}"
            );
            let mean_ms = (61.0 + 10.0 * (every - 1) as f64) / every as f64;
            assert!((mean_ms / 10.0 - high).abs() < 0.01, "{mean_ms}");
        }
    }

    #[test]
    fn the_scatter_of_a_flat_out_program_keeps_the_host_estimate() {
        // A program that runs at the estimate, with samples a tenth above
        // and below the host's 400,000 in turn and in pairs: the estimate
        // stays within a fiftieth of it.
        for pattern in [[1.1, 0.9, 1.1, 0.9], [1.1, 1.1, 0.9, 0.9]] {
            let mut host = HostEstimate::default();
            host.add(400_000.0, 400_000);
            for _ in 0..100 {
                for share in pattern {
                    let speed = host.max.unwrap() as u32;
                    host.add(400_000.0 * share, speed);
                }
            }
            let max = host.max.unwrap();
            assert!((max / 400_000.0 - 1.0).abs() < 0.02, "{max}");
        }
    }

    /// The host's nanoseconds an instruction of a load takes: the host
    /// keeps up with 1,075,000 instructions a ms of it (`MAX_BUSY_SHARE`).
    const LOAD_NS: f64 = 0.85e6 / 1_075_000.0;

    /// One frame of a protected-mode program at its speed, whose
    /// instructions take the host `ns` each, reading its data if `reads`.
    /// Returns the speed it ran at and the host's time it took.
    fn boosted_frame(
        cpu: &mut crate::cpu::Cpu,
        pacer: &mut Pacer,
        ns: f64,
        reads: bool,
    ) -> (u32, Duration) {
        boosted_frame_with(cpu, pacer, ns, reads, Duration::ZERO)
    }

    /// `boosted_frame`, with `overhead` of the frame's other work (a
    /// present).
    fn boosted_frame_with(
        cpu: &mut crate::cpu::Cpu,
        pacer: &mut Pacer,
        ns: f64,
        reads: bool,
        overhead: Duration,
    ) -> (u32, Duration) {
        let speed = cpu.bus.clock.cycles_per_ms();
        let executed = (speed as f64 * FRAME.as_secs_f64() * 1000.0) as u64;
        let exec = Duration::from_nanos((executed as f64 * ns) as u64);
        cpu.bus.clock.icount += executed;
        if reads {
            cpu.bus.activity.io_bytes += 250_000;
        }
        if let Some(next) = pacer.end_cpu_frame(cpu, executed, exec, overhead) {
            cpu.bus.clock.set_cycles_per_ms(next);
        }
        (speed, exec)
    }

    /// A protected-mode program at `Auto` that loads without frames at
    /// 433,332, and then gets all the host has for it.
    fn boosted() -> (Box<crate::cpu::Cpu>, Pacer) {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        // The load at its speed before the boost, which seeds the estimate,
        // then the measurement that finds it at work without frames.
        cpu.bus.clock.set_cycles_per_ms(433_332);
        for _ in 0..6 {
            boosted_frame(&mut cpu, &mut pacer, LOAD_NS, true);
        }
        let loading = crate::autospeed::Measurement {
            fps: None,
            shown: 0.0,
            polling: 0.0,
            halted: 0.0,
            output: 14_800_000.0,
            io: 14_800_000.0,
            refresh: 60.0,
            pace: 1.0,
            missed: 0,
            overran: 0,
            late: 0.0,
            paced: 0,
            ahead: Default::default(),
            follows: 0.0,
            spread: 0.0,
        };
        let host_max = pacer.host.max.unwrap() as u32;
        let boost = pacer.auto.decide(433_332, &loading, true, host_max);
        assert!(pacer.auto.flat_out());
        assert!(boost > 1_000_000, "{boost}");
        cpu.bus.clock.set_cycles_per_ms(boost);
        for _ in 0..6 {
            boosted_frame(&mut cpu, &mut pacer, LOAD_NS, true);
        }
        (cpu, pacer)
    }

    /// The boosted load of `boosted`, then `then`: the host's time each
    /// frame of that takes, in nanoseconds an instruction, frame by frame.
    /// Returns the speed and the host's time of each of those frames.
    fn boosted_then(then: &[f64]) -> Vec<(u32, Duration)> {
        let (mut cpu, mut pacer) = boosted();
        then.iter()
            .map(|&ns| boosted_frame(&mut cpu, &mut pacer, ns, true))
            .collect()
    }

    /// Zanzarah's intro movie starts right after a load that `Auto` gave
    /// all the host has, at 1,074,449, and its frames cost the host about
    /// fifteen times as much an instruction as the load's (#1223). The
    /// speed follows the estimate down, and the frames left out of it as a
    /// stall's each run at a fifteenth of real time: eight of them, as
    /// many as a stall may take, were two seconds of a frozen movie. Given
    /// all the host has, the boost comes down from the third frame that
    /// slow in a row.
    #[test]
    fn a_boost_into_work_the_host_runs_far_slower_comes_down_within_a_few_frames() {
        let movie = LOAD_NS * 15.0;
        // What the host keeps up with of the movie.
        let keeps_up = 0.85e6 / movie;
        let frames = boosted_then(&[movie; 40]);
        // The host's time until the speed is within twice that.
        let slow: Duration = frames
            .iter()
            .take_while(|&&(speed, _)| speed as f64 > keeps_up * 2.0)
            .map(|&(_, exec)| exec)
            .sum();
        assert!(slow < Duration::from_millis(1000), "{slow:?}: {frames:?}");
        // Three of them at the boost, then a frame of each speed down.
        let at_boost = frames.iter().filter(|f| f.0 == frames[0].0).count();
        assert_eq!(at_boost, crate::autospeed::TRY_BEHIND_FRAMES as usize);
        // It comes down to what the host keeps up with, no lower than half.
        let last = frames.last().unwrap().0 as f64;
        assert!(last > keeps_up * 0.5 && last < keeps_up * 1.5, "{last}");
    }

    /// A stall of one or two frames in a row during a boosted load, as
    /// Grom's cold reads are, leaves the speed: the frames after it run
    /// at the load's cost again.
    #[test]
    fn a_short_stall_during_a_boost_leaves_the_speed() {
        let stall = LOAD_NS * 15.0;
        let frames = boosted_then(&[stall, LOAD_NS, LOAD_NS, stall, stall, LOAD_NS, LOAD_NS]);
        let speeds: Vec<u32> = frames.iter().map(|f| f.0).collect();
        // The estimate moves no more than its drift with the light frames.
        assert!(
            speeds.iter().all(|&s| s as f64 > speeds[0] as f64 * 0.9),
            "{speeds:?}"
        );
    }

    /// A stall of three frames or more in a row during a boosted load (a
    /// disc read, a shader compiled) brings the boost down while it lasts,
    /// and leaves the host's estimate as the stall rule keeps it: once the
    /// load ends, the program goes back to the speed it had before the
    /// boost, under the estimate it had before the stall, as it does
    /// without a stall.
    #[test]
    fn a_long_stall_during_a_boost_leaves_the_estimate() {
        let (mut cpu, mut pacer) = boosted();
        let boost = cpu.bus.clock.cycles_per_ms();
        let before = pacer.host.max.unwrap();
        let stall = LOAD_NS * 15.0;
        for ns in [stall; 4].into_iter().chain([LOAD_NS; 4]) {
            boosted_frame(&mut cpu, &mut pacer, ns, true);
        }
        assert!(pacer.auto.flat_out());
        let during = cpu.bus.clock.cycles_per_ms();
        assert!(during < boost / 2, "{during} of {boost}");
        let same = |pacer: &Pacer| (pacer.host.max.unwrap() - before).abs() < before * 1e-6;
        assert!(same(&pacer), "{:?} against {before}", pacer.host.max);
        // The load ends: no reads for longer than `WORK_DONE_NS`.
        for _ in 0..10 {
            boosted_frame(&mut cpu, &mut pacer, LOAD_NS, false);
        }
        assert!(!pacer.auto.flat_out());
        assert_eq!(cpu.bus.clock.cycles_per_ms(), 433_332);
        assert!(same(&pacer), "{:?} against {before}", pacer.host.max);
        assert_eq!(pacer.auto.boost_cap(), None);
    }

    /// The same stall during a load that goes on past the next
    /// measurement: that measurement decides from the estimate, as the
    /// boost before the stall did, and boosts the load to it again rather
    /// than to the speed the stall's frames left.
    #[test]
    fn a_long_stall_during_a_load_that_goes_on_ends_with_the_boost() {
        let (mut cpu, mut pacer) = boosted();
        let boost = cpu.bus.clock.cycles_per_ms();
        let stall = LOAD_NS * 15.0;
        let speeds: Vec<u32> = [stall; 4]
            .into_iter()
            .chain([LOAD_NS; 40])
            .map(|ns| boosted_frame(&mut cpu, &mut pacer, ns, true).0)
            .collect();
        assert!(speeds.iter().any(|&s| s < boost / 2), "{speeds:?}");
        // The measurement comes within 30 frames (`WINDOW_NS`).
        let last = *speeds.last().unwrap();
        assert!(last as f64 > boost as f64 * 0.9, "{boost}: {speeds:?}");
        assert!(pacer.auto.flat_out());
    }

    /// A load whose files the host reads from a cold cache: a frame
    /// blocked for 7 s in the host's reads, then frames each blocked
    /// 100 ms, far more in a row than a stall takes (#3292). Their
    /// instructions run at the load's cost, so the estimate and the boost
    /// stay where they were, and the counter has each frame and its time.
    #[test]
    fn frames_blocked_in_the_hosts_file_reads_leave_the_estimate_and_the_boost() {
        let (mut cpu, mut pacer) = boosted();
        let boost = cpu.bus.clock.cycles_per_ms();
        let before = pacer.host.max.unwrap();
        crate::hostio::take();
        let ms = Duration::from_millis;
        let blocks: Vec<Duration> = [ms(7000)].into_iter().chain([ms(100); 40]).collect();
        for &blocked in &blocks {
            let speed = cpu.bus.clock.cycles_per_ms();
            let executed = (speed as f64 * FRAME.as_secs_f64() * 1000.0) as u64;
            let exec = Duration::from_nanos((executed as f64 * LOAD_NS) as u64) + blocked;
            cpu.bus.clock.icount += executed;
            cpu.bus.activity.io_bytes += 250_000;
            crate::hostio::add(blocked);
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, Duration::ZERO) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
        }
        let after = pacer.host.max.unwrap();
        assert!((after / before - 1.0).abs() < 0.01, "{after} against {before}");
        let speed = cpu.bus.clock.cycles_per_ms();
        assert!(speed as f64 > boost as f64 * 0.9, "{speed} against {boost}");
        assert_eq!(cpu.bus.host_blocked.frames, blocks.len() as u64);
        assert_eq!(cpu.bus.host_blocked.time, blocks.iter().sum());
    }

    /// The same frames counted in, as they were before the host's blocked
    /// time was left out: the estimate falls to a fraction.
    #[test]
    fn frames_slowed_as_much_by_other_work_take_the_estimate_down() {
        let (mut cpu, mut pacer) = boosted();
        let before = pacer.host.max.unwrap();
        let ms = Duration::from_millis;
        for blocked in [ms(7000)].into_iter().chain([ms(100); 40]) {
            let speed = cpu.bus.clock.cycles_per_ms();
            let executed = (speed as f64 * FRAME.as_secs_f64() * 1000.0) as u64;
            let exec = Duration::from_nanos((executed as f64 * LOAD_NS) as u64) + blocked;
            cpu.bus.clock.icount += executed;
            cpu.bus.activity.io_bytes += 250_000;
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, Duration::ZERO) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
        }
        let after = pacer.host.max.unwrap();
        assert!(after < before / 4.0, "{after} against {before}");
        assert_eq!(cpu.bus.host_blocked.frames, 0);
    }

    /// Blocked time under `HOST_BLOCKED_LEAST` in a frame, as reads from
    /// the host's cache take, changes nothing, and at a fixed speed none
    /// does.
    #[test]
    fn short_blocks_and_fixed_speeds_count_as_before() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let ms = Duration::from_millis;
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        crate::hostio::take();
        crate::hostio::add(HOST_BLOCKED_LEAST - Duration::from_micros(1));
        assert_eq!(pacer.leave_out_blocked(&mut cpu, ms(10)), ms(10));
        let mut fixed = Pacer::new(CpuSpeed::Fixed(3000), None, Instant::now());
        crate::hostio::add(ms(500));
        assert_eq!(fixed.leave_out_blocked(&mut cpu, ms(510)), ms(510));
        assert_eq!(cpu.bus.host_blocked, crate::hostio::Kept::default());
    }

    /// A speed over what the host runs isn't hidden for long: once the
    /// program lost `MOST_OWED` the batches run without a guard, until the
    /// host had time to spare.
    #[test]
    fn the_guard_stands_aside_for_a_speed_the_host_never_runs() {
        struct Speaker;
        impl crate::audio::AudioOutput for Speaker {
            fn name(&self) -> &str {
                "test"
            }
            fn queued_frames(&self) -> usize {
                0
            }
            fn queue(&mut self, _: &[i16]) -> Result<(), String> {
                Ok(())
            }
            fn target_frames(&self) -> usize {
                1400
            }
        }
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        cpu.bus.audio_device = Some(Box::new(Speaker));
        cpu.pm_latched = true;
        assert!(!pacer.guards_sound(&cpu), "no sound yet");
        cpu.bus.audio_feed.silent = 0;
        assert!(pacer.guards_sound(&cpu));
        cpu.pm_latched = false;
        assert!(!pacer.guards_sound(&cpu), "a real-mode program");
        cpu.pm_latched = true;
        let ms = Duration::from_millis;
        let frame = |pacer: &mut Pacer, bus: &Bus, exec| {
            pacer.end_frame(bus, false, 100_000, exec, Duration::ZERO)
        };
        // Slowed in every frame, which leaves a fifth of its time over
        // (`soundguard::SHARE`): that pays nothing back.
        for _ in 0..300 {
            pacer.owe(ms(4));
            frame(&mut pacer, &cpu.bus, FRAME * 4 / 5);
        }
        assert!(!pacer.guards_sound(&cpu));
        for _ in 0..60 {
            frame(&mut pacer, &cpu.bus, ms(5));
        }
        assert!(pacer.guards_sound(&cpu));
        // Another speed starts over, and one that isn't `Auto`'s has none.
        pacer.owed = ms(2000);
        pacer.set_speed(CpuSpeed::Auto(5000));
        pacer.forget_held_sound(&mut cpu.bus);
        assert!(pacer.guards_sound(&cpu));
        pacer.set_speed(CpuSpeed::Fixed(5000));
        assert!(!pacer.guards_sound(&cpu));
    }

    /// A game whose frame takes `frame` instructions and is shown at a
    /// retrace: at 1.5 million, 60 a second from 90,000 a ms on.
    struct Shooter {
        frame: u64,
        left: u64,
        shown: u64,
    }

    impl Default for Shooter {
        fn default() -> Self {
            Self {
                frame: 1_500_000,
                left: 0,
                shown: 0,
            }
        }
    }

    impl Shooter {
        fn ran(&mut self, bus: &mut Bus, ran: u64) {
            self.left += ran;
            if self.left >= self.frame {
                let retrace = bus.clock.now_ticks() / frame_ticks();
                if retrace > self.shown {
                    self.left -= self.frame;
                    self.shown = retrace;
                    bus.activity.swapped(1);
                } else {
                    self.left = self.frame;
                }
            }
        }
    }

    /// One frame of `cpu`'s program on a host that takes `ns_each` for an
    /// instruction, looked at every 10 ms, with the queue short if
    /// `short`. `ran` hears of the instructions run, a piece at a time.
    fn guarded_frame(
        cpu: &mut crate::cpu::Cpu,
        pacer: &mut Pacer,
        now: &mut Instant,
        (ns_each, short): (f64, bool),
        mut ran: impl FnMut(&mut Bus, u64),
    ) {
        cpu.bus.audio_feed.low = short && pacer.owed < MOST_OWED;
        let start = *now;
        let before = cpu.bus.clock.icount;
        let end = cpu.bus.clock.now_ticks() + frame_ticks();
        let mut guard = SoundGuard::new(&mut cpu.bus, start, 20_000);
        let mut looked = start;
        while cpu.bus.clock.now_ticks() < end {
            let run = cpu.bus.clock.cycles_per_ms() as u64 / 4;
            cpu.bus.clock.icount += run;
            ran(&mut cpu.bus, run);
            *now += Duration::from_nanos((run as f64 * ns_each) as u64);
            if *now - looked >= Duration::from_millis(10) {
                if let Some(speed) = guard.slower(&mut cpu.bus, *now) {
                    guard.slow_to(&mut cpu.bus, speed);
                }
                looked = *now;
            }
        }
        pacer.owe(guard.finish(&mut cpu.bus, *now));
        let executed = cpu.bus.clock.icount - before;
        if let Some(next) = pacer.end_cpu_frame(cpu, executed, *now - start, Duration::ZERO) {
            cpu.bus.set_cycles_per_ms(next);
        }
    }

    /// A load the host runs at a quarter of the speed of the code around
    /// it, with the queue short all along: after it, `Auto` is no lower
    /// than where the same load leaves it without the guard. (Told of the
    /// time the program lost, it kept Grom's level at 31 frames a second.)
    #[test]
    fn a_guarded_load_leaves_auto_the_speed_it_has_without_a_guard() {
        let after = |guarded: bool| {
            let (mut cpu, mut pacer) = boosted();
            let mut now = Instant::now();
            let costs = [(LOAD_NS * 4.0, 40), (LOAD_NS, 300)];
            for ns_each in costs.iter().flat_map(|&(ns, n)| std::iter::repeat_n(ns, n)) {
                let host = (ns_each, guarded);
                cpu.bus.activity.io_bytes += 250_000;
                guarded_frame(&mut cpu, &mut pacer, &mut now, host, |_, _| {});
            }
            (cpu.bus.clock.cycles_per_ms(), cpu.bus.audio_feed.held.batches)
        };
        let ((with, held), (without, none)) = (after(true), after(false));
        assert!(held > 20, "{held} batches slowed");
        assert_eq!(none, 0);
        assert!(with as f64 >= without as f64 * 0.98, "{with} against {without}");
    }

    /// A game that `Auto` found the speed of draws fewer frames an emulated
    /// second while its batches are slowed down. That says nothing of the
    /// speed `Auto` set, which the batches didn't run at: it stays.
    #[test]
    fn the_frames_of_slowed_batches_dont_move_the_speed() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        cpu.bus.set_cycles_per_ms(60_000);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        // As the program's frames are, which `batch_end` paces. No frame
        // here lags: with the guard, the time keeps up.
        pacer.wall_paced = true;
        let mut now = Instant::now();
        // The host runs 400,000 a ms.
        let mut shooter = Shooter::default();
        let mut game = |bus: &mut Bus, ran| shooter.ran(bus, ran);
        let host = 1e6 / 400_000.0;
        for _ in 0..3000 {
            guarded_frame(&mut cpu, &mut pacer, &mut now, (host, false), &mut game);
        }
        let settled = cpu.bus.clock.cycles_per_ms();
        assert!((80_000..200_000).contains(&settled), "{settled}");
        let mut speeds = Vec::new();
        for _ in 0..90 {
            guarded_frame(&mut cpu, &mut pacer, &mut now, (host * 12.0, true), &mut game);
            speeds.push(cpu.bus.clock.cycles_per_ms());
        }
        assert!(cpu.bus.audio_feed.held.batches > 80);
        for _ in 0..120 {
            guarded_frame(&mut cpu, &mut pacer, &mut now, (host, false), &mut game);
            speeds.push(cpu.bus.clock.cycles_per_ms());
        }
        speeds.dedup();
        assert_eq!(speeds, [settled]);
    }

    /// A game whose stalls slow some of its batches down every half second,
    /// for as long as it runs, at a speed too low for it: `Auto` still
    /// finds the speed it needs.
    #[test]
    fn a_game_that_stalls_again_and_again_still_gets_its_speed() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        cpu.bus.set_cycles_per_ms(60_000);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        pacer.wall_paced = true;
        let mut now = Instant::now();
        let mut game = Shooter::default();
        let host = 1e6 / 400_000.0;
        for frame in 0..60 * 60 {
            // Six frames in thirty take the host 25 times as long.
            let stalls = frame % 30 < 6;
            let host = if stalls { (host * 25.0, true) } else { (host, false) };
            let ran = |bus: &mut Bus, ran| game.ran(bus, ran);
            guarded_frame(&mut cpu, &mut pacer, &mut now, host, ran);
        }
        let share = cpu.bus.audio_feed.held.time.as_secs_f64() / 60.0;
        assert!(share > 0.1, "{share} of the time lost");
        let speed = cpu.bus.clock.cycles_per_ms();
        assert!((80_000..=400_000).contains(&speed), "{speed}");
    }

    /// The same stalls on a host that can't run the speed the game needs:
    /// the measurements taken in spite of them ask for more, and get no
    /// more than the host runs.
    #[test]
    fn a_game_that_stalls_gets_no_more_than_the_host_runs() {
        const HOST: f64 = 110_000.0;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        cpu.bus.set_cycles_per_ms(60_000);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        pacer.wall_paced = true;
        let mut now = Instant::now();
        // 60 frames a second would take 300,000 a ms.
        let mut game = Shooter {
            frame: 5_000_000,
            ..Shooter::default()
        };
        let mut most = 0;
        for frame in 0..60 * 60 {
            let stalls = frame % 30 < 6;
            let host = (1e6 / HOST * if stalls { 25.0 } else { 1.0 }, stalls);
            let ran = |bus: &mut Bus, ran| game.ran(bus, ran);
            guarded_frame(&mut cpu, &mut pacer, &mut now, host, ran);
            most = most.max(cpu.bus.clock.cycles_per_ms());
        }
        let share = cpu.bus.audio_feed.held.time.as_secs_f64() / 60.0;
        assert!(share > 0.05, "{share} of the time lost");
        assert!(most > 70_000, "it asked for more: {most}");
        assert!(most as f64 <= HOST, "{most}");
    }

    /// A frame blocked a second drops its backlog, as any frame that far
    /// behind does, but loses nothing of it, where it would have lost the
    /// second. (Longer than `GAP`, a backlog counts as a pause either way.)
    #[test]
    fn time_blocked_in_the_hosts_file_reads_is_not_lag() {
        let lost = |blocked: Duration| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let ms = Duration::from_millis;
            let start = Instant::now() - ms(1000);
            let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, start);
            pacer.ran = true;
            pacer.batch_end(&cpu.bus.clock, start);
            crate::hostio::take();
            crate::hostio::add(blocked);
            pacer.leave_out_blocked(&mut cpu, ms(1000));
            pacer.batch_end(&cpu.bus.clock, Instant::now());
            pacer.lost()
        };
        assert_eq!(lost(Duration::from_millis(1000)), Duration::ZERO);
        assert!(lost(Duration::ZERO) > Duration::from_millis(900));
    }

    /// A block shorter than `MAX_LAG` is caught up by the next batch, as
    /// any other time behind the wall clock is: the emulated time keeps to
    /// the wall clock, as a real PC's timer goes on while its program waits
    /// for the disk.
    #[test]
    fn time_blocked_in_the_hosts_file_reads_is_caught_up() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let ms = Duration::from_millis;
        let start = Instant::now() - ms(30);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, start);
        pacer.ran = true;
        pacer.batch_end(&cpu.bus.clock, start);
        crate::hostio::take();
        crate::hostio::add(ms(30));
        assert_eq!(pacer.leave_out_blocked(&mut cpu, ms(30)), Duration::ZERO);
        let end = pacer.batch_end(&cpu.bus.clock, Instant::now());
        assert!(end >= cpu.bus.clock.icount_at(duration_to_ticks(ms(30))));
        assert_eq!(pacer.lost(), Duration::ZERO);
    }

    fn a_range() -> CpuSpeed {
        CpuSpeed::parse("auto 20000-80000").unwrap()
    }

    /// The speed after each frame of a game in a frontend, which is told
    /// (`tells`) how late each leaves it, as `Core::run_frame` does: menus,
    /// loads that block, scenes the host runs half as fast from one frame
    /// to the next, pauses, and a state loaded.
    fn speeds_in_a_frontend(speed: CpuSpeed, tells: bool) -> Vec<u32> {
        struct Scene {
            frames: u32,
            /// The nanoseconds that an instruction takes the host.
            costs: f64,
            /// The instructions that a picture takes the game.
            picture: u64,
            protected: bool,
            loads: bool,
        }
        let scene = |frames, costs, picture, protected, loads| Scene {
            frames,
            costs,
            picture,
            protected,
            loads,
        };
        let scenes = [
            scene(600, 40.0, 60_000, false, false),
            scene(300, 14.0, 900_000, true, false),
            scene(200, 25.0, 40_000_000, true, true),
            scene(1500, 16.0, 1_400_000, true, false),
            scene(1500, 31.0, 1_800_000, true, false),
            scene(150, 60.0, 40_000_000, true, true),
            scene(1200, 12.0, 700_000, true, false),
            scene(900, 70.0, 1_500_000, true, false),
            scene(1500, 20.0, 1_000_000, true, false),
        ];
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(3000);
        let mut pacer = Pacer::new(speed, None, Instant::now());
        crate::hostio::take();
        let ms = |ms: f64| Duration::from_secs_f64(ms.max(0.0) / 1000.0);
        let (mut late, mut lost, mut drawn, mut noise) = (0.0, 0.0, 0, 1u32);
        let mut speeds = Vec::new();
        for (at, scene) in scenes.iter().enumerate() {
            cpu.pm_latched = scene.protected;
            for frame in 0..scene.frames {
                let paused = at == 3 && (700..760).contains(&frame);
                let jumped = at == 4 && frame == 900;
                if jumped {
                    pacer.rebase(&mut cpu.bus, Instant::now());
                }
                pacer.take_blocked();
                if tells {
                    let known = (!jumped && !paused).then(|| ms(late));
                    pacer.set_frontend_lag(known, ms(late * 1.5), ms(lost));
                }
                let speed = cpu.bus.clock.cycles_per_ms();
                let runs = if paused { 0 } else { speed as u64 * 16_667 / 1000 };
                cpu.bus.clock.icount += runs;
                drawn += runs;
                cpu.bus.activity.swapped(drawn / scene.picture);
                drawn %= scene.picture;
                // A tenth more or less for each frame, and now and then one
                // that takes twice as long.
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hitch = if noise >> 16 & 127 == 0 { 2.0 } else { 1.0 };
                let costs = scene.costs * (0.9 + (noise >> 24) as f64 / 1280.0) * hitch;
                let mut works = runs as f64 * costs / 1e6;
                if scene.loads && !paused {
                    cpu.bus.activity.io_bytes += 250_000;
                    if frame % 20 == 0 {
                        crate::hostio::add(ms(30.0));
                        works += 30.0;
                    }
                }
                let next = pacer.end_cpu_frame(&mut cpu, runs, ms(works), ms(2.0));
                if let Some(next) = next {
                    cpu.bus.set_cycles_per_ms(next);
                }
                late = f64::max(late + works + 2.0 - 16.667, 0.0);
                lost += f64::max(late - 64.0, 0.0);
                late = late.min(64.0);
                speeds.push(cpu.bus.clock.cycles_per_ms());
            }
        }
        speeds
    }

    /// Plain `auto` runs each frame of a game in a frontend at the speed
    /// that it does where nothing tells how late the machine is. A search
    /// that went by that kept fewer pictures than the estimate alone.
    #[test]
    fn plain_auto_in_a_frontend_goes_by_the_estimate_alone() {
        let auto = CpuSpeed::Auto(3000);
        let (told, untold) = (speeds_in_a_frontend(auto, true), speeds_in_a_frontend(auto, false));
        let differ = told.iter().zip(&untold).position(|(a, b)| a != b);
        assert_eq!(differ.map(|frame| (frame, told[frame], untold[frame])), None);
        // The game gets late enough in it to move a range.
        assert_ne!(speeds_in_a_frontend(a_range(), true), speeds_in_a_frontend(a_range(), false));
    }

    /// A frontend that paces the machine counts the time between two
    /// frames, which has what the first was blocked in the host's file
    /// reads. It can take that out, and the frame's own lag is without it.
    #[test]
    fn a_frontend_leaves_out_the_time_blocked_in_the_hosts_file_reads() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let ms = Duration::from_millis;
        let mut pacer = Pacer::new(a_range(), None, Instant::now());
        crate::hostio::take();
        pacer.set_frontend_lag(Some(ms(5)), Duration::ZERO, Duration::ZERO);
        crate::hostio::add(ms(300));
        pacer.end_cpu_frame(&mut cpu, 1000, ms(310), ms(1));
        assert_eq!(pacer.behind(&cpu.bus), ms(16));
        assert_eq!(pacer.take_blocked(), ms(300));
        assert_eq!(pacer.take_blocked(), Duration::ZERO);
    }

    /// What the machine lost at plain `auto`, which doesn't count it, says
    /// nothing of a range that the player sets after that.
    #[test]
    fn time_lost_before_a_range_is_set_is_not_the_ranges() {
        let ms = Duration::from_millis;
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        pacer.set_frontend_lag(Some(ms(5)), Duration::ZERO, ms(4000));
        assert_eq!(pacer.lost(), Duration::ZERO);
        pacer.set_speed(a_range());
        pacer.set_frontend_lag(Some(ms(5)), Duration::ZERO, ms(4060));
        assert_eq!(pacer.lost(), ms(60));
    }

    /// The program runs each batch up to the wall clock, so on a host too
    /// slow, each takes longer than the one before, until the backlog is
    /// dropped. One that runs two thirds of the speed as a game starts goes
    /// down in one step, before a measurement is in.
    #[test]
    fn a_start_too_fast_in_the_program_goes_down_in_one_step() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(80_000);
        let mut pacer = Pacer::new(a_range(), None, Instant::now());
        pacer.host.max = Some(82_000.0);
        pacer.wall_paced = true;
        crate::hostio::take();
        let ms = |ms: f64| Duration::from_secs_f64(ms / 1000.0);
        let frame = 16.667;
        let mut runs = frame;
        let step = (0..10).find_map(|_| {
            cpu.bus.clock.icount += (runs * 80_000.0) as u64;
            let takes = runs * 1.5;
            pacer.anchor_ticks = cpu.bus.clock.now_ticks();
            pacer.anchor_wall = Instant::now() - ms(takes);
            let next = pacer.end_cpu_frame(&mut cpu, 0, ms(takes), Duration::ZERO);
            // As `batch_end` does.
            runs = if takes > 50.0 {
                pacer.lose(duration_to_ticks(ms(takes - frame)), Duration::ZERO);
                frame
            } else {
                takes
            };
            next
        });
        assert!(
            step.is_some_and(|speed| (40_000..48_000).contains(&speed)),
            "{step:?}"
        );
    }

    /// The host kept up with a speed over its estimate, as the frontend's
    /// sound buffer said. That says nothing of a paused machine, nor of the
    /// first frames after the pause, which keep the speed. Where it goes on
    /// saying nothing, the estimate counts.
    #[test]
    fn a_pause_leaves_a_speed_over_the_estimate() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(60_000);
        let mut pacer = Pacer::new(a_range(), None, Instant::now());
        pacer.host.max = Some(20_000.0);
        let mut frame = |runs: u64| {
            cpu.bus.clock.icount += runs;
            pacer.set_frontend_lag(None, Duration::ZERO, Duration::ZERO);
            pacer.end_cpu_frame(&mut cpu, 0, Duration::ZERO, Duration::from_millis(1))
        };
        for _ in 0..2 * UNTOLD {
            assert_eq!(frame(0), None);
        }
        for _ in 0..UNTOLD {
            assert_eq!(frame(1_000_000), None);
        }
        assert_eq!(frame(1_000_000), Some(20_000));
    }

    /// Once slow frames cap a boost, a frame now and then whose other work
    /// takes long (a loading screen's present) leaves the cap: one such
    /// frame says nothing of the program's work, as it says nothing to the
    /// estimate (`HostEstimate::add`).
    #[test]
    fn a_present_now_and_then_leaves_a_capped_boost() {
        let (mut cpu, mut pacer) = boosted();
        let stall = LOAD_NS * 15.0;
        for _ in 0..4 {
            boosted_frame(&mut cpu, &mut pacer, stall, true);
        }
        let capped = cpu.bus.clock.cycles_per_ms();
        let present = Duration::from_millis(13);
        let mut speeds = Vec::new();
        // Short of the next measurement (`WINDOW_NS`).
        for frame in 0..9 {
            let overhead = if frame % 3 == 2 {
                present
            } else {
                Duration::ZERO
            };
            let (speed, _) = boosted_frame_with(&mut cpu, &mut pacer, LOAD_NS, true, overhead);
            speeds.push(speed);
        }
        assert!(pacer.auto.flat_out());
        assert!(speeds.iter().all(|&s| s == capped), "{capped}: {speeds:?}");
    }

    #[test]
    fn a_coarse_clock_never_makes_the_host_infinitely_fast() {
        // In a browser, a short batch can measure as having taken no time:
        // the host's speed comes from enough frames to time.
        let mut sample = HostSample::default();
        let ms = Duration::from_millis;
        let mut add = |executed, exec, overhead| sample.add(executed, 0, exec, overhead, u32::MAX);
        assert_eq!(add(50_000, Duration::ZERO, Duration::ZERO), None);
        assert_eq!(add(50_000, ms(1), Duration::ZERO), None);
        assert_eq!(add(100, ms(5), Duration::ZERO), None);
        for _ in 0..7 {
            assert_eq!(add(50_000, Duration::ZERO, ms(1)), None);
        }
        let (ns_per_instr, overhead_ns, per_run) = add(50_000, ms(9), ms(1)).unwrap();
        assert_eq!(ns_per_instr, 10_000_000.0 / 500_000.0);
        assert_eq!(overhead_ns, 800_000.0);
        assert_eq!(per_run, 1.0);
        // And starts over.
        assert_eq!(add(50_000, ms(1), Duration::ZERO), None);
    }

    /// The speed `max` settles at from 20,000 after 400 frames that each
    /// ran `executed` instructions and halted `halted` counts, in `exec`
    /// of the host's time, `service` of it in the built-in Windows'
    /// functions, with 1 ms of other work.
    fn max_after(executed: u64, halted: u64, exec: Duration, service: Duration) -> u32 {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        let mut pacer = Pacer::new(CpuSpeed::Max, None, Instant::now());
        cpu.bus.clock.set_cycles_per_ms(20_000);
        for _ in 0..400 {
            cpu.bus.clock.icount += executed + halted;
            cpu.bus.clock.idle += halted;
            // As `exec::win32_trap` adds it: once the pacer times them.
            if let Some(total) = &mut cpu.bus.service_time {
                *total += service;
            }
            let overhead = Duration::from_millis(1);
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, overhead) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
        }
        cpu.bus.clock.cycles_per_ms()
    }

    /// `max` with `core=auto` runs a real-mode program no faster than the
    /// interpreter did: Turbo Pascal's CRT unit fails from about 330,000
    /// on. Protected mode, big real mode and `core=dynamic` get what the
    /// host has.
    #[test]
    fn max_keeps_old_programs_to_what_the_interpreter_ran() {
        let settled = |core, protected, code386, big: bool| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            (cpu.core, cpu.pm_latched, cpu.code386) = (core, protected, code386);
            if big {
                let mut ds = *cpu.seg_cache(crate::cpu::Seg::DS);
                ds.limit = u32::MAX;
                cpu.set_seg_cache(crate::cpu::Seg::DS, ds);
            }
            let mut pacer = Pacer::new(CpuSpeed::Max, None, Instant::now());
            cpu.bus.clock.set_cycles_per_ms(20_000);
            for _ in 0..1000 {
                let executed = u64::from(cpu.bus.clock.cycles_per_ms()) * 16;
                cpu.bus.clock.icount += executed;
                // 1,000,000 instructions a ms.
                let exec = Duration::from_nanos(executed);
                if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, Duration::ZERO) {
                    cpu.bus.clock.set_cycles_per_ms(next);
                }
            }
            cpu.bus.clock.cycles_per_ms()
        };
        if crate::dynrec::usable() {
            assert_eq!(settled(CoreMode::Auto, false, 0, false), REAL_HOST_MOST);
            // One with 386 code, and one started after a program in big
            // real mode.
            assert_eq!(settled(CoreMode::Auto, false, 10_000, false), REAL_HOST_MOST);
            assert_eq!(settled(CoreMode::Auto, false, 0, true), REAL_HOST_MOST);
        }
        assert!(settled(CoreMode::Auto, true, 0, false) > 800_000);
        assert!(settled(CoreMode::Auto, false, 10_000, true) > 800_000);
        assert!(settled(CoreMode::Dynamic, false, 0, false) > 800_000);
        assert!(settled(CoreMode::Normal, false, 0, false) > 800_000);
    }

    /// `auto` hears of an old program each frame.
    #[test]
    fn auto_is_told_whether_an_old_program_runs() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(600_000);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        let ms = Duration::from_millis(1);
        for (core, most) in [(CoreMode::Normal, None), (CoreMode::Auto, Some(REAL_HOST_MOST))] {
            cpu.core = core;
            let next = pacer.end_cpu_frame(&mut cpu, 600_000, ms, Duration::ZERO);
            if core == CoreMode::Normal || crate::dynrec::usable() {
                assert_eq!(next, most, "{core:?}");
            }
        }
    }

    /// A program that waits for most of each frame and spends the time it
    /// runs in services (Omikron's movies: the decoder and the blits to
    /// the 3dfx card) calls them as often at any speed. Their time is the
    /// frame's own work, not its instructions': `max` goes up, where
    /// counted per instruction it took the speed down.
    #[test]
    fn max_counts_a_waiting_programs_services_as_the_frames_work() {
        let us = Duration::from_micros;
        let waiting = max_after(15_000, 300_000, us(5_600), us(5_500));
        assert!(waiting > 20_000, "{waiting}");
        let unseen = max_after(15_000, 300_000, us(5_600), Duration::ZERO);
        assert!(unseen < 20_000, "{unseen}");
    }

    /// A program that keeps the processor busy calls its services more
    /// often the faster it runs: their time counts as its instructions',
    /// and frames that overrun take the speed down.
    #[test]
    fn max_counts_a_busy_programs_services_as_its_instructions() {
        let ms = Duration::from_millis;
        // 333,340 instructions a frame at 20,000 in 33 ms, 30 of them in
        // services.
        let busy = 20_000 * 16_667 / 1000;
        assert!(max_after(busy, 0, ms(33), ms(30)) < 20_000);
        assert!(max_after(busy, 0, ms(3), ms(2)) > 20_000);
    }

    /// Run `frames` frames at `max` that each ran 100,000 instructions in
    /// 5 ms, with 1 ms of other work, and stalled `stalled` counts, of
    /// which the program let `yielded` pass saying it is idle.
    fn max_frames(
        cpu: &mut crate::cpu::Cpu,
        pacer: &mut Pacer,
        frames: u32,
        stalled: u64,
        yielded: u64,
    ) {
        for _ in 0..frames {
            cpu.bus.clock.icount += 100_000 + stalled;
            cpu.bus.clock.stalled += stalled;
            cpu.bus.yielded += yielded;
            let (exec, overhead) = (Duration::from_millis(5), Duration::from_millis(1));
            if let Some(next) = pacer.end_cpu_frame(cpu, 100_000, exec, overhead) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
        }
    }

    /// A machine and a pacer at `max` from 20,000.
    fn at_max() -> (Box<crate::cpu::Cpu>, Pacer) {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        cpu.bus.clock.set_cycles_per_ms(20_000);
        (cpu, Pacer::new(CpuSpeed::Max, None, Instant::now()))
    }

    /// The speed `max` settles at from 20,000 after 400 frames
    /// (`max_frames`).
    fn max_with_stalls(stalled: u64, yielded: u64) -> u32 {
        let (mut cpu, mut pacer) = at_max();
        max_frames(&mut cpu, &mut pacer, 400, stalled, yielded);
        cpu.bus.clock.cycles_per_ms()
    }

    /// Counts that pass stalled (a 3dfx card's FIFO full behind a swap
    /// that waits for the retrace, #3801) take none of the host's time:
    /// the speed it keeps up with is that much higher, up to
    /// `MOST_PER_RUN` times what it runs. Those a program let pass saying
    /// it is idle (INT 2Fh AX=1680h) are a wait, as a halt is, and raise
    /// nothing.
    #[test]
    fn stalled_counts_raise_the_hosts_speed() {
        let none = max_with_stalls(0, 0) as f64;
        let some = max_with_stalls(60_000, 0) as f64 / none;
        assert!((some - 1.6).abs() < 0.02, "{some}");
        let most = max_with_stalls(1_000_000, 0) as f64 / none;
        assert!((most - MOST_PER_RUN).abs() < 0.02, "{most}");
        let yielded = max_with_stalls(60_000, 60_000) as f64 / none;
        assert!((yielded - 1.0).abs() < 0.02, "{yielded}");
    }

    /// A state loaded forward makes the clock's counts jump (`rebase`):
    /// the stalls of the jump aren't a frame's, and the speed stays.
    #[test]
    fn a_state_loaded_forward_keeps_the_hosts_speed() {
        let (mut cpu, mut pacer) = at_max();
        max_frames(&mut cpu, &mut pacer, 400, 0, 0);
        let settled = cpu.bus.clock.cycles_per_ms();
        cpu.bus.clock.icount += 1_000_000_000;
        cpu.bus.clock.stalled += 1_000_000_000;
        pacer.rebase(&mut cpu.bus, Instant::now());
        max_frames(&mut cpu, &mut pacer, 4, 0, 0);
        assert_eq!(cpu.bus.clock.cycles_per_ms(), settled);
    }

    #[test]
    fn the_time_stamp_counter_counts_instructions_at_a_fixed_speed() {
        let mut clock = Clock::new(1000);
        clock.icount = 5000;
        assert_eq!(clock.tsc(), 5000);
        // A speed set by hand changes the counter's rate with it.
        clock.set_cycles_per_ms(3000);
        clock.icount = 8000;
        assert_eq!(clock.tsc(), 8000);
    }

    #[test]
    fn the_time_stamp_counter_keeps_its_rate_while_the_speed_changes() {
        // 3DMark 2000 measures the counter's rate once and times its
        // frames with it: at max the rate must not follow the speed.
        let mut clock = Clock::new(10_000);
        clock.icount = 1000;
        clock.set_tsc_hz(Some(200_000_000));
        assert_eq!(clock.tsc(), 1000, "it goes on from where it was");
        // 1 ms at 10000 instructions a ms.
        clock.icount += 10_000;
        assert_eq!(clock.tsc(), 1000 + 200_000);
        // 1 ms at 50000 counts as much, and at 3000.
        clock.set_cycles_per_ms(50_000);
        clock.icount += 50_000;
        assert_eq!(clock.tsc(), 1000 + 400_000);
        clock.set_cycles_per_ms(3000);
        clock.icount += 1500;
        assert_eq!(clock.tsc(), 1000 + 500_000);
        // It never goes back, however the rate rounds.
        clock.set_cycles_per_ms(7);
        let mut last = clock.tsc();
        for _ in 0..20 {
            clock.icount += 1;
            assert!(clock.tsc() > last);
            last = clock.tsc();
            clock.set_cycles_per_ms(if clock.cycles_per_ms() == 7 { 13 } else { 7 });
        }
        // Back to counting instructions, from there on.
        clock.set_tsc_hz(None);
        clock.icount += 10;
        assert_eq!(clock.tsc(), last + 10);
    }

    #[test]
    fn unpaced_frames_run_their_chunk_and_dont_wait_for_the_wall_clock() {
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        // Paced, a frame with no wall time behind it runs nothing.
        assert_eq!(pacer.batch_end(&clock, start), clock.icount);

        // Unpaced: 10 ms (10,000 instructions at 1000 a ms) each frame,
        // with the wall clock standing still.
        pacer.set_unpaced(Duration::from_millis(10));
        for frame in 1..=30u64 {
            let end = pacer.batch_end(&clock, start);
            assert_eq!(end, frame * 10_000, "frame {}", frame);
            clock.icount = end;
        }
        // And no frame waits for its turn: paced, 60 frames take a second.
        let before = Instant::now();
        for _ in 0..60 {
            pacer.wait_for_next_frame(false, |_| panic!("a frame that ran waited"));
        }
        assert!(before.elapsed() < FRAME * 30, "waited {:?}", before.elapsed());
    }

    /// A frame of a paused machine in an unpaced run waits a frame, through
    /// the front end's `idle`, which a debug request ends early. Without
    /// this, the frames of a paused machine didn't wait at all, and kept a
    /// host processor busy for as long as it stayed paused. A paced frame
    /// keeps its own sleep and never calls `idle`.
    #[test]
    fn an_unpaced_frame_of_a_waiting_machine_waits_a_frame_through_idle() {
        let start = Instant::now();
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        pacer.set_unpaced(Duration::from_millis(10));
        let mut asked = None;
        pacer.wait_for_next_frame(true, |wait| asked = Some(wait));
        assert_eq!(asked, Some(FRAME));

        // Paced, the frame sleeps to its turn, a frame after the anchor.
        let anchor = Instant::now();
        let mut paced = Pacer::new(CpuSpeed::Fixed(1000), None, anchor);
        paced.wait_for_next_frame(true, |_| panic!("a paced frame waited through idle"));
        assert!(anchor.elapsed() >= FRAME, "waited {:?}", anchor.elapsed());
    }

    #[test]
    fn fast_forward_runs_ahead_and_goes_on_from_there() {
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        // Normally a frame of wall time is a frame of emulated time.
        let frame_ticks = duration_to_ticks(FRAME);
        let end = pacer.batch_end(&clock, start + FRAME);
        assert!(end.abs_diff(clock.icount_at(frame_ticks)) <= 1);

        // Fast forward: eight frames each time, whatever the wall clock.
        pacer.set_fast_forward(true, &clock, start);
        for _ in 0..10 {
            let end = pacer.batch_end(&clock, start + FRAME);
            let target = clock.icount_at(clock.now_ticks() + frame_ticks * FAST_FORWARD_FRAMES as u64);
            assert_eq!(end, target);
            clock.icount = end;
        }
        let ahead = clock.now_ticks();
        assert!(ahead >= frame_ticks * 80);

        // Released, emulated time goes on from where it got to: the next
        // frame runs a frame, not nothing until the wall clock catches up.
        let now = start + FRAME * 2;
        pacer.set_fast_forward(false, &clock, now);
        let end = pacer.batch_end(&clock, now + FRAME);
        let ran = clock.icount_at(ahead + frame_ticks).abs_diff(end);
        assert!(ran <= 1, "{} instructions off a frame", ran);
    }

    #[test]
    fn retrace_pacing_runs_each_batch_past_a_retrace_due_a_frame_apart() {
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        let refresh = CrtTiming::VGA_400;
        let frame = refresh.frame_ns();
        let mut now = start;
        let mut last: Option<(Instant, u64)> = None;
        for _ in 0..20 {
            let end = pacer.retrace_batch_end(&clock, &refresh, now);
            clock.icount = end;
            let retraces = refresh.retraces(clock.now_ns());
            let (at, _) = pacer.deadline.expect("a deadline");
            if let Some((last_at, last_retraces)) = last {
                // One retrace per batch, each due a 70 Hz frame after the last.
                assert_eq!(retraces, last_retraces + 1);
                let apart = (at - last_at).as_nanos() as i64;
                assert!((apart - frame as i64).abs() < 2000, "{} ns apart", apart);
            }
            // The batch ends just past the picture's start, after the
            // retrace.
            assert!(clock.now_ns() % frame < PICTURE_TAKEN_NS - 2000);
            assert_eq!(pacer.period, Duration::from_nanos(frame));
            last = Some((at, retraces));
            // The frame is shown at its deadline; the next starts then.
            now = at + Duration::from_micros(300);
        }
    }

    #[test]
    fn a_batch_never_ends_in_the_blanking_after_a_retrace() {
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        let refresh = CrtTiming::VGA_400;
        let frame = refresh.frame_ns();
        let mut moved = 0;
        // 60 Hz host frames against a 70 Hz display, through every phase.
        for n in 1..2000u64 {
            let now = start + Duration::from_nanos(n * 16_666_667);
            let plain = pacer.batch_end(&clock, now);
            let end = clock.past_blanking(plain, &refresh);
            assert!(end >= plain);
            if end > plain {
                // Held: to the picture's first line, and no further.
                moved += 1;
                assert_eq!(clock.ns_at(end) % frame / 1000, 0);
            }
            clock.icount = end;
            assert_eq!(refresh.blanking_end(clock.now_ns()), None);
            // Emulated time stays within the blanking of the wall clock.
            let behind = (now - start).as_nanos() as i64 - clock.now_ns() as i64;
            assert!(behind.abs() < (frame / 8) as i64, "{} ns", behind);
        }
        assert!(moved > 0);
    }

    #[test]
    fn retrace_pacing_skips_retraces_a_slow_host_missed() {
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        let refresh = CrtTiming::VGA_400;
        clock.icount = pacer.retrace_batch_end(&clock, &refresh, start);
        let first = refresh.retraces(clock.now_ns());
        let (at, _) = pacer.deadline.unwrap();
        // The host took two and a half frames more: the batch runs to the
        // retrace after the wall clock, not the next one.
        let late = at + Duration::from_nanos(refresh.frame_ns() * 5 / 2);
        clock.icount = pacer.retrace_batch_end(&clock, &refresh, late);
        assert_eq!(refresh.retraces(clock.now_ns()), first + 3);
        let (next, _) = pacer.deadline.unwrap();
        assert!(next >= late);
    }

    /// What it takes a host to run an emulated second, in seconds, after so
    /// many of its own.
    type Cost = fn(f64) -> f64;

    /// A made-up host for a machine at a fixed speed (`run`).
    struct MadeUp {
        cost: Cost,
        /// For each batch: the work before its picture, and the picture.
        batch: Duration,
        picture: Duration,
        /// The seconds after which it stops for 100 ms.
        hiccups: &'static [f64],
    }

    impl Default for MadeUp {
        fn default() -> Self {
            Self {
                cost: |_| 0.5,
                batch: Duration::from_micros(200),
                picture: Duration::from_micros(400),
                hiccups: &[],
            }
        }
    }

    /// Ten seconds of it, from the third on, when a host that is behind
    /// has settled into it.
    #[derive(Debug, PartialEq)]
    struct Seen {
        /// The emulated seconds and the pictures for one of the host's,
        /// and the share of it that it slept.
        speed: f64,
        pictures: f64,
        idle: f64,
        /// The longest time from a batch to the next.
        gap: Duration,
    }

    impl MadeUp {
        /// With the desktop's pacing, or with `each` false as before
        /// `show_each_frame`.
        fn run(&self, each: bool) -> Seen {
            let start = Instant::now();
            let from = start + Duration::from_secs(3);
            let mut clock = Clock::new(100_000);
            let mut pacer = Pacer::new(CpuSpeed::Fixed(100_000), None, start);
            pacer.each_frame = each;
            let mut now = start;
            let mut hiccups = self.hiccups.iter();
            let mut hiccup = hiccups.next();
            let mut begun = None;
            let (mut pictures, mut idle, mut gap) = (0, Duration::ZERO, Duration::ZERO);
            while now < from + Duration::from_secs(10) {
                let (at, before) = (now, clock.now_ns());
                let end = pacer.batch_end(&clock, now);
                clock.icount = end.max(clock.icount);
                let ran = Duration::from_nanos(clock.now_ns() - before);
                let since = (now - start).as_secs_f64();
                let mut running = ran.mul_f64((self.cost)(since));
                if hiccup.is_some_and(|&at| since > at) {
                    hiccup = hiccups.next();
                    running += Duration::from_millis(100);
                }
                now += running + self.batch + self.picture;
                pacer.frame_took(&clock, running, self.batch + self.picture);
                // `end_frame`'s.
                pacer.ran = !ran.is_zero();
                let slept = pacer.until_next_frame(now);
                now += slept;
                if begun.is_some() {
                    pictures += 1;
                    idle += slept;
                    gap = gap.max(now - at);
                } else if now >= from {
                    begun = Some((now, clock.now_ns()));
                }
            }
            let (begun, ns) = begun.unwrap();
            let wall = (now - begun).as_secs_f64();
            Seen {
                speed: (clock.now_ns() - ns) as f64 / 1e9 / wall,
                pictures: f64::from(pictures) / wall,
                idle: idle.as_secs_f64() / wall,
                gap,
            }
        }
    }

    #[test]
    fn a_host_always_behind_shows_each_frame_it_runs() {
        // A few percent behind, far behind, and with dearer pictures.
        let costs: [(Cost, u64); 3] = [(|_| 1.02, 400), (|_| 1.4, 400), (|_| 1.02, 600)];
        for (n, (cost, picture)) in costs.into_iter().enumerate() {
            let host = MadeUp {
                cost,
                picture: Duration::from_micros(picture),
                ..MadeUp::default()
            };
            let (before, now) = (host.run(false), host.run(true));
            let seen = format!("{n} {before:?} {now:?}");
            assert!(now.pictures > 60.0 * now.speed * 0.97, "{seen}");
            assert!(before.pictures < 60.0 * before.speed * 0.8, "{seen}");
            assert!(now.speed > before.speed * 0.97, "{seen}");
            assert!(now.gap < before.gap / 2, "{seen}");
        }
    }

    #[test]
    fn a_host_that_keeps_up_runs_as_before() {
        // With time to spare, and only just: from 0.95 on it keeps up by
        // showing fewer pictures, which it has to go on with.
        let costs: [Cost; 5] = [|_| 0.3, |_| 0.9, |_| 0.95, |_| 0.965, |_| 0.975];
        for (n, cost) in costs.into_iter().enumerate() {
            for hiccups in [&[][..], &[5.0], &[4.0, 4.3, 7.0, 9.5, 12.0]] {
                let host = MadeUp {
                    cost,
                    picture: Duration::from_micros(700),
                    hiccups,
                    ..MadeUp::default()
                };
                let now = host.run(true);
                assert_eq!(now, host.run(false), "{n} {hiccups:?}");
                // 100 ms of the ten seconds for each hiccup.
                let least = 0.996 - 0.012 * hiccups.len() as f64;
                assert!(now.speed > least, "{n} {hiccups:?} {now:?}");
            }
        }
    }

    #[test]
    fn a_host_that_keeps_up_again_goes_back_to_whole_batches() {
        // Two heavy seconds, and then a scene that it keeps up with, but
        // not with a picture for each frame.
        let host = MadeUp {
            cost: |at| if at < 2.0 { 1.3 } else { 0.975 },
            batch: Duration::from_micros(500),
            picture: Duration::from_micros(400),
            ..MadeUp::default()
        };
        let now = host.run(true);
        assert!(now.speed > 0.99, "{now:?}");
    }

    #[test]
    fn a_host_behind_with_dear_pictures_runs_as_before() {
        // A driver that waits for the display in the present, say. A
        // picture for each frame would take the speed to 0.55.
        let host = MadeUp {
            cost: |_| 1.02,
            picture: Duration::from_millis(13),
            ..MadeUp::default()
        };
        assert_eq!(host.run(true), host.run(false));
    }

    /// `pacer` after `count` batches of 17 ms, with what `cost` says each
    /// takes for a second of it and 800 us for the batch besides.
    fn batches(pacer: &mut Pacer, clock: &mut Clock, count: u32, cost: impl Fn(u32) -> f64) {
        for n in 0..count {
            clock.icount += 17_000;
            let running = Duration::from_millis(17).mul_f64(cost(n));
            pacer.frame_took(clock, running, Duration::from_micros(800));
            pacer.ran = true;
        }
    }

    /// A pacer that goes a frame at a time, and its clock and time.
    fn behind() -> (Pacer, Clock, Instant) {
        let start = Instant::now();
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        pacer.show_each_frame();
        let mut clock = Clock::new(1000);
        batches(&mut pacer, &mut clock, 60, |_| 1.1);
        let lag = duration_to_ticks(MAX_LAG) + 1;
        pacer.drops(lag, start);
        assert_eq!(pacer.each_batch(), None);
        let now = start + Duration::from_secs(1);
        pacer.drops(lag, now);
        assert_eq!(pacer.each_batch(), Some(FRAME));
        (pacer, clock, now)
    }

    #[test]
    fn only_a_host_too_slow_for_a_fixed_speed_goes_a_frame_at_a_time() {
        let (pacer, mut clock, now) = behind();
        let lag = duration_to_ticks(MAX_LAG) + 1;
        let cost = pacer.cost;
        for (speed, ran, lag, each) in [
            (CpuSpeed::Fixed(1000), true, lag, true),
            (CpuSpeed::Auto(1000), true, lag, false),
            (CpuSpeed::Max, true, lag, false),
            // After a pause, and after the frontend stopped.
            (CpuSpeed::Fixed(1000), false, lag, false),
            (CpuSpeed::Fixed(1000), true, duration_to_ticks(GAP), false),
        ] {
            let mut pacer = Pacer::new(speed, None, now);
            pacer.show_each_frame();
            pacer.cost.until = clock.now_ns();
            batches(&mut pacer, &mut clock, 60, |_| 1.1);
            pacer.ran = ran;
            pacer.drops(lag, now);
            pacer.drops(lag, now);
            assert_eq!(pacer.each_batch().is_some(), each, "{speed:?} {ran}");
            // Another speed is measured afresh.
            pacer.set_speed(CpuSpeed::Fixed(900));
            assert_eq!(pacer.each_batch(), None);
        }
        assert!(cost.too_slow());
    }

    #[test]
    fn hiccups_dont_make_a_host_slow_and_bursts_do() {
        let start = Instant::now();
        let slow = |cost: &dyn Fn(u32) -> f64| {
            let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
            let mut clock = Clock::new(1000);
            batches(&mut pacer, &mut clock, 100, cost);
            pacer.cost.too_slow()
        };
        assert!(!slow(&|_| 0.98));
        assert!(!slow(&|n| if n == 70 || n == 90 { 7.0 } else { 0.98 }));
        // A frame worked out in one batch of three, the rest halted.
        assert!(slow(&|n| if n % 3 == 0 { 3.1 } else { 0.0 }));
        assert!(!slow(&|n| if n % 3 == 0 { 2.8 } else { 0.0 }));
    }

    #[test]
    fn a_backlog_is_run_in_frames_one_after_the_other() {
        let (mut pacer, mut clock, now) = behind();
        pacer.anchor_wall = now;
        pacer.anchor_ticks = clock.now_ticks();
        let from = clock.now_ns();
        let now = now + Duration::from_millis(45);
        for (ends, more) in [(16_667, true), (33_333, true), (45_000, false)] {
            clock.icount = pacer.batch_end(&clock, now);
            let ran = (clock.now_ns() - from) as i64 / 1000;
            assert!((ran - ends).abs() < 2000, "{ran} {ends}");
            assert_eq!(pacer.until_next_frame(now).is_zero(), more);
        }
    }

    #[test]
    fn the_wait_for_a_deadline_is_reported() {
        // The frontend leaves it out of the frame's work.
        let start = Instant::now();
        let mut clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        clock.icount = pacer.retrace_batch_end(&clock, &CrtTiming::VGA_400, start);
        let (at, _) = pacer.deadline.unwrap();
        let waited = pacer.wait_to_present(&clock);
        assert!(pacer.presented && Instant::now() >= at);
        // About a 70 Hz frame.
        assert!(waited > Duration::from_millis(5), "{:?}", waited);
    }

    #[test]
    fn retrace_pacing_waits_only_for_a_batch_that_got_there() {
        let start = Instant::now();
        let clock = Clock::new(1000);
        let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
        let refresh = CrtTiming::VGA_400;
        // Stopped short (a breakpoint): no waiting, and the next frame
        // comes at the usual pace.
        pacer.retrace_batch_end(&clock, &refresh, start);
        assert!(pacer.wait_to_present(&clock) < Duration::from_millis(5));
        assert!(!pacer.presented);
        // Fast forwarding: no deadline at all.
        pacer.set_fast_forward(true, &clock, start);
        pacer.retrace_batch_end(&clock, &refresh, start);
        assert!(pacer.deadline.is_none());
        assert_eq!(pacer.period, FRAME);
    }

    #[test]
    fn the_speed_steps_by_a_tenth() {
        assert_eq!(CpuSpeed::Fixed(20_000).stepped(20_000, true), CpuSpeed::Fixed(22_000));
        assert_eq!(CpuSpeed::Fixed(20_000).stepped(20_000, false), CpuSpeed::Fixed(18_000));
        // Slower from max starts where max got to; faster stays max.
        assert_eq!(CpuSpeed::Max.stepped(123_456, false), CpuSpeed::Fixed(111_200));
        assert_eq!(CpuSpeed::Max.stepped(50_000, true), CpuSpeed::Max);
        // Auto goes either way from where it got to.
        let range = CpuSpeed::parse("AUTO 10000-60000").unwrap();
        assert_eq!(range, CpuSpeed::Range(SpeedRange::new(10_000, 60_000).unwrap()));
        assert_eq!((range.to_string().as_str(), range.initial_cycles()), ("auto 10000-60000", 10_000));
        assert_eq!(range.stepped(40_000, true), CpuSpeed::Fixed(44_000));
        for bad in ["auto 60000-10000", "10000-60000", "auto 10000-", "max 10000-60000"] {
            assert!(CpuSpeed::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(CpuSpeed::Auto(3000).stepped(40_000, true), CpuSpeed::Fixed(44_000));
        assert_eq!(CpuSpeed::Auto(3000).stepped(40_000, false), CpuSpeed::Fixed(36_000));
        // No slower than the slowest.
        assert_eq!(CpuSpeed::Fixed(150).stepped(150, false), CpuSpeed::Fixed(MIN_CYCLES));
        assert_eq!(CpuSpeed::Fixed(MIN_CYCLES).stepped(MIN_CYCLES, false), CpuSpeed::Fixed(MIN_CYCLES));
    }

    /// A game whose profile says `max` starts from the prompt, which runs
    /// at `auto`'s 3000. Going up from there took a fast host 25 seconds.
    #[test]
    fn a_switch_to_max_starts_no_slower_than_a_machine_at_max() {
        let start = CpuSpeed::Max.initial_cycles();
        assert_eq!(
            CpuSpeed::Max.switched_from(AUTO_REAL_MODE_CYCLES),
            Some(start)
        );
        // One that runs faster already goes on from there.
        assert_eq!(CpuSpeed::Max.switched_from(start), None);
        assert_eq!(CpuSpeed::Max.switched_from(180_000), None);
        assert_eq!(CpuSpeed::Fixed(9000).switched_from(180_000), Some(9000));
        assert_eq!(CpuSpeed::Auto(3000).switched_from(180_000), None);
    }

    /// The speeds after each frame at `max`, from 800,000, of a program
    /// that keeps the processor busy on a host that has room for `host(n)`
    /// instructions a ms in frame n, and stalls for `stall(n)` in it, and
    /// how often the speed went straight down.
    fn speeds_at_max(
        frames: u32,
        host: impl Fn(u32) -> f64,
        stall: impl Fn(u32) -> Duration,
    ) -> (Vec<u32>, u64) {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.pm_latched = true;
        let mut pacer = Pacer::new(CpuSpeed::Max, None, Instant::now());
        cpu.bus.clock.set_cycles_per_ms(800_000);
        crate::hostio::take();
        let speeds = (0..frames)
            .map(|frame| {
                let speed = cpu.bus.clock.cycles_per_ms();
                let ran = (speed as f64 * FRAME.as_secs_f64() * 1000.0) as u64;
                let ns = ran as f64 * 1e6 * MAX_BUSY_SHARE / host(frame);
                cpu.bus.clock.icount += ran;
                let exec = Duration::from_nanos(ns as u64) + stall(frame);
                if let Some(next) = pacer.end_cpu_frame(&mut cpu, ran, exec, Duration::ZERO) {
                    cpu.bus.clock.set_cycles_per_ms(next);
                }
                cpu.bus.clock.cycles_per_ms()
            })
            .collect();
        (speeds, cpu.bus.max_counts.falls)
    }

    /// Stalls of 100 ms for `speeds_at_max`, in the frames from 10 to 19.
    fn ten_stalls(frame: u32) -> Duration {
        if (10..20).contains(&frame) {
            Duration::from_millis(100)
        } else {
            Duration::ZERO
        }
    }

    /// World Hockey '95's sound broke up while `max` came down by a tenth a
    /// frame to an eighth of its speed (#5545).
    #[test]
    fn max_follows_a_host_that_breaks_down_and_comes_back() {
        let near = |speed: u32, host: f64| (speed as f64 / host - 1.0).abs() < 0.02;
        let hard = 10..100;
        let scene = |frame| {
            if hard.contains(&frame) {
                100_000.0
            } else {
                800_000.0
            }
        };
        let (speeds, falls) = speeds_at_max(120, scene, |_| Duration::ZERO);
        assert!(near(speeds[9], 800_000.0), "{speeds:?}");
        assert!(near(speeds[11], 100_000.0), "{speeds:?}");
        assert!(near(speeds[99], 100_000.0), "{speeds:?}");
        // Frames as short as the first ones after it are measured several at
        // a time (`HOST_SAMPLE`). A tenth a measurement gets to 133,100.
        assert!(near(speeds[118], 800_000.0), "{speeds:?}");
        assert_eq!(falls, 1);
    }

    /// One slow frame, as from another program that wakes up, lowers the
    /// speed by a tenth, and the next takes it nearly back. Followed at
    /// once, it would leave a tenth of the speed.
    #[test]
    fn one_slow_frame_does_not_take_max_far_down() {
        let host = |frame| if frame == 10 { 80_000.0 } else { 800_000.0 };
        let (speeds, falls) = speeds_at_max(30, host, |_| Duration::ZERO);
        let least = *speeds.iter().min().unwrap();
        assert!(least >= 719_000, "{speeds:?}");
        assert!(speeds[11..].iter().all(|&s| s > 780_000), "{speeds:?}");
        assert_eq!(falls, 0);
    }

    /// Two slow frames with quick ones between them, in a program that waits
    /// for most of each frame, aren't a breakdown. The quick ones are too
    /// short to be measured by themselves. With the two taken as in a row,
    /// the speed went to 32,600, where the program had too little for its
    /// work for 27 frames.
    #[test]
    fn slow_frames_with_quick_ones_between_do_not_take_max_far_down() {
        let (mut cpu, mut pacer) = at_max();
        cpu.bus.clock.set_cycles_per_ms(800_000);
        crate::hostio::take();
        let mut speeds = Vec::new();
        for frame in 0..60 {
            let speed = cpu.bus.clock.cycles_per_ms();
            let room = (speed as f64 * FRAME.as_secs_f64() * 1000.0) as u64;
            // A tenth of a frame at 800,000, in 1.4 ms of the host's time.
            let ran = room.min(1_333_000);
            cpu.bus.clock.icount += room;
            cpu.bus.clock.idle += room - ran;
            let ns = ran as f64 * 1e6 * MAX_BUSY_SHARE / 800_000.0;
            let mut exec = Duration::from_nanos(ns as u64);
            if frame == 10 || frame == 13 {
                exec += Duration::from_millis(100);
            }
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, ran, exec, Duration::ZERO) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
            speeds.push(cpu.bus.clock.cycles_per_ms());
        }
        assert!(speeds.iter().all(|&s| s > 640_000), "{speeds:?}");
        assert!(speeds[59] > 780_000, "{speeds:?}");
    }

    /// Two bursts of work five seconds apart, as a player's clicks that
    /// each draw a window for the first time, in a program that waits for
    /// the next one in between. No measurement takes the frames it waits
    /// in. With the two taken as in a row, the speed went to 12,750, and
    /// stayed there until the program had more to do.
    #[test]
    fn work_far_apart_in_a_waiting_program_does_not_take_max_far_down() {
        let (mut cpu, mut pacer) = at_max();
        cpu.bus.clock.set_cycles_per_ms(800_000);
        crate::hostio::take();
        for frame in 0..400 {
            let room = cpu.bus.clock.cycles_per_ms() as u64 * 16;
            let (ran, ms) = match frame {
                60 | 360 => (300_000, 20),
                _ => (3_000, 1),
            };
            cpu.bus.clock.icount += room;
            cpu.bus.clock.idle += room - ran;
            let exec = Duration::from_millis(ms);
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, ran, exec, Duration::ZERO) {
                cpu.bus.clock.set_cycles_per_ms(next);
            }
        }
        let speed = cpu.bus.clock.cycles_per_ms();
        assert!(speed > 640_000, "{speed}");
        assert_eq!(cpu.bus.max_counts.falls, 0);
    }

    /// A light frame now and then in a scene that broke the speed down
    /// raises it by a tenth. Taken as the way back, each made the two
    /// frames after it 1.8 and 1.6 times as long.
    #[test]
    fn a_light_frame_in_a_hard_scene_leaves_max_near_its_speed() {
        let host = |frame: u32| {
            if frame < 10 || frame.is_multiple_of(5) {
                800_000.0
            } else {
                100_000.0
            }
        };
        let (speeds, falls) = speeds_at_max(200, host, |_| Duration::ZERO);
        assert!(speeds[12..].iter().all(|&s| s <= 111_000), "{speeds:?}");
        assert_eq!(falls, 1);
    }

    /// Stalls in a row take the speed down as a breakdown does, but the
    /// next measurement takes it back, within four frames however many or
    /// long they were. Two of 500 ms left it at a fortieth for 29 frames
    /// where the measurement had to add up `HOST_SAMPLE`, and three of
    /// 100 ms took 21 where only the measurement right after the fall could
    /// take it back.
    #[test]
    fn stalls_in_a_row_leave_max_low_for_a_few_frames_only() {
        for (count, ms) in [(2, 100), (3, 100), (2, 500), (4, 500)] {
            let stalls = |frame: u32| {
                if (10..10 + count).contains(&frame) {
                    Duration::from_millis(ms)
                } else {
                    Duration::ZERO
                }
            };
            let (speeds, falls) = speeds_at_max(40, |_| 800_000.0, stalls);
            assert_eq!(falls, 1);
            assert!(speeds[11] < 200_000, "{speeds:?}");
            let back = &speeds[13 + count as usize..];
            assert!(
                back.iter().all(|&s| s > 780_000),
                "{count} of {ms} ms: {speeds:?}"
            );
        }
    }

    /// The same again soon after, too. While a second fall was taken for a
    /// way back that came too soon, it left the speed at a fortieth for 29
    /// frames, and where the speed is held under what the host has, for 7
    /// seconds.
    #[test]
    fn a_second_pair_of_stalls_soon_after_leaves_max_low_for_a_few_frames_only() {
        let stalls = |frame| match frame {
            10 | 11 | 100 | 101 => Duration::from_millis(500),
            _ => Duration::ZERO,
        };
        let (speeds, falls) = speeds_at_max(140, |_| 800_000.0, stalls);
        assert_eq!(falls, 2);
        let low = speeds.iter().filter(|&&s| s < 400_000).count();
        assert!(low <= 10, "{low}: {speeds:?}");
    }

    /// The first frame after two stalls takes a little longer, as with the
    /// host's caches cold, so that the measurement doesn't ask for most of
    /// the speed before. The next ones are short too. With `HOST_SAMPLE` to
    /// add up, the speed stayed low for 56 frames.
    #[test]
    fn a_slow_frame_after_stalls_leaves_max_low_for_a_few_frames_only() {
        let stalls = |frame| match frame {
            10 | 11 => Duration::from_millis(500),
            12 => Duration::from_millis(1),
            _ => Duration::ZERO,
        };
        let (speeds, falls) = speeds_at_max(100, |_| 800_000.0, stalls);
        assert_eq!(falls, 1);
        let low = speeds.iter().filter(|&&s| s < 400_000).count();
        assert!(low <= 25, "{low}: {speeds:?}");
    }

    /// Stalls in a scene that is hard already leave its speed low for a few
    /// frames only, too. Measured against the speed before the scene, they
    /// looked like a breakdown for 18 frames.
    #[test]
    fn stalls_in_a_hard_scene_take_max_back_to_the_scenes_speed() {
        let host = |frame| if frame < 10 { 800_000.0 } else { 200_000.0 };
        let stalls = |frame| match frame {
            100 | 101 => Duration::from_millis(100),
            _ => Duration::ZERO,
        };
        let (speeds, falls) = speeds_at_max(140, host, stalls);
        assert_eq!(falls, 2);
        assert!(speeds[101] < 50_000, "{speeds:?}");
        let back = &speeds[105..];
        assert!(back.iter().all(|&s| s > 190_000), "{speeds:?}");
    }

    /// Work that is light and hard for eight frames each in turn. Where the
    /// speed doubled at the second light measurement each time, it went
    /// straight down again at every turn, 75 times in these 20 seconds,
    /// and the frames were late by eleven times as much as with a tenth at
    /// a time.
    #[test]
    fn work_that_turns_hard_every_few_frames_does_not_take_max_up_and_down() {
        let host = |frame: u32| {
            if frame < 10 || (frame - 10) % 16 >= 8 {
                800_000.0
            } else {
                200_000.0
            }
        };
        let (speeds, falls) = speeds_at_max(1200, host, |_| Duration::ZERO);
        assert!(falls <= 3, "{falls}: {speeds:?}");
        assert!(speeds[60..].iter().all(|&s| s < 500_000), "{speeds:?}");
    }

    /// Frames that each stall for as long at any speed take it down at once
    /// only the first time. Followed each time, these ten took it to the
    /// least that frames can be timed at, and it needed 16 seconds to come
    /// back.
    #[test]
    fn frames_that_stall_in_a_row_do_not_take_max_to_the_bottom() {
        let (speeds, falls) = speeds_at_max(100, |_| 800_000.0, ten_stalls);
        let least = *speeds.iter().min().unwrap();
        assert!(least > 30_000, "{speeds:?}");
        assert!(speeds[99] > 780_000, "{speeds:?}");
        assert_eq!(falls, 1);
    }

    /// Frames blocked in the host's file reads, as when a program loads from
    /// files the host doesn't have in its cache, lower the speed by a tenth
    /// each. Taken for a breakdown, the second took it to a ninth.
    #[test]
    fn frames_blocked_in_the_hosts_file_reads_do_not_take_max_straight_down() {
        let read = |frame| {
            let blocked = match frame {
                10 | 11 => Duration::from_millis(100),
                _ => Duration::ZERO,
            };
            crate::hostio::add(blocked);
            blocked
        };
        let (speeds, falls) = speeds_at_max(30, |_| 800_000.0, read);
        assert_eq!(falls, 0);
        assert!((640_000..656_000).contains(&speeds[11]), "{speeds:?}");
        assert!(speeds.iter().all(|&s| s > 640_000), "{speeds:?}");
        assert!(speeds[29] > 780_000, "{speeds:?}");
    }

    /// Two hiccups with only frames between them that are blocked in file
    /// reads aren't in a row. Taken so, they took the speed to a ninth.
    #[test]
    fn hiccups_with_blocked_frames_between_do_not_take_max_straight_down() {
        let stall = |frame| match frame {
            10 | 61 => Duration::from_millis(100),
            11..=60 => {
                crate::hostio::add(Duration::from_millis(4));
                Duration::from_millis(4)
            }
            _ => Duration::ZERO,
        };
        let (speeds, falls) = speeds_at_max(70, |_| 800_000.0, stall);
        assert_eq!(falls, 0);
        assert!(speeds.iter().all(|&s| s > 450_000), "{speeds:?}");
    }

    /// Four frames after a fall in which the host's clock saw no time pass
    /// ask for no end of speed, and get the speed before.
    #[test]
    fn a_way_back_with_no_time_seen_goes_to_the_speed_before() {
        let mut sample = HostSample::default();
        let mut add = || sample.add(50_000, 0, Duration::ZERO, Duration::ZERO, FELL_FRAMES);
        for _ in 1..FELL_FRAMES {
            assert_eq!(add(), None);
        }
        assert_eq!(add().unwrap().0, 0.0);
        let mut follow = Follow::default();
        assert_eq!(follow.next(80_000.0, 800_000.0, true), 720_000.0);
        assert_eq!(follow.next(80_000.0, 720_000.0, true), 80_000.0);
        assert_eq!(follow.next(f64::INFINITY, 80_000.0, false), 800_000.0);
    }

    #[test]
    fn channel_2_counts_only_while_its_gate_is_up() {
        // MS-Kermit's calibration: mode 2, count 0, gate up for a delay
        // loop, gate down, then read the count without a latch.
        let mut pit = Pit2::new();
        pit.set_mode(0x34, 1000);
        pit.write_count(0, 1010);
        assert_eq!(pit.read(5000).0, 0);
        pit.set_gate(true, 20_000);
        pit.set_gate(false, 29_544);
        assert_eq!(pit.read(90_000).0.wrapping_neg(), 9544);
        // Raising the gate again starts a new period from the top.
        pit.set_gate(true, 100_000);
        assert_eq!(pit.read(100_010).0, 0xFFF6);
    }

    #[test]
    fn channel_2_mode_0_resumes_where_the_gate_stopped_it() {
        let mut pit = Pit2::new();
        pit.set_gate(true, 0);
        pit.set_mode(0x30, 0);
        pit.write_count(100, 10);
        assert_eq!(pit.read(50), (60, false));
        pit.set_gate(false, 50);
        assert_eq!(pit.read(500), (60, false));
        pit.set_gate(true, 1000);
        assert_eq!(pit.read(1059), (1, false));
        assert_eq!(pit.read(1060), (0, true));
    }

    /// How long the output is high over a span agrees with the output
    /// read tick by tick, in every mode, across a count that a mode 2 or
    /// 3 period had pending.
    #[test]
    fn the_time_high_matches_the_output() {
        for mode in 0..6u8 {
            for count in [2u16, 3, 7, 10] {
                let mut pit = Pit2::new();
                pit.set_mode(0x30 | mode << 1, 0);
                pit.set_gate(true, 0);
                pit.write_count(count, 5);
                if matches!(mode, 1 | 5) {
                    pit.set_gate(false, 6);
                    pit.set_gate(true, 7);
                }
                // A new count while the period runs.
                pit.write_count(count + 2, 13);
                let mut high = 0.0;
                for tick in 13..80u64 {
                    let at = pit.high_ticks(13.0, tick as f64);
                    assert_eq!(at, high, "mode {mode}, count {count}, to {tick}");
                    high += pit.read(tick).1 as u8 as f64;
                }
                // A span between ticks takes in the parts of the ticks at
                // its ends.
                let part = pit.high_ticks(20.25, 40.5);
                let whole = pit.high_ticks(21.0, 40.0);
                let ends = 0.75 * pit.read(20).1 as u8 as f64 + 0.5 * pit.read(40).1 as u8 as f64;
                assert!((part - whole - ends).abs() < 1e-9, "mode {mode}, count {count}");
            }
        }
    }

    /// A square wave's time high over whole periods: half of an even
    /// count, the longer half of an odd one.
    #[test]
    fn a_square_wave_is_high_for_its_longer_half() {
        let mut pit = Pit2::new();
        pit.set_mode(0x36, 0);
        pit.set_gate(true, 0);
        pit.write_count(2, 0);
        assert_eq!(pit.high_ticks(0.0, 1000.0), 500.0);
        pit.set_mode(0x36, 1000);
        pit.write_count(3, 1000);
        assert_eq!(pit.high_ticks(1000.0, 1300.0), 200.0);
    }
}

#[cfg(test)]
mod mul_div_tests {
    use super::{mul_div, mul_div_ceil};

    #[test]
    fn mul_div_is_the_128_bit_quotient() {
        let values = [
            0u64,
            1,
            999,
            1_000_000,
            1_193_182,
            (u64::MAX / 1_000_000) - 1,
            u64::MAX / 1_000_000,
            u64::MAX / 1_000_000 + 1,
            u64::MAX / 3,
            u64::MAX - 1,
            u64::MAX,
        ];
        for &a in &values {
            for &b in &[1u64, 1000, 1_000_000, 1_193_182, 2_000_000_000, u64::MAX] {
                for &c in &[1u64, 7, 1000, 1_193_182, 3_000_000, u64::MAX] {
                    let wide = a as u128 * b as u128;
                    assert_eq!(mul_div(a, b, c), (wide / c as u128) as u64, "{a} * {b} / {c}");
                    let up = wide.div_ceil(c as u128).min(u64::MAX as u128) as u64;
                    assert_eq!(mul_div_ceil(a, b, c), up, "{a} * {b} / {c} up");
                }
            }
        }
    }
}
