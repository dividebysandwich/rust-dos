//! Colors of 16 bits a pixel, against what Windows 98 SE made of them with
//! a Voodoo 3 (fixtures/probe-dib-to-16bit).

use super::surface::{Surface, default_masks};
use super::{bitmap, dc, draw};
use crate::config::DesktopDepth;
use crate::cpu::Cpu;
use crate::win32::user32::paint::get_dc;

const TIB: u32 = 0x0007_0000;
const INFO: u32 = 0x0008_0000;
const OUT: u32 = 0x0009_0000;
const BITS: u32 = 0x0010_0000;

/// Colors and what the probes logged for them: the pixel of a color
/// table's or a SetPixel's, that of a 24-bit pixel, and GetPixel's
/// result after SetPixel (all as 0xRRGGBB or 5-6-5).
const COLORS: [(u32, u16, u16, u32); 12] = [
    (0x00_0000, 0x0000, 0x0000, 0x00_0000),
    // The backdrop of a Bob the Builder scene, keyed on black.
    (0x04_0404, 0x0000, 0x0020, 0x00_0000),
    (0x06_0606, 0x0020, 0x0020, 0x00_0800),
    (0x0B_1D53, 0x00C9, 0x08EA, 0x00_1C50),
    (0x30_66EA, 0x2B3C, 0x333D, 0x30_68E8),
    (0x80_0000, 0x7800, 0x8000, 0x80_0000),
    (0xC0_C0C0, 0xBDF7, 0xC618, 0xC0_C0C0),
    (0xC0_DCC0, 0xBED7, 0xC6F8, 0xC0_DCC0),
    (0xA6_CAF0, 0xA65D, 0xA65E, 0xA8_CCF0),
    (0xD4_D0C8, 0xD678, 0xD699, 0xD8_D0C8),
    (0xFF_00FF, 0xF81F, 0xF81F, 0xFF_00FF),
    (0xFF_FFFF, 0xFFFF, 0xFFFF, 0xFF_FFFF),
];

fn swap(c: u32) -> u32 {
    c >> 16 & 0xFF | c & 0xFF00 | (c & 0xFF) << 16
}

fn machine() -> (Box<Cpu>, u32) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = DesktopDepth::HighColor;
    crate::win32::process(&mut cpu).tib = TIB;
    crate::win32::memory::init_test_pool(&mut cpu.bus);
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    (cpu, screen)
}

/// A memory DC with a bitmap of the display's of `w` by `h`, and the
/// bitmap.
fn sheet(cpu: &mut Cpu, screen: u32, w: u32, h: u32) -> (u32, u32) {
    let hdc = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let ddb = bitmap::create_compatible_bitmap(cpu, &[screen, w, h]).unwrap();
    dc::select_object(cpu, &[hdc, ddb]);
    (hdc, ddb)
}

fn header(cpu: &mut Cpu, w: u32, bpp: u32) {
    for (i, word) in [40, w, 1, 1 | bpp << 16, 0, 0, 0, 0, 0, 0]
        .into_iter()
        .enumerate()
    {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
}

fn pixels(cpu: &mut Cpu, ddb: u32, n: u32) -> Vec<u16> {
    let got = bitmap::get_bitmap_bits(cpu, &[ddb, 2 * n, OUT]);
    assert_eq!(got, Some(2 * n));
    (0..n).map(|x| cpu.bus.guest_read_16(OUT + 2 * x)).collect()
}

/// A color table's colors go a shade darker into 16 bits than 24-bit
/// pixels do. Main cut both off, so the dark background of a sprite,
/// which is black on Windows, wasn't the black that its color key names.
#[test]
fn a_color_tables_colors_lose_half_a_step() {
    let (mut cpu, screen) = machine();
    let n = COLORS.len() as u32;
    let (_, ddb) = sheet(&mut cpu, screen, n, 1);
    header(&mut cpu, n, 8);
    for (i, c) in COLORS.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 40 + 4 * i as u32, c.0);
        cpu.bus.guest_write_8(BITS + i as u32, i as u8);
    }
    bitmap::set_di_bits(&mut cpu, &[screen, ddb, 0, 1, BITS, INFO, 0]);
    let want: Vec<u16> = COLORS.iter().map(|c| c.1).collect();
    assert_eq!(pixels(&mut cpu, ddb, n), want, "8 bits");

    header(&mut cpu, n, 24);
    for (i, c) in COLORS.iter().enumerate() {
        let bytes = &c.0.to_le_bytes()[..3];
        cpu.bus.guest_write_bytes(BITS + 3 * i as u32, bytes);
    }
    bitmap::set_di_bits(&mut cpu, &[screen, ddb, 0, 1, BITS, INFO, 0]);
    let want: Vec<u16> = COLORS.iter().map(|c| c.2).collect();
    assert_eq!(pixels(&mut cpu, ddb, n), want, "24 bits");
}

