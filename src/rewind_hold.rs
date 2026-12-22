//! Rewind's hotkey (Alt+F11) held and let go. Holding goes back through
//! the states rewind kept, slowly at first, so that the player can see
//! where the game is, and faster the longer the key is held. Letting go
//! leaves the machine paused on the state reached, until the next key,
//! mouse click or gamepad button, which goes on to the game. Pressing
//! the hotkey again goes on back from there.
//!
//! In that pause, Left (the arrow key, the d-pad, the left stick) steps
//! back a state and Right steps forward one, as far as the state
//! rewinding started from; neither resumes the game. The message says
//! so, and says when a step found no older or newer state.
//!
//! The pace is a speed in seconds of the game a second, so a step waits
//! for the emulated time between the state it showed and the one before
//! it, divided by the speed: states taken further apart step more slowly
//! at the same speed. A step is taken at most once a frame.

use std::time::{Duration, Instant};

/// How fast holding goes back at first, in seconds of the game a second:
/// as fast as the game played, so a step can be followed and the key let
/// go at the right moment.
pub const START_SPEED: f64 = 1.0;

/// How fast holding goes back once held for `RAMP`: about the pace of a
/// state every third frame at 60 frames a second with a state every half
/// second, which crosses a minute of play in six seconds.
pub const TOP_SPEED: f64 = 10.0;

/// How long the key is held before going back at `TOP_SPEED`. The speed
/// grows by the same factor in each equal part of it (1x, 1.6x, 2.5x,
/// 4x, 6.3x, 10x every half second), so it speeds up evenly to the eye.
pub const RAMP: Duration = Duration::from_millis(2500);

/// How much earlier than due a step may go: a quarter of a 60 Hz frame,
/// so that a step due every third frame isn't put off to the fourth when
/// the frame's check comes a moment early.
pub const EARLY: Duration = Duration::from_millis(4);

/// The speed of going back, in seconds of the game a second, with the
/// key held for `held`.
pub fn speed(held: Duration) -> f64 {
    let part = (held.as_secs_f64() / RAMP.as_secs_f64()).min(1.0);
    START_SPEED * (TOP_SPEED / START_SPEED).powf(part)
}

/// The wait before the next step back, with the key held for `held` and
/// `gap_ns` of emulated time between the state stepped from and the one
/// stepped to.
pub fn step_delay(held: Duration, gap_ns: u64) -> Duration {
    Duration::from_secs_f64(gap_ns as f64 / 1e9 / speed(held))
}

/// Which way a step went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Back,
    Forward,
}

/// What a gamepad did in the pause after rewinding (`pad_pressed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadPress {
    None,
    /// A button that ends the pause.
    Resume,
    /// Left or Right on the d-pad or the left stick: a step.
    Step(Way),
}

/// The gamepad inputs (`padmap::INPUTS`) that step back and forward in
/// the pause after rewinding.
pub fn pad_step_inputs() -> (u32, u32) {
    let bit = |name| crate::padmap::input_bit(name).unwrap_or(0);
    (
        bit("left") | bit("lstick_left"),
        bit("right") | bit("lstick_right"),
    )
}

/// What a press of rewind's key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Rewinding started: the machine's state goes in first, so that
    /// the first step goes back from it.
    Started,
    /// The pause after rewinding ended, and holding goes on back from
    /// the state it showed.
    Continued,
    /// The key was held already.
    Held,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Off,
    Holding,
    Paused,
}

/// Rewinding: held, paused after it, or neither.
#[derive(Debug)]
pub struct RewindHold {
    phase: Phase,
    /// The emulated time rewinding started at, which the message counts
    /// back from.
    started_ns: u64,
    /// The emulated time of the state shown.
    shown_ns: u64,
    /// The emulated time the last step went back.
    gap_ns: u64,
    /// The emulated time between rewind's states: what the first step of
    /// a hold waits for at least, as it goes back only to the last state
    /// taken, which may be a moment old, and what a step at the oldest
    /// state waits for before there is one to measure.
    interval_ns: u64,
    /// The next step is the first since rewinding started.
    first: bool,
    /// When the key went down.
    pressed: Instant,
    /// When the next step is due; none for at once.
    next_step: Option<Instant>,
    /// The gamepads' buttons held at the last look.
    pad_buttons: u32,
    /// The last step found no state the way it went.
    limit: Option<Way>,
}

