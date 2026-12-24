//! The ISO 9660 file system of a CD's data track, read into a directory
//! tree of DOS names, as MSCDEX shows it to programs. Windows 95 and
//! later show the disc's Joliet names if it has them, or the primary
//! ISO 9660 names, which can be longer than 8.3.
//!
//! A Joliet disc has two directory trees over the same files: the primary
//! one, whose names DOS reads, and one with names of up to 64 UCS-2
//! characters, which Windows reads instead. The drive's tree is the
//! primary one, so that DOS programs see the names they see under MSCDEX.
//! Each of its entries that Joliet has too gets the Joliet name as its
//! long name, for Windows programs, and what only Joliet has is added with
//! a DOS name made from the long one.
//!
//! A disc with no Joliet tree may have a UDF tree over the same files
//! (a UDF bridge disc), whose names Windows 98 shows then (`udf`). Its
//! names are the long names as Joliet's are.
//!
//! Discs mastered before ISO 9660 are High Sierra, which MSCDEX and
//! Windows 95 read too: the same structures with some fields in other
//! places, and no Joliet tree.

use super::image::CdImage;
use super::udf::{self, Partition};
use super::{Extent, DATA_SECTOR};
use crate::memfs::{MemFs, Node};
use std::collections::{HashMap, HashSet};

/// A disc's file system.
pub struct IsoVolume {
    /// The volume identifier of the primary descriptor, the drive's
    /// label.
    pub label: String,
    /// The label Windows 98's CDFS gives the disc
    /// (`Descriptors::win32_label`): the Joliet descriptor's on a disc
    /// with a Joliet tree, else the primary descriptor's, in its case and
    /// up to its full length.
    pub win32_label: String,
    /// The serial number Windows 98 gives the disc (`serial`): of the
    /// descriptor its label comes from.
    pub serial: u32,
    pub files: MemFs,
    /// The volume space size of the primary descriptor: the sectors of
    /// the file system, which Windows 98's CDFS counts the disc in.
    pub sectors: u32,
    /// The Primary Volume Descriptor, in the disc's format: a High Sierra
    /// one has its fields where `Format::HighSierra` says.
    pub descriptor: Box<[u8; DATA_SECTOR]>,
    /// The tree whose names Windows 98 shows for the disc.
    pub long_names: LongNames,
}

/// Which tree of a disc Windows 98's CDFS takes its names from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongNames {
    /// The primary ISO 9660 (or High Sierra) tree, on a disc with
    /// neither of the others, or a disc with no file system.
    Primary,
    /// The Joliet tree, whose names Windows reads as UCS-2.
    Joliet,
    /// The UDF tree of a bridge disc without Joliet (`udf`).
    Udf,
}

/// Sector of the first volume descriptor.
const FIRST_DESCRIPTOR: u32 = 16;
/// ISO 9660 allows eight levels of directories.
const MAX_DEPTH: usize = 8;
/// Joliet allows more levels, but a recorded file's path has a budget
/// of 240 bytes. Each non-root directory identifier takes at least two
/// bytes, so this is a conservative walk bound, not a path length check.
const MAX_JOLIET_DEPTH: usize = 240 / 2;

/// Which directory tree a record is from: names are d-characters in the
/// primary tree and big-endian UCS-2 in Joliet's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tree {
    Primary,
    Joliet,
    /// The tree of a High Sierra disc, its only one, named as the
    /// primary tree is, in records of High Sierra's layout.
    HighSierra,
    /// The UDF tree of a disc without Joliet's, in the partition that
    /// starts at this sector. Its directories' extents are their File
    /// Entries' sectors.
    Udf(Partition),
}

impl Tree {
    fn format(self) -> Format {
        match self {
            Tree::Primary | Tree::Joliet | Tree::Udf(_) => Format::Iso9660,
            Tree::HighSierra => Format::HighSierra,
        }
    }
}

/// A directory record.
struct Record {
    /// The name as the disc has it, without ";1": upper case in the
    /// primary tree.
    name: String,
    extent: Extent,
    is_dir: bool,
    /// The record's bytes, for MSCDEX's directory entry call.
    raw: Vec<u8>,
    /// For a UDF file whose data isn't `extent.size` bytes from
    /// `extent.lba` on, where it is (`udf::UdfEntry::scattered`).
    scattered: Option<udf::Data>,
}

/// An entry of a directory as the drive shows it.
struct Entry {
    /// The DOS name.
    name: String,
    /// The Joliet name, where it isn't the DOS name.
    long: Option<String>,
    /// The record in the primary tree, or in Joliet's for an entry only
    /// Joliet has.
    record: Record,
    /// Whether the primary tree has the entry.
    in_primary: bool,
    /// For a directory, its extent in the Joliet tree, if Joliet has it.
    joliet_dir: Option<Extent>,
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The standard a disc's volume descriptors and directory records follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Iso9660,
    /// High Sierra, ISO 9660's forerunner, which discs of about 1986 to
    /// 1990 have: the same structures with some fields in other places.
    HighSierra,
}

impl Format {
    /// The format of a volume descriptor, by its standard identifier:
    /// "CD001" at byte 1, or High Sierra's "CDROM" at byte 9, after the
    /// sector number its descriptors start with.
    pub fn of(descriptor: &[u8]) -> Option<Format> {
        if descriptor.get(1..6) == Some(b"CD001") {
            Some(Format::Iso9660)
        } else if descriptor.get(9..14) == Some(b"CDROM") {
            Some(Format::HighSierra)
        } else {
            None
        }
    }

    /// How much later than in ISO 9660 a High Sierra descriptor has the
    /// fields up to its path tables.
    fn shift(self) -> usize {
        match self {
            Format::Iso9660 => 0,
            Format::HighSierra => 8,
        }
    }

    /// A volume descriptor's type: 1 for the primary (High Sierra's
    /// standard file structure descriptor), 2 supplementary, FFh the
    /// terminator.
    pub fn kind(self, descriptor: &[u8]) -> u8 {
        descriptor[self.shift()]
    }

    /// The record of the root directory in a volume descriptor. High
    /// Sierra has four path table locations of each byte order where ISO
    /// 9660 has two.
    fn root_record(self, descriptor: &[u8]) -> &[u8] {
        let at = match self {
            Format::Iso9660 => 156,
            Format::HighSierra => 180,
        };
        &descriptor[at..at + 34]
    }

    /// The volume identifier in a primary descriptor.
    fn label(self, descriptor: &[u8]) -> &[u8] {
        &descriptor[40 + self.shift()..72 + self.shift()]
    }

    /// The volume space size in a primary descriptor: the sectors of the
    /// file system, from its little-endian copy.
    fn volume_sectors(self, descriptor: &[u8]) -> u32 {
        le32(descriptor, 80 + self.shift())
    }

    /// The copyright, abstract and bibliographic file identifiers in a
    /// primary descriptor: 37 bytes each in ISO 9660, 32 in High Sierra,
    /// which has no bibliographic file.
    fn file_identifiers(self, descriptor: &[u8]) -> [&[u8]; 3] {
        match self {
            Format::Iso9660 => [
                &descriptor[702..739],
                &descriptor[739..776],
                &descriptor[776..813],
            ],
            Format::HighSierra => [&descriptor[726..758], &descriptor[758..790], &[]],
        }
    }

    /// Where a directory record has its file flags: High Sierra's date
    /// before them has no GMT offset.
    fn flags_at(self) -> usize {
        match self {
            Format::Iso9660 => 25,
            Format::HighSierra => 24,
        }
    }
}

