//! Blocks: which instructions from CS:EIP on make up a block, and what the
//! translated code and the execution loop need to know about them.
//!
//! A block holds exactly the instructions the interpreter would fetch
//! through its code window after the first one: all in one page, none
//! starting in the page's last 15 bytes or less than 15 bytes before the
//! CS limit (see `exec::CodeWindow`). Where the code generator checks the
//! next page as the interpreter's fetch looks it up, it may go on into
//! the last 15 bytes, its last instruction running on into the next page
//! (`BlockData::in_tail`, `BlockData::crosses`). It stops before an
//! instruction the interpreter must run itself (an invalid encoding,
//! which may be an emulator service trap, and HLT), and after one that
//! may change what the execution loop checks between instructions:
//! whether an interrupt can be delivered, the mode, CS, SS, the page
//! tables or CR0, I/O ports (and with them the timer deadline), or where
//! execution goes on. A trap into the built-in Windows is an instruction
//! of a 32-bit program's block (`win32_trap`), which stops after it only
//! where the function changed any of these (`helpers::win32_call`).

use iced_x86::{
    Decoder, DecoderError, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory,
    Mnemonic, OpAccess,
};

use crate::bus::GEN_SHIFT;
use crate::exec::{At, PageOffsets};
use crate::instructions::{Handler, handler};

/// Bytes of a page from the last place an instruction may start in the
/// code window on (`exec::PAGE_TAIL`).
const PAGE_TAIL: u32 = 15;

/// Links a block's exits can have: 0 and 1 to a known EIP (a jump's
/// target, a conditional one's next instruction), from `SIDE_LINK` on
/// those of the conditional jumps the block goes on after (`SIDE_EXITS`)
/// to their targets, and from `RETURN_LINK` on those of an exit to an EIP
/// it only knows as it runs (a return's, an indirect call's), to the last
/// places it went to.
pub const LINKS: usize = RETURN_LINK + RETURN_LINKS;
/// The first link of a conditional jump in the block to a place outside
/// it, and how many a block has: it ends at the jump after them. (One to
/// an instruction later in the block goes there, see `BlockData::target`.)
pub const SIDE_LINK: usize = 2;
pub const SIDE_EXITS: usize = 6;
/// The first link of a return or indirect call, and how many it has: a
/// function called from two places in turn returns to each, and more
/// rarely from more.
pub const RETURN_LINK: usize = SIDE_LINK + SIDE_EXITS;
pub const RETURN_LINKS: usize = 4;
/// The index a return or indirect call leaves with that goes to none of
/// the places its links lead to.
pub const RETURN_MISS: usize = LINKS;

/// A byte is watched once blocks have gone stale this often because it
/// changed, each time with their changed bytes in at most `POKES` runs of
/// at most `POKE_BYTES`: pokes of immediates or addresses. New code over
/// the old changes longer runs.
pub const WATCH_AFTER: u8 = 2;
pub const POKE_BYTES: usize = 4;
pub const POKES: usize = 16;

/// What a link to another page was made under. Translated code takes it
/// only while fetching its target would go the same way, as the
/// interpreter's instruction fetch would without the link: the same CS
/// base, A20 gate and paging, and with paging the same translation in the
/// TLB. Links within the block's page need none of this (see `block`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Guard {
    /// The target's EIP, which a return's link must see again.
    pub eip: u32,
    pub cs_base: u32,
    pub a20: u32,
    /// 1 with paging on; then the target's linear page number and the
    /// TLB's physical page for it.
    pub paging: u32,
    pub page: u32,
    pub phys: u32,
    /// The target's mode (`Key::mode`), which a return after a far
    /// transfer (`helpers::far_goes_on`) or a segment load must be in.
    pub mode: u32,
}

/// log2 of the places returns and indirect calls went to that the
/// engine keeps for all blocks (`Return`). The Sims 2's lot load keeps
/// about 21,000 blocks: with 1,024 entries twice as many of its returns
/// went through the execution loop as with 16,384 (#3292).
pub const RETURN_BITS: u32 = 14;

