//! What stops cost the interpreter, and that it passes only what isn't one.

use super::super::{Cmd, DebugHub};
use super::{ask, at_probe_entry, entries_of, machine, run};
use crate::cpu::fault::ExceptionRecord;
use crate::cpu::{CoreMode, Cpu};
use crate::exec::{self, StopReason};

/// PROBE.COM here, forever: scramble the 256 words at 1000h through a near
/// call. 010Bh runs once in nine instructions, 0110h once in each pass of
/// 2307, and 0140h never.
const LOOP: [u8; 31] = [
    0x31, 0xD2, // 0100 XOR DX,DX
    0xBE, 0x00, 0x10, // 0102 MOV SI,1000h
    0xB9, 0x00, 0x01, // 0105 MOV CX,256
    0xE8, 0x08, 0x00, // 0108 CALL 0113h
    0x83, 0xC6, 0x02, // 010B ADD SI,2
    0xE2, 0xF8, // 010E LOOP 0108h
    0xEB, 0xF0, // 0110 JMP 0102h
    0x90, // 0112 NOP
    0x8B, 0x04, // 0113 MOV AX,[SI]
    0x01, 0xC2, // 0115 ADD DX,AX
    0xC1, 0xC0, 0x03, // 0117 ROL AX,3
    0x31, 0xD0, // 011A XOR AX,DX
    0x89, 0x04, // 011C MOV [SI],AX
    0xC3, // 011E RET
];

/// The machine stopped at the first instruction of `LOOP`, on the
/// interpreter, and the program's segment.
fn looping(name: &str) -> (Box<Cpu>, DebugHub, u16) {
    let (mut cpu, mut hub) = machine(name);
    cpu.core = CoreMode::Normal;
    let dir = crate::test_dir::path(&format!("debug-{name}"));
    std::fs::write(dir.join("PROBE.COM"), LOOP).unwrap();
    let cs = at_probe_entry(&mut cpu, &mut hub);
    (cpu, hub, u16::from_str_radix(&cs, 16).unwrap())
}

fn add(cpu: &mut Cpu, hub: &mut DebugHub, segment: u16, offset: u16) {
    let addr = format!("{segment:04X}:{offset:04X}");
    ask(cpu, hub, Cmd::AddBreakpoint { addr, once: false }, 0).unwrap();
}

fn resume(cpu: &mut Cpu, hub: &mut DebugHub) {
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
}

/// Resume, and say where the machine stopped and after how many
/// instructions.
fn next_stop(cpu: &mut Cpu, hub: &mut DebugHub) -> (u16, u64) {
    let from = cpu.executed;
    resume(cpu, hub);
    run(cpu, hub, 5);
    assert!(hub.paused, "a stop");
    (cpu.ip(), cpu.executed - from)
}

#[test]
fn the_interpreter_stops_at_each_breakpoint_and_nowhere_else() {
    let (mut cpu, mut hub, cs) = looping("stop-cost-exact");
    // The same offset in another page, which stops nothing.
    add(&mut cpu, &mut hub, cs + 0x100, 0x0113);
    add(&mut cpu, &mut hub, cs, 0x0110);
    assert_eq!(next_stop(&mut cpu, &mut hub), (0x0110, 2307));
    assert_eq!(next_stop(&mut cpu, &mut hub), (0x0110, 2307));
    // Right after the instruction the machine goes on from.
    add(&mut cpu, &mut hub, cs, 0x0102);
    assert_eq!(next_stop(&mut cpu, &mut hub), (0x0102, 1));
    assert_eq!(next_stop(&mut cpu, &mut hub), (0x0110, 2306));
}

#[test]
fn an_instruction_without_a_stop_ends_the_skip_of_the_resume() {
    let (mut cpu, mut hub, cs) = looping("stop-cost-skip");
    // The machine goes on from 0100h, which has no breakpoint.
    add(&mut cpu, &mut hub, cs, 0x0102);
    assert_eq!(next_stop(&mut cpu, &mut hub), (0x0102, 1));
}

