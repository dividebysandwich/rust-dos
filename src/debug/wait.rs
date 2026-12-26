//! Input that waits for an event in the machine: an address reached, text
//! or a picture on the screen, a change of video mode, the program asking
//! for the keyboard or the mouse. The events are looked for where the
//! input is delivered (`process_input`): in deterministic mode at its
//! points every 10 emulated milliseconds, so a script with such waits
//! gives the same run every time. An address is caught by the
//! per-instruction hook as it is reached, and the wait ends at the next
//! point.
//!
//! Each wait has a timeout in emulated time. A wait that times out ends
//! its input request as failed, with an error that starts
//! `wait_timeout:`, and the rest of the request is dropped.

use serde_json::{Value, json};

use super::journal::Kind;
use super::{DebugHub, InputEvent, LowInput, PollDevice, pm};
use crate::cpu::{Cpu, Seg};
use rust_dos::scenario;

const MS: u64 = 1_000_000;

/// How long a wait waits unless its `timeout_ms` says otherwise: as long
/// as a game profile's `(WAITMODECHANGE)`.
pub const DEFAULT_TIMEOUT_MS: u64 = 60_000;

/// The longest code a `wait_address` checks.
const MAX_CODE: usize = 64;

pub(crate) enum Cond {
    Address { lin: u32, code: Vec<u8> },
    Text { text: String, row: Option<usize> },
    Mode(Option<(u32, u32)>), // A change, or the picture's size.
    Frame(String),
    Poll(PollDevice),
}

/// A wait in an input request.
pub(crate) struct Until {
    cond: Cond,
    timeout_ms: u64,
    label: Option<String>,
    /// The event's index in its request.
    pub(super) step: usize,
}

impl Until {
    /// The wait an input event asks for; None for other events.
    pub(super) fn of(ev: &InputEvent) -> Result<Option<Until>, String> {
        let (cond, timeout_ms, label) = match ev {
            InputEvent::WaitAddress {
                lin,
                code,
                timeout_ms,
                label,
            } => {
                let lin = pm::parse_hex(lin.strip_prefix("lin:").unwrap_or(lin))?;
                let code = match code {
                    Some(hex) => parse_code(hex)?,
                    None => Vec::new(),
                };
                (Cond::Address { lin, code }, timeout_ms, label)
            }
            InputEvent::WaitText {
                text,
                row,
                timeout_ms,
                label,
            } => {
                if text.is_empty() {
                    return Err("wait_text needs a text".into());
                }
                (
                    Cond::Text {
                        text: text.clone(),
                        row: *row,
                    },
                    timeout_ms,
                    label,
                )
            }
            InputEvent::WaitMode {
                width,
                height,
                timeout_ms,
                label,
            } => {
                let size = match (width, height) {
                    (Some(w), Some(h)) => Some((*w, *h)),
                    (None, None) => None,
                    _ => return Err("wait_mode needs both width and height, or neither".into()),
                };
                (Cond::Mode(size), timeout_ms, label)
            }
            InputEvent::WaitFrame {
                hash,
                timeout_ms,
                label,
            } => {
                let hash = hash.trim().to_ascii_lowercase();
                if hash.len() != 24 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!(
                        "wait_frame: '{}' isn't a frame hash (24 hex digits, as /api/frame/hash gives)",
                        hash
                    ));
                }
                (Cond::Frame(hash), timeout_ms, label)
            }
            InputEvent::WaitPoll {
                device,
                timeout_ms,
                label,
            } => (Cond::Poll(*device), timeout_ms, label),
            _ => return Ok(None),
        };
        let timeout_ms = timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        Ok(Some(Until {
            cond,
            timeout_ms,
            label: label.clone(),
            step: 0,
        }))
    }

    fn name(&self) -> &'static str {
        match self.cond {
            Cond::Address { .. } => "wait_address",
            Cond::Text { .. } => "wait_text",
            Cond::Mode(_) => "wait_mode",
            Cond::Frame(_) => "wait_frame",
            Cond::Poll(_) => "wait_poll",
        }
    }

    /// The wait as the journal and an error tell it.
    fn describe(&self) -> Value {
        let mut v = match &self.cond {
            Cond::Address { lin, code } => {
                json!({"lin": format!("{:08X}", lin), "code": (!code.is_empty()).then(|| hex(code))})
            }
            Cond::Text { text, row } => json!({"text": text, "row": row}),
            Cond::Mode(None) => json!({}),
            Cond::Mode(Some((width, height))) => json!({"width": width, "height": height}),
            Cond::Frame(hash) => json!({"hash": hash}),
            Cond::Poll(device) => json!({"device": match device {
                PollDevice::Keyboard => "keyboard",
                PollDevice::Mouse => "mouse",
            }}),
        };
        v["event"] = self.name().into();
        v["step"] = self.step.into();
        v["timeout_ms"] = self.timeout_ms.into();
        if let Some(label) = &self.label {
            v["label"] = label.clone().into();
        }
        v
    }
}

