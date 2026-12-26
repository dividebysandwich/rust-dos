//! Input that waits for the machine (`wait_text`, `wait_address`,
//! `wait_frame`, `wait_poll`), and the window's input recorded and
//! played back, in deterministic mode.

use super::*;
use crate::cpu::CoreMode;
use crate::debug::WindowInput;

fn batch(events: Value) -> Cmd {
    let events: Vec<InputEvent> = serde_json::from_value(events).unwrap();
    Cmd::Input {
        events,
        wait: false,
    }
}

/// What a run gives to compare: the instructions executed, memory, and
/// the journal but for the host's time.
type Outcome = (u64, Vec<u8>, Vec<Value>);

fn outcome(cpu: &Cpu, hub: &DebugHub) -> Outcome {
    let journal = entries(hub)
        .into_iter()
        .map(|mut e| {
            e.as_object_mut().unwrap().remove("t_ms");
            e
        })
        .collect();
    (cpu.executed, cpu.bus.ram().to_vec(), journal)
}

/// A .COM program that counts CX down from FFFFh three times, about
/// 65 ms at 3000 cycles, then exits: MOV AX,4C00h; INT 21h at `SLOW_END`.
const SLOW: [u8; 20] = [
    0xB9, 0xFF, 0xFF, 0xE2, 0xFE, 0xB9, 0xFF, 0xFF, 0xE2, 0xFE, 0xB9, 0xFF, 0xFF, 0xE2, 0xFE, 0xB8,
    0x00, 0x4C, 0xCD, 0x21,
];
const SLOW_END: u32 = 15;

/// Send `script` at the startup pause and run to `until_ms` in host frames
/// of `frame_ms`, with SLOW.COM on C: beside PROBE.COM.
fn scripted(name: &str, script: Value, until_ms: u64, frame_ms: u64) -> (Box<Cpu>, DebugHub) {
    let core = Cpu::new(".".into()).core;
    scripted_on(core, name, script, until_ms, frame_ms)
}

fn scripted_on(
    core: CoreMode,
    name: &str,
    script: Value,
    until_ms: u64,
    frame_ms: u64,
) -> (Box<Cpu>, DebugHub) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    cpu.core = core;
    std::fs::write(
        crate::test_dir::path(&format!("det-{name}")).join("SLOW.COM"),
        SLOW,
    )
    .unwrap();
    reply(&mut cpu, &mut hub, batch(script)).unwrap();
    reply(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: Some(until_ms),
        },
    )
    .unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 2000, frame_ms);
    assert!(hub.paused, "stopped at until_ms");
    (cpu, hub)
}

/// Where SLOW.COM exits, as a linear address: it is loaded at the same
/// place whenever it is typed at the prompt of a fresh machine. It is
/// still counting when the input after its Enter goes in.
fn slow_end() -> u32 {
    let (cpu, _) = scripted(
        "slow-entry",
        json!([{"type": "type", "text": "SLOW\n"}]),
        1500,
        16,
    );
    assert_eq!(cpu.programs.started, 1);
    cpu.programs.entry as u32 + SLOW_END
}

#[test]
fn a_script_waiting_for_text_and_the_keyboard_runs_the_same_whatever_the_frames() {
    let script = json!([
        {"type": "wait_text", "text": "C:\\>", "label": "prompt"},
        {"type": "type", "text": "PROBE\n"},
        {"type": "wait_poll", "device": "keyboard"},
        {"type": "type", "text": "X"},
    ]);
    let run = |name, frame_ms| {
        let (cpu, hub) = scripted(name, script.clone(), 2000, frame_ms);
        outcome(&cpu, &hub)
    };
    let a = run("text-a", 16);
    let b = run("text-b", 41);
    assert_eq!(a.0, b.0);
    assert!(a.1 == b.1, "the same memory");
    assert_eq!(a.2, b.2, "the same journal");
    let met: Vec<&Value> = a.2.iter().filter(|e| e["type"] == "wait_met").collect();
    assert_eq!(met.len(), 2, "{:?}", met);
    assert_eq!(
        (met[0]["event"].as_str(), met[0]["label"].as_str()),
        (Some("wait_text"), Some("prompt"))
    );
    assert!(a.2.iter().any(|e| e["type"] == "program_started"));
    assert!(
        a.2.iter().any(|e| e["type"] == "input_delivered"),
        "the whole script went in"
    );
}

