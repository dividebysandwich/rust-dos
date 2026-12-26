//! VMM's system heap and lists, for a program's level 0 code: the
//! services _HeapAllocate, _HeapReAllocate, _HeapFree and _HeapGetSize,
//! and List_Create to List_Remove_First (`system::vxd_service`).
//!
//! Everything they keep is in guest memory, so a save state holds it
//! with the process's memory. The heap is a region of the system arena,
//! reserved at the first allocation and committed as it grows. The
//! system block's `HEAP_ROOT` dword has its address, 0 until then.
//!
//! What they do follows Windows 98 SE's, as a level 0 probe showed it
//! (`tests/win32/data/vmm-heap-lists-win98.txt`):
//!
//! - A block's size is rounded up to 16 bytes, which _HeapGetSize gives,
//!   and its address is a multiple of 16. A block reused after
//!   _HeapFree keeps what was there, unless HEAPZEROINIT asks for zeros.
//!   _HeapFree returns 1.
//! - _HeapReAllocate keeps a block that gets smaller where it is, and
//!   moves one that grows.
//! - A list's handle points to its first node's address, and each node's
//!   next node is the dword before it. A node given back with
//!   List_Deallocate is the next one List_Allocate gives.

use super::memory::{PAGE, USER, WRITABLE};
use super::{Context, EAX, ECX, ESI};
use crate::cpu::{Cpu, alu};

/// The heap's region in the system arena: its length, and how much of
/// it is committed at a time.
const HEAP_LEN: u32 = 4 << 20;
const COMMIT_STEP: u32 = 16 * PAGE;

/// The heap's own header, at its start: its signature, the end of what
/// is committed, the end of what blocks were cut from (`top`) and the
/// first free block, the free blocks in the order of their addresses.
const HEAP_SIGNATURE: u32 = 0x5048_4D56; // "VMHP"
const HEAP_COMMITTED: u32 = 4;
const HEAP_TOP: u32 = 8;
const HEAP_FREE: u32 = 12;
const HEAP_HEADER: u32 = 16;

/// A block's header, the 16 bytes before it: its size (a multiple of
/// 16), whether it is in use, and for a free block the next free one.
const HEADER: u32 = 16;
const BLOCK_SIZE: u32 = 0;
const BLOCK_STATE: u32 = 4;
const BLOCK_NEXT: u32 = 8;
const IN_USE: u32 = 0x4B4C_4256; // "VBLK"
const FREE: u32 = 0x4545_5246; // "FREE"

/// _HeapAllocate's and _HeapReAllocate's flags (VMM.INC): zeros for a
/// new block, and for the bytes a reallocation adds; zeros for the
/// whole of a reallocated block; and no copy of the old block's bytes.
const HEAPZEROINIT: u32 = 0x01;
const HEAPZEROREINIT: u32 = 0x02;
const HEAPNOCOPY: u32 = 0x04;

/// The heap's address, None until the first allocation makes it. The
/// system arena is open to level 3, so a program can write over the
/// heap and the system block's dword: an address there that doesn't
/// lead to the heap's signature counts as none, and the heap's own
/// addresses and sizes are checked before they are used
/// (`checked_block`).
fn root(cpu: &mut Cpu) -> Option<u32> {
    let heap = cpu.bus.guest_read_32(super::system::HEAP_ROOT_AT);
    if heap == 0 || heap.checked_add(HEAP_LEN + HEADER).is_none() {
        return None;
    }
    (cpu.bus.guest_read_32(heap) == HEAP_SIGNATURE).then_some(heap)
}

/// The address of the heap, made at the first call.
fn heap(cpu: &mut Cpu) -> Option<u32> {
    if let Some(heap) = root(cpu) {
        return Some(heap);
    }
    let root = super::system::HEAP_ROOT_AT;
    let heap = super::with_process(cpu, |p, bus| {
        let memory = &mut p.memory;
        let (lo, hi) = super::vxdldr::arena();
        let heap = memory.reserve(None, HEAP_LEN, lo, hi)?;
        if memory
            .commit(bus, heap, COMMIT_STEP, USER | WRITABLE)
            .is_none()
        {
            memory.release_region(bus, heap);
            return None;
        }
        Some(heap)
    })?;
    let bus = &mut cpu.bus;
    bus.guest_write_32(heap, HEAP_SIGNATURE);
    bus.guest_write_32(heap + HEAP_COMMITTED, heap + COMMIT_STEP);
    bus.guest_write_32(heap + HEAP_TOP, heap + HEAP_HEADER);
    bus.guest_write_32(heap + HEAP_FREE, 0);
    bus.guest_write_32(root, heap);
    Some(heap)
}

