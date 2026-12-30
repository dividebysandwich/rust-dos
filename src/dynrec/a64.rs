//! The AArch64 code generator.
//!
//! Registers while translated code runs: X19 the CPU, X20 the context
//! (`JitCtx`), X21 RAM, X22 RAM's code generations, W23 set when a store
//! hit the block's later bytes or took bus time near the timer deadline
//! (`NEAR_DEADLINE`), X27 the CPU plus `HI` and X29 the CPU plus `REGS`
//! (the CPU's fields past X19's offsets' reach), W28 the guest's
//! arithmetic flags, from block to block, but after a handler ran (see
//! `Gen::dirty`);
//! W24-W26 hold the operations' temporaries (`uop::T`), which calls keep,
//! D8-D15 the FPU instructions' doubles (`uop::X`) and FPU registers'
//! (`values`), which calls keep too, and X0-X17 and D16-D21 are scratch
//! (X18, the platform's register, is never touched). The guest's registers
//! stay in the CPU. AArch64 has neither the parity nor the auxiliary carry
//! flag, so the code computes the guest's flags the way `cpu::alu` defines
//! them, with a parity table in the context, and only those that are live
//! (see `flags`).

// dynasm converts the registers it is given at run time with `into`, and
// checks the bit field operands it is given with comparisons that are
// constant for constant operands.
#![allow(clippy::useless_conversion, clippy::absurd_extreme_comparisons, clippy::eq_op)]

use dynasmrt::aarch64::Aarch64Relocation;
use dynasmrt::{DynamicLabel, DynasmApi, DynasmLabelApi, VecAssembler, dynasm};
use iced_x86::ConditionCode;

use super::block::{BlockData, LINKS, RETURN_BITS, Return, SIDE_LINK};
use super::fill::Value;
use super::helpers::*;
use super::ranges::Operand;
use super::uop::*;
use super::values::Values;
use crate::bus::UPPER_RAM;
use crate::cpu::Seg;
use crate::cpu::alu::ShiftOp;
use crate::cpu::layout;
use crate::bus::video_bus;

type Asm = VecAssembler<Aarch64Relocation>;

/// Flag bits.
const CF: u32 = 0x001;
const PF: u32 = 0x004;
const AF: u32 = 0x010;
const ZF: u32 = 0x040;
const SF: u32 = 0x080;
const OF: u32 = 0x800;
const ARITH: u32 = CF | PF | AF | ZF | SF | OF;
const SZP: u32 = SF | ZF | PF;

/// The bits of a memory operand's handle that aren't those of an address in
/// RAM (see `x64::RAM_HANDLES`).
const NOT_RAM: u64 = 0xFFFF_FFFF_8000_0000;
const _: () = assert!(crate::config::MAX_MEMSIZE << 20 <= 0x8000_0000 && SLOW as u64 & NOT_RAM != 0);

/// Where the RAM below the video memory ends, and extended memory starts
/// (both multiples of 4 KB, so they fit a compare's shifted immediate).
const VIDEO: u32 = 0xA0000;
const EXTENDED: u32 = 0x10_0000;
/// The upper memory between the ROMs (`bus::UPPER_RAM`), RAM that the
/// inline checks don't take (`load_routine`, `store_routine`): its first
/// page and its number of pages. Its ends are on page boundaries, so an
/// operand within one page is all in it or all out.
const UPPER_START: u32 = (UPPER_RAM.start >> 12) as u32;
const UPPER_PAGES: u32 = ((UPPER_RAM.end - UPPER_RAM.start) >> 12) as u32;
const _: () = assert!(UPPER_RAM.start & 0xFFF == 0 && UPPER_RAM.end & 0xFFF == 0);

/// The lowest of `fields`, rounded down to 16 bytes.
const fn lowest(fields: &[usize]) -> usize {
    let mut min = usize::MAX;
    let mut i = 0;
    while i < fields.len() {
        if fields[i] < min {
            min = fields[i];
        }
        i += 1;
    }
    min & !0xF
}

/// The CPU's fields X27 reaches: those of the bus from `HI` on.
const HI: usize = lowest(&[layout::ICOUNT, layout::DEADLINE, layout::A20_MASK]);

/// And those X29 reaches, from `REGS` on: the CPU's own registers (the bus
/// is between them and `HI`, too far for one).
const REGS: usize = lowest(&[
    layout::GPR,
    layout::SEG,
    layout::EIP,
    layout::FLAGS,
    layout::CR0,
    layout::CPL,
    layout::fpu::TOP,
    layout::fpu::TAGS,
    layout::fpu::F64,
    layout::fpu::X80,
    layout::fpu::STALE,
]);

const CPU: u8 = 19;
const HIB: u8 = 27;
const REGSB: u8 = 29;
/// The registers that keep the addresses in RAM of a block's runs of
/// accesses (`ranges::Operand::reg`), or 0. Any call ends them
/// (`Gen::called`), but for `operand_routine`'s where it finds the operand
/// itself, and only the trampoline's routines use them otherwise.
const KEPT_REGS: [u8; super::ranges::KEPT] = [14, 15, 17];
const _: () = assert!(layout::fpu::X80 + 128 - REGS < 4096 && layout::fpu::TAGS - REGS < 4096);
// A load of a double has its offset in steps of 8.
const _: () = assert!((layout::fpu::F64 - REGS).is_multiple_of(8));

/// The way in from Rust: `enter(cpu, ctx, code)` saves the registers Rust
/// expects kept, sets up the fixed ones and branches to `code`; translated
/// code leaves through `exit` with the exit code in W0 and its block in
/// X1, which it stores in the context with W28 (the flags, for
/// `EXIT_FLAGS`) before returning the code.
pub struct Trampoline {
    pub bytes: Vec<u8>,
    pub enter: usize,
    pub exit: usize,
    /// `fpu_addsub`.
    pub addsub: usize,
    /// The routines of the slow paths (`Thunk`), for `JitCtx::thunks`.
    pub thunks: [usize; THUNKS],
}

/// The trampoline's routines for memory the inline code doesn't take: the
/// blocks' slow paths call them with a few registers set, so that each
/// memory operand carries little code of its own.
#[derive(Clone, Copy)]
enum Thunk {
    /// `paged_routine`.
    Paged,
    /// `operand_routine`.
    Operand,
    /// `load_routine` and `store_routine` of 1, 2 and 4 bytes.
    Load1,
    Load2,
    Load4,
    Store1,
    Store2,
    Store4,
    /// `return_routine` without paging, and with it at CPL 0 to 2 and 3.
    Return,
    ReturnPaged,
    ReturnUser,
    /// `return_miss_routine`.
    ReturnMiss,
}

impl Thunk {
    /// The routine for a block's returns under the environment `bits`.
    fn returned(bits: u32) -> Thunk {
        if bits & super::ENV_PAGING == 0 {
            Thunk::Return
        } else if bits & super::ENV_USER == 0 {
            Thunk::ReturnPaged
        } else {
            Thunk::ReturnUser
        }
    }

    fn load(size: u8) -> Thunk {
        match size {
            1 => Thunk::Load1,
            2 => Thunk::Load2,
            _ => Thunk::Load4,
        }
    }

    fn store(size: u8) -> Thunk {
        match size {
            1 => Thunk::Store1,
            2 => Thunk::Store2,
            _ => Thunk::Store4,
        }
    }

    /// Where the context has it.
    fn slot(self) -> u32 {
        CTX_THUNKS as u32 + 8 * self as u32
    }
}
const _: () = assert!((Thunk::ReturnMiss as usize) < THUNKS);

pub type Enter = unsafe extern "C" fn(*mut crate::cpu::Cpu, *mut JitCtx, *const u8) -> u64;

pub fn trampoline() -> Trampoline {
    let mut ops = Asm::new(0);
    let enter = ops.offset().0;
    dynasm!(ops
        ; .arch aarch64
        ; stp x29, x30, [sp, -160]!
        ; mov x29, sp
        ; stp x19, x20, [sp, 16]
        ; stp x21, x22, [sp, 32]
        ; stp x23, x24, [sp, 48]
        ; stp x25, x26, [sp, 64]
        ; stp x27, x28, [sp, 80]
        ; stp d8, d9, [sp, 96]
        ; stp d10, d11, [sp, 112]
        ; stp d12, d13, [sp, 128]
        ; stp d14, d15, [sp, 144]
        ; mov x19, x0
        ; mov x20, x1
        ; ldr x21, [x20, CTX_RAM as u32]
        ; ldr x22, [x20, CTX_PAGE_GEN as u32]
    );
    // Blocks start with the guest's flags in W28.
    if layout::FLAGS < 4096 {
        dynasm!(ops ; .arch aarch64 ; ldr w28, [x19, layout::FLAGS as u32]);
    } else {
        mov32(&mut ops, 9, layout::FLAGS as u32);
        dynasm!(ops ; .arch aarch64 ; ldr w28, [x19, x9]);
    }
    mov32(&mut ops, 9, HI as u32);
    dynasm!(ops ; .arch aarch64 ; add x27, x19, x9);
    mov32(&mut ops, 9, REGS as u32);
    dynasm!(ops
        ; .arch aarch64
        ; add x29, x19, x9
        ; br x2
    );
    let exit = ops.offset().0;
    dynasm!(ops
        ; .arch aarch64
        ; str x1, [x20, CTX_EXIT_DATA as u32]
        ; str w28, [x20, CTX_FLAGS as u32]
        ; ldp d14, d15, [sp, 144]
        ; ldp d12, d13, [sp, 128]
        ; ldp d10, d11, [sp, 112]
        ; ldp d8, d9, [sp, 96]
        ; ldp x27, x28, [sp, 80]
        ; ldp x25, x26, [sp, 64]
        ; ldp x23, x24, [sp, 48]
        ; ldp x21, x22, [sp, 32]
        ; ldp x19, x20, [sp, 16]
        ; ldp x29, x30, [sp], 160
        ; ret
    );
    let addsub = ops.offset().0;
    fpu_addsub(&mut ops);
    let mut thunks = [0; THUNKS];
    let mut routine = |thunk: Thunk, emit: &dyn Fn(&mut Asm)| {
        // Each on as few cache lines as it takes.
        dynasm!(ops ; .arch aarch64 ; .align 64);
        thunks[thunk as usize] = ops.offset().0;
        emit(&mut ops);
    };
    routine(Thunk::Paged, &paged_routine);
    routine(Thunk::Operand, &operand_routine);
    for size in [4, 1, 2] {
        routine(Thunk::load(size), &|ops| load_routine(ops, size));
        routine(Thunk::store(size), &|ops| store_routine(ops, size));
    }
    let tlb = CTX_TLB as u32;
    routine(Thunk::Return, &|ops| return_routine(ops, None));
    routine(Thunk::ReturnPaged, &|ops| return_routine(ops, Some(tlb)));
    routine(Thunk::ReturnUser, &|ops| return_routine(ops, Some(tlb + 8)));
    routine(Thunk::ReturnMiss, &return_miss_routine);
    Trampoline { bytes: ops.finalize().expect("trampoline"), enter, exit, addsub, thunks }
}

/// `Thunk::Paged`: X0 = the handle of the operand that W3 describes
/// (`memref_desc`), at linear address W0 and offset W2 in its segment,
/// with paging on and the A20 gate open, where the TLB entry's tag for the
/// code didn't match: within a page the TLB holds as `Cpu::lin_to_phys`
/// wants it, its physical address with `DEV_BIT`, else what `jit_memref`
/// says.
fn paged_routine(ops: &mut Asm) {
    const _: () = assert!(layout::TLB_READ_TAG + 4 == layout::TLB_PHYS);
    let user = CTX_TLB as u32 + 8;
    dynasm!(ops
        ; .arch aarch64
        ; ubfx w4, w3, MEMREF_SIZE_SHIFT, 5
        ; and w1, w0, 0xFFF
        ; add w1, w1, w4
        ; cmp w1, 1, lsl 12
        ; b.hi >slow
    );
    field(ops, Access::Ldr8, 5, layout::CPL);
    dynasm!(ops
        ; .arch aarch64
        ; ldr x6, [x20, CTX_TLB as u32]
        ; ldr x7, [x20, user]
        ; cmp w5, 3
        ; csel x6, x7, x6, eq
        ; lsr w1, w0, 12
        ; lsr w7, w0, 12 - TLB_ENTRY_SHIFT
        ; and w7, w7, TLB_INDEX
        ; add x6, x6, x7
        ; ldp w5, w4, [x6, layout::TLB_READ_TAG as i32]
        ; tbz w3, MEMREF_WRITE_BIT, >read
        ; ldr w5, [x6, layout::TLB_WRITE_TAG as u32]
        ; read:
        // The tag is the page + 1.
        ; add w1, w1, 1
        ; cmp w5, w1
        ; b.ne >slow
        ; and w0, w0, 0xFFF
        ; orr w0, w0, w4
        ; orr x0, x0, 1u64 << DEV_BIT
        ; ret
        ; slow:
        ; mov x0, x19
        ; mov x1, x20
        ; ldr x16, [x20, CTX_MEMREF as u32]
        ; br x16
    );
}

/// `Thunk::Operand`: the check of a run's operand (`ranges::plan`) whose
/// range has none, with `paged_routine`'s registers. X0 = its handle: its
/// address in RAM where its TLB entry has that, and the addresses kept for
/// other runs stay; else what `paged_routine` says, and they are forgotten,
/// as after any call of Rust.
fn operand_routine(ops: &mut Asm) {
    let user = CTX_TLB as u32 + 8;
    field(ops, Access::Ldr8, 5, layout::CPL);
    dynasm!(ops
        ; .arch aarch64
        ; ldr x6, [x20, CTX_TLB as u32]
        ; ldr x7, [x20, user]
        ; cmp w5, 3
        ; csel x6, x7, x6, eq
        ; lsr w7, w0, 12 - TLB_ENTRY_SHIFT
        ; and w7, w7, TLB_INDEX
        ; add x6, x6, x7
        ; ldp w5, w4, [x6, layout::TLB_JIT_READ as i32]
        ; tbz w3, MEMREF_WRITE_BIT, >read
        ; ldr w5, [x6, layout::TLB_JIT_WRITE as u32]
        ; read:
        ; ubfx w1, w3, MEMREF_SIZE_SHIFT, 5
        ; add w1, w1, w0
        ; sub w1, w1, 1
        ; and w1, w1, !0xFFFu32
        ; cmp w5, w1
        ; b.ne >miss
        ; add w0, w0, w4
        ; ret
        ; miss:
        ; str x30, [x20, CTX_LINK as u32]
        ; ldr x16, [x20, Thunk::Paged.slot()]
        ; blr x16
        ; ldr x30, [x20, CTX_LINK as u32]
    );
    for reg in KEPT_REGS {
        dynasm!(ops ; .arch aarch64 ; movz W(reg), 0);
    }
    dynasm!(ops ; .arch aarch64 ; ret);
}

/// PRFM PLDL1KEEP, [Xn, offset]: the host is asked for that address in its
/// first-level cache. `offset` is a multiple of 8 up to 32760. (dynasm has
/// no form of it with an immediate offset.)
const fn prfm(n: u32, offset: u32) -> u32 {
    0xF980_0000 | (offset / 8) << 10 | n << 5
}

/// `Thunk::Return` and on: X16 = the code of the block at EIP W0 from the
/// engine's table of places returns went to (`Return`), where its entry
/// holds: made in the mode the context has, under this CS base and, with
/// paging (`set`: where the context has the TLB's set of the privilege
/// level), for the physical page the TLB has now. (The mode has the A20
/// gate, paging and CPL.) Else it returns past the caller's jump to X16.
fn return_routine(ops: &mut Asm, set: Option<u32>) {
    const _: () = assert!(RETURN_EIP + 4 == RETURN_CS_BASE && RETURN_PAGE + 4 == RETURN_PHYS);
    dynasm!(ops
        ; .arch aarch64
        ; ldr x3, [x20, CTX_RETURNS as u32]
        ; and w2, w0, (1 << RETURN_BITS) - 1
        ; add x2, x3, x2, lsl RETURN_SHIFT as u32
        ; ldp w4, w5, [x2, RETURN_EIP]
        ; ldr w7, [x2, RETURN_MODE as u32]
        ; ldr w8, [x20, CTX_MODE as u32]
    );
    field(ops, Access::Ldr32, 6, seg_field(Seg::CS, layout::SEG_BASE));
    dynasm!(ops
        ; .arch aarch64
        ; cmp w4, w0
        ; ccmp w5, w6, 0, eq
        ; ccmp w7, w8, 0, eq
        ; b.ne >miss
    );
    if let Some(set) = set {
        dynasm!(ops
            ; .arch aarch64
            ; ldp w4, w5, [x2, RETURN_PAGE]
            ; ldr x6, [x20, set]
            ; and w3, w4, (layout::TLB_SET - 1) as u32
            ; add w4, w4, 1
            ; add x6, x6, x3, lsl TLB_ENTRY_SHIFT
            ; ldp w3, w7, [x6, layout::TLB_READ_TAG as i32]
            ; cmp w3, w4
            ; ccmp w7, w5, 0, eq
            ; b.ne >miss
        );
    }
    dynasm!(ops
        ; .arch aarch64
        ; ldr x16, [x2, RETURN_CODE as u32]
        ; ret
        ; miss:
        ; add x30, x30, 4
        ; ret
    );
}

/// `Thunk::ReturnMiss`: to EIP W0 from the block in X1 where the table
/// didn't lead there: through a link of the block's own (`jit_return`), or
/// back to the execution loop with EIP set. The flags are in W28.
fn return_miss_routine(ops: &mut Asm) {
    field(ops, Access::Str32, 0, layout::EIP);
    dynasm!(ops
        ; .arch aarch64
        ; str x1, [sp, -16]!
        ; mov w3, w0
        ; mov x2, x1
        ; mov x0, x19
        ; mov x1, x20
        ; ldr x16, [x20, CTX_RETURN as u32]
        ; blr x16
        ; ldr x1, [sp], 16
        // An exit code, or where the code is.
        ; lsr x2, x0, 16
        ; cbz x2, >exit
        ; br x0
        ; exit:
        ; orr w0, w0, EXIT_FLAGS
        ; ldr x16, [x20, CTX_EXIT as u32]
        ; br x16
    );
}

/// `Thunk::Load1` and on: W0 = the `size` bytes at handle X2, which isn't
/// plain RAM's. The upper memory between the ROMs is RAM (`UPPER_PAGES`),
/// read here without a call into Rust; `jit_dev_read` and `jit_read` read
/// the rest.
fn load_routine(ops: &mut Asm, size: u8) {
    dynasm!(ops
        ; .arch aarch64
        ; tbz x2, DEV_BIT as u32, >generic
        ; mov w2, w2
        ; sub w9, w2, UPPER_START, lsl 12
        ; cmp w9, UPPER_PAGES, lsl 12
        ; b.hs >helper
    );
    match size {
        1 => dynasm!(ops ; .arch aarch64 ; ldrb w0, [x21, x2]),
        2 => dynasm!(ops ; .arch aarch64 ; ldrh w0, [x21, x2]),
        _ => dynasm!(ops ; .arch aarch64 ; ldr w0, [x21, x2]),
    }
    dynasm!(ops
        ; .arch aarch64
        ; ret
        ; helper:
        ; mov x0, x19
        ; mov x1, x20
        ; movz w3, size as u32
        ; ldr x16, [x20, CTX_DEV as u32]
        ; br x16
        ; generic:
        ; mov x0, x19
        ; mov x1, x20
        ; and w2, w2, 3
        ; ldr x16, [x20, CTX_READ as u32]
        ; br x16
    );
}

/// `Thunk::Store1` and on: the `size` bytes of W3 stored at handle X2,
/// which isn't plain RAM's or is in a block of RAM with code. W5 bytes from
/// physical address W6 on are the rest of the block that runs. W0 = 1 if
/// the store hit those, or took bus time near the timer deadline
/// (`NEAR_DEADLINE`), else 0.
fn store_routine(ops: &mut Asm, size: u8) {
    let (s, last) = (size as u32, size as u32 - 1);
    let shift = crate::bus::GEN_SHIFT as u32;
    dynasm!(ops
        ; .arch aarch64
        ; tst x2, NOT_RAM
        ; b.ne >other
    );
    // RAM with code: the generations of the chunks it is in are bumped.
    store_at(ops, size, 21, 2);
    dynasm!(ops
        ; .arch aarch64
        ; lsr w1, w2, shift
        ; ldr w9, [x22, x1, lsl 2]
        ; add w9, w9, 1
        ; str w9, [x22, x1, lsl 2]
    );
    if size > 1 {
        dynasm!(ops
            ; .arch aarch64
            ; add w1, w2, last
            ; lsr w1, w1, shift
            ; ldr w9, [x22, x1, lsl 2]
            ; add w9, w9, 1
            ; str w9, [x22, x1, lsl 2]
        );
    }
    dynasm!(ops
        ; .arch aarch64
        // Within the rest of the block?
        ; mov w0, wzr
        ; cbz w5, >done
        ; add w7, w6, w5
        ; add w1, w2, s
        ; cmp w2, w7
        ; ccmp w1, w6, 0, lo
        ; cset w0, hi
        ; done:
        ; ret
        ; other:
        ; tbz x2, DEV_BIT as u32, >generic
        ; mov w2, w2
        ; sub w9, w2, UPPER_START, lsl 12
        ; cmp w9, UPPER_PAGES, lsl 12
        ; b.hs >vga
        // Upper memory of a block without code is written here, as the
        // inline stores write RAM (without bumping its generation, see
        // `Bus::code_blocks`): it can't have hit the running block's bytes,
        // which are code.
        ; ldr x10, [x20, CTX_CODE_BLOCKS as u32]
        ; lsr w11, w2, shift
        ; ldrb w11, [x10, x11]
        ; cbnz w11, >helper
    );
    store_at(ops, size, 21, 2);
    dynasm!(ops ; .arch aarch64 ; mov w0, wzr ; ret ; vga:);
    vga_store(ops, size);
    dynasm!(ops
        ; .arch aarch64
        ; helper:
        // (Without a rest, W6 is anything.)
        ; cmp w5, 0
        ; csel w6, w6, wzr, ne
        ; add w7, w6, w5
        ; str w6, [x20, CTX_SMC_LO as u32]
        ; str w7, [x20, CTX_SMC_HI as u32]
        ; mov x0, x19
        ; mov x1, x20
        ; movz w4, s
        ; ldr x16, [x20, (CTX_DEV + 8) as u32]
        ; br x16
        ; generic:
        ; cmp w5, 0
        ; csel w6, w6, wzr, ne
        ; add w7, w6, w5
        ; str w6, [x20, CTX_SMC_LO as u32]
        ; str w7, [x20, CTX_SMC_HI as u32]
        ; mov x0, x19
        ; mov x1, x20
        ; and w2, w2, 3
        ; ldr x16, [x20, CTX_WRITE as u32]
        ; br x16
    );
}

/// The `size` bytes of W3 stored at X`base` + X`at`.
fn store_at(ops: &mut Asm, size: u8, base: u8, at: u8) {
    match size {
        1 => dynasm!(ops ; .arch aarch64 ; strb w3, [X(base), X(at)]),
        2 => dynasm!(ops ; .arch aarch64 ; strh w3, [X(base), X(at)]),
        _ => dynasm!(ops ; .arch aarch64 ; str w3, [X(base), X(at)]),
    }
}

/// `store_routine`'s write at physical address W2: if it is to the VGA's
/// graphics window, with writes there plain ones into the planes
/// (`JitCtx::vga_ok`), write each plane the map mask selects, count it in
/// the bus's activity as `Activity::video_write` does, and return W0; else
/// (and where the write would start a burst of its own) fall through, to
/// `jit_dev_write`. W1 and X7 to X12 are changed.
fn vga_store(ops: &mut Asm, size: u8) {
    let s = size as u32;
    dynasm!(ops
        ; .arch aarch64
        ; ldrb w9, [x20, CTX_VGA_OK as u32]
        ; cbz w9, >slow
        ; movz w9, 0xA, lsl 16
        ; sub w1, w2, w9
        ; movz w9, 0x10000 - s
        ; cmp w1, w9
        ; b.hi >slow
    );
    field(ops, Access::Ldr64, 7, layout::ICOUNT);
    field(ops, Access::Ldr64, 8, layout::LAST_WRITE);
    dynasm!(ops
        ; .arch aarch64
        ; sub x10, x7, x8
        ; movz w11, layout::BURST_GAP as u32
        ; cmp x10, x11
        ; b.hi >slow
    );
    field(ops, Access::Ldr64, 10, layout::VIDEO_BYTES);
    dynasm!(ops ; .arch aarch64 ; add x10, x10, s);
    field(ops, Access::Str64, 10, layout::VIDEO_BYTES);
    field(ops, Access::Ldr64, 10, layout::BURST);
    dynasm!(ops ; .arch aarch64 ; add x10, x10, s);
    field(ops, Access::Str64, 10, layout::BURST);
    field(ops, Access::Str64, 7, layout::LAST_WRITE);
    dynasm!(ops ; .arch aarch64 ; movz w11, 1 ; strb w11, [x20, CTX_VGA_WROTE as u32]);
    for p in 0..4u32 {
        let at = CTX_VGA_PLANES as u32 + p * 8;
        dynasm!(ops ; .arch aarch64 ; ldr x12, [x20, at]);
        store_at(ops, size, 12, 1);
    }
    bus_time(ops, video_bus::slot(video_bus::Path::Vga, true, size as usize));
    dynasm!(ops ; .arch aarch64 ; ret ; slow:);
}

/// What the bus charges for a write at `slot` of video memory's charges,
/// as `x64::bus_time` does it: the bus time and the reads' not charged
/// yet, with the fraction the last charge left, and W0 = 1 (for the check
/// after the store) where the count comes within `NEAR_DEADLINE` of the
/// timer deadline, else 0. X7 to X11 are changed.
fn bus_time(ops: &mut Asm, slot: usize) {
    field(ops, Access::Ldr32, 7, layout::VIDEO_FRAC);
    field(ops, Access::Ldr64, 8, layout::VIDEO_COST + slot * 8);
    dynasm!(ops ; .arch aarch64 ; add x7, x7, x8);
    field(ops, Access::Ldr64, 8, layout::VIDEO_READS);
    dynasm!(ops ; .arch aarch64 ; add x7, x7, x8 ; movz x8, 0);
    field(ops, Access::Str64, 8, layout::VIDEO_READS);
    dynasm!(ops ; .arch aarch64 ; lsr x10, x7, 16 ; and w7, w7, 0xFFFF);
    field(ops, Access::Str32, 7, layout::VIDEO_FRAC);
    for off in [layout::STALLED, layout::LAST_WRITE, layout::ICOUNT] {
        field(ops, Access::Ldr64, 8, off);
        dynasm!(ops ; .arch aarch64 ; add x8, x8, x10);
        field(ops, Access::Str64, 8, off);
    }
    // X8 is the count now.
    field(ops, Access::Ldr64, 11, layout::DEADLINE);
    dynasm!(ops
        ; .arch aarch64
        ; add x8, x8, NEAR_DEADLINE as u32
        ; cmp x8, x11
        ; cset w0, hi
    );
}

/// ST(dst) = a + b, or a - b with W3 set, rounded as the control word
/// says: as a double where `narrow_addsub` has the sum, else as `F80::add`
/// and `F80::sub` add their 80 bits, where x86-64's `Gen::fpu_addsub`
/// does; a routine of the trampoline's that translated code calls with
/// the physical registers a, b and dst in W0-W2 (8 for the double in
/// D16), which returns W0 = 0 and the sum's double in X7, or W0 = 1 with
/// nothing changed for the handler's code. X0-X15, X17 and D17-D21 are
/// changed.
fn fpu_addsub(ops: &mut Asm) {
    let slow = ops.new_dynamic_label();
    dynasm!(ops ; .arch aarch64 ; mov w8, w0 ; mov w9, w1 ; mov w15, w2 ; mov w17, w3);
    for (reg, off) in [(11, layout::fpu::X80), (12, layout::fpu::F64), (13, layout::fpu::STALE), (14, layout::fpu::TAGS)] {
        dynasm!(ops ; .arch aarch64 ; add XSP(reg), x29, (off - REGS) as u32);
    }
    let wide = ops.new_dynamic_label();
    narrow_addsub(ops, wide);
    dynasm!(ops ; .arch aarch64 ; =>wide);
    // Operand into (sign << 15 | exponent) and the 64-bit mantissa.
    f80_operand(ops, 8, 0, 2, slow);
    f80_operand(ops, 9, 1, 3, slow);
    dynasm!(ops
        ; .arch aarch64
        ; cbz w17, >signed
        ; eor w1, w1, 0x8000
        ; signed:
        // The larger in magnitude in W0 and X2, W10 its exponent and W6
        // how far below it the other's is.
        ; and w4, w0, 0x7FFF
        ; and w5, w1, 0x7FFF
        ; cmp w4, w5
        ; b.hi >ordered
        ; b.lo >swap
        ; cmp x2, x3
        ; b.hs >ordered
        ; swap:
        ; mov w6, w0
        ; mov w0, w1
        ; mov w1, w6
        ; mov x6, x2
        ; mov x2, x3
        ; mov x3, x6
        ; mov w6, w4
        ; mov w4, w5
        ; mov w5, w6
        ; ordered:
        ; mov w10, w4
        ; sub w6, w4, w5
        // The other's significand shifted down by that much as X3:X7,
        // 128 bits: exact below 64; further down, what falls out of X7 a
        // sticky bit in its lowest (127 places down is as good as more,
        // with the rounding at most 65 places down).
        ; mov x7, xzr
        ; cmp w6, 64
        ; b.hs >far
        ; cbz w6, >aligned
        ; neg w5, w6
        ; lsl x7, x3, x5
        ; lsr x3, x3, x6
        ; b >aligned
        ; far:
        ; mov w5, 127
        ; cmp w6, w5
        ; csel w6, w6, w5, ls
        ; sub w6, w6, 64
        ; lsr x7, x3, x6
        ; lsl x5, x7, x6
        ; cmp x5, x3
        ; cset x5, ne
        ; orr x7, x7, x5
        ; mov x3, xzr
        ; aligned:
        ; and w0, w0, 0x8000
        ; and w1, w1, 0x8000
        ; cmp w0, w1
        ; b.ne >differ
        // Same signs: the 128-bit sum, a carry shifted back in from the
        // top with the bit it pushes out kept as a sticky bit; two zeros
        // the zero of their sign.
        ; adds x2, x2, x3
        ; b.hs >carry
        ; cbnz x2, >round
        ; mov w10, wzr
        ; b >zero
        ; carry:
        ; and x5, x7, 1
        ; extr x7, x2, x7, 1
        ; orr x7, x7, x5
        ; lsr x2, x2, 1
        ; orr x2, x2, 1 << 63
        ; add w10, w10, 1
        ; b >round
        // Different signs: the difference, the larger's sign; brought up
        // to the integer bit (a difference of operands more than a place
        // apart moves one place at most, so the sticky bit stays below
        // the rounding).
        ; differ:
        ; negs x7, x7
        ; sbc x2, x2, x3
        ; orr x5, x2, x7
        ; cbz x5, >cancel
        ; cbnz x2, >up
        ; mov x2, x7
        ; mov x7, xzr
        ; sub w10, w10, 64
        ; up:
        ; clz x5, x2
        ; cbz x5, >round
        ; lsl x2, x2, x5
        ; neg x6, x5
        ; lsr x6, x7, x6
        ; orr x2, x2, x6
        ; lsl x7, x7, x5
        ; sub w10, w10, w5
        ; b >round
        // A cancellation is +0, but -0 rounding down.
        ; cancel:
    );
    mov32(ops, 5, layout::fpu::CONTROL as u32);
    dynasm!(ops
        ; .arch aarch64
        ; ldrh w5, [x19, x5]
        ; and w5, w5, 0xC00
        ; cmp w5, 0x400
        ; cset w0, eq
        ; lsl w0, w0, 15
        ; mov x2, xzr
        ; mov w10, wzr
        ; b >zero
        // Rounded to the precision (64 bits, or with the reserved setting;
        // 53; 24), as the rounding says: the part kept in X2, the rest
        // in X5 (the bits below it at its top, a sticky bit for any
        // further down), W6 1 where it goes up. A denormal is the
        // handler's.
        ; round:
        ; cmp w10, 0
        ; b.le =>slow
    );
    mov32(ops, 4, layout::fpu::CONTROL as u32);
    dynasm!(ops
        ; .arch aarch64
        ; ldrh w4, [x19, x4]
        ; and w5, w4, 0x300
        ; cbz w5, >p24
        ; cmp w5, 0x200
        ; b.eq >p53
        ; mov x5, x7
    );
    round_away(ops);
    dynasm!(ops
        ; .arch aarch64
        ; adds x2, x2, x6
        ; b.lo >rounded
        ; movz x2, 0x8000, lsl 48
        ; add w10, w10, 1
        ; b >rounded
    );
    for (label, bits) in [("p53", 53u32), ("p24", 24)] {
        let cut = 64 - bits;
        match label {
            "p53" => dynasm!(ops ; .arch aarch64 ; p53:),
            _ => dynasm!(ops ; .arch aarch64 ; p24:),
        }
        dynasm!(ops
            ; .arch aarch64
            ; cmp x7, 0
            ; cset x6, ne
            ; orr x5, x6, x2, lsl bits
            ; lsr x2, x2, cut
        );
        round_away(ops);
        dynasm!(ops
            ; .arch aarch64
            ; add x2, x2, x6
            ; tbz x2, bits, >fits
            ; lsr x2, x2, 1
            ; add w10, w10, 1
            ; fits:
            ; lsl x2, x2, cut
            ; b >rounded
        );
    }
    dynasm!(ops
        ; .arch aarch64
        // Past the largest number: the handler's.
        ; rounded:
        ; mov w5, 0x7FFF
        ; cmp w10, w5
        ; b.hs =>slow
        // The double `F80::get_f64` makes of it into X7; outside a
        // double's range the handler's.
        ; sub w5, w10, (16383 - 1023) >> 12, lsl 12
        ; sub w5, w5, (16383 - 1023) & 0xFFF
        ; sub w6, w5, 1
        ; cmp w6, 0x7FD
        ; b.hi =>slow
        ; ubfx x7, x2, 11, 52
        ; orr x7, x7, x5, lsl 52
        // Rounded to nearest, ties to even: up when the 11 bits cut off
        // and the last bit kept come to more than 0x400 (a carry goes on
        // into the exponent).
        ; ubfx x6, x2, 11, 1
        ; and x5, x2, 0x7FF
        ; add x5, x5, x6
        ; cmp x5, 0x400
        ; cinc x7, x7, hi
        ; orr x7, x7, x0, lsl 48
        ; b >store
        ; zero:
        ; lsl x7, x0, 48
        // ST(dst): the 80 bits, their double, and not stale.
        ; store:
        ; orr w0, w0, w10
        ; add x6, x11, x15, lsl 4
        ; str x2, [x6]
        ; str x0, [x6, 8]
        ; str x7, [x12, x15, lsl 3]
        ; strb wzr, [x13, x15]
        ; mov w0, wzr
        ; ret
        ; =>slow
        ; movz w0, 1
        ; ret
    );
}

