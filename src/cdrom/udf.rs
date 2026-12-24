//! The UDF file system of a CD's data track, as far as Windows 98's CDFS
//! reads it: the directory tree and its names. A UDF bridge disc has an
//! ISO 9660 tree and a UDF tree over the same files. When it has no
//! Joliet tree, Windows 98 SE shows the UDF names, which can be long and
//! have characters ISO 9660 doesn't allow, such as "&"
//! (fixtures/probe-cd-udf-names). `iso9660` pairs these entries with the
//! primary tree's as it does Joliet's.
//!
//! UDF 1.02 (OSTA) on ECMA-167: the volume recognition sequence after the
//! ISO 9660 descriptors, an Anchor Volume Descriptor Pointer at sector
//! 256, the Main Volume Descriptor Sequence it points to with the
//! Partition and Logical Volume Descriptors, the File Set Descriptor at
//! the start of the logical volume, and File Entries and File Identifier
//! Descriptors from its root directory on.

use super::DATA_SECTOR;
use super::image::CdImage;

/// The sector of the Anchor Volume Descriptor Pointer, from the start of
/// the data track.
const ANCHOR: u32 = 256;
/// How many sectors after sector 16 the volume recognition sequence may
/// be looked for in: the ISO 9660 descriptors come first.
const RECOGNITION_SECTORS: u32 = 32;
/// A Volume Descriptor Sequence longer than this is broken.
const MAX_DESCRIPTORS: u32 = 64;
/// A directory larger than this is broken.
const MAX_DIRECTORY: u64 = 16 << 20;
/// The most bytes of a file whose data isn't in one run of sectors
/// that `contents` reads into memory.
const MAX_SCATTERED: u64 = 64 << 20;

/// Descriptor tag identifiers (ECMA-167 3/7.2.1, 4/7.2.1).
const TAG_ANCHOR: u16 = 2;
const TAG_PARTITION: u16 = 5;
const TAG_LOGICAL_VOLUME: u16 = 6;
const TAG_TERMINATING: u16 = 8;
const TAG_FILE_SET: u16 = 256;
const TAG_FILE_ID: u16 = 257;
const TAG_FILE_ENTRY: u16 = 261;
const TAG_EXTENDED_FILE_ENTRY: u16 = 266;

/// The tree's place on the disc: the sector its partition starts at, to
/// which the tree's logical block numbers are added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition {
    pub start: u32,
}

/// A file or directory of a UDF directory.
pub struct UdfEntry {
    pub name: String,
    pub is_dir: bool,
    pub hidden: bool,
    /// For a file, the sector its data starts at, or for a directory or
    /// a file whose data is in its File Entry, the File Entry's sector.
    pub lba: u32,
    /// The file's length in bytes, 0 for a directory.
    pub size: u32,
    /// The time and date in ISO 9660's 7 bytes, for `iso9660::dos_time`.
    pub date: [u8; 7],
    /// For a file whose data isn't `size` bytes from `lba` on, where it
    /// is: in its File Entry, or in extents that don't follow each
    /// other or that leave a part unrecorded. `contents` reads it.
    pub scattered: Option<Data>,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn le64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn read(image: &CdImage, lba: u32) -> Option<Box<[u8; DATA_SECTOR]>> {
    let mut sector = Box::new([0u8; DATA_SECTOR]);
    image.read_data(lba, &mut sector).ok()?;
    Some(sector)
}

/// The tag identifier of a descriptor, if its tag's checksum is right.
fn tag(d: &[u8]) -> Option<u16> {
    let sum = d[..16]
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != 4)
        .fold(0u8, |sum, (_, &b)| sum.wrapping_add(b));
    (sum == d[4]).then(|| le16(d, 0))
}

/// Whether the disc has a UDF volume recognition sequence: a Beginning
/// Extended Area Descriptor and an NSR descriptor (NSR02 for UDF 1.02,
/// NSR03 for 2.00 and later) after the ISO 9660 descriptors.
fn recognized(image: &CdImage, track_start: u32) -> bool {
    let mut extended = false;
    for lba in track_start + 16..track_start + 16 + RECOGNITION_SECTORS {
        let Some(sector) = read(image, lba) else {
            return false;
        };
        match &sector[1..6] {
            b"BEA01" => extended = true,
            b"NSR02" | b"NSR03" if extended => return true,
            b"TEA01" => extended = false,
            b"CD001" | b"BOOT2" | b"CDW02" => {}
            _ if extended => {}
            _ => return false,
        }
    }
    false
}

