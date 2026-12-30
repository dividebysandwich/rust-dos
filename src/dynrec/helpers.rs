//! What translated code calls and reads besides the CPU: the context the
//! execution loop enters it with, and the Rust functions it calls.

use std::any::Any;
use std::mem::offset_of;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::block::{BlockData, Guard, LINKS, RETURN_LINK, RETURN_MISS, Return};
use crate::cpu::{Access, Cpu, Fault, MemRef, Seg};
use crate::bus::lfb::{LfbDirect, NOTES};
use crate::voodoo::banshee::direct::Direct;

/// How translated code returned to the execution loop: the low byte of
/// its return value. The rest is the index of the instruction it concerns.
pub const EXIT_FAULT: u32 = 1;
/// The instruction wrote over the block's later instructions.
pub const EXIT_SMC: u32 = 2;
pub const EXIT_PANIC: u32 = 3;
/// The block ran to its end.
pub const EXIT_NEXT: u32 = 4;
/// The block doesn't fit before the timer deadline; nothing ran.
pub const EXIT_DEADLINE: u32 = 5;
/// The block's bytes changed; nothing ran.
pub const EXIT_STALE: u32 = 6;
/// An instruction raised #GP(0) (a near jump past the CS limit).
pub const EXIT_GP0: u32 = 7;
/// The block needs a larger CS limit to be fetched through the code
/// window; nothing ran.
pub const EXIT_LIMIT: u32 = 8;
/// The block left for a known EIP in its page through a link that isn't
/// set yet (the index is the link's).
pub const EXIT_UNLINKED: u32 = 9;
/// An instruction raised #DE (a division by 0, or a quotient that
/// doesn't fit).
pub const EXIT_DE: u32 = 10;
/// A watched byte of the instruction differs from what was translated:
/// the instruction didn't run (see `block::WATCH_AFTER`).
pub const EXIT_WATCHED: u32 = 11;
/// The instruction ran and changed what the execution loop checks
/// between instructions (see `block::ends_block`): the block stops after
/// it.
pub const EXIT_AFTER: u32 = 12;
/// The instruction starts in the page's last 15 bytes, and with paging the
/// TLB doesn't hold its page or the next one, which the interpreter's
/// fetch looks up (and may walk the page tables for), or has its page
/// elsewhere now, or an instruction that runs on into the next page finds
/// that mapped elsewhere or its bytes there written to: the instruction
/// didn't run (see `BlockData::in_tail`, `BlockData::crosses`).
pub const EXIT_NEXT_PAGE: u32 = 13;
/// Done, EIP set, but the block loaded a segment register that is no
/// longer flat or plain as the blocks it links to were translated for
/// (`check_flat`): the engine goes on in the block for the segments as
/// they are.
pub const EXIT_ENV: u32 = 14;
/// Like EXIT_AFTER, after a far transfer in protected mode to code at the
/// same privilege level in the same task whose size, stack width or
/// segments differ from what the blocks linked to were translated for
/// (`far_goes_on`): the engine goes on in the block for them where it can
/// find it without the execution loop's fetch.
pub const EXIT_FAR_ENV: u32 = 15;
/// The FPU's stack top, or its precision and rounding, aren't those the
/// block was translated for (`BlockData::fpu_top`, `fpu_rounding`):
/// nothing ran.
pub const EXIT_TOP: u32 = 16;
/// The guest's arithmetic flags are in the context's `flags`, not yet in
/// the CPU: with the exits before a block's first instruction and those of
/// its links always, with those of an instruction that stops the block
/// where they were in the register there.
pub const EXIT_FLAGS: u32 = 1 << 16;
/// How far from the timer deadline the instruction count may be after a
/// store the bus charged time for (video memory's, `bus::video_bus`)
/// before the code asks `jit_smc_check` whether the rest of the block
/// still fits: a block's most instructions.
pub const NEAR_DEADLINE: u64 = super::MAX_BLOCK as u64;

/// What `Gen::check_values` found wrong (`value_differs`).
pub const DIFFERS: u32 = 0;
pub const NOT_A_SINGLE: u32 = 1;
pub const NOT_STALE: u32 = 2;
/// Of physical register `i`, and of the stack top and the tags.
pub const NOT_MMX: u32 = 3;
/// Of all registers: a double isn't there, and `Cpu::fpu_late` is false.
pub const NO_DOUBLE: u32 = 4;

/// A memory operand handle at or above this is `SLOW + slot`: the operand
/// isn't plain RAM in one page, and loads and stores go through
/// `jit_read` and `jit_write` with the operand checked in `refs[slot]`.
/// Below it, a handle is the operand's physical address in RAM.
pub const SLOW: u32 = 0xFFFF_FF00;
/// `jit_memref`'s result for a fault.
pub const MEMREF_FAULT: u64 = u64::MAX;
/// The groups of memory operands (`group::Plan`) that can be open at one
/// place of a block.
pub const GROUPS: usize = 6;

/// The context translated code runs in. Its first fields are read by the
/// code, which keeps a pointer to it in a register.
#[repr(C)]
pub struct JitCtx {
    /// `jit_fallback`.
    pub fallback: usize,
    /// Where translated code jumps to return to the execution loop.
    pub exit: usize,
    /// The trampoline's routines that the slow paths of memory operands
    /// call, and on x86-64 those of stores into the block's later bytes
    /// (`Thunk` in `x64.rs` and `a64.rs`, which has fewer): early in the
    /// context, where x86-64's code reaches them with a byte's
    /// displacement.
    pub thunks: [usize; THUNKS],
    /// Set where a store hit the running block's later bytes, or took bus
    /// time near the timer deadline (`NEAR_DEADLINE`) (x86-64): within a
    /// byte's displacement too, for the check after each store.
    pub smc: u8,
    /// `jit_revalidate`.
    pub revalidate: usize,
    /// RAM and its code generations.
    pub ram: *const u8,
    pub page_gen: *const u32,
    /// `Bus::code_blocks`.
    pub code_blocks: *const u8,
    /// The stack's width the running blocks were translated for.
    pub stack32: bool,
    /// The `ENV_FLAT_ALL` bits now: the running blocks were translated for
    /// them, and a segment load in a block changes them (see
    /// `block::loaded_segment`).
    pub flat: u32,
    /// The mode the running blocks were translated for (`Key::mode` but
    /// for its bit for blocks of one instruction), which a far transfer
    /// must leave as it was for the code to go on after it; and the last
    /// block that ran one, with the CS base it ran under (blocks run under
    /// the CS they are entered with).
    pub mode: u32,
    pub far_block: *const BlockData,
    pub far_base: u32,
    /// Values kept for `Uop::Spill`.
    pub scratch: [u32; 2],
    /// Where `Uop::VFloat` puts the host's MXCSR as it runs the operation,
    /// and the host's own without its exception flags, which the way in
    /// saves (x86-64).
    pub mxcsr: [u32; 2],
    /// The block the code returned from.
    pub exit_data: *mut BlockData,
    /// `Cpu::executed` less the counts that weren't charged for bus time
    /// (`counted`): translated code only keeps the instruction count, and
    /// the two differ by as much until a handler runs (`JitCtx::executed`).
    pub uncounted: u64,
    /// `jit_direct`, and what it knows of the machine.
    pub direct: usize,
    pub ready: crate::win32::opengl32::direct::Ready,
    /// `jit_memref`, `jit_read` and `jit_write`.
    pub memref: usize,
    pub read: usize,
    pub write: usize,
    /// `jit_load_seg` and `jit_port`.
    pub load_seg: usize,
    pub port: usize,
    /// `jit_far_ret` and `jit_far_call`.
    pub far_ret: usize,
    pub far_call: usize,
    /// `jit_lar` and `jit_tsc`.
    pub lar: usize,
    pub tsc: usize,
    /// A far CALL's target and its code segment's descriptor, between
    /// `jit_far_call`'s checks and its load of CS.
    pub far_target: (u16, u32, u64),
    /// Where `jit_port` asks for the block to stop after the instruction:
    /// EXIT_AFTER, or EXIT_SMC where a device wrote its later bytes.
    pub after: u8,
    /// Bytes of RAM.
    pub ram_len: u64,
    /// The TLB's entries: the supervisor's set and the user's.
    pub tlb: [*const u8; 2],
    /// The engine's places returns went to (`Return`), which `jit_return`
    /// writes too.
    pub returns: *mut Return,
    /// The bytes of the running block after the instruction that stores,
    /// as physical addresses `lo..hi`, for `jit_write`.
    pub smc_lo: u32,
    pub smc_hi: u32,
    /// The fault an instruction raised, for EXIT_FAULT.
    pub fault: Fault,
    /// The register the code keeps the guest's arithmetic flags in, as it
    /// left (for EXIT_FLAGS).
    pub flags: u32,
    /// A panic in Rust called from translated code, to resume in the
    /// execution loop.
    pub panic: Option<Box<dyn Any + Send>>,
    /// Memory operands checked by `jit_memref` that aren't plain RAM.
    pub refs: [MemRef; 4],
    /// PF (04h or 0) of every byte value, for hosts without a parity flag.
    pub parity: [u8; 256],
    /// The guest's SF, ZF, CF and OF of an addition ([0]) or subtraction
    /// ([1]) by the NZCV flags AArch64's ADDS or SUBS left (bits 3-0):
    /// a subtraction's carry is set where nothing was borrowed.
    pub szco: [[u16; 16]; 2],
    /// `jit_fpu_reg_op`, `jit_fpu_addsub_value`, `jit_fpu_to_int` and
    /// `jit_fpu_div_zero`; the trampoline's own exact 80-bit sum
    /// (AArch64's `fpu_addsub`); and `jit_fpu_to_int64`.
    pub fpu: [usize; 6],
    /// `jit_dev_read`, `jit_dev_write` and `jit_dev_write_run` (x86-64).
    pub dev: [usize; 3],
    /// `jit_fetch`.
    pub fetch: usize,
    /// `jit_return`, for ARM64 code.
    pub returned: usize,
    /// Per group of memory operands (x86-64, `group::Plan`), whether the
    /// TLB holds the page its first operand looked up, and what that
    /// adds to a linear address.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    pub marks: [u8; 8],
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    pub deltas: [u32; GROUPS],
    /// `jit_smc_check`.
    pub smc_check: usize,
    /// `jit_lazy_flags`, and the operation it works the flags out from (see
    /// `flags::Plan::record`): its kind and size (`kind | size << 8`), and
    /// its operands. With the exit code a way out keeps there while it
    /// calls it.
    pub lazy_fn: usize,
    pub lazy: [u32; 3],
    pub lazy_code: u32,
    /// Where ARM64's `operand_routine` keeps its return address.
    pub link: u64,
    /// `jit_fill`.
    pub fill: usize,
    /// Calls of the functions above, for the statistics.
    pub calls: super::Calls,
    /// Whether writes to the VGA's graphics window are plain ones into its
    /// planes (`Bus::plain_planes`, see `vga_state`): then the code writes
    /// them itself, into each plane in `vga_planes` (those the map mask
    /// leaves out are `vga_sink`), and notes it in `vga_wrote` for the
    /// execution loop to mark the picture changed.
    pub vga_ok: u8,
    pub vga_wrote: u8,
    pub vga_planes: [*mut u8; 4],
    pub vga_sink: Box<[u8]>,
    /// A display card's memory where the code reads and writes it by
    /// itself (`card_state`, x86-64): a Banshee's or Voodoo3's through
    /// BAR1, or the VESA linear frame buffer. The host's address of its
    /// first byte, its physical address, and how many bytes from there
    /// an operand of up to 4 bytes may start at (0: none). `card_pages`
    /// has a byte for every 4 KB of it (`card_map`, `PAGE_READ` and on)
    /// that says what the code may do there. The code notes a write in
    /// `card_wrote`, for the execution loop to mark a Banshee's picture
    /// changed, and counts its reads and writes for a profile.
    pub card_base: *mut u8,
    pub card_lo: u32,
    pub card_len: u32,
    pub card_pages: *const u8,
    pub card_wrote: u8,
    pub card_reads: u64,
    pub card_writes: u64,
    /// For a write into a page with `PAGE_COUNT`: a ToadForce's counts
    /// of the writes to each page, the generation and the first page's
    /// (null without its host renderer), and the surfaces ahead on the
    /// host whose written bytes the code notes (`PAGE_NOTE_SHIFT`).
    pub card_generation: *mut u64,
    pub card_counts: *mut u64,
    pub card_notes: [NoteSlot; NOTES],
    /// The offset in the card's memory that `cycles=auto` counts the
    /// picture's bytes from (`Activity::video_write`'s offsets): 0 for the
    /// VESA frame buffer, whose offsets are video memory's, the desktop's
    /// first byte for a Banshee's, whose are the desktop's.
    pub card_origin: u32,
    /// Whether a write the bus makes into the frame buffer can let the
    /// code write it, wherever it is (`card_state` after it): commands
    /// are queued.
    card_retry: bool,
    card_map: Vec<u8>,
    /// What `card_map` was made for.
    card_key: Option<CardKey>,
    /// The count of changes (`voodoo::watch`) when `card_key` was made
    /// from a Banshee's answer, which stays while the count does. None
    /// while `card_key` is another.
    banshee_epoch: Option<u64>,
}