/// The volume descriptors of a disc, from sector 16 to the terminator.
struct Descriptors {
    format: Format,
    sectors: Vec<[u8; DATA_SECTOR]>,
}

impl Descriptors {
    fn read(image: &CdImage) -> Result<Self, String> {
        let track = image.data_track().ok_or("no data track")?;
        let mut format = None;
        let mut sectors = Vec::new();
        for lba in track.start + FIRST_DESCRIPTOR..track.end {
            let mut sector = [0u8; DATA_SECTOR];
            // A sector that doesn't read after the primary descriptor ends
            // the list, as it did when the primary descriptor was all that
            // was read.
            if let Err(e) = image.read_data(lba, &mut sector) {
                let primary = |f: Format| {
                    sectors
                        .iter()
                        .any(|d: &[u8; DATA_SECTOR]| f.kind(&d[..]) == 1)
                };
                if format.is_some_and(primary) {
                    break;
                }
                return Err(e.to_string());
            }
            let this = Format::of(&sector[..]);
            let format = match (format, this) {
                (None, None) => return Err("not an ISO 9660 or High Sierra disc".to_string()),
                (None, Some(this)) => *format.insert(this),
                // A disc without a terminator ends its descriptors with
                // whatever follows them.
                (Some(format), this) if this != Some(format) => break,
                (Some(format), _) => format,
            };
            if format.kind(&sector[..]) == 0xFF {
                break;
            }
            sectors.push(sector);
        }
        let format = format.ok_or("no volume descriptors")?;
        Ok(Descriptors { format, sectors })
    }

    /// The Primary Volume Descriptor.
    fn primary(&self) -> Result<&[u8; DATA_SECTOR], String> {
        let found = self.sectors.iter().find(|d| self.format.kind(&d[..]) == 1);
        found.ok_or_else(|| "no primary volume descriptor".to_string())
    }

    /// The volume identifier of `descriptor`, padded with spaces, or on
    /// some discs with NULs, without them.
    fn label(&self, descriptor: &[u8]) -> String {
        String::from_utf8_lossy(self.format.label(descriptor))
            .trim_matches([' ', '\0'])
            .to_string()
    }

    /// The label Windows 98's CDFS gives the disc. Its scan of the volume
    /// descriptors takes a Joliet descriptor (`joliet`) over the primary
    /// one, and the volume takes the 32 bytes of the label from the
    /// descriptor it took: 16 UCS-2 characters on a Joliet disc, else 32
    /// bytes of the code page. The spaces and NULs that pad it go from
    /// its end.
    fn win32_label(&self) -> Result<String, String> {
        let text = match self.joliet() {
            Some(svd) => {
                let units = self
                    .format
                    .label(&svd[..])
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]));
                char::decode_utf16(units)
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect::<String>()
            }
            None => crate::dosstr::from_bytes(self.format.label(&self.primary()?[..])),
        };
        Ok(text.trim_end_matches([' ', '\0']).to_string())
    }

    /// The root directory of the primary tree.
    fn root(&self) -> Result<Extent, String> {
        Ok(root(self.format.root_record(self.primary()?)))
    }

    /// The root directory of the Joliet tree, if the disc has one: a
    /// Supplementary Volume Descriptor whose escape sequences select
    /// UCS-2 level 1, 2 or 3 (%/@, %/C or %/E). High Sierra has none.
    fn joliet_root(&self) -> Option<Extent> {
        self.joliet().map(|d| root(Format::Iso9660.root_record(&d[..])))
    }

    /// The Joliet tree's Supplementary Volume Descriptor (`joliet_root`).
    fn joliet(&self) -> Option<&[u8; DATA_SECTOR]> {
        if self.format != Format::Iso9660 {
            return None;
        }
        self.sectors
            .iter()
            .find(|d| d[0] == 2 && &d[88..90] == b"%/" && matches!(d[90], b'@' | b'C' | b'E'))
    }

    /// The tree a directory record of the primary tree is in.
    fn primary_tree(&self) -> Tree {
        match self.format {
            Format::Iso9660 => Tree::Primary,
            Format::HighSierra => Tree::HighSierra,
        }
    }
}

/// The copyright, abstract and bibliographic file identifiers of the
/// disc's primary volume descriptor, for MSCDEX's calls 02h to 04h.
pub fn file_identifiers(image: &CdImage) -> Result<[Vec<u8>; 3], String> {
    let descriptors = Descriptors::read(image)?;
    let ids = descriptors.format.file_identifiers(descriptors.primary()?);
    Ok(ids.map(<[u8]>::to_vec))
}

/// The DOS time and date of a directory record's date (years since 1900,
/// month, day, hour, minute, second; ISO 9660's seventh byte, the GMT
/// offset, which High Sierra hasn't, is left out). Dates before 1980 show
/// as 1 January 1980 00:00 and dates after 2107 as 31 December 2107
/// 23:59:58, the ends of the range DOS can hold.
fn dos_time(date: &[u8]) -> (u16, u16) {
    let year = 1900 + date[0] as u16;
    let (year, month, day, hour, minute, second) = match year {
        ..1980 => (1980, 1, 1, 0, 0, 0),
        2108.. => (2107, 12, 31, 23, 59, 58),
        _ => (
            year,
            date[1].clamp(1, 12) as u16,
            date[2].clamp(1, 31) as u16,
            date[3].min(23) as u16,
            date[4].min(59) as u16,
            date[5].min(59) as u16,
        ),
    };
    let dos_date = (year - 1980) << 9 | month << 5 | day;
    let dos_time = hour << 11 | minute << 5 | (second / 2);
    (dos_time, dos_date)
}

/// The name a record's file identifier gives, without its version (";1")
/// and the "." of a name without an extension.
fn record_name(id: &[u8], tree: Tree) -> String {
    let name = match tree {
        Tree::Primary | Tree::HighSierra => String::from_utf8_lossy(id).to_ascii_uppercase(),
        Tree::Joliet | Tree::Udf(_) => {
            let (units, _) = id.as_chunks::<2>();
            let units: Vec<u16> = units.iter().map(|&unit| u16::from_be_bytes(unit)).collect();
            String::from_utf16_lossy(&units)
        }
    };
    name.split(';')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_string()
}

/// The records of a directory, without "." and "..".
fn read_directory(image: &CdImage, dir: &Extent, tree: Tree) -> Vec<Record> {
    if let Tree::Udf(partition) = tree {
        return udf_directory(image, partition, dir);
    }
    let mut records = Vec::new();
    let mut sector = [0u8; DATA_SECTOR];
    let sectors = dir.size.div_ceil(DATA_SECTOR as u32);
    let flags_at = tree.format().flags_at();
    for i in 0..sectors {
        if image.read_data(dir.lba + i, &mut sector).is_err() {
            break;
        }
        let mut at = 0;
        // Records don't cross sectors; a length of 0 pads to the next.
        while at < DATA_SECTOR && sector[at] != 0 {
            let len = sector[at] as usize;
            let raw = &sector[at..(at + len).min(DATA_SECTOR)];
            at += len;
            if raw.len() < 34 || raw.len() < 33 + raw[32] as usize {
                break;
            }
            let id = &raw[33..33 + raw[32] as usize];
            // 00h is ".", 01h "..". Associated files (bit 2) hold Apple
            // resource forks and the like.
            let flags = raw[flags_at];
            if id == [0] || id == [1] || flags & 0x04 != 0 {
                continue;
            }
            let name = record_name(id, tree);
            // Joliet doesn't allow a backslash or a slash in a name, and
            // a path can't have one.
            if tree == Tree::Joliet && (name.is_empty() || name.contains(['\\', '/'])) {
                continue;
            }
            let (time, date) = dos_time(&raw[18..24]);
            records.push(Record {
                name,
                extent: Extent {
                    // Data follows an extended attribute record, if any.
                    lba: le32(raw, 2) + raw[1] as u32,
                    size: le32(raw, 10),
                    time,
                    date,
                    hidden: flags & 0x01 != 0,
                },
                is_dir: flags & 0x02 != 0,
                raw: raw.to_vec(),
                scattered: None,
            });
        }
    }
    // Files of more than one extent have a record for each; programs see
    // the first. Windows doesn't tell Joliet names apart by case.
    let mut seen = HashSet::new();
    records.retain(|r| seen.insert(r.name.to_lowercase()));
    records
}

