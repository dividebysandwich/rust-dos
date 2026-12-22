//! The settings window with a gamepad, for a handheld or a PC on a TV
//! with no keyboard. Select and Start held together for a second open the
//! window and close it again (`pad_menu_hold`). While it is open the pad
//! moves through it as the keys do: the D-pad or the left stick moves the
//! selection, L and R go to the page before and after, and L2 and R2 are
//! Page Up and Page Down. The face buttons go by where they are, not by
//! their labels, which differ between pads: the right one is Enter, the
//! bottom one Esc, the left one F1's help, and the top one F2's save, as
//! the top one is in the libretro core's window.
//!
//! The hold has to win over a game's `[gamepad]` mapping, which can bind
//! every input. Select and Start reach the game while they are held, as a
//! press of either alone does; once the window opens or closes, the pad
//! is the window's until every input is let go, so the game never sees
//! the rest of the hold, and the window never sees the buttons that
//! opened it. The same goes for a window closed with an input held,
//! such as the bottom button's Esc: the game doesn't see that button
//! pressed as the window goes.

use super::UiKey;
use crate::padmap::input_bit;
use std::time::{Duration, Instant};

/// How long Select and Start are held together.
pub const HOLD: Duration = Duration::from_millis(1000);
/// How long a direction is held before it repeats, and how often then.
pub(super) const REPEAT_DELAY: Duration = Duration::from_millis(400);
pub(super) const REPEAT_EVERY: Duration = Duration::from_millis(100);

/// What the pad did to the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEvent {
    /// Open the window, or close it.
    Toggle,
    /// A key for the open window.
    Key(UiKey),
}

/// The inputs that press each key, by `padmap::INPUTS` name.
const KEYS: [(&[&str], UiKey); 13] = [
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
    // The left face button shows the help, and the top one saves, as
    // the RetroPad's X (the top one, as in `padmap::INPUTS`) does in the
    // libretro core's window.
    (&["y"], UiKey::Help),
    (&["x"], UiKey::Save),
    // Start alone is Space on the Mixer and Stats pages: it runs the
    // program behind them. (Select and Start held close the window.)
    (&["start"], UiKey::RunGame),
];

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
    /// The window open at the last `keeps_pad`.
    open: bool,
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
        } else if open && inputs & bits(&["select"]) != 0 {
            // Select is half of the holds that open the settings window
            // and the on-screen keyboard (osk.rs): the other buttons do
            // nothing in the window while it is down.
            self.repeat = None;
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
    /// window is open, and after a hold opened or closed it, or it closed
    /// with an input held (the pad's Esc or Enter, or a key), until
    /// every input is let go. Called each frame after `update`, with the
    /// window as the pad's keys left it.
    pub fn keeps_pad(&mut self, open: bool) -> bool {
        if self.open && !open && self.held != 0 {
            self.claimed = true;
        }
        self.open = open;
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

    /// Start alone is the window's Space on the Mixer and Stats pages,
    /// which runs the program behind them: no other button was.
    #[test]
    fn start_alone_runs_the_game_in_the_window() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        let events = nav.update(bit("start"), true, true, t);
        assert_eq!(events, vec![PadEvent::Key(UiKey::RunGame)]);
        assert!(nav.update(combo(), true, true, t).is_empty(), "Select held");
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
        assert_eq!(press(&mut nav, "y"), vec![PadEvent::Key(UiKey::Help)]);
        assert_eq!(press(&mut nav, "x"), vec![PadEvent::Key(UiKey::Save)]);
        assert!(
            nav.update(bit("a"), false, true, t).is_empty(),
            "closed: the machine's"
        );
    }

    #[test]
    fn buttons_with_select_held_are_no_keys() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        let select = bit("select");
        assert!(nav.update(select, true, true, t).is_empty());
        assert!(nav.update(select | bit("r"), true, true, t).is_empty());
        nav.update(0, true, true, t);
        assert_eq!(nav.update(bit("r"), true, true, t), vec![PadEvent::Key(UiKey::Tab)]);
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

    #[test]
    fn the_button_that_closes_the_window_stays_from_the_game() {
        let t = Instant::now();
        let mut nav = PadNav::default();
        assert!(nav.keeps_pad(true));
        assert_eq!(
            nav.update(bit("b"), true, true, t),
            vec![PadEvent::Key(UiKey::Esc)]
        );
        // Esc closed the window.
        assert!(nav.keeps_pad(false), "B stays the window's until let go");
        assert!(nav.update(bit("b"), false, true, t).is_empty());
        assert!(nav.keeps_pad(false));
        nav.update(0, false, true, t);
        assert!(!nav.keeps_pad(false));
        assert!(nav.update(bit("b"), false, true, t).is_empty());
        assert!(!nav.keeps_pad(false), "a new press is the game's");
    }
}
