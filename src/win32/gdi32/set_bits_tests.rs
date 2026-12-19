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
    cpu.bus.win32.processes.push(Default::default());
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
            let name = match kind {
                Rle8 => "rle8",
                Rgb8 => "rgb8",
                Rgb8TopDown => "rgb8td",
            };
            wrong.push(format!(
                "{name} coded={coded} bitmap=64x{bh} start={start} lines={lines}: \
                 got {got:?}, Windows {want:?}"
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

/// A CreateBitmap of another depth than the display's takes no bits and
/// no memory DC takes it, until the display has its depth. Used then, by
/// SetDIBits or a memory DC, it stays a bitmap of the display's at any
/// depth after, and one made at the display's depth always is: what
/// modes.c saw of ChangeDisplaySettings from 16 bits to 8 and back
/// (modes-pii350-virge-w32.txt in fixtures/probe-gdi-upload/results).
#[test]
fn a_bitmap_is_the_displays_once_used_at_its_depth() {
    fn sets(cpu: &mut Cpu, screen: u32, bitmap: u32) -> bool {
        put(cpu, 64, 40, 0, &raw(40));
        bitmap::set_di_bits(cpu, &[screen, bitmap, 0, 40, BITS, INFO, 0]) == Some(40)
    }
    fn selects(cpu: &mut Cpu, screen: u32, bitmap: u32) -> bool {
        let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
        let old = dc::select_object(cpu, &[mem, bitmap]).unwrap();
        if old != 0 {
            dc::select_object(cpu, &[mem, old]);
        }
        dc::delete_dc(cpu, &[mem]);
        old != 0
    }
    fn both(cpu: &mut Cpu, screen: u32, bitmap: u32) -> (bool, bool) {
        (sets(cpu, screen, bitmap), selects(cpu, screen, bitmap))
    }
    let make = |cpu: &mut Cpu, bpp: u32| bitmap::create_bitmap(cpu, &[64, 40, 1, bpp, 0]).unwrap();
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = DesktopDepth::HighColor;
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    let compatible = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 64, 40]).unwrap();
    let [eight, sixteen, deep] = [8, 16, 24].map(|bpp| make(&mut cpu, bpp));
    let (only_set, only_selected, unused) =
        (make(&mut cpu, 8), make(&mut cpu, 8), make(&mut cpu, 8));
    assert_eq!(both(&mut cpu, screen, compatible), (true, true));
    assert_eq!(both(&mut cpu, screen, eight), (false, false));
    assert_eq!(both(&mut cpu, screen, sixteen), (true, true));
    assert_eq!(both(&mut cpu, screen, deep), (false, false));

    cpu.bus.win32.desktop_depth = DesktopDepth::Palette;
    for bitmap in [compatible, eight, sixteen] {
        assert_eq!(both(&mut cpu, screen, bitmap), (true, true));
    }
    assert_eq!(both(&mut cpu, screen, deep), (false, false));
    assert!(sets(&mut cpu, screen, only_set));
    assert!(selects(&mut cpu, screen, only_selected));

    cpu.bus.win32.desktop_depth = DesktopDepth::HighColor;
    for bitmap in [compatible, eight, sixteen, only_set, only_selected] {
        assert_eq!(both(&mut cpu, screen, bitmap), (true, true));
    }
    for bitmap in [deep, unused] {
        assert_eq!(both(&mut cpu, screen, bitmap), (false, false));
    }
}

/// A bitmap of GDI's from a state saved before bitmaps kept their format
/// is the display's if it has the desktop's depth.
#[test]
fn a_bitmap_of_an_older_state_takes_bits() {
    let (mut cpu, screen) = machine();
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 64, 40]).unwrap();
    let b = gdi(&mut cpu).bitmap_mut(bitmap).unwrap();
    (*b.masks, *b.display) = ([0; 3], false);
    put(&mut cpu, 64, 40, 0, &raw(40));
    let set = bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, 40, BITS, INFO, 0]);
    assert_eq!(set, Some(40));
}

/// GDI's bitmaps have 16-bit sizes: none of 0x8000 to 0xFFFF pixels is
/// made, and larger sizes go by their low 16 bits, but for
/// CreateDIBitmap's, which must be up to 0x7FFF except for the height of
/// a top-down header (modes.c). So CBM_INIT never has more lines than
/// SetDIBits takes.
#[test]
fn bitmaps_have_16_bit_sizes() {
    let (mut cpu, screen) = machine();
    // A process for the error codes.
    cpu.bus.win32.processes.push(Default::default());
    let size = |cpu: &mut Cpu, made: Option<u32>| {
        let b = gdi(cpu).bitmap(made.unwrap());
        b.map(|b| (b.width as u32, b.height as u32))
    };
    // What is asked for, then what CreateBitmap and
    // CreateCompatibleBitmap, CreateDIBitmap, and CreateDIBitmap of a
    // top-down header make.
    let cases = [
        (
            (8, 0x7FFF),
            Some((8, 0x7FFF)),
            Some((8, 0x7FFF)),
            Some((8, 0x7FFF)),
        ),
        (
            (0x7FFF, 8),
            Some((0x7FFF, 8)),
            Some((0x7FFF, 8)),
            Some((0x7FFF, 8)),
        ),
        ((8, 0x8000), None, None, None),
        ((0x8000, 8), None, None, None),
        ((8, 0xFFFF), None, None, None),
        ((0xFFFF, 8), None, None, None),
        ((8, 0x10000), Some((1, 1)), None, Some((1, 1))),
        ((0x10000, 8), Some((1, 1)), None, None),
        ((8, 0x10028), Some((8, 40)), None, Some((8, 40))),
        ((0x10028, 8), Some((40, 8)), None, None),
    ];
    for ((w, h), plain, from_dib, from_top_down) in cases {
        let made = bitmap::create_bitmap(&mut cpu, &[w, h, 1, 1, 0]);
        assert_eq!(size(&mut cpu, made), plain, "CreateBitmap {w:#x}x{h:#x}");
        let made = bitmap::create_compatible_bitmap(&mut cpu, &[screen, w, h]);
        assert_eq!(
            size(&mut cpu, made),
            plain,
            "CreateCompatibleBitmap {w:#x}x{h:#x}"
        );
        for (height, want) in [(h as i32, from_dib), (-(h as i32), from_top_down)] {
            put(&mut cpu, w as i32, height, 0, &[]);
            let made = bitmap::create_di_bitmap(&mut cpu, &[screen, INFO, 0, 0, 0, 0]);
            assert_eq!(
                size(&mut cpu, made),
                want,
                "CreateDIBitmap {w:#x}x{height:#x}"
            );
        }
    }
}

/// CreateDIBitmap(CBM_INIT) fills all of a picture of the most rows a
/// bitmap has, and makes nothing of one more (modes.c).
#[test]
fn create_di_bitmap_fills_the_tallest_bitmap() {
    for rle8 in [false, true] {
        let (mut cpu, screen) = machine();
        // A process for the error code.
        cpu.bus.win32.processes.push(Default::default());
        for (height, filled) in [(0x7FFF, true), (0x8000, false)] {
            // All rows of entry 1 but the top two, of entry 2.
            let row = |r: u32| if r >= height - 2 { 2u8 } else { 1 };
            if rle8 {
                let mut codes: Vec<u8> = (0..height).flat_map(|r| [8, row(r), 0, 0]).collect();
                codes.extend([0, 1]);
                put(&mut cpu, 8, height as i32, BI_RLE8, &codes);
            } else {
                let bits: Vec<u8> = (0..height).flat_map(|r| [row(r); 8]).collect();
                put(&mut cpu, 8, height as i32, 0, &bits);
            }
            let args = [screen, INFO, 4, BITS, INFO, 0];
            let made = bitmap::create_di_bitmap(&mut cpu, &args).unwrap();
            assert_eq!(made != 0, filled, "{height:#x} rle8={rle8}");
            if !filled {
                continue;
            }
            let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
            dc::select_object(&mut cpu, &[mem, made]);
            let blue = [0, 1, 2, height / 2, height - 1]
                .map(|y| draw::get_pixel(&mut cpu, &[mem, 3, y]).unwrap() >> 16);
            assert_eq!(blue, [2, 2, 1, 1, 1], "rle8={rle8}");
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
/// making 1-bit compatible bitmaps from then on, past ReleaseDC and
/// GetDC(NULL) again, as Windows 98 SE did (ret2-pii350-w32.txt).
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
        let want = if into_section && rle8 { 1 } else { 32 };
        let compatible = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 8, 8]).unwrap();
        let bpp = gdi(&mut cpu).bitmap(compatible).unwrap().bpp;
        assert_eq!(bpp, want, "section={into_section} rle8={rle8}");
        crate::win32::user32::paint::release_dc(&mut cpu, &[0, screen]);
        let again = get_dc(&mut cpu, &[0]).unwrap();
        assert_eq!(again, screen, "the cache's DC again");
        let compatible = bitmap::create_compatible_bitmap(&mut cpu, &[again, 8, 8]).unwrap();
        let bpp = gdi(&mut cpu).bitmap(compatible).unwrap().bpp;
        assert_eq!(
            bpp, want,
            "after ReleaseDC: section={into_section} rle8={rle8}"
        );
    }
}

