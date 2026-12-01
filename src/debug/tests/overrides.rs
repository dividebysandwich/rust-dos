//! Function overrides: the machine stops at an armed entry, the client
//! answers with the function's effect or has the original run, and calls
//! guest functions back from the stop.

use super::*;
use crate::debug::overrides::{Call, Complete, FpuWrite, Ret};

/// LIFT.COM: AX=5, BX=7, CALL F, MOV [0200h],AX, then exit.
/// F (0116h): MUL BX; INC AX; MOV [0202h],AX; RET. AX becomes 36 (24h).
/// G (0120h): AX = the word argument + BX, RET 2.
/// H (0130h): CALL F; RET.
const LIFT: &[(u16, &[u8])] = &[
    (
        0x100,
        &[
            0xB8, 0x05, 0x00, 0xBB, 0x07, 0x00, 0xE8, 0x0D, 0x00, 0xA3, 0x00, 0x02,
        ],
    ),
    (0x10C, &[0xB8, 0x00, 0x4C, 0xCD, 0x21]),
    (0x116, &[0xF7, 0xE3, 0x40, 0xA3, 0x02, 0x02, 0xC3]),
    (
        0x120,
        &[
            0x55, 0x8B, 0xEC, 0x8B, 0x46, 0x04, 0x03, 0xC3, 0x5D, 0xC2, 0x02, 0x00,
        ],
    ),
    (0x130, &[0xE8, 0xE3, 0xFF, 0xC3]),
];

/// A machine stopped at LIFT.COM's entry, and its code segment.
fn lift(name: &str) -> (Box<Cpu>, DebugHub, String) {
    let dir = crate::test_dir::path(&format!("override-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut code = vec![0x90u8; 0x40];
    for (at, bytes) in LIFT {
        let at = (*at - 0x100) as usize;
        code[at..at + bytes.len()].copy_from_slice(bytes);
    }
    std::fs::write(dir.join("LIFT.COM"), code).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.load_shell();
    let mut hub = DebugHub::for_tests(&cpu);
    run(&mut cpu, &mut hub, 20);
    let stop = ask(
        &mut cpu,
        &mut hub,
        Cmd::Run {
            command: "LIFT.COM".into(),
            stop_at_entry: true,
            queue: false,
        },
        50,
    )
    .unwrap();
    let cs = stop["registers"]["cs"].as_str().unwrap().to_string();
    (cpu, hub, cs)
}

fn arm(cpu: &mut Cpu, hub: &mut DebugHub, addr: String) {
    let cmd = Cmd::AddOverride {
        addr,
        ret: Ret::Near,
        pop: 0,
        code: Some(vec![0xF7, 0xE3]),
        name: Some("f".into()),
    };
    ask(cpu, hub, cmd, 0).unwrap();
}

/// Resume, and the next stop.
fn go(cpu: &mut Cpu, hub: &mut DebugHub) -> Value {
    ask(
        cpu,
        hub,
        Cmd::Resume {
            until: None,
            until_ms: None,
        },
        0,
    )
    .unwrap();
    ask(cpu, hub, Cmd::WaitPause, 50).unwrap()
}

fn effect(memory: Vec<(String, Vec<u8>)>, registers: Value) -> Complete {
    let Value::Object(registers) = registers else {
        panic!("an object")
    };
    Complete {
        original: false,
        memory,
        registers,
        fpu: None,
        ret: None,
        pop: None,
        charge: 0,
        resume: true,
    }
}

/// What the program leaves at 010Ch: AX, DX, SP and the words at 0200h
/// and 0202h.
fn outcome(cpu: &Cpu, cs: &str) -> (u16, u16, u16, Vec<u8>) {
    let base = u32::from_str_radix(cs, 16).unwrap() as usize * 16;
    let words = (0..4).map(|i| cpu.bus.peek_8(base + 0x200 + i)).collect();
    (cpu.ax(), cpu.dx(), cpu.sp(), words)
}

/// The program run to 010Ch with nothing armed: its outcome and the
/// instructions it took.
fn reference() -> ((u16, u16, u16, Vec<u8>), u64) {
    let (mut cpu, mut hub, cs) = lift("reference");
    let start = cpu.executed;
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{cs}:010C"),
            once: false,
        },
        0,
    )
    .unwrap();
    let stop = go(&mut cpu, &mut hub);
    assert_eq!(stop["reason"], "breakpoint");
    (outcome(&cpu, &cs), cpu.executed - start)
}