/// W6 = 1 where `fpu_addsub`'s sum goes up from the part kept in X2, as
/// the rounding in W4 (the control word) says, with the rest in X5 (the
/// bits below the part kept, at its top) and the sign in W0 (0x8000 for
/// a negative sum), else 0: to nearest above a half, or at a half with
/// the part kept odd; down for a negative sum and up for a positive one
/// where anything is left; never chopped. X7 is changed.
fn round_away(ops: &mut Asm) {
    dynasm!(ops
        ; .arch aarch64
        ; ands w6, w4, 0xC00
        ; b.ne >directed
        ; and x6, x2, 1
        ; movz x7, 0x8000, lsl 48
        ; add x7, x7, 1
        ; sub x7, x7, x6
        ; cmp x5, x7
        ; cset w6, hs
        ; b >decided
        ; directed:
        ; lsr w6, w6, 10
        ; add w6, w6, w0, lsr 15
        ; cmp w6, 2
        ; b.ne >keep
        ; cmp x5, 0
        ; cset w6, ne
        ; b >decided
        ; keep:
        ; mov w6, wzr
        ; decided:
    );
}

/// What the sum left out, for `narrow_addsub`, with the operands in D17
/// and D18 and their double sum in D19 (its bits in X7): with part =
/// sum - a, (a - (sum - part)) + (b - part), into D21; X10 its bits
/// shifted up by 1 (0 where it is 0), and X6 its bits xor the sum's (bit
/// 63 set where the exact sum's magnitude is below the double's). D20 is
/// changed.
fn sum_error(ops: &mut Asm) {
    dynasm!(ops
        ; .arch aarch64
        ; fsub d20, d19, d17
        ; fsub d21, d19, d20
        ; fsub d21, d17, d21
        ; fsub d20, d18, d20
        ; fadd d21, d21, d20
        ; fmov x6, d21
        ; lsl x10, x6, 1
        ; eor x6, x6, x7
    );
}

/// W10 = 1 for `narrow_addsub` where the rounding in W4 (the control
/// word) goes away from 0 for the sum whose bits are in X7: down for a
/// negative sum, up for a positive one; else 0.
fn narrow_away(ops: &mut Asm) {
    dynasm!(ops
        ; .arch aarch64
        ; ubfx w10, w4, 10, 2
        ; add x10, x10, x7, lsr 63
        ; cmp x10, 2
        ; cset w10, eq
    );
}

/// `fpu_addsub` where both operands are doubles: the sum
/// `fpu::arithmetic::narrow_sum` gives, case for case, stored as ST(dst)'s
/// double; to `wide` with nothing but X4 to X7, X10 and D17 to D21
/// changed where it gives none, for the 80 bits' sum.
fn narrow_addsub(ops: &mut Asm, wide: DynamicLabel) {
    let (store, zero, p53, p24, round24, check) = (
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
    );
    narrow_operand(ops, 8, 17, wide);
    narrow_operand(ops, 9, 18, wide);
    mov32(ops, 4, layout::fpu::CONTROL as u32);
    dynasm!(ops
        ; .arch aarch64
        ; ldrh w4, [x19, x4]
        // A difference adds b with its sign turned.
        ; cbz w17, >plus
        ; fneg d18, d18
        ; plus:
        ; fadd d19, d17, d18
        ; fmov x7, d19
        // Zero, or a normal double; any other sum is the 80 bits'.
        ; lsl x6, x7, 1
        ; cbz x6, =>zero
        ; lsr x6, x6, 53
        ; sub w6, w6, 1
        ; cmp w6, 0x7FD
        ; b.hi =>wide
        // The precision: 24 bits (0), 53 (2), else 64 (3, and the
        // reserved 1, which rounds the same).
        ; and w5, w4, 0x300
        ; cbz w5, =>p24
        ; cmp w5, 0x200
        ; b.eq =>p53
    );
    // 64 bits: the double sum where it is exact.
    sum_error(ops);
    dynasm!(ops
        ; .arch aarch64
        ; cbz x10, =>store
        ; b =>wide
        // 53 bits: the double sum rounded to nearest; another rounding
        // takes its neighbour on the exact sum's side where that is the
        // way it goes.
        ; =>p53
        ; tst w4, 0xC00
        ; b.eq =>store
    );
    sum_error(ops);
    dynasm!(ops
        ; .arch aarch64
        ; cbz x10, =>store
        ; asr x6, x6, 63
    );
    narrow_away(ops);
    dynasm!(ops
        ; .arch aarch64
        ; add x7, x7, x6
        ; add x7, x7, x10
        ; b =>check
        // 24 bits: a sum with its low 28 bits 0 (a single, or halfway
        // between two) moved to its odd neighbour on the exact sum's side
        // where it isn't exact, which rounds as the exact sum does.
        ; =>p24
        ; tst w7, 0x0FFF_FFFF
        ; b.ne =>round24
    );
    sum_error(ops);
    dynasm!(ops
        ; .arch aarch64
        ; cbz x10, =>round24
        ; asr x6, x6, 63
        ; add x7, x7, x6, lsl 1
        ; add x7, x7, 1
        ; =>round24
        ; tst w4, 0xC00
        ; b.ne >directed
        // To nearest: up from a half, or from a half when the single
        // below is odd.
        ; ubfx x6, x7, 29, 1
        ; add x7, x7, x6
        ; movz w6, 0x0FFF, lsl 16
        ; movk w6, 0xFFFF
        ; add x7, x7, x6
        ; b >cut
        ; directed:
    );
    narrow_away(ops);
    dynasm!(ops
        ; .arch aarch64
        ; neg x10, x10
        ; and x10, x10, 0x1FFF_FFFF
        ; add x7, x7, x10
        ; cut:
        ; and x7, x7, 0xFFFF_FFFF_E000_0000
        // A normal double, or the 80 bits' sum.
        ; =>check
        ; lsl x6, x7, 1
        ; lsr x6, x6, 53
        ; sub w6, w6, 1
        ; cmp w6, 0x7FD
        ; b.hi =>wide
        ; b =>store
        // A zero sum is exact: +0 from two signs (as the host gives it),
        // but -0 rounding down.
        ; =>zero
        ; and w6, w4, 0xC00
        ; cmp w6, 0x400
        ; b.ne =>store
        ; fmov x6, d17
        ; fmov x10, d18
        ; orr x7, x6, x10
        ; and x7, x7, 1 << 63
        // ST(dst): the double alone.
        ; =>store
        ; str x7, [x12, x15, lsl 3]
        ; movz w6, 1
        ; strb w6, [x13, x15]
        ; mov w0, wzr
        ; ret
    );
}

/// Operand W`idx` of `narrow_addsub` (a physical register, or 8 for D16)
/// into D`x`, where it is a double and no more (`FpuRegs::only_double`);
/// to `wide` for an empty register and for 80 bits that hold more or
/// another value. X6 and X7 are changed.
fn narrow_operand(ops: &mut Asm, idx: u8, x: u8, wide: DynamicLabel) {
    let (value, done) = (ops.new_dynamic_label(), ops.new_dynamic_label());
    dynasm!(ops
        ; .arch aarch64
        ; cmp WSP(idx), 8
        ; b.eq =>value
        ; ldrb w6, [x14, X(idx)]
        ; cmp w6, FPU_EMPTY
        ; b.eq =>wide
        ; ldr D(x), [x12, X(idx), lsl 3]
        ; ldrb w6, [x13, X(idx)]
        ; cbnz w6, =>done
        // The 80 bits count: the double's significand (its 53 bits, the
        // integer bit set) where the double is a normal number, and
        // nothing where it is 0.
        ; add x6, x11, X(idx), lsl 4
        ; ldr x6, [x6]
        ; fmov x7, D(x)
        ; lsl x7, x7, 1
        ; cbz x7, >zero
        // A denormal double: the 80 bits may hold more than it.
        ; lsr x7, x7, 53
        ; cbz x7, =>wide
        // Another significand: more bits, or a number just below the
        // least normal double, which rounds up to it.
        ; fmov x7, D(x)
        ; lsl x7, x7, 11
        ; orr x7, x7, 1 << 63
        ; cmp x6, x7
        ; b.eq =>done
        ; b =>wide
        ; zero:
        ; cbnz x6, =>wide
        ; b =>done
        ; =>value
        ; fmov D(x), d16
        ; =>done
    );
}

/// Operand W`idx` of `fpu_addsub` (a physical register, or 8 for D16) into
/// W`hi` (sign << 15 | exponent) and X`man`, as `FpuRegs::get` and
/// `F80::set_f64` make its 80 bits; to `slow` for an empty register, an
/// infinity or a NaN, a denormal, and a format the FPU doesn't take. X6
/// and X7 are changed.
fn f80_operand(ops: &mut Asm, idx: u8, hi: u8, man: u8, slow: DynamicLabel) {
    let (value, stale, loaded, zero) =
        (ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label());
    dynasm!(ops
        ; .arch aarch64
        ; cmp WSP(idx), 8
        ; b.eq =>value
        ; ldrb w6, [x14, X(idx)]
        ; cmp w6, FPU_EMPTY
        ; b.eq =>slow
        ; ldrb w6, [x13, X(idx)]
        ; cbnz w6, =>stale
        ; add x6, x11, X(idx), lsl 4
        ; ldr X(man), [x6]
        ; ldrh W(hi), [x6, 8]
        // An infinity or a NaN (exponent 7FFF) for `F80::add_special`.
        ; mvn w6, W(hi)
        ; tst w6, 0x7FFF
        ; b.eq =>slow
        // The integer bit set with an exponent, or neither and no bits:
        // a denormal, or a format the FPU doesn't take, is the handler's.
        ; tst W(hi), 0x7FFF
        ; cset w6, ne
        ; lsr x7, X(man), 63
        ; cmp w6, w7
        ; b.ne =>slow
        ; cbnz w6, =>loaded
        ; cbnz X(man), =>slow
        ; b =>loaded
        ; =>stale
        ; ldr x7, [x12, X(idx), lsl 3]
        ; b >double
        ; =>value
        ; fmov x7, d16
        // The double's bits in X7.
        ; double:
        ; ubfx X(hi), x7, 52, 11
        ; cbz W(hi), =>zero
        ; cmp WSP(hi), 0x7FF
        ; b.eq =>slow
        ; add WSP(hi), WSP(hi), (16383 - 1023) >> 12, lsl 12
        ; add WSP(hi), WSP(hi), (16383 - 1023) & 0xFFF
        ; lsr x6, x7, 63
        ; orr W(hi), W(hi), w6, lsl 15
        ; lsl X(man), x7, 11
        ; orr XSP(man), X(man), 1 << 63
        ; b =>loaded
        // A zero; a denormal double, a normal number in 80 bits, is the
        // handler's.
        ; =>zero
        ; lsl x6, x7, 1
        ; cbnz x6, =>slow
        ; lsr X(hi), x7, 63
        ; lsl W(hi), W(hi), 15
        ; mov X(man), xzr
        ; =>loaded
    );
}

/// W`reg` = `v`.
fn mov32(ops: &mut Asm, reg: u8, v: u32) {
    dynasm!(ops ; .arch aarch64 ; movz W(reg), v & 0xFFFF);
    if v >> 16 != 0 {
        dynasm!(ops ; .arch aarch64 ; movk W(reg), v >> 16, lsl 16);
    }
}

/// X`reg` = `v`.
fn mov64(ops: &mut Asm, reg: u8, v: u64) {
    let part = |shift: u32| (v >> shift & 0xFFFF) as u32;
    dynasm!(ops ; .arch aarch64 ; movz X(reg), part(0));
    if part(16) != 0 {
        dynasm!(ops ; .arch aarch64 ; movk X(reg), part(16), lsl 16);
    }
    if part(32) != 0 {
        dynasm!(ops ; .arch aarch64 ; movk X(reg), part(32), lsl 32);
    }
    if part(48) != 0 {
        dynasm!(ops ; .arch aarch64 ; movk X(reg), part(48), lsl 48);
    }
}

/// The system register NZCV's encoding, for MRS.
const NZCV: u32 = 0x5A10;

/// FPU register tags.
const FPU_EMPTY: u32 = crate::cpu::FPU_TAG_EMPTY as u32;
const FPU_VALID: u32 = crate::cpu::FPU_TAG_VALID as u32;

/// A TLB entry's size as a shift, and the bits of its offset in its set.
const TLB_ENTRY_SHIFT: u32 = layout::TLB_ENTRY_SIZE.trailing_zeros();
const TLB_INDEX: u32 = ((layout::TLB_SET - 1) << TLB_ENTRY_SHIFT) as u32;
const _: () =
    assert!(layout::TLB_ENTRY_SIZE.is_power_of_two() && layout::TLB_SET.is_power_of_two());

/// Host register of a temporary.
fn r(t: T) -> u8 {
    24 + t.0
}

fn gpr_offset(g: Gpr) -> usize {
    layout::GPR + g.index as usize * 4 + g.high as usize
}

fn seg_field(seg: Seg, field: usize) -> usize {
    layout::SEG + seg as usize * layout::SEG_SIZE + field
}

/// A load or store of a CPU field.
#[derive(Clone, Copy)]
enum Access {
    Ldr8,
    Ldr16,
    Ldr32,
    Ldr64,
    Str8,
    Str16,
    Str32,
    Str64,
}

/// Load or store W/X`reg` from or to the CPU field at `off`: through
/// X19 or X27 where an offset reaches it, else X9 holds the offset.
fn field(ops: &mut Asm, access: Access, reg: u8, off: usize) {
    let (base, rel) = if off < 4096 {
        (CPU, off as u32)
    } else if off >= HI && off - HI < 4096 {
        (HIB, (off - HI) as u32)
    } else if off >= REGS && off - REGS < 4096 {
        (REGSB, (off - REGS) as u32)
    } else {
        mov32(ops, 9, off as u32);
        match access {
            Access::Ldr8 => dynasm!(ops ; .arch aarch64 ; ldrb W(reg), [x19, x9]),
            Access::Ldr16 => dynasm!(ops ; .arch aarch64 ; ldrh W(reg), [x19, x9]),
            Access::Ldr32 => dynasm!(ops ; .arch aarch64 ; ldr W(reg), [x19, x9]),
            Access::Ldr64 => dynasm!(ops ; .arch aarch64 ; ldr X(reg), [x19, x9]),
            Access::Str8 => dynasm!(ops ; .arch aarch64 ; strb W(reg), [x19, x9]),
            Access::Str16 => dynasm!(ops ; .arch aarch64 ; strh W(reg), [x19, x9]),
            Access::Str32 => dynasm!(ops ; .arch aarch64 ; str W(reg), [x19, x9]),
            Access::Str64 => dynasm!(ops ; .arch aarch64 ; str X(reg), [x19, x9]),
        }
        return;
    };
    match access {
        Access::Ldr8 => dynasm!(ops ; .arch aarch64 ; ldrb W(reg), [X(base), rel]),
        Access::Ldr16 => dynasm!(ops ; .arch aarch64 ; ldrh W(reg), [X(base), rel]),
        Access::Ldr32 => dynasm!(ops ; .arch aarch64 ; ldr W(reg), [X(base), rel]),
        Access::Ldr64 => dynasm!(ops ; .arch aarch64 ; ldr X(reg), [X(base), rel]),
        Access::Str8 => dynasm!(ops ; .arch aarch64 ; strb W(reg), [X(base), rel]),
        Access::Str16 => dynasm!(ops ; .arch aarch64 ; strh W(reg), [X(base), rel]),
        Access::Str32 => dynasm!(ops ; .arch aarch64 ; str W(reg), [X(base), rel]),
        Access::Str64 => dynasm!(ops ; .arch aarch64 ; str X(reg), [X(base), rel]),
    }
}

/// Code emitted after the block's instructions, reached from them.
enum Slow {
    /// A memory operand the inline checks didn't take, through
    /// `jit_memref`; a fault goes to `fault`.
    MemRef { at: DynamicLabel, back: DynamicLabel, t: T, desc: u32, fault: DynamicLabel },
    /// One at the linear address in W`addr` whose TLB entry's tag for the
    /// code didn't match, through `Thunk::Paged`.
    Paged { at: DynamicLabel, back: DynamicLabel, t: T, addr: u8, desc: u32, fault: DynamicLabel },
    Load { at: DynamicLabel, back: DynamicLabel, dst: T, m: T, size: u8 },
    /// Where a memory reference's slow paths come back to before a load or
    /// store that takes its handle as RAM's: to `slow` with one that isn't,
    /// else to the RAM access at `ram`.
    Recheck { at: DynamicLabel, m: T, slow: DynamicLabel, ram: DynamicLabel },
    /// An operand of a run (`Gen::ranged`): its range's check failed (from
    /// `miss`, for the first), or it has no address for another reason
    /// (`at`); the operand's address is made (`ea`) where the code hasn't,
    /// and its own check made.
    Ranged {
        at: DynamicLabel,
        miss: Option<DynamicLabel>,
        back: DynamicLabel,
        t: T,
        reg: u8,
        ea: Option<Uop>,
        desc: u32,
        fault: DynamicLabel,
    },
    /// A store that isn't into plain RAM, or is into a block of RAM with
    /// code, through `Thunk::Store1` and on. `lo..hi` are the block's later
    /// bytes.
    Store { at: DynamicLabel, back: DynamicLabel, m: T, src: T, size: u8, lo: u32, hi: u32 },
    /// A sum the inline code leaves to the trampoline's routine
    /// (`Gen::fpu_sum`): from `at`, or from `odd` where the exponent of the
    /// double sum in X7 isn't one the inline code takes, which goes on at
    /// `store` if the sum is 0.
    FpuSum {
        at: DynamicLabel,
        odd: DynamicLabel,
        store: DynamicLabel,
        back: DynamicLabel,
        regs: [u8; 3],
        sub: bool,
        value: Option<(u8, u32)>,
        to: Option<u8>,
    },
    /// An instruction's fault with an exit code of its own (#GP(0), #DE).
    Fault { at: DynamicLabel, code: u32, fail: DynamicLabel },
    /// The instruction is done, and the block stops after it, at `next`,
    /// with exit `code` (STI letting an interrupt through).
    After { at: DynamicLabel, next: u32, code: u32, fail: DynamicLabel },
    /// Instruction `ix` runs through its handler after all (`Uop::Bail`),
    /// with the flags in W28 there (`dirty`), and goes on at `end`.
    /// With `leave`, the block stops after it (`Uop::FpuGuard`).
    Bail { at: DynamicLabel, end: DynamicLabel, ix: usize, dirty: bool, leave: bool },
    /// A store of instruction `ix` hit the rest of the block: it goes on at
    /// `back` where `jit_smc_check` finds the bytes still as translated
    /// but for the watched ones, else it leaves after the instruction, at
    /// `next`, with the flags in W28 (`dirty`) or a recorded operation's
    /// (`lazy`), through `join`.
    Smc {
        at: DynamicLabel,
        back: DynamicLabel,
        ix: usize,
        next: u32,
        dirty: bool,
        lazy: bool,
        join: DynamicLabel,
    },
    /// Link `slot`'s guard didn't find its page in the TLB: if the link is
    /// made, `jit_fetch` looks the page up and the guard checks again from
    /// `back`, or a return within the page the code runs in goes on from
    /// `go`, else the link's `stub`. X1 is the block.
    Fetch {
        at: DynamicLabel,
        back: DynamicLabel,
        go: DynamicLabel,
        stub: DynamicLabel,
        slot: usize,
    },
    /// A memory operand of `size` bytes at physical address `addr` (a
    /// register) that isn't plain RAM: within a page, its handle is that
    /// address with `DEV_BIT`; else it goes on to `slow`, the `MemRef`.
    Dev {
        at: DynamicLabel,
        back: DynamicLabel,
        slow: DynamicLabel,
        t: T,
        addr: u8,
        size: u8,
    },
}

/// A conditional jump the block goes on after (`block::SIDE_EXITS`): its
/// way out where it is taken, at `at`, made after the block's code from
/// what was known at the jump: instruction `ix`, the commit of its
/// counter, where the flags are and the segments loaded.
struct Side {
    at: DynamicLabel,
    ix: usize,
    taken: u32,
    commit: Option<(Gpr, T)>,
    dirty: bool,
    loaded_segs: u8,
}

/// A conditional jump to instruction `to` later in the block
/// (`BlockData::target`), where taken: at `at`, made after the block's
/// code, the counts are brought to where they are at `to` but for the
/// instructions it skips, and the flags to where the code at `to` has
/// them; then on at `entry`. With what was known at the jump, as for a
/// `Side`.
struct Merge {
    at: DynamicLabel,
    ix: usize,
    to: usize,
    commit: Option<(Gpr, T)>,
    dirty: bool,
    synced: i32,
    fpu_cr0_checked: bool,
    fpu_known: u8,
    fpu_doubles: u8,
    fpu_top: Option<u8>,
    fpu_rounding: Option<u8>,
    /// Set where `to` is translated: where its code starts, the counts
    /// and where the flags are.
    entry: Option<(DynamicLabel, i32, bool)>,
}

/// The slow paths, each with the instruction it belongs to.
#[derive(Default)]
struct Slows {
    ix: usize,
    all: Vec<(usize, Slow)>,
}

impl Slows {
    fn push(&mut self, slow: Slow) {
        self.all.push((self.ix, slow));
    }
}

struct Gen<'a> {
    ops: Asm,
    data: &'a BlockData,
    /// Where the block's data pointer is, in the literal after the hot code.
    data_lit: DynamicLabel,
    /// Per instruction: where it stops the block with the exit code in W0
    /// (made where something jumps there), and how far the instruction
    /// count is brought up to date for it. The stops' way out.
    fail: Vec<Option<DynamicLabel>>,
    synced: Vec<i32>,
    fail_tail: DynamicLabel,
    /// The last instruction with a memory operand, and where its faults go
    /// (`memory_fault`).
    fault: Option<(usize, DynamicLabel)>,
    /// Where the instruction being translated ends (made where something
    /// branches there), and per instruction whether the flags are in W28
    /// there.
    end: Option<DynamicLabel>,
    end_dirty: Vec<bool>,
    tail: DynamicLabel,
    /// The prologue's ways out, and where it goes on.
    deadline: DynamicLabel,
    revalidate: DynamicLabel,
    limit: DynamicLabel,
    other_top: DynamicLabel,
    body: DynamicLabel,
    slow: Slows,
    /// The runs of the block's memory operands, that of the operation being
    /// translated, and the address it is still to make (`Uop::Ea`).
    runs: super::ranges::Plan,
    operand: Option<Operand>,
    ea: Option<Uop>,
    /// After a memory reference: its handle, and where its slow paths come
    /// back to, with a handle that may not be RAM's (see `x64::Gen`).
    ram_back: Option<(T, DynamicLabel)>,
    sides: Vec<Side>,
    merges: Vec<Merge>,
    /// Whether exits to a known EIP in the page may be linked, the stubs
    /// of the links used, and their jumps (`Code::sites`).
    link: bool,
    stubs: [Option<DynamicLabel>; LINKS],
    sites: Vec<(u8, u32)>,
    /// The EIP each link to a known one leads to, which its stub puts into
    /// the CPU (`leave`).
    link_eip: [Option<u32>; LINKS],
    /// The instruction being translated.
    ix: usize,
    /// The flags live after each operation, and after the one being
    /// translated; whether the guest's arithmetic flags are in W28, and
    /// were where each instruction may stop (see `x64::Gen`).
    live: Vec<Vec<u32>>,
    live_after: u32,
    /// As `x64::Gen` has them: the operations that record their operands
    /// for the flags only a fault or a store into the block needs, and
    /// where the flags are a recorded operation's.
    record: Vec<Vec<bool>>,
    record_now: bool,
    lazy_start: Vec<bool>,
    lazy_end: Vec<bool>,
    /// Per instruction, whether the code may leave the block before it to
    /// have its pages looked up (`BlockData::next_page_exits`).
    next_page_exits: Vec<bool>,
    join: Vec<Option<DynamicLabel>>,
    dirty: bool,
    dirty_at: Vec<bool>,
    /// What the code is translated for.
    env: super::Env,
    /// Whether CR0 was checked for FPU instructions, and the registers
    /// (ST(i) bit i) known not to be empty, see `x64::Gen::fpu_known`, and
    /// to hold a double alone (`known_doubles`).
    fpu_cr0_checked: bool,
    fpu_known: u8,
    fpu_doubles: u8,
    /// The FPU's stack top where the code being generated runs, if known:
    /// the one the block was translated for (`BlockData::fpu_top`), and
    /// what its operations made of it. `Cpu::fpu_top` always holds it too,
    /// so code that doesn't know it reads it there.
    fpu_top: Option<u8>,
    /// The upper byte of the FPU's control word (precision and rounding),
    /// where it is known to be the one the block was translated for
    /// (`BlockData::fpu_rounding`).
    fpu_rounding: Option<u8>,
    /// The host registers that hold FPU registers' doubles, and per
    /// instruction where it ends; the FPU registers read after each
    /// operation, and after the one being translated (`values`). Calls
    /// keep D8 to D15, so the block forgets them only where a handler or a
    /// routine changes the FPU registers themselves, and where a jump comes
    /// in.
    values: Values,
    values_end: Vec<Values>,
    values_live: Vec<u8>,
    values_after: u8,
    /// The segment registers (bit `Seg`) instructions in the block loaded
    /// so far: their accesses are checked as if they weren't flat.
    loaded_segs: u8,
    /// The top of the REP loop being translated (`Uop::RepStart`).
    rep_top: Option<DynamicLabel>,
    /// The offsets temporaries hold where the operations before made
    /// them constants (`Uop::Const`, or `Uop::Ea` of a displacement).
    known: [Option<u32>; 8],
}

/// A translated block's code, where its links' stubs are in it, and how
/// far behind each instruction the instruction count is (`BlockData::lag`).
pub struct Code {
    pub bytes: Vec<u8>,
    /// Where in the code a block goes on once its count fits before the
    /// deadline (`Engine::run`).
    pub fits: usize,
    /// Where in `bytes` the code starts that seldom runs: the ways out of
    /// the prologue, the links' stubs and the slow paths. It goes into the
    /// cold part of a piece of the code memory (`place`). The 8 bytes before
    /// it are the literal, the address of the block's data, which each run
    /// of the block reads.
    pub cold: usize,
    pub stubs: [Option<usize>; LINKS],
    /// The links' jumps, which go to their stubs: the link, and the jump's
    /// offset in the code (see `patch_link`).
    pub sites: Vec<(u8, u32)>,
    pub lag: Box<[u8]>,
    /// Where the code has the sum of its chunks' generations, and the
    /// address of the block's data (`BlockData::sum_at`, `sum_in_w3`,
    /// `load_sum`).
    pub sum: Option<[usize; 2]>,
}

/// The two instructions that set W3 to a sum of generations.
fn sum_in_w3(sum: u32) -> [u32; 2] {
    // MOVZ W3, #lo; MOVK W3, #hi, LSL #16.
    [0x5280_0003 | (sum & 0xFFFF) << 5, 0x72A0_0003 | (sum >> 16) << 5]
}

/// The two instructions that load it from the block's data instead, whose
/// address is `lit` bytes behind the first one.
fn load_sum(lit: usize) -> [u32; 2] {
    debug_assert!(lit.is_multiple_of(4) && lit < 1 << 20);
    // LDR X1, lit; LDR W3, [X1, #DATA_GEN_SUM].
    [0x5800_0001 | (lit as u32 >> 2) << 5, 0xB940_0023 | (DATA_GEN_SUM as u32 >> 2) << 10]
}

/// Put `sum` into a block's code (`BlockData::sum_at`).
///
/// # Safety
/// As `codemem::patch_running`, with `sum_in_w3`'s instructions at `at`.
pub unsafe fn patch_sum(at: usize, sum: u32) {
    unsafe { patch_pair(at, sum_in_w3(sum)) };
}

/// Have a block's code load the sum from now on, from the block's data,
/// whose address the code has at `lit`.
///
/// # Safety
/// As `patch_sum`, with the data's address at `lit` in the same code.
pub unsafe fn patch_sum_load(at: usize, lit: usize) {
    unsafe { patch_pair(at, load_sum(lit - at)) };
}

/// # Safety
/// As `codemem::patch_running`.
unsafe fn patch_pair(at: usize, words: [u32; 2]) {
    let pair = words[0] as u64 | (words[1] as u64) << 32;
    unsafe { super::codemem::patch_running(at as *mut u8, &pair.to_le_bytes()) };
}

/// The size of a piece of the code memory: a block's conditional branches
/// and literal loads reach 1 MB, from its hot to its cold code.
pub const PIECE: usize = 1 << 20;

impl Code {
    /// The bytes of the hot and the cold code.
    pub fn parts(&self) -> (usize, usize) {
        (self.cold, self.bytes.len() - self.cold)
    }

