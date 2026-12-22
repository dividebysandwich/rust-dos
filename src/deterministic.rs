//! Deterministic mode: the machine runs on emulated time alone, so the same
//! program with the same input at the same emulated times executes the same
//! instructions and ends in the same state on every run, whatever the
//! host's speed.
//!
//! It runs the machine as the game suite's harness does
//! (`tests/program/gamesuite/machine.rs`):
//!
//! - The speed is a fixed number of instructions per emulated millisecond,
//!   never `auto` or `max`, which follow the host's clock.
//! - The machine's clock (the real-time clock, DOS's date and time, file
//!   times, and the BIOS tick count it starts with) starts at a fixed date
//!   and time and runs with emulated time: `hosttime` is set to it at every
//!   emulated millisecond.
//! - Execution runs in batches that end at whole emulated milliseconds.
//!   What happens between batches happens at those boundaries: the
//!   display's retrace latch at every millisecond, and mixing the sound and
//!   delivering input every `TICK_MS` milliseconds (`Boundary::tick`).
//!
//! Unless `renderer=software`, the host's GPU draws the 3D cards here as in
//! any other run. The program sees nothing of that but what it reads back from
//! the card: pixels, which can differ between two GPUs or drivers, and a
//! 3dfx card's pixel counters, which leave out what the GPU drew. Only a
//! program that acts on those can run differently there.
//!
//! The front end still decides how many milliseconds a host frame runs
//! (`frame_end`), which only changes how fast the run goes. While OpenGL
//! draws a 3D card the frames matter to the card, so there they end at
//! fixed emulated times (`next_frame`).

use crate::cpu::Cpu;
use crate::exec::{self, ExecHook, StopReason};
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use std::cell::Cell;

const MS: u64 = 1_000_000;

/// Emulated milliseconds between the points where input is delivered and
/// the sound is mixed.
pub const TICK_MS: u64 = 10;

/// The speed when the settings ask for `auto` or `max`: `auto`'s speed for
/// real-mode programs.
pub const DEFAULT_CYCLES: u32 = crate::timer::AUTO_REAL_MODE_CYCLES;

/// Half the period of the text cursor's and blinking characters' blink.
const BLINK_NS: u64 = 500 * MS;

/// Frames a second of emulated time while OpenGL draws a 3D card
/// (`next_frame`): as many as a host that keeps up shows a player.
const FRAMES_PER_S: u64 = 60;

/// Where the frame that `now_ns` is in ends, in emulated nanoseconds:
/// 60 frames a second, each ending at the last tick before its time (at
/// 10, 30, 50, 60 ms and so on).
fn next_frame(now_ns: u64) -> u64 {
    let ticks_per_s = 1000 / TICK_MS;
    let next_tick = now_ns / (TICK_MS * MS) + 1;
    let frame = (next_tick * FRAMES_PER_S).div_ceil(ticks_per_s);
    frame * ticks_per_s / FRAMES_PER_S * TICK_MS * MS
}

/// The date and time the clock starts at unless another is given, as in
/// the game suite.
pub fn default_start() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56).unwrap()
}

/// A start time written `YYYY-MM-DD HH:MM:SS` (or with a `T` between the
/// date and the time, or without the seconds).
pub fn parse_start(s: &str) -> Result<NaiveDateTime, String> {
    let s = s.trim().replacen('T', " ", 1);
    ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(&s, format).ok())
        .ok_or_else(|| format!("invalid start time '{}': expected YYYY-MM-DD HH:MM:SS", s))
}

thread_local! {
    /// The generator's state in deterministic mode, on the machine's
    /// thread; None without the mode.
    static RANDOM: Cell<Option<u64>> = const { Cell::new(None) };
}

/// In deterministic mode, fill `buf` from the mode's generator (SplitMix64,
/// seeded with the start time) and return true; without it, return false
/// and leave `buf` alone. For what the machine makes up that a program
/// can see: the NE2000's and the IPX driver's addresses.
pub fn random_bytes(buf: &mut [u8]) -> bool {
    RANDOM.with(|state| {
        let Some(mut s) = state.get() else { return false };
        for chunk in buf.chunks_mut(8) {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            chunk.copy_from_slice(&z.to_le_bytes()[..chunk.len()]);
        }
        state.set(Some(s));
        true
    })
}

