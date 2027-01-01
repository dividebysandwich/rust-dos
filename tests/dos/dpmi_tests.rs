//! The DPMI host (dpmi.rs): programs that find it with INT 2Fh AX=1687h,
//! become its clients and use its services, as DOS extenders do. The test
//! programs are COM files assembled here; they keep what they find in
//! their own segment, which outlives them, and end with an exit code.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, CpuState};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use std::fs;
use std::path::PathBuf;

/// Where the test programs keep things, in their segment.
const ENTRY: u16 = 0x2000;
const OLD8: u16 = 0x2004;
const DSSEL: u16 = 0x2010;
const CSSEL: u16 = 0x2012;
const SSSEL: u16 = 0x2014;
const RMSEG: u16 = 0x2016;
const RM2PM: u16 = 0x2018;
const PM2RM: u16 = 0x201C;
const TICKS: u16 = 0x2020;
const CBCOUNT: u16 = 0x2022;
const EXCCOUNT: u16 = 0x2024;
const EXCERR: u16 = 0x2026;
const STEP: u16 = 0x2028;
const OLDEXC: u16 = 0x202C;
const CBADDR: u16 = 0x2030;
const OLDRM: u16 = 0x2038;
const STRUCT: u16 = 0x2040;
const CBSTRUCT: u16 = 0x2080;
/// Results, a word each.
const R: u16 = 0x2100;
const MAGIC: u16 = 0x2300;
const NAME: u16 = 0x2400;
const PARAMS: u16 = 0x2420;
const TAIL: u16 = 0x2440;
const FCB: u16 = 0x2450;
const END: u16 = 0x2500;

/// Code placed at fixed offsets: handlers and the parts of the raw switch.
const EXC_HANDLER: u16 = 0x0C00;
const TICK_HANDLER: u16 = 0x0D00;
const CB_PROC: u16 = 0x0E00;
const RM_PART: u16 = 0x0F00;
const PM_BACK: u16 = 0x1000;
const RM_TICK: u16 = 0x1100;

const MAGIC_VALUE: u16 = 0x4D47;

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_dpmi").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

fn asm16(origin: u16, f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    f(&mut a).unwrap();
    a.assemble(origin as u64).unwrap()
}

/// A COM file with `parts` at their offsets in the segment, and the magic
/// word at `MAGIC`.
fn com(parts: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut image = vec![0u8; (END - 0x100) as usize];
    for (at, code) in parts {
        let at = (*at - 0x100) as usize;
        image[at..at + code.len()].copy_from_slice(code);
    }
    let magic = (MAGIC - 0x100) as usize;
    image[magic..magic + 2].copy_from_slice(&MAGIC_VALUE.to_le_bytes());
    image
}

/// Note the stage the program reached, for a failure.
fn step(a: &mut CodeAssembler, n: u16) -> Result<(), IcedError> {
    a.mov(word_ptr(STEP), n as u32)
}

/// Real mode: give DOS back all but 64 KB, find the host, give it its
/// private data and enter protected mode as a 32-bit (`bits32`) or 16-bit
/// client, keeping the selectors and the real-mode segment.
fn enter(a: &mut CodeAssembler, bits32: bool, fail: CodeLabel) -> Result<(), IcedError> {
    a.mov(word_ptr(RMSEG), cs)?;
    // AH=4Ah resizes the block at ES, the PSP.
    a.push(cs)?;
    a.pop(es)?;
    a.mov(bx, 0x1000)?;
    a.mov(ah, 0x4A)?;
    a.int(0x21)?;
    step(a, 1)?;
    a.mov(ax, 0x1687)?;
    a.int(0x2F)?;
    a.test(ax, ax)?;
    a.jnz(fail)?;
    a.mov(word_ptr(ENTRY), di)?;
    a.mov(word_ptr(ENTRY + 2), es)?;
    step(a, 2)?;
    a.mov(bx, si)?;
    a.mov(ah, 0x48)?;
    a.int(0x21)?;
    a.jc(fail)?;
    a.mov(es, ax)?;
    a.mov(ax, bits32 as u32)?;
    // CALL FAR [ENTRY]
    a.db(&[0xFF, 0x1E])?;
    a.dw(&[ENTRY])?;
    step(a, 3)?;
    a.jc(fail)?;
    a.mov(word_ptr(DSSEL), ds)?;
    a.mov(word_ptr(CSSEL), cs)?;
    a.mov(word_ptr(SSSEL), ss)
}

/// End the program with exit code `code`.
fn exit(a: &mut CodeAssembler, code: u8) -> Result<(), IcedError> {
    a.mov(ax, 0x4C00 | code as u32)?;
    a.int(0x21)
}

/// Zero the call structure at `at` (DS = ES = the data).
fn clear_struct(a: &mut CodeAssembler, at: u16) -> Result<(), IcedError> {
    a.push(ds)?;
    a.pop(es)?;
    a.mov(di, at as u32)?;
    a.mov(cx, 0x19)?;
    a.xor(ax, ax)?;
    a.cld()?;
    a.rep().stosw()
}

/// Protected mode: keep the timer's handler at `OLD8` and set
/// `pm_tick_handler` in its place.
fn set_pm_tick_handler(a: &mut CodeAssembler, fail: CodeLabel) -> Result<(), IcedError> {
    a.mov(ax, 0x0204)?;
    a.mov(bl, 8)?;
    a.int(0x31)?;
    a.mov(word_ptr(OLD8), dx)?;
    a.mov(word_ptr(OLD8 + 2), cx)?;
    a.mov(ax, 0x0205)?;
    a.mov(bl, 8)?;
    a.mov(cx, cs)?;
    a.xor(edx, edx)?;
    a.mov(dx, TICK_HANDLER as u32)?;
    a.int(0x31)?;
    a.jc(fail)
}

/// The protected-mode timer handler: count, then JMP FAR to the default
/// handler.
fn pm_tick_handler() -> Vec<u8> {
    asm16(TICK_HANDLER, |a| {
        a.push(ds)?;
        a.push(ax)?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.inc(word_ptr(TICKS))?;
        a.pop(ax)?;
        a.pop(ds)?;
        a.db(&[0x2E, 0xFF, 0x2E])?;
        a.dw(&[OLD8])
    })
}

/// The program exercising the host's services, for a 16-bit or 32-bit
/// client. It ends with code 2Ah after the raw switches.
fn services_program(bits32: bool) -> Vec<u8> {
    let size: u16 = if bits32 { 4 } else { 2 };
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        a.mov(word_ptr(R), 1)?;
        a.mov(word_ptr(R + 2), cs)?;
        a.mov(word_ptr(R + 4), ds)?;
        a.mov(word_ptr(R + 6), ss)?;
        a.mov(word_ptr(R + 8), es)?;
        // The PSP through ES, and its environment's selector.
        a.mov(ax, word_ptr(0).es())?;
        a.mov(word_ptr(R + 10), ax)?;
        a.mov(ax, word_ptr(0x2C).es())?;
        a.mov(word_ptr(R + 12), ax)?;
        // The version.
        step(a, 10)?;
        a.mov(ax, 0x0400)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 14), ax)?;
        a.mov(word_ptr(R + 16), bx)?;
        // The coprocessor, as DJGPP's startup asks, and emulation off.
        a.mov(ax, 0x0E00)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 42), ax)?;
        a.mov(ax, 0x0E01)?;
        a.mov(bx, 1)?;
        a.int(0x31)?;
        a.jc(fail)?;
        // A descriptor with DS's base and a 64 KB limit, read through.
        step(a, 11)?;
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 18), ax)?;
        a.mov(ax, 0x0006)?;
        a.mov(bx, ds)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0007)?;
        a.mov(bx, word_ptr(R + 18))?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0008)?;
        a.xor(cx, cx)?;
        a.mov(dx, 0xFFFF)?;
        a.int(0x31)?;
        a.jc(fail)?;
        // Access rights for level 0, as for an extender's own host, which
        // the client gets at its level.
        a.mov(ax, 0x0009)?;
        a.mov(cx, 0x0093)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(es, word_ptr(R + 18))?;
        a.mov(ax, word_ptr(MAGIC as u32).es())?;
        a.mov(word_ptr(R + 20), ax)?;
        // 64 KB of extended memory, written through that descriptor.
        step(a, 12)?;
        a.mov(ax, 0x0501)?;
        a.mov(bx, 1)?;
        a.xor(cx, cx)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 22), cx)?;
        a.mov(word_ptr(R + 24), bx)?;
        a.mov(dx, cx)?;
        a.mov(cx, bx)?;
        a.mov(bx, word_ptr(R + 18))?;
        a.mov(ax, 0x0007)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(es, word_ptr(R + 18))?;
        a.mov(word_ptr(0x10).es(), 0xBEEF)?;
        // Real-mode INT 21h AH=62h through a call structure: the PSP.
        step(a, 13)?;
        clear_struct(a, STRUCT)?;
        a.mov(word_ptr(STRUCT + 0x1C), 0x6200)?;
        a.mov(ax, 0x0300)?;
        a.mov(bx, 0x21)?;
        a.xor(cx, cx)?;
        a.xor(edi, edi)?;
        a.mov(di, STRUCT as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, word_ptr(STRUCT + 0x10))?;
        a.mov(word_ptr(R + 26), ax)?;
        // The BIOS data area at selector 0040h: the equipment word.
        a.mov(ax, 0x40)?;
        a.mov(es, ax)?;
        a.mov(ax, word_ptr(0x10).es())?;
        a.mov(word_ptr(R + 36), ax)?;
        // INT 21h AH=30h reflected: DOS's version in AL.
        step(a, 14)?;
        a.mov(ax, 0x3000)?;
        a.int(0x21)?;
        a.mov(word_ptr(R + 28), ax)?;
        // A #GP (loading a selector that isn't there) to the exception
        // handler, which skips the instruction.
        step(a, 15)?;
        a.mov(ax, 0x0202)?;
        a.mov(bl, 0x0D)?;
        a.int(0x31)?;
        a.mov(dword_ptr(OLDEXC), edx)?;
        a.mov(word_ptr(OLDEXC + 4), cx)?;
        a.mov(ax, 0x0203)?;
        a.mov(bl, 0x0D)?;
        a.mov(cx, cs)?;
        a.xor(edx, edx)?;
        a.mov(dx, EXC_HANDLER as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x1234)?;
        a.mov(es, ax)?;
        a.mov(ax, 0x0203)?;
        a.mov(bl, 0x0D)?;
        a.mov(edx, dword_ptr(OLDEXC))?;
        a.mov(cx, word_ptr(OLDEXC + 4))?;
        a.int(0x31)?;
        a.jc(fail)?;
        // The timer interrupt to a handler that chains to the default
        // one, waited for with HLT, which level 3 may not run.
        step(a, 16)?;
        set_pm_tick_handler(a, fail)?;
        a.sti()?;
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.hlt()?;
        a.cmp(word_ptr(TICKS), 3)?;
        a.jb(wait)?;
        a.mov(ax, 0x0205)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(OLD8 + 2))?;
        a.xor(edx, edx)?;
        a.mov(dx, word_ptr(OLD8))?;
        a.int(0x31)?;
        a.jc(fail)?;
        // A real-mode callback, far-called from real mode.
        step(a, 17)?;
        a.push(ds)?;
        a.pop(es)?;
        a.xor(edi, edi)?;
        a.mov(di, CBSTRUCT as u32)?;
        a.push(cs)?;
        a.pop(ds)?;
        a.xor(esi, esi)?;
        a.mov(si, CB_PROC as u32)?;
        a.mov(ax, 0x0303)?;
        a.int(0x31)?;
        a.push(es)?;
        a.pop(ds)?;
        a.jc(fail)?;
        a.mov(word_ptr(CBADDR), dx)?;
        a.mov(word_ptr(CBADDR + 2), cx)?;
        clear_struct(a, STRUCT)?;
        a.mov(ax, word_ptr(CBADDR))?;
        a.mov(word_ptr(STRUCT + 0x2A), ax)?;
        a.mov(ax, word_ptr(CBADDR + 2))?;
        a.mov(word_ptr(STRUCT + 0x2C), ax)?;
        a.mov(ax, 0x0301)?;
        a.xor(bx, bx)?;
        a.xor(cx, cx)?;
        a.mov(di, STRUCT as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0304)?;
        a.mov(cx, word_ptr(CBADDR + 2))?;
        a.mov(dx, word_ptr(CBADDR))?;
        a.int(0x31)?;
        a.jc(fail)?;
        // Raw switches to real mode and back (which ends the program), FS and
        // GS kept.
        step(a, 18)?;
        a.mov(ax, word_ptr(R + 18))?;
        a.mov(fs, ax)?;
        a.mov(gs, ax)?;
        a.mov(ax, 0x0306)?;
        a.int(0x31)?;
        a.mov(word_ptr(RM2PM), cx)?;
        a.mov(word_ptr(RM2PM + 2), bx)?;
        a.mov(word_ptr(PM2RM), di)?;
        a.mov(word_ptr(PM2RM + 2), si)?;
        a.mov(ax, word_ptr(RMSEG))?;
        a.mov(cx, ax)?;
        a.mov(dx, ax)?;
        a.mov(si, ax)?;
        a.xor(ebx, ebx)?;
        a.mov(bx, sp)?;
        a.xor(edi, edi)?;
        a.mov(di, RM_PART as u32)?;
        // JMP FAR [PM2RM]
        a.db(&[0xFF, 0x2E])?;
        a.dw(&[PM2RM])?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    // The exception handler: the error code, and on past the 2-byte
    // instruction.
    let exc = asm16(EXC_HANDLER, |a| {
        a.push(bp)?;
        a.mov(bp, sp)?;
        a.mov(ax, word_ptr(bp + (2 + 2 * size) as i32))?;
        a.mov(word_ptr(EXCERR), ax)?;
        if bits32 {
            a.add(dword_ptr(bp + (2 + 3 * size) as i32), 2)?;
        } else {
            a.add(word_ptr(bp + (2 + 3 * size) as i32), 2)?;
        }
        a.inc(word_ptr(EXCCOUNT))?;
        a.pop(bp)?;
        if bits32 { a.db(&[0x66, 0xCB]) } else { a.retf() }
    });
    let tick = pm_tick_handler();
    // The callback's procedure: return to the caller of the real-mode far
    // call, and count.
    let cb = asm16(CB_PROC, |a| {
        a.mov(ax, word_ptr(si))?;
        a.mov(word_ptr(di + 0x2A).es(), ax)?;
        a.mov(ax, word_ptr(si + 2))?;
        a.mov(word_ptr(di + 0x2C).es(), ax)?;
        a.add(word_ptr(di + 0x2E).es(), 4)?;
        a.inc(word_ptr(CBCOUNT).es())?;
        if bits32 { a.iretd() } else { a.iret() }
    });
    // In real mode after the raw switch: note it, and switch back.
    let rm = asm16(RM_PART, |a| {
        a.mov(word_ptr(R + 30), 0x5151)?;
        a.mov(ax, word_ptr(DSSEL))?;
        a.mov(cx, ax)?;
        a.mov(dx, word_ptr(SSSEL))?;
        a.mov(si, word_ptr(CSSEL))?;
        a.xor(ebx, ebx)?;
        a.mov(bx, sp)?;
        a.xor(edi, edi)?;
        a.mov(di, PM_BACK as u32)?;
        a.db(&[0xFF, 0x2E])?;
        a.dw(&[RM2PM])
    });
    let back = asm16(PM_BACK, |a| {
        a.mov(word_ptr(R + 32), ds)?;
        a.mov(word_ptr(R + 34), cs)?;
        a.mov(word_ptr(R + 38), fs)?;
        a.mov(word_ptr(R + 40), gs)?;
        exit(a, 0x2A)
    });
    com(&[(0x100, main), (EXC_HANDLER, exc), (TICK_HANDLER, tick), (CB_PROC, cb), (RM_PART, rm), (PM_BACK, back)])
}

