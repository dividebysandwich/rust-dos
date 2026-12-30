//! The x86-64 code generator.
//!
//! Registers while translated code runs: RBX the CPU (and in it the TLB's
//! entries), R12 the context (`JitCtx`), R13 RAM, R14 which blocks of RAM
//! hold code (`Bus::code_blocks`), EBP the guest's arithmetic flags where
//! the code has changed them (see `Gen::dirty`); R8-R10 hold the
//! operations' temporaries (`uop::T`), R11, RSI, RDI and R15 the guest
//! registers a block uses most (see `Cache`), and RAX, RCX and RDX are
//! scratch. Translated code calls Rust with the
//! System V convention, which Rust offers on every x86-64 host.

// dynasm converts the registers it is given at run time with `into`.
#![allow(clippy::useless_conversion)]

use dynasmrt::x64::X64Relocation;
use dynasmrt::{DynamicLabel, DynasmApi, DynasmLabelApi, VecAssembler, dynasm};
use iced_x86::ConditionCode;

use super::block::{BlockData, LINKS, RETURN_LINK, RETURN_MISS, SIDE_LINK};
use super::fill::Value;
use super::helpers::*;
use super::uop::*;
use super::values::Values;
use crate::bus::UPPER_RAM;
use crate::cpu::Seg;
use crate::cpu::alu::ShiftOp;
use crate::cpu::layout;
use crate::bus::video_bus;

type Asm = VecAssembler<X64Relocation>;

const ICOUNT: i32 = layout::ICOUNT as i32;
const DEADLINE: i32 = layout::DEADLINE as i32;
const EIP: i32 = layout::EIP as i32;
const FLAGS: i32 = layout::FLAGS as i32;
const CR0: i32 = layout::CR0 as i32;
const CPL: i32 = layout::CPL as i32;
const FPU_TOP: i32 = layout::fpu::TOP as i32;
const FPU_TAGS: i32 = layout::fpu::TAGS as i32;
const FPU_FLAGS: i32 = layout::fpu::FLAGS as i32;
const FPU_CONTROL: i32 = layout::fpu::CONTROL as i32;
const FPU_F64: i32 = layout::fpu::F64 as i32;
const FPU_X80: i32 = layout::fpu::X80 as i32;
const FPU_STALE: i32 = layout::fpu::STALE as i32;
const FPU_LATE: i32 = layout::fpu::LATE as i32;
/// CR0's EM and TS, with which FPU, MMX and SSE instructions fault.
const EM_TS: i8 = 0x0C;
const CR4: i32 = layout::CR4 as i32;
const XMM: i32 = layout::XMM as i32;
const MXCSR: i32 = layout::MXCSR as i32;
const FPU_EMPTY: i8 = crate::cpu::FPU_TAG_EMPTY as i8;
const FPU_VALID: i8 = crate::cpu::FPU_TAG_VALID as i8;

/// Flag bits.
const CF: u32 = 0x001;
const PF: u32 = 0x004;
const AF: u32 = 0x010;
const ZF: u32 = 0x040;
const SF: u32 = 0x080;
const OF: u32 = 0x800;
const ARITH: u32 = CF | PF | AF | ZF | SF | OF;
const SZP: u32 = SF | ZF | PF;

/// A TLB entry's size, and its log2.
const TLB_ENTRY: i32 = layout::TLB_ENTRY_SIZE as i32;
const TLB_ENTRY_SHIFT: i8 = 5;
/// Where the TLB's entries are in the CPU.
const TLB: i32 = layout::TLB as i32;
const _: () = assert!(1 << TLB_ENTRY_SHIFT == TLB_ENTRY);

/// Where the RAM below the video memory ends, and extended memory starts.
/// Handles up to this are addresses in RAM (which is far smaller): above
/// it are `SLOW`'s, and those with `DEV_BIT`.
const RAM_HANDLES: i32 = 0x7FFF_FFFF;
const _: () = assert!(crate::config::MAX_MEMSIZE << 20 <= RAM_HANDLES as usize && SLOW > RAM_HANDLES as u32);
const _: () = assert!(DEV_BIT == 32);
const VIDEO: u32 = 0xA0000;
const EXTENDED: u32 = 0x10_0000;

/// The way in from Rust: `enter(cpu, ctx, code)` saves the registers Rust
/// expects kept, sets up the fixed ones and jumps to `code`; translated
/// code leaves through `exit` with the exit code in EAX and its block in
/// RDX, which it stores in the context with EBP (the flags, for
/// `EXIT_FLAGS`) before returning the code.
pub struct Trampoline {
    pub bytes: Vec<u8>,
    pub enter: usize,
    pub exit: usize,
    /// `fpu_addsub`.
    pub addsub: usize,
    /// The routines of `Thunk`, in its order.
    pub thunks: [usize; THUNKS],
}

pub type Enter = unsafe extern "sysv64" fn(*mut crate::cpu::Cpu, *mut JitCtx, *const u8) -> u64;

pub fn trampoline() -> Trampoline {
    let mut ops = Asm::new(0);
    let enter = ops.offset().0;
    dynasm!(ops
        ; .arch x64
        ; push rbx
        ; push rbp
        ; push r12
        ; push r13
        ; push r14
        ; push r15
        // Calls from translated code need RSP 16-byte aligned.
        ; sub rsp, 8
        ; mov rbx, rdi
        ; mov r12, rsi
        // The host's MXCSR, which `Uop::VFloat` puts back, without the
        // exception flags, which nothing on the host reads: with them
        // clear, VFloat finds them set only by the guest's operations.
        ; stmxcsr [r12 + CTX_MXCSR + 4]
        ; and DWORD [r12 + CTX_MXCSR + 4], !0x3F
        ; mov r13, QWORD [r12 + CTX_RAM]
        ; mov r14, QWORD [r12 + CTX_CODE_BLOCKS]
        ; mov ebp, DWORD [rbx + FLAGS]
        ; mov BYTE [r12 + CTX_SMC], 0
        ; jmp rdx
    );
    let exit = ops.offset().0;
    dynasm!(ops
        ; .arch x64
        ; mov QWORD [r12 + CTX_EXIT_DATA], rdx
        ; mov DWORD [r12 + CTX_FLAGS], ebp
        ; add rsp, 8
        ; pop r15
        ; pop r14
        ; pop r13
        ; pop r12
        ; pop rbp
        ; pop rbx
        ; ret
    );
    let addsub = ops.offset().0;
    fpu_addsub(&mut ops);
    let mut thunks = [0; THUNKS];
    let memref = ops.new_dynamic_label();
    thunks[Thunk::MemRef as usize] = ops.offset().0;
    dynasm!(ops ; .arch x64 ; =>memref);
    memref_thunk(&mut ops);
    thunks[Thunk::Load as usize] = ops.offset().0;
    load_thunk(&mut ops);
    for size in [1, 2, 4] {
        let code = ops.new_dynamic_label();
        thunks[Thunk::store(size) as usize] = ops.offset().0;
        store_thunk(&mut ops, size, code);
        dynasm!(ops ; .arch x64 ; =>code);
        code_store_thunk(&mut ops, size);
    }
    for thunk in [Thunk::Dev, Thunk::DevTlbRead, Thunk::DevTlbWrite, Thunk::DevTlbUserRead, Thunk::DevTlbUserWrite] {
        thunks[thunk as usize] = ops.offset().0;
        dev_thunk(&mut ops, thunk.tlb(), memref);
    }
    for (thunk, size) in [(Thunk::StoreRun8, 8), (Thunk::StoreRun16, 16)] {
        thunks[thunk as usize] = ops.offset().0;
        store_run_thunk(&mut ops, size);
    }
    thunks[Thunk::SmcCheck as usize] = ops.offset().0;
    smc_check_thunk(&mut ops);
    Trampoline { bytes: ops.finalize().expect("trampoline"), enter, exit, addsub, thunks }
}

/// The trampoline's routines for the slow paths of memory operands and of
/// stores into the block's later bytes, which each would otherwise carry a
/// copy of: translated code calls them through `JitCtx::thunks` with its
/// arguments in RAX, RCX and RDX, and they keep every other register but
/// those three.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Thunk {
    /// `jit_memref` of the offset in EDX, ECX its `memref_desc`: RAX the
    /// handle, or negative for a fault.
    MemRef,
    /// EAX = the bytes (ECX of them) at handle RDX, which isn't RAM's,
    /// through `jit_dev_read` or `jit_read`, or from a Banshee's or
    /// Voodoo3's memory itself where `card_state` found it may.
    Load,
    /// Store the byte, word or dword in ECX at handle RDX. RAX holds the
    /// block's bytes after the instruction, `smc_lo | smc_hi << 32`. A
    /// handle that isn't RAM's goes into a Banshee's or Voodoo3's memory
    /// inline on a page `card_state` marked, into the VGA's planes inline
    /// where `vga_ok` says so, else through `jit_dev_write` or `jit_write`.
    /// A RAM handle is one in a block with code (the inline path writes
    /// the rest): the store, the code generations of the first and last
    /// byte's blocks bumped, as the bus's writes bump them, and a store
    /// into the block's later bytes noted.
    Store1,
    Store2,
    Store4,
    /// The handle of an operand at physical address EAX that the inline
    /// checks didn't take as plain RAM, as `MemRef` gives it for offset EDX
    /// and `memref_desc` ECX: where the operand is within one page, the
    /// address, with `DEV_BIT` unless it is in the upper memory between
    /// the ROMs; else `jit_memref`'s.
    Dev,
    /// The same for linear address EAX, through the TLB's set for
    /// supervisor or user code, for a read or a write.
    DevTlbRead,
    DevTlbWrite,
    DevTlbUserRead,
    DevTlbUserWrite,
    /// EAX = `jit_dev_write_run` of the 8 or 16 bytes at RCX at handle RDX,
    /// which has `DEV_BIT`: 1 where they went into the VESA linear frame
    /// buffer or the 3dfx card's memory in one call.
    StoreRun8,
    StoreRun16,
    /// A store hit the block's later bytes, or took bus time near the
    /// timer deadline (`JitCtx::smc`): clear that note, and EAX =
    /// `jit_smc_check` of block RDX and its instruction ECX, 0 for the
    /// block to go on.
    SmcCheck,
}

const _: () = assert!(Thunk::SmcCheck as usize + 1 == THUNKS);

impl Thunk {
    fn store(size: u8) -> Thunk {
        match size {
            1 => Thunk::Store1,
            2 => Thunk::Store2,
            _ => Thunk::Store4,
        }
    }

    /// The `Dev` thunk through the TLB's set for user or supervisor code,
    /// for a write or a read.
    fn dev_tlb(user: bool, write: bool) -> Thunk {
        match (user, write) {
            (false, false) => Thunk::DevTlbRead,
            (false, true) => Thunk::DevTlbWrite,
            (true, false) => Thunk::DevTlbUserRead,
            (true, true) => Thunk::DevTlbUserWrite,
        }
    }

    /// The TLB's set and the tag's offset in an entry a `Dev` thunk uses.
    fn tlb(self) -> Option<(i32, i32)> {
        let (user, write) = match self {
            Thunk::DevTlbRead => (0, false),
            Thunk::DevTlbWrite => (0, true),
            Thunk::DevTlbUserRead => (1, false),
            Thunk::DevTlbUserWrite => (1, true),
            _ => return None,
        };
        let tag = if write { layout::TLB_WRITE_TAG } else { layout::TLB_READ_TAG } as i32;
        Some((user * layout::TLB_SET as i32 * TLB_ENTRY, tag))
    }

    /// Where its address is in the context: within a byte's displacement
    /// (`helpers::CTX_THUNKS`).
    fn slot(self) -> i8 {
        (CTX_THUNKS + self as i32 * 8) as i8
    }
}

/// Keep the temporaries and the cached guest registers around a thunk's
/// call into Rust (the thunk's own call left RSP 8 off 16 bytes), with
/// the CPU and the context as the first two arguments.
fn thunk_save(ops: &mut Asm) {
    push_live(ops);
    dynasm!(ops
        ; .arch x64
        ; sub rsp, 8
        ; mov rdi, rbx
        ; mov rsi, r12
    );
}

fn thunk_restore(ops: &mut Asm) {
    dynasm!(ops ; .arch x64 ; add rsp, 8);
    pop_live(ops);
}

/// Push the temporaries and the cached guest registers that Rust doesn't
/// keep (48 bytes), and pop them back.
fn push_live(ops: &mut Asm) {
    dynasm!(ops
        ; .arch x64
        ; push r8
        ; push r9
        ; push r10
        ; push r11
        ; push rsi
        ; push rdi
    );
}

fn pop_live(ops: &mut Asm) {
    dynasm!(ops
        ; .arch x64
        ; pop rdi
        ; pop rsi
        ; pop r11
        ; pop r10
        ; pop r9
        ; pop r8
    );
}

fn memref_thunk(ops: &mut Asm) {
    thunk_save(ops);
    dynasm!(ops ; .arch x64 ; call QWORD [r12 + CTX_MEMREF]);
    thunk_restore(ops);
    dynasm!(ops ; .arch x64 ; ret);
}

fn load_thunk(ops: &mut Asm) {
    // A display card's memory where the code reads it by itself
    // (`helpers::card_state`): on a page that allows it, the bytes at the
    // handle's address less the memory's, from the memory on the host.
    dynasm!(ops
        ; .arch x64
        ; bt rdx, DEV_BIT as i8
        ; jnc >helper
        ; mov eax, edx
        ; sub eax, DWORD [r12 + CTX_CARD_LO]
        ; cmp eax, DWORD [r12 + CTX_CARD_LEN]
        ; jae >helper
        ; push rdx
        ; push rax
        ; mov rdx, QWORD [r12 + CTX_CARD_PAGES]
        ; shr eax, 12
        ; test BYTE [rdx + rax], PAGE_READ as i8
        ; pop rax
        ; pop rdx
        ; jz >helper
        ; add rax, QWORD [r12 + CTX_CARD_BASE]
        ; inc QWORD [r12 + CTX_CARD_READS]
        ; cmp ecx, 2
        ; je >two
        ; ja >four
        ; movzx eax, BYTE [rax]
    );
    bus_read_time(ops, 1, RCX);
    dynasm!(ops
        ; .arch x64
        ; ret
        ; two:
        ; movzx eax, WORD [rax]
    );
    bus_read_time(ops, 2, RCX);
    dynasm!(ops
        ; .arch x64
        ; ret
        ; four:
        ; mov eax, DWORD [rax]
    );
    bus_read_time(ops, 4, RCX);
    dynasm!(ops
        ; .arch x64
        ; ret
        ; helper:
    );
    thunk_save(ops);
    dynasm!(ops
        ; .arch x64
        ; bt rdx, 32
        ; jnc >generic
        ; call QWORD [r12 + CTX_DEV]
        ; jmp >done
        ; generic:
        ; and edx, 3
        ; call QWORD [r12 + CTX_READ]
        ; done:
    );
    thunk_restore(ops);
    dynasm!(ops ; .arch x64 ; ret);
}

/// What the bus charges for `times` writes at `slot` of video memory's
/// charges (`bus::video_bus`, `Bus::charge_video_writes`): their bus time
/// and the reads' not charged yet, with the fraction the last charge left,
/// as instruction counts that pass without executing anything, which the
/// gap that ends a burst of writes leaves out. Where the count comes
/// within `NEAR_DEADLINE` of the timer deadline it sets `JitCtx::smc`, for
/// the check after the store to ask whether the rest of the block still
/// fits (`jit_smc_check`). `a` and `b` are registers it may change.
fn bus_time(ops: &mut Asm, slot: usize, times: i32, a: u8, b: u8) {
    let cost = (layout::VIDEO_COST + slot * 8) as i32;
    dynasm!(ops
        ; .arch x64
        ; mov Rd(a), DWORD [rbx + layout::VIDEO_FRAC as i32]
    );
    for _ in 0..times {
        dynasm!(ops ; .arch x64 ; add Rq(a), QWORD [rbx + cost]);
    }
    dynasm!(ops
        ; .arch x64
        ; add Rq(a), QWORD [rbx + layout::VIDEO_READS as i32]
        ; mov QWORD [rbx + layout::VIDEO_READS as i32], 0
        ; mov Rq(b), Rq(a)
        ; shr Rq(b), 16
        ; and Rd(a), 0xFFFF
        ; mov DWORD [rbx + layout::VIDEO_FRAC as i32], Rd(a)
        ; add QWORD [rbx + layout::STALLED as i32], Rq(b)
        ; add QWORD [rbx + layout::LAST_WRITE as i32], Rq(b)
        ; add Rq(b), QWORD [rbx + ICOUNT]
        ; mov QWORD [rbx + ICOUNT], Rq(b)
        ; add Rq(b), NEAR_DEADLINE as i32
        ; cmp Rq(b), QWORD [rbx + DEADLINE]
        ; jbe >fits
        ; mov BYTE [r12 + CTX_SMC], 1
        ; fits:
    );
}

/// What the bus notes for a read of `s` bytes of a card's packed memory
/// (`Bus::charge_video_read`): its bus time, charged with the next write,
/// port access or batch. `a` is a register it may change.
fn bus_read_time(ops: &mut Asm, s: usize, a: u8) {
    let cost = (layout::VIDEO_COST + video_bus::slot(video_bus::Path::Packed, false, s) * 8) as i32;
    dynasm!(ops
        ; .arch x64
        ; mov Rq(a), QWORD [rbx + cost]
        ; add QWORD [rbx + layout::VIDEO_READS as i32], Rq(a)
    );
}

/// What the bus does for a write of `s` bytes into the VESA frame
/// buffer out of the picture shown (`Bus::write_lfb`, `write_to_lfb`), or
/// into a Banshee's desktop shown (`Bus::note_banshee_memory_write`),
/// where it only counts: the bytes of a burst for `cycles=auto`, as the
/// VGA's in `store_thunk` (a write that starts a burst goes to the bus),
/// on a page of the picture `cycles=auto` knows also as that picture's,
/// the page's count for a ToadForce's host renderer
/// (`gpu::Pages::wrote`), and the bytes of the surface ahead on the host
/// that has the page (`gpu::Written::note`). AL has the page's flags
/// (`helpers::PAGE_WRITE` and on), R8D the bytes' offset in video
/// memory; R8, R9 and RCX are pushed. It goes on at the `plain` label
/// before it to store the bytes, or at the `slow` label after it to
/// leave them to the bus. Everything is checked before anything is
/// done, so a write that goes to the bus is counted once.
fn card_count(ops: &mut Asm, s: i32) {
    let mask = ((1u64 << s) - 1) as i32;
    let slots = CTX_CARD_NOTES - 32;
    dynasm!(ops
        ; .arch x64
        ; push r10
        ; push r11
        ; mov r10, QWORD [rbx + layout::ICOUNT as i32]
        ; sub r10, QWORD [rbx + layout::LAST_WRITE as i32]
        ; cmp r10, layout::BURST_GAP as i32
        ; ja >unwind
        ; movzx r11d, al
        ; shr r11d, PAGE_NOTE_SHIFT as i8
        ; and r11d, 7
        ; jz >noted
        // The slot (from 1) and the bytes' place in its surface, which
        // has them all in one word of its bits.
        ; shl r11d, 5
        ; lea r11, [r12 + r11 + slots]
        ; mov r9d, r8d
        ; sub r9d, DWORD [r11]
        ; cmp r9d, DWORD [r11 + 4]
        ; jae >unwind
        ; lea eax, [r9 + s]
        ; cmp eax, DWORD [r11 + 4]
        ; ja >unwind
        ; mov eax, r9d
        ; and eax, 63
        ; cmp eax, 64 - s
        ; ja >unwind
        ; push rcx
        ; mov ecx, eax
        ; mov r10d, mask
        ; shl r10, cl
        ; pop rcx
        ; shr r9d, 6
        ; mov rax, QWORD [r11 + 8]
        ; or QWORD [rax + r9 * 8], r10
        ; mov rax, QWORD [r11 + 16]
        ; mov BYTE [rax], 1
        ; noted:
        // Bytes of the picture `cycles=auto` knows: their count, and the
        // lowest offset and the one past the highest of the burst's, from
        // the offset its counts start at (`JitCtx::card_origin`).
        ; mov r9, QWORD [r12 + CTX_CARD_PAGES]
        ; mov eax, r8d
        ; shr eax, 12
        ; test BYTE [r9 + rax], PAGE_SHOWN as i8
        ; jz >unshown
        ; add QWORD [rbx + layout::SHOWN_BYTES as i32], s
        ; mov r9d, r8d
        ; sub r9d, DWORD [r12 + CTX_CARD_ORIGIN]
        ; cmp r9, QWORD [rbx + layout::LOW as i32]
        ; jae >low
        ; mov QWORD [rbx + layout::LOW as i32], r9
        ; low:
        ; add r9, s
        ; cmp r9, QWORD [rbx + layout::HIGH as i32]
        ; jbe >unshown
        ; mov QWORD [rbx + layout::HIGH as i32], r9
        ; unshown:
        ; mov r10, QWORD [rbx + layout::ICOUNT as i32]
        ; add QWORD [rbx + layout::VIDEO_BYTES as i32], s
        ; add QWORD [rbx + layout::BURST as i32], s
        ; mov QWORD [rbx + layout::LAST_WRITE as i32], r10
        ; mov rax, QWORD [r12 + CTX_CARD_GENERATION]
        ; test rax, rax
        ; jz >counted
        ; inc QWORD [rax]
        ; mov rax, QWORD [r12 + CTX_CARD_COUNTS]
        ; mov r9d, r8d
        ; shr r9d, 12
        ; inc QWORD [rax + r9 * 8]
        ; counted:
        ; pop r11
        ; pop r10
        ; jmp <plain
        ; unwind:
        ; pop r11
        ; pop r10
        ; jmp >slow
    );
}

/// `Thunk::StoreRun8` and `Thunk::StoreRun16`. Into a display card's
/// memory on a page the code may write (`helpers::card_state`), the
/// bytes go in by themselves, as `store_thunk` puts a dword: DirectDraw's
/// and a software renderer's MMX stores into a locked surface.
fn store_run_thunk(ops: &mut Asm, size: i32) {
    dynasm!(ops
        ; .arch x64
        ; bt rdx, DEV_BIT as i8
        ; jnc >helper
        ; push r8
        ; push r9
        ; mov r8d, edx
        ; sub r8d, DWORD [r12 + CTX_CARD_LO]
        ; cmp r8d, DWORD [r12 + CTX_CARD_LEN]
        ; jae >slow
        // (All in one page, which the frame buffer has all of.)
        ; mov eax, r8d
        ; and eax, 0xFFF
        ; cmp eax, 0x1000 - size
        ; ja >slow
        ; mov r9, QWORD [r12 + CTX_CARD_PAGES]
        ; mov eax, r8d
        ; shr eax, 12
        ; movzx eax, BYTE [r9 + rax]
        ; test al, PAGE_WRITE as i8
        ; jz >slow
        ; test al, PAGE_COUNT as i8
        ; jnz >count
        ; plain:
        ; add r8, QWORD [r12 + CTX_CARD_BASE]
    );
    for at in (0..size).step_by(8) {
        dynasm!(ops
            ; .arch x64
            ; mov r9, QWORD [rcx + at]
            ; mov QWORD [r8 + at], r9
        );
    }
    // Charged as the bus charges the run: as its dwords.
    bus_time(ops, video_bus::slot(video_bus::Path::Packed, true, 4), size / 4, R8, R9);
    dynasm!(ops
        ; .arch x64
        ; mov BYTE [r12 + CTX_CARD_WROTE], 1
        // Counted as the bus counts the run: as its dwords.
        ; add QWORD [r12 + CTX_CARD_WRITES], size / 4
        ; pop r9
        ; pop r8
        ; mov eax, 1
        ; ret
        ; count:
    );
    card_count(ops, size);
    dynasm!(ops
        ; .arch x64
        ; slow:
        ; pop r9
        ; pop r8
        ; helper:
    );
    thunk_save(ops);
    dynasm!(ops
        ; .arch x64
        ; mov r8d, size
        ; call QWORD [r12 + CTX_DEV + 16]
    );
    thunk_restore(ops);
    dynasm!(ops ; .arch x64 ; ret);
}

/// `Thunk::Store1` and on, going on at `code` (`code_store_thunk`) with a
/// RAM handle.
fn store_thunk(ops: &mut Asm, size: u8, code: DynamicLabel) {
    let s = size as i32;
    dynasm!(ops
        ; .arch x64
        ; cmp rdx, RAM_HANDLES
        ; jbe =>code
    );
    lean_card_store(ops, s);
    dynasm!(ops
        ; .arch x64
        ; mov QWORD [r12 + CTX_SMC_LO], rax
        ; push r8
        ; push r9
        ; bt rdx, DEV_BIT as i8
        ; jnc >slow
        // Pixels into a display card's memory, which a software renderer
        // writes into a locked surface one at a time (see
        // `helpers::card_state`): on a page the code may write, into the
        // memory on the host.
        ; mov r8d, edx
        ; sub r8d, DWORD [r12 + CTX_CARD_LO]
        ; cmp r8d, DWORD [r12 + CTX_CARD_LEN]
        ; jae >vga
        ; mov r9, QWORD [r12 + CTX_CARD_PAGES]
        ; mov eax, r8d
        ; shr eax, 12
        ; movzx eax, BYTE [r9 + rax]
        ; test al, PAGE_WRITE as i8
        ; jz >slow
        ; test al, PAGE_COUNT as i8
        ; jnz >count
        ; plain:
        ; add r8, QWORD [r12 + CTX_CARD_BASE]
    );
    match size {
        1 => dynasm!(ops ; .arch x64 ; mov BYTE [r8], cl),
        2 => dynasm!(ops ; .arch x64 ; mov WORD [r8], cx),
        _ => dynasm!(ops ; .arch x64 ; mov DWORD [r8], ecx),
    }
    bus_time(ops, video_bus::slot(video_bus::Path::Packed, true, s as usize), 1, R8, R9);
    dynasm!(ops
        ; .arch x64
        ; mov BYTE [r12 + CTX_CARD_WROTE], 1
        ; inc QWORD [r12 + CTX_CARD_WRITES]
        ; pop r9
        ; pop r8
        ; ret
        ; count:
    );
    card_count(ops, s);
    dynasm!(ops
        ; .arch x64
        // Pixels into the VGA's planes, which mode X programs write one or
        // two at a time (see `helpers::vga_state`).
        ; vga:
        ; cmp BYTE [r12 + CTX_VGA_OK], 0
        ; je >slow
        ; mov eax, edx
        ; sub eax, 0xA0000
        ; cmp eax, 0x10000 - s
        ; ja >slow
        ; mov r8, QWORD [rbx + layout::ICOUNT as i32]
        ; mov r9, r8
        ; sub r9, QWORD [rbx + layout::LAST_WRITE as i32]
        ; cmp r9, layout::BURST_GAP as i32
        ; ja >slow
        ; add QWORD [rbx + layout::VIDEO_BYTES as i32], s
        ; add QWORD [rbx + layout::BURST as i32], s
        ; mov QWORD [rbx + layout::LAST_WRITE as i32], r8
        ; mov BYTE [r12 + CTX_VGA_WROTE], 1
    );
    for p in 0..4 {
        dynasm!(ops ; .arch x64 ; mov r8, QWORD [r12 + CTX_VGA_PLANES + p * 8]);
        match size {
            1 => dynasm!(ops ; .arch x64 ; mov BYTE [r8 + rax], cl),
            2 => dynasm!(ops ; .arch x64 ; mov WORD [r8 + rax], cx),
            _ => dynasm!(ops ; .arch x64 ; mov DWORD [r8 + rax], ecx),
        }
    }
    bus_time(ops, video_bus::slot(video_bus::Path::Vga, true, s as usize), 1, R8, R9);
    dynasm!(ops
        ; .arch x64
        ; pop r9
        ; pop r8
        ; ret
        ; slow:
        ; pop r9
        ; pop r8
    );
    thunk_save(ops);
    dynasm!(ops
        ; .arch x64
        ; bt rdx, 32
        ; jnc >generic
        ; mov r8d, s
        ; call QWORD [r12 + CTX_DEV + 8]
        ; jmp >called
        ; generic:
        ; and edx, 3
        ; call QWORD [r12 + CTX_WRITE]
        ; called:
    );
    thunk_restore(ops);
    dynasm!(ops
        ; .arch x64
        ; or BYTE [r12 + CTX_SMC], al
        ; ret
    );
}

/// The start of a store thunk's path into a display card's memory, for
/// its common cases, with RAX alone besides the thunk's arguments: a page
/// the code may write whose writes nothing counts, and a page whose
/// writes count for `cycles=auto` (`card_count`) where the write needs
/// nothing else: within a burst, on a page no ToadForce surface notes and
/// out of the picture shown, with no ToadForce page counts. A software
/// renderer drawing into the VESA frame buffer's page out of sight, as
/// Quake does in its VESA modes, writes every pixel this way. Anything
/// else falls through to the full path with RAX, RCX and RDX as they came.
fn lean_card_store(ops: &mut Asm, s: i32) {
    const KIND: u8 = PAGE_WRITE | PAGE_COUNT | PAGE_SHOWN | 7 << PAGE_NOTE_SHIFT;
    dynasm!(ops
        ; .arch x64
        ; bt rdx, DEV_BIT as i8
        ; jnc >full
        ; mov QWORD [r12 + CTX_SMC_LO], rax
        ; mov eax, edx
        ; sub eax, DWORD [r12 + CTX_CARD_LO]
        ; cmp eax, DWORD [r12 + CTX_CARD_LEN]
        ; jae >back
        ; shr eax, 12
        ; add rax, QWORD [r12 + CTX_CARD_PAGES]
        ; movzx eax, BYTE [rax]
        ; and eax, KIND as i32
        ; cmp eax, PAGE_WRITE as i32
        ; je >write
        ; cmp eax, (PAGE_WRITE | PAGE_COUNT) as i32
        ; jne >back
        ; cmp QWORD [r12 + CTX_CARD_GENERATION], 0
        ; jne >back
        ; mov rax, QWORD [rbx + layout::ICOUNT as i32]
        ; sub rax, QWORD [rbx + layout::LAST_WRITE as i32]
        ; cmp rax, layout::BURST_GAP as i32
        ; ja >back
        ; mov rax, QWORD [rbx + layout::ICOUNT as i32]
        ; mov QWORD [rbx + layout::LAST_WRITE as i32], rax
        ; add QWORD [rbx + layout::VIDEO_BYTES as i32], s
        ; add QWORD [rbx + layout::BURST as i32], s
        ; write:
        ; mov eax, edx
        ; sub eax, DWORD [r12 + CTX_CARD_LO]
        ; add rax, QWORD [r12 + CTX_CARD_BASE]
    );
    match s {
        1 => dynasm!(ops ; .arch x64 ; mov BYTE [rax], cl),
        2 => dynasm!(ops ; .arch x64 ; mov WORD [rax], cx),
        _ => dynasm!(ops ; .arch x64 ; mov DWORD [rax], ecx),
    }
    bus_time(ops, video_bus::slot(video_bus::Path::Packed, true, s as usize), 1, RAX, RCX);
    dynasm!(ops
        ; .arch x64
        ; mov BYTE [r12 + CTX_CARD_WROTE], 1
        ; inc QWORD [r12 + CTX_CARD_WRITES]
        ; ret
        // The full path takes the block's bytes in RAX.
        ; back:
        ; mov rax, QWORD [r12 + CTX_SMC_LO]
        ; full:
    );
}

fn code_store_thunk(ops: &mut Asm, size: u8) {
    match size {
        1 => dynasm!(ops ; .arch x64 ; mov BYTE [r13 + rdx], cl),
        2 => dynasm!(ops ; .arch x64 ; mov WORD [r13 + rdx], cx),
        _ => dynasm!(ops ; .arch x64 ; mov DWORD [r13 + rdx], ecx),
    }
    dynasm!(ops
        ; .arch x64
        ; mov QWORD [r12 + CTX_SMC_LO], rax
        ; mov rax, QWORD [r12 + CTX_PAGE_GEN]
        ; mov ecx, edx
        ; shr ecx, crate::bus::GEN_SHIFT as i8
        ; add DWORD [rax + rcx * 4], 1
    );
    if size > 1 {
        dynasm!(ops
            ; .arch x64
            ; lea ecx, [rdx + (size - 1) as i32]
            ; shr ecx, crate::bus::GEN_SHIFT as i8
            ; add DWORD [rax + rcx * 4], 1
        );
    }
    dynasm!(ops
        ; .arch x64
        ; cmp edx, DWORD [r12 + CTX_SMC_HI]
        ; jae >done
        ; lea ecx, [rdx + size as i32]
        ; cmp ecx, DWORD [r12 + CTX_SMC_LO]
        ; jbe >done
        ; mov BYTE [r12 + CTX_SMC], 1
        ; done:
        ; ret
    );
}

fn smc_check_thunk(ops: &mut Asm) {
    dynasm!(ops ; .arch x64 ; mov BYTE [r12 + CTX_SMC], 0);
    thunk_save(ops);
    dynasm!(ops ; .arch x64 ; call QWORD [r12 + CTX_SMC_CHECK]);
    thunk_restore(ops);
    dynasm!(ops ; .arch x64 ; ret);
}

fn dev_thunk(ops: &mut Asm, tlb: Option<(i32, i32)>, memref: DynamicLabel) {
    dynasm!(ops
        ; .arch x64
        ; push rcx
        ; push rdx
        // The operand's size, from the `memref_desc`.
        ; mov edx, ecx
        ; shr edx, 4
        ; and edx, 0x1F
        ; mov ecx, eax
        ; and ecx, 0xFFF
        ; add ecx, edx
        ; cmp ecx, 0x1000
        ; ja >slow
    );
    if let Some((entry, tag)) = tlb {
        // The page's entry, whose tag must be the page + 1.
        dynasm!(ops
            ; .arch x64
            ; mov edx, eax
            ; shr edx, 12 - TLB_ENTRY_SHIFT
            ; and edx, ((layout::TLB_SET - 1) << TLB_ENTRY_SHIFT) as i32
            ; mov ecx, eax
            ; shr ecx, 12
            ; inc ecx
            ; cmp ecx, DWORD [rbx + rdx + TLB + entry + tag]
            ; jne >slow
            ; and eax, 0xFFF
            ; or eax, DWORD [rbx + rdx + TLB + entry + layout::TLB_PHYS as i32]
        );
    }
    // The upper memory between the ROMs is RAM (`bus::UPPER_RAM`): its
    // handle is the address, which the inline checks only don't take
    // because they stop at A0000h. Its ends are on page boundaries, so the
    // operand, within one page, is all in it or all out.
    const _: () = assert!(UPPER_RAM.start & 0xFFF == 0 && UPPER_RAM.end & 0xFFF == 0);
    dynasm!(ops
        ; .arch x64
        ; add rsp, 16
        ; mov eax, eax
        ; lea ecx, [eax - UPPER_RAM.start as i32]
        ; cmp ecx, (UPPER_RAM.end - UPPER_RAM.start) as i32
        ; jb >ram
        ; bts rax, 32
        ; ram:
        ; ret
        ; slow:
        ; pop rdx
        ; pop rcx
        ; jmp =>memref
    );
}

