//! The dynamic recompiler: translates blocks of guest instructions into
//! host machine code, as DOSBox's dynamic core does, and runs them in
//! place of the interpreter. See docs/dynrec.md.
//!
//! It is exact: every instruction sees the same instruction count (the
//! emulated time), interrupts arrive between the same instructions and
//! faults leave the same state as with the interpreter. Blocks only hold
//! instructions that can't change anything the interpreter checks between
//! instructions (see `block`), are entered only when they fit before the
//! next timer event, and bring the instruction count up to date before
//! each instruction that could read it. Instructions it doesn't translate
//! run through their interpreter handlers, called from the block.

#[cfg(dynrec)]
use crate::cpu::CpuModel;
use crate::cpu::{Cpu, Fault};
use crate::exec::{At, PageOffsets};

#[cfg(dynrec)]
mod block;
#[cfg(dynrec)]
mod codemem;
#[cfg(dynrec)]
mod fill;
#[cfg(dynrec)]
mod flags;
#[cfg(dynrec)]
mod fpu;
#[cfg(all(dynrec, target_arch = "x86_64"))]
mod group;
#[cfg(dynrec)]
mod helpers;
// (Only ARM64's code has runs; its tests run everywhere.)
#[cfg(dynrec)]
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
mod ranges;
#[cfg(dynrec)]
mod simd;
#[cfg(dynrec)]
mod translate;
#[cfg(dynrec)]
mod uop;
#[cfg(dynrec)]
mod values;
#[cfg(all(dynrec, target_arch = "x86_64"))]
mod x64;
#[cfg(all(dynrec, target_arch = "aarch64"))]
mod a64;

/// Whether this build has a code generator for its host.
pub const AVAILABLE: bool = cfg!(dynrec);

/// Whether blocks may start in a page's last 15 bytes: where the code
/// generator has them go on there (`TAIL`, `BlockData::in_tail`).
#[cfg(all(dynrec, target_arch = "x86_64"))]
pub const TAIL_STARTS: bool = x64::TAIL;
#[cfg(all(dynrec, target_arch = "aarch64"))]
pub const TAIL_STARTS: bool = a64::TAIL;
#[cfg(not(dynrec))]
pub const TAIL_STARTS: bool = false;

/// Whether translated code can run here: the build has a code generator
/// and the host lets it make memory executable (iOS and tvOS do only for a
/// JIT a debugger enabled). Where not, the interpreter runs everything.
pub fn usable() -> bool {
    #[cfg(dynrec)]
    {
        static USABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *USABLE.get_or_init(|| codemem::CodeMemory::new(1 << 16, 1 << 16).is_ok())
    }
    #[cfg(not(dynrec))]
    false
}

/// Most instructions in a block.
#[cfg(dynrec)]
pub(crate) const MAX_BLOCK: usize = 64;
/// The FPU instructions a block has at least to be translated for one
/// stack top (`block::BlockData::fpu_top`), which it checks as it starts.
#[cfg(dynrec)]
const KNOWN_TOP_USES: usize = 3;
/// Bytes of host code for translated blocks: room for games like the
/// Doom engine's, whose unrolled drawing loops are entered at every row
/// and column they can start at, a chain of blocks from each (Heretic's
/// translated code comes to about 60 MB). Only the pages code was written
/// to take memory.
#[cfg(dynrec)]
const CODE_SIZE: usize = 128 << 20;

/// How often translated code called into Rust, for the statistics.
#[derive(Clone, Debug, Default)]
pub struct Calls {
    /// `jit_fallback`, by the instruction's mnemonic.
    pub fallback: Vec<u64>,
    pub revalidate: u64,
    pub memref: u64,
    /// `jit_read` and `jit_write`.
    pub slow: u64,
    /// `jit_dev_read` and `jit_dev_write`.
    pub dev: u64,
    pub port: u64,
    pub load_seg: u64,
    /// `jit_lar`.
    pub lar: u64,
    /// `jit_tsc`.
    pub tsc: u64,
    /// `jit_fetch`.
    pub fetch: u64,
    /// `jit_smc_check`: translated stores into the running block's later
    /// bytes.
    pub smc_check: u64,
    /// The FPU handlers' code (`helpers::fpu_helper`).
    pub fpu: u64,
    /// Traps into the built-in Windows (`helpers::win32_call`), and those
    /// of them after which the block stopped.
    pub win32: u64,
    pub win32_left: u64,
    /// OpenGL's calls done without that (`helpers::jit_direct`), and
    /// those of the same functions that it left to `win32_call`, which
    /// `win32` counts too.
    pub win32_direct: u64,
    pub win32_declined: u64,
    /// Changes of the sum in blocks' code (`BlockData::sum_at`), and blocks
    /// whose code uses the one in their data since they had that many
    /// (`block::SUM_PATCHES`).
    pub sum_patches: u64,
    pub sums_left: u64,
    /// Runs of a loop's iterations done at once (`fill::run`), and their
    /// iterations.
    pub fills: u64,
    pub filled: u64,
}

/// Counts for the statistics.
#[derive(Clone, Copy, Debug, Default)]
pub struct DynStats {
    /// Blocks translated, and their guest instructions, of which these
    /// were translated into host code (the rest call their handlers).
    pub blocks: u64,
    pub instructions: u64,
    pub native: u64,
    /// Blocks translated now, their host code's bytes, and the links
    /// between them.
    pub live_blocks: u64,
    pub code_bytes: u64,
    pub links: u64,
    /// Instructions decoded for the blocks translated, and the block
    /// starts looked at to find where a block stops
    /// (`Engine::stop_for`).
    pub decoded: u64,
    pub scanned: u64,
    /// Times all translated code was thrown away.
    pub flushes: u64,
    /// Blocks run from the execution loop, and the instructions the
    /// translated code ran.
    pub runs: u64,
    pub executed: u64,
    /// Blocks that didn't fit before the timer deadline, whose bytes had
    /// changed, and that wrote over their own instructions.
    pub deadline: u64,
    pub stale: u64,
    pub smc: u64,
    /// Blocks that stopped at an instruction whose watched bytes had
    /// changed.
    pub watched: u64,
    /// Exits of translated code, by their code (`helpers::EXIT_*`), and
    /// the returns among them that went to a place none of their links
    /// had (`RETURN_MISS`).
    pub exits: [u64; 17],
    pub return_misses: u64,
}

/// What a block's code is translated for besides its instructions, which
/// the execution loop finds as the blocks it runs were translated: the size
/// of RAM, and `bits`, the block's mode with the `ENV_*` bits. None of
/// these change within a block or a chain of linked blocks: paging (CR0)
/// and CPL change only in instructions that end a block without a link,
/// the A20 gate stops the block after the port access that changed it, and
/// so does a call of the built-in Windows that changed any of them
/// (`helpers::win32_call`). A block goes on after a segment load, checking
/// the segment's accesses as if it weren't flat, and takes its links only
/// where the segments are flat as they were (`helpers::jit_fallback` notes
/// them in `JitCtx::flat`).
#[cfg(dynrec)]
#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub ram_len: u32,
    pub bits: u32,
    /// While a profile runs, the profiler's word for the block
    /// (`profile::Loc`), which its code stores in `profile::WORD` as it is
    /// entered.
    pub profile: Option<u64>,
    /// The FPU's control word as the block is translated, or with the upper
    /// byte of one it ran with before (`engine::Several`). It picks which
    /// rounding of a sum the code has inline (`x64::Gen::fpu_sum`), and
    /// isn't part of the block's key: the code checks the control word as
    /// it runs, and takes the exact routine where it differs.
    pub fpu_control: u16,
    /// The code has the sum of its chunks' generations in itself
    /// (`BlockData::sum_at`): its bytes can be changed later
    /// (`CodeMemory::patchable`), and on x86-64 it isn't a block that had
    /// many sums, that counts as 386 code (`BlockData::sized386`) or that
    /// has watched bytes (`BlockData::watched`).
    pub patch: bool,
    /// `DynState::check_fpu_values`.
    pub check_values: bool,
}

/// Paging is on.
#[cfg(dynrec)]
pub const ENV_PAGING: u32 = 1 << 3;
/// The A20 gate is open.
#[cfg(dynrec)]
pub const ENV_A20: u32 = 1 << 4;
/// CPL is 3 (the TLB's user entries).
#[cfg(dynrec)]
pub const ENV_USER: u32 = 1 << 5;
/// Real mode (CR0.PE clear): far transfers are translated.
#[cfg(dynrec)]
pub const ENV_REAL: u32 = 1 << 6;
/// Virtual-8086 mode: segment loads and far transfers are translated as in
/// real mode, for segments of `Cpu::load_seg_v86`'s.
#[cfg(dynrec)]
pub const ENV_V86: u32 = 1 << 7;
/// Segment register `seg` is flat (bit 8 + `seg as u32`): base 0, every
/// offset in its limits, readable and writable.
#[cfg(dynrec)]
pub const ENV_FLAT: u32 = 1 << 8;
/// Segment register `seg` is plain (bit 16 + `seg as u32`): expand-up,
/// readable and writable, with any base and limit (a flat one is too).
#[cfg(dynrec)]
pub const ENV_PLAIN: u32 = 1 << 16;
/// Segment register `seg` is big (bit 24 + `seg as u32`): plain, with
/// every offset in its limits (any base).
#[cfg(dynrec)]
pub const ENV_BIG: u32 = 1 << 24;
/// Every EIP is in CS's limit (4 GB), whatever CS's base and rights are: a
/// block needs no check of it, nor does a jump.
#[cfg(dynrec)]
pub const ENV_CS_4G: u32 = 1 << 14;
/// The `ENV_FLAT`, `ENV_PLAIN` and `ENV_BIG` bits, and `ENV_CS_4G`.
#[cfg(dynrec)]
pub const ENV_FLAT_ALL: u32 = 0x3F << 8 | 0x3F << 16 | 0x3F << 24 | ENV_CS_4G;

