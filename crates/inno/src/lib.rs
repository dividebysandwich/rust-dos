//! Read selected Inno Setup 5.5.x and 5.6.x Unicode GOG layouts.
//!
//! This is a Rust port of fDisBull's native_inno reader, with structural
//! checks for 5.5.0, 5.5.6, 5.5.7 and 5.6.0 to 5.6.2. It does not run
//! the installer or interpret its Pascal script. The innoextract project
//! by Daniel Scharrer was consulted as a format reference; its code is not
//! included here.
//! TiGa, the original reader's rights holder, authorized this port under
//! GPL-2.0-or-later on December 4, 2026. No CHimpREC code is included.

#![forbid(unsafe_code)]

use crc32fast::hash as crc32;
use flate2::read::ZlibDecoder;
use lzma_rust2::{Lzma2Reader, LzmaReader};
use md5::{Digest as _, Md5};
use sha1::Sha1;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Cursor as IoCursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8] = b"rDlPtS";
const BLOCK_MAGIC: &[u8] = b"zlb\x1a";
const MAX_SOURCE: u64 = 3_000_000_000;
const MAX_HEADER: usize = 25_000_000;
const MAX_OUTPUT: u64 = 2_000_000_000;
const MAX_TOTAL_OUTPUT: u64 = 8_000_000_000;
const MAX_DATA_CHUNK: u64 = 768_000_000;
const MAX_ENTRIES: usize = 50_000;
const MAX_STRING: usize = 2_000_000;
const MAX_DICTIONARY: u64 = 64 << 20;

/// A malformed installer, an unsupported layout, or an I/O failure.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid(String),
    Unsupported(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Invalid(s) | Error::Unsupported(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(message.into()))
}

fn require(condition: bool, message: &str) -> Result<()> {
    if condition { Ok(()) } else { invalid(message) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Version {
    V550,
    V556,
    V557,
    V557Upper,
    V560,
    V561,
    V562,
}

impl Version {
    fn from_header(bytes: &[u8]) -> Result<Self> {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let name = std::str::from_utf8(&bytes[..end])
            .map_err(|_| Error::Invalid("invalid Inno version string".into()))?;
        let version = match name {
            "Inno Setup Setup Data (5.5.0) (u)" => Self::V550,
            "Inno Setup Setup Data (5.5.6) (u)" => Self::V556,
            "Inno Setup Setup Data (5.5.7) (u)" => Self::V557,
            "Inno Setup Setup Data (5.5.7) (U)" => Self::V557Upper,
            "Inno Setup Setup Data (5.6.0) (u)" => Self::V560,
            "Inno Setup Setup Data (5.6.1) (u)" => Self::V561,
            "Inno Setup Setup Data (5.6.2) (u)" => Self::V562,
            _ => return Err(Error::Unsupported("unsupported Inno profile".into())),
        };
        require(
            bytes[end..].iter().all(|&b| b == 0),
            "invalid version padding",
        )?;
        Ok(version)
    }

    /// The name stored in the installer, retained in listings.
    pub fn profile(self) -> &'static str {
        match self {
            Self::V550 => "Inno Setup Setup Data (5.5.0) (u)",
            Self::V556 => "Inno Setup Setup Data (5.5.6) (u)",
            Self::V557 => "Inno Setup Setup Data (5.5.7) (u)",
            Self::V557Upper => "Inno Setup Setup Data (5.5.7) (U)",
            Self::V560 => "Inno Setup Setup Data (5.6.0) (u)",
            Self::V561 => "Inno Setup Setup Data (5.6.1) (u)",
            Self::V562 => "Inno Setup Setup Data (5.6.2) (u)",
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(size)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| Error::Invalid("truncated Inno header".into()))?;
        let part = &self.bytes[self.at..end];
        self.at = end;
        Ok(part)
    }

    fn skip(&mut self, size: usize) -> Result<()> {
        self.take(size).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn string(&mut self, decode: bool) -> Result<String> {
        let size = self.u32()? as usize;
        require(size <= MAX_STRING, "Inno string exceeds limit")?;
        let raw = self.take(size)?;
        if !decode {
            return Ok(String::new());
        }
        require(size.is_multiple_of(2), "odd UTF-16LE string length")?;
        let chars = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
        String::from_utf16(&chars.collect::<Vec<_>>())
            .map_err(|_| Error::Invalid("invalid UTF-16LE string".into()))
    }
}

fn read_at(file: &mut File, offset: u64, size: usize, total: u64) -> Result<Vec<u8>> {
    require(
        offset <= total && size as u64 <= total - offset,
        "Inno read outside installer",
    )?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; size];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Clone, Copy, Debug)]