/// The records of a UDF directory, whose File Entry is at `dir.lba`, as
/// those of the Joliet tree are: a file's extent is its data, a
/// directory's its File Entry. They have no ISO 9660 record for MSCDEX,
/// which reads the primary tree alone.
fn udf_directory(image: &CdImage, partition: Partition, dir: &Extent) -> Vec<Record> {
    let mut records: Vec<Record> = udf::read_directory(image, partition, dir.lba)
        .into_iter()
        .filter(|e| !e.name.is_empty() && !e.name.contains(['\\', '/']))
        .map(|e| {
            let (time, date) = dos_time(&e.date);
            Record {
                name: e.name,
                extent: Extent {
                    lba: e.lba,
                    size: e.size,
                    time,
                    date,
                    hidden: e.hidden,
                },
                is_dir: e.is_dir,
                raw: Vec::new(),
                scattered: e.scattered,
            }
        })
        .collect();
    let mut seen = HashSet::new();
    records.retain(|r| seen.insert(r.name.to_lowercase()));
    records
}

/// The files with data in a directory, by their extents: those directly
/// in it, or for a directory that holds only directories, as "Program
/// Files" often does, those of its directories, found the same way.
fn data_extents(image: &CdImage, dir: &Extent, tree: Tree) -> HashSet<(u32, u32)> {
    let mut files = HashSet::new();
    let mut level = vec![*dir];
    let mut visited = HashSet::new();
    for _ in 0..MAX_DEPTH {
        let mut below = Vec::new();
        for dir in level {
            if !visited.insert(dir.lba) {
                continue;
            }
            for record in read_directory(image, &dir, tree) {
                if record.is_dir {
                    below.push(record.extent);
                } else if record.extent.size > 0 {
                    files.insert((record.extent.lba, record.extent.size));
                }
            }
        }
        if !files.is_empty() || below.is_empty() {
            break;
        }
        level = below;
    }
    files
}

/// The records of a directory in the primary tree (`tree`) with the DOS
/// names programs see them by, as MSCDEX shows them.
fn dos_entries(image: &CdImage, tree: Tree, dir: &Extent) -> Vec<(String, Record)> {
    let records = read_directory(image, dir, tree);
    let names: Vec<&str> = records.iter().map(|r| r.name.as_str()).collect();
    crate::disk::dosbox_short_names(&names).into_iter().zip(records).collect()
}

/// For each record of a directory in the Joliet tree, the record of the
/// same directory in the primary tree (`tree`) that is the same file or
/// directory, if there is one. A file is the one with the same data, a
/// directory the one of the same name or else the one with the same files
/// in it. Data goes before names, as the trees often spell names
/// differently ("NSENGL~1.DLL" and "nsenglishres.dll"). A file whose data
/// no primary record has goes by its name: an empty file, or one each tree
/// has its own copy of under one name. That keeps one entry for one name,
/// and Windows programs read the primary tree's copy of such a file.
/// `primary_short` are the DOS names of the primary records.
fn pair(
    image: &CdImage,
    tree: Tree,
    primary: &[Record],
    primary_short: &[String],
    joliet: &[Record],
    joliet_tree: Tree,
) -> Vec<Option<usize>> {
    let joliet_names: Vec<&str> = joliet.iter().map(|r| r.name.as_str()).collect();
    let joliet_short = crate::disk::dosbox_short_names(&joliet_names);
    // The primary records by their data, and by their names and DOS
    // names, so that a directory of thousands of files isn't compared
    // record by record.
    let mut by_data: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (p, record) in primary.iter().enumerate() {
        if !record.is_dir && record.extent.size > 0 {
            let key = (record.extent.lba, record.extent.size);
            by_data.entry(key).or_default().push(p);
        }
        by_name.entry(&record.name).or_default().push(p);
        if primary_short[p] != record.name {
            by_name.entry(&primary_short[p]).or_default().push(p);
        }
    }
    let joliet_upper: Vec<String> = joliet.iter().map(|r| r.name.to_uppercase()).collect();
    let mut pairs = vec![None; joliet.len()];
    let mut taken = vec![false; primary.len()];
    // First what both the data and a name say, then the data alone, then
    // a name alone.
    for pass in 0..3 {
        for (j, record) in joliet.iter().enumerate() {
            if pairs[j].is_some() {
                continue;
            }
            let free = |p: &usize| !taken[*p] && primary[*p].is_dir == record.is_dir;
            let data: &[usize] = if record.is_dir || record.extent.size == 0 {
                &[]
            } else {
                let key = (record.extent.lba, record.extent.size);
                by_data.get(&key).map_or(&[], Vec::as_slice)
            };
            let named: Vec<usize> = [joliet_upper[j].as_str(), joliet_short[j].as_str()]
                .iter()
                .flat_map(|name| by_name.get(name).into_iter().flatten().copied())
                .collect();
            let found = match pass {
                0 => data.iter().copied().find(|p| free(p) && named.contains(p)),
                1 => data.iter().copied().find(|p| free(p)),
                _ => named.iter().copied().find(|p| free(p)),
            };
            if let Some(p) = found {
                taken[p] = true;
                pairs[j] = Some(p);
            }
        }
    }

    // Directories the trees name too differently to tell ("PROGRAM_" and
    // "Program Files"), by what they hold.
    let paired: HashSet<usize> = pairs.iter().flatten().copied().collect();
    let primary_dirs: Vec<usize> = (0..primary.len())
        .filter(|&p| primary[p].is_dir && !paired.contains(&p))
        .collect();
    let joliet_dirs: Vec<usize> = (0..joliet.len())
        .filter(|&j| joliet[j].is_dir && pairs[j].is_none())
        .collect();
    if primary_dirs.is_empty() || joliet_dirs.is_empty() {
        return pairs;
    }
    let mut primary_files: Vec<Option<HashSet<(u32, u32)>>> = primary_dirs
        .iter()
        .map(|&p| Some(data_extents(image, &primary[p].extent, tree)))
        .collect();
    // The one that shares the most files with it, as a disc that keeps
    // one copy of a file several directories have makes them share some.
    for j in joliet_dirs {
        let files = data_extents(image, &joliet[j].extent, joliet_tree);
        let found = primary_files
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.as_ref()?.intersection(&files).count())))
            .filter(|&(_, shared)| shared > 0)
            .max_by_key(|&(i, shared)| (shared, std::cmp::Reverse(i)))
            .map(|(i, _)| i);
        if let Some(i) = found {
            primary_files[i] = None;
            pairs[j] = Some(primary_dirs[i]);
        }
    }
    pairs
}

