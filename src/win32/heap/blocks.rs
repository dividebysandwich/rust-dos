//! A heap's blocks, each one's size by its address, and an index of the
//! free gaps in front of them for first fit.
//!
//! The gap in front of a block runs from the end of the block before it
//! in address order to its start (from 0 for the first block). The index
//! is a treap keyed by address that keeps, for each subtree, the largest
//! gap in it, so the first block at or above an address with a gap of at
//! least some length in front of it is found in about the logarithm of
//! the number of blocks, however many full blocks come before it. Only
//! the map is saved: the index is built again from it when a state is
//! loaded.

use super::extent;
use crate::savestate::{Reader, Result, State, Writer};
use std::collections::BTreeMap;

/// No node: an empty subtree.
const NIL: u32 = u32::MAX;

#[derive(Clone, Debug)]
struct Node {
    /// A block's address.
    key: u32,
    /// The free bytes in front of it.
    gap: u32,
    /// The largest `gap` in the subtree this node heads.
    max: u32,
    /// The treap's heap order: a parent's is at least its children's.
    priority: u32,
    left: u32,
    right: u32,
}

#[derive(Clone)]
pub struct Blocks {
    map: BTreeMap<u32, u32>,
    nodes: Vec<Node>,
    /// The nodes in `nodes` that no block uses, to be used again.
    spare: Vec<u32>,
    root: u32,
    /// Ranges of the heap that first fit found no room in: none of their
    /// free pieces, the gaps between their blocks and the room at their
    /// ends, holds `len` bytes or more. A block that goes or changes size
    /// in a range takes its entry out; one that comes only fills a piece,
    /// so the entries hold. A program with several full ranges in front
    /// of the one with room then has each allocation skip them without a
    /// search. Keyed by where the range starts, as ranges don't overlap.
    /// Not saved, nor kept when a state loads.
    full: BTreeMap<u32, Full>,
}

/// A range of the heap, up to `end`, with no free piece of `len` bytes
/// or more.
#[derive(Clone, Copy, Debug)]
pub struct Full {
    pub end: u64,
    pub len: u32,
}

impl Default for Blocks {
    fn default() -> Blocks {
        Blocks {
            map: BTreeMap::new(),
            nodes: Vec::new(),
            spare: Vec::new(),
            root: NIL,
            full: BTreeMap::new(),
        }
    }
}

impl std::fmt::Debug for Blocks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.map.fmt(f)
    }
}

/// Reading the blocks reads the map. There is no `DerefMut`: changes go
/// through `insert`, `remove` and `clear`, which keep the index.
impl std::ops::Deref for Blocks {
    type Target = BTreeMap<u32, u32>;
    fn deref(&self) -> &BTreeMap<u32, u32> {
        &self.map
    }
}

impl From<BTreeMap<u32, u32>> for Blocks {
    fn from(map: BTreeMap<u32, u32>) -> Blocks {
        let mut blocks = Blocks {
            map,
            ..Blocks::default()
        };
        blocks.rebuild();
        blocks
    }
}

/// Where a block of `size` at `start` ends. A size with no extent can't
/// be given out, so such a block leaves no gap after it.
fn end(start: u32, size: u32) -> u64 {
    start as u64 + extent(size).map_or(1 << 32, u64::from)
}

