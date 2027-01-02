//! Recording a Windows metafile: CreateMetaFileA's DC, whose drawing
//! calls add records, and CloseMetaFile, which makes a metafile of them.
//!
//! What each call records and returns is Windows 98 SE's, from
//! fixtures/probe-metafile-record. A metafile DC isn't a `Kind::Dc`, so a
//! function without a record here fails on it as on a handle that is no
//! DC. 98 SE's fail too, but leave no error. DrawTextA, DrawEdge and
//! DrawIcon, which have records there, fail here (#5109).

use super::{
    BS_HATCHED, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY, FALSE, TRUE, metafile, palette,
    print, set_error,
};
use super::{Brush, Kind, Pattern, Region, add, bitmap, dc, delete_object, draw, font, gdi};
use crate::cpu::Cpu;
use crate::win32::kernel32::files;

/// A metafile being recorded.
#[derive(Clone, Debug, Default)]
pub struct MetaDc {
    /// The records so far.
    pub data: Vec<u8>,
    /// The longest record, in words.
    pub longest: u32,
    /// The metafile's object table: the handle each place's record was
    /// made for, 0 for a free place.
    pub objects: Vec<u32>,
    /// The pen, brush, font and palette selected into the DC.
    pub selected: [u32; 4],
    /// The file the metafile goes to, empty for none.
    pub file: String,
}
crate::state_fields!(MetaDc {
    data,
    longest,
    objects,
    selected,
    file
});

/// A place in a metafile's object table for an object no later call
/// names: a region, whose shape can change before its next use.
const UNNAMED: u32 = u32::MAX;
/// The end record's length in words.
const END: u32 = 3;
/// The header's length in bytes.
const HEADER: usize = 18;

const SELECT_OBJECT: u16 = 0x012D;
const DELETE_OBJECT: u16 = 0x01F0;
const CREATE_REGION: u16 = 0x06FF;
const PAT_BLT: u16 = 0x061D;
const STRETCH_BLT: u16 = 0x0B41;
const MFCOMMENT: u32 = 15;
const DT_METAFILE: u32 = 5;
const TECHNOLOGY: u32 = 2;
const PATCOPY: u32 = 0x00F0_0021;
const DSTINVERT: u32 = 0x0055_0009;

fn recorder(cpu: &mut Cpu, hdc: u32) -> Option<&mut MetaDc> {
    match &mut gdi(cpu).get_mut(hdc)?.kind {
        Kind::MetaDc { meta } => Some(meta),
        _ => None,
    }
}

/// Whether `hdc` is a metafile DC.
pub fn recording(cpu: &mut Cpu, hdc: u32) -> bool {
    matches!(
        gdi(cpu).get(hdc).map(|o| &o.kind),
        Some(Kind::MetaDc { .. })
    )
}

fn low(v: u32) -> u16 {
    v as u16
}

/// A doubleword as a record's two words.
fn words_of(v: u32) -> [u16; 2] {
    [v as u16, (v >> 16) as u16]
}

/// Bytes as words, with a zero after an odd last one.
fn packed(bytes: &[u8]) -> impl Iterator<Item = u16> {
    bytes
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
}

/// Add the record `function` with `params` to the DC's metafile.
fn emit(cpu: &mut Cpu, hdc: u32, function: u16, params: &[u16]) {
    let Some(m) = recorder(cpu, hdc) else {
        return;
    };
    let size = 3 + params.len() as u32;
    m.longest = m.longest.max(size);
    m.data.extend(size.to_le_bytes());
    m.data.extend(function.to_le_bytes());
    m.data.extend(params.iter().flat_map(|w| w.to_le_bytes()));
}

/// The first free place of the object table, now `handle`'s.
fn place(cpu: &mut Cpu, hdc: u32, handle: u32) -> u16 {
    let Some(m) = recorder(cpu, hdc) else {
        return 0;
    };
    let i = m.objects.iter().position(|&h| h == 0).unwrap_or_else(|| {
        m.objects.push(0);
        m.objects.len() - 1
    });
    m.objects[i] = handle;
    i as u16
}

/// The record of the arguments `args[1..]`, the last first, as words.
fn reversed(cpu: &mut Cpu, args: &[u32], function: u16) -> Option<u32> {
    let params: Vec<u16> = args[1..].iter().rev().map(|&v| low(v)).collect();
    emit(cpu, args[0], function, &params);
    Some(TRUE)
}

