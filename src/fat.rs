//! FAT12, FAT16 and FAT32 file systems on floppy and hard disk images, for
//! the drives mounted from them.
//!
//! A volume keeps only its boot sector's parameters and the parts of its
//! FAT it has read in memory and reads directories and files from the
//! image every time. Any
//! write to the image that the volume didn't make itself (INT 13h, INT 26h)
//! makes it read the boot sector and the FAT again, so DOS always sees what
//! is on the disk.
//!
//! Paths are the components of a DOS path from the root ("GAMES", "DOOM"),
//! with "." and ".." already folded away.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeSet;
use std::rc::Rc;

use chrono::{Datelike, Timelike};

use crate::disk::FatLayout;
use crate::diskimage::{Bpb, DiskImage, SECTOR_SIZE, STATUS_SECTOR_NOT_FOUND, STATUS_WRITE_PROTECTED};

pub const ATTR_READ_ONLY: u8 = 0x01;
pub const ATTR_HIDDEN: u8 = 0x02;
pub const ATTR_SYSTEM: u8 = 0x04;
pub const ATTR_VOLUME: u8 = 0x08;
pub const ATTR_DIRECTORY: u8 = 0x10;
pub const ATTR_ARCHIVE: u8 = 0x20;
/// The attributes of a long file name entry.
const ATTR_LONG_NAME: u8 = 0x0F;
/// The attributes a program can set (INT 21h AX=4301h).
const ATTR_CHANGEABLE: u8 = ATTR_READ_ONLY | ATTR_HIDDEN | ATTR_SYSTEM | ATTR_ARCHIVE;

const DELETED: u8 = 0xE5;
const ENTRY_SIZE: usize = 32;
const ENTRIES_PER_SECTOR: usize = SECTOR_SIZE / ENTRY_SIZE;

// DOS error codes.
const FILE_NOT_FOUND: u8 = 0x02;
const PATH_NOT_FOUND: u8 = 0x03;
const ACCESS_DENIED: u8 = 0x05;
const WRITE_FAULT: u8 = 0x1D;
const DISK_FULL: u8 = 0x27;
const READ_FAULT: u8 = 0x1E;

/// Volumes with fewer clusters than this have 12-bit FATs, and with fewer
/// than `FAT16_MAX_CLUSTERS` 16-bit ones.
const FAT12_MAX_CLUSTERS: u64 = 4085;
const FAT16_MAX_CLUSTERS: u64 = 65525;

/// The current local time as a directory entry has it: (time, date).
pub fn dos_now() -> (u16, u16) {
    let t = crate::hosttime::now();
    let time = (t.hour() << 11 | t.minute() << 5 | (t.second() / 2)) as u16;
    let date = (((t.year().clamp(1980, 2107) - 1980) as u32) << 9 | t.month() << 5 | t.day()) as u16;
    (time, date)
}

/// Where a directory entry is: a sector of the volume and the entry's place
/// in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryRef {
    sector: u64,
    index: usize,
}

/// A file or directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// "NAME.EXT", or "NAME" without an extension.
    pub name: String,
    pub attr: u8,
    pub time: u16,
    pub date: u16,
    pub cluster: u32,
    pub size: u32,
    /// Where the entry is; None for the root directory.
    pub at: Option<EntryRef>,
    /// The long file name in front of the entry, as Windows 95 writes
    /// them; `list` reads it.
    pub long_name: Option<String>,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attr & ATTR_DIRECTORY != 0
    }

    fn root() -> Self {
        Entry { name: String::new(), attr: ATTR_DIRECTORY, time: 0, date: 0, cluster: 0, size: 0, at: None, long_name: None }
    }

    fn parse(raw: &[u8], at: EntryRef) -> Self {
        let word = |i: usize| u16::from_le_bytes([raw[i], raw[i + 1]]);
        Entry {
            name: display_name(&raw[..11]),
            attr: raw[11],
            time: word(22),
            date: word(24),
            cluster: word(26) as u32,
            size: u32::from_le_bytes([raw[28], raw[29], raw[30], raw[31]]),
            at: Some(at),
            long_name: None,
        }
    }
}

/// The name of an 11-byte directory entry name, as DOS shows it.
fn display_name(raw: &[u8]) -> String {
    let text = |bytes: &[u8]| -> String {
        let mut s: String = bytes.iter().map(|&b| b as char).collect();
        s.truncate(s.trim_end_matches(' ').len());
        s
    };
    let mut raw: [u8; 11] = raw.try_into().unwrap();
    if raw[0] == 0x05 {
        raw[0] = DELETED;
    }
    let (stem, ext) = (text(&raw[..8]), text(&raw[8..]));
    if ext.is_empty() { stem } else { format!("{}.{}", stem, ext) }
}

/// A name the way a directory entry holds it: 8 and 3 characters in upper
/// case, padded with spaces. Longer parts are cut, as DOS does. None for a
/// name with characters that can't be in a DOS file name.
fn short_name(name: &str) -> Option<[u8; 11]> {
    match name {
        "." => return Some(*b".          "),
        ".." => return Some(*b"..         "),
        _ => {}
    }
    let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
    if stem.is_empty() || ext.contains('.') {
        return None;
    }
    let byte = |c: char| {
        let c = c.to_ascii_uppercase();
        let allowed = c.is_ascii_alphanumeric() || "!#$%&'()-@^_`{}~".contains(c) || ('\u{80}'..='\u{FF}').contains(&c);
        allowed.then_some(c as u8)
    };
    let mut raw = [b' '; 11];
    for (i, c) in stem.chars().take(8).enumerate() {
        raw[i] = byte(c)?;
    }
    for (i, c) in ext.chars().take(3).enumerate() {
        raw[8 + i] = byte(c)?;
    }
    if raw[0] == DELETED {
        raw[0] = 0x05;
    }
    Some(raw)
}

/// A name the way DOS shows the file it names: upper case, and cut to 8.3.
pub fn canonical_name(name: &str) -> Option<String> {
    short_name(name).map(|raw| display_name(&raw))
}

/// Whether a directory entry's name is `want` (a `short_name`), in any
/// case.
fn same_name(raw: &[u8], want: &[u8; 11]) -> bool {
    raw[..11].iter().zip(want).all(|(a, b)| a.to_ascii_uppercase() == *b)
}

/// Where a long file name entry has its 13 UTF-16 characters.
const LFN_OFFSETS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// The checksum of a DOS name that its long name entries carry.
fn checksum(name: &[u8; 11]) -> u8 {
    name.iter().fold(0u8, |sum, &b| sum.rotate_right(1).wrapping_add(b))
}

/// The long name that the long name entries `chain` (as they are on the
/// disk, the last part first) give the entry named `name`, if they are a
/// whole one that belongs to it.
fn long_name(chain: &[[u8; ENTRY_SIZE]], name: &[u8; 11]) -> Option<String> {
    let first = chain.first()?;
    let count = (first[0] & 0x3F) as usize;
    if first[0] & 0x40 == 0 || count != chain.len() {
        return None;
    }
    let sum = checksum(name);
    let mut units = Vec::new();
    for (i, raw) in chain.iter().rev().enumerate() {
        if (raw[0] & 0x3F) as usize != i + 1 || raw[13] != sum {
            return None;
        }
        for &offset in &LFN_OFFSETS {
            units.push(u16::from_le_bytes([raw[offset], raw[offset + 1]]));
        }
    }
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    Some(String::from_utf16_lossy(&units[..end]))
}

/// The DOS name Windows 95 makes for the long name `long`: the start of
/// its name without spaces, with ~1, ~2 and so on, and the start of its
/// extension, none of which are in `taken`.
fn alias(long: &str, taken: &[[u8; 11]]) -> Option<[u8; 11]> {
    let clean = |part: &str| -> String {
        part.chars()
            .filter(|&c| c != ' ' && c != '.')
            .map(|c| {
                let c = c.to_ascii_uppercase();
                if c.is_ascii_alphanumeric() || "!#$%&'()-@^_`{}~".contains(c) { c } else { '_' }
            })
            .collect()
    };
    let trimmed = long.trim_start_matches('.');
    let (stem, ext) = match trimmed.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, ext),
        _ => (trimmed, ""),
    };
    let mut stem = clean(stem);
    if stem.is_empty() {
        stem = "_".to_string();
    }
    let ext: String = clean(ext).chars().take(3).collect();
    (1..1_000_000u32).find_map(|n| {
        let suffix = format!("~{}", n);
        let keep = stem.len().min(8 - suffix.len()).min(if n < 10 { 6 } else { 8 });
        let mut raw = [b' '; 11];
        for (i, b) in stem.bytes().take(keep).chain(suffix.bytes()).enumerate() {
            raw[i] = b;
        }
        for (i, b) in ext.bytes().enumerate() {
            raw[8 + i] = b;
        }
        (!taken.contains(&raw)).then_some(raw)
    })
}

/// The names an entry named `long` gets in a directory, as Windows 95
/// makes them: the DOS name, and the long name entries it needs.
struct NewName {
    long: String,
    /// `long` in UTF-16, as its long name entries hold it.
    units: Vec<u16>,
    short: [u8; 11],
    /// False for a DOS name in upper case, which has no long name entries
    /// unless it could be taken for a numeric tail's (`tail_like`).
    needs_long: bool,
}

/// Whether the DOS name `raw` is one of the names numeric tails make from
/// the start of `name`'s: `name`'s extension, and a name before it that
/// is a start of `name`'s with "~" and digits after it. Windows 98 SE
/// writes long name entries for an 8.3 name in upper case that some entry
/// of its directory has such a name for, checked in 86Box with
/// CreateFileA, CreateDirectoryA and MoveFileA: "MADE.TXT" made beside
/// MADE~1.TXT, "ABCDEF.TXT" beside ABCD~1.TXT, "MNOPQ" beside MNOP~1,
/// "QQ~2.TXT" beside QQ~1.TXT, and a rename of "Third file.txt" to its
/// own alias THIRDF~1.TXT all get them. "EFGH.TXT" beside EFGH~1.DAT,
/// "IJK.TXT" beside IJKL~1.TXT, "BASEX.TXT" beside BASE.TXT, "KLMN.TXT"
/// with KLMN~1.TXT in a subdirectory, and one beside a deleted tail name
/// get none.
fn tail_like(raw: &[u8; 11], name: &[u8; 11]) -> bool {
    if raw[8..] != name[8..] {
        return false;
    }
    let stem = raw[..8].trim_ascii_end();
    let Some(tilde) = stem.iter().rposition(|&b| b == b'~') else {
        return false;
    };
    let digits = &stem[tilde + 1..];
    !digits.is_empty()
        && digits.iter().all(u8::is_ascii_digit)
        && name[..8].starts_with(&stem[..tilde])
}

impl NewName {
    /// The names for `long` among the entries `names` of its directory:
    /// 03h for a name Windows doesn't allow, 05h if an entry has it, as
    /// its long name or its DOS name, in any case. `renamed` is for a
    /// rename in the entry's own directory (`FatVolume::rename_long`),
    /// which `names` leaves out: the entry's DOS name, and whether the
    /// rename changes only the case of its name.
    fn new(names: &[Entry], long: &str, renamed: Option<([u8; 11], bool)>) -> Result<Self, u8> {
        let long = long.trim_end_matches(['.', ' ']);
        let units = long_units(long).ok_or(PATH_NOT_FOUND)?;
        if names.iter().any(|e| has_name(e, long)) {
            return Err(ACCESS_DENIED);
        }
        // A rename that changes more than the case doesn't take the
        // entry's alias again.
        let held = renamed.filter(|&(_, recased)| !recased).map(|(own, _)| own);
        let taken: Vec<[u8; 11]> = names
            .iter()
            .filter_map(|e| short_name(&e.name))
            .chain(held)
            .collect();
        // A DOS name as it is needs no long name; one in lower case keeps
        // its case in one.
        let exact = short_name(long)
            .filter(|raw| display_name(raw).eq_ignore_ascii_case(long) && raw[0] != b'.');
        // On Windows 98 a rename that changes only the case writes the
        // new name in long name entries, in upper case too: "config.cfg"
        // renamed to "CONFIG.CFG" keeps them, as does "Third file.txt"
        // renamed to its alias, which is also a numeric tail of its own
        // DOS name (`tail_like`). The entry being renamed counts among
        // the names beside it.
        let recased = renamed.is_some_and(|(_, recased)| recased);
        let beside = |raw: &[u8; 11]| {
            names
                .iter()
                .filter_map(|e| short_name(&e.name))
                .chain(renamed.map(|(own, _)| own))
                .any(|other| tail_like(&other, raw))
        };
        let (short, needs_long) = match exact {
            Some(raw) if display_name(&raw) == long => (raw, recased || beside(&raw)),
            Some(raw) => (raw, true),
            None => (alias(long, &taken).ok_or(ACCESS_DENIED)?, true),
        };
        Ok(NewName {
            long: long.to_string(),
            units,
            short,
            needs_long,
        })
    }

    /// The names for an entry whose DOS name is `short`, chosen by the
    /// caller, and whose long name is `long`, among the entries `names`
    /// of its directory (the entry itself left out). It has long name
    /// entries where `long` isn't `short` as DOS shows it, case
    /// included, and where an entry beside it has a numeric tail made
    /// from `short` (`tail_like`), as `new` decides. None if Windows
    /// doesn't allow `long`, or another entry has it as its long name or
    /// its DOS name, in any case: two entries with one name would leave a
    /// long-name call unable to tell them apart.
    fn given(names: &[Entry], short: [u8; 11], long: &str) -> Option<Self> {
        let long = long.trim_end_matches(['.', ' ']);
        let units = long_units(long)?;
        if names.iter().any(|e| has_name(e, long)) {
            return None;
        }
        let tail = names
            .iter()
            .filter_map(|e| short_name(&e.name))
            .any(|other| tail_like(&other, &short));
        Some(NewName {
            long: long.to_string(),
            units,
            short,
            needs_long: display_name(&short) != long || tail,
        })
    }

    /// The directory slots the entry takes, its long name entries counted.
    fn slots(&self) -> usize {
        if self.needs_long {
            self.units.len().div_ceil(13) + 1
        } else {
            1
        }
    }
}

/// `long` in UTF-16, if Windows allows it as a long name: 1 to 255
/// characters, none of them a control character or one of \/:*?"<>|.
fn long_units(long: &str) -> Option<Vec<u16>> {
    let units: Vec<u16> = long.encode_utf16().collect();
    let allowed = !units.is_empty()
        && units.len() <= 255
        && !long.chars().any(|c| c < ' ' || "\\/:*?\"<>|".contains(c));
    allowed.then_some(units)
}

/// Whether `entry` has the name `long`, as its DOS name or its long name,
/// in any case.
fn has_name(entry: &Entry, long: &str) -> bool {
    entry.name.eq_ignore_ascii_case(long)
        || entry
            .long_name
            .as_deref()
            .is_some_and(|l| same_long(l, long))
}

/// A path of owned components as the volume's functions take it.
fn as_strs(parts: &[String]) -> Vec<&str> {
    parts.iter().map(String::as_str).collect()
}

/// Whether two long names are the same name: Windows compares them
/// without regard to case.
fn same_long(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether `entry` is the one a long-name call means by `part`: its long
/// name in any case, or its DOS name written out in full. DOS cuts a
/// longer name to 8.3 to find it (`short_name`); Win32's calls don't.
/// The DOS name matches in any case, as DOS's `same_name` matches it: a
/// disk written by another system may hold one in lower case.
fn named(entry: &Entry, part: &str) -> bool {
    entry
        .long_name
        .as_deref()
        .is_some_and(|l| same_long(l, part))
        || canonical_name(part)
            .is_some_and(|c| c.eq_ignore_ascii_case(&entry.name) && c.eq_ignore_ascii_case(part))
}

/// The width of a volume's FAT entries, which its cluster count decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FatType {
    Fat12,
    Fat16,
    Fat32,
}

/// Where the parts of a volume are, from its BPB.
#[derive(Clone, Copy, Debug)]
struct Params {
    bpb: Bpb,
    kind: FatType,
    /// The fixed root directory of FAT12 and FAT16; FAT32's is a chain of
    /// clusters from `root_cluster` on.
    root_start: u64,
    root_sectors: u64,
    root_cluster: u32,
    data_start: u64,
    /// Data clusters on the volume: cluster numbers 2 to `clusters + 1`.
    clusters: u32,
    cluster_bytes: u64,
    /// The FAT in use, and whether the others are kept the same (FAT32's
    /// ExtFlags can turn the mirroring off).
    active_fat: u8,
    mirrored: bool,
}

impl Params {
    fn new(bpb: Bpb, volume_sectors: u64) -> Result<Self, String> {
        let per_cluster = bpb.sectors_per_cluster as u64;
        let root_sectors = (bpb.root_entries as u64 * ENTRY_SIZE as u64).div_ceil(SECTOR_SIZE as u64);
        let root_start = bpb.reserved_sectors as u64 + bpb.fats as u64 * bpb.sectors_per_fat as u64;
        let data_start = root_start + root_sectors;
        let total = bpb.total_sectors as u64;
        if data_start >= total {
            return Err("Invalid FAT file system".to_string());
        }
        // The cluster count by the BPB decides the FAT type; those that
        // lie past the end of an image cut short can't be used. A FAT32
        // BPB is FAT32 whatever the count.
        let kind = match (total - data_start) / per_cluster {
            _ if bpb.fat32.is_some() => FatType::Fat32,
            n if n < FAT12_MAX_CLUSTERS => FatType::Fat12,
            n if n < FAT16_MAX_CLUSTERS => FatType::Fat16,
            _ => return Err("Invalid FAT file system".to_string()),
        };
        let fat_bytes = bpb.sectors_per_fat as u64 * SECTOR_SIZE as u64;
        let fat_entries = match kind {
            FatType::Fat12 => fat_bytes * 2 / 3,
            FatType::Fat16 => fat_bytes / 2,
            FatType::Fat32 => (fat_bytes / 4).min(FAT32_MAX_CLUSTERS + 2),
        };
        let clusters = ((total.min(volume_sectors).saturating_sub(data_start)) / per_cluster)
            .min(fat_entries.saturating_sub(2)) as u32;
        let (active_fat, mirrored) = match bpb.fat32 {
            Some(f) if f.ext_flags & 0x80 != 0 && ((f.ext_flags & 0x0F) as u8) < bpb.fats => {
                ((f.ext_flags & 0x0F) as u8, false)
            }
            _ => (0, true),
        };
        let root_cluster = bpb.fat32.map_or(0, |f| f.root_cluster);
        if kind == FatType::Fat32 && !(2..=clusters as u64 + 1).contains(&(root_cluster as u64)) {
            return Err("Invalid FAT file system".to_string());
        }
        Ok(Params {
            bpb,
            kind,
            root_start,
            root_sectors,
            root_cluster,
            data_start,
            clusters,
            cluster_bytes: per_cluster * SECTOR_SIZE as u64,
            active_fat,
            mirrored,
        })
    }