/// Run the machine until the program ends and the shell is back, for at
/// most `batches` batches.
fn run_to_exit(cpu: &mut Cpu, batches: usize) -> bool {
    for _ in 0..batches {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return true;
        }
    }
    false
}

/// A machine with the program `name` in `files` loaded from the shell.
fn machine(test: &str, files: &[(&str, Vec<u8>)], name: &str) -> (Box<Cpu>, u16) {
    machine_with(test, files, name, false)
}

/// `machine`, with expanded memory on (`ems`): DOS then runs in
/// virtual-8086 mode under the built-in monitor.
fn machine_with(test: &str, files: &[(&str, Vec<u8>)], name: &str, ems: bool) -> (Box<Cpu>, u16) {
    let mut cpu = Cpu::new(scratch(test, files));
    rust_dos::ems::set_enabled(&mut cpu.bus, ems);
    cpu.load_shell();
    assert_eq!(cpu.v86(), ems);
    assert!(cpu.load_executable(name, None));
    let psp = cpu.current_psp;
    (cpu, psp)
}

fn word(cpu: &Cpu, psp: u16, offset: u16) -> u16 {
    cpu.bus.read_16(psp as usize * 16 + offset as usize)
}

/// A timer tick comes in real mode, and the client's protected-mode
/// handler for it, on the locked stack, switches to the client's own stack
/// and chains to the default handler. That takes the tick down to the
/// BIOS, which calls INT 1Ch, whose protected-mode handler records the
/// stack it runs on. The DPMI specification (1.0, section 4.3) switches to
/// the locked stack only for the first interrupt from real mode: the
/// nested one runs on the stack the client switched to.
fn nested_tick_program(bits32: bool) -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        // Ticks come only while the real-mode part waits for one.
        a.cli()?;
        // The default handler of IRQ 0, as a far pointer of the client's
        // size at R+12, for the CALL FAR of the tick handler.
        a.mov(ax, 0x0204)?;
        a.mov(bl, 8)?;
        a.int(0x31)?;
        a.mov(dword_ptr(R + 12), edx)?;
        if bits32 {
            a.mov(word_ptr(R + 16), cx)?;
        } else {
            a.mov(word_ptr(R + 14), cx)?;
        }
        set_pm_tick_handler(a, fail)?;
        a.mov(ax, 0x0205)?;
        a.mov(bl, 0x1C)?;
        a.mov(cx, cs)?;
        a.mov(edx, CB_PROC as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        clear_struct(a, STRUCT)?;
        a.mov(word_ptr(STRUCT + 0x2A), RM_PART as u32)?;
        a.mov(ax, word_ptr(RMSEG))?;
        a.mov(word_ptr(STRUCT + 0x2C), ax)?;
        a.xor(edi, edi)?;
        a.mov(di, STRUCT as u32)?;
        a.xor(cx, cx)?;
        a.mov(ax, 0x0301)?;
        a.int(0x31)?;
        a.jc(fail)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let tick = asm16(TICK_HANDLER, |a| {
        a.push(ds)?;
        a.push(ax)?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.mov(word_ptr(R), ss)?;
        a.mov(dword_ptr(R + 4), esp)?;
        a.mov(ss, word_ptr(SSSEL))?;
        a.mov(esp, 0xD000)?;
        if bits32 {
            a.pushfd()?;
            // CALL FAR m16:32 [R+12]
            a.db(&[0x66, 0xFF, 0x1E])?;
        } else {
            a.pushf()?;
            // CALL FAR m16:16 [R+12]
            a.db(&[0xFF, 0x1E])?;
        }
        a.dw(&[R + 12])?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.mov(ss, word_ptr(R))?;
        a.mov(esp, dword_ptr(R + 4))?;
        a.pop(ax)?;
        a.pop(ds)?;
        if bits32 { a.iretd() } else { a.iret() }
    });
    let nested = asm16(CB_PROC, |a| {
        a.push(ds)?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.mov(word_ptr(R + 2), ss)?;
        a.mov(dword_ptr(R + 8), esp)?;
        a.pop(ds)?;
        if bits32 { a.iretd() } else { a.iret() }
    });
    // Wait for the nested handler: HLT also ends at other interrupts.
    let real = asm16(RM_PART, |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.sti()?;
        a.hlt()?;
        a.cli()?;
        a.cmp(word_ptr(R + 2).cs(), 0)?;
        a.je(wait)?;
        a.retf()
    });
    com(&[(0x100, main), (TICK_HANDLER, tick), (CB_PROC, nested), (RM_PART, real)])
}

#[test]
fn nested_real_mode_interrupts_run_on_the_stack_the_client_switched_to() {
    for (name, bits32) in [("nested_tick16", false), ("nested_tick32", true)] {
        let (mut cpu, psp) = machine(name, &[("T.COM", nested_tick_program(bits32))], "T.COM");
        assert!(run_to_exit(&mut cpu, 2000), "{name} did not return to DOS");
        assert_eq!(cpu.errorlevel, 0x2A, "{name}");
        let client_stack = word(&cpu, psp, SSSEL);
        assert_ne!(word(&cpu, psp, R), client_stack, "{name}: the tick's stack");
        assert_eq!(word(&cpu, psp, R + 2), client_stack, "{name}: the nested stack");
        // Just below the SS:ESP the tick handler went down to real mode
        // with: D000h less its own frame and the nested handler's.
        let nested_sp = word(&cpu, psp, R + 8);
        assert!(
            (0xD000 - 0x40..0xD000).contains(&nested_sp),
            "{name}: the nested SP {nested_sp:04X}"
        );
    }
}