/// RLE codes into a monochrome bitmap or a 1-bit DIB section of 0x8000
/// lines and more set nothing and return 0; of 0x7FFF they set their
/// rows and return 1, as Windows 98 SE did
/// (edge-pii350-virge-w32-8.txt).
#[test]
fn rle_into_one_bit_past_0x7fff_lines_sets_nothing() {
    const WHITENESS: u32 = 0x00FF_0062;
    for into_section in [false, true] {
        for (lines, want) in [
            (0x7FFF, 1),
            (0x8000, 0),
            (0x8001, 0),
            (0xFFFE, 0),
            (0xFFFF, 0),
        ] {
            let (mut cpu, screen) = machine();
            let bitmap = if into_section {
                one_bit_section(&mut cpu)
            } else {
                bitmap::create_bitmap(&mut cpu, &[64, 40, 1, 1, 0]).unwrap()
            };
            let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
            let old = dc::select_object(&mut cpu, &[mem, bitmap]).unwrap();
            draw::pat_blt(&mut cpu, &[mem, 0, 0, 64, 40, WHITENESS]);
            dc::select_object(&mut cpu, &[mem, old]);
            // Every row of colours that go black.
            put(&mut cpu, 64, 40, BI_RLE8, &rle(40));
            let returned =
                bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, lines, BITS, INFO, 0]);
            let case = format!("section={into_section} lines={lines:#x}");
            assert_eq!(returned, Some(want), "{case}");
            dc::select_object(&mut cpu, &[mem, bitmap]);
            let bottom = draw::get_pixel(&mut cpu, &[mem, 3, 39]).unwrap();
            let white = bottom & 0xFF_FFFF == 0xFF_FFFF;
            assert_eq!(white, want == 0, "{case}: the bottom row");
        }
    }
}

/// CreateDIBitmap makes nothing without a DC, with CBM_INIT or without,
/// as Windows 98 SE did (edge-pii350-virge-w16-8.txt and the Win32 logs).
#[test]
fn create_di_bitmap_without_a_dc_makes_nothing() {
    let (mut cpu, _) = machine();
    put(&mut cpu, 64, 40, 0, &raw(40));
    for init in [0, 4] {
        let made = bitmap::create_di_bitmap(&mut cpu, &[0, INFO, init, BITS, INFO, 0]);
        assert_eq!(made, Some(0), "flags {init}");
    }
}

/// Which of `colors` (0xRRGGBB) SetDIBits makes white in a monochrome
/// bitmap of 8 x their number, from bits of `bpp` (24 or 8) or RLE8
/// codes, at a desktop of `depth`.
fn mono_whites(depth: DesktopDepth, colors: &[u32], bpp: u32, rle8: bool) -> Vec<bool> {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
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

/// Bits of 5:6:5 masks go white in a monochrome bitmap as in mono.c's
/// MORE log, in an odd pixel and in an even one: no sum of their own
/// channels gives it, as GDI reads them at 5:5:5's places, red with the
/// six bits from bit 10, and green with six bits in an even pixel.
#[test]
fn bits_of_565_masks_go_white_as_windows_makes_them() {
    let log =
        include_str!("../../../fixtures/probe-gdi-upload/results/monom-pii350-virge-w32-8.txt");
    // A section's colours and whether each went white.
    let section = |title: &str| -> Vec<(u32, bool)> {
        log.lines()
            .skip_while(|l| !l.starts_with(title))
            .skip(1)
            .map_while(|l| l.strip_prefix("  "))
            .map(|l| {
                let mut words = l.split_whitespace().skip(1);
                let color = u32::from_str_radix(words.next().unwrap(), 16).unwrap();
                (color, words.next() == Some("white"))
            })
            .collect()
    };
    let (odd, even) = (section("rgb565 returned"), section("rgb565 pixel 2"));
    assert_eq!((odd.len(), even.len()), (256, 256));
    let (mut cpu, screen) = machine();
    let bitmap = bitmap::create_bitmap(&mut cpu, &[8, 256, 1, 1, 0]).unwrap();
    let mut bits = Vec::new();
    for &(c, _) in &odd {
        let (r, g, b) = (c >> 16, (c >> 8) & 0xFF, c & 0xFF);
        let v = (r >> 3) << 11 | (g >> 2) << 5 | b >> 3;
        bits.extend((0..8).flat_map(|_| (v as u16).to_le_bytes()));
    }
    let header = [40, 8, 256, 1 | 16 << 16, 3, bits.len() as u32, 0, 0, 0, 0];
    for (i, &word) in header.iter().chain(&MASKS_565).enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    cpu.bus.guest_write_bytes(BITS, &bits);
    bitmap::set_di_bits(&mut cpu, &[screen, bitmap, 0, 256, BITS, INFO, 0]);
    let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[mem, bitmap]);
    for (x, colors) in [(3, odd), (2, even)] {
        for (row, &(c, white)) in colors.iter().enumerate() {
            let got = draw::get_pixel(&mut cpu, &[mem, x, 255 - row as u32]).unwrap();
            assert_eq!(got == 0xFF_FFFF, white, "{c:06x} at pixel {x}");
        }
    }
}

/// The masks of 5:6:5 bits.
const MASKS_565: [u32; 3] = [0xF800, 0x07E0, 0x001F];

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

