//! The host's keyboard, mouse and game controllers as the machine and the
//! settings window take them.

use std::collections::HashMap;

use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::mouse::MouseButton;

use crate::config_ui::UiKey;
use crate::cpu::Cpu;
use crate::{joystick, keyboard, sdl_keys};
use rust_dos::games::ActiveGame;

/// Start the keys a game's profile presses once its program started, and
/// press the next. Returns what they are doing, None without any.
pub(crate) fn step_autoinput(
    cpu: &mut Cpu,
    game: &mut Option<ActiveGame>,
    autoinput: &mut Option<rust_dos::autoinput::AutoInput>,
) -> Option<rust_dos::autoinput::Status> {
    if autoinput.is_none()
        && let Some(started) = game.as_mut().and_then(|g| g.take_input(cpu))
    {
        *autoinput = Some(started);
    }
    let status = autoinput.as_mut().map(|input| input.step(cpu));
    if status == Some(rust_dos::autoinput::Status::Done) {
        *autoinput = None;
    }
    status
}

/// The debug client's pad in deterministic mode, played at an input point
/// as the host's pads are at a frame: through the first pad's mapping, or
/// as the game port's first joystick. The mapping's mouse moves at each
/// input point (every `deterministic::TICK_MS`) in place of each frame.
/// Returns the mapping's action wheel while it is open, for the window to
/// show.
pub(crate) fn play_remote_pad(
    cpu: &mut Cpu,
    dbg: &crate::debug::DebugHub,
    padmap: &mut Option<rust_dos::padmap::PadMapper>,
    autoinput: &mut Option<rust_dos::autoinput::AutoInput>,
) -> Option<rust_dos::padmap::WheelView> {
    let pad = dbg.remote_pad()?;
    if pad.inputs() != 0
        && let Some(mut input) = autoinput.take()
    {
        input.stop(cpu);
    }
    let (state, wheel) = match padmap {
        Some(mapper) => {
            let wheel = mapper.update(&mut cpu.bus, &pad);
            (mapper.joystick(), wheel)
        }
        None => (Some(pad.joystick()), None),
    };
    cpu.bus.joystick.set_pad(0, state);
    wheel
}

/// The settings window's key for a key press, if it takes it. Characters
/// come from text input, which follows the keyboard layout.
///
/// The keypad's keys come as its own (`Kp0` and on) whatever Num Lock
/// says: with Num Lock off they are the keys printed under the digits,
/// Ins, Del, the arrows, Home, End, Page Up and Down; with it on they
/// type digits through text input and are none of the window's keys here.
/// A Mac has no Num Lock: its keypad always types digits, while SDL's Num
/// Lock flag stays off, so there the keypad's keys are never the window's.
pub(crate) fn ui_key(keycode: Keycode, keymod: Mod) -> Option<UiKey> {
    let shift = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) && !keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
    let keycode = match keycode {
        _ if cfg!(target_os = "macos") || keymod.contains(Mod::NUMMOD) => keycode,
        Keycode::Kp0 => Keycode::Insert,
        Keycode::KpPeriod => Keycode::Delete,
        Keycode::Kp1 => Keycode::End,
        Keycode::Kp2 => Keycode::Down,
        Keycode::Kp3 => Keycode::PageDown,
        Keycode::Kp4 => Keycode::Left,
        Keycode::Kp6 => Keycode::Right,
        Keycode::Kp7 => Keycode::Home,
        Keycode::Kp8 => Keycode::Up,
        Keycode::Kp9 => Keycode::PageUp,
        _ => keycode,
    };
    Some(match keycode {
        Keycode::Left | Keycode::PageUp if ctrl => UiKey::PrevPage,
        Keycode::Right | Keycode::PageDown if ctrl => UiKey::NextPage,
        Keycode::Up => UiKey::Up,
        Keycode::Down => UiKey::Down,
        Keycode::Left => UiKey::Left,
        Keycode::Right => UiKey::Right,
        Keycode::PageUp => UiKey::PageUp,
        Keycode::PageDown => UiKey::PageDown,
        Keycode::Home => UiKey::Home,
        Keycode::End => UiKey::End,
        Keycode::Return | Keycode::KpEnter => UiKey::Enter,
        Keycode::Escape => UiKey::Esc,
        Keycode::Tab if shift => UiKey::BackTab,
        Keycode::Tab => UiKey::Tab,
        Keycode::Backspace => UiKey::Backspace,
        Keycode::Delete => UiKey::Delete,
        Keycode::Insert => UiKey::Insert,
        Keycode::F1 => UiKey::Help,
        Keycode::F2 => UiKey::Save,
        Keycode::F10 if !ctrl => UiKey::F10,
        Keycode::S if ctrl => UiKey::Save,
        _ => return None,
    })
}

