//! A game's gamepad mapping (its profile's `[gamepad]` section, as a
//! .dosz package's DOS.YML has it): each of a modern gamepad's 24 inputs
//! pressing up to four of the PC's keys, mouse moves and buttons or
//! joystick moves and buttons (`x=leftctrl+f10 Open Menu`), and an action
//! wheel of more (`wheel_1=1 Fists`) on the input bound to `wheel`; and
//! the gamepad as a keyboard for a game without one (`KEYBOARD_LAYOUT`),
//! which the program's `pad=keys` and the libretro core's Gamepad as
//! keyboard share. The front ends hand `PadMapper` the pad each frame.

use crate::bus::Bus;
use crate::joystick::{PAD_A, PAD_B, PAD_X, PAD_Y, PadState};
use crate::keyboard::{self, PcKey};
use std::collections::HashMap;

/// The gamepad's inputs, as the mapping names them, by their bit.
pub const INPUTS: [&str; 24] = [
    "up",
    "down",
    "left",
    "right",
    "b",
    "a",
    "x",
    "y",
    "l",
    "r",
    "l2",
    "r2",
    "l3",
    "r3",
    "select",
    "start",
    "lstick_left",
    "lstick_right",
    "lstick_up",
    "lstick_down",
    "rstick_left",
    "rstick_right",
    "rstick_up",
    "rstick_down",
];

/// The bit of the input called `name` in `PadMapper::update`'s `pressed`.
pub fn input_bit(name: &str) -> Option<u32> {
    INPUTS.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| 1 << i)
}

/// The names of the inputs whose bits are set in `bits`.
pub fn input_names(bits: u32) -> Vec<&'static str> {
    INPUTS.iter().enumerate().filter(|(i, _)| bits & 1 << i != 0).map(|(_, n)| *n).collect()
}

/// A host gamepad as a front end reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadSnapshot {
    /// The bits of the first 16 `INPUTS` (the D-pad to Start) held.
    pub buttons: u32,
    /// Left stick x and y, right stick x and y, from -1 (left, up) to 1.
    pub axes: [f32; 4],
    /// The left and right triggers, from 0 to 1, for pads whose triggers
    /// are axes.
    pub triggers: [f32; 2],
}

impl PadSnapshot {
    /// The bits of all `INPUTS` held: the triggers and the sticks pushed
    /// past half way count.
    pub fn inputs(&self) -> u32 {
        let mut bits = self.buttons;
        let mut set = |name: &str, on: bool| {
            if on {
                bits |= input_bit(name).unwrap_or(0);
            }
        };
        set("l2", self.triggers[0] > 0.5);
        set("r2", self.triggers[1] > 0.5);
        let [lx, ly, rx, ry] = self.axes;
        set("lstick_left", lx < -0.5);
        set("lstick_right", lx > 0.5);
        set("lstick_up", ly < -0.5);
        set("lstick_down", ly > 0.5);
        set("rstick_left", rx < -0.5);
        set("rstick_right", rx > 0.5);
        set("rstick_up", ry < -0.5);
        set("rstick_down", ry > 0.5);
        bits
    }

    /// Where the wheel's pointer is: the left stick, or the D-pad.
    pub fn pointer(&self) -> (f32, f32) {
        if self.axes[0].abs() > 0.5 || self.axes[1].abs() > 0.5 {
            return (self.axes[0], self.axes[1]);
        }
        let held = |name: &str| (self.buttons & input_bit(name).unwrap_or(0) != 0) as i32 as f32;
        (held("right") - held("left"), held("down") - held("up"))
    }

    /// The game port's joystick as a host gamepad plays it without a
    /// mapping: the sticks, the D-pad, and the face buttons by where they
    /// are, the bottom one (`b`) the first button, the right one (`a`) the
    /// second, the left one (`y`) the third and the top one (`x`) the
    /// fourth, as the libretro core plays a RetroPad's.
    pub fn joystick(&self) -> PadState {
        use crate::joystick::{PAD_DOWN, PAD_LEFT, PAD_RIGHT, PAD_UP};
        let buttons = [
            ("b", PAD_A),
            ("a", PAD_B),
            ("y", PAD_X),
            ("x", PAD_Y),
            ("up", PAD_UP),
            ("down", PAD_DOWN),
            ("left", PAD_LEFT),
            ("right", PAD_RIGHT),
        ]
        .into_iter()
        .filter(|(name, _)| self.buttons & input_bit(name).unwrap_or(0) != 0)
        .fold(0, |bits, (_, bit)| bits | bit);
        PadState { axes: self.axes, buttons }
    }

    /// The pad without what `joystick` plays of it on a joystick with
    /// `buttons` buttons (`GamePort::shape`), for a pad that is the joystick
    /// and presses keys with its other buttons: beside a second joystick
    /// each has two, and the left and the top one keep their keys. The right
    /// stick stays: it can be the mouse too.
    pub fn without_joystick(&self, buttons: u32) -> PadSnapshot {
        let played = ["b", "a", "y", "x"]
            .into_iter()
            .take(buttons as usize)
            .chain(["up", "down", "left", "right"])
            .fold(0, |bits, name| bits | input_bit(name).unwrap_or(0));
        let [_, _, x, y] = self.axes;
        PadSnapshot { buttons: self.buttons & !played, axes: [0.0, 0.0, x, y], ..*self }
    }
}

/// The mouse's part in a mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Up,
    Down,
    Left,
    Right,
    /// A button: 0 left, 1 right, 2 middle.
    Button(usize),
    Faster,
    Slower,
}

