//! Read selected Inno Setup 5.5.x and 5.6.x Unicode GOG layouts.
//!
//! This is a Rust port of fDisBull's native_inno reader, with structural
//! checks for 5.5.0, 5.5.6, 5.5.7 and 5.6.0 to 5.6.2. It reads payloads
//! embedded in the setup program or kept beside it in one-per-disk
//! `-N.bin` slices. It does not run the installer or execute its Pascal
//! script. The innoextract project by Daniel Scharrer was consulted as a
//! format reference; its code is not included here.
//! TiGa, the original reader's rights holder, authorized this port under
//! GPL-2.0-or-later on December 4, 2026. No CHimpREC code is included.

#![forbid(unsafe_code)]

use crc32fast::hash as crc32;
use flate2::read::ZlibDecoder;
use lzma_rust2::{Lzma2Reader, LzmaReader};
use md5::{Digest as _, Md5};
use sha1::{Digest as _, Sha1};
use sha2::Sha256;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Cursor as IoCursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8] = b"rDlPtS";
const BLOCK_MAGIC: &[u8] = b"zlb\x1a";
const SLICE_MAGIC: &[u8] = b"idska32\x1a";
/// A slice starts with its signature and then its own length as a u32.
const SLICE_HEADER: u64 = 12;
const MAX_SLICES: usize = 64;
const MAX_SOURCE: u64 = 3_000_000_000;
const MAX_HEADER: usize = 25_000_000;
const MAX_OUTPUT: u64 = 2_000_000_000;
const MAX_TOTAL_OUTPUT: u64 = 8_000_000_000;
const STREAM_BUFFER: usize = 64 * 1024;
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
        // A data offset of 0 says the payload is in `-N.bin` slices beside
        // the setup program instead of inside it.
        if revision == 1
            && crc32(&sample[offset..offset + 40]) == checksum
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

/// The primary header's fields that recovering file data needs.
struct Primary {
    data_count: usize,
    files: Vec<FileRecord>,
    slices_per_disk: u32,
}

/// Parse only the part of the primary header needed to recover file data.
/// The setup mutex arrived in 5.5.6 and two environment strings in
/// 5.6.1. Three flag lengths are tried; file and payload tables must
/// agree before a layout is accepted.
fn primary(raw: &[u8], version: Version, flag_bytes: usize) -> Result<Primary> {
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
    // Windows versions, colours, password hash and salt, extra disk space.
    cursor.skip(20 + colour_and_alpha + 20 + 8 + 8)?;
    let slices_per_disk = cursor.u32()?;
    cursor.skip(5)?;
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
    Ok(Primary {
        data_count: counts[8],
        files,
        slices_per_disk,
    })
}