/// Code bytes as hex, with or without spaces between them.
fn parse_code(text: &str) -> Result<Vec<u8>, String> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let bad = || format!("code '{}' isn't hex bytes", text);
    if digits.is_empty() || !digits.len().is_multiple_of(2) || digits.len() > 2 * MAX_CODE {
        return Err(bad());
    }
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| bad()))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02X}", b)).collect()
}

/// A resume's `until_wait`: the stop it waits for.
pub(crate) struct WaitStop {
    label: String,
    after_ms: u64,
    /// Once the wait ended: the emulated time to pause at, and what the
    /// stop tells of the wait.
    at_ns: Option<u64>,
    ended: Value,
}

impl WaitStop {
    pub(super) fn new(label: String, after_ms: u64) -> WaitStop {
        WaitStop {
            label,
            after_ms,
            at_ns: None,
            ended: Value::Null,
        }
    }

    pub(super) fn label(&self) -> &str {
        &self.label
    }

    /// Its wait ended at `now_ns`: pause `after_ms` after the start of
    /// this millisecond if it was met, else at once.
    fn end(&mut self, now_ns: u64, met: bool) {
        let after_ms = if met { self.after_ms } else { 0 };
        self.at_ns = Some((now_ns / MS).saturating_add(after_ms).saturating_mul(MS));
        self.ended = json!({
            "label": self.label,
            "met": met,
            "ended_ns": now_ns,
            "after_ms": self.after_ms,
        });
    }
}

/// What a wait under way started from.
enum From {
    Nothing,
    Mode(scenario::Mode),
    KeyPolls(u64),
    MouseCall(Option<u64>),
}

/// The wait under way.
pub(crate) struct Waiting {
    until: Until,
    started_ns: u64,
    /// It fails at the first input point at or after this.
    deadline_ns: u64,
    from: From,
}

/// A `wait_address`'s address, which the per-instruction hook looks for.
pub(crate) struct AddressWait {
    lin: u32,
    code: Vec<u8>,
    pub(super) hit: bool,
    /// The times the address was reached with other code there, and the
    /// code there the last time.
    other: u64,
    last_other: Vec<u8>,
}

impl AddressWait {
    /// Before each instruction while the wait is under way.
    #[inline]
    pub(super) fn check(&mut self, cpu: &Cpu) {
        if self.hit {
            return;
        }
        let lin = cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip());
        if lin != self.lin {
            return;
        }
        let here = pm::read_lin(cpu, lin, self.code.len());
        if here == self.code {
            self.hit = true;
        } else {
            self.other += 1;
            self.last_other = here;
        }
    }
}

impl DebugHub {
    /// Whether the per-instruction hook looks for a `wait_address`'s
    /// address.
    pub(super) fn wants_address(&self) -> bool {
        self.wait_address.as_ref().is_some_and(|w| !w.hit)
    }

    /// Start a wait at emulated time `now_ns`.
    pub(super) fn start_wait(&mut self, cpu: &Cpu, until: Until, now_ns: u64) {
        let from = match until.cond {
            Cond::Mode(None) => From::Mode(scenario::mode(&cpu.bus)),
            Cond::Poll(PollDevice::Keyboard) => From::KeyPolls(cpu.bus.kbd.polls),
            Cond::Poll(PollDevice::Mouse) => From::MouseCall(cpu.bus.mouse.last_call_ns),
            _ => From::Nothing,
        };
        if let Cond::Address { lin, code } = &until.cond {
            self.wait_address = Some(AddressWait {
                lin: *lin,
                code: code.clone(),
                hit: false,
                other: 0,
                last_other: Vec::new(),
            });
        }
        // From the start of this millisecond, as a time wait counts.
        let deadline_ns = (now_ns / MS)
            .saturating_add(until.timeout_ms)
            .saturating_mul(MS);
        self.waiting = Some(Waiting {
            until,
            started_ns: now_ns,
            deadline_ns,
            from,
        });
    }