/// `reversed`, for a call whose last argument is where the old value
/// goes, if it isn't 0: Windows 98 SE writes 1 and 0 there, whatever the
/// value was ("old values" in the probe's log).
fn reversed_but_last(cpu: &mut Cpu, args: &[u32], function: u16) -> Option<u32> {
    let (&old, args) = args.split_last()?;
    if old != 0 {
        cpu.bus.guest_write_32(old, 1);
        cpu.bus.guest_write_32(old + 4, 0);
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    reversed(cpu, args, function)
}

/// The record of `args[1]`, a color or flags of 32 bits.
fn double(cpu: &mut Cpu, args: &[u32], function: u16) -> Option<u32> {
    emit(cpu, args[0], function, &words_of(args[1]));
    Some(TRUE)
}

/// The words of `count` doublewords at `at`; None after a fault.
fn read(cpu: &mut Cpu, at: u32, count: u32) -> Option<Vec<u16>> {
    let bytes = read_bytes(cpu, at, count.checked_mul(4)?)?;
    Some(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect(),
    )
}

fn read_bytes(cpu: &mut Cpu, at: u32, size: u32) -> Option<Vec<u8>> {
    if !cpu.bus.guest_probe(at, size as usize, false) {
        return None;
    }
    let mut bytes = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    (!cpu.bus.guest_faulted()).then_some(bytes)
}

/// Polygon and Polyline: (hdc, points, count).
fn points(cpu: &mut Cpu, args: &[u32], function: u16) -> Option<u32> {
    // A record's count is a word.
    if args[2] > 0x7FFF {
        return Some(FALSE);
    }
    let mut params = vec![low(args[2])];
    params.extend(read(cpu, args[1], args[2] * 2)?);
    emit(cpu, args[0], function, &params);
    Some(TRUE)
}

/// PolyPolygon(hdc, points, counts, number). Windows 98 SE ends each
/// polygon that isn't closed with its first point
/// (fixtures/probe-metafile-record).
fn polygons(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[3] > 0x7FFF {
        return Some(FALSE);
    }
    let counts = read(cpu, args[2], args[3])?;
    let total: u32 = counts.iter().map(|&c| c as u32).sum();
    let given = read(cpu, args[1], total * 2)?;
    let mut given = given.as_slice();
    let mut params = vec![low(args[3])];
    let mut points: Vec<u16> = Vec::new();
    for count in counts {
        let (polygon, rest) = given.split_at(count as usize * 2);
        given = rest;
        let open = polygon
            .first_chunk::<2>()
            .filter(|&first| !polygon.ends_with(first));
        params.push(count + open.is_some() as u16);
        points.extend(polygon);
        points.extend(open.into_iter().flatten());
    }
    params.extend(points);
    emit(cpu, args[0], 0x0538, &params);
    Some(TRUE)
}

/// PatBlt of `rop`, at (x, y) and of the size (w, h) in `r`.
fn pat_blt_record(cpu: &mut Cpu, hdc: u32, r: [i32; 4], rop: u32) {
    let [x, y, w, h] = r.map(|v| v as u16);
    let [lo, hi] = words_of(rop);
    emit(cpu, hdc, PAT_BLT, &[lo, hi, h, w, y, x]);
}

/// SetPixel(hdc, x, y, color).
fn pixel(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [lo, hi] = words_of(args[3]);
    emit(cpu, args[0], 0x041F, &[lo, hi, low(args[2]), low(args[1])]);
    Some(TRUE)
}

/// ExtFloodFill's record for `kind`. The call gives FALSE.
fn flood(cpu: &mut Cpu, args: &[u32], kind: u32) -> Option<u32> {
    let [lo, hi] = words_of(args[3]);
    let params = [low(kind), lo, hi, low(args[2]), low(args[1])];
    emit(cpu, args[0], 0x0548, &params);
    Some(FALSE)
}

/// A DIB: a BITMAPINFOHEADER of the size and depth, `colors` and `bits`.
fn dib(width: i32, height: i32, bpp: u16, colors: &[u32], bits: &[u8]) -> Vec<u16> {
    let mut out = vec![40u16, 0];
    out.extend(words_of(width as u32));
    out.extend(words_of(height as u32));
    out.extend([1, bpp]);
    out.extend([0u16; 12]);
    out.extend(colors.iter().flat_map(|&c| words_of(c)));
    out.extend(packed(bits));
    out
}

/// The bitmap of the memory DC `hdc` as a DIB, with its color table if
/// it has 256 colors or fewer, else with 24 bits a pixel.
fn dib_of_dc(cpu: &mut Cpu, hdc: u32) -> Option<Vec<u16>> {
    let state = gdi(cpu);
    let dc = state.dc(hdc)?;
    if dc.kind != dc::MEMORY {
        return None;
    }
    let handle = dc.attrs.bitmap;
    let b = state.bitmap(handle)?;
    let (width, height) = (b.width, b.height);
    let depth = b.bpp * b.planes;
    let (bpp, colors) = match depth {
        1 | 4 | 8 => (depth, 1u32 << depth),
        _ => (24, 0),
    };
    let stride = super::surface::dib_stride(width, bpp as u32) as u32;
    let size = stride.checked_mul(height as u32)?;
    let at = crate::win32::ole32::task_alloc(cpu, 40 + 4 * colors + size);
    if at == 0 {
        return None;
    }
    let header = dib(width, height, bpp, &[], &[]);
    let header: Vec<u8> = header.iter().flat_map(|w| w.to_le_bytes()).collect();
    cpu.bus.guest_write_bytes(at, &header);
    let bits = at + 40 + 4 * colors;
    bitmap::get_di_bits(cpu, &[hdc, handle, 0, height as u32, bits, at, 0]);
    let table = read_bytes(cpu, at + 40, 4 * colors).unwrap_or_default();
    let rows = read_bytes(cpu, bits, size).unwrap_or_default();
    crate::win32::ole32::task_free(cpu, at);
    let table: Vec<u32> = table
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    Some(dib(width, height, bpp, &table, &rows))
}

/// BitBlt(hdc, x, y, w, h, src, sx, sy, rop) and StretchBlt(hdc, x, y,
/// w, h, src, sx, sy, sw, sh, rop): the source's bitmap goes with the
/// record.
fn blt(cpu: &mut Cpu, args: &[u32], function: u16) -> Option<u32> {
    let rop = args[args.len() - 1];
    let mut params = words_of(rop).to_vec();
    params.extend(args[6..args.len() - 1].iter().rev().map(|&v| low(v)));
    // Windows 98 SE records a source DC's bitmap for an operation that has
    // no source, too ("record" in fixtures/probe-patblt-negative).
    let source = (args[5] != 0).then(|| dib_of_dc(cpu, args[5])).flatten();
    if let Some(source) = source {
        params.extend(args[1..5].iter().rev().map(|&v| low(v)));
        params.extend(source);
    } else if draw::uses_source((rop >> 16) as u8) || function == STRETCH_BLT {
        // StretchBlt needs a source DC for every operation: without one
        // Windows 98 SE gives back 0 and makes no record.
        return Some(FALSE);
    } else {
        // A word that means nothing, then the rectangle.
        params.push(0);
        params.extend(args[1..5].iter().rev().map(|&v| low(v)));
    }
    emit(cpu, args[0], function, &params);
    Some(TRUE)
}

/// The words of the DIB of the BITMAPINFO at `info`, with `lines` rows
/// at `bits`; None for a header that isn't one, or after a fault.
fn dib_at(cpu: &mut Cpu, info: u32, bits: u32, usage: u32, lines: Option<u32>) -> Option<Vec<u16>> {
    let size = cpu.bus.guest_read_32(info);
    if cpu.bus.guest_faulted() || size < 40 && size != 12 {
        return None;
    }
    let head = read_bytes(cpu, info, size)?;
    let word = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]) as u32;
    let dword = |at: usize| word(at) | word(at + 2) << 16;
    let (width, height, bpp) = if size == 12 {
        (word(4) as i32, word(6) as i32, word(10))
    } else {
        (dword(4) as i32, dword(8) as i32, word(14))
    };
    let (compression, image, used) = match size {
        12 => (0, 0, 0),
        _ => (dword(16), dword(20), dword(32)),
    };
    let entries = match (used, bpp) {
        (0, 1..=8) => 1 << bpp,
        (0, _) if compression == 3 => 3,
        _ => used.min(256),
    };
    let entry = match (usage, size) {
        (1, _) => 2,
        (_, 12) => 3,
        _ => 4,
    };
    let rows = lines.unwrap_or(height.unsigned_abs());
    let length = match compression {
        1 | 2 => image,
        _ => (super::surface::dib_stride(width, bpp) as u32).checked_mul(rows)?,
    };
    let mut bytes = head;
    bytes.extend(read_bytes(cpu, info + size, entries * entry)?);
    bytes.extend(read_bytes(cpu, bits, length)?);
    Some(packed(&bytes).collect())
}