/// What `card_state` found: a Banshee's or Voodoo3's memory
/// (`Bus::banshee_direct`) or the VESA frame buffer (`Bus::lfb_direct`).
/// There is one, in the `JitCtx`, which `card_state` compares with what
/// it finds each time: boxing the frame buffer's, which names up to
/// `lfb::AHEAD` surfaces, would allocate on each call instead.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardKey {
    Banshee(u32, Direct),
    Lfb(LfbDirect),
}

/// A surface ahead on a ToadForce's host renderer, as the code notes the
/// bytes it writes into it (`toadforce::gpu::Note`): its first byte in
/// video memory, its length, its `Written` bits (one for each byte from
/// its first), and the flag that says it has any.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NoteSlot {
    pub start: u32,
    pub len: u32,
    pub bits: *mut u64,
    pub any: *mut bool,
    _pad: u64,
}

const NO_SLOT: NoteSlot = NoteSlot {
    start: 0,
    len: 0,
    bits: std::ptr::null_mut(),
    any: std::ptr::null_mut(),
    _pad: 0,
};

/// What a byte of `JitCtx::card_pages` allows on its page: the code
/// writes the bytes itself, it reads them itself, and with `PAGE_COUNT`
/// a write also counts as the VESA frame buffer's and a Banshee's
/// desktop's writes count (bytes for `cycles=auto` within a burst, a
/// ToadForce's page counts), with `PAGE_SHOWN` as bytes of the picture
/// `cycles=auto` knows. Bits 4 to 6 hold the number (from 1) of the
/// `card_notes` slot whose surface a write's bytes go into, noted there.
/// `PAGE_RETRY`: a write through the bus there can let the code write
/// the page (`card_state` after it), or in a Banshee's memory a read or
/// write can let it read or write it (`card_granted`).
pub const PAGE_WRITE: u8 = 1;
pub const PAGE_READ: u8 = 2;
pub const PAGE_COUNT: u8 = 4;
pub const PAGE_SHOWN: u8 = 8;
pub const PAGE_NOTE_SHIFT: u8 = 4;
pub const PAGE_RETRY: u8 = 0x80;
// The code counts a write in the ToadForce's count of the 4 KB page its
// byte of `card_pages` is for (`x64::card_count`, `gpu::Pages::wrote`).
const _: () = assert!(crate::toadforce::gpu::PAGE == 0x1000);
// A slot's number fits in bits 4 to 6.
const _: () = assert!(NOTES < 8);

/// Find out where the code may read and write a display card's memory
/// by itself, for its loads and stores that aren't of plain RAM
/// (`JitCtx::card_len`): where translated code is entered, and after
/// anything in it that may change the card, what it has queued or the
/// picture shown (writes to devices and ports and reads of ports, by the
/// code or by handlers). A Banshee's or Voodoo3's memory comes first
/// (`Bus::banshee_direct`), then the VESA frame buffer
/// (`Bus::lfb_direct`). The code counts a write into a Banshee's desktop
/// shown for `cycles=auto` itself on the desktop's whole pages
/// (`Direct::shown`), as it does the frame buffer's. The pages a write
/// does more for than the code does stay the bus's: a Banshee's command
/// rings (`Direct::kept`), the desktop's partial pages and, while it says
/// so page by page, the pages whose reads or writes it hasn't said are
/// only the bytes (`Direct::grants`), the frame buffer's picture shown
/// (`LfbDirect::shown`) and the partial pages of the one `cycles=auto`
/// counts, and pages where a ToadForce's host has newer pixels the code
/// can't note.
///
/// The answer for a Banshee or Voodoo3 stays as it was while nothing it
/// depends on changed: that is, while the count of changes to the fields
/// `Bus::banshee_direct` reads stays the same (`voodoo::watch`). It is
/// asked about a million times a second in Quake II, and the fields lie
/// far apart in the card's and the bus's state, so reading them each
/// time took 6 % of the emulator's thread. A debug build asks each time
/// and checks the kept answer.
pub fn card_state(cpu: &mut Cpu, ctx: &mut JitCtx) {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    let epoch = crate::voodoo::watch::epoch();
    if ctx.banshee_epoch == Some(epoch) {
        debug_assert_eq!(
            ctx.card_key,
            cpu.bus.banshee_direct().map(|(bar1, direct)| CardKey::Banshee(bar1, direct)),
            "a field banshee_direct reads changed without moving the count (voodoo::watch)"
        );
        return;
    }
    let banshee = cpu.bus.banshee_direct();
    // The answer is kept only while it is a Banshee's: otherwise the
    // frame buffer's, which the count doesn't cover, is asked for.
    ctx.banshee_epoch = banshee.is_some().then_some(epoch);
    let key = match banshee {
        Some((bar1, direct)) => Some(CardKey::Banshee(bar1, direct)),
        None => cpu.bus.lfb_direct().map(CardKey::Lfb),
    };
    if key == ctx.card_key {
        // Commands queued or run since leave the answer as it was, but
        // not whether a write through the bus may change it.
        if key.is_none() {
            ctx.card_retry = cpu.bus.toadforce_queued();
        }
        return;
    }
    // What the code wrote under the old answer, as the execution loop
    // takes it after the code.
    card_wrote(cpu, ctx);
    ctx.card_key = key;
    match key {
        None => {
            ctx.card_len = 0;
            // A write runs the queued commands, after which the code
            // may write the frame buffer itself.
            ctx.card_retry = cpu.bus.toadforce_queued();
        }
        Some(CardKey::Banshee(bar1, direct)) => {
            ctx.card_base = direct.base;
            ctx.card_lo = bar1;
            ctx.card_generation = std::ptr::null_mut();
            ctx.card_counts = std::ptr::null_mut();
            ctx.card_notes = [NO_SLOT; NOTES];
            ctx.card_origin = direct.shown.0;
            make_card_map(ctx, direct.len, 0, &direct.kept);
            counted_pages(&mut ctx.card_map, direct.shown, DESKTOP);
            ctx.card_retry = false;
            if direct.grants.is_some() {
                // Only the pages the card says, and the others may become
                // so after an access through the bus (`card_granted`).
                let map = &mut ctx.card_map;
                cpu.bus.banshee_grants(|grants| {
                    for (flags, grant) in map.iter_mut().zip(grants.chain(std::iter::repeat(0))) {
                        *flags = granted(*flags, grant);
                    }
                });
            }
        }
        Some(CardKey::Lfb(direct)) => {
            ctx.card_base = direct.base;
            ctx.card_lo = direct.lo;
            ctx.card_generation = direct.generation;
            ctx.card_counts = direct.counts;
            ctx.card_origin = 0;
            make_card_map(ctx, direct.len, PAGE_COUNT, &[direct.shown]);
            ctx.card_retry = false;
            // The bytes `cycles=auto` counts as the picture's: on its
            // whole pages the code counts them too, the others are the
            // bus's.
            counted_pages(&mut ctx.card_map, direct.counted, PAGE_SHOWN);
            ctx.card_notes = [NO_SLOT; NOTES];
            // The surfaces with a slot, and the others without.
            let noted = direct.ahead.min(NOTES);
            let slotted = direct.notes[..noted].iter().map(|n| (n.start, n.end, Some(n)));
            let rest = direct.rest[..direct.ahead - noted].iter().map(|&(s, e)| (s, e, None));
            for (i, (start, end, note)) in slotted.chain(rest).enumerate() {
                if let Some(note) = note {
                    ctx.card_notes[i] = NoteSlot {
                        start,
                        len: end.saturating_sub(start),
                        bits: note.bits,
                        any: note.any,
                        _pad: 0,
                    };
                }
                let Some((first, last)) = page_span(start, end, ctx.card_map.len()) else {
                    continue;
                };
                for page in &mut ctx.card_map[first..=last] {
                    // The bus answers reads with the host's pixels. A
                    // write is noted where one surface with a slot has
                    // the page and its bits are there.
                    *page &= !PAGE_READ;
                    match note {
                        // Without a slot, the bus notes its bytes.
                        None => *page &= !PAGE_WRITE,
                        // The bus's first write there makes them.
                        Some(n) if n.bits.is_null() => *page = *page & !PAGE_WRITE | PAGE_RETRY,
                        Some(_) if *page >> PAGE_NOTE_SHIFT & 7 != 0 => *page &= !PAGE_WRITE,
                        Some(_) => *page |= (i as u8 + 1) << PAGE_NOTE_SHIFT,
                    }
                }
            }
        }
    }
}

/// What a page whose byte of `card_map` would be `flags` with every page
/// of a Banshee's memory the code's allows with `grant` from the card
/// (`Voodoo::banshee_grant`): `PAGE_RETRY` where it allows less.
fn granted(flags: u8, grant: u8) -> u8 {
    use crate::voodoo::tracker::{DIRECT_READ, DIRECT_WRITE};
    let mut allowed = 0;
    if grant & DIRECT_READ != 0 {
        allowed |= PAGE_READ;
    }
    if grant & DIRECT_WRITE != 0 {
        allowed |= PAGE_WRITE;
    }
    let denied = flags & (PAGE_READ | PAGE_WRITE) & !allowed;
    if denied != 0 {
        flags & !denied | PAGE_RETRY
    } else {
        flags
    }
}

/// A read or write through the bus of the page with physical address
/// `phys` in a Banshee's memory, which the card lets the code use page by
/// page (`Direct::grants`): what the card allows there now. A page it
/// allows nothing more on stays as it is, and a page that lost something
/// makes the whole map again.
fn card_granted(cpu: &mut Cpu, ctx: &mut JitCtx, phys: u32) {
    if card_page(ctx, phys) & PAGE_RETRY == 0 {
        return;
    }
    let Some(CardKey::Banshee(bar1, direct)) = ctx.card_key else {
        return;
    };
    let at = phys.wrapping_sub(bar1);
    let Some((grant, generation)) = cpu.bus.banshee_grant(at) else {
        return;
    };
    if direct.grants != Some(generation) {
        card_state(cpu, ctx);
        return;
    }
    let page = at as usize >> 12;
    // The page as the map has it with every page allowed.
    let whole = (page as u64 + 1) << 12 <= direct.len as u64;
    let kept = direct.kept.iter().any(|&(start, end)| {
        page_span(start, end, ctx.card_map.len()).is_some_and(|(a, b)| (a..=b).contains(&page))
    });
    let flags = PAGE_READ | if whole && !kept { PAGE_WRITE } else { 0 };
    let flags = counted_page(flags, page, direct.shown, ctx.card_map.len(), DESKTOP);
    if let Some(f) = ctx.card_map.get_mut(page) {
        *f = granted(flags, grant);
    }
}

/// What a write into a Banshee's desktop shown (`Direct::shown`) counts
/// as on the desktop's whole pages: bytes for `cycles=auto` and the
/// picture's (`counted_page`).
const DESKTOP: u8 = PAGE_COUNT | PAGE_SHOWN;

/// What page `page` of a map of `pages` allows with `flags`, given the
/// bytes (start, end) whose writes count as the picture's for
/// `cycles=auto`: a Banshee's desktop shown, or the part of the VESA
/// frame buffer `LfbDirect::counted` names. On their whole pages a write
/// counts with `add` (`PAGE_SHOWN` and on), which the code does itself
/// (`x64::card_count`); their partial pages are the bus's to write, which
/// counts only the bytes in them. Other pages keep `flags`.
fn counted_page(flags: u8, page: usize, (start, end): (u32, u32), pages: usize, add: u8) -> u8 {
    let Some((first, last)) = page_span(start, end, pages) else {
        return flags;
    };
    if !(first..=last).contains(&page) {
        return flags;
    }
    let at = (page as u64) << 12;
    if at >= start as u64 && at + 0x1000 <= end as u64 {
        flags | add
    } else {
        flags & !PAGE_WRITE
    }
}

/// `counted_page` for every page of `map`.
fn counted_pages(map: &mut [u8], counted: (u32, u32), add: u8) {
    let pages = map.len();
    for (page, flags) in map.iter_mut().enumerate() {
        *flags = counted_page(*flags, page, counted, pages, add);
    }
}

/// The byte of `card_map` for physical address `phys`: 0 outside it.
fn card_page(ctx: &JitCtx, phys: u32) -> u8 {
    if ctx.card_len == 0 {
        return 0;
    }
    let page = phys.wrapping_sub(ctx.card_lo) as usize >> 12;
    ctx.card_map.get(page).copied().unwrap_or(0)
}

/// The pages of `card_map` that the bytes `start` to before `end` are
/// in, first and last, of `pages` pages.
fn page_span(start: u32, end: u32, pages: usize) -> Option<(usize, usize)> {
    if start >= end || pages == 0 {
        return None;
    }
    let last = ((end as usize - 1) >> 12).min(pages - 1);
    Some(((start as usize >> 12).min(last), last))
}

