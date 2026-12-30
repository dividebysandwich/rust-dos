//! The game port at 201h and what is plugged into it (`[joystick]`): the
//! host's game controllers, or the mouse as joystick A where asked for.
//!
//! A write to 201h fires four one-shots, one per axis, each of which stays
//! high for a time that grows with its stick's position; games write the
//! port, then count reads until each bit goes low. An axis trips after a
//! number of reads: a PC at 4.77 MHz reads the port every 2.5 µs or so, so
//! about 10 reads at one end and 450 at the other, and games that don't
//! calibrate (Carrier Command steers its cursor with the joystick) see the
//! stick where it is whatever the emulated CPU's speed. It also trips once
//! that many 2.5 µs have passed in emulated time, as on the real thing, for
//! games that wait and read the port once. No two axes of a controller take
//! the same number of reads (`apart`), for programs that tell the axes
//! apart by which bit drops. The buttons are the high four bits, low while
//! pressed.

use std::cell::Cell;

use crate::mouse::{BUTTON_LEFT, BUTTON_RIGHT};

/// What the game port has plugged in (`joysticktype`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoystickType {
    /// The controllers there are: one is both joysticks and all four
    /// buttons, two are a joystick each, and without any nothing is
    /// plugged in.
    Auto,
    /// One controller: its left stick is joystick A, its right stick
    /// joystick B, and its A, B, X and Y buttons buttons 1 to 4.
    FourAxis,
    /// Two controllers, each a joystick with two buttons.
    TwoAxis,
    /// The mouse is joystick A, its buttons A's buttons.
    Mouse,
    /// No game port.
    None,
}

impl JoystickType {
    pub const ALL: [JoystickType; 5] =
        [JoystickType::Auto, JoystickType::FourAxis, JoystickType::TwoAxis, JoystickType::Mouse, JoystickType::None];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name().eq_ignore_ascii_case(s.trim()))
    }

    pub fn name(self) -> &'static str {
        match self {
            JoystickType::Auto => "auto",
            JoystickType::FourAxis => "4axis",
            JoystickType::TwoAxis => "2axis",
            JoystickType::Mouse => "mouse",
            JoystickType::None => "none",
        }
    }

    /// As the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            JoystickType::Auto => "auto (controllers)",
            JoystickType::FourAxis => "one controller, 4 axes",
            JoystickType::TwoAxis => "two controllers",
            JoystickType::Mouse => "the mouse",
            JoystickType::None => "none (no game port)",
        }
    }
}

/// What the first gamepad is for a game without a gamepad mapping (`pad`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadMode {
    /// The keyboard while the host has none, as a handheld, else the
    /// joystick. The libretro core, which can't know that, goes by what
    /// the game reads (its `AutoPad`).
    Auto,
    /// The game port's joystick.
    Joystick,
    /// The PC's keys (`padmap::KEYBOARD_LAYOUT`).
    Keys,
}

impl PadMode {
    pub const ALL: [PadMode; 3] = [PadMode::Auto, PadMode::Joystick, PadMode::Keys];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name().eq_ignore_ascii_case(s.trim()))
    }

    pub fn name(self) -> &'static str {
        match self {
            PadMode::Auto => "auto",
            PadMode::Joystick => "joystick",
            PadMode::Keys => "keys",
        }
    }

    /// As the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            PadMode::Auto => "auto (keys or the joystick)",
            PadMode::Joystick => "the joystick",
            PadMode::Keys => "keys",
        }
    }

    /// Whether the pad presses keys, `keyboard` telling whether the host
    /// has a keyboard.
    pub fn keys(self, keyboard: bool) -> bool {
        match self {
            PadMode::Auto => !keyboard,
            PadMode::Joystick => false,
            PadMode::Keys => true,
        }
    }
}

/// The most of a stick's travel the deadzone takes, in percent.
pub const MAX_DEADZONE: u8 = 90;

/// The `[joystick]` section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoystickSettings {
    pub kind: JoystickType,
    /// How far from the middle, in percent of its travel, a stick has to
    /// move before it counts (`deadzone`).
    pub deadzone: u8,
    /// What the first pad is without a game's mapping (`pad`).
    pub pad: PadMode,
    /// The right stick moves the mouse while the pad presses keys
    /// (`padmouse`).
    pub pad_mouse: bool,
}

