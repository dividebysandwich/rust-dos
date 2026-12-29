//! Interrupts during a DOS call made with interrupts off: MS-DOS turns
//! them on while it works, and gives the caller its flags back
//! (fixtures/probe-dos-int21-interrupts).

use rust_dos::cpu::{Cpu, CpuFlags, CpuState};
use rust_dos::exec::{self, NoHook};
use std::fs;
use std::path::PathBuf;

/// Where the program leaves its flags, and how often it called.
const FLAGS: u16 = 0x0110;
const CALLS: u16 = 0x0112;

/// Run a program that calls INT 21h function `ah` in a loop with
/// interrupts off, for up to half a second or until the timer's interrupt
/// came twice. Returns how often it came, and the program's flags.
fn run(name: &str, ah: u8, ems: bool) -> (u32, CpuFlags) {
    let base = PathBuf::from("target/test_int21_interrupts").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    #[rustfmt::skip]
    let code = [
        0xFA, // CLI
        0xB4, ah, // loop: MOV AH, ah
        0xCD, 0x21, // INT 21h
        0x9C, // PUSHF
        0x8F, 0x06, 0x10, 0x01, // POP [FLAGS]
        0xFF, 0x06, 0x12, 0x01, // INC WORD [CALLS]
        0xEB, 0xF1, // JMP loop
        0x00, 0x00, 0x00, 0x00, // FLAGS, CALLS
    ];
    fs::write(base.join("WAIT.COM"), code).unwrap();
    let mut cpu = Cpu::new(base);
    rust_dos::ems::set_enabled(&mut cpu.bus, ems);
    cpu.load_shell();
    assert!(cpu.load_executable("WAIT.COM", None));
    let word = |cpu: &Cpu, at| cpu.bus.read_16(cpu.get_physical_addr(cpu.current_psp, at));
    while word(&cpu, CALLS) == 0 {
        cpu.step();
    }
    let first = cpu.bus.read_32(0x46C);
    let end = cpu.bus.clock.now_micros() + 500_000;
    while cpu.bus.clock.now_micros() < end && cpu.bus.read_32(0x46C) < first + 2 {
        let batch = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(batch);
        exec::run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(cpu.state == CpuState::Running, "the program still waits");
    let flags = CpuFlags::from_bits_truncate(word(&cpu, FLAGS) as u32);
    (cpu.bus.read_32(0x46C) - first, flags)
}

/// Crime Patrol's menu waits for the mouse in such a loop, and hung.
#[test]
fn a_waiting_interrupt_comes_during_a_call_made_with_interrupts_off() {
    for ems in [false, true] {
        let (ticks, flags) = run(&format!("status{ems}"), 0x0B, ems);
        assert_eq!(ticks, 2, "the timer runs, with expanded memory {ems}");
        assert!(
            !flags.contains(CpuFlags::IF),
            "interrupts are off again after the call"
        );
    }
}

/// DOS answers AH=51h before it turns interrupts on.
#[test]
fn a_call_that_dos_answers_with_interrupts_off_lets_none_through() {
    let (ticks, flags) = run("psp", 0x51, false);
    assert_eq!(ticks, 0);
    assert!(!flags.contains(CpuFlags::IF));
}