#[derive(Clone, Debug)]
struct Location {
    first_slice: usize,
    last_slice: usize,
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
        let first_slice = cursor.u32()? as usize;
        let last_slice = cursor.u32()? as usize;
        let offset = cursor.u32()? as u64;
        let file_offset = cursor.u64()?;
        let size = cursor.u64()?;
        let chunk_size = cursor.u64()?;
        let sha1 = cursor.take(20)?.try_into().unwrap();
        cursor.skip(8 + 4 + 4)?;
        let flags = cursor.u16()?;
        require(
            first_slice <= last_slice && last_slice < MAX_SLICES,
            "invalid Inno slice range",
        )?;
        require(file_offset == 0, "solid Inno offsets are unsupported")?;
        require(
            size <= MAX_OUTPUT && chunk_size <= MAX_SOURCE,
            "Inno data chunk exceeds size limit",
        )?;
        require(flags & 0x40 == 0, "encrypted Inno data is unsupported")?;
        locations.push(Location {
            first_slice,
            last_slice,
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
    equivalent_locations: Vec<usize>,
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

// Fold keys without contextual casing or multi-character expansions.
// Sigma's forms share a key, while sharp s stays distinct from SS.
fn fold_path(path: &str) -> String {
    path.chars()
        .map(|character| {
            let mut uppercase = character.to_uppercase();
            let first = uppercase.next().unwrap();
            if uppercase.next().is_none() {
                first
            } else {
                character
            }
        })
        .collect()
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
                    equivalent_locations: Vec::new(),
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
                compressed == locations[row.location].size && expanded <= MAX_OUTPUT,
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
            equivalent_locations: Vec::new(),
        });
    }
    require(
        pending.is_none() && !members.is_empty(),
        "no supported Inno files",
    )?;
    let reserved: HashSet<String> = members
        .iter()
        .map(|member| fold_path(&member.path))
        .collect();
    let mut names = HashMap::<String, usize>::new();
    let mut direct_data = HashMap::<(String, u64, [u8; 20]), usize>::new();
    let mut unique = Vec::with_capacity(members.len());
    let mut total = 0u64;
    for mut member in members {
        let mut folded = fold_path(&member.path);
        let direct_key = (!member.galaxy).then(|| {
            (
                folded.clone(),
                member.size,
                locations[member.locations[0].location].sha1,
            )
        });
        if let Some(&index) = direct_key.as_ref().and_then(|key| direct_data.get(key)) {
            // Match the original destination even when an earlier row
            // was renamed as a variant. SHA1 is only an inventory hint;
            // extraction compares distinct locations by decoded SHA256.
            let earlier: &mut Member = &mut unique[index];
            let alternate = member.locations[0].location;
            if alternate != earlier.locations[0].location
                && !earlier.equivalent_locations.contains(&alternate)
            {
                earlier.equivalent_locations.push(alternate);
            }
            continue;
        }
        if let Some(&index) = names.get(&folded) {
            let earlier: &Member = &unique[index];
            if earlier.size == member.size
                && earlier.galaxy == member.galaxy
                && earlier.md5 == member.md5
                && earlier.locations == member.locations
            {
                continue;
            }
            // Temporary installer files and icons can retain both
            // variants without choosing between executable game data.
            let icon_variant = folded.starts_with("APP/")
                && folded.ends_with(".ICO")
                && earlier.galaxy
                && !member.galaxy;
            require(
                folded.starts_with("TMP/") || icon_variant,
                "colliding Inno output paths",
            )?;
            let suffix = format!(".inno-variant-{}", member.locations[0].location);
            let candidate = if icon_variant {
                let (stem, extension) = member.path.rsplit_once('.').unwrap();
                format!("{stem}{suffix}.{extension}")
            } else {
                format!("{}{}", member.path, suffix)
            };
            let key = fold_path(&candidate);
            require(
                !reserved.contains(&key) && !names.contains_key(&key),
                "Inno temporary variant path collides",
            )?;
            member.path = safe_path(&candidate)?;
            folded = key;
        }
        total = total
            .checked_add(member.size)
            .ok_or_else(|| Error::Invalid("total Inno output size overflow".into()))?;
        require(total <= MAX_TOTAL_OUTPUT, "total Inno output exceeds limit")?;
        if let Some(key) = direct_key {
            direct_data.insert(key, unique.len());
        }
        names.insert(folded, unique.len());
        unique.push(member);
    }
    let mut directories = HashMap::<(usize, String), (usize, String)>::new();
    for member in &mut unique {
        let mut ancestor = String::new();
        let mut path = String::with_capacity(member.path.len());
        let mut parent = 0;
        let parts: Vec<_> = member.path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            if !ancestor.is_empty() {
                ancestor.push('/');
            }
            ancestor.push_str(part);
            let folded = fold_path(&ancestor);
            require(
                !names.contains_key(&folded),
                "Inno file and directory paths collide",
            )?;
            // Windows shares these directories regardless of case. Use
            // their first spelling on case-sensitive hosts as well.
            // Store components, not every growing ancestor string.
            let next = directories.len() + 1;
            let (directory, spelling) = directories
                .entry((parent, fold_path(part)))
                .or_insert_with(|| (next, (*part).into()));
            parent = *directory;
            path.push_str(spelling);
            path.push('/');
        }
        path.push_str(parts.last().unwrap());
        member.path = path;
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
    /// Empty when the payload is inside the setup program.
    slices: Vec<Slice>,
}

/// A `-N.bin` slice beside the setup program, as it was when opened.
#[derive(Clone, Debug)]
struct Slice {
    path: PathBuf,
    size: u64,
}

