use super::dispatch::step_over_len;
use super::journal::{OpLookup, OpState};
use super::{Answer, Cmd, DebugHub, InputEvent, LowInput, Reply, StateRequest, TraceQuery, keys_for_char};
use super::trace::TraceEntry;
use rust_dos::deterministic::Deterministic;
use crate::cpu::{Cpu, CpuState};
use crate::exec::{self, StopReason};
use rust_dos::keylayout::Layout;
use serde_json::{Value, json};
use tokio::sync::oneshot;

mod overrides;
mod capture;
mod paging;
mod stop_cost;
mod swap;
mod waits;
mod win9x;

fn mouse_machine(mode: u16, max_x: u16, max_y: u16) -> (Box<Cpu>, DebugHub) {
    let mut cpu = Cpu::new(".".into());
    cpu.set_ax(mode);
    rust_dos::interrupts::int10::handle(&mut cpu);
    cpu.set_ax(0);
    rust_dos::interrupts::int33::handle(&mut cpu);
    for (axis, max) in [(7, max_x), (8, max_y)] {
        cpu.set_ax(axis);
        cpu.set_cx(0);
        cpu.set_dx(max);
        rust_dos::interrupts::int33::handle(&mut cpu);
    }
    let hub = DebugHub::for_tests(&cpu);
    (cpu, hub)
}

fn mouse_input(cpu: &mut Cpu, hub: &mut DebugHub, event: Value) -> (u16, u16, u16) {
    let event = serde_json::from_value(event).unwrap();
    reply(cpu, hub, Cmd::Input { events: vec![event], wait: false }).unwrap();
    hub.process_input(cpu);
    cpu.set_ax(3);
    rust_dos::interrupts::int33::handle(cpu);
    (cpu.bx(), cpu.cx(), cpu.dx())
}

#[test]
fn pad_input_is_the_first_pad_from_its_first_event() {
    use rust_dos::padmap::input_bit;
    let (mut cpu, mut hub) = mouse_machine(3, 639, 199);
    assert_eq!(hub.remote_pad(), None, "no pad before the client sends pad input");
    let send = |cpu: &mut Cpu, hub: &mut DebugHub, event: Value| {
        let event = serde_json::from_value(event).unwrap();
        let sent = reply(cpu, hub, Cmd::Input { events: vec![event], wait: false });
        hub.process_input(cpu);
        sent
    };
    send(&mut cpu, &mut hub, json!({"type": "pad", "inputs": ["start", "lstick_left"], "action": "down"})).unwrap();
    let pad = hub.remote_pad().unwrap();
    assert_eq!(pad.inputs(), input_bit("start").unwrap() | input_bit("lstick_left").unwrap());
    assert_eq!(pad.axes, [-1.0, 0.0, 0.0, 0.0], "the stick pushed all the way");
    send(&mut cpu, &mut hub, json!({"type": "pad", "inputs": ["start"], "action": "up"})).unwrap();
    assert_eq!(hub.remote_pad().unwrap().inputs(), input_bit("lstick_left").unwrap());
    send(&mut cpu, &mut hub, json!({"type": "pad", "inputs": ["lstick_left"], "action": "up"})).unwrap();
    assert_eq!(hub.remote_pad().map(|pad| pad.inputs()), Some(0), "a pad at rest stays the first pad");
    assert!(send(&mut cpu, &mut hub, json!({"type": "pad", "inputs": ["turbo"]})).is_err());
}

#[test]
fn screen_mouse_uses_large_absolute_ranges_for_incremental_dragging() {
    // SEAL's polling driver uses eight coordinate units per picture pixel.
    let (mut cpu, mut hub) = mouse_machine(0x12, 5112, 3832);
    assert_eq!(crate::video::frame_size(&cpu.bus), (640, 480));
    // With no settle_ms, the press that moves the pointer would wait 50 ms
    // for it to rest, past this one call of process_input.
    let event = |action, x, y| {
        json!({
            "type": "mouse", "action": action, "x": x, "y": y, "button": "left",
            "coords": "screen", "settle_ms": 0
        })
    };
    assert_eq!(mouse_input(&mut cpu, &mut hub, event("down", 260, 74)), (1, 2080, 592));
    assert_eq!(mouse_input(&mut cpu, &mut hub, event("move", 320, 180)), (1, 2560, 1440));
    assert_eq!(mouse_input(&mut cpu, &mut hub, event("up", 320, 180)), (0, 2560, 1440));
}

#[test]
fn screen_mouse_has_no_large_range_cutoff_and_clamps_picture_coordinates() {
    for (max, center, last) in [(2047, 1024, 2044), (2048, 1025, 2048), (32767, 16409, 32767)] {
        let (mut cpu, mut hub) = mouse_machine(0x12, max, 479);
        let event = |x, y| json!({"type":"mouse", "action":"move", "x":x, "y":y, "coords":"screen"});
        assert_eq!(mouse_input(&mut cpu, &mut hub, event(320, 240)), (0, center, 240), "range {max}");
        assert_eq!(mouse_input(&mut cpu, &mut hub, event(-100, -100)), (0, 0, 0));
        assert_eq!(mouse_input(&mut cpu, &mut hub, event(i32::MAX, i32::MAX)), (0, last, 479), "range {max}");
    }
}

#[test]
fn screen_mouse_keeps_default_low_resolution_and_virtual_coordinates() {
    let (mut cpu, mut hub) = mouse_machine(0x13, 639, 199);
    assert_eq!(crate::video::frame_size(&cpu.bus), (640, 400));
    let screen = json!({"type":"mouse", "action":"move", "x":80, "y":80, "coords":"screen"});
    assert_eq!(mouse_input(&mut cpu, &mut hub, screen), (0, 80, 40));
    let virtual_position = json!({"type":"mouse", "action":"move", "x":123, "y":99, "coords":"virtual"});
    assert_eq!(mouse_input(&mut cpu, &mut hub, virtual_position), (0, 123, 99));
    let relative = json!({"type":"mouse", "action":"move", "dx":3, "dy":-4});
    assert_eq!(mouse_input(&mut cpu, &mut hub, relative), (0, 126, 95));
}

fn handle(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd) -> Reply {
    let (request, mut rx) = hub.request(cmd);
    hub.handle(cpu, request);
    rx.try_recv().expect("an answer at once").reply
}

#[test]
fn screenshot_returns_shader_output_only_when_requested() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::for_tests(&cpu);
    let plain = crate::video::Frame::from_rgb(1, 1, vec![1, 2, 3]);
    let shaded = crate::video::Frame::from_rgb(2, 1, vec![4, 5, 6, 7, 8, 9]);

    for (shader, output) in [(false, Some(&shaded)), (true, Some(&shaded)), (true, None)] {
        let (request, mut rx) = hub.request(Cmd::Screenshot { shader });
        hub.handle(&mut cpu, request);
        assert!(hub.wants_frame());
        assert_eq!(hub.wants_shader_frame(), shader);
        hub.capture_frame_with_shader(&plain, output);
        match (shader, rx.try_recv().unwrap().reply) {
            (false, Reply::Frame(frame)) => assert_eq!(frame.rgba, plain.rgba),
            (true, Reply::Frame(frame)) => assert_eq!(frame.rgba, shaded.rgba),
            (true, Reply::Error(409, _)) => assert!(output.is_none()),
            (_, _) => panic!("unexpected screenshot reply"),
        }
    }
}

#[test]
fn plain_capture_callers_keep_the_original_api() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::for_tests(&cpu);
    let plain = crate::video::Frame::from_rgb(1, 1, vec![1, 2, 3]);
    for shader in [false, true] {
        let (request, mut rx) = hub.request(Cmd::Screenshot { shader });
        hub.handle(&mut cpu, request);
        hub.capture_frame(&plain);
        match (shader, rx.try_recv().unwrap().reply) {
            (false, Reply::Frame(frame)) => assert_eq!(frame.rgba, plain.rgba),
            (true, Reply::Error(409, _)) => {}
            (_, _) => panic!("unexpected plain capture reply"),
        }
    }
}

/// The journal's entries, as JSON.
fn entries(hub: &DebugHub) -> Vec<Value> {
    hub.with_journal(|j| j.after(0).map(|it| it.map(|e| e.value()).collect()).unwrap_or_default()).unwrap_or_default()
}

/// The journal's entries of type `kind`.
fn entries_of(hub: &DebugHub, kind: &str) -> Vec<Value> {
    entries(hub).into_iter().filter(|e| e["type"] == kind).collect()
}

/// A trace page from cursor `since`: its instruction counts, the next
/// cursor and the number dropped.
fn page(cpu: &mut Cpu, hub: &mut DebugHub, since: u64, limit: usize) -> (Vec<u64>, u64, u64) {
    let q = TraceQuery { since: Some(since), limit: Some(limit), ..Default::default() };
    match handle(cpu, hub, Cmd::TraceQuery(q)) {
        Reply::Trace { entries, next, dropped, .. } => (entries.iter().map(|e| e.icount).collect(), next, dropped),
        _ => panic!("not a trace"),
    }
}

#[test]
fn a_trace_with_a_count_records_that_many_and_stops() {
    let mut cpu = Cpu::new(".".into());
    cpu.load_shell();
    let mut hub = DebugHub::new(None, None, 1000);
    handle(&mut cpu, &mut hub, Cmd::TraceControl { enabled: None, clear: false, stream_max: None, count: Some(50) });
    // The shell idles at its prompt waiting for a key, running only a
    // few instructions a batch.
    for _ in 0..100 {
        let hot = hub.begin_batch(&cpu);
        cpu.bus.start_batch(cpu.bus.clock.icount + 2000);
        crate::exec::run_batch(&mut cpu, &mut hub, hot);
        hub.end_batch(&cpu);
    }
    assert_eq!(hub.trace.total(), 50);
    assert!(!hub.trace_enabled && hub.trace_until.is_none());
    // Paged through: two pages of 30 and 20, then nothing new.
    let (first, next, dropped) = page(&mut cpu, &mut hub, 0, 30);
    assert_eq!((first.len(), next, dropped), (30, 30, 0));
    let (second, next, _) = page(&mut cpu, &mut hub, next, 30);
    assert_eq!((second.len(), next), (20, 50));
    assert!(first.last() < second.first(), "oldest first, in order");
    assert_eq!(page(&mut cpu, &mut hub, next, 30), (vec![], 50, 0));
}

#[test]
fn last_n_gets_that_many_entries() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::new(None, None, 30_000);
    for icount in 1..=25_000 {
        hub.trace.push(TraceEntry { icount, ..Default::default() });
    }
    let mut last = |last_n, limit| {
        let q = TraceQuery { last_n: Some(last_n), limit, ..Default::default() };
        match handle(&mut cpu, &mut hub, Cmd::TraceQuery(q)) {
            Reply::Trace { entries, truncated, .. } => (entries.len(), entries.first().map(|e| e.icount), truncated),
            _ => panic!("not a trace"),
        }
    };
    assert_eq!(last(20_000, None), (20_000, Some(5_001), false));
    assert_eq!(last(20_000, Some(100)), (100, Some(24_901), true));
    assert_eq!(last(50, None), (50, Some(24_951), false));
    // More than the ring holds: all of it, and nothing left out.
    assert_eq!(last(30_000, None), (25_000, Some(1), false));
    // Without `last_n`, and in a page read with `since`, `limit` is
    // 10000 unless given, and the reply says it left entries out.
    let mut count = |q| match handle(&mut cpu, &mut hub, Cmd::TraceQuery(q)) {
        Reply::Trace { entries, truncated, .. } => (entries.len(), truncated),
        _ => panic!("not a trace"),
    };
    assert_eq!(count(TraceQuery::default()), (10_000, true));
    assert_eq!(count(TraceQuery { since: Some(0), last_n: Some(20_000), ..Default::default() }), (10_000, true));
    assert_eq!(count(TraceQuery { since: Some(20_000), ..Default::default() }), (5_000, false));
}

#[test]
fn screen_text_has_each_rows_attributes_as_runs() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::new(None, None, 1000);
    // Row 2: " Play  Quit", "Quit" highlighted (black on cyan).
    for (c, ch) in " Play  Quit".bytes().enumerate() {
        let at = 0xB8000 + 2 * 80 * 2 + c * 2;
        cpu.bus.write_8(at, ch);
        cpu.bus.write_8(at + 1, if c >= 7 { 0x30 } else { 0x07 });
    }
    for c in 11..80 {
        cpu.bus.write_8(0xB8000 + 2 * 80 * 2 + c * 2 + 1, 0x07);
    }
    let Reply::Json(v) = handle(&mut cpu, &mut hub, Cmd::ScreenText) else { panic!("not JSON") };
    assert_eq!(v["lines"][2], " Play  Quit");
    let runs: Vec<(u64, u64, &str)> = v["attrs"][2]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["col"].as_u64().unwrap(), r["len"].as_u64().unwrap(), r["attr"].as_str().unwrap()))
        .collect();
    assert_eq!(runs, [(0, 7, "07"), (7, 4, "30"), (11, 69, "07")]);
    assert_eq!(v["attrs"].as_array().unwrap().len(), v["rows"].as_u64().unwrap() as usize);
    assert!(v["blink"].is_boolean() && v["mono"] == false, "{v}");
}

#[test]
fn screen_text_gives_the_cursor_of_the_active_page() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::new(None, None, 1000);
    cpu.bus.write_8(0x0450, 1);
    cpu.bus.write_8(0x0451, 2);
    cpu.bus.write_8(0x0452, 5);
    cpu.bus.write_8(0x0453, 3);
    cpu.bus.write_8(0x0462, 1);
    let Reply::Json(v) = handle(&mut cpu, &mut hub, Cmd::ScreenText) else { panic!("not JSON") };
    assert_eq!((v["cursor"]["col"].as_u64(), v["cursor"]["row"].as_u64()), (Some(5), Some(3)));
}

#[test]
fn a_trace_reply_shows_whether_it_records_now() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::new(None, None, 1000);
    let mut control = |enabled, count| {
        let cmd = Cmd::TraceControl { enabled, clear: false, stream_max: None, count };
        match handle(&mut cpu, &mut hub, cmd) {
            Reply::Json(v) => v["active"].as_bool(),
            _ => panic!("not JSON"),
        }
    };
    assert_eq!(control(Some(true), None), Some(true));
    assert_eq!(control(None, Some(0)), Some(false));
    assert_eq!(control(None, Some(10)), Some(true));
    assert_eq!(control(Some(false), None), Some(false));
}

#[test]
fn a_count_shows_what_is_left_and_a_count_of_0_stops_the_trace() {
    let mut cpu = Cpu::new(".".into());
    let mut hub = DebugHub::new(None, None, 1000);
    let control = |count| Cmd::TraceControl { enabled: None, clear: false, stream_max: None, count: Some(count) };
    let Reply::Json(status) = handle(&mut cpu, &mut hub, control(50)) else { panic!("not json") };
    assert_eq!((status["enabled"].as_bool(), status["remaining"].as_u64()), (Some(true), Some(50)));
    let Reply::Json(status) = handle(&mut cpu, &mut hub, control(0)) else { panic!("not json") };
    assert_eq!(status["enabled"].as_bool(), Some(false));
    assert!(status["remaining"].is_null());
}

/// The reply to a command the hub answers at once.
/// An unpaced run's frame of a paused machine waits in `wait_for_request`
/// (`Pacer::wait_for_next_frame`): a request that comes during the wait
/// ends it at once, and the next `poll` answers it. With none, the wait
/// lasts its time, also once the server has gone, rather than return at
/// once and leave the front end spinning.
#[test]
fn a_request_ends_the_wait_for_one_and_poll_answers_it() {
    use std::time::{Duration, Instant};
    let mut cpu = Cpu::new(".".into());
    let (mut hub, tx) = DebugHub::for_tests_with_sender(&cpu);
    let start = Instant::now();
    hub.wait_for_request(Duration::from_millis(30));
    assert!(start.elapsed() >= Duration::from_millis(30), "waited {:?}", start.elapsed());

    let (request, mut answer) = hub.request(Cmd::Status { reset_peak: false });
    let sender = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        tx.send(request).unwrap();
        tx
    });
    let start = Instant::now();
    hub.wait_for_request(Duration::from_secs(60));
    assert!(start.elapsed() < Duration::from_secs(30), "waited {:?}", start.elapsed());
    assert!(answer.try_recv().is_err(), "answered before the poll");
    hub.poll(&mut cpu);
    assert!(matches!(answer.try_recv().map(|a| a.reply), Ok(Reply::Json(_))));

    drop(sender.join().unwrap());
    let start = Instant::now();
    hub.wait_for_request(Duration::from_millis(30));
    assert!(start.elapsed() >= Duration::from_millis(30), "waited {:?}", start.elapsed());
}

fn reply(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd) -> Result<Value, (u16, String)> {
    match handle(cpu, hub, cmd) {
        Reply::Json(v) => Ok(v),
        Reply::Error(code, e) => Err((code, e)),
        Reply::ErrorJson(code, v) => Err((code, v.to_string())),
        _ => panic!("no JSON reply"),
    }
}

fn write(addr: &str, data: &[u8], expect: Option<&[u8]>) -> Cmd {
    Cmd::WriteMem { addr: addr.into(), data: data.to_vec(), expect: expect.map(<[u8]>::to_vec) }
}

#[test]
fn a_write_reports_the_bytes_it_replaced() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    cpu.bus.write_8(0x2000, 0xCD);
    cpu.bus.write_8(0x2001, 0xAB);
    let done = reply(&mut cpu, &mut hub, write("0200:0000", &[0x21, 0x43], None)).unwrap();
    assert_eq!((done["old"].as_str(), done["new"].as_str()), (Some("CD AB"), Some("21 43")));
}