impl RewindHold {
    /// Rewinding through states taken `interval_ns` of emulated time
    /// apart.
    pub fn new(interval_ns: u64) -> Self {
        RewindHold {
            phase: Phase::Off,
            started_ns: 0,
            shown_ns: 0,
            gap_ns: interval_ns,
            interval_ns,
            first: false,
            pressed: Instant::now(),
            next_step: None,
            pad_buttons: 0,
            limit: None,
        }
    }

    /// Rewind's states are taken `interval_ns` apart from now on
    /// (`rewind_interval` changed). The steps of a hold going on keep the
    /// gaps they measure between the states.
    pub fn set_interval(&mut self, interval_ns: u64) {
        self.interval_ns = interval_ns;
    }

    /// Rewind's key went down at `now`, the machine at emulated time
    /// `now_ns`. The first step is due at once.
    pub fn press(&mut self, now_ns: u64, now: Instant) -> Press {
        let press = match self.phase {
            Phase::Holding => return Press::Held,
            Phase::Paused => Press::Continued,
            Phase::Off => {
                self.started_ns = now_ns;
                self.shown_ns = now_ns;
                self.gap_ns = self.interval_ns;
                self.first = true;
                Press::Started
            }
        };
        self.phase = Phase::Holding;
        self.pressed = now;
        self.next_step = None;
        self.limit = None;
        press
    }