/// The entries of a directory, from its records in the primary and
/// Joliet trees, either of which may be missing. Joliet names are the
/// long names where present. On an ISO 9660 disc with no Joliet tree,
/// the primary identifiers are the long names instead.
fn entries(
    image: &CdImage,
    tree: Tree,
    primary: Option<&Extent>,
    joliet: Option<&Extent>,
    joliet_tree: Tree,
    use_primary_names: bool,
) -> Vec<Entry> {
    let (primary_names, primary): (Vec<String>, Vec<Record>) = primary
        .map_or_else(Vec::new, |dir| dos_entries(image, tree, dir))
        .into_iter()
        .unzip();
    let joliet = joliet.map_or_else(Vec::new, |dir| read_directory(image, dir, joliet_tree));
    let pairs = pair(image, tree, &primary, &primary_names, &joliet, joliet_tree);
    let mut joliet_of: Vec<Option<Record>> = (0..primary.len()).map(|_| None).collect();
    let mut only_joliet = Vec::new();
    for (record, paired) in joliet.into_iter().zip(pairs) {
        match paired {
            Some(p) => joliet_of[p] = Some(record),
            None => only_joliet.push(record),
        }
    }
    // The names made for what only Joliet has don't take the primary
    // tree's DOS names, whether original 8.3 names or generated aliases.
    let names: Vec<&str> = primary_names
        .iter()
        .map(String::as_str)
        .chain(only_joliet.iter().map(|r| r.name.as_str()))
        .collect();
    let dos_names = crate::disk::dosbox_short_names(&names);
    let in_primary = primary.into_iter().zip(joliet_of).map(|(record, joliet)| {
        let joliet_dir = joliet.as_ref().filter(|j| j.is_dir).map(|j| j.extent);
        (record, joliet.map(|j| j.name), true, joliet_dir)
    });
    let in_joliet = only_joliet.into_iter().map(|record| {
        let joliet_dir = record.is_dir.then_some(record.extent);
        let name = record.name.clone();
        (record, Some(name), false, joliet_dir)
    });
    in_primary
        .chain(in_joliet)
        .zip(dos_names)
        .map(|((record, long, in_primary, joliet_dir), name)| Entry {
            long: long.filter(|long| *long != name).or_else(|| {
                (use_primary_names
                    && record.name != name
                    && !record.name.is_empty()
                    && !record.name.contains(['\\', '/']))
                .then(|| record.name.clone())
            }),
            name,
            record,
            in_primary,
            joliet_dir,
        })
        .collect()
}

/// The extent of a root directory, from its record in a volume
/// descriptor.
fn root(record: &[u8]) -> Extent {
    let (time, date) = dos_time(&record[18..24]);
    Extent { lba: le32(record, 2) + record[1] as u32, size: le32(record, 10), time, date, hidden: false }
}

/// The serial number Windows 98 gives a disc: the four sums of every
/// fourth byte of a descriptor, the sum from byte 0 lowest. It takes the
/// Joliet descriptor over the primary one, and UDF's File Set Descriptor
/// on a disc whose UDF tree it shows (`fixtures/probe-cd-volume`).
fn serial(descriptor: &[u8; DATA_SECTOR]) -> u32 {
    let mut sums = [0u8; 4];
    for (at, byte) in descriptor.iter().enumerate() {
        sums[at % 4] = sums[at % 4].wrapping_add(*byte);
    }
    u32::from_le_bytes(sums)
}

/// Read the file system of a disc's data track.
pub fn read_volume(image: &CdImage) -> Result<IsoVolume, String> {
    let descriptors = Descriptors::read(image)?;
    let descriptor = Box::new(*descriptors.primary()?);
    let label = descriptors.label(&descriptor[..]);
    let win32_label = descriptors.win32_label()?;
    let sectors = descriptors.format.volume_sectors(&descriptor[..]);
    let tree = descriptors.primary_tree();
    let mut files = MemFs::new();
    let root = descriptors.root()?;
    files.insert_dir_record("", root);
    let joliet_root = descriptors.joliet_root();
    // Without a Joliet tree, a UDF tree's names are the long ones.
    let udf_root = (tree == Tree::Primary && joliet_root.is_none())
        .then(|| udf::root(image))
        .flatten();
    let (win32_label, serial) = match (&udf_root, descriptors.joliet()) {
        (Some((_, _, file_set)), _) => (udf::win32_label(file_set), serial(file_set)),
        (None, Some(svd)) => (win32_label, serial(svd)),
        (None, None) => (win32_label, serial(&descriptor)),
    };
    let (second_root, second_tree, long_names) = match (joliet_root, udf_root) {
        (Some(root), _) => (Some(root), Tree::Joliet, LongNames::Joliet),
        (None, Some((partition, entry, _))) => {
            let root = Extent {
                lba: entry,
                size: 0,
                time: 0,
                date: 0,
                hidden: false,
            };
            (Some(root), Tree::Udf(partition), LongNames::Udf)
        }
        (None, None) => (None, Tree::Joliet, LongNames::Primary),
    };
    let use_primary_names = tree == Tree::Primary && second_root.is_none();
    let mut visited = HashSet::new();
    let mut pending = vec![(String::new(), Some(root), second_root, 0)];
    while let Some((path, primary, joliet, depth)) = pending.pop() {
        // A directory loop on a broken disc.
        if !visited.insert((primary.map(|d| d.lba), joliet.map(|d| d.lba))) {
            continue;
        }
        let (primary, second) = (primary.as_ref(), joliet.as_ref());
        for entry in entries(image, tree, primary, second, second_tree, use_primary_names) {
            let child = if path.is_empty() {
                entry.name
            } else {
                format!("{}\\{}", path, entry.name)
            };
            let extent = entry.record.extent;
            if entry.record.is_dir {
                files.insert_dir_record(&child, extent);
            } else if let Some(data) = &entry.record.scattered {
                // A file only UDF has whose data is in its File Entry or
                // in extents apart, read here. One that doesn't read is
                // left out.
                let Some(bytes) = udf::contents(image, data, extent.size as u64) else {
                    continue;
                };
                files.insert_node(&child, Node::Bytes(bytes.into()));
            } else {
                files.insert_node(&child, Node::Extent(extent));
            }
            if let Some(long) = &entry.long {
                files.set_long_name(&child, long);
            }
            if entry.record.is_dir {
                let primary = (entry.in_primary && depth < MAX_DEPTH).then_some(extent);
                let joliet = entry.joliet_dir.filter(|_| depth < MAX_JOLIET_DEPTH);
                if primary.is_some() || joliet.is_some() {
                    pending.push((child, primary, joliet, depth + 1));
                }
            }
        }
    }
    Ok(IsoVolume {
        label,
        win32_label,
        serial,
        files,
        sectors,
        descriptor,
        long_names,
    })
}

/// The directory record of the file or directory at a DOS path on the disc
/// ("SAMNMAX\\SAMNMAX.EXE"), for MSCDEX's Get Directory Entry, as the disc
/// has it, with the disc's format. MSCDEX reads the primary tree alone, so
/// what only Joliet has isn't found.
pub fn find_record(image: &CdImage, path: &str) -> Option<(Format, Vec<u8>)> {
    let descriptors = Descriptors::read(image).ok()?;
    let tree = descriptors.primary_tree();
    let mut dir = descriptors.root().ok()?;
    let mut components = path.split('\\').filter(|c| !c.is_empty()).peekable();
    while let Some(component) = components.next() {
        let (_, record) = dos_entries(image, tree, &dir)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(component))?;
        if components.peek().is_none() {
            return Some((descriptors.format, record.raw));
        }
        if !record.is_dir {
            return None;
        }
        dir = record.extent;
    }
    None
}

