//! The lParams of raw DDE messages (PackDDElParam and the rest), and the
//! data that WM_DDE_POKE, WM_DDE_ADVISE, WM_DDE_DATA and WM_DDE_EXECUTE
//! carry from one process to another.
//!
//! Global memory is private to a process on Windows 98 SE, with and
//! without GMEM_DDESHARE, and USER gives the process that reads one of
//! these messages a block of its own with the data's bytes: neither
//! process sees what the other writes to its block, or loses its block
//! when the other frees its own, and the data outlives the process that
//! posted it. PackDDElParam gives two words for WM_DDE_ACK, and for the
//! messages with data the item's atom and a 16-bit value; UnpackDDElParam
//! of a 0 for those fails and leaves its outputs alone. All of that was
//! measured there, with 64-byte moveable blocks.
//!
//! Here the 16-bit value is an ID, 1 to BFFFh, of an entry of the
//! system's table. An entry holds what the packer gave and, once its
//! message is posted to another process, a copy of the block's bytes,
//! read when it is posted. The reader's Unpack makes its block from
//! those, the first time; later ones give the same block. An EXECUTE has
//! no packed lParam: one posted to another process gets a record, and
//! the reader's block is made when the message is first looked at or
//! taken, its lParam in the queue changed to that block. When the
//! reader answers it with an ACK that has its block, the poster's
//! Unpack gives the poster's own handle, which Microsoft's documentation
//! has it free. Windows 98 SE gave a 16-bit value there, also in one
//! process: this difference is on purpose. An ACK that answers no
//! EXECUTE gives its 16-bit value.
//!
//! The data of a CF_METAFILEPICT has a handle of a METAFILEPICT where
//! other data has its bytes. Windows 98 SE gave the reader one of its own
//! (measured with OLE 1's libraries, #2643). Here the METAFILEPICT and its
//! metafile are read when the message is posted, and the reader's Unpack
//! makes a metafile and a METAFILEPICT of its own and puts their handle
//! in its block.
//!
//! In one process both ends have the same handle here. Windows 98 SE
//! copies POKE, ADVISE and DATA in one process too: this is on purpose,
//! so that a program that frees its block once still works.
//!
//! These are our own rules, which weren't measured: when the bytes are
//! copied, what happens to a block freed before it is posted (the
//! message has no data then), the IDs and when they are used again,
//! unpacking a message twice, FreeDDElParam of a message with data, and
//! a DATA packed with no block (the atom alone, and 0 with no atom).
//!
//! Who may use an entry: its packer until its message is posted, then
//! only the process it was posted to, once it has looked at the message
//! or taken it. A message that USER didn't mark when it was posted
//! (`Msg::dde` below 2: one posted a second time, a broadcast, one from
//! a 16-bit program) can have the lParam of a live entry. One of these
//! with data, posted by another process, gets lParam 0 when it is taken
//! if it matches an entry its reader may use, so that it can't take that
//! entry's data. An unmarked ACK with an entry's lParam makes the entry's
//! lParam mean the plain words, until a marked message with it is taken.
//! Unpack gets only the lParam, so these cases lose data, and are known
//! differences:
//!
//! - two ACKs with the same 32 bits, one marked and one not, both taken
//!   before the first is unpacked: both have the meaning of the one taken
//!   last;
//! - an unmarked message taken before the entry it matches is posted to
//!   the program, and used after: it can get that entry's data, and free
//!   it;
//! - a kept or copied lParam, once its ID is used for another entry;
//! - an ACK a program posts again to itself, which gives its words;
//! - a sent message, whose lParam isn't checked;
//! - two EXECUTEs between the same windows that got the same block in
//!   their reader (one freed without an ACK): the newest one is answered
//!   first, so the two ACKs can give their handles the other way round.
//!
//! The table can't fill up: once all the IDs are in use, Pack takes the
//! ID of the oldest entry whose message has been taken and unpacked,
//! then of the oldest taken, then of the oldest never posted. It never
//! takes one whose message waits in a queue, and gives 0 only when all
//! of them do. The bytes of taken messages that weren't unpacked have a
//! limit too (`MAX_TAKEN_BYTES`), and so do the records of EXECUTEs that
//! were taken and not answered (`MAX_TAKEN_EXECUTES`).
//!
//! A fault in writing the program's MSG after an EXECUTE was taken loses
//! the message, as it does without this, and leaves the block made for
//! it until its process ends.

use std::collections::BTreeMap;