#[test]
fn a_wait_for_an_address_ends_once_the_program_runs_there() {
    let entry = slow_end();
    let script = json!([
        {"type": "type", "text": "SLOW\n"},
        {"type": "wait_address", "lin": format!("{:X}", entry), "code": "B8 00 4C CD"},
        {"type": "type", "text": "Y"},
    ]);
    let (cpu, hub) = scripted("address", script, 2000, 16);
    let started = entries_of(&hub, "program_started").pop().expect("SLOW ran");
    let met = entries_of(&hub, "wait_met").pop().expect("the wait ended");
    assert_eq!(met["lin"], format!("{:08X}", entry));
    assert!(
        met["icount"].as_u64() > started["icount"].as_u64(),
        "after the program started"
    );
    assert_eq!(entries_of(&hub, "input_delivered").len(), 1);
    assert!(!hub.wants_address(), "the hook no longer looks for it");
    assert_eq!(cpu.programs.started, 1);
}

#[test]
fn a_wait_started_within_a_host_frame_sees_every_instruction() {
    // SLOW's INT 21h, inside the block that starts at its MOV AX, which
    // runs once, in the host frame that the wait starts in.
    let int21 = slow_end() + 3;
    let met = [CoreMode::Normal, CoreMode::Dynamic].map(|core| {
        let script = json!([
            {"type": "type", "text": "SLOW\n"},
            {"type": "wait_address", "lin": format!("{:X}", int21), "code": "CD 21"},
        ]);
        let name = format!("address-{core:?}");
        let (_, hub) = scripted_on(core, &name, script, 2000, 2000);
        let met = entries_of(&hub, "wait_met").pop();
        met.expect("the wait ended")["icount"].as_u64()
    });
    assert_eq!(met[0], met[1]);
}

#[test]
fn a_wait_that_times_out_fails_its_request_and_drops_the_rest() {
    let (cpu, hub) = scripted(
        "timeout",
        json!([
            {"type": "wait_text", "text": "NEVER SHOWN", "timeout_ms": 300, "label": "title"},
            {"type": "type", "text": "PROBE\n"},
        ]),
        1500,
        16,
    );
    let failed = entries_of(&hub, "op_failed")
        .pop()
        .expect("the request failed");
    let error = failed["error"].as_str().unwrap();
    assert!(
        error.starts_with("wait_timeout: wait_text 'title' (event 0) not met within 300 ms"),
        "{}",
        error
    );
    assert_eq!(failed["wait"]["text"], "NEVER SHOWN");
    // About 300 ms after the first input point.
    let at_ms = failed["emu_ns"].as_u64().unwrap() / 1_000_000;
    assert!((300..=330).contains(&at_ms), "failed at {} ms", at_ms);
    assert_eq!(
        cpu.programs.started, 0,
        "the typing after the wait was dropped"
    );
    assert!(entries_of(&hub, "input_delivered").is_empty());
}

#[test]
fn an_address_reached_with_other_code_there_is_no_hit() {
    let entry = slow_end();
    let script = json!([
        {"type": "type", "text": "SLOW\n"},
        {"type": "wait_address", "lin": format!("{:X}", entry), "code": "90 90", "timeout_ms": 1000},
    ]);
    let (_, hub) = scripted("other-code", script, 2000, 16);
    let failed = entries_of(&hub, "op_failed")
        .pop()
        .expect("the wait timed out");
    let error = failed["error"].as_str().unwrap();
    assert!(error.starts_with("wait_timeout: wait_address"), "{}", error);
    assert!(
        error.ends_with("reached 1 times with B800 there"),
        "{}",
        error
    );
    assert_eq!(failed["wait"]["other_code_hits"], 1);
}