    /// Whether the input can go on: no wait is under way, or the one under
    /// way was met now or timed out. A timeout fails the wait's request
    /// and drops the rest of it.
    pub(super) fn wait_over(&mut self, cpu: &mut Cpu, now_ns: u64) -> bool {
        let Some(w) = self.waiting.take() else {
            return true;
        };
        let met = match &w.until.cond {
            Cond::Address { .. } => self.wait_address.as_ref().is_some_and(|a| a.hit),
            Cond::Text { text, row } => scenario::screen_has_text(&cpu.bus, text, *row),
            Cond::Mode(None) => matches!(w.from, From::Mode(m) if m != scenario::mode(&cpu.bus)),
            Cond::Mode(Some(size)) => scenario::mode(&cpu.bus).1 == *size,
            Cond::Frame(hash) => scenario::frame_hash(&mut cpu.bus).0 == *hash,
            Cond::Poll(_) => match w.from {
                From::KeyPolls(n) => cpu.bus.kbd.polls != n,
                From::MouseCall(at) => cpu.bus.mouse.last_call_ns != at,
                _ => false,
            },
        };
        if met {
            self.wait_address = None;
            let mut fields = w.until.describe();
            // Emulated time goes back while the window rewinds, until the
            // load at its end restarts the wait (`restart_wait`).
            fields["waited_ms"] = (now_ns.saturating_sub(w.started_ns) / MS).into();
            self.wait_ended(&w.until, now_ns, true);
            let cause = self.queued_request();
            self.append(cpu, Kind::WaitMet, cause, fields);
            return true;
        }
        if now_ns < w.deadline_ns {
            self.waiting = Some(w);
            return false;
        }
        self.fail_wait(cpu, w);
        true
    }

    /// A wait ended at `now_ns`: if a resume's `until_wait` names it, the
    /// machine pauses `after_ms` after the start of this millisecond, or
    /// at once if the wait timed out.
    fn wait_ended(&mut self, until: &Until, now_ns: u64, met: bool) {
        let Some(stop) = self.wait_stop.as_mut() else {
            return;
        };
        if stop.at_ns.is_none() && until.label.as_deref() == Some(stop.label.as_str()) {
            stop.end(now_ns, met);
        }
    }

    /// Queued input was dropped at `now_ns`: the rest of a request whose
    /// wait timed out (`fail_wait`), or the whole queue (`InputClear`).
    /// If the wait that a resume's `until_wait` names went with it, it
    /// can't end any more, so the machine pauses at once, as for a wait
    /// that timed out, instead of running on to `until_ms` or for ever.
    pub(super) fn wait_stop_dropped(&mut self, now_ns: u64) {
        let gone = self
            .wait_stop
            .as_ref()
            .is_some_and(|s| s.at_ns.is_none() && !self.wait_queued(&s.label));
        if let Some(stop) = self.wait_stop.as_mut().filter(|_| gone) {
            stop.end(now_ns, false);
        }
    }

    /// Whether a wait with this label is queued or under way.
    pub(super) fn wait_queued(&self, label: &str) -> bool {
        let named = |u: &Until| u.label.as_deref() == Some(label);
        self.waiting.as_ref().is_some_and(|w| named(&w.until))
            || self
                .input
                .iter()
                .any(|e| matches!(e, LowInput::Until(u) if named(u)))
    }

    /// Pause if the wait that `until_wait` names ended and its time came.
    /// The deterministic front end asks at every emulated millisecond.
    pub(super) fn wait_stop_due(&mut self, now_ns: u64) -> bool {
        let due = self.wait_stop.as_ref().and_then(|s| s.at_ns);
        if !due.is_some_and(|at| now_ns >= at) {
            return false;
        }
        self.wait_stop_hit = self.wait_stop.take().map(|s| s.ended);
        self.stop_at_ns = None;
        true
    }

