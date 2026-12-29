//! The global heap: GlobalAlloc and its family, for 16-bit code. A block
//! is a range of the Win16 process's memory (from `State::heap`) with a
//! selector for each 64 KB of it. A fixed block's handle is its first
//! selector, a moveable one's that selector less one, as Windows 3.1 and
//! Wine make them; blocks never really move, so locking one only counts.
//! The arena entries are kept by the first selector's LDT index.
//!
//! Ported from Wine's krnl386 global.c (LGPL 2.1 or later, copyright
//! 1995 Alexandre Julliard).

use super::dos::PDB_OFFSET;
use super::ldt::{self, ACCESS_CODE, ACCESS_DATA};
use super::{State, resource, win16};
use crate::cpu::{Cpu, Seg};
use crate::dpmi::Context;
use crate::savestate::Since;
use crate::win32::shims::win31::gdi_heap;
use rust_dos_ne as ne;

/// GlobalAlloc's flags.
pub const GMEM_FIXED: u16 = 0x0000;
pub const GMEM_MOVEABLE: u16 = 0x0002;
pub const GMEM_ZEROINIT: u16 = 0x0040;
pub const GMEM_MODIFY: u16 = 0x0080;
pub const GMEM_DISCARDABLE: u16 = 0x0100;
pub const GMEM_DDESHARE: u16 = 0x2000;

/// The arena's flags.
pub const GA_MOVEABLE: u8 = 0x02;
pub const GA_DGROUP: u8 = 0x04;
pub const GA_DISCARDABLE: u8 = 0x08;
pub const GA_IPCSHARE: u8 = 0x10;

/// GlobalFlags' answer: discardable, discarded, and the lock count in the
/// low byte.
const GMEM_DISCARDED: u16 = 0x4000;

/// The largest block: 16 MB less 64 KB.
pub const MAX_ALLOC: u32 = 0x00FF_0000;

/// A block of the global heap.
#[derive(Clone, Debug, Default)]
pub struct Arena {
    /// Its linear address, 0 when it is discarded.
    pub base: u32,
    pub size: u32,
    pub handle: u16,
    /// The task or the module that owns it. A few blocks have the task's
    /// PSP instead: those FarSetOwner gave to a PDB.
    pub owner: u16,
    pub lock: u8,
    pub page_lock: u8,
    pub flags: u8,
    /// How many selectors it has.
    pub selectors: u16,
    /// Whether its memory is the system's (a module's code, a DOS block)
    /// rather than the heap's, so freeing it doesn't give it back.
    pub fixed_memory: bool,
    /// Which resource this block holds and how many loads still refer
    /// to it. Ordinary global blocks have no record.
    pub resource: Since<{ resource::REFS_SAVED }, Option<resource::Block>>,
    /// Whether `owner` is a word that FarSetOwner was given, the owner as
    /// Windows has it. For a block that a task allocated `owner` is the
    /// task's handle, where Windows has its PDB (`owner_word`).
    pub owner_given: Since<{ OWNER_GIVEN_SAVED }, bool>,
}

/// The W32 version that saves `Arena::owner_given`. The selectors of
/// WinG's bitmaps aren't blocks of the heap from it on
/// (`mend_wing_blocks`).
pub const OWNER_GIVEN_SAVED: u16 = 252;

/// The selector of a handle: a moveable block's handle is its selector
/// less one.
pub fn handle_to_sel(handle: u16) -> u16 {
    if handle == 0 { 0 } else { handle | 1 }
}

fn arena(state: &State, handle: u16) -> Option<&Arena> {
    let sel = handle_to_sel(handle);
    state.arena.get(&ldt::index(sel)).filter(|a| a.size != 0)
}

pub(super) fn arena_mut(state: &mut State, handle: u16) -> Option<&mut Arena> {
    let sel = handle_to_sel(handle);
    state
        .arena
        .get_mut(&ldt::index(sel))
        .filter(|a| a.size != 0)
}

/// Whether `sel` is one of a block's selectors, the first or a later one.
pub fn in_block(cpu: &Cpu, sel: u16) -> bool {
    let index = ldt::index(sel);
    let before = cpu.bus.win32.win16.arena.range(..=index).next_back();
    before.is_some_and(|(&first, a)| index - first < a.selectors.max(1))
}

/// The block whose handle or selector is `handle`.
pub fn get(cpu: &Cpu, handle: u16) -> Option<Arena> {
    arena(&cpu.bus.win32.win16, handle).cloned()
}