/// A place a return or indirect call went to, in a table for all blocks
/// indexed by its EIP's low bits: the x86-64 code of one whose own links
/// lead elsewhere (a function called from many places in turn) goes there
/// without the execution loop where its guard holds as a link's would,
/// in the same mode (`Key::mode`, which no block has where `mode` is
/// `u32::MAX`). The ARM64 code looks here before its own links, and a call
/// has the host fetch the entry its return will look at
/// (`a64::Gen::return_ahead`).
///
/// A place is on one of the host's cache lines. The table takes 512 KB,
/// which compete with the program for a small host's second-level cache,
/// so a look may wait for memory. It has what a link's guard has but for
/// the A20 gate and paging, which the mode covers.
#[repr(C, align(32))]
#[derive(Clone, Copy, Debug)]
pub struct Return {
    pub eip: u32,
    pub cs_base: u32,
    pub page: u32,
    pub phys: u32,
    pub mode: u32,
    pub code: usize,
}

const _: () = assert!(std::mem::size_of::<Return>() == 32);

impl Return {
    pub const NONE: Return = Return {
        eip: 0,
        cs_base: 0,
        page: 0,
        phys: 0,
        mode: u32::MAX,
        code: 0,
    };

    /// The place in the table for a return to `eip`, as the translated
    /// code's own look works it out.
    #[inline(always)]
    pub const fn index(eip: u32) -> usize {
        eip as usize & ((1 << RETURN_BITS) - 1)
    }

    /// The place `guard` is for, in mode `mode`, whose block has its code
    /// at `code`.
    pub fn new(guard: &Guard, mode: u32, code: usize) -> Return {
        let Guard { eip, cs_base, page, phys, .. } = *guard;
        Return { eip, cs_base, page, phys, mode, code }
    }
}

/// The change of the sum in a block's code (`BlockData::sum_at`) that makes
/// the code use `gen_sum` instead. Writing code makes the host fetch it
/// again, which costs more than the loads it saves where a program keeps
/// writing beside its code or into it.
pub const SUM_PATCHES: u32 = 8;

/// A block of guest code. The translated code reads `gen_sum` and passes
/// the block to the helpers, so it lives at a fixed address (boxed) for
/// as long as the code can run.
#[repr(C)]
pub struct BlockData {
    /// Sum of the code generations of the 64-byte chunks the block's bytes
    /// are in, when the bytes were last found unchanged.
    pub gen_sum: u32,
    /// First and last chunk.
    pub chunk_first: u32,
    pub chunk_last: u32,
    /// Physical address and length of the block's bytes in its page, and
    /// the EIP of its first instruction.
    pub phys: u32,
    pub len: u32,
    pub eip: u32,
    /// The block's index in the translator's table. (These first fields
    /// share a cache line, which the execution loop reads after a block.)
    pub id: u32,
    /// Where the block's last instruction runs on into the next page
    /// (`crosses`): the physical address of that page, how many of its
    /// first bytes the instruction has (after the `len` in its own page,
    /// in `bytes`), and the code generation of their chunk when they were
    /// last found unchanged. `next_len` is 0 for the other blocks.
    pub next: u32,
    pub next_len: u32,
    pub next_gen: u32,
    /// Where the block's code compares with a copy of `gen_sum` of its own,
    /// the address of the two instructions that have it (ARM64) or of the
    /// constant (x86-64), else 0. Whenever `gen_sum` changes, `note_gens`
    /// changes the copy too (`sum_patches` counts that), so the code never
    /// has an old sum. The `SUM_PATCHES`th time ARM64's two instructions
    /// are made to load `gen_sum`, through the data's address at `sum_lit`
    /// in the code, and they stay so. On x86-64 the block is translated
    /// again then, without the constant (`worn`).
    pub sum_at: usize,
    #[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
    pub sum_lit: usize,
    pub sum_patches: u32,
    /// The instructions, their EIPs and handlers, and whether each may
    /// write memory (and with it the block's own bytes).
    pub instrs: Box<[Instruction]>,
    pub eips: Box<[u32]>,
    pub handlers: Box<[Handler]>,
    pub writes: Box<[bool]>,
    /// The block's bytes as they were translated.
    pub bytes: Box<[u8]>,
    /// Offsets in `bytes` of the watched ones, in order: the instructions
    /// they are in check them before they run, and the block stays valid
    /// while only they change.
    pub watched: Box<[u16]>,
    /// Per instruction (empty if none), whether its watched bytes are all
    /// in its immediate, which its translated code reads from RAM rather
    /// than checks (see `translate::live_immediate`).
    pub live_imms: Box<[bool]>,
    /// The CS limit the block needs: the interpreter fetches every one of
    /// its instructions through the code window only if the limit is at
    /// least this.
    pub limit_need: u32,
    /// Where the block's linkable exits jump: the translated code of the
    /// block their EIP leads to, or else the exit's stub in `stubs`, which
    /// returns to the execution loop to have it linked; and for links to
    /// another page, what they were made under. The jumps are direct ones
    /// in the code (`sites`: the link, and the jump's offset in the
    /// code), which the engine points where `links` says.
    pub links: [usize; LINKS],
    pub stubs: [usize; LINKS],
    pub guards: [Guard; LINKS],
    pub sites: Box<[(u8, u32)]>,
    /// Per instruction, how many instructions the instruction count is
    /// behind while it runs: the translated code brings it up to date
    /// only before handlers and where the block ends.
    pub lag: Box<[u8]>,
    /// How many of the block's instructions are 16-bit code of a
    /// program's with 32-bit operands or addresses
    /// (`cpu::program_386_code`): its translation counts them in
    /// `Cpu::code386`, and so does `jit_revalidate`.
    pub sized386: u32,
    /// The FPU's stack top the block was translated for: with another one,
    /// its code leaves before it runs anything (`EXIT_TOP`), and the engine
    /// translates it for every stack top.
    pub fpu_top: Option<u8>,
    /// With `fpu_top`, the upper byte of the FPU's control word it was
    /// translated for, which it checks too.
    pub fpu_rounding: Option<u8>,
    /// The loop filling memory that the block is, if it is one, whose code
    /// asks for its iterations to be done at once (`fill::run`), unless
    /// `fill_off`: the runs in a row it found memory it doesn't write.
    pub fill: Option<super::fill::FillLoop>,
    pub fill_misses: u8,
    pub fill_off: u8,
}