/// A block's size rounded up as Windows 98 SE rounds it, None for 0 or
/// one too large for the heap.
fn rounded(size: u32) -> Option<u32> {
    (size != 0 && size <= HEAP_LEN).then(|| size.next_multiple_of(16))
}

/// The block at `block` if it is one the heap gave and hasn't taken
/// back: its size.
fn block_size(cpu: &mut Cpu, block: u32) -> Option<u32> {
    let heap = root(cpu)?;
    checked_block(cpu, heap, block, IN_USE)
}

/// The size of the block at `block` in the heap at `heap`, if it is a
/// block of the heap whose header has `state` and whose bytes end at
/// the heap's top or before.
fn checked_block(cpu: &mut Cpu, heap: u32, block: u32, state: u32) -> Option<u32> {
    let top = cpu.bus.guest_read_32(heap + HEAP_TOP);
    if top > heap + HEAP_LEN
        || !block.is_multiple_of(16)
        || !(heap + HEAP_HEADER + HEADER..top).contains(&block)
    {
        return None;
    }
    let header = block - HEADER;
    if cpu.bus.guest_read_32(header + BLOCK_STATE) != state {
        return None;
    }
    let size = cpu.bus.guest_read_32(header + BLOCK_SIZE);
    let fits = block.checked_add(size).is_some_and(|end| end <= top);
    (size.is_multiple_of(16) && fits).then_some(size)
}

/// _HeapAllocate(size, flags): a block of `size` bytes, 0 if there is
/// no room.
pub fn allocate(cpu: &mut Cpu, size: u32, flags: u32) -> u32 {
    let Some(size) = rounded(size) else { return 0 };
    let Some(heap) = heap(cpu) else { return 0 };
    let block = take_free(cpu, heap, size).or_else(|| cut(cpu, heap, size));
    let Some(block) = block else { return 0 };
    if flags & HEAPZEROINIT != 0 {
        cpu.bus.guest_fill(block, size as usize, 0);
    }
    block
}

/// The first free block of at least `size` bytes, taken off the free
/// list and split if what is left can be a block of its own.
fn take_free(cpu: &mut Cpu, heap: u32, size: u32) -> Option<u32> {
    let mut link = heap + HEAP_FREE;
    for _ in 0..WALK_LIMIT {
        // The list ends at 0, or where a program has broken it.
        let block = cpu.bus.guest_read_32(link);
        let have = checked_block(cpu, heap, block, FREE)?;
        let header = block - HEADER;
        let next = cpu.bus.guest_read_32(header + BLOCK_NEXT);
        if have >= size {
            if have - size >= HEADER + 16 {
                // The rest stays free, in this block's place in the list.
                let rest = block + size + HEADER;
                let bus = &mut cpu.bus;
                bus.guest_write_32(rest - HEADER + BLOCK_SIZE, have - size - HEADER);
                bus.guest_write_32(rest - HEADER + BLOCK_STATE, FREE);
                bus.guest_write_32(rest - HEADER + BLOCK_NEXT, next);
                bus.guest_write_32(link, rest);
                bus.guest_write_32(header + BLOCK_SIZE, size);
            } else {
                cpu.bus.guest_write_32(link, next);
            }
            cpu.bus.guest_write_32(header + BLOCK_STATE, IN_USE);
            return Some(block);
        }
        link = header + BLOCK_NEXT;
    }
    None
}

/// A new block of `size` bytes cut from the heap's top, committing more
/// of the region if it needs it.
fn cut(cpu: &mut Cpu, heap: u32, size: u32) -> Option<u32> {
    let top = cpu.bus.guest_read_32(heap + HEAP_TOP);
    let end = top.checked_add(HEADER + size)?;
    if end > heap + HEAP_LEN {
        return None;
    }
    let committed = cpu.bus.guest_read_32(heap + HEAP_COMMITTED);
    if end > committed {
        let more = (end - committed).next_multiple_of(COMMIT_STEP);
        let more = more.min(heap + HEAP_LEN - committed);
        super::with_process(cpu, |p, bus| {
            p.memory.commit(bus, committed, more, USER | WRITABLE)
        })?;
        cpu.bus
            .guest_write_32(heap + HEAP_COMMITTED, committed + more);
    }
    let bus = &mut cpu.bus;
    bus.guest_write_32(top + BLOCK_SIZE, size);
    bus.guest_write_32(top + BLOCK_STATE, IN_USE);
    bus.guest_write_32(top + BLOCK_NEXT, 0);
    bus.guest_write_32(heap + HEAP_TOP, end);
    Some(top + HEADER)
}