/// A global heap block's address and the unrounded bytes from this
/// tile. A selector rebased or resized by hand need not still match
/// what the arena says. Only a matching tile can use the arena's size
/// in place of its descriptor's rounded limit.
pub(super) fn heap_tile(cpu: &Cpu, sel: u16, base: u32, limit: u32) -> Option<(u32, u32)> {
    let index = ldt::index(sel);
    let (&first, a) = cpu.bus.win32.win16.arena.range(..=index).next_back()?;
    let tile = index - first;
    if a.base == 0 || a.fixed_memory || tile >= a.selectors {
        return None;
    }
    let offset = u32::from(tile) * 0x1_0000;
    let len = a.size.checked_sub(offset)?;
    if len == 0 || a.base.checked_add(offset)? != base {
        return None;
    }
    let expected = ldt::limit_of(ldt::segment(0, len - 1, ldt::ACCESS_DATA));
    (expected == limit).then_some((a.base, len))
}

/// Make a block of the `size` bytes at `base` (taken by the caller),
/// with its selectors: code (`code`) or data. Its handle.
pub fn create_block(
    cpu: &mut Cpu,
    flags: u16,
    base: u32,
    size: u32,
    owner: u16,
    code: bool,
    fixed_memory: bool,
) -> Option<u16> {
    let count = ldt::tiles(size);
    let sel = cpu.bus.win32.win16.ldt.alloc(count)?;
    let system = win16(cpu).system;
    let access = if code { ACCESS_CODE } else { ACCESS_DATA };
    if base == 0 {
        // A discarded block: selectors that aren't present.
        for i in 0..count {
            ldt::write(
                cpu,
                system,
                sel + i * ldt::AHINCR,
                ldt::segment(0, 0, access & !0x80),
            );
        }
    } else {
        ldt::set_block(cpu, system, sel, base, size, access, false);
    }
    let handle = if flags & GMEM_MOVEABLE != 0 {
        sel - 1
    } else {
        sel
    };
    let mut aflags = (flags as u8) & GA_MOVEABLE;
    if flags & GMEM_DISCARDABLE != 0 {
        aflags |= GA_DISCARDABLE;
    }
    if flags & GMEM_DDESHARE != 0 {
        aflags |= GA_IPCSHARE;
    }
    if !code {
        aflags |= GA_DGROUP;
    }
    cpu.bus.win32.win16.arena.insert(
        ldt::index(sel),
        Arena {
            base,
            size: size.max(1),
            handle,
            owner,
            lock: 0,
            page_lock: 0,
            flags: aflags,
            selectors: count,
            fixed_memory,
            resource: Default::default(),
            owner_given: Default::default(),
        },
    );
    super::thhook::note(cpu, ldt::index(sel));
    Some(handle)
}

/// Take `size` bytes of the heap's memory: its address.
pub fn take_memory(cpu: &mut Cpu, size: u32) -> Option<u32> {
    let pid = cpu.bus.win32.win16.pid;
    let mut heap = std::mem::take(&mut cpu.bus.win32.win16.heap);
    let at = super::with_win16(cpu, pid, |p, bus| heap.alloc(&mut p.memory, bus, size));
    cpu.bus.win32.win16.heap = heap;
    at.flatten()
}

/// Give back the memory `take_memory` gave at `base`. False when it
/// didn't.
pub fn give_memory(cpu: &mut Cpu, base: u32) -> bool {
    if base == 0 || !cpu.bus.win32.win16.heap.free_keeping_bytes(base) {
        return false;
    }
    super::flat::release_block(cpu, base);
    true
}

fn zero(cpu: &mut Cpu, base: u32, len: u32) {
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| {
        p.memory.write(bus, base, &vec![0; len as usize]);
    });
}

fn copy(cpu: &mut Cpu, from: u32, to: u32, len: u32) {
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| {
        if let Some(bytes) = crate::win32::loader::peek(bus, &p.memory, from, len as usize) {
            p.memory.write(bus, to, &bytes);
        }
    });
}

/// GlobalAlloc for `owner`: a block of `size` bytes, its handle or 0.
pub fn alloc(cpu: &mut Cpu, flags: u16, size: u32, owner: u16, code: bool) -> u16 {
    if size == 0 {
        return create_block(cpu, flags, 0, 1, owner, code, false).unwrap_or(0);
    }
    // Windows 98 SE gives up to 16 MB less 64 KB, GlobalCompact's
    // largest block, and a size just below it rounded up to that
    // (fixtures/probe-win16-memmaninfo).
    if size > MAX_ALLOC {
        return 0;
    }
    let size = (size + 0x1F) & !0x1F;
    let Some(base) = take_memory(cpu, size) else {
        return 0;
    };
    match create_block(cpu, flags, base, size, owner, code, false) {
        Some(handle) => {
            if flags & GMEM_ZEROINIT != 0 {
                zero(cpu, base, size);
            }
            handle
        }
        None => {
            give_memory(cpu, base);
            0
        }
    }
}