    fn cluster_sector(&self, cluster: u32) -> u64 {
        self.data_start + (cluster as u64 - 2) * self.bpb.sectors_per_cluster as u64
    }

    fn fat32(&self) -> bool {
        self.kind == FatType::Fat32
    }

    /// The directory entry `raw` at `at`: FAT32's has the high word of its
    /// first cluster at 14h, where FAT12 and FAT16 have OS/2's extended
    /// attributes.
    fn entry(&self, raw: &[u8], at: EntryRef) -> Entry {
        let mut entry = Entry::parse(raw, at);
        if self.fat32() {
            entry.cluster |= (u16::from_le_bytes([raw[20], raw[21]]) as u32) << 16;
        }
        entry
    }

    /// Put `cluster` into the directory entry `raw` as the file's first.
    fn set_cluster(&self, raw: &mut [u8], cluster: u32) {
        raw[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        if self.fat32() {
            raw[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        }
    }

    /// Mark the directory entry `raw` as written now: the archive bit, the
    /// time and date, `cluster` as its first and `size` as its size.
    fn set_written(&self, raw: &mut [u8], cluster: u32, size: u32) {
        let (time, date) = dos_now();
        raw[11] |= ATTR_ARCHIVE;
        raw[22..24].copy_from_slice(&time.to_le_bytes());
        raw[24..26].copy_from_slice(&date.to_le_bytes());
        self.set_cluster(raw, cluster);
        raw[28..32].copy_from_slice(&size.to_le_bytes());
    }

    /// Where the boot sector's extended BPB (signature 29h, then the
    /// serial number and the label) is.
    fn extended_bpb(&self) -> usize {
        if self.fat32() { 0x42 } else { 0x26 }
    }
}

/// Bytes of the FAT read at a time.
const FAT_CHUNK: usize = 4096;
/// The most clusters a FAT32 volume has: 28-bit cluster numbers up to
/// 0FFFFFF6h, below the bad cluster and end of chain marks.
const FAT32_MAX_CLUSTERS: u64 = 0x0FFF_FFF5;
/// FAT32's entries have 28 bits; the top 4 are reserved and kept.
const FAT32_MASK: u32 = 0x0FFF_FFFF;

/// The FSInfo sector's signatures, and where its free cluster count and
/// the next free cluster hint are.
const FSINFO_LEAD: u32 = 0x4161_5252;
const FSINFO_STRUCT: u32 = 0x6141_7272;
const FSINFO_TRAIL: u32 = 0xAA55_0000;
const FSINFO_FREE: usize = 488;
const FSINFO_NEXT: usize = 492;

/// What the volume keeps in memory.
struct State {
    params: Params,
    disk: Rc<DiskImage>,
    /// The FAT in use's first sector on the disk, and its size.
    fat_at: u64,
    fat_len: usize,
    /// The FAT in use, `FAT_CHUNK` bytes at a time as they're needed: a
    /// big FAT32 volume's FAT is many megabytes.
    chunks: RefCell<Vec<Option<Box<[u8]>>>>,
    /// FAT sectors changed in memory and not yet written to the image.
    dirty: BTreeSet<u64>,
    /// The image's write count the FAT was read at, or last written at.
    generation: u64,
    /// Where to look for a free cluster first.
    next_free: u32,
    /// The free clusters, once counted.
    free: Option<u32>,
    /// FAT32's FSInfo sector, if it has a valid one.
    fsinfo: Option<u64>,
}

impl State {
    fn max_cluster(&self) -> u32 {
        self.params.clusters + 1
    }

    /// The FAT's `N` bytes from `at`, read from the disk as needed; None
    /// if it can't be read.
    fn fat_bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        if at + N > self.fat_len {
            return Some([0; N]);
        }
        let mut chunks = self.chunks.borrow_mut();
        let mut out = [0u8; N];
        for (i, byte) in out.iter_mut().enumerate() {
            let pos = at + i;
            let chunk = &mut chunks[pos / FAT_CHUNK];
            if chunk.is_none() {
                let first = pos / FAT_CHUNK * FAT_CHUNK;
                let mut data = vec![0u8; FAT_CHUNK.min(self.fat_len - first)];
                self.disk.read(self.fat_at + (first / SECTOR_SIZE) as u64, &mut data).ok()?;
                *chunk = Some(data.into_boxed_slice());
            }
            *byte = chunk.as_ref().unwrap()[pos % FAT_CHUNK];
        }
        Some(out)
    }

    /// Change the FAT's bytes from `at`, which `fat_bytes` has read.
    fn put_fat_bytes(&mut self, at: usize, data: &[u8]) {
        let chunks = self.chunks.get_mut();
        for (i, &byte) in data.iter().enumerate() {
            let pos = at + i;
            if let Some(chunk) = &mut chunks[pos / FAT_CHUNK] {
                chunk[pos % FAT_CHUNK] = byte;
            }
        }
        self.dirty.insert((at / SECTOR_SIZE) as u64);
        self.dirty.insert(((at + data.len() - 1) / SECTOR_SIZE) as u64);
    }

    /// A bad cluster's mark, which is what a FAT that can't be read has.
    fn bad(&self) -> u32 {
        self.end_of_chain() - 8
    }

    fn get(&self, n: u32) -> u32 {
        let n = n as usize;
        match self.params.kind {
            FatType::Fat12 => self.fat_bytes::<2>(n * 3 / 2).map_or(self.bad(), |b| {
                let pair = u16::from_le_bytes(b) as u32;
                if n & 1 == 1 { pair >> 4 } else { pair & 0xFFF }
            }),
            FatType::Fat16 => self.fat_bytes::<2>(n * 2).map_or(self.bad(), |b| u16::from_le_bytes(b) as u32),
            FatType::Fat32 => self.fat_bytes::<4>(n * 4).map_or(self.bad(), |b| u32::from_le_bytes(b) & FAT32_MASK),
        }
    }

    fn set(&mut self, n: u32, value: u32) {
        let old = self.get(n);
        let at = n as usize;
        match self.params.kind {
            FatType::Fat16 => {
                if at * 2 + 2 > self.fat_len {
                    return;
                }
                self.put_fat_bytes(at * 2, &(value as u16).to_le_bytes());
            }
            FatType::Fat32 => {
                let Some(raw) = self.fat_bytes::<4>(at * 4).filter(|_| at * 4 + 4 <= self.fat_len) else { return };
                let kept = u32::from_le_bytes(raw) & !FAT32_MASK;
                self.put_fat_bytes(at * 4, &(kept | (value & FAT32_MASK)).to_le_bytes());
            }
            FatType::Fat12 => {
                let at = at * 3 / 2;
                let Some([lo, hi]) = self.fat_bytes::<2>(at).filter(|_| at + 2 <= self.fat_len) else { return };
                let pair = if n & 1 == 1 {
                    [(lo & 0x0F) | (value << 4) as u8, (value >> 4) as u8]
                } else {
                    [value as u8, (hi & 0xF0) | ((value >> 8) & 0x0F) as u8]
                };
                self.put_fat_bytes(at, &pair);
            }
        }
        if let Some(free) = &mut self.free {
            match (old == 0, value == 0) {
                (true, false) => *free = free.saturating_sub(1),
                (false, true) => *free += 1,
                _ => {}
            }
        }
    }

    fn end_of_chain(&self) -> u32 {
        match self.params.kind {
            FatType::Fat12 => 0xFFF,
            FatType::Fat16 => 0xFFFF,
            FatType::Fat32 => FAT32_MASK,
        }
    }

    /// The cluster after `cluster` in its chain: None at the end of the
    /// chain, or where the FAT is damaged.
    fn next(&self, cluster: u32) -> Option<u32> {
        let next = self.get(cluster);
        (2..=self.max_cluster()).contains(&next).then_some(next)
    }

    /// The clusters of the chain that starts at `first`.
    fn chain(&self, first: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut cluster = Some(first).filter(|c| (2..=self.max_cluster()).contains(c));
        while let Some(c) = cluster {
            // A FAT that loops back gives out after every cluster once.
            if chain.len() > self.params.clusters as usize {
                break;
            }
            chain.push(c);
            cluster = self.next(c);
        }
        chain
    }

    /// The first cluster of the directory `dir`: FAT32's root directory's
    /// for the root.
    fn dir_cluster(&self, dir: &Entry) -> u32 {
        if dir.cluster == 0 { self.params.root_cluster } else { dir.cluster }
    }

    /// Take a free cluster and end a chain with it.
    fn allocate(&mut self) -> Option<u32> {
        if self.free == Some(0) {
            return None;
        }
        let max = self.max_cluster();
        let start = self.next_free.clamp(2, max.max(2));
        let found = (start..=max).chain(2..start).find(|&c| self.get(c) == 0)?;
        self.set(found, self.end_of_chain());
        self.next_free = if found == max { 2 } else { found + 1 };
        Some(found)
    }

    fn free_chain(&mut self, first: u32) {
        for c in self.chain(first) {
            self.set(c, 0);
        }
    }

    fn free_clusters(&mut self) -> u32 {
        if let Some(free) = self.free {
            return free;
        }
        let free = (2..=self.max_cluster()).filter(|&c| self.get(c) == 0).count() as u32;
        self.free = Some(free);
        free
    }
}

/// A FAT12, FAT16 or FAT32 file system on a disk image.
pub struct FatVolume {
    disk: Rc<DiskImage>,
    /// The volume's first sector on the disk.
    start: u64,
    sectors: u64,
    state: RefCell<State>,
}

impl std::fmt::Debug for FatVolume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FatVolume({}, {})", self.disk.path().display(), self.start)
    }
}

impl FatVolume {
    /// The file system of the `sectors` sectors of `disk` from `start` on.
    pub fn open(disk: Rc<DiskImage>, start: u64, sectors: u64) -> Result<Self, String> {
        let state = Self::load(&disk, start, sectors)?;
        Ok(FatVolume { disk, start, sectors, state: RefCell::new(state) })
    }

    fn load(disk: &Rc<DiskImage>, start: u64, sectors: u64) -> Result<State, String> {
        let mut boot = [0u8; SECTOR_SIZE];
        disk.read(start, &mut boot).map_err(|_| "Can't read the boot sector".to_string())?;
        let bpb = match Bpb::parse(&boot) {
            Some(bpb) => bpb,
            None if disk.is_floppy() => dos1_bpb(disk)?,
            None => return Err("No FAT file system on the disk".to_string()),
        };
        let params = Params::new(bpb, sectors)?;
        let fat_at = start + bpb.reserved_sectors as u64 + params.active_fat as u64 * bpb.sectors_per_fat as u64;
        let fat_len = bpb.sectors_per_fat as usize * SECTOR_SIZE;
        let mut first = [0u8; SECTOR_SIZE];
        disk.read(fat_at, &mut first).map_err(|_| "Can't read the FAT".to_string())?;
        let mut state = State {
            params,
            disk: disk.clone(),
            fat_at,
            fat_len,
            chunks: RefCell::new(vec![None; fat_len.div_ceil(FAT_CHUNK)]),
            dirty: BTreeSet::new(),
            generation: disk.generation(),
            next_free: 2,
            free: None,
            fsinfo: None,
        };
        // FAT32's FSInfo sector hints where the free clusters start. Its
        // count isn't taken on trust: DOS counts them itself.
        if let Some(sector) = bpb.fat32.map(|f| f.fsinfo as u64).filter(|&s| s > 0 && s < bpb.reserved_sectors as u64) {
            let mut info = [0u8; SECTOR_SIZE];
            let dword = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
            if disk.read(start + sector, &mut info).is_ok()
                && dword(&info, 0) == FSINFO_LEAD
                && dword(&info, 484) == FSINFO_STRUCT
                && dword(&info, 508) == FSINFO_TRAIL
            {
                state.fsinfo = Some(sector);
                let next = dword(&info, FSINFO_NEXT);
                if (2..=state.max_cluster()).contains(&next) {
                    state.next_free = next;
                }
            }
        }
        Ok(state)
    }

