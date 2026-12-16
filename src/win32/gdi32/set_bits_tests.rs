//! Where SetDIBits puts a DIB's rows in a bitmap, and what it returns,
//! as Windows 98 SE did in fixtures/probe-gdi-upload's rows.c: a DIB of
//! 64x40 at a 32-bit desktop, each of its rows in its own colour.

use super::*;
use crate::config::DesktopDepth;
use crate::win32::user32::paint::get_dc;

/// Guest memory for the header and the bits.
const INFO: u32 = 0x0008_0000;
const BITS: u32 = 0x0010_0000;

/// The index of the colour that marks a row SetDIBits left alone.
const UNTOUCHED: u8 = 200;

const BI_RLE8: u32 = 1;

fn machine() -> (Box<Cpu>, u32) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.desktop_depth = DesktopDepth::TrueColor32;
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    (cpu, screen)
}

/// A BITMAPINFO at INFO of `width` x `height` (negative for top down)
/// whose entry i is blue i, and `bits` at BITS.
fn put(cpu: &mut Cpu, width: i32, height: i32, compression: u32, bits: &[u8]) {
    let header = [
        40,
        width as u32,
        height as u32,
        1 | 8 << 16,
        compression,
        bits.len() as u32,
        0,
        0,
        0,
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    for i in 0..256u32 {
        cpu.bus
            .guest_write_32(INFO + 40 + 4 * i, i | (255 - i) << 16);
    }
    cpu.bus.guest_write_bytes(BITS, bits);
}

/// 8-bit bits of 64 by `rows`, each row the index of where it is in them.
fn raw(rows: u32) -> Vec<u8> {
    (0..rows).flat_map(|r| [r as u8; 64]).collect()
}

/// RLE8 codes of 64 by `rows`, each row the index of where it is in them.
fn rle(rows: u32) -> Vec<u8> {
    let mut codes = Vec::new();
    for r in 0..rows {
        codes.extend_from_slice(&[64, r as u8, 0, 0]);
    }
    codes.extend_from_slice(&[0, 1]);
    codes
}

/// A compatible bitmap of 64 x `height` in a memory DC, every pixel
/// UNTOUCHED.
fn target(cpu: &mut Cpu, screen: u32, width: u32, height: u32) -> (u32, u32) {
    let bitmap = bitmap::create_compatible_bitmap(cpu, &[screen, width, height]).unwrap();
    put(
        cpu,
        width as i32,
        height as i32,
        0,
        &vec![UNTOUCHED; (width * height) as usize],
    );
    bitmap::set_di_bits(cpu, &[screen, bitmap, 0, height, BITS, INFO, 0]);
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    (bitmap, mem)
}

/// The bitmap's rows from its top, as rows.c's log gives them: the row
/// of the bits each came from, `.` for one left alone.
fn rows(cpu: &mut Cpu, mem: u32, bitmap: u32, height: u32) -> String {
    let old = dc::select_object(cpu, &[mem, bitmap]).unwrap();
    let mut out = Vec::new();
    for y in 0..height {
        let c = draw::get_pixel(cpu, &[mem, 3, y]).unwrap();
        // COLORREF: 0x00BBGGRR, and entry i is blue i.
        let i = (c >> 16) as u8;
        out.push(if i == UNTOUCHED {
            ".".to_string()
        } else {
            i.to_string()
        });
    }
    dc::select_object(cpu, &[mem, old]);
    out.join(" ")
}

/// rows.c's notation for what a bitmap holds: `39..0` for rows 39 down
/// to 0, `.x20` for 20 untouched rows.
fn expand(text: &str) -> String {
    let mut out = Vec::new();
    for part in text.split(' ') {
        if let Some(n) = part.strip_prefix(".x") {
            out.extend(std::iter::repeat_n(".".to_string(), n.parse().unwrap()));
        } else if let Some((a, b)) = part.split_once("..") {
            let (a, b): (i32, i32) = (a.parse().unwrap(), b.parse().unwrap());
            if a <= b {
                out.extend((a..=b).map(|r| r.to_string()));
            } else {
                out.extend((b..=a).rev().map(|r| r.to_string()));
            }
        } else {
            out.push(part.to_string());
        }
    }
    out.join(" ")
}

#[derive(Clone, Copy)]
enum Source {
    Rle8,
    Rgb8,
    Rgb8TopDown,
}

/// SetDIBits(start, lines) of a 64-wide DIB of `coded` rows (40 for the
/// header's height but RLE codes of `coded`) into a 64 x `bh` bitmap:
/// what it returns and the bitmap's rows.
fn set(kind: Source, coded: u32, bh: u32, start: u32, lines: u32) -> (i32, String) {
    let (mut cpu, screen) = machine();
    let (bitmap, mem) = target(&mut cpu, screen, 64, bh);
    match kind {
        Source::Rle8 => put(&mut cpu, 64, 40, BI_RLE8, &rle(coded)),
        Source::Rgb8 => put(&mut cpu, 64, 40, 0, &raw(40)),
        Source::Rgb8TopDown => put(&mut cpu, 64, -40, 0, &raw(40)),
    }
    let returned =
        bitmap::set_di_bits(&mut cpu, &[screen, bitmap, start, lines, BITS, INFO, 0]).unwrap();
    (returned as i32, rows(&mut cpu, mem, bitmap, bh))
}

/// The probe's cases: kind, RLE rows coded, bitmap height, start,
/// lines, what Windows returned, and its rows (decode_rows.py).
#[test]
fn set_di_bits_puts_rows_where_windows_does() {
    use Source::*;
    let cases = [
        (Rle8, 40, 40, 0, 40, 40, "39..0"),
        (Rle8, 40, 40, 0, 39, 39, ". 38..0"),
        (Rle8, 40, 40, 0, 20, 20, ".x20 19..0"),
        (Rle8, 40, 40, 0, 41, 40, "39..0"),
        (Rle8, 40, 40, 0, 32767, 40, "39..0"),
        (Rle8, 40, 40, 0, 32768, 0, ".x40"),
        (Rle8, 40, 40, 0, 36864, -28672, ".x39 0"),
        (Rle8, 40, 40, 0, 65534, -2, ".x39 0"),
        (Rle8, 40, 40, 0, 65535, 0, ".x39 0"),
        (Rle8, 40, 40, 1, 40, 39, "38..0 ."),
        (Rle8, 40, 40, 20, 20, 20, "19..0 .x20"),
        (Rle8, 40, 40, 20, 40, 20, "19..0 .x20"),
        (Rle8, 40, 40, 39, 1, 1, "0 .x39"),
        (Rle8, 40, 40, 40, 40, 0, ".x40"),
        (Rle8, 40, 40, 1, 65535, 0, ".x38 0 ."),
        (Rle8, 40, 40, 20, 65535, 0, ".x19 0 .x20"),
        (Rle8, 40, 48, 0, 40, 40, "39..0 .x8"),
        (Rle8, 40, 48, 0, 20, 20, ".x20 19..0 .x8"),
        (Rle8, 40, 48, 20, 20, 20, "19..0 .x28"),
        (Rle8, 20, 40, 0, 40, 40, ".x20 19..0"),
        (Rle8, 20, 40, 20, 20, 20, "19..0 .x20"),
        // The line count is 16 bits.
        (Rle8, 40, 40, 0, 65576, 40, "39..0"),
        (Rgb8, 40, 40, 0, 65576, 40, "39..0"),
        (Rgb8, 40, 40, 0, 65536, 0, ".x40"),
        (Rgb8, 40, 40, 0, 40, 40, "39..0"),
        (Rgb8, 40, 40, 0, 20, 20, ".x20 19..0"),
        (Rgb8, 40, 40, 0, 41, 40, "39..0"),
        (Rgb8, 40, 40, 0, 32768, 0, ".x40"),
        (Rgb8, 40, 40, 0, 65534, 0, ".x40"),
        (Rgb8, 40, 40, 1, 40, 39, "38..0 ."),
        (Rgb8, 40, 40, 20, 40, 20, "19..0 .x20"),
        (Rgb8, 40, 40, 40, 40, 0, ".x40"),
        (Rgb8, 40, 40, 20, 65535, 0, ".x40"),
        (Rgb8, 40, 48, 0, 20, 20, ".x20 19..0 .x8"),
        (Rgb8, 40, 48, 20, 20, 20, "19..0 .x28"),
        (Rgb8TopDown, 40, 40, 0, 40, 40, "0..39"),
        (Rgb8TopDown, 40, 40, 0, 20, 20, ".x20 0..19"),
        (Rgb8TopDown, 40, 40, 0, 1, 1, ".x39 0"),
        (Rgb8TopDown, 40, 40, 1, 40, 39, "0..38 ."),
        (Rgb8TopDown, 40, 40, 20, 20, 20, "0..19 .x20"),
        (Rgb8TopDown, 40, 40, 39, 40, 1, "0 .x39"),
        (Rgb8TopDown, 40, 40, 0, 65535, 0, ".x40"),
        (Rgb8TopDown, 40, 40, 1, 65535, 0, ".x40"),
        (Rgb8TopDown, 40, 40, 20, 65535, 0, ".x21 0..18"),
        (Rgb8TopDown, 40, 48, 0, 40, 40, "0..39 .x8"),
        (Rgb8TopDown, 40, 48, 20, 20, 20, "0..19 .x28"),
    ];
    let mut wrong = Vec::new();
    for (kind, coded, bh, start, lines, returned, rows) in cases {
        let got = set(kind, coded, bh, start, lines);
        let want = (returned, expand(rows));
        if got != want {
            wrong.push(format!(
                "{} coded={coded} bitmap=64x{bh} start={start} lines={lines}: got {got:?}, Windows {want:?}",
                match kind {
                    Rle8 => "rle8",
                    Rgb8 => "rgb8",
                    Rgb8TopDown => "rgb8td",
                }
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// SetDIBits fails, setting nothing, on a bitmap of another width than
/// the DIB's, one with fewer rows, and one of a depth that is neither 1
/// bit nor the display's.
#[test]
fn set_di_bits_fails_on_bitmaps_it_cant_fit() {
    for (width, height, bpp) in [
        (32, 40, 0),
        (63, 40, 0),
        (65, 40, 0),
        (64, 39, 0),
        (64, 40, 16),
        (64, 40, 8),
    ] {
        for rle8 in [false, true] {
            let (mut cpu, screen) = machine();
            let bitmap = if bpp == 0 {
                bitmap::create_compatible_bitmap(&mut cpu, &[screen, width, height]).unwrap()
            } else {
                bitmap::create_bitmap(&mut cpu, &[width, height, 1, bpp, 0]).unwrap()
            };
            if rle8 {
                put(&mut cpu, 64, 40, BI_RLE8, &rle(40));
            } else {
                put(&mut cpu, 64, 40, 0, &raw(40));
            }
            let returned = bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, 40, BITS, INFO, 0]);
            assert_eq!(returned, Some(0), "{width}x{height}x{bpp} rle8={rle8}");
        }
    }
}

/// A 1-bit DIB section of 64x40, its bits at BITS + 0x10000.
fn one_bit_section(cpu: &mut Cpu) -> u32 {
    let bitmap = Bitmap {
        width: 64,
        height: 40,
        bpp: 1,
        planes: 1,
        stride: 8,
        bits: Vec::new(),
        dib: Some(Dib {
            bits: BITS + 0x10000,
            header: vec![0; 40],
            colors: vec![0, 0xFF_FFFF],
            masks: [0; 3],
            top_down: false,
            compression: 0,
            section: 0,
            offset: 0,
        }),
        dc: 0,
        dimension: (0, 0),
        ..Bitmap::default()
    };
    add(cpu, Kind::Bitmap { bitmap })
}

/// RLE codes into a monochrome bitmap or a 1-bit DIB section return 1
/// and the bits' rows; into the section, they leave the DC passed
/// making 1-bit compatible bitmaps from then on, as Windows 98 SE did.
/// Uncompressed bits do neither.
#[test]
fn rle_into_one_bit_returns_one_and_the_section_marks_the_dc() {
    for (into_section, rle8) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cpu, screen) = machine();
        let bitmap = if into_section {
            one_bit_section(&mut cpu)
        } else {
            bitmap::create_bitmap(&mut cpu, &[64, 40, 1, 1, 0]).unwrap()
        };
        if rle8 {
            put(&mut cpu, 64, 40, BI_RLE8, &rle(40));
        } else {
            put(&mut cpu, 64, 40, 0, &raw(40));
        }
        let returned = bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, 40, BITS, INFO, 0]);
        assert_eq!(
            returned,
            Some(if rle8 { 1 } else { 40 }),
            "section={into_section} rle8={rle8}"
        );
        let compatible = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 8, 8]).unwrap();
        let bpp = gdi(&mut cpu).bitmap(compatible).unwrap().bpp;
        assert_eq!(
            bpp,
            if into_section && rle8 { 1 } else { 32 },
            "section={into_section} rle8={rle8}"
        );
    }
}