/// StretchDIBits(hdc, x, y, w, h, sx, sy, sw, sh, bits, info, usage,
/// rop).
fn stretch_dib(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(source) = dib_at(cpu, args[10], args[9], args[11], None) else {
        return if cpu.bus.guest_faulted() {
            None
        } else {
            Some(FALSE)
        };
    };
    let mut params = words_of(args[12]).to_vec();
    params.push(low(args[11]));
    params.extend(args[1..9].iter().rev().map(|&v| low(v)));
    params.extend(source);
    emit(cpu, args[0], 0x0F43, &params);
    Some(TRUE)
}

/// SetDIBitsToDevice(hdc, x, y, w, h, sx, sy, start, lines, bits, info,
/// usage).
fn dib_to_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(source) = dib_at(cpu, args[10], args[9], args[11], Some(args[8])) else {
        return if cpu.bus.guest_faulted() {
            None
        } else {
            Some(FALSE)
        };
    };
    let mut params = vec![low(args[11])];
    params.extend(args[1..9].iter().rev().map(|&v| low(v)));
    params.extend(source);
    emit(cpu, args[0], 0x0D33, &params);
    Some(TRUE)
}

/// TextOutA(hdc, x, y, text, count).
fn text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = read_bytes(cpu, args[3], args[4] & 0xFFFF)?;
    text_record(cpu, args[0], args[1], args[2], &bytes);
    Some(TRUE)
}