/// Make `card_map` for `len` bytes of memory: every page readable, the
/// whole pages writable, `extra` on all of them, and the `kept` ranges
/// left to the bus to write.
fn make_card_map(ctx: &mut JitCtx, len: u32, extra: u8, kept: &[(u32, u32)]) {
    // An operand of 4 bytes that starts below this ends in the memory.
    ctx.card_len = len.saturating_sub(3);
    let map = &mut ctx.card_map;
    map.clear();
    map.resize((len as usize).div_ceil(0x1000), PAGE_READ | extra);
    let whole = len as usize >> 12;
    for page in &mut map[..whole] {
        *page |= PAGE_WRITE;
    }
    for &(start, end) in kept {
        if let Some((first, last)) = page_span(start, end, map.len()) {
            for page in &mut map[first..=last] {
                *page &= !PAGE_WRITE;
            }
        }
    }
    ctx.card_pages = map.as_ptr();
}

/// The execution loop's part of `card_state` after a run of translated
/// code: a Banshee's memory it wrote by itself means its picture
/// changed. (Writes into the VESA frame buffer's picture are the bus's.)
pub fn card_wrote(cpu: &mut Cpu, ctx: &mut JitCtx) {
    let banshee = matches!(ctx.card_key, Some(CardKey::Banshee(..)));
    if std::mem::take(&mut ctx.card_wrote) != 0 && banshee {
        cpu.bus.banshee_wrote_directly();
    }
}

/// Find out whether writes to the VGA's graphics window are plain ones
/// into its planes, for the code (`JitCtx::vga_ok`): where translated code
/// is entered, and after anything in it that may change the VGA's
/// registers (port writes, translated or by handlers, and writes to
/// devices).
pub fn vga_state(cpu: &mut Cpu, ctx: &mut JitCtx) {
    match cpu.bus.plain_planes() {
        Some((planes, base, plane_size)) => {
            let sink = ctx.vga_sink.as_mut_ptr();
            for (p, at) in ctx.vga_planes.iter_mut().enumerate() {
                // SAFETY: plane p is in the planes' memory.
                *at = if planes >> p & 1 != 0 { unsafe { base.add(p * plane_size) } } else { sink };
            }
            ctx.vga_ok = 1;
        }
        None => ctx.vga_ok = 0,
    }
}

pub const CTX_FALLBACK: i32 = offset_of!(JitCtx, fallback) as i32;
pub const CTX_DIRECT: i32 = offset_of!(JitCtx, direct) as i32;

/// Where the context has the function that runs instruction `ix` of the
/// block `data`, which isn't translated, and what it takes for it.
pub fn fallback_of(data: &BlockData, ix: usize) -> (i32, u32) {
    if super::block::win32_trap(&data.instrs[ix]) {
        let id = data.trap_id(ix);
        if crate::win32::opengl32::direct::does(id) {
            return (CTX_DIRECT, id << 8 | ix as u32);
        }
    }
    (CTX_FALLBACK, ix as u32)
}
pub const CTX_VGA_OK: i32 = offset_of!(JitCtx, vga_ok) as i32;
pub const CTX_FAR_BLOCK: i32 = offset_of!(JitCtx, far_block) as i32;
pub const CTX_FAR_BASE: i32 = offset_of!(JitCtx, far_base) as i32;
pub const CTX_SCRATCH: i32 = offset_of!(JitCtx, scratch) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_MXCSR: i32 = offset_of!(JitCtx, mxcsr) as i32;
pub const CTX_VGA_WROTE: i32 = offset_of!(JitCtx, vga_wrote) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_BASE: i32 = offset_of!(JitCtx, card_base) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_LO: i32 = offset_of!(JitCtx, card_lo) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_LEN: i32 = offset_of!(JitCtx, card_len) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_PAGES: i32 = offset_of!(JitCtx, card_pages) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_WROTE: i32 = offset_of!(JitCtx, card_wrote) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_READS: i32 = offset_of!(JitCtx, card_reads) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_WRITES: i32 = offset_of!(JitCtx, card_writes) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_GENERATION: i32 = offset_of!(JitCtx, card_generation) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_COUNTS: i32 = offset_of!(JitCtx, card_counts) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_NOTES: i32 = offset_of!(JitCtx, card_notes) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_CARD_ORIGIN: i32 = offset_of!(JitCtx, card_origin) as i32;
pub const CTX_VGA_PLANES: i32 = offset_of!(JitCtx, vga_planes) as i32;
pub const CTX_REVALIDATE: i32 = offset_of!(JitCtx, revalidate) as i32;
pub const CTX_EXIT: i32 = offset_of!(JitCtx, exit) as i32;
pub const CTX_THUNKS: i32 = offset_of!(JitCtx, thunks) as i32;
/// The number of `JitCtx::thunks`.
pub const THUNKS: usize = 13;
const _: () = assert!(CTX_THUNKS + 8 * THUNKS as i32 <= 128 && CTX_SMC < 128);
const _: () = assert!(CTX_SMC_HI == CTX_SMC_LO + 4);
// The code finds a slot at 32 times its number (`x64::store_thunk`).
const _: () = assert!(std::mem::size_of::<NoteSlot>() == 32);
pub const CTX_RAM: i32 = offset_of!(JitCtx, ram) as i32;
pub const CTX_PAGE_GEN: i32 = offset_of!(JitCtx, page_gen) as i32;
pub const CTX_CODE_BLOCKS: i32 = offset_of!(JitCtx, code_blocks) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_SMC: i32 = offset_of!(JitCtx, smc) as i32;
pub const CTX_FLAT: i32 = offset_of!(JitCtx, flat) as i32;
pub const CTX_EXIT_DATA: i32 = offset_of!(JitCtx, exit_data) as i32;
pub const CTX_MEMREF: i32 = offset_of!(JitCtx, memref) as i32;
pub const CTX_READ: i32 = offset_of!(JitCtx, read) as i32;
pub const CTX_WRITE: i32 = offset_of!(JitCtx, write) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_LOAD_SEG: i32 = offset_of!(JitCtx, load_seg) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_PORT: i32 = offset_of!(JitCtx, port) as i32;
pub const CTX_FAR_RET: i32 = offset_of!(JitCtx, far_ret) as i32;
pub const CTX_FAR_CALL: i32 = offset_of!(JitCtx, far_call) as i32;
pub const CTX_LAR: i32 = offset_of!(JitCtx, lar) as i32;
pub const CTX_TSC: i32 = offset_of!(JitCtx, tsc) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_AFTER: i32 = offset_of!(JitCtx, after) as i32;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub const CTX_TLB: i32 = offset_of!(JitCtx, tlb) as i32;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub const CTX_PARITY: i32 = offset_of!(JitCtx, parity) as i32;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub const CTX_SZCO: i32 = offset_of!(JitCtx, szco) as i32;
pub const CTX_SMC_LO: i32 = offset_of!(JitCtx, smc_lo) as i32;
pub const CTX_LAZY_FN: i32 = offset_of!(JitCtx, lazy_fn) as i32;
pub const CTX_LAZY: i32 = offset_of!(JitCtx, lazy) as i32;
pub const CTX_LAZY_CODE: i32 = offset_of!(JitCtx, lazy_code) as i32;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub const CTX_LINK: i32 = offset_of!(JitCtx, link) as i32;
pub const CTX_SMC_HI: i32 = offset_of!(JitCtx, smc_hi) as i32;
pub const CTX_FLAGS: i32 = offset_of!(JitCtx, flags) as i32;
pub const CTX_FPU: i32 = offset_of!(JitCtx, fpu) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_DEV: i32 = offset_of!(JitCtx, dev) as i32;
pub const CTX_FETCH: i32 = offset_of!(JitCtx, fetch) as i32;
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
pub const CTX_RETURN: i32 = offset_of!(JitCtx, returned) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_MARKS: i32 = offset_of!(JitCtx, marks) as i32;
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const CTX_DELTAS: i32 = offset_of!(JitCtx, deltas) as i32;
const _: () = assert!(GROUPS <= 8);
pub const CTX_SMC_CHECK: i32 = offset_of!(JitCtx, smc_check) as i32;
/// On x86-64, a memory operand handle with this bit set is the physical
/// address (its low dword) of an operand within one page that isn't plain
/// RAM (video memory, a frame buffer, a card's registers): loads and
/// stores go through `jit_dev_read` and `jit_dev_write`.
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const DEV_BIT: u8 = 32;
pub const DATA_GEN_SUM: i32 = offset_of!(BlockData, gen_sum) as i32;
pub const DATA_NEXT_GEN: i32 = offset_of!(BlockData, next_gen) as i32;
pub const DATA_LINKS: i32 = offset_of!(BlockData, links) as i32;
pub const DATA_STUBS: i32 = offset_of!(BlockData, stubs) as i32;
pub const DATA_GUARDS: i32 = offset_of!(BlockData, guards) as i32;
pub const GUARD_SIZE: i32 = std::mem::size_of::<Guard>() as i32;
#[cfg(target_arch = "x86_64")]
pub const GUARD_EIP: i32 = offset_of!(Guard, eip) as i32;
pub const GUARD_CS_BASE: i32 = offset_of!(Guard, cs_base) as i32;
pub const GUARD_PAGE: i32 = offset_of!(Guard, page) as i32;
pub const GUARD_PHYS: i32 = offset_of!(Guard, phys) as i32;
#[cfg(target_arch = "x86_64")]
pub const GUARD_MODE: i32 = offset_of!(Guard, mode) as i32;
pub const CTX_FILL: i32 = offset_of!(JitCtx, fill) as i32;
pub const DATA_FILL_SKIP: i32 = offset_of!(BlockData, fill_skip) as i32;
pub const CTX_MODE: i32 = offset_of!(JitCtx, mode) as i32;
pub const CTX_RETURNS: i32 = offset_of!(JitCtx, returns) as i32;
pub const RETURN_SHIFT: i32 = std::mem::size_of::<Return>().trailing_zeros() as i32;
pub const RETURN_EIP: i32 = offset_of!(Return, eip) as i32;
pub const RETURN_CS_BASE: i32 = offset_of!(Return, cs_base) as i32;
pub const RETURN_PAGE: i32 = offset_of!(Return, page) as i32;
pub const RETURN_PHYS: i32 = offset_of!(Return, phys) as i32;
pub const RETURN_MODE: i32 = offset_of!(Return, mode) as i32;
pub const RETURN_CODE: i32 = offset_of!(Return, code) as i32;
/// (The code shifts an entry's index by `RETURN_SHIFT`.)
const _: () = assert!(std::mem::size_of::<Return>() == 1 << RETURN_SHIFT);

impl JitCtx {
    /// The groups of memory operands look their pages up again: for each
    /// function that may walk the page tables and return into the block,
    /// as the walk may have pushed their pages out of the TLB.
    #[inline(always)]
    fn forget_pages(&mut self) {
        self.marks = [0; 8];
    }

    pub fn new(exit: usize) -> Self {
        JitCtx {
            fallback: jit_fallback as *const () as usize,
            direct: jit_direct as *const () as usize,
            ready: Default::default(),
            revalidate: jit_revalidate as *const () as usize,
            exit,
            thunks: [0; THUNKS],
            ram: std::ptr::null(),
            page_gen: std::ptr::null(),
            code_blocks: std::ptr::null(),
            smc: 0,
            flat: 0,
            mode: 0,
            far_block: std::ptr::null(),
            far_base: 0,
            scratch: [0; 2],
            mxcsr: [0, crate::instructions::sse::float::MXCSR_DEFAULT],
            stack32: false,
            exit_data: std::ptr::null_mut(),
            uncounted: 0,
            memref: jit_memref as *const () as usize,
            read: jit_read as *const () as usize,
            write: jit_write as *const () as usize,
            load_seg: jit_load_seg as *const () as usize,
            port: jit_port as *const () as usize,
            far_ret: jit_far_ret as *const () as usize,
            far_call: jit_far_call as *const () as usize,
            lar: jit_lar as *const () as usize,
            tsc: jit_tsc as *const () as usize,
            far_target: (0, 0, 0),
            after: 0,
            ram_len: 0,
            tlb: [std::ptr::null(); 2],
            returns: std::ptr::null_mut(),
            smc_lo: 0,
            smc_hi: 0,
            fault: Fault::UD,
            flags: 0,
            panic: None,
            refs: [MemRef { lin: 0, phys: 0, phys2: 0, size: 1 }; 4],
            parity: std::array::from_fn(|b| if (b as u8).count_ones().is_multiple_of(2) { 0x04 } else { 0 }),
            szco: std::array::from_fn(|sub| {
                std::array::from_fn(|nzcv| {
                    let bit = |k: usize, flag: u16| if nzcv >> k & 1 != 0 { flag } else { 0 };
                    let carry = (nzcv >> 1 & 1 != 0) != (sub == 1);
                    bit(3, 0x80) | bit(2, 0x40) | bit(0, 0x800) | carry as u16
                })
            }),
            fpu: [
                jit_fpu_reg_op as *const () as usize,
                jit_fpu_addsub_value as *const () as usize,
                jit_fpu_to_int as *const () as usize,
                jit_fpu_div_zero as *const () as usize,
                0,
                jit_fpu_to_int64 as *const () as usize,
            ],
            dev: [
                jit_dev_read as *const () as usize,
                jit_dev_write as *const () as usize,
                jit_dev_write_run as *const () as usize,
            ],
            fetch: jit_fetch as *const () as usize,
            returned: jit_return as *const () as usize,
            marks: [0; 8],
            deltas: [0; GROUPS],
            smc_check: jit_smc_check as *const () as usize,
            lazy_fn: jit_lazy_flags as *const () as usize,
            lazy: [0; 3],
            lazy_code: 0,
            link: 0,
            fill: jit_fill as *const () as usize,
            calls: super::Calls { fallback: vec![0; iced_x86::Mnemonic::values().len()], ..super::Calls::default() },
            vga_ok: 0,
            vga_wrote: 0,
            vga_planes: [std::ptr::null_mut(); 4],
            // The window and a dword past its end.
            vga_sink: vec![0; 0x10004].into_boxed_slice(),
            card_base: std::ptr::null_mut(),
            card_lo: 0,
            card_len: 0,
            card_pages: std::ptr::null(),
            card_wrote: 0,
            card_reads: 0,
            card_writes: 0,
            card_generation: std::ptr::null_mut(),
            card_counts: std::ptr::null_mut(),
            card_notes: [NO_SLOT; NOTES],
            card_origin: 0,
            card_retry: false,
            card_map: Vec::new(),
            card_key: None,
            banshee_epoch: None,
        }
    }
}

