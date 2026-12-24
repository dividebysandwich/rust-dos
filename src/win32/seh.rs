//! Structured exceptions: processor faults and RaiseException become an
//! EXCEPTION_RECORD and a CONTEXT on the thread's stack, and the handlers
//! on the `fs:[0]` chain are called one after the other as Windows'
//! dispatcher calls them, until one continues the program at a context
//! or none is left. Then the filter SetUnhandledExceptionFilter set gets
//! its say, and the process ends with a message. RtlUnwind calls the
//! handlers again, unwinding, on the way to a frame. The handlers are the
//! program's code (MSVC's `_except_handler3`, C++'s), called through
//! `call` (see call.rs).
//!
//! As Windows 98's KERNEL32 does (BFF76819h to BFF76854h), each handler
//! is called with a frame of the system's on top of the chain, below the
//! dispatcher's own stack: the next frame, its handler (a nested
//! exception's or a collided unwind's, which KERNEL32 has as
//! NestedExceptionHandler and NestedUnwindHandler), and the frame whose
//! handler runs. `fs:[0]` is that frame while the handler runs, so the
//! handler's own frame is `fs:[0]`'s next, and the frame comes off when
//! the handler returns. Petite's unpacker finds its stack that way: its
//! handler, which doesn't return, takes the frame after `fs:[0]`'s
//! (Grom's CmdLineExt02.dll). An exception raised in a handler reaches
//! the system's frame first, which marks it as nested and goes on to the
//! frames after it; an unwind that reaches the frame of an unwind that
//! runs goes on from where that one got to.
//!
//! A page fault in the part of a thread's stack that is reserved but not
//! committed yet commits it, and the program goes on: stacks grow as on
//! Windows. One on a page of a view of a file reads the page from the
//! file (win32/mapping.rs). A write to a module's resources, which are
//! read-only, makes their page writable and goes through, as on Windows
//! 98 (VirtualQuery says PAGE_READONLY and IsBadWritePtr TRUE, and the
//! write still works). InstallShield's engine changes the bitmaps it
//! loads in place.

use super::call::{self, Call, SEH_FILTER, SEH_HANDLER, SEH_UNWIND};
use super::memory::{PAGE, PAGE_READWRITE, USER, WRITABLE};
use super::{Context, ESP, process};
use crate::bus::Bus;
use crate::cpu::{Cpu, CpuFlags, Seg};
use crate::instructions::fpu::control;

/// Exception codes.
pub const ACCESS_VIOLATION: u32 = 0xC000_0005;
const NONCONTINUABLE_EXCEPTION: u32 = 0xC000_0025;
const INVALID_DISPOSITION: u32 = 0xC000_0026;
const UNWIND: u32 = 0xC000_0027;
const BREAKPOINT: u32 = 0x8000_0003;
const SINGLE_STEP: u32 = 0x8000_0004;
const ARRAY_BOUNDS_EXCEEDED: u32 = 0xC000_008C;
const FLT_DENORMAL_OPERAND: u32 = 0xC000_008D;
const FLT_DIVIDE_BY_ZERO: u32 = 0xC000_008E;
const FLT_INEXACT_RESULT: u32 = 0xC000_008F;
const FLT_INVALID_OPERATION: u32 = 0xC000_0090;
const FLT_OVERFLOW: u32 = 0xC000_0091;
const FLT_STACK_CHECK: u32 = 0xC000_0092;
const FLT_UNDERFLOW: u32 = 0xC000_0093;
const INT_DIVIDE_BY_ZERO: u32 = 0xC000_0094;
const INT_OVERFLOW: u32 = 0xC000_0095;
const PRIV_INSTRUCTION: u32 = 0xC000_0096;
const ILLEGAL_INSTRUCTION: u32 = 0xC000_001D;
const STACK_OVERFLOW: u32 = 0xC000_00FD;

/// EXCEPTION_RECORD's flags.
const NONCONTINUABLE: u32 = 1;
const UNWINDING: u32 = 2;
const EXIT_UNWIND: u32 = 4;
/// Set while the dispatcher calls the handlers between a nested
/// exception and the frame whose handler it was raised in.
const NESTED_CALL: u32 = 0x10;

/// What handlers return.
const CONTINUE_EXECUTION: u32 = 0;
const CONTINUE_SEARCH: u32 = 1;
const NESTED_EXCEPTION: u32 = 2;
const COLLIDED_UNWIND: u32 = 3;
/// What filters return.
const FILTER_EXECUTE_HANDLER: u32 = 1;
const FILTER_CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;
/// The exit code of a process an unhandled exception ends, on Windows 98
/// whatever the exception was, and with no stack to raise it on too.
const UNHANDLED_EXIT_CODE: u32 = 0xFFFF_FFFF;

/// CONTEXT without the extended registers, as Windows 98's headers have
/// it.
pub const CONTEXT_BASE_SIZE: u32 = 0xCC;
/// CONTEXT's size, its flags (CONTEXT_i386 with the control, integer,
/// segment and floating-point parts) and its fields' offsets.
const CONTEXT_SIZE: u32 = 0x2CC;
pub const CONTEXT_FULL: u32 = 0x1_000F;
const CONTEXT_CONTROL: u32 = 0x1;
const CONTEXT_INTEGER: u32 = 0x2;
const CONTEXT_SEGMENTS: u32 = 0x4;
const CONTEXT_FLOATING_POINT: u32 = 0x8;
pub(crate) const CONTEXT_DEBUG_REGISTERS: u32 = 0x10;
/// Dr0-Dr3, Dr6 and Dr7, in this order.
const CTX_DR0: u32 = 0x04;
const CTX_FLOAT: u32 = 0x1C;
const CTX_GS: u32 = 0x8C;
const CTX_EDI: u32 = 0x9C;
const CTX_EBP: u32 = 0xB4;
/// EXCEPTION_RECORD's size: room for 15 parameters.
const RECORD_SIZE: u32 = 0x50;
const MAX_PARAMETERS: u32 = 15;
/// Below the record on the stack: EXCEPTION_POINTERS and the dispatcher
/// context handlers get.
const BELOW_RECORD: u32 = 16;
/// The system's frame around a handler: the next frame, the handler and
/// the frame whose handler runs.
const GUARD_SIZE: u32 = 12;
const GUARD_ESTABLISHER: u32 = 8;

/// The TIB's first field: the exception handler chain.
const TIB_EXCEPTION_LIST: u32 = 0x00;
const TIB_STACK_LIMIT: u32 = 0x08;
const END_OF_CHAIN: u32 = 0xFFFF_FFFF;

/// A thread's debug registers as a CONTEXT has them: DR0-DR3, DR6, DR7.
pub type DebugRegs = [u32; 6];

