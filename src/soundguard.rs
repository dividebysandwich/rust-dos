//! Keeps the machine's time, and its sound with it, up with the wall clock
//! through a stretch the host is slow at, at `cycles=auto`.
//!
//! The speed `auto` found fits the code it was measured on, and a load is
//! other code: as Grom's first dialogue starts (#4986), the game opens
//! files, writes a saved game and uploads textures, and hundreds of blocks
//! of its code are translated for the first time. The host ran 170 ms of
//! that in 57 ms of emulated time. No queue of sound lasts through many of
//! those, and what falls behind by more than `timer::MAX_LAG` is dropped.
//!
//! On a real PC the sound card plays on while the processor is busy, and
//! the program gets less done meanwhile. So while the device's queue is
//! short, a batch that takes the host longer than it should goes on at the
//! speed the host just ran it at (`soundwatch` says when to look). The
//! program gets as many instructions of the host's time as before, and the
//! machine's time goes on. The speed goes back at the batch's end. The
//! guard is for a load, not for a speed that is too high for the host: it
//! stands aside once the program lost `timer::MOST_OWED` that the host had
//! no time to spare for since (`Pacer::unwatch_sound`), and `auto` sees the
//! host fall behind.

use crate::bus::Bus;
use std::time::Duration;
use web_time::Instant;

/// The share of the speed the host was measured at that the rest of the
/// batch gets. Chosen: with less than all of it the queue fills again.
const SHARE: f64 = 0.8;
/// A shorter stretch of the host's time measures no speed: the one before
/// it stands.
const LEAST_MEASURED: Duration = Duration::from_micros(250);

/// What the guard keeps on the bus (`audio::Feed`): the host's, and left
/// out of save states.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    /// The speed to go back to after the batch, while one runs slower.
    pub from: Option<u32>,
    /// The speed the host ran the last batch at since that one went slower,
    /// for the next one to start at, if it could go no faster to its end.
    next: Option<u32>,
    /// The batches slowed down so far, and the emulated time their programs
    /// would have needed less at their own speed.
    pub batches: u64,
    pub time: Duration,
}

impl Held {
    /// The batches go on without a guard: the speed the host ran one at
    /// says nothing of the next guarded one.
    pub fn forget(&mut self) {
        self.next = None;
    }
}

/// One batch, watched (`Pacer::watch_sound`).
#[derive(Debug)]
pub struct SoundGuard {
    /// The least speed to go down to.
    least: u32,
    /// The start of the stretch measured: the host's time, and the
    /// instructions run (`Clock::run_count`).
    since: (Instant, u64),
    /// The speed the last stretch measured.
    measured: Option<f64>,
    /// The highest speed measured since the batch last went slower. What
    /// made it go slower may have been one stop of the host, which says
    /// nothing of the next batch.
    fastest: Option<f64>,
    /// The instructions run when the speed last changed, and the emulated
    /// time in ms the program lost before that.
    changed: u64,
    lost_ms: f64,
}

impl SoundGuard {
    /// For a batch that starts at `now`, at the speed the host ran the one
    /// before at if the queue is still short.
    pub fn new(bus: &mut Bus, now: Instant, least: u32) -> Self {
        let run = bus.clock.run_count();
        let mut guard = Self {
            least,
            since: (now, run),
            measured: None,
            fastest: None,
            changed: run,
            lost_ms: 0.0,
        };
        let next = bus.audio_feed.held.next.take();
        if let Some(next) = next.filter(|_| bus.audio_feed.low) {
            let next = next.max(least);
            if next < bus.clock.cycles_per_ms() {
                guard.slow_to(bus, next);
            }
        }
        guard
    }

    /// The instructions a ms the host ran since the stretch began, or in
    /// the one before if this one is too short, and start another. None if
    /// the program ran nothing.
    fn host_speed(&mut self, bus: &Bus, now: Instant) -> Option<f64> {
        let took = now.saturating_duration_since(self.since.0);
        let run = bus.clock.run_count();
        if took >= LEAST_MEASURED {
            let ran = run.saturating_sub(self.since.1);
            self.measured = (ran > 0).then(|| ran as f64 / (took.as_secs_f64() * 1000.0));
            self.since = (now, run);
            let speeds = [self.fastest, self.measured];
            self.fastest = speeds.into_iter().flatten().reduce(f64::max);
        }
        self.measured
    }