/// The instruction counts that weren't charged for bus time: translated
/// code adds one for each instruction, but for the charges of video memory
/// and ports, which `Clock::stalled` has too.
fn counted(cpu: &Cpu) -> u64 {
    cpu.bus.clock.icount.wrapping_sub(cpu.bus.clock.stalled)
}

impl JitCtx {
    /// Translated code runs from here on, with `Cpu::executed` right but
    /// for the `ahead` instructions that the instruction count has already
    /// (those before the one that runs, in its block).
    pub fn count_from(&mut self, cpu: &Cpu, ahead: usize) {
        self.uncounted = cpu.executed.wrapping_add(ahead as u64).wrapping_sub(counted(cpu));
    }

    /// The instructions executed (`Cpu::executed`), as many as the
    /// instruction count has.
    pub fn executed(&self, cpu: &Cpu) -> u64 {
        self.uncounted.wrapping_add(counted(cpu))
    }
}

/// The calling convention between translated code and Rust: System V on
/// every x86-64 host, Windows included, so the code generator has one.
#[cfg(target_arch = "x86_64")]
macro_rules! jit_fn {
    ($(#[$m:meta])* fn $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty $body:block) => {
        $(#[$m])* pub extern "sysv64" fn $name($($arg: $ty),*) -> $ret $body
    };
}
#[cfg(not(target_arch = "x86_64"))]
macro_rules! jit_fn {
    ($(#[$m:meta])* fn $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty $body:block) => {
        $(#[$m])* pub extern "C" fn $name($($arg: $ty),*) -> $ret $body
    };
}

jit_fn! {
    /// `Gen::check_values`: before the instruction at `eip`, `what` is
    /// wrong for ST(`i`), whose host register holds `host` (`NOT_MMX`: for
    /// MM`i`). The panic goes on where the code returns to Rust, as a
    /// handler's does.
    fn value_differs(ctx: *mut JitCtx, eip: u32, i: u32, what: u32, host: u64, cpu: u64) -> () {
        // SAFETY: as in `jit_fallback`.
        let ctx = unsafe { &mut *ctx };
        if ctx.panic.is_some() {
            return;
        }
        ctx.panic = catch_unwind(|| {
            let what = match what {
                DIFFERS => format!("is {cpu:016X}, its host register {host:016X}"),
                NOT_A_SINGLE => format!("is marked as a single's value, but holds {host:016X}"),
                NOT_MMX => {
                    panic!("MMX: before {eip:08X}, MM{i}, tags, top or `fpu_late` aren't as known")
                }
                NO_DOUBLE => panic!("MMX: before {eip:08X}, a register lacks its double"),
                _ => "is known to be a double, but has 80 bits of its own".to_string(),
            };
            panic!("x87 values: before {eip:08X}, ST({i}) {what}")
        })
        .err();
    }
}

jit_fn! {
    /// `Gen::fpu_guard`: make the doubles MMX instructions left out.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    fn make_doubles(cpu: *mut Cpu) -> () {
        // SAFETY: as in `jit_fallback`. (Nothing in it panics.)
        unsafe { &mut *cpu }.fpu_make_doubles();
    }
}

jit_fn! {
    /// `Gen::check_doubles`: whether every FPU register has its double, or
    /// `Cpu::fpu_late` says that some may not.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    fn doubles_hold(cpu: *mut Cpu) -> u32 {
        // SAFETY: as in `jit_fallback`. (Nothing in it panics.)
        unsafe { &*cpu }.fpu_doubles_hold() as u32
    }
}

jit_fn! {
    /// Run instruction `ix` of a block through its interpreter handler, as
    /// the interpreter's `execute_at` does: EIP on the next instruction
    /// while it runs, and back on this one with ESP as it was if it faults
    /// (the execution loop sets EIP). Returns 0 to go on, or EXIT_FAULT,
    /// EXIT_SMC if it wrote over the rest of the block, EXIT_AFTER if it
    /// changed what the execution loop checks, or EXIT_PANIC.
    fn jit_fallback(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData, ix: u32) -> u32 {
        // SAFETY: translated code passes the CPU and context the execution
        // loop entered it with, and its own block, which outlive the call.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &mut *data) };
        let ix = ix as usize;
        if super::block::win32_trap(&data.instrs[ix]) {
            return win32_call(cpu, ctx, data, ix);
        }
        ctx.forget_pages();
        let _profile = crate::profile::zone(crate::profile::Zone::JitFallback);
        let instr = &data.instrs[ix];
        let handler = data.handlers[ix];
        ctx.calls.fallback[instr.mnemonic() as usize] += 1;
        let start_esp = cpu.esp();
        cpu.set_eip(data.eips[ix].wrapping_add(instr.len() as u32));
        let port = super::block::port_io(instr);
        // Port I/O and long string instructions take time of their own.
        let timed = port || super::block::repeated_string(instr);
        let sti = instr.mnemonic() == iced_x86::Mnemonic::Sti;
        let popf = matches!(instr.mnemonic(), iced_x86::Mnemonic::Popf | iced_x86::Mnemonic::Popfd);
        let seg_load = super::block::loaded_segment(instr);
        // (What a far transfer may change, for `far_goes_on`.)
        let far = super::block::far_transfer(instr).then(|| (cpu.pm(), cpu.tr.selector, cpu.cpl));
        let cs_base = cpu.seg_cache(Seg::CS).base;
        // A device may write RAM (by DMA) as well.
        let writes = data.writes[ix] || port;
        let before = if writes { data.gens_now(&cpu.bus.page_gen) } else { 0 };
        let time = (cpu.bus.clock.deadline, cpu.bus.a20_mask());
        let stalled = cpu.bus.clock.stalled;
        // The handler may let time pass, or look how many instructions ran:
        // those before the block, as its code always had them.
        cpu.executed = ctx.executed(cpu).wrapping_sub(ix as u64);
        let result = catch_unwind(AssertUnwindSafe(|| handler(cpu, instr)));
        ctx.count_from(cpu, ix);
        match result {
            Ok(Ok(())) => {
                // Only port writes change the VGA's registers, and writes
                // to memory (where a card mirrors them).
                if writes || matches!(instr.mnemonic(), iced_x86::Mnemonic::Outsb | iced_x86::Mnemonic::Outsw | iced_x86::Mnemonic::Outsd) {
                    vga_state(cpu, ctx);
                    card_state(cpu, ctx);
                }
                if writes && data.gens_now(&cpu.bus.page_gen) != before {
                    let code = written(cpu, &mut ctx.calls, data, ix);
                    if code != 0 {
                        return code;
                    }
                }
                // So does an access to video memory (`bus::video_bus`).
                let timed = timed || cpu.bus.clock.stalled != stalled;
                if timed && loop_would_act(cpu, time, (data.count() - ix) as u64) {
                    return EXIT_AFTER;
                }
                if let Some(seg) = seg_load {
                    // The rest of the block checks the segment's accesses as
                    // it does a segment's that isn't flat, and follows its
                    // links only where the segments are flat as they were.
                    ctx.flat = ctx.flat & !super::seg_env_mask(seg) | super::flat_bit(cpu, seg);
                }
                if popf
                    && (cpu.get_cpu_flag(crate::cpu::CpuFlags::TF)
                        || cpu.bus.irq_ready && cpu.get_cpu_flag(crate::cpu::CpuFlags::IF))
                {
                    // A single-step trap to come, or an interrupt POPF let
                    // through: the execution loop takes them.
                    return EXIT_AFTER;
                }
                if seg_load == Some(Seg::SS) {
                    // The rest of the block, and the blocks linked to it, were
                    // translated for the stack's width as it was.
                    if cpu.stack32() != ctx.stack32 {
                        return EXIT_AFTER;
                    }
                    // Interrupts wait for the instruction after a stack
                    // switch, which runs in the block (as after STI).
                    if ix + 1 < data.count() {
                        cpu.irq_shadow = false;
                    }
                }
                if let Some((pm, tr, cpl)) = far {
                    (ctx.far_block, ctx.far_base) = (data as *const BlockData, cs_base);
                    let code = far_goes_on(cpu, ctx, pm, tr, cpl);
                    if code != 0 {
                        return code;
                    }
                }
                if sti {
                    // Interrupts are recognized after the next instruction:
                    // with one waiting the execution loop runs that. Else no
                    // interrupt can become deliverable in the rest of the
                    // block, where the next instruction runs, but after port
                    // I/O, which checks for one.
                    if cpu.bus.irq_ready {
                        return EXIT_AFTER;
                    }
                    if ix + 1 < data.count() {
                        cpu.irq_shadow = false;
                    }
                }
                0
            }
            Ok(Err(fault)) => {
                cpu.set_esp(start_esp);
                ctx.fault = fault;
                EXIT_FAULT
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                EXIT_PANIC
            }
        }
    }
}

jit_fn! {
    /// `jit_fallback` for the trap of a function that
    /// `opengl32::direct::call` does: `what` is its id in the upper 24
    /// bits, and the instruction's place in the block below.
    fn jit_direct(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData, what: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &mut *data) };
        let ix = (what & 0xFF) as usize;
        // (A stub's block starts with its trap.)
        let (phys, eip) = if ix == 0 {
            (data.phys, data.eip)
        } else {
            (data.phys_of(ix) as u32, data.eips[ix])
        };
        if crate::win32::opengl32::direct::call(cpu, &mut ctx.ready, what >> 8, phys, eip) {
            ctx.calls.win32_direct += 1;
            return 0;
        }
        ctx.calls.win32_declined += 1;
        win32_call(cpu, ctx, data, ix)
    }
}

/// Instruction `ix` of a block, a trap into the built-in Windows: run the
/// function as the interpreter does (`exec::win32_trap`). Returns 0 where
/// the block goes on with the stub's return, or an exit code as
/// `jit_fallback` does.
///
/// The function may do anything: switch threads, call the program back,
/// change its memory's pages, take time or end the process. What it did
/// isn't asked of it. The block goes on only where everything the
/// execution loop looks at before an instruction, and everything the code
/// after it was translated for, is as it was (`call_goes_on`). All the
/// rest of the machine is in the `Cpu`, where the code reads it again.
/// The block itself stays: the engine drops blocks only between two
/// entries of translated code, whatever the function writes, and nothing
/// a function reaches has the engine (`exec::Fetch` holds it).
#[inline(never)]
fn win32_call(cpu: &mut Cpu, ctx: &mut JitCtx, data: &mut BlockData, ix: usize) -> u32 {
    ctx.forget_pages();
    ctx.calls.win32 += 1;
    ctx.ready = Default::default();
    let phys = data.phys_of(ix);
    let id = data.trap_id(ix);
    cpu.set_eip(data.eips[ix]);
    let next = data.eips[ix].wrapping_add(crate::win32::TRAP_LEN);
    let gens = data.gens_now(&cpu.bus.page_gen);
    let time = (cpu.bus.clock.deadline, cpu.bus.a20_mask());
    let (epoch, cs_base) = (cpu.tlb.epoch, cpu.seg_cache(Seg::CS).base);
    // The interpreter counts an instruction as executed before it runs,
    // which a switch of threads reads (`win32::thread::charge`): the
    // block's up to this one here (the instruction count has all but it).
    cpu.executed = ctx.executed(cpu).wrapping_add(1);
    let run = || crate::exec::win32_trap(cpu, phys, id);
    let result = catch_unwind(AssertUnwindSafe(run));
    cpu.executed = cpu.executed.wrapping_sub(1);
    ctx.count_from(cpu, 0);
    match result {
        Ok(true) => {}
        Ok(false) => {
            // No trap of the running process's: the invalid opcode it is.
            ctx.fault = Fault::UD;
            return EXIT_FAULT;
        }
        Err(payload) => {
            ctx.panic = Some(payload);
            return EXIT_PANIC;
        }
    }
    let same = cpu.eip() == next
        && cpu.tlb.epoch == epoch
        && cpu.seg_cache(Seg::CS).base == cs_base
        && !loop_would_act(cpu, time, (data.count() - ix) as u64)
        && call_goes_on(cpu, ctx);
    if !same {
        // The block ran under the CS it was entered with.
        (ctx.far_block, ctx.far_base) = (data as *const BlockData, cs_base);
        ctx.calls.win32_left += 1;
        return EXIT_AFTER;
    }
    // The function may have changed what a card has queued or shows.
    vga_state(cpu, ctx);
    card_state(cpu, ctx);
    if data.gens_now(&cpu.bus.page_gen) != gens {
        return written(cpu, &mut ctx.calls, data, ix);
    }
    0
}