#[test]
fn a_write_expecting_other_bytes_writes_nothing() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    cpu.bus.write_8(0x2000, 0xCD);
    cpu.bus.write_8(0x2001, 0xAB);
    let refused = reply(&mut cpu, &mut hub, write("2000", &[0x21, 0x43], Some(&[0x34, 0x12]))).unwrap_err();
    assert_eq!(refused.0, 409);
    assert!(refused.1.contains(r#""found":"CD AB""#), "{}", refused.1);
    assert!(refused.1.contains(r#""expected":"34 12""#), "{}", refused.1);
    assert_eq!((cpu.bus.peek_8(0x2000), cpu.bus.peek_8(0x2001)), (0xCD, 0xAB));
    let done = reply(&mut cpu, &mut hub, write("2000", &[0x21, 0x43], Some(&[0xCD, 0xAB]))).unwrap();
    assert_eq!(done["new"], "21 43");
    let short = reply(&mut cpu, &mut hub, write("2000", &[0x21, 0x43], Some(&[0x21]))).unwrap_err();
    assert_eq!(short.0, 400, "expect is as long as the data");
}

/// A .COM program: MOV AX,1234h; MOV BX,5678h; MOV AX,[0110h];
/// MOV AX,4C00h; INT 21h; and the word ABCDh at 0110h.
const PROBE: &str = "B83412BB7856A11001B8004CCD210000CDAB";

/// A .COM program that divides by zero: XOR AX,AX; DIV AL.
const CRASH: [u8; 4] = [0x31, 0xC0, 0xF6, 0xF0];

/// A machine at the prompt with PROBE.COM on C:, and a hub with no
/// server, which takes its commands from `send`.
fn machine(name: &str) -> (Box<Cpu>, DebugHub) {
    let dir = crate::test_dir::path(&format!("debug-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let code: Vec<u8> = (0..PROBE.len()).step_by(2).map(|i| u8::from_str_radix(&PROBE[i..i + 2], 16).unwrap()).collect();
    std::fs::write(dir.join("PROBE.COM"), code).unwrap();
    std::fs::write(dir.join("CRASH.COM"), CRASH).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.load_shell();
    // Polled as the server's is; this one's commands come from `send`.
    let mut hub = DebugHub::for_tests(&cpu);
    run(&mut cpu, &mut hub, 20);
    assert!(cpu.shell_idle(), "the shell waits at its prompt");
    (cpu, hub)
}

/// Run `frames` frames of a few thousand instructions, as the main loop
/// does: the hub's requests first, nothing while it is paused.
fn run(cpu: &mut Cpu, hub: &mut DebugHub, frames: usize) {
    for _ in 0..frames {
        hub.poll(cpu);
        if hub.paused {
            continue;
        }
        let hot = hub.begin_batch(cpu);
        let end = cpu.bus.clock.icount + 5000;
        cpu.bus.start_batch(end);
        while cpu.bus.clock.icount < end {
            match exec::run_batch(cpu, hub, hot) {
                StopReason::BatchEnd | StopReason::Paused | StopReason::Exit | StopReason::Hook => break,
                StopReason::ShellReloaded => cpu.bus.start_batch(end),
            }
        }
        hub.end_batch(cpu);
    }
}

/// A request sent to the hub: what the server waits for after the
/// hub's answer, and the answer.
struct Sent {
    wait: Wait,
    rx: oneshot::Receiver<Answer>,
}

enum Wait {
    /// Nothing: the answer is the reply.
    No,
    /// The end of the operation the request started.
    Op,
    /// The stop the machine is in, or the next.
    Stop,
}

fn send(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd) -> Sent {
    let wait = match cmd {
        Cmd::Step { .. } | Cmd::StepOver | Cmd::Run { .. } | Cmd::Call(_) => Wait::Op,
        Cmd::WaitPause => Wait::Stop,
        _ => Wait::No,
    };
    let (request, rx) = hub.request(cmd);
    hub.handle(cpu, request);
    Sent { wait, rx }
}

/// How operation `op` ended, as the server tells it: the stop, a run's
/// program, or its failure. None while it is pending.
fn op_reply(hub: &DebugHub, op: u64) -> Option<Result<Value, (u16, String)>> {
    hub.with_journal(|j| {
        let OpLookup::Found(found) = j.op(op) else { panic!("no operation {}", op) };
        let end = found.end_seq.and_then(|s| j.get(s)).map(|e| e.value()).unwrap_or(Value::Null);
        match found.state {
            OpState::Pending => None,
            OpState::Stopped => Some(Ok(end)),
            OpState::Done => Some(Ok(serde_json::json!({"ok": true, "program": end["program"]}))),
            OpState::Failed => Some(Err(found.error.clone().unwrap())),
            OpState::Cancelled => Some(Err((409, end.to_string()))),
            OpState::Superseded => Some(Err((409, "superseded".into()))),
        }
    })
    .unwrap()
}

/// The first `paused` entry after `after`.
fn stop_after(hub: &DebugHub, after: u64) -> Option<Value> {
    entries(hub).into_iter().find(|e| e["type"] == "paused" && e["seq"].as_u64() > Some(after))
}

/// The reply to a command, after running up to `frames` frames for it
/// and what the server waits for after the hub's answer.
fn answer(cpu: &mut Cpu, hub: &mut DebugHub, mut sent: Sent, frames: usize) -> Result<Value, (u16, String)> {
    let mut frame = 0;
    let answer = loop {
        match sent.rx.try_recv() {
            Ok(answer) => break answer,
            Err(_) if frame < frames => run(cpu, hub, 1),
            Err(_) => panic!("no answer in {} frames", frames),
        }
        frame += 1;
    };
    let value = match answer.reply {
        Reply::Json(v) => v,
        Reply::Error(code, e) => return Err((code, e)),
        Reply::ErrorJson(code, v) => return Err((code, v.to_string())),
        _ => panic!("not a JSON reply"),
    };
    loop {
        let done = match sent.wait {
            Wait::No => Some(Ok(value.clone())),
            Wait::Op => op_reply(hub, answer.meta.op.expect("an operation")),
            Wait::Stop if value["paused"] == true => Some(Ok(value.clone())),
            Wait::Stop => stop_after(hub, answer.meta.last).map(Ok),
        };
        match done {
            Some(done) => return done,
            None if frame < frames => run(cpu, hub, 1),
            None => panic!("no end in {} frames", frames),
        }
        frame += 1;
    }
}

fn ask(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd, frames: usize) -> Result<Value, (u16, String)> {
    let rx = send(cpu, hub, cmd);
    answer(cpu, hub, rx, frames)
}

fn break_on(program_start: Option<bool>, program_exit: Option<bool>) -> Cmd {
    Cmd::BreakOn { exceptions: None, clear_exceptions: None, mode_switch: None, program_start, program_exit }
}

#[test]
fn run_stops_at_the_program_s_entry_point() {
    let (mut cpu, mut hub) = machine("entry");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false });
    let stop = answer(&mut cpu, &mut hub, rx, 50).unwrap();
    assert_eq!(stop["reason"], "program_start");
    assert_eq!(stop["program"]["name"], "PROBE.COM");
    assert_eq!(stop["registers"]["ip"], "0100");
    assert_eq!(stop["program"]["entry"], format!("{}:0100", stop["registers"]["cs"].as_str().unwrap()));
    assert!(hub.paused);
    // Nothing of the program ran: AX is what DOS starts it with.
    assert_eq!(cpu.ax(), 0);
}

#[test]
fn a_program_s_end_stops_the_machine_with_its_exit_code() {
    let (mut cpu, mut hub) = machine("exit");
    ask(&mut cpu, &mut hub, break_on(None, Some(true)), 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false }, 50).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    let stop = ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    assert_eq!(stop["reason"], "program_exit");
    assert!(hub.paused);
    assert_eq!(stop["exit"], serde_json::json!({"name": "PROBE.COM", "code": 0, "resident": false, "aborted": false}));
}

#[test]
fn a_program_the_emulator_ends_stops_the_machine_with_no_exit_code() {
    let (mut cpu, mut hub) = machine("abort");
    ask(&mut cpu, &mut hub, break_on(None, Some(true)), 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Run { command: "CRASH.COM".into(), stop_at_entry: true, queue: false }, 50).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    let stop = ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    assert_eq!(stop["reason"], "program_exit");
    assert_eq!(stop["exit"], serde_json::json!({"name": "CRASH.COM", "code": null, "resident": false, "aborted": true}));
    // The next program's own exit is told apart again.
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    run(&mut cpu, &mut hub, 20);
    ask(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false }, 50).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    let stop = ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    assert_eq!(stop["exit"]["aborted"], false);
}

#[test]
fn a_batch_file_s_program_stops_at_its_end_before_the_next_line() {
    let (mut cpu, mut hub) = machine("batch");
    ask(&mut cpu, &mut hub, break_on(None, Some(true)), 0).unwrap();
    // The shell runs the next line right after the first program ends,
    // with no instruction of the machine's in between.
    cpu.queue_batch_lines(["PROBE.COM", "CRASH.COM"]);
    let stop = ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    assert_eq!(stop["reason"], "program_exit");
    assert_eq!(stop["exit"]["name"], "PROBE.COM");
    assert!(cpu.shell_idle() && cpu.program.is_empty(), "back at the prompt, CRASH.COM not started");
}

#[test]
fn run_without_stopping_answers_once_the_program_started() {
    let (mut cpu, mut hub) = machine("started");
    let started = ask(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: false, queue: false }, 50).unwrap();
    assert_eq!(started["program"]["name"], "PROBE.COM");
    assert!(!hub.paused);
    run(&mut cpu, &mut hub, 20);
    assert_eq!(super::status::exit_json(&cpu)["name"], "PROBE.COM", "the status shows how it ended");
}

#[test]
fn every_program_start_stops_while_asked_to() {
    let (mut cpu, mut hub) = machine("every");
    ask(&mut cpu, &mut hub, break_on(Some(true), None), 0).unwrap();
    cpu.queue_batch_lines(["PROBE.COM"]);
    let stop = ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    assert_eq!((stop["reason"].as_str(), stop["registers"]["ip"].as_str()), (Some("program_start"), Some("0100")));
}

#[test]
fn run_refuses_a_command_line_that_starts_no_program() {
    let (mut cpu, mut hub) = machine("none");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "NOSUCH.EXE".into(), stop_at_entry: true, queue: false });
    assert_eq!(answer(&mut cpu, &mut hub, rx, 50).unwrap_err().0, 422);
    assert!(!hub.paused && !hub.start_once, "no stop is left armed");
}

#[test]
fn run_waits_for_the_prompt() {
    let (mut cpu, mut hub) = machine("busy");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false });
    answer(&mut cpu, &mut hub, rx, 50).unwrap();
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false });
    assert_eq!(answer(&mut cpu, &mut hub, rx, 0).unwrap_err().0, 409, "a program is running");
}

#[test]
fn a_queued_run_waits_for_the_batch_lines_before_it() {
    let (mut cpu, mut hub) = machine("queued");
    // A batch file runs, as AUTOEXEC.BAT does at startup.
    cpu.batch.append_file("AUTOEXEC", b"@echo off\r\nPROBE.COM\r\n", "");
    let refused = send(&mut cpu, &mut hub, Cmd::Run { command: "CRASH.COM".into(), stop_at_entry: true, queue: false });
    assert_eq!(answer(&mut cpu, &mut hub, refused, 0).unwrap_err().0, 409, "busy without queue");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "CRASH.COM".into(), stop_at_entry: true, queue: true });
    let stop = answer(&mut cpu, &mut hub, rx, 50).unwrap();
    // PROBE.COM's start didn't take the run's stop.
    assert_eq!((stop["reason"].as_str(), stop["program"]["name"].as_str()), (Some("program_start"), Some("CRASH.COM")));
    assert_eq!(cpu.programs.started, 2);
    let started: Vec<Value> = entries_of(&hub, "program_started").iter().map(|e| e["program"]["name"].clone()).collect();
    assert_eq!(started, ["PROBE.COM", "CRASH.COM"]);
    assert_eq!(entries_of(&hub, "resumed").last().unwrap()["queued"], true);
}

#[test]
fn a_queued_run_without_stopping_answers_with_its_own_program() {
    let (mut cpu, mut hub) = machine("queued-started");
    cpu.batch.append_file("AUTOEXEC", b"PROBE.COM\r\n", "");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "CRASH.COM".into(), stop_at_entry: false, queue: true });
    let started = answer(&mut cpu, &mut hub, rx, 50).unwrap();
    assert_eq!(started["program"]["name"], "CRASH.COM");
}

#[test]
fn a_queued_run_leaves_the_batch_file_s_program_without_the_hook() {
    let (mut cpu, mut hub) = machine("queued-hook");
    let dir = crate::test_dir::path("debug-queued-hook");
    // mov cx,FFFFh; loop $; mov ax,4C00h; int 21h: a few frames' work.
    std::fs::write(dir.join("SPIN.COM"), [0xB9, 0xFF, 0xFF, 0xE2, 0xFE, 0xB8, 0x00, 0x4C, 0xCD, 0x21]).unwrap();
    cpu.batch.append_file("AUTOEXEC", b"@echo off\r\nSPIN.COM\r\n", "");
    let mut sent = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: true });
    let op = sent.rx.try_recv().expect("an answer at once").meta.op.expect("an operation");
    let (mut cold, mut stop) = (0, None);
    for _ in 0..100 {
        if let Some(end) = op_reply(&hub, op) {
            stop = Some(end.unwrap());
            break;
        }
        if cpu.programs.running > 0 && !cpu.in_shell_code() && !hub.begin_batch(&cpu) {
            cold += 1;
        }
        run(&mut cpu, &mut hub, 1);
    }
    assert!(cold > 0, "SPIN.COM runs without the per-instruction hook");
    let stop = stop.expect("the run ended");
    assert_eq!((stop["reason"].as_str(), stop["program"]["name"].as_str()), (Some("program_start"), Some("PROBE.COM")));
    let started: Vec<Value> = entries_of(&hub, "program_started").iter().map(|e| e["program"]["name"].clone()).collect();
    assert_eq!(started, ["SPIN.COM", "PROBE.COM"]);
}

#[test]
fn a_queued_run_at_an_idle_prompt_runs_at_once() {
    let (mut cpu, mut hub) = machine("queued-idle");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: true });
    let stop = answer(&mut cpu, &mut hub, rx, 50).unwrap();
    assert_eq!(stop["program"]["name"], "PROBE.COM");
    assert_eq!(entries_of(&hub, "resumed").last().unwrap()["queued"], false);
}

#[test]
fn a_queued_run_dropped_with_its_batch_lines_fails() {
    let (mut cpu, mut hub) = machine("queued-dropped");
    cpu.batch.append_file("AUTOEXEC", b"PAUSE\r\n", "");
    let rx = send(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: true });
    run(&mut cpu, &mut hub, 20);
    assert!(cpu.shell_wait.is_some(), "PAUSE waits for a key");
    // Ctrl+C at PAUSE ends the batch files, the run's line with them.
    cpu.batch.clear();
    cpu.shell_wait = None;
    let failed = answer(&mut cpu, &mut hub, rx, 50).unwrap_err();
    assert_eq!(failed.0, 422, "{}", failed.1);
    assert!(hub.run_wait.is_none() && !hub.start_once);
}

#[test]
fn reboot_shell_drops_the_batch_file_too() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    cpu.load_shell();
    cpu.queue_batch_lines(["GAME.EXE", "EXIT"]);
    let reply = handle(&mut cpu, &mut hub, Cmd::RebootShell);
    assert!(matches!(reply, Reply::Json(_)));
    assert_eq!(cpu.state, CpuState::RebootShell);
    assert!(hub.take_closed_program(), "the front end releases its part");
    // Run the shell's reload and what would come after it: without the
    // fix, the batch's EXIT runs and asks to turn the machine off.
    let mut reloaded = false;
    for _ in 0..200 {
        let end = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(end);
        match exec::run_batch(&mut cpu, &mut exec::NoHook, false) {
            StopReason::ShellReloaded => reloaded = true,
            StopReason::Exit => panic!("EXIT ran after the reload"),
            _ => {}
        }
    }
    assert!(reloaded, "the shell reloads");
    assert!(!cpu.bus.exit_requested);
    assert!(!cpu.batch.is_active(), "EXIT must not run after the reload");
}

/// Pause the machine, as the main loop does: its stop is told at the
/// end of the frame.
fn pause(cpu: &mut Cpu, hub: &mut DebugHub) {
    let rx = send(cpu, hub, Cmd::Pause);
    hub.end_batch(cpu);
    answer(cpu, hub, rx, 0).unwrap();
    assert!(hub.paused);
}

/// Ask to save a state, with strict_match or not, and the requests the
/// front end gets to carry out, with the reply of one refused.
fn state_request(cpu: &mut Cpu, hub: &mut DebugHub, strict_match: bool) -> (usize, Option<(u16, Value)>) {
    let mut sent = send(cpu, hub, Cmd::SaveState { path: "/tmp/x.state".into(), strict_match, check_files: false });
    let taken = take_state_requests(hub).len();
    let refused = match sent.rx.try_recv().map(|a| a.reply) {
        Ok(Reply::ErrorJson(code, body)) => Some((code, body)),
        Ok(_) => panic!("not a refusal"),
        Err(_) => None,
    };
    (taken, refused)
}

/// The save states the front end gets to save or load now.
fn take_state_requests(hub: &mut DebugHub) -> Vec<StateRequest> {
    std::iter::from_fn(|| {
        let request = hub.next_state_request();
        hub.finish();
        request
    })
    .collect()
}

#[test]
fn a_strict_match_save_or_load_is_done_only_while_the_machine_is_paused() {
    let (mut cpu, mut hub) = machine("strict-match");
    let (taken, refused) = state_request(&mut cpu, &mut hub, true);
    let (code, body) = refused.expect("refused while running");
    assert_eq!((taken, code), (0, 409));
    assert!(body["error"].as_str().unwrap().contains("pause it first"), "{}", body);

    pause(&mut cpu, &mut hub);
    let (taken, refused) = state_request(&mut cpu, &mut hub, true);
    assert_eq!((taken, refused.is_none()), (1, true), "paused with nothing pending");

    // A step sent with it, in the same frame, starts the machine first.
    let strict = Cmd::SaveState { path: "/tmp/x.state".into(), strict_match: true, check_files: false };
    let _save = send(&mut cpu, &mut hub, strict);
    let _step = send(&mut cpu, &mut hub, Cmd::Step { count: 1 });
    assert!(take_state_requests(&mut hub).is_empty(), "refused: the step is under way");

    // Queued input goes on being typed while paused: a save waits for
    // it, and a load drops it.
    let (mut cpu, mut hub) = machine("strict-match-input");
    pause(&mut cpu, &mut hub);
    hub.input.push_back(LowInput::Wait(std::time::Duration::from_secs(60)));
    let (taken, refused) = state_request(&mut cpu, &mut hub, true);
    let (code, body) = refused.expect("refused with input queued");
    assert_eq!((taken, code), (0, 409));
    assert!(body["error"].as_str().unwrap().contains("queued input"), "{}", body);
    let _load = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: true, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    assert_eq!(take_state_requests(&mut hub).len(), 1, "a load drops the input");
}

#[test]
fn input_whose_last_wait_is_under_way_is_still_being_typed() {
    let (mut cpu, mut hub) = machine("strict-match-wait");
    pause(&mut cpu, &mut hub);
    let op = started_op(&mut cpu, &mut hub, Cmd::Input { events: vec![InputEvent::Wait { ms: 60_000 }], wait: false });
    // The wait starts: only the end of the request is left in the queue.
    run(&mut cpu, &mut hub, 3);
    assert_eq!(op_state(&hub, op).state, OpState::Pending);
    let (taken, refused) = state_request(&mut cpu, &mut hub, true);
    let (code, body) = refused.expect("refused while the input's operation is pending");
    assert_eq!((taken, code, body["input_queued"].as_u64()), (0, 409, Some(1)), "{}", body);
    let read = journal_state(&hub).0;
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read));
    assert_eq!(refused.unwrap_err().1["precondition"], "state");
}

#[test]
fn a_plain_save_or_load_is_done_running_or_not() {
    let (mut cpu, mut hub) = machine("no-strict-match");
    let (taken, refused) = state_request(&mut cpu, &mut hub, false);
    assert_eq!((taken, refused.is_none()), (1, true), "taken while running");

    // Sent with a strict-match save while running: only that save is refused.
    let mut strict = send(&mut cpu, &mut hub, Cmd::SaveState { path: "/tmp/a.state".into(), strict_match: true, check_files: false });
    let _plain = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/b.state".into(), strict_match: false, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    let taken = take_state_requests(&mut hub);
    assert_eq!(taken.iter().map(|r| (r.load, r.strict_match)).collect::<Vec<_>>(), [(true, false)]);
    assert!(matches!(strict.rx.try_recv().map(|a| a.reply), Ok(Reply::ErrorJson(409, _))));
}

#[test]
fn a_loaded_state_leaves_no_breakpoint_watchpoint_or_stop_from_before() {
    let (mut cpu, mut hub) = machine("reset");
    pause(&mut cpu, &mut hub);
    ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: "0100:0000".into(), once: false }, 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::AddWatchpoint { addr: "0200:0000".into(), len: 2 }, 0).unwrap();
    let ret = super::overrides::Ret::Near;
    ask(&mut cpu, &mut hub, Cmd::AddOverride { addr: "0300:0000".into(), ret, pop: 0, code: None, name: None }, 0).unwrap();
    let on = Cmd::BreakOn { exceptions: Some(1), clear_exceptions: None, mode_switch: Some(true), program_start: None, program_exit: Some(true) };
    ask(&mut cpu, &mut hub, on, 0).unwrap();
    hub.temp_breakpoint = Some(super::pm::Spot::Phys(0x1234));
    let typed = Cmd::Input { events: vec![InputEvent::Wait { ms: 60_000 }], wait: true };
    let sent = send(&mut cpu, &mut hub, typed);
    answer(&mut cpu, &mut hub, sent, 0).unwrap();
    hub.key_down(&mut cpu, super::keys::lookup("a").unwrap(), b'a');

    let (cleared, cancelled) = hub.reset_after_load(&cpu);
    assert_eq!(
        cleared,
        serde_json::json!({
            "breakpoints": 1, "watchpoints": 1, "overrides": 1, "break_on": ["exceptions", "mode_switch", "program_exit"],
            "run_to": true, "step": false, "pause_waits": 0, "run": false, "input": 1, "held_keys": 1, "until_ms": false,
            "until_wait": false,
        })
    );
    let queued = entries_of(&hub, "input_queued");
    assert_eq!(cancelled, [queued[0]["cause"].as_u64().unwrap()], "the input's operation is cancelled");
    // The key is forgotten: no key-up reaches the restored machine.
    let before = cpu.bus.kbc.pending();
    hub.release_keys(&mut cpu);
    assert_eq!(cpu.bus.kbc.pending(), before, "no break code after the load");
    assert!(!hub.begin_batch(&cpu), "nothing is left to stop the machine");
    assert!(hub.paused, "the machine stays paused");
    let listed = ask(&mut cpu, &mut hub, Cmd::ListBreakpoints, 0).unwrap();
    assert_eq!(listed["breakpoints"].as_array().map(Vec::len), Some(0), "{}", listed);
}