struct Loader {
    header: u64,
    data: u64,
    exe: u64,
}

fn loader(file: &mut File, size: u64) -> Result<Loader> {
    require(
        (100_000..=MAX_SOURCE).contains(&size),
        "installer size outside limit",
    )?;
    let sample = read_at(file, 0, (size.min(4_000_000)) as usize, size)?;
    for (offset, window) in sample.windows(MAGIC.len()).enumerate() {
        if window != MAGIC || offset + 44 > sample.len() {
            continue;
        }
        let mut fields = Cursor::new(&sample[offset + 12..offset + 44]);
        let revision = fields.u32()?;
        let _special = fields.u32()?;
        let exe = fields.u32()? as u64;
        let _exe_size = fields.u32()?;
        let _exe_checksum = fields.u32()?;
        let header = fields.u32()? as u64;
        let data = fields.u32()? as u64;
        let checksum = fields.u32()?;
        if revision == 1
            && crc32(&sample[offset..offset + 40]) == checksum
            && 0 < data
            && data < header
            && header < exe
            && exe <= size
        {
            return Ok(Loader { header, data, exe });
        }
    }
    invalid("valid Inno loader offset table not found")
}

fn lzma1(bytes: &[u8]) -> Result<Vec<u8>> {
    require(bytes.len() > 5, "short LZMA1 header")?;
    let dict = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
    require(
        (dict as u64) <= MAX_DICTIONARY,
        "LZMA1 dictionary exceeds limit",
    )?;
    let reader =
        LzmaReader::new_with_props(IoCursor::new(&bytes[5..]), u64::MAX, bytes[0], dict, None)
            .map_err(|e| Error::Invalid(format!("invalid LZMA1 header: {e}")))?;
    let mut bounded = reader.take(MAX_HEADER as u64 + 1);
    let mut output = Vec::new();
    bounded
        .read_to_end(&mut output)
        .map_err(|e| Error::Invalid(format!("invalid LZMA1 block: {e}")))?;
    require(output.len() <= MAX_HEADER, "Inno header expands past limit")?;
    let (input, unused) = bounded.into_inner().into_parts();
    require(
        input.position() as usize == bytes.len() - 5 && unused.is_empty(),
        "trailing LZMA1 header bytes",
    )?;
    Ok(output)
}

fn read_block(file: &mut File, offset: u64, size: u64) -> Result<(Vec<u8>, u64)> {
    let header = read_at(file, offset, 9, size)?;
    require(
        crc32(&header[4..]) == u32::from_le_bytes(header[..4].try_into().unwrap()),
        "Inno block header CRC mismatch",
    )?;
    let mut cursor = Cursor::new(&header[4..]);
    let stored = cursor.u32()? as usize;
    let compressed = cursor.u8()?;
    require(
        (1..=MAX_HEADER).contains(&stored) && compressed <= 1,
        "invalid Inno block framing",
    )?;
    let mut remaining = stored;
    let mut at = offset + 9;
    let mut content = Vec::with_capacity(stored);
    while remaining > 0 {
        require(remaining >= 5, "truncated Inno inner chunk")?;
        let wanted = read_at(file, at, 4, size)?;
        at += 4;
        let count = (remaining - 4).min(4096);
        let chunk = read_at(file, at, count, size)?;
        at += count as u64;
        require(
            crc32(&chunk) == u32::from_le_bytes(wanted.try_into().unwrap()),
            "Inno inner chunk CRC mismatch",
        )?;
        content.extend_from_slice(&chunk);
        remaining -= count + 4;
    }
    let output = if compressed == 1 {
        lzma1(&content)?
    } else {
        content
    };
    Ok((output, at))
}