/// Whether, after a call of the built-in Windows, the execution loop would
/// go on in translated code of the same mode without doing anything first
/// (`exec::run`), as far as `win32_call` and `loop_would_act` don't look:
/// no thread's code waits for a swap's turn, no loop is watched, no sound
/// is due, no single step, breakpoint or interrupt shadow, and the code
/// and stack sizes, paging, privilege level and flat segments as the
/// blocks were translated for.
fn call_goes_on(cpu: &Cpu, ctx: &JitCtx) -> bool {
    let code32 = (cpu.seg_cache(Seg::CS).attr & crate::cpu::ATTR_DB != 0) as u32;
    let mode = code32 | (cpu.stack32() as u32) << 2 | super::env_bits(cpu);
    mode == ctx.mode
        && !cpu.bus.observe.watching()
        && !cpu.bus.audio_feed.looks.wanted()
        && cpu.bus.hold.is_none()
        && !cpu.irq_shadow
        && !cpu.get_cpu_flag(crate::cpu::CpuFlags::TF)
        && !cpu.code_breakpoints()
}

/// `jit_far_ret`'s result where the instruction's handler runs it.
pub const FAR_BAIL: u32 = 0xFF;

jit_fn! {
    /// `Uop::FarRetPm`: a RETF in protected mode to `selector:offset`
    /// (`Cpu::ret_far_same_level`). Returns 0, with `JitCtx::after` set to
    /// EXIT_AFTER where the block must stop after it (`far_goes_on`), or
    /// FAR_BAIL where the handler runs it (virtual-8086 mode, a return to
    /// an outer level), EXIT_FAULT with the fault in the context, or
    /// EXIT_PANIC.
    fn jit_far_ret(cpu: *mut Cpu, ctx: *mut JitCtx, offset: u32, selector: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.forget_pages();
        if !cpu.pm() {
            return FAR_BAIL;
        }
        let (tr, cpl) = (cpu.tr.selector, cpu.cpl);
        match catch_unwind(AssertUnwindSafe(|| cpu.ret_far_same_level(selector as u16, offset))) {
            Ok(Ok(true)) => {
                ctx.after = far_goes_on(cpu, ctx, true, tr, cpl) as u8;
                0
            }
            Ok(Ok(false)) => FAR_BAIL,
            Ok(Err(fault)) => {
                ctx.fault = fault;
                EXIT_FAULT
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                EXIT_PANIC
            }
        }
    }
}

jit_fn! {
    /// `Uop::FarCallCheck` (`load` 0) and `Uop::FarCallLoad` (1): a far
    /// CALL in protected mode to `selector:offset`, checked as
    /// `Cpu::call_far_pm` does before its pushes, then CS and EIP loaded
    /// after them; for the load, `offset` is the return address (for the
    /// profiler: translated code's EIP may be the block's). Returns as
    /// `jit_far_ret`.
    fn jit_far_call(cpu: *mut Cpu, ctx: *mut JitCtx, offset: u32, selector: u32, load: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.forget_pages();
        let result = catch_unwind(AssertUnwindSafe(|| -> crate::cpu::fault::CpuResult<bool> {
            if load == 0 {
                if !cpu.pm() {
                    return Ok(false);
                }
                let Some(desc) = cpu.far_call_target(selector as u16, offset)? else { return Ok(false) };
                ctx.far_target = (selector as u16, offset, desc.0);
                return Ok(true);
            }
            let next = offset;
            let (selector, offset, desc) = ctx.far_target;
            let (tr, cpl) = (cpu.tr.selector, cpu.cpl);
            cpu.load_cs_pm_after(selector, &mut crate::cpu::seg::Descriptor(desc), cpl, next)?;
            cpu.set_eip(offset);
            ctx.after = far_goes_on(cpu, ctx, true, tr, cpl) as u8;
            Ok(true)
        }));
        match result {
            Ok(Ok(true)) => 0,
            Ok(Ok(false)) => FAR_BAIL,
            Ok(Err(fault)) => {
                ctx.fault = fault;
                EXIT_FAULT
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                EXIT_PANIC
            }
        }
    }
}

/// Where `jit_lar`'s result has ZF (at bit 6 of these bits) and its exit
/// code.
pub const LAR_ZF_SHIFT: u32 = 32;
pub const LAR_EXIT_SHIFT: u32 = 48;

jit_fn! {
    /// `Uop::Lar`: LAR of `selector` into a destination holding `old`, 32
    /// bits wide where `wide` isn't 0, as `system::load_access` does it.
    /// Returns the destination's value (`old` where the selector isn't
    /// valid) in the low 32 bits, ZF from LAR_ZF_SHIFT on, and EXIT_FAULT
    /// (with the fault in the context) or EXIT_PANIC from LAR_EXIT_SHIFT
    /// on where it didn't run.
    fn jit_lar(cpu: *mut Cpu, ctx: *mut JitCtx, selector: u32, old: u32, wide: u32) -> u64 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.forget_pages();
        ctx.calls.lar += 1;
        let run = || {
            use crate::instructions::system::{descriptor_word, require_pm};
            require_pm(cpu)?;
            descriptor_word(cpu, selector as u16, false, wide != 0)
        };
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(Some(value))) => value as u64 | (crate::cpu::alu::ZF as u64) << LAR_ZF_SHIFT,
            Ok(Ok(None)) => old as u64,
            Ok(Err(fault)) => {
                ctx.fault = fault;
                (EXIT_FAULT as u64) << LAR_EXIT_SHIFT
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                (EXIT_PANIC as u64) << LAR_EXIT_SHIFT
            }
        }
    }
}

jit_fn! {
    /// `Uop::Tsc`: the time stamp counter, as `system::rdtsc` reads it once
    /// it may.
    fn jit_tsc(cpu: *mut Cpu, ctx: *mut JitCtx) -> u64 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.calls.tsc += 1;
        crate::instructions::system::read_tsc(cpu)
    }
}

jit_fn! {
    /// Load segment register `seg` (a `Seg`) with `selector` for a
    /// translated MOV or POP, noting which segments are flat after it (see
    /// `JitCtx::flat`). Returns 0, or EXIT_FAULT with the fault in the
    /// context (or EXIT_PANIC).
    fn jit_load_seg(cpu: *mut Cpu, ctx: *mut JitCtx, seg: u32, selector: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.forget_pages();
        ctx.calls.load_seg += 1;
        let seg = Seg::ALL[seg as usize];
        match catch_unwind(AssertUnwindSafe(|| cpu.load_segment(seg, selector as u16))) {
            Ok(Ok(())) => {
                ctx.flat = ctx.flat & !super::seg_env_mask(seg) | super::flat_bit(cpu, seg);
                0
            }
            Ok(Err(fault)) => {
                ctx.fault = fault;
                EXIT_FAULT
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                EXIT_PANIC
            }
        }
    }
}

jit_fn! {
    /// A translated IN or OUT of instruction `desc >> 8 & 0xFF` of the block
    /// (bit 0 of `desc` set for OUT, bits 1-3 the size), as `port_in` and
    /// `port_out` do it and `jit_fallback` runs them: EIP on the next
    /// instruction while it runs, and the block asked to stop after it
    /// (`JitCtx::after`) where a device wrote its later bytes or the port
    /// access changed what the execution loop checks. Returns the value
    /// read, with EXIT_FAULT or EXIT_PANIC in bits 32 and up where it
    /// didn't run.
    fn jit_port(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData, desc: u32, port: u32, value: u32) -> u64 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &mut *data) };
        ctx.forget_pages();
        ctx.calls.port += 1;
        let (out, size, ix) = (desc & 1 != 0, (desc >> 1 & 7) as u8, (desc >> 8 & 0xFF) as usize);
        let port = port as u16;
        cpu.set_eip(data.eips[ix].wrapping_add(data.instrs[ix].len() as u32));
        // A device may write RAM (by DMA).
        let before = data.gens_now(&cpu.bus.page_gen);
        let time = (cpu.bus.clock.deadline, cpu.bus.a20_mask());
        let count = counted(cpu);
        let access = || -> Result<u32, Fault> {
            cpu.check_io(port, size)?;
            Ok(match (out, size) {
                (true, 1) => {
                    cpu.bus.io_write(port, value as u8);
                    0
                }
                (true, _) => {
                    cpu.bus.io_write_wide(port, value, size);
                    0
                }
                (false, 1) => cpu.bus.io_read(port) as u32,
                (false, _) => cpu.bus.io_read_wide(port, size),
            })
        };
        let result = catch_unwind(AssertUnwindSafe(access));
        // (Time a device lets pass isn't instructions.)
        ctx.uncounted = ctx.uncounted.wrapping_sub(counted(cpu).wrapping_sub(count));
        match result {
            Ok(Ok(read)) => {
                if out {
                    vga_state(cpu, ctx);
                    card_state(cpu, ctx);
                } else if ctx.card_len != 0 {
                    // A read of the VGA's status latches the display
                    // start at a retrace that passed (`Bus::sync_display`),
                    // which moves the picture whose pages stay the bus's.
                    card_state(cpu, ctx);
                }
                if data.gens_now(&cpu.bus.page_gen) != before && written(cpu, &mut ctx.calls, data, ix) != 0 {
                    ctx.after = EXIT_SMC as u8;
                } else if loop_would_act(cpu, time, (data.count() - ix) as u64) {
                    ctx.after = EXIT_AFTER as u8;
                }
                read as u64
            }
            Ok(Err(fault)) => {
                ctx.fault = fault;
                (EXIT_FAULT as u64) << 32
            }
            Err(payload) => {
                ctx.panic = Some(payload);
                (EXIT_PANIC as u64) << 32
            }
        }
    }
}

/// How translated code goes on after a far transfer through the
/// links a return takes (see `block::far_transfer`), from protected mode
/// (`pm`, with task register `tr`) or not: it stayed in that mode, IRET set
/// neither TF nor IF with an interrupt waiting (INT clears both), and the
/// mode is as the blocks were translated for. In real and virtual-8086
/// mode only CS changed: its environment bits and the code size; not into
/// an emulator service trap (an INT of the BIOS's or DOS's), where no
/// block starts. In protected mode everything a gate or another
/// task could change: no task switch, and CPL and all segments' bits. (The
/// CS base and EIP are the links' guards.) 0 where it goes on through the
/// links, else EXIT_AFTER (`cpl`: the privilege level before). Where in
/// protected mode only the code size, the stack width and the segments'
/// bits changed, the context takes the mode the blocks after it must be
/// in, which the return links check (`Guard::mode`); in real mode it takes
/// the data segments' bits, which a load before it in the block changes.
fn far_goes_on(cpu: &Cpu, ctx: &mut JitCtx, pm: bool, tr: u16, cpl: u8) -> u32 {
    use crate::cpu::CpuFlags;
    if cpu.get_cpu_flag(CpuFlags::TF) || (cpu.bus.irq_ready && cpu.get_cpu_flag(CpuFlags::IF)) || cpu.pm() != pm {
        return EXIT_AFTER;
    }
    let cs = cpu.seg_cache(Seg::CS);
    let code32 = (cs.attr & crate::cpu::ATTR_DB != 0) as u32;
    if pm {
        if cpu.tr.selector != tr || cpu.cpl != cpl {
            return EXIT_AFTER;
        }
        let mode = code32 | (cpu.stack32() as u32) << 2 | super::env_bits(cpu);
        let changed = mode ^ ctx.mode;
        if changed & !(1 | 4 | super::ENV_FLAT_ALL) != 0 {
            return EXIT_AFTER;
        }
        ctx.mode = mode;
        ctx.flat = mode & super::ENV_FLAT_ALL;
        ctx.stack32 = mode & 4 != 0;
        return 0;
    }
    // A VCPI client's virtual-8086 task may run with paging on, where the
    // target's linear address isn't its physical one. Where the TLB doesn't
    // hold its page, the execution loop looks the target up.
    let Some(phys) = cpu.translated(cs.base.wrapping_add(cpu.eip()), cpu.cpl == 3) else {
        return EXIT_AFTER;
    };
    let cs_bits = super::seg_env_mask(Seg::CS) | 1;
    let goes_on = !crate::exec::is_service_trap(cpu.bus.ram(), phys as usize)
        && code32 | super::flat_bit(cpu, Seg::CS) == ctx.mode & cs_bits;
    if !goes_on {
        return EXIT_AFTER;
    }
    // A load in the block before it may have made a big data segment flat
    // or not (`Gen::note_big_load`): the blocks after it are those for the
    // segments as they are now, which the return links check.
    ctx.mode = ctx.mode & !super::ENV_FLAT_ALL | super::flat_bits(cpu);
    ctx.flat = ctx.mode & super::ENV_FLAT_ALL;
    0
}