/// The joystick's: an axis (0, 1 the first stick's; 2, 3 the second's)
/// pushed one way, or a button (0 to 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoyAction {
    Axis(usize, i8),
    Button(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Key(PcKey),
    Mouse(MouseAction),
    Joy(JoyAction),
    /// Open the action wheel.
    Wheel,
}

fn action(name: &str) -> Option<Action> {
    let lower = name.to_ascii_lowercase();
    let mouse = |a| Some(Action::Mouse(a));
    let joy = |a| Some(Action::Joy(a));
    match lower.as_str() {
        "wheel" => Some(Action::Wheel),
        "mouse_move_up" => mouse(MouseAction::Up),
        "mouse_move_down" => mouse(MouseAction::Down),
        "mouse_move_left" => mouse(MouseAction::Left),
        "mouse_move_right" => mouse(MouseAction::Right),
        "mouse_left_click" => mouse(MouseAction::Button(0)),
        "mouse_right_click" => mouse(MouseAction::Button(1)),
        "mouse_middle_click" => mouse(MouseAction::Button(2)),
        "mouse_speed_up" => mouse(MouseAction::Faster),
        "mouse_speed_down" => mouse(MouseAction::Slower),
        "joy_up" => joy(JoyAction::Axis(1, -1)),
        "joy_down" => joy(JoyAction::Axis(1, 1)),
        "joy_left" => joy(JoyAction::Axis(0, -1)),
        "joy_right" => joy(JoyAction::Axis(0, 1)),
        "joy_button1" => joy(JoyAction::Button(0)),
        "joy_button2" => joy(JoyAction::Button(1)),
        "joy_button3" => joy(JoyAction::Button(2)),
        "joy_button4" => joy(JoyAction::Button(3)),
        // The hat and the second stick are the joystick port's other two
        // axes.
        "joy_hat_up" | "joy_2_up" => joy(JoyAction::Axis(3, -1)),
        "joy_hat_down" | "joy_2_down" => joy(JoyAction::Axis(3, 1)),
        "joy_hat_left" | "joy_2_left" => joy(JoyAction::Axis(2, -1)),
        "joy_hat_right" | "joy_2_right" => joy(JoyAction::Axis(2, 1)),
        _ => keyboard::lookup(&lower).map(Action::Key),
    }
}

/// The actions besides the PC's keys, in the order the settings window
/// lists them, each with what it does.
pub const OTHER_ACTIONS: [(&str, &str); 22] = [
    ("wheel", "Action wheel (shows the wheel_ items)"),
    ("mouse_move_up", "Mouse: move up"),
    ("mouse_move_down", "Mouse: move down"),
    ("mouse_move_left", "Mouse: move left"),
    ("mouse_move_right", "Mouse: move right"),
    ("mouse_left_click", "Mouse: left button"),
    ("mouse_right_click", "Mouse: right button"),
    ("mouse_middle_click", "Mouse: middle button"),
    ("mouse_speed_up", "Mouse: faster while held"),
    ("mouse_speed_down", "Mouse: slower while held"),
    ("joy_up", "Joystick: up"),
    ("joy_down", "Joystick: down"),
    ("joy_left", "Joystick: left"),
    ("joy_right", "Joystick: right"),
    ("joy_button1", "Joystick: button 1"),
    ("joy_button2", "Joystick: button 2"),
    ("joy_button3", "Joystick: button 3"),
    ("joy_button4", "Joystick: button 4"),
    ("joy_2_up", "Joystick: second stick or hat up"),
    ("joy_2_down", "Joystick: second stick or hat down"),
    ("joy_2_left", "Joystick: second stick or hat left"),
    ("joy_2_right", "Joystick: second stick or hat right"),
];

/// Whether `name` is an action a mapping binds: a PC key's name or one
/// of `OTHER_ACTIONS`' (or its other names).
pub fn is_action(name: &str) -> bool {
    action(name).is_some()
}

/// What one input does, and its name for the player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Binding {
    pub actions: Vec<Action>,
    pub label: Option<String>,
}

impl Binding {
    /// `a+b+c Label`: up to four actions, then the name.
    fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        let (actions, label) = match value.split_once(char::is_whitespace) {
            Some((actions, label)) => (actions, Some(label.trim().to_string()).filter(|l| !l.is_empty())),
            None => (value, None),
        };
        if actions.eq_ignore_ascii_case("none") {
            return Ok(Self { actions: Vec::new(), label });
        }
        let actions = actions
            .split('+')
            .take(4)
            .map(|a| action(a).ok_or_else(|| format!("'{}' isn't a key, mouse or joystick action", a)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { actions, label })
    }
}

/// A game's mapping.
#[derive(Clone, Debug, PartialEq)]
pub struct PadMapping {
    /// By `INPUTS`.
    pub inputs: Vec<Option<Binding>>,
    /// The action wheel's, in order.
    pub wheel: Vec<Binding>,
    /// The host mouse's wheel turned up and down.
    pub mouse_wheel: [Option<Binding>; 2],
    /// Mouse movement by the pad, and by any means, in percent, and the
    /// part of it across.
    pub pad_mouse_speed: f32,
    pub mouse_speed: f32,
    pub mouse_x_factor: f32,
    /// The right stick moves the mouse, faster the further it is pushed.
    pub stick_mouse: bool,
}