/// edge.c's DIB of `kind` at INFO and BITS: 64x40, row r from the first
/// in memory light (white in a monochrome bitmap) when r is odd, in a
/// table that is a ramp but for colour 0 black and colour 1 white.
fn edge_dib(cpu: &mut Cpu, kind: &str) {
    let (bpp, compression, height) = match kind {
        "rle8" => (8, BI_RLE8, 40i32),
        "rle4" => (4, 2, 40),
        "rgb8" => (8, 0, 40),
        "rgb8td" => (8, 0, -40),
        _ => (24, 0, 40),
    };
    let mut bits = Vec::new();
    if compression != 0 {
        for row in 0..40u8 {
            let c = if row & 1 == 0 {
                0
            } else if bpp == 8 {
                1
            } else {
                0x11
            };
            bits.extend_from_slice(&[64, c, 0, 0]);
        }
        bits.extend_from_slice(&[0, 1]);
    } else {
        let stride = 64 * bpp / 8;
        for row in 0..40u8 {
            let c = if bpp == 24 { (row & 1) * 255 } else { row & 1 };
            bits.extend(std::iter::repeat_n(c, stride as usize));
        }
    }
    let used = if bpp == 4 { 16 } else { 0 };
    let header = [
        40,
        64,
        height as u32,
        1 | bpp << 16,
        compression,
        bits.len() as u32,
        0,
        0,
        used,
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    for i in 0..256u32 {
        let (r, g, b) = match i {
            0 => (0, 0, 0),
            1 => (255, 255, 255),
            _ => (i, i / 2, i / 4),
        };
        cpu.bus
            .guest_write_32(INFO + 40 + 4 * i, b | g << 8 | r << 16);
    }
    cpu.bus.guest_write_bytes(BITS, &bits);
}

/// edge.c's target: a monochrome bitmap, or a DIB section of `bpp` bits
/// of a grey ramp but for colour 1 white.
fn edge_target(cpu: &mut Cpu, target: &str, w: u32, h: u32) -> u32 {
    let bpp = match target {
        "mono" => return bitmap::create_bitmap(cpu, &[w, h, 1, 1, 0]).unwrap(),
        "section1" => 1,
        "section8" => 8,
        _ => 24,
    };
    let stride = (w * bpp).div_ceil(32) * 4;
    // Its bits, cleared, past the DIB's.
    let bits = BITS + 0x10_0000;
    cpu.bus
        .guest_write_bytes(bits, &vec![0; (stride * h) as usize]);
    let colors = match bpp {
        24 => Vec::new(),
        _ => (0..1u32 << bpp)
            .map(|k| if k == 1 { 0xFF_FFFF } else { k * 0x01_0101 })
            .collect(),
    };
    let bitmap = Bitmap {
        width: w as i32,
        height: h as i32,
        bpp: bpp as u16,
        planes: 1,
        stride,
        bits: Vec::new(),
        dib: Some(Dib {
            bits,
            header: vec![0; 40],
            colors,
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

/// SetDIBits returns, and sets the rows of, every case of edge.c's logs,
/// Win32's and Win16's, as Windows 98 SE did, in the order the probe ran
/// them through GetDC(NULL)'s DC, which RLE codes into a 1-bit section
/// mark.
#[test]
fn set_di_bits_does_edge_cs_cases_as_windows_does() {
    let logs = [
        (
            DesktopDepth::Palette,
            include_str!("../../../fixtures/probe-gdi-upload/results/edge-pii350-virge-w32-8.txt"),
        ),
        (
            DesktopDepth::TrueColor24,
            include_str!("../../../fixtures/probe-gdi-upload/results/edge-pii350-virge-w32-24.txt"),
        ),
        // Win16's, which has the monochrome bitmaps alone.
        (
            DesktopDepth::Palette,
            include_str!("../../../fixtures/probe-gdi-upload/results/edge-pii350-virge-w16-8.txt"),
        ),
    ];
    let mut misses = Vec::new();
    for (depth, log) in logs {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.processes.push(Default::default());
        // The probe's ViRGE, whose True Color is 24 bits.
        *cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
        cpu.bus.win32.desktop_depth = depth;
        crate::win32::user32::paint::ensure_desktop(&mut cpu);
        let screen = get_dc(&mut cpu, &[0]).unwrap();
        let memory = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
        crate::win32::user32::paint::release_dc(&mut cpu, &[0, screen]);
        // Whether GetDC(NULL)'s DC is marked, as the log last showed it,
        // also by the probe's LoadBitmap block (not "the first screen
        // dc", another DC). Windows 98's GetDC(NULL) gives one of a few
        // cached DCs, which other programs use too: on the 8-bit
        // desktop it once gave an unmarked one, where rust-dos gives
        // the same DC each time. No SetDIBits through a marked DC
        // cleared its mark (clear-*.txt), so each case starts as the
        // log left the DC, and a case that shows it unmarked after it
        // was marked shows that other DC.
        let mut marked = false;
        let mut lines = log.lines();
        while let Some(line) = lines.next() {
            if !line.contains(" into ") && !line.starts_with("the first screen dc") {
                if let Some((_, bits)) = line.split_once("dc_compat_bits=") {
                    marked = bits.trim() == "1";
                }
                continue;
            }
            let Some((kind, rest)) = line.split_once(" into ") else {
                continue;
            };
            if !rest.contains(" returned=") || !rest.contains(" bitmap=") {
                continue;
            }
            let field = |name: &str| -> &str {
                rest.split(' ').find_map(|f| f.strip_prefix(name)).unwrap()
            };
            let target = rest.split(' ').next().unwrap();
            let (w, h) = field("bitmap=").split_once('x').unwrap();
            let (w, h): (u32, u32) = (w.parse().unwrap(), h.parse().unwrap());
            let start: u32 = field("start=").parse().unwrap();
            let count: u32 = field("lines=").parse().unwrap();
            let want = (
                field("returned=").parse::<i32>().unwrap(),
                field("dc_compat_bits=").parse::<u16>().unwrap(),
                lines
                    .next()
                    .unwrap()
                    .trim()
                    .strip_prefix("rows:")
                    .unwrap()
                    .to_string(),
            );
            let dc = get_dc(&mut cpu, &[0]).unwrap();
            let other_dc = marked && want.1 != 1;
            *gdi(&mut cpu).dc_mut(dc).unwrap().one_bit = marked && !other_dc;
            marked = want.1 == 1;
            let image = edge_target(&mut cpu, target, w, h);
            let old = dc::select_object(&mut cpu, &[memory, image]).unwrap();
            draw::pat_blt(&mut cpu, &[memory, 0, 0, w, h, 0x00FF_0062]);
            dc::select_object(&mut cpu, &[memory, old]);
            edge_dib(&mut cpu, kind);
            let returned =
                bitmap::set_di_bits(&mut cpu, &[dc, image, start, count, BITS, INFO, 0]).unwrap();
            let probe = bitmap::create_compatible_bitmap(&mut cpu, &[dc, 8, 8]).unwrap();
            let compat = gdi(&mut cpu).bitmap(probe).unwrap().bpp;
            let old = dc::select_object(&mut cpu, &[memory, image]).unwrap();
            let rows: String = (0..h)
                .map(
                    |y| match draw::get_pixel(&mut cpu, &[memory, 1, y]).unwrap() & 0xFF_FFFF {
                        0xFF_FFFF => 'w',
                        0 => 'b',
                        _ => 'x',
                    },
                )
                .collect();
            dc::select_object(&mut cpu, &[memory, old]);
            crate::win32::user32::paint::release_dc(&mut cpu, &[0, dc]);
            let got = (returned as i32, compat, rows);
            // A difference rust-dos keeps: RLE codes from scan 1 into a
            // 1-bit bitmap returned 1 at an 8-bit desktop, where Windows
            // reads past what it should (from scan 2 it faulted, #4365).
            let from_scan_1 = depth == DesktopDepth::Palette && start == 1 && want.0 == 1;
            if from_scan_1 && got.0 == 0 && got.1 == want.1 && got.2 == want.2 {
                continue;
            }
            if got != want {
                misses.push(format!("{depth:?} {line}\n  got {got:?}\n want {want:?}"));
            }
        }
    }
    assert!(
        misses.is_empty(),
        "{} cases differ:\n{}",
        misses.len(),
        misses.join("\n")
    );
}

/// A DIB section of `w` x `h` and `bpp` bits with `colors` (0xRRGGBB),
/// its bits at `bits`.
fn section_of(cpu: &mut Cpu, bpp: u32, colors: &[u32], w: u32, h: u32, bits: u32) -> u32 {
    let stride = (w * bpp).div_ceil(32) * 4;
    cpu.bus
        .guest_write_bytes(bits, &vec![0; (stride * h) as usize]);
    // COLORREF: 0x00BBGGRR.
    let colorref = |c: u32| (c >> 16) & 0xFF | c & 0xFF00 | (c & 0xFF) << 16;
    let bitmap = Bitmap {
        width: w as i32,
        height: h as i32,
        bpp: bpp as u16,
        planes: 1,
        stride,
        bits: Vec::new(),
        dib: Some(Dib {
            bits,
            header: vec![0; 40],
            colors: colors.iter().map(|&c| colorref(c)).collect(),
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

/// Colors of 16, 24 and 32 bits go into 8- and 4-bit DIB sections as
/// Windows 98 SE put them, every 5-bit cell into each of inv.c's
/// tables: the entry nearest the cell's middle. Two cells of the random
/// table took an entry a little farther there, which rust-dos doesn't
/// copy. Into a 1-bit section they go as into a monochrome bitmap,
/// whatever its colours.
#[test]
fn deep_colors_take_the_entries_of_windows_inverse_table() {
    const W: u32 = 256;
    const H: u32 = 128;
    const SECTION: u32 = 0x0040_0000;
    let logs = [
        (
            DesktopDepth::Palette,
            include_str!("../../../fixtures/probe-gdi-upload/results/inv-pii350-virge-w32-8.txt"),
        ),
        (
            DesktopDepth::TrueColor24,
            include_str!("../../../fixtures/probe-gdi-upload/results/inv-pii350-virge-w32-24.txt"),
        ),
    ];
    let mut misses = Vec::new();
    for (depth, log) in logs {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.processes.push(Default::default());
        *cpu.bus.vga.adapter = crate::video::adapter::Adapter::S3Virge;
        cpu.bus.win32.desktop_depth = depth;
        crate::win32::user32::paint::ensure_desktop(&mut cpu);
        let screen = get_dc(&mut cpu, &[0]).unwrap();
        let mut lines = log.lines();
        while let Some(line) = lines.next() {
            let Some(rest) = line.strip_prefix("table ") else {
                continue;
            };
            let (name, colors) = rest.split_once(':').unwrap();
            let colors: Vec<u32> = colors
                .split_whitespace()
                .map(|c| u32::from_str_radix(c, 16).unwrap())
                .collect();
            let mut read_grid = |skip_to: &str| {
                let at = lines.by_ref().find(|l| l.starts_with(skip_to));
                assert!(at.is_some(), "{name}: {skip_to}");
                let mut grid = String::new();
                while grid.len() < 2 << 15 {
                    grid.push_str(lines.next().unwrap().trim());
                }
                grid
            };
            let grid = read_grid("grid returned");
            let bpp = match colors.len() {
                2 => 1,
                16 => 4,
                _ => 8,
            };
            // Into 1 bit, 16-bit bits have rules of their own: those of
            // 5:6:5 masks' entries are in the log, and how many of 5:5:5's
            // differ from the grid.
            let grid_565 = (bpp == 1).then(|| read_grid("5:6:5 entries"));
            for (src_bpp, masks) in [(24u32, false), (32, false), (16, false), (16, true)] {
                let grid = match &grid_565 {
                    Some(g) if masks => g,
                    _ => &grid,
                };
                let mut differ = 0;
                // Pixel i the color of 5-bit cell i, red its top bits.
                let mut bits = Vec::new();
                for i in 0..W * H {
                    let (r, g, b) = ((i >> 10 & 31) << 3, (i >> 5 & 31) << 3, (i & 31) << 3);
                    match src_bpp {
                        16 if masks => {
                            let v = (r >> 3) << 11 | (g >> 2) << 5 | b >> 3;
                            bits.extend((v as u16).to_le_bytes());
                        }
                        16 => bits.extend((i as u16).to_le_bytes()),
                        24 => bits.extend([b as u8, g as u8, r as u8]),
                        _ => bits.extend([b as u8, g as u8, r as u8, 0]),
                    }
                }
                let compression = if masks { 3 } else { 0 };
                let header = [40, W, H, 1 | src_bpp << 16, compression, 0, 0, 0, 0, 0];
                for (i, &word) in header.iter().chain(&MASKS_565).enumerate() {
                    cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                }
                cpu.bus.guest_write_bytes(BITS, &bits);
                let image = section_of(&mut cpu, bpp, &colors, W, H, SECTION);
                bitmap::set_di_bits(&mut cpu, &[screen, image, 0, H, BITS, INFO, 0]);
                let stride = W * bpp / 8;
                for i in 0..W * H {
                    let byte = cpu
                        .bus
                        .guest_read_8(SECTION + i / W * stride + i % W * bpp / 8);
                    let got = match (bpp, i % 2) {
                        (8, _) => byte,
                        (1, _) => byte >> (7 - i % 8) & 1,
                        (_, 0) => byte >> 4,
                        _ => byte & 15,
                    };
                    let at = 2 * i as usize;
                    let want = u8::from_str_radix(&grid[at..at + 2], 16).unwrap();
                    if got != want && bpp == 1 && src_bpp == 16 && !masks {
                        differ += 1;
                    } else if got != want {
                        misses.push(format!(
                            "{depth:?} {name} from {src_bpp} bits, 5:6:5 {masks}: cell {i:04x} \
                             got {got}, Windows {want}"
                        ));
                    }
                }
                if bpp == 1 && src_bpp == 16 && !masks {
                    assert_eq!(differ, 2047, "{depth:?} {name}: 16-bit bits");
                }
            }
        }
    }
    // The two cells rust-dos takes the nearest entry of, at each depth
    // and from each source depth.
    let known = |m: &String| m.contains("random,") && (m.contains("2d4b") || m.contains("2d6b"));
    let (known, others): (Vec<_>, Vec<_>) = misses.into_iter().partition(known);
    assert!(
        others.is_empty(),
        "{} cells differ:\n{}",
        others.len(),
        others.join("\n")
    );
    assert_eq!(known.len(), 2 * 4 * 2, "{known:?}");
}

/// SetDIBits into a DIB section leaves the translation kept for GDI's own
/// bitmaps: the next upload of the display's table takes no longer. One
/// into another bitmap of GDI's replaces it.
#[test]
fn bits_into_a_section_keep_the_displays_translation() {
    let (mut cpu, screen) = machine();
    let display = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 64, 40]).unwrap();
    let mono = bitmap::create_bitmap(&mut cpu, &[64, 40, 1, 1, 0]).unwrap();
    let section = section_of(&mut cpu, 24, &[], 64, 40, BITS + 0x10_0000);
    let mut upload = |image: u32, other_table: bool| {
        put(&mut cpu, 64, 40, 0, &raw(40));
        if other_table {
            cpu.bus.guest_write_32(INFO + 40 + 4 * 100, 0x0012_3456);
        }
        let set = bitmap::set_di_bits(&mut cpu, &[screen, image, 0, 40, BITS, INFO, 0]);
        assert_eq!(set, Some(40));
        gdi(&mut cpu).upload_colors.clone()
    };
    let kept = upload(display, false);
    assert!(kept.is_some());
    assert_eq!(upload(section, true), kept);
    assert_ne!(upload(mono, true), kept);
}

/// gaps.c's DIB of `kind`: 64x40, every row of color 9, in its table.
fn gaps_dib(cpu: &mut Cpu, kind: &str) {
    let (bpp, compression, height, used) = match kind {
        "rle8" => (8, BI_RLE8, 40i32, 0),
        "rle4" => (4, 2, 40, 16),
        "rgb8td" => (8, 0, -40, 0),
        "rgb24" => (24, 0, 40, 0),
        _ => (8, 0, 40, 0),
    };
    let bits = match kind {
        "rle8" | "rle4" => {
            let color = if bpp == 8 { 9 } else { 0x99 };
            let mut codes = [64, color, 0, 0].repeat(40);
            codes.extend([0, 1]);
            codes
        }
        _ => vec![9; 64 * 40 * bpp as usize / 8],
    };
    let size = bits.len() as u32;
    let planes = 1 | bpp << 16;
    let header = [
        40,
        64,
        height as u32,
        planes,
        compression,
        size,
        0,
        0,
        used,
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    for i in 0..256u32 {
        let color = ((i * 200) & 255) | ((i * 80) & 255) << 8 | ((i * 36) & 255) << 16;
        cpu.bus.guest_write_32(INFO + 40 + 4 * i, color);
    }
    cpu.bus.guest_write_bytes(BITS, &bits);
}

/// The logs of gaps.c, with the desktop each ran at.
const GAPS: [(DesktopDepth, &str); 2] = [
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/gaps-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::HighColor,
        include_str!("../../../fixtures/probe-gdi-upload/results/gaps-pii350-trio64-w32-16.txt"),
    ),
];

/// gaps.c's MORE_TABLES (GAPST32.EXE) on the Pentium II 350's ViRGE:
/// its colors and blits into 1-bit sections of white then black, two
/// random colours, c0c0c0 then 404040 and back, and ffffff then 000080.
const GAPST: [(DesktopDepth, &str); 3] = [
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapst-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::HighColor,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapst-pii350-virge-w32-16.txt"),
    ),
    (
        DesktopDepth::TrueColor24,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapst-pii350-virge-w32-24.txt"),
    ),
];

/// gaps.c's SPLIT_TABLES (GAPSW32.EXE) on the Pentium II 350's ViRGE:
/// its colors and blits into 1-bit sections of ff0000 then 787878,
/// 0000ff then 00fa00 and ff0000 then 0000ff, each also the other way.
const GAPSW: [(DesktopDepth, &str); 2] = [
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapsw-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::HighColor,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapsw-pii350-virge-w32-16.txt"),
    ),
];

/// Where the process's TIB is, for its last error.
const TIB: u32 = 0x0007_0000;

fn gaps_machine(depth: DesktopDepth) -> (Box<Cpu>, u32) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = depth;
    crate::win32::process(&mut cpu).tib = TIB;
    crate::win32::memory::init_test_pool(&mut cpu.bus);
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    (cpu, screen)
}

/// The case `name` of gaps.c's `errors:` or `marks:`: its DIB, target (as
/// `bits`, 0 for a monochrome bitmap, -1 for the display's format, -2 for
/// one Windows can't convert into), size, first scan and lines.
fn gaps_case(name: &str) -> (&'static str, i32, u32, u32, u32, u32) {
    let name = name.to_lowercase();
    let kind = ["rle8", "rle4", "rgb24"]
        .into_iter()
        .find(|k| name.contains(k));
    let kind = kind.unwrap_or(match () {
        _ if name.contains("top-down") => "rgb8td",
        _ if name.contains("section24") => "rgb24",
        _ => "rgb8",
    });
    let target = match () {
        _ if name.contains("bitmap of 16") => -2,
        _ if name.contains("mono") => 0,
        _ if name.contains("section1") => 1,
        _ if name.contains("section4") => 4,
        _ if name.contains("section8") => 8,
        _ if name.contains("section24") => 24,
        _ => -1,
    };
    let w = if name.contains("narrower") {
        56
    } else if name.contains("wider") {
        72
    } else {
        64
    };
    let h = if name.contains("shorter") { 32 } else { 40 };
    let start = match () {
        _ if name.contains("start past") => 40,
        _ if name.contains("start 5") => 5,
        _ if name.contains("start 1") => 1,
        _ => 0,
    };
    let lines = match () {
        _ if name.contains("0x8000") => 0x8000,
        _ if name.contains("0x9000") => 0x9000,
        _ if name.contains("0xffff") => 0xFFFF,
        _ if name.contains(" 0 lines") || name == "0 lines" => 0,
        _ if name.contains("1 line") => 1,
        _ => 40,
    };
    (kind, target, w, h, start, lines)
}

/// Run `gaps_case` through a new DC: what SetDIBits returned, the last
/// error, and the depth of the DC's compatible bitmaps after it.
fn run_gaps_case(cpu: &mut Cpu, screen: u32, name: &str) -> (i32, u32, u16) {
    let (kind, target, w, h, start, lines) = gaps_case(name);
    let dc = get_dc(cpu, &[0]).unwrap();
    *gdi(cpu).dc_mut(dc).unwrap().one_bit = false;
    let image = match target {
        -2 => {
            let other = if dc::device_depth(cpu) == 8 { 16 } else { 8 };
            bitmap::create_bitmap(cpu, &[w, h, 1, other, 0]).unwrap()
        }
        -1 => bitmap::create_compatible_bitmap(cpu, &[screen, w, h]).unwrap(),
        0 => bitmap::create_bitmap(cpu, &[w, h, 1, 1, 0]).unwrap(),
        bpp => {
            let grey: Vec<u32> = match bpp {
                1 => vec![0, 0xFF_FFFF],
                24 => Vec::new(),
                _ => (0..1 << bpp).map(|k| k * 0x01_0101).collect(),
            };
            section_of(cpu, bpp as u32, &grey, w, h, BITS + 0x10_0000)
        }
    };
    gaps_dib(cpu, kind);
    set_error(cpu, 0);
    let args = [dc, image, start, lines, BITS, INFO, 0];
    let returned = bitmap::set_di_bits(cpu, &args).unwrap() as i32;
    let error = crate::win32::last_error(cpu);
    let made = bitmap::create_compatible_bitmap(cpu, &[dc, 8, 8]).unwrap();
    let depth = gdi(cpu).bitmap(made).unwrap().bpp;
    (returned, error, depth)
}

/// SetDIBits returns and sets the last error Windows 98 SE did, and RLE
/// codes into a 1-bit section mark the DC when they did there.
#[test]
fn set_di_bits_errors_and_marks_are_windows() {
    let mut misses = Vec::new();
    for (depth, log) in GAPS {
        let (mut cpu, screen) = gaps_machine(depth);
        let mut ran = 0;
        for line in log.lines() {
            let number = |key: &str| -> Option<i32> {
                let rest = &line[line.find(key)? + key.len()..];
                rest.split(' ').next()?.trim().parse().ok()
            };
            let Some(returned) = number("returned=") else {
                continue;
            };
            let name = line.split(": ").nth(1).unwrap();
            if line.starts_with("errors: no ") {
                let dc = if name == "no DC" { 0 } else { screen };
                let image = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 64, 40]).unwrap();
                let image = if dc == 0 { image } else { 0 };
                gaps_dib(&mut cpu, "rgb8");
                set_error(&mut cpu, 0);
                let args = [dc, image, 0, 40, BITS, INFO, 0];
                assert_eq!(bitmap::set_di_bits(&mut cpu, &args), Some(0), "{line}");
                assert_eq!(crate::win32::last_error(&mut cpu), 87, "{line}");
            } else if line.starts_with("errors: ") || line.starts_with("marks: ") {
                let got = run_gaps_case(&mut cpu, screen, name);
                // RLE codes from scan 1 into 1 bit: Windows reads past
                // what it should (#4365).
                let one_bit = matches!(gaps_case(name).1, 0 | 1);
                let stray = one_bit && name.contains("start 1") && returned == 1;
                let ok = (stray || got.0 == returned)
                    && number("error=").is_none_or(|e| got.1 == e as u32)
                    && number("after=").is_none_or(|d| got.2 == d as u16);
                if !ok {
                    misses.push(format!("{depth:?} {line}\n  got {got:?}"));
                }
            } else {
                continue;
            }
            ran += 1;
        }
        assert!(ran > 50, "{ran} cases");
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// The rows of a 1-bit `image` of 64x40 at column 5, top first: 'b' for
/// black, '.' for white, as gaps.c's `few` lists them.
fn rows_at_5(cpu: &mut Cpu, screen: u32, image: u32, h: u32) -> String {
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let old = dc::select_object(cpu, &[mem, image]).unwrap();
    let rows = (0..h)
        .map(|y| {
            let c = draw::get_pixel(cpu, &[mem, 5, y]).unwrap();
            if c & 0xFF_FFFF != 0 { '.' } else { 'b' }
        })
        .collect();
    dc::select_object(cpu, &[mem, old]);
    rows
}

/// A white 1-bit target of `w` x `h`: a monochrome bitmap, or a DIB
/// section of black then white with its bits at BITS + 0x10_0000.
fn white_one_bit(cpu: &mut Cpu, screen: u32, section: bool, w: u32, h: u32) -> u32 {
    const WHITENESS: u32 = 0x00FF_0062;
    let image = if section {
        section_of(cpu, 1, &[0, 0xFF_FFFF], w, h, BITS + 0x10_0000)
    } else {
        bitmap::create_bitmap(cpu, &[w, h, 1, 1, 0]).unwrap()
    };
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let old = dc::select_object(cpu, &[mem, image]).unwrap();
    draw::pat_blt(cpu, &[mem, 0, 0, w, h, WHITENESS]);
    dc::select_object(cpu, &[mem, old]);
    image
}

/// RLE codes of fewer lines than the picture into a monochrome bitmap or
/// a 1-bit DIB section: of 1, 2, 3 and 20 of 40 lines they set nothing
/// and return 0, and of 39 set those lines and return 1, as gaps.c's
/// `few` logged on Windows 98 SE, with the DC marked as there.
#[test]
fn rle_of_fewer_lines_into_one_bit_is_windows() {
    let mut ran = 0;
    for (depth, log) in GAPS {
        for line in log.lines() {
            let Some(rest) = line.strip_prefix("few: ") else {
                continue;
            };
            let field = |key: &str| {
                let at = rest.find(key).unwrap() + key.len();
                rest[at..].split(' ').next().unwrap().to_string()
            };
            let lines: u32 = field("lines=").parse().unwrap();
            let returned: u32 = field("returned=").parse().unwrap();
            let marked = field("compat=") == "1";
            let rows = rest.rsplit("rows:").next().unwrap().trim();
            let (mut cpu, screen) = gaps_machine(depth);
            let dc = get_dc(&mut cpu, &[0]).unwrap();
            *gdi(&mut cpu).dc_mut(dc).unwrap().one_bit = false;
            let section = rest.contains("into section1");
            let image = white_one_bit(&mut cpu, screen, section, 64, 40);
            gaps_dib(
                &mut cpu,
                if rest.starts_with("rle4") {
                    "rle4"
                } else {
                    "rle8"
                },
            );
            // Every row black: the codes' rows are of color 9.
            for i in 8..16 {
                cpu.bus.guest_write_32(INFO + 40 + 4 * i, 0);
            }
            let args = [dc, image, 0, lines, BITS, INFO, 0];
            let got = bitmap::set_di_bits(&mut cpu, &args).unwrap();
            let made = bitmap::create_compatible_bitmap(&mut cpu, &[dc, 8, 8]).unwrap();
            let one_bit = gdi(&mut cpu).bitmap(made).unwrap().bpp == 1;
            let got_rows = rows_at_5(&mut cpu, screen, image, 40);
            assert_eq!(got, returned, "{depth:?} {line}");
            assert_eq!(got_rows, rows, "{depth:?} {line}");
            assert_eq!(one_bit, marked, "{depth:?} {line}: the DC's mark");
            ran += 1;
        }
    }
    assert_eq!(ran, 56, "cases");
}

/// gaps.c's ONEBIT32.EXE: RLE codes of 14 sizes into a monochrome bitmap
/// and their line counts, at 8 and 24 bits; and ONEM32.EXE and
/// ONEMT32.EXE: those of 7 more into monochrome bitmaps and 1-bit
/// sections, as tall as the DIB and taller, at 8 bits.
const ONEBIT: [(DesktopDepth, &str); 4] = [
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/onebit-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::TrueColor24,
        include_str!("../../../fixtures/probe-gdi-upload/results/onebit-pii350-virge-w32-24.txt"),
    ),
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/onem-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/onemt-pii350-virge-w32-8.txt"),
    ),
];

/// RLE codes into a monochrome bitmap or a 1-bit section set the lines
/// asked for and return 1 from the count where the DIB's rows left out
/// take less than 24 bytes as rows of 16-bit words, as Windows 98 SE
/// did in every `lines:` listing of ONEBIT32.EXE, ONEM32.EXE and
/// ONEMT32.EXE where the whole picture still worked. Each listing gives
/// the counts where what Windows did changed: the last is that count.
/// Below it rust-dos sets nothing and returns 0, as `few` logged
/// (above), where these listings mostly returned 1 and set fewer rows
/// (#4632). Listings where Windows set nothing for any count, the whole
/// picture too, follow memory that its earlier calls spoilt: each run
/// of ONEM32.EXE and ONEMT32.EXE spoilt it at a 12x40 picture into a
/// bitmap 80 rows tall.
#[test]
fn rle_of_fewer_lines_into_mono_set_them_from_where_windows_did() {
    let mut ran = 0;
    for (depth, log) in ONEBIT {
        for line in log.lines() {
            let Some(rest) = line.strip_prefix("lines: ") else {
                continue;
            };
            let (head, changes) = rest.split_once(": ").unwrap();
            let words: Vec<&str> = head.split([' ', ',']).filter(|w| !w.is_empty()).collect();
            let rle4 = words[0] == "rle4";
            let (w, h) = words[1].split_once('x').unwrap();
            let (w, h): (u32, u32) = (w.parse().unwrap(), h.parse().unwrap());
            // ONEM32.EXE's: "into mono 24x80" or "into section1 24x40".
            let (section, tall) = if words[2] == "into" {
                let tall = words[4].split_once('x').unwrap().1.parse().unwrap();
                (words[3] == "section1", tall)
            } else {
                (false, h)
            };
            let at = words.iter().position(|&w| w == "bytes").unwrap() - 1;
            let size: u32 = words[at].parse().unwrap();
            let tail: u8 = words[words.len() - 1].parse().unwrap();
            let changes: Vec<[u32; 3]> = changes
                .split_whitespace()
                .map(|c| {
                    let (n, r) = c.split_once(':').unwrap();
                    let (r, rows) = r.split_once('/').unwrap();
                    [
                        n.parse().unwrap(),
                        r.parse().unwrap(),
                        rows.parse().unwrap(),
                    ]
                })
                .collect();
            let last = *changes.last().unwrap();
            if last[1] == 0 {
                continue;
            }
            // black_codes: each row `runs` runs of color 0, then the end.
            let runs = ((size - 2) / h - 2) / 2;
            let mut codes = Vec::new();
            for _ in 0..h {
                let mut left = w;
                for x in 0..runs {
                    let take = (left / (runs - x)).min(255);
                    codes.extend([take as u8, 0]);
                    left -= take;
                }
                codes.extend([0, 0]);
            }
            codes.extend([0, 1]);
            assert_eq!(codes.len() as u32, size, "{line}");
            codes.extend(std::iter::repeat_n(tail, 64));
            let (bpp, compression) = if rle4 { (4, 2) } else { (8, BI_RLE8) };
            let header = [40, w, h, 1 | bpp << 16, compression, size, 0, 0, 0, 0];
            let check = |n: u32| {
                let (mut cpu, screen) = gaps_machine(depth);
                for (i, word) in header.into_iter().chain([0; 256]).enumerate() {
                    cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                }
                cpu.bus.guest_write_bytes(BITS, &codes);
                let image = white_one_bit(&mut cpu, screen, section, w, tall);
                let args = [screen, image, 0, n, BITS, INFO, 0];
                let got = bitmap::set_di_bits(&mut cpu, &args).unwrap();
                let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
                dc::select_object(&mut cpu, &[mem, image]);
                let rows = (0..tall)
                    .filter(|&y| draw::get_pixel(&mut cpu, &[mem, 0, y]).unwrap() & 0xFF_FFFF == 0)
                    .count() as u32;
                [n, got, rows]
            };
            let from = last[0];
            assert_eq!(check(from), [from, 1, from], "{depth:?} {line}");
            if from > 1 {
                assert_eq!(check(from - 1), [from - 1, 0, 0], "{depth:?} {line}");
            }
            ran += 1;
        }
    }
    assert!(ran > 150, "{ran} listings");
}

/// BitBlt, StretchBlt and TransparentBlt take 5:6:5 bits into 8-, 4- and
/// 1-bit DIB sections as SetDIBits does, which the tests above hold to
/// Windows 98 SE: through the inverse table, and into 1 bit by the
/// source's column. Each has a loop of its own for these
/// (`Translate::get_rare`), and a blit that took the common one would
/// put the nearest colors, or the wrong column's rule.
#[test]
fn blits_take_deep_colors_into_sections_as_set_di_bits_does() {
    const W: u32 = 64;
    let tables: [Vec<u32>; 3] = [
        (0..256u32)
            .map(|k| (k * 37 % 256) << 16 | (k * 91 % 256) << 8 | (k * 173 % 256))
            .collect(),
        (0..16u32)
            .map(|k| (k * 79 % 256) << 16 | (k * 23 % 256) << 8 | (k * 151 % 256))
            .collect(),
        vec![0, 0xFF_FFFF],
    ];
    for depth in [DesktopDepth::Palette, DesktopDepth::TrueColor24] {
        let (mut cpu, screen) = gaps_machine(depth);
        let memory = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
        let other = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
        // The source: a 16-bit section of 5:6:5 masks, one row of colors
        // from all over the cube.
        let header = [40, W, 1, 1 | 16 << 16, 3, 0, 0, 0, 0, 0];
        for (i, word) in header.into_iter().chain(MASKS_565).enumerate() {
            cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
        }
        let out = INFO - 4;
        let from = bitmap::create_dib_section(&mut cpu, &[screen, INFO, 0, out, 0, 0]).unwrap();
        let at = cpu.bus.guest_read_32(out);
        let mut seed = 0x1234_5678u32;
        let mut row = Vec::new();
        for x in 0..W {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let v = (seed >> 8) as u16;
            cpu.bus.guest_write_16(at + 2 * x, v);
            row.extend(v.to_le_bytes());
        }
        cpu.bus.guest_write_bytes(BITS, &row);
        dc::select_object(&mut cpu, &[other, from]);
        for table in &tables {
            let bpp = match table.len() {
                2 => 1,
                16 => 4,
                _ => 8,
            };
            let into = BITS + 0x10_0000;
            let entries = |cpu: &mut Cpu, n: u32| -> Vec<u32> {
                (0..n)
                    .map(|x| {
                        let byte = cpu.bus.guest_read_8(into + x * bpp / 8);
                        u32::from(match bpp {
                            8 => byte,
                            4 => byte >> (4 - x % 2 * 4) & 15,
                            _ => byte >> (7 - x % 8) & 1,
                        })
                    })
                    .collect()
            };
            let image = section_of(&mut cpu, bpp, table, W, 1, into);
            bitmap::set_di_bits(&mut cpu, &[screen, image, 0, 1, BITS, INFO, 0]);
            let want = entries(&mut cpu, W);
            dc::select_object(&mut cpu, &[memory, image]);
            for name in ["BitBlt", "TransparentBlt"] {
                section_of(&mut cpu, bpp, table, W, 1, into);
                if name == "BitBlt" {
                    draw::bit_blt(&mut cpu, &[memory, 0, 0, W, 1, other, 0, 0, 0x00CC_0020]);
                } else {
                    let args = [memory, 0, 0, W, 1, other, 0, 0, W, 1, 0x0003_0201];
                    crate::win32::msimg32::transparent_blt(&mut cpu, &args);
                }
                assert_eq!(entries(&mut cpu, W), want, "{depth:?} {bpp} bits by {name}");
            }
            // Twice as wide: each source pixel goes on two.
            let image = section_of(&mut cpu, bpp, table, 2 * W, 1, into);
            dc::select_object(&mut cpu, &[memory, image]);
            let args = [memory, 0, 0, 2 * W, 1, other, 0, 0, W, 1, 0x00CC_0020];
            draw::stretch_blt(&mut cpu, &args);
            let doubled: Vec<u32> = want.iter().flat_map(|&e| [e, e]).collect();
            assert_eq!(
                entries(&mut cpu, 2 * W),
                doubled,
                "{depth:?} {bpp} bits by StretchBlt"
            );
        }
    }
}

/// gaps.c's MORE_ERRORS (GAPSE32.EXE) on the Pentium II 350's ViRGE.
const GAPSE: [(DesktopDepth, &str); 2] = [
    (
        DesktopDepth::Palette,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapse-pii350-virge-w32-8.txt"),
    ),
    (
        DesktopDepth::HighColor,
        include_str!("../../../fixtures/probe-gdi-upload/results/gapse-pii350-virge-w32-16.txt"),
    ),
];

/// SetDIBits of RLE codes of no size, into 1-bit sections wider, shorter
/// and taller than the DIB, and without a BITMAPINFO, and CreateDIBitmap's
/// failures, return, set the last error and mark the DC as on Windows 98
/// SE. Taller sections' last error is left out: it went with the codes'
/// kind, not the desktop's depth (#4602).
#[test]
fn more_set_di_bits_errors_are_windows() {
    let mut misses = Vec::new();
    for (depth, log) in GAPSE {
        let (mut cpu, screen) = gaps_machine(depth);
        let mut ran = 0;
        for line in log.lines() {
            let Some(rest) = line.strip_prefix("more: ") else {
                continue;
            };
            let (name, values) = rest.split_once(": ").unwrap();
            let number = |key: &str| -> Option<u32> {
                let rest = &values[values.find(key)? + key.len()..];
                rest.split(' ')
                    .next()?
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .map(|v| v as u32)
            };
            let kind = if name.contains("RLE4") {
                "rle4"
            } else if name.contains("RLE8") {
                "rle8"
            } else {
                "rgb8"
            };
            let no_size = name.contains("no size");
            let dc = get_dc(&mut cpu, &[0]).unwrap();
            *gdi(&mut cpu).dc_mut(dc).unwrap().one_bit = false;
            gaps_dib(&mut cpu, kind);
            if no_size {
                cpu.bus.guest_write_32(INFO + 20, 0);
            }
            set_error(&mut cpu, 0);
            let got = if let Some(what) = name.strip_prefix("CreateDIBitmap, ") {
                let header = if what.starts_with("no header") {
                    0
                } else {
                    INFO
                };
                if what.contains("0x8000 wide") {
                    cpu.bus.guest_write_32(INFO + 4, 0x8000);
                }
                let init = if what.ends_with("empty") { 0 } else { 4 };
                let args = [screen, header, init, BITS, INFO, 0];
                let made = bitmap::create_di_bitmap(&mut cpu, &args).unwrap();
                (u32::from(made != 0), number("made="))
            } else {
                let w = if name.contains("wider") { 72 } else { 64 };
                let h = match () {
                    _ if name.contains("shorter") => 32,
                    _ if name.contains("taller") => 48,
                    _ => 40,
                };
                let image = match () {
                    _ if name.starts_with("section1") => {
                        section_of(&mut cpu, 1, &[0, 0xFF_FFFF], w, h, BITS + 0x10_0000)
                    }
                    _ if name.starts_with("mono") => {
                        bitmap::create_bitmap(&mut cpu, &[w, h, 1, 1, 0]).unwrap()
                    }
                    _ => bitmap::create_compatible_bitmap(&mut cpu, &[screen, w, h]).unwrap(),
                };
                let at = if name == "no BITMAPINFO" { 0 } else { INFO };
                let args = [dc, image, 0, 40, BITS, at, 0];
                let returned = bitmap::set_di_bits(&mut cpu, &args).unwrap_or(0);
                if let Some(after) = number("after=") {
                    let made = bitmap::create_compatible_bitmap(&mut cpu, &[dc, 8, 8]).unwrap();
                    let bpp = u32::from(gdi(&mut cpu).bitmap(made).unwrap().bpp);
                    if bpp != after {
                        misses.push(format!("{depth:?} {line}: compatible bitmaps of {bpp}"));
                    }
                }
                (returned, number("returned="))
            };
            let error = crate::win32::last_error(&mut cpu);
            if Some(got.0) != got.1 {
                misses.push(format!("{depth:?} {line}: got {}", got.0));
            }
            if !name.contains("taller") && number("error=") != Some(error) {
                misses.push(format!("{depth:?} {line}: error {error}"));
            }
            ran += 1;
        }
        assert!(ran >= 17, "{ran} cases");
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// RLE codes and bits of 16, 24 and 32 bits go into 1-bit DIB sections
/// as Windows 98 SE put them: by the rule of a monochrome bitmap, white
/// to the section's color nearer white, and 5:6:5 bits by their
/// column in the source in a BitBlt and a StretchDIBits, also from a
/// 16-bit bitmap of the display's format as the Trio64's driver did.
#[test]
fn one_bit_sections_take_windows_entries() {
    let mut misses = Vec::new();
    let mut displays = 0;
    for (depth, log) in GAPS.into_iter().chain(GAPST).chain(GAPSW) {
        let trio64 = log == GAPS[1].1;
        let (mut cpu, screen) = gaps_machine(depth);
        let memory = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
        let other = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
        let mut lines = log.lines().peekable();
        let mut ran = 0;
        // Each section table's two colors (RGB), by name, from the
        // colors: lines, which come before the blits.
        let mut tables: Vec<(String, [u32; 2])> = Vec::new();
        // The table of the last blits, which the offsets lines after them
        // went into.
        let mut current = [0, 0xFF_FFFF];
        while let Some(line) = lines.next() {
            let mut pairs = |first: &str| {
                let mut all = first.to_string();
                while let Some(more) = lines.next_if(|l| l.starts_with(' ')) {
                    all.push_str(more);
                }
                all.split_whitespace()
                    .filter_map(|p| p.split_once(':'))
                    .filter_map(|(v, e)| Some((u32::from_str_radix(v, 16).ok()?, e.parse().ok()?)))
                    .collect::<Vec<(u32, u32)>>()
            };
            let entry = |cpu: &mut Cpu, x: u32| {
                u32::from(cpu.bus.guest_read_8(BITS + 0x10_0000 + x / 8) >> (7 - x % 8) & 1)
            };
            if line.starts_with("colors: rle") && line.contains("section1") {
                let color = |key: &str| {
                    let at = line.find(key).unwrap() + key.len();
                    let c = u32::from_str_radix(&line[at..at + 6], 16).unwrap();
                    // The log has COLORREFs, `section_of` takes RGB.
                    c >> 16 | c & 0xFF00 | (c & 0xFF) << 16
                };
                let table = [color("entry0="), color("entry1=")];
                let name = line.split(" section1 ").nth(1).unwrap();
                let name = name.split(" returned=").next().unwrap().trim();
                if !tables.iter().any(|t| t.0 == name) {
                    tables.push((name.to_string(), table));
                }
                let want = pairs("");
                let four = want.len() == 16;
                let mut codes: Vec<u8> = (0..want.len())
                    .flat_map(|i| [1, if four { i as u8 * 17 } else { i as u8 }])
                    .collect();
                codes.extend([0, 1]);
                let image = section_of(&mut cpu, 1, &table, 256, 1, BITS + 0x10_0000);
                let (bpp, compression) = if four { (4, 2) } else { (8, 1) };
                let size = codes.len() as u32;
                let used = want.len() as u32;
                let header = [40, 256, 1, 1 | bpp << 16, compression, size, 0, 0, used, 0];
                let quads = want.iter().map(|p| p.0);
                for (i, word) in header.into_iter().chain(quads).enumerate() {
                    cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                }
                cpu.bus.guest_write_bytes(BITS, &codes);
                bitmap::set_di_bits(&mut cpu, &[screen, image, 0, 1, BITS, INFO, 0]);
                for (i, &(c, e)) in want.iter().enumerate() {
                    if entry(&mut cpu, i as u32) != e {
                        misses.push(format!("{depth:?} {line}: {c:06x} went to {}", 1 - e));
                    }
                }
                ran += 1;
            } else if let Some(rest) = line.strip_prefix("blits: ")
                && let Some((format, name)) = rest.split_once(", SetDIBits, section1 ")
            {
                // SetDIBits' entries for the first 64 pixels, of 16, 24
                // or 32 bits, from x 0 on.
                let name = name.trim_end_matches(':');
                let table = tables.iter().find(|t| t.0 == name).unwrap().1;
                current = table;
                let want = pairs("");
                let (bpp, compression) = match format {
                    "rgb16 5:5:5" => (16, 0),
                    "rgb16 5:6:5" => (16, 3),
                    "rgb24" => (24, 0),
                    _ => (32, 0),
                };
                let header = [40, 64, 1, 1 | bpp << 16, compression, 0, 0, 0, 0, 0];
                for (i, word) in header.into_iter().chain(MASKS_565).enumerate() {
                    cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                }
                let bytes: Vec<u8> = want
                    .iter()
                    .flat_map(|&(v, _)| v.to_le_bytes().into_iter().take(bpp as usize / 8))
                    .collect();
                cpu.bus.guest_write_bytes(BITS, &bytes);
                let image = section_of(&mut cpu, 1, &table, 64, 1, BITS + 0x10_0000);
                bitmap::set_di_bits(&mut cpu, &[screen, image, 0, 1, BITS, INFO, 0]);
                for (i, &(v, e)) in want.iter().enumerate() {
                    if entry(&mut cpu, i as u32) != e {
                        let got = 1 - e;
                        misses.push(format!("{depth:?} {line} pixel {i}: {v:06x} went to {got}"));
                    }
                }
                ran += 1;
            } else if let Some(rest) = line.strip_prefix("offsets: ")
                && let Some((way, rest)) = rest.split_once(" bits) from ")
                // rust-dos's bitmaps of the display's format are 5:6:5 at
                // 16 bits, as the Trio64's driver made them. The ViRGE's
                // went into 1 bit as 5:5:5 bits do, and at 24 bits in a
                // way no rule tried fits (#4610).
                && (trio64 || !way.contains("display"))
            {
                let digit = |at: usize| u32::from(rest.as_bytes()[at] - b'0');
                let (sx, dx) = (digit(0), digit(5));
                let want = pairs(rest);
                let image = section_of(&mut cpu, 1, &current, 128, 1, BITS + 0x10_0000);
                let header = [40, 128, 1, 1 | 16 << 16, 3, 256, 0, 0, 0, 0];
                for (i, word) in header.into_iter().chain(MASKS_565).enumerate() {
                    cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                }
                let out = INFO - 4;
                let args = [screen, INFO, 0, out, 0, 0];
                let from = bitmap::create_dib_section(&mut cpu, &args).unwrap();
                let at = cpu.bus.guest_read_32(out);
                for (i, &(v, _)) in want.iter().enumerate() {
                    cpu.bus.guest_write_16(at + 2 * (i as u32 + sx), v as u16);
                }
                // A bitmap of the display's format, set from the bits as
                // gaps.c did.
                let from = if way.contains("display") {
                    // The RLE codes above marked `screen`, which gaps.c's
                    // colors kept off it with DCs of their own.
                    *gdi(&mut cpu).dc_mut(screen).unwrap().one_bit = false;
                    let ddb = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 128, 1]);
                    let ddb = ddb.unwrap();
                    cpu.bus.guest_write_bytes(BITS, &[0; 256]);
                    for (i, &(v, _)) in want.iter().enumerate() {
                        cpu.bus.guest_write_16(BITS + 2 * (i as u32 + sx), v as u16);
                    }
                    bitmap::set_di_bits(&mut cpu, &[screen, ddb, 0, 1, BITS, INFO, 0]);
                    ddb
                } else {
                    from
                };
                displays += usize::from(way.contains("display"));
                dc::select_object(&mut cpu, &[memory, image]);
                if way.starts_with("StretchDIBits") {
                    let args = [
                        memory,
                        dx,
                        0,
                        126,
                        1,
                        sx,
                        0,
                        126,
                        1,
                        at,
                        INFO,
                        0,
                        0x00CC_0020,
                    ];
                    bitmap::stretch_di_bits(&mut cpu, &args);
                } else {
                    dc::select_object(&mut cpu, &[other, from]);
                    draw::bit_blt(
                        &mut cpu,
                        &[memory, dx, 0, 126, 1, other, sx, 0, 0x00CC_0020],
                    );
                }
                for (i, &(v, e)) in want.iter().enumerate() {
                    if entry(&mut cpu, i as u32 + dx) != e {
                        misses.push(format!("{depth:?} {way} from {sx} to {dx}: {i} {v:04x}"));
                    }
                }
                ran += 1;
            }
        }
        assert!(ran >= 10, "{ran} cases");
    }
    assert!(
        misses.is_empty(),
        "{} differ:\n{}",
        misses.len(),
        misses.join("\n")
    );
    assert_eq!(displays, 8, "the Trio64's display bitmap lines");
}

/// gaps.c's blits through a bitmap of the display's format on the
/// Trio64 at 16 bits: SetDIBits filled the 5:6:5 bitmap from 16-bit
/// 5:6:5, 24- and 32-bit bits, then BitBlt took it into a 1-bit
/// section. As many pixels differ from SetDIBits straight into the
/// section as in the log, and the first 48 that differ are those it
/// lists. The lines from 5:5:5 bits are left out: rust-dos repeats
/// green's top bit as its sixth there, as the Trio64's GetPixel in the
/// timing logs bears out, and then x=95's 003363 goes to 1 and 1119
/// pixels differ where the log has 1150. The Trio64's rule from 5:6:5
/// into 1 bit is the likelier cause, and no probe has isolated it
/// (#4643).
#[test]
fn trio64_display_bitmaps_take_windows_bits() {
    const BW: u32 = 128;
    const BH: u32 = 32;
    let log = GAPS[1].1;
    let (mut cpu, screen) = gaps_machine(GAPS[1].0);
    let memory = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    let other = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    let section_at = BITS + 0x10_0000;
    let entries = |cpu: &mut Cpu| -> Vec<u32> {
        (0..BW * BH)
            .map(|i| {
                let byte = cpu
                    .bus
                    .guest_read_8(section_at + i / BW * BW / 8 + i % BW / 8);
                u32::from(byte >> (7 - i % 8) & 1)
            })
            .collect()
    };
    let mut misses = Vec::new();
    let mut ran = 0;
    let lines: Vec<&str> = log.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("blits: ") else {
            continue;
        };
        let Some((format, rest)) = rest.split_once(", BitBlt from a display bitmap (16 bits), ")
        else {
            continue;
        };
        let Some(name) = rest.strip_prefix("section1 ") else {
            continue;
        };
        let (name, count) = name.split_once(": ").unwrap();
        let want: usize = count.split(' ').next().unwrap().parse().unwrap();
        // The section's table from its colors: line, COLORREFs.
        let key = format!("colors: rle8 into section1 {name} returned=");
        let colors = lines.iter().find(|l| l.starts_with(&key)).unwrap();
        let color = |key: &str| {
            let at = colors.find(key).unwrap() + key.len();
            let c = u32::from_str_radix(&colors[at..at + 6], 16).unwrap();
            c >> 16 | c & 0xFF00 | (c & 0xFF) << 16
        };
        let table = [color("entry0="), color("entry1=")];
        // blit_source: pixels of three random bytes each, seed 4711.
        let mut seed: u32 = 4711;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) & 0x7FFF
        };
        let (bpp, compression) = match format {
            // Left out until the stored values are known (#4643).
            "rgb16 5:5:5" => continue,
            "rgb16 5:6:5" => (16, 3),
            "rgb24" => (24, 0),
            _ => (32, 0),
        };
        let mut values = Vec::new();
        let mut bytes = Vec::new();
        for _ in 0..BW * BH {
            let (r, g, b) = (rnd() & 255, rnd() & 255, rnd() & 255);
            let v = match format {
                "rgb16 5:5:5" => (r >> 3) << 10 | (g >> 3) << 5 | b >> 3,
                "rgb16 5:6:5" => (r >> 3) << 11 | (g >> 2) << 5 | b >> 3,
                _ => r << 16 | g << 8 | b,
            };
            values.push(v);
            bytes.extend(v.to_le_bytes().into_iter().take(bpp as usize / 8));
        }
        let header = [40, BW, BH, 1 | bpp << 16, compression, 0, 0, 0, 0, 0];
        for (i, word) in header.into_iter().chain(MASKS_565).enumerate() {
            cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
        }
        cpu.bus.guest_write_bytes(BITS, &bytes);
        let image = section_of(&mut cpu, 1, &table, BW, BH, section_at);
        bitmap::set_di_bits(&mut cpu, &[screen, image, 0, BH, BITS, INFO, 0]);
        let reference = entries(&mut cpu);
        let ddb = bitmap::create_compatible_bitmap(&mut cpu, &[screen, BW, BH]).unwrap();
        bitmap::set_di_bits(&mut cpu, &[screen, ddb, 0, BH, BITS, INFO, 0]);
        cpu.bus
            .guest_write_bytes(section_at, &[0; (BW * BH / 8) as usize]);
        dc::select_object(&mut cpu, &[memory, image]);
        dc::select_object(&mut cpu, &[other, ddb]);
        draw::bit_blt(&mut cpu, &[memory, 0, 0, BW, BH, other, 0, 0, 0x00CC_0020]);
        let got = entries(&mut cpu);
        let wrong: Vec<usize> = (0..got.len()).filter(|&i| got[i] != reference[i]).collect();
        if wrong.len() != want {
            misses.push(format!("{line}: {} differ", wrong.len()));
        }
        // The listing of the first 48 that differ.
        let listed: Vec<String> = wrong
            .iter()
            .take(48)
            .map(|&i| {
                let (x, v) = (i as u32 % BW, values[i]);
                format!(
                    "  x={x} value {v:06x} got {}, SetDIBits {}",
                    got[i], reference[i]
                )
            })
            .collect();
        let logged: Vec<&str> = lines[at + 1..]
            .iter()
            .take_while(|l| l.starts_with("  x="))
            .copied()
            .collect();
        if listed != logged {
            let first = listed.iter().zip(&logged).find(|(a, b)| a != b);
            misses.push(format!("{line}: listing differs, first {first:?}"));
        }
        ran += 1;
    }
    assert_eq!(ran, 6, "the display bitmap lines into 1-bit sections");
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// 16-bit 5:5:5 bits into a DIB section of 5:6:5 masks go as a blit
/// takes them, green's top bit repeated as its sixth, so white stays
/// 0xFFFF. A 0 there, which the Trio64's 1150 count fits (above), would
/// make white 0xFFDF (#4643).
#[test]
fn bits_of_555_into_a_565_section_keep_greens_top_bit() {
    let (mut cpu, screen) = gaps_machine(DesktopDepth::HighColor);
    let header = [40, 2, 1, 1 | 16 << 16, 3, 0, 0, 0, 0, 0];
    for (i, word) in header.into_iter().chain(MASKS_565).enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    let out = INFO - 4;
    let section = bitmap::create_dib_section(&mut cpu, &[screen, INFO, 0, out, 0, 0]).unwrap();
    let at = cpu.bus.guest_read_32(out);
    // The bits: BI_RGB, white and green 16 of 31.
    cpu.bus.guest_write_32(INFO + 16, 0);
    cpu.bus.guest_write_bytes(BITS, &[0xFF, 0x7F, 0x00, 0x02]);
    let set = bitmap::set_di_bits(&mut cpu, &[screen, section, 0, 1, BITS, INFO, 0]);
    assert_eq!(set, Some(1));
    assert_eq!(cpu.bus.guest_read_16(at), 0xFFFF);
    assert_eq!(cpu.bus.guest_read_16(at + 2), 0x0420);
}

