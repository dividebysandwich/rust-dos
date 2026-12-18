//! Heaps (HeapCreate, HeapAlloc and their family): blocks of ranges of
//! the process's address space, given out first fit, the pages behind
//! them committed as the heap grows, in the page file until they are
//! touched (`Memory::commit_paged`). A heap made with a maximum size has
//! one range of that size; a growable one, as the process heap is, takes
//! another range when its ranges are full. The blocks' sizes are kept
//! here, not in the heap's memory, so a program that writes past a
//! block's end spoils its neighbour's contents only, as with Windows 95's
//! heaps.
//!
//! Windows 98 decommits the whole pages of a free piece of a heap, so a
//! block given out in their place reads zeros there, and only the bytes
//! on the pages it shares with blocks still in use keep what was there
//! before. A free here zeroes those pages (`clear`). Programs read fields
//! they never set in a new block: Project IGI's in-game menu draws its
//! panel over the mission intros with an animation counter that is zero
//! on Windows 98, and holds an earlier block's bytes without this.
//!
//! The pages themselves stay committed here, so a heap never gives back
//! what its blocks once took. A block whose memory has to go back when
//! it is freed, as a DirectDraw surface's pixels do, has a range of its
//! own (`adopt`). That is the heap's choice here: Windows 98 SE has such
//! a block among the others.

use super::memory::{
    GRANULARITY, MEM_PRIVATE, Memory, PAGE, PAGE_READWRITE, PRIVATE, SHARED, SYSTEM,
};
use crate::bus::Bus;
use std::collections::BTreeMap;
use std::collections::btree_map::Range;
use std::ops::Bound::{Excluded, Unbounded};

/// Blocks start at multiples of this, as on Windows.
const ALIGN: u32 = 8;
/// The least a growable heap reserves at a time.
const GROWTH: u32 = 0x10_0000;
/// How many block lengths a heap keeps a first-fit hint for.
const HINTS: usize = 16;
/// The bytes after a block's end that are committed with it. Windows 98
/// keeps a header in front of every block, used or free, and an end
/// marker after the last, so the bytes just past a block are the heap's
/// own and a program reads them without a fault. Leadfoot reads two bytes
/// past a 640x480 picture of 3-byte pixels, 4 bytes at a time. Here the
/// headers are kept outside the heap's memory, so a block that ends on a
/// page boundary would end at the edge of the committed pages. A range
/// keeps this many bytes free at its end too, where Windows 98 has the end
/// marker, so no block ends at the edge of the range's address space.
const TAIL: u32 = 16;
/// The committed bytes in front of a block with a range of its own
/// (`Heap::adopt`). On Windows 98 SE a surface's block is among the
/// heap's others (fixtures/probe-ddraw-surface-range), so a write just in
/// front of it changes other memory of the heap and mostly doesn't fault:
/// Metal Gear Solid's software renderer writes the first pixels of a line
/// that comes in at the top into the row above its picture. Two pages
/// hold a row of 2048 pixels of 4 bytes.
const LEAD: u32 = 2 * PAGE;

/// The W32 section's version that added the processes' system heaps: a
/// state saved by an older rust-dos has none.
pub const SYSTEM_HEAP_SAVED: u16 = 79;

/// The W32 section's version that added the ranges of one block each
/// (`Heap::adopt`): a heap of an older state has none.
pub const ALONE_SAVED: u16 = 132;

/// A process's system heap, once it has one (`Heap::create_shared`).
pub type SystemHeap = crate::savestate::Since<SYSTEM_HEAP_SAVED, Option<Heap>>;

/// The system heap's size: room for 32767 critical sections' objects
/// and the `TAIL` at its end.
pub const SYSTEM_HEAP_SIZE: u32 = 0x10_0000;

/// A range of address space a heap has its blocks in.
#[derive(Clone, Debug, Default)]
pub struct Segment {
    pub base: u32,
    pub reserved: u32,
    /// How much of the range, from its start, has pages behind it.
    committed: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Heap {
    /// Its handle: the address of its first range.
    pub base: u32,
    segments: Vec<Segment>,
    /// The blocks given out: each one's size by its address. An ordered
    /// map rather than a sorted list, so a block coming or going doesn't
    /// move the entries after it: Luftwaffe Commander keeps thousands of
    /// blocks and calls malloc and free 60,000 times a second each, and
    /// moving a list's tail on each call took a fifth of the host's time.
    blocks: BTreeMap<u32, u32>,
    /// Whether it takes more ranges when it is full.
    pub growable: bool,
    /// The flags it was made with that its calls go by
    /// (HEAP_NO_SERIALIZE, HEAP_GENERATE_EXCEPTIONS).
    pub flags: u32,
    /// Where first fit may start looking, for the lengths a block was
    /// lately asked for: (len, bound) says no block that starts below
    /// `bound` has a free gap of `len` bytes or more in front of it, the
    /// gap from the end of the block before it in its range, or from the
    /// range's start. Gaps at the ends of ranges aren't covered: first
    /// fit looks at each range's last gap whatever the hint. Nor is the
    /// `LEAD` in front of a block of `alone`, where first fit never
    /// looks. Without these, a program that keeps thousands of small
    /// blocks and allocates and frees a few more every frame has every
    /// allocation walk past all of them. Not saved: a heap loaded from a
    /// state starts without.
    hints: Vec<(u32, u64)>,
    /// The ranges that hold one block each, `LEAD` bytes in, or at the
    /// range's start in a state from before the `LEAD`, in address order
    /// (`adopt`). They are apart from `segments`, so first fit never puts
    /// another block in one, and the range goes back whole when its block
    /// does. Their blocks are in `blocks` with the others.
    alone: crate::savestate::Since<ALONE_SAVED, Vec<Segment>>,
}

/// The bytes a block of `size` takes, if that is a size at all.
fn extent(size: u32) -> Option<u32> {
    Some(size.max(1).checked_add(ALIGN - 1)? & !(ALIGN - 1))
}

impl Heap {
    /// A heap in the reserved range of `reserved` bytes at `base`.
    pub fn new(base: u32, reserved: u32, growable: bool) -> Heap {
        Heap {
            base,
            segments: vec![Segment {
                base,
                reserved,
                committed: 0,
            }],
            growable,
            ..Heap::default()
        }
    }

