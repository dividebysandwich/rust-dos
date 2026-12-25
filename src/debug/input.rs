//! Remote input: expanding events into key strokes and feeding them.

use std::time::{Duration, Instant};

use serde_json::json;

use super::journal::{Kind, OpState};
use super::keys::{self, PcKey};
use super::{
    Coords, DEFAULT_HOLD_MS, DEFAULT_SETTLE_MS, DebugHub, HostKeysRequest, HostPadRequest, InputEvent, KeyAction,
    LowInput, MouseAction, Reply, UiInput,
};
use crate::config_ui::UiKey;
use crate::cpu::Cpu;
use crate::keyboard;
use crate::video;
use rust_dos::keylayout::Layout;

/// F12 in the key table: its make code.
const F12_SCAN: u8 = 0x58;
const S_SCAN: u8 = 0x1F;

fn modifier_key(name: &str) -> Result<PcKey, String> {
    match keys::lookup(name) {
        Some(k) if k.modifier != 0 => Ok(k),
        _ => Err(format!("unknown modifier '{}' (use shift, ctrl, alt)", name)),
    }
}

/// Compute the ASCII byte a key produces under the given BDA modifier bits.
fn ascii_for(key: PcKey, mods: u8) -> u8 {
    if mods & keys::MOD_ALT != 0 {
        return 0;
    }
    if mods & keys::MOD_CTRL != 0 {
        return if key.ascii.is_ascii_alphabetic() { key.ascii & 0x1F } else { key.ascii };
    }
    if mods & (keys::MOD_LSHIFT | keys::MOD_RSHIFT) != 0 { key.shifted } else { key.ascii }
}

/// The keys that type `c` in `layout` (`keyboard::keys_for_char`), as
/// queued input.
pub(crate) fn keys_for_char(c: char, layout: &Layout, out: &mut Vec<LowInput>) -> Result<(), String> {
    let mut typed = Vec::new();
    keyboard::keys_for_char(c, layout, &mut typed)?;
    out.extend(typed.into_iter().map(|t| match t {
        keyboard::TypeStep::Down { key, ascii } => LowInput::KeyDown { key, ascii },
        keyboard::TypeStep::Up { key } => LowInput::KeyUp { key },
        keyboard::TypeStep::Char(byte) => LowInput::Char(byte),
    }));
    Ok(())
}