#[test]
fn a_frame_hash_from_one_run_ends_a_wait_in_another() {
    let (mut cpu, mut hub) = scripted(
        "frame-a",
        json!([{"type": "type", "text": "PROBE\n"}]),
        1500,
        16,
    );
    let shown = reply(&mut cpu, &mut hub, Cmd::FrameHash).unwrap();
    let hash = shown["hash"].as_str().unwrap().to_string();
    assert_eq!(
        (shown["width"].as_u64(), shown["height"].as_u64()),
        (Some(640), Some(400))
    );
    let script = json!([
        {"type": "type", "text": "PROBE\n"},
        {"type": "wait_frame", "hash": hash, "timeout_ms": 5000},
        {"type": "type", "text": "Z"},
    ]);
    let (_, hub) = scripted("frame-b", script, 2000, 41);
    let met = entries_of(&hub, "wait_met")
        .pop()
        .expect("the picture came");
    assert_eq!(met["hash"], hash);
    assert!(
        met["emu_ns"].as_u64().unwrap() <= 1_500_000_000,
        "by the time the first run took it"
    );
}

/// The scan codes that type PROBE and Enter.
const PROBE_KEYS: [u8; 6] = [0x19, 0x13, 0x18, 0x30, 0x12, 0x1C];

/// A deterministic run to 2 s with the window's input recorded: the keys
/// that type PROBE, and some mouse input, given between host frames of
/// 16 ms as a person would. The run and the script written.
fn recorded_run() -> (Outcome, String) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine("record");
    let path = crate::test_dir::path("det-record").join("recorded.json");
    hub.record_input(path.clone());
    reply(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: Some(2000),
        },
    )
    .unwrap();
    // Input at these frames: odd gaps, a key held over a few frames, and
    // two keys going down between the same two frames.
    let mut at = std::collections::BTreeMap::new();
    let mut frame = 7;
    for (i, scan) in PROBE_KEYS.into_iter().enumerate() {
        at.entry(frame)
            .or_insert_with(Vec::new)
            .push(WindowInput::Key {
                scan,
                extended: false,
                down: true,
            });
        frame += 1 + i % 3;
        at.entry(frame)
            .or_insert_with(Vec::new)
            .push(WindowInput::Key {
                scan,
                extended: false,
                down: false,
            });
        if i == 2 {
            at.entry(frame)
                .or_insert_with(Vec::new)
                .push(WindowInput::MouseTo { x: 40, y: 16 });
            at.entry(frame)
                .or_insert_with(Vec::new)
                .push(WindowInput::MouseBy { dx: 2.5, dy: -1.25 });
            at.entry(frame)
                .or_insert_with(Vec::new)
                .push(WindowInput::Button { idx: 0, down: true });
        }
        frame += 2 + i % 2;
    }
    for n in 0..2000 {
        for input in at.remove(&n).unwrap_or_default() {
            hub.window_input(&mut cpu, input);
        }
        run_deterministic(&mut cpu, &mut hub, &mut mode, 1, 16);
        if hub.paused {
            break;
        }
    }
    assert!(hub.paused && at.is_empty());
    hub.finish_recording(&mut cpu);
    (outcome(&cpu, &hub), std::fs::read_to_string(path).unwrap())
}

#[test]
fn recorded_window_input_plays_back_as_the_same_run() {
    let (recorded, script) = recorded_run();
    let events = crate::debug::parse_script(&script).unwrap();
    assert!(
        events.iter().any(|e| matches!(e, InputEvent::Wait { .. })),
        "{}",
        script
    );
    let (mut cpu, mut hub, mut mode) = deterministic_machine("replay");
    reply(
        &mut cpu,
        &mut hub,
        Cmd::Input {
            events,
            wait: false,
        },
    )
    .unwrap();
    reply(
        &mut cpu,
        &mut hub,
        Cmd::Resume {
            until: None,
            until_ms: Some(2000),
        },
    )
    .unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 2000, 41);
    assert!(hub.paused);
    let replayed = outcome(&cpu, &hub);
    assert_eq!(cpu.programs.started, 1, "PROBE ran");
    assert_eq!(recorded.0, replayed.0, "the same instructions");
    assert!(recorded.1 == replayed.1, "the same memory");
}

