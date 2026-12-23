//! Looks at the machine's sound inside a batch that takes the host long.
//!
//! The sound of a batch comes when it ends, and a batch of a load can
//! take the host 100 ms and more (`soundguard`). So a helper thread waits
//! beside a watched batch, and asks for a look once the batch has gone on
//! for `AFTER` without one. The execution loop hands over the sound so
//! far then, and the guard slows the rest of the batch down if the
//! device's queue is short.
//!
//! The batch itself runs whole. A batch cut into slices ends the idle
//! skip's proofs at every cut: a program that waits by
//! QueryPerformanceCounter had 3 % of its wait skipped rather than 90 %.
//! Nor does the loop read the clock to see whether a look is due: read
//! around each of the built-in Windows's calls, it cost GLQuake a fifth
//! of the processor time it used. The loop only compares two numbers.
//!
//! So a look waits for the loop to come round. A call into the emulator's
//! own code is done first. And translated blocks linked to each other, and
//! the interpreter's runs of simple instructions, go on without the loop
//! up to the next timer event or the batch's end: a program in a loop that
//! calls nothing, such as one that unpacks data or reads a card's memory,
//! gets its look only there. `LongestWait` has how long that took.

use crate::cpu::Cpu;
use crate::hostframes::Phase;
use crate::soundguard::SoundGuard;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use web_time::Instant;

/// How long a batch runs, from its start or its last look, before the next
/// look. Chosen: a third of the default queue, and more than the frames of
/// a host that keeps up take, which run without one.
const AFTER: Duration = Duration::from_millis(10);

/// No batch is watched.
const NONE: u64 = u64::MAX;

/// What the helper and the execution loop share. The helper only reads
/// `from` and writes `wanted`, so neither ever waits for the other.
#[derive(Debug)]
struct Shared {
    /// What the times below count from, in nanoseconds.
    start: Instant,
    /// When the watched batch started, or had its last look.
    from: AtomicU64,
    /// The `from` whose look is due. A look asked for as its batch ended
    /// names a time that no later batch has.
    wanted: AtomicU64,
    /// The most the helper asked for a look after it was due, in ns.
    late: AtomicU64,
    /// There are batches to watch: the helper is awake.
    active: AtomicBool,
    /// The helper ends.
    stop: AtomicBool,
}

impl Shared {
    fn ns(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.start).as_nanos() as u64
    }

    /// The helper's work at `now`: ask for the look that is due, and say
    /// how long nothing can be due after it. A batch that starts later
    /// isn't due before that either.
    fn attend(&self, now: u64) -> Duration {
        let from = self.from.load(Ordering::Acquire);
        if from == NONE || from == self.wanted.load(Ordering::Relaxed) {
            return AFTER;
        }
        let due = from + AFTER.as_nanos() as u64;
        if now < due {
            return Duration::from_nanos(due - now);
        }
        self.wanted.store(from, Ordering::Release);
        self.late.fetch_max(now - due, Ordering::Relaxed);
        AFTER
    }

    fn help(&self) {
        while !self.stop.load(Ordering::Acquire) {
            if self.active.load(Ordering::Acquire) {
                std::thread::sleep(self.attend(self.ns(Instant::now())));
            } else {
                std::thread::park();
            }
        }
    }
}

/// The execution loop's side, on the bus (`audio::Feed`).
#[derive(Debug)]
pub struct Looks {
    shared: Arc<Shared>,
    /// `Shared::from` of the batch that runs, `NONE` between them.
    from: u64,
    /// The last such time: no two batches or looks have the same.
    last: u64,
    longest: LongestWait,
    watching: Option<Watching>,
}

/// The longest a look that was due waited until the loop took it, or the
/// batch ended without it: a stretch in which the loop never came round, or
/// the helper's lateness.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LongestWait {
    pub time: Duration,
    /// The machine's time when it ended.
    pub emulated_ns: u64,
}

