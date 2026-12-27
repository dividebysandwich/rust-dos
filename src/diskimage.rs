//! Raw floppy and hard disk images: the sectors of a disk, one after the
//! other, as the BIOS reads them by cylinder, head and sector (INT 13h) and
//! the FAT driver reads them by number.
//!
//! A floppy's geometry comes from the image size, as DOSBox has it, or
//! from the tracks of an 86F image; a hard disk's from the mount options,
//! its partition table or boot sector.

use std::cell::{Cell, OnceCell, Ref, RefCell};
use crate::hostfs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::disk::DriveKind;
use crate::diskdelta::Delta;
use crate::d86f::D86f;
use crate::vhd::Vhd;

pub const SECTOR_SIZE: usize = 512;

/// INT 13h status codes.
pub const STATUS_BAD_COMMAND: u8 = 0x01;
pub const STATUS_WRITE_PROTECTED: u8 = 0x03;
pub const STATUS_SECTOR_NOT_FOUND: u8 = 0x04;
pub const STATUS_CRC_ERROR: u8 = 0x10;
pub const STATUS_CONTROLLER_FAILURE: u8 = 0x20;

/// Cylinders, heads and sectors per track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chs {
    pub cylinders: u32,
    pub heads: u32,
    pub sectors: u32,
}

impl Chs {
    pub fn total(&self) -> u64 {
        self.cylinders as u64 * self.heads as u64 * self.sectors as u64
    }
}

/// A floppy format: size in KB, geometry and the BIOS drive type INT 13h
/// AH=08h reports for it (1 = 360K, 2 = 1.2M, 3 = 720K, 4 = 1.44M,
/// 6 = 2.88M).
struct FloppyFormat {
    kb: u64,
    sectors: u32,
    heads: u32,
    cylinders: u32,
    bios_type: u8,
}

const fn format(kb: u64, sectors: u32, heads: u32, cylinders: u32, bios_type: u8) -> FloppyFormat {
    FloppyFormat { kb, sectors, heads, cylinders, bios_type }
}

/// DOSBox's table of floppy image sizes.
const FLOPPY_FORMATS: [FloppyFormat; 14] = [
    format(160, 8, 1, 40, 0),   // SS/DD 5.25"
    format(180, 9, 1, 40, 0),   // SS/DD 5.25"
    format(200, 10, 1, 40, 0),  // SS/DD 5.25" (booters)
    format(320, 8, 2, 40, 1),   // DS/DD 5.25"
    format(360, 9, 2, 40, 1),   // DS/DD 5.25"
    format(400, 10, 2, 40, 1),  // DS/DD 5.25" (booters)
    format(720, 9, 2, 80, 3),   // DS/DD 3.5"
    format(1200, 15, 2, 80, 2), // DS/HD 5.25"
    format(1440, 18, 2, 80, 4), // DS/HD 3.5"
    format(1520, 19, 2, 80, 2), // DS/HD 5.25" (XDF)
    format(1680, 21, 2, 80, 4), // DS/HD 3.5" (DMF)
    format(1720, 21, 2, 82, 4), // DS/HD 3.5" (DMF)
    format(1840, 23, 2, 80, 4), // DS/HD 3.5" (XDF)
    format(2880, 36, 2, 80, 6), // DS/ED 3.5"
];

/// The geometry and BIOS drive type of a floppy image of `bytes` bytes, if
/// it is one of the known sizes (or 1 KB over, as images with a little
/// extra data are).
pub fn floppy_geometry(bytes: u64) -> Option<(Chs, u8)> {
    let kb = bytes / 1024;
    FLOPPY_FORMATS.iter().find(|f| kb == f.kb || kb == f.kb + 1).map(|f| {
        (Chs { cylinders: f.cylinders, heads: f.heads, sectors: f.sectors }, f.bios_type)
    })
}

/// The BIOS drive type of a floppy with a geometry that isn't in the table.
fn floppy_type_of(chs: Chs) -> u8 {
    match chs.sectors {
        s if s >= 36 => 6,
        s if s >= 18 => 4,
        s if s >= 15 => 2,
        _ if chs.cylinders >= 80 => 3,
        _ => 1,
    }
}

/// What an image file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Cd,
    Floppy,
    HardDisk,
}

/// What kind of image `path` is. `requested` is the drive type the mount
/// asked for: CD-ROM and floppy force theirs, a hard disk (the default)
/// leaves it to the file. Like DOSBox, .iso, .cue and .bin are CDs (and
/// .chd), .vfd and .flp floppies (and 86F images), and other images are
/// floppies if their size is a floppy's.
/// The rest are hard disks when they start with a partition table or a boot
/// sector, and CDs when they hold an ISO 9660 volume.
pub fn detect(path: &Path, requested: DriveKind) -> Result<ImageKind, String> {
    if let Some(kind) = kind_by_name(path, requested) {
        return Ok(kind);
    }
    let mut file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let len = file.len().map_err(|e| e.to_string())?;
    let mut boot = [0u8; SECTOR_SIZE];
    let boot = file.read_exact(&mut boot).is_ok().then_some(&boot[..]);
    if crate::vhd::is_vhd(&file) {
        return Ok(ImageKind::HardDisk);
    }
    if boot.is_some_and(crate::d86f::is_86f) {
        return Ok(ImageKind::Floppy);
    }
    if let Some(kind) = kind_by_contents(len, boot) {
        return Ok(kind);
    }
    if crate::cdrom::image::CdImage::open(path).is_ok() {
        return Ok(ImageKind::Cd);
    }
    Err(format!("{} is not a floppy, hard disk or CD image", path.display()))
}

/// What kind of image `data` is, as `detect` finds for a file named `name`.
pub fn detect_memory(name: &str, data: &MemoryImage, requested: DriveKind) -> Result<ImageKind, String> {
    if let Some(kind) = kind_by_name(Path::new(name), requested) {
        return Ok(kind);
    }
    let mut boot = [0u8; SECTOR_SIZE];
    let boot = data.read_at(0, &mut boot).then_some(&boot[..]);
    if is_86f_memory(data) {
        return Ok(ImageKind::Floppy);
    }
    if let Some(kind) = kind_by_contents(data.len(), boot) {
        return Ok(kind);
    }
    if crate::cdrom::image::CdImage::probe(data) {
        return Ok(ImageKind::Cd);
    }
    Err(format!("{} is not a floppy, hard disk or CD image", name))
}

/// The extensions of CD images, in lower case. GOG's CD images are .gog
/// (the sectors) and .ins (the CUE sheet); Steam's releases of GOG's games
/// name the CUE sheet .inst. BloodNet from GOG names its sheet .bdn.
/// BlindWrite's descriptors are .b5t and .b6t, CloneCD's .ccd, Alcohol
/// 120%'s .mds.
pub const CD_EXTENSIONS: &[&str] = &[
    "iso", "cue", "bin", "gog", "ins", "inst", "bdn", "chd", "b5t", "b6t", "ccd", "mds",
];

/// The kind of image the drive type asked for or the file name's extension
/// says, if they do.
fn kind_by_name(path: &Path, requested: DriveKind) -> Option<ImageKind> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if requested == DriveKind::CdRom || CD_EXTENSIONS.contains(&ext.as_str()) {
        return Some(ImageKind::Cd);
    }
    if requested == DriveKind::Floppy || matches!(ext.as_str(), "vfd" | "flp" | "360" | "720" | "1200" | "1440" | "86f") {
        return Some(ImageKind::Floppy);
    }
    (ext == "vhd").then_some(ImageKind::HardDisk)
}

/// Whether the image held in memory is an 86F image.
fn is_86f_memory(data: &MemoryImage) -> bool {
    let mut magic = [0u8; 4];
    data.read_at(0, &mut magic) && crate::d86f::is_86f(&magic)
}

/// The kind of an image of `len` bytes that starts with `boot`, if its size
/// is a floppy's or it starts with a partition table or boot sector.
fn kind_by_contents(len: u64, boot: Option<&[u8]>) -> Option<ImageKind> {
    if floppy_geometry(len).is_some() {
        return Some(ImageKind::Floppy);
    }
    let boot = boot?;
    (Bpb::parse(boot).is_some() || partitions(boot, len / 512).is_some()).then_some(ImageKind::HardDisk)
}