#[test]
fn an_answer_reaches_the_state_the_function_would() {
    let (expected, ran) = reference();
    assert_eq!(expected.0, 0x24);
    let (mut cpu, mut hub, cs) = lift("answer");
    let start = cpu.executed;
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{cs}:010C"),
            once: false,
        },
        0,
    )
    .unwrap();
    let stop = go(&mut cpu, &mut hub);
    assert_eq!(stop["reason"], "override");
    assert_eq!(stop["override"]["name"], "f");
    assert_eq!(stop["override"]["depth"], 0);
    assert_eq!(stop["registers"]["ip"], "0116");
    assert_eq!(cpu.ax(), 5, "nothing of the function ran");
    // MUL BX: DX:AX = 35, INC AX, the store, then RET.
    let answer = effect(
        vec![(format!("{cs}:0202"), vec![0x24, 0x00])],
        json!({"ax": "0024", "dx": 0}),
    );
    let done = ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap();
    assert_eq!(done["returned_to"], format!("{cs}:0109"));
    let stop = go_on(&mut cpu, &mut hub);
    assert_eq!(stop["reason"], "breakpoint");
    assert_eq!(outcome(&cpu, &cs), expected);
    assert_eq!(
        cpu.executed - start,
        ran - 4,
        "the function's 4 instructions didn't run"
    );
    let completed = entries_of(&hub, "override_completed");
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0]["returned_to"], format!("{cs}:0109"));
    assert_eq!(
        reply(&mut cpu, &mut hub, Cmd::ListOverrides).unwrap()["overrides"][0]["completed"],
        1
    );
}

/// The next stop after a completion resumed the machine.
fn go_on(cpu: &mut Cpu, hub: &mut DebugHub) -> Value {
    ask(cpu, hub, Cmd::WaitPause, 50).unwrap()
}

#[test]
fn original_runs_the_guest_s_code() {
    let (expected, _) = reference();
    let (mut cpu, mut hub, cs) = lift("original");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{cs}:010C"),
            once: false,
        },
        0,
    )
    .unwrap();
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let original = Complete {
        original: true,
        ..effect(Vec::new(), json!({}))
    };
    ask(&mut cpu, &mut hub, Cmd::CompleteOverride(original), 0).unwrap();
    assert_eq!(go_on(&mut cpu, &mut hub)["reason"], "breakpoint");
    assert_eq!(outcome(&cpu, &cs), expected);
    let listed = reply(&mut cpu, &mut hub, Cmd::ListOverrides).unwrap();
    assert_eq!(
        (
            listed["overrides"][0]["hits"].as_u64(),
            listed["overrides"][0]["originals"].as_u64()
        ),
        (Some(1), Some(1))
    );
}

#[test]
fn code_that_differs_from_the_guard_runs_without_a_stop() {
    let (mut cpu, mut hub, cs) = lift("guard");
    let cmd = Cmd::AddOverride {
        addr: format!("{cs}:0116"),
        ret: Ret::Near,
        pop: 0,
        code: Some(vec![0x90]),
        name: None,
    };
    ask(&mut cpu, &mut hub, cmd, 0).unwrap();
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{cs}:010C"),
            once: false,
        },
        0,
    )
    .unwrap();
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "breakpoint");
    assert_eq!(cpu.ax(), 0x24);
}

fn call(addr: String, args: Vec<u32>, registers: Value) -> Cmd {
    let Value::Object(registers) = registers else {
        panic!("an object")
    };
    Cmd::Call(Call {
        addr,
        far: false,
        args,
        registers,
        bits: None,
    })
}

