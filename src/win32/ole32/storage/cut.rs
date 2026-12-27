//! Docfiles cut short: a compound file whose sectors stop before the
//! ones its FAT uses, as a save that failed halfway leaves one.
//!
//! Windows 98 SE's OLE32 opens one as long as the file holds its whole
//! directory: StgOpenStorage gives S_OK, and EnumElements and Stat give
//! each stream the size the directory says. It reads the FAT as it needs
//! it. A stream whose chain runs through a FAT sector the file lacks
//! can't be read: each Read before its end fails with STG_E_READFAULT.
//! Another reads the bytes the file holds, and past them gives S_OK and
//! a short count, 0 where it holds none. A file that lacks a sector of
//! its directory fails to open with STG_E_READFAULT
//! (`fixtures/probe-stg-open-short`).
//!
//! cfb refuses such a file, so this reads it: the elements with the
//! bytes the file holds of each stream, the bytes it lacks counted in
//! `missing`, and `unreadable` set for a stream whose chain is lost.

use super::{Element, STG_E_READFAULT, Since};

/// FAT entries that end a chain or aren't a sector.
const MAX_REGULAR: u32 = 0xFFFF_FFFA;
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;

/// Streams smaller than this live in the mini stream, in 64-byte
/// sectors.
const MINI_CUTOFF: u32 = 4096;
const MINI_SECTOR: usize = 64;

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().unwrap())
}

/// The file's sectors and where its FAT is.
struct File<'a> {
    data: &'a [u8],
    sector: usize,
    /// The sectors the file holds whole.
    present: u32,
    /// The sectors of the FAT, in order, as the header and the DIFAT
    /// list them: None for one past a DIFAT sector the file lacks. An
    /// entry is read from its sector as it is needed, as Windows does.
    fat: Vec<Option<u32>>,
}

/// A chain of sectors, as far as the file lets it be followed.
struct Chain {
    /// Its sectors in order, up to the first the file doesn't hold.
    held: Vec<u32>,
    /// Whether every sector of it is in the file.
    all_held: bool,
    /// Whether the FAT took it as far as it was asked to: false when an
    /// entry on the way is in a FAT sector the file lacks, or the chain
    /// ends early or loops.
    whole: bool,
    /// The sector the file ends in, part of it there, when the chain
    /// goes on to it right after `held`.
    tail: Option<u32>,
}

impl File<'_> {
    fn sector(&self, id: u32) -> Option<&[u8]> {
        (id < self.present).then(|| {
            let at = (id as usize + 1) * self.sector;
            &self.data[at..at + self.sector]
        })
    }

    /// The bytes of the sector `id` that the file holds when it ends
    /// inside that sector, as one does that Windows 98 wrote past a cut
    /// (the probe's WRITE: 22052 bytes, of which `Data` reads 20004).
    fn part(&self, id: u32) -> Option<&[u8]> {
        if id != self.present {
            return None;
        }
        let at = (id as usize + 1) * self.sector;
        (at < self.data.len()).then(|| &self.data[at..])
    }

    /// The FAT entry of the sector `id`: None when the file lacks the
    /// FAT sector that has it.
    fn next(&self, id: u32) -> Option<u32> {
        let per = self.sector / 4;
        let fat = (*self.fat.get(id as usize / per)?)?;
        if fat > MAX_REGULAR {
            return None;
        }
        Some(u32_at(self.sector(fat)?, 4 * (id as usize % per)))
    }

    /// The chain from `start`, `count` sectors long, or to its end when
    /// `count` is None. A chain can't be longer than the FAT has
    /// entries, so one that would be loops, and stops there.
    fn chain(&self, start: u32, count: Option<usize>) -> Chain {
        let limit = self.fat.len() * (self.sector / 4);
        let mut chain = Chain {
            held: Vec::new(),
            all_held: true,
            whole: false,
            tail: None,
        };
        let mut at = start;
        let mut walked = 0;
        loop {
            if count == Some(walked) {
                chain.whole = true;
                return chain;
            }
            if at > MAX_REGULAR || walked >= limit {
                chain.whole = count.is_none() && at == END_OF_CHAIN;
                return chain;
            }
            if at < self.present && chain.all_held {
                chain.held.push(at);
            } else {
                if chain.all_held && self.part(at).is_some() {
                    chain.tail = Some(at);
                }
                chain.all_held = false;
            }
            walked += 1;
            match self.next(at) {
                Some(next) => at = next,
                None => return chain,
            }
        }
    }

    /// The bytes of `chain` the file holds, at most `size`.
    fn bytes(&self, chain: &Chain, size: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for &id in &chain.held {
            if out.len() >= size {
                break;
            }
            out.extend_from_slice(self.sector(id).unwrap());
        }
        if let Some(id) = chain.tail
            && out.len() < size
        {
            out.extend_from_slice(self.part(id).unwrap());
        }
        out.truncate(size);
        out
    }

    /// Whether the FAT lists a sector the file lacks, or uses a sector
    /// past the file's end.
    fn cut(&self) -> bool {
        let per = self.sector / 4;
        let present = self.present as usize;
        self.fat.iter().enumerate().any(|(i, &id)| {
            match id
                .filter(|&id| id <= MAX_REGULAR)
                .and_then(|id| self.sector(id))
            {
                Some(s) => (0..per).any(|k| u32_at(s, 4 * k) != FREE && i * per + k >= present),
                None => true,
            }
        })
    }
}