/// The fields of a FAT boot sector's BIOS parameter block that tell where
/// things are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bpb {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub reserved_sectors: u16,
    pub fats: u8,
    pub root_entries: u16,
    pub total_sectors: u32,
    pub media: u8,
    /// FAT32's at 24h, the others' at 16h.
    pub sectors_per_fat: u32,
    pub sectors_per_track: u16,
    pub heads: u16,
    pub hidden_sectors: u32,
    /// The fields of a FAT32 BPB, which has them.
    pub fat32: Option<Fat32Bpb>,
}

/// The fields a FAT32 boot sector has after the DOS 3.31 BPB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fat32Bpb {
    /// Bit 7: only the FAT in bits 0-3 is in use, the others aren't
    /// mirrored.
    pub ext_flags: u16,
    pub root_cluster: u32,
    /// The sectors of the FSInfo sector and the boot sector's backup.
    pub fsinfo: u16,
    pub backup_boot: u16,
}

impl Bpb {
    /// The BPB of a boot sector, if it has a plausible one for a FAT12,
    /// FAT16 or FAT32 volume with 512-byte sectors. FAT32's has no root
    /// directory entries, no 16-bit sector counts and its FAT size at 24h,
    /// as DOSBox-X tells them apart.
    pub fn parse(boot: &[u8]) -> Option<Self> {
        if boot.len() < SECTOR_SIZE || !matches!(boot[0], 0xEB | 0xE9) {
            return None;
        }
        let word = |i: usize| u16::from_le_bytes([boot[i], boot[i + 1]]);
        let dword = |i: usize| u32::from_le_bytes([boot[i], boot[i + 1], boot[i + 2], boot[i + 3]]);
        let small_total = word(0x13);
        let fat32 = (word(0x11) == 0 && small_total == 0 && word(0x16) == 0).then(|| Fat32Bpb {
            ext_flags: word(0x28),
            root_cluster: dword(0x2C),
            fsinfo: word(0x30),
            backup_boot: word(0x32),
        });
        let bpb = Bpb {
            bytes_per_sector: word(0x0B),
            sectors_per_cluster: boot[0x0D],
            reserved_sectors: word(0x0E),
            fats: boot[0x10],
            root_entries: word(0x11),
            total_sectors: if small_total != 0 { small_total as u32 } else { dword(0x20) },
            media: boot[0x15],
            sectors_per_fat: if fat32.is_some() { dword(0x24) } else { word(0x16) as u32 },
            sectors_per_track: word(0x18),
            heads: word(0x1A),
            hidden_sectors: dword(0x1C),
            fat32,
        };
        let valid = bpb.bytes_per_sector as usize == SECTOR_SIZE
            && bpb.sectors_per_cluster.is_power_of_two()
            && bpb.reserved_sectors >= 1
            && (1..=2).contains(&bpb.fats)
            && (bpb.root_entries > 0 || fat32.is_some_and(|f| f.root_cluster >= 2))
            && bpb.sectors_per_fat > 0
            && bpb.total_sectors > 0
            && bpb.media >= 0xF0;
        valid.then_some(bpb)
    }
}

/// A primary partition table entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Partition {
    kind: u8,
    start: u64,
    sectors: u64,
    /// Heads and sectors per track as the partition's ending CHS tells them.
    end_heads: u32,
    end_sectors: u32,
}

/// The partitions of an MBR on a disk of `disk_sectors` sectors, if the
/// sector is one: the 55AAh signature and entries that fit on the disk.
fn partitions(mbr: &[u8], disk_sectors: u64) -> Option<Vec<Partition>> {
    if mbr.len() < SECTOR_SIZE || mbr[510] != 0x55 || mbr[511] != 0xAA {
        return None;
    }
    let mut found = Vec::new();
    for i in 0..4 {
        let e = &mbr[0x1BE + i * 16..0x1BE + (i + 1) * 16];
        let start = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as u64;
        let sectors = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as u64;
        if e[4] == 0 || sectors == 0 {
            continue;
        }
        // The boot flag is 00h or 80h, and the partition lies on the disk
        // (images are often cut a cylinder short).
        if e[0] & 0x7F != 0 || start == 0 || start >= disk_sectors {
            return None;
        }
        found.push(Partition {
            kind: e[4],
            start,
            sectors: sectors.min(disk_sectors - start),
            end_heads: e[5] as u32 + 1,
            end_sectors: (e[6] & 0x3F) as u32,
        });
    }
    (!found.is_empty()).then_some(found)
}

/// Bytes in each piece of an image held in memory.
pub const CHUNK: usize = 64 << 10;

/// The sectors of the largest disk that is hashed whole
/// (`DiskImage::as_mounted`): a floppy's. A hard disk would take seconds.
const HASHED_SECTORS: u64 = 2880 * 2;

/// The bytes of a disk or CD image held in memory, as the browser build
/// has its drives, in `CHUNK`-sized pieces. Only pieces with something
/// other than zeros take memory, so an empty hard disk takes next to none.
#[derive(Clone, Debug, Default)]
pub struct MemoryImage {
    len: u64,
    chunks: Vec<Option<Box<[u8]>>>,
}

impl MemoryImage {
    /// `len` bytes of zeros.
    pub fn new(len: u64) -> Self {
        Self { len, chunks: vec![None; len.div_ceil(CHUNK as u64) as usize] }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Pieces in the image, the last one maybe shorter than `CHUNK`.
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// The piece `index`, or None if it is zeros.
    pub fn chunk(&self, index: usize) -> Option<&[u8]> {
        self.chunks.get(index)?.as_deref()
    }

    /// Fill `buf` from byte `at` on. False if that runs past the end.
    pub fn read_at(&self, at: u64, buf: &mut [u8]) -> bool {
        if at.checked_add(buf.len() as u64).is_none_or(|end| end > self.len) {
            return false;
        }
        let mut done = 0;
        while done < buf.len() {
            let pos = at as usize + done;
            let (index, offset) = (pos / CHUNK, pos % CHUNK);
            let n = (CHUNK - offset).min(buf.len() - done);
            match &self.chunks[index] {
                Some(chunk) => buf[done..done + n].copy_from_slice(&chunk[offset..offset + n]),
                None => buf[done..done + n].fill(0),
            }
            done += n;
        }
        true
    }

    /// Put `data` at byte `at` on. False if that runs past the end.
    pub fn write_at(&mut self, at: u64, data: &[u8]) -> bool {
        if at.checked_add(data.len() as u64).is_none_or(|end| end > self.len) {
            return false;
        }
        let mut done = 0;
        while done < data.len() {
            let pos = at as usize + done;
            let (index, offset) = (pos / CHUNK, pos % CHUNK);
            let n = (CHUNK - offset).min(data.len() - done);
            let part = &data[done..done + n];
            let chunk_len = (self.len as usize - index * CHUNK).min(CHUNK);
            let chunk = &mut self.chunks[index];
            // Zeros where there are zeros already need no memory.
            if chunk.is_some() || part.iter().any(|&b| b != 0) {
                chunk.get_or_insert_with(|| vec![0; chunk_len].into_boxed_slice())[offset..offset + n].copy_from_slice(part);
            }
            done += n;
        }
        true
    }
}

impl From<Vec<u8>> for MemoryImage {
    fn from(data: Vec<u8>) -> Self {
        let mut image = Self::new(data.len() as u64);
        image.write_at(0, &data);
        image
    }
}

/// An image file: its bytes are the disk's, or it is a VHD or 86F image
/// of one.
pub(crate) enum ImageFile {
    Raw(File),
    Vhd(Box<Vhd>),
    D86f(Box<D86f>),
}

/// The file of the image at `path`, read only: a file, an image in an
/// archive (`win98.dosz/WIN98.VHD`), or the hard disk image an archive
/// holds (`disk::archive_hard_disk`), and where it is. An image in an
/// archive is served by a layer of its own, which must be kept while the
/// file is open.
pub(crate) fn open_file_read_only(path: &Path) -> Result<(File, PathBuf, Option<crate::hostfs::Layer>), String> {
    let error = |e: std::io::Error| format!("{}: {}", path.display(), e);
    let inside = match crate::archive::is_archive_name(path) && crate::hostfs::is_file(path) {
        true => Some((path.to_path_buf(), crate::disk::archive_hard_disk(path).ok_or("not a hard disk image")?)),
        false if crate::hostfs::exists(path) => None,
        false => crate::archive::split(path),
    };
    let Some((archive, inner)) = inside else {
        return Ok((File::open(path).map_err(error)?, path.to_path_buf(), None));
    };
    let archive = crate::hostfs::canonicalize(&archive).map_err(error)?;
    let stack = crate::archive::open(&archive)?;
    let overlay = crate::overlay::Overlay::new(Box::new(stack), None).map_err(error)?;
    #[allow(clippy::arc_with_non_send_sync)]
    let layer = crate::hostfs::add_layer(std::sync::Arc::new(overlay));
    let inner = layer.root().join(inner);
    Ok((File::open(&inner).map_err(error)?, inner, Some(layer)))
}

/// The image at `path` (`open_file_read_only`), with a differencing VHD's
/// parent, and the layer that serves it from an archive.
pub(crate) fn open_read_only(path: &Path) -> Result<(ImageFile, Option<crate::hostfs::Layer>), String> {
    let (file, at, layer) = open_file_read_only(path)?;
    Ok((ImageFile::new(file, &at)?, layer))
}

impl ImageFile {
    /// The image in `file`, which is at `path`.
    pub(crate) fn new(file: File, path: &Path) -> Result<Self, String> {
        let mut magic = [0u8; 4];
        let is_86f = {
            let mut f = &file;
            f.seek(SeekFrom::Start(0)).and_then(|_| f.read_exact(&mut magic)).is_ok() && crate::d86f::is_86f(&magic)
        };
        if is_86f {
            return D86f::open(file).map(|image| ImageFile::D86f(Box::new(image)));
        }
        match crate::vhd::is_vhd(&file) {
            true => Vhd::open_at(file, Some(path)).map(|vhd| ImageFile::Vhd(Box::new(vhd))),
            false => Ok(ImageFile::Raw(file)),
        }
    }

