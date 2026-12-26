//! Input scripts from files: `--input-script FILE` plays one from the
//! start, and `--record-input FILE` writes the keyboard and mouse input
//! given in the window as one. A script is what `/api/input/batch` takes:
//! a JSON array of input events, or `{"events": [...]}`.
//!
//! In deterministic mode the recorded run is the run a replay gives. The
//! window's input waits in the input queue for the next input point, as a
//! script's does, and the recorder writes the time waits that make a
//! replay look at each event at the input point where the recorded run
//! looked at it. Keys still go in one scan code per point, held back while
//! the program hasn't read the one before, in both runs alike. Without
//! deterministic mode the input goes to the machine at once, as it does
//! without the recorder, and the waits are the emulated milliseconds
//! between events: a replay comes close, but its input lands at input
//! points, which the recorded run didn't keep to.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::keys::PcKey;
use super::{Coords, DebugHub, InputEvent, LowInput};
use crate::cpu::Cpu;
use crate::keyboard;

const MS: u64 = 1_000_000;

/// The window's input to the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowInput {
    Key {
        scan: u8,
        extended: bool,
        down: bool,
    },
    /// To a place in the INT 33h driver's coordinates.
    MouseTo {
        x: i32,
        y: i32,
    },
    /// By a captured mouse's motion.
    MouseBy {
        dx: f64,
        dy: f64,
    },
    Button {
        idx: usize,
        down: bool,
    },
}

impl WindowInput {
    /// Give the input to the machine, as the window does.
    fn apply(self, cpu: &mut Cpu) {
        match self {
            WindowInput::Key {
                scan,
                extended,
                down,
            } => keyboard::key_event(&mut cpu.bus, scan, extended, down, None),
            WindowInput::MouseTo { x, y } => cpu.bus.mouse.set_position(x, y),
            WindowInput::MouseBy { dx, dy } => cpu.bus.mouse.move_by(dx, dy),
            WindowInput::Button { idx, down: true } => cpu.bus.mouse.button_down(idx),
            WindowInput::Button { idx, down: false } => cpu.bus.mouse.button_up(idx),
        }
    }

    /// The queued input that does the same: what the script's event for
    /// it becomes in a replay.
    fn low(self) -> LowInput {
        match self {
            WindowInput::Key {
                scan,
                extended,
                down,
            } => {
                let key = PcKey {
                    scan,
                    ascii: 0,
                    shifted: 0,
                    modifier: 0,
                    extended,
                };
                if down {
                    LowInput::KeyDown { key, ascii: 0 }
                } else {
                    LowInput::KeyUp { key }
                }
            }
            WindowInput::MouseTo { x, y } => LowInput::MouseTo {
                x,
                y,
                coords: Coords::Virtual,
            },
            WindowInput::MouseBy { dx, dy } => LowInput::MouseRel { dx, dy },
            WindowInput::Button { idx, down } => LowInput::Button { idx, down },
        }
    }

    fn is_key(self) -> bool {
        matches!(self, WindowInput::Key { .. })
    }

    /// The script's event for it.
    fn event(self) -> Value {
        let action = |down| if down { "down" } else { "up" };
        match self {
            WindowInput::Key {
                scan,
                extended: false,
                down,
            } => {
                json!({"type": "key", "scancode": scan, "action": action(down)})
            }
            WindowInput::Key {
                scan,
                extended: true,
                down,
            } => {
                json!({"type": "key", "scancode": scan, "extended": true, "action": action(down)})
            }
            WindowInput::MouseTo { x, y } => {
                json!({"type": "mouse", "x": x, "y": y, "coords": "virtual"})
            }
            WindowInput::MouseBy { dx, dy } => json!({"type": "mouse", "dx": dx, "dy": dy}),
            WindowInput::Button { idx, down } => {
                let button = ["left", "right", "middle"][idx];
                json!({"type": "mouse", "action": action(down), "button": button})
            }
        }
    }
}

pub(crate) struct Recorder {
    path: PathBuf,
    events: Vec<Value>,
    /// Deterministic mode: the emulated millisecond at which a replay
    /// looks at the script's next event (None until the next input point,
    /// after a key), and when the recorded run first looked at the event
    /// at the front of the queue.
    next_ms: Option<u64>,
    seen_ms: Option<u64>,
    /// Without deterministic mode: when the last event went in.
    last_ms: u64,
    /// The keys and mouse buttons the recorded events hold down, which
    /// `released` lets go.
    keys_down: Vec<(u8, bool)>,
    buttons_down: u8,
    written: bool,
}