impl Default for JoystickSettings {
    fn default() -> Self {
        Self { kind: JoystickType::Auto, deadzone: 10, pad: PadMode::Auto, pad_mouse: false }
    }
}

/// A deadzone as written: a number of percent, with or without the %.
pub fn parse_deadzone(value: &str) -> Result<u8, String> {
    let number = value.trim().trim_end_matches('%').trim_end();
    match number.parse::<u8>() {
        Ok(percent) if percent <= MAX_DEADZONE => Ok(percent),
        _ => Err(format!("invalid deadzone '{}' (0 to {})", value.trim(), MAX_DEADZONE)),
    }
}

/// A controller's buttons in `PadState::buttons`, as a standard gamepad
/// lays them out.
pub const PAD_A: u16 = 0x01;
pub const PAD_B: u16 = 0x02;
pub const PAD_X: u16 = 0x04;
pub const PAD_Y: u16 = 0x08;
pub const PAD_UP: u16 = 0x10;
pub const PAD_DOWN: u16 = 0x20;
pub const PAD_LEFT: u16 = 0x40;
pub const PAD_RIGHT: u16 = 0x80;

/// A host game controller as the frontend last saw it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    /// Left stick x and y, right stick x and y, from -1 (left, up) to 1.
    pub axes: [f32; 4],
    /// `PAD_*` bits of the buttons held.
    pub buttons: u16,
}

impl PadState {
    /// A stick's position (0 left, 1 right) past the deadzone, `deadzone`
    /// being a fraction of its travel: the rest of the travel is spread
    /// over the whole range again. The left stick at rest follows the
    /// D-pad.
    fn stick(&self, which: usize, deadzone: f32) -> (f32, f32) {
        let (x, y) = apply_deadzone(self.axes[which * 2], self.axes[which * 2 + 1], deadzone);
        if which == 0 && x == 0.0 && y == 0.0 {
            let dir = |minus: u16, plus: u16| {
                (self.buttons & plus != 0) as i32 as f32 - (self.buttons & minus != 0) as i32 as f32
            };
            return (dir(PAD_LEFT, PAD_RIGHT), dir(PAD_UP, PAD_DOWN));
        }
        (x, y)
    }
}

/// (`x`, `y`) with a round deadzone of `deadzone` (a fraction of the
/// travel) in the middle. Each axis still reaches its ends, so a stick in
/// a corner reads as a joystick's square corner.
fn apply_deadzone(x: f32, y: f32, deadzone: f32) -> (f32, f32) {
    let r = (x * x + y * y).sqrt();
    if r <= deadzone || r == 0.0 {
        return (0.0, 0.0);
    }
    let scale = (r - deadzone) / (1.0 - deadzone) / r;
    ((x * scale).clamp(-1.0, 1.0), (y * scale).clamp(-1.0, 1.0))
}

/// Reads until an axis trips, at one end of its travel and past it.
pub const TRIP_MIN: u32 = 10;
pub const TRIP_RANGE: u32 = 440;

/// Emulated time per read until a trip, the read period of a 4.77 MHz PC.
const TRIP_READ_NS: u64 = 2500;

/// How many reads later each axis trips than the one before it (A x, A y,
/// B x, B y) when all are at the same place. On a card, axes at the same
/// place needn't trip together: its four one-shots "reset independently"
/// (IBM Game Control Adapter, 6361493, "Interface"), and the NE558 that
/// holds them has a timing error of 2% typically (Fairchild NE558 rev.
/// 1.0.1, "Timing Error", for 1 µF), 11 µs for a centred stick. Grand
/// Theft Auto's launcher counts on it: it takes no count from bits that
/// drop at the same read, and would see a pad at rest, whose axes are all
/// exactly centred, as no stick at all. That the gap is always there, its
/// size (the smallest that works), the same over the whole travel, and
/// the order of the axes are this emulator's choices, so that runs repeat.
const AXIS_APART: u32 = 1;

/// The reads until an axis at `pos` (-1 to 1) trips.
fn trip(pos: f32) -> u32 {
    TRIP_MIN + ((pos.clamp(-1.0, 1.0) + 1.0) / 2.0 * TRIP_RANGE as f32).round() as u32
}