    /// The geometry an 86F image's tracks give the floppy in it.
    pub(crate) fn floppy_geometry(&self) -> Option<Chs> {
        match self {
            ImageFile::D86f(image) => Some(image.geometry()),
            _ => None,
        }
    }

    /// Whether the image says the disk is write-protected.
    pub(crate) fn write_protected(&self) -> bool {
        matches!(self, ImageFile::D86f(image) if image.write_protected())
    }

    /// What reading sector `lba` reports, if it doesn't read cleanly.
    fn sector_status(&self, lba: u64) -> Option<u8> {
        match self {
            ImageFile::D86f(image) => image.sector_status(lba),
            _ => None,
        }
    }

    /// The disk's size.
    pub(crate) fn len(&self) -> std::io::Result<u64> {
        match self {
            ImageFile::Raw(file) => file.len(),
            ImageFile::Vhd(vhd) => Ok(vhd.len()),
            ImageFile::D86f(image) => Ok(image.len()),
        }
    }

    /// The geometry the image file says the disk has, if it says one.
    pub(crate) fn geometry(&self) -> Option<Chs> {
        match self {
            ImageFile::Raw(_) => None,
            ImageFile::Vhd(vhd) => vhd.geometry(),
            ImageFile::D86f(image) => Some(image.geometry()),
        }
    }

    pub(crate) fn read_at(&self, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
        match self {
            ImageFile::Raw(file) => {
                let mut file = file;
                file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(buf))
            }
            ImageFile::Vhd(vhd) => vhd.read_at(at, buf),
            ImageFile::D86f(image) => image.read_at(at, buf),
        }
    }

    /// Have what was written to the image file on the disk.
    pub(crate) fn sync(&self) -> std::io::Result<()> {
        match self {
            ImageFile::Raw(file) => file.sync_all(),
            ImageFile::Vhd(image) => image.sync(),
            ImageFile::D86f(image) => image.sync(),
        }
    }

    pub(crate) fn write_at(&self, at: u64, data: &[u8]) -> std::io::Result<()> {
        match self {
            ImageFile::Raw(file) => {
                let mut file = file;
                file.seek(SeekFrom::Start(at)).and_then(|_| file.write_all(data))
            }
            ImageFile::Vhd(vhd) => vhd.write_at(at, data),
            ImageFile::D86f(image) => image.write_at(at, data),
        }
    }
}

/// Where the sectors of a disk image are.
enum Backing {
    File(ImageFile),
    /// In memory, and which `CHUNK`s were written since `take_written`
    /// last looked.
    Memory { data: RefCell<MemoryImage>, written: RefCell<Vec<bool>> },
    /// A file left as it is, with the changes in a delta file of their
    /// own.
    Delta(Box<Delta>),
}

/// A disk image: a file, or held in memory.
pub struct DiskImage {
    path: PathBuf,
    backing: Backing,
    sectors: u64,
    geometry: Chs,
    floppy: bool,
    bios_type: u8,
    writable: bool,
    /// Counts writes, so that what caches the disk's contents can tell
    /// when they changed underneath it.
    generation: Cell<u64>,
    /// What the machine wrote over since its last states, while a booted
    /// system runs (`keep_journal`).
    journal: RefCell<Option<Journal>>,
    /// The disk as a state file keeps it, for a load that goes back
    /// further than the journal (`offer_replacement`).
    replacement: RefCell<Option<SavedDisk>>,
    /// `as_mounted`'s hash, taken at the first write at the latest.
    as_mounted: OnceCell<Option<Vec<u8>>>,
}

/// A disk as a state file of the system booted from it keeps it, beside
/// the state file (`savestate::disks`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedDisk {
    /// A copy of all of the disk (`slot1.C.img`): of a disk written in
    /// place, or held in memory.
    Whole(PathBuf),
    /// The disk's changes over an image left as it is (`slot1.C.rdelta`),
    /// a copy of its delta file (`Delta::snapshot_to`). It goes back only
    /// over the same image, with its changes in a delta file again.
    Changes(PathBuf),
}

impl SavedDisk {
    pub fn path(&self) -> &Path {
        match self {
            SavedDisk::Whole(path) | SavedDisk::Changes(path) => path,
        }
    }
}

/// A checkpoint of a `Journal`, and each sector's contents before its
/// first write after it.
type Checkpoint = (u64, std::collections::HashMap<u64, Box<[u8]>>);

/// The contents of sectors before the machine wrote them, since each of
/// the checkpoints of its last states: what brings the disk back to how it
/// was at one of them (`DiskImage::revert_to`). A booted system's memory
/// holds what it read of its disks, so a state of it is only whole with
/// the disks as they were.
#[derive(Default)]
struct Journal {
    /// Oldest first: a checkpoint, and each sector's contents before its
    /// first write after it.
    entries: std::collections::VecDeque<Checkpoint>,
    bytes: usize,
}

/// The memory a disk's journal may take; its oldest checkpoints go first.
const JOURNAL_BUDGET: usize = 256 << 20;

/// Checkpoints are numbered across the disks and never again: from the
/// time the first was taken on, so a state file of another run can't have
/// the number of one of this run's.
static NEXT_CHECKPOINT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FIRST_CHECKPOINT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

fn next_checkpoint() -> u64 {
    let first = *FIRST_CHECKPOINT.get_or_init(|| (crate::hosttime::now().timestamp_micros() as u64) << 12);
    first + NEXT_CHECKPOINT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl std::fmt::Debug for DiskImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DiskImage({})", self.path.display())
    }
}

