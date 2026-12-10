//! Docfiles cut short: a compound file whose sectors stop before the
//! ones its FAT uses, as a save that failed halfway leaves one.
//!
//! Windows 98 SE's OLE32 opens one as long as the file holds the
//! directory and the FAT sectors that chain it: StgOpenStorage gives
//! S_OK, EnumElements and Stat give each stream the size the directory
//! says, and a stream reads up to the first of its sectors the file
//! doesn't hold. A Read that gets some bytes gives S_OK and their count,
//! and one that gets none, with the position before the stream's end,
//! gives STG_E_READFAULT. The FAT is read as it is needed: a missing FAT
//! sector ends only the chains that run through the entries it holds.
//! A file with only its header fails to open with STG_E_READFAULT
//! (`fixtures/probe-stg-open-short`).
//!
//! cfb refuses such a file, so this reads it: the elements with the
//! bytes the file has of each stream, and the bytes it lacks counted in
//! `missing`.

use super::{Element, STG_E_READFAULT};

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

/// The file's sectors and the FAT entries it holds.
struct File<'a> {
    data: &'a [u8],
    sector: usize,
    /// The sectors the file holds whole.
    present: u32,
    /// The FAT: None for an entry of a FAT sector the file doesn't hold.
    fat: Vec<Option<u32>>,
}

impl File<'_> {
    fn sector(&self, id: u32) -> Option<&[u8]> {
        (id < self.present).then(|| {
            let at = (id as usize + 1) * self.sector;
            &self.data[at..at + self.sector]
        })
    }

    /// The sectors of the chain from `start` that the file holds, in
    /// order, up to the first it doesn't hold or whose FAT entry it
    /// doesn't; and whether the chain ended there. A chain longer than
    /// the sectors the file holds runs through one of them twice: the
    /// FAT loops, and the walk stops there, unended.
    fn chain(&self, start: u32) -> (Vec<u32>, bool) {
        let mut ids = Vec::new();
        let mut at = start;
        while at <= MAX_REGULAR && ids.len() < self.present as usize {
            if at >= self.present {
                return (ids, false);
            }
            ids.push(at);
            match self.fat.get(at as usize).copied().flatten() {
                Some(next) => at = next,
                None => return (ids, false),
            }
        }
        (ids, at == END_OF_CHAIN)
    }

    /// The bytes of the chain from `start` the file holds, at most
    /// `size`.
    fn bytes(&self, start: u32, size: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for id in self.chain(start).0 {
            if out.len() >= size {
                break;
            }
            out.extend_from_slice(self.sector(id).unwrap());
        }
        out.truncate(size);
        out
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
/// those), or STG_E_READFAULT when it lacks its directory.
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

    // The FAT sectors the header and the DIFAT sectors list. A DIFAT
    // sector the file lacks leaves those after it unknown, and so does
    // a DIFAT chain longer than the file, which loops: either way the
    // file is read as cut. The counts in the header aren't trusted for
    // what is allocated, since a file cut short or damaged can hold
    // anything there.
    let mut fat_sectors: Vec<u32> = (0..109).map(|i| u32_at(data, 0x4C + 4 * i)).collect();
    let mut difat = u32_at(data, 0x44);
    let mut difat_count = u32_at(data, 0x48);
    let mut highest = 0u32;
    let mut unknown = false;
    let mut walked = 0u32;
    while difat <= MAX_REGULAR && difat_count > 0 {
        highest = highest.max(difat);
        let Some(s) = file.sector(difat).filter(|_| walked < present) else {
            unknown = true;
            break;
        };
        fat_sectors.extend((0..per - 1).map(|i| u32_at(s, 4 * i)));
        difat = u32_at(s, 4 * (per - 1));
        difat_count -= 1;
        walked += 1;
    }
    let listed = u32_at(data, 0x2C) as usize;
    if unknown && listed > fat_sectors.len() {
        highest = u32::MAX;
    }
    // The FAT entries of the sectors the file holds, None where the
    // FAT sector that has them is missing. The FAT sectors after those
    // only tell whether the FAT uses a sector past the file's end.
    let needed = (present as usize).div_ceil(per);
    let mut fat = Vec::with_capacity(needed * per);
    for (i, &id) in fat_sectors[..listed.min(fat_sectors.len())].iter().enumerate() {
        let s = if id <= MAX_REGULAR {
            highest = highest.max(id);
            file.sector(id)
        } else {
            None
        };
        if i < needed {
            match s {
                Some(s) => fat.extend((0..per).map(|k| Some(u32_at(s, 4 * k)))),
                None => fat.extend((0..per).map(|_| None)),
            }
        } else if s.is_none_or(|s| (0..per).any(|k| u32_at(s, 4 * k) != FREE)) {
            highest = u32::MAX;
            break;
        }
    }
    file.fat = fat;
    if let Some(last) = file.fat.iter().rposition(|e| e.is_some_and(|e| e != FREE)) {
        highest = highest.max(last as u32);
    }
    if highest < present && file.fat.iter().all(Option::is_some) {
        return Ok(None);
    }

    // The directory: all of it, or the file doesn't open.
    let (dir_ids, ended) = file.chain(u32_at(data, 0x30));
    if !ended || dir_ids.is_empty() {
        return Err(STG_E_READFAULT);
    }
    let entries: Vec<Entry> = dir_ids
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
    let mini = file.bytes(entries[0].start, entries[0].size as usize);
    let minifat: Vec<u32> = file
        .bytes(u32_at(data, 0x3C), usize::MAX)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();
    let stream = |e: &Entry| -> Vec<u8> {
        let size = e.size as usize;
        if e.size >= MINI_CUTOFF {
            return file.bytes(e.start, size);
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
        out
    };

    // The tree in the order cfb reads a whole file in, so that
    // EnumElements lists a storage's elements in the same order whether
    // the file is cut or not: each storage before its elements, and the
    // elements of a storage in the order of its tree, sorted by name.
    let root = &entries[0];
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
        let (bytes, missing) = if storage {
            (Vec::new(), 0)
        } else {
            let b = stream(e);
            let missing = e.size - b.len() as u32;
            (b, missing)
        };
        elements.push(Element {
            name: e.name.clone(),
            parent,
            storage,
            clsid: e.clsid.clone(),
            bits: e.bits,
            data: bytes,
            missing: super::Since(missing),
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
