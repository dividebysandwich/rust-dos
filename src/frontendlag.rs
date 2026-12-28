//! How far behind a machine is whose frames a frontend asks for, as
//! RetroArch does of the libretro core.
//!
//! The program runs its frames by the wall clock, and its backlog says how
//! far behind it is (`Pacer::batch_end`). A frontend asks for one frame
//! after the other and waits between them for the display or for room in
//! its sound buffer, in calls that the core doesn't see. So the time
//! between the frames is what there is: a machine that keeps up has them as
//! far apart as the display's pictures (`FrontendLag::period`), and what
//! they take longer adds up.
//!
//! The program catches a short backlog up in its next batch. RetroArch does
//! too where it waits for its sound buffer: after a hitch it asks for the
//! next frames at once, until the buffer is as full as before. With a game
//! that takes most of the host's time, that is half a second for a hitch of
//! 50 ms (Doom on an RG35XX Pro). So only what isn't caught up after
//! `CATCHES_UP` is lost: counted at once, each such hitch took the speed
//! down, and ended the steps up.
//!
//! The buffer's level only says that a late frame does no harm yet. It
//! can't say that a machine is on time again: RetroArch hands the sound on
//! in pieces of 16 ms, a quarter of the buffer, and on that device a
//! machine 6 % too slow read as full enough every few frames.

use crate::timer::{FRAME, GAP, MAX_LAG};
use std::collections::VecDeque;
use std::time::Duration;

/// The level, in percent, from which a late frame isn't behind: RetroArch
/// keeps its buffer half full, and its own frames move it by some.
const ENOUGH: u32 = 40;
/// The most that a frame on time takes over the display's period: a
/// twentieth, which is also what `auto` lets a host lose that keeps up.
const ON_TIME: f64 = 1.05;
/// The displays that the frontend's word counts for, in pictures a second.
/// Faster ones don't hold a game of 60 back.
const RATES: std::ops::RangeInclusive<f32> = 40.0..=60.0;
/// The time between the display's pictures until it is known, and the most
/// it can be unless the frontend says that its display is slower
/// (`shown_at`): a little over that of 60 and of 59 pictures a second.
const PERIOD: Duration = Duration::from_micros(16_750);
const LONGEST_PERIOD: Duration = Duration::from_micros(17_050);
/// The frames that the period is averaged over, two seconds', and how many
/// of these averages are kept: the least but one of them counts.
const AVERAGED: u32 = 120;
const AVERAGES: usize = 8;
/// An average under this has frames in it that the frontend ran as fast as
/// it could.
const FASTER: Duration = Duration::from_micros(16_500);
/// The share of the time that the machine works in, up to which the frames
/// come as the display does, and not as the machine can.
const SPARE: f64 = 0.85;
/// The frames that the frontend has to catch a late one up, half a second's.
const CATCHES_UP: usize = 30;
/// More than this is no hitch that it catches up: RetroArch's buffer is 64
/// ms long, and once it is empty, only its filling comes back. That is
/// lost at once, so a machine far too slow is seen within a measurement.
const EMPTIES: Duration = Duration::from_millis(75);
/// What a machine that is late all the time adds in `CATCHES_UP` frames at
/// least, while the display's period is a guess (`learned`): a fiftieth. A
/// display of 59 pictures a second reads as 1.2 % late by the guess.
const GROWS: Duration = Duration::from_millis(10);
/// A hitch over `MAX_LAG` that comes this many frames after another one, or
/// sooner, is lost at once: the buffer ran dry in both, and that it is full
/// again before the next one doesn't bring the sound back.
const AGAIN: u32 = 45;

#[derive(Clone, Debug)]
pub struct FrontendLag {
    /// The time between the display's pictures, and the most that it can be.
    period: Duration,
    longest: Duration,
    /// The frames that are averaged for it, how long they took and how long
    /// the machine worked in them, and the averages before.
    frames: (u32, Duration, Duration),
    averages: VecDeque<Duration>,
    /// What the late frames add up to, less what frames made up for.
    late: Duration,
    /// `late` after each of the last frames, up to `CATCHES_UP` of them. The
    /// least of them is what wasn't caught up.
    after: VecDeque<Duration>,
    /// What wasn't, until it is over `MAX_LAG`: the program's pacer drops a
    /// backlog in one piece too, and `auto` counts the pieces. Frames sooner
    /// than the period take it off again.
    owed: Duration,
    /// The frames since the last hitch over `MAX_LAG`.
    since_hitch: u32,
    /// Whether the frame before had a level.
    known: bool,
    /// The time that nothing made up for: the sound had a gap, or the game
    /// ran slow.
    lost: Duration,
}