    /// Go down to `speed` for the rest of the batch.
    pub fn slow_to(&mut self, bus: &mut Bus, speed: u32) {
        self.note_lost(bus);
        self.fastest = None;
        let current = bus.clock.cycles_per_ms();
        bus.audio_feed.held.from.get_or_insert(current);
        bus.slow_batch(speed);
    }

    /// Count what the program lost at the speed it ran at until now.
    fn note_lost(&mut self, bus: &Bus) {
        let run = bus.clock.run_count();
        if let Some(from) = bus.audio_feed.held.from {
            let ran = run.saturating_sub(self.changed) as f64;
            let low = bus.clock.cycles_per_ms().max(1);
            self.lost_ms += ran / low as f64 - ran / from.max(low) as f64;
        }
        self.changed = run;
    }

    /// The batch has just handed over its sound until `now`. If the queue
    /// is short, the rest is to run no faster than the host ran this
    /// stretch: the speed to go down to, unless the batch runs no faster
    /// already.
    pub fn slower(&mut self, bus: &mut Bus, now: Instant) -> Option<u32> {
        let speed = self.host_speed(bus, now)?;
        let speed = ((speed * SHARE) as u32).max(self.least);
        (bus.audio_feed.low && speed < bus.clock.cycles_per_ms()).then_some(speed)
    }