/// A controller's `trips` (A x, A y, B x, B y), no two alike: each
/// `AXIS_APART` later than the one before it, and later still while an
/// axis before it has that read. The second step departs from the card,
/// where no axis changes another's time. Without it, an axis a read or two
/// away from another one would trip with it: a stick pushed up that leans
/// 1% to the right has its x where joystick B rests, and the program would
/// miss it for as long as it is held there.
fn apart(mut trips: [Option<u32>; 4]) -> [Option<u32>; 4] {
    for axis in 1..trips.len() {
        let (before, rest) = trips.split_at_mut(axis);
        if let Some(trip) = &mut rest[0] {
            *trip += axis as u32 * AXIS_APART;
            while before.contains(&Some(*trip)) {
                *trip += 1;
            }
        }
    }
    trips
}

/// The mouse as joystick A (`Bus::mouse_stick`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseStick {
    /// Where it is on the screen the program shows.
    pub at: (i32, i32),
    /// The first and the last place it can be at, across and down: the
    /// ends of the stick's travel.
    pub travel: [(i32, i32); 2],
    /// The buttons held, `BUTTON_*` bits.
    pub buttons: u8,
}

/// What the game port answers from, `JoystickType::Auto` resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Mouse,
    FourAxis,
    TwoAxis,
    None,
}

/// The game port and what is plugged into it.
#[derive(Clone, Debug, Default)]
pub struct GamePort {
    settings: JoystickSettings,
    /// The first two of the host's controllers.
    pads: [Option<PadState>; 2],
    /// There was a controller since the built-in Windows started
    /// (`windows_starts`). A save state doesn't hold it: like `pads`, it is
    /// about the host's controllers.
    had_pad: bool,
    /// Emulated time when the one-shots last fired. `None` means they have
    /// not been charged, so connected axes are already discharged.
    armed_at_ns: Option<u64>,
    /// Reads since the one-shots last fired.
    read_count: u32,
    /// The machine looked at a joystick since `take_read`, by the port,
    /// the BIOS or Windows. No save state holds it: it is for the front
    /// end, which asks every frame.
    looked: Cell<bool>,
}

