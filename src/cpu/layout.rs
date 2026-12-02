//! Where the dynamic recompiler's generated code finds the CPU's state:
//! byte offsets into `Cpu` (whose registers are private to this module).

use std::mem::{offset_of, size_of};

use super::{Cpu, CpuFlags, SegCache};

/// EAX..EDI, 4 bytes each in encoding order.
pub const GPR: usize = offset_of!(Cpu, gpr);
pub const EIP: usize = offset_of!(Cpu, eip);
/// EFLAGS, a u32 (`CpuFlags` is transparent).
pub const FLAGS: usize = offset_of!(Cpu, flags);
/// The segment registers' caches, ES, CS, SS, DS, FS, GS.
pub const SEG: usize = offset_of!(Cpu, seg);
pub const SEG_SIZE: usize = size_of::<SegCache>();
pub const SEG_SELECTOR: usize = offset_of!(SegCache, selector);
pub const SEG_BASE: usize = offset_of!(SegCache, base);
pub const SEG_LIMIT: usize = offset_of!(SegCache, limit);
pub const SEG_LO: usize = offset_of!(SegCache, lo);
pub const SEG_HI: usize = offset_of!(SegCache, hi);
pub const SEG_RIGHTS: usize = offset_of!(SegCache, rights);
pub const SEG_ATTR: usize = offset_of!(SegCache, attr);
/// The access byte of a real-mode segment (`Cpu::load_seg_real`).
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const AR_DATA_RW: u16 = super::regs::AR_DATA_RW;
/// The access rights of a virtual-8086 mode segment (`Cpu::load_seg_v86`).
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const AR_DATA_RW_V86: u16 = super::regs::AR_DATA_RW_V86;
/// `SegCache::rights` bits.
pub const RIGHT_READ: u8 = super::regs::RIGHT_READ;
pub const RIGHT_WRITE: u8 = super::regs::RIGHT_WRITE;
pub const CR0: usize = offset_of!(Cpu, cr0);
pub const CR4: usize = offset_of!(Cpu, cr4);
/// XMM0-XMM7 (16 bytes each) and MXCSR.
pub const XMM: usize = offset_of!(Cpu, sse.xmm);
pub const MXCSR: usize = offset_of!(Cpu, sse.mxcsr);
pub const CPL: usize = offset_of!(Cpu, cpl);
pub const EXECUTED: usize = offset_of!(Cpu, executed);
/// Where the bus starts. Its fields that translated code reaches lead it
/// (`Bus` is `repr(C)`): the clock's count and deadline at the start of a
/// cache line, then the A20 mask, `irq_ready` and the video write counts.
/// So they lie in `HOT` bytes from here, at the same place whatever
/// changes in the rest of the bus (#2707).
pub const BUS: usize = offset_of!(Cpu, bus);
pub const HOT: usize = 256;
pub const ICOUNT: usize = offset_of!(Cpu, bus.clock.icount);
pub const DEADLINE: usize = offset_of!(Cpu, bus.clock.deadline);
pub const A20_MASK: usize = offset_of!(Cpu, bus) + crate::bus::A20_MASK_OFFSET;
/// `Bus::irq_ready` (a bool) and `Cpu::irq_shadow`.
pub const IRQ_READY: usize = offset_of!(Cpu, bus) + crate::bus::IRQ_READY_OFFSET;
pub const IRQ_SHADOW: usize = offset_of!(Cpu, irq_shadow);
/// `Cpu::state`, which the interpreter loads after each instruction.
const STATE: usize = offset_of!(Cpu, state);
/// What the interpreter and the bus's accesses to RAM load each time:
/// RAM, the blocks' generations, the reset line, whether `idle` observes,
/// and the TLB's flush count (the code window's check).
const RAM: usize = offset_of!(Cpu, bus) + crate::bus::RAM_OFFSET;
const PAGE_GEN: usize = offset_of!(Cpu, bus) + crate::bus::PAGE_GEN_OFFSET;
const RESET: usize = offset_of!(Cpu, bus) + crate::bus::RESET_OFFSET;
const OBSERVE_ON: usize = offset_of!(Cpu, bus) + crate::bus::OBSERVE_ON_OFFSET;
const TLB_EPOCH: usize = offset_of!(Cpu, tlb.epoch);
/// DR7, which `code_breakpoints` loads before each instruction.
const DR7: usize = offset_of!(Cpu, dr) + 7 * 4;
/// What the execution loop loads before each instruction besides: the
/// bus's `hold`, whether `idle` watches (`Observe::watching`,
/// `Observe::in_watch`), and the core setting and protected mode latch
/// (`dynamic_active`).
const HOLD: usize = offset_of!(Cpu, bus.hold);
const OBSERVE: usize = offset_of!(Cpu, bus.observe);
const CORE: usize = offset_of!(Cpu, core);
const PM_LATCHED: usize = offset_of!(Cpu, pm_latched);
/// The counts of `Activity::video_write`, and the gap after which a write
/// starts a burst of its own (which translated code leaves to it).
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const VIDEO_BYTES: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::VIDEO_BYTES_AT;
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const BURST: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::BURST_AT;
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const LAST_WRITE: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::LAST_WRITE_AT;
#[cfg_attr(not(dynrec), allow(dead_code))]
pub const BURST_GAP: u64 = crate::autospeed::BURST_GAP;
/// What `Activity::video_write` keeps of a burst's bytes in the picture:
/// how many, and the lowest offset and the one past the highest.
pub const SHOWN_BYTES: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::SHOWN_BYTES_AT;
pub const LOW: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::LOW_AT;
pub const HIGH: usize = offset_of!(Cpu, bus.activity) + crate::autospeed::HIGH_AT;
/// A TLB entry (`Tlb::entries_ptr`): its tags and physical page, its size,
/// and the entries of each set (supervisor, then user), which a page
/// number modulo it indexes.
pub const TLB_READ_TAG: usize = super::paging::TLB_READ_TAG;
pub const TLB_WRITE_TAG: usize = super::paging::TLB_WRITE_TAG;
pub const TLB_PHYS: usize = super::paging::TLB_PHYS;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const TLB_JIT_READ: usize = super::paging::TLB_JIT_READ;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const TLB_JIT_WRITE: usize = super::paging::TLB_JIT_WRITE;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const TLB_JIT_DELTA: usize = super::paging::TLB_JIT_DELTA;
pub const TLB_ENTRY_SIZE: usize = super::paging::TLB_ENTRY_SIZE;
pub const TLB_SET: usize = super::paging::TLB_SET;
/// The TLB's entries, supervisor then user (`Tlb::entries_ptr`).
pub const TLB: usize = offset_of!(Cpu, tlb) + super::paging::TLB_ENTRIES_AT;