#[test]
fn the_cache_hit_rate_starts_again_after_a_load() {
    let (_cpu, mut hub) = machine("cache-rate");
    hub.stats.cache_mark = (100, 50);
    hub.stats.window_start = std::time::Instant::now() - std::time::Duration::from_secs(2);
    // A loaded state put in a new decode cache, counting from zero.
    hub.record_batch(0, std::time::Duration::ZERO, 10, 5);
    assert!((hub.stats.cache_hit_rate - 10.0 / 15.0).abs() < 1e-9, "{}", hub.stats.cache_hit_rate);
    assert_eq!(hub.stats.cache_mark, (10, 5));
}

/// The scan codes of the keys going down to type `c`.
fn scans(c: char, layout: &str) -> Vec<u8> {
    let mut out = Vec::new();
    keys_for_char(c, Layout::by_code(layout).unwrap(), &mut out).unwrap();
    out.iter()
        .filter_map(|ev| match ev {
            LowInput::KeyDown { key, .. } => Some(key.scan),
            LowInput::Char(byte) => Some(*byte),
            _ => None,
        })
        .collect()
}

#[test]
fn text_is_typed_on_the_layout_s_keys() {
    assert_eq!(scans('y', "gr"), [0x2C]);
    assert_eq!(scans('y', "us"), [0x15]);
    assert_eq!(scans(':', "gr"), [0x2A, 0x34], "Shift and the period key");
    assert_eq!(scans('\\', "gr"), [0x38, 0x0C], "AltGr and the ß key");
    assert_eq!(scans('ä', "gr"), [0x28]);
    // A character no key types comes as a keystroke of its own.
    assert_eq!(scans('é', "us"), [0x82]);
    assert_eq!(scans('\n', "fr"), [0x1C]);
}

#[test]
fn step_over_runs_calls_interrupts_loops_and_repeats() {
    // CALL rel16, CALL [BX], INT 21h, INT3, LOOP, REP MOVSB, REPNE SCASB.
    assert_eq!(step_over_len(&[0xE8, 0x10, 0x00, 0x90], false), Some(3));
    assert_eq!(step_over_len(&[0xFF, 0x17, 0x90], false), Some(2));
    assert_eq!(step_over_len(&[0xCD, 0x21, 0x90], false), Some(2));
    assert_eq!(step_over_len(&[0xCC, 0x90], false), Some(1));
    assert_eq!(step_over_len(&[0xE2, 0xFE, 0x90], false), Some(2));
    assert_eq!(step_over_len(&[0xF3, 0xA4, 0x90], false), Some(2));
    assert_eq!(step_over_len(&[0xF2, 0xAE, 0x90], false), Some(2));
    // CALL rel32 in 32-bit code.
    assert_eq!(step_over_len(&[0xE8, 0, 0, 0, 0, 0x90], true), Some(5));
}

#[test]
fn other_instructions_just_step() {
    // MOV AX,1234h; JMP short; MOVSB without REP; the emulator's traps.
    assert_eq!(step_over_len(&[0xB8, 0x34, 0x12], false), None);
    assert_eq!(step_over_len(&[0xEB, 0xFE], false), None);
    assert_eq!(step_over_len(&[0xA4], false), None);
    assert_eq!(step_over_len(&[0xFE, 0x38, 0x21], false), None);
    assert_eq!(step_over_len(&[0xFE, 0x39, 0x08], false), None);
}

/// A machine at the prompt in deterministic mode, paused at the start
/// as the front end has it, with PROBE.COM on C:.
fn deterministic_machine(name: &str) -> (Box<Cpu>, DebugHub, Deterministic) {
    let mode = Deterministic::new(rust_dos::deterministic::default_start());
    let dir = crate::test_dir::path(&format!("det-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let code: Vec<u8> = (0..PROBE.len()).step_by(2).map(|i| u8::from_str_radix(&PROBE[i..i + 2], 16).unwrap()).collect();
    std::fs::write(dir.join("PROBE.COM"), code).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.set_cycles_per_ms(3000);
    cpu.load_shell();
    let mut hub = DebugHub::for_tests(&cpu);
    hub.deterministic = Some(mode.start);
    hub.pause_at_start(&cpu);
    (cpu, hub, mode)
}

/// Run `frames` host frames of about `frame_ms` emulated milliseconds,
/// as the main loop does in deterministic mode.
fn run_deterministic(cpu: &mut Cpu, hub: &mut DebugHub, mode: &mut Deterministic, frames: usize, frame_ms: u64) {
    for _ in 0..frames {
        hub.poll(cpu);
        if hub.paused {
            continue;
        }
        let hot = hub.begin_batch(cpu);
        let target = cpu.bus.clock.icount_at_ns(cpu.bus.clock.now_ns() + frame_ms * 1_000_000);
        let end = mode.frame_end(cpu, target);
        hub.run_deterministic(cpu, mode, hot, end, |cpu, hub, reached| {
            if reached.tick {
                hub.feed_input(cpu);
            }
        });
        hub.end_batch(cpu);
    }
}

fn typed(text: &str) -> Cmd {
    Cmd::Input { events: vec![InputEvent::Type { text: text.into(), delay_ms: None }], wait: false }
}

/// Type PROBE at the prompt and run to 2 s of emulated time, in host
/// frames of `frame_ms`: the instructions executed, and memory.
fn typed_run(name: &str, frame_ms: u64) -> (u64, Vec<u8>, Vec<Value>) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    reply(&mut cpu, &mut hub, typed("PROBE\n")).unwrap();
    let resumed = reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(2000) }).unwrap();
    assert_eq!(resumed["paused"], false);
    run_deterministic(&mut cpu, &mut hub, &mut mode, 1000, frame_ms);
    assert!(hub.paused, "stopped at until_ms");
    assert_eq!(cpu.bus.clock.now_ns() / 1_000_000, 2000);
    assert_eq!(cpu.programs.started, 1, "PROBE ran");
    let stop = entries_of(&hub, "paused").pop().unwrap();
    // At the first instruction boundary past 2 s.
    assert_eq!((stop["reason"].as_str(), stop["emu_ns"].as_u64().map(|ns| ns / 1_000_000)), (Some("time"), Some(2000)));
    // The journal, but for the host's time.
    let journal = entries(&hub)
        .into_iter()
        .map(|mut e| {
            e.as_object_mut().unwrap().remove("t_ms");
            e
        })
        .collect();
    (cpu.executed, cpu.bus.ram().to_vec(), journal)
}

/// Run T.BAT, whose CONFIG -SET asks for a setting, to 2 s of emulated
/// time in host frames of `frame_ms`, with a frontend that takes the
/// settings after each frame as the main loop does: when it took them,
/// and the instructions executed.
fn config_set_run(name: &str, frame_ms: u64) -> (u64, u64) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    let bat = "@echo off\r\nconfig -set composite=on\r\necho after\r\n";
    std::fs::write(crate::test_dir::path(&format!("det-{name}")).join("T.BAT"), bat).unwrap();
    reply(&mut cpu, &mut hub, typed("T\n")).unwrap();
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(2000) }).unwrap();
    let mut taken = None;
    for _ in 0..1000 {
        run_deterministic(&mut cpu, &mut hub, &mut mode, 1, frame_ms);
        if !rust_dos::shell::take_settings(&mut cpu).is_empty() {
            taken = Some(cpu.bus.clock.now_ns());
        }
        if hub.paused {
            break;
        }
    }
    (taken.expect("CONFIG -SET asked for a setting"), cpu.executed)
}

/// The frontend takes CONFIG -SET's settings at the same emulated time in
/// host frames of any size, so the batch file goes on at the same time.
#[test]
fn config_set_is_taken_at_the_same_time_whatever_the_frames() {
    let a = config_set_run("config-a", 16);
    let b = config_set_run("config-b", 41);
    assert_eq!(a, b);
}

#[test]
fn deterministic_input_gives_the_same_run_whatever_the_frames() {
    let a = typed_run("a", 16);
    let b = typed_run("b", 41);
    assert_eq!(a.0, b.0);
    assert!(a.1 == b.1, "the same memory");
    assert_eq!(a.2, b.2, "the same journal");
    assert!(a.2.iter().any(|e| e["type"] == "input_delivered") && a.2.iter().any(|e| e["type"] == "program_started"));
}

/// From the startup pause, with a batch file busy at the prompt as
/// AUTOEXEC.BAT is: a queued `run` of TARGET.COM resumes the machine
/// and stops at its entry. Run in host frames of `frame_ms`: the stop,
/// the instructions executed, and the journal but for the host's time.
fn queued_run(name: &str, frame_ms: u64) -> (Value, u64, Vec<Value>) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    let dir = crate::test_dir::path(&format!("det-{name}"));
    std::fs::write(dir.join("TARGET.COM"), CRASH).unwrap();
    cpu.batch.append_file("AUTOEXEC", b"@echo off\r\nPROBE.COM\r\necho ready\r\n", "");
    assert!(hub.paused, "paused at the start");
    let busy = Cmd::Run { command: "TARGET.COM".into(), stop_at_entry: true, queue: false };
    assert_eq!(reply(&mut cpu, &mut hub, busy).unwrap_err().0, 409, "busy with the batch file");
    let mut sent = send(&mut cpu, &mut hub, Cmd::Run { command: "TARGET.COM".into(), stop_at_entry: true, queue: true });
    let answer = sent.rx.try_recv().expect("an answer at once");
    assert!(matches!(answer.reply, Reply::Json(_)), "accepted");
    let op = answer.meta.op.expect("an operation");
    let mut stop = None;
    for _ in 0..1000 {
        if let Some(end) = op_reply(&hub, op) {
            stop = Some(end.unwrap());
            break;
        }
        run_deterministic(&mut cpu, &mut hub, &mut mode, 1, frame_ms);
    }
    let mut stop = stop.expect("the run ended");
    stop.as_object_mut().unwrap().remove("t_ms");
    assert!(hub.paused);
    let journal = entries(&hub)
        .into_iter()
        .map(|mut e| {
            e.as_object_mut().unwrap().remove("t_ms");
            e
        })
        .collect();
    (stop, cpu.executed, journal)
}

#[test]
fn a_paused_deterministic_machine_resumes_into_a_queued_run_the_same_whatever_the_frames() {
    let a = queued_run("queued-a", 16);
    let b = queued_run("queued-b", 41);
    let (stop, ..) = &a;
    assert_eq!((stop["reason"].as_str(), stop["program"]["name"].as_str()), (Some("program_start"), Some("TARGET.COM")));
    assert_eq!(stop["registers"]["ip"], "0100", "nothing of it ran");
    assert!(a.2.iter().any(|e| e["type"] == "program_started" && e["program"]["name"] == "PROBE.COM"), "after the batch file's program");
    assert_eq!(a.1, b.1, "the same instructions");
    assert_eq!(a.0, b.0, "the same stop");
    assert_eq!(a.2, b.2, "the same journal");
}

/// Carry out the save states asked for, in memory, as the
/// deterministic front end does.
fn carry_out_states(cpu: &mut Cpu, hub: &mut DebugHub, mode: &mut Deterministic, saved: &mut Option<Vec<u8>>) {
    while let Some(request) = hub.next_state_request() {
        let result = if request.load {
            rust_dos::savestate::machine::load(cpu, saved.as_ref().unwrap()).unwrap();
            mode.resync(cpu);
            Ok(serde_json::json!({"loaded": true}))
        } else {
            *saved = Some(rust_dos::savestate::machine::save(cpu));
            Ok(serde_json::json!({"saved": true}))
        };
        hub.state_done(cpu, request, result);
    }
}

/// A session in deterministic mode, in host frames whose emulated
/// lengths come from `frames`: typed input with waits, a strict-match
/// save and load, and a rewind. The instructions executed, memory and
/// the journal but for the host's time.
fn session(name: &str, frames: &[u64]) -> (u64, Vec<u8>, Vec<Value>) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    let mut saved = None;
    let mut next = frames.iter().copied().cycle();
    let mut go = |cpu: &mut Cpu, hub: &mut DebugHub, mode: &mut Deterministic, until_ms: u64| {
        reply(cpu, hub, Cmd::Resume { until: None, until_ms: Some(until_ms) }).unwrap();
        for _ in 0..100_000 {
            if hub.paused {
                break;
            }
            run_deterministic(cpu, hub, mode, 1, next.next().unwrap());
        }
        assert!(hub.paused && cpu.bus.clock.now_ns() / 1_000_000 == until_ms, "{}: at {} ms", name, until_ms);
    };
    let wait = |ms| InputEvent::Wait { ms };
    let ty = |text: &str| InputEvent::Type { text: text.into(), delay_ms: Some(30) };
    reply(&mut cpu, &mut hub, Cmd::Input { events: vec![wait(120), ty("PROBE"), wait(45), ty("\n")], wait: false }).unwrap();
    go(&mut cpu, &mut hub, &mut mode, 900);
    let sent = send(&mut cpu, &mut hub, Cmd::SaveState { path: "s".into(), strict_match: true, check_files: false });
    carry_out_states(&mut cpu, &mut hub, &mut mode, &mut saved);
    answer(&mut cpu, &mut hub, sent, 0).unwrap();
    reply(&mut cpu, &mut hub, Cmd::Input { events: vec![ty("DIR"), wait(70), ty("\n")], wait: false }).unwrap();
    go(&mut cpu, &mut hub, &mut mode, 1600);
    let sent = send(&mut cpu, &mut hub, Cmd::LoadState { path: "s".into(), strict_match: true, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    carry_out_states(&mut cpu, &mut hub, &mut mode, &mut saved);
    answer(&mut cpu, &mut hub, sent, 0).unwrap();
    reply(&mut cpu, &mut hub, Cmd::Input { events: vec![ty("VER\n")], wait: false }).unwrap();
    go(&mut cpu, &mut hub, &mut mode, 1500);
    // A rewind: the front end loads a state and tells the hub after.
    rust_dos::savestate::machine::load(&mut cpu, saved.as_ref().unwrap()).unwrap();
    mode.resync(&cpu);
    hub.state_loaded_elsewhere(&cpu, "rewind");
    reply(&mut cpu, &mut hub, Cmd::Input { events: vec![ty("PROBE\n")], wait: false }).unwrap();
    go(&mut cpu, &mut hub, &mut mode, 2400);
    let journal = entries(&hub)
        .into_iter()
        .map(|mut e| {
            e.as_object_mut().unwrap().remove("t_ms");
            e
        })
        .collect();
    (cpu.executed, cpu.bus.ram().to_vec(), journal)
}

#[test]
fn a_deterministic_session_with_loads_and_a_rewind_is_the_same_whatever_the_frames() {
    let a = session("session-a", &[16]);
    let b = session("session-b", &[41]);
    let c = session("session-c", &[3, 29, 1, 70, 12]);
    for other in [&b, &c] {
        assert_eq!(a.0, other.0, "the same instructions");
        assert!(a.1 == other.1, "the same memory");
        assert_eq!(a.2.len(), other.2.len(), "as many entries");
        for (x, y) in a.2.iter().zip(&other.2) {
            assert_eq!(x, y, "the same journal");
        }
    }
    let kinds: Vec<&str> = a.2.iter().map(|e| e["type"].as_str().unwrap()).collect();
    for kind in ["input_delivered", "state_saved", "state_loaded", "debugger_reset", "program_started"] {
        assert!(kinds.contains(&kind), "{} in {:?}", kind, kinds);
    }
    assert_eq!(a.2.iter().filter(|e| e["type"] == "state_loaded").count(), 2, "the load and the rewind");
}

#[test]
fn deterministic_mode_takes_input_only_while_paused() {
    let (mut cpu, mut hub, _mode) = deterministic_machine("refuse");
    assert!(reply(&mut cpu, &mut hub, typed("x")).is_ok(), "paused at the start");
    let waited = Cmd::Input { events: vec![InputEvent::Type { text: "y".into(), delay_ms: None }], wait: true };
    let held = reply(&mut cpu, &mut hub, waited).unwrap();
    assert_eq!(held["held"], true, "answered at once while paused, not when delivered");
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }).unwrap();
    assert_eq!(reply(&mut cpu, &mut hub, typed("x")).unwrap_err().0, 409);
    let run = Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: false, queue: false };
    assert_eq!(reply(&mut cpu, &mut hub, run).unwrap_err().0, 409, "run while running");
    assert_eq!(reply(&mut cpu, &mut hub, write("0050:0000", &[1], None)).unwrap_err().0, 409, "a memory write while running");
    assert!(reply(&mut cpu, &mut hub, Cmd::GetRegs).is_ok(), "reads still work");
    let passed = reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(0) }).unwrap_err();
    assert_eq!(passed.0, 400, "a time that has passed");
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let refused = reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(5) }).unwrap_err();
    assert_eq!(refused.0, 400, "until_ms needs deterministic mode");
}

/// The body of a 409 refusal, from the request's reply.
fn refusal(sent: &mut Sent) -> Value {
    match sent.rx.try_recv().map(|a| a.reply) {
        Ok(Reply::ErrorJson(409, body)) => body,
        _ => panic!("not refused with 409"),
    }
}

#[test]
fn deterministic_mode_loads_a_state_only_while_paused_and_refuses_as_a_strict_match_save_does() {
    let (mut cpu, mut hub, _mode) = deterministic_machine("state-refuse");
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }).unwrap();

    // A load while running is refused as it arrives, strict match or
    // not, with the body a refused strict-match save has.
    for strict_match in [false, true] {
        let mut load = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/x.state".into(), strict_match, check_files: false, folders: Vec::new(), overlays: Vec::new() });
        let body = refusal(&mut load);
        assert_eq!(body["paused"], false, "{}", body);
        assert_eq!(body["precondition"], "paused", "{}", body);
        assert!(body["error"].as_str().unwrap().contains("deterministic mode"), "{}", body);
    }
    // A strict-match save is refused by its own rule, in the same shape.
    let mut save = send(&mut cpu, &mut hub, Cmd::SaveState { path: "/tmp/x.state".into(), strict_match: true, check_files: false });
    assert!(take_state_requests(&mut hub).is_empty());
    let body = refusal(&mut save);
    assert_eq!(body["paused"], false, "{}", body);
    assert!(body["error"].as_str().unwrap().contains("pause it first"), "{}", body);
    // A plain save changes nothing and is taken while running.
    let _save = send(&mut cpu, &mut hub, Cmd::SaveState { path: "/tmp/x.state".into(), strict_match: false, check_files: false });
    assert_eq!(take_state_requests(&mut hub).len(), 1);

    // A load sent while paused, with a resume in the same frame: the
    // machine runs when the front end would load it, so it is refused.
    pause(&mut cpu, &mut hub);
    let mut load = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: false, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }).unwrap();
    assert!(take_state_requests(&mut hub).is_empty());
    assert_eq!(refusal(&mut load)["paused"], false);

    // Paused with nothing pending, both loads are taken.
    pause(&mut cpu, &mut hub);
    let _plain = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: false, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    let _strict = send(&mut cpu, &mut hub, Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: true, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    assert_eq!(take_state_requests(&mut hub).len(), 2);
}