    /// Make a heap: its first range reserved for `max` bytes, or for a
    /// growable one (`max` 0) as much as `initial` and at least 1 MB, and
    /// `initial` bytes of it committed. None when there is no room.
    pub fn create(memory: &mut Memory, bus: &mut Bus, initial: u32, max: u32) -> Option<Heap> {
        let growable = max == 0;
        let len = if growable {
            initial.max(GROWTH)
        } else {
            max.max(initial)
        };
        let len = len.checked_add(PAGE - 1)? & !(PAGE - 1);
        let base =
            memory.reserve_region(None, len, PRIVATE, SHARED, PAGE_READWRITE, MEM_PRIVATE)?;
        let mut heap = Heap::new(base, len, growable);
        let initial = initial.min(len).next_multiple_of(PAGE);
        if initial > 0 {
            if memory
                .commit_paged(bus, base, initial, PAGE_READWRITE)
                .is_none()
            {
                heap.destroy(memory, bus);
                return None;
            }
            heap.segments[0].committed = initial;
        }
        Some(heap)
    }

    /// A heap of `max` bytes in the shared arena that doesn't grow, its
    /// pages committed as its blocks need them: the system's own, for what
    /// Windows 98 keeps in KERNEL32's heap there, such as the objects of
    /// critical sections (`Process::system_heap`). None when there is no
    /// room.
    pub fn create_shared(memory: &mut Memory, max: u32) -> Option<Heap> {
        let len = max.checked_add(PAGE - 1)? & !(PAGE - 1);
        let base = memory.reserve_region(None, len, SHARED, SYSTEM, PAGE_READWRITE, MEM_PRIVATE)?;
        Some(Heap::new(base, len, false))
    }

    /// Give its ranges and their pages back.
    pub fn destroy(&mut self, memory: &mut Memory, bus: &mut Bus) {
        for segment in self.segments.drain(..) {
            for page in (segment.base..segment.base + segment.committed).step_by(PAGE as usize) {
                memory.unmap(bus, page);
            }
            memory.unreserve(segment.base);
        }
        for segment in self.alone.drain(..) {
            memory.release_region(bus, segment.base);
        }
        self.blocks.clear();
        self.hints.clear();
    }

    /// The address below which no block of a range starts that has a gap
    /// of `len` bytes or more in front of it.
    fn hint(&self, len: u32) -> u64 {
        self.hints
            .iter()
            .find(|&&(l, _)| l == len)
            .map_or(0, |&(_, bound)| bound)
    }

    /// The blocks that start below `bound`, in address order.
    fn below(&self, bound: u64) -> Range<'_, u32, u32> {
        match u32::try_from(bound) {
            Ok(bound) => self.blocks.range(..bound),
            Err(_) => self.blocks.range(..),
        }
    }