/// SetPixel takes its color as a color table's, GetPixel gives it back a
/// step brighter than the pixel's top bits, and GetNearestColor gives the
/// same without drawing.
#[test]
fn set_pixel_and_get_pixel_agree() {
    let (mut cpu, screen) = machine();
    let (hdc, ddb) = sheet(&mut cpu, screen, 1, 1);
    for (color, pixel, _, back) in COLORS {
        let nearest = dc::get_nearest_color(&mut cpu, &[hdc, swap(color)]);
        assert_eq!(nearest, Some(swap(back)), "GetNearestColor {color:06X}");
        let set = draw::set_pixel(&mut cpu, &[hdc, 0, 0, swap(color)]);
        assert_eq!(set, Some(swap(back)), "SetPixel {color:06X}");
        assert_eq!(pixels(&mut cpu, ddb, 1), [pixel], "{color:06X}");
        let got = draw::get_pixel(&mut cpu, &[hdc, 0, 0]);
        assert_eq!(got, Some(swap(back)), "GetPixel {color:06X}");
    }
}

/// Every pixel comes back as itself from GetPixel's color through SetPixel
/// and TransparentBlt, and from 32 bits through a blit: programs find
/// their color keys that way.
#[test]
fn colors_of_pixels_name_the_pixels() {
    for masks in [[0xF800, 0x07E0, 0x001F], default_masks(16)] {
        let s = Surface::memory(1, 1, 16, Vec::new(), masks);
        let used = masks[0] | masks[1] | masks[2];
        for v in (0..=0xFFFF).filter(|v| v & used == *v) {
            let color = s.color_ref_of(v);
            assert_eq!(s.value_of(color), v, "SetPixel {v:04X}");
            assert_eq!(s.transparent_value(color), v, "TransparentBlt {v:04X}");
            assert_eq!(s.value_of_deep(s.color_of(v)), v, "32 bits {v:04X}");
        }
    }
}

/// The colors that name green 8 and red 4 for TransparentBlt on Windows.
#[test]
fn transparent_blt_takes_a_step_less_one() {
    let s = Surface::memory(1, 1, 16, Vec::new(), [0xF800, 0x07E0, 0x001F]);
    for (green, value) in [(32, 0x00E0), (33, 0x0100), (36, 0x0100), (37, 0x0120)] {
        assert_eq!(s.transparent_value(green << 8), value, "green {green}");
    }
    assert_eq!(s.transparent_value(0x00_8420), 0x1C00);
    assert_eq!(s.transparent_value(0x00_8421), 0x2400);
}

/// A 16-bit pixel's channels widen to 32 bits with their lowest bit in the
/// new ones.
#[test]
fn deeper_pixels_repeat_the_lowest_bit() {
    let (mut cpu, screen) = machine();
    let (_, ddb) = sheet(&mut cpu, screen, 4, 1);
    for (i, v) in [0x0800u16, 0x1000, 0x0020, 0xFFFF].into_iter().enumerate() {
        cpu.bus.guest_write_16(BITS + 2 * i as u32, v);
    }
    bitmap::set_bitmap_bits(&mut cpu, &[ddb, 8, BITS]);
    header(&mut cpu, 4, 32);
    let lines = bitmap::get_di_bits(&mut cpu, &[screen, ddb, 0, 1, OUT, INFO, 0]);
    assert_eq!(lines, Some(1));
    let got: Vec<u32> = (0..4)
        .map(|x| cpu.bus.guest_read_32(OUT + 4 * x) & 0xFF_FFFF)
        .collect();
    assert_eq!(got, [0x0F_0000, 0x10_0000, 0x00_0700, 0xFF_FFFF]);
}

