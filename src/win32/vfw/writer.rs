//! Writing an AVI file, as Windows 98 SE's AVIFIL32 lays it out
//! (fixtures/probe-vfw-write-win98): `RIFF 'AVI '` with a `LIST 'hdrl'`
//! (the main header and a `LIST 'strl'` of `strh`, `strf` and `strn` for
//! each stream), a `JUNK` chunk that pads the headers to the movi list,
//! whose first chunk is at a multiple of 2048 bytes, the `LIST 'movi'`
//! of the chunks in the order they were written, and an `idx1` index.
//! Zeros after the RIFF make the file a multiple of 512 bytes.
//!
//! A chunk goes into the file as it is written, after the place kept for
//! the headers; the headers and the index go in when the file is
//! closed. In the movi list a chunk with data is `nndb` and an empty one
//! `nndc`, where the index has `nndb` for a key frame and `nndc` for the
//! others; a stream of sound has `nnwb` for both.

use super::avi::{Avi, Stream};

/// What a file opened to write keeps between its calls: where the movi
/// list's first chunk is (0 before the first chunk is written), where
/// the next one goes, and the index, in the order the chunks were
/// written.
#[derive(Clone, Debug, Default)]
pub struct Writer {
    pub data: u32,
    pub end: u32,
    pub index: Vec<Entry>,
}

/// An entry of the index: the stream, the index's flags (AVIIF_KEYFRAME
/// and the rest), where the chunk's header is in the file and the size
/// of its data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub stream: u32,
    pub flags: u32,
    pub at: u32,
    pub size: u32,
}

crate::state_fields!(Writer { data, end, index });
crate::state_fields!(Entry {
    stream,
    flags,
    at,
    size
});

/// AVIIF_KEYFRAME.
const KEYFRAME: u32 = 0x10;
/// The main header's flags: AVIF_HASINDEX and AVIF_TRUSTCKTYPE.
const MAIN_FLAGS: u32 = 0x810;
const VIDEO: u32 = u32::from_le_bytes(*b"vids");
const AUDIO: u32 = u32::from_le_bytes(*b"auds");
/// The movi list's first chunk is at a multiple of this.
const DATA_ALIGN: u32 = 2048;
/// The file's size is a multiple of this.
const FILE_ALIGN: u32 = 512;

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A RIFF chunk of `data`, with a pad byte when its size is odd.
fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// A RIFF list of type `kind` holding `parts`.
fn list(kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut data = kind.to_vec();
    for part in parts {
        data.extend_from_slice(part);
    }
    chunk(b"LIST", &data)
}

/// The AVISTREAMHEADER (`strh`) of a stream made from an AVISTREAMINFO's
/// bytes (`info`, of 140 bytes or more): its type, handler, flags,
/// priority, language, initial frames, scale, rate, start, buffer size,
/// quality, sample size and frame, with a length of 0.
pub fn stream_header(info: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 56];
    for (to, from) in [
        (0, 0),
        (4, 4),
        (8, 8),
        (16, 36),
        (20, 20),
        (24, 24),
        (28, 28),
    ] {
        put32(&mut h, to, le32(info, from));
    }
    h[12..16].copy_from_slice(&info[16..20]);
    for (to, from) in [(36, 40), (40, 44), (44, 48)] {
        put32(&mut h, to, le32(info, from));
    }
    for i in 0..4 {
        let v = le32(info, 52 + 4 * i) as u16;
        h[48 + 2 * i..50 + 2 * i].copy_from_slice(&v.to_le_bytes());
    }
    h
}

/// The chunk id of stream `n`'s chunks of type `two` (`db`, `dc`, `wb`).
fn chunk_id(n: u32, two: &[u8; 2]) -> [u8; 4] {
    let digits = format!("{:02}", n % 100);
    let d = digits.as_bytes();
    [d[0], d[1], two[0], two[1]]
}