/// Let go of everything the machine holds as the settings window takes the
/// keyboard and mouse: release the keys and buttons, so no game is left
/// with Ctrl or a fire button held down. The window's input still queued
/// for the machine goes too, and `--record-input` records the releases.
/// The gamepad's mapping lets go of what it holds first, so that it sends
/// no second release later for a key or button already let go, and the
/// on-screen keyboard forgets the key it holds, for the same reason.
pub(crate) fn release_input(
    cpu: &mut Cpu,
    held: &mut HashMap<Scancode, (u8, bool)>,
    dbg: &mut crate::debug::DebugHub,
    padmap: &mut Option<rust_dos::padmap::PadMapper>,
    osk: &mut rust_dos::config_ui::osk::Osk,
) {
    let_go(cpu, held, dbg, padmap, osk, false);
}

/// A state replaced the machine (rewinding ended, a save state loaded):
/// it holds the keys and mouse buttons it was saved with, whose key-ups
/// the host may never send, as a key let go while rewinding, or before
/// the load, came up for an older machine. So the machine holds what the
/// host's keyboard holds: the keys the host doesn't hold go up, those it
/// holds stay down or go down again, and the mouse buttons and the
/// gamepad mapping's keys go up, as in `release_input`. The mapping
/// presses what the pad still holds at its next update.
///
/// No PC has an equivalent: this is the front end's choice, so that a
/// player who let go of a direction while rewinding stops, and one who
/// still holds it goes on.
pub(crate) fn match_host_input(
    cpu: &mut Cpu,
    held: &mut HashMap<Scancode, (u8, bool)>,
    dbg: &mut crate::debug::DebugHub,
    padmap: &mut Option<rust_dos::padmap::PadMapper>,
    osk: &mut rust_dos::config_ui::osk::Osk,
) {
    let_go(cpu, held, dbg, padmap, osk, true);
}

/// Whether `scancode` is one of the modifiers (Ctrl, Alt, Shift) a hotkey
/// was pressed with.
fn of_hotkey(scancode: Scancode, (ctrl, alt, shift): (bool, bool, bool)) -> bool {
    match scancode {
        Scancode::LCtrl | Scancode::RCtrl => ctrl,
        Scancode::LAlt | Scancode::RAlt => alt,
        Scancode::LShift | Scancode::RShift => shift,
        _ => false,
    }
}

/// As `release_hotkey_mods`, for modifiers held in the pause after
/// rewinding, which never reached the machine: they only leave `held`.
pub(crate) fn forget_hotkey_mods(
    held: &mut HashMap<Scancode, (u8, bool)>,
    mods: (bool, bool, bool),
) {
    held.retain(|&scancode, _| !of_hotkey(scancode, mods));
}

/// A hotkey that replaces the machine's state (rewind, a slot's load)
/// was pressed with these modifiers (Ctrl, Alt, Shift): they go up on
/// the machine, which got them as they went down, and leave `held`, so
/// that `match_host_input` doesn't press them again on the state that
/// comes in, which a game would take as its fire or jump key.
pub(crate) fn release_hotkey_mods(
    cpu: &mut Cpu,
    held: &mut HashMap<Scancode, (u8, bool)>,
    dbg: &mut crate::debug::DebugHub,
    mods: (bool, bool, bool),
) {
    let mods: Vec<Scancode> =
        held.keys().copied().filter(|&scancode| of_hotkey(scancode, mods)).collect();
    for scancode in mods {
        if let Some((scan, extended)) = held.remove(&scancode) {
            dbg.window_input(cpu, crate::debug::WindowInput::Key { scan, extended, down: false });
        }
    }
}