#[test]
fn a_strict_match_load_drops_a_pending_until_ms_and_input_waiting_on_emulated_time() {
    let (mut cpu, mut hub, mut mode) = deterministic_machine("reset-until");
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(5000) }).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 10, 16);
    pause(&mut cpu, &mut hub);
    let status = reply(&mut cpu, &mut hub, Cmd::Status { reset_peak: false }).unwrap();
    assert_eq!(status["deterministic"]["until_ms"], 5000, "still pending while paused");
    // Input typed on emulated time: a wait under way and keys after it.
    hub.input_wait_ns = Some(cpu.bus.clock.now_ns() + 500_000_000);
    reply(&mut cpu, &mut hub, typed("x")).unwrap();

    let (cleared, _) = hub.reset_after_load(&cpu);
    assert_eq!(cleared["until_ms"], true, "{}", cleared);
    assert!(cleared["input"].as_u64().unwrap() > 0, "{}", cleared);
    assert_eq!((hub.stop_at_ns, hub.input_wait_ns), (None, None));
    let status = reply(&mut cpu, &mut hub, Cmd::Status { reset_peak: false }).unwrap();
    assert_eq!(status["deterministic"]["until_ms"], serde_json::Value::Null);
    assert!(!hub.begin_batch(&cpu), "nothing is left to stop the machine");

    // Run on past 5 s: no stop at the old time.
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 700, 16);
    assert!(cpu.bus.clock.now_ns() > 5_000_000_000);
    assert!(!hub.paused, "the dropped until_ms didn't stop it");
}

/// The host's frames as `/api/underruns` and `/api/stats` tell them, in ms.
#[test]
fn underruns_and_frame_times_are_told_in_ms() {
    use rust_dos::hostframes::{Phase, Pump};
    use std::time::Duration;

    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut hub = DebugHub::new(None, None, 1000);
    cpu.bus.audio_underruns = 1;
    let host = &mut cpu.bus.host_frames;
    host.lap(Phase::Other);
    host.pump(Pump {
        queued: 441,
        after: 1323,
        target: 882,
        emulated_ns: 0,
        dropped: 0,
    });
    host.lap(Phase::Cpu);
    host.pump(Pump {
        target: 882,
        emulated_ns: 5_000_000,
        ..Pump::default()
    });
    host.frame(Duration::from_millis(16), 0);
    host.frame(Duration::from_millis(32), 0);

    let underruns = reply(&mut cpu, &mut hub, Cmd::Underruns).unwrap();
    assert_eq!(underruns["audio_driver"], Value::Null, "no device here");
    assert_eq!(underruns["events"], 1);
    assert_eq!(underruns["dry_checks"], 1);
    let record = &underruns["log"][0];
    assert_eq!(record["event"], 1);
    assert_eq!(record["queued_before_ms"], 10.0);
    assert_eq!(record["queued_after_ms"], 30.0);
    assert_eq!(record["target_ms"], 20.0);
    assert_eq!(record["dry_checks"], 1);
    assert!(record["gap_ms"].is_number(), "{record}");
    assert!(record["split_ms"]["cpu"].is_number(), "{record}");

    let stats = reply(&mut cpu, &mut hub, Cmd::Stats).unwrap();
    let times = &stats["frame_times"];
    assert_eq!(times["frames"], 2);
    assert_eq!(times["seconds"], 0.048);
    assert_eq!(times["longest_ms"], 32.0);
    assert_eq!(times["p50_ms"], 16.0);
    assert_eq!(times["p99_ms"], 32.0);
    assert_eq!(stats["fps_cap"]["shown"], 0, "no frame through the cap yet");

    // A cap of 20: a frame at 50 ms, one held from 55 ms to its turn at
    // 100, and one at 400, from which the turns start again; the one
    // after it shows as it is drawn, and the next waits 40 ms that the
    // turns before wouldn't have asked.
    let cap = cpu.bus.frame_cap.clone();
    cap.set(Some(20));
    cap.shown(50_000_000);
    assert_eq!(cap.wait(55_000_000, None), Some(100_000_000));
    cap.shown(100_000_000);
    cap.shown(400_000_000);
    assert_eq!(cap.wait(405_000_000, None), None);
    cap.shown(405_000_000);
    assert_eq!(cap.wait(410_000_000, None), Some(450_000_000));
    cap.shown(450_000_000);
    let stats = reply(&mut cpu, &mut hub, Cmd::Stats).unwrap();
    let counted = serde_json::json!({
        "shown": 5, "held": 2, "late": 2, "reanchors": 1, "dropped_ms": 40.0,
    });
    assert_eq!(stats["fps_cap"], counted);

    let frames = reply(&mut cpu, &mut hub, Cmd::Frames { after: 1 }).unwrap();
    assert_eq!(frames["count"], 2);
    assert_eq!(frames["first"], 1);
    assert_eq!(frames["ms"], serde_json::json!([32.0]));
    assert_eq!(frames["end_ms"], serde_json::json!([0.0]));
}

// ----- the journal --------------------------------------------------------

/// The answer to `cmd` sent with `If-State-Seq: if_state`: the reply's
/// JSON or the error's status and body, and the journal's state.
fn ask_guarded(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd, if_state: Option<u64>) -> (Result<Value, (u16, Value)>, super::Meta) {
    let (mut request, mut rx) = hub.request(cmd);
    request.if_state = if_state;
    hub.handle(cpu, request);
    let answer = rx.try_recv().expect("an answer at once");
    let result = match answer.reply {
        Reply::Json(v) => Ok(v),
        Reply::Error(code, e) => Err((code, serde_json::json!({"error": e}))),
        Reply::ErrorJson(code, v) => Err((code, v)),
        _ => panic!("not a JSON reply"),
    };
    (result, answer.meta)
}

/// The journal's state now.
fn journal_state(hub: &DebugHub) -> (u64, Option<u64>, u64) {
    hub.with_journal(|j| (j.state_seq, j.stop_seq, j.last())).unwrap()
}

fn op_state(hub: &DebugHub, op: u64) -> super::journal::Op {
    hub.with_journal(|j| match j.op(op) {
        OpLookup::Found(op) => op.clone(),
        _ => panic!("no operation {}", op),
    })
    .unwrap()
}

/// The request number the answer to a request that started an
/// operation names.
fn started_op(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd) -> u64 {
    let (request, mut rx) = hub.request(cmd);
    let req = request.req;
    hub.handle(cpu, request);
    let answer = rx.try_recv().expect("an answer at once");
    assert!(matches!(answer.reply, Reply::Json(_)), "accepted");
    assert_eq!(answer.meta.op, Some(req));
    req
}

/// Stopped at PROBE.COM's first instruction: its code segment.
fn at_probe_entry(cpu: &mut Cpu, hub: &mut DebugHub) -> String {
    let stop = ask(cpu, hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false }, 50).unwrap();
    stop["registers"]["cs"].as_str().unwrap().to_string()
}

#[test]
fn the_journal_numbers_its_entries_and_follows_the_state() {
    let (mut cpu, mut hub) = machine("journal-numbers");
    let cs = at_probe_entry(&mut cpu, &mut hub);
    ask(&mut cpu, &mut hub, write("0200:0000", &[1, 2], None), 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: format!("{}:0103", cs), once: false }, 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::WaitPause, 50).unwrap();
    let all = entries(&hub);
    assert_eq!(all[0]["type"], "started");
    assert_eq!(all[0]["seq"], 1);
    assert_eq!(all[0]["build"], rust_dos::build_info::json(), "the commit the program was built from");
    for (i, e) in all.iter().enumerate() {
        assert_eq!(e["seq"].as_u64(), Some(i as u64 + 1), "gapless: {}", e);
    }
    let changed = all.iter().rfind(|e| super::Kind::parse(e["type"].as_str().unwrap()).unwrap().changes_state());
    assert_eq!(journal_state(&hub).0, changed.unwrap()["seq"].as_u64().unwrap());
    // A breakpoint is the debugger's own: it changes nothing.
    let set = &entries_of(&hub, "breakpoint_set")[0];
    assert!(set["seq"].as_u64().unwrap() > entries_of(&hub, "memory_written")[0]["seq"].as_u64().unwrap());
}

#[test]
fn a_pause_and_a_resume_in_one_drain_are_told_in_order() {
    let (mut cpu, mut hub) = machine("journal-order");
    let pause = hub.request(Cmd::Pause);
    let resume = hub.request(Cmd::Resume { until: None, until_ms: None });
    let resume_req = resume.0.req;
    hub.handle(&mut cpu, pause.0);
    hub.handle(&mut cpu, resume.0);
    let types: Vec<Value> = entries(&hub).iter().skip(1).map(|e| e["type"].clone()).collect();
    assert_eq!(types, ["paused", "resumed"]);
    assert_eq!(op_state(&hub, resume_req).state, OpState::Pending);
    // Another client pauses: the resume ends stopped, by that pause.
    let (request, _rx) = hub.request(Cmd::Pause);
    let pause_req = request.req;
    hub.handle(&mut cpu, request);
    let op = op_state(&hub, resume_req);
    assert_eq!(op.state, OpState::Stopped);
    let stop = &entries_of(&hub, "paused")[1];
    assert_eq!((stop["by"].as_u64(), stop["cause"].as_u64(), stop["op"].as_u64()), (Some(pause_req), Some(pause_req), Some(resume_req)));
    assert_eq!(op.end_seq, stop["seq"].as_u64());
}

#[test]
fn a_stop_before_the_wait_is_found_after_the_resume() {
    let (mut cpu, mut hub) = machine("journal-early-stop");
    let cs = at_probe_entry(&mut cpu, &mut hub);
    ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: format!("{}:0103", cs), once: false }, 0).unwrap();
    let op = started_op(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None });
    let resumed = entries_of(&hub, "resumed").last().unwrap()["seq"].as_u64().unwrap();
    // The machine stops before anyone asks.
    run(&mut cpu, &mut hub, 5);
    assert!(hub.paused);
    let stop = stop_after(&hub, resumed).expect("the stop is in the journal");
    assert_eq!((stop["reason"].as_str(), stop["op"].as_u64()), (Some("breakpoint"), Some(op)));
    assert_eq!(op_reply(&hub, op).unwrap().unwrap()["seq"], stop["seq"]);
}

#[test]
fn a_breakpoint_once_goes_once_it_stops_the_machine() {
    let (mut cpu, mut hub) = machine("journal-once");
    let cs = at_probe_entry(&mut cpu, &mut hub);
    let at = format!("{}:0103", cs);
    let listed = ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: at.clone(), once: true }, 0).unwrap();
    assert_eq!(listed["once"].as_array().map(Vec::len), Some(1));
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    run(&mut cpu, &mut hub, 5);
    // A wait that comes late, and the journal, show the same stop.
    let late = ask(&mut cpu, &mut hub, Cmd::WaitPause, 0).unwrap();
    let stop = entries_of(&hub, "paused").pop().unwrap();
    for e in [&late, &stop] {
        assert_eq!((e["reason"].as_str(), e["once"].as_bool()), (Some("breakpoint"), Some(true)), "{}", e);
        assert_eq!(e["breakpoint"], stop["breakpoint"]);
    }
    assert_eq!(late["stop"], stop);
    let listed = ask(&mut cpu, &mut hub, Cmd::ListBreakpoints, 0).unwrap();
    assert_eq!(listed["breakpoints"].as_array().map(Vec::len), Some(0), "{}", listed);

    // A run to the same address names no breakpoint.
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    run(&mut cpu, &mut hub, 20);
    let cs = at_probe_entry(&mut cpu, &mut hub);
    ask(&mut cpu, &mut hub, Cmd::Resume { until: Some(format!("{}:0103", cs)), until_ms: None }, 0).unwrap();
    run(&mut cpu, &mut hub, 5);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert!(stop.get("breakpoint").is_none() && stop["target"].is_string(), "{}", stop);
}

/// LOOP.COM on the recompiler, after enough frames that its loop is
/// translated: INC BX; INC DX; ADD AX,BX; INC SI; JMP 0100h.
fn hot_loop(name: &str) -> (Box<Cpu>, DebugHub, String) {
    let (mut cpu, mut hub) = machine(name);
    cpu.core = crate::cpu::CoreMode::Dynamic;
    let dir = crate::test_dir::path(&format!("debug-{name}"));
    std::fs::write(
        dir.join("LOOP.COM"),
        [0x43, 0x42, 0x01, 0xD8, 0x46, 0xEB, 0xF9],
    )
    .unwrap();
    let start = Cmd::Run {
        command: "LOOP.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    let stop = ask(&mut cpu, &mut hub, start, 50).unwrap();
    let cs = stop["registers"]["cs"].as_str().unwrap().to_string();
    ask(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: None,
        },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 20);
    (cpu, hub, cs)
}

#[test]
fn a_breakpoint_inside_a_translated_loop_stops_every_pass() {
    let (mut cpu, mut hub, cs) = hot_loop("breakpoint-dynrec");
    let addr = format!("{cs}:0104");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 2);
    assert!(hub.paused);
    assert_eq!(cpu.ip(), 0x104);
    let (bx, si) = (cpu.bx(), cpu.si());
    for pass in 1..=3 {
        ask(
            &mut cpu,
            &mut hub,
            Cmd::Resume {
                until: None,
                until_ms: None,
            },
            0,
        )
        .unwrap();
        run(&mut cpu, &mut hub, 2);
        assert_eq!((hub.paused, cpu.ip()), (true, 0x104));
        assert_eq!(
            (cpu.bx(), cpu.si()),
            (bx + pass, si + pass),
            "one pass each"
        );
    }
    // A run to another place in the block, past the breakpoint.
    ask(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: Some(format!("{cs}:0101")),
            until_ms: None,
        },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 2);
    assert_eq!((hub.paused, cpu.ip(), cpu.bx()), (true, 0x101, bx + 4));
}

#[test]
fn a_breakpoint_the_program_doesnt_come_to_leaves_it_on_the_recompiler() {
    let (mut cpu, mut hub, cs) = hot_loop("breakpoint-dynrec-far");
    let translated = |cpu: &mut Cpu, hub: &mut DebugHub| {
        let before = (cpu.dynrec.counts().executed, cpu.executed);
        run(cpu, hub, 10);
        assert!(!hub.paused && cpu.executed > before.1);
        (cpu.dynrec.counts().executed - before.0) * 100 / (cpu.executed - before.1)
    };
    let free = translated(&mut cpu, &mut hub);
    let addr = format!("{cs}:0200");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    assert!(hub.begin_batch(&cpu), "the hook runs");
    let armed = translated(&mut cpu, &mut hub);
    assert!(
        !rust_dos::dynrec::usable() || free > 90 && armed > 90,
        "{free}% and {armed}%"
    );
    // A watchpoint has to see every instruction.
    let watch = Cmd::AddWatchpoint {
        addr: format!("{cs}:0300"),
        len: 2,
    };
    ask(&mut cpu, &mut hub, watch, 0).unwrap();
    assert_eq!(translated(&mut cpu, &mut hub), 0);
}

#[test]
fn the_page_offsets_of_the_stops_rule_out_only_other_addresses() {
    use super::Spot;
    use crate::exec::PageOffsets;
    let of = |spots: &[Spot]| {
        let mut stops = PageOffsets::NONE;
        spots.iter().for_each(|s| stops.insert(s.page_offset()));
        stops
    };
    assert!(of(&[]).is_empty());
    assert!((0..0x2000).all(|at| !of(&[]).has(at)));
    let spots = [
        Spot::Phys(0x12_3000),
        Spot::Lin {
            cr3: 0x5000,
            lin: 0x40_0FFF,
        },
        Spot::Process {
            id: 7,
            pdb: 0x8000_0000,
            lin: 0x41_5040,
        },
    ];
    for spot in spots {
        let stops = of(&[spot]);
        let hits: Vec<usize> = (0..0x1000)
            .filter(|&at| stops.has(0x7_0000 + at))
            .collect();
        assert_eq!(hits, [spot.page_offset()], "{:?}", spot);
    }
    let all = of(&spots);
    let hits: Vec<usize> = (0..0x1000).filter(|&at| all.has(at)).collect();
    assert_eq!(hits, [0x000, 0x040, 0xFFF]);
    // Those that weren't there before, whose blocks the recompiler drops.
    let new = all.without(&of(&spots[..2]));
    let hits: Vec<usize> = (0..0x1000).filter(|&at| new.has(at)).collect();
    assert_eq!(hits, [0x040]);
    assert!(all.without(&all).is_empty());
}

#[test]
fn a_breakpoint_at_the_same_offset_of_another_page_stops_nothing() {
    let (mut cpu, mut hub) = machine("breakpoint-page-offset");
    let cs = at_probe_entry(&mut cpu, &mut hub);
    let segment = u16::from_str_radix(&cs, 16).unwrap();
    // 0103h of the program, and the same byte of the page after it.
    let other = format!("{:04X}:0103", segment + 0x100);
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: other,
            once: false,
        },
        0,
    )
    .unwrap();
    ask(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: Some(format!("{}:0106", cs)),
            until_ms: None,
        },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 5);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert!(
        stop["target"].is_string() && stop.get("breakpoint").is_none(),
        "{}",
        stop
    );
    assert_eq!(cpu.ip(), 0x0106);

    // With one at the program's own, that is where it stops.
    let cs = {
        ask(
            &mut cpu,
            &mut hub,
            Cmd::Resume {
                until: None,
                until_ms: None,
            },
            0,
        )
        .unwrap();
        run(&mut cpu, &mut hub, 20);
        at_probe_entry(&mut cpu, &mut hub)
    };
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{}:0103", cs),
            once: false,
        },
        0,
    )
    .unwrap();
    ask(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: None,
        },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 5);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert!(stop["breakpoint"].is_string(), "{}", stop);
    assert_eq!(cpu.ip(), 0x0103);
}

#[test]
fn a_step_another_resume_takes_over_is_superseded() {
    let (mut cpu, mut hub) = machine("journal-supersede");
    let cs = at_probe_entry(&mut cpu, &mut hub);
    ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: format!("{}:0106", cs), once: false }, 0).unwrap();
    let step = started_op(&mut cpu, &mut hub, Cmd::Step { count: 1 });
    let resume = started_op(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None });
    let op = op_state(&hub, step);
    assert_eq!((op.state, op.superseded_by), (OpState::Superseded, Some(resume)));
    assert_eq!(entries_of(&hub, "resumed").last().unwrap()["supersedes"].as_u64(), Some(step));
    run(&mut cpu, &mut hub, 5);
    // Where the step's chain ends: the resume's stop.
    let stop = op_reply(&hub, resume).unwrap().unwrap();
    assert_eq!((stop["reason"].as_str(), stop["op"].as_u64()), (Some("breakpoint"), Some(resume)));
}

#[test]
fn a_run_another_resume_takes_over_does_not_stop_at_entry() {
    let (mut cpu, mut hub) = machine("journal-supersede-run");
    let run_op = started_op(&mut cpu, &mut hub, Cmd::Run { command: "PROBE.COM".into(), stop_at_entry: true, queue: false });
    let resume = started_op(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None });
    assert_eq!(op_state(&hub, run_op).superseded_by, Some(resume));
    assert!(hub.run_wait.is_none() && !hub.start_once, "the run's stop at entry is dropped");
    run(&mut cpu, &mut hub, 50);
    assert!(!hub.paused, "the program ran through its entry");
    assert!(entries_of(&hub, "paused").is_empty(), "{:?}", entries_of(&hub, "paused"));
    assert_eq!(op_state(&hub, run_op).state, OpState::Superseded);
    assert!(entries_of(&hub, "program_started").iter().any(|e| e["program"]["name"] == "PROBE.COM"), "the command line still ran");
}

