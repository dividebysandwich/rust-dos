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
//! speed the host just ran it at. The program gets as many instructions of
//! the host's time as before, and the machine's time goes on. The speed
//! goes back at the batch's end. The guard is for a load, not for a speed
//! that is too high for the host: it stands aside once the program lost
//! `timer::MOST_OWED` that the host had no time to spare for since
//! (`Pacer::owe`), and `auto` sees the host fall behind.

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
    /// The speed the host ran the last batch at, for the next one to start
    /// at, if that one ran slower to its end and could go no faster.
    next: Option<u32>,
    /// The batches slowed down so far, and the emulated time their programs
    /// would have needed less at their own speed.
    pub batches: u64,
    pub time: Duration,
}

/// One batch, watched (`Pacer::sound_guard`).
pub struct SoundGuard {
    /// The least speed to go down to.
    least: u32,
    /// The start of the stretch measured: the host's time, and the
    /// instructions run (`Clock::run_count`).
    since: (Instant, u64),
    /// The speed the last stretch measured.
    measured: Option<f64>,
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
            changed: run,
            lost_ms: 0.0,
        };
        let next = bus.audio_feed.held.next.take();
        if let Some(next) = next.filter(|_| bus.audio_feed.low) {
            guard.slow_to(bus, next);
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
        }
        self.measured
    }

    /// Go down to `speed`, or to the least. Keeps the current speed if that
    /// is lower.
    fn slow_to(&mut self, bus: &mut Bus, speed: u32) {
        let current = bus.clock.cycles_per_ms();
        let speed = speed.max(self.least);
        if speed >= current {
            return;
        }
        self.note_lost(bus);
        bus.audio_feed.held.from.get_or_insert(current);
        bus.set_cycles_per_ms(speed);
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

    /// The batch handed over its sound so far, `EARLY_AFTER` or more of the
    /// host's time after the last. If the queue is short, the rest runs no
    /// faster than the host ran this stretch. The caller works the batch's
    /// end out again for the new speed.
    pub fn look(&mut self, bus: &mut Bus, now: Instant) {
        if let Some(speed) = self.host_speed(bus, now)
            && bus.audio_feed.low
        {
            self.slow_to(bus, (speed * SHARE) as u32);
        }
    }

    /// The batch is over: the speed goes back, and the emulated time the
    /// program lost comes back. A program that waited meanwhile lost none.
    pub fn finish(mut self, bus: &mut Bus, now: Instant) -> Duration {
        self.note_lost(bus);
        let speed = self.host_speed(bus, now);
        let held = &mut bus.audio_feed.held;
        let Some(from) = held.from.take() else {
            return Duration::ZERO;
        };
        held.next = speed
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
                guard.look(bus, *now);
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
        guard.look(&mut bus, start + Duration::from_millis(40));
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
        guard.look(&mut bus, start + Duration::from_millis(30));
        assert_eq!(bus.clock.cycles_per_ms(), LEAST);
        bus.end_work_boost();
        assert_eq!(bus.clock.cycles_per_ms(), LEAST);
        guard.finish(&mut bus, start + Duration::from_millis(31));
        assert_eq!(bus.clock.cycles_per_ms(), 30_000);
        assert_eq!(bus.activity.work_cuts, 1);
    }
}