/// The id of a chunk of `size` bytes of `stream`, the `n`th, in the
/// movi list: `wb` for sound, else `db` with data and `dc` without.
pub fn movi_id(stream: &Stream, n: u32, size: u32) -> [u8; 4] {
    match (stream.kind(), size) {
        (AUDIO, _) => chunk_id(n, b"wb"),
        (_, 0) => chunk_id(n, b"dc"),
        _ => chunk_id(n, b"db"),
    }
}

/// The id the index gives that chunk, with its `flags`: `wb` for sound,
/// else `db` for a key frame and `dc` for the others.
fn index_id(stream: &Stream, n: u32, flags: u32) -> [u8; 4] {
    match stream.kind() {
        AUDIO => chunk_id(n, b"wb"),
        _ if flags & KEYFRAME != 0 => chunk_id(n, b"db"),
        _ => chunk_id(n, b"dc"),
    }
}

/// The frame period of the file, in microseconds: the shortest of its
/// video streams', at least 1000; 0 with no video stream. (A stream of
/// scale 0 gave 1000 in the probe.)
fn period(streams: &[Stream]) -> u32 {
    streams
        .iter()
        .filter(|s| s.kind() == VIDEO && s.rate() != 0)
        .map(|s| mul_div(1_000_000, s.scale() as u64, s.rate() as u64).max(1000))
        .min()
        .unwrap_or(0)
}

/// a * b / c, rounded to the nearest, as MulDiv rounds.
fn mul_div(a: u64, b: u64, c: u64) -> u32 {
    ((a * b + c / 2) / c).min(u32::MAX as u64) as u32
}

/// The main header (`avih`) of a file of `streams`: the frame period,
/// the flags, the file's length in frames of that period (that of its
/// longest stream), the streams, the largest buffer a chunk needs, and
/// the first video stream's frame size.
pub fn main_header(streams: &[Stream]) -> Vec<u8> {
    let mut m = vec![0u8; 56];
    let period = period(streams);
    // The longest stream in microseconds, counted in 128 bits: a length
    // and a scale near 2^32 overflow 64.
    let longest = streams
        .iter()
        .filter(|s| s.rate() != 0)
        .map(|s| s.length() as u128 * s.scale() as u128 * 1_000_000 / s.rate() as u128)
        .max()
        .unwrap_or(0);
    let frames = if period == 0 {
        0
    } else {
        let period = period as u128;
        ((longest + period / 2) / period).min(u32::MAX as u128) as u32
    };
    let buffer = streams.iter().map(buffer_size).max().unwrap_or(0);
    let (width, height) = streams
        .iter()
        .find(|s| s.kind() == VIDEO)
        .map(frame_size)
        .unwrap_or((0, 0));
    put32(&mut m, 0, period);
    put32(&mut m, 12, MAIN_FLAGS);
    put32(&mut m, 16, frames);
    put32(&mut m, 24, streams.len() as u32);
    put32(&mut m, 28, buffer);
    put32(&mut m, 32, width);
    put32(&mut m, 36, height);
    m
}

/// A stream's buffer size: its header's, or its largest chunk.
pub fn buffer_size(s: &Stream) -> u32 {
    let largest = s.chunks.iter().map(|c| c.size).max().unwrap_or(0);
    le32(&s.header, 36).max(largest)
}

/// The width and height of a stream's frame, from its header.
fn frame_size(s: &Stream) -> (u32, u32) {
    let short = |at: usize| i16::from_le_bytes([s.header[at], s.header[at + 1]]) as i32;
    let w = short(52) - short(48);
    let h = short(54) - short(50);
    (w.max(0) as u32, h.max(0) as u32)
}

/// The header list (`LIST 'hdrl'`) of the file `avi`, with each
/// stream's header brought up to date with its chunks.
pub fn header_list(avi: &Avi) -> Vec<u8> {
    let mut parts = vec![chunk(b"avih", &main_header(&avi.streams))];
    for s in &avi.streams {
        let mut header = s.header.clone();
        put32(&mut header, 32, s.length());
        put32(&mut header, 36, buffer_size(s));
        let mut strl = vec![chunk(b"strh", &header), chunk(b"strf", &s.format)];
        if !s.name.is_empty() {
            let mut name = crate::dosstr::to_bytes(&s.name);
            name.push(0);
            strl.push(chunk(b"strn", &name));
        }
        parts.push(list(b"strl", &strl));
    }
    list(b"hdrl", &parts)
}