/// The files and directories of the primary tree, as the disc names them,
/// with their extents: the root's entries, and those of the directories
/// down to `depth` levels below it, reading at most `max_dirs`
/// directories. A path's parts are joined by "\\", and a directory's
/// ends with one ("SYS\\", "SYS\\DEVX.SYS"). `cdrom::protection` looks
/// for its marks among them.
pub fn list_tree(image: &CdImage, depth: usize, max_dirs: usize) -> Vec<(String, Extent)> {
    let Ok(descriptors) = Descriptors::read(image) else {
        return Vec::new();
    };
    let tree = descriptors.primary_tree();
    let Ok(root) = descriptors.root() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut pending = std::collections::VecDeque::from([(String::new(), root, 0)]);
    let mut read = 0;
    let mut visited = HashSet::new();
    while let Some((path, dir, level)) = pending.pop_front() {
        if read >= max_dirs || !visited.insert(dir.lba) {
            continue;
        }
        read += 1;
        for record in read_directory(image, &dir, tree) {
            let mut name = format!("{}{}", path, record.name);
            if record.is_dir {
                name.push('\\');
                if level < depth {
                    pending.push_back((name.clone(), record.extent, level + 1));
                }
            }
            out.push((name, record.extent));
        }
    }
    out
}

/// A small Joliet disc in 2048-byte sectors, whose trees differ the ways
/// real discs' do. The primary tree has DOSONLY.BAT, EMPTY.TXT,
/// LONGNAME.DOC, NSENGLIS.DLL, README.TXT, PROGRAM_\SETUP.INI and
/// GAMES_\MYGAME\GAME.EXE. Joliet (UCS-2 level 1) has the same files as
/// "empty.txt", a 71-character name, "nsenglishres.dll", "ReadMe.txt",
/// "Program Files\setup.ini" and "Games Folder\My Game\game.exe", has
/// "Only In Joliet.txt" besides, and hasn't DOSONLY.BAT. The primary
/// descriptor's label is "NETSTORM", the Joliet one's "NetStorm Data",
/// padded with UCS-2 spaces.
#[cfg(test)]
pub(crate) fn joliet_disc() -> Vec<u8> {
    test_iso_disc(0, true)
}

/// A Joliet disc whose primary tree has the names a remastered disc
/// can have, without the extensions the files had, as on a "Madness of
/// Roland" image (SETUP_44 for SETUP.EXE). The primary tree has
/// SETUP_44, README34, ROLAND.INI, NSENGLIS.DLL, TAKEN.TXT, INSTALL_,
/// WIN_95.EXE and DATA_1\GAME_01; Joliet has the same files as
/// "SETUP.EXE", "ReadMe.txt", "ROLAND.INI", "nsenglishres.dll", "Taken
/// Before.txt", "TAKEN.TXT" (INSTALL_'s data, so another file's DOS
/// name), "Win-95.exe" (a '-', which ISO 9660's primary names don't
/// allow, made '_' there) and "Data\GAME.EXE".
#[cfg(test)]
pub(crate) fn mangled_joliet_disc() -> Vec<u8> {
    let file = |id: Vec<u8>, lba, size| (id, lba, size, false);
    let dir = |id: Vec<u8>, lba| (id, lba, 2048, true);
    let primary = |name: &str| name.as_bytes().to_vec();
    let dirs: Vec<TestDir> = vec![
        (
            20,
            20,
            vec![
                dir(primary("DATA_1"), 21),
                file(primary("INSTALL_;1"), 35, 4),
                file(primary("NSENGLIS.DLL;1"), 33, 4),
                file(primary("README34;1"), 31, 4),
                file(primary("ROLAND.INI;1"), 32, 4),
                file(primary("SETUP_44;1"), 30, 4),
                file(primary("TAKEN.TXT;1"), 34, 4),
                file(primary("WIN_95.EXE;1"), 37, 4),
            ],
        ),
        (21, 20, vec![file(primary("GAME_01;1"), 36, 4)]),
        (
            22,
            22,
            vec![
                dir(ucs2("Data"), 23),
                file(ucs2("nsenglishres.dll;1"), 33, 4),
                file(ucs2("ReadMe.txt;1"), 31, 4),
                file(ucs2("ROLAND.INI;1"), 32, 4),
                file(ucs2("SETUP.EXE;1"), 30, 4),
                file(ucs2("TAKEN.TXT;1"), 35, 4),
                file(ucs2("Taken Before.txt;1"), 34, 4),
                file(ucs2("Win-95.exe;1"), 37, 4),
            ],
        ),
        (23, 22, vec![file(ucs2("GAME.EXE;1"), 36, 4)]),
    ];
    let mut disc = test_iso_image(40, &dirs, true);
    for lba in 30..38 {
        let at = lba * DATA_SECTOR;
        disc[at..at + 4].fill(lba as u8);
    }
    disc
}

/// A primary-only ISO 9660 disc with a long directory identifier and
/// a separate directory whose name matches its 8.3 cutoff.
#[cfg(test)]
pub(crate) fn primary_iso_disc() -> Vec<u8> {
    test_iso_disc(0, false)
}