/// CreateDIBSection makes nothing over 0xFFFF pixels wide or high, with no
/// error, and GetObject gives the sizes as signed 16-bit numbers, as on
/// Windows 98 SE.
#[test]
fn dib_sections_have_windows_size_limit() {
    let (mut cpu, screen) = gaps_machine(DesktopDepth::Palette);
    let mut ran = 0;
    for line in GAPS[0].1.lines() {
        let Some(rest) = line.strip_prefix("sizes: CreateDIBSection ") else {
            continue;
        };
        let size = |s: &str| {
            let (w, h) = s.split_once('x').unwrap();
            (w.parse::<i32>().unwrap(), h.parse::<i32>().unwrap())
        };
        let (w, h) = size(rest.split(' ').next().unwrap());
        let want = size(rest.rsplit(' ').next().unwrap().trim());
        let header = [40, w as u32, h as u32, 1 | 8 << 16, 0, 0, 0, 0, 0, 0];
        for (i, word) in header.into_iter().enumerate() {
            cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
        }
        set_error(&mut cpu, 0);
        let made = bitmap::create_dib_section(&mut cpu, &[screen, INFO, 0, 0, 0, 0]).unwrap();
        assert_eq!(made != 0, rest.contains("made=1"), "{line}");
        assert_eq!(crate::win32::last_error(&mut cpu), 0, "{line}");
        if made != 0 {
            let info = bitmap::bitmap_struct(gdi(&mut cpu).bitmap(made).unwrap());
            let read = |at: usize| i32::from_le_bytes(info[at..at + 4].try_into().unwrap());
            assert_eq!((read(4), read(8)), want, "{line}");
        }
        ran += 1;
    }
    assert_eq!(ran, 12);
}
