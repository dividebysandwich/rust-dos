//! Rewind's hotkey (Alt+F11) held and let go. Holding goes back through
//! the states rewind kept, slowly at first, so that the player can see
//! where the game is, and faster the longer the key is held. Letting go
//! leaves the machine paused on the state reached, until the next key,
//! mouse click or gamepad button, which goes on to the game. Pressing
//! the hotkey again goes on back from there.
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

/// The emulated time a step at the oldest state waits for, as there is
/// no step before it to measure: the time between rewind's states.
pub const FALLBACK_GAP_NS: u64 = 500_000_000;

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
    /// When the key went down.
    pressed: Instant,
    /// When the next step is due; none for at once.
    next_step: Option<Instant>,
    /// The gamepads' buttons held at the last look.
    pad_buttons: u32,
}

impl RewindHold {
    pub fn new() -> Self {
        RewindHold {
            phase: Phase::Off,
            started_ns: 0,
            shown_ns: 0,
            gap_ns: FALLBACK_GAP_NS,
            pressed: Instant::now(),
            next_step: None,
            pad_buttons: 0,
        }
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
                self.gap_ns = FALLBACK_GAP_NS;
                Press::Started
            }
        };
        self.phase = Phase::Holding;
        self.pressed = now;
        self.next_step = None;
        press
    }

    /// Whether a step back is due in this frame, at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.phase == Phase::Holding && self.next_step.is_none_or(|at| now >= at)
    }

    /// A step went back, at `now`, to the state of emulated time `at_ns`;
    /// with none, the oldest state is shown already. The next waits for
    /// the emulated time this one went back, at the speed of the hold.
    pub fn stepped(&mut self, now: Instant, at_ns: Option<u64>) {
        if let Some(at_ns) = at_ns {
            self.gap_ns = self.shown_ns.saturating_sub(at_ns);
            self.shown_ns = at_ns;
        }
        let held = now.saturating_duration_since(self.pressed);
        self.next_step = Some(now + step_delay(held, self.gap_ns));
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

    /// The gamepads hold `buttons` (a bit each) now: whether one went down
    /// since the last look while paused, which resumes the machine. A
    /// button held since before the pause doesn't.
    pub fn pad_pressed(&mut self, buttons: u32) -> bool {
        let new = buttons & !self.pad_buttons;
        self.pad_buttons = buttons;
        self.phase == Phase::Paused && new != 0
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

    /// The message shown while paused.
    pub fn pause_message(&self) -> Option<String> {
        self.paused().then(|| {
            format!(
                "Rewind -{:.1} s: press any button to resume",
                self.back_secs()
            )
        })
    }
}

impl Default for RewindHold {
    fn default() -> Self {
        Self::new()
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
        let mut hold = RewindHold::new();
        assert_eq!(hold.press(10 * HALF_SECOND, t0), Press::Started);
        assert!(hold.due(t0), "the first step goes at once");
        hold.stepped(t0, Some(9 * HALF_SECOND));
        assert!(!hold.due(t0 + ms(499)));
        assert!(hold.due(t0 + ms(500)));
        let t1 = t0 + ms(500);
        hold.stepped(t1, Some(9 * HALF_SECOND - 300_000_000));
        let wait = step_delay(ms(500), 300_000_000);
        assert!(!hold.due(t1 + wait - ms(1)));
        assert!(hold.due(t1 + wait));
        hold.stepped(t1 + wait, None);
        assert!(hold.due(t1 + wait + step_delay(ms(500) + wait, 300_000_000)));
        assert!((hold.back_secs() - 0.8).abs() < 1e-9);
    }

    // Letting go used to resume the game at once; it pauses instead, and
    // the key held again goes on back from the same start.
    #[test]
    fn letting_go_pauses_and_holding_again_goes_on() {
        let t0 = Instant::now();
        let mut hold = RewindHold::new();
        assert!(!hold.release(), "not held");
        hold.press(4 * HALF_SECOND, t0);
        assert_eq!(hold.press(4 * HALF_SECOND, t0), Press::Held);
        hold.stepped(t0, Some(3 * HALF_SECOND));
        assert!(hold.release());
        assert!(hold.paused() && !hold.holding() && !hold.due(t0 + ms(5000)));
        assert_eq!(
            hold.pause_message().as_deref(),
            Some("Rewind -0.5 s: press any button to resume")
        );
        let t1 = t0 + ms(3000);
        assert_eq!(hold.press(0, t1), Press::Continued);
        assert_eq!(hold.started_ns(), 4 * HALF_SECOND);
        assert!(hold.due(t1), "the first step goes at once");
        hold.stepped(t1, Some(2 * HALF_SECOND));
        assert!(!hold.due(t1 + ms(499)), "the speed starts over");
        assert!(hold.release());
        assert_eq!(hold.back_secs(), 1.0);
        assert!(hold.resume());
        assert!(!hold.paused() && !hold.resume());
    }

    // A gamepad button resumes the pause when pressed in it, not one held
    // since before it, nor buttons while holding the key.
    #[test]
    fn a_new_pad_button_resumes() {
        let mut hold = RewindHold::new();
        hold.press(HALF_SECOND, Instant::now());
        assert!(!hold.pad_pressed(0b01), "holding, not paused");
        hold.release();
        assert!(!hold.pad_pressed(0b01), "held since before the pause");
        assert!(!hold.pad_pressed(0b00), "a release");
        assert!(hold.pad_pressed(0b10));
    }

    #[test]
    fn a_load_ends_rewinding() {
        let mut hold = RewindHold::new();
        hold.press(HALF_SECOND, Instant::now());
        hold.release();
        hold.cancel();
        assert!(!hold.paused() && !hold.holding() && hold.pause_message().is_none());
    }
}