impl Recorder {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            events: Vec::new(),
            next_ms: None,
            seen_ms: None,
            last_ms: 0,
            keys_down: Vec::new(),
            buttons_down: 0,
            written: false,
        }
    }

    /// Write the event for `input`, and note what it holds down.
    fn push(&mut self, input: WindowInput) {
        match input {
            WindowInput::Key {
                scan,
                extended,
                down,
            } => {
                self.keys_down.retain(|&k| k != (scan, extended));
                if down {
                    self.keys_down.push((scan, extended));
                }
            }
            WindowInput::Button { idx, down: true } => self.buttons_down |= 1 << idx,
            WindowInput::Button { idx, down: false } => self.buttons_down &= !(1 << idx),
            _ => {}
        }
        self.events.push(input.event());
    }

    /// The window let go of the keys and buttons it held on the machine
    /// at once: its settings window opened, or a state was loaded. The
    /// releases are written as events, so that a replay doesn't keep them
    /// held. In deterministic mode they went in between input points, so
    /// a replay takes them at the next point, and its keys a point apart.
    fn released(&mut self, deterministic: bool, now_ms: u64) {
        let keys = std::mem::take(&mut self.keys_down);
        let buttons = (0..3usize).filter(|&i| self.buttons_down & (1 << i) != 0);
        let ups: Vec<WindowInput> = keys
            .into_iter()
            .map(|(scan, extended)| WindowInput::Key {
                scan,
                extended,
                down: false,
            })
            .chain(buttons.map(|idx| WindowInput::Button { idx, down: false }))
            .collect();
        self.seen_ms = None;
        for input in ups {
            if deterministic {
                let next = self.next_ms.unwrap_or(now_ms);
                self.wait(now_ms.saturating_sub(next));
                self.push(input);
                self.next_ms = (!input.is_key()).then_some(now_ms);
            } else {
                self.went_in(input, now_ms);
            }
        }
    }

    fn wait(&mut self, ms: u64) {
        if ms > 0 {
            self.events.push(json!({"type": "wait", "ms": ms}));
        }
    }

    /// An input point (deterministic mode).
    fn point(&mut self, now_ms: u64) {
        self.next_ms.get_or_insert(now_ms);
    }

    /// The window's event at the front of the queue is looked at.
    fn seen(&mut self, now_ms: u64) {
        self.seen_ms.get_or_insert(now_ms);
    }

    /// It went to the machine (deterministic mode). A replay looks at the
    /// next event at the same point if this one was the mouse's, and at
    /// the next point after a key.
    fn delivered(&mut self, input: WindowInput, now_ms: u64) {
        let seen = self.seen_ms.take().unwrap_or(now_ms);
        let next = self.next_ms.unwrap_or(seen);
        self.wait(seen.saturating_sub(next));
        self.push(input);
        self.next_ms = (!input.is_key()).then_some(now_ms);
    }

    /// It went to the machine at once (without deterministic mode).
    fn went_in(&mut self, input: WindowInput, now_ms: u64) {
        self.wait(now_ms.saturating_sub(self.last_ms));
        self.last_ms = now_ms;
        self.push(input);
    }

    fn write(&mut self) -> Result<&Path, String> {
        self.written = true;
        let lines: Vec<String> = self.events.iter().map(|e| e.to_string()).collect();
        let text = if lines.is_empty() {
            "[]\n".to_string()
        } else {
            format!("[\n{}\n]\n", lines.join(",\n"))
        };
        std::fs::write(&self.path, text)
            .map_err(|e| format!("can't write {}: {}", self.path.display(), e))?;
        Ok(&self.path)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if !self.written
            && let Err(e) = self.write()
        {
            eprintln!("[INPUT] {}", e);
        }
    }
}