/// `primary_iso_disc` with a UDF 1.02 tree over the same files, as a
/// UDF bridge disc has: no Joliet tree, and long UDF names. Its
/// partition starts at sector 30, so its logical blocks aren't the
/// disc's sectors. The root has "nsenglishres.dll" and "ReadMe.txt"
/// (8-bit names), "B&W.DOC" (a UCS-2 name, LONGNAME.DOC's data),
/// "Only In UDF.txt" (long_ad), "Inline.txt" (its 6 bytes in its File
/// Entry), "Split.txt" (2048 bytes of "a" and "xyz", in extents apart)
/// and "Install Data", whose entries are in its File Entry: "Setup
/// Defaults.ini", the data of INSTALLDATA\SETUP.INI. A deleted entry
/// and the parent are left out. Its first partition map has the type
/// `map_type`: 1 is the one `udf::root` reads.
#[cfg(test)]
pub(crate) fn udf_bridge_disc(map_type: u8) -> Vec<u8> {
    const PARTITION: u32 = 30;
    let mut disc = primary_iso_disc();
    disc.resize(300 * DATA_SECTOR, 0);
    fn put(disc: &mut [u8], lba: u32, at: usize, bytes: &[u8]) {
        let at = lba as usize * DATA_SECTOR + at;
        disc[at..at + bytes.len()].copy_from_slice(bytes);
    }
    fn tag(disc: &mut [u8], lba: u32, id: u16) {
        let at = lba as usize * DATA_SECTOR;
        disc[at..at + 2].copy_from_slice(&id.to_le_bytes());
        disc[at + 2] = 2;
        let sum = (0..16)
            .filter(|&i| i != 4)
            .fold(0u8, |sum, i| sum.wrapping_add(disc[at + i]));
        disc[at + 4] = sum;
    }
    // The volume recognition sequence after the terminator at 17.
    put(&mut disc, 18, 0, b"\0BEA01\x01");
    put(&mut disc, 19, 0, b"\0NSR02\x01");
    // The anchor, and the sequence at 260: partition, logical volume
    // and terminator.
    put(&mut disc, 256, 16, &(3 * 2048u32).to_le_bytes());
    put(&mut disc, 256, 20, &260u32.to_le_bytes());
    tag(&mut disc, 256, 2);
    put(&mut disc, 260, 188, &PARTITION.to_le_bytes());
    tag(&mut disc, 260, 5);
    put(&mut disc, 261, 212, &2048u32.to_le_bytes());
    put(&mut disc, 261, 252, &(270 - PARTITION).to_le_bytes());
    // One partition map, for partition 0.
    put(&mut disc, 261, 268, &1u32.to_le_bytes());
    put(&mut disc, 261, 440, &[map_type, 6, 1, 0, 0, 0]);
    tag(&mut disc, 261, 6);
    tag(&mut disc, 262, 8);
    // The File Set Descriptor, with the root's File Entry at 271.
    put(&mut disc, 270, 404, &(271 - PARTITION).to_le_bytes());
    tag(&mut disc, 270, 256);
    // A File Entry: a directory or a file, its length, a date
    // (1999-11-10 06:58), and its allocation descriptors of `kind`.
    let entry = |disc: &mut Vec<u8>, lba: u32, dir: bool, len: u64, kind: u16, ads: &[u8]| {
        put(disc, lba, 27, &[if dir { 4 } else { 5 }]);
        put(disc, lba, 34, &kind.to_le_bytes());
        put(disc, lba, 56, &len.to_le_bytes());
        put(disc, lba, 84, &[0, 0, 0xCF, 0x07, 11, 10, 6, 58, 0]);
        put(disc, lba, 172, &(ads.len() as u32).to_le_bytes());
        put(disc, lba, 176, ads);
        tag(disc, lba, 261);
    };
    let short_ad = |len: u32, lba: u32| {
        [len.to_le_bytes(), (lba - PARTITION).to_le_bytes()].concat()
    };
    // A File Identifier Descriptor for the File Entry at `lba`.
    let fid = |flags: u8, id: &[u8], lba: u32| {
        let mut f = vec![0u8; 38];
        f[0..2].copy_from_slice(&257u16.to_le_bytes());
        f[18] = flags;
        f[19] = id.len() as u8;
        f[24..28].copy_from_slice(&(lba - PARTITION).to_le_bytes());
        f.extend_from_slice(id);
        f.resize(f.len().next_multiple_of(4), 0);
        f
    };
    let eight = |name: &str| [&[8u8][..], name.as_bytes()].concat();
    let sixteen = |name: &str| {
        let units = name.encode_utf16().flat_map(u16::to_be_bytes);
        std::iter::once(16u8).chain(units).collect::<Vec<u8>>()
    };
    let root: Vec<u8> = [
        fid(0x0A, &[], 271),
        fid(0, &eight("nsenglishres.dll"), 273),
        fid(0, &eight("ReadMe.txt"), 274),
        fid(0x02, &eight("Install Data"), 275),
        fid(0, &sixteen("B&W.DOC"), 277),
        fid(0x04, &eight("Deleted.txt"), 274),
        fid(0, &eight("Only In UDF.txt"), 278),
        fid(0, &eight("Inline.txt"), 279),
        fid(0, &eight("Split.txt"), 283),
    ]
    .concat();
    put(&mut disc, 272, 0, &root);
    entry(&mut disc, 271, true, root.len() as u64, 0, &short_ad(root.len() as u32, 272));
    entry(&mut disc, 273, false, 5, 0, &short_ad(5, 30));
    entry(&mut disc, 274, false, 6, 0, &short_ad(6, 31));
    let install = [fid(0x0A, &[], 271), fid(0, &eight("Setup Defaults.ini"), 276)].concat();
    entry(&mut disc, 275, true, install.len() as u64, 3, &install);
    entry(&mut disc, 276, false, 7, 0, &short_ad(7, 33));
    entry(&mut disc, 277, false, 4, 0, &short_ad(4, 35));
    let long_ad = [&8u32.to_le_bytes()[..], &(32 - PARTITION).to_le_bytes(), &[0; 8]].concat();
    entry(&mut disc, 278, false, 8, 1, &long_ad);
    entry(&mut disc, 279, false, 6, 3, b"inline");
    put(&mut disc, 280, 0, &[b'a'; DATA_SECTOR]);
    put(&mut disc, 282, 0, b"xyz");
    let split = [short_ad(2048, 280), short_ad(3, 282)].concat();
    entry(&mut disc, 283, false, 2051, 0, &split);
    disc
}

#[cfg(test)]
fn test_iso_disc(extra: u32, with_joliet: bool) -> Vec<u8> {
    let long_doc = "A document name longer than the sixty-four characters Joliet allows.doc";
    assert_eq!(long_doc.len(), 71);
    let file = |id: Vec<u8>, lba, size| (id, lba, size, false);
    let dir = |id: Vec<u8>, lba| (id, lba, 2048, true);
    let primary_dir = if with_joliet {
        b"PROGRAM_".as_slice()
    } else {
        b"INSTALLDATA"
    };
    let mut dirs: Vec<TestDir> = vec![
        (
            20,
            20,
            vec![
                file(b"DOSONLY.BAT;1".to_vec(), 34, 3),
                file(b"EMPTY.TXT;1".to_vec(), 0, 0),
                dir(b"GAMES_".to_vec(), 24),
                file(b"LONGNAME.DOC;1".to_vec(), 35, 4),
                file(b"NSENGLIS.DLL;1".to_vec(), 30, 5),
                dir(primary_dir.to_vec(), 21),
                file(b"README.TXT;1".to_vec(), 31, 6),
            ],
        ),
        (21, 20, vec![file(b"SETUP.INI;1".to_vec(), 33, 7)]),
        (24, 20, vec![dir(b"MYGAME".to_vec(), 25)]),
        (25, 24, vec![file(b"GAME.EXE;1".to_vec(), 36, 9)]),
        (
            22,
            22,
            vec![
                file(ucs2(&format!("{};1", long_doc)), 35, 4),
                file(ucs2("empty.txt;1"), 0, 0),
                dir(ucs2("Games Folder"), 26),
                file(ucs2("nsenglishres.dll;1"), 30, 5),
                file(ucs2("Only In Joliet.txt;1"), 32, 8),
                dir(ucs2("Program Files"), 23),
                file(ucs2("ReadMe.txt;1"), 31, 6),
            ],
        ),
        (23, 22, vec![file(ucs2("setup.ini;1"), 33, 7)]),
        (26, 22, vec![dir(ucs2("My Game"), 27)]),
        (27, 26, vec![file(ucs2("game.exe;1"), 36, 9)]),
    ];
    // Extend Games Folder / My Game in both trees when the test
    // needs a file below the primary tree's usual depth limit.
    for (index, is_joliet) in [(3, false), (7, true)] {
        let name = |s: &str| if is_joliet { ucs2(s) } else { s.as_bytes().to_vec() };
        let mut parent_index = index;
        let start = 40 + u32::from(is_joliet) * extra;
        for lba in start..start + extra {
            let parent = dirs[parent_index].0;
            dirs[parent_index].2.push(dir(name("NEST"), lba));
            parent_index = dirs.len();
            dirs.push((lba, parent, Vec::new()));
        }
        if extra != 0 {
            let report = if is_joliet { "Long Report.txt;1" } else { "REPORT.TXT;1" };
            dirs[parent_index].2.push(file(name(report), 37, 4));
            if !is_joliet {
                dirs[parent_index].2.push(file(name("PRIMARY.TXT;1"), 38, 4));
            }
        }
    }
    if !with_joliet {
        dirs[0].2.push(dir(b"INSTALLD".to_vec(), 28));
        dirs.push((28, 20, vec![file(b"SETUP.INI;1".to_vec(), 37, 5)]));
    }
    let mut disc = test_iso_image(40 + 2 * extra, &dirs, with_joliet);
    for lba in 30..37 {
        let at = lba * DATA_SECTOR;
        disc[at..at + 8].fill(lba as u8);
    }
    if !with_joliet {
        disc[37 * DATA_SECTOR..37 * DATA_SECTOR + 5].fill(37);
    }
    disc
}