/// The `ENV_FLAT`, `ENV_PLAIN` and `ENV_BIG` bits of segment register
/// `seg`, and CS's `ENV_CS_4G`.
#[cfg(dynrec)]
pub const fn seg_env_mask(seg: crate::cpu::Seg) -> u32 {
    let own = if matches!(seg, crate::cpu::Seg::CS) { ENV_CS_4G } else { 0 };
    (ENV_FLAT | ENV_PLAIN | ENV_BIG) << seg as u32 | own
}

/// Whether blocks of the mode `mode` (`Key::mode`) may hold traps into
/// the built-in Windows: 32-bit code in protected mode at privilege level
/// 3, where its DLLs' stubs run (`win32::in_stub_page`).
#[cfg(dynrec)]
const fn holds_traps(mode: u32) -> bool {
    mode & (1 | ENV_USER | ENV_REAL | ENV_V86) == 1 | ENV_USER
}

/// Whether the interpreter runs the emulator service trap at `phys_ip`
/// (`exec::is_service_trap`), which no block starts with: all but the
/// calls of the built-in Windows that a block can hold (`holds_traps`,
/// `code32` being the code's size).
#[cfg(dynrec)]
pub(crate) fn trap_for_interpreter(cpu: &Cpu, phys_ip: usize, code32: bool) -> bool {
    let ram = cpu.bus.ram();
    crate::exec::is_service_trap(ram, phys_ip)
        && !(code32
            && cpu.cpl == 3
            && cpu.pm()
            && block::is_win32_trap(&ram[phys_ip..(phys_ip | 0xFFF) + 1]))
}

#[cfg(not(dynrec))]
pub(crate) fn trap_for_interpreter(cpu: &Cpu, phys_ip: usize, _: bool) -> bool {
    crate::exec::is_service_trap(cpu.bus.ram(), phys_ip)
}

/// The `ENV_*` bits of the CPU now.
#[cfg(dynrec)]
pub fn env_bits(cpu: &Cpu) -> u32 {
    let mut bits = flat_bits(cpu);
    if cpu.cr0 & crate::cpu::CR0_PG != 0 {
        bits |= ENV_PAGING;
    }
    if cpu.bus.a20() {
        bits |= ENV_A20;
    }
    if cpu.cpl == 3 {
        bits |= ENV_USER;
    }
    if !cpu.pe() {
        bits |= ENV_REAL;
    } else if cpu.v86() {
        bits |= ENV_V86;
    }
    bits
}

/// The `ENV_FLAT_ALL` bits of the segment registers now.
#[cfg(dynrec)]
pub fn flat_bits(cpu: &Cpu) -> u32 {
    crate::cpu::Seg::ALL.iter().fold(0, |bits, &seg| bits | flat_bit(cpu, seg))
}

/// The `ENV_FLAT_ALL` bits of segment register `seg` now
/// (`seg_env_mask`'s).
#[cfg(dynrec)]
#[inline]
pub fn flat_bit(cpu: &Cpu, seg: crate::cpu::Seg) -> u32 {
    use crate::cpu::layout::{RIGHT_READ, RIGHT_WRITE};
    let c = cpu.seg_cache(seg);
    let plain = c.lo == 0 && c.rights & (RIGHT_READ | RIGHT_WRITE) == RIGHT_READ | RIGHT_WRITE;
    let big = plain && c.hi == u32::MAX;
    let flat = big && c.base == 0;
    let bits = ((flat as u32) << 8 | (plain as u32) << 16 | (big as u32) << 24) << seg as u32;
    // (A code segment is never writable in protected mode, so never plain.)
    let cs_4g = seg == crate::cpu::Seg::CS && c.limit == u32::MAX;
    bits | if cs_4g { ENV_CS_4G } else { 0 }
}

/// What `DynState::run` did.
#[cfg_attr(not(dynrec), allow(dead_code))]
pub(crate) enum Run {
    /// Nothing: the interpreter runs the instruction.
    Interpret,
    /// Translated code ran; EIP is where it stopped. `page` is the page the
    /// last instruction was in (see `Page`).
    Ran { page: Page },
    /// An instruction faulted. It was undone, but for being counted as
    /// executed: EIP is on it and ESP as before. The execution loop
    /// delivers the fault and counts the instruction.
    Fault { fault: Fault, phys_ip: usize, page: Page },
    /// An instruction's handler panicked.
    Panic(Box<dyn std::any::Any + Send>),
}

/// The linear and physical address of the page translated code ran its
/// last instruction in. Blocks linked across pages move on without the
/// execution loop, whose code window the interpreter would have moved to
/// that page (see `exec::CodeWindow`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Page {
    pub lin: u32,
    pub phys: usize,
}

/// Whether FPU instruction `instr` is translated, which leaves nothing but
/// the rare cases to its handler: for the tests, which want each of these
/// among their instructions.
#[cfg(dynrec)]
pub fn translates_fpu(instr: &iced_x86::Instruction) -> bool {
    fpu::translate(instr, false, &mut Vec::new())
}

/// The recompiler's state: its translated code and what it knows about it.
#[derive(Default)]
pub struct DynState {
    #[cfg(dynrec)]
    engine: Option<Box<engine::Engine>>,
    /// The code memory couldn't be set up: the interpreter runs everything.
    #[cfg(dynrec)]
    unavailable: bool,
    /// Bytes of host code to reserve, if not `CODE_SIZE`.
    code_size: Option<usize>,
    /// `check_fpu_values`, or None for `RUST_DOS_CHECK_FPU_VALUES`.
    #[cfg(dynrec)]
    check_values: Option<bool>,
    stats: DynStats,
    /// Where in a page no block may hold an instruction (`stop_at`).
    stop_offsets: PageOffsets,
}

impl DynState {
    /// Leave the instructions at these offsets of any page to the
    /// interpreter, for a hook that has to see them
    /// (`ExecHook::stop_offsets`). The blocks that hold one at an offset
    /// that wasn't there before go.
    pub fn stop_at(&mut self, offsets: PageOffsets) {
        if offsets == self.stop_offsets {
            return;
        }
        #[cfg(dynrec)]
        if let Some(engine) = &mut self.engine {
            engine.stop_at(offsets, &mut self.stats);
        }
        self.stop_offsets = offsets;
    }

    /// Forget all translated code.
    pub fn flush(&mut self) {
        #[cfg(dynrec)]
        if let Some(engine) = &mut self.engine {
            engine.flush(&mut self.stats);
        }
    }

    pub fn stats(&self) -> DynStats {
        #[cfg(dynrec)]
        if let Some(engine) = &self.engine {
            return DynStats { links: engine.links(), ..self.stats };
        }
        self.stats
    }

    /// How often translated code called into Rust.
    #[cfg(dynrec)]
    pub fn calls(&self) -> Option<&Calls> {
        self.engine.as_ref().map(|e| e.calls())
    }

    #[cfg(not(dynrec))]
    pub fn calls(&self) -> Option<&Calls> {
        None
    }

    /// The counts but for the links, which take counting: for every
    /// frame.
    pub fn counts(&self) -> DynStats {
        self.stats
    }

    /// Reserve `bytes` for host code from now on, instead of 128 MB: the
    /// tests fill a small one. Forgets all translated code.
    pub fn set_code_size(&mut self, bytes: usize) {
        #[cfg(dynrec)]
        {
            self.engine = None;
        }
        self.code_size = Some(bytes);
    }

    /// Have translated code check, before each instruction, that every host
    /// register it keeps an FPU register's double in (`values`) has the
    /// double the `Cpu` has, and on x86-64 that the MMX state is as the
    /// block knows it (`x64::MmxKnown`) and that no register lacks its
    /// double where FPU instructions read them (`Gen::check_doubles`), and
    /// stop the program where something differs. The recompiler's tests
    /// set it; `RUST_DOS_CHECK_FPU_VALUES=1` does for a program. Forgets
    /// all translated code.
    pub fn check_fpu_values(&mut self, check: bool) {
        #[cfg(dynrec)]
        {
            self.engine = None;
            self.check_values = Some(check);
        }
        let _ = check;
    }

