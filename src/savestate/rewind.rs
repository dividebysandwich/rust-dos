//! Rewind: the machine's states of the last minutes, to go back through
//! (held Alt+F11). A state is taken every `rewind_interval` of emulated
//! time (two seconds by default); the newest is kept whole, and each
//! one before it as what it takes to go back to it from the one after: a
//! delta.
//!
//! A delta goes section by section (see machine.rs) and block by block:
//! a block that didn't change is marked so, and one that did is kept XOR
//! the same bytes of the newer state, mostly zeros, deflated. A section
//! whose length changed (a queue grew) is compared both from its start and
//! from its end, so the blocks after the change still line up.
//!
//! The deltas take as much memory as `rewind_memory` allows; the oldest go
//! first.
//!
//! A step back keeps what it takes to go forward again, a delta from the
//! state stepped to back to the one stepped from, so that the player can
//! step forward again as far as rewinding started. Those deltas go once
//! the machine runs on and its next state is kept.

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use std::collections::VecDeque;
use std::io::{Read, Write};

/// The bytes compared at a time.
const BLOCK: usize = 4096;
/// How a block of the older state is kept: XOR the newer state's bytes
/// at the same place from the section's start or from its end, or as
/// those bytes, the same (a block that didn't change takes no more).
const FROM_START: u8 = 0;
const FROM_END: u8 = 1;
const SAME_FROM_START: u8 = 2;
const SAME_FROM_END: u8 = 3;

/// The sections of a state: where each starts and ends, its header
/// included.
fn sections(state: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 10 <= state.len() {
        let len = u32::from_le_bytes(state[at + 6..at + 10].try_into().unwrap()) as usize;
        let end = (at + 10).saturating_add(len).min(state.len());
        out.push((at, end));
        at = end;
    }
    if at < state.len() {
        out.push((at, state.len()));
    }
    out
}

/// The part of `other` that lies under `len` bytes placed at `at`: the
/// range of those bytes and the range of `other`'s.
fn overlap(len: usize, other: &[u8], at: isize) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let lo = at.max(0);
    let hi = (at + len as isize).min(other.len() as isize);
    if lo >= hi {
        return (0..0, 0..0);
    }
    let (lo, hi) = (lo as usize, hi as usize);
    let first = (lo as isize - at) as usize;
    (first..first + (hi - lo), lo..hi)
}

/// XOR `block` into `out` with the bytes of `other` from `at` on (zeros
/// where `other` has none).
fn xor_into(out: &mut Vec<u8>, block: &[u8], other: &[u8], at: isize) {
    let start = out.len();
    out.extend_from_slice(block);
    let (mine, theirs) = overlap(block.len(), other, at);
    for (b, o) in out[start + mine.start..start + mine.end].iter_mut().zip(&other[theirs]) {
        *b ^= o;
    }
}

/// How many bytes of `block` differ from `other` from `at` on.
fn differences(block: &[u8], other: &[u8], at: isize) -> usize {
    let (mine, theirs) = overlap(block.len(), other, at);
    let outside = block[..mine.start].iter().chain(&block[mine.end..]).filter(|&&b| b != 0).count();
    outside + block[mine].iter().zip(&other[theirs]).filter(|(b, o)| b != o).count()
}