#[derive(Clone, Debug)]
struct FileRecord {
    source: String,
    destination: String,
    before: String,
    after: String,
    location: usize,
    kind: u8,
}

/// Parse only the part of the primary header needed to recover file data.
/// The setup mutex arrived in 5.5.6 and two environment strings in
/// 5.6.1. Three flag lengths are tried; file and payload tables must
/// agree before a layout is accepted.
fn primary(raw: &[u8], version: Version, flag_bytes: usize) -> Result<(usize, Vec<FileRecord>)> {
    let mut cursor = Cursor::new(raw);
    let strings = match version {
        Version::V550 => 31,
        Version::V556 | Version::V557 | Version::V557Upper | Version::V560 => 32,
        Version::V561 | Version::V562 => 34,
    };
    for _ in 0..strings {
        cursor.string(false)?;
    }
    let mut counts = [0usize; 16];
    for count in &mut counts {
        *count = cursor.u32()? as usize;
        require(*count <= MAX_ENTRIES, "Inno table count exceeds limit")?;
    }
    // 5.5.0 has an image background colour but no alpha enum. The
    // colour was removed and the alpha enum added in 5.5.7.
    let colour_and_alpha = if matches!(version, Version::V550 | Version::V556) {
        12
    } else {
        9
    };
    cursor.skip(20 + colour_and_alpha + 20 + 8 + 8 + 4 + 5)?;
    require(cursor.u8()? == 4, "unsupported Inno data compression")?;
    cursor.skip(4 + 8 + flag_bytes)?;
    for _ in 0..counts[0] {
        for _ in 0..10 {
            cursor.string(false)?;
        }
        cursor.skip(4 + 4 * 4 + 1)?;
    }
    for _ in 0..counts[1] {
        cursor.string(false)?;
        cursor.string(false)?;
        cursor.skip(4)?;
    }
    for _ in 0..counts[2] {
        cursor.string(false)?;
    }
    for _ in 0..counts[3] {
        for _ in 0..4 {
            cursor.string(false)?;
        }
        cursor.skip(20 + 1 + 1 + 8)?;
    }
    for _ in 0..counts[4] {
        for _ in 0..5 {
            cursor.string(false)?;
        }
        cursor.skip(8 + 4 + 1 + 20 + 1 + 8)?;
    }
    for _ in 0..counts[5] {
        for _ in 0..6 {
            cursor.string(false)?;
        }
        cursor.skip(4 + 1 + 20 + 1)?;
    }
    for _ in 0..counts[6] {
        for _ in 0..7 {
            cursor.string(false)?;
        }
        cursor.skip(4 + 20 + 2 + 1)?;
    }
    let mut files = Vec::with_capacity(counts[7]);
    for _ in 0..counts[7] {
        let mut fields = Vec::with_capacity(10);
        for _ in 0..10 {
            fields.push(cursor.string(true)?);
        }
        cursor.skip(20)?;
        let location = cursor.u32()? as usize;
        cursor.skip(4 + 8 + 2 + 4)?;
        let kind = cursor.u8()?;
        require(kind <= 1, "unknown Inno file kind")?;
        files.push(FileRecord {
            source: fields[0].clone(),
            destination: fields[1].clone(),
            after: fields[8].clone(),
            before: fields[9].clone(),
            location,
            kind,
        });
    }
    require(
        counts[7] > 0 && counts[8] > 0,
        "empty Inno file or data table",
    )?;
    Ok((counts[8], files))
}

#[derive(Clone, Debug)]
struct Location {
    offset: u64,
    size: u64,
    chunk_size: u64,
    sha1: [u8; 20],
    flags: u16,
}