    /// The volume's state, read again from the image if something else
    /// wrote to it.
    fn state(&self) -> RefMut<'_, State> {
        let mut state = self.state.borrow_mut();
        if state.generation != self.disk.generation() {
            match Self::load(&self.disk, self.start, self.sectors) {
                Ok(fresh) => *state = fresh,
                // A boot sector overwritten with junk: keep going with what
                // was there.
                Err(_) => state.generation = self.disk.generation(),
            }
        }
        state
    }

    /// Write the changed FAT sectors to every FAT (the one in use alone
    /// when FAT32's mirroring is off) and FAT32's free cluster count and
    /// hint to its FSInfo sector, and take the image's state as the
    /// volume's own.
    fn finish(&self, state: &mut State) -> Result<(), u8> {
        let p = state.params;
        let dirty = std::mem::take(&mut state.dirty);
        let changed = !dirty.is_empty();
        let copies: Vec<u64> = if p.mirrored { (0..p.bpb.fats as u64).collect() } else { vec![p.active_fat as u64] };
        let mut result = Ok(());
        for sector in dirty {
            let at = sector as usize * SECTOR_SIZE;
            let Some(data) = state.chunks.get_mut()[at / FAT_CHUNK].as_ref().map(|chunk| {
                let within = at % FAT_CHUNK;
                chunk[within..within + SECTOR_SIZE.min(chunk.len() - within)].to_vec()
            }) else {
                continue;
            };
            for &copy in &copies {
                let target = p.bpb.reserved_sectors as u64 + copy * p.bpb.sectors_per_fat as u64 + sector;
                if self.write_sector(target, &data).is_err() {
                    result = Err(WRITE_FAULT);
                }
            }
        }
        if let Some(sector) = state.fsinfo.filter(|_| changed) {
            let mut info = [0u8; SECTOR_SIZE];
            self.read_sector(sector, &mut info)?;
            // Counted once, then kept up to date as the FAT changes.
            let free = state.free_clusters();
            info[FSINFO_FREE..FSINFO_FREE + 4].copy_from_slice(&free.to_le_bytes());
            info[FSINFO_NEXT..FSINFO_NEXT + 4].copy_from_slice(&state.next_free.to_le_bytes());
            if self.write_sector(sector, &info).is_err() {
                result = Err(WRITE_FAULT);
            }
        }
        state.generation = self.disk.generation();
        result
    }

    pub fn disk(&self) -> &Rc<DiskImage> {
        &self.disk
    }

    /// The volume's first sector on the disk.
    pub fn start(&self) -> u64 {
        self.start
    }

    fn read_sector(&self, sector: u64, buf: &mut [u8]) -> Result<(), u8> {
        self.disk.read(self.start + sector, buf).map_err(|_| READ_FAULT)
    }

    fn write_sector(&self, sector: u64, data: &[u8]) -> Result<(), u8> {
        self.disk.write(self.start + sector, data).map_err(|_| WRITE_FAULT)
    }

    /// Where the file system's parts are, as the DPB and BPB describe
    /// them.
    pub fn layout(&self) -> FatLayout {
        let state = self.state();
        let p = state.params;
        FatLayout {
            bytes_per_sector: p.bpb.bytes_per_sector,
            sectors_per_cluster: p.bpb.sectors_per_cluster as u16,
            clusters: p.clusters,
            reserved_sectors: p.bpb.reserved_sectors,
            fats: p.bpb.fats as u16,
            root_entries: p.bpb.root_entries,
            sectors_per_fat: p.bpb.sectors_per_fat,
            sectors_per_track: p.bpb.sectors_per_track,
            heads: p.bpb.heads,
            hidden_sectors: p.bpb.hidden_sectors,
            media: p.bpb.media,
            sectors: p.bpb.total_sectors,
            fat32: p.bpb.fat32.map(|f| crate::disk::Fat32Layout {
                root_cluster: f.root_cluster,
                fsinfo: f.fsinfo,
                backup_boot: f.backup_boot,
                ext_flags: f.ext_flags,
            }),
        }
    }

    pub fn fat_type(&self) -> FatType {
        self.state().params.kind
    }

    pub fn free_clusters(&self) -> u32 {
        self.state().free_clusters()
    }

    /// Where the search for a free cluster starts.
    pub fn next_free(&self) -> u32 {
        self.state().next_free
    }

    /// The boot sector and where its extended BPB is, if it has one
    /// (signature 29h at 26h, or at 42h on FAT32).
    fn extended_bpb(&self) -> Option<([u8; SECTOR_SIZE], usize)> {
        let at = self.state().params.extended_bpb();
        let mut boot = [0u8; SECTOR_SIZE];
        self.read_sector(0, &mut boot).ok()?;
        (boot[at] == 0x29).then_some((boot, at))
    }

    /// The volume label: the root directory's label entry, or else the
    /// boot sector's.
    pub fn label(&self) -> Option<String> {
        let state = self.state();
        let from_root = self.slots(&state, &Entry::root()).ok().and_then(|slots| {
            slots
                .iter()
                .find(|(_, raw)| raw[0] != DELETED && raw[11] != ATTR_LONG_NAME && raw[11] & ATTR_VOLUME != 0)
                .map(|(_, raw)| raw[..11].iter().map(|&b| b as char).collect::<String>())
        });
        drop(state);
        let label = from_root.or_else(|| {
            let (boot, at) = self.extended_bpb()?;
            let label: String = boot[at + 5..at + 16].iter().map(|&b| b as char).collect();
            (label.trim() != "NO NAME").then_some(label)
        })?;
        let label = label.trim_end().to_string();
        (!label.is_empty()).then_some(label)
    }

    /// The volume serial number from the boot sector.
    pub fn serial(&self) -> Option<u32> {
        let (boot, at) = self.extended_bpb()?;
        Some(u32::from_le_bytes(boot[at + 1..at + 5].try_into().unwrap()))
    }

    /// The sectors a directory's entries are in.
    fn dir_sectors(&self, state: &State, dir: &Entry) -> Vec<u64> {
        let p = &state.params;
        if dir.cluster == 0 && !p.fat32() {
            return (p.root_start..p.root_start + p.root_sectors).collect();
        }
        let per_cluster = p.bpb.sectors_per_cluster as u64;
        state
            .chain(state.dir_cluster(dir))
            .into_iter()
            .flat_map(|c| {
                let first = p.cluster_sector(c);
                first..first + per_cluster
            })
            .collect()
    }

    /// Every entry slot of a directory up to its end marker, with where it
    /// is.
    fn slots(&self, state: &State, dir: &Entry) -> Result<Vec<(EntryRef, [u8; ENTRY_SIZE])>, u8> {
        let mut slots = Vec::new();
        let mut buf = [0u8; SECTOR_SIZE];
        for sector in self.dir_sectors(state, dir) {
            self.read_sector(sector, &mut buf)?;
            for index in 0..ENTRIES_PER_SECTOR {
                let raw: [u8; ENTRY_SIZE] = buf[index * ENTRY_SIZE..(index + 1) * ENTRY_SIZE].try_into().unwrap();
                if raw[0] == 0 {
                    return Ok(slots);
                }
                slots.push((EntryRef { sector, index }, raw));
            }
        }
        Ok(slots)
    }

    /// The file or directory named `want` in `dir`, with its raw entry.
    fn lookup(&self, state: &State, dir: &Entry, want: &[u8; 11]) -> Result<Option<(EntryRef, [u8; ENTRY_SIZE])>, u8> {
        Ok(self.slots(state, dir)?.into_iter().find(|(_, raw)| {
            raw[0] != DELETED && raw[11] != ATTR_LONG_NAME && raw[11] & ATTR_VOLUME == 0 && same_name(raw, want)
        }))
    }

    fn find_in(&self, state: &State, path: &[&str]) -> Result<Entry, u8> {
        let mut current = Entry::root();
        for (i, part) in path.iter().enumerate() {
            let missing = if i + 1 == path.len() { FILE_NOT_FOUND } else { PATH_NOT_FOUND };
            if !current.is_dir() {
                return Err(PATH_NOT_FOUND);
            }
            let want = short_name(part).ok_or(missing)?;
            let (at, raw) = self.lookup(state, &current, &want)?.ok_or(missing)?;
            current = state.params.entry(&raw, at);
            // ".." of a directory in the root points at cluster 0, or on
            // FAT32 sometimes at the root's own.
            if current.is_dir() && (current.cluster == 0 || current.cluster == state.params.root_cluster) {
                current = Entry::root();
            }
        }
        Ok(current)
    }

    /// `find_in` for a long-name call, whose path may have long names
    /// (`named`). The entry has its long name.
    fn find_long_in(&self, state: &State, path: &[&str]) -> Result<Entry, u8> {
        self.walk_long(state, path, &mut Vec::new())
    }

    /// `find_long_in`, with the DOS name of each entry on the way put in
    /// `names`.
    fn walk_long(
        &self,
        state: &State,
        path: &[&str],
        names: &mut Vec<String>,
    ) -> Result<Entry, u8> {
        let mut current = Entry::root();
        for (i, part) in path.iter().enumerate() {
            let missing = if i + 1 == path.len() {
                FILE_NOT_FOUND
            } else {
                PATH_NOT_FOUND
            };
            if !current.is_dir() {
                return Err(PATH_NOT_FOUND);
            }
            current = self
                .list_in(state, &current)?
                .into_iter()
                .find(|e| named(e, part))
                .ok_or(missing)?;
            names.push(current.name.clone());
            if current.is_dir()
                && (current.cluster == 0 || current.cluster == state.params.root_cluster)
            {
                current = Entry::root();
            }
        }
        Ok(current)
    }

    /// The directory `path` names in a long-name call: 03h if it isn't
    /// one.
    fn dir_long_in(&self, state: &State, path: &[&str]) -> Result<Entry, u8> {
        match self.find_long_in(state, path) {
            Ok(dir) if dir.is_dir() => Ok(dir),
            _ => Err(PATH_NOT_FOUND),
        }
    }

    /// `find` for a long-name call: the components of `path` may be long
    /// names, as Win32's calls give them, matched without regard to case.
    pub fn find_long(&self, path: &[&str]) -> Result<Entry, u8> {
        let state = self.state();
        self.find_long_in(&state, path)
    }

    /// The directory `path` names: 03h if it isn't one.
    fn dir_in(&self, state: &State, path: &[&str]) -> Result<Entry, u8> {
        match self.find_in(state, path) {
            Ok(dir) if dir.is_dir() => Ok(dir),
            _ => Err(PATH_NOT_FOUND),
        }
    }

    /// The file or directory at `path`: 02h if it's missing, 03h if a
    /// directory on the way is.
    pub fn find(&self, path: &[&str]) -> Result<Entry, u8> {
        let state = self.state();
        self.find_in(&state, path)
    }

    /// The files and directories in the directory at `path`, in the order
    /// they're on the disk, with their long names. Volume labels and
    /// deleted entries are left out.
    pub fn list(&self, path: &[&str]) -> Result<Vec<Entry>, u8> {
        let state = self.state();
        let dir = self.dir_in(&state, path)?;
        self.list_in(&state, &dir)
    }

    /// `list`, each entry with its slot: its place among the directory's
    /// entries, deleted ones and long names counted. DOS's FindNext goes
    /// on from the slot after the file it found, so deleting that file
    /// or adding others doesn't move the files still to come.
    pub fn list_slots(&self, path: &[&str]) -> Result<Vec<(usize, Entry)>, u8> {
        let state = self.state();
        let dir = self.dir_in(&state, path)?;
        self.list_slots_in(&state, &dir)
    }

    /// The path `path` of a long-name call (`find_long`) in DOS names: each
    /// component the DOS name of the entry it names, as DOS's calls find
    /// it. 02h if the last is missing, 03h if one before it is.
    pub fn dos_path(&self, path: &[&str]) -> Result<Vec<String>, u8> {
        let state = self.state();
        let mut names = Vec::new();
        self.walk_long(&state, path, &mut names)?;
        Ok(names)
    }

    /// Create the empty file `long` in the directory at `dir`, with a long
    /// file name entry as Windows 95 writes it where `long` isn't a DOS
    /// name already. `dir` is a path of a long-name call: its components
    /// may be long names or DOS names (`find_long`). Returns the entry,
    /// whose `name` is the DOS name made for it. 05h if the name is taken.
    pub fn create_long(&self, dir: &[&str], long: &str, attr: u8) -> Result<Entry, u8> {
        let mut state = self.state();
        let result = (|| {
            let dir = self.dir_long_in(&state, dir)?;
            self.add_long_entry(&mut state, &dir, long, (attr & ATTR_CHANGEABLE) | ATTR_ARCHIVE, 0)
        })();
        let finished = self.finish(&mut state);
        let entry = result?;
        finished.map(|()| entry)
    }

    /// Create the directory `long` in the directory at `dir`, as
    /// `create_long` a file.
    pub fn mkdir_long(&self, dir: &[&str], long: &str) -> Result<Entry, u8> {
        let mut state = self.state();
        let result = (|| {
            let parent = self.dir_long_in(&state, dir)?;
            let cluster = state.allocate().ok_or(DISK_FULL)?;
            let entry = match self.add_long_entry(&mut state, &parent, long, ATTR_DIRECTORY, cluster) {
                Ok(entry) => entry,
                Err(e) => {
                    state.set(cluster, 0);
                    return Err(e);
                }
            };
            let first = self.zero_cluster(&state, cluster)?;
            let mut dots = [0u8; SECTOR_SIZE];
            dots[..ENTRY_SIZE].copy_from_slice(&Self::new_entry(b".          ", ATTR_DIRECTORY, cluster));
            dots[ENTRY_SIZE..2 * ENTRY_SIZE]
                .copy_from_slice(&Self::new_entry(b"..         ", ATTR_DIRECTORY, parent.cluster));
            self.write_sector(first, &dots)?;
            Ok(entry)
        })();
        let finished = self.finish(&mut state);
        let entry = result?;
        finished.map(|()| entry)
    }

    /// Put an entry named `long` in `dir`: the long name entries, if it
    /// needs them, and the entry with its DOS name.
    fn add_long_entry(
        &self,
        state: &mut State,
        dir: &Entry,
        long: &str,
        attr: u8,
        cluster: u32,
    ) -> Result<Entry, u8> {
        let names = self.list_in(state, dir)?;
        let name = NewName::new(&names, long, None)?;
        let run = self.free_run(state, dir, name.slots(), &[])?;
        self.write_named(
            state,
            &run,
            &name,
            Self::new_entry(&name.short, attr, cluster),
        )
    }

    /// Write the entry `raw`, named `name`, into the slots `run`: the long
    /// name entries first, the last part first, then the entry.
    fn write_named(
        &self,
        state: &State,
        run: &[EntryRef],
        name: &NewName,
        mut raw: [u8; ENTRY_SIZE],
    ) -> Result<Entry, u8> {
        let pieces = run.len() - 1;
        let sum = checksum(&name.short);
        for (i, &at) in run[..pieces].iter().enumerate() {
            let seq = pieces - i;
            let mut lfn = [0u8; ENTRY_SIZE];
            lfn[0] = seq as u8 | if i == 0 { 0x40 } else { 0 };
            lfn[11] = ATTR_LONG_NAME;
            lfn[13] = sum;
            let part = (seq - 1) * 13;
            for (k, &offset) in LFN_OFFSETS.iter().enumerate() {
                let unit = match (part + k).cmp(&name.units.len()) {
                    std::cmp::Ordering::Less => name.units[part + k],
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 0xFFFF,
                };
                lfn[offset..offset + 2].copy_from_slice(&unit.to_le_bytes());
            }
            self.write_raw(at, &lfn)?;
        }
        raw[..11].copy_from_slice(&name.short);
        let at = run[pieces];
        self.write_raw(at, &raw)?;
        let mut entry = state.params.entry(&raw, at);
        entry.long_name = name.needs_long.then(|| name.long.clone());
        Ok(entry)
    }

    /// `list` for a directory entry already found.
    fn list_in(&self, state: &State, dir: &Entry) -> Result<Vec<Entry>, u8> {
        Ok(self
            .list_slots_in(state, dir)?
            .into_iter()
            .map(|(_, entry)| entry)
            .collect())
    }

    /// `list_slots` for a directory entry already found.
    fn list_slots_in(&self, state: &State, dir: &Entry) -> Result<Vec<(usize, Entry)>, u8> {
        let mut entries = Vec::new();
        let mut long: Vec<[u8; ENTRY_SIZE]> = Vec::new();
        for (slot, (at, raw)) in self.slots(state, dir)?.into_iter().enumerate() {
            if raw[0] != DELETED && raw[11] == ATTR_LONG_NAME {
                long.push(raw);
                continue;
            }
            let chain = std::mem::take(&mut long);
            if raw[0] == DELETED || raw[11] & ATTR_VOLUME != 0 {
                continue;
            }
            let mut entry = state.params.entry(&raw, at);
            entry.long_name = long_name(&chain, raw[..11].try_into().unwrap());
            entries.push((slot, entry));
        }
        Ok(entries)
    }

    /// `count` free entry slots in a row that `dir` has, as `free_run`
    /// finds them, without growing it.
    fn run_in(
        &self,
        state: &State,
        dir: &Entry,
        count: usize,
        reused: &[EntryRef],
    ) -> Result<Option<Vec<EntryRef>>, u8> {
        let run = self.free_tail(state, dir, count, reused)?;
        Ok((run.len() == count).then_some(run))
    }

    /// The first `count` free slots in a row in `dir` (the slots `reused`
    /// counted as free), or if it has none, the free slots at its end.
    fn free_tail(
        &self,
        state: &State,
        dir: &Entry,
        count: usize,
        reused: &[EntryRef],
    ) -> Result<Vec<EntryRef>, u8> {
        let mut buf = [0u8; SECTOR_SIZE];
        let mut run: Vec<EntryRef> = Vec::new();
        let mut ended = false;
        for sector in self.dir_sectors(state, dir) {
            self.read_sector(sector, &mut buf)?;
            for index in 0..ENTRIES_PER_SECTOR {
                let first = buf[index * ENTRY_SIZE];
                // Everything after the end marker is free.
                ended |= first == 0;
                if ended || first == DELETED || reused.contains(&EntryRef { sector, index }) {
                    run.push(EntryRef { sector, index });
                    if run.len() == count {
                        return Ok(run);
                    }
                } else {
                    run.clear();
                }
            }
        }
        Ok(run)
    }

    /// `count` free entry slots in a row in `dir`, growing a subdirectory
    /// (or FAT32's root directory) by clusters until there are. A FAT12 or
    /// FAT16 root directory can't grow: 05h. The slots `reused` count as
    /// free: those of an entry being renamed, which its new name can take.
    fn free_run(
        &self,
        state: &mut State,
        dir: &Entry,
        count: usize,
        reused: &[EntryRef],
    ) -> Result<Vec<EntryRef>, u8> {
        let mut run = self.free_tail(state, dir, count, reused)?;
        if run.len() == count {
            return Ok(run);
        }
        if dir.cluster == 0 && !state.params.fat32() {
            return Err(ACCESS_DENIED);
        }
        let per_cluster = state.params.bpb.sectors_per_cluster as u64;
        while run.len() < count {
            let last = *state.chain(state.dir_cluster(dir)).last().ok_or(ACCESS_DENIED)?;
            let cluster = state.allocate().ok_or(ACCESS_DENIED)?;
            state.set(last, cluster);
            let first = self.zero_cluster(state, cluster)?;
            for sector in first..first + per_cluster {
                for index in 0..ENTRIES_PER_SECTOR {
                    if run.len() < count {
                        run.push(EntryRef { sector, index });
                    }
                }
            }
        }
        Ok(run)
    }

    fn raw_entry(&self, at: EntryRef) -> Result<[u8; SECTOR_SIZE], u8> {
        let mut buf = [0u8; SECTOR_SIZE];
        self.read_sector(at.sector, &mut buf)?;
        Ok(buf)
    }

    /// The entry at `at` as it is on the disk now.
    pub fn reload(&self, at: EntryRef) -> Result<Entry, u8> {
        let state = self.state();
        let buf = self.raw_entry(at)?;
        let raw = &buf[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE];
        if raw[0] == 0 || raw[0] == DELETED {
            return Err(FILE_NOT_FOUND);
        }
        Ok(state.params.entry(raw, at))
    }

    /// Change the entry at `at` in place.
    fn update_entry(&self, at: EntryRef, change: impl FnOnce(&mut [u8])) -> Result<(), u8> {
        let mut buf = self.raw_entry(at)?;
        change(&mut buf[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE]);
        self.write_sector(at.sector, &buf)
    }

    fn write_raw(&self, at: EntryRef, raw: &[u8; ENTRY_SIZE]) -> Result<(), u8> {
        self.update_entry(at, |slot| slot.copy_from_slice(raw))
    }

    /// Mark the entry at `at` in `dir` deleted, with the long name entries
    /// in front of it.
    fn delete_entry(&self, state: &State, dir: &Entry, at: EntryRef) -> Result<(), u8> {
        for target in self.entry_slots(state, dir, at)? {
            self.update_entry(target, |slot| slot[0] = DELETED)?;
        }
        Ok(())
    }

    /// The slots the entry at `at` in `dir` takes: its own and those of
    /// the long name entries in front of it.
    fn entry_slots(&self, state: &State, dir: &Entry, at: EntryRef) -> Result<Vec<EntryRef>, u8> {
        let slots = self.slots(state, dir)?;
        let mut targets = vec![at];
        if let Some(i) = slots.iter().position(|(r, _)| *r == at) {
            targets.extend(
                slots[..i]
                    .iter()
                    .rev()
                    .take_while(|(_, raw)| raw[11] == ATTR_LONG_NAME && raw[0] != DELETED)
                    .map(|(r, _)| *r),
            );
        }
        Ok(targets)
    }

    /// Read from `offset` of `file` into `buf`: the number of bytes read,
    /// fewer at the end of the file.
    pub fn read(&self, file: &Entry, offset: u64, buf: &mut [u8]) -> Result<usize, u8> {
        let state = self.state();
        let size = file.size as u64;
        if offset >= size || buf.is_empty() {
            return Ok(0);
        }
        let len = (buf.len() as u64).min(size - offset) as usize;
        let cluster_bytes = state.params.cluster_bytes;
        let mut cluster = file.cluster;
        if !(2..=state.max_cluster()).contains(&cluster) {
            return Ok(0);
        }
        for _ in 0..offset / cluster_bytes {
            match state.next(cluster) {
                Some(next) => cluster = next,
                None => return Ok(0),
            }
        }
        let mut sector_buf = [0u8; SECTOR_SIZE];
        let mut done = 0;
        let mut pos = offset;
        while done < len {
            let within = pos % cluster_bytes;
            let sector = state.params.cluster_sector(cluster) + within / SECTOR_SIZE as u64;
            let skip = (within % SECTOR_SIZE as u64) as usize;
            let n = (SECTOR_SIZE - skip).min(len - done);
            self.read_sector(sector, &mut sector_buf)?;
            buf[done..done + n].copy_from_slice(&sector_buf[skip..skip + n]);
            done += n;
            pos += n as u64;
            if pos.is_multiple_of(cluster_bytes) && done < len {
                match state.next(cluster) {
                    Some(next) => cluster = next,
                    None => break,
                }
            }
        }
        Ok(done)
    }

    /// Write `data` at `offset` of the clusters `chain`.
    fn write_chain(&self, state: &State, chain: &[u32], offset: u64, data: &[u8]) -> Result<(), u8> {
        let cluster_bytes = state.params.cluster_bytes;
        let mut sector_buf = [0u8; SECTOR_SIZE];
        let mut done = 0;
        let mut pos = offset;
        while done < data.len() {
            let within = pos % cluster_bytes;
            let sector = state.params.cluster_sector(chain[(pos / cluster_bytes) as usize])
                + within / SECTOR_SIZE as u64;
            let skip = (within % SECTOR_SIZE as u64) as usize;
            let n = (SECTOR_SIZE - skip).min(data.len() - done);
            if n < SECTOR_SIZE {
                self.read_sector(sector, &mut sector_buf)?;
            }
            sector_buf[skip..skip + n].copy_from_slice(&data[done..done + n]);
            self.write_sector(sector, &sector_buf)?;
            done += n;
            pos += n as u64;
        }
        Ok(())
    }

    /// Write `data` at `offset` of the file whose entry is at `at`,
    /// growing it as needed. Returns the bytes written: fewer when the disk
    /// fills up. Writing past the end fills the gap with zeros.
    pub fn write(&self, at: EntryRef, offset: u64, data: &[u8]) -> Result<usize, u8> {
        if data.is_empty() {
            return Ok(0);
        }
        let mut state = self.state();
        let buf = self.raw_entry(at)?;
        let mut entry = state.params.entry(&buf[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE], at);
        let old_size = entry.size as u64;
        let end = (offset + data.len() as u64).min(u32::MAX as u64);
        let cluster_bytes = state.params.cluster_bytes;

        let mut chain = if entry.cluster == 0 { Vec::new() } else { state.chain(entry.cluster) };
        let needed = end.div_ceil(cluster_bytes) as usize;
        while chain.len() < needed {
            let Some(cluster) = state.allocate() else { break };
            match chain.last() {
                Some(&last) => state.set(last, cluster),
                None => entry.cluster = cluster,
            }
            chain.push(cluster);
        }
        let end = end.min(chain.len() as u64 * cluster_bytes);
        let written = end.saturating_sub(offset) as usize;
        let result = (|| {
            if offset > old_size && written > 0 {
                let gap = vec![0u8; (offset - old_size) as usize];
                self.write_chain(&state, &chain, old_size, &gap)?;
            }
            self.write_chain(&state, &chain, offset, &data[..written])?;
            let size = if written > 0 { old_size.max(end) } else { old_size } as u32;
            let params = state.params;
            self.update_entry(at, |raw| params.set_written(raw, entry.cluster, size))
        })();
        let finished = self.finish(&mut state);
        result.and(finished).map(|()| written)
    }

    /// Cut the file whose entry is at `at` to `size` bytes, freeing the
    /// clusters past the new end. A `size` at or past the end leaves the
    /// file as it is.
    pub fn truncate(&self, at: EntryRef, size: u64) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let buf = self.raw_entry(at)?;
            let entry = state.params.entry(&buf[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE], at);
            if size >= entry.size as u64 {
                return Ok(());
            }
            let chain = if entry.cluster == 0 { Vec::new() } else { state.chain(entry.cluster) };
            let keep = size.div_ceil(state.params.cluster_bytes) as usize;
            let mut cluster = entry.cluster;
            if keep < chain.len() {
                for &c in &chain[keep..] {
                    state.set(c, 0);
                }
                match keep.checked_sub(1) {
                    Some(last) => {
                        let end = state.end_of_chain();
                        state.set(chain[last], end);
                    }
                    None => cluster = 0,
                }
            }
            let params = state.params;
            self.update_entry(at, |raw| params.set_written(raw, cluster, size as u32))
        })();
        let finished = self.finish(&mut state);
        result.and(finished)
    }

    /// Put a file with the contents `data`, dated `time` and `date`, at
    /// `path`, making the directories on its way and replacing a file that
    /// is there. 27h (disk full) if it doesn't fit, which leaves no file.
    pub fn put_file(&self, path: &[&str], data: &[u8], time: u16, date: u16) -> Result<(), u8> {
        let (_, dirs) = path.split_last().ok_or(ACCESS_DENIED)?;
        for depth in 1..=dirs.len() {
            match self.find(&dirs[..depth]) {
                Ok(entry) if entry.is_dir() => {}
                Ok(_) => return Err(ACCESS_DENIED),
                Err(_) => self.mkdir(&dirs[..depth])?,
            }
        }
        match self.find(path) {
            Ok(entry) if entry.is_dir() => return Err(ACCESS_DENIED),
            Ok(_) => self.remove(path)?,
            Err(_) => {}
        }
        let at = self.create(path, 0)?.at.ok_or(ACCESS_DENIED)?;
        if self.write(at, 0, data)? < data.len() {
            let _ = self.remove(path);
            return Err(DISK_FULL);
        }
        self.set_time(at, time, date)
    }

    /// `put_file` for a long-name call, as Windows 9x's CopyFileA writes
    /// a file: the components of `path` may be long names (`find_long`),
    /// and the directories and the file it makes get the long name
    /// entries their names need (`mkdir_long`, `create_long`). A file that
    /// is there keeps its entry, and with it its names and attributes; 05h
    /// if it is read-only. 27h if the data doesn't fit, which leaves no
    /// file.
    pub fn put_file_long(
        &self,
        path: &[&str],
        data: &[u8],
        time: u16,
        date: u16,
    ) -> Result<(), u8> {
        let (leaf, dirs) = path.split_last().ok_or(ACCESS_DENIED)?;
        // The DOS names of the directories on the way.
        let mut dir: Vec<String> = Vec::new();
        let with = |dir: &[String], name: &str| -> Vec<String> {
            dir.iter().cloned().chain([name.to_string()]).collect()
        };
        for name in dirs {
            let next = with(&dir, name);
            let found = match self.find_long(&as_strs(&next)) {
                Ok(entry) if entry.is_dir() => entry,
                Ok(_) => return Err(ACCESS_DENIED),
                Err(_) => self.mkdir_long(&as_strs(&dir), name)?,
            };
            dir.push(found.name);
        }
        let entry = match self.find_long(&as_strs(&with(&dir, leaf))) {
            Ok(entry) if entry.is_dir() || entry.attr & ATTR_READ_ONLY != 0 => {
                return Err(ACCESS_DENIED);
            }
            Ok(entry) => {
                self.truncate(entry.at.ok_or(ACCESS_DENIED)?, 0)?;
                entry
            }
            Err(_) => self.create_long(&as_strs(&dir), leaf, 0)?,
        };
        let at = entry.at.ok_or(ACCESS_DENIED)?;
        if self.write(at, 0, data)? < data.len() {
            let _ = self.remove(&as_strs(&with(&dir, &entry.name)));
            return Err(DISK_FULL);
        }
        self.set_time(at, time, date)
    }

    /// `put_file` with long names: `path` is in DOS names, which the
    /// caller chose, and `long` has the long name of each of its
    /// components. The file and the directories on its way keep the DOS
    /// names `path` gives them, and have long name entries for their
    /// long names where these differ from them (`NewName::given`).
    ///
    /// A file that is there is replaced, its old long name entries with
    /// it. Another file beside it that has its long name gives it up and
    /// keeps its DOS name: a newer copy can move a long name to another
    /// DOS name ("Readme first.txt" from README~1.TXT to README~2.TXT when
    /// a "Readme again.txt" comes before it), and the copy's names are the
    /// ones that hold. A directory that is there keeps its entry and its
    /// long name; one without a long name gets the one `long` gives, so a
    /// copy doesn't rename a directory such as Program Files that only
    /// shares a DOS name with the copy's. A name that a directory or
    /// another entry's DOS name has already isn't given again. Long name
    /// entries take a new cluster for their directory only while the disk
    /// has room for it and the file's data. 03h if `long` hasn't one name
    /// for each component of `path`.
    pub fn put_file_as(
        &self,
        path: &[&str],
        long: &[&str],
        data: &[u8],
        time: u16,
        date: u16,
    ) -> Result<(), u8> {
        if long.len() != path.len() {
            return Err(PATH_NOT_FOUND);
        }
        let (_, dirs) = path.split_last().ok_or(ACCESS_DENIED)?;
        for depth in 1..=dirs.len() {
            let dir = &dirs[..depth];
            match self.find(dir) {
                Ok(entry) if entry.is_dir() => self.name_dir(dir, long[depth - 1])?,
                Ok(_) => return Err(ACCESS_DENIED),
                Err(_) => self.mkdir_as(dir, long[depth - 1])?,
            }
        }
        match self.find(path) {
            Ok(entry) if entry.is_dir() => return Err(ACCESS_DENIED),
            Ok(_) => self.remove(path)?,
            Err(_) => {}
        }
        let at = self.create_as(path, long[path.len() - 1], data.len() as u64)?;
        if self.write(at, 0, data)? < data.len() {
            let _ = self.remove(path);
            return Err(DISK_FULL);
        }
        self.set_time(at, time, date)
    }

    /// The slots for a new entry named `name` in `dir`, whose data will
    /// take `data` bytes. The long name entries go in free slots in a row
    /// that the directory has, or in a cluster it grows by while the disk
    /// has that cluster and room for the data besides. Otherwise the
    /// entry goes in one slot without them, as `create` puts it, so what
    /// fits without long names still fits.
    fn new_run(
        &self,
        state: &mut State,
        dir: &Entry,
        name: &mut NewName,
        data: u64,
    ) -> Result<Vec<EntryRef>, u8> {
        if !name.needs_long {
            return self.free_run(state, dir, 1, &[]);
        }
        if let Some(run) = self.run_in(state, dir, name.slots(), &[])? {
            return Ok(run);
        }
        let bytes = state.params.cluster_bytes;
        let growth = (name.slots() as u64 * ENTRY_SIZE as u64).div_ceil(bytes);
        let room = growth + data.div_ceil(bytes) <= u64::from(state.free_clusters());
        if room && let Ok(run) = self.free_run(state, dir, name.slots(), &[]) {
            return Ok(run);
        }
        name.needs_long = false;
        self.free_run(state, dir, 1, &[])
    }

    /// The names a new entry `short` gets in `dir` with the long name
    /// `long` (`NewName::given`), or its DOS name alone. Files there that
    /// have `long` as their long name lose it first (`put_file_as`).
    fn given_name(
        &self,
        state: &State,
        dir: &Entry,
        short: [u8; 11],
        long: &str,
    ) -> Result<NewName, u8> {
        let wanted = long.trim_end_matches(['.', ' ']);
        for entry in self.list_in(state, dir)? {
            let holds = entry
                .long_name
                .as_deref()
                .is_some_and(|l| same_long(l, wanted));
            if holds && !entry.is_dir() && !entry.name.eq_ignore_ascii_case(wanted) {
                let at = entry.at.ok_or(ACCESS_DENIED)?;
                for slot in self.entry_slots(state, dir, at)? {
                    if slot != at {
                        self.update_entry(slot, |raw| raw[0] = DELETED)?;
                    }
                }
            }
        }
        let names = self.list_in(state, dir)?;
        Ok(
            NewName::given(&names, short, long).unwrap_or_else(|| NewName {
                long: display_name(&short),
                units: Vec::new(),
                short,
                needs_long: false,
            }),
        )
    }

    /// Create the empty file at the DOS path `path`, which must not
    /// exist, with long name entries for `long` (`put_file_as`), for
    /// `data` bytes. Returns where its entry is.
    fn create_as(&self, path: &[&str], long: &str, data: u64) -> Result<EntryRef, u8> {
        let mut state = self.state();
        let result = (|| {
            let (dir, short) = self.new_place(&state, path)?;
            let mut name = self.given_name(&state, &dir, short, long)?;
            let run = self.new_run(&mut state, &dir, &mut name, data)?;
            let raw = Self::new_entry(&short, ATTR_ARCHIVE, 0);
            self.write_named(&state, &run, &name, raw)?
                .at
                .ok_or(ACCESS_DENIED)
        })();
        let finished = self.finish(&mut state);
        let at = result?;
        finished.map(|()| at)
    }

    /// Create the directory at the DOS path `path` with long name entries
    /// for `long` (`put_file_as`).
    fn mkdir_as(&self, path: &[&str], long: &str) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (parent, short) = self.new_place(&state, path)?;
            let mut name = self.given_name(&state, &parent, short, long)?;
            let cluster = state.allocate().ok_or(ACCESS_DENIED)?;
            let run = match self.new_run(&mut state, &parent, &mut name, 0) {
                Ok(run) => run,
                Err(e) => {
                    state.set(cluster, 0);
                    return Err(e);
                }
            };
            let first = self.zero_cluster(&state, cluster)?;
            let mut dots = [0u8; SECTOR_SIZE];
            // ".." of a directory in the root is 0, FAT32's too.
            dots[..ENTRY_SIZE]
                .copy_from_slice(&Self::new_entry(b".          ", ATTR_DIRECTORY, cluster));
            dots[ENTRY_SIZE..2 * ENTRY_SIZE].copy_from_slice(&Self::new_entry(
                b"..         ",
                ATTR_DIRECTORY,
                parent.cluster,
            ));
            self.write_sector(first, &dots)?;
            let raw = Self::new_entry(&short, ATTR_DIRECTORY, cluster);
            self.write_named(&state, &run, &name, raw).map(|_| ())
        })();
        self.finish(&mut state).and(result)
    }

    /// Give the directory at the DOS path `path` the long name `long`
    /// (`NewName::given`) if it has none. A directory with a long name
    /// keeps it, and one whose long name another entry beside it has, or
    /// Windows doesn't allow, keeps its DOS name alone. The entry stays
    /// in its slot when the long name entries fit in front of it, as
    /// `rename_long` keeps it, or else moves to free slots in a row; the
    /// directory doesn't grow for them.
    fn name_dir(&self, path: &[&str], long: &str) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (_, parent) = path.split_last().ok_or(ACCESS_DENIED)?;
            let dir = self.dir_in(&state, parent)?;
            let at = self.find_in(&state, path)?.at.ok_or(ACCESS_DENIED)?;
            // `find_in` gives no long names; `list_in` does.
            let (own, names): (Vec<Entry>, Vec<Entry>) = self
                .list_in(&state, &dir)?
                .into_iter()
                .partition(|e| e.at == Some(at));
            let entry = own.into_iter().next().ok_or(ACCESS_DENIED)?;
            if entry.long_name.is_some() {
                return Ok(());
            }
            let short = short_name(&entry.name).ok_or(ACCESS_DENIED)?;
            let Some(name) = NewName::given(&names, short, long) else {
                return Ok(());
            };
            if !name.needs_long {
                return Ok(());
            }
            let old = self.entry_slots(&state, &dir, at)?;
            let raw: [u8; ENTRY_SIZE] = self.raw_entry(at)?
                [at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE]
                .try_into()
                .unwrap();
            let run = match self.run_ending_at(&state, &dir, at, name.slots(), &old)? {
                Some(run) => run,
                None => match self.run_in(&state, &dir, name.slots(), &old)? {
                    Some(run) => run,
                    None => return Ok(()),
                },
            };
            self.write_named(&state, &run, &name, raw)?;
            for &slot in old.iter().filter(|slot| !run.contains(slot)) {
                self.update_entry(slot, |raw| raw[0] = DELETED)?;
            }
            Ok(())
        })();
        self.finish(&mut state).and(result)
    }

    /// Set the time and date of the entry at `at`.
    pub fn set_time(&self, at: EntryRef, time: u16, date: u16) -> Result<(), u8> {
        let mut state = self.state();
        let result = self.update_entry(at, |raw| {
            raw[22..24].copy_from_slice(&time.to_le_bytes());
            raw[24..26].copy_from_slice(&date.to_le_bytes());
        });
        self.finish(&mut state).and(result)
    }

    /// Bytes 13 to 19 of the entry at `at`: the hundredths of the second
    /// it was made in (0 to 199, in units of 10 ms), the time and date it
    /// was made, and the date it was last opened, as Windows 95 keeps them
    /// (INT 21h AX=5704h to 5707h).
    pub fn stamps(&self, at: EntryRef) -> Result<[u8; 7], u8> {
        let buf = self.raw_entry(at)?;
        let raw = &buf[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE];
        if raw[0] == 0 || raw[0] == DELETED {
            return Err(FILE_NOT_FOUND);
        }
        Ok(raw[13..20].try_into().expect("7 bytes"))
    }

    /// Change bytes 13 to 19 of the entry at `at` (`stamps`).
    pub fn set_stamps(&self, at: EntryRef, change: impl FnOnce(&mut [u8; 7])) -> Result<(), u8> {
        let mut state = self.state();
        let result = self.update_entry(at, |raw| {
            let stamps: &mut [u8; 7] = (&mut raw[13..20]).try_into().expect("7 bytes");
            change(stamps);
        });
        self.finish(&mut state).and(result)
    }

    /// A free entry slot in `dir`, growing a subdirectory (or FAT32's root
    /// directory) by a cluster when it's full. A FAT12 or FAT16 root
    /// directory can't grow: 05h.
    fn free_slot(&self, state: &mut State, dir: &Entry) -> Result<EntryRef, u8> {
        let mut buf = [0u8; SECTOR_SIZE];
        let sectors = self.dir_sectors(state, dir);
        for &sector in &sectors {
            self.read_sector(sector, &mut buf)?;
            if let Some(index) = (0..ENTRIES_PER_SECTOR).find(|i| matches!(buf[i * ENTRY_SIZE], 0 | DELETED)) {
                return Ok(EntryRef { sector, index });
            }
        }
        if dir.cluster == 0 && !state.params.fat32() {
            return Err(ACCESS_DENIED);
        }
        let last = *state.chain(state.dir_cluster(dir)).last().ok_or(ACCESS_DENIED)?;
        let cluster = state.allocate().ok_or(ACCESS_DENIED)?;
        state.set(last, cluster);
        let first = self.zero_cluster(state, cluster)?;
        Ok(EntryRef { sector: first, index: 0 })
    }

    /// Fill a cluster with zeros; returns its first sector.
    fn zero_cluster(&self, state: &State, cluster: u32) -> Result<u64, u8> {
        let first = state.params.cluster_sector(cluster);
        let zeros = vec![0u8; state.params.cluster_bytes as usize];
        self.write_sector(first, &zeros)?;
        Ok(first)
    }

    /// A new directory entry.
    pub(crate) fn new_entry(name: &[u8; 11], attr: u8, cluster: u32) -> [u8; ENTRY_SIZE] {
        let (time, date) = dos_now();
        let mut raw = [0u8; ENTRY_SIZE];
        raw[..11].copy_from_slice(name);
        raw[11] = attr;
        raw[14..16].copy_from_slice(&time.to_le_bytes());
        raw[16..18].copy_from_slice(&date.to_le_bytes());
        raw[18..20].copy_from_slice(&date.to_le_bytes());
        raw[22..24].copy_from_slice(&time.to_le_bytes());
        raw[24..26].copy_from_slice(&date.to_le_bytes());
        raw[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        raw[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        raw
    }

    /// The directory a new entry at `path` goes in and the entry's name:
    /// 03h for a missing directory or a name DOS doesn't allow, 05h if the
    /// name is taken.
    fn new_place(&self, state: &State, path: &[&str]) -> Result<(Entry, [u8; 11]), u8> {
        let (leaf, parent) = path.split_last().ok_or(ACCESS_DENIED)?;
        let dir = self.dir_in(state, parent)?;
        let name = short_name(leaf).filter(|n| n[0] != b'.').ok_or(PATH_NOT_FOUND)?;
        if self.lookup(state, &dir, &name)?.is_some() {
            return Err(ACCESS_DENIED);
        }
        Ok((dir, name))
    }

    /// Create the empty file `path`, which must not exist.
    pub fn create(&self, path: &[&str], attr: u8) -> Result<Entry, u8> {
        let mut state = self.state();
        let result = (|| -> Result<Entry, u8> {
            let (dir, name) = self.new_place(&state, path)?;
            let at = self.free_slot(&mut state, &dir)?;
            let raw = Self::new_entry(&name, (attr & ATTR_CHANGEABLE) | ATTR_ARCHIVE, 0);
            self.write_raw(at, &raw)?;
            Ok(state.params.entry(&raw, at))
        })();
        let finished = self.finish(&mut state);
        let entry = result?;
        finished.map(|()| entry)
    }

    /// Delete the file at `path`.
    pub fn remove(&self, path: &[&str]) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (_, parent) = path.split_last().ok_or(FILE_NOT_FOUND)?;
            let dir = self.dir_in(&state, parent)?;
            let entry = self.find_in(&state, path)?;
            if entry.is_dir() {
                return Err(FILE_NOT_FOUND);
            }
            let at = entry.at.ok_or(FILE_NOT_FOUND)?;
            state.free_chain(entry.cluster);
            self.delete_entry(&state, &dir, at)
        })();
        self.finish(&mut state).and(result)
    }

    /// Rename or move the file at `from` to `to`. Directories can only be
    /// renamed in place, as in DOS.
    pub fn rename(&self, from: &[&str], to: &[&str]) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (_, from_parent) = from.split_last().ok_or(FILE_NOT_FOUND)?;
            let from_dir = self.dir_in(&state, from_parent)?;
            let entry = self.find_in(&state, from)?;
            let at = entry.at.ok_or(ACCESS_DENIED)?;
            let (to_dir, name) = self.new_place(&state, to)?;
            let mut raw: [u8; ENTRY_SIZE] =
                self.raw_entry(at)?[at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE].try_into().unwrap();
            raw[..11].copy_from_slice(&name);
            if to_dir.cluster == from_dir.cluster {
                // The long name, if any, is the old one.
                self.delete_entry(&state, &from_dir, at)?;
                return self.write_raw(at, &raw);
            }
            if entry.is_dir() {
                return Err(ACCESS_DENIED);
            }
            let slot = self.free_slot(&mut state, &to_dir)?;
            self.write_raw(slot, &raw)?;
            self.delete_entry(&state, &from_dir, at)
        })();
        self.finish(&mut state).and(result)
    }

    /// Rename or move the file or directory at `from` to the name `long`
    /// in the directory at `to_dir`, as Windows 9x's long-name calls do:
    /// both paths may have long names (`find_long`). The entry gets the
    /// DOS name and long name entries `long` needs, as `create_long`
    /// makes them, and its old long name entries are deleted; its
    /// clusters, size, dates and attributes stay. `long` may be the
    /// entry's own name in another case. A directory may move to another
    /// directory, but not into itself (05h). Returns the renamed entry.
    pub fn rename_long(&self, from: &[&str], to_dir: &[&str], long: &str) -> Result<Entry, u8> {
        let mut state = self.state();
        let result = (|| {
            let (_, from_parent) = from.split_last().ok_or(FILE_NOT_FOUND)?;
            let from_dir = self.dir_long_in(&state, from_parent)?;
            let entry = self.find_long_in(&state, from)?;
            let at = entry.at.ok_or(ACCESS_DENIED)?;
            let dir = self.dir_long_in(&state, to_dir)?;
            let same_dir = dir.cluster == from_dir.cluster;
            if entry.is_dir() && !same_dir {
                for depth in 0..=to_dir.len() {
                    if self.find_long_in(&state, &to_dir[..depth])?.cluster == entry.cluster {
                        return Err(ACCESS_DENIED);
                    }
                }
            }
            // The entry's own names are free for it to take again. In its
            // own directory its alias is kept by a rename that changes
            // only the case of its name, and is taken for any other, as
            // Windows 98's VFAT does: "Parent two" (PARENT~1) renamed to
            // "Parent moved" becomes PARENT~2, so a current directory
            // that named it as PARENT~1 names nothing now.
            let names: Vec<Entry> = self
                .list_in(&state, &dir)?
                .into_iter()
                .filter(|e| e.at != Some(at))
                .collect();
            let current = entry.long_name.as_deref().unwrap_or(&entry.name);
            let recased = same_long(current, long.trim_end_matches(['.', ' ']));
            let renamed = short_name(&entry.name)
                .filter(|_| same_dir)
                .map(|own| (own, recased));
            let name = NewName::new(&names, long, renamed)?;
            let old = self.entry_slots(&state, &from_dir, at)?;
            let raw: [u8; ENTRY_SIZE] = self.raw_entry(at)?
                [at.index * ENTRY_SIZE..(at.index + 1) * ENTRY_SIZE]
                .try_into()
                .unwrap();
            // The entry stays where it is when its new long name fits in
            // front of it, so open files still find it; otherwise it goes
            // to the first free slots, its own old ones counted.
            let in_place = if same_dir {
                self.run_ending_at(&state, &dir, at, name.slots(), &old)?
            } else {
                None
            };
            let run = match in_place {
                Some(run) => run,
                None => self.free_run(
                    &mut state,
                    &dir,
                    name.slots(),
                    if same_dir { &old } else { &[] },
                )?,
            };
            let renamed = self.write_named(&state, &run, &name, raw)?;
            for &slot in old.iter().filter(|slot| !run.contains(slot)) {
                self.update_entry(slot, |raw| raw[0] = DELETED)?;
            }
            if entry.is_dir() && !same_dir {
                // ".." of a directory in the root is 0, FAT32's too.
                let first = state.params.cluster_sector(entry.cluster);
                let parent = dir.cluster;
                self.update_entry(
                    EntryRef {
                        sector: first,
                        index: 1,
                    },
                    |raw| {
                        if raw[..11] == *b"..         " {
                            state.params.set_cluster(raw, parent);
                        }
                    },
                )?;
            }
            Ok(renamed)
        })();
        let finished = self.finish(&mut state);
        let entry = result?;
        finished.map(|()| entry)
    }

    /// The `count` slots of `dir` that end with the entry at `at`, if
    /// those in front of it are free or among `reused`.
    fn run_ending_at(
        &self,
        state: &State,
        dir: &Entry,
        at: EntryRef,
        count: usize,
        reused: &[EntryRef],
    ) -> Result<Option<Vec<EntryRef>>, u8> {
        let slots = self.slots(state, dir)?;
        let Some(end) = slots.iter().position(|(r, _)| *r == at) else {
            return Ok(None);
        };
        let Some(start) = (end + 1).checked_sub(count) else {
            return Ok(None);
        };
        let run = &slots[start..=end];
        let free = run
            .iter()
            .all(|(r, raw)| raw[0] == DELETED || reused.contains(r));
        Ok(free.then(|| run.iter().map(|(r, _)| *r).collect()))
    }

    /// Create the directory `path`.
    pub fn mkdir(&self, path: &[&str]) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (parent, name) = self.new_place(&state, path)?;
            let cluster = state.allocate().ok_or(ACCESS_DENIED)?;
            let slot = match self.free_slot(&mut state, &parent) {
                Ok(slot) => slot,
                Err(e) => {
                    state.set(cluster, 0);
                    return Err(e);
                }
            };
            let first = self.zero_cluster(&state, cluster)?;
            let mut dots = [0u8; SECTOR_SIZE];
            // ".." of a directory in the root is 0, FAT32's too.
            dots[..ENTRY_SIZE].copy_from_slice(&Self::new_entry(b".          ", ATTR_DIRECTORY, cluster));
            dots[ENTRY_SIZE..2 * ENTRY_SIZE]
                .copy_from_slice(&Self::new_entry(b"..         ", ATTR_DIRECTORY, parent.cluster));
            self.write_sector(first, &dots)?;
            self.write_raw(slot, &Self::new_entry(&name, ATTR_DIRECTORY, cluster))
        })();
        self.finish(&mut state).and(result)
    }

    /// Remove the empty directory `path`: 05h if it isn't empty.
    pub fn rmdir(&self, path: &[&str]) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let (_, parent) = path.split_last().ok_or(ACCESS_DENIED)?;
            let dir = self.dir_in(&state, parent)?;
            let entry = self.find_in(&state, path).map_err(|_| PATH_NOT_FOUND)?;
            let at = entry.at.filter(|_| entry.is_dir()).ok_or(PATH_NOT_FOUND)?;
            let occupied = self.slots(&state, &entry)?.iter().any(|(_, raw)| {
                raw[0] != DELETED && raw[11] != ATTR_LONG_NAME && raw[0] != b'.'
            });
            if occupied {
                return Err(ACCESS_DENIED);
            }
            state.free_chain(entry.cluster);
            self.delete_entry(&state, &dir, at)
        })();
        self.finish(&mut state).and(result)
    }

    /// Set the attributes of the file or directory at `path` that programs
    /// can change.
    pub fn set_attr(&self, path: &[&str], attr: u8) -> Result<(), u8> {
        let mut state = self.state();
        let result = (|| {
            let at = self.find_in(&state, path)?.at.ok_or(ACCESS_DENIED)?;
            self.update_entry(at, |raw| raw[11] = (raw[11] & !ATTR_CHANGEABLE) | (attr & ATTR_CHANGEABLE))
        })();
        self.finish(&mut state).and(result)
    }

    fn sector_range(&self, sector: u64, len: usize) -> Result<(), u16> {
        let count = len.div_ceil(SECTOR_SIZE) as u64;
        if sector.checked_add(count).is_none_or(|end| end > self.sectors) {
            return Err(0x0408); // sector not found
        }
        Ok(())
    }

    /// INT 25h: read sectors of the volume. Errors are INT 25h's AX.
    pub fn read_sectors(&self, sector: u64, buf: &mut [u8]) -> Result<(), u16> {
        self.sector_range(sector, buf.len())?;
        self.disk.read(self.start + sector, buf).map_err(disk_error)
    }

    /// INT 26h: write sectors of the volume.
    pub fn write_sectors(&self, sector: u64, data: &[u8]) -> Result<(), u16> {
        self.sector_range(sector, data.len())?;
        self.disk.write(self.start + sector, data).map_err(disk_error)
    }
}