/// What `undo` needs to make `old` from `new`.
pub fn delta(old: &[u8], new: &[u8]) -> Vec<u8> {
    let (old_sections, new_sections) = (sections(old), sections(new));
    let mut out = Vec::with_capacity(old.len());
    out.extend_from_slice(&(old_sections.len() as u32).to_le_bytes());
    for (i, &(start, end)) in old_sections.iter().enumerate() {
        let o = &old[start..end];
        // The newer state's section of the same place and tag, if it has
        // one.
        let n = new_sections
            .get(i)
            .map(|&(s, e)| &new[s..e])
            .filter(|n| n.len() >= 4 && o.len() >= 4 && n[..4] == o[..4]);
        out.extend_from_slice(&(o.len() as u32).to_le_bytes());
        out.push(n.is_some() as u8);
        let n = n.unwrap_or(&[]);
        let shift = n.len() as isize - o.len() as isize;
        for at in (0..o.len()).step_by(BLOCK) {
            let block = &o[at..(at + BLOCK).min(o.len())];
            let from_start = at as isize;
            let from_end = at as isize + shift;
            let same = |from: isize| from >= 0 && n.get(from as usize..from as usize + block.len()) == Some(block);
            if same(from_start) {
                out.push(SAME_FROM_START);
                continue;
            }
            if shift != 0 && same(from_end) {
                out.push(SAME_FROM_END);
                continue;
            }
            let end_is_better = shift != 0 && differences(block, n, from_end) < differences(block, n, from_start);
            if end_is_better {
                out.push(FROM_END);
                xor_into(&mut out, block, n, from_end);
            } else {
                out.push(FROM_START);
                xor_into(&mut out, block, n, from_start);
            }
        }
    }
    let mut deflate = DeflateEncoder::new(Vec::new(), Compression::fast());
    deflate.write_all(&out).expect("writing to memory");
    deflate.finish().expect("writing to memory")
}

/// The older state `delta` was made for, from the newer `new`.
pub fn undo(new: &[u8], delta: &[u8]) -> Result<Vec<u8>, String> {
    let mut raw = Vec::with_capacity(new.len());
    DeflateDecoder::new(delta).read_to_end(&mut raw).map_err(|e| format!("a damaged rewind step: {}", e))?;
    let bad = || "a damaged rewind step".to_string();
    let mut at = 0;
    let mut take = |len: usize| -> Result<&[u8], String> {
        let bytes = raw.get(at..at + len).ok_or_else(bad)?;
        at += len;
        Ok(bytes)
    };
    let new_sections = sections(new);
    let count = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
    let mut old = Vec::with_capacity(new.len());
    for i in 0..count {
        let len = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let aligned = take(1)?[0] != 0;
        let n = match new_sections.get(i) {
            Some(&(s, e)) if aligned => &new[s..e],
            _ => &[][..],
        };
        let shift = n.len() as isize - len as isize;
        for block_at in (0..len).step_by(BLOCK) {
            let size = BLOCK.min(len - block_at);
            let how = take(1)?[0];
            let from = if matches!(how, FROM_END | SAME_FROM_END) { block_at as isize + shift } else { block_at as isize };
            if matches!(how, SAME_FROM_START | SAME_FROM_END) {
                let from = usize::try_from(from).map_err(|_| bad())?;
                old.extend_from_slice(n.get(from..from + size).ok_or_else(bad)?);
            } else {
                let bytes = take(size)?;
                xor_into(&mut old, bytes, n, from);
            }
        }
    }
    Ok(old)
}

/// The states kept: the newest whole, with its emulated time, and the
/// deltas back to each one before it, with theirs, oldest first. After
/// steps back, the deltas forward to the states stepped back from.
pub struct History {
    latest: Option<(u64, Vec<u8>)>,
    deltas: VecDeque<(u64, Vec<u8>)>,
    /// The deltas' bytes, and the most the deltas and the newest state may
    /// take.
    bytes: usize,
    budget: usize,
    /// The deltas forward to the states stepped back from, with their
    /// emulated times, the nearest last, and their bytes.
    forward: Vec<(u64, Vec<u8>)>,
    forward_bytes: usize,
    /// The state the last step went from, with its emulated time, until
    /// the delta to it is made (`settle`).
    unsettled: Option<Unsettled>,
}

/// The state a step went from, whose delta from the newest state isn't
/// made yet.
enum Unsettled {
    /// A step back went from this newer state: a delta forward.
    Newer(u64, Vec<u8>),
    /// A step forward went from this older state: a delta back.
    Older(u64, Vec<u8>),
}