#[test]
fn if_state_seq_holds_only_in_the_state_read() {
    let (mut cpu, mut hub) = machine("journal-if-state");
    pause(&mut cpu, &mut hub);
    let read = journal_state(&hub).0;
    let (done, meta) = ask_guarded(&mut cpu, &mut hub, write("0200:0000", &[1], None), Some(read));
    done.unwrap();
    assert!(meta.state_seq > read, "the write moves the state");
    // Another client wrote since.
    let mine = meta.state_seq;
    ask(&mut cpu, &mut hub, write("0200:0000", &[2], None), 0).unwrap();
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, write("0200:0000", &[3], None), Some(mine));
    let (code, body) = refused.unwrap_err();
    assert_eq!((code, body["precondition"].as_str()), (409, Some("state")), "{}", body);
    assert_eq!(body["state_seq"].as_u64(), Some(journal_state(&hub).0));
    assert_eq!(cpu.bus.peek_8(0x2000), 2, "nothing was written");

    // A resume and a stop since.
    let read = journal_state(&hub).0;
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, write("0200:0000", &[3], None), Some(read));
    assert_eq!(refused.unwrap_err().1["paused"], false, "refused while running");
    pause(&mut cpu, &mut hub);
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, write("0200:0000", &[3], None), Some(read));
    assert_eq!(refused.unwrap_err().0, 409, "refused after the stop");

    // Input being typed while paused, and the settings window open.
    let read = journal_state(&hub).0;
    ask(&mut cpu, &mut hub, Cmd::Input { events: vec![InputEvent::Wait { ms: 60_000 }], wait: false }, 0).unwrap();
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read));
    assert_eq!(refused.unwrap_err().1["input_queued"], 1);
    ask(&mut cpu, &mut hub, Cmd::InputClear, 0).unwrap();
    let read = journal_state(&hub).0;
    hub.divert = true;
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read));
    assert_eq!(refused.unwrap_err().1["settings_window"], true);
    hub.divert = false;
    assert!(ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read)).0.is_ok());
    // Rewinding loads states the journal hears about only at its end.
    hub.rewinding = true;
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read));
    assert_eq!(refused.unwrap_err().1["error"], "the machine is being rewound");
    hub.rewinding = false;
    assert!(ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, Some(read)).0.is_ok());

    // Deterministic mode types nothing while paused: queued input is no
    // obstacle there.
    let (mut cpu, mut hub, _mode) = deterministic_machine("journal-if-state-det");
    reply(&mut cpu, &mut hub, typed("x")).unwrap();
    let read = journal_state(&hub).0;
    assert!(ask_guarded(&mut cpu, &mut hub, write("0200:0000", &[1], None), Some(read)).0.is_ok());
}

#[test]
fn a_strict_match_load_cancels_the_operations_under_way() {
    let (mut cpu, mut hub) = machine("journal-strict");
    pause(&mut cpu, &mut hub);
    hub.input.push_back(LowInput::Wait(std::time::Duration::from_secs(60)));
    let (_, refused) = state_request(&mut cpu, &mut hub, true);
    assert_eq!(refused.unwrap().1["precondition"], "quiescent", "a save waits for the input");
    hub.input.clear();

    let input = started_op(&mut cpu, &mut hub, Cmd::Input { events: vec![InputEvent::Wait { ms: 60_000 }], wait: true });
    let (load, _rx) = hub.request(Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: true, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    let load_req = load.req;
    hub.handle(&mut cpu, load);
    let request = hub.next_state_request().expect("taken");
    hub.state_done(&cpu, request, Ok(serde_json::json!({"loaded": true})));
    let tail: Vec<Value> = entries(&hub).into_iter().rev().take(3).collect();
    assert_eq!(tail.iter().rev().map(|e| e["type"].as_str().unwrap()).collect::<Vec<_>>(), ["state_loaded", "debugger_reset", "paused"]);
    assert_eq!(tail[1]["cancelled"], serde_json::json!([input]));
    assert_eq!((tail[0]["reason"].as_str(), tail[0]["cause"].as_u64()), (Some("load"), Some(load_req)));
    assert_eq!(op_state(&hub, input).state, OpState::Cancelled);
    assert_eq!(op_state(&hub, input).end_seq, tail[1]["seq"].as_u64());
}

#[test]
fn eviction_tells_what_is_gone() {
    let cpu = Cpu::new(".".into());
    let shared = std::sync::Arc::new(super::Shared::with_capacity(std::time::Instant::now(), 8));
    let mut hub = DebugHub::new(None, Some(shared), 10);
    hub.announce(&cpu);
    for i in 0..20 {
        hub.append(&cpu, super::Kind::BreakpointSet, None, serde_json::json!({"i": i}));
    }
    hub.with_journal(|j| {
        assert_eq!((j.first(), j.last()), (14, 21));
        assert_eq!(j.after(5).err(), Some(super::journal::Gone { first: 14, last: 21 }));
        assert_eq!(j.after(13).map(|it| it.count()).ok(), Some(8));
    });
}

#[test]
fn a_pending_operation_outlives_any_number_of_others() {
    let (mut cpu, mut hub) = machine("journal-pending");
    pause(&mut cpu, &mut hub);
    // Input queued with a client's ID, which nothing delivers while
    // only requests are carried out.
    let (mut request, _rx) = hub.request(typed("x"));
    let input = request.req;
    request.tag = Some(std::sync::Arc::from("typed-1"));
    hub.handle(&mut cpu, request);
    // More operations than the journal keeps, each ended at once.
    for _ in 0..super::journal::OPS_CAPACITY + 100 {
        started_op(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None });
        ask(&mut cpu, &mut hub, Cmd::Pause, 0).unwrap();
    }
    assert_eq!(op_state(&hub, input).state, OpState::Pending, "still there");
    assert!(hub.with_journal(|j| j.ops_len()).unwrap() <= super::journal::OPS_CAPACITY + 1);
    // Delivered now, its entry has the request's ID.
    run(&mut cpu, &mut hub, 20);
    assert_eq!(op_state(&hub, input).state, OpState::Done);
    let delivered = entries_of(&hub, "input_delivered").pop().unwrap();
    assert_eq!((delivered["cause"].as_u64(), delivered["request_id"].as_str()), (Some(input), Some("typed-1")));
}

#[test]
fn input_past_the_pending_limit_is_refused() {
    let (mut cpu, mut hub) = machine("journal-pending-limit");
    pause(&mut cpu, &mut hub);
    for _ in 0..super::journal::PENDING_INPUT_CAPACITY {
        ask(&mut cpu, &mut hub, typed("x"), 0).unwrap();
    }
    let refused = reply(&mut cpu, &mut hub, typed("x")).unwrap_err();
    assert_eq!(refused.0, 429, "{}", refused.1);
    // Once some are delivered, input is taken again.
    ask(&mut cpu, &mut hub, Cmd::InputClear, 0).unwrap();
    assert!(reply(&mut cpu, &mut hub, typed("x")).is_ok());
}

#[test]
fn a_write_after_a_load_in_the_same_frame_comes_after_it() {
    let mut cpu = Cpu::new(".".into());
    let (tx, rx) = std::sync::mpsc::channel();
    let shared = std::sync::Arc::new(super::Shared::new(std::time::Instant::now()));
    let mut hub = DebugHub::new(Some(rx), Some(shared), 10);
    hub.announce(&cpu);
    let (load, _load_rx) = hub.request(Cmd::LoadState { path: "/tmp/x.state".into(), strict_match: false, check_files: false, folders: Vec::new(), overlays: Vec::new() });
    let (write, mut write_rx) = hub.request(write("0200:0000", &[9], None));
    tx.send(load).unwrap();
    tx.send(write).unwrap();
    hub.poll(&mut cpu);
    assert!(write_rx.try_recv().is_err(), "the write waits for the load");
    let request = hub.next_state_request().unwrap();
    hub.state_done(&cpu, request, Ok(serde_json::json!({"loaded": true})));
    hub.poll(&mut cpu);
    assert!(write_rx.try_recv().is_ok());
    let types: Vec<Value> = entries(&hub).iter().skip(1).map(|e| e["type"].clone()).collect();
    assert_eq!(types, ["state_loaded", "memory_written"]);
}

#[test]
fn programs_are_told_without_a_stop_on_them() {
    let (mut cpu, mut hub) = machine("journal-programs");
    cpu.queue_batch_lines(["PROBE.COM"]);
    run(&mut cpu, &mut hub, 50);
    let started = entries_of(&hub, "program_started");
    let exited = entries_of(&hub, "program_exited");
    assert_eq!(started.last().unwrap()["program"]["name"], "PROBE.COM");
    assert_eq!(exited.last().unwrap()["exit"]["name"], "PROBE.COM");
    assert!(started.last().unwrap()["seq"].as_u64() < exited.last().unwrap()["seq"].as_u64());
    assert!(entries_of(&hub, "paused").is_empty());
}

#[test]
fn a_quit_cancels_what_is_pending_and_ends_the_journal() {
    let mut cpu = Cpu::new(".".into());
    cpu.load_shell();
    let (tx, rx) = std::sync::mpsc::channel();
    let shared = std::sync::Arc::new(super::Shared::new(std::time::Instant::now()));
    let mut hub = DebugHub::new(Some(rx), Some(shared.clone()), 10);
    hub.announce(&cpu);
    let resume = started_op(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None });
    let (quit, mut quit_rx) = hub.request(Cmd::Quit);
    let quit_req = quit.req;
    let (late, mut late_rx) = hub.request(write("0200:0000", &[9], None));
    tx.send(quit).unwrap();
    tx.send(late).unwrap();
    hub.poll(&mut cpu);
    assert!(hub.quit_requested());
    assert!(matches!(quit_rx.try_recv().map(|a| a.reply), Ok(Reply::Json(_))));
    assert!(late_rx.try_recv().is_err(), "nothing is carried out after a quit");
    let (refused, _) = ask_guarded(&mut cpu, &mut hub, Cmd::GetRegs, None);
    assert_eq!(refused.unwrap_err().0, 503);

    hub.shutdown(&cpu, super::ShutdownReason::Quit);
    assert!(matches!(late_rx.try_recv().map(|a| a.reply), Ok(Reply::Error(503, _))));
    assert_ne!(cpu.bus.peek_8(0x2000), 9);
    let last = entries(&hub).pop().unwrap();
    assert_eq!((last["type"].as_str(), last["reason"].as_str()), (Some("shutdown"), Some("quit")));
    assert_eq!((last["by"].as_u64(), last["cause"].as_u64()), (Some(quit_req), Some(quit_req)));
    assert_eq!(last["cancelled"], serde_json::json!([resume]));
    assert_eq!(op_state(&hub, resume).state, OpState::Cancelled);
    assert!(shared.closed.load(std::sync::atomic::Ordering::Acquire));
    hub.append(&cpu, super::Kind::BreakpointSet, None, serde_json::json!({}));
    assert_eq!(entries(&hub).pop().unwrap()["type"], "shutdown", "nothing after it");
    // A request that passed the server's check just before the shutdown
    // isn't left waiting: the channel is closed.
    let (after, mut after_rx) = hub.request(Cmd::GetRegs);
    assert!(tx.send(after).is_err(), "nobody takes requests any more");
    assert!(matches!(after_rx.try_recv(), Err(oneshot::error::TryRecvError::Closed)));
}

/// A save and a speed change the front end hasn't taken when the emulator
/// turns off are refused, so that their clients aren't left waiting.
#[test]
fn a_shutdown_refuses_what_the_front_end_has_not_taken() {
    let mut cpu = Cpu::new(".".into());
    cpu.load_shell();
    let mut hub = DebugHub::for_tests(&cpu);
    let save = Cmd::SaveState {
        path: "s".into(),
        strict_match: false,
        check_files: false,
    };
    let speed = Cmd::Speed {
        cycles: "5000".into(),
    };
    let waiting = [
        send(&mut cpu, &mut hub, save),
        send(&mut cpu, &mut hub, speed),
    ];
    hub.shutdown(&cpu, super::ShutdownReason::Parent);
    for mut sent in waiting {
        let reply = sent.rx.try_recv().map(|a| a.reply);
        assert!(matches!(reply, Ok(Reply::Error(503, _))));
    }
    assert!(hub.next_state_request().is_none());
    assert!(hub.next_speed_request().is_none());
}

#[test]
fn requests_sent_together_take_effect_in_the_order_sent() {
    let mut cpu = Cpu::new(".".into());
    cpu.load_shell();
    let (tx, rx) = std::sync::mpsc::channel();
    let shared = std::sync::Arc::new(super::Shared::new(std::time::Instant::now()));
    let mut hub = DebugHub::new(Some(rx), Some(shared), 10);
    hub.announce(&cpu);
    let (p, _p) = hub.request(Cmd::Pause);
    tx.send(p).unwrap();
    hub.poll(&mut cpu);
    assert!(hub.paused);
    let before = journal_state(&hub).2;
    let state = journal_state(&hub).0;
    // All in the channel at once, as from clients in one frame.
    let mut cmds = vec![
        (write("0200:0000", &[1], None), None),
        (Cmd::SaveState { path: "s".into(), strict_match: true, check_files: false }, None),
        (write("0200:0000", &[2], None), None),
        (Cmd::Speed { cycles: "5000".into() }, None),
        // Guarded by the state before the first write: refused.
        (write("0200:0000", &[3], None), Some(state)),
        (Cmd::LoadState { path: "s".into(), strict_match: true, check_files: false, folders: Vec::new(), overlays: Vec::new() }, None),
        // Holds only once the load brought back the 1.
        (write("0200:0000", &[4], Some(&[1])), None),
        (Cmd::Resume { until: None, until_ms: None }, None),
        (Cmd::Pause, None),
    ];
    let mut answers = Vec::new();
    for (cmd, if_state) in cmds.drain(..) {
        let (mut request, rx) = hub.request(cmd);
        request.if_state = if_state;
        tx.send(request).unwrap();
        answers.push(rx);
    }
    let mut saved: Option<Vec<u8>> = None;
    for _ in 0..10 {
        hub.poll(&mut cpu);
        while let Some(request) = hub.next_state_request() {
            let result = if request.load {
                rust_dos::savestate::machine::load(&mut cpu, saved.as_ref().unwrap()).unwrap();
                Ok(serde_json::json!({"loaded": true}))
            } else {
                saved = Some(rust_dos::savestate::machine::save(&cpu));
                Ok(serde_json::json!({"saved": true}))
            };
            hub.state_done(&cpu, request, result);
        }
        while let Some(request) = hub.next_speed_request() {
            let reply = match &request.change {
                super::SettingChange::Cycles(cycles) => serde_json::json!({"cycles": cycles}),
                super::SettingChange::FpsCap(cap) => {
                    serde_json::json!({"fps_cap": rust_dos::frame_cap::name(*cap)})
                }
            };
            hub.speed_done(&cpu, request, Ok(reply));
        }
    }
    let statuses: Vec<u16> = answers
        .iter_mut()
        .map(|rx| match rx.try_recv().expect("answered").reply {
            Reply::Json(_) => 200,
            Reply::Error(code, _) | Reply::ErrorJson(code, _) => code,
            _ => panic!("not a JSON reply"),
        })
        .collect();
    assert_eq!(statuses, [200, 200, 200, 200, 409, 200, 200, 200, 200]);
    let types: Vec<String> = entries(&hub).iter().filter(|e| e["seq"].as_u64() > Some(before)).map(|e| e["type"].as_str().unwrap().to_string()).collect();
    assert_eq!(
        types,
        ["memory_written", "state_saved", "memory_written", "speed_changed", "state_loaded", "debugger_reset", "paused", "memory_written", "resumed", "paused"]
    );
    assert_eq!(cpu.bus.peek_8(0x2000), 4);
}

/// A program that stops the machine every way a program can: it writes
/// memory, calls, switches to protected mode and back, then divides by
/// zero.
const STOPS: [u8; 34] = [
    0xC7, 0x06, 0x00, 0x02, 0x34, 0x12, // 0100 mov word [0200], 1234
    0xB8, 0x01, 0x00, // 0106 mov ax, 1
    0xE8, 0x04, 0x00, // 0109 call 0110
    0x90, // 010C nop
    0xEB, 0x02, // 010D jmp 0111
    0x90, // 010F
    0xC3, // 0110 ret
    0x0F, 0x20, 0xC0, // 0111 mov eax, cr0
    0x0C, 0x01, // 0114 or al, 1
    0x0F, 0x22, 0xC0, // 0116 mov cr0, eax
    0x24, 0xFE, // 0119 and al, FE
    0x0F, 0x22, 0xC0, // 011B mov cr0, eax
    0x31, 0xC0, 0xF6, 0xF0, // 011E xor ax, ax; div al
];

/// Start an operation and run until the machine stops: the stop's
/// entry, checked against the operation it ended.
fn stopped_by(cpu: &mut Cpu, hub: &mut DebugHub, cmd: Cmd, reason: &str) -> Value {
    let op = started_op(cpu, hub, cmd);
    for _ in 0..200 {
        if hub.paused {
            break;
        }
        run(cpu, hub, 1);
    }
    assert!(hub.paused, "stopped: {}", reason);
    let stop = entries_of(hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"].as_str(), Some(reason), "{}", stop);
    assert_eq!((stop["op"].as_u64(), stop["cause"].as_u64()), (Some(op), Some(op)), "{}", stop);
    let ended = op_state(hub, op);
    assert_eq!((ended.state, ended.end_seq), (OpState::Stopped, stop["seq"].as_u64()), "{}", stop);
    let (state_seq, stop_seq, _) = journal_state(hub);
    assert_eq!((Some(state_seq), stop_seq), (stop["seq"].as_u64(), stop["seq"].as_u64()), "the state is the stop's");
    stop
}

#[test]
fn stopping_after_sti_preserves_the_shadow_and_the_first_irq_breakpoint() {
    for (name, user) in [("halt-user", true), ("halt-target", false)] {
        let (mut cpu, mut hub) = machine(name);
        let dir = crate::test_dir::path(&format!("debug-{name}"));
        // CLI, STI, HLT, INC BX, JMP $. The pending interrupt reaches
        // its handler after HLT, before the first INC.
        let code = [0xFA, 0xFB, 0xF4, 0x43, 0xEB, 0xFE];
        std::fs::write(dir.join("WAKE.COM"), code).unwrap();
        let command = Cmd::Run {
            command: "WAKE.COM".into(),
            stop_at_entry: true,
            queue: false,
        };
        stopped_by(&mut cpu, &mut hub, command, "program_start");
        let bx = cpu.bx();
        stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 2 }, "step");
        assert_eq!(cpu.ip(), 0x102);
        raise_irq0(&mut cpu);
        stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
        assert_eq!(cpu.state, CpuState::Halted, "{name}");
        assert_eq!(cpu.ip(), 0x103);
        let entry = (cpu.bus.read_16(0x22), cpu.bus.read_16(0x20));
        let addr = format!("{:04X}:{:04X}", entry.0, entry.1);
        let until = if user {
            ask(
                &mut cpu,
                &mut hub,
                Cmd::AddBreakpoint { addr, once: true },
                0,
            )
            .unwrap();
            None
        } else {
            Some(addr)
        };
        let resume = Cmd::Resume {
            until,
            until_ms: None,
        };
        stopped_by(&mut cpu, &mut hub, resume, "breakpoint");
        assert_eq!((cpu.cs(), cpu.ip()), entry, "{name}");
        assert_eq!(cpu.bx(), bx, "first interrupt after the halt, {name}");
    }
}