/// `jit_fetch`'s results: to the execution loop, check the guard again, and
/// take the link.
pub const FETCH_STOP: u32 = 0;
pub const FETCH_CHECK: u32 = 1;
pub const FETCH_GO: u32 = 2;

jit_fn! {
    /// A link to another page whose guard found its page not in the TLB
    /// (the page tables were loaded again since, as a task switch does, or
    /// another page took its place), or a return's to the block's own page:
    /// look the page of link `slot`'s target up as the interpreter's
    /// instruction fetch there does (`exec::locate`, with paging), which it
    /// would do next, as nothing comes before it (no timer event yet, no
    /// interrupt within translated code). FETCH_CHECK where that put it in
    /// the TLB, for the guard to check again; FETCH_GO where the fetch
    /// looks nothing up, as it stays in the page the code runs in
    /// (`exec::CodeWindow`); FETCH_STOP, with nothing changed, where the
    /// fetch would fault (its #GP or #PF are for the interpreter to raise,
    /// the execution loop going on there).
    fn jit_fetch(cpu: *mut Cpu, ctx: *mut JitCtx, data: *const BlockData, slot: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &*data) };
        ctx.forget_pages();
        ctx.calls.fetch += 1;
        let guard = &data.guards[slot as usize];
        // (The block's environment has both, so its code doesn't check them.)
        debug_assert_eq!((guard.a20, guard.paging), (cpu.bus.a20_mask(), 1));
        let cs = cpu.seg_cache(Seg::CS);
        if cpu.bus.clock.icount >= cpu.bus.clock.deadline || guard.eip > cs.limit {
            return FETCH_STOP;
        }
        // (The guard has checked the CS base.)
        let lin = cs.base.wrapping_add(guard.eip);
        // The code window is the block's page, but for its last 15 bytes.
        // The TLB wasn't flushed and CPL is as it was, or the block would
        // have ended (`block::ends_block`, `far_goes_on`).
        let base = if std::ptr::eq(data, ctx.far_block) { ctx.far_base } else { cs.base };
        let own = base.wrapping_add(data.eip) >> 12;
        if lin >> 12 == own && lin & 0xFFF <= 0xFF0 {
            return if guard.phys == data.phys & !0xFFF { FETCH_GO } else { FETCH_STOP };
        }
        let cr2 = cpu.cr2;
        match cpu.lin_to_phys(lin, false, cpu.cpl == 3) {
            Ok(phys) => {
                // (As the fetch of an instruction that may run on into
                // the next page looks that up.)
                if lin & 0xFFF > 0xFF0 {
                    crate::exec::next_page_follows(cpu, lin, phys as usize);
                }
                FETCH_CHECK
            }
            Err(_) => {
                cpu.cr2 = cr2;
                FETCH_STOP
            }
        }
    }
}

jit_fn! {
    /// Where the code goes on from the block for `eip`, a return's, where
    /// the engine's table of such places (`Return`) doesn't lead there: the
    /// address of the block one of the block's own links to such places
    /// leads to, if its guard holds (as `x64::Gen::returned` checks it),
    /// else the exit code to leave with. The table leads to that block
    /// from then on: a place with the same low bits had taken its entry,
    /// and may never be returned to again.
    fn jit_return(cpu: *mut Cpu, ctx: *mut JitCtx, data: *const BlockData, eip: u32) -> u64 {
        let exit = |slot: usize| (EXIT_UNLINKED | (slot as u32) << 8) as u64;
        let found = |guard: Guard, code: usize| {
            let at = Return::index(eip);
            // SAFETY: the engine's table, with an entry for every value of
            // the low bits. Nothing else uses it while code runs.
            unsafe { *(*ctx).returns.add(at) = Return::new(&guard, guard.mode, code) };
            code as u64
        };
        for slot in RETURN_LINK..LINKS {
            loop {
                // SAFETY: as in `jit_fallback`; not kept over `jit_fetch`.
                let (now, mode, block) = unsafe { (&*cpu, (*ctx).mode, &*data) };
                let guard = block.guards[slot];
                if (guard.eip, guard.mode) != (eip, mode) {
                    break;
                }
                let code = block.links[slot];
                if code == block.stubs[slot] || guard.cs_base != now.seg_cache(Seg::CS).base {
                    return exit(slot);
                }
                if guard.paging == 0 {
                    return found(guard, code);
                }
                match now.tlb.lookup(guard.page, now.cpl == 3) {
                    Some(phys) if phys == guard.phys => return found(guard, code),
                    Some(_) => return exit(slot),
                    None => {}
                }
                match jit_fetch(cpu, ctx, data, slot as u32) {
                    FETCH_CHECK => {}
                    FETCH_GO => return found(guard, code),
                    _ => return exit(slot),
                }
            }
        }
        exit(RETURN_MISS)
    }
}

/// Whether port I/O (or a long string instruction) changed what the
/// execution loop checks before the next instruction: an interrupt to
/// deliver, the next timer event (the block checked it would end before the
/// old one, but a port access or a string's elements take time: the `left`
/// instructions of the block from this one on must still fit), the A20 gate
/// (the code window), a reset, or a CPU no longer running. `time` is the
/// timer deadline and A20 mask before it. (A block goes on past a stop of
/// `Clock::stop_here`, which is for the blocks after it.)
fn loop_would_act(cpu: &Cpu, time: (u64, u32), left: u64) -> bool {
    (cpu.bus.irq_ready && cpu.get_cpu_flag(crate::cpu::CpuFlags::IF))
        || (cpu.bus.clock.deadline, cpu.bus.a20_mask()) != time
        || cpu.bus.clock.icount + left > cpu.bus.clock.due()
        || cpu.bus.reset_requested
        || cpu.state != crate::cpu::CpuState::Running
}

/// The block's bytes are unchanged: note their chunks' generations, and
/// count what that wrote into its code. False if they aren't noted, for the
/// block to be translated again (`BlockData::worn`).
fn note_gens(cpu: &Cpu, calls: &mut super::Calls, data: &mut BlockData) -> bool {
    let before = data.sum_patches;
    let noted = data.note_gens(&cpu.bus.page_gen);
    if data.sum_patches != before {
        calls.sum_patches += 1;
        calls.sums_left += (data.sum_patches == super::block::SUM_PATCHES) as u64;
    }
    noted
}

/// Instruction `ix` wrote into the chunks of the block's bytes. If the
/// bytes are all as translated, the block stays valid as it is; if only
/// ones before the next instruction changed, it runs on (and is
/// translated again next time); otherwise it stops after this instruction.
#[cold]
fn written(cpu: &Cpu, calls: &mut super::Calls, data: &mut BlockData, ix: usize) -> u32 {
    let ram = cpu.bus.ram();
    if data.unchanged_from(ram, 0) {
        // (A `worn` block runs on, and its next run asks `jit_revalidate`.)
        note_gens(cpu, calls, data);
        0
    } else if data.unchanged_from(ram, ix + 1) {
        0
    } else {
        EXIT_SMC
    }
}

jit_fn! {
    /// A store of instruction `ix` hit the block's later bytes
    /// (`smc_lo..smc_hi`), or took bus time near the timer deadline
    /// (`NEAR_DEADLINE`): 0 if the bytes are still as translated but for
    /// the watched ones, which their instructions read or check as they
    /// run (a program that pokes the immediates of its loop just ahead of
    /// them, as texture mappers do), and the rest of the block still ends
    /// before the deadline, so the block goes on; else EXIT_SMC, or
    /// EXIT_AFTER where only the time is up. The execution loop then
    /// takes the deadline at the instruction the interpreter would.
    fn jit_smc_check(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData, ix: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&*cpu, &mut *ctx, &mut *data) };
        ctx.calls.smc_check += 1;
        let ix = ix as usize;
        let code = written(cpu, &mut ctx.calls, data, ix);
        if code != 0 {
            return code;
        }
        // The count is `lag` behind while the instruction runs.
        let left = (data.count() - ix) as u64 + data.lag.get(ix).copied().unwrap_or(0) as u64;
        if cpu.bus.clock.icount + left > cpu.bus.clock.due() { EXIT_AFTER } else { 0 }
    }
}

jit_fn! {
    /// The generations of the block's chunks changed: if its bytes are
    /// still as translated (something else in the chunks was written),
    /// note the new generations and return 0 to run it, else 1. It is also
    /// 1 where the constant in the code has been changed often enough
    /// (`BlockData::worn`). Either way the block is translated again. A block
    /// of 386 code (`BlockData::sized386`) counts it again for the
    /// program that runs it: one that EXEC started again over the same
    /// bytes begins at 0 (`Cpu::code386`).
    fn jit_revalidate(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &mut *data) };
        ctx.calls.revalidate += 1;
        if data.unchanged_from(cpu.bus.ram(), 0) {
            if !note_gens(cpu, &mut ctx.calls, data) {
                ctx.calls.sums_left += 1;
                return 1;
            }
            cpu.code386 = cpu.code386.saturating_add(data.sized386);
            0
        } else {
            1
        }
    }
}

jit_fn! {
    /// Do iterations of the loop that the block is at once (`fill::run`),
    /// at its start with the arithmetic flags in `flags`. Returns the
    /// flags they leave; the rest of the state is as at the loop's start
    /// again.
    fn jit_fill(cpu: *mut Cpu, ctx: *mut JitCtx, data: *mut BlockData, flags: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx, data) = unsafe { (&mut *cpu, &mut *ctx, &mut *data) };
        let done = catch_unwind(AssertUnwindSafe(|| super::fill::run(cpu, ctx, data, flags)));
        match done {
            Ok((flags, wrote)) => {
                // Into the frame buffer, as in `jit_dev_write`.
                if let Some(phys) = wrote
                    && (ctx.card_retry || card_page(ctx, phys) & PAGE_RETRY != 0)
                {
                    card_state(cpu, ctx);
                }
                flags
            }
            Err(payload) => {
                ctx.panic.get_or_insert(payload);
                flags
            }
        }
    }
}

jit_fn! {
    /// The arithmetic flags of the operation the code recorded (`JitCtx::lazy`,
    /// see `flags::Plan::record`), as the interpreter's `cpu::alu` sets them.
    fn jit_lazy_flags(cpu: *mut Cpu, ctx: *mut JitCtx) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        let [desc, a, b] = ctx.lazy;
        let size = (desc >> 8) as u8;
        let mask = crate::cpu::alu::size_mask(size);
        let (a, b) = (a & mask, b & mask);
        // (The operations change the arithmetic flags alone.)
        let saved = cpu.get_cpu_flags().bits() & crate::cpu::alu::ARITH;
        match desc & 0xFF {
            super::flags::LAZY_ADD => _ = cpu.alu_add(size, a, b, false),
            super::flags::LAZY_SUB => _ = cpu.alu_sub(size, a, b, false),
            super::flags::LAZY_AND => _ = cpu.alu_logic(size, a & b),
            super::flags::LAZY_OR => _ = cpu.alu_logic(size, a | b),
            super::flags::LAZY_XOR => _ = cpu.alu_logic(size, a ^ b),
            _ => _ = cpu.alu_neg(size, a),
        }
        let flags = cpu.get_cpu_flags().bits() & crate::cpu::alu::ARITH;
        cpu.set_flag_bits(crate::cpu::alu::ARITH, saved);
        flags
    }
}

/// Keep a panic in Rust code that translated code called for the execution
/// loop to resume (unwinding can't cross translated code).
fn guard<R>(ctx: &mut JitCtx, fallback: R, f: impl FnOnce() -> R) -> R {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(payload) => {
            ctx.panic.get_or_insert(payload);
            fallback
        }
    }
}

/// How a MemRef's operand is described to `jit_memref`: the segment, the
/// size, whether it is written, and the slot.
pub fn memref_desc(seg: Seg, size: u8, write: bool, slot: u8) -> u32 {
    debug_assert!(size <= 16);
    seg as u32
        | (size as u32) << MEMREF_SIZE_SHIFT
        | (write as u32) << MEMREF_WRITE_BIT
        | (slot as u32) << 10
}

/// Where `memref_desc` has the size (5 bits) and the write.
pub const MEMREF_SIZE_SHIFT: u32 = 4;
pub const MEMREF_WRITE_BIT: u32 = 9;