/// Free a block's selectors and arena entry, and its memory unless it is
/// the system's. Whether it was a block.
pub fn free(cpu: &mut Cpu, handle: u16) -> bool {
    let sel = handle_to_sel(handle);
    let Some(a) = arena(&cpu.bus.win32.win16, handle).cloned() else {
        return false;
    };
    // A local heap in it goes with it.
    super::local::forget(cpu, sel);
    let state = &mut cpu.bus.win32.win16;
    state.arena.remove(&ldt::index(sel));
    super::shapes::freed(state, sel);
    state.ldt.free(sel, a.selectors);
    if let Some(block) = a.resource.0 {
        resource::rebind(state, block.origin().0, a.handle, None);
    }
    super::thhook::note(cpu, ldt::index(sel));
    let system = win16(cpu).system;
    for i in 0..a.selectors {
        ldt::write(cpu, system, sel + i * ldt::AHINCR, 0);
    }
    if !a.fixed_memory {
        give_memory(cpu, a.base);
    }
    true
}

/// GlobalReAlloc: the block's handle afterwards, or 0.
pub fn realloc(cpu: &mut Cpu, handle: u16, size: u32, flags: u16) -> u16 {
    if handle == 0 {
        return 0;
    }
    let Some(a) = get(cpu, handle) else {
        return 0;
    };
    let sel = handle_to_sel(handle);
    let system = win16(cpu).system;
    let desc = ldt::read(cpu, system, sel);
    let code = desc >> 43 & 1 != 0;
    let big = ldt::is_big(desc);
    let access = if code { ACCESS_CODE } else { ACCESS_DATA };

    // Discard the block. The lock count decides, whatever page locks there
    // are: Windows 98 SE discards one whose page lock GlobalUnWire took from
    // the count ("a page lock with a count of 0" in
    // fixtures/probe-win16-globalunwire). None of the page locks is left once
    // the block is made anew ("two page locks kept" there).
    if size == 0 && flags & GMEM_MOVEABLE != 0 && flags & GMEM_MODIFY == 0 {
        if a.flags & GA_MOVEABLE == 0
            || a.flags & GA_DISCARDABLE == 0
            || a.lock > 0
        {
            return 0;
        }
        if !a.fixed_memory {
            give_memory(cpu, a.base);
        }
        // Every tile of a huge block, so none still reaches the memory.
        for i in 0..a.selectors {
            let tile = sel + i * ldt::AHINCR;
            ldt::write(cpu, system, tile, ldt::segment(0, 0, access & !0x80));
        }
        if let Some(a) = arena_mut(&mut cpu.bus.win32.win16, handle) {
            a.base = 0;
            a.page_lock = 0;
        }
        return handle;
    }
    let limit = if a.base == 0 && a.resource.is_some() {
        MAX_ALLOC
    } else {
        MAX_ALLOC - 0x20
    };
    if size > limit {
        return 0;
    }
    let size = if size == 0 {
        0x20
    } else {
        (size + 0x1F) & !0x1F
    };

    if flags & GMEM_MODIFY != 0 {
        let a = arena_mut(&mut cpu.bus.win32.win16, handle).expect("the block");
        a.flags = (a.flags & GA_DGROUP) | (flags as u8 & GA_MOVEABLE);
        if flags & GMEM_DISCARDABLE != 0 {
            a.flags |= GA_DISCARDABLE;
        }
        return handle;
    }
    if a.base != 0 && size == a.size {
        return handle;
    }

    // The memory: in place if the heap can, else a new block and a copy.
    let in_place = a.base != 0
        && !a.fixed_memory
        && super::with_win16_heap(cpu, |heap, memory, bus| {
            heap.resize_in_place_keeping_bytes(memory, bus, a.base, size)
        });
    let base = if in_place {
        a.base
    } else {
        let Some(base) = take_memory(cpu, size) else {
            return 0;
        };
        if a.base != 0 {
            copy(cpu, a.base, base, a.size.min(size));
        }
        base
    };
    // The old memory goes back to the heap once the selectors are
    // there, so a failure below leaves the block as it was.
    let moved = !in_place && a.base != 0 && !a.fixed_memory;
    if size > a.size && flags & GMEM_ZEROINIT != 0 {
        zero(cpu, base + a.size.min(size), size - a.size.min(size));
    }

    // The selectors: more of them in a row for a block that grew past a
    // 64 KB boundary, in place when the entries after it are free.
    let old_count = a.selectors;
    let count = ldt::tiles(size);
    let state = &mut cpu.bus.win32.win16;
    let mut new_sel = sel;
    if count > old_count {
        if state
            .ldt
            .free_after(sel + (old_count - 1) * ldt::AHINCR, count - old_count)
        {
            state
                .ldt
                .take_after(sel + (old_count - 1) * ldt::AHINCR, count - old_count);
        } else {
            let Some(s) = state.ldt.alloc(count) else {
                if !in_place {
                    give_memory(cpu, base);
                }
                return 0;
            };
            state.ldt.free(sel, old_count);
            new_sel = s;
        }
    } else if count < old_count {
        state.ldt.free(sel + count * ldt::AHINCR, old_count - count);
        for i in count..old_count {
            ldt::write_desc(cpu, system, sel + i * ldt::AHINCR, 0);
        }
    }
    if new_sel != sel {
        for i in 0..old_count {
            ldt::write(cpu, system, sel + i * ldt::AHINCR, 0);
        }
    }
    if moved {
        give_memory(cpu, a.base);
    }
    ldt::set_block(cpu, system, new_sel, base, size, access, big);
    let state = &mut cpu.bus.win32.win16;
    let mut entry = state.arena.remove(&ldt::index(sel)).expect("the block");
    entry.base = base;
    entry.size = size;
    entry.selectors = count;
    // Its memory is the heap's now, grown in place or moved.
    entry.fixed_memory = false;
    entry.handle = if entry.flags & GA_MOVEABLE != 0 {
        new_sel - 1
    } else {
        new_sel
    };
    let handle = entry.handle;
    if handle != a.handle && let Some(block) = entry.resource.0 {
        resource::rebind(state, block.origin().0, a.handle, Some(handle));
    }
    state.arena.insert(ldt::index(new_sel), entry);
    super::thhook::note(cpu, ldt::index(sel));
    super::thhook::note(cpu, ldt::index(new_sel));
    handle
}