/// The gamepad as a keyboard, for a game without a mapping: the D-pad and
/// the left stick are the cursor keys, B Ctrl, A Alt, Y Space and X Shift
/// (fire and jump in many games), Start Enter, Select Esc, L and R Page
/// Up and Page Down, L2 Tab and R2 Backspace.
pub const KEYBOARD_LAYOUT: [(&str, &str); 18] = [
    ("up", "up Up"),
    ("down", "down Down"),
    ("left", "left Left"),
    ("right", "right Right"),
    ("lstick_up", "up Up"),
    ("lstick_down", "down Down"),
    ("lstick_left", "left Left"),
    ("lstick_right", "right Right"),
    ("b", "leftctrl Ctrl"),
    ("a", "leftalt Alt"),
    ("y", "space Space"),
    ("x", "leftshift Shift"),
    ("start", "enter Enter"),
    ("select", "esc Esc"),
    ("l", "pageup Page Up"),
    ("r", "pagedown Page Down"),
    ("l2", "tab Tab"),
    ("r2", "backspace Backspace"),
];

/// With the right stick as the mouse, L2 and R2 are its right and left
/// buttons in place of Tab and Backspace.
pub const KEYBOARD_LAYOUT_MOUSE: [(&str, &str); 2] =
    [("l2", "mouse_right_click Right click"), ("r2", "mouse_left_click Left click")];

impl PadMapping {
    /// The gamepad as a keyboard (`KEYBOARD_LAYOUT`), with the right stick
    /// as the mouse (`KEYBOARD_LAYOUT_MOUSE`) if `mouse`.
    pub fn keyboard(mouse: bool) -> Self {
        let mouse_lines: &[(&str, &str)] = if mouse { &KEYBOARD_LAYOUT_MOUSE } else { &[] };
        let lines: Vec<(String, String)> = KEYBOARD_LAYOUT
            .iter()
            .chain(mouse_lines)
            .map(|(input, binding)| (input.to_string(), binding.to_string()))
            .collect();
        let (mapping, warnings) = Self::parse(&lines);
        debug_assert!(warnings.is_empty(), "{:?}", warnings);
        let mut mapping = mapping.expect("the layout maps inputs");
        mapping.stick_mouse = mouse;
        mapping
    }

    /// The mapping of a profile's `[gamepad]` lines, and what in them
    /// couldn't be read. None without any input mapped.
    pub fn parse(lines: &[(String, String)]) -> (Option<Self>, Vec<String>) {
        let mut mapping = Self {
            inputs: vec![None; INPUTS.len()],
            wheel: Vec::new(),
            mouse_wheel: [None, None],
            pad_mouse_speed: 100.0,
            mouse_speed: 100.0,
            mouse_x_factor: 100.0,
            stick_mouse: false,
        };
        let mut wheel: Vec<(u32, Binding)> = Vec::new();
        let mut warnings = Vec::new();
        for (key, value) in lines {
            let key = key.to_ascii_lowercase();
            let percent = || value.trim().trim_end_matches('%').parse::<f32>().ok().filter(|v| *v > 0.0);
            let result = match key.as_str() {
                "padmousespeed" => percent().map(|v| mapping.pad_mouse_speed = v).ok_or("not a percentage".to_string()),
                "mousespeed" => percent().map(|v| mapping.mouse_speed = v).ok_or("not a percentage".to_string()),
                "mousexfactor" => percent().map(|v| mapping.mouse_x_factor = v).ok_or("not a percentage".to_string()),
                "mousewheelup" | "mousewheeldown" => Binding::parse(value).map(|b| {
                    mapping.mouse_wheel[(key == "mousewheeldown") as usize] = Some(b);
                }),
                k if k.starts_with("wheel_") => match k[6..].parse::<u32>() {
                    Ok(n) => Binding::parse(value).map(|b| wheel.push((n, b))),
                    Err(_) => Err("not a wheel item".to_string()),
                },
                k => match INPUTS.iter().position(|n| *n == k) {
                    Some(i) => Binding::parse(value).map(|b| mapping.inputs[i] = Some(b)),
                    None => Err("not a gamepad input".to_string()),
                },
            };
            if let Err(e) = result {
                warnings.push(format!("[gamepad] {}={}: {}", key, value, e));
            }
        }
        wheel.sort_by_key(|(n, _)| *n);
        mapping.wheel = wheel.into_iter().map(|(_, b)| b).filter(|b| !b.actions.is_empty()).collect();
        let any = mapping.inputs.iter().flatten().any(|b| !b.actions.is_empty());
        (any.then_some(mapping), warnings)
    }

    /// Whether it moves the joystick: the joystick port is then its.
    pub fn uses_joystick(&self) -> bool {
        self.bindings().any(|b| b.actions.iter().any(|a| matches!(a, Action::Joy(_))))
    }

    fn bindings(&self) -> impl Iterator<Item = &Binding> {
        self.inputs.iter().flatten().chain(&self.wheel)
    }

    /// The inputs' names for the player: (input, what it does).
    pub fn labels(&self) -> Vec<(String, String)> {
        let mut labels: Vec<(String, String)> = INPUTS
            .iter()
            .zip(&self.inputs)
            .filter_map(|(name, b)| {
                let b = b.as_ref()?;
                let text = match (&b.label, b.actions.first()) {
                    (Some(label), _) => label.clone(),
                    (None, Some(Action::Wheel)) => "Action wheel".to_string(),
                    (None, _) => String::new(),
                };
                Some((name.replace('_', " ").to_uppercase(), text))
            })
            .collect();
        for (i, b) in self.wheel.iter().enumerate() {
            labels.push((format!("WHEEL {}", i + 1), b.label.clone().unwrap_or_default()));
        }
        labels
    }
}