impl History {
    pub fn new(budget: usize) -> Self {
        Self {
            latest: None,
            deltas: VecDeque::new(),
            bytes: 0,
            budget,
            forward: Vec::new(),
            forward_bytes: 0,
            unsettled: None,
        }
    }

    /// Keep `state`, of emulated time `at_ns`, as the newest. Returns the
    /// newest before it, now kept as a delta, whose memory can take the
    /// next state (`save_into`). The machine went on from the newest, so
    /// the states stepped back from can't be reached again.
    pub fn push(&mut self, at_ns: u64, state: Vec<u8>) -> Option<Vec<u8>> {
        if matches!(self.unsettled, Some(Unsettled::Older(..))) {
            self.settle();
        }
        self.drop_forward();
        let spent = self.latest.take().map(|(before, latest)| {
            let back = delta(&latest, &state);
            self.bytes += back.len();
            self.deltas.push_back((before, back));
            latest
        });
        self.latest = Some((at_ns, state));
        self.trim();
        spent
    }

    /// Drop the oldest states until they all fit the budget, the deltas
    /// forward counted.
    fn trim(&mut self) {
        let whole = self.latest.as_ref().map_or(0, |(_, s)| s.len());
        while self.bytes + self.forward_bytes + whole > self.budget
            && let Some((_, oldest)) = self.deltas.pop_front()
        {
            self.bytes -= oldest.len();
        }
    }

    fn drop_forward(&mut self) {
        self.forward.clear();
        self.forward_bytes = 0;
        self.unsettled = None;
    }

    /// Go back a state: the one before the newest becomes the newest, and
    /// is returned with its emulated time. None when there is none before.
    /// The delta forward again is made by the next call, or by `settle`,
    /// which the thread runs once it has handed the state over.
    pub fn step_back(&mut self) -> Option<(u64, &[u8])> {
        self.settle();
        let (at_ns, back) = self.deltas.pop_back()?;
        self.bytes -= back.len();
        let (newer_ns, latest) = self.latest.take()?;
        match undo(&latest, &back) {
            Ok(older) => {
                self.latest = Some((at_ns, older));
                self.unsettled = Some(Unsettled::Newer(newer_ns, latest));
            }
            Err(_) => {
                // Nothing before a damaged step can be reached either.
                self.deltas.clear();
                self.bytes = 0;
                self.latest = Some((newer_ns, latest));
                return None;
            }
        }
        self.latest.as_ref().map(|(at, state)| (*at, state.as_slice()))
    }

    /// Make the delta to the state the last step went from: forward after
    /// a step back, back after a step forward.
    pub fn settle(&mut self) {
        let Some((_, latest)) = &self.latest else {
            self.unsettled = None;
            return;
        };
        match self.unsettled.take() {
            Some(Unsettled::Newer(newer_ns, newer)) => {
                let ahead = delta(&newer, latest);
                self.forward_bytes += ahead.len();
                self.forward.push((newer_ns, ahead));
            }
            Some(Unsettled::Older(older_ns, older)) => {
                let back = delta(&older, latest);
                self.bytes += back.len();
                self.deltas.push_back((older_ns, back));
            }
            None => {}
        }
    }

    /// Go forward a state, to the one the last step back went from, which
    /// becomes the newest again, and is returned with its emulated time.
    /// None when no step back is left to undo. The delta back again is
    /// made as `step_back`'s delta forward is.
    pub fn step_forward(&mut self) -> Option<(u64, &[u8])> {
        self.settle();
        let (newer_ns, ahead) = self.forward.pop()?;
        self.forward_bytes -= ahead.len();
        let (at_ns, latest) = self.latest.take()?;
        match undo(&latest, &ahead) {
            Ok(newer) => {
                self.latest = Some((newer_ns, newer));
                self.unsettled = Some(Unsettled::Older(at_ns, latest));
            }
            Err(_) => {
                // Nothing after a damaged step can be reached either.
                self.drop_forward();
                self.latest = Some((at_ns, latest));
                return None;
            }
        }
        self.latest.as_ref().map(|(at, state)| (*at, state.as_slice()))
    }

