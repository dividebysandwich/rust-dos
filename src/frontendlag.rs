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
//!
//! The program catches a short backlog up in its next batch. A frontend
//! that waits for the display asks for frames no faster after a late one,
//! so its buffer stays low for seconds, until it has stretched the sound
//! far enough to fill it again. That says nothing of the frames that come
//! on time meanwhile: only a late frame is behind, and what late frames
//! add up to is forgotten once enough frames in a row were on time.

use crate::timer::{FRAME, GAP, MAX_LAG};
use std::time::Duration;

/// The usual level until the buffer shows another, in percent: RetroArch
/// keeps its own half full. A buffer that starts empty fills over seconds,
/// or never with a machine that is too slow from its first frames on.
const HALF: f64 = 50.0;
/// How much of its usual level the buffer keeps while nothing is late: the
/// frontend's own frames move it by some.
const FULL: f64 = 0.8;
/// The most time between two frames that are on time: a twentieth over a
/// frame, which is also what `auto` lets a host lose that keeps up. A
/// display may be a little slower than the machine, at 59.94 or 59
/// pictures a second, and the frontend stretches the sound to it.
const ON_TIME: Duration = Duration::from_micros(17_500);
/// The frames on time in a row after which a machine isn't behind any
/// more. One that misses a picture more often loses over a twentieth of
/// its time.
const KEEPS_UP: u32 = 20;
/// The frames on time in a row, a second's, after which the level that the
/// buffer has becomes its usual one, also where that was higher (fast
/// forward fills it). Sooner, a machine that is late every few frames
/// would have an empty buffer for its usual one.
const SETTLED: u32 = 60;
/// How much of the way to a lower level the usual one goes with each frame
/// from then on: a second or so for most of it.
const SETTLES: f64 = 0.02;

#[derive(Clone, Debug)]
pub struct FrontendLag {
    /// The buffer's level while frames come on time, in percent. A pause
    /// leaves it: the frontend fills the buffer as before after one, and
    /// a machine that is late from then on would never fill it.
    usual: f64,
    /// What the late frames add up to, less what frames made up for.
    late: Duration,
    /// The frames on time in a row, up to `SETTLED`.
    on_time: u32,
    /// Whether the frame before had a level.
    known: bool,
    /// The time that no buffer made up for: the sound had a gap, or the
    /// game ran slow.
    lost: Duration,
}

impl Default for FrontendLag {
    fn default() -> Self {
        Self {
            usual: HALF,
            late: Duration::ZERO,
            on_time: 0,
            known: false,
            lost: Duration::ZERO,
        }
    }
}