fn data_table(raw: &[u8], count: usize) -> Result<Vec<Location>> {
    require(
        count.checked_mul(74) == Some(raw.len()),
        "unexpected Inno data table size",
    )?;
    let mut cursor = Cursor::new(raw);
    let mut locations = Vec::with_capacity(count);
    for _ in 0..count {
        let first_slice = cursor.u32()?;
        let last_slice = cursor.u32()?;
        let offset = cursor.u32()? as u64;
        let file_offset = cursor.u64()?;
        let size = cursor.u64()?;
        let chunk_size = cursor.u64()?;
        let sha1 = cursor.take(20)?.try_into().unwrap();
        cursor.skip(8 + 4 + 4)?;
        let flags = cursor.u16()?;
        require(
            first_slice == 0 && last_slice == 0 && file_offset == 0,
            "external slices or solid offsets are unsupported",
        )?;
        require(
            size <= MAX_DATA_CHUNK && chunk_size <= MAX_DATA_CHUNK,
            "Inno data chunk exceeds memory limit",
        )?;
        require(flags & 0x40 == 0, "encrypted Inno data is unsupported")?;
        locations.push(Location {
            offset,
            size,
            chunk_size,
            sha1,
            flags,
        });
    }
    Ok(locations)
}

fn pascal_call(expr: &str, name: &str) -> Result<Option<Vec<String>>> {
    let trimmed = expr.trim().trim_end_matches(';').trim();
    let Some((function, tail)) = trimmed.split_once('(') else {
        return Ok(None);
    };
    if function.trim() != name && function.trim() != format!("{name}_dependency") {
        return Ok(None);
    }
    require(tail.ends_with(')'), "invalid GOG Pascal call")?;
    let inner = &tail[..tail.len() - 1];
    let mut chars = inner.chars().peekable();
    let mut args = Vec::new();
    while chars.peek().is_some() {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut arg = String::new();
        if chars.peek() == Some(&'\'') {
            chars.next();
            loop {
                let Some(ch) = chars.next() else {
                    return invalid("unterminated Pascal string");
                };
                if ch == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                        arg.push('\'');
                    } else {
                        break;
                    }
                } else {
                    arg.push(ch);
                }
            }
        } else {
            while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                arg.push(chars.next().unwrap());
            }
            require(!arg.is_empty(), "unsupported Pascal argument")?;
        }
        args.push(arg);
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_some() {
            require(chars.next() == Some(','), "invalid Pascal separator")?;
        }
    }
    Ok(Some(args))
}

fn safe_path(name: &str) -> Result<String> {
    let normalized = name.replace('\\', "/");
    let normalized = normalized.trim();
    require(
        !normalized.is_empty() && !normalized.starts_with('/'),
        "absolute or empty Inno path",
    )?;
    let parts: Vec<_> = normalized.split('/').collect();
    require(
        parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && !part.starts_with('{')
                && !part.contains(':')
                && !part.chars().any(|c| r#"<>"|?*"#.contains(c))
                && !part.ends_with('.')
                && !part.ends_with(' ')
                && !windows_device(part)
                && !part.chars().any(|c| c.is_control())
        }),
        "unsafe or unresolved Inno path",
    )?;
    Ok(parts.join("/"))
}