/// The processor's debug registers, as a CONTEXT has them.
pub fn debug_registers(cpu: &Cpu) -> DebugRegs {
    let dr = &cpu.dr;
    [dr[0], dr[1], dr[2], dr[3], dr[6], dr[7]]
}

/// The bits of DR7 a context sets: the breakpoints' enable, R/W and LEN
/// bits. GD and the reserved bits aren't a program's to set.
const DR7_SETTABLE: u32 = 0xFFFF_00FF;

/// The debug registers `regs` a context sets, with only the bits of DR7
/// a program may set.
pub fn settable(regs: &DebugRegs) -> DebugRegs {
    let mut regs = *regs;
    regs[5] &= DR7_SETTABLE;
    regs
}

/// Load the debug registers `regs`.
pub fn set_debug_registers(cpu: &mut Cpu, regs: &DebugRegs) {
    let regs = settable(regs);
    cpu.dr[..4].copy_from_slice(&regs[..4]);
    cpu.dr[6] = regs[4];
    cpu.dr[7] = regs[5];
}

/// Write the context `ctx`, the FPU's state `fpu` and the debug registers
/// `dr` as a CONTEXT at `at`, with the flags `flags`: the parts they name,
/// and 0 in the rest of CONTEXT_SIZE bytes.
pub fn write_context(
    cpu: &mut Cpu,
    at: u32,
    ctx: &Context,
    fpu: &[u8; 108],
    dr: &DebugRegs,
    flags: u32,
) {
    cpu.bus.guest_fill(at, CONTEXT_SIZE as usize, 0);
    cpu.bus.guest_write_32(at, flags);
    write_context_parts(cpu, at, ctx, fpu, dr, flags);
}

/// Write the parts of the CONTEXT at `at` that `flags` names, from the
/// context `ctx`, the FPU's state `fpu` and the debug registers `dr`, and
/// leave the rest of it as it was.
pub fn write_context_parts(
    cpu: &mut Cpu,
    at: u32,
    ctx: &Context,
    fpu: &[u8; 108],
    dr: &DebugRegs,
    flags: u32,
) {
    let s = |seg: Seg| ctx.seg[seg as usize] as u32;
    let g = |i: usize| ctx.gpr[i];
    let words = |cpu: &mut Cpu, from: u32, words: &[u32]| {
        for (i, &word) in words.iter().enumerate() {
            cpu.bus.guest_write_32(at + from + 4 * i as u32, word);
        }
    };
    if flags & CONTEXT_DEBUG_REGISTERS != 0 {
        words(cpu, CTX_DR0, dr);
    }
    if flags & CONTEXT_FLOATING_POINT != 0 {
        cpu.bus.guest_write_bytes(at + CTX_FLOAT, fpu);
        words(cpu, CTX_FLOAT + 108, &[0]);
    }
    if flags & CONTEXT_SEGMENTS != 0 {
        let segments = [s(Seg::GS), s(Seg::FS), s(Seg::ES), s(Seg::DS)];
        words(cpu, CTX_GS, &segments);
    }
    if flags & CONTEXT_INTEGER != 0 {
        words(cpu, CTX_EDI, &[g(7), g(6), g(3), g(2), g(1), g(0)]);
    }
    if flags & CONTEXT_CONTROL != 0 {
        let control = [g(5), ctx.eip, s(Seg::CS), ctx.eflags, g(ESP), s(Seg::SS)];
        words(cpu, CTX_EBP, &control);
    }
}

/// Change `ctx`, `fpu` and the debug registers `dr` to the parts the
/// CONTEXT at `at` has by its flags.
pub fn read_context(
    cpu: &mut Cpu,
    at: u32,
    ctx: &mut Context,
    fpu: &mut [u8; 108],
    dr: &mut DebugRegs,
) {
    let flags = cpu.bus.guest_read_32(at);
    let word = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
    if flags & CONTEXT_DEBUG_REGISTERS != 0 {
        for (i, reg) in dr.iter_mut().enumerate() {
            *reg = word(cpu, CTX_DR0 + 4 * i as u32);
        }
    }
    if flags & CONTEXT_SEGMENTS != 0 {
        for (i, seg) in [Seg::GS, Seg::FS, Seg::ES, Seg::DS].into_iter().enumerate() {
            ctx.seg[seg as usize] = word(cpu, CTX_GS + 4 * i as u32) as u16;
        }
    }
    if flags & CONTEXT_INTEGER != 0 {
        for (i, reg) in [7, 6, 3, 2, 1, 0].into_iter().enumerate() {
            ctx.gpr[reg] = word(cpu, CTX_EDI + 4 * i as u32);
        }
    }
    if flags & CONTEXT_CONTROL != 0 {
        ctx.gpr[5] = word(cpu, CTX_EBP);
        ctx.eip = word(cpu, CTX_EBP + 4);
        ctx.seg[Seg::CS as usize] = word(cpu, CTX_EBP + 8) as u16;
        ctx.eflags = word(cpu, CTX_EBP + 12);
        ctx.gpr[ESP] = word(cpu, CTX_EBP + 16);
        ctx.seg[Seg::SS as usize] = word(cpu, CTX_EBP + 20) as u16;
    }
    if flags & CONTEXT_FLOATING_POINT != 0 {
        cpu.bus.guest_read_bytes(at + CTX_FLOAT, fpu);
    }
}

/// Whether the `len` bytes at `lin` have pages behind them, looked up
/// without recording a page fault. A page in the page file counts: the
/// accesses there bring it in.
fn present(cpu: &Cpu, lin: u32, len: u32) -> bool {
    let process = super::running(cpu).expect("a Win32 process");
    let last = lin.wrapping_add(len.saturating_sub(1));
    last >= lin
        && (lin & !(PAGE - 1)..=last)
            .step_by(PAGE as usize)
            .all(|page| process.memory.reachable(&cpu.bus, page))
}

/// The running thread's TIB and stack limit, if `address` is in its
/// stack, below what is committed of it and above its floor, where a page
/// fault grows the stack (`grow_stack`).
fn stack_to_grow(bus: &Bus, address: u32) -> Option<(u32, u32)> {
    let process = bus.win32.processes.get(bus.win32.running)?;
    let thread = process.current_thread()?;
    let (bottom, tib) = (thread.stack_bottom(), thread.tib);
    let limit = process.memory.read_32(bus, tib + TIB_STACK_LIMIT)?;
    // A created fiber's first committed page guards the stack while
    // there is room to grow. FS:[8] includes that page.
    let guard = *thread.fiber_stack && limit > bottom;
    let end = if guard {
        limit.checked_add(PAGE)?
    } else {
        limit
    };
    (bottom..end).contains(&address).then_some((tib, limit))
}