    /// Run translated code from the instruction at `at`, which is in the
    /// interpreter's code window, translating it first if need be. With
    /// `single`, blocks hold one instruction (`Cpu::step`).
    #[cfg(dynrec)]
    pub(crate) fn run(&mut self, cpu: &mut Cpu, at: &At, single: bool) -> Run {
        self.run_to(cpu, at, single, None)
    }

    /// `run`, coming back after each block, for a program on its way to a
    /// loop's head that the idle skip waits for (`Observe::head_ahead`):
    /// `head` is the head's EIP, where it is in this segment. A block that
    /// has the head's instruction in it is left to the interpreter.
    #[cfg(dynrec)]
    pub(crate) fn run_ahead(&mut self, cpu: &mut Cpu, at: &At, head: Option<u32>) -> Run {
        self.run_to(cpu, at, false, Some(head))
    }

    #[cfg(dynrec)]
    fn run_to(&mut self, cpu: &mut Cpu, at: &At, single: bool, ahead: Option<Option<u32>>) -> Run {
        if self.engine.is_none() {
            if self.unavailable {
                return Run::Interpret;
            }
            match engine::Engine::new(cpu.model, cpu.bus.ram().len() as u32, self.code_size.unwrap_or(CODE_SIZE)) {
                Ok(mut engine) => {
                    engine.check_values = self.check_values.unwrap_or_else(|| {
                        std::env::var_os("RUST_DOS_CHECK_FPU_VALUES").is_some_and(|v| v != "0")
                    });
                    engine.stop_at(self.stop_offsets, &mut self.stats);
                    self.engine = Some(Box::new(engine));
                }
                Err(e) => {
                    cpu.bus.log_string(&format!("[DYNREC] No memory for translated code ({}), interpreting", e));
                    self.unavailable = true;
                    return Run::Interpret;
                }
            }
        }
        let engine = self.engine.as_mut().unwrap();
        // The translated code counts its instructions as it returns, as
        // the interpreter counts each.
        let before = cpu.executed;
        let run = engine.run(cpu, at, single, ahead, &mut self.stats);
        cpu.bus.clock.release_stop();
        self.stats.executed += cpu.executed.wrapping_sub(before);
        run
    }

    #[cfg(not(dynrec))]
    pub(crate) fn run(&mut self, _cpu: &mut Cpu, _at: &At, _single: bool) -> Run {
        Run::Interpret
    }

    #[cfg(not(dynrec))]
    pub(crate) fn run_ahead(&mut self, _cpu: &mut Cpu, _at: &At, _head: Option<u32>) -> Run {
        Run::Interpret
    }
}

#[cfg(dynrec)]
mod engine {
    use std::collections::HashMap;
    use std::ptr::NonNull;

    use super::block::{BlockData, Guard, LINKS, RETURN_BITS, RETURN_LINK, RETURN_MISS, Return, WATCH_AFTER};
    use crate::cpu::{CR0_PG, Seg};
    use super::codemem::CodeMemory;
    use super::helpers::*;
    #[cfg(target_arch = "aarch64")]
    use super::a64 as backend;
    #[cfg(target_arch = "x86_64")]
    use super::x64 as backend;
    use super::*;