    /// Whether a step back is due in this frame, at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.phase == Phase::Holding && self.next_step.is_none_or(|at| now + EARLY >= at)
    }

    /// A step went back, at `now`, to the state of emulated time `at_ns`;
    /// with none, the oldest state is shown already. The next waits for
    /// the emulated time this one went back, at the speed of the hold,
    /// counted from when this one was due, so that steps keep to an even
    /// beat of frames, unless that is a wait or more ago.
    pub fn stepped(&mut self, now: Instant, at_ns: Option<u64>) {
        self.limit = at_ns.is_none().then_some(Way::Back);
        let mut gap_ns = self.gap_ns;
        if let Some(at_ns) = at_ns {
            gap_ns = self.shown_ns.saturating_sub(at_ns);
            self.gap_ns = gap_ns;
            self.shown_ns = at_ns;
            if std::mem::take(&mut self.first) {
                gap_ns = gap_ns.max(self.interval_ns);
            }
        }
        let held = now.saturating_duration_since(self.pressed);
        let delay = step_delay(held, gap_ns);
        let base = self
            .next_step
            .filter(|&at| now.saturating_duration_since(at) < delay)
            .unwrap_or(now);
        self.next_step = Some(base + delay);
    }

    /// Whether a single step (Left, Right) may go in the pause.
    pub fn can_step(&self) -> bool {
        self.phase == Phase::Paused
    }

    /// A single step in the pause went `way`, to the state of emulated
    /// time `at_ns`; with none, there is no state that way.
    pub fn stepped_once(&mut self, way: Way, at_ns: Option<u64>) {
        match at_ns {
            Some(at_ns) => {
                self.shown_ns = at_ns;
                self.limit = None;
            }
            None => self.limit = Some(way),
        }
    }

    /// Rewind's key came up: the machine stays paused on the state
    /// reached. Whether it was held.
    pub fn release(&mut self) -> bool {
        let held = self.phase == Phase::Holding;
        if held {
            self.phase = Phase::Paused;
        }
        held
    }

    /// A key, a click or a button ends the pause: whether it was paused.
    pub fn resume(&mut self) -> bool {
        let paused = self.phase == Phase::Paused;
        if paused {
            self.phase = Phase::Off;
        }
        paused
    }

    /// Another state replaced the machine (a save state's load, a reset,
    /// another game): rewinding and its pause end.
    pub fn cancel(&mut self) {
        self.phase = Phase::Off;
    }

    /// The gamepads hold `buttons` (a bit each of `padmap::INPUTS`, the
    /// left stick's left and right included) now: what one that went down
    /// since the last look while paused does. Left and Right step back
    /// and forward (`pad_step_inputs`), and the other buttons resume the
    /// machine. A button held since before the pause does nothing, nor do
    /// the buttons of `holds`, which begin a hold that opens the settings
    /// window or the on-screen keyboard, nor others while one of those is
    /// held.
    pub fn pad_pressed(&mut self, buttons: u32, holds: u32) -> PadPress {
        let new = buttons & !self.pad_buttons & !holds;
        self.pad_buttons = buttons;
        if self.phase != Phase::Paused || new == 0 || buttons & holds != 0 {
            return PadPress::None;
        }
        let (back, forward) = pad_step_inputs();
        if new & back != 0 {
            PadPress::Step(Way::Back)
        } else if new & forward != 0 {
            PadPress::Step(Way::Forward)
        } else {
            PadPress::Resume
        }
    }

    pub fn holding(&self) -> bool {
        self.phase == Phase::Holding
    }

    pub fn paused(&self) -> bool {
        self.phase == Phase::Paused
    }

    /// The emulated time rewinding started at.
    pub fn started_ns(&self) -> u64 {
        self.started_ns
    }

    /// How far back the state shown is, in seconds.
    pub fn back_secs(&self) -> f64 {
        self.started_ns.saturating_sub(self.shown_ns) as f64 / 1e9
    }

    /// The message shown while rewinding and in the pause after it: how
    /// far back the state shown is, and whether the last step found no
    /// state further. In the pause, two lines under it say what steps
    /// and what resumes, with `key` the rewind hotkey's name, if it has
    /// one.
    pub fn message(&self, key: Option<&str>) -> Option<String> {
        if self.phase == Phase::Off {
            return None;
        }
        let limit = match self.limit {
            Some(Way::Back) => ": no older state",
            Some(Way::Forward) => ": no newer state",
            None => "",
        };
        let mut text = format!("Rewind -{:.1} s{}", self.back_secs(), limit);
        if self.paused() {
            let back = match key {
                Some(key) => format!("{} or Left", key),
                None => "Left".to_string(),
            };
            text.push_str(&format!(
                "\n{}: back, Right: forward\nAny other key or button resumes",
                back
            ));
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_SECOND: u64 = 500_000_000;
    const TWO_SECONDS: u64 = 2_000_000_000;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn close(a: Duration, b: Duration) -> bool {
        a.abs_diff(b) < Duration::from_micros(100)
    }

    // Holding started at once at today's pace (10x), so a moment's hold
    // went back seconds: it starts at the game's own speed instead.
    #[test]
    fn a_held_key_starts_at_the_games_speed() {
        assert!(close(step_delay(ms(0), HALF_SECOND), ms(500)));
        assert!(close(step_delay(ms(0), TWO_SECONDS), ms(2000)));
    }

    // It speeds up steadily, the same for any distance between states.
    #[test]
    fn the_wait_shrinks_as_the_key_is_held() {
        for gap in [HALF_SECOND, TWO_SECONDS] {
            let waits: Vec<Duration> = (0..=6).map(|i| step_delay(ms(i * 500), gap)).collect();
            for pair in waits.windows(2).take(5) {
                assert!(pair[1] < pair[0], "{:?}", waits);
            }
            // A step after 1.25 s waits a third of one at the start.
            let ratio =
                step_delay(ms(1250), gap).as_secs_f64() / step_delay(ms(0), gap).as_secs_f64();
            assert!((ratio - 1.0 / 10f64.sqrt()).abs() < 1e-6, "{}", ratio);
        }
    }

    // After the ramp it goes back at ten times the game's speed: a step
    // every 50 ms (three 60 Hz frames, today's pace) for states half a
    // second apart, and four times slower for states two seconds apart.
    #[test]
    fn after_the_ramp_it_goes_back_at_top_speed() {
        assert!(close(step_delay(RAMP, HALF_SECOND), ms(50)));
        assert!(close(step_delay(ms(10_000), HALF_SECOND), ms(50)));
        assert!(close(step_delay(RAMP, TWO_SECONDS), ms(200)));
        assert!(close(step_delay(ms(10_000), TWO_SECONDS), ms(200)));
    }

    // The wait follows the emulated time each step went back: uneven
    // states pace unevenly, and the oldest state keeps the last wait.
    #[test]
    fn steps_wait_for_the_time_they_went_back() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new(HALF_SECOND);
        assert_eq!(hold.press(10 * HALF_SECOND, t0), Press::Started);
        assert!(hold.due(t0), "the first step goes at once");
        hold.stepped(t0, Some(9 * HALF_SECOND));
        assert!(!hold.due(t0 + ms(490)));
        assert!(hold.due(t0 + ms(500)));
        let t1 = t0 + ms(500);
        hold.stepped(t1, Some(9 * HALF_SECOND - 300_000_000));
        let wait = step_delay(ms(500), 300_000_000);
        assert!(!hold.due(t1 + wait - ms(10)));
        assert!(hold.due(t1 + wait));
        hold.stepped(t1 + wait, None);
        assert!(hold.due(t1 + wait + step_delay(ms(500) + wait, 300_000_000)));
        assert!((hold.back_secs() - 0.8).abs() < 1e-9);
    }

    // The first step goes back only to the last state taken, which may
    // be a moment old: it waits for a whole interval all the same, or the
    // second step, a whole interval back, followed at once.
    #[test]
    fn the_first_step_waits_a_whole_interval() {
        for interval in [HALF_SECOND, TWO_SECONDS] {
            let t0 = Instant::now();
            let mut hold = RewindHold::new(interval);
            hold.press(10 * interval, t0);
            hold.stepped(t0, Some(10 * interval - 20_000_000));
            assert!(!hold.due(t0 + step_delay(ms(0), interval) - ms(10)));
            assert!(hold.due(t0 + step_delay(ms(0), interval)));
        }
    }

    // At top speed with states half a second apart, a step was put off
    // to the fourth frame whenever the third frame's check came a moment
    // earlier in its frame than the last step's: steps keep to every
    // third 60 Hz frame however the checks fall within their frames.
    #[test]
    fn steps_at_top_speed_keep_to_every_third_frame() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.press(1000 * HALF_SECOND, t0);
        let frame = Duration::from_micros(16_667);
        let mut at = 1000 * HALF_SECOND;
        let mut steps = Vec::new();
        for n in 300..420u32 {
            // Checks come up to 3 ms apart in their frames.
            let now = t0 + frame * n + Duration::from_micros((n as u64 * 7919) % 3000);
            if hold.due(now) {
                at -= HALF_SECOND;
                hold.stepped(now, Some(at));
                steps.push(n);
            }
        }
        let gaps: Vec<u32> = steps.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().skip(1).all(|&g| g == 3), "{:?}", gaps);
    }

    // Letting go used to resume the game at once; it pauses instead, and
    // the key held again goes on back from the same start.
    #[test]
    fn letting_go_pauses_and_holding_again_goes_on() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new(HALF_SECOND);
        assert!(!hold.release(), "not held");
        hold.press(4 * HALF_SECOND, t0);
        assert_eq!(hold.press(4 * HALF_SECOND, t0), Press::Held);
        hold.stepped(t0, Some(3 * HALF_SECOND));
        assert!(hold.release());
        assert!(hold.paused() && !hold.holding() && !hold.due(t0 + ms(5000)));
        assert_eq!(
            hold.message(Some("Alt+F11")).as_deref(),
            Some(
                "Rewind -0.5 s\nAlt+F11 or Left: back, Right: forward\n\
                 Any other key or button resumes"
            )
        );
        let t1 = t0 + ms(3000);
        assert_eq!(hold.press(0, t1), Press::Continued);
        assert_eq!(hold.started_ns(), 4 * HALF_SECOND);
        assert!(hold.due(t1), "the first step goes at once");
        hold.stepped(t1, Some(2 * HALF_SECOND));
        assert!(!hold.due(t1 + ms(490)), "the speed starts over");
        assert!(hold.release());
        assert_eq!(hold.back_secs(), 1.0);
        assert!(hold.resume());
        assert!(!hold.paused() && !hold.resume());
    }

    fn bit(name: &str) -> u32 {
        crate::padmap::input_bit(name).unwrap()
    }

    // A gamepad button resumes the pause when pressed in it, not one held
    // since before it, nor buttons while holding the key.
    #[test]
    fn a_new_pad_button_resumes() {
        let (a, b) = (bit("a"), bit("b"));
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.press(HALF_SECOND, Instant::now());
        assert_eq!(hold.pad_pressed(a, 0), PadPress::None, "holding, not paused");
        hold.release();
        assert_eq!(hold.pad_pressed(a, 0), PadPress::None, "held since before the pause");
        assert_eq!(hold.pad_pressed(0, 0), PadPress::None, "a release");
        assert_eq!(hold.pad_pressed(b, 0), PadPress::Resume);
    }

    // The d-pad's and the left stick's Left and Right resumed the game
    // like any button: in the pause they step back and forward instead.
    #[test]
    fn left_and_right_on_a_pad_step() {
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.press(HALF_SECOND, Instant::now());
        hold.release();
        for (name, way) in [
            ("left", Way::Back),
            ("right", Way::Forward),
            ("lstick_left", Way::Back),
            ("lstick_right", Way::Forward),
        ] {
            assert_eq!(hold.pad_pressed(bit(name), 0), PadPress::Step(way), "{}", name);
            assert_eq!(hold.pad_pressed(bit(name), 0), PadPress::None, "{} held", name);
            assert_eq!(hold.pad_pressed(0, 0), PadPress::None);
        }
        assert!(hold.paused());
        assert_eq!(hold.pad_pressed(bit("up"), 0), PadPress::Resume);
    }

    // Single steps in the pause: back and forward move the state shown,
    // and a step that finds no state says so until the next one that
    // does. Holding the key at the oldest state says so too.
    #[test]
    fn single_steps_and_their_limits() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new(HALF_SECOND);
        assert!(!hold.can_step(), "not rewinding");
        hold.press(4 * HALF_SECOND, t0);
        assert!(!hold.can_step(), "held");
        hold.stepped(t0, Some(3 * HALF_SECOND));
        hold.release();
        assert!(hold.can_step());
        hold.stepped_once(Way::Back, Some(2 * HALF_SECOND));
        assert_eq!(hold.back_secs(), 1.0);
        hold.stepped_once(Way::Back, None);
        let first = |hold: &RewindHold| {
            let text = hold.message(None).unwrap();
            text.lines().next().unwrap().to_string()
        };
        assert_eq!(first(&hold), "Rewind -1.0 s: no older state");
        hold.stepped_once(Way::Forward, Some(3 * HALF_SECOND));
        assert_eq!(first(&hold), "Rewind -0.5 s");
        hold.stepped_once(Way::Forward, Some(4 * HALF_SECOND));
        hold.stepped_once(Way::Forward, None);
        assert_eq!(first(&hold), "Rewind -0.0 s: no newer state");
        assert!(hold.message(None).unwrap().contains("\nLeft: back, Right: forward\n"));

        // Held at the oldest state, then held again.
        let t1 = t0 + ms(1000);
        hold.press(0, t1);
        assert_eq!(hold.message(None).as_deref(), Some("Rewind -0.0 s"), "no hints while held");
        hold.stepped(t1, None);
        assert_eq!(hold.message(None).as_deref(), Some("Rewind -0.0 s: no older state"));
        hold.stepped(t1 + ms(500), Some(3 * HALF_SECOND));
        assert_eq!(hold.message(None).as_deref(), Some("Rewind -0.5 s"));
    }

    // Select and Start held for a second open the settings window: their
    // first press resumed the game, which then played them for a second.
    // Select, and any button while it is held, leave the pause alone.
    #[test]
    fn the_buttons_of_a_hold_dont_resume() {
        let select = bit("select");
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.press(HALF_SECOND, Instant::now());
        hold.release();
        let start = bit("start");
        assert_eq!(hold.pad_pressed(select, select), PadPress::None);
        assert_eq!(
            hold.pad_pressed(select | start, select),
            PadPress::None,
            "Start with Select held"
        );
        assert_eq!(hold.pad_pressed(0, select), PadPress::None);
        assert_eq!(hold.pad_pressed(start, select), PadPress::Resume);
    }

    #[test]
    fn a_load_ends_rewinding() {
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.press(HALF_SECOND, Instant::now());
        hold.release();
        hold.cancel();
        assert!(!hold.paused() && !hold.holding() && hold.message(None).is_none());
    }

    // The interval set while playing is what the first step of the next
    // hold waits for.
    #[test]
    fn a_new_interval_paces_the_next_first_step() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new(HALF_SECOND);
        hold.set_interval(TWO_SECONDS);
        hold.press(10 * TWO_SECONDS, t0);
        hold.stepped(t0, Some(10 * TWO_SECONDS - 20_000_000));
        assert!(!hold.due(t0 + step_delay(ms(0), TWO_SECONDS) - ms(10)));
        assert!(hold.due(t0 + step_delay(ms(0), TWO_SECONDS)));
    }
}