/// Whether a page fault at `address`, in the page tables at `cr3`, is one
/// in the running thread's stack that the system's handler takes by
/// growing the stack. A service's access there (`Bus::guest_physical`)
/// runs again after it, as the program's own access would.
pub(crate) fn grows_stack(bus: &Bus, cr3: u32, address: u32) -> bool {
    let running = bus.win32.processes.get(bus.win32.running);
    running.is_some_and(|p| cr3 != 0 && p.memory.cr3 == cr3)
        && stack_to_grow(bus, address).is_some()
}

/// A page fault at `address` in the running thread's stack, below what is
/// committed of it and above its floor: commit down to there. Whether it
/// was one.
fn grow_stack(cpu: &mut Cpu, address: u32) -> bool {
    let Some((tib, limit)) = stack_to_grow(&cpu.bus, address) else {
        return false;
    };
    let from = address & !(PAGE - 1);
    let grown = super::with_process(cpu, |p, bus| {
        let thread = p.current_thread()?;
        let bottom = thread.stack_bottom();
        if *thread.fiber_stack && limit > bottom {
            let new = (from - PAGE).max(bottom);
            p.memory.commit(bus, new, limit - new, USER | WRITABLE)?;
            p.memory.set_protection(bus, limit, PAGE_READWRITE);
            if new > bottom {
                p.memory.set_protection(bus, new, super::memory::PAGE_NOACCESS);
            }
            return p.memory.write_32(bus, tib + TIB_STACK_LIMIT, new);
        }
        p.memory.commit(bus, from, limit - from, USER | WRITABLE)?;
        p.memory.write_32(bus, tib + TIB_STACK_LIMIT, from)
    });
    grown.is_some()
}

/// A write fault at `address` in the resources of one of the running
/// process's modules: make the page writable. Whether it was one.
fn write_resource(cpu: &mut Cpu, address: u32) -> bool {
    let Some(process) = super::running(cpu) else {
        return false;
    };
    let in_resources = process
        .modules
        .iter()
        .filter(|m| (m.base..m.base.saturating_add(m.size)).contains(&address))
        .any(|m| {
            let peek = |at: u32| super::loader::peek_32(&cpu.bus, &process.memory, at);
            // The optional header's resource directory (the third).
            let directory = peek(m.base + 0x3C).and_then(|pe| {
                let at = m.base.wrapping_add(pe).wrapping_add(24 + 96 + 2 * 8);
                Some((peek(at)?, peek(at + 4)?))
            });
            directory.is_some_and(|(rva, size)| {
                let start = m.base.wrapping_add(rva);
                rva != 0 && (start..start.saturating_add(size)).contains(&address)
            })
        });
    let page = address & !(PAGE - 1);
    let made = in_resources
        && super::with_process(cpu, |p, bus| {
            p.memory.set_protection(bus, page, PAGE_READWRITE)
        });
    if made {
        cpu.tlb.flush_page(page);
    }
    made
}

/// The code and parameters of the exception a fault (`vector`, with the
/// error code `error`, of the instruction at `eip`) is, and what it says
/// in a message.
fn fault_exception(
    cpu: &Cpu,
    vector: u8,
    error: Option<u32>,
    eip: u32,
) -> (u32, Vec<u32>, String) {
    let name = match vector {
        0 => "divide error",
        1 => "debug exception",
        3 => "breakpoint",
        4 => "overflow",
        5 => "bound range exceeded",
        6 => "invalid opcode",
        7 => "coprocessor not available",
        8 => "double fault",
        12 => "stack fault",
        13 => "general protection fault",
        14 => "page fault",
        16 => "floating-point error",
        17 => "alignment check",
        19 => "SIMD floating-point exception",
        _ => "exception",
    };
    let mut what = format!("{} (exception {:02X}h", name, vector);
    if let Some(error) = error {
        what += &format!(", error {:X}", error);
    }
    if vector == 14 {
        what += &format!(", address {:08X}", cpu.cr2);
    }
    what += ")";
    let (code, params) = match vector {
        0 => (INT_DIVIDE_BY_ZERO, vec![]),
        1 => (SINGLE_STEP, vec![]),
        // One parameter, as Windows 98 and NT give it.
        3 => (BREAKPOINT, vec![0]),
        4 => (INT_OVERFLOW, vec![]),
        5 => (ARRAY_BOUNDS_EXCEEDED, vec![]),
        6 if !missing_privileged(cpu, eip) => (ILLEGAL_INSTRUCTION, vec![]),
        // Writing, as the error code's bit 1 says, and where.
        14 => (ACCESS_VIOLATION, vec![error.unwrap_or(0) >> 1 & 1, cpu.cr2]),
        13 if error.unwrap_or(0) == 0 && privileged(cpu, eip) => (PRIV_INSTRUCTION, vec![]),
        16 => (fpu_exception(cpu), vec![]),
        _ => (ACCESS_VIOLATION, vec![0, 0xFFFF_FFFF]),
    };
    (code, params, what)
}

/// The `len` bytes of the program's code at `eip`, read through its page
/// tables without a page fault: None where a page isn't there. A fault's
/// instruction is at its context's EIP: the CPU's own EIP is the trap's
/// in the ROM by then.
fn code_at(cpu: &Cpu, eip: u32, len: usize) -> Option<Vec<u8>> {
    let process = super::running(cpu)?;
    super::loader::peek(&cpu.bus, &process.memory, eip, len)
}

/// Whether the instruction at `eip`, which gave #UD, is one only the
/// system may run that the processor here doesn't have: RDPMC, where the
/// model has it, and the moves of test registers. Windows 98 raises an
/// access violation for them (fixtures/probe-ring3-privileged).
fn missing_privileged(cpu: &Cpu, eip: u32) -> bool {
    match code_at(cpu, eip, 2).as_deref() {
        Some([0x0F, 0x24 | 0x26]) => true,
        Some([0x0F, 0x33]) => cpu.model.has_rdpmc(),
        _ => false,
    }
}

/// Whether the instruction at `eip`, which faulted, is one that raises
/// "privileged instruction": IN, OUT and their string forms, for a port
/// that the program may not use.
fn privileged(cpu: &Cpu, eip: u32) -> bool {
    matches!(
        code_at(cpu, eip, 1).as_deref(),
        Some([0xE4..=0xE7 | 0xEC..=0xEF | 0x6C..=0x6F])
    )
}