fn text_record(cpu: &mut Cpu, hdc: u32, x: u32, y: u32, text: &[u8]) {
    let mut params = vec![text.len() as u16];
    params.extend(packed(text));
    params.extend([low(y), low(x)]);
    emit(cpu, hdc, 0x0521, &params);
}

/// ExtTextOut's record: `options` with ETO_OPAQUE or ETO_CLIPPED for a
/// rectangle, and `dx` the advances at that address, if there are any: one
/// for each character, whose bytes `sizes` counts. A double-byte one's is
/// the lead byte's, as `font::ext_text_out_w` draws it.
fn ext_text(cpu: &mut Cpu, args: &[u32], text: &[u8], sizes: &[usize]) -> Option<u32> {
    const BOX: u32 = 0x6;
    let options = if args[4] == 0 {
        args[3] & !BOX
    } else {
        args[3]
    };
    let mut params = vec![low(args[2]), low(args[1]), text.len() as u16, low(options)];
    if options & BOX != 0 {
        params.extend(read(cpu, args[4], 4)?);
    }
    params.extend(packed(text));
    if args[7] != 0 && !text.is_empty() {
        let advances = read(cpu, args[7], sizes.len() as u32)?;
        for (advance, &size) in advances.into_iter().zip(sizes) {
            params.push(advance);
            params.extend(std::iter::repeat_n(0, size - 1));
        }
    }
    emit(cpu, args[0], 0x0A32, &params);
    Some(TRUE)
}

/// ExtTextOutA(hdc, x, y, options, rect, text, count, dx).
fn ext_text_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = read_bytes(cpu, args[5], args[6] & 0xFFFF)?;
    ext_text(cpu, args, &bytes, &vec![1; bytes.len()])
}

/// ExtTextOutW, whose text the record has in the ANSI code page.
fn ext_text_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (bytes, sizes) = font::sized_ansi_of_wide(cpu, args[0], args[5], args[6] & 0xFFFF)?;
    ext_text(cpu, args, &bytes, &sizes)
}

/// TextOutW(hdc, x, y, text, count), which records an ExtTextOut.
fn text_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = font::ansi_of_wide(cpu, args[0], args[3], args[4] & 0xFFFF)?;
    ext_text(cpu, &[args[0], args[1], args[2], 0, 0, 0, 0, 0], &bytes, &[])
}

/// The record that makes the pen, brush, font or palette `handle`.
fn create_record(cpu: &mut Cpu, handle: u32) -> Option<(u16, Vec<u16>)> {
    let state = gdi(cpu);
    let stock = state.stock_index(handle);
    match &state.get(handle)?.kind {
        Kind::Pen { pen } => {
            let [style, x, y, color] = pen.log_of(stock);
            let [lo, hi] = words_of(color);
            // A word more than a LOGPEN16 has.
            Some((0x02FA, vec![low(style), low(x), low(y), lo, hi, 0]))
        }
        Kind::Brush { brush } => Some(brush_record(brush)),
        Kind::Font { font } => {
            // LOGFONT16: five words, eight bytes and the face's name.
            let log = &font.log;
            let mut p: Vec<u16> = log[..20]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let face = &log[28..];
            // The name with its zero, and a word more, as Windows 98 SE
            // has it (fixtures/probe-metafile-record).
            let length = face.iter().position(|&b| b == 0).unwrap_or(face.len());
            p.extend(packed(&log[20..28]));
            p.extend(packed(&[&face[..length], &[0]].concat()));
            p.push(0);
            Some((0x02FB, p))
        }
        Kind::Palette { palette } => {
            let mut p = vec![0x0300, palette.entries.len() as u16];
            p.extend(
                palette
                    .entries
                    .iter()
                    .flat_map(|e| packed(e).collect::<Vec<_>>()),
            );
            Some((0x00F7, p))
        }
        _ => None,
    }
}

fn brush_record(brush: &Brush) -> (u16, Vec<u16>) {
    // A hatched brush has its pattern too, and is recorded as a LOGBRUSH.
    if let Some(p) = &brush.pattern
        && brush.style != BS_HATCHED
    {
        // The pattern as a DIB with DIB_RGB_COLORS.
        let mut params = vec![super::BS_PATTERN as u16, 0];
        params.extend(pattern_dib(p));
        return (0x0142, params);
    }
    let [lo, hi] = words_of(brush.color);
    (0x02FC, vec![low(brush.style), lo, hi, low(brush.hatch)])
}

fn pattern_dib(p: &Pattern) -> Vec<u16> {
    let (w, h) = (p.width.max(0) as usize, p.height.max(0) as usize);
    let bpp = if p.mono { 1 } else { 24 };
    let stride = super::surface::dib_stride(p.width, bpp);
    let mut bits = vec![0u8; stride * h];
    for y in 0..h {
        let row = &mut bits[(h - 1 - y) * stride..][..stride];
        for x in 0..w {
            let c = p.pixels.get(y * w + x).copied().unwrap_or(0);
            if p.mono {
                row[x / 8] |= ((c & 1) as u8) << (7 - x % 8);
            } else {
                // A COLORREF is red first, a DIB's pixel blue first.
                row[3 * x..3 * x + 3].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
            }
        }
    }
    let colors: &[u32] = if p.mono { &[0, 0x00FF_FFFF] } else { &[] };
    dib(p.width, p.height, bpp as u16, colors, &bits)
}