/// A #GP goes to the client's exception handler on the locked stack. The
/// handler switches to the client's own stack and calls real mode, where
/// a timer tick's INT 1Ch reaches the client's protected-mode handler.
/// The exception's frame keeps the locked stack in use until the handler
/// returns, so that nested handler runs on the stack the client switched
/// to, and the frame the handler returns through stays as it was.
fn nested_exception_program(bits32: bool) -> Vec<u8> {
    let size: u16 = if bits32 { 4 } else { 2 };
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        a.cli()?;
        a.mov(ax, 0x0203)?;
        a.mov(bl, 0x0D)?;
        a.mov(cx, cs)?;
        a.xor(edx, edx)?;
        a.mov(dx, EXC_HANDLER as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0205)?;
        a.mov(bl, 0x1C)?;
        a.mov(cx, cs)?;
        a.mov(edx, CB_PROC as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        clear_struct(a, STRUCT)?;
        a.mov(word_ptr(STRUCT + 0x2A), RM_PART as u32)?;
        a.mov(ax, word_ptr(RMSEG))?;
        a.mov(word_ptr(STRUCT + 0x2C), ax)?;
        // A selector that isn't there: #GP, which the handler skips.
        a.mov(ax, 0x1234)?;
        a.mov(es, ax)?;
        a.cmp(word_ptr(EXCCOUNT), 1)?;
        a.jne(fail)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let exc = asm16(EXC_HANDLER, |a| {
        let mut done = a.create_label();
        a.push(ds)?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.mov(word_ptr(R), ss)?;
        a.mov(dword_ptr(R + 4), esp)?;
        a.mov(ss, word_ptr(SSSEL))?;
        a.mov(esp, 0xD000)?;
        a.push(ds)?;
        a.pop(es)?;
        a.xor(edi, edi)?;
        a.mov(di, STRUCT as u32)?;
        a.xor(cx, cx)?;
        a.mov(ax, 0x0301)?;
        a.int(0x31)?;
        a.mov(ss, word_ptr(R))?;
        a.mov(esp, dword_ptr(R + 4))?;
        a.jc(done)?;
        a.inc(word_ptr(EXCCOUNT))?;
        a.set_label(&mut done)?;
        // On past the 2-byte instruction, through the frame above DS.
        a.push(bp)?;
        a.mov(bp, sp)?;
        if bits32 {
            a.add(dword_ptr(bp + (4 + 3 * size) as i32), 2)?;
        } else {
            a.add(word_ptr(bp + (4 + 3 * size) as i32), 2)?;
        }
        a.pop(bp)?;
        a.pop(ds)?;
        if bits32 { a.db(&[0x66, 0xCB]) } else { a.retf() }
    });
    let nested = asm16(CB_PROC, |a| {
        a.push(ds)?;
        a.mov(ds, word_ptr(DSSEL).cs())?;
        a.mov(word_ptr(R + 2), ss)?;
        a.pop(ds)?;
        if bits32 { a.iretd() } else { a.iret() }
    });
    // Wait for the nested handler: HLT also ends at other interrupts.
    let real = asm16(RM_PART, |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.sti()?;
        a.hlt()?;
        a.cli()?;
        a.cmp(word_ptr(R + 2).cs(), 0)?;
        a.je(wait)?;
        a.retf()
    });
    com(&[(0x100, main), (EXC_HANDLER, exc), (CB_PROC, nested), (RM_PART, real)])
}

#[test]
fn nested_interrupts_under_an_exception_handler_keep_its_frame() {
    for (name, bits32) in [("nested_exc16", false), ("nested_exc32", true)] {
        let (mut cpu, psp) = machine(name, &[("T.COM", nested_exception_program(bits32))], "T.COM");
        assert!(run_to_exit(&mut cpu, 2000), "{name} did not return to DOS");
        assert_eq!(cpu.errorlevel, 0x2A, "{name}");
        let client_stack = word(&cpu, psp, SSSEL);
        assert_ne!(word(&cpu, psp, R), client_stack, "{name}: the handler's stack");
        assert_eq!(word(&cpu, psp, R + 2), client_stack, "{name}: the nested stack");
    }
}

fn check_services(bits32: bool) {
    check_services_with(bits32, false);
}

fn check_services_with(bits32: bool, ems: bool) {
    let test = match (bits32, ems) {
        (false, false) => "services16",
        (true, false) => "services32",
        (false, true) => "services16_v86",
        (true, true) => "services32_v86",
    };
    let (mut cpu, psp) = machine_with(test, &[("T.COM", services_program(bits32))], "T.COM", ems);
    let a20 = cpu.bus.a20();
    let timer = cpu.bus.read_32(8 * 4);
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    let w = |offset: u16| word(&cpu, psp, offset);
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", w(STEP));
    assert_eq!(w(R), 1);
    // CS, DS, SS and ES are LDT selectors at level 3.
    for i in 1..=4 {
        assert_eq!(w(R + 2 * i) & 7, 7, "selector {}", i);
    }
    // ES is the PSP, whose environment pointer is a selector now.
    assert_eq!(w(R + 10), 0x20CD);
    assert_eq!(w(R + 12) & 7, 7);
    // DPMI 0.90 of a 32-bit host that goes to real mode.
    assert_eq!((w(R + 14), w(R + 16) & 3), (0x005A, 3));
    // A coprocessor, enabled for the client and not emulated.
    assert_eq!(w(R + 42) & 0x0F, 0x05);
    assert_eq!(w(R + 18) & 7, 7);
    assert_eq!(w(R + 20), MAGIC_VALUE);
    let linear = (w(R + 24) as usize) << 16 | w(R + 22) as usize;
    assert!(linear >= 0x11_0000, "{:X}", linear);
    assert_eq!(cpu.bus.read_16(linear + 0x10), 0xBEEF);
    assert_eq!(w(R + 26), psp);
    assert_eq!(w(R + 28) & 0xFF, 5);
    assert_eq!((w(EXCCOUNT), w(EXCERR)), (1, 0x1234));
    assert!(w(TICKS) >= 3);
    assert_eq!(w(CBCOUNT), 1);
    assert_eq!(w(R + 30), 0x5151);
    assert_eq!((w(R + 32), w(R + 34)), (w(DSSEL), w(CSSEL)));
    assert_eq!((w(R + 38), w(R + 40)), (w(R + 18), w(R + 18)));
    assert_eq!(w(R + 36), cpu.bus.read_16(0x410));
    // The host has gone with its client, and left things as they were.
    assert!(!cpu.bus.dpmi.active());
    assert_eq!(cpu.bus.read_32(8 * 4), timer);
    assert_eq!(cpu.bus.a20(), a20);
    assert_eq!(cpu.state, CpuState::Running);
    // Back at the prompt in the mode DOS runs in.
    assert_eq!(cpu.v86(), ems);
}

#[test]
fn a_16_bit_client_uses_the_services() {
    check_services(false);
}

#[test]
fn a_32_bit_client_uses_the_services() {
    check_services(true);
}

/// With expanded memory DOS runs in virtual-8086 mode under the built-in
/// monitor, and the host is there as with a memory manager that has one:
/// it switches from there to protected mode and back to it for DOS.
#[test]
fn a_client_uses_the_services_under_the_v86_monitor() {
    check_services_with(false, true);
    check_services_with(true, true);
}

#[test]
fn the_host_answers_int_2fh_1687h() {
    let (mut cpu, _) = machine("check", &[("T.COM", vec![0xEB, 0xFE])], "T.COM");
    cpu.set_ax(0x1687);
    rust_dos::interrupts::handle_hle(&mut cpu, 0x2F);
    assert_eq!((cpu.ax(), cpu.bx() & 1, cpu.dx()), (0, 1, 0x005A));
    assert!(cpu.si() > 0);
    assert_eq!((cpu.es(), cpu.di()), (0xF000, rust_dos::dpmi::ENTRY));

    // Turned off, it isn't there.
    cpu.bus.dpmi.enabled = false;
    cpu.set_ax(0x1687);
    rust_dos::interrupts::handle_hle(&mut cpu, 0x2F);
    assert_eq!(cpu.ax(), 0x1687);
}

/// A child that becomes a client too, then ends with code 33h.
fn child_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        exit(a, 0x33)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    com(&[(0x100, main)])
}

/// A child that chains a real-mode timer handler of its own to the vector
/// it finds and waits in real mode for three ticks, which its handler must
/// count once each. Then it becomes a client without a protected-mode
/// handler and waits in protected mode for three more: they go down to its
/// real-mode handler and on from there. It puts the vector back and ends
/// with code 33h.
fn timer_child_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        a.mov(ax, 0x3508)?;
        a.int(0x21)?;
        a.mov(word_ptr(OLD8), bx)?;
        a.mov(word_ptr(OLD8 + 2), es)?;
        a.mov(ax, 0x2508)?;
        a.mov(dx, TICK_HANDLER as u32)?;
        a.int(0x21)?;
        // Three ticks in real mode first, which go round the parent's
        // protected-mode handler: the handler counts each once, as the
        // BIOS's tick count at 0040:006Ch goes up.
        a.mov(ax, 0x40)?;
        a.mov(es, ax)?;
        a.cli()?;
        a.mov(word_ptr(TICKS), 0)?;
        a.mov(si, word_ptr(0x6C).es())?;
        a.sti()?;
        let mut wait_rm = a.create_label();
        a.set_label(&mut wait_rm)?;
        a.hlt()?;
        a.cmp(word_ptr(TICKS), 3)?;
        a.jb(wait_rm)?;
        a.cli()?;
        a.mov(ax, word_ptr(0x6C).es())?;
        a.sub(ax, si)?;
        a.cmp(ax, word_ptr(TICKS))?;
        a.jne(fail)?;
        a.mov(word_ptr(TICKS), 0)?;
        a.sti()?;
        enter(a, false, fail)?;
        step(a, 30)?;
        a.sti()?;
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.hlt()?;
        a.cmp(word_ptr(TICKS), 3)?;
        a.jb(wait)?;
        step(a, 31)?;
        a.mov(ax, 0x0201)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(OLD8 + 2))?;
        a.mov(dx, word_ptr(OLD8))?;
        a.int(0x31)?;
        exit(a, 0x33)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    // The real-mode timer handler: count, then JMP FAR to the old vector.
    let tick = asm16(TICK_HANDLER, |a| {
        a.inc(word_ptr(TICKS).cs())?;
        a.db(&[0x2E, 0xFF, 0x2E])?;
        a.dw(&[OLD8])
    });
    com(&[(0x100, main), (TICK_HANDLER, tick)])
}

/// A 32-bit client that runs CHILD.COM with EXEC through INT 31h AX=0300h
/// and ends with the child's exit code. With `timer`, it has a
/// protected-mode timer handler of its own while the child runs, which
/// chains to the default one.
fn parent_program(timer: bool) -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        // The EXEC parameter block: no environment of its own, an empty
        // command tail, empty FCBs.
        a.mov(word_ptr(PARAMS + 4), cs)?;
        a.mov(word_ptr(PARAMS + 8), cs)?;
        a.mov(word_ptr(PARAMS + 12), cs)?;
        enter(a, true, fail)?;
        if timer {
            set_pm_tick_handler(a, fail)?;
        }
        step(a, 20)?;
        clear_struct(a, STRUCT)?;
        a.mov(word_ptr(STRUCT + 0x1C), 0x4B00)?;
        a.mov(word_ptr(STRUCT + 0x14), NAME as u32)?;
        a.mov(word_ptr(STRUCT + 0x10), PARAMS as u32)?;
        a.mov(ax, word_ptr(RMSEG))?;
        a.mov(word_ptr(STRUCT + 0x24), ax)?;
        a.mov(word_ptr(STRUCT + 0x22), ax)?;
        a.mov(ax, 0x0300)?;
        a.mov(bx, 0x21)?;
        a.xor(cx, cx)?;
        a.xor(edi, edi)?;
        a.mov(di, STRUCT as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 21)?;
        a.test(byte_ptr(STRUCT + 0x20), 1)?;
        a.jnz(fail)?;
        // Its exit code, and the parent's own data still there.
        a.mov(ah, 0x4D)?;
        a.int(0x21)?;
        a.mov(word_ptr(R), ax)?;
        a.mov(bx, word_ptr(MAGIC))?;
        a.mov(word_ptr(R + 2), bx)?;
        a.mov(ah, 0x4C)?;
        a.int(0x21)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let mut image = com(&[(0x100, main), (TICK_HANDLER, pm_tick_handler())]);
    let at = |offset: u16| (offset - 0x100) as usize;
    image[at(NAME)..at(NAME) + 10].copy_from_slice(b"CHILD.COM\0");
    image[at(PARAMS) + 2..at(PARAMS) + 4].copy_from_slice(&TAIL.to_le_bytes());
    image[at(PARAMS) + 6..at(PARAMS) + 8].copy_from_slice(&FCB.to_le_bytes());
    image[at(PARAMS) + 10..at(PARAMS) + 12].copy_from_slice(&FCB.to_le_bytes());
    image[at(TAIL)..at(TAIL) + 2].copy_from_slice(&[0x00, 0x0D]);
    image
}