/// Which of `colors` (0xRRGGBB) SetDIBits makes white in a monochrome
/// bitmap of 8 x their number, from bits of `bpp` (24 or 8) or RLE8
/// codes, at a desktop of `depth`.
fn mono_whites(depth: DesktopDepth, colors: &[u32], bpp: u32, rle8: bool) -> Vec<bool> {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.desktop_depth = depth;
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    let rows = colors.len() as u32;
    let bitmap = bitmap::create_bitmap(&mut cpu, &[8, rows, 1, 1, 0]).unwrap();
    let mut bits = Vec::new();
    for (row, &c) in colors.iter().enumerate() {
        if rle8 {
            bits.extend_from_slice(&[8, row as u8, 0, 0]);
        } else if bpp == 24 {
            for _ in 0..8 {
                bits.extend_from_slice(&[c as u8, (c >> 8) as u8, (c >> 16) as u8]);
            }
        } else if bpp == 16 {
            let v = (c >> 19 & 31) << 10 | (c >> 11 & 31) << 5 | (c >> 3 & 31);
            bits.extend((0..8).flat_map(|_| (v as u16).to_le_bytes()));
        } else {
            bits.extend_from_slice(&[row as u8; 8]);
        }
    }
    if rle8 {
        bits.extend_from_slice(&[0, 1]);
    }
    let header = [
        40,
        8,
        rows,
        1 | (if rle8 { 8 } else { bpp }) << 16,
        rle8 as u32,
        bits.len() as u32,
        0,
        0,
        if bpp > 8 && !rle8 { 0 } else { rows },
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    for (i, &c) in colors.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 40 + 4 * i as u32, c);
    }
    cpu.bus.guest_write_bytes(BITS, &bits);
    bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, rows, BITS, INFO, 0]);
    let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[mem, bitmap]);
    (0..rows)
        .map(|row| draw::get_pixel(&mut cpu, &[mem, 3, rows - 1 - row]).unwrap() == 0xFF_FFFF)
        .collect()
}