impl Default for FrontendLag {
    fn default() -> Self {
        Self {
            period: PERIOD,
            longest: LONGEST_PERIOD,
            frames: Default::default(),
            averages: VecDeque::with_capacity(AVERAGES + 1),
            late: Duration::ZERO,
            after: VecDeque::with_capacity(CATCHES_UP + 1),
            owed: Duration::ZERO,
            since_hitch: AGAIN,
            known: false,
            lost: Duration::ZERO,
        }
    }
}

impl FrontendLag {
    /// A frame starts `since` the start of the one before, in which the
    /// machine `worked` for so long, with the sound buffer `fill` percent
    /// full. None for the fill where the time says nothing: the sound is
    /// off, or the machine waits. How far behind the machine is, if that is
    /// known.
    pub fn frame(
        &mut self,
        since: Duration,
        worked: Duration,
        fill: Option<u32>,
    ) -> Option<Duration> {
        let Some(fill) = fill else {
            self.known = false;
            self.frames = Default::default();
            self.forget();
            return None;
        };
        // The time that a frame without a level took says nothing, nor does
        // the time that the frontend stopped for, as in its menu.
        if !std::mem::replace(&mut self.known, true) || since >= GAP {
            self.frames = Default::default();
            self.forget();
            return Some(Duration::ZERO);
        }
        self.learn_period(since, worked);
        let before = self.late;
        if since <= self.period {
            let sooner = self.period - since;
            if self.learned() {
                self.owed = self.owed.saturating_sub(sooner.saturating_sub(self.late));
            }
            self.late = self.late.saturating_sub(sooner);
        } else if worked * 4 >= self.period {
            self.late += since - self.period;
        }
        // Else no speed would make up for it: nearly all of the time is the
        // frontend's or the display's.
        self.since_hitch = self.since_hitch.saturating_add(1);
        let hitch = before <= MAX_LAG && self.late > MAX_LAG;
        let again = hitch && std::mem::take(&mut self.since_hitch) < AGAIN;
        if again || self.late > EMPTIES {
            self.lost += self.owed + self.late;
            self.forget();
        } else {
            self.catch_up();
        }
        let harmless = since <= self.period.mul_f64(ON_TIME) || fill >= ENOUGH;
        Some(if harmless { Duration::ZERO } else { self.late })
    }

    /// Whether `period` is the display's, as its frames showed. What the
    /// frontend says of it doesn't do: that can be the game's 60.
    fn learned(&self) -> bool {
        !self.averages.is_empty()
    }

    /// The time between the display's pictures shows in frames that leave
    /// the machine time to spare. One that never has any may be late in all
    /// of them.
    fn learn_period(&mut self, since: Duration, worked: Duration) {
        let (frames, took, work) = &mut self.frames;
        *frames += 1;
        *took += since;
        *work += worked;
        if *frames < AVERAGED {
            return;
        }
        let average = *took / AVERAGED;
        let spare = work.as_secs_f64() < took.as_secs_f64() * SPARE;
        self.frames = Default::default();
        if !spare || average < FASTER {
            return;
        }
        self.averages.push_back(average);
        if self.averages.len() > AVERAGES {
            self.averages.pop_front();
        }
        // The least can have the frames that caught a hitch up, and the
        // average before it the hitch: a display of 59 pictures a second
        // read as 60 then, and each frame on time as late.
        let mut least: Vec<Duration> = self.averages.iter().copied().collect();
        least.sort_unstable();
        let average = least.get(1).copied().unwrap_or(least[0]);
        self.period = average.clamp(FRAME, self.longest);
    }

    /// The frontend ran the last frame ahead of its time, as in fast forward.
    /// An average with such frames in it says nothing of the display.
    pub fn raced(&mut self) {
        self.frames = Default::default();
    }

    /// The frontend waits for a display of `rate` pictures a second, or
    /// doesn't say.
    pub fn shown_at(&mut self, rate: Option<f32>) {
        let period = rate
            .filter(|rate| RATES.contains(rate))
            .map_or(PERIOD, |rate| {
                // What it says is a little off, or the game's 60.
                Duration::from_secs_f64(1.006 / rate as f64)
            });
        let longest = period.max(LONGEST_PERIOD);
        if longest != self.longest {
            (self.longest, self.period) = (longest, period.min(longest));
            self.averages.clear();
        }
    }