    /// The blocks that start at `bound` or above it, in address order.
    fn from(&self, bound: u64) -> Range<'_, u32, u32> {
        match u32::try_from(bound) {
            Ok(bound) => self.blocks.range(bound..),
            Err(_) => self.blocks.range((Excluded(u32::MAX), Unbounded)),
        }
    }

    /// Where in the segment `s` a block of `len` bytes fits first.
    fn fit(&self, s: usize, len: u32) -> Option<u32> {
        let segment = &self.segments[s];
        let base = segment.base as u64;
        let end = base + segment.reserved as u64;
        // Blocks below the hint have smaller gaps in front of them, so
        // the search starts after the last of them (the gaps to its
        // range's end are still looked at).
        let from = self.hint(len).clamp(base, end);
        let mut at = match self.below(from).next_back() {
            Some((&start, &size)) if start as u64 >= base => start as u64 + extent(size)? as u64,
            _ => base,
        };
        // A block before another in its range ends at that block's start
        // at the latest; one at the range's end leaves its `TAIL` free.
        let mut room = end.saturating_sub(TAIL as u64);
        for (&start, &size) in self.from(from) {
            let start = start as u64;
            if start >= end {
                break;
            }
            if start.saturating_sub(at) >= len as u64 {
                room = start;
                break;
            }
            at = start + extent(size)? as u64;
        }
        (at + len as u64 <= room).then_some(at as u32)
    }

    /// Commit the segment `s` up to `end`, a block's end, and `TAIL` bytes
    /// past it within the segment. False when there is no memory.
    fn commit_to(&mut self, s: usize, memory: &mut Memory, bus: &mut Bus, end: u32) -> bool {
        let segment = &mut self.segments[s];
        let needed = (end - segment.base)
            .saturating_add(TAIL)
            .min(segment.reserved)
            .next_multiple_of(PAGE);
        if needed > segment.committed {
            let from = segment.base + segment.committed;
            if memory
                .commit_paged(bus, from, needed - segment.committed, PAGE_READWRITE)
                .is_none()
            {
                return false;
            }
            segment.committed = needed;
        }
        true
    }

    /// A block of `size` bytes, or None when the heap is full or there is
    /// no memory for its pages. Pages committed for it read zeros, and so
    /// do the whole pages of the free piece it goes in (`clear`); its
    /// bytes on pages a block in use shares have what was there before.
    pub fn alloc(&mut self, memory: &mut Memory, bus: &mut Bus, size: u32) -> Option<u32> {
        let len = extent(size)?;
        let found = (0..self.segments.len()).find_map(|s| Some((s, self.fit(s, len)?)));
        let (s, at) = match found {
            Some(found) => found,
            None if self.growable => {
                let reserve = len.checked_add(TAIL + GRANULARITY - 1)? & !(GRANULARITY - 1);
                let reserve = reserve.max(GROWTH);
                let base = memory.reserve_region(
                    None,
                    reserve,
                    PRIVATE,
                    SHARED,
                    PAGE_READWRITE,
                    MEM_PRIVATE,
                )?;
                self.segments.push(Segment {
                    base,
                    reserved: reserve,
                    committed: 0,
                });
                let s = self.segments.len() - 1;
                (s, self.fit(s, len)?)
            }
            None => return None,
        };
        if !self.commit_to(s, memory, bus, at + len) {
            return None;
        }
        self.blocks.insert(at, size);
        // The new block splits the gap it went into and has none in front
        // of it, so every hint still holds. The search found every gap
        // before it smaller than `len`, unless a range it didn't get to
        // (one after `s`) lies lower.
        let base = self.segments[s].base;
        if self.segments[s + 1..].iter().all(|g| g.base > base) {
            self.set_hint(len, at as u64 + 1);
        }
        Some(at)
    }

    /// Remember that no gap in front of a block that starts below
    /// `bound` holds `len` bytes.
    fn set_hint(&mut self, len: u32, bound: u64) {
        match self.hints.iter_mut().find(|h| h.0 == len) {
            Some(hint) => hint.1 = bound,
            None => {
                if self.hints.len() == HINTS {
                    self.hints.remove(0);
                }
                self.hints.push((len, bound));
            }
        }
    }

    /// The gap in front of the first block at `bound` or above it may
    /// have grown: the hints above it can't vouch for it any more.
    fn widened(&mut self, bound: u64) {
        for hint in &mut self.hints {
            hint.1 = hint.1.min(bound);
        }
    }

    /// Whether `at` is the start of one of its blocks.
    pub fn has(&self, at: u32) -> bool {
        self.blocks.contains_key(&at)
    }

    /// The bytes a region has to have committed, from its start, for
    /// `adopt` to take it for a block of `size` bytes: the `LEAD`, the
    /// block and its `TAIL`.
    pub fn alone_len(size: u32) -> Option<u32> {
        extent(size)?.checked_add(LEAD + TAIL)
    }

    /// Take the region that starts at `base`, committed for `alone_len`
    /// bytes or more, as a range of the heap that holds one block of
    /// `size` bytes, `LEAD` bytes in, and never another: the block's
    /// address. The block is the heap's as any other is (`has`, `size`,
    /// the walk), with its `TAIL` after it, but `free` and the resizes
    /// leave it alone: the one who made the region takes the block back
    /// with `disown` and then releases the region, so every page and
    /// address of it goes back at once and none is given back while a
    /// block still uses the range. A program can release the region
    /// itself, with VirtualFree or through a thread's TLS array: both call
    /// `disown` for the region they release, so no block is left without
    /// its memory. None if there is no such region or a block is there
    /// already.
    pub fn adopt(&mut self, memory: &Memory, base: u32, size: u32) -> Option<u32> {
        let len = Self::alone_len(size)?;
        let region = memory
            .region(base)
            .filter(|r| r.start == base && r.len >= len)?;
        let Err(place) = self.alone.binary_search_by_key(&base, |s| s.base) else {
            return None;
        };
        let block = base + LEAD;
        if self.has(block) {
            return None;
        }
        self.alone.insert(
            place,
            Segment {
                base,
                reserved: region.len,
                committed: len.next_multiple_of(PAGE).min(region.len),
            },
        );
        // First fit never looks in front of it, so every hint still holds.
        self.blocks.insert(block, size);
        Some(block)
    }

    /// The start of the range of its own (`adopt`) that the block at `at`
    /// has. A state from before the `LEAD` has blocks at their range's
    /// start.
    pub fn alone_base(&self, at: u32) -> Option<u32> {
        let after = self.alone.partition_point(|s| s.base <= at);
        let segment = self.alone.get(after.checked_sub(1)?)?;
        (at - segment.base < segment.reserved && self.has(at)).then_some(segment.base)
    }

    /// Whether `at` is the block of a range of its own (`adopt`). Who
    /// moves a block by copying it to a new one and freeing the old one
    /// asks this first: `free` would leave the old one.
    pub fn is_alone(&self, at: u32) -> bool {
        self.alone_base(at).is_some()
    }

    /// Forget the range that starts at `base`, which `adopt` took, and its
    /// block. The caller releases the region, or has just released it
    /// (VirtualFree asks for every region it releases). False if no such
    /// range starts at `base`.
    pub fn disown(&mut self, base: u32) -> bool {
        let Ok(place) = self.alone.binary_search_by_key(&base, |s| s.base) else {
            return false;
        };
        let range = self.alone.remove(place);
        let block = self.from(base as u64).next().map(|(&start, _)| start);
        if let Some(start) = block.filter(|&start| start - base < range.reserved) {
            // Its range goes with it, so no gap grew and every hint still
            // holds (`free` would have the searches start over from here).
            self.blocks.remove(&start);
        }
        true
    }

    /// Give back the block at `at`, its whole free pages zeroed as
    /// Windows 98 decommits them (`clear`). False if there is none there,
    /// or it has a range of its own (`adopt`).
    pub fn free(&mut self, memory: &Memory, bus: &mut Bus, at: u32) -> bool {
        if self.is_alone(at) {
            return false;
        }
        let Some(size) = self.remove(at) else {
            return false;
        };
        let end = extent(size).map_or(at, |len| at.saturating_add(len));
        self.clear(memory, bus, at, end);
        true
    }

    /// Give back the block at `at` and leave its bytes as they are: for
    /// the 16-bit global heap, which isn't a Win32 heap. False if there
    /// is none there, or it has a range of its own (`adopt`).
    pub fn free_keeping_bytes(&mut self, at: u32) -> bool {
        !self.is_alone(at) && self.remove(at).is_some()
    }

    /// Take the block at `at` out of the map: its size.
    fn remove(&mut self, at: u32) -> Option<u32> {
        let size = self.blocks.remove(&at)?;
        // The block after it now has the freed bytes in front of it.
        self.widened(at as u64);
        Some(size)
    }

    /// The bytes `from..to` are free now, in the gap that holds `from`
    /// (between two blocks, or at the end of their range): zero the pages
    /// of that gap that lie in it whole and hold some of those bytes, as
    /// Windows 98 decommits them. Its other whole pages were zeroed when
    /// they became free, and pages it shares with a block keep their
    /// bytes. Only committed pages are written; the others read zeros
    /// when they are committed.
    fn clear(&self, memory: &Memory, bus: &mut Bus, from: u32, to: u32) {
        let Some(segment) = self
            .segments
            .iter()
            .find(|s| (s.base as u64..s.base as u64 + s.reserved as u64).contains(&(from as u64)))
        else {
            return;
        };
        let gap_start = match self.below(from as u64).next_back() {
            Some((&start, &size)) if start >= segment.base => {
                extent(size).map_or(start, |len| start.saturating_add(len))
            }
            _ => segment.base,
        };
        let committed_end = segment.base + segment.committed;
        let gap_end = self
            .from(from as u64)
            .next()
            .map_or(committed_end, |(&start, _)| start.min(committed_end));
        let first = gap_start.max(from & !(PAGE - 1)).next_multiple_of(PAGE);
        let end = gap_end.min(to.next_multiple_of(PAGE)) & !(PAGE - 1);
        if first < end {
            memory.zero(bus, first, end - first);
        }
    }

    /// The size of the block at `at`.
    pub fn size(&self, at: u32) -> Option<u32> {
        self.blocks.get(&at).copied()
    }

    /// The start of an allocation that contains every byte of this
    /// range, if there is one. Neighboring blocks can share a page.
    pub(crate) fn containing_block(&self, at: u32, len: u32) -> Option<u32> {
        let (&base, &size) = self.blocks.range(..=at).next_back()?;
        (len != 0 && at as u64 + len as u64 <= base as u64 + size as u64).then_some(base)
    }

    /// Change the size of the block at `at` to `size` where it is, if the
    /// next block leaves room, the whole pages a block that shrinks gives
    /// up zeroed as `free` zeroes them. False if it doesn't, or there is
    /// no block.
    pub fn resize_in_place(
        &mut self,
        memory: &mut Memory,
        bus: &mut Bus,
        at: u32,
        size: u32,
    ) -> bool {
        self.resize(memory, bus, at, size, true)
    }

    /// `resize_in_place` leaving the bytes a block that shrinks gives up
    /// as they are: for the 16-bit global heap, as `free_keeping_bytes`.
    pub fn resize_in_place_keeping_bytes(
        &mut self,
        memory: &mut Memory,
        bus: &mut Bus,
        at: u32,
        size: u32,
    ) -> bool {
        self.resize(memory, bus, at, size, false)
    }

    /// The block at `at` made `size` bytes long where it is, and with
    /// `clear` the whole pages it gives up zeroed.
    fn resize(
        &mut self,
        memory: &mut Memory,
        bus: &mut Bus,
        at: u32,
        size: u32,
        clear: bool,
    ) -> bool {
        let Some(old) = self.size(at) else {
            return false;
        };
        let Some(s) = self
            .segments
            .iter()
            .position(|s| (s.base..s.base + s.reserved).contains(&at))
        else {
            return false;
        };
        let segment_end = self.segments[s].base + self.segments[s].reserved;
        // The last block of a range leaves the range's `TAIL` free.
        let limit = self
            .from(at as u64 + 1)
            .next()
            .filter(|&(&next, _)| next < segment_end)
            .map_or(segment_end - TAIL, |(&next, _)| next);
        let Some(end) = extent(size).and_then(|len| at.checked_add(len)) else {
            return false;
        };
        let old_end = extent(old).map_or(end, |len| at.saturating_add(len));
        // A block can always shrink: one from a state saved before ranges
        // kept their tail free can reach past `limit`.
        if end > limit.max(old_end) || !self.commit_to(s, memory, bus, end) {
            return false;
        }
        self.blocks.insert(at, size);
        // A block that shrank leaves a larger gap before the next one.
        self.widened(at as u64 + 1);
        if clear && end < old_end {
            self.clear(memory, bus, end, old_end);
        }
        true
    }

    /// The size of the largest free piece of its ranges (HeapCompact).
    pub fn largest_free(&self) -> u32 {
        (0..self.segments.len())
            .map(|s| {
                let segment = &self.segments[s];
                let end = segment.base + segment.reserved;
                let mut at = segment.base;
                let mut largest = 0;
                let blocks = self.from(segment.base as u64);
                for (&start, &size) in blocks.take_while(|&(&b, _)| b < end) {
                    largest = largest.max(start - at);
                    at = start + extent(size).unwrap_or(0);
                }
                largest.max(end.saturating_sub(at).saturating_sub(TAIL))
            })
            .max()
            .unwrap_or(0)
    }

    /// The next piece of a walk of the heap, as Toolhelp32's Heap32First
    /// (`after` None) and Heap32Next (`after` the address of the piece
    /// before) take them: its ranges in turn, and in each, in address
    /// order, the blocks given out, as (address, size, false), and the
    /// free gaps of the committed part around them, as (address, length,
    /// true). The ranges of one block each come after the others. None
    /// after the last piece, or when `after` isn't in a range.
    pub fn piece_after(&self, after: Option<u32>) -> Option<(u32, u32, bool)> {
        let ranges = || self.segments.iter().chain(self.alone.iter());
        let (first, mut pos) = match after {
            None => (0, None),
            Some(at) => {
                let s = ranges().position(|s| {
                    (s.base as u64..s.base as u64 + s.reserved as u64).contains(&(at as u64))
                })?;
                (s, Some(at + 1))
            }
        };
        for segment in ranges().skip(first) {
            let piece = self.piece_from(segment, pos.unwrap_or(segment.base));
            if piece.is_some() {
                return piece;
            }
            pos = None;
        }
        None
    }

    /// The first piece of `segment` that starts at `pos` or after it.
    fn piece_from(&self, segment: &Segment, pos: u32) -> Option<(u32, u32, bool)> {
        let end = segment.base + segment.committed;
        let limit = segment.base as u64 + segment.reserved as u64;
        let from = pos.max(segment.base) as u64;
        // Where the gap in front of the first block at `pos` or after it
        // (or at the range's end) starts: the end of the block before it
        // in the range.
        let gap = match self.below(from).next_back() {
            Some((&start, &size)) if start >= segment.base => start + extent(size).unwrap_or(0),
            _ => segment.base,
        };
        let next = self
            .from(from)
            .next()
            .filter(|&(&b, _)| (b as u64) < limit)
            .map(|(&b, &size)| (b, size));
        let gap_end = next.map_or(end, |(b, _)| b);
        if gap >= pos && gap_end > gap {
            return Some((gap, gap_end - gap, true));
        }
        next.map(|(b, size)| (b, size, false))
    }
}