#[derive(Debug)]
struct Watching {
    guard: SoundGuard,
    /// The host's time the looks took.
    spent: Duration,
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                start: Instant::now(),
                from: AtomicU64::new(NONE),
                wanted: AtomicU64::new(0),
                late: AtomicU64::new(0),
                active: AtomicBool::new(false),
                stop: AtomicBool::new(false),
            }),
            from: NONE,
            last: 0,
            longest: LongestWait::default(),
            watching: None,
        }
    }
}

impl Looks {
    /// Whether the batch that runs is to have a look now (`look`).
    #[inline(always)]
    pub fn wanted(&self) -> bool {
        self.shared.wanted.load(Ordering::Relaxed) == self.from
    }

    /// The longest wait for a look so far.
    pub fn longest_wait(&self) -> LongestWait {
        self.longest
    }

    /// The latest the helper asked for a look that was due.
    pub fn helper_late(&self) -> Duration {
        Duration::from_nanos(self.shared.late.load(Ordering::Relaxed))
    }

    /// The loop is back at `now`, for a look or at the batch's end.
    fn note_wait(&mut self, now: Instant, emulated_ns: u64) {
        let ran = Duration::from_nanos(self.shared.ns(now).saturating_sub(self.from));
        let time = ran.saturating_sub(AFTER);
        if time > self.longest.time {
            self.longest = LongestWait { time, emulated_ns };
        }
    }

    /// Time the next look from `at`.
    fn time_from(&mut self, at: Instant) {
        // Never a time used before, which may have been asked for.
        self.last = self.shared.ns(at).max(self.last + 1);
        self.from = self.last;
        self.shared.from.store(self.from, Ordering::Release);
    }

    /// Asks for a look at the batch that runs, from any thread, as the
    /// helper does when one is due. For tests, which have no slow host.
    pub fn asker(&self) -> impl Fn() + Send + 'static {
        let shared = self.shared.clone();
        move || {
            let from = shared.from.load(Ordering::Acquire);
            if from != NONE {
                shared.wanted.store(from, Ordering::Release);
            }
        }
    }

    /// Watch the batch that starts at `now` with `guard`.
    pub fn begin(&mut self, guard: SoundGuard, now: Instant) {
        self.watching = Some(Watching {
            guard,
            spent: Duration::ZERO,
        });
        self.time_from(now);
    }

    /// The batch is over at `now`, `emulated_ns` of the machine's: its
    /// guard, and the host's time its looks took.
    pub fn end(&mut self, now: Instant, emulated_ns: u64) -> Option<(SoundGuard, Duration)> {
        if self.watching.is_some() {
            self.note_wait(now, emulated_ns);
        }
        self.from = NONE;
        self.shared.from.store(NONE, Ordering::Release);
        self.watching.take().map(|w| (w.guard, w.spent))
    }
}

/// Hand over the sound of the batch so far, and slow the rest of it down
/// if the queue is short and the host can't run it in time. The execution
/// loop calls it between two instructions, with nothing half done.
#[cold]
#[inline(never)]
pub fn look(cpu: &mut Cpu) {
    let Some(mut watching) = cpu.bus.audio_feed.looks.watching.take() else {
        return;
    };
    let now = Instant::now();
    let emulated_ns = cpu.bus.clock.now_ns();
    cpu.bus.audio_feed.looks.note_wait(now, emulated_ns);
    cpu.bus.host_frames.lap(Phase::Cpu);
    crate::audio::pump_early(&mut cpu.bus);
    if let Some(speed) = watching.guard.slower(&mut cpu.bus, now) {
        // What the idle skip knows of the loop it looks at is in
        // instructions at the speed until now, as at a timer event that
        // changes what the loop sees.
        crate::idle::at_event(cpu);
        watching.guard.slow_to(&mut cpu.bus, speed);
    }
    cpu.bus.host_frames.lap(Phase::Other);
    let done = Instant::now();
    watching.spent += done.saturating_duration_since(now);
    let looks = &mut cpu.bus.audio_feed.looks;
    looks.watching = Some(watching);
    looks.time_from(done);
}