impl BlockData {
    /// Decode a block from the instruction at `at`, which is in the code
    /// window, with at most `max` instructions, and `watch` the changes of
    /// its page's bytes (see `WATCH_AFTER`). With `tail`, the block may go
    /// on into the page's last 15 bytes (see `in_tail`), and with `next`,
    /// the physical address of the next page, all in `ram`, its last
    /// instruction may run on into that page (see `crosses`). The block
    /// goes on after the conditional jumps that `side` says its code takes,
    /// up to `SIDE_EXITS` of them that leave it, and stops before the
    /// instruction at the physical address `stop`, where another block
    /// starts, unless it is a loop that goes back to its first instruction.
    /// It always stops before an instruction at one of the page's offsets
    /// `never`, which its first isn't at.
    /// None if no block can start there: the interpreter runs that
    /// instruction itself. With `traps`, a block may hold the built-in
    /// Windows's traps (`win32_trap`). `decoded` counts the instructions
    /// decoded.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        at: &At,
        ram: &[u8],
        page_gen: &[u32],
        max: usize,
        watch: Option<&[u8]>,
        tail: bool,
        next: Option<u32>,
        stop: Option<u32>,
        traps: bool,
        never: &PageOffsets,
        side: impl Fn(&Instruction) -> bool,
        decoded: &mut u64,
    ) -> Option<BlockData> {
        let next = next.filter(|_| tail);
        let code = Decoded::new(at, ram, max, watch, tail, next, traps, &side);
        *decoded += code.instrs.len() as u64;
        if code.instrs.is_empty() {
            return None;
        }
        let mut n = code.within(code.instrs.len());
        // A loop's start that the block before the loop runs into is
        // inside that block, which ends where the next block starts.
        // Stopped there, the loop would leave its block every time round:
        // it keeps its whole code, as it would without the stop. A stop
        // at or after the block's end leaves it as it is: cut at a later
        // stop, the block would run on past a loop's start that ended it,
        // and hold that loop's code too. (The block stopped is the code
        // up to the stop, within the same limits, so one decoding serves
        // both.)
        if let Some(stop) = stop {
            let loops = |instr: &Instruction| {
                instr.flow_control() != FlowControl::Call && jump_target(instr) == Some(at.eip)
            };
            let page_phys = at.phys_ip as u32 & !0xFFF;
            if !code.instrs[..n].iter().any(loops)
                && let Some(at_stop) = (1..n).find(|&ix| page_phys + code.offs[ix] == stop)
            {
                n = code.within(at_stop);
            }
        }
        if let Some(at_stop) = (1..n).find(|&ix| never.has(code.offs[ix] as usize)) {
            n = code.within(at_stop);
        }
        Some(code.block(at, ram, page_gen, next, watch, n))
    }

    /// The id of the trap into the built-in Windows that instruction `ix`
    /// is (`win32_trap`).
    pub fn trap_id(&self, ix: usize) -> u32 {
        let at = self.offset(ix);
        crate::win32::trap_id([self.bytes[at + 2], self.bytes[at + 3], self.bytes[at + 4]])
    }

    /// Whether instruction `ix` starts in the page's last 15 bytes, where the
    /// interpreter's fetch looks at the next page too (with paging, its
    /// translation), in case the instruction runs on into it.
    pub fn in_tail(&self, ix: usize) -> bool {
        self.phys_of(ix) & 0xFFF >= 0x1000 - PAGE_TAIL as usize
    }

    /// Whether instruction `ix` runs on into the next page: the block's
    /// last, whose bytes there are at `next`. With paging, its code checks
    /// that the TLB maps the next page there as it did.
    pub fn crosses(&self, ix: usize) -> bool {
        self.next_len != 0 && ix + 1 == self.count()
    }

    /// Whether instruction `ix` runs on into the next page (`crosses`) and
    /// one before it in the block may have written to its bytes there.
    pub fn next_written(&self, ix: usize) -> bool {
        self.crosses(ix) && self.writes[..ix].contains(&true)
    }

    /// Per instruction, whether the code may leave the block before it
    /// (`EXIT_NEXT_PAGE`): in the page's last 15 bytes, with `paging`, or
    /// after a store that may have changed its bytes in the next page.
    pub fn next_page_exits(&self, paging: bool) -> Vec<bool> {
        (0..self.count())
            .map(|ix| self.in_tail(ix) && (paging || self.next_written(ix)))
            .collect()
    }

    /// Per instruction, whether the code may leave the block before it, for
    /// the interpreter to run whatever is there now: where its pages have to
    /// be looked up (`next_page_exits`, as `next_page` has them), and where
    /// its watched bytes are checked, as those that changed can be another
    /// instruction (a RET poked into an unrolled loop).
    pub fn exits_before(&self, next_page: &[bool]) -> Vec<bool> {
        (0..self.count())
            .map(|ix| {
                next_page[ix] || (!self.live_imm(ix) && self.watched_in(ix).next().is_some())
            })
            .collect()
    }

    /// Where conditional jump `ix` goes in the block, if it isn't its last
    /// instruction and its target is the start of a later one: the code
    /// jumps there, without the instructions in between.
    pub fn target(&self, ix: usize) -> Option<usize> {
        target_in(&self.instrs, &self.eips, ix)
    }

    /// Per instruction, whether a conditional jump in the block goes there
    /// (`target`).
    pub fn targets(&self) -> Vec<bool> {
        let mut to = vec![false; self.count()];
        for ix in 0..self.count() {
            if let Some(j) = self.target(ix) {
                to[j] = true;
            }
        }
        to
    }

    /// Instructions in the block.
    pub fn count(&self) -> usize {
        self.instrs.len()
    }

    /// The sum of the chunks' generations now, with that of the chunk of
    /// the bytes in the next page.
    pub fn gens_now(&self, page_gen: &[u32]) -> u32 {
        page_gen[self.chunk_first as usize..=self.chunk_last as usize]
            .iter()
            .fold(self.next_gen_now(page_gen), |sum, g| sum.wrapping_add(*g))
    }

    /// The generation of the chunk of the bytes in the next page now (0
    /// where there are none).
    fn next_gen_now(&self, page_gen: &[u32]) -> u32 {
        if self.next_len == 0 { 0 } else { page_gen[(self.next >> GEN_SHIFT) as usize] }
    }

    /// Whether the constant in the block's code (x86-64) has been changed
    /// as often as it is: at the next change the block is translated again,
    /// to compare with `gen_sum`.
    pub fn worn(&self) -> bool {
        cfg!(target_arch = "x86_64") && self.sum_at != 0 && self.sum_patches + 1 >= SUM_PATCHES
    }

    /// Note the generations now, the bytes being as translated. False if
    /// they changed and the block is `worn`: they aren't noted then, so the
    /// block's next run finds them changed again.
    pub fn note_gens(&mut self, page_gen: &[u32]) -> bool {
        let sum = self.gens_now(page_gen);
        if sum != self.gen_sum && self.worn() {
            return false;
        }
        self.next_gen = self.next_gen_now(page_gen);
        if sum == self.gen_sum {
            // Nothing was written: `jit_smc_check` also asks after a store
            // that took bus time near the timer deadline. The code's copy
            // stays as it is, and doesn't use up one of its changes.
            return true;
        }
        self.gen_sum = sum;
        #[cfg(target_arch = "x86_64")]
        if self.sum_at != 0 {
            self.sum_patches += 1;
            // SAFETY: the constant in the block's prologue, in code memory
            // that is `patchable`. A helper called from behind the prologue
            // is running.
            unsafe { super::x64::patch_sum(self.sum_at, self.gen_sum) };
        }
        #[cfg(target_arch = "aarch64")]
        if self.sum_at != 0 {
            self.sum_patches += 1;
            // SAFETY: the two instructions in the block's prologue, in code
            // memory that is `patchable`, and the data's address in the same
            // code. A helper called from behind the prologue is running.
            unsafe {
                if self.sum_patches < SUM_PATCHES {
                    super::a64::patch_sum(self.sum_at, self.gen_sum);
                } else {
                    super::a64::patch_sum_load(self.sum_at, self.sum_lit);
                    self.sum_at = 0;
                }
            }
        }
        true
    }

    /// Where instruction `ix` starts in the block's bytes.
    pub fn offset(&self, ix: usize) -> usize {
        self.eips[ix].wrapping_sub(self.eip) as usize
    }

    /// Physical address of instruction `ix`.
    pub fn phys_of(&self, ix: usize) -> usize {
        self.phys as usize + self.offset(ix)
    }

    /// Whether `eip` is in the block's page (linearly, which is also
    /// physically): translated code links an exit to a block there.
    pub fn in_page(&self, eip: u32) -> bool {
        let at = (self.phys & 0xFFF) as i64 + eip.wrapping_sub(self.eip) as i32 as i64;
        (0..0x1000).contains(&at)
    }

    /// The physical address of `eip`, in the block's page.
    pub fn phys_in_page(&self, eip: u32) -> u32 {
        self.phys.wrapping_add(eip.wrapping_sub(self.eip))
    }

    /// Whether the block's bytes from instruction `ix` on (all of them for
    /// 0) are still what was translated, but for the watched ones, which
    /// their instructions check.
    pub fn unchanged_from(&self, ram: &[u8], ix: usize) -> bool {
        if ix >= self.count() {
            return true;
        }
        let len = self.len as usize;
        if ram[self.next as usize..][..self.next_len as usize] != self.bytes[len..] {
            return false;
        }
        let now = &ram[self.phys as usize..][..len];
        let mut from = self.offset(ix);
        for &w in &self.watched {
            let w = w as usize;
            if w >= from {
                if now[from..w] != self.bytes[from..w] {
                    return false;
                }
                from = w + 1;
            }
        }
        now[from..] == self.bytes[from..len]
    }

    /// Whether the block's bytes are still what was translated, but for
    /// the watched ones: no write reached its chunks since they were last
    /// found so, or the bytes compare equal.
    pub fn current(&self, ram: &[u8], page_gen: &[u32]) -> bool {
        self.gens_now(page_gen) == self.gen_sum || self.unchanged_from(ram, 0)
    }

    /// Whether instruction `ix` reads its watched immediate from RAM.
    pub fn live_imm(&self, ix: usize) -> bool {
        self.live_imms.get(ix).copied().unwrap_or(false)
    }

    /// Offsets in `bytes` of the watched bytes of instruction `ix`.
    pub fn watched_in(&self, ix: usize) -> impl Iterator<Item = usize> + '_ {
        let range = self.offset(ix)..self.offset(ix) + self.instrs[ix].len();
        self.watched.iter().map(|&w| w as usize).filter(move |w| range.contains(w))
    }

    /// Offsets in `bytes` of the bytes in the block's page that changed
    /// since the block was translated, if they are pokes: in at most
    /// `POKES` runs of at most `POKE_BYTES` (SkyNET pokes two or three
    /// immediates into a block before running it, Riverworld the twelve
    /// factors of a transform). A run may skip bytes that stayed as they
    /// were, as the middle byte of a new immediate can, but never has more
    /// than `POKE_BYTES` changed in a row. A change to the bytes of the
    /// last instruction in the next page (`crosses`) counts as one to its
    /// first byte, which has a count of pokes: once that is watched,
    /// blocks stop before it.
    pub fn poked(&self, ram: &[u8]) -> Option<Vec<usize>> {
        let len = self.len as usize;
        let now = &ram[self.phys as usize..][..len];
        let mut changed = Vec::new();
        // The runs so far, where the last one starts, and the bytes
        // changed in a row up to here.
        let (mut runs, mut start, mut row) = (0, 0, 0);
        for (i, (a, b)) in now.iter().zip(&self.bytes[..len]).enumerate() {
            if a == b {
                row = 0;
                continue;
            }
            if runs == 0 || i >= start + POKE_BYTES {
                runs += 1;
                start = i;
            }
            row += 1;
            if row > POKE_BYTES || runs > POKES {
                return None;
            }
            changed.push(i);
        }
        if ram[self.next as usize..][..self.next_len as usize] != self.bytes[len..] {
            let first = self.offset(self.count() - 1);
            if !changed.contains(&first) {
                if runs == POKES {
                    return None;
                }
                changed.push(first);
            }
        }
        (!changed.is_empty()).then_some(changed)
    }
}