/// A moveable block of GlobalAlloc's or LocalAlloc's: its handle, the
/// address of a pointer to the block (in a block of the process heap of
/// its own), as Windows' are, which programs read the block's address
/// from.
#[derive(Clone, Debug, Default)]
pub struct Moveable {
    pub handle: u32,
    /// The block in the process heap, 0 when discarded (or of size 0).
    pub block: u32,
    /// GMEM_DISCARDABLE, if it was made with it.
    pub flags: u32,
    /// How many times it is locked.
    pub locks: u32,
}

crate::state_fields!(Moveable {
    handle,
    block,
    flags,
    locks
});
crate::state_fields!(Segment {
    base,
    reserved,
    committed
});
crate::state_fields!(Heap {
    base,
    segments,
    blocks,
    growable,
    flags,
    alone
} skip {
    hints
});

/// A heap of thousands of small blocks with holes among them, as a
/// program that calls malloc and free tens of thousands of times a second
/// leaves its heap (Luftwaffe Commander in flight), for the
/// instruction-count benchmark of allocating and freeing in it
/// (`benches/icount.rs`).
#[doc(hidden)]
pub struct ChurnBench {
    cpu: Box<crate::cpu::Cpu>,
    memory: Memory,
    heap: Heap,
    live: Vec<u32>,
    seed: u32,
}

