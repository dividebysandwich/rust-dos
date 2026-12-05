//! The settings window with a gamepad, for a handheld or a PC on a TV
//! with no keyboard. Select and Start held together for a second open the
//! window and close it again (`pad_menu_hold`). While it is open the pad
//! moves through it as the keys do: the D-pad or the left stick moves the
//! selection, A is Enter, B is Esc, L and R go to the page before and
//! after, L2 and R2 are Page Up and Page Down, and X is F1's help.
//!
//! The hold has to win over a game's `[gamepad]` mapping, which can bind
//! every input. Select and Start reach the game while they are held, as a
//! press of either alone does; once the window opens or closes, the pad
//! is the window's until every input is let go, so the game never sees
//! the rest of the hold, and the window never sees the buttons that
//! opened it.

use super::UiKey;
use crate::padmap::input_bit;
use std::time::{Duration, Instant};

/// How long Select and Start are held together.
pub const HOLD: Duration = Duration::from_millis(1000);
/// How long a direction is held before it repeats, and how often then.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(100);

/// What the pad did to the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEvent {
    /// Open the window, or close it.
    Toggle,
    /// A key for the open window.
    Key(UiKey),
}

/// The inputs that press each key, by `padmap::INPUTS` name.
const KEYS: [(&[&str], UiKey); 10] = [
    (&["up", "lstick_up"], UiKey::Up),
    (&["down", "lstick_down"], UiKey::Down),
    (&["left", "lstick_left"], UiKey::Left),
    (&["right", "lstick_right"], UiKey::Right),
    (&["a"], UiKey::Enter),
    (&["b"], UiKey::Esc),
    (&["l"], UiKey::BackTab),
    (&["r"], UiKey::Tab),
    (&["l2"], UiKey::PageUp),
    (&["r2"], UiKey::PageDown),
];
/// X: the help on what is selected.
const HELP: &str = "x";

fn bits(names: &[&str]) -> u32 {
    names
        .iter()
        .filter_map(|n| input_bit(n))
        .fold(0, |a, b| a | b)
}

/// Directions repeat while held; the other keys press once.
fn repeats(key: UiKey) -> bool {
    matches!(key, UiKey::Up | UiKey::Down | UiKey::Left | UiKey::Right)
}

#[derive(Clone, Debug, Default)]
pub struct PadNav {
    /// The inputs held at the last update.
    held: u32,
    /// When Select and Start were both first held, and whether that hold
    /// has toggled the window.
    combo_since: Option<Instant>,
    fired: bool,
    /// The pad is the window's until every input is let go.
    claimed: bool,
    /// The key that repeats, and when it next does.
    repeat: Option<(UiKey, Instant)>,
}

impl PadNav {
    /// The pad's inputs now (`PadSnapshot::inputs`), with the window open
    /// or not and the hold turned on or not: what that does to the window.
    pub fn update(&mut self, inputs: u32, open: bool, hold: bool, now: Instant) -> Vec<PadEvent> {
        let mut events = Vec::new();
        let combo = bits(&["select", "start"]);
        if hold && inputs & combo == combo {
            let since = *self.combo_since.get_or_insert(now);
            if !self.fired && now.duration_since(since) >= HOLD {
                self.fired = true;
                self.claimed = true;
                self.repeat = None;
                events.push(PadEvent::Toggle);
            }
        } else {
            self.combo_since = None;
            self.fired = false;
        }
        if self.claimed {
            self.claimed = inputs != 0;
        } else if open {
            let pressed = inputs & !self.held;
            for (names, key) in KEYS {
                let mask = bits(names);
                if pressed & mask != 0 {
                    events.push(PadEvent::Key(key));
                    if repeats(key) {
                        self.repeat = Some((key, now + REPEAT_DELAY));
                    }
                }
            }
            if pressed & bits(&[HELP]) != 0 {
                events.push(PadEvent::Key(UiKey::Help));
            }
            if let Some((key, at)) = self.repeat {
                let mask = KEYS
                    .iter()
                    .find(|(_, k)| *k == key)
                    .map_or(0, |(names, _)| bits(names));
                if inputs & mask == 0 {
                    self.repeat = None;
                } else if now >= at && pressed & mask == 0 {
                    events.push(PadEvent::Key(key));
                    self.repeat = Some((key, now + REPEAT_EVERY));
                }
            }
        } else {
            self.repeat = None;
        }
        self.held = inputs;
        events
    }