/// _HeapFree(block, flags): 1, or 0 for an address that isn't a block
/// in use. The block goes into the free list in the order of the
/// addresses, joined with a free block just before or after it.
pub fn free(cpu: &mut Cpu, block: u32) -> u32 {
    let Some(heap) = root(cpu) else { return 0 };
    let Some(mut size) = checked_block(cpu, heap, block, IN_USE) else {
        return 0;
    };
    let header = block - HEADER;
    // The free block before this one and its size, and the link that
    // leads past it. The walk stops where a program has broken the list.
    let mut before = None;
    let mut link = heap + HEAP_FREE;
    for _ in 0..WALK_LIMIT {
        let next = cpu.bus.guest_read_32(link);
        if next > block {
            break;
        }
        let Some(next_size) = checked_block(cpu, heap, next, FREE) else {
            break;
        };
        before = Some((next, next_size));
        link = next - HEADER + BLOCK_NEXT;
    }
    let mut after = cpu.bus.guest_read_32(link);
    if after == block + size + HEADER
        && let Some(after_size) = checked_block(cpu, heap, after, FREE)
    {
        // Joined with the one after it.
        let after_header = after - HEADER;
        size += HEADER + after_size;
        after = cpu.bus.guest_read_32(after_header + BLOCK_NEXT);
        cpu.bus.guest_write_32(after_header + BLOCK_STATE, 0);
    }
    let bus = &mut cpu.bus;
    let joins = before.filter(|&(before, before_size)| before + before_size + HEADER == block);
    if let Some((before, before_size)) = joins {
        // Joined with the one before it.
        let before_header = before - HEADER;
        let joined = before_size + HEADER + size;
        bus.guest_write_32(before_header + BLOCK_SIZE, joined);
        bus.guest_write_32(before_header + BLOCK_NEXT, after);
        bus.guest_write_32(header + BLOCK_STATE, 0);
    } else {
        bus.guest_write_32(header + BLOCK_SIZE, size);
        bus.guest_write_32(header + BLOCK_STATE, FREE);
        bus.guest_write_32(header + BLOCK_NEXT, after);
        bus.guest_write_32(link, block);
    }
    1
}

/// _HeapGetSize(block, flags): the block's size, 0 for an address that
/// isn't a block in use.
pub fn get_size(cpu: &mut Cpu, block: u32) -> u32 {
    block_size(cpu, block).unwrap_or(0)
}

/// _HeapReAllocate(block, size, flags): the block, made `size` bytes. One
/// that gets smaller stays where it is, and gives what it no longer
/// needs back to the heap if that can be a block of its own. One that
/// grows moves to a new block, with its bytes unless HEAPNOCOPY says
/// otherwise; HEAPZEROINIT zeros the bytes it gains, and HEAPZEROREINIT
/// the whole block. 0, with the block as it was, if there is no room or
/// `block` isn't a block in use.
pub fn reallocate(cpu: &mut Cpu, block: u32, size: u32, flags: u32) -> u32 {
    let Some(old) = block_size(cpu, block) else {
        return 0;
    };
    let Some(size) = rounded(size) else { return 0 };
    if size <= old {
        if old - size >= HEADER + 16 {
            let rest = block + size + HEADER;
            let bus = &mut cpu.bus;
            bus.guest_write_32(block - HEADER + BLOCK_SIZE, size);
            bus.guest_write_32(rest - HEADER + BLOCK_SIZE, old - size - HEADER);
            bus.guest_write_32(rest - HEADER + BLOCK_STATE, IN_USE);
            free(cpu, rest);
        }
        if flags & HEAPZEROREINIT != 0 {
            cpu.bus.guest_fill(block, size as usize, 0);
        }
        return block;
    }
    let new = allocate(cpu, size, 0);
    if new == 0 {
        return 0;
    }
    if flags & HEAPZEROREINIT != 0 {
        cpu.bus.guest_fill(new, size as usize, 0);
    } else {
        let kept = if flags & HEAPNOCOPY != 0 { 0 } else { old };
        if kept != 0 {
            let mut bytes = vec![0; kept as usize];
            cpu.bus.guest_read_bytes(block, &mut bytes);
            cpu.bus.guest_write_bytes(new, &bytes);
        }
        if flags & HEAPZEROINIT != 0 {
            cpu.bus.guest_fill(new + kept, (size - kept) as usize, 0);
        }
    }
    free(cpu, block);
    new
}