/// The limits of a mapping that goes to the almanac or comes from it, in
/// characters, its lines' ends included. The almanac has the same ones
/// (`src/gamepad.rs` of rust-dos-almanac), and refuses what is over them.
const SHARED_TEXT: usize = 4096;
const SHARED_LINES: usize = 48;
const SHARED_LINE: usize = 160;
const SHARED_WORDS: usize = 40;
const SHARED_ACTIONS: usize = 4;
const SHARED_WHEEL: u32 = 16;
const SHARED_PERCENT: std::ops::RangeInclusive<u32> = 10..=1000;

/// Check the lines of a mapping that strangers share, each a key and its
/// value: known inputs, each once, that press the emulated machine's keys,
/// mouse and joystick, and words that a line can show. One bad line is an
/// error for all of them, as half a mapping can't be played.
pub fn check_shared(lines: &[(String, String)]) -> Result<(), String> {
    let length = |(key, value): &(String, String)| key.chars().count() + value.chars().count() + 2;
    if lines.len() > SHARED_LINES || lines.iter().map(length).sum::<usize>() > SHARED_TEXT {
        return Err(format!(
            "it has more than {SHARED_LINES} lines or {SHARED_TEXT} characters"
        ));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut presses = false;
    for (n, line) in lines.iter().enumerate() {
        let (key, value) = line;
        let wrong = |why: &str| Err(format!("its line {}: {}", n + 1, why));
        if length(line) > SHARED_LINE + 1 {
            return wrong("it is too long");
        }
        let plain = |c: char| matches!(c, ' '..='~') || c.is_alphanumeric();
        if !key.chars().chain(value.chars()).all(plain) {
            return wrong("it has a character that isn't a letter, a digit or on a PC's keyboard");
        }
        let mut key = key.to_ascii_lowercase();
        let is_input = INPUTS.contains(&key.as_str());
        let is_speed = matches!(
            key.as_str(),
            "padmousespeed" | "mousespeed" | "mousexfactor"
        );
        if let Some(item) = key.strip_prefix("wheel_") {
            match item.parse::<u32>() {
                Ok(item) if (1..=SHARED_WHEEL).contains(&item) => key = format!("wheel_{item}"),
                _ => return wrong("the wheel has no such item"),
            }
        } else if !is_input
            && !is_speed
            && !matches!(key.as_str(), "mousewheelup" | "mousewheeldown")
        {
            return wrong("a gamepad has no such input");
        }
        if seen.contains(&key) {
            return wrong("its input has a line already");
        }
        seen.push(key);
        let value = value.trim();
        if is_speed {
            match value.trim_end_matches('%').parse::<u32>() {
                Ok(percent) if SHARED_PERCENT.contains(&percent) => continue,
                _ => return wrong("a speed is 10 to 1000 percent"),
            }
        }
        let (actions, words) = value.split_once(char::is_whitespace).unwrap_or((value, ""));
        if words.trim().chars().count() > SHARED_WORDS {
            return wrong("its words are too long");
        }
        if actions.eq_ignore_ascii_case("none") {
            continue;
        }
        if actions.split('+').count() > SHARED_ACTIONS || !actions.split('+').all(is_action) {
            return wrong("it presses more than four keys, or one that a PC doesn't have");
        }
        presses |= is_input;
    }
    match presses || lines.is_empty() {
        true => Ok(()),
        false => Err("it gives no button anything to press".to_string()),
    }
}

/// A mapping's lines as the almanac sends them (`x=space Jump`), checked
/// (`check_shared`).
pub fn read_shared(lines: &[String]) -> Result<Vec<(String, String)>, String> {
    // Before any of it is copied.
    if lines.len() > SHARED_LINES || lines.iter().any(|line| line.len() > 4 * SHARED_LINE) {
        return Err(format!(
            "it has more than {SHARED_LINES} lines, or one that is too long"
        ));
    }
    let pair = |line: &String| {
        let (key, value) = line.split_once('=')?;
        Some((key.trim().to_ascii_lowercase(), value.trim().to_string()))
    };
    let lines: Option<Vec<_>> = lines.iter().map(pair).collect();
    let lines = lines.ok_or("one of its lines has no =")?;
    check_shared(&lines)?;
    Ok(lines)
}

/// The lines of a profile's `[gamepad]` section for a report: each input's
/// last one, which is the one that counts, checked.
pub fn write_shared(lines: &[(String, String)]) -> Result<Vec<String>, String> {
    let mut last: Vec<(String, String)> = Vec::new();
    for (key, value) in lines {
        last.retain(|(k, _)| k != key);
        last.push((key.clone(), value.clone()));
    }
    check_shared(&last)?;
    Ok(last
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect())
}

/// `14 buttons (B Fire, START Menu, ...)`: a mapping in a line.
pub fn summary(lines: &[(String, String)]) -> String {
    let presses = |(key, value): &&(String, String)| {
        INPUTS.contains(&key.as_str()) && !value.trim().to_ascii_lowercase().starts_with("none")
    };
    let mapped: Vec<_> = lines.iter().filter(presses).collect();
    let mut words: Vec<String> = mapped
        .iter()
        .filter_map(|(key, value)| {
            let (_, words) = value.trim().split_once(char::is_whitespace)?;
            Some(format!(
                "{} {}",
                key.replace('_', " ").to_uppercase(),
                words.trim()
            ))
        })
        .collect();
    let more = words.len() > 3;
    words.truncate(3);
    if more {
        words.push("...".to_string());
    }
    let count = match mapped.len() {
        1 => "1 button".to_string(),
        n => format!("{n} buttons"),
    };
    match words.is_empty() {
        true => count,
        false => format!("{count} ({})", words.join(", ")),
    }
}

/// How far the mouse moves a frame by the pad, in the machine's mouse
/// pixels, at 100%.
const PAD_MOUSE_STEP: f64 = 3.0;
/// How far the right stick, as the mouse (`stick_mouse`), moves it a
/// frame pushed all the way, in the picture's pixels, and how far it has
/// to be pushed to move it.
const STICK_MOUSE_STEP: f64 = 8.0;
const STICK_MOUSE_DEAD_ZONE: f32 = 0.15;
/// Frames a wheel item's actions are held.
const WHEEL_PRESS_FRAMES: u32 = 4;

/// The action wheel as shown: its items' names, and the one the stick
/// points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheelView {
    pub items: Vec<String>,
    pub selected: Option<usize>,
}