/// Colours go white in a monochrome bitmap as in mono.c's log: bits of
/// colours by R+2G+B of 508 and more, RLE codes and a colour table at an
/// 8-bit desktop by 2R+5G+B of 1020 and more, 16-bit bits by the sum
/// of their 5-bit channels.
#[test]
fn set_di_bits_makes_mono_white_as_windows_does() {
    // Grey 126, 127 and 128, pure green 202 and 205, magenta, and two of
    // the probe's random colours either side.
    let colors = [
        0x7E7E7E, 0x7F7F7F, 0x808080, 0x00CA00, 0x00CD00, 0xFF00FF, 0x19AF60, 0x0B9DBE,
    ];
    let by_sum = [false, true, true, false, false, true, false, true];
    let by_luma = [false, false, true, false, true, false, true, false];
    // R+2G+B of the 5-bit channels: 60 for 0x787878 (15, 15, 15) and
    // 0x707880 (14, 15, 16), 57 for 0x787070 (15, 14, 14).
    let fives = [0x787878, 0x707880, 0x787070, 0x7F7F7F];
    for depth in [
        DesktopDepth::Palette,
        DesktopDepth::HighColor,
        DesktopDepth::TrueColor32,
    ] {
        assert_eq!(
            mono_whites(depth, &fives, 16, false),
            [true, true, false, true],
            "{depth:?} rgb16"
        );
        let palette = depth == DesktopDepth::Palette;
        assert_eq!(
            mono_whites(depth, &colors, 24, false),
            by_sum,
            "{depth:?} rgb24"
        );
        assert_eq!(
            mono_whites(depth, &colors, 8, true),
            by_luma,
            "{depth:?} rle8"
        );
        assert_eq!(
            mono_whites(depth, &colors, 8, false),
            if palette { by_luma } else { by_sum },
            "{depth:?} rgb8"
        );
    }
}