/// A treap priority for `key`: its bits mixed (MurmurHash3's finalizer),
/// so blocks at regular addresses still make a balanced tree.
fn priority(key: u32) -> u32 {
    let mut h = key;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

impl Blocks {
    /// Set the size of the block at `at`, adding it if there is none
    /// there: the size it had.
    pub fn insert(&mut self, at: u32, size: u32) -> Option<u32> {
        let old = self.map.insert(at, size);
        if old.is_none() {
            let gap = self.gap_before(at);
            let (left, right) = self.split(self.root, at);
            let node = self.node(at, gap);
            let left = self.merge(left, node);
            self.root = self.merge(left, right);
        } else {
            self.widened(at);
        }
        self.refresh_after(at);
        old
    }

    /// Take the block at `at` out: its size.
    pub fn remove(&mut self, at: u32) -> Option<u32> {
        let size = self.map.remove(&at)?;
        self.root = self.unlink(self.root, at);
        self.refresh_after(at);
        self.widened(at);
        Some(size)
    }

    /// Whether the range that starts at `base` is known to have no free
    /// piece of `len` bytes or more.
    pub fn is_full(&self, base: u32, len: u32) -> bool {
        self.full.get(&base).is_some_and(|f| len >= f.len)
    }

    /// Remember that the range `base..end` has no free piece of `len`
    /// bytes or more.
    pub fn set_full(&mut self, base: u32, end: u64, len: u32) {
        let f = self.full.entry(base).or_insert(Full { end, len });
        f.len = f.len.min(len);
    }

    /// The ranges it is known to have no room in.
    #[cfg(test)]
    pub fn full(&self) -> impl Iterator<Item = (u32, Full)> + '_ {
        self.full.iter().map(|(&base, &f)| (base, f))
    }

    /// A piece of the range that holds `at` may have grown: forget what
    /// was known of it.
    fn widened(&mut self, at: u32) {
        let Some((&base, f)) = self.full.range(..=at).next_back() else {
            return;
        };
        if (at as u64) < f.end {
            self.full.remove(&base);
        }
    }

    pub fn clear(&mut self) {
        *self = Blocks::default();
    }

    /// The first block that starts at `from` or above it and below `to`
    /// with a gap of `len` bytes or more in front of it: where that gap
    /// starts, and the block's address.
    pub fn first_gap(&self, from: u64, to: u64, len: u32) -> Option<(u32, u32)> {
        let n = &self.nodes[self.first(self.root, from, to, len, false, false)? as usize];
        Some((n.key - n.gap, n.key))
    }

    /// The free bytes between the block before `at` and `at`.
    fn gap_before(&self, at: u32) -> u32 {
        let start = match self.map.range(..at).next_back() {
            Some((&start, &size)) => end(start, size),
            None => 0,
        };
        (at as u64).saturating_sub(start) as u32
    }

    /// The gap in front of the first block above `at` changed: index it
    /// again.
    fn refresh_after(&mut self, at: u32) {
        let next = at
            .checked_add(1)
            .and_then(|from| self.map.range(from..).next());
        if let Some((&next, _)) = next {
            let gap = self.gap_before(next);
            self.set_gap(self.root, next, gap);
        }
    }

    /// The index built again from the map.
    fn rebuild(&mut self) {
        self.nodes.clear();
        self.spare.clear();
        self.full.clear();
        self.root = NIL;
        let gaps: Vec<(u32, u32)> = self
            .map
            .keys()
            .map(|&at| (at, self.gap_before(at)))
            .collect();
        for (at, gap) in gaps {
            let (left, right) = self.split(self.root, at);
            let node = self.node(at, gap);
            let left = self.merge(left, node);
            self.root = self.merge(left, right);
        }
    }

    /// A new node of one key.
    fn node(&mut self, key: u32, gap: u32) -> u32 {
        let node = Node {
            key,
            gap,
            max: gap,
            priority: priority(key),
            left: NIL,
            right: NIL,
        };
        match self.spare.pop() {
            Some(i) => {
                self.nodes[i as usize] = node;
                i
            }
            None => {
                self.nodes.push(node);
                self.nodes.len() as u32 - 1
            }
        }
    }

    fn max(&self, t: u32) -> u32 {
        if t == NIL {
            0
        } else {
            self.nodes[t as usize].max
        }
    }

    /// Work out `t`'s `max` from its gap and its children's.
    fn pull(&mut self, t: u32) {
        let n = &self.nodes[t as usize];
        let max = n.gap.max(self.max(n.left)).max(self.max(n.right));
        self.nodes[t as usize].max = max;
    }

    /// The subtree `t` cut in two: the keys below `key`, and the others.
    fn split(&mut self, t: u32, key: u32) -> (u32, u32) {
        if t == NIL {
            return (NIL, NIL);
        }
        let n = &self.nodes[t as usize];
        if n.key < key {
            let (l, r) = self.split(n.right, key);
            self.nodes[t as usize].right = l;
            self.pull(t);
            (t, r)
        } else {
            let (l, r) = self.split(n.left, key);
            self.nodes[t as usize].left = r;
            self.pull(t);
            (l, t)
        }
    }

    /// The subtrees `a` and `b`, every key of `a` below every key of
    /// `b`, made one.
    fn merge(&mut self, a: u32, b: u32) -> u32 {
        if a == NIL {
            return b;
        }
        if b == NIL {
            return a;
        }
        if self.nodes[a as usize].priority > self.nodes[b as usize].priority {
            let right = self.merge(self.nodes[a as usize].right, b);
            self.nodes[a as usize].right = right;
            self.pull(a);
            a
        } else {
            let left = self.merge(a, self.nodes[b as usize].left);
            self.nodes[b as usize].left = left;
            self.pull(b);
            b
        }
    }

    /// The subtree `t` without the node of `key`.
    fn unlink(&mut self, t: u32, key: u32) -> u32 {
        if t == NIL {
            return NIL;
        }
        let n = &self.nodes[t as usize];
        if key < n.key {
            let left = self.unlink(n.left, key);
            self.nodes[t as usize].left = left;
        } else if key > n.key {
            let right = self.unlink(n.right, key);
            self.nodes[t as usize].right = right;
        } else {
            let (left, right) = (n.left, n.right);
            self.spare.push(t);
            return self.merge(left, right);
        }
        self.pull(t);
        t
    }

    /// Set the gap of `key`'s node in the subtree `t`.
    fn set_gap(&mut self, t: u32, key: u32, gap: u32) {
        if t == NIL {
            return;
        }
        let n = &self.nodes[t as usize];
        if key < n.key {
            self.set_gap(n.left, key, gap);
        } else if key > n.key {
            self.set_gap(n.right, key, gap);
        } else {
            self.nodes[t as usize].gap = gap;
        }
        self.pull(t);
    }

    /// The node of the lowest key of the subtree `t` in `from..to` whose
    /// gap holds `len` bytes. `above` says that every key of `t` is
    /// `from` or more, and `below` that every key is under `to`, as the
    /// ancestors' keys show. Subtrees whose largest gap is smaller are
    /// skipped whole, and one that lies in the range whole is searched by
    /// the largest gaps alone (`descend`): a block of another range below
    /// `from` with a large gap in front of it would otherwise have every
    /// node on the way down search its left subtree again.
    fn first(&self, t: u32, from: u64, to: u64, len: u32, above: bool, below: bool) -> Option<u32> {
        if t == NIL || self.nodes[t as usize].max < len {
            return None;
        }
        if above && below {
            return Some(self.descend(t, len));
        }
        let n = &self.nodes[t as usize];
        let key = n.key as u64;
        if key < from {
            return self.first(n.right, from, to, len, above, below);
        }
        if key >= to {
            return self.first(n.left, from, to, len, above, below);
        }
        if let Some(found) = self.first(n.left, from, to, len, above, true) {
            return Some(found);
        }
        if n.gap >= len {
            return Some(t);
        }
        self.first(n.right, from, to, len, true, below)
    }

    /// The node of the lowest key whose gap holds `len` bytes in the
    /// subtree `t`, whose largest gap holds them.
    fn descend(&self, mut t: u32, len: u32) -> u32 {
        loop {
            let n = &self.nodes[t as usize];
            if self.max(n.left) >= len {
                t = n.left;
            } else if n.gap >= len {
                return t;
            } else {
                t = n.right;
            }
        }
    }

    /// Panic unless the index holds every block of the map, in order, with
    /// the gap in front of it, and each node's `max` and priority hold.
    #[cfg(test)]
    pub fn check(&self) {
        fn walk(b: &Blocks, t: u32, out: &mut Vec<(u32, u32)>) -> u32 {
            if t == NIL {
                return 0;
            }
            let n = &b.nodes[t as usize];
            for child in [n.left, n.right] {
                if child != NIL {
                    assert!(b.nodes[child as usize].priority <= n.priority, "heap order");
                }
            }
            let left = walk(b, n.left, out);
            out.push((n.key, n.gap));
            let right = walk(b, n.right, out);
            let max = n.gap.max(left).max(right);
            assert_eq!(n.max, max, "max of the subtree at {:X}", n.key);
            max
        }
        let mut indexed = Vec::new();
        walk(self, self.root, &mut indexed);
        let expected: Vec<(u32, u32)> = self
            .map
            .keys()
            .map(|&at| (at, self.gap_before(at)))
            .collect();
        assert_eq!(indexed, expected, "the index and the blocks disagree");
        assert_eq!(self.nodes.len(), self.map.len() + self.spare.len());
    }
}