/// The exception code of an FPU error, from the status word's flags.
fn fpu_exception(cpu: &Cpu) -> u32 {
    let sw = cpu.get_fpu_flags().bits();
    let unmasked = sw & !cpu.fpu_control & 0x3F;
    match unmasked {
        _ if unmasked & 0x01 != 0 && sw & 0x40 != 0 => FLT_STACK_CHECK,
        _ if unmasked & 0x01 != 0 => FLT_INVALID_OPERATION,
        _ if unmasked & 0x04 != 0 => FLT_DIVIDE_BY_ZERO,
        _ if unmasked & 0x02 != 0 => FLT_DENORMAL_OPERAND,
        _ if unmasked & 0x08 != 0 => FLT_OVERFLOW,
        _ if unmasked & 0x10 != 0 => FLT_UNDERFLOW,
        _ => FLT_INEXACT_RESULT,
    }
}

/// INT 68h is WDEB386's interface, which programs call to find the
/// debugger: with it loaded, AH=43h answers F386h. Its gate is the
/// system's, so a program's INT 68h is a #GP whose error code names the
/// gate (vector 68h, bit 1 for the IDT). Windows 98's VMM takes that #GP
/// and passes the interrupt on to the system VM, where nothing answers
/// without the debugger, and the program goes on after the INT with its
/// registers as they were. SafeDisc 1's loader (Omikron's RUNTIME.EXE)
/// calls it with AX=4300h and takes AX still 4300h for "no debugger";
/// its handlers don't take the fault.
const DEBUGGER_INT_ERROR: u32 = 0x68 << 3 | 2;

/// Whether the instruction at `eip` is INT 68h.
fn is_debugger_int(cpu: &Cpu, eip: u32) -> bool {
    code_at(cpu, eip, 2).as_deref() == Some(&[0xCD, 0x68])
}

/// Pass over the instruction that `code` starts with, if it is one that
/// only the system may run and that Windows 98 passes over in a program
/// (fixtures/probe-ring3-privileged): its length, or None for another. The
/// program runs at level 3 with IOPL 0, so each is a #GP, which the VMM
/// takes, and the program goes on after the instruction with no exception:
///
/// - CLI and STI, which it simulates on the system VM's virtual interrupt
///   flag. SafeDisc 2.30's Windows 9x path (Anachronox) brackets its
///   writes to the IDT with them, and fails its checks when they raise an
///   exception. The virtual flag isn't kept here: hardware interrupts
///   reach the program's process, or a task, as before.
/// - Moves to and from the control registers, INVD and HLT. None does
///   anything: a read leaves the program's register `gpr` as it was, and
///   a write the control register. Tomb Raider: The Lost Artifact sets a
///   bit of CR4 so.
/// - CLTS, which clears CR0's TS. That isn't set here.
/// - Moves to and from the debug registers. DR0 to DR3 give what any
///   thread wrote to them (`Win32::written_dr`), and no thread's context
///   has it. The others leave both registers as they were, so a write to
///   DR7 turns no breakpoint on.
///
/// The others (WBINVD, INVLPG, RDMSR, WRMSR, RDPMC, LGDT, LIDT, LLDT, LTR,
/// LMSW) fault there too.
pub(crate) fn pass_over(cpu: &mut Cpu, code: &[u8], gpr: &mut [u32; 8]) -> Option<u32> {
    // Operand and address size, segment and REP.
    let is_prefix = |b: &&u8| {
        matches!(b, 0x26 | 0x2E | 0x36 | 0x3E | 0x64..=0x67 | 0xF2 | 0xF3)
    };
    let prefixes = code.iter().take_while(is_prefix).count();
    let len = match code[prefixes..] {
        [0xFA | 0xFB | 0xF4, ..] => 1,
        [0x0F, 0x06 | 0x08, ..] => 2,
        // The ModRM byte always names registers, whatever its mod says.
        [0x0F, 0x20 | 0x22, _, ..] => 3,
        [0x0F, op @ (0x21 | 0x23), modrm, ..] => {
            let debug = cpu.bus.win32.written_dr.get_mut(modrm as usize >> 3 & 7);
            let general = &mut gpr[modrm as usize & 7];
            match debug {
                Some(debug) if op == 0x21 => *general = *debug,
                Some(debug) => *debug = *general,
                None => {}
            }
            3
        }
        _ => return None,
    };
    Some(prefixes as u32 + len)
}

/// The longest instruction the processor takes.
pub(crate) const LONGEST: usize = 15;

/// Go on after the instruction of `ctx` whose fault `vector`, with the
/// error code `error`, Windows 98's VMM takes without an exception for the
/// program: INT 68h (`is_debugger_int`) or one that it passes over
/// (`pass_over`), whose fault is #UD (6) if it names a control register
/// that the processor doesn't have, such as CR1. False for any other.
fn simulated(cpu: &mut Cpu, vector: u8, error: Option<u32>, ctx: &mut Context) -> bool {
    let eip = ctx.eip;
    let len = match (vector, error) {
        (13, Some(DEBUGGER_INT_ERROR)) if is_debugger_int(cpu, eip) => Some(2),
        (13, Some(0)) | (6, _) => {
            // Up to the end of its page, if the next isn't there.
            let here = LONGEST.min(0x1000 - (eip as usize & 0xFFF));
            let code = code_at(cpu, eip, LONGEST).or_else(|| code_at(cpu, eip, here));
            code.and_then(|code| pass_over(cpu, &code, &mut ctx.gpr))
        }
        _ => None,
    };
    if let Some(len) = len {
        ctx.eip = eip.wrapping_add(len);
    }
    len.is_some()
}

/// The hash `memory::retry` tells the faults of one instruction apart by:
/// the page tables and the registers it faulted with, which the
/// instruction, or a service, has again each time it runs again from its
/// start. Not the flags, whose RF a fault may set.
fn retry_key(cr3: u32, ctx: &Context) -> u64 {
    let words = ctx.gpr.iter().copied().chain([cr3, ctx.eip]);
    let words = words.chain(ctx.seg.iter().map(|&s| s as u32));
    words.fold(0xCBF2_9CE4_8422_2325, |hash: u64, word| {
        (hash ^ word as u64).wrapping_mul(0x100_0000_01B3)
    })
}

