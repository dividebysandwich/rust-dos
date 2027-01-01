//! A DOS program's loop of arithmetic, memory accesses, calls and a port
//! write now and then, run a slice of emulated time at a time: what
//! `benches/cpu.rs` times and `benches/icount.rs` counts.

use super::{machine, scratch};
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu};
use rust_dos::exec::{self, NoHook, StopReason};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::voodoo::Board;
use std::hint::black_box;

/// Instructions a slice runs: a millisecond at this speed.
pub const SLICE: u64 = 200_000;

/// A machine running the loop on `core`, past its start-up.
pub fn running(name: &str, core: CoreMode) -> Box<Cpu> {
    running_on(name, core, None)
}

/// `running` on the recompiler, with a Voodoo3 in the machine: each time
/// the recompiler enters translated code, it asks whether the code may
/// reach the card's memory by itself (`dynrec`'s `card_state`).
pub fn running_voodoo3(name: &str) -> Box<Cpu> {
    running_on(name, CoreMode::Dynamic, Some(Board::Voodoo3))
}

/// A machine running `x87_program` under FPU control word `control` on
/// the recompiler, past its start-up.
pub fn running_x87(name: &str, control: u16) -> Box<Cpu> {
    running_program(name, CoreMode::Dynamic, None, x87_program(control))
}

/// A machine running `log_program` on the recompiler, past its start-up.
pub fn running_log(name: &str) -> Box<Cpu> {
    running_program(name, CoreMode::Dynamic, None, log_program())
}

fn running_on(name: &str, core: CoreMode, board: Option<Board>) -> Box<Cpu> {
    running_program(name, core, board, loop_program())
}

fn running_program(name: &str, core: CoreMode, board: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let dir = scratch(name);
    std::fs::write(dir.join("T.COM"), program).unwrap();
    let mut cpu = machine(&dir);
    if let Some(board) = board {
        let adapter = Adapter::Voodoo3;
        bios::install(&mut cpu.bus, VideoSetup { adapter, ..Default::default() });
        cpu.bus.configure_voodoo(Some(board));
    }
    cpu.core = core;
    cpu.bus.set_cycles_per_ms(SLICE as u32);
    cpu.load_shell();
    cpu.pending_command = Some("T".to_string());
    for _ in 0..50 {
        slice(&mut cpu);
    }
    assert_eq!(cpu.dynamic_active(), core == CoreMode::Dynamic, "the core");
    cpu
}

/// One slice of the program.
pub fn slice(cpu: &mut Cpu) {
    let end = cpu.bus.clock.icount + SLICE;
    cpu.bus.start_batch(end);
    while cpu.bus.clock.icount < end {
        match exec::run_batch(cpu, &mut NoHook, false) {
            StopReason::BatchEnd => break,
            StopReason::Exit => panic!("the program ended"),
            _ => cpu.bus.start_batch(end),
        }
    }
    black_box(cpu.ax());
}

/// The program, as a .COM file: forever, sum and scramble a 256-word
/// table through a near call, writing port 80h after each pass.
fn loop_program() -> Vec<u8> {
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(16)?;
        let mut pass = a.create_label();
        let mut word = a.create_label();
        let mut step = a.create_label();
        a.xor(dx, dx)?;
        a.set_label(&mut pass)?;
        a.mov(si, 0x1000)?;
        a.mov(cx, 256)?;
        a.set_label(&mut word)?;
        a.call(step)?;
        a.add(si, 2)?;
        a.loop_(word)?;
        a.mov(al, dl)?;
        a.out(0x80, al)?;
        a.jmp(pass)?;
        // One word: add it in, then scramble it.
        a.set_label(&mut step)?;
        a.mov(ax, word_ptr(si))?;
        a.add(dx, ax)?;
        a.rol(ax, 3)?;
        a.xor(ax, dx)?;
        a.mov(word_ptr(si), ax)?;
        a.ret()?;
        a.assemble(0x100)
    };
    assemble().unwrap()
}