#[test]
fn a_script_plays_without_the_debug_server() {
    let (mut cpu, _) = mouse_machine(0x13, 639, 199);
    let mut hub = DebugHub::disabled();
    let script = r#"[{"type": "mouse", "x": 100, "y": 50, "coords": "virtual"}]"#;
    let events = crate::debug::parse_script(script).unwrap();
    hub.queue_script(&cpu, &events).unwrap();
    hub.poll(&mut cpu);
    cpu.set_ax(3);
    rust_dos::interrupts::int33::handle(&mut cpu);
    assert_eq!((cpu.cx(), cpu.dx()), (100, 50));
}

/// The window's key, recorded in deterministic mode: it waits in the
/// queue for an input point.
fn window_key(cpu: &mut Cpu, hub: &mut DebugHub, name: &str) {
    let path = crate::test_dir::path(&format!("det-{name}")).join("recorded.json");
    hub.record_input(path);
    let key = WindowInput::Key {
        scan: 0x1E,
        extended: false,
        down: true,
    };
    hub.window_input(cpu, key);
}

#[test]
fn the_windows_input_outlives_a_wait_that_times_out() {
    let (mut cpu, mut hub, _) = deterministic_machine("window-after-wait");
    let script = json!([
        {"type": "wait_text", "text": "NEVER SHOWN", "timeout_ms": 0},
        {"type": "type", "text": "B"},
    ]);
    reply(&mut cpu, &mut hub, batch(script)).unwrap();
    window_key(&mut cpu, &mut hub, "window-after-wait");
    let before = cpu.bus.kbc.pending();
    hub.process_input(&mut cpu);
    assert!(entries_of(&hub, "op_failed").pop().is_some(), "the wait failed");
    assert!(hub.input.is_empty());
    assert_eq!(cpu.bus.kbc.pending(), before + 1, "the window's key went in");
}

#[test]
fn clearing_the_queue_leaves_the_windows_input() {
    let (mut cpu, mut hub, _) = deterministic_machine("window-after-clear");
    let script = json!([{"type": "wait", "ms": 5000}, {"type": "type", "text": "B"}]);
    reply(&mut cpu, &mut hub, batch(script)).unwrap();
    window_key(&mut cpu, &mut hub, "window-after-clear");
    reply(&mut cpu, &mut hub, Cmd::InputClear).unwrap();
    assert_eq!(hub.input.len(), 1);
    assert!(matches!(hub.input.front(), Some(LowInput::Window(_))));
    // The settings window opening drops it with the keys it let go of.
    hub.window_released(&cpu);
    assert!(hub.input.is_empty());
}
/// Send `script` at the startup pause and resume until the wait labelled
/// `label` ends, `after_ms` after it was met, or `until_ms`.
fn to_wait(
    name: &str,
    script: Value,
    label: &str,
    after_ms: u64,
    until_ms: u64,
) -> (Box<Cpu>, DebugHub) {
    let (mut cpu, mut hub, mut mode) = deterministic_machine(name);
    reply(&mut cpu, &mut hub, batch(script)).unwrap();
    let cmd = Cmd::ResumeToWait {
        label: label.into(),
        after_ms,
        until_ms: Some(until_ms),
    };
    reply(&mut cpu, &mut hub, cmd).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 2000, 16);
    assert!(hub.paused, "stopped");
    (cpu, hub)
}

/// Types PROBE once the prompt shows, and X once PROBE asks for a key.
fn probe_script() -> Value {
    json!([
        {"type": "wait_text", "text": "C:\\>", "label": "prompt"},
        {"type": "type", "text": "PROBE\n"},
        {"type": "wait_poll", "device": "keyboard", "label": "probe"},
        {"type": "type", "text": "X"},
    ])
}