/// A mapping at work: what its inputs hold down.
pub struct PadMapper {
    mapping: PadMapping,
    /// The inputs held last frame.
    held: u32,
    /// Keys and mouse buttons down, with how many inputs hold each.
    keys: HashMap<(u8, bool), (PcKey, u32)>,
    buttons: [u32; 3],
    /// The wheel is open: the item pointed at.
    wheel: Option<Option<usize>>,
    /// A wheel item pressed, and the frames left until it is let go.
    pressing: Option<(Binding, u32)>,
    /// The machine's mouse pixels for a pixel of the picture, across and
    /// down, times the front end's mouse speed, for the right stick as the
    /// mouse.
    stick_mouse_scale: (f64, f64),
}

impl PadMapper {
    pub fn new(mapping: PadMapping) -> Self {
        Self {
            mapping,
            held: 0,
            keys: HashMap::new(),
            buttons: [0; 3],
            wheel: None,
            pressing: None,
            stick_mouse_scale: (1.0, 1.0),
        }
    }

    /// The machine's mouse pixels for a pixel of the picture, across and
    /// down, times the front end's mouse speed setting: the right stick as
    /// the mouse (`stick_mouse`) moves the pointer over the picture as
    /// fast in every video mode, and as the host's mouse would.
    pub fn set_stick_mouse_scale(&mut self, scale: (f64, f64)) {
        self.stick_mouse_scale = scale;
    }

    pub fn mapping(&self) -> &PadMapping {
        &self.mapping
    }

    fn press(&mut self, bus: &mut Bus, binding: &Binding, down: bool) {
        for action in &binding.actions {
            match *action {
                Action::Key(key) => {
                    let entry = self.keys.entry((key.scan, key.extended)).or_insert((key, 0));
                    let was = entry.1;
                    entry.1 = if down { was + 1 } else { was.saturating_sub(1) };
                    if (was == 0) != (entry.1 == 0) {
                        keyboard::key_event(bus, key.scan, key.extended, down, None);
                    }
                }
                Action::Mouse(MouseAction::Button(b)) => {
                    let was = self.buttons[b];
                    self.buttons[b] = if down { was + 1 } else { was.saturating_sub(1) };
                    if was == 0 && down {
                        bus.mouse.button_down(b);
                    } else if was == 1 && !down {
                        bus.mouse.button_up(b);
                    }
                }
                _ => {}
            }
        }
    }

    /// The pad as it is now. Returns the wheel while it is open.
    pub fn update(&mut self, bus: &mut Bus, pad: &PadSnapshot) -> Option<WheelView> {
        let pressed = pad.inputs();
        // The wheel's pointer.
        let stick = pad.pointer();
        // A wheel item pressed a moment ago goes up.
        if let Some((binding, frames)) = &mut self.pressing {
            *frames -= 1;
            if *frames == 0 {
                let binding = binding.clone();
                self.press(bus, &binding, false);
                self.pressing = None;
            }
        }
        let changed = pressed ^ self.held;
        let wheel_bit = self.wheel_bits();
        let mut held = self.held;
        for i in 0..INPUTS.len() {
            let bit = 1 << i;
            if changed & bit == 0 {
                continue;
            }
            let down = pressed & bit != 0;
            // The wheel's input opens it, and letting go picks.
            if wheel_bit & bit != 0 {
                if down {
                    self.wheel = Some(None);
                    held |= bit;
                } else {
                    held &= !bit;
                    if let Some(binding) = self.wheel.take().flatten().and_then(|i| self.mapping.wheel.get(i)).cloned() {
                        self.press(bus, &binding, true);
                        self.pressing = Some((binding, WHEEL_PRESS_FRAMES));
                    }
                }
                continue;
            }
            // While the wheel is open, its stick points instead.
            if down && self.wheel.is_some() {
                continue;
            }
            if let Some(binding) = self.mapping.inputs[i].clone() {
                // Let go only what was pressed.
                if down || held & bit != 0 {
                    self.press(bus, &binding, down);
                }
            }
            if down {
                held |= bit;
            } else {
                held &= !bit;
            }
        }
        self.held = held;

        // The mouse, moved while its inputs are held.
        let mut faster = 1.0;
        let (mut dx, mut dy) = (0.0, 0.0);
        for (i, binding) in self.mapping.inputs.iter().enumerate() {
            let Some(binding) = binding else { continue };
            if self.held & (1 << i) == 0 {
                continue;
            }
            for action in &binding.actions {
                match action {
                    Action::Mouse(MouseAction::Up) => dy -= 1.0,
                    Action::Mouse(MouseAction::Down) => dy += 1.0,
                    Action::Mouse(MouseAction::Left) => dx -= 1.0,
                    Action::Mouse(MouseAction::Right) => dx += 1.0,
                    Action::Mouse(MouseAction::Faster) => faster *= 2.0,
                    Action::Mouse(MouseAction::Slower) => faster *= 0.5,
                    _ => {}
                }
            }
        }
        let speed = (self.mapping.pad_mouse_speed * self.mapping.mouse_speed) as f64 / 10_000.0;
        let step = PAD_MOUSE_STEP * faster * speed;
        let (mut dx, mut dy) = (dx * step, dy * step);
        // The right stick as the mouse: faster the further it is pushed.
        if self.mapping.stick_mouse {
            let curve = |v: f32| {
                if v.abs() < STICK_MOUSE_DEAD_ZONE {
                    0.0
                } else {
                    (v * v.abs()) as f64 * STICK_MOUSE_STEP
                }
            };
            dx += curve(pad.axes[2]) * speed * self.stick_mouse_scale.0;
            dy += curve(pad.axes[3]) * speed * self.stick_mouse_scale.1;
        }
        if dx != 0.0 || dy != 0.0 {
            bus.mouse.move_by(dx * self.mapping.mouse_x_factor as f64 / 100.0, dy);
        }

        self.wheel.as_mut().map(|selected| {
            let (x, y) = stick;
            let count = self.mapping.wheel.len();
            if (x * x + y * y).sqrt() > 0.5 && count > 0 {
                // From the top, clockwise.
                let angle = x.atan2(-y).rem_euclid(std::f32::consts::TAU);
                let step = std::f32::consts::TAU / count as f32;
                *selected = Some(((angle + step / 2.0) / step) as usize % count);
            }
            WheelView {
                items: self.mapping.wheel.iter().map(|b| b.label.clone().unwrap_or_default()).collect(),
                selected: *selected,
            }
        })
    }