/// The FPU: the stack top (a usize, 0 to 7), the tags (a byte each, by
/// physical register), the status flags and the control word (u16s), and
/// the registers' doubles, 80 bits (16 bytes each) and which of those are
/// stale (a byte each), see `f80::FpuRegs`.
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub mod fpu {
    use super::super::{Cpu, FpuFlags};
    use crate::f80::FpuRegs;
    use std::mem::{offset_of, size_of};

    pub const TOP: usize = offset_of!(Cpu, fpu_top);
    pub const TAGS: usize = offset_of!(Cpu, fpu_tags);
    pub const FLAGS: usize = offset_of!(Cpu, fpu_flags);
    pub const CONTROL: usize = offset_of!(Cpu, fpu_control);
    pub const F64: usize = offset_of!(Cpu, fpu_stack) + FpuRegs::F64_OFFSET;
    pub const X80: usize = offset_of!(Cpu, fpu_stack) + FpuRegs::X80_OFFSET;
    pub const STALE: usize = offset_of!(Cpu, fpu_stack) + FpuRegs::STALE_OFFSET;
    const _: () = assert!(size_of::<FpuFlags>() == 2 && size_of::<crate::f80::F80>() == 16);
}

const _: () = assert!(size_of::<CpuFlags>() == 4);
const _: () = assert!(BUS.is_multiple_of(64) && ICOUNT == BUS && DEADLINE == BUS + 8);
// And where the bus starts in `Cpu`. With the CPU moved within its 4 KB
// page, Oni's translated code ran as fast or as slow as before, but with
// the clock 32 bytes further on against the registers and the TLB's
// entries before it, 12 to 18 % slower (#2707). A change to them that
// moves the bus has to keep this place, or show with a profile that the
// new one isn't slower.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(BUS == 0x10580);
const _: () = {
    let fields = [A20_MASK, IRQ_READY, VIDEO_BYTES, BURST, LAST_WRITE, SHOWN_BYTES, LOW, HIGH];
    let mut i = 0;
    while i < fields.len() {
        assert!(fields[i] >= BUS + 16 && fields[i] + 8 <= BUS + HOT);
        i += 1;
    }
};

