//! A CD image: its tracks laid out on the disc the way the CUE sheet,
//! CHD file, BlindWrite descriptor or Alcohol 120% descriptor describes
//! them, and sector and subchannel reads from the files behind them.

use super::cue::{parse_cue, CueSheet, FileFormat, TrackMode};
use super::pregap_record::{Reading, Record};
use super::{DATA_SECTOR, Extent, RAW_SECTOR, SYNC};
use crate::diskimage::MemoryImage;
use crate::diskio::CdPregap;
use std::cell::{Cell, RefCell};
use crate::hostfs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A track as the disc has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub number: u8,
    pub mode: TrackMode,
    /// The session the track is in, from 1.
    pub session: u8,
    /// The control bits of its TOC entry and Q subchannel: 4 for data,
    /// 2 for digital copy permitted, 1 for pre-emphasis.
    pub control: u8,
    /// First sector of the pregap before the track (as `start` if none).
    pub pregap_start: u32,
    /// First sector of the track proper (INDEX 01).
    pub start: u32,
    /// First sector after the track, and after its postgap.
    pub end: u32,
    /// Where its sectors are stored, in order; those in none of them are
    /// silence.
    spans: Vec<Span>,
}

/// Sectors of a track stored one after the other in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    /// The first sector, and the first after them.
    start: u32,
    end: u32,
    file: usize,
    /// Byte offset of sector `start` in the file.
    offset: u64,
    /// Bytes from one sector to the next.
    stride: u64,
    /// The subchannel stored after each sector's 2352 bytes.
    subcode: Subcode,
}

impl Span {
    /// Sectors from `start` on, `stride` bytes apart, from byte `offset`
    /// of `file`, without subchannel.
    fn new(start: u32, end: u32, file: usize, offset: u64, stride: u64) -> Self {
        Span {
            start,
            end,
            file,
            offset,
            stride,
            subcode: Subcode::None,
        }
    }
}

/// What subchannel an image keeps with each sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subcode {
    None,
    /// 96 bytes of P-W, each channel's 12 after the one before.
    Linear,
    /// 96 bytes of P-W, interleaved as a drive reads them raw.
    Interleaved,
    /// 16 bytes: the 12 of Q, then 4 more.
    Q,
}

impl Subcode {
    fn bytes(self) -> u64 {
        match self {
            Subcode::None => 0,
            Subcode::Linear | Subcode::Interleaved => 96,
            Subcode::Q => 16,
        }
    }
}

/// Where the Q subchannel of a sector says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QPosition {
    /// The control bits (`Track::control`).
    pub control: u8,
    pub track: u8,
    /// 0 in a pregap, then 1 and up.
    pub index: u8,
    /// Sectors into the track, or in a pregap, left after this one until
    /// it starts: the pregap's last sector has 0, as its first sector
    /// after the track's start does (ECMA-130, 22.3.3.3).
    pub relative: u32,
    /// The sector: one of the first track's pregap, before 00:02:00, has
    /// wrapped below 0 (`CdImage::lead_pregap`).
    pub absolute: u32,
}

impl Track {
    /// A track of session 1 with the usual control bits, its sectors in
    /// `data`.
    fn stored(
        number: u8,
        mode: TrackMode,
        pregap_start: u32,
        start: u32,
        end: u32,
        data: Span,
    ) -> Self {
        let control = if mode.is_audio() { 0 } else { 4 };
        Track {
            number,
            mode,
            session: 1,
            control,
            pregap_start,
            start,
            end,
            spans: vec![data],
        }
    }

    pub fn is_audio(&self) -> bool {
        self.mode.is_audio()
    }

    /// Where sector `lba` is stored, if it is.
    fn span(&self, lba: u32) -> Option<&Span> {
        self.spans.iter().find(|s| (s.start..s.end).contains(&lba))
    }
}

/// A file that holds track data.
struct Backing {
    source: Source,
    /// Where the sector data starts (after a WAVE header).
    data_offset: u64,
    /// Bytes of sector data.
    len: u64,
    /// Audio samples are big-endian.
    swap: bool,
}

/// Where a track file's bytes are.
enum Source {
    /// A host file, read a block at a time (`FileReader`).
    File(RefCell<FileReader>),
    /// In memory, as the browser build has its CD images.
    Memory(MemoryImage),
    /// Decoded from a compressed audio file as they are read.
    #[cfg(feature = "cdaudio")]
    Decoded(RefCell<super::decoded::DecodedTrack>),
    /// A disc made from a host folder, its files read from the host.
    Folder(super::folder::FolderImage, RefCell<super::folder::OpenFiles>),
    /// The frames of a CHD file, every track's.
    #[cfg(feature = "chd")]
    Chd(RefCell<super::chd::ChdDisc>),
}

pub struct CdImage {
    path: PathBuf,
    files: Vec<Backing>,
    tracks: Vec<Track>,
    /// The media catalog number, where the image keeps it.
    mcn: Option<String>,
    /// The data position measurement the image keeps.
    dpm: Option<super::dpm::Dpm>,
    /// The subchannel file beside the image, for the sectors whose own
    /// files keep none.
    sub_file: Option<SubFile>,
    /// What opening the image found that the user should hear of: the
    /// subchannel or Track 0 pregap file it reads, or why it reads none
    /// it found.
    notes: Vec<String>,
    /// The sectors of the first track's pregap below sector 0 that the
    /// image keeps, if it keeps any.
    lead: Option<Lead>,
    /// Companion Track 0 pregap file attached beside a CUE sheet, if any.
    lead_file: Option<PathBuf>,
    /// The image reads a Track 0 pregap file beside it, named as its CUE
    /// sheet (`attach_lead_file`), whether or not one is there.
    takes_lead_file: bool,
    /// What the dump's drive read in the first track's pregap, as the
    /// record beside the CUE sheet has it, and the record's file.
    record: Option<(Record, PathBuf)>,
    /// How the sectors of the first track's pregap that the image says
    /// nothing of read (`-pregap`, `cd_pregap`). A cell, as the drive's
    /// setting can change while the image is in it
    /// (`DiskController::set_cd_pregap`).
    pregap: Cell<CdPregap>,
    /// What `CdPregap::Auto` comes to for the program whose command the
    /// drive runs now (`read_for`), None where nobody knows the program.
    reader: Cell<Option<MissingPregap>>,
    /// How far reads have come to what `reader` says since `read_for` or
    /// `first_guess` last looked.
    guess: Cell<Guess>,
    /// Its tracks are a folder's audio files (`from_track_files`).
    track_files: bool,
}

/// The last `count` sectors of the first track's two-second pregap, up to
/// sector -1, stored one after the other from byte `offset` of `file`,
/// `stride` bytes apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lead {
    count: u32,
    file: usize,
    offset: u64,
    stride: u64,
}

/// How the sectors of the first track's pregap that the image lacks read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MissingPregap {
    /// As a pressed disc's sectors of zeros.
    #[default]
    Zeros,
    /// As sectors a drive can't read.
    Unreadable,
}

/// What an image says of a sector of the first track's pregap below
/// sector 0 (`CdImage::pregap_on_image`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnImage {
    /// It keeps the sector, at this byte of this file.
    Stored { file: usize, offset: u64 },
    /// It keeps sectors after this one and not this one, as redumper's
    /// Track 0 file starts where the data on the disc does: the disc's is
    /// taken to be empty.
    Empty,
    /// The record beside it says that the sector is empty, and it keeps
    /// one, at this byte of this file.
    KeptEmpty { file: usize, offset: u64 },
    /// It doesn't keep the sector, and the record beside it says that the
    /// disc has data there.
    Lost,
    /// The record beside it says that the dump's drive didn't return it, or
    /// returned it with errors.
    Fails,
    /// Nothing: what the disc holds there isn't known.
    Unknown,
}

/// Whether reads took sectors by `CdImage::reader`, which the log tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Guess {
    #[default]
    None,
    Taken,
    /// Taken with no program known, and told.
    Told,
}

/// How many of the first track's pregap sectors before sector 0 a drive
/// reads: an LG BU40N reads LBA -100 to -1 and fails the 50 before them
/// (`tests/devices/data/cd-drive-pregap.md`).
const PREGAP_REACH: u32 = 100;

/// The error of reading sector `lba`, which a drive can't read, as the
/// image keeps it (`kind`).
#[derive(Debug)]
pub struct UnreadableSector {
    pub lba: u32,
    pub kind: Unreadable,
}

/// How an image keeps a sector that a drive can't read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Its EDC doesn't match its data (`super::edc_fails`): copy
    /// protections master such sectors, and redumper keeps a sector it
    /// couldn't read that way.
    EdcFails,
    /// All zeros (`super::zero_filled`), as other dumpers write a sector
    /// the drive failed to read.
    ZeroFilled,
    /// Stored without the sync a sector starts with, in a track proper or
    /// in the first track's pregap below sector 0: a drive can't find such
    /// a sector on the disc. Dumpers that keep what the drive returned for
    /// a sector it couldn't read write such sectors, as Soldiers of
    /// Anarchy's rips keep the damaged band its setup's CD check reads.
    NoSync,
    /// A sector of the first track's pregap below sector 0 that the
    /// image doesn't keep, or keeps as zeros, as disc images leave that
    /// pregap out (`CdImage::read_lead`).
    NotStored,
    /// A sector of that pregap that the dump's drive didn't return, or
    /// returned with errors, by the record beside the CUE sheet
    /// (`pregap_record`).
    Recorded,
    /// One of the first 50 sectors of the first track's pregap (LBA -150
    /// to -101), which a drive doesn't reach.
    OutOfReach,
}

impl std::fmt::Display for UnreadableSector {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let why = match self.kind {
            Unreadable::EdcFails => "its EDC doesn't match its data",
            Unreadable::ZeroFilled => {
                "the image keeps it as zeros, as a dumper writes a sector the drive failed to read"
            }
            Unreadable::NoSync => "the image keeps it without the sync a drive finds it by",
            Unreadable::NotStored => {
                "it is in the first track's pregap, which the image doesn't keep"
            }
            Unreadable::Recorded => {
                "the record of the first track's pregap says that the dump's drive got none of \
                 it, or got it with errors"
            }
            Unreadable::OutOfReach => {
                "a drive doesn't reach the first 50 sectors of the first track's pregap"
            }
        };
        write!(f, "sector {} can't be read: {}", self.lba as i32, why)
    }
}

impl std::error::Error for UnreadableSector {}

/// Whether a read failed on a sector a drive can't read, rather than on
/// the image file or an address past the disc.
pub fn is_unreadable(error: &io::Error) -> bool {
    unreadable_kind(error).is_some()
}

/// Why a read failed on a sector a drive can't read, if it did.
pub fn unreadable_kind(error: &io::Error) -> Option<Unreadable> {
    error.get_ref()?.downcast_ref::<UnreadableSector>().map(|e| e.kind)
}

fn unreadable(lba: u32, kind: Unreadable) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, UnreadableSector { lba, kind })
}

/// Fail reading `raw`, sector `lba` of data track `track` as the image
/// stores it, if a drive couldn't read it: its EDC fails, or the image
/// stores it in the track proper as all zeros or without its sync. The
/// pregap before INDEX 01 is left out, as some dumps keep a data track's
/// pregap without its sync, and so are the sectors of a gap that the
/// image doesn't store, which read as zeros.
fn check_readable(track: &Track, lba: u32, raw: &[u8; RAW_SECTOR]) -> io::Result<()> {
    let proper = lba >= track.start && track.span(lba).is_some();
    let kind = if proper && super::zero_filled(raw) {
        Unreadable::ZeroFilled
    } else if proper && raw[..12] != SYNC {
        Unreadable::NoSync
    } else if super::edc_fails(raw) {
        Unreadable::EdcFails
    } else {
        return Ok(());
    };
    Err(unreadable(lba, kind))
}

impl CdImage {
    /// Open a CD image: a CUE sheet, a CHD file, a BlindWrite, CloneCD or
    /// Alcohol 120% descriptor, or a bare image of one data track (.iso,
    /// .bin, .img), whose sector format is found from where the ISO 9660 or
    /// High Sierra volume descriptor is.
    pub fn open(path: &Path) -> Result<Self, String> {
        if is_b6t(path) {
            Self::open_b6t(path)
        } else if is_mds(path) {
            Self::open_mds(path)
        } else if let Some(sheet) = sheet(path) {
            Self::open_cue(path, sheet?)
        } else if is_chd(path) {
            Self::open_chd(path)
        } else {
            Self::open_bare(path)
        }
    }

    /// Whether the image is a CHD file, which keeps no subchannel that
    /// rust-dos reads.
    fn is_chd(&self) -> bool {
        #[cfg(feature = "chd")]
        if self.files.iter().any(|f| matches!(f.source, Source::Chd(_))) {
            return true;
        }
        false
    }

    /// The disc's copy protection, and what the image lacks for its check
    /// to pass (`super::protection`), for the log. Mounting the image asks
    /// for these: they read the disc's directories and programs, which
    /// opening an image to probe it or list its tracks doesn't need.
    pub fn protection_notes(&self) -> Vec<String> {
        use super::protection::{self, pe::Program};
        let Some(track) = self.data_track() else {
            return Vec::new();
        };
        let mut pvd = [0u8; DATA_SECTOR];
        if self.read_data(track.start + 16, &mut pvd).is_err() || &pvd[..6] != b"\x01CD001" {
            return Vec::new();
        }
        let raw = matches!(track.mode, TrackMode::Mode1_2352 | TrackMode::Mode2_2352);
        let (own, _) = self.stored_subchannel();
        let pregap = if self.lead.is_some() || self.record_tells_all() {
            protection::Pregap::Kept
        } else if self.record.as_ref().is_some_and(|(r, _)| r.count(Reading::Data) > 0) {
            protection::Pregap::Lost(self.lead_file_name())
        } else if self.takes_lead_file {
            protection::Pregap::Beside(self.lead_file_name())
        } else {
            protection::Pregap::Lacking
        };
        let image = protection::Image {
            shown: crate::mount::display_host_path(&self.path),
            raw,
            tracks: self.tracks.len(),
            subchannel: own > 0 || self.sub_file.is_some(),
            dpm: self.dpm.is_some(),
            pregap,
            chd: self.is_chd(),
        };
        // The root and two levels below it hold the marks' files; a disc
        // of many folders is read no further than 64 of them.
        let tree = super::iso9660::list_tree(self, 2, 64);
        let files: Vec<String> = tree.iter().map(|(name, _)| name.clone()).collect();
        // The program AUTORUN.INF starts, then those in the root, then
        // those one folder down, as SecuROM's GROM.EXE is in Grom's
        // SECUROM folder; no more than 8 of them.
        let mut programs: Vec<&(String, Extent)> = Vec::new();
        if let Some(target) = self.autorun_target(&tree) {
            programs.extend(tree.iter().find(|(name, _)| name.eq_ignore_ascii_case(&target)));
        }
        for depth in 0..2 {
            for entry in &tree {
                let (name, _) = entry;
                let exe = name.matches('\\').count() == depth
                    && name.to_ascii_uppercase().ends_with(".EXE");
                if exe && !programs.contains(&entry) {
                    programs.push(entry);
                }
            }
        }
        let programs = programs
            .into_iter()
            .take(8)
            .filter_map(|(name, extent)| {
                let extent = *extent;
                Program::parse(name, Box::new(move |at, len| self.read_file(extent, at, len)))
            })
            .collect();
        let disc = protection::Disc {
            pvd: protection::Pvd(pvd),
            files,
            programs,
        };
        let cue = self
            .path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
            .then_some(self.path.as_path());
        protection::notes_with_cue(&image, &disc, cue)
    }

