//! How much of each frame's time the program gets at `cycles=max` and in
//! `cycles=auto`'s estimate of the host (`timer::Pacer`), and how fast the
//! speed at `max` follows the host. What the program doesn't get, the
//! reserve, lets the host catch up after a frame that took longer.
//!
//! A host needs that room while it is behind the wall clock: without it,
//! emulated time is lost and the sound breaks up. While it isn't, the room
//! only costs speed (#1059), and more than its share where the processor
//! clocks down while the emulator sleeps: at 97 % of each frame instead of
//! 85 %, a handheld (RG Vita Pro) drew the same pictures of Quake II's
//! demo in 24 % less time. So the share goes by how far behind the machine
//! is. The estimate is of a host that keeps up, and a machine that is
//! behind runs under it by the rest of the reserve (`Pacer::ease`).
//!
//! That needs a frontend whose next frame makes up for one that took too
//! long. The others leave `LEAST` all the time (`Pacer::makes_up`).
//!
//! Nothing here reads a clock or asks the host, so the tests play whole
//! sessions of simulated hosts.

use std::time::Duration;

/// The program's share of a frame while the machine keeps up. At all of
/// the frame, the handheld above took 5 % less time still, but no frame
/// had time to spare for the next one.
pub const MOST: f64 = 0.97;
/// Its share a frame or more behind.
pub const LEAST: f64 = 0.85;

/// From this far behind the wall clock, a frame's own time included, the
/// machine is late: a host that keeps up ends a frame up to a frame
/// behind. Chosen: half a frame more, half the way to where the pacer
/// drops the backlog, and what `AutoSpeed` calls a late frame.
pub const LATE: Duration = Duration::from_millis(25);

/// The program's share of the next frame, `behind` the wall clock after
/// one of `period`, its own time included.
pub fn share(behind: Duration, period: Duration) -> f64 {
    let over = behind.saturating_sub(period).as_secs_f64() / period.as_secs_f64();
    MOST - (MOST - LEAST) * over.min(1.0)
}

/// The speed at `max`, which follows what the host has.
#[derive(Default)]
pub struct Follow {
    /// The speed before it came down at once, until it is back.
    from: Option<f64>,
}

impl Follow {
    /// The next speed, from `current` towards `ideal`, what the last frame
    /// says that the host has. It moves a tenth a frame, so that one
    /// unusual frame can't swing it, but at once down to half where the
    /// machine is late (`behind`): a scene that takes the host twice the
    /// time would otherwise lose time for the seven frames that a tenth
    /// each takes to get there.
    ///
    /// A frame that was late for a hitch of the host (a file read, a
    /// shader compiled) looks the same. The frame after it tells them
    /// apart, at the program's usual cost again, and takes the speed back
    /// at once, up to what it was.
    pub fn next(&mut self, current: u32, ideal: f64, behind: Duration) -> f64 {
        let current = current as f64;
        if behind >= LATE {
            if ideal < current * 0.9 {
                self.from.get_or_insert(current);
            }
            return ideal.clamp(current * 0.5, current * 1.1);
        }
        let up = self.from.unwrap_or(0.0).max(current * 1.1);
        let next = ideal.clamp(current * 0.9, up);
        self.from = self.from.filter(|&from| next < from && next > current);
        next
    }

