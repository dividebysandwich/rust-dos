//! Reading the emulated devices for DirectInput, where USER32 reads them
//! for its messages, so that both see every key and every move.
//!
//! USER32's `input::poll`, which runs when time passes and when the
//! program looks at its messages, finds the keys that went down and up
//! on the 8042 keyboard and hands each to `key`. When time passes,
//! `poll` then reads the mouse (all its motion, which MouseState counts
//! whatever its cursor's range, and how often each button went down and
//! up) and the game port's joysticks. The changes become each acquired
//! device's state and buffered data, and set its event.
//!
//! A device acquired in the foreground loses acquisition when its window
//! is no longer the foreground window. While a device has the mouse
//! exclusively, USER32 gets no mouse messages and its cursor stays where
//! it is (`mouse_taken`), as on Windows; the keyboard's messages go on
//! whatever DirectInput has.

use super::device::DISCL_FOREGROUND;
use super::objects::{self, JOYSTICK, KEYBOARD, MOUSE};
use super::state;
use crate::cpu::Cpu;

/// The mouse as DirectInput last read it: all its motion, and how often
/// each button went down and up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MouseSeen {
    pub started: bool,
    pub motion: (i32, i32),
    pub presses: [u16; 3],
    pub releases: [u16; 3],
    pub buttons: u8,
}

/// The milliseconds since Windows started, as GetTickCount counts them
/// (`idle::windows_millis`), which the devices' data carry: the DirectX
/// SDK's DirectInput guide ("Time Stamps and Sequence Numbers") says
/// dwTimeStamp is what GetTickCount would have returned.
fn now_ms(cpu: &Cpu) -> u32 {
    crate::idle::windows_millis(crate::idle::uptime_ms(cpu), cpu.bus.clock.now_micros())
}

/// Set the events of the devices whose state changed, by their objects,
/// and end the waits for them (`winmm::callback::set_event`).
fn signal(cpu: &mut Cpu, events: &[u32]) {
    for &id in events {
        if id != 0 {
            crate::win32::winmm::callback::set_event(cpu, id);
        }
    }
}

/// The key with scan code `scan` (E0 first when `extended`) went down or
/// up on the keyboard: the acquired keyboards' data.
pub fn key(cpu: &mut Cpu, scan: u8, extended: bool, down: bool) {
    let dik = scan & 0x7F | (extended as u8) << 7;
    let time = now_ms(cpu);
    let s = state(cpu);
    // The key's place among a keyboard device's keys, if it has the key.
    let place = |d: &super::device::Device| {
        (d.kind == KEYBOARD && d.acquired)
            .then(|| objects::key_index(d.shape.1, dik))
            .flatten()
    };
    if !s.devices_mut().any(|(_, d)| place(&*d).is_some()) {
        return;
    }
    let sequence = s.next_sequence();
    let data = if down { 0x80 } else { 0 };
    let mut events = Vec::new();
    for (_, d) in s.devices_mut() {
        if let Some(k) = place(&*d) {
            d.report(k, data, time, sequence);
            events.push(d.event);
        }
    }
    signal(cpu, &events);
}

/// Time passed: the foreground's devices that lost it are no longer
/// acquired, and the mouse and the joysticks are read.
pub fn poll(cpu: &mut Cpu) {
    if state(cpu).objects.is_empty() && state(cpu).mouse.started {
        // Without devices, only what the mouse did is noted, below.
        read_mouse(cpu);
        return;
    }
    check_foreground(cpu);
    read_mouse(cpu);
    read_joysticks(cpu);
}

/// Read the devices now, for a device's method that returns their state:
/// as when time passes, USER32's reading and DirectInput's.
pub fn refresh(cpu: &mut Cpu) {
    crate::win32::user32::input::poll(cpu);
    poll(cpu);
}

/// What USER32's input and DirectInput's devices are: USER32's input
/// and messages (`user32::input::settled`), the mouse as DirectInput last
/// read it, the last event's sequence number, and each device's
/// acquisition and buffered events. None when a key went down.
type Quiet = (
    crate::win32::user32::input::Seen,
    usize,
    u32,
    MouseSeen,
    u32,
    Vec<(bool, bool, usize, bool)>,
);