/// The thread that asks for the looks. It ends when this is dropped.
pub struct Helper {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Helper {
    fn new(looks: &Looks) -> std::io::Result<Self> {
        let shared = looks.shared.clone();
        shared.stop.store(false, Ordering::Release);
        let help = shared.clone();
        let thread = std::thread::Builder::new()
            .name("sound watch".into())
            .spawn(move || help.help())?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// Have `slot`'s helper awake if a batch is to be `watched`, asleep
    /// until the next one that is if not, and gone when the speed is no
    /// longer `Auto`'s to pick (`at_auto`). False if none can watch: the
    /// host gives no thread, and the batches run as without one.
    pub fn keep(slot: &mut Option<Self>, looks: &Looks, at_auto: bool, watched: bool) -> bool {
        if !at_auto {
            *slot = None;
        }
        if watched && slot.is_none() {
            *slot = Self::new(looks).ok();
        }
        let Some(helper) = slot else {
            return false;
        };
        if helper.shared.active.swap(watched, Ordering::AcqRel) != watched
            && watched
            && let Some(thread) = &helper.thread
        {
            thread.thread().unpark();
        }
        watched
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.shared.active.store(false, Ordering::Release);
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Bus;

    const MS: u64 = 1_000_000;

    fn begin(bus: &mut Bus, now: Instant) {
        let guard = SoundGuard::new(bus, now, 20_000);
        bus.audio_feed.looks.begin(guard, now);
    }

    fn cpu() -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(177_000);
        cpu
    }

    /// The first look is due 10 ms into the batch, the next 10 ms after it.
    #[test]
    fn a_look_is_due_when_the_batch_ran_long_without_one() {
        let mut cpu = cpu();
        let looks = |cpu: &Cpu| cpu.bus.audio_feed.looks.shared.clone();
        assert!(!cpu.bus.audio_feed.looks.wanted(), "no batch");
        let start = Instant::now();
        begin(&mut cpu.bus, start);
        let shared = looks(&cpu);
        let from = cpu.bus.audio_feed.looks.from;
        assert_eq!(shared.attend(from + 4 * MS), Duration::from_millis(6));
        assert!(!cpu.bus.audio_feed.looks.wanted());
        shared.attend(from + 10 * MS);
        assert!(cpu.bus.audio_feed.looks.wanted());
        look(&mut cpu);
        assert!(!cpu.bus.audio_feed.looks.wanted(), "the look is taken");
        let from = cpu.bus.audio_feed.looks.from;
        shared.attend(from + 9 * MS);
        assert!(!cpu.bus.audio_feed.looks.wanted());
        shared.attend(from + 11 * MS);
        assert!(cpu.bus.audio_feed.looks.wanted());
    }

    /// The longest wait is kept with its time, whether a look or the
    /// batch's end came first.
    #[test]
    fn the_longest_wait_for_a_look_is_kept() {
        let mut cpu = cpu();
        let looks = &mut cpu.bus.audio_feed.looks;
        let start = Instant::now();
        let ms = Duration::from_millis;
        for (ran, at, longest) in [(9, 1, (0, 0)), (68, 2, (58, 2)), (40, 3, (58, 2))] {
            looks.begin(
                SoundGuard::new(&mut Bus::new(".".into()), start, 20_000),
                start,
            );
            // `begin` moves a start that was used before on by a nanosecond.
            looks.end(start + ms(ran), at);
            let kept = looks.longest_wait();
            assert_eq!(
                (kept.time.as_micros().div_ceil(1000), kept.emulated_ns),
                longest
            );
        }
    }

    /// The helper can ask as the batch ends: the look is that batch's, and
    /// the next one, even if it starts at the same time, has its own 10 ms.
    #[test]
    fn a_look_asked_for_too_late_is_not_the_next_batchs() {
        let mut cpu = cpu();
        let start = Instant::now();
        begin(&mut cpu.bus, start);
        let ask = cpu.bus.audio_feed.looks.asker();
        ask();
        assert!(cpu.bus.audio_feed.looks.wanted());
        assert!(cpu.bus.audio_feed.looks.end(start, 0).is_some());
        assert!(!cpu.bus.audio_feed.looks.wanted());
        ask();
        assert!(!cpu.bus.audio_feed.looks.wanted(), "no batch runs");
        begin(&mut cpu.bus, start);
        assert!(!cpu.bus.audio_feed.looks.wanted());
    }

    /// A look that lowers the speed leaves the emulated time the batch ends
    /// at, and that of a stop a wait asked for before the next timer event.
    #[test]
    fn a_slowed_batch_ends_at_its_time() {
        let mut cpu = cpu();
        let start = Instant::now() - Duration::from_millis(40);
        let clock = &cpu.bus.clock;
        let (end, stop) = (
            clock.icount_at_micros(17_000),
            clock.icount_at_micros(1_500),
        );
        let (end_ticks, stop_ticks) = (clock.ticks_at(end), clock.ticks_at(stop));
        cpu.bus.start_batch(end);
        cpu.bus.clock.deadline = cpu.bus.clock.deadline.min(stop);
        begin(&mut cpu.bus, start);
        // A millisecond of the program's took the host 40.
        cpu.bus.clock.icount += 177_000;
        cpu.bus.audio_feed.low = true;
        cpu.bus.audio_feed.looks.asker()();
        look(&mut cpu);
        let clock = &cpu.bus.clock;
        assert_eq!(clock.cycles_per_ms(), 20_000);
        assert_eq!(clock.ticks_at(clock.batch_end()), end_ticks);
        assert!(clock.batch_end() < end);
        assert!(clock.ticks_at(clock.deadline) <= stop_ticks);
        assert!(clock.deadline > clock.icount);
        let (guard, _) = cpu.bus.audio_feed.looks.end(Instant::now(), 0).unwrap();
        guard.finish(&mut cpu.bus, Instant::now());
        assert_eq!(cpu.bus.clock.cycles_per_ms(), 177_000);
    }

    /// The thread runs only at `Auto`, ends when the speed is no longer
    /// `Auto`'s and with the program, and is there again when it is.
    #[test]
    fn the_helper_ends_with_auto_and_with_its_owner() {
        let looks = Looks::default();
        // The helper and its thread hold one each while it is there.
        let held = || Arc::strong_count(&looks.shared) - 1;
        let mut slot = None;
        assert!(!Helper::keep(&mut slot, &looks, true, false));
        assert_eq!(held(), 0, "no thread before a batch is watched");
        for _ in 0..3 {
            assert!(Helper::keep(&mut slot, &looks, true, true));
            assert_eq!(held(), 2);
            assert!(!Helper::keep(&mut slot, &looks, true, false));
            assert_eq!(held(), 2, "asleep");
            assert!(!Helper::keep(&mut slot, &looks, false, false));
            assert_eq!(held(), 0, "gone once `keep` is back");
        }
        assert!(Helper::keep(&mut slot, &looks, true, true));
        drop(slot);
        assert_eq!(held(), 0);
    }

    /// Batches start and end while the helper sleeps, and it finds the one
    /// that takes long.
    #[test]
    fn the_helper_asks_for_a_long_batchs_look() {
        let mut cpu = cpu();
        let mut slot = None;
        assert!(Helper::keep(
            &mut slot,
            &cpu.bus.audio_feed.looks,
            true,
            true
        ));
        for _ in 0..1000 {
            begin(&mut cpu.bus, Instant::now());
            cpu.bus.audio_feed.looks.end(Instant::now(), 0);
        }
        let start = Instant::now();
        begin(&mut cpu.bus, start);
        while !cpu.bus.audio_feed.looks.wanted() {
            assert!(start.elapsed() < Duration::from_secs(10), "no look");
            std::thread::yield_now();
        }
        assert!(start.elapsed() >= AFTER);
    }
}