// 4K aliasing (#2741): a load whose address matches a store still in
// flight in bits 0-11, but not above, waits as if it read the store's
// bytes. `Cpu` is 165 KB, so two of its hot fields 4 KB or more apart can
// match there. `HOT_STORES` are the fields stored for each instruction,
// block, memory access or video write, by the interpreter or translated
// code, and `HOT_LOADS` the other fields loaded as often; each is
// (offset, bytes). No stored field may share a 64-byte line modulo 4096
// with another hot field in a different line of `Cpu`. All of them lie
// at the heads of `Cpu` and the bus, at fixed places, below, so that a
// change elsewhere can't move them: the fields after those heads have
// other sizes on other targets, which moved a field there onto a stored
// line on Linux only. The TLB's entries are left out: 64 KB of them cover
// every offset, so each store matches the entries of 1 guest page in 128
// (#2731).
const HOT_STORES: [(usize, usize); 8] = [
    (GPR, SEG - GPR), // the registers, EIP and EFLAGS
    (SEG, 6 * SEG_SIZE),
    (IRQ_SHADOW, 1),
    (EXECUTED, 8),
    (fpu::X80, fpu::TAGS + 8 - fpu::X80),
    (XMM, MXCSR + 4 - XMM),
    (ICOUNT, 8),
    (VIDEO_BYTES, HIGH + 8 - VIDEO_BYTES),
];
const HOT_LOADS: [(usize, usize); 18] = [
    (CPL, 1),
    (DR7, 4),
    (STATE, 1),
    (CR0, 4),
    (CR4, 4),
    (DEADLINE, 8),
    (A20_MASK, 4),
    (IRQ_READY, 1),
    (TLB_EPOCH, 4),
    (RAM, size_of::<Vec<u8>>()),
    (PAGE_GEN, size_of::<Vec<u32>>()),
    (RESET, 1),
    (OBSERVE_ON, 1),
    (OBSERVE + crate::idle::PHASE_AT.0, crate::idle::PHASE_AT.1),
    (OBSERVE + crate::idle::WATCH_SINCE_AT.0, crate::idle::WATCH_SINCE_AT.1),
    (HOLD, size_of::<Option<crate::bus::Hold>>()),
    (CORE, 1),
    (PM_LATCHED, 1),
];

/// Whether a 64-byte line of `a` and a different line of `b` have the
/// same place in their 4 KB pages.
const fn aliases(a: (usize, usize), b: (usize, usize)) -> bool {
    let mut x = a.0 / 64;
    while x <= (a.0 + a.1 - 1) / 64 {
        let mut y = b.0 / 64;
        while y <= (b.0 + b.1 - 1) / 64 {
            if x != y && x % 64 == y % 64 {
                return true;
            }
            y += 1;
        }
        x += 1;
    }
    false
}

const _: () = {
    let mut i = 0;
    while i < HOT_STORES.len() {
        let mut j = 0;
        while j < HOT_STORES.len() {
            assert!(!aliases(HOT_STORES[i], HOT_STORES[j]), "hot stores alias in 4 KB");
            j += 1;
        }
        let mut j = 0;
        while j < HOT_LOADS.len() {
            assert!(!aliases(HOT_STORES[i], HOT_LOADS[j]), "a hot store aliases a hot load");
            j += 1;
        }
        i += 1;
    }
};

// And their places, as #2741 measured them. `irq_shadow`, `state`,
// `core` and `pm_latched` fill the bytes after `cpl`: they used to follow
// the bus, where `state` matched `executed` in bits 0-11. The bus's
// fields after `activity` are its first ones that translated code doesn't
// use. A change that moves any of these has to pass the check above, and
// show with a profile that the new place isn't slower.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(
    GPR == 0
        && SEG == 0x28
        && CPL == 0xB8
        && IRQ_SHADOW == 0xB9
        && STATE == 0xBA
        && CORE == 0xBB
        && PM_LATCHED == 0xBC
        && EXECUTED == 0xC0
        && fpu::X80 == 0xD0
        && XMM == 0x200
        && DR7 == 0x2DC
        && TLB == 0x360
        && TLB_EPOCH == 0x10360
        && VIDEO_BYTES == 0x10608
        && RAM == 0x10850
        && PAGE_GEN == 0x10868
        && RESET == 0x10880
        && HOLD == 0x10888
        && OBSERVE_ON == 0x108A0
);

// The fields translated code uses most lie within reach of a 12-bit offset
// from the CPU (`Cpu` is `repr(C)` for it, see `dynrec::a64`), on every
// target, so a field moved out of reach shows here too.
const _: () = assert!(fpu::X80 + 128 < 4096 && fpu::TAGS < 4096 && EXECUTED < 4096 && CPL < 4096 && FLAGS < 4096);