#[test]
fn a_debugger_step_ends_at_hlt_even_with_interrupts_disabled() {
    let (mut cpu, mut hub) = machine("step-halt");
    let dir = crate::test_dir::path("debug-step-halt");
    // CLI, HLT, INC AX. The debugger can step the HLT itself, but a
    // batch boundary cannot make the following INC runnable.
    std::fs::write(dir.join("HALT.COM"), [0xFA, 0xF4, 0x40]).unwrap();
    let run = Cmd::Run {
        command: "HALT.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    let count = cpu.bus.clock.run_count();
    let ax = cpu.ax();
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(stop["registers"]["ip"], "0102");
    assert_eq!(cpu.state, CpuState::Halted);
    assert_eq!(cpu.bus.clock.run_count() - count, 1);
    assert_eq!(cpu.ax(), ax);
    // Nothing can wake it, so steps from here end where they began.
    for step in [
        Cmd::Step { count: 1 },
        Cmd::Step { count: 5 },
        Cmd::StepOver,
    ] {
        let stop = stopped_by(&mut cpu, &mut hub, step, "step");
        assert_eq!(stop["registers"]["ip"], "0102");
        assert_eq!(cpu.state, CpuState::Halted);
        assert_eq!(cpu.ax(), ax);
    }
}

#[test]
fn steps_past_a_hlt_end_at_it_only_when_nothing_can_wake_it() {
    // CLI or STI, HLT, INC AX, JMP $.
    for (name, first, wakes) in [("steps-cli", 0xFA, false), ("steps-sti", 0xFB, true)] {
        let (mut cpu, mut hub) = machine(name);
        let dir = crate::test_dir::path(&format!("debug-{name}"));
        std::fs::write(dir.join("STEPS.COM"), [first, 0xF4, 0x40, 0xEB, 0xFE]).unwrap();
        let run = Cmd::Run {
            command: "STEPS.COM".into(),
            stop_at_entry: true,
            queue: false,
        };
        stopped_by(&mut cpu, &mut hub, run, "program_start");
        let cs = cpu.cs();
        stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 3 }, "step");
        if wakes {
            // The third instruction is the interrupt handler's first.
            assert_ne!(cpu.state, CpuState::Halted);
            assert_ne!(cpu.cs(), cs);
        } else {
            assert_eq!(cpu.state, CpuState::Halted);
            assert_eq!((cpu.cs(), cpu.ip()), (cs, 0x102));
        }
    }
}

#[test]
fn steps_from_a_halt_end_whatever_keeps_it_halted() {
    // The byte after HLT begins CALL 0110h, which a step over runs past.
    let cases: [(&str, &[u8]); 3] = [
        // CLI; HLT
        ("wake-cli", &[0xFA, 0xF4]),
        // MOV AL,FFh; OUT 21h,AL; OUT A1h,AL; STI; HLT
        (
            "wake-masked",
            &[0xB0, 0xFF, 0xE6, 0x21, 0xE6, 0xA1, 0xFB, 0xF4],
        ),
        // Only the second PIC's lines open, behind a masked cascade:
        // MOV AL,FFh; OUT 21h,AL; MOV AL,0; OUT A1h,AL; STI; HLT
        (
            "wake-cascade",
            &[0xB0, 0xFF, 0xE6, 0x21, 0xB0, 0x00, 0xE6, 0xA1, 0xFB, 0xF4],
        ),
    ];
    for (name, before) in cases {
        let (mut cpu, mut hub) = machine(name);
        let dir = crate::test_dir::path(&format!("debug-{name}"));
        let halt = 0x100 + before.len() as u16;
        let mut code = before.to_vec();
        code.extend([0xE8, 0x10, 0x00, 0xEB, 0xFE]);
        code.resize(0x40, 0xC3);
        std::fs::write(dir.join("WAKE.COM"), code).unwrap();
        let run = Cmd::Run {
            command: "WAKE.COM".into(),
            stop_at_entry: true,
            queue: false,
        };
        stopped_by(&mut cpu, &mut hub, run, "program_start");
        // More steps than there are instructions up to the HLT.
        for step in [
            Cmd::Step { count: 20 },
            Cmd::StepOver,
            Cmd::Step { count: 1 },
        ] {
            stopped_by(&mut cpu, &mut hub, step, "step");
            assert_eq!(cpu.state, CpuState::Halted, "{name}");
            assert_eq!(cpu.ip(), halt, "{name}");
        }
    }
}

#[test]
fn a_waiting_reset_can_wake_a_halt() {
    let (mut cpu, mut hub) = machine("halt-reset");
    let dir = crate::test_dir::path("debug-halt-reset");
    std::fs::write(dir.join("HALT.COM"), [0xFA, 0xF4, 0x40]).unwrap();
    let run = Cmd::Run {
        command: "HALT.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 2 }, "step");
    assert_eq!(cpu.state, CpuState::Halted);
    assert!(!super::run::can_wake(&cpu));
    cpu.bus.reset_requested = true;
    assert!(super::run::can_wake(&cpu));
}

/// NEST.COM, stopped at its first CALL, with ESP=0200h, EAX=5 and ECX=3:
/// CALL 0120h, MOV [0142h],AX, JMP $. 0120h calls 0130h three times, adds
/// 17 to AX and returns; 0130h counts in AX and [0140h].
fn nested_calls(name: &str) -> (Box<Cpu>, DebugHub) {
    let (mut cpu, mut hub) = machine(name);
    let mut code = vec![
        0x66, 0xBC, 0x00, 0x02, 0x00, 0x00, // 0100 mov esp, 200h
        0x66, 0xB8, 0x05, 0x00, 0x00, 0x00, // 0106 mov eax, 5
        0x66, 0xB9, 0x03, 0x00, 0x00, 0x00, // 010C mov ecx, 3
        0xE8, 0x0B, 0x00, // 0112 call 0120
        0xA3, 0x42, 0x01, // 0115 mov [0142], ax
        0xEB, 0xFE, // 0118 jmp $
    ];
    code.resize(0x20, 0x90);
    code.extend([0xE8, 0x0D, 0x00]); // 0120 call 0130
    code.extend([0xE2, 0xFB]); // 0123 loop 0120
    code.extend([0x05, 0x11, 0x00, 0xC3]); // 0125 add ax, 17; ret
    code.resize(0x30, 0x90);
    code.extend([0x40, 0xFF, 0x06, 0x40, 0x01, 0xC3]); // 0130 inc ax; inc word [0140]; ret
    code.resize(0x40, 0x90);
    code.extend([0x00, 0x00, 0x34, 0x12]); // 0140
    code.resize(0x100, 0);
    std::fs::write(
        crate::test_dir::path(&format!("debug-{name}")).join("NEST.COM"),
        code,
    )
    .unwrap();
    let run = Cmd::Run {
        command: "NEST.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 3 }, "step");
    assert_eq!(nested_state(&cpu), (0x112, 5, 0x200, 3, 0, 0x1234));
    (cpu, hub)
}

/// IP, EAX, ESP, ECX and the words at 0140h and 0142h.
fn nested_state(cpu: &Cpu) -> (u16, u32, u32, u32, u16, u16) {
    let word = |at: usize| {
        let at = ((cpu.cs() as usize) << 4) + at;
        u16::from_le_bytes([cpu.bus.peek_8(at), cpu.bus.peek_8(at + 1)])
    };
    (
        cpu.ip(),
        cpu.eax(),
        cpu.esp(),
        cpu.ecx(),
        word(0x140),
        word(0x142),
    )
}

/// The word `at` bytes up the stack.
fn stacked(cpu: &Cpu, at: usize) -> u16 {
    let at = ((cpu.ss() as usize) << 4) + cpu.sp() as usize + at;
    u16::from_le_bytes([cpu.bus.peek_8(at), cpu.bus.peek_8(at + 1)])
}

#[test]
fn a_step_over_nested_calls_stops_where_single_steps_do() {
    // The return, before the write of 0142h that follows it.
    let returned = (0x115, 25, 0x200, 0, 3, 0x1234);
    let stored = (0x118, 25, 0x200, 0, 3, 25);
    let (mut cpu, mut hub) = nested_calls("nest-into");
    let step = || Cmd::Step { count: 1 };
    stopped_by(&mut cpu, &mut hub, step(), "step");
    assert_eq!(nested_state(&cpu), (0x120, 5, 0x1FE, 3, 0, 0x1234));
    assert_eq!(stacked(&cpu, 0), 0x115);
    stopped_by(&mut cpu, &mut hub, step(), "step");
    assert_eq!(nested_state(&cpu), (0x130, 5, 0x1FC, 3, 0, 0x1234));
    assert_eq!((stacked(&cpu, 0), stacked(&cpu, 2)), (0x123, 0x115));
    for _ in 0..16 {
        assert_ne!(cpu.ip(), 0x115);
        stopped_by(&mut cpu, &mut hub, step(), "step");
    }
    assert_eq!(nested_state(&cpu), returned);
    stopped_by(&mut cpu, &mut hub, step(), "step");
    assert_eq!(nested_state(&cpu), stored);

    let (mut cpu, mut hub) = nested_calls("nest-over");
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::StepOver, "breakpoint");
    assert!(
        stop["target"].is_string() && stop.get("breakpoint").is_none(),
        "{}",
        stop
    );
    assert_eq!(nested_state(&cpu), returned);
    stopped_by(&mut cpu, &mut hub, step(), "step");
    assert_eq!(nested_state(&cpu), stored);
}

#[test]
fn a_breakpoint_in_a_nested_call_ends_the_step_over_it() {
    let (mut cpu, mut hub) = nested_calls("nest-stop");
    let addr = format!("{:04X}:0131", cpu.cs());
    let listed = ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: true },
        0,
    )
    .unwrap();
    assert_eq!(listed["once"].as_array().map(Vec::len), Some(1));
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::StepOver, "breakpoint");
    assert!(
        stop["breakpoint"].is_string() && stop.get("target").is_none(),
        "{}",
        stop
    );
    assert_eq!(nested_state(&cpu), (0x131, 6, 0x1FC, 3, 0, 0x1234));
    assert_eq!((stacked(&cpu, 0), stacked(&cpu, 2)), (0x123, 0x115));
    // The return address the step waited for stops nothing after it.
    ask(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: None,
        },
        0,
    )
    .unwrap();
    run(&mut cpu, &mut hub, 5);
    assert!(!hub.paused);
    assert_eq!(nested_state(&cpu), (0x118, 25, 0x200, 0, 3, 25));
}

#[test]
fn a_breakpoint_where_a_step_ends_is_reported() {
    for over in [true, false] {
        let (mut cpu, mut hub) = nested_calls(if over {
            "nest-both-over"
        } else {
            "nest-both-into"
        });
        let at = if over { 0x115 } else { 0x120 };
        let addr = format!("{:04X}:{at:04X}", cpu.cs());
        ask(
            &mut cpu,
            &mut hub,
            Cmd::AddBreakpoint { addr, once: false },
            0,
        )
        .unwrap();
        let step = if over {
            Cmd::StepOver
        } else {
            Cmd::Step { count: 1 }
        };
        let stop = stopped_by(&mut cpu, &mut hub, step, "breakpoint");
        assert_eq!(cpu.ip(), at);
        // The step's own target and the breakpoint, both.
        assert!(stop["breakpoint"].is_string(), "{}", stop);
        assert_eq!(stop["target"].is_string(), over, "{}", stop);
        let left = ask(&mut cpu, &mut hub, Cmd::ListBreakpoints, 0).unwrap();
        assert_eq!(
            left["breakpoints"].as_array().map(Vec::len),
            Some(1),
            "{}",
            left
        );
    }
}

/// IRQ.COM, stopped at its entry: STI, NOP, NOP, INC BX, JMP 0103h, and
/// at 0110h an IRQ 0 handler: PUSH AX, MOV AL,20h, OUT 20h,AL, POP AX,
/// IRET. The handler's address.
fn irq_program(name: &str) -> (Box<Cpu>, DebugHub, String) {
    let (mut cpu, mut hub) = machine(name);
    let dir = crate::test_dir::path(&format!("debug-{name}"));
    let mut code = vec![0xFB, 0x90, 0x90, 0x43, 0xEB, 0xFD];
    code.resize(0x10, 0x90);
    code.extend([0x50, 0xB0, 0x20, 0xE6, 0x20, 0x58, 0xCF]);
    std::fs::write(dir.join("IRQ.COM"), code).unwrap();
    let run = Cmd::Run {
        command: "IRQ.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    let cs = cpu.cs();
    // Room above the stack, which a COM program starts at the segment's end.
    cpu.set_sp(0xFF00);
    cpu.bus.write_16(0x20, 0x0110);
    cpu.bus.write_16(0x22, cs);
    (cpu, hub, format!("{cs:04X}"))
}

/// Raise IRQ 0, as a device does while the machine is stopped.
fn raise_irq0(cpu: &mut Cpu) {
    cpu.bus.pic.raise(0);
    cpu.bus.refresh_irq();
}

#[test]
fn an_irq_during_a_stop_runs_its_handler_and_then_the_instruction_once() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq");
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    for addr in ["0103", "0110"] {
        let addr = format!("{cs}:{addr}");
        ask(
            &mut cpu,
            &mut hub,
            Cmd::AddBreakpoint { addr, once: false },
            0,
        )
        .unwrap();
    }
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!(cpu.ip(), 0x103);
    let (bx, sp) = (cpu.bx(), cpu.sp());
    raise_irq0(&mut cpu);
    // The handler's own breakpoint counts.
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), cpu.sp(), cpu.bx()), (0x110, sp - 6, bx));
    // Back from it, the INC BX the machine first went on from runs without
    // another stop. The next one is the loop's next pass.
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), cpu.sp(), cpu.bx()), (0x103, sp, bx + 1));
    assert!(hub.resumed.is_empty());
    // Without an interrupt every pass stops.
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), cpu.bx()), (0x103, bx + 2));
}

/// While a handler hasn't come back to the instruction the machine resumed
/// at, the hook follows the stack at every instruction, on the interpreter.
/// Once it has, a breakpoint leaves the program to the recompiler again.
#[test]
fn the_recompiler_goes_on_once_a_handler_is_back_at_the_resumed_instruction() {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program("resume-dynrec");
    cpu.core = crate::cpu::CoreMode::Dynamic;
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    for addr in ["0103", "0110"] {
        let addr = format!("{cs}:{addr}");
        let set = Cmd::AddBreakpoint { addr, once: false };
        ask(&mut cpu, &mut hub, set, 0).unwrap();
    }
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    let bx = cpu.bx();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!(cpu.ip(), 0x110);
    assert_eq!(hub.resumed.len(), 1);
    assert!(hub.per_instruction(), "0103h waits for the handler");
    // The INC BX runs without another stop, which is the next pass's.
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), cpu.bx()), (0x103, bx + 1));
    assert!(hub.resumed.is_empty());

    // Only a breakpoint the program doesn't come to is left.
    ask(&mut cpu, &mut hub, Cmd::RemoveBreakpoint(None), 0).unwrap();
    let addr = format!("{cs}:0200");
    let set = Cmd::AddBreakpoint { addr, once: false };
    ask(&mut cpu, &mut hub, set, 0).unwrap();
    ask(&mut cpu, &mut hub, go(), 0).unwrap();
    run(&mut cpu, &mut hub, 2);
    assert!(!hub.paused && !hub.per_instruction());
    let before = (cpu.dynrec.counts().executed, cpu.executed);
    run(&mut cpu, &mut hub, 10);
    let translated = cpu.dynrec.counts().executed - before.0;
    let executed = cpu.executed - before.1;
    assert!(
        !rust_dos::dynrec::usable() || translated * 2 > executed,
        "{translated} of {executed}"
    );
}

#[test]
fn an_override_continued_past_with_an_irq_waiting_stops_once() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq-override");
    let arm = Cmd::AddOverride {
        addr: format!("{cs}:0103"),
        ret: crate::debug::overrides::Ret::Near,
        pop: 0,
        code: None,
        name: None,
    };
    ask(&mut cpu, &mut hub, arm, 0).unwrap();
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(), "override");
    let bx = cpu.bx();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(), "override");
    assert_eq!(
        (cpu.ip(), cpu.bx()),
        (0x103, bx + 1),
        "the next pass's stop"
    );
}

#[test]
fn an_irq_during_a_stop_with_an_empty_stack_stops_once() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq-wrap");
    // The interrupt's frame goes to the top of the segment.
    cpu.set_sp(0);
    let addr = format!("{cs}:0103");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    let bx = cpu.bx();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), cpu.sp(), cpu.bx()), (0x103, 0, bx + 1));
}

#[test]
fn a_run_from_a_handler_to_where_it_returns_stops_there() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq-until");
    let back = format!("{cs}:0103");
    let go = |until| Cmd::Resume {
        until,
        until_ms: None,
    };
    for once in [false, true] {
        for addr in [back.clone(), format!("{cs}:0110")] {
            ask(
                &mut cpu,
                &mut hub,
                Cmd::AddBreakpoint { addr, once: false },
                0,
            )
            .unwrap();
        }
        stopped_by(&mut cpu, &mut hub, go(None), "breakpoint");
        let bx = cpu.bx();
        assert_eq!(cpu.ip(), 0x103);
        raise_irq0(&mut cpu);
        stopped_by(&mut cpu, &mut hub, go(None), "breakpoint");
        assert_eq!(cpu.ip(), 0x110);
        // Asked for by a run to it, or by a breakpoint set again.
        ask(
            &mut cpu,
            &mut hub,
            Cmd::RemoveBreakpoint(Some(back.clone())),
            0,
        )
        .unwrap();
        let until = if once {
            ask(
                &mut cpu,
                &mut hub,
                Cmd::AddBreakpoint {
                    addr: back.clone(),
                    once,
                },
                0,
            )
            .unwrap();
            None
        } else {
            Some(back.clone())
        };
        stopped_by(&mut cpu, &mut hub, go(until), "breakpoint");
        assert_eq!((cpu.ip(), cpu.bx()), (0x103, bx));
    }
    // And by an override armed there.
    let bx = cpu.bx();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(None), "breakpoint");
    assert_eq!(cpu.ip(), 0x110);
    let arm = Cmd::AddOverride {
        addr: back,
        ret: crate::debug::overrides::Ret::Near,
        pop: 0,
        code: None,
        name: None,
    };
    ask(&mut cpu, &mut hub, arm, 0).unwrap();
    stopped_by(&mut cpu, &mut hub, go(None), "override");
    assert_eq!((cpu.ip(), cpu.bx()), (0x103, bx));
}

#[test]
fn a_stop_added_in_a_handler_leaves_the_interrupted_instruction_its_skip() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq-added");
    let at = |ip: &str| format!("{cs}:{ip}");
    for addr in [at("0103"), at("0110")] {
        ask(
            &mut cpu,
            &mut hub,
            Cmd::AddBreakpoint { addr, once: false },
            0,
        )
        .unwrap();
    }
    let go = |until| Cmd::Resume {
        until,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(None), "breakpoint");
    for added in ["breakpoint", "override", "until"] {
        assert_eq!(cpu.ip(), 0x103);
        let bx = cpu.bx();
        raise_irq0(&mut cpu);
        stopped_by(&mut cpu, &mut hub, go(None), "breakpoint");
        assert_eq!(cpu.ip(), 0x110);
        // Somewhere the program doesn't come to, as far into its page.
        let until = match added {
            "breakpoint" => {
                let addr = at("1103");
                ask(
                    &mut cpu,
                    &mut hub,
                    Cmd::AddBreakpoint { addr, once: false },
                    0,
                )
                .unwrap();
                None
            }
            "override" => {
                let arm = Cmd::AddOverride {
                    addr: at("2103"),
                    ret: crate::debug::overrides::Ret::Near,
                    pop: 0,
                    code: None,
                    name: None,
                };
                ask(&mut cpu, &mut hub, arm, 0).unwrap();
                None
            }
            _ => Some(at("3103")),
        };
        stopped_by(&mut cpu, &mut hub, go(until), "breakpoint");
        assert_eq!(
            (cpu.ip(), cpu.bx()),
            (0x103, bx + 1),
            "{added}: one stop a pass"
        );
    }
}

