//! The records of a metafile DC's calls. They are Windows 98 SE's, from
//! fixtures/probe-metafile-record/results-win98se-86box.txt, whose calls
//! these are.

use super::emf_tests::Machine;
use super::metafile::records;

/// Metafile functions of one record each, with the call's arguments
/// after the DC and the words of the record.
type Case = (&'static str, &'static [u32], u16, &'static [u16]);

const CALLS: &[Case] = &[
    ("SetMapMode", &[8], 0x0103, &[8]),
    ("SetWindowOrgEx", &[5, 6, 0], 0x020B, &[6, 5]),
    ("SetWindowExtEx", &[100, 200, 0], 0x020C, &[200, 100]),
    ("SetViewportOrgEx", &[7, 8, 0], 0x020D, &[8, 7]),
    ("SetViewportExtEx", &[300, 400, 0], 0x020E, &[400, 300]),
    ("OffsetWindowOrgEx", &[1, 2, 0], 0x020F, &[2, 1]),
    ("OffsetViewportOrgEx", &[1, 2, 0], 0x0211, &[2, 1]),
    ("ScaleWindowExtEx", &[1, 2, 3, 4, 0], 0x0410, &[4, 3, 2, 1]),
    (
        "ScaleViewportExtEx",
        &[1, 2, 3, 4, 0],
        0x0412,
        &[4, 3, 2, 1],
    ),
    ("SaveDC", &[], 0x001E, &[]),
    ("RestoreDC", &[u32::MAX], 0x0127, &[0xFFFF]),
    ("SetBkMode", &[1], 0x0102, &[1]),
    ("SetBkColor", &[0x11_2233], 0x0201, &[0x2233, 0x11]),
    ("SetTextColor", &[0x44_5566], 0x0209, &[0x5566, 0x44]),
    ("SetTextAlign", &[6], 0x012E, &[6]),
    ("SetROP2", &[7], 0x0104, &[7]),
    ("SetPolyFillMode", &[2], 0x0106, &[2]),
    ("SetStretchBltMode", &[3], 0x0107, &[3]),
    ("SetTextCharacterExtra", &[2], 0x0108, &[2]),
    ("SetTextJustification", &[10, 2], 0x020A, &[2, 10]),
    ("SetMapperFlags", &[1], 0x0231, &[1, 0]),
    ("MoveToEx", &[11, 12, 0], 0x0214, &[12, 11]),
    ("LineTo", &[13, 14], 0x0213, &[14, 13]),
    ("Rectangle", &[1, 2, 30, 40], 0x041B, &[40, 30, 2, 1]),
    (
        "RoundRect",
        &[1, 2, 30, 40, 5, 6],
        0x061C,
        &[6, 5, 40, 30, 2, 1],
    ),
    ("Ellipse", &[1, 2, 30, 40], 0x0418, &[40, 30, 2, 1]),
    (
        "Arc",
        &[1, 2, 30, 40, 5, 6, 7, 8],
        0x0817,
        &[8, 7, 6, 5, 40, 30, 2, 1],
    ),
    (
        "PatBlt",
        &[1, 2, 30, 40, 0x00F0_0021],
        0x061D,
        &[0x21, 0xF0, 40, 30, 2, 1],
    ),
    (
        "BitBlt",
        &[1, 2, 4, 2, 0, 0, 0, 0x42],
        0x0940,
        &[0x42, 0, 0, 0, 0, 2, 4, 2, 1],
    ),
    (
        "SetPixel",
        &[1, 2, 0x77_8899],
        0x041F,
        &[0x8899, 0x77, 2, 1],
    ),
    (
        "IntersectClipRect",
        &[1, 2, 30, 40],
        0x0416,
        &[40, 30, 2, 1],
    ),
    ("ExcludeClipRect", &[1, 2, 30, 40], 0x0415, &[40, 30, 2, 1]),
    ("OffsetClipRgn", &[1, 2], 0x0220, &[2, 1]),
    ("RealizePalette", &[], 0x0035, &[]),
];

/// The bytes of the metafile `handle`.
fn bits(m: &mut Machine, handle: u32) -> Vec<u8> {
    let size = m.call("GetMetaFileBitsEx", &[handle, 0, 0]);
    let at = m.words(0x8000, &[]);
    assert_eq!(m.call("GetMetaFileBitsEx", &[handle, size, at]), size);
    let mut data = vec![0; size as usize];
    m.cpu.bus.guest_read_bytes(at, &mut data);
    data
}

/// Close the metafile DC: its records.
fn close(m: &mut Machine, hdc: u32) -> Vec<(u16, Vec<u16>)> {
    let handle = m.call("CloseMetaFile", &[hdc]);
    assert_ne!(handle, 0);
    assert_eq!(m.call("GetObjectType", &[handle]), super::OBJ_METAFILE);
    let data = bits(m, handle);
    // The header's length in words is the metafile's.
    let words = u32::from_le_bytes([data[6], data[7], data[8], data[9]]);
    assert_eq!(2 * words as usize, data.len());
    records(&data)
}

#[test]
fn calls_on_a_metafile_dc_are_recorded() {
    let mut m = Machine::new("record-calls");
    for &(name, args, function, words) in CALLS {
        let hdc = m.call("CreateMetaFileA", &[0]);
        let mut all = vec![hdc];
        all.extend(args);
        assert_eq!(m.call(name, &all), 1, "{name}");
        assert_eq!(close(&mut m, hdc), [(function, words.to_vec())], "{name}");
    }
}

/// StretchBlt needs a source DC for an operation that has no source, too:
/// without one it fails and leaves no record, so that the metafile draws
/// nothing there, as on Windows 98 SE ("record: StretchBlt without a source
/// DC" in fixtures/probe-patblt-negative). BitBlt without one is recorded
/// (`CALLS`).
#[test]
fn a_stretch_blt_without_a_source_dc_makes_no_record() {
    let mut m = Machine::new("record-stretch");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let args = [hdc, 1, 2, 4, 2, 0, 0, 0, 4, 2, 0x42];
    assert_eq!(m.call("StretchBlt", &args), 0);
    assert_eq!(close(&mut m, hdc), []);
}

/// An operation that has no source records the bitmap of a source DC all
/// the same, and plays by it, as on Windows 98 SE ("record" in
/// fixtures/probe-patblt-negative): a stretch from past the bitmap draws
/// nothing.
#[test]
fn a_fill_with_a_source_dc_records_its_bitmap() {
    let mut m = Machine::new("record-fill");
    let memory = m.call("CreateCompatibleDC", &[0]);
    let bm = m.call("CreateBitmap", &[12, 8, 1, 1, 0]);
    m.call("SelectObject", &[memory, bm]);
    let target = m.call("CreateCompatibleDC", &[0]);
    let bm = m.call("CreateBitmap", &[12, 8, 1, 1, 0]);
    m.call("SelectObject", &[target, bm]);
    // The records of a call on a metafile DC, and whether they draw at 4,3.
    let mut play = |name: &str, args: &[u32]| {
        let hdc = m.call("CreateMetaFileA", &[0]);
        let mut all = vec![hdc];
        all.extend(args);
        assert_eq!(m.call(name, &all), 1, "{name}");
        let mf = m.call("CloseMetaFile", &[hdc]);
        m.call("PatBlt", &[target, 0, 0, 12, 8, 0x00FF_0062]);
        assert_eq!(m.call("PlayMetaFile", &[target, mf]), 1);
        let drawn = m.call("GetPixel", &[target, 4, 3]) == 0;
        (records(&bits(&mut m, mf)), drawn)
    };
    let (made, drawn) = play("BitBlt", &[4, 3, 3, 2, memory, 5, 5, 0x42]);
    assert_eq!(made[0].0, 0x0940);
    assert_eq!(made[0].1[..9], [0x42, 0, 5, 5, 2, 3, 3, 4, 40]);
    assert!(drawn);
    let (made, drawn) = play("StretchBlt", &[4, 3, 3, 2, memory, 5, 4, 6, 4, 0x42]);
    assert_eq!(made[0].0, 0x0B41);
    assert_eq!(made[0].1[..11], [0x42, 0, 4, 6, 4, 5, 2, 3, 3, 4, 40]);
    assert!(drawn);
    let (_, drawn) = play("StretchBlt", &[4, 3, 3, 2, memory, 11, 7, 6, 4, 0x42]);
    assert!(!drawn);
}

#[test]
fn a_metafile_dc_is_its_own_kind_of_dc() {
    let mut m = Machine::new("record-dc");
    let hdc = m.call("CreateMetaFileA", &[0]);
    assert_eq!(m.call("GetObjectType", &[hdc]), 4);
    assert_eq!(m.call("GetDeviceCaps", &[hdc, 2]), 5);
    assert_eq!(m.call("GetDeviceCaps", &[hdc, 8]), 0);
    assert_eq!(m.call("GetMapMode", &[hdc]), 0);
    assert_eq!(m.call("CreateCompatibleDC", &[hdc]), 0);
    // DeleteDC leaves it.
    assert_eq!(m.call("DeleteDC", &[hdc]), 0);
    assert_eq!(m.call("GetObjectType", &[hdc]), 4);
    assert_eq!(close(&mut m, hdc), []);
    assert_eq!(m.call("CloseMetaFile", &[hdc]), 0);
    let memory = m.hdc;
    assert_eq!(m.call("CloseMetaFile", &[memory]), 0);
}

/// Objects get their record when they are first selected, keep their
/// place, and leave it when they are deleted ("a pen deleted, then
/// another").
#[test]
fn objects_take_places_in_the_metafile() {
    let mut m = Machine::new("record-objects");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let gone = m.call("CreatePen", &[0, 1, 1]);
    let next = m.call("CreatePen", &[1, 0, 2]);
    let black = m.call("GetStockObject", &[super::BLACK_PEN]);
    assert_eq!(m.call("SelectObject", &[hdc, gone]), black);
    assert_eq!(m.call("SelectObject", &[hdc, black]), gone);
    m.call("DeleteObject", &[gone]);
    m.call("SelectObject", &[hdc, next]);
    m.call("SelectObject", &[hdc, black]);
    m.call("DeleteObject", &[next]);
    let pen = |style, width, color| (0x02FA, vec![style, width, 0, color, 0, 0]);
    let select = |i| (0x012D, vec![i]);
    assert_eq!(
        close(&mut m, hdc),
        [
            pen(0, 1, 1),
            select(0),
            pen(0, 0, 0),
            select(1),
            (0x01F0, vec![0]),
            pen(1, 0, 2),
            select(0),
            select(1),
            (0x01F0, vec![0]),
        ]
    );
}

/// "old values" and "a stock pen selected, deleted" in the probe's log.
#[test]
fn old_values_are_1_and_0_and_a_stock_object_keeps_its_place() {
    let mut m = Machine::new("record-old");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let calls: [(&str, &[u32]); 9] = [
        ("SetWindowOrgEx", &[5, 6]),
        ("SetViewportOrgEx", &[5, 6]),
        ("SetWindowExtEx", &[50, 60]),
        ("SetViewportExtEx", &[50, 60]),
        ("OffsetWindowOrgEx", &[1, 2]),
        ("OffsetViewportOrgEx", &[1, 2]),
        ("ScaleWindowExtEx", &[1, 2, 3, 4]),
        ("ScaleViewportExtEx", &[1, 2, 3, 4]),
        ("MoveToEx", &[11, 12]),
    ];
    for (name, args) in calls {
        let old = m.words(0x7000, &[u32::MAX; 2]);
        let all = [&[hdc], args, &[old]].concat();
        assert_eq!(m.call(name, &all), 1, "{name}");
        let written = [0, 4].map(|i| m.cpu.bus.guest_read_32(old + i));
        assert_eq!(written, [1, 0], "{name}");
    }
    close(&mut m, hdc);

    let hdc = m.call("CreateMetaFileA", &[0]);
    let white = m.call("GetStockObject", &[super::WHITE_PEN]);
    m.call("SelectObject", &[hdc, white]);
    assert_eq!(m.call("DeleteObject", &[white]), 1);
    m.call("SelectObject", &[hdc, white]);
    let pen = (0x02FA, vec![0, 0, 0, 0xFFFF, 0xFF, 0]);
    let select = (0x012D, vec![0]);
    assert_eq!(close(&mut m, hdc), [pen, select.clone(), select]);
}

/// PlayMetaFile gives the DC its clip region back ("SelectClipRgn" and
/// the other clipping calls under "each call played").
#[test]
fn playing_leaves_the_clip_region_as_it_was() {
    let mut m = Machine::new("record-clip");
    let screen = m.hdc;
    let hdc = m.call("CreateMetaFileA", &[0]);
    let region = m.call("CreateRectRgn", &[5, 6, 70, 80]);
    m.call("SelectClipRgn", &[hdc, region]);
    m.call("OffsetClipRgn", &[hdc, 1, 2]);
    m.call("PatBlt", &[hdc, 0, 0, 90, 90, 0x42]);
    let metafile = m.call("CloseMetaFile", &[hdc]);
    m.clear();
    m.call("IntersectClipRect", &[screen, 1, 1, 127, 99]);
    m.call("PlayMetaFile", &[screen, metafile]);
    // Black in the metafile's region alone, which ends at 71, 82.
    assert_eq!(m.call("GetPixel", &[screen, 70, 81]), 0);
    assert_eq!(m.call("GetPixel", &[screen, 72, 81]), 0xFF_FFFF);
    let rect = m.words(0x7000, &[0; 4]);
    m.call("GetClipBox", &[screen, rect]);
    let now = [0, 4, 8, 12].map(|i| m.cpu.bus.guest_read_32(rect + i));
    assert_eq!(now, [1, 1, 127, 99]);
}

/// The records that make a hatched brush and a font ("a pen, three
/// brushes, a font and the pen again"). The font's last word is what
/// Windows 98 SE's memory had.
#[test]
fn a_hatched_brush_and_a_font_are_recorded_as_16_bit_structures() {
    let mut m = Machine::new("record-font");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let brush = m.call("CreateHatchBrush", &[4, 0x0A_0B0C]);
    m.call("SelectObject", &[hdc, brush]);
    let mut log = [0u32; 15];
    log[0] = -12i32 as u32;
    log[4] = 700;
    log[5] = 1;
    log[7..9].copy_from_slice(&[u32::from_le_bytes(*b"Aria"), b'l' as u32]);
    let log = m.words(0x7000, &log);
    let font = m.call("CreateFontIndirectA", &[log]);
    m.call("SelectObject", &[hdc, font]);
    let made: Vec<_> = close(&mut m, hdc)
        .into_iter()
        .filter(|r| r.0 & 0xFF >= 0xFA)
        .collect();
    let font = vec![0xFFF4, 0, 0, 0, 700, 1, 0, 0, 0, 0x7241, 0x6169, 0x006C, 0];
    assert_eq!(made, [(0x02FC, vec![2, 0x0B0C, 0x0A, 4]), (0x02FB, font)]);
}

/// "PolyPolygon" and "PolyPolygon of closed polygons": each polygon ends
/// with its first point.
#[test]
fn polygons_are_closed_in_the_record() {
    let mut m = Machine::new("record-polygons");
    let points = [1, 2, 30, 4, 5, 60, 7, 8, 90, 91];
    let closed = [1, 2, 30, 4, 5, 60, 1, 2, 7, 8, 90, 91, 7, 8];
    let words: Vec<u16> = [2, 4, 3]
        .into_iter()
        .chain(closed.map(|v| v as u16))
        .collect();
    for (points, counts) in [(&points[..], [3, 2]), (&closed[..], [4, 3])] {
        let hdc = m.call("CreateMetaFileA", &[0]);
        let points = m.words(0x7000, points);
        let counts = m.words(0x7100, &counts);
        assert_eq!(m.call("PolyPolygon", &[hdc, points, counts, 2]), 1);
        assert_eq!(close(&mut m, hdc), [(0x0538, words.clone())]);
    }
}

/// PaintRgn's region: its bounds and scans, in Windows 98 SE's words but
/// for the count and the four after the end, which hold what its memory
/// had.
#[test]
fn a_region_is_recorded_with_its_scans() {
    let mut m = Machine::new("record-region");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let region = m.call("CreateRectRgn", &[5, 6, 70, 80]);
    assert_eq!(m.call("PaintRgn", &[hdc, region]), 1);
    let mut words = vec![0, 6, 0, 0, 42, 1, 2, 5, 6, 70, 80, 2, 6, 80, 5, 70, 2];
    words.extend([0; 4]);
    assert_eq!(close(&mut m, hdc), [(0x06FF, words), (0x012B, vec![0])]);
}

/// Text, with the string's bytes after its length, an odd one's padded.
#[test]
fn text_is_recorded_as_bytes() {
    let mut m = Machine::new("record-text");
    let hdc = m.call("CreateMetaFileA", &[0]);
    let text = m.words(0x100, &[u32::from_le_bytes(*b"Odd\0")]);
    let rect = m.words(0x110, &[3, 4, 50, 60]);
    let dx = m.words(0x120, &[9, 10, 11]);
    assert_eq!(m.call("TextOutA", &[hdc, 1, 2, text, 3]), 1);
    assert_eq!(m.call("ExtTextOutA", &[hdc, 1, 2, 6, rect, text, 3, dx]), 1);
    assert_eq!(
        close(&mut m, hdc),
        [
            (0x0521, vec![3, 0x644F, 0x64, 2, 1]),
            (
                0x0A32,
                vec![2, 1, 3, 6, 3, 4, 50, 60, 0x644F, 0x64, 9, 10, 11]
            ),
        ]
    );
}

/// A recorded drawing plays back as it was drawn, a memory DC's bitmap
/// and a pattern of bits among it.
#[test]
fn a_recorded_metafile_draws_what_was_recorded() {
    let mut m = Machine::new("record-play");
    let screen = m.hdc;
    let memory = m.call("CreateCompatibleDC", &[0]);
    let dots = m.words(0x100, &[0x0000_0050]);
    let bitmap = m.call("CreateBitmap", &[4, 1, 1, 1, dots]);
    m.call("SelectObject", &[memory, bitmap]);
    let brush = m.call("CreateSolidBrush", &[0x00_00FF]);
    let mut shots = Vec::new();
    for recorded in [false, true] {
        m.clear();
        let hdc = if recorded {
            m.call("CreateMetaFileA", &[0])
        } else {
            screen
        };
        let old = m.call("SelectObject", &[hdc, brush]);
        m.call("Rectangle", &[hdc, 10, 10, 30, 20]);
        m.call("BitBlt", &[hdc, 40, 40, 4, 1, memory, 0, 0, 0x00CC_0020]);
        m.call("SelectObject", &[hdc, old]);
        if recorded {
            let metafile = m.call("CloseMetaFile", &[hdc]);
            assert_eq!(m.call("PlayMetaFile", &[screen, metafile]), 1);
        }
        let mut pixels = Vec::new();
        for (x, y) in (0..50).flat_map(|y| (0..50).map(move |x| (x, y))) {
            pixels.push(m.call("GetPixel", &[screen, x, y]));
        }
        shots.push(pixels);
    }
    assert!(shots[0].contains(&0xFF) && shots[0][40 * 50 + 40] != shots[0][40 * 50 + 41]);
    assert_eq!(shots[0], shots[1]);
}

/// Drawing calls draw the same through a metafile. 98 SE's own drawing of
/// the records is in the probe's log ("each call played").
#[test]
fn each_drawing_call_plays_back_as_it_draws() {
    type Draw = fn(&mut Machine, u32);
    const DRAWINGS: &[(&str, Draw)] = &[
        ("RoundRect", |m, dc| {
            m.call("RoundRect", &[dc, 5, 6, 60, 70, 20, 30]);
        }),
        ("Arc", |m, dc| {
            m.call("Arc", &[dc, 5, 6, 60, 70, 60, 30, 10, 70]);
        }),
        ("Chord", |m, dc| {
            m.call("Chord", &[dc, 5, 6, 60, 70, 60, 30, 10, 70]);
        }),
        ("Pie", |m, dc| {
            m.call("Pie", &[dc, 5, 6, 60, 70, 60, 30, 10, 70]);
        }),
        ("PolyPolygon", |m, dc| {
            let points = m.words(
                0x3000,
                &[5, 6, 60, 8, 30, 70, 5, 6, 20, 9, 70, 40, 9, 50, 20, 9],
            );
            let counts = m.words(0x3100, &[4, 4]);
            m.call("PolyPolygon", &[dc, points, counts, 2]);
        }),
        ("SetPixel", |m, dc| {
            m.call("SetPixel", &[dc, 9, 11, 0x12_3456]);
        }),
        ("ExtFloodFill", |m, dc| {
            m.call("Rectangle", &[dc, 5, 5, 50, 50]);
            let brush = m.call("CreateSolidBrush", &[0x00_FF00]);
            m.call("SelectObject", &[dc, brush]);
            m.call("ExtFloodFill", &[dc, 60, 60, 0xFF_FFFF, 1]);
        }),
        ("SetDIBitsToDevice", |m, dc| {
            let info = m.words(0x3000, &[40, 2, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0]);
            let bits = m.words(0x3100, &[0x3040_5060, 0x7080, 0x1122_3344, 0x5566]);
            m.call(
                "SetDIBitsToDevice",
                &[dc, 7, 9, 2, 2, 0, 0, 0, 2, bits, info, 0],
            );
        }),
        ("regions", |m, dc| {
            let region = m.call("CreateEllipticRgn", &[5, 5, 60, 40]);
            let brush = m.call("CreateSolidBrush", &[0xFF_0000]);
            m.call("FillRgn", &[dc, region, brush]);
            m.call("OffsetRgn", &[region, 9, 20]);
            m.call("InvertRgn", &[dc, region]);
            m.call("OffsetRgn", &[region, 9, 20]);
            m.call("SelectObject", &[dc, brush]);
            m.call("PaintRgn", &[dc, region]);
        }),
        ("clipping", |m, dc| {
            let region = m.call("CreateEllipticRgn", &[5, 5, 60, 40]);
            m.call("SelectClipRgn", &[dc, region]);
            m.call("OffsetClipRgn", &[dc, 3, 4]);
            m.call("ExcludeClipRect", &[dc, 20, 20, 30, 30]);
            m.call("IntersectClipRect", &[dc, 10, 10, 50, 50]);
            m.call("PatBlt", &[dc, 0, 0, 80, 80, 0x42]);
        }),
        ("mapping", |m, dc| {
            m.call("SetMapMode", &[dc, 8]);
            m.call("SetWindowExtEx", &[dc, 100, 100, 0]);
            m.call("SetViewportExtEx", &[dc, 200, 100, 0]);
            m.call("ScaleWindowExtEx", &[dc, 3, 2, 1, 1, 0]);
            m.call("ScaleViewportExtEx", &[dc, 1, 1, 3, 2, 0]);
            m.call("OffsetWindowOrgEx", &[dc, 2, 3, 0]);
            m.call("OffsetViewportOrgEx", &[dc, 11, 17, 0]);
            m.call("PatBlt", &[dc, 5, 5, 30, 40, 0x42]);
        }),
        ("BitBlt without a source", |m, dc| {
            m.call("BitBlt", &[dc, 5, 6, 20, 30, 0, 0, 0, 0x42]);
        }),
        // The source DC it needs all the same has its own 1 by 1 bitmap.
        ("StretchBlt that reads no source", |m, dc| {
            let memory = m.call("CreateCompatibleDC", &[0]);
            m.call("StretchBlt", &[dc, 40, 6, 20, 30, memory, 0, 0, 1, 1, 0x42]);
            m.call("DeleteDC", &[memory]);
        }),
        ("a pattern", |m, dc| {
            let dots = m.words(
                0x3000,
                &[0x0033_0055, 0x00CC_00AA, 0x000F_00F0, 0x00FF_0001],
            );
            let bitmap = m.call("CreateBitmap", &[8, 8, 1, 1, dots]);
            let brush = m.call("CreatePatternBrush", &[bitmap]);
            m.call("SelectObject", &[dc, brush]);
            m.call("PatBlt", &[dc, 5, 6, 40, 30, 0xF0_0021]);
        }),
        ("text", |m, dc| {
            let text = m.words(0x3000, &[u32::from_le_bytes(*b"Odd\0")]);
            let dx = m.words(0x3010, &[19, 30, 11]);
            m.call("ExtTextOutA", &[dc, 5, 6, 0, 0, text, 3, dx]);
            m.call("SetTextCharacterExtra", &[dc, 5]);
            m.call("TextOutA", &[dc, 5, 40, text, 3]);
        }),
    ];
    let mut m = Machine::new("record-each");
    let screen = m.hdc;
    for &(name, draw) in DRAWINGS {
        let shots = [false, true].map(|recorded| {
            m.clear();
            m.call("SaveDC", &[screen]);
            if recorded {
                let hdc = m.call("CreateMetaFileA", &[0]);
                draw(&mut m, hdc);
                let metafile = m.call("CloseMetaFile", &[hdc]);
                assert_eq!(m.call("PlayMetaFile", &[screen, metafile]), 1);
            } else {
                draw(&mut m, screen);
            }
            m.call("RestoreDC", &[screen, u32::MAX]);
            m.picture()
        });
        assert!(shots[0].iter().any(|&b| b != 0xFF), "{name} drew nothing");
        assert!(shots[0] == shots[1], "{name} plays differently");
    }
}

/// A pattern brush whose DIB has no pixels makes no object, and what is
/// drawn with it doesn't stop the emulator. A file can hold such a record.
#[test]
fn a_pattern_without_pixels_makes_no_brush() {
    let mut m = Machine::new("record-no-pattern");
    let screen = m.hdc;
    for (width, height) in [(0, 8), (8, 0)] {
        let dib = [
            40, 0, width, 0, height, 0, 1, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut pattern = vec![5, 0];
        pattern.extend(dib);
        let mut data = vec![1u16, 9, 0x300, 0, 0, 1, 25, 0, 0];
        let records: [(u16, &[u16]); 4] = [
            (0x0142, &pattern),
            (0x012D, &[0]),
            (0x061D, &[0x21, 0xF0, 9, 9, 0, 0]),
            (0, &[]),
        ];
        for (function, params) in records {
            data.extend([3 + params.len() as u16, 0, function]);
            data.extend(params);
        }
        data[3] = data.len() as u16;
        let at = m.words(0x3000, &[]);
        let bytes: Vec<u8> = data.iter().flat_map(|w| w.to_le_bytes()).collect();
        m.cpu.bus.guest_write_bytes(at, &bytes);
        let metafile = m.call("SetMetaFileBitsEx", &[bytes.len() as u32, at]);
        assert_ne!(metafile, 0);
        assert_eq!(m.call("PlayMetaFile", &[screen, metafile]), 1);
    }
}

/// CopyMetaFileA gives another handle for the same bytes, and 0 for a
/// deleted metafile; CreateMetaFileA in a folder that isn't there fails.
#[test]
fn metafiles_are_copied_in_memory_and_to_files() {
    let mut m = Machine::new("record-copy");
    let name = m.words(0x100, &[u32::from_le_bytes(*b"A.WM"), 0x46]);
    let hdc = m.call("CreateMetaFileA", &[name]);
    m.call("Rectangle", &[hdc, 1, 2, 3, 4]);
    let made = m.call("CloseMetaFile", &[hdc]);
    let data = bits(&mut m, made);
    let dir = crate::test_dir::path("emf-record-copy");
    assert_eq!(std::fs::read(dir.join("A.WMF")).unwrap(), data);
    let copy = m.call("CopyMetaFileA", &[made, 0]);
    assert!(copy != 0 && copy != made);
    assert_eq!(bits(&mut m, copy), data);
    m.call("DeleteMetaFile", &[made]);
    assert_eq!(m.call("CopyMetaFileA", &[made, 0]), 0);
    let missing = m.words(0x100, &[u32::from_le_bytes(*b"NO\\A"), 0]);
    assert_eq!(m.call("CreateMetaFileA", &[missing]), 0);
}