    /// The program AUTORUN.INF in the root starts, as its path on the
    /// disc, if `tree` (`iso9660::list_tree`) has the file.
    fn autorun_target(&self, tree: &[(String, Extent)]) -> Option<String> {
        let (_, extent) = tree.iter().find(|(n, _)| n.eq_ignore_ascii_case("AUTORUN.INF"))?;
        let text = self.read_file(*extent, 0, 4096)?;
        let text = String::from_utf8_lossy(&text);
        // The key is compared as bytes: a line can start with text that
        // isn't ASCII (a UTF-16 file, a comment in another code page),
        // where byte 5 can fall inside a character.
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| l.len() > 5 && l.as_bytes()[..5].eq_ignore_ascii_case(b"open="))?;
        let value = line[5..].trim().trim_start_matches('"');
        let program = value.split(['"', ' ']).next()?;
        Some(program.trim_start_matches(".\\").trim_start_matches('\\').to_string())
    }

    /// `len` bytes of the file at `extent` on the disc from byte `at`, or
    /// fewer at its end; `None` if a sector of them doesn't read.
    fn read_file(&self, extent: Extent, at: u64, len: usize) -> Option<Vec<u8>> {
        let len = len.min((extent.size as u64).saturating_sub(at) as usize);
        let mut out = vec![0u8; len];
        let read = self.read_extent(&extent, at, &mut out).ok()?;
        out.truncate(read);
        Some(out)
    }

    fn open_cue(path: &Path, sheet: CueSheet) -> Result<Self, String> {
        let dir = dir_of(path);
        let mut image = CdImage::new(path, Vec::new(), Vec::new());
        // Sector of the disc where the next file starts.
        let mut next = 0u32;
        for cue_file in &sheet.files {
            let file_path = find_file(dir, &cue_file.name)?;
            crate::beside::read(&file_path)?;
            let backing = Backing::open(&file_path, cue_file.format)?;
            let file = image.files.len();
            // Sector of the disc where this file's sector 0 is, moved on by
            // the gaps that aren't in the file.
            let mut base = next;
            // The first two seconds of track 1's pregap are before the
            // disc's sector 0, outside the tracks' sectors (`read_lead`
            // reads them). A data track 1 starts at sector 0, so an image
            // that keeps its pregap (INDEX 00 00:00:00, INDEX 01 00:02:00,
            // as BlindWrite's cue sheets give it) has the disc start that
            // far into the file. An audio track 1 can start later, after
            // hidden audio in its pregap: sheets for those (INDEX 00
            // 00:00:00, INDEX 01 03:22:70) count the file from sector 0, so
            // its sectors before INDEX 01 stay on the disc.
            let first_file = image.tracks.is_empty();
            let (lead, mut offset) = match cue_file.tracks.first() {
                Some(t) if first_file && !t.mode.is_audio() => {
                    (t.index1, t.index1 as u64 * t.mode.sector_size())
                }
                _ => (0, 0),
            };
            // Those of its sectors before INDEX 01, up to two seconds of
            // them, are the pregap's last ones before sector 0, which
            // reads of LBA -150 to -1 find there (`read_lead`).
            if lead > 0 {
                let count = lead.min(super::LBA_OFFSET);
                let stride = cue_file.tracks[0].mode.sector_size();
                let offset = offset - count as u64 * stride;
                image.lead = Some(Lead { count, file, offset, stride });
            }
            let at = |index: u32| index.saturating_sub(lead);
            for (i, t) in cue_file.tracks.iter().enumerate() {
                // Track 1's PREGAP is silence before INDEX 01, of which
                // the first two seconds are before sector 0.
                let pregap = if first_file && i == 0 {
                    t.pregap.saturating_sub(super::LBA_OFFSET)
                } else {
                    t.pregap
                };
                base += pregap;
                let size = t.mode.sector_size();
                let first = t.index0.map_or(at(t.index1), at).min(at(t.index1));
                let last = match cue_file.tracks.get(i + 1) {
                    Some(n) => n.index0.map_or(at(n.index1), at),
                    None => first + ((backing.len.saturating_sub(offset)) / size) as u32,
                };
                if last < first {
                    return Err(format!("track {} ends before it starts", t.number));
                }
                let data_start = base + first;
                let data_end = base + last;
                let data = Span::new(data_start, data_end, file, offset, size);
                let pregap_start = data_start - pregap;
                let (start, end) = (base + at(t.index1), data_end + t.postgap);
                let mut track = Track::stored(t.number, t.mode, pregap_start, start, end, data);
                track.control |= t.flags;
                image.tracks.push(track);
                offset += (last - first) as u64 * size;
                base += t.postgap;
                next = data_end + t.postgap;
            }
            image.files.push(backing);
        }
        image.mcn = sheet.catalog;
        image.attach_lead_file(sheet.files.iter().map(|f| f.name.as_str()));
        image.attach_pregap_record();
        image.attach_sub_file(sheet.files.iter().map(|f| f.name.as_str()));
        Ok(image)
    }

    /// The sessions and tracks a BlindWrite descriptor lists, their
    /// sectors in its data files, with the subchannel those keep and the
    /// DPM data of the `.bwa` file beside it or of the descriptor.
    fn open_b6t(path: &Path) -> Result<Self, String> {
        use super::b6t::{self, TrackType};
        let error = |e: String| format!("{}: {}", path.display(), e);
        let data = hostfs::read(path).map_err(|e| error(e.to_string()))?;
        let disc = b6t::parse(&data).map_err(error)?;
        let dir = dir_of(path);
        let mut image = CdImage::new(path, Vec::new(), Vec::new());
        image.mcn = disc.mcn.clone();
        // The file of each data block, each file opened once.
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut files = Vec::new();
        for block in &disc.blocks {
            let found = find_file(dir, &block.file)?;
            crate::beside::read(&found)?;
            let file = match paths.iter().position(|p| *p == found) {
                Some(file) => file,
                None => {
                    image.files.push(Backing::open(&found, FileFormat::Binary)?);
                    paths.push(found);
                    paths.len() - 1
                }
            };
            files.push(file);
        }
        for session in &disc.sessions {
            for t in &session.tracks {
                let sector = |at: i64| {
                    u32::try_from(at).map_err(|_| {
                        error(format!("track {} isn't where a CD's sectors are", t.number))
                    })
                };
                // The first track's pregap starts at -150, and its sectors
                // below 0 are outside the track's (`read_lead` reads them).
                let (first, end) = (t.start.max(0), t.start + t.sectors as i64);
                let mut spans = Vec::new();
                let mut sizes = Vec::new();
                for (block, &file) in disc.blocks.iter().zip(&files) {
                    let (from, to) = (
                        first.max(block.start),
                        end.min(block.start + block.sectors as i64),
                    );
                    if from < to {
                        let offset = block.offset + (from - block.start) as u64 * block.sector_size;
                        let mut span =
                            Span::new(sector(from)?, sector(to)?, file, offset, block.sector_size);
                        span.subcode = match block.subchannel() {
                            96 => Subcode::Linear,
                            16 => Subcode::Q,
                            _ => Subcode::None,
                        };
                        sizes.push(block.sector_size - block.subchannel());
                        spans.push(span);
                    }
                }
                let size = match sizes[..] {
                    [] => {
                        return Err(error(format!(
                            "track {} is in none of its data files",
                            t.number
                        )));
                    }
                    [size, ..] if sizes.iter().all(|&s| s == size) => size,
                    _ => {
                        return Err(error(format!(
                            "track {} has sectors of different sizes",
                            t.number
                        )));
                    }
                };
                let mode = match (t.kind, size) {
                    (TrackType::Audio, 2352) => TrackMode::Audio,
                    (TrackType::Mode1 | TrackType::Dvd, 2352) => TrackMode::Mode1_2352,
                    (TrackType::Mode1 | TrackType::Dvd | TrackType::Mode2Form1, 2048) => {
                        TrackMode::Mode1_2048
                    }
                    (TrackType::Mode2 | TrackType::Mode2Form1 | TrackType::Mode2Form2, 2336) => {
                        TrackMode::Mode2_2336
                    }
                    (TrackType::Mode2 | TrackType::Mode2Form1 | TrackType::Mode2Form2, 2352) => {
                        TrackMode::Mode2_2352
                    }
                    (kind, size) => {
                        return Err(error(format!(
                            "track {} is {:?} in sectors of {} bytes, which isn't read",
                            t.number, kind, size
                        )));
                    }
                };
                // The last sectors of a data track 1's pregap before sector
                // 0, up to two seconds of them, where one block keeps them
                // all (`read_lead`).
                let back = (-t.start).clamp(0, super::LBA_OFFSET as i64);
                if back > 0 && t.number == 1 && !mode.is_audio() {
                    let block = disc.blocks.iter().zip(&files).find(|(b, _)| {
                        b.start <= -back && b.start + b.sectors as i64 >= 0
                    });
                    if let Some((block, &file)) = block {
                        image.lead = Some(Lead {
                            count: back as u32,
                            file,
                            offset: block.offset + (-back - block.start) as u64 * block.sector_size,
                            stride: block.sector_size,
                        });
                    }
                }
                image.tracks.push(Track {
                    number: t.number,
                    mode,
                    session: session.number as u8,
                    control: t.control,
                    pregap_start: sector(first)?,
                    start: sector(t.start + t.pregap as i64)?,
                    end: sector(end)?,
                    spans,
                });
            }
        }
        image.tracks.sort_by_key(|t| t.number);
        if image.tracks.is_empty() {
            return Err(error("it has no tracks".into()));
        }
        image.dpm = bwa_file(path)
            .filter(|p| crate::beside::read(p).is_ok())
            .and_then(|p| hostfs::read(p).ok())
            .and_then(|d| b6t::parse_bwa(&d))
            .or(disc.dpm);
        Ok(image)
    }

    /// The sessions and tracks an Alcohol 120% descriptor lists, their
    /// sectors in its data file, with the subchannel that keeps and the
    /// descriptor's DPM data.
    ///
    /// A track's block gives its INDEX 01 and where that sector is in the
    /// data file. Alcohol stores a pregap after the track before it, and
    /// Aaru reads it from there; libMirage reads every pregap as silence.
    /// A pregap is read from the file where the file has room for it after
    /// the sectors of the track before, and is silence otherwise, so
    /// images laid out either way read.
    fn open_mds(path: &Path) -> Result<Self, String> {
        use super::mds;
        let error = |e: String| format!("{}: {}", path.display(), e);
        let data = hostfs::read(path).map_err(|e| error(e.to_string()))?;
        let disc = mds::parse(&data).map_err(error)?;
        let mut image = CdImage::new(path, Vec::new(), Vec::new());
        // Each data file opened once, and where the sectors read from it
        // so far end.
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut stored: Vec<u64> = Vec::new();
        for session in &disc.sessions {
            for (i, t) in session.tracks.iter().enumerate() {
                let found = mds_data_file(path, &t.file)?;
                crate::beside::read(&found)?;
                let file = match paths.iter().position(|p| *p == found) {
                    Some(file) => file,
                    None => {
                        image.files.push(Backing::open(&found, FileFormat::Binary)?);
                        paths.push(found);
                        stored.push(0);
                        paths.len() - 1
                    }
                };
                // A track ends where the next one's pregap starts, which
                // is inside its length where Alcohol counted the pregap
                // in it.
                let own_end = t
                    .start
                    .checked_add(t.sectors)
                    .ok_or_else(|| error(format!("track {} ends past the disc", t.number)))?;
                let next = session.tracks.get(i + 1);
                let end = next.map_or(own_end, |n| n.start.saturating_sub(n.pregap));
                if let Some(next) = next.filter(|_| end < t.start) {
                    return Err(error(format!(
                        "track {}'s pregap starts before track {} does",
                        next.number, t.number
                    )));
                }
                let data_end = own_end.min(end);
                // A data track 1 at sector 0 whose INDEX 01 is far enough
                // into the file has the last sectors of its pregap before
                // it, up to two seconds of them (`read_lead`).
                let count = t.pregap.min(super::LBA_OFFSET);
                if t.number == 1
                    && t.start == 0
                    && !t.mode.is_audio()
                    && count > 0
                    && let Some(at) = t.offset.checked_sub(count as u64 * t.stride)
                {
                    image.lead = Some(Lead { count, file, offset: at, stride: t.stride });
                }
                let pregap_start = t.start.saturating_sub(t.pregap);
                let pregap_bytes = (t.start - pregap_start) as u64 * t.stride;
                let first = match t.offset.checked_sub(pregap_bytes) {
                    Some(at) if at >= stored[file] => pregap_start,
                    _ => t.start,
                };
                let offset = t.offset - (t.start - first) as u64 * t.stride;
                let mut span = Span::new(first, data_end, file, offset, t.stride);
                if t.subchannel {
                    span.subcode = Subcode::Interleaved;
                }
                // A descriptor that puts the track past the largest offset
                // would overflow every read of it.
                let file_end = offset
                    .checked_add((data_end - first) as u64 * t.stride)
                    .ok_or_else(|| error(format!("track {} is past any file's end", t.number)))?;
                stored[file] = stored[file].max(file_end);
                image.tracks.push(Track {
                    number: t.number,
                    mode: t.mode,
                    session: session.number as u8,
                    control: t.control,
                    pregap_start,
                    start: t.start,
                    end,
                    spans: vec![span],
                });
            }
        }
        image.tracks.sort_by_key(|t| t.number);
        if image.tracks.is_empty() {
            return Err(error("it has no tracks".into()));
        }
        let names = mds_file_names(path, &disc);
        image.dpm = disc.dpm;
        image.attach_sub_file(names.iter().map(String::as_str));
        Ok(image)
    }

    fn open_bare(path: &Path) -> Result<Self, String> {
        let mut image = Self::bare(path, Backing::open(path, FileFormat::Binary)?)?;
        image.attach_sub_file(std::iter::empty());
        Ok(image)
    }

    /// Attach a companion Track 0 pregap file beside a cue sheet (`<stem>
    /// (Track 0).bin` or `<stem> (Track 00).bin`), where the sheet doesn't
    /// already keep track 1's pregap inline. Split dumpers store the
    /// readable tail of track 1's two-second pregap (LBA -N..-1) in this
    /// file because a cue sheet starts track 1 at sector 0.
    fn attach_lead_file<'a>(&mut self, files: impl Iterator<Item = &'a str>) {
        if self.lead.is_some() {
            return;
        }
        let Some(track) = self.data_track_at_0() else {
            return;
        };
        let stride = track.mode.sector_size();
        self.takes_lead_file = true;
        let shown = crate::mount::display_host_path;
        for path in lead_file_paths(&self.path, files) {
            let opened = crate::beside::read(&path)
                .and_then(|()| Backing::open(&path, FileFormat::Binary));
            let backing = match opened {
                Ok(b) => b,
                Err(e) => {
                    self.notes.push(format!(
                        "{} isn't read as the pregap of {}: {}",
                        shown(&path),
                        shown(&self.path),
                        e
                    ));
                    continue;
                }
            };
            if backing.len == 0 || !backing.len.is_multiple_of(stride) {
                self.notes.push(format!(
                    "{} isn't read as the pregap of {}: size {} isn't whole {}-byte sectors",
                    shown(&path),
                    shown(&self.path),
                    backing.len,
                    stride
                ));
                continue;
            }
            let count = (backing.len / stride).min(super::LBA_OFFSET as u64) as u32;
            let offset = backing.len - count as u64 * stride;
            let file = self.files.len();
            self.files.push(backing);
            self.lead = Some(Lead {
                count,
                file,
                offset,
                stride,
            });
            self.notes.push(format!(
                "Track 1 pregap of {} from {} ({} sectors)",
                shown(&self.path),
                shown(&path),
                count
            ));
            self.lead_file = Some(path);
            return;
        }
    }

    /// The name of the Track 0 pregap file that the CUE sheet can have
    /// beside it.
    fn lead_file_name(&self) -> String {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let [name, _] = lead_file_names(&stem);
        name
    }

    /// The first track, if it is a data track 1 that starts at sector 0,
    /// whose pregap files beside a CUE sheet can tell of.
    fn data_track_at_0(&self) -> Option<&Track> {
        let track = self.tracks.first()?;
        (track.number == 1 && track.start == 0 && !track.mode.is_audio()).then_some(track)
    }

    /// Take the record of the first track's pregap beside a CUE sheet
    /// (`pregap_record`), if there is one and it is this image's.
    fn attach_pregap_record(&mut self) {
        let Some(track) = self.data_track_at_0() else {
            return;
        };
        let sectors = track.end - track.start;
        let Some(path) = record_path(&self.path) else {
            return;
        };
        let shown = crate::mount::display_host_path;
        let (image, file) = (shown(&self.path), shown(&path));
        // One that isn't taken isn't one of the image's files.
        let record = crate::beside::if_taken(|| {
            let record = read_record(&path).and_then(|data| Record::parse(&data, sectors));
            let refused = |e| {
                let why = "isn't read as the record of the pregap of";
                self.notes.push(format!("{file} {why} {image}: {e}"));
            };
            record.map_err(refused).ok()
        });
        let Some(record) = record else {
            return;
        };
        let count = |read| record.count(read);
        let mut note = format!(
            "Track 1 pregap of {image} by the record {file}: {} sectors with data, {} empty, {} \
             not read without errors and {} not known",
            count(Reading::Data),
            count(Reading::Empty),
            count(Reading::Fails),
            count(Reading::NotRead)
        );
        let lost = (1..=PREGAP_REACH)
            .map(u32::wrapping_neg)
            .filter(|&lba| record.read(lba) == Reading::Data && self.lead_at(lba).is_none())
            .count();
        if lost > 0 {
            note += &format!(
                ". The data of {lost} of them isn't here, so they can't be read with cd_pregap=auto"
            );
            // An image with sectors of its own there reads no such file.
            if self.takes_lead_file {
                note += &format!(": it would be in {}", self.lead_file_name());
            }
        }
        self.notes.push(note);
        self.record = Some((record, path));
    }

    /// Whether the record beside the image says of every sector of the
    /// first track's pregap that a drive reaches what it holds, and the
    /// image keeps those with data.
    fn record_tells_all(&self) -> bool {
        let Some((record, _)) = &self.record else {
            return false;
        };
        (1..=PREGAP_REACH).map(u32::wrapping_neg).all(|lba| match record.read(lba) {
            Reading::Data => self.lead_at(lba).is_some(),
            Reading::Empty | Reading::Fails => true,
            Reading::NotRead => false,
        })
    }

    /// Read the subchannel of the sectors whose files keep none from the
    /// subchannel file beside the image (`sub_file`), named as the image
    /// or as one of its data `files`, and note what was found and used.
    /// The image's own subchannel stays in force where it keeps one, so a
    /// file beside an image that keeps the subchannel of every sector
    /// isn't read.
    fn attach_sub_file<'a>(&mut self, files: impl Iterator<Item = &'a str>) {
        let shown = crate::mount::display_host_path;
        let named = sub_file_paths(&self.path, files);
        let (own, all) = self.stored_subchannel();
        if own >= all {
            // No sector would read the file, so it isn't opened.
            if let Some(file) = named.first() {
                self.notes.push(format!(
                    "{} isn't read as the subchannel of {}: the image keeps the subchannel of \
                     every sector itself",
                    shown(file),
                    shown(&self.path)
                ));
            }
            return;
        }
        let lookup = sub_file(&named, &self.tracks);
        for (found, why) in &lookup.refused {
            self.notes.push(format!(
                "{} isn't read as the subchannel of {}: {}",
                shown(found),
                shown(&self.path),
                why
            ));
        }
        let Some(sub) = lookup.found else {
            return;
        };
        let mut note = if own == 0 {
            format!(
                "Subchannel of {} from {} ({})",
                shown(&self.path),
                shown(&sub.path),
                sub.describe()
            )
        } else {
            format!(
                "Subchannel of {}: its own for {} of its {} sectors, and from {} ({}) for the \
                 other {}",
                shown(&self.path),
                own,
                all,
                shown(&sub.path),
                sub.describe(),
                all - own
            )
        };
        // A file that stops early, or starts late, still gives the sectors
        // it has; the others read the subchannel the layout makes.
        let missing: Vec<String> = sub
            .missing(self.leadout())
            .into_iter()
            .map(|(from, to)| format!("{} to {}", from, to - 1))
            .collect();
        if !missing.is_empty() {
            note += &format!(
                "; it has no entry for sectors {} of the disc, which read the subchannel the \
                 layout makes",
                missing.join(" and ")
            );
        }
        self.notes.push(note);
        self.sub_file = Some(sub);
    }

    /// How many sectors of the tracks the image's files keep the
    /// subchannel of, and how many sectors the tracks have.
    fn stored_subchannel(&self) -> (u64, u64) {
        self.tracks.iter().fold((0, 0), |(own, all), t| {
            let kept: u64 = t
                .spans
                .iter()
                .filter(|s| s.subcode != Subcode::None)
                .map(|s| s.end.min(t.end).saturating_sub(s.start.max(t.pregap_start)) as u64)
                .sum();
            (own + kept, all + (t.end - t.pregap_start) as u64)
        })
    }

    /// What opening the image found that the user should hear of: the
    /// subchannel or Track 0 pregap file beside it that it reads, the
    /// record of its pregap, or why it reads none of those it found.
    /// `protection_notes` has the disc's copy protection.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    #[cfg(feature = "chd")]
    fn open_chd(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        Self::chd(path, Box::new(file))
    }

    #[cfg(not(feature = "chd"))]
    fn open_chd(path: &Path) -> Result<Self, String> {
        Err(format!("{}: this rust-dos can't read CHD images", path.display()))
    }

    /// The tracks of a CHD file one after the other, each with its pregap
    /// and postgap, as a CUE sheet would lay them out.
    #[cfg(feature = "chd")]
    fn chd(path: &Path, stream: Box<dyn super::chd::Stream>) -> Result<Self, String> {
        use super::chd::{ChdDisc, FRAME};
        let disc = ChdDisc::open(stream).map_err(|e| format!("{}: {}", path.display(), e))?;
        let mut tracks = Vec::new();
        let (mut next, mut frame) = (0u32, 0u64);
        for t in disc.tracks() {
            let start = next + t.pregap;
            let data_start = if t.pregap_stored { next } else { start };
            let data_end = data_start + t.frames;
            let data = Span::new(data_start, data_end, 0, frame * FRAME, FRAME);
            tracks.push(Track::stored(t.number, t.mode, next, start, data_end + t.postgap, data));
            frame += t.frames.next_multiple_of(4) as u64;
            next = data_end + t.postgap;
        }
        let len = disc.byte_len();
        let backing = Backing { source: Source::Chd(RefCell::new(disc)), data_offset: 0, len, swap: true };
        Ok(CdImage::new(path, vec![backing], tracks))
    }

    fn new(path: &Path, files: Vec<Backing>, tracks: Vec<Track>) -> Self {
        CdImage {
            path: path.to_path_buf(),
            files,
            tracks,
            mcn: None,
            dpm: None,
            sub_file: None,
            notes: Vec::new(),
            lead: None,
            lead_file: None,
            takes_lead_file: false,
            record: None,
            pregap: Cell::default(),
            reader: Cell::default(),
            guess: Cell::default(),
            track_files: false,
        }
    }

    /// Say how the sectors of the first track's pregap that the image
    /// doesn't keep read (`read_lead`).
    pub fn set_pregap(&self, pregap: CdPregap) {
        self.pregap.set(pregap);
    }

    /// Whether the program that reads the first track's pregap decides how
    /// its sectors read: `CdPregap::Auto`, and an image that says nothing
    /// of one that a drive reaches.
    pub fn pregap_by_reader(&self) -> bool {
        self.pregap.get() == CdPregap::Auto
            && self.lead_pregap(1u32.wrapping_neg()).is_some()
            && (1..=PREGAP_REACH)
                .any(|back| self.pregap_on_image(back.wrapping_neg()) == OnImage::Unknown)
    }

    /// Run `command`, a program's command to the drive, with `missing` for
    /// how the sectors that only the program can tell of read
    /// (`pregap_by_reader`). Also returns whether it read one.
    pub fn read_for<T>(&self, missing: MissingPregap, command: impl FnOnce() -> T) -> (T, bool) {
        let before = self.guess.replace(Guess::None);
        self.reader.set(Some(missing));
        let result = command();
        self.reader.set(None);
        (result, self.guess.replace(before) == Guess::Taken)
    }

    /// Whether, for the first time, a read took sectors of the first
    /// track's pregap as zeros because neither the image nor anybody else
    /// says what the disc holds there, with no program known that reads
    /// them (`read_for`).
    pub fn first_guess(&self) -> bool {
        let taken = self.reader.get().is_none() && self.guess.get() == Guess::Taken;
        if taken {
            self.guess.set(Guess::Told);
        }
        taken
    }

    /// An image held in memory, as `open` makes of a file with those bytes
    /// (a bare image of one data track, or a CHD file); `name` names it in
    /// messages.
    pub fn from_memory(name: &str, data: MemoryImage) -> Result<Self, String> {
        #[cfg(feature = "chd")]
        if is_chd_memory(&data) {
            return Self::chd(Path::new(name), Box::new(MemoryReader { data, pos: 0 }));
        }
        let len = data.len();
        let backing = Backing {
            source: Source::Memory(data),
            data_offset: 0,
            len,
            swap: false,
        };
        Self::bare(Path::new(name), backing)
    }

    /// The disc made from the host folder `root` (`folder::build`).
    pub fn from_folder(disc: super::folder::FolderImage, root: &Path) -> Result<Self, String> {
        let len = disc.sectors as u64 * DATA_SECTOR as u64;
        let source = Source::Folder(disc, RefCell::new(Default::default()));
        Self::bare(root, Backing { source, data_offset: 0, len, swap: false })
    }

    /// The disc whose tracks are the audio files `files` (each with its
    /// track's number) of the host folder `dir` (`tracks::find`). A number
    /// with no file, up to the last one, is a track of 4 seconds of
    /// silence, so that each file keeps its own number. The game's own
    /// disc can have had something else there, such as a data track 1.
    pub fn from_track_files(dir: &Path, files: &[(u8, PathBuf)]) -> Result<Self, String> {
        const MISSING: u32 = 4 * 75;
        let mut image = CdImage::new(dir, Vec::new(), Vec::new());
        image.track_files = true;
        let last = files.iter().map(|&(number, _)| number).max().unwrap_or(0);
        let mut next = 0;
        for number in 1..=last {
            let track = match files.iter().find(|&&(n, _)| n == number) {
                Some((_, path)) => {
                    // It can be a link to anywhere (beside.rs).
                    crate::beside::read(path)?;
                    let wave = path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
                    let format = if wave {
                        FileFormat::Wave
                    } else {
                        FileFormat::Compressed
                    };
                    let backing = Backing::open(path, format)?;
                    let size = RAW_SECTOR as u64;
                    let end = next + (backing.len / size) as u32;
                    let data = Span::new(next, end, image.files.len(), 0, size);
                    image.files.push(backing);
                    Track::stored(number, TrackMode::Audio, next, next, end, data)
                }
                None => {
                    let mode = TrackMode::Audio;
                    let none = Span::new(next, next, 0, 0, mode.sector_size());
                    let end = next + MISSING;
                    let mut track = Track::stored(number, mode, next, next, end, none);
                    track.spans.clear();
                    track
                }
            };
            next = track.end;
            image.tracks.push(track);
        }
        Ok(image)
    }

    /// Whether this disc's tracks are a host folder's audio files
    /// (`from_track_files`).
    pub fn is_track_files(&self) -> bool {
        self.track_files
    }

    /// Whether this disc was made from a host folder.
    pub fn is_folder(&self) -> bool {
        self.files.iter().any(|f| matches!(f.source, Source::Folder(..)))
    }

    /// Whether `data` is a bare image of one data track, or a CHD file.
    pub fn probe(data: &MemoryImage) -> bool {
        is_chd_memory(data) || Self::bare_mode(data.len(), |at, buf| data.read_at(at, buf)).is_some()
    }

    /// The sector format of a bare image of `len` bytes, found from where
    /// the first volume descriptor is, which `read` fills a buffer from.
    fn bare_mode(len: u64, mut read: impl FnMut(u64, &mut [u8]) -> bool) -> Option<TrackMode> {
        // The first volume descriptor is sector 16: "CD001" at byte 1 of
        // its user data, or High Sierra's "CDROM" at byte 9.
        let layouts = [TrackMode::Mode1_2048, TrackMode::Mode1_2352, TrackMode::Mode2_2352, TrackMode::Mode2_2336];
        let mut probe = [0u8; 14];
        layouts.into_iter().find(|mode| {
            let at = 16 * mode.sector_size() + mode.data_offset();
            at + probe.len() as u64 <= len
                && read(at, &mut probe)
                && super::iso9660::Format::of(&probe).is_some()
        })
    }

    fn bare(path: &Path, backing: Backing) -> Result<Self, String> {
        let mode = Self::bare_mode(backing.len, |at, buf| backing.read_at(at, buf).is_ok())
            .ok_or_else(|| {
                format!(
                    "{} is not an ISO 9660 or High Sierra CD image",
                    path.display()
                )
            })?;
        let sectors = (backing.len / mode.sector_size()) as u32;
        let data = Span::new(0, sectors, 0, 0, mode.sector_size());
        let track = Track::stored(1, mode, 0, 0, sectors, data);
        Ok(CdImage::new(path, vec![backing], vec![track]))
    }

    /// The file the image was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// First sector after the last track.
    pub fn leadout(&self) -> u32 {
        self.tracks.last().map_or(0, |t| t.end)
    }

    /// The tracks Windows lists for the disc, to MSCDEX's callers and
    /// MCI's cdaudio device, and the lead-out it gives.
    ///
    /// Windows 98 SE takes a data track after an audio track for the
    /// second session of a CD-Extra disc, which holds its files after the
    /// first session's music, and leaves it and the tracks after it out,
    /// even on a disc of one session. The lead-out it gives is 2:30:00
    /// before that track's start, where the first session's lead-out
    /// would be, or the start itself when that is earlier than 2:30:00.
    /// A probe showed this (fixtures/probe-mscdex-track-list). The
    /// drive's own table of contents, which ASPI's READ TOC gives, keeps
    /// every track. Windows 95 wasn't probed, and is taken to do the same,
    /// as its CD file system and MSCDEX layer are the same family (#3794).
    pub fn windows_toc(&self) -> (&[Track], u32) {
        let shown = windows_track_list(self.tracks.iter().map(|t| (t.is_audio(), t.start)));
        match shown {
            Some((count, leadout)) => (&self.tracks[..count], leadout),
            None => (&self.tracks, self.leadout()),
        }
    }

    /// Whether the disc has sector `lba`: one below the lead-out, or one
    /// of the first track's pregap in the two seconds before sector 0,
    /// where `lba` has wrapped below 0.
    pub fn on_disc(&self, lba: u32) -> bool {
        lba < self.leadout() || (1..=super::LBA_OFFSET).contains(&lba.wrapping_neg())
    }

    /// The track a sector belongs to, pregap included.
    pub fn track_at(&self, lba: u32) -> Option<&Track> {
        self.tracks.iter().find(|t| (t.pregap_start..t.end).contains(&lba))
    }

    /// The first track, if it holds data and `lba` is in the two
    /// seconds before sector 0 (00:00:00 to 00:01:74), where `lba` has
    /// wrapped below 0. That pregap is on the disc, but most images start
    /// at 00:02:00 and don't keep it; `read_lead` reads it. A PREGAP of
    /// more than two seconds in a cue sheet puts the rest of it from
    /// sector 0 on, before the track's start.
    fn lead_pregap(&self, lba: u32) -> Option<&Track> {
        let first = self.tracks.first().filter(|t| !t.is_audio() && t.pregap_start == 0)?;
        let back = lba.wrapping_neg();
        (1..=super::LBA_OFFSET).contains(&back).then_some(first)
    }

    /// The type of sector `lba` as READ CD's expected sector type
    /// numbers them (1 CD-DA, 2 Mode 1, 3 Mode 2 formless, 4 Mode 2
    /// Form 1, 5 Mode 2 Form 2): what a drive reads there when the
    /// command asks for any type. None for a sector not on the disc.
    pub fn sector_type(&self, lba: u32) -> Option<u8> {
        let track = self.track_at(lba).or_else(|| self.lead_pregap(lba))?;
        Some(match track.mode {
            TrackMode::Audio => 1,
            TrackMode::Mode1_2048 | TrackMode::Mode1_2352 => 2,
            TrackMode::Mode2_2336 | TrackMode::Mode2_2352 => {
                // The submode of an XA sector's subheader says its form
                // (bit 5), whatever else it holds; one of Form 1 with none
                // of video, audio or data (bits 1 to 3) is formless. The
                // subheader is read as the image stores it, of a sector
                // whose EDC fails too: the read itself then reports that
                // sector as one the drive can't read. A sector of the first
                // track's pregap below sector 0 is read where the image
                // keeps it (`Lead`), or as the record beside the image has
                // it where that says that it is empty.
                let mut raw = [0u8; RAW_SECTOR];
                let at = if track.mode == TrackMode::Mode2_2336 { 16 } else { 0 };
                let read = match self.lead_at(lba) {
                    Some(_) if self.pregap_read(lba) == Reading::Empty => {
                        self.read_raw(lba, &mut raw)
                    }
                    Some((file, offset)) => self.files[file].read_at(offset, &mut raw[at..]),
                    None => self.read_stored(track, lba, 0, &mut raw[at..]),
                };
                let submode = match read {
                    Ok(()) => raw[18],
                    Err(_) => 0,
                };
                match submode {
                    s if s & 0x20 != 0 => 5,
                    s if s & 0x0E == 0 => 3,
                    _ => 4,
                }
            }
        })
    }

    /// The first data track of the last session that has one, where the
    /// file system is: a disc written in several sessions has its latest
    /// volume descriptors there, and a CD Extra its audio tracks before.
    pub fn data_track(&self) -> Option<&Track> {
        let session = self
            .tracks
            .iter()
            .filter(|t| !t.is_audio())
            .map(|t| t.session)
            .max()?;
        self.tracks
            .iter()
            .find(|t| !t.is_audio() && t.session == session)
    }

    /// The disc's media catalog number, 13 digits, if the image keeps it.
    pub fn mcn(&self) -> Option<&str> {
        self.mcn.as_deref()
    }

    /// The data position measurement of the disc, if the image keeps it:
    /// where reads find their sectors (`timing::Geometry`).
    pub fn dpm(&self) -> Option<&super::dpm::Dpm> {
        self.dpm.as_ref()
    }

    /// `len` bytes of sector `lba` from `skip` on, as the file has them;
    /// zeros for the parts of a gap that aren't in the file.
    fn read_stored(&self, track: &Track, lba: u32, skip: u64, buf: &mut [u8]) -> io::Result<()> {
        let Some(span) = track.span(lba) else {
            buf.fill(0);
            return Ok(());
        };
        let at = span.offset + (lba - span.start) as u64 * span.stride + skip;
        self.files[span.file].read_at(at, buf)
    }

    /// The 2048 bytes of user data of data sector `lba`. Fails with
    /// `UnreadableSector` on a sector a drive can't read.
    pub fn read_data(&self, lba: u32, buf: &mut [u8; DATA_SECTOR]) -> io::Result<()> {
        if let Some(track) = self.lead_pregap(lba) {
            let mut raw = [0u8; RAW_SECTOR];
            self.read_lead(track, lba, &mut raw)?;
            // Mode 1's user data follows the header, Mode 2 Form 1's the
            // subheader too.
            let at = if raw[15] == 1 { 16 } else { 24 };
            buf.copy_from_slice(&raw[at..at + DATA_SECTOR]);
            return Ok(());
        }
        let track = self.track_at(lba).filter(|t| !t.is_audio()).ok_or_else(out_of_range)?;
        if let TrackMode::Mode1_2352 | TrackMode::Mode2_2352 = track.mode {
            let mut raw = [0u8; RAW_SECTOR];
            self.read_stored(track, lba, 0, &mut raw)?;
            check_readable(track, lba, &raw)?;
            let at = track.mode.data_offset() as usize;
            buf.copy_from_slice(&raw[at..at + DATA_SECTOR]);
            return Ok(());
        }
        self.read_stored(track, lba, track.mode.data_offset(), buf)
    }

    /// Up to `buf.len()` bytes of a file on the disc from byte `pos` on.
    /// Returns how many there were.
    pub fn read_extent(&self, extent: &Extent, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        let size = extent.size as u64;
        if pos >= size {
            return Ok(0);
        }
        let len = buf.len().min((size - pos) as usize);
        let mut sector = [0u8; DATA_SECTOR];
        let mut done = 0;
        while done < len {
            let at = pos + done as u64;
            let lba = extent.lba + (at / DATA_SECTOR as u64) as u32;
            let skip = (at % DATA_SECTOR as u64) as usize;
            let n = (DATA_SECTOR - skip).min(len - done);
            self.read_data(lba, &mut sector)?;
            buf[done..done + n].copy_from_slice(&sector[skip..skip + n]);
            done += n;
        }
        Ok(len)
    }

    /// The whole 2352 bytes of sector `lba`. Sectors the image stores
    /// without sync and header get them, as a drive reads them off the disc
    /// (the error correction codes stay zero). Fails with `UnreadableSector`
    /// on a data sector a drive can't read.
    pub fn read_raw(&self, lba: u32, buf: &mut [u8; RAW_SECTOR]) -> io::Result<()> {
        if let Some(track) = self.lead_pregap(lba) {
            return self.read_lead(track, lba, buf);
        }
        let track = self.track_at(lba).ok_or_else(out_of_range)?;
        match track.mode {
            TrackMode::Audio => {
                self.read_stored(track, lba, 0, buf)?;
                if track.span(lba).is_some_and(|s| self.files[s.file].swap) {
                    swap_samples(buf);
                }
                Ok(())
            }
            TrackMode::Mode1_2352 | TrackMode::Mode2_2352 => {
                self.read_stored(track, lba, 0, buf)?;
                check_readable(track, lba, buf)
            }
            TrackMode::Mode1_2048 | TrackMode::Mode2_2336 => {
                with_header(track.mode, lba, buf, |data| self.read_stored(track, lba, 0, data))
            }
        }
    }

    /// The whole 2352 bytes of sector `lba` of `track`'s pregap below
    /// sector 0 (`lead_pregap`), as the image keeps it (`Lead`).
    ///
    /// A drive reads the pregap's last 100 sectors and doesn't reach the
    /// 50 before them (`PREGAP_REACH`), whatever the image keeps there.
    /// Most images keep none of it. A sector the image doesn't keep reads
    /// in one of two ways (`missing_pregap`): as the drive in
    /// `tests/devices/data/cd-drive-pregap.md` read its pressed disc's, a
    /// sector of the track's mode with zero data, its EDC and ECC in place
    /// (`zero_lead`), or failing as a sector a drive can't read
    /// (`Unreadable::NotStored`), since a disc can also hold such sectors,
    /// or data that the image lost. A stored sector of 2352 bytes without
    /// the sync a drive reads, or whose EDC fails, can't be read.
    fn read_lead(&self, track: &Track, lba: u32, buf: &mut [u8; RAW_SECTOR]) -> io::Result<()> {
        self.check_reach(lba)?;
        let (file, at) = match self.pregap_on_image(lba) {
            OnImage::Stored { file, offset } => (file, offset),
            OnImage::KeptEmpty { file, offset } => {
                // The image's own has its subheader, unless it is filler.
                let kept = self.read_kept_lead(track, lba, (file, offset), buf);
                let data = if buf[15] == 1 { 16 } else { 24 };
                if kept.is_err() || buf[data..data + DATA_SECTOR].iter().any(|&b| b != 0) {
                    zero_lead(track.mode, lba, buf);
                }
                return Ok(());
            }
            OnImage::Lost => return Err(unreadable(lba, Unreadable::NotStored)),
            OnImage::Fails => return Err(unreadable(lba, Unreadable::Recorded)),
            said => {
                if self.missing_pregap(said) == MissingPregap::Unreadable {
                    return Err(unreadable(lba, Unreadable::NotStored));
                }
                zero_lead(track.mode, lba, buf);
                return Ok(());
            }
        };
        self.read_kept_lead(track, lba, (file, at), buf)
    }

    /// Sector `lba` of `track`'s pregap below sector 0, which the image
    /// keeps in the file and at the byte `at`.
    fn read_kept_lead(
        &self,
        track: &Track,
        lba: u32,
        (file, at): (usize, u64),
        buf: &mut [u8; RAW_SECTOR],
    ) -> io::Result<()> {
        let file = &self.files[file];
        match track.mode {
            TrackMode::Mode1_2352 | TrackMode::Mode2_2352 => {
                file.read_at(at, buf)?;
                // Zeros there stand for a pregap the dumper didn't read;
                // other bytes without the sync, for a sector it couldn't.
                if super::zero_filled(buf) {
                    return Err(unreadable(lba, Unreadable::NotStored));
                }
                if buf[..12] != SYNC {
                    return Err(unreadable(lba, Unreadable::NoSync));
                }
                if super::edc_fails(buf) {
                    return Err(unreadable(lba, Unreadable::EdcFails));
                }
                Ok(())
            }
            mode => with_header(mode, lba, buf, |data| file.read_at(at, data)),
        }
    }

    /// What the record beside the image says of sector `lba` of the first
    /// track's pregap, where it counts (`pregap_on_image`).
    fn pregap_read(&self, lba: u32) -> Reading {
        let record = self.record.as_ref().filter(|_| self.pregap.get() == CdPregap::Auto);
        record.map_or(Reading::NotRead, |(record, _)| record.read(lba))
    }

    /// What the image says of sector `lba` of the first track's pregap
    /// below sector 0. Everything that tells what the disc held there
    /// belongs here, sector by sector.
    ///
    /// The record beside the image counts with `CdPregap::Auto` alone: a
    /// setting of zeros or unreadable holds as it does without one.
    ///
    /// A sector that the dump's drive didn't return, or returned with
    /// errors, fails, as the record's format says, whatever the image keeps
    /// for it: a Track 0 file can hold filler there. One with data that the
    /// image lost fails too. That stands for the data, which a drive would
    /// return with the disc: zeros would be wrong data.
    fn pregap_on_image(&self, lba: u32) -> OnImage {
        match (self.pregap_read(lba), self.lead_at(lba)) {
            (Reading::Fails, _) => OnImage::Fails,
            (Reading::Empty, Some((file, offset))) => OnImage::KeptEmpty { file, offset },
            (_, Some((file, offset))) => OnImage::Stored { file, offset },
            (Reading::Data, None) => OnImage::Lost,
            (Reading::Empty, None) => OnImage::Empty,
            (Reading::NotRead, None) if self.lead.is_some() => OnImage::Empty,
            (Reading::NotRead, None) => OnImage::Unknown,
        }
    }

    /// How a sector of the first track's pregap that the image doesn't
    /// keep, and says `said` of, reads. A setting of zeros or unreadable
    /// holds for all of them. With `CdPregap::Auto` the image decides, and
    /// where it says nothing, the program that reads (`read_for`), else
    /// zeros.
    fn missing_pregap(&self, said: OnImage) -> MissingPregap {
        match (self.pregap.get(), said) {
            (CdPregap::Unreadable, _) => MissingPregap::Unreadable,
            (CdPregap::Auto, OnImage::Unknown) => {
                if self.guess.get() == Guess::None {
                    self.guess.set(Guess::Taken);
                }
                self.reader.get().unwrap_or_default()
            }
            _ => MissingPregap::Zeros,
        }
    }

    /// Fail as a drive does on sector `lba` if it doesn't reach it: one
    /// of the first 50 sectors of a data track 1's pregap, LBA -150 to
    /// -101 (`PREGAP_REACH`). The drive doesn't get there, so a read of
    /// any part of the sector fails, its subchannel alone included.
    pub fn check_reach(&self, lba: u32) -> io::Result<()> {
        match self.lead_pregap(lba) {
            Some(_) if lba.wrapping_neg() > PREGAP_REACH => {
                Err(unreadable(lba, Unreadable::OutOfReach))
            }
            _ => Ok(()),
        }
    }

    /// Where the image keeps sector `lba` of the first track's pregap
    /// below sector 0 (`Lead`): the file and the byte offset there that
    /// the sector starts at, if it keeps it.
    fn lead_at(&self, lba: u32) -> Option<(usize, u64)> {
        let back = lba.wrapping_neg();
        let lead = self.lead.filter(|l| (1..=l.count).contains(&back))?;
        Some((lead.file, lead.offset + (lead.count - back) as u64 * lead.stride))
    }

    /// Sector `lba` of an audio track as stereo samples: 588 frames. Data
    /// sectors play as silence.
    pub fn read_audio(&self, lba: u32, out: &mut Vec<(i16, i16)>) -> io::Result<()> {
        let mut raw = [0u8; RAW_SECTOR];
        match self.track_at(lba) {
            Some(t) if t.is_audio() => self.read_raw(lba, &mut raw)?,
            _ => {}
        }
        out.extend(
            raw.as_chunks::<4>().0.iter().map(|c| (i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]]))),
        );
        Ok(())
    }

    /// The 96 bytes of P-W subchannel of sector `lba`, each channel's 12
    /// after the one before: as the image keeps them, in its files or in
    /// a subchannel file beside it (`SubFile`), and where it keeps none
    /// (or only Q), P and Q as the disc's layout makes them, with R-W
    /// zero.
    pub fn read_subchannel(&self, lba: u32, out: &mut [u8; 96]) -> io::Result<()> {
        let track = self
            .track_at(lba)
            .or_else(|| self.lead_pregap(lba))
            .ok_or_else(out_of_range)?;
        out.fill(0);
        // P marks the pause before a track, the first track's below
        // sector 0 (`lead_pregap`) included.
        if before_start(track, lba) {
            out[..12].fill(0xFF);
        }
        out[12..24].copy_from_slice(&made_q(track, lba));
        if let Some(span) = track.span(lba) {
            let at = span.offset + (lba - span.start) as u64 * span.stride + span.stride
                - span.subcode.bytes();
            match span.subcode {
                Subcode::None => {}
                Subcode::Linear => return self.files[span.file].read_at(at, out),
                Subcode::Interleaved => {
                    let mut raw = [0u8; 96];
                    self.files[span.file].read_at(at, &mut raw)?;
                    *out = super::deinterleave_subchannel(&raw);
                    return Ok(());
                }
                Subcode::Q => return self.files[span.file].read_at(at, &mut out[12..24]),
            }
        }
        match &self.sub_file {
            Some(sub) => sub.read(lba, out),
            None => Ok(()),
        }
    }

    /// Where the Q subchannel of sector `lba` says it is: the image's Q
    /// where it keeps a position there with a good CRC; else, as a drive
    /// that reads a Q it can't use reports the last good one, where the
    /// disc's layout has the sector.
    pub fn q_position(&self, lba: u32) -> Option<QPosition> {
        let track = self.track_at(lba).or_else(|| self.lead_pregap(lba))?;
        let mut sub = [0u8; 96];
        let stored = self
            .read_subchannel(lba, &mut sub)
            .ok()
            .and_then(|()| decode_q(&sub[12..24]));
        stored.or_else(|| decode_q(&made_q(track, lba)))
    }
}