/// Whether the block ends after `instr`: it transfers control, or it may
/// change something the execution loop checks between instructions.
pub fn ends_block(instr: &Instruction) -> bool {
    use Mnemonic::*;
    // The block goes on after a call of the built-in Windows that changed
    // nothing the execution loop checks (`helpers::win32_call`).
    if win32_trap(instr) {
        return false;
    }
    if instr.flow_control() != FlowControl::Next {
        return true;
    }
    match instr.mnemonic() {
        // String port I/O: the devices, their interrupts and the timer
        // deadline. IN, OUT and STI stop the block after them only where
        // they change what the execution loop checks (see
        // `helpers::jit_fallback`).
        Insb | Insw | Insd | Outsb | Outsw | Outsd => true,
        // (POPF, and MOV, POP and LSS into SS, stop the block after them
        // only where they set IF with an interrupt waiting, set TF, or
        // change the stack's width, see `helpers::jit_fallback`.)
        // CR0 and the TLB, and the task register. (The descriptor tables
        // matter only to what reads them: segment loads, which do so as
        // they run, and interrupts and faults, which the execution loop
        // delivers after the block.)
        Mov if instr.op0_register().is_cr() || instr.op0_register().is_dr() || instr.op0_register().is_tr() => true,
        Lmsw | Clts | Invlpg | Ltr => true,
        // (SYSENTER and SYSEXIT, which change CS, SS and the privilege
        // level, stop it as a call and a return.)
        _ => false,
    }
}