#[test]
fn a_client_runs_a_child_that_is_a_client_too() {
    let files = [("PARENT.COM", parent_program(false)), ("CHILD.COM", child_program())];
    let (mut cpu, psp) = machine("nested", &files, "PARENT.COM");
    assert!(run_to_exit(&mut cpu, 200), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x33, "failed at step {}", word(&cpu, psp, STEP));
    assert_eq!(word(&cpu, psp, R + 2), MAGIC_VALUE);
    assert!(!cpu.bus.dpmi.active());
}

/// The parent's protected-mode timer handler has the host's stub in the
/// real-mode vector when the child chains its own handler in front of it,
/// as a DOS/4GW game that runs a Smacker player does. Ticks reflected
/// down to the child's handler reach the stub through its chain, and go
/// on to what the vector held before the stub, not back to the child's
/// handler.
#[test]
fn a_child_chains_its_real_mode_timer_handler_to_the_hosts_stub() {
    let files = [("PARENT.COM", parent_program(true)), ("CHILD.COM", timer_child_program())];
    let (mut cpu, psp) = machine("nested_timer", &files, "PARENT.COM");
    let timer = cpu.bus.read_32(8 * 4);
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x33, "failed at step {}", word(&cpu, psp, STEP));
    assert_eq!(word(&cpu, psp, R + 2), MAGIC_VALUE);
    assert!(!cpu.bus.dpmi.active());
    assert_eq!(cpu.bus.read_32(8 * 4), timer);
}

/// A client that sets a protected-mode timer handler, chains a real-mode
/// one in front of the host's stub, and sets the default protected-mode
/// handler back while its real-mode handler is still in the vector. It
/// waits in protected mode for three ticks, which its real-mode handler
/// must count as the BIOS's tick count at 0040:006Ch goes up. Then it
/// puts the stub back in the vector and ends with code 34h.
fn chained_client_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        step(a, 40)?;
        set_pm_tick_handler(a, fail)?;
        a.mov(ax, 0x0200)?;
        a.mov(bl, 8)?;
        a.int(0x31)?;
        a.mov(word_ptr(OLDRM), dx)?;
        a.mov(word_ptr(OLDRM + 2), cx)?;
        a.mov(ax, 0x0201)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(RMSEG))?;
        a.mov(dx, RM_TICK as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 41)?;
        a.mov(ax, 0x0205)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(OLD8 + 2))?;
        a.xor(edx, edx)?;
        a.mov(dx, word_ptr(OLD8))?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 42)?;
        a.mov(ax, 0x0002)?;
        a.mov(bx, 0x40)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(es, ax)?;
        a.cli()?;
        a.mov(word_ptr(TICKS), 0)?;
        a.mov(si, word_ptr(0x6C).es())?;
        a.sti()?;
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.hlt()?;
        a.cmp(word_ptr(TICKS), 3)?;
        a.jb(wait)?;
        a.cli()?;
        a.mov(ax, word_ptr(0x6C).es())?;
        a.sub(ax, si)?;
        a.cmp(ax, word_ptr(TICKS))?;
        a.jne(fail)?;
        a.sti()?;
        step(a, 43)?;
        a.mov(ax, 0x0201)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(OLDRM + 2))?;
        a.mov(dx, word_ptr(OLDRM))?;
        a.int(0x31)?;
        a.jc(fail)?;
        exit(a, 0x34)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    // The real-mode timer handler: count, then JMP FAR to the old vector.
    let rm_tick = asm16(RM_TICK, |a| {
        a.inc(word_ptr(TICKS).cs())?;
        a.db(&[0x2E, 0xFF, 0x2E])?;
        a.dw(&[OLDRM])
    });
    com(&[
        (0x100, main),
        (TICK_HANDLER, pm_tick_handler()),
        (RM_TICK, rm_tick),
    ])
}

/// A client's real-mode timer handler that chains to the host's stub
/// stays in the vector after the client sets the default protected-mode
/// handler back. Ticks that reach the stub through it still go on to the
/// BIOS's handler, and the stub comes out of the vector when the client
/// ends.
#[test]
fn a_real_mode_handler_chained_to_the_stub_outlives_the_pm_handler() {
    let files = [("T.COM", chained_client_program())];
    let (mut cpu, psp) = machine("chained_unhook", &files, "T.COM");
    let timer = cpu.bus.read_32(8 * 4);
    assert!(
        run_to_exit(&mut cpu, 2000),
        "the program didn't end (step {})",
        word(&cpu, psp, STEP)
    );
    assert_eq!(
        cpu.errorlevel,
        0x34,
        "failed at step {}",
        word(&cpu, psp, STEP)
    );
    assert!(!cpu.bus.dpmi.active());
    assert_eq!(cpu.bus.read_32(8 * 4), timer);
}

/// A client that sets a protected-mode timer handler and then waits in
/// protected mode for good, as a DOS/4GW game does in its main loop.
fn waiting_client_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        step(a, 50)?;
        set_pm_tick_handler(a, fail)?;
        step(a, 51)?;
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.sti()?;
        a.hlt()?;
        a.jmp(wait)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    com(&[(0x100, main), (TICK_HANDLER, pm_tick_handler())])
}

/// A client closed while it runs (the settings window's close, the debug
/// server's reboot_shell) never ends through DOS, so the host never
/// stops. The real-mode vectors its stubs took over for the client's
/// handlers go back to what they held, the BIOS's: with the stub left in
/// INT 08h, the timer's IRQ 0 reached a stub with no client and no
/// original behind it, which returned without the BIOS's end of
/// interrupt. IRQ 0 stayed in service, so neither the timer nor the
/// keyboard interrupted again, and the next program hung.
#[test]
fn closing_a_client_gives_its_hooked_vectors_back() {
    let files = [("T.COM", waiting_client_program())];
    let (mut cpu, psp) = machine("closed_client", &files, "T.COM");
    let timer = cpu.bus.read_32(8 * 4);
    for _ in 0..200 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        if word(&cpu, psp, TICKS) >= 2 {
            break;
        }
    }
    assert!(
        word(&cpu, psp, TICKS) >= 2,
        "the client's handler didn't run (step {})",
        word(&cpu, psp, STEP)
    );
    assert_ne!(
        cpu.bus.read_32(8 * 4),
        timer,
        "the host's stub is in INT 08h"
    );

    cpu.close_program();
    assert!(run_to_exit(&mut cpu, 100), "the shell didn't come back");
    assert!(!cpu.bus.dpmi.active());
    assert_eq!(cpu.bus.read_32(8 * 4), timer);

    // The BIOS's tick count goes on at the prompt.
    let ticks = cpu.bus.read_32(0x046C);
    for _ in 0..200 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(
        cpu.bus.read_32(0x046C) > ticks.wrapping_add(1),
        "the timer stopped"
    );
    assert_eq!(cpu.bus.pic.master.isr, 0, "an IRQ stayed in service");
}

/// A client that waits with interrupts off for a key, asking the BIOS
/// (INT 16h AH=01h) or DOS (INT 21h AH=0Bh) from protected mode: each lets
/// the key's IRQ 1 in, in real mode, and the client gets the key.
#[test]
fn a_client_that_looks_for_a_key_with_interrupts_off_gets_it() {
    for (vector, function) in [(0x16, 0x01), (0x21, 0x0B)] {
        let main = asm16(0x100, |a| {
            let mut fail = a.create_label();
            let mut again = a.create_label();
            enter(a, false, fail)?;
            step(a, 50)?;
            a.set_label(&mut again)?;
            a.cli()?;
            a.mov(ah, function)?;
            a.int(vector)?;
            if vector == 0x21 {
                a.test(al, al)?;
            }
            a.jz(again)?;
            step(a, 51)?;
            a.sti()?;
            exit(a, 0)?;
            a.set_label(&mut fail)?;
            exit(a, 0xEE)
        });
        for ems in [false, true] {
            let files = [("K.COM", com(&[(0x100, main.clone())]))];
            let test = format!("key_poll_{vector:02X}_{ems}");
            let (mut cpu, psp) = machine_with(&test, &files, "K.COM", ems);
            assert!(!run_to_exit(&mut cpu, 20), "it waits for a key");
            assert_eq!(word(&cpu, psp, STEP), 50);
            rust_dos::keyboard::key_event(&mut cpu.bus, 0x39, false, true, None);
            let ended = run_to_exit(&mut cpu, 20);
            assert!(ended, "INT {vector:02X}h, expanded memory {ems}: no key");
        }
    }
}

/// A client that sets a protected-mode timer handler, chains a real-mode
/// one in front of the host's stub and stays resident (AH=31h) with it in
/// the vector.
fn resident_chained_client_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        step(a, 60)?;
        set_pm_tick_handler(a, fail)?;
        a.mov(ax, 0x0200)?;
        a.mov(bl, 8)?;
        a.int(0x31)?;
        a.mov(word_ptr(OLDRM), dx)?;
        a.mov(word_ptr(OLDRM + 2), cx)?;
        a.mov(ax, 0x0201)?;
        a.mov(bl, 8)?;
        a.mov(cx, word_ptr(RMSEG))?;
        a.mov(dx, RM_TICK as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 61)?;
        a.mov(dx, 0x1000)?;
        a.mov(ax, 0x3100)?;
        a.int(0x21)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let rm_tick = asm16(RM_TICK, |a| {
        a.inc(word_ptr(TICKS).cs())?;
        a.db(&[0x2E, 0xFF, 0x2E])?;
        a.dw(&[OLDRM])
    });
    com(&[
        (0x100, main),
        (TICK_HANDLER, pm_tick_handler()),
        (RM_TICK, rm_tick),
    ])
}

/// A resident program's real-mode timer handler that chains to the host's
/// stub outlives the host. Ticks that reach the stub with no client and no
/// original recorded go on to the BIOS's handler, which ends the
/// interrupt: returning from the stub instead left IRQ 0 in service, and
/// neither the timer nor the keyboard interrupted again.
#[test]
fn a_resident_handler_chained_to_the_stub_outlives_the_host() {
    let files = [("T.COM", resident_chained_client_program())];
    let (mut cpu, psp) = machine("resident_chained", &files, "T.COM");
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end (step {})",
        word(&cpu, psp, STEP)
    );
    assert_eq!(word(&cpu, psp, STEP), 61);
    assert!(!cpu.bus.dpmi.active());
    assert_eq!(cpu.bus.read_32(8 * 4), (psp as u32) << 16 | RM_TICK as u32);

    let ticks = cpu.bus.read_32(0x046C);
    let resident_ticks = word(&cpu, psp, TICKS);
    for _ in 0..200 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(
        word(&cpu, psp, TICKS).wrapping_sub(resident_ticks) > 1,
        "the resident handler stopped counting"
    );
    assert!(
        cpu.bus.read_32(0x046C) > ticks.wrapping_add(1),
        "the timer stopped"
    );
    assert_eq!(cpu.bus.pic.master.isr, 0, "an IRQ stayed in service");
}

/// Where the DOS program keeps things: results (a word each), the "MS-DOS"
/// entry point, handles and blocks, the current directory's buffer (with
/// 8 bytes past its 64), names, EXEC's parameter block, the DTA and a
/// buffer DOS reads into directly.
const D: u16 = 0x2200;
const MSDOS_ENTRY: u16 = 0x2280;
const HANDLE: u16 = 0x2288;
const BLOCK_A: u16 = 0x228A;
const BLOCK_B: u16 = 0x228C;
const BLOCK_C: u16 = 0x228E;
const CWD: u16 = 0x2290;
const CWD_FILL: usize = 72;
const VENDOR: u16 = 0x2410;
const CHILD_NAME: u16 = 0x2460;
const MESSAGE: u16 = 0x2470;
const DTA: u16 = 0x2480;
const DIRECT: u16 = 0x24F0;
const FILE_SIZE: u32 = 20000;