/// The events of a script: a JSON array of input events, or
/// `{"events": [...]}`, as `/api/input/batch` takes them.
pub fn parse_script(text: &str) -> Result<Vec<InputEvent>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {}", e))?;
    let list = match value {
        Value::Array(list) => list,
        Value::Object(mut o) if o.len() == 1 && o.contains_key("events") => {
            match o.remove("events") {
                Some(Value::Array(list)) => list,
                _ => return Err("'events' must be an array".into()),
            }
        }
        _ => return Err("a script is an array of input events, or {\"events\": [...]}".into()),
    };
    list.into_iter()
        .enumerate()
        .map(|(i, ev)| serde_json::from_value(ev).map_err(|e| format!("events[{}]: {}", i, e)))
        .collect()
}

impl DebugHub {
    /// Record the window's input to `path` from now on.
    pub fn record_input(&mut self, path: PathBuf) {
        self.recorder = Some(Recorder::new(path));
    }

    /// Whether the window's input is being recorded.
    pub fn records_input(&self) -> bool {
        self.recorder.is_some()
    }

    /// Write the recorded input, if any is being recorded: at the end of
    /// the run.
    pub fn finish_recording(&mut self, cpu: &mut Cpu) {
        let Some(mut recorder) = self.recorder.take() else {
            return;
        };
        let count = recorder.events.len();
        let message = match recorder.write() {
            Ok(path) => format!(
                "[INPUT] Recorded {} input events to {}",
                count,
                path.display()
            ),
            Err(e) => format!("[INPUT] {}", e),
        };
        cpu.bus.log_string(&message);
        eprintln!("{}", message);
    }

    /// Queue the script from `--input-script`: it plays from the first
    /// input point, as a batch sent at the startup pause does.
    pub fn queue_script(&mut self, cpu: &Cpu, events: &[InputEvent]) -> Result<(), String> {
        let low = super::input::expand_events(events, cpu.bus.typing_layout())
            .map_err(|(i, e)| format!("events[{}]: {}", i, e))?;
        self.input.extend(low);
        self.input.push_back(LowInput::ScriptEnd);
        Ok(())
    }

    /// Input from the window to the machine: given at once, unless the
    /// recorder records it in deterministic mode, which queues it for the
    /// next input point.
    pub fn window_input(&mut self, cpu: &mut Cpu, input: WindowInput) {
        match &mut self.recorder {
            None => input.apply(cpu),
            Some(_) if self.deterministic.is_some() => {
                self.input.push_back(LowInput::Window(input))
            }
            Some(recorder) => {
                input.apply(cpu);
                recorder.went_in(input, cpu.bus.clock.now_ns() / MS);
            }
        }
    }

    /// At an input point, before any input goes in.
    pub(super) fn record_point(&mut self, now_ns: u64) {
        if let Some(r) = &mut self.recorder
            && !self.divert
        {
            r.point(now_ns / MS);
        }
    }

    /// The window's event at the front of the queue: what goes to the
    /// machine for it, noting when it was first looked at.
    pub(super) fn window_front(&mut self, input: WindowInput, now_ns: u64) -> LowInput {
        if let Some(r) = &mut self.recorder {
            r.seen(now_ns / MS);
        }
        self.window_pending = Some(input);
        input.low()
    }

    /// The front of the queue was delivered: to the machine, or to the
    /// settings window while it is open, which isn't recorded.
    pub(super) fn front_delivered(&mut self, now_ns: u64) {
        if let Some(input) = self.window_pending.take()
            && let Some(r) = &mut self.recorder
        {
            if self.divert {
                r.seen_ms = None;
            } else {
                r.delivered(input, now_ns / MS);
            }
        }
    }

    /// The window let go of the machine's keys and buttons at once, as its
    /// settings window opens or a state loads. The window's input that
    /// waits in the queue for an input point is dropped with them: its
    /// key-ups would never come. The recorder writes the releases.
    pub fn window_released(&mut self, cpu: &Cpu) {
        if self.window_pending.take().is_some() {
            self.input.pop_front();
        }
        self.input.retain(|e| !matches!(e, LowInput::Window(_)));
        let deterministic = self.deterministic.is_some();
        if let Some(r) = &mut self.recorder {
            r.released(deterministic, cpu.bus.clock.now_ns() / MS);
        }
    }