/// A page fault at `lin` in the running process, of the instruction that
/// faulted in `ctx`: if the page is in the page file, give it its
/// physical page, and keep it in the pool while that instruction faults
/// (`memory::retry`). Whether it was one and has it now.
pub(crate) fn page_in(cpu: &mut Cpu, lin: u32, ctx: &Context) -> bool {
    use super::memory::PageIn;
    super::memory::retry(&mut cpu.bus, retry_key(cpu.cr3, ctx));
    // Pages not used lately make room first, a batch at a time.
    if super::memory::is_paged_at(&cpu.bus, cpu.cr3, lin) && super::mapping::make_room(&mut cpu.bus)
    {
        cpu.bus.win32.tlb_stale = true;
    }
    let mut result = super::memory::page_in(&mut cpu.bus, cpu.cr3, lin);
    // With no page of a program's own memory to send to the page file,
    // pages of views of files make room, as they do for a view's page
    // (`mapping::fault_in`): those not used lately first.
    if result == PageIn::Full
        && (super::mapping::sweep(&mut cpu.bus) || super::mapping::evict(&mut cpu.bus, true))
    {
        cpu.bus.win32.tlb_stale = true;
        result = super::memory::page_in(&mut cpu.bus, cpu.cr3, lin);
    }
    let done = result == PageIn::Done;
    if done {
        super::memory::hold(&mut cpu.bus, cpu.cr3, lin);
    } else if result == PageIn::Full {
        super::memory::out_of_memory(&mut cpu.bus, lin);
    }
    if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
        cpu.tlb.flush();
    } else if done {
        cpu.tlb.flush_page(lin);
    }
    done
}

/// A fault in the program, at `ctx`: an exception for its handlers.
pub fn fault(cpu: &mut Cpu, vector: u8, error: Option<u32>, mut ctx: Context) {
    if vector == 14 && process(cpu).current.is_some() && grow_stack(cpu, cpu.cr2) {
        super::system::enter_user(cpu, &ctx);
        return;
    }
    // A page that isn't there (error code bit 0 clear) of the program's
    // memory in the page file, given its physical page now.
    if vector == 14 && error.is_some_and(|e| e & 1 == 0) && page_in(cpu, cpu.cr2, &ctx) {
        super::system::enter_user(cpu, &ctx);
        return;
    }
    // One of a view of a file, read from the file now, and held as
    // `page_in` holds a page (it told `memory::retry` of the instruction).
    if vector == 14 && error.is_some_and(|e| e & 1 == 0) && super::mapping::fault_in(cpu, cpu.cr2) {
        super::memory::hold(&mut cpu.bus, cpu.cr3, cpu.cr2);
        // A CD drive's time for the page (`cd_speed`) isn't waited for
        // (#3729). Dropped now, with the drive done by now, it doesn't put
        // off where the drive's next read starts (`Bus::drop_cd_time`).
        cpu.bus.drop_cd_time();
        super::system::enter_user(cpu, &ctx);
        return;
    }
    // A write (error code bit 1) to a page that is there (bit 0).
    if vector == 14 && error.is_some_and(|e| e & 3 == 3) && write_resource(cpu, cpu.cr2) {
        super::system::enter_user(cpu, &ctx);
        return;
    }
    // A selector of the Win16 process's LDT (bit 2 of the error code), an
    // entry of Windows 9x's one LDT, given to the process now.
    if vector == 13
        && let Some(e) = error.filter(|e| e & 7 == 4)
        && crate::win16::flat::share_selector(cpu, e as u16)
    {
        super::system::enter_user(cpu, &ctx);
        return;
    }
    if simulated(cpu, vector, error, &mut ctx) {
        super::system::enter_user(cpu, &ctx);
        return;
    }
    let (code, params, what) = fault_exception(cpu, vector, error, ctx.eip);
    // The context of a debug exception has TF clear, so that a handler
    // that continues goes on running. To step on, it sets TF there. Any
    // other exception's context keeps the TF the program had.
    if vector == 1 {
        ctx.eflags &= !CpuFlags::TF.bits();
    }
    let code = if vector == 14 && in_stack_reserve(cpu, cpu.cr2) {
        STACK_OVERFLOW
    } else {
        code
    };
    let Some(thread) = process(cpu).current_thread_mut() else {
        super::fatal_with(cpu, &what, Some(&ctx), UNHANDLED_EXIT_CODE);
        return;
    };
    thread.fault = what;
    let fpu = control::save_image(cpu);
    raise(cpu, ctx, &fpu, code, 0, ctx.eip, &params);
}

/// Whether `address` is in the running thread's stack reserve, its floor
/// included: a stack that runs past what it may grow to faults there
/// first, and the page below the reservation is another region's.
fn in_stack_reserve(cpu: &mut Cpu, address: u32) -> bool {
    process(cpu)
        .current_thread()
        .is_some_and(|t| (t.stack.0..t.stack.1).contains(&address))
}

/// Raise the exception `code` in the running thread, at the context
/// `ctx`: its record and context on the thread's stack below ctx's ESP,
/// and its handlers called.
pub fn raise(
    cpu: &mut Cpu,
    ctx: Context,
    fpu: &[u8; 108],
    code: u32,
    flags: u32,
    address: u32,
    params: &[u32],
) {
    raise_record(cpu, ctx, fpu, [code, flags, 0, address], params);
}

/// Raise an exception as `raise` does, whose record starts with the
/// words `head`: the code, the flags, the record of the exception it was
/// raised for (0 for none) and the address. The record is written whole
/// before the first handler is called, since the process may end there.
fn raise_record(cpu: &mut Cpu, ctx: Context, fpu: &[u8; 108], head: [u32; 4], params: &[u32]) {
    let ctx_at = (ctx.gpr[ESP].wrapping_sub(CONTEXT_SIZE)) & !3;
    let record = ctx_at.wrapping_sub(RECORD_SIZE);
    let esp = record.wrapping_sub(BELOW_RECORD);
    if !present(cpu, esp, ctx.gpr[ESP].wrapping_sub(esp)) {
        let what = std::mem::take(&mut process(cpu).current_thread_mut().unwrap().fault);
        super::fatal_with(
            cpu,
            &format!("{}, and its stack is gone", describe(head[0], &what)),
            Some(&ctx),
            UNHANDLED_EXIT_CODE,
        );
        return;
    }
    // The handlers run with TF clear, whatever the context says: else
    // each of their instructions would raise another exception. DF is
    // clear too, as Windows 98 has it, and the context keeps both. RF is
    // clear, as entering an interrupt handler leaves it, so a breakpoint
    // on the handler's first instruction isn't skipped.
    let mut here = ctx;
    here.gpr[ESP] = esp;
    here.eflags &= !(CpuFlags::TF | CpuFlags::DF | CpuFlags::RF).bits();
    super::system::enter_user(cpu, &here);
    let context_flags = CONTEXT_FULL | CONTEXT_DEBUG_REGISTERS;
    let dr = debug_registers(cpu);
    write_context(cpu, ctx_at, &ctx, fpu, &dr, context_flags);
    write_record(cpu, record, head, params);
    let frame = handlers(cpu);
    dispatch(cpu, record, ctx_at, frame, 0);
}