/// A client that calls DOS with selectors (INT 21h in protected mode) and
/// uses the "MS-DOS" extensions, as Borland's RTM does. It ends with code
/// 2Ah.
fn dos_program(bits32: bool) -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        // The "MS-DOS" extensions, and the LDT through their selector: the
        // descriptor of CS has the base INT 31h AX=0006h gives.
        step(a, 30)?;
        a.mov(ax, 0x168A)?;
        a.mov(esi, VENDOR as u32)?;
        a.int(0x2F)?;
        a.mov(word_ptr(D), ax)?;
        a.mov(dword_ptr(MSDOS_ENTRY), edi)?;
        a.mov(word_ptr(MSDOS_ENTRY + if bits32 { 4 } else { 2 }), es)?;
        a.mov(ax, 0x0100)?;
        // CALL FAR [MSDOS_ENTRY], with a 48-bit pointer for a 32-bit client.
        if bits32 {
            a.db(&[0x66])?;
        }
        a.db(&[0xFF, 0x1E])?;
        a.dw(&[MSDOS_ENTRY])?;
        a.jc(fail)?;
        a.mov(word_ptr(D + 2), ax)?;
        a.mov(es, ax)?;
        a.mov(bx, cs)?;
        a.and(bx, 0xFFF8)?;
        a.mov(ax, word_ptr(bx + 2).es())?;
        a.mov(word_ptr(D + 4), ax)?;
        a.mov(ax, 0x0006)?;
        a.mov(bx, cs)?;
        a.int(0x31)?;
        a.mov(word_ptr(D + 6), dx)?;
        // A data alias of a data segment.
        a.mov(ax, 0x000A)?;
        a.mov(bx, ds)?;
        a.int(0x31)?;
        a.setb(byte_ptr(D + 8))?;
        // Two blocks of memory for the file, and a file written from one
        // (more than the transfer buffer holds) and read back into the
        // other.
        step(a, 31)?;
        for block in [BLOCK_A, BLOCK_B] {
            a.mov(ah, 0x48)?;
            a.mov(ebx, FILE_SIZE.div_ceil(16))?;
            a.int(0x21)?;
            a.jc(fail)?;
            a.mov(word_ptr(block as u32), ax)?;
        }
        a.mov(es, word_ptr(BLOCK_A as u32))?;
        a.xor(di, di)?;
        a.mov(cx, FILE_SIZE)?;
        a.xor(al, al)?;
        a.cld()?;
        let mut fill = a.create_label();
        a.set_label(&mut fill)?;
        a.stosb()?;
        a.add(al, 7)?;
        a.loop_(fill)?;
        step(a, 32)?;
        a.mov(ah, 0x3C)?;
        a.xor(cx, cx)?;
        a.mov(edx, NAME as u32)?;
        a.int(0x21)?;
        a.jc(fail)?;
        a.mov(word_ptr(HANDLE), ax)?;
        a.mov(word_ptr(D + 10), ax)?;
        a.mov(ah, 0x40)?;
        a.mov(bx, word_ptr(HANDLE))?;
        a.mov(ecx, FILE_SIZE)?;
        a.xor(edx, edx)?;
        a.push(ds)?;
        a.mov(ds, word_ptr(BLOCK_A as u32))?;
        a.int(0x21)?;
        a.pop(ds)?;
        a.jc(fail)?;
        a.mov(word_ptr(D + 12), ax)?;
        a.mov(ax, 0x4200)?;
        a.xor(cx, cx)?;
        a.xor(dx, dx)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(ecx, FILE_SIZE)?;
        a.xor(edx, edx)?;
        a.push(ds)?;
        a.mov(ds, word_ptr(BLOCK_B as u32))?;
        a.int(0x21)?;
        a.pop(ds)?;
        a.jc(fail)?;
        a.mov(word_ptr(D + 14), ax)?;
        a.push(ds)?;
        a.mov(es, word_ptr(BLOCK_B as u32))?;
        a.mov(ds, word_ptr(BLOCK_A as u32))?;
        a.xor(si, si)?;
        a.xor(di, di)?;
        a.mov(cx, FILE_SIZE)?;
        a.repe().cmpsb()?;
        a.pop(ds)?;
        a.setne(byte_ptr(D + 16))?;
        // Its start again, read into conventional memory.
        a.mov(ax, 0x4200)?;
        a.xor(cx, cx)?;
        a.xor(dx, dx)?;
        a.int(0x21)?;
        a.mov(ah, 0x3F)?;
        a.mov(ecx, 16)?;
        a.mov(edx, DIRECT as u32)?;
        a.int(0x21)?;
        a.jc(fail)?;
        a.mov(ax, word_ptr(DIRECT))?;
        a.mov(word_ptr(D + 18), ax)?;
        a.mov(ah, 0x3E)?;
        a.int(0x21)?;
        // A search with a DTA of its own, which INT 21h AH=2Fh gives back.
        step(a, 33)?;
        a.mov(ah, 0x1A)?;
        a.mov(edx, DTA as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x4E)?;
        a.xor(cx, cx)?;
        a.mov(edx, NAME as u32)?;
        a.int(0x21)?;
        a.setb(byte_ptr(D + 20))?;
        a.mov(ax, word_ptr(DTA + 0x1A))?;
        a.mov(word_ptr(D + 22), ax)?;
        a.mov(ah, 0x2F)?;
        a.int(0x21)?;
        a.mov(word_ptr(D + 24), es)?;
        a.mov(word_ptr(D + 26), bx)?;
        // Protected-mode vectors.
        step(a, 34)?;
        a.mov(ax, 0x2560)?;
        a.push(ds)?;
        a.push(cs)?;
        a.pop(ds)?;
        a.mov(edx, 0x1234)?;
        a.int(0x21)?;
        a.pop(ds)?;
        a.mov(ax, 0x3560)?;
        a.int(0x21)?;
        a.mov(word_ptr(D + 28), bx)?;
        a.mov(word_ptr(D + 30), es)?;
        // Segments DOS returns, as selectors: the InDOS flag's and the
        // PSP.
        step(a, 35)?;
        a.mov(ah, 0x34)?;
        a.int(0x21)?;
        a.mov(ax, 0x0006)?;
        a.mov(bx, es)?;
        a.int(0x31)?;
        a.mov(word_ptr(D + 32), dx)?;
        a.mov(word_ptr(D + 34), cx)?;
        a.mov(ah, 0x62)?;
        a.int(0x21)?;
        a.mov(ax, 0x0006)?;
        a.int(0x31)?;
        a.mov(word_ptr(D + 36), dx)?;
        a.mov(word_ptr(D + 38), cx)?;
        // A block of more than 64 KB: its limit, shrunk, then freed.
        step(a, 36)?;
        a.mov(ah, 0x48)?;
        a.mov(ebx, 0x1100)?;
        a.int(0x21)?;
        a.jc(fail)?;
        a.mov(word_ptr(BLOCK_C), ax)?;
        a.db(&[0x66])?;
        a.lsl(ax, word_ptr(BLOCK_C))?;
        a.mov(dword_ptr(D + 40), eax)?;
        a.mov(ah, 0x4A)?;
        a.mov(es, word_ptr(BLOCK_C))?;
        a.mov(ebx, 0x100)?;
        a.int(0x21)?;
        a.setb(byte_ptr(D + 44))?;
        a.db(&[0x66])?;
        a.lsl(ax, word_ptr(BLOCK_C))?;
        a.mov(dword_ptr(D + 46), eax)?;
        a.mov(ah, 0x49)?;
        a.int(0x21)?;
        a.setb(byte_ptr(D + 50))?;
        a.mov(ax, 0x0006)?;
        a.mov(bx, word_ptr(BLOCK_C))?;
        a.int(0x31)?;
        a.setb(byte_ptr(D + 52))?;
        // EXEC, with the parameter block in the client's format.
        step(a, 37)?;
        a.push(ds)?;
        a.pop(es)?;
        a.mov(di, PARAMS as u32)?;
        a.mov(cx, 16)?;
        a.xor(ax, ax)?;
        a.rep().stosw()?;
        let pointers: [(u16, u16); 3] = if bits32 { [(0, TAIL), (8, FCB), (16, FCB)] } else { [(2, TAIL), (6, FCB), (10, FCB)] };
        for (at, target) in pointers {
            a.mov(word_ptr(PARAMS + at), target as u32)?;
            a.mov(word_ptr(PARAMS + at + if bits32 { 4 } else { 2 }), ds)?;
        }
        a.mov(ax, 0x4B00)?;
        a.mov(edx, CHILD_NAME as u32)?;
        a.mov(ebx, PARAMS as u32)?;
        a.int(0x21)?;
        a.setb(byte_ptr(D + 54))?;
        a.mov(ah, 0x4D)?;
        a.int(0x21)?;
        a.mov(word_ptr(D + 56), ax)?;
        // A string to the screen.
        step(a, 38)?;
        a.mov(ah, 0x09)?;
        a.mov(edx, MESSAGE as u32)?;
        a.int(0x21)?;
        // The current directory into a buffer filled with AAh, which DOS
        // leaves past the path's NUL.
        step(a, 39)?;
        a.push(ds)?;
        a.pop(es)?;
        a.mov(di, CWD as u32)?;
        a.mov(cx, CWD_FILL as u32)?;
        a.mov(al, 0xAA)?;
        a.cld()?;
        a.rep().stosb()?;
        a.mov(ah, 0x47)?;
        a.xor(dl, dl)?;
        a.mov(esi, CWD as u32)?;
        a.int(0x21)?;
        a.jc(fail)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let mut image = com(&[(0x100, main)]);
    let at = |offset: u16| (offset - 0x100) as usize;
    for (offset, text) in [
        (NAME, &b"OUT.DAT\0"[..]),
        (VENDOR, b"MS-DOS\0"),
        (CHILD_NAME, b"CHILD.COM\0"),
        (MESSAGE, b"TRANSLATED$"),
        (TAIL, &[0x00, 0x0D]),
    ] {
        image[at(offset)..at(offset) + text.len()].copy_from_slice(text);
    }
    image
}

