//! A gamepad that finds out what the game plays with: whether that is the
//! game port's joystick or needs keys, and which of the pad's buttons are
//! the keyboard's. The libretro core's first port does so on **Automatic**.
//!
//! The core can't ask for either. RetroArch gives a port that the player
//! never set `RETRO_DEVICE_JOYPAD` (libretro.h,
//! `retro_set_controller_port_device`; its configuration.c), and says that
//! there is a keyboard whether there is one or not: its udev driver always
//! does (`udev_input_get_capabilities`), and lists a handheld's own
//! buttons as keyboards. So this looks at what the game and the player do.

/// In how many of the last 64 frames a game has to have read the game port
/// to be taken for one that plays with the joystick: a look for a joystick
/// as the game starts takes fewer.
const PLAYS: u32 = 4;

/// In how many of them it has to have read it to stay one. A game that
/// looks once a second whether there is a joystick doesn't play with it.
const STAYS: u32 = 2;

#[derive(Debug, Default)]
pub struct AutoPad {
    /// The buttons held at the last frame, and those that went down then
    /// and wait for a key that may come with them.
    held: u32,
    went_down: u32,
    /// The gamepad's own buttons: each went down once without a key.
    own: u32,
    /// A key went down at this frame, and one at the last that no button
    /// came with.
    key: bool,
    key_before: bool,
    /// The frames in which the game read the port, the latest in bit 0.
    reads: u64,
    joystick: bool,
}

impl AutoPad {
    /// A key of the frontend's keyboard went down.
    pub fn key_down(&mut self) {
        self.key = true;
    }

    /// The RetroPad's `buttons` held in this frame. Returns those that may
    /// press keys: not the ones that are a keyboard's keys too, which the
    /// machine has already. A handheld's button can be both, and a frontend
    /// can play the RetroPad with the keyboard and hand the core the key as
    /// well. RetroArch presses one of the two for a key that is bound to
    /// the RetroPad: the key while Game Focus is on, else the button. It
    /// keeps the key's press to itself then, and hands over its release
    /// alone (`input_keyboard_event_now_act` in its input_driver.c). So
    /// nothing tells such a button from a gamepad's as it goes down, and
    /// X, RetroArch's A, is Alt.
    ///
    /// The key comes with its button or a frame before or after it, as a
    /// frontend can read the two at different moments of a frame. So a
    /// button waits a frame until it has come once without a key. From then
    /// on it is the gamepad's own, and a key that goes down at the same
    /// moment, such as another player's, doesn't take its press away.
    ///
    /// It has to see every frame, those included in which the game gets
    /// none of the pad, to judge a press when it happens.
    pub fn press(&mut self, buttons: u32) -> u32 {
        let down = buttons & !self.held & !self.own;
        let key = std::mem::take(&mut self.key);
        let of_key = match (key, self.key_before) {
            (true, _) => down | self.went_down,
            (false, true) => down,
            (false, false) => 0,
        };
        // (One let go while it waited is still pressed, for this frame.)
        let waited = self.went_down & !of_key;
        self.own |= waited;
        self.key_before = key && of_key == 0;
        self.went_down = down & !of_key;
        self.held = buttons;
        (buttons | waited) & self.own
    }