/// Write an EXCEPTION_RECORD at `at`, which starts with the words `head`
/// (the code, the flags, the inner record and the address).
fn write_record(cpu: &mut Cpu, at: u32, head: [u32; 4], params: &[u32]) {
    cpu.bus.guest_fill(at, RECORD_SIZE as usize, 0);
    let n = (params.len() as u32).min(MAX_PARAMETERS);
    for (i, word) in head.into_iter().chain([n]).enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, word);
    }
    for (i, &param) in params.iter().take(n as usize).enumerate() {
        cpu.bus.guest_write_32(at + 20 + 4 * i as u32, param);
    }
}

/// The running thread's first exception handler frame (`fs:[0]`).
pub fn handlers(cpu: &mut Cpu) -> u32 {
    let tib = process(cpu).tib;
    cpu.bus.guest_read_32(tib + TIB_EXCEPTION_LIST)
}

pub fn set_handlers(cpu: &mut Cpu, frame: u32) {
    let tib = process(cpu).tib;
    cpu.bus.guest_write_32(tib + TIB_EXCEPTION_LIST, frame);
}

/// Call the handler of the frame `frame` for the exception whose record
/// and context are at `record` and `ctx_at`, or with none left, the
/// unhandled exception filter. `nested` is the frame whose handler a
/// nested exception was raised in, until the search has passed it, or 0.
fn dispatch(cpu: &mut Cpu, record: u32, ctx_at: u32, frame: u32, nested: u32) {
    if frame == END_OF_CHAIN || frame == 0 || !present(cpu, frame, 8) {
        unhandled(cpu, record, ctx_at);
        return;
    }
    let handler = cpu.bus.guest_read_32(frame + 4);
    let dispatcher = record - 12;
    let resume = call::here(cpu);
    if !push_guard(cpu, "NestedExceptionHandler", frame)
        || !call::call(
            cpu,
            handler,
            &[record, frame, ctx_at, dispatcher],
            SEH_HANDLER,
            resume,
            vec![record, ctx_at, frame, nested],
        )
    {
        let what = "an exception, and its stack is gone";
        super::fatal_with(cpu, what, None, UNHANDLED_EXIT_CODE);
    }
}

/// Put the system's frame for a call of the handler of `frame` on the
/// chain, below the stack, with the handler of KERNEL32's called
/// `handler`. False, with nothing changed, if the stack isn't there.
fn push_guard(cpu: &mut Cpu, handler: &str, frame: u32) -> bool {
    let at = cpu.esp().wrapping_sub(GUARD_SIZE);
    if !cpu.bus.guest_probe(at, GUARD_SIZE as usize, true) {
        return false;
    }
    let next = handlers(cpu);
    let handler = super::kernel32::address_of(cpu, handler);
    cpu.bus.guest_write_32(at, next);
    cpu.bus.guest_write_32(at + 4, handler);
    cpu.bus.guest_write_32(at + GUARD_ESTABLISHER, frame);
    cpu.set_esp(at);
    set_handlers(cpu, at);
    true
}

/// Take the system's frame at `at` off the chain, as KERNEL32 pops it
/// when the handler returns: `fs:[0]` becomes the next frame it holds,
/// whatever the handler did to the chain, and the stack is above it.
fn pop_guard(cpu: &mut Cpu, at: u32) {
    let next = cpu.bus.guest_read_32(at);
    set_handlers(cpu, next);
    cpu.set_esp(at.wrapping_add(GUARD_SIZE));
}

/// NestedExceptionHandler(record, frame, context, dispatcher): the
/// handler of the system's frame around an exception handler, which an
/// exception raised in that handler reaches first. Unwinding, it lets
/// the frame go (ExceptionContinueSearch); otherwise it gives the
/// dispatcher the frame whose handler runs, and the exception is nested
/// (ExceptionNestedException). Windows 98's is at BFF76855h.
pub fn nested_exception_handler(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guard_handler(cpu, args, false, NESTED_EXCEPTION)
}

/// NestedUnwindHandler(record, frame, context, dispatcher): the handler
/// of the system's frame around a handler RtlUnwind calls. An unwind
/// that reaches it collided with that one: it gives the frame that one
/// was unwinding (ExceptionCollidedUnwind). An exception it lets go.
/// Windows 98's is at BFF7687Ah.
pub fn nested_unwind_handler(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guard_handler(cpu, args, true, COLLIDED_UNWIND)
}