    /// The bits of the inputs bound to the wheel.
    fn wheel_bits(&self) -> u32 {
        if self.mapping.wheel.is_empty() {
            return 0;
        }
        self.mapping
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, b)| b.as_ref().is_some_and(|b| b.actions.contains(&Action::Wheel)))
            .fold(0, |bits, (i, _)| bits | 1 << i)
    }

    /// The joystick as the mapping moves it, if it does.
    pub fn joystick(&self) -> Option<PadState> {
        if !self.mapping.uses_joystick() {
            return None;
        }
        let mut state = PadState::default();
        let bindings = self.mapping.inputs.iter().enumerate().filter(|(i, _)| self.held & (1 << i) != 0);
        let pressing = self.pressing.iter().map(|(b, _)| b);
        for binding in bindings.filter_map(|(_, b)| b.as_ref()).chain(pressing) {
            for action in &binding.actions {
                match *action {
                    Action::Joy(JoyAction::Axis(axis, dir)) => state.axes[axis] = (state.axes[axis] + dir as f32).clamp(-1.0, 1.0),
                    Action::Joy(JoyAction::Button(b)) => state.buttons |= [PAD_A, PAD_B, PAD_X, PAD_Y][b],
                    _ => {}
                }
            }
        }
        Some(state)
    }

    /// The host mouse's wheel turned (`up`): what it is bound to, pressed
    /// for a moment.
    pub fn mouse_wheel(&mut self, bus: &mut Bus, up: bool) -> bool {
        let Some(binding) = self.mapping.mouse_wheel[(!up) as usize].clone() else { return false };
        if self.pressing.is_none() {
            self.press(bus, &binding, true);
            self.pressing = Some((binding, WHEEL_PRESS_FRAMES));
        }
        true
    }

    /// Let go of everything it holds.
    pub fn release(&mut self, bus: &mut Bus) {
        for ((scan, extended), (_, count)) in self.keys.drain() {
            if count > 0 {
                keyboard::key_event(bus, scan, extended, false, None);
            }
        }
        for (b, count) in self.buttons.iter_mut().enumerate() {
            if *count > 0 {
                bus.mouse.button_up(b);
            }
            *count = 0;
        }
        self.held = 0;
        self.wheel = None;
        self.pressing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(buttons: u32, x: f32, y: f32) -> PadSnapshot {
        PadSnapshot { buttons, axes: [x, y, 0.0, 0.0], triggers: [0.0; 2] }
    }

    fn lines(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn mappings_are_read() {
        let (mapping, warnings) = PadMapping::parse(&lines(&[
            ("up", "up Move Up"),
            ("x", "space Jump"),
            ("start", "leftctrl+f10 Open Menu"),
            ("l", "wheel"),
            ("b", "joy_button1"),
            ("wheel_2", "2 Pistol"),
            ("wheel_1", "1 Fists"),
            ("padmousespeed", "150"),
            ("r", "nosuchkey"),
        ]));
        let mapping = mapping.unwrap();
        assert_eq!(warnings.len(), 1, "{:?}", warnings);
        let start = mapping.inputs[15].as_ref().unwrap();
        assert_eq!(start.actions.len(), 2);
        assert_eq!(start.label.as_deref(), Some("Open Menu"));
        let wheel: Vec<_> = mapping.wheel.iter().map(|b| b.label.clone().unwrap()).collect();
        assert_eq!(wheel, ["Fists", "Pistol"]);
        assert_eq!(mapping.pad_mouse_speed, 150.0);
        assert!(mapping.uses_joystick());
        assert!(mapping.labels().contains(&("START".to_string(), "Open Menu".to_string())));
    }

    #[test]
    fn inputs_press_and_let_go() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let (mapping, _) = PadMapping::parse(&lines(&[("a", "space"), ("b", "space"), ("x", "joy_button2+joy_left")]));
        let mut mapper = PadMapper::new(mapping.unwrap());
        let a = input_bit("a").unwrap();
        let b = input_bit("b").unwrap();
        let x = input_bit("x").unwrap();
        mapper.update(&mut bus, &pad(a, 0.0, 0.0));
        mapper.update(&mut bus, &pad(a | b, 0.0, 0.0));
        mapper.update(&mut bus, &pad(b, 0.0, 0.0));
        assert_eq!(mapper.keys[&(0x39, false)].1, 1, "space is held by B still");
        mapper.update(&mut bus, &pad(x, 0.0, 0.0));
        assert_eq!(mapper.keys[&(0x39, false)].1, 0);
        let joy = mapper.joystick().unwrap();
        assert_eq!((joy.buttons, joy.axes[0]), (PAD_B, -1.0));
    }

    #[test]
    fn the_wheel_picks_by_the_stick() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let (mapping, _) =
            PadMapping::parse(&lines(&[("l", "wheel"), ("wheel_1", "1 Up"), ("wheel_2", "2 Right"), ("wheel_3", "3 Down"), ("wheel_4", "4 Left")]));
        let mut mapper = PadMapper::new(mapping.unwrap());
        let l = input_bit("l").unwrap();
        assert_eq!(mapper.update(&mut bus, &pad(l, 0.0, 0.0)).unwrap().selected, None);
        assert_eq!(mapper.update(&mut bus, &pad(l, 1.0, 0.0)).unwrap().selected, Some(1));
        assert_eq!(mapper.update(&mut bus, &pad(l, 0.0, 1.0)).unwrap().selected, Some(2));
        assert!(mapper.update(&mut bus, &pad(0, 0.0, 0.0)).is_none(), "closed");
        assert_eq!(mapper.keys[&(0x04, false)].1, 1, "3 is pressed");
        for _ in 0..WHEEL_PRESS_FRAMES {
            mapper.update(&mut bus, &pad(0, 0.0, 0.0));
        }
        assert_eq!(mapper.keys[&(0x04, false)].1, 0, "and let go");
    }

    /// The keys held, by scan code and whether it is extended.
    fn held_keys(mapper: &PadMapper) -> Vec<(u8, bool)> {
        let mut keys: Vec<_> = mapper
            .keys
            .iter()
            .filter(|(_, (_, n))| *n > 0)
            .map(|(k, _)| *k)
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn the_keyboard_layout_presses_each_key() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let mut mapper = PadMapper::new(PadMapping::keyboard(false));
        // Each button's key, as the libretro core's gamepad as keyboard has
        // always pressed them.
        let keys = [
            ("up", 0x48, true),
            ("down", 0x50, true),
            ("left", 0x4B, true),
            ("right", 0x4D, true),
            ("b", 0x1D, false),
            ("a", 0x38, false),
            ("y", 0x39, false),
            ("x", 0x2A, false),
            ("start", 0x1C, false),
            ("select", 0x01, false),
            ("l", 0x49, true),
            ("r", 0x51, true),
            ("l2", 0x0F, false),
            ("r2", 0x0E, false),
        ];
        for (input, scan, extended) in keys {
            mapper.update(&mut bus, &pad(input_bit(input).unwrap(), 0.0, 0.0));
            assert_eq!(held_keys(&mapper), [(scan, extended)], "{}", input);
            mapper.update(&mut bus, &pad(0, 0.0, 0.0));
            assert!(held_keys(&mapper).is_empty(), "{} let go", input);
        }
        // The left stick is the cursor keys too, past half way.
        mapper.update(&mut bus, &pad(0, -0.4, 0.0));
        assert!(held_keys(&mapper).is_empty());
        mapper.update(&mut bus, &pad(0, -0.9, 0.8));
        assert_eq!(held_keys(&mapper), [(0x4B, true), (0x50, true)]);
        mapper.update(&mut bus, &pad(0, 0.0, 0.0));
        assert!(held_keys(&mapper).is_empty());
        // Without the mouse, the right stick does nothing.
        let x = bus.mouse.x;
        mapper.update(&mut bus, &pad(0, 0.0, 0.0));
        let mut snapshot = pad(0, 0.0, 0.0);
        snapshot.axes[2] = 1.0;
        mapper.update(&mut bus, &snapshot);
        assert_eq!((bus.mouse.x, held_keys(&mapper)), (x, vec![]));
        assert!(!mapper.mapping().uses_joystick(), "the game port's stays free");
    }

    #[test]
    fn the_keyboard_layout_with_the_mouse() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let mut mapper = PadMapper::new(PadMapping::keyboard(true));
        // L2 and R2 are the mouse's right and left buttons.
        mapper.update(&mut bus, &pad(input_bit("r2").unwrap(), 0.0, 0.0));
        assert_eq!((bus.mouse.buttons, held_keys(&mapper)), (1, vec![]));
        mapper.update(&mut bus, &pad(input_bit("l2").unwrap(), 0.0, 0.0));
        assert_eq!(bus.mouse.buttons, 2);
        mapper.update(&mut bus, &pad(0, 0.0, 0.0));
        assert_eq!(bus.mouse.buttons, 0);
        // The right stick moves it, more the further it is pushed, and not
        // at all inside the dead zone.
        let stick = |x: f32, y: f32| PadSnapshot {
            buttons: 0,
            axes: [0.0, 0.0, x, y],
            triggers: [0.0; 2],
        };
        let (x, y) = (bus.mouse.x, bus.mouse.y);
        mapper.update(&mut bus, &stick(0.1, -0.1));
        assert_eq!((bus.mouse.x, bus.mouse.y), (x, y));
        mapper.update(&mut bus, &stick(1.0, 0.0));
        assert_eq!(bus.mouse.x, x + 8);
        mapper.update(&mut bus, &stick(0.0, 0.5));
        assert_eq!(bus.mouse.y, y + 2);
        mapper.set_stick_mouse_scale((2.0, 1.0));
        mapper.update(&mut bus, &stick(1.0, 0.0));
        assert_eq!(bus.mouse.x, x + 8 + 16);
        // Pushed past half way, it presses no key.
        assert!(held_keys(&mapper).is_empty());
    }

    #[test]
    fn a_pad_without_a_mapping_is_the_joystick_by_button_position() {
        use crate::joystick::{PAD_LEFT, PAD_UP};
        let bits = |names: &[&str]| names.iter().fold(0, |b, n| b | input_bit(n).unwrap());
        let joy = pad(bits(&["b", "a", "y", "x"]), 0.5, -1.0).joystick();
        assert_eq!(joy.buttons, PAD_A | PAD_B | PAD_X | PAD_Y);
        assert_eq!(joy.axes, [0.5, -1.0, 0.0, 0.0]);
        // The top button is the fourth, the left one the third.
        assert_eq!(pad(bits(&["x"]), 0.0, 0.0).joystick().buttons, PAD_Y);
        assert_eq!(pad(bits(&["y"]), 0.0, 0.0).joystick().buttons, PAD_X);
        // The D-pad moves it too.
        assert_eq!(pad(bits(&["up", "left"]), 0.0, 0.0).joystick().buttons, PAD_UP | PAD_LEFT);
        // What is left for keys beside a joystick of four buttons and of two.
        let all = pad(bits(&["b", "a", "y", "x", "up", "start"]), 0.5, -1.0);
        assert_eq!(all.without_joystick(4), pad(bits(&["start"]), 0.0, 0.0));
        let kept = pad(bits(&["y", "x", "start"]), 0.0, 0.0);
        assert_eq!(all.without_joystick(2), kept);
    }

    fn strings(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| l.to_string()).collect()
    }

    /// A mapping from the almanac is a stranger's: it presses the emulated
    /// machine's keys, mouse and joystick, or it isn't taken at all.
    #[test]
    fn a_shared_mapping_is_checked_whole() {
        let good = [
            "X = Space Jump",
            "start=esc",
            "l=wheel",
            "wheel_1=1 Fists",
            "r2=none",
            "mousespeed=150%",
        ];
        let read = read_shared(&strings(&good)).unwrap();
        assert_eq!(read[0], ("x".to_string(), "Space Jump".to_string()));
        assert!(PadMapping::parse(&read).1.is_empty());
        assert_eq!(read_shared(&[]), Ok(Vec::new()));
        for bad in [
            "x",
            "x=",
            "turbo=space",
            "y=screenshot",
            "y=C:\\GAME.EXE",
            "y=a+b+c+d+e",
            "y=a+",
            "x=b",
            "wheel_01=2",
            "wheel_0=1",
            "wheel_17=1",
            "padmousespeed=5000",
            "y=a Jump\u{1b}[2J",
            "y=a \u{202e}pmuJ",
            "[autoexec]",
        ] {
            let lines = [&good[..], &[bad]].concat();
            assert!(read_shared(&strings(&lines)).is_err(), "{bad:?}");
        }
        assert!(
            read_shared(&strings(&["wheel_1=1 Fists"])).is_err(),
            "nothing opens the wheel"
        );
        let words = |n: usize| read_shared(&[format!("x=a {}", "w".repeat(n))]);
        assert!(words(SHARED_WORDS).is_ok() && words(SHARED_WORDS + 1).is_err());
        assert!(read_shared(&vec!["x=a".to_string(); SHARED_LINES + 1]).is_err());
        // Every key and action the editor offers can be shared.
        let names = keyboard::key_names().chain(OTHER_ACTIONS.iter().map(|(name, _)| *name));
        for name in names {
            assert!(read_shared(&[format!("x={name}")]).is_ok(), "{name}");
        }
    }

    #[test]
    fn a_report_has_the_line_of_an_input_that_counts() {
        let own = lines(&[("x", "space Jump"), ("b", "ctrl"), ("x", "alt Run")]);
        assert_eq!(write_shared(&own).unwrap(), ["b=ctrl", "x=alt Run"]);
        assert!(write_shared(&lines(&[("x", "space"), ("turbo", "a")])).is_err());
    }

    #[test]
    fn a_mapping_is_summed_up_in_a_line() {
        let sum = |l: &[(&str, &str)]| summary(&lines(l));
        assert_eq!(sum(&[("x", "space")]), "1 button");
        let all = [
            ("x", "space Jump"),
            ("start", "esc Menu"),
            ("mousespeed", "50"),
            ("l", "none Nothing"),
        ];
        assert_eq!(sum(&all), "2 buttons (X Jump, START Menu)");
        let four = [
            ("x", "a A"),
            ("y", "b B"),
            ("l", "c C"),
            ("lstick_up", "d D"),
        ];
        assert_eq!(sum(&four), "4 buttons (X A, Y B, L C, ...)");
    }
}
