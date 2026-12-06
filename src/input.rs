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
pub(crate) fn ui_key(keycode: Keycode, keymod: Mod) -> Option<UiKey> {
    let shift = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) && !keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
    Some(match keycode {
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
    dbg.window_released(cpu);
    held.clear();
    osk.forget_held();
    if let Some(mapper) = padmap {
        mapper.release(&mut cpu.bus);
    }
    // Shift, Ctrl and Alt too; the lock states stay.
    keyboard::release_all(&mut cpu.bus);
    for button in 0..3 {
        if cpu.bus.mouse.buttons & (1 << button) != 0 {
            cpu.bus.mouse.button_up(button);
        }
    }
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