/// What the handler of a system's frame does: when the record's
/// unwinding flags say `unwinding` is how it was reached, it puts the
/// frame whose handler runs in the dispatcher's word and returns
/// `answer`; otherwise ExceptionContinueSearch.
fn guard_handler(cpu: &mut Cpu, args: &[u32], unwinding: bool, answer: u32) -> Option<u32> {
    let &[record, frame, _, dispatcher] = args else {
        unreachable!()
    };
    let flags = cpu.bus.guest_read_32(record + 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if (flags & (UNWINDING | EXIT_UNWIND) != 0) != unwinding {
        return Some(CONTINUE_SEARCH);
    }
    let establisher = cpu.bus.guest_read_32(frame + GUARD_ESTABLISHER);
    cpu.bus.guest_write_32(dispatcher, establisher);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(answer)
}

/// A handler returned: the program goes on at the context, or the next
/// handler is called. As Windows 98's dispatcher does (BFF87FE9h), a
/// nested exception marks the record as nested until the search passes
/// the frame it was raised in, and an answer that isn't one raises
/// STATUS_INVALID_DISPOSITION.
pub fn handler_returned(cpu: &mut Cpu, value: u32, call: Call) {
    let (record, ctx_at, frame, mut nested) = match *call.data.as_slice() {
        [record, ctx_at, frame, nested] => {
            pop_guard(cpu, call.esp);
            (record, ctx_at, frame, nested)
        }
        // A state saved while a handler ran without the system's frame.
        [record, ctx_at, frame] => (record, ctx_at, frame, 0),
        _ => return,
    };
    let flags = cpu.bus.guest_read_32(record + 4);
    if frame == nested {
        cpu.bus.guest_write_32(record + 4, flags & !NESTED_CALL);
        nested = 0;
    }
    match value {
        CONTINUE_EXECUTION if flags & NONCONTINUABLE != 0 => {
            raise_for(cpu, record, NONCONTINUABLE_EXCEPTION);
            return;
        }
        CONTINUE_EXECUTION => {
            continue_at(cpu, ctx_at);
            return;
        }
        CONTINUE_SEARCH => {}
        NESTED_EXCEPTION => {
            let flags = cpu.bus.guest_read_32(record + 4);
            cpu.bus.guest_write_32(record + 4, flags | NESTED_CALL);
            nested = nested.max(cpu.bus.guest_read_32(record - 12));
        }
        _ => {
            raise_for(cpu, record, INVALID_DISPOSITION);
            return;
        }
    }
    let next = cpu.bus.guest_read_32(frame);
    dispatch(cpu, record, ctx_at, next, nested);
}

/// Raise `code`, which can't be continued, for what a handler answered
/// for the exception at `record`, at the stack as it is: its record
/// leads to that one, as Windows 98's has it.
fn raise_for(cpu: &mut Cpu, record: u32, code: u32) {
    let address = cpu.bus.guest_read_32(record + 12);
    let ctx = Context::of(cpu);
    let fpu = control::save_image(cpu);
    let head = [code, NONCONTINUABLE, record, address];
    raise_record(cpu, ctx, &fpu, head, &[]);
}

/// Go on in the running thread at the CONTEXT at `at`.
pub fn continue_at(cpu: &mut Cpu, at: u32) {
    let mut ctx = Context::of(cpu);
    let mut fpu = control::save_image(cpu);
    let mut dr = debug_registers(cpu);
    read_context(cpu, at, &mut ctx, &mut fpu, &mut dr);
    control::load_image(cpu, &fpu);
    set_debug_registers(cpu, &dr);
    if let Some(thread) = process(cpu).current_thread_mut() {
        thread.fault.clear();
    }
    call::unwound_to(cpu, ctx.gpr[ESP]);
    sanitize(cpu, &mut ctx);
    super::system::enter_user(cpu, &ctx);
}

/// The selectors a context may have: the program's, and its thread's TIB
/// in FS.
fn sanitize(cpu: &mut Cpu, ctx: &mut Context) {
    use super::system::{CODE3, DATA3};
    ctx.seg[Seg::CS as usize] = CODE3;
    for seg in [Seg::SS, Seg::DS, Seg::ES] {
        if ctx.seg[seg as usize] != DATA3 {
            ctx.seg[seg as usize] = DATA3;
        }
    }
    let selector = process(cpu).current_thread().map_or(0, |t| t.selector);
    ctx.seg[Seg::FS as usize] = selector;
    if ctx.seg[Seg::GS as usize] != DATA3 {
        ctx.seg[Seg::GS as usize] = 0;
    }
}

/// No handler took the exception: the unhandled exception filter decides,
/// and without one the process ends.
fn unhandled(cpu: &mut Cpu, record: u32, ctx_at: u32) {
    let filter = process(cpu).exception_filter;
    let pointers = record - 8;
    if filter != 0 {
        cpu.bus.guest_write_32(pointers, record);
        cpu.bus.guest_write_32(pointers + 4, ctx_at);
        // The next handler gets DF as the last one left it, the filter
        // doesn't: on Windows 98 it starts with DF clear either way.
        cpu.set_cpu_flag(CpuFlags::DF, false);
        let resume = call::here(cpu);
        if call::call(
            cpu,
            filter,
            &[pointers],
            SEH_FILTER,
            resume,
            vec![record, ctx_at, 0],
        ) {
            return;
        }
    }
    die(cpu, record, ctx_at);
}

/// The process ends for the exception at `record`, saying so.
fn die(cpu: &mut Cpu, record: u32, ctx_at: u32) {
    let code = cpu.bus.guest_read_32(record);
    let mut ctx = Context::of(cpu);
    let mut fpu = [0; 108];
    let mut dr = [0; 6];
    read_context(cpu, ctx_at, &mut ctx, &mut fpu, &mut dr);
    let what = process(cpu)
        .current_thread_mut()
        .map(|t| std::mem::take(&mut t.fault))
        .unwrap_or_default();
    super::fatal_with(cpu, &describe(code, &what), Some(&ctx), UNHANDLED_EXIT_CODE);
}

/// What a message says of the exception `code`: what the fault was, if
/// it was one.
fn describe(code: u32, fault: &str) -> String {
    if !fault.is_empty() {
        return fault.to_string();
    }
    let name = match code {
        ACCESS_VIOLATION => "access violation",
        INT_DIVIDE_BY_ZERO => "integer division by zero",
        STACK_OVERFLOW => "stack overflow",
        BREAKPOINT => "breakpoint",
        _ => "exception",
    };
    format!("{} (exception {:08X})", name, code)
}

/// The unhandled exception filter returned: the program goes on at the
/// context, or the process ends. Called by UnhandledExceptionFilter
/// (data[2] set), it returns the filter's answer instead.
pub fn filter_returned(cpu: &mut Cpu, value: u32, call: Call) {
    let &[record, ctx_at, from_api] = call.data.as_slice() else {
        return;
    };
    if from_api != 0 {
        if value == 0 {
            say_unhandled(cpu, record);
            call::finish(cpu, call.resume, FILTER_EXECUTE_HANDLER);
        } else {
            call::finish(cpu, call.resume, value);
        }
        return;
    }
    match value {
        FILTER_CONTINUE_EXECUTION => continue_at(cpu, ctx_at),
        FILTER_EXECUTE_HANDLER => super::exit(cpu, UNHANDLED_EXIT_CODE),
        _ => die(cpu, record, ctx_at),
    }
}

/// Say that the program has an exception nobody handles, where, for
/// UnhandledExceptionFilter, after which the program ends itself.
fn say_unhandled(cpu: &mut Cpu, record: u32) {
    let code = cpu.bus.guest_read_32(record);
    let address = cpu.bus.guest_read_32(record + 12);
    let what = process(cpu)
        .current_thread_mut()
        .map(|t| std::mem::take(&mut t.fault))
        .unwrap_or_default();
    let message = format!(
        "{} has an exception it doesn't handle: {} at {:08X}.",
        process(cpu).name,
        describe(code, &what),
        address
    );
    cpu.bus.log_string(&format!("[W32] {}", message));
    super::say(cpu, &message);
}

/// UnhandledExceptionFilter(pointers): what the filter SetUnhandled-
/// ExceptionFilter set says, or else, having said so, that the handler
/// that called it ends the program (EXCEPTION_EXECUTE_HANDLER).
pub fn unhandled_exception_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pointers = args[0];
    let record = cpu.bus.guest_read_32(pointers);
    let ctx_at = cpu.bus.guest_read_32(pointers + 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let filter = process(cpu).exception_filter;
    if filter != 0 {
        let resume = call::here(cpu);
        if call::call(
            cpu,
            filter,
            &[pointers],
            SEH_FILTER,
            resume,
            vec![record, ctx_at, 1],
        ) {
            return None;
        }
    }
    say_unhandled(cpu, record);
    Some(FILTER_EXECUTE_HANDLER)
}

/// SetUnhandledExceptionFilter(filter): the filter before.
pub fn set_unhandled_exception_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(std::mem::replace(
        &mut process(cpu).exception_filter,
        args[0],
    ))
}