fn check_dos(bits32: bool) {
    let test = if bits32 { "dos32" } else { "dos16" };
    let (mut cpu, psp) = machine(test, &[("T.COM", dos_program(bits32)), ("CHILD.COM", child_program())], "T.COM");
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    let w = |offset: u16| word(&cpu, psp, offset);
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", w(STEP));
    // The extensions are there, with a selector for the LDT.
    assert_eq!(w(D) & 0xFF, 0);
    assert_eq!(w(D + 2) & 7, 7);
    assert_eq!(w(D + 4), w(D + 6));
    assert_eq!(w(D + 8) & 0xFF, 0);
    // The file went through the transfer buffer in pieces, both ways.
    let file = fs::read(PathBuf::from("target/test_dpmi").join(test).join("OUT.DAT")).unwrap();
    assert_eq!(file.len(), FILE_SIZE as usize);
    assert!(file.iter().enumerate().all(|(i, &b)| b == (i * 7) as u8));
    assert_eq!((w(D + 12), w(D + 14), w(D + 16) & 0xFF), (FILE_SIZE as u16, FILE_SIZE as u16, 0));
    assert_eq!(w(D + 18), 0x0700);
    // The search filled the client's DTA.
    assert_eq!((w(D + 20) & 0xFF, w(D + 22)), (0, FILE_SIZE as u16));
    let name = psp as usize * 16 + DTA as usize + 0x1E;
    assert_eq!(&cpu.bus.ram()[name..name + 8], b"OUT.DAT\0");
    assert_eq!((w(D + 24), w(D + 26)), (w(DSSEL), DTA));
    assert_eq!((w(D + 28), w(D + 30)), (0x1234, w(CSSEL)));
    let base = |low: u16| (w(low + 2) as u32) << 16 | w(low) as u32;
    assert_eq!(base(D + 32), rust_dos::dos_data::SEGMENT as u32 * 16);
    assert_eq!(base(D + 36), psp as u32 * 16);
    // One selector for all of it for a 32-bit client; a 16-bit one's are
    // 64 KB each.
    let limits = if bits32 { (0x10FFF, 0xFFF) } else { (0xFFFF, 0xFFF) };
    assert_eq!((base(D + 40), base(D + 46)), limits);
    assert_eq!((w(D + 44) & 0xFF, w(D + 50) & 0xFF, w(D + 52) & 0xFF), (0, 0, 1));
    assert_eq!((w(D + 54) & 0xFF, w(D + 56)), (0, 0x33));
    let screen: Vec<u8> = (0..4000).step_by(2).map(|i| cpu.bus.read_8(0xB8000 + i)).collect();
    assert!(screen.windows(10).any(|w| w == b"TRANSLATED"));
    // The current directory, the root: its NUL, and the rest of the
    // client's buffer as it was, as MS-DOS 6.22 leaves it (#3207).
    let cwd = psp as usize * 16 + CWD as usize;
    let mut want = [0xAAu8; CWD_FILL];
    want[0] = 0;
    assert_eq!(&cpu.bus.ram()[cwd..cwd + CWD_FILL], &want[..]);
    assert!(!cpu.bus.dpmi.active());
}

#[test]
fn a_16_bit_client_calls_dos_with_selectors() {
    check_dos(false);
}

#[test]
fn a_32_bit_client_calls_dos_with_selectors() {
    check_dos(true);
}

#[test]
fn a_client_goes_on_after_a_state_is_loaded() {
    let (mut cpu, psp) = machine("state", &[("T.COM", services_program(true))], "T.COM");
    // Until it waits for timer ticks in protected mode.
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 1000);
        run_batch(&mut cpu, &mut NoHook, false);
        if word(&cpu, psp, STEP) == 16 && word(&cpu, psp, TICKS) >= 1 {
            break;
        }
    }
    assert!(cpu.bus.dpmi.active() && cpu.pe());
    let state = rust_dos::savestate::machine::save(&cpu);
    assert!(run_to_exit(&mut cpu, 2000));
    assert_eq!(cpu.errorlevel, 0x2A);

    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(cpu.bus.dpmi.active());
    cpu.errorlevel = 0;
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", word(&cpu, psp, STEP));
}

#[test]
fn an_exception_the_client_does_not_handle_ends_it() {
    // In protected mode, UD2.
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        a.ud2()?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let (mut cpu, psp) = machine("abort", &[("T.COM", com(&[(0x100, main)]))], "T.COM");
    // DOS's memory starts over after it: it may have left that in any state.
    cpu.bus.write_8(0x600, 0x5A);
    assert!(run_to_exit(&mut cpu, 200), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0xFF);
    assert_eq!(cpu.bus.read_8(0x600), 0);
    assert!(!cpu.bus.dpmi.active());
}

#[test]
fn a_client_moves_to_and_from_debug_and_control_registers() {
    // In protected mode, with a #GP handler that ends the program: DR3 set
    // and read back, and CR0 read (DOS/4GW Professional's NULLP option
    // sets the debug registers itself).
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, false, fail)?;
        a.mov(ax, 0x0203)?;
        a.mov(bl, 0x0D)?;
        a.mov(cx, cs)?;
        a.mov(dx, EXC_HANDLER as u32)?;
        a.int(0x31)?;
        step(a, 4)?;
        a.mov(eax, 0x1234_5678)?;
        a.mov(dr3, eax)?;
        a.xor(ebx, ebx)?;
        a.mov(ebx, dr3)?;
        a.mov(dword_ptr(R), ebx)?;
        a.mov(ecx, cr0)?;
        a.mov(word_ptr(R + 4), cx)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let exc = asm16(EXC_HANDLER, |a| exit(a, 0xDD));
    let (mut cpu, psp) = machine("movsystem", &[("T.COM", com(&[(0x100, main), (EXC_HANDLER, exc)]))], "T.COM");
    assert!(run_to_exit(&mut cpu, 200), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", word(&cpu, psp, STEP));
    assert_eq!(cpu.bus.read_32(psp as usize * 16 + R as usize), 0x1234_5678);
    assert_eq!(word(&cpu, psp, R + 4) & 1, 1);
}

#[test]
fn a_limit_above_1_mb_not_ending_a_page_covers_the_page() {
    // INT 31h AX=0008h with CX:DX=FFFF:F000, as Virtuoso sets its sound
    // driver's data selector: DOS/4GW's own host takes it and the limit
    // is FFFFFFFFh. DPMI 0.9 would refuse it with 8021h. 0010:0000, one
    // byte past 1 MB, gives the whole page that byte is in: 00100FFFh.
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, true, fail)?;
        step(a, 4)?;
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R), ax)?;
        step(a, 5)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x0008)?;
        a.mov(cx, 0xFFFF)?;
        a.mov(dx, 0xF000)?;
        a.int(0x31)?;
        a.mov(word_ptr(R + 2), ax)?;
        a.jc(fail)?;
        step(a, 6)?;
        a.movzx(ebx, word_ptr(R))?;
        a.lsl(eax, ebx)?;
        a.mov(dword_ptr(R + 4), eax)?;
        step(a, 7)?;
        a.mov(bx, word_ptr(R))?;
        a.mov(ax, 0x0008)?;
        a.mov(cx, 0x0010)?;
        a.xor(dx, dx)?;
        a.int(0x31)?;
        a.mov(word_ptr(R + 2), ax)?;
        a.jc(fail)?;
        a.movzx(ebx, word_ptr(R))?;
        a.lsl(eax, ebx)?;
        a.mov(dword_ptr(R + 8), eax)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let (mut cpu, psp) = machine("pagelimit", &[("T.COM", com(&[(0x100, main)]))], "T.COM");
    let w = |cpu: &Cpu, offset: u16| word(cpu, psp, offset);
    let ended = run_to_exit(&mut cpu, 200);
    assert!(ended, "the program didn't end (step {})", w(&cpu, STEP));
    let (stage, code) = (w(&cpu, STEP), w(&cpu, R + 2));
    assert_eq!(
        cpu.errorlevel, 0x2A,
        "failed at step {stage} (AX {code:04X})"
    );
    let dword = |offset: u16| cpu.bus.read_32(psp as usize * 16 + offset as usize);
    assert_eq!(dword(R + 4), 0xFFFF_FFFF);
    assert_eq!(dword(R + 8), 0x0010_0FFF);
}

#[test]
fn a_client_allocates_linear_memory_at_an_address() {
    // DPMI 1.0's 0504h, as HX's loader places a program whose relocations
    // were stripped at its image base: the block at 400000h, the address
    // taken a second time and one not page-aligned refused, the block
    // resized with 0505h, freed, and taken again.
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, true, fail)?;
        step(a, 4)?;
        a.mov(ax, 0x0504)?;
        a.mov(ebx, 0x40_0000)?;
        a.mov(ecx, 0x1_0000)?;
        a.mov(edx, 1)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(dword_ptr(R), ebx)?;
        a.mov(dword_ptr(R + 4), esi)?;
        step(a, 5)?;
        a.mov(ax, 0x0504)?;
        a.mov(ebx, 0x40_0000)?;
        a.mov(ecx, 0x1000)?;
        a.int(0x31)?;
        a.mov(word_ptr(R + 8), ax)?;
        a.mov(ax, 0x0504)?;
        a.mov(ebx, 0x50_0800)?;
        a.mov(ecx, 0x1000)?;
        a.int(0x31)?;
        a.mov(word_ptr(R + 10), ax)?;
        step(a, 6)?;
        a.mov(ax, 0x0505)?;
        a.mov(esi, dword_ptr(R + 4))?;
        a.mov(ecx, 0x2_0000)?;
        a.xor(edx, edx)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(dword_ptr(R + 12), ebx)?;
        step(a, 7)?;
        a.mov(ax, 0x0502)?;
        a.mov(di, word_ptr(R + 4))?;
        a.mov(si, word_ptr(R + 6))?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0504)?;
        a.mov(ebx, 0x40_0000)?;
        a.mov(ecx, 0x1000)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(dword_ptr(R + 16), ebx)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let (mut cpu, psp) = machine("linear", &[("T.COM", com(&[(0x100, main)]))], "T.COM");
    assert!(run_to_exit(&mut cpu, 200), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", word(&cpu, psp, STEP));
    let dword = |offset: u16| cpu.bus.read_32(psp as usize * 16 + offset as usize);
    assert_eq!(dword(R), 0x40_0000);
    assert_eq!(word(&cpu, psp, R + 8), 0x8012, "the address is taken");
    assert_eq!(word(&cpu, psp, R + 10), 0x8025, "not page-aligned");
    assert_eq!(dword(R + 12), 0x40_0000, "grown where it is");
    assert_eq!(dword(R + 16), 0x40_0000);
}

/// Copy the LDT's descriptor from the GDT, through the selector at
/// `R + 8`, to `at` (DS = the data).
fn copy_ldt_descriptor(a: &mut CodeAssembler, at: u16) -> Result<(), IcedError> {
    a.push(es)?;
    a.mov(es, word_ptr(R + 8))?;
    a.mov(bx, word_ptr(R + 6))?;
    a.and(bx, 0xFFF8)?;
    a.mov(eax, dword_ptr(bx).es())?;
    a.mov(dword_ptr(at), eax)?;
    a.mov(eax, dword_ptr(bx + 4).es())?;
    a.mov(dword_ptr(at + 4), eax)?;
    a.pop(es)
}