use super::ddeml::{WM_DDE_ACK, WM_DDE_ADVISE, WM_DDE_DATA, WM_DDE_EXECUTE, WM_DDE_POKE};
use super::message::Msg;
use super::{current_pid, current_tid, user};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::kernel32;

/// The W32 section's version that first keeps the table and `Msg::dde`.
pub const LPARAMS_SAVED: u16 = 131;
/// The W32 section's version that first keeps `Entry::picture`.
pub const PICTURES_SAVED: u16 = crate::win32::olecli32::SAVED;
/// The clipboard format whose data holds a METAFILEPICT's handle.
const CF_METAFILEPICT: u16 = 3;

/// The last ID: they are 1 to BFFFh, so they are never 0 or a string
/// atom (C000h and up).
const LAST_ID: u16 = 0xBFFF;
/// The most bytes that the taken and not yet unpacked messages of one
/// process keep, past the one taken last. Our own choice, not measured:
/// eight pictures of 1600x1200 with 32 bits a pixel fit.
const MAX_TAKEN_BYTES: u64 = 64 << 20;
/// The most records kept of EXECUTEs that were taken and haven't had
/// their ACK yet; the oldest go first, and their ACK then gives its
/// 16-bit value. Our own choice.
const MAX_TAKEN_EXECUTES: usize = 4096;

/// `Msg::dde` of a message USER didn't mark: posted by another process
/// than its reader's, or of unknown origin (older states).
const UNMARKED: u64 = 0;
/// `Msg::dde` of a message USER didn't mark, posted by its reader's
/// process.
const UNMARKED_OWN: u64 = 1;
/// The first serial number of an entry or a record, which `Msg::dde`
/// holds for a marked message.
const FIRST_SERIAL: u64 = 2;

/// Where an entry's message is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Packed, and not posted yet.
    #[default]
    Unposted,
    /// In its reader's queue, not looked at yet.
    Waiting,
    /// In its reader's queue, looked at.
    Peeked,
    /// Taken out of the queue.
    Taken,
}

crate::state_enum!(Stage {
    Stage::Unposted,
    Stage::Waiting,
    Stage::Peeked,
    Stage::Taken
});

/// What PackDDElParam made for a block.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: u16,
    /// WM_DDE_ACK, or the message with data it was packed for.
    pub message: u32,
    /// The other word of the lParam: the item's atom, or the ACK's status.
    pub word: u32,
    /// The process that packed it, and its handle of the block.
    pub packer: u32,
    pub handle: u32,
    pub stage: Stage,
    /// The process its message was posted to.
    pub reader: u32,
    /// In another process than the packer's: the reader's block, once
    /// made, or for an ACK the handle of the EXECUTE it answers.
    pub reader_handle: u32,
    /// The block's bytes, from the post until the reader's block is made.
    pub bytes: Option<Vec<u8>>,
    /// Whether its reader has unpacked it.
    pub unpacked: bool,
    /// An ACK whose lParam means the plain words, after an unmarked ACK
    /// with the same 32 bits was taken.
    pub plain: bool,
    /// Freed while its message was still in the queue: it goes when the
    /// message is taken or dropped, and can't be used before.
    pub freed: bool,
    /// For data in CF_METAFILEPICT posted to another process: the
    /// METAFILEPICT's mapping mode and extents (12 bytes), then its
    /// metafile's bytes, read when it was posted.
    pub picture: Since<PICTURES_SAVED, Option<Vec<u8>>>,
}

/// An EXECUTE posted to another process.
#[derive(Clone, Debug, Default)]
pub struct Execute {
    /// The window it was posted to, and the one in its wParam.
    pub hwnd: u32,
    pub sender: u32,
    /// The process that posted it, and its handle.
    pub poster: u32,
    pub handle: u32,
    pub reader: u32,
    /// The reader's block, once made.
    pub reader_handle: u32,
    /// The commands' bytes, until the reader's block is made.
    pub bytes: Option<Vec<u8>>,
    /// Whether it is still in the reader's queue.
    pub waiting: bool,
}

/// The system's entries and records, by serial number: the oldest first.
#[derive(Clone, Debug, Default)]
pub struct Table {
    next_serial: u64,
    /// The ID the next search for a free one starts at.
    next_id: u16,
    entries: BTreeMap<u64, Entry>,
    /// The serial number of each ID's entry.
    ids: BTreeMap<u16, u64>,
    executes: BTreeMap<u64, Execute>,
    /// For each process, the bytes its taken messages keep that it hasn't
    /// unpacked (`held`).
    held: BTreeMap<u32, u64>,
}