    /// The batch is over: the speed goes back, and the emulated time the
    /// program lost comes back. A program that waited meanwhile lost none.
    pub fn finish(mut self, bus: &mut Bus, now: Instant) -> Duration {
        self.note_lost(bus);
        self.host_speed(bus, now);
        let held = &mut bus.audio_feed.held;
        let Some(from) = held.from.take() else {
            return Duration::ZERO;
        };
        held.next = self
            .fastest
            .map(|speed| (speed * SHARE) as u32)
            .filter(|&speed| speed < from);
        let lost = Duration::from_secs_f64(self.lost_ms / 1000.0);
        held.batches += 1;
        held.time += lost;
        bus.set_cycles_per_ms(from);
        lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEED: u32 = 177_000;
    const LEAST: u32 = 20_000;

    fn slow_bus() -> Bus {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(SPEED);
        bus.audio_feed.low = true;
        bus
    }

    fn look(guard: &mut SoundGuard, bus: &mut Bus, now: Instant) {
        if let Some(speed) = guard.slower(bus, now) {
            guard.slow_to(bus, speed);
        }
    }

    /// Run a batch of `ms` of emulated time on a host that runs `host`
    /// instructions a ms, looked at every 10 ms. Gives the host's time.
    fn batch(bus: &mut Bus, now: &mut Instant, ms: u64, host: f64) -> Duration {
        let start = *now;
        let end_ticks = bus.clock.ticks_at(bus.clock.icount) + ms * crate::timer::PIT_HZ / 1000;
        let mut guard = SoundGuard::new(bus, *now, LEAST);
        let mut looked = *now;
        while bus.clock.now_ticks() < end_ticks {
            let slice = bus.clock.cycles_per_ms() as u64;
            bus.clock.icount += slice;
            *now += Duration::from_secs_f64(slice as f64 / host / 1000.0);
            if now.duration_since(looked) >= Duration::from_millis(10) {
                look(&mut guard, bus, *now);
                looked = *now;
            }
        }
        guard.finish(bus, *now);
        assert_eq!(bus.clock.cycles_per_ms(), SPEED, "the speed goes back");
        now.duration_since(start)
    }

    /// A load the host runs at a third of the speed: without the guard,
    /// each batch of 17 ms takes 51 ms, and the sound runs out (#4986).
    #[test]
    fn a_load_the_host_is_slow_at_keeps_the_machines_time_with_the_clock() {
        let mut bus = slow_bus();
        let mut now = Instant::now();
        let first = batch(&mut bus, &mut now, 17, SPEED as f64 / 3.0);
        assert!(first < Duration::from_millis(28), "{first:?}");
        for _ in 0..5 {
            let took = batch(&mut bus, &mut now, 17, SPEED as f64 / 3.0);
            assert!(took < Duration::from_millis(16), "{took:?}");
        }
        assert_eq!(bus.audio_feed.held.batches, 6);
        assert!(bus.audio_feed.held.time > Duration::from_millis(50));
        // The load is over: a batch later the speed is the program's.
        batch(&mut bus, &mut now, 17, SPEED as f64 * 3.0);
        let batches = bus.audio_feed.held.batches;
        batch(&mut bus, &mut now, 17, SPEED as f64 * 3.0);
        assert_eq!(bus.audio_feed.held.batches, batches);
    }

    /// With sound enough queued, a slow batch runs as it did.
    #[test]
    fn a_queue_that_is_not_short_leaves_the_speed_alone() {
        let mut bus = slow_bus();
        bus.audio_feed.low = false;
        let mut now = Instant::now();
        let took = batch(&mut bus, &mut now, 17, SPEED as f64 / 3.0);
        assert!(took > Duration::from_millis(48), "{took:?}");
        assert_eq!(bus.audio_feed.held, Held::default());
    }

    /// One long stop of the host, such as a file it reads from its disk,
    /// slows the rest of its batch down, which has the time to catch up,
    /// and not the next one.
    #[test]
    fn one_stop_of_the_host_slows_only_its_own_batch() {
        let mut bus = slow_bus();
        let start = Instant::now();
        let mut guard = SoundGuard::new(&mut bus, start, LEAST);
        bus.clock.icount += SPEED as u64;
        look(&mut guard, &mut bus, start + Duration::from_millis(40));
        assert_eq!(bus.clock.cycles_per_ms(), LEAST);
        // The rest of the batch: 16 ms of emulated time in 2 of the host's.
        bus.clock.icount += 16 * LEAST as u64;
        let lost = guard.finish(&mut bus, start + Duration::from_millis(41));
        assert!(lost > Duration::from_millis(14), "{lost:?}");
        assert_eq!(bus.clock.cycles_per_ms(), SPEED);
        let next = SoundGuard::new(&mut bus, start + Duration::from_millis(50), LEAST);
        assert_eq!(bus.clock.cycles_per_ms(), SPEED);
        assert_eq!(next.finish(&mut bus, start), Duration::ZERO);
    }

    /// Nor does a stop near the batch's end slow the next one, though what
    /// is left of the batch after it is too short to measure the host by.
    #[test]
    fn a_stop_near_a_batchs_end_leaves_the_next_one_its_speed() {
        let mut bus = slow_bus();
        let start = Instant::now();
        let mut guard = SoundGuard::new(&mut bus, start, LEAST);
        bus.clock.icount += 13 * SPEED as u64;
        look(&mut guard, &mut bus, start + Duration::from_millis(70));
        let slowed = bus.clock.cycles_per_ms();
        assert!(slowed < SPEED / 5, "{slowed}");
        // 3 ms of emulated time in 0.2 of the host's.
        bus.clock.icount += 3 * slowed as u64;
        guard.finish(&mut bus, start + Duration::from_micros(70_200));
        assert_eq!(bus.clock.cycles_per_ms(), SPEED);
        assert!(bus.audio_feed.low, "the queue is still short");
        SoundGuard::new(&mut bus, start + Duration::from_millis(80), LEAST);
        assert_eq!(bus.clock.cycles_per_ms(), SPEED);
    }

    /// A driver that resets its sound card in the middle of a load runs its
    /// delay loops at the speed from before the load (`end_work_boost`),
    /// after a batch that was slowed down too.
    #[test]
    fn a_boost_that_ends_in_a_slowed_batch_stays_ended() {
        let mut bus = slow_bus();
        bus.set_cycles_per_ms(900_000);
        bus.activity.work_return = Some(30_000);
        let start = Instant::now();
        let mut guard = SoundGuard::new(&mut bus, start, LEAST);
        bus.clock.icount += 200_000;
        look(&mut guard, &mut bus, start + Duration::from_millis(30));
        assert_eq!(bus.clock.cycles_per_ms(), LEAST);
        bus.end_work_boost();
        assert_eq!(bus.clock.cycles_per_ms(), LEAST);
        guard.finish(&mut bus, start + Duration::from_millis(31));
        assert_eq!(bus.clock.cycles_per_ms(), 30_000);
        assert_eq!(bus.activity.work_cuts, 1);
    }
}
