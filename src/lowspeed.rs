//! The speed of a game that is late at the minimum of its speed range.
//!
//! The range's search never goes under it, and on a slow device that can be
//! too much: Realms of Chaos ran at 0.8 of real time at 20,000 on an RG35XX
//! Pro. Where a game stays late there, this takes over from the search. It
//! goes down to what the device holds, tries more once that keeps up, and
//! hands back to the search once the minimum holds.
//!
//! Only lateness says that it is too fast. How far down is what the host just
//! ran, or its estimate where that is far less: Realms ran at 0.8 of real time
//! from 20,000 down to 6,000, and the estimate said 2,600 from the start. For
//! other games it reads too little, by a third for Quake II, or too much, so
//! the pace judges each speed.
//!
//! A lower speed may not help at first: a game that draws a picture for every
//! second or third one of the display is late until it draws fewer. So it is
//! judged at the lowest speed. If that didn't help either, the game is late
//! for another reason, such as drawing that takes too long by itself, and the
//! search has it back at its least speed. Later tries look at the lowest
//! speed first, ever more rarely. A game that stays late at the lowest speed
//! for long goes back up too, to see whether that is still less late.

/// The windows (`WINDOW_NS`, half a second each) at one speed that are judged
/// together. A frontend's lateness comes in pieces of 50 ms and more, so one
/// window at a small loss has a piece or none.
const JUDGED: u32 = 4;
/// The share of real time under which a measurement is late at the least
/// speed, and the windows late there, less those on time, after which this
/// takes over. A hitch now and then never adds up to that.
const KEPT_UP: f64 = 0.95;
const TAKES_OVER: u32 = 5;
/// The time that a second of the game takes from which a speed is too much.
const LATE: f64 = 1.03;
/// How much of what the host ran as it was late the speed goes down to.
const KEEPS: f64 = 0.97;
/// The host's estimate counts for a step down if it is under this share of
/// what the host seems to have run. That was 0.64 of it or more for Quake II
/// late in a range, and mostly a fifth for Realms of Chaos.
const FAR_LESS: f64 = 0.5;
/// The part of the loss that a step down gains, or what the host ran says
/// nothing of the game: the next one goes to the estimate, or to half.
const GAINS: f64 = 0.5;
/// The part of the loss that is gone at the lowest speed, or the speed isn't
/// what the game is late for.
const HELPS: f64 = 0.25;
/// The first step up, and the windows on time that show that one holds. The
/// next is about twice as far then, up to `CLIMB_MOST`.
const CLIMB_STEP: f64 = 1.1;
const CLIMB_MOST: f64 = 2.0;
const CLIMBED: u32 = 8;
/// The share of the estimate that the speed goes up to where that is
/// `HINTED` times the speed or more, and the windows on time before: 2 s,
/// doubled by each such step that fails.
const HINT_KEEPS: f64 = 0.9;
const HINTED: f64 = 1.05;
const HINT_WAIT: u32 = 4;
/// The windows on time before the first step up, at which a speed counts as
/// proven, and at the least speed before the search has it back: 10 s. Steps
/// up that fail double the first, up to five minutes. The last is 20 s where
/// the game was late again soon after the search had it.
const HOLDS: u32 = 20;
const LONGEST_WAIT: u32 = 600;
const LONGER_HOLD: u32 = 40;
/// The windows on time before the speed goes back up to a proven one.
const RETURNS: u32 = 8;
/// The windows before a lower speed is tried again where it didn't help, those
/// before the least one is while the game is late at the lowest, which can cost
/// more, and the most that both double to: 15 s, a minute and ten minutes.
const REST: u32 = 30;
const STUCK: u32 = 120;
const LONGEST_REST: u32 = 1200;
/// A rest ends where the least speed loses this many times what the game lost
/// where the rest began: another scene is on, and a lower speed may help it.
const WORSE: f64 = 1.5;

/// What a measurement of a game in play showed.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The speed it ran at.
    pub current: u32,
    /// The least that the search goes to, and the least of all.
    pub least: u32,
    pub lowest: u32,
    /// The host's estimate.
    pub estimate: u32,
    /// The share of real time that the game ran at.
    pub pace: f64,
    /// The windows that it took.
    pub windows: u32,
}

#[derive(Clone, Debug)]
pub struct LowSpeed {
    /// The speed, while this decides it.
    at: Option<u32>,
    /// The windows measured and not judged yet, and what they took in all.
    /// Before it takes over, `behind` is those late, less those on time.
    windows: u32,
    took: f64,
    behind: u32,
    /// Where the game became late, and the last speed that it was late at:
    /// the speed, and the time that a second of the game took.
    from: Option<(u32, f64)>,
    last: Option<(u32, f64)>,
    /// The windows on time at this speed, those before the next step up, and
    /// as many after one that failed.
    kept: u32,
    due: u32,
    retry: u32,
    /// The speed before a step up that hasn't shown yet that it holds, and
    /// how far the next one goes.
    tried: Option<u32>,
    /// That speed on the way down from a far step up that failed: the way
    /// ends there.
    back_to: Option<u32>,
    climb: f64,
    /// Whether it went by the estimate, and the windows before one does.
    hinted: bool,
    hint_wait: u32,
    /// What the host seemed to run as the speed went to its estimate, or a
    /// step up since that failed: the steps go halfway there first.
    seemed: u32,
    /// The highest speed that held for `HOLDS`: after a heavy scene, the
    /// speed goes back to that in one step. Before this takes over, whether
    /// the least speed did, or more.
    proven: u32,
    held: bool,
    /// The windows at the least speed before the search has it back, and
    /// those since it had.
    hands_back: u32,
    since: u32,
    /// The windows until a lower speed is tried again where it didn't help,
    /// and the next such rest.
    rest: u32,
    next_rest: u32,
    /// The time that a second of the game took where the rest began, and the
    /// windows at the least speed since, with what they took.
    cost: f64,
    resting: (u32, f64),
    /// Whether the lowest speed is only looked at.
    looks: bool,
    /// The windows late at the lowest speed, and those after which the least
    /// one is tried again.
    stuck: u32,
    next_stuck: u32,
}