pub(super) fn expand_input(ev: &InputEvent, layout: &Layout, out: &mut Vec<LowInput>) -> Result<(), String> {
    match ev {
        InputEvent::Key { key, scancode, ascii, action, mods, hold_ms, extended } => {
            let mod_keys = mods.iter().map(|m| modifier_key(m)).collect::<Result<Vec<_>, _>>()?;
            let mod_bits = mod_keys.iter().fold(0u8, |a, k| a | k.modifier);
            let pc = match (key, scancode) {
                (Some(name), _) => keys::lookup(name).ok_or_else(|| {
                    format!("unknown key '{}'; valid keys: {}", name, keys::names().join(", "))
                })?,
                (None, Some(sc)) => PcKey {
                    scan: *sc,
                    ascii: ascii.unwrap_or(0),
                    shifted: ascii.unwrap_or(0),
                    modifier: 0,
                    extended: *extended,
                },
                (None, None) => return Err("key event needs 'key' or 'scancode'".into()),
            };
            let ch = match ascii {
                Some(a) if key.is_some() => *a,
                _ => ascii_for(pc, mod_bits),
            };
            if matches!(action, KeyAction::Press | KeyAction::Down) {
                for m in &mod_keys {
                    out.push(LowInput::KeyDown { key: *m, ascii: 0 });
                }
                out.push(LowInput::KeyDown { key: pc, ascii: ch });
            }
            if *action == KeyAction::Press {
                out.push(LowInput::Wait(Duration::from_millis(hold_ms.unwrap_or(DEFAULT_HOLD_MS))));
            }
            if matches!(action, KeyAction::Press | KeyAction::Up) {
                out.push(LowInput::KeyUp { key: pc });
                for m in mod_keys.iter().rev() {
                    out.push(LowInput::KeyUp { key: *m });
                }
            }
        }
        InputEvent::Type { text, delay_ms } => {
            for c in text.chars() {
                keys_for_char(c, layout, out)?;
                if let Some(d) = delay_ms.filter(|d| *d > 0) {
                    out.push(LowInput::Wait(Duration::from_millis(d)));
                }
            }
        }
        InputEvent::Mouse { action, x, y, dx, dy, button, coords, hold_ms, settle_ms } => {
            match (x, y) {
                (Some(x), Some(y)) => out.push(LowInput::MouseTo { x: *x, y: *y, coords: *coords }),
                (None, None) => {}
                _ => return Err("mouse event needs both x and y".into()),
            }
            if dx.is_some() || dy.is_some() {
                out.push(LowInput::MouseRel { dx: dx.unwrap_or(0.0), dy: dy.unwrap_or(0.0) });
            }
            // A press after a move waits for the program to see the
            // pointer there, frames later, as a real mouse's does.
            let moved = x.is_some() || dx.is_some() || dy.is_some();
            let settle = settle_ms.unwrap_or(DEFAULT_SETTLE_MS);
            if moved && settle > 0 && matches!(action, MouseAction::Down | MouseAction::Click) {
                out.push(LowInput::Wait(Duration::from_millis(settle)));
            }
            let idx = match button.as_deref().unwrap_or("left") {
                "left" | "l" | "0" => 0,
                "right" | "r" | "1" => 1,
                "middle" | "m" | "2" => 2,
                b => return Err(format!("unknown mouse button '{}'", b)),
            };
            match action {
                MouseAction::Move => {}
                MouseAction::Down => out.push(LowInput::Button { idx, down: true }),
                MouseAction::Up => out.push(LowInput::Button { idx, down: false }),
                MouseAction::Click => {
                    out.push(LowInput::Button { idx, down: true });
                    out.push(LowInput::Wait(Duration::from_millis(hold_ms.unwrap_or(DEFAULT_HOLD_MS))));
                    out.push(LowInput::Button { idx, down: false });
                }
            }
        }
        InputEvent::Pad { inputs, action, hold_ms } => {
            let bits = inputs.iter().try_fold(0u32, |bits, name| {
                let bit = rust_dos::padmap::input_bit(name).ok_or_else(|| {
                    let valid = rust_dos::padmap::INPUTS.join(", ");
                    format!("unknown pad input '{}'; valid inputs: {}", name, valid)
                })?;
                Ok::<u32, String>(bits | bit)
            })?;
            if matches!(action, KeyAction::Press | KeyAction::Down) {
                out.push(LowInput::Pad { inputs: bits, down: true });
            }
            if *action == KeyAction::Press {
                out.push(LowInput::Wait(Duration::from_millis(hold_ms.unwrap_or(DEFAULT_HOLD_MS))));
            }
            if matches!(action, KeyAction::Press | KeyAction::Up) {
                out.push(LowInput::Pad { inputs: bits, down: false });
            }
        }
        InputEvent::Wait { ms } => out.push(LowInput::Wait(Duration::from_millis(*ms))),
        InputEvent::Swap { drive } => {
            let drive = match drive {
                Some(name) => Some(
                    crate::mount::parse_drive_name(name)
                        .ok_or_else(|| format!("'{name}' isn't a drive letter or number"))?,
                ),
                None => None,
            };
            out.push(LowInput::Swap { drive });
        }
        InputEvent::NextDisc => out.push(LowInput::NextDisc),
        InputEvent::WaitAddress { .. }
        | InputEvent::WaitText { .. }
        | InputEvent::WaitMode { .. }
        | InputEvent::WaitFrame { .. }
        | InputEvent::WaitPoll { .. } => {
            if let Some(until) = super::wait::Until::of(ev)? {
                out.push(LowInput::Until(Box::new(until)));
            }
        }
    }
    Ok(())
}

/// The queued input for a request's or a script's events, each wait told
/// its event's index; or the index of the event that is wrong, and why.
pub(super) fn expand_events(
    events: &[InputEvent],
    layout: &Layout,
) -> Result<Vec<LowInput>, (usize, String)> {
    let mut low = Vec::new();
    for (i, ev) in events.iter().enumerate() {
        let from = low.len();
        expand_input(ev, layout, &mut low).map_err(|e| (i, e))?;
        for item in &mut low[from..] {
            if let LowInput::Until(until) = item {
                until.step = i;
            }
        }
    }
    Ok(low)
}