jit_fn! {
    /// Check a memory operand at seg:off as `Cpu::mem_ref` does. Returns
    /// its physical address if it is plain RAM within a page, which the
    /// code then accesses itself; on x86-64, that address with `DEV_BIT`
    /// if it is something else within a page; else `SLOW + slot` (the
    /// checked operand kept in the slot), or MEMREF_FAULT with the fault
    /// in the context.
    fn jit_memref(cpu: *mut Cpu, ctx: *mut JitCtx, off: u32, desc: u32) -> u64 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.forget_pages();
        ctx.calls.memref += 1;
        let _profile = crate::profile::zone(crate::profile::Zone::JitSlowMem);
        let seg = Seg::ALL[(desc & 7) as usize];
        let size = (desc >> 4 & 31) as u8;
        let access = if desc & 0x200 != 0 { Access::Write } else { Access::Read };
        let slot = (desc >> 10 & 3) as usize;
        // (The operand goes straight into its slot: handed back through
        // the guard, its two dwords would be stored apart and loaded as
        // one, which the host can't forward.)
        let refs = &mut ctx.refs[slot];
        let fault = match catch_unwind(AssertUnwindSafe(|| match cpu.mem_ref(seg, off, size, access) {
            Ok(r) => {
                *refs = r;
                None
            }
            Err(fault) => Some(fault),
        })) {
            Ok(fault) => fault,
            Err(payload) => {
                ctx.panic.get_or_insert(payload);
                Some(Fault::UD)
            }
        };
        if let Some(fault) = fault {
            ctx.fault = fault;
            return MEMREF_FAULT;
        }
        let phys = ctx.refs[slot].phys;
        if phys & 0xFFF > 0x1000 - size as u32 {
            (SLOW + slot as u32) as u64
        } else if cpu.bus.is_plain_ram(phys as usize, size as usize) {
            phys as u64
        } else {
            1 << DEV_BIT | phys as u64
        }
    }
}

jit_fn! {
    /// Read the operand checked into `slot`.
    fn jit_read(cpu: *mut Cpu, ctx: *mut JitCtx, slot: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.calls.slow += 1;
        let _profile = crate::profile::zone(crate::profile::Zone::JitSlowMem);
        let r = ctx.refs[slot as usize & 3];
        guard(ctx, 0, || cpu.mem_read(r))
    }
}

jit_fn! {
    /// Write the operand checked into `slot`. Returns 1 if the write hit
    /// the running block's later bytes (`smc_lo..smc_hi`), or took bus
    /// time near the timer deadline (`NEAR_DEADLINE`, an operand in two
    /// pages of video memory), else 0.
    fn jit_write(cpu: *mut Cpu, ctx: *mut JitCtx, slot: u32, value: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.calls.slow += 1;
        let _profile = crate::profile::zone(crate::profile::Zone::JitSlowMem);
        let r = ctx.refs[slot as usize & 3];
        let stalled = cpu.bus.clock.stalled;
        guard(ctx, (), || cpu.mem_write(r, value));
        // (An operand in two pages may be a card's registers.)
        card_state(cpu, ctx);
        let in_first = 0x1000 - (r.phys & 0xFFF);
        let hit = (0..r.size as u32).any(|i| {
            let p = if i < in_first { r.phys + i } else { r.phys2 + i - in_first };
            (ctx.smc_lo..ctx.smc_hi).contains(&p)
        });
        // The time it took, as `jit_dev_write` returns it.
        (hit || charged_near_deadline(cpu, stalled)) as u32
    }
}

/// Run a piece of an FPU instruction's handler for translated code: a
/// panic in it resumes in the execution loop, as `jit_fallback`'s does.
fn fpu_helper<R: Default>(cpu: *mut Cpu, ctx: *mut JitCtx, f: impl FnOnce(&mut Cpu) -> R) -> R {
    // SAFETY: as in `jit_fallback`.
    let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
    ctx.calls.fpu += 1;
    match catch_unwind(AssertUnwindSafe(|| f(cpu))) {
        Ok(value) => value,
        Err(payload) => {
            ctx.panic = Some(payload);
            R::default()
        }
    }
}

jit_fn! {
    /// The register operations `desc >> 13` says: `Uop::FAddSt` (0, `desc`
    /// is dst, a << 4, b << 8 and sub << 12), `Uop::FLoad80` (2, from RAM
    /// at `arg`), `Uop::FToX80` (3, `desc`'s low bits the part, which it
    /// returns), `Uop::FSqrt` (4), `Uop::FToSingle` (5, which returns the
    /// single), `Uop::FRndint` (6), `Uop::FTrig` (8 to 11, `FTrigOp::reg_op`),
    /// `Uop::FYl2x` (12, `FYL2X_REG_OP`), `Uop::FLoadConst` (13 to 17,
    /// `FConst::reg_op`) and `Uop::FHandler` (18 to 20,
    /// `FHandlerOp::reg_op`).
    fn jit_fpu_reg_op(cpu: *mut Cpu, ctx: *mut JitCtx, desc: u32, arg: u32) -> u32 {
        use crate::instructions::fpu::arithmetic;
        let (dst, a, b) = ((desc & 7) as usize, (desc >> 4 & 7) as usize, (desc >> 8 & 7) as usize);
        fpu_helper(cpu, ctx, |cpu| match desc >> 13 {
            0 => {
                arithmetic::addsub_st(cpu, dst, a, b, desc >> 12 & 1 != 0);
                0
            }
            2 => {
                let at = arg as usize;
                let bytes: [u8; 10] = cpu.bus.ram()[at..at + 10].try_into().unwrap();
                let mut f = crate::f80::F80::new();
                f.set_bytes(&bytes);
                cpu.fpu_push(f);
                0
            }
            4 => {
                arithmetic::fsqrt(cpu);
                0
            }
            5 => crate::instructions::fpu::data::st0_single_bits(cpu),
            6 => {
                arithmetic::frndint(cpu);
                0
            }
            8..=11 => {
                use crate::instructions::fpu::transcendental;
                match desc >> 13 {
                    8 => transcendental::fsin(cpu),
                    9 => transcendental::fcos(cpu),
                    10 => transcendental::fptan(cpu),
                    _ => transcendental::fsincos(cpu),
                }
                0
            }
            super::uop::FYL2X_REG_OP => {
                arithmetic::fyl2x(cpu);
                0
            }
            13..=17 => {
                use crate::instructions::fpu::data;
                match desc >> 13 {
                    13 => data::fldpi(cpu),
                    14 => data::fldl2e(cpu),
                    15 => data::fldl2t(cpu),
                    16 => data::fldlg2(cpu),
                    _ => data::fldln2(cpu),
                }
                0
            }
            18 => {
                arithmetic::f2xm1(cpu);
                0
            }
            19 => {
                arithmetic::fscale(cpu);
                0
            }
            20 => {
                crate::instructions::fpu::transcendental::fpatan(cpu);
                0
            }
            _ => {
                let bytes = cpu.fpu_get(0).get_bytes();
                let (at, mut part) = (dst * 4, [0; 4]);
                let n = (10 - at).min(4);
                part[..n].copy_from_slice(&bytes[at..at + n]);
                u32::from_le_bytes(part)
            }
        })
    }
}

jit_fn! {
    /// `Uop::FAddValue`.
    fn jit_fpu_addsub_value(cpu: *mut Cpu, ctx: *mut JitCtx, kind: u32, value: f64) -> u32 {
        fpu_helper(cpu, ctx, |cpu| crate::instructions::fpu::arithmetic::addsub_value(cpu, kind, value));
        0
    }
}

jit_fn! {
    /// `Uop::FToInt`, for what the code's own conversion doesn't cover:
    /// rounding up or down (which makes 1 or -1 of a number so small that
    /// its double is 0), and values that don't fit.
    fn jit_fpu_to_int(cpu: *mut Cpu, ctx: *mut JitCtx, size: u32) -> u32 {
        fpu_helper(cpu, ctx, |cpu| {
            crate::instructions::fpu::data::st0_int_bits(cpu, size as u8) as u32
        })
    }
}

jit_fn! {
    /// `Uop::FToInt64`, for what the code's own conversion doesn't cover:
    /// the qword FISTP stores of ST(0).
    fn jit_fpu_to_int64(cpu: *mut Cpu, ctx: *mut JitCtx) -> u64 {
        fpu_helper(cpu, ctx, |cpu| crate::instructions::fpu::data::st0_int_bits(cpu, 8))
    }
}

jit_fn! {
    /// `Uop::FDiv` by 0, its quotient stored: `desc` is the register.
    fn jit_fpu_div_zero(cpu: *mut Cpu, ctx: *mut JitCtx, desc: u32) -> u32 {
        fpu_helper(cpu, ctx, |cpu| crate::instructions::fpu::arithmetic::divided_by_zero(cpu, (desc & 7) as usize));
        0
    }
}

jit_fn! {
    /// Read `size` bytes at physical address `phys`, an operand within one
    /// page that isn't plain RAM (`DEV_BIT`), as `Cpu::mem_read` reads it.
    fn jit_dev_read(cpu: *mut Cpu, ctx: *mut JitCtx, phys: u32, size: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.calls.dev += 1;
        let p = phys as usize;
        // Pixels of a surface in a Banshee's or Voodoo3's memory, which a
        // software renderer reads back as it draws: without the bus's
        // way through every window before the card's.
        if let Some(value) = guard(ctx, None, || cpu.bus.read_banshee_linear(p, size as usize)) {
            // The card may let the code read the page itself now.
            card_granted(cpu, ctx, phys);
            return value;
        }
        guard(ctx, 0, || match size {
            1 => cpu.bus.read_8(p) as u32,
            2 => cpu.bus.read_16(p) as u32,
            _ => cpu.bus.read_32(p),
        })
    }
}

jit_fn! {
    /// Write such an operand, as `Cpu::mem_write` writes it. Returns 1 if
    /// the write hit the running block's later bytes (`smc_lo..smc_hi`),
    /// or took bus time near the timer deadline (`NEAR_DEADLINE`), else
    /// 0.
    fn jit_dev_write(cpu: *mut Cpu, ctx: *mut JitCtx, phys: u32, value: u32, size: u32) -> u32 {
        // SAFETY: as in `jit_fallback`.
        let (cpu, ctx) = unsafe { (&mut *cpu, &mut *ctx) };
        ctx.calls.dev += 1;
        let stalled = cpu.bus.clock.stalled;
        dev_write_any(cpu, ctx, phys, value, size) | charged_near_deadline(cpu, stalled) as u32
    }
}

/// `jit_dev_write` without the check of the time it took.
#[inline(always)]
fn dev_write_any(cpu: &mut Cpu, ctx: &mut JitCtx, phys: u32, value: u32, size: u32) -> u32 {
    let p = phys as usize;
    // Dwords into a Voodoo Graphics' or Voodoo2's window, which
    // Glide's triangle setup writes tens of thousands of a frame: they
    // change neither the VGA's planes nor what the code may do with a
    // frame buffer, and aren't in RAM. (A panic in it is the store's,
    // which isn't made again below.)
    if size == 4 && guard(ctx, true, || cpu.bus.dword_to_voodoo(p, value)) {
        return 0;
    }
    // Pixels into the linear frame buffer, which DirectDraw's own copy
    // loops write a dword at a time: nothing the VGA's state has, and
    // nothing in RAM. (A panic in it is the store's, as above.)
    if guard(ctx, true, || cpu.bus.write_lfb(p, value, size as usize)) {
        // A ToadForce ran its queued commands, or noted the first
        // bytes written into a surface its host drew into: what the
        // code may do with the frame buffer changed.
        if ctx.card_retry || card_page(ctx, phys) & PAGE_RETRY != 0 {
            card_state(cpu, ctx);
        }
        return 0;
    }
    // Pixels into the VGA's planes, which mode X programs write one or
    // two at a time. (They can't be in the block's bytes, which are in
    // RAM.)
    if cpu.bus.write_planes_plainly(p, value, size as usize) {
        return 0;
    }
    // Pixels into a Banshee's or Voodoo3's memory, which the same
    // loops and a software renderer's write a byte, word or dword at
    // a time: without what a write to its registers would need. (A
    // panic in it is the store's, as above.)
    if guard(ctx, true, || cpu.bus.write_banshee_linear(p, value, size as usize)) {
        // The card may let the code write the page itself now.
        card_granted(cpu, ctx, phys);
        return 0;
    }
    // Dwords into a Banshee's or Voodoo3's memory that the way above
    // doesn't take, its 3D engine's frame buffer among them: what they
    // queue changes what the code may do with the memory.
    if size == 4 && guard(ctx, true, || cpu.bus.write_to_voodoo(p, &value.to_le_bytes())) {
        card_state(cpu, ctx);
        return 0;
    }
    dev_write(cpu, ctx, phys, value, size)
}

/// Whether the bus charged time (`Clock::stalled`) since `stalled` and the
/// count is within `NEAR_DEADLINE` of the timer deadline: then the code
/// asks `jit_smc_check` whether the rest of the block still fits.
#[inline]
fn charged_near_deadline(cpu: &Cpu, stalled: u64) -> bool {
    let clock = &cpu.bus.clock;
    clock.stalled != stalled && clock.icount + NEAR_DEADLINE > clock.due()
}