#[test]
fn until_wait_pauses_the_given_time_after_the_wait_is_met() {
    for after_ms in [0, 250] {
        let name = format!("to-wait-{after_ms}");
        let (cpu, hub) = to_wait(&name, probe_script(), "probe", after_ms, 5000);
        let met = entries_of(&hub, "wait_met")
            .into_iter()
            .find(|e| e["label"] == "probe")
            .expect("the wait was met");
        let met_ns = met["emu_ns"].as_u64().unwrap();
        let stop = entries_of(&hub, "paused").pop().unwrap();
        assert_eq!(stop["reason"], "wait", "{}", stop);
        assert_eq!(stop["wait"]["label"], "probe");
        assert_eq!(stop["wait"]["met"], true);
        assert_eq!(stop["wait"]["ended_ns"], met_ns);
        assert_eq!(stop["wait"]["after_ms"], after_ms);
        let now = cpu.bus.clock.now_ns();
        if after_ms == 0 {
            assert_eq!(now, met_ns, "at the input point where it was met");
        } else {
            let at = (met_ns / 1_000_000 + after_ms) * 1_000_000;
            assert!((at..at + 1_000_000).contains(&now), "{} for {}", now, at);
        }
        assert!(hub.wait_stop.is_none());
    }
}

#[test]
fn a_stop_after_a_wait_is_the_stop_at_its_time() {
    let (anchored, hub) = to_wait("to-wait-same", probe_script(), "probe", 250, 5000);
    let until_ms = anchored.bus.clock.now_ns() / 1_000_000;
    let (mut cpu, mut hub2, mut mode) = deterministic_machine("to-wait-fixed");
    reply(&mut cpu, &mut hub2, batch(probe_script())).unwrap();
    let cmd = Cmd::Resume {
        until: None,
        until_ms: Some(until_ms),
    };
    reply(&mut cpu, &mut hub2, cmd).unwrap();
    run_deterministic(&mut cpu, &mut hub2, &mut mode, 2000, 16);
    assert!(hub2.paused);
    assert_eq!(
        (anchored.executed, anchored.bus.clock.now_ns()),
        (cpu.executed, cpu.bus.clock.now_ns())
    );
    assert!(anchored.bus.ram() == cpu.bus.ram(), "the same memory");
    let met = |h: &DebugHub| entries_of(h, "wait_met");
    let strip = |mut v: Vec<Value>| {
        for e in &mut v {
            e.as_object_mut().unwrap().remove("t_ms");
        }
        v
    };
    assert_eq!(strip(met(&hub)), strip(met(&hub2)));
}

#[test]
fn until_wait_pauses_as_its_wait_times_out() {
    let script = json!([
        {"type": "wait_text", "text": "NEVER SHOWN", "timeout_ms": 300, "label": "title"},
        {"type": "type", "text": "PROBE\n"},
    ]);
    let (cpu, hub) = to_wait("to-wait-timeout", script, "title", 1000, 5000);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"], "wait");
    assert_eq!(stop["wait"]["met"], false);
    let failed = entries_of(&hub, "op_failed")
        .pop()
        .expect("the request failed");
    assert_eq!(stop["wait"]["ended_ns"], failed["emu_ns"]);
    assert_eq!(cpu.bus.clock.now_ns(), failed["emu_ns"].as_u64().unwrap());
}

#[test]
fn until_wait_pauses_when_an_earlier_wait_drops_its_wait() {
    // "first" times out and drops the rest of the request, "title" too,
    // which then can't end: the resume stops there, not at until_ms.
    let script = json!([
        {"type": "wait_text", "text": "NEVER SHOWN", "timeout_ms": 300, "label": "first"},
        {"type": "wait_poll", "device": "keyboard", "label": "title"},
    ]);
    let (cpu, hub) = to_wait("to-wait-dropped", script, "title", 1000, 5000);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"], "wait", "{}", stop);
    assert_eq!(stop["wait"]["label"], "title");
    assert_eq!(stop["wait"]["met"], false);
    let failed = entries_of(&hub, "op_failed")
        .pop()
        .expect("the request failed");
    assert_eq!(stop["wait"]["ended_ns"], failed["emu_ns"]);
    assert_eq!(cpu.bus.clock.now_ns(), failed["emu_ns"].as_u64().unwrap());
}