/// Open the slices that the data table names. GOG puts one slice on each
/// "disk", so slice 0 is `NAME-1.bin` beside `NAME.exe`, slice 1 is
/// `NAME-2.bin`, and so on.
fn open_slices(path: &Path, locations: &[Location], slices_per_disk: u32) -> Result<Vec<Slice>> {
    require(slices_per_disk == 1, "unsupported Inno slices per disk")?;
    let stem = path
        .file_stem()
        .ok_or_else(|| Error::Invalid("installer has no file name".into()))?;
    let count = locations.iter().map(|l| l.last_slice).max().unwrap_or(0) + 1;
    let mut slices = Vec::with_capacity(count);
    for number in 1..=count {
        let mut name = stem.to_os_string();
        name.push(format!("-{number}.bin"));
        let part = path.with_file_name(&name);
        let shown = name.to_string_lossy();
        let metadata = fs::symlink_metadata(&part)
            .map_err(|_| Error::Invalid(format!("missing installer slice {shown}")))?;
        require(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            &format!("installer slice {shown} must be an ordinary file"),
        )?;
        let size = metadata.len();
        // The header stores the slice's length as a u32, and Inno 5.5 and
        // later write slices of up to 4.2 GB, as GOG's larger installers
        // have them. The slice is streamed, so MAX_SOURCE doesn't apply.
        require(
            SLICE_HEADER < size && size <= u64::from(u32::MAX),
            &format!("installer slice {shown} size outside limit"),
        )?;
        let header = read_at(&mut File::open(&part)?, 0, SLICE_HEADER as usize, size)?;
        require(
            &header[..8] == SLICE_MAGIC,
            &format!("invalid installer slice signature in {shown}"),
        )?;
        require(
            u32::from_le_bytes(header[8..12].try_into().unwrap()) as u64 == size,
            &format!("installer slice {shown} length mismatch"),
        )?;
        slices.push(Slice { path: part, size });
    }
    Ok(slices)
}

/// The files that hold an installer's data chunks, opened for one copy:
/// the setup program, or its slices in order.
struct Payload {
    files: Vec<(File, u64)>,
    /// Where chunk offsets count from in the first file of a chunk.
    base: u64,
    sliced: bool,
}

impl Payload {
    /// Check that no file changed size since the installer was opened.
    fn verify(&self) -> Result<()> {
        for (file, size) in &self.files {
            require(file.metadata()?.len() == *size, "installer size changed")?;
        }
        Ok(())
    }

    /// Check a chunk's marker and return its stored bytes as a reader. A
    /// chunk that doesn't fit in its first slice goes on after the header
    /// of the next, and must end in the slice that the table names last.
    fn chunk(&mut self, loc: &Location) -> Result<Span<'_>> {
        require(
            loc.last_slice < self.files.len(),
            "Inno data chunk names a missing slice",
        )?;
        let mut index = loc.first_slice;
        let mut offset = self
            .base
            .checked_add(loc.offset)
            .ok_or_else(|| Error::Invalid("Inno data offset overflow".into()))?;
        require(
            !self.sliced || offset >= SLICE_HEADER,
            "Inno data chunk overlaps slice header",
        )?;
        let (file, size) = &mut self.files[index];
        require(
            read_at(file, offset, 4, *size)? == BLOCK_MAGIC,
            "invalid Inno data chunk marker",
        )?;
        offset += 4;
        let mut remaining = loc.chunk_size;
        let mut segments = Vec::new();
        loop {
            let size = self.files[index].1;
            require(offset <= size, "Inno data chunk outside installer")?;
            let take = remaining.min(size - offset);
            if take > 0 {
                segments.push((index, offset, take));
            }
            remaining -= take;
            if remaining == 0 {
                break;
            }
            index += 1;
            offset = SLICE_HEADER;
            require(index <= loc.last_slice, "Inno data chunk outside installer")?;
        }
        require(
            index == loc.last_slice,
            "Inno data chunk ends before its last slice",
        )?;
        Ok(Span {
            files: &mut self.files,
            segments,
            current: 0,
            done: 0,
            read: 0,
        })
    }
}

/// A data chunk's stored bytes, read in order from each file it spans.
struct Span<'a> {
    files: &'a mut [(File, u64)],
    /// File index, start and length of each piece.
    segments: Vec<(usize, u64, u64)>,
    current: usize,
    done: u64,
    read: u64,
}

impl Read for Span<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while let Some(&(index, start, len)) = self.segments.get(self.current) {
            if self.done == len {
                self.current += 1;
                self.done = 0;
                continue;
            }
            if out.is_empty() {
                return Ok(0);
            }
            let file = &mut self.files[index].0;
            if self.done == 0 {
                file.seek(SeekFrom::Start(start))?;
            }
            let want = (len - self.done).min(out.len() as u64) as usize;
            let got = file.read(&mut out[..want])?;
            if got == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.done += got as u64;
            self.read += got as u64;
            return Ok(got);
        }
        Ok(0)
    }
}

/// Keep the x86 CALL/JMP filter's four-byte lookahead across reads.
/// Hash bytes after reversing the filter, as Inno's data table does.
struct ChunkReader<R> {
    inner: R,
    buffer: [u8; STREAM_BUFFER + 4],
    start: usize,
    ready: usize,
    filled: usize,
    position: u64,
    eof: bool,
    filter: bool,
    sha1: Sha1,
    count: u64,
}