/// RaiseException(code, flags, count, parameters): the exception, at the
/// caller's context after the call.
pub fn raise_exception(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[code, flags, count, at] = args else {
        unreachable!()
    };
    let count = count.min(MAX_PARAMETERS);
    let params: Vec<u32> = (0..count)
        .map(|i| cpu.bus.guest_read_32(at.wrapping_add(4 * i)))
        .collect();
    raise_from_call(cpu, 4, code, flags, &params)
}

/// Raise the exception from the function the running stub is of, which
/// takes `args` arguments: at the caller's context after the call. The
/// context goes below those arguments, whatever their number, so that it
/// leaves the caller's stack alone.
pub fn raise_from_call(
    cpu: &mut Cpu,
    args: u32,
    code: u32,
    flags: u32,
    params: &[u32],
) -> Option<u32> {
    let esp = cpu.esp().wrapping_add(4 + 4 * args);
    raise_at(cpu, esp, code, flags, params)
}

/// Raise the exception from the function the running stub is of, at the
/// caller's EIP after the call and the stack pointer `esp`: the caller's
/// after the call, or one below the stub's return address, as a function
/// it called would raise it. MSVCRT's C++ exceptions have their object
/// there, which stays while the handlers run.
pub fn raise_at(cpu: &mut Cpu, esp: u32, code: u32, flags: u32, params: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    ctx.eip = cpu.bus.guest_read_32(cpu.esp());
    if cpu.bus.guest_faulted() {
        return None;
    }
    ctx.gpr[ESP] = esp;
    if let Some(thread) = process(cpu).current_thread_mut() {
        thread.fault.clear();
    }
    let fpu = control::save_image(cpu);
    raise(
        cpu,
        ctx,
        &fpu,
        code,
        flags & NONCONTINUABLE,
        ctx.eip,
        params,
    );
    None
}

/// Raise the exception `code`, with no parameters, from the function the
/// running stub is of, which takes `args` arguments: at the caller's
/// context after the call, as if it had called RaiseException there.
/// (HeapAlloc's HEAP_GENERATE_EXCEPTIONS.)
pub fn raise_on_return(cpu: &mut Cpu, args: u32, code: u32) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let esp = cpu.esp();
    ctx.eip = cpu.bus.guest_read_32(esp);
    if cpu.bus.guest_faulted() {
        return None;
    }
    ctx.gpr[ESP] = esp.wrapping_add(4 + 4 * args);
    if let Some(thread) = process(cpu).current_thread_mut() {
        thread.fault.clear();
    }
    let fpu = control::save_image(cpu);
    raise(cpu, ctx, &fpu, code, 0, ctx.eip, &[]);
    None
}

/// RtlUnwind(frame, ip, record, value): call the handlers from the first
/// to (not with) `frame` again, unwinding, taking each off the chain, then
/// return `value`. With no frame, the whole chain unwinds.
pub fn rtl_unwind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[target, _, record, value] = args else {
        unreachable!()
    };
    let resume = call::here(cpu);
    // A context and, if the caller has none, a record, below the stack.
    let ctx_at = (cpu.esp().wrapping_sub(CONTEXT_SIZE)) & !3;
    let own_record = ctx_at.wrapping_sub(RECORD_SIZE);
    let esp = own_record.wrapping_sub(BELOW_RECORD);
    if !cpu.bus.guest_probe(esp, (resume.1 - esp) as usize, true) {
        return None;
    }
    let ctx = Context::of(cpu);
    let fpu = control::save_image(cpu);
    write_context(cpu, ctx_at, &ctx, &fpu, &[0; 6], CONTEXT_FULL);
    let record = if record == 0 {
        write_record(cpu, own_record, [UNWIND, 0, 0, resume.0], &[]);
        own_record
    } else {
        record
    };
    let flags =
        cpu.bus.guest_read_32(record + 4) | UNWINDING | if target == 0 { EXIT_UNWIND } else { 0 };
    cpu.bus.guest_write_32(record + 4, flags);
    if cpu.bus.guest_faulted() {
        return None;
    }
    cpu.set_esp(esp);
    let frame = handlers(cpu);
    unwind(cpu, [record, ctx_at, frame, target, value], resume);
    None
}

/// Unwind the frame `state[2]` on to `state[3]`, then return `state[4]`
/// to `resume`. `state` is the record, the context, the frame, the target
/// frame and the value.
fn unwind(cpu: &mut Cpu, state: [u32; 5], resume: (u32, u32)) {
    let [record, ctx_at, frame, target, value] = state;
    if frame == target || frame == END_OF_CHAIN || frame == 0 || !present(cpu, frame, 8) {
        call::finish(cpu, resume, value);
        return;
    }
    let handler = cpu.bus.guest_read_32(frame + 4);
    let dispatcher = unwind_dispatcher(ctx_at);
    if !push_guard(cpu, "NestedUnwindHandler", frame) {
        call::finish(cpu, resume, value);
        return;
    }
    // The state, and that the system's frame is on the chain.
    let mut data = state.to_vec();
    data.push(1);
    if !call::call(
        cpu,
        handler,
        &[record, frame, ctx_at, dispatcher],
        SEH_UNWIND,
        resume,
        data,
    ) {
        pop_guard(cpu, cpu.esp());
        call::finish(cpu, resume, value);
    }
}

/// The word RtlUnwind gives the handlers it calls as their dispatcher
/// context, below its context at `ctx_at` and the record it may make.
fn unwind_dispatcher(ctx_at: u32) -> u32 {
    ctx_at - RECORD_SIZE - 12
}

/// A handler returned from unwinding: its frame comes off the chain, and
/// the next one unwinds. As Windows 98's RtlUnwind does (BFF884AAh), an
/// unwind that collided with another goes on from the frame that one had
/// got to, and an answer that isn't one raises
/// STATUS_INVALID_DISPOSITION.
pub fn unwind_handler_returned(cpu: &mut Cpu, value: u32, call: Call) {
    let data = call.data.as_slice();
    let Some(Ok(mut state)) = data.get(..5).map(<[u32; 5]>::try_from) else {
        return;
    };
    // A state saved while a handler ran without the system's frame has
    // only the unwind's own.
    if data.len() > 5 {
        pop_guard(cpu, call.esp);
    }
    match value {
        CONTINUE_SEARCH => {}
        COLLIDED_UNWIND => state[2] = cpu.bus.guest_read_32(unwind_dispatcher(state[1])),
        _ => {
            raise_for(cpu, state[0], INVALID_DISPOSITION);
            return;
        }
    }
    let next = cpu.bus.guest_read_32(state[2]);
    set_handlers(cpu, next);
    state[2] = next;
    unwind(cpu, state, call.resume);
}