impl GamePort {
    pub fn settings(&self) -> JoystickSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: JoystickSettings) {
        self.settings = settings;
    }

    /// The host's controller in `slot` (0 or 1) as it is now, or None
    /// where there is none.
    pub fn set_pad(&mut self, slot: usize, pad: Option<PadState>) {
        if let Some(entry) = self.pads.get_mut(slot) {
            *entry = pad;
            self.had_pad |= pad.is_some();
        }
    }

    /// Whether the machine looked at a joystick that a controller can be
    /// since the last call.
    pub fn take_read(&self) -> bool {
        self.looked.take() && self.settings.kind != JoystickType::Mouse
    }

    /// Whether a button of a controller is held, or a stick pushed at least
    /// halfway. A worn stick doesn't rest in its middle.
    pub fn held(&self) -> bool {
        let held = |pad: &PadState| pad.buttons != 0 || pad.axes.iter().any(|a| a.abs() >= 0.5);
        self.pads.iter().flatten().any(held)
    }

    /// The built-in Windows starts: with `Auto`, the controllers there
    /// are now are the joysticks it has set up.
    pub fn windows_starts(&mut self) {
        self.had_pad = self.pads.iter().any(Option::is_some);
    }

    /// Whether Windows has a joystick set up, plugged in or not. With
    /// `Auto` that is once there was a controller, which may be
    /// unplugged since.
    pub fn set_up(&self) -> bool {
        match self.settings.kind {
            JoystickType::Auto => self.had_pad,
            JoystickType::None => false,
            JoystickType::FourAxis | JoystickType::TwoAxis | JoystickType::Mouse => true,
        }
    }

    /// Whether there is a game port at all.
    pub fn present(&self) -> bool {
        self.settings.kind != JoystickType::None
    }

    fn layout(&self) -> Layout {
        match self.settings.kind {
            // (Without a controller nothing is plugged in: programs that
            // find a joystick, as Quake does, wait for it to be centred.)
            JoystickType::Auto => match self.pads.iter().flatten().count() {
                0 => Layout::None,
                1 => Layout::FourAxis,
                _ => Layout::TwoAxis,
            },
            JoystickType::FourAxis => Layout::FourAxis,
            JoystickType::TwoAxis => Layout::TwoAxis,
            JoystickType::Mouse => Layout::Mouse,
            JoystickType::None => Layout::None,
        }
    }

    /// The reads until each axis trips (A x, A y, B x, B y), None for a
    /// stick that isn't there, and the buttons held: bit n for button n+1
    /// (A's two, then B's).
    fn state(&self, mouse: &MouseStick) -> ([Option<u32>; 4], u8) {
        self.looked.set(true);
        let deadzone = self.settings.deadzone.min(MAX_DEADZONE) as f32 / 100.0;
        // In Auto, the controllers there are, in order.
        let mut pads = self.pads.iter().flatten().copied();
        let (first, second) = match self.settings.kind {
            JoystickType::Auto => (pads.next(), pads.next()),
            _ => (self.pads[0], self.pads[1]),
        };
        let pad_buttons = |pad: Option<PadState>, a: u8, b: u8| {
            let buttons = pad.map_or(0, |p| p.buttons);
            (if buttons & PAD_A != 0 { a } else { 0 }) | (if buttons & PAD_B != 0 { b } else { 0 })
        };
        let stick = |pad: Option<PadState>, which: usize| {
            let (x, y) = pad.map_or((0.0, 0.0), |p| p.stick(which, deadzone));
            (Some(trip(x)), Some(trip(y)))
        };
        match self.layout() {
            // The whole screen is the stick's travel: 640x200 of the
            // mouse driver's units in Carrier Command.
            Layout::Mouse => {
                let axis = |at: i32, (first, last): (i32, i32)| {
                    let travel = (last - first).max(1);
                    let along = (at - first).clamp(0, travel);
                    Some(TRIP_MIN + TRIP_RANGE * along as u32 / travel as u32)
                };
                let [across, down] = mouse.travel;
                let trips = [axis(mouse.at.0, across), axis(mouse.at.1, down), None, None];
                let mut buttons = 0;
                if mouse.buttons & BUTTON_LEFT != 0 {
                    buttons |= 1;
                }
                if mouse.buttons & BUTTON_RIGHT != 0 {
                    buttons |= 2;
                }
                (trips, buttons)
            }
            Layout::FourAxis => {
                let (ax, ay) = stick(first, 0);
                let (bx, by) = stick(first, 1);
                let held = first.map_or(0, |p| p.buttons);
                let buttons = [PAD_A, PAD_B, PAD_X, PAD_Y]
                    .iter()
                    .enumerate()
                    .fold(0, |bits, (i, &b)| if held & b != 0 { bits | 1 << i } else { bits });
                ([ax, ay, bx, by], buttons)
            }
            Layout::TwoAxis => {
                let (ax, ay) = stick(first, 0);
                let (bx, by) = stick(second, 0);
                ([ax, ay, bx, by], pad_buttons(first, 1, 2) | pad_buttons(second, 4, 8))
            }
            Layout::None => ([None; 4], 0),
        }
    }

    /// The joysticks plugged in, as Windows' joystick driver has them:
    /// the axes and buttons of each, which take the port's axes and
    /// buttons in that order. Two of two axes take them in halves,
    /// joystick A's first.
    pub fn joysticks(&self) -> &'static [(u32, u32)] {
        match self.layout() {
            Layout::Mouse => &[(2, 2)],
            Layout::FourAxis => &[(4, 4)],
            Layout::TwoAxis => &[(2, 2), (2, 2)],
            Layout::None => &[],
        }
    }

    /// A write to 201h: the one-shots fire.
    pub fn arm(&mut self, now_ns: u64) {
        self.armed_at_ns = Some(now_ns);
        self.read_count = 0;
    }

    /// A read of 201h: an axis bit is high until its one-shot trips, and
    /// one that isn't there has tripped; a button bit is low while pressed.
    pub fn read(&mut self, mouse: &MouseStick, now_ns: u64) -> u8 {
        // (With nothing plugged in the one-shots never trip.)
        if !self.present() || self.layout() == Layout::None {
            return 0xFF;
        }
        let elapsed_ns = self.armed_at_ns.map_or(u64::MAX, |armed_at_ns| now_ns.saturating_sub(armed_at_ns));
        let count = self.read_count;
        self.read_count = count.saturating_add(1);
        let (mut trips, buttons) = self.state(mouse);
        // (The mouse is where the program put its pointer: it stays exact.)
        if self.layout() != Layout::Mouse {
            trips = apart(trips);
        }
        let mut value = 0xF0 & !(buttons << 4);
        for (bit, trip) in trips.iter().enumerate() {
            if trip.is_some_and(|t| count < t && elapsed_ns < u64::from(t) * TRIP_READ_NS) {
                value |= 1 << bit;
            }
        }
        value
    }

    /// INT 15h AH=84h DX=0: the buttons as the port has them, in bits 4-7.
    pub fn bios_switches(&self, mouse: &MouseStick) -> u8 {
        let (_, buttons) = self.state(mouse);
        0xF0 & !(buttons << 4)
    }

    /// INT 15h AH=84h DX=1: the axes (A x, A y, B x, B y) as counts, 0
    /// for a stick that isn't there.
    pub fn bios_axes(&self, mouse: &MouseStick) -> [u16; 4] {
        let (trips, _) = self.state(mouse);
        trips.map(|t| t.unwrap_or(0) as u16)
    }

    /// The axes and buttons of the joystick `index` of `joysticks`, or
    /// the driver's standard joystick's, two of each, for one that isn't
    /// plugged in.
    pub fn shape(&self, index: usize) -> (u32, u32) {
        self.joysticks().get(index).copied().unwrap_or((2, 2))
    }

    /// The joystick `index` of `joysticks`, as the port has it now: the
    /// counts of its axes and its buttons held (bit n for button n + 1),
    /// or None when it isn't plugged in. Each joystick takes the port's
    /// axes and buttons that follow the ones before it.
    pub fn joystick(&self, mouse: &MouseStick, index: usize) -> Option<(Vec<u32>, u32)> {
        let sticks = self.joysticks();
        let &(axes, buttons) = sticks.get(index)?;
        let (first_axis, first_button) = sticks[..index]
            .iter()
            .fold((0, 0), |(a, b), &(axes, buttons)| (a + axes, b + buttons));
        let (trips, held) = self.state(mouse);
        let counts = trips[first_axis as usize..][..axes as usize]
            .iter()
            .map(|t| t.unwrap_or(0))
            .collect();
        let held = u32::from(held) >> first_button & ((1 << buttons) - 1);
        Some((counts, held))
    }
}