/// A file of 96 bytes of subchannel for every sector, which dumping
/// programs write beside the image: CloneCD's and DiscImageCreator's
/// `.sub` keep each of P to W's 12 bytes after the one before, from
/// sector 0; redumper's `.subcode` keeps them raw, interleaved as a drive
/// reads them, from the lead-in on (sector -45150) to past the lead-out's
/// start.
struct SubFile {
    path: PathBuf,
    backing: Backing,
    /// The sector of the file's first 96 bytes (before 0 in the lead-in).
    first: i64,
    /// Its subchannel is raw, interleaved.
    interleaved: bool,
}

/// How many places of a subchannel file `SubFile::vote` looks at.
const SUB_SAMPLES: u64 = 64;

/// The sector of the first entry of redumper's `.subcode`: the lead-in's
/// start, 10 minutes before the disc's sector 0 (its `LBA_START`).
const REDUMPER_FIRST: i64 = -45150;

impl SubFile {
    /// The subchannel file at `path` of the disc whose tracks are
    /// `tracks`, with its layout: whether it is interleaved, and the sector
    /// of its first entry. The layouts tried are those of the programs
    /// that write such files (CloneCD's and DiscImageCreator's from sector
    /// 0, redumper's from the lead-in, either interleaved or not), and the
    /// one the Qs of entries spread over the file agree on (`vote`). Each
    /// is checked at sectors of the disc (`probes`), not of the file, so a
    /// small disc whose file is mostly lead-in is checked at its own
    /// sectors: of those whose Q has a good CRC, the layout whose Qs give
    /// the sector itself at the most is taken, the documented ones first
    /// on a tie. Fails, saying why, if the size isn't whole entries, no
    /// layout has a Q in place, more Qs are out of place than in it, or
    /// the Qs of some track all put it elsewhere: a file of another disc,
    /// or of a disc of several sessions that leaves out the gap between
    /// them. A file with no entry for some sectors of the disc is taken;
    /// those sectors read the subchannel the layout makes (`missing`).
    fn open(path: &Path, tracks: &[Track]) -> Result<Self, String> {
        let backing = Backing::open(path, FileFormat::Binary)?;
        if backing.len == 0 || backing.len % 96 != 0 {
            return Err(format!(
                "its {} bytes aren't whole sectors of 96 bytes",
                backing.len
            ));
        }
        let entries = (backing.len / 96) as i64;
        let mut layouts: Vec<(i64, bool)> = Vec::new();
        for first in [0, REDUMPER_FIRST] {
            layouts.extend([(first, false), (first, true)]);
        }
        if let Some(voted) = Self::vote(&backing).filter(|l| !layouts.contains(l)) {
            layouts.push(voted);
        }
        let probes = probes(tracks);
        // For each layout, the Qs in place and out of place, by track.
        type Counts = Vec<(u32, u32)>;
        let mut best: Option<((i64, bool), Counts)> = None;
        let total = |counts: &[(u32, u32)]| counts.iter().fold(0, |n, c| n + c.0);
        let mut firsts: Vec<i64> = layouts.iter().map(|l| l.0).collect();
        firsts.dedup();
        for first in firsts {
            // The entries are read once for both of the layouts.
            let mut counts = [vec![(0u32, 0u32); tracks.len()], vec![(0, 0); tracks.len()]];
            for &(track, lba) in &probes {
                let entry = lba as i64 - first;
                if !(0..entries).contains(&entry) {
                    continue;
                }
                let mut sub = [0u8; 96];
                backing
                    .read_at(entry as u64 * 96, &mut sub)
                    .map_err(|e| e.to_string())?;
                for (interleaved, counts) in [false, true].into_iter().zip(counts.iter_mut()) {
                    let linear = match interleaved {
                        true => super::deinterleave_subchannel(&sub),
                        false => sub,
                    };
                    // The lead-in's Q has track 0, and its TOC in place of
                    // the sector's address.
                    if let Some(q) = decode_q(&linear[12..24]).filter(|q| q.track != 0) {
                        match q.absolute == lba {
                            true => counts[track].0 += 1,
                            false => counts[track].1 += 1,
                        }
                    }
                }
            }
            for (interleaved, counts) in [false, true].into_iter().zip(counts) {
                let layout = (first, interleaved);
                if !layouts.contains(&layout) {
                    continue;
                }
                if best.as_ref().is_none_or(|(_, b)| total(&counts) > total(b)) {
                    best = Some((layout, counts));
                }
            }
        }
        // `best` changed only for more Qs in place, so a tie keeps the
        // layout tried first.
        let no_layout = || "its Q subchannel doesn't say which sector each entry is".to_string();
        let ((first, interleaved), counts) = best.ok_or_else(no_layout)?;
        let (good, bad) = counts.iter().fold((0, 0), |(g, b), c| (g + c.0, b + c.1));
        if good == 0 || bad >= good {
            return Err(no_layout());
        }
        if let Some((track, _)) = tracks
            .iter()
            .zip(&counts)
            .find(|(_, c)| c.0 == 0 && c.1 > 0)
        {
            return Err(format!(
                "its Qs put the sectors of track {} elsewhere than the image does (a file of \
                 another disc, or of a disc of several sessions that leaves out the gap between \
                 them)",
                track.number
            ));
        }
        Ok(SubFile {
            path: path.to_path_buf(),
            backing,
            first,
            interleaved,
        })
    }

    /// The layout most Qs with a good CRC and a place in a track agree on,
    /// of entries spread over the file, when that is more than half of
    /// them: the layout of a file that no program named in `open` wrote.
    fn vote(backing: &Backing) -> Option<(i64, bool)> {
        let entries = backing.len / 96;
        let mut votes: Vec<((i64, bool), u32)> = Vec::new();
        let mut decoded = 0;
        let samples = entries.min(SUB_SAMPLES);
        for k in 0..samples {
            let entry = k * entries / samples;
            let mut sub = [0u8; 96];
            backing.read_at(entry * 96, &mut sub).ok()?;
            for interleaved in [false, true] {
                let linear = match interleaved {
                    true => super::deinterleave_subchannel(&sub),
                    false => sub,
                };
                let Some(q) = decode_q(&linear[12..24]).filter(|q| q.track != 0) else {
                    continue;
                };
                decoded += 1;
                // A sector of the first track's pregap has wrapped below
                // 0, and is the negative number it is.
                let layout = (q.absolute as i32 as i64 - entry as i64, interleaved);
                match votes.iter_mut().find(|(l, _)| *l == layout) {
                    Some((_, n)) => *n += 1,
                    None => votes.push((layout, 1)),
                }
            }
        }
        let (layout, n) = votes.into_iter().max_by_key(|&(_, n)| n)?;
        (n * 2 > decoded).then_some(layout)
    }

    /// The sector after the file's last entry.
    fn end(&self) -> i64 {
        self.first + (self.backing.len / 96) as i64
    }

    /// The sectors of a disc whose lead-out starts at `leadout` that the
    /// file has no entry for, as ranges.
    fn missing(&self, leadout: u32) -> Vec<(i64, i64)> {
        let leadout = leadout as i64;
        let before = (0, self.first.min(leadout));
        let after = (self.end().max(0), leadout);
        [before, after].into_iter().filter(|(a, b)| a < b).collect()
    }

    /// The file's layout and the sectors it has, for the log.
    fn describe(&self) -> String {
        let layout = match self.interleaved {
            true => "raw P-W as redumper writes it",
            false => "P to W one channel after the other, as CloneCD writes it",
        };
        format!("{}, sectors {} to {}", layout, self.first, self.end() - 1)
    }

    /// Where sector `lba`'s entry is in the file, if it has one. A sector
    /// below 0, in the first track's pregap, has wrapped (`lead_pregap`):
    /// a file from the lead-in on has it.
    fn entry(&self, lba: u32) -> Option<u64> {
        let entry = u64::try_from(lba as i32 as i64 - self.first).ok()?;
        (entry < self.backing.len / 96).then_some(entry * 96)
    }

    /// Sector `lba`'s subchannel into `out`, each channel's 12 bytes after
    /// the one before; `out` stays as it is for a sector the file has no
    /// entry for.
    fn read(&self, lba: u32, out: &mut [u8; 96]) -> io::Result<()> {
        let Some(at) = self.entry(lba) else {
            return Ok(());
        };
        self.backing.read_at(at, out)?;
        if self.interleaved {
            *out = super::deinterleave_subchannel(out);
        }
        Ok(())
    }
}

/// What `sub_file` found beside an image.
struct SubLookup {
    /// The subchannel file to read.
    found: Option<SubFile>,
    /// The files named as one that `SubFile::open` refused, and why.
    refused: Vec<(PathBuf, String)>,
}

/// The files that may be the subchannel file of the image at `path`
/// whose data files are named `files` (as a CUE sheet or a descriptor
/// names them), in the order they are tried: of the files in the image's
/// folder, in any case, those with the name of the image or of one of its
/// data files and the extension `.sub` or `.subcode`, in that order. Every
/// image format that reads one looks for it here, and only here: a file
/// elsewhere, as in the `archival` folder of a disc archiver's dump, is
/// copied beside the image under one of these names.
fn sub_file_paths<'a>(path: &Path, files: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    let stem = |name: &str| {
        let file = name.rsplit(['\\', '/']).next()?;
        Some(Path::new(file).file_stem()?.to_string_lossy().into_owned())
    };
    let stems = path
        .file_name()
        .and_then(|n| stem(&n.to_string_lossy()))
        .into_iter()
        .chain(files.filter_map(stem));
    let mut names: Vec<String> = Vec::new();
    for s in stems {
        for ext in ["sub", "subcode"] {
            let name = format!("{}.{}", s, ext);
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                names.push(name);
            }
        }
    }
    // A sheet of many files has many names to look for: the folder is
    // listed once, for those that aren't there as they are spelt.
    let dir = dir_of(path);
    let mut listing: Option<Vec<PathBuf>> = None;
    let mut found: Vec<PathBuf> = Vec::new();
    for name in &names {
        let exact = dir.join(name);
        let path = if hostfs::is_file(&exact) {
            Some(exact)
        } else {
            let listing = listing.get_or_insert_with(|| {
                hostfs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .map(|entry| entry.path)
                    .collect()
            });
            listing
                .iter()
                .find(|p| {
                    p.file_name()
                        .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name))
                        && hostfs::is_file(p)
                })
                .cloned()
        };
        // On a host that ignores case two names can find one file.
        if let Some(path) = path.filter(|p| !found.contains(p)) {
            found.push(path);
        }
    }
    found
}

/// Of the files `named` (`sub_file_paths`), the first that
/// `SubFile::open` takes as the subchannel of the disc of `tracks`.
fn sub_file(named: &[PathBuf], tracks: &[Track]) -> SubLookup {
    let mut refused = Vec::new();
    let mut open = |path: &PathBuf| {
        crate::beside::read(path)
            .and_then(|()| SubFile::open(path, tracks))
            .map_err(|why| refused.push((path.clone(), why)))
            .ok()
    };
    let found = named.iter().find_map(|path| crate::beside::if_taken(|| open(path)));
    SubLookup { found, refused }
}

/// The sectors `SubFile::open` checks a subchannel file at, each with the
/// index of its track in `tracks`: a track's first and last sectors, those
/// either side of its INDEX 01, and seven spread between.
fn probes(tracks: &[Track]) -> Vec<(usize, u32)> {
    let mut out = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let len = (t.end - t.pregap_start) as u64;
        let mut lbas = vec![
            t.pregap_start,
            t.start.wrapping_sub(1),
            t.start,
            t.start + 1,
            t.end.wrapping_sub(1),
        ];
        lbas.extend((1..8).map(|k| t.pregap_start + (len * k / 8) as u32));
        lbas.retain(|l| (t.pregap_start..t.end).contains(l));
        lbas.sort_unstable();
        lbas.dedup();
        out.extend(lbas.into_iter().map(|l| (i, l)));
    }
    out
}

/// `v` in binary-coded decimal.
fn bcd(v: u32) -> u8 {
    (((v / 10 % 10) << 4) | (v % 10)) as u8
}

/// CCITT's CRC-16 of `data`: polynomial x^16 + x^12 + x^5 + 1, from 0.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |crc, &b| {
        (0..8).fold(crc ^ (b as u16) << 8, |c, _| {
            if c & 0x8000 != 0 {
                c << 1 ^ 0x1021
            } else {
                c << 1
            }
        })
    })
}

/// The CRC the Q subchannel keeps of its first 10 bytes, inverted.
fn q_crc(q: &[u8]) -> u16 {
    !crc16(&q[..10])
}

/// The Q subchannel of sector `lba` of `track` as a pressed disc has it:
/// the position (ADR 1) and its CRC. In a pregap the relative time counts
/// down to 0 at its last sector.
fn made_q(track: &Track, lba: u32) -> [u8; 12] {
    let (index, relative) = match before_start(track, lba) {
        true => (0, track.start.wrapping_sub(lba) - 1),
        false => (1, lba - track.start),
    };
    let msf = |frames: u32| {
        [
            bcd(frames / 75 / 60),
            bcd(frames / 75 % 60),
            bcd(frames % 75),
        ]
    };
    let mut q = [0u8; 12];
    q[0] = track.control << 4 | 1;
    q[1] = bcd(track.number as u32);
    q[2] = index;
    q[3..6].copy_from_slice(&msf(relative));
    q[7..10].copy_from_slice(&msf(lba.wrapping_add(super::LBA_OFFSET)));
    let crc = q_crc(&q);
    q[10..12].copy_from_slice(&crc.to_be_bytes());
    q
}

/// Whether sector `lba` is in the pregap of `track`, before its start. A
/// sector of the first track's pregap below sector 0 (`lead_pregap`) has
/// wrapped round to the top of the range, and counts as the negative
/// number it is.
fn before_start(track: &Track, lba: u32) -> bool {
    (lba.wrapping_sub(track.start) as i32) < 0
}

/// The position a Q subchannel of ADR 1 gives, if its CRC is good.
fn decode_q(q: &[u8]) -> Option<QPosition> {
    if q[0] & 0x0F != 1 || u16::from_be_bytes([q[10], q[11]]) != q_crc(q) {
        return None;
    }
    let from_bcd =
        |b: u8| (b >> 4 < 10 && b & 0x0F < 10).then_some((b >> 4) as u32 * 10 + (b & 0x0F) as u32);
    let frames = |m: &[u8]| Some((from_bcd(m[0])? * 60 + from_bcd(m[1])?) * 75 + from_bcd(m[2])?);
    Some(QPosition {
        control: q[0] >> 4,
        track: from_bcd(q[1])? as u8,
        index: from_bcd(q[2])? as u8,
        relative: frames(&q[3..6])?,
        absolute: frames(&q[7..10])?.wrapping_sub(super::LBA_OFFSET),
    })
}

/// How much of a track file `FileReader` reads at once.
const READ_AHEAD: u64 = 0x10000;

/// A track file on the host, read in blocks of `READ_AHEAD` bytes, the
/// last of which it keeps. Programs read a disc in pieces of a sector or
/// less (Microsoft Setup copies a file 1 KB at a time, which reads every
/// sector twice), and one host read for each, a seek and a read, costs
/// more than the copy: on a hard disk whose cache doesn't hold the image
/// yet, about 100 us. Read a block at a time, a run of such reads is one
/// host read for every 64 KB, and the others copy from memory. The disc
/// is read-only, so the block kept is never out of date.
struct FileReader {
    file: File,
    /// Where the block kept starts, in the file's sector data, and its
    /// bytes; empty before the first read.
    block_at: u64,
    block: Vec<u8>,
}

impl FileReader {
    fn new(file: File) -> Self {
        FileReader {
            file,
            block_at: 0,
            block: Vec::new(),
        }
    }

    /// Fill `buf` from byte `at` of the sector data, which starts at
    /// `offset` in the file and is `len` bytes long; `buf` ends within
    /// it.
    fn read_at(&mut self, offset: u64, len: u64, at: u64, buf: &mut [u8]) -> io::Result<()> {
        let end = at + buf.len() as u64;
        if !self.holds(at, end) && buf.len() as u64 <= READ_AHEAD {
            // The block `at` is in, or a block from `at` where the piece
            // reaches past that one's end.
            let aligned = at - at % READ_AHEAD;
            let start = if end <= aligned + READ_AHEAD {
                aligned
            } else {
                at
            };
            let size = READ_AHEAD.min(len - start) as usize;
            self.block.resize(size, 0);
            // A file shorter than its header says (a WAVE file cut short)
            // fills the block only up to its end. A piece past that is
            // read on its own below and fails as a read of the file does.
            match self.fill_block(offset + start) {
                Ok(got) => {
                    self.block.truncate(got);
                    self.block_at = start;
                }
                Err(_) => self.block.clear(),
            }
        }
        if self.holds(at, end) {
            let from = (at - self.block_at) as usize;
            buf.copy_from_slice(&self.block[from..from + buf.len()]);
            return Ok(());
        }
        self.file.seek(SeekFrom::Start(offset + at))?;
        self.file.read_exact(buf)
    }

    /// Whether the block kept has the bytes from `at` to `end`.
    fn holds(&self, at: u64, end: u64) -> bool {
        at >= self.block_at && end <= self.block_at + self.block.len() as u64
    }