    pub fn clear(&mut self) {
        self.latest = None;
        self.deltas.clear();
        self.bytes = 0;
        self.drop_forward();
    }

    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
        self.trim();
    }

    /// The states kept.
    pub fn len(&self) -> usize {
        self.latest.is_some() as usize + self.deltas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.latest.is_none()
    }

    /// The memory the states take, the deltas forward included.
    pub fn bytes(&self) -> usize {
        self.bytes + self.forward_bytes + self.latest.as_ref().map_or(0, |(_, s)| s.len())
    }
}

/// A `History` on a thread of its own, which packs the states the machine
/// hands it while the machine runs on. The thread hands back the memory
/// of the state it is done with, for the next state to be written into
/// (`buffer`): a state of a machine with a 3D card takes 100 MB or more,
/// and memory fresh from the system is faulted in page by page as it is
/// written, on the machine's thread. A clear lets that memory go with
/// the states, so that rewind turned off, or stopped by a state too large
/// for its memory, holds none, and the states of other hardware, of
/// another length, start in memory of their own.
#[cfg(not(target_arch = "wasm32"))]
pub struct Rewinder {
    tx: std::sync::mpsc::SyncSender<Message>,
    /// The memory of the last state the thread was done with, until the
    /// next state is written into it; none after a clear.
    spare: std::sync::Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    /// The states and clears handed over and not handled yet.
    pending: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// The length of the last state handed over since the last clear:
    /// the memory the next one starts with when no spare is back.
    last_len: std::cell::Cell<usize>,
}

#[cfg(not(target_arch = "wasm32"))]
fn lock_spare(
    spare: &std::sync::Mutex<Option<Vec<u8>>>,
) -> std::sync::MutexGuard<'_, Option<Vec<u8>>> {
    spare.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the thread sends the state a step went to, with its emulated
/// time.
#[cfg(not(target_arch = "wasm32"))]
type StepReply = std::sync::mpsc::Sender<Option<(u64, Vec<u8>)>>;

#[cfg(not(target_arch = "wasm32"))]
enum Message {
    Push(u64, Vec<u8>),
    StepBack(StepReply),
    StepForward(StepReply),
    Clear,
    Budget(usize),
}

#[cfg(not(target_arch = "wasm32"))]
impl Rewinder {
    pub fn start(budget: usize) -> Self {
        use std::sync::atomic::Ordering;
        let (tx, rx) = std::sync::mpsc::sync_channel::<Message>(1);
        let spare = std::sync::Arc::new(std::sync::Mutex::new(None));
        let pending = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (kept, handled) = (spare.clone(), pending.clone());
        std::thread::spawn(move || {
            let mut history = History::new(budget);
            for message in rx {
                match message {
                    Message::Push(at_ns, state) => {
                        // The memory goes back first, so that it is there
                        // for the state taken once this one is packed. A
                        // spare the machine didn't take goes.
                        if let Some(done) = history.push(at_ns, state) {
                            let older = lock_spare(&kept).replace(done);
                            drop(older);
                        }
                        handled.fetch_sub(1, Ordering::Release);
                    }
                    // The machine waits for the state, not for the delta
                    // to the one it replaced, which is made after: the
                    // thread is idle again once it is (`idle`).
                    Message::StepBack(reply) => {
                        let _ = reply.send(history.step_back().map(|(at, state)| (at, state.to_vec())));
                        history.settle();
                        handled.fetch_sub(1, Ordering::Release);
                    }
                    Message::StepForward(reply) => {
                        let _ = reply.send(history.step_forward().map(|(at, state)| (at, state.to_vec())));
                        history.settle();
                        handled.fetch_sub(1, Ordering::Release);
                    }
                    Message::Clear => {
                        history.clear();
                        let older = lock_spare(&kept).take();
                        drop(older);
                        handled.fetch_sub(1, Ordering::Release);
                    }
                    Message::Budget(bytes) => history.set_budget(bytes),
                }
            }
        });
        Self { tx, spare, pending, last_len: std::cell::Cell::new(0) }
    }