#[test]
fn what_starts_after_a_breakpoint_was_passed_by_sees_only_its_own() {
    let (mut cpu, mut hub, cs) = looping("stop-cost-stale");
    add(&mut cpu, &mut hub, cs, 0x0140);
    resume(&mut cpu, &mut hub);
    run(&mut cpu, &mut hub, 2);
    // An exception, a switch of modes, and a program's start and its end,
    // where nothing watches for them. The program's entry is in the loop,
    // where a start taken for a new one would stop.
    cpu.exceptions += 1;
    cpu.exception_log.push_back(ExceptionRecord {
        vector: 6,
        error: None,
        cs,
        eip: 0x0113,
        cr2: 0,
        protected: false,
        icount: cpu.executed,
    });
    cpu.mode_switches += 1;
    cpu.programs.started += 1;
    cpu.programs.ended += 1;
    cpu.programs.entry = ((cs as usize) << 4) + 0x0102;
    run(&mut cpu, &mut hub, 2);
    let seen = (hub.seen_exceptions, hub.seen_ends);
    assert_eq!(
        seen,
        (cpu.exceptions - 1, cpu.programs.ended - 1),
        "the hook passed every instruction by"
    );
    let on = |program_start, program_exit| Cmd::BreakOn {
        exceptions: Some(!0),
        clear_exceptions: None,
        mode_switch: Some(true),
        program_start,
        program_exit,
    };
    ask(&mut cpu, &mut hub, on(Some(true), Some(true)), 0).unwrap();
    run(&mut cpu, &mut hub, 2);
    assert!(!hub.paused, "{:?}", entries_of(&hub, "paused").pop());
}

/// The time an instruction takes on the interpreter with stops set. In a
/// release build, on a quiet machine:
/// `cargo test --release --bin rust-dos stop_cost -- --ignored --nocapture`
/// `STOP_COST_CASE` runs one case, for a count of the host's instructions:
/// the difference between two runs under Callgrind with other
/// `STOP_COST_SLICES` leaves out the start.
#[test]
#[ignore = "a tool: times the interpreter with breakpoints set"]
fn time_breakpoints_on_the_interpreter() {
    /// Guest instructions in a slice.
    const SLICE: u64 = 200_000;
    let only = std::env::var("STOP_COST_CASE").ok();
    let slices: u32 = std::env::var("STOP_COST_SLICES").map_or(100, |n| n.parse().unwrap());
    let far = |i: u16| (0x100 * i, 0x140 + 0x21 * i);
    let cases: [(&str, Vec<(u16, u16)>); 5] = [
        ("none", vec![]),
        ("one-never-reached", vec![far(0)]),
        ("one-same-offset-in-another-page", vec![(0x100, 0x010B)]),
        ("eight-never-reached", (0..8).map(far).collect()),
        (
            "eight-one-of-them-same-offset",
            (1..8).map(far).chain([(0x100, 0x010B)]).collect(),
        ),
    ];
    for (name, spots) in cases {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let (mut cpu, mut hub, cs) = looping("stop-cost-time");
        for (segment, offset) in &spots {
            add(&mut cpu, &mut hub, cs + segment, *offset);
        }
        resume(&mut cpu, &mut hub);
        let from = cpu.executed;
        let start = std::time::Instant::now();
        for _ in 0..slices {
            let hot = hub.begin_batch(&cpu);
            assert_eq!(hot, !spots.is_empty());
            let end = cpu.bus.clock.icount + SLICE;
            cpu.bus.start_batch(end);
            assert!(matches!(
                exec::run_batch(&mut cpu, &mut hub, hot),
                StopReason::BatchEnd
            ));
            hub.end_batch(&mut cpu);
        }
        let ns = start.elapsed().as_nanos() as f64;
        let ran = cpu.executed - from;
        println!("{name}: {ran} instructions, {:.2} ns each", ns / ran as f64);
    }
}