    /// The input request the events at the front of the queue belong to.
    pub(super) fn queued_request(&self) -> Option<u64> {
        self.input.iter().find_map(|e| match e {
            LowInput::End { req } => Some(Some(*req)),
            LowInput::ScriptEnd => Some(None),
            _ => None,
        })?
    }

    fn fail_wait(&mut self, cpu: &mut Cpu, w: Waiting) {
        self.wait_ended(&w.until, cpu.bus.clock.now_ns(), false);
        let address = self.wait_address.take();
        // The window's input that came in behind the wait goes on.
        let end = match self.drop_request() {
            Some(LowInput::End { req }) => Some(req),
            _ => None,
        };
        self.wait_stop_dropped(cpu.bus.clock.now_ns());
        let mut detail = w.until.describe();
        let mut why = String::new();
        if let Some(a) = address.filter(|a| a.other > 0) {
            detail["other_code"] = hex(&a.last_other).into();
            detail["other_code_hits"] = a.other.into();
            why = format!(
                ", reached {} times with {} there",
                a.other,
                hex(&a.last_other)
            );
        }
        let label = w
            .until
            .label
            .as_deref()
            .map(|l| format!(" '{}'", l))
            .unwrap_or_default();
        let error = format!(
            "wait_timeout: {}{} (event {}) not met within {} ms{}",
            w.until.name(),
            label,
            w.until.step,
            w.until.timeout_ms,
            why
        );
        match end {
            Some(req) => self.fail_op_with(cpu, req, 409, &error, json!({"wait": detail})),
            None => {
                cpu.bus
                    .log_string(&format!("[INPUT] The input script failed: {}", error));
                eprintln!("[INPUT] The input script failed: {}", error);
            }
        }
    }

    /// The window loaded a state or rewound, which keeps the queued input:
    /// the wait under way starts again from the loaded machine, its
    /// timeout too.
    pub(super) fn restart_wait(&mut self, cpu: &Cpu) {
        if let Some(w) = self.waiting.take() {
            self.start_wait(cpu, w.until, cpu.bus.clock.now_ns());
        }
    }

    /// Drop every wait: the input queue was cleared, or a state loaded.
    pub(super) fn clear_waits(&mut self) {
        self.input_wait_until = None;
        self.input_wait_ns = None;
        self.waiting = None;
        self.wait_address = None;
    }

    /// Whether a wait for an event is under way.
    pub(super) fn event_wait_pending(&self) -> bool {
        self.waiting.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_read_with_or_without_spaces() {
        assert_eq!(parse_code("55 8b EC"), Ok(vec![0x55, 0x8B, 0xEC]));
        assert_eq!(parse_code("558BEC"), Ok(vec![0x55, 0x8B, 0xEC]));
        assert!(parse_code("558").is_err());
        assert!(parse_code("zz").is_err());
        assert!(parse_code("").is_err());
    }

    #[test]
    fn waits_are_read_from_their_events() {
        let ev: InputEvent = serde_json::from_value(json!({
            "type": "wait_address", "lin": "lin:0001A2B0", "code": "CD21", "timeout_ms": 500, "label": "entry"
        }))
        .unwrap();
        let until = Until::of(&ev).unwrap().unwrap();
        assert!(
            matches!(until.cond, Cond::Address { lin: 0x1A2B0, ref code } if code == &[0xCD, 0x21])
        );
        assert_eq!(
            (until.timeout_ms, until.label.as_deref()),
            (500, Some("entry"))
        );
        let ev: InputEvent = serde_json::from_value(json!({"type": "wait_mode"})).unwrap();
        assert_eq!(
            Until::of(&ev).unwrap().unwrap().timeout_ms,
            DEFAULT_TIMEOUT_MS
        );
        let ev: InputEvent =
            serde_json::from_value(json!({"type": "wait_frame", "hash": "12"})).unwrap();
        assert!(Until::of(&ev).is_err());
        let wrong = serde_json::from_value::<InputEvent>(json!({"type": "wait_text", "txt": "A>"}));
        assert!(wrong.is_err(), "an unknown field is refused");
        let ev: InputEvent = serde_json::from_value(json!({"type": "wait", "ms": 5})).unwrap();
        assert!(Until::of(&ev).unwrap().is_none());
    }
}