crate::state_fields!(Entry {
    id,
    message,
    word,
    packer,
    handle,
    stage,
    reader,
    reader_handle,
    bytes,
    unpacked,
    plain,
    freed,
    picture
});
crate::state_fields!(Execute {
    hwnd,
    sender,
    poster,
    handle,
    reader,
    reader_handle,
    bytes,
    waiting
});
crate::state_fields!(Table {
    next_serial,
    next_id,
    entries,
    ids,
    executes,
    held
});

/// The bytes that `e` counts towards its reader's limit: those of a
/// taken message of another process, not unpacked yet.
fn held(e: &Entry) -> u64 {
    match &e.bytes {
        Some(bytes) if e.stage == Stage::Taken && e.reader != e.packer => bytes.len() as u64,
        _ => 0,
    }
}

/// Whether the process `pid` may use `e`.
fn usable(e: &Entry, pid: u32) -> bool {
    match e.stage {
        Stage::Unposted => e.packer == pid,
        Stage::Waiting => false,
        Stage::Peeked | Stage::Taken => e.reader == pid,
    }
}

/// Whether `e` is the program's own unposted entry, or one posted to it,
/// for `pid`: what an unmarked message it takes can be mistaken for.
fn reaches(e: &Entry, pid: u32) -> bool {
    match e.stage {
        Stage::Unposted => e.packer == pid,
        _ => e.reader == pid,
    }
}

/// Whether `e` is spent: taken, and unpacked or with nothing left to
/// unpack. Its ID is the first to be used again.
fn spent(e: &Entry) -> bool {
    e.stage == Stage::Taken && (e.unpacked || (e.reader != e.packer && e.bytes.is_none()))
}

pub fn is_data(msg: u32) -> bool {
    matches!(msg, WM_DDE_ADVISE | WM_DDE_DATA | WM_DDE_POKE)
}

/// Whether `msg` is one whose lParam PackDDElParam makes an ID for.
fn is_packed(msg: u32) -> bool {
    msg == WM_DDE_ACK || is_data(msg)
}

/// Whether `msg` is one of the DDE messages after WM_DDE_INITIATE.
pub fn is_dde(msg: u32) -> bool {
    (super::progman::WM_DDE_TERMINATE..=WM_DDE_EXECUTE).contains(&msg)
}

/// The ID and the other word of `msg`'s lParam `lp`.
fn split(msg: u32, lp: u32) -> (u16, u32) {
    if msg == WM_DDE_ACK {
        ((lp >> 16) as u16, lp & 0xFFFF)
    } else {
        (lp as u16, lp >> 16)
    }
}

impl Table {
    /// The entry that `msg`'s lParam `lp` names, if it is live: its
    /// serial number.
    fn find(&self, msg: u32, lp: u32) -> Option<u64> {
        let (id, word) = split(msg, lp);
        let serial = *self.ids.get(&id)?;
        let e = &self.entries[&serial];
        let kind = if msg == WM_DDE_ACK {
            e.message == WM_DDE_ACK
        } else {
            is_data(e.message)
        };
        (kind && e.word & 0xFFFF == word && !e.freed).then_some(serial)
    }

    /// Change the entry `serial` with `f`, keeping the bytes held up to
    /// date.
    fn update(&mut self, serial: u64, f: impl FnOnce(&mut Entry)) {
        let Some(e) = self.entries.get_mut(&serial) else {
            return;
        };
        let before = held(e);
        f(e);
        let (after, reader) = (held(e), e.reader);
        self.add_held(reader, before, after);
    }

    fn add_held(&mut self, pid: u32, before: u64, after: u64) {
        if before == after {
            return;
        }
        let total = self.held.entry(pid).or_default();
        *total = (*total + after).saturating_sub(before);
        if *total == 0 {
            self.held.remove(&pid);
        }
    }

    /// The entry `serial` goes.
    fn remove(&mut self, serial: u64) {
        if let Some(e) = self.entries.remove(&serial) {
            self.ids.remove(&e.id);
            self.add_held(e.reader, held(&e), 0);
        }
    }

    fn next_serial(&mut self) -> u64 {
        self.next_serial = self.next_serial.max(FIRST_SERIAL);
        let serial = self.next_serial;
        self.next_serial += 1;
        serial
    }