/// `handle`'s place in the metafile's object table, its record made if
/// it has none yet; None for what isn't a pen, brush, font or palette.
fn index_of(cpu: &mut Cpu, hdc: u32, handle: u32) -> Option<u16> {
    let m = recorder(cpu, hdc)?;
    if let Some(i) = m.objects.iter().position(|&h| h == handle) {
        return Some(i as u16);
    }
    let (function, params) = create_record(cpu, handle)?;
    let i = place(cpu, hdc, handle);
    emit(cpu, hdc, function, &params);
    Some(i)
}

/// The record that makes a region, and its place: a new one at each use,
/// as the region's shape can have changed since the last.
fn region_index(cpu: &mut Cpu, hdc: u32, handle: u32) -> Option<u16> {
    let Kind::Region { region } = &gdi(cpu).get(handle)?.kind else {
        return None;
    };
    let params = region_params(region);
    let i = place(cpu, hdc, UNNAMED);
    emit(cpu, hdc, CREATE_REGION, &params);
    Some(i)
}

fn region_params(region: &Region) -> Vec<u16> {
    let mut scans = Vec::new();
    let (mut count, mut widest) = (0u16, 0u16);
    for row in region
        .rects
        .chunk_by(|a, b| a.top == b.top && a.bottom == b.bottom)
    {
        let ends = 2 * row.len() as u16;
        count += 1;
        widest = widest.max(ends);
        scans.extend([ends, row[0].top as u16, row[0].bottom as u16]);
        scans.extend(row.iter().flat_map(|r| [r.left as u16, r.right as u16]));
        scans.push(ends);
    }
    // Windows 98 SE's record is four words longer than the region, and
    // the size in it counts them.
    scans.extend([0; 4]);
    let b = region.bounds();
    // The next region, the type, a count of 32 bits, and the size.
    let mut params = vec![0, 6, 0, 0, 2 * (11 + scans.len() as u16), count, widest];
    params.extend([b.left, b.top, b.right, b.bottom].map(|v| v as u16));
    params.extend(scans);
    params
}

/// A call on a region: its record, then `function` with its place and
/// the brush's, for a call that has one.
fn on_region(
    cpu: &mut Cpu,
    hdc: u32,
    region: u32,
    function: u16,
    brush: Option<u32>,
) -> Option<u32> {
    let Some(i) = region_index(cpu, hdc, region) else {
        return Some(FALSE);
    };
    let mut params = vec![i];
    if let Some(brush) = brush {
        let Some(b) = index_of(cpu, hdc, brush) else {
            return Some(FALSE);
        };
        params.push(b);
    }
    emit(cpu, hdc, function, &params);
    Some(TRUE)
}

/// SelectObject into a metafile DC: the object it had, TRUE for a region
/// and 0 for a bitmap.
fn select(cpu: &mut Cpu, hdc: u32, handle: u32) -> Option<u32> {
    let kind = match gdi(cpu).get(handle).map(|o| &o.kind) {
        Some(Kind::Pen { .. }) => 0,
        Some(Kind::Brush { .. }) => 1,
        Some(Kind::Font { .. }) => 2,
        Some(Kind::Region { .. }) => return on_region(cpu, hdc, handle, SELECT_OBJECT, None),
        _ => return Some(0),
    };
    let Some(i) = index_of(cpu, hdc, handle) else {
        return Some(0);
    };
    emit(cpu, hdc, SELECT_OBJECT, &[i]);
    let m = recorder(cpu, hdc)?;
    Some(std::mem::replace(&mut m.selected[kind], handle))
}

/// SelectPalette into a metafile DC.
fn select_palette_into(cpu: &mut Cpu, hdc: u32, handle: u32) -> Option<u32> {
    let is_palette = matches!(
        gdi(cpu).get(handle).map(|o| &o.kind),
        Some(Kind::Palette { .. })
    );
    if !is_palette {
        return Some(0);
    }
    let i = index_of(cpu, hdc, handle)?;
    emit(cpu, hdc, 0x0234, &[i]);
    let m = recorder(cpu, hdc)?;
    Some(std::mem::replace(&mut m.selected[3], handle))
}

/// Escape(hdc, code, size, data, out): MFCOMMENT is recorded.
fn escape(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] != MFCOMMENT {
        return Some(0);
    }
    let size = args[2] & 0xFFFF;
    let data = read_bytes(cpu, args[3], size)?;
    let mut params = vec![low(args[1]), low(size)];
    params.extend(packed(&data));
    emit(cpu, args[0], 0x0626, &params);
    Some(TRUE)
}