/// LockResource cannot replace the handle it was given. If the block
/// was shrunk before it was discarded, its tiles can only grow in
/// place. Leave it discarded if there is no room.
pub(super) fn restore_resource(cpu: &mut Cpu, a: &Arena, size: u32) -> u16 {
    if size > MAX_ALLOC || a.flags & GA_MOVEABLE == 0 {
        return 0;
    }
    let count = ldt::tiles(size.next_multiple_of(32));
    let end = handle_to_sel(a.handle) + (a.selectors - 1) * ldt::AHINCR;
    if count > a.selectors && !cpu.bus.win32.win16.ldt.free_after(end, count - a.selectors) {
        return 0;
    }
    realloc(cpu, a.handle, size, GMEM_MOVEABLE)
}

/// GlobalLock: the block's selector (with offset 0), or 0 for a block
/// that is discarded or isn't one. A count of 255 goes to 0, as
/// GlobalPageLock's does ("discardable at 255" in
/// fixtures/probe-win16-globalunwire).
pub fn lock(cpu: &mut Cpu, handle: u16) -> u16 {
    match arena_mut(&mut cpu.bus.win32.win16, handle) {
        Some(a) if a.base != 0 => {
            a.lock = a.lock.wrapping_add(1);
            handle_to_sel(handle)
        }
        _ => 0,
    }
}

/// GlobalFix's and LockSegment's lock, which leaves a count of 255.
pub fn fix(cpu: &mut Cpu, handle: u16) {
    if let Some(a) = arena_mut(&mut cpu.bus.win32.win16, handle)
        && a.base != 0
    {
        a.lock = a.lock.saturating_add(1);
    }
}

/// Take one from the lock count: the locks left, 0 for no block. A count
/// of 255 stays, and is none left.
pub fn unlock(cpu: &mut Cpu, handle: u16) -> u8 {
    match arena_mut(&mut cpu.bus.win32.win16, handle) {
        Some(a) if a.lock == 0xFF => 0,
        Some(a) => {
            a.lock = a.lock.saturating_sub(1);
            a.lock
        }
        None => 0,
    }
}

/// GlobalPageLock: the block's page locks with this one, which adds to
/// the lock count too (fixtures/probe-win16-globalunwire). 0 for a block
/// that is discarded or isn't one, and for a selector that starts none.
/// 255 page locks are the most a block has: one more gives 0 and adds
/// nothing.
pub fn page_lock(cpu: &mut Cpu, handle: u16) -> u8 {
    match arena_mut(&mut cpu.bus.win32.win16, handle) {
        Some(a) if a.base != 0 && a.page_lock < 0xFF => {
            a.page_lock += 1;
            a.lock = a.lock.wrapping_add(1);
            a.page_lock
        }
        _ => 0,
    }
}