impl Default for LowSpeed {
    fn default() -> Self {
        Self {
            at: None,
            windows: 0,
            took: 0.0,
            behind: 0,
            from: None,
            last: None,
            kept: 0,
            due: HOLDS,
            retry: HOLDS,
            tried: None,
            back_to: None,
            climb: CLIMB_STEP,
            hinted: false,
            hint_wait: HINT_WAIT,
            seemed: 0,
            proven: 0,
            held: false,
            hands_back: HOLDS,
            since: u32::MAX,
            rest: 0,
            next_rest: REST,
            cost: 1.0,
            resting: (0, 0.0),
            looks: false,
            stuck: 0,
            next_stuck: STUCK,
        }
    }
}

impl LowSpeed {
    /// Goes on at the speed `at` from before, if there was one. More is tried
    /// sooner: the game or the device may be another now.
    pub fn starting(at: Option<u32>) -> Self {
        Self {
            at,
            due: CLIMBED,
            ..Self::default()
        }
    }

    /// Whether the game keeps up at the least speed.
    pub fn settled(&self) -> bool {
        self.at.is_none() && self.behind == 0
    }

    /// Whether the game is late, and a lower speed didn't help.
    pub fn rests(&self) -> bool {
        self.rest > 0
    }

    /// Whether the game is on the way down from a step up that failed.
    pub fn returns(&self) -> bool {
        self.back_to.is_some()
    }

    /// The speed, while this decides it.
    pub fn at(&self) -> Option<u32> {
        self.at
    }

    /// The speed to go on at after a jump, such as a state loaded: where a
    /// way down isn't judged yet, the one that it began at.
    pub fn goes_on_at(&self) -> Option<u32> {
        self.at.map(|at| self.from.map_or(at, |(speed, _)| speed))
    }

    /// The speed to go on at after a measurement of a game in play, or None
    /// where the search decides.
    pub fn decide(&mut self, seen: Seen) -> Option<u32> {
        self.rest = self.rest.saturating_sub(seen.windows);
        let Some(at) = self.at else {
            return self.watch(seen);
        };
        // The least speed is another now.
        if seen.lowest >= seen.least || at > seen.least {
            self.leave();
            return None;
        }
        // Something else ran in between, such as a load. What the lowest
        // speed was tried for may be over, and is seen where it came from.
        if seen.current != at || at < seen.lowest {
            self.tried = self.tried.filter(|&before| before >= seen.lowest);
            let from = self.from.filter(|_| at <= seen.lowest);
            let back = from.map_or(at, |(speed, _)| speed);
            return self.go(back.max(seen.lowest));
        }
        self.windows += seen.windows;
        self.took += seen.windows as f64 / seen.pace.max(0.01);
        // A step up ends as soon as it has lost what a judged one may, and
        // any speed after a second in which it lost twice that.
        let lost = (self.took - self.windows as f64) / ((LATE - 1.0) * JUDGED as f64);
        let fails = (lost > 1.0 && self.tried.is_some()) || (lost > 2.0 && self.windows >= 2);
        if self.windows < JUDGED && !fails {
            return self.at;
        }
        let (windows, took) = (self.windows, self.took / self.windows as f64);
        (self.windows, self.took) = (0, 0.0);
        if took > LATE {
            self.late(seen, windows, took)
        } else {
            self.on_time(seen, windows)
        }
    }

    /// At the search's speed: takes over once the game stays late at the
    /// least one.
    fn watch(&mut self, seen: Seen) -> Option<u32> {
        self.since = self.since.saturating_add(seen.windows);
        self.kept = if seen.pace < KEPT_UP {
            0
        } else {
            self.kept + seen.windows
        };
        if self.kept >= HOLDS {
            // The scene that it was for is over.
            (self.held, self.next_rest, self.rest) = (true, REST, 0);
        }
        if self.rest > 0 {
            self.rested(seen);
        }
        if seen.lowest >= seen.least || seen.current > seen.least || self.rest > 0 {
            (self.windows, self.took, self.behind) = (0, 0.0, 0);
            return None;
        }
        self.windows += seen.windows;
        self.took += seen.windows as f64 / seen.pace.max(0.01);
        self.behind = if seen.pace < KEPT_UP {
            self.behind + seen.windows
        } else {
            self.behind.saturating_sub(seen.windows)
        };
        if self.behind == 0 {
            (self.windows, self.took) = (0, 0.0);
        }
        if self.behind < TAKES_OVER {
            return None;
        }
        let (windows, took) = (self.windows, self.took / self.windows as f64);
        self.hands_back = if self.since < LONGER_HOLD {
            LONGER_HOLD
        } else {
            HOLDS
        };
        self.since = u32::MAX;
        (self.retry, self.hint_wait) = (HOLDS, HINT_WAIT);
        self.proven = if std::mem::take(&mut self.held) {
            seen.least
        } else {
            0
        };
        (self.tried, self.behind) = (None, 0);
        self.go(seen.current);
        self.late(seen, windows, took)
    }