    /// Whether the game plays with the joystick, `read` telling whether it
    /// read the port since the last frame.
    pub fn plays_joystick(&mut self, read: bool) -> bool {
        self.reads = self.reads << 1 | read as u64;
        let least = if self.joystick { STAYS } else { PLAYS };
        self.joystick = self.reads.count_ones() >= least;
        self.joystick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_for_a_joystick_is_not_play() {
        let mut pad = AutoPad::default();
        for read in [true, true, true, false] {
            assert!(!pad.plays_joystick(read));
        }
        // One a second is no play either, however long it goes on.
        let mut pad = AutoPad::default();
        for frame in 0..600 {
            assert!(!pad.plays_joystick(frame % 60 == 59), "frame {frame}");
        }
        // Nor does it keep the joystick after a long look.
        let mut pad = AutoPad::default();
        for _ in 0..PLAYS {
            pad.plays_joystick(true);
        }
        for frame in 0..600 {
            let plays = pad.plays_joystick(frame % 60 == 59);
            assert!(!plays || frame < 64, "frame {frame}");
        }
    }

    #[test]
    fn a_game_that_reads_the_port_plays_until_it_stops() {
        let mut pad = AutoPad::default();
        // A game that draws 10 frames a second reads it at every sixth.
        let started = (0..60).position(|frame| pad.plays_joystick(frame % 6 == 0));
        assert_eq!(started, Some(18));
        for frame in 19..600 {
            assert!(pad.plays_joystick(frame % 6 == 0), "frame {frame}");
        }
        let stopped = (0..100).position(|_| !pad.plays_joystick(false));
        assert!(stopped.is_some_and(|frames| frames > 30), "{stopped:?}");
    }

    /// The buttons that may press keys while `button` is held from frame
    /// `at` on and a key goes down at frame `key`.
    fn pressed(pad: &mut AutoPad, button: u32, at: usize, key: Option<usize>) -> Vec<u32> {
        pad.press(0);
        (0..6)
            .map(|frame| {
                if key == Some(frame) {
                    pad.key_down();
                }
                pad.press(if frame >= at { button } else { 0 })
            })
            .collect()
    }

    #[test]
    fn a_button_that_comes_with_a_key_presses_none() {
        for key in [1, 2, 3] {
            let mut pad = AutoPad::default();
            for press in 0..2 {
                let keys = pressed(&mut pad, 1, 2, Some(key));
                assert_eq!(keys, [0; 6], "key at {key}, press {press}");
            }
        }
    }

    #[test]
    fn a_gamepad_s_button_waits_a_frame_once() {
        let mut pad = AutoPad::default();
        assert_eq!(pressed(&mut pad, 1, 2, None), [0, 0, 0, 1, 1, 1]);
        assert_eq!(pressed(&mut pad, 1, 2, None), [0, 0, 1, 1, 1, 1]);
        // A key typed while it is held is another one.
        assert_eq!(pressed(&mut pad, 1, 2, Some(5)), [0, 0, 1, 1, 1, 1]);
    }

    #[test]
    fn a_first_press_of_one_frame_is_not_lost() {
        let mut pad = AutoPad::default();
        assert_eq!([1, 0, 0].map(|buttons| pad.press(buttons)), [0, 1, 0]);
    }

    /// Two players, one at the keyboard: a key that goes down with the
    /// other's button took the button's press away.
    #[test]
    fn a_gamepad_s_button_stays_its_own_beside_a_keyboard() {
        let mut pad = AutoPad::default();
        // Taken for a key's as long as it hasn't come alone.
        assert_eq!(pressed(&mut pad, 1, 2, Some(2)), [0; 6]);
        assert_eq!(pressed(&mut pad, 1, 2, None), [0, 0, 0, 1, 1, 1]);
        for key in [1, 2, 3] {
            assert_eq!(
                pressed(&mut pad, 1, 2, Some(key)),
                [0, 0, 1, 1, 1, 1],
                "key at {key}"
            );
        }
    }

    /// A handheld whose D-pad sends keys and whose other buttons send none.
    #[test]
    fn a_button_beside_one_with_a_key_keeps_its_own() {
        let mut pad = AutoPad::default();
        pad.key_down();
        assert_eq!(pad.press(1), 0);
        assert_eq!(pad.press(3), 0);
        assert_eq!(pad.press(3), 2, "the key was the first button's");
        // Both at the same frame.
        pad.press(0);
        pad.key_down();
        assert_eq!(pad.press(3), 2);
        assert_eq!(pad.press(3), 2);
    }
}