fn windows_device(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|port| {
            matches!(
                port,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    location: usize,
    expanded_size: u64,
}

/// A file an installer can reconstruct.
#[derive(Clone, Debug)]
pub struct Member {
    pub path: String,
    pub size: u64,
    pub parts: usize,
    galaxy: bool,
    md5: Option<[u8; 16]>,
    locations: Vec<Part>,
}

fn hex_md5(text: &str) -> Result<[u8; 16]> {
    require(text.len() == 32, "GOG MD5 must have 32 hex digits")?;
    let mut bytes = [0; 16];
    for (index, pair) in text.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let chars =
            std::str::from_utf8(pair).map_err(|_| Error::Invalid("invalid GOG MD5".into()))?;
        bytes[index] =
            u8::from_str_radix(chars, 16).map_err(|_| Error::Invalid("invalid GOG MD5".into()))?;
    }
    Ok(bytes)
}

fn inventory(files: &[FileRecord], locations: &[Location]) -> Result<Vec<Member>> {
    let mut members = Vec::new();
    let mut pending: Option<(Member, usize)> = None;
    for row in files {
        // This auxiliary uninstaller row has no payload data.
        if row.kind == 1 {
            require(
                row.source.is_empty()
                    && row.destination.is_empty()
                    && row.before.trim().is_empty()
                    && row.after.trim().is_empty()
                    && row.location == u32::MAX as usize,
                "unsupported Inno auxiliary file row",
            )?;
            continue;
        }
        require(
            row.location < locations.len(),
            "file location outside Inno data table",
        )?;
        require(!row.destination.is_empty(), "empty Inno payload destination")?;
        let before = pascal_call(&row.before, "before_install")?;
        let after = pascal_call(&row.after, "after_install")?;
        require(
            (row.before.trim().is_empty() || before.is_some())
                && (row.after.trim().is_empty() || after.is_some()),
            "unsupported Inno file script",
        )?;
        if let Some(args) = before.as_ref() {
            require(
                pending.is_none() && args.len() >= 3,
                "invalid GOG multipart start",
            )?;
            let count: usize = args[2]
                .parse()
                .map_err(|_| Error::Invalid("invalid GOG multipart count".into()))?;
            require(
                (1..=10_000).contains(&count),
                "GOG multipart count outside limit",
            )?;
            pending = Some((
                Member {
                    path: safe_path(&format!("app/{}", args[1]))?,
                    size: 0,
                    parts: 0,
                    galaxy: true,
                    md5: Some(hex_md5(&args[0])?),
                    locations: Vec::new(),
                },
                count,
            ));
        }
        if let Some(args) = after.as_ref() {
            let (member, remaining) = pending
                .as_mut()
                .ok_or_else(|| Error::Invalid("orphan GOG payload part".into()))?;
            require(args.len() >= 3, "invalid GOG after call")?;
            let compressed: u64 = args[1]
                .parse()
                .map_err(|_| Error::Invalid("invalid GOG compressed size".into()))?;
            let expanded: u64 = args[2]
                .parse()
                .map_err(|_| Error::Invalid("invalid GOG expanded size".into()))?;
            require(
                compressed == locations[row.location].size && expanded <= MAX_DATA_CHUNK,
                "GOG part size does not match Inno metadata",
            )?;
            member.size = member
                .size
                .checked_add(expanded)
                .filter(|&size| size <= MAX_OUTPUT)
                .ok_or_else(|| Error::Invalid("GOG output exceeds limit".into()))?;
            member.locations.push(Part {
                location: row.location,
                expanded_size: expanded,
            });
            member.parts += 1;
            *remaining -= 1;
            if *remaining == 0 {
                members.push(pending.take().unwrap().0);
            }
            continue;
        }
        require(
            pending.is_none() && before.is_none(),
            "interrupted GOG multipart file",
        )?;
        let name = row.destination.replace('\\', "/");
        let (prefix, rest) = name
            .split_once('/')
            .ok_or_else(|| Error::Unsupported("unsupported Inno file destination".into()))?;
        require(
            ["{app}", "{tmp}", "{commonappdata}", "{sys}"]
                .iter()
                .any(|valid| prefix.eq_ignore_ascii_case(valid)),
            "unsupported Inno file destination",
        )?;
        members.push(Member {
            path: safe_path(&format!(
                "{}/{}",
                prefix[1..prefix.len() - 1].to_lowercase(),
                rest
            ))?,
            size: locations[row.location].size,
            parts: 1,
            galaxy: false,
            md5: None,
            locations: vec![Part {
                location: row.location,
                expanded_size: locations[row.location].size,
            }],
        });
    }
    require(
        pending.is_none() && !members.is_empty(),
        "no supported Inno files",
    )?;
    let mut names = HashMap::<String, usize>::new();
    let mut unique = Vec::with_capacity(members.len());
    let mut total = 0u64;
    for member in members {
        let folded = member.path.to_lowercase();
        if let Some(&index) = names.get(&folded) {
            let earlier: &Member = &unique[index];
            require(
                earlier.size == member.size
                    && earlier.galaxy == member.galaxy
                    && earlier.md5 == member.md5
                    && earlier.locations == member.locations,
                "colliding Inno output paths",
            )?;
            continue;
        }
        total = total
            .checked_add(member.size)
            .ok_or_else(|| Error::Invalid("total Inno output size overflow".into()))?;
        require(total <= MAX_TOTAL_OUTPUT, "total Inno output exceeds limit")?;
        names.insert(folded, unique.len());
        unique.push(member);
    }
    for member in &unique {
        let mut ancestor = String::new();
        let parts: Vec<_> = member.path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            if !ancestor.is_empty() {
                ancestor.push('/');
            }
            ancestor.push_str(part);
            require(
                !names.contains_key(&ancestor.to_lowercase()),
                "Inno file and directory paths collide",
            )?;
        }
    }
    Ok(unique)
}