/// ST(dst) = a + b, or a - b, rounded as the control word says: as a
/// double where `narrow_addsub` has the sum, else as `F80::add` and
/// `F80::sub` add their 80 bits (`fpu::arithmetic::addsub_st` and
/// `addsub_value`), where both are registers that aren't empty or
/// doubles, zeros or normal numbers, and the sum is a normal number in a
/// double's range; a routine of the trampoline's that translated code
/// calls with the physical registers a and b in R8D and R9D (8 for the
/// double in XMM15) and dst | sub << 8 in R10D, which returns EAX = 0,
/// or 1 with nothing changed for the handler's code. RCX, RDX, R8-R10
/// and XMM2-XMM5 are changed.
fn fpu_addsub(ops: &mut Asm) {
    let slow = ops.new_dynamic_label();
    let wide = ops.new_dynamic_label();
    narrow_addsub(ops, wide);
    dynasm!(ops ; .arch x64 ; =>wide ; push r11 ; push rsi ; push rdi ; mov r11d, r10d);
    // Operand into (sign << 15 | exponent) and the 64-bit mantissa.
    f80_operand(ops, 0, 8, slow);
    f80_operand(ops, 2, 9, slow);
    dynasm!(ops
        ; .arch x64
        ; mov ecx, r11d
        ; and ecx, 0x100
        ; shl ecx, 7
        ; xor edx, ecx
        // The larger in magnitude in EAX and R8, R10D its exponent and
        // ECX how far below it the other's is.
        ; mov ecx, eax
        ; and ecx, 0x7FFF
        ; mov esi, edx
        ; and esi, 0x7FFF
        ; cmp ecx, esi
        ; ja >ordered
        ; jb >swap
        ; cmp r8, r9
        ; jae >ordered
        ; swap:
        ; xchg eax, edx
        ; xchg r8, r9
        ; xchg ecx, esi
        ; ordered:
        ; mov r10d, ecx
        ; sub ecx, esi
        // The other's significand shifted down by that much as R9:RDI,
        // 128 bits: exact below 64; further down, what falls out of RDI
        // a sticky bit in its lowest (127 places down is as good as more,
        // with the rounding at most 65 places down).
        ; xor edi, edi
        ; cmp ecx, 64
        ; jae >far
        ; shrd rdi, r9, cl
        ; shr r9, cl
        ; jmp >aligned
        ; far:
        ; mov esi, 127
        ; cmp ecx, esi
        ; cmova ecx, esi
        ; sub ecx, 64
        ; mov rdi, r9
        ; shr rdi, cl
        ; mov rsi, rdi
        ; shl rsi, cl
        ; cmp rsi, r9
        ; setne cl
        ; movzx ecx, cl
        ; or rdi, rcx
        ; xor r9d, r9d
        ; aligned:
        ; and eax, 0x8000
        ; and edx, 0x8000
        ; cmp eax, edx
        ; jne >differ
        // Same signs: the 128-bit sum, a carry shifted back in from the
        // top with the bit it pushes out kept as a sticky bit; two zeros
        // the zero of their sign.
        ; add r8, r9
        ; jc >carry
        ; test r8, r8
        ; jnz >round
        ; xor r10d, r10d
        ; jmp >zero
        ; carry:
        ; mov ecx, edi
        ; and ecx, 1
        ; shrd rdi, r8, 1
        ; or rdi, rcx
        ; shr r8, 1
        ; bts r8, 63
        ; inc r10d
        ; jmp >round
        // Different signs: the difference, the larger's sign; brought up
        // to the integer bit (a difference of operands more than a place
        // apart moves one place at most, so the sticky bit stays below
        // the rounding).
        ; differ:
        ; neg rdi
        ; sbb r8, r9
        ; mov rcx, r8
        ; or rcx, rdi
        ; jz >cancel
        ; test r8, r8
        ; jnz >up
        ; mov r8, rdi
        ; xor edi, edi
        ; sub r10d, 64
        ; up:
        ; bsr rcx, r8
        ; xor ecx, 63
        ; shld r8, rdi, cl
        ; shl rdi, cl
        ; sub r10d, ecx
        ; jmp >round
        // A cancellation is +0, but -0 rounding down.
        ; cancel:
        ; mov ecx, 0xC00
        ; and cx, WORD [rbx + FPU_CONTROL]
        ; xor eax, eax
        ; cmp ecx, 0x400
        ; jne >cancelled
        ; mov eax, 0x8000
        ; cancelled:
        ; xor r8d, r8d
        ; xor r10d, r10d
        ; jmp >zero
        // Rounded to the precision (64 bits, or with the reserved setting;
        // 53; 24), as the rounding says: the part kept in R8, the rest
        // in RDX (the bits below it at its top, a sticky bit for any
        // further down), ECX 1 where it goes up. A denormal is the
        // handler's.
        ; round:
        ; cmp r10d, 0
        ; jle =>slow
        ; movzx esi, WORD [rbx + FPU_CONTROL]
        ; mov ecx, esi
        ; and ecx, 0x300
        ; jz >p24
        ; cmp ecx, 0x200
        ; je >p53
        ; mov rdx, rdi
    );
    round_away(ops);
    dynasm!(ops
        ; .arch x64
        ; add r8, rcx
        ; jnc >rounded
        ; rcr r8, 1
        ; inc r10d
        ; jmp >rounded
    );
    for (label, bits) in [("p53", 53), ("p24", 24)] {
        let cut = 64 - bits;
        match label {
            "p53" => dynasm!(ops ; .arch x64 ; p53:),
            _ => dynasm!(ops ; .arch x64 ; p24:),
        }
        dynasm!(ops
            ; .arch x64
            ; mov rdx, r8
            ; shl rdx, bits
            ; xor ecx, ecx
            ; test rdi, rdi
            ; setnz cl
            ; or rdx, rcx
            ; shr r8, cut
        );
        round_away(ops);
        dynasm!(ops
            ; .arch x64
            ; add r8, rcx
            ; bt r8, bits
            ; jnc >fits
            ; shr r8, 1
            ; inc r10d
            ; fits:
            ; shl r8, cut
            ; jmp >rounded
        );
    }
    dynasm!(ops
        ; .arch x64
        // Past the largest number: the handler's.
        ; rounded:
        ; cmp r10d, 0x7FFF
        ; jae =>slow
        // The double `F80::get_f64` makes of it into R9; outside a
        // double's range the handler's.
        ; mov ecx, r10d
        ; sub ecx, 16383 - 1023
        ; lea edx, [rcx - 1]
        ; cmp edx, 0x7FD
        ; ja =>slow
        ; mov r9, r8
        ; shr r9, 11
        ; btr r9, 52
        ; shl rcx, 52
        ; or r9, rcx
        // Rounded to nearest, ties to even: up when the 11 bits cut off
        // and the last bit kept come to more than 0x400 (a carry goes on
        // into the exponent).
        ; mov rdx, r8
        ; shr rdx, 11
        ; and edx, 1
        ; mov ecx, r8d
        ; and ecx, 0x7FF
        ; add ecx, edx
        ; cmp ecx, 0x400
        ; seta dl
        ; add r9, rdx
        ; mov rdx, rax
        ; shl rdx, 48
        ; or r9, rdx
        ; jmp >store
        ; zero:
        ; mov r9, rax
        ; shl r9, 48
        // ST(dst): the 80 bits, their double, and not stale.
        ; store:
        ; or eax, r10d
        ; mov ecx, r11d
        ; and ecx, 7
        ; mov edx, ecx
        ; shl edx, 4
        ; mov QWORD [rbx + rdx + FPU_X80], r8
        ; mov QWORD [rbx + rdx + FPU_X80 + 8], rax
        ; mov QWORD [rbx + rcx * 8 + FPU_F64], r9
        ; mov BYTE [rbx + rcx + FPU_STALE], 0
        ; xor eax, eax
        ; pop rdi
        ; pop rsi
        ; pop r11
        ; ret
        ; =>slow
        ; mov eax, 1
        ; pop rdi
        ; pop rsi
        ; pop r11
        ; ret
    );
}

/// ECX = 1 where `fpu_addsub`'s sum goes up from the part kept in R8, as
/// the rounding in ESI (the control word) says, with the rest in RDX
/// (the bits below the part kept, at its top) and the sign in EAX
/// (0x8000 for a negative sum), else 0: to nearest above a half, or at a
/// half with the part kept odd; down for a negative sum and up for a
/// positive one where anything is left; never chopped. RDI is changed.
fn round_away(ops: &mut Asm) {
    dynasm!(ops
        ; .arch x64
        ; mov ecx, esi
        ; and ecx, 0xC00
        ; jnz >directed
        ; mov ecx, r8d
        ; and ecx, 1
        ; mov rdi, QWORD 0x8000_0000_0000_0001u64 as i64
        ; sub rdi, rcx
        ; xor ecx, ecx
        ; cmp rdx, rdi
        ; setae cl
        ; jmp >decided
        ; directed:
        ; shr ecx, 10
        ; mov edi, eax
        ; shr edi, 15
        ; add ecx, edi
        ; cmp ecx, 2
        ; jne >keep
        ; xor ecx, ecx
        ; test rdx, rdx
        ; setnz cl
        ; jmp >decided
        ; keep:
        ; xor ecx, ecx
        ; decided:
    );
}

/// `fpu_addsub` where both operands are doubles: the sum
/// `fpu::arithmetic::narrow_sum` gives, case for case, stored as ST(dst)'s
/// double; to `wide` with nothing but RAX, RCX, RDX and XMM2 to XMM5
/// changed where it gives none, for the 80 bits' sum.
fn narrow_addsub(ops: &mut Asm, wide: DynamicLabel) {
    let (store, zero, error, p53, p24, round24, check) = (
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
        ops.new_dynamic_label(),
    );
    narrow_operand(ops, 8, 2, wide);
    narrow_operand(ops, 9, 3, wide);
    dynasm!(ops
        ; .arch x64
        // A difference adds b with its sign turned.
        ; test r10d, 0x100
        ; jz >plus
        ; movq rax, xmm3
        ; btc rax, 63
        ; movq xmm3, rax
        ; plus:
        ; movapd xmm4, xmm2
        ; addsd xmm4, xmm3
        ; movq rdx, xmm4
        // Zero, or a normal double; any other sum is the 80 bits'.
        ; mov rax, rdx
        ; shl rax, 1
        ; jz =>zero
        ; shr rax, 53
        ; dec eax
        ; cmp eax, 0x7FD
        ; ja =>wide
        // The precision: 24 bits (0), 53 (2), else 64 (3, and the
        // reserved 1, which rounds the same).
        ; movzx ecx, WORD [rbx + FPU_CONTROL]
        ; and ecx, 0x300
        ; jz =>p24
        ; cmp ecx, 0x200
        ; je =>p53
        // 64 bits: the double sum where it is exact.
        ; call =>error
        ; jz =>store
        ; jmp =>wide
        // 53 bits: the double sum rounded to nearest; another rounding
        // takes its neighbour on the exact sum's side where that is the
        // way it goes.
        ; =>p53
        ; test WORD [rbx + FPU_CONTROL], 0xC00
        ; jz =>store
        ; call =>error
        ; jz =>store
        ; call >away
        ; sar rax, 63
        ; add rdx, rax
        ; add rdx, rcx
        ; jmp =>check
        // 24 bits: a sum with its low 28 bits 0 (a single, or halfway
        // between two) moved to its odd neighbour on the exact sum's side
        // where it isn't exact, which rounds as the exact sum does.
        ; =>p24
        ; test edx, 0x0FFF_FFFF
        ; jnz =>round24
        ; call =>error
        ; jz =>round24
        ; sar rax, 63
        ; lea rdx, [rdx + rax * 2 + 1]
        ; =>round24
        ; mov eax, 0x0FFF_FFFF
        ; test WORD [rbx + FPU_CONTROL], 0xC00
        ; jnz >directed
        // To nearest: up from a half, or from a half when the single
        // below is odd.
        ; bt rdx, 29
        ; adc rdx, rax
        ; jmp >cut
        ; directed:
        ; call >away
        ; add eax, eax
        ; inc eax
        ; neg rcx
        ; and rax, rcx
        ; add rdx, rax
        ; cut:
        ; and rdx, -0x2000_0000
        // A normal double, or the 80 bits' sum.
        ; =>check
        ; mov rax, rdx
        ; shl rax, 1
        ; shr rax, 53
        ; dec eax
        ; cmp eax, 0x7FD
        ; ja =>wide
        ; jmp =>store
        // ECX = 1 where the rounding goes away from 0 (down for a
        // negative sum, up for a positive one), else 0. RAX is kept.
        ; away:
        ; push rax
        ; movzx ecx, WORD [rbx + FPU_CONTROL]
        ; shr ecx, 10
        ; and ecx, 3
        ; mov rax, rdx
        ; shr rax, 63
        ; add ecx, eax
        ; cmp ecx, 2
        ; sete cl
        ; movzx ecx, cl
        ; pop rax
        ; ret
        // What the sum left out, e, into RAX with part = sum - a:
        // (a - (sum - part)) + (b - part); ZF set where it is 0, and RAX
        // then e's sign xor the sum's in bit 63 (1 where the exact sum's
        // magnitude is below the double's).
        ; =>error
        ; movapd xmm5, xmm4
        ; subsd xmm5, xmm2
        ; subsd xmm3, xmm5
        ; subsd xmm5, xmm4
        ; addsd xmm2, xmm5
        ; addsd xmm2, xmm3
        ; movq rax, xmm2
        ; lea rcx, [rax + rax]
        ; xor rax, rdx
        ; test rcx, rcx
        ; ret
        // A zero sum is exact: +0 from two signs (as the host gives it),
        // but -0 rounding down.
        ; =>zero
        ; mov eax, 0xC00
        ; and ax, WORD [rbx + FPU_CONTROL]
        ; cmp eax, 0x400
        ; jne =>store
        ; movq rax, xmm2
        ; movq rdx, xmm3
        ; or rdx, rax
        ; shr rdx, 63
        ; shl rdx, 63
        // ST(dst): the double alone.
        ; =>store
        ; and r10d, 7
        ; mov QWORD [rbx + r10 * 8 + FPU_F64], rdx
        ; mov BYTE [rbx + r10 + FPU_STALE], 1
        ; xor eax, eax
        ; ret
    );
}

/// Operand `narrow_addsub` has in R`idx`D (a physical register, or 8 for
/// the double in XMM15) into XMM`x`, where it is a double and no more
/// (`FpuRegs::only_double`); to `wide` for an empty register and for 80
/// bits that hold more or another value. RAX and RDX are changed.
fn narrow_operand(ops: &mut Asm, idx: u8, x: u8, wide: DynamicLabel) {
    let (value, done) = (ops.new_dynamic_label(), ops.new_dynamic_label());
    dynasm!(ops
        ; .arch x64
        ; cmp Rd(idx), 8
        ; je =>value
        ; cmp BYTE [rbx + Rq(idx) + FPU_TAGS], FPU_EMPTY
        ; je =>wide
        ; movsd Rx(x), QWORD [rbx + Rq(idx) * 8 + FPU_F64]
        ; cmp BYTE [rbx + Rq(idx) + FPU_STALE], 0
        ; jne =>done
        // The 80 bits count: the double's significand (its 53 bits, the
        // integer bit set) where the double is a normal number, and
        // nothing where it is 0.
        ; mov eax, Rd(idx)
        ; shl eax, 4
        ; mov rdx, QWORD [rbx + rax + FPU_X80]
        ; movq rax, Rx(x)
        ; shl rax, 1
        ; jz >zero
        // A denormal double: the 80 bits may hold more than it.
        ; shr rax, 53
        ; jz =>wide
        // Another significand: more bits, or a number just below the
        // least normal double, which rounds up to it.
        ; movq rax, Rx(x)
        ; shl rax, 11
        ; bts rax, 63
        ; cmp rax, rdx
        ; je =>done
        ; jmp =>wide
        ; zero:
        ; test rdx, rdx
        ; jnz =>wide
        ; jmp =>done
        ; =>value
        ; movapd Rx(x), xmm15
        ; =>done
    );
}

/// Operand `fpu_addsub` has in R`man`D (a physical register, or 8 for the
/// double in XMM15) into `hi` (sign << 15 | exponent, of RAX or RDX) and
/// R`man` (R8 or R9), as `FpuRegs::get` and `F80::set_f64` make its 80
/// bits; to `slow` for an empty register, an infinity or a NaN, a
/// denormal, and a format the FPU doesn't take. RCX is changed.
fn f80_operand(ops: &mut Asm, hi: u8, man: u8, slow: DynamicLabel) {
    let (value, stale, loaded, zero) =
        (ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label());
    dynasm!(ops
        ; .arch x64
        ; cmp Rd(man), 8
        ; je =>value
        ; cmp BYTE [rbx + Rq(man) + FPU_TAGS], FPU_EMPTY
        ; je =>slow
        ; cmp BYTE [rbx + Rq(man) + FPU_STALE], 0
        ; jne =>stale
        ; mov Rd(hi), Rd(man)
        ; shl Rd(hi), 4
        ; mov Rq(man), QWORD [rbx + Rq(hi) + FPU_X80]
        ; movzx Rd(hi), WORD [rbx + Rq(hi) + FPU_X80 + 8]
        // An infinity or a NaN (exponent 7FFF) for `F80::add_special`.
        ; mov ecx, Rd(hi)
        ; not ecx
        ; test ecx, 0x7FFF
        ; jz =>slow
        // The integer bit set with an exponent, or neither and no bits:
        // a denormal, or a format the FPU doesn't take, is the handler's.
        ; test Rd(hi), 0x7FFF
        ; setnz cl
        ; bt Rq(man), 63
        ; setc ch
        ; cmp cl, ch
        ; jne =>slow
        ; test cl, cl
        ; jnz =>loaded
        ; test Rq(man), Rq(man)
        ; jnz =>slow
        ; jmp =>loaded
        ; =>stale
        ; mov rcx, QWORD [rbx + Rq(man) * 8 + FPU_F64]
        ; jmp >double
        ; =>value
        ; movq rcx, xmm15
        // The double's bits in RCX.
        ; double:
        ; mov Rq(man), rcx
        ; shl Rq(man), 11
        ; bts Rq(man), 63
        ; mov Rq(hi), rcx
        ; shr Rq(hi), 52
        ; mov ecx, Rd(hi)
        ; and ecx, 0x7FF
        ; jz =>zero
        ; cmp ecx, 0x7FF
        ; je =>slow
        ; and Rd(hi), 0x800
        ; shl Rd(hi), 4
        ; lea Rd(hi), [Rq(hi) + rcx + 16383 - 1023]
        ; jmp =>loaded
        // A zero; a denormal double, a normal number in 80 bits, is the
        // handler's.
        ; =>zero
        ; shl Rq(man), 1
        ; jnz =>slow
        ; shl Rd(hi), 4
        ; =>loaded
    );
}

/// Whether the host has LAHF in 64-bit mode.
fn has_lahf() -> bool {
    static LAHF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    #[allow(unused_unsafe)]
    // SAFETY: CPUID leaf 8000_0001h is there on every x86-64 processor.
    *LAHF.get_or_init(|| unsafe { std::arch::x86_64::__cpuid(0x8000_0001) }.ecx & 1 != 0)
}

/// Host register of a temporary.
fn r(t: T) -> u8 {
    8 + t.0
}

fn gpr_offset(g: Gpr) -> i32 {
    (layout::GPR + g.index as usize * 4 + g.high as usize) as i32
}

/// Host registers that hold guest registers within a block: R11, RSI and
/// RDI, which calls into Rust don't keep (their slow paths save them), and
/// R15, which they do.
const CACHE_HOSTS: [u8; 4] = [11, 6, 7, 15];
/// Scratch registers.
const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
/// Scratch registers the thunks push and pop around their own paths.
const R8: u8 = 8;
const R9: u8 = 9;
/// The guest's arithmetic flags within a block (`Gen::dirty`).
const RBP: u8 = 5;

/// The guest registers a block keeps in host registers: the ones its
/// operations use most. An instruction loads those it uses from the CPU as
/// it starts, if they aren't in their host registers yet, so which are
/// there doesn't change within it; they go back into the CPU where the
/// block leaves, before a handler's call (after which they are loaded
/// again), and where an instruction stops it.
#[derive(Clone, Copy, Default)]
struct Cache {
    /// Per guest register (EAX..EDI), its host register, or 0.
    host: [u8; 8],
    /// Bits per guest register: in its host register, and changed there
    /// since.
    loaded: u8,
    dirty: u8,
}

/// The guest registers (bits by index) operation `u` reads or writes.
fn uop_gprs(u: &Uop) -> u8 {
    let bit = |g: Gpr| 1u8 << g.index;
    match *u {
        Uop::Get { r, .. } | Uop::Set { r, .. } => bit(r),
        Uop::Ea { base, index, .. } => base.map_or(0, bit) | index.map_or(0, bit),
        Uop::ShiftVar {
            count: Count::Reg(count),
            ..
        }
        | Uop::DoubleShiftVar {
            count: Count::Reg(count),
            ..
        } => bit(count),
        Uop::MulWide { size, .. } | Uop::DivWide { size, .. } => {
            if size == 1 {
                1
            } else {
                1 | 1 << 2
            }
        }
        Uop::ExitIf { commit: Some((g, _)), .. } => bit(g),
        Uop::RepStart { count, .. } => bit(count),
        _ => 0,
    }
}

/// Which guest registers a block keeps in host registers (see `Cache`):
/// the most used, if twice or more.
fn choose_cached(items: &[Option<Vec<Uop>>]) -> [u8; 8] {
    let mut uses = [0u32; 8];
    for u in items.iter().flatten().flatten() {
        let gprs = uop_gprs(u);
        for (i, n) in uses.iter_mut().enumerate() {
            *n += (gprs >> i & 1) as u32;
        }
    }
    let mut order: Vec<usize> = (0..8).filter(|&i| uses[i] >= 2).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(uses[i]));
    let mut host = [0u8; 8];
    for (&i, &h) in order.iter().zip(&CACHE_HOSTS) {
        host[i] = h;
    }
    host
}

fn seg_field(seg: Seg, field: usize) -> i32 {
    (layout::SEG + seg as usize * layout::SEG_SIZE + field) as i32
}

/// Host registers that hold FPU registers, and the stack top there, if it is
/// known.
type Kept = (Values, Option<u8>);

/// Code emitted after the block's instructions, reached from them. Where it
/// calls into Rust and goes on in the block, it loads the host registers
/// that hold FPU registers there again (`values`, `Gen::keep_values`).
enum Slow {
    /// A memory operand the inline checks didn't take: from `at`, through
    /// `jit_memref`; from `dev`, an operand that isn't plain RAM, with its
    /// address in `addr`: the physical one for `Thunk::Dev`, the linear
    /// one for the TLB's `thunk`s. If it is within one page (one the TLB
    /// holds), its handle is its physical address with `DEV_BIT`, else it
    /// takes `jit_memref` too.
    MemRef {
        at: DynamicLabel,
        dev: DynamicLabel,
        back: DynamicLabel,
        t: T,
        desc: u32,
        fail: DynamicLabel,
        addr: u8,
        thunk: Thunk,
        values: u32,
    },
    /// An operand of a group (`group::Plan`) that looks its page up by
    /// itself: the first where the group's bytes aren't in one page that
    /// the TLB holds (`clear`: the group's mark, which goes), or a later
    /// one where the mark isn't set. Its linear address is in `addr`.
    /// `size` is 0 for a first operand whose bytes are the group's: its
    /// lookup has just missed.
    Lookup { at: DynamicLabel, back: DynamicLabel, dev: DynamicLabel, addr: u8, size: u8, write: bool, clear: Option<i32> },
    Load { at: DynamicLabel, back: DynamicLabel, dst: T, m: T, size: u8, values: u32 },
    /// Where a memory reference's slow paths come back to before a load or
    /// store that takes its handle as RAM's (`Gen::ram_back`): to `slow`
    /// with one that isn't, else to the RAM access at `ram`.
    Recheck { at: DynamicLabel, m: T, slow: DynamicLabel, ram: DynamicLabel },
    /// A store through `thunk` (`Thunk::Store1` and on): one that isn't to
    /// plain RAM, or one into a block of RAM with code (`Bus::code_blocks`),
    /// its generations bumped and a store into the rest of the block noted.
    Store {
        at: DynamicLabel,
        back: DynamicLabel,
        m: T,
        src: T,
        thunk: Thunk,
        lo: u32,
        hi: u32,
        values: u32,
    },
    /// `Uop::VStore` of XMM`x`'s low `size` bytes at a handle with
    /// `DEV_BIT`, or into a block of RAM with code: into the VESA linear
    /// frame buffer or a 3dfx card's memory in one call where they all go
    /// there (`Thunk::StoreRun8`), else through `Thunk::Store4` a dword at
    /// a time, as `Store`.
    VStore {
        at: DynamicLabel,
        back: DynamicLabel,
        m: T,
        x: u8,
        size: u8,
        lo: u32,
        hi: u32,
        values: u32,
    },
    /// An instruction's fault with an exit code of its own (#GP(0), #DE).
    Fault { at: DynamicLabel, code: u32, fail: DynamicLabel },
    /// A store of instruction `ix` hit the rest of the block: it goes on at
    /// `back` where `jit_smc_check` finds the bytes still as translated
    /// but for the watched ones, else it leaves after the instruction, at
    /// `next`, with the flags in EBP (`dirty`) or a recorded operation's
    /// (`lazy`), through `join`.
    Smc {
        at: DynamicLabel,
        back: DynamicLabel,
        ix: usize,
        next: u32,
        dirty: bool,
        lazy: bool,
        join: DynamicLabel,
        values: u32,
    },
    /// Link `slot`'s guard didn't find its page in the TLB: if the link is
    /// made, `jit_fetch` looks the page up and the guard checks again from
    /// `back`, or a return within the page the code runs in goes on from
    /// `go`, else the link's `stub`. RDX is the block.
    Fetch {
        at: DynamicLabel,
        back: DynamicLabel,
        go: DynamicLabel,
        stub: DynamicLabel,
        slot: usize,
    },
    /// The instruction is done and stops the block after it with `code`:
    /// EIP on `next`.
    After { at: DynamicLabel, next: u32, code: u32, fail: DynamicLabel },
    /// `Uop::VFloat`'s operation `op` on XMM`a` and XMM`b` where the fast
    /// path can't run it: under the guest's MXCSR with every exception
    /// masked, the host's put back after it. An exception the guest
    /// doesn't mask goes to `bail`; anything else goes on at `back`.
    VFloat {
        at: DynamicLabel,
        back: DynamicLabel,
        bail: DynamicLabel,
        op: VFloatOp,
        scalar: bool,
        a: u8,
        b: u8,
    },
    /// Instruction `ix` runs through its handler after all (`Uop::Bail`),
    /// with the flags in EBP there (`dirty`), and goes on at `end`.
    /// The cached guest registers in `wb` go back into the CPU before the
    /// handler runs, and those in `reload` are loaded again after.
    /// With `leave`, the block stops after it (an `FpuGuard`'s).
    Bail { at: DynamicLabel, end: DynamicLabel, ix: usize, dirty: bool, wb: u8, reload: u8, leave: bool },
    /// An `FpuGuard` found CR0's EM or TS set, which is `bail`'s, or that
    /// registers may lack their double (`Cpu::fpu_late`): they are made,
    /// and the block goes on at `back`.
    Doubles { at: DynamicLabel, back: DynamicLabel, bail: DynamicLabel },
    /// A sum `Gen::fpu_sum` doesn't have inline: through the trampoline's
    /// routine (`Gen::fpu_sum_call`), then on at `back`.
    FpuSum {
        at: DynamicLabel,
        back: DynamicLabel,
        regs: [u8; 3],
        sub: bool,
        value: Option<(X, u32)>,
        values: u32,
    },
}

/// A conditional jump the block goes on after (`block::SIDE_EXITS`): its
/// way out where it is taken, at `at`, made after the block's code from
/// what was known at the jump: instruction `ix`, the commit of its
/// counter, the cached registers, where the flags are and the segments
/// loaded.
struct Side {
    at: DynamicLabel,
    ix: usize,
    taken: u32,
    commit: Option<(Gpr, T)>,
    cache: Cache,
    dirty: bool,
    loaded_segs: u8,
}

/// A conditional jump to instruction `to` later in the block
/// (`BlockData::target`), where taken: at `at`, made after the block's
/// code, the counts are brought to where they are at `to` but for the
/// instructions it skips, and the cached registers and flags to how the
/// code at `to` has them (`fall`, known once it is translated); then on at
/// `entry`. With what was known at the jump, as for a `Side`.
struct Merge {
    at: DynamicLabel,
    ix: usize,
    to: usize,
    commit: Option<(Gpr, T)>,
    cache: Cache,
    dirty: bool,
    synced: i32,
    fpu_cr0_checked: bool,
    fpu_has_doubles: bool,
    fpu_known: u8,
    fpu_doubles: u8,
    fpu_top: Option<u8>,
    fpu_rounding: Option<u8>,
    osfxsr_checked: bool,
    mmx: MmxKnown,
    /// Set where `to` is translated: where its code starts, and the
    /// counts, cached registers and flags there.
    entry: Option<(DynamicLabel, i32, Cache, bool)>,
}

/// What the code being generated knows the `Cpu` to hold after the MMX
/// instructions of the block, which then don't check or store it again.
/// Each keeps it so: a handler that runs one after all (`Gen::bail`)
/// leaves what its operations would, but for `late`, which the code sets
/// after it (`Slow::Bail`). An x87 instruction, EMMS and a handler's
/// instruction may change it, and forget it.
#[derive(Clone, Copy, Default)]
struct MmxKnown {
    /// The stack top is 0 and all registers are tagged valid.
    entered: bool,
    /// The MMn (bit n) that aren't stale (`f80::FpuRegs`), and of those
    /// the ones whose sign and exponent are all ones.
    fresh: u8,
    ones: u8,
    /// `Cpu::fpu_late` is set.
    late: bool,
}

impl MmxKnown {
    /// What holds in both.
    fn and(self, other: MmxKnown) -> MmxKnown {
        MmxKnown {
            entered: self.entered && other.entered,
            fresh: self.fresh & other.fresh,
            ones: self.ones & other.ones,
            late: self.late && other.late,
        }
    }
}

struct Gen<'a> {
    ops: Asm,
    data: &'a BlockData,
    data_ptr: i64,
    /// Per instruction: where it stops the block with the exit code in EAX
    /// (made where something jumps there), and how far the instruction
    /// count is brought up to date for it. The stops' way out.
    fail: Vec<Option<DynamicLabel>>,
    synced: Vec<i32>,
    fail_tail: DynamicLabel,
    /// Where the instruction being translated ends (made where something
    /// jumps there), and per instruction whether the flags are in EBP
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
    slow: Vec<Slow>,
    /// After a memory reference: its handle, and where its slow paths come
    /// back to, with a handle that may not be RAM's. A load or store of it
    /// right after uses the fast path's RAM address without checking it
    /// (see `Slow::Recheck`); anything else places the label first.
    ram_back: Option<(T, DynamicLabel)>,
    sides: Vec<Side>,
    merges: Vec<Merge>,
    /// Whether exits to a known EIP in the page may be linked, the stubs
    /// of the links used, and their jumps (`Code::sites`).
    link: bool,
    stubs: [Option<DynamicLabel>; LINKS],
    sites: Vec<(u8, u32)>,
    /// The way out of a return to none of the places its links lead to.
    return_miss: Option<DynamicLabel>,
    /// Where the iteration of a REP string instruction starts.
    rep_top: Option<DynamicLabel>,
    /// The offsets temporaries hold where the operations before made
    /// them constants (`Uop::Const`, or `Uop::Ea` of a displacement).
    known: [Option<u32>; 8],
    /// The memory operands that share a page lookup, and the role in that
    /// of the operation being translated.
    groups: super::group::Plan,
    role: Option<super::group::Role>,
    /// The instruction being translated.
    ix: usize,
    /// The flags live after each operation (`flags::plan`), and after the
    /// one being translated; the operations that record their operands
    /// instead of computing the flags only a fault or a store into the
    /// block needs (and whether the one being translated does), and per
    /// instruction whether the flags as it starts or ends are a recorded
    /// operation's, which the ways out there work out (`lazy_flags`). The
    /// instructions' ways out after that (see `fail`).
    live: Vec<Vec<u32>>,
    live_after: u32,
    record: Vec<Vec<bool>>,
    record_now: bool,
    lazy_start: Vec<bool>,
    lazy_end: Vec<bool>,
    /// Per instruction, whether the code may leave the block before it to
    /// have its pages looked up (`BlockData::next_page_exits`).
    next_page_exits: Vec<bool>,
    join: Vec<Option<DynamicLabel>>,
    /// What the code is translated for.
    env: super::Env,
    /// The guest's arithmetic flags are in EBP, not yet in the CPU (whose
    /// other flags are right). They go back into the CPU where anything
    /// else may read them: where the block leaves and before a handler.
    /// Per instruction, whether they are in EBP where it may stop, before
    /// it changes them; the execution loop puts them back then
    /// (`EXIT_FLAGS`).
    dirty: bool,
    dirty_at: Vec<bool>,
    /// The guest registers in host registers, and per instruction those
    /// that go back into the CPU where it stops the block.
    cache: Cache,
    wb_at: Vec<u8>,
    /// The segment registers loaded in the block so far (bits by `Seg`):
    /// their accesses are checked as if they weren't flat, and the block's
    /// links are only taken where the segments are flat as the block's
    /// environment has them.
    loaded_segs: u8,
    /// Whether an FPU instruction of the block has checked CR0's EM and TS,
    /// which don't change within it, and the registers ST(i) (bit i) known
    /// not to be empty where the code being generated runs: those an
    /// `FpuGuard` checked or the block pushed. In `fpu_doubles`, those known
    /// to hold a double and no more (`known_doubles`). A handler's call
    /// forgets them (it may be an FPU instruction's). `fpu_has_doubles`:
    /// that every register has its double there (`fpu_guard`).
    fpu_cr0_checked: bool,
    fpu_has_doubles: bool,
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
    /// Whether an SSE instruction of the block has checked CR4's OSFXSR,
    /// which doesn't change within it.
    osfxsr_checked: bool,
    mmx: MmxKnown,
    /// The host registers that hold FPU registers' doubles, per instruction
    /// those as it ends, and per operation the registers read after it.
    values: Values,
    values_end: Vec<Kept>,
    values_live: Vec<u8>,
    /// What `keep_values` gave numbers.
    kept: Vec<Kept>,
    /// `values_live` after the operation being translated.
    values_after: u8,
}

/// A translated block's code, where its links' stubs are in it, and how
/// far behind each instruction the instruction count is (`BlockData::lag`).
pub struct Code {
    pub bytes: Vec<u8>,
    /// Where in the code a block goes on once its count fits before the
    /// deadline (`Engine::run`).
    pub fits: usize,
    pub stubs: [Option<usize>; LINKS],
    /// The links' jumps, which go to their stubs: the link, and the jump's
    /// offset in the code (see `patch_link`).
    pub sites: Vec<(u8, u32)>,
    pub lag: Box<[u8]>,
    /// Where the code has the sum of its chunks' generations
    /// (`BlockData::sum_at`), and 0 (ARM64's `sum_lit`).
    pub sum: Option<[usize; 2]>,
}

/// The code memory is one piece, and all of a block's code is hot.
pub const PIECE: usize = usize::MAX;

impl Code {
    /// The bytes of the hot and the cold code (see `a64::Code::parts`).
    pub fn parts(&self) -> (usize, usize) {
        (self.bytes.len(), 0)
    }

    pub fn place(&mut self, _delta: usize) {}
}