/// GlobalPageUnlock: the page locks left. With none it does nothing. With
/// one that GlobalUnWire took from the lock count before, the count goes
/// from 0 to 255 ("GLOBALPAGEUNLOCK 0/00FF" in
/// fixtures/probe-win16-globalunwire). A discarded block's count stays.
pub fn page_unlock(cpu: &mut Cpu, handle: u16) -> u8 {
    match arena_mut(&mut cpu.bus.win32.win16, handle) {
        Some(a) if a.base != 0 && a.page_lock > 0 => {
            a.page_lock -= 1;
            a.lock = a.lock.wrapping_sub(1);
            a.page_lock
        }
        _ => 0,
    }
}

/// GlobalSize: the block's size, 0 for a handle that isn't one.
pub fn size(cpu: &Cpu, handle: u16) -> u32 {
    arena(&cpu.bus.win32.win16, handle).map_or(0, |a| if a.base == 0 { 0 } else { a.size })
}

/// GlobalFlags.
pub fn flags(cpu: &Cpu, handle: u16) -> u16 {
    let Some(a) = arena(&cpu.bus.win32.win16, handle) else {
        return 0;
    };
    let mut flags = a.lock as u16;
    if a.flags & GA_DISCARDABLE != 0 {
        flags |= GMEM_DISCARDABLE;
    }
    if a.base == 0 {
        flags |= GMEM_DISCARDED;
    }
    flags
}

/// What KERNEL's functions for loaders leave in CX for an empty block:
/// the high byte of its flags as GlobalFlags gives them on Windows 98 SE,
/// where a discardable code segment has 0800h too
/// (fixtures/probe-win16-loader-registers). None for a block that has
/// memory, and for none.
pub fn empty_flags(cpu: &Cpu, handle: u16) -> Option<u16> {
    let a = arena(&cpu.bus.win32.win16, handle).filter(|a| a.base == 0)?;
    let mut flags = GMEM_DISCARDED;
    if a.flags & GA_DISCARDABLE != 0 {
        flags |= GMEM_DISCARDABLE;
        if a.flags & GA_DGROUP == 0 {
            flags |= 0x0800;
        }
    }
    Some(flags >> 8)
}

/// GlobalHandle: the handle of the block whose selector is `sel`, or 0.
pub fn handle_of(cpu: &Cpu, sel: u16) -> u16 {
    arena(&cpu.bus.win32.win16, sel).map_or(0, |a| a.handle)
}

/// The word that Windows has as the owner of `a`: a live task's PDB for
/// the blocks the task allocated, whose `Arena::owner` is its handle. A
/// task's database is its own.
fn owner_word(state: &State, a: &Arena) -> u16 {
    if *a.owner_given || a.owner == a.handle {
        return a.owner;
    }
    super::live_task(state, a.owner).map_or(a.owner, |t| state.tasks[t].psp)
}

/// Free the blocks whose owner is the word `owner`, as a module's end
/// does. Whatever has that selector now, it is only the word that counts
/// (fixtures/probe-win16-task-psp).
pub fn free_owned(cpu: &mut Cpu, owner: u16) {
    if owner != 0 {
        free_where(cpu, |state, a| owner_word(state, a) == owner);
    }
}

/// GlobalFreeAll(owner): `free_owned`, but for what the tasks run on,
/// which are blocks of the heap here: their databases, their environments,
/// their stacks and the views of GDI's heap (`gdi_heap`). A program goes
/// on after GlobalFreeAll(0) on Windows 98 SE, with its database and its
/// open files (fixtures/probe-win16-task-psp). Keeping the others, and the
/// PDB, is rust-dos's own choice (#5419).
pub fn free_all(cpu: &mut Cpu, owner: u16) {
    if owner == 0 {
        return;
    }
    let state = &cpu.bus.win32.win16;
    let mut kept = gdi_heap::blocks(cpu);
    kept.push(ldt::index(Context::of(cpu).seg[Seg::SS as usize]));
    for t in state.tasks.iter().filter(|t| t.exit_code.is_none()) {
        kept.extend([t.handle, t.stack16.0].map(ldt::index));
        if let Some(a) = arena(state, t.handle) {
            let environment = super::read_16(cpu, a.base + PDB_OFFSET + 0x2C);
            kept.push(ldt::index(environment));
        }
    }
    free_where(cpu, |state, a| {
        owner_word(state, a) == owner && !kept.contains(&ldt::index(a.handle))
    });
}

/// Free the blocks that `which` picks.
fn free_where(cpu: &mut Cpu, which: impl Fn(&State, &Arena) -> bool) {
    let state = &cpu.bus.win32.win16;
    let handles: Vec<u16> = state
        .arena
        .values()
        .filter(|a| a.size != 0 && which(state, a))
        .map(|a| a.handle)
        .collect();
    for h in handles {
        free(cpu, h);
    }
}

/// Whether an ordinary clipboard block was given to the system.
pub(super) fn clipboard_owned(cpu: &Cpu, handle: u16) -> bool {
    arena(&cpu.bus.win32.win16, handle)
        .is_some_and(|block| block.owner == 0 && *block.owner_given && block.size != 0)
}