/// The UDF tree of a disc: its partition and its root directory's File
/// Entry, if the disc has one that this reads: logical blocks of 2048
/// bytes, and the file set and the root directory in the partition of
/// the first partition map, a type 1 map. A tree on a virtual or
/// sparable partition (UDF 1.50 and later, on CD-R and CD-RW) has
/// another map there, whose blocks aren't the partition's sectors, and
/// isn't read. Neither is a tree whose root isn't a directory.
/// Its File Set Descriptor comes with it.
pub fn root(image: &CdImage) -> Option<(Partition, u32, Box<[u8; DATA_SECTOR]>)> {
    let track_start = image.data_track()?.start;
    if !recognized(image, track_start) {
        return None;
    }
    let anchor = read(image, track_start + ANCHOR)?;
    if tag(&anchor[..])? != TAG_ANCHOR {
        return None;
    }
    let (length, location) = (le32(&anchor[..], 16), le32(&anchor[..], 20));
    // The partitions by number and start.
    let mut partitions = Vec::new();
    let mut volume = None;
    for i in 0..(length / DATA_SECTOR as u32).min(MAX_DESCRIPTORS) {
        let d = read(image, location + i)?;
        match tag(&d[..]) {
            Some(TAG_PARTITION) => partitions.push((le16(&d[..], 22), le32(&d[..], 188))),
            Some(TAG_LOGICAL_VOLUME) => volume = Some(d),
            Some(TAG_TERMINATING) | None => break,
            _ => {}
        }
    }
    let volume = volume?;
    // The logical block size, the number of partition maps, and the
    // first map: type 1, length 6, its partition's number at byte 4.
    let map = &volume[440..446];
    if le32(&volume[..], 212) != DATA_SECTOR as u32
        || le32(&volume[..], 268) == 0
        || map[..2] != [1, 6]
    {
        return None;
    }
    let number = le16(map, 4);
    let (_, start) = partitions.into_iter().find(|&(n, _)| n == number)?;
    let partition = Partition { start };
    // The File Set Descriptor's long_ad, in the Logical Volume Contents
    // Use: its block, and the partition map it is in at byte 8.
    if le16(&volume[..], 256) != 0 {
        return None;
    }
    let fsd = read(image, start + le32(&volume[..], 252))?;
    if tag(&fsd[..])? != TAG_FILE_SET || le16(&fsd[..], 408) != 0 {
        return None;
    }
    // The root directory ICB, a long_ad.
    let root = start + le32(&fsd[..], 404);
    file_entry(image, partition, root)?
        .is_dir
        .then_some((partition, root, fsd))
}

/// The label Windows 98 gives a disc whose UDF tree it shows: the logical
/// volume's identifier in the File Set Descriptor, a dstring of 128 bytes.
/// "RR 3.0 Reading" comes back as "RR 3    0 Reading": what is before the
/// dot fills the 8 characters of a short name, and the dot goes
/// (`fixtures/probe-cd-volume`).
pub fn win32_label(file_set: &[u8; DATA_SECTOR]) -> String {
    let field = &file_set[112..240];
    let used = usize::from(field[127]).min(127);
    let label = name(&field[..used]).unwrap_or_default();
    match label.split_once('.') {
        Some((base, rest)) if base.chars().count() <= 8 => format!("{:<8}{}", base, rest),
        _ => label,
    }
}

/// A File Entry: whether it is a directory, its length, its date, and
/// where its data is, as extents or the bytes themselves when they are
/// in the entry.
struct FileEntry {
    is_dir: bool,
    length: u64,
    date: [u8; 7],
    data: Data,
}

/// Where the data of a file or a directory is.
pub enum Data {
    /// Extents of (sector, bytes, recorded), in the file's order. An
    /// extent that isn't recorded reads as zeros.
    Extents(Vec<(u32, u32, bool)>),
    /// The bytes themselves, in the File Entry.
    Embedded(Vec<u8>),
}

impl Data {
    /// The sector the data starts at, if it is all in one run of
    /// recorded sectors that covers `length` bytes.
    fn contiguous(&self, length: u64) -> Option<u32> {
        let Data::Extents(extents) = self else {
            return None;
        };
        let (&(first, _, _), _) = extents.split_first()?;
        let mut next = first;
        let mut covered = 0u64;
        for &(at, len, recorded) in extents {
            if !recorded || at != next || !covered.is_multiple_of(DATA_SECTOR as u64) {
                return None;
            }
            next = at + len.div_ceil(DATA_SECTOR as u32);
            covered += len as u64;
        }
        (covered >= length).then_some(first)
    }
}

fn file_entry(image: &CdImage, partition: Partition, lba: u32) -> Option<FileEntry> {
    let d = read(image, lba)?;
    let d = &d[..];
    // The ICB tag's file type (4/14.6.6): 4 a directory.
    let is_dir = d[16 + 11] == 4;
    let flags = le16(d, 16 + 18);
    let length = le64(d, 56);
    let (time_at, ea_at, ads_at) = match tag(d)? {
        TAG_FILE_ENTRY => (84, 168, 176),
        TAG_EXTENDED_FILE_ENTRY => (92, 208, 216),
        _ => return None,
    };
    let start = ads_at + le32(d, ea_at) as usize;
    let end = start.checked_add(le32(d, ea_at + 4) as usize)?;
    let ads = d.get(start..end)?;
    let t = &d[time_at..time_at + 12];
    let year = le16(t, 2).saturating_sub(1900).min(255) as u8;
    let date = [year, t[4], t[5], t[6], t[7], t[8], 0];
    let data = match flags & 7 {
        0 => Data::Extents(extents(ads.as_chunks::<8>().0, partition)),
        1 => Data::Extents(extents(ads.as_chunks::<16>().0, partition)),
        3 => Data::Embedded(ads.to_vec()),
        _ => return None,
    };
    Some(FileEntry {
        is_dir,
        length,
        date,
        data,
    })
}