#[test]
fn the_ldt_descriptor_covers_the_pages_in_use() {
    // The LDT's descriptor in the GDT, read through a selector over the
    // GDT (SGDT, SLDT), as Ultima VIII's DOSFIX32 reads it: at the start,
    // with 1000 more selectors and after they are freed. Windows 98's DOS
    // box gives limits FFFh, 1FFFh and 1FFFh: its LDT grows a 4 KB page at
    // a time and doesn't shrink.
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        let mut free = a.create_label();
        enter(a, false, fail)?;
        step(a, 4)?;
        a.sgdt(ptr(R))?;
        a.sldt(word_ptr(R + 6))?;
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 8), ax)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x0007)?;
        a.mov(cx, word_ptr(R + 4))?;
        a.mov(dx, word_ptr(R + 2))?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(ax, 0x0008)?;
        a.xor(cx, cx)?;
        a.mov(dx, 0xFFFF)?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 5)?;
        copy_ldt_descriptor(a, R + 0x10)?;
        a.xor(ax, ax)?;
        a.mov(cx, 1000)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(R + 10), ax)?;
        step(a, 6)?;
        copy_ldt_descriptor(a, R + 0x18)?;
        a.mov(bx, word_ptr(R + 10))?;
        a.mov(cx, 1000)?;
        a.set_label(&mut free)?;
        a.push(cx)?;
        a.push(bx)?;
        a.mov(ax, 0x0001)?;
        a.int(0x31)?;
        a.pop(bx)?;
        a.pop(cx)?;
        a.add(bx, 8)?;
        a.loop_(free)?;
        step(a, 7)?;
        copy_ldt_descriptor(a, R + 0x20)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let (mut cpu, psp) = machine("ldtlimit", &[("T.COM", com(&[(0x100, main)]))], "T.COM");
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end (step {})",
        word(&cpu, psp, STEP)
    );
    assert_eq!(
        cpu.errorlevel,
        0x2A,
        "failed at step {}",
        word(&cpu, psp, STEP)
    );
    let limit = |at: u16| {
        let low = word(&cpu, psp, at) as u32;
        let high = cpu.bus.read_8(psp as usize * 16 + at as usize + 6) as u32;
        assert_eq!(high & 0x80, 0, "byte-granular");
        (high & 0x0F) << 16 | low
    };
    assert_eq!(limit(R + 0x10), 0x0FFF, "at the start");
    assert_eq!(limit(R + 0x18), 0x1FFF, "with 1000 more selectors");
    assert_eq!(limit(R + 0x20), 0x1FFF, "after they are freed");
}

/// Set DAC colours 40h and 41h from a buffer the client addresses by
/// selector (INT 10h AX=1012h, as Jazz Jackrabbit's RTM does), read them
/// back into another (1017h), and get the 8x16 font's address (1130h),
/// whose segment becomes a selector.
fn video_program(bits32: bool) -> Vec<u8> {
    const COLORS: u16 = 0x2490;
    const READ_BACK: u16 = 0x24A0;
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        step(a, 4)?;
        a.push(ds)?;
        a.pop(es)?;
        a.mov(ax, 0x1012)?;
        a.mov(bx, 0x40)?;
        a.mov(cx, 2)?;
        a.mov(edx, COLORS as u32)?;
        a.int(0x10)?;
        a.mov(word_ptr(R), dx)?;
        a.mov(ax, 0x1017)?;
        a.mov(bx, 0x40)?;
        a.mov(cx, 2)?;
        a.mov(edx, READ_BACK as u32)?;
        a.int(0x10)?;
        step(a, 5)?;
        a.mov(ax, 0x1130)?;
        a.mov(bh, 6)?;
        a.int(0x10)?;
        a.mov(word_ptr(R + 2), es)?;
        a.mov(word_ptr(R + 4), bp)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let mut image = com(&[(0x100, main)]);
    let at = (COLORS - 0x100) as usize;
    image[at..at + 6].copy_from_slice(&[0x01, 0x02, 0x03, 0x3D, 0x3E, 0x3F]);
    image
}

fn check_video(bits32: bool) {
    let test = if bits32 { "video32" } else { "video16" };
    let (mut cpu, psp) = machine(test, &[("T.COM", video_program(bits32))], "T.COM");
    assert!(run_to_exit(&mut cpu, 200), "the program didn't end (step {})", word(&cpu, psp, STEP));
    let w = |offset: u16| word(&cpu, psp, offset);
    assert_eq!(cpu.errorlevel, 0x2A, "failed at step {}", w(STEP));
    // The DAC had them: the shell has set its mode since.
    let colors = [0x01, 0x02, 0x03, 0x3D, 0x3E, 0x3F];
    let read_back = psp as usize * 16 + 0x24A0;
    assert_eq!(cpu.bus.ram()[read_back..read_back + 6], colors);
    assert_eq!(w(R), 0x2490);
    // ES:BP is a selector and offset for the font.
    assert_eq!(w(R + 2) & 7, 7);
    assert!(!cpu.bus.dpmi.active());
}

#[test]
fn a_16_bit_client_calls_the_video_bios_with_selectors() {
    check_video(false);
}

#[test]
fn a_32_bit_client_calls_the_video_bios_with_selectors() {
    check_video(true);
}

/// Query the VGA state buffer and save it through the DPMI INT 10h bridge.
fn video_state_program(bits32: bool) -> Vec<u8> {
    const BUFFER: u16 = 0x24C0;
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        a.push(ds)?;
        a.pop(es)?;
        a.mov(ax, 0x1C00)?;
        a.mov(cx, 1)?;
        a.int(0x10)?;
        step(a, 20)?;
        a.mov(word_ptr(R), ax)?;
        a.mov(word_ptr(R + 2), bx)?;
        a.mov(bx, BUFFER as u32)?;
        a.mov(ax, 0x1C01)?;
        a.mov(cx, 1)?;
        a.int(0x10)?;
        step(a, 21)?;
        a.mov(word_ptr(R + 4), ax)?;
        a.mov(bx, BUFFER as u32)?;
        a.mov(ax, 0x1C02)?;
        a.mov(cx, 1)?;
        a.int(0x10)?;
        step(a, 22)?;
        a.mov(word_ptr(R + 6), ax)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    com(&[(0x100, main)])
}

fn check_video_state(bits32: bool) {
    let name = if bits32 { "video_state32" } else { "video_state16" };
    let (mut cpu, psp) = machine(name, &[("T.COM", video_state_program(bits32))], "T.COM");
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end (step {})",
        word(&cpu, psp, STEP)
    );
    assert_eq!(
        cpu.errorlevel,
        0x2A,
        "failed at step {}",
        word(&cpu, psp, STEP)
    );
    assert_eq!(word(&cpu, psp, R), 0x1C1C);
    assert_eq!(word(&cpu, psp, R + 2), 2);
    assert_eq!(word(&cpu, psp, R + 4), 0x1C1C);
    assert_eq!(word(&cpu, psp, R + 6), 0x1C1C);
    let buffer = psp as usize * 16 + 0x24C0;
    assert_eq!(cpu.bus.read_16(buffer), 0x20);
    assert_eq!(
        cpu.bus.read_8(buffer + 0x20 + 0x09),
        cpu.bus.vga.misc_output_reg
    );
}

#[test]
fn a_16_bit_client_queries_and_saves_vga_state() {
    check_video_state(false);
}

#[test]
fn a_32_bit_client_queries_and_saves_vga_state() {
    check_video_state(true);
}

/// A client that runs SSE instructions in protected mode, then ends with
/// code 2Ah (1 if it can't become a client).
fn sse_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, true, fail)?;
        a.xorps(xmm0, xmm0)?;
        a.addps(xmm0, xmm0)?;
        a.movmskps(eax, xmm0)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 1)
    });
    com(&[(0x100, main)])
}

/// The mouse event handler of `mouse_program`, real-mode code: it counts
/// its calls and keeps the event mask and the position it was given.
const MOUSE_HANDLER: u16 = 0x1200;
/// The cursor shape and the state buffer of `mouse_selector_program`.
const MOUSE_SHAPE: u16 = 0x2200;
const MOUSE_STATE: u16 = 0x2240;

/// A program that installs a real-mode mouse event handler, as
/// ShadowCaster's does, enters protected mode and waits there with
/// interrupts on for the handler to run, without calling the driver. Its
/// timer handler doesn't chain, so nothing else takes the machine down to
/// real mode meanwhile.
/// Exit code 2Ah once it ran and EBX, ESI and EBP are as they were, EDh if
/// a register changed, EEh if it never ran.
fn mouse_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        let mut wait = a.create_label();
        let mut called = a.create_label();
        let mut changed = a.create_label();
        a.xor(ax, ax)?;
        a.int(0x33)?;
        a.push(cs)?;
        a.pop(es)?;
        a.mov(ax, 0x000C)?;
        a.mov(cx, 0x0001)?;
        a.mov(dx, MOUSE_HANDLER as u32)?;
        a.int(0x33)?;
        enter(a, false, fail)?;
        set_pm_tick_handler(a, fail)?;
        step(a, 4)?;
        a.mov(ebx, 0x1234_5678)?;
        a.mov(esi, 0x9ABC_DEF0u32)?;
        a.mov(ebp, 0x0F1E_2D3C)?;
        a.mov(edi, 5_000_000)?;
        a.sti()?;
        a.set_label(&mut wait)?;
        a.cmp(word_ptr(R), 0)?;
        a.jne(called)?;
        a.dec(edi)?;
        a.jnz(wait)?;
        exit(a, 0xEE)?;
        a.set_label(&mut called)?;
        a.cmp(ebx, 0x1234_5678)?;
        a.jne(changed)?;
        a.cmp(esi, 0x9ABC_DEF0u32 as i32)?;
        a.jne(changed)?;
        a.cmp(ebp, 0x0F1E_2D3C)?;
        a.jne(changed)?;
        exit(a, 0x2A)?;
        a.set_label(&mut changed)?;
        exit(a, 0xED)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEF)
    });
    let handler = asm16(MOUSE_HANDLER, |a| {
        a.inc(word_ptr(R).cs())?;
        a.mov(word_ptr(R + 2).cs(), ax)?;
        a.mov(word_ptr(R + 4).cs(), cx)?;
        a.xor(bx, bx)?;
        a.xor(bp, bp)?;
        a.retf()
    });
    let tick = asm16(TICK_HANDLER, |a| {
        a.push(ax)?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.pop(ax)?;
        a.iret()
    });
    com(&[(0x100, main), (MOUSE_HANDLER, handler), (TICK_HANDLER, tick)])
}

#[test]
fn a_real_mode_mouse_handler_runs_while_the_client_is_in_protected_mode() {
    let (mut cpu, psp) = machine("mouse", &[("T.COM", mouse_program())], "T.COM");
    let mut batches = 0;
    while word(&cpu, psp, STEP) != 4 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        batches += 1;
        assert!(batches < 200, "the program didn't reach protected mode");
    }
    assert!(cpu.pm());
    let x = cpu.bus.mouse.x;
    cpu.bus.mouse.set_position(x + 16, cpu.bus.mouse.y);
    cpu.bus.refresh_irq();
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x2A, "handler calls: {}", word(&cpu, psp, R));
    assert_eq!(word(&cpu, psp, R), 1);
    // The motion event, at the new position.
    assert_eq!(word(&cpu, psp, R + 2), 0x0001);
    assert_eq!(word(&cpu, psp, R + 4) as i32, x + 16);
}