    /// Whether the pad's inputs are kept from the machine: while the
    /// window is open, and after a hold opened or closed it, until every
    /// input is let go.
    pub fn keeps_pad(&self, open: bool) -> bool {
        open || self.claimed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(name: &str) -> u32 {
        input_bit(name).unwrap()
    }

    fn combo() -> u32 {
        bit("select") | bit("start")
    }

    #[test]
    fn select_and_start_held_toggle_once() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        assert!(nav.update(combo(), false, true, t).is_empty());
        assert!(
            nav.update(combo(), false, true, t + HOLD - Duration::from_millis(1))
                .is_empty()
        );
        assert_eq!(
            nav.update(combo(), false, true, t + HOLD),
            vec![PadEvent::Toggle]
        );
        assert!(nav.update(combo(), true, true, t + HOLD * 3).is_empty());
        assert!(
            nav.keeps_pad(false),
            "the pad stays the window's until let go"
        );
        assert!(nav.update(0, true, true, t + HOLD * 4).is_empty());
        assert!(!nav.keeps_pad(false));
    }

    #[test]
    fn the_hold_is_off_with_the_setting() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        nav.update(combo(), false, false, t);
        assert!(nav.update(combo(), false, false, t + HOLD * 2).is_empty());
    }

    #[test]
    fn a_broken_hold_starts_again() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        nav.update(combo(), false, true, t);
        nav.update(bit("start"), false, true, t + HOLD / 2);
        nav.update(
            combo(),
            false,
            true,
            t + HOLD / 2 + Duration::from_millis(10),
        );
        assert!(
            nav.update(combo(), false, true, t + HOLD + Duration::from_millis(100))
                .is_empty()
        );
        let at = t + HOLD + HOLD / 2 + Duration::from_millis(10);
        assert_eq!(nav.update(combo(), false, true, at), vec![PadEvent::Toggle]);
    }

    #[test]
    fn buttons_are_keys_while_the_window_is_open() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        let press = |nav: &mut PadNav, name: &str| {
            let keys = nav.update(bit(name), true, true, t);
            nav.update(0, true, true, t);
            keys
        };
        assert_eq!(press(&mut nav, "a"), vec![PadEvent::Key(UiKey::Enter)]);
        assert_eq!(press(&mut nav, "b"), vec![PadEvent::Key(UiKey::Esc)]);
        assert_eq!(press(&mut nav, "l"), vec![PadEvent::Key(UiKey::BackTab)]);
        assert_eq!(press(&mut nav, "r"), vec![PadEvent::Key(UiKey::Tab)]);
        assert_eq!(
            press(&mut nav, "lstick_down"),
            vec![PadEvent::Key(UiKey::Down)]
        );
        assert_eq!(press(&mut nav, "x"), vec![PadEvent::Key(UiKey::Help)]);
        assert!(
            nav.update(bit("a"), false, true, t).is_empty(),
            "closed: the machine's"
        );
    }

    #[test]
    fn a_held_direction_repeats() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        let down = bit("down");
        assert_eq!(
            nav.update(down, true, true, t),
            vec![PadEvent::Key(UiKey::Down)]
        );
        assert!(
            nav.update(down, true, true, t + REPEAT_DELAY / 2)
                .is_empty()
        );
        assert_eq!(
            nav.update(down, true, true, t + REPEAT_DELAY),
            vec![PadEvent::Key(UiKey::Down)]
        );
        assert!(
            nav.update(down, true, true, t + REPEAT_DELAY + REPEAT_EVERY / 2)
                .is_empty()
        );
        let next = t + REPEAT_DELAY + REPEAT_EVERY;
        assert_eq!(
            nav.update(down, true, true, next),
            vec![PadEvent::Key(UiKey::Down)]
        );
        assert!(nav.update(0, true, true, next + REPEAT_EVERY).is_empty());
    }

    #[test]
    fn the_buttons_that_opened_the_window_press_nothing_in_it() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        nav.update(combo(), false, true, t);
        assert_eq!(
            nav.update(combo() | bit("a"), false, true, t + HOLD),
            vec![PadEvent::Toggle]
        );
        assert!(nav.update(bit("a"), true, true, t + HOLD * 2).is_empty());
        nav.update(0, true, true, t + HOLD * 3);
        let keys = nav.update(bit("a"), true, true, t + HOLD * 4);
        assert_eq!(keys, vec![PadEvent::Key(UiKey::Enter)]);
    }
}