/// An opened, structurally checked Inno Setup installer.
///
/// The inventory includes payload rows without evaluating installer
/// selection fields such as Components, Tasks, Languages, or Check.
pub struct Installer {
    path: PathBuf,
    source_size: u64,
    loader: Loader,
    version: Version,
    locations: Vec<Location>,
    members: Vec<Member>,
}

impl Installer {
    /// True when the bootstrap search window contains the Inno marker.
    pub fn has_loader_marker(path: &Path) -> Result<bool> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len().min(4_000_000) as usize;
        let mut bytes = vec![0; size];
        file.read_exact(&mut bytes)?;
        Ok(bytes.windows(MAGIC.len()).any(|window| window == MAGIC))
    }

    pub fn open_path(path: &Path) -> Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        require(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "installer must be an ordinary file",
        )?;
        let source_size = metadata.len();
        let mut file = File::open(path)?;
        let loader = loader(&mut file, source_size)?;
        let version_bytes = read_at(&mut file, loader.header, 64, source_size)?;
        let version = Version::from_header(&version_bytes)?;
        let (primary_raw, next) = read_block(&mut file, loader.header + 64, source_size)?;
        let (data_raw, end) = read_block(&mut file, next, source_size)?;
        require(
            end == loader.exe,
            "Inno header blocks do not meet loader offset",
        )?;
        let mut candidate = None;
        let mut failure: Option<(u8, Error)> = None;
        for flag_bytes in [6, 7, 5] {
            let parsed = match primary(&primary_raw, version, flag_bytes) {
                Ok(value) => value,
                Err(error) => {
                    if failure.is_none() {
                        failure = Some((0, error));
                    }
                    continue;
                }
            };
            let locations = match data_table(&data_raw, parsed.0) {
                Ok(value) => value,
                Err(error) => {
                    if failure.as_ref().is_none_or(|(stage, _)| *stage < 1) {
                        failure = Some((1, error));
                    }
                    continue;
                }
            };
            match inventory(&parsed.1, &locations) {
                Ok(members) => {
                    require(candidate.is_none(), "ambiguous Inno header layout")?;
                    candidate = Some((locations, members));
                }
                Err(error) => {
                    if failure.as_ref().is_none_or(|(stage, _)| *stage < 2) {
                        failure = Some((2, error));
                    }
                }
            }
        }
        let (locations, members) = candidate.ok_or_else(|| {
            failure.map(|(_, error)| error).unwrap_or_else(|| {
                Error::Unsupported("unsupported Inno header layout".into())
            })
        })?;
        Ok(Self {
            path: path.to_path_buf(),
            source_size,
            loader,
            version,
            locations,
            members,
        })
    }

    pub fn profile(&self) -> &'static str {
        self.version.profile()
    }

    pub fn members(&self) -> &[Member] {
        &self.members
    }

    fn read_location(&self, file: &mut File, index: usize) -> Result<Vec<u8>> {
        let loc = &self.locations[index];
        let start = self
            .loader
            .data
            .checked_add(loc.offset)
            .ok_or_else(|| Error::Invalid("Inno data offset overflow".into()))?;
        require(
            read_at(file, start, 4, self.source_size)? == BLOCK_MAGIC,
            "invalid Inno data chunk marker",
        )?;
        let at = start + 4;
        require(
            at <= self.source_size && loc.chunk_size <= self.source_size - at,
            "Inno data chunk outside installer",
        )?;
        let payload = read_at(file, at, loc.chunk_size as usize, self.source_size)?;
        let mut bytes = if loc.flags & 0x80 != 0 {
            require(!payload.is_empty(), "short LZMA2 chunk")?;
            let prop = payload[0];
            require(prop <= 40, "invalid LZMA2 dictionary property")?;
            let dictionary = if prop == 40 {
                u32::MAX as u64
            } else {
                (2 + (prop & 1) as u64) << ((prop / 2) as u32 + 11)
            };
            require(
                dictionary <= MAX_DICTIONARY,
                "LZMA2 dictionary exceeds limit",
            )?;
            let decoder = Lzma2Reader::new(IoCursor::new(&payload[1..]), dictionary as u32, None);
            let mut bounded = decoder.take(loc.size + 1);
            let mut expanded = Vec::new();
            bounded
                .read_to_end(&mut expanded)
                .map_err(|e| Error::Invalid(format!("invalid LZMA2 chunk: {e}")))?;
            let input = bounded.into_inner().into_inner();
            require(
                input.position() as usize == payload.len() - 1,
                "trailing LZMA2 chunk bytes",
            )?;
            expanded
        } else {
            payload
        };
        require(bytes.len() as u64 == loc.size, "Inno data size mismatch")?;
        if loc.flags & 0x10 != 0 {
            undo_call_filter(&mut bytes);
        }
        use sha1::Digest as _;
        require(
            Sha1::digest(&bytes).as_slice() == loc.sha1,
            "Inno data SHA1 mismatch",
        )?;
        Ok(bytes)
    }

    /// Write one member by index, verifying Inno SHA1 and any GOG MD5.
    pub fn copy_entry(&self, index: usize, out: &mut dyn Write) -> Result<u64> {
        let member = self
            .members
            .get(index)
            .ok_or_else(|| Error::Invalid("Inno member index outside table".into()))?;
        let mut file = File::open(&self.path)?;
        require(
            file.metadata()?.len() == self.source_size,
            "installer size changed",
        )?;
        let mut md5 = Md5::new();
        let mut written = 0u64;
        for part in &member.locations {
            let raw = self.read_location(&mut file, part.location)?;
            let bytes = if member.galaxy {
                let decoder = ZlibDecoder::new(&raw[..]);
                let mut bounded = decoder.take(part.expanded_size + 1);
                let mut expanded = Vec::new();
                bounded
                    .read_to_end(&mut expanded)
                    .map_err(|e| Error::Invalid(format!("invalid GOG zlib part: {e}")))?;
                require(
                    bounded.into_inner().total_in() == raw.len() as u64,
                    "trailing GOG zlib bytes",
                )?;
                require(
                    expanded.len() as u64 == part.expanded_size,
                    "GOG part size mismatch",
                )?;
                expanded
            } else {
                raw
            };
            written += bytes.len() as u64;
            require(written <= MAX_OUTPUT, "Inno output exceeds limit")?;
            md5.update(&bytes);
            out.write_all(&bytes)?;
        }
        require(written == member.size, "Inno output size mismatch")?;
        if let Some(want) = member.md5 {
            require(md5.finalize().as_slice() == want, "GOG output MD5 mismatch")?;
        }
        require(
            file.metadata()?.len() == self.source_size,
            "installer size changed",
        )?;
        Ok(written)
    }
}

/// Reverse Inno 5.3.9+ normalization of x86 CALL/JMP near addresses.
fn undo_call_filter(bytes: &mut [u8]) {
    let mut at = 0;
    while at < bytes.len() {
        if (bytes[at] == 0xe8 || bytes[at] == 0xe9)
            && bytes.len() - at >= 5
            && 0x10000 - (at & 0xffff) >= 5
        {
            if bytes[at + 4] == 0 || bytes[at + 4] == 0xff {
                let original = u32::from_le_bytes([bytes[at + 1], bytes[at + 2], bytes[at + 3], 0]);
                let relative = original.wrapping_sub((at + 5) as u32) & 0xff_ffff;
                bytes[at + 1..at + 4].copy_from_slice(&relative.to_le_bytes()[..3]);
                if relative & 0x80_0000 != 0 {
                    bytes[at + 4] ^= 0xff;
                }
            }
            at += 5;
        } else {
            at += 1;
        }
    }
}

#[cfg(test)]
mod tests;