#[test]
fn a_call_back_runs_a_guest_function_and_stops_where_it_was_made() {
    let (mut cpu, mut hub, cs) = lift("call");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let sp = cpu.sp();
    // G pops its argument itself.
    let back = ask(
        &mut cpu,
        &mut hub,
        call(format!("{cs}:0120"), vec![0x10], json!({"bx": 3})),
        50,
    )
    .unwrap();
    assert_eq!(back["reason"], "call_return");
    assert_eq!(back["call"]["depth"], 0);
    assert_eq!((cpu.ax(), cpu.ip(), cpu.sp()), (0x13, 0x116, sp));
    assert_eq!(back["registers"]["ax"], "0013");
    assert_eq!(
        back["registers"]["sp"],
        format!("{sp:04X}"),
        "the stop shows the stack as before the call"
    );
    // H calls F, whose override fires inside the call.
    let inner = ask(
        &mut cpu,
        &mut hub,
        call(format!("{cs}:0130"), Vec::new(), json!({})),
        50,
    )
    .unwrap();
    assert_eq!(inner["reason"], "override");
    assert_eq!(inner["override"]["depth"], 1);
    let inner = reply(
        &mut cpu,
        &mut hub,
        Cmd::CompleteOverride(effect(Vec::new(), json!({"ax": 1}))),
    );
    assert!(
        inner.is_ok(),
        "the inner override takes its answer: {inner:?}"
    );
    let back = go_on(&mut cpu, &mut hub);
    assert_eq!(back["reason"], "call_return");
    assert_eq!((cpu.ax(), cpu.ip(), cpu.sp()), (1, 0x116, sp));

    // Now the outer one, and the program goes on as if F had run.
    let answer = effect(
        vec![(format!("{cs}:0202"), vec![0x24, 0x00])],
        json!({"ax": "0024", "dx": 0}),
    );
    ask(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: format!("{cs}:010C"),
            once: false,
        },
        0,
    )
    .unwrap();
    ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap();
    assert_eq!(go_on(&mut cpu, &mut hub)["reason"], "breakpoint");
    assert_eq!(cpu.ax(), 0x24);
    assert_eq!(cpu.sp(), sp + 2, "F's return address was popped");
}

#[test]
fn an_answer_waits_for_the_calls_back_and_the_entry() {
    let (mut cpu, mut hub, cs) = lift("wait");
    assert!(
        reply(
            &mut cpu,
            &mut hub,
            Cmd::CompleteOverride(effect(Vec::new(), json!({})))
        )
        .is_err(),
        "no override waits"
    );
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    // A step leaves the entry: the original runs, and the override's
    // answer isn't taken any more.
    ask(&mut cpu, &mut hub, Cmd::Step { count: 1 }, 50).unwrap();
    let late = reply(
        &mut cpu,
        &mut hub,
        Cmd::CompleteOverride(effect(Vec::new(), json!({}))),
    );
    assert_eq!(late.unwrap_err().0, 409);
}

#[test]
fn an_answer_that_fails_changes_nothing() {
    let (mut cpu, mut hub, cs) = lift("fails");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let (ax, sp, ip) = (cpu.ax(), cpu.sp(), cpu.ip());
    let base = u32::from_str_radix(&cs, 16).unwrap() as usize * 16;
    let before = cpu.bus.peek_8(base + 0x202);
    // The write is made, then CS, which a near return sets, fails it.
    let bad = effect(
        vec![(format!("{cs}:0202"), vec![0xAA])],
        json!({"ax": 1, "cs": "1234"}),
    );
    let refused = reply(&mut cpu, &mut hub, Cmd::CompleteOverride(bad)).unwrap_err();
    assert_eq!(refused.0, 400);
    assert!(refused.1.contains("nothing was changed"), "{}", refused.1);
    assert_eq!(
        (cpu.ax(), cpu.sp(), cpu.ip(), cpu.bus.peek_8(base + 0x202)),
        (ax, sp, ip, before)
    );
    assert!(hub.paused);
    // The override still waits for its answer.
    let answer = effect(Vec::new(), json!({"ax": 2}));
    assert_eq!(
        ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap()["returned_to"],
        format!("{cs}:0109")
    );
}

#[test]
fn charge_lets_the_function_s_time_pass() {
    let (mut cpu, mut hub, cs) = lift("charge");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let (clock, executed) = (cpu.bus.clock.icount, cpu.executed);
    let mut answer = effect(Vec::new(), json!({}));
    answer.charge = 1000;
    answer.resume = false;
    let done = ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap();
    assert_eq!(done["paused"], true);
    assert_eq!(
        (cpu.bus.clock.icount - clock, cpu.executed - executed),
        (1000, 0)
    );
}