fn quiet_key(cpu: &mut Cpu) -> Option<Quiet> {
    let (seen, messages, changed) = crate::win32::user32::input::settled(cpu)?;
    let s = state(cpu);
    let devices = s
        .devices_mut()
        .map(|(_, d)| (d.acquired, d.lost, d.queue.len(), d.overflow))
        .collect();
    let mouse = s.mouse.clone();
    Some((seen, messages, changed, mouse, s.sequence, devices))
}

/// Run `call`, a device's method that reads the devices (`ready`,
/// `refresh`), which says whether it left its device as it found it.
/// During an idle proof a call that found nothing new on the devices and
/// changed nothing is followed by the proof: the passes after it find
/// the same until an input comes, which comes with an interrupt or
/// between the host's frames, either of which ends the passes skipped,
/// or a device's window leaves the foreground, which input does too. It
/// reads no RAM but its arguments, the interface block and what `call`
/// names (`idle::reads_also`).
pub fn quietly<R>(cpu: &mut Cpu, call: impl FnOnce(&mut Cpu) -> (R, bool)) -> R {
    let before = cpu.bus.observe.on.then(|| quiet_key(cpu)).flatten();
    let (result, kept) = call(cpu);
    if let Some(before) = before
        && kept
        && quiet_key(cpu).is_some_and(|after| after == before)
    {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
    }
    result
}

/// Whether `hwnd`'s top-level window is the foreground window.
pub fn is_foreground(cpu: &Cpu, hwnd: u32) -> bool {
    let user = &cpu.bus.win32.user;
    user.is_window(hwnd) && user.top_level(hwnd) == user.foreground_window()
}

/// Devices acquired in the foreground whose window isn't the foreground
/// window lose acquisition, and their events are set. Exclusive or not,
/// reading one gives DIERR_INPUTLOST then until the program calls
/// Acquire or Unacquire, as on Windows 98 SE: Formula 1 reacquires its
/// keyboard only on DIERR_INPUTLOST, after its intro film took the
/// foreground (fixtures/probe-dinput-focus-lost).
pub fn check_foreground(cpu: &mut Cpu) {
    let foreground: Vec<(u32, u32)> = state(cpu)
        .devices_mut()
        .filter(|(_, d)| d.acquired && d.coop & DISCL_FOREGROUND != 0)
        .map(|(id, d)| (id, d.hwnd))
        .collect();
    let mut events = Vec::new();
    for (id, hwnd) in foreground {
        if is_foreground(cpu, hwnd) {
            continue;
        }
        let d = super::device::dev(cpu, id);
        d.acquired = false;
        d.lost = true;
        events.push(d.event);
    }
    signal(cpu, &events);
}

/// Whether a device has the mouse exclusively: USER32 then leaves it
/// alone (`State::mouse_taken`).
pub fn mouse_taken(cpu: &mut Cpu) -> bool {
    state(cpu).mouse_taken()
}

/// Whether a device has the mouse acquired: Some(true) when one has it
/// exclusively (`State::mouse_acquired`).
pub fn mouse_acquired(cpu: &mut Cpu) -> Option<bool> {
    state(cpu).mouse_acquired()
}