    fn late(&mut self, seen: Seen, windows: u32, took: f64) -> Option<u32> {
        let at = seen.current;
        (self.climb, self.kept) = (CLIMB_STEP, 0);
        // More was too much: back to the speed before it, or some way.
        if let Some(before) = self.tried.take() {
            if at <= self.proven {
                // Another scene, of which the wait for the one before says
                // nothing.
                (self.proven, self.retry) = (0, HOLDS);
            } else if self.hinted {
                self.hint_wait = (self.hint_wait * 2).min(LONGEST_WAIT);
            } else {
                self.retry = (self.retry * 2).min(LONGEST_WAIT);
            }
            self.seemed = self.seemed.min(at);
            // A step of more than double tried nothing between the two, and a
            // heavier scene may have come since: halfway, in the logarithm,
            // between what the host just ran and its estimate, which reads
            // too little after a load. Half the speed at most, which is the
            // one before where the step was a double. A second such step by
            // the estimate that fails says that the estimate is wrong.
            let ran = at as f64 * KEEPS / took;
            let halfway = (ran * ran.min(seen.estimate as f64)).sqrt();
            let next = if self.hinted && self.hint_wait > HINT_WAIT * 2 {
                before
            } else {
                (halfway.min(at as f64 / CLIMB_MOST) as u32).max(before)
            };
            // Soon where a speed that held is still to be gone back to.
            self.due = if self.proven > next {
                RETURNS
            } else {
                self.retry
            };
            self.go(next);
            self.back_to = (next > before).then_some(before);
            return self.at;
        }
        if at <= seen.lowest {
            return self.late_at_lowest(seen, windows, took);
        }
        let from = *self.from.get_or_insert((at, took));
        // It didn't help the last time: the lowest speed says whether it does
        // now.
        if self.next_rest > REST && from.0 == at {
            self.looks = true;
            return self.step(seen.lowest);
        }
        let last = self.last.replace((at, took));
        let gained = last.is_none_or(|(_, before)| before - took >= (before - 1.0) * GAINS);
        let ran = at as f64 * KEEPS / took;
        let estimate = seen.estimate as f64;
        let jumps = gained && estimate < ran * FAR_LESS;
        self.seemed = if jumps { ran as u32 } else { 0 };
        let next = if estimate < ran * FAR_LESS || (!gained && estimate < ran) {
            estimate
        } else if gained {
            ran
        } else {
            at as f64 / 2.0
        };
        let next = (next as u32).max(seen.lowest);
        let back = self.back_to.filter(|&before| next <= before);
        let next = back.unwrap_or(next);
        self.due = if self.proven > next {
            RETURNS
        } else {
            self.retry
        };
        if back.is_some() {
            self.seemed = 0;
            return self.go(next);
        }
        self.step(next)
    }

    /// There is nothing lower: it helps, or the least speed is as good.
    fn late_at_lowest(&mut self, seen: Seen, windows: u32, took: f64) -> Option<u32> {
        let Some((speed, before)) = self.from.take() else {
            // Another scene may have come since that was judged.
            self.stuck += windows;
            if self.stuck < self.next_stuck {
                return self.at;
            }
            self.next_stuck = (self.next_stuck * 2).min(LONGEST_REST);
            return self.give_up(seen);
        };
        if before - took >= (before - 1.0) * HELPS {
            return self.looked(speed);
        }
        self.rest = self.next_rest;
        self.next_rest = (self.next_rest * 2).min(LONGEST_REST);
        (self.cost, self.resting) = (before, (0, 0.0));
        self.give_up(seen)
    }

    /// Ends a rest where the least speed loses far more than the game did
    /// where that began (`WORSE`).
    fn rested(&mut self, seen: Seen) {
        if seen.current > seen.least {
            self.resting = (0, 0.0);
            return;
        }
        self.resting.0 += seen.windows;
        self.resting.1 += seen.windows as f64 / seen.pace.max(0.01);
        let (windows, took) = self.resting;
        if windows >= JUDGED {
            if took / windows as f64 - 1.0 > (self.cost - 1.0) * WORSE {
                self.rest = 0;
            }
            self.resting = (0, 0.0);
        }
    }