#[test]
fn the_fpu_takes_a_result_in_st0() {
    let (mut cpu, mut hub) = (Cpu::new(".".into()), DebugHub::disabled());
    let write = FpuWrite::parse(&json!({"control": "037F", "push": [1.5]})).unwrap();
    let fpu = reply(&mut cpu, &mut hub, Cmd::SetFpu(write)).unwrap();
    assert_eq!(fpu["top"], 7);
    assert_eq!(fpu["st"][0]["value"], 1.5);
    assert_eq!(fpu["st"][0]["tag"], "valid");
    let write = FpuWrite::parse(&json!({"st": {"0": "3FFF8000000000000000"}})).unwrap();
    let fpu = reply(&mut cpu, &mut hub, Cmd::SetFpu(write)).unwrap();
    assert_eq!(fpu["st"][0]["value"], 1.0);
    let write = FpuWrite::parse(&json!({"pop": 1})).unwrap();
    assert_eq!(
        reply(&mut cpu, &mut hub, Cmd::SetFpu(write)).unwrap()["st"][7]["tag"],
        "empty"
    );
    assert!(FpuWrite::parse(&json!({"push": [1], "pushes": 1})).is_err());
}

#[test]
fn a_breakpoint_at_the_return_address_stops_after_an_answer() {
    let (mut cpu, mut hub, cs) = lift("answer-then-break");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    let at_return = Cmd::AddBreakpoint {
        addr: format!("{cs}:0109"),
        once: false,
    };
    ask(&mut cpu, &mut hub, at_return, 0).unwrap();
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let answer = effect(Vec::new(), json!({"ax": "0024", "dx": 0}));
    ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap();
    let stop = go_on(&mut cpu, &mut hub);
    assert_eq!(stop["reason"], "breakpoint");
    assert_eq!(stop["registers"]["ip"], "0109");
    assert_eq!(cpu.ax(), 0x24, "MOV [0200h],AX hasn't run");
}

#[test]
fn a_call_back_to_an_overridden_function_stops_at_its_override() {
    let (mut cpu, mut hub, cs) = lift("call-overridden");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    let sp = cpu.sp();
    let inner = ask(
        &mut cpu,
        &mut hub,
        call(format!("{cs}:0116"), Vec::new(), json!({})),
        50,
    )
    .unwrap();
    assert_eq!(inner["reason"], "override");
    assert_eq!(inner["override"]["depth"], 1);
    let answer = effect(Vec::new(), json!({"ax": "0024"}));
    ask(&mut cpu, &mut hub, Cmd::CompleteOverride(answer), 0).unwrap();
    let back = go_on(&mut cpu, &mut hub);
    assert_eq!(back["reason"], "call_return");
    assert_eq!((cpu.ax(), cpu.ip(), cpu.sp()), (0x24, 0x100, sp));
}

#[test]
fn an_answer_that_returns_by_itself_sets_the_instruction_pointer() {
    let (mut cpu, mut hub, cs) = lift("ret-none");
    arm(&mut cpu, &mut hub, format!("{cs}:0116"));
    assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
    let mut none = effect(Vec::new(), json!({"ax": "0024"}));
    none.ret = Some(Ret::None);
    let refused = reply(&mut cpu, &mut hub, Cmd::CompleteOverride(none)).unwrap_err();
    assert_eq!(refused.0, 400, "{}", refused.1);
    // Popping the return address as RET would, by the registers.
    let sp = cpu.sp() + 2;
    let mut none = effect(Vec::new(), json!({"ax": "0024", "ip": "0109", "sp": sp}));
    none.ret = Some(Ret::None);
    none.resume = false;
    let done = ask(&mut cpu, &mut hub, Cmd::CompleteOverride(none), 0).unwrap();
    assert_eq!(done["returned_to"], format!("{cs}:0109"));
    assert_eq!(cpu.sp(), sp);
}

#[test]
fn a_call_that_its_pushes_cant_hold_changes_nothing() {
    let (mut cpu, mut hub, cs) = lift("call-refused");
    let (sp, ip) = (cpu.sp(), cpu.ip());
    let wide = call(format!("{cs}:0120"), vec![0x1_0000], json!({}));
    let refused = reply(&mut cpu, &mut hub, wide).unwrap_err();
    assert_eq!(refused.0, 400);
    assert!(refused.1.contains("wider than 16 bits"), "{}", refused.1);
    // Below the code segment's base: an offset past its limit.
    let below = call("lin:00000010".into(), Vec::new(), json!({}));
    let refused = reply(&mut cpu, &mut hub, below).unwrap_err();
    assert_eq!(refused.0, 400);
    assert!(refused.1.contains("limit"), "{}", refused.1);
    assert_eq!((cpu.sp(), cpu.ip()), (sp, ip));
    assert!(hub.paused);
}