impl DiskImage {
    /// Open `path` as a floppy or hard disk image. `geometry` overrides the
    /// detected one. The image is written to unless `read_only` is set or
    /// the file can't be written, which makes the disk write-protected.
    pub fn open(path: &Path, floppy: bool, geometry: Option<Chs>, read_only: bool) -> Result<Self, String> {
        let error = |e: std::io::Error| format!("{}: {}", path.display(), e);
        let (file, writable) = if read_only {
            (File::open(path).map_err(error)?, false)
        } else {
            match OpenOptions::new().read(true).write(true).open(path) {
                Ok(file) => (file, true),
                Err(_) => (File::open(path).map_err(error)?, false),
            }
        };
        let file = ImageFile::new(file, path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let len = file.len().map_err(error)?;
        let writable = writable && !file.write_protected();
        Self::new(path, Backing::File(file), len, floppy, geometry, writable)
    }

    /// Open `path` as `open` does, with the changes going to the delta
    /// file `delta` (`diskdelta`) and the image left as it is.
    pub fn open_delta(path: &Path, delta: &Path, floppy: bool, geometry: Option<Chs>, read_only: bool) -> Result<Self, String> {
        let delta = Delta::open(path, delta, read_only)?;
        let (len, writable) = (delta.len(), delta.writable());
        Self::new(path, Backing::Delta(Box::new(delta)), len, floppy, geometry, writable)
    }

    /// The delta file the disk's changes go to, if they go to one.
    pub fn delta_path(&self) -> Option<&Path> {
        match &self.backing {
            Backing::Delta(delta) => Some(delta.path()),
            _ => None,
        }
    }

    /// A disk image held in memory, which `name` names in messages, as
    /// `open` makes of a file with those bytes.
    pub fn from_memory(
        name: &str,
        data: MemoryImage,
        floppy: bool,
        geometry: Option<Chs>,
        read_only: bool,
    ) -> Result<Self, String> {
        // An 86F image's sectors, which stay in memory.
        let (data, geometry, read_only) = match is_86f_memory(&data) {
            true => {
                let mut bytes = vec![0u8; data.len() as usize];
                data.read_at(0, &mut bytes);
                let image = D86f::parse(&bytes).map_err(|e| format!("{}: {}", name, e))?;
                let mut flat = vec![0u8; image.len() as usize];
                image.read_at(0, &mut flat).map_err(|e| format!("{}: {}", name, e))?;
                let protected = image.write_protected();
                (MemoryImage::from(flat), geometry.or(Some(image.geometry())), read_only || protected)
            }
            false => (data, geometry, read_only),
        };
        let len = data.len();
        let written = RefCell::new(vec![false; data.chunk_count()]);
        let backing = Backing::Memory { data: RefCell::new(data), written };
        Self::new(Path::new(name), backing, len, floppy, geometry, !read_only)
    }

    /// An empty hard disk of `bytes` bytes held in memory: a partition
    /// table with one FAT16 partition over the whole cylinders, formatted
    /// with the volume label `label`.
    pub fn blank_hard_disk(name: &str, bytes: u64, label: Option<&str>) -> Result<Self, String> {
        // Big enough for FAT16 with single-sector clusters.
        if bytes < 4 << 20 {
            return Err("The disk is too small".to_string());
        }
        Self::from_memory(name, MemoryImage::new(bytes), false, None, false)?.partitioned(label)
    }

    /// An empty hard disk of the geometry `chs` held in memory, as
    /// `blank_hard_disk` makes one.
    pub fn blank_hard_disk_chs(name: &str, chs: Chs, label: Option<&str>) -> Result<Self, String> {
        let bytes = chs.total() * SECTOR_SIZE as u64;
        Self::from_memory(name, MemoryImage::new(bytes), false, Some(chs), false)?.partitioned(label)
    }

    /// The disk with a partition table with one FAT16 partition over the
    /// whole cylinders, formatted.
    fn partitioned(self, label: Option<&str>) -> Result<Self, String> {
        let disk = self;
        let g = disk.geometry;
        let per_cylinder = g.heads as u64 * g.sectors as u64;
        let start = g.sectors as u64;
        let sectors = (g.cylinders as u64 * per_cylinder).min(disk.sectors) - start;
        // One partition from the second track to the end of the last whole
        // cylinder, FAT16 (06h), or FAT16 under 32 MB (04h).
        let chs = |lba: u64| {
            let (c, rest) = (lba / per_cylinder, lba % per_cylinder);
            let (h, s) = (rest / g.sectors as u64, rest % g.sectors as u64 + 1);
            let c = c.min(1023);
            [h as u8, (s as u8) | ((c >> 8) as u8) << 6, c as u8]
        };
        let mut mbr = [0u8; SECTOR_SIZE];
        let entry = &mut mbr[0x1BE..0x1CE];
        entry[0] = 0x80;
        entry[1..4].copy_from_slice(&chs(start));
        entry[4] = if sectors < 0x10000 { 0x04 } else { 0x06 };
        entry[5..8].copy_from_slice(&chs(start + sectors - 1));
        entry[8..12].copy_from_slice(&(start as u32).to_le_bytes());
        entry[12..16].copy_from_slice(&(sectors as u32).to_le_bytes());
        mbr[510] = 0x55;
        mbr[511] = 0xAA;
        disk.write(0, &mbr).map_err(|_| "Can't write the disk".to_string())?;
        crate::fat::format(&disk, start, sectors, label)?;
        Ok(disk)
    }

    fn new(path: &Path, backing: Backing, len: u64, floppy: bool, geometry: Option<Chs>, writable: bool) -> Result<Self, String> {
        let sectors = len / SECTOR_SIZE as u64;
        if sectors == 0 {
            return Err(format!("{} is empty", path.display()));
        }
        let mut disk = Self {
            path: path.to_path_buf(),
            backing,
            sectors,
            geometry: Chs { cylinders: 0, heads: 0, sectors: 0 },
            floppy,
            bios_type: 0,
            writable,
            generation: Cell::new(0),
            journal: RefCell::new(None),
            replacement: RefCell::new(None),
            as_mounted: OnceCell::new(),
        };
        let (geometry, bios_type) = if floppy {
            let stated = match &disk.backing {
                Backing::File(file) => file.floppy_geometry(),
                Backing::Delta(delta) => delta.base_floppy_geometry(),
                Backing::Memory { .. } => None,
            };
            match geometry.or(stated) {
                Some(chs) => (chs, floppy_type_of(chs)),
                None => floppy_geometry(len)
                    .ok_or_else(|| format!("{} is not the size of a floppy disk image", path.display()))?,
            }
        } else {
            let mut boot = [0u8; SECTOR_SIZE];
            disk.read_at(0, &mut boot).map_err(|e| format!("{}: {}", path.display(), e))?;
            let stated = match &disk.backing {
                Backing::File(file) => file.geometry(),
                Backing::Delta(delta) => delta.base_geometry(),
                Backing::Memory { .. } => None,
            };
            (geometry.unwrap_or_else(|| hard_disk_geometry(&boot, sectors, stated)), 0)
        };
        if geometry.heads == 0 || geometry.sectors == 0 || geometry.cylinders == 0 {
            return Err("Invalid disk geometry".to_string());
        }
        disk.geometry = geometry;
        disk.bios_type = bios_type;
        Ok(disk)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_floppy(&self) -> bool {
        self.floppy
    }

    pub fn geometry(&self) -> Chs {
        self.geometry
    }

    /// Sectors in the file.
    pub fn sectors(&self) -> u64 {
        self.sectors
    }

    /// The BIOS drive type of a floppy (0 for a hard disk).
    pub fn bios_type(&self) -> u8 {
        self.bios_type
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    pub fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// The bytes of an image held in memory.
    pub fn memory(&self) -> Option<Ref<'_, MemoryImage>> {
        match &self.backing {
            Backing::Memory { data, .. } => Some(data.borrow()),
            Backing::File(_) | Backing::Delta(_) => None,
        }
    }

    /// The `CHUNK`s of an image held in memory written since the last
    /// call, by number, for keeping a copy of the image up to date.
    pub fn take_written(&self) -> Vec<usize> {
        match &self.backing {
            Backing::Memory { written, .. } => written
                .borrow_mut()
                .iter_mut()
                .enumerate()
                .filter_map(|(i, w)| std::mem::take(w).then_some(i))
                .collect(),
            Backing::File(_) | Backing::Delta(_) => Vec::new(),
        }
    }

    /// The sector number of cylinder `c`, head `h`, sector `s` (from 1), if
    /// that is a sector of the geometry. Multi-sector transfers run on from
    /// there across heads and cylinders.
    pub fn chs_to_lba(&self, c: u32, h: u32, s: u32) -> Option<u64> {
        let g = self.geometry;
        if s == 0 || s > g.sectors || h >= g.heads {
            return None;
        }
        Some((c as u64 * g.heads as u64 + h as u64) * g.sectors as u64 + s as u64 - 1)
    }

    fn check(&self, lba: u64, len: usize) -> Result<(), u8> {
        let count = len.div_ceil(SECTOR_SIZE) as u64;
        if lba.checked_add(count).is_none_or(|end| end > self.sectors) {
            return Err(STATUS_SECTOR_NOT_FOUND);
        }
        Ok(())
    }

    /// Read `buf.len()` bytes from sector `lba` on.
    /// A sector that doesn't read cleanly (an 86F image's) is an error
    /// with what was read in `buf` all the same, as a BIOS has it.
    pub fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), u8> {
        self.check(lba, buf.len())?;
        self.read_at(lba * SECTOR_SIZE as u64, buf).map_err(|_| STATUS_CONTROLLER_FAILURE)?;
        match &self.backing {
            Backing::File(file) => {
                let count = buf.len().div_ceil(SECTOR_SIZE) as u64;
                (lba..lba + count).find_map(|sector| file.sector_status(sector)).map_or(Ok(()), Err)
            }
            _ => Ok(()),
        }
    }

    fn read_at(&self, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
        match &self.backing {
            Backing::File(file) => file.read_at(at, buf),
            Backing::Memory { data, .. } => match data.borrow().read_at(at, buf) {
                true => Ok(()),
                false => Err(std::io::ErrorKind::UnexpectedEof.into()),
            },
            Backing::Delta(delta) => delta.read_at(at, buf),
        }
    }

    /// Write `data` from sector `lba` on.
    pub fn write(&self, lba: u64, data: &[u8]) -> Result<(), u8> {
        if !self.writable {
            return Err(STATUS_WRITE_PROTECTED);
        }
        self.check(lba, data.len())?;
        self.note_writes(lba, data.len().div_ceil(SECTOR_SIZE) as u64);
        self.write_at(lba * SECTOR_SIZE as u64, data)
    }

    /// Keep what each sector held before its first write since the last
    /// checkpoint, if there is a journal with one.
    fn note_writes(&self, lba: u64, count: u64) {
        let mut guard = self.journal.borrow_mut();
        let Some(journal) = guard.as_mut() else { return };
        let Some((_, sectors)) = journal.entries.back_mut() else { return };
        for sector in lba..lba + count {
            if sectors.contains_key(&sector) {
                continue;
            }
            let mut old = vec![0u8; SECTOR_SIZE].into_boxed_slice();
            if self.read_at(sector * SECTOR_SIZE as u64, &mut old).is_ok() {
                sectors.insert(sector, old);
                journal.bytes += SECTOR_SIZE;
            }
        }
        while journal.bytes > JOURNAL_BUDGET && journal.entries.len() > 1 {
            if let Some((_, gone)) = journal.entries.pop_front() {
                journal.bytes -= gone.len() * SECTOR_SIZE;
            }
        }
    }

    /// Keep a journal of the writes from the next checkpoint on (the one
    /// kept, if there is one), or none.
    pub fn keep_journal(&self, on: bool) {
        let mut journal = self.journal.borrow_mut();
        match on {
            true => {
                journal.get_or_insert_with(Journal::default);
            }
            false => *journal = None,
        }
    }

    /// A checkpoint of the disk as it is, if it keeps a journal: the
    /// number `revert_to` brings it back to this point with.
    pub fn checkpoint(&self) -> Option<u64> {
        let mut guard = self.journal.borrow_mut();
        let journal = guard.as_mut()?;
        let id = next_checkpoint();
        journal.entries.push_back((id, Default::default()));
        Some(id)
    }

    /// Whether the disk keeps a journal.
    pub fn journaling(&self) -> bool {
        self.journal.borrow().is_some()
    }

    /// Whether the journal still reaches back to checkpoint `id`, or the
    /// disk as it was then is offered.
    pub fn has_checkpoint(&self, id: u64) -> bool {
        self.replacement.borrow().is_some() || self.journal.borrow().as_ref().is_some_and(|j| j.entries.iter().any(|(c, _)| *c == id))
    }

    /// Offer the disk as the state file being loaded keeps it, to take
    /// the disk back further than the journal goes, or take the offer
    /// back.
    pub fn offer_replacement(&self, saved: Option<SavedDisk>) {
        if saved.is_some() {
            self.keep_journal(true);
        }
        *self.replacement.borrow_mut() = saved;
    }

    /// Write the disk as it is beside a state file of the system booted
    /// from it: its changes to `changes` if they go to a delta file, over
    /// an image left as it is, and otherwise a copy of all of it to
    /// `whole`. Returns what was written.
    pub fn save(&self, whole: &Path, changes: &Path) -> Result<SavedDisk, String> {
        match &self.backing {
            Backing::Delta(delta) => {
                delta.snapshot_to(changes)?;
                Ok(SavedDisk::Changes(changes.to_path_buf()))
            }
            _ => {
                self.copy_to(whole)?;
                Ok(SavedDisk::Whole(whole.to_path_buf()))
            }
        }
    }

    /// Whether the disk is held in memory, so that nothing on the host
    /// changes with it.
    pub fn in_memory(&self) -> bool {
        matches!(self.backing, Backing::Memory { .. })
    }

    /// A hash of all of the disk as it was mounted, which a state keeps of
    /// a floppy image it was written over, to know a copy of the image by.
    /// None for other disks.
    pub fn as_mounted(&self) -> Option<Vec<u8>> {
        let small = self.sectors <= HASHED_SECTORS;
        if !small || !matches!(self.backing, Backing::File(_)) {
            return None;
        }
        self.as_mounted.get_or_init(|| self.hash().ok()).clone()
    }

    /// A hash of all of the disk as it is.
    fn hash(&self) -> std::io::Result<Vec<u8>> {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        let mut buf = vec![0u8; CHUNK];
        let (mut at, end) = (0, self.sectors * SECTOR_SIZE as u64);
        while at < end {
            let n = (end - at).min(CHUNK as u64) as usize;
            self.read_at(at, &mut buf[..n])?;
            hash.update(&buf[..n]);
            at += n as u64;
        }
        Ok(hash.finalize().to_vec())
    }

    /// Whether a state's `saved` can go into this disk without a loss,
    /// though it isn't of the file that this one writes to: the disk has
    /// the same contents already, those that the state's image was mounted
    /// with (`mounted`, from `as_mounted`), or a delta file without
    /// changes. The disks of one set have the same size, and often the same
    /// label and serial number, so these don't count.
    pub fn is_copy_of(&self, saved: &SavedDisk, mounted: Option<&[u8]>) -> bool {
        if self.is_as_saved(saved) {
            return true;
        }
        if let Backing::Delta(delta) = &self.backing {
            return delta.is_empty();
        }
        let small = self.sectors <= HASHED_SECTORS;
        small && mounted.is_some_and(|hash| self.hash().is_ok_and(|now| now == hash))
    }

    /// Whether a state's changes are of this disk's own delta file, which
    /// may have been moved since.
    pub fn is_delta_of(&self, saved: &SavedDisk) -> bool {
        match (&self.backing, saved) {
            (Backing::Delta(delta), SavedDisk::Changes(path)) => delta.is_of(path),
            _ => false,
        }
    }

    /// Whether the disk has the contents already that a state has of it:
    /// a whole copy, or for a delta file that can't be written the changes.
    pub fn is_as_saved(&self, saved: &SavedDisk) -> bool {
        let copy = match (saved, &self.backing) {
            (SavedDisk::Whole(copy), _) => copy,
            (SavedDisk::Changes(changes), Backing::Delta(delta)) => {
                return delta.has_contents_of(changes);
            }
            (SavedDisk::Changes(_), _) => return false,
        };
        let same = || -> std::io::Result<bool> {
            let mut source = File::open(copy)?;
            if source.len()?.div_ceil(SECTOR_SIZE as u64) != self.sectors {
                return Ok(false);
            }
            let (mut theirs, mut ours) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
            let mut at = 0u64;
            loop {
                let n = source.read(&mut theirs)?;
                if n == 0 {
                    return Ok(true);
                }
                self.read_at(at, &mut ours[..n])?;
                if ours[..n] != theirs[..n] {
                    return Ok(false);
                }
                at += n as u64;
            }
        };
        same().unwrap_or(false)
    }

    /// Whether `saved` can go back into this disk (`revert_to`), and if it
    /// can't, why: a whole copy must be the disk's size, and changes must
    /// be over this disk's image, which must have its changes in a delta
    /// file too, one that can be written or has the same.
    pub fn check_saved(&self, saved: &SavedDisk) -> Result<(), String> {
        match (saved, &self.backing) {
            (SavedDisk::Whole(copy), _) => {
                let len = crate::hostfs::metadata(copy)
                    .map_err(|e| format!("{}: {}", copy.display(), e))?
                    .len;
                match len.div_ceil(SECTOR_SIZE as u64) == self.sectors {
                    true => Ok(()),
                    false => Err(format!(
                        "{} isn't the size of the state's copy of it ({})",
                        self.path.display(),
                        copy.display()
                    )),
                }
            }
            (SavedDisk::Changes(changes), Backing::Delta(delta)) => {
                delta.check_snapshot(changes)?;
                match delta.writable() || delta.has_contents_of(changes) {
                    true => Ok(()),
                    false => Err(format!(
                        "the state's changes of the disk ({}) can't go into {}, which can't be \
                         written",
                        changes.display(),
                        delta.path().display()
                    )),
                }
            }
            (SavedDisk::Changes(changes), _) => Err(format!(
                "the state keeps the disk as its changes ({}) over an image left as it is{}, \
                 and {} is written in place: mount the image without -inplace, so that its \
                 changes go to a delta file",
                changes.display(),
                crate::diskdelta::base_named_in(changes)
                    .map(|p| format!(" ({})", p.display()))
                    .unwrap_or_default(),
                self.path.display()
            )),
        }
    }

    /// Write a copy of the disk as it is to `dest`, for a state file of
    /// the system booted from it.
    pub fn copy_to(&self, dest: &Path) -> Result<(), String> {
        let error = |e: std::io::Error| format!("{}: {}", dest.display(), e);
        let partial = dest.with_extension("partial");
        match &self.backing {
            Backing::File(ImageFile::Raw(_)) => {
                hostfs::copy(&self.path, &partial).map_err(error)?;
            }
            Backing::Memory { data, .. } => {
                // Pieces of zeros are holes in the file where it can have
                // them: a big disk made in memory is mostly empty.
                let data = data.borrow();
                let mut out = File::create(&partial).map_err(error)?;
                for index in 0..data.chunk_count() {
                    if let Some(chunk) = data.chunk(index) {
                        out.seek(SeekFrom::Start((index * CHUNK) as u64)).map_err(error)?;
                        out.write_all(chunk).map_err(error)?;
                    }
                }
                out.set_len(data.len()).map_err(error)?;
            }
            Backing::Delta(_) | Backing::File(ImageFile::Vhd(_) | ImageFile::D86f(_)) => {
                // The disk as the machine sees it, holes for zeros.
                let len = self.sectors * SECTOR_SIZE as u64;
                let mut out = File::create(&partial).map_err(error)?;
                let mut buf = vec![0u8; CHUNK];
                let mut at = 0;
                while at < len {
                    let n = (len - at).min(CHUNK as u64) as usize;
                    self.read_at(at, &mut buf[..n]).map_err(error)?;
                    if buf[..n].iter().any(|&b| b != 0) {
                        out.seek(SeekFrom::Start(at)).map_err(error)?;
                        out.write_all(&buf[..n]).map_err(error)?;
                    }
                    at += n as u64;
                }
                out.set_len(len).map_err(error)?;
            }
        }
        std::fs::rename(&partial, dest).map_err(error)
    }

    /// Make the disk what the state file being loaded keeps of it.
    fn replace_from(&self, saved: &SavedDisk) -> Result<(), String> {
        let copy = match saved {
            SavedDisk::Whole(copy) => copy,
            SavedDisk::Changes(changes) => {
                let Backing::Delta(delta) = &self.backing else {
                    // Which says why the changes can't go into it.
                    return self.check_saved(saved);
                };
                self.generation.set(self.generation.get() + 1);
                return delta.restore(changes);
            }
        };
        let error = |e: std::io::Error| format!("{}: {}", copy.display(), e);
        let mut source = File::open(copy).map_err(error)?;
        let len = source.len().map_err(error)?;
        if len.div_ceil(SECTOR_SIZE as u64) != self.sectors {
            return Err(format!("{} isn't the size of the disk", copy.display()));
        }
        self.generation.set(self.generation.get() + 1);
        // Only what differs: a file that has it all stays untouched, and a
        // delta doesn't get all of the disk.
        let mut buf = vec![0u8; CHUNK];
        let mut now = vec![0u8; CHUNK];
        let mut at = 0u64;
        loop {
            let n = source.read(&mut buf).map_err(error)?;
            if n == 0 {
                break;
            }
            if self.read_at(at, &mut now[..n]).is_err() || now[..n] != buf[..n] {
                self.write_at(at, &buf[..n])
                    .map_err(|_| format!("{}: can't be written", self.path.display()))?;
            }
            at += n as u64;
        }
        Ok(())
    }

    /// Put back what the sectors written since checkpoint `id` held then,
    /// the newest writes' first, so the contents at the checkpoint win.
    /// The checkpoints after it are gone; the disk is at `id` again. A
    /// checkpoint the journal doesn't reach is the offered copy's.
    pub fn revert_to(&self, id: u64) -> Result<(), String> {
        let mut guard = self.journal.borrow_mut();
        let journal = guard.as_mut().ok_or("the disk keeps no journal")?;
        let replacement = self.replacement.borrow_mut().take();
        let Some(at) = journal.entries.iter().position(|(c, _)| *c == id) else {
            let copy = replacement.ok_or("the disk changed since")?;
            self.replace_from(&copy)?;
            *journal = Journal::default();
            journal.entries.push_back((id, Default::default()));
            return Ok(());
        };
        while journal.entries.len() > at {
            let (_, sectors) = journal.entries.pop_back().expect("an entry");
            for (sector, old) in sectors {
                journal.bytes -= SECTOR_SIZE;
                self.write_at(sector * SECTOR_SIZE as u64, &old).map_err(|_| "the disk can't be written")?;
            }
        }
        journal.entries.push_back((id, Default::default()));
        Ok(())
    }

    fn write_at(&self, at: u64, data: &[u8]) -> Result<(), u8> {
        // As long as the disk is as it was mounted.
        self.as_mounted();
        self.generation.set(self.generation.get() + 1);
        match &self.backing {
            Backing::File(file) => file.write_at(at, data).map_err(|_| STATUS_CONTROLLER_FAILURE),
            Backing::Memory { data: image, written } => {
                if !image.borrow_mut().write_at(at, data) {
                    return Err(STATUS_SECTOR_NOT_FOUND);
                }
                if !data.is_empty() {
                    let at = at as usize;
                    written.borrow_mut()[at / CHUNK..=(at + data.len() - 1) / CHUNK].fill(true);
                }
                Ok(())
            }
            Backing::Delta(delta) => delta.write_at(at, data).map_err(|_| STATUS_CONTROLLER_FAILURE),
        }
    }

    /// Where the FAT volume on the disk is: (first sector, sectors). A
    /// floppy is one volume; a hard disk is a volume from its boot sector
    /// on, or has one in its first FAT12/16 primary partition, or else its
    /// first FAT32 one.
    pub fn fat_volume(&self) -> Result<(u64, u64), String> {
        let mut boot = [0u8; SECTOR_SIZE];
        self.read(0, &mut boot).map_err(|_| "Can't read the boot sector".to_string())?;
        if self.floppy || Bpb::parse(&boot).is_some() {
            return Ok((0, self.sectors));
        }
        let parts = partitions(&boot, self.sectors).ok_or("No partition table or boot sector")?;
        let fat = [[0x01, 0x04, 0x06, 0x0E].as_slice(), &[0x0B, 0x0C]];
        fat.iter()
            .find_map(|kinds| parts.iter().find(|p| kinds.contains(&p.kind)))
            .map(|p| (p.start, p.sectors))
            .ok_or_else(|| "No FAT partition".to_string())
    }
}

/// A hard disk's geometry from its first sector: the heads and sectors
/// per track its partitions end on, or its boot sector's, or what the
/// image file states, or 16 heads of 63 sectors. The cylinders are what
/// the image holds.
fn hard_disk_geometry(boot: &[u8], sectors: u64, stated: Option<Chs>) -> Chs {
    let default = stated.map_or((16, 63), |chs| (chs.heads, chs.sectors));
    let (heads, per_track) = match (Bpb::parse(boot), partitions(boot, sectors)) {
        (Some(bpb), _) if bpb.heads > 0 && (1..=63).contains(&bpb.sectors_per_track) => {
            (bpb.heads as u32, bpb.sectors_per_track as u32)
        }
        (_, Some(parts)) => parts
            .iter()
            .find(|p| (1..=63).contains(&p.end_sectors) && p.end_heads > 1)
            .map_or(default, |p| (p.end_heads, p.end_sectors)),
        _ => default,
    };
    let cylinders = (sectors / (heads as u64 * per_track as u64)).clamp(1, u32::MAX as u64) as u32;
    Chs { cylinders, heads, sectors: per_track }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = crate::test_dir::path("diskimage");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn boot_sector(total: u16, spt: u16, heads: u16) -> Vec<u8> {
        let mut boot = vec![0u8; SECTOR_SIZE];
        boot[0] = 0xEB;
        boot[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        boot[0x0D] = 1;
        boot[0x0E] = 1;
        boot[0x10] = 2;
        boot[0x11..0x13].copy_from_slice(&224u16.to_le_bytes());
        boot[0x13..0x15].copy_from_slice(&total.to_le_bytes());
        boot[0x15] = 0xF0;
        boot[0x16] = 9;
        boot[0x18..0x1A].copy_from_slice(&spt.to_le_bytes());
        boot[0x1A..0x1C].copy_from_slice(&heads.to_le_bytes());
        boot[510] = 0x55;
        boot[511] = 0xAA;
        boot
    }

    /// A booted system's disk goes back to how it was at a state's
    /// checkpoint, whatever was written after it, and again after that.
    #[test]
    fn the_journal_reverts_writes_since_a_checkpoint() {
        let path = scratch("journal.img", &boot_sector(2880, 18, 2).into_iter().chain(vec![0u8; 2879 * SECTOR_SIZE]).collect::<Vec<_>>());
        let disk = DiskImage::open(&path, true, None, false).unwrap();
        let sector = |fill: u8| vec![fill; SECTOR_SIZE];
        let read = |lba: u64| {
            let mut buf = vec![0u8; SECTOR_SIZE];
            disk.read(lba, &mut buf).unwrap();
            buf[0]
        };
        assert_eq!(disk.checkpoint(), None, "no journal");
        disk.keep_journal(true);
        disk.write(5, &sector(0xAA)).unwrap();
        let first = disk.checkpoint().unwrap();
        disk.write(5, &[sector(0xBB), sector(0xCC)].concat()).unwrap();
        let second = disk.checkpoint().unwrap();
        disk.write(5, &sector(0xDD)).unwrap();
        disk.revert_to(second).unwrap();
        assert_eq!((read(5), read(6)), (0xBB, 0xCC));
        disk.revert_to(first).unwrap();
        assert_eq!((read(5), read(6)), (0xAA, 0x00));
        assert!(!disk.has_checkpoint(second), "the later checkpoints are gone");
        disk.write(5, &sector(0xEE)).unwrap();
        disk.revert_to(first).unwrap();
        assert_eq!(read(5), 0xAA);
        assert!(disk.revert_to(second).is_err());
    }

    /// Over a delta file, a state's checkpoints and copies of the disk
    /// take it back as over the image itself, and the image stays.
    #[test]
    fn states_over_a_delta() {
        let floppy: Vec<u8> = boot_sector(2880, 18, 2).into_iter().chain(vec![0u8; 2879 * SECTOR_SIZE]).collect();
        let path = scratch("delta-base.img", &floppy);
        let delta = path.with_extension("rdelta");
        let _ = std::fs::remove_file(&delta);
        let disk = DiskImage::open_delta(&path, &delta, true, None, false).unwrap();
        let read = |disk: &DiskImage, lba: u64| {
            let mut buf = vec![0u8; SECTOR_SIZE];
            disk.read(lba, &mut buf).unwrap();
            buf[0]
        };
        disk.keep_journal(true);
        disk.write(5, &[0xAA; SECTOR_SIZE]).unwrap();
        let first = disk.checkpoint().unwrap();
        let copy = path.with_extension("copy");
        disk.copy_to(&copy).unwrap();
        disk.write(5, &[0xBB; SECTOR_SIZE]).unwrap();
        disk.write(2000, &[0xCC; SECTOR_SIZE]).unwrap();
        disk.revert_to(first).unwrap();
        assert_eq!((read(&disk, 5), read(&disk, 2000)), (0xAA, 0));
        // Further back than the journal: from the copy.
        disk.write(7, &[0xDD; SECTOR_SIZE]).unwrap();
        disk.keep_journal(false);
        disk.offer_replacement(Some(SavedDisk::Whole(copy.clone())));
        disk.revert_to(first).unwrap();
        assert_eq!((read(&disk, 5), read(&disk, 7)), (0xAA, 0));
        assert_eq!(std::fs::read(&path).unwrap(), floppy, "the image as it was");
        assert_eq!(std::fs::read(&copy).unwrap()[5 * SECTOR_SIZE], 0xAA);
    }

    #[test]
    fn floppy_sizes() {
        let (chs, kind) = floppy_geometry(1_474_560).unwrap();
        assert_eq!((chs.cylinders, chs.heads, chs.sectors, kind), (80, 2, 18, 4));
        assert_eq!(floppy_geometry(737_280).unwrap().1, 3);
        assert_eq!(floppy_geometry(368_640).unwrap().0.sectors, 9);
        // 1 KB of extra data is fine, more isn't.
        assert!(floppy_geometry(1_474_560 + 1024).is_some());
        assert!(floppy_geometry(1_474_560 + 4096).is_none());
        assert!(floppy_geometry(10 * 1024 * 1024).is_none());
    }

    #[test]
    fn chs_numbering() {
        let path = scratch("chs.img", &vec![0u8; 737_280]);
        let disk = DiskImage::open(&path, true, None, false).unwrap();
        assert_eq!(disk.geometry(), Chs { cylinders: 80, heads: 2, sectors: 9 });
        assert_eq!(disk.chs_to_lba(0, 0, 1), Some(0));
        assert_eq!(disk.chs_to_lba(0, 1, 1), Some(9));
        assert_eq!(disk.chs_to_lba(1, 0, 3), Some(20));
        assert_eq!(disk.chs_to_lba(0, 0, 0), None);
        assert_eq!(disk.chs_to_lba(0, 0, 10), None);
        assert_eq!(disk.chs_to_lba(0, 2, 1), None);
    }

    #[test]
    fn reads_and_writes_sectors() {
        let path = scratch("rw.img", &vec![0u8; 368_640]);
        let disk = DiskImage::open(&path, true, None, false).unwrap();
        let generation = disk.generation();
        disk.write(3, &[0xAB; 1024]).unwrap();
        assert!(disk.generation() > generation);
        let mut buf = [0u8; 512];
        disk.read(4, &mut buf).unwrap();
        assert_eq!(buf, [0xAB; 512]);
        assert_eq!(disk.read(720, &mut buf), Err(STATUS_SECTOR_NOT_FOUND));
        assert_eq!(disk.write(719, &[0; 1024]), Err(STATUS_SECTOR_NOT_FOUND));
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[3 * 512..5 * 512], &[0xAB; 1024][..]);

        let ro = DiskImage::open(&path, true, None, true).unwrap();
        assert!(!ro.writable());
        assert_eq!(ro.write(0, &[0; 512]), Err(STATUS_WRITE_PROTECTED));
    }

    #[test]
    fn disks_held_in_memory() {
        let disk = DiskImage::blank_hard_disk("C.IMG", 8 << 20, Some("RUSTDOS")).unwrap();
        assert!(!disk.is_floppy() && disk.writable());
        // Only the partition table, the boot sector, the FATs and the root
        // directory's label take memory: the first two pieces.
        let used = |disk: &DiskImage| {
            let memory = disk.memory().unwrap();
            (0..memory.chunk_count()).filter(|&i| memory.chunk(i).is_some()).count()
        };
        assert_eq!(used(&disk), 2);
        let g = disk.geometry();
        assert_eq!((g.heads, g.sectors), (16, 63));
        // One partition from the second track to the last whole cylinder.
        let (start, sectors) = disk.fat_volume().unwrap();
        assert_eq!((start, start + sectors), (63, g.cylinders as u64 * 16 * 63));
        let kind = detect_memory("C.IMG", &disk.memory().unwrap(), DriveKind::HardDisk);
        assert_eq!(kind, Ok(ImageKind::HardDisk));
        assert!(DiskImage::blank_hard_disk("C.IMG", 1 << 20, None).is_err());

        // Formatting wrote the partition table; writes are counted once.
        assert_eq!(disk.take_written().first(), Some(&0));
        assert!(disk.take_written().is_empty());
        disk.write(300, &[0xAB; 1024]).unwrap();
        assert_eq!(disk.take_written(), [300 * SECTOR_SIZE / CHUNK]);
        assert_eq!(used(&disk), 3);
        // Zeros where there are zeros take no memory.
        disk.write(disk.sectors() - 2, &[0; 1024]).unwrap();
        disk.write(299, &[0; 1024]).unwrap();
        assert_eq!(used(&disk), 3);
        let mut buf = [0u8; 512];
        disk.read(301, &mut buf).unwrap();
        assert_eq!(buf, [0xAB; 512]);
        assert_eq!(disk.read(disk.sectors(), &mut buf), Err(STATUS_SECTOR_NOT_FOUND));

        let floppy = DiskImage::from_memory("A.IMG", MemoryImage::new(737_280), true, None, true).unwrap();
        assert_eq!(floppy.geometry(), Chs { cylinders: 80, heads: 2, sectors: 9 });
        assert_eq!(floppy.write(0, &[0; 512]), Err(STATUS_WRITE_PROTECTED));
        assert_eq!(detect_memory("A.IMG", &floppy.memory().unwrap(), DriveKind::HardDisk), Ok(ImageKind::Floppy));
        assert!(detect_memory("junk.dat", &vec![1; 5000].into(), DriveKind::HardDisk).is_err());

        // Pieces cut across, and a short last one.
        let mut image = MemoryImage::new(CHUNK as u64 * 2 + 100);
        assert!(image.write_at(CHUNK as u64 - 2, &[1, 2, 3, 4]));
        assert!(image.write_at(CHUNK as u64 * 2 + 98, &[5, 6]));
        assert!(!image.write_at(CHUNK as u64 * 2 + 99, &[7, 8]));
        let mut buf = [9u8; 6];
        assert!(image.read_at(CHUNK as u64 - 3, &mut buf));
        assert_eq!(buf, [0, 1, 2, 3, 4, 0]);
        assert_eq!(image.chunk(2).map(<[u8]>::len), Some(100));
        assert!(!image.read_at(CHUNK as u64 * 2 + 99, &mut buf));
    }

    #[test]
    fn detects_the_kind_of_image() {
        let floppy = scratch("f.img", &vec![0u8; 1_474_560]);
        assert_eq!(detect(&floppy, DriveKind::HardDisk), Ok(ImageKind::Floppy));
        assert_eq!(detect(&floppy, DriveKind::CdRom), Ok(ImageKind::Cd));
        assert_eq!(detect(Path::new("x.iso"), DriveKind::HardDisk), Ok(ImageKind::Cd));
        assert_eq!(detect(Path::new("x.flp"), DriveKind::HardDisk), Ok(ImageKind::Floppy));

        let mut disk = vec![0u8; 16 * 63 * 512 * 4];
        disk[..512].copy_from_slice(&boot_sector(4032, 63, 16));
        let bare = scratch("bare.img", &disk);
        assert_eq!(detect(&bare, DriveKind::HardDisk), Ok(ImageKind::HardDisk));

        let junk = scratch("junk.img", &vec![0x11u8; 100_000]);
        assert!(detect(&junk, DriveKind::HardDisk).is_err());
    }

    #[test]
    fn floppies_in_86f_images() {
        use crate::d86f::{encode, EncodeOptions};
        let chs = Chs { cylinders: 80, heads: 2, sectors: 9 };
        let flat: Vec<u8> = (0..chs.total() as usize * SECTOR_SIZE).map(|i| (i / SECTOR_SIZE) as u8 ^ i as u8).collect();
        let mut bytes = encode(&flat, chs, EncodeOptions::default());
        // Damage the data field of the last sector of cylinder 0, head 0.
        let field = crate::d86f::D86f::parse(&bytes).unwrap().data_field_at(8).unwrap();
        bytes[field + 64] ^= 0x04;
        let mut sector = [0u8; SECTOR_SIZE];

        let path = scratch("disk.dat", &bytes);
        assert_eq!(detect(&path, DriveKind::HardDisk), Ok(ImageKind::Floppy));
        assert_eq!(detect(Path::new("x.86f"), DriveKind::HardDisk), Ok(ImageKind::Floppy));
        let image = DiskImage::open(&path, true, None, false).unwrap();
        assert_eq!((image.geometry(), image.bios_type(), image.writable()), (chs, 3, true));
        let mut buf = vec![0u8; 9 * 512];
        assert_eq!(image.read(0, &mut buf), Err(STATUS_CRC_ERROR));
        assert_eq!(buf[..8 * 512], flat[..8 * 512]);
        assert_eq!(image.read(9, &mut buf), Ok(()));
        assert_eq!(buf[..], flat[9 * 512..18 * 512]);

        // Writes go into the image, and mend the sector.
        image.write(8, &[0xAB; 512]).unwrap();
        image.write(100, &[0xCD; 1024]).unwrap();
        drop(image);
        let image = DiskImage::open(&path, true, None, false).unwrap();
        assert_eq!(image.read(0, &mut buf), Ok(()));
        assert_eq!(buf[8 * 512..], [0xAB; 512]);
        let mut two = [0u8; 1024];
        image.read(100, &mut two).unwrap();
        assert_eq!(two, [0xCD; 1024]);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), bytes.len() as u64);