/// A list's handle: a heap block with its first node, the nodes given
/// back with List_Deallocate (each linked through the dword before it),
/// the nodes' size and List_Create's flags.
const LIST_FIRST: u32 = 0;
const LIST_SPARE: u32 = 4;
const LIST_NODE_SIZE: u32 = 8;
const LIST_FLAGS: u32 = 12;
const LIST_SIZE: u32 = 16;

/// Each node's next node, in the dword before it, as Windows 98 SE
/// keeps it.
const NEXT: u32 = 4;

/// The next node after `node` (0 for none).
fn next(cpu: &mut Cpu, node: u32) -> u32 {
    cpu.bus.guest_read_32(node.wrapping_sub(NEXT))
}

fn set_next(cpu: &mut Cpu, node: u32, next: u32) {
    cpu.bus.guest_write_32(node.wrapping_sub(NEXT), next);
}

/// The most nodes a walk of a list, or of the heap's free blocks, goes
/// over, so that a list a program has made circular can't keep it going.
const WALK_LIMIT: usize = 1 << 20;

/// The flags a test of `value` leaves, which the list services return
/// with: ZF set for 0.
fn test_flags(ctx: &mut Context, value: u32) {
    ctx.eflags = (ctx.eflags & !alu::ARITH) | alu::logic(4, value);
}

/// List_Create: a list of nodes of ECX bytes, with the flags in EAX.
/// Returns the handle in ESI, with CF clear, or CF set if there is no
/// room. Windows 98 SE returns with ZF and PF set too.
pub fn list_create(cpu: &mut Cpu, ctx: &mut Context) {
    let list = allocate(cpu, LIST_SIZE, HEAPZEROINIT);
    if list == 0 {
        ctx.eflags |= alu::CF;
        return;
    }
    cpu.bus.guest_write_32(list + LIST_NODE_SIZE, ctx.gpr[ECX]);
    cpu.bus.guest_write_32(list + LIST_FLAGS, ctx.gpr[EAX]);
    ctx.gpr[ESI] = list;
    test_flags(ctx, 0);
}

/// List_Allocate: a node for the list ESI, in EAX: the last one given
/// back with List_Deallocate, or a new one. CF set, with EAX 0, if there
/// is no room.
pub fn list_allocate(cpu: &mut Cpu, ctx: &mut Context) {
    let list = ctx.gpr[ESI];
    let spare = cpu.bus.guest_read_32(list.wrapping_add(LIST_SPARE));
    let node = if spare != 0 {
        let after = next(cpu, spare);
        cpu.bus.guest_write_32(list.wrapping_add(LIST_SPARE), after);
        spare
    } else {
        let size = cpu.bus.guest_read_32(list.wrapping_add(LIST_NODE_SIZE));
        match allocate(cpu, size.saturating_add(NEXT), 0) {
            0 => 0,
            block => block + NEXT,
        }
    };
    ctx.gpr[EAX] = node;
    if node == 0 {
        ctx.eflags |= alu::CF;
    } else {
        ctx.eflags &= !alu::CF;
    }
}

/// List_Deallocate: give the node EAX back to the list ESI, for the
/// next List_Allocate.
pub fn list_deallocate(cpu: &mut Cpu, ctx: &mut Context) {
    let (list, node) = (ctx.gpr[ESI], ctx.gpr[EAX]);
    let spare = cpu.bus.guest_read_32(list.wrapping_add(LIST_SPARE));
    set_next(cpu, node, spare);
    cpu.bus.guest_write_32(list.wrapping_add(LIST_SPARE), node);
}