fn read_mouse(cpu: &mut Cpu) {
    let m = &cpu.bus.mouse;
    let (motion, presses, releases, buttons) =
        (m.motion, m.press_count, m.release_count, m.buttons);
    let time = now_ms(cpu);
    let s = state(cpu);
    if !s.mouse.started {
        s.mouse = MouseSeen {
            started: true,
            motion,
            presses,
            releases,
            buttons,
        };
        return;
    }
    let seen = &mut s.mouse;
    let moved = [
        motion.0.wrapping_sub(seen.motion.0),
        motion.1.wrapping_sub(seen.motion.1),
    ];
    seen.motion = motion;
    // Each button's presses and releases in turn, as USER32 takes them.
    let mut changes = Vec::new();
    for b in 0..3 {
        let mut downs = presses[b].wrapping_sub(seen.presses[b]);
        let mut ups = releases[b].wrapping_sub(seen.releases[b]);
        seen.presses[b] = presses[b];
        seen.releases[b] = releases[b];
        let mut down = seen.buttons & 1 << b != 0;
        while downs > 0 || ups > 0 {
            if !down && downs > 0 {
                downs -= 1;
                down = true;
            } else if down && ups > 0 {
                ups -= 1;
                down = false;
            } else {
                break;
            }
            changes.push((b, down));
        }
        if down {
            seen.buttons |= 1 << b;
        } else {
            seen.buttons &= !(1 << b);
        }
    }
    if moved == [0, 0] && changes.is_empty() {
        return;
    }
    if !s.devices_mut().any(|(_, d)| d.kind == MOUSE && d.acquired) {
        return;
    }
    let mut events = Vec::new();
    if moved != [0, 0] {
        let sequence = s.next_sequence();
        for (_, d) in s.devices_mut() {
            if d.kind == MOUSE && d.acquired {
                d.mouse_moved(moved, time, sequence);
                events.push(d.event);
            }
        }
    }
    for (b, down) in changes {
        let sequence = s.next_sequence();
        for (_, d) in s.devices_mut() {
            if d.kind == MOUSE && d.acquired {
                // The buttons come after the two axes.
                d.report(2 + b, if down { 0x80 } else { 0 }, time, sequence);
                events.push(d.event);
            }
        }
    }
    signal(cpu, &events);
}

/// The game port's counts for the axes of the joystick `index` (0 for
/// one that isn't there), and its buttons held, bit n for button n.
pub fn joystick_raw(cpu: &Cpu, index: u32) -> (Vec<u32>, u32) {
    let port = &cpu.bus.joystick;
    let index = index as usize;
    port.joystick(&cpu.bus.mouse_stick(), index)
        .unwrap_or_else(|| (vec![0; port.shape(index).0 as usize], 0))
}

/// The acquired joysticks whose axes or buttons changed: their buffered
/// data and events.
fn read_joysticks(cpu: &mut Cpu) {
    let joysticks: Vec<(u32, u32)> = state(cpu)
        .devices_mut()
        .filter(|(_, d)| d.kind >= JOYSTICK && d.acquired && (d.buffer_size > 0 || d.event != 0))
        .map(|(id, d)| (id, d.kind - JOYSTICK))
        .collect();
    if joysticks.is_empty() {
        return;
    }
    let time = now_ms(cpu);
    let mut events = Vec::new();
    for (id, index) in joysticks {
        let (counts, buttons) = joystick_raw(cpu, index);
        let d = super::device::dev(cpu, id);
        let values = d.joystick_values(&counts);
        let changed: Vec<(usize, i32)> = values
            .iter()
            .enumerate()
            .filter(|&(k, &v)| d.axes[k].last != v)
            .map(|(k, &v)| (k, v))
            .collect();
        let pressed = buttons ^ d.buttons;
        if changed.is_empty() && pressed == 0 {
            continue;
        }
        let sequence = state(cpu).next_sequence();
        let d = super::device::dev(cpu, id);
        for (k, v) in changed {
            let last = std::mem::replace(&mut d.axes[k].last, v);
            let data = if d.relative { v.wrapping_sub(last) } else { v };
            d.report(k, data as u32, time, sequence);
        }
        let axes = d.axes.len();
        for b in 0..d.shape.1 {
            if pressed >> b & 1 != 0 {
                let data = if buttons >> b & 1 != 0 { 0x80 } else { 0 };
                d.report(axes + b as usize, data, time, sequence);
            }
        }
        d.buttons = buttons;
        events.push(d.event);
    }
    signal(cpu, &events);
}

// `motion` isn't saved, nor the mouse's own: after a load the next read
// starts over from the mouse as it is, as the first read does.
impl crate::savestate::State for MouseSeen {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.started.save(w);
        self.presses.save(w);
        self.releases.save(w);
        self.buttons.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        self.started.load(r)?;
        self.presses.load(r)?;
        self.releases.load(r)?;
        self.buttons.load(r)?;
        self.started = false;
        Ok(())
    }
}