    fn on_time(&mut self, seen: Seen, windows: u32) -> Option<u32> {
        if let Some((from, _)) = self.from
            && self.looks
        {
            return self.looked(from);
        }
        (self.from, self.last, self.stuck) = (None, None, 0);
        (self.next_rest, self.back_to) = (REST, None);
        let at = seen.current;
        self.kept += windows;
        if self.kept >= HOLDS {
            self.next_stuck = STUCK;
            self.proven = self.proven.max(at);
        }
        if self.kept >= CLIMBED && self.tried.take().is_some() {
            self.due = if at == self.proven {
                self.retry
            } else {
                CLIMBED
            };
            if self.hinted {
                self.hint_wait = HINT_WAIT;
            } else {
                self.climb = (self.climb * self.climb).min(CLIMB_MOST);
            }
        }
        if at >= seen.least {
            if self.kept >= self.hands_back {
                (self.held, self.since) = (true, 0);
                return self.give_up(seen);
            }
            return self.at;
        }
        if self.tried.is_some() {
            return self.at;
        }
        let hint = seen.estimate as f64 * HINT_KEEPS;
        let hinted = self.kept >= self.hint_wait && hint >= at as f64 * HINTED;
        if !hinted && self.kept < self.due {
            return self.at;
        }
        (self.tried, self.hinted) = (Some(at), hinted);
        let halfway = (at + self.seemed) as f64 / 2.0;
        let next = if self.hinted {
            hint
        } else if halfway >= at as f64 * CLIMB_STEP {
            halfway
        } else {
            at as f64 * self.climb
        };
        self.go((next as u32).max(self.proven).min(seen.least))
    }

    /// The lowest speed was only looked at, and it helps: the speed goes down
    /// from `from` again, to one that is enough.
    fn looked(&mut self, from: u32) -> Option<u32> {
        if !std::mem::take(&mut self.looks) {
            return self.at;
        }
        self.next_rest = REST;
        self.go(from)
    }

    /// The search has the game back, at its least speed.
    fn give_up(&mut self, seen: Seen) -> Option<u32> {
        self.go(seen.least);
        self.leave();
        Some(seen.least)
    }

    fn leave(&mut self) {
        self.at = None;
        (self.behind, self.kept) = (0, 0);
    }

    /// Goes to `speed`, where the next loss is the first of its kind.
    fn go(&mut self, speed: u32) -> Option<u32> {
        (self.from, self.last, self.looks) = (None, None, false);
        self.back_to = None;
        self.step(speed)
    }