impl FrontendLag {
    /// A frame starts `since` the start of the one before, with the sound
    /// buffer `fill` percent full. None for the fill where it says nothing:
    /// the sound is off, or the machine waits. How far behind the machine
    /// is, if that is known.
    pub fn frame(&mut self, since: Duration, fill: Option<u32>) -> Option<Duration> {
        let Some(fill) = fill.map(f64::from) else {
            (self.known, self.late, self.on_time) = (false, Duration::ZERO, 0);
            return None;
        };
        // The time that a frame without a level took says nothing, nor does
        // the time that the frontend stopped for, as in its menu.
        let counts = std::mem::replace(&mut self.known, true) && since < GAP;
        self.usual = self.usual.max(fill);
        if !counts {
            (self.late, self.on_time) = (Duration::ZERO, 0);
            return Some(Duration::ZERO);
        }
        let on_time = since <= ON_TIME;
        self.on_time = if on_time {
            (self.on_time + 1).min(SETTLED)
        } else {
            0
        };
        if self.on_time == SETTLED {
            self.usual += (fill - self.usual) * SETTLES;
        }
        self.late = (self.late + since).saturating_sub(FRAME);
        if fill >= self.usual * FULL || self.on_time >= KEEPS_UP {
            self.late = Duration::ZERO;
        } else if self.late > MAX_LAG {
            self.lost += std::mem::take(&mut self.late);
        }
        Some(if on_time { Duration::ZERO } else { self.late })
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
    /// A picture of a display that shows 59.94 a second.
    const PICTURE: Duration = Duration::from_micros(16_683);

    /// A frontend with a buffer of 128 ms, half full at first. It waits for
    /// the next picture of its `display`, or without one for room in the
    /// buffer, which it keeps half full, where the machine is early. The
    /// machine takes `takes(frame)` for each frame. How late each was said
    /// to be, and the time lost.
    fn play(
        display: Option<Duration>,
        frames: u32,
        takes: impl Fn(u32) -> Duration,
    ) -> (Vec<Duration>, Duration) {
        let size = MS * 128;
        let mut lag = FrontendLag::default();
        let mut level = size / 2;
        let mut since = FRAME;
        let late = (0..frames).map(|frame| {
            let fill = (level.as_secs_f64() / size.as_secs_f64() * 100.0) as u32;
            let late = lag.frame(since, Some(fill)).unwrap();
            let took = takes(frame);
            level = level.saturating_sub(took) + FRAME;
            let waits = match display {
                Some(picture) => {
                    let pictures = took.as_micros().div_ceil(picture.as_micros());
                    picture * pictures as u32 - took
                }
                None => level.saturating_sub(size / 2),
            };
            level = level.saturating_sub(waits);
            since = took + waits;
            late
        });
        (late.collect(), lag.lost())
    }

    #[test]
    fn a_frontend_that_waits_is_not_late() {
        for display in [None, Some(PICTURE)] {
            for takes in [MS * 2, MS * 16] {
                let (late, lost) = play(display, 600, |_| takes);
                assert!(late.iter().all(|l| l.is_zero()), "{late:?}");
                assert!(lost.is_zero());
            }
        }
    }

    /// Late now and then, it is behind by the frame's lateness and caught
    /// up soon after; late all the time, it loses time as the program does.
    #[test]
    fn a_machine_that_is_late_is_behind() {
        let (late, lost) = play(None, 600, |frame| {
            MS * if frame % 100 == 50 { 60 } else { 10 }
        });
        assert!(late[51] > MS * 40, "{late:?}");
        assert!(late[60..150].iter().all(|l| l.is_zero()), "{late:?}");
        assert!(lost.is_zero());
        let (late, lost) = play(None, 600, |_| MS * 25);
        // None at the frame that a backlog is dropped at, as in the program.
        let behind = |l: &[Duration]| l[0] + l[1] > Duration::ZERO;
        assert!(late[20..].windows(2).all(behind), "{late:?}");
        let run = MS * 25 * 600;
        assert!(lost > run / 5 && lost < run / 2, "{lost:?}");
    }

    /// The display keeps the frontend from running the frames faster after
    /// a stall, so the buffer stays low. The frames after it are on time all
    /// the same: taken for late ones, they made a load's stall lag.
    #[test]
    fn a_stall_is_over_with_its_frame() {
        let (late, lost) = play(Some(PICTURE), 600, |frame| {
            MS * if frame == 100 { 300 } else { 12 }
        });
        assert!(late.iter().all(|l| l.is_zero()), "{late:?}");
        assert!(lost > MS * 280 && lost < MS * 290, "{lost:?}");
        let (late, lost) = play(Some(PICTURE), 600, |frame| {
            MS * if frame == 100 { 45 } else { 12 }
        });
        assert!(late[101] > MS * 30, "{late:?}");
        assert!(late[102..].iter().all(|l| l.is_zero()), "{late:?}");
        assert!(lost.is_zero());
    }

    /// The buffer is empty as the content starts, and stays so with a
    /// machine that is too slow from the first frame on. That isn't its
    /// usual level: the machine was never seen as late.
    #[test]
    fn a_machine_too_slow_from_its_start_is_late() {
        let mut lag = FrontendLag::default();
        for _ in 0..600 {
            lag.frame(PICTURE * 2, Some(13));
        }
        assert!(lag.lost() > MS * 1000 * 9, "{:?}", lag.lost());
    }

    /// The level that the buffer has while a machine misses every other
    /// picture doesn't become the usual one: the time it loses counts for
    /// as long as it does.
    #[test]
    fn a_machine_that_misses_pictures_goes_on_losing_time() {
        let lost = |frames: u32| {
            let takes = |frame: u32| MS * if frame % 2 == 0 { 20 } else { 12 };
            play(Some(FRAME), frames, takes).1
        };
        let (once, twice) = (lost(2400), lost(4800));
        assert!(once > MS * 1000 * 15, "{once:?}");
        assert!(twice > once * 19 / 10, "{once:?} {twice:?}");
    }

    /// Fast forward filled the buffer. With a display that is a little
    /// slower than the machine, each frame then starts a little over a
    /// frame after the one before, and the buffer is as full as ever.
    #[test]
    fn a_slower_display_is_not_late() {
        let mut lag = FrontendLag::default();
        for _ in 0..100 {
            lag.frame(MS * 4, Some(100));
        }
        for _ in 0..60_000 {
            let late = lag.frame(MS * 1000 / 59, Some(50));
            assert_eq!(late, Some(Duration::ZERO));
        }
        assert!(lag.lost().is_zero());
        // The usual level is the display's now.
        assert_eq!(lag.frame(MS * 40, Some(45)), Some(Duration::ZERO));
    }

    /// The frontend's menu and a pause aren't lateness. A machine that is
    /// late after one is, though the buffer hasn't filled since.
    #[test]
    fn what_the_buffer_does_not_tell_is_not_late() {
        let mut lag = FrontendLag::default();
        assert_eq!(lag.frame(FRAME, Some(50)), Some(Duration::ZERO));
        assert_eq!(lag.frame(MS * 40, None), None);
        assert_eq!(lag.frame(MS * 40, Some(5)), Some(Duration::ZERO));
        assert_eq!(lag.frame(GAP, Some(5)), Some(Duration::ZERO));
        assert_eq!(lag.frame(FRAME, Some(5)), Some(Duration::ZERO));
        assert!(lag.lost().is_zero());
        assert!(lag.frame(MS * 40, Some(5)).unwrap() > MS * 20);
    }
}