/// A client that gives the mouse driver its pointers by selector, as
/// Metalizer's setup does its event handler: the cursor's shape (INT 33h
/// AX=0009h) and the handler (000Ch). It waits in protected mode for the
/// handler to run, sets it again with AX=0014h, which returns it, saves
/// and restores the driver's state (0016h, 0017h) around another handler,
/// and takes the handler away. It ends with a handler set again. Exit code
/// 2Ah once all of that is done, EEh if the handler never ran.
fn mouse_selector_program(bits32: bool) -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        let mut wait = a.create_label();
        let mut called = a.create_label();
        a.xor(ax, ax)?;
        a.int(0x33)?;
        enter(a, bits32, fail)?;
        a.push(ds)?;
        a.pop(es)?;
        a.mov(ax, 0x0009)?;
        a.mov(bx, 3)?;
        a.mov(cx, 5)?;
        a.mov(edx, MOUSE_SHAPE as u32)?;
        a.int(0x33)?;
        a.push(cs)?;
        a.pop(es)?;
        a.mov(ax, 0x000C)?;
        a.mov(cx, 0x0001)?;
        a.mov(edx, MOUSE_HANDLER as u32)?;
        a.int(0x33)?;
        step(a, 4)?;
        a.mov(edi, 5_000_000)?;
        a.sti()?;
        a.set_label(&mut wait)?;
        a.cmp(word_ptr(R), 0)?;
        a.jne(called)?;
        a.dec(edi)?;
        a.jnz(wait)?;
        exit(a, 0xEE)?;
        a.set_label(&mut called)?;
        // The old handler, in CX and ES:EDX.
        a.mov(ax, 0x0014)?;
        a.mov(cx, 0x0002)?;
        a.mov(edx, MOUSE_HANDLER as u32)?;
        a.int(0x33)?;
        a.mov(word_ptr(R + 0x10), cx)?;
        a.mov(word_ptr(R + 0x12), es)?;
        a.mov(word_ptr(R + 0x14), dx)?;
        // The state, with the mask 2 in its first word.
        a.push(ds)?;
        a.pop(es)?;
        a.mov(ax, 0x0016)?;
        a.mov(edx, MOUSE_STATE as u32)?;
        a.int(0x33)?;
        a.mov(ax, word_ptr(MOUSE_STATE))?;
        a.mov(word_ptr(R + 0x16), ax)?;
        a.mov(word_ptr(MOUSE_STATE), 0x0004)?;
        a.push(es)?;
        a.push(cs)?;
        a.pop(es)?;
        a.mov(ax, 0x000C)?;
        a.mov(cx, 0x0008)?;
        a.mov(edx, MOUSE_HANDLER as u32 + 1)?;
        a.int(0x33)?;
        a.pop(es)?;
        a.mov(ax, 0x0017)?;
        a.mov(edx, MOUSE_STATE as u32)?;
        a.int(0x33)?;
        // No handler any more; the old one's mask is the restored one.
        a.xor(cx, cx)?;
        a.mov(es, cx)?;
        a.xor(edx, edx)?;
        a.mov(ax, 0x0014)?;
        a.int(0x33)?;
        a.mov(word_ptr(R + 0x18), cx)?;
        a.mov(word_ptr(R + 0x1A), es)?;
        a.mov(word_ptr(R + 0x1C), dx)?;
        // A reset leaves the handler's address.
        a.push(cs)?;
        a.pop(es)?;
        a.mov(ax, 0x000C)?;
        a.mov(cx, 0x0008)?;
        a.mov(edx, MOUSE_HANDLER as u32)?;
        a.int(0x33)?;
        a.xor(ax, ax)?;
        a.int(0x33)?;
        a.mov(ax, 0x0014)?;
        a.mov(cx, 0x0008)?;
        a.int(0x33)?;
        a.mov(word_ptr(R + 0x1E), cx)?;
        a.mov(word_ptr(R + 0x20), es)?;
        a.mov(word_ptr(R + 0x22), dx)?;
        step(a, 5)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEF)
    });
    // It finds its data through the client's selector, kept in its code,
    // and keeps the DS and the flags that it got.
    let handler = asm16(MOUSE_HANDLER, |a| {
        a.push(ds)?;
        a.push(ax)?;
        a.mov(ax, word_ptr(DSSEL).cs())?;
        a.mov(ds, ax)?;
        a.pop(ax)?;
        a.inc(word_ptr(R))?;
        a.mov(word_ptr(R + 2), ax)?;
        a.mov(word_ptr(R + 4), cx)?;
        a.pop(word_ptr(R + 6))?;
        a.pushf()?;
        a.pop(word_ptr(R + 8))?;
        a.mov(word_ptr(R + 0xA), ss)?;
        a.mov(ds, word_ptr(R + 6))?;
        a.xor(bx, bx)?;
        a.xor(bp, bp)?;
        if bits32 {
            a.db(&[0x66, 0xCB])
        } else {
            a.retf()
        }
    });
    let mut image = com(&[(0x100, main), (MOUSE_HANDLER, handler)]);
    let at = (MOUSE_SHAPE - 0x100) as usize;
    let shape = (0..64).map(|i| i as u8);
    image[at..at + 64].copy_from_slice(&shape.collect::<Vec<u8>>());
    image
}

fn check_mouse_selectors(bits32: bool) {
    let test = if bits32 { "mouse_sel32" } else { "mouse_sel16" };
    let files = [("T.COM", mouse_selector_program(bits32))];
    let (mut cpu, psp) = machine(test, &files, "T.COM");
    let mut batches = 0;
    while word(&cpu, psp, STEP) != 4 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        batches += 1;
        assert!(batches < 200, "the program didn't reach step 4");
    }
    let shape = cpu.bus.mouse.graphics_cursor.expect("a cursor shape");
    assert_eq!((shape.hot_x, shape.hot_y), (3, 5));
    assert_eq!((shape.screen[0], shape.cursor[15]), (0x0100, 0x3F3E));
    let x = cpu.bus.mouse.x;
    cpu.bus.mouse.set_position(x + 16, cpu.bus.mouse.y);
    cpu.bus.refresh_irq();
    let ended = run_to_exit(&mut cpu, 2000);
    let w = |offset: u16| word(&cpu, psp, offset);
    assert!(ended, "the program didn't end (step {}, {} calls)", w(STEP), w(R));
    assert_eq!(cpu.errorlevel, 0x2A, "{} handler calls", w(R));
    // The motion event, at the new position.
    assert_eq!((w(R), w(R + 2), w(R + 4) as i32), (1, 1, x + 16));
    // The old handler as the client gave it.
    assert_eq!((w(R + 0x10), w(R + 0x12), w(R + 0x14)), (1, w(CSSEL), MOUSE_HANDLER));
    // The state, saved and restored.
    assert_eq!((w(R + 0x16), w(R + 0x18)), (2, 4));
    assert_eq!((w(R + 0x1A), w(R + 0x1C)), (w(CSSEL), MOUSE_HANDLER), "the saved handler");
    assert_eq!((w(R + 0x1E), w(R + 0x20), w(R + 0x22)), (0, w(CSSEL), MOUSE_HANDLER), "a reset");
    // The client's DS, interrupts on, and a stack of the host's.
    assert_eq!((w(R + 6), w(R + 8) & 0x200), (w(DSSEL), 0x200));
    assert_ne!(w(R + 0xA), w(DSSEL));
    // The client ended with a handler, which the driver has no more.
    let m = &cpu.bus.mouse;
    assert_eq!((m.callback_mask, m.callback_cs, m.callback_ip), (0, 0, 0));
}

#[test]
fn a_16_bit_client_calls_the_mouse_driver_with_selectors() {
    check_mouse_selectors(false);
}

#[test]
fn a_32_bit_client_calls_the_mouse_driver_with_selectors() {
    check_mouse_selectors(true);
}

#[test]
fn a_client_runs_sse_on_a_pentium_iii() {
    let (mut cpu, psp) = machine("sse", &[("T.COM", sse_program())], "T.COM");
    cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
    assert!(run_to_exit(&mut cpu, 2000), "the program didn't end (step {})", word(&cpu, psp, STEP));
    assert_eq!(cpu.errorlevel, 0x2A);
}

/// Enter as a 32-bit or 16-bit client and keep the access rights (LAR)
/// of ES, the PSP's selector, at R and of the environment's selector at
/// PSP:2Ch at R+4.
fn psp_selector_program(bits32: bool) -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, bits32, fail)?;
        step(a, 4)?;
        a.mov(ax, es)?;
        a.movzx(ecx, ax)?;
        a.lar(eax, ecx)?;
        a.jnz(fail)?;
        a.mov(dword_ptr(R), eax)?;
        a.movzx(ecx, word_ptr(0x2C).es())?;
        a.lar(eax, ecx)?;
        a.jnz(fail)?;
        a.mov(dword_ptr(R + 4), eax)?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    com(&[(0x100, main)])
}

#[test]
fn a_32_bit_client_gets_big_psp_and_environment_selectors() {
    // Windows 98's DOS box gives a 32-bit client its PSP and environment
    // as big (32-bit) data segments, and a 16-bit client 16-bit ones.
    // DOS/4GW hands a vector back only to callers of its selector's size,
    // and Glide's DOS overlay (Redguard's 3dfx version) finds its PSP
    // through such a vector.
    for (bits32, name) in [(true, "pspsel32"), (false, "pspsel16")] {
        let (mut cpu, psp) = machine(name, &[("T.COM", psp_selector_program(bits32))], "T.COM");
        assert!(
            run_to_exit(&mut cpu, 200),
            "the program didn't end (step {})",
            word(&cpu, psp, STEP)
        );
        assert_eq!(
            cpu.errorlevel,
            0x2A,
            "failed at step {}",
            word(&cpu, psp, STEP)
        );
        let rights = |at: u16| (word(&cpu, psp, at + 2) as u32) << 16 | word(&cpu, psp, at) as u32;
        for (at, what) in [(R, "PSP"), (R + 4, "environment")] {
            let rights = rights(at);
            assert_eq!(rights >> 8 & 0xFE, 0xF2, "the {what} is data at level 3");
            assert_eq!(
                rights & 1 << 22 != 0,
                bits32,
                "the {what}'s B bit, {bits32}"
            );
        }
    }
}

/// Read and write a model-specific register from level 3 with Glide's
/// mark (DEADCAFEh) in EBX, keeping EDX:EAX after the read at R, then
/// read it without the mark, which faults to a #GP handler that ends the
/// program with DDh.
fn glide_msr_program() -> Vec<u8> {
    let main = asm16(0x100, |a| {
        let mut fail = a.create_label();
        enter(a, true, fail)?;
        a.mov(ax, 0x0203)?;
        a.mov(bl, 0x0D)?;
        a.mov(cx, cs)?;
        a.xor(edx, edx)?;
        a.mov(dx, EXC_HANDLER as u32)?;
        a.int(0x31)?;
        a.jc(fail)?;
        step(a, 4)?;
        a.mov(eax, 0x1234_5678u32)?;
        a.mov(edx, 0x9ABC_DEF0u32)?;
        a.mov(ecx, 0x2FFu32)?;
        a.mov(ebx, 0xDEAD_CAFEu32)?;
        a.rdmsr()?;
        a.mov(dword_ptr(R), eax)?;
        a.mov(dword_ptr(R + 4), edx)?;
        step(a, 5)?;
        a.wrmsr()?;
        step(a, 6)?;
        a.xor(ebx, ebx)?;
        a.rdmsr()?;
        exit(a, 0x2A)?;
        a.set_label(&mut fail)?;
        exit(a, 0xEE)
    });
    let exc = asm16(EXC_HANDLER, |a| exit(a, 0xDD));
    com(&[(0x100, main), (EXC_HANDLER, exc)])
}

#[test]
fn the_host_runs_only_glides_marked_msr_accesses() {
    // Glide's DOS overlay reads and writes the MTRRs from level 3 in a
    // Windows DOS box, with DEADCAFEh in EBX for 3dfx's Windows driver to
    // catch the #GP: the read gives 0, the write does nothing, and the
    // program goes on (Redguard's 3dfx version from its launcher). An
    // access without the mark is the client's #GP, as on Windows.
    let (mut cpu, psp) = machine("glidemsr", &[("T.COM", glide_msr_program())], "T.COM");
    cpu.model = rust_dos::cpu::CpuModel::Pentium;
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end (step {})",
        word(&cpu, psp, STEP)
    );
    assert_eq!(
        cpu.errorlevel,
        0xDD,
        "failed at step {}",
        word(&cpu, psp, STEP)
    );
    assert_eq!(word(&cpu, psp, STEP), 6, "the unmarked read's #GP");
    for at in [R, R + 2, R + 4, R + 6] {
        assert_eq!(word(&cpu, psp, at), 0, "EDX:EAX after the read");
    }
}