/// For each function: what records it, on a metafile DC, in place of
/// `$api`.
macro_rules! recorded {
    ($($name:ident: $api:path => |$cpu:ident, $args:ident| $how:expr;)*) => {
        $(pub fn $name($cpu: &mut Cpu, $args: &[u32]) -> Option<u32> {
            if recording($cpu, $args[0]) {
                $how
            } else {
                $api($cpu, $args)
            }
        })*
    };
}

recorded! {
    get_device_caps: dc::get_device_caps => |cpu, a| {
        Some(if a[1] == TECHNOLOGY { DT_METAFILE } else { 0 })
    };
    select_object: dc::select_object => |cpu, a| select(cpu, a[0], a[1]);
    save_dc: dc::save_dc => |cpu, a| reversed(cpu, a, 0x001E);
    restore_dc: dc::restore_dc => |cpu, a| reversed(cpu, a, 0x0127);
    set_bk_color: dc::set_bk_color => |cpu, a| double(cpu, a, 0x0201);
    set_text_color: dc::set_text_color => |cpu, a| double(cpu, a, 0x0209);
    set_mapper_flags: dc::set_mapper_flags => |cpu, a| double(cpu, a, 0x0231);
    set_bk_mode: dc::set_bk_mode => |cpu, a| reversed(cpu, a, 0x0102);
    set_map_mode: dc::set_map_mode => |cpu, a| reversed(cpu, a, 0x0103);
    set_rop2: dc::set_rop2 => |cpu, a| reversed(cpu, a, 0x0104);
    set_poly_fill_mode: dc::set_poly_fill_mode => |cpu, a| reversed(cpu, a, 0x0106);
    set_stretch_blt_mode: dc::set_stretch_blt_mode => |cpu, a| reversed(cpu, a, 0x0107);
    set_text_character_extra: dc::set_text_character_extra => |cpu, a| reversed(cpu, a, 0x0108);
    set_text_align: dc::set_text_align => |cpu, a| reversed(cpu, a, 0x012E);
    set_text_justification: dc::set_text_justification => |cpu, a| reversed(cpu, a, 0x020A);
    set_window_org: dc::set_window_org_16 => |cpu, a| reversed_but_last(cpu, a, 0x020B);
    set_window_ext: dc::set_window_ext_16 => |cpu, a| reversed_but_last(cpu, a, 0x020C);
    set_viewport_org: dc::set_viewport_org_16 => |cpu, a| reversed_but_last(cpu, a, 0x020D);
    set_viewport_ext: dc::set_viewport_ext_16 => |cpu, a| reversed_but_last(cpu, a, 0x020E);
    offset_window_org: dc::offset_window_org_16 => |cpu, a| reversed_but_last(cpu, a, 0x020F);
    offset_viewport_org: dc::offset_viewport_org_16 => |cpu, a| {
        reversed_but_last(cpu, a, 0x0211)
    };
    scale_window_ext: dc::scale_window_ext_16 => |cpu, a| reversed_but_last(cpu, a, 0x0410);
    scale_viewport_ext: dc::scale_viewport_ext_16 => |cpu, a| reversed_but_last(cpu, a, 0x0412);
    select_clip_rgn: dc::select_clip_rgn => |cpu, a| {
        on_region(cpu, a[0], a[1], SELECT_OBJECT, None)
    };
    intersect_clip_rect: dc::intersect_clip_rect => |cpu, a| reversed(cpu, a, 0x0416);
    exclude_clip_rect: dc::exclude_clip_rect => |cpu, a| reversed(cpu, a, 0x0415);
    offset_clip_rgn: dc::offset_clip_rgn => |cpu, a| reversed(cpu, a, 0x0220);
    fill_rgn: draw::fill_rgn => |cpu, a| on_region(cpu, a[0], a[1], 0x0228, Some(a[2]));
    paint_rgn: draw::paint_rgn => |cpu, a| on_region(cpu, a[0], a[1], 0x012B, None);
    invert_rgn: draw::invert_rgn => |cpu, a| on_region(cpu, a[0], a[1], 0x012A, None);
    move_to: draw::move_to_ex => |cpu, a| reversed_but_last(cpu, a, 0x0214);
    line_to: draw::line_to => |cpu, a| reversed(cpu, a, 0x0213);
    rectangle: draw::rectangle => |cpu, a| reversed(cpu, a, 0x041B);
    round_rect: draw::round_rect => |cpu, a| reversed(cpu, a, 0x061C);
    ellipse: draw::ellipse => |cpu, a| reversed(cpu, a, 0x0418);
    arc: draw::arc => |cpu, a| reversed(cpu, a, 0x0817);
    chord: draw::chord => |cpu, a| reversed(cpu, a, 0x0830);
    pie: draw::pie => |cpu, a| reversed(cpu, a, 0x081A);
    polygon: draw::polygon => |cpu, a| points(cpu, a, 0x0324);
    polyline: draw::polyline => |cpu, a| points(cpu, a, 0x0325);
    poly_polygon: draw::poly_polygon => |cpu, a| polygons(cpu, a);
    pat_blt: draw::pat_blt_api => |cpu, a| {
        pat_blt_record(cpu, a[0], [a[1], a[2], a[3], a[4]].map(|v| v as i32), a[5]);
        Some(TRUE)
    };
    bit_blt: draw::bit_blt_api => |cpu, a| blt(cpu, a, 0x0940);
    stretch_blt: draw::stretch_blt_api => |cpu, a| blt(cpu, a, STRETCH_BLT);
    stretch_di_bits: bitmap::stretch_di_bits => |cpu, a| stretch_dib(cpu, a);
    set_di_bits_to_device: bitmap::set_di_bits_to_device => |cpu, a| dib_to_device(cpu, a);
    set_pixel: draw::set_pixel => |cpu, a| pixel(cpu, a);
    set_pixel_v: draw::set_pixel_v => |cpu, a| pixel(cpu, a);
    flood_fill: draw::flood_fill => |cpu, a| flood(cpu, a, 0);
    ext_flood_fill: draw::ext_flood_fill => |cpu, a| flood(cpu, a, a[4]);
    text_out: font::text_out => |cpu, a| text(cpu, a);
    text_out_w: font::text_out_w => |cpu, a| text_w(cpu, a);
    ext_text_out: font::ext_text_out => |cpu, a| ext_text_a(cpu, a);
    ext_text_out_w: font::ext_text_out_w => |cpu, a| ext_text_w(cpu, a);
    select_palette: palette::select_palette => |cpu, a| select_palette_into(cpu, a[0], a[1]);
    realize_palette: palette::realize_palette => |cpu, a| reversed(cpu, a, 0x0035);
    escape_api: print::escape_api => |cpu, a| escape(cpu, a);
    play_meta_file: metafile::play_meta_file => |cpu, a| play_into(cpu, a[0], a[1]);
}