#[test]
fn until_wait_pauses_when_the_queue_is_cleared() {
    let (mut cpu, mut hub, mut mode) = deterministic_machine("to-wait-cleared");
    let script = json!([{"type": "wait_text", "text": "NEVER SHOWN", "label": "title"}]);
    reply(&mut cpu, &mut hub, batch(script)).unwrap();
    let cmd = Cmd::ResumeToWait {
        label: "title".into(),
        after_ms: 0,
        until_ms: Some(5000),
    };
    reply(&mut cpu, &mut hub, cmd).unwrap();
    let cleared_ns = cpu.bus.clock.now_ns();
    reply(&mut cpu, &mut hub, Cmd::InputClear).unwrap();
    run_deterministic(&mut cpu, &mut hub, &mut mode, 2000, 16);
    assert!(hub.paused, "stopped");
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"], "wait", "{}", stop);
    assert_eq!(stop["wait"]["met"], false);
    assert_eq!(stop["wait"]["ended_ns"], cleared_ns);
    assert_eq!(cpu.bus.clock.now_ns(), cleared_ns);
}

#[test]
fn until_ms_stops_a_resume_to_a_wait_that_comes_later() {
    let script = json!([{"type": "wait_text", "text": "NEVER SHOWN", "label": "title"}]);
    let (cpu, hub) = to_wait("to-wait-limit", script, "title", 0, 400);
    let stop = entries_of(&hub, "paused").pop().unwrap();
    assert_eq!(stop["reason"], "time");
    assert_eq!(cpu.bus.clock.now_ns() / 1_000_000, 400);
    assert!(hub.wait_stop.is_some(), "until the next resume takes over");
}

#[test]
fn until_wait_needs_a_queued_wait_with_its_label() {
    let (mut cpu, mut hub, _) = deterministic_machine("to-wait-refused");
    let cmd = |label: &str| Cmd::ResumeToWait {
        label: label.into(),
        after_ms: 0,
        until_ms: None,
    };
    let refused = reply(&mut cpu, &mut hub, cmd("title")).unwrap_err();
    assert_eq!(refused.0, 400);
    assert!(
        refused.1.contains("no wait labelled 'title'"),
        "{}",
        refused.1
    );
    reply(
        &mut cpu,
        &mut hub,
        batch(json!([{"type": "wait_mode", "label": "title"}])),
    )
    .unwrap();
    reply(&mut cpu, &mut hub, cmd("other")).unwrap_err();
    reply(&mut cpu, &mut hub, cmd("title")).unwrap();
    let mut live = DebugHub::for_tests(&cpu);
    let refused = reply(&mut cpu, &mut live, cmd("title")).unwrap_err();
    assert!(
        refused.1.contains("needs deterministic mode"),
        "{}",
        refused.1
    );
}
#[test]
fn a_wait_for_a_size_ends_at_once_when_the_picture_has_it() {
    // The prompt's text mode is 640 by 400 from the start.
    let script = json!([
        {"type": "wait_mode", "width": 640, "height": 400, "label": "text", "timeout_ms": 500},
        {"type": "wait_mode", "width": 800, "height": 600, "label": "svga", "timeout_ms": 500},
    ]);
    let (_, hub) = to_wait("size", script, "svga", 0, 5000);
    let met = entries_of(&hub, "wait_met")
        .pop()
        .expect("the text mode's size");
    assert_eq!(
        (&met["label"], &met["width"]),
        (&json!("text"), &json!(640))
    );
    assert_eq!(met["waited_ms"], 0);
    let failed = entries_of(&hub, "op_failed").pop().expect("no 800 by 600");
    let error = failed["error"].as_str().unwrap();
    assert!(
        error.starts_with("wait_timeout: wait_mode 'svga'"),
        "{}",
        error
    );
    let half: InputEvent =
        serde_json::from_value(json!({"type": "wait_mode", "width": 640})).unwrap();
    assert!(crate::debug::wait::Until::of(&half).is_err());
}