    /// Move the cold code `delta` bytes further from the hot code than it
    /// is in `bytes`: the branches and literal loads that go from one to the
    /// other, and what the block notes of places in it.
    pub fn place(&mut self, delta: usize) {
        let cold = self.cold;
        // (Not the literal: an address may look like a branch.)
        let hot_code = (0..cold - 8).step_by(4);
        let cold_code = (cold..self.bytes.len()).step_by(4);
        for at in hot_code.chain(cold_code) {
            let word = u32::from_le_bytes(self.bytes[at..at + 4].try_into().unwrap());
            let Some((shift, bits)) = branch_field(word) else {
                continue;
            };
            let mask = (1u32 << bits) - 1;
            let field = word >> shift & mask;
            let rel = ((field << (32 - bits)) as i32 >> (32 - bits)) as isize * 4;
            let to = at.wrapping_add_signed(rel);
            debug_assert!(to < self.bytes.len());
            let rel = match (at < cold, to < cold) {
                (true, false) => rel + delta as isize,
                (false, true) => rel - delta as isize,
                _ => continue,
            };
            let reach = 4isize << (bits - 1);
            assert!(
                (-reach..reach).contains(&rel),
                "{word:08X} to the block's other part"
            );
            let word = word & !(mask << shift) | (rel as u32 >> 2 & mask) << shift;
            self.bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        for stub in self.stubs.iter_mut().flatten() {
            *stub += if *stub < cold { 0 } else { delta };
        }
        for (_, site) in &mut self.sites {
            *site += if (*site as usize) < cold {
                0
            } else {
                delta as u32
            };
        }
    }
}

/// Where an instruction with a target relative to itself has it, in words:
/// the field's lowest bit and its bits. The blocks have no ADR, and their
/// TBZ and TBNZ, which reach 32 KB, stay within the hot or the cold code
/// (a TST and a B.cond go from one to the other).
fn branch_field(word: u32) -> Option<(u32, u32)> {
    if word & 0x7C00_0000 == 0x1400_0000 {
        // B, BL.
        Some((0, 26))
    } else if word & 0xFF00_0000 == 0x5400_0000
        || word & 0x7E00_0000 == 0x3400_0000
        || word & 0x3B00_0000 == 0x1800_0000
    {
        // B.cond; CBZ, CBNZ; LDR of a literal.
        Some((5, 19))
    } else if word & 0x7E00_0000 == 0x3600_0000 {
        // TBZ, TBNZ.
        Some((5, 14))
    } else {
        None
    }
}

/// Point the link jump at `site` (`Code::sites`), a B, at `to`: the code
/// memory is within its reach (128 MB).
pub fn patch_link(mem: &mut super::codemem::CodeMemory, site: *const u8, to: *const u8) {
    let rel = (to as isize - site as isize) >> 2;
    debug_assert!((-(1 << 25)..1 << 25).contains(&rel));
    let b = 0x1400_0000u32 | (rel as u32 & 0x03FF_FFFF);
    mem.patch(site, &b.to_le_bytes());
}

/// Translate a block: each instruction's operations (`items[ix]`), or a
/// call of its interpreter handler (None). With `link`, exits to a known
/// EIP in the block's page go through its links. See `x64::block`, which
/// this follows.
/// Blocks go on into the last 15 bytes of their page, as on x86-64 (see
/// `x64::TAIL`).
pub const TAIL: bool = true;
/// Whether it has the operations of port I/O, STI, RCL/RCR by 1 and
/// string loops.
pub const SYSTEM: bool = true;
/// Whether it has the loads of data segment registers in protected mode
/// (through `jit_load_seg`; in real mode it always has them).
pub const SEGMENTS: bool = true;
/// Whether it has those of FPU instructions.
pub const FPU: bool = true;
/// Not those of MMX and SSE instructions, which go through their
/// handlers.
pub const SIMD: bool = false;
/// Whether its blocks can be for one stack top (`BlockData::fpu_top`).
pub const KNOWN_TOP: bool = true;

/// The runs of the block's memory operands: with paging on and the A20 gate
/// open, those through segments that the block's environment says are flat
/// and no instruction before has loaded, up to an operation whose code
/// always calls a routine (`Gen::called`).
fn runs(data: &BlockData, items: &[Option<Vec<Uop>>], env: &super::Env) -> super::ranges::Plan {
    let bits = env.bits;
    let mut loaded = 0u32;
    let before: Vec<u32> = (0..data.count())
        .map(|ix| {
            let before = loaded;
            if let Some(seg) = super::block::loaded_segment(&data.instrs[ix]) {
                loaded |= 1 << seg as u8;
            }
            before
        })
        .collect();
    let on = bits & super::ENV_PAGING != 0 && bits & super::ENV_A20 != 0;
    let flat = |ix: usize, seg: Seg| {
        on && bits & super::ENV_FLAT << seg as u32 != 0 && before[ix] >> seg as u8 & 1 == 0
    };
    // A sum calls the trampoline's routine each time under a control word
    // that `Gen::fpu_sum` has no inline code for, such as one for 64 bits.
    let sums = !has_inline_sums((env.fpu_control >> 8) as u8);
    let calls = |uop: &Uop| match uop {
        Uop::FAddSt { .. } | Uop::FAddValue { .. } => sums,
        _ => false,
    };
    super::ranges::plan(items, flat, |ix| data.target(ix), calls)
}

pub fn block(data: &BlockData, items: &[Option<Vec<Uop>>], link: bool, env: super::Env) -> Code {
    let mut ops = Asm::new(0);
    let n = data.count();
    let mut labels = || ops.new_dynamic_label();
    let (data_lit, tail, deadline, revalidate, limit, body) = (labels(), labels(), labels(), labels(), labels(), labels());
    let other_top = labels();
    let fail_tail = labels();
    let next_page_exits = data.next_page_exits(env.bits & super::ENV_PAGING != 0);
    let targets = data.targets();
    let exits = data.exits_before(&next_page_exits);
    let plan = super::flags::plan(items, &targets, &exits);
    let values_live = super::values::live_after(items, |ix| targets[ix]);
    let runs = runs(data, items, &env);
    let mut g = Gen {
        ops,
        data,
        data_lit,
        fail: vec![None; n],
        synced: vec![0; n],
        fail_tail,
        fault: None,
        end: None,
        end_dirty: vec![false; n],
        tail,
        deadline,
        revalidate,
        limit,
        other_top,
        body,
        slow: Slows::default(),
        runs,
        operand: None,
        ea: None,
        ram_back: None,
        sides: Vec::new(),
        merges: Vec::new(),
        link,
        stubs: [None; LINKS],
        sites: Vec::new(),
        link_eip: [None; LINKS],
        ix: 0,
        live: plan.live,
        live_after: 0,
        record: plan.record,
        record_now: false,
        lazy_start: plan.lazy_start,
        lazy_end: plan.lazy_end,
        next_page_exits,
        join: vec![None; n],
        // Blocks start with the flags in W28, from the trampoline or the
        // block before.
        dirty: true,
        dirty_at: vec![false; n],
        env,
        fpu_cr0_checked: false,
        fpu_known: 0,
        fpu_doubles: 0,
        fpu_top: data.fpu_top,
        fpu_rounding: data.fpu_rounding,
        values: Values::default(),
        values_end: if values_live.is_empty() { Vec::new() } else { vec![Values::default(); n] },
        values_live,
        values_after: 0,
        loaded_segs: 0,
        rep_top: None,
        known: [None; 8],
    };
    let (fits, sum) = g.prologue(items);
    g.fill_loop();
    let mut synced = 0;
    // Where the FPU instruction's operations start in `values_live`.
    let mut live_at = 0;
    for (ix, item) in items.iter().enumerate() {
        g.ix = ix;
        g.slow.ix = ix;
        g.merge_here(synced);
        g.values.next_instruction();
        g.known = [None; 8];
        match item {
            None => {
                if ix as i32 > synced {
                    g.add_field64(layout::ICOUNT, (ix as i32 - synced) as u32);
                    synced = ix as i32;
                }
                g.synced[ix] = synced;
                g.flags_back();
                g.dirty = false;
                g.check_watched();
                g.check_next_page();
                g.fallback(ix as u32);
                g.fpu_known = 0;
                g.fpu_doubles = 0;
                g.fpu_top = None;
                g.fpu_rounding = None;
                g.values.forget();
                if let Some(seg) = super::block::loaded_segment(&data.instrs[ix]) {
                    g.loaded_segs |= 1 << seg as u8;
                }
            }
            Some(uops) => {
                let port = uops.iter().any(|u| matches!(u, Uop::In { .. } | Uop::Out { .. }));
                let timed = port || uops.iter().any(|u| matches!(u, Uop::Tsc { .. }));
                if timed && ix as i32 > synced {
                    // Devices and RDTSC read the time from the instruction
                    // count.
                    g.add_field64(layout::ICOUNT, (ix as i32 - synced) as u32);
                    synced = ix as i32;
                }
                g.synced[ix] = synced;
                // A REP loop that sets flags keeps them in W28 from the
                // start, as on x86-64.
                if !g.dirty && super::flags::rep_sets_flags(uops) {
                    g.field(Access::Ldr32, 28, layout::FLAGS);
                    g.dirty = true;
                }
                g.dirty_at[ix] = g.dirty;
                g.check_watched();
                g.check_next_page();
                g.check_values();
                // A register or constant a store takes goes before its
                // memory reference, as on x86-64.
                let mut order: Vec<usize> = (0..uops.len()).collect();
                for k in 0..uops.len().saturating_sub(2) {
                    if let (Uop::MemRef { t, .. }, Uop::Get { t: v, .. } | Uop::Const { t: v, .. }, Uop::Store { m, src, .. }) =
                        (uops[k], uops[k + 1], uops[k + 2])
                        && m == t
                        && src == v
                        && v != t
                    {
                        order.swap(k, k + 1);
                    }
                }
                let fpu = super::values::is_fpu(uops);
                for k in order {
                    let uop = &uops[k];
                    g.live_after = g.live[ix][k];
                    g.record_now = g.record[ix][k];
                    if fpu {
                        g.values_after = g.values_live[live_at + k];
                    }
                    g.operand = g.runs.operands[ix][k];
                    if let (Uop::Ea { t, .. }, Some(Uop::MemRef { t: m, .. })) =
                        (*uop, uops.get(k + 1))
                        && t == *m
                        && g.runs.operands[ix][k + 1].is_some_and(|o| !o.first)
                    {
                        // Only the operand's slow path needs the address.
                        g.settle_ram();
                        g.ea = Some(*uop);
                        continue;
                    }
                    if !matches!(*uop, Uop::Load { m, .. } | Uop::Store { m, .. } if g.ram_back.is_some_and(|(t, _)| t == m)) {
                        g.settle_ram();
                    }
                    g.uop(uop);
                    g.fpu_doubles = known_doubles(g.fpu_doubles, uop);
                    if fpu {
                        g.values.keep(g.values_after);
                    }
                }
                if fpu {
                    live_at += uops.len();
                }
                g.settle_ram();
                g.end_dirty[ix] = g.dirty;
                if let Some(end) = g.values_end.get_mut(ix) {
                    *end = g.values;
                }
                if let Some(end) = g.end.take() {
                    dynasm!(g.ops ; .arch aarch64 ; =>end);
                }
                if port {
                    // The port access asked for the block to stop after it.
                    let next = data.eips[ix].wrapping_add(data.instrs[ix].len() as u32);
                    let fail = g.fail();
                    let flags = if g.dirty { EXIT_FLAGS } else { 0 };
                    let go_on = g.ops.new_dynamic_label();
                    dynasm!(g.ops ; .arch aarch64 ; ldrb w0, [x20, CTX_AFTER as u32] ; cbz w0, =>go_on ; strb wzr, [x20, CTX_AFTER as u32]);
                    g.mov32(1, next);
                    g.field(Access::Str32, 1, layout::EIP);
                    if flags != 0 {
                        g.mov32(1, flags);
                        dynasm!(g.ops ; .arch aarch64 ; orr w0, w0, w1);
                    }
                    dynasm!(g.ops ; .arch aarch64 ; b =>fail ; =>go_on);
                }
                if uops.iter().any(|u| matches!(u, Uop::Store { .. })) {
                    // A store hit the rest of the block: leave after this
                    // instruction, unless it changed only watched bytes.
                    let next = data.eips[ix].wrapping_add(data.instrs[ix].len() as u32);
                    g.fail();
                    let join = *g.join[ix].get_or_insert_with(|| g.ops.new_dynamic_label());
                    let (at, back) = (g.ops.new_dynamic_label(), g.ops.new_dynamic_label());
                    dynasm!(g.ops ; .arch aarch64 ; cbnz w23, =>at ; =>back);
                    let (dirty, lazy) = (g.dirty, g.lazy_end[ix]);
                    g.slow.push(Slow::Smc {
                        at,
                        back,
                        ix,
                        next,
                        dirty,
                        lazy,
                        join,
                    });
                }
            }
        }
    }
    // A block that ran out of length goes on at the next instruction (a
    // handler sets EIP itself).
    let last = n - 1;
    let next = data.eips[last].wrapping_add(data.instrs[last].len() as u32);
    // After one that leaves an interrupt shadow, the execution loop runs
    // the next instruction, which ends it.
    g.link = link && !super::block::shadows(&data.instrs[last]);
    match &items[last] {
        Some(u) if !u.iter().any(|u| matches!(u, Uop::Exit { .. } | Uop::ExitIf { .. } | Uop::FarExit)) => g.leave(Some(next), 0, true),
        None if !super::block::ends_block(&data.instrs[last]) => g.leave(Some(next), 0, false),
        None if g.link && super::block::far_transfer(&data.instrs[last]) => g.far_returned(),
        _ => {}
    }
    g.link = link;
    // The end: the counts, and back to the execution loop. The code that
    // branches here has put the flags back.
    dynasm!(g.ops ; .arch aarch64 ; =>tail);
    g.dirty = false;
    g.leave(None, 0, false);
    // The conditional jumps the block went on after, where taken.
    for (k, side) in std::mem::take(&mut g.sides).into_iter().enumerate() {
        dynasm!(g.ops ; .arch aarch64 ; =>side.at);
        (g.ix, g.dirty, g.loaded_segs) = (side.ix, side.dirty, side.loaded_segs);
        g.taken(side.taken, side.commit, SIDE_LINK + k);
    }
    for merge in std::mem::take(&mut g.merges) {
        g.jump_in(merge);
    }
    // The literal, which the prologue reads, is hot too. (The hot code goes
    // to a multiple of 16, which keeps it aligned.)
    let data_ptr = data as *const BlockData as u64;
    dynasm!(g.ops
        ; .arch aarch64
        ; .align 8
        ; =>data_lit
        ; .u64 data_ptr
    );
    let cold = g.ops.offset().0;
    // (What the slow paths run for is long past.)
    g.fpu_top = None;
    g.fpu_rounding = None;
    g.epilogue();
    let stubs = g.stubs.map(|s| s.map(|l| g.ops.labels().resolve_dynamic(l).expect("stub").0));
    let lit = g.ops.labels().resolve_dynamic(data_lit).expect("the data's address").0;
    let sum = sum.map(|at| [at, lit]);
    let lag = g.synced.iter().enumerate().map(|(ix, &synced)| (ix as i32 - synced) as u8).collect();
    let sites = std::mem::take(&mut g.sites);
    Code { bytes: g.ops.finalize().expect("block"), fits, cold, stubs, sites, lag, sum }
}

impl Gen<'_> {
    fn mov32(&mut self, reg: u8, v: u32) {
        mov32(&mut self.ops, reg, v);
    }

    /// See `field`.
    fn field(&mut self, access: Access, reg: u8, off: usize) {
        field(&mut self.ops, access, reg, off);
    }