/// Where the movi list's first chunk goes after headers of `headers`
/// bytes: the RIFF's 12, the header list, a JUNK chunk's 8 bytes and
/// the movi list's 12, rounded up to the next 2048.
pub fn data_start(headers: u32) -> u32 {
    (12 + headers + 8 + 12).next_multiple_of(DATA_ALIGN)
}

/// The bytes that go at the start of the file, up to the movi list's
/// first chunk at `data`, whose chunks end at `end`: the RIFF's header,
/// whose size counts the index of `entries` entries to come, the header
/// list `headers`, the JUNK chunk and the movi list's header.
pub fn head(headers: &[u8], data: u32, end: u32, entries: u32) -> Vec<u8> {
    let riff = end + 8 + 16 * entries - 8;
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&riff.to_le_bytes());
    out.extend_from_slice(b"AVI ");
    out.extend_from_slice(headers);
    let junk = data - 12 - out.len() as u32 - 8;
    out.extend_from_slice(b"JUNK");
    out.extend_from_slice(&junk.to_le_bytes());
    out.resize(out.len() + junk as usize, 0);
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&(end - data + 4).to_le_bytes());
    out.extend_from_slice(b"movi");
    out
}

/// The index chunk (`idx1`) of `entries` of the streams of `avi`, whose
/// offsets count from the movi list's type, 4 bytes before `data`; and
/// the zeros after it that end the file, which ends at `end` without
/// them, at a multiple of 512.
pub fn tail(avi: &Avi, entries: &[Entry], data: u32, end: u32) -> Vec<u8> {
    let mut idx = Vec::with_capacity(16 * entries.len());
    for e in entries {
        let id = match avi.streams.get(e.stream as usize) {
            Some(s) => index_id(s, e.stream, e.flags),
            None => chunk_id(e.stream, b"db"),
        };
        idx.extend_from_slice(&id);
        idx.extend_from_slice(&e.flags.to_le_bytes());
        idx.extend_from_slice(&(e.at - (data - 4)).to_le_bytes());
        idx.extend_from_slice(&e.size.to_le_bytes());
    }
    let mut out = chunk(b"idx1", &idx);
    let file = end + out.len() as u32;
    out.resize(
        out.len() + (file.next_multiple_of(FILE_ALIGN) - file) as usize,
        0,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::super::avi::Chunk;
    use super::*;

    /// The AVISTREAMINFOA the probe gave AVIFileCreateStreamA: video,
    /// `handler`, scale 1, rate 15, quality -1, a frame of 32 by 16, and
    /// its name.
    fn info(handler: &[u8; 4]) -> Vec<u8> {
        let mut i = vec![0u8; 140];
        i[0..4].copy_from_slice(b"vids");
        i[4..8].copy_from_slice(handler);
        put32(&mut i, 20, 1);
        put32(&mut i, 24, 15);
        put32(&mut i, 44, u32::MAX);
        put32(&mut i, 60, 32);
        put32(&mut i, 64, 16);
        i[76..87].copy_from_slice(b"probe video");
        i
    }

    fn bytes(hex: &str) -> Vec<u8> {
        hex.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// The probe's B.AVI: Microsoft Video 1 frames of 578 bytes, each a
    /// key frame, in a file of 4096 bytes (fixtures/probe-vfw-write-win98).
    fn b_avi() -> (Avi, Vec<Entry>) {
        let mut format = bytes("28 00 00 00 20 00 00 00 10 00 00 00 01 00 10 00");
        format.extend(bytes("43 52 41 4D 82 02 00 00").iter());
        format.resize(40, 0);
        let mut s = Stream {
            header: stream_header(&info(b"MSVC")),
            format,
            name: "probe video".to_string(),
            chunks: vec![],
        };
        let mut entries = vec![];
        for i in 0..3 {
            let at = 0x800 + i * (8 + 578);
            s.chunks.push(Chunk {
                offset: at + 8,
                size: 578,
                flags: KEYFRAME,
            });
            entries.push(Entry {
                stream: 0,
                flags: KEYFRAME,
                at,
                size: 578,
            });
        }
        // AVIStreamWrite keeps the header's length up to date.
        put32(&mut s.header, 32, 3);
        let avi = Avi {
            main: vec![],
            streams: vec![s],
            indexed: true,
        };
        (avi, entries)
    }

    #[test]
    fn headers_are_those_windows_98_wrote() {
        let (avi, _) = b_avi();
        let hdrl = header_list(&avi);
        // LIST 'hdrl' of D4h bytes, at Ch in the file.
        assert_eq!(hdrl.len(), 8 + 0xD4);
        let avih = bytes(
            "6B 04 01 00 00 00 00 00 00 00 00 00 10 08 00 00
             03 00 00 00 00 00 00 00 01 00 00 00 42 02 00 00
             20 00 00 00 10 00 00 00 00 00 00 00 00 00 00 00
             00 00 00 00 00 00 00 00",
        );
        assert_eq!(&hdrl[20..76], &avih[..]);
        let strh = bytes(
            "76 69 64 73 4D 53 56 43 00 00 00 00 00 00 00 00
             00 00 00 00 01 00 00 00 0F 00 00 00 00 00 00 00
             03 00 00 00 42 02 00 00 FF FF FF FF 00 00 00 00
             00 00 00 00 20 00 10 00",
        );
        // LIST 'strl' at 58h in the file, its strh at 64h.
        assert_eq!(&hdrl[0x64 - 12 + 8..][..56], &strh[..]);
        // strn at D4h: "probe video" and its 0.
        assert_eq!(&hdrl[0xD4 - 12..][..8], b"strn\x0C\x00\x00\x00");
        assert_eq!(data_start(hdrl.len() as u32), 0x800);
    }

    #[test]
    fn the_file_is_laid_out_as_windows_98_laid_it_out() {
        let (avi, entries) = b_avi();
        let hdrl = header_list(&avi);
        let end = 0x800 + 3 * (8 + 578);
        let head = head(&hdrl, 0x800, end, 3);
        assert_eq!(head.len(), 0x800);
        assert_eq!(&head[..12], b"RIFF\x0E\x0F\x00\x00AVI ");
        assert_eq!(&head[0xE8..0xF0], b"JUNK\x04\x07\x00\x00");
        assert_eq!(&head[0x7F4..], b"LIST\xE2\x06\x00\x00movi");
        let tail = tail(&avi, &entries, 0x800, end);
        // idx1 at EDEh, the file 4096 bytes.
        assert_eq!(end + tail.len() as u32, 4096);
        let idx = bytes(
            "69 64 78 31 30 00 00 00
             30 30 64 62 10 00 00 00 04 00 00 00 42 02 00 00
             30 30 64 62 10 00 00 00 4E 02 00 00 42 02 00 00
             30 30 64 62 10 00 00 00 98 04 00 00 42 02 00 00",
        );
        assert_eq!(&tail[..idx.len()], &idx[..]);
        assert!(tail[idx.len()..].iter().all(|&b| b == 0));
    }

    #[test]
    fn chunk_ids_follow_size_in_the_list_and_key_frames_in_the_index() {
        // The probe's A.AVI: stream 1, a frame with no key frame flag is
        // 01db in the movi list and 01dc in the index; an empty one is
        // 01dc in both.
        let (avi, _) = b_avi();
        let s = &avi.streams[0];
        assert_eq!(&movi_id(s, 1, 0x600), b"01db");
        assert_eq!(&index_id(s, 1, 0), b"01dc");
        assert_eq!(&index_id(s, 1, KEYFRAME), b"01db");
        assert_eq!(&movi_id(s, 1, 0), b"01dc");
    }

    #[test]
    fn a_file_with_no_stream_has_no_period() {
        let m = main_header(&[]);
        assert_eq!(le32(&m, 0), 0);
        assert_eq!(le32(&m, 24), 0);
    }
}