impl<R: Read> ChunkReader<R> {
    fn new(inner: R, filter: bool) -> Self {
        Self {
            inner,
            buffer: [0; STREAM_BUFFER + 4],
            start: 0,
            ready: 0,
            filled: 0,
            position: 0,
            eof: false,
            filter,
            sha1: Sha1::new(),
            count: 0,
        }
    }

    fn refill(&mut self) -> io::Result<()> {
        let tail = self.filled - self.ready;
        self.buffer.copy_within(self.ready..self.filled, 0);
        self.position += self.ready as u64;
        self.start = 0;
        self.ready = 0;
        self.filled = tail;
        loop {
            if !self.eof {
                let read = self.inner.read(&mut self.buffer[self.filled..])?;
                self.eof = read == 0;
                self.filled += read;
            }
            let limit = if self.eof {
                self.filled
            } else {
                self.filled.saturating_sub(4)
            };
            if self.filter {
                let mut at = 0;
                while at < limit {
                    if (self.buffer[at] == 0xe8 || self.buffer[at] == 0xe9)
                        && self.filled - at >= 5
                        && 0x10000 - ((self.position + at as u64) & 0xffff) >= 5
                    {
                        if self.buffer[at + 4] == 0 || self.buffer[at + 4] == 0xff {
                            let original = u32::from_le_bytes([
                                self.buffer[at + 1],
                                self.buffer[at + 2],
                                self.buffer[at + 3],
                                0,
                            ]);
                            let relative = original
                                .wrapping_sub((self.position + at as u64 + 5) as u32)
                                & 0xff_ffff;
                            self.buffer[at + 1..at + 4]
                                .copy_from_slice(&relative.to_le_bytes()[..3]);
                            if relative & 0x80_0000 != 0 {
                                self.buffer[at + 4] ^= 0xff;
                            }
                        }
                        at += 5;
                    } else {
                        at += 1;
                    }
                }
                self.ready = at;
            } else {
                self.ready = self.filled;
            }
            if self.ready != 0 || self.eof {
                return Ok(());
            }
        }
    }

    fn finish(self) -> (u64, [u8; 20]) {
        (self.count, self.sha1.finalize().into())
    }
}

impl<R: Read> Read for ChunkReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.start == self.ready {
            self.refill()?;
        }
        let size = out.len().min(self.ready - self.start);
        out[..size].copy_from_slice(&self.buffer[self.start..self.start + size]);
        self.sha1.update(&out[..size]);
        self.count += size as u64;
        self.start += size;
        Ok(size)
    }
}