    /// What the frontend hasn't caught up for `CATCHES_UP` frames is over.
    /// With the display's period known, all of it is lost: Doom on an RG35XX
    /// Pro ran 1.2 % too slow in single pictures that came late, and four
    /// fifths of that didn't count. With a guess, a short hitch that nothing
    /// was added to isn't.
    fn catch_up(&mut self) {
        self.after.push_back(self.late);
        if self.after.len() <= CATCHES_UP {
            return;
        }
        self.after.pop_front();
        let first = self.after.front().copied().unwrap_or_default();
        let left = self.after.iter().copied().min().unwrap_or_default();
        let grows = self.late.saturating_sub(first) >= GROWS;
        if self.learned() || grows || left > MAX_LAG {
            self.owed += left;
        } else if left.is_zero() {
            // It was on time in between: uneven frames.
            self.owed = Duration::ZERO;
        }
        self.late -= left;
        for late in &mut self.after {
            *late -= left;
        }
        if self.owed > MAX_LAG {
            self.lost += std::mem::take(&mut self.owed);
        }
    }

    /// Nothing is behind now, or what was says nothing of what comes: the
    /// machine runs at another speed from here on.
    pub fn forget(&mut self) {
        (self.late, self.owed) = (Duration::ZERO, Duration::ZERO);
        self.after.clear();
    }