    /// In real mode, unless loading segment register `seg` changes only its
    /// selector and base (`Cpu::load_seg_real` once it is a data-like
    /// segment) and not whether it is flat (a segment with a 4 GB limit,
    /// as HIMEM leaves them, with base 0: the block's environment has
    /// that), run the instruction through its handler (and with `leave`,
    /// stop the block after it). The selector is in `sel` (or not known
    /// yet: then no segment with a 4 GB limit). Where the block's
    /// environment has the register big (`big_load`), the load may make
    /// it flat or not, which the caller notes (`note_big_load`). In
    /// virtual-8086 mode the same, unless the register has the 64 KB
    /// level-3 segment that `Cpu::load_seg_v86` keeps (never flat), as
    /// every load there leaves.
    fn real_load(&mut self, seg: Seg, sel: Option<T>, leave: bool) {
        let at = self.ops.new_dynamic_label();
        if self.env.bits & super::ENV_V86 != 0 {
            self.field(Access::Ldr16, 0, seg_field(seg, layout::SEG_ATTR));
            dynasm!(self.ops ; .arch aarch64 ; cmp w0, layout::AR_DATA_RW_V86 as u32 ; b.ne =>at);
            self.field(Access::Ldr32, 0, seg_field(seg, layout::SEG_LIMIT));
            dynasm!(self.ops ; .arch aarch64 ; movz w1, 0xFFFF ; cmp w0, w1 ; b.ne =>at);
            self.bail_load(at, leave);
            return;
        }
        self.field(Access::Ldr8, 0, seg_field(seg, layout::SEG_ATTR));
        dynasm!(self.ops ; .arch aarch64 ; cmp w0, layout::AR_DATA_RW as u32 & 0xFF ; b.ne =>at);
        self.field(Access::Ldr8, 0, seg_field(seg, layout::SEG_RIGHTS));
        dynasm!(self.ops ; .arch aarch64 ; cmp w0, (layout::RIGHT_READ | layout::RIGHT_WRITE) as u32 ; b.ne =>at);
        self.field(Access::Ldr32, 0, seg_field(seg, layout::SEG_LO));
        dynasm!(self.ops ; .arch aarch64 ; cbnz w0, =>at);
        self.field(Access::Ldr32, 0, seg_field(seg, layout::SEG_HI));
        dynasm!(self.ops ; .arch aarch64 ; cmn w0, 1);
        match sel {
            None => dynasm!(self.ops ; .arch aarch64 ; b.eq =>at),
            Some(_) if self.big_load(seg) => dynasm!(self.ops ; .arch aarch64 ; b.ne =>at),
            Some(t) => {
                let plain = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; b.ne =>plain);
                self.field(Access::Ldr32, 0, seg_field(seg, layout::SEG_BASE));
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cbz w0, =>at
                    ; tst W(r(t)), 0xFFFF
                    ; b.eq =>at
                    ; =>plain
                );
            }
        }
        self.bail_load(at, leave);
    }

    /// Whether the block's environment has segment register `seg` big
    /// in real mode (see `x64::Gen::big_load`).
    fn big_load(&self, seg: Seg) -> bool {
        let bits = self.env.bits;
        bits & super::ENV_V86 == 0 && bits & super::ENV_BIG << seg as u32 != 0
    }

    /// After a load of big segment register `seg` in real mode, with its
    /// new base in W0: whether it is flat now goes into the context, and
    /// the rest of the block checks its accesses as a segment's that isn't
    /// flat (see `x64::Gen::note_big_load`).
    fn note_big_load(&mut self, seg: Seg) {
        let bit = super::ENV_FLAT << seg as u32;
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr w1, [x20, CTX_FLAT as u32]
            ; and w1, w1, !bit
            ; cbnz w0, >based
            ; orr w1, w1, bit
            ; based:
            ; str w1, [x20, CTX_FLAT as u32]
        );
        self.loaded_segs |= 1 << seg as u8;
    }

    /// The handler's call for `real_load`'s instruction at `at`.
    fn bail_load(&mut self, at: DynamicLabel, leave: bool) {
        let end = self.end();
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave });
    }

    /// Store the `size` bytes of `src` into RAM at handle `m`.
    fn store_ram(&mut self, m: T, src: T, size: u8) {
        let (m_, s) = (r(m), r(src));
        match size {
            1 => dynasm!(self.ops ; .arch aarch64 ; strb W(s), [x21, X(m_)]),
            2 => dynasm!(self.ops ; .arch aarch64 ; strh W(s), [x21, X(m_)]),
            _ => dynasm!(self.ops ; .arch aarch64 ; str W(s), [x21, X(m_)]),
        }
    }

    /// X`reg` = the address of the CPU's field at `off`.
    fn cpu_addr(&mut self, reg: u8, off: usize) {
        if off < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; add XSP(reg), x19, off as u32);
        } else if off >= REGS && off - REGS < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; add XSP(reg), x29, (off - REGS) as u32);
        } else {
            self.mov32(reg, off as u32);
            dynasm!(self.ops ; .arch aarch64 ; add X(reg), x19, X(reg));
        }
    }

    /// ST(i)'s physical number, where the stack top is known.
    fn fpu_reg(&self, i: u8) -> Option<usize> {
        self.fpu_top.map(|top| ((top + i) & 7) as usize)
    }

    /// Note that the operation moves the stack top by `n` (-1 for a push).
    /// The new one, where it is known, for the caller to store in the CPU.
    fn fpu_move_top(&mut self, n: i8) -> Option<usize> {
        self.fpu_top = self.fpu_top.map(|top| top.wrapping_add_signed(n) & 7);
        self.fpu_reg(0)
    }

    /// D`x` = the double of the register with physical number `p`.
    fn fpu_ldr(&mut self, x: u8, p: usize) {
        let at = (layout::fpu::F64 - REGS + 8 * p) as u32;
        dynasm!(self.ops ; .arch aarch64 ; ldr D(x), [x29, at]);
    }

    /// That register's double = D`x`.
    fn fpu_str(&mut self, x: u8, p: usize) {
        let at = (layout::fpu::F64 - REGS + 8 * p) as u32;
        dynasm!(self.ops ; .arch aarch64 ; str D(x), [x29, at]);
    }

    /// Store `value` in the CPU's byte at `off`. W4 is changed.
    fn set_byte(&mut self, off: usize, value: u32) {
        let reg = if value == 0 { 31 } else { 4 };
        if value != 0 {
            dynasm!(self.ops ; .arch aarch64 ; movz w4, value);
        }
        self.field(Access::Str8, reg, off);
    }

    /// Store the known stack top `p` in the CPU. W4 is changed.
    fn set_top(&mut self, p: usize) {
        let reg = if p == 0 { 31 } else { 4 };
        if p != 0 {
            dynasm!(self.ops ; .arch aarch64 ; movz w4, p as u32);
        }
        self.field(Access::Str64, reg, layout::fpu::TOP);
    }

    /// W`reg` = ST(i)'s physical number.
    fn fpu_phys(&mut self, reg: u8, i: u8) {
        if let Some(p) = self.fpu_reg(i) {
            dynasm!(self.ops ; .arch aarch64 ; movz W(reg), p as u32);
            return;
        }
        self.field(Access::Ldr64, reg, layout::fpu::TOP);
        if i != 0 {
            dynasm!(self.ops ; .arch aarch64 ; add WSP(reg), WSP(reg), i as u32 ; and WSP(reg), W(reg), 7);
        }
    }

    /// Give FPU register W`phys` (a physical number) the double in D`x`,
    /// its 80 bits to be made from it (`f80::FpuRegs`). X2 is changed.
    fn fpu_store(&mut self, phys: u8, x: u8) {
        self.cpu_addr(2, layout::fpu::F64);
        dynasm!(self.ops ; .arch aarch64 ; str D(x), [x2, X(phys), lsl 3]);
        self.cpu_addr(2, layout::fpu::STALE);
        dynasm!(self.ops ; .arch aarch64 ; movz w4, 1 ; strb w4, [x2, X(phys)]);
    }

    /// D`host` = ST(i)'s double, from the CPU. X1 and X2 are changed.
    fn fpu_load(&mut self, host: u8, i: u8) {
        if let Some(p) = self.fpu_reg(i) {
            return self.fpu_ldr(host, p);
        }
        self.fpu_phys(1, i);
        self.cpu_addr(2, layout::fpu::F64);
        dynasm!(self.ops ; .arch aarch64 ; ldr D(host), [x2, x1, lsl 3]);
    }

    /// Where the tests ask for it (`DynState::check_fpu_values`), before an
    /// instruction: every host register that is kept for an ST(i) holds the
    /// double the `Cpu` has, one that is marked as a single's value is one,
    /// and every ST(i) in `fpu_doubles` is stale (its stores leave the mark
    /// as it is). The host's flags stay as they are. X0 to X5, X16, D17 and
    /// D18 are changed.
    fn check_values(&mut self) {
        if !self.env.check_values {
            return;
        }
        let kept: Vec<(u8, u8)> = (0..8).filter_map(|i| Some((i, self.values.st(i)?))).collect();
        for (i, host) in kept {
            self.fpu_load(17, i);
            dynasm!(self.ops ; .arch aarch64 ; fmov x4, D(host) ; fmov x5, d17 ; eor x1, x4, x5);
            self.value_check(i, super::helpers::DIFFERS);
            if self.values.st_single(i) {
                // (A NaN's way through a single makes it quiet, which a
                // loaded one is already.)
                dynasm!(self.ops
                    ; .arch aarch64
                    ; fcvt s18, D(host)
                    ; fcvt d18, s18
                    ; fmov x1, d18
                    ; eor x1, x1, x4
                );
                self.value_check(i, super::helpers::NOT_A_SINGLE);
            }
        }
        let doubles = self.fpu_doubles;
        for i in (0..8).filter(|i| doubles >> i & 1 != 0) {
            if let Some(p) = self.fpu_reg(i) {
                self.field(Access::Ldr8, 1, layout::fpu::STALE + p);
            } else {
                self.fpu_phys(1, i);
                self.cpu_addr(2, layout::fpu::STALE);
                dynasm!(self.ops ; .arch aarch64 ; ldrb w1, [x2, x1]);
            }
            dynasm!(self.ops ; .arch aarch64 ; eor x1, x1, 1);
            self.value_check(i, super::helpers::NOT_STALE);
        }
    }

    /// Report `what` for ST(i) (`value_differs`, with X4 and X5) unless X1
    /// is 0.
    fn value_check(&mut self, i: u8, what: u32) {
        let same = self.ops.new_dynamic_label();
        dynasm!(self.ops ; .arch aarch64 ; cbz x1, =>same ; mov x0, x20);
        self.mov32(1, self.data.eips[self.ix]);
        self.mov32(2, i as u32);
        self.mov32(3, what);
        let report: extern "C" fn(*mut JitCtx, u32, u32, u32, u64, u64) =
            super::helpers::value_differs;
        mov64(&mut self.ops, 16, report as usize as u64);
        dynasm!(self.ops ; .arch aarch64 ; blr x16);
        // (It comes back: the block goes on to where it returns to Rust.)
        self.called();
        dynasm!(self.ops ; .arch aarch64 ; =>same);
    }

    /// The host register with ST(i)'s double, loaded if none has it. X1 and
    /// X2 are changed where it is.
    fn value(&mut self, i: u8) -> u8 {
        self.values.st(i).unwrap_or_else(|| {
            let host = self.values.free();
            self.fpu_load(host, i);
            self.values.set_st(i, host, false);
            host
        })
    }

    /// The host registers of a's and b's doubles, and the one for the
    /// result of an operation on them, which is a's from here on: a's own
    /// where no ST(i) read later has it. (Where b is a, its register is the
    /// result's too, and `b` still names it: read it before the operation.)
    fn fpu_operands(&mut self, a: X, b: X) -> (u8, u8, u8) {
        let (from, b) = (self.values.x(a).0, self.values.x(b).0);
        self.values.keep(self.values_after);
        let shared = self.values.shared(from);
        let to = if shared { self.values.free() } else { from };
        self.values.set_x(a, to, false);
        (to, from, b)
    }

    /// Give ST(i) the double in D`x`, as `fpu_store`. X1, X2 and W4 are
    /// changed.
    fn fpu_store_st(&mut self, i: u8, x: u8) {
        if let Some(p) = self.fpu_reg(i) {
            self.fpu_str(x, p);
            // (A register known to hold a double alone is stale.)
            if self.fpu_doubles >> i & 1 == 0 {
                self.set_byte(layout::fpu::STALE + p, 1);
            }
            return;
        }
        self.fpu_phys(1, i);
        self.fpu_store(1, x);
    }

    /// Tag FPU register W`phys` `tag`. X2 and W4 are changed.
    fn fpu_tag(&mut self, phys: u8, tag: u32) {
        self.cpu_addr(2, layout::fpu::TAGS);
        dynasm!(self.ops ; .arch aarch64 ; movz w4, tag ; strb w4, [x2, X(phys)]);
    }

    /// Copy FPU register W`src` into W`dst` (physical numbers): the double,
    /// which is D`x`'s, whether its 80 bits are stale, and the 80 bits.
    fn fpu_move(&mut self, src: u8, dst: u8, x: u8) {
        self.cpu_addr(2, layout::fpu::F64);
        dynasm!(self.ops ; .arch aarch64 ; str D(x), [x2, X(dst), lsl 3]);
        self.cpu_addr(2, layout::fpu::STALE);
        dynasm!(self.ops ; .arch aarch64 ; ldrb w4, [x2, X(src)] ; strb w4, [x2, X(dst)]);
        self.cpu_addr(2, layout::fpu::X80);
        dynasm!(self.ops
            ; .arch aarch64
            ; lsl w4, W(src), 4
            ; lsl w5, W(dst), 4
            ; ldr q16, [x2, x4]
            ; str q16, [x2, x5]
        );
    }

    /// IN or OUT of `size` bytes at port `port` through `jit_port`, as
    /// x86-64's: its value into (or from) t; a fault or panic leaves.
    fn port_io(&mut self, out: bool, size: u8, port: Src, t: T) {
        let fail = self.fail();
        let desc = out as u32 | (size as u32) << 1 | (self.ix as u32) << 8;
        let lit = self.data_lit;
        match port {
            Src::Imm(p) => self.mov32(4, p),
            Src::T(p) => dynasm!(self.ops ; .arch aarch64 ; mov w4, W(r(p))),
        }
        if out {
            dynasm!(self.ops ; .arch aarch64 ; mov w5, W(r(t)));
        }
        dynasm!(self.ops ; .arch aarch64 ; mov x0, x19 ; mov x1, x20 ; ldr x2, =>lit);
        self.mov32(3, desc);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr x16, [x20, CTX_PORT as u32]
            ; blr x16
        );
        self.called();
        dynasm!(self.ops
            ; .arch aarch64
            ; lsr x9, x0, 32
            ; cbz x9, >done
            ; mov w0, w9
            ; b =>fail
            ; done:
        );
        if !out {
            dynasm!(self.ops ; .arch aarch64 ; mov W(r(t)), w0);
        }
    }

    /// `Uop::FAddSt` (`value` None) and `Uop::FAddValue` (the double's host
    /// register and the kind): ST(dst) = ST(a) + ST(b), or - with `sub`, 8
    /// for the value. The common case of `x64::Gen::fpu_sum` inline, under
    /// the same control words: both operands registers that aren't empty
    /// and whose doubles are their values, or the value, and a sum that is
    /// 0 or a normal double (to 24 bits to nearest, a double from 2^-126 to
    /// below 2^127, which rounds as to a single). The routine
    /// (`fpu_sum_call`, after the block's code) does the rest, before
    /// anything has changed in the CPU.
    fn fpu_sum(&mut self, regs: [u8; 3], sub: bool, value: Option<(u8, u32)>) {
        // Precision 24 (0) or 53 (2) bits, rounding to nearest (0) or
        // toward zero (0xC).
        let rounding = (self.env.fpu_control >> 8) as u32;
        let (p24, chop) = match rounding & 0xF {
            0 => (true, false),
            2 => (false, false),
            0xC => (true, true),
            0xE => (false, true),
            _ => {
                let to = self.fpu_sum_host(regs[2]);
                return self.fpu_sum_call(regs, sub, value, to);
            }
        };
        let mut label = || self.ops.new_dynamic_label();
        let (at, odd, store, back) = (label(), label(), label(), label());
        if self.fpu_rounding.is_none() {
            self.field(Access::Ldr8, 4, layout::fpu::CONTROL + 1);
            dynasm!(self.ops ; .arch aarch64 ; cmp w4, rounding ; b.ne =>at);
        }
        // The physical registers of a and b in X1 (ST(0)), X3 and X5, unless
        // they are known: not empty, and their doubles their values, as
        // `narrow_operand` takes them.
        if self.fpu_top.is_none() {
            self.field(Access::Ldr64, 1, layout::fpu::TOP);
        }
        let [a, b, dst] = regs;
        let mut phys = [1u8; 2];
        for (k, i) in [a, b].into_iter().enumerate() {
            if i == 8 {
                continue;
            }
            if let Some(p) = self.fpu_reg(i) {
                if self.fpu_known >> i & 1 == 0 {
                    self.field(Access::Ldr8, 4, layout::fpu::TAGS + p);
                    dynasm!(self.ops ; .arch aarch64 ; cmp w4, FPU_EMPTY ; b.eq =>at);
                }
                if self.fpu_doubles >> i & 1 == 0 {
                    self.field(Access::Ldr8, 4, layout::fpu::STALE + p);
                    dynasm!(self.ops ; .arch aarch64 ; cbz w4, =>at);
                }
                continue;
            }
            if i != 0 {
                phys[k] = 3 + 2 * k as u8;
                dynasm!(self.ops ; .arch aarch64 ; add WSP(phys[k]), w1, i as u32 ; and WSP(phys[k]), W(phys[k]), 7);
            }
            if self.fpu_known >> i & 1 == 0 {
                self.cpu_addr(2, layout::fpu::TAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldrb w4, [x2, X(phys[k])]
                    ; cmp w4, FPU_EMPTY
                    ; b.eq =>at
                );
            }
            if self.fpu_doubles >> i & 1 == 0 {
                self.cpu_addr(2, layout::fpu::STALE);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldrb w4, [x2, X(phys[k])]
                    ; cbz w4, =>at
                );
            }
        }
        if self.fpu_top.is_none() {
            self.cpu_addr(2, layout::fpu::F64);
        }
        let mut from = [17u8, 18];
        for (k, i) in [a, b].into_iter().enumerate() {
            let host = if i == 8 { value.map(|v| v.0) } else { self.values.st(i) };
            match (host, self.fpu_reg(i)) {
                (Some(host), _) => from[k] = host,
                (None, Some(p)) => self.fpu_ldr(from[k], p),
                (None, None) => dynasm!(self.ops
                    ; .arch aarch64
                    ; ldr D(from[k]), [x2, X(phys[k]), lsl 3]
                ),
            }
        }
        // The operands' registers, one of which the sum's may be, aren't
        // used after the sum: the routine takes them from the CPU, and a
        // value's stays its own. (Chopping needs them for longer.)
        let host = (!chop).then(|| self.fpu_sum_host(dst)).flatten();
        // The sum. Rounding to nearest leaves it in a floating-point
        // register, and X7 is only for the checks: a Cortex-A72 takes 4
        // cycles for a sum, and 5 for a move each way between the integer
        // and the floating-point registers (its Software Optimization
        // Guide, 3.10 and 3.11), which the next instruction would wait for.
        let sum = if p24 { 19 } else { host.unwrap_or(19) };
        if sub {
            dynasm!(self.ops ; .arch aarch64 ; fsub D(sum), D(from[0]), D(from[1]));
        } else {
            dynasm!(self.ops ; .arch aarch64 ; fadd D(sum), D(from[0]), D(from[1]));
        }
        // A zero sum is exact, with the sign that rounding to nearest and
        // chopping give; any other but a normal double is the routine's.
        // So is, to 24 bits to nearest, one that is no normal single or that
        // rounding up may take out of them.
        let (first, last) = if p24 && !chop {
            (1023 - 126, 253 - 1)
        } else {
            (1, 0x7FD)
        };
        dynasm!(self.ops
            ; .arch aarch64
            ; fmov x7, D(sum)
            ; ubfx x6, x7, 52, 11
            ; sub w6, w6, first
            ; cmp w6, last
            ; b.hi =>odd
        );
        if chop {
            // The exact sum chopped at 53 bits: one less where it is nearer
            // to zero than the double sum. And that chopped at 24, which is
            // the same without the step where any of the low 29 bits is set.
            if p24 {
                dynasm!(self.ops ; .arch aarch64 ; tst w7, 0x1FFF_FFFF ; b.ne >cut);
            }
            if from[0] != 17 {
                dynasm!(self.ops ; .arch aarch64 ; fmov d17, D(from[0]));
            }
            if sub {
                dynasm!(self.ops ; .arch aarch64 ; fneg d18, D(from[1]));
            } else if from[1] != 18 {
                dynasm!(self.ops ; .arch aarch64 ; fmov d18, D(from[1]));
            }
            sum_error(&mut self.ops);
            dynasm!(self.ops
                ; .arch aarch64
                ; asr x6, x6, 63
                ; cmp x10, 0
                ; csel x6, x6, xzr, ne
                ; add x7, x7, x6
            );
            if p24 {
                dynasm!(self.ops ; .arch aarch64 ; cut: ; and x7, x7, 0xFFFF_FFFF_E000_0000);
            }
        } else if p24 {
            // One halfway between two sums of 24 bits is the routine's
            // (`narrow_addsub`'s `p24`), and others round as to a single.
            dynasm!(self.ops
                ; .arch aarch64
                ; eor w6, w7, 0x1000_0000
                ; tst w6, 0x1FFF_FFFF
                ; b.eq =>at
            );
        }
        // ST(dst), which is a or b: the double alone. Its register is stale
        // already, as the check of the operands found.
        let slot = if dst == a { phys[0] } else { phys[1] };
        dynasm!(self.ops ; .arch aarch64 ; =>store);
        let to = if chop {
            match self.fpu_reg(dst) {
                Some(p) => self.field(Access::Str64, 7, layout::fpu::F64 + 8 * p),
                None => dynasm!(self.ops ; .arch aarch64 ; str x7, [x2, X(slot), lsl 3]),
            }
            let to = self.fpu_sum_host(dst);
            if let Some(to) = to {
                dynasm!(self.ops ; .arch aarch64 ; fmov D(to), x7);
            }
            to
        } else {
            let from = host.unwrap_or(19);
            if p24 {
                dynasm!(self.ops ; .arch aarch64 ; fcvt s18, d19 ; fcvt D(from), s18);
            }
            match self.fpu_reg(dst) {
                Some(p) => self.fpu_str(from, p),
                None => dynasm!(self.ops ; .arch aarch64 ; str D(from), [x2, X(slot), lsl 3]),
            }
            host
        };
        dynasm!(self.ops ; .arch aarch64 ; =>back);
        self.slow.push(Slow::FpuSum { at, odd, store, back, regs, sub, value, to });
    }

    /// The host register for a sum in ST(dst), if that is read later.
    fn fpu_sum_host(&mut self, dst: u8) -> Option<u8> {
        self.values.keep(self.values_after & !(1 << dst));
        let to = (self.values_after >> dst & 1 != 0).then(|| self.values.free());
        if let Some(to) = to {
            self.values.set_st(dst, to, false);
        }
        to
    }

    /// The sum of `fpu_sum` through the trampoline's routine, and where it
    /// has none, through `jit_fpu_reg_op` or `jit_fpu_addsub_value`: in the
    /// CPU, and in D`to`.
    fn fpu_sum_call(
        &mut self,
        regs: [u8; 3],
        sub: bool,
        value: Option<(u8, u32)>,
        to: Option<u8>,
    ) {
        if let Some((x, _)) = value {
            dynasm!(self.ops ; .arch aarch64 ; fmov d16, D(x));
        }
        self.fpu_addsub(regs, sub);
        dynasm!(self.ops ; .arch aarch64 ; cbz w0, >addsub_kept);
        match value {
            None => {
                let [a, b, dst] = regs.map(|r| r as u32);
                self.fpu_op(dst | a << 4 | b << 8 | (sub as u32) << 12, None);
            }
            Some((x, kind)) => {
                dynasm!(self.ops ; .arch aarch64 ; fmov d0, D(x) ; mov x0, x19 ; mov x1, x20);
                self.mov32(2, kind);
                dynasm!(self.ops ; .arch aarch64 ; ldr x16, [x20, (CTX_FPU + 8) as u32] ; blr x16);
                self.called();
            }
        }
        if let Some(to) = to {
            self.fpu_load(to, regs[2]);
            dynasm!(self.ops ; .arch aarch64 ; b >addsub_done);
        }
        dynasm!(self.ops ; .arch aarch64 ; addsub_kept:);
        if let Some(to) = to {
            dynasm!(self.ops ; .arch aarch64 ; fmov D(to), x7 ; addsub_done:);
        }
    }

    /// Call the trampoline's `fpu_addsub` for ST(dst) = ST(a) + ST(b) (or
    /// minus, with `sub`), of `regs` = [a, b, dst] (8 for the double in D16):
    /// W0 is 0 where it did, else the handler's call is to follow.
    fn fpu_addsub(&mut self, regs: [u8; 3], sub: bool) {
        if self.fpu_top.is_none() {
            self.field(Access::Ldr64, 4, layout::fpu::TOP);
        }
        for (reg, i) in regs.into_iter().enumerate() {
            if let (Some(p), 0..8) = (self.fpu_reg(i), i) {
                dynasm!(self.ops ; .arch aarch64 ; movz W(reg as u8), p as u32);
                continue;
            }
            match i {
                8 => dynasm!(self.ops ; .arch aarch64 ; movz W(reg as u8), 8),
                0 => dynasm!(self.ops ; .arch aarch64 ; mov W(reg as u8), w4),
                _ => dynasm!(self.ops ; .arch aarch64 ; add WSP(reg as u8), w4, i as u32 ; and WSP(reg as u8), W(reg as u8), 7),
            }
        }
        dynasm!(self.ops
            ; .arch aarch64
            ; movz w3, sub as u32
            ; ldr x16, [x20, (CTX_FPU + 32) as u32]
            ; blr x16
        );
        self.called();
    }

    /// Call `jit_far_call` with its arguments in W2-W4.
    fn far_call(&mut self) {
        dynasm!(self.ops
            ; .arch aarch64
            ; mov x0, x19
            ; mov x1, x20
            ; ldr x16, [x20, CTX_FAR_CALL as u32]
            ; blr x16
        );
        self.called();
    }

    /// FCHS (`flip`) or FABS: ST(0)'s sign changed or cleared, in its double
    /// and, unless they are known to be stale, in its 80 bits, as
    /// `FpuRegs::neg` and `abs` do it. C1 is cleared. A single stays one.
    /// X1, X2 and W4 are changed.
    fn fpu_sign(&mut self, flip: bool) {
        // The byte of the 80 bits that has the sign.
        const SIGN: usize = layout::fpu::X80 + 9;
        const C1: u32 = 0x200;
        let from = self.value(0);
        let single = self.values.st_single(0);
        let host = self.values.free();
        self.values.set_st(0, host, single);
        if flip {
            dynasm!(self.ops ; .arch aarch64 ; fneg D(host), D(from));
        } else {
            dynasm!(self.ops ; .arch aarch64 ; fabs D(host), D(from));
        }
        let top = self.fpu_reg(0);
        if let Some(p) = top {
            self.fpu_str(host, p);
        } else {
            self.fpu_phys(1, 0);
            self.cpu_addr(2, layout::fpu::F64);
            dynasm!(self.ops ; .arch aarch64 ; str D(host), [x2, x1, lsl 3]);
        }
        if self.fpu_doubles & 1 == 0 {
            if let Some(p) = top {
                self.cpu_addr(2, SIGN + 16 * p);
            } else {
                self.cpu_addr(2, SIGN);
                dynasm!(self.ops ; .arch aarch64 ; add x2, x2, x1, lsl 4);
            }
            dynasm!(self.ops ; .arch aarch64 ; ldrb w4, [x2]);
            if flip {
                dynasm!(self.ops ; .arch aarch64 ; eor w4, w4, 0x80);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; and w4, w4, 0x7F);
            }
            dynasm!(self.ops ; .arch aarch64 ; strb w4, [x2]);
        }
        self.cpu_addr(2, layout::fpu::FLAGS);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldrh w4, [x2]
            ; movz w1, C1
            ; bic w4, w4, w1
            ; strh w4, [x2]
        );
    }

    /// Call `jit_fpu_reg_op` with `desc` and the handle in `arg`.
    fn fpu_op(&mut self, desc: u32, arg: Option<T>) {
        if let Some(t) = arg {
            dynasm!(self.ops ; .arch aarch64 ; mov w3, W(r(t)));
        }
        dynasm!(self.ops ; .arch aarch64 ; mov x0, x19 ; mov x1, x20);
        self.mov32(2, desc);
        dynasm!(self.ops ; .arch aarch64 ; ldr x16, [x20, CTX_FPU as u32] ; blr x16);
        self.called();
    }

    /// Make the double in D`x` what an FPU register holds
    /// (`f80::canon_f64`): a NaN quiet.
    fn fpu_canon(&mut self, x: u8) {
        dynasm!(self.ops
            ; .arch aarch64
            ; fmov x1, D(x)
            ; ubfx x2, x1, 52, 11
            ; cmp w2, 0x7FF
            ; b.ne >canon_done
            ; lsl x2, x1, 12
            ; cbz x2, >canon_done
            ; orr x1, x1, 1 << 51
            ; fmov D(x), x1
            ; canon_done:
        );
    }

    // The FPU's operations. After a change to them, or to `values.rs`, run
    // the long version of their random test once, on ARM64: "Testing" in
    // docs/dynrec.md has the command.

    /// `Uop::FpuGuard`: the instruction's handler runs it after all where
    /// CR0 has EM or TS set, or one of the registers in `valid` is empty
    /// (see `x64::Gen::fpu_guard`).
    fn fpu_guard(&mut self, valid: u8) {
        const EM_TS: u32 = 0x0C;
        let tags = valid & !self.fpu_known;
        if self.fpu_cr0_checked && tags == 0 {
            return;
        }
        let at = self.ops.new_dynamic_label();
        if !self.fpu_cr0_checked {
            self.field(Access::Ldr32, 0, layout::CR0);
            dynasm!(self.ops ; .arch aarch64 ; tst w0, EM_TS ; b.ne =>at);
        }
        if tags != 0 && self.fpu_top.is_none() {
            self.field(Access::Ldr64, 1, layout::fpu::TOP);
            self.cpu_addr(2, layout::fpu::TAGS);
        }
        for i in (0..8).filter(|i| tags >> i & 1 != 0) {
            if let Some(p) = self.fpu_reg(i as u8) {
                self.field(Access::Ldr8, 3, layout::fpu::TAGS + p);
                dynasm!(self.ops ; .arch aarch64 ; cmp w3, FPU_EMPTY ; b.eq =>at);
                continue;
            }
            dynasm!(self.ops
                ; .arch aarch64
                ; add w3, w1, i
                ; and w3, w3, 7
                ; ldrb w3, [x2, x3]
                ; cmp w3, FPU_EMPTY
                ; b.eq =>at
            );
        }
        self.fpu_cr0_checked = true;
        self.fpu_known |= valid;
        let end = self.end();
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: true });
    }

    /// Whether the FPU is known to round to nearest here.
    fn rounds_to_nearest(&self) -> bool {
        self.fpu_rounding.is_some_and(|rounding| rounding & 0xC == 0)
    }

    /// `Uop::FBailPrecise` (see `x64::Gen::fpu_bail_precise`).
    fn fpu_bail_precise(&mut self, regs: u8, when: Precise) {
        if regs & !self.fpu_doubles == 0 {
            return;
        }
        if matches!(when, Precise::Directed) && self.rounds_to_nearest() {
            return;
        }
        let at = self.ops.new_dynamic_label();
        match when {
            Precise::Directed => {
                self.field(Access::Ldr16, 0, layout::fpu::CONTROL);
                dynasm!(self.ops ; .arch aarch64 ; tst w0, 0xC00 ; b.eq >precise_done);
            }
            Precise::Int(x) => {
                // As x86-64's.
                dynasm!(self.ops
                    ; .arch aarch64
                    ; fmov x0, D(x.0)
                    ; ubfx x2, x0, 52, 11
                    ; cmp w2, 1023 + 52
                    ; b.hs >precise_regs
                    ; cmp w2, 1023 - 1
                    ; b.lo >precise_done
                    ; mov w3, 1023 + 51
                    ; sub w3, w3, w2
                    ; mov x2, 1
                    ; lsl x2, x2, x3
                    ; sub x2, x2, 1
                    ; tst x0, x2
                    ; b.ne >precise_done
                );
            }
        }
        dynasm!(self.ops ; .arch aarch64 ; precise_regs:);
        self.fpu_beyond_double(regs, false, matches!(when, Precise::Directed), at);
        dynasm!(self.ops ; .arch aarch64 ; precise_done:);
        self.fpu_bail(at);
    }

    /// `Uop::FCom`.
    fn fpu_compare(&mut self, a: X, b: X, regs: u8) {
        // C0 where less, C3 where equal, C1 and C2 clear. Unordered (V
        // set) is the handler's.
        const C0_TO_C3: u32 = 0x4700;
        let at = self.ops.new_dynamic_label();
        dynasm!(self.ops
            ; .arch aarch64
            ; fcmp D(a.0), D(b.0)
            ; b.vs =>at
            ; cset w4, eq
            ; cset w6, lt
        );
        self.fpu_beyond_double(regs, true, true, at);
        self.field(Access::Ldr16, 0, layout::fpu::FLAGS);
        dynasm!(self.ops
            ; .arch aarch64
            ; movz w5, C0_TO_C3
            ; bic w0, w0, w5
            ; orr w0, w0, w6, lsl 8
            ; orr w0, w0, w4, lsl 14
        );
        self.field(Access::Str16, 0, layout::fpu::FLAGS);
        self.fpu_bail(at);
    }

    /// Go to `at` where one of the registers in `regs` isn't stale and has
    /// significand bits below a double's 53, or with `tiny` is a number
    /// below a double's normal range (`FpuRegs::beyond_double`). For a
    /// compare, only where W4 isn't 0 (the doubles are equal), but also for
    /// a format the FPU doesn't take. W4 and W6 stay.
    fn fpu_beyond_double(&mut self, regs: u8, compare: bool, tiny: bool, at: DynamicLabel) {
        let regs = regs & !self.fpu_doubles;
        if regs == 0 {
            return;
        }
        if self.fpu_top.is_none() {
            self.field(Access::Ldr64, 1, layout::fpu::TOP);
        }
        for i in (0..8).filter(|i| regs >> i & 1 != 0) {
            if let Some(p) = self.fpu_reg(i as u8) {
                self.field(Access::Ldr8, 0, layout::fpu::STALE + p);
                dynasm!(self.ops ; .arch aarch64 ; cbnz w0, >precise_next);
                self.cpu_addr(2, layout::fpu::X80 + 16 * p);
            } else {
                self.cpu_addr(2, layout::fpu::STALE);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; add w3, w1, i
                    ; and w3, w3, 7
                    ; ldrb w0, [x2, x3]
                    ; cbnz w0, >precise_next
                );
                self.cpu_addr(2, layout::fpu::X80);
                dynasm!(self.ops ; .arch aarch64 ; add x2, x2, x3, lsl 4);
            }
            dynasm!(self.ops ; .arch aarch64 ; ldr x0, [x2]);
            if compare {
                // As x86-64's.
                dynasm!(self.ops
                    ; .arch aarch64
                    ; tbnz x0, 63, >precise_int
                    ; ldrh w5, [x2, 8]
                    ; tst w5, 0x7FFF
                    ; b.ne =>at
                    ; precise_int:
                    ; cbz w4, >precise_next
                );
            }
            dynasm!(self.ops
                ; .arch aarch64
                ; tst x0, 0x7FF
                ; b.ne =>at
            );
            if tiny {
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cbz x0, >precise_next
                    ; ldrh w5, [x2, 8]
                    ; and w5, w5, 0x7FFF
                    ; movz w0, crate::f80::LEAST_DOUBLE as u32
                    ; cmp w5, w0
                    ; b.lo =>at
                );
            }
            dynasm!(self.ops ; .arch aarch64 ; precise_next:);
        }
    }

    /// At `at`, the handler runs the FPU instruction, whose operations have
    /// changed nothing, and the block ends after it.
    fn fpu_bail(&mut self, at: DynamicLabel) {
        let end = self.end();
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: true });
    }

    /// `Uop::FToInt`: the conversion inline where the control word rounds
    /// to nearest or chops and the result fits, else through
    /// `jit_fpu_to_int`, which takes ST(0) itself. (AArch64's conversions
    /// saturate and make a NaN 0, where the FPU stores the integer
    /// indefinite: those go the slow way.)
    fn fpu_to_int(&mut self, t: T, x: X, size: u8) {
        let (t_, x_) = (r(t), x.0);
        dynasm!(self.ops ; .arch aarch64 ; fcmp D(x_), D(x_) ; b.vs >toint_slow);
        if self.rounds_to_nearest() {
            dynasm!(self.ops ; .arch aarch64 ; fcvtns W(t_), D(x_));
        } else {
            self.field(Access::Ldr16, 0, layout::fpu::CONTROL);
            dynasm!(self.ops
                ; .arch aarch64
                ; and w0, w0, 0xC00
                ; cbnz w0, >toint_other
                ; fcvtns W(t_), D(x_)
                ; b >toint_check
                ; toint_other:
                ; cmp w0, 0xC00
                ; b.ne >toint_slow
                ; fcvtzs W(t_), D(x_)
                ; toint_check:
            );
        }
        if size == 2 {
            dynasm!(self.ops ; .arch aarch64 ; cmp WSP(t_), W(t_), sxth ; b.eq >toint_done);
        } else {
            // Saturated (or exactly the limits, which the handler gets right
            // too).
            dynasm!(self.ops
                ; .arch aarch64
                ; movz w1, 0x8000, lsl 16
                ; cmp W(t_), w1
                ; b.eq >toint_slow
                ; sub w1, w1, 1
                ; cmp W(t_), w1
                ; b.ne >toint_done
            );
        }
        dynasm!(self.ops ; .arch aarch64 ; toint_slow: ; mov x0, x19 ; mov x1, x20);
        self.mov32(2, size as u32);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr x16, [x20, (CTX_FPU + 16) as u32]
            ; blr x16
        );
        self.called();
        dynasm!(self.ops
            ; .arch aarch64
            ; mov W(t_), w0
            ; toint_done:
        );
    }

    /// `Uop::FToInt64`, as x86-64's (see `x64::Gen::fpu_to_int64`).
    /// AArch64's conversions saturate and make a NaN 0: a NaN and the
    /// limits go through `jit_fpu_to_int64` too.
    fn fpu_to_int64(&mut self, lo: T, hi: T, x: X) {
        let (l, h, x_) = (r(lo), r(hi), x.0);
        self.fpu_phys(1, 0);
        self.cpu_addr(2, layout::fpu::STALE);
        dynasm!(self.ops ; .arch aarch64 ; ldrb w3, [x2, x1] ; cbnz w3, >toint64_double);
        self.cpu_addr(2, layout::fpu::X80);
        dynasm!(self.ops
            ; .arch aarch64
            ; add x2, x2, x1, lsl 4
            ; ldr x3, [x2]
            ; tst x3, 0x7FF
            ; b.eq >toint64_double
            // The 80 bits: exponent e from 53 to 62 (W5 e - 53), the
            // integer bit set, and the significand's 63 - e bits below
            // the point 0.
            ; ldrh w4, [x2, 8]
            ; and w5, w4, 0x7FFF
            ; movz w0, 16383 + 53
            ; sub w5, w5, w0
            ; cmp w5, 9
            ; b.hi >toint64_frac
            ; tbz x3, 63, >toint64_frac
            ; movz w0, 10
            ; sub w5, w0, w5
            ; lsr X(l), x3, x5
            ; lsl x0, X(l), x5
            ; cmp x0, x3
            ; b.ne >toint64_frac
            ; tbz w4, 15, >toint64_split
            ; neg X(l), X(l)
            ; b >toint64_split
            // The double, as `fpu_bail_precise` checks it for
            // `Precise::Int`.
            ; toint64_frac:
            ; fmov x0, D(x_)
            ; ubfx x2, x0, 52, 11
            ; cmp w2, 1023 + 52
            ; b.hs >toint64_slow
            ; cmp w2, 1023 - 1
            ; b.lo >toint64_double
            ; mov w3, 1023 + 51
            ; sub w3, w3, w2
            ; mov x2, 1
            ; lsl x2, x2, x3
            ; sub x2, x2, 1
            ; tst x0, x2
            ; b.eq >toint64_slow
            ; toint64_double:
        );
        self.field(Access::Ldr16, 0, layout::fpu::CONTROL);
        dynasm!(self.ops
            ; .arch aarch64
            ; fcmp D(x_), D(x_)
            ; b.vs >toint64_slow
            ; and w0, w0, 0xC00
            ; cbnz w0, >toint64_other
            ; fcvtns X(l), D(x_)
            ; b >toint64_check
            ; toint64_other:
            ; cmp w0, 0xC00
            ; b.ne >toint64_slow
            ; fcvtzs X(l), D(x_)
            ; toint64_check:
            ; movz x2, 0x8000, lsl 48
            ; cmp X(l), x2
            ; b.eq >toint64_slow
            ; sub x2, x2, 1
            ; cmp X(l), x2
            ; b.ne >toint64_split
            ; toint64_slow:
            ; mov x0, x19
            ; mov x1, x20
            ; ldr x16, [x20, (CTX_FPU + 40) as u32]
            ; blr x16
        );
        self.called();
        dynasm!(self.ops
            ; .arch aarch64
            ; mov X(l), x0
            ; toint64_split:
            ; lsr X(h), X(l), 32
            ; mov W(l), W(l)
        );
    }

    /// Add `v` to the u64 CPU field at `off`.
    fn add_field64(&mut self, off: usize, v: u32) {
        if v == 0 {
            return;
        }
        self.field(Access::Ldr64, 0, off);
        if v < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; add x0, x0, v);
        } else {
            self.mov32(9, v);
            dynasm!(self.ops ; .arch aarch64 ; add x0, x0, x9);
        }
        self.field(Access::Str64, 0, off);
    }

    fn sub_field64(&mut self, off: usize, v: u32) {
        if v == 0 {
            return;
        }
        self.field(Access::Ldr64, 0, off);
        if v < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; sub x0, x0, v);
        } else {
            self.mov32(9, v);
            dynasm!(self.ops ; .arch aarch64 ; sub x0, x0, x9);
        }
        self.field(Access::Str64, 0, off);
    }

    /// Where the instruction being translated stops the block, with the
    /// exit code in W0.
    fn fail(&mut self) -> DynamicLabel {
        let ops = &mut self.ops;
        *self.fail[self.ix].get_or_insert_with(|| ops.new_dynamic_label())
    }

    /// Where the instruction being translated ends.
    fn end(&mut self) -> DynamicLabel {
        let ops = &mut self.ops;
        *self.end.get_or_insert_with(|| ops.new_dynamic_label())
    }

    /// As x86-64's: a label that stops the block after the instruction
    /// being translated, for STI and POPF to jump to.
    fn stop_after(&mut self) -> DynamicLabel {
        let data = self.data;
        let next = data.eips[self.ix].wrapping_add(data.instrs[self.ix].len() as u32);
        let at = self.ops.new_dynamic_label();
        let fail = self.fail();
        let code = EXIT_AFTER | if self.dirty { EXIT_FLAGS } else { 0 };
        self.slow.push(Slow::After { at, next, code, fail });
        at
    }

    /// X1 = the block's data.
    fn data_x1(&mut self) {
        let lit = self.data_lit;
        dynasm!(self.ops ; .arch aarch64 ; ldr x1, =>lit);
    }

    /// Back to the execution loop with the exit code in W0 and the block in
    /// X1.
    fn exit(&mut self) {
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr x16, [x20, CTX_EXIT as u32]
            ; br x16
        );
    }

    /// Every EIP is in CS's limit while the block runs: only its last
    /// instruction can load CS.
    fn cs_4g(&self) -> bool {
        self.env.bits & super::ENV_CS_4G != 0
    }

    /// Returns `Code::fits`, and where the sum of the chunks' generations
    /// is in the code.
    fn prologue(&mut self, items: &[Option<Vec<Uop>>]) -> (usize, Option<usize>) {
        let data = self.data;
        let n = data.count() as u32;
        let (deadline, revalidate, limit, body) = (self.deadline, self.revalidate, self.limit, self.body);
        const _: () = assert!(layout::DEADLINE == layout::ICOUNT + 8 && layout::ICOUNT - HI <= 504);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldp x0, x1, [X(HIB), (layout::ICOUNT - HI) as i32]
            ; add x0, x0, n
            ; cmp x0, x1
            ; b.hi =>deadline
        );
        let fits = self.ops.offset().0;
        if let Some(word) = self.env.profile {
            // The profiler's sampler sees the block from here on, one
            // entered at `fits` too.
            mov64(&mut self.ops, 0, word);
            mov64(&mut self.ops, 1, &crate::profile::WORD as *const _ as u64);
            dynasm!(self.ops ; .arch aarch64 ; str x0, [x1]);
        }
        if !self.cs_4g() {
            self.field(Access::Ldr32, 0, seg_field(Seg::CS, layout::SEG_LIMIT));
            self.mov32(1, data.limit_need);
            dynasm!(self.ops
                ; .arch aarch64
                ; cmp w0, w1
                ; b.lo =>limit
            );
        }
        if let Some(top) = data.fpu_top {
            let other = self.other_top;
            self.field(Access::Ldr8, 0, layout::fpu::TOP);
            dynasm!(self.ops ; .arch aarch64 ; cmp w0, top as u32);
            if let Some(rounding) = data.fpu_rounding {
                self.field(Access::Ldr8, 1, layout::fpu::CONTROL + 1);
                dynasm!(self.ops ; .arch aarch64 ; ccmp w1, rounding as u32, 0, eq);
            }
            dynasm!(self.ops ; .arch aarch64 ; b.ne =>other);
        }
        let at = data.chunk_first * 4;
        if at >> 12 < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; add x2, x22, at >> 12, lsl 12);
        } else {
            self.mov32(2, at & !0xFFF);
            dynasm!(self.ops ; .arch aarch64 ; add x2, x22, x2);
        }
        // (A block's chunks are in a page or two: within a load's reach.)
        dynasm!(self.ops ; .arch aarch64 ; ldr w0, [x2, at & 0xFFF]);
        for k in 1..=data.chunk_last - data.chunk_first {
            dynasm!(self.ops ; .arch aarch64 ; ldr w3, [x2, (at & 0xFFF) + 4 * k] ; add w0, w0, w3);
        }
        if data.next_len != 0 {
            self.mov32(2, data.next >> crate::bus::GEN_SHIFT << 2);
            dynasm!(self.ops ; .arch aarch64 ; ldr w3, [x22, x2] ; add w0, w0, w3);
        }
        // The sum they had is in the code where that can be changed later:
        // the block's data and its address would each take a load from a
        // cache line of their own.
        let sum = if self.env.patch {
            let at = self.ops.offset().0;
            for word in sum_in_w3(data.gen_sum) {
                self.ops.push_u32(word);
            }
            Some(at)
        } else {
            self.data_x1();
            dynasm!(self.ops ; .arch aarch64 ; ldr w3, [x1, DATA_GEN_SUM as u32]);
            None
        };
        dynasm!(self.ops
            ; .arch aarch64
            ; cmp w0, w3
            ; b.ne =>revalidate
            ; =>body
        );
        if items.iter().flatten().flatten().any(|u| matches!(u, Uop::Store { .. })) {
            dynasm!(self.ops ; .arch aarch64 ; movz w23, 0);
        }
        (fits, sum)
    }

    /// Where the block is a loop that fills memory, have its iterations
    /// done at once (`jit_fill`) where many are left, before the code runs
    /// the rest. The flags are in W28.
    fn fill_loop(&mut self) {
        let Some(fill) = &self.data.fill else { return };
        let (up, least) = fill.gate();
        let offset = |r: u8| layout::GPR + 4 * r as usize;
        self.field(Access::Ldr32, 0, offset(fill.counter));
        match fill.limit {
            Value::Imm(v) => self.mov32(1, v),
            Value::Reg(r) => self.field(Access::Ldr32, 1, offset(r)),
        }
        if up {
            dynasm!(self.ops ; .arch aarch64 ; sub w0, w1, w0);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; sub w0, w0, w1);
        }
        self.mov32(1, least);
        let lit = self.data_lit;
        dynasm!(self.ops
            ; .arch aarch64
            ; cmp w0, w1
            ; b.lo >few
            ; ldr x2, =>lit
            ; ldrb w0, [x2, DATA_FILL_SKIP as u32]
            ; cbz w0, >ask
            ; sub w0, w0, 1
            ; strb w0, [x2, DATA_FILL_SKIP as u32]
            ; b >few
            ; ask:
            ; mov x0, x19
            ; mov x1, x20
            ; mov w3, w28
            ; ldr x16, [x20, CTX_FILL as u32]
            ; blr x16
            ; mov w28, w0
            ; few:
        );
    }

    /// Run instruction `ix` through its handler.
    fn fallback(&mut self, ix: u32) {
        let fail = self.fail();
        let (func, what) = fallback_of(self.data, ix as usize);
        self.call_for(func, what);
        dynasm!(self.ops ; .arch aarch64 ; cbnz w0, =>fail);
    }

    /// Call the function at `func` in the context (`jit_fallback`,
    /// `jit_smc_check`) for instruction `ix` of the block: W0 is its
    /// result.
    fn call_for(&mut self, func: i32, ix: u32) {
        let lit = self.data_lit;
        dynasm!(self.ops
            ; .arch aarch64
            ; mov x0, x19
            ; mov x1, x20
            ; ldr x2, =>lit
        );
        self.mov32(3, ix);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr x16, [x20, func as u32]
            ; blr x16
        );
        self.called();
    }

    /// The stubs that leave the block from an instruction, and the slow
    /// paths.
    fn epilogue(&mut self) {
        let (deadline, revalidate, limit, body, lit) =
            (self.deadline, self.revalidate, self.limit, self.body, self.data_lit);
        // The prologue's ways out: nothing ran, and the flags are in W28.
        dynasm!(self.ops ; .arch aarch64 ; =>deadline);
        self.mov32(0, EXIT_DEADLINE | EXIT_FLAGS);
        self.data_x1();
        self.exit();
        if !self.cs_4g() {
            dynasm!(self.ops ; .arch aarch64 ; =>limit);
            self.mov32(0, EXIT_LIMIT | EXIT_FLAGS);
            self.data_x1();
            self.exit();
        }
        dynasm!(self.ops
            ; .arch aarch64
            ; =>revalidate
            ; mov x0, x19
            ; mov x1, x20
            ; ldr x2, =>lit
            ; ldr x16, [x20, CTX_REVALIDATE as u32]
            ; blr x16
        );
        self.called();
        dynasm!(self.ops
            ; .arch aarch64
            ; cbz w0, =>body
        );
        self.mov32(0, EXIT_STALE | EXIT_FLAGS);
        self.data_x1();
        self.exit();
        if self.data.fpu_top.is_some() {
            let other = self.other_top;
            dynasm!(self.ops ; .arch aarch64 ; =>other);
            self.mov32(0, EXIT_TOP | EXIT_FLAGS);
            self.data_x1();
            self.exit();
        }
        // The links' stubs: back to the execution loop to be linked, with
        // the EIP the link leads to in the CPU and the flags in W28.
        for (k, stub) in self.stubs.into_iter().enumerate().filter_map(|(k, s)| Some((k, s?))) {
            dynasm!(self.ops ; .arch aarch64 ; =>stub);
            self.mov32(0, self.link_eip[k].expect("a link's EIP"));
            self.field(Access::Str32, 0, layout::EIP);
            self.data_x1();
            self.mov32(0, EXIT_UNLINKED | EXIT_FLAGS | (k as u32) << 8);
            self.exit();
        }
        // An instruction stopped the block: the exit code gets its index,
        // and whether the flags are in W28, and the execution loop counts
        // it (see `BlockData::lag`).
        let fail_tail = self.fail_tail;
        for (ix, label) in self.fail.clone().into_iter().enumerate() {
            if let Some(label) = label {
                dynasm!(self.ops ; .arch aarch64 ; =>label);
                if self.lazy_start[ix] {
                    // The flags as the instruction starts are a recorded
                    // operation's.
                    self.lazy_flags();
                }
                if let Some(join) = self.join[ix] {
                    dynasm!(self.ops ; .arch aarch64 ; =>join);
                }
                let bits = (ix as u32) << 8 | if self.dirty_at[ix] { EXIT_FLAGS } else { 0 };
                if bits != 0 {
                    self.mov32(9, bits);
                    dynasm!(self.ops ; .arch aarch64 ; orr w0, w0, w9);
                }
                dynasm!(self.ops ; .arch aarch64 ; b =>fail_tail);
            }
        }
        if self.fail.iter().any(Option::is_some) || self.slow.all.iter().any(|(_, s)| matches!(s, Slow::Bail { .. })) {
            dynasm!(self.ops ; .arch aarch64 ; =>fail_tail);
            self.data_x1();
            self.exit();
        }
        for (ix, slow) in std::mem::take(&mut self.slow.all) {
            self.ix = ix;
            match slow {
                Slow::Ranged { at, miss, back, t, reg, ea, desc, fault } => {
                    if let Some(miss) = miss {
                        dynasm!(self.ops ; .arch aarch64 ; =>miss ; movz W(KEPT_REGS[reg as usize]), 0);
                    }
                    dynasm!(self.ops ; .arch aarch64 ; =>at);
                    if let Some(ea) = ea {
                        self.uop(&ea);
                    }
                    dynasm!(self.ops ; .arch aarch64 ; mov w0, W(r(t)) ; mov w2, W(r(t)));
                    self.mov32(3, desc);
                    // (The routine ends the kept addresses where it calls
                    // Rust.)
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ldr x16, [x20, Thunk::Operand.slot()]
                        ; blr x16
                        ; cmp x0, 0
                        ; b.lt =>fault
                        ; mov X(r(t)), x0
                        ; b =>back
                    );
                }
                Slow::MemRef { at, back, t, desc, fault } => {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; mov x0, x19
                        ; mov x1, x20
                        ; mov w2, W(r(t))
                    );
                    self.mov32(3, desc);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ldr x16, [x20, CTX_MEMREF as u32]
                        ; blr x16
                    );
                    self.called();
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; cmp x0, 0
                        ; b.lt =>fault
                        ; mov X(r(t)), x0
                        ; b =>back
                    );
                }
                Slow::Paged { at, back, t, addr, desc, fault } => {
                    dynasm!(self.ops ; .arch aarch64 ; =>at);
                    if addr != 0 {
                        dynasm!(self.ops ; .arch aarch64 ; mov w0, W(addr));
                    }
                    dynasm!(self.ops ; .arch aarch64 ; mov w2, W(r(t)));
                    self.mov32(3, desc);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ldr x16, [x20, Thunk::Paged.slot()]
                        ; blr x16
                    );
                    self.called();
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; cmp x0, 0
                        ; b.lt =>fault
                        ; mov X(r(t)), x0
                        ; b =>back
                    );
                }
                Slow::Recheck { at, m, slow, ram } => {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; tst X(r(m)), NOT_RAM
                        ; b.ne =>slow
                        ; b =>ram
                    );
                }
                Slow::Load { at, back, dst, m, size } => {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; mov x2, X(r(m))
                        ; ldr x16, [x20, Thunk::load(size).slot()]
                        ; blr x16
                    );
                    self.called();
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; mov W(r(dst)), w0
                        ; b =>back
                    );
                }
                Slow::FpuSum { at, odd, store, back, regs, sub, value, to } => {
                    dynasm!(self.ops ; .arch aarch64 ; =>odd ; lsl x6, x7, 1 ; cbz x6, =>store ; =>at);
                    self.fpu_sum_call(regs, sub, value, to);
                    dynasm!(self.ops ; .arch aarch64 ; b =>back);
                }
                Slow::Fault { at, code, fail } => {
                    dynasm!(self.ops ; .arch aarch64 ; =>at ; movz w0, code ; b =>fail);
                }
                Slow::After { at, next, code, fail } => {
                    dynasm!(self.ops ; .arch aarch64 ; =>at);
                    self.mov32(1, next);
                    self.field(Access::Str32, 1, layout::EIP);
                    self.mov32(0, code);
                    dynasm!(self.ops ; .arch aarch64 ; b =>fail);
                }
                Slow::Smc {
                    at,
                    back,
                    ix,
                    next,
                    dirty,
                    lazy,
                    join,
                } => {
                    dynasm!(self.ops ; .arch aarch64 ; =>at ; movz w23, 0);
                    self.call_for(CTX_SMC_CHECK, ix as u32);
                    dynasm!(self.ops ; .arch aarch64 ; cbz w0, =>back);
                    // The call returned EXIT_SMC, or EXIT_AFTER where
                    // only the time is up.
                    if dirty {
                        dynasm!(self.ops ; .arch aarch64 ; orr w0, w0, EXIT_FLAGS);
                    }
                    self.mov32(2, next);
                    self.field(Access::Str32, 2, layout::EIP);
                    if lazy {
                        // The flags after the instruction are a recorded
                        // operation's.
                        self.lazy_flags();
                    }
                    dynasm!(self.ops ; .arch aarch64 ; b =>join);
                }
                Slow::Fetch { at, back, go, stub, slot } => {
                    let off = slot as u32 * 8;
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; ldr x0, [x1, DATA_LINKS as u32 + off]
                        ; ldr x2, [x1, DATA_STUBS as u32 + off]
                        ; cmp x0, x2
                        ; b.eq =>stub
                        ; mov x2, x1
                        ; movz w3, slot as u32
                        ; mov x0, x19
                        ; mov x1, x20
                        ; ldr x16, [x20, CTX_FETCH as u32]
                        ; blr x16
                    );
                    self.called();
                    self.data_x1();
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; cmp w0, FETCH_CHECK
                        ; b.eq =>back
                        ; b.hi =>go
                        ; b =>stub
                    );
                }
                Slow::Dev { at, back, slow, t, addr, size } => {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; and w1, W(addr), 0xFFF
                        ; cmp w1, 0x1000 - size as u32
                        ; b.hi =>slow
                        ; orr XSP(r(t)), X(addr), 1u64 << DEV_BIT
                        ; b =>back
                    );
                }
                Slow::Bail { at, end, ix, dirty, leave } => {
                    // As a handler's call in the block, but with the
                    // instruction count put back after it, as the code on
                    // from `end` has it. A stop leaves the flags the handler
                    // left in the CPU.
                    let lag = (ix as i32 - self.synced[ix]) as u32;
                    dynasm!(self.ops ; .arch aarch64 ; =>at);
                    self.dirty = dirty;
                    self.flags_back();
                    self.add_field64(layout::ICOUNT, lag);
                    self.call_for(CTX_FALLBACK, ix as u32);
                    dynasm!(self.ops ; .arch aarch64 ; mov w8, w0);
                    if lag > 0 {
                        self.field(Access::Ldr64, 0, layout::ICOUNT);
                        dynasm!(self.ops ; .arch aarch64 ; sub x0, x0, lag);
                        self.field(Access::Str64, 0, layout::ICOUNT);
                    }
                    dynasm!(self.ops ; .arch aarch64 ; cbnz w8, >stop);
                    if leave {
                        // The instruction is done: the execution loop goes on.
                        dynasm!(self.ops ; .arch aarch64 ; movz w8, EXIT_AFTER);
                    } else {
                        if self.end_dirty[ix] {
                            self.field(Access::Ldr32, 28, layout::FLAGS);
                        }
                        // The handler may have changed the FPU registers.
                        let values = self.values_end.get(ix).copied().unwrap_or_default();
                        for (i, host) in values.reloads() {
                            self.fpu_load(host, i);
                        }
                        dynasm!(self.ops ; .arch aarch64 ; b =>end);
                    }
                    let fail_tail = self.fail_tail;
                    dynasm!(self.ops ; .arch aarch64 ; stop:);
                    self.mov32(9, (ix as u32) << 8);
                    dynasm!(self.ops ; .arch aarch64 ; orr w0, w8, w9 ; b =>fail_tail);
                }
                Slow::Store { at, back, m, src, size, lo, hi } => {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; =>at
                        ; mov x2, X(r(m))
                        ; mov w3, W(r(src))
                        ; movz w5, hi - lo
                    );
                    if hi > lo {
                        self.mov32(6, lo);
                    }
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ldr x16, [x20, Thunk::store(size).slot()]
                        ; blr x16
                    );
                    self.called();
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; orr w23, w23, w0
                        ; b =>back
                    );
                }
            }
        }
    }

    /// Leave the block before the instruction being translated if any of
    /// its watched bytes differ from what was translated.
    fn check_watched(&mut self) {
        let data = self.data;
        let mut changed = None;
        if data.live_imm(self.ix) {
            return;
        }
        for w in data.watched_in(self.ix) {
            let at = *changed.get_or_insert_with(|| self.fault_exit(EXIT_WATCHED));
            self.mov32(0, data.phys + w as u32);
            dynasm!(self.ops
                ; .arch aarch64
                ; ldrb w0, [x21, x0]
                ; cmp w0, data.bytes[w] as u32
                ; b.ne =>at
            );
        }
    }

    /// Leave the block before the instruction being translated if it is in
    /// its page's last 15 bytes and what the interpreter's fetch looks at
    /// for it isn't as it was translated for (see `x64::check_next_page`,
    /// which this follows).
    fn check_next_page(&mut self) {
        let data = self.data;
        let paging = self.env.bits & super::ENV_PAGING != 0;
        let (crosses, written) = (data.crosses(self.ix), data.next_written(self.ix));
        if !self.next_page_exits[self.ix] {
            return;
        }
        let at = self.fault_exit(EXIT_NEXT_PAGE);
        if paging {
            // W4 = the page's number, and 1 more for the next one's.
            self.field(Access::Ldr32, 0, seg_field(Seg::CS, layout::SEG_BASE));
            self.mov32(1, data.eips[self.ix]);
            dynasm!(self.ops ; .arch aarch64 ; add w0, w0, w1 ; lsr w4, w0, 12);
            self.tlb_holds(at, Some(data.phys & !0xFFF));
            // (But at the top of memory.)
            dynasm!(self.ops ; .arch aarch64 ; and w4, w4, 0xF_FFFF);
            self.tlb_holds(at, crosses.then_some(data.next));
        }
        if written {
            self.mov32(2, data.next >> crate::bus::GEN_SHIFT << 2);
            self.data_x1();
            dynasm!(self.ops
                ; .arch aarch64
                ; ldr w0, [x22, x2]
                ; ldr w3, [x1, DATA_NEXT_GEN as u32]
                ; cmp w0, w3
                ; b.ne =>at
            );
        }
    }

    /// Go to `at` unless the TLB holds linear page W4, for reads at the
    /// privilege level the block was translated for, and has it at the
    /// physical address `phys` where one is given. W4 is 1 more after it.
    fn tlb_holds(&mut self, at: DynamicLabel, phys: Option<u32>) {
        self.page_entry();
        dynasm!(self.ops ; .arch aarch64 ; b.ne =>at);
        if let Some(phys) = phys {
            self.mov32(3, phys);
            dynasm!(self.ops ; .arch aarch64 ; cmp w5, w3 ; b.ne =>at);
        }
    }

    /// Where the instruction being translated raises a fault that has an
    /// exit code of its own (`EXIT_GP0`, `EXIT_DE`), or leaves the block
    /// before it runs (`EXIT_WATCHED`).
    fn fault_exit(&mut self, code: u32) -> DynamicLabel {
        let at = self.ops.new_dynamic_label();
        let fail = self.fail();
        self.slow.push(Slow::Fault { at, code, fail });
        at
    }

    /// Where the instruction being translated raises the fault that
    /// `jit_memref` left in the context.
    fn memory_fault(&mut self) -> DynamicLabel {
        match self.fault {
            Some((ix, at)) if ix == self.ix => at,
            _ => {
                let at = self.fault_exit(EXIT_FAULT);
                self.fault = Some((self.ix, at));
                at
            }
        }
    }

    /// The physical addresses of the block's bytes after the current
    /// instruction, which a store must not change unseen.
    fn rest(&self) -> (u32, u32) {
        let data = self.data;
        if self.ix + 1 >= data.count() {
            return (0, 0);
        }
        (data.phys + data.offset(self.ix + 1) as u32, data.phys + data.len)
    }

    fn uop(&mut self, uop: &Uop) {
        // What is known to be constant survives only the operations that
        // can't change it.
        let known = std::mem::take(&mut self.known);
        match *uop {
            Uop::Get { t, .. } | Uop::Const { t, .. } | Uop::Ea { t, .. } => {
                self.known = known;
                self.known[t.0 as usize] = match *uop {
                    Uop::Const { v, .. } => Some(v),
                    Uop::Ea { base: None, index: None, disp, a32, .. } => Some(if a32 { disp } else { disp & 0xFFFF }),
                    _ => None,
                };
            }
            _ => {}
        }
        match *uop {
            Uop::Get { t, r: g } => {
                let access = match g.size {
                    4 => Access::Ldr32,
                    2 => Access::Ldr16,
                    _ => Access::Ldr8,
                };
                self.field(access, r(t), gpr_offset(g));
            }
            Uop::Set { r: g, t } => self.set_gpr(g, r(t)),
            Uop::Const { t, v } => self.mov32(r(t), v),
            Uop::LoadCode { t, phys, size, signed } => {
                let t = r(t);
                self.mov32(t, phys);
                match (size, signed) {
                    (1, false) => dynasm!(self.ops ; .arch aarch64 ; ldrb W(t), [x21, X(t)]),
                    (1, true) => dynasm!(self.ops ; .arch aarch64 ; ldrsb W(t), [x21, X(t)]),
                    (2, false) => dynasm!(self.ops ; .arch aarch64 ; ldrh W(t), [x21, X(t)]),
                    (2, true) => dynasm!(self.ops ; .arch aarch64 ; ldrsh W(t), [x21, X(t)]),
                    _ => dynasm!(self.ops ; .arch aarch64 ; ldr W(t), [x21, X(t)]),
                }
            }
            Uop::Copy { dst, src } => dynasm!(self.ops ; .arch aarch64 ; mov W(r(dst)), W(r(src))),
            Uop::AddConst { t, v, size } => {
                let t = r(t);
                if size == 8 {
                    debug_assert!(v < 4096);
                    dynasm!(self.ops ; .arch aarch64 ; add XSP(t), XSP(t), v);
                } else {
                    self.add_const(t, v);
                }
                if size == 2 {
                    dynasm!(self.ops ; .arch aarch64 ; uxth W(t), W(t));
                }
            }
            Uop::SarConst { t, count } => dynasm!(self.ops ; .arch aarch64 ; asr W(r(t)), W(r(t)), count as u32),
            Uop::AddDir { t, step, size } => {
                let t = r(t);
                self.field(Access::Ldr32, 0, layout::FLAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; movz w1, step as u32
                    // DF.
                    ; tbz w0, 10, >up
                    ; neg w1, w1
                    ; up:
                    ; add W(t), W(t), w1
                );
                if size == 2 {
                    dynasm!(self.ops ; .arch aarch64 ; uxth W(t), W(t));
                }
            }
            Uop::AddShifted {
                t,
                src,
                shift,
                size,
            } => {
                let (t, src) = (r(t), r(src));
                dynasm!(self.ops ; .arch aarch64 ; add W(t), W(t), W(src), lsl shift as u32);
                if size == 2 {
                    dynasm!(self.ops ; .arch aarch64 ; uxth W(t), W(t));
                }
            }
            Uop::Extend { t, from, signed } => {
                let t = r(t);
                match (from, signed) {
                    (1, false) => dynasm!(self.ops ; .arch aarch64 ; uxtb W(t), W(t)),
                    (1, true) => dynasm!(self.ops ; .arch aarch64 ; sxtb W(t), W(t)),
                    (_, false) => dynasm!(self.ops ; .arch aarch64 ; uxth W(t), W(t)),
                    (_, true) => dynasm!(self.ops ; .arch aarch64 ; sxth W(t), W(t)),
                }
            }
            Uop::Ea { t, base, index, scale, disp, a32 } => {
                let t = r(t);
                match base {
                    Some(b) => self.load_gpr(t, b),
                    None => self.mov32(t, disp),
                }
                if let Some(i) = index {
                    self.load_gpr(9, i);
                    let shift = scale.trailing_zeros();
                    dynasm!(self.ops ; .arch aarch64 ; add W(t), W(t), w9, lsl shift);
                }
                if base.is_some() {
                    self.add_const(t, disp);
                }
                if !a32 {
                    dynasm!(self.ops ; .arch aarch64 ; uxth W(t), W(t));
                }
            }
            Uop::MemRef { t, seg, size, write, slot } => self.memref(t, seg, size, write, slot, known[t.0 as usize]),
            Uop::Load { dst, m, size } => {
                let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                let (d, m_) = (r(dst), r(m));
                // A handle with bits from 31 up (SLOW and up, `DEV_BIT`) isn't
                // an address in RAM.
                self.ram_or(m, at);
                match size {
                    1 => dynasm!(self.ops ; .arch aarch64 ; ldrb W(d), [x21, X(m_)]),
                    2 => dynasm!(self.ops ; .arch aarch64 ; ldrh W(d), [x21, X(m_)]),
                    _ => dynasm!(self.ops ; .arch aarch64 ; ldr W(d), [x21, X(m_)]),
                }
                dynasm!(self.ops ; .arch aarch64 ; =>back);
                self.slow.push(Slow::Load { at, back, dst, m, size });
            }
            Uop::Store { m, src, size } => {
                let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                let m_ = r(m);
                // RAM of a block without code is written as it is, without
                // bumping its generation, which nothing reads (see
                // `Bus::code_blocks`).
                self.ram_or(m, at);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldr x3, [x20, CTX_CODE_BLOCKS as u32]
                    ; lsr w1, W(m_), crate::bus::GEN_SHIFT as u32
                    ; ldrb w2, [x3, x1]
                    ; cbnz w2, =>at
                );
                self.store_ram(m, src, size);
                dynasm!(self.ops ; .arch aarch64 ; =>back);
                let (lo, hi) = self.rest();
                self.slow.push(Slow::Store { at, back, m, src, size, lo, hi });
            }
            Uop::Alu { op, size, a, b } => self.alu(op, size, a, b),
            Uop::Unary { op, size, t } => self.unary(op, size, t),
            Uop::Bswap { t } => dynasm!(self.ops ; .arch aarch64 ; rev W(r(t)), W(r(t))),
            Uop::Shift { op, size, t, count } => self.shift(op, size, t, Some(count)),
            Uop::DoubleShift { left, size, dst, src, count } => self.double_shift(left, size, dst, src, Some(count)),
            Uop::ShiftVar { op, size, t, count } => {
                self.var_count(count, super::flags::shift_flags(op));
                self.shift(op, size, t, None);
            }
            Uop::DoubleShiftVar { left, size, dst, src, count } => {
                self.var_count(count, CF | OF | SZP);
                self.double_shift(left, size, dst, src, None);
            }
            Uop::Bail { t, mask } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; tst W(r(t)), mask ; b.ne =>at);
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
            }
            Uop::BailUnlessRam { t } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; tst X(r(t)), NOT_RAM ; b.ne =>at);
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
            }
            Uop::BailAcrossPages { t } => {
                let at = self.ops.new_dynamic_label();
                // (TBZ reaches only 32 KB, and `at` is after the whole
                // block, with the slow paths of the instructions before.)
                dynasm!(self.ops
                    ; .arch aarch64
                    ; tst X(r(t)), NOT_RAM
                    ; b.eq >within
                    ; tst X(r(t)), 1u64 << DEV_BIT
                    ; b.eq =>at
                    ; within:
                );
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
            }
            Uop::Imul { size, a, b } => self.imul(size, a, b),
            Uop::BitOp { op, size, t, bit } => {
                let bits = size as u32 * 8;
                match bit {
                    Src::Imm(v) => self.mov32(1, v),
                    Src::T(b) => dynasm!(self.ops ; .arch aarch64 ; and w1, W(r(b)), bits - 1),
                }
                if self.live_after & (CF | OF) != 0 {
                    // CF is bit 0 of the value rotated right by the bit, OF
                    // whether its top two bits differ (0 or 3 plus 1 has
                    // bit 1 clear, 1 or 2 plus 1 set). A word is rotated
                    // in both halves of W2.
                    if size == 2 {
                        dynasm!(self.ops ; .arch aarch64 ; orr w2, W(r(t)), W(r(t)), lsl 16 ; ror w2, w2, w1);
                    } else {
                        dynasm!(self.ops ; .arch aarch64 ; ror w2, W(r(t)), w1);
                    }
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; lsr w4, w2, bits - 2
                        ; and w4, w4, 3
                        ; add w4, w4, 1
                        ; and w4, w4, 2
                        ; and w5, w2, 1
                        ; orr w5, w5, w4, lsl 10
                    );
                    self.merge(CF | OF);
                }
                if op != BitKind::Test {
                    dynasm!(self.ops ; .arch aarch64 ; movz w3, 1 ; lsl w3, w3, w1);
                    match op {
                        BitKind::Set => dynasm!(self.ops ; .arch aarch64 ; orr W(r(t)), W(r(t)), w3),
                        BitKind::Reset => dynasm!(self.ops ; .arch aarch64 ; bic W(r(t)), W(r(t)), w3),
                        _ => dynasm!(self.ops ; .arch aarch64 ; eor W(r(t)), W(r(t)), w3),
                    }
                }
            }
            Uop::BitScan { forward, dst, src } => {
                let (dst, src) = (r(dst), r(src));
                dynasm!(self.ops ; .arch aarch64 ; movz w5, ZF ; cbz W(src), >zero);
                if forward {
                    dynasm!(self.ops ; .arch aarch64 ; rbit w4, W(src) ; clz W(dst), w4);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; clz w4, W(src) ; movz w3, 31 ; sub W(dst), w3, w4);
                }
                dynasm!(self.ops ; .arch aarch64 ; movz w5, 0 ; zero:);
                if self.live_after & ZF != 0 {
                    self.merge(ZF);
                }
            }
            Uop::MulWide { signed, size, t } => self.mul_wide(signed, size, t),
            Uop::DivWide { signed, size, t } => self.div_wide(signed, size, t),
            Uop::SetCond { t, cc } => {
                if self.test_condition(cc, self.dirty) {
                    dynasm!(self.ops ; .arch aarch64 ; cset W(r(t)), ne);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; cset W(r(t)), eq);
                }
            }
            Uop::CondMove { t, src, cc } => {
                let (t, src) = (r(t), r(src));
                if self.test_condition(cc, self.dirty) {
                    dynasm!(self.ops ; .arch aarch64 ; csel W(t), W(src), W(t), ne);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; csel W(t), W(src), W(t), eq);
                }
            }
            Uop::Flag { mask, set } => {
                // DF is always in the CPU, the arithmetic flags in W28 or,
                // after a handler ran, in the CPU too (`dirty`).
                let (arith, other) = (mask & ARITH, mask & !ARITH);
                if other != 0 {
                    self.flag_op(other, set, false);
                }
                if arith != 0 && self.live_after & arith != 0 {
                    self.flag_op(arith, set, self.dirty);
                }
            }
            Uop::FlagsFrom { t, mask } => {
                // As x86-64's.
                if self.live_after & mask != 0 {
                    self.mov32(9, mask);
                    dynasm!(self.ops ; .arch aarch64 ; and w5, W(r(t)), w9);
                    self.merge(mask);
                }
            }
            Uop::CheckIopl => {
                let (gp, ok) = (self.fault_exit(EXIT_GP0), self.ops.new_dynamic_label());
                self.field(Access::Ldr32, 0, layout::CR0);
                dynasm!(self.ops ; .arch aarch64 ; tbz w0, 0, =>ok);
                self.field(Access::Ldr8, 1, layout::CPL);
                self.field(Access::Ldr32, 2, layout::FLAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ubfx w2, w2, 12, 2
                    ; cmp w1, w2
                    ; b.hi =>gp
                    ; =>ok
                );
            }
            Uop::GetSeg { t, seg } => self.field(Access::Ldr16, r(t), seg_field(seg, layout::SEG_SELECTOR)),
            Uop::CheckV86Iopl => {
                let (gp, ok) = (self.fault_exit(EXIT_GP0), self.ops.new_dynamic_label());
                self.field(Access::Ldr32, 0, layout::FLAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; tbz w0, 17, =>ok
                    ; ubfx w0, w0, 12, 2
                    ; cmp w0, 3
                    ; b.ne =>gp
                    ; =>ok
                );
            }
            Uop::GetFlags { t, size } => {
                let t_ = r(t);
                self.field(Access::Ldr32, t_, layout::FLAGS);
                if self.dirty {
                    self.mov32(9, ARITH);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; bic W(t_), W(t_), w9
                        ; and w0, w28, w9
                        ; orr W(t_), W(t_), w0
                    );
                }
                if size == 2 {
                    dynasm!(self.ops ; .arch aarch64 ; and WSP(t_), W(t_), 0xFFFF);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; and WSP(t_), W(t_), !0x3_0000u32);
                }
            }
            Uop::CsReal => self.real_load(Seg::CS, None, false),
            Uop::LoadSeg { seg, t } if self.env.bits & (super::ENV_REAL | super::ENV_V86) != 0 => {
                // As `Cpu::load_seg_real` (or `load_seg_v86`) loads it once
                // it is a plain segment (which it stays): its handler runs
                // the instruction otherwise, and the block stops after it.
                let big = self.big_load(seg);
                self.real_load(seg, Some(t), true);
                dynasm!(self.ops ; .arch aarch64 ; and w0, W(r(t)), 0xFFFF);
                self.field(Access::Str16, 0, seg_field(seg, layout::SEG_SELECTOR));
                dynasm!(self.ops ; .arch aarch64 ; lsl w0, w0, 4);
                self.field(Access::Str32, 0, seg_field(seg, layout::SEG_BASE));
                if big {
                    self.note_big_load(seg);
                }
                if seg == Seg::SS {
                    // As x86-64's: the interrupt shadow of a stack switch.
                    dynasm!(self.ops ; .arch aarch64 ; movz w2, 1);
                    self.field(Access::Str8, 2, layout::IRQ_SHADOW);
                }
            }
            Uop::LoadCsReal { t } => {
                self.data_x1();
                dynasm!(self.ops ; .arch aarch64 ; str x1, [x20, CTX_FAR_BLOCK as u32]);
                self.field(Access::Ldr32, 0, seg_field(Seg::CS, layout::SEG_BASE));
                dynasm!(self.ops
                    ; .arch aarch64
                    ; str w0, [x20, CTX_FAR_BASE as u32]
                    ; and w0, W(r(t)), 0xFFFF
                );
                self.field(Access::Str16, 0, seg_field(Seg::CS, layout::SEG_SELECTOR));
                dynasm!(self.ops ; .arch aarch64 ; lsl w0, w0, 4);
                self.field(Access::Str32, 0, seg_field(Seg::CS, layout::SEG_BASE));
            }
            Uop::FarRetPm { sel, off } => {
                // As x86-64's: the block and CS base noted, `jit_far_ret`.
                let (bail, fail) = (self.ops.new_dynamic_label(), self.fail());
                self.data_x1();
                dynasm!(self.ops ; .arch aarch64 ; str x1, [x20, CTX_FAR_BLOCK as u32]);
                self.field(Access::Ldr32, 0, seg_field(Seg::CS, layout::SEG_BASE));
                dynasm!(self.ops
                    ; .arch aarch64
                    ; str w0, [x20, CTX_FAR_BASE as u32]
                    ; mov x0, x19
                    ; mov x1, x20
                    ; mov w2, W(r(off))
                    ; mov w3, W(r(sel))
                    ; ldr x16, [x20, CTX_FAR_RET as u32]
                    ; blr x16
                );
                self.called();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cbz w0, >far_done
                    ; cmp w0, FAR_BAIL
                    ; b.eq =>bail
                    ; b =>fail
                    ; far_done:
                );
                let end = self.end();
                self.slow.push(Slow::Bail { at: bail, end, ix: self.ix, dirty: self.dirty, leave: true });
            }
            Uop::FarCallCheck { sel, off } => {
                let (bail, fail) = (self.ops.new_dynamic_label(), self.fail());
                dynasm!(self.ops ; .arch aarch64 ; mov w2, W(r(off)) ; mov w3, W(r(sel)) ; movz w4, 0);
                self.far_call();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cbz w0, >far_done
                    ; cmp w0, FAR_BAIL
                    ; b.eq =>bail
                    ; b =>fail
                    ; far_done:
                );
                let end = self.end();
                self.slow.push(Slow::Bail { at: bail, end, ix: self.ix, dirty: self.dirty, leave: true });
            }
            Uop::FarCallLoad { next } => {
                let fail = self.fail();
                self.data_x1();
                dynasm!(self.ops ; .arch aarch64 ; str x1, [x20, CTX_FAR_BLOCK as u32]);
                self.field(Access::Ldr32, 0, seg_field(Seg::CS, layout::SEG_BASE));
                dynasm!(self.ops ; .arch aarch64 ; str w0, [x20, CTX_FAR_BASE as u32] ; movz w4, 1);
                self.mov32(2, next);
                self.far_call();
                dynasm!(self.ops ; .arch aarch64 ; cbnz w0, =>fail);
            }
            Uop::FarExit => {
                let (stop, fail) = (self.ops.new_dynamic_label(), self.fail());
                dynasm!(self.ops ; .arch aarch64 ; ldrb w0, [x20, CTX_AFTER as u32] ; cbnz w0, =>stop);
                if self.link {
                    self.far_returned();
                } else {
                    self.flags_back();
                    let tail = self.tail;
                    dynasm!(self.ops ; .arch aarch64 ; b =>tail);
                }
                dynasm!(self.ops
                    ; .arch aarch64
                    ; =>stop
                    ; strb wzr, [x20, CTX_AFTER as u32]
                    ; movz w0, EXIT_AFTER
                    ; b =>fail
                );
            }
            Uop::Spill { t, slot } => {
                let at = CTX_SCRATCH as u32 + slot as u32 * 4;
                dynasm!(self.ops ; .arch aarch64 ; str W(r(t)), [x20, at]);
            }
            Uop::Unspill { t, slot } => {
                let at = CTX_SCRATCH as u32 + slot as u32 * 4;
                dynasm!(self.ops ; .arch aarch64 ; ldr W(r(t)), [x20, at]);
            }
            Uop::CheckLimit { .. } if self.cs_4g() => {}
            Uop::CheckLimit { src } => {
                self.value_w0(src);
                let gp = self.fault_exit(EXIT_GP0);
                self.field(Access::Ldr32, 1, seg_field(Seg::CS, layout::SEG_LIMIT));
                dynasm!(self.ops ; .arch aarch64 ; cmp w0, w1 ; b.hi =>gp);
            }
            Uop::Exit { eip: Src::Imm(target) } => {
                self.return_ahead();
                self.leave(Some(target), 0, true);
            }
            Uop::Exit { eip: Src::T(t) } => {
                self.return_ahead();
                if self.link {
                    // A return or indirect call.
                    self.flags_w28();
                    self.counts();
                    if self.loaded_segs != 0 {
                        self.mode_now();
                    }
                    self.returned(t);
                } else {
                    self.flags_back();
                    self.field(Access::Str32, r(t), layout::EIP);
                    let tail = self.tail;
                    dynasm!(self.ops ; .arch aarch64 ; b =>tail);
                }
            }
            Uop::ExitIf { cond, taken, next, commit } => self.exit_if(cond, taken, next, commit),
            Uop::LoadSeg { seg, t } => {
                // As x86-64's: `jit_load_seg`, and the segment's accesses
                // from here on as if it weren't flat.
                let fail = self.fail();
                dynasm!(self.ops ; .arch aarch64 ; mov w3, W(r(t)) ; mov x0, x19 ; mov x1, x20);
                self.mov32(2, seg as u32);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldr x16, [x20, CTX_LOAD_SEG as u32]
                    ; blr x16
                );
                self.called();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cbnz w0, =>fail
                );
                self.loaded_segs |= 1 << seg as u8;
            }
            Uop::SsLoaded { stack32 } => {
                // As x86-64's: stop after the instruction where SS's B bit
                // changed.
                let at = self.stop_after();
                self.field(Access::Ldr16, 0, seg_field(Seg::SS, layout::SEG_ATTR));
                dynasm!(self.ops ; .arch aarch64 ; tst w0, crate::cpu::ATTR_DB as u32);
                if stack32 {
                    dynasm!(self.ops ; .arch aarch64 ; b.eq =>at);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; b.ne =>at);
                }
                if self.ix + 1 < self.data.count() {
                    dynasm!(self.ops ; .arch aarch64 ; movz w2, 0);
                    self.field(Access::Str8, 2, layout::IRQ_SHADOW);
                }
            }
            Uop::Lar { sel, val, zf, wide } => {
                // As x86-64's: `jit_lar`.
                let fail = self.fail();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; mov w2, W(r(sel))
                    ; mov w3, W(r(val))
                    ; movz w4, wide as u32
                    ; mov x0, x19
                    ; mov x1, x20
                    ; ldr x16, [x20, CTX_LAR as u32]
                    ; blr x16
                );
                self.called();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; lsr x9, x0, LAR_EXIT_SHIFT
                    ; cbz x9, >done
                    ; mov w0, w9
                    ; b =>fail
                    ; done:
                    ; mov W(r(val)), w0
                    ; lsr x9, x0, LAR_ZF_SHIFT
                    ; mov W(r(zf)), w9
                );
            }
            Uop::Tsc { lo, hi } => {
                // As x86-64's: `jit_tsc`.
                let at = self.ops.new_dynamic_label();
                self.field(Access::Ldr32, 0, layout::CR4);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; tst w0, crate::cpu::CR4_TSD
                    ; b.ne =>at
                );
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
                dynasm!(self.ops
                    ; .arch aarch64
                    ; mov x0, x19
                    ; mov x1, x20
                    ; ldr x16, [x20, CTX_TSC as u32]
                    ; blr x16
                );
                self.called();
                dynasm!(self.ops
                    ; .arch aarch64
                    ; lsr x9, x0, 32
                    ; mov W(r(lo)), w0
                    ; mov W(r(hi)), w9
                );
            }
            Uop::In { size, port, t } => self.port_io(false, size, port, t),
            Uop::Out { size, port, t } => self.port_io(true, size, port, t),
            Uop::LoadFlags { t, size } => {
                // As x86-64's.
                let t_ = r(t);
                let at = self.ops.new_dynamic_label();
                let mask = self.ops.new_dynamic_label();
                self.field(Access::Ldr32, 0, layout::FLAGS);
                if size == 4 {
                    self.mov32(2, POPF_KEPT);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; eor w1, W(t_), w0
                        ; tst w1, w2
                        ; b.ne =>at
                    );
                }
                // W2: the flags it loads at this CPL and IOPL.
                self.field(Access::Ldr8, 1, layout::CPL);
                self.mov32(2, POPF_RING0);
                dynasm!(self.ops ; .arch aarch64 ; cbz w1, =>mask);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; lsl w1, w1, 12
                    ; and w3, w0, 0x3000
                );
                self.mov32(2, POPF_IOPL);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cmp w1, w3
                    ; b.ls =>mask
                );
                self.mov32(2, POPF_USER);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; =>mask
                    ; and w1, W(t_), w2
                    ; bic w0, w0, w2
                    ; orr w0, w0, w1
                    ; orr w0, w0, 2
                );
                self.field(Access::Str32, 0, layout::FLAGS);
                if self.dirty {
                    dynasm!(self.ops ; .arch aarch64 ; mov w28, w0);
                }
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
            }
            Uop::FlagsLoaded => {
                // As x86-64's.
                let at = self.stop_after();
                let quiet = self.ops.new_dynamic_label();
                self.field(Access::Ldr32, 0, layout::FLAGS);
                dynasm!(self.ops ; .arch aarch64 ; tst w0, 0x100 ; b.ne =>at ; tbz w0, 9, =>quiet);
                self.field(Access::Ldr8, 2, layout::IRQ_READY);
                dynasm!(self.ops ; .arch aarch64 ; cbnz w2, =>at ; =>quiet);
            }
            Uop::Sti => {
                // As x86-64's: interrupts are recognized after the next
                // instruction; with one waiting the execution loop runs
                // that, else the shadow ends where the next instruction
                // runs, in the block.
                let data = self.data;
                let at = self.stop_after();
                self.field(Access::Ldr32, 0, layout::FLAGS);
                dynasm!(self.ops ; .arch aarch64 ; orr w1, w0, 0x200);
                self.field(Access::Str32, 1, layout::FLAGS);
                let was_set = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; tbnz w0, 9, =>was_set ; movz w2, 1);
                self.field(Access::Str8, 2, layout::IRQ_SHADOW);
                dynasm!(self.ops ; .arch aarch64 ; =>was_set);
                self.field(Access::Ldr8, 2, layout::IRQ_READY);
                dynasm!(self.ops ; .arch aarch64 ; cbnz w2, =>at);
                if self.ix + 1 < data.count() {
                    dynasm!(self.ops ; .arch aarch64 ; movz w2, 0);
                    self.field(Access::Str8, 2, layout::IRQ_SHADOW);
                }
            }
            Uop::RepStart { t, count, max } => {
                // As x86-64's: a count up to `max`, not traced, runs here;
                // else the handler.
                let access = if count.size == 4 { Access::Ldr32 } else { Access::Ldr16 };
                self.field(access, r(t), gpr_offset(count));
                let at = self.ops.new_dynamic_label();
                self.field(Access::Ldr32, 0, layout::FLAGS);
                self.mov32(1, max);
                dynasm!(self.ops
                    ; .arch aarch64
                    // With TF set, the flags of a count over `max` (C).
                    ; tst w0, 0x100
                    ; ccmp W(r(t)), w1, 2, eq
                    ; b.hi =>at
                );
                let end = self.end();
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, leave: false });
                let top = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; cbz W(r(t)), =>end ; =>top);
                self.rep_top = Some(top);
            }
            Uop::RepEnd { t, zf } => {
                let top = self.rep_top.take().expect("RepStart before RepEnd");
                let out = self.ops.new_dynamic_label();
                // The iteration's comparison left the flags in W28 (ZF is
                // bit 6).
                match zf {
                    Some(true) => dynasm!(self.ops ; .arch aarch64 ; tbz w28, 6, =>out),
                    Some(false) => dynasm!(self.ops ; .arch aarch64 ; tbnz w28, 6, =>out),
                    None => {}
                }
                dynasm!(self.ops ; .arch aarch64 ; cbnz W(r(t)), =>top ; =>out);
            }
            Uop::FpuGuard { valid } => self.fpu_guard(valid),
            Uop::FBailPrecise { regs, when } => {
                let when = match when {
                    Precise::Int(x) => Precise::Int(self.values.x(x)),
                    when => when,
                };
                self.fpu_bail_precise(regs, when);
            }
            Uop::FGet { x, i } => {
                self.value(i);
                self.values.x_from_st(x, i);
            }
            Uop::FSet { i, x } => {
                self.values.st_from_x(i, x);
                self.fpu_store_st(i, self.values.x(x).0);
            }
            Uop::FPush { x, canon } => {
                self.fpu_known = self.fpu_known << 1 | 1;
                self.values.push();
                self.values.st_from_x(0, x);
                let x = self.values.x(x).0;
                if canon {
                    self.fpu_canon(x);
                }
                if let Some(p) = self.fpu_move_top(-1) {
                    self.set_top(p);
                    self.fpu_str(x, p);
                    self.set_byte(layout::fpu::STALE + p, 1);
                    self.set_byte(layout::fpu::TAGS + p, FPU_VALID);
                    return;
                }
                self.field(Access::Ldr64, 1, layout::fpu::TOP);
                dynasm!(self.ops ; .arch aarch64 ; sub w1, w1, 1 ; and w1, w1, 7);
                self.field(Access::Str64, 1, layout::fpu::TOP);
                self.fpu_store(1, x);
                self.fpu_tag(1, FPU_VALID);
            }
            Uop::FPop { n } => {
                self.fpu_known >>= n;
                self.values.pop(n);
                if self.fpu_top.is_some() {
                    for i in 0..n {
                        let p = self.fpu_reg(i).expect("known top");
                        self.set_byte(layout::fpu::TAGS + p, FPU_EMPTY);
                    }
                    let top = self.fpu_move_top(n as i8).expect("known top");
                    self.set_top(top);
                    return;
                }
                self.field(Access::Ldr64, 1, layout::fpu::TOP);
                for _ in 0..n {
                    self.fpu_tag(1, FPU_EMPTY);
                    dynasm!(self.ops ; .arch aarch64 ; add w1, w1, 1 ; and w1, w1, 7);
                }
                self.field(Access::Str64, 1, layout::fpu::TOP);
            }
            Uop::FCopy { dst, src } if self.fpu_top.is_some() => {
                let (host, single) = (self.value(src), self.values.st_single(src));
                let from = self.fpu_reg(src).expect("known top");
                let to = match dst {
                    Some(dst) => self.fpu_reg(dst).expect("known top"),
                    None => {
                        self.fpu_known = self.fpu_known << 1 | 1;
                        self.values.push();
                        let to = self.fpu_move_top(-1).expect("known top");
                        self.set_top(to);
                        to
                    }
                };
                self.set_byte(layout::fpu::TAGS + to, FPU_VALID);
                self.values.set_st(dst.unwrap_or(0), host, single);
                self.fpu_str(host, to);
                self.field(Access::Ldr8, 4, layout::fpu::STALE + from);
                self.field(Access::Str8, 4, layout::fpu::STALE + to);
                self.cpu_addr(1, layout::fpu::X80 + 16 * from);
                self.cpu_addr(2, layout::fpu::X80 + 16 * to);
                dynasm!(self.ops ; .arch aarch64 ; ldr q16, [x1] ; str q16, [x2]);
            }
            Uop::FCopy { dst, src } => {
                let host = self.value(src);
                let single = self.values.st_single(src);
                // W1 the source's physical number, W3 the destination's.
                self.field(Access::Ldr64, 0, layout::fpu::TOP);
                dynasm!(self.ops ; .arch aarch64 ; add w1, w0, src as u32 ; and w1, w1, 7);
                match dst {
                    Some(dst) => {
                        dynasm!(self.ops ; .arch aarch64 ; add w3, w0, dst as u32 ; and w3, w3, 7);
                        self.fpu_tag(3, FPU_VALID);
                    }
                    None => {
                        self.fpu_known = self.fpu_known << 1 | 1;
                        self.values.push();
                        dynasm!(self.ops ; .arch aarch64 ; sub w3, w0, 1 ; and w3, w3, 7);
                        self.field(Access::Str64, 3, layout::fpu::TOP);
                        self.fpu_tag(3, FPU_VALID);
                    }
                }
                self.values.set_st(dst.unwrap_or(0), host, single);
                self.fpu_move(1, 3, host);
            }
            Uop::FXch { i, fast } => {
                const C1: u32 = 0x200;
                let (top, other) = (self.value(0), self.value(i));
                self.values.exchange(i);
                if let (Some(p), Some(q)) = (self.fpu_reg(0), self.fpu_reg(i)) {
                    self.fpu_str(other, p);
                    self.fpu_str(top, q);
                    let (stale_p, stale_q) = (layout::fpu::STALE + p, layout::fpu::STALE + q);
                    if fast {
                        self.set_byte(stale_p, 1);
                        self.field(Access::Str8, 4, stale_q);
                    } else {
                        self.field(Access::Ldr8, 4, stale_p);
                        self.field(Access::Ldr8, 5, stale_q);
                        self.field(Access::Str8, 5, stale_p);
                        self.field(Access::Str8, 4, stale_q);
                        self.cpu_addr(1, layout::fpu::X80 + 16 * p);
                        self.cpu_addr(2, layout::fpu::X80 + 16 * q);
                        dynasm!(self.ops
                            ; .arch aarch64
                            ; ldr q16, [x1]
                            ; ldr q17, [x2]
                            ; str q17, [x1]
                            ; str q16, [x2]
                        );
                    }
                    self.field(Access::Ldr16, 4, layout::fpu::FLAGS);
                    dynasm!(self.ops ; .arch aarch64 ; movz w5, C1 ; bic w4, w4, w5);
                    self.field(Access::Str16, 4, layout::fpu::FLAGS);
                    return;
                }
                // W1 ST(0)'s physical number, W3 ST(i)'s.
                self.field(Access::Ldr64, 1, layout::fpu::TOP);
                dynasm!(self.ops ; .arch aarch64 ; add w3, w1, i as u32 ; and w3, w3, 7);
                self.cpu_addr(2, layout::fpu::F64);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; str D(other), [x2, x1, lsl 3]
                    ; str D(top), [x2, x3, lsl 3]
                );
                self.cpu_addr(2, layout::fpu::STALE);
                if fast {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; movz w4, 1
                        ; strb w4, [x2, x1]
                        ; strb w4, [x2, x3]
                    );
                } else {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ldrb w4, [x2, x1]
                        ; ldrb w5, [x2, x3]
                        ; strb w5, [x2, x1]
                        ; strb w4, [x2, x3]
                    );
                    self.cpu_addr(2, layout::fpu::X80);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; lsl w4, w1, 4
                        ; lsl w5, w3, 4
                        ; ldr q16, [x2, x4]
                        ; ldr q17, [x2, x5]
                        ; str q17, [x2, x4]
                        ; str q16, [x2, x5]
                    );
                }
                self.cpu_addr(2, layout::fpu::FLAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldrh w4, [x2]
                    ; movz w5, C1
                    ; bic w4, w4, w5
                    ; strh w4, [x2]
                );
            }
            Uop::FFromT { x, t, kind } => {
                let host = self.values.free();
                self.values.set_x(x, host, kind == FKind::Single);
                match kind {
                    FKind::Single => dynasm!(self.ops
                        ; .arch aarch64
                        ; fmov s16, W(r(t))
                        ; fcvt D(host), s16
                    ),
                    FKind::Int => dynasm!(self.ops ; .arch aarch64 ; scvtf D(host), W(r(t))),
                }
            }
            Uop::FToX80 { t, part } => {
                // From the 80 bits where they aren't stale, else the
                // handlers'.
                self.fpu_phys(1, 0);
                self.cpu_addr(2, layout::fpu::STALE);
                dynasm!(self.ops ; .arch aarch64 ; ldrb w3, [x2, x1] ; cbnz w3, >x80_stale);
                self.cpu_addr(2, layout::fpu::X80);
                dynasm!(self.ops ; .arch aarch64 ; add x2, x2, x1, lsl 4);
                if part == 2 {
                    dynasm!(self.ops ; .arch aarch64 ; ldrh W(r(t)), [x2, 8]);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; ldr W(r(t)), [x2, part as u32 * 4]);
                }
                dynasm!(self.ops ; .arch aarch64 ; b >x80_done ; x80_stale:);
                self.fpu_op(3 << 13 | part as u32, None);
                dynasm!(self.ops ; .arch aarch64 ; mov W(r(t)), w0 ; x80_done:);
            }
            Uop::FToSingle { t, x } if self.values.single(x) => {
                // A single that was loaded, unchanged: the way back is exact
                // under every rounding.
                let x = self.values.x(x).0;
                dynasm!(self.ops ; .arch aarch64 ; fcvt s16, D(x) ; fmov W(r(t)), s16);
            }
            Uop::FToSingle { t, x } => {
                // As x86-64's. (The handler's call keeps the doubles.)
                let x = self.values.x(x).0;
                let nearest = self.rounds_to_nearest();
                if self.fpu_doubles & 1 == 0 {
                    if !nearest {
                        self.field(Access::Ldr16, 0, layout::fpu::CONTROL);
                        dynasm!(self.ops ; .arch aarch64 ; tst w0, 0xC00 ; b.ne >single_regs);
                    }
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; fmov x0, D(x)
                        ; tst w0, 0x0FFF_FFFF
                        ; b.ne >single_inline
                        ; single_regs:
                    );
                    self.fpu_phys(1, 0);
                    self.cpu_addr(2, layout::fpu::STALE);
                    dynasm!(self.ops ; .arch aarch64 ; ldrb w3, [x2, x1] ; cbnz w3, >single_inline);
                    self.cpu_addr(2, layout::fpu::X80);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; add x2, x2, x1, lsl 4
                        ; ldr x0, [x2]
                        ; tst x0, 0x7FF
                    );
                    if nearest {
                        dynasm!(self.ops ; .arch aarch64 ; b.eq >single_inline);
                    } else {
                        // As x86-64's.
                        dynasm!(self.ops
                            ; .arch aarch64
                            ; b.ne >single_call
                            ; cbz x0, >single_inline
                            ; fcmp D(x), 0.0
                            ; b.ne >single_inline
                            ; single_call:
                        );
                    }
                    self.fpu_op(5 << 13, None);
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; mov W(r(t)), w0
                        ; b >single_done
                    );
                }
                dynasm!(self.ops
                    ; .arch aarch64
                    ; single_inline:
                    ; fcvt s16, D(x)
                    ; fmov W(r(t)), s16
                );
                if nearest {
                    dynasm!(self.ops ; .arch aarch64 ; single_done:);
                    return;
                }
                self.field(Access::Ldr16, 0, layout::fpu::CONTROL);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; and w0, w0, 0xC00
                    ; cbz w0, >single_done
                    ; fcvt d17, s16
                    ; cmp w0, 0x800
                    ; b.eq >single_up
                    ; cmp w0, 0x400
                    ; b.eq >single_down
                    // Toward zero: down from a positive single, up from a
                    // negative one.
                    ; tbnz W(r(t)), 31, >single_up
                    ; single_down:
                    // The nearest single above the value (not a NaN): the
                    // next one down.
                    ; fcmp d17, D(x)
                    ; b.le >single_done
                    ; tbnz W(r(t)), 31, >single_inc
                    ; b >single_dec
                    ; single_up:
                    ; fcmp D(x), d17
                    ; b.le >single_done
                    ; tbnz W(r(t)), 31, >single_dec
                    // A negative single's bits count away from zero.
                    ; single_inc:
                    ; add WSP(r(t)), WSP(r(t)), 1
                    ; b >single_done
                    ; single_dec:
                    ; sub WSP(r(t)), WSP(r(t)), 1
                    ; single_done:
                );
            }
            Uop::FLoad64 { x, m, canon } => {
                let host = self.values.free();
                self.values.set_x(x, host, false);
                dynasm!(self.ops ; .arch aarch64 ; ldr D(host), [x21, X(r(m))]);
                if canon {
                    self.fpu_canon(host);
                }
            }
            Uop::FPushInt64 { m } => {
                // As x86-64's: the double rounded to nearest, X3 the
                // significand and W5 the sign and exponent.
                self.fpu_known = self.fpu_known << 1 | 1;
                let top = self.fpu_move_top(-1);
                let host = self.values.free();
                self.values.push();
                self.values.set_st(0, host, false);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldr x0, [x21, X(r(m))]
                    ; scvtf D(host), x0
                    ; cmp x0, 0
                    ; cneg x3, x0, lt
                    ; cset w5, lt
                    ; lsl w5, w5, 15
                    ; clz x4, x3
                    ; lsl x3, x3, x4
                    ; cbz x3, >fild64_zero
                    ; movz w0, 16383 + 63
                    ; sub w0, w0, w4
                    ; orr w5, w5, w0
                    ; fild64_zero:
                );
                if let Some(p) = top {
                    self.set_top(p);
                    self.fpu_str(host, p);
                    self.set_byte(layout::fpu::STALE + p, 0);
                    self.set_byte(layout::fpu::TAGS + p, FPU_VALID);
                    self.cpu_addr(2, layout::fpu::X80 + 16 * p);
                    dynasm!(self.ops ; .arch aarch64 ; stp x3, x5, [x2]);
                    return;
                }
                self.field(Access::Ldr64, 1, layout::fpu::TOP);
                dynasm!(self.ops ; .arch aarch64 ; sub w1, w1, 1 ; and w1, w1, 7);
                self.field(Access::Str64, 1, layout::fpu::TOP);
                self.cpu_addr(2, layout::fpu::F64);
                dynasm!(self.ops ; .arch aarch64 ; str D(host), [x2, x1, lsl 3]);
                self.cpu_addr(2, layout::fpu::STALE);
                dynasm!(self.ops ; .arch aarch64 ; strb wzr, [x2, x1]);
                self.fpu_tag(1, FPU_VALID);
                self.cpu_addr(2, layout::fpu::X80);
                dynasm!(self.ops ; .arch aarch64 ; add x2, x2, x1, lsl 4 ; stp x3, x5, [x2]);
            }
            Uop::FToHalf { t, x, high } => {
                let x = self.values.x(x).0;
                dynasm!(self.ops ; .arch aarch64 ; fmov X(r(t)), D(x));
                if high {
                    dynasm!(self.ops ; .arch aarch64 ; lsr X(r(t)), X(r(t)), 32);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; mov W(r(t)), W(r(t)));
                }
            }
            Uop::FToInt { t, x, size } => self.fpu_to_int(t, self.values.x(x), size),
            Uop::FToInt64 { lo, hi, x } => self.fpu_to_int64(lo, hi, self.values.x(x)),
            Uop::FMul { a, b } => {
                let (to, a, b) = self.fpu_operands(a, b);
                dynasm!(self.ops ; .arch aarch64 ; fmul D(to), D(a), D(b));
            }
            Uop::FAdd { a, b, sub } => {
                let (to, a, b) = self.fpu_operands(a, b);
                if sub {
                    dynasm!(self.ops ; .arch aarch64 ; fsub D(to), D(a), D(b));
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; fadd D(to), D(a), D(b));
                }
            }
            Uop::FDiv { i, num, den } => {
                let (num, den) = (self.values.x(num).0, self.values.x(den).0);
                let host = self.values.free();
                self.values.set_st(i, host, false);
                dynasm!(self.ops ; .arch aarch64 ; fdiv D(host), D(num), D(den));
                self.fpu_store_st(i, host);
                // A division by 0 (not a NaN, which compares unordered) is
                // finished by the handler.
                dynasm!(self.ops
                    ; .arch aarch64
                    ; fcmp D(den), 0.0
                    ; b.ne >fdiv_done
                    ; mov x0, x19
                    ; mov x1, x20
                );
                self.mov32(2, i as u32);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldr x16, [x20, (CTX_FPU + 24) as u32]
                    ; blr x16
                );
                self.called();
                self.fpu_load(host, i);
                dynasm!(self.ops ; .arch aarch64 ; fdiv_done:);
            }
            Uop::FAddSt { dst, a, b, sub } => self.fpu_sum([a, b, dst], sub, None),
            Uop::FChs => self.fpu_sign(true),
            Uop::FAbs => self.fpu_sign(false),
            // This changes ST(0) alone.
            Uop::FRndint => {
                self.values.set_st(0, 0, false);
                self.fpu_op(6 << 13, None);
            }
            Uop::FTrig { op } => {
                self.values.forget();
                self.fpu_op(op.reg_op() << 13, None);
                if op.pushes() {
                    self.fpu_top = None;
                    // As x86-64's: the registers known in range or out of it.
                    self.fpu_known &= self.fpu_known << 1 | 1;
                }
            }
            Uop::FYl2x => {
                self.values.forget();
                self.fpu_known >>= 1;
                self.fpu_top = None;
                self.fpu_op(FYL2X_REG_OP << 13, None);
            }
            Uop::FHandler { op } => {
                self.values.forget();
                if op.pops() {
                    self.fpu_known >>= 1;
                    self.fpu_top = None;
                }
                self.fpu_op(op.reg_op() << 13, None);
            }
            Uop::FLoadConst { c } => {
                self.values.forget();
                self.fpu_known = self.fpu_known << 1 | 1;
                self.fpu_move_top(-1);
                self.fpu_op(c.reg_op() << 13, None);
            }
            Uop::FSqrt => {
                const C1: u32 = 0x200;
                // The root inline where the double is above 0, else (a
                // zero, a negative value or a NaN, which compares
                // unordered) the handler's.
                let from = self.value(0);
                let host = self.values.free();
                self.values.set_st(0, host, false);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; fcmp D(from), 0.0
                    ; b.le >fsqrt_other
                    ; fsqrt D(host), D(from)
                );
                self.fpu_store_st(0, host);
                self.cpu_addr(2, layout::fpu::FLAGS);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; ldrh w4, [x2]
                    ; movz w5, C1
                    ; bic w4, w4, w5
                    ; strh w4, [x2]
                    ; b >fsqrt_done
                    ; fsqrt_other:
                );
                self.fpu_op(4 << 13, None);
                self.fpu_load(host, 0);
                dynasm!(self.ops ; .arch aarch64 ; fsqrt_done:);
            }
            Uop::FLoad80 { m } => {
                self.values.forget();
                self.fpu_known = self.fpu_known << 1 | 1;
                self.fpu_move_top(-1);
                self.fpu_op(2 << 13, Some(m));
            }
            Uop::FAddValue { kind, x } => {
                use crate::instructions::fpu::arithmetic::{ADD_VALUE, SUB_VALUE};
                // 8: the double in D16.
                let (a, b, sub) = match kind {
                    ADD_VALUE => (0, 8, false),
                    SUB_VALUE => (0, 8, true),
                    _ => (8, 0, true),
                };
                let x = self.values.x(x).0;
                self.fpu_sum([a, b, 0], sub, Some((x, kind)));
            }
            Uop::FCom { a, b, regs } => {
                let (a, b) = (self.values.x(a), self.values.x(b));
                self.fpu_compare(a, b, regs);
            }
            Uop::FStatus { t } => {
                let t = r(t);
                self.field(Access::Ldr16, t, layout::fpu::FLAGS);
                if let Some(top) = self.fpu_reg(0) {
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; movz w1, top as u32
                        ; bfi W(t), w1, 11, 3
                    );
                    return;
                }
                self.field(Access::Ldr64, 1, layout::fpu::TOP);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; movz w2, 0x3800
                    ; bic W(t), W(t), w2
                    ; and w1, w1, 7
                    ; orr W(t), W(t), w1, lsl 11
                );
            }
            Uop::FGetControl { t } => self.field(Access::Ldr16, r(t), layout::fpu::CONTROL),
            Uop::FSetControl { t } => {
                self.fpu_rounding = None;
                self.field(Access::Str16, r(t), layout::fpu::CONTROL);
            }
            // (`SIMD` is false: the handlers run these instructions.)
            Uop::SimdGuard { .. }
            | Uop::BailMisaligned { .. }
            | Uop::BailUnlessStorable { .. }
            | Uop::VLoad { .. }
            | Uop::VOp { .. }
            | Uop::VFloat { .. }
            | Uop::VToT { .. }
            | Uop::VSet { .. }
            | Uop::VStore { .. }
            | Uop::EnterMmx
            | Uop::Emms => unreachable!("MMX and SSE aren't translated for ARM64"),
        }
    }

    /// The register = the low bytes of W`reg`, stored as wide as it is (a
    /// Cortex-A76 runs that faster than merging the bytes into the whole
    /// dword).
    fn set_gpr(&mut self, g: Gpr, reg: u8) {
        let access = match g.size {
            4 => Access::Str32,
            2 => Access::Str16,
            _ => Access::Str8,
        };
        self.field(access, reg, gpr_offset(g));
    }

    /// W`t` += v. W9 is changed.
    fn add_const(&mut self, t: u8, v: u32) {
        let minus = v.wrapping_neg();
        if v == 0 {
        } else if v < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; add WSP(t), WSP(t), v);
        } else if minus < 4096 {
            dynasm!(self.ops ; .arch aarch64 ; sub WSP(t), WSP(t), minus);
        } else {
            self.mov32(9, v);
            dynasm!(self.ops ; .arch aarch64 ; add W(t), W(t), w9);
        }
    }

    /// W`to` = the register, zero-extended.
    fn load_gpr(&mut self, to: u8, g: Gpr) {
        let access = match g.size {
            4 => Access::Ldr32,
            2 => Access::Ldr16,
            _ => Access::Ldr8,
        };
        self.field(access, to, gpr_offset(g));
    }

    fn value_w0(&mut self, src: Src) {
        match src {
            Src::T(t) => dynasm!(self.ops ; .arch aarch64 ; mov w0, W(r(t))),
            Src::Imm(v) => self.mov32(0, v),
        }
    }

    /// Check the operand at seg:t as `Cpu::mem_ref` does, inline within a
    /// page (through the TLB with paging on), and leave its handle in t:
    /// the address in RAM, or the physical address of memory that isn't
    /// plain RAM (`DEV_BIT`). What the block's environment says (flat and
    /// plain segments, paging, CPL, the A20 gate) isn't checked again, as
    /// `x64::Gen::memref` has it.
    /// Where a memory reference's slow paths come back to, if it is still
    /// pending (`ram_back`).
    fn settle_ram(&mut self) {
        if let Some((_, back)) = self.ram_back.take() {
            dynasm!(self.ops ; .arch aarch64 ; =>back);
        }
    }

    /// Go to `slow` unless handle `m` is RAM's: right after the memory
    /// reference that made it, only where its slow paths made it.
    fn ram_or(&mut self, m: T, slow: DynamicLabel) {
        match self.ram_back.take() {
            Some((t, back)) if t == m => {
                let ram = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; =>ram);
                self.slow.push(Slow::Recheck { at: back, m, slow, ram });
            }
            pending => {
                self.ram_back = pending;
                self.settle_ram();
                dynasm!(self.ops ; .arch aarch64 ; tst X(r(m)), NOT_RAM ; b.ne =>slow);
            }
        }
    }

    /// After a call: the addresses kept for runs are gone, as the call may
    /// have changed the host's registers, the TLB or what a page is. The
    /// runs' next accesses make their own checks.
    fn called(&mut self) {
        for (k, reg) in KEPT_REGS.into_iter().enumerate() {
            if self.runs.kept[self.ix] >> k & 1 != 0 {
                dynasm!(self.ops ; .arch aarch64 ; movz W(reg), 0);
            }
        }
    }

    /// `memref` for an operand of a run. The first checks the run's range
    /// against one TLB entry, whose tag a range in two pages and a page that
    /// isn't plain RAM (or one not to be written, for a run that writes)
    /// miss, and keeps its address in RAM. The others take that, unless it
    /// is 0 (which is also the range's at the start of RAM).
    fn ranged(&mut self, t: T, seg: Seg, size: u8, write: bool, slot: u8, o: Operand) {
        let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
        let (t_, reg) = (r(t), KEPT_REGS[o.reg as usize]);
        let mut miss = None;
        if o.first {
            let label = self.ops.new_dynamic_label();
            miss = Some(label);
            let mut addr = t_;
            if o.at != 0 {
                addr = 0;
                dynasm!(self.ops ; .arch aarch64 ; sub w0, WSP(t_), o.at);
            }
            self.tlb_entry(addr);
            dynasm!(self.ops ; .arch aarch64 ; add w1, WSP(addr), o.span - 1 ; and w1, w1, !0xFFFu32);
            let delta = layout::TLB_JIT_DELTA as i32;
            if o.write {
                dynasm!(self.ops ; .arch aarch64 ; ldp w4, w5, [x6, delta]);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; ldp w5, w4, [x6, delta - 4]);
            }
            dynasm!(self.ops ; .arch aarch64 ; cmp w5, w1 ; b.ne =>label ; add W(reg), W(addr), w4);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; cbz W(reg), =>at);
        }
        dynasm!(self.ops ; .arch aarch64 ; add WSP(t_), WSP(reg), o.at);
        self.ram_back = Some((t, back));
        let desc = memref_desc(seg, size, write, slot);
        let fault = self.memory_fault();
        let ea = self.ea.take();
        self.slow.push(Slow::Ranged { at, miss, back, t, reg: o.reg, ea, desc, fault });
    }

    fn memref(&mut self, t: T, seg: Seg, size: u8, write: bool, slot: u8, known: Option<u32>) {
        let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
        let t_ = r(t);
        if let Some(operand) = self.operand.take() {
            return self.ranged(t, seg, size, write, slot, operand);
        }
        let bits = self.env.bits;
        let (paging, a20) = (bits & super::ENV_PAGING != 0, bits & super::ENV_A20 != 0);
        let unloaded = self.loaded_segs >> seg as u8 & 1 == 0;
        let flat = bits & super::ENV_FLAT << seg as u32 != 0 && unloaded;
        let plain = bits & super::ENV_PLAIN << seg as u32 != 0 && unloaded;
        let big = bits & super::ENV_BIG << seg as u32 != 0 && unloaded;
        let size32 = size as u32;
        let last = size32 - 1;
        // W0 = the linear address: a flat segment's is the offset (a wrap
        // past 4 GB goes past the end of RAM below; with paging off and the
        // A20 gate open, it is the physical address in T itself, and with
        // both on, the TLB's lookup takes it from there), else the
        // segment's limit and type are checked as `seg_linear` does, and
        // its base added.
        let addr = if flat && a20 { t_ } else { 0 };
        if flat {
            if addr == 0 {
                dynasm!(self.ops ; .arch aarch64 ; mov w0, W(t_));
            }
        } else {
            let need = if write { layout::RIGHT_WRITE } else { layout::RIGHT_READ } as u32;
            // W1 the last byte's offset (a constant offset's where it
            // doesn't wrap: known).
            match known.and_then(|v| v.checked_add(last)) {
                Some(end) if !big => self.mov32(1, end),
                Some(_) => {}
                None if size > 1 => {
                    dynasm!(self.ops ; .arch aarch64 ; add w1, WSP(t_), last ; cmp w1, W(t_) ; b.lo =>at);
                }
                None if !big => dynasm!(self.ops ; .arch aarch64 ; mov w1, W(t_)),
                None => {}
            }
            if !plain {
                self.field(Access::Ldr32, 2, seg_field(seg, layout::SEG_LO));
                dynasm!(self.ops ; .arch aarch64 ; cmp W(t_), w2 ; b.lo =>at);
            }
            // (Every offset is in a big segment's limits.)
            if !big {
                self.field(Access::Ldr32, 2, seg_field(seg, layout::SEG_HI));
                dynasm!(self.ops ; .arch aarch64 ; cmp w1, w2 ; b.hi =>at);
            }
            if !plain {
                self.field(Access::Ldr8, 2, seg_field(seg, layout::SEG_RIGHTS));
                dynasm!(self.ops ; .arch aarch64 ; tst w2, need ; b.eq =>at);
            }
            self.field(Access::Ldr32, 2, seg_field(seg, layout::SEG_BASE));
            dynasm!(self.ops ; .arch aarch64 ; add w0, W(t_), w2);
        }
        if paging && a20 {
            // As x86-64's: the entry's tag for this code must be the last
            // byte's page, which an operand in two pages and a page that
            // isn't plain RAM miss, and its delta takes the address to RAM.
            const _: () = assert!(
                layout::TLB_JIT_READ + 4 == layout::TLB_JIT_DELTA
                    && layout::TLB_JIT_DELTA + 4 == layout::TLB_JIT_WRITE
            );
            self.tlb_entry(addr);
            if size > 1 {
                dynasm!(self.ops ; .arch aarch64 ; add w1, WSP(addr), last ; and w1, w1, !0xFFFu32);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; and w1, W(addr), !0xFFFu32);
            }
            let (dev, delta) = (self.ops.new_dynamic_label(), layout::TLB_JIT_DELTA as i32);
            if write {
                dynasm!(self.ops ; .arch aarch64 ; ldp w4, w5, [x6, delta]);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; ldp w5, w4, [x6, delta - 4]);
            }
            dynasm!(self.ops
                ; .arch aarch64
                ; cmp w5, w1
                ; b.ne =>dev
                ; add W(t_), W(addr), w4
            );
            self.ram_back = Some((t, back));
            let desc = memref_desc(seg, size, write, slot);
            let fault = self.memory_fault();
            self.slow.push(Slow::Paged { at: dev, back, t, addr, desc, fault });
            if !flat {
                self.slow.push(Slow::MemRef { at, back, t, desc, fault });
            }
            return;
        }
        if paging || !a20 {
            // An operand in two pages takes two translations (or with the
            // A20 gate closed, may wrap around at a megabyte).
            if size > 1 {
                dynasm!(self.ops
                    ; .arch aarch64
                    ; and w1, w0, 0xFFF
                    ; cmp w1, 0x1000 - size32
                    ; b.hi =>at
                );
            }
        }
        if paging {
            self.tlb_phys(addr, write, at);
        }
        if !a20 {
            dynasm!(self.ops ; .arch aarch64 ; and w0, w0, !0x10_0000u32);
        }
        // In plain RAM: none of its bytes in the video memory and ROMs from
        // A0000h to FFFFFh, and not past the end of RAM: in extended memory
        // (looked at first in 32-bit code) or below the video memory. (With
        // paging off and the A20 gate open, an operand in two pages of RAM
        // is too: they are next to each other.) Elsewhere within a page,
        // the bus reaches it by its physical address (`Slow::Dev`).
        let dev = self.ops.new_dynamic_label();
        let ram = self.ops.new_dynamic_label();
        let extended = self.env.ram_len.checked_sub(EXTENDED + size32);
        let below = |g: &mut Self| {
            dynasm!(g.ops
                ; .arch aarch64
                ; add x1, XSP(addr), last
                ; cmp x1, VIDEO >> 12, lsl 12
            );
        };
        let above = |g: &mut Self, limit: u32| {
            dynasm!(g.ops ; .arch aarch64 ; sub w1, WSP(addr), EXTENDED >> 12, lsl 12);
            g.mov32(2, limit);
            dynasm!(g.ops ; .arch aarch64 ; cmp w1, w2);
        };
        // (A flat segment's constant offset is known to be.)
        let in_ram = |v: u32| {
            let end = v as u64 + last as u64;
            (end < VIDEO as u64 || v >= EXTENDED) && v <= self.env.ram_len.wrapping_sub(size32) && size32 <= self.env.ram_len
        };
        if !(addr == t_ && known.is_some_and(in_ram)) {
            match extended {
                Some(limit) if self.env.bits & 1 != 0 => {
                    above(self, limit);
                    dynasm!(self.ops ; .arch aarch64 ; b.ls =>ram);
                    below(self);
                    dynasm!(self.ops ; .arch aarch64 ; b.hs =>dev);
                }
                Some(limit) => {
                    below(self);
                    dynasm!(self.ops ; .arch aarch64 ; b.lo =>ram);
                    above(self, limit);
                    dynasm!(self.ops ; .arch aarch64 ; b.hi =>dev);
                }
                None => {
                    below(self);
                    dynasm!(self.ops ; .arch aarch64 ; b.hs =>dev);
                }
            }
        }
        dynasm!(self.ops ; .arch aarch64 ; =>ram);
        if addr != t_ {
            dynasm!(self.ops ; .arch aarch64 ; mov W(t_), w0);
        }
        self.ram_back = Some((t, back));
        let desc = memref_desc(seg, size, write, slot);
        let fault = self.memory_fault();
        self.slow.push(Slow::Dev { at: dev, back, slow: at, t, addr, size });
        self.slow.push(Slow::MemRef { at, back, t, desc, fault });
    }

    /// X6 = the TLB's entry for the page of the linear address in W`addr`,
    /// in the set of the privilege level. W3 is changed.
    fn tlb_entry(&mut self, addr: u8) {
        const BITS: u32 = layout::TLB_SET.trailing_zeros();
        let set = self.tlb_set();
        dynasm!(self.ops
            ; .arch aarch64
            ; ubfx w3, W(addr), 12, BITS
            ; ldr x6, [x20, set]
            ; add x6, x6, x3, lsl TLB_ENTRY_SHIFT
        );
    }

    /// Where the context has the TLB's set of the privilege level.
    fn tlb_set(&self) -> u32 {
        CTX_TLB as u32 + if self.env.bits & super::ENV_USER != 0 { 8 } else { 0 }
    }

    /// W0 = the physical address of the linear one in W`addr`, from the
    /// TLB; to `miss`, with W`addr` as it is, where the TLB doesn't have
    /// its page for a read, or for a write (`write`). W1, W3 to W5 and X6
    /// are changed.
    fn tlb_phys(&mut self, addr: u8, write: bool, miss: DynamicLabel) {
        const _: () = assert!(
            layout::TLB_READ_TAG + 4 == layout::TLB_PHYS
                && layout::TLB_PHYS + 4 == layout::TLB_WRITE_TAG
        );
        self.tlb_entry(addr);
        let phys = layout::TLB_PHYS as i32;
        if write {
            dynasm!(self.ops ; .arch aarch64 ; ldp w4, w5, [x6, phys]);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; ldp w5, w4, [x6, phys - 4]);
        }
        // The tag is the page + 1.
        dynasm!(self.ops
            ; .arch aarch64
            ; lsr w1, W(addr), 12
            ; add w1, w1, 1
            ; cmp w5, w1
            ; b.ne =>miss
            ; and w0, W(addr), 0xFFF
            ; orr w0, w0, w4
        );
    }

    /// Set (Some(true)), clear or complement the flags in `mask`, in W28
    /// or in the CPU.
    fn flag_op(&mut self, mask: u32, set: Option<bool>, in_w28: bool) {
        let reg = if in_w28 { 28 } else { 0 };
        if !in_w28 {
            self.field(Access::Ldr32, 0, layout::FLAGS);
        }
        self.mov32(1, mask);
        match set {
            Some(true) => dynasm!(self.ops ; .arch aarch64 ; orr W(reg), W(reg), w1),
            Some(false) => dynasm!(self.ops ; .arch aarch64 ; bic W(reg), W(reg), w1),
            None => dynasm!(self.ops ; .arch aarch64 ; eor W(reg), W(reg), w1),
        }
        if !in_w28 {
            self.field(Access::Str32, 0, layout::FLAGS);
        }
    }

    /// Put the guest's arithmetic flags from W28 into the CPU, if they are
    /// there. W6, W8 and W9 are changed.
    fn flags_back(&mut self) {
        if self.dirty {
            self.field(Access::Ldr32, 8, layout::FLAGS);
            self.mov32(9, ARITH);
            dynasm!(self.ops
                ; .arch aarch64
                ; bic w8, w8, w9
                ; and w6, w28, w9
                ; orr w8, w8, w6
            );
            self.field(Access::Str32, 8, layout::FLAGS);
        }
    }

    /// The guest's flags in W28, where a block leaves for another one.
    fn flags_w28(&mut self) {
        if !self.dirty {
            self.field(Access::Ldr32, 28, layout::FLAGS);
            self.dirty = true;
        }
    }

    /// Put the flags `need` from W5 (whose other bits are 0 or dead) into
    /// the guest's flags in W28. The others stay, from the CPU if they
    /// aren't in W28 yet and are live.
    fn merge(&mut self, need: u32) {
        if ARITH & !need & self.live_after == 0 {
            dynasm!(self.ops ; .arch aarch64 ; mov w28, w5);
        } else {
            if !self.dirty {
                self.field(Access::Ldr32, 28, layout::FLAGS);
            }
            self.mov32(9, need);
            dynasm!(self.ops
                ; .arch aarch64
                ; bic w28, w28, w9
                ; and w5, w5, w9
                ; orr w28, w28, w5
            );
        }
        self.dirty = true;
    }

    /// W5 = the flags `need`: those of `regs` (CF, OF, AF) from W1, W2 and
    /// W3, which hold 0 or 1, those of `ones` set, SF, ZF and PF from the
    /// result in W0 (`bits` wide), and the rest 0.
    ///
    /// The bitfield instructions' `lsb` operands are single names
    /// throughout: dynasm pastes a run-time `lsb` into its range check
    /// (`31 - lsb`) as it is, so `bits - 1` there would check `31 - bits -
    /// 1`, which underflows at 32 bits (a panic in debug builds).
    fn flags_w5(&mut self, bits: u32, need: u32, regs: u32, ones: u32) {
        if need == 0 {
            return;
        }
        let sign = bits - 1;
        let mut first = true;
        for (flag, reg, at) in [(CF, 1, 0), (AF, 3, 4), (OF, 2, 11)] {
            if need & regs & flag != 0 {
                self.put_w5(&mut first, reg, at);
            }
        }
        if need & PF != 0 {
            dynasm!(self.ops
                ; .arch aarch64
                ; and w6, w0, 0xFF
                ; add x6, x20, x6
                ; ldrb w6, [x6, CTX_PARITY as u32]
            );
            self.put_w5(&mut first, 6, 0);
        }
        if need & ZF != 0 {
            dynasm!(self.ops ; .arch aarch64 ; cmp w0, 0 ; cset w6, eq);
            self.put_w5(&mut first, 6, 6);
        }
        if need & SF != 0 {
            dynasm!(self.ops ; .arch aarch64 ; ubfx w6, w0, sign, 1);
            self.put_w5(&mut first, 6, 7);
        }
        let ones = need & ones;
        if first {
            self.mov32(5, ones);
        } else if ones == AF {
            dynasm!(self.ops ; .arch aarch64 ; orr w5, w5, AF);
        } else if ones != 0 {
            self.mov32(6, ones);
            dynasm!(self.ops ; .arch aarch64 ; orr w5, w5, w6);
        }
    }

    /// W5 = W`reg` << `at`, or W5 |= that after the first.
    fn put_w5(&mut self, first: &mut bool, reg: u8, at: u32) {
        if *first {
            dynasm!(self.ops ; .arch aarch64 ; lsl w5, W(reg), at);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; orr w5, w5, W(reg), lsl at);
        }
        *first = false;
    }

    /// W0 = W0 & the size's mask.
    fn cut(&mut self, size: u8) {
        match size {
            1 => dynasm!(self.ops ; .arch aarch64 ; and w0, w0, 0xFF),
            2 => dynasm!(self.ops ; .arch aarch64 ; and w0, w0, 0xFFFF),
            _ => {}
        }
    }

    /// An addition (`sub` false) or subtraction of W11 from W10 whose full
    /// result is in X0 (a 64-bit sum or difference of the zero-extended
    /// operands): W0 becomes the result, and W5 its flags `need`.
    fn arith_flags(&mut self, size: u8, sub: bool, need: u32) {
        let bits = size as u32 * 8;
        let sign = bits - 1;
        if need & CF != 0 {
            if sub {
                // A borrow makes the 64-bit difference negative.
                dynasm!(self.ops ; .arch aarch64 ; lsr x1, x0, 63);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; lsr x1, x0, bits);
            }
        }
        self.cut(size);
        if need & OF != 0 {
            if sub {
                // OF: the operands' signs differ and the result's is the
                // subtrahend's.
                dynasm!(self.ops ; .arch aarch64 ; eor w2, w10, w11 ; eor w3, w10, w0 ; and w2, w2, w3);
            } else {
                // OF: the operands' signs agree and the result's doesn't.
                dynasm!(self.ops ; .arch aarch64 ; eor w2, w10, w0 ; eor w3, w11, w0 ; and w2, w2, w3);
            }
            dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w2, sign, 1);
        }
        if need & AF != 0 {
            dynasm!(self.ops
                ; .arch aarch64
                ; eor w3, w10, w11
                ; eor w3, w3, w0
                ; ubfx w3, w3, 4, 1
            );
        }
        if need != 0 {
            self.flags_w5(bits, need, CF | OF | AF, 0);
            self.merge(need);
        }
    }

    /// W0 = W10 + W11, or W10 - W11 (`sub`), cut to the size, and its flags
    /// `need` merged into W28. SF, ZF, CF and OF come from the NZCV flags of
    /// ADDS or SUBS of the operands shifted to the top of the register
    /// (where the size's carry and overflow are the register's), through
    /// `JitCtx::szco`; PF from the parity table and AF from the operands'
    /// bit 4, where they are live.
    fn add_sub_flags(&mut self, size: u8, sub: bool, need: u32) {
        let shift = 32 - size as u32 * 8;
        if need == 0 {
            if sub {
                dynasm!(self.ops ; .arch aarch64 ; sub w0, w10, w11);
            } else {
                dynasm!(self.ops ; .arch aarch64 ; add w0, w10, w11);
            }
            self.cut(size);
            return;
        }
        match (shift, sub) {
            (0, false) => dynasm!(self.ops ; .arch aarch64 ; adds w0, w10, w11),
            (0, true) => dynasm!(self.ops ; .arch aarch64 ; subs w0, w10, w11),
            (_, false) => dynasm!(self.ops
                ; .arch aarch64
                ; lsl w12, w10, shift
                ; lsl w13, w11, shift
                ; adds w0, w12, w13
            ),
            (_, true) => dynasm!(self.ops
                ; .arch aarch64
                ; lsl w12, w10, shift
                ; lsl w13, w11, shift
                ; subs w0, w12, w13
            ),
        }
        let table = CTX_SZCO as u32 + if sub { 32 } else { 0 };
        if need & (SF | ZF | CF | OF) != 0 {
            dynasm!(self.ops
                ; .arch aarch64
                ; mrs x5, NZCV
                ; lsr w5, w5, 28
                ; add x6, x20, table
                ; ldrh w5, [x6, x5, lsl 1]
            );
        } else {
            dynasm!(self.ops ; .arch aarch64 ; movz w5, 0);
        }
        if shift != 0 {
            dynasm!(self.ops ; .arch aarch64 ; lsr w0, w0, shift);
        }
        if need & PF != 0 {
            dynasm!(self.ops
                ; .arch aarch64
                ; and w6, w0, 0xFF
                ; add x6, x20, x6
                ; ldrb w6, [x6, CTX_PARITY as u32]
                ; orr w5, w5, w6
            );
        }
        if need & AF != 0 {
            dynasm!(self.ops
                ; .arch aarch64
                ; eor w6, w10, w11
                ; eor w6, w6, w0
                ; and w6, w6, AF
                ; orr w5, w5, w6
            );
        }
        self.merge(need);
    }

    /// Record operation `kind` (`flags::LAZY_*`) on W10 and W11 for
    /// `jit_lazy_flags`. W9 and W12 are changed.
    fn record_lazy(&mut self, kind: u32, size: u8) {
        dynasm!(self.ops ; .arch aarch64 ; add x9, x20, CTX_LAZY as u32);
        self.mov32(12, kind | (size as u32) << 8);
        dynasm!(self.ops
            ; .arch aarch64
            ; stp w12, w10, [x9]
            ; str w11, [x9, 8]
        );
    }

    /// W28 = the flags of the recorded operation, from `jit_lazy_flags`,
    /// keeping the exit code in W0, with `EXIT_FLAGS` set.
    fn lazy_flags(&mut self) {
        dynasm!(self.ops
            ; .arch aarch64
            ; str w0, [x20, CTX_LAZY_CODE as u32]
            ; mov x0, x19
            ; mov x1, x20
            ; ldr x16, [x20, CTX_LAZY_FN as u32]
            ; blr x16
        );
        self.called();
        dynasm!(self.ops
            ; .arch aarch64
            ; mov w28, w0
            ; ldr w0, [x20, CTX_LAZY_CODE as u32]
            ; orr w0, w0, EXIT_FLAGS
        );
    }

    /// W10 = a, W11 = b.
    fn operands(&mut self, a: T, b: Src) {
        dynasm!(self.ops ; .arch aarch64 ; mov w10, W(r(a)));
        match b {
            Src::T(b) => dynasm!(self.ops ; .arch aarch64 ; mov w11, W(r(b))),
            Src::Imm(v) => self.mov32(11, v),
        }
    }

    /// W12 = the guest's CF.
    fn carry_in(&mut self) {
        if self.dirty {
            dynasm!(self.ops ; .arch aarch64 ; and w12, w28, 1);
        } else {
            self.field(Access::Ldr32, 12, layout::FLAGS);
            dynasm!(self.ops ; .arch aarch64 ; and w12, w12, 1);
        }
    }

    fn alu(&mut self, op: AluOp, size: u8, a: T, b: Src) {
        let need = ARITH & self.live_after;
        if need == 0 && !self.record_now && !matches!(op, AluOp::Adc | AluOp::Sbb) {
            // No flags wanted: the operation alone, on the temporary.
            if !op.writes() {
                return;
            }
            let a_ = r(a);
            match (op, b) {
                (AluOp::Add, Src::Imm(v)) if v < 4096 => dynasm!(self.ops ; .arch aarch64 ; add WSP(a_), WSP(a_), v),
                (AluOp::Sub, Src::Imm(v)) if v < 4096 => dynasm!(self.ops ; .arch aarch64 ; sub WSP(a_), WSP(a_), v),
                _ => {
                    let b_ = match b {
                        Src::T(b) => r(b),
                        Src::Imm(v) => {
                            self.mov32(11, v);
                            11
                        }
                    };
                    match op {
                        AluOp::Add => dynasm!(self.ops ; .arch aarch64 ; add W(a_), W(a_), W(b_)),
                        AluOp::Sub => dynasm!(self.ops ; .arch aarch64 ; sub W(a_), W(a_), W(b_)),
                        AluOp::And => dynasm!(self.ops ; .arch aarch64 ; and W(a_), W(a_), W(b_)),
                        AluOp::Or => dynasm!(self.ops ; .arch aarch64 ; orr W(a_), W(a_), W(b_)),
                        _ => dynasm!(self.ops ; .arch aarch64 ; eor W(a_), W(a_), W(b_)),
                    }
                }
            }
            // (Zero-extended, as `cut` leaves results.)
            match size {
                1 => dynasm!(self.ops ; .arch aarch64 ; and WSP(a_), W(a_), 0xFF),
                2 => dynasm!(self.ops ; .arch aarch64 ; and WSP(a_), W(a_), 0xFFFF),
                _ => {}
            }
            return;
        }
        self.operands(a, b);
        if self.record_now {
            let kind = Uop::Alu { op, size, a, b }.lazy_kind().expect("a recorded operation");
            self.record_lazy(kind, size);
        }
        match op {
            AluOp::Add => self.add_sub_flags(size, false, need),
            AluOp::Sub | AluOp::Cmp => self.add_sub_flags(size, true, need),
            AluOp::Adc => {
                if op == AluOp::Adc {
                    self.carry_in();
                }
                dynasm!(self.ops ; .arch aarch64 ; add x0, x10, x11);
                if op == AluOp::Adc {
                    dynasm!(self.ops ; .arch aarch64 ; add x0, x0, x12);
                }
                self.arith_flags(size, false, need);
            }
            AluOp::Sbb => {
                if op == AluOp::Sbb {
                    self.carry_in();
                }
                dynasm!(self.ops ; .arch aarch64 ; sub x0, x10, x11);
                if op == AluOp::Sbb {
                    dynasm!(self.ops ; .arch aarch64 ; sub x0, x0, x12);
                }
                self.arith_flags(size, true, need);
            }
            AluOp::And | AluOp::Or | AluOp::Xor | AluOp::Test => {
                match op {
                    AluOp::Or => dynasm!(self.ops ; .arch aarch64 ; orr w0, w10, w11),
                    AluOp::Xor => dynasm!(self.ops ; .arch aarch64 ; eor w0, w10, w11),
                    _ => dynasm!(self.ops ; .arch aarch64 ; and w0, w10, w11),
                }
                // SZP; CF, OF and AF clear.
                if need != 0 {
                    self.flags_w5(size as u32 * 8, need, 0, 0);
                    self.merge(need);
                }
            }
        }
        if op.writes() {
            dynasm!(self.ops ; .arch aarch64 ; mov W(r(a)), w0);
        }
    }

    fn unary(&mut self, op: UnOp, size: u8, t: T) {
        match op {
            UnOp::Not => {
                dynasm!(self.ops ; .arch aarch64 ; mvn w0, W(r(t)));
                self.cut(size);
            }
            UnOp::Inc | UnOp::Dec if ARITH & !CF & self.live_after == 0 => {
                // No flags wanted: the operation alone, zero-extended.
                let t_ = r(t);
                if op == UnOp::Inc {
                    dynasm!(self.ops ; .arch aarch64 ; add WSP(t_), WSP(t_), 1);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; sub WSP(t_), WSP(t_), 1);
                }
                match size {
                    1 => dynasm!(self.ops ; .arch aarch64 ; and WSP(t_), W(t_), 0xFF),
                    2 => dynasm!(self.ops ; .arch aarch64 ; and WSP(t_), W(t_), 0xFFFF),
                    _ => {}
                }
                return;
            }
            UnOp::Inc | UnOp::Dec => {
                // As ADD or SUB 1, leaving CF.
                self.operands(t, Src::Imm(1));
                self.add_sub_flags(size, op == UnOp::Dec, ARITH & !CF & self.live_after);
            }
            UnOp::Neg => {
                // 0 - t.
                dynasm!(self.ops ; .arch aarch64 ; mov w11, W(r(t)) ; movz w10, 0);
                if self.record_now {
                    // NEG's operand is the first.
                    dynasm!(self.ops ; .arch aarch64 ; mov w10, w11);
                    self.record_lazy(super::flags::LAZY_NEG, size);
                    dynasm!(self.ops ; .arch aarch64 ; movz w10, 0);
                }
                self.add_sub_flags(size, true, ARITH & self.live_after);
            }
        }
        dynasm!(self.ops ; .arch aarch64 ; mov W(r(t)), w0);
    }

    /// The count of a shift by `count` (CL, or a byte of RAM) & 31 into
    /// W12, and on to the instruction's end if it is 0: nothing changes
    /// then. The guest's flags are in W28 both ways if the shift's are
    /// live.
    fn var_count(&mut self, count: Count, set: u32) {
        let end = self.end();
        match count {
            Count::Reg(g) => self.field(Access::Ldr8, 12, gpr_offset(g)),
            Count::Code(phys) => {
                self.mov32(12, phys);
                dynasm!(self.ops ; .arch aarch64 ; ldrb w12, [x21, x12]);
            }
            Count::Const(c) => self.mov32(12, c as u32),
        }
        if set & self.live_after != 0 && !self.dirty {
            self.field(Access::Ldr32, 28, layout::FLAGS);
            self.dirty = true;
        }
        dynasm!(self.ops ; .arch aarch64 ; ands w12, w12, 31 ; b.eq =>end);
    }

    /// W`dst` = W`src` shifted left (`left`) or right by `count`, or by W12
    /// (None), logically.
    fn shift_by(&mut self, left: bool, dst: u8, src: u8, count: Option<u8>) {
        match (left, count) {
            (true, Some(c)) => {
                let c = c as u32;
                dynasm!(self.ops ; .arch aarch64 ; lsl W(dst), W(src), c);
            }
            (false, Some(c)) => {
                let c = c as u32;
                dynasm!(self.ops ; .arch aarch64 ; lsr W(dst), W(src), c);
            }
            (true, None) => dynasm!(self.ops ; .arch aarch64 ; lsl W(dst), W(src), w12),
            (false, None) => dynasm!(self.ops ; .arch aarch64 ; lsr W(dst), W(src), w12),
        }
    }

    /// W1 = bit `bits` - the count of W10 (CF of a shift left), or bit
    /// the count - 1 (of a shift right), for a count below `bits`.
    fn out_bit(&mut self, left: bool, bits: u32, count: Option<u8>) {
        match count {
            Some(c) => {
                let at = if left { bits - c as u32 } else { c as u32 - 1 };
                dynasm!(self.ops ; .arch aarch64 ; ubfx w1, w10, at, 1);
            }
            None => {
                if left {
                    self.mov32(2, bits);
                    dynasm!(self.ops ; .arch aarch64 ; sub w2, w2, w12);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; sub w2, w12, 1);
                }
                dynasm!(self.ops ; .arch aarch64 ; lsr w1, w10, w2 ; and w1, w1, 1);
            }
        }
    }

    /// W`dst` = W`src` shifted left (`left`) or right by `bits` - the count
    /// (`count`, or W12 for None; W3 is changed).
    fn shift_back(&mut self, left: bool, dst: u8, src: u8, bits: u32, count: Option<u8>) {
        match count {
            Some(c) => self.shift_by(left, dst, src, Some((bits - c as u32) as u8)),
            None => {
                self.mov32(3, bits);
                dynasm!(self.ops ; .arch aarch64 ; sub w3, w3, w12);
                if left {
                    dynasm!(self.ops ; .arch aarch64 ; lsl W(dst), W(src), w3);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; lsr W(dst), W(src), w3);
                }
            }
        }
    }

    /// Shifts and rotates by 1 to width - 1, `count` or W12 (None), with
    /// the flags `alu_shift` gives them.
    fn shift(&mut self, op: ShiftOp, size: u8, t: T, count: Option<u8>) {
        let bits = size as u32 * 8;
        let need = super::flags::shift_flags(op) & self.live_after;
        // The sign bit and the one below it.
        let (sign, below) = (bits - 1, bits - 2);
        dynasm!(self.ops ; .arch aarch64 ; mov w10, W(r(t)));
        match op {
            ShiftOp::Shl => {
                // CF: the last bit out; OF: the result's sign ^ CF; AF set.
                self.shift_by(true, 0, 10, count);
                if need & (CF | OF) != 0 {
                    self.out_bit(true, bits, count);
                }
                self.cut(size);
                if need & OF != 0 {
                    dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w0, sign, 1 ; eor w2, w2, w1);
                }
                self.flags_w5(bits, need, CF | OF, AF);
            }
            ShiftOp::Shr => {
                // CF: the last bit out; OF: the result's top two bits
                // differ (its top bit is 0); AF set.
                self.shift_by(false, 0, 10, count);
                if need & CF != 0 {
                    self.out_bit(false, bits, count);
                }
                if need & OF != 0 {
                    dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w0, below, 1);
                }
                self.flags_w5(bits, need, CF | OF, AF);
            }
            ShiftOp::Sar => {
                // OF clear, AF kept.
                match size {
                    1 => dynasm!(self.ops ; .arch aarch64 ; sxtb w10, w10),
                    2 => dynasm!(self.ops ; .arch aarch64 ; sxth w10, w10),
                    _ => {}
                }
                match count {
                    Some(c) => {
                        let c = c as u32;
                        dynasm!(self.ops ; .arch aarch64 ; asr w0, w10, c);
                    }
                    None => dynasm!(self.ops ; .arch aarch64 ; asr w0, w10, w12),
                }
                if need & CF != 0 {
                    self.out_bit(false, bits, count);
                }
                self.cut(size);
                self.flags_w5(bits, need, CF, 0);
            }
            ShiftOp::Rol | ShiftOp::Ror => {
                let left = op == ShiftOp::Rol;
                if size == 4 {
                    match (left, count) {
                        (_, Some(c)) => {
                            let right = if left { 32 - c as u32 } else { c as u32 };
                            dynasm!(self.ops ; .arch aarch64 ; ror w0, w10, right);
                        }
                        (true, None) => dynasm!(self.ops ; .arch aarch64 ; neg w2, w12 ; ror w0, w10, w2),
                        (false, None) => dynasm!(self.ops ; .arch aarch64 ; ror w0, w10, w12),
                    }
                } else {
                    self.shift_by(left, 2, 10, count);
                    self.shift_back(!left, 3, 10, bits, count);
                    dynasm!(self.ops ; .arch aarch64 ; orr w0, w2, w3);
                }
                self.cut(size);
                if left {
                    // CF: the result's bottom bit; OF: its top bit ^ CF.
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; and w1, w0, 1
                        ; ubfx w2, w0, sign, 1
                        ; eor w2, w2, w1
                    );
                } else {
                    // CF: the result's top bit; OF: its top two bits differ.
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ubfx w1, w0, sign, 1
                        ; ubfx w2, w0, below, 1
                        ; eor w2, w2, w1
                    );
                }
                self.flags_w5(bits, need, CF | OF, 0);
            }
            ShiftOp::Rcl | ShiftOp::Rcr => {
                // By 1 (`translate::rotate_carry`): CF in at the far end,
                // the bit out in CF.
                debug_assert!(count == Some(1));
                self.carry_in();
                if op == ShiftOp::Rcl {
                    // OF = the result's top bit ^ CF.
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; ubfx w1, w10, sign, 1
                        ; lsl w0, w10, 1
                        ; orr w0, w0, w12
                    );
                    self.cut(size);
                    dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w0, sign, 1 ; eor w2, w2, w1);
                } else {
                    // OF = the result's top two bits differ.
                    dynasm!(self.ops
                        ; .arch aarch64
                        ; and w1, w10, 1
                        ; lsr w0, w10, 1
                        ; orr w0, w0, w12, lsl sign
                        ; ubfx w2, w0, sign, 1
                        ; ubfx w3, w0, below, 1
                        ; eor w2, w2, w3
                    );
                }
                self.flags_w5(bits, need, CF | OF, 0);
            }
        }
        if need != 0 {
            self.merge(need);
        }
        dynasm!(self.ops ; .arch aarch64 ; mov W(r(t)), w0);
    }

    /// SHLD and SHRD by 1 to width - 1, `count` or W12 (None), with the
    /// flags `alu_double_shift` gives them (AF kept).
    fn double_shift(&mut self, left: bool, size: u8, dst: T, src: T, count: Option<u8>) {
        let bits = size as u32 * 8;
        let (sign, below) = (bits - 1, bits - 2);
        let need = (CF | OF | SZP) & self.live_after;
        dynasm!(self.ops ; .arch aarch64 ; mov w10, W(r(dst)) ; mov w11, W(r(src)));
        // dest:src shifted left, or src:dest right; CF is the last bit out
        // of dest.
        self.shift_by(left, 2, 10, count);
        self.shift_back(!left, 4, 11, bits, count);
        dynasm!(self.ops ; .arch aarch64 ; orr w0, w2, w4);
        if need & (CF | OF) != 0 {
            self.out_bit(left, bits, count);
        }
        self.cut(size);
        if need != 0 {
            if left {
                // OF = the result's sign ^ CF.
                dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w0, sign, 1 ; eor w2, w2, w1);
            } else {
                // OF = the result's top two bits differ.
                dynasm!(self.ops ; .arch aarch64 ; ubfx w2, w0, sign, 1 ; ubfx w3, w0, below, 1 ; eor w2, w2, w3);
            }
            self.flags_w5(bits, need, CF | OF, 0);
            self.merge(need);
        }
        dynasm!(self.ops ; .arch aarch64 ; mov W(r(dst)), w0);
    }

    /// The two- and three-operand IMUL: a = a * b cut to `size`, CF and OF
    /// when the product doesn't fit.
    fn imul(&mut self, size: u8, a: T, b: Src) {
        let need = (CF | OF) & self.live_after;
        self.operands(a, b);
        if size == 2 {
            // Both 16-bit products fit in 32 bits.
            dynasm!(self.ops ; .arch aarch64 ; sxth w10, w10 ; sxth w11, w11 ; mul w0, w10, w11);
            if need != 0 {
                dynasm!(self.ops ; .arch aarch64 ; sxth w1, w0 ; cmp w1, w0 ; cset w2, ne);
            }
            dynasm!(self.ops ; .arch aarch64 ; and w0, w0, 0xFFFF);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; smull x0, w10, w11);
            if need != 0 {
                dynasm!(self.ops ; .arch aarch64 ; sxtw x1, w0 ; cmp x1, x0 ; cset w2, ne);
            }
        }
        dynasm!(self.ops ; .arch aarch64 ; mov W(r(a)), w0);
        if need != 0 {
            dynasm!(self.ops ; .arch aarch64 ; orr w5, w2, w2, lsl 11);
            self.merge(need);
        }
    }

    /// MUL or IMUL of AL, AX or EAX by t into AX, DX:AX or EDX:EAX: CF and
    /// OF when the upper half is in use (for IMUL, isn't the lower's sign).
    fn mul_wide(&mut self, signed: bool, size: u8, t: T) {
        let need = (CF | OF) & self.live_after;
        let (acc, high) = (gpr_offset(Gpr::dword(0)), gpr_offset(Gpr::dword(2)));
        let access = match size {
            1 => Access::Ldr8,
            2 => Access::Ldr16,
            _ => Access::Ldr32,
        };
        self.field(access, 10, acc);
        dynasm!(self.ops ; .arch aarch64 ; mov w11, W(r(t)));
        match (signed, size) {
            (false, 4) => dynasm!(self.ops ; .arch aarch64 ; umull x0, w10, w11 ; lsr x1, x0, 32 ; cmp x1, 0),
            (true, 4) => dynasm!(self.ops ; .arch aarch64 ; smull x0, w10, w11 ; sxtw x1, w0 ; cmp x1, x0),
            (false, _) => {
                let bits = size as u32 * 8;
                dynasm!(self.ops ; .arch aarch64 ; mul w0, w10, w11 ; lsr w1, w0, bits ; cmp w1, 0);
            }
            (true, 1) => dynasm!(self.ops
                ; .arch aarch64
                ; sxtb w10, w10
                ; sxtb w11, w11
                ; mul w0, w10, w11
                ; sxtb w1, w0
                ; cmp w1, w0
            ),
            (true, _) => dynasm!(self.ops
                ; .arch aarch64
                ; sxth w10, w10
                ; sxth w11, w11
                ; mul w0, w10, w11
                ; sxth w1, w0
                ; cmp w1, w0
            ),
        }
        if need != 0 {
            dynasm!(self.ops ; .arch aarch64 ; cset w2, ne ; orr w5, w2, w2, lsl 11);
        }
        match size {
            1 => self.set_gpr(Gpr::word(0), 0),
            2 => {
                self.set_gpr(Gpr::word(0), 0);
                dynasm!(self.ops ; .arch aarch64 ; lsr w0, w0, 16);
                self.set_gpr(Gpr::word(2), 0);
            }
            _ => {
                self.field(Access::Str32, 0, acc);
                dynasm!(self.ops ; .arch aarch64 ; lsr x0, x0, 32);
                self.field(Access::Str32, 0, high);
            }
        }
        if need != 0 {
            self.merge(need);
        }
    }

    /// DIV or IDIV of AX, DX:AX or EDX:EAX by t, or #DE first where the
    /// quotient doesn't fit. The flags are a 486's (`division_flags`).
    fn div_wide(&mut self, signed: bool, size: u8, t: T) {
        let need = ARITH & self.live_after;
        self.divide(signed, size, t);
        if need != 0 {
            self.division_flags(size, need);
        }
    }

    /// The flags `need` of those DIV and IDIV leave (instructions/arith.rs
    /// `division_flags`), from the quotient and remainder they left: ZF
    /// where the remainder is 0 and the quotient odd, CF where the
    /// remainder's low two bits are 1 or 2, PF where the two have the same
    /// parity, and AF, SF and OF clear.
    fn division_flags(&mut self, size: u8, need: u32) {
        let (acc, high) = (gpr_offset(Gpr::dword(0)), gpr_offset(Gpr::dword(2)));
        match size {
            1 => {
                self.field(Access::Ldr16, 0, acc);
                dynasm!(self.ops ; .arch aarch64 ; lsr w1, w0, 8 ; and w0, w0, 0xFF);
            }
            2 => {
                self.field(Access::Ldr16, 0, acc);
                self.field(Access::Ldr16, 1, high);
            }
            _ => {
                self.field(Access::Ldr32, 0, acc);
                self.field(Access::Ldr32, 1, high);
            }
        }
        dynasm!(self.ops
            ; .arch aarch64
            // ZF: remainder 0 and quotient odd.
            ; cmp w1, 0
            ; cset w5, eq
            ; and w5, w5, w0
            ; and w5, w5, 1
            ; lsl w5, w5, 6
            // CF: (remainder & 3) - 1 below 2.
            ; and w6, w1, 3
            ; sub w6, w6, 1
            ; cmp w6, 2
            ; cset w6, lo
            ; orr w5, w5, w6
            // PF: the parity of remainder ^ quotient, folded to a byte.
            ; eor w6, w0, w1
        );
        if size == 4 {
            dynasm!(self.ops ; .arch aarch64 ; eor w6, w6, w6, lsr 16);
        }
        if size >= 2 {
            dynasm!(self.ops ; .arch aarch64 ; eor w6, w6, w6, lsr 8);
        }
        dynasm!(self.ops
            ; .arch aarch64
            ; and w6, w6, 0xFF
            ; add x6, x20, x6
            ; ldrb w6, [x6, CTX_PARITY as u32]
            ; orr w5, w5, w6
        );
        self.merge(need);
    }

    fn divide(&mut self, signed: bool, size: u8, t: T) {
        let t = r(t);
        let de = self.fault_exit(EXIT_DE);
        let (acc, high) = (gpr_offset(Gpr::dword(0)), gpr_offset(Gpr::dword(2)));
        match (signed, size) {
            // Unsigned, the quotient fits if the dividend's upper half is
            // below the divisor, which a divisor of 0 never is.
            (false, 1) => {
                self.field(Access::Ldr16, 0, acc);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; lsr w1, w0, 8
                    ; cmp w1, W(t)
                    ; b.hs =>de
                    ; udiv w3, w0, W(t)
                    ; msub w4, w3, W(t), w0
                    ; orr w3, w3, w4, lsl 8
                );
                self.set_gpr(Gpr::word(0), 3);
            }
            (false, 2) => {
                self.field(Access::Ldr16, 0, acc);
                self.field(Access::Ldr16, 1, high);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cmp w1, W(t)
                    ; b.hs =>de
                    ; orr w0, w0, w1, lsl 16
                    ; udiv w3, w0, W(t)
                    ; msub w4, w3, W(t), w0
                );
                self.set_gpr(Gpr::word(0), 3);
                self.set_gpr(Gpr::word(2), 4);
            }
            (false, _) => {
                self.field(Access::Ldr32, 0, acc);
                self.field(Access::Ldr32, 1, high);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; cmp w1, W(t)
                    ; b.hs =>de
                    ; orr x0, x0, x1, lsl 32
                    ; mov w2, W(t)
                    ; udiv x3, x0, x2
                    ; msub x4, x3, x2, x0
                );
                self.field(Access::Str32, 3, acc);
                self.field(Access::Str32, 4, high);
            }
            // Signed, the division is at least twice as wide as the
            // guest's (and never traps), and then the quotient must fit.
            (true, 1) => {
                self.field(Access::Ldr16, 0, acc);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; sxtb w2, W(t)
                    ; cbz w2, =>de
                    ; sxth w0, w0
                    ; sdiv w3, w0, w2
                    ; sxtb w5, w3
                    ; cmp w5, w3
                    ; b.ne =>de
                    ; msub w4, w3, w2, w0
                    ; and w3, w3, 0xFF
                    ; orr w3, w3, w4, lsl 8
                );
                self.set_gpr(Gpr::word(0), 3);
            }
            (true, 2) => {
                self.field(Access::Ldr16, 0, acc);
                self.field(Access::Ldr16, 1, high);
                dynasm!(self.ops
                    ; .arch aarch64
                    ; sxth x2, W(t)
                    ; cbz x2, =>de
                    ; orr w0, w0, w1, lsl 16
                    ; sxtw x0, w0
                    ; sdiv x3, x0, x2
                    ; sxth x5, w3
                    ; cmp x5, x3
                    ; b.ne =>de
                    ; msub x4, x3, x2, x0
                );
                self.set_gpr(Gpr::word(0), 3);
                self.set_gpr(Gpr::word(2), 4);
            }
            (true, _) => {
                self.field(Access::Ldr32, 0, acc);
                self.field(Access::Ldr32, 1, high);
                // -2^63 / -1 gives -2^63, which doesn't fit either.
                dynasm!(self.ops
                    ; .arch aarch64
                    ; sxtw x2, W(t)
                    ; cbz x2, =>de
                    ; orr x0, x0, x1, lsl 32
                    ; sdiv x3, x0, x2
                    ; sxtw x5, w3
                    ; cmp x5, x3
                    ; b.ne =>de
                    ; msub x4, x3, x2, x0
                );
                self.field(Access::Str32, 3, acc);
                self.field(Access::Str32, 4, high);
            }
        }
    }

    fn exit_if(&mut self, cond: Cond, taken: u32, next: u32, commit: Option<(Gpr, T)>) {
        let yes = self.ops.new_dynamic_label();
        // The condition reads the flags where they are. A jump the block
        // goes on after leaves where taken, after the block's code.
        let in_w28 = self.dirty;
        let side = self.ix + 1 < self.data.count();
        if let Some(to) = self.data.target(self.ix) {
            self.merges.push(Merge {
                at: yes,
                ix: self.ix,
                to,
                commit,
                dirty: self.dirty,
                synced: self.synced[self.ix],
                fpu_cr0_checked: self.fpu_cr0_checked,
                fpu_known: self.fpu_known,
                fpu_doubles: self.fpu_doubles,
                fpu_top: self.fpu_top,
                fpu_rounding: self.fpu_rounding,
                entry: None,
            });
        } else if side {
            self.sides.push(Side { at: yes, ix: self.ix, taken, commit, dirty: self.dirty, loaded_segs: self.loaded_segs });
        }
        match cond {
            Cond::Flags(cc) => self.condition(cc, yes, in_w28),
            Cond::Zero(t) => dynasm!(self.ops ; .arch aarch64 ; cbz W(r(t)), =>yes),
            Cond::NonZero(t) => dynasm!(self.ops ; .arch aarch64 ; cbnz W(r(t)), =>yes),
            Cond::NonZeroZf(t, zf) => {
                let no = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch aarch64 ; cbz W(r(t)), =>no);
                self.load_flags_w0(in_w28);
                dynasm!(self.ops ; .arch aarch64 ; tst w0, ZF);
                if zf {
                    dynasm!(self.ops ; .arch aarch64 ; b.ne =>yes);
                } else {
                    dynasm!(self.ops ; .arch aarch64 ; b.eq =>yes);
                }
                dynasm!(self.ops ; .arch aarch64 ; =>no);
            }
        }
        // Not taken.
        self.commit(commit);
        if side {
            return;
        }
        let dirty = self.dirty;
        self.leave(Some(next), 1, true);
        self.dirty = dirty;
        dynasm!(self.ops ; .arch aarch64 ; =>yes);
        self.taken(taken, commit, 0);
    }

    /// Where instruction `ix` starts, which jumps in the block may go to:
    /// note how the code has the counts (`synced`) and the flags there for
    /// them, and know only what holds both ways.
    fn merge_here(&mut self, synced: i32) {
        let ix = self.ix;
        if !self.merges.iter().any(|m| m.to == ix) {
            return;
        }
        self.values.forget();
        let entry = self.ops.new_dynamic_label();
        dynasm!(self.ops ; .arch aarch64 ; =>entry);
        for m in self.merges.iter_mut().filter(|m| m.to == ix) {
            m.entry = Some((entry, synced, self.dirty));
            self.fpu_cr0_checked &= m.fpu_cr0_checked;
            self.fpu_known &= m.fpu_known;
            self.fpu_doubles &= m.fpu_doubles;
            if m.fpu_top != self.fpu_top {
                self.fpu_top = None;
            }
            if m.fpu_rounding.is_none() {
                self.fpu_rounding = None;
            }
        }
    }

    /// A taken jump to an instruction later in the block (see `Merge`).
    fn jump_in(&mut self, m: Merge) {
        let (entry, synced, fall_dirty) = m.entry.expect("jump target translated");
        dynasm!(self.ops ; .arch aarch64 ; =>m.at);
        (self.ix, self.dirty) = (m.ix, m.dirty);
        self.commit(m.commit);
        let skipped = (m.to - m.ix - 1) as i32;
        let behind = synced - m.synced - skipped;
        if behind > 0 {
            self.add_field64(layout::ICOUNT, behind as u32);
        } else if behind < 0 {
            self.sub_field64(layout::ICOUNT, -behind as u32);
        }
        match (self.dirty, fall_dirty) {
            (true, false) => self.flags_back(),
            (false, true) => self.field(Access::Ldr32, 28, layout::FLAGS),
            _ => {}
        }
        dynasm!(self.ops ; .arch aarch64 ; b =>entry);
    }

    /// Leave for the target `taken` of a conditional jump through link
    /// `slot`, after `commit`: the target must be within the CS limit.
    fn taken(&mut self, taken: u32, commit: Option<(Gpr, T)>, slot: usize) {
        if !self.cs_4g() {
            let gp = self.fault_exit(EXIT_GP0);
            self.mov32(0, taken);
            self.field(Access::Ldr32, 1, seg_field(Seg::CS, layout::SEG_LIMIT));
            dynasm!(self.ops ; .arch aarch64 ; cmp w0, w1 ; b.hi =>gp);
        }
        self.commit(commit);
        self.leave(Some(taken), slot, true);
    }

    fn commit(&mut self, commit: Option<(Gpr, T)>) {
        if let Some((g, t)) = commit {
            self.uop(&Uop::Set { r: g, t });
        }
    }

    /// Leave the block after its last instruction, at `eip` if the code
    /// sets it (`set`) or knows it: through link `slot` if that is in the
    /// page, else back to the execution loop. The counts first.
    ///
    /// Through a link the CPU's EIP stays as it is: the next block knows
    /// its own, and all that needs EIP in the CPU sets it (a handler's
    /// call, a link's stub, and the execution loop for a block that didn't
    /// start).
    fn leave(&mut self, eip: Option<u32>, slot: usize, set: bool) {
        if let (Some(eip), true, false) = (eip, set, self.link) {
            self.mov32(0, eip);
            self.field(Access::Str32, 0, layout::EIP);
        }
        // Blocks start with the flags in W28: they stay there through a link.
        if self.link && eip.is_some() {
            self.flags_w28();
        } else {
            self.flags_back();
        }
        self.counts();
        match eip {
            Some(eip) if self.link => {
                debug_assert!(self.link_eip[slot].is_none_or(|e| e == eip));
                self.link_eip[slot] = Some(eip);
                let near = self.data.in_page(eip);
                if self.loaded_segs != 0 {
                    self.mov32(r(T0), eip);
                    self.check_flat(T0);
                }
                if near {
                    self.link_jump(slot);
                } else {
                    self.data_x1();
                    self.guarded(slot);
                }
            }
            _ => {
                self.data_x1();
                dynasm!(self.ops ; .arch aarch64 ; movz w0, EXIT_NEXT);
                self.exit();
            }
        }
    }

    /// After a segment load in the block, where the segments aren't flat
    /// as the block's environment has them, the links a return takes to
    /// EIP `t` in the mode they are in now (see `x64::Gen::check_flat`).
    fn check_flat(&mut self, t: T) {
        let same = self.ops.new_dynamic_label();
        self.mov32(2, self.env.bits & super::ENV_FLAT_ALL);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr w0, [x20, CTX_FLAT as u32]
            ; cmp w0, w2
            ; b.eq =>same
        );
        self.mode_now();
        self.returned(t);
        dynasm!(self.ops ; .arch aarch64 ; =>same);
    }

    /// Give the context's mode the segments' bits as they are after a
    /// segment load in the block.
    fn mode_now(&mut self) {
        self.mov32(4, !super::ENV_FLAT_ALL);
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr w0, [x20, CTX_FLAT as u32]
            ; ldr w3, [x20, CTX_MODE as u32]
            ; and w3, w3, w4
            ; orr w3, w3, w0
            ; str w3, [x20, CTX_MODE as u32]
        );
    }

    /// Bring the counts up to date for leaving the block after the
    /// instruction being translated (the last but at a conditional jump the
    /// block goes on after).
    fn counts(&mut self) {
        let (n, synced) = (self.ix as i32 + 1, self.synced[self.ix]);
        self.add_field64(layout::ICOUNT, (n - synced) as u32);
    }

    /// After a far transfer its handler ran (`block::far_transfer`), where
    /// it went: through the links a return takes. (`jit_fallback` stopped
    /// the block where the code can't go on.)
    fn far_returned(&mut self) {
        self.field(Access::Ldr32, r(T0), layout::EIP);
        self.flags_w28();
        self.counts();
        self.returned(T0);
    }

    /// Before the block leaves with a near CALL: have the host fetch the
    /// table's entry for its return address (`Return`). The return may wait
    /// for it otherwise: a game returns to thousands of places, and the
    /// table and the rest of its data don't all fit the caches near the
    /// processor. This only asks for the entry, so it is right whatever the
    /// entry holds when the return comes, or if that goes elsewhere. X16 is
    /// changed.
    fn return_ahead(&mut self) {
        let instr = &self.data.instrs[self.ix];
        if !self.link || !(instr.is_call_near() || instr.is_call_near_indirect()) {
            return;
        }
        let at = (Return::index(instr.next_ip32()) << RETURN_SHIFT) as u32;
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr x16, [x20, CTX_RETURNS as u32]
            ; add x16, x16, at >> 12, lsl 12
            ; .u32 prfm(16, at & 0xFFF)
        );
    }

    /// Leave for EIP `t`, where a return, an indirect call or a far transfer
    /// goes: to the block the engine's table of such places has for it, else
    /// the way `jit_return` finds (`return_routine`). Its mode is the
    /// context's, which is the block's but after a far transfer or a segment
    /// load. The jump is the block's own, for the host to predict by where it
    /// is.
    fn returned(&mut self, t: T) {
        let routine = Thunk::returned(self.env.bits).slot();
        dynasm!(self.ops
            ; .arch aarch64
            ; mov w0, W(r(t))
            ; ldr x16, [x20, routine]
            ; blr x16
            ; br x16
        );
        // The routine comes back here where the table leads elsewhere.
        self.data_x1();
        dynasm!(self.ops ; .arch aarch64 ; ldr x16, [x20, Thunk::ReturnMiss.slot()] ; br x16);
    }

    /// Leave through link `slot` to another page, if fetching its target
    /// goes as when the link was made (see `x64::Gen::guarded`), else
    /// through the stub. X1 is the block.
    fn guarded(&mut self, slot: usize) {
        let stub = *self.stubs[slot].get_or_insert_with(|| self.ops.new_dynamic_label());
        let g = DATA_GUARDS as u32 + slot as u32 * GUARD_SIZE as u32;
        self.field(Access::Ldr32, 2, seg_field(Seg::CS, layout::SEG_BASE));
        dynasm!(self.ops
            ; .arch aarch64
            ; ldr w3, [x1, g + GUARD_CS_BASE as u32]
            ; cmp w2, w3
            ; b.ne =>stub
        );
        // The A20 gate and paging are as the link was made, as on x86-64.
        if self.env.bits & super::ENV_PAGING != 0 {
            let (fetch, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
            let go = self.ops.new_dynamic_label();
            self.slow.push(Slow::Fetch { at: fetch, back, go, stub, slot });
            dynasm!(self.ops ; .arch aarch64 ; =>back ; ldr w4, [x1, g + GUARD_PAGE as u32]);
            self.page_entry();
            dynasm!(self.ops
                ; .arch aarch64
                ; b.ne =>fetch
                ; ldr w3, [x1, g + GUARD_PHYS as u32]
                ; cmp w5, w3
                ; b.ne =>stub
                ; =>go
            );
        }
        self.link_jump(slot);
    }

    /// W5 = the physical address of page W4 from its TLB entry, in the set
    /// of the privilege level, and the host's Z set if the entry is that
    /// page's. W3, W4 and X6 are changed.
    fn page_entry(&mut self) {
        let (set, tag) = (self.tlb_set(), layout::TLB_READ_TAG as i32);
        dynasm!(self.ops
            ; .arch aarch64
            ; and w3, w4, (layout::TLB_SET - 1) as u32
            ; ldr x6, [x20, set]
            ; add w4, w4, 1
            ; add x6, x6, x3, lsl TLB_ENTRY_SHIFT
            ; ldp w3, w5, [x6, tag]
            ; cmp w4, w3
        );
    }

    /// The jump of link `slot`: to its stub, until the engine makes it a
    /// link (`patch_link`).
    fn link_jump(&mut self, slot: usize) {
        let stub = *self.stubs[slot].get_or_insert_with(|| self.ops.new_dynamic_label());
        dynasm!(self.ops ; .arch aarch64 ; b =>stub);
        self.sites.push((slot as u8, self.ops.offset().0 as u32 - 4));
    }

    /// W0 = the guest's flags, from W28 (`in_w28`) or the CPU.
    fn load_flags_w0(&mut self, in_w28: bool) {
        if in_w28 {
            dynasm!(self.ops ; .arch aarch64 ; mov w0, w28);
        } else {
            self.field(Access::Ldr32, 0, layout::FLAGS);
        }
    }

    /// Branch to `yes` if condition `cc` holds on the guest's flags, in W28
    /// (`in_w28`) or the CPU.
    fn condition(&mut self, cc: ConditionCode, yes: DynamicLabel, in_w28: bool) {
        if self.test_condition(cc, in_w28) {
            dynasm!(self.ops ; .arch aarch64 ; b.ne =>yes);
        } else {
            dynasm!(self.ops ; .arch aarch64 ; b.eq =>yes);
        }
    }

    /// Test condition `cc` on the guest's flags, in W28 (`in_w28`) or the
    /// CPU: it holds if the host's Z is clear (true) or set (false).
    fn test_condition(&mut self, cc: ConditionCode, in_w28: bool) -> bool {
        use ConditionCode as C;
        // One flag: tested where the flags are.
        let one = |cc| match cc {
            C::o | C::no => Some(OF),
            C::b | C::ae => Some(CF),
            C::e | C::ne => Some(ZF),
            C::s | C::ns => Some(SF),
            C::p | C::np => Some(PF),
            _ => None,
        };
        if let Some(flag) = one(cc) {
            let src = if in_w28 {
                28
            } else {
                self.load_flags_w0(false);
                0
            };
            match flag {
                OF => dynasm!(self.ops ; .arch aarch64 ; tst W(src), OF),
                CF => dynasm!(self.ops ; .arch aarch64 ; tst W(src), CF),
                ZF => dynasm!(self.ops ; .arch aarch64 ; tst W(src), ZF),
                SF => dynasm!(self.ops ; .arch aarch64 ; tst W(src), SF),
                _ => dynasm!(self.ops ; .arch aarch64 ; tst W(src), PF),
            }
            return matches!(cc, C::o | C::b | C::e | C::s | C::p);
        }
        self.load_flags_w0(in_w28);
        match cc {
            C::be | C::a => {
                self.mov32(1, super::flags::cond_flags(cc));
                dynasm!(self.ops ; .arch aarch64 ; tst w0, w1);
                cc == C::be
            }
            C::l | C::ge => {
                // SF != OF: OF moved down to SF's bit.
                dynasm!(self.ops ; .arch aarch64 ; eor w1, w0, w0, lsr 4 ; tst w1, SF);
                cc == C::l
            }
            _ => {
                // LE: ZF or SF != OF; G: neither.
                dynasm!(self.ops
                    ; .arch aarch64
                    ; eor w1, w0, w0, lsr 4
                    ; and w1, w1, SF
                    ; and w0, w0, ZF
                    ; orr w0, w0, w1
                    ; tst w0, w0
                );
                cc == C::le
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words an assembler gives.
    #[test]
    fn a_prefetch_asks_for_its_register_and_offset() {
        assert_eq!(prfm(16, 0), 0xF980_0200); // prfm pldl1keep, [x16]
        assert_eq!(prfm(16, 32), 0xF980_1200); // prfm pldl1keep, [x16, #32]
        assert_eq!(prfm(16, 4064), 0xF987_F200); // prfm pldl1keep, [x16, #4064]
    }

    #[test]
    fn placing_the_cold_code_moves_what_goes_between_the_parts_and_not_the_literal() {
        let bytes =
            |words: [u32; 12]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
        let mut stubs = [None; LINKS];
        stubs[0] = Some(40);
        let mut code = Code {
            bytes: bytes([
                0x5400_0108, // 0: b.hi 8
                0x5800_00A1, // 1: ldr x1, 6
                0x3500_00E0, // 2: cbnz w0, 9
                0x1400_0001, // 3: b 4
                0x1400_0006, // 4: b 10, a link's jump
                0xD503_201F, // 5: nop
                // The literal, whose words would be B and B.NE to 10.
                0x1400_0004,
                0x5400_0061,
                // The cold code.
                0x58FF_FFC2, // 8: ldr x2, 6
                0x34FF_FF60, // 9: cbz w0, 4
                0x3600_0020, // 10: tbz w0, 0, 11
                0x17FF_FFFD, // 11: b 8
            ]),
            fits: 4,
            cold: 32,
            stubs,
            sites: vec![(0, 16)],
            lag: Box::new([]),
            sum: None,
        };
        // 400h words on.
        code.place(0x1000);
        let placed = bytes([
            0x5400_8108,
            0x5800_00A1,
            0x3500_80E0,
            0x1400_0001,
            0x1400_0406,
            0xD503_201F,
            0x1400_0004,
            0x5400_0061,
            0x58FF_7FC2,
            0x34FF_7F60,
            0x3600_0020,
            0x17FF_FFFD,
        ]);
        assert_eq!(code.bytes, placed);
        assert_eq!((code.stubs[0], code.sites[0].1), (Some(0x1028), 16));
    }
}
