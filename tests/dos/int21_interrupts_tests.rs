//! Interrupts during a DOS call made with interrupts off: MS-DOS turns
//! them on while it works, and gives the caller its flags back
//! (fixtures/probe-dos-int21-interrupts).

use rust_dos::cpu::{Cpu, CpuFlags, CpuState};
use rust_dos::dos_data;
use rust_dos::exec::{self, NoHook, StopReason};
use std::fs;
use std::path::PathBuf;

/// Where the program leaves its flags after a call, how often it called,
/// the InDOS flag its INT 1Ch handler found, and the InDOS flags it found
/// itself after its calls, ORed.
const FLAGS: u16 = 0x0142;
const CALLS: u16 = 0x0144;
const IN_DOS: u16 = 0x0146;
const AFTER: u16 = 0x0147;

/// What the program saw.
struct Seen {
    /// How often the timer's interrupt came.
    ticks: u32,
    /// The program's flags after a call.
    flags: CpuFlags,
    /// The InDOS flag in the interrupt's handler.
    in_dos: u8,
    /// The InDOS flag after the calls.
    after: u8,
}

/// Run a program that calls INT 21h function `ah` in a loop with
/// interrupts off, for up to half a second or until the timer's interrupt
/// came twice.
fn run(name: &str, ah: u8, ems: bool) -> Seen {
    let base = PathBuf::from("target/test_int21_interrupts").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    #[rustfmt::skip]
    let code = [
        0xB4, 0x34, // MOV AH, 34h
        0xCD, 0x21, // INT 21h: the InDOS flag's address
        0x89, 0x1E, 0x48, 0x01, // MOV [148h], BX
        0x8C, 0x06, 0x4A, 0x01, // MOV [14Ah], ES
        0xB8, 0x1C, 0x25, // MOV AX, 251Ch
        0xBA, 0x2F, 0x01, // MOV DX, handler
        0xCD, 0x21, // INT 21h
        0xC4, 0x1E, 0x48, 0x01, // LES BX, [148h]
        0xFA, // CLI
        0xB4, ah, // loop: MOV AH, ah
        0xCD, 0x21, // INT 21h
        0x9C, // PUSHF
        0x8F, 0x06, 0x42, 0x01, // POP [FLAGS]
        0x26, 0x8A, 0x07, // MOV AL, ES:[BX]
        0x08, 0x06, 0x47, 0x01, // OR [AFTER], AL
        0xFF, 0x06, 0x44, 0x01, // INC WORD [CALLS]
        0xEB, 0xEA, // JMP loop
        0x50, // handler: PUSH AX
        0x53, // PUSH BX
        0x06, // PUSH ES
        0x2E, 0xC4, 0x1E, 0x48, 0x01, // LES BX, CS:[148h]
        0x26, 0x8A, 0x07, // MOV AL, ES:[BX]
        0x2E, 0xA2, 0x46, 0x01, // MOV CS:[IN_DOS], AL
        0x07, // POP ES
        0x5B, // POP BX
        0x58, // POP AX
        0xCF, // IRET
        0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, // FLAGS, CALLS, IN_DOS, AFTER
        0x00, 0x00, 0x00, 0x00, // 148h: the InDOS flag's address
    ];
    fs::write(base.join("WAIT.COM"), code).unwrap();
    let mut cpu = Cpu::new(base);
    rust_dos::ems::set_enabled(&mut cpu.bus, ems);
    cpu.load_shell();
    assert!(cpu.load_executable("WAIT.COM", None));
    let psp = cpu.current_psp;
    let byte = |cpu: &Cpu, at| cpu.bus.read_8(cpu.get_physical_addr(psp, at));
    let word = |cpu: &Cpu, at| cpu.bus.read_16(cpu.get_physical_addr(psp, at));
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
    // Out of the last interrupt's handler, and around the loop.
    for _ in 0..200 {
        cpu.step();
    }
    assert!(cpu.state == CpuState::Running, "the program still waits");
    Seen {
        ticks: cpu.bus.read_32(0x46C) - first,
        flags: CpuFlags::from_bits_truncate(word(&cpu, FLAGS) as u32),
        in_dos: byte(&cpu, IN_DOS),
        after: byte(&cpu, AFTER),
    }
}

/// Crime Patrol's menu waits for the mouse in such a loop, and hung. The
/// handler finds DOS busy, or a resident program would call it.
#[test]
fn a_waiting_interrupt_comes_during_a_call_made_with_interrupts_off() {
    for ems in [false, true] {
        let seen = run(&format!("status{ems}"), 0x0B, ems);
        assert_eq!(seen.ticks, 2, "with expanded memory {ems}");
        assert!(!seen.flags.contains(CpuFlags::IF), "off again after it");
        assert_eq!(seen.in_dos, 1, "InDOS in the handler");
        assert_eq!(seen.after, 0, "InDOS after the call");
    }
}