impl DebugHub {
    /// Deliver queued input, in deterministic mode: the front end calls
    /// this at fixed points in emulated time.
    pub fn feed_input(&mut self, cpu: &mut Cpu) {
        self.process_input(cpu);
    }

    /// Deterministic mode: run a millisecond of emulated time at a time up
    /// to `end`, a pause, the program's exit, or the time a client asked
    /// to stop at. That time is checked before `end`, so that a frame
    /// ending at it pauses there. `at_ms` runs at every whole millisecond
    /// reached; at a tick it delivers the input.
    pub fn run_deterministic(
        &mut self,
        cpu: &mut Cpu,
        mode: &mut rust_dos::deterministic::Deterministic,
        hot: bool,
        end: u64,
        mut at_ms: impl FnMut(&mut Cpu, &mut DebugHub, rust_dos::deterministic::Boundary),
    ) {
        while !self.paused && !self.time_stop(cpu) && cpu.bus.clock.icount < end {
            // A `wait_address` started at an input point is looked for
            // from the next instruction on.
            let hot = hot || self.wants_address();
            let (reason, reached) = mode.step(cpu, self, hot, end);
            if let Some(boundary) = reached {
                // Program starts and ends are told at the millisecond, so
                // that the journal doesn't depend on the host's frames.
                if self.shared.is_some() {
                    self.tell_programs(cpu);
                }
                at_ms(cpu, self, boundary);
                // The frontend applies what CONFIG -SET asks for after the
                // frame, so the frame ends at the millisecond after it
                // asked: the settings come in, and the batch file goes on,
                // at the same emulated time whatever the host's frames.
                if rust_dos::shell::settings_asked(cpu) {
                    break;
                }
            }
            if matches!(reason, crate::exec::StopReason::Paused | crate::exec::StopReason::Exit | crate::exec::StopReason::Hook) {
                break;
            }
        }
    }

    // ----- input ------------------------------------------------------------