    /// A free ID, or one taken from an old entry when there is none (see
    /// the top); None when every ID's message waits in a queue.
    fn free_id(&mut self) -> Option<u16> {
        if self.ids.len() < LAST_ID as usize {
            let mut id = self.next_id;
            loop {
                id = if id >= LAST_ID { 1 } else { id + 1 };
                if !self.ids.contains_key(&id) {
                    self.next_id = id;
                    return Some(id);
                }
            }
        }
        let ranks: [fn(&Entry) -> bool; 3] = [
            spent,
            |e| e.stage == Stage::Taken,
            |e| e.stage == Stage::Unposted,
        ];
        let serial = ranks
            .iter()
            .find_map(|rank| self.entries.iter().find(|(_, e)| rank(e)).map(|(&s, _)| s))?;
        let id = self.entries[&serial].id;
        self.remove(serial);
        Some(id)
    }

    /// A new entry: its ID, or None if there is no ID for it.
    fn pack(&mut self, msg: u32, word: u32, packer: u32, handle: u32) -> Option<u16> {
        let id = self.free_id()?;
        let serial = self.next_serial();
        let e = Entry {
            id,
            message: msg,
            word,
            packer,
            handle,
            ..Entry::default()
        };
        self.entries.insert(serial, e);
        self.ids.insert(id, serial);
        Some(id)
    }

    /// The process `pid` took a message with the bytes of `serial`: while
    /// its total is over the limit, the oldest other taken messages lose
    /// theirs.
    fn limit(&mut self, pid: u32, serial: u64, max: u64) {
        while self.held.get(&pid).is_some_and(|&total| total > max) {
            let oldest = self
                .entries
                .iter()
                .find(|&(&s, e)| s != serial && e.reader == pid && held(e) > 0)
                .map(|(&s, _)| s);
            let Some(oldest) = oldest else {
                return;
            };
            self.update(oldest, |e| e.bytes = None);
        }
    }

    /// The records of taken EXECUTEs past the limit go, the oldest first.
    fn limit_executes(&mut self) {
        let taken: Vec<u64> = self
            .executes
            .iter()
            .filter(|(_, x)| !x.waiting)
            .map(|(&s, _)| s)
            .collect();
        let over = taken.len().saturating_sub(MAX_TAKEN_EXECUTES);
        for serial in &taken[..over] {
            self.executes.remove(serial);
        }
    }

    /// Posted messages with the marks `serials` (`Msg::dde`) were dropped
    /// with their window or their thread's queue: the entries and records
    /// of those that waited there go.
    pub(super) fn dropped(&mut self, serials: &[u64]) {
        for &serial in serials {
            let waits = self
                .entries
                .get(&serial)
                .is_some_and(|e| matches!(e.stage, Stage::Waiting | Stage::Peeked));
            if waits {
                self.remove(serial);
            }
            if self.executes.get(&serial).is_some_and(|x| x.waiting) {
                self.executes.remove(&serial);
            }
        }
    }

    /// The process `pid` ended: what it packed and didn't post, and what
    /// was posted to it, go. What it posted to others stays theirs.
    fn process_ended(&mut self, pid: u32) {
        let gone: Vec<u64> = self
            .entries
            .iter()
            .filter(|(_, e)| reaches(e, pid))
            .map(|(&s, _)| s)
            .collect();
        for serial in gone {
            self.remove(serial);
        }
        self.executes.retain(|_, x| x.reader != pid);
        self.held.remove(&pid);
    }
}

fn table(cpu: &mut Cpu) -> &mut Table {
    &mut cpu.bus.win32.dde.lparams
}

/// PackDDElParam(message, low, high).
pub fn pack_dde_lparam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [msg, lo, hi] = args[..] else {
        return Some(0);
    };
    Some(pack(cpu, msg, lo, hi))
}

/// The lParam of `msg` with `lo` and `hi`, as PackDDElParam gives it.
pub fn pack(cpu: &mut Cpu, msg: u32, lo: u32, hi: u32) -> u32 {
    let pid = current_pid(cpu);
    if is_data(msg) {
        let atom = hi & 0xFFFF;
        // No data: the atom alone, as no ID is 0.
        if lo == 0 {
            return atom << 16;
        }
        if kernel32::global_block(cpu, lo).is_none() {
            return 0;
        }
        return match table(cpu).pack(msg, atom, pid, lo) {
            Some(id) => atom << 16 | id as u32,
            None => 0,
        };
    }
    match msg {
        WM_DDE_ACK => {
            let status = lo & 0xFFFF;
            // A block's address is 10000h or more, above every atom.
            if hi > 0xFFFF && kernel32::global_block(cpu, hi).is_some() {
                return match table(cpu).pack(msg, status, pid, hi) {
                    Some(id) => (id as u32) << 16 | status,
                    None => 0,
                };
            }
            (hi & 0xFFFF) << 16 | status
        }
        WM_DDE_EXECUTE => hi,
        _ => (lo & 0xFFFF) | hi << 16,
    }
}