/// The map's bytes, as before the index: the index isn't saved.
impl State for Blocks {
    fn save(&self, w: &mut Writer) {
        self.map.save(w);
    }
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        self.map.load(r)?;
        self.rebuild();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks added, resized and taken out in a fixed random order keep
    /// the index in step with the map, and `first_gap` gives what a walk
    /// of the map gives.
    #[test]
    fn the_index_follows_the_blocks() {
        let mut seed = 0x2545_F491u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 8
        };
        let mut blocks = Blocks::default();
        for i in 0..5_000 {
            let at = 0x1000 + (next() % 512) * 8;
            match next() % 3 {
                0 | 1 => {
                    blocks.insert(at, 1 + next() % 40);
                }
                _ => {
                    blocks.remove(at);
                }
            }
            if i % 7 == 0 {
                blocks.check();
            }
            let len = 8 * (1 + next() % 6);
            let from = 0x1000 + (next() % 512) as u64 * 8;
            let to = from + (next() % 2048) as u64;
            assert_eq!(
                blocks.first_gap(from, to, len),
                walk(&blocks, from, to, len)
            );
        }
        blocks.check();
        while let Some((&at, _)) = blocks.map.iter().next() {
            blocks.remove(at);
        }
        blocks.check();
        assert_eq!(blocks.root, NIL);
    }

    /// What `first_gap` gives, found by walking the map.
    fn walk(blocks: &Blocks, from: u64, to: u64, len: u32) -> Option<(u32, u32)> {
        let mut before = None;
        for (&at, &size) in blocks.map.iter() {
            let start = before.unwrap_or(0);
            before = Some(end(at, size));
            if (at as u64) < from {
                continue;
            }
            if at as u64 >= to {
                break;
            }
            if (at as u64).saturating_sub(start) >= len as u64 {
                return Some((start as u32, at));
            }
        }
        None
    }

    /// The gaps of a small heap, and the first of each length.
    #[test]
    fn first_gap_finds_the_lowest_gap_that_holds_a_length() {
        // Gaps in front: 0x100 at 0x100, 8 at 0x118, 0x28 at 0x150, 0 at
        // 0x160, 0x10 at 0x178.
        let blocks = Blocks::from(BTreeMap::from([
            (0x100, 0x10),
            (0x118, 0x10),
            (0x150, 0x10),
            (0x160, 0x8),
            (0x178, 0x8),
        ]));
        blocks.check();
        assert_eq!(blocks.first_gap(0x101, 0x200, 8), Some((0x110, 0x118)));
        assert_eq!(blocks.first_gap(0x101, 0x200, 0x10), Some((0x128, 0x150)));
        assert_eq!(blocks.first_gap(0x151, 0x200, 0x10), Some((0x168, 0x178)));
        assert_eq!(blocks.first_gap(0x101, 0x178, 0x10), Some((0x128, 0x150)));
        assert_eq!(blocks.first_gap(0x151, 0x178, 0x10), None);
        assert_eq!(blocks.first_gap(0x101, 0x200, 0x30), None);
        assert_eq!(blocks.first_gap(0, 0x200, 0x30), Some((0, 0x100)));
    }

    /// A state holds the map's bytes only, and the index is built again
    /// when it loads, over whatever the blocks held before.
    #[test]
    fn a_loaded_state_builds_the_index_again() {
        let saved = Blocks::from(BTreeMap::from([(0x100, 0x10), (0x140, 0x8)]));
        let mut w = Writer::new();
        saved.save(&mut w);
        let mut list = Writer::new();
        vec![(0x100u32, 0x10u32), (0x140, 0x8)].save(&mut list);
        assert_eq!(w.buf, list.buf);

        let mut back = Blocks::from(BTreeMap::from([(0x120, 0x40)]));
        let mut r = Reader::new(&w.buf);
        back.load(&mut r).unwrap();
        back.check();
        assert_eq!(back.first_gap(0x101, 0x200, 0x30), Some((0x110, 0x140)));
    }
}