/// A directory of a test disc: its sector, its parent's sector, and its
/// entries as (identifier, sector, size, is a directory).
#[cfg(test)]
type TestDir = (u32, u32, Vec<(Vec<u8>, u32, u32, bool)>);

/// A test disc of `sectors` sectors with the directories `dirs`: the
/// primary tree's root at sector 20 and, `with_joliet`, the Joliet
/// tree's at 22. Its files' data is left zero.
#[cfg(test)]
fn test_iso_image(sectors: u32, dirs: &[TestDir], with_joliet: bool) -> Vec<u8> {
    let mut disc = vec![0u8; sectors as usize * DATA_SECTOR];
    for (lba, parent, records) in dirs {
        let mut sector = record(&[0], *lba, 2048, true);
        sector.extend(record(&[1], *parent, 2048, true));
        for (id, at, size, dir) in records {
            sector.extend(record(id, *at, *size, *dir));
        }
        let at = *lba as usize * DATA_SECTOR;
        disc[at..at + sector.len()].copy_from_slice(&sector);
    }
    let descriptors: &[(usize, u8, u32)] = if with_joliet {
        &[(16, 1, 20), (17, 2, 22), (18, 0xFF, 0)]
    } else {
        &[(16, 1, 20), (17, 0xFF, 0)]
    };
    for &(lba, kind, root) in descriptors {
        let d = &mut disc[lba * DATA_SECTOR..(lba + 1) * DATA_SECTOR];
        d[0] = kind;
        d[1..7].copy_from_slice(b"CD001\x01");
        if kind == 0xFF {
            continue;
        }
        d[40..72].fill(b' ');
        d[40..48].copy_from_slice(b"NETSTORM");
        d[80..88].copy_from_slice(&both(sectors, 4));
        if kind == 2 {
            d[40..72].copy_from_slice(&ucs2(&format!("{:16}", "NetStorm Data")));
            d[88..91].copy_from_slice(b"%/@");
        }
        d[128..132].copy_from_slice(&both(DATA_SECTOR as u32, 2));
        d[156..190].copy_from_slice(&record(&[0], root, 2048, true));
    }
    disc
}

/// A number in both byte orders, as ISO 9660 keeps it: `bytes` of it
/// little-endian, then big-endian.
#[cfg(test)]
fn both(v: u32, bytes: usize) -> Vec<u8> {
    let le = v.to_le_bytes();
    let be = v.to_be_bytes();
    le[..bytes]
        .iter()
        .chain(&be[4 - bytes..])
        .copied()
        .collect()
}

/// A directory record for a test disc.
#[cfg(test)]
fn record(id: &[u8], lba: u32, size: u32, dir: bool) -> Vec<u8> {
    let mut r = vec![0u8; 33];
    r[2..10].copy_from_slice(&both(lba, 4));
    r[10..18].copy_from_slice(&both(size, 4));
    r[18..25].copy_from_slice(&[96, 5, 17, 10, 30, 0, 0]);
    r[25] = if dir { 0x02 } else { 0 };
    r[28..32].copy_from_slice(&both(1, 2));
    r[32] = id.len() as u8;
    r.extend_from_slice(id);
    if r.len() % 2 == 1 {
        r.push(0);
    }
    r[0] = r.len() as u8;
    r
}