    /// What the late frames add up to and isn't lost yet.
    pub fn owes(&self) -> Duration {
        self.late + self.owed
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
        let mut took = FRAME;
        let late = (0..frames).map(|frame| {
            let fill = (level.as_secs_f64() / size.as_secs_f64() * 100.0) as u32;
            let late = lag.frame(since, took, Some(fill)).unwrap();
            took = takes(frame);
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

    /// A hitch that the frontend catches up isn't lost, however often one
    /// comes. The machine has little time to spare: 2.7 ms of a frame.
    #[test]
    fn a_hitch_that_is_caught_up_costs_nothing() {
        for every in [600, 60] {
            let hitch = |frame: u32| MS * if frame % every == 30 { 70 } else { 14 };
            let (late, lost) = play(None, 600, hitch);
            assert!(late[31] > MS * 50, "{late:?}");
            assert!(lost.is_zero(), "{every}: {lost:?}");
        }
        // Eight a second empty the buffer each time.
        let hitch = |frame: u32| MS * if frame % 8 == 5 { 80 } else { 12 };
        let (_, lost) = play(None, 600, hitch);
        assert!(lost > MS * 63 * 70, "{lost:?}");
    }

    /// A display of 59 pictures a second that shows each up to 4 ms late,
    /// after a fast forward: it loses less than a five hundredth, which is
    /// too little for `auto` to act on.
    #[test]
    fn an_uneven_display_loses_next_to_nothing() {
        let mut lag = FrontendLag::default();
        for _ in 0..100 {
            lag.frame(MS * 4, MS * 4, Some(100));
        }
        let (mut seed, mut before) = (1u32, 0);
        for _ in 0..6000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let shown = (seed >> 16) as u64 % 4000;
            let since = Duration::from_micros(16_949 + shown - before);
            before = shown;
            lag.frame(since, MS * 10, Some(20));
        }
        assert!(lag.lost() < MS * 200, "{:?}", lag.lost());
    }

    /// Frames as far apart as the pictures of a display of 59 a second, on
    /// a machine that never has time to spare. By the guess of its period
    /// they are 1.2 % too long, which isn't taken for lateness, nor once
    /// the period is learned.
    #[test]
    fn a_display_of_59_is_not_late_by_a_guess() {
        for learns in [false, true] {
            let mut lag = FrontendLag::default();
            if learns {
                for _ in 0..240 {
                    lag.frame(MS * 1000 / 59, MS * 11, Some(50));
                }
            }
            assert_eq!(lag.learned(), learns);
            for _ in 0..6000 {
                lag.frame(MS * 1000 / 59, MS * 16, Some(20));
            }
            assert!(lag.lost().is_zero(), "{learns}: {:?}", lag.lost());
        }
    }

    /// As Doom does on an RG35XX Pro: every 40th picture comes 8 ms late, 1.2
    /// %, and nothing makes up for it. With the display known, that counts.
    #[test]
    fn single_late_pictures_add_up() {
        let mut lag = FrontendLag::default();
        for _ in 0..240 {
            lag.frame(MS * 1000 / 59, MS * 11, Some(50));
        }
        for frame in 0..2400 {
            let hitch = MS * if frame % 40 == 39 { 8 } else { 0 };
            lag.frame(MS * 1000 / 59 + hitch, MS * 16 + hitch, Some(20));
        }
        assert!(lag.lost() > MS * 400 && lag.lost() <= MS * 480, "{:?}", lag.lost());
    }

    /// A machine that is always a little too slow loses that share of the
    /// time, in pieces over `MAX_LAG` each. One far too slow is seen within
    /// a second.
    #[test]
    fn a_machine_that_is_a_little_too_slow_loses_time() {
        for (percent, takes) in [(3, 17_170), (10, 18_340), (25, 20_840)] {
            let (_, lost) = play(None, 1200, |_| Duration::from_micros(takes));
            let slow = FRAME * 1200 * percent / 100;
            let share = lost.as_secs_f64() / slow.as_secs_f64();
            assert!((0.7..1.1).contains(&share), "{percent}%: {lost:?}");
        }
        let mut lag = FrontendLag::default();
        for frame in 0..600 {
            let before = lag.lost();
            let takes = Duration::from_micros(17_170);
            lag.frame(takes, takes, Some(20));
            let piece = lag.lost() - before;
            assert!(piece.is_zero() || piece > MAX_LAG, "{frame}: {piece:?}");
        }
        let (_, lost) = play(None, 40, |_| Duration::from_micros(20_840));
        assert!(!lost.is_zero());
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

    /// Too slow from the first frame on, with a buffer that never fills.
    #[test]
    fn a_machine_too_slow_from_its_start_is_late() {
        let mut lag = FrontendLag::default();
        for _ in 0..600 {
            lag.frame(PICTURE * 2, MS * 25, Some(13));
        }
        assert!(lag.lost() > MS * 1000 * 9, "{:?}", lag.lost());
    }

    /// A machine that misses every other picture loses that time for as long
    /// as it does.
    #[test]
    fn a_machine_that_misses_pictures_goes_on_losing_time() {
        let lost = |frames: u32| {
            let takes = |frame: u32| MS * if frame.is_multiple_of(2) { 20 } else { 12 };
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
            lag.frame(MS * 4, MS * 4, Some(100));
        }
        for _ in 0..60_000 {
            let late = lag.frame(MS * 1000 / 59, MS * 10, Some(50));
            assert_eq!(late, Some(Duration::ZERO));
        }
        assert!(lag.lost().is_zero());
        // A late frame does no harm while the buffer has enough.
        assert_eq!(lag.frame(MS * 40, MS * 40, Some(45)), Some(Duration::ZERO));
    }

    /// Doom on an RG35XX Pro, 6 % too slow for ten seconds after it was on
    /// time with its display of 59 pictures a second: the time between the
    /// frames in milliseconds, rounded. The buffer's level jumps between
    /// empty and half full all the while.
    #[test]
    fn a_level_that_jumps_does_not_hide_a_slow_machine() {
        const TOOK: [u64; 40] = [
            18, 18, 19, 20, 18, 18, 18, 17, 19, 18, 18, 18, 18, 18, 19, 18, 18, 19, 18, 18, 18, 19,
            17, 18, 17, 17, 18, 18, 18, 18, 17, 18, 17, 18, 18, 17, 18, 18, 19, 18,
        ];
        let mut lag = FrontendLag::default();
        for _ in 0..240 {
            lag.frame(MS * 1000 / 59, MS * 11, Some(50));
        }
        assert!(lag.lost().is_zero());
        for (frame, &took) in TOOK.iter().cycle().take(550).enumerate() {
            let fill = [8, 21, 35, 52, 27][frame % 5];
            lag.frame(MS * took as u32, MS * 15, Some(fill));
        }
        let lost = lag.lost();
        assert!(lost > MS * 450 && lost < MS * 700, "{lost:?}");
    }

    /// A hitch at the end of one average that the frontend catches up in the
    /// next, which is short by that. The frames after it are on time all the
    /// same.
    #[test]
    fn a_hitch_between_two_averages_leaves_the_displays_period() {
        let mut lag = FrontendLag::default();
        let picture = MS * 1000 / 59;
        for frame in 0..2400 {
            let took = match frame {
                360 => picture + MS * 33,
                361..391 => picture - Duration::from_micros(1100),
                _ => picture,
            };
            lag.shown_at(Some(59.0));
            lag.frame(took, MS * 12, Some(50));
        }
        assert!(lag.lost().is_zero(), "{:?}", lag.lost());
    }

    /// Fast forward ends in the middle of an average, on a display of 50
    /// pictures a second.
    #[test]
    fn a_fast_forward_leaves_the_displays_period() {
        let mut lag = FrontendLag::default();
        lag.shown_at(Some(50.0));
        for frame in 0..1200 {
            let races = frame < 20;
            let (took, worked) = if races { (5, 4) } else { (20, 12) };
            lag.frame(MS * took, MS * worked, Some(50));
            if races {
                lag.raced();
            }
        }
        assert!(lag.lost().is_zero(), "{:?}", lag.lost());
    }

    /// The share of `frames` lost that take `takes`, in which the machine
    /// works for `worked`, on a display of `rate` pictures a second.
    fn share_lost(takes: Duration, worked: Duration, rate: Option<f32>) -> f64 {
        let mut lag = FrontendLag::default();
        for _ in 0..600 {
            lag.shown_at(rate);
            lag.frame(takes, worked, Some(20));
        }
        lag.lost().as_secs_f64() / (takes * 600).as_secs_f64()
    }

    /// The frontend and the machine share a frame that is too long: neither
    /// is slow, but the game is late, and a lower speed helps. The same with
    /// a frontend that needs more, and where 15 ms of work miss every other
    /// picture for a little of the frontend's.
    #[test]
    fn a_frontend_that_needs_much_of_the_time_makes_the_machine_late() {
        for (frontend, machine) in [(9, 9), (11, 7), (13, 5)] {
            let lost = share_lost(MS * (frontend + machine), MS * machine, Some(60.0));
            assert!(
                (0.04..0.08).contains(&lost),
                "{frontend} + {machine}: {lost}"
            );
        }
        assert!(share_lost(PICTURE * 2, MS * 15, Some(60.0)) > 0.45);
    }

    /// A display of 50 or 57 pictures a second takes the time, not the
    /// machine, as the frontend says. Nor does a frontend that takes nearly
    /// all of it alone.
    #[test]
    fn a_slow_display_or_frontend_is_not_a_late_machine() {
        for rate in [50, 57, 59] {
            let takes = Duration::from_secs(1) / rate;
            assert_eq!(share_lost(takes, MS * 14, Some(rate as f32)), 0.0, "{rate}");
        }
        assert!(
            share_lost(MS * 22, MS * 18, Some(50.0)) > 0.05,
            "slower than its display"
        );
        assert_eq!(share_lost(MS * 30, MS * 3, None), 0.0);
        // A faster display, or none that it waits for: the frontend asks for
        // the core's 60 frames, in which a mode of 70 Hz runs as well.
        for rate in [
            Some(60.0),
            Some(70.0),
            Some(90.0),
            Some(120.0),
            Some(144.0),
            None,
        ] {
            assert_eq!(share_lost(FRAME, MS * 14, rate), 0.0, "{rate:?}");
        }
        assert!(share_lost(MS * 18, MS * 16, Some(144.0)) > 0.04);
    }

    /// The frontend's menu and a pause aren't lateness. A machine that is
    /// late after one is, though the buffer hasn't filled since.
    #[test]
    fn what_the_buffer_does_not_tell_is_not_late() {
        let mut lag = FrontendLag::default();
        assert_eq!(lag.frame(FRAME, FRAME, Some(50)), Some(Duration::ZERO));
        assert_eq!(lag.frame(MS * 40, MS * 40, None), None);
        assert_eq!(lag.frame(MS * 40, MS * 40, Some(5)), Some(Duration::ZERO));
        assert_eq!(lag.frame(GAP, GAP, Some(5)), Some(Duration::ZERO));
        assert_eq!(lag.frame(FRAME, FRAME, Some(5)), Some(Duration::ZERO));
        assert!(lag.lost().is_zero());
        assert!(lag.frame(MS * 40, MS * 40, Some(5)).unwrap() > MS * 20);
    }
}