    fn step(&mut self, speed: u32) -> Option<u32> {
        (self.windows, self.took, self.kept) = (0, 0.0, 0);
        self.stuck = 0;
        self.at = Some(speed);
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAST: u32 = 20_000;
    const LOWEST: u32 = 3_000;
    /// What the display gives a frame, in milliseconds.
    const PERIOD: f64 = 16.95;

    /// A device that runs a game, and the lateness that its frontend reports.
    struct Device {
        low: LowSpeed,
        /// What the host's estimate reads.
        estimate: u32,
        /// The time lost and not reported yet, in milliseconds.
        owed: f64,
    }

    impl Device {
        fn new(estimate: u32) -> Self {
            Self {
                low: LowSpeed::default(),
                estimate,
                owed: 0.0,
            }
        }

        /// Half a second at a time of a game whose frames take `cost`
        /// milliseconds at a speed in a window: the speeds, and the share of
        /// real time that each window ran at. The loss is reported in pieces
        /// over 50 ms, and one not reported yet is forgotten with a new speed
        /// (`FrontendLag`).
        fn plays(&mut self, windows: usize, cost: impl Fn(usize, u32) -> f64) -> Vec<(u32, f64)> {
            let mut current = self.low.at().unwrap_or(LEAST);
            (0..windows)
                .map(|i| {
                    let real = (PERIOD / cost(i, current)).min(1.0);
                    self.owed += 500.0 * (1.0 - real);
                    let lost = if self.owed > 50.0 { self.owed } else { 0.0 };
                    self.owed -= lost;
                    let pace = (1.0 - lost / 500.0).max(0.1);
                    let ran = (current, real);
                    let seen = Seen {
                        current,
                        least: LEAST,
                        lowest: LOWEST,
                        estimate: self.estimate,
                        pace,
                        windows: 1,
                    };
                    let next = self.low.decide(seen).unwrap_or(LEAST);
                    if next.abs_diff(current) > current / 20 {
                        self.owed = 0.0;
                    }
                    current = next;
                    ran
                })
                .collect()
        }
    }

    /// Frames that take `fixed` milliseconds at any speed, and a picture's
    /// time at `holds`.
    fn holds(fixed: f64, holds: u32) -> impl Fn(usize, u32) -> f64 {
        move |_, speed| fixed + (PERIOD - fixed) * speed as f64 / holds as f64
    }

    fn mean(ran: &[(u32, f64)]) -> (f64, f64) {
        let of = |sum: f64| sum / ran.len() as f64;
        (
            of(ran.iter().map(|&(speed, _)| speed as f64).sum()),
            of(ran.iter().map(|&(_, real)| real).sum()),
        )
    }

    fn turns(ran: &[(u32, f64)]) -> usize {
        let steps: Vec<bool> = ran
            .windows(2)
            .filter(|two| two[0].0 != two[1].0)
            .map(|two| two[1].0 > two[0].0)
            .collect();
        steps.windows(2).filter(|two| two[0] != two[1]).count()
    }

    /// A game at `low` with a least speed of 45,000, half a second at a time,
    /// in which a second takes `took` at a speed in a window: the speeds.
    fn runs(
        low: &mut LowSpeed,
        windows: usize,
        estimate: u32,
        took: impl Fn(usize, f64) -> f64,
    ) -> Vec<u32> {
        const LEAST: u32 = 45_000;
        let mut current = low.at().unwrap_or(LEAST);
        (0..windows)
            .map(|i| {
                let seen = Seen {
                    current,
                    least: LEAST,
                    lowest: LOWEST,
                    estimate,
                    pace: 1.0 / took(i, current as f64).max(1.0),
                    windows: 1,
                };
                std::mem::replace(&mut current, low.decide(seen).unwrap_or(LEAST))
            })
            .collect()
    }

    /// A game in a range from 100,000 whose lowest speed is 20,000, a window
    /// at a time: the speeds, with the share of real time that each ran at. A
    /// second of it takes `took` at a speed.
    fn steps(
        low: &mut LowSpeed,
        windows: usize,
        estimate: u32,
        took: impl Fn(f64) -> f64,
    ) -> Vec<(u32, f64)> {
        let mut current = low.at().unwrap_or(100_000);
        (0..windows)
            .map(|_| {
                let pace = 1.0 / took(current as f64).max(1.0);
                let next = low.decide(big_step(current, estimate, pace, 1));
                (
                    std::mem::replace(&mut current, next.unwrap_or(100_000)),
                    pace,
                )
            })
            .collect()
    }

    fn big_step(current: u32, estimate: u32, pace: f64, windows: u32) -> Seen {
        Seen {
            current,
            least: 100_000,
            lowest: 20_000,
            estimate,
            pace,
            windows,
        }
    }

    /// Carmageddon II on an RG Vita Pro: in the menu the speed went from
    /// 20,000 to the range's least by the estimate, and the race is too heavy
    /// for that. It went back to 20,000 for 4 s on a device that runs 45,000.
    #[test]
    fn a_heavy_scene_after_a_big_step_up_does_not_undo_it() {
        let mut low = LowSpeed::starting(Some(20_000));
        let menu = steps(&mut low, 4, 177_000, |speed| speed / 200_000.0);
        assert!(menu.iter().all(|&(speed, _)| speed == 20_000), "{menu:?}");
        assert_eq!(low.at(), Some(100_000));
        let race = low.decide(big_step(100_000, 28_882, 0.81, 4)).unwrap();
        assert!((46_000..=49_000).contains(&race), "{race}");
        let ran = steps(&mut low, 30, 45_000, |speed| speed / 45_000.0);
        assert!(ran.iter().all(|&(speed, _)| speed >= 35_000), "{ran:?}");
        assert!(mean(&ran).1 >= 0.97, "{ran:?}");
    }

    /// Where the device holds only the speed before the step, the game is
    /// back near it within 5 s: also where half of a frame's time is the
    /// drawing's, so that what the host ran says too much, as for Realms of
    /// Chaos on an RG35XX Pro.
    #[test]
    fn a_big_step_up_that_only_failed_is_undone() {
        for drawing in [0.0, 0.5] {
            for estimate in [30_000, 90_000] {
                let mut low = LowSpeed::starting(Some(20_000));
                steps(&mut low, 4, 177_000, |_| 1.0);
                assert_eq!(low.at(), Some(100_000));
                let took = |speed| drawing + (1.0 - drawing) * speed / 21_000.0;
                let ran = steps(&mut low, 14, estimate, took);
                assert!(
                    ran[10..].iter().all(|&(speed, _)| speed <= 23_000),
                    "{ran:?}"
                );
            }
        }
    }

    /// An estimate that reads three times too much, over ten minutes: the big
    /// steps up that it brings come ever more rarely.
    #[test]
    fn big_steps_up_that_fail_do_not_go_on() {
        let mut low = LowSpeed::starting(Some(20_000));
        let ran = steps(&mut low, 1200, 90_000, |speed| speed / 30_000.0);
        let (speed, real) = mean(&ran[40..]);
        assert!(speed >= 24_000.0 && real >= 0.97, "{speed} {real} {ran:?}");
        let late = ran[600..].iter().filter(|&&(_, pace)| pace < 0.9).count();
        assert!(late <= 12, "{late} {ran:?}");
    }

    /// The way down from a big step up that failed ends at the speed before
    /// it, also where the estimate says far less, or the drawing takes most
    /// of a frame's time. It went on to 8,000 and to 12,387.
    #[test]
    fn the_way_down_from_a_big_step_ends_where_it_began() {
        for (drawing, estimate) in [(0.0, 8_000), (0.8, 8_000), (0.8, 60_000)] {
            let mut low = LowSpeed::starting(Some(20_000));
            let mut current = 20_000;
            let ran: Vec<u32> = (0..120)
                .map(|i| {
                    let took = match i {
                        0..4 => 0.5,
                        4 => 1.25,
                        _ => drawing + (1.0 - drawing) * current as f64 / 21_000.0,
                    };
                    let seen = Seen {
                        lowest: LOWEST,
                        ..big_step(
                            current,
                            if i < 4 { 177_000 } else { estimate },
                            1.0 / f64::max(took, 1.0),
                            1,
                        )
                    };
                    let next = low.decide(seen).unwrap_or(100_000);
                    std::mem::replace(&mut current, next)
                })
                .collect();
            assert!(ran.contains(&100_000), "{ran:?}");
            assert!(ran.iter().all(|&speed| speed >= 20_000), "{ran:?}");
        }
    }

    /// Late even at the lowest speed after a big step up that failed: it
    /// stays there, where the least speed is worse still. Judged against the
    /// speeds on the way down, it went back to that for 17 s.
    #[test]
    fn a_failed_big_step_does_not_give_the_lowest_speed_up() {
        let mut low = LowSpeed::starting(Some(20_000));
        steps(&mut low, 4, 177_000, |_| 1.0);
        let took = |speed: f64| 1.2 + 0.04 * speed / 20_000.0;
        let ran = steps(&mut low, 40, 60_000, took);
        assert!(
            ran[10..].iter().all(|&(speed, _)| speed == 20_000),
            "{ran:?}"
        );
    }

    /// The estimate says far too much of a scene in which half of a frame's
    /// time is the drawing's: only the first step up that fails takes the way
    /// down through the speeds between.
    #[test]
    fn a_wrong_estimate_brings_the_way_down_once() {
        for estimate in [60_000, 90_000] {
            let mut low = LowSpeed::starting(Some(20_000));
            steps(&mut low, 4, 177_000, |_| 1.0);
            let took = |speed: f64| 0.5 + 0.5 * speed / 21_000.0;
            let ran = steps(&mut low, 1200, estimate, took);
            let late = ran.iter().filter(|&&(_, pace)| pace < 0.97).count();
            assert!(late <= 26, "{late} {ran:?}");
        }
    }

    /// A failed step of a little under a double and one of a little over it
    /// end at nearly the same speed.
    #[test]
    fn the_way_back_from_a_step_has_no_jump_at_a_double() {
        let back = |at: u32| {
            let mut low = LowSpeed::starting(Some(30_000));
            low.tried = Some(30_000);
            low.step(at);
            low.decide(big_step(at, 90_000, 0.9, 4)).unwrap()
        };
        assert_eq!((back(45_000), back(59_900)), (30_000, 30_000));
        assert!((30_000..=30_100).contains(&back(60_100)));
        assert!((39_900..=40_000).contains(&back(80_000)));
    }

    /// A device that holds 35,000 for six minutes, a scene of 8 s that it
    /// holds 25,000 of, and the first one again: it is back over 30,000
    /// within half a minute, and doesn't wait as long as the tries before
    /// that scene had come to.
    #[test]
    fn a_heavy_scene_does_not_bring_back_the_wait_of_the_one_before() {
        let mut low = LowSpeed::default();
        runs(&mut low, 720, 24_000, |_, speed| speed / 35_000.0);
        let holds = |i| if i < 16 { 25_000.0 } else { 35_000.0 };
        let ran = runs(&mut low, 400, 24_000, |i, speed| speed / holds(i));
        assert!(ran[76..].iter().all(|&s| s >= 30_000), "{ran:?}");
    }

    /// An estimate that reads too much, 36,000 of 28,000, doesn't keep the
    /// game from the speed that it held before a heavy moment.
    #[test]
    fn an_estimate_too_high_leaves_the_speed_that_held() {
        let mut low = LowSpeed::default();
        runs(&mut low, 720, 24_000, |_, speed| speed / 28_000.0);
        low.hint_wait = HINT_WAIT;
        let holds = |i| if i < 3 { 18_000.0 } else { 28_000.0 };
        let ran = runs(&mut low, 1300, 36_000, |i, speed| speed / holds(i));
        assert!(ran[40..].iter().all(|&s| s >= 25_000), "{ran:?}");
    }

    /// Drawing takes too long for 5 s in a game that is in time under the
    /// least speed. It isn't left at that one for the whole rest.
    #[test]
    fn a_rest_ends_where_the_least_speed_is_far_worse() {
        let mut low = LowSpeed::default();
        runs(&mut low, 720, 24_000, |_, speed| speed / 28_000.0);
        let ran = runs(&mut low, 200, 24_000, |i, speed| {
            f64::max(speed / 28_000.0, if i < 10 { 1.3 } else { 0.0 })
        });
        let slow = ran.iter().filter(|&&s| s > 30_000).count();
        assert!((1..=12).contains(&slow), "{slow} {ran:?}");
    }

    /// Six minutes in which only the drawing took too long, a light menu, and
    /// a level that a lower speed helps: it gets that at once.
    #[test]
    fn a_rest_does_not_outlive_its_scene() {
        let mut low = LowSpeed::default();
        runs(&mut low, 720, 40_000, |_, _| 1.3);
        assert!(low.rests());
        runs(&mut low, 24, 40_000, |_, _| 0.7);
        assert!(!low.rests());
        let ran = runs(&mut low, 400, 24_000, |_, speed| speed / 28_000.0);
        let slow = ran.iter().filter(|&&s| s > 30_000).count();
        assert!(slow <= 8, "{slow} {ran:?}");
    }

    /// A state loaded while the lowest speed is only looked at: the game goes
    /// on where it came from.
    #[test]
    fn a_state_loaded_does_not_leave_a_game_at_the_lowest_speed() {
        let mut low = LowSpeed::default();
        while low.at() != Some(LOWEST) {
            runs(&mut low, 1, 40_000, |_, _| 1.3);
        }
        assert_eq!(low.goes_on_at(), Some(45_000));
        runs(&mut low, 200, 24_000, |_, speed| speed / 28_000.0);
        assert_eq!(low.goes_on_at(), low.at());
    }

    /// Half of a frame's time is the speed's, and the device holds 12,000. It
    /// gets near that within 10 s and from above, also where the estimate is
    /// off by a third.
    #[test]
    fn the_speed_goes_down_to_what_the_device_holds() {
        for estimate in [8_400, 12_000, 15_600] {
            let ran = Device::new(estimate).plays(600, holds(PERIOD / 2.0, 12_000));
            assert!(ran[24].0 <= 14_100, "{estimate}: {ran:?}");
            assert!(
                ran.iter().all(|&(speed, _)| speed >= 10_000),
                "{estimate}: {ran:?}"
            );
            let (speed, real) = mean(&ran[24..]);
            assert!(
                (10_800.0..=13_000.0).contains(&speed) && real >= 0.98,
                "{estimate}: {speed} {real} {ran:?}"
            );
        }
    }

    /// A game that draws a picture less for every step down is as late as
    /// before until the device holds it.
    #[test]
    fn a_step_down_that_gains_nothing_is_followed_by_a_bigger_one() {
        let steps = |_, speed: u32| if speed < 5_000 { 16.0 } else { 21.2 };
        for estimate in [3_500, 5_000, 6_500, 25_000] {
            let ran = Device::new(estimate).plays(600, steps);
            let down = ran.iter().position(|&(speed, _)| speed < 5_000).unwrap();
            let falls = ran[..=down]
                .windows(2)
                .filter(|two| two[0].0 != two[1].0)
                .count();
            assert!(
                down <= 16 && falls <= 3,
                "{estimate}: {down} {falls} {ran:?}"
            );
            let (speed, real) = mean(&ran[down..]);
            assert!(
                speed >= 3_300.0 && real >= 0.97,
                "{estimate}: {speed} {real} {ran:?}"
            );
        }
    }

    /// Realms of Chaos in RetroArch on an RG35XX Pro, as recorded: from
    /// 20,000 down to 6,400 it ran at these shares of real time, half a second
    /// each, with these estimates. Main's core was in time at up to 5,000, by
    /// its estimate alone, and ran at 3,500 to 4,000 on average.
    #[test]
    fn realms_of_chaos_is_in_time_within_seconds() {
        const LATE_AT: [(f64, u32); 9] = [
            (0.64, 2_637),
            (0.73, 3_421),
            (0.76, 2_125),
            (0.83, 2_023),
            (0.87, 3_138),
            (0.83, 2_551),
            (0.83, 2_138),
            (0.89, 2_279),
            (0.77, 1_775),
        ];
        const IN_TIME_AT: [u32; 12] = [
            3_076, 4_265, 3_786, 4_633, 5_743, 3_862, 4_824, 4_015, 4_915, 4_257, 4_635, 4_448,
        ];
        let mut low = LowSpeed::default();
        let (mut current, mut late, mut sum) = (LEAST, 0, 0);
        for i in 0..80 {
            let (pace, estimate) = if current > 5_000 {
                LATE_AT[i % LATE_AT.len()]
            } else {
                (1.0, IN_TIME_AT[i % IN_TIME_AT.len()])
            };
            if i >= 6 {
                late += u32::from(pace < 1.0);
                sum += current;
            }
            let seen = Seen {
                current,
                least: LEAST,
                lowest: LOWEST,
                estimate,
                pace,
                windows: 1,
            };
            current = low.decide(seen).unwrap_or(LEAST);
        }
        assert!(late <= 6 && sum / 74 >= 3_500, "{late} {}", sum / 74);
    }

    /// Drawing alone takes too long. The first try goes down once, the later
    /// ones only look for 2 s, and in ten minutes there are six in all.
    #[test]
    fn a_lower_speed_that_does_not_help_is_given_up() {
        for estimate in [3_500, 15_000, 25_000] {
            let ran = Device::new(estimate)
                .plays(1200, |_, speed| 20.9 + 0.3 * speed as f64 / LEAST as f64);
            let low = ran.iter().filter(|&&(speed, _)| speed < LEAST).count();
            let tries = ran
                .windows(2)
                .filter(|two| two[0].0 == LEAST && two[1].0 < LEAST)
                .count();
            assert!((2..=6).contains(&tries), "{estimate}: {tries}");
            assert!(
                low <= 20 + (tries - 1) * JUDGED as usize,
                "{estimate}: {tries} {low}"
            );
            assert_eq!(ran[1199].0, LEAST);
        }
    }

    /// The lowest speed helped after all, in a later scene: the speed goes
    /// down in steps then, to one that is enough.
    #[test]
    fn a_later_scene_that_a_lower_speed_helps_gets_it() {
        let mut device = Device::new(12_000);
        device.plays(100, |_, _| 21.2);
        let ran = device.plays(400, holds(PERIOD / 2.0, 12_000));
        let (speed, real) = mean(&ran[200..]);
        assert!(speed >= 10_800.0 && real >= 0.98, "{speed} {real} {ran:?}");
    }

    /// A heavy scene of 20 s, then the game is light again. The speed climbs
    /// back to the least one, and the search has it again.
    #[test]
    fn a_game_that_gets_lighter_comes_back_up() {
        let mut device = Device::new(12_000);
        device.plays(40, holds(PERIOD / 2.0, 8_000));
        assert!(device.low.at().is_some());
        let ran = device.plays(300, |_, _| 12.0);
        assert_eq!(device.low.at(), None, "{ran:?}");
        assert!(turns(&ran) == 0, "{ran:?}");
        // Where the estimate shows it, within 20 s.
        let mut device = Device::new(8_000);
        device.plays(40, holds(PERIOD / 2.0, 8_000));
        device.estimate = 40_000;
        device.plays(40, |_, _| 12.0);
        assert_eq!(device.low.at(), None);
    }

    /// The game was in time at a low speed, and then its drawing alone takes
    /// too long. It doesn't stay low for that, also not at the lowest speed,
    /// and is at the least one for nearly all of the ten minutes.
    #[test]
    fn a_later_scene_that_a_lower_speed_does_not_help_goes_back_up() {
        for holds_most in [12_000, 3_300] {
            let mut device = Device::new(12_000);
            device.plays(100, holds(PERIOD / 2.0, holds_most));
            assert!(device.low.at().is_some());
            let ran = device.plays(1200, |_, speed| 20.9 + 0.3 * speed as f64 / LEAST as f64);
            let low = ran.iter().filter(|&&(speed, _)| speed < LEAST).count();
            assert!(low <= 200, "{holds_most}: {low} {ran:?}");
        }
    }

    /// A dip of 3 s each minute for half an hour: each time the search has
    /// the game back long before the next one.
    #[test]
    fn dips_far_apart_do_not_keep_the_search_away() {
        let mut device = Device::new(12_000);
        for dip in 0..30 {
            device.plays(114, |_, _| 12.0);
            assert_eq!(device.low.at(), None, "{dip}");
            device.plays(6, |_, _| 28.0);
        }
    }

    /// Dips of 3 s twice a minute, after a scene that was late at any speed:
    /// the search still has the game back before each next one.
    #[test]
    fn dips_after_an_unhelped_scene_do_not_keep_the_search_away() {
        let mut device = Device::new(12_000);
        device.plays(60, |_, _| 12.0);
        device.plays(300, |_, speed| 20.9 + 0.3 * speed as f64 / LEAST as f64);
        device.plays(140, |_, _| 12.0);
        for dip in 0..20 {
            device.plays(6, |_, _| 28.0);
            device.plays(54, |_, _| 12.0);
            assert_eq!(device.low.at(), None, "{dip}");
        }
    }

    /// A pause while the lowest speed is only looked at: the game goes on at
    /// the speed that it came from.
    #[test]
    fn a_pause_does_not_leave_a_game_at_the_lowest_speed() {
        let mut device = Device::new(12_000);
        device.plays(40, |_, _| 21.2);
        for _ in 0..60 {
            if device.low.at() == Some(LOWEST) {
                break;
            }
            device.plays(1, |_, _| 21.2);
        }
        assert_eq!(device.low.at(), Some(LOWEST));
        let seen = Seen {
            current: LEAST,
            least: LEAST,
            lowest: LOWEST,
            estimate: 12_000,
            pace: 0.8,
            windows: 1,
        };
        assert_eq!(device.low.decide(seen), Some(LEAST));
    }

    /// Something else keeps the device busy for 3 s, in a game that held the
    /// least speed: it is back there within 10 s.
    #[test]
    fn a_dip_of_seconds_is_soon_over() {
        let mut device = Device::new(12_000);
        let ran = device.plays(100, |i, _| if (30..36).contains(&i) { 28.0 } else { 12.0 });
        assert!(ran.iter().any(|&(speed, _)| speed < LEAST), "{ran:?}");
        assert!(
            ran[56..].iter().all(|&(speed, _)| speed == LEAST),
            "{ran:?}"
        );
        assert_eq!(device.low.at(), None);
    }

    /// A heavy scene every 20 s: the speed turns at most six times a minute.
    #[test]
    fn heavy_and_light_scenes_in_turn_do_not_flap() {
        let ran = Device::new(12_000).plays(1200, |i, speed| {
            if i / 40 % 2 == 0 {
                holds(PERIOD / 2.0, 12_000)(i, speed)
            } else {
                12.0
            }
        });
        assert!(turns(&ran) <= 60, "{} {ran:?}", turns(&ran));
    }

    /// The search keeps a game that has a hitch of 60 ms every 2 s, one over
    /// the least speed, and one that has nothing lower to go to.
    #[test]
    fn the_search_decides_everywhere_else() {
        let seen = Seen {
            current: LEAST,
            least: LEAST,
            lowest: LOWEST,
            estimate: 12_000,
            pace: 0.8,
            windows: 1,
        };
        let mut low = LowSpeed::default();
        for i in 0..400 {
            let pace = if i % 4 == 0 { 500.0 / 560.0 } else { 1.0 };
            assert_eq!(low.decide(Seen { pace, ..seen }), None, "{i}");
        }
        for other in [
            Seen {
                current: 21_000,
                ..seen
            },
            Seen {
                lowest: LEAST,
                ..seen
            },
        ] {
            let mut low = LowSpeed::default();
            assert!((0..100).all(|_| low.decide(other).is_none()), "{other:?}");
        }
    }

    /// A load runs at the search's speed. After it, the game goes on where it
    /// was.
    #[test]
    fn a_game_goes_on_at_its_low_speed_after_a_load() {
        let mut device = Device::new(12_000);
        device.plays(40, holds(PERIOD / 2.0, 12_000));
        let held = device.low.at();
        assert!(held.is_some());
        let seen = Seen {
            current: LEAST,
            least: LEAST,
            lowest: LOWEST,
            estimate: 12_000,
            pace: 0.8,
            windows: 1,
        };
        assert_eq!(device.low.decide(seen), held);
    }
}