    /// Drop the queue's input from the front up to the end of its request
    /// (`End` or `ScriptEnd`, which is returned), but for the window's,
    /// which stays queued.
    pub(super) fn drop_request(&mut self) -> Option<LowInput> {
        let mut kept = std::collections::VecDeque::new();
        let mut end = None;
        while let Some(ev) = self.input.pop_front() {
            match ev {
                LowInput::End { .. } | LowInput::ScriptEnd => {
                    end = Some(ev);
                    break;
                }
                LowInput::Window(_) => kept.push_back(ev),
                _ => {}
            }
        }
        kept.append(&mut self.input);
        self.input = kept;
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_events_read_back_as_the_same_input() {
        let inputs = [
            WindowInput::Key {
                scan: 0x1E,
                extended: false,
                down: true,
            },
            WindowInput::Key {
                scan: 0x48,
                extended: true,
                down: false,
            },
            WindowInput::MouseTo { x: 320, y: 100 },
            WindowInput::MouseBy { dx: 1.25, dy: -0.1 },
            WindowInput::Button { idx: 1, down: true },
        ];
        let script = Value::Array(inputs.iter().map(|i| i.event()).collect()).to_string();
        let events = parse_script(&script).unwrap();
        let layout = rust_dos::keylayout::Layout::us();
        for (input, ev) in inputs.iter().zip(&events) {
            let mut low = Vec::new();
            super::super::input::expand_input(ev, layout, &mut low).unwrap();
            assert_eq!(low.len(), 1, "{:?}", ev);
            let same = match (&low[0], input.low()) {
                (
                    LowInput::KeyDown { key: a, ascii: 0 },
                    LowInput::KeyDown { key: b, ascii: 0 },
                ) => a == &b,
                (LowInput::KeyUp { key: a }, LowInput::KeyUp { key: b }) => a == &b,
                (
                    LowInput::MouseTo {
                        x,
                        y,
                        coords: Coords::Virtual,
                    },
                    LowInput::MouseTo { x: bx, y: by, .. },
                ) => (*x, *y) == (bx, by),
                (LowInput::MouseRel { dx, dy }, LowInput::MouseRel { dx: bx, dy: by }) => {
                    (*dx, *dy) == (bx, by)
                }
                (LowInput::Button { idx, down }, LowInput::Button { idx: bi, down: bd }) => {
                    (*idx, *down) == (bi, bd)
                }
                _ => false,
            };
            assert!(same, "{:?} reads back as other input", ev);
        }
    }

    #[test]
    fn waits_make_a_replay_look_at_each_event_where_the_recording_did() {
        let mut r = Recorder::new(PathBuf::new());
        r.written = true;
        let key = |down| WindowInput::Key {
            scan: 0x1C,
            extended: false,
            down,
        };
        r.point(10);
        r.point(20);
        // Queued between points, looked at from 30 on, held back a point.
        r.point(30);
        r.seen(30);
        r.point(40);
        r.delivered(key(true), 40);
        r.point(50);
        r.point(60);
        r.seen(60);
        r.delivered(WindowInput::Button { idx: 0, down: true }, 60);
        r.seen(60);
        r.delivered(WindowInput::MouseTo { x: 1, y: 2 }, 60);
        r.point(70);
        r.seen(70);
        r.delivered(key(false), 70);
        let waits: Vec<Value> = r.events.iter().map(|e| e["ms"].clone()).collect();
        assert_eq!(
            waits,
            [
                json!(20),
                Value::Null,
                json!(10),
                Value::Null,
                Value::Null,
                json!(10),
                Value::Null
            ]
        );
    }

    #[test]
    fn what_the_window_lets_go_of_at_once_is_recorded_as_released() {
        let mut r = Recorder::new(PathBuf::new());
        r.written = true;
        let ctrl = |down| WindowInput::Key {
            scan: 0x1D,
            extended: false,
            down,
        };
        r.point(10);
        r.seen(10);
        r.delivered(ctrl(true), 10);
        r.point(20);
        r.seen(20);
        r.delivered(WindowInput::Button { idx: 0, down: true }, 20);
        // The settings window opens between points.
        r.released(true, 23);
        let ups = [
            ctrl(true).event(),
            WindowInput::Button { idx: 0, down: true }.event(),
            json!({"type": "wait", "ms": 3}),
            ctrl(false).event(),
            WindowInput::Button { idx: 0, down: false }.event(),
        ];
        assert_eq!(r.events, ups);
        r.released(true, 30);
        assert_eq!(r.events.len(), ups.len(), "nothing is held any more");
    }
}