/// The lengths `ChurnBench` asks for, picked by a random number.
fn churn_size(r: u32) -> u32 {
    [12, 16, 24, 24, 32, 40, 48, 64, 96, 128, 200, 320][r as usize % 12]
}

impl ChurnBench {
    fn next(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.seed >> 8
    }
}

/// A `ChurnBench` on a machine with `root` as its C:: 8,000 blocks given
/// out in one range of 4 MB, its pages taken as committed, and a third
/// of them freed again at random.
#[doc(hidden)]
pub fn churn_bench(root: std::path::PathBuf) -> ChurnBench {
    let len = 0x40_0000;
    let mut heap = Heap::new(0x100_0000, len, false);
    heap.segments[0].committed = len;
    let mut b = ChurnBench {
        cpu: crate::cpu::Cpu::new(root),
        memory: Memory::default(),
        heap,
        live: Vec::new(),
        seed: 0x1234_5678,
    };
    for _ in 0..8_000 {
        let size = churn_size(b.next());
        let at = b.heap.alloc(&mut b.memory, &mut b.cpu.bus, size);
        b.live.extend(at);
    }
    for _ in 0..8_000 / 3 {
        let i = b.next() as usize % b.live.len();
        let at = b.live.swap_remove(i);
        b.heap.free(&b.memory, &mut b.cpu.bus, at);
    }
    b
}