/// Whether `instr`, of a block, is a trap into the built-in Windows
/// (`win32::trap`), whose bytes the processor has no instruction for: the
/// only ones without one that a block holds.
pub fn win32_trap(instr: &Instruction) -> bool {
    instr.is_invalid()
}

/// Whether `code`, the bytes up to the page's end, starts with a whole
/// trap into the built-in Windows.
pub fn is_win32_trap(code: &[u8]) -> bool {
    code.len() >= crate::win32::TRAP_LEN as usize && code[..2] == [0xFE, crate::win32::TRAP]
}

/// Whether the block can go on after `instr`, which ends it, if its code
/// leaves only where the jump is taken (`SIDE_EXITS`): a conditional jump.
/// (The engine checks that it translates it.)
pub fn side_exit(instr: &Instruction) -> bool {
    instr.flow_control() == FlowControl::ConditionalBranch
}

/// Where conditional jump `ix` of `instrs`, which start at `eips`, goes
/// among them, if it isn't the last and its target is the start of a
/// later one (`BlockData::target`).
fn target_in(instrs: &[Instruction], eips: &[u32], ix: usize) -> Option<usize> {
    if ix + 1 >= instrs.len() || !side_exit(&instrs[ix]) {
        return None;
    }
    let t = jump_target(&instrs[ix])?;
    (ix + 1..instrs.len()).find(|&j| eips[j] == t)
}

