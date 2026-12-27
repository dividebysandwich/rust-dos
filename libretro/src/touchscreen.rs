//! Whether the device has a touchscreen, for a game's `[touch]` settings
//! (rust_dos::touch), which do nothing without one. A frontend doesn't
//! tell: libretro's pointer is the mouse on a computer without one.

use std::sync::OnceLock;

/// Whether there is one, found out once. `RUST_DOS_TOUCHSCREEN=true` or
/// `false` goes before what the system says.
pub fn there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        let said = std::env::var("RUST_DOS_TOUCHSCREEN").ok();
        let said = said.and_then(|value| rust_dos::config::parse_bool(&value));
        said.unwrap_or_else(system_has_one)
    })
}

/// Phones, tablets and Android's handhelds have one.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn system_has_one() -> bool {
    true
}

/// Not a pen's tablet or a touchpad.
#[cfg(windows)]
fn system_has_one() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_DIGITIZER};
    // NID_INTEGRATED_TOUCH and NID_EXTERNAL_TOUCH.
    const TOUCH: i32 = 1 | 2;
    // SAFETY: it only reads a number of the system's.
    unsafe { GetSystemMetrics(SM_DIGITIZER) & TOUCH != 0 }
}

/// The kernel says of each input device what it is.
#[cfg(target_os = "linux")]
fn system_has_one() -> bool {
    let Ok(devices) = std::fs::read_dir("/sys/class/input") else {
        return false;
    };
    devices.flatten().any(|device| {
        let read = |name| std::fs::read_to_string(device.path().join(name)).unwrap_or_default();
        let capabilities = [read("capabilities/key"), read("capabilities/abs")];
        is_touchscreen(&read("properties"), &capabilities, usize::BITS)
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios", windows, target_os = "linux")))]
fn system_has_one() -> bool {
    false
}

/// Whether a device is touched where its picture is, by a finger: it has
/// `INPUT_PROP_DIRECT` among its `properties`, and the place of a touch
/// among its axes. A pen's display has those too, with BTN_TOOL_PEN among
/// its keys, and not the places of several fingers. The kernel writes each
/// as words of the program's `size` in bits, in base 16, the lowest last.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_touchscreen(properties: &str, [keys, axes]: &[String; 2], size: u32) -> bool {
    const INPUT_PROP_DIRECT: u32 = 1;
    const ABS_X: u32 = 0;
    const ABS_MT_POSITION_X: u32 = 0x35;
    const BTN_TOOL_PEN: u32 = 0x140;
    let has = |text: &str, bit: u32| {
        let word = text.split_whitespace().rev().nth((bit / size) as usize);
        let word = word.and_then(|word| u64::from_str_radix(word, 16).ok());
        word.is_some_and(|word| word >> (bit % size) & 1 != 0)
    };
    let fingers = has(axes, ABS_MT_POSITION_X);
    has(properties, INPUT_PROP_DIRECT) && (fingers || has(axes, ABS_X) && !has(keys, BTN_TOOL_PEN))
}

/// Who plays a game that is tapped only because its settings say so, on a
/// device with a touchscreen: a computer can have a mouse too, which would
/// do nothing then, and the right stick can be one. The frontend gives a
/// finger as the mouse as well, for a moment after it is lifted too, and a
/// click of the mouse, with any button, as one or two fingers.
#[derive(Default)]
pub struct Hand {
    /// The mouse plays, until a finger comes down.
    mouse: bool,
    /// The frames since a finger or a click was down, those in which the
    /// mouse moved in that time, and those since it last did.
    lifted: u8,
    moves: u8,
    still: u8,
    down: bool,
    /// The gamepad's stick or trigger was used in the last frame, and has
    /// been since no finger was down.
    stick: bool,
    pushed: bool,
    /// Where the frontend's pointer was.
    at: (i32, i32),
}

/// What the frontend has of the mouse and the pointer in a frame.
#[derive(Clone, Copy, Default)]
pub struct HandInput {
    /// The mouse moves, and one of its buttons is down.
    pub moves: bool,
    pub clicks: bool,
    /// The gamepad plays the mouse: its right stick or a trigger is used.
    pub stick: bool,
    /// A finger's tap is still played, which can be after it is lifted.
    pub taps: bool,
    /// A finger or a click is down, and where the pointer is.
    pub down: bool,
    pub at: (i32, i32),
}

impl Hand {
    /// The frames after a finger's that the frontend may still move the
    /// mouse for it, and those of a mouse that moves by itself.
    const AFTER_FINGER: u8 = 30;
    const MOUSE_MOVES: u8 = 3;
    /// How far, of the picture's 65534, the pointer can be from where it
    /// was without the mouse having moved.
    const NEAR: i32 = 65534 / 50;

    pub fn step(&mut self, now: HandInput) {
        let still = match now.moves {
            true => 0,
            false => self.still.saturating_add(1),
        };
        if now.down {
            let far = (now.at.0 - self.at.0)
                .abs()
                .max((now.at.1 - self.at.1).abs())
                > Self::NEAR;
            // Some frontends don't say where the mouse is until it clicks.
            // A finger can move the frontend's mouse as it comes down.
            let jumped = self.at != (0, 0) && far && self.still >= Self::MOUSE_MOVES;
            if !self.down && (!now.clicks || jumped) {
                self.mouse = false;
            }
            (self.lifted, self.moves, self.pushed) = (0, 0, false);
        } else {
            // A thumb that rests on the stick, or a stick that is worn,
            // takes no tap away.
            self.pushed = now.stick && (self.pushed || !self.stick);
            self.mouse |= self.pushed && !now.taps;
            self.lifted = self.lifted.saturating_add(1);
            if now.moves && self.lifted > Self::AFTER_FINGER {
                self.moves = self.moves.saturating_add(1);
                self.mouse |= self.moves >= Self::MOUSE_MOVES;
            }
        }
        (self.still, self.down, self.at) = (still, now.down, now.at);
        self.stick = now.stick;
    }

    pub fn is_mouse(&self) -> bool {
        self.mouse
    }
}

#[cfg(test)]
mod tests {
    use super::{Hand, HandInput, is_touchscreen};

    /// What the kernel has for a handheld's touchscreen, also for a program
    /// of 32 bits, an old one for a single finger, a laptop's touchpad, a
    /// pen's display, a gamepad with sticks, and a keyboard.
    #[test]
    fn a_touchscreen_is_told_from_other_devices() {
        let is = |properties, keys: &str, axes: &str, size| {
            is_touchscreen(properties, &[keys.to_string(), axes.to_string()], size)
        };
        let finger = "400 0 0 0 0 0";
        assert!(is("2\n", finger, "260800000000003\n", 64));
        let halves = "400 0 0 0 0 0 0 0 0 0 0";
        assert!(is("2\n", halves, "2608000 3\n", 32));
        assert!(is("2\n", finger, "1000003\n", 64), "one finger");
        assert!(!is("5\n", finger, "2e0800000000003\n", 64), "a touchpad");
        assert!(!is("2\n", "1c03 0 0 0 0 0", "1000d000003\n", 64), "a pen");
        // One device for the pen and the fingers.
        assert!(is("2\n", "1c03 0 0 0 0 0", "260800000000003\n", 64));
        assert!(!is("0\n", "7fdb000000000000 0 0 0 0", "3003f\n", 64));
        assert!(!is("0\n", "fffffffffffffffe", "0\n", 64));
        assert!(!is("", "", "", 64));
    }

    /// Frames with the same input.
    fn step(hand: &mut Hand, frames: usize, now: HandInput) {
        for _ in 0..frames {
            hand.step(now);
        }
    }

    #[test]
    fn a_mouse_that_moves_plays_until_a_finger_comes_down() {
        let (none, moves) = (
            HandInput::default(),
            HandInput {
                moves: true,
                ..HandInput::default()
            },
        );
        let finger = HandInput {
            down: true,
            at: (9000, 9000),
            ..none
        };
        let mut hand = Hand::default();
        step(&mut hand, 60, none);
        assert!(!hand.is_mouse());
        step(&mut hand, 5, moves);
        assert!(hand.is_mouse());
        // Its click, which the frontend gives as a finger too, and a drag.
        let click = HandInput {
            clicks: true,
            ..finger
        };
        step(&mut hand, 5, click);
        step(
            &mut hand,
            5,
            HandInput {
                moves: true,
                ..click
            },
        );
        step(&mut hand, 5, none);
        assert!(hand.is_mouse());
        step(&mut hand, 1, finger);
        assert!(!hand.is_mouse());
        // The right stick, which no finger moves, as it is pushed, and not
        // one that a thumb rests on through a tap.
        let stick = HandInput {
            stick: true,
            ..none
        };
        step(
            &mut hand,
            5,
            HandInput {
                down: true,
                ..stick
            },
        );
        step(&mut hand, 40, stick);
        assert!(!hand.is_mouse());
        step(&mut hand, 1, none);
        step(
            &mut hand,
            3,
            HandInput {
                taps: true,
                ..stick
            },
        );
        assert!(!hand.is_mouse(), "while a tap is played");
        step(&mut hand, 1, stick);
        assert!(hand.is_mouse());
    }

    /// The frontend moves its mouse for a finger, and clicks with it.
    #[test]
    fn a_finger_that_moves_the_frontend_s_mouse_stays_a_finger() {
        let up = HandInput {
            moves: true,
            at: (500, 500),
            ..HandInput::default()
        };
        let down = HandInput {
            down: true,
            clicks: true,
            ..up
        };
        let mut hand = Hand::default();
        for _ in 0..10 {
            step(&mut hand, 20, down);
            step(&mut hand, 5, up);
            assert!(!hand.is_mouse());
        }
        // After the mouse: it clicks far from where that was.
        step(&mut hand, 40, up);
        assert!(hand.is_mouse());
        step(&mut hand, 10, HandInput { moves: false, ..up });
        step(
            &mut hand,
            1,
            HandInput {
                at: (20000, 500),
                ..down
            },
        );
        assert!(!hand.is_mouse());
    }
}