/// A pattern brush's colors: a color table's a shade darker, a deeper
/// bitmap's as they are, with green's sixth bit 0 for 5:5:5 ones.
#[test]
fn pattern_brushes_take_their_bits_rule() {
    const PATCOPY: u32 = 0x00F0_0021;
    let (mut cpu, screen) = machine();
    let (hdc, ddb) = sheet(&mut cpu, screen, 1, 1);
    for (bpp, want) in [(8, 0x2B3C), (16, 0xCDCA), (24, 0x333D), (32, 0x333D)] {
        header(&mut cpu, 8, bpp);
        cpu.bus.guest_write_32(INFO + 8, 8);
        let bits = INFO + 40 + if bpp == 8 { 1024 } else { 0 };
        for i in 0..64 {
            match bpp {
                8 => cpu.bus.guest_write_8(bits + i, 0),
                _ => {
                    let bytes = &0x30_66EAu32.to_le_bytes()[..bpp as usize / 8];
                    cpu.bus.guest_write_bytes(bits + i * bpp / 8, bytes);
                }
            }
        }
        if bpp == 8 {
            cpu.bus.guest_write_32(INFO + 40, 0x30_66EA);
        }
        let brush = super::create_dib_pattern_brush_pt(&mut cpu, &[INFO, 0]).unwrap();
        dc::select_object(&mut cpu, &[hdc, brush]);
        draw::pat_blt(&mut cpu, &[hdc, 0, 0, 1, 1, PATCOPY]);
        assert_eq!(pixels(&mut cpu, ddb, 1), [want], "{bpp} bits");
    }
}

/// A 16-bit pattern's colors in deeper pixels have a channel's lowest bit
/// in the new ones, as a blit's have, so its white is white.
#[test]
fn a_16_bit_patterns_white_is_white_in_32_bits() {
    const PATCOPY: u32 = 0x00F0_0021;
    let (mut cpu, screen) = machine();
    let hdc = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    header(&mut cpu, 1, 32);
    let section = bitmap::create_dib_section(&mut cpu, &[screen, INFO, 0, 0, 0, 0]).unwrap();
    assert_ne!(section, 0);
    dc::select_object(&mut cpu, &[hdc, section]);
    header(&mut cpu, 8, 16);
    cpu.bus.guest_write_32(INFO + 8, 8);
    for i in 0..64 {
        cpu.bus.guest_write_16(INFO + 40 + 2 * i, 0x7FFF);
    }
    let brush = super::create_dib_pattern_brush_pt(&mut cpu, &[INFO, 0]).unwrap();
    dc::select_object(&mut cpu, &[hdc, brush]);
    draw::pat_blt(&mut cpu, &[hdc, 0, 0, 1, 1, PATCOPY]);
    let got = draw::get_pixel(&mut cpu, &[hdc, 0, 0]);
    assert_eq!(got, Some(0xFF_FFFF));
}