/// The instructions a block from `At` could hold, decoded once: where
/// each is and whether it writes memory. A block is the first of them,
/// as many as `within` leaves (`BlockData::build`).
struct Decoded {
    instrs: Vec<Instruction>,
    eips: Vec<u32>,
    /// Where each starts in the page.
    offs: Vec<u32>,
    writes: Vec<bool>,
}

impl Decoded {
    /// Decode from `at` as `BlockData::build` says, but for `stop`, the
    /// limits on backward jumps and `SIDE_EXITS` (`within`).
    #[allow(clippy::too_many_arguments)]
    fn new(
        at: &At,
        ram: &[u8],
        max: usize,
        watch: Option<&[u8]>,
        tail: bool,
        next: Option<u32>,
        traps: bool,
        side: &impl Fn(&Instruction) -> bool,
    ) -> Decoded {
        // Linear and physical addresses are the same within a page.
        let page_off = at.phys_ip as u32 & 0xFFF;
        let page_phys = at.phys_ip - page_off as usize;
        let page = &ram[page_phys..page_phys + 0x1000];
        let bitness = if at.code32 { 32 } else { 16 };
        let mut decoder = Decoder::new(bitness, page, DecoderOptions::NONE);
        let mut info = InstructionInfoFactory::new();
        let mut code = Decoded {
            instrs: Vec::new(),
            eips: Vec::new(),
            offs: Vec::new(),
            writes: Vec::new(),
        };
        let (mut off, mut eip, mut sides) = (page_off, at.eip, 0);
        let end = if tail { 0x1000 } else { 0x1000 - PAGE_TAIL };
        while off < end && eip as u64 + PAGE_TAIL as u64 - 1 <= at.cs_limit as u64 {
            decoder.set_position(off as usize).unwrap();
            decoder.set_ip(eip as u64);
            let mut instr = decoder.decode();
            let here = 0x1000 - off as usize;
            if let Some(next) = next
                && here < PAGE_TAIL as usize
                && decoder.last_error() == DecoderError::NoMoreBytes
            {
                // It runs on into the next page: its bytes from both.
                let mut buf = [0u8; 2 * PAGE_TAIL as usize];
                buf[..here].copy_from_slice(&page[off as usize..]);
                buf[here..][..PAGE_TAIL as usize]
                    .copy_from_slice(&ram[next as usize..][..PAGE_TAIL as usize]);
                let buf = &buf[..here + PAGE_TAIL as usize];
                instr = Decoder::with_ip(bitness, buf, eip as u64, DecoderOptions::NONE).decode();
            }
            if traps && is_win32_trap(&page[off as usize..]) {
                instr.set_len(crate::win32::TRAP_LEN as usize);
            } else if instr.is_invalid() || instr.mnemonic() == Mnemonic::Hlt {
                break;
            }
            let ends = ends_block(&instr);
            if let Some(watch) = watch
                && watch[off as usize..(off as usize + instr.len()).min(0x1000)]
                    .iter()
                    .any(|&n| n >= WATCH_AFTER)
            {
                // A RET poked over an instruction ends the blocks translated
                // while it is there: the block stops before it instead, and
                // the interpreter runs whichever is there. So does one that
                // runs on into the next page, which has no watched bytes.
                if (ends && watch[off as usize] >= WATCH_AFTER) || instr.len() > here {
                    break;
                }
            }
            code.writes.push(!ends && writes_memory(&mut info, &instr));
            code.instrs.push(instr);
            code.eips.push(eip);
            code.offs.push(off);
            off += instr.len() as u32;
            eip = eip.wrapping_add(instr.len() as u32);
            // (A loop's end ends it.)
            let forward = jump_target(&instr).is_some_and(|t| t > eip);
            let goes_on =
                ends && forward && sides < SIDE_EXITS && side_exit(&instr) && side(&instr);
            if goes_on && !jump_target(&instr).is_some_and(|t| t - eip < 0x1000) {
                sides += 1;
            }
            if (ends && !goes_on) || code.instrs.len() >= max {
                break;
            }
        }
        code
    }