fn copy_bounded<R: Read>(
    reader: &mut R,
    expected: u64,
    out: &mut dyn Write,
    md5: &mut Md5,
    sha256: &mut Sha256,
    label: &str,
) -> Result<u64> {
    let mut buffer = [0; STREAM_BUFFER];
    let mut written = 0u64;
    loop {
        let size = reader
            .read(&mut buffer)
            .map_err(|e| Error::Invalid(format!("invalid {label}: {e}")))?;
        if size == 0 {
            break;
        }
        written = written
            .checked_add(size as u64)
            .filter(|&size| size <= expected)
            .ok_or_else(|| Error::Invalid(format!("{label} exceeds declared size")))?;
        md5.update(&buffer[..size]);
        sha256.update(&buffer[..size]);
        out.write_all(&buffer[..size])?;
    }
    require(written == expected, &format!("{label} size mismatch"))?;
    Ok(written)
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
            let locations = match data_table(&data_raw, parsed.data_count) {
                Ok(value) => value,
                Err(error) => {
                    if failure.as_ref().is_none_or(|(stage, _)| *stage < 1) {
                        failure = Some((1, error));
                    }
                    continue;
                }
            };
            match inventory(&parsed.files, &locations) {
                Ok(members) => {
                    require(candidate.is_none(), "ambiguous Inno header layout")?;
                    candidate = Some((locations, members, parsed.slices_per_disk));
                }
                Err(error) => {
                    if failure.as_ref().is_none_or(|(stage, _)| *stage < 2) {
                        failure = Some((2, error));
                    }
                }
            }
        }
        let (locations, members, slices_per_disk) = candidate.ok_or_else(|| {
            failure.map(|(_, error)| error).unwrap_or_else(|| {
                Error::Unsupported("unsupported Inno header layout".into())
            })
        })?;
        let slices = if loader.data == 0 {
            open_slices(path, &locations, slices_per_disk)?
        } else {
            require(
                locations.iter().all(|l| l.last_slice == 0),
                "embedded Inno payload names a slice",
            )?;
            Vec::new()
        };
        Ok(Self {
            path: path.to_path_buf(),
            source_size,
            loader,
            version,
            locations,
            members,
            slices,
        })
    }

    pub fn profile(&self) -> &'static str {
        self.version.profile()
    }

    pub fn members(&self) -> &[Member] {
        &self.members
    }

    fn payload(&self) -> Result<Payload> {
        let files = if self.slices.is_empty() {
            vec![(File::open(&self.path)?, self.source_size)]
        } else {
            let mut files = Vec::with_capacity(self.slices.len());
            for slice in &self.slices {
                files.push((File::open(&slice.path)?, slice.size));
            }
            files
        };
        let payload = Payload {
            files,
            base: self.loader.data,
            sliced: !self.slices.is_empty(),
        };
        payload.verify()?;
        Ok(payload)
    }

    fn copy_location(
        &self,
        payload: &mut Payload,
        part: &Part,
        galaxy: bool,
        out: &mut dyn Write,
        md5: &mut Md5,
        sha256: &mut Sha256,
    ) -> Result<u64> {
        let loc = &self.locations[part.location];
        let mut span = payload.chunk(loc)?;
        let input = &mut span;
        let source: Box<dyn Read + '_> = if loc.flags & 0x80 != 0 {
            require(loc.chunk_size > 1, "short LZMA2 chunk")?;
            let mut prop = [0];
            input.read_exact(&mut prop)?;
            let prop = prop[0];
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
            Box::new(Lzma2Reader::new(input, dictionary as u32, None))
        } else {
            Box::new(input)
        };
        let mut decoded = ChunkReader::new(source, loc.flags & 0x10 != 0);
        let written = if galaxy {
            let mut zlib = ZlibDecoder::new(decoded);
            let size = copy_bounded(
                &mut zlib,
                part.expanded_size,
                out,
                md5,
                sha256,
                "GOG zlib part",
            )?;
            require(
                zlib.total_in() == loc.size,
                "trailing GOG zlib bytes",
            )?;
            decoded = zlib.into_inner();
            size
        } else {
            copy_bounded(&mut decoded, loc.size, out, md5, sha256, "Inno data chunk")?
        };
        let mut extra = [0];
        require(
            decoded.read(&mut extra)? == 0,
            "Inno data size mismatch",
        )?;
        let (size, digest) = decoded.finish();
        require(size == loc.size, "Inno data size mismatch")?;
        require(
            digest == loc.sha1,
            "Inno data SHA1 mismatch",
        )?;
        require(
            span.read == loc.chunk_size,
            "trailing Inno data chunk bytes",
        )?;
        Ok(written)
    }

    /// Stream one member by index, verifying Inno SHA1, any GOG MD5, and
    /// alternate direct locations. Bytes may reach `out` before a later
    /// check fails; callers must discard output if this returns an error.
    pub fn copy_entry(&self, index: usize, out: &mut dyn Write) -> Result<u64> {
        let member = self
            .members
            .get(index)
            .ok_or_else(|| Error::Invalid("Inno member index outside table".into()))?;
        let mut payload = self.payload()?;
        let mut md5 = Md5::new();
        let mut sha256 = Sha256::new();
        let mut written = 0u64;
        for part in &member.locations {
            let size = self.copy_location(
                &mut payload,
                part,
                member.galaxy,
                out,
                &mut md5,
                &mut sha256,
            )?;
            written += size;
            require(written <= MAX_OUTPUT, "Inno output exceeds limit")?;
        }
        require(written == member.size, "Inno output size mismatch")?;
        if let Some(want) = member.md5 {
            require(md5.finalize().as_slice() == want, "GOG output MD5 mismatch")?;
        }
        if !member.equivalent_locations.is_empty() {
            let expected: [u8; 32] = sha256.finalize().into();
            for &location in &member.equivalent_locations {
                let alternate = Part {
                    location,
                    expanded_size: member.size,
                };
                let mut alternate_md5 = Md5::new();
                let mut alternate_sha256 = Sha256::new();
                self.copy_location(
                    &mut payload,
                    &alternate,
                    false,
                    &mut io::sink(),
                    &mut alternate_md5,
                    &mut alternate_sha256,
                )?;
                require(
                    alternate_sha256.finalize().as_slice() == expected,
                    "colliding Inno output contents differ",
                )?;
            }
        }
        payload.verify()?;
        Ok(written)
    }
}

#[cfg(test)]
mod tests;