/// List_Destroy: free the list ESI and its nodes, those in it and those
/// given back.
pub fn list_destroy(cpu: &mut Cpu, ctx: &mut Context) {
    let list = ctx.gpr[ESI];
    for start in [LIST_FIRST, LIST_SPARE] {
        let mut node = cpu.bus.guest_read_32(list.wrapping_add(start));
        for _ in 0..WALK_LIMIT {
            if node == 0 {
                break;
            }
            let after = next(cpu, node);
            free(cpu, node.wrapping_sub(NEXT));
            node = after;
        }
    }
    free(cpu, list);
}

/// List_Attach: put the node EAX at the head of the list ESI.
pub fn list_attach(cpu: &mut Cpu, ctx: &mut Context) {
    let (list, node) = (ctx.gpr[ESI], ctx.gpr[EAX]);
    let first = cpu.bus.guest_read_32(list + LIST_FIRST);
    set_next(cpu, node, first);
    cpu.bus.guest_write_32(list + LIST_FIRST, node);
}

/// List_Attach_Tail: put the node EAX at the end of the list ESI.
pub fn list_attach_tail(cpu: &mut Cpu, ctx: &mut Context) {
    let (list, node) = (ctx.gpr[ESI], ctx.gpr[EAX]);
    set_next(cpu, node, 0);
    match last(cpu, list) {
        Some(last) => set_next(cpu, last, node),
        None => cpu.bus.guest_write_32(list + LIST_FIRST, node),
    }
}

/// The last node of `list`, None if it is empty.
fn last(cpu: &mut Cpu, list: u32) -> Option<u32> {
    let mut node = cpu.bus.guest_read_32(list + LIST_FIRST);
    if node == 0 {
        return None;
    }
    for _ in 0..WALK_LIMIT {
        match next(cpu, node) {
            0 => break,
            after => node = after,
        }
    }
    Some(node)
}

/// List_Insert: put the node EAX after the node ECX of the list ESI, or
/// at its head if ECX is 0.
pub fn list_insert(cpu: &mut Cpu, ctx: &mut Context) {
    let (node, after) = (ctx.gpr[EAX], ctx.gpr[ECX]);
    if after == 0 {
        list_attach(cpu, ctx);
        return;
    }
    let following = next(cpu, after);
    set_next(cpu, node, following);
    set_next(cpu, after, node);
}

/// List_Remove: take the node EAX out of the list ESI. As on Windows 98
/// SE, it returns with ZF and PF set, and CF set if the node wasn't in
/// the list; EAX stays the node.
pub fn list_remove(cpu: &mut Cpu, ctx: &mut Context) {
    let (list, node) = (ctx.gpr[ESI], ctx.gpr[EAX]);
    let mut link = list + LIST_FIRST;
    let mut found = false;
    for _ in 0..WALK_LIMIT {
        let at = cpu.bus.guest_read_32(link);
        if at == 0 {
            break;
        }
        if at == node {
            let after = next(cpu, node);
            cpu.bus.guest_write_32(link, after);
            found = true;
            break;
        }
        link = at.wrapping_sub(NEXT);
    }
    test_flags(ctx, 0);
    if !found {
        ctx.eflags |= alu::CF;
    }
}

/// List_Get_First: the first node of the list ESI in EAX, 0 with ZF set
/// if it is empty.
pub fn list_get_first(cpu: &mut Cpu, ctx: &mut Context) {
    let first = cpu.bus.guest_read_32(ctx.gpr[ESI] + LIST_FIRST);
    ctx.gpr[EAX] = first;
    test_flags(ctx, first);
}

/// List_Get_Next: the node after the node EAX in EAX, 0 with ZF set at
/// the end of the list.
pub fn list_get_next(cpu: &mut Cpu, ctx: &mut Context) {
    let after = next(cpu, ctx.gpr[EAX]);
    ctx.gpr[EAX] = after;
    test_flags(ctx, after);
}

/// List_Remove_First: take the first node of the list ESI out, and
/// return it in EAX: 0 with ZF set if the list is empty.
pub fn list_remove_first(cpu: &mut Cpu, ctx: &mut Context) {
    let list = ctx.gpr[ESI];
    let first = cpu.bus.guest_read_32(list + LIST_FIRST);
    if first != 0 {
        let after = next(cpu, first);
        cpu.bus.guest_write_32(list + LIST_FIRST, after);
    }
    ctx.gpr[EAX] = first;
    test_flags(ctx, first);
}