    /// How many of the first `n` instructions a block holds. Jumps
    /// forward in the page may stay in the block; where too many leave it
    /// after all, it ends at the first that is one too many (which may
    /// make more of those before it leave). A loop's start starts a block
    /// of its own: the block stops before it.
    fn within(&self, n: usize) -> usize {
        let mut n = n;
        loop {
            let (instrs, eips) = (&self.instrs[..n], &self.eips[..n]);
            let back = (0..n).filter_map(|ix| {
                let t = jump_target(&instrs[ix])?;
                (1..=ix).find(|&j| eips[j] == t)
            });
            if let Some(head) = back.min() {
                n = head;
                continue;
            }
            let mut outside = (0..n - 1)
                .filter(|&ix| side_exit(&instrs[ix]) && target_in(instrs, eips, ix).is_none());
            let Some(first_extra) = outside.nth(SIDE_EXITS) else {
                return n;
            };
            n = first_extra + 1;
        }
    }

    /// The block of the first `n` instructions.
    fn block(
        &self,
        at: &At,
        ram: &[u8],
        page_gen: &[u32],
        next: Option<u32>,
        watch: Option<&[u8]>,
        n: usize,
    ) -> BlockData {
        let page_off = at.phys_ip as u32 & 0xFFF;
        let instrs = &self.instrs[..n];
        let off = self.offs[n - 1] + instrs[n - 1].len() as u32;
        // The bytes of its instructions that are watched, from the block's
        // start.
        let watched = watch.map_or(Vec::new(), |watch| {
            (page_off as usize..off.min(0x1000) as usize)
                .filter(|&i| watch[i] >= WATCH_AFTER)
                .map(|i| (i - page_off as usize) as u16)
                .collect()
        });
        let phys = at.phys_ip as u32;
        let len = off.min(0x1000) - page_off;
        let (next, next_len) = (next.unwrap_or(0), off.saturating_sub(0x1000));
        let (chunk_first, chunk_last) = (phys >> GEN_SHIFT, (phys + len - 1) >> GEN_SHIFT);
        let mut data = BlockData {
            gen_sum: 0,
            chunk_first,
            chunk_last,
            phys,
            len,
            eip: at.eip,
            handlers: instrs.iter().map(handler).collect(),
            // (The code window has checked this doesn't overflow.)
            limit_need: self.eips[n - 1] + PAGE_TAIL - 1,
            links: [0; LINKS],
            stubs: [0; LINKS],
            guards: [Guard::default(); LINKS],
            sites: Box::new([]),
            id: 0,
            next,
            next_len,
            next_gen: 0,
            sum_at: 0,
            sum_lit: 0,
            sum_patches: 0,
            lag: Box::new([]),
            instrs: instrs.into(),
            eips: self.eips[..n].into(),
            writes: self.writes[..n].into(),
            bytes: [
                &ram[phys as usize..][..len as usize],
                &ram[next as usize..][..next_len as usize],
            ]
            .concat()
            .into(),
            watched: watched.into_boxed_slice(),
            live_imms: Box::new([]),
            sized386: 0,
            fpu_top: None,
            fpu_rounding: None,
            fill: None,
            fill_misses: 0,
            fill_off: 0,
        };
        data.note_gens(page_gen);
        data
    }
}