/// A program that sets its INT 1Ch handler with interrupts off while the
/// timer's waits gets that interrupt in the handler from before, as DOS
/// turns interrupts on before it runs the function: its own handler would
/// otherwise run before the program is done setting it up.
#[test]
fn a_waiting_interrupt_comes_before_the_function_runs() {
    const DONE: u16 = 0x011F;
    const COUNT: u16 = 0x0120;
    let base = PathBuf::from("target/test_int21_interrupts/vector");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    #[rustfmt::skip]
    let code = [
        0xFA, // CLI
        0xB0, 0x0A, // MOV AL, 0Ah
        0xE6, 0x20, // OUT 20h, AL: read the requests
        0xE4, 0x20, // wait: IN AL, 20h
        0xA8, 0x01, // TEST AL, 1: the timer's
        0x74, 0xFA, // JZ wait
        0xBA, 0x19, 0x01, // MOV DX, handler
        0xB8, 0x1C, 0x25, // MOV AX, 251Ch
        0xCD, 0x21, // INT 21h
        0xFE, 0x06, 0x1F, 0x01, // INC BYTE [DONE]
        0xEB, 0xFE, // JMP $
        0x2E, 0xFE, 0x06, 0x20, 0x01, // handler: INC BYTE CS:[COUNT]
        0xCF, // IRET
        0x00, 0x00, // DONE, COUNT
    ];
    fs::write(base.join("VECTOR.COM"), code).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("VECTOR.COM", None));
    let psp = cpu.current_psp;
    let byte = |cpu: &Cpu, at| cpu.bus.read_8(cpu.get_physical_addr(psp, at));
    let first = cpu.bus.read_32(0x46C);
    let end = cpu.bus.clock.now_micros() + 500_000;
    while byte(&cpu, DONE) == 0 && cpu.bus.clock.now_micros() < end {
        let batch = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(batch);
        exec::run_batch(&mut cpu, &mut NoHook, false);
    }
    assert_eq!(byte(&cpu, DONE), 1, "the call returned");
    assert!(cpu.bus.read_32(0x46C) > first, "the interrupt came");
    assert_eq!(byte(&cpu, COUNT), 0, "not in the new handler");
}

/// A program that ends with interrupts off while the timer's waits leaves
/// DOS: the next program would otherwise find InDOS at 1 for as long as it
/// runs, and one that calls DOS from an interrupt's handler never would.
#[test]
fn a_program_that_ends_with_an_interrupt_waiting_leaves_dos() {
    let base = PathBuf::from("target/test_int21_interrupts/ends");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    #[rustfmt::skip]
    let code = [
        0xFA, // CLI
        0xB0, 0x0A, // MOV AL, 0Ah
        0xE6, 0x20, // OUT 20h, AL: read the requests
        0xE4, 0x20, // wait: IN AL, 20h
        0xA8, 0x01, // TEST AL, 1: the timer's
        0x74, 0xFA, // JZ wait
        0xB8, 0x00, 0x4C, // MOV AX, 4C00h
        0xCD, 0x21, // INT 21h
    ];
    fs::write(base.join("ENDS.COM"), code).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("ENDS.COM", None));
    let end = cpu.bus.clock.now_micros() + 500_000;
    let mut stop = StopReason::BatchEnd;
    while stop != StopReason::ShellReloaded && cpu.bus.clock.now_micros() < end {
        let batch = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(batch);
        stop = exec::run_batch(&mut cpu, &mut NoHook, false);
    }
    assert_eq!(stop, StopReason::ShellReloaded, "the program ended");
    assert_eq!(cpu.bus.read_8(dos_data::address(dos_data::INDOS)), 0);
}

/// DOS answers AH=51h before it turns interrupts on.
#[test]
fn a_call_that_dos_answers_with_interrupts_off_lets_none_through() {
    let seen = run("psp", 0x51, false);
    assert_eq!(seen.ticks, 0);
    assert!(!seen.flags.contains(CpuFlags::IF));
}

/// A timer's handler that calls DOS before it acknowledges its interrupt
/// isn't interrupted by the mouse's event handler: the PICs hold IRQ 12
/// back until then. Nor is a keyboard's, where the timer's interrupt comes
/// through.
#[test]
fn a_mouse_event_waits_for_the_timers_handler() {
    let base = PathBuf::from("target/test_int21_interrupts/mouse");
    fs::create_dir_all(&base).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    cpu.bus.mouse.callback_mask = 1;
    cpu.bus.mouse.pending_callback_events = 1;
    let mut lets_in = |in_service: u8| {
        cpu.bus.pic.master.isr = in_service;
        cpu.set_reg8(iced_x86::Register::AH, 0x0B);
        cpu.set_cs(0xF000);
        cpu.set_ip(rust_dos::bios::hle_trap(0x21));
        rust_dos::interrupts::let_interrupts_in(&mut cpu)
    };
    assert!(!lets_in(1 << 0), "in the timer's handler");
    assert!(lets_in(1 << 7), "in a handler that IRQ 12 outranks");
    assert!(lets_in(0));

    // The event's handler, which would run from the stub.
    cpu.bus.mouse.callback_cs = cpu.current_psp;
    cpu.bus.mouse.callback_ip = 0x100;
    cpu.bus.mouse.pending_callback_events = 1;
    cpu.bus.pic.master.isr = 1 << 1;
    cpu.bus.pic.raise(0);
    cpu.set_reg8(iced_x86::Register::AH, 0x0B);
    cpu.set_cs(0xF000);
    cpu.set_ip(rust_dos::bios::hle_trap(0x21));
    assert!(rust_dos::interrupts::let_interrupts_in(&mut cpu));
    cpu.bus.refresh_irq();
    cpu.bus.pic_drop(0);
    let batch = cpu.bus.clock.icount + 1;
    cpu.bus.start_batch(batch);
    exec::run_batch(&mut cpu, &mut NoHook, false);
    assert_eq!(cpu.bus.mouse.pending_callback_events, 1, "it still waits");
}