#[test]
fn an_instruction_that_faults_stops_once_however_its_handler_returns() {
    let (mut cpu, mut hub) = machine("resume-fault");
    // MOV AX,5; DIV BL (a breakpoint, BL is 0); XOR BL,BL; INC CX; JMP 0100h.
    let mut code = vec![0xB8, 0x05, 0x00, 0xF6, 0xF3, 0x30, 0xDB, 0x41, 0xEB, 0xF6];
    code.resize(0x10, 0x90);
    // 0110h: MOV BL,1; IRET: the DIV runs again.
    code.extend([0xB3, 0x01, 0xCF]);
    code.resize(0x20, 0x90);
    // 0120h: PUSH BP; MOV BP,SP; ADD WORD PTR [BP+2],2; POP BP; IRET: it
    // is left out.
    code.extend([0x55, 0x8B, 0xEC, 0x83, 0x46, 0x02, 0x02, 0x5D, 0xCF]);
    let dir = crate::test_dir::path("debug-resume-fault");
    std::fs::write(dir.join("DIV.COM"), code).unwrap();
    let start = Cmd::Run {
        command: "DIV.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, start, "program_start");
    let cs = cpu.cs();
    cpu.set_bx(0);
    cpu.set_cx(0);
    let addr = format!("{cs:04X}:0103");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    let mut passes = 0;
    for handler in [0x110, 0x120] {
        cpu.bus.write_16(0, handler);
        cpu.bus.write_16(2, cs);
        for _ in 0..3 {
            assert_eq!(
                (cpu.ip(), cpu.cx()),
                (0x103, passes),
                "handler {handler:04X}"
            );
            stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
            passes += 1;
        }
    }
    assert_eq!((cpu.ip(), cpu.cx()), (0x103, passes));
}

#[test]
fn coming_back_to_one_resume_leaves_another_stacks() {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program("resume-two-stacks");
    for ip in ["0101", "0103"] {
        let addr = format!("{cs}:{ip}");
        ask(
            &mut cpu,
            &mut hub,
            Cmd::AddBreakpoint { addr, once: false },
            0,
        )
        .unwrap();
    }
    let ss = cpu.ss();
    let at = |cpu: &mut Cpu, ip: u16, ss: u16| {
        cpu.set_ip(ip);
        cpu.set_ss(ss);
    };
    // Two tasks went on from a breakpoint, and an interrupt came before
    // either ran its instruction.
    for (ip, ss) in [(0x101, ss), (0x103, ss + 0x100)] {
        at(&mut cpu, ip, ss);
        hub.paused = true;
        hub.resume(&cpu);
    }
    assert_eq!(hub.resumed.len(), 2);
    hub.begin_batch(&cpu);
    // The first comes back first: neither stops again.
    for (ip, ss) in [(0x101, ss), (0x103, ss + 0x100)] {
        at(&mut cpu, ip, ss);
        let phys = ((cpu.cs() as usize) << 4) + ip as usize;
        let stopped = hub.before_exec(&cpu, phys, cpu.bus.ram());
        assert!(!stopped, "{ip:04X} stopped again");
    }
    assert!(hub.resumed.is_empty());
}

#[test]
fn a_run_to_an_instruction_that_just_faulted_stops_there() {
    let (mut cpu, mut hub) = machine("resume-fault-until");
    // DIV BL (BL is 0); INC CX; JMP 0100h.
    let mut code = vec![0xF6, 0xF3, 0x41, 0xEB, 0xFB];
    code.resize(0x10, 0x90);
    // 0110h: MOV BL,1; IRET: the DIV runs again.
    code.extend([0xB3, 0x01, 0xCF]);
    let dir = crate::test_dir::path("debug-resume-fault-until");
    std::fs::write(dir.join("DIV.COM"), code).unwrap();
    let start = Cmd::Run {
        command: "DIV.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, start, "program_start");
    let cs = cpu.cs();
    cpu.set_ax(5);
    cpu.set_bx(0);
    cpu.set_cx(0);
    cpu.bus.write_16(0, 0x110);
    cpu.bus.write_16(2, cs);
    let on = Cmd::BreakOn {
        exceptions: Some(1),
        clear_exceptions: None,
        mode_switch: None,
        program_start: None,
        program_exit: None,
    };
    ask(&mut cpu, &mut hub, on, 0).unwrap();
    // The breakpoint only keeps the hook looking for stops.
    let addr = format!("{cs:04X}:0200");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    let go = |until: Option<&str>| Cmd::Resume {
        until: until.map(|ip| format!("{cs:04X}:{ip}")),
        until_ms: None,
    };
    // It stops as the DIV faults, before the handler runs.
    stopped_by(&mut cpu, &mut hub, go(None), "exception");
    assert_eq!(cpu.ip(), 0x110);
    stopped_by(&mut cpu, &mut hub, go(Some("0100")), "breakpoint");
    assert_eq!(
        (cpu.ip(), cpu.cx()),
        (0x100, 0),
        "before the DIV runs again"
    );
}

#[test]
fn coming_back_forgets_what_the_stack_is_past() {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program("resume-past");
    let addr = format!("{cs}:0103");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    let sp = cpu.sp();
    // An interrupt came before the instruction at 0101h, the machine
    // stopped at 0103h in its handler, and another came there.
    for (ip, sp) in [(0x101, sp), (0x103, sp - 8)] {
        cpu.set_ip(ip);
        cpu.set_sp(sp);
        hub.paused = true;
        hub.resume(&cpu);
    }
    hub.begin_batch(&cpu);
    // That one's handler leaves both frames. 0103h is then a new visit.
    for (ip, sp, stops) in [(0x101, sp, false), (0x103, sp - 8, true)] {
        cpu.set_ip(ip);
        cpu.set_sp(sp);
        let phys = ((cpu.cs() as usize) << 4) + ip as usize;
        assert_eq!(
            hub.before_exec(&cpu, phys, cpu.bus.ram()),
            stops,
            "{ip:04X}"
        );
    }
}

#[test]
fn a_resume_nothing_comes_back_to_is_forgotten_in_time() {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program("resume-time");
    let addr = format!("{cs}:0103");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    cpu.set_ip(0x103);
    hub.paused = true;
    hub.resume(&cpu);
    hub.begin_batch(&cpu);
    // The machine goes on with another stack, and doesn't come back.
    cpu.set_ip(0x101);
    cpu.set_ss(cpu.ss() + 0x100);
    let phys = ((cpu.cs() as usize) << 4) + 0x101;
    let start = cpu.bus.clock.now_ns();
    for (ms, kept) in [(0, 1), (900, 1), (1100, 0)] {
        cpu.bus.clock.icount = cpu.bus.clock.icount_at_ns(start + ms * 1_000_000);
        assert!(!hub.before_exec(&cpu, phys, cpu.bus.ram()));
        assert_eq!(hub.resumed.len(), kept, "after {ms} ms");
    }
    // Resumes that follow don't keep an older one longer.
    cpu.set_ip(0x103);
    cpu.set_ss(cpu.ss() - 0x100);
    let start = cpu.bus.clock.now_ns();
    for ms in [0, 600, 1200] {
        cpu.bus.clock.icount = cpu.bus.clock.icount_at_ns(start + ms * 1_000_000);
        hub.paused = true;
        hub.resume(&cpu);
        cpu.set_ss(cpu.ss() + 0x100);
    }
    cpu.set_ip(0x101);
    assert!(!hub.before_exec(&cpu, phys, cpu.bus.ram()));
    assert_eq!(hub.resumed.len(), 2, "the first is over a second old");
}

#[test]
fn a_stop_in_another_address_space_leaves_a_resume() {
    use super::pm::Spot;
    let (mut cpu, mut hub, _) = irq_program("resume-spaces");
    cpu.set_ip(0x103);
    hub.paused = true;
    hub.resume(&cpu);
    let lin = ((cpu.cs() as u32) << 4) + 0x103;
    let (here, other) = (cpu.cr3, cpu.cr3 + 0x1000);
    hub.stop_added(&cpu, Spot::Lin { cr3: other, lin });
    assert_eq!(hub.resumed.len(), 1);
    hub.stop_added(&cpu, Spot::Lin { cr3: here, lin });
    assert_eq!(hub.resumed.len(), 0);
}

#[test]
fn a_resume_is_forgotten_when_its_program_ends() {
    // (A process of the built-in Windows can leave its page tables and
    // addresses to the next one.)
    let ends: [fn(&mut Cpu); 2] = [
        |cpu| cpu.note_exit(0, false),
        |cpu| cpu.programs.processes_ended += 1,
    ];
    for (i, end) in ends.into_iter().enumerate() {
        forgotten_after(&format!("pause-irq-ended-{i}"), end);
    }
}

/// The machine was turned off, or started again, and a program of the next
/// run came to the same place with the same stack; or another copy of the
/// program did, as on Windows 9x, where only FS tells the threads apart.
#[test]
fn a_resume_is_forgotten_in_another_run_or_thread() {
    let changes: [fn(&mut Cpu); 4] = [
        |cpu| cpu.bus.boot = Some(Default::default()),
        |cpu| cpu.bus.power_ons += 1,
        |cpu| cpu.load_seg_real(crate::cpu::Seg::FS, 0x1234),
        // Another task's LDT has the same selector for its own stack.
        |cpu| {
            let mut stack = *cpu.seg_cache(crate::cpu::Seg::SS);
            stack.base += 0x1000;
            cpu.set_seg_cache(crate::cpu::Seg::SS, stack);
        },
    ];
    for (i, change) in changes.into_iter().enumerate() {
        forgotten_after(&format!("pause-irq-elsewhere-{i}"), change);
    }
}

/// A resume from before the machine started again goes at the next
/// instruction, wherever that is: until it does, every instruction is
/// looked at.
#[test]
fn a_restart_leaves_no_resumes() {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program("pause-restart");
    let addr = format!("{cs}:0103");
    let add = Cmd::AddBreakpoint { addr, once: false };
    ask(&mut cpu, &mut hub, add, 0).unwrap();
    let go = Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go, "breakpoint");
    hub.resume(&cpu);
    hub.begin_batch(&cpu);
    cpu.bus.power_ons += 1;
    // Below the stack the machine resumed with, as a handler would be.
    cpu.set_ip(0x110);
    cpu.set_sp(cpu.sp() - 6);
    let phys = ((cpu.cs() as usize) << 4) + 0x110;
    assert!(!hub.before_exec(&cpu, phys, cpu.bus.ram()));
    assert!(hub.resumed.is_empty());
}

/// A load that keeps the breakpoints, through the debug server or from the
/// window, doesn't keep where the machine before it resumed.
#[test]
fn a_resume_is_forgotten_when_a_state_is_loaded() {
    use crate::exec::ExecHook;
    for elsewhere in [false, true] {
        let (mut cpu, mut hub, cs) = irq_program(&format!("resume-load-{elsewhere}"));
        for addr in ["0103", "0110"] {
            let addr = format!("{cs}:{addr}");
            let set = Cmd::AddBreakpoint { addr, once: false };
            ask(&mut cpu, &mut hub, set, 0).unwrap();
        }
        let go = || Cmd::Resume {
            until: None,
            until_ms: None,
        };
        stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
        let sp = cpu.sp();
        raise_irq0(&mut cpu);
        stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
        assert_eq!((cpu.ip(), hub.resumed.len()), (0x110, 1));
        if elsewhere {
            hub.state_loaded_elsewhere(&cpu, "rewind");
        } else {
            let load = Cmd::LoadState {
                path: "a.state".into(),
                strict_match: false,
                check_files: false,
                folders: Vec::new(),
                overlays: Vec::new(),
            };
            let _sent = send(&mut cpu, &mut hub, load);
            let taken = hub.next_state_request().unwrap();
            hub.state_done(&cpu, taken, Ok(json!({"loaded": true})));
        }
        // The loaded machine comes to the instruction with that stack.
        hub.resume(&cpu);
        hub.begin_batch(&cpu);
        cpu.set_ip(0x103);
        cpu.set_sp(sp);
        let phys = ((cpu.cs() as usize) << 4) + 0x103;
        assert!(hub.before_exec(&cpu, phys, cpu.bus.ram()), "{elsewhere}");
    }
}

fn forgotten_after(name: &str, end: fn(&mut Cpu)) {
    use crate::exec::ExecHook;
    let (mut cpu, mut hub, cs) = irq_program(name);
    for addr in ["0103", "0110"] {
        let addr = format!("{cs}:{addr}");
        ask(
            &mut cpu,
            &mut hub,
            Cmd::AddBreakpoint { addr, once: false },
            0,
        )
        .unwrap();
    }
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    let sp = cpu.sp();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!((cpu.ip(), hub.resumed.len()), (0x110, 1));
    // Another program comes to the same place with the same stack. (An
    // instruction before it with that stack would forget the resume too.)
    hub.resume(&cpu);
    hub.begin_batch(&cpu);
    end(&mut cpu);
    cpu.set_ip(0x103);
    cpu.set_sp(sp);
    let phys = ((cpu.cs() as usize) << 4) + 0x103;
    assert!(hub.before_exec(&cpu, phys, cpu.bus.ram()), "{name}");
}

#[test]
fn a_resume_a_handler_never_returns_to_is_forgotten() {
    let (mut cpu, mut hub, cs) = irq_program("pause-irq-left");
    let addr = format!("{cs}:0103");
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint { addr, once: false },
        0,
    )
    .unwrap();
    let go = || Cmd::Resume {
        until: None,
        until_ms: None,
    };
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    // In place of the IRET: ADD SP,8; PUSH AX; JMP 0103h. It leaves its
    // frame, and comes to INC BX with the stack as it was.
    let base = (cpu.cs() as usize) << 4;
    for (i, byte) in [0x83, 0xC4, 0x08, 0x50, 0xE9, 0xE6, 0xFF]
        .iter()
        .enumerate()
    {
        cpu.bus.write_8(base + 0x116 + i, *byte);
    }
    let (bx, sp) = (cpu.bx(), cpu.sp());
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, go(), "breakpoint");
    assert_eq!(
        (cpu.ip(), cpu.sp(), cpu.bx()),
        (0x103, sp, bx),
        "a new visit stops"
    );
}

#[test]
fn a_stop_after_a_load_of_ss_leaves_its_interrupt_shadow() {
    let (mut cpu, mut hub) = machine("ss-shadow");
    let dir = crate::test_dir::path("debug-ss-shadow");
    // MOV AX,SS; STI; NOP; MOV SS,AX; INC BX; INC CX; JMP $: the load of
    // SS lets INC BX run before an IRQ.
    let code = [0x8C, 0xD0, 0xFB, 0x90, 0x8E, 0xD0, 0x43, 0x41, 0xEB, 0xFE];
    std::fs::write(dir.join("SS.COM"), code).unwrap();
    let run = Cmd::Run {
        command: "SS.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 4 }, "step");
    assert_eq!(cpu.ip(), 0x106);
    let bx = cpu.bx();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(
        cpu.bx(),
        bx + 1,
        "INC BX runs in the shadow; at {:04X}:{:04X}",
        cpu.cs(),
        cpu.ip()
    );
    let cx = cpu.cx();
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(cpu.cx(), cx, "the IRQ comes before INC CX");
}

#[test]
fn a_stop_after_sti_leaves_its_interrupt_shadow() {
    let (mut cpu, mut hub) = machine("sti-shadow");
    let dir = crate::test_dir::path("debug-sti-shadow");
    // CLI, STI, INC AX, INC BX, JMP $: STI lets INC AX run before an IRQ.
    std::fs::write(dir.join("SHADOW.COM"), [0xFA, 0xFB, 0x40, 0x43, 0xEB, 0xFE]).unwrap();
    let run = Cmd::Run {
        command: "SHADOW.COM".into(),
        stop_at_entry: true,
        queue: false,
    };
    stopped_by(&mut cpu, &mut hub, run, "program_start");
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 2 }, "step");
    assert_eq!(cpu.ip(), 0x102);
    let ax = cpu.ax();
    raise_irq0(&mut cpu);
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(
        cpu.ax(),
        ax + 1,
        "INC AX runs in the shadow; at {:04X}:{:04X}",
        cpu.cs(),
        cpu.ip()
    );
    let bx = cpu.bx();
    stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(cpu.bx(), bx, "the IRQ comes before INC BX");
}

#[test]
fn every_stop_names_its_reason_and_ends_its_operation() {
    let (mut cpu, mut hub) = machine("journal-stops");
    let dir = crate::test_dir::path("debug-journal-stops");
    std::fs::write(dir.join("STOPS.COM"), STOPS).unwrap();
    let entry = stopped_by(&mut cpu, &mut hub, Cmd::Run { command: "STOPS.COM".into(), stop_at_entry: true, queue: false }, "program_start");
    let cs = entry["registers"]["cs"].as_str().unwrap().to_string();
    let at = |stop: &Value| stop["registers"]["ip"].as_str().unwrap().to_string();

    ask(&mut cpu, &mut hub, Cmd::AddWatchpoint { addr: format!("{}:0200", cs), len: 2 }, 0).unwrap();
    let resume = || Cmd::Resume { until: None, until_ms: None };
    let stop = stopped_by(&mut cpu, &mut hub, resume(), "watchpoint");
    assert_eq!(at(&stop), "0106");
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::Step { count: 1 }, "step");
    assert_eq!(at(&stop), "0109");
    // A call is stepped over by running to the instruction after it.
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::StepOver, "breakpoint");
    assert_eq!((at(&stop).as_str(), stop["target"].is_string()), ("010C", true), "the call ran through");
    ask(&mut cpu, &mut hub, Cmd::AddBreakpoint { addr: format!("{}:010D", cs), once: true }, 0).unwrap();
    let stop = stopped_by(&mut cpu, &mut hub, resume(), "breakpoint");
    assert_eq!((at(&stop).as_str(), stop["once"].as_bool()), ("010D", Some(true)));
    let stop = stopped_by(&mut cpu, &mut hub, Cmd::Resume { until: Some(format!("{}:0114", cs)), until_ms: None }, "breakpoint");
    assert_eq!(at(&stop), "0114");
    let on = |mode_switch, exceptions, program_exit| Cmd::BreakOn { exceptions, clear_exceptions: None, mode_switch, program_start: None, program_exit };
    ask(&mut cpu, &mut hub, on(Some(true), None, None), 0).unwrap();
    stopped_by(&mut cpu, &mut hub, resume(), "mode_switch");
    ask(&mut cpu, &mut hub, on(Some(false), Some(1), None), 0).unwrap();
    stopped_by(&mut cpu, &mut hub, resume(), "exception");
    ask(&mut cpu, &mut hub, Cmd::BreakOn { exceptions: None, clear_exceptions: Some(1), mode_switch: None, program_start: None, program_exit: Some(true) }, 0).unwrap();
    let stop = stopped_by(&mut cpu, &mut hub, resume(), "program_exit");
    assert_eq!(stop["exit"]["name"], "STOPS.COM");

    // A pause: by the request, ending the resume it stops.
    let resumed = started_op(&mut cpu, &mut hub, resume());
    run(&mut cpu, &mut hub, 2);
    let (pause, _rx) = hub.request(Cmd::Pause);
    let by = pause.req;
    hub.handle(&mut cpu, pause);
    hub.end_batch(&cpu);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"], "request");
    assert_eq!((stop["by"].as_u64(), stop["cause"].as_u64(), stop["op"].as_u64()), (Some(by), Some(by), Some(resumed)), "{}", stop);
    assert_eq!((op_state(&hub, resumed).state, op_state(&hub, resumed).end_seq), (OpState::Stopped, stop["seq"].as_u64()));

    // Deterministic mode starts stopped, by nothing.
    let (_cpu, hub, _mode) = deterministic_machine("journal-startup");
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!((stop["reason"].as_str(), &stop["op"], &stop["cause"]), (Some("startup"), &Value::Null, &Value::Null), "{}", stop);
}