/// The target of a near jump, as its code has it.
fn jump_target(instr: &Instruction) -> Option<u32> {
    match instr.op0_kind() {
        iced_x86::OpKind::NearBranch16 => Some(instr.near_branch16() as u32),
        iced_x86::OpKind::NearBranch32 => Some(instr.near_branch32()),
        _ => None,
    }
}

/// The segment register `instr` loads without ending the block, if any:
/// MOV, POP, LDS, LES, LFS, LGS and LSS. (Far transfers end the block.)
pub fn loaded_segment(instr: &Instruction) -> Option<crate::cpu::Seg> {
    use crate::cpu::Seg;
    match instr.mnemonic() {
        Mnemonic::Mov | Mnemonic::Pop if instr.op0_kind() == iced_x86::OpKind::Register => {
            Seg::from_register(instr.op0_register())
        }
        Mnemonic::Lss => Some(Seg::SS),
        Mnemonic::Lds => Some(Seg::DS),
        Mnemonic::Les => Some(Seg::ES),
        Mnemonic::Lfs => Some(Seg::FS),
        Mnemonic::Lgs => Some(Seg::GS),
        _ => None,
    }
}

/// Whether `instr` is a far transfer that its handler runs: a far CALL or
/// JMP, RETF, INT or IRET. In real mode and virtual-8086 mode the block
/// goes on through the links a return takes after it (see
/// `helpers::jit_fallback`).
pub fn far_transfer(instr: &Instruction) -> bool {
    use Mnemonic::*;
    match instr.mnemonic() {
        Retf | Int | Int3 | Into | Iret | Iretd => true,
        Call => instr.is_call_far() || instr.is_call_far_indirect(),
        Jmp => instr.is_jmp_far() || instr.is_jmp_far_indirect(),
        _ => false,
    }
}

/// Whether `instr` may leave an interrupt shadow (STI, a load of SS): the
/// instruction after it ends that.
pub fn shadows(instr: &Instruction) -> bool {
    instr.mnemonic() == Mnemonic::Sti || loaded_segment(instr) == Some(crate::cpu::Seg::SS)
}

/// Whether `instr` is IN or OUT, which may change the devices, their
/// interrupts, the timer deadline, the A20 gate and the reset line.
pub fn port_io(instr: &Instruction) -> bool {
    matches!(instr.mnemonic(), Mnemonic::In | Mnemonic::Out)
}

/// Whether `instr` is a REP string instruction, whose time grows with its
/// count (`instructions::string`).
pub fn repeated_string(instr: &Instruction) -> bool {
    instr.is_string_instruction() && (instr.has_rep_prefix() || instr.has_repne_prefix())
}

/// Whether `instr` may write memory.
fn writes_memory(info: &mut InstructionInfoFactory, instr: &Instruction) -> bool {
    info.info(instr).used_memory().iter().any(|m| {
        matches!(m.access(), OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite)
    })
}