/// Whether this thread runs a machine in deterministic mode
/// (`Deterministic::new` was called on it).
pub fn active() -> bool {
    RANDOM.with(|state| state.get().is_some())
}

/// What a step reached: a whole emulated millisecond, and whether it is
/// one where input is delivered (every `TICK_MS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boundary {
    pub ms: u64,
    pub tick: bool,
}

pub struct Deterministic {
    /// The date and time at emulated time 0.
    pub start: NaiveDateTime,
    /// The tick (emulated time / `TICK_MS`) whose work was done last.
    last_tick: u64,
}

impl Deterministic {
    /// The mode with the clock at `start`, and the addresses the machine
    /// makes up (`random_bytes`) from a generator seeded with it. Make it
    /// before the machine, whose BIOS reads the clock as it starts.
    pub fn new(start: NaiveDateTime) -> Self {
        let mode = Self { start, last_tick: 0 };
        mode.set_clock(0);
        let seed = start.and_utc().timestamp() as u64;
        RANDOM.with(|state| state.set(Some(seed ^ 0x9E37_79B9_7F4A_7C15)));
        mode
    }

    /// Set this thread's clock to `ms` emulated milliseconds after the
    /// start.
    fn set_clock(&self, ms: u64) {
        crate::hosttime::fix(Some(self.start + TimeDelta::milliseconds(ms as i64)));
    }

    /// The end of a host frame's batch: `target`, the instruction count
    /// the pacer would run to, moved back to the last tick before it, so
    /// that frames end where a tick's work was done. Never before now.
    ///
    /// While OpenGL draws a 3D card, a frame that runs at all runs to the
    /// end `next_frame` gives, on every host. Each frame hands a 3dfx
    /// card's recording to the renderer and composes its picture, which
    /// the card goes by: rows the picture reads from the memory can turn
    /// hot (`Voodoo::banshee_scanout`), which chooses whether the GPU or the
    /// rasterizer draws the pixels a program reads next, a picture held
    /// for a swap is the one composed last (`Scanout::held`), and the
    /// levels of the textures follow what the last frame showed
    /// (`VoodooGl::level_scale`). A ToadForce's picture that the window
    /// can't show from the host's copy (a small mode, one with a palette)
    /// is read back at each frame, after which a write of the processor
    /// makes the copy again from card memory, with its 5-6-5 pixels in
    /// place of the 8 bits a channel that some hosts blend a 16-bit
    /// target in (`toadforce::gl`). A host that can't show 60 frames a
    /// second runs such a machine slower instead of skipping some.
    pub fn frame_end(&self, cpu: &Cpu, target: u64) -> u64 {
        let clock = &cpu.bus.clock;
        let tick_ns = TICK_MS * MS;
        let ns = clock.ns_at(target) / tick_ns * tick_ns;
        let end = clock.icount_at_ns(ns).max(clock.icount);
        let recorded = cpu.bus.voodoo.as_ref().is_some_and(|card| card.mirror_attached());
        if (recorded || cpu.bus.toadforce_hosted()) && end > clock.icount {
            return clock.icount_at_ns(next_frame(clock.now_ns()));
        }
        end
    }