/// Logarithms and powers, as a .COM file: forever, FYL2X of 128 doubles
/// as a C library's `log` has it, and F2XM1 of a part of each result.
fn log_program() -> Vec<u8> {
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(16)?;
        let mut fill = a.create_label();
        let mut pass = a.create_label();
        let mut value = a.create_label();
        a.fninit()?;
        // The doubles are 1.37 and its powers, up to 3 * 10^17.
        a.mov(word_ptr(0x0F00), 137)?;
        a.mov(word_ptr(0x0F02), 100)?;
        a.mov(word_ptr(0x0F04), 64)?;
        a.fild(word_ptr(0x0F00))?;
        a.fidiv(word_ptr(0x0F02))?;
        a.fld1()?;
        a.mov(si, 0x1000)?;
        a.mov(cx, 128)?;
        a.set_label(&mut fill)?;
        a.fmul_2(st0, st1)?;
        a.fst(qword_ptr(si))?;
        a.add(si, 8)?;
        a.loop_(fill)?;
        a.set_label(&mut pass)?;
        a.mov(si, 0x1000)?;
        a.mov(cx, 128)?;
        a.set_label(&mut value)?;
        a.fldln2()?;
        a.fld(qword_ptr(si))?;
        a.fyl2x()?;
        a.fidiv(word_ptr(0x0F04))?;
        a.f2xm1()?;
        a.fstp(dword_ptr(0x0F08))?;
        a.add(si, 8)?;
        a.loop_(value)?;
        a.mov(al, 1)?;
        a.out(0x80, al)?;
        a.jmp(pass)?;
        a.assemble(0x100)
    };
    assemble().unwrap()
}

/// The x87 program, as a .COM file: under control word `control`, fill a
/// table of 64 vectors of three singles, then forever transform each
/// vector by a row of four singles (three products and a constant, summed
/// with FADDP, FSUBP and FADD of a single from memory) and store the
/// result as a single, as a 3D program's transform does.
fn x87_program(control: u16) -> Vec<u8> {
    const TABLE: u32 = 0x1000;
    const OUT: u32 = 0x2000;
    const CW: u32 = 0x0F00;
    const ROW: u32 = 0x0F10;
    const STEP: u32 = 0x0F20;
    const N: u32 = 0x0F24;
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(16)?;
        let mut fill = a.create_label();
        let mut pass = a.create_label();
        let mut vector = a.create_label();
        a.mov(word_ptr(CW), control as u32)?;
        // 0.5, 1.25, -0.75 and 3.0; table entries 0.37 apart.
        for (k, v) in [0.5f32, 1.25, -0.75, 3.0].into_iter().enumerate() {
            a.mov(dword_ptr(ROW + 4 * k as u32), v.to_bits())?;
        }
        a.mov(dword_ptr(STEP), 0.37f32.to_bits())?;
        a.mov(word_ptr(N), 1u32)?;
        a.fninit()?;
        a.fldcw(word_ptr(CW))?;
        a.mov(si, TABLE)?;
        a.mov(cx, 3 * 64)?;
        a.set_label(&mut fill)?;
        a.fild(word_ptr(N))?;
        a.fmul(dword_ptr(STEP))?;
        a.fstp(dword_ptr(si))?;
        a.inc(word_ptr(N))?;
        a.add(si, 4)?;
        a.loop_(fill)?;
        a.set_label(&mut pass)?;
        a.mov(si, TABLE)?;
        a.mov(di, OUT)?;
        a.mov(cx, 64)?;
        a.set_label(&mut vector)?;
        a.fld(dword_ptr(si))?;
        a.fmul(dword_ptr(ROW))?;
        a.fld(dword_ptr(si + 4))?;
        a.fmul(dword_ptr(ROW + 4))?;
        a.faddp(st1, st0)?;
        a.fld(dword_ptr(si + 8))?;
        a.fmul(dword_ptr(ROW + 8))?;
        a.fsubp(st1, st0)?;
        a.fadd(dword_ptr(ROW + 12))?;
        a.fstp(dword_ptr(di))?;
        a.add(si, 12)?;
        a.add(di, 4)?;
        a.loop_(vector)?;
        a.jmp(pass)?;
        a.assemble(0x100)
    };
    assemble().unwrap()
}