/// Translate a block: each instruction's operations (`items[ix]`), or a
/// call of its interpreter handler (None). With `link`, exits to a known
/// EIP in the block's page go through its links.
///
/// The prologue checks that the block fits before the timer deadline and
/// that its bytes' chunks haven't been written since it was translated
/// (or if they have, that its bytes are still the same). Before each
/// handler call the instruction count is brought up to date, as devices
/// read the time from it; the count of executed instructions is worked out
/// from it (`JitCtx::executed`).
/// Blocks go on into the last 15 bytes of their page (see
/// `BlockData::in_tail`), with paging checking the TLB holds their page and
/// the next one, and their last instruction may run on into that
/// (`BlockData::crosses`).
pub const TAIL: bool = true;
/// It has the operations of segment loads, port I/O and STI.
pub const SYSTEM: bool = true;
/// Whether it has the loads of data segment registers in protected mode.
pub const SEGMENTS: bool = true;
/// And those of FPU instructions.
pub const FPU: bool = true;
/// Whether its blocks can be for one stack top (`BlockData::fpu_top`).
pub const KNOWN_TOP: bool = true;
/// And those of MMX and SSE instructions.
pub const SIMD: bool = true;

/// Point the link jump at `site` (`Code::sites`) at `to`.
pub fn patch_link(mem: &mut super::codemem::CodeMemory, site: *const u8, to: *const u8) {
    let rel = (to as isize - (site as isize + 4)) as i32;
    mem.patch(site, &rel.to_le_bytes());
}

/// Put `sum` into a block's code (`BlockData::sum_at`): the constant at
/// `at`, which the prologue compares with.
///
/// # Safety
/// `at` is such a constant in the code of a live block of a `CodeMemory`
/// that is `patchable`, and translated code runs on this thread alone, which
/// is in a helper called from behind the prologue.
pub unsafe fn patch_sum(at: usize, sum: u32) {
    unsafe { (at as *mut u32).write_unaligned(sum) };
}