/// The two values of `msg`'s lParam `lp` for the running process, as
/// UnpackDDElParam gives them: None where it fails. The reader's block is
/// made the first time it unpacks a message of another process, and None
/// if there is no memory for it: the entry keeps its bytes then.
pub fn unpack(cpu: &mut Cpu, msg: u32, lp: u32) -> Option<(u32, u32)> {
    let pid = current_pid(cpu);
    if is_data(msg) {
        if lp & 0xFFFF == 0 {
            return (lp >> 16 != 0).then_some((0, lp >> 16));
        }
        let t = table(cpu);
        let serial = t.find(msg, lp).filter(|s| usable(&t.entries[s], pid))?;
        let e = &t.entries[&serial];
        let handle = if e.stage == Stage::Unposted || e.reader == e.packer {
            e.handle
        } else if e.reader_handle != 0 {
            e.reader_handle
        } else {
            let mut bytes = e.bytes.clone()?;
            let picture: Option<Vec<u8>> = (*e.picture).clone();
            if let Some(picture) = picture
                && let Some(h) = picture_of(cpu, picture)
                && bytes.len() >= 8
            {
                bytes[4..8].copy_from_slice(&h.to_le_bytes());
            }
            let handle = kernel32::global_moveable_of(cpu, &bytes)?;
            cpu.bus.log_string(&format!(
                "[W32] DDE: {:#X} data copied to process {pid:#X}, {} bytes",
                msg,
                bytes.len()
            ));
            table(cpu).update(serial, |e| {
                e.reader_handle = handle;
                e.bytes = None;
            });
            handle
        };
        table(cpu).update(serial, |e| e.unpacked = true);
        return Some((handle, lp >> 16));
    }
    match msg {
        WM_DDE_ACK => {
            let t = table(cpu);
            let serial = t
                .find(msg, lp)
                .filter(|s| usable(&t.entries[s], pid) && !t.entries[s].plain);
            let Some(serial) = serial else {
                return Some((lp & 0xFFFF, lp >> 16));
            };
            t.update(serial, |e| e.unpacked = true);
            let e = &t.entries[&serial];
            let handle = if e.stage == Stage::Unposted || e.reader == e.packer {
                e.handle
            } else {
                e.reader_handle
            };
            Some((lp & 0xFFFF, handle))
        }
        WM_DDE_EXECUTE => Some((0, lp)),
        _ => Some((lp & 0xFFFF, lp >> 16)),
    }
}

/// UnpackDDElParam(message, lParam, low, high).
pub fn unpack_dde_lparam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [msg, lparam, lo_out, hi_out] = args[..] else {
        return Some(0);
    };
    // The outputs are probed before anything changes, so that a fault
    // runs this again from the start. A fault in writing them after the
    // block is made finds that block again.
    let writable: Vec<bool> = [lo_out, hi_out]
        .iter()
        .map(|&out| out != 0 && cpu.bus.guest_probe(out, 4, true))
        .collect();
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some((lo, hi)) = unpack(cpu, msg, lparam) else {
        return Some(0);
    };
    for ((out, v), ok) in [(lo_out, lo), (hi_out, hi)].into_iter().zip(writable) {
        if ok {
            cpu.bus.guest_write_32(out, v);
        }
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(1)
}

/// The entry of `msg`'s lParam `lp` dropped, if the running process may
/// use it. Its block isn't freed.
pub fn free(cpu: &mut Cpu, msg: u32, lp: u32) {
    if !is_packed(msg) {
        return;
    }
    let pid = current_pid(cpu);
    let t = table(cpu);
    let Some(serial) = t
        .find(msg, lp)
        .filter(|s| usable(&t.entries[s], pid) && !t.entries[s].plain)
    else {
        return;
    };
    if t.entries[&serial].stage == Stage::Peeked {
        t.update(serial, |e| {
            e.freed = true;
            e.bytes = None;
        });
    } else {
        t.remove(serial);
    }
}