jit_fn! {
    /// Write the `len` bytes at `bytes` (an MMX or SSE register's) at
    /// physical address `phys`, within one page and not plain RAM, where
    /// they all go into the VESA linear frame buffer or a 3dfx card's
    /// memory (`Bus::write_to_lfb`, `Bus::write_to_voodoo`): DirectDraw's
    /// MMX blits. Returns 1 if it wrote them, else 0, having written
    /// nothing, for the store to go through `jit_dev_write` a dword at a
    /// time.
    fn jit_dev_write_run(
        cpu: *mut Cpu,
        ctx: *mut JitCtx,
        phys: u32,
        bytes: *const u8,
        len: u32
    ) -> u32 {
        // SAFETY: as in `jit_fallback`; the code passes `len` bytes it
        // put on its stack.
        let (cpu, ctx, bytes) =
            unsafe { (&mut *cpu, &mut *ctx, std::slice::from_raw_parts(bytes, len as usize)) };
        ctx.calls.dev += 1;
        // (A panic in it is the store's, which the dwords don't make
        // again.)
        let p = phys as usize;
        let stalled = cpu.bus.clock.stalled;
        let wrote = if guard(ctx, true, || cpu.bus.write_to_lfb(p, bytes)) {
            // As in `jit_dev_write`.
            if ctx.card_retry || card_page(ctx, phys) & PAGE_RETRY != 0 {
                card_state(cpu, ctx);
            }
            true
        } else {
            let wrote = guard(ctx, true, || cpu.bus.write_to_voodoo(p, bytes));
            // (Dwords through a card's 3D engine queue drawing.)
            card_state(cpu, ctx);
            if wrote {
                card_granted(cpu, ctx, phys);
            }
            wrote
        };
        // The time it took, as `jit_dev_write` returns it.
        if charged_near_deadline(cpu, stalled) {
            ctx.smc = 1;
        }
        wrote as u32
    }
}

/// `jit_dev_write` but for pixels into the VGA's planes.
#[inline(never)]
fn dev_write(cpu: &mut Cpu, ctx: &mut JitCtx, phys: u32, value: u32, size: u32) -> u32 {
    let p = phys as usize;
    guard(ctx, (), || match size {
        1 => _ = cpu.bus.write_8(p, value as u8),
        2 => _ = cpu.bus.write_16(p, value as u16),
        _ => cpu.bus.write_32(p, value),
    });
    vga_state(cpu, ctx);
    card_state(cpu, ctx);
    (phys < ctx.smc_hi && phys.wrapping_add(size) > ctx.smc_lo) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voodoo::banshee::{
        INITIAL_BAR1, LFB_MEMORY_CONFIG, VGA_INIT0, VID_DESKTOP_OVERLAY_STRIDE,
        VID_DESKTOP_START_ADDR, VID_PROC_CFG,
    };

    #[test]
    fn the_codes_dwords_reach_a_voodoo_graphics_registers_as_the_bus_writes_them() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut ctx = JitCtx::new(0);
        cpu.bus.configure_voodoo(Some(crate::voodoo::Board::Max));
        let base = cpu.bus.voodoo.as_ref().unwrap().base().unwrap();
        let (cpu_ptr, ctx_ptr) = (&mut *cpu as *mut Cpu, &mut ctx as *mut JitCtx);
        // fbzMode (110h), which reads back the bits the chip has.
        assert_eq!(
            jit_dev_write(cpu_ptr, ctx_ptr, base + 0x110, 0xFFFF_0310, 4),
            0
        );
        assert_eq!(cpu.bus.read_32(base as usize + 0x110), 0x001F_0310);
        // A misaligned dword, as the bus splits it: the high half of
        // fbzMode and the low half of the register after it (lfbMode).
        jit_dev_write(cpu_ptr, ctx_ptr, base + 0x112, 0x0005_0007, 4);
        assert_eq!(cpu.bus.read_32(base as usize + 0x110) >> 16, 0x0007);
        // The bus's own way takes a dword outside the window, and every
        // dword of a Voodoo3, whose memory has ways of its own.
        assert!(cpu.bus.dword_to_voodoo(base as usize + 0x112, 0x0005_0007));
        assert!(!cpu.bus.dword_to_voodoo(base as usize - 4, 0));
        cpu.bus.configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        assert!(cpu.bus.voodoo_at(INITIAL_BAR1 as usize).is_some());
        assert!(!cpu.bus.dword_to_voodoo(INITIAL_BAR1 as usize, 0));
    }

    #[test]
    fn the_code_writes_a_voodoo3s_memory_and_counts_the_desktop_shown() {
        if !cfg!(target_arch = "x86_64") {
            return;
        }
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut ctx = JitCtx::new(0);
        card_state(&mut cpu, &mut ctx);
        assert_eq!(ctx.card_len, 0, "no card");
        cpu.bus.configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        // BAR1 tiled from 4 MB on.
        cpu.bus.voodoo_write_32(LFB_MEMORY_CONFIG, 0x400);
        card_state(&mut cpu, &mut ctx);
        assert_eq!((ctx.card_lo, ctx.card_len), (INITIAL_BAR1, 0x40_0000 - 3));
        let v = cpu.bus.voodoo.as_ref().unwrap();
        assert_eq!(Some(ctx.card_base), v.banshee_direct().map(|d| d.base));
        let pages = |ctx: &JitCtx| -> Vec<usize> {
            (0..ctx.card_map.len()).filter(|&p| ctx.card_map[p] & PAGE_WRITE != 0).collect()
        };
        assert_eq!(pages(&ctx), (0..0x400).collect::<Vec<_>>());
        assert_eq!(ctx.card_pages, ctx.card_map.as_ptr());
        // A desktop shown from 8000h, its rows 16 bytes apart: the code
        // writes its whole page and counts the writes for `cycles=auto`,
        // from the desktop's first byte; the page it has in part is the
        // bus's to write.
        cpu.bus.voodoo_write_32(VGA_INIT0, 0x0000_1140);
        cpu.bus.voodoo_write_32(VID_PROC_CFG, 0x0004_0081);
        cpu.bus.voodoo_write_32(VID_DESKTOP_OVERLAY_STRIDE, 0x10);
        cpu.bus.voodoo_write_32(VID_DESKTOP_START_ADDR, 0x8000);
        card_state(&mut cpu, &mut ctx);
        let (start, span) = cpu.bus.banshee().unwrap().desktop_memory();
        assert_eq!(start, 0x8000);
        assert!((0x1010..0x1FF0).contains(&span), "{span:#x} bytes");
        assert_eq!(
            pages(&ctx),
            (0..0x400).filter(|&p| p != 9).collect::<Vec<_>>()
        );
        let counted = |ctx: &JitCtx| -> Vec<usize> {
            let both = PAGE_COUNT | PAGE_SHOWN;
            (0..ctx.card_map.len())
                .filter(|&p| ctx.card_map[p] & both == both)
                .collect()
        };
        assert_eq!(counted(&ctx), [8]);
        assert_eq!(ctx.card_origin, 0x8000);
        // The start moved, as a flip moves it, to the memory's last page,
        // which has all of the desktop there is.
        cpu.bus.voodoo_write_32(VID_DESKTOP_START_ADDR, 0x3F_F000);
        card_state(&mut cpu, &mut ctx);
        assert_eq!(pages(&ctx), (0..0x400).collect::<Vec<_>>());
        assert_eq!(counted(&ctx), [0x3FF]);
        assert_eq!(ctx.card_origin, 0x3F_F000);
        // A recording for the OpenGL renderer hears of every write: the
        // code reads and writes a page itself once the card says the
        // page needs nothing else, after an access through the bus.
        cpu.bus.voodoo.as_mut().unwrap().set_mirror(true);
        card_state(&mut cpu, &mut ctx);
        assert_eq!(ctx.card_len, 0x40_0000 - 3);
        let open = |ctx: &JitCtx| -> Vec<usize> {
            let open = |p: &usize| ctx.card_map[*p] & (PAGE_READ | PAGE_WRITE) != 0;
            (0..ctx.card_map.len()).filter(open).collect()
        };
        assert!(open(&ctx).is_empty());
        assert!(ctx.card_map.iter().all(|&f| f & PAGE_RETRY != 0));
        let at = INITIAL_BAR1 + 0x2_0004;
        assert!(cpu.bus.write_banshee_linear(at as usize, 7, 4));
        card_granted(&mut cpu, &mut ctx, at);
        assert_eq!(ctx.card_map[0x20], PAGE_READ | PAGE_WRITE);
        assert_eq!(open(&ctx), [0x20]);
        // So is the desktop's page, whose writes the code counts.
        let shown = INITIAL_BAR1 + 0x3F_F004;
        assert!(cpu.bus.write_banshee_linear(shown as usize, 7, 4));
        card_granted(&mut cpu, &mut ctx, shown);
        let desktop = PAGE_COUNT | PAGE_SHOWN;
        assert_eq!(ctx.card_map[0x3FF], PAGE_READ | PAGE_WRITE | desktop);
        // The page's writes have to reach the texture units: they go
        // through the bus again, and the map is made again.
        let card = cpu.bus.voodoo.as_mut().unwrap();
        card.banshee_stamp_direct_writes();
        card_state(&mut cpu, &mut ctx);
        assert_eq!(ctx.card_map[0x20], PAGE_READ | PAGE_RETRY);
        assert_eq!(ctx.card_map[0x3FF], PAGE_READ | desktop | PAGE_RETRY);
        cpu.bus.voodoo.as_mut().unwrap().set_mirror(false);
        card_state(&mut cpu, &mut ctx);
        assert_eq!(pages(&ctx), (0..0x400).collect::<Vec<_>>());
        assert!(ctx.card_map.iter().all(|&f| f & PAGE_RETRY == 0));
    }

    /// A Voodoo3's answer stays while the count of changes does, and a
    /// change to a field of the bus's that `Bus::banshee_direct` reads
    /// takes it away at the next entry (`voodoo::watch`).
    #[test]
    fn a_kept_banshee_answer_goes_when_the_bus_changes() {
        if !cfg!(target_arch = "x86_64") {
            return;
        }
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut ctx = JitCtx::new(0);
        cpu.bus.configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        let banshee = |ctx: &JitCtx| matches!(ctx.card_key, Some(CardKey::Banshee(..)));
        card_state(&mut cpu, &mut ctx);
        assert!(banshee(&ctx));
        // Asking moves nothing, so the next entry keeps the answer.
        let epoch = crate::voodoo::watch::epoch();
        assert_eq!(ctx.banshee_epoch, Some(epoch));
        card_state(&mut cpu, &mut ctx);
        assert_eq!(crate::voodoo::watch::epoch(), epoch);
        assert!(banshee(&ctx));
        // A proof of an idle loop follows every access (`idle`).
        *cpu.bus.observe.on = true;
        card_state(&mut cpu, &mut ctx);
        assert!(!banshee(&ctx));
        assert_eq!(ctx.banshee_epoch, None);
        *cpu.bus.observe.on = false;
        card_state(&mut cpu, &mut ctx);
        assert!(banshee(&ctx));
        // The VESA frame buffer comes before the card on the bus: one
        // that starts below BAR1 and runs over it.
        let Some(CardKey::Banshee(bar1, _)) = ctx.card_key else {
            unreachable!()
        };
        let lfb = cpu.bus.vbe.lfb_base.replace(bar1 - 0x1000);
        card_state(&mut cpu, &mut ctx);
        assert!(!banshee(&ctx));
        *cpu.bus.vbe.lfb_base = lfb;
        card_state(&mut cpu, &mut ctx);
        assert!(banshee(&ctx));
    }

    /// Two machines on one thread share the count of changes
    /// (`voodoo::watch`): a change on one makes the other ask again, and
    /// each keeps its own answer.
    #[test]
    fn two_machines_on_a_thread_keep_their_own_answers() {
        if !cfg!(target_arch = "x86_64") {
            return;
        }
        let machine = || {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
            (cpu, JitCtx::new(0))
        };
        let (mut a, mut a_ctx) = machine();
        let (mut b, mut b_ctx) = machine();
        let banshee = |ctx: &JitCtx| matches!(ctx.card_key, Some(CardKey::Banshee(..)));
        card_state(&mut a, &mut a_ctx);
        card_state(&mut b, &mut b_ctx);
        assert!(banshee(&a_ctx) && banshee(&b_ctx));
        // B's change: B loses its answer, A asks again and keeps its own.
        *b.bus.observe.on = true;
        card_state(&mut a, &mut a_ctx);
        assert!(banshee(&a_ctx));
        assert_eq!(a_ctx.banshee_epoch, Some(crate::voodoo::watch::epoch()));
        card_state(&mut b, &mut b_ctx);
        assert!(!banshee(&b_ctx));
        // A's change doesn't give B an answer its own state rules out.
        *a.bus.observe.on = true;
        *a.bus.observe.on = false;
        card_state(&mut b, &mut b_ctx);
        assert!(!banshee(&b_ctx));
        card_state(&mut a, &mut a_ctx);
        assert!(banshee(&a_ctx));
    }
}