/// FarSetOwner(handle, owner).
pub fn give(cpu: &mut Cpu, handle: u16, owner: u16) {
    if let Some(a) = arena_mut(&mut cpu.bus.win32.win16, handle) {
        a.owner = owner;
        *a.owner_given = true;
    }
}

/// Free the blocks of the ending task whose database is `tdb` and whose
/// PDB is `psp`: those it allocated and those FarSetOwner gave its PDB.
/// One that FarSetOwner gave its database stays allocated, as on Windows
/// 98 SE (fixtures/probe-win16-task-psp).
pub fn free_task_owned(cpu: &mut Cpu, tdb: u16, psp: u16) {
    free_where(cpu, |_, a| a.owner == psp || a.owner == tdb && !*a.owner_given);
}

/// The selectors of WinG's bitmaps were blocks of the heap, the task's
/// PDB's, in the states saved before version `OWNER_GIVEN_SAVED`. They
/// aren't in the heap now (`misc::wing_bits`). `bits_of` gives a bitmap's
/// bits. A record whose block isn't at them is of a bitmap that is gone,
/// or of a selector that is another block's since, and goes.
pub(crate) fn mend_wing_blocks(state: &mut State, bits_of: impl Fn(u32) -> Option<u32>) {
    let State {
        arena,
        wing_bitmaps,
        ..
    } = state;
    wing_bitmaps.retain(|&(bitmap, pointer)| {
        let index = ldt::index((pointer >> 16) as u16);
        let bits = bits_of(bitmap);
        let theirs = bits.is_some() && arena.get(&index).map(|a| a.base) == bits;
        if theirs {
            arena.remove(&index);
        }
        theirs
    });
}

// TOOLHELP's walk of the heap.

/// GLOBALENTRY's wType: what a block holds.
pub const GT_UNKNOWN: u16 = 0;
pub const GT_DGROUP: u16 = 1;
pub const GT_DATA: u16 = 2;
pub const GT_CODE: u16 = 3;
pub const GT_TASK: u16 = 4;
pub const GT_RESOURCE: u16 = 5;
pub const GT_MODULE: u16 = 6;
pub const GT_FREE: u16 = 7;

/// A block or a free piece of the heap as TOOLHELP describes it in a
/// GLOBALENTRY.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeapItem {
    /// Its linear address and size: 0 and 0 for a discarded block.
    pub address: u32,
    pub size: u32,
    /// Its handle, 0 for a free piece.
    pub handle: u16,
    pub lock: u16,
    pub page_lock: u16,
    /// Its owner: the task for the blocks a task allocated, else the
    /// module that owns it.
    pub owner: u16,
    /// Whether a task owns it (GF_PDB_OWNER: Windows 3.1's KERNEL has the
    /// task's PDB as the owner, and TOOLHELP gives the task).
    pub pdb_owner: bool,
    /// The arena's flags (GA_), the low byte of wFlags.
    pub flags: u8,
    /// Whether the block has a local heap.
    pub heap_present: bool,
    /// Its wType and wData: the segment's number for a module's segment,
    /// the resource's type (its GD_ value) for a resource.
    pub kind: u16,
    pub data: u16,
    /// Whether it is on the LRU list: present and discardable.
    pub lru: bool,
}

/// A block or a free piece in the walk of the heap: where it is and
/// which of TOOLHELP's lists it is on, without the rest of what
/// `HeapItem` tells, which takes longer to find out.
#[derive(Clone, Copy, Debug)]
pub struct HeapPlace {
    pub address: u32,
    pub size: u32,
    /// The block's handle, 0 for a free piece.
    pub handle: u16,
    /// Whether it is on the LRU list: a present, discardable block.
    pub lru: bool,
}

impl HeapPlace {
    pub fn is_free(&self) -> bool {
        self.handle == 0
    }
}

/// What TOOLHELP tells of the block whose handle or selector is
/// `handle`, or None when it isn't one.
pub fn heap_item(cpu: &Cpu, handle: u16) -> Option<HeapItem> {
    arena(&cpu.bus.win32.win16, handle).map(|a| describe(cpu, a))
}

/// What TOOLHELP tells of `place`, a place of `heap_places`.
pub fn place_item(cpu: &Cpu, place: &HeapPlace) -> HeapItem {
    let block = (!place.is_free())
        .then(|| arena(&cpu.bus.win32.win16, place.handle))
        .flatten();
    match block {
        Some(a) => describe(cpu, a),
        None => HeapItem {
            address: place.address,
            size: place.size,
            kind: GT_FREE,
            ..HeapItem::default()
        },
    }
}