    pub(super) fn process_input(&mut self, cpu: &mut Cpu) {
        let now = Instant::now();
        let now_ns = cpu.bus.clock.now_ns();
        self.record_point(now_ns);
        if let Some(t) = self.input_wait_until {
            if now < t {
                return;
            }
            self.input_wait_until = None;
        }
        // Emulated time stands still while the settings window pauses the
        // machine: a wait in emulated time would never end.
        if self.divert {
            self.input_wait_ns = None;
        }
        if let Some(t) = self.input_wait_ns {
            if now_ns < t {
                return;
            }
            self.input_wait_ns = None;
        }
        // A wait for an event holds the input after it, the settings
        // window's too.
        if self.event_wait_pending() && (self.divert || !self.wait_over(cpu, now_ns)) {
            return;
        }
        while let Some(front) = self.input.front() {
            // The window's input, recorded: it goes in as a script's does.
            if let LowInput::Window(input) = *front {
                let low = self.window_front(input, now_ns);
                *self.input.front_mut().unwrap() = low;
            }
            let ev = self.input.front().unwrap();
            match ev {
                LowInput::KeyDown { .. } | LowInput::KeyUp { .. } => {
                    // Let the program catch up with the keyboard controller's
                    // queue before adding more, but don't stall forever on
                    // programs that never read the port. The settings window
                    // takes keys at once.
                    if !self.divert && cpu.bus.kbc.pending() > 0 && self.key_stall_frames < 2 {
                        self.key_stall_frames += 1;
                        return;
                    }
                    self.key_stall_frames = 0;
                    match self.input.pop_front().unwrap() {
                        LowInput::KeyDown { key, ascii } => self.key_down(cpu, key, ascii),
                        LowInput::KeyUp { key } => self.key_up(cpu, key),
                        _ => unreachable!(),
                    }
                    self.front_delivered(now_ns);
                    // One scan code per frame.
                    return;
                }
                // A wait counts from the start of the millisecond, so that
                // a wait of whole input points ends at an input point
                // however far into its millisecond the last instruction
                // went.
                LowInput::Wait(d) if self.deterministic.is_some() && !self.divert => {
                    let ms = now_ns / 1_000_000 + d.as_millis() as u64;
                    self.input_wait_ns = Some(ms * 1_000_000);
                    self.input.pop_front();
                    return;
                }
                LowInput::Wait(d) => {
                    self.input_wait_until = Some(now + *d);
                    self.input.pop_front();
                    return;
                }
                // Not while the settings window has the machine stopped.
                LowInput::Until(_) if self.divert => return,
                LowInput::Until(_) => {
                    let Some(LowInput::Until(until)) = self.input.pop_front() else {
                        unreachable!()
                    };
                    self.start_wait(cpu, *until, now_ns);
                    // Text or a picture may be there already.
                    if !self.wait_over(cpu, now_ns) {
                        return;
                    }
                    continue;
                }
                _ => {}
            }
            match self.input.pop_front().unwrap() {
                // Typed as Alt and the keypad type it: a keystroke with no
                // scan code.
                LowInput::Char(byte) if !self.divert => {
                    keyboard::queue_typed_keystroke(cpu, byte as u16);
                }
                LowInput::Char(_) => {}
                LowInput::MouseTo { x, y, coords: Coords::Screen } if self.divert => self.ui_pointer = (x, y),
                LowInput::Button { idx: 0, down: true } if self.divert => {
                    self.ui_input.push(UiInput::Click(self.ui_pointer.0, self.ui_pointer.1));
                }
                LowInput::MouseTo { .. } | LowInput::MouseRel { .. } | LowInput::Button { .. } if self.divert => {}
                LowInput::MouseTo { x, y, coords } => {
                    let (vx, vy) = match coords {
                        Coords::Virtual => (x, y),
                        Coords::Screen => video::overlay::screen_to_mouse(&cpu.bus, (x, y)),
                    };
                    cpu.bus.mouse.set_position(vx, vy);
                }
                // As a captured mouse moves: all of the motion counts, at
                // the edges of the cursor's window too.
                LowInput::MouseRel { dx, dy } => cpu.bus.mouse.move_by(dx, dy),
                LowInput::Button { idx, down } => {
                    if down {
                        cpu.bus.mouse.button_down(idx);
                    } else {
                        cpu.bus.mouse.button_up(idx);
                    }
                }
                // The front end reads it as the first pad each frame.
                LowInput::Pad { inputs, down } => {
                    let held = self.remote_pad.get_or_insert(0);
                    if down {
                        *held |= inputs;
                    } else {
                        *held &= !inputs;
                    }
                }
                // As Ctrl+F4 does, the settings window open or not.
                LowInput::Swap { drive } => {
                    let messages = cpu.bus.swap_images_in(drive);
                    for message in &messages {
                        cpu.bus.log_string(&format!("[DEBUG] {}", message));
                    }
                    let drive = drive.map(crate::disk::drive_key);
                    let fields = json!({"messages": messages, "drive": drive});
                    // Caused by the batch it came in, as a wait_met entry
                    // is: the swap is off the queue, so the next end is
                    // its batch's.
                    let cause = self.queued_request();
                    self.append(cpu, Kind::ImagesSwapped, cause, fields);
                }
                LowInput::NextDisc => self.next_disc = true,
                LowInput::End { req } => {
                    self.append_then(cpu, Kind::InputDelivered, Some(req), json!({}), |j, seq| {
                        j.end_op(req, OpState::Done, Some(seq));
                    });
                }
                LowInput::ScriptEnd => {
                    let message =
                        format!("[INPUT] The input script ended at {} ms", now_ns / 1_000_000);
                    cpu.bus.log_string(&message);
                    eprintln!("{}", message);
                }
                _ => unreachable!(),
            }
            self.front_delivered(now_ns);
        }
    }