/// The extents of short_ads or long_ads, which both start with the
/// length (its top two bits the extent's type: 0 recorded, 1 and 2 not
/// recorded, 3 the next extent of descriptors, which this doesn't
/// follow) and the logical block, up to the first of length 0.
fn extents<const N: usize>(ads: &[[u8; N]], partition: Partition) -> Vec<(u32, u32, bool)> {
    ads.iter()
        .map(|ad| (le32(ad, 0), partition.start + le32(ad, 4)))
        .take_while(|&(len, _)| len & 0x3FFF_FFFF != 0 && len >> 30 != 3)
        .map(|(len, at)| (at, len & 0x3FFF_FFFF, len >> 30 == 0))
        .collect()
}

/// The first `length` bytes of `data`, or None if a sector doesn't read
/// or the data is larger than `MAX_SCATTERED`.
pub fn contents(image: &CdImage, data: &Data, length: u64) -> Option<Vec<u8>> {
    let extents = match data {
        Data::Embedded(bytes) => {
            return Some(bytes[..bytes.len().min(length as usize)].to_vec());
        }
        Data::Extents(extents) => extents,
    };
    if length > MAX_SCATTERED {
        return None;
    }
    let mut bytes = Vec::new();
    for &(at, len, recorded) in extents {
        if bytes.len() as u64 >= length {
            break;
        }
        // Each extent but the last is whole blocks.
        let blocks = len.div_ceil(DATA_SECTOR as u32);
        for i in 0..blocks {
            if recorded {
                bytes.extend_from_slice(&read(image, at + i)?[..]);
            } else {
                bytes.resize(bytes.len() + DATA_SECTOR, 0);
            }
        }
    }
    bytes.resize(length as usize, 0);
    Some(bytes)
}

/// A file identifier, an OSTA CS0 d-string without its length byte:
/// compression 8 is a byte a character, 16 a big-endian UCS-2 unit.
fn name(id: &[u8]) -> Option<String> {
    let (&compression, chars) = id.split_first()?;
    match compression {
        8 => Some(chars.iter().map(|&c| c as char).collect()),
        16 => {
            let (units, _) = chars.as_chunks::<2>();
            let units: Vec<u16> = units.iter().map(|&u| u16::from_be_bytes(u)).collect();
            Some(String::from_utf16_lossy(&units))
        }
        _ => None,
    }
}

/// The entries of the directory whose File Entry is at `lba`, without
/// its parent and deleted entries.
pub fn read_directory(image: &CdImage, partition: Partition, lba: u32) -> Vec<UdfEntry> {
    let Some(dir) = file_entry(image, partition, lba) else {
        return Vec::new();
    };
    if !dir.is_dir || dir.length > MAX_DIRECTORY {
        return Vec::new();
    }
    // A sector that doesn't read ends the directory there.
    let bytes = match dir.data {
        Data::Embedded(bytes) => bytes,
        Data::Extents(ref extents) => {
            let mut bytes = Vec::new();
            'extents: for &(at, len, recorded) in extents {
                for i in 0..len.div_ceil(DATA_SECTOR as u32) {
                    if !recorded {
                        bytes.resize(bytes.len() + DATA_SECTOR, 0);
                        continue;
                    }
                    match read(image, at + i) {
                        Some(sector) => bytes.extend_from_slice(&sector[..]),
                        None => break 'extents,
                    }
                }
            }
            bytes.truncate(dir.length as usize);
            bytes
        }
    };
    let mut entries = Vec::new();
    let mut at = 0;
    while at + 38 <= bytes.len() {
        let fid = &bytes[at..];
        if le16(fid, 0) != TAG_FILE_ID {
            break;
        }
        let characteristics = fid[18];
        let id_len = fid[19] as usize;
        let use_len = le16(fid, 36) as usize;
        let len = (38 + use_len + id_len).next_multiple_of(4);
        at += len;
        // Bit 2 deleted, bit 3 the parent.
        if characteristics & 0x0C != 0 {
            continue;
        }
        let Some(id) = fid.get(38 + use_len..38 + use_len + id_len) else {
            break;
        };
        let Some(name) = name(id) else {
            continue;
        };
        let entry = partition.start + le32(fid, 24);
        let Some(file) = file_entry(image, partition, entry) else {
            continue;
        };
        let size = file.length.min(u32::MAX as u64) as u32;
        let (lba, size, scattered) = if file.is_dir || file.length == 0 {
            (entry, 0, None)
        } else if let Some(start) = file.data.contiguous(file.length) {
            (start, size, None)
        } else {
            let first = match &file.data {
                Data::Extents(extents) => extents.first().map_or(entry, |e| e.0),
                Data::Embedded(_) => entry,
            };
            (first, size, Some(file.data))
        };
        entries.push(UdfEntry {
            name,
            is_dir: file.is_dir,
            hidden: characteristics & 0x01 != 0,
            lba,
            size,
            date: file.date,
            scattered,
        });
    }
    entries
}