/// `release_input`, or with `keep_host` `match_host_input`.
fn let_go(
    cpu: &mut Cpu,
    held: &mut HashMap<Scancode, (u8, bool)>,
    dbg: &mut crate::debug::DebugHub,
    padmap: &mut Option<rust_dos::padmap::PadMapper>,
    osk: &mut rust_dos::config_ui::osk::Osk,
    keep_host: bool,
) {
    dbg.window_released(cpu);
    let kept: Vec<(Scancode, (u8, bool))> = if keep_host { held.drain().collect() } else { Vec::new() };
    held.clear();
    osk.forget_held();
    if let Some(mapper) = padmap {
        mapper.release(&mut cpu.bus);
    }
    // Shift, Ctrl and Alt too; the lock states stay.
    let keys: Vec<(u8, bool)> = kept.iter().map(|&(_, key)| key).collect();
    keyboard::release_all_but(&mut cpu.bus, &keys);
    for button in 0..3 {
        if cpu.bus.mouse.buttons & (1 << button) != 0 {
            cpu.bus.mouse.button_up(button);
        }
    }
    // A key the machine holds already stays down without a second make
    // code (`keyboard::key_event`).
    for (scancode, (scan, extended)) in kept {
        dbg.window_input(cpu, crate::debug::WindowInput::Key { scan, extended, down: true });
        held.insert(scancode, (scan, extended));
    }
}

/// The debug server's host keyboard (`/api/host/keys`): the key events
/// that take it from holding `held` to holding the keys named in `names`
/// (SDL's scan code names), for the window's event loop to take as a
/// player's. The keys let go come up first, then the others go down,
/// each with the modifiers held after it.
pub(crate) fn host_key_events(
    names: &[String],
    held: &mut Vec<Scancode>,
    window_id: u32,
) -> Result<Vec<sdl3::event::Event>, String> {
    let mut wanted = Vec::new();
    for name in names {
        let scancode = Scancode::from_name(name).ok_or_else(|| format!("unknown key '{name}'"))?;
        if !wanted.contains(&scancode) {
            wanted.push(scancode);
        }
    }
    let mods = |held: &[Scancode]| {
        held.iter().fold(Mod::NOMOD, |mods, scancode| {
            mods | match scancode {
                Scancode::LShift => Mod::LSHIFTMOD,
                Scancode::RShift => Mod::RSHIFTMOD,
                Scancode::LCtrl => Mod::LCTRLMOD,
                Scancode::RCtrl => Mod::RCTRLMOD,
                Scancode::LAlt => Mod::LALTMOD,
                Scancode::RAlt => Mod::RALTMOD,
                _ => Mod::NOMOD,
            }
        })
    };
    let keycode = |scancode| Keycode::from_scancode(scancode, sdl3::sys::keycode::SDL_Keymod(0), true);
    let mut events = Vec::new();
    for scancode in held.clone() {
        if !wanted.contains(&scancode) {
            held.retain(|&s| s != scancode);
            events.push(sdl3::event::Event::KeyUp {
                timestamp: 0,
                window_id,
                keycode: keycode(scancode),
                scancode: Some(scancode),
                keymod: mods(held),
                repeat: false,
                which: 0,
                raw: 0,
            });
        }
    }
    for scancode in wanted {
        if !held.contains(&scancode) {
            held.push(scancode);
            events.push(sdl3::event::Event::KeyDown {
                timestamp: 0,
                window_id,
                keycode: keycode(scancode),
                scancode: Some(scancode),
                keymod: mods(held),
                repeat: false,
                which: 0,
                raw: 0,
            });
        }
    }
    Ok(events)
}

/// Caps Lock and Num Lock as the host's keyboard has them.
pub(crate) fn sync_locks(cpu: &mut Cpu, mods: Mod) {
    // A booted system's BIOS keeps its own locks, from the keys.
    if cpu.bus.boot.is_some() {
        return;
    }
    let mut flags = cpu.bus.read_8(0x0417) & !0x60;
    if mods.contains(Mod::CAPSMOD) {
        flags |= 0x40;
    }
    if mods.contains(Mod::NUMMOD) {
        flags |= 0x20;
    }
    cpu.bus.write_8(0x0417, flags);
}

/// The keyboard layout the machine types in: the setting's, or the host
/// keyboard's for auto.
pub(crate) fn apply_keyboard_layout(cpu: &mut Cpu, setting: rust_dos::keylayout::LayoutSetting) {
    let layout = setting.layout(sdl_keys::detect_layout());
    if !std::ptr::eq(cpu.bus.kbd.layout, layout) {
        cpu.bus.log_string(&format!("[INPUT] Keyboard layout: {} ({})", layout.name, layout.code));
        cpu.bus.kbd.layout = layout;
    }
}

