//! How far behind a machine is whose frames a frontend asks for, as
//! RetroArch does of the libretro core.
//!
//! The program runs its frames by the wall clock, and its backlog says how
//! far behind it is (`Pacer::batch_end`). A frontend asks for one frame
//! after the other and waits between them for the display or for room in
//! its sound buffer, in calls that the core doesn't see. So a long time
//! between two frames may be a late machine or a frontend that waited.
//! The buffer tells the two apart: while it is as full as it usually is,
//! nothing is behind, and once a machine is late, it drains.

use crate::timer::{FRAME, GAP, MAX_LAG};
use std::time::Duration;

/// How much of its usual level the buffer keeps while nothing is late: the
/// frontend's own frames move it by some.
const FULL: f64 = 0.8;
/// How much of the way to a lower level the usual one goes with each frame
/// on time: a second or so for most of it.
const SETTLES: f64 = 0.02;

#[derive(Clone, Debug, Default)]
pub struct FrontendLag {
    /// The buffer's level while frames come on time, in percent.
    usual: f64,
    late: Duration,
    /// The time that no buffer made up for: the sound had a gap, or the
    /// game ran slow.
    lost: Duration,
}

impl FrontendLag {
    /// A frame starts `since` the start of the one before, with the sound
    /// buffer `fill` percent full. None for the fill where it says nothing:
    /// the sound is off, or the frontend runs fast. How far behind the
    /// machine is, if that is known.
    pub fn frame(&mut self, since: Duration, fill: Option<u32>) -> Option<Duration> {
        let Some(fill) = fill.map(f64::from).filter(|_| since < GAP) else {
            // The next level is another's: the frontend's menu or a pause
            // was in between.
            (self.usual, self.late) = (0.0, Duration::ZERO);
            return None;
        };
        let on_time = since <= FRAME;
        if fill > self.usual {
            self.usual = fill;
        } else if on_time {
            self.usual += (fill - self.usual) * SETTLES;
        }
        self.late = (self.late + since).saturating_sub(FRAME);
        if fill >= self.usual * FULL {
            self.late = Duration::ZERO;
        } else if self.late > MAX_LAG {
            self.lost += self.late - FRAME;
            self.late = FRAME;
        }
        Some(self.late)
    }

    /// The time lost so far.
    pub fn lost(&self) -> Duration {
        self.lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// A frontend with a buffer of `size` that it keeps half full: it waits
    /// for room where the machine is early. The machine takes `takes(frame)`
    /// for each frame. How late each was said to be, and the time lost.
    fn play(
        size: Duration,
        frames: u32,
        takes: impl Fn(u32) -> Duration,
    ) -> (Vec<Duration>, Duration) {
        let mut lag = FrontendLag::default();
        let mut level = size / 2;
        let mut since = FRAME;
        let late = (0..frames).map(|frame| {
            let fill = (level.as_secs_f64() / size.as_secs_f64() * 100.0) as u32;
            let late = lag.frame(since, Some(fill)).unwrap();
            let took = takes(frame);
            level = level.saturating_sub(took) + FRAME;
            let waits = level.saturating_sub(size / 2);
            level -= waits;
            since = took + waits;
            late
        });
        (late.collect(), lag.lost())
    }

    #[test]
    fn a_frontend_that_waits_is_not_late() {
        for takes in [MS * 2, MS * 16] {
            let (late, lost) = play(MS * 128, 600, |_| takes);
            assert!(
                late.iter().all(|&l| l < MS * 9) && lost.is_zero(),
                "{late:?}"
            );
        }
        // A display that shows 59.94 frames a second: the waits are longer
        // than a frame, all the time, and the buffer stays as it is.
        let mut lag = FrontendLag::default();
        for _ in 0..60_000 {
            let late = lag.frame(FRAME + Duration::from_micros(17), Some(50));
            assert_eq!(late, Some(Duration::ZERO));
        }
    }

    /// Late now and then, it is behind by the frame's lateness and caught
    /// up soon after; late all the time, it loses time as the program does.
    #[test]
    fn a_machine_that_is_late_is_behind() {
        let (late, lost) = play(MS * 128, 600, |frame| {
            MS * if frame % 100 == 50 { 60 } else { 10 }
        });
        assert!(late[51] > MS * 40, "{late:?}");
        assert!(late[60..150].iter().all(|l| l.is_zero()), "{late:?}");
        assert!(lost.is_zero());
        let (late, lost) = play(MS * 128, 600, |_| MS * 25);
        assert!(late[20..].iter().all(|l| !l.is_zero()), "{late:?}");
        let run = MS * 25 * 600;
        assert!(lost > run / 5 && lost < run / 2, "{lost:?}");
    }

    /// The frontend's menu, a pause and fast forward aren't lateness.
    #[test]
    fn what_the_buffer_does_not_tell_is_not_late() {
        let mut lag = FrontendLag::default();
        assert_eq!(lag.frame(FRAME, Some(50)), Some(Duration::ZERO));
        assert_eq!(lag.frame(MS * 40, None), None);
        assert_eq!(lag.frame(GAP, Some(5)), None);
        assert_eq!(lag.frame(FRAME, Some(5)), Some(Duration::ZERO));
        assert!(lag.lost().is_zero());
    }
}