    /// A remote key press: to the settings window while it is open, else
    /// to the machine. Ctrl+F12 toggles the window, as on the keyboard.
    pub(super) fn key_down(&mut self, cpu: &mut Cpu, key: PcKey, ascii: u8) {
        self.remote_mods |= key.modifier;
        let shift = self.remote_mods & (keys::MOD_LSHIFT | keys::MOD_RSHIFT) != 0;
        let ctrl = self.remote_mods & (keys::MOD_CTRL | keys::MOD_ALT) == keys::MOD_CTRL;
        if key.scan == F12_SCAN && ctrl {
            self.hotkey = true;
        } else if key.scan == S_SCAN && ctrl && shift && !self.divert {
            self.sound_viz_key = true;
        } else if self.divert {
            let window = ui_key(key, ascii, self.remote_mods);
            self.ui_input.push(UiInput::Key { window, scan: key.scan, extended: key.extended });
        } else {
            keyboard::apply_key(&mut cpu.bus, key, ascii, true);
            if !self.remote_held.iter().any(|k| same_key(k, &key)) {
                self.remote_held.push(key);
            }
        }
    }

    /// A remote key release. Only keys the machine saw go down come up.
    fn key_up(&mut self, cpu: &mut Cpu, key: PcKey) {
        self.remote_mods &= !key.modifier;
        if let Some(i) = self.remote_held.iter().position(|k| same_key(k, &key)) {
            self.remote_held.remove(i);
            keyboard::apply_key(&mut cpu.bus, key, 0, false);
        }
    }

    /// The debug client's gamepad as a front end reads a host's, once the
    /// client has sent pad input: the front end plays it as the first pad.
    /// A stick direction held pushes that stick all the way.
    pub fn remote_pad(&self) -> Option<rust_dos::padmap::PadSnapshot> {
        let held = self.remote_pad?;
        let on = |name: &str| held & rust_dos::padmap::input_bit(name).unwrap_or(0) != 0;
        let axis = |minus: &str, plus: &str| on(plus) as i32 as f32 - on(minus) as i32 as f32;
        Some(rust_dos::padmap::PadSnapshot {
            buttons: held & 0xFFFF,
            axes: [
                axis("lstick_left", "lstick_right"),
                axis("lstick_up", "lstick_down"),
                axis("rstick_left", "rstick_right"),
                axis("rstick_up", "rstick_down"),
            ],
            triggers: [0.0; 2],
        })
    }

    /// Release the keys the remote client holds on the machine, as the
    /// settings window opens and takes the keyboard.
    pub fn release_keys(&mut self, cpu: &mut Cpu) {
        for key in std::mem::take(&mut self.remote_held) {
            keyboard::apply_key(&mut cpu.bus, key, 0, false);
        }
    }

    /// Remote input for the settings window since the last call.
    pub fn take_ui_input(&mut self) -> Vec<UiInput> {
        std::mem::take(&mut self.ui_input)
    }

    /// The next change to the virtual host gamepad (`/api/host/pad`), for
    /// the front end to carry out and answer with `host_pad_done`.
    pub fn next_host_pad_request(&mut self) -> Option<HostPadRequest> {
        (!self.host_pad_requests.is_empty()).then(|| self.host_pad_requests.remove(0))
    }

    /// The front end carried out `request`, or `result` says why it
    /// couldn't.
    pub fn host_pad_done(&mut self, request: HostPadRequest, result: Result<(), String>) {
        let reply = match result {
            Ok(()) => Reply::Json(json!({
                "ok": true,
                "plugged_in": request.held.is_some(),
                "held": request.held.map_or_else(Vec::new, rust_dos::padmap::input_names),
            })),
            Err(e) => Reply::Error(500, format!("the virtual gamepad: {e}")),
        };
        self.answer(&request.ctx, request.reply, reply);
    }

    /// The next keys for the host's keyboard to hold (`/api/host/keys`),
    /// for the front end to carry out and answer with `host_keys_done`.
    pub fn next_host_keys_request(&mut self) -> Option<HostKeysRequest> {
        (!self.host_keys_requests.is_empty()).then(|| self.host_keys_requests.remove(0))
    }

    /// The front end took `request`'s keys, or `result` says why it
    /// couldn't.
    pub fn host_keys_done(&mut self, request: HostKeysRequest, result: Result<(), String>) {
        let reply = match result {
            Ok(()) => Reply::Json(json!({"ok": true, "held": request.held})),
            Err(e) => Reply::Error(400, e),
        };
        self.answer(&request.ctx, request.reply, reply);
    }