    /// Whether it came down at once and isn't back yet.
    pub fn is_down(&self) -> bool {
        self.from.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: f64 = 1.0 / 60.0;
    /// `Pacer`'s `MAX_LAG`, and how much sound is queued.
    const MOST_LAG: f64 = 0.050;
    const QUEUED: f64 = 0.045;

    /// The same numbers in each run, from 0 to 1.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// What came of a session.
    #[derive(Debug)]
    struct Session {
        /// Emulated time lost, in milliseconds.
        lost: f64,
        /// How often the sound ran dry.
        dry: u32,
        /// Instructions run.
        work: f64,
    }

    /// `seconds` of a program that takes all it gets at `cycles=max`, on a
    /// host that gives, for each time, the instructions it runs a ms and
    /// the seconds a frame is held up besides. With the rule, or at `LEAST`
    /// and a tenth a frame whatever the machine is behind.
    fn session(
        rule: bool,
        seconds: f64,
        scatter: f64,
        host: impl Fn(f64, &mut Noise) -> (f64, f64),
    ) -> Session {
        let period = Duration::from_secs_f64(PERIOD);
        let mut follow = Follow::default();
        let mut noise = Noise(88_172_645_463_325_252);
        let mut out = Session {
            lost: 0.0,
            dry: 0,
            work: 0.0,
        };
        let (mut now, mut behind, mut speed, mut dry) = (0.0f64, PERIOD, 12_000.0f64, false);
        while now < seconds {
            let (runs, held_up) = host(now, &mut noise);
            let runs = runs * (1.0 + scatter * (2.0 * noise.next() - 1.0));
            let lost = behind > MOST_LAG;
            if lost {
                out.lost += (behind - PERIOD) * 1e3;
                behind = PERIOD;
            }
            // A batch runs to the wall clock, and no less than a frame.
            let batch = behind.max(PERIOD);
            let ran = batch * 1e3 * speed;
            let exec = ran / runs / 1e3 + held_up;
            now += exec.max(PERIOD);
            behind = exec;
            let ran_dry = exec > QUEUED;
            out.dry += u32::from(ran_dry && !dry);
            dry = ran_dry;
            out.work += ran;
            let late = Duration::from_secs_f64(if rule { behind } else { 0.0 });
            let share = if rule { share(late, period) } else { LEAST };
            speed = follow.next(speed as u32, share * ran / exec / 1e3, late);
        }
        out
    }

    /// A session with the rule and one at `LEAST`.
    fn both(
        seconds: f64,
        scatter: f64,
        host: impl Fn(f64, &mut Noise) -> (f64, f64),
    ) -> (Session, Session) {
        (
            session(true, seconds, scatter, &host),
            session(false, seconds, scatter, &host),
        )
    }

    fn every(now: f64, seconds: f64) -> bool {
        now > seconds / 2.0 && now % seconds < 0.0167
    }

    #[test]
    fn a_host_with_nothing_else_to_do_gives_nearly_all() {
        let (rule, least) = both(300.0, 0.1, |_, _| (25_000.0, 0.0));
        assert!(rule.work > least.work * 1.13, "{rule:?} {least:?}");
        assert_eq!((rule.lost, rule.dry), (0.0, 0));
    }

    /// A handheld's processor gets warm and runs a third slower.
    #[test]
    fn a_host_that_slows_down_keeps_nearly_all() {
        let (rule, least) = both(600.0, 0.15, |now, _| {
            let warm = ((now - 200.0) / 100.0).clamp(0.0, 1.0);
            (25_000.0 * (1.0 - warm / 3.0), 0.0)
        });
        assert!(rule.work > least.work * 1.12, "{rule:?} {least:?}");
        assert_eq!((rule.lost, rule.dry), (0.0, 0));
    }

    /// Hitches cost their time at any share: about as much is lost, for
    /// more work done.
    #[test]
    fn hitches_cost_no_more_than_before() {
        for (seconds, each) in [(300.0, 5.0), (900.0, 90.0)] {
            let (rule, least) = both(seconds, 0.15, |now, _| {
                (25_000.0, if every(now, each) { 0.06 } else { 0.0 })
            });
            assert!(rule.work > least.work * 1.12, "{rule:?} {least:?}");
            assert!(rule.lost < least.lost * 1.1, "{rule:?} {least:?}");
            assert!(rule.dry <= least.dry + 1, "{rule:?} {least:?}");
        }
    }

    /// Other programs on the host, for 3 s in 8, for 20 s in 60 and all the
    /// time, and a program whose scenes take turns: what the reserve was
    /// for. Less time is lost than with it all the time, the sound runs dry
    /// as often at most, but for a few times where the waits come at
    /// random, and more work is done.
    #[test]
    fn a_busy_host_loses_less_than_before() {
        let bursts = |now: f64, _: &mut Noise| {
            let busy = now % 8.0 < 3.0;
            (if busy { 13_000.0 } else { 25_000.0 }, 0.0)
        };
        let stretches = |now: f64, noise: &mut Noise| {
            if now % 60.0 >= 20.0 {
                return (25_000.0, 0.0);
            }
            (17_000.0, if noise.next() < 0.05 { 0.02 } else { 0.0 })
        };
        let always = |_: f64, noise: &mut Noise| {
            let waits = noise.next() < 0.04;
            let time = if waits {
                0.022 * noise.next() + 0.005
            } else {
                0.0
            };
            (25_000.0, time)
        };
        let scenes = |now: f64, _: &mut Noise| {
            let heavy = now % 8.0 >= 4.0;
            (if heavy { 12_500.0 } else { 25_000.0 }, 0.0)
        };
        let sessions = [
            both(300.0, 0.15, bursts),
            both(600.0, 0.15, stretches),
            both(600.0, 0.15, always),
            both(300.0, 0.15, scenes),
        ];
        for (rule, least) in sessions {
            assert!(rule.lost < least.lost / 2.0, "{rule:?} {least:?}");
            assert!(rule.dry < least.dry + 5, "{rule:?} {least:?}");
            assert!(rule.work > least.work, "{rule:?} {least:?}");
        }
    }

    /// A hitch takes the speed down for one frame, or two where the first
    /// was so long that the second is late too, and a scene that takes
    /// the host twice the time keeps it down.
    #[test]
    fn a_hitch_is_over_with_the_next_frame() {
        let ms = Duration::from_millis;
        let mut follow = Follow::default();
        let mut next =
            |current, ideal, behind| follow.next(current, ideal, ms(behind)).round() as u32;
        assert_eq!(next(30_000, 8_000.0, 40), 15_000);
        assert_eq!(next(15_000, 29_000.0, 12), 29_000);
        assert_eq!(next(29_000, 40_000.0, 15), 31_900);
        assert_eq!(next(31_900, 16_000.0, 30), 16_000);
        assert_eq!(next(16_000, 16_100.0, 16), 16_100);
        assert_eq!(next(16_100, 15_900.0, 16), 15_900);
        // From here on a tenth a frame again.
        assert_eq!(next(15_900, 40_000.0, 16), 17_490);
    }
}