    /// Whether the thread has handled every state, step and clear handed
    /// to it. A state taken while it hasn't would wait, or be dropped
    /// (`offer`), or be written into memory a clear lets go, so the
    /// machine doesn't take one then; and a held rewind key doesn't step
    /// while the delta of the last step is still being made, which the
    /// step would wait for.
    pub fn idle(&self) -> bool {
        self.pending.load(std::sync::atomic::Ordering::Acquire) == 0
    }

    /// Memory for the next state to be written into (`save_into`): the
    /// spare state's, or else as much as the last state took.
    pub fn buffer(&self) -> Vec<u8> {
        let spare = lock_spare(&self.spare).take();
        spare.unwrap_or_else(|| Vec::with_capacity(self.last_len.get()))
    }

    /// Hand over a state, unless the last one is still waiting to be
    /// packed. Returns whether it was taken.
    pub fn offer(&self, at_ns: u64, state: Vec<u8>) -> bool {
        use std::sync::atomic::Ordering;
        let len = state.len();
        self.pending.fetch_add(1, Ordering::AcqRel);
        let taken = self.tx.try_send(Message::Push(at_ns, state)).is_ok();
        if taken {
            self.last_len.set(len);
        } else {
            self.pending.fetch_sub(1, Ordering::AcqRel);
        }
        taken
    }

    /// Hand over a state, waiting for the thread to take it.
    pub fn push(&self, at_ns: u64, state: Vec<u8>) {
        use std::sync::atomic::Ordering;
        self.last_len.set(state.len());
        self.pending.fetch_add(1, Ordering::AcqRel);
        if self.tx.send(Message::Push(at_ns, state)).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// The state before the newest, which becomes the newest, with its
    /// emulated time.
    pub fn step_back(&self) -> Option<(u64, Vec<u8>)> {
        self.step(Message::StepBack)
    }

    fn step(&self, message: fn(StepReply) -> Message) -> Option<(u64, Vec<u8>)> {
        use std::sync::atomic::Ordering;
        let (reply, answer) = std::sync::mpsc::channel();
        self.pending.fetch_add(1, Ordering::AcqRel);
        if self.tx.send(message(reply)).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        answer.recv().ok().flatten()
    }

    /// The state the last step back went from, which becomes the newest
    /// again, with its emulated time. None when no step back is left to
    /// undo, after the machine ran on from the state shown.
    pub fn step_forward(&self) -> Option<(u64, Vec<u8>)> {
        self.step(Message::StepForward)
    }

    /// Drop every state, and the memory of the spare one.
    pub fn clear(&self) {
        use std::sync::atomic::Ordering;
        self.last_len.set(0);
        self.pending.fetch_add(1, Ordering::AcqRel);
        if self.tx.send(Message::Clear).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
        }
    }