    /// Run to the next whole emulated millisecond, or to `end` if that
    /// comes first. At a whole millisecond the display latches what a
    /// retrace since latches, the sound is mixed at every tick, and the
    /// clock moves on. Returns why the run stopped and the millisecond it
    /// reached, if it did; on a tick the caller delivers input.
    ///
    /// `tools/icount.py program` counts instructions only inside this
    /// function, found by its name, so it is never inlined.
    #[inline(never)]
    pub fn step(&mut self, cpu: &mut Cpu, hook: &mut dyn ExecHook, hot: bool, end: u64) -> (StopReason, Option<Boundary>) {
        let boundary = (cpu.bus.clock.now_ns() / MS + 1) * MS;
        let step_end = cpu.bus.clock.icount_at_ns(boundary).min(end);
        cpu.bus.start_batch(step_end);
        let reason = exec::run_batch(cpu, hook, hot);
        let now = cpu.bus.clock.now_ns();
        if now < boundary {
            return (reason, None);
        }
        let ms = now / MS;
        // The latch alone: nothing draws the screen here, and reading a
        // ToadForce's picture back would cost every frame the game shows
        // a read-back that play doesn't make.
        cpu.bus.latch_display();
        // A tick crossed, also by an instruction that took more than a
        // millisecond (a long I/O stall).
        let tick = ms / TICK_MS != self.last_tick;
        if tick {
            self.last_tick = ms / TICK_MS;
            cpu.bus.audio_catch_up();
            if let Some(card) = &mut cpu.bus.voodoo {
                card.gpu_tick(ms);
            }
        }
        self.set_clock(ms);
        (reason, Some(Boundary { ms, tick }))
    }

    /// After a save state was loaded: emulated time is the state's. The
    /// clock is set to it, and the ticks count on from it, so the next
    /// tick comes where it came in the run that saved the state, not at
    /// the first millisecond after the load.
    pub fn resync(&mut self, cpu: &Cpu) {
        let ms = cpu.bus.clock.now_ns() / MS;
        self.last_tick = ms / TICK_MS;
        self.set_clock(ms);
    }

    /// Whether the text cursor and blinking characters show now: they
    /// blink with emulated time.
    pub fn blink_visible(&self, cpu: &Cpu) -> bool {
        (cpu.bus.clock.now_ns() / BLINK_NS).is_multiple_of(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_cards_frames_end_at_the_same_times_wherever_they_start() {
        let end = |ms: u64| next_frame(ms * MS) / MS;
        let ends: Vec<u64> =
            std::iter::successors(Some(end(0)), |&at| Some(end(at))).take(60).collect();
        assert_eq!(ends[..6], [10, 30, 50, 60, 80, 100]);
        assert_eq!(ends[59], 1000, "60 frames a second");
        // After a pause between two of them.
        assert_eq!((end(11), end(35), end(49)), (30, 50, 50));
    }

    #[test]
    fn the_hosts_frames_dont_reach_a_card_that_opengl_draws() {
        // How far the pacer would run a frame follows the host's clock. A
        // frame the length of that would hand the card's recording over
        // at other emulated times in each run.
        use crate::voodoo::{Board, Voodoo};
        let mode = Deterministic::new(default_start());
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let end = |cpu: &Cpu, ms: u64| {
            let clock = &cpu.bus.clock;
            clock.ns_at(mode.frame_end(cpu, clock.icount_at_ns(clock.now_ns() + ms * MS))) / MS
        };
        cpu.bus.voodoo = Some(Voodoo::with_workers(Board::Voodoo2, 0));
        assert_eq!([10, 16, 41].map(|ms| end(&cpu, ms)), [10, 10, 40], "in software");
        cpu.bus.voodoo.as_mut().unwrap().set_mirror(true);
        assert_eq!([10, 16, 41].map(|ms| end(&cpu, ms)), [10, 10, 10]);
        // The wall clock isn't at a tick yet, or the machine waits.
        assert_eq!([0, 9].map(|ms| end(&cpu, ms)), [0, 0]);
    }

    #[test]
    fn start_times_parse_with_or_without_seconds() {
        let at = NaiveDate::from_ymd_opt(1994, 1, 2).unwrap().and_hms_opt(3, 4, 5).unwrap();
        assert_eq!(parse_start("1994-01-02 03:04:05"), Ok(at));
        assert_eq!(parse_start("1994-01-02T03:04:05"), Ok(at));
        assert_eq!(parse_start("1994-01-02 03:04"), Ok(at - TimeDelta::seconds(5)));
        assert!(parse_start("yesterday").is_err());
    }
}