/// A game controller's sticks and buttons, as the game port takes them.
/// All of a controller's inputs, for a game's gamepad mapping (padmap.rs).
pub(crate) fn pad_snapshot(pad: &sdl3::gamepad::Gamepad) -> rust_dos::padmap::PadSnapshot {
    use sdl3::gamepad::{Axis, Button};
    let axis = |axis| pad.axis(axis) as f32 / 32767.0;
    // In the order of padmap::INPUTS, which names the face buttons by where
    // they are on a Super Nintendo's pad, as the libretro core's RetroPad
    // and DOS.YML do: B at the bottom, A on the right, X at the top, Y on
    // the left.
    let order = [
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
        Button::South,
        Button::East,
        Button::North,
        Button::West,
        Button::LeftShoulder,
        Button::RightShoulder,
    ];
    let mut buttons = order.iter().enumerate().filter(|(_, b)| pad.button(**b)).fold(0u32, |bits, (i, _)| bits | 1 << i);
    // L2 and R2 are axes here; L3, R3, Select and Start after them.
    for (i, button) in [(12, Button::LeftStick), (13, Button::RightStick), (14, Button::Back), (15, Button::Start)] {
        if pad.button(button) {
            buttons |= 1 << i;
        }
    }
    rust_dos::padmap::PadSnapshot {
        buttons,
        axes: [axis(Axis::LeftX), axis(Axis::LeftY), axis(Axis::RightX), axis(Axis::RightY)],
        triggers: [axis(Axis::TriggerLeft), axis(Axis::TriggerRight)],
    }
}

/// The controller as the game port's joystick, as the debug client's pad
/// plays it too (`PadSnapshot::joystick`).
pub(crate) fn pad_state(pad: &sdl3::gamepad::Gamepad) -> joystick::PadState {
    pad_snapshot(pad).joystick()
}

pub(crate) fn sdl_button_to_index(button: MouseButton) -> Option<usize> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Right => Some(1),
        MouseButton::Middle => Some(2),
        _ => None,
    }
}

/// What the mouse captured says, with how to let it go.
pub(crate) const CAPTURED: &str = "Mouse captured (Ctrl+Alt releases)";

/// The host's key as Ctrl+Alt sees it.
pub(crate) fn chord_key(scancode: Option<Scancode>) -> rust_dos::mouse_capture::ChordKey {
    use rust_dos::mouse_capture::ChordKey;
    match scancode {
        Some(Scancode::LCtrl) => ChordKey::LeftCtrl,
        Some(Scancode::RCtrl) => ChordKey::RightCtrl,
        Some(Scancode::LAlt) => ChordKey::LeftAlt,
        Some(Scancode::RAlt) => ChordKey::RightAlt,
        _ => ChordKey::Other,
    }
}

/// A gamepad that the debug server plugs in and presses (`/api/host/pad`):
/// an SDL virtual gamepad, which SDL reports as plugged in, so the front
/// end opens it on `GamepadAdded` and reads it as any other pad.
#[derive(Default)]
pub(crate) struct VirtualPad {
    /// The connection, which unplugs the pad when dropped, and the pad
    /// opened to set its inputs.
    pad: Option<(sdl3::joystick::VirtualJoystickConnection, sdl3::joystick::Joystick)>,
    /// `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS` as it was before the pad
    /// was plugged in, to put back when it is unplugged.
    background: Option<String>,
}

/// The hint that lets pads' input through while the program's windows
/// don't have the focus.
const BACKGROUND_EVENTS: &str = "SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS";