/// DeleteObject: a metafile that has the object in its table gets a
/// record of it, but for a stock object, which isn't deleted. A metafile
/// DC stays, as DeleteDC leaves it.
pub fn delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let state = gdi(cpu);
    if state.get(handle).is_some_and(|o| o.stock) {
        return delete_object(cpu, args);
    }
    let mut holders = Vec::new();
    for hdc in state.metafile_dcs() {
        let Some(Kind::MetaDc { meta }) = state.get(hdc).map(|o| &o.kind) else {
            continue;
        };
        if hdc == handle {
            return Some(FALSE);
        }
        if let Some(i) = meta.objects.iter().position(|&h| h == handle && h != 0) {
            holders.push((hdc, i));
        }
    }
    for (hdc, i) in holders {
        emit(cpu, hdc, DELETE_OBJECT, &[i as u16]);
        if let Some(m) = recorder(cpu, hdc) {
            m.objects[i] = 0;
        }
    }
    // Windows 98 SE keeps a palette that a DC has, also once no DC has it,
    // until another DeleteObject (fixtures/probe-background-palette, "a
    // memory DC has it, then DeleteDC").
    if gdi(cpu).palette(handle).is_some() && dc::selected_anywhere(gdi(cpu), handle) {
        return Some(super::TRUE);
    }
    delete_object(cpu, args)
}

/// PlayMetaFile into a metafile DC: the other metafile's records, with
/// its objects' places changed for this one's.
fn play_into(cpu: &mut Cpu, hdc: u32, handle: u32) -> Option<u32> {
    let Some(data) = metafile::metafile(cpu, handle) else {
        return Some(FALSE);
    };
    play_data_into(cpu, hdc, &data)
}

/// Play a Win16 metafile in a DC the caller has validated.
pub(crate) fn play_meta_file_data(cpu: &mut Cpu, hdc: u32, data: &[u8]) -> Option<u32> {
    if recording(cpu, hdc) {
        play_data_into(cpu, hdc, data)
    } else {
        metafile::play_meta_file_data(cpu, hdc, data)
    }
}

fn play_data_into(cpu: &mut Cpu, hdc: u32, data: &[u8]) -> Option<u32> {
    let mut places: Vec<Option<u16>> = Vec::new();
    for (function, mut params) in metafile::records(data) {
        let indices = match function {
            // The records that make an object.
            0x02FA | 0x02FB | 0x02FC | 0x00F7 | 0x01F9 | 0x0142 | CREATE_REGION => {
                let i = place(cpu, hdc, UNNAMED);
                match places.iter().position(Option::is_none) {
                    Some(free) => places[free] = Some(i),
                    None => places.push(Some(i)),
                }
                0
            }
            SELECT_OBJECT | DELETE_OBJECT | 0x0234 | 0x012A | 0x012B => 1,
            0x0228 | 0x0429 => 2,
            _ => 0,
        };
        for p in params.iter_mut().take(indices) {
            let old = *p as usize;
            let Some(&Some(new)) = places.get(old) else {
                continue;
            };
            *p = new;
            if function == DELETE_OBJECT {
                places[old] = None;
                if let Some(m) = recorder(cpu, hdc) {
                    m.objects[new as usize] = 0;
                }
            }
        }
        emit(cpu, hdc, function, &params);
    }
    Some(TRUE)
}