/// GetBitmapBits copies part of a row (main copied whole rows only, and
/// none into a buffer smaller than one).
#[test]
fn bitmap_bits_stop_within_a_row() {
    let (mut cpu, _) = machine();
    let made = bitmap::create_bitmap(&mut cpu, &[5, 3, 1, 16, 0]).unwrap();
    let bytes: Vec<u8> = (1..=30).collect();
    cpu.bus.guest_write_bytes(BITS, &bytes);
    assert_eq!(
        bitmap::set_bitmap_bits(&mut cpu, &[made, 36, BITS]),
        Some(30)
    );
    for (count, want) in [(1, 1), (7, 7), (13, 13), (30, 30), (40, 30)] {
        cpu.bus.guest_write_bytes(OUT, &[0xEE; 48]);
        let got = bitmap::get_bitmap_bits(&mut cpu, &[made, count, OUT]);
        assert_eq!(got, Some(want), "{count} bytes");
        let mut read = [0; 48];
        cpu.bus.guest_read_bytes(OUT, &mut read);
        let want = want as usize;
        assert_eq!(read[..want], bytes[..want], "{count} bytes");
        assert_eq!(read[want], 0xEE, "{count} bytes");
    }
    for count in [0, u32::MAX] {
        super::set_error(&mut cpu, 1234);
        let got = bitmap::get_bitmap_bits(&mut cpu, &[made, count, OUT]);
        assert_eq!(got, Some(0), "{count}");
        assert_eq!(crate::win32::last_error(&mut cpu), 87, "{count}");
    }
    assert_eq!(bitmap::get_bitmap_bits(&mut cpu, &[made, 13, 0]), Some(0));
}

/// TransparentBlt cuts an 8-bit source's colors off into 16 bits, where
/// BitBlt puts them half a step darker, and leaves out the color it is
/// given.
#[test]
fn transparent_blt_cuts_a_color_table_off() {
    let (mut cpu, screen) = machine();
    let n = COLORS.len() as u32;
    let (hdc, ddb) = sheet(&mut cpu, screen, n, 1);
    header(&mut cpu, n, 8);
    for (i, c) in COLORS.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 40 + 4 * i as u32, c.0);
    }
    let made = bitmap::create_dib_section(&mut cpu, &[screen, INFO, 0, OUT, 0, 0]).unwrap();
    let mem = cpu.bus.guest_read_32(OUT);
    let from = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[from, made]);
    for i in 0..n {
        cpu.bus.guest_write_8(mem + i, i as u8);
    }
    cpu.bus.guest_write_bytes(BITS, &[0; 2 * COLORS.len()]);
    bitmap::set_bitmap_bits(&mut cpu, &[ddb, 2 * n, BITS]);
    let args = [hdc, 0, 0, n, 1, from, 0, 0, n, 1, 0xFF_FFFF];
    crate::win32::msimg32::transparent_blt(&mut cpu, &args);
    let mut want: Vec<u16> = COLORS.iter().map(|c| c.2).collect();
    want[COLORS.len() - 1] = 0;
    assert_eq!(pixels(&mut cpu, ddb, n), want);
}

/// A movie's frame of a color table, which is decoded to 24 bits, goes
/// into 16 bits as the table's colors do.
#[test]
fn a_frame_of_a_color_table_takes_its_rule() {
    let n = COLORS.len() as i32;
    let mut frame = Surface::memory(n, 1, 24, Vec::new(), default_masks(24));
    for (i, c) in COLORS.iter().enumerate() {
        frame.put(i as i32, 0, c.0);
    }
    let drawn = frame.as_table_colors([0xF800, 0x07E0, 0x001F]);
    for (i, c) in COLORS.iter().enumerate() {
        assert_eq!(drawn.get(i as i32, 0), c.1 as u32, "{:06X}", c.0);
    }
}

/// A movie's uncompressed 5:5:5 frame, which is decoded to 24 bits, goes
/// into 5:6:5 with 0 for green's sixth bit: white is 0xFFDF.
#[test]
fn a_frame_of_555_pixels_leaves_the_sixth_green_bit_0() {
    let mut frame = Surface::memory(2, 1, 24, Vec::new(), default_masks(24));
    frame.put(0, 0, 0xFF_FFFF);
    frame.put(1, 0, 0x84_8484);
    let frame = frame.as_pixels(default_masks(16));
    let screen = Surface::memory(2, 1, 16, Vec::new(), [0xF800, 0x07E0, 0x001F]);
    let drawn = |x| screen.value_from(&frame, frame.get(x, 0));
    assert_eq!((drawn(0), drawn(1)), (0xFFDF, 0x8410));
}