impl VirtualPad {
    /// Plug the pad in if it isn't, and hold the inputs whose
    /// `padmap::INPUTS` bits are set in `held`, letting go of the others.
    pub(crate) fn set(&mut self, sdl: &sdl3::Sdl, held: u32) -> Result<(), String> {
        use sdl3::gamepad::{Axis, Button};
        // The face buttons by their place, as `padmap::INPUTS` names
        // them: B at the bottom, A on the right, X at the top, Y on the
        // left.
        const BUTTONS: [(&str, Button); 14] = [
            ("up", Button::DPadUp),
            ("down", Button::DPadDown),
            ("left", Button::DPadLeft),
            ("right", Button::DPadRight),
            ("b", Button::South),
            ("a", Button::East),
            ("x", Button::North),
            ("y", Button::West),
            ("l", Button::LeftShoulder),
            ("r", Button::RightShoulder),
            ("l3", Button::LeftStick),
            ("r3", Button::RightStick),
            ("select", Button::Back),
            ("start", Button::Start),
        ];
        const AXES: [Axis; 6] = [
            Axis::LeftX,
            Axis::LeftY,
            Axis::RightX,
            Axis::RightY,
            Axis::TriggerLeft,
            Axis::TriggerRight,
        ];
        if self.pad.is_none() {
            let joysticks = sdl.joystick().map_err(|e| e.to_string())?;
            let desc = sdl3::joystick::VirtualJoystickDescription::new()
                .name("rust-dos virtual gamepad")
                .joystick_type(sdl3::joystick::JoystickType::Gamepad)
                .with_buttons(BUTTONS.map(|(_, b)| b))
                .with_axes(AXES);
            let connection = joysticks.attach_virtual_joystick(desc).map_err(|e| e.to_string())?;
            let pad = joysticks.open(connection.id()).map_err(|e| e.to_string())?;
            self.pad = Some((connection, pad));
            // SDL drops a pad's input while no window of the program has
            // the focus, and a debugged program's window seldom has it
            // (or is hidden), so the pad would press nothing. The hint
            // holds while the virtual pad is plugged in, for real pads too.
            self.background = sdl3::hint::get(BACKGROUND_EVENTS);
            sdl3::hint::set(BACKGROUND_EVENTS, "1");
        }
        let Some((_, pad)) = &self.pad else { unreachable!() };
        let on = |name: &str| held & rust_dos::padmap::input_bit(name).unwrap_or(0) != 0;
        let mask = BUTTONS.iter().fold(0u32, |mask, (_, b)| mask | (1 << b.to_ll().0));
        for (name, button) in BUTTONS {
            let index = virtual_button_index(mask, button.to_ll().0 as u32);
            pad.set_virtual_button(index, on(name)).map_err(|e| e.to_string())?;
        }
        // A stick pushed all the way, a trigger pulled all the way.
        let stick = |less: &str, more: &str| match (on(less), on(more)) {
            (true, false) => i16::MIN,
            (false, true) => i16::MAX,
            _ => 0,
        };
        let values = [
            stick("lstick_left", "lstick_right"),
            stick("lstick_up", "lstick_down"),
            stick("rstick_left", "rstick_right"),
            stick("rstick_up", "rstick_down"),
            if on("l2") { i16::MAX } else { i16::MIN },
            if on("r2") { i16::MAX } else { i16::MIN },
        ];
        for (axis, value) in AXES.iter().zip(values) {
            pad.set_virtual_axis(axis.to_ll().0 as u32, value).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Unplug the pad.
    pub(crate) fn unplug(&mut self) {
        if self.pad.take().is_some() {
            sdl3::hint::set(BACKGROUND_EVENTS, self.background.take().as_deref().unwrap_or("0"));
        }
    }

    /// The plugged-in pad's joystick ID, which its `GamepadAdded` names.
    pub(crate) fn id(&self) -> Option<sdl3::joystick::JoystickId> {
        self.pad.as_ref().map(|(connection, _)| connection.id())
    }
}

/// The joystick button that a virtual gamepad with the buttons in `mask`
/// (bits by `SDL_GamepadButton`) has for the gamepad button `button`. SDL
/// numbers a virtual gamepad's joystick buttons in the order of the
/// mask's set bits (`VIRTUAL_JoystickGetGamepadMapping`), so a button
/// left out of the mask, as Guide is here, moves those after it down one.
fn virtual_button_index(mask: u32, button: u32) -> u32 {
    (mask & ((1 << button) - 1)).count_ones()
}

#[cfg(test)]
mod tests {
    use super::virtual_button_index;
    use super::*;

    /// Whether the machine holds the key, as `KeyboardState::held_keys`
    /// numbers them.
    fn holds(cpu: &Cpu, scan: u8, extended: bool) -> bool {
        let id = scan as usize | (extended as usize) << 8;
        cpu.bus.kbd.held_keys()[id / 64] & 1 << (id % 64) != 0
    }

    /// With Num Lock off, the keypad's 0 is Ins, which saves a state on
    /// the States page, and the rest are the keys printed under the
    /// digits; with it on, they type digits through text input, so they
    /// are none of the window's keys. A player found the keypad's Ins
    /// did nothing in the window when ui_key knew only the Insert key.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_keypad_without_num_lock_is_the_window_s_editing_keys() {
        let off = Mod::NOMOD;
        let pairs = [
            (Keycode::Kp0, UiKey::Insert),
            (Keycode::KpPeriod, UiKey::Delete),
            (Keycode::Kp1, UiKey::End),
            (Keycode::Kp2, UiKey::Down),
            (Keycode::Kp3, UiKey::PageDown),
            (Keycode::Kp4, UiKey::Left),
            (Keycode::Kp6, UiKey::Right),
            (Keycode::Kp7, UiKey::Home),
            (Keycode::Kp8, UiKey::Up),
            (Keycode::Kp9, UiKey::PageUp),
            (Keycode::KpEnter, UiKey::Enter),
        ];
        for (key, ui) in pairs {
            assert_eq!(ui_key(key, off), Some(ui), "{key:?} with Num Lock off");
        }
        for (key, _) in pairs.iter().filter(|(k, _)| *k != Keycode::KpEnter) {
            assert_eq!(ui_key(*key, Mod::NUMMOD), None, "{key:?} types a digit with Num Lock on");
        }
        assert_eq!(ui_key(Keycode::Kp5, off), None);
        assert_eq!(ui_key(Keycode::Insert, Mod::NUMMOD), Some(UiKey::Insert));
    }

    /// A Mac's keypad types its digits through text input whatever SDL's
    /// Num Lock flag says, so none of its keys may also move or edit in
    /// the window: typing 4 would move the cursor left as well.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_s_keypad_only_types() {
        for key in [Keycode::Kp0, Keycode::Kp4, Keycode::Kp8, Keycode::KpPeriod] {
            assert_eq!(ui_key(key, Mod::NOMOD), None, "{key:?}");
            assert_eq!(ui_key(key, Mod::LCTRLMOD), None, "Ctrl+{key:?}");
        }
        assert_eq!(ui_key(Keycode::KpEnter, Mod::NOMOD), Some(UiKey::Enter));
    }