    pub fn set_budget(&self, bytes: usize) {
        let _ = self.tx.send(Message::Budget(bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state of sections: a tag and its bytes each.
    fn state(parts: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (tag, bytes) in parts {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        out
    }

    fn noise(seed: u32, len: usize) -> Vec<u8> {
        let mut x = seed.wrapping_mul(2_654_435_761).max(1);
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect()
    }

    #[test]
    fn a_delta_goes_back_exactly_and_is_small_where_little_changed() {
        let ram = noise(1, 1 << 20);
        let sound = noise(2, 200_000);
        let old = state(&[(b"RAM ", ram.clone()), (b"SOUN", sound.clone())]);
        // A few bytes of RAM changed, and a queue at the start of the sound
        // grew, moving what comes after it.
        let mut ram2 = ram.clone();
        ram2[1000] ^= 0xFF;
        ram2[500_000] = 7;
        let mut sound2 = vec![1, 2, 3];
        sound2.extend_from_slice(&sound);
        let new = state(&[(b"RAM ", ram2), (b"SOUN", sound2)]);
        let back = delta(&old, &new);
        assert_eq!(undo(&new, &back).unwrap(), old);
        assert!(back.len() < 20_000, "{} bytes for a few changes", back.len());

        // Sections that come and go, and states of other lengths.
        let fewer = state(&[(b"RAM ", noise(3, 5000))]);
        assert_eq!(undo(&fewer, &delta(&old, &fewer)).unwrap(), old);
        assert_eq!(undo(&old, &delta(&fewer, &old)).unwrap(), fewer);
        assert!(undo(&old, b"not a delta").is_err());
    }

    #[test]
    fn stepping_back_goes_through_the_states_newest_first_within_the_budget() {
        let states: Vec<Vec<u8>> = (0..20u32)
            .map(|n| {
                let mut ram = noise(9, 100_000);
                ram[n as usize * 1000..n as usize * 1000 + 100].fill(n as u8);
                state(&[(b"RAM ", ram), (b"CPU ", noise(n, 300 + n as usize))])
            })
            .collect();
        let mut history = History::new(usize::MAX);
        for (n, s) in states.iter().enumerate() {
            history.push(n as u64, s.clone());
        }
        assert_eq!(history.len(), 20);
        for k in 1..20 {
            let (at, s) = history.step_back().unwrap();
            assert_eq!((at, s), ((19 - k) as u64, states[19 - k].as_slice()), "{} steps back", k);
        }
        assert!(history.step_back().is_none(), "none before the first");

        // Without room for deltas, only the newest is kept; with room for
        // about half of them, the newer half.
        let mut history = History::new(0);
        for (n, s) in states.iter().enumerate() {
            history.push(n as u64, s.clone());
        }
        assert_eq!(history.len(), 1);
        let mut all = History::new(usize::MAX);
        for (n, s) in states.iter().enumerate() {
            all.push(n as u64, s.clone());
        }
        let whole = states[19].len();
        let budget = whole + (all.bytes() - whole) / 2;
        let mut history = History::new(budget);
        for (n, s) in states.iter().enumerate() {
            history.push(n as u64, s.clone());
        }
        assert!((5..16).contains(&history.len()), "{} kept", history.len());
        assert!(history.bytes() <= budget);
        let kept = history.len();
        let mut last = 19;
        while let Some((at, s)) = history.step_back() {
            last = at as usize;
            assert_eq!(s, states[last].as_slice());
        }
        assert_eq!(last, 20 - kept, "the oldest went");
    }

    /// Ten states of a machine, each a little different from the last.
    fn ten_states() -> Vec<Vec<u8>> {
        (0..10u32)
            .map(|n| {
                let mut ram = noise(9, 50_000);
                ram[n as usize * 1000..n as usize * 1000 + 100].fill(n as u8);
                state(&[(b"RAM ", ram), (b"CPU ", noise(n, 300 + n as usize))])
            })
            .collect()
    }

    // A step back dropped the state it went from: there was no way
    // forward again. Steps forward go back up to the newest state, the
    // one rewinding started from, and no further; and back again.
    #[test]
    fn steps_forward_return_to_the_newest_state() {
        let states = ten_states();
        let mut history = History::new(usize::MAX);
        for (n, s) in states.iter().enumerate() {
            history.push(n as u64, s.clone());
        }
        assert!(history.step_forward().is_none(), "nothing newer yet");
        for k in [8, 7, 6] {
            assert_eq!(history.step_back().unwrap(), (k as u64, states[k].as_slice()));
        }
        for k in [7, 8, 9] {
            assert_eq!(history.step_forward().unwrap(), (k as u64, states[k].as_slice()));
        }
        assert!(history.step_forward().is_none(), "the newest state is shown");
        assert_eq!(history.step_back().unwrap(), (8, states[8].as_slice()));
        // Back to the oldest and forward across them all.
        while history.step_back().is_some() {}
        for (k, s) in states.iter().enumerate().skip(1) {
            assert_eq!(history.step_forward().unwrap(), (k as u64, s.as_slice()));
        }
        assert!(history.step_forward().is_none());
        assert_eq!(history.len(), 10);
    }

    // The machine ran on from a state stepped back to: the states after
    // it are of another past, which a step forward mustn't load.
    #[test]
    fn a_new_state_drops_the_way_forward() {
        let states = ten_states();
        let mut history = History::new(usize::MAX);
        for (n, s) in states.iter().enumerate().take(5) {
            history.push(n as u64, s.clone());
        }
        history.step_back();
        history.step_back();
        history.settle();
        assert!(history.bytes() > states[2].len());
        history.push(20, states[9].clone());
        assert!(history.step_forward().is_none());
        assert_eq!(history.step_back().unwrap(), (2, states[2].as_slice()));
        history.clear();
        assert_eq!(history.bytes(), 0);
    }

    // A step forward makes its delta back after handing the state over:
    // the machine running on from there keeps the way back through it.
    #[test]
    fn a_step_forward_keeps_the_way_back() {
        let states = ten_states();
        let mut history = History::new(usize::MAX);
        for (n, s) in states.iter().enumerate().take(5) {
            history.push(n as u64, s.clone());
        }
        history.step_back();
        history.step_back();
        assert_eq!(history.step_forward().unwrap(), (3, states[3].as_slice()));
        history.push(20, states[9].clone());
        for k in [3, 2, 1, 0] {
            assert_eq!(history.step_back().unwrap(), (k as u64, states[k].as_slice()));
        }
    }

    // The thread hands back the memory of the state a newer one replaced,
    // which the next state is written into, and says when it has packed
    // all it was given.
    #[test]
    fn the_thread_hands_back_the_memory_of_each_state_it_is_done_with() {
        let rewinder = Rewinder::start(usize::MAX);
        let first = state(&[(b"RAM ", noise(1, 50_000))]);
        let at = first.as_ptr();
        rewinder.push(1, first);
        rewinder.push(2, state(&[(b"RAM ", noise(2, 50_000))]));
        wait_idle(&rewinder);
        let buffer = rewinder.buffer();
        assert_eq!(buffer.as_ptr(), at, "the first state's memory came back");
        assert!(buffer.capacity() >= 50_010);
        // With none back, the memory is as long as the last state.
        assert!(rewinder.buffer().capacity() >= 50_010);
        assert_eq!(rewinder.step_back().map(|(at, s)| (at, s.len())), Some((1, 50_010)));
        assert_eq!(rewinder.step_forward().map(|(at, s)| (at, s.len())), Some((2, 50_010)));
        assert!(rewinder.step_forward().is_none());
        // Idle again once the steps' deltas are made, so that a held key
        // steps on and states are taken again.
        wait_idle(&rewinder);
    }

    /// Until the thread has handled all it was given.
    fn wait_idle(rewinder: &Rewinder) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !rewinder.idle() {
            assert!(std::time::Instant::now() < deadline, "the thread handles them");
            std::thread::yield_now();
        }
    }

    // Rewind turned off, or a state found too large for its memory,
    // clears the states: the memory of the newest and of the spare one
    // stayed held, a state's or two of a machine with a 3D card, and the
    // next state after a change of hardware reserved the old length.
    #[test]
    fn a_clear_lets_the_memory_of_the_states_go() {
        let rewinder = Rewinder::start(usize::MAX);
        rewinder.push(1, state(&[(b"RAM ", noise(1, 50_000))]));
        rewinder.push(2, state(&[(b"RAM ", noise(2, 50_000))]));
        rewinder.clear();
        wait_idle(&rewinder);
        assert_eq!(rewinder.buffer().capacity(), 0);
        assert!(rewinder.step_back().is_none());
    }
}