/// The heap as GlobalFirst and GlobalNext walk it: its blocks and the
/// free pieces between them, in address order. Discarded blocks have no
/// memory, so they aren't in it.
pub fn heap_places(cpu: &Cpu) -> Vec<HeapPlace> {
    let state = &cpu.bus.win32.win16;
    let mut places: Vec<HeapPlace> = state
        .arena
        .values()
        .filter(|a| a.size != 0 && a.base != 0)
        .map(|a| HeapPlace {
            address: a.base,
            size: a.size,
            handle: a.handle,
            lru: a.flags & GA_DISCARDABLE != 0,
        })
        .collect();
    let mut after = None;
    while let Some((at, len, free)) = state.heap.piece_after(after) {
        after = Some(at);
        if free {
            places.push(HeapPlace {
                address: at,
                size: len,
                handle: 0,
                lru: false,
            });
        }
    }
    places.sort_by_key(|p| p.address);
    places
}

fn describe(cpu: &Cpu, a: &Arena) -> HeapItem {
    let state = &cpu.bus.win32.win16;
    let sel = handle_to_sel(a.handle);
    // TOOLHELP gives the task for the blocks its PDB owns, also when bit 0
    // of the word is clear (fixtures/probe-win16-task-psp).
    let word = owner_word(state, a);
    let task = state
        .tasks
        .iter()
        .find(|t| t.exit_code.is_none() && word != 0 && t.psp | 3 == word | 3);
    let (kind, data) = kind_of(cpu, a);
    HeapItem {
        address: a.base,
        size: if a.base == 0 { 0 } else { a.size },
        handle: a.handle,
        lock: a.lock as u16,
        page_lock: a.page_lock as u16,
        owner: task.map_or(word, |t| t.handle),
        pdb_owner: task.is_some(),
        flags: a.flags,
        heap_present: state.local_heaps.iter().any(|h| h.sel | 3 == sel | 3),
        kind,
        data,
        lru: a.base != 0 && a.flags & GA_DISCARDABLE != 0,
    }
}

/// A block's wType and wData, from what has it: a task's database, a
/// module's database, one of a module's segments or an instance's copy
/// of its automatic data segment, or a resource LoadResource loaded.
/// The blocks programs allocate are GT_UNKNOWN, as Windows 3.1 has them.
fn kind_of(cpu: &Cpu, a: &Arena) -> (u16, u16) {
    let state = &cpu.bus.win32.win16;
    if super::live_task(state, a.handle).is_some() {
        return (GT_TASK, 0);
    }
    if state.modules.iter().any(|m| m.handle == a.handle) {
        return (GT_MODULE, 0);
    }
    if let Some(resource) = a.resource.0 {
        let (module, id) = resource.origin();
        let kind = state.modules.iter().find(|m| m.handle == module);
        return (GT_RESOURCE, kind.map_or(0, |m| resource_type(m, id)));
    }
    let Some(m) = state.modules.iter().find(|m| m.handle == a.owner) else {
        return (GT_UNKNOWN, 0);
    };
    let sel = handle_to_sel(a.handle);
    let dgroup = m
        .segments
        .iter()
        .position(|s| s.handle == m.dgroup && s.handle != 0);
    let count = m.segments.len().min(u8::MAX as usize) as u8;
    let number = (1..=count).find(|&n| super::module::segment_selector(cpu, m, n) == Some(sel));
    if let Some(n) = number {
        let kind = if dgroup == Some(n as usize - 1) {
            GT_DGROUP
        } else if m.segments[n as usize - 1].flags & ne::SEG_DATA != 0 {
            GT_DATA
        } else {
            GT_CODE
        };
        return (kind, n as u16);
    }
    if let Some(i) = dgroup
        && state.tasks.iter().any(|t| t.instance == a.handle)
    {
        return (GT_DGROUP, i as u16 + 1);
    }
    (GT_UNKNOWN, 0)
}

/// The GD_ value of the resource `hrsrc` of `m`: its type's number for
/// the types Windows numbers (1 to 15), else GD_USERDEFINED, 0.
fn resource_type(m: &super::Module16, hrsrc: u16) -> u16 {
    let Ok(parsed) = ne::Module::parse(&m.file) else {
        return 0;
    };
    match super::resource::type_of(&parsed, hrsrc).map(|t| &t.type_id) {
        Some(ne::ResId::Int(n)) if *n <= 15 => *n,
        _ => 0,
    }
}