    /// Ctrl with Left and Right, or with Page Up and Down, changes the
    /// page, from the keypad too; without Ctrl, Left and Right change the
    /// value selected and Page Up and Down scroll, as before.
    #[test]
    fn ctrl_with_the_arrows_or_page_keys_changes_the_page() {
        let ctrl = Mod::LCTRLMOD;
        assert_eq!(ui_key(Keycode::Left, ctrl), Some(UiKey::PrevPage));
        assert_eq!(ui_key(Keycode::PageUp, Mod::RCTRLMOD), Some(UiKey::PrevPage));
        assert_eq!(ui_key(Keycode::Right, ctrl), Some(UiKey::NextPage));
        assert_eq!(ui_key(Keycode::PageDown, ctrl), Some(UiKey::NextPage));
        if !cfg!(target_os = "macos") {
            assert_eq!(ui_key(Keycode::Kp4, ctrl), Some(UiKey::PrevPage));
            assert_eq!(ui_key(Keycode::Kp3, ctrl), Some(UiKey::NextPage));
        }
        assert_eq!(ui_key(Keycode::Left, Mod::NOMOD), Some(UiKey::Left));
        assert_eq!(ui_key(Keycode::PageDown, Mod::NOMOD), Some(UiKey::PageDown));
        // Ctrl+Alt+Page Up is the fullscreen hotkey's.
        assert_eq!(ui_key(Keycode::PageUp, ctrl | Mod::LALTMOD), Some(UiKey::PageUp));
        assert_eq!(ui_key(Keycode::Tab, Mod::LSHIFTMOD), Some(UiKey::BackTab));
    }