/// FreeDDElParam(message, lParam).
pub fn free_dde_lparam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    free(cpu, args[0], args[1]);
    Some(1)
}

/// ReuseDDElParam(lParam, message in, message out, low, high).
pub fn reuse_dde_lparam(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [lparam, msg_in, msg_out, lo, hi] = args[..] else {
        return Some(0);
    };
    free(cpu, msg_in, lparam);
    Some(pack(cpu, msg_out, lo, hi))
}

/// The two values of the lParam `lp` of `msg`, which the running process
/// posted to Program Manager, whose server runs in it, and its entry
/// dropped: (0, 0) where it has none.
pub fn take_values(cpu: &mut Cpu, msg: u32, lp: u32) -> (u32, u32) {
    let values = unpack(cpu, msg, lp).unwrap_or((0, 0));
    free(cpu, msg, lp);
    values
}

/// `msg` is posted to the thread `tid` of the process `reader`: it is
/// marked with its entry or record (`Msg::dde`), and if it goes to
/// another process, its data is copied now. Every post to one window or
/// one thread comes here, and broadcasts don't.
pub fn posting(cpu: &mut Cpu, tid: u32, reader: u32, msg: &mut Msg) {
    if !is_dde(msg.message) {
        return;
    }
    let pid = current_pid(cpu);
    let caller = current_tid(cpu);
    // A 16-bit program's DDE messages have Windows 3.1's lParam.
    if crate::win16::is_task(&cpu.bus.win32, tid) || crate::win16::is_task(&cpu.bus.win32, caller) {
        return;
    }
    let lp = msg.lparam;
    if is_packed(msg.message) {
        let t = table(cpu);
        let serial = t.find(msg.message, lp).filter(|s| {
            let e = &t.entries[s];
            e.stage == Stage::Unposted && e.packer == pid
        });
        let Some(serial) = serial else {
            *msg.dde = if reader == pid {
                UNMARKED_OWN
            } else {
                UNMARKED
            };
            return;
        };
        *msg.dde = serial;
        t.update(serial, |e| {
            e.stage = Stage::Waiting;
            e.reader = reader;
        });
        if reader == pid {
            return;
        }
        if msg.message == WM_DDE_ACK {
            answer(cpu, serial, msg);
            return;
        }
        // A block freed since it was packed isn't read: the message has
        // no data then.
        let handle = table(cpu).entries[&serial].handle;
        let bytes = kernel32::global_bytes(cpu, handle);
        cpu.bus.log_string(&format!(
            "[W32] DDE: {:#X} to process {reader:#X} with {} bytes of data",
            msg.message,
            bytes.as_ref().map_or(0, Vec::len)
        ));
        let picture = bytes.as_deref().and_then(|b| picture_in(cpu, b));
        table(cpu).update(serial, |e| {
            e.bytes = bytes;
            *e.picture = picture;
        });
        return;
    }
    if msg.message == WM_DDE_EXECUTE
        && reader != pid
        && let Some(bytes) = kernel32::global_bytes(cpu, lp)
    {
        let t = table(cpu);
        let serial = t.next_serial();
        let x = Execute {
            hwnd: msg.hwnd,
            sender: msg.wparam,
            poster: pid,
            handle: lp,
            reader,
            bytes: Some(bytes),
            waiting: true,
            ..Execute::default()
        };
        t.executes.insert(serial, x);
        *msg.dde = serial;
    }
}

/// For the data `bytes` of a DATA or POKE (a DDEDATA: two words of
/// flags and format, then the value), if its format is CF_METAFILEPICT:
/// the METAFILEPICT its value names, as `Entry::picture` keeps it. None
/// when it isn't one, or its block or metafile isn't there.
fn picture_in(cpu: &mut Cpu, bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 8 || u16::from_le_bytes([bytes[2], bytes[3]]) != CF_METAFILEPICT {
        return None;
    }
    let block = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let header = kernel32::global_bytes(cpu, block)?;
    if header.len() < 16 {
        return None;
    }
    let metafile = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let mut picture = header[..12].to_vec();
    picture.extend(crate::win32::gdi32::metafile::metafile(cpu, metafile)?);
    Some(picture)
}