// The game port's own state; the settings and the host's controllers stay.
crate::state_fields!(GamePort { armed_at_ns, read_count } skip { settings, pads, had_pad, looked });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_parse_back() {
        for kind in JoystickType::ALL {
            assert_eq!(JoystickType::parse(kind.name()), Some(kind));
        }
        assert_eq!(JoystickType::parse(" 4AXIS "), Some(JoystickType::FourAxis));
        assert_eq!(JoystickType::parse("fcs"), None);
    }

    #[test]
    fn deadzones() {
        assert_eq!(parse_deadzone("15"), Ok(15));
        assert_eq!(parse_deadzone(" 0 % "), Ok(0));
        assert!(parse_deadzone("91").is_err());
        assert!(parse_deadzone("-1").is_err());
    }

    #[test]
    fn the_deadzone_is_round_and_rescales() {
        assert_eq!(apply_deadzone(0.05, 0.05, 0.1), (0.0, 0.0));
        let (x, y) = apply_deadzone(1.0, 0.0, 0.1);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0);
        // Halfway out of the deadzone is halfway along.
        let (x, _) = apply_deadzone(0.55, 0.0, 0.1);
        assert!((x - 0.5).abs() < 1e-6, "{}", x);
        // Diagonals keep their direction, and reach the corners.
        let (x, y) = apply_deadzone(0.5, -0.5, 0.2);
        assert!((x + y).abs() < 1e-6 && x > 0.0);
        assert_eq!(apply_deadzone(1.0, 1.0, 0.1), (1.0, 1.0));
    }

    #[test]
    fn trips_span_the_range() {
        assert_eq!((trip(-1.0), trip(0.0), trip(1.0)), (10, 230, 450));
        assert_eq!(trip(7.0), 450);
    }
}