/// INT 25h/26h's error code (AH = BIOS status, AL = DOS critical error)
/// for a disk image's status.
fn disk_error(status: u8) -> u16 {
    match status {
        STATUS_WRITE_PROTECTED => 0x0300,
        STATUS_SECTOR_NOT_FOUND => 0x0408,
        _ => 0x200C,
    }
}

/// The BPB of a DOS 1.x floppy, which has none: its format follows from
/// the media byte at the start of its FAT.
fn dos1_bpb(disk: &DiskImage) -> Result<Bpb, String> {
    let mut fat = [0u8; SECTOR_SIZE];
    disk.read(1, &mut fat).map_err(|_| "Can't read the FAT".to_string())?;
    let size = disk.sectors();
    let (per_cluster, root_entries, per_fat, total) = match fat[0] {
        0xFE => (1, 64, 1, 320),
        0xFC => (1, 64, 2, 360),
        0xFF => (2, 112, 1, 640),
        0xFD => (2, 112, 2, 720),
        0xF9 if size >= 2400 => (1, 224, 7, 2400),
        0xF9 => (2, 112, 3, 1440),
        0xF0 if size >= 5760 => (2, 240, 9, 5760),
        0xF0 => (1, 224, 9, 2880),
        _ => return Err("No FAT file system on the disk".to_string()),
    };
    let geometry = disk.geometry();
    Ok(Bpb {
        bytes_per_sector: SECTOR_SIZE as u16,
        sectors_per_cluster: per_cluster,
        reserved_sectors: 1,
        fats: 2,
        root_entries,
        total_sectors: total,
        media: fat[0],
        sectors_per_fat: per_fat,
        sectors_per_track: geometry.sectors as u16,
        heads: geometry.heads as u16,
        hidden_sectors: 0,
        fat32: None,
    })
}