/// A METAFILEPICT of the running process for `picture`, as
/// `Entry::picture` keeps it, with a metafile of its own: its handle, or
/// None when there is no memory for it.
fn picture_of(cpu: &mut Cpu, mut picture: Vec<u8>) -> Option<u32> {
    if picture.len() < 12 {
        return None;
    }
    let data = picture.split_off(12);
    let metafile = crate::win32::gdi32::metafile::new_metafile(cpu, data);
    picture.extend(metafile.to_le_bytes());
    kernel32::global_moveable_of(cpu, &picture)
}

/// The ACK `msg` of the entry `serial` goes to another process: it gives
/// the handle of the EXECUTE it answers, the newest one that matches, or
/// with none its 16-bit value, as an unmarked message.
fn answer(cpu: &mut Cpu, serial: u64, msg: &mut Msg) {
    let t = table(cpu);
    let e = &t.entries[&serial];
    let (packer, handle, reader) = (e.packer, e.handle, e.reader);
    let found = t.executes.iter().rev().find(|(_, x)| {
        x.reader == packer
            && x.reader_handle == handle
            && x.poster == reader
            && x.hwnd == msg.wparam
            && x.sender == msg.hwnd
    });
    match found.map(|(&s, x)| (s, x.handle)) {
        Some((x, poster_handle)) => {
            t.executes.remove(&x);
            t.update(serial, |e| e.reader_handle = poster_handle);
        }
        None => {
            t.remove(serial);
            *msg.dde = UNMARKED;
        }
    }
}

/// The posted message `i` of the queue of `tid`, a DDE message, is looked
/// at, or taken with `remove`, by its thread: its entry or record learns
/// that, an EXECUTE of another process gets its block, and an unmarked
/// message that matches an entry gets the lParam the top says.
pub fn taken(cpu: &mut Cpu, tid: u32, i: usize, remove: bool) {
    let Some(m) = user(cpu).queue(tid).and_then(|q| q.posted.get(i)) else {
        return;
    };
    let (message, lp, dde) = (m.message, m.lparam, *m.dde);
    let pid = current_pid(cpu);
    let t = table(cpu);
    if dde >= FIRST_SERIAL {
        if let Some(e) = t.entries.get(&dde) {
            if remove && e.freed {
                t.remove(dde);
                return;
            }
            let stage = if remove { Stage::Taken } else { Stage::Peeked };
            t.update(dde, |e| {
                e.stage = stage;
                e.plain = false;
            });
            if remove {
                t.limit(pid, dde, MAX_TAKEN_BYTES);
            }
        } else if t.executes.contains_key(&dde) {
            executed(cpu, tid, i, dde, remove);
        }
        return;
    }
    if !is_packed(message) {
        return;
    }
    let Some(serial) = t.find(message, lp).filter(|s| reaches(&t.entries[s], pid)) else {
        return;
    };
    if message == WM_DDE_ACK {
        t.update(serial, |e| e.plain = true);
    } else if dde == UNMARKED {
        user(cpu).queue_mut(tid).posted[i].lparam = 0;
    }
}

/// The EXECUTE `i` of the queue of `tid`, of the record `serial`, is
/// looked at or taken: its block is made the first time, and becomes its
/// lParam. With no memory for it, the lParam is 0, and the record goes
/// once the message is taken.
fn executed(cpu: &mut Cpu, tid: u32, i: usize, serial: u64, remove: bool) {
    let x = &table(cpu).executes[&serial];
    let mut handle = x.reader_handle;
    if handle == 0
        && let Some(bytes) = x.bytes.clone()
        && let Some(h) = kernel32::global_moveable_of(cpu, &bytes)
    {
        cpu.bus.log_string(&format!(
            "[W32] DDE: EXECUTE copied to process {:#X}, {} bytes",
            current_pid(cpu),
            bytes.len()
        ));
        handle = h;
        let x = table(cpu).executes.get_mut(&serial).unwrap();
        x.reader_handle = h;
        x.bytes = None;
    }
    user(cpu).queue_mut(tid).posted[i].lparam = handle;
    let t = table(cpu);
    if remove {
        if handle == 0 {
            t.executes.remove(&serial);
        } else if let Some(x) = t.executes.get_mut(&serial) {
            x.waiting = false;
        }
        t.limit_executes();
    }
}

/// Posted messages were dropped with their window (`Table::dropped`).
pub fn dropped(cpu: &mut Cpu, serials: &[u64]) {
    table(cpu).dropped(serials);
}