/// USER32's FillRect and InvertRect on a metafile DC, for the logical
/// rectangles `rects`: (x, y, width, height). The brush, if there is
/// one, is selected and the old one put back.
pub fn fill(cpu: &mut Cpu, hdc: u32, rects: &[[i32; 4]], brush: Option<u32>) -> bool {
    let old = brush.and_then(|b| select(cpu, hdc, b));
    if brush.is_some() && old.unwrap_or(0) == 0 {
        return false;
    }
    let rop = if brush.is_some() { PATCOPY } else { DSTINVERT };
    for &r in rects {
        pat_blt_record(cpu, hdc, r, rop);
    }
    if let Some(old) = old {
        select(cpu, hdc, old);
    }
    true
}

/// CreateMetaFileA(name): a DC that records into memory, or for a file
/// of that name, which is made now.
pub fn create_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let mut file = String::new();
    if args[0] != 0 {
        let name = crate::win32::user32::string_at(cpu, args[0])?;
        file = files::full_path(cpu, &name);
        if files::write_whole(cpu, &file, &[]).is_err() {
            return Some(0);
        }
    }
    let state = gdi(cpu);
    let selected = [
        state.stock(super::BLACK_PEN),
        state.stock(super::WHITE_BRUSH),
        state.stock(super::SYSTEM_FONT),
        state.stock(super::DEFAULT_PALETTE),
    ];
    let meta = MetaDc {
        longest: END,
        selected,
        file,
        ..MetaDc::default()
    };
    let handle = add(cpu, Kind::MetaDc { meta });
    gdi(cpu).metafile_dc_made(handle);
    Some(handle)
}

/// CloseMetaFile(hdc): the metafile of what the DC recorded, whose DC
/// goes; 0 for any other handle, with no error.
pub fn close_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(meta) = recorder(cpu, args[0]).map(std::mem::take) else {
        return Some(0);
    };
    super::delete_object_now(cpu, args[0]);
    let mut data: Vec<u8> = Vec::with_capacity(HEADER + meta.data.len() + 6);
    data.extend([1, 0, 9, 0, 0, 3]);
    let words = (HEADER + meta.data.len()) as u32 / 2 + END;
    data.extend(words.to_le_bytes());
    data.extend((meta.objects.len() as u16).to_le_bytes());
    data.extend(meta.longest.to_le_bytes());
    data.extend([0, 0]);
    data.extend(&meta.data);
    data.extend(END.to_le_bytes());
    data.extend([0, 0]);
    if !meta.file.is_empty() && files::write_whole(cpu, &meta.file, &data).is_err() {
        return Some(0);
    }
    Some(add(cpu, Kind::MetaFile { data }))
}

/// CopyMetaFileA(metafile, name): a copy in memory, or in the file; 0
/// for a deleted metafile and for a file that can't be made, with no
/// error.
pub fn copy_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(data) = metafile::metafile(cpu, args[0]) else {
        return Some(0);
    };
    if args[1] != 0 {
        let name = crate::win32::user32::string_at(cpu, args[1])?;
        if files::write_whole(cpu, &name, &data).is_err() {
            return Some(0);
        }
    }
    Some(add(cpu, Kind::MetaFile { data }))
}

/// CreateEnhMetaFileA(reference, name, frame, description): fails, since
/// calls aren't recorded as an enhanced metafile's yet (#4197). Visual
/// Basic 5 asks for one when a window with a UserControl closes, and goes
/// on without it. Windows 98 SE gives a DC (`fixtures/probe-metafile-record`),
/// so the error is our choice.
pub fn create_enh_meta_file(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    crate::win32::log_stand_in(
        cpu,
        "GDI32.DLL",
        "CreateEnhMetaFileA",
        "records no metafile and fails",
    );
    set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
    Some(0)
}

/// CloseEnhMetaFile(hdc): 0 with no error for a handle that isn't an
/// enhanced metafile's DC. CreateEnhMetaFileA makes none, so none is.
pub fn close_enh_meta_file(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// GetEnhMetaFilePaletteEntries(metafile, count, entries): the first of
/// the palette its end record has, or without a buffer how many it has.
pub fn get_enh_meta_file_palette_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, count, at] = args else {
        unreachable!()
    };
    let Some(entries) = super::emf::palette_entries(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(u32::MAX);
    };
    if at == 0 {
        return Some(entries.len() as u32);
    }
    let n = entries.len().min(count as usize);
    cpu.bus.guest_write_bytes(at, entries[..n].as_flattened());
    (!cpu.bus.guest_faulted()).then_some(n as u32)
}