/// LIFT.COM stopped at F's override with a breakpoint at 010Ch, answered
/// with F's effect or by running the original.
fn answer_f(cpu: &mut Cpu, hub: &mut DebugHub, cs: &str, original: bool) {
    let answer = if original {
        Complete {
            original: true,
            ..effect(Vec::new(), json!({}))
        }
    } else {
        effect(
            vec![(format!("{cs}:0202"), vec![0x24, 0x00])],
            json!({"ax": "0024", "dx": 0}),
        )
    };
    ask(cpu, hub, Cmd::CompleteOverride(answer), 0).unwrap();
    assert_eq!(go_on(cpu, hub)["reason"], "breakpoint");
}

fn break_at_exit(cpu: &mut Cpu, hub: &mut DebugHub, cs: &str) {
    let cmd = Cmd::AddBreakpoint {
        addr: format!("{cs}:010C"),
        once: false,
    };
    ask(cpu, hub, cmd, 0).unwrap();
}

/// An input script's `wait_address` at an override's entry is met as the
/// machine gets there, before the override stops it, and only then: the
/// original's run from the stop doesn't meet it again.
#[test]
fn a_wait_for_an_override_s_entry_is_met_at_its_stop() {
    for original in [false, true] {
        let name = if original { "wait-original" } else { "wait-answer" };
        let (mut cpu, mut hub, cs) = lift(name);
        arm(&mut cpu, &mut hub, format!("{cs}:0116"));
        break_at_exit(&mut cpu, &mut hub, &cs);
        let entry = u32::from_str_radix(&cs, 16).unwrap() * 16 + 0x116;
        let script = json!([{"type": "wait_address", "lin": format!("{entry:X}"), "code": "F7 E3"}]);
        let events: Vec<InputEvent> = serde_json::from_value(script).unwrap();
        ask(&mut cpu, &mut hub, Cmd::Input { events, wait: false }, 0).unwrap();
        // The next frame's input starts the wait.
        hub.poll(&mut cpu);
        assert!(hub.wants_address(), "the script waits");
        assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
        let at = cpu.executed;
        assert!(!hub.wants_address(), "met before the override's stop");
        answer_f(&mut cpu, &mut hub, &cs, original);
        let met = entries_of(&hub, "wait_met");
        assert_eq!(met.len(), 1, "{met:?}");
        assert_eq!(met[0]["icount"], at, "at the stop");
        assert!(entries_of(&hub, "op_failed").is_empty());
    }
}

/// An entry capture at an override's entry records the calls that run
/// the guest's code there: one the client answers runs none of it and
/// isn't recorded, one that runs the original is, as the machine goes on
/// from the override's stop.
#[test]
fn a_capture_records_an_override_s_entry_only_when_the_original_runs() {
    for original in [false, true] {
        let name = if original { "capture-original" } else { "capture-answer" };
        let (mut cpu, mut hub, cs) = lift(name);
        arm(&mut cpu, &mut hub, format!("{cs}:0116"));
        break_at_exit(&mut cpu, &mut hub, &cs);
        let dir = crate::test_dir::path(&format!("override-{name}-files"));
        let _ = std::fs::remove_dir_all(&dir);
        let plan = Cmd::CaptureArm(crate::debug::CapturePlan {
            dir: dir.display().to_string(),
            entries: vec![(format!("{cs}:0116"), None)],
            cr3: None,
            max_per_entry: 5,
            max_total: 5,
            stack_bytes: 16,
            ranges: vec!["0-FFFFF".into()],
        });
        ask(&mut cpu, &mut hub, plan, 0).unwrap();
        assert_eq!(go(&mut cpu, &mut hub)["reason"], "override");
        answer_f(&mut cpu, &mut hub, &cs, original);
        let status = reply(&mut cpu, &mut hub, Cmd::CaptureStatus).unwrap();
        assert_eq!(status["captures"], u64::from(original), "{status}");
    }
}