/// 4,000 rounds of a block of a random length allocated and a random one
/// freed: the sum of the addresses given out.
#[doc(hidden)]
pub fn churn_bench_run(b: &mut ChurnBench) -> u64 {
    let mut sum = 0;
    for _ in 0..4_000 {
        let size = churn_size(b.next());
        let at = b.heap.alloc(&mut b.memory, &mut b.cpu.bus, size);
        sum += at.unwrap_or(0) as u64;
        b.live.extend(at);
        let i = b.next() as usize % b.live.len();
        let at = b.live.swap_remove(i);
        b.heap.free(&b.memory, &mut b.cpu.bus, at);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Cpu;

    /// A heap of ranges at `bases`, in that order, each of `len` bytes and
    /// all committed, so its calls never need pages.
    fn heap(bases: &[u32], len: u32) -> Heap {
        Heap {
            base: bases[0],
            segments: bases
                .iter()
                .map(|&base| Segment {
                    base,
                    reserved: len,
                    committed: len,
                })
                .collect(),
            ..Heap::default()
        }
    }

    /// What first fit gives for `size` without the hints.
    fn plain_alloc(heap: &Heap, cpu: &mut Cpu, size: u32) -> Option<u32> {
        let mut plain = heap.clone();
        plain.hints.clear();
        plain.alloc(&mut Memory::default(), &mut cpu.bus, size)
    }

    /// Allocations, frees and resizes picked by a fixed generator give
    /// the blocks first fit without the hints gives, in ranges that lie
    /// in and out of the order they were made in: with a few lengths, and
    /// with more lengths than the heap keeps hints for.
    #[test]
    fn hints_keep_first_fit() {
        for seed in [0x1234_5678, 0x9E37_79B9, 0x0BAD_F00D] {
            first_fit_matches(seed, |r| [1, 8, 13, 24, 48, 48, 100, 300][r as usize % 8]);
            first_fit_matches(seed, |r| 1 + r % 400);
        }
    }

    /// 20,000 operations from the generator seeded with `seed`, the sizes
    /// allocated picked by `size` from a random number.
    fn first_fit_matches(mut seed: u32, size: fn(u32) -> u32) {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut memory = Memory::default();
        let mut heap = heap(&[0x20_0000, 0x10_0000, 0x30_0000], 0x2000);
        let mut next = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 8
        };
        let mut live = Vec::new();
        for _ in 0..20_000 {
            let roll = next();
            match roll % 8 {
                0..=3 => {
                    let size = size(next());
                    let expected = plain_alloc(&heap, &mut cpu, size);
                    let got = heap.alloc(&mut memory, &mut cpu.bus, size);
                    assert_eq!(got, expected, "alloc of {size}");
                    live.extend(got);
                }
                4..=6 if !live.is_empty() => {
                    let at = live.swap_remove(next() as usize % live.len());
                    assert!(heap.free(&memory, &mut cpu.bus, at));
                }
                7 if !live.is_empty() => {
                    let at = live[next() as usize % live.len()];
                    let size = 1 + next() % 120;
                    heap.resize_in_place(&mut memory, &mut cpu.bus, at, size);
                }
                _ => {}
            }
        }
    }

    /// Once blocks fill the start of a heap, first fit for a length it
    /// was just asked for starts after them.
    #[test]
    fn search_starts_after_full_blocks() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut memory = Memory::default();
        let mut heap = heap(&[0x10_0000], 0x10_0000);
        for _ in 0..1000 {
            heap.alloc(&mut memory, &mut cpu.bus, 16).unwrap();
        }
        let at = heap.alloc(&mut memory, &mut cpu.bus, 48).unwrap();
        assert_eq!(at, 0x10_0000 + 16_000);
        // No block up to the new one has room for 48 bytes in front.
        assert_eq!(heap.hint(48), at as u64 + 1);
        assert!(heap.free(&memory, &mut cpu.bus, at));
        // Its gap is free again: the search starts from there.
        assert_eq!(heap.hint(48), at as u64);
        assert_eq!(heap.fit(0, 48), Some(at));
    }

    /// A growable heap with its pages behind it, on a machine with a
    /// page pool, and its first range committed for `initial` bytes.
    fn real_heap(initial: u32) -> (Box<Cpu>, Memory, Heap) {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.pool = super::super::memory::Pool::take(&mut cpu.bus, 0x40_0000);
        let mut memory = Memory::new(&mut cpu.bus).expect("a page directory");
        let heap = Heap::create(&mut memory, &mut cpu.bus, initial, 0).expect("a heap");
        (cpu, memory, heap)
    }

    /// The bytes `at..at + len` of the heap's memory.
    fn bytes(cpu: &Cpu, memory: &Memory, at: u32, len: u32) -> Vec<u8> {
        let mut data = vec![0; len as usize];
        memory
            .read(&cpu.bus, at, &mut data)
            .expect("committed bytes");
        data
    }

    /// A freed block's whole pages read zeros, as Windows 98 decommits
    /// them; the bytes it had on pages a block in use shares stay. A
    /// probe on Windows 98 SE: a 4 KB block at 00410078, filled, freed
    /// and asked for again, came back at the same place with 3,968 of
    /// its bytes on its first page still filled and the 124 on the next
    /// page zero.
    #[test]
    fn free_zeroes_whole_pages() {
        let (mut cpu, mut memory, mut heap) = real_heap(0x10000);
        let base = heap.base;
        let a = heap.alloc(&mut memory, &mut cpu.bus, 0x800).unwrap();
        let b = heap.alloc(&mut memory, &mut cpu.bus, 0x3000).unwrap();
        let c = heap.alloc(&mut memory, &mut cpu.bus, 0x100).unwrap();
        assert_eq!((a, b, c), (base, base + 0x800, base + 0x3800));
        memory.write(&mut cpu.bus, base, &[0xAB; 0x3900]).unwrap();

        assert!(heap.free(&memory, &mut cpu.bus, b));
        let after = bytes(&cpu, &memory, base, 0x3900);
        assert!(after[..0x1000].iter().all(|&x| x == 0xAB), "a's page");
        assert!(after[0x1000..0x3000].iter().all(|&x| x == 0), "b's pages");
        assert!(after[0x3000..].iter().all(|&x| x == 0xAB), "c's page");

        // Freeing a leaves the first page free as a whole.
        assert!(heap.free(&memory, &mut cpu.bus, a));
        let after = bytes(&cpu, &memory, base, 0x3900);
        assert!(after[..0x3000].iter().all(|&x| x == 0));
        assert!(after[0x3000..].iter().all(|&x| x == 0xAB));

        // A block that shrinks in place frees the pages after its end.
        let d = heap.alloc(&mut memory, &mut cpu.bus, 0x3000).unwrap();
        assert_eq!(d, base);
        memory.write(&mut cpu.bus, d, &[0xCD; 0x3000]).unwrap();
        assert!(heap.resize_in_place(&mut memory, &mut cpu.bus, d, 0x10));
        let after = bytes(&cpu, &memory, base, 0x3000);
        assert!(after[..0x1000].iter().all(|&x| x == 0xCD), "d's page");
        assert!(after[0x1000..].iter().all(|&x| x == 0), "its freed pages");
    }

    /// The 16-bit global heap's calls leave the bytes of what they give
    /// up as they are.
    #[test]
    fn keeping_bytes_zeroes_nothing() {
        let (mut cpu, mut memory, mut heap) = real_heap(0x10000);
        let base = heap.base;
        let a = heap.alloc(&mut memory, &mut cpu.bus, 0x3000).unwrap();
        let b = heap.alloc(&mut memory, &mut cpu.bus, 0x100).unwrap();
        assert_eq!((a, b), (base, base + 0x3000));
        memory.write(&mut cpu.bus, base, &[0xAB; 0x3100]).unwrap();

        assert!(heap.resize_in_place_keeping_bytes(&mut memory, &mut cpu.bus, a, 0x10));
        assert!(heap.free_keeping_bytes(b));
        let after = bytes(&cpu, &memory, base, 0x3100);
        assert!(after.iter().all(|&x| x == 0xAB));
    }

    /// The bytes just past a block that ends on a page boundary can be
    /// read, as on Windows, where the next block's header or the heap's
    /// end marker is there. Leadfoot reads two bytes past a picture of
    /// 0xE1000 bytes.
    #[test]
    fn bytes_past_a_block_are_committed() {
        let (mut cpu, mut memory, mut heap) = real_heap(0);
        let a = heap.alloc(&mut memory, &mut cpu.bus, 0xE1000).unwrap();
        assert_eq!(a, heap.base);
        assert_eq!(bytes(&cpu, &memory, a + 0xE1000, TAIL), vec![0; 16]);

        // And so are the bytes past one that grows in place to a page's
        // end.
        let b = heap.alloc(&mut memory, &mut cpu.bus, 0x10).unwrap();
        assert_eq!(b, a + 0xE1000);
        assert!(heap.resize_in_place(&mut memory, &mut cpu.bus, b, 0x2000));
        assert_eq!(bytes(&cpu, &memory, b + 0x2000, TAIL), vec![0; 16]);
    }

    /// A block as large as a range doesn't end at the range's end: the
    /// heap takes a range with room for the bytes past it, and a range
    /// keeps them free, so they are the heap's own, as Windows 98's end
    /// marker is.
    #[test]
    fn a_range_keeps_the_bytes_past_its_last_block() {
        let (mut cpu, mut memory, mut heap) = real_heap(0);
        let a = heap.alloc(&mut memory, &mut cpu.bus, GROWTH).unwrap();
        assert_ne!(a, heap.base, "the first range has no room for its tail");
        assert_eq!(bytes(&cpu, &memory, a + GROWTH, TAIL), vec![0; 16]);

        // The first range's largest piece, as HeapCompact says it, fits
        // there and leaves the tail; a block grown in place does too.
        let largest = heap.largest_free();
        assert_eq!(largest, GROWTH - TAIL);
        let b = heap.alloc(&mut memory, &mut cpu.bus, largest).unwrap();
        assert_eq!(b, heap.base);
        assert_eq!(bytes(&cpu, &memory, b + largest, TAIL), vec![0; 16]);
        assert!(heap.resize_in_place(&mut memory, &mut cpu.bus, b, 0x10));
        assert!(!heap.resize_in_place(&mut memory, &mut cpu.bus, b, GROWTH));
        assert!(heap.resize_in_place(&mut memory, &mut cpu.bus, b, largest));

        // A block that fills its range, as one in a state saved before
        // ranges kept their tail free does, can still shrink in place.
        assert!(heap.free(&memory, &mut cpu.bus, b));
        heap.blocks.insert(heap.base, GROWTH);
        assert!(heap.resize_in_place(&mut memory, &mut cpu.bus, heap.base, GROWTH - 8));
        assert!(!heap.resize_in_place(&mut memory, &mut cpu.bus, heap.base, GROWTH + 8));
    }

    /// A committed region of `len` bytes for `adopt`: where it starts.
    fn region(cpu: &mut Cpu, memory: &mut Memory, len: u32) -> u32 {
        let len = len.next_multiple_of(PAGE);
        let base = memory
            .reserve_region(None, len, PRIVATE, SHARED, PAGE_READWRITE, MEM_PRIVATE)
            .expect("address space");
        memory
            .commit_paged(&mut cpu.bus, base, len, PAGE_READWRITE)
            .expect("pages");
        base
    }

    /// A block with a range of its own is the heap's, and no other block
    /// goes in its range.
    #[test]
    fn a_range_of_one_block_takes_no_other() {
        let (mut cpu, mut memory, mut heap) = real_heap(0);
        let n = 0x2FF0;
        let base = region(&mut cpu, &mut memory, Heap::alone_len(n).unwrap());
        let largest = heap.largest_free();
        let block = heap.adopt(&memory, base, n).unwrap();
        assert_eq!(block, base + LEAD);
        assert!(heap.has(block) && !heap.has(base));
        assert_eq!(heap.size(block), Some(n));
        assert_eq!(heap.largest_free(), largest);
        // The bytes around it are there: a program can write the row in
        // front of a picture.
        assert_eq!(bytes(&cpu, &memory, base, LEAD), vec![0; LEAD as usize]);
        assert_eq!(bytes(&cpu, &memory, block + n, TAIL), vec![0; 16]);
        let range = base..base + LEAD + 0x4000;
        for size in [16, n, 0x800] {
            let at = heap.alloc(&mut memory, &mut cpu.bus, size).unwrap();
            assert!(!range.contains(&at), "{size:X} at {at:X}");
        }
        // A region too short for the block and its tail isn't taken, nor
        // an address that starts none, nor one taken already.
        let short = region(&mut cpu, &mut memory, LEAD + 0x1000);
        assert_eq!(heap.adopt(&memory, short, 0x1000), None);
        assert_eq!(heap.adopt(&memory, short + 8, 8), None);
        assert_eq!(heap.adopt(&memory, base, n), None);
    }

    /// Only `disown` takes such a block back; the heap's own calls leave
    /// it, and `disown` leaves the other blocks.
    #[test]
    fn only_disown_takes_a_range_of_one_block_back() {
        let (mut cpu, mut memory, mut heap) = real_heap(0);
        let base = region(&mut cpu, &mut memory, LEAD + 0x3000);
        let block = heap.adopt(&memory, base, 0x2000).unwrap();
        assert_eq!(heap.alone_base(block), Some(base));
        let other = heap.alloc(&mut memory, &mut cpu.bus, 0x100).unwrap();
        assert!(!heap.free(&memory, &mut cpu.bus, block));
        assert!(!heap.free_keeping_bytes(block));
        assert!(!heap.resize_in_place(&mut memory, &mut cpu.bus, block, 8));
        assert!(!heap.resize_in_place(&mut memory, &mut cpu.bus, block, 0x2800));
        assert_eq!(heap.size(block), Some(0x2000));
        assert_eq!(heap.alone_base(other), None);
        assert!(!heap.disown(other));
        assert!(!heap.disown(block));
        assert!(heap.has(other));
        assert!(heap.disown(base));
        assert!(!heap.has(block));
        assert!(!heap.disown(base));
        assert!(heap.alone.is_empty());
        assert!(heap.free(&memory, &mut cpu.bus, other));
    }

    /// A state from before the `LEAD` has such blocks at their ranges'
    /// starts, and they go back all the same.
    #[test]
    fn a_block_at_the_start_of_its_range_goes_back() {
        let mut heap = heap(&[0x20_0000], 0x2000);
        heap.alone.push(Segment {
            base: 0x8_0000,
            reserved: 0x1_0000,
            committed: 0x1000,
        });
        heap.blocks.insert(0x8_0000, 0x800);
        assert_eq!(heap.alone_base(0x8_0000), Some(0x8_0000));
        assert!(heap.is_alone(0x8_0000));
        assert_eq!(heap.alone_base(0x8_0008), None);
        assert!(heap.disown(0x8_0000));
        assert!(!heap.has(0x8_0000) && heap.alone.is_empty());
    }

    /// A block with a range of its own coming and going leaves every
    /// hint where it was: a program that makes and releases surfaces
    /// doesn't have each allocation between them walk all the blocks.
    #[test]
    fn a_range_of_one_block_that_goes_leaves_the_hints() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut memory = Memory::default();
        let mut heap = heap(&[0x20_0000], 0x2000);
        let len = LEAD + 0x1000;
        let at = memory.reserve_region(Some(0x8_0000), len, 0, 0x8000_0000, 4, MEM_PRIVATE);
        assert_eq!(at, Some(0x8_0000));
        for _ in 0..10 {
            heap.alloc(&mut memory, &mut cpu.bus, 48).unwrap();
        }
        let before = heap.hints.clone();
        // No block up to the tenth, at 0x20_01B0, has room in front.
        assert_eq!(before, [(48, 0x20_01B1)]);
        assert!(heap.adopt(&memory, 0x8_0000, 0x800).is_some());
        assert_eq!(heap.hints, before);
        assert!(heap.disown(0x8_0000));
        assert_eq!(heap.hints, before);
    }

    /// A state keeps the ranges of one block. A heap of a state from
    /// before them has none, whatever the one it is loaded over had.
    #[test]
    fn an_older_states_heap_has_no_ranges_of_one_block() {
        use crate::savestate::{Reader, State, Writer};
        let mut saved = heap(&[0x20_0000], 0x2000);
        saved.blocks = BTreeMap::from([(0x8_0000, 0x800), (0x20_0000, 0x10)]);
        saved.alone.push(Segment {
            base: 0x8_0000,
            reserved: 0x1000,
            committed: 0x1000,
        });
        let mut w = Writer::new();
        w.section(b"TEST", ALONE_SAVED, |w| saved.save(w));
        let mut r = Reader::new(&w.buf);
        let mut section = r.section(b"TEST", ALONE_SAVED).unwrap();
        let mut back = Heap::default();
        back.load(&mut section).unwrap();
        assert!(section.is_empty());
        assert!(back.is_alone(0x8_0000));
        assert_eq!(back.size(0x8_0000), Some(0x800));
        // Version 122 ended a heap with its flags.
        let mut w = Writer::new();
        w.section(b"TEST", ALONE_SAVED - 1, |w| {
            saved.base.save(w);
            saved.segments.save(w);
            vec![(0x20_0000u32, 0x10u32)].save(w);
            saved.growable.save(w);
            saved.flags.save(w);
        });
        let mut r = Reader::new(&w.buf);
        let versions = [ALONE_SAVED - 1, ALONE_SAVED];
        let mut section = r.section_of(b"TEST", &versions).unwrap();
        back.load(&mut section).unwrap();
        assert!(section.is_empty());
        assert!(back.alone.is_empty());
        assert_eq!(back.blocks, BTreeMap::from([(0x20_0000, 0x10)]));
    }

    /// The map of blocks saves the bytes the sorted list of (address,
    /// size) pairs it replaced saved, so states load across the change.
    #[test]
    fn blocks_save_as_the_sorted_list_did() {
        use crate::savestate::{State, Writer};
        let mut heap = heap(&[0x20_0000], 0x2000);
        heap.blocks = BTreeMap::from([(0x20_0040, 0x20), (0x20_0000, 0x10)]);
        let mut map = Writer::new();
        heap.blocks.save(&mut map);
        let mut list = Writer::new();
        vec![(0x20_0000u32, 0x10u32), (0x20_0040, 0x20)].save(&mut list);
        assert_eq!(map.buf, list.buf);
    }

    /// The walk gives the ordinary ranges' pieces, then the blocks with
    /// ranges of their own.
    #[test]
    fn walk_gives_ranges_of_one_block_last() {
        let (mut cpu, mut memory, mut heap) = real_heap(0);
        let a = heap.alloc(&mut memory, &mut cpu.bus, 0x10).unwrap();
        let mut before = Vec::new();
        let mut piece = heap.piece_after(None);
        while let Some(p) = piece {
            before.push(p);
            piece = heap.piece_after(Some(p.0));
        }
        assert_eq!(before[0], (a, 0x10, false));
        let base = region(&mut cpu, &mut memory, LEAD + 0x3000);
        let block = heap.adopt(&memory, base, 0x2FE0).unwrap();
        let mut pieces = Vec::new();
        let mut piece = heap.piece_after(None);
        while let Some(p) = piece {
            pieces.push(p);
            piece = heap.piece_after(Some(p.0));
        }
        before.push((base, LEAD, true));
        before.push((block, 0x2FE0, false));
        before.push((block + 0x2FE0, 0x20, true));
        assert_eq!(pieces, before);
    }

    /// First fit with the hints gives what it gives without them while
    /// blocks with ranges of their own come and go between the ranges.
    #[test]
    fn hints_keep_first_fit_with_ranges_of_one_block() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut memory = Memory::default();
        let mut heap = heap(&[0x20_0000, 0x10_0000, 0x30_0000], 0x2000);
        let mut seed = 0x1234_5678u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 8
        };
        let places: Vec<u32> = [0x8_0000, 0x18_0000, 0x28_0000, 0x38_0000]
            .into_iter()
            .flat_map(|at| [at, at + 0x1_0000])
            .collect();
        for &at in &places {
            let len = LEAD + 0x1000;
            let got = memory.reserve_region(Some(at), len, 0, 0x8000_0000, 4, MEM_PRIVATE);
            assert_eq!(got, Some(at));
        }
        let mut live = Vec::new();
        let mut alone = Vec::new();
        for _ in 0..20_000 {
            let roll = next();
            match roll % 10 {
                0..=3 => {
                    let size = 1 + next() % 400;
                    let expected = plain_alloc(&heap, &mut cpu, size);
                    let got = heap.alloc(&mut memory, &mut cpu.bus, size);
                    assert_eq!(got, expected, "alloc of {size}");
                    live.extend(got);
                }
                4..=6 if !live.is_empty() => {
                    let at = live.swap_remove(next() as usize % live.len());
                    assert!(heap.free(&memory, &mut cpu.bus, at));
                }
                7 if !live.is_empty() => {
                    let at = live[next() as usize % live.len()];
                    let size = 1 + next() % 120;
                    heap.resize_in_place(&mut memory, &mut cpu.bus, at, size);
                }
                8 => {
                    let at = places[next() as usize % places.len()];
                    if !alone.contains(&at) {
                        assert!(heap.adopt(&memory, at, 0x800).is_some());
                        alone.push(at);
                    }
                }
                9 if !alone.is_empty() => {
                    let at = alone.swap_remove(next() as usize % alone.len());
                    assert!(heap.disown(at));
                }
                _ => {}
            }
        }
    }

    /// A walk of the pieces, as Heap32First and Heap32Next take them,
    /// gives the blocks and the free gaps between them, range by range in
    /// the ranges' order, up to the end of what is committed.
    #[test]
    fn walk_gives_blocks_and_gaps_in_range_order() {
        let mut heap = heap(&[0x20_0000, 0x10_0000], 0x100);
        heap.blocks = BTreeMap::from([
            (0x10_0010, 0xF0),
            (0x20_0000, 0x10),
            (0x20_0018, 5),
            (0x20_0040, 0x20),
        ]);
        let mut pieces = Vec::new();
        let mut piece = heap.piece_after(None);
        while let Some(p) = piece {
            pieces.push(p);
            piece = heap.piece_after(Some(p.0));
        }
        assert_eq!(
            pieces,
            [
                (0x20_0000, 0x10, false),
                (0x20_0010, 8, true),
                (0x20_0018, 5, false),
                (0x20_0020, 0x20, true),
                (0x20_0040, 0x20, false),
                (0x20_0060, 0xA0, true),
                (0x10_0000, 0x10, true),
                (0x10_0010, 0xF0, false),
            ]
        );
        assert_eq!(heap.piece_after(Some(0x40_0000)), None);
    }
}