/// A Joliet identifier: UCS-2, big-endian.
#[cfg(test)]
fn ucs2(name: &str) -> Vec<u8> {
    name.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joliet_volume() -> (CdImage, IsoVolume) {
        let image = CdImage::from_memory("joliet.iso", joliet_disc().into()).unwrap();
        let volume = read_volume(&image).unwrap();
        (image, volume)
    }

    /// The serial numbers and labels that Windows 98 SE gave two of the
    /// discs of `fixtures/probe-cd-volume`: a Joliet disc's come from the
    /// Joliet descriptor.
    #[test]
    fn a_disc_has_the_serial_number_windows_gives_it() {
        let probed = include_bytes!("../../fixtures/probe-cd-volume/descriptors.bin");
        let (plain, joliet) = probed.split_at(DATA_SECTOR);
        for (descriptors, serial, label) in
            [(plain, 0x3091_5C86, "DISC_A"), (joliet, 0x879F_B251, "JolietLabel")]
        {
            let mut disc = vec![0u8; 16 * DATA_SECTOR];
            disc.extend(descriptors);
            disc.extend(b"\xFFCD001\x01");
            disc.resize(32 * DATA_SECTOR, 0);
            let image = CdImage::from_memory("disc.iso", disc.into()).unwrap();
            let volume = read_volume(&image).unwrap();
            assert_eq!((volume.serial, volume.win32_label.as_str()), (serial, label));
        }
    }

    /// The label Windows 98 SE gave a UDF disc: its logical volume's name in
    /// the File Set Descriptor, with the dot taken as a short name's.
    #[test]
    fn a_udf_discs_label_is_its_logical_volumes() {
        let mut file_set = [0u8; DATA_SECTOR];
        let label = ucs2("RR 3.0 Reading");
        file_set[112] = 16;
        file_set[113..113 + label.len()].copy_from_slice(&label);
        file_set[239] = 1 + label.len() as u8;
        assert_eq!(udf::win32_label(&file_set), "RR 3    0 Reading");
    }

    /// Windows 98's CDFS takes a Joliet disc's label from the Joliet
    /// descriptor, as UCS-2, without its padding; DOS's is the primary
    /// descriptor's.
    #[test]
    fn a_joliet_disc_gives_windows_the_joliet_label() {
        let (_, volume) = joliet_volume();
        assert_eq!(volume.label, "NETSTORM");
        assert_eq!(volume.win32_label, "NetStorm Data");
    }

    #[test]
    fn joliet_names_are_the_long_names() {
        let (_, volume) = joliet_volume();
        assert_eq!(volume.long_names, LongNames::Joliet);
        let files = &volume.files;
        let long = |path: &str| files.long_name(path);
        // The same file in both trees, by its data, however they name it.
        assert_eq!(long("NSENGLIS.DLL"), Some("nsenglishres.dll"));
        assert_eq!(long("README.TXT"), Some("ReadMe.txt"));
        // Joliet's 64 characters are a rule discs don't all keep.
        let long_doc = "A document name longer than the sixty-four characters Joliet allows.doc";
        assert_eq!(long("LONGNAME.DOC"), Some(long_doc));
        // An empty file has no data to go by, but its name.
        assert_eq!(long("EMPTY.TXT"), Some("empty.txt"));
        // A directory, by its name or else by its files.
        assert_eq!(long("PROGRAM_"), Some("Program Files"));
        assert_eq!(long("PROGRAM_\\SETUP.INI"), Some("setup.ini"));
        // One that holds only a directory, by the files below it.
        assert_eq!(long("GAMES_"), Some("Games Folder"));
        assert_eq!(long("GAMES_\\MYGAME"), Some("My Game"));
        assert_eq!(long("GAMES_\\MYGAME\\GAME.EXE"), Some("game.exe"));
        // What only one tree has.
        assert_eq!(long("DOSONLY.BAT"), None);
        assert_eq!(long("ONLYIN~1.TXT"), Some("Only In Joliet.txt"));
        let only = files.file("ONLYIN~1.TXT");
        assert!(matches!(only, Some(Node::Extent(e)) if (e.lba, e.size) == (32, 8)));
        let names: Vec<&str> = files.list("").into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            [
                "DOSONLY.BAT",
                "EMPTY.TXT",
                "GAMES_",
                "LONGNAME.DOC",
                "NSENGLIS.DLL",
                "ONLYIN~1.TXT",
                "PROGRAM_",
                "README.TXT"
            ]
        );

        // Paths in long names, in any case, are the DOS ones.
        assert_eq!(files.resolve(&["nsenglishres.dll"]), "NSENGLIS.DLL");
        assert_eq!(
            files.resolve(&["PROGRAM FILES", "Setup.ini"]),
            "PROGRAM_\\SETUP.INI"
        );
        assert_eq!(
            files.resolve(&["Program Files", "missing.txt"]),
            "PROGRAM_\\MISSING.TXT"
        );
    }

    #[test]
    fn joliet_files_below_the_ninth_directory_are_visible() {
        let disc = test_iso_disc(7, true);
        let image = CdImage::from_memory("deep-joliet.iso", disc.into()).unwrap();
        let volume = read_volume(&image).unwrap();
        let mut components = vec!["Games Folder", "My Game"];
        components.extend(["Nest"; 7]);
        components.push("Long Report.txt");
        let path = volume.files.resolve(&components);
        assert!(matches!(
            volume.files.file(&path),
            Some(Node::Extent(e)) if (e.lba, e.size) == (37, 4)
        ));

        // The paired primary directory is beyond its own walk bound.
        components.pop();
        components.push("PRIMARY.TXT");
        let primary_path = volume.files.resolve(&components);
        assert!(volume.files.file(&primary_path).is_none());
    }

    /// Windows 98 SE shows a UDF bridge disc's UDF names when it has no
    /// Joliet tree (fixtures/probe-cd-udf-names).
    #[test]
    fn udf_names_are_the_long_names_without_joliet() {
        let image = CdImage::from_memory("udf.iso", udf_bridge_disc(1).into()).unwrap();
        let volume = read_volume(&image).unwrap();
        let files = &volume.files;
        let long = |path: &str| files.long_name(path);
        assert_eq!(long("NSENGLIS.DLL"), Some("nsenglishres.dll"));
        assert_eq!(long("README.TXT"), Some("ReadMe.txt"));
        assert_eq!(long("LONGNAME.DOC"), Some("B&W.DOC"));
        // DOSONLY.BAT isn't in the UDF tree, and the primary tree's
        // identifiers aren't long names on a disc with a UDF tree.
        assert_eq!(long("DOSONLY.BAT"), None);
        let file = |components: &[&str]| files.file(&files.resolve(components));
        let at = |components: &[&str]| match file(components) {
            Some(Node::Extent(e)) => Some((e.lba, e.size)),
            _ => None,
        };
        assert_eq!(at(&["B&W.DOC"]), Some((35, 4)));
        assert_eq!(at(&["Install Data", "Setup Defaults.ini"]), Some((33, 7)));
        assert_eq!(at(&["Only In UDF.txt"]), Some((32, 8)));
        assert_eq!(at(&["Deleted.txt"]), None);
        // Data in the File Entry, and data in extents apart, are read
        // into memory.
        let bytes = |components: &[&str]| match file(components) {
            Some(Node::Bytes(b)) => Some(b.to_vec()),
            _ => None,
        };
        assert_eq!(bytes(&["Inline.txt"]).as_deref(), Some(&b"inline"[..]));
        let split = bytes(&["Split.txt"]).unwrap();
        assert_eq!(split.len(), 2051);
        assert!(split[..2048].iter().all(|&b| b == b'a'));
        assert_eq!(&split[2048..], b"xyz");
        // DOS programs still see the primary tree's names.
        assert!(find_record(&image, "LONGNAME.DOC").is_some());
        assert_eq!(volume.long_names, LongNames::Udf);
    }

    /// A UDF tree whose first partition map isn't a type 1 map, such as
    /// a CD-R's virtual partition, isn't read, and the disc keeps its
    /// primary identifiers as its long names.
    #[test]
    fn a_udf_tree_on_another_partition_map_is_left_alone() {
        let image = CdImage::from_memory("vat.iso", udf_bridge_disc(2).into()).unwrap();
        assert!(udf::root(&image).is_none());
        let volume = read_volume(&image).unwrap();
        assert_eq!(volume.long_names, LongNames::Primary);
        assert_eq!(volume.files.long_name("INSTAL~1"), Some("INSTALLDATA"));
    }

    /// A disc without the recognition sequence is read as before: the
    /// primary identifiers are the long names.
    #[test]
    fn a_disc_without_udf_keeps_its_primary_names() {
        let image = CdImage::from_memory("iso.iso", primary_iso_disc().into()).unwrap();
        assert!(udf::root(&image).is_none());
        let volume = read_volume(&image).unwrap();
        assert_eq!(volume.long_names, LongNames::Primary);
        assert_eq!(volume.files.long_name("INSTAL~1"), Some("INSTALLDATA"));
    }

    #[test]
    fn mscdex_finds_the_primary_records() {
        let (image, _) = joliet_volume();
        let (format, record) = find_record(&image, "PROGRAM_\\SETUP.INI").unwrap();
        assert_eq!(format, Format::Iso9660);
        assert_eq!(&record[33..33 + record[32] as usize], b"SETUP.INI;1");
        assert!(find_record(&image, "NSENGLIS.DLL").is_some());
        // MSCDEX reads no Joliet names.
        assert!(find_record(&image, "ONLYIN~1.TXT").is_none());
        assert!(find_record(&image, "Program Files\\setup.ini").is_none());
    }

    #[test]
    fn record_dates_fit_the_dos_range() {
        // 31 October 1995, 12:34:56.
        assert_eq!(dos_time(&[95, 10, 31, 12, 34, 56, 0]), (12 << 11 | 34 << 5 | 28, 15 << 9 | 10 << 5 | 31));
        // Before 1980 and after 2107: the ends of the range.
        assert_eq!(dos_time(&[79, 12, 31, 23, 59, 59, 0]), (0, 1 << 5 | 1));
        assert_eq!(dos_time(&[208, 1, 1, 0, 0, 0, 0]), (23 << 11 | 59 << 5 | 29, 127 << 9 | 12 << 5 | 31));
        assert_eq!(dos_time(&[255, 1, 1, 0, 0, 0, 0]), (23 << 11 | 59 << 5 | 29, 127 << 9 | 12 << 5 | 31));
        // 2107 itself fits; fields out of range are cut to theirs.
        assert_eq!(dos_time(&[207, 13, 0, 24, 60, 61, 0]), (23 << 11 | 59 << 5 | 29, 127 << 9 | 12 << 5 | 1));
    }
}