#[test]
fn a_run_whose_operation_a_stop_ended_waits_no_more() {
    let (mut cpu, mut hub) = machine("journal-run-stopped");
    let dir = crate::test_dir::path("debug-journal-run-stopped");
    std::fs::write(dir.join("HOLD.BAT"), "@pause\r\nPROBE.COM\r\n").unwrap();
    let op = started_op(&mut cpu, &mut hub, Cmd::Run { command: "HOLD.BAT".into(), stop_at_entry: true, queue: false });
    run(&mut cpu, &mut hub, 20);
    assert!(hub.run_wait.is_some(), "waiting at PAUSE");
    pause(&mut cpu, &mut hub);
    assert_eq!(op_state(&hub, op).state, OpState::Stopped);
    assert!(hub.run_wait.is_none() && !hub.start_once, "the stop ended the run's wait");
    let (taken, refused) = state_request(&mut cpu, &mut hub, true);
    assert_eq!((taken, refused.map(|r| r.0)), (1, None), "a strict-match save goes ahead");
    // Its program starts with nobody stopping it at its entry.
    ask(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }, 0).unwrap();
    ask(&mut cpu, &mut hub, Cmd::Input { events: vec![InputEvent::Type { text: " ".into(), delay_ms: None }], wait: false }, 0).unwrap();
    run(&mut cpu, &mut hub, 100);
    assert!(cpu.programs.started > 0 && entries_of(&hub, "paused").iter().all(|e| e["reason"] != "program_start"));
}

#[test]
fn a_superseded_resume_s_time_stops_nothing() {
    let (mut cpu, mut hub, mut mode) = deterministic_machine("superseded-time");
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: Some(300) }).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 2, 16);
    // A step takes over, then a plain resume runs past 300 ms.
    let step = send(&mut cpu, &mut hub, Cmd::Step { count: 1 });
    answer(&mut cpu, &mut hub, step, 5).unwrap();
    reply(&mut cpu, &mut hub, Cmd::Resume { until: None, until_ms: None }).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 40, 16);
    assert!(cpu.bus.clock.now_ns() > 400_000_000);
    assert!(!hub.paused, "{:?}", entries_of(&hub, "paused").pop());
}

#[test]
fn log_lines_name_their_request_and_the_journal_s_entry() {
    let (mut cpu, mut hub) = machine("journal-log");
    let shared = hub.shared.clone().unwrap();
    let hook = shared.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| hook.log_line(line)));
    let dir = crate::test_dir::path("debug-log");
    std::fs::create_dir_all(&dir).unwrap();
    let before = journal_state(&hub).2;
    let mount = Cmd::Mount { drive: "D".into(), path: dir.display().to_string(), kind: None, label: None, read_only: true, images: Vec::new(), overlay: None };
    let (request, _rx) = hub.request(mount);
    let req = request.req;
    hub.handle(&mut cpu, request);
    let log = shared.log.lock().unwrap();
    let line = log.iter().find(|l| l.line.contains("mounted")).expect("the mount's line");
    assert_eq!((line.cause, line.at), (Some(req), before));
    assert!(log.iter().zip(log.iter().skip(1)).all(|(a, b)| b.n == a.n + 1), "numbered in order");
    assert_eq!(entries_of(&hub, "drive_mounted")[0]["cause"].as_u64(), Some(req));
}

#[test]
fn the_fpu_registers_read_back_by_model() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    cpu.fpu_push_f64(2.0);
    cpu.fpu_push_f64(f64::INFINITY);
    let fpu = reply(&mut cpu, &mut hub, Cmd::GetFpu).unwrap();
    assert_eq!(fpu["control"], "037F");
    assert_eq!(fpu["top"], 6);
    assert_eq!(fpu["status"], "3000", "the stack top in bits 11-13");
    assert_eq!(fpu["st"][0]["reg"], 6);
    assert_eq!(fpu["st"][0]["tag"], "special");
    assert_eq!(fpu["st"][0]["value"], Value::Null, "an infinity");
    assert_eq!(fpu["st"][1]["tag"], "valid");
    assert_eq!(fpu["st"][1]["value"], 2.0);
    assert_eq!(fpu["st"][1]["bits"], "40008000000000000000");
    assert_eq!(fpu["st"][2]["tag"], "empty");
    assert!(fpu.get("mm").is_none() && fpu.get("xmm").is_none(), "a 486 has neither");

    cpu.model = crate::cpu::CpuModel::PentiumIII;
    cpu.fpu_set_reg(3, rust_dos::f80::F80 { st: 0xFFFF_0123_4567_89AB_CDEF });
    cpu.sse.xmm[1] = (1.5f32.to_bits() as u128) << 32 | 0x3F80_0000;
    let fpu = reply(&mut cpu, &mut hub, Cmd::GetFpu).unwrap();
    assert_eq!(fpu["mm"][3], "0123456789ABCDEF", "physical register 3's significand");
    assert_eq!(fpu["xmm"][1]["bits"], "00000000000000003FC000003F800000");
    assert_eq!(fpu["xmm"][1]["ps"], json!([1.0, 1.5, 0.0, 0.0]));
    assert_eq!(fpu["mxcsr"], "00001F80");
}

#[test]
fn an_fpu_value_beyond_a_double_reads_back_by_its_tag() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    for _ in 0..4 {
        cpu.fpu_push_f64(1.0);
    }
    cpu.model = crate::cpu::CpuModel::PentiumIII;
    // Physical registers 4 to 7 are ST(0) to ST(3).
    cpu.fpu_set_reg(4, rust_dos::f80::F80 { st: 0x4530_8000_0000_0000_0000 });
    cpu.fpu_set_reg(5, rust_dos::f80::F80 { st: 0x0000_4000_0000_0000_0000 });
    cpu.fpu_set_reg(6, rust_dos::f80::F80 { st: 0x3FFF_4000_0000_0000_0000 });
    cpu.sse.xmm[0] = 0x7FC0_0000;
    let fpu = reply(&mut cpu, &mut hub, Cmd::GetFpu).unwrap();
    assert_eq!(fpu["st"][0]["tag"], "valid");
    assert_eq!(fpu["st"][0]["value"], Value::Null, "2^1329 is beyond a double");
    assert_eq!(fpu["st"][1]["tag"], "special", "a denormal");
    assert_eq!(fpu["st"][1]["value"], 0.0);
    assert_eq!(fpu["st"][2]["tag"], "special", "an unnormal");
    assert_eq!(fpu["st"][3]["tag"], "valid");
    assert_eq!(fpu["tag"], "28FF", "FSTENV's tag word");
    assert_eq!(fpu["xmm"][0]["ps"][0], Value::Null, "a NaN single");
}

/// The first instruction `/api/disasm` decodes at `addr`: its length
/// and text.
fn first_instruction(cpu: &mut Cpu, addr: &str, bits: Option<u32>) -> (u64, String) {
    let (mut hub, cmd) = (DebugHub::disabled(), Cmd::Disasm { addr: Some(addr.into()), count: 1, bits });
    let v = reply(cpu, &mut hub, cmd).unwrap();
    (v["rows"][0]["len"].as_u64().unwrap(), v["rows"][0]["asm"].as_str().unwrap().to_string())
}

#[test]
fn a_linear_address_disassembles_as_the_running_code() {
    let mut cpu = Cpu::new(".".into());
    // mov eax,[esp+14h] in 32-bit code; 16-bit code reads its first three
    // bytes as mov ax,[si+24h].
    for (i, &b) in [0x8B, 0x44, 0x24, 0x14].iter().enumerate() {
        cpu.bus.write_8(0x2000 + i, b);
    }
    assert_eq!(first_instruction(&mut cpu, "lin:2000", None).0, 3, "real mode: 16-bit");
    // The running code is 32-bit, as under the built-in Windows.
    cpu.cr0 |= crate::cpu::CR0_PE;
    let mut cs = *cpu.seg_cache(crate::cpu::Seg::CS);
    cs.attr |= crate::cpu::ATTR_DB;
    cpu.set_seg_cache(crate::cpu::Seg::CS, cs);
    for addr in ["lin:2000", "phys:2000"] {
        let (len, asm) = first_instruction(&mut cpu, addr, None);
        assert_eq!(len, 4, "{}: {}", addr, asm);
        assert!(asm.contains("eax") && asm.contains("esp"), "{}: {}", addr, asm);
    }
    assert_eq!(first_instruction(&mut cpu, "lin:2000", Some(16)).0, 3, "bits=16 says so");
    // A branch's target is a linear address, like the rows' labels.
    for (i, &b) in [0xE8, 0x10, 0x00, 0x00, 0x00].iter().enumerate() {
        cpu.bus.write_8(0x3000 + i, b);
    }
    let (_, asm) = first_instruction(&mut cpu, "lin:3000", None);
    assert!(asm.contains("3015"), "{}", asm);
    let bad = Cmd::Disasm { addr: Some("lin:2000".into()), count: 1, bits: Some(8) };
    assert_eq!(reply(&mut cpu, &mut DebugHub::disabled(), bad).unwrap_err().0, 400);
}

#[test]
fn an_adapter_without_a_dac_answers_present_false() {
    use crate::video::adapter::Adapter;
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let vga = reply(&mut cpu, &mut hub, Cmd::VgaDac).unwrap();
    assert_eq!(vga["present"], true, "{}", vga);
    assert_eq!(vga["entries"].as_array().map(Vec::len), Some(256));
    for adapter in [
        Adapter::Ega,
        Adapter::Cga,
        Adapter::Tandy,
        Adapter::Pcjr,
        Adapter::Hercules,
    ] {
        *cpu.bus.vga.adapter = adapter;
        let v = reply(&mut cpu, &mut hub, Cmd::VgaDac).unwrap();
        assert_eq!(v, json!({"adapter": adapter.name(), "present": false}));
    }
}

#[test]
fn coverage_is_given_to_the_server_to_format() {
    use super::coverage::{CoverageFilter, CoverageFormat};
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    // Up to a million entries: the emulator's thread hands them over
    // rather than building their JSON while the machine waits.
    let get = Cmd::CoverageGet {
        filter: CoverageFilter::ALL,
        format: CoverageFormat::Entries,
        limit: 10,
    };
    assert!(matches!(
        handle(&mut cpu, &mut hub, get),
        Reply::Coverage(_)
    ));
}

#[test]
fn deterministic_mode_turns_coverage_on_and_off_only_while_paused() {
    let (mut cpu, mut hub) = mouse_machine(3, 639, 199);
    hub.deterministic = Some(rust_dos::deterministic::default_start());
    let on = || Cmd::CoverageSet {
        enabled: Some(true),
        clear: true,
        cr3: None,
    };
    assert_eq!(reply(&mut cpu, &mut hub, on()).unwrap_err().0, 409);
    hub.pause_at_start(&cpu);
    reply(&mut cpu, &mut hub, on()).unwrap();
}

#[test]
fn status_says_what_draws_the_window() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    hub.display = "OpenGL 3.3 on a chip (a vendor), Gl330".to_string();
    let status = reply(&mut cpu, &mut hub, Cmd::Status { reset_peak: false }).unwrap();
    assert_eq!(status["display"], "OpenGL 3.3 on a chip (a vendor), Gl330");
}

#[test]
fn status_gives_the_mouse_with_its_steering_beside_the_rest() {
    let (mut cpu, mut hub) = mouse_machine(3, 639, 199);
    (cpu.bus.mouse.callback_cs, cpu.bus.mouse.callback_ip) = (0x1234, 0x5678);
    cpu.bus.mouse.callback_mask = 0x1F;
    let status = reply(&mut cpu, &mut hub, Cmd::Status { reset_peak: false }).unwrap();
    assert_eq!(status["mouse"]["steering"], false);
    assert_eq!(status["mouse"]["event_handler"], "1234:5678 mask 001F");
}

#[test]
fn only_a_status_that_asks_sets_the_audio_peak_back_to_0() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let mut peak = |cpu: &mut Cpu, reset_peak| {
        let status = reply(cpu, &mut hub, Cmd::Status { reset_peak }).unwrap();
        assert_eq!(status["audio"]["peak_reset"], "on_request");
        status["audio"]["peak"].as_u64().unwrap()
    };
    cpu.bus.audio_peak = 1234;
    // Another reader's plain reads leave it as it is.
    assert_eq!(peak(&mut cpu, false), 1234);
    assert_eq!(peak(&mut cpu, false), 1234);
    // The reset's reply still has the value it clears.
    assert_eq!(peak(&mut cpu, true), 1234);
    assert_eq!(cpu.bus.audio_peak, 0);
    assert_eq!(peak(&mut cpu, false), 0);
    cpu.bus.audio_peak = 7;
    assert_eq!(peak(&mut cpu, false), 7);
}

#[test]
fn win32_without_a_program_has_no_processes() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    cpu.bus.win32.enabled = true;
    let v = reply(&mut cpu, &mut hub, Cmd::Win32).unwrap();
    let expected = json!({
        "enabled": true,
        "active": false,
        "pending": null,
        "processes": [],
        "thread_times": [],
        "trace": "collapsed",
        "page_file": null,
    });
    assert_eq!(v, expected);
}

#[test]
fn win32_trace_level_changes_at_run_time() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let all = Cmd::Win32Trace(rust_dos::config::Win32Trace::All);
    assert_eq!(reply(&mut cpu, &mut hub, all).unwrap()["trace"], "all");
    assert_eq!(rust_dos::win32::trace::level(&cpu), rust_dos::config::Win32Trace::All);
    assert_eq!(reply(&mut cpu, &mut hub, Cmd::Win32).unwrap()["trace"], "all");
}

#[test]
fn ddraw_without_a_program_has_no_surfaces() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let v = reply(&mut cpu, &mut hub, Cmd::Win32Ddraw).unwrap();
    let expected = json!({
        "mode": null,
        "mode_owner": 0,
        "exclusive": 0,
        "binds": {"all": 0, "kept": 0},
        "screen_draws": {
            "direct": 0,
            "direct_vertices": 0,
            "pipeline": 0,
            "pipeline_vertices": 0,
        },
        "geometry_draws": {
            "card": 0,
            "card_vertices": 0,
            "card_lit_vertices": 0,
            "pipeline": 0,
            "pipeline_vertices": 0,
            "pipeline_lit_vertices": 0,
            "pipeline_for_lights": 0,
        },
        "copies": {"made": 0, "bytes": 0, "palettes": 0},
        "gl_draws": {
            "card": 0,
            "card_vertices": 0,
            "refused": 0,
            "no_card": 0,
            "asked": 0,
            "numbers": 0,
            "modelview": 0,
            "light": 0,
            "shininess": 0,
            "material": 0,
            "flat": 0,
            "sides": 0,
            "edges": 0,
        },
        "surfaces": [],
    });
    assert_eq!(v, expected);
    let e = reply(&mut cpu, &mut hub, Cmd::Win32Surface { id: 1, keyed: false }).unwrap_err();
    assert_eq!(e.0, 404, "{}", e.1);
}

#[test]
fn win32_snapshot_reads_as_json() {
    use rust_dos::win32::snapshot::*;
    let event = ObjectInfo {
        id: 7,
        kind: "event",
        state: vec![("manual", Field::Bool(false)), ("signaled", Field::Bool(true))],
        name: Some("go".into()),
        refs: 2,
    };
    let thread = ObjectInfo {
        id: 3,
        kind: "thread",
        state: vec![("id", Field::Id(0xFFF0_0048)), ("exit_code", Field::Code(None))],
        name: None,
        refs: 2,
    };
    let snapshot = Snapshot {
        enabled: true,
        active: true,
        pending: None,
        processes: vec![ProcessInfo {
            id: 0xFFF0_0024,
            name: "T.EXE".into(),
            path: "C:\\T.EXE".into(),
            command_line: Some("T.EXE /x".into()),
            image_base: 0x40_0000,
            running: true,
            root: true,
            std: [4, 8, 12],
            modules: vec![ModuleInfo {
                name: "KERNEL32.DLL".into(),
                base: 0xBFF7_0000,
                size: 0x1_0000,
                entry: 0,
                builtin: true,
            }],
            threads: vec![ThreadInfo {
                id: 0xFFF0_0048,
                state: ThreadState::Waiting,
                eip: 0x40_1000,
                esp: 0x6F_FF00,
                last_error: 6,
                suspended: 0,
                wait: Some(WaitInfo {
                    objects: vec![(Some(16), event.clone())],
                    timeout_ms: Some(500),
                    ..WaitInfo::default()
                }),
                ..ThreadInfo::default()
            }],
            handles: vec![
                HandleInfo { handle: 16, object: event },
                HandleInfo { handle: 20, object: thread },
            ],
            ..ProcessInfo::default()
        }],
    };
    let v = super::win32::snapshot_json(&snapshot);
    let p = &v["processes"][0];
    assert_eq!(p["id"], "FFF00024");
    assert_eq!(p["command_line"], "T.EXE /x");
    assert_eq!(p["exit_code"], Value::Null);
    assert_eq!(p["modules"][0], json!({"name": "KERNEL32.DLL", "base": "BFF70000", "size": "00010000", "entry": null, "builtin": true}));
    let t = &p["threads"][0];
    assert_eq!((t["state"].as_str(), t["registers"].as_str()), (Some("waiting"), Some("saved")));
    assert_eq!((t["eip"].as_str(), t["esp"].as_str()), (Some("00401000"), Some("006FFF00")));
    assert_eq!(t["last_error"], 6);
    assert_eq!(t["wait"]["timeout_ms"], 500);
    assert_eq!(t["wait"]["critical_section"], Value::Null);
    assert_eq!(t["wait"]["objects"][0]["handle"], 16);
    assert_eq!(t["wait"]["objects"][0]["kind"], "event");
    let event = json!({"handle": 16, "object": 7, "kind": "event", "state": {"manual": false, "signaled": true}, "name": "go", "refs": 2});
    assert_eq!(p["handles"][0], event);
    assert_eq!(p["handles"][1]["state"], json!({"id": "FFF00048", "exit_code": null}));
}

/// A boot sector starts again at the same place with the same stack. With an
/// interrupt waiting, or from its handler, the reboot left the machine's
/// resume at the breakpoint there unused, and the new start was taken for a
/// return to it: the breakpoint was missed.
#[test]
fn a_resume_is_forgotten_when_the_machine_reboots() {
    for in_handler in [false, true] {
        let name = format!("reboot-resume-{in_handler}");
        let (mut cpu, mut hub) = machine(&name);
        let mut image = vec![0; 1_474_560];
        // INC BX; NOP; JMP $
        image[..4].copy_from_slice(&[0x43, 0x90, 0xEB, 0xFE]);
        image[510..512].copy_from_slice(&[0x55, 0xAA]);
        let dir = crate::test_dir::path(&format!("debug-{name}"));
        std::fs::write(dir.join("T.IMG"), image).unwrap();
        let until_paused = |cpu: &mut Cpu, hub: &mut DebugHub| {
            for _ in 0..200 {
                if !hub.paused {
                    run(cpu, hub, 1);
                }
            }
            assert!(hub.paused, "in handler: {in_handler}");
            assert_eq!((cpu.cs(), cpu.ip()), (0, 0x7C00));
        };
        let start = Cmd::AddBreakpoint {
            addr: "0000:7C00".into(),
            once: false,
        };
        ask(&mut cpu, &mut hub, start, 0).unwrap();
        let boot = Cmd::Run {
            command: "BOOT T.IMG".into(),
            stop_at_entry: false,
            queue: false,
        };
        let _reply = send(&mut cpu, &mut hub, boot);
        until_paused(&mut cpu, &mut hub);
        let starts = cpu.bus.power_ons;

        raise_irq0(&mut cpu);
        if in_handler {
            let (ip, cs) = (cpu.bus.read_16(0x20), cpu.bus.read_16(0x22));
            let handler = Cmd::AddBreakpoint {
                addr: format!("{cs:04X}:{ip:04X}"),
                once: true,
            };
            ask(&mut cpu, &mut hub, handler, 0).unwrap();
            let go_on = Cmd::Resume {
                until: None,
                until_ms: None,
            };
            stopped_by(&mut cpu, &mut hub, go_on, "breakpoint");
            assert_eq!((cpu.cs(), cpu.ip()), (cs, ip));
        }
        ask(&mut cpu, &mut hub, Cmd::Reboot, 0).unwrap();
        until_paused(&mut cpu, &mut hub);
        assert_eq!(cpu.bus.power_ons, starts + 1);
    }
}