    /// Rewinding loads a state saved while the player held Right, after
    /// they let go of it and pressed Left: the machine must hold Left
    /// alone, or the game walks on to the right, as Prehistorik's hero
    /// did after a rewind.
    #[test]
    fn after_a_state_replaced_the_machine_it_holds_the_keys_the_host_holds() {
        const RIGHT: (u8, bool) = (0x4D, true);
        const LEFT: (u8, bool) = (0x4B, true);
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut dbg = crate::debug::DebugHub::disabled();
        let mut osk = rust_dos::config_ui::osk::Osk::default();
        let mut padmap = None;
        let mut held = HashMap::new();
        keyboard::key_event(&mut cpu.bus, RIGHT.0, RIGHT.1, true, None);
        let state = rust_dos::savestate::machine::save(&cpu);
        keyboard::key_event(&mut cpu.bus, RIGHT.0, RIGHT.1, false, None);
        keyboard::key_event(&mut cpu.bus, LEFT.0, LEFT.1, true, None);
        held.insert(Scancode::Left, LEFT);
        rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
        assert!(holds(&cpu, RIGHT.0, RIGHT.1) && !holds(&cpu, LEFT.0, LEFT.1), "the state's keys");
        match_host_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
        assert!(!holds(&cpu, RIGHT.0, RIGHT.1), "Right, let go on the host, went up");
        assert!(holds(&cpu, LEFT.0, LEFT.1), "Left, held on the host, went down again");
        assert_eq!(held.get(&Scancode::Left), Some(&LEFT), "Left's key-up still reaches the machine");
    }

    /// Alt+F11 rewinds with Alt still held as F11 comes up: Alt went to
    /// the machine as it went down, and must not go down again on the
    /// rewound machine, where Alt is many a game's fire or jump key.
    #[test]
    fn a_hotkey_s_modifier_is_not_pressed_on_the_restored_machine() {
        const ALT: (u8, bool) = (0x38, false);
        const RIGHT: (u8, bool) = (0x4D, true);
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut dbg = crate::debug::DebugHub::disabled();
        let mut osk = rust_dos::config_ui::osk::Osk::default();
        let mut padmap = None;
        let mut held = HashMap::new();
        let state = rust_dos::savestate::machine::save(&cpu);
        keyboard::key_event(&mut cpu.bus, RIGHT.0, RIGHT.1, true, None);
        held.insert(Scancode::Right, RIGHT);
        keyboard::key_event(&mut cpu.bus, ALT.0, ALT.1, true, None);
        held.insert(Scancode::LAlt, ALT);
        release_hotkey_mods(&mut cpu, &mut held, &mut dbg, (false, true, false));
        assert!(!holds(&cpu, ALT.0, ALT.1), "Alt went up as rewinding started");
        rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
        match_host_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
        assert!(!holds(&cpu, ALT.0, ALT.1), "Alt wasn't pressed again");
        assert!(holds(&cpu, RIGHT.0, RIGHT.1), "Right, still held, was");
        assert!(!held.contains_key(&Scancode::LAlt), "Alt's key-up goes nowhere");
    }

    /// `/api/host/keys` goes from the keys held to those named: the keys
    /// let go come up before the others go down, each with the modifiers
    /// held after it, so Alt+F11 reaches the hotkeys as Alt+F11.
    #[test]
    fn host_keys_come_up_then_go_down_with_their_modifiers() {
        use sdl3::event::Event;
        use sdl3::keyboard::{Mod, Scancode};
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let mut held = Vec::new();
        let events = super::host_key_events(&names(&["Right", "Left Alt", "F11"]), &mut held, 1).unwrap();
        let downs: Vec<_> = events
            .iter()
            .map(|e| match e {
                Event::KeyDown { scancode: Some(s), keymod, .. } => (*s, *keymod),
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(
            downs,
            [(Scancode::Right, Mod::NOMOD), (Scancode::LAlt, Mod::LALTMOD), (Scancode::F11, Mod::LALTMOD)]
        );
        let events = super::host_key_events(&names(&["F11"]), &mut held, 1).unwrap();
        let ups: Vec<_> = events
            .iter()
            .map(|e| match e {
                Event::KeyUp { scancode: Some(s), keymod, .. } => (*s, *keymod),
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(ups, [(Scancode::Right, Mod::LALTMOD), (Scancode::LAlt, Mod::NOMOD)]);
        assert_eq!(held, [Scancode::F11]);
        assert!(super::host_key_events(&names(&["Nonesuch"]), &mut held, 1).is_err());
        assert_eq!(held, [Scancode::F11], "a bad name changes nothing");
    }

    #[test]
    fn virtual_buttons_number_the_mask_bits() {
        // South to Back (0 to 4) and Start to D-pad right (6 to 14):
        // Guide (5) is left out.
        let mask = 0b111_1111_1101_1111;
        assert_eq!(virtual_button_index(mask, 0), 0);
        assert_eq!(virtual_button_index(mask, 4), 4);
        assert_eq!(virtual_button_index(mask, 6), 5);
        assert_eq!(virtual_button_index(mask, 14), 13);
    }
}