/// Put an empty FAT file system on the `sectors` sectors of `disk` from
/// `start` on: a floppy's standard one for its size, otherwise FAT12 or
/// FAT16 by the size.
pub fn format(disk: &DiskImage, start: u64, sectors: u64, label: Option<&str>) -> Result<(), String> {
    let floppy = disk.is_floppy();
    let (per_cluster, root_entries, media) = match (floppy, sectors) {
        (true, 720) => (2u64, 112u64, 0xFDu8),
        (true, 1440) => (2, 112, 0xF9),
        (true, 2400) => (1, 224, 0xF9),
        (true, 2880) => (1, 224, 0xF0),
        (true, 5760) => (2, 240, 0xF0),
        (true, _) => (1, 224, 0xF0),
        (false, _) => {
            let mut per_cluster = 1;
            while sectors / per_cluster >= FAT16_MAX_CLUSTERS - 10 {
                per_cluster *= 2;
            }
            (per_cluster, 512, 0xF8)
        }
    };
    if per_cluster > 128 {
        return Err("The disk is too big for FAT16".to_string());
    }
    let root_sectors = root_entries * ENTRY_SIZE as u64 / SECTOR_SIZE as u64;
    let fat12 = sectors / per_cluster < FAT12_MAX_CLUSTERS;
    let mut per_fat = 1u64;
    for _ in 0..4 {
        let clusters = (sectors - 1 - root_sectors - 2 * per_fat) / per_cluster;
        let bytes = if fat12 { (clusters + 2) * 3 / 2 + 1 } else { (clusters + 2) * 2 };
        per_fat = bytes.div_ceil(SECTOR_SIZE as u64);
    }
    let geometry = disk.geometry();
    let mut boot = [0u8; SECTOR_SIZE];
    boot[..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    boot[3..11].copy_from_slice(b"RUSTDOS ");
    boot[0x0B..0x0D].copy_from_slice(&(SECTOR_SIZE as u16).to_le_bytes());
    boot[0x0D] = per_cluster as u8;
    boot[0x0E..0x10].copy_from_slice(&1u16.to_le_bytes());
    boot[0x10] = 2;
    boot[0x11..0x13].copy_from_slice(&(root_entries as u16).to_le_bytes());
    if sectors <= 0xFFFF {
        boot[0x13..0x15].copy_from_slice(&(sectors as u16).to_le_bytes());
    } else {
        boot[0x20..0x24].copy_from_slice(&(sectors as u32).to_le_bytes());
    }
    boot[0x15] = media;
    boot[0x16..0x18].copy_from_slice(&(per_fat as u16).to_le_bytes());
    boot[0x18..0x1A].copy_from_slice(&(geometry.sectors as u16).to_le_bytes());
    boot[0x1A..0x1C].copy_from_slice(&(geometry.heads as u16).to_le_bytes());
    boot[0x1C..0x20].copy_from_slice(&(start as u32).to_le_bytes());
    boot[0x24] = if floppy { 0x00 } else { 0x80 };
    boot[0x26] = 0x29;
    boot[0x27..0x2B].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    let label_bytes = label.map_or(*b"NO NAME    ", |l| {
        let mut raw = [b' '; 11];
        for (i, c) in l.bytes().take(11).enumerate() {
            raw[i] = c.to_ascii_uppercase();
        }
        raw
    });
    boot[0x2B..0x36].copy_from_slice(&label_bytes);
    boot[0x36..0x3E].copy_from_slice(if fat12 { b"FAT12   " } else { b"FAT16   " });
    boot[510] = 0x55;
    boot[511] = 0xAA;

    let error = |_| "Can't write the disk".to_string();
    disk.write(start, &boot).map_err(error)?;
    let zeros = vec![0u8; ((2 * per_fat + root_sectors) as usize) * SECTOR_SIZE];
    disk.write(start + 1, &zeros).map_err(error)?;
    let head: &[u8] = if fat12 { &[media, 0xFF, 0xFF] } else { &[media, 0xFF, 0xFF, 0xFF] };
    let mut first = [0u8; SECTOR_SIZE];
    first[..head.len()].copy_from_slice(head);
    for copy in 0..2 {
        disk.write(start + 1 + copy * per_fat, &first).map_err(error)?;
    }
    if label.is_some() {
        let mut root = [0u8; SECTOR_SIZE];
        root[..ENTRY_SIZE].copy_from_slice(&FatVolume::new_entry(&label_bytes, ATTR_VOLUME, 0));
        disk.write(start + 1 + 2 * per_fat, &root).map_err(error)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    fn image(name: &str, bytes: usize) -> PathBuf {
        let dir = crate::test_dir::path("fat");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; bytes]).unwrap();
        path
    }

    fn floppy(name: &str) -> FatVolume {
        let disk = Rc::new(DiskImage::open(&image(name, 1_474_560), true, None, false).unwrap());
        format(&disk, 0, 2880, Some("Disk one")).unwrap();
        FatVolume::open(disk, 0, 2880).unwrap()
    }

    fn contents(volume: &FatVolume, path: &[&str]) -> Vec<u8> {
        let entry = volume.find(path).unwrap();
        let mut buf = vec![0u8; entry.size as usize + 10];
        let n = volume.read(&entry, 0, &mut buf).unwrap();
        buf.truncate(n);
        buf
    }

    #[test]
    fn names() {
        assert_eq!(&short_name("readme.txt").unwrap(), b"README  TXT");
        assert_eq!(&short_name("LONGFILENAME.TEXT").unwrap(), b"LONGFILETEX");
        assert_eq!(&short_name("FOO.").unwrap(), b"FOO        ");
        assert_eq!(short_name("A.B.C"), None);
        assert_eq!(short_name("BAD*.TXT"), None);
        assert_eq!(short_name(".TXT"), None);
        assert_eq!(display_name(b"README  TXT"), "README.TXT");
        assert_eq!(display_name(b"DIR        "), "DIR");
        assert_eq!(display_name(b"\x05BC     DAT"), "\u{E5}BC.DAT");
    }

    #[test]
    fn long_names() {
        let volume = floppy("long.img");
        let names = [
            "A long file name.txt",
            "A long file name.doc",
            "A longer file name.txt",
            "readme.txt",
            "ÜBER alles",
            &"x".repeat(255),
            "exactly 26 characters.abc",
        ];
        for name in names {
            let entry = volume.create_long(&[], name, 0).unwrap();
            volume.write(entry.at.unwrap(), 0, name.as_bytes()).unwrap();
        }
        assert_eq!(volume.create_long(&[], "a LONG file name.TXT", 0), Err(ACCESS_DENIED));
        assert_eq!(volume.create_long(&[], "bad:name", 0), Err(PATH_NOT_FOUND));
        let dir = volume.mkdir_long(&[], "My Saved Games").unwrap();
        assert_eq!(dir.name, "MYSAVE~1");
        let inner = volume.create_long(&["MYSAVE~1"], "Slot one.sav", 0).unwrap();
        assert_eq!(inner.name, "SLOTON~1.SAV");
        let plain = volume.create_long(&[], "PLAIN.TXT", 0).unwrap();
        assert_eq!(plain.long_name, None);

        let listed: Vec<(String, Option<String>)> =
            volume.list(&[]).unwrap().into_iter().map(|e| (e.name, e.long_name)).collect();
        let long = |s: &str| Some(s.to_string());
        assert_eq!(listed[0], ("ALONGF~1.TXT".to_string(), long("A long file name.txt")));
        assert_eq!(listed[1], ("ALONGF~1.DOC".to_string(), long("A long file name.doc")));
        assert_eq!(listed[2], ("ALONGE~1.TXT".to_string(), long("A longer file name.txt")));
        assert_eq!(listed[3], ("README.TXT".to_string(), long("readme.txt")));
        assert_eq!(listed[4], ("_BERAL~1".to_string(), long("ÜBER alles")));
        assert_eq!(listed[5].1.as_deref(), Some("x".repeat(255).as_str()));
        assert_eq!(listed[6].1.as_deref(), Some("exactly 26 characters.abc"));
        assert_eq!(listed[8], ("PLAIN.TXT".to_string(), None));
        assert_eq!(contents(&volume, &["ALONGE~1.TXT"]), b"A longer file name.txt");
        let inside = volume.list(&["MYSAVE~1"]).unwrap();
        assert_eq!(inside[2].long_name.as_deref(), Some("Slot one.sav"));

        // Deleting takes the long name along; a DOS rename leaves none.
        volume.remove(&["ALONGF~1.TXT"]).unwrap();
        volume.rename(&["ALONGF~1.DOC"], &["SHORT.DOC"]).unwrap();
        let listed = volume.list(&[]).unwrap();
        assert!(listed.iter().all(|e| e.long_name.as_deref() != Some("A long file name.txt")));
        assert_eq!(listed.iter().find(|e| e.name == "SHORT.DOC").unwrap().long_name, None);
        // A long name whose checksum isn't its entry's is none.
        let mut chain = [[0u8; ENTRY_SIZE]];
        chain[0][0] = 0x41;
        chain[0][11] = ATTR_LONG_NAME;
        assert_eq!(long_name(&chain, b"README  TXT"), None);
        chain[0][13] = checksum(b"README  TXT");
        assert_eq!(long_name(&chain, b"README  TXT").as_deref(), Some(""));
    }

    #[test]
    fn a_full_root_directory_takes_no_more_long_names() {
        let volume = floppy("full_root.img");
        let mut made = 0;
        while volume.create_long(&[], &format!("A rather long name number {}", made), 0).is_ok() {
            made += 1;
        }
        // 224 slots: the label's, and four for each (three long name
        // entries).
        assert_eq!(made, 223 / 4);
        assert_eq!(volume.create_long(&[], "one more long name that has no room", 0), Err(ACCESS_DENIED));
    }

    #[test]
    fn a_new_floppy() {
        let volume = floppy("new.img");
        let layout = volume.layout();
        assert_eq!((layout.sectors_per_cluster, layout.root_entries, layout.sectors_per_fat), (1, 224, 9));
        assert_eq!((layout.total_sectors(), layout.media, layout.clusters), (2880, 0xF0, 2847));
        assert_eq!(volume.free_clusters(), 2847);
        assert_eq!(volume.label().as_deref(), Some("DISK ONE"));
        assert_eq!(volume.list(&[]).unwrap(), vec![]);
        assert_eq!(volume.find(&["NOPE"]), Err(FILE_NOT_FOUND));
        assert_eq!(volume.find(&["NOPE", "X"]), Err(PATH_NOT_FOUND));
    }

    #[test]
    fn files_grow_across_clusters() {
        let volume = floppy("grow.img");
        let entry = volume.create(&["data.bin"], 0).unwrap();
        let at = entry.at.unwrap();
        let data: Vec<u8> = (0..5000u32).map(|i| (i * 7) as u8).collect();
        assert_eq!(volume.write(at, 0, &data[..700]), Ok(700));
        assert_eq!(volume.write(at, 700, &data[700..]), Ok(4300));
        assert_eq!(contents(&volume, &["DATA.BIN"]), data);
        assert_eq!(volume.free_clusters(), 2847 - 10);

        // Overwrite in the middle, across a sector boundary.
        assert_eq!(volume.write(at, 510, &[0xAA; 4]), Ok(4));
        let back = contents(&volume, &["data.bin"]);
        assert_eq!(&back[508..516], &[data[508], data[509], 0xAA, 0xAA, 0xAA, 0xAA, data[514], data[515]]);

        // Writing past the end fills the gap with zeros.
        assert_eq!(volume.write(at, 6000, b"END"), Ok(3));
        let back = contents(&volume, &["DATA.BIN"]);
        assert_eq!(back.len(), 6003);
        assert!(back[5000..6000].iter().all(|&b| b == 0));
        assert_eq!(&back[6000..], b"END");

        let reloaded = volume.reload(at).unwrap();
        assert_eq!(reloaded.size, 6003);
        assert_ne!(reloaded.attr & ATTR_ARCHIVE, 0);
    }

    #[test]
    fn both_fats_stay_the_same() {
        let volume = floppy("fats.img");
        let entry = volume.create(&["A"], 0).unwrap();
        volume.write(entry.at.unwrap(), 0, &vec![1u8; 20_000]).unwrap();
        let mut fat1 = vec![0u8; 9 * 512];
        let mut fat2 = vec![0u8; 9 * 512];
        volume.disk().read(1, &mut fat1).unwrap();
        volume.disk().read(10, &mut fat2).unwrap();
        assert_eq!(fat1, fat2);
        // FAT12: cluster 2 -> 3 -> ..., 40 clusters of 512 bytes, the
        // chain ending at 41.
        assert_eq!(&fat1[..6], &[0xF0, 0xFF, 0xFF, 0x03, 0x40, 0x00]);
    }

    #[test]
    fn a_full_disk_takes_what_fits() {
        let volume = floppy("full.img");
        let entry = volume.create(&["BIG"], 0).unwrap();
        let big = vec![0x55u8; 1_500_000];
        let written = volume.write(entry.at.unwrap(), 0, &big).unwrap();
        assert_eq!(written, 2847 * 512);
        assert_eq!(volume.free_clusters(), 0);
        let more = volume.create(&["MORE"], 0).unwrap();
        assert_eq!(volume.write(more.at.unwrap(), 0, b"x"), Ok(0));
    }

    #[test]
    fn directories() {
        let volume = floppy("dirs.img");
        volume.mkdir(&["GAMES"]).unwrap();
        volume.mkdir(&["GAMES", "DOOM"]).unwrap();
        assert_eq!(volume.mkdir(&["GAMES"]), Err(ACCESS_DENIED));
        assert_eq!(volume.mkdir(&["NONE", "X"]), Err(PATH_NOT_FOUND));
        let doom = volume.create(&["GAMES", "DOOM", "DOOM.EXE"], 0).unwrap();
        volume.write(doom.at.unwrap(), 0, b"MZ").unwrap();

        let names: Vec<String> = volume.list(&["GAMES"]).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, [".", "..", "DOOM"]);
        assert!(volume.find(&["games", "doom"]).unwrap().is_dir());
        assert_eq!(contents(&volume, &["GAMES", "DOOM", "DOOM.EXE"]), b"MZ");
        assert_eq!(volume.list(&["GAMES", "DOOM", "DOOM.EXE"]), Err(PATH_NOT_FOUND));

        // A directory fills its cluster and grows.
        for i in 0..40 {
            volume.create(&["GAMES", &format!("F{}", i)], 0).unwrap();
        }
        assert_eq!(volume.list(&["GAMES"]).unwrap().len(), 43);

        assert_eq!(volume.rmdir(&["GAMES", "DOOM"]), Err(ACCESS_DENIED));
        volume.remove(&["GAMES", "DOOM", "DOOM.EXE"]).unwrap();
        volume.rmdir(&["GAMES", "DOOM"]).unwrap();
        assert_eq!(volume.find(&["GAMES", "DOOM"]), Err(FILE_NOT_FOUND));
    }

    #[test]
    fn the_root_directory_fills_up() {
        let volume = floppy("root.img");
        // 224 entries, one of them the label.
        for i in 0..223 {
            volume.create(&[&format!("F{}", i)], 0).unwrap();
        }
        assert_eq!(volume.create(&["LAST"], 0), Err(ACCESS_DENIED));
        volume.remove(&["F5"]).unwrap();
        volume.create(&["LAST"], 0).unwrap();
    }

    #[test]
    fn rename_delete_and_attributes() {
        let volume = floppy("rename.img");
        volume.mkdir(&["SUB"]).unwrap();
        let file = volume.create(&["OLD.TXT"], 0).unwrap();
        let free = volume.free_clusters();
        volume.write(file.at.unwrap(), 0, b"hello").unwrap();

        volume.rename(&["OLD.TXT"], &["NEW.TXT"]).unwrap();
        assert_eq!(volume.find(&["OLD.TXT"]), Err(FILE_NOT_FOUND));
        volume.rename(&["NEW.TXT"], &["SUB", "MOVED.TXT"]).unwrap();
        assert_eq!(contents(&volume, &["SUB", "MOVED.TXT"]), b"hello");
        assert_eq!(volume.find(&["NEW.TXT"]), Err(FILE_NOT_FOUND));
        let other = volume.create(&["OTHER"], 0).unwrap();
        assert_eq!(volume.rename(&["OTHER"], &["SUB", "MOVED.TXT"]), Err(ACCESS_DENIED));
        assert_eq!(volume.rename(&["SUB"], &["X", "SUB"]), Err(PATH_NOT_FOUND));
        volume.rename(&["SUB"], &["DIR"]).unwrap();
        assert!(volume.find(&["DIR", "MOVED.TXT"]).is_ok());

        volume.set_attr(&["DIR", "MOVED.TXT"], ATTR_READ_ONLY | ATTR_HIDDEN | ATTR_DIRECTORY).unwrap();
        assert_eq!(volume.find(&["DIR", "MOVED.TXT"]).unwrap().attr, ATTR_READ_ONLY | ATTR_HIDDEN);

        volume.set_time(other.at.unwrap(), 0x1234, 0x5678).unwrap();
        let other = volume.find(&["OTHER"]).unwrap();
        assert_eq!((other.time, other.date), (0x1234, 0x5678));

        volume.remove(&["DIR", "MOVED.TXT"]).unwrap();
        assert_eq!(volume.free_clusters(), free);
        assert_eq!(volume.remove(&["DIR"]), Err(FILE_NOT_FOUND));
    }

    #[test]
    fn deleting_removes_long_names() {
        let volume = floppy("lfn.img");
        let at = volume.create(&["LONGNA~1.TXT"], 0).unwrap().at.unwrap();
        // Put a long name entry in front of it by hand.
        let root = at.sector;
        let mut buf = [0u8; SECTOR_SIZE];
        volume.disk().read(root, &mut buf).unwrap();
        buf.copy_within(ENTRY_SIZE..2 * ENTRY_SIZE, 2 * ENTRY_SIZE);
        buf[ENTRY_SIZE..2 * ENTRY_SIZE].fill(0x20);
        buf[ENTRY_SIZE] = 0x41;
        buf[ENTRY_SIZE + 11] = ATTR_LONG_NAME;
        volume.disk().write(root, &buf).unwrap();

        assert_eq!(volume.list(&[]).unwrap().len(), 1);
        volume.remove(&["LONGNA~1.TXT"]).unwrap();
        volume.disk().read(root, &mut buf).unwrap();
        assert_eq!((buf[ENTRY_SIZE], buf[2 * ENTRY_SIZE]), (DELETED, DELETED));
    }

    /// The root directory's files as a reader other than this module sees
    /// them: (DOS name, long name), the long name entries checked against
    /// the FAT specification (fatgen103): the last part first with 40h in
    /// its order byte, numbered down to 1, each with the checksum of the
    /// entry's DOS name, the name ended by a 0000h and padded with FFFFh.
    /// Panics at long name entries that belong to no entry.
    pub(crate) fn root_by_spec(volume: &FatVolume) -> Vec<(String, Option<String>)> {
        let layout = volume.layout();
        let start = volume.start()
            + layout.reserved_sectors as u64
            + layout.fats as u64 * layout.sectors_per_fat as u64;
        let mut root = vec![0u8; layout.root_entries as usize * 32];
        for (i, sector) in root.chunks_mut(512).enumerate() {
            volume.disk().read(start + i as u64, sector).unwrap();
        }
        entries_by_spec(&root)
    }

    /// `root_by_spec` for the first cluster of the FAT12 or FAT16
    /// subdirectory that starts at `cluster`, "." and ".." included.
    pub(crate) fn dir_by_spec(volume: &FatVolume, cluster: u32) -> Vec<(String, Option<String>)> {
        let layout = volume.layout();
        let root = volume.start()
            + layout.reserved_sectors as u64
            + layout.fats as u64 * layout.sectors_per_fat as u64;
        let spc = layout.sectors_per_cluster as u64;
        let first =
            root + (layout.root_entries as u64 * 32).div_ceil(512) + (cluster as u64 - 2) * spc;
        let mut dir = vec![0u8; spc as usize * 512];
        for (i, sector) in dir.chunks_mut(512).enumerate() {
            volume.disk().read(first + i as u64, sector).unwrap();
        }
        entries_by_spec(&dir)
    }

    /// The (DOS name, long name) of the entries of the directory `dir`, as
    /// `root_by_spec` reads them.
    fn entries_by_spec(dir: &[u8]) -> Vec<(String, Option<String>)> {
        let mut found = Vec::new();
        let mut pending: Vec<&[u8]> = Vec::new();
        for raw in dir.chunks(32) {
            match raw[0] {
                0 => break,
                0xE5 => {
                    assert!(
                        pending.is_empty(),
                        "long name entries in front of a deleted entry"
                    );
                    continue;
                }
                _ => {}
            }
            if raw[11] == 0x0F {
                pending.push(raw);
                continue;
            }
            let mut sum = 0u8;
            for &b in &raw[..11] {
                sum = ((sum & 1) << 7).wrapping_add(sum >> 1).wrapping_add(b);
            }
            let long = (!pending.is_empty()).then(|| {
                assert_eq!(
                    pending[0][0],
                    0x40 | pending.len() as u8,
                    "the last part first"
                );
                let mut units = Vec::new();
                for (n, lfn) in pending.iter().rev().enumerate() {
                    assert_eq!(lfn[0] & 0x3F, n as u8 + 1, "order");
                    assert_eq!(lfn[13], sum, "checksum");
                    assert_eq!((lfn[12], lfn[26], lfn[27]), (0, 0, 0));
                    for range in [1..11, 14..26, 28..32] {
                        units.extend(
                            lfn[range]
                                .chunks(2)
                                .map(|c| u16::from_le_bytes([c[0], c[1]])),
                        );
                    }
                }
                let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
                assert!(units.iter().skip(end + 1).all(|&u| u == 0xFFFF), "padding");
                String::from_utf16(&units[..end]).unwrap()
            });
            pending.clear();
            if raw[11] & ATTR_VOLUME != 0 {
                continue;
            }
            let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_string();
            let (stem, ext) = (text(&raw[..8]), text(&raw[8..11]));
            found.push((
                if ext.is_empty() {
                    stem
                } else {
                    format!("{stem}.{ext}")
                },
                long,
            ));
        }
        assert!(pending.is_empty(), "long name entries at the end");
        found
    }

    fn named_as(name: &str, long: Option<&str>) -> (String, Option<String>) {
        (name.to_string(), long.map(str::to_string))
    }

    /// A long-name rename names the entry as Windows 95's VFAT does: long
    /// name entries in front of it and a DOS name made from the long one;
    /// the old long name entries are deleted, and the file keeps its
    /// clusters and contents.
    #[test]
    fn a_long_name_rename_writes_long_name_entries() {
        let volume = floppy("rename_long.img");
        let file = volume.create(&["PLAIN.TXT"], 0).unwrap();
        volume.write(file.at.unwrap(), 0, b"contents").unwrap();
        let cluster = volume.find(&["PLAIN.TXT"]).unwrap().cluster;

        let long = "A long file name for a save.txt";
        let renamed = volume.rename_long(&["PLAIN.TXT"], &[], long).unwrap();
        assert_eq!(
            (renamed.name.as_str(), renamed.long_name.as_deref()),
            ("ALONGF~1.TXT", Some(long))
        );
        assert_eq!(volume.find(&["PLAIN.TXT"]), Err(FILE_NOT_FOUND));
        let found = volume
            .find_long(&["a LONG file name for a save.TXT"])
            .unwrap();
        assert_eq!((found.cluster, found.size), (cluster, 8));
        assert_eq!(contents(&volume, &["ALONGF~1.TXT"]), b"contents");
        assert_eq!(
            root_by_spec(&volume),
            [named_as("ALONGF~1.TXT", Some(long))]
        );
        let listed = volume.list(&[]).unwrap();
        assert_eq!(listed[0].long_name.as_deref(), Some(long));

        // Renamed again, the old long name's entries go.
        volume.rename_long(&[long], &[], "Short one.txt").unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("SHORTO~1.TXT", Some("Short one.txt"))]
        );
        // A DOS name in upper case has no long name entries.
        volume
            .rename_long(&["short ONE.txt"], &[], "NOTES.TXT")
            .unwrap();
        assert_eq!(root_by_spec(&volume), [named_as("NOTES.TXT", None)]);
        assert_eq!(contents(&volume, &["NOTES.TXT"]), b"contents");
        assert_eq!(
            volume.free_clusters(),
            floppy("rename_long_empty.img").free_clusters() - 1
        );
        // Names that can't be: 03h, and a missing file 02h.
        assert_eq!(
            volume.rename_long(&["NOTES.TXT"], &[], "bad:name"),
            Err(PATH_NOT_FOUND)
        );
        assert_eq!(
            volume.rename_long(&["Short one.txt"], &[], "x"),
            Err(FILE_NOT_FOUND)
        );
    }

    /// A long-name rename to the entry's own name in another case renames
    /// it, as on Windows 9x, where DOS's rename finds the name taken. The
    /// entry keeps its DOS name, which is free for it to take again.
    #[test]
    fn a_long_name_rename_changes_only_the_case() {
        let volume = floppy("rename_case.img");
        let file = volume.create(&["CONFIG.CFG"], 0).unwrap();
        volume.write(file.at.unwrap(), 0, b"cfg").unwrap();
        let cluster = volume.find(&["CONFIG.CFG"]).unwrap().cluster;
        assert_eq!(
            volume.rename(&["CONFIG.CFG"], &["config.cfg"]),
            Err(ACCESS_DENIED)
        );

        volume
            .rename_long(&["CONFIG.CFG"], &[], "config.cfg")
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("CONFIG.CFG", Some("config.cfg"))]
        );
        volume
            .rename_long(&["config.cfg"], &[], "Config.Cfg")
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("CONFIG.CFG", Some("Config.Cfg"))]
        );
        assert_eq!(volume.find(&["CONFIG.CFG"]).unwrap().cluster, cluster);
        assert_eq!(contents(&volume, &["CONFIG.CFG"]), b"cfg");
        // Back in upper case it keeps long name entries, as on Windows 98
        // SE (checked in 86Box): a rename of the case writes them.
        volume
            .rename_long(&["config.cfg"], &[], "CONFIG.CFG")
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("CONFIG.CFG", Some("CONFIG.CFG"))]
        );

        // A long name in another case keeps its alias.
        volume.create_long(&[], "Read Me.txt", 0).unwrap();
        volume
            .rename_long(&["read me.txt"], &[], "READ ME.TXT")
            .unwrap();
        assert_eq!(
            root_by_spec(&volume)[1],
            named_as("README~1.TXT", Some("READ ME.TXT"))
        );
        // Another entry's long name or DOS name is taken, in any case.
        assert_eq!(
            volume.rename_long(&["CONFIG.CFG"], &[], "read me.txt"),
            Err(ACCESS_DENIED)
        );
        assert_eq!(
            volume.rename_long(&["CONFIG.CFG"], &[], "readme~1.txt"),
            Err(ACCESS_DENIED)
        );
    }

    /// The DOS name a long-name rename makes takes the first numeric tail
    /// no other entry has, and a name that is 8.3 in another case none.
    #[test]
    fn a_long_name_rename_takes_the_first_free_numeric_tail() {
        let volume = floppy("rename_tail.img");
        for n in 1..=9 {
            volume
                .create_long(&[], &format!("Saved game {n}.sav"), 0)
                .unwrap();
        }
        volume.create(&["SLOT.SAV"], 0).unwrap();
        let tenth = volume
            .rename_long(&["SLOT.SAV"], &[], "Saved game 10.sav")
            .unwrap();
        assert_eq!(tenth.name, "SAVED~10.SAV");
        volume.remove(&["SAVEDG~3.SAV"]).unwrap();
        volume.create(&["SLOT.SAV"], 0).unwrap();
        let again = volume
            .rename_long(&["SLOT.SAV"], &[], "Saved game 11.sav")
            .unwrap();
        assert_eq!(again.name, "SAVEDG~3.SAV");
        volume.create(&["SLOT.SAV"], 0).unwrap();
        let fits = volume
            .rename_long(&["SLOT.SAV"], &[], "readme.txt")
            .unwrap();
        assert_eq!(
            (fits.name.as_str(), fits.long_name.as_deref()),
            ("README.TXT", Some("readme.txt"))
        );
        let listed = root_by_spec(&volume);
        assert!(listed.contains(&named_as("SAVED~10.SAV", Some("Saved game 10.sav"))));
        assert!(listed.contains(&named_as("SAVEDG~3.SAV", Some("Saved game 11.sav"))));
        assert!(listed.contains(&named_as("README.TXT", Some("readme.txt"))));
        assert_eq!(listed.len(), 11);
    }

    /// A long-name rename in an entry's own directory keeps its alias
    /// when it changes only the case of its name, and otherwise doesn't
    /// take the alias again, as Windows 98's VFAT does (checked with
    /// MoveFileA and GetShortPathNameA in Windows 98 SE in 86Box): "Parent
    /// two" (PARENT~1) renamed to "Parent moved" is PARENT~2, "Fourth
    /// file.txt" (FOURTH~1) to "Fourth files.txt" FOURTH~2 and back
    /// FOURTH~1, "Read Me.txt" to "READ ME.TXT" README~1 still. Moved to
    /// another directory, the entry may take the alias there.
    #[test]
    fn a_long_name_rename_takes_a_new_alias_unless_only_the_case_changes() {
        let volume = floppy("rename_alias.img");
        let alias = |path: &[&str]| volume.find_long(path).unwrap().name;
        volume.mkdir_long(&[], "Parent two").unwrap();
        assert_eq!(alias(&["Parent two"]), "PARENT~1");
        let moved = volume
            .rename_long(&["Parent two"], &[], "Parent moved")
            .unwrap();
        assert_eq!(moved.name, "PARENT~2");
        assert_eq!(volume.find(&["PARENT~1"]), Err(FILE_NOT_FOUND));
        volume.create_long(&[], "Fourth file.txt", 0).unwrap();
        let more = volume
            .rename_long(&["Fourth file.txt"], &[], "Fourth files.txt")
            .unwrap();
        assert_eq!(more.name, "FOURTH~2.TXT");
        let back = volume
            .rename_long(&["Fourth files.txt"], &[], "Fourth file.txt")
            .unwrap();
        assert_eq!(back.name, "FOURTH~1.TXT");
        volume.create_long(&[], "Read Me.txt", 0).unwrap();
        for name in ["READ ME.TXT", "Read me.txt"] {
            let recased = volume.rename_long(&["read me.txt"], &[], name).unwrap();
            assert_eq!(
                (recased.name.as_str(), recased.long_name.as_deref()),
                ("README~1.TXT", Some(name))
            );
        }
        volume.mkdir_long(&[], "Saves").unwrap();
        let elsewhere = volume
            .rename_long(&["Read me.txt"], &["Saves"], "Read me now.txt")
            .unwrap();
        assert_eq!(elsewhere.name, "README~1.TXT");
        let listed = root_by_spec(&volume);
        assert!(listed.contains(&named_as("PARENT~2", Some("Parent moved"))));
        assert!(listed.contains(&named_as("FOURTH~1.TXT", Some("Fourth file.txt"))));
    }

    /// An 8.3 name in upper case gets long name entries holding it where
    /// an entry of its directory has a numeric tail made from its start,
    /// as on Windows 98 SE (checked in 86Box with CreateFileA,
    /// CreateDirectoryA and MoveFileA, and read back with mtools): a rename
    /// of a long name to its own alias, made names and renames beside a
    /// tail name of the same start and extension, a tail name beside
    /// another, and a rename that changes only the case. Others have none:
    /// another extension, a tail name longer than the name's start, a
    /// plain name, a deleted tail name or one in a subdirectory, and the
    /// tail names themselves.
    #[test]
    fn upper_case_names_beside_numeric_tails_get_long_names() {
        let volume = floppy("tail_like.img");
        let made = |name: &str| volume.create_long(&[], name, 0).unwrap();
        made("Third file.txt");
        let own = volume
            .rename_long(&["Third file.txt"], &[], "THIRDF~1.TXT")
            .unwrap();
        assert_eq!(
            (own.name.as_str(), own.long_name.as_deref()),
            ("THIRDF~1.TXT", Some("THIRDF~1.TXT"))
        );
        volume.mkdir_long(&[], "Sixth folder").unwrap();
        volume
            .rename_long(&["Sixth folder"], &[], "SIXTHF~1")
            .unwrap();
        made("Long name one.txt");
        volume
            .rename_long(&["Long name one.txt"], &[], "PLAIN.TXT")
            .unwrap();
        made("Long name three.txt");
        volume
            .rename_long(&["Long name three.txt"], &[], "LONGNA~2.TXT")
            .unwrap();
        for name in ["MADE~1.TXT", "MADE.TXT", "ABCD~1.TXT", "ABCDEF.TXT"] {
            made(name);
        }
        for name in ["EFGH~1.DAT", "EFGH.TXT", "IJKL~1.TXT", "IJK.TXT"] {
            made(name);
        }
        for name in [
            "MNOP~1",
            "MNOPQ",
            "QQ~1.TXT",
            "QQ~2.TXT",
            "BASE.TXT",
            "BASEX.TXT",
        ] {
            made(name);
        }
        made("UVWX~1.TXT");
        made("UVWX.TXT");
        volume.rename_long(&["UVWX.TXT"], &[], "UVWX2.TXT").unwrap();
        made("YZAB~1.TXT");
        volume.remove(&["YZAB~1.TXT"]).unwrap();
        made("YZAB.TXT");
        volume.mkdir_long(&[], "DDIR~1").unwrap();
        volume.mkdir_long(&[], "DDIR").unwrap();
        volume.mkdir_long(&[], "SUB").unwrap();
        volume.create_long(&["SUB"], "KLMN~1.TXT", 0).unwrap();
        made("KLMN.TXT");
        for name in [
            "SHORT~1.TXT",
            "SHORT3.TXT",
            "OTHER~1.TXT",
            "LONG~12.TXT",
            "AB~C.TXT",
        ] {
            made(name);
        }
        made("seven.txt");
        volume.rename_long(&["seven.txt"], &[], "SEVEN.TXT").unwrap();

        let listed = root_by_spec(&volume);
        let long_of = |name: &str| {
            let found = listed.iter().find(|(n, _)| n == name);
            found
                .unwrap_or_else(|| panic!("{name}: {listed:?}"))
                .1
                .clone()
        };
        for name in [
            "THIRDF~1.TXT",
            "SIXTHF~1",
            "LONGNA~2.TXT",
            "MADE.TXT",
            "ABCDEF.TXT",
            "MNOPQ",
            "QQ~2.TXT",
            "UVWX2.TXT",
            "DDIR",
            "SHORT3.TXT",
            "SEVEN.TXT",
        ] {
            assert_eq!(long_of(name).as_deref(), Some(name), "{name}");
        }
        for name in [
            "PLAIN.TXT",
            "MADE~1.TXT",
            "ABCD~1.TXT",
            "EFGH.TXT",
            "IJK.TXT",
            "QQ~1.TXT",
            "BASEX.TXT",
            "UVWX~1.TXT",
            "YZAB.TXT",
            "KLMN.TXT",
            "SUB",
            "SHORT~1.TXT",
            "OTHER~1.TXT",
            "LONG~12.TXT",
            "AB~C.TXT",
        ] {
            assert_eq!(long_of(name), None, "{name}");
        }
    }

    /// A long-name rename moves a file, or a directory with its files, to
    /// another directory; the directory's ".." then names its new parent.
    /// A directory can't move into itself.
    #[test]
    fn a_long_name_rename_moves_between_directories() {
        let volume = floppy("rename_move.img");
        let saves = volume.mkdir_long(&[], "My Saves").unwrap();
        let file = volume.create(&["PLAIN.TXT"], 0).unwrap();
        volume.write(file.at.unwrap(), 0, b"slot").unwrap();
        volume
            .rename_long(&["PLAIN.TXT"], &["my saves"], "Slot One.sav")
            .unwrap();
        assert_eq!(volume.find(&["PLAIN.TXT"]), Err(FILE_NOT_FOUND));
        assert_eq!(contents(&volume, &["MYSAVE~1", "SLOTON~1.SAV"]), b"slot");
        let inside = volume.list(&["MYSAVE~1"]).unwrap();
        assert_eq!(inside[2].long_name.as_deref(), Some("Slot One.sav"));

        volume.mkdir_long(&[], "Old Folder").unwrap();
        volume
            .create_long(&["OLDFOL~1"], "inner file.txt", 0)
            .unwrap();
        volume
            .rename_long(&["Old Folder"], &["My Saves"], "Moved Folder")
            .unwrap();
        assert!(
            volume
                .find_long(&["My Saves", "Moved Folder", "Inner File.txt"])
                .is_ok()
        );
        let up = volume.find(&["MYSAVE~1", "MOVEDF~1", ".."]).unwrap();
        assert_eq!(up.cluster, saves.cluster);
        assert_eq!(
            root_by_spec(&volume),
            [named_as("MYSAVE~1", Some("My Saves"))]
        );
        assert_eq!(
            volume.rename_long(&["My Saves"], &["My Saves", "Moved Folder"], "Loop"),
            Err(ACCESS_DENIED)
        );
        assert_eq!(
            volume.rename_long(&["My Saves"], &["Nowhere"], "Loop"),
            Err(PATH_NOT_FOUND)
        );
    }

    /// A long-name call makes files and directories with long name
    /// entries and DOS names by the numeric-tail rules, in directories it
    /// names by their long names in any case or by their DOS names, and
    /// `dos_path` gives the DOS names of a path of long names.
    #[test]
    fn long_name_calls_make_names_in_long_named_directories() {
        let volume = floppy("long_create.img");
        let dir = volume.mkdir_long(&[], "My Saves").unwrap();
        assert_eq!(dir.name, "MYSAVE~1");
        let file = volume
            .create_long(&["my saves"], "Slot one.sav", 0)
            .unwrap();
        assert_eq!(file.name, "SLOTON~1.SAV");
        volume.write(file.at.unwrap(), 0, b"one").unwrap();
        let cfg = volume.create_long(&["MYSAVE~1"], "config.cfg", 0).unwrap();
        assert_eq!(
            (cfg.name.as_str(), cfg.long_name.as_deref()),
            ("CONFIG.CFG", Some("config.cfg"))
        );
        assert_eq!(
            volume.create_long(&["My Saves"], "SLOT ONE.SAV", 0).err(),
            Some(ACCESS_DENIED)
        );
        assert_eq!(
            volume.create_long(&["Saves"], "Slot one.sav", 0).err(),
            Some(PATH_NOT_FOUND)
        );

        assert_eq!(
            volume.dos_path(&["My Saves", "SLOT ONE.SAV"]).unwrap(),
            ["MYSAVE~1", "SLOTON~1.SAV"]
        );
        assert_eq!(volume.dos_path(&[]).unwrap(), Vec::<String>::new());
        assert_eq!(
            volume.dos_path(&["My Saves", "Slot two.sav"]),
            Err(FILE_NOT_FOUND)
        );
        assert_eq!(
            volume.dos_path(&["Saves", "Slot one.sav"]),
            Err(PATH_NOT_FOUND)
        );
        // Long names aren't cut to 8.3 as DOS cuts them.
        assert_eq!(
            volume.dos_path(&["MYSAVE~1", "CONFIG.CFGX"]),
            Err(FILE_NOT_FOUND)
        );
        assert_eq!(contents(&volume, &["MYSAVE~1", "SLOTON~1.SAV"]), b"one");

        assert_eq!(
            root_by_spec(&volume),
            [named_as("MYSAVE~1", Some("My Saves"))]
        );
        assert_eq!(
            dir_by_spec(&volume, dir.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("SLOTON~1.SAV", Some("Slot one.sav")),
                named_as("CONFIG.CFG", Some("config.cfg")),
            ]
        );
    }

    /// A long-name call's whole-file write (CopyFileA) makes the
    /// directories on the way and the file with long names, and writes
    /// over a file that is there in its own entry, which keeps its names:
    /// not over a read-only file or a directory.
    #[test]
    fn a_long_name_whole_file_write_makes_long_names() {
        let volume = floppy("put_long.img");
        let path = ["My Saves", "Deep Folder", "Saved game.dat"];
        volume.put_file_long(&path, b"first", 0, 0x5021).unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("MYSAVE~1", Some("My Saves"))]
        );
        let saves = volume.find_long(&path[..1]).unwrap();
        assert_eq!(
            dir_by_spec(&volume, saves.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("DEEPFO~1", Some("Deep Folder")),
            ]
        );
        let deep = volume.find_long(&path[..2]).unwrap();
        assert_eq!(
            dir_by_spec(&volume, deep.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("SAVEDG~1.DAT", Some("Saved game.dat")),
            ]
        );
        let first = volume.find_long(&path).unwrap();
        assert_eq!(first.date, 0x5021);

        let again = ["my saves", "DEEPFO~1", "SAVED GAME.DAT"];
        volume
            .put_file_long(&again, b"second, longer", 0, 0x5022)
            .unwrap();
        let second = volume.find_long(&path).unwrap();
        assert_eq!(second.at, first.at);
        assert_eq!(second.long_name.as_deref(), Some("Saved game.dat"));
        assert_eq!(second.date, 0x5022);
        let short = ["MYSAVE~1", "DEEPFO~1", "SAVEDG~1.DAT"];
        assert_eq!(contents(&volume, &short), b"second, longer");
        assert_eq!(dir_by_spec(&volume, deep.cluster).len(), 3);

        volume.set_attr(&short, ATTR_READ_ONLY).unwrap();
        assert_eq!(
            volume.put_file_long(&path, b"third", 0, 0),
            Err(ACCESS_DENIED)
        );
        assert_eq!(contents(&volume, &short), b"second, longer");
        assert_eq!(
            volume.put_file_long(&path[..2], b"x", 0, 0),
            Err(ACCESS_DENIED)
        );
    }

    /// A whole-file write in DOS names that the caller chose, with long
    /// names beside them (the browser page's copies to C:), keeps the DOS
    /// names, which aren't the aliases `alias` would pick, and gives the
    /// directories and the file the long names that differ from them,
    /// case included.
    #[test]
    fn a_write_in_given_dos_names_keeps_them_with_long_names() {
        let volume = floppy("put_as.img");
        let dos = ["POLICE~3", "DATA", "SAVEDG~2.DAT"];
        let long = ["Police Quest 3", "Data", "Saved game.dat"];
        volume
            .put_file_as(&dos, &long, b"first", 0, 0x5021)
            .unwrap();
        let setup = ["POLICE~3", "DATA", "SETUP.EXE"];
        let setup_long = ["Police Quest 3", "Data", "SETUP.EXE"];
        volume
            .put_file_as(&setup, &setup_long, b"MZ", 0, 0)
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("POLICE~3", Some("Police Quest 3"))]
        );
        let game = volume.find_long(&long[..1]).unwrap();
        assert_eq!(game.name, "POLICE~3");
        assert_eq!(
            dir_by_spec(&volume, game.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("DATA", Some("Data")),
            ]
        );
        let data = volume.find_long(&long[..2]).unwrap();
        assert_eq!(
            dir_by_spec(&volume, data.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("SAVEDG~2.DAT", Some("Saved game.dat")),
                named_as("SETUP.EXE", None),
            ]
        );
        let file = volume.find_long(&long).unwrap();
        assert_eq!(file.name, "SAVEDG~2.DAT");
        assert_eq!(file.date, 0x5021);
        assert_eq!(contents(&volume, &dos), b"first");
    }

    /// A second write of a file in given DOS names replaces it with one
    /// set of long name entries, the new long name's. Directories that
    /// are there keep the long names they have, so a copy doesn't rename
    /// one that only shares its DOS name, and one without a long name
    /// gets the write's, in its own slot.
    #[test]
    fn a_second_write_in_given_dos_names_keeps_one_long_name() {
        let volume = floppy("put_as_again.img");
        let dos = ["POLICE~1", "GAME", "SAVEDG~1.DAT"];
        volume.mkdir(&dos[..1]).unwrap();
        volume
            .put_file_as(
                &dos,
                &["Police Quest 3", "Game", "Saved game.dat"],
                b"one",
                0,
                0,
            )
            .unwrap();
        let police = volume.find(&dos[..1]).unwrap();
        let long = ["Programs Backup", "GAME", "Saved Game.dat"];
        volume
            .put_file_as(&dos, &long, b"second", 0, 0x5022)
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [named_as("POLICE~1", Some("Police Quest 3"))]
        );
        assert_eq!(volume.find(&dos[..1]).unwrap().at, police.at);
        assert_eq!(
            dir_by_spec(&volume, police.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("GAME", Some("Game")),
            ]
        );
        let game = volume.find(&dos[..2]).unwrap();
        assert_eq!(
            dir_by_spec(&volume, game.cluster),
            [
                named_as(".", None),
                named_as("..", None),
                named_as("SAVEDG~1.DAT", Some("Saved Game.dat")),
            ]
        );
        let file = volume
            .find_long(&["Police Quest 3", "Game", "Saved Game.dat"])
            .unwrap();
        assert_eq!(file.date, 0x5022);
        assert_eq!(contents(&volume, &dos), b"second");
    }

    /// A newer copy that moves a long name to another DOS name, as the
    /// page's names move when an archive adds a name before others, takes
    /// the long name from the file that had it, whichever it writes
    /// first, and leaves one entry with each long name.
    #[test]
    fn a_write_in_given_dos_names_takes_a_long_name_from_a_file() {
        let volume = floppy("put_as_move.img");
        let first = ["Readme first.txt"];
        volume
            .put_file_as(&["README~1.TXT"], &first, b"1", 0, 0)
            .unwrap();
        volume
            .put_file_as(&["README~2.TXT"], &first, b"1", 0, 0)
            .unwrap();
        volume
            .put_file_as(&["README~1.TXT"], &["Readme again.txt"], b"a", 0, 0)
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [
                named_as("README~1.TXT", Some("Readme again.txt")),
                named_as("README~2.TXT", Some("Readme first.txt")),
            ]
        );
    }

    /// On a disk with one free cluster, a file whose directory has a free
    /// slot but no room in a row for its long name goes in that slot
    /// without it: growing the directory would leave no cluster for the
    /// data, and the write would fail where `put_file`'s fits.
    #[test]
    fn a_write_in_given_dos_names_keeps_the_last_cluster_for_data() {
        let volume = floppy("put_as_full.img");
        volume.mkdir(&["D"]).unwrap();
        for i in 0..14 {
            volume.create(&["D", &format!("F{i}")], 0).unwrap();
        }
        volume.remove(&["D", "F5"]).unwrap();
        let big = volume.create(&["BIG"], 0).unwrap().at.unwrap();
        let fill = (volume.free_clusters() as usize - 1) * 512;
        assert_eq!(volume.write(big, 0, &vec![0; fill]).unwrap(), fill);
        assert_eq!(volume.free_clusters(), 1);
        let path = ["D", "SAVEDG~1.DAT"];
        volume
            .put_file_as(&path, &["D", "Saved game.dat"], &[7; 100], 0, 0)
            .unwrap();
        assert_eq!(contents(&volume, &path), [7; 100]);
        let listed = volume.list(&["D"]).unwrap();
        let saved = listed.iter().find(|e| e.name == "SAVEDG~1.DAT").unwrap();
        assert_eq!(saved.long_name, None);
    }

    /// A long name that another entry in the directory has, as its long
    /// name or its DOS name, in any case, isn't written a second time: the
    /// new entry has its DOS name only, and a directory that is there
    /// keeps its own long name.
    #[test]
    fn a_write_in_given_dos_names_leaves_out_a_long_name_taken() {
        let volume = floppy("put_as_clash.img");
        volume.mkdir_long(&[], "Police Quest 3").unwrap();
        volume.create_long(&[], "notes.txt", 0).unwrap();
        volume
            .put_file_as(
                &["POLICE~2", "A.TXT"],
                &["police QUEST 3", "a.txt"],
                b"a",
                0,
                0,
            )
            .unwrap();
        volume
            .put_file_as(&["NOTES~1.TXT"], &["NOTES.TXT"], b"n", 0, 0)
            .unwrap();
        volume
            .put_file_as(
                &["POLICE~2", "A.TXT"],
                &["Police Quest 3", "a.txt"],
                b"b",
                0,
                0,
            )
            .unwrap();
        assert_eq!(
            root_by_spec(&volume),
            [
                named_as("POLICE~1", Some("Police Quest 3")),
                named_as("NOTES.TXT", Some("notes.txt")),
                named_as("POLICE~2", None),
                named_as("NOTES~1.TXT", None),
            ]
        );
        assert_eq!(
            volume.find_long(&["Police Quest 3"]).unwrap().name,
            "POLICE~1"
        );
        assert_eq!(contents(&volume, &["POLICE~2", "A.TXT"]), b"b");
        assert_eq!(
            volume.put_file_as(&["POLICE~2", "A.TXT"], &["a.txt"], b"c", 0, 0),
            Err(PATH_NOT_FOUND)
        );
    }

    #[test]
    fn raw_writes_are_seen() {
        let volume = floppy("raw.img");
        let at = volume.create(&["F"], 0).unwrap().at.unwrap();
        volume.write(at, 0, &[1; 600]).unwrap();
        assert_eq!(volume.free_clusters(), 2847 - 2);
        // Another program clears the FAT and the root directory by sector.
        let mut fat = [0u8; SECTOR_SIZE];
        fat[..3].copy_from_slice(&[0xF0, 0xFF, 0xFF]);
        volume.write_sectors(1, &fat).unwrap();
        volume.write_sectors(19, &[0u8; SECTOR_SIZE]).unwrap();
        assert_eq!(volume.free_clusters(), 2847);
        assert_eq!(volume.find(&["F"]), Err(FILE_NOT_FOUND));
        let mut buf = [0u8; SECTOR_SIZE];
        assert_eq!(volume.read_sectors(2880, &mut buf), Err(0x0408));
    }

    /// A FAT32 hard disk from MAKEIMG, of `mb` MB with clusters of `spc`
    /// sectors, and its volume.
    fn fat32(name: &str, mb: u64, spc: u32) -> (Rc<DiskImage>, FatVolume) {
        let dir = crate::test_dir::path("fat");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let spec = crate::makeimg::ImageSpec {
            size_mb: Some(mb),
            fat: Some(32),
            sectors_per_cluster: Some(spc),
            label: Some("Big One".to_string()),
            ..Default::default()
        };
        crate::makeimg::write(&path, &crate::makeimg::plan(&spec).unwrap(), true).unwrap();
        let disk = Rc::new(DiskImage::open(&path, false, None, false).unwrap());
        let (start, sectors) = disk.fat_volume().unwrap();
        let volume = FatVolume::open(disk.clone(), start, sectors).unwrap();
        (disk, volume)
    }

    /// FAT entry `n` of the FAT `copy` as it is on the disk.
    fn fat_entry(volume: &FatVolume, copy: u64, n: u32) -> u32 {
        let p = volume.state().params;
        let mut buf = [0u8; SECTOR_SIZE];
        let sector = p.bpb.reserved_sectors as u64 + copy * p.bpb.sectors_per_fat as u64 + n as u64 * 4 / 512;
        volume.read_sector(sector, &mut buf).unwrap();
        let at = n as usize * 4 % 512;
        u32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn fat32_volumes() {
        let (_, volume) = fat32("fat32.img", 64, 1);
        assert_eq!(volume.fat_type(), FatType::Fat32);
        let layout = volume.layout();
        assert_eq!((layout.fs_type(), layout.root_entries, layout.reserved_sectors), (b"FAT32   ", 0, 32));
        assert!(layout.clusters > 65535, "{}", layout.clusters);
        assert_eq!(layout.fat32.map(|f| (f.root_cluster, f.fsinfo, f.backup_boot)), Some((2, 1, 6)));
        // The root's cluster is taken.
        assert_eq!(volume.free_clusters(), layout.clusters - 1);
        assert_eq!(volume.label().as_deref(), Some("BIG ONE"));
        assert!(volume.serial().is_some());

        volume.mkdir(&["GAMES"]).unwrap();
        let at = volume.create(&["GAMES", "DOOM.WAD"], 0).unwrap().at.unwrap();
        let data: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
        assert_eq!(volume.write(at, 0, &data), Ok(5000));
        assert_eq!(contents(&volume, &["GAMES", "DOOM.WAD"]), data);
        assert_eq!(volume.free_clusters(), layout.clusters - 1 - 1 - 10);
        // ".." of a directory in the root is cluster 0.
        let games = volume.find(&["GAMES"]).unwrap();
        let mut dots = [0u8; SECTOR_SIZE];
        volume.read_sector(volume.state().params.cluster_sector(games.cluster), &mut dots).unwrap();
        assert_eq!((&dots[32..34], &dots[32 + 20..32 + 22], &dots[32 + 26..32 + 28]), (&b".."[..], &[0, 0][..], &[0, 0][..]));
        assert_eq!(volume.list(&["GAMES", ".."]).map(|l| l.len()), Ok(1));
        volume.remove(&["GAMES", "DOOM.WAD"]).unwrap();
        volume.rmdir(&["GAMES"]).unwrap();
        assert_eq!(volume.free_clusters(), layout.clusters - 1);
    }

    #[test]
    fn a_fat32_root_directory_grows() {
        let (disk, volume) = fat32("root32.img", 40, 1);
        // 16 entries a cluster; the label takes one.
        for i in 0..40 {
            volume.create(&[&format!("FILE{}", i)], 0).unwrap();
        }
        let root = volume.state().params.root_cluster;
        assert_eq!(volume.state().chain(root).len(), 3);
        assert_eq!(volume.list(&[]).unwrap().len(), 40);
        let (start, sectors) = disk.fat_volume().unwrap();
        let again = FatVolume::open(disk, start, sectors).unwrap();
        assert!(again.find(&["FILE39"]).is_ok());
    }

    #[test]
    fn fat32_clusters_past_65535() {
        let (disk, volume) = fat32("high32.img", 64, 1);
        volume.state().next_free = 70_000;
        let at = volume.create(&["HIGH.DAT"], 0).unwrap().at.unwrap();
        volume.write(at, 0, &[7u8; 1500]).unwrap();
        let entry = volume.find(&["HIGH.DAT"]).unwrap();
        assert_eq!(entry.cluster, 70_000);
        assert_eq!((fat_entry(&volume, 0, 70_000), fat_entry(&volume, 1, 70_002)), (70_001, 0x0FFF_FFFF));
        let (start, sectors) = disk.fat_volume().unwrap();
        let again = FatVolume::open(disk, start, sectors).unwrap();
        assert_eq!(contents(&again, &["HIGH.DAT"]), vec![7u8; 1500]);
        // The FSInfo sector has the hint for the next.
        let mut info = [0u8; SECTOR_SIZE];
        again.read_sector(1, &mut info).unwrap();
        assert_eq!(u32::from_le_bytes(info[FSINFO_NEXT..FSINFO_NEXT + 4].try_into().unwrap()), 70_003);
        assert_eq!(again.next_free(), 70_003);
    }

    #[test]
    fn fat32_entries_keep_their_top_bits_and_fsinfo_its_count() {
        let (_, volume) = fat32("bits32.img", 40, 1);
        // A free cluster with the reserved bits set is free all the same.
        let mut fat = [0u8; SECTOR_SIZE];
        volume.read_sector(32, &mut fat).unwrap();
        fat[12..16].copy_from_slice(&0xF000_0000u32.to_le_bytes());
        volume.write_sectors(32, &fat).unwrap();
        let free = volume.free_clusters();
        let at = volume.create(&["F"], 0).unwrap().at.unwrap();
        volume.write(at, 0, &[1]).unwrap();
        assert_eq!(volume.find(&["F"]).unwrap().cluster, 3);
        assert_eq!(fat_entry(&volume, 0, 3), 0xFFFF_FFFF);
        let mut info = [0u8; SECTOR_SIZE];
        volume.read_sector(1, &mut info).unwrap();
        assert_eq!(u32::from_le_bytes(info[FSINFO_FREE..FSINFO_FREE + 4].try_into().unwrap()), free - 1);
    }

    #[test]
    fn fat32_without_mirroring_writes_its_active_fat() {
        let (disk, volume) = fat32("mirror32.img", 40, 1);
        let mut boot = [0u8; SECTOR_SIZE];
        volume.read_sector(0, &mut boot).unwrap();
        boot[0x28] = 0x81;
        volume.write_sectors(0, &boot).unwrap();
        let (start, sectors) = disk.fat_volume().unwrap();
        let volume = FatVolume::open(disk, start, sectors).unwrap();
        let at = volume.create(&["F"], 0).unwrap().at.unwrap();
        volume.write(at, 0, &[1]).unwrap();
        assert_eq!((fat_entry(&volume, 0, 3), fat_entry(&volume, 1, 3)), (0, 0x0FFF_FFFF));
        assert_eq!(contents(&volume, &["F"]), [1]);
    }

    #[test]
    fn hard_disk_volumes_are_fat16() {
        let path = image("hdd.img", 16 * 63 * 512 * 20);
        let disk = Rc::new(DiskImage::open(&path, false, None, false).unwrap());
        format(&disk, 63, disk.sectors() - 63, None).unwrap();
        let volume = FatVolume::open(disk.clone(), 63, disk.sectors() - 63).unwrap();
        let layout = volume.layout();
        assert_eq!((layout.media, layout.hidden_sectors, layout.fs_type()), (0xF8, 63, b"FAT16   "));
        assert!(layout.clusters as u64 >= FAT12_MAX_CLUSTERS);
        let at = volume.create(&["X"], 0).unwrap().at.unwrap();
        volume.write(at, 0, &vec![9u8; 100_000]).unwrap();
        assert_eq!(contents(&volume, &["X"]), vec![9u8; 100_000]);
        assert_eq!(volume.label(), None);
    }

    #[test]
    fn dos_1_floppies_have_no_bpb() {
        let path = image("dos1.img", 368_640);
        let disk = Rc::new(DiskImage::open(&path, true, None, false).unwrap());
        format(&disk, 0, 720, None).unwrap();
        disk.write(0, &[0u8; SECTOR_SIZE]).unwrap();
        let volume = FatVolume::open(disk, 0, 720).unwrap();
        let layout = volume.layout();
        assert_eq!((layout.media, layout.sectors_per_cluster, layout.root_entries), (0xFD, 2, 112));
        volume.create(&["WORKS"], 0).unwrap();
    }
}