    /// Fill the block from byte `pos` of the file, or as much of it as the
    /// file has from there; returns how many bytes that is.
    fn fill_block(&mut self, pos: u64) -> io::Result<usize> {
        self.file.seek(SeekFrom::Start(pos))?;
        let mut got = 0;
        while got < self.block.len() {
            match self.file.read(&mut self.block[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(got)
    }
}

impl Backing {
    fn open(path: &Path, format: FileFormat) -> Result<Self, String> {
        let error = |e: io::Error| format!("{}: {}", path.display(), e);
        let mut file = File::open(path).map_err(error)?;
        let total = file.len().map_err(error)?;
        let (data_offset, len) = match format {
            // A WAVE file of CD audio is read as it is; any other (another
            // rate, or a compressed file the sheet calls WAVE, as many do)
            // is decoded.
            FileFormat::Wave => match wave_data(&mut file) {
                Ok((WaveFormat { channels: 2, rate: 44_100, bits: 16 }, offset, size)) => (offset, size),
                _ => return Self::decoded(path),
            },
            FileFormat::Compressed => return Self::decoded(path),
            _ => (0, total),
        };
        let source = Source::File(RefCell::new(FileReader::new(file)));
        Ok(Backing {
            source,
            data_offset,
            len,
            swap: format == FileFormat::Motorola,
        })
    }

    /// A compressed audio file, decoded to CD audio as it is read. Its
    /// length is rounded up to whole sectors, the last one padded with
    /// silence.
    #[cfg(feature = "cdaudio")]
    fn decoded(path: &Path) -> Result<Self, String> {
        let track = super::decoded::DecodedTrack::open(path)?;
        let len = track.byte_len().next_multiple_of(RAW_SECTOR as u64);
        Ok(Backing { source: Source::Decoded(RefCell::new(track)), data_offset: 0, len, swap: false })
    }

    #[cfg(not(feature = "cdaudio"))]
    fn decoded(path: &Path) -> Result<Self, String> {
        Err(format!("{}: this rust-dos can't play compressed audio files", path.display()))
    }

    /// Fill `buf` from byte `at` of the sector data; past the end of the
    /// file reads zeros.
    fn read_at(&self, at: u64, buf: &mut [u8]) -> io::Result<()> {
        buf.fill(0);
        if at >= self.len {
            return Ok(());
        }
        let n = buf.len().min((self.len - at) as usize);
        let pos = self.data_offset + at;
        match &self.source {
            Source::File(file) => {
                file.borrow_mut()
                    .read_at(self.data_offset, self.len, at, &mut buf[..n])
            }
            Source::Memory(data) => match data.read_at(pos, &mut buf[..n]) {
                true => Ok(()),
                false => Err(io::ErrorKind::UnexpectedEof.into()),
            },
            #[cfg(feature = "cdaudio")]
            Source::Decoded(track) => {
                track.borrow_mut().read_at(pos, &mut buf[..n]);
                Ok(())
            }
            Source::Folder(disc, open) => {
                disc.read_at(pos, &mut buf[..n], &mut open.borrow_mut());
                Ok(())
            }
            #[cfg(feature = "chd")]
            Source::Chd(disc) => disc.borrow_mut().read_at(pos, &mut buf[..n]),
        }
    }
}

/// A CHD file starts with these bytes.
const CHD_MAGIC: &[u8; 8] = b"MComprHD";

/// Whether `path` is a CHD file: named .chd, or starting as one does.
fn is_chd(path: &Path) -> bool {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("chd")) {
        return true;
    }
    let mut magic = [0u8; 8];
    File::open(path).is_ok_and(|mut f| f.read_exact(&mut magic).is_ok()) && &magic == CHD_MAGIC
}

/// Whether `path` is a BlindWrite descriptor: named .b5t or .b6t, or
/// starting as one does.
fn is_b6t(path: &Path) -> bool {
    is_descriptor(path, &["b5t", "b6t"], super::b6t::SIGNATURE)
}

/// Whether `path` is an Alcohol 120% descriptor: named .mds, or starting
/// as one does.
fn is_mds(path: &Path) -> bool {
    is_descriptor(path, &["mds"], super::mds::SIGNATURE)
}

/// Whether `path` has one of `extensions`, or starts with `signature`.
fn is_descriptor(path: &Path, extensions: &[&str], signature: &[u8; 16]) -> bool {
    if path
        .extension()
        .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
    {
        return true;
    }
    let mut magic = [0u8; 16];
    File::open(path).is_ok_and(|mut f| f.read_exact(&mut magic).is_ok()) && &magic == signature
}

/// The data files the Alcohol 120% descriptor at `path` names, each found
/// or why not; none if it can't be read.
fn mds_files(path: &Path) -> Vec<Result<PathBuf, String>> {
    let Some(disc) = hostfs::read(path)
        .ok()
        .and_then(|d| super::mds::parse(&d).ok())
    else {
        return Vec::new();
    };
    mds_files_of(path, &disc)
}

/// The files the Alcohol 120% descriptor `disc` at `path` keeps its
/// sectors in, each found or why not.
fn mds_files_of(path: &Path, disc: &super::mds::Descriptor) -> Vec<Result<PathBuf, String>> {
    let mut files: Vec<Result<PathBuf, String>> = Vec::new();
    for file in disc.files() {
        let file = mds_data_file(path, file);
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

/// The names of the data files of the Alcohol 120% descriptor `disc` at
/// `path`, as `mds::data_file` makes them of the names it keeps.
fn mds_file_names(path: &Path, disc: &super::mds::Descriptor) -> Vec<String> {
    disc.files()
        .into_iter()
        .map(|name| mds_data_name(path, name))
        .collect()
}

/// The name of the data file `name` of the Alcohol 120% descriptor at
/// `path` (`mds::data_file`).
fn mds_data_name(path: &Path, name: &str) -> String {
    let descriptor = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    super::mds::data_file(&descriptor, name)
}

/// The data file `name` of the Alcohol 120% descriptor at `path`
/// (`mds::data_file`), found beside it in any case.
fn mds_data_file(path: &Path, name: &str) -> Result<PathBuf, String> {
    find_file(dir_of(path), &mds_data_name(path, name))
}

/// The name of a file beside the CUE sheet, for the log only.
pub(super) fn cue_companion(path: &Path, extension: &str) -> Option<String> {
    let name = path.with_extension(extension);
    let file = find_in(dir_of(path), &name.file_name()?.to_string_lossy(), |p| {
        hostfs::is_file(p)
    })?;
    Some(file.file_name()?.to_string_lossy().into_owned())
}

/// The `.bwa` file of DPM data beside the BlindWrite descriptor at `path`,
/// if there is one.
fn bwa_file(path: &Path) -> Option<PathBuf> {
    let name = path.with_extension("bwa");
    find_in(dir_of(path), &name.file_name()?.to_string_lossy(), |p| {
        hostfs::is_file(p)
    })
}

/// The files the BlindWrite descriptor at `path` keeps its sectors in,
/// each found or why not, and its `.bwa` file if there is one; none if it
/// can't be read.
fn b6t_files(path: &Path) -> Vec<Result<PathBuf, String>> {
    let Some(disc) = hostfs::read(path)
        .ok()
        .and_then(|d| super::b6t::parse(&d).ok())
    else {
        return Vec::new();
    };
    // Blocks name a file once each, in whatever case and with whatever
    // folder BlindWrite wrote; the file found is what counts once.
    let mut files: Vec<Result<PathBuf, String>> = Vec::new();
    for block in &disc.blocks {
        let file = find_file(dir_of(path), &block.file);
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files.extend(bwa_file(path).map(Ok));
    files
}

/// The folder of the file at `path`. A bare file name's parent is "",
/// which can't be listed to match names in any case.
fn dir_of(path: &Path) -> &Path {
    path.parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn is_chd_memory(data: &MemoryImage) -> bool {
    let mut magic = [0u8; 8];
    data.read_at(0, &mut magic) && &magic == CHD_MAGIC
}

/// An image held in memory read as a file.
#[cfg(feature = "chd")]
struct MemoryReader {
    data: MemoryImage,
    pos: u64,
}

#[cfg(feature = "chd")]
impl Read for MemoryReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.data.len().saturating_sub(self.pos) as usize);
        if !self.data.read_at(self.pos, &mut buf[..n]) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.pos += n as u64;
        Ok(n)
    }
}

#[cfg(feature = "chd")]
impl Seek for MemoryReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.data.len().checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = pos.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}

fn out_of_range() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "sector out of range")
}

/// Raw sector `lba` of the first track's pregap, of a data track of
/// `mode`, as a pressed disc holds it where its master wrote nothing: zero
/// data, with the EDC and ECC of a Mode 1 sector, as the drive in
/// `tests/devices/data/cd-drive-pregap.md` read a Mode 1 disc's. A Mode 2
/// track's is Mode 2 formless, the type `sector_type` gives it, which no
/// real drive has been asked for yet.
fn zero_lead(mode: TrackMode, lba: u32, buf: &mut [u8; RAW_SECTOR]) {
    let mode1 = matches!(mode, TrackMode::Mode1_2048 | TrackMode::Mode1_2352);
    let mode = if mode1 { TrackMode::Mode1_2048 } else { TrackMode::Mode2_2336 };
    // The data is zero, as `with_header` leaves it.
    let _ = with_header(mode, lba, buf, |_| Ok(()));
    if mode1 {
        let edc = super::edc(&buf[..2064]);
        buf[2064..2068].copy_from_slice(&edc.to_le_bytes());
        super::fill_mode1_ecc(buf);
    }
}

/// Raw sector `lba` of a track of `mode` that the image stores without
/// sync and header (2048 bytes of Mode 1 or 2336 of Mode 2): those, as a
/// drive reads them off the disc, and the stored bytes after them, which
/// `read` fills. The error correction codes stay zero.
fn with_header(
    mode: TrackMode,
    lba: u32,
    buf: &mut [u8; RAW_SECTOR],
    read: impl FnOnce(&mut [u8]) -> io::Result<()>,
) -> io::Result<()> {
    buf.fill(0);
    buf[..12].copy_from_slice(&SYNC);
    let (m, s, f) = super::lba_to_msf(lba);
    let bcd = |v: u8| ((v / 10) << 4) | (v % 10);
    buf[12..16].copy_from_slice(&[bcd(m), bcd(s), bcd(f), 0]);
    if mode == TrackMode::Mode1_2048 {
        buf[15] = 1;
        read(&mut buf[16..16 + DATA_SECTOR])
    } else {
        buf[15] = 2;
        read(&mut buf[16..])
    }
}

fn swap_samples(buf: &mut [u8]) {
    for pair in buf.as_chunks_mut::<2>().0 {
        pair.swap(0, 1);
    }
}

/// The format of a PCM WAVE file's samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveFormat {
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
}

/// The format of a PCM WAVE file's samples, where they are and how many
/// bytes.
pub fn wave_data<R: Read + Seek>(file: &mut R) -> Result<(WaveFormat, u64, u64), String> {
    let mut header = [0u8; 12];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        return Err("not a WAVE file".to_string());
    }
    let mut at = 12u64;
    let mut format = None;
    loop {
        let mut chunk = [0u8; 8];
        file.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        file.read_exact(&mut chunk).map_err(|_| "no data chunk".to_string())?;
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as u64;
        match &chunk[0..4] {
            b"fmt " => {
                let mut fmt = [0u8; 16];
                file.read_exact(&mut fmt).map_err(|e| e.to_string())?;
                let word = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
                let rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
                format = (word(0) == 1).then_some(WaveFormat { channels: word(2), rate, bits: word(14) });
            }
            b"data" => {
                let format = format.ok_or("not a PCM WAVE file")?;
                return Ok((format, at + 8, size));
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
}

/// The largest file `sheet` reads to see whether it is a CUE sheet. A
/// sheet of 99 tracks is a few KiB; a disc image is far larger.
const MAX_SHEET: u64 = 64 * 1024;

/// The CUE sheet at `path`, read and parsed, if `CdImage::open` reads it
/// as one: a `.cue`, GOG's `.ins` (`.inst` in Steam's copies) or GOG's
/// `.bdn` for BloodNet, with the error if it can't be read or parsed, or a
/// small file of any other name that parses as a sheet with a track.
/// A CloneCD descriptor (`.ccd`, or a small file that starts as one) is
/// read as the sheet of its `.img` (`ccd::parse`). None for any other
/// file.
fn sheet(path: &Path) -> Option<Result<CueSheet, String>> {
    let has = |exts: &[&str]| {
        path.extension()
            .is_some_and(|e| exts.iter().any(|c| e.eq_ignore_ascii_case(c)))
    };
    let (named, ccd) = (has(&["cue", "ins", "inst", "bdn"]), has(&["ccd"]));
    if !named && !ccd && !hostfs::metadata(path).is_ok_and(|m| !m.is_dir && m.len <= MAX_SHEET) {
        return None;
    }
    let text = match hostfs::read(path) {
        Ok(data) => String::from_utf8_lossy(&data).into_owned(),
        Err(e) => return (named || ccd).then(|| Err(format!("{}: {}", path.display(), e))),
    };
    if ccd || super::ccd::is_ccd(&text) {
        // CloneCD and DiscImageCreator name the image as the descriptor.
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let sheet = super::ccd::parse(&text, &format!("{}.img", stem));
        return Some(sheet.map_err(|e| format!("{}: {}", path.display(), e)));
    }
    let sheet = parse_cue(&text);
    (named || sheet.is_ok()).then_some(sheet)
}

/// Whether `CdImage::open` reads the file at `path` as a CUE sheet or a
/// CloneCD descriptor (`sheet`), whose tracks are in other files: by its
/// extension, or by the contents of a small file of any other name.
pub fn is_sheet(path: &Path) -> bool {
    sheet(path).is_some()
}

/// The names of the companion Track 0 pregap file beside a CUE sheet
/// whose name is `stem` and an extension: redumper's first.
fn lead_file_names(stem: &str) -> [String; 2] {
    [
        format!("{} (Track 0).bin", stem),
        format!("{} (Track 00).bin", stem),
    ]
}

/// Companion Track 0 pregap files beside a CUE sheet at `path` (`<stem>
/// (Track 0).bin` and `<stem> (Track 00).bin`), skipping any name already
/// listed among the sheet's track `files`.
fn lead_file_paths<'a>(path: &Path, files: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
        return Vec::new();
    };
    let sheet_files: Vec<String> = files
        .filter_map(|name| name.rsplit(['\\', '/']).next())
        .map(|s| s.to_owned())
        .collect();
    let candidates = lead_file_names(&stem);
    let dir = dir_of(path);
    let mut listing: Option<Vec<PathBuf>> = None;
    let mut found: Vec<PathBuf> = Vec::new();
    for name in &candidates {
        if sheet_files.iter().any(|f| f.eq_ignore_ascii_case(name)) {
            continue;
        }
        let exact = dir.join(name);
        let p = if hostfs::is_file(&exact) {
            Some(exact)
        } else {
            let listing = listing.get_or_insert_with(|| {
                hostfs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .map(|entry| entry.path)
                    .collect()
            });
            listing
                .iter()
                .find(|p| {
                    p.file_name()
                        .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name))
                        && hostfs::is_file(p)
                })
                .cloned()
        };
        if let Some(p) = p.filter(|p| !found.contains(p)) {
            found.push(p);
        }
    }
    found
}

/// The name of the record of the first track's pregap beside the CUE sheet
/// at `path` (`pregap_record`).
fn record_name(path: &Path) -> Option<String> {
    Some(format!("{}.pregap.json", path.file_stem()?.to_string_lossy()))
}

/// That record, if there is a file of its name.
fn record_path(path: &Path) -> Option<PathBuf> {
    find_in(dir_of(path), &record_name(path)?, |p| hostfs::is_file(p))
}

/// Whether `file` has the name of the record of the image at `path`.
pub(crate) fn is_record_of(file: &Path, path: &Path) -> bool {
    let name = file.file_name().map(|name| name.to_string_lossy());
    name.zip(record_name(path)).is_some_and(|(name, record)| name.eq_ignore_ascii_case(&record))
}

/// The bytes of the file at `path`, if it isn't too large for a record.
fn read_record(path: &Path) -> Result<Vec<u8>, String> {
    use super::pregap_record::MAX_SIZE;
    crate::beside::read(path)?;
    let too_large = || format!("it has more than {} KB", MAX_SIZE / 1024);
    // A file in an archive is unpacked whole to read any of it.
    if hostfs::metadata(path).is_ok_and(|m| m.len > MAX_SIZE) {
        return Err(too_large());
    }
    let mut data = Vec::new();
    let file = hostfs::File::open(path).map_err(|e| e.to_string())?;
    file.take(MAX_SIZE + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_SIZE {
        return Err(too_large());
    }
    Ok(data)
}

/// The files a CUE sheet or a BlindWrite, CloneCD or Alcohol 120%
/// descriptor at `path` keeps its tracks in, those that are there, with the
/// DPM file beside it; the companion Track 0 pregap file beside a CUE sheet
/// and the record of that pregap, if read; and the subchannel file beside
/// it, or beside a bare image at `path`, that the image reads. None if
/// `path` isn't an image that `CdImage::open` reads. Without an `Opening`
/// (beside.rs) it looks for the player: who calls it for the machine has to
/// have one `of_given` around it.
pub fn track_files(path: &Path) -> Vec<PathBuf> {
    let _opening = crate::beside::Opening::as_around();
    if is_b6t(path) {
        return b6t_files(path).into_iter().filter_map(Result::ok).collect();
    }
    // The subchannel file the image reads, as the image decides it when
    // it opens (`attach_sub_file`). The image is opened only when a file
    // named as one is there, since opening decodes the length of a
    // sheet's compressed audio files.
    let side = |names: &mut dyn Iterator<Item = &str>| {
        if sub_file_paths(path, names).is_empty() {
            return None;
        }
        CdImage::open(path).ok()?.sub_file.map(|s| s.path)
    };
    if is_mds(path) {
        let Some(disc) = hostfs::read(path)
            .ok()
            .and_then(|d| super::mds::parse(&d).ok())
        else {
            return Vec::new();
        };
        let names = mds_file_names(path, &disc);
        let files = mds_files_of(path, &disc).into_iter().filter_map(Result::ok);
        return files
            .chain(side(&mut names.iter().map(String::as_str)))
            .collect();
    }
    match sheet(path) {
        Some(Ok(sheet)) => {
            let has_lead = !lead_file_paths(path, sheet.files.iter().map(|f| f.name.as_str()))
                .is_empty();
            let has_sub = !sub_file_paths(path, sheet.files.iter().map(|f| f.name.as_str()))
                .is_empty();
            let beside = if has_lead || has_sub || record_path(path).is_some() {
                CdImage::open(path).ok()
            } else {
                None
            };
            let (lead, record, sub) = beside.map_or((None, None, None), |image| {
                let record = image.record.map(|(_, path)| path);
                (image.lead_file, record, image.sub_file.map(|s| s.path))
            });
            sheet
                .files
                .iter()
                .filter_map(|f| find_file(dir_of(path), &f.name).ok())
                .chain(lead)
                .chain(record)
                .chain(sub)
                .collect()
        }
        Some(Err(_)) => Vec::new(),
        // A bare image reads a file named as it.
        None if !is_chd(path) => side(&mut std::iter::empty()).into_iter().collect(),
        None => Vec::new(),
    }
}

/// Whether `path` is a CUE sheet or a BlindWrite, CloneCD or Alcohol 120%
/// descriptor `CdImage::open` reads as one that names a track file that
/// isn't there.
pub fn lacks_a_track_file(path: &Path) -> bool {
    if is_b6t(path) {
        return b6t_files(path).iter().any(Result::is_err);
    }
    if is_mds(path) {
        return mds_files(path).iter().any(Result::is_err);
    }
    let Some(Ok(sheet)) = sheet(path) else {
        return false;
    };
    sheet
        .files
        .iter()
        .any(|f| find_file(dir_of(path), &f.name).is_err())
}

/// A file named in a CUE sheet: below the sheet's folder by its relative
/// path (some sheets keep their audio tracks in a folder), else next to the
/// sheet, each part by the name as written or by any case of it (sheets
/// made on Windows rarely match the case).
fn find_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = name.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    // On Windows `D:name` is a path on D:, which joined to the folder would
    // replace it. Elsewhere a name can have a `:` in it.
    let file = parts.last().copied().unwrap_or("");
    let file = match cfg!(windows) {
        true => file.rsplit(':').next().unwrap_or(""),
        false => file,
    };
    // An absolute path is whoever made the sheet's: only its file name
    // counts. So does a path that climbs out of the sheet's folder with `..`.
    let relative = !name.starts_with(['\\', '/']) && !name.contains(':') && !parts.contains(&"..");
    let is_file: fn(&Path) -> bool = |p| hostfs::is_file(p);
    let is_dir: fn(&Path) -> bool = |p| hostfs::is_dir(p);
    let folders = &parts[..parts.len().saturating_sub(1)];
    let below_sheet = relative && !folders.is_empty();
    if below_sheet {
        let below = folders.iter().try_fold(dir.to_path_buf(), |d, part| find_in(&d, part, is_dir));
        if let Some(path) = below.and_then(|d| find_in(&d, file, is_file)) {
            return Ok(path);
        }
    }
    find_in(dir, file, is_file).ok_or_else(|| {
        // The sheet's path is canonical, which on Windows starts with
        // `\\?\`; the message leaves that out.
        let shown = crate::mount::display_host_path;
        let beside = shown(&dir.join(file));
        if below_sheet {
            format!(
                "{} not found, nor {}",
                shown(&dir.join(parts.join(std::path::MAIN_SEPARATOR_STR))),
                beside
            )
        } else {
            format!("{} not found", beside)
        }
    })
}

/// `name` in `dir`, as written or in any case, if `kind` holds for it.
fn find_in(dir: &Path, name: &str, kind: fn(&Path) -> bool) -> Option<PathBuf> {
    let path = dir.join(name);
    if kind(&path) {
        return Some(path);
    }
    hostfs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|entry| entry.path)
        .find(|p| p.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name)) && kind(p))
}

/// How far before a hidden data track's start Windows puts the
/// lead-out it gives (`CdImage::windows_toc`): 2:30:00, the lead-out and
/// lead-in between two sessions of a CD-Extra disc.
const SESSION_GAP: u32 = 150 * super::FRAMES_PER_SECOND;

/// `CdImage::windows_toc` of a disc whose tracks are `tracks` (audio or
/// not, and the first sector of each): None when Windows lists every
/// track, or else how many it lists and the lead-out.
fn windows_track_list(tracks: impl Iterator<Item = (bool, u32)>) -> Option<(usize, u32)> {
    let mut audio = false;
    for (i, (is_audio, start)) in tracks.enumerate() {
        if audio && !is_audio {
            return Some((i, start.checked_sub(SESSION_GAP).unwrap_or(start)));
        }
        audio |= is_audio;
    }
    None
}