    /// Whether a remote Ctrl+F12 came in since the last call.
    pub fn take_hotkey(&mut self) -> bool {
        std::mem::take(&mut self.hotkey)
    }

    /// Whether a remote player asked for the next disc since the last call.
    pub fn take_next_disc(&mut self) -> bool {
        std::mem::take(&mut self.next_disc)
    }

    /// Whether a remote Ctrl+Shift+S came in since the last call.
    pub fn take_sound_viz_key(&mut self) -> bool {
        std::mem::take(&mut self.sound_viz_key)
    }

    /// Whether reboot_shell closed the program since the last call. The
    /// front end then stops its pad mapper, autoinput and game, as the
    /// settings window's close does.
    pub fn take_closed_program(&mut self) -> bool {
        std::mem::take(&mut self.closed_program)
    }
}

fn same_key(a: &PcKey, b: &PcKey) -> bool {
    (a.scan, a.extended) == (b.scan, b.extended)
}

/// What a remote key does in the settings window: `ascii` is the character
/// it types under the modifiers `mods`.
fn ui_key(key: PcKey, ascii: u8, mods: u8) -> Option<UiKey> {
    use UiKey::*;
    let shift = mods & (keys::MOD_LSHIFT | keys::MOD_RSHIFT) != 0;
    let ctrl = mods & keys::MOD_CTRL != 0;
    Some(match key.scan {
        _ if key.modifier != 0 => return None,
        0x4B | 0x49 if ctrl => PrevPage,
        0x4D | 0x51 if ctrl => NextPage,
        0x48 => Up,
        0x50 => Down,
        0x4B => Left,
        0x4D => Right,
        0x49 => PageUp,
        0x51 => PageDown,
        0x47 => Home,
        0x4F => End,
        0x1C => Enter,
        0x01 => Esc,
        0x0F if shift => BackTab,
        0x0F => Tab,
        0x0E => Backspace,
        0x53 => Delete,
        0x52 => Insert,
        0x3B if !ctrl => Help,
        0x3C => Save,
        0x44 => F10,
        0x1F if ctrl => Save,
        _ if (0x20..0x7F).contains(&ascii) => Char(ascii as char),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The queued input for one mouse event.
    fn low(event: serde_json::Value) -> Vec<LowInput> {
        let ev: InputEvent = serde_json::from_value(event).unwrap();
        let mut out = Vec::new();
        expand_input(&ev, Layout::us(), &mut out).unwrap();
        out
    }

    fn waits(low: &[LowInput]) -> Vec<u64> {
        low.iter()
            .filter_map(|l| match l {
                LowInput::Wait(d) => Some(d.as_millis() as u64),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_click_that_moves_lets_the_pointer_rest_before_the_press() {
        let click = low(json!({"type": "mouse", "action": "click", "x": 10, "y": 20}));
        assert!(matches!(click[0], LowInput::MouseTo { x: 10, y: 20, .. }));
        assert!(matches!(click[1], LowInput::Wait(_)));
        assert!(matches!(click[2], LowInput::Button { idx: 0, down: true }));
        assert_eq!(waits(&click), [DEFAULT_SETTLE_MS, DEFAULT_HOLD_MS]);
        let down = low(json!({"type": "mouse", "action": "down", "dx": 2.0, "settle_ms": 30}));
        assert_eq!(waits(&down), [30]);
        // Pressed at once: with settle_ms 0, and where the event doesn't
        // move the pointer.
        let at_once =
            low(json!({"type": "mouse", "action": "click", "x": 1, "y": 2, "settle_ms": 0}));
        assert_eq!(waits(&at_once), [DEFAULT_HOLD_MS]);
        assert!(matches!(at_once[1], LowInput::Button { idx: 0, down: true }));
        assert_eq!(waits(&low(json!({"type": "mouse", "action": "click"}))), [DEFAULT_HOLD_MS]);
        assert!(waits(&low(json!({"type": "mouse", "action": "up", "x": 1, "y": 2}))).is_empty());
    }
}