/// The process `pid` ended (`Table::process_ended`).
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    table(cpu).process_ended(pid);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKER: u32 = 0x10;
    const READER: u32 = 0x20;

    /// A table with `n` entries that PACKER packed, posted to READER and
    /// left at `stage`.
    fn table_of(n: usize, stage: Stage) -> Table {
        let mut t = Table::default();
        for _ in 0..n {
            t.pack(WM_DDE_POKE, 0xC001, PACKER, 0x1_0004).unwrap();
        }
        let serials: Vec<u64> = t.entries.keys().copied().collect();
        for s in serials {
            t.update(s, |e| {
                e.stage = stage;
                e.reader = READER;
            });
        }
        t
    }

    fn serial_of(t: &Table, n: usize) -> u64 {
        *t.entries.keys().nth(n).unwrap()
    }

    #[test]
    fn ids_are_never_0_or_a_string_atom_and_skip_live_ones() {
        let mut t = Table::default();
        let first = t.pack(WM_DDE_POKE, 0xC001, PACKER, 0x1_0004).unwrap();
        t.next_id = LAST_ID - 1;
        let ids: Vec<u16> = (0..3)
            .map(|_| t.pack(WM_DDE_POKE, 0xC001, PACKER, 0x1_0004).unwrap())
            .collect();
        // The one after BFFFh is 1, which is live, so 2.
        assert_eq!((first, ids), (1, vec![LAST_ID, 2, 3]));
    }

    #[test]
    fn a_full_table_uses_the_ids_of_spent_then_taken_then_unposted_entries() {
        let mut t = table_of(LAST_ID as usize, Stage::Waiting);
        let (taken, spent, unposted) = (serial_of(&t, 1), serial_of(&t, 2), serial_of(&t, 3));
        // Taken with its bytes still to unpack: one taken from another
        // process with no bytes left is spent.
        t.update(taken, |e| {
            e.stage = Stage::Taken;
            e.bytes = Some(vec![0; 4]);
        });
        t.update(spent, |e| {
            e.stage = Stage::Taken;
            e.unpacked = true;
        });
        t.update(unposted, |e| e.stage = Stage::Unposted);
        let id = |t: &Table, s: u64| t.entries[&s].id;
        let order = [id(&t, spent), id(&t, taken), id(&t, unposted)];
        for want in order {
            assert_eq!(t.pack(WM_DDE_ACK, 0x8000, PACKER, 0x1_0004), Some(want));
            // The new one waits too.
            let last = *t.entries.keys().last().unwrap();
            t.update(last, |e| e.stage = Stage::Waiting);
        }
        // Every message waits: no ID is free.
        assert_eq!(t.pack(WM_DDE_ACK, 0x8000, PACKER, 0x1_0004), None);
        assert_eq!(t.entries.len(), LAST_ID as usize);
        assert_eq!(t.ids.len(), LAST_ID as usize);
    }

    #[test]
    fn taken_bytes_past_the_limit_go_from_the_oldest_other_taken_message() {
        let mut t = table_of(4, Stage::Waiting);
        let s: Vec<u64> = (0..4).map(|n| serial_of(&t, n)).collect();
        for &serial in &s {
            t.update(serial, |e| e.bytes = Some(vec![0; 10]));
        }
        // A waiting message's bytes don't count.
        assert_eq!(t.held.get(&READER), None);
        for &serial in &s[..3] {
            t.update(serial, |e| e.stage = Stage::Taken);
            t.limit(READER, serial, 20);
        }
        // At 30, the oldest went; the one just taken and the waiting one
        // stay.
        let kept: Vec<bool> = s.iter().map(|x| t.entries[x].bytes.is_some()).collect();
        assert_eq!(kept, [false, true, true, true]);
        assert_eq!(t.held[&READER], 20);
        // One unpacked and freed: its bytes leave the total.
        t.remove(s[1]);
        assert_eq!(t.held[&READER], 10);
    }

    #[test]
    fn the_end_of_a_process_drops_what_it_packed_or_was_to_read() {
        let mut t = table_of(3, Stage::Waiting);
        let s: Vec<u64> = (0..3).map(|n| serial_of(&t, n)).collect();
        // One that PACKER didn't post, and one it posted to itself.
        t.update(s[0], |e| e.stage = Stage::Unposted);
        t.update(s[1], |e| e.reader = PACKER);
        t.process_ended(PACKER);
        assert_eq!(t.entries.keys().copied().collect::<Vec<_>>(), [s[2]]);
        t.process_ended(READER);
        assert!(t.entries.is_empty() && t.ids.is_empty());
    }
}