crate::state_fields!(Arena {
    base,
    size,
    handle,
    owner,
    lock,
    page_lock,
    flags,
    selectors,
    fixed_memory,
    resource,
    owner_given
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win16::Task16;
    use crate::win16::flat::tests::alias_machine;

    /// The owner of a block is the word FarSetOwner was given, or the PDB
    /// of the task that allocated it, whatever has that selector later:
    /// a block given to a task's database outlives the task, and goes with
    /// GlobalFreeAll of that word, a later task whose PDB has it, or a
    /// module whose database has it (fixtures/probe-win16-task-psp).
    #[test]
    fn a_blocks_owner_is_the_word_it_was_given() {
        // Selectors past those the blocks below get.
        const DATABASE: u16 = 0x1007;
        const PDB: u16 = 0x100F;
        const LATER: u16 = 0x1017;
        let mut cpu = alias_machine();
        let cpu = &mut *cpu;
        let block = |cpu: &mut Cpu, owner| {
            create_block(cpu, GMEM_FIXED, 0x1_0000, 1024, owner, false, true).unwrap()
        };
        let shown = |cpu: &Cpu, h| heap_item(cpu, h).map(|i| (i.owner, i.pdb_owner));
        let task = |handle, psp| Task16 { handle, psp, ..Task16::default() };

        cpu.bus.win32.win16.tasks = vec![task(DATABASE, PDB)];
        let plain = block(cpu, DATABASE);
        let to_pdb = block(cpu, DATABASE);
        give(cpu, to_pdb, PDB);
        let given = block(cpu, DATABASE);
        give(cpu, given, DATABASE);
        for h in [plain, to_pdb] {
            assert_eq!(shown(cpu, h), Some((DATABASE, true)));
        }
        assert_eq!(shown(cpu, given), Some((DATABASE, false)));
        // GlobalFreeAll of the PDB: what the task allocated goes too, but
        // not its database, which is its own owner.
        let database = block(cpu, DATABASE);
        cpu.bus.win32.win16.tasks[0].handle = database;
        arena_mut(&mut cpu.bus.win32.win16, database).unwrap().owner = database;
        assert_eq!(shown(cpu, database), Some((database, false)));
        free_all(cpu, database);
        cpu.bus.win32.win16.tasks[0].handle = DATABASE;
        free_all(cpu, PDB);
        assert_eq!(shown(cpu, database), Some((database, false)));
        assert_eq!([plain, to_pdb].map(|h| shown(cpu, h)), [None, None]);
        assert_eq!(shown(cpu, given), Some((DATABASE, false)));

        cpu.bus.win32.win16.tasks[0].exit_code = Some(0);
        free_task_owned(cpu, DATABASE, PDB);
        assert_eq!(shown(cpu, given), Some((DATABASE, false)));

        // A later task with the database's selector for its own database.
        cpu.bus.win32.win16.tasks.push(task(DATABASE, LATER));
        let own = block(cpu, DATABASE);
        cpu.bus.win32.win16.tasks[1].exit_code = Some(0);
        free_task_owned(cpu, DATABASE, LATER);
        assert_eq!(shown(cpu, own), None);
        assert_eq!(shown(cpu, given), Some((DATABASE, false)));

        // One whose PDB has it.
        cpu.bus.win32.win16.tasks.push(task(LATER, DATABASE));
        assert_eq!(shown(cpu, given), Some((LATER, true)));
        cpu.bus.win32.win16.tasks[2].exit_code = Some(0);
        free_task_owned(cpu, LATER, DATABASE);
        assert_eq!(shown(cpu, given), None);

        // GlobalFreeAll of the word, or a module's end, when no task has it.
        let given = block(cpu, LATER);
        give(cpu, given, DATABASE);
        free_owned(cpu, DATABASE);
        assert_eq!(shown(cpu, given), None);
    }

    /// Loading an older state takes a WinG bitmap's selector out of the
    /// heap, and leaves a block that has the selector of a bitmap whose
    /// record is stale.
    #[test]
    fn an_older_states_wing_selectors_leave_the_heap() {
        let mut cpu = alias_machine();
        let cpu = &mut *cpu;
        let mut block = |base| create_block(cpu, GMEM_FIXED, base, 1024, 0, false, true).unwrap();
        let [bitmaps, reused, deleted] = [0x1_0000, 0x2_0000, 0x3_0000].map(&mut block);
        let state = &mut cpu.bus.win32.win16;
        let pointer = |handle: u16| u32::from(handle_to_sel(handle)) << 16;
        state.wing_bitmaps = vec![
            (1, pointer(bitmaps)),
            (2, pointer(reused)),
            (3, pointer(deleted)),
        ];
        mend_wing_blocks(state, |bitmap| match bitmap {
            1 => Some(0x1_0000),
            2 => Some(0x9_0000),
            _ => None,
        });
        assert_eq!(state.wing_bitmaps, [(1, pointer(bitmaps))]);
        assert!(arena(state, bitmaps).is_none());
        assert!(arena(state, reused).is_some() && arena(state, deleted).is_some());
    }
}