    /// What a block is translated for: where its bytes are, the EIP they
    /// were decoded at, and how.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Key {
        phys: u32,
        eip: u32,
        /// Bit 0: 32-bit code; bit 1: one instruction (`Cpu::step`); bit 2:
        /// a 32-bit stack; and the `Env` bits.
        mode: u32,
    }

    impl std::hash::Hash for Key {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            state.write_u64((self.phys as u64) << 32 | self.eip as u64);
            state.write_u64(self.mode as u64);
        }
    }

    /// A hasher for keys, which hash as one word: a multiply is enough.
    #[derive(Default)]
    struct KeyHasher(u64);

    impl std::hash::Hasher for KeyHasher {
        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.write_u64(b as u64);
            }
        }

        fn write_u64(&mut self, v: u64) {
            self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517C_C1B7_2722_0A95);
        }

        fn finish(&self) -> u64 {
            self.0
        }
    }

    type KeyMap = HashMap<Key, u32, std::hash::BuildHasherDefault<KeyHasher>>;

    impl Key {
        fn index(&self) -> usize {
            (self.phys ^ self.eip.rotate_left(13) ^ self.mode.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0x9E37_79B1)
                as usize
                >> (32 - FRONT_BITS)
        }
    }

    /// A translated block: its code, its guest block (owned: freed when the
    /// block is), and the links of other blocks to it.
    struct Block {
        key: Key,
        code: *const u8,
        /// `Code::fits`.
        fits: usize,
        /// Bytes of the code.
        len: usize,
        /// Its cold part (see `codemem`), and that part's bytes.
        cold: *const u8,
        cold_len: usize,
        /// Which translation this is: the index and the code's place are
        /// reused when blocks go.
        serial: u64,
        data: NonNull<BlockData>,
        /// Blocks (index, link) whose link leads here, and the block each
        /// of this one's links leads to: each link is in the backlinks of
        /// that block, once.
        backlinks: Vec<(u32, u8)>,
        targets: [Option<u32>; LINKS],
        /// The return link a return to none of their places takes over
        /// next, once all are made.
        next_return: u8,
        /// Whether the table of places returns went to may lead here.
        returned_to: bool,
    }

    impl Drop for Block {
        fn drop(&mut self) {
            // SAFETY: the data was leaked from a box when the block was
            // made, and nothing runs the block's code any more.
            drop(unsafe { Box::from_raw(self.data.as_ptr()) });
        }
    }

    /// A slot of the direct-mapped table in front of the map: a block's key,
    /// its index + 1 (0 for none) and its code, so that finding it takes one
    /// cache line.
    #[derive(Clone, Copy)]
    struct Front {
        key: Key,
        index: u32,
        code: *const u8,
    }

    impl Front {
        const EMPTY: Front = Front { key: Key { phys: u32::MAX, eip: 0, mode: 0 }, index: 0, code: std::ptr::null() };
    }

    /// log2 of the slots of the direct-mapped table in front of the map,
    /// and of the table of places where no block starts.
    const FRONT_BITS: u32 = 14;
    const NONE_BITS: u32 = 12;

    /// Point the jumps of link `slot` of a block (whose code is at `code`)
    /// where its `links` says.
    fn patch_links(mem: &mut CodeMemory, code: *const u8, data: &BlockData, slot: usize) {
        for &(k, off) in data.sites.iter() {
            if k as usize == slot {
                // SAFETY: the site is in the block's code.
                backend::patch_link(mem, unsafe { code.add(off as usize) }, data.links[slot] as *const u8);
            }
        }
    }

    /// The code generations of the chunks an instruction at `phys` can be
    /// in (it is at most 15 bytes long), up to the end of RAM: a block may
    /// start in the last 15 bytes of RAM's last page.
    fn instr_gens(page_gen: &[u32], phys: u32) -> u32 {
        let first = phys as usize >> crate::bus::GEN_SHIFT;
        let last = ((phys as usize + 14) >> crate::bus::GEN_SHIFT).min(page_gen.len() - 1);
        page_gen[first].wrapping_add(page_gen[last])
    }

    /// A link to another page (or a return's) that the execution loop
    /// makes when it runs the block at `eip` next: the block `from` (the
    /// translation `serial`, in case the index has been reused) left
    /// through link `slot` for it. Links are made while nothing was thrown
    /// away (`flushes`), between blocks of one `mode`.
    #[derive(Clone, Copy)]
    struct Pending {
        from: u32,
        serial: u64,
        slot: u8,
        eip: u32,
        mode: u32,
        flushes: u64,
    }

    /// The blocks that start in a physical page (`Engine::starts`), by
    /// where they start and their index, in that order, and the most bytes
    /// in the page any of them held: a block that starts further back
    /// than that can't hold a place.
    #[derive(Default)]
    struct Starts {
        list: Vec<(u32, u32)>,
        longest: u32,
    }

    /// What a block ran with several of (`EXIT_TOP`), so that it isn't
    /// translated for one: stack tops of the FPU, or precisions and ways to
    /// round. For those, the upper byte of the control word whose sums its
    /// code has inline then: the one it was translated for before, as the
    /// other may be rare, unless only the other has inline sums. And whether
    /// its chunks had so many sums that its code has none
    /// (`BlockData::worn`), with the physical address where the block ended
    /// then: while its bytes stay, it ends there again, whatever blocks have
    /// started inside it since (`Engine::stop_for`).
    #[derive(Clone, Copy, Default)]
    struct Several {
        tops: bool,
        rounding: Option<u8>,
        sums: bool,
        end: Option<u32>,
    }

    pub struct Engine {
        mem: CodeMemory,
        pending: Option<Pending>,
        enter: backend::Enter,
        ctx: Box<JitCtx>,
        blocks: Vec<Option<Block>>,
        free: Vec<u32>,
        map: KeyMap,
        /// Places where no block starts (the interpreter runs the
        /// instruction: an emulator service trap, HLT), with the code
        /// generations of the instruction's chunks then, direct-mapped.
        none: Box<[Option<(Key, u32)>]>,
        /// The blocks of keys' slots.
        front: Box<[Front]>,
        /// Places returns and indirect calls went to, for all blocks
        /// (`Return`, at a fixed address the code has; `jit_return`
        /// writes them too). The block an entry leads to starts at the
        /// entry's EIP, so retiring it clears that entry alone.
        returns: Box<[Return]>,
        /// Per physical page, how often each byte was poked: changed where
        /// a block went stale or wrote over itself (see
        /// `block::WATCH_AFTER`).
        pokes: HashMap<u32, Box<[u8]>>,
        /// The keys of blocks that ran with several stack tops of the FPU,
        /// several ways to round or many sums of generations.
        any_top: HashMap<Key, Several, std::hash::BuildHasherDefault<KeyHasher>>,
        /// The blocks that start in each physical page, to find where a
        /// block that starts inside another stops (`Engine::stop_for`).
        starts: HashMap<u32, Starts>,
        /// The timer deadline a block didn't fit before: the interpreter
        /// runs the instructions up to it, and translating a block at each
        /// would fill the memory with blocks that start anywhere.
        stepping_to: Option<u64>,
        /// Where in a page no block holds an instruction
        /// (`DynState::stop_at`).
        stop_offsets: PageOffsets,
        /// The CPU model the blocks' handlers were chosen for, and the size
        /// of the RAM their code was translated for.
        model: CpuModel,
        ram_len: u32,
        /// With `RUST_DOS_PERF_MAP` set, where each block's code is, for
        /// profilers (`/tmp/perf-PID.map`, as Linux perf reads it).
        perf_map: Option<std::fs::File>,
        /// `DynState::check_fpu_values`.
        pub check_values: bool,
    }

    impl Engine {
        pub fn new(model: CpuModel, ram_len: u32, code_size: usize) -> std::io::Result<Self> {
            let mut mem = CodeMemory::new(code_size, backend::PIECE)?;
            let tramp = backend::trampoline();
            let base = mem.add(&tramp.bytes).expect("room for the trampoline") as usize;
            mem.keep();
            // SAFETY: `enter` is the trampoline's entry, whose signature
            // `Enter` is.
            let enter = unsafe { std::mem::transmute::<usize, backend::Enter>(base + tramp.enter) };
            let mut returns = vec![Return::NONE; 1 << RETURN_BITS].into_boxed_slice();
            let mut ctx = Box::new(JitCtx::new(base + tramp.exit));
            ctx.fpu[4] = base + tramp.addsub;
            for (thunk, at) in ctx.thunks.iter_mut().zip(tramp.thunks) {
                *thunk = base + at;
            }
            ctx.returns = returns.as_mut_ptr();
            Ok(Engine {
                mem,
                pending: None,
                enter,
                ctx,
                blocks: Vec::new(),
                free: Vec::new(),
                map: KeyMap::default(),
                none: vec![None; 1 << NONE_BITS].into_boxed_slice(),
                front: vec![Front::EMPTY; 1 << FRONT_BITS].into_boxed_slice(),
                returns,
                pokes: HashMap::new(),
                any_top: Default::default(),
                starts: HashMap::new(),
                stepping_to: None,
                stop_offsets: PageOffsets::NONE,
                model,
                ram_len,
                perf_map: std::env::var_os("RUST_DOS_PERF_MAP").and_then(|_| {
                    std::fs::File::create(format!("/tmp/perf-{}.map", std::process::id())).ok()
                }),
                check_values: false,
            })
        }

        pub fn flush(&mut self, stats: &mut DynStats) {
            self.blocks.clear();
            self.free.clear();
            self.map.clear();
            self.starts.clear();
            self.none.fill(None);
            self.front.fill(Front::EMPTY);
            self.returns.fill(Return::NONE);
            self.pokes.clear();
            self.any_top.clear();
            self.mem.clear();
            stats.flushes += 1;
            stats.live_blocks = 0;
            stats.code_bytes = 0;
        }

        /// Hold no instruction at `offsets` in a block from now on: the
        /// blocks that do go, unless the offset was there before.
        pub fn stop_at(&mut self, offsets: PageOffsets, stats: &mut DynStats) {
            let new = offsets.without(&self.stop_offsets);
            self.stop_offsets = offsets;
            if new.is_empty() {
                return;
            }
            for index in 0..self.blocks.len() {
                let holds = self.blocks[index].as_ref().is_some_and(|block| {
                    // SAFETY: owned by the block, and not in use.
                    let data = unsafe { block.data.as_ref() };
                    (0..data.count()).any(|ix| new.has(data.phys_of(ix)))
                });
                if holds {
                    self.retire(index as u32, stats);
                }
            }
        }

        /// Calls of Rust from translated code.
        pub fn calls(&self) -> &super::Calls {
            &self.ctx.calls
        }

        /// Links between blocks now.
        pub fn links(&self) -> u64 {
            self.blocks.iter().flatten().map(|b| b.backlinks.len() as u64).sum()
        }

        /// The block for `key` and its code, if there is one.
        #[inline(always)]
        fn lookup(&mut self, key: Key) -> Option<(u32, *const u8)> {
            let slot = key.index();
            let front = self.front[slot];
            if front.index != 0 && front.key == key {
                return Some((front.index - 1, front.code));
            }
            let index = *self.map.get(&key)?;
            let code = self.blocks[index as usize].as_ref().unwrap().code;
            self.front[slot] = Front { key, index: index + 1, code };
            Some((index, code))
        }

        /// The block for `key` at `at` and its code, translating it if need
        /// be; None if no block starts there.
        fn find(&mut self, cpu: &mut Cpu, at: &At, key: Key, stats: &mut DynStats) -> Option<(u32, *const u8)> {
            if let Some(found) = self.lookup(key) {
                return Some(found);
            }
            if self.stepping_to == Some(cpu.bus.clock.deadline)
                || self.stop_offsets.has(key.phys as usize)
            {
                return None;
            }
            // Writes to the instruction's blocks must bump their generations
            // from now on (see `Bus::code_blocks`), for `none` too.
            cpu.bus.mark_code(key.phys as usize, key.phys as usize + 15);
            let none = key.index() >> (FRONT_BITS - NONE_BITS);
            let gens = instr_gens(&cpu.bus.page_gen, key.phys);
            if self.none[none] == Some((key, gens)) {
                return None;
            }
            let found = self.translate(cpu, at, key, stats);
            // (Not for an instruction that may run on into the next page
            // with paging on, where its translation also depends on where
            // that page is mapped: without paging, `gens` covers its bytes
            // there.)
            let tail = key.phys & 0xFFF > 0x1000 - 15;
            if found.is_none() && !(tail && key.mode & ENV_PAGING != 0) {
                self.none[none] = Some((key, gens));
            }
            found.map(|index| (index, self.blocks[index as usize].as_ref().unwrap().code))
        }

        /// Translate the block at `at`. None if no block starts there.
        fn translate(&mut self, cpu: &mut Cpu, at: &At, key: Key, stats: &mut DynStats) -> Option<u32> {
            let _profile = crate::profile::zone(crate::profile::Zone::Translate);
            let single = key.mode & 2 != 0;
            let pokes = self.pokes.get(&(key.phys >> 12)).map(|p| &p[..]);
            let stack32 = key.mode & 4 != 0;
            let real = key.mode & ENV_REAL != 0;
            let v86 = key.mode & ENV_V86 != 0;
            let fast_fpu = cpu.fpu_fast;
            let i486 = cpu.model >= CpuModel::I486;
            let p6 = cpu.model.is_p6();
            let simd = if backend::SIMD {
                let mmx = if cpu.model.has_mmx() { super::simd::MMX } else { 0 };
                mmx | if cpu.model.has_sse() { super::simd::SSE } else { 0 }
            } else {
                0
            };
            let tsc = cpu.model >= CpuModel::Pentium;
            let fence = cpu.model.has_sse();
            let simd = simd
                | if tsc { super::simd::TSC } else { 0 }
                | if fence { super::simd::FENCE } else { 0 };
            let (system, segments, fpu) = (backend::SYSTEM, backend::SEGMENTS, backend::FPU);
            // An instruction's operations, as `translate::translate` gives
            // them.
            let uops = |instr: &iced_x86::Instruction, next: u32| {
                use super::translate::translate;
                translate(
                    instr, next, stack32, system, segments, fpu, fast_fpu, real, v86, i486, p6,
                    simd,
                )
            };
            // The block goes on after a conditional jump its code takes.
            let side = |instr: &iced_x86::Instruction| uops(instr, instr.next_ip32()).is_some();
            let max = if single { 1 } else { MAX_BLOCK };
            let next = if backend::TAIL { Self::next_page(cpu, at) } else { None };
            let ram = cpu.bus.ram();
            let page_gen = &cpu.bus.page_gen;
            let several = self.any_top.get(&key).copied().unwrap_or_default();
            let stop = if single {
                None
            } else if several.end.is_some() {
                several.end
            } else {
                self.stop_for(key, ram, page_gen, &mut stats.scanned)
            };
            let decoded = &mut stats.decoded;
            let mut data = BlockData::build(
                at,
                ram,
                page_gen,
                max,
                pokes,
                backend::TAIL,
                next,
                stop,
                holds_traps(key.mode),
                &self.stop_offsets,
                side,
                decoded,
            )?;
            // 16-bit code with 32-bit operands or addresses was written
            // for a 386 (`Cpu::code386`), as the interpreter counts where
            // it decodes. The block keeps its count for when it is found
            // unchanged after its bytes were written (`jit_revalidate`): a
            // program EXEC starts again at the same address runs it again
            // without a translation.
            if !at.code32 {
                data.sized386 = (0..data.count())
                    .filter(|&ix| {
                        let bytes = &data.bytes[data.offset(ix)..];
                        crate::cpu::program_386_code(data.phys_of(ix), bytes)
                    })
                    .count() as u32;
            }
            cpu.code386 = cpu.code386.saturating_add(data.sized386);
            cpu.bus.mark_code(data.phys as usize, (data.phys + data.len) as usize);
            if data.next_len != 0 {
                cpu.bus.mark_code(data.next as usize, (data.next + data.next_len) as usize);
            }
            let mut items: Vec<_> = (0..data.count())
                .map(|ix| {
                    let next = data.eips[ix].wrapping_add(data.instrs[ix].len() as u32);
                    uops(&data.instrs[ix], next)
                })
                .collect();
            // Instructions whose only watched bytes are their immediate (a
            // constant the program pokes before each loop) read it instead.
            if !data.watched.is_empty() {
                let live: Vec<bool> = items
                    .iter_mut()
                    .enumerate()
                    .map(|(ix, item)| {
                        let off = data.offset(ix);
                        let watched: Vec<usize> = data.watched_in(ix).map(|w| w - off).collect();
                        match item {
                            Some(uops) if !watched.is_empty() => super::translate::live_immediate(
                                &data.instrs[ix],
                                data.phys + off as u32,
                                &watched,
                                uops,
                            ),
                            _ => false,
                        }
                    })
                    .collect();
                if live.contains(&true) {
                    data.live_imms = live.into_boxed_slice();
                }
            }
            // A block with several FPU instructions is translated for the
            // stack top as it is now, unless it ran with others before: a
            // check as it starts, instead of a load of the stack top and
            // the registers' numbers worked out for each. The same goes
            // for the control word's precision and rounding, where one of
            // its operations depends on them before the block changes them
            // or a handler may.
            // (Not 16-bit code, which another translation would count again
            // in `Cpu::code386`.)
            if backend::KNOWN_TOP && at.code32 && !several.tops {
                let fpu =
                    |uops: &&Vec<_>| matches!(uops[..], [super::uop::Uop::FpuGuard { .. }, ..]);
                if items.iter().flatten().filter(fpu).count() >= KNOWN_TOP_USES {
                    data.fpu_top = Some(cpu.fpu_top as u8 & 7);
                    let rounding = (cpu.fpu_control >> 8) as u8;
                    let mut uops = items
                        .iter()
                        .map_while(|item| item.as_ref())
                        .flatten()
                        .take_while(|uop| !matches!(uop, super::uop::Uop::FSetControl { .. }));
                    // (`ccmp` has 5 bits for it.)
                    if several.rounding.is_none() && rounding < 32 && uops.any(super::uop::rounds) {
                        data.fpu_rounding = Some(rounding);
                    }
                }
            }
            if at.code32 && !single {
                data.fill = super::fill::FillLoop::of(&data, |seg| {
                    key.mode & ENV_FLAT << seg as u32 != 0
                });
            }
            let native = items.iter().filter(|i| i.is_some()).count() as u64;
            let mut data = NonNull::from(Box::leak(Box::new(data)));
            // SAFETY: just made, and owned by the block from here on.
            let profile = cpu.bus.profile.is_some().then(|| {
                let mode = crate::profile::Mode::of(cpu.pe(), cpu.v86(), key.mode & 1 != 0);
                crate::profile::Loc::guest(crate::profile::Engine::Jit, mode, cpu.cs(), key.eip).0
            });
            let env = Env {
                ram_len: self.ram_len,
                bits: key.mode,
                profile,
                fpu_control: several
                    .rounding
                    .map_or(cpu.fpu_control, |r| (r as u16) << 8 | cpu.fpu_control & 0xFF),
                // (On x86-64 a block whose constant wore out is translated
                // again, which would count its 386 code in `Cpu::code386`
                // once more. With a RET poked over a watched instruction
                // just then, it would stop before that from then on.)
                patch: self.mem.patchable() && !several.sums && {
                    // SAFETY: owned by the block, and not in use.
                    let data = unsafe { data.as_ref() };
                    cfg!(target_arch = "aarch64")
                        || data.sized386 == 0 && data.watched.is_empty()
                },
                check_values: self.check_values,
            };
            let mut code = backend::block(unsafe { data.as_ref() }, &items, !single, env);
            let (hot_len, cold_len) = code.parts();
            let (base, cold) = match self.mem.place(hot_len, cold_len) {
                Some(at) => at,
                None => {
                    // Full: start over (nothing translated is running). A
                    // block too big for all of it isn't translated.
                    self.flush(stats);
                    match self.mem.place(hot_len, cold_len) {
                        Some(at) => at,
                        None => {
                            drop(unsafe { Box::from_raw(data.as_ptr()) });
                            return None;
                        }
                    }
                }
            };
            if cold_len != 0 {
                code.place(cold as usize - base as usize - hot_len);
            }
            let (hot_bytes, cold_bytes) = code.bytes.split_at(hot_len);
            self.mem.write(base, hot_bytes);
            if cold_len != 0 {
                self.mem.write(cold, cold_bytes);
            }
            let index = self.free.pop().unwrap_or(self.blocks.len() as u32);
            if let Some(map) = &mut self.perf_map {
                use std::io::Write;
                // SAFETY: just made.
                let d = unsafe { data.as_ref() };
                let _ = writeln!(map, "{:x} {:x} block_{:05X}_{:X}_{}", base as usize, hot_len, d.phys, d.eip, d.count());
                if cold_len != 0 {
                    let _ = writeln!(map, "{:x} {:x} cold_{:05X}_{:X}_{}", cold as usize, cold_len, d.phys, d.eip, d.count());
                }
                // With `RUST_DOS_JIT_DUMP` a directory, the block's guest
                // and host code too, to disassemble.
                if let Some(dir) = std::env::var_os("RUST_DOS_JIT_DUMP") {
                    let name = std::path::Path::new(&dir).join(format!("block_{:05X}_{:X}", d.phys, d.eip));
                    let _ = std::fs::write(name.with_extension("guest"), &d.bytes);
                    let _ = std::fs::write(name.with_extension("host"), hot_bytes);
                    if cold_len != 0 {
                        let _ = std::fs::write(name.with_extension("cold"), cold_bytes);
                    }
                }
            }
            {
                // SAFETY: owned by the block, and not in use.
                let data = unsafe { data.as_mut() };
                for (k, stub) in code.stubs.iter().enumerate() {
                    if let Some(stub) = stub {
                        data.stubs[k] = base as usize + stub;
                        data.links[k] = data.stubs[k];
                    }
                }
                data.sites = code.sites.into_boxed_slice();
                data.id = index;
                data.lag = code.lag;
                if let Some([at, lit]) = code.sum {
                    data.sum_at = base as usize + at;
                    data.sum_lit = base as usize + lit;
                }
                if let Some(page) = cpu.bus.profile.as_mut().and_then(|p| p.code_page(data.phys)) {
                    page.translated += 1;
                }
                stats.blocks += 1;
                stats.instructions += data.count() as u64;
                stats.native += native;
                stats.live_blocks += 1;
                stats.code_bytes = self.mem.used() as u64;
            }
            let block = Block {
                key,
                code: base,
                fits: code.fits,
                len: hot_len,
                cold,
                cold_len,
                serial: stats.blocks,
                data,
                backlinks: Vec::new(),
                targets: [None; LINKS],
                next_return: 0,
                returned_to: false,
            };
            if index as usize == self.blocks.len() {
                self.blocks.push(Some(block));
            } else {
                self.blocks[index as usize] = Some(block);
            }
            self.map.insert(key, index);
            // SAFETY: owned by the block, which is live.
            let len = unsafe { self.blocks[index as usize].as_ref().unwrap().data.as_ref() }.len;
            let page = self.starts.entry(key.phys >> 12).or_default();
            let at = page.list.partition_point(|&start| start < (key.phys, index));
            page.list.insert(at, (key.phys, index));
            page.longest = page.longest.max(len);
            self.front[key.index()] = Front { key, index: index + 1, code: base };
            Some(index)
        }

        /// Where a block for `key` stops: before the next place a block
        /// starts in its page, if it starts inside another block of its
        /// mode, else where it would anyway (None).
        ///
        /// Execution comes back to the middle of a block's code after the
        /// interpreter ran up to a timer deadline the block didn't fit
        /// before, and when Windows switches back to a thread, or an
        /// interrupt returns, at whatever instruction it was at. A block
        /// from there would hold the same code as the block around it, up
        /// to `MAX_BLOCK` instructions of it, and over time one would start
        /// at almost every instruction of a program's busy code, many times
        /// the memory of the code once: IGI 2's sound thread, decoding MP3
        /// in long runs of x87 code, filled the code memory every minute
        /// or two, and threw all the blocks away (#3912). Stopped at the
        /// next block, such blocks divide the code between them instead.
        ///
        /// Only blocks whose bytes are as translated count
        /// (`BlockData::current`). The blocks of code that other code was
        /// loaded over stay until they run again or all blocks are thrown
        /// away, and the new code would be cut where they started. A loop
        /// that goes back to the new block's first instruction keeps its
        /// whole code (`BlockData::build`).
        fn stop_for(&self, key: Key, ram: &[u8], page_gen: &[u32], scanned: &mut u64) -> Option<u32> {
            let page = self.starts.get(&(key.phys >> 12))?;
            let list = &page.list;
            let ours = |index: u32| {
                let block = self.blocks[index as usize].as_ref()?;
                // SAFETY: owned by the block, which is live.
                (block.key.mode == key.mode).then_some(unsafe { block.data.as_ref() })
            };
            // The blocks that start before it, nearest first, as far back
            // as the page's longest block reaches. (The bytes are
            // compared only where they change the answer.)
            let below = list.partition_point(|&(start, _)| start < key.phys);
            let reach = |&&(start, _): &&(u32, u32)| key.phys - start < page.longest;
            let mut near = list[..below].iter().rev().take_while(reach);
            let inside = near.any(|&(start, index)| {
                *scanned += 1;
                ours(index)
                    .is_some_and(|data| key.phys - start < data.len && data.current(ram, page_gen))
            });
            if !inside {
                return None;
            }
            let above = list.partition_point(|&(start, _)| start <= key.phys);
            list[above..].iter().find_map(|&(start, index)| {
                *scanned += 1;
                ours(index).filter(|data| data.current(ram, page_gen)).map(|_| start)
            })
        }

        /// Link block `from` to block `to`, which the execution loop is about
        /// to run at `at` after `from` left through the link for it, with
        /// the guard of how its fetch went (see `Guard`).
        fn link_guarded(&mut self, p: Pending, to: u32, cpu: &Cpu, at: &At) {
            let page = at.lin_ip >> 12;
            let paging = cpu.cr0 & CR0_PG != 0;
            // The page as the fetch found it. A return within the page the
            // code runs in was fetched through the code window, so the TLB
            // may have lost that page (`jit_fetch` takes such a link
            // without it), or have it elsewhere by now: no link then.
            let fetched = at.phys_ip as u32 & !0xFFF;
            let phys = if paging {
                match cpu.tlb.lookup(page, cpu.cpl == 3) {
                    Some(phys) if phys & cpu.bus.a20_mask() != fetched => return,
                    Some(phys) => phys,
                    None => fetched,
                }
            } else {
                0
            };
            let guard = Guard {
                eip: at.eip,
                cs_base: cpu.seg_cache(Seg::CS).base,
                a20: cpu.bus.a20_mask(),
                paging: paging as u32,
                page,
                phys,
                mode: p.mode,
            };
            let Some(source) = self.blocks[p.from as usize].as_mut().filter(|b| b.serial == p.serial) else { return };
            // SAFETY: owned by the block, and not in use.
            unsafe { source.data.as_mut() }.guards[p.slot as usize] = guard;
            self.link(p.from, p.slot as usize, to);
            if p.slot as usize >= RETURN_LINK {
                // For the other returns there, and this one when its own
                // links lead elsewhere.
                let target = self.blocks[to as usize].as_mut().unwrap();
                // `retire` clears only the entry under the block's own EIP.
                debug_assert_eq!(target.key.eip, at.eip);
                target.returned_to = true;
                let i = Return::index(at.eip);
                self.returns[i] = Return::new(&guard, p.mode, target.code as usize);
            }
        }

        /// Point link `slot` of block `from` at block `to`. A link made
        /// again for another block (a return's, for every other place it
        /// returns to) leaves the backlinks of the one it led to: blocks
        /// that live long would otherwise gather millions of them.
        fn link(&mut self, from: u32, slot: usize, to: u32) {
            let to_code = self.blocks[to as usize].as_ref().unwrap().code;
            let source = self.blocks[from as usize].as_mut().unwrap();
            // SAFETY: owned by the block, and not in use.
            let data = unsafe { source.data.as_mut() };
            if data.links[slot] != to_code as usize {
                data.links[slot] = to_code as usize;
                patch_links(&mut self.mem, source.code, data, slot);
            }
            let old = source.targets[slot].replace(to);
            if old == Some(to) {
                return;
            }
            if let Some(old) = old {
                self.drop_backlink(old, from, slot);
            }
            self.blocks[to as usize].as_mut().unwrap().backlinks.push((from, slot as u8));
        }

        /// Take link `slot` of block `from` out of the backlinks of block
        /// `to`.
        fn drop_backlink(&mut self, to: u32, from: u32, slot: usize) {
            if let Some(block) = self.blocks[to as usize].as_mut()
                && let Some(i) = block.backlinks.iter().position(|&l| l == (from, slot as u8))
            {
                block.backlinks.swap_remove(i);
            }
        }

        /// Note the bytes of a block that were poked since it was
        /// translated, before it is dropped. If its bytes changed, however
        /// it found out, the code there now doesn't end where the block did
        /// (`Several::end`).
        fn note_pokes(&mut self, ram: &[u8], data: &BlockData) {
            let key = self.blocks[data.id as usize].as_ref().unwrap().key;
            if let Some(several) = self.any_top.get_mut(&key)
                && several.end.is_some()
                && !data.unchanged_from(ram, 0)
            {
                several.end = None;
            }
            let Some(poked) = data.poked(ram) else { return };
            let counts = self.pokes.entry(data.phys >> 12).or_insert_with(|| vec![0; 0x1000].into_boxed_slice());
            for i in poked {
                let n = &mut counts[(data.phys as usize & 0xFFF) + i];
                *n = n.saturating_add(1).min(WATCH_AFTER);
            }
        }

        /// Drop a block whose bytes changed, and the links to it. Its code's
        /// place goes to blocks translated later: code that rewrites
        /// itself all the time (a RET poked into an unrolled loop and put
        /// back, for every span of a floor) would otherwise fill the
        /// memory, and translating everything again after it is thrown
        /// away takes long enough to hold up a video frame.
        fn retire(&mut self, index: u32, stats: &mut DynStats) {
            let Some(block) = self.blocks[index as usize].take() else { return };
            self.mem.remove(block.code, block.len);
            self.mem.remove(block.cold, block.cold_len);
            stats.code_bytes = self.mem.used() as u64;
            for (slot, to) in block.targets.iter().enumerate() {
                if let Some(to) = *to {
                    self.drop_backlink(to, index, slot);
                }
            }
            for &(from, k) in &block.backlinks {
                if let Some(source) = self.blocks[from as usize].as_mut() {
                    // SAFETY: owned by the block, and not in use.
                    let data = unsafe { source.data.as_mut() };
                    if data.links[k as usize] == block.code as usize {
                        data.links[k as usize] = data.stubs[k as usize];
                        patch_links(&mut self.mem, source.code, data, k as usize);
                        source.targets[k as usize] = None;
                    }
                }
            }
            if block.returned_to {
                // The table keeps a place under its EIP's low bits, and
                // the block for it starts there: only that entry can lead
                // here.
                let i = Return::index(block.key.eip);
                if self.returns[i].code == block.code as usize {
                    self.returns[i] = Return::NONE;
                }
            }
            self.map.remove(&block.key);
            let page = block.key.phys >> 12;
            if let Some(starts) = self.starts.get_mut(&page) {
                if let Ok(at) = starts.list.binary_search(&(block.key.phys, index)) {
                    starts.list.remove(at);
                }
                if starts.list.is_empty() {
                    self.starts.remove(&page);
                }
            }
            let slot = block.key.index();
            if self.front[slot].index == index + 1 {
                self.front[slot] = Front::EMPTY;
            }
            self.free.push(index);
            stats.live_blocks -= 1;
        }

        pub fn run(
            &mut self,
            cpu: &mut Cpu,
            at: &At,
            single: bool,
            ahead: Option<Option<u32>>,
            stats: &mut DynStats,
        ) -> Run {
            if cpu.model != self.model || cpu.bus.ram().len() as u32 != self.ram_len {
                // The handlers were chosen for the other model, or the code
                // for another size of RAM.
                self.flush(stats);
                self.model = cpu.model;
                self.ram_len = cpu.bus.ram().len() as u32;
            }
            let mut mode = at.code32 as u32 | (single as u32) << 1 | (cpu.stack32() as u32) << 2 | env_bits(cpu);
            let key = Key { phys: at.phys_ip as u32, eip: at.eip, mode };
            let pending = self.pending.take();
            let Some((index, mut code)) = self.find(cpu, at, key, stats) else { return Run::Interpret };
            if let Some(p) = pending
                && !single
                && (p.eip, p.mode, p.flushes) == (at.eip, mode, stats.flushes)
            {
                self.link_guarded(p, index, cpu, at);
            }
            if let Some(head) = ahead {
                let block = self.blocks[index as usize].as_ref().unwrap();
                // SAFETY: owned by the block, which is live.
                let data = unsafe { block.data.as_ref() };
                if head.is_some_and(|head| head.wrapping_sub(data.eip) < data.len) {
                    return Run::Interpret;
                }
                // The head may be in any block after this one: this one is
                // entered past its check against the deadline, and none
                // after it runs. (With the deadline too near for it, it
                // stops itself.)
                if cpu.bus.clock.icount + data.count() as u64 <= cpu.bus.clock.deadline {
                    cpu.bus.clock.stop_here();
                    code = code.wrapping_add(block.fits);
                }
            }

            // A block that stops before its first instruction (the timer
            // deadline, the CS limit, changed bytes) leaves the instruction
            // at EIP to the interpreter if nothing ran before it, else to
            // the execution loop, which checks the deadline first.
            let start = cpu.bus.clock.icount;
            let mut retried = false;
            let profiling = cpu.bus.profile.is_some();
            self.ctx.ram = cpu.bus.ram().as_ptr();
            self.ctx.ram_len = cpu.bus.ram().len() as u64;
            let tlb = cpu.tlb.entries_ptr() as *const u8;
            self.ctx.tlb = [
                tlb,
                tlb.wrapping_add(crate::cpu::layout::TLB_SET * crate::cpu::layout::TLB_ENTRY_SIZE),
            ];
            self.ctx.page_gen = cpu.bus.page_gen.as_ptr();
            self.ctx.code_blocks = cpu.bus.code_blocks.as_ptr();
            // (A chain goes on through the execution loop only as the
            // segments are flat as when it started.)
            self.ctx.flat = mode & ENV_FLAT_ALL;
            self.ctx.mode = mode & !2;
            self.ctx.far_block = std::ptr::null();
            self.ctx.stack32 = mode & 4 != 0;
            vga_state(cpu, &mut self.ctx);
            card_state(cpu, &mut self.ctx);
            loop {
                stats.runs += 1;
                self.ctx.count_from(cpu, 0);
                self.ctx.ready = Default::default();
                // SAFETY: the code was generated for this trampoline, and
                // gets the CPU and context it expects.
                let ret = unsafe { (self.enter)(cpu, &mut *self.ctx, code) };
                if profiling {
                    // Back in Rust, still for the block that left.
                    crate::profile::set_zone_here(crate::profile::Zone::JitDispatch);
                }
                if std::mem::take(&mut self.ctx.vga_wrote) != 0 {
                    // The code wrote the VGA's planes itself.
                    cpu.bus.vga.mark_dirty_full();
                }
                // And a Banshee's or Voodoo3's memory.
                card_wrote(cpu, &mut self.ctx);
                let card = (
                    std::mem::take(&mut self.ctx.card_reads),
                    std::mem::take(&mut self.ctx.card_writes),
                );
                if let (true, Some(p)) = (card != (0, 0), cpu.bus.profile.as_deref()) {
                    // Counted as the bus counts those it makes.
                    p.mem_direct(card.0, card.1);
                }
                if let Some(payload) = self.ctx.panic.take() {
                    // Rust code the block called panicked (it went on with
                    // made-up values): nothing it did counts.
                    cpu.executed = self.ctx.executed(cpu);
                    return Run::Panic(payload);
                }
                let (kind, ix) = (ret as u32 & 0xFF, (ret as u32 >> 8 & 0xFF) as usize);
                // (A far transfer may have gone on in blocks of another
                // mode: the context has theirs.)
                mode = self.ctx.mode | mode & 2;
                stats.exits[kind as usize] += 1;
                stats.return_misses += (kind == EXIT_UNLINKED && ix == RETURN_MISS) as u64;
                // SAFETY: the block the code returned from (the one entered,
                // or one linked from it) is still alive: nothing retires
                // blocks while code runs.
                let data = unsafe { &*self.ctx.exit_data };
                if ret as u32 & EXIT_FLAGS != 0 {
                    cpu.set_flag_bits(crate::cpu::alu::ARITH, self.ctx.flags);
                }
                if matches!(
                    kind,
                    EXIT_FAULT | EXIT_GP0 | EXIT_DE | EXIT_SMC | EXIT_WATCHED | EXIT_AFTER | EXIT_FAR_ENV | EXIT_NEXT_PAGE
                ) {
                    // Instruction ix stopped the block: it counts as executed
                    // (the interpreter counts it before running it) but not in
                    // the instruction count, which this adds once it has dealt
                    // with it. One whose watched bytes changed didn't run.
                    // (The translated code's counts may be short of what it
                    // ran by the instructions of a block it jumped into:
                    // they wrap here.)
                    cpu.bus.clock.icount = cpu.bus.clock.icount.wrapping_add(data.lag[ix] as u64);
                    cpu.executed = self.ctx.executed(cpu) + !matches!(kind, EXIT_WATCHED | EXIT_NEXT_PAGE) as u64;
                } else {
                    cpu.executed = self.ctx.executed(cpu);
                }
                let exited = data.id;
                let none_ran = cpu.bus.clock.icount == start;
                // The CS base the block ran under: the one the code was
                // entered with, or that a far transfer in a block linked
                // after it went to; the old one for the block that ran the
                // far transfer.
                let cs_base = if std::ptr::eq(data, self.ctx.far_block) {
                    self.ctx.far_base
                } else {
                    cpu.seg_cache(Seg::CS).base
                };
                let page = Page { lin: cs_base.wrapping_add(data.eip) & !0xFFF, phys: data.phys as usize & !0xFFF };
                return match kind {
                    EXIT_NEXT => Run::Ran { page },
                    EXIT_ENV if data.in_page(cpu.eip()) && cs_base == cpu.seg_cache(Seg::CS).base => {
                        // The block for the next EIP, in the block's page,
                        // under the segments as they are now: what the
                        // execution loop would run next (nothing else it
                        // checks changed).
                        let target = cpu.eip();
                        let cs = cpu.seg_cache(Seg::CS);
                        let code32 = cs.attr & crate::cpu::ATTR_DB != 0;
                        let t_mode = code32 as u32 | mode & 2 | (cpu.stack32() as u32) << 2 | env_bits(cpu);
                        let t_at = At {
                            eip: target,
                            lin_ip: cs.base.wrapping_add(target),
                            cs_limit: cs.limit,
                            code32,
                            phys_ip: data.phys_in_page(target) as usize,
                            ..*at
                        };
                        let t_key = Key { phys: t_at.phys_ip as u32, eip: target, mode: t_mode };
                        let Some((_, t_code)) = self.find(cpu, &t_at, t_key, stats) else { return Run::Ran { page } };
                        // A load translates one block after another here: the
                        // execution loop takes the look that is due (`soundwatch`).
                        if cpu.bus.audio_feed.looks.wanted() {
                            return Run::Ran { page };
                        }
                        mode = t_mode;
                        self.ctx.flat = mode & ENV_FLAT_ALL;
                        self.ctx.mode = mode & !2;
                        self.ctx.stack32 = mode & 4 != 0;
                        code = t_code;
                        continue;
                    }
                    EXIT_ENV => Run::Ran { page },
                    EXIT_DEADLINE | EXIT_LIMIT => {
                        // (Its links don't set EIP on ARM64.)
                        cpu.set_eip(data.eip);
                        if kind == EXIT_DEADLINE && !cpu.bus.clock.stops() {
                            stats.deadline += 1;
                            self.stepping_to = Some(cpu.bus.clock.deadline);
                        }
                        // A block linked to from another page stopped before
                        // its first instruction: fetching it would have moved
                        // the interpreter's window to its page without side
                        // effects, as the link's guard found the page in the
                        // TLB (or paging off) just now.
                        if none_ran { Run::Interpret } else { Run::Ran { page } }
                    }
                    EXIT_STALE | EXIT_TOP => {
                        cpu.set_eip(data.eip);
                        if kind == EXIT_TOP {
                            let block = self.blocks[exited as usize].as_ref().unwrap();
                            let several = self.any_top.entry(block.key).or_default();
                            if data.fpu_top != Some(cpu.fpu_top as u8 & 7) {
                                several.tops = true;
                            } else {
                                let now = (cpu.fpu_control >> 8) as u8;
                                let before = data.fpu_rounding;
                                several.rounding = before
                                    .filter(|&r| super::uop::has_inline_sums(r))
                                    .or(Some(now));
                            }
                        } else {
                            stats.stale += 1;
                            let profile = cpu.bus.profile.as_mut();
                            if let Some(page) = profile.and_then(|p| p.code_page(data.phys)) {
                                page.stale += 1;
                            }
                            if data.worn() && data.unchanged_from(cpu.bus.ram(), 0) {
                                let block = self.blocks[exited as usize].as_ref().unwrap();
                                let several = self.any_top.entry(block.key).or_default();
                                (several.sums, several.end) = (true, Some(data.phys + data.len));
                            }
                        }
                        self.note_pokes(cpu.bus.ram(), data);
                        self.retire(exited, stats);
                        if !none_ran {
                            return Run::Ran { page };
                        }
                        if retried {
                            return Run::Interpret;
                        }
                        retried = true;
                        match self.translate(cpu, at, key, stats) {
                            Some(i) => {
                                code = self.blocks[i as usize].as_ref().unwrap().code;
                                continue;
                            }
                            None => Run::Interpret,
                        }
                    }
                    EXIT_UNLINKED if ix >= RETURN_LINK || !data.in_page(cpu.eip()) => {
                        // A block left for another page, or returned: the
                        // execution loop finds the block there, as its fetch
                        // may go through the page tables, and links it. A
                        // return to a new place takes a link not made yet,
                        // or else the one after the one it took last.
                        let block = self.blocks[exited as usize].as_mut().unwrap();
                        let slot = if ix == RETURN_MISS {
                            match (RETURN_LINK..LINKS).find(|&k| block.targets[k].is_none()) {
                                Some(k) => k,
                                None => {
                                    block.next_return = (block.next_return + 1) % (LINKS - RETURN_LINK) as u8;
                                    RETURN_LINK + block.next_return as usize
                                }
                            }
                        } else {
                            ix
                        };
                        self.pending = Some(Pending {
                            from: exited,
                            serial: block.serial,
                            slot: slot as u8,
                            eip: cpu.eip(),
                            mode,
                            flushes: stats.flushes,
                        });
                        Run::Ran { page }
                    }
                    EXIT_UNLINKED => {
                        // A block left for a known EIP in its page: link it to
                        // the block there and go on in that one. Nothing a
                        // block can change stops the next from being entered
                        // as the execution loop would (see `block`).
                        // (Under CS as it is now: a far transfer may have
                        // changed it.)
                        let target = cpu.eip();
                        let cs = cpu.seg_cache(Seg::CS);
                        let t_at = At {
                            eip: target,
                            lin_ip: cs.base.wrapping_add(target),
                            cs_limit: cs.limit,
                            code32: mode & 1 != 0,
                            phys_ip: data.phys_in_page(target) as usize,
                            ..*at
                        };
                        let t_key = Key { phys: t_at.phys_ip as u32, eip: target, mode };
                        let flushes = stats.flushes;
                        let Some((t, t_code)) = self.find(cpu, &t_at, t_key, stats) else { return Run::Ran { page } };
                        // (Translating it may have made room by throwing all
                        // blocks away, the one to link from with them.)
                        if stats.flushes == flushes {
                            self.link(exited, ix, t);
                        }
                        if cpu.bus.audio_feed.looks.wanted() {
                            return Run::Ran { page };
                        }
                        code = t_code;
                        continue;
                    }
                    EXIT_FAULT | EXIT_GP0 | EXIT_DE => {
                        cpu.set_eip(data.eips[ix]);
                        let fault = match kind {
                            EXIT_GP0 => Fault::gp(0),
                            EXIT_DE => Fault::DE,
                            _ => self.ctx.fault,
                        };
                        Run::Fault { fault, phys_ip: data.phys_of(ix), page }
                    }
                    EXIT_SMC => {
                        stats.smc += 1;
                        if let Some(page) = cpu.bus.profile.as_mut().and_then(|p| p.code_page(data.phys)) {
                            page.smc += 1;
                        }
                        // The instruction is done; the rest of the block
                        // changed under it.
                        cpu.bus.clock.icount += 1;
                        self.note_pokes(cpu.bus.ram(), data);
                        self.retire(exited, stats);
                        Run::Ran { page }
                    }
                    EXIT_AFTER => {
                        // The instruction is done (its handler set EIP).
                        cpu.bus.clock.icount += 1;
                        Run::Ran { page }
                    }
                    EXIT_FAR_ENV => {
                        // The far transfer is done: on in the block for the
                        // code and segments as they are now, where the
                        // execution loop would find it without a page walk.
                        cpu.bus.clock.icount += 1;
                        let Some(t_at) = Self::here(cpu) else { return Run::Ran { page } };
                        let t_mode = t_at.code32 as u32 | mode & 2 | (cpu.stack32() as u32) << 2 | env_bits(cpu);
                        let t_key = Key { phys: t_at.phys_ip as u32, eip: t_at.eip, mode: t_mode };
                        let Some((_, t_code)) = self.find(cpu, &t_at, t_key, stats) else { return Run::Ran { page } };
                        if cpu.bus.audio_feed.looks.wanted() {
                            return Run::Ran { page };
                        }
                        mode = t_mode;
                        self.ctx.flat = mode & ENV_FLAT_ALL;
                        self.ctx.mode = mode & !2;
                        self.ctx.stack32 = mode & 4 != 0;
                        self.ctx.far_block = std::ptr::null();
                        code = t_code;
                        continue;
                    }
                    EXIT_WATCHED | EXIT_NEXT_PAGE => {
                        // The interpreter runs whatever is there now (the
                        // block stays for when the bytes are back), or looks
                        // the pages up for the instruction itself.
                        if kind == EXIT_WATCHED {
                            stats.watched += 1;
                        }
                        cpu.set_eip(data.eips[ix]);
                        // One that runs on into the next page, which the TLB
                        // now maps elsewhere, is translated again for it.
                        if kind == EXIT_NEXT_PAGE && data.crosses(ix) && cpu.cr0 & CR0_PG != 0 {
                            let lin = cs_base.wrapping_add(data.eips[ix]);
                            let next = (lin | 0xFFF).wrapping_add(1) >> 12;
                            let user = cpu.cpl == 3;
                            if cpu.tlb.lookup(next, user).is_some_and(|p| p != data.next) {
                                self.retire(exited, stats);
                            }
                        }
                        if none_ran { Run::Interpret } else { Run::Ran { page } }
                    }
                    _ => unreachable!("exit code {:X}", ret),
                };
            }
        }

    /// The physical address of the page after the one of the instruction at
    /// `at`, where an instruction in its last 15 bytes may run on into it
    /// (`BlockData::crosses`), if that page is plain RAM (the interpreter's
    /// fetch reads the video memory and the ROM area through the bus, see
    /// `Bus::is_plain_ram`): the next page of RAM without paging, as the
    /// interpreter's fetch reads on there; with paging (and the A20 gate
    /// on, as the TLB's addresses don't have it), where the TLB or else the
    /// page tables map it. Its code checks that the TLB does as it runs:
    /// the page tables are only looked at.
    fn next_page(cpu: &Cpu, at: &At) -> Option<u32> {
        let next = if cpu.cr0 & CR0_PG == 0 {
            (at.phys_ip as u32 | 0xFFF).wrapping_add(1)
        } else if cpu.bus.a20() {
            let lin = (at.lin_ip | 0xFFF).wrapping_add(1);
            let user = cpu.cpl == 3;
            cpu.translated(lin, user).or_else(|| cpu.peek_translate(lin))?
        } else {
            return None;
        };
        (next != 0 && cpu.bus.is_plain_ram(next as usize, 0x1000)).then_some(next)
    }

    /// Where the instruction at CS:EIP is, as the execution loop would find
    /// it in a code window for its page (`exec::fetch_location`) and leave
    /// it to translated code, where that takes no page walk (the TLB has
    /// the page): None where the loop has to look. In the page's last 15
    /// bytes, where the loop's fetch also looks the next page up, only
    /// where the code generator checks the TLB for it (`TAIL`).
    fn here(cpu: &Cpu) -> Option<At> {
        const PAGE_TAIL: u32 = 15;
        let eip = cpu.eip();
        let cs = cpu.seg_cache(Seg::CS);
        let lin_ip = cs.base.wrapping_add(eip);
        let tail = lin_ip & 0xFFF >= 0x1000 - PAGE_TAIL;
        if eip as u64 + PAGE_TAIL as u64 - 1 > cs.limit as u64
            || lin_ip < 0x1000
            || tail && !backend::TAIL
        {
            return None;
        }
        let phys_ip = cpu.translated(lin_ip, cpu.cpl == 3)? as usize;
        let code32 = cs.attr & crate::cpu::ATTR_DB != 0;
        let translatable = (phys_ip & !0xFFF) + 0x1000 <= cpu.bus.ram().len()
            && phys_ip >> 12 != crate::mouse::CALLBACK_STUB >> 12
            && !cpu.in_shell_code()
            && !super::trap_for_interpreter(cpu, phys_ip, code32);
        translatable.then_some(At { eip, lin_ip, cs_limit: cs.limit, code32, phys_ip, cacheable: true, in_window: true })
    }
    }
}