        // Over a delta, and held in memory.
        let delta = crate::test_dir::path("diskimage").join("disk.rdelta");
        let over = DiskImage::open_delta(&path, &delta, true, None, false).unwrap();
        assert_eq!(over.geometry(), chs);
        over.write(5, &[0xEE; 512]).unwrap();
        over.read(5, &mut sector).unwrap();
        assert_eq!(sector, [0xEE; 512]);
        let memory = DiskImage::from_memory("disk.86f", MemoryImage::from(std::fs::read(&path).unwrap()), true, None, false).unwrap();
        assert_eq!((memory.geometry(), memory.sectors()), (chs, chs.total()));
        memory.read(100, &mut two).unwrap();
        assert_eq!(two, [0xCD; 1024]);
        let data = MemoryImage::from(std::fs::read(&path).unwrap());
        assert_eq!(detect_memory("disk.dat", &data, DriveKind::HardDisk), Ok(ImageKind::Floppy));

        // The write-protect flag.
        let protected = scratch("protected.86f", &encode(&flat, chs, EncodeOptions { write_protect: true, ..Default::default() }));
        let image = DiskImage::open(&protected, true, None, false).unwrap();
        assert!(!image.writable());
        assert_eq!(image.write(0, &[0; 512]), Err(STATUS_WRITE_PROTECTED));
    }

    #[test]
    fn hard_disks_find_their_fat_partition() {
        // 4 cylinders of 4 heads x 17 sectors, one FAT16 partition from
        // sector 17 ending on cylinder 3, head 3, sector 17.
        let sectors = 4 * 4 * 17;
        let mut disk = vec![0u8; sectors * 512];
        let e = 0x1BE;
        disk[e] = 0x80;
        disk[e + 4] = 0x06;
        disk[e + 5] = 3;
        disk[e + 6] = 17;
        disk[e + 7] = 3;
        disk[e + 8..e + 12].copy_from_slice(&17u32.to_le_bytes());
        disk[e + 12..e + 16].copy_from_slice(&((sectors - 17) as u32).to_le_bytes());
        disk[510] = 0x55;
        disk[511] = 0xAA;
        let path = scratch("mbr.img", &disk);
        assert_eq!(detect(&path, DriveKind::HardDisk), Ok(ImageKind::HardDisk));
        let image = DiskImage::open(&path, false, None, false).unwrap();
        assert_eq!(image.geometry(), Chs { cylinders: 4, heads: 4, sectors: 17 });
        assert_eq!(image.fat_volume(), Ok((17, sectors as u64 - 17)));

        let forced = Chs { cylinders: 2, heads: 8, sectors: 17 };
        assert_eq!(DiskImage::open(&path, false, Some(forced), false).unwrap().geometry(), forced);

        // A FAT32 partition, and a FAT16 one ahead of it in the table.
        disk[e + 4] = 0x0C;
        let fat32 = scratch("fat32.img", &disk);
        assert_eq!(DiskImage::open(&fat32, false, None, false).unwrap().fat_volume(), Ok((17, sectors as u64 - 17)));
        disk.copy_within(e..e + 16, e + 16);
        disk[e + 16 + 4] = 0x06;
        disk[e + 16 + 8..e + 16 + 12].copy_from_slice(&100u32.to_le_bytes());
        disk[e + 16 + 12..e + 16 + 16].copy_from_slice(&((sectors - 100) as u32).to_le_bytes());
        disk[e + 12..e + 16].copy_from_slice(&83u32.to_le_bytes());
        let both = scratch("both.img", &disk);
        assert_eq!(DiskImage::open(&both, false, None, false).unwrap().fat_volume(), Ok((100, sectors as u64 - 100)));
        disk[e + 16 + 4] = 0x83;
        let linux = scratch("linux.img", &disk);
        assert_eq!(DiskImage::open(&linux, false, None, false).unwrap().fat_volume(), Ok((17, 83)));
        disk[e + 4] = 0x83;
        let none = scratch("none.img", &disk);
        assert!(DiskImage::open(&none, false, None, false).unwrap().fat_volume().is_err());
    }
}