/// A small ISO 9660 disc in 2048-byte sectors, with `pvd` for its
/// primary volume descriptor and `files` in its root, each a name and
/// its data, from sector 19 on. For tests here and elsewhere.
#[cfg(test)]
pub(crate) fn iso_with_root_files(pvd: [u8; DATA_SECTOR], files: &[(&[u8], &[u8])]) -> Vec<u8> {
    fn record(id: &[u8], lba: u32, size: u32, dir: bool) -> Vec<u8> {
        let mut r = vec![0u8; 33];
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[6..10].copy_from_slice(&lba.to_be_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[14..18].copy_from_slice(&size.to_be_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[28] = 1;
        r[31] = 1;
        r[32] = id.len() as u8;
        r.extend_from_slice(id);
        if r.len() % 2 == 1 {
            r.push(0);
        }
        r[0] = r.len() as u8;
        r
    }
    let data_sectors: u32 = files
        .iter()
        .map(|(_, data)| (data.len().max(1)).div_ceil(DATA_SECTOR) as u32)
        .sum();
    let sectors = 19 + data_sectors.max(1);
    let mut disc = vec![0u8; sectors as usize * DATA_SECTOR];
    let mut pvd = pvd;
    let root = record(&[0], 18, DATA_SECTOR as u32, true);
    pvd[156..156 + root.len()].copy_from_slice(&root);
    pvd[80..84].copy_from_slice(&sectors.to_le_bytes());
    pvd[84..88].copy_from_slice(&sectors.to_be_bytes());
    pvd[128..130].copy_from_slice(&2048u16.to_le_bytes());
    pvd[130..132].copy_from_slice(&2048u16.to_be_bytes());
    disc[16 * DATA_SECTOR..17 * DATA_SECTOR].copy_from_slice(&pvd);
    disc[17 * DATA_SECTOR..17 * DATA_SECTOR + 6].copy_from_slice(b"\xFFCD001");
    let mut dir = record(&[0], 18, DATA_SECTOR as u32, true);
    dir.extend(record(&[1], 18, DATA_SECTOR as u32, true));
    let mut lba = 19u32;
    for (name, data) in files {
        let mut id = name.to_vec();
        id.extend_from_slice(b";1");
        dir.extend(record(&id, lba, data.len() as u32, false));
        let at = lba as usize * DATA_SECTOR;
        disc[at..at + data.len()].copy_from_slice(data);
        lba += (data.len().max(1)).div_ceil(DATA_SECTOR) as u32;
    }
    disc[18 * DATA_SECTOR..18 * DATA_SECTOR + dir.len()].copy_from_slice(&dir);
    disc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The layouts of the probe's discs (D data, A audio, each track's
    /// INDEX 01) and what Windows 98 SE listed of them: how many tracks
    /// and the lead-out, or None for all of them.
    #[test]
    fn windows_leaves_out_a_data_track_after_audio_and_the_tracks_after_it() {
        let list = |tracks: &[(bool, u32)]| windows_track_list(tracks.iter().copied());
        let (d, a) = (false, true);
        assert_eq!(list(&[(d, 0)]), None);
        assert_eq!(list(&[(d, 0), (d, 3150)]), None);
        assert_eq!(list(&[(d, 0), (a, 3150), (a, 3900)]), None);
        assert_eq!(list(&[(a, 0)]), None);
        assert_eq!(list(&[(a, 0), (d, 900)]), Some((1, 900)));
        assert_eq!(list(&[(a, 0), (a, 750), (d, 1650)]), Some((2, 1650)));
        assert_eq!(list(&[(d, 0), (a, 3300), (a, 3675), (d, 3975)]), Some((3, 3975)));
        assert_eq!(list(&[(d, 0), (a, 3150), (d, 4050), (a, 5700)]), Some((2, 4050)));
        assert_eq!(list(&[(d, 0), (a, 3150), (a, 3900), (d, 16050)]), Some((3, 4800)));
        // Battle Isle: The Andosia War's disc.
        let bitaw = [(d, 0), (a, 280238), (a, 280313), (d, 280613)];
        assert_eq!(list(&bitaw), Some((3, 269363)));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("cdimage").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Raw 2352-byte sectors whose bytes all hold `fill`.
    fn sectors(count: usize, fill: u8) -> Vec<u8> {
        vec![fill; count * RAW_SECTOR]
    }

    /// Mode 1 sectors from `first` on, as a data track keeps them: sync,
    /// header, data all `fill` and its EDC.
    fn data_sectors(first: u32, count: u32, fill: u8) -> Vec<u8> {
        (first..first + count)
            .flat_map(|lba| crate::cdrom::mode1_sector(lba, fill))
            .collect()
    }

    #[test]
    fn tracks_in_one_file_with_a_pregap_in_it() {
        let dir = scratch("one_file");
        let mut data = data_sectors(0, 20, 1);
        data.extend(sectors(10, 2));
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"DISC.BIN\" BINARY\n TRACK 1 MODE1/2352\n  INDEX 1 00:00:00\n \
             TRACK 2 AUDIO\n  INDEX 0 00:00:18\n  INDEX 1 00:00:20\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let tracks = image.tracks();
        assert_eq!((tracks[0].start, tracks[0].end), (0, 18));
        assert_eq!((tracks[1].pregap_start, tracks[1].start, tracks[1].end), (18, 20, 30));
        assert_eq!(image.leadout(), 30);
        assert_eq!(image.track_at(19).unwrap().number, 2);

        let mut samples = Vec::new();
        image.read_audio(25, &mut samples).unwrap();
        assert_eq!(samples.len(), 588);
        assert_eq!(samples[0], (0x0202, 0x0202));
        let mut data = [0u8; DATA_SECTOR];
        image.read_data(3, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 1));
        assert!(image.read_data(25, &mut data).is_err(), "audio isn't data");
    }

    #[test]
    fn a_first_track_whose_pregap_is_in_the_file() {
        // BlindWrite's images keep track 1's pregap; the disc's sector 0
        // is a data track 1's INDEX 01, three sectors into the file.
        let dir = scratch("first_pregap");
        let mut data = data_sectors(0, 3, 9);
        data.extend(data_sectors(0, 5, 1));
        data.extend(data_sectors(5, 4, 2));
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 00 00:00:00\n  \
             INDEX 01 00:00:03\n TRACK 02 MODE1/2352\n  INDEX 01 00:00:08\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let tracks = image.tracks();
        assert_eq!((tracks[0].pregap_start, tracks[0].start, tracks[0].end), (0, 0, 5));
        assert_eq!((tracks[1].start, tracks[1].end), (5, 9));
        let mut data = [0u8; DATA_SECTOR];
        image.read_data(0, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 1), "sector 0 is INDEX 01's");
        image.read_data(5, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 2));

        // A PREGAP on track 1 is the same two seconds, before sector 0.
        fs::write(
            dir.join("gap.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  PREGAP 00:02:00\n  \
             INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("gap.cue")).unwrap();
        assert_eq!((image.tracks()[0].start, image.tracks()[0].end), (0, 12));

        // A longer one leaves the rest of it on the disc, silent.
        fs::write(
            dir.join("long_gap.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  PREGAP 00:04:00\n  \
             INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("long_gap.cue")).unwrap();
        let t = &image.tracks()[0];
        assert_eq!((t.pregap_start, t.start, t.end), (0, 150, 162));
        image.read_data(150, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 9));
    }

    /// Outside Windows a track's file can have a `:` in its name, which is
    /// no drive's there.
    #[cfg(unix)]
    #[test]
    fn a_track_file_can_have_a_colon_in_its_name() {
        let dir = scratch("colon");
        fs::write(dir.join("Game: Two.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        fs::write(
            dir.join("game.cue"),
            "FILE \"Game: Two.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        assert!(!lacks_a_track_file(&dir.join("game.cue")));
        assert!(CdImage::open(&dir.join("game.cue")).is_ok());
    }

    #[test]
    fn the_first_track_s_pregap_reads_from_the_image_or_fails() {
        let dir = scratch("lead_pregap");
        let mut raw = [0u8; RAW_SECTOR];
        let mut data = [0u8; DATA_SECTOR];
        let lba = |back: u32| back.wrapping_neg();
        let kind = |e: io::Error| unreadable_kind(&e);

        // A rip without the pregap: its last 100 sectors read as a pressed
        // disc's Mode 1 sectors of zeros, with their EDC and ECC, the 50
        // before them fail as out of a drive's reach, and the sectors keep
        // their type.
        fs::write(dir.join("rip.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        fs::write(
            dir.join("rip.cue"),
            "FILE \"rip.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("rip.cue")).unwrap();
        for back in [1, 73, 100] {
            image.read_data(lba(back), &mut data).unwrap();
            assert_eq!(data, [0; DATA_SECTOR], "LBA -{back}");
            image.read_raw(lba(back), &mut raw).unwrap();
            let mut pressed = crate::cdrom::mode1_sector(lba(back), 0);
            crate::cdrom::fill_mode1_ecc(&mut pressed);
            assert_eq!(raw, pressed, "LBA -{back}");
        }
        assert_eq!(raw[12..16], [0, 0, 0x50, 1], "header of 00:00:50");
        for back in [101, 150] {
            let e = image.read_data(lba(back), &mut data).unwrap_err();
            assert_eq!(kind(e), Some(Unreadable::OutOfReach), "LBA -{back}");
        }
        // Nobody said who read them, which is told once.
        assert!(image.first_guess() && !image.first_guess());
        image.read_data(lba(1), &mut data).unwrap();
        assert!(!image.first_guess());
        // A program whose disc holds data there can't read them, and the
        // next one can, and only a command that reads one is told of.
        assert!(image.pregap_by_reader());
        let (read, guessed) =
            image.read_for(MissingPregap::Unreadable, || image.read_data(lba(73), &mut data));
        assert_eq!((kind(read.unwrap_err()), guessed), (Some(Unreadable::NotStored), true));
        let (read, guessed) =
            image.read_for(MissingPregap::Unreadable, || image.read_data(0, &mut data));
        assert!(read.is_ok() && !guessed);
        let (read, guessed) =
            image.read_for(MissingPregap::Zeros, || image.read_data(lba(73), &mut data));
        assert!(read.is_ok() && guessed);
        // A setting of zeros holds for every program.
        image.set_pregap(CdPregap::Zeros);
        assert!(!image.pregap_by_reader());
        let (read, guessed) =
            image.read_for(MissingPregap::Unreadable, || image.read_data(lba(73), &mut data));
        assert!(read.is_ok() && !guessed);
        image.set_pregap(CdPregap::Auto);
        assert_eq!(image.sector_type(lba(1)), Some(2), "Mode 1");
        assert_eq!(image.q_position(lba(1)).map(|q| q.index), Some(0));
        image.read_data(0, &mut data).unwrap();

        // The same rip of a disc whose first pregap can't be read: the
        // last 100 sectors fail as sectors a drive can't read, and keep
        // their type and place.
        image.set_pregap(CdPregap::Unreadable);
        for back in [1, 73, 100] {
            let e = image.read_data(lba(back), &mut data).unwrap_err();
            assert_eq!(kind(e), Some(Unreadable::NotStored), "LBA -{back}");
            let e = image.read_raw(lba(back), &mut raw).unwrap_err();
            assert_eq!(kind(e), Some(Unreadable::NotStored), "LBA -{back}");
        }
        let e = image.read_data(lba(150), &mut data).unwrap_err();
        assert_eq!(kind(e), Some(Unreadable::OutOfReach), "LBA -150");
        assert_eq!(image.sector_type(lba(1)), Some(2), "Mode 1");
        assert_eq!(image.q_position(lba(1)).map(|q| q.index), Some(0));
        image.read_data(0, &mut data).unwrap();

        // A cue sheet whose file keeps the last 120 sectors of the pregap
        // before INDEX 01 reads them there: one of zeros, one of other
        // data, one without sync and one whose EDC fails.
        let mut file = Vec::new();
        for back in (1..=120u32).rev() {
            let fill = if back == 2 { 0x5A } else { 0 };
            let mut sector = crate::cdrom::mode1_sector(lba(back), fill);
            match back {
                3 => sector[..12].fill(0),
                4 => sector[2064] ^= 1,
                _ => {}
            }
            file.extend(sector);
        }
        file.extend(crate::cdrom::mode1_sector(0, 1));
        fs::write(dir.join("kept.bin"), file).unwrap();
        fs::write(
            dir.join("kept.cue"),
            "FILE \"kept.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 00 00:00:00\n  \
             INDEX 01 00:01:45\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("kept.cue")).unwrap();
        assert_eq!((image.tracks()[0].start, image.tracks()[0].end), (0, 1));
        image.read_data(lba(1), &mut data).unwrap();
        assert_eq!(data, [0; DATA_SECTOR]);
        image.read_data(lba(2), &mut data).unwrap();
        assert_eq!(data, [0x5A; DATA_SECTOR]);
        image.read_raw(lba(100), &mut raw).unwrap();
        assert_eq!(raw[12..16], [0, 0x00, 0x50, 1], "header of 00:00:50");
        let e = image.read_data(lba(3), &mut data).unwrap_err();
        assert_eq!(kind(e), Some(Unreadable::NoSync));
        let e = image.read_data(lba(4), &mut data).unwrap_err();
        assert_eq!(kind(e), Some(Unreadable::EdcFails));
        // The file keeps -120 on, but a drive doesn't reach before -100.
        let e = image.read_data(lba(101), &mut data).unwrap_err();
        assert_eq!(kind(e), Some(Unreadable::OutOfReach));
        image.read_data(0, &mut data).unwrap();
        assert_eq!(data, [1; DATA_SECTOR], "sector 0 is INDEX 01's");

        // An image of 2048-byte sectors gets the sync and header made.
        let mut file = vec![0x33; 2 * DATA_SECTOR];
        file.extend(crate::cdrom::mode1_sector(16, 0)[16..2064].iter());
        fs::write(dir.join("iso.bin"), file).unwrap();
        fs::write(
            dir.join("iso.cue"),
            "FILE \"iso.bin\" BINARY\n TRACK 01 MODE1/2048\n  INDEX 01 00:00:02\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("iso.cue")).unwrap();
        image.read_raw(lba(2), &mut raw).unwrap();
        assert_eq!(raw[12..16], [0, 1, 0x73, 1], "header of 00:01:73, Mode 1");
        assert_eq!(raw[16..2064], [0x33; DATA_SECTOR]);
        // The sectors before those it keeps read as zeros, or fail where
        // the disc's first pregap can't be read; those it keeps read.
        image.read_data(lba(3), &mut data).unwrap();
        assert_eq!(data, [0; DATA_SECTOR]);
        // The image says where the data starts, so no program decides.
        assert!(!image.pregap_by_reader());
        let (read, guessed) =
            image.read_for(MissingPregap::Unreadable, || image.read_data(lba(3), &mut data));
        assert!(read.is_ok() && !guessed);
        image.set_pregap(CdPregap::Unreadable);
        let e = image.read_data(lba(3), &mut data).unwrap_err();
        assert_eq!(kind(e), Some(Unreadable::NotStored));
        image.read_data(lba(2), &mut data).unwrap();
        assert_eq!(data, [0x33; DATA_SECTOR]);

        // A Mode 2 sector the image keeps there has the type its
        // subheader gives, Form 2 here, as READ CD of any type reads it.
        let mut form2 = [0u8; RAW_SECTOR];
        form2[..12].copy_from_slice(&SYNC);
        form2[12..16].copy_from_slice(&[0, 1, 0x74, 2]);
        form2[16..24].copy_from_slice(&[0, 0, 0x20, 0, 0, 0, 0x20, 0]);
        fs::write(dir.join("xa.bin"), [form2, form2].concat()).unwrap();
        fs::write(
            dir.join("xa.cue"),
            "FILE \"xa.bin\" BINARY\n TRACK 01 MODE2/2352\n  INDEX 01 00:00:01\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("xa.cue")).unwrap();
        assert_eq!(image.sector_type(lba(1)), Some(5), "Mode 2 Form 2");
        image.read_raw(lba(1), &mut raw).unwrap();
        assert_eq!(raw, form2);
    }

    /// The files of a disc in a drive are found with the machine there: a
    /// state's list of them, and an archive's in the browser.
    #[test]
    fn track_files_are_found_beside_a_machine() {
        let dir = scratch("track_files_machine");
        let lead = dir.join("game (Track 0).bin");
        fs::write(&lead, crate::cdrom::mode1_sector(u32::MAX, 0x42)).unwrap();
        fs::write(dir.join("game.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        let cue = dir.join("game.cue");
        let sheet = "FILE \"game.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n";
        fs::write(&cue, sheet).unwrap();
        crate::beside::machine_starts();
        assert_eq!(track_files(&cue).len(), 2);
    }

    /// What a program gets of sectors of the pregap, as `missing` for one
    /// of which nobody knows: their first data byte, or why they fail.
    fn pregap_reads(
        image: &CdImage,
        missing: MissingPregap,
        backs: &[u32],
    ) -> Vec<Result<u8, Unreadable>> {
        let read = |back: &u32| {
            let mut data = [0u8; DATA_SECTOR];
            let lba = back.wrapping_neg();
            let (read, _) = image.read_for(missing, || image.read_data(lba, &mut data));
            read.map(|()| data[0]).map_err(|e| unreadable_kind(&e).unwrap())
        };
        backs.iter().map(read).collect()
    }

    /// The record of the pregap beside a CUE sheet decides, sector by
    /// sector, with `cd_pregap=auto` alone.
    #[test]
    fn a_cue_with_a_record_of_the_pregap() {
        use crate::cdrom::pregap_record::json;
        use Unreadable::{NotStored, OutOfReach, Recorded};
        let dir = scratch("pregap_record");
        let cue = dir.join("game.cue");
        fs::write(
            &cue,
            "FILE \"game.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let track: Vec<u8> = (0..3).flat_map(|lba| crate::cdrom::mode1_sector(lba, 1)).collect();
        fs::write(dir.join("game.bin"), track).unwrap();
        // A sheet's name in another case.
        let record = dir.join("GAME.Pregap.JSON");
        let ranges = [
            (-150, -81, "empty"),
            (-80, -61, "notRead"),
            (-60, -41, "data"),
            (-40, -31, "damaged"),
            (-30, -21, "failed"),
            (-20, -1, "empty"),
        ];
        fs::write(&record, json(3, &ranges)).unwrap();
        let backs = [101, 100, 70, 50, 35, 25, 1];

        // Without the Track 0 file, the data isn't here. A sector that
        // nobody knows of goes by the program.
        let image = CdImage::open(&cue).unwrap();
        let said = |image: &CdImage, text: &str| {
            assert!(image.notes().iter().any(|n| n.contains(text)), "{:?}", image.notes());
        };
        said(&image, "20 sectors with data");
        said(&image, "The data of 20 of them isn't here");
        assert!(image.pregap_by_reader());
        for (missing, unknown) in
            [(MissingPregap::Zeros, Ok(0)), (MissingPregap::Unreadable, Err(NotStored))]
        {
            let fails = Err(Recorded);
            let want =
                [Err(OutOfReach), Ok(0), unknown, Err(NotStored), fails, fails, Ok(0)];
            assert_eq!(pregap_reads(&image, missing, &backs), want);
        }
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(1u32.wrapping_neg(), &mut raw).unwrap();
        let empty = crate::cdrom::mode1_sector(1u32.wrapping_neg(), 0);
        assert_eq!(raw[..2068], empty[..2068]);

        // A setting by hand holds for all that the image doesn't keep.
        image.set_pregap(CdPregap::Zeros);
        let zeros = [Err(OutOfReach), Ok(0), Ok(0), Ok(0), Ok(0), Ok(0), Ok(0)];
        assert_eq!(pregap_reads(&image, MissingPregap::Unreadable, &backs), zeros);
        image.set_pregap(CdPregap::Unreadable);
        let none = pregap_reads(&image, MissingPregap::Zeros, &backs[1..]);
        assert_eq!(none, [Err(NotStored); 6]);

        // The Track 0 file has the data, and filler for what the drive
        // couldn't read.
        let track0: Vec<u8> = (1..=60u32)
            .rev()
            .flat_map(|back| {
                let fill = if (21..=60).contains(&back) { 0x42 } else { 0 };
                crate::cdrom::mode1_sector(back.wrapping_neg(), fill)
            })
            .collect();
        fs::write(dir.join("game (Track 0).bin"), track0).unwrap();
        let image = CdImage::open(&cue).unwrap();
        assert!(!image.notes().iter().any(|n| n.contains("isn't here")), "{:?}", image.notes());
        let want =
            [Err(OutOfReach), Ok(0), Ok(0), Ok(0x42), Err(Recorded), Err(Recorded), Ok(0)];
        assert_eq!(pregap_reads(&image, MissingPregap::Unreadable, &backs), want);
        image.set_pregap(CdPregap::Zeros);
        assert_eq!(pregap_reads(&image, MissingPregap::Zeros, &backs[4..5]), [Ok(0x42)]);

        // An empty sector that the file has as filler, or with data, is a
        // whole sector of zeros all the same.
        let data = crate::cdrom::mode1_sector(1u32.wrapping_neg(), 0x42);
        for filler in [[0; RAW_SECTOR], [0x55; RAW_SECTOR], data] {
            let other = scratch("pregap_record_filler");
            for file in ["game.cue", "game.bin"] {
                fs::copy(dir.join(file), other.join(file)).unwrap();
            }
            fs::write(other.join("game.pregap.json"), json(3, &ranges)).unwrap();
            fs::write(other.join("game (Track 0).bin"), filler).unwrap();
            let image = CdImage::open(&other.join("game.cue")).unwrap();
            let reads = pregap_reads(&image, MissingPregap::Unreadable, &[1]);
            assert_eq!(reads, [Ok(0)]);
        }

        // The record is one of the image's files, for a state to name.
        let names = |paths: Vec<PathBuf>| {
            let name = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().to_lowercase();
            paths.iter().map(name).collect::<Vec<_>>()
        };
        let files = names(track_files(&cue));
        assert_eq!(files, ["game.bin", "game (track 0).bin", "game.pregap.json"]);

        // A record that isn't this image's, or is none, is left alone, and
        // the log says why.
        fs::remove_file(dir.join("game (Track 0).bin")).unwrap();
        let too_large = " ".repeat(65 * 1024);
        for (file, why) in [
            (json(4, &ranges), "another image's"),
            (json(3, &ranges[1..]), "its ranges"),
            ("no".into(), "isn't JSON"),
            (too_large, "more than 64 KB"),
        ] {
            fs::write(&record, file).unwrap();
            let opening = crate::beside::Opening::as_player();
            let image = CdImage::open(&cue).unwrap();
            let opened = opening.opened();
            assert!(!opened.iter().any(|p| is_record_of(p, &cue)), "{opened:?}");
            drop(opening);
            said(&image, why);
            assert_eq!(image.notes().len(), 1, "{:?}", image.notes());
            let reads = pregap_reads(&image, MissingPregap::Unreadable, &backs[1..]);
            assert_eq!(reads, [Err(NotStored); 6]);
            assert_eq!(names(track_files(&cue)), ["game.bin"]);
        }
    }

    /// A mode 2 sector that the record has as empty keeps the form that its
    /// subheader in the image gives, and with filler there it has the type
    /// of the sector that is read.
    #[test]
    fn an_empty_mode_2_sector_has_the_type_that_is_read() {
        use crate::cdrom::pregap_record::json;
        let dir = scratch("pregap_record_mode2");
        let cue = dir.join("a.cue");
        fs::write(&cue, "FILE \"a.bin\" BINARY\n TRACK 01 MODE2/2352\n  INDEX 01 00:00:00\n")
            .unwrap();
        fs::write(dir.join("a.bin"), [0u8; RAW_SECTOR]).unwrap();
        fs::write(dir.join("a.pregap.json"), json(1, &[(-150, -1, "empty")])).unwrap();
        let last = 1u32.wrapping_neg();
        let mut form1 = [0u8; RAW_SECTOR];
        zero_lead(TrackMode::Mode2_2352, last, &mut form1);
        // The submode's data bit, in both copies of the subheader.
        form1[18] = 8;
        form1[22] = 8;
        let edc = crate::cdrom::edc(&form1[16..2072]);
        form1[2072..2076].copy_from_slice(&edc.to_le_bytes());
        // Form 2 by its submode, and no sector.
        let filler = [0xFF; RAW_SECTOR];
        for (kept, kind, submode) in [(form1, 4, 8), (filler, 3, 0)] {
            fs::write(dir.join("a (Track 0).bin"), kept).unwrap();
            let image = CdImage::open(&cue).unwrap();
            let mut raw = [0u8; RAW_SECTOR];
            image.read_raw(last, &mut raw).unwrap();
            assert_eq!((image.sector_type(last), raw[18]), (Some(kind), submode));
        }
    }

    /// With a record that knows all that a drive reaches, no program is
    /// asked, and with one that knows only the last sector, it is.
    #[test]
    fn a_record_of_a_part_of_the_pregap_leaves_the_rest_to_the_program() {
        use crate::cdrom::pregap_record::json;
        let dir = scratch("pregap_record_part");
        let cue = dir.join("a.cue");
        fs::write(&cue, "FILE \"a.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n")
            .unwrap();
        fs::write(dir.join("a.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        for (ranges, asks) in [
            ([(-150, -101, "notRead"), (-100, -1, "empty")], false),
            ([(-150, -2, "notRead"), (-1, -1, "empty")], true),
        ] {
            fs::write(dir.join("a.pregap.json"), json(1, &ranges)).unwrap();
            let image = CdImage::open(&cue).unwrap();
            assert_eq!(image.pregap_by_reader(), asks);
            assert_eq!(image.record_tells_all(), !asks);
        }
    }

    #[test]
    fn a_cue_with_a_companion_track_0_pregap_file() {
        let dir = scratch("track0_pregap");
        let lba = |back: u32| back.wrapping_neg();
        let mut data = [0u8; DATA_SECTOR];

        // A 50-sector Track 0 file (LBA -50..-1) beside a cue sheet whose
        // track 1 starts at INDEX 01 00:00:00 supplies those sectors.
        let mut track0 = Vec::new();
        for back in (1..=50u32).rev() {
            let fill = match back {
                50 => 0x42,
                1 => 0x24,
                _ => 0,
            };
            track0.extend(crate::cdrom::mode1_sector(lba(back), fill));
        }
        let track0_path = dir.join("game (Track 0).bin");
        fs::write(&track0_path, track0).unwrap();
        fs::write(dir.join("game.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        let game_cue = dir.join("game.cue");
        fs::write(
            &game_cue,
            "FILE \"game.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&game_cue).unwrap();
        image.read_data(lba(50), &mut data).unwrap();
        assert_eq!(data, [0x42; DATA_SECTOR], "LBA -50 from Track 0");
        image.read_data(lba(1), &mut data).unwrap();
        assert_eq!(data, [0x24; DATA_SECTOR], "LBA -1 from Track 0");
        image.read_data(lba(51), &mut data).unwrap();
        assert_eq!(data, [0; DATA_SECTOR], "LBA -51 falls back to zeros");
        assert!(
            image
                .notes()
                .iter()
                .any(|n| n.contains("Track 1 pregap") && n.contains("50 sectors")),
            "notes: {:?}",
            image.notes()
        );
        let has_file = |paths: &[PathBuf], target: &Path| {
            let want = target.file_name().unwrap().to_string_lossy();
            paths.iter().any(|p| {
                p.file_name()
                    .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&want))
            })
        };
        let tracked = track_files(&game_cue);
        assert!(
            has_file(&tracked, &track0_path),
            "track_files should include attached Track 0: {:?}",
            tracked
        );

        // A cue sheet that already keeps the pregap inline ignores a
        // companion Track 0 file, and track_files omits it.
        let mut inline = Vec::new();
        inline.extend(crate::cdrom::mode1_sector(lba(1), 0x77));
        inline.extend(crate::cdrom::mode1_sector(0, 1));
        let inline_t0 = dir.join("inline (Track 0).bin");
        fs::write(&inline_t0, crate::cdrom::mode1_sector(lba(1), 0x99)).unwrap();
        fs::write(dir.join("inline.bin"), inline).unwrap();
        let inline_cue = dir.join("inline.cue");
        fs::write(
            &inline_cue,
            "FILE \"inline.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 00 00:00:00\n  \
             INDEX 01 00:00:01\n",
        )
        .unwrap();
        let image = CdImage::open(&inline_cue).unwrap();
        image.read_data(lba(1), &mut data).unwrap();
        assert_eq!(data, [0x77; DATA_SECTOR]);
        assert!(!has_file(&track_files(&inline_cue), &inline_t0));

        // A malformed Track 0 file is refused with a note, and opening
        // falls through to a valid Track 00 candidate (matched
        // case-insensitively).
        fs::write(dir.join("fall (Track 0).bin"), [0u8; 100]).unwrap();
        let fall_t00 = dir.join("FALL (TRACK 00).BIN");
        fs::write(&fall_t00, crate::cdrom::mode1_sector(lba(1), 0x33)).unwrap();
        fs::write(dir.join("fall.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        let fall_cue = dir.join("fall.cue");
        fs::write(
            &fall_cue,
            "FILE \"fall.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&fall_cue).unwrap();
        image.read_data(lba(1), &mut data).unwrap();
        assert_eq!(data, [0x33; DATA_SECTOR]);
        assert!(image.notes().iter().any(|n| n.contains("isn't read as the pregap")));
        assert!(image.notes().iter().any(|n| n.contains("Track 1 pregap")));
        let tracked = track_files(&fall_cue);
        assert!(has_file(&tracked, &fall_t00));
        assert!(!has_file(&tracked, &dir.join("fall (Track 0).bin")));

        // A Track 0 file already referenced in the cue sheet isn't
        // re-attached as lead, and an audio track 1 ignores Track 0.
        let listed_t0 = dir.join("listed (Track 0).bin");
        fs::write(&listed_t0, crate::cdrom::mode1_sector(0, 0x55)).unwrap();
        let listed_cue = dir.join("listed.cue");
        fs::write(
            &listed_cue,
            "FILE \"listed (Track 0).bin\" BINARY\n TRACK 01 MODE1/2352\n  \
             INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&listed_cue).unwrap();
        image.read_data(lba(1), &mut data).unwrap();
        assert_eq!(data, [0; DATA_SECTOR]);

        fs::write(dir.join("aud (Track 0).bin"), [0xAAu8; RAW_SECTOR]).unwrap();
        fs::write(dir.join("aud.bin"), [0xBBu8; RAW_SECTOR]).unwrap();
        let aud_cue = dir.join("aud.cue");
        fs::write(
            &aud_cue,
            "FILE \"aud.bin\" BINARY\n TRACK 01 AUDIO\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&aud_cue).unwrap();
        assert!(image.notes().is_empty());

        // A Track 0 file longer than 150 sectors keeps the trailing 150,
        // while LBA -101..-150 still stays out of a drive's reach.
        let mut long_t0 = Vec::new();
        for i in 0..160u32 {
            let back = 160 - i;
            let fill = if back == 100 { 0x66 } else { 0 };
            long_t0.extend(crate::cdrom::mode1_sector(lba(back), fill));
        }
        fs::write(dir.join("long (Track 0).bin"), long_t0).unwrap();
        fs::write(dir.join("long.bin"), crate::cdrom::mode1_sector(0, 1)).unwrap();
        let long_cue = dir.join("long.cue");
        fs::write(
            &long_cue,
            "FILE \"long.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&long_cue).unwrap();
        image.read_data(lba(100), &mut data).unwrap();
        assert_eq!(data, [0x66; DATA_SECTOR]);
        let e = image.read_data(lba(101), &mut data).unwrap_err();
        assert_eq!(unreadable_kind(&e), Some(Unreadable::OutOfReach));
    }

    #[test]
    fn an_audio_first_track_with_audio_in_its_pregap() {
        // Hidden audio before track 1's INDEX 01 is on the disc from
        // sector 0, as sheets of single-file rips have it.
        let dir = scratch("first_audio_pregap");
        let mut data = sectors(3, 9);
        data.extend(sectors(5, 1));
        data.extend(sectors(4, 2));
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 AUDIO\n  INDEX 00 00:00:00\n  \
             INDEX 01 00:00:03\n TRACK 02 MODE1/2352\n  INDEX 01 00:00:08\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let tracks = image.tracks();
        assert_eq!((tracks[0].pregap_start, tracks[0].start, tracks[0].end), (0, 3, 8));
        assert_eq!((tracks[1].start, tracks[1].end), (8, 12));
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(0, &mut raw).unwrap();
        assert!(raw.iter().all(|&b| b == 9), "the hidden audio");
    }

    #[test]
    fn files_per_track_with_gaps_outside_them() {
        let dir = scratch("per_track");
        fs::write(dir.join("t1.bin"), vec![7u8; 10 * 2048]).unwrap();
        fs::write(dir.join("t2.bin"), sectors(5, 3)).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"t1.bin\" BINARY\n TRACK 01 MODE1/2048\n  INDEX 01 00:00:00\n\
             FILE \"T2.BIN\" MOTOROLA\n TRACK 02 AUDIO\n  PREGAP 00:02:00\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let t2 = &image.tracks()[1];
        assert_eq!((t2.pregap_start, t2.start, t2.end), (10, 160, 165));
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(100, &mut raw).unwrap();
        assert!(raw.iter().all(|&b| b == 0), "pregap silence");
        image.read_raw(4, &mut raw).unwrap();
        assert_eq!(&raw[..12], &SYNC);
        assert_eq!(&raw[12..16], &[0x00, 0x02, 0x04, 0x01]);
        assert_eq!(raw[16], 7);
    }

    #[test]
    fn files_in_a_folder_below_the_sheet() {
        // The sheet names `audio\Song2.bin`; the folder on disk is AUDIO.
        let dir = scratch("subfolder");
        fs::create_dir_all(dir.join("AUDIO")).unwrap();
        fs::write(dir.join("data.bin"), vec![7u8; 10 * 2048]).unwrap();
        fs::write(dir.join("AUDIO").join("Song2.bin"), sectors(5, 3)).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"data.bin\" BINARY\n TRACK 01 MODE1/2048\n  INDEX 01 00:00:00\n\
             FILE \"audio\\Song2.bin\" BINARY\n TRACK 02 AUDIO\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(image.tracks()[1].start, &mut raw).unwrap();
        assert_eq!(raw[0], 3);
    }

    #[test]
    fn files_are_not_looked_for_above_the_sheet() {
        // `..\Song2.bin` names a file above the sheet's folder; only the
        // copy next to the sheet counts.
        let root = scratch("above");
        let dir = root.join("disc");
        fs::create_dir_all(&dir).unwrap();
        fs::write(root.join("Song2.bin"), sectors(5, 9)).unwrap();
        fs::write(dir.join("Song2.bin"), sectors(5, 3)).unwrap();
        fs::write(dir.join("disc.cue"), "FILE \"..\\Song2.bin\" BINARY\n TRACK 01 AUDIO\n  INDEX 01 00:00:00\n").unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(image.tracks()[0].start, &mut raw).unwrap();
        assert_eq!(raw[0], 3);
    }

    /// The sector a read failed on as one a drive can't read, and how the
    /// image keeps it.
    fn unreadable(error: &io::Error) -> Option<(u32, Unreadable)> {
        let sector = error.get_ref()?.downcast_ref::<UnreadableSector>()?;
        Some((sector.lba, sector.kind))
    }

    #[test]
    fn sectors_whose_edc_fails_cant_be_read() {
        let dir = scratch("unreadable");
        let mut data: Vec<u8> = (0..10)
            .flat_map(|lba| crate::cdrom::mode1_sector(lba, lba as u8))
            .collect();
        // Sector 5 as copy protections master it: its data doesn't match
        // its EDC.
        data[5 * RAW_SECTOR + 16..5 * RAW_SECTOR + 16 + DATA_SECTOR].fill(0x55);
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();

        let mut data = [0u8; DATA_SECTOR];
        let mut raw = [0u8; RAW_SECTOR];
        let error = image.read_data(5, &mut data).unwrap_err();
        assert!(is_unreadable(&error), "{}", error);
        assert_eq!(unreadable(&error), Some((5, Unreadable::EdcFails)));
        assert!(is_unreadable(&image.read_raw(5, &mut raw).unwrap_err()));
        for lba in [4, 6] {
            image.read_data(lba, &mut data).unwrap();
            assert!(data.iter().all(|&b| b == lba as u8));
            image.read_raw(lba, &mut raw).unwrap();
            assert_eq!(raw[16], lba as u8);
        }
        // A file over it fails there; one before it reads.
        let extent = |lba, size| Extent {
            lba,
            size,
            time: 0,
            date: 0,
            hidden: false,
        };
        let mut buf = vec![0u8; 3 * DATA_SECTOR];
        assert!(
            image
                .read_extent(&extent(4, 3 * DATA_SECTOR as u32), 0, &mut buf)
                .is_err()
        );
        assert_eq!(
            image
                .read_extent(&extent(2, 3 * DATA_SECTOR as u32), 0, &mut buf)
                .unwrap(),
            buf.len()
        );
        // Past the disc is another error.
        assert!(!is_unreadable(&image.read_data(10, &mut data).unwrap_err()));
    }

    #[test]
    fn zero_filled_and_syncless_sectors_cant_be_read() {
        let dir = scratch("zero_filled");
        // Track 1: Mode 1, sectors 0 to 9, with sector 5 all zeros, as a
        // dumper writes a sector the drive failed to read. Track 2: Mode 1
        // again, sectors 12 to 14 after a pregap of 2 sectors of zeros,
        // then a postgap of 2 sectors that the file doesn't store. Track 3:
        // audio, of zeros, from sector 17.
        let mut data: Vec<u8> = (0..10)
            .flat_map(|lba| crate::cdrom::mode1_sector(lba, lba as u8))
            .collect();
        data[5 * RAW_SECTOR..6 * RAW_SECTOR].fill(0);
        // Sector 7 without its sync, as a dumper keeps the bytes a drive
        // gave for a sector it couldn't read.
        data[7 * RAW_SECTOR..][..12].fill(0x60);
        data.extend(sectors(2, 0));
        data.extend((12..15).flat_map(|lba| crate::cdrom::mode1_sector(lba, 7)));
        data.extend(sectors(3, 0));
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY
 TRACK 01 MODE1/2352
  INDEX 01 00:00:00
              TRACK 02 MODE1/2352
  INDEX 00 00:00:10
  INDEX 01 00:00:12
  POSTGAP 00:00:02
              TRACK 03 AUDIO
  INDEX 01 00:00:15
",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();

        let mut data = [0u8; DATA_SECTOR];
        let mut raw = [0u8; RAW_SECTOR];
        let error = image.read_data(5, &mut data).unwrap_err();
        assert!(is_unreadable(&error), "{}", error);
        assert_eq!(unreadable(&error), Some((5, Unreadable::ZeroFilled)));
        let error = image.read_raw(5, &mut raw).unwrap_err();
        assert_eq!(unreadable(&error), Some((5, Unreadable::ZeroFilled)));
        let error = image.read_data(7, &mut data).unwrap_err();
        assert_eq!(unreadable(&error), Some((7, Unreadable::NoSync)));
        let error = image.read_raw(7, &mut raw).unwrap_err();
        assert_eq!(unreadable(&error), Some((7, Unreadable::NoSync)));
        for lba in [4, 6, 8, 12] {
            image.read_data(lba, &mut data).unwrap();
            image.read_raw(lba, &mut raw).unwrap();
        }
        // A data track's pregap of zeros reads, as do the sectors of a gap
        // that the image doesn't store, and silence.
        assert_eq!(image.tracks()[1].start, 12);
        assert_eq!(image.tracks()[2].start, 17);
        for lba in [10, 15, 16, 17] {
            raw.fill(1);
            image.read_raw(lba, &mut raw).unwrap();
            assert!(raw.iter().all(|&b| b == 0), "sector {}", lba);
        }
        for lba in [10, 15] {
            data.fill(1);
            image.read_data(lba, &mut data).unwrap();
            assert!(data.iter().all(|&b| b == 0), "sector {}", lba);
        }

        // An image of 2048-byte sectors keeps no sync, so zeros there are
        // data.
        let mut iso = vec![0u8; 20 * DATA_SECTOR];
        iso[16 * DATA_SECTOR..][..6].copy_from_slice(b"CD001");
        fs::write(dir.join("disc.iso"), iso).unwrap();
        let image = CdImage::open(&dir.join("disc.iso")).unwrap();
        image.read_data(5, &mut data).unwrap();
        image.read_raw(5, &mut raw).unwrap();
    }

    /// A disc of 40 Mode 1 sectors whose volume descriptor carries
    /// CopyLok's mark, as whole sectors: the descriptor at 16, and a band
    /// of sectors 20 to 29 as Redump's dumps keep a CopyLok disc's, sync,
    /// header and 55h for the rest. Returns the raw sectors and the
    /// descriptor.
    fn copylok_disc() -> (Vec<u8>, [u8; DATA_SECTOR]) {
        use crate::cdrom::protection::copylok;
        let pvd = copylok::marked_pvd(&copylok::early_mark());
        let mut data = Vec::new();
        for lba in 0..40u32 {
            let mut raw = crate::cdrom::mode1_sector(lba, lba as u8);
            if lba == 16 {
                raw[16..16 + DATA_SECTOR].copy_from_slice(&pvd);
                let edc = crate::cdrom::edc(&raw[..2064]);
                raw[2064..2068].copy_from_slice(&edc.to_le_bytes());
            }
            if (20..30).contains(&lba) {
                raw[16..].fill(0x55);
            }
            data.extend(raw);
        }
        (data, pvd)
    }

    #[test]
    fn a_copylok_disc_reads_its_band_as_errors() {
        let dir = scratch("copylok");
        let (data, _) = copylok_disc();
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        let notes = image.protection_notes().join("\n");
        assert!(
            notes.contains("CopyLok")
                && notes.contains("early variant")
                && notes.contains("read as errors"),
            "{}",
            notes
        );
        let mut data = [0u8; DATA_SECTOR];
        let mut raw = [0u8; RAW_SECTOR];
        for lba in 20..30 {
            assert!(
                is_unreadable(&image.read_data(lba, &mut data).unwrap_err()),
                "{}",
                lba
            );
            assert!(
                is_unreadable(&image.read_raw(lba, &mut raw).unwrap_err()),
                "{}",
                lba
            );
        }
        // The sectors around the band read as they are.
        for lba in [17, 19, 30, 39] {
            image.read_data(lba, &mut data).unwrap();
            assert!(data.iter().all(|&b| b == lba as u8), "{}", lba);
            image.read_raw(lba, &mut raw).unwrap();
            assert_eq!(raw[16], lba as u8);
        }
    }

    #[test]
    fn a_copylok_disc_in_an_iso_is_noted_as_failing_the_check() {
        let dir = scratch("copylok_iso");
        let (data, pvd) = copylok_disc();
        // The user data of the same sectors, as an ISO keeps them: the
        // band reads as 55h, as good data.
        let iso: Vec<u8> = data
            .chunks(RAW_SECTOR)
            .flat_map(|raw| raw[16..16 + DATA_SECTOR].to_vec())
            .collect();
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        // The same image held in memory, as one from an archive is.
        let in_memory = CdImage::from_memory("disc.iso", iso.into()).unwrap();
        let image = CdImage::open(&dir.join("disc.iso")).unwrap();
        for image in [&image, &in_memory] {
            let notes = image.protection_notes().join("\n");
            assert!(
                notes.contains("CopyLok") && notes.contains("check fails"),
                "{}",
                notes
            );
        }
        let mut data = [0u8; DATA_SECTOR];
        image.read_data(16, &mut data).unwrap();
        assert_eq!(data, pvd);
        image.read_data(25, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 0x55));
    }

    #[test]
    fn discs_without_copylok_have_no_note_of_it() {
        let dir = scratch("no_copylok");
        let (mut data, _) = copylok_disc();
        // The same disc with a plain volume descriptor.
        let mut pvd = crate::cdrom::mode1_sector(16, 0);
        pvd[16] = 1;
        pvd[17..22].copy_from_slice(b"CD001");
        let edc = crate::cdrom::edc(&pvd[..2064]);
        pvd[2064..2068].copy_from_slice(&edc.to_le_bytes());
        data[16 * RAW_SECTOR..17 * RAW_SECTOR].copy_from_slice(&pvd);
        fs::write(dir.join("disc.bin"), data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let image = CdImage::open(&dir.join("disc.cue")).unwrap();
        assert!(
            image.protection_notes().iter().all(|n| !n.contains("CopyLok")),
            "{:?}",
            image.protection_notes()
        );
    }

    /// A small ISO 9660 disc in 2048-byte sectors, with `pvd` for its
    /// primary volume descriptor and one file, `name`, in its root.
    fn iso_with_root_file(pvd: [u8; DATA_SECTOR], name: &[u8]) -> Vec<u8> {
        iso_with_root_files(pvd, &[(name, &[0; 20])])
    }

    /// `iso` as a BIN of whole Mode 1 sectors, with its CUE sheet, in `dir`.
    fn write_bin(dir: &Path, iso: &[u8]) -> PathBuf {
        let mut bin = Vec::new();
        for (lba, data) in iso.chunks(DATA_SECTOR).enumerate() {
            let mut raw = crate::cdrom::mode1_sector(lba as u32, 0);
            raw[16..16 + DATA_SECTOR].copy_from_slice(data);
            let edc = crate::cdrom::edc(&raw[..2064]);
            raw[2064..2068].copy_from_slice(&edc.to_le_bytes());
            bin.extend(raw);
        }
        fs::write(dir.join("disc.bin"), bin).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        dir.join("disc.cue")
    }

    fn safedisc_notes(path: &Path) -> String {
        let image = CdImage::open(path).unwrap();
        image.protection_notes().into_iter().filter(|n| n.contains("SafeDisc")).collect()
    }

    #[test]
    fn a_safedisc_disc_in_an_iso_is_noted_as_failing_the_check() {
        let dir = scratch("safedisc_iso");
        let mastered = crate::cdrom::protection::safedisc::mastered_pvd();
        fs::write(dir.join("disc.iso"), iso_with_root_file(mastered, b"00000001.TMP")).unwrap();
        let notes = safedisc_notes(&dir.join("disc.iso"));
        assert!(notes.contains("2352-byte") && !notes.contains("built from"), "{}", notes);
    }

    #[test]
    fn a_safedisc_image_built_from_files_is_noted_as_such() {
        let dir = scratch("safedisc_rebuilt");
        let rebuilt = crate::cdrom::protection::safedisc::pvd_with(b"ImgBurn v2.5.8.0");
        let iso = iso_with_root_file(rebuilt, b"CLCD32.DLL");
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        let notes = safedisc_notes(&dir.join("disc.iso"));
        assert!(notes.contains("built from") && notes.contains("2352-byte"), "{}", notes);
        // A BIN made from it keeps whole sectors, but not the record.
        let notes = safedisc_notes(&write_bin(&dir, &iso));
        assert!(notes.contains("built from") && !notes.contains("doesn't keep"), "{}", notes);
    }

    #[test]
    fn a_safedisc_rip_and_other_discs_have_no_note() {
        let dir = scratch("safedisc_rip");
        let mastered = crate::cdrom::protection::safedisc::mastered_pvd();
        let rip = iso_with_root_file(mastered, b"00000001.TMP");
        // Without the first track's pregap, which SafeDisc 2.80 checks,
        // the note names the Track 0 file by the CUE sheet's name.
        let cue = write_bin(&dir, &rip);
        let notes = safedisc_notes(&cue);
        assert!(
            notes.contains("pregap") && notes.contains("as `disc (Track 0).bin`"),
            "{}",
            notes
        );
        // With redumper's 72 sectors of it beside the sheet, nothing.
        fs::write(dir.join("disc (Track 0).bin"), vec![0u8; 72 * RAW_SECTOR]).unwrap();
        assert_eq!(safedisc_notes(&cue), "");
        // A disc without SafeDisc's files, even with an empty field.
        let plain = crate::cdrom::protection::safedisc::pvd_with(&[]);
        fs::write(dir.join("plain.iso"), iso_with_root_file(plain, b"SETUP.EXE")).unwrap();
        assert_eq!(safedisc_notes(&dir.join("plain.iso")), "");
    }

    fn protection_notes(path: &Path) -> String {
        CdImage::open(path).unwrap().protection_notes().join("\n")
    }

    #[test]
    fn a_securom_disc_without_its_subchannel_is_noted() {
        let dir = scratch("securom_no_sub");
        let pvd = crate::cdrom::protection::test_early_securom_pvd();
        let iso = iso_with_root_file(pvd, b"SETUP.EXE");
        let notes = protection_notes(&write_bin(&dir, &iso));
        assert!(
            notes.contains("SecuROM 3.x-4.6x") && notes.contains("has no subchannel data"),
            "{}",
            notes
        );
        assert!(!notes.contains("DPM"), "{}", notes);
    }

    #[test]
    fn a_late_securom_disc_without_dpm_is_noted() {
        let dir = scratch("securom_late_no_dpm");
        let pvd = crate::cdrom::protection::test_late_securom_pvd();
        let iso = iso_with_root_file(pvd, b"SETUP.EXE");
        let notes = protection_notes(&write_bin(&dir, &iso));
        assert!(
            notes.contains("SecuROM 4.8x+") && notes.contains("its primary volume descriptor"),
            "{}",
            notes
        );
        assert!(notes.contains("lacks the DPM data"), "{}", notes);
    }

    #[test]
    fn a_securom_cue_with_measurements_suggests_conversion_instead_of_a_new_dump() {
        let dir = scratch("securom_cue_dpm_json");
        let pvd = crate::cdrom::protection::test_late_securom_pvd();
        let iso = iso_with_root_file(pvd, b"SETUP.EXE");
        let cue = write_bin(&dir, &iso);
        let sub = side_file(&CdImage::open(&cue).unwrap(), &[], false);
        fs::write(dir.join("disc.sub"), sub).unwrap();
        fs::write(dir.join("other.dpm.json"), b"{}").unwrap();
        assert!(protection_notes(&cue).contains("dump the disc"));

        fs::write(dir.join("DISC.DPM.JSON"), b"{}").unwrap();
        let image = CdImage::open(&cue).unwrap();
        assert!(image.dpm().is_none());
        let notes = image.protection_notes().join("\n").to_ascii_lowercase();
        assert!(
            notes.contains("disc.dpm.json")
                && notes.contains("disc-archiver")
                && notes.contains("convert")
                && notes.contains("mount the .mds")
                && notes.contains("original .sub or .subcode file")
                && notes.contains("if present")
                && !notes.contains("rip it again")
                && !notes.contains("dump the disc"),
            "{notes}"
        );

        fs::write(dir.join("disc.mds"), b"").unwrap();
        let notes = protection_notes(&cue).to_ascii_lowercase();
        assert!(
            notes.contains("try mounting disc.mds")
                && notes.contains("original .sub or .subcode file")
                && notes.contains("if present")
                && !notes.contains("convert")
                && !notes.contains("dump the disc"),
            "{notes}"
        );
    }

    #[test]
    fn a_securom_program_in_the_root_is_read() {
        // SecuROM 4.85's AddD header after the last section of the program
        // that AUTORUN.INF starts.
        let dir = scratch("securom_program");
        let mut addd = b"AddD".to_vec();
        addd.extend(3u32.to_le_bytes());
        addd.extend(b"4.85\0");
        addd.extend(b"07\0\0");
        addd.resize(64, 0);
        let exe = crate::cdrom::protection::pe::test_program(&[(".text", b"code")], &addd);
        let iso = iso_with_root_files(
            crate::cdrom::protection::test_pvd(),
            &[(b"AUTORUN.INF", b"[autorun]\r\nopen=GAME.EXE /x\r\n"), (b"GAME.EXE", &exe)],
        );
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        let notes = protection_notes(&dir.join("disc.iso"));
        assert!(notes.contains("SecuROM 4.85.07") && notes.contains("GAME.EXE"), "{}", notes);
        assert!(notes.contains("subchannel") && notes.contains("DPM data"), "{}", notes);
    }

    #[test]
    fn an_autorun_inf_that_isnt_ascii_is_read() {
        // A UTF-16 file starts with FFh FEh, which read as two characters
        // of three bytes each, so its first line's byte 5 falls inside the
        // second.
        let dir = scratch("autorun_utf16");
        let iso = iso_with_root_files(
            crate::cdrom::protection::test_pvd(),
            &[(b"AUTORUN.INF", b"\xFF\xFE[\0a\0u\0t\0o\0r\0u\0n\0]\0")],
        );
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        assert_eq!(protection_notes(&dir.join("disc.iso")), "");
    }

    #[test]
    fn a_protectcd_disc_in_an_iso_is_noted() {
        let dir = scratch("protectcd_iso");
        let iso = iso_with_root_file(crate::cdrom::protection::test_pvd(), b"VOB-PCD.KEY");
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        let notes = protection_notes(&dir.join("disc.iso"));
        assert!(
            notes.contains("ProtectCD") && notes.contains("tracks after the first"),
            "{}",
            notes
        );
    }

    #[test]
    fn a_disc_rust_dos_has_not_run_is_named() {
        let dir = scratch("laserlok_iso");
        let iso = iso_with_root_file(crate::cdrom::protection::test_pvd(), b"NOMOUSE.COM");
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        let notes = protection_notes(&dir.join("disc.iso"));
        assert!(notes.contains("LaserLok") && notes.contains("--dpm always"), "{}", notes);
    }

    #[test]
    fn a_plain_disc_has_no_protection_note() {
        let dir = scratch("plain_iso");
        let iso = iso_with_root_file(crate::cdrom::protection::test_pvd(), b"SETUP.EXE");
        fs::write(dir.join("disc.iso"), &iso).unwrap();
        assert_eq!(protection_notes(&dir.join("disc.iso")), "");
    }

    /// Raw sector `lba` of a BlindWrite data file: a Mode 1 sector whose
    /// data is all `lba`, and 96 bytes of subchannel holding `q` as Q.
    fn with_subchannel(lba: u32, q: [u8; 12]) -> Vec<u8> {
        let mut sector = crate::cdrom::mode1_sector(lba, lba as u8).to_vec();
        let mut sub = [0u8; 96];
        sub[12..24].copy_from_slice(&q);
        sector.extend(sub);
        sector
    }

    #[test]
    fn blindwrite_images() {
        use crate::cdrom::{b6t, dpm::Dpm};
        let dir = scratch("blindwrite");
        // Track 1, Mode 1 with subchannel, its pregap stored from sector
        // -150 on: sector 5's Q names track 9 (as a protection might
        // master it), sector 6's has a bad CRC, the others none.
        let mut q5 = [0x41, 0x09, 0x01, 0, 0, 0, 0, 0x00, 0x02, 0x05, 0, 0];
        let crc = q_crc(&q5);
        q5[10..12].copy_from_slice(&crc.to_be_bytes());
        let mut q6 = q5;
        q6[11] ^= 1;
        let mut data = vec![0u8; 150 * 2448];
        for lba in 0..20 {
            let q = match lba {
                5 => q5,
                6 => q6,
                _ => [0; 12],
            };
            data.extend(with_subchannel(lba, q));
        }
        // Sector 7 as copy protections master it: its EDC fails.
        data[(157 * 2448 + 100)..(157 * 2448 + 104)].fill(0xEE);
        fs::write(dir.join("Game.b6i"), data).unwrap();
        // Track 2, audio with a pregap of 10, split into the next file.
        fs::write(dir.join("Game.b00"), sectors(30, 0x22)).unwrap();
        // Track 3 in session 2, Mode 2 Form 1 as 2048-byte sectors.
        fs::write(dir.join("Game.b01"), vec![0x33u8; 10 * 2048]).unwrap();
        let blocks = [
            ("GAME.B6I", 0, -150, 170, 2448),
            ("C:\\Images\\GAME.B00", 0, 20, 30, 2352),
            ("GAME.B01", 0, 60, 10, 2048),
        ];
        let dpm = Dpm {
            start: 0,
            resolution: 10,
            angles: vec![10, 20],
        };
        let descriptor = b6t::build(
            Some("1234567890123"),
            &blocks,
            &[
                &[(2, 4, 1, -150, 150, 170), (1, 2, 2, 20, 10, 30)],
                &[(4, 4, 3, 60, 0, 10)],
            ],
            Some(&dpm),
        );
        fs::write(dir.join("Game.b6t"), descriptor).unwrap();
        let image = CdImage::open(&dir.join("Game.b6t")).unwrap();

        let tracks = image.tracks();
        let layout: Vec<_> = tracks
            .iter()
            .map(|t| {
                (
                    t.number,
                    t.mode,
                    t.session,
                    t.control,
                    t.pregap_start,
                    t.start,
                    t.end,
                )
            })
            .collect();
        assert_eq!(
            layout,
            [
                (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 20),
                (2, TrackMode::Audio, 1, 2, 20, 30, 50),
                (3, TrackMode::Mode1_2048, 2, 4, 60, 60, 70),
            ]
        );
        assert_eq!(image.leadout(), 70);
        assert_eq!(image.data_track().unwrap().number, 3, "the last session's");
        assert_eq!(image.mcn(), Some("1234567890123"));
        assert_eq!(image.dpm(), Some(&dpm));

        let mut sector = [0u8; DATA_SECTOR];
        image.read_data(4, &mut sector).unwrap();
        assert!(sector.iter().all(|&b| b == 4));
        assert!(is_unreadable(&image.read_data(7, &mut sector).unwrap_err()));
        image.read_data(65, &mut sector).unwrap();
        assert!(sector.iter().all(|&b| b == 0x33));
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(40, &mut raw).unwrap();
        assert!(raw.iter().all(|&b| b == 0x22));
        assert!(
            image.read_raw(55, &mut raw).is_err(),
            "between the sessions"
        );

        // The image's subchannel, and for the sectors without, P and Q
        // as the layout has them.
        let mut sub = [0u8; 96];
        image.read_subchannel(5, &mut sub).unwrap();
        assert_eq!(sub[12..24], q5);
        let at = |lba| image.q_position(lba).unwrap();
        assert_eq!(
            at(5),
            QPosition {
                control: 4,
                track: 9,
                index: 1,
                relative: 0,
                absolute: 5
            }
        );
        assert_eq!(
            at(6),
            QPosition {
                control: 4,
                track: 1,
                index: 1,
                relative: 6,
                absolute: 6
            },
            "a bad CRC"
        );
        assert_eq!(
            at(25),
            QPosition {
                control: 2,
                track: 2,
                index: 0,
                relative: 4,
                absolute: 25
            }
        );
        assert_eq!(at(33).relative, 3);
        image.read_subchannel(25, &mut sub).unwrap();
        assert!(sub[..12].iter().all(|&b| b == 0xFF), "P in the pregap");
        assert_eq!(sub[12..15], [0x21, 0x02, 0x00]);
        image.read_subchannel(33, &mut sub).unwrap();
        assert!(sub[..12].iter().all(|&b| b == 0));

        // The files a state and an automount folder count as the disc's.
        let files = track_files(&dir.join("Game.b6t"));
        assert_eq!(files.len(), 3);
        assert!(!lacks_a_track_file(&dir.join("Game.b6t")));

        // A .bwa file beside the descriptor has the whole disc's DPM data.
        let mut bwa = vec![1, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0];
        for word in [0u32, 5, 3, 1, 2, 3] {
            bwa.extend(word.to_le_bytes());
        }
        fs::write(dir.join("GAME.BWA"), bwa).unwrap();
        let image = CdImage::open(&dir.join("Game.b6t")).unwrap();
        assert_eq!(image.dpm().unwrap().angles, [1, 2, 3]);
        assert_eq!(track_files(&dir.join("Game.b6t")).len(), 4);

        fs::remove_file(dir.join("Game.b01")).unwrap();
        assert!(lacks_a_track_file(&dir.join("Game.b6t")));
        assert!(CdImage::open(&dir.join("Game.b6t")).is_err());
    }

    #[test]
    fn blindwrite_descriptors_of_any_name() {
        // Found by their signature, as CHD files are.
        let dir = scratch("blindwrite_named");
        fs::write(dir.join("disc.b5i"), sectors(4, 0)).unwrap();
        let descriptor = crate::cdrom::b6t::build(
            None,
            &[("disc.b5i", 0, 0, 4, 2352)],
            &[&[(1, 0, 1, 0, 0, 4)]],
            None,
        );
        fs::write(dir.join("disc.dat"), descriptor).unwrap();
        let image = CdImage::open(&dir.join("disc.dat")).unwrap();
        assert!(image.tracks()[0].is_audio());
        assert_eq!(image.data_track(), None);
        // A data track can't be in sectors of a size its mode hasn't.
        let descriptor = crate::cdrom::b6t::build(
            None,
            &[("disc.b5i", 0, 0, 4, 2352)],
            &[&[(4, 4, 1, 0, 0, 4)]],
            None,
        );
        fs::write(dir.join("disc.b5t"), descriptor).unwrap();
        assert!(
            CdImage::open(&dir.join("disc.b5t")).is_ok(),
            "Mode 2 Form 1 as whole sectors"
        );
        let descriptor = crate::cdrom::b6t::build(
            None,
            &[("disc.b5i", 0, 0, 4, 2048)],
            &[&[(1, 0, 1, 0, 0, 4)]],
            None,
        );
        fs::write(dir.join("disc.b5t"), descriptor).unwrap();
        assert!(
            CdImage::open(&dir.join("disc.b5t")).is_err(),
            "audio in 2048-byte sectors"
        );
    }

    #[test]
    fn q_subchannel_crc() {
        // CRC-16/XMODEM's check value.
        assert_eq!(crc16(b"123456789"), 0x31C3);
        // A pressed disc's Q at 00:02:00, track 1 index 1, decodes back.
        let track = Track::stored(
            1,
            TrackMode::Mode1_2048,
            0,
            0,
            10,
            Span::new(0, 10, 0, 0, 2048),
        );
        let q = made_q(&track, 0);
        assert_eq!(q[..10], [0x41, 0x01, 0x01, 0, 0, 0, 0, 0x00, 0x02, 0x00]);
        assert_eq!(
            decode_q(&q),
            Some(QPosition {
                control: 4,
                track: 1,
                index: 1,
                relative: 0,
                absolute: 0
            })
        );
    }

    #[test]
    fn the_disc_has_its_sectors_and_the_two_seconds_before_sector_0() {
        let dir = scratch("on_disc");
        let mut raw = sectors(17, 0);
        raw[16 * RAW_SECTOR + 16 + 1..16 * RAW_SECTOR + 16 + 6].copy_from_slice(b"CD001");
        fs::write(dir.join("game.bin"), &raw).unwrap();
        let image = CdImage::open(&dir.join("game.bin")).unwrap();
        // Sectors 0 to 16, and the first track's pregap from 00:00:00
        // (-150) to 00:01:74 (-1), whose numbers wrap below 0.
        for lba in [0, 16, 1u32.wrapping_neg(), 150u32.wrapping_neg()] {
            assert!(image.on_disc(lba), "{lba:08X}");
        }
        // The lead-out on, and the rest of the numbers below 0.
        for lba in [17, 0x7FFF_FF00, 0x8000_0000, 151u32.wrapping_neg()] {
            assert!(!image.on_disc(lba), "{lba:08X}");
        }
    }

    #[test]
    fn bare_images_are_probed_for_their_sector_format() {
        let dir = scratch("bare");
        let mut raw = sectors(17, 0);
        raw[16 * RAW_SECTOR + 16 + 1..16 * RAW_SECTOR + 16 + 6].copy_from_slice(b"CD001");
        fs::write(dir.join("game.bin"), &raw).unwrap();
        let image = CdImage::open(&dir.join("game.bin")).unwrap();
        assert_eq!(image.tracks()[0].mode, TrackMode::Mode1_2352);
        assert_eq!(image.leadout(), 17);

        // High Sierra has "CDROM" at byte 9.
        let mut old = vec![0u8; 17 * 2048];
        old[16 * 2048 + 9..16 * 2048 + 14].copy_from_slice(b"CDROM");
        fs::write(dir.join("old.iso"), &old).unwrap();
        let image = CdImage::open(&dir.join("old.iso")).unwrap();
        assert_eq!(image.tracks()[0].mode, TrackMode::Mode1_2048);

        fs::write(dir.join("junk.iso"), vec![0u8; 40 * 2048]).unwrap();
        assert!(CdImage::open(&dir.join("junk.iso")).is_err());
    }

    #[test]
    fn images_held_in_memory() {
        let mut iso = vec![0u8; 17 * 2048];
        iso[16 * 2048 + 1..16 * 2048 + 6].copy_from_slice(b"CD001");
        let iso = MemoryImage::from(iso);
        assert!(CdImage::probe(&iso));
        let image = CdImage::from_memory("GAME.ISO", iso).unwrap();
        assert_eq!(image.tracks()[0].mode, TrackMode::Mode1_2048);
        assert_eq!(image.leadout(), 17);
        let mut sector = [0u8; DATA_SECTOR];
        image.read_data(16, &mut sector).unwrap();
        assert_eq!(&sector[1..6], b"CD001");
        assert!(!CdImage::probe(&MemoryImage::new(40 * 2048)));
        assert!(CdImage::from_memory("junk.iso", MemoryImage::new(40 * 2048)).is_err());
    }

    #[test]
    #[allow(clippy::arc_with_non_send_sync)]
    fn a_sheet_at_the_root_of_an_overlaid_drive() {
        use crate::overlay::{Folder, Overlay};
        let dir = scratch("overlaid");
        fs::create_dir_all(dir.join("lower")).unwrap();
        fs::write(dir.join("lower/game.bin"), data_sectors(0, 5, 4)).unwrap();
        fs::write(dir.join("lower/game.cue"), "FILE \"game.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n")
            .unwrap();
        let lower = Box::new(Folder::new(dir.join("lower"), Default::default()));
        let overlay = Overlay::new(lower, Some(dir.join("upper"))).unwrap();
        let layer = hostfs::add_layer(std::sync::Arc::new(overlay));
        let image = CdImage::open(&layer.root().join("game.cue")).unwrap();
        assert_eq!(image.leadout(), 5);
        let mut data = [0u8; DATA_SECTOR];
        image.read_data(2, &mut data).unwrap();
        assert!(data.iter().all(|&b| b == 4));
    }

    /// The 96 bytes of linear subchannel of sector `lba` of a disc of one
    /// data track from 0, with R holding `lba`; its Q's CRC broken as
    /// SecuROM's mastering does (XOR 8001h) when `bad`.
    fn linear_sub(track: &Track, lba: u32, bad: bool) -> [u8; 96] {
        let mut sub = [0u8; 96];
        let mut q = made_q(track, lba);
        if bad {
            q[10] ^= 0x80;
            q[11] ^= 0x01;
        }
        sub[12..24].copy_from_slice(&q);
        sub[24] = lba as u8;
        sub
    }

    #[test]
    fn subchannel_files_beside_a_sheet() {
        let dir = scratch("sub_file");
        let count = 300u32;
        let track = Track::stored(
            1,
            TrackMode::Mode1_2352,
            0,
            0,
            count,
            Span::new(0, count, 0, 0, 2352),
        );
        let cue = "FILE \"disc.img\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n";
        fs::write(dir.join("disc.img"), sectors(count as usize, 0)).unwrap();
        fs::write(dir.join("game.cue"), cue).unwrap();
        // CloneCD's and DiscImageCreator's layout, named as the data file:
        // from sector 0, each channel's bytes after the one before.
        let clone: Vec<u8> = (0..count)
            .flat_map(|lba| linear_sub(&track, lba, lba == 100))
            .collect();
        fs::write(dir.join("DISC.SUB"), &clone).unwrap();
        let image = CdImage::open(&dir.join("game.cue")).unwrap();
        let mut sub = [0u8; 96];
        image.read_subchannel(100, &mut sub).unwrap();
        assert_eq!(sub, linear_sub(&track, 100, true), "the bad Q as the disc has it");
        image.read_subchannel(299, &mut sub).unwrap();
        assert_eq!(sub[24], 299u32 as u8);
        assert_eq!(image.q_position(100).unwrap().absolute, 100);
        let files = track_files(&dir.join("game.cue"));
        let named = |p: &PathBuf| p.file_name().unwrap().eq_ignore_ascii_case("disc.sub");
        assert!(files.iter().any(named), "{:?}", files);

        // redumper's: raw P-W, from 150 sectors before 0 in the lead-in,
        // whose Qs (track 0) say nothing of where they are.
        fs::remove_file(dir.join("DISC.SUB")).unwrap();
        let mut raw = Vec::new();
        for i in 0..150u32 {
            let mut lead_in = [0u8; 96];
            lead_in[12..24].copy_from_slice(&made_q(&track, i));
            lead_in[13] = 0;
            let crc = q_crc(&lead_in[12..24]);
            lead_in[22..24].copy_from_slice(&crc.to_be_bytes());
            raw.extend(super::super::interleave_subchannel(&lead_in));
        }
        for lba in 0..count {
            raw.extend(super::super::interleave_subchannel(&linear_sub(&track, lba, lba == 7)));
        }
        fs::write(dir.join("game.subcode"), &raw).unwrap();
        let image = CdImage::open(&dir.join("game.cue")).unwrap();
        image.read_subchannel(7, &mut sub).unwrap();
        assert_eq!(sub, linear_sub(&track, 7, true));
        image.read_subchannel(250, &mut sub).unwrap();
        assert_eq!(sub, linear_sub(&track, 250, false));

        // A file of another size, or whose Qs say nothing, is left alone:
        // the drive makes P and Q from the layout.
        fs::write(dir.join("game.subcode"), &raw[..raw.len() - 1]).unwrap();
        let image = CdImage::open(&dir.join("game.cue")).unwrap();
        image.read_subchannel(7, &mut sub).unwrap();
        assert_eq!(sub[12..24], made_q(&track, 7));
        assert_eq!(sub[24], 0);
        fs::write(dir.join("game.subcode"), vec![0u8; raw.len()]).unwrap();
        let image = CdImage::open(&dir.join("game.cue")).unwrap();
        image.read_subchannel(7, &mut sub).unwrap();
        assert_eq!(sub[12..24], made_q(&track, 7));

        // A file left alone doesn't hide one named as a data file.
        fs::write(dir.join("DISC.SUB"), &clone).unwrap();
        let image = CdImage::open(&dir.join("game.cue")).unwrap();
        image.read_subchannel(100, &mut sub).unwrap();
        assert_eq!(sub, linear_sub(&track, 100, true));
        let files = track_files(&dir.join("game.cue"));
        assert!(files.iter().any(named), "{:?}", files);
    }

    #[test]
    fn clonecd_images() {
        let dir = scratch("clonecd");
        // A data track of 200 sectors whose sector 50 a drive couldn't
        // read (its EDC doesn't match its data), then an audio track of
        // 100 with a pregap of 20 in the image, its copy flag set.
        let mut img: Vec<u8> = (0..200)
            .flat_map(|lba| crate::cdrom::mode1_sector(lba, lba as u8))
            .collect();
        img[50 * RAW_SECTOR + 16] ^= 0xFF;
        img.extend(sectors(100, 7));
        fs::write(dir.join("Game.IMG"), &img).unwrap();
        let ccd = "[CloneCD]\r\nVersion=3\r\n[Disc]\r\nTocEntries=5\r\nSessions=1\r\n\
            DataTracksScrambled=0\r\nCDTextLength=0\r\nCATALOG=0724384512345\r\n\
            [Session 1]\r\nPreGapMode=1\r\nPreGapSubC=0\r\n\
            [Entry 0]\r\nSession=1\r\nPoint=0xa2\r\nControl=0x04\r\nPLBA=300\r\n\
            [Entry 1]\r\nSession=1\r\nPoint=0x01\r\nControl=0x04\r\nPLBA=0\r\n\
            [Entry 2]\r\nSession=1\r\nPoint=0x02\r\nControl=0x02\r\nPLBA=220\r\n\
            [TRACK 1]\r\nMODE=1\r\nINDEX 1=0\r\n\
            [TRACK 2]\r\nMODE=0\r\nINDEX 0=200\r\nINDEX 1=220\r\n";
        fs::write(dir.join("game.ccd"), ccd).unwrap();
        let span = Span::new(0, 300, 0, 0, 2352);
        let data = Track::stored(1, TrackMode::Mode1_2352, 0, 0, 300, span);
        let sub: Vec<u8> = (0..300)
            .flat_map(|lba| linear_sub(&data, lba, lba == 120))
            .collect();
        fs::write(dir.join("game.sub"), &sub).unwrap();

        let image = CdImage::open(&dir.join("game.ccd")).unwrap();
        let tracks: Vec<_> = image
            .tracks()
            .iter()
            .map(|t| (t.number, t.mode, t.pregap_start, t.start, t.end, t.control))
            .collect();
        assert_eq!(
            tracks,
            [
                (1, TrackMode::Mode1_2352, 0, 0, 200, 4),
                (2, TrackMode::Audio, 200, 220, 300, 2)
            ]
        );
        assert_eq!(image.leadout(), 300);
        assert_eq!(image.mcn(), Some("0724384512345"));
        let mut buf = [0u8; DATA_SECTOR];
        let mut raw = [0u8; RAW_SECTOR];
        image.read_data(49, &mut buf).unwrap();
        assert!(buf.iter().all(|&b| b == 49));
        assert!(is_unreadable(&image.read_data(50, &mut buf).unwrap_err()));
        assert!(is_unreadable(&image.read_raw(50, &mut raw).unwrap_err()));
        image.read_raw(250, &mut raw).unwrap();
        assert!(raw.iter().all(|&b| b == 7), "audio as the image has it");
        // The subchannel file beside it, named as it: a bad Q as dumped.
        let mut got = [0u8; 96];
        image.read_subchannel(120, &mut got).unwrap();
        assert_eq!(got, linear_sub(&data, 120, true));
        let mut files: Vec<String> = track_files(&dir.join("game.ccd"))
            .iter()
            .map(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_lowercase()
            })
            .collect();
        files.sort();
        assert_eq!(files, ["game.img", "game.sub"]);
        assert!(!lacks_a_track_file(&dir.join("game.ccd")));

        // A descriptor of another name is read as one by how it starts,
        // and looks for the image named as it.
        fs::copy(dir.join("game.ccd"), dir.join("other.txt")).unwrap();
        let error = CdImage::open(&dir.join("other.txt")).unwrap_err();
        assert!(error.contains("other.img"), "{}", error);
        fs::remove_file(dir.join("Game.IMG")).unwrap();
        assert!(lacks_a_track_file(&dir.join("game.ccd")));
        fs::write(dir.join("two.ccd"), ccd.replace("Sessions=1", "Sessions=2")).unwrap();
        let error = CdImage::open(&dir.join("two.ccd")).unwrap_err();
        assert!(
            error.contains("two.ccd") && error.contains("several sessions"),
            "{}",
            error
        );
    }

    /// A CloneCD image whose `[TRACK]` sections took their index points
    /// from a misplaced Q, as a dump of Demise: Rise of the Ku'tan's disc
    /// did: here track 1's INDEX 1 is in track 2's pregap. Taken as the
    /// start, it would put track 2's pregap before track 1 starts, and
    /// the disc's sector 0 that far into the image. The tracks start
    /// where the table of contents says.
    #[test]
    fn clonecd_tracks_start_where_the_table_of_contents_says() {
        let dir = scratch("clonecd-toc");
        let mut img: Vec<u8> = (0..200)
            .flat_map(|lba| crate::cdrom::mode1_sector(lba, lba as u8))
            .collect();
        img.extend(sectors(100, 7));
        fs::write(dir.join("game.img"), &img).unwrap();
        let ccd = "[CloneCD]\r\nVersion=3\r\n[Disc]\r\nTocEntries=3\r\nSessions=1\r\n\
            DataTracksScrambled=0\r\n\
            [Entry 0]\r\nSession=1\r\nPoint=0xa2\r\nControl=0x00\r\nPLBA=300\r\n\
            [Entry 1]\r\nSession=1\r\nPoint=0x01\r\nControl=0x04\r\nPLBA=0\r\n\
            [Entry 2]\r\nSession=1\r\nPoint=0x02\r\nControl=0x00\r\nPLBA=220\r\n\
            [TRACK 1]\r\nMODE=1\r\nINDEX 1=210\r\n\
            [TRACK 2]\r\nMODE=0\r\nINDEX 0=200\r\nINDEX 1=280\r\n";
        fs::write(dir.join("game.ccd"), ccd).unwrap();

        let image = CdImage::open(&dir.join("game.ccd")).unwrap();
        let tracks: Vec<_> = image
            .tracks()
            .iter()
            .map(|t| (t.number, t.mode, t.pregap_start, t.start, t.end))
            .collect();
        assert_eq!(
            tracks,
            [
                (1, TrackMode::Mode1_2352, 0, 0, 200),
                (2, TrackMode::Audio, 200, 220, 300)
            ]
        );
        assert_eq!(image.data_track().unwrap().number, 1);
        let mut buf = [0u8; DATA_SECTOR];
        image.read_data(16, &mut buf).unwrap();
        assert!(
            buf.iter().all(|&b| b == 16),
            "the volume descriptor's sector"
        );
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(250, &mut raw).unwrap();
        assert!(raw.iter().all(|&b| b == 7), "audio of track 2");
    }

    /// Raw sector `lba` of an Alcohol data file: a Mode 1 sector whose
    /// data is all `lba` where `data`, else 2352 bytes of `lba`, and 96
    /// bytes of interleaved subchannel holding `q` as Q if `sub`.
    fn mdf_sector(lba: u32, data: bool, sub: Option<[u8; 12]>) -> Vec<u8> {
        let mut sector = match data {
            true => crate::cdrom::mode1_sector(lba, lba as u8).to_vec(),
            false => vec![lba as u8; RAW_SECTOR],
        };
        if let Some(q) = sub {
            let mut linear = [0u8; 96];
            linear[12..24].copy_from_slice(&q);
            sector.extend(crate::cdrom::interleave_subchannel(&linear));
        }
        sector
    }

    fn layout(image: &CdImage) -> Vec<(u8, TrackMode, u8, u8, u32, u32, u32)> {
        let tracks = image.tracks().iter();
        tracks
            .map(|t| {
                (
                    t.number,
                    t.mode,
                    t.session,
                    t.control,
                    t.pregap_start,
                    t.start,
                    t.end,
                )
            })
            .collect()
    }

    #[test]
    fn alcohol_images() {
        use crate::cdrom::{dpm::Dpm, mds};
        let dir = scratch("alcohol");
        // Track 1, Mode 1 with interleaved subchannel: sector 5's Q names
        // track 9. Track 2, audio with subchannel, its pregap of 150
        // stored after track 1 as Alcohol stores it.
        let mut q5 = [0x41, 0x09, 0x01, 0, 0, 0, 0, 0x00, 0x02, 0x05, 0, 0];
        let crc = q_crc(&q5);
        q5[10..12].copy_from_slice(&crc.to_be_bytes());
        let mut data = Vec::new();
        for lba in 0..20 {
            data.extend(mdf_sector(
                lba,
                true,
                Some(if lba == 5 { q5 } else { [0; 12] }),
            ));
        }
        for lba in 20..200 {
            data.extend(mdf_sector(lba, false, Some([0; 12])));
        }
        fs::write(dir.join("Game.MDF"), data).unwrap();
        let tracks = [
            (0xAA, 8, 1, 0, 0, 150, 20),
            (0xA9, 8, 2, 170, 170 * 2448, 150, 30),
        ];
        let words: &[u32] = &[0, 10, 2, 10, 20];
        fs::write(
            dir.join("Game.mds"),
            mds::build(&[&tracks], "*.mdf", &[(1, words)]),
        )
        .unwrap();
        let image = CdImage::open(&dir.join("Game.mds")).unwrap();
        assert_eq!(
            layout(&image),
            [
                (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 20),
                (2, TrackMode::Audio, 1, 0, 20, 170, 200)
            ]
        );
        assert_eq!(
            image.dpm(),
            Some(&Dpm {
                start: 0,
                resolution: 10,
                angles: vec![10, 20]
            })
        );
        let mut sector = [0u8; DATA_SECTOR];
        image.read_data(4, &mut sector).unwrap();
        assert!(sector.iter().all(|&b| b == 4));
        let mut raw = [0u8; RAW_SECTOR];
        for lba in [20, 100, 170, 199] {
            image.read_raw(lba, &mut raw).unwrap();
            assert!(raw.iter().all(|&b| b == lba as u8), "sector {}", lba);
        }
        // The subchannel reads back deinterleaved.
        let mut sub = [0u8; 96];
        image.read_subchannel(5, &mut sub).unwrap();
        assert_eq!(sub[12..24], q5);
        assert_eq!(image.q_position(5).unwrap().track, 9);
        assert_eq!(image.q_position(6).unwrap().track, 1);

        let files = track_files(&dir.join("Game.mds"));
        assert_eq!(files.len(), 1);
        assert!(
            files[0].to_string_lossy().to_ascii_lowercase().ends_with("game.mdf"),
            "{:?}",
            files
        );
        assert!(!lacks_a_track_file(&dir.join("Game.mds")));
        fs::remove_file(dir.join("Game.MDF")).unwrap();
        assert!(lacks_a_track_file(&dir.join("Game.mds")));
        assert!(CdImage::open(&dir.join("Game.mds")).is_err());
    }

    #[test]
    fn alcohol_pregaps_in_the_file_or_not() {
        use crate::cdrom::mds;
        let dir = scratch("alcohol_pregaps");
        let data: Vec<u8> = (0..60)
            .flat_map(|i| vec![i as u8 + 1; RAW_SECTOR])
            .collect();
        fs::write(dir.join("disc.mdf"), data).unwrap();
        // Track 2's INDEX 01 right after track 1's sectors in the file:
        // its pregap isn't stored (as libMirage reads every pregap), and
        // reads as silence. Track 3's pregap is stored after track 2,
        // which counts it in its length.
        let tracks = [
            (0xA9, 0, 1, 0, 0, 150, 20),
            (0xA9, 0, 2, 30, 20 * 2352, 10, 25),
            (0xA9, 0, 3, 55, 45 * 2352, 5, 15),
        ];
        fs::write(dir.join("disc.mds"), mds::build(&[&tracks], "*.mdf", &[])).unwrap();
        let image = CdImage::open(&dir.join("disc.mds")).unwrap();
        assert_eq!(
            layout(&image),
            [
                (1, TrackMode::Audio, 1, 0, 0, 0, 20),
                (2, TrackMode::Audio, 1, 0, 20, 30, 50),
                (3, TrackMode::Audio, 1, 0, 50, 55, 70),
            ]
        );
        let mut raw = [0u8; RAW_SECTOR];
        let read = |lba: u32, raw: &mut [u8; RAW_SECTOR]| {
            image.read_raw(lba, raw).unwrap();
            raw[0]
        };
        assert_eq!(read(19, &mut raw), 20);
        assert_eq!(read(25, &mut raw), 0, "track 2's pregap isn't stored");
        assert_eq!(read(30, &mut raw), 21);
        assert_eq!(
            read(49, &mut raw),
            40,
            "track 2 ends where track 3's pregap starts"
        );
        assert_eq!(read(50, &mut raw), 41, "track 3's pregap is stored");
        assert_eq!(read(55, &mut raw), 46);
        assert_eq!(read(69, &mut raw), 60);

        // A track past the largest offset a file can have is refused.
        let past = [(0xA9, 0, 1, 0, u64::MAX - 2352, 150, 20)];
        fs::write(dir.join("past.mds"), mds::build(&[&past], "disc.mdf", &[])).unwrap();
        let error = CdImage::open(&dir.join("past.mds")).err().unwrap();
        assert!(error.contains("past any file's end"), "{}", error);
    }

    #[test]
    fn alcohol_sessions() {
        use crate::cdrom::mds;
        let dir = scratch("alcohol_sessions");
        // Whole sectors that start with the sync, 11h after it.
        let sector: Vec<u8> = SYNC.iter().copied().chain([0x11; RAW_SECTOR - 12]).collect();
        fs::write(dir.join("cd.mdf"), sector.repeat(30)).unwrap();
        let first = [(0xAA, 0, 1, 0, 0, 150, 20)];
        let second = [(0xEC, 0, 2, 11400, 20 * 2352, 150, 10)];
        fs::write(
            dir.join("cd.mds"),
            mds::build(&[&first, &second], "cd.mdf", &[]),
        )
        .unwrap();
        let image = CdImage::open(&dir.join("cd.mds")).unwrap();
        assert_eq!(
            layout(&image),
            [
                (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 20),
                (2, TrackMode::Mode2_2352, 2, 4, 11250, 11400, 11410),
            ]
        );
        assert_eq!(image.data_track().unwrap().number, 2);
        let mut raw = [0u8; RAW_SECTOR];
        image.read_raw(11405, &mut raw).unwrap();
        assert_eq!(raw[100], 0x11);
    }

    /// The DPM data the disc archiver measured on its simulated drive for
    /// the descriptors of `testdata/make_mds.py`.
    fn toolkit_dpm() -> crate::cdrom::dpm::Dpm {
        crate::cdrom::dpm::Dpm {
            start: 0,
            resolution: 10,
            angles: vec![
                283, 566, 849, 1132, 1414, 1697, 1980, 2263, 2546, 2828, 3111, 3394, 3677, 3959,
                4242, 4524, 4807, 5090, 5372, 5655, 5946, 6237, 6528, 6818, 7109, 7400, 7691, 7982,
                8273, 8564, 8854, 9145, 9436, 9727, 10017, 10308, 10599, 10889, 11180, 11469,
                11752, 12034, 12316, 12599, 12881, 13163, 13444, 13726,
            ],
        }
    }

    /// The MDS descriptors refurbished-dinosaurs-toolkit's disc archiver
    /// wrote (`testdata/make_mds.py`): its data track and audio track,
    /// and the DPM data it measured on its simulated drive.
    #[test]
    fn toolkit_mds_images() {
        let dir = scratch("toolkit_mds");
        // The archiver writes every sector from track 1's INDEX 01 on,
        // track 2's pregap among them.
        let data: Vec<u8> = (0..481)
            .flat_map(|lba| mdf_sector(lba, lba < 31, None))
            .collect();
        fs::write(dir.join("dpm.mdf"), &data).unwrap();
        fs::write(dir.join("plain.mdf"), &data).unwrap();
        fs::write(
            dir.join("dpm.mds"),
            include_bytes!("testdata/toolkit-dpm.mds"),
        )
        .unwrap();
        fs::write(
            dir.join("plain.mds"),
            include_bytes!("testdata/toolkit-plain.mds"),
        )
        .unwrap();
        let measured = toolkit_dpm();
        for (name, dpm) in [("dpm.mds", Some(&measured)), ("plain.mds", None)] {
            let image = CdImage::open(&dir.join(name)).unwrap();
            assert_eq!(
                layout(&image),
                [
                    (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 31),
                    (2, TrackMode::Audio, 1, 0, 31, 181, 481)
                ],
                "{}",
                name
            );
            assert_eq!(image.dpm(), dpm, "{}", name);
            let mut raw = [0u8; RAW_SECTOR];
            for lba in 0..481 {
                image.read_raw(lba, &mut raw).unwrap();
                assert_eq!(
                    raw[..],
                    mdf_sector(lba, lba < 31, None)[..],
                    "{} sector {}",
                    name,
                    lba
                );
            }
        }
    }

    /// Sector `lba`'s subchannel in a side file of `image`: P and Q as the
    /// layout makes them, R holding `lba`, and the Q's CRC broken where
    /// `bad`.
    fn side_sub(image: &CdImage, lba: u32, bad: bool) -> [u8; 96] {
        let track = image.track_at(lba).unwrap();
        let mut sub = linear_sub(track, lba, bad);
        if lba < track.start {
            sub[..12].fill(0xFF);
        }
        sub
    }

    /// A subchannel file of `image`'s disc, the Q of the sectors in `bad`
    /// with a broken CRC: as redumper writes a `.subcode` when `raw`
    /// (interleaved, from sector -150, which it didn't read, to 100
    /// sectors past the lead-out's start), else as CloneCD writes a `.sub`
    /// (from sector 0 to the lead-out).
    fn side_file(image: &CdImage, bad: &[u32], raw: bool) -> Vec<u8> {
        let mut out = Vec::new();
        if raw {
            out.extend(vec![0u8; 150 * 96]);
        }
        for lba in 0..image.leadout() {
            let sub = side_sub(image, lba, bad.contains(&lba));
            match raw {
                true => out.extend(super::super::interleave_subchannel(&sub)),
                false => out.extend(sub),
            }
        }
        if raw {
            out.extend(vec![0u8; 100 * 96]);
        }
        out
    }

    /// The bincue-split copy of the disc archiver: one .bin per track and
    /// the descriptor of them with the DPM data (`testdata/make_mds.py`),
    /// with redumper's `.subcode` or a CloneCD `.sub` beside it. The data
    /// track and the audio track after its pregap read the side file's
    /// subchannel at their own sectors, a Q whose CRC is broken as it is,
    /// and the DPM data stays in force.
    #[test]
    fn toolkit_split_mds_with_a_subcode_file() {
        let dir = scratch("toolkit_split");
        // Track 2's file holds its pregap of 150 before its 300 sectors.
        let data: Vec<u8> = (0..31)
            .flat_map(|lba| mdf_sector(lba, true, None))
            .collect();
        let audio: Vec<u8> = (31..481)
            .flat_map(|lba| mdf_sector(lba, false, None))
            .collect();
        fs::write(dir.join("Synth (Track 1).bin"), &data).unwrap();
        fs::write(dir.join("Synth (Track 2).bin"), &audio).unwrap();
        let mds = dir.join("Synth.mds");
        fs::write(&mds, include_bytes!("testdata/toolkit-split.mds")).unwrap();
        let plain = CdImage::open(&mds).unwrap();
        assert_eq!(
            layout(&plain),
            [
                (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 31),
                (2, TrackMode::Audio, 1, 0, 31, 181, 481)
            ]
        );
        assert!(plain.notes().is_empty(), "{:?}", plain.notes());
        let mut sub = [0u8; 96];
        plain.read_subchannel(10, &mut sub).unwrap();
        assert_eq!(
            sub[12..24],
            made_q(&plain.tracks()[0], 10),
            "made from the layout"
        );

        // A sector of each track, track 2's pregap among them.
        let bad = [10, 100, 300];
        for (name, raw) in [("Synth.subcode", true), ("SYNTH.SUB", false)] {
            let _ = fs::remove_file(dir.join("Synth.subcode"));
            fs::write(dir.join(name), side_file(&plain, &bad, raw)).unwrap();
            let image = CdImage::open(&mds).unwrap();
            assert_eq!(image.dpm(), Some(&toolkit_dpm()), "{}", name);
            // Every sector, so each side of each boundary: track 1's last,
            // track 2's pregap in its own file, its INDEX 01, the last.
            for lba in 0..481 {
                image.read_subchannel(lba, &mut sub).unwrap();
                let want = side_sub(&plain, lba, bad.contains(&lba));
                assert_eq!(sub, want, "{} sector {}", name, lba);
            }
            // The Q with a broken CRC reads as the file has it; the
            // position a drive reports there is the layout's.
            image.read_subchannel(100, &mut sub).unwrap();
            assert_ne!(u16::from_be_bytes([sub[22], sub[23]]), q_crc(&sub[12..24]));
            let at = image.q_position(100).unwrap();
            assert_eq!(
                (at.track, at.index, at.relative, at.absolute),
                (2, 0, 80, 100)
            );
            // On a host that ignores case the file goes by the name asked.
            let lower = name.to_ascii_lowercase();
            let notes = image.notes().join("\n").to_ascii_lowercase();
            assert!(
                notes.contains(&lower) && notes.contains("subchannel of"),
                "{}",
                notes
            );
            let files = track_files(&mds);
            assert_eq!(files.len(), 3, "{:?}", files);
            let last = files[2]
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            assert_eq!(last, lower);
        }
    }

    /// An Alcohol image of one data track with DPM data and redumper's
    /// `.subcode` beside it, named as the descriptor.
    #[test]
    fn alcohol_data_track_with_a_subcode_file() {
        use crate::cdrom::{dpm::Dpm, mds};
        let dir = scratch("alcohol_subcode");
        let data: Vec<u8> = (0..300)
            .flat_map(|lba| mdf_sector(lba, true, None))
            .collect();
        fs::write(dir.join("game.mdf"), data).unwrap();
        let tracks = [(0xAA, 0, 1, 0, 0, 150, 300)];
        let words: &[u32] = &[0, 100, 3, 300, 600, 900];
        fs::write(
            dir.join("Game.mds"),
            mds::build(&[&tracks], "*.mdf", &[(1, words)]),
        )
        .unwrap();
        let plain = CdImage::open(&dir.join("Game.mds")).unwrap();
        fs::write(dir.join("game.subcode"), side_file(&plain, &[42], true)).unwrap();
        let image = CdImage::open(&dir.join("Game.mds")).unwrap();
        assert_eq!(
            image.dpm(),
            Some(&Dpm {
                start: 0,
                resolution: 100,
                angles: vec![300, 600, 900]
            })
        );
        let mut sub = [0u8; 96];
        image.read_subchannel(42, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 42, true));
        image.read_subchannel(299, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 299, false));
        assert_eq!(image.q_position(42).unwrap().absolute, 42);
        let notes = image.notes().join("\n").to_ascii_lowercase();
        assert!(
            notes.contains("game.subcode")
                && notes.contains("redumper")
                && notes.contains("-150 to 399"),
            "{}",
            notes
        );

        // A file that stops before the disc does, as a dump that stopped
        // or a tool that leaves out the last sectors writes one, gives the
        // sectors it has; the others read the layout's, and the log says
        // which.
        let full = side_file(&plain, &[42, 250], true);
        fs::write(dir.join("game.subcode"), &full[..(150 + 200) * 96]).unwrap();
        let image = CdImage::open(&dir.join("Game.mds")).unwrap();
        image.read_subchannel(42, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 42, true));
        image.read_subchannel(199, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 199, false));
        image.read_subchannel(250, &mut sub).unwrap();
        assert_eq!(sub[12..24], made_q(&plain.tracks()[0], 250));
        assert_eq!(sub[24], 0);
        let notes = image.notes().join("\n");
        assert!(
            notes.contains("sectors -150 to 199")
                && notes.contains("no entry for sectors 200 to 299"),
            "{}",
            notes
        );
        let name = |p: &PathBuf| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase()
        };
        let names = |files: Vec<PathBuf>| files.iter().map(name).collect::<Vec<_>>();
        assert_eq!(
            names(track_files(&dir.join("Game.mds"))),
            ["game.mdf", "game.subcode"]
        );
        // A .sub of the name is looked for first, in any case.
        fs::write(dir.join("game.subcode"), &full).unwrap();
        fs::write(dir.join("GAME.SUB"), side_file(&plain, &[7], false)).unwrap();
        let image = CdImage::open(&dir.join("Game.mds")).unwrap();
        image.read_subchannel(7, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 7, true));
        assert!(
            image.notes().iter().all(|n| !n.contains("isn't read")),
            "{:?}",
            image.notes()
        );
        assert_eq!(
            names(track_files(&dir.join("Game.mds"))),
            ["game.mdf", "game.sub"]
        );
        // A .sub whose Qs say nothing is refused, and the .subcode after it
        // is read, and recorded in a save state in its place.
        fs::write(dir.join("GAME.SUB"), vec![0u8; 300 * 96]).unwrap();
        let image = CdImage::open(&dir.join("Game.mds")).unwrap();
        image.read_subchannel(250, &mut sub).unwrap();
        assert_eq!(sub, side_sub(&plain, 250, true));
        let notes = image.notes().join("\n").to_ascii_lowercase();
        assert!(
            notes.contains("game.sub isn't read") && notes.contains("doesn't say which sector"),
            "{}",
            notes
        );
        assert_eq!(
            names(track_files(&dir.join("Game.mds"))),
            ["game.mdf", "game.subcode"]
        );
    }

    /// redumper's `.subcode` of a small disc: its first entry is the
    /// lead-in's start (sector -45150), so the file is almost all lead-in,
    /// whose Qs give no sector. The layout is found at the disc's own
    /// sectors, and every sector of the disc reads its entry.
    #[test]
    fn a_small_disc_with_a_whole_lead_in() {
        let dir = scratch("small_subcode");
        let count = 40u32;
        let span = Span::new(0, count, 0, 0, 2352);
        let track = Track::stored(1, TrackMode::Mode1_2352, 0, 0, count, span);
        let cue = "FILE \"small.bin\" BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n";
        fs::write(dir.join("small.bin"), sectors(count as usize, 0)).unwrap();
        fs::write(dir.join("small.cue"), cue).unwrap();
        let lead_in = (-REDUMPER_FIRST) as usize;
        // The lead-in's Qs: track 0, the TOC in place of an address.
        let mut toc = [0u8; 96];
        toc[12..24].copy_from_slice(&made_q(&track, 0));
        toc[13] = 0;
        let crc = q_crc(&toc[12..24]);
        toc[22..24].copy_from_slice(&crc.to_be_bytes());
        let toc = super::super::interleave_subchannel(&toc);
        let mut raw: Vec<u8> = toc.iter().copied().cycle().take(lead_in * 96).collect();
        for lba in 0..count {
            raw.extend(super::super::interleave_subchannel(&linear_sub(
                &track,
                lba,
                lba == 3,
            )));
        }
        raw.extend(vec![0u8; 100 * 96]);
        fs::write(dir.join("small.subcode"), &raw).unwrap();
        // The vote over the file's entries lands no sample on the disc.
        let backing = Backing::open(&dir.join("small.subcode"), FileFormat::Binary).unwrap();
        assert_eq!(SubFile::vote(&backing), None);
        let image = CdImage::open(&dir.join("small.cue")).unwrap();
        let mut sub = [0u8; 96];
        for lba in 0..count {
            image.read_subchannel(lba, &mut sub).unwrap();
            assert_eq!(sub, linear_sub(&track, lba, lba == 3), "sector {}", lba);
        }
        let notes = image.notes().join("\n");
        assert!(notes.contains("sectors -45150 to 139"), "{}", notes);
    }

    /// A disc of two sessions, its second session's tracks after the gap
    /// between them (`alcohol_sessions`). A subchannel file with an entry
    /// for every sector, the gap's among them, as redumper writes one,
    /// gives each track its own. One that leaves the gap out puts the
    /// second session's sectors elsewhere, and is refused.
    #[test]
    fn a_disc_of_two_sessions_with_a_subchannel_file() {
        use crate::cdrom::mds;
        let dir = scratch("sessions_subcode");
        let data: Vec<u8> = (0..30)
            .flat_map(|lba| mdf_sector(lba, true, None))
            .collect();
        fs::write(dir.join("two.mdf"), data).unwrap();
        let first = [(0xAA, 0, 1, 0, 0, 150, 20)];
        // Track 2 runs past where the file of `gapless` puts it, so its
        // sectors there have entries of other sectors.
        let second = [(0xAA, 0, 2, 11400, 20 * 2352, 0, 11500)];
        fs::write(
            dir.join("two.mds"),
            mds::build(&[&first, &second], "*.mdf", &[]),
        )
        .unwrap();
        let plain = CdImage::open(&dir.join("two.mds")).unwrap();
        let tracks: Vec<(u8, u32, u32, u32)> = plain
            .tracks()
            .iter()
            .map(|t| (t.session, t.pregap_start, t.start, t.end))
            .collect();
        assert_eq!(tracks, [(1, 0, 0, 20), (2, 11400, 11400, 22900)]);
        let entry = |lba: u32| match plain.track_at(lba) {
            Some(_) => side_sub(&plain, lba, lba == 11405),
            // The gap between the sessions isn't read: zeros.
            None => [0u8; 96],
        };
        let whole: Vec<u8> = (0..plain.leadout()).flat_map(entry).collect();
        fs::write(dir.join("two.sub"), &whole).unwrap();
        let image = CdImage::open(&dir.join("two.mds")).unwrap();
        let mut sub = [0u8; 96];
        for lba in (0..20).chain(11400..11410).chain(22890..22900) {
            image.read_subchannel(lba, &mut sub).unwrap();
            assert_eq!(sub, entry(lba), "sector {}", lba);
        }

        let gapless: Vec<u8> = (0..20).chain(11400..22900).flat_map(entry).collect();
        fs::write(dir.join("two.sub"), &gapless).unwrap();
        let image = CdImage::open(&dir.join("two.mds")).unwrap();
        image.read_subchannel(11405, &mut sub).unwrap();
        assert_eq!(sub[12..24], made_q(&plain.tracks()[1], 11405));
        let notes = image.notes().join("\n");
        assert!(
            notes.contains("isn't read") && notes.contains("track 2 elsewhere"),
            "{}",
            notes
        );
        assert_eq!(track_files(&dir.join("two.mds")).len(), 1);
    }

    /// An Alcohol image that keeps subchannel in its data file reads its
    /// own; a side file gives only the sectors it keeps none of.
    #[test]
    fn alcohol_subchannel_and_a_side_file() {
        use crate::cdrom::mds;
        let dir = scratch("alcohol_both");
        // Track 1, data with subchannel whose Qs are the layout's with R
        // zero; track 2, audio without, its pregap of 10 stored after
        // track 1.
        let made = Track::stored(
            1,
            TrackMode::Mode1_2352,
            0,
            0,
            20,
            Span::new(0, 20, 0, 0, 2448),
        );
        let mut data = Vec::new();
        for lba in 0..20 {
            data.extend(mdf_sector(lba, true, Some(made_q(&made, lba))));
        }
        for lba in 20..50 {
            data.extend(mdf_sector(lba, false, None));
        }
        fs::write(dir.join("disc.mdf"), &data).unwrap();
        let tracks = [
            (0xAA, 8, 1, 0, 0, 150, 20),
            (0xA9, 0, 2, 30, 20 * 2448 + 10 * 2352, 10, 20),
        ];
        fs::write(dir.join("disc.mds"), mds::build(&[&tracks], "*.mdf", &[])).unwrap();
        let plain = CdImage::open(&dir.join("disc.mds")).unwrap();
        assert_eq!(
            layout(&plain),
            [
                (1, TrackMode::Mode1_2352, 1, 4, 0, 0, 20),
                (2, TrackMode::Audio, 1, 0, 20, 30, 50)
            ]
        );
        fs::write(dir.join("disc.subcode"), side_file(&plain, &[5, 40], true)).unwrap();
        let image = CdImage::open(&dir.join("disc.mds")).unwrap();
        let mut sub = [0u8; 96];
        // Every sector takes all of P to W from one place: track 1's from
        // the .mdf (its P and R-W zero, its Q the image's), track 2's
        // pregap, stored after track 1, and the track itself from the file.
        for lba in 0..50 {
            image.read_subchannel(lba, &mut sub).unwrap();
            let want = match lba < 20 {
                true => {
                    let mut own = [0u8; 96];
                    own[12..24].copy_from_slice(&made_q(&made, lba));
                    own
                }
                false => side_sub(&plain, lba, lba == 40),
            };
            assert_eq!(sub, want, "sector {}", lba);
        }
        let notes = image.notes().join("\n");
        assert!(
            notes.contains("its own for 20 of its 50 sectors"),
            "{}",
            notes
        );

        // With subchannel in every track the file beside it isn't read.
        let mut data = Vec::new();
        for lba in 0..50 {
            data.extend(mdf_sector(lba, lba < 20, Some(made_q(&made, lba))));
        }
        fs::write(dir.join("disc.mdf"), &data).unwrap();
        let tracks = [
            (0xAA, 8, 1, 0, 0, 150, 20),
            (0xA9, 8, 2, 30, 30 * 2448, 10, 20),
        ];
        fs::write(dir.join("disc.mds"), mds::build(&[&tracks], "*.mdf", &[])).unwrap();
        let image = CdImage::open(&dir.join("disc.mds")).unwrap();
        image.read_subchannel(40, &mut sub).unwrap();
        assert_eq!(sub[12..24], made_q(&made, 40));
        assert_eq!(sub[24], 0);
        let notes = image.notes().join("\n");
        assert!(
            notes.contains("keeps the subchannel of every sector"),
            "{}",
            notes
        );
        // A save state records the files the image reads, so not the side
        // file.
        let files = track_files(&dir.join("disc.mds"));
        assert_eq!(files.len(), 1, "{:?}", files);
    }

    /// `mirage_disc_get_dpm_data_for_sector`'s angle of sector `lba`, in
    /// turns from the data's start sector: the angles of the entries
    /// either side of it, interpolated.
    fn libmirage_angle(dpm: &crate::cdrom::dpm::Dpm, lba: u32) -> f64 {
        let relative = lba - dpm.start;
        let bottom = (relative / dpm.resolution) as usize;
        let at = |i: usize| {
            if i == 0 {
                0.0
            } else {
                dpm.angles[i - 1] as f64
            }
        };
        let density = match bottom {
            b if b == dpm.angles.len() => at(b) - at(b - 1),
            b => at(b + 1) - at(b),
        } / 256.0
            / dpm.resolution as f64;
        at(bottom) / 256.0 + (relative - bottom as u32 * dpm.resolution) as f64 * density
    }

    /// The drive's timing model places an Alcohol image's sectors by its
    /// DPM data as it places a BlindWrite image's by the same data, and
    /// the angles between entries are libMirage's.
    #[test]
    fn mds_and_b6t_dpm_place_sectors_alike() {
        use crate::cdrom::{b6t, dpm::Dpm, mds, timing::Geometry};
        let dir = scratch("dpm_formats");
        fs::write(dir.join("disc.mdf"), vec![0u8; 400 * 2352]).unwrap();
        fs::write(dir.join("disc.b6i"), vec![0u8; 550 * 2352]).unwrap();
        // Uneven steps, as a pressing whose sectors a protection checks.
        let dpm = Dpm {
            start: 40,
            resolution: 25,
            angles: vec![600, 1150, 1800, 2300, 3000, 3500, 4200, 4900],
        };
        let words: Vec<u32> = [dpm.start, dpm.resolution, dpm.angles.len() as u32]
            .into_iter()
            .chain(dpm.angles.iter().copied())
            .collect();
        let tracks = [(0xAA, 0, 1, 0, 0, 150, 400)];
        fs::write(
            dir.join("disc.mds"),
            mds::build(&[&tracks], "*.mdf", &[(1, &words)]),
        )
        .unwrap();
        let blocks = [("disc.b6i", 0, -150, 550, 2352)];
        let tracks = [(2, 4, 1, -150, 150, 550)];
        fs::write(
            dir.join("disc.b6t"),
            b6t::build(None, &blocks, &[&tracks], Some(&dpm)),
        )
        .unwrap();
        let alcohol = CdImage::open(&dir.join("disc.mds")).unwrap();
        let blindwrite = CdImage::open(&dir.join("disc.b6t")).unwrap();
        assert_eq!(alcohol.dpm(), Some(&dpm));
        assert_eq!(alcohol.dpm(), blindwrite.dpm());

        let (a, b) = (
            Geometry::new(alcohol.dpm()),
            Geometry::new(blindwrite.dpm()),
        );
        let plain = Geometry::new(None);
        let end = dpm.start + dpm.resolution * dpm.angles.len() as u32;
        for lba in 0..400 {
            assert_eq!(a.turns(lba as i64), b.turns(lba as i64), "sector {}", lba);
            if (dpm.start..=end).contains(&lba) {
                let turns = a.turns(lba as i64) - a.turns(dpm.start as i64);
                let mirage = libmirage_angle(&dpm, lba);
                assert!(
                    (turns - mirage).abs() < 1e-9,
                    "sector {}: {} {}",
                    lba,
                    turns,
                    mirage
                );
            }
        }
        // The data moves the sectors from where the uniform spiral has
        // them.
        assert!((a.turns(100) - plain.turns(100)).abs() > 0.5);
    }

    /// A track file of `size` bytes, each one's value made from its
    /// position.
    fn patterned(name: &str, size: usize) -> (PathBuf, Vec<u8>) {
        let bytes: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
        let path = scratch(name).join("track.bin");
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    }

    #[test]
    fn file_reader_reads_the_bytes_of_the_file() {
        let (path, bytes) = patterned("reader", 300_000);
        let offset = 44u64;
        let data = &bytes[offset as usize..];
        let len = data.len() as u64;
        let mut reader = FileReader::new(File::open(&path).unwrap());
        let block = READ_AHEAD as usize;
        // Pieces a program reads: 1 KB after 1 KB, sectors, pieces across
        // a block's end, backwards, larger than a block, at the end.
        let pieces = [
            (0, 1024),
            (1024, 1024),
            (2048, 2048),
            (block - 20, 40),
            (block - 20, 2352),
            (3 * block + 100, 2352),
            (100, 10),
            (0, block + 5000),
            (len as usize - 10, 10),
            (len as usize - 3000, 3000),
            (2 * block, block),
        ];
        for (at, size) in pieces {
            let mut buf = vec![0xEE; size];
            reader.read_at(offset, len, at as u64, &mut buf).unwrap();
            assert_eq!(buf, data[at..at + size], "{size} bytes at {at}");
        }
        // The second KB of a sector comes from the block read for the
        // first.
        reader.read_at(offset, len, 0, &mut [0; 1024]).unwrap();
        assert!(reader.holds(1024, 2048));
    }

    #[test]
    fn file_reader_reads_a_file_shorter_than_its_data() {
        // A WAVE file whose header gives more data than the file has: the
        // bytes there read, the block keeps them up to the file's end,
        // and a piece past the end fails as a read of the file does.
        let (path, bytes) = patterned("reader_short", 70_000);
        let len = 100_000;
        let mut reader = FileReader::new(File::open(&path).unwrap());
        let mut buf = vec![0; 2352];
        reader.read_at(0, len, 66_000, &mut buf).unwrap();
        assert_eq!(buf, bytes[66_000..68_352]);
        assert!(reader.holds(READ_AHEAD, 70_000));
        assert!(!reader.holds(READ_AHEAD, 70_001));
        assert!(reader.read_at(0, len, 69_000, &mut buf).is_err());
    }
}