/// A directory entry.
struct Entry {
    name: Vec<u16>,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    clsid: Vec<u8>,
    bits: u32,
    created: u64,
    modified: u64,
    start: u32,
    size: u32,
}

const STORAGE: u8 = 1;
const STREAM: u8 = 2;
const ROOT: u8 = 5;

fn entry(e: &[u8]) -> Entry {
    let len = (u16_at(e, 0x40) as usize / 2).saturating_sub(1).min(31);
    Entry {
        name: (0..len).map(|i| u16_at(e, 2 * i)).collect(),
        kind: e[0x42],
        left: u32_at(e, 0x44),
        right: u32_at(e, 0x48),
        child: u32_at(e, 0x4C),
        clsid: e[0x50..0x60].to_vec(),
        bits: u32_at(e, 0x60),
        created: u64_at(e, 0x64),
        modified: u64_at(e, 0x6C),
        start: u32_at(e, 0x74),
        size: u32_at(e, 0x78),
    }
}

/// The elements of the compound file `data` when it is cut short, None
/// when it isn't one or holds every sector its FAT uses (cfb reads
/// those), or STG_E_READFAULT when it lacks a sector of its directory.
pub(super) fn read(data: &[u8]) -> Result<Option<Vec<Element>>, u32> {
    const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    if data.len() < 512 || data[..8] != SIGNATURE {
        return Ok(None);
    }
    let sector = match u16_at(data, 0x1E) {
        9 => 512,
        12 => 4096,
        _ => return Ok(None),
    };
    let per = sector / 4;
    let present = (data.len() / sector).saturating_sub(1) as u32;
    let mut file = File {
        data,
        sector,
        present,
        fat: Vec::new(),
    };

    // The FAT sectors the header and the DIFAT sectors list. The counts
    // in the header aren't trusted for what is allocated, since a file
    // cut short or damaged can hold anything there: the list is as long
    // as the DIFAT sectors the file holds make it, and a DIFAT chain
    // longer than the file loops.
    let mut fat: Vec<Option<u32>> = (0..109).map(|i| Some(u32_at(data, 0x4C + 4 * i))).collect();
    let mut difat = u32_at(data, 0x44);
    let mut walked = 0u32;
    let mut lost = false;
    while difat <= MAX_REGULAR && walked < u32_at(data, 0x48) {
        let Some(s) = file.sector(difat).filter(|_| walked < present) else {
            lost = true;
            break;
        };
        fat.extend((0..per - 1).map(|i| Some(u32_at(s, 4 * i))));
        difat = u32_at(s, 4 * (per - 1));
        walked += 1;
    }
    let listed = u32_at(data, 0x2C) as usize;
    if lost && listed > fat.len() {
        // FAT sectors past the DIFAT sector the file lacks: one more
        // than the file could hold entries for is enough to call the
        // file cut.
        let more = (listed - fat.len()).min(present as usize / per + 1);
        fat.extend((0..more).map(|_| None));
    }
    fat.truncate(listed);
    file.fat = fat;
    if !file.cut() {
        return Ok(None);
    }

    // The directory: all of it, or the file doesn't open.
    let dir = file.chain(u32_at(data, 0x30), None);
    if !dir.whole || !dir.all_held || dir.held.is_empty() {
        return Err(STG_E_READFAULT);
    }
    let entries: Vec<Entry> = dir
        .held
        .iter()
        .flat_map(|&id| {
            file.sector(id)
                .unwrap()
                .chunks(128)
                .map(entry)
                .collect::<Vec<_>>()
        })
        .collect();
    if entries[0].kind != ROOT {
        return Err(STG_E_READFAULT);
    }

    // The mini stream and its FAT, as far as the file holds them.
    let root = &entries[0];
    let mini_chain = file.chain(root.start, Some((root.size as usize).div_ceil(sector)));
    let mini = file.bytes(&mini_chain, root.size as usize);
    let minifat_chain = file.chain(u32_at(data, 0x3C), None);
    let minifat: Vec<u32> = file
        .bytes(&minifat_chain, usize::MAX)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();
    let mini_lost = !mini_chain.whole || !minifat_chain.whole;
    // A stream's bytes the file holds, and whether its chain is lost.
    let stream = |e: &Entry| -> (Vec<u8>, bool) {
        let size = e.size as usize;
        if e.size >= MINI_CUTOFF {
            let chain = file.chain(e.start, Some(size.div_ceil(sector)));
            return (file.bytes(&chain, size), !chain.whole);
        }
        let mut out = Vec::new();
        let mut at = e.start;
        while at <= MAX_REGULAR && out.len() < size {
            let from = at as usize * MINI_SECTOR;
            let Some(bytes) = mini.get(from..from + MINI_SECTOR) else {
                break;
            };
            out.extend_from_slice(bytes);
            let Some(&next) = minifat.get(at as usize) else {
                break;
            };
            at = next;
        }
        out.truncate(size);
        (out, mini_lost)
    };

    // The tree in the order cfb reads a whole file in, so that
    // EnumElements lists a storage's elements in the same order whether
    // the file is cut or not: each storage before its elements, and the
    // elements of a storage in the order of its tree, sorted by name.
    let mut elements = vec![Element {
        parent: 0,
        storage: true,
        clsid: root.clsid.clone(),
        bits: root.bits,
        created: root.created,
        modified: root.modified,
        ..Element::default()
    }];
    let mut seen = vec![false; entries.len()];
    seen[0] = true;
    // (entry, the element of its storage), the next one on top.
    let mut todo = Vec::new();
    // The entry `id` and those down its left side: the leftmost, the
    // first by name, ends on top. An entry already seen ends a side, so
    // a tree that loops ends.
    let left_side = |todo: &mut Vec<(u32, u32)>, seen: &mut [bool], mut id: u32, parent: u32| {
        while let Some(e) = entries.get(id as usize)
            && !seen[id as usize]
        {
            seen[id as usize] = true;
            todo.push((id, parent));
            id = e.left;
        }
    };
    left_side(&mut todo, &mut seen, root.child, 0);
    while let Some((id, parent)) = todo.pop() {
        let e = &entries[id as usize];
        left_side(&mut todo, &mut seen, e.right, parent);
        let storage = match e.kind {
            STORAGE => true,
            STREAM => false,
            _ => continue,
        };
        let index = elements.len() as u32;
        let (bytes, unreadable) = if storage {
            (Vec::new(), false)
        } else {
            stream(e)
        };
        let missing = if storage {
            0
        } else {
            e.size - bytes.len() as u32
        };
        elements.push(Element {
            name: e.name.clone(),
            parent,
            storage,
            clsid: e.clsid.clone(),
            bits: e.bits,
            data: bytes,
            missing: Since(missing),
            unreadable: Since(unreadable),
            created: if storage { e.created } else { 0 },
            modified: if storage { e.modified } else { 0 },
            gone: false,
        });
        if storage {
            left_side(&mut todo, &mut seen, e.child, index);
        }
    }
    Ok(Some(elements))
}