pub fn block(data: &BlockData, items: &[Option<Vec<Uop>>], link: bool, env: super::Env) -> Code {
    let mut ops = Asm::new(0);
    let n = data.count();
    let (tail, deadline, revalidate, body) =
        (ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label(), ops.new_dynamic_label());
    let (limit, fail_tail) = (ops.new_dynamic_label(), ops.new_dynamic_label());
    let other_top = ops.new_dynamic_label();
    let targets = data.targets();
    let next_page_exits = data.next_page_exits(env.bits & super::ENV_PAGING != 0);
    let exits = data.exits_before(&next_page_exits);
    let plan = super::flags::plan(items, &targets, &exits);
    let values_live = super::values::live_after(items, |ix| targets[ix]);
    // (Only operands looked up in the TLB, see `Gen::memref`.)
    let looks_up = super::ENV_PAGING | super::ENV_A20;
    let groups = if env.bits & looks_up == looks_up {
        super::group::plan(items, &targets, uop_gprs)
    } else {
        super::group::Plan::default()
    };
    let mut g = Gen {
        ops,
        data,
        data_ptr: data as *const BlockData as i64,
        fail: vec![None; n],
        synced: vec![0; n],
        fail_tail,
        end: None,
        end_dirty: vec![false; n],
        tail,
        deadline,
        revalidate,
        limit,
        other_top,
        body,
        slow: Vec::new(),
        ram_back: None,
        sides: Vec::new(),
        merges: Vec::new(),
        link,
        stubs: [None; LINKS],
        sites: Vec::new(),
        return_miss: None,
        rep_top: None,
        known: [None; 8],
        groups,
        role: None,
        ix: 0,
        live: plan.live,
        live_after: 0,
        record: plan.record,
        record_now: false,
        lazy_start: plan.lazy_start,
        lazy_end: plan.lazy_end,
        next_page_exits,
        join: vec![None; n],
        env,
        // Blocks start with the flags in EBP, from the trampoline or the
        // block before.
        dirty: true,
        dirty_at: vec![false; n],
        cache: Cache { host: choose_cached(items), ..Cache::default() },
        wb_at: vec![0; n],
        loaded_segs: 0,
        fpu_cr0_checked: false,
        fpu_has_doubles: false,
        fpu_known: 0,
        fpu_doubles: 0,
        fpu_top: data.fpu_top,
        fpu_rounding: data.fpu_rounding,
        osfxsr_checked: false,
        mmx: MmxKnown::default(),
        values: Values::default(),
        values_end: if values_live.is_empty() { Vec::new() } else { vec![(Values::default(), None); n] },
        values_live,
        kept: Vec::new(),
        values_after: 0,
    };
    let (fits, sum) = g.prologue();
    g.fill_loop();
    let mut synced = 0;
    // Where the FPU instruction's operations start in `values_live`.
    let mut live_at = 0;
    for (ix, item) in items.iter().enumerate() {
        g.ix = ix;
        g.merge_here(synced);
        g.values.next_instruction();
        g.known = [None; 8];
        match item {
            None => {
                if ix as i32 > synced {
                    let d = ix as i32 - synced;
                    dynasm!(g.ops ; .arch x64 ; add QWORD [rbx + ICOUNT], d);
                    synced = ix as i32;
                }
                g.synced[ix] = synced;
                g.flags_back();
                g.dirty = false;
                // The handler reads and writes the registers in the CPU.
                g.writeback(g.cache.dirty);
                g.cache.dirty = 0;
                g.check_watched();
                g.check_next_page();
                g.fallback(ix as i32);
                g.fpu_known = 0;
                g.fpu_doubles = 0;
                g.fpu_top = None;
                g.fpu_rounding = None;
                g.values.forget();
                g.mmx = MmxKnown::default();
                g.cache.loaded = 0;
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
                    let d = ix as i32 - synced;
                    dynasm!(g.ops ; .arch x64 ; add QWORD [rbx + ICOUNT], d);
                    synced = ix as i32;
                }
                g.synced[ix] = synced;
                // A REP loop that sets flags keeps them in EBP from the
                // start: its later iterations' faults and a count of 0
                // find them there (`Uop::RepStart`).
                if super::flags::rep_sets_flags(uops) {
                    g.flags_ebp();
                }
                // Operations check what can fault before they change the
                // flags: they are as at the instruction's start there.
                g.dirty_at[ix] = g.dirty;
                let used = uops.iter().fold(0, |m, u| m | uop_gprs(u));
                g.preload(used);
                g.wb_at[ix] = g.cache.loaded;
                g.check_watched();
                g.check_next_page();
                g.check_values();
                // A register or constant a store takes goes before its
                // memory reference (neither has an effect it could see), so
                // that the store comes right after it (see `Gen::ram_back`).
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
                    g.role = g.groups.role(ix, k);
                    if fpu {
                        g.values_after = g.values_live[live_at + k];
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
                    *end = (g.values, g.fpu_top);
                }
                if let Some(end) = g.end.take() {
                    dynasm!(g.ops ; .arch x64 ; =>end);
                }
                if port {
                    // The port access asked for the block to stop after it.
                    let next = data.eips[ix].wrapping_add(data.instrs[ix].len() as u32) as i32;
                    let fail = g.fail();
                    let flags = if g.dirty { EXIT_FLAGS } else { 0 } as i32;
                    dynasm!(g.ops
                        ; .arch x64
                        ; movzx eax, BYTE [r12 + CTX_AFTER]
                        ; test eax, eax
                        ; jz >go_on
                        ; mov BYTE [r12 + CTX_AFTER], 0
                        ; mov DWORD [rbx + EIP], next
                        ; or eax, flags
                        ; jmp =>fail
                        ; go_on:
                    );
                }
                if uops
                    .iter()
                    .any(|u| matches!(u, Uop::Store { .. } | Uop::VStore { .. }))
                {
                    // A store hit the rest of the block: leave after this
                    // instruction, unless it changed only watched bytes.
                    let (at, back) = (g.ops.new_dynamic_label(), g.ops.new_dynamic_label());
                    let next = data.eips[ix].wrapping_add(data.instrs[ix].len() as u32);
                    g.fail();
                    let join = *g.join[ix].get_or_insert_with(|| g.ops.new_dynamic_label());
                    dynasm!(g.ops ; .arch x64 ; cmp BYTE [r12 + CTX_SMC], 0 ; jne =>at ; =>back);
                    let (dirty, lazy) = (g.dirty, g.lazy_end[ix]);
                    let values = g.keep_values();
                    g.slow.push(Slow::Smc {
                        at,
                        back,
                        ix,
                        next,
                        dirty,
                        lazy,
                        join,
                        values,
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
    // jumps here has put the flags back.
    dynasm!(g.ops ; .arch x64 ; =>tail);
    g.dirty = false;
    g.cache.dirty = 0;
    g.leave(None, 0, false);
    // The conditional jumps the block went on after, where taken.
    for (k, side) in std::mem::take(&mut g.sides).into_iter().enumerate() {
        dynasm!(g.ops ; .arch x64 ; =>side.at);
        (g.ix, g.cache, g.dirty, g.loaded_segs) = (side.ix, side.cache, side.dirty, side.loaded_segs);
        g.taken(side.taken, side.commit, SIDE_LINK + k);
    }
    for merge in std::mem::take(&mut g.merges) {
        g.jump_in(merge);
    }
    // (What the slow paths run for is long past.)
    g.fpu_top = None;
    g.fpu_rounding = None;
    g.epilogue();
    let stubs = g.stubs.map(|s| s.map(|l| g.ops.labels().resolve_dynamic(l).expect("stub").0));
    let lag = g.synced.iter().enumerate().map(|(ix, &synced)| (ix as i32 - synced) as u8).collect();
    let sites = std::mem::take(&mut g.sites);
    Code { bytes: g.ops.finalize().expect("block"), fits, stubs, sites, lag, sum }
}

impl Gen<'_> {
    /// Every EIP is in CS's limit while the block runs: only its last
    /// instruction can load CS.
    fn cs_4g(&self) -> bool {
        self.env.bits & super::ENV_CS_4G != 0
    }

    /// Returns `Code::fits` and `Code::sum`.
    fn prologue(&mut self) -> (usize, Option<[usize; 2]>) {
        let data = self.data;
        let n = data.count() as i32;
        let (deadline, revalidate, body) = (self.deadline, self.revalidate, self.body);
        let data_ptr = self.data_ptr;
        let limit = self.limit;
        dynasm!(self.ops
            ; .arch x64
            ; mov rax, QWORD [rbx + ICOUNT]
            ; add rax, n
            ; cmp rax, QWORD [rbx + DEADLINE]
            ; ja =>deadline
        );
        let fits = self.ops.offset().0;
        if let Some(word) = self.env.profile {
            // The profiler's sampler sees the block from here on, one
            // entered at `fits` too.
            let at = &crate::profile::WORD as *const _ as i64;
            dynasm!(self.ops
                ; .arch x64
                ; mov rax, QWORD word as i64
                ; mov rcx, QWORD at
                ; mov QWORD [rcx], rax
            );
        }
        if !self.cs_4g() {
            dynasm!(self.ops
                ; .arch x64
                ; cmp DWORD [rbx + seg_field(Seg::CS, layout::SEG_LIMIT)], data.limit_need as i32
                ; jb =>limit
            );
        }
        if let Some(top) = data.fpu_top {
            let other = self.other_top;
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_TOP], top as i8 ; jne =>other);
            if let Some(rounding) = data.fpu_rounding {
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp BYTE [rbx + FPU_CONTROL + 1], rounding as i8
                    ; jne =>other
                );
            }
        }
        dynasm!(self.ops
            ; .arch x64
            ; mov rcx, QWORD [r12 + CTX_PAGE_GEN]
            ; mov eax, DWORD [rcx + (data.chunk_first * 4) as i32]
        );
        for chunk in data.chunk_first + 1..=data.chunk_last {
            dynasm!(self.ops ; .arch x64 ; add eax, DWORD [rcx + (chunk * 4) as i32]);
        }
        if data.next_len != 0 {
            let chunk = data.next >> crate::bus::GEN_SHIFT;
            dynasm!(self.ops ; .arch x64 ; add eax, DWORD [rcx + (chunk * 4) as i32]);
        }
        // The sum they had is in the code where that can be changed later:
        // the block's data is in a cache line of its own.
        let sum = if self.env.patch {
            dynasm!(self.ops ; .arch x64 ; cmp eax, DWORD data.gen_sum as i32);
            Some([self.ops.offset().0 - 4, 0])
        } else {
            dynasm!(self.ops ; .arch x64 ; mov rdx, QWORD data_ptr ; cmp eax, DWORD [rdx + DATA_GEN_SUM]);
            None
        };
        dynasm!(self.ops
            ; .arch x64
            ; jne =>revalidate
            ; =>body
        );
        (fits, sum)
    }

    /// Where the instruction being translated stops the block, with the
    /// exit code in EAX.
    fn fail(&mut self) -> DynamicLabel {
        let ops = &mut self.ops;
        *self.fail[self.ix].get_or_insert_with(|| ops.new_dynamic_label())
    }

    /// Where the instruction being translated ends.
    fn end(&mut self) -> DynamicLabel {
        let ops = &mut self.ops;
        *self.end.get_or_insert_with(|| ops.new_dynamic_label())
    }

    /// A label that stops the block after the instruction being translated
    /// (EIP at the next one), for STI and POPF to jump to.
    fn stop_after(&mut self) -> DynamicLabel {
        let data = self.data;
        let next = data.eips[self.ix].wrapping_add(data.instrs[self.ix].len() as u32);
        let at = self.ops.new_dynamic_label();
        let fail = self.fail();
        let code = EXIT_AFTER | if self.dirty { EXIT_FLAGS } else { 0 };
        self.slow.push(Slow::After { at, next, code, fail });
        at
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
            let phys = (data.phys as usize + w) as i32;
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [r13 + phys], data.bytes[w] as i8 ; jne =>at);
        }
    }

    /// Leave the block before the instruction being translated if it is in
    /// its page's last 15 bytes, paging is on and the TLB doesn't hold its
    /// page (which a read before it in the block may have pushed out) and
    /// the next one (the linear address of CS:EIP's page + 1000h): the
    /// interpreter's fetch looks both up, and may walk the page tables for
    /// them, for such an instruction. Where the TLB holds them, the lookups
    /// change nothing. It also leaves where the TLB now has its page
    /// elsewhere than the block's bytes were read from: the fetch, no
    /// longer in the window, finds other bytes there.
    ///
    /// An instruction that runs on into the next page (`BlockData::crosses`)
    /// also leaves where the TLB maps that page elsewhere than its bytes
    /// were read from, or where an instruction before it in the block may
    /// have written to the chunk of its bytes there: the stores' check
    /// (`rest`) covers only the block's own page.
    fn check_next_page(&mut self) {
        let data = self.data;
        let paging = self.env.bits & super::ENV_PAGING != 0;
        let (crosses, written) = (data.crosses(self.ix), data.next_written(self.ix));
        if !self.next_page_exits[self.ix] {
            return;
        }
        let at = self.fault_exit(EXIT_NEXT_PAGE);
        if paging {
            let set = if self.env.bits & super::ENV_USER != 0 { layout::TLB_SET as i32 } else { 0 };
            let entry = set * TLB_ENTRY;
            let tag = entry + layout::TLB_READ_TAG as i32;
            let own = (data.phys & !0xFFF) as i32;
            dynasm!(self.ops
                ; .arch x64
                ; mov eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
                ; add eax, data.eips[self.ix] as i32
                ; shr eax, 12
                ; mov edx, eax
                ; and edx, (layout::TLB_SET - 1) as i32
                ; shl edx, TLB_ENTRY_SHIFT
                ; inc eax
                ; cmp eax, DWORD [rbx + rdx + TLB + tag]
                ; jne =>at
                ; cmp DWORD [rbx + rdx + TLB + entry + layout::TLB_PHYS as i32], own
                ; jne =>at
                // (EAX is the next page's number, but at the top of memory.)
                ; and eax, 0xF_FFFF
                ; mov edx, eax
                ; and edx, (layout::TLB_SET - 1) as i32
                ; shl edx, TLB_ENTRY_SHIFT
                ; inc eax
                ; cmp eax, DWORD [rbx + rdx + TLB + tag]
                ; jne =>at
            );
            if crosses {
                let phys = entry + layout::TLB_PHYS as i32;
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp DWORD [rbx + rdx + TLB + phys], data.next as i32
                    ; jne =>at
                );
            }
        }
        if written {
            let (data_ptr, chunk) = (self.data_ptr, (data.next >> crate::bus::GEN_SHIFT) as i32);
            dynasm!(self.ops
                ; .arch x64
                ; mov rax, QWORD [r12 + CTX_PAGE_GEN]
                ; mov eax, DWORD [rax + chunk * 4]
                ; mov rdx, QWORD data_ptr
                ; cmp eax, DWORD [rdx + DATA_NEXT_GEN]
                ; jne =>at
            );
        }
    }

    /// Run instruction `ix` through its handler.
    fn fallback(&mut self, ix: i32) {
        let data_ptr = self.data_ptr;
        let fail = self.fail();
        let (func, what) = fallback_of(self.data, ix as usize);
        dynasm!(self.ops
            ; .arch x64
            ; mov rdi, rbx
            ; mov rsi, r12
            ; mov rdx, QWORD data_ptr
            ; mov ecx, what as i32
            ; call QWORD [r12 + func]
            ; test eax, eax
            ; jnz =>fail
        );
    }

    /// Where the block is a loop that fills memory, have its iterations
    /// done at once (`jit_fill`) where many are left, before the code runs
    /// the rest. No guest register is in a host register yet, and the
    /// flags are in EBP.
    fn fill_loop(&mut self) {
        let Some(fill) = &self.data.fill else { return };
        let data_ptr = self.data_ptr;
        let (up, least) = fill.gate();
        let counter = gpr_offset(Gpr::dword(fill.counter));
        let ops = &mut self.ops;
        match (fill.limit, up) {
            (Value::Imm(v), true) => dynasm!(ops
                ; .arch x64
                ; mov eax, v as i32
                ; sub eax, DWORD [rbx + counter]
            ),
            (Value::Imm(v), false) => dynasm!(ops
                ; .arch x64
                ; mov eax, DWORD [rbx + counter]
                ; sub eax, v as i32
            ),
            (Value::Reg(r), true) => dynasm!(ops
                ; .arch x64
                ; mov eax, DWORD [rbx + gpr_offset(Gpr::dword(r))]
                ; sub eax, DWORD [rbx + counter]
            ),
            (Value::Reg(r), false) => dynasm!(ops
                ; .arch x64
                ; mov eax, DWORD [rbx + counter]
                ; sub eax, DWORD [rbx + gpr_offset(Gpr::dword(r))]
            ),
        }
        dynasm!(ops
            ; .arch x64
            ; cmp eax, least as i32
            ; jb >few
            ; mov rdx, QWORD data_ptr
            ; cmp BYTE [rdx + DATA_FILL_SKIP], 0
            ; je >ask
            ; dec BYTE [rdx + DATA_FILL_SKIP]
            ; jmp >few
            ; ask:
            ; mov rdi, rbx
            ; mov rsi, r12
            ; mov ecx, ebp
            ; call QWORD [r12 + CTX_FILL]
            ; mov ebp, eax
            ; few:
        );
    }

    /// The stubs that leave the block from an instruction, and the slow
    /// paths.
    fn epilogue(&mut self) {
        let data_ptr = self.data_ptr;
        // The prologue's ways out: nothing ran.
        let (deadline, revalidate, limit, body) = (self.deadline, self.revalidate, self.limit, self.body);
        dynasm!(self.ops
            ; .arch x64
            ; =>deadline
            ; mov eax, (EXIT_DEADLINE | EXIT_FLAGS) as i32
            ; mov rdx, QWORD data_ptr
            ; jmp QWORD [r12 + CTX_EXIT]
        );
        if !self.cs_4g() {
            dynasm!(self.ops
                ; .arch x64
                ; =>limit
                ; mov eax, (EXIT_LIMIT | EXIT_FLAGS) as i32
                ; mov rdx, QWORD data_ptr
                ; jmp QWORD [r12 + CTX_EXIT]
            );
        }
        // (A prologue with the sum in its code hasn't loaded the data's
        // address.)
        dynasm!(self.ops
            ; .arch x64
            ; =>revalidate
            ; mov rdi, rbx
            ; mov rsi, r12
            ; mov rdx, QWORD data_ptr
            ; call QWORD [r12 + CTX_REVALIDATE]
            ; test eax, eax
            ; jz =>body
            ; mov eax, (EXIT_STALE | EXIT_FLAGS) as i32
            ; mov rdx, QWORD data_ptr
            ; jmp QWORD [r12 + CTX_EXIT]
        );
        if self.data.fpu_top.is_some() {
            let other = self.other_top;
            dynasm!(self.ops
                ; .arch x64
                ; =>other
                ; mov eax, (EXIT_TOP | EXIT_FLAGS) as i32
                ; mov rdx, QWORD data_ptr
                ; jmp QWORD [r12 + CTX_EXIT]
            );
        }
        // The links' stubs: back to the execution loop to be linked.
        let misses = self.return_miss.map(|miss| (RETURN_MISS, miss));
        for (k, stub) in self.stubs.iter().copied().enumerate().filter_map(|(k, s)| Some((k, s?))).chain(misses) {
            dynasm!(self.ops
                ; .arch x64
                ; =>stub
                ; mov eax, (EXIT_UNLINKED | EXIT_FLAGS | (k as u32) << 8) as i32
                ; jmp QWORD [r12 + CTX_EXIT]
            );
        }
        // An instruction stopped the block: the exit code gets its index,
        // and whether the flags are in EBP, and the execution loop counts
        // it (see `BlockData::lag`).
        let fail_tail = self.fail_tail;
        for (ix, label) in self.fail.clone().into_iter().enumerate() {
            if let Some(label) = label {
                dynasm!(self.ops ; .arch x64 ; =>label);
                if self.lazy_start[ix] {
                    // The flags as the instruction starts are a recorded
                    // operation's.
                    self.lazy_flags();
                }
                if let Some(join) = self.join[ix] {
                    dynasm!(self.ops ; .arch x64 ; =>join);
                }
                // The cached registers as the instruction left them: it
                // changes none before it may fault.
                self.writeback(self.wb_at[ix]);
                let bits = (ix as u32) << 8 | if self.dirty_at[ix] { EXIT_FLAGS } else { 0 };
                if bits != 0 {
                    dynasm!(self.ops ; .arch x64 ; or eax, bits as i32);
                }
                dynasm!(self.ops ; .arch x64 ; jmp =>fail_tail);
            }
        }
        if self.fail.iter().any(Option::is_some) || self.slow.iter().any(|s| matches!(s, Slow::Bail { .. })) {
            dynasm!(self.ops
                ; .arch x64
                ; =>fail_tail
                ; mov rdx, QWORD data_ptr
                ; jmp QWORD [r12 + CTX_EXIT]
            );
        }
        for slow in std::mem::take(&mut self.slow) {
            match slow {
                Slow::MemRef { at, dev, back, t, desc, fail, addr, thunk, values } => {
                    let tail = self.ops.new_dynamic_label();
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>dev
                    );
                    if addr != RAX {
                        dynasm!(self.ops ; .arch x64 ; mov eax, Rd(addr));
                    }
                    if thunk == Thunk::Dev {
                        // What `Thunk::Dev` answers for an operand at 1 MB
                        // or above within one page, without the call: the
                        // physical address with `DEV_BIT` (the upper
                        // memory, which is RAM, is all below 1 MB).
                        // Software renderers draw into the VESA frame
                        // buffer a pixel at a time, and every pixel's
                        // store comes here.
                        const _: () = assert!(DEV_BIT == 32 && UPPER_RAM.end as u32 <= EXTENDED);
                        let size = (desc >> 4 & 31) as i32;
                        if size > 1 {
                            dynasm!(self.ops
                                ; .arch x64
                                ; mov ecx, eax
                                ; and ecx, 0xFFF
                                ; cmp ecx, 0x1000 - size
                                ; ja BYTE >call
                            );
                        }
                        dynasm!(self.ops
                            ; .arch x64
                            ; cmp eax, EXTENDED as i32
                            ; jb BYTE >call
                            ; mov Rd(r(t)), eax
                            ; bts Rq(r(t)), 32
                            ; jmp =>back
                            ; call:
                        );
                    }
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov edx, Rd(r(t))
                        ; mov ecx, desc as i32
                        ; call QWORD [BYTE r12 + thunk.slot()]
                        ; jmp =>tail
                        ; =>at
                        ; mov edx, Rd(r(t))
                        ; mov ecx, desc as i32
                        ; call QWORD [BYTE r12 + Thunk::MemRef.slot()]
                        ; =>tail
                        ; test rax, rax
                        ; js >fault
                        ; mov Rq(r(t)), rax
                    );
                    self.load_again(values);
                    dynasm!(self.ops
                        ; .arch x64
                        ; jmp =>back
                        ; fault:
                        ; mov eax, EXIT_FAULT as i32
                        ; jmp =>fail
                    );
                }
                Slow::Recheck { at, m, slow, ram } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; cmp Rq(r(m)), RAM_HANDLES
                        ; ja =>slow
                        ; jmp =>ram
                    );
                }
                Slow::Lookup { at, back, dev, addr, size, write, clear } => {
                    dynasm!(self.ops ; .arch x64 ; =>at);
                    if let Some(mark) = clear {
                        dynasm!(self.ops ; .arch x64 ; mov BYTE [r12 + mark], 0);
                    }
                    if size == 0 {
                        dynasm!(self.ops ; .arch x64 ; jmp =>dev);
                    } else {
                        self.lookup(addr, (0, size as i32 - 1), write, dev, None);
                        dynasm!(self.ops ; .arch x64 ; jmp =>back);
                    }
                }
                Slow::Load { at, back, dst, m, size, values } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov rdx, Rq(r(m))
                        ; mov ecx, size as i32
                        ; call QWORD [BYTE r12 + Thunk::Load.slot()]
                        ; mov Rd(r(dst)), eax
                    );
                    self.load_again(values);
                    dynasm!(self.ops ; .arch x64 ; jmp =>back);
                }
                Slow::Fetch { at, back, go, stub, slot } => {
                    let off = slot as i32 * 8;
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov rax, QWORD [rdx + DATA_LINKS + off]
                        ; cmp rax, QWORD [rdx + DATA_STUBS + off]
                        ; je =>stub
                        // (Twice, for the stack's alignment.)
                        ; push rdx
                        ; push rdx
                    );
                    self.save_for_call();
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov ecx, slot as i32
                        ; mov rdi, rbx
                        ; mov rsi, r12
                        ; call QWORD [r12 + CTX_FETCH]
                    );
                    self.restore_after_call();
                    dynasm!(self.ops
                        ; .arch x64
                        ; pop rdx
                        ; pop rdx
                        ; cmp eax, FETCH_CHECK as i32
                        ; je =>back
                        ; ja =>go
                        ; jmp =>stub
                    );
                }
                Slow::Smc {
                    at,
                    back,
                    ix,
                    next,
                    dirty,
                    lazy,
                    join,
                    values,
                } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov rdx, QWORD data_ptr
                        ; mov ecx, ix as i32
                        ; call QWORD [BYTE r12 + Thunk::SmcCheck.slot()]
                        ; test eax, eax
                    );
                    if values == 0 {
                        dynasm!(self.ops ; .arch x64 ; jz =>back);
                    } else {
                        dynasm!(self.ops ; .arch x64 ; jnz >leave);
                        self.load_again(values);
                        dynasm!(self.ops ; .arch x64 ; jmp =>back ; leave:);
                    }
                    dynasm!(self.ops ; .arch x64 ; mov DWORD [rbx + EIP], next as i32);
                    // The call returned EXIT_SMC, or EXIT_AFTER where only
                    // the time is up.
                    if dirty {
                        dynasm!(self.ops ; .arch x64 ; or eax, EXIT_FLAGS as i32);
                    }
                    if lazy {
                        // The flags after the instruction are a recorded
                        // operation's.
                        self.lazy_flags();
                    }
                    dynasm!(self.ops ; .arch x64 ; jmp =>join);
                }
                Slow::Fault { at, code, fail } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov eax, code as i32
                        ; jmp =>fail
                    );
                }
                Slow::After { at, next, code, fail } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov DWORD [rbx + EIP], next as i32
                        ; mov eax, code as i32
                        ; jmp =>fail
                    );
                }
                Slow::VFloat { at, back, bail, op, scalar, a, b } => {
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; mov eax, DWORD [rbx + MXCSR]
                        ; and eax, 0xFFC0
                        ; or eax, 0x1F80
                        ; mov DWORD [r12 + CTX_MXCSR], eax
                        ; ldmxcsr [r12 + CTX_MXCSR]
                    );
                    self.vfloat_op(op, scalar, a, b);
                    dynasm!(self.ops
                        ; .arch x64
                        ; stmxcsr [r12 + CTX_MXCSR]
                        ; ldmxcsr [r12 + CTX_MXCSR + 4]
                        ; mov eax, DWORD [r12 + CTX_MXCSR]
                        ; and eax, 0x3F
                        ; jz =>back
                        // The exceptions raised that the guest doesn't mask.
                        ; mov ecx, DWORD [rbx + MXCSR]
                        ; shr ecx, 7
                        ; not ecx
                        ; and ecx, eax
                        ; jnz =>bail
                        ; or DWORD [rbx + MXCSR], eax
                        ; jmp =>back
                    );
                }
                Slow::FpuSum { at, back, regs, sub, value, values } => {
                    dynasm!(self.ops ; .arch x64 ; =>at);
                    self.fpu_sum_call(regs, sub, value);
                    self.load_again(values);
                    dynasm!(self.ops ; .arch x64 ; jmp =>back);
                }
                Slow::Bail { at, end, ix, dirty, wb, reload, leave } => {
                    // As a handler's call in the block, but with the
                    // instruction count put back after it, as the code on
                    // from `end` has it. A stop leaves the flags and
                    // registers the handler left in the CPU.
                    let lag = ix as i32 - self.synced[ix];
                    dynasm!(self.ops ; .arch x64 ; =>at);
                    self.writeback(wb);
                    self.dirty = dirty;
                    self.flags_back();
                    if lag > 0 {
                        dynasm!(self.ops ; .arch x64 ; add QWORD [rbx + ICOUNT], lag);
                    }
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov rdi, rbx
                        ; mov rsi, r12
                        ; mov rdx, QWORD data_ptr
                        ; mov ecx, ix as i32
                        ; call QWORD [r12 + CTX_FALLBACK]
                    );
                    if lag > 0 {
                        dynasm!(self.ops ; .arch x64 ; sub QWORD [rbx + ICOUNT], lag);
                    }
                    dynasm!(self.ops ; .arch x64 ; test eax, eax ; jnz >stop);
                    if leave {
                        // The instruction is done: the execution loop goes on.
                        dynasm!(self.ops ; .arch x64 ; mov eax, EXIT_AFTER as i32 ; jmp >stop);
                    } else if super::simd::mm_op(&self.data.instrs[ix], 0).is_some() {
                        // The handler made MMn's double and left the flag
                        // alone, but the code from `end` on counts on it
                        // being set, as `vset` leaves it (`MmxKnown::late`).
                        dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + FPU_LATE], 1);
                    }
                    if self.end_dirty[ix] {
                        dynasm!(self.ops ; .arch x64 ; mov ebp, DWORD [rbx + FLAGS]);
                    }
                    self.load_cached(reload);
                    if !leave && let Some(&end) = self.values_end.get(ix) {
                        self.load_kept(end);
                    }
                    let fail_tail = self.fail_tail;
                    dynasm!(self.ops
                        ; .arch x64
                        ; jmp =>end
                        ; stop:
                        ; or eax, (ix as i32) << 8
                        ; jmp =>fail_tail
                    );
                }
                Slow::Doubles { at, back, bail } => {
                    let make: extern "sysv64" fn(*mut crate::cpu::Cpu) = make_doubles;
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; test BYTE [rbx + CR0], EM_TS
                        ; jnz =>bail
                    );
                    push_live(&mut self.ops);
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov rdi, rbx
                        ; mov rax, QWORD make as usize as i64
                        ; call rax
                    );
                    pop_live(&mut self.ops);
                    dynasm!(self.ops ; .arch x64 ; jmp =>back);
                }
                Slow::Store { at, back, m, src, thunk, lo, hi, values } => {
                    dynasm!(self.ops ; .arch x64 ; =>at);
                    self.thunk_store(thunk, m, src, lo, hi);
                    self.load_again(values);
                    dynasm!(self.ops ; .arch x64 ; jmp =>back);
                }
                Slow::VStore {
                    at,
                    back,
                    m,
                    x,
                    size,
                    lo,
                    hi,
                    values,
                } => {
                    // The calls into Rust don't keep the XMM registers, so
                    // the bytes go on the stack first (16 keeps it
                    // aligned). Below 1 MB (the VGA's planes, which
                    // `Thunk::Store4` writes inline) they go a dword at a
                    // time without asking first.
                    let run = if size == 8 { Thunk::StoreRun8 } else { Thunk::StoreRun16 };
                    dynasm!(self.ops
                        ; .arch x64
                        ; =>at
                        ; sub rsp, 16
                        ; movups [rsp], Rx(x)
                        // (RAM's handles don't have `DEV_BIT`.)
                        ; bt Rq(r(m)), DEV_BIT as i8
                        ; jnc >dwords
                        ; cmp Rd(r(m)), EXTENDED as i32
                        ; jb >dwords
                        ; mov rdx, Rq(r(m))
                        ; mov rcx, rsp
                        ; call QWORD [BYTE r12 + run.slot()]
                        ; test eax, eax
                        ; jnz >done
                        ; dwords:
                    );
                    for i in 0..size as i32 / 4 {
                        // (The thunk changes RAX.)
                        self.rest_into_rax(lo, hi);
                        dynasm!(self.ops
                            ; .arch x64
                            ; lea rdx, [Rq(r(m)) + 4 * i]
                            ; mov ecx, DWORD [rsp + 4 * i]
                            ; call QWORD [BYTE r12 + Thunk::Store4.slot()]
                        );
                    }
                    dynasm!(self.ops
                        ; .arch x64
                        ; done:
                        ; add rsp, 16
                    );
                    self.load_again(values);
                    dynasm!(self.ops ; .arch x64 ; jmp =>back);
                }
            }
        }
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
            dynasm!(self.ops
                ; .arch x64
                ; cmp WORD [rbx + seg_field(seg, layout::SEG_ATTR)], layout::AR_DATA_RW_V86 as i16
                ; jne =>at
                ; cmp DWORD [rbx + seg_field(seg, layout::SEG_LIMIT)], 0xFFFF
                ; jne =>at
            );
            self.bail_load(at, leave);
            return;
        }
        dynasm!(self.ops
            ; .arch x64
            ; cmp BYTE [rbx + seg_field(seg, layout::SEG_ATTR)], layout::AR_DATA_RW as i8
            ; jne =>at
            ; cmp BYTE [rbx + seg_field(seg, layout::SEG_RIGHTS)], (layout::RIGHT_READ | layout::RIGHT_WRITE) as i8
            ; jne =>at
            ; cmp DWORD [rbx + seg_field(seg, layout::SEG_LO)], 0
            ; jne =>at
            ; cmp DWORD [rbx + seg_field(seg, layout::SEG_HI)], -1
        );
        match sel {
            None => dynasm!(self.ops ; .arch x64 ; je =>at),
            Some(_) if self.big_load(seg) => dynasm!(self.ops ; .arch x64 ; jne =>at),
            Some(t) => dynasm!(self.ops
                ; .arch x64
                ; jne >plain
                ; cmp DWORD [rbx + seg_field(seg, layout::SEG_BASE)], 0
                ; je =>at
                ; test Rw(r(t)), Rw(r(t))
                ; jz =>at
                ; plain:
            ),
        }
        self.bail_load(at, leave);
    }

    /// Whether the block's environment has segment register `seg` big
    /// (a 4 GB limit) in real mode: a load there keeps the limit and
    /// changes the base, which makes the segment flat (base 0) or not.
    fn big_load(&self, seg: Seg) -> bool {
        let bits = self.env.bits;
        bits & super::ENV_V86 == 0 && bits & super::ENV_BIG << seg as u32 != 0
    }

    /// After a load of big segment register `seg` in real mode, with its
    /// new base in EAX: whether it is flat now goes into the context, as
    /// `jit_load_seg` notes it, and the rest of the block checks its
    /// accesses as a segment's that isn't flat, taking its links only
    /// where the segments are flat as they were (`check_flat`).
    fn note_big_load(&mut self, seg: Seg) {
        let bit = (super::ENV_FLAT << seg as u32) as i32;
        dynasm!(self.ops
            ; .arch x64
            ; mov ecx, DWORD [r12 + CTX_FLAT]
            ; and ecx, !bit
            ; test eax, eax
            ; jnz >based
            ; or ecx, bit
            ; based:
            ; mov DWORD [r12 + CTX_FLAT], ecx
        );
        self.loaded_segs |= 1 << seg as u8;
    }

    /// The handler's call for `real_load`'s instruction at `at`.
    fn bail_load(&mut self, at: DynamicLabel, leave: bool) {
        let end = self.end();
        let (wb, reload) = (self.cache.dirty, self.cache.loaded);
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave });
    }

    /// A store's slow path: ECX the value, RDX the handle and RAX the
    /// block's bytes after the instruction for `thunk`.
    fn thunk_store(&mut self, thunk: Thunk, m: T, src: T, lo: u32, hi: u32) {
        self.rest_into_rax(lo, hi);
        dynasm!(self.ops
            ; .arch x64
            ; mov rdx, Rq(r(m))
            ; mov ecx, Rd(r(src))
            ; call QWORD [BYTE r12 + thunk.slot()]
        );
    }

    /// RAX = the block's bytes after the instruction (`rest`) as the store
    /// thunks take them: `lo | hi << 32`.
    fn rest_into_rax(&mut self, lo: u32, hi: u32) {
        if lo == 0 && hi == 0 {
            dynasm!(self.ops ; .arch x64 ; xor eax, eax);
        } else {
            let rest = (lo as u64 | (hi as u64) << 32) as i64;
            dynasm!(self.ops ; .arch x64 ; mov rax, QWORD rest);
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
            // (It only reads t, for the `MemRef` after it.)
            Uop::BailMisaligned { .. } => self.known = known,
            _ => {}
        }
        match *uop {
            Uop::Get { t, r: g } => self.get_into(r(t), g),
            Uop::Set { r: g, t } => self.set_from(g, r(t), RAX),
            Uop::Const { t, v } => dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), v as i32),
            Uop::LoadCode { t, phys, size, signed } => {
                let (t, at) = (r(t), phys as i32);
                match (size, signed) {
                    (1, false) => dynasm!(self.ops ; .arch x64 ; movzx Rd(t), BYTE [r13 + at]),
                    (1, true) => dynasm!(self.ops ; .arch x64 ; movsx Rd(t), BYTE [r13 + at]),
                    (2, false) => dynasm!(self.ops ; .arch x64 ; movzx Rd(t), WORD [r13 + at]),
                    (2, true) => dynasm!(self.ops ; .arch x64 ; movsx Rd(t), WORD [r13 + at]),
                    _ => dynasm!(self.ops ; .arch x64 ; mov Rd(t), DWORD [r13 + at]),
                }
            }
            Uop::Copy { dst, src } => dynasm!(self.ops ; .arch x64 ; mov Rd(r(dst)), Rd(r(src))),
            Uop::AddConst { t, v, size } => {
                let t = r(t);
                if size == 8 {
                    debug_assert!(v < 4096);
                    dynasm!(self.ops ; .arch x64 ; add Rq(t), v as i32);
                } else {
                    dynasm!(self.ops ; .arch x64 ; add Rd(t), v as i32);
                }
                if size == 2 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t));
                }
            }
            Uop::SarConst { t, count } => dynasm!(self.ops ; .arch x64 ; sar Rd(r(t)), count as i8),
            Uop::AddDir { t, step, size } => {
                const DF: i32 = 0x400;
                let t = r(t);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, step as i32
                    ; test DWORD [rbx + FLAGS], DF
                    ; jz >up
                    ; neg eax
                    ; up:
                    ; add Rd(t), eax
                );
                if size == 2 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t));
                }
            }
            Uop::AddShifted {
                t,
                src,
                shift,
                size,
            } => {
                let (t, src) = (r(t), r(src));
                // (LEA changes no flags; the 64-bit sum's low dword is
                // the 32-bit one.)
                match shift {
                    0 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(src)]),
                    1 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(src) * 2]),
                    2 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(src) * 4]),
                    _ => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(src) * 8]),
                }
                if size == 2 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t));
                }
            }
            Uop::Extend { t, from, signed } => {
                let t = r(t);
                match (from, signed) {
                    (1, false) => dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rb(t)),
                    (1, true) => dynasm!(self.ops ; .arch x64 ; movsx Rd(t), Rb(t)),
                    (_, false) => dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t)),
                    (_, true) => dynasm!(self.ops ; .arch x64 ; movsx Rd(t), Rw(t)),
                }
            }
            Uop::Ea { t, base, index, scale, disp, a32 } => {
                let t = r(t);
                match base {
                    Some(b) => {
                        let h = match self.cached(b.index) {
                            Some(h) if b.size == 4 => h,
                            _ => {
                                self.get_into(RAX, b);
                                RAX
                            }
                        };
                        dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(h) + disp as i32]);
                    }
                    None => dynasm!(self.ops ; .arch x64 ; mov Rd(t), disp as i32),
                }
                if let Some(i) = index {
                    match self.cached(i.index) {
                        Some(h) if i.size == 4 => match scale {
                            1 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(h)]),
                            2 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(h) * 2]),
                            4 => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(h) * 4]),
                            _ => dynasm!(self.ops ; .arch x64 ; lea Rd(t), [Rq(t) + Rq(h) * 8]),
                        },
                        _ => {
                            self.get_into(RAX, i);
                            if scale > 1 {
                                dynasm!(self.ops ; .arch x64 ; shl eax, scale.trailing_zeros() as i8);
                            }
                            dynasm!(self.ops ; .arch x64 ; add Rd(t), eax);
                        }
                    }
                }
                if !a32 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t));
                }
            }
            Uop::MemRef { t, seg, size, write, slot } => self.memref(t, seg, size, write, slot, known[t.0 as usize]),
            Uop::Load { dst, m, size } => {
                let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                let (d, m_) = (r(dst), r(m));
                // (A handle that isn't RAM's has a high bit set, see `SLOW`
                // and `DEV_BIT`.)
                self.ram_or(m, at);
                match size {
                    1 => dynasm!(self.ops ; .arch x64 ; movzx Rd(d), BYTE [r13 + Rq(m_)]),
                    2 => dynasm!(self.ops ; .arch x64 ; movzx Rd(d), WORD [r13 + Rq(m_)]),
                    _ => dynasm!(self.ops ; .arch x64 ; mov Rd(d), DWORD [r13 + Rq(m_)]),
                }
                dynasm!(self.ops ; .arch x64 ; =>back);
                let values = self.keep_values();
                self.slow.push(Slow::Load { at, back, dst, m, size, values });
            }
            Uop::Store { m, src, size } => {
                let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                let m_ = r(m);
                // RAM of a block without code is written as it is, without
                // bumping its generation, which nothing reads (see
                // `Bus::code_blocks`). RAM of a block with code takes the
                // same slow path as a handle that isn't RAM's: the thunk
                // tells them apart.
                self.ram_or(m, at);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(m_)
                    ; shr ecx, crate::bus::GEN_SHIFT as i8
                    ; cmp BYTE [r14 + rcx], 0
                    ; jne =>at
                );
                self.store_ram(m, src, size);
                dynasm!(self.ops ; .arch x64 ; =>back);
                let (lo, hi) = self.rest();
                let (thunk, values) = (Thunk::store(size), self.keep_values());
                self.slow.push(Slow::Store { at, back, m, src, thunk, lo, hi, values });
            }
            Uop::Alu { op, size, a, b } => self.alu(op, size, a, b),
            Uop::Unary { op, size, t } => self.unary(op, size, t),
            Uop::Bswap { t } => dynasm!(self.ops ; .arch x64 ; bswap Rd(r(t))),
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
                dynasm!(self.ops ; .arch x64 ; test Rd(r(t)), mask as i32 ; jnz =>at);
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: false });
            }
            Uop::BailUnlessRam { t } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch x64 ; cmp Rq(r(t)), RAM_HANDLES ; ja =>at);
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: false });
            }
            Uop::BailAcrossPages { t } => {
                let at = self.ops.new_dynamic_label();
                // (`SLOW`'s handles don't have `DEV_BIT`.)
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp Rq(r(t)), RAM_HANDLES
                    ; jbe >within
                    ; bt Rq(r(t)), DEV_BIT as i8
                    ; jnc =>at
                    ; within:
                );
                self.bail(at, false);
            }
            Uop::Imul { size, a, b } => {
                let a = r(a);
                match (size, b) {
                    (2, Src::T(b)) => dynasm!(self.ops ; .arch x64 ; imul Rw(a), Rw(r(b))),
                    (_, Src::T(b)) => dynasm!(self.ops ; .arch x64 ; imul Rd(a), Rd(r(b))),
                    (2, Src::Imm(v)) => dynasm!(self.ops ; .arch x64 ; imul Rw(a), Rw(a), v as i16),
                    (_, Src::Imm(v)) => dynasm!(self.ops ; .arch x64 ; imul Rd(a), Rd(a), v as i32),
                }
                // CF and OF: the product doesn't fit.
                if self.wanted(CF | OF) {
                    self.host_carry_overflow(RAX);
                    self.merge(CF | OF, CF | OF);
                }
            }
            Uop::MulWide { signed, size, t } => self.mul_wide(signed, size, t),
            Uop::DivWide { signed, size, t } => self.div_wide(signed, size, t),
            Uop::BitOp { op, size, t, bit } => {
                let bits = size as i32 * 8;
                match bit {
                    Src::Imm(v) => dynasm!(self.ops ; .arch x64 ; mov ecx, v as i32),
                    Src::T(b) => dynasm!(self.ops ; .arch x64 ; mov ecx, Rd(r(b)) ; and ecx, bits - 1),
                }
                if self.wanted(CF | OF) {
                    // CF is bit 0 of the value rotated right by the bit, OF
                    // whether its top two bits differ (0 or 3 plus 1 has
                    // bit 1 clear, 1 or 2 plus 1 set).
                    dynasm!(self.ops ; .arch x64 ; mov eax, Rd(r(t)));
                    if size == 2 {
                        dynasm!(self.ops ; .arch x64 ; ror ax, cl);
                    } else {
                        dynasm!(self.ops ; .arch x64 ; ror eax, cl);
                    }
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov edx, eax
                        ; shr edx, (bits - 2) as i8
                        ; and edx, 3
                        ; inc edx
                        ; and edx, 2
                        ; shl edx, 10
                        ; and eax, 1
                        ; or eax, edx
                    );
                    self.merge(CF | OF, CF | OF);
                }
                let t = r(t);
                match (op, size) {
                    (BitKind::Test, _) => {}
                    (BitKind::Set, 2) => dynasm!(self.ops ; .arch x64 ; bts Rw(t), cx),
                    (BitKind::Set, _) => dynasm!(self.ops ; .arch x64 ; bts Rd(t), ecx),
                    (BitKind::Reset, 2) => dynasm!(self.ops ; .arch x64 ; btr Rw(t), cx),
                    (BitKind::Reset, _) => dynasm!(self.ops ; .arch x64 ; btr Rd(t), ecx),
                    (BitKind::Complement, 2) => dynasm!(self.ops ; .arch x64 ; btc Rw(t), cx),
                    (BitKind::Complement, _) => dynasm!(self.ops ; .arch x64 ; btc Rd(t), ecx),
                }
            }
            Uop::BitScan { forward, dst, src } => {
                let (dst, src) = (r(dst), r(src));
                dynasm!(self.ops ; .arch x64 ; mov eax, ZF as i32 ; test Rd(src), Rd(src) ; jz >zero);
                if forward {
                    dynasm!(self.ops ; .arch x64 ; bsf Rd(dst), Rd(src));
                } else {
                    dynasm!(self.ops ; .arch x64 ; bsr Rd(dst), Rd(src));
                }
                dynasm!(self.ops ; .arch x64 ; xor eax, eax ; zero:);
                if self.wanted(ZF) {
                    self.merge(ZF, ZF);
                }
            }
            Uop::SetCond { t, cc } => {
                let t = r(t);
                if self.test_condition(cc, self.dirty) {
                    dynasm!(self.ops ; .arch x64 ; setnz Rb(t));
                } else {
                    dynasm!(self.ops ; .arch x64 ; setz Rb(t));
                }
                dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rb(t));
            }
            Uop::CondMove { t, src, cc } => {
                let (t, src) = (r(t), r(src));
                if self.test_condition(cc, self.dirty) {
                    dynasm!(self.ops ; .arch x64 ; cmovnz Rd(t), Rd(src));
                } else {
                    dynasm!(self.ops ; .arch x64 ; cmovz Rd(t), Rd(src));
                }
            }
            Uop::Flag { mask, set } => {
                // DF is always in the CPU, the arithmetic flags in EBP
                // once the code has changed them.
                let (arith, other) = (mask & ARITH, mask & !ARITH);
                if other != 0 {
                    self.flag_op(other, set, false);
                }
                if arith != 0 && self.wanted(arith) {
                    self.flag_op(arith, set, self.dirty);
                }
            }
            Uop::FlagsFrom { t, mask } => {
                if self.wanted(mask) {
                    self.merge_from(r(t), mask, mask);
                }
            }
            Uop::CheckIopl => {
                let (gp, ok) = (self.fault_exit(EXIT_GP0), self.ops.new_dynamic_label());
                dynasm!(self.ops
                    ; .arch x64
                    ; test BYTE [rbx + CR0], crate::cpu::CR0_PE as i8
                    ; jz =>ok
                    ; movzx eax, BYTE [rbx + CPL]
                    ; mov ecx, DWORD [rbx + FLAGS]
                    ; shr ecx, 12
                    ; and ecx, 3
                    ; cmp eax, ecx
                    ; ja =>gp
                    ; =>ok
                );
            }
            Uop::GetSeg { t, seg } => {
                dynasm!(self.ops ; .arch x64 ; movzx Rd(r(t)), WORD [rbx + seg_field(seg, layout::SEG_SELECTOR)]);
            }
            Uop::CheckV86Iopl => {
                let gp = self.fault_exit(EXIT_GP0);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FLAGS]
                    ; test eax, 0x2_0000
                    ; jz >ok
                    ; and eax, 0x3000
                    ; cmp eax, 0x3000
                    ; jne =>gp
                    ; ok:
                );
            }
            Uop::GetFlags { t, size } => {
                let t = r(t);
                dynasm!(self.ops ; .arch x64 ; mov Rd(t), DWORD [rbx + FLAGS]);
                if self.dirty {
                    dynasm!(self.ops
                        ; .arch x64
                        ; and Rd(t), !ARITH as i32
                        ; mov eax, ebp
                        ; and eax, ARITH as i32
                        ; or Rd(t), eax
                    );
                }
                if size == 2 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(t), Rw(t));
                } else {
                    dynasm!(self.ops ; .arch x64 ; and Rd(t), !0x3_0000);
                }
            }
            Uop::CsReal => self.real_load(Seg::CS, None, false),
            Uop::LoadCsReal { t } => {
                let data_ptr = self.data_ptr;
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rax, QWORD data_ptr
                    ; mov QWORD [r12 + CTX_FAR_BLOCK], rax
                    ; mov eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
                    ; mov DWORD [r12 + CTX_FAR_BASE], eax
                    ; movzx eax, Rw(r(t))
                    ; mov WORD [rbx + seg_field(Seg::CS, layout::SEG_SELECTOR)], ax
                    ; shl eax, 4
                    ; mov DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)], eax
                );
            }
            Uop::FarRetPm { sel, off } => {
                // The block and CS base it ran under, as `jit_fallback`
                // notes them for a far transfer.
                let data_ptr = self.data_ptr;
                let (bail, fail) = (self.ops.new_dynamic_label(), self.fail());
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rax, QWORD data_ptr
                    ; mov QWORD [r12 + CTX_FAR_BLOCK], rax
                    ; mov eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
                    ; mov DWORD [r12 + CTX_FAR_BASE], eax
                );
                self.save_for_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov edx, Rd(r(off))
                    ; mov ecx, Rd(r(sel))
                    ; mov rdi, rbx
                    ; mov rsi, r12
                    ; call QWORD [r12 + CTX_FAR_RET]
                );
                self.restore_after_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; test eax, eax
                    ; jz >far_done
                    ; cmp eax, FAR_BAIL as i32
                    ; je =>bail
                    ; jmp =>fail
                    ; far_done:
                );
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at: bail, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: true });
            }
            Uop::FarCallCheck { sel, off } => {
                let (bail, fail) = (self.ops.new_dynamic_label(), self.fail());
                self.far_call(Some((sel, off)), 0);
                dynasm!(self.ops
                    ; .arch x64
                    ; test eax, eax
                    ; jz >far_done
                    ; cmp eax, FAR_BAIL as i32
                    ; je =>bail
                    ; jmp =>fail
                    ; far_done:
                );
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at: bail, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: true });
            }
            Uop::FarCallLoad { next } => {
                let fail = self.fail();
                let data_ptr = self.data_ptr;
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rax, QWORD data_ptr
                    ; mov QWORD [r12 + CTX_FAR_BLOCK], rax
                    ; mov eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
                    ; mov DWORD [r12 + CTX_FAR_BASE], eax
                );
                self.far_call(None, next);
                dynasm!(self.ops ; .arch x64 ; test eax, eax ; jnz =>fail);
            }
            Uop::FarExit => {
                // (EIP is the one `jit_far_ret` loaded.)
                let (stop, fail) = (self.ops.new_dynamic_label(), self.fail());
                self.writeback(self.cache.dirty);
                dynasm!(self.ops ; .arch x64 ; cmp BYTE [r12 + CTX_AFTER], 0 ; jne =>stop);
                if self.link {
                    self.far_returned();
                } else {
                    self.flags_back();
                    let tail = self.tail;
                    dynasm!(self.ops ; .arch x64 ; jmp =>tail);
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; =>stop
                    ; mov BYTE [r12 + CTX_AFTER], 0
                    ; mov eax, EXIT_AFTER as i32
                    ; jmp =>fail
                );
            }
            Uop::Spill { t, slot } => {
                dynasm!(self.ops ; .arch x64 ; mov DWORD [r12 + CTX_SCRATCH + slot as i32 * 4], Rd(r(t)));
            }
            Uop::Unspill { t, slot } => {
                dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), DWORD [r12 + CTX_SCRATCH + slot as i32 * 4]);
            }
            Uop::CheckLimit { .. } if self.cs_4g() => {}
            Uop::CheckLimit { src } => {
                self.value_eax(src);
                let gp = self.fault_exit(EXIT_GP0);
                dynasm!(self.ops ; .arch x64 ; cmp eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_LIMIT)] ; ja =>gp);
            }
            Uop::Exit { eip: Src::Imm(target) } => self.leave(Some(target), 0, true),
            Uop::Exit { eip: Src::T(t) } => {
                dynasm!(self.ops ; .arch x64 ; mov DWORD [rbx + EIP], Rd(r(t)));
                self.writeback(self.cache.dirty);
                if self.link {
                    // A return or indirect call: through its link to
                    // where it goes, if it has one.
                    self.flags_ebp();
                    self.counts();
                    self.check_flat(t);
                    self.returned(t, false);
                } else {
                    self.flags_back();
                    let tail = self.tail;
                    dynasm!(self.ops ; .arch x64 ; jmp =>tail);
                }
            }
            Uop::ExitIf { cond, taken, next, commit } => self.exit_if(cond, taken, next, commit),
            Uop::LoadSeg { seg, t } if self.env.bits & (super::ENV_REAL | super::ENV_V86) != 0 => {
                // As `Cpu::load_seg_real` (or `load_seg_v86`) loads it once
                // it is a plain segment (which it stays): its handler runs
                // the instruction otherwise, and the block stops after it.
                let big = self.big_load(seg);
                self.real_load(seg, Some(t), true);
                dynasm!(self.ops
                    ; .arch x64
                    ; movzx eax, Rw(r(t))
                    ; mov WORD [rbx + seg_field(seg, layout::SEG_SELECTOR)], ax
                    ; shl eax, 4
                    ; mov DWORD [rbx + seg_field(seg, layout::SEG_BASE)], eax
                );
                if big {
                    self.note_big_load(seg);
                }
                if seg == Seg::SS {
                    // Interrupts wait for the instruction after a stack
                    // switch, as `Cpu::load_segment` has them.
                    dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + layout::IRQ_SHADOW as i32], 1);
                }
            }
            Uop::LoadSeg { seg, t } => {
                let fail = self.fail();
                self.save_for_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(r(t))
                    ; mov edx, seg as i32
                    ; mov rsi, r12
                    ; mov rdi, rbx
                    ; call QWORD [r12 + CTX_LOAD_SEG]
                );
                self.restore_after_call();
                dynasm!(self.ops ; .arch x64 ; test eax, eax ; jnz =>fail);
                // Its accesses from here on, as if it weren't flat.
                self.loaded_segs |= 1 << seg as u8;
            }
            Uop::SsLoaded { stack32 } => {
                let at = self.stop_after();
                let (attr, db) = (seg_field(Seg::SS, layout::SEG_ATTR), crate::cpu::ATTR_DB as i16);
                dynasm!(self.ops ; .arch x64 ; test WORD [rbx + attr], db);
                if stack32 {
                    dynasm!(self.ops ; .arch x64 ; jz =>at);
                } else {
                    dynasm!(self.ops ; .arch x64 ; jnz =>at);
                }
                if self.ix + 1 < self.data.count() {
                    dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + layout::IRQ_SHADOW as i32], 0);
                }
            }
            Uop::Lar { sel, val, zf, wide } => {
                let fail = self.fail();
                self.save_for_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov edx, Rd(r(sel))
                    ; mov ecx, Rd(r(val))
                    ; mov r8d, wide as i32
                    ; mov rsi, r12
                    ; mov rdi, rbx
                    ; call QWORD [r12 + CTX_LAR]
                );
                self.restore_after_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rcx, rax
                    ; shr rcx, LAR_EXIT_SHIFT as i8
                    ; jz >done
                    ; mov eax, ecx
                    ; jmp =>fail
                    ; done:
                    ; mov Rd(r(val)), eax
                    ; shr rax, LAR_ZF_SHIFT as i8
                    ; mov Rd(r(zf)), eax
                );
            }
            Uop::Tsc { lo, hi } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops
                    ; .arch x64
                    ; test BYTE [rbx + CR4], crate::cpu::CR4_TSD as i8
                    ; jnz =>at
                );
                self.bail(at, false);
                self.save_for_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rsi, r12
                    ; mov rdi, rbx
                    ; call QWORD [r12 + CTX_TSC]
                );
                self.restore_after_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rcx, rax
                    ; shr rcx, 32
                    ; mov Rd(r(lo)), eax
                    ; mov Rd(r(hi)), ecx
                );
            }
            Uop::In { size, port, t } => self.port_io(false, size, port, t),
            Uop::Out { size, port, t } => self.port_io(true, size, port, t),
            Uop::RepStart { t, count, max } => {
                const TF: i32 = 0x100;
                self.get_into(r(t), count);
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops
                    ; .arch x64
                    ; test DWORD [rbx + FLAGS], TF
                    ; jnz =>at
                    ; cmp Rd(r(t)), max as i32
                    ; ja =>at
                );
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: false });
                let top = self.ops.new_dynamic_label();
                dynasm!(self.ops
                    ; .arch x64
                    ; test Rd(r(t)), Rd(r(t))
                    ; jz =>end
                    ; =>top
                );
                self.rep_top = Some(top);
            }
            Uop::RepEnd { t, zf } => {
                let top = self.rep_top.take().expect("RepStart before RepEnd");
                let out = self.ops.new_dynamic_label();
                // The iteration's comparison left the flags in EBP.
                match zf {
                    Some(true) => dynasm!(self.ops ; .arch x64 ; test ebp, ZF as i32 ; jz =>out),
                    Some(false) => dynasm!(self.ops ; .arch x64 ; test ebp, ZF as i32 ; jnz =>out),
                    None => {}
                }
                dynasm!(self.ops ; .arch x64 ; test Rd(r(t)), Rd(r(t)) ; jnz =>top ; =>out);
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
                let x = self.values.x(x);
                if let Some(p) = self.fpu_reg(i) {
                    dynasm!(self.ops
                        ; .arch x64
                        ; movsd QWORD [rbx + FPU_F64 + p * 8], Rx(x.0)
                        ; mov BYTE [rbx + FPU_STALE + p], 1
                    );
                    return;
                }
                self.fpu_phys(RAX, i);
                dynasm!(self.ops
                    ; .arch x64
                    ; movsd QWORD [rbx + rax * 8 + FPU_F64], Rx(x.0)
                    ; mov BYTE [rbx + rax + FPU_STALE], 1
                );
            }
            Uop::FPush { x, canon } => {
                self.fpu_known = self.fpu_known << 1 | 1;
                self.values.push();
                self.values.st_from_x(0, x);
                let x = self.values.x(x);
                if canon {
                    self.fpu_canon(x.0);
                }
                if let Some(p) = self.fpu_move_top(-1) {
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov QWORD [rbx + FPU_TOP], p
                        ; movsd QWORD [rbx + FPU_F64 + p * 8], Rx(x.0)
                        ; mov BYTE [rbx + FPU_STALE + p], 1
                        ; mov BYTE [rbx + FPU_TAGS + p], FPU_VALID
                    );
                    return;
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FPU_TOP]
                    ; dec eax
                    ; and eax, 7
                    ; mov QWORD [rbx + FPU_TOP], rax
                    ; movsd QWORD [rbx + rax * 8 + FPU_F64], Rx(x.0)
                    ; mov BYTE [rbx + rax + FPU_STALE], 1
                    ; mov BYTE [rbx + rax + FPU_TAGS], FPU_VALID
                );
            }
            Uop::FPop { n } => {
                self.fpu_known >>= n;
                self.values.pop(n);
                if self.fpu_top.is_some() {
                    for i in 0..n {
                        let p = self.fpu_reg(i).expect("known top");
                        dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + FPU_TAGS + p], FPU_EMPTY);
                    }
                    let top = self.fpu_move_top(n as i8).expect("known top");
                    dynasm!(self.ops ; .arch x64 ; mov QWORD [rbx + FPU_TOP], top);
                    return;
                }
                dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
                for _ in 0..n {
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov BYTE [rbx + rax + FPU_TAGS], FPU_EMPTY
                        ; inc eax
                        ; and eax, 7
                    );
                }
                dynasm!(self.ops ; .arch x64 ; mov QWORD [rbx + FPU_TOP], rax);
            }
            Uop::FCopy { dst, src } if self.fpu_top.is_some() => {
                let from = self.fpu_reg(src).expect("known top");
                let (host, single) = (self.value(src), self.values.st_single(src));
                if dst.is_none() {
                    self.values.push();
                }
                self.values.set_st(dst.unwrap_or(0), host, single);
                let to = match dst {
                    Some(dst) => self.fpu_reg(dst).expect("known top"),
                    None => {
                        self.fpu_known = self.fpu_known << 1 | 1;
                        let to = self.fpu_move_top(-1).expect("known top");
                        dynasm!(self.ops ; .arch x64 ; mov QWORD [rbx + FPU_TOP], to);
                        to
                    }
                };
                dynasm!(self.ops
                    ; .arch x64
                    ; mov BYTE [rbx + FPU_TAGS + to], FPU_VALID
                    ; movsd QWORD [rbx + FPU_F64 + to * 8], Rx(host)
                    ; movzx eax, BYTE [rbx + FPU_STALE + from]
                    ; mov BYTE [rbx + FPU_STALE + to], al
                    ; movdqu xmm2, OWORD [rbx + FPU_X80 + from * 16]
                    ; movdqu OWORD [rbx + FPU_X80 + to * 16], xmm2
                );
            }
            Uop::FCopy { dst, src } => {
                // RCX the source's physical number, RDX the destination's.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FPU_TOP]
                    ; lea ecx, [rax + src as i32]
                    ; and ecx, 7
                );
                // The double's host register, ST(src)'s where it has one.
                let from = self.values.st(src);
                if from.is_none() {
                    let host = self.values.free();
                    self.values.set_st(src, host, false);
                }
                let host = self.values.st(src).expect("set above");
                let single = self.values.st_single(src);
                if dst.is_none() {
                    self.fpu_known = self.fpu_known << 1 | 1;
                    self.values.push();
                }
                self.values.set_st(dst.unwrap_or(0), host, single);
                match dst {
                    Some(dst) => dynasm!(self.ops
                        ; .arch x64
                        ; lea edx, [rax + dst as i32]
                        ; and edx, 7
                        ; mov BYTE [rbx + rdx + FPU_TAGS], FPU_VALID
                    ),
                    None => dynasm!(self.ops
                        ; .arch x64
                        ; lea edx, [rax - 1]
                        ; and edx, 7
                        ; mov QWORD [rbx + FPU_TOP], rdx
                        ; mov BYTE [rbx + rdx + FPU_TAGS], FPU_VALID
                    ),
                }
                if from.is_none() {
                    dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + rcx * 8 + FPU_F64]);
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; movsd QWORD [rbx + rdx * 8 + FPU_F64], Rx(host)
                    ; movzx eax, BYTE [rbx + rcx + FPU_STALE]
                    ; mov BYTE [rbx + rdx + FPU_STALE], al
                    ; shl ecx, 4
                    ; shl edx, 4
                    ; movdqu xmm2, OWORD [rbx + rcx + FPU_X80]
                    ; movdqu OWORD [rbx + rdx + FPU_X80], xmm2
                );
            }
            Uop::FXch { i, fast } => {
                const C1: i16 = 0x200;
                if let (Some(p), Some(q)) = (self.fpu_reg(0), self.fpu_reg(i)) {
                    self.exchange_values(i);
                    for (st, p) in [(0, p), (i, q)] {
                        let host = self.values.st(st).expect("loaded above");
                        dynasm!(self.ops ; .arch x64 ; movsd QWORD [rbx + FPU_F64 + p * 8], Rx(host));
                    }
                    if fast {
                        dynasm!(self.ops
                            ; .arch x64
                            ; mov BYTE [rbx + FPU_STALE + p], 1
                            ; mov BYTE [rbx + FPU_STALE + q], 1
                        );
                    } else {
                        dynasm!(self.ops
                            ; .arch x64
                            ; movzx eax, BYTE [rbx + FPU_STALE + p]
                            ; movzx ecx, BYTE [rbx + FPU_STALE + q]
                            ; mov BYTE [rbx + FPU_STALE + p], cl
                            ; mov BYTE [rbx + FPU_STALE + q], al
                            ; movdqu xmm2, OWORD [rbx + FPU_X80 + p * 16]
                            ; movdqu xmm3, OWORD [rbx + FPU_X80 + q * 16]
                            ; movdqu OWORD [rbx + FPU_X80 + p * 16], xmm3
                            ; movdqu OWORD [rbx + FPU_X80 + q * 16], xmm2
                        );
                    }
                    dynasm!(self.ops ; .arch x64 ; and WORD [rbx + FPU_FLAGS], !C1);
                    return;
                }
                // RAX ST(0)'s physical number, RCX ST(i)'s.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FPU_TOP]
                    ; lea ecx, [rax + i as i32]
                    ; and ecx, 7
                );
                self.exchange_values(i);
                for (st, phys) in [(0, RAX), (i, RCX)] {
                    let host = self.values.st(st).expect("loaded above");
                    dynasm!(self.ops ; .arch x64 ; movsd QWORD [rbx + Rq(phys) * 8 + FPU_F64], Rx(host));
                }
                if fast {
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov BYTE [rbx + rax + FPU_STALE], 1
                        ; mov BYTE [rbx + rcx + FPU_STALE], 1
                    );
                } else {
                    dynasm!(self.ops
                        ; .arch x64
                        ; movzx edx, BYTE [rbx + rax + FPU_STALE]
                        ; shl edx, 8
                        ; mov dl, BYTE [rbx + rcx + FPU_STALE]
                        ; mov BYTE [rbx + rax + FPU_STALE], dl
                        ; mov BYTE [rbx + rcx + FPU_STALE], dh
                        ; shl eax, 4
                        ; shl ecx, 4
                        ; movdqu xmm2, OWORD [rbx + rax + FPU_X80]
                        ; movdqu xmm3, OWORD [rbx + rcx + FPU_X80]
                        ; movdqu OWORD [rbx + rax + FPU_X80], xmm3
                        ; movdqu OWORD [rbx + rcx + FPU_X80], xmm2
                    );
                }
                dynasm!(self.ops ; .arch x64 ; and WORD [rbx + FPU_FLAGS], !C1);
            }
            Uop::FFromT { x, t, kind } => {
                let host = self.values.free();
                self.values.set_x(x, host, kind == FKind::Single);
                match kind {
                    FKind::Single => dynasm!(self.ops
                        ; .arch x64
                        ; movd Rx(host), Rd(r(t))
                        ; cvtss2sd Rx(host), Rx(host)
                    ),
                    FKind::Int => dynasm!(self.ops
                        ; .arch x64
                        ; pxor Rx(host), Rx(host)
                        ; cvtsi2sd Rx(host), Rd(r(t))
                    ),
                }
            }
            Uop::FToX80 { t, part } => {
                // From the 80 bits where they aren't stale, else the
                // handlers'.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FPU_TOP]
                    ; cmp BYTE [rbx + rax + FPU_STALE], 0
                    ; jne >x80_stale
                    ; shl eax, 4
                );
                if part == 2 {
                    dynasm!(self.ops ; .arch x64 ; movzx Rd(r(t)), WORD [rbx + rax + FPU_X80 + 8]);
                } else {
                    dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), DWORD [rbx + rax + FPU_X80 + part as i32 * 4]);
                }
                dynasm!(self.ops ; .arch x64 ; jmp >x80_done ; x80_stale:);
                self.fpu_op(3 << 13 | part as i32, None);
                dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), eax ; x80_done:);
            }
            Uop::FToSingle { t, x } if self.values.single(x) => {
                // FLD of a single and FST of it with nothing done to it: the
                // conversion back is exact under every rounding, as is one
                // of a NaN, which FLD made quiet.
                let x = self.values.x(x);
                dynasm!(self.ops ; .arch x64 ; cvtsd2ss xmm2, Rx(x.0) ; movd Rd(r(t)), xmm2);
            }
            Uop::FToSingle { t, x } => {
                let x = self.values.x(x);
                // Rounding to nearest, a double with bits set among its
                // low 28 rounds as the 80 bits it was rounded from would:
                // neither is a single or halfway between two. Under
                // another rounding, a register that is its double rounds
                // as the handlers' `double_to_single_bits` does: cvtsd2ss
                // rounds to nearest, and where that went the other way
                // than the rounding, the next single toward it.
                let nearest = self.rounding() == Some(0);
                if self.fpu_doubles & 1 == 0 {
                    if !nearest {
                        dynasm!(self.ops
                            ; .arch x64
                            ; test WORD [rbx + FPU_CONTROL], 0xC00
                            ; jnz >single_regs
                        );
                    }
                    dynasm!(self.ops
                        ; .arch x64
                        ; movq rax, Rx(x.0)
                        ; test eax, 0x0FFF_FFFF
                        ; jnz >single_inline
                        ; single_regs:
                        ; mov eax, DWORD [rbx + FPU_TOP]
                        ; cmp BYTE [rbx + rax + FPU_STALE], 0
                        ; jne >single_inline
                        ; shl eax, 4
                        ; test WORD [rbx + rax + FPU_X80], 0x7FF
                        ; jnz >single_call
                        // Its double is 0, but not the number: one far
                        // below a double's range.
                        ; cmp QWORD [rbx + rax + FPU_X80], 0
                        ; je >single_inline
                        ; movq rax, Rx(x.0)
                        ; add rax, rax
                        ; jnz >single_inline
                        ; single_call:
                    );
                    let values = self.values;
                    self.fpu_op(5 << 13, None);
                    dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), eax);
                    self.values = values;
                    self.load_values(values);
                    dynasm!(self.ops ; .arch x64 ; jmp >single_done);
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; single_inline:
                    ; cvtsd2ss xmm2, Rx(x.0)
                    ; movd Rd(r(t)), xmm2
                );
                if nearest {
                    dynasm!(self.ops ; .arch x64 ; single_done:);
                    return;
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; movzx ecx, WORD [rbx + FPU_CONTROL]
                    ; and ecx, 0xC00
                    ; jz >single_done
                    ; cvtss2sd xmm3, xmm2
                    ; cmp ecx, 0x800
                    ; je >single_up
                    ; jb >single_down
                    // Toward zero: one less where the single is further
                    // from zero than the value. Both have one sign, so
                    // their bits compare as their sizes do. (A quiet NaN's
                    // single has no more of its payload.)
                    ; movq rax, Rx(x.0)
                    ; movq rcx, xmm3
                    ; cmp rax, rcx
                    ; sbb Rd(r(t)), 0
                    ; jmp >single_done
                    ; single_down:
                    // The nearest single above the value (not a NaN): the
                    // next one down.
                    ; ucomisd xmm3, Rx(x.0)
                    ; jbe >single_done
                    ; test Rd(r(t)), Rd(r(t))
                    ; js >single_inc
                    ; jmp >single_dec
                    ; single_up:
                    ; ucomisd Rx(x.0), xmm3
                    ; jbe >single_done
                    ; test Rd(r(t)), Rd(r(t))
                    ; js >single_dec
                    // A negative single's bits count away from zero.
                    ; single_inc:
                    ; add Rd(r(t)), 1
                    ; jmp >single_done
                    ; single_dec:
                    ; sub Rd(r(t)), 1
                    ; single_done:
                );
            }
            Uop::FLoad64 { x, m, canon } => {
                let host = self.values.free();
                self.values.set_x(x, host, false);
                let x = X(host);
                dynasm!(self.ops ; .arch x64 ; movsd Rx(x.0), QWORD [r13 + Rq(r(m))]);
                if canon {
                    self.fpu_canon(x.0);
                }
            }
            Uop::FPushInt64 { m } => {
                self.fpu_known = self.fpu_known << 1 | 1;
                self.fpu_move_top(-1);
                let host = self.values.free();
                self.values.push();
                self.values.set_st(0, host, false);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rax, QWORD [r13 + Rq(r(m))]
                    // The double, rounded to nearest as `F80::get_f64`
                    // rounds the 80 bits.
                    ; pxor Rx(host), Rx(host)
                    ; cvtsi2sd Rx(host), rax
                    // EDX the sign as the 80 bits' bit 15 of their top
                    // word, RAX the magnitude (i64::MIN's is 2^63).
                    ; mov rdx, rax
                    ; sar rdx, 63
                    ; xor rax, rdx
                    ; sub rax, rdx
                    ; and edx, 0x8000
                    // 0 is all zeros. Else the exponent is 16383 plus the
                    // top bit's place, and the significand the magnitude
                    // shifted up to bit 63.
                    ; bsr rcx, rax
                    ; jz >fild64_zero
                    ; lea edx, [rdx + rcx + 16383]
                    ; xor ecx, 63
                    ; shl rax, cl
                    ; fild64_zero:
                    ; mov ecx, DWORD [rbx + FPU_TOP]
                    ; dec ecx
                    ; and ecx, 7
                    ; mov QWORD [rbx + FPU_TOP], rcx
                    ; movsd QWORD [rbx + rcx * 8 + FPU_F64], Rx(host)
                    ; mov BYTE [rbx + rcx + FPU_STALE], 0
                    ; mov BYTE [rbx + rcx + FPU_TAGS], FPU_VALID
                    ; shl ecx, 4
                    ; mov QWORD [rbx + rcx + FPU_X80], rax
                    ; mov QWORD [rbx + rcx + FPU_X80 + 8], rdx
                );
            }
            Uop::FToHalf { t, x, high } => {
                let x = self.values.x(x);
                dynasm!(self.ops ; .arch x64 ; movq rax, Rx(x.0));
                if high {
                    dynasm!(self.ops ; .arch x64 ; shr rax, 32);
                }
                dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), eax);
            }
            Uop::FToInt { t, x, size } => self.fpu_to_int(t, self.values.x(x), size),
            Uop::FToInt64 { lo, hi, x } => self.fpu_to_int64(lo, hi, self.values.x(x)),
            Uop::FMul { a, b } => {
                let (a, b) = self.fpu_operands(a, b);
                dynasm!(self.ops ; .arch x64 ; mulsd Rx(a), Rx(b));
            }
            Uop::FAdd { a, b, sub } => {
                let (a, b) = self.fpu_operands(a, b);
                if sub {
                    dynasm!(self.ops ; .arch x64 ; subsd Rx(a), Rx(b));
                } else {
                    dynasm!(self.ops ; .arch x64 ; addsd Rx(a), Rx(b));
                }
            }
            Uop::FDiv { i, num, den } => {
                let (num, den) = (self.values.x(num), self.values.x(den));
                let host = self.values.free();
                self.values.set_st(i, host, false);
                dynasm!(self.ops
                    ; .arch x64
                    ; movapd Rx(host), Rx(num.0)
                    ; divsd Rx(host), Rx(den.0)
                );
                self.fpu_phys(RAX, i);
                dynasm!(self.ops
                    ; .arch x64
                    ; movsd QWORD [rbx + rax * 8 + FPU_F64], Rx(host)
                    ; mov BYTE [rbx + rax + FPU_STALE], 1
                    // A division by 0 (not a NaN, which compares unordered)
                    // is finished by the handler.
                    ; xorpd xmm2, xmm2
                    ; ucomisd Rx(den.0), xmm2
                    ; jne >fdiv_done
                    ; jp >fdiv_done
                );
                let values = self.values;
                self.save_for_call();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov edx, i as i32
                    ; mov rsi, r12
                    ; mov rdi, rbx
                    ; call QWORD [r12 + CTX_FPU + 24]
                );
                self.restore_after_call();
                self.values = values;
                self.load_values(values);
                dynasm!(self.ops ; .arch x64 ; fdiv_done:);
            }
            Uop::FAddSt { dst, a, b, sub } => self.fpu_sum([a, b, dst], sub, None),
            Uop::FChs => self.fpu_sign(true),
            Uop::FRndint => {
                const C1: i16 = 0x200;
                const C1_C2: i16 = 0x600;
                const PE: i16 = 0x20;
                // Inline where the control word rounds to nearest (as the
                // host's MXCSR does) and ST(0) is its double (stale) below
                // 2^52 in magnitude: CVTSD2SI rounds it, and the sign is
                // the value's, which keeps a -0 from a value in (-0.5, 0).
                // (FRNDINT doesn't use the precision control.) Else
                // (another rounding, 80 bits that hold more, a magnitude
                // of 2^52 or more, which is an integer already, an
                // infinity or a NaN) the handler's.
                self.fpu_phys(RAX, 0);
                dynasm!(self.ops
                    ; .arch x64
                    ; test WORD [rbx + FPU_CONTROL], 0xC00
                    ; jnz >frndint_other
                    ; cmp BYTE [rbx + rax + FPU_STALE], 0
                    ; je >frndint_other
                    ; movsd xmm2, QWORD [rbx + rax * 8 + FPU_F64]
                    ; movq rdx, xmm2
                    ; mov rcx, rdx
                    ; shl rcx, 1
                    ; shr rcx, 53
                    ; cmp ecx, 0x433
                    ; jae >frndint_other
                    ; cvtsd2si rcx, xmm2
                    ; cvtsi2sd xmm3, rcx
                    ; movq rcx, xmm3
                    ; btr rdx, 63
                    ; jnc >frndint_positive
                    ; bts rcx, 63
                    ; frndint_positive:
                    ; movq xmm3, rcx
                    ; movsd QWORD [rbx + rax * 8 + FPU_F64], xmm3
                    ; mov BYTE [rbx + rax + FPU_STALE], 1
                    ; and WORD [rbx + FPU_FLAGS], !C1_C2
                    // Inexact: PE, and C1 where the magnitude went up.
                    ; btr rcx, 63
                    ; cmp rcx, rdx
                    ; je >frndint_done
                    ; jb >frndint_down
                    ; or WORD [rbx + FPU_FLAGS], C1
                    ; frndint_down:
                    ; or WORD [rbx + FPU_FLAGS], PE
                    ; jmp >frndint_done
                    ; frndint_other:
                );
                self.values.set_st(0, 0, false);
                let values = self.values;
                self.fpu_op(6 << 13, None);
                self.values = values;
                self.load_values(values);
                dynasm!(self.ops ; .arch x64 ; frndint_done:);
            }
            Uop::FAbs => self.fpu_sign(false),
            Uop::FTrig { op } => {
                self.fpu_op((op.reg_op() << 13) as i32, None);
                if op.pushes() {
                    self.fpu_top = None;
                    // Pushed in range, as it was out of it: the registers
                    // known either way.
                    self.fpu_known &= self.fpu_known << 1 | 1;
                }
            }
            Uop::FYl2x => {
                self.fpu_known >>= 1;
                self.fpu_top = None;
                self.fpu_op((FYL2X_REG_OP << 13) as i32, None);
            }
            Uop::FHandler { op } => {
                if op.pops() {
                    self.fpu_known >>= 1;
                    self.fpu_top = None;
                }
                self.fpu_op((op.reg_op() << 13) as i32, None);
            }
            Uop::FLoadConst { c } => {
                self.fpu_known = self.fpu_known << 1 | 1;
                self.fpu_move_top(-1);
                self.fpu_op((c.reg_op() << 13) as i32, None);
            }
            Uop::FSqrt => {
                const C1: i16 = 0x200;
                // The root inline where the double is above 0, else (a
                // zero, a negative value or a NaN) the handler's.
                self.fpu_phys(RAX, 0);
                let from = self.values.st(0);
                let host = self.values.free();
                let from = from.unwrap_or_else(|| {
                    dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + rax * 8 + FPU_F64]);
                    host
                });
                self.values.set_st(0, host, false);
                dynasm!(self.ops
                    ; .arch x64
                    ; xorpd xmm3, xmm3
                    ; ucomisd Rx(from), xmm3
                    ; jbe >fsqrt_other
                    ; sqrtsd Rx(host), Rx(from)
                    ; movsd QWORD [rbx + rax * 8 + FPU_F64], Rx(host)
                    ; mov BYTE [rbx + rax + FPU_STALE], 1
                    ; and WORD [rbx + FPU_FLAGS], !C1
                    ; jmp >fsqrt_done
                    ; fsqrt_other:
                );
                let values = self.values;
                self.fpu_op(4 << 13, None);
                self.values = values;
                self.load_values(values);
                dynasm!(self.ops ; .arch x64 ; fsqrt_done:);
            }
            Uop::FLoad80 { m } => {
                self.fpu_known = self.fpu_known << 1 | 1;
                self.fpu_move_top(-1);
                self.fpu_op(2 << 13, Some(m));
            }
            Uop::FAddValue { kind, x } => {
                use crate::instructions::fpu::arithmetic::{ADD_VALUE, SUB_VALUE};
                // 8: the double in X.
                let (a, b, sub) = match kind {
                    ADD_VALUE => (0, 8, false),
                    SUB_VALUE => (0, 8, true),
                    _ => (8, 0, true),
                };
                self.fpu_sum([a, b, 0], sub, Some((self.values.x(x), kind)));
            }
            Uop::FCom { a, b, regs } => self.fpu_compare(self.values.x(a), self.values.x(b), regs),
            Uop::FStatus { t } => {
                let t = r(t);
                if let Some(top) = self.fpu_reg(0) {
                    dynasm!(self.ops
                        ; .arch x64
                        ; movzx Rd(t), WORD [rbx + FPU_FLAGS]
                        ; and Rd(t), !0x3800
                    );
                    if top != 0 {
                        dynasm!(self.ops ; .arch x64 ; or Rd(t), top << 11);
                    }
                    return;
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; movzx Rd(t), WORD [rbx + FPU_FLAGS]
                    ; and Rd(t), !0x3800
                    ; mov eax, DWORD [rbx + FPU_TOP]
                    ; and eax, 7
                    ; shl eax, 11
                    ; or Rd(t), eax
                );
            }
            Uop::FGetControl { t } => dynasm!(self.ops ; .arch x64 ; movzx Rd(r(t)), WORD [rbx + FPU_CONTROL]),
            Uop::FSetControl { t } => {
                self.fpu_rounding = None;
                dynasm!(self.ops ; .arch x64 ; mov WORD [rbx + FPU_CONTROL], Rw(r(t)));
            }
            Uop::SimdGuard { xmm, mm } => self.simd_guard(xmm, mm),
            Uop::BailMisaligned { t, seg } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + seg_field(seg, layout::SEG_BASE)]
                    ; add eax, Rd(r(t))
                    ; test al, 15
                    ; jnz =>at
                );
                self.bail(at, false);
            }
            Uop::BailUnlessStorable { t } => {
                let at = self.ops.new_dynamic_label();
                let t_ = r(t);
                // (`SLOW`'s handles, which an operand across a page gets,
                // don't have `DEV_BIT`.)
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp Rq(t_), RAM_HANDLES
                    ; jbe >ok
                    ; bt Rq(t_), DEV_BIT as i8
                    ; jnc =>at
                    ; ok:
                );
                self.bail(at, false);
            }
            Uop::VLoad { x, src } => self.vload(x, src),
            Uop::VOp { op, a, b } => self.vop(op, a.0, b.0),
            Uop::VFloat { op, scalar, a, b } => self.vfloat(op, scalar, a.0, b.0),
            Uop::VToT { t, x, op } => {
                let (t, x) = (r(t), x.0);
                match op {
                    VExtract::Low => dynasm!(self.ops ; .arch x64 ; movd Rd(t), Rx(x)),
                    VExtract::Movmskps => dynasm!(self.ops ; .arch x64 ; movmskps Rd(t), Rx(x)),
                    VExtract::Pmovmskb => {
                        dynasm!(self.ops ; .arch x64 ; pmovmskb Rd(t), Rx(x) ; movzx Rd(t), Rb(t))
                    }
                    VExtract::Word(n) => {
                        dynasm!(self.ops ; .arch x64 ; pextrw Rd(t), Rx(x), n as i8)
                    }
                }
            }
            Uop::VSet { dst, x } => {
                if let Vr::Mm(_) = dst {
                    self.values.forget();
                }
                self.vset(dst, x.0);
            }
            Uop::VStore { m, x, size } => {
                let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                let (m_, x) = (r(m), x.0);
                // RAM of a block with code goes the slow way, as `Store`'s.
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp Rq(m_), RAM_HANDLES
                    ; ja =>at
                    ; mov ecx, Rd(m_)
                    ; shr ecx, crate::bus::GEN_SHIFT as i8
                    ; cmp BYTE [r14 + rcx], 0
                    ; jne =>at
                );
                if size == 8 {
                    dynasm!(self.ops ; .arch x64 ; movq QWORD [r13 + Rq(m_)], Rx(x));
                } else {
                    dynasm!(self.ops ; .arch x64 ; movups [r13 + Rq(m_)], Rx(x));
                }
                dynasm!(self.ops ; .arch x64 ; =>back);
                let (lo, hi) = self.rest();
                let values = self.keep_values();
                self.slow.push(Slow::VStore {
                    at,
                    back,
                    m,
                    x,
                    size,
                    lo,
                    hi,
                    values,
                });
            }
            Uop::EnterMmx => {
                if !self.mmx.entered {
                    // (FPU_TAG_VALID is 0.)
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov QWORD [rbx + FPU_TOP], 0
                        ; mov QWORD [rbx + FPU_TAGS], 0
                    );
                    self.mmx.entered = true;
                }
                self.fpu_known = 0xFF;
                self.fpu_top = Some(0);
                self.values.forget();
            }
            Uop::Emms => {
                let empty = 0x0101_0101_0101_0101 * FPU_EMPTY as i64;
                dynasm!(self.ops
                    ; .arch x64
                    ; mov rax, QWORD empty
                    ; mov QWORD [rbx + FPU_TAGS], rax
                );
                self.fpu_known = 0;
                self.mmx = MmxKnown::default();
            }
            Uop::LoadFlags { t, size } => {
                let at = self.ops.new_dynamic_label();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FLAGS]
                );
                if size == 4 {
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov ecx, Rd(r(t))
                        ; xor ecx, eax
                        ; test ecx, POPF_KEPT as i32
                        ; jnz =>at
                    );
                }
                // EDX: the flags it loads at this CPL and IOPL (CPL and
                // IOPL compared as bits 12-13).
                dynasm!(self.ops
                    ; .arch x64
                    ; movzx ecx, BYTE [rbx + CPL]
                    ; mov edx, POPF_RING0 as i32
                    ; test ecx, ecx
                    ; jz >mask
                    ; shl ecx, 12
                    ; mov edx, eax
                    ; and edx, 0x3000
                    ; cmp ecx, edx
                    ; mov edx, POPF_IOPL as i32
                    ; jbe >mask
                    ; mov edx, POPF_USER as i32
                    ; mask:
                    ; mov ecx, Rd(r(t))
                    ; and ecx, edx
                    ; not edx
                    ; and eax, edx
                    ; or eax, ecx
                    ; or eax, 2
                    ; mov DWORD [rbx + FLAGS], eax
                );
                if self.dirty {
                    dynasm!(self.ops ; .arch x64 ; mov ebp, eax);
                }
                let end = self.end();
                let (wb, reload) = (self.cache.dirty, self.cache.loaded);
                self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: false });
            }
            Uop::FlagsLoaded => {
                let at = self.stop_after();
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FLAGS]
                    ; test eax, 0x100
                    ; jnz =>at
                    ; test eax, 0x200
                    ; jz >quiet
                    ; cmp BYTE [rbx + layout::IRQ_READY as i32], 0
                    ; jne =>at
                    ; quiet:
                );
            }
            Uop::Sti => {
                const IF: i32 = 0x200;
                let data = self.data;
                let at = self.stop_after();
                // Interrupts are recognized after the next instruction: with
                // one waiting, the execution loop runs that; else the shadow
                // ends where the next instruction runs, in the block.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, DWORD [rbx + FLAGS]
                    ; or DWORD [rbx + FLAGS], IF
                    ; test eax, IF
                    ; jnz >was_set
                    ; mov BYTE [rbx + layout::IRQ_SHADOW as i32], 1
                    ; was_set:
                    ; cmp BYTE [rbx + layout::IRQ_READY as i32], 0
                    ; jne =>at
                );
                if self.ix + 1 < data.count() {
                    dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + layout::IRQ_SHADOW as i32], 0);
                }
            }
        }
    }

    /// ST(i)'s physical number, where the stack top is known.
    fn fpu_reg(&self, i: u8) -> Option<i32> {
        self.fpu_top.map(|top| ((top + i) & 7) as i32)
    }

    /// The operation moves the stack top by `n` (-1 for a push), and
    /// stores it in the CPU: the new one, where it is known.
    fn fpu_move_top(&mut self, n: i8) -> Option<i32> {
        self.fpu_top = self.fpu_top.map(|top| top.wrapping_add_signed(n) & 7);
        self.fpu_reg(0)
    }

    /// XMM`host` = ST(i)'s double, from the CPU. RAX is changed where the
    /// stack top isn't known.
    fn fpu_load(&mut self, host: u8, i: u8) {
        if let Some(p) = self.fpu_reg(i) {
            dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + FPU_F64 + p * 8]);
            return;
        }
        self.fpu_phys(RAX, i);
        dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + rax * 8 + FPU_F64]);
    }

    /// The host register with ST(i)'s double, loaded if none has it. RAX is
    /// changed where it is.
    fn value(&mut self, i: u8) -> u8 {
        self.values.st(i).unwrap_or_else(|| {
            let host = self.values.free();
            self.fpu_load(host, i);
            self.values.set_st(i, host, false);
            host
        })
    }

    /// FXCH's doubles: both in host registers, which change places. RAX
    /// and RCX hold the physical numbers of ST(0) and ST(i) where the stack
    /// top isn't known, and stay.
    fn exchange_values(&mut self, i: u8) {
        for (st, phys) in [(0, RAX), (i, RCX)] {
            if self.values.st(st).is_some() {
                continue;
            }
            let host = self.values.free();
            match self.fpu_reg(st) {
                Some(p) => dynasm!(self.ops
                    ; .arch x64
                    ; movsd Rx(host), QWORD [rbx + FPU_F64 + p * 8]
                ),
                None => dynasm!(self.ops
                    ; .arch x64
                    ; movsd Rx(host), QWORD [rbx + Rq(phys) * 8 + FPU_F64]
                ),
            }
            self.values.set_st(st, host, false);
        }
        self.values.exchange(i);
    }

    /// Where the tests ask for it (`DynState::check_fpu_values`), before an
    /// instruction: every host register that is kept for an ST(i) holds the
    /// double the `Cpu` has, one that is marked as a single's value is one,
    /// and every ST(i) in `fpu_doubles` is stale. RAX, RCX, RDX, XMM2 and
    /// the host's flags are changed.
    fn check_values(&mut self) {
        if !self.env.check_values {
            return;
        }
        let kept: Vec<(u8, u8)> =
            (0..8).filter_map(|i| Some((i, self.values.st(i)?))).collect();
        for (i, host) in kept {
            self.fpu_load(2, i);
            dynasm!(self.ops
                ; .arch x64
                ; movq rcx, Rx(host)
                ; movq rdx, xmm2
                ; cmp rcx, rdx
            );
            self.value_check(i, DIFFERS);
            if self.values.st_single(i) {
                // (A NaN's way through a single makes it quiet, which a
                // loaded one is already.)
                dynasm!(self.ops
                    ; .arch x64
                    ; cvtsd2ss xmm2, Rx(host)
                    ; cvtss2sd xmm2, xmm2
                    ; movq rcx, Rx(host)
                    ; movq rdx, xmm2
                    ; cmp rcx, rdx
                );
                self.value_check(i, NOT_A_SINGLE);
            }
        }
        let doubles = self.fpu_doubles;
        for i in (0..8).filter(|i| doubles >> i & 1 != 0) {
            self.fpu_phys(RAX, i);
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + rax + FPU_STALE], 1);
            self.value_check(i, NOT_STALE);
        }
        self.check_mmx();
    }

    /// Where the tests ask for it (`DynState::check_fpu_values`), after an
    /// `FpuGuard`'s test: every register has the double that the FPU
    /// instructions from here on may read. (None is in a host register.)
    fn check_doubles(&mut self) {
        if !self.env.check_values {
            return;
        }
        let holds: extern "sysv64" fn(*mut crate::cpu::Cpu) -> u32 = doubles_hold;
        self.save_for_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov rdi, rbx
            ; mov rax, QWORD holds as usize as i64
            ; call rax
        );
        self.restore_after_call();
        dynasm!(self.ops ; .arch x64 ; cmp eax, 1);
        self.value_check(0, NO_DOUBLE);
    }

    /// Check that the `Cpu` holds what is known of the MMX state.
    fn check_mmx(&mut self) {
        if self.mmx.late || self.fpu_has_doubles {
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_LATE], self.mmx.late as i8);
            self.value_check(0, NOT_MMX);
        }
        if self.mmx.entered {
            dynasm!(self.ops
                ; .arch x64
                ; mov rcx, QWORD [rbx + FPU_TOP]
                ; or rcx, QWORD [rbx + FPU_TAGS]
            );
            self.value_check(0, NOT_MMX);
        }
        for n in (0..8).filter(|n| self.mmx.fresh >> n & 1 != 0).collect::<Vec<u8>>() {
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_STALE + n as i32], 0);
            self.value_check(n, NOT_MMX);
            if self.mmx.ones >> n & 1 != 0 {
                let at = FPU_X80 + 16 * n as i32 + 8;
                dynasm!(self.ops ; .arch x64 ; cmp QWORD [rbx + at], 0xFFFF);
                self.value_check(n, NOT_MMX);
            }
        }
    }

    /// Report `what` for ST(i) (`value_differs`, with RCX and RDX) unless
    /// the host's flags say equal.
    fn value_check(&mut self, i: u8, what: u32) {
        let same = self.ops.new_dynamic_label();
        dynasm!(self.ops ; .arch x64 ; je =>same);
        let (values, eip) = (self.values, self.data.eips[self.ix]);
        let report: extern "sysv64" fn(*mut JitCtx, u32, u32, u32, u64, u64) = value_differs;
        self.save_for_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov r8, rcx
            ; mov r9, rdx
            ; mov rdi, r12
            ; mov esi, eip as i32
            ; mov edx, i as i32
            ; mov ecx, what as i32
            ; mov rax, QWORD report as usize as i64
            ; call rax
        );
        self.restore_after_call();
        // (It comes back: the block goes on to where it returns to Rust.)
        self.values = values;
        self.load_values(values);
        dynasm!(self.ops ; .arch x64 ; =>same);
    }

    /// The host registers of an operation a = a OP b: a's own, or a copy
    /// where an ST(i) read later is in the same one.
    fn fpu_operands(&mut self, a: X, b: X) -> (u8, u8) {
        let (mut from, b) = (self.values.x(a).0, self.values.x(b).0);
        self.values.keep(self.values_after);
        if self.values.shared(from) {
            let host = self.values.free();
            dynasm!(self.ops ; .arch x64 ; movapd Rx(host), Rx(from));
            from = host;
        }
        self.values.set_x(a, from, false);
        (from, b)
    }

    /// `reg` (RAX or RCX) = ST(i)'s physical number.
    fn fpu_phys(&mut self, reg: u8, i: u8) {
        if let Some(p) = self.fpu_reg(i) {
            dynasm!(self.ops ; .arch x64 ; mov Rd(reg), p);
            return;
        }
        dynasm!(self.ops ; .arch x64 ; mov Rd(reg), DWORD [rbx + FPU_TOP]);
        if i != 0 {
            dynasm!(self.ops ; .arch x64 ; add Rd(reg), i as i32 ; and Rd(reg), 7);
        }
    }

    /// `Uop::FpuGuard`: the instruction's handler runs it after all where
    /// CR0 has EM or TS set, or one of the registers in `valid` is empty.
    /// It also makes the doubles that MMX instructions left out. Only
    /// operations after one of the block's guards read the doubles, and
    /// the ones they keep in host registers are read after it too.
    fn fpu_guard(&mut self, valid: u8) {
        // (Every x87 instruction's operations start with it.)
        self.mmx = MmxKnown::default();
        // CR0 doesn't change within a block, and the registers the block
        // found or made valid stay so (`fpu_known`): checked once.
        // The doubles are there until an MMX instruction of the block
        // leaves one out. (A handler leaves none out, and runs no translated
        // code: `exec::Fetch` holds the recompiler, and a call of the
        // built-in Windows that calls the program back ends the block.)
        let tags = valid & !self.fpu_known;
        if self.fpu_has_doubles && tags == 0 {
            return;
        }
        let at = self.ops.new_dynamic_label();
        if !self.fpu_has_doubles {
            // CR0's EM and TS, and `Cpu::fpu_late` in the byte before it.
            const LATE_EM_TS: i32 = 0xFF | (EM_TS as i32) << 8;
            assert!(self.values.is_empty(), "doubles kept from before the guard's test");
            let (late, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
            dynasm!(self.ops
                ; .arch x64
                ; test DWORD [rbx + FPU_LATE], LATE_EM_TS
                ; jnz =>late
                ; =>back
            );
            self.slow.push(Slow::Doubles { at: late, back, bail: at });
            self.fpu_has_doubles = true;
            self.check_doubles();
        }
        if tags != 0 && self.fpu_top.is_none() {
            dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
        }
        for i in (0..8).filter(|i| tags >> i & 1 != 0) {
            if let Some(p) = self.fpu_reg(i as u8) {
                dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_TAGS + p], FPU_EMPTY ; je =>at);
            } else if i == 0 {
                dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + rax + FPU_TAGS], FPU_EMPTY ; je =>at);
            } else {
                dynasm!(self.ops
                    ; .arch x64
                    ; lea ecx, [rax + i]
                    ; and ecx, 7
                    ; cmp BYTE [rbx + rcx + FPU_TAGS], FPU_EMPTY
                    ; je =>at
                );
            }
        }
        self.fpu_cr0_checked = true;
        self.fpu_known |= valid;
        // The handler runs the instruction then, and the block stops after
        // it: what the code after it knows of the registers holds only
        // where this one's operations ran.
        let end = self.end();
        let (wb, reload) = (self.cache.dirty, self.cache.loaded);
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: true });
    }

    /// The handler runs the instruction being translated from `at`, and the
    /// code goes on after it (`Uop::Bail`), or with `leave` the block stops
    /// after it.
    fn bail(&mut self, at: DynamicLabel, leave: bool) {
        let end = self.end();
        let (wb, reload) = (self.cache.dirty, self.cache.loaded);
        let (ix, dirty) = (self.ix, self.dirty);
        self.slow.push(Slow::Bail { at, end, ix, dirty, wb, reload, leave });
    }

    /// `Uop::SimdGuard`: the handler runs the instruction after all where
    /// CR0 has EM or TS set, with `xmm` where CR4's OSFXSR is clear, or
    /// where one of the MMX registers in `mm` is stale.
    fn simd_guard(&mut self, xmm: bool, mm: u8) {
        // CR0 and CR4 don't change within a block (writes to them end it):
        // each is checked once.
        let osfxsr = xmm && !self.osfxsr_checked;
        let mm = mm & !self.mmx.fresh;
        if self.fpu_cr0_checked && !osfxsr && mm == 0 {
            return;
        }
        let at = self.ops.new_dynamic_label();
        if !self.fpu_cr0_checked {
            dynasm!(self.ops ; .arch x64 ; test BYTE [rbx + CR0], EM_TS ; jnz =>at);
        }
        if osfxsr {
            // OSFXSR is bit 9.
            dynasm!(self.ops ; .arch x64 ; test BYTE [rbx + CR4 + 1], 2 ; jz =>at);
        }
        for n in (0..8).filter(|n| mm >> n & 1 != 0) {
            dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_STALE + n], 0 ; jne =>at);
        }
        self.fpu_cr0_checked = true;
        self.osfxsr_checked |= xmm;
        self.mmx.fresh |= mm;
        // As after an `FpuGuard`'s handler call, the block stops after it.
        self.bail(at, true);
    }

    /// `Uop::VLoad`.
    fn vload(&mut self, x: X, src: VSrc) {
        let x = x.0;
        match src {
            VSrc::R(Vr::Mm(n)) => {
                let at = FPU_X80 + 16 * n as i32;
                dynasm!(self.ops ; .arch x64 ; movq Rx(x), QWORD [rbx + at]);
            }
            VSrc::R(Vr::Xmm(n)) => {
                let at = XMM + 16 * n as i32;
                dynasm!(self.ops ; .arch x64 ; movups Rx(x), [rbx + at]);
            }
            VSrc::T(t) => dynasm!(self.ops ; .arch x64 ; movd Rx(x), Rd(r(t))),
            VSrc::Mem { m, size: 8 } => {
                dynasm!(self.ops ; .arch x64 ; movq Rx(x), QWORD [r13 + Rq(r(m))]);
            }
            VSrc::Mem { m, .. } => dynasm!(self.ops ; .arch x64 ; movups Rx(x), [r13 + Rq(r(m))]),
        }
    }

    /// `Uop::VSet`. MMn is the significand of physical FPU register n, whose
    /// sign and exponent become all ones (`mmx::set_mm`); its double is
    /// then a NaN, or an infinity where its 63 bits below the integer bit
    /// are 0 (`F80::get_f64`).
    fn vset(&mut self, dst: Vr, x: u8) {
        match dst {
            Vr::Xmm(n) => {
                let at = XMM + 16 * n as i32;
                dynasm!(self.ops ; .arch x64 ; movups [rbx + at], Rx(x));
            }
            Vr::Mm(n) => {
                let (at, bit, n) = (FPU_X80 + 16 * n as i32, 1u8 << n, n as i32);
                dynasm!(self.ops
                    ; .arch x64
                    ; movq QWORD [rbx + at], Rx(x)
                );
                if self.mmx.ones & bit == 0 {
                    dynasm!(self.ops ; .arch x64 ; mov QWORD [rbx + at + 8], 0xFFFF);
                }
                if self.mmx.fresh & bit == 0 {
                    dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + FPU_STALE + n], 0);
                }
                // The double is left out: only an FPU instruction reads it,
                // whose `FpuGuard` makes it first.
                if !self.mmx.late {
                    dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + FPU_LATE], 1);
                }
                self.mmx.fresh |= bit;
                self.mmx.ones |= bit;
                self.mmx.late = true;
                self.fpu_has_doubles = false;
            }
        }
    }

    /// `Uop::VOp`.
    fn vop(&mut self, op: VOp, a: u8, b: u8) {
        macro_rules! op {
            ($($t:tt)*) => { dynasm!(self.ops ; .arch x64 ; $($t)*) };
        }
        match op {
            VOp::Andps => op!(andps Rx(a), Rx(b)),
            VOp::Andnps => op!(andnps Rx(a), Rx(b)),
            VOp::Orps => op!(orps Rx(a), Rx(b)),
            VOp::Xorps => op!(xorps Rx(a), Rx(b)),
            VOp::Unpcklps => op!(unpcklps Rx(a), Rx(b)),
            VOp::Unpckhps => op!(unpckhps Rx(a), Rx(b)),
            VOp::Shufps(n) => op!(shufps Rx(a), Rx(b), n as i8),
            VOp::Movss => op!(movss Rx(a), Rx(b)),
            VOp::Movsd => op!(movsd Rx(a), Rx(b)),
            VOp::Movlhps => op!(movlhps Rx(a), Rx(b)),
            VOp::Movhlps => op!(movhlps Rx(a), Rx(b)),
            VOp::Paddb => op!(paddb Rx(a), Rx(b)),
            VOp::Paddw => op!(paddw Rx(a), Rx(b)),
            VOp::Paddd => op!(paddd Rx(a), Rx(b)),
            VOp::Paddsb => op!(paddsb Rx(a), Rx(b)),
            VOp::Paddsw => op!(paddsw Rx(a), Rx(b)),
            VOp::Paddusb => op!(paddusb Rx(a), Rx(b)),
            VOp::Paddusw => op!(paddusw Rx(a), Rx(b)),
            VOp::Psubb => op!(psubb Rx(a), Rx(b)),
            VOp::Psubw => op!(psubw Rx(a), Rx(b)),
            VOp::Psubd => op!(psubd Rx(a), Rx(b)),
            VOp::Psubsb => op!(psubsb Rx(a), Rx(b)),
            VOp::Psubsw => op!(psubsw Rx(a), Rx(b)),
            VOp::Psubusb => op!(psubusb Rx(a), Rx(b)),
            VOp::Psubusw => op!(psubusw Rx(a), Rx(b)),
            VOp::Pmullw => op!(pmullw Rx(a), Rx(b)),
            VOp::Pmulhw => op!(pmulhw Rx(a), Rx(b)),
            VOp::Pmulhuw => op!(pmulhuw Rx(a), Rx(b)),
            VOp::Pmaddwd => op!(pmaddwd Rx(a), Rx(b)),
            VOp::Pcmpeqb => op!(pcmpeqb Rx(a), Rx(b)),
            VOp::Pcmpeqw => op!(pcmpeqw Rx(a), Rx(b)),
            VOp::Pcmpeqd => op!(pcmpeqd Rx(a), Rx(b)),
            VOp::Pcmpgtb => op!(pcmpgtb Rx(a), Rx(b)),
            VOp::Pcmpgtw => op!(pcmpgtw Rx(a), Rx(b)),
            VOp::Pcmpgtd => op!(pcmpgtd Rx(a), Rx(b)),
            VOp::Pand => op!(pand Rx(a), Rx(b)),
            VOp::Pandn => op!(pandn Rx(a), Rx(b)),
            VOp::Por => op!(por Rx(a), Rx(b)),
            VOp::Pxor => op!(pxor Rx(a), Rx(b)),
            VOp::Pavgb => op!(pavgb Rx(a), Rx(b)),
            VOp::Pavgw => op!(pavgw Rx(a), Rx(b)),
            VOp::Pminub => op!(pminub Rx(a), Rx(b)),
            VOp::Pmaxub => op!(pmaxub Rx(a), Rx(b)),
            VOp::Pminsw => op!(pminsw Rx(a), Rx(b)),
            VOp::Pmaxsw => op!(pmaxsw Rx(a), Rx(b)),
            VOp::Psadbw => op!(psadbw Rx(a), Rx(b)),
            VOp::Psllw => op!(psllw Rx(a), Rx(b)),
            VOp::Pslld => op!(pslld Rx(a), Rx(b)),
            VOp::Psllq => op!(psllq Rx(a), Rx(b)),
            VOp::Psrlw => op!(psrlw Rx(a), Rx(b)),
            VOp::Psrld => op!(psrld Rx(a), Rx(b)),
            VOp::Psrlq => op!(psrlq Rx(a), Rx(b)),
            VOp::Psraw => op!(psraw Rx(a), Rx(b)),
            VOp::Psrad => op!(psrad Rx(a), Rx(b)),
            VOp::ShiftImm(shift, n) => {
                let n = n as i8;
                match shift {
                    VShift::Psllw => op!(psllw Rx(a), n),
                    VShift::Pslld => op!(pslld Rx(a), n),
                    VShift::Psllq => op!(psllq Rx(a), n),
                    VShift::Psrlw => op!(psrlw Rx(a), n),
                    VShift::Psrld => op!(psrld Rx(a), n),
                    VShift::Psrlq => op!(psrlq Rx(a), n),
                    VShift::Psraw => op!(psraw Rx(a), n),
                    VShift::Psrad => op!(psrad Rx(a), n),
                }
            }
            // The two quadwords side by side, packed into the low one.
            VOp::Packsswb => op!(punpcklqdq Rx(a), Rx(b) ; packsswb Rx(a), Rx(a)),
            VOp::Packssdw => op!(punpcklqdq Rx(a), Rx(b) ; packssdw Rx(a), Rx(a)),
            VOp::Packuswb => op!(punpcklqdq Rx(a), Rx(b) ; packuswb Rx(a), Rx(a)),
            VOp::Punpcklbw => op!(punpcklbw Rx(a), Rx(b)),
            VOp::Punpcklwd => op!(punpcklwd Rx(a), Rx(b)),
            VOp::Punpckldq => op!(punpckldq Rx(a), Rx(b)),
            // Interleaving the whole quadwords leaves the high dwords' lanes
            // in the high quadword.
            VOp::Punpckhbw => op!(punpcklbw Rx(a), Rx(b) ; psrldq Rx(a), 8),
            VOp::Punpckhwd => op!(punpcklwd Rx(a), Rx(b) ; psrldq Rx(a), 8),
            VOp::Punpckhdq => op!(punpckldq Rx(a), Rx(b) ; psrldq Rx(a), 8),
            VOp::Pshufw(n) => op!(pshuflw Rx(a), Rx(b), n as i8),
            VOp::Rcp { .. } | VOp::Rsqrt { .. } => self.approximation(op, a, b),
        }
    }

    /// `VOp::Rcp` and `VOp::Rsqrt`, as `sse::float` approximates them: the
    /// exact result rounded to the nearest single, a denormal operand
    /// counted as zero and a result below the normals flushed to zero,
    /// with no exception flag set, whatever the guest's MXCSR says. The
    /// host's MXCSR is set to that (nearest, DAZ, FTZ, all masked) around
    /// the operation, and comes back without its flags, as `Slow::VFloat`
    /// puts it back.
    ///
    /// The reciprocal is a single division: rounding the double quotient
    /// to a single, as the handler does, gives the same single, since a
    /// double has more than twice a single's bits. The reciprocal square
    /// root is the handler's own sequence on doubles: the square root,
    /// one divided by it, then rounded to a single.
    fn approximation(&mut self, op: VOp, a: u8, b: u8) {
        macro_rules! op {
            ($($t:tt)*) => { dynasm!(self.ops ; .arch x64 ; $($t)*) };
        }
        op!(
            mov DWORD [r12 + CTX_MXCSR], 0x9FC0
            ; ldmxcsr [r12 + CTX_MXCSR]
        );
        match op {
            VOp::Rcp { scalar: true } => op!(
                mov eax, 0x3F80_0000
                ; movd xmm2, eax
                ; divss xmm2, Rx(b)
                ; movss Rx(a), xmm2
            ),
            VOp::Rcp { scalar: false } => op!(
                mov eax, 0x3F80_0000
                ; movd xmm2, eax
                ; shufps xmm2, xmm2, 0
                ; divps xmm2, Rx(b)
                ; movaps Rx(a), xmm2
            ),
            VOp::Rsqrt { scalar: true } => op!(
                cvtss2sd xmm2, Rx(b)
                ; sqrtsd xmm2, xmm2
                ; mov rax, QWORD 1f64.to_bits() as i64
                ; movq xmm3, rax
                ; divsd xmm3, xmm2
                ; cvtsd2ss xmm3, xmm3
                ; movss Rx(a), xmm3
            ),
            VOp::Rsqrt { scalar: false } => op!(
                // Singles 0 and 1 in XMM2, 2 and 3 in XMM3, as doubles.
                cvtps2pd xmm2, Rx(b)
                ; movhlps xmm3, Rx(b)
                ; cvtps2pd xmm3, xmm3
                ; sqrtpd xmm2, xmm2
                ; sqrtpd xmm3, xmm3
                ; mov rax, QWORD 1f64.to_bits() as i64
                ; movq xmm4, rax
                ; punpcklqdq xmm4, xmm4
                ; movapd xmm5, xmm4
                ; divpd xmm4, xmm2
                ; divpd xmm5, xmm3
                ; cvtpd2ps xmm4, xmm4
                ; cvtpd2ps xmm5, xmm5
                ; movlhps xmm4, xmm5
                ; movaps Rx(a), xmm4
            ),
            _ => unreachable!(),
        }
        op!(ldmxcsr [r12 + CTX_MXCSR + 4]);
    }

    /// `Uop::VFloat`: the operation under the guest's rounding and flush to
    /// zero with every exception masked, its exceptions added to the
    /// guest's MXCSR, and the host's MXCSR back as Rust has it, with its
    /// exception flags clear. An exception the guest doesn't mask goes to
    /// the handler, which raises it.
    ///
    /// Loading MXCSR is slow, and an SSE loop pays for two loads an
    /// operation. Most of the time neither is needed: where the guest
    /// masks every exception and has the host's rounding, flush to zero and
    /// DAZ, and has every exception flag the host's MXCSR has set already,
    /// the operation runs under the host's MXCSR as it is, and the flags
    /// set after it that the guest doesn't have yet are exactly those it
    /// raised. (The host's flags are cleared where the slow way puts its
    /// MXCSR back, so after that they come from the guest's operations,
    /// and the FPU's, which mostly set the guest's too.)
    fn vfloat(&mut self, op: VFloatOp, scalar: bool, a: u8, b: u8) {
        let (at, slow) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
        // With underflow unmasked, an exact tiny result underflows too,
        // which the host's masked UE doesn't report: the handler runs it.
        if let VFloatOp::Add | VFloatOp::Sub | VFloatOp::Mul | VFloatOp::Div = op {
            dynasm!(self.ops ; .arch x64 ; test DWORD [rbx + MXCSR], 0x800 ; jz =>at);
        }
        dynasm!(self.ops
            ; .arch x64
            ; stmxcsr [r12 + CTX_MXCSR]
            ; mov ecx, DWORD [r12 + CTX_MXCSR]
            ; mov eax, DWORD [rbx + MXCSR]
            // The same rounding, flush to zero, DAZ and masks,
            ; mov edx, ecx
            ; xor edx, eax
            ; test edx, 0xFFC0
            ; jnz =>slow
            // all exceptions masked,
            ; not eax
            ; test eax, 0x1F80
            ; jnz =>slow
            // and no flag the host has that the guest hasn't.
            ; and eax, ecx
            ; test eax, 0x3F
            ; jnz =>slow
        );
        self.vfloat_op(op, scalar, a, b);
        let back = self.ops.new_dynamic_label();
        dynasm!(self.ops
            ; .arch x64
            ; stmxcsr [r12 + CTX_MXCSR]
            ; mov eax, DWORD [r12 + CTX_MXCSR]
            ; and eax, 0x3F
            ; or DWORD [rbx + MXCSR], eax
            ; =>back
        );
        // The slow way, which loads MXCSR, goes after the block's code.
        self.slow.push(Slow::VFloat { at: slow, back, bail: at, op, scalar, a, b });
        self.bail(at, false);
    }

    /// The host instruction of `Uop::VFloat`'s operation, on host registers
    /// XMM`a` and XMM`b`.
    fn vfloat_op(&mut self, op: VFloatOp, scalar: bool, a: u8, b: u8) {
        macro_rules! op {
            ($($t:tt)*) => { dynasm!(self.ops ; .arch x64 ; $($t)*) };
        }
        match (op, scalar) {
            (VFloatOp::Add, false) => op!(addps Rx(a), Rx(b)),
            (VFloatOp::Add, true) => op!(addss Rx(a), Rx(b)),
            (VFloatOp::Sub, false) => op!(subps Rx(a), Rx(b)),
            (VFloatOp::Sub, true) => op!(subss Rx(a), Rx(b)),
            (VFloatOp::Mul, false) => op!(mulps Rx(a), Rx(b)),
            (VFloatOp::Mul, true) => op!(mulss Rx(a), Rx(b)),
            (VFloatOp::Div, false) => op!(divps Rx(a), Rx(b)),
            (VFloatOp::Div, true) => op!(divss Rx(a), Rx(b)),
            (VFloatOp::Min, false) => op!(minps Rx(a), Rx(b)),
            (VFloatOp::Min, true) => op!(minss Rx(a), Rx(b)),
            (VFloatOp::Max, false) => op!(maxps Rx(a), Rx(b)),
            (VFloatOp::Max, true) => op!(maxss Rx(a), Rx(b)),
            (VFloatOp::Sqrt, false) => op!(sqrtps Rx(a), Rx(b)),
            (VFloatOp::Sqrt, true) => op!(sqrtss Rx(a), Rx(b)),
            (VFloatOp::Cmp(p), false) => op!(cmpps Rx(a), Rx(b), p as i8),
            (VFloatOp::Cmp(p), true) => op!(cmpss Rx(a), Rx(b), p as i8),
            // Of the low two singles only: the high ones 0, which convert
            // without an exception.
            (VFloatOp::ToInt { truncate: false }, false) => {
                op!(movq xmm2, Rx(b) ; cvtps2dq Rx(a), xmm2)
            }
            (VFloatOp::ToInt { truncate: true }, false) => {
                op!(movq xmm2, Rx(b) ; cvttps2dq Rx(a), xmm2)
            }
            (VFloatOp::FromInt, false) => {
                op!(movq xmm2, Rx(b) ; cvtdq2ps xmm2, xmm2 ; movsd Rx(a), xmm2)
            }
            (VFloatOp::ToInt { truncate: false }, true) => {
                op!(cvtss2si eax, Rx(b) ; movd Rx(a), eax)
            }
            (VFloatOp::ToInt { truncate: true }, true) => {
                op!(cvttss2si eax, Rx(b) ; movd Rx(a), eax)
            }
            (VFloatOp::FromInt, true) => op!(movd eax, Rx(b) ; cvtsi2ss Rx(a), eax),
            // EFLAGS' ZF (0x40), PF (4) and CF (1).
            (VFloatOp::Compare { signaling }, _) => {
                if signaling {
                    op!(comiss Rx(a), Rx(b));
                } else {
                    op!(ucomiss Rx(a), Rx(b));
                }
                self.host_flags();
                op!(and eax, 0x45 ; movd Rx(a), eax);
            }
        }
    }

    /// The rounding bits of the control word's upper byte (0 to nearest,
    /// 0xC toward zero), where they are known here.
    fn rounding(&self) -> Option<u8> {
        self.fpu_rounding.map(|rounding| rounding & 0xC)
    }

    /// `Uop::FBailPrecise`: the handler runs the instruction where `when`
    /// holds and one of the registers in `regs` isn't stale and has
    /// significand bits below a double's 53, or for `Precise::Directed` is
    /// a number below a double's normal range.
    fn fpu_bail_precise(&mut self, regs: u8, when: Precise) {
        if regs & !self.fpu_doubles == 0 {
            return;
        }
        if matches!(when, Precise::Directed) && self.rounding() == Some(0) {
            return;
        }
        let at = self.ops.new_dynamic_label();
        match when {
            Precise::Directed => {
                dynasm!(self.ops ; .arch x64 ; test WORD [rbx + FPU_CONTROL], 0xC00 ; jz >precise_done);
            }
            Precise::Int(x) => {
                // A multiple of 1/2: the significand bits below 2^-1, for
                // an exponent e from -1 to 51, are 0. (Below 1/2 the
                // value isn't one, from 2^52 on it is.)
                dynasm!(self.ops
                    ; .arch x64
                    ; movq rax, Rx(x.0)
                    ; mov rdx, rax
                    ; shr rdx, 52
                    ; and edx, 0x7FF
                    ; cmp edx, 1023 + 52
                    ; jae >precise_regs
                    ; cmp edx, 1023 - 1
                    ; jb >precise_done
                    ; mov ecx, 1023 + 51
                    ; sub ecx, edx
                    ; mov edx, 1
                    ; shl rdx, cl
                    ; dec rdx
                    ; test rax, rdx
                    ; jnz >precise_done
                );
            }
        }
        dynasm!(self.ops ; .arch x64 ; precise_regs:);
        self.fpu_beyond_double(regs, None, matches!(when, Precise::Directed), at);
        dynasm!(self.ops ; .arch x64 ; precise_done:);
        self.fpu_bail(at);
    }

    /// `Uop::FCom`.
    fn fpu_compare(&mut self, a: X, b: X, regs: u8) {
        // C0 and C3 are where CF and ZF are in AX after LAHF. (C2 is PF's
        // place, which is clear: the handler has the unordered.)
        const C0_C3: i32 = 0x4100;
        const C0_TO_C3: i32 = 0x4700;
        let at = self.ops.new_dynamic_label();
        dynasm!(self.ops ; .arch x64 ; ucomisd Rx(a.0), Rx(b.0) ; jp =>at);
        if has_lahf() {
            dynasm!(self.ops ; .arch x64 ; lahf);
        } else {
            dynasm!(self.ops ; .arch x64 ; pushfq ; pop rax ; shl eax, 8);
        }
        dynasm!(self.ops ; .arch x64 ; and eax, C0_C3 ; mov edx, eax);
        self.fpu_beyond_double(regs, Some(1 << 14), true, at);
        dynasm!(self.ops
            ; .arch x64
            ; movzx eax, WORD [rbx + FPU_FLAGS]
            ; and eax, !C0_TO_C3
            ; or eax, edx
            ; mov WORD [rbx + FPU_FLAGS], ax
        );
        self.fpu_bail(at);
    }

    /// Go to `at` where one of the registers in `regs` isn't stale and has
    /// significand bits below a double's 53, or with `tiny` is a number
    /// below a double's normal range (`FpuRegs::beyond_double`). For a
    /// compare, with the bit of EDX that says the doubles are equal: only
    /// where it is set, but also for a format the FPU doesn't take. EDX
    /// stays.
    fn fpu_beyond_double(
        &mut self,
        regs: u8,
        equal: Option<i32>,
        tiny: bool,
        at: DynamicLabel,
    ) {
        let regs = regs & !self.fpu_doubles;
        if regs == 0 {
            return;
        }
        if self.fpu_top.is_none() {
            dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
        }
        for i in (0..8).filter(|i| regs >> i & 1 != 0) {
            match self.fpu_reg(i as u8) {
                Some(p) => dynasm!(self.ops ; .arch x64 ; mov ecx, p),
                None => dynasm!(self.ops ; .arch x64 ; lea ecx, [rax + i] ; and ecx, 7),
            }
            dynasm!(self.ops
                ; .arch x64
                ; cmp BYTE [rbx + rcx + FPU_STALE], 0
                ; jne >precise_next
                ; shl ecx, 4
            );
            if let Some(equal) = equal {
                // A nonzero exponent with the integer bit clear: a format
                // the FPU doesn't take. The bits below a double's only
                // where the doubles are equal.
                dynasm!(self.ops
                    ; .arch x64
                    ; test BYTE [rbx + rcx + FPU_X80 + 7], 0x80u8 as i8
                    ; jnz >precise_int
                    ; test WORD [rbx + rcx + FPU_X80 + 8], 0x7FFF
                    ; jnz =>at
                    ; precise_int:
                    ; test edx, equal
                    ; jz >precise_next
                );
            }
            dynasm!(self.ops
                ; .arch x64
                ; test WORD [rbx + rcx + FPU_X80], 0x7FF
                ; jnz =>at
            );
            if tiny {
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp QWORD [rbx + rcx + FPU_X80], 0
                    ; je >precise_next
                    ; movzx ecx, WORD [rbx + rcx + FPU_X80 + 8]
                    ; and ecx, 0x7FFF
                    ; cmp ecx, crate::f80::LEAST_DOUBLE as i32
                    ; jb =>at
                );
            }
            dynasm!(self.ops ; .arch x64 ; precise_next:);
        }
    }

    /// At `at`, the handler runs the FPU instruction, whose operations have
    /// changed nothing, and the block ends after it.
    fn fpu_bail(&mut self, at: DynamicLabel) {
        let end = self.end();
        let (wb, reload) = (self.cache.dirty, self.cache.loaded);
        self.slow.push(Slow::Bail { at, end, ix: self.ix, dirty: self.dirty, wb, reload, leave: true });
    }

    /// Make the double in XMM register `x` what an FPU register holds
    /// (`f80::canon_f64`): a NaN quiet.
    fn fpu_canon(&mut self, x: u8) {
        dynasm!(self.ops
            ; .arch x64
            ; movq rcx, Rx(x)
            ; mov rdx, rcx
            ; shr rdx, 52
            ; not edx
            ; test edx, 0x7FF
            ; jnz >canon_done
            ; mov rdx, rcx
            ; shl rdx, 12
            ; jz >canon_done
            ; bts rcx, 51
            ; movq Rx(x), rcx
            ; canon_done:
        );
    }

    /// Call `jit_far_call`: its checks of `sel:off`, or (None) its load.
    fn far_call(&mut self, target: Option<(T, T)>, next: u32) {
        self.save_for_call();
        match target {
            Some((sel, off)) => dynasm!(self.ops
                ; .arch x64
                ; mov edx, Rd(r(off))
                ; mov ecx, Rd(r(sel))
                ; xor r8d, r8d
            ),
            None => dynasm!(self.ops ; .arch x64 ; mov edx, next as i32 ; mov r8d, 1),
        }
        dynasm!(self.ops
            ; .arch x64
            ; mov rdi, rbx
            ; mov rsi, r12
            ; call QWORD [r12 + CTX_FAR_CALL]
        );
        self.restore_after_call();
    }

    /// `Uop::FAddSt` (`value` None) and `Uop::FAddValue` (the double in X
    /// and the kind): ST(dst) = ST(a) + ST(b), or - with `sub`, 8 for the
    /// value. Where the control word rounds to nearest or chops at 24 or 53
    /// bits as it did when the block was translated (`Env::fpu_control`),
    /// the code has the trampoline's sum (`narrow_addsub`) inline for its
    /// common case: both operands registers that aren't empty and whose
    /// doubles are their values (stale), or the value, and a sum that is 0
    /// or a normal double, rounded at 24 bits where that keeps it normal. It
    /// computes what the routine computes for that case, step for step,
    /// and calls the routine (`fpu_sum_call`, after the block's code) for
    /// anything else, before it has changed anything: the control word is
    /// checked on every sum, or once by a block translated for it
    /// (`fpu_rounding`), so a block runs right under any control word.
    fn fpu_sum(&mut self, regs: [u8; 3], sub: bool, value: Option<(X, u32)>) {
        let cw = self.env.fpu_control;
        // Precision 24 (0) or 53 (2) bits, rounding to nearest (0) or
        // toward zero (0xC).
        let (p24, chop) = match cw >> 8 & 0xF {
            0 => (true, false),
            2 => (false, false),
            0xC => (true, true),
            0xE => (false, true),
            _ => return self.fpu_sum_call(regs, sub, value),
        };
        let [a, b, dst] = regs;
        let x = value.map_or(0, |(x, _)| x.0);
        let (at, back, store) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
        if self.fpu_rounding.is_none() {
            dynasm!(self.ops
                ; .arch x64
                ; cmp BYTE [rbx + FPU_CONTROL + 1], (cw >> 8) as i8
                ; jne =>at
            );
        }
        // The physical registers of a in R8D and b in R9D (RAX where it is
        // ST(0)), or known (`fpu_reg`): not empty, and their doubles their
        // values, as `narrow_operand` takes them.
        let mut phys = [RAX; 2];
        if self.fpu_top.is_none() {
            dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
        }
        for (k, (i, reg)) in [(a, R8), (b, R9)].into_iter().enumerate() {
            if i == 8 {
                continue;
            }
            let (known, double) = (self.fpu_known >> i & 1 != 0, self.fpu_doubles >> i & 1 != 0);
            if let Some(p) = self.fpu_reg(i) {
                if !known {
                    dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_TAGS + p], FPU_EMPTY ; je =>at);
                }
                if !double {
                    dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + FPU_STALE + p], 0 ; je =>at);
                }
                continue;
            }
            if i != 0 {
                dynasm!(self.ops ; .arch x64 ; lea Rd(reg), [rax + i as i32] ; and Rd(reg), 7);
                phys[k] = reg;
            }
            let p = phys[k];
            if !known {
                dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + Rq(p) + FPU_TAGS], FPU_EMPTY ; je =>at);
            }
            if !double {
                dynasm!(self.ops ; .arch x64 ; cmp BYTE [rbx + Rq(p) + FPU_STALE], 0 ; je =>at);
            }
        }
        // The operands that are in host registers, and where the sum is
        // made: rounded to 53 bits to nearest, it is the result as it is,
        // in the host register that ST(dst) gets (a's own where nothing
        // else is in it).
        let (in_a, in_b) = (self.values_of(a), self.values_of(b));
        let read = self.values_after >> dst & 1 != 0;
        let direct = read && !chop && !p24;
        let host = if !read {
            0
        } else if let Some(host) = in_a.filter(|&h| direct && Some(h) != in_b && !self.value_kept(h, dst)) {
            host
        } else {
            self.values.free()
        };
        let left = if direct { host } else { 2 };
        if a == 8 {
            dynasm!(self.ops ; .arch x64 ; movapd Rx(left), Rx(x));
        } else if let Some(host) = in_a {
            if host != left {
                dynasm!(self.ops ; .arch x64 ; movapd Rx(left), Rx(host));
            }
        } else {
            self.fpu_sum_operand(left, a, phys[0]);
        }
        // The routine adds b with its sign turned for a difference, which
        // is the same IEEE operation, signs of zeros included.
        if chop {
            // The operands stay in XMM2 and XMM3, for `chop_sum`.
            if b == 8 {
                dynasm!(self.ops ; .arch x64 ; movapd xmm3, Rx(x));
            } else if let Some(host) = in_b {
                dynasm!(self.ops ; .arch x64 ; movapd xmm3, Rx(host));
            } else {
                self.fpu_sum_operand(3, b, phys[1]);
            }
            dynasm!(self.ops ; .arch x64 ; movapd xmm4, xmm2);
        }
        let from = if b == 8 { Some(x) } else { in_b };
        let known = (b != 8).then(|| self.fpu_reg(b)).flatten();
        match (from, sub, known.map(|p| FPU_F64 + p * 8)) {
            _ if chop && sub => dynasm!(self.ops ; .arch x64 ; subsd xmm4, xmm3),
            _ if chop => dynasm!(self.ops ; .arch x64 ; addsd xmm4, xmm3),
            (Some(b), false, _) => dynasm!(self.ops ; .arch x64 ; addsd Rx(left), Rx(b)),
            (Some(b), true, _) => dynasm!(self.ops ; .arch x64 ; subsd Rx(left), Rx(b)),
            (None, false, Some(from)) => dynasm!(self.ops ; .arch x64 ; addsd Rx(left), QWORD [rbx + from]),
            (None, true, Some(from)) => dynasm!(self.ops ; .arch x64 ; subsd Rx(left), QWORD [rbx + from]),
            (None, false, None) => dynasm!(self.ops ; .arch x64 ; addsd Rx(left), QWORD [rbx + Rq(phys[1]) * 8 + FPU_F64]),
            (None, true, None) => dynasm!(self.ops ; .arch x64 ; subsd Rx(left), QWORD [rbx + Rq(phys[1]) * 8 + FPU_F64]),
        }
        // A zero sum is exact and the host's sign is the one rounding to
        // nearest and chopping give; any other sum but a normal double is
        // the routine's.
        let sum = if chop { 4 } else { left };
        dynasm!(self.ops
            ; .arch x64
            ; movq rdx, Rx(sum)
            ; mov rcx, rdx
            ; shl rcx, 1
            ; jz =>store
            ; shr rcx, 53
            ; dec ecx
            ; cmp ecx, 0x7FD
            ; ja =>at
        );
        if chop {
            // The exact sum chopped at 53 bits, and that chopped at 24. The
            // result stays normal: below 2^-1021 every sum of doubles is
            // exact, and from there a step down can't leave the normals.
            if p24 {
                // With any of its low 29 bits set, the double sum and the
                // exact one have the same 24 bits.
                dynasm!(self.ops ; .arch x64 ; test edx, 0x1FFF_FFFF ; jnz >cut);
            }
            self.chop_sum(sub);
            if p24 {
                dynasm!(self.ops ; .arch x64 ; cut: ; and rdx, -0x2000_0000);
            }
        } else if p24 {
            // As `narrow_addsub`'s `p24` and `round24` to nearest. Nothing
            // becomes a single: the precision control cuts the significand
            // to 24 bits and keeps the 80 bits' exponent, so the result is
            // a normal double with 24 bits, stored as the register's
            // double, inside a single's range or not. A sum with its
            // low 29 bits 0 already has 24 bits, and the exact sum, less
            // than half a double's unit away, rounds to it too.
            // One halfway between two singles (low 28 bits 0, bit 28 set)
            // needs the exact sum's error, which the routine works out.
            // Others round up from a half, or from a half where the
            // single below is odd, and must stay normal.
            dynasm!(self.ops
                ; .arch x64
                ; test edx, 0x1FFF_FFFF
                ; jz =>store
                ; test edx, 0x0FFF_FFFF
                ; jz =>at
                ; mov ecx, 0x0FFF_FFFF
                ; bt rdx, 29
                ; adc rdx, rcx
                ; and rdx, -0x2000_0000
                ; mov rcx, rdx
                ; shl rcx, 1
                ; shr rcx, 53
                ; dec ecx
                ; cmp ecx, 0x7FD
                ; ja =>at
            );
        }
        // ST(dst), which is a or b: the double alone.
        let d = if dst == a { phys[0] } else { phys[1] };
        dynasm!(self.ops ; .arch x64 ; =>store);
        match self.fpu_reg(dst) {
            Some(p) => dynasm!(self.ops
                ; .arch x64
                ; mov QWORD [rbx + FPU_F64 + p * 8], rdx
                ; mov BYTE [rbx + FPU_STALE + p], 1
            ),
            None => dynasm!(self.ops
                ; .arch x64
                ; mov QWORD [rbx + Rq(d) * 8 + FPU_F64], rdx
                ; mov BYTE [rbx + Rq(d) + FPU_STALE], 1
            ),
        }
        if read && !direct {
            dynasm!(self.ops ; .arch x64 ; movq Rx(host), rdx);
        }
        dynasm!(self.ops ; .arch x64 ; =>back);
        self.values.set_st(dst, host, false);
        self.values.keep(self.values_after);
        let values = self.keep_values();
        self.slow.push(Slow::FpuSum { at, back, regs, sub, value, values });
    }

    /// The host register of `fpu_sum`'s operand ST(i), if it is in one.
    fn values_of(&self, i: u8) -> Option<u8> {
        if i == 8 { None } else { self.values.st(i) }
    }

    /// Whether an ST(i) read after a sum goes to ST(dst), other than that,
    /// is in host register `host`.
    fn value_kept(&self, host: u8, dst: u8) -> bool {
        let mut values = self.values;
        values.keep(self.values_after & !(1 << dst));
        values.shared(host)
    }

    /// XMM`to` = the double of ST(i), whose physical number is in register
    /// `phys` where it isn't known.
    fn fpu_sum_operand(&mut self, to: u8, i: u8, phys: u8) {
        match self.fpu_reg(i) {
            Some(p) => dynasm!(self.ops ; .arch x64 ; movsd Rx(to), QWORD [rbx + FPU_F64 + p * 8]),
            None => {
                dynasm!(self.ops ; .arch x64 ; movsd Rx(to), QWORD [rbx + Rq(phys) * 8 + FPU_F64])
            }
        }
    }

    /// The double sum in RDX and XMM4 (rounded to nearest) of XMM2 and XMM3,
    /// or their difference with `sub`, chopped instead: its neighbour
    /// toward zero where the exact sum is nearer to zero. RCX, R10, XMM2,
    /// XMM3 and XMM5 are changed (RAX is ST(0)'s number, where that isn't
    /// known).
    fn chop_sum(&mut self, sub: bool) {
        // What the sum left out, as `narrow_addsub`'s `error` has it, with
        // part = sum - a: (a - (sum - part)) + (b - part), and for a
        // difference (a - (sum - part)) - (b + part).
        dynasm!(self.ops ; .arch x64 ; movapd xmm5, xmm4 ; subsd xmm5, xmm2);
        if sub {
            dynasm!(self.ops ; .arch x64 ; addsd xmm3, xmm5);
        } else {
            dynasm!(self.ops ; .arch x64 ; subsd xmm3, xmm5);
        }
        dynasm!(self.ops ; .arch x64 ; subsd xmm5, xmm4 ; addsd xmm2, xmm5);
        if sub {
            dynasm!(self.ops ; .arch x64 ; subsd xmm2, xmm3);
        } else {
            dynasm!(self.ops ; .arch x64 ; addsd xmm2, xmm3);
        }
        // Less one where that isn't 0 (RCX all ones) and its sign isn't
        // the sum's (R10 negative): no branch, as games' sums go either
        // way.
        dynasm!(self.ops
            ; .arch x64
            ; movq r10, xmm2
            ; lea rcx, [r10 + r10]
            ; xor r10, rdx
            ; neg rcx
            ; sbb rcx, rcx
            ; and r10, rcx
            ; sar r10, 63
            ; add rdx, r10
        );
    }

    /// The sum of `fpu_sum` through the trampoline's routine, and where it
    /// has none, through `jit_fpu_reg_op` or `jit_fpu_addsub_value`.
    fn fpu_sum_call(&mut self, regs: [u8; 3], sub: bool, value: Option<(X, u32)>) {
        let [a, b, dst] = regs;
        self.fpu_addsub(regs, sub, value.map(|(x, _)| x));
        dynasm!(self.ops ; .arch x64 ; test eax, eax ; jz >addsub_done);
        match value {
            None => {
                let desc = dst as i32 | (a as i32) << 4 | (b as i32) << 8 | (sub as i32) << 12;
                self.fpu_op(desc, None);
            }
            Some((x, kind)) => {
                self.save_for_call();
                if x.0 != 0 {
                    dynasm!(self.ops ; .arch x64 ; movsd xmm0, Rx(x.0));
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; mov edx, kind as i32
                    ; mov rsi, r12
                    ; mov rdi, rbx
                    ; call QWORD [r12 + CTX_FPU + 8]
                );
                self.restore_after_call();
            }
        }
        dynasm!(self.ops ; .arch x64 ; addsub_done:);
    }

    /// Call the trampoline's `fpu_addsub` for ST(dst) = ST(a) + ST(b) (or
    /// minus, with `sub`), of `regs` = [a, b, dst] (8 for the double in X):
    /// EAX is 0 where it did, else the handler's call is to follow.
    fn fpu_addsub(&mut self, regs: [u8; 3], sub: bool, x: Option<X>) {
        if let Some(x) = x {
            dynasm!(self.ops ; .arch x64 ; movq xmm15, Rx(x.0));
        }
        dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
        for (reg, i) in [8u8, 9, 10].into_iter().zip(regs) {
            match i {
                8 => dynasm!(self.ops ; .arch x64 ; mov Rd(reg), 8),
                0 => dynasm!(self.ops ; .arch x64 ; mov Rd(reg), eax),
                _ => dynasm!(self.ops ; .arch x64 ; lea Rd(reg), [rax + i as i32] ; and Rd(reg), 7),
            }
        }
        if sub {
            dynasm!(self.ops ; .arch x64 ; or r10d, 0x100);
        }
        dynasm!(self.ops ; .arch x64 ; call QWORD [r12 + CTX_FPU + 32]);
    }

    /// FCHS (`flip`) or FABS: ST(0)'s sign changed or cleared, in its double
    /// and, unless they are known to be stale, in its 80 bits, as
    /// `FpuRegs::neg` and `abs` do it. C1 is cleared. A single stays one.
    /// RAX, XMM2 and the host's flags are changed.
    fn fpu_sign(&mut self, flip: bool) {
        // The byte of the 80 bits that has the sign.
        const SIGN: i32 = FPU_X80 + 9;
        const C1: i16 = 0x200;
        let from = self.value(0);
        let single = self.values.st_single(0);
        let host = self.values.free();
        self.values.set_st(0, host, single);
        if host != from {
            dynasm!(self.ops ; .arch x64 ; movapd Rx(host), Rx(from));
        }
        dynasm!(self.ops ; .arch x64 ; pcmpeqd xmm2, xmm2);
        if flip {
            dynasm!(self.ops ; .arch x64 ; psllq xmm2, 63 ; xorpd Rx(host), xmm2);
        } else {
            dynasm!(self.ops ; .arch x64 ; psrlq xmm2, 1 ; andpd Rx(host), xmm2);
        }
        let bits = self.fpu_doubles & 1 == 0;
        if let Some(p) = self.fpu_reg(0) {
            dynasm!(self.ops ; .arch x64 ; movsd QWORD [rbx + FPU_F64 + p * 8], Rx(host));
            match (bits, flip) {
                (false, _) => {}
                (true, true) => {
                    dynasm!(self.ops ; .arch x64 ; xor BYTE [rbx + SIGN + p * 16], 0x80u8 as i8);
                }
                (true, false) => {
                    dynasm!(self.ops ; .arch x64 ; and BYTE [rbx + SIGN + p * 16], 0x7F);
                }
            }
        } else {
            self.fpu_phys(RAX, 0);
            dynasm!(self.ops ; .arch x64 ; movsd QWORD [rbx + rax * 8 + FPU_F64], Rx(host));
            if bits {
                dynasm!(self.ops ; .arch x64 ; shl eax, 4);
                if flip {
                    dynasm!(self.ops ; .arch x64 ; xor BYTE [rbx + rax + SIGN], 0x80u8 as i8);
                } else {
                    dynasm!(self.ops ; .arch x64 ; and BYTE [rbx + rax + SIGN], 0x7F);
                }
            }
        }
        dynasm!(self.ops ; .arch x64 ; and WORD [rbx + FPU_FLAGS], !C1);
    }

    /// Call `jit_fpu_reg_op` with `desc` and the handle in `arg`.
    fn fpu_op(&mut self, desc: i32, arg: Option<T>) {
        self.save_for_call();
        if let Some(t) = arg {
            dynasm!(self.ops ; .arch x64 ; mov ecx, Rd(r(t)));
        }
        dynasm!(self.ops
            ; .arch x64
            ; mov edx, desc
            ; mov rsi, r12
            ; mov rdi, rbx
            ; call QWORD [r12 + CTX_FPU]
        );
        self.restore_after_call();
    }

    /// `Uop::FToInt`: the conversion inline where the control word rounds
    /// to nearest or chops and the result fits, else through
    /// `jit_fpu_to_int`, which takes ST(0) itself.
    fn fpu_to_int(&mut self, t: T, x: X, size: u8) {
        let t_ = r(t);
        match self.rounding() {
            Some(0) => dynasm!(self.ops ; .arch x64 ; cvtsd2si Rd(t_), Rx(x.0)),
            Some(0xC) => dynasm!(self.ops ; .arch x64 ; cvttsd2si Rd(t_), Rx(x.0)),
            _ => dynasm!(self.ops
                ; .arch x64
                ; movzx eax, WORD [rbx + FPU_CONTROL]
                ; and eax, 0xC00
                ; jnz >toint_other
                ; cvtsd2si Rd(t_), Rx(x.0)
                ; jmp >toint_check
                ; toint_other:
                ; cmp eax, 0xC00
                ; jne >toint_slow
                ; cvttsd2si Rd(t_), Rx(x.0)
                ; toint_check:
            ),
        }
        if size == 2 {
            dynasm!(self.ops ; .arch x64 ; movsx eax, Rw(t_) ; cmp eax, Rd(t_) ; je >toint_done);
        } else {
            dynasm!(self.ops ; .arch x64 ; cmp Rd(t_), i32::MIN ; jne >toint_done);
        }
        dynasm!(self.ops ; .arch x64 ; toint_slow:);
        let values = self.values;
        self.save_for_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov edx, size as i32
            ; mov rsi, r12
            ; mov rdi, rbx
            ; call QWORD [r12 + CTX_FPU + 16]
        );
        self.restore_after_call();
        dynasm!(self.ops ; .arch x64 ; mov Rd(t_), eax);
        self.values = values;
        self.load_values(values);
        dynasm!(self.ops ; .arch x64 ; toint_done:);
    }

    /// `Uop::FToInt64`. A register that holds no more than its double
    /// converts the double where the control word rounds to nearest or
    /// chops; one whose 80 bits hold more converts them where they are an
    /// integer of 2^53 to 2^63, which every rounding leaves as it is, and
    /// converts the double as well where that is under 2^52 and neither an
    /// integer nor halfway between two (`Precise::Int`): the 80 bits then
    /// round to nearest or chop to the same integer. A value that doesn't
    /// fit, a NaN, other roundings and the rest go through
    /// `jit_fpu_to_int64`.
    fn fpu_to_int64(&mut self, lo: T, hi: T, x: X) {
        let (l, h) = (r(lo), r(hi));
        dynasm!(self.ops
            ; .arch x64
            ; mov eax, DWORD [rbx + FPU_TOP]
            ; cmp BYTE [rbx + rax + FPU_STALE], 0
            ; jne >toint64_double
            ; shl eax, 4
            ; mov rdx, QWORD [rbx + rax + FPU_X80]
            ; test edx, 0x7FF
            ; jz >toint64_double
            // The 80 bits: exponent e from 53 to 62 (ECX e - 53), the
            // integer bit set, and the significand's 63 - e bits below
            // the point 0.
            ; movzx eax, WORD [rbx + rax + FPU_X80 + 8]
            ; mov ecx, eax
            ; and ecx, 0x7FFF
            ; sub ecx, 16383 + 53
            ; cmp ecx, 9
            ; ja >toint64_frac
            ; test rdx, rdx
            ; jns >toint64_frac
            ; neg ecx
            ; add ecx, 10
            ; mov Rq(l), rdx
            ; shr Rq(l), cl
            ; mov Rq(h), Rq(l)
            ; shl Rq(h), cl
            ; cmp Rq(h), rdx
            ; jne >toint64_frac
            ; test eax, 0x8000
            ; jz >toint64_split
            ; neg Rq(l)
            ; jmp >toint64_split
            // The double, as `fpu_bail_precise` checks it for
            // `Precise::Int`: from 2^52 on, or a multiple of 1/2 from 1/2
            // on, the handlers' code has it.
            ; toint64_frac:
            ; movq rax, Rx(x.0)
            ; mov rdx, rax
            ; shr rdx, 52
            ; and edx, 0x7FF
            ; cmp edx, 1023 + 52
            ; jae >toint64_slow
            ; cmp edx, 1023 - 1
            ; jb >toint64_double
            ; mov ecx, 1023 + 51
            ; sub ecx, edx
            ; mov edx, 1
            ; shl rdx, cl
            ; dec rdx
            ; test rax, rdx
            ; jz >toint64_slow
            ; toint64_double:
            ; movzx eax, WORD [rbx + FPU_CONTROL]
            ; and eax, 0xC00
            ; jnz >toint64_other
            ; cvtsd2si Rq(l), Rx(x.0)
            ; jmp >toint64_check
            ; toint64_other:
            ; cmp eax, 0xC00
            ; jne >toint64_slow
            ; cvttsd2si Rq(l), Rx(x.0)
            ; toint64_check:
            // A value that doesn't fit, or a NaN, converts to i64::MIN,
            // the only one that overflows when 1 is taken from it: the
            // helper tells -2^63 from the integer indefinite (and IE).
            ; cmp Rq(l), 1
            ; jno >toint64_split
            ; toint64_slow:
        );
        let values = self.values;
        self.save_for_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov rsi, r12
            ; mov rdi, rbx
            ; call QWORD [r12 + CTX_FPU + 40]
        );
        self.restore_after_call();
        dynasm!(self.ops ; .arch x64 ; mov Rq(l), rax);
        self.values = values;
        self.load_values(values);
        dynasm!(self.ops
            ; .arch x64
            ; toint64_split:
            ; mov Rq(h), Rq(l)
            ; shr Rq(h), 32
            ; mov Rd(l), Rd(l)
        );
    }

    /// The host registers that hold FPU registers now, for a slow path that
    /// loads them again: their place in `kept` and 1, or 0 for none.
    fn keep_values(&mut self) -> u32 {
        if self.values.is_empty() {
            return 0;
        }
        let now = (self.values, self.fpu_top);
        if self.kept.last() != Some(&now) {
            self.kept.push(now);
        }
        self.kept.len() as u32
    }

    /// Load the host registers of `keep_values` again.
    fn load_again(&mut self, values: u32) {
        if values != 0 {
            self.load_kept(self.kept[values as usize - 1]);
        }
    }

    /// Load host registers again in a slow path, where the stack top was
    /// known or not as the block's code left for it.
    fn load_kept(&mut self, (values, top): Kept) {
        let now = std::mem::replace(&mut self.fpu_top, top);
        self.load_values(values);
        self.fpu_top = now;
    }

    /// Load the host registers in `values` that hold FPU registers again,
    /// after a call into Rust, which doesn't keep them. RAX and RCX are
    /// changed.
    fn load_values(&mut self, values: Values) {
        for (k, (i, host)) in values.reloads().enumerate() {
            if let Some(p) = self.fpu_reg(i) {
                dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + FPU_F64 + p * 8]);
                continue;
            }
            if k == 0 {
                dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FPU_TOP]);
            }
            let phys = if i == 0 { RAX } else { RCX };
            if i != 0 {
                dynasm!(self.ops ; .arch x64 ; lea ecx, [rax + i as i32] ; and ecx, 7);
            }
            dynasm!(self.ops ; .arch x64 ; movsd Rx(host), QWORD [rbx + Rq(phys) * 8 + FPU_F64]);
        }
    }

    /// Keep the temporaries and the cached guest registers around a call
    /// into Rust, which doesn't keep them (16 bytes aligned). The FPU
    /// registers in host registers are forgotten: where only some runs
    /// make the call, the caller may load them again (`load_values`).
    fn save_for_call(&mut self) {
        self.values.forget();
        push_live(&mut self.ops);
    }

    fn restore_after_call(&mut self) {
        pop_live(&mut self.ops);
    }

    /// IN (into t) or OUT (of t) of `size` bytes through `jit_port`, the
    /// instruction count brought up to date before the instruction.
    fn port_io(&mut self, out: bool, size: u8, port: Src, t: T) {
        let fail = self.fail();
        let desc = out as i32 | (size as i32) << 1 | (self.ix as i32) << 8;
        let data_ptr = self.data_ptr;
        self.save_for_call();
        match port {
            Src::Imm(p) => dynasm!(self.ops ; .arch x64 ; mov eax, p as i32),
            Src::T(p) => dynasm!(self.ops ; .arch x64 ; mov eax, Rd(r(p))),
        }
        if out {
            dynasm!(self.ops ; .arch x64 ; mov r9d, Rd(r(t)));
        }
        dynasm!(self.ops
            ; .arch x64
            ; mov r8d, eax
            ; mov ecx, desc
            ; mov rdx, QWORD data_ptr
            ; mov rsi, r12
            ; mov rdi, rbx
            ; call QWORD [r12 + CTX_PORT]
        );
        self.restore_after_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov rcx, rax
            ; shr rcx, 32
            ; jz >done
            ; mov eax, ecx
            ; jmp =>fail
            ; done:
        );
        if !out {
            dynasm!(self.ops ; .arch x64 ; mov Rd(r(t)), eax);
        }
    }

    /// Store `size` bytes of src into RAM at handle m.
    fn store_ram(&mut self, m: T, src: T, size: u8) {
        let (m_, s) = (r(m), r(src));
        match size {
            1 => dynasm!(self.ops ; .arch x64 ; mov BYTE [r13 + Rq(m_)], Rb(s)),
            2 => dynasm!(self.ops ; .arch x64 ; mov WORD [r13 + Rq(m_)], Rw(s)),
            _ => dynasm!(self.ops ; .arch x64 ; mov DWORD [r13 + Rq(m_)], Rd(s)),
        }
    }

    /// The host register guest register `index` is kept in, if any.
    fn cached(&self, index: u8) -> Option<u8> {
        let h = self.cache.host[index as usize];
        (h != 0).then_some(h)
    }

    /// Load the cached guest registers in `mask` that aren't in their host
    /// registers yet.
    fn preload(&mut self, mask: u8) {
        let missing = mask & !self.cache.loaded;
        self.load_cached(missing);
        self.cache.loaded |= missing;
    }

    /// Load the cached guest registers in `mask` from the CPU.
    fn load_cached(&mut self, mask: u8) {
        for i in 0..8u8 {
            if let Some(h) = self.cached(i).filter(|_| mask >> i & 1 != 0) {
                dynasm!(self.ops ; .arch x64 ; mov Rd(h), DWORD [rbx + gpr_offset(Gpr::dword(i))]);
            }
        }
    }

    /// Put the cached guest registers in `mask` back into the CPU.
    fn writeback(&mut self, mask: u8) {
        for i in 0..8u8 {
            if let Some(h) = self.cached(i).filter(|_| mask >> i & 1 != 0) {
                dynasm!(self.ops ; .arch x64 ; mov DWORD [rbx + gpr_offset(Gpr::dword(i))], Rd(h));
            }
        }
    }

    /// Host register `dst` = guest register `g`, zero-extended.
    fn get_into(&mut self, dst: u8, g: Gpr) {
        if let Some(h) = self.cached(g.index) {
            debug_assert!(self.cache.loaded >> g.index & 1 != 0);
            match (g.size, g.high) {
                (4, _) => dynasm!(self.ops ; .arch x64 ; mov Rd(dst), Rd(h)),
                (2, _) => dynasm!(self.ops ; .arch x64 ; movzx Rd(dst), Rw(h)),
                (_, false) => dynasm!(self.ops ; .arch x64 ; movzx Rd(dst), Rb(h)),
                (_, true) => dynasm!(self.ops ; .arch x64 ; movzx Rd(dst), Rw(h) ; shr Rd(dst), 8),
            }
            return;
        }
        let off = gpr_offset(g);
        match g.size {
            4 => dynasm!(self.ops ; .arch x64 ; mov Rd(dst), DWORD [rbx + off]),
            2 => dynasm!(self.ops ; .arch x64 ; movzx Rd(dst), WORD [rbx + off]),
            _ => dynasm!(self.ops ; .arch x64 ; movzx Rd(dst), BYTE [rbx + off]),
        }
    }

    /// Guest register `g` = the low bytes of host register `src` (the rest
    /// of its slot stays), with `scratch` (another register) changed. In
    /// the CPU, a word or low byte is stored as wide as it is (faster than
    /// merging it into the dword, though a dword load of it then waits for
    /// the store: measured).
    fn set_from(&mut self, g: Gpr, src: u8, scratch: u8) {
        if let Some(h) = self.cached(g.index) {
            debug_assert!(self.cache.loaded >> g.index & 1 != 0);
            self.cache.dirty |= 1 << g.index;
            match (g.size, g.high) {
                (4, _) => dynasm!(self.ops ; .arch x64 ; mov Rd(h), Rd(src)),
                (2, _) => dynasm!(self.ops ; .arch x64 ; mov Rw(h), Rw(src)),
                (_, false) => dynasm!(self.ops ; .arch x64 ; mov Rb(h), Rb(src)),
                (_, true) => dynasm!(self.ops ; .arch x64 ; ror Rd(h), 8 ; mov Rb(h), Rb(src) ; rol Rd(h), 8),
            }
            return;
        }
        let off = gpr_offset(Gpr::dword(g.index));
        match (g.size, g.high) {
            (4, _) => dynasm!(self.ops ; .arch x64 ; mov DWORD [rbx + off], Rd(src)),
            (2, _) => dynasm!(self.ops ; .arch x64 ; mov WORD [rbx + off], Rw(src)),
            (_, false) => dynasm!(self.ops ; .arch x64 ; mov BYTE [rbx + off], Rb(src)),
            (_, true) => dynasm!(self.ops
                ; .arch x64
                ; mov Rd(scratch), DWORD [rbx + off]
                ; ror Rd(scratch), 8
                ; mov Rb(scratch), Rb(src)
                ; rol Rd(scratch), 8
                ; mov DWORD [rbx + off], Rd(scratch)
            ),
        }
    }

    fn value_eax(&mut self, src: Src) {
        match src {
            Src::T(t) => dynasm!(self.ops ; .arch x64 ; mov eax, Rd(r(t))),
            Src::Imm(v) => dynasm!(self.ops ; .arch x64 ; mov eax, v as i32),
        }
    }

    /// Check the operand at seg:t as `Cpu::mem_ref` does, inline for plain
    /// RAM, through the TLB with paging on, and leave its handle in t. The
    /// code is translated for paging, the A20 gate, CPL and the flat
    /// segments as the block's `Env` has them.
    fn memref(&mut self, t: T, seg: Seg, size: u8, write: bool, slot: u8, known: Option<u32>) {
        let (at, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
        // Where an operand that isn't plain RAM goes (`Slow::MemRef`).
        let dev = self.ops.new_dynamic_label();
        let t_ = r(t);
        let bits = self.env.bits;
        let (paging, a20) = (bits & super::ENV_PAGING != 0, bits & super::ENV_A20 != 0);
        let unloaded = self.loaded_segs >> seg as u8 & 1 == 0;
        let flat = bits & super::ENV_FLAT << seg as u32 != 0 && unloaded;
        let plain = bits & super::ENV_PLAIN << seg as u32 != 0 && unloaded;
        let big = bits & super::ENV_BIG << seg as u32 != 0 && unloaded;
        let last = size as i32 - 1;
        // The linear address: a flat segment's is the offset, whose wrapping
        // around past a dword the check for the end of RAM below catches (it
        // takes it to `jit_memref`, which faults). Otherwise the segment's
        // limit and type, as `seg_linear` checks them (a byte is its own
        // last byte, which can't wrap around), and its base; a plain
        // segment's offsets start at 0, and it may be read and written.
        // (With paging on, a flat segment's lookup in the TLB works on t's own
        // register too, which keeps the offset until the lookup has hit.)
        let addr = if flat && a20 {
            t_
        } else {
            if flat {
                dynasm!(self.ops ; .arch x64 ; mov eax, Rd(t_));
            } else {
                let need = if write { layout::RIGHT_WRITE } else { layout::RIGHT_READ };
                let (lo, hi, rights, base) = (
                    seg_field(seg, layout::SEG_LO),
                    seg_field(seg, layout::SEG_HI),
                    seg_field(seg, layout::SEG_RIGHTS),
                    seg_field(seg, layout::SEG_BASE),
                );
                // (A constant offset's last byte, where it doesn't wrap.)
                let end = known.and_then(|v| v.checked_add(last as u32));
                if let (true, Some(end)) = (size > 1, end) {
                    if !plain {
                        dynasm!(self.ops ; .arch x64 ; cmp Rd(t_), DWORD [rbx + lo] ; jb =>at);
                    }
                    if !big {
                        dynasm!(self.ops ; .arch x64 ; cmp DWORD [rbx + hi], end as i32 ; jb =>at);
                    }
                } else if size > 1 {
                    dynasm!(self.ops
                        ; .arch x64
                        ; lea ecx, [Rq(t_) + last]
                        ; cmp ecx, Rd(t_)
                        ; jb =>at
                    );
                    if !plain {
                        dynasm!(self.ops ; .arch x64 ; cmp Rd(t_), DWORD [rbx + lo] ; jb =>at);
                    }
                    if !big {
                        dynasm!(self.ops ; .arch x64 ; cmp ecx, DWORD [rbx + hi] ; ja =>at);
                    }
                } else if !big {
                    // (Every offset is in a big segment's limits.)
                    if !plain {
                        dynasm!(self.ops ; .arch x64 ; cmp Rd(t_), DWORD [rbx + lo] ; jb =>at);
                    }
                    dynasm!(self.ops ; .arch x64 ; cmp Rd(t_), DWORD [rbx + hi] ; ja =>at);
                }
                if !plain {
                    dynasm!(self.ops ; .arch x64 ; test BYTE [rbx + rights], need as i8 ; jz =>at);
                }
                dynasm!(self.ops
                    ; .arch x64
                    ; mov eax, Rd(t_)
                    ; add eax, DWORD [rbx + base]
                );
            }
            0
        };
        let tag = (if write { layout::TLB_WRITE_TAG } else { layout::TLB_READ_TAG }) as i32;
        let set = if bits & super::ENV_USER != 0 { layout::TLB_SET as i32 } else { 0 };
        let entry = set * TLB_ENTRY;
        if paging && a20 {
            // The TLB entry of the first byte's page (linear address >> 12)
            // in the set of the privilege level, whose tag for this code
            // must be the last byte's page: an operand in two pages misses,
            // as the entry can't hold the next page, and so does a page that
            // isn't plain RAM. The entry's delta takes the address to RAM.
            // Operands of a group share the first's lookup (`group::Plan`).
            use super::group::Role;
            match self.role {
                None => self.lookup(addr, (0, last), write, dev, None),
                Some(Role::First { slot, lo, hi }) => {
                    let (single, found) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                    let mark = CTX_MARKS + slot as i32;
                    self.lookup(addr, (lo, hi - 1), write, single, Some(CTX_DELTAS + slot as i32 * 4));
                    dynasm!(self.ops
                        ; .arch x64
                        ; mov BYTE [r12 + mark], 1
                        ; =>found
                    );
                    let size = if (lo, hi) == (0, size as i32) { 0 } else { size };
                    self.slow.push(Slow::Lookup { at: single, back: found, dev, addr, size, write, clear: Some(mark) });
                }
                Some(Role::Later { slot }) => {
                    let (single, found) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
                    dynasm!(self.ops
                        ; .arch x64
                        ; cmp BYTE [r12 + CTX_MARKS + slot as i32], 0
                        ; je =>single
                        ; add Rd(addr), DWORD [r12 + CTX_DELTAS + slot as i32 * 4]
                        ; =>found
                    );
                    self.slow.push(Slow::Lookup { at: single, back: found, dev, addr, size, write, clear: None });
                }
            }
            if addr != t_ {
                dynasm!(self.ops ; .arch x64 ; mov Rd(t_), eax);
            }
            self.ram_back = Some((t, back));
            let desc = memref_desc(seg, size, write, slot);
            let fail = self.fail();
            let thunk = Thunk::dev_tlb(set != 0, write);
            let values = self.keep_values();
            self.slow.push(Slow::MemRef { at, dev, back, t, desc, fail, addr, thunk, values });
            return;
        }
        if paging || !a20 {
            // An operand in two pages takes two translations (or with the
            // A20 gate closed, may wrap around at a megabyte).
            if size > 1 {
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, eax
                    ; and ecx, 0xFFF
                    ; cmp ecx, 0x1000 - size as i32
                    ; ja =>at
                );
            }
            if paging {
                // The page's entry (linear address >> 12) in the TLB's set of
                // the privilege level, whose tag must be the page + 1.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov edx, eax
                    ; shr edx, 12 - TLB_ENTRY_SHIFT
                    ; and edx, ((layout::TLB_SET - 1) << TLB_ENTRY_SHIFT) as i32
                    ; mov ecx, eax
                    ; shr ecx, 12
                    ; inc ecx
                    ; cmp ecx, DWORD [rbx + rdx + TLB + entry + tag]
                    ; jne =>at
                    ; and eax, 0xFFF
                    ; or eax, DWORD [rbx + rdx + TLB + entry + layout::TLB_PHYS as i32]
                );
            }
            if !a20 {
                dynasm!(self.ops ; .arch x64 ; and eax, !0x10_0000);
            }
        }
        // In plain RAM: none of its bytes in the video memory and ROMs from
        // A0000h to FFFFFh, and not past the end of RAM. (With paging off
        // and the A20 gate open, an operand in two pages of RAM is too: they
        // are next to each other.) A flat segment's constant offset is known
        // to be.
        let in_ram = |v: u32| {
            let end = v as u64 + last as u64;
            (end < VIDEO as u64 || v >= EXTENDED) && v <= self.env.ram_len.wrapping_sub(size as u32) && size as u32 <= self.env.ram_len
        };
        let extended = self.env.ram_len.checked_sub(EXTENDED + size as u32);
        if addr == t_ && known.is_some_and(in_ram) {
        } else if let (Some(limit), true) = (extended, bits & 1 != 0) {
            // 32-bit code's data is mostly in extended memory: looked at
            // first (the address's last byte below the video memory, in 64
            // bits, the other way into RAM).
            dynasm!(self.ops
                ; .arch x64
                ; lea ecx, [Rq(addr) - EXTENDED as i32]
                ; cmp ecx, limit as i32
                ; jbe >in_ram
                ; lea rcx, [Rq(addr) + last]
                ; cmp rcx, VIDEO as i32
                ; jae =>dev
                ; in_ram:
            );
        } else {
            dynasm!(self.ops
                ; .arch x64
                ; lea ecx, [Rq(addr) + last - VIDEO as i32]
                ; cmp ecx, (EXTENDED - VIDEO) as i32 + last
                ; jb =>dev
                ; cmp Rd(addr), self.env.ram_len.wrapping_sub(size as u32) as i32
                ; ja =>dev
            );
        }
        if addr != t_ {
            dynasm!(self.ops ; .arch x64 ; mov Rd(t_), eax);
        }
        self.ram_back = Some((t, back));
        let desc = memref_desc(seg, size, write, slot);
        let fail = self.fail();
        let (thunk, values) = (Thunk::Dev, self.keep_values());
        self.slow.push(Slow::MemRef { at, dev, back, t, desc, fail, addr, thunk, values });
    }

    /// Take linear address `addr` (a register) to RAM through the TLB, for
    /// bytes from `lo` to `last` past it, or go to `miss` with it unchanged
    /// where they aren't in one page of plain RAM that the TLB holds for
    /// this privilege level. With `keep`, what it added goes there in the
    /// context too.
    fn lookup(&mut self, addr: u8, (lo, last): (i32, i32), write: bool, miss: DynamicLabel, keep: Option<i32>) {
        let jit_tag = (if write { layout::TLB_JIT_WRITE } else { layout::TLB_JIT_READ }) as i32;
        let user = self.env.bits & super::ENV_USER != 0;
        let entry = if user { layout::TLB_SET as i32 * TLB_ENTRY } else { 0 };
        match (last, i8::try_from(last)) {
            (0, _) => dynasm!(self.ops ; .arch x64 ; mov ecx, Rd(addr)),
            (_, Ok(last)) => dynasm!(self.ops ; .arch x64 ; lea ecx, [BYTE Rq(addr) + last]),
            _ => dynasm!(self.ops ; .arch x64 ; lea ecx, [DWORD Rq(addr) + last]),
        }
        dynasm!(self.ops ; .arch x64 ; and ecx, !0xFFF);
        match (lo, i8::try_from(lo)) {
            (0, _) => dynasm!(self.ops ; .arch x64 ; mov edx, Rd(addr)),
            (_, Ok(lo)) => dynasm!(self.ops ; .arch x64 ; lea edx, [BYTE Rq(addr) + lo]),
            _ => dynasm!(self.ops ; .arch x64 ; lea edx, [DWORD Rq(addr) + lo]),
        }
        dynasm!(self.ops
            ; .arch x64
            ; shr edx, 12 - TLB_ENTRY_SHIFT
            ; and edx, ((layout::TLB_SET - 1) << TLB_ENTRY_SHIFT) as i32
            ; cmp ecx, DWORD [rbx + rdx + TLB + entry + jit_tag]
            ; jne =>miss
        );
        let delta = entry + layout::TLB_JIT_DELTA as i32;
        if let Some(keep) = keep {
            dynasm!(self.ops
                ; .arch x64
                ; mov edx, DWORD [rbx + rdx + TLB + delta]
                ; add Rd(addr), edx
                ; mov DWORD [r12 + keep], edx
            );
        } else {
            dynasm!(self.ops ; .arch x64 ; add Rd(addr), DWORD [rbx + rdx + TLB + delta]);
        }
    }

    /// Where a memory reference's slow paths come back to, if it is still
    /// pending (`ram_back`).
    fn settle_ram(&mut self) {
        if let Some((_, back)) = self.ram_back.take() {
            dynasm!(self.ops ; .arch x64 ; =>back);
        }
    }

    /// Go to `slow` unless handle `m` is RAM's: right after the memory
    /// reference that made it, only where its slow paths made it.
    fn ram_or(&mut self, m: T, slow: DynamicLabel) {
        match self.ram_back.take() {
            Some((t, back)) if t == m => {
                let ram = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch x64 ; =>ram);
                self.slow.push(Slow::Recheck { at: back, m, slow, ram });
            }
            pending => {
                self.ram_back = pending;
                self.settle_ram();
                dynasm!(self.ops ; .arch x64 ; cmp Rq(r(m)), RAM_HANDLES ; ja =>slow);
            }
        }
    }

    /// Record an operation (`flags::LAZY_*`) on host register `a` and `b`
    /// for `jit_lazy_flags`, before it changes them.
    fn record_lazy(&mut self, kind: u32, size: u8, a: u8, b: Src) {
        dynasm!(self.ops
            ; .arch x64
            ; mov DWORD [r12 + CTX_LAZY], (kind | (size as u32) << 8) as i32
            ; mov DWORD [r12 + CTX_LAZY + 4], Rd(a)
        );
        match b {
            Src::T(b) => dynasm!(self.ops ; .arch x64 ; mov DWORD [r12 + CTX_LAZY + 8], Rd(r(b))),
            Src::Imm(v) => dynasm!(self.ops ; .arch x64 ; mov DWORD [r12 + CTX_LAZY + 8], v as i32),
        }
    }

    /// EBP = the flags of the recorded operation, from `jit_lazy_flags`,
    /// keeping the exit code in EAX, with `EXIT_FLAGS` set.
    fn lazy_flags(&mut self) {
        dynasm!(self.ops ; .arch x64 ; mov DWORD [r12 + CTX_LAZY_CODE], eax);
        self.save_for_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov rdi, rbx
            ; mov rsi, r12
            ; call QWORD [r12 + CTX_LAZY_FN]
        );
        self.restore_after_call();
        dynasm!(self.ops
            ; .arch x64
            ; mov ebp, eax
            ; mov eax, DWORD [r12 + CTX_LAZY_CODE]
            ; or eax, EXIT_FLAGS as i32
        );
    }

    /// Whether any of the flags `set` that the operation sets are live.
    fn wanted(&self, set: u32) -> bool {
        set & self.live_after != 0
    }

    /// Put the guest's arithmetic flags from EBP into the CPU, if they are
    /// there. ECX is changed.
    fn flags_back(&mut self) {
        if self.dirty {
            dynasm!(self.ops
                ; .arch x64
                ; mov ecx, DWORD [rbx + FLAGS]
                ; and ecx, !ARITH as i32
                ; and ebp, ARITH as i32
                ; or ecx, ebp
                ; mov DWORD [rbx + FLAGS], ecx
            );
        }
    }

    /// The guest's arithmetic flags into EBP, if they aren't there, as
    /// blocks start with them: for a link to another block, and for a REP
    /// loop that sets flags (`flags::rep_sets_flags`).
    fn flags_ebp(&mut self) {
        if !self.dirty {
            dynasm!(self.ops ; .arch x64 ; mov ebp, DWORD [rbx + FLAGS]);
            self.dirty = true;
        }
    }

    /// Host CF = the guest's CF.
    fn carry_in(&mut self) {
        if self.dirty {
            dynasm!(self.ops ; .arch x64 ; bt ebp, 0);
        } else {
            dynasm!(self.ops ; .arch x64 ; bt DWORD [rbx + FLAGS], 0);
        }
    }

    /// Set (Some(true)), clear or complement the flags in `mask`, in EBP or
    /// in the CPU.
    fn flag_op(&mut self, mask: u32, set: Option<bool>, ebp: bool) {
        match (set, ebp) {
            (Some(true), false) => dynasm!(self.ops ; .arch x64 ; or DWORD [rbx + FLAGS], mask as i32),
            (Some(false), false) => dynasm!(self.ops ; .arch x64 ; and DWORD [rbx + FLAGS], !mask as i32),
            (None, false) => dynasm!(self.ops ; .arch x64 ; xor DWORD [rbx + FLAGS], mask as i32),
            (Some(true), true) => dynasm!(self.ops ; .arch x64 ; or ebp, mask as i32),
            (Some(false), true) => dynasm!(self.ops ; .arch x64 ; and ebp, !mask as i32),
            (None, true) => dynasm!(self.ops ; .arch x64 ; xor ebp, mask as i32),
        }
    }

    /// Merge the host's flags (in EAX, see `host_flags`) into the guest's
    /// in EBP: the bits in `mask` become those of EAX & `bits`. The others
    /// stay, from the CPU if they aren't in EBP yet and are live.
    fn merge(&mut self, mask: u32, bits: u32) {
        self.merge_from(RAX, mask, bits);
    }

    /// `merge` from host register `reg`.
    fn merge_from(&mut self, reg: u8, mask: u32, bits: u32) {
        dynasm!(self.ops ; .arch x64 ; and Rd(reg), bits as i32);
        if ARITH & !mask & self.live_after == 0 {
            dynasm!(self.ops ; .arch x64 ; mov ebp, Rd(reg));
        } else {
            if !self.dirty {
                dynasm!(self.ops ; .arch x64 ; mov ebp, DWORD [rbx + FLAGS]);
            }
            dynasm!(self.ops
                ; .arch x64
                ; and ebp, !mask as i32
                ; or ebp, Rd(reg)
            );
        }
        self.dirty = true;
    }

    /// EAX = the host's SF, ZF, AF, PF and CF, where the guest's go (LAHF;
    /// with PUSHF, which takes several times as long, OF too, where the
    /// host has no LAHF in 64-bit mode). Callers work out OF themselves.
    fn host_flags(&mut self) {
        if has_lahf() {
            dynasm!(self.ops ; .arch x64 ; lahf ; movzx eax, ah);
        } else {
            dynasm!(self.ops ; .arch x64 ; pushfq ; pop rax);
        }
    }

    /// `reg` = CF and OF, both set where the host's OF is (a product that
    /// doesn't fit, where they are the same).
    fn host_carry_overflow(&mut self, reg: u8) {
        dynasm!(self.ops
            ; .arch x64
            ; seto Rb(reg)
            ; movzx Rd(reg), Rb(reg)
            ; neg Rd(reg)
        );
    }

    /// The host's flags are the guest's arithmetic flags: into EBP. LAHF
    /// has all but OF, which SETO adds where it is live; PUSHF takes
    /// several times as long. (Some early 64-bit Pentium 4s have no LAHF
    /// in 64-bit mode.) RAX and RCX are changed.
    fn host_flags_ebp(&mut self) {
        if !has_lahf() {
            dynasm!(self.ops ; .arch x64 ; pushfq ; pop rbp);
        } else if self.wanted(OF) {
            // AL = OF, moved to bit 11 under LAHF's byte.
            dynasm!(self.ops
                ; .arch x64
                ; lahf
                ; seto al
                ; shl al, 3
                ; ror ax, 8
                ; movzx ebp, ax
            );
        } else {
            dynasm!(self.ops ; .arch x64 ; lahf ; movzx ebp, ah);
        }
        self.dirty = true;
    }

    fn alu(&mut self, op: AluOp, size: u8, a: T, b: Src) {
        let a = r(a);
        if self.record_now {
            let kind = Uop::Alu { op, size, a: T0, b }.lazy_kind().expect("a recorded operation");
            self.record_lazy(kind, size, a, b);
        }
        if matches!(op, AluOp::Adc | AluOp::Sbb) {
            self.carry_in();
        }
        macro_rules! op {
            ($m:ident) => {
                match (size, b) {
                    (1, Src::T(b)) => dynasm!(self.ops ; .arch x64 ; $m Rb(a), Rb(r(b))),
                    (2, Src::T(b)) => dynasm!(self.ops ; .arch x64 ; $m Rw(a), Rw(r(b))),
                    (_, Src::T(b)) => dynasm!(self.ops ; .arch x64 ; $m Rd(a), Rd(r(b))),
                    (1, Src::Imm(v)) => dynasm!(self.ops ; .arch x64 ; $m Rb(a), BYTE v as i8),
                    (2, Src::Imm(v)) => dynasm!(self.ops ; .arch x64 ; $m Rw(a), WORD v as i16),
                    (_, Src::Imm(v)) => dynasm!(self.ops ; .arch x64 ; $m Rd(a), DWORD v as i32),
                }
            };
        }
        match op {
            AluOp::Add => op!(add),
            AluOp::Or => op!(or),
            AluOp::Adc => op!(adc),
            AluOp::Sbb => op!(sbb),
            AluOp::And => op!(and),
            AluOp::Sub => op!(sub),
            AluOp::Xor => op!(xor),
            AluOp::Cmp => op!(cmp),
            AluOp::Test => op!(test),
        }
        if !self.wanted(ARITH) {
            return;
        }
        self.host_flags_ebp();
        if matches!(op, AluOp::And | AluOp::Or | AluOp::Xor | AluOp::Test) {
            // The logic operations clear AF (and CF and OF, as the host).
            dynasm!(self.ops ; .arch x64 ; and ebp, !AF as i32);
        }
    }

    fn unary(&mut self, op: UnOp, size: u8, t: T) {
        let t = r(t);
        macro_rules! op {
            ($m:ident) => {
                match size {
                    1 => dynasm!(self.ops ; .arch x64 ; $m Rb(t)),
                    2 => dynasm!(self.ops ; .arch x64 ; $m Rw(t)),
                    _ => dynasm!(self.ops ; .arch x64 ; $m Rd(t)),
                }
            };
        }
        if self.record_now {
            self.record_lazy(super::flags::LAZY_NEG, size, t, Src::Imm(0));
        }
        let wanted = op != UnOp::Not && self.wanted(ARITH);
        if wanted && matches!(op, UnOp::Inc | UnOp::Dec) && self.live_after & CF != 0 {
            // INC and DEC leave CF, the host's as well: make it the guest's.
            self.carry_in();
        }
        match op {
            UnOp::Inc => op!(inc),
            UnOp::Dec => op!(dec),
            UnOp::Neg => op!(neg),
            UnOp::Not => op!(not),
        }
        if wanted {
            self.host_flags_ebp();
        }
    }

    /// The count of a shift by `count` (CL, or a byte of RAM) & 31 into
    /// ECX, and on to the instruction's end if it is 0: nothing changes
    /// then. The guest's flags are in EBP both ways if the shift's are
    /// live.
    fn var_count(&mut self, count: Count, set: u32) {
        let end = self.end();
        match count {
            Count::Reg(g) => self.get_into(RCX, g),
            Count::Code(phys) => {
                dynasm!(self.ops ; .arch x64 ; movzx ecx, BYTE [r13 + phys as i32])
            }
            Count::Const(c) => dynasm!(self.ops ; .arch x64 ; mov ecx, c as i32),
        }
        if self.wanted(set) && !self.dirty {
            dynasm!(self.ops ; .arch x64 ; mov ebp, DWORD [rbx + FLAGS]);
            self.dirty = true;
        }
        dynasm!(self.ops ; .arch x64 ; and ecx, 31 ; jz =>end);
    }

    /// Shifts and rotates by 1 to width - 1, `count` or CL (None, in ECX),
    /// with the flags `alu_shift` gives them where the host's are
    /// undefined.
    fn shift(&mut self, op: ShiftOp, size: u8, t: T, count: Option<u8>) {
        let t = r(t);
        if matches!(op, ShiftOp::Rcl | ShiftOp::Rcr) {
            // (By 1, see `translate::rotate_carry`.)
            self.carry_in();
        }
        macro_rules! op {
            ($m:ident) => {
                match (size, count) {
                    (1, Some(c)) => dynasm!(self.ops ; .arch x64 ; $m Rb(t), c as i8),
                    (2, Some(c)) => dynasm!(self.ops ; .arch x64 ; $m Rw(t), c as i8),
                    (_, Some(c)) => dynasm!(self.ops ; .arch x64 ; $m Rd(t), c as i8),
                    (1, None) => dynasm!(self.ops ; .arch x64 ; $m Rb(t), cl),
                    (2, None) => dynasm!(self.ops ; .arch x64 ; $m Rw(t), cl),
                    (_, None) => dynasm!(self.ops ; .arch x64 ; $m Rd(t), cl),
                }
            };
        }
        match op {
            ShiftOp::Shl => op!(shl),
            ShiftOp::Shr => op!(shr),
            ShiftOp::Sar => op!(sar),
            ShiftOp::Rol => op!(rol),
            ShiftOp::Ror => op!(ror),
            ShiftOp::Rcl => op!(rcl),
            ShiftOp::Rcr => op!(rcr),
        }
        if !self.wanted(super::flags::shift_flags(op)) {
            return;
        }
        if count == Some(1) && op != ShiftOp::Sar {
            self.shift_by_1_flags(op);
            return;
        }
        self.host_flags();
        let top = size as i8 * 8 - 1;
        match op {
            ShiftOp::Shl => {
                // OF = the result's sign ^ CF; AF set.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, eax
                    ; shr ecx, 7
                    ; xor ecx, eax
                    ; and ecx, 1
                    ; shl ecx, 11
                    ; and eax, (CF | SZP) as i32
                    ; or eax, ecx
                    ; or eax, AF as i32
                );
                self.merge(ARITH, ARITH);
            }
            ShiftOp::Shr => {
                // OF is the original sign for a count of 1, else 0 (the
                // result's bit below its top); AF set.
                match count {
                    Some(c) if c > 1 => {
                        dynasm!(self.ops ; .arch x64 ; and eax, (CF | SZP) as i32);
                    }
                    _ => dynasm!(self.ops
                        ; .arch x64
                        ; mov ecx, Rd(t)
                        ; shr ecx, top - 1
                        ; and ecx, 1
                        ; shl ecx, 11
                        ; and eax, (CF | SZP) as i32
                        ; or eax, ecx
                    ),
                }
                dynasm!(self.ops ; .arch x64 ; or eax, AF as i32);
                self.merge(ARITH, ARITH);
            }
            // OF clear, AF kept.
            ShiftOp::Sar => self.merge(CF | OF | SZP, CF | SZP),
            ShiftOp::Rol => {
                // OF = the result's top bit ^ CF (its bottom bit).
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(t)
                    ; shr ecx, top
                    ; xor ecx, eax
                    ; and ecx, 1
                    ; shl ecx, 11
                    ; and eax, CF as i32
                    ; or eax, ecx
                );
                self.merge(CF | OF, CF | OF);
            }
            ShiftOp::Rcl => {
                // OF = the result's top bit ^ CF.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(t)
                    ; shr ecx, top
                    ; xor ecx, eax
                    ; and ecx, 1
                    ; shl ecx, 11
                    ; and eax, CF as i32
                    ; or eax, ecx
                );
                self.merge(CF | OF, CF | OF);
            }
            _ => {
                // ROR and RCR: OF = the result's top two bits differ.
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(t)
                    ; mov edx, ecx
                    ; shr ecx, top
                    ; shr edx, top - 1
                    ; xor ecx, edx
                    ; and ecx, 1
                    ; shl ecx, 11
                    ; and eax, CF as i32
                    ; or eax, ecx
                );
                self.merge(CF | OF, CF | OF);
            }
        }
    }

    /// The flags of a shift or rotate by 1 (not SAR's, which `shift` takes
    /// as they are), where the host's OF is defined and the guest's: the
    /// result's top bit ^ CF to the left, the operand's top bit for SHR,
    /// and the result's top two bits differing for ROR and RCR. AF is set
    /// for SHL and SHR (`alu_shift`). RAX is changed.
    fn shift_by_1_flags(&mut self, op: ShiftOp) {
        if matches!(op, ShiftOp::Shl | ShiftOp::Shr) {
            if !has_lahf() {
                dynasm!(self.ops ; .arch x64 ; pushfq ; pop rax);
            } else if self.wanted(OF) {
                // AL = OF, moved to bit 11 under LAHF's byte.
                dynasm!(self.ops
                    ; .arch x64
                    ; lahf
                    ; seto al
                    ; shl al, 3
                    ; ror ax, 8
                );
            } else {
                dynasm!(self.ops ; .arch x64 ; lahf ; movzx eax, ah);
            }
            dynasm!(self.ops ; .arch x64 ; or eax, AF as i32);
            self.merge(ARITH, ARITH);
        } else {
            // Rotates set only CF and OF.
            dynasm!(self.ops ; .arch x64 ; setc al);
            if self.wanted(OF) {
                dynasm!(self.ops ; .arch x64 ; seto ah ; shl ah, 3);
                self.merge(CF | OF, CF | OF);
            } else {
                self.merge(CF, CF);
            }
        }
    }

    /// SHLD and SHRD by 1 to width - 1, `count` or CL (None, in ECX): the
    /// host's result, CF, SF, ZF and PF; OF as `alu_double_shift` has it;
    /// AF kept.
    fn double_shift(&mut self, left: bool, size: u8, dst: T, src: T, count: Option<u8>) {
        let (d, s) = (r(dst), r(src));
        match (left, size, count) {
            (true, 2, Some(c)) => dynasm!(self.ops ; .arch x64 ; shld Rw(d), Rw(s), c as i8),
            (true, _, Some(c)) => dynasm!(self.ops ; .arch x64 ; shld Rd(d), Rd(s), c as i8),
            (false, 2, Some(c)) => dynasm!(self.ops ; .arch x64 ; shrd Rw(d), Rw(s), c as i8),
            (false, _, Some(c)) => dynasm!(self.ops ; .arch x64 ; shrd Rd(d), Rd(s), c as i8),
            (true, 2, None) => dynasm!(self.ops ; .arch x64 ; shld Rw(d), Rw(s), cl),
            (true, _, None) => dynasm!(self.ops ; .arch x64 ; shld Rd(d), Rd(s), cl),
            (false, 2, None) => dynasm!(self.ops ; .arch x64 ; shrd Rw(d), Rw(s), cl),
            (false, _, None) => dynasm!(self.ops ; .arch x64 ; shrd Rd(d), Rd(s), cl),
        }
        if !self.wanted(CF | OF | SZP) {
            return;
        }
        self.host_flags();
        let top = size as i8 * 8 - 1;
        if left {
            // OF = the result's sign ^ CF.
            dynasm!(self.ops
                ; .arch x64
                ; mov ecx, eax
                ; shr ecx, 7
                ; xor ecx, eax
            );
        } else {
            // OF = the result's top two bits differ.
            dynasm!(self.ops
                ; .arch x64
                ; mov ecx, Rd(d)
                ; mov edx, ecx
                ; shr ecx, top
                ; shr edx, top - 1
                ; xor ecx, edx
            );
        }
        dynasm!(self.ops
            ; .arch x64
            ; and ecx, 1
            ; shl ecx, 11
            ; and eax, (CF | SZP) as i32
            ; or eax, ecx
        );
        self.merge(CF | OF | SZP, CF | OF | SZP);
    }

    /// MUL or IMUL of AL, AX or EAX by t into AX, DX:AX or EDX:EAX, with the
    /// host's CF and OF.
    fn mul_wide(&mut self, signed: bool, size: u8, t: T) {
        let t = r(t);
        self.get_into(RAX, Gpr { index: 0, high: false, size });
        match (signed, size) {
            (false, 1) => dynasm!(self.ops ; .arch x64 ; mul Rb(t)),
            (false, 2) => dynasm!(self.ops ; .arch x64 ; mul Rw(t)),
            (false, _) => dynasm!(self.ops ; .arch x64 ; mul Rd(t)),
            (true, 1) => dynasm!(self.ops ; .arch x64 ; imul Rb(t)),
            (true, 2) => dynasm!(self.ops ; .arch x64 ; imul Rw(t)),
            (true, _) => dynasm!(self.ops ; .arch x64 ; imul Rd(t)),
        }
        if self.wanted(CF | OF) {
            // Into EBP before the product goes into the registers, which
            // changes the host's flags.
            self.host_carry_overflow(RCX);
            self.merge_from(RCX, CF | OF, CF | OF);
        }
        match size {
            1 => self.set_from(Gpr::word(0), RAX, RCX),
            2 => {
                self.set_from(Gpr::word(0), RAX, RCX);
                self.set_from(Gpr::word(2), RDX, RCX);
            }
            _ => {
                self.set_from(Gpr::dword(0), RAX, RCX);
                self.set_from(Gpr::dword(2), RDX, RCX);
            }
        }
    }


    /// DIV or IDIV of AX, DX:AX or EDX:EAX by t, or #DE first where the
    /// quotient doesn't fit (the host's division would fault too, so it
    /// only runs where it can't). The flags are a 486's (`division_flags`).
    fn div_wide(&mut self, signed: bool, size: u8, t: T) {
        self.divide(signed, size, t);
        if self.wanted(ARITH) {
            self.division_flags(size, t);
        }
    }

    /// The flags DIV and IDIV leave (instructions/arith.rs
    /// `division_flags`), from the quotient and remainder they left: ZF
    /// where the remainder is 0 and the quotient odd, CF where the
    /// remainder's low two bits are 1 or 2, PF where the two have the same
    /// parity, and AF, SF and OF clear. The divisor's t is changed.
    fn division_flags(&mut self, size: u8, t: T) {
        let t = r(t);
        let (quotient, remainder) = match size {
            1 => (Gpr { index: 0, high: false, size: 1 }, Gpr { index: 0, high: true, size: 1 }),
            2 => (Gpr::word(0), Gpr::word(2)),
            _ => (Gpr::dword(0), Gpr::dword(2)),
        };
        self.get_into(RCX, quotient);
        self.get_into(RDX, remainder);
        dynasm!(self.ops
            ; .arch x64
            ; xor eax, eax
            ; test edx, edx
            ; setz al
            ; and eax, ecx
            ; and eax, 1
            ; shl eax, 6
            // CF: (remainder & 3) - 1 below 2.
            ; mov Rd(t), edx
            ; and Rd(t), 3
            ; dec Rd(t)
            ; cmp Rd(t), 2
            ; adc eax, 0
            // PF: the parity of remainder ^ quotient, folded to a byte.
            ; xor edx, ecx
        );
        if size == 4 {
            dynasm!(self.ops ; .arch x64 ; mov Rd(t), edx ; shr Rd(t), 16 ; xor edx, Rd(t));
        }
        if size >= 2 {
            dynasm!(self.ops ; .arch x64 ; mov Rd(t), edx ; shr Rd(t), 8 ; xor edx, Rd(t));
        }
        dynasm!(self.ops
            ; .arch x64
            ; test edx, 0xFF
            ; setp dl
            ; movzx edx, dl
            ; shl edx, 2
            ; or eax, edx
        );
        self.merge(ARITH, ARITH);
    }


    fn divide(&mut self, signed: bool, size: u8, t: T) {
        let t = r(t);
        let de = self.fault_exit(EXIT_DE);
        match (signed, size) {
            // Unsigned, the quotient fits if the dividend's upper half is
            // below the divisor, which a divisor of 0 never is.
            (false, 1) => {
                self.get_into(RAX, Gpr::word(0));
                dynasm!(self.ops
                    ; .arch x64
                    ; movzx ecx, ah
                    ; cmp ecx, Rd(t)
                    ; jae =>de
                    ; div Rb(t)
                );
                self.set_from(Gpr::word(0), RAX, RCX);
            }
            (false, 2) => {
                self.get_into(RAX, Gpr::word(0));
                self.get_into(RDX, Gpr::word(2));
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp edx, Rd(t)
                    ; jae =>de
                    ; div Rw(t)
                );
                self.set_from(Gpr::word(0), RAX, RCX);
                self.set_from(Gpr::word(2), RDX, RCX);
            }
            (false, _) => {
                self.get_into(RAX, Gpr::dword(0));
                self.get_into(RDX, Gpr::dword(2));
                dynasm!(self.ops
                    ; .arch x64
                    ; cmp edx, Rd(t)
                    ; jae =>de
                    ; div Rd(t)
                );
                self.set_from(Gpr::dword(0), RAX, RCX);
                self.set_from(Gpr::dword(2), RDX, RCX);
            }
            // Signed, the division is twice as wide as the guest's, where
            // no quotient overflows, and then the quotient must fit.
            (true, 1) => {
                dynasm!(self.ops
                    ; .arch x64
                    ; movsx ecx, Rb(t)
                    ; test ecx, ecx
                    ; jz =>de
                );
                self.get_into(RAX, Gpr::word(0));
                dynasm!(self.ops
                    ; .arch x64
                    ; movsx eax, ax
                    ; cdq
                    ; idiv ecx
                    ; movsx ecx, al
                    ; cmp ecx, eax
                    ; jne =>de
                    ; mov ah, dl
                );
                self.set_from(Gpr::word(0), RAX, RCX);
            }
            (true, 2) => {
                dynasm!(self.ops
                    ; .arch x64
                    ; movsx rcx, Rw(t)
                    ; test ecx, ecx
                    ; jz =>de
                );
                self.get_into(RAX, Gpr::word(0));
                self.get_into(RDX, Gpr::word(2));
                dynasm!(self.ops
                    ; .arch x64
                    ; shl edx, 16
                    ; or eax, edx
                    ; movsxd rax, eax
                    ; cqo
                    ; idiv rcx
                    ; movsx rcx, ax
                    ; cmp rcx, rax
                    ; jne =>de
                );
                self.set_from(Gpr::word(0), RAX, RCX);
                self.set_from(Gpr::word(2), RDX, RCX);
            }
            (true, _) => {
                dynasm!(self.ops
                    ; .arch x64
                    ; movsxd rcx, Rd(t)
                    ; test rcx, rcx
                    ; jz =>de
                );
                self.get_into(RAX, Gpr::dword(0));
                self.get_into(RDX, Gpr::dword(2));
                dynasm!(self.ops
                    ; .arch x64
                    ; shl rdx, 32
                    ; or rax, rdx
                    // The one 64-bit quotient that overflows: -2^63 / -1.
                    ; cmp rcx, -1
                    ; jne >divide
                    ; mov rdx, rax
                    ; neg rdx
                    ; jo =>de
                    ; divide:
                    ; cqo
                    ; idiv rcx
                    ; movsxd rcx, eax
                    ; cmp rcx, rax
                    ; jne =>de
                );
                self.set_from(Gpr::dword(0), RAX, RCX);
                self.set_from(Gpr::dword(2), RDX, RCX);
            }
        }
    }


    fn exit_if(&mut self, cond: Cond, taken: u32, next: u32, commit: Option<(Gpr, T)>) {
        let yes = self.ops.new_dynamic_label();
        // The condition reads the flags where they are.
        let ebp = self.dirty;
        // A jump the block goes on after leaves where taken, after the
        // block's code.
        let side = self.ix + 1 < self.data.count();
        if let Some(to) = self.data.target(self.ix) {
            self.merges.push(Merge {
                at: yes,
                ix: self.ix,
                to,
                commit,
                cache: self.cache,
                dirty: self.dirty,
                synced: self.synced[self.ix],
                fpu_cr0_checked: self.fpu_cr0_checked,
                fpu_has_doubles: self.fpu_has_doubles,
                fpu_known: self.fpu_known,
                fpu_doubles: self.fpu_doubles,
                fpu_top: self.fpu_top,
                fpu_rounding: self.fpu_rounding,
                osfxsr_checked: self.osfxsr_checked,
                mmx: self.mmx,
                entry: None,
            });
        } else if side {
            self.sides.push(Side {
                at: yes,
                ix: self.ix,
                taken,
                commit,
                cache: self.cache,
                dirty: self.dirty,
                loaded_segs: self.loaded_segs,
            });
        }
        match cond {
            Cond::Flags(cc) => self.condition(cc, yes, ebp),
            Cond::Zero(t) => dynasm!(self.ops ; .arch x64 ; test Rd(r(t)), Rd(r(t)) ; jz =>yes),
            Cond::NonZero(t) => dynasm!(self.ops ; .arch x64 ; test Rd(r(t)), Rd(r(t)) ; jnz =>yes),
            Cond::NonZeroZf(t, zf) => {
                let no = self.ops.new_dynamic_label();
                dynasm!(self.ops ; .arch x64 ; test Rd(r(t)), Rd(r(t)) ; jz =>no);
                self.load_flags_eax(ebp);
                dynasm!(self.ops ; .arch x64 ; test eax, ZF as i32);
                if zf {
                    dynasm!(self.ops ; .arch x64 ; jnz =>yes);
                } else {
                    dynasm!(self.ops ; .arch x64 ; jz =>yes);
                }
                dynasm!(self.ops ; .arch x64 ; =>no);
            }
        }
        // Not taken.
        if side {
            self.commit(commit);
            return;
        }
        let (cache, dirty) = (self.cache, self.dirty);
        self.commit(commit);
        self.leave(Some(next), 1, true);
        (self.cache, self.dirty) = (cache, dirty);
        dynasm!(self.ops ; .arch x64 ; =>yes);
        self.taken(taken, commit, 0);
    }

    /// Where instruction `ix` starts, which jumps in the block may go to:
    /// note how the code has the counts (`synced`), the cached registers
    /// and the flags there for them, and know only what holds both ways.
    fn merge_here(&mut self, synced: i32) {
        let ix = self.ix;
        if !self.merges.iter().any(|m| m.to == ix) {
            return;
        }
        self.values.forget();
        let entry = self.ops.new_dynamic_label();
        dynasm!(self.ops ; .arch x64 ; =>entry);
        for m in self.merges.iter_mut().filter(|m| m.to == ix) {
            m.entry = Some((entry, synced, self.cache, self.dirty));
            self.fpu_cr0_checked &= m.fpu_cr0_checked;
            self.fpu_has_doubles &= m.fpu_has_doubles;
            self.fpu_known &= m.fpu_known;
            self.fpu_doubles &= m.fpu_doubles;
            if m.fpu_top != self.fpu_top {
                self.fpu_top = None;
            }
            if m.fpu_rounding.is_none() {
                self.fpu_rounding = None;
            }
            self.osfxsr_checked &= m.osfxsr_checked;
            self.mmx = self.mmx.and(m.mmx);
        }
    }

    /// A taken jump to an instruction later in the block (see `Merge`).
    fn jump_in(&mut self, m: Merge) {
        let (entry, synced, fall, fall_dirty) = m.entry.expect("jump target translated");
        dynasm!(self.ops ; .arch x64 ; =>m.at);
        (self.ix, self.cache, self.dirty) = (m.ix, m.cache, m.dirty);
        self.commit(m.commit);
        let skipped = (m.to - m.ix - 1) as i32;
        let behind = synced - m.synced - skipped;
        if behind != 0 {
            dynasm!(self.ops ; .arch x64 ; add QWORD [rbx + ICOUNT], behind);
        }
        self.writeback(self.cache.dirty & !fall.dirty);
        self.load_cached(fall.loaded & !self.cache.loaded);
        match (self.dirty, fall_dirty) {
            (true, false) => self.flags_back(),
            (false, true) => dynasm!(self.ops ; .arch x64 ; mov ebp, DWORD [rbx + FLAGS]),
            _ => {}
        }
        dynasm!(self.ops ; .arch x64 ; jmp =>entry);
    }

    /// Leave for the target `taken` of a conditional jump through link
    /// `slot`, after `commit`: the target must be within the CS limit.
    fn taken(&mut self, taken: u32, commit: Option<(Gpr, T)>, slot: usize) {
        if !self.cs_4g() {
            let gp = self.fault_exit(EXIT_GP0);
            dynasm!(self.ops
                ; .arch x64
                ; mov eax, taken as i32
                ; cmp eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_LIMIT)]
                ; ja =>gp
            );
        }
        self.commit(commit);
        self.leave(Some(taken), slot, true);
    }

    /// Leave the block after its last instruction, at `eip` if the code
    /// sets it (`set`) or knows it: through link `slot` if that is in the
    /// page, else back to the execution loop. The counts first.
    fn leave(&mut self, eip: Option<u32>, slot: usize, set: bool) {
        if let (Some(eip), true) = (eip, set) {
            dynasm!(self.ops ; .arch x64 ; mov DWORD [rbx + EIP], eip as i32);
        }
        self.writeback(self.cache.dirty);
        let linked = self.link && eip.is_some();
        if linked {
            self.flags_ebp();
        } else {
            self.flags_back();
        }
        self.counts();
        // `check_flat` emits nothing where the block loaded no segment, and
        // nothing after it reads T0 then.
        if let (true, Some(eip), true) = (linked, eip, self.loaded_segs != 0) {
            dynasm!(self.ops ; .arch x64 ; mov Rd(r(T0)), eip as i32);
            self.check_flat(T0);
        }
        match eip {
            Some(eip) if self.link && self.data.in_page(eip) => self.link_jump(slot),
            Some(_) if self.link => self.guarded(slot),
            _ => dynasm!(self.ops ; .arch x64 ; mov eax, EXIT_NEXT as i32 ; jmp QWORD [r12 + CTX_EXIT]),
        }
    }

    /// After a segment load in the block, where the segments aren't flat
    /// as the block's environment has them, don't take the link to EIP
    /// `t`, whose blocks were translated for it, but those a return takes
    /// in the mode the segments are in now (`returned` after a far
    /// transfer). RDX is the block.
    fn check_flat(&mut self, t: T) {
        if self.loaded_segs == 0 {
            return;
        }
        let same = self.ops.new_dynamic_label();
        dynasm!(self.ops
            ; .arch x64
            ; mov eax, DWORD [r12 + CTX_FLAT]
            ; cmp eax, (self.env.bits & super::ENV_FLAT_ALL) as i32
            ; je =>same
            ; mov ecx, DWORD [r12 + CTX_MODE]
            ; and ecx, !super::ENV_FLAT_ALL as i32
            ; or ecx, eax
            ; mov DWORD [r12 + CTX_MODE], ecx
        );
        self.returned(t, true);
        dynasm!(self.ops ; .arch x64 ; =>same);
    }

    /// Bring the counts up to date for leaving the block after the
    /// instruction being translated (the last but at a conditional jump the
    /// block goes on after), and RDX = the block.
    fn counts(&mut self) {
        let (n, synced) = (self.ix as i32 + 1, self.synced[self.ix]);
        let data_ptr = self.data_ptr;
        dynasm!(self.ops
            ; .arch x64
            ; add QWORD [rbx + ICOUNT], n - synced
            ; mov rdx, QWORD data_ptr
        );
    }

    /// After a far transfer its handler ran (`block::far_transfer`), where
    /// it went: through the links a return takes. (`jit_fallback` stopped
    /// the block where the code can't go on.)
    fn far_returned(&mut self) {
        dynasm!(self.ops ; .arch x64 ; mov Rd(r(T0)), DWORD [rbx + EIP]);
        self.flags_ebp();
        self.counts();
        self.returned(T0, true);
    }

    /// Leave through the return (or indirect call) link to EIP `t`, if
    /// there is one (see `guarded`), else to the execution loop, to be
    /// linked. RDX is the block. With `far`, the blocks may be another
    /// mode's, which the context has: after a far transfer (`far_goes_on`)
    /// or a segment load that changed it (`check_flat`).
    fn returned(&mut self, t: T, far: bool) {
        let miss = *self.return_miss.get_or_insert_with(|| self.ops.new_dynamic_label());
        for slot in RETURN_LINK..LINKS {
            let next = self.ops.new_dynamic_label();
            let g = DATA_GUARDS + slot as i32 * GUARD_SIZE;
            dynasm!(self.ops ; .arch x64 ; cmp Rd(r(t)), DWORD [rdx + g + GUARD_EIP] ; jne =>next);
            // After a segment load too: `check_flat` has links made to blocks
            // of other modes. (Without `far`, the context's mode is still
            // the block's.)
            if far || self.loaded_segs != 0 {
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, DWORD [r12 + CTX_MODE]
                    ; cmp ecx, DWORD [rdx + g + GUARD_MODE]
                    ; jne =>next
                );
            }
            self.guarded(slot);
            dynasm!(self.ops ; .arch x64 ; =>next);
        }
        // The engine's place for the EIP (see `Return`), made in this
        // block's mode, with its guard checked as a link's.
        dynasm!(self.ops
            ; .arch x64
            ; mov ecx, Rd(r(t))
            ; and ecx, (1 << super::block::RETURN_BITS) - 1
            ; shl ecx, RETURN_SHIFT as i8
            ; add rcx, QWORD [r12 + CTX_RETURNS]
            ; cmp Rd(r(t)), DWORD [rcx + RETURN_EIP]
            ; jne =>miss
        );
        if far {
            dynasm!(self.ops
                ; .arch x64
                ; mov eax, DWORD [r12 + CTX_MODE]
                ; cmp DWORD [rcx + RETURN_MODE], eax
                ; jne =>miss
            );
        } else {
            dynasm!(self.ops ; .arch x64 ; cmp DWORD [rcx + RETURN_MODE], self.env.bits as i32 ; jne =>miss);
        }
        dynasm!(self.ops
            ; .arch x64
            ; mov eax, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
            ; cmp eax, DWORD [rcx + RETURN_CS_BASE]
            ; jne =>miss
        );
        if self.env.bits & super::ENV_PAGING != 0 {
            // (RDX is the block again on the way out.)
            let set = if self.env.bits & super::ENV_USER != 0 { layout::TLB_SET as i32 } else { 0 };
            let entry = set * TLB_ENTRY;
            let data_ptr = self.data_ptr;
            dynasm!(self.ops
                ; .arch x64
                ; mov edx, DWORD [rcx + RETURN_PAGE]
                ; mov eax, edx
                ; and edx, (layout::TLB_SET - 1) as i32
                ; shl edx, TLB_ENTRY_SHIFT
                ; inc eax
                ; cmp eax, DWORD [rbx + rdx + TLB + entry + layout::TLB_READ_TAG as i32]
                ; jne >not
                ; mov eax, DWORD [rbx + rdx + TLB + entry + layout::TLB_PHYS as i32]
                ; cmp eax, DWORD [rcx + RETURN_PHYS]
                ; jne >not
                ; jmp QWORD [rcx + RETURN_CODE]
                ; not:
                ; mov rdx, QWORD data_ptr
                ; jmp =>miss
            );
        } else {
            dynasm!(self.ops ; .arch x64 ; jmp QWORD [rcx + RETURN_CODE]);
        }
    }

    /// Leave through link `slot` to another page, if fetching its target
    /// goes as when the link was made (its `Guard`): the same CS base, A20
    /// gate and paging, and with paging the target page's translation
    /// still in the TLB (a return's link has checked the EIP). Otherwise
    /// through the stub, to the execution loop. RDX is the block.
    fn guarded(&mut self, slot: usize) {
        let stub = *self.stubs[slot].get_or_insert_with(|| self.ops.new_dynamic_label());
        let g = DATA_GUARDS + slot as i32 * GUARD_SIZE;
        dynasm!(self.ops
            ; .arch x64
            ; mov ecx, DWORD [rbx + seg_field(Seg::CS, layout::SEG_BASE)]
            ; cmp ecx, DWORD [rdx + g + GUARD_CS_BASE]
            ; jne =>stub
        );
        // The A20 gate and paging are as the link was made: the block runs
        // only in the environment it was translated for, and its links were
        // made in it.
        if self.env.bits & super::ENV_PAGING != 0 {
            // The TLB entry of the page in the set of the privilege level.
            let set = if self.env.bits & super::ENV_USER != 0 { layout::TLB_SET as i32 } else { 0 };
            let entry = set * TLB_ENTRY;
            let (fetch, back) = (self.ops.new_dynamic_label(), self.ops.new_dynamic_label());
            let go = self.ops.new_dynamic_label();
            self.slow.push(Slow::Fetch { at: fetch, back, go, stub, slot });
            dynasm!(self.ops
                ; .arch x64
                ; =>back
                ; mov ecx, DWORD [rdx + g + GUARD_PAGE]
                ; mov eax, ecx
                ; and ecx, (layout::TLB_SET - 1) as i32
                ; shl ecx, TLB_ENTRY_SHIFT
                ; inc eax
                ; cmp eax, DWORD [rbx + rcx + TLB + entry + layout::TLB_READ_TAG as i32]
                ; jne =>fetch
                ; mov eax, DWORD [rbx + rcx + TLB + entry + layout::TLB_PHYS as i32]
                ; cmp eax, DWORD [rdx + g + GUARD_PHYS]
                ; jne =>stub
                ; =>go
            );
        }
        self.link_jump(slot);
    }

    /// The jump of link `slot`: to its stub, until the engine makes it a
    /// link (`patch_link`). A return's links are made again for each place
    /// it goes to in turn: they jump where the block's `links` says
    /// (RDX is the block), as rewriting code that just ran is slow.
    fn link_jump(&mut self, slot: usize) {
        let stub = *self.stubs[slot].get_or_insert_with(|| self.ops.new_dynamic_label());
        if slot >= RETURN_LINK {
            dynasm!(self.ops ; .arch x64 ; jmp QWORD [rdx + DATA_LINKS + slot as i32 * 8]);
            return;
        }
        dynasm!(self.ops ; .arch x64 ; jmp =>stub);
        self.sites.push((slot as u8, self.ops.offset().0 as u32 - 4));
    }

    fn commit(&mut self, commit: Option<(Gpr, T)>) {
        if let Some((g, t)) = commit {
            self.uop(&Uop::Set { r: g, t });
        }
    }

    /// The host register with the guest's flags: EBP (`ebp`), or EAX with
    /// them from the CPU.
    fn flags_reg(&mut self, ebp: bool) -> u8 {
        if ebp {
            RBP
        } else {
            self.load_flags_eax(false);
            RAX
        }
    }

    /// EAX = the guest's flags, from EBP (`ebp`) or the CPU.
    fn load_flags_eax(&mut self, ebp: bool) {
        if ebp {
            dynasm!(self.ops ; .arch x64 ; mov eax, ebp);
        } else {
            dynasm!(self.ops ; .arch x64 ; mov eax, DWORD [rbx + FLAGS]);
        }
    }

    /// Jump to `yes` if condition `cc` holds on the guest's flags, in EBP
    /// (`ebp`) or the CPU.
    fn condition(&mut self, cc: ConditionCode, yes: DynamicLabel, ebp: bool) {
        if self.test_condition(cc, ebp) {
            dynasm!(self.ops ; .arch x64 ; jnz =>yes);
        } else {
            dynasm!(self.ops ; .arch x64 ; jz =>yes);
        }
    }

    /// Test condition `cc` on the guest's flags, in EBP (`ebp`) or the CPU:
    /// it holds if the host's ZF is clear (true) or set (false).
    fn test_condition(&mut self, cc: ConditionCode, ebp: bool) -> bool {
        use ConditionCode as C;
        let bits = super::flags::cond_flags(cc) as i32;
        match cc {
            C::o | C::b | C::e | C::be | C::s | C::p | C::no | C::ae | C::ne | C::a | C::ns | C::np => {
                if ebp {
                    dynasm!(self.ops ; .arch x64 ; test ebp, bits);
                } else {
                    dynasm!(self.ops ; .arch x64 ; test DWORD [rbx + FLAGS], bits);
                }
                matches!(cc, C::o | C::b | C::e | C::be | C::s | C::p)
            }
            C::l | C::ge => {
                // SF != OF: OF moved down to SF's bit.
                let f = self.flags_reg(ebp);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(f)
                    ; shr ecx, 4
                    ; xor ecx, Rd(f)
                    ; test ecx, SF as i32
                );
                cc == C::l
            }
            _ => {
                // LE: ZF or SF != OF; G: neither. OF alone moved down to
                // SF's bit, then SF and ZF in.
                let f = self.flags_reg(ebp);
                dynasm!(self.ops
                    ; .arch x64
                    ; mov ecx, Rd(f)
                    ; shr ecx, 4
                    ; and ecx, SF as i32
                    ; xor ecx, Rd(f)
                    ; test ecx, (SF | ZF) as i32
                );
                cc == C::le
            }
        }
    }
}
