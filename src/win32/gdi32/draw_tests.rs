//! Blits from 8-bit DIB sections to the screen, as Wages of War draws
//! its tactical map on a desktop of 256 colours: the pixels they leave,
//! and how long one takes. And blits onto a DIB section in a Voodoo3's
//! memory, as Adrenix draws its HUD through its back buffer's DC.

use super::draw::{Source, Stretch};
use super::surface::{Surface, default_masks};
use super::*;
use crate::config::DesktopDepth;
use crate::video::adapter::Adapter;
use crate::win32::user32::paint::get_dc;

const SRCCOPY: u32 = 0x00CC_0020;

/// Guest memory for the structures the calls read.
const SCRATCH: u32 = 0x0008_0000;

/// Where the DIB sections' bits are.
const BITS: u32 = 0x0010_0000;

/// A machine with a desktop of `depth` on a Voodoo3, as the game runs,
/// and the screen's DC with a palette of `colors` realized.
fn machine(depth: DesktopDepth, colors: &[u32]) -> (Box<Cpu>, u32) {
    machine_on(Adapter::Voodoo3, depth, colors)
}

/// `machine` with a Pentium II, the CPU whose blit times rust-dos
/// had first (`draw::PENTIUM_II`).
fn pii_machine(depth: DesktopDepth, colors: &[u32]) -> (Box<Cpu>, u32) {
    let (mut cpu, screen) = machine(depth, colors);
    cpu.model = crate::cpu::CpuModel::PentiumII;
    (cpu, screen)
}

/// `machine` with the display adapter `adapter`.
fn machine_on(adapter: Adapter, depth: DesktopDepth, colors: &[u32]) -> (Box<Cpu>, u32) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = depth;
    if adapter == Adapter::Voodoo3 {
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
    } else {
        let setup = crate::video::adapter::VideoSetup {
            adapter,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
    }
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    // LOGPALETTE: version 0x300, the count, PC_NOCOLLAPSE entries.
    cpu.bus
        .guest_write_32(SCRATCH, 0x300 | (colors.len() as u32) << 16);
    for (i, &c) in colors.iter().enumerate() {
        cpu.bus
            .guest_write_32(SCRATCH + 4 + 4 * i as u32, c | 0x0400_0000);
    }
    let hpal = palette::create_palette(&mut cpu, &[SCRATCH]).unwrap();
    palette::select_palette(&mut cpu, &[screen, hpal, 0]);
    palette::realize_palette(&mut cpu, &[screen]);
    (cpu, screen)
}

/// A memory DC holding a 640x480 DIB section of 8 bits a pixel, its
/// bits at `bits` in guest memory as CreateDIBSection would place them,
/// its color table `colors` and its pixels `pixel(x, y)`.
fn dib_dc(
    cpu: &mut Cpu,
    bits: u32,
    colors: &[u32],
    top_down: bool,
    pixel: impl Fn(i32, i32) -> u8,
) -> u32 {
    let (w, h) = (640, 480);
    let bitmap = Bitmap {
        width: w,
        height: h,
        bpp: 8,
        planes: 1,
        stride: w as u32,
        bits: Vec::new(),
        dib: Some(Dib {
            bits,
            header: vec![0; 40],
            colors: colors.to_vec(),
            masks: [0; 3],
            top_down,
            compression: 0,
            section: 0,
            offset: 0,
        }),
        dc: 0,
        dimension: (0, 0),
        ..Bitmap::default()
    };
    let dib = add(cpu, Kind::Bitmap { bitmap });
    for y in 0..h {
        let row: Vec<u8> = (0..w).map(|x| pixel(x, y)).collect();
        let stored = if top_down { y } else { h - 1 - y };
        cpu.bus.guest_write_bytes(bits + (stored * w) as u32, &row);
    }
    let mem = dc::create_compatible_dc(cpu, &[0]).unwrap();
    dc::select_object(cpu, &[mem, dib]);
    mem
}

/// The game's palette: shades that the static colors don't have.
fn game_colors() -> Vec<u32> {
    (0..256u32)
        .map(|i| (i * 7 % 256) | (i * 13 % 256) << 8 | (i * 29 % 256) << 16)
        .collect()
}

/// A picture of tiles, every pixel's index from its place.
fn tile_pixel(x: i32, y: i32) -> u8 {
    ((x / 3) ^ (y * 5) ^ (x * y / 64)) as u8
}

fn bit_blt(
    cpu: &mut Cpu,
    dst: u32,
    (x, y, w, h): (i32, i32, i32, i32),
    src: u32,
    sx: i32,
    sy: i32,
) {
    let args = [
        dst, x as u32, y as u32, w as u32, h as u32, src, sx as u32, sy as u32, SRCCOPY,
    ];
    // Done: from a DIB section to the screen's format, rows
    // (`draw::blit_answer`), else 1.
    assert!(draw::bit_blt(cpu, &args).is_some_and(|r| r != 0));
}

/// The screen's rows as GDI works on them.
fn screen_pixels(cpu: &mut Cpu) -> Vec<u8> {
    let (_, h, _, _) = surface::screen(cpu);
    crate::win32::screen::load_desktop(cpu, 0, h as u32)
}

/// A blit of a DIB whose color table is the realized palette puts the
/// system palette entries the palette's entries took, and leaves the
/// rest of the screen.
#[test]
fn a_blit_of_the_palettes_colors_puts_their_system_entries() {
    let colors = game_colors();
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let hpal = gdi(&mut cpu).dc(screen).unwrap().attrs.palette;
    let mapping = gdi(&mut cpu).palette(hpal).unwrap().mapping.clone();
    let before = screen_pixels(&mut cpu);
    bit_blt(&mut cpu, screen, (100, 50, 32, 32), mem, 300, 200);
    let pixels = screen_pixels(&mut cpu);
    for y in 0..480 {
        for x in 0..640 {
            let at = (y * 640 + x) as usize;
            let want = if (100..132).contains(&x) && (50..82).contains(&y) {
                mapping[tile_pixel(200 + x, 150 + y) as usize]
            } else {
                before[at]
            };
            assert_eq!(pixels[at], want, "({x}, {y})");
        }
    }
}

/// The screen's palette in the toolbar tests: 236 colors, which take
/// entries 10 to 245.
fn screen_color(i: u32) -> u32 {
    (i + 10) | (245 - i) << 8 | 100 << 16
}

fn screen_colors() -> Vec<u32> {
    (0..236).map(screen_color).collect()
}

/// A logical palette of `colors`, made with CreatePalette.
fn logical_palette(cpu: &mut Cpu, colors: &[u32]) -> u32 {
    cpu.bus
        .guest_write_32(SCRATCH, 0x300 | (colors.len() as u32) << 16);
    for (i, &c) in colors.iter().enumerate() {
        cpu.bus.guest_write_32(SCRATCH + 4 + 4 * i as u32, c);
    }
    palette::create_palette(cpu, &[SCRATCH]).unwrap()
}

/// A bitmap compatible with `screen`, 63 pixels by 1, in a memory DC
/// with a palette of `colors` realized in the background, and a DIB of
/// those colors drawn into it through the palette, as Memphis Math
/// draws its toolbar's buttons. The bitmap, the DC and the palette.
fn toolbar_bitmap(cpu: &mut Cpu, screen: u32, colors: &[u32]) -> (u32, u32, u32) {
    let hpal = logical_palette(cpu, colors);
    let ddb = bitmap::create_compatible_bitmap(cpu, &[screen, 63, 1]).unwrap();
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    dc::select_object(cpu, &[mem, ddb]);
    palette::select_palette(cpu, &[mem, hpal, 1]);
    palette::realize_palette(cpu, &[mem]);
    let dib = dib_dc(cpu, BITS, colors, false, |x, _| (x % 63) as u8);
    bit_blt(cpu, mem, (0, 0, 63, 1), dib, 0, 0);
    (ddb, mem, hpal)
}

/// The toolbar's colors: each next to one of the screen palette's last
/// 63.
fn toolbar_colors() -> Vec<u32> {
    (0..63).map(|i| screen_color(235 - i) + 1).collect()
}

/// Select `hpal` into the screen's DC with bForceBackground and realize
/// it there, as Memphis Math does in its toolbar's windows.
fn select_in_background(cpu: &mut Cpu, screen: u32, hpal: u32) {
    palette::select_palette(cpu, &[screen, hpal, 1]);
    palette::realize(cpu, screen);
}

/// A palette of 63 colors realized in the background, while the
/// screen's palette holds every free entry, maps them to entries 10 to
/// 72, which keep the screen palette's colors. A DIB of its colors
/// drawn into a bitmap compatible with the screen through it holds
/// those entries (GetBitmapBits reads them on Windows 95 OSR2.5), and a
/// blit of the bitmap to a DC with the screen's palette shows them as
/// they are.
#[test]
fn a_bitmap_drawn_through_a_background_palette_holds_its_entries() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let (ddb, mem, _) = toolbar_bitmap(cpu, screen, &toolbar_colors());
    let held = match gdi(cpu).bitmap(ddb) {
        Some(b) => b.bits[..63].to_vec(),
        None => Vec::new(),
    };
    let entries: Vec<u8> = (10..73).collect();
    assert_eq!(held, entries, "the entries the palette maps to");
    bit_blt(cpu, screen, (0, 0, 63, 1), mem, 0, 0);
    assert_eq!(screen_pixels(cpu)[..63], entries[..]);
}

/// The bitmap blitted to a DC with the palette it was drawn through
/// selected in the background shows the nearest colors the system
/// palette has to the palette's, as on Windows 95 OSR2.5.
#[test]
fn a_bitmap_blitted_through_a_background_palette_shows_its_colors() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let (_, mem, hpal) = toolbar_bitmap(cpu, screen, &toolbar_colors());
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 0, 63, 1), mem, 0, 0);
    let want: Vec<u8> = (0..63).map(|i| 245 - i).collect();
    assert_eq!(
        screen_pixels(cpu)[..63],
        want[..],
        "the screen palette's nearest colors"
    );
}

/// A bitmap whose values were set as they are, as CreateBitmap with
/// bits and SetBitmapBits set them, shows the same through the palette
/// as one a DIB was drawn into: Windows 95 OSR2.5 draws all three the
/// same, and Memphis Math blits its toolbar's buttons from bitmaps
/// CreateBitmap made from the GetBitmapBits of drawn ones.
#[test]
fn a_bitmap_of_raw_values_shows_through_a_background_palette() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let hpal = logical_palette(cpu, &toolbar_colors());
    let plain = bitmap::create_compatible_bitmap(cpu, &[screen, 63, 1]).unwrap();
    if let Some(b) = gdi(cpu).bitmap_mut(plain) {
        b.bits[..63].copy_from_slice(&(10..73).collect::<Vec<u8>>());
    }
    let plain_dc = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    dc::select_object(cpu, &[plain_dc, plain]);
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 0, 63, 1), plain_dc, 0, 0);
    let want: Vec<u8> = (0..63).map(|i| 245 - i).collect();
    assert_eq!(screen_pixels(cpu)[..63], want[..]);
}

/// Made while its palette fills free entries with its colors, and shown
/// after a palette in the foreground took those entries: through the
/// palette in the background, the nearest colors to the palette's;
/// without it, the colors the entries hold now. Windows 95 OSR2.5 does
/// so, and Memphis Math makes its toolbar's buttons before the path
/// screen's palette comes to the foreground.
#[test]
fn a_bitmap_made_in_free_entries_shows_through_a_background_palette() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &[0x0012_3456]);
    let cpu = &mut cpu;
    let other: Vec<u32> = (0..236).map(|i| (i + 10) | (245 - i) << 16).collect();
    // Each next to one of the other palette's, which has no green.
    let colors: Vec<u32> = (0..63).map(|k| other[200 - k] | 0x100).collect();
    let (_, mem, hpal) = toolbar_bitmap(cpu, screen, &colors);
    // The palette's colors fill the free entries, which start at 11.
    assert_eq!(palette::system_colors(cpu)[11..74], colors);
    let front = logical_palette(cpu, &other);
    palette::gdi_select_palette(cpu, screen, front, false);
    palette::realize(cpu, screen);
    bit_blt(cpu, screen, (0, 0, 63, 1), mem, 0, 0);
    let entries: Vec<u8> = (10..73).collect();
    assert_eq!(screen_pixels(cpu)[..63], entries[..], "without the palette");
    let mapping = gdi(cpu).palette(front).unwrap().mapping.clone();
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 0, 63, 1), mem, 0, 0);
    let want: Vec<u8> = (0..63).map(|k| mapping[200 - k]).collect();
    assert_eq!(screen_pixels(cpu)[..63], want[..], "through the palette");
}

/// Probe X2 of #2038's colors: the toolbar's palette, 63 colors.
fn probe_toolbar_color(i: u32) -> u32 {
    200 | (4 * i) << 8 | 50 << 16
}

/// A palette realized again in the background keeps the entries its
/// first realization gave it, even where a palette in the foreground
/// now holds some of its colors elsewhere. A bitmap drawn through it
/// before shows the same colors as one drawn after: the nearest the
/// system palette has to the palette's. Windows 95 OSR2.5 shows these
/// (probe X2 of #2038), and Memphis Math makes its toolbar's buttons
/// before the next screen's palette takes the foreground.
#[test]
fn a_bitmap_shows_its_colors_after_the_foreground_palette_changed() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let colors: Vec<u32> = (0..63).map(probe_toolbar_color).collect();
    let (_, mem, hpal) = toolbar_bitmap(cpu, screen, &colors);
    // B: 236 colors, its entries 30 to 32 the toolbar's 5 to 7.
    let mut b: Vec<u32> = (0..236)
        .map(|i| (245 - i) | 37 << 8 | (i + 10) << 16)
        .collect();
    b[30..33].copy_from_slice(&colors[5..8]);
    let front = logical_palette(cpu, &b);
    palette::gdi_select_palette(cpu, screen, front, false);
    palette::realize(cpu, screen);
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 0, 63, 1), mem, 0, 0);
    let system = palette::system_colors(cpu);
    let shown: Vec<u32> = screen_pixels(cpu)[..63]
        .iter()
        .map(|&v| system[v as usize])
        .collect();
    let mut want = vec![colors[5]; 6];
    want.push(colors[6]);
    want.extend([colors[7]; 2]);
    want.extend([b[42]; 23]);
    want.extend([0x00_8080; 14]);
    want.extend([0x00_FFFF; 17]);
    assert_eq!(shown, want);
}

/// A palette of more colors than the system palette has entries for,
/// realized in the background, maps those left over to the entry of the
/// nearest of its own colors, as it will in the foreground. A bitmap
/// CreateDIBitmap draws through it then shows its colors once the
/// palette is in the foreground. Windows 95 OSR2.5 does so (probe X4 of
/// #2038), and Memphis Math makes its floor's tiles so.
#[test]
fn a_bitmap_made_through_an_overfull_background_palette_shows_its_colors() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    // 236 colors, then 20 next to the 51st.
    let colors: Vec<u32> = (0..256u32)
        .map(|i| match i {
            0..236 => i | 30 << 8 | 180 << 16,
            _ => 50 | (31 + (i & 1)) << 8 | 180 << 16,
        })
        .collect();
    let hpal = logical_palette(cpu, &colors);
    let desktop = get_dc(cpu, &[0]).unwrap();
    palette::select_palette(cpu, &[desktop, hpal, 0]);
    palette::realize_palette(cpu, &[desktop]);
    // BITMAPINFO of a DIB of the colors, 256 by 1.
    let mut header = [40u32, 256, 1].map(u32::to_le_bytes).concat();
    header.extend_from_slice(&[1, 0, 8, 0]);
    header.resize(32, 0);
    header.extend_from_slice(&256u32.to_le_bytes());
    header.resize(40, 0);
    for &c in &colors {
        header.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 0]);
    }
    cpu.bus.guest_write_bytes(SCRATCH, &header);
    cpu.bus
        .guest_write_bytes(BITS, &(0..=255u8).collect::<Vec<u8>>());
    let args = [desktop, SCRATCH, 4, BITS, SCRATCH, 0];
    let ddb = bitmap::create_di_bitmap(cpu, &args).unwrap();
    let held = gdi(cpu).bitmap(ddb).map(|b| b.bits[..256].to_vec());
    let mut want: Vec<u8> = (10..=245).collect();
    want.extend([60; 20]);
    assert_eq!(held, Some(want), "the entries it maps to");
    palette::gdi_select_palette(cpu, screen, hpal, false);
    palette::realize(cpu, screen);
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    dc::select_object(cpu, &[mem, ddb]);
    bit_blt(cpu, screen, (0, 0, 256, 1), mem, 0, 0);
    let system = palette::system_colors(cpu);
    let shown: Vec<u32> = screen_pixels(cpu)[236..256]
        .iter()
        .map(|&v| system[v as usize])
        .collect();
    assert_eq!(shown, vec![colors[50]; 20]);
}

/// A bitmap compatible with `screen`, 63 pixels by 1, of the values 10
/// to 72, in a memory DC: the DC.
fn raw_bitmap(cpu: &mut Cpu, screen: u32) -> u32 {
    let plain = bitmap::create_compatible_bitmap(cpu, &[screen, 63, 1]).unwrap();
    if let Some(b) = gdi(cpu).bitmap_mut(plain) {
        b.bits[..63].copy_from_slice(&(10..73).collect::<Vec<u8>>());
    }
    let plain_dc = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    dc::select_object(cpu, &[plain_dc, plain]);
    plain_dc
}

/// A copy within the screen through a palette in the background keeps
/// the entries it copies: they are what the screen shows, which no
/// palette drew them through.
#[test]
fn a_copy_within_the_screen_keeps_its_values_through_a_background_palette() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let raw = raw_bitmap(cpu, screen);
    bit_blt(cpu, screen, (0, 0, 63, 1), raw, 0, 0);
    let hpal = logical_palette(cpu, &toolbar_colors());
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 1, 63, 1), screen, 0, 0);
    let width = surface::screen(cpu).0 as usize;
    let entries: Vec<u8> = (10..73).collect();
    assert_eq!(screen_pixels(cpu)[width..width + 63], entries[..]);
}

/// A bitmap's value that a PC_EXPLICIT entry of a palette in the
/// background names is the system palette's entry itself: the entry's
/// color in the palette is only the index.
#[test]
fn a_bitmap_shows_its_values_through_explicit_entries() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &screen_colors());
    let cpu = &mut cpu;
    let raw = raw_bitmap(cpu, screen);
    let explicit: Vec<u32> = (10..73)
        .map(|i| i | (palette::PC_EXPLICIT as u32) << 24)
        .collect();
    let hpal = logical_palette(cpu, &explicit);
    select_in_background(cpu, screen, hpal);
    bit_blt(cpu, screen, (0, 0, 63, 1), raw, 0, 0);
    let entries: Vec<u8> = (10..73).collect();
    assert_eq!(screen_pixels(cpu)[..63], entries[..]);
}

/// SetPixel's value of each of `colors` in a DIB section of `bpp` bits
/// whose DIB_PAL_COLORS table has zeros, or 0, 1, 2 and so on for
/// `identity`, and the section's first two colors. `entries` are the
/// palette selected before the section is made, or after it.
fn section_values(
    bpp: u32,
    identity: bool,
    entries: &[u32],
    before: bool,
    colors: &[u32],
) -> (Vec<u8>, [u32; 2]) {
    let (mut cpu, _) = machine(DesktopDepth::HighColor, &screen_colors());
    let cpu = &mut cpu;
    crate::win32::memory::init_test_pool(&mut cpu.bus);
    let hpal = logical_palette(cpu, entries);
    let mem = dc::create_compatible_dc(cpu, &[0]).unwrap();
    if before {
        palette::select_palette(cpu, &[mem, hpal, 0]);
    }
    let header = [40, 32, 32u32.wrapping_neg(), 1 | bpp << 16, 0, 0, 0, 0, 0, 0];
    for (i, w) in header.iter().enumerate() {
        cpu.bus.guest_write_32(SCRATCH + 4 * i as u32, *w);
    }
    for i in 0..1 << bpp {
        let index = if identity { i as u16 } else { 0 };
        cpu.bus.guest_write_16(SCRATCH + 40 + 2 * i, index);
    }
    let args = [mem, SCRATCH, 1, 0, 0, 0];
    let section = bitmap::create_dib_section(cpu, &args).unwrap();
    assert_ne!(section, 0);
    dc::select_object(cpu, &[mem, section]);
    if !before {
        palette::select_palette(cpu, &[mem, hpal, 0]);
    }
    let values = colors
        .iter()
        .map(|&color| {
            draw::set_pixel(cpu, &[mem, 0, 0, color]);
            let s = surface::Surface::load(cpu, surface::Target::Bitmap(section), 0, 1).unwrap();
            s.data[0] >> (8 - bpp)
        })
        .collect();
    let s = surface::Surface::load(cpu, surface::Target::Bitmap(section), 0, 1).unwrap();
    (values, [s.colors[0], s.colors[1]])
}

/// The PALETTEINDEX of a PC_EXPLICIT entry draws the number the entry
/// names in a DIB section, whatever color the section has there, and an
/// index past the palette's end is its first entry, as Windows 98 SE
/// draws them (fixtures/probe-dib-explicit-palette). Brandish 4's text is
/// PALETTEINDEX(1) in a section whose two colors are both black, and
/// didn't show.
#[test]
fn an_explicit_entry_draws_its_number_in_a_dib_section() {
    const INDEX: u32 = 0x0100_0000;
    let explicit = |i: u32| i | (palette::PC_EXPLICIT as u32) << 24;
    let colors = [INDEX, INDEX + 1, INDEX + 2, INDEX + 3, 0, 1, 0xFF_FFFF];
    for bpp in [1, 4, 8] {
        let palette = [explicit(0), explicit(1)];
        let (values, table) = section_values(bpp, false, &palette, false, &colors);
        assert_eq!(values, [0, 1, 0, 0, 0, 0, 0], "{bpp} bits, 0 and 1");
        assert_eq!(table, [0, 0]);
        let palette = [explicit(1), explicit(0)];
        let (values, _) = section_values(bpp, false, &palette, false, &colors);
        assert_eq!(values, [1, 0, 1, 1, 0, 0, 0], "{bpp} bits, 1 and 0");
    }
    // Entries without the flag draw the nearest color of the table, and
    // an explicit entry in the table is the system palette's color.
    let white_black = [0xFF_FFFF, 0];
    let (values, table) = section_values(1, true, &white_black, true, &colors[..4]);
    assert_eq!((values, table), (vec![0, 1, 0, 0], [0xFF_FFFF, 0]));
    let (_, table) = section_values(1, true, &[explicit(1), explicit(0)], true, &[]);
    assert_eq!(table, [0x80, 0]);
    // The 16 VGA colors over and over, and black past the palette's end.
    let (_, table) = section_values(1, true, &[explicit(100)], true, &[]);
    assert_eq!(table, [0x80_0000, 0]);
}

/// On a surface without a color table, the PALETTEINDEX of a PC_EXPLICIT
/// entry is one of the 16 VGA colors, as on Windows 98 SE.
#[test]
fn an_explicit_entry_is_a_vga_color_without_a_color_table() {
    let (mut cpu, screen) = machine(DesktopDepth::TrueColor32, &screen_colors());
    let explicit: Vec<u32> = (0..256)
        .map(|i| i | (palette::PC_EXPLICIT as u32) << 24)
        .collect();
    let hpal = logical_palette(&mut cpu, &explicit);
    palette::select_palette(&mut cpu, &[screen, hpal, 0]);
    let vga = [(1, 0x80), (10, 0xFF00), (40, 0x80_8080), (100, 0x80_0000), (255, 0xFF_FFFF)];
    for (index, color) in vga {
        draw::set_pixel(&mut cpu, &[screen, 0, 0, 0x0100_0000 | index]);
        assert_eq!(draw::get_pixel(&mut cpu, &[screen, 0, 0]), Some(color), "{index}");
    }
}

/// The table of a DIB given to SetDIBits and the like with
/// DIB_PAL_COLORS: an index past the palette's end is the first entry,
/// where a section has black, and an explicit entry's VGA color has no
/// blue on a 16-bit desktop, as on Windows 98 SE.
#[test]
fn an_index_past_the_palette_in_a_given_dib_is_its_first_entry() {
    let (mut cpu, screen) = machine(DesktopDepth::HighColor, &screen_colors());
    let explicit = |i: u32| i | (palette::PC_EXPLICIT as u32) << 24;
    let hpal = logical_palette(&mut cpu, &[0x12_3456, explicit(40), explicit(1)]);
    palette::select_palette(&mut cpu, &[screen, hpal, 0]);
    for (i, w) in [40, 4, 1, 1 | 8 << 16, 0, 0, 0, 0, 4, 0].iter().enumerate() {
        cpu.bus.guest_write_32(SCRATCH + 4 * i as u32, *w);
    }
    for (i, index) in [1u16, 2, 3, 100].iter().enumerate() {
        cpu.bus.guest_write_16(SCRATCH + 40 + 2 * i as u32, *index);
    }
    let info = bitmap::read_info(&mut cpu, SCRATCH, 1, screen).unwrap();
    assert_eq!(info.colors, [0x8080, 0x80, 0x12_3456, 0x12_3456]);
    let map = palette::DeviceMap::new(&mut cpu, hpal);
    assert_eq!((map.index(3), map.index(100)), (map.index(0), map.index(0)));
}

/// GetNearestColor in a DIB section with a color table is the table's
/// nearest color, as on Windows 98 SE.
#[test]
fn the_nearest_color_in_a_dib_section_is_one_of_its_table() {
    let (mut cpu, _) = machine(DesktopDepth::HighColor, &screen_colors());
    let mem = dib_dc(&mut cpu, BITS, &[0x80, 0xF0_FBFF], false, |_, _| 0);
    for (color, nearest) in [(0, 0x80), (0xFF_FFFF, 0xF0_FBFF), (0x01_0000, 0x80)] {
        let given = dc::get_nearest_color(&mut cpu, &[mem, color]);
        assert_eq!(given, Some(nearest), "{color:06X}");
    }
}

/// Blits of every kind a fast path could take or has to leave to the
/// one that works a pixel at a time: tiles, the whole screen, ones cut
/// by the screen's and the DIB's edges, through a clip region of several
/// rectangles and a moved viewport, mirrored and stretched ones, other
/// raster operations, a top-down DIB and one whose colors aren't the
/// palette's. A hash of the screen after them.
fn blit_everything(depth: DesktopDepth) -> u64 {
    let mut cpu = blit_everything_on(Adapter::Voodoo3, depth);
    fnv(&screen_pixels(&mut cpu))
}

/// The blits of `blit_everything` on the display adapter `adapter`.
fn blit_everything_on(adapter: Adapter, depth: DesktopDepth) -> Box<Cpu> {
    let colors = game_colors();
    let (mut cpu, screen) = machine_on(adapter, depth, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let grays: Vec<u32> = (0..256u32).map(|i| i * 0x01_0101).collect();
    let other = BITS + 640 * 480;
    let gray = dib_dc(&mut cpu, other, &grays, true, |x, y| (x + 2 * y) as u8);
    let blits = [
        ((0, 0, 640, 480), 0, 0),
        ((100, 50, 32, 32), 300, 200),
        ((620, 470, 32, 32), 10, 10),
        ((-10, -5, 32, 32), 600, 460),
        ((5, 7, 1, 1), 639, 479),
        ((40, 40, 64, 3), 0, 478),
        ((200, 300, 0, 10), 0, 0),
    ];
    for (r, sx, sy) in blits {
        bit_blt(&mut cpu, screen, r, mem, sx, sy);
    }
    bit_blt(&mut cpu, screen, (300, 20, 40, 40), gray, 100, 100);
    // Mirrored, and stretched.
    bit_blt(&mut cpu, screen, (400, 100, -20, 16), mem, 33, 44);
    let neg = |v: i32| v as u32;
    let args = [screen, 450, 150, neg(-20), 16, mem, 33, 44, 20, 16, SRCCOPY];
    assert_eq!(draw::stretch_blt(&mut cpu, &args), Some(TRUE));
    // From a DIB section to the screen, the display driver's rows: the
    // source's of a stretch, the section's of a copy (`draw::blit_answer`).
    let args = [screen, 500, 200, 50, 30, mem, 1, 2, 25, 40, SRCCOPY];
    assert_eq!(draw::stretch_blt(&mut cpu, &args), Some(40));
    // SRCINVERT and NOTSRCCOPY.
    let mut args = [screen, 10, 300, 48, 48, mem, 77, 99, 0x0066_0046];
    assert_eq!(draw::bit_blt(&mut cpu, &args), Some(480));
    args[8] = 0x0033_0008;
    args[1] = 70;
    assert_eq!(draw::bit_blt(&mut cpu, &args), Some(480));
    // A clip region with a hole, and the viewport moved.
    dc::exclude_clip_rect(&mut cpu, &[screen, 220, 220, 240, 240]);
    dc::set_viewport_org_ex(&mut cpu, &[screen, 7, 3, 0]);
    bit_blt(&mut cpu, screen, (200, 200, 64, 64), mem, 50, 60);
    bit_blt(&mut cpu, screen, (210, 260, 64, 64), gray, 5, 6);
    // Between bitmaps, cut by their edges: into the top-down DIB, whose
    // rows go back to the program's memory, and into a bitmap of GDI's,
    // from itself too; then from each onto the screen.
    bit_blt(&mut cpu, gray, (600, 10, 64, 20), mem, 7, 9);
    bit_blt(&mut cpu, gray, (-8, 470, 30, 30), mem, 100, 100);
    let ddb = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 300, 200]).unwrap();
    let dev = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[dev, ddb]);
    bit_blt(&mut cpu, dev, (0, 0, 300, 200), mem, 0, 0);
    bit_blt(&mut cpu, dev, (250, 150, 64, 64), gray, 590, 0);
    bit_blt(&mut cpu, dev, (10, 20, 30, 40), dev, 15, 25);
    bit_blt(&mut cpu, screen, (330, 0, 300, 200), dev, 0, 0);
    bit_blt(&mut cpu, screen, (0, 400, 640, 80), gray, 0, 400);
    bit_blt(&mut cpu, screen, (560, 0, 80, 40), gray, 560, 0);
    cpu
}

fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The palette is realized in GetDC(NULL)'s DC, in the background, so
/// the colors of the gray DIB take the entries that the nearest of the
/// palette's own colors got on the screen (`DeviceMap::on_screen`,
/// fixtures/probe-background-palette, "diboff").
#[test]
fn blits_to_the_palette_screen_leave_the_same_pixels() {
    let mut cpu = blit_everything_on(Adapter::Voodoo3, DesktopDepth::Palette);
    let pixels = screen_pixels(&mut cpu);
    let state = gdi(&mut cpu);
    let palette = state.palette(state.last_realized).unwrap();
    // The part of the gray blit to (300, 20) that no later one covers.
    for (x, y) in (20..60).flat_map(|y| (300..330).map(move |x| (x, y))) {
        let gray = (x - 200 + 2 * (y + 80)) % 256;
        let far = |e: &[u8; 4]| e[..3].iter().map(|&v| (v as i32 - gray).pow(2)).sum::<i32>();
        let nearest = palette.entries.iter().map(far).min().unwrap();
        let value = pixels[(y * 640 + x) as usize];
        let entries = palette.entries.iter().zip(palette.screen.iter());
        let mut own = entries.filter(|&(e, _)| far(e) == nearest);
        assert!(own.any(|(_, &i)| i == value), "({x}, {y}): {value}");
    }
    let hash = fnv(&pixels);
    assert_eq!(hash, 0x03bc_e3bc_7f25_f2c4, "{hash:#018x}");
}

/// The Voodoo3's own desktop is 16 bits a pixel. SRCINVERT and NOTSRCCOPY
/// work on those pixels, after the source's color is one of them
/// (fixtures/probe-dib-to-16bit, `screen16`).
#[test]
fn blits_to_the_16_bit_screen_leave_the_same_pixels() {
    let hash = blit_everything(DesktopDepth::Adapter);
    assert_eq!(hash, 0xf7e8_2dbe_59b5_823d, "{hash:#018x}");
}

/// The Voodoo3's desktop of `windows_color_depth=32` holds what an S3
/// Trio's own 32-bit desktop does after the same blits, and the card's
/// scanout shows it as the Trio's does: through its lookup table, bypassed.
#[test]
fn blits_to_the_voodoo3s_32_bit_screen_match_the_trios() {
    use crate::video::{Frame, frame_size, render_screen};
    let shown = |cpu: &mut Cpu| {
        let (width, height) = frame_size(&cpu.bus);
        let mut frame = Frame::new(width, height);
        cpu.bus.vga.mark_dirty_full();
        render_screen(&mut frame, &cpu.bus);
        ((width, height), frame.rgba)
    };
    let mut card = blit_everything_on(Adapter::Voodoo3, DesktopDepth::TrueColor32);
    let mut trio = blit_everything_on(Adapter::S3, DesktopDepth::Adapter);
    let m = crate::win32::screen::mode(&card).unwrap();
    assert_eq!((m.width, m.height, m.bpp, m.pitch), (640, 480, 32, 2560));
    assert_eq!(crate::win32::screen::mode(&trio), Some(m));
    let pixels = screen_pixels(&mut card);
    assert_eq!(pixels.len(), 640 * 480 * 4);
    assert!(pixels == screen_pixels(&mut trio));
    let (size, picture) = shown(&mut card);
    assert_eq!(size, (640, 480));
    assert!(picture == shown(&mut trio).1);
}

/// A blit from a 16-bit bitmap to a monochrome one compares each pixel
/// with the source DC's background color as the bitmap stores it. The
/// white of 5:5:5 bits is 0xFFDF in a 5:6:5 bitmap, which RGB(255, 252,
/// 255) names, as Chaos Overlords' transparent blits need, and the
/// display's own white isn't (fixtures/probe-dib-to-16bit, `bitmap to 1
/// bit`).
#[test]
fn a_blit_to_monochrome_matches_the_background_color_as_stored() {
    let (mut cpu, screen) = machine(DesktopDepth::Adapter, &game_colors());
    let cpu = &mut cpu;
    let color = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let pixels = bitmap::create_compatible_bitmap(cpu, &[screen, 4, 1]).unwrap();
    for (i, v) in [40, 4, 1, 1 | 16 << 16, 0, 0, 0, 0, 0, 0]
        .into_iter()
        .enumerate()
    {
        cpu.bus.guest_write_32(SCRATCH + 4 * i as u32, v);
    }
    for (x, v) in [0x7FFFu16, 0x001F, 0x7BFF, 0x7FDF].into_iter().enumerate() {
        cpu.bus.guest_write_16(BITS + 2 * x as u32, v);
    }
    bitmap::set_di_bits(cpu, &[screen, pixels, 0, 1, BITS, SCRATCH, 0]);
    dc::select_object(cpu, &[color, pixels]);
    let mono = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let mask = bitmap::create_bitmap(cpu, &[4, 1, 1, 1, 0]).unwrap();
    dc::select_object(cpu, &[mono, mask]);
    let marked = |cpu: &mut Cpu, background| -> Vec<u32> {
        dc::set_bk_color(cpu, &[color, background]);
        bit_blt(cpu, mono, (0, 0, 4, 1), color, 0, 0);
        (0..4)
            .filter(|x| draw::get_pixel(cpu, &[mono, *x, 0]) == Some(0xFF_FFFF))
            .collect()
    };
    for background in [0xFF_FDFF, 0xFF_FCFF, 0xFF_FBFF] {
        assert_eq!(marked(cpu, background), [0], "{background:06X}");
    }
    assert_eq!(marked(cpu, 0xFF_FFFF), [0u32; 0]);
    draw::set_pixel(cpu, &[color, 1, 0, 0xFF_FFFF]);
    assert_eq!(marked(cpu, 0xFF_FFFF), [1]);
    assert_eq!(marked(cpu, 0xFF_FEFF), [1]);
}

/// From a bitmap with a color table, the background color is the index
/// of its nearest color, and only pixels of that index match it: the
/// table's second white doesn't, nor does a color near the background.
#[test]
fn a_blit_to_monochrome_matches_the_background_colors_index() {
    let (mut cpu, screen) = machine(DesktopDepth::Adapter, &game_colors());
    let cpu = &mut cpu;
    let colors = [0x00_00FF, 0xFF_FFFF, 0xFF_FFFF, 0xF0_F0F0];
    let color = dib_dc(cpu, BITS, &colors, true, |x, _| (x % 4) as u8);
    let mono = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let mask = bitmap::create_bitmap(cpu, &[4, 1, 1, 1, 0]).unwrap();
    dc::select_object(cpu, &[mono, mask]);
    dc::set_bk_color(cpu, &[color, 0xFF_FCFF]);
    bit_blt(cpu, mono, (0, 0, 4, 1), color, 0, 0);
    let got: Vec<u32> = (0..4)
        .map(|x| draw::get_pixel(cpu, &[mono, x, 0]).unwrap())
        .collect();
    assert_eq!(got, [0, 0xFF_FFFF, 0, 0]);
}

/// A background color given as the PALETTEINDEX of a PC_EXPLICIT entry,
/// or as a DIBINDEX, matches the pixels of the value it draws, whatever
/// their color is, as on Windows 98 SE.
#[test]
fn a_blit_to_monochrome_matches_an_explicit_entrys_number() {
    let (mut cpu, screen) = machine(DesktopDepth::Adapter, &game_colors());
    let cpu = &mut cpu;
    let color = dib_dc(cpu, BITS, &[0; 256], true, |x, _| (x % 4) as u8);
    let explicit = |i: u32| i | (palette::PC_EXPLICIT as u32) << 24;
    let hpal = logical_palette(cpu, &[explicit(3), explicit(1)]);
    palette::select_palette(cpu, &[color, hpal, 0]);
    let mono = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let mask = bitmap::create_bitmap(cpu, &[4, 1, 1, 1, 0]).unwrap();
    dc::select_object(cpu, &[mono, mask]);
    for (background, x) in [(0x0100_0000, 3), (0x0100_0001, 1), (0x10FF_0002, 2)] {
        dc::set_bk_color(cpu, &[color, background]);
        bit_blt(cpu, mono, (0, 0, 4, 1), color, 0, 0);
        let marked: Vec<u32> = (0..4)
            .filter(|&x| draw::get_pixel(cpu, &[mono, x, 0]) == Some(0xFF_FFFF))
            .collect();
        assert_eq!(marked, [x], "{background:08X}");
    }
}

/// WinGStretchBlt, WING32's and the 16-bit WING.DLL's, drops rows and
/// columns where StretchBlt in the DC's BLACKONWHITE ANDs them, as it
/// does from an 8-bit section on a 32-bit desktop, not on one of 8 or 16
/// bits ("8 to bitmap" in fixtures/probe-stretch-sections): indices 1
/// (red) and 2 (green) shrunk to one pixel show one of them, not the
/// white of index 0 that StretchBlt gives, and the DC keeps its mode.
#[test]
fn a_wing_shrink_drops_pixels_whatever_the_dcs_mode() {
    let (mut cpu, screen) = machine(DesktopDepth::TrueColor32, &game_colors());
    let cpu = &mut cpu;
    let colors = [0xFF_FFFF, 0xFF_0000, 0x00_FF00];
    let src = dib_dc(cpu, BITS, &colors, true, |x, _| (x % 2 + 1) as u8);
    let dst = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let pixels = bitmap::create_compatible_bitmap(cpu, &[screen, 2, 1]).unwrap();
    dc::select_object(cpu, &[dst, pixels]);
    let args = [dst, 0, 0, 1, 1, src, 0, 0, 4, 1, SRCCOPY];
    assert_eq!(draw::stretch_blt(cpu, &args), Some(TRUE));
    assert_eq!(draw::get_pixel(cpu, &[dst, 0, 0]), Some(0xFF_FFFF));
    let args = [dst, 1, 0, 1, 1, src, 0, 0, 4, 1];
    assert_eq!(crate::win32::wing_stretch_blt(cpu, &args), Some(TRUE));
    let got = draw::get_pixel(cpu, &[dst, 1, 0]).unwrap();
    let either = [0xFF_0000, 0x00_FF00, 0x00_00FF];
    assert!(either.contains(&got), "{got:06X}");
    let mode = dc::get_stretch_blt_mode(cpu, &[dst]);
    assert_eq!(mode, Some(dc::BLACKONWHITE));
}

/// How long the game's blits take: a 32x32 tile and the whole screen.
/// `cargo test --release --lib gdi32::draw_tests::bench -- --ignored
/// --nocapture`.
#[test]
#[ignore]
fn bench_bit_blt_dib_to_palette_screen() {
    let colors = game_colors();
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let time = |cpu: &mut Cpu, r, n: u32| {
        let start = std::time::Instant::now();
        for i in 0..n {
            let (sx, sy) = ((i * 32 % 600) as i32, (i * 32 % 440) as i32);
            bit_blt(cpu, screen, r, mem, sx, sy);
        }
        start.elapsed().as_secs_f64() * 1e6 / n as f64
    };
    let tile = time(&mut cpu, (164, 164, 32, 32), 20_000);
    let full = time(&mut cpu, (0, 0, 640, 480), 200);
    println!("32x32: {tile:.2} us a blit, 640x480: {full:.1} us a blit");
}

/// The emulated nanoseconds `f` takes.
fn emulated_ns(cpu: &mut Cpu, f: impl FnOnce(&mut Cpu)) -> u64 {
    let start = cpu.bus.clock.now_ns();
    f(cpu);
    cpu.bus.clock.now_ns() - start
}

/// Blits take the emulated time a Pentium II 350 with a Voodoo3 took
/// for them: a copy from memory to the screen the call's 12.5 us and
/// 18 ns a byte the mode's pixels take, one from memory to memory
/// 10.7 us and 2.2 ns a byte, and a copy within the screen, which the
/// card's blitter does, the call's time only.
#[test]
fn blits_take_the_time_a_period_pc_took() {
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let to_screen = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (0, 0, 344, 209), mem, 0, 0)
    });
    let want = 12_500 + 344 * 209 * 18;
    assert!(
        to_screen.abs_diff(want) < want / 100,
        "{to_screen} ns, {want} wanted"
    );
    let other = dib_dc(&mut cpu, BITS + 0x5_0000, &colors, false, tile_pixel);
    let to_memory = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, other, (0, 0, 344, 209), mem, 0, 0)
    });
    let want = 10_700 + 344 * 209 * 22 / 10;
    assert!(
        to_memory.abs_diff(want) < want / 100,
        "{to_memory} ns, {want} wanted"
    );
    let within = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (0, 0, 344, 209), screen, 10, 10)
    });
    assert!(within.abs_diff(12_500) < 200, "{within} ns");
}

/// The RLE8 codes the upload probe (fixtures/probe-gdi-upload) times:
/// `runs` encoded runs a row that cover it, a line end after each row.
fn probe_rle8(width: u32, height: u32, runs: u32) -> Vec<u8> {
    let mut codes = Vec::new();
    for row in 0..height {
        for part in 0..runs {
            let n = width / runs + u32::from(part < width % runs);
            codes.extend_from_slice(&[n as u8, ((row + part * 7) % 256) as u8]);
        }
        codes.extend_from_slice(&[0, 0]);
    }
    codes.extend_from_slice(&[0, 1]);
    codes
}

/// Put a BITMAPINFO of `width` by `height`, `bpp` bits a pixel and
/// `compression`, with a color table of `colors` (256 if 0), at `info`,
/// and `bits` at BITS.
#[allow(clippy::too_many_arguments)]
fn put_dib(
    cpu: &mut Cpu,
    info: u32,
    width: u32,
    height: u32,
    bpp: u32,
    compression: u32,
    colors: u32,
    bits: &[u8],
) {
    let header = [
        40,
        width,
        height,
        1 | (bpp << 16),
        compression,
        bits.len() as u32,
        0,
        0,
        colors,
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(info + 4 * i as u32, word);
    }
    for i in 0..256u32 {
        cpu.bus
            .guest_write_32(info + 40 + 4 * i, i | (i ^ 0x31) << 8 | (255 - i) << 16);
    }
    cpu.bus.guest_write_bytes(BITS, bits);
}

/// SetDIBits of the DIB at `info` into `bitmap`: its emulated time.
fn upload_ns(cpu: &mut Cpu, screen: u32, bitmap: u32, info: u32, lines: u32) -> u64 {
    emulated_ns(cpu, |cpu| {
        let set = bitmap::set_di_bits(cpu, &[screen, bitmap, 0, lines, BITS, info, 0]);
        assert_eq!(set, Some(lines));
    })
}

/// Uploads take the time Windows 98 SE took for them on the period PC
/// at the speed it ran the probe's game-like loop: these are the
/// probe's times, on a Pentium II 350 and a 486DX2-66 at an 8-bit
/// desktop (fixtures/probe-gdi-upload/results), within the model's
/// error. The first upload of a color table also takes the time of
/// building GDI's translation from it.
#[test]
fn uploads_take_the_time_windows_took_on_the_period_pc() {
    use crate::cpu::CpuModel;
    let (width, height) = (416, 158);
    // Each model, the instructions a ms it ran the loop at, and the
    // probe's times of 28 runs a row, 16-pixel literal packets,
    // half of each row by deltas, and uncompressed 8 and 24 bits.
    let cases = [
        (
            CpuModel::PentiumII,
            102_494,
            [642_307, 986_220, 249_500, 576_036, 1_291_237],
        ),
        (
            CpuModel::I486,
            13_569,
            [6_921_052, 30_650_000, 1_865_671, 7_859_375, 37_250_000],
        ),
    ];
    for (model, cycles, [encoded, literal, delta, rgb8, rgb24]) in cases {
        let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
        cpu.model = model;
        cpu.bus.set_cycles_per_ms(cycles);
        let info = SCRATCH + 0x1000;
        let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, width, height]).unwrap();
        let near = |ns: u64, measured: u64| {
            assert!(
                ns.abs_diff(measured) * 100 <= measured * 6,
                "{model:?}: {ns} ns, measured {measured}"
            );
        };

        let codes = probe_rle8(width, height, 28);
        put_dib(&mut cpu, info, width, height, 8, 1, 0, &codes);
        let first = upload_ns(&mut cpu, screen, bitmap, info, height);
        near(upload_ns(&mut cpu, screen, bitmap, info, height), encoded);
        assert!(first > encoded, "{model:?}: a new table takes longer");

        let mut codes = Vec::new();
        for row in 0..height {
            for _ in 0..width / 16 {
                codes.extend_from_slice(&[0, 16]);
                codes.extend((0..16).map(|k| ((row + k) % 256) as u8));
            }
            codes.extend_from_slice(&[0, 0]);
        }
        codes.extend_from_slice(&[0, 1]);
        put_dib(&mut cpu, info, width, height, 8, 1, 0, &codes);
        near(upload_ns(&mut cpu, screen, bitmap, info, height), literal);

        let mut codes = Vec::new();
        for row in 0..height {
            codes.extend_from_slice(&[
                (width / 4) as u8,
                (row % 256) as u8,
                0,
                2,
                (width / 4) as u8,
                0,
            ]);
            codes.extend_from_slice(&[(width / 4) as u8, ((row + 1) % 256) as u8, 0, 0]);
        }
        codes.extend_from_slice(&[0, 1]);
        put_dib(&mut cpu, info, width, height, 8, 1, 0, &codes);
        near(upload_ns(&mut cpu, screen, bitmap, info, height), delta);

        let raw = vec![7u8; (width * height) as usize];
        put_dib(&mut cpu, info, width, height, 8, 0, 0, &raw);
        near(upload_ns(&mut cpu, screen, bitmap, info, height), rgb8);
        let raw = vec![7u8; (width * 3 * height) as usize];
        put_dib(&mut cpu, info, width, height, 24, 0, 0, &raw);
        near(upload_ns(&mut cpu, screen, bitmap, info, height), rgb24);
    }
}

/// An upload takes as many instructions' time at any emulated speed at
/// or above the period CPU's rate: its share of a game's time is the
/// period PC's. Below the rate it takes the period PC's time.
#[test]
fn uploads_take_the_same_instructions_at_any_speed_from_the_period_rate() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    let info = SCRATCH + 0x1000;
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    put_dib(&mut cpu, info, 416, 158, 8, 1, 0, &probe_rle8(416, 158, 28));
    upload_ns(&mut cpu, screen, bitmap, info, 158);
    let mut times = Vec::new();
    let mut instructions = Vec::new();
    for cycles in [3_000, 52_800, 102_494, 400_000] {
        cpu.bus.set_cycles_per_ms(cycles);
        let ns = upload_ns(&mut cpu, screen, bitmap, info, 158);
        times.push(ns);
        instructions.push(ns * u64::from(cycles) / 1_000_000);
    }
    // Below the rate, the period PC's time.
    assert!(times[0].abs_diff(times[2]) <= times[2] / 1000, "{times:?}");
    assert!(times[1].abs_diff(times[2]) <= times[2] / 1000, "{times:?}");
    assert!(
        instructions[2].abs_diff(instructions[3]) <= 2,
        "{instructions:?}"
    );
    assert!(instructions[2].abs_diff(65_800) < 3_300, "{instructions:?}");
}

/// Only a new color table makes GDI build its translation again: on an
/// 8-bit desktop that took a Pentium II 350 about 360 us for 256
/// entries (table_256_changing_1x1 less table_256_1x1).
#[test]
fn a_new_color_table_takes_its_translation_time_once() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 1, 1]).unwrap();
    put_dib(&mut cpu, info, 1, 1, 8, 1, 0, &[1, 0, 0, 0, 0, 1]);
    let first = upload_ns(&mut cpu, screen, bitmap, info, 1);
    let same = upload_ns(&mut cpu, screen, bitmap, info, 1);
    cpu.bus.guest_write_32(info + 40 + 4 * 200, 0x0012_3456);
    let changed = upload_ns(&mut cpu, screen, bitmap, info, 1);
    assert!(same.abs_diff(26_200) < 2_000, "{same} ns");
    assert!((first - same).abs_diff(362_000) < 30_000, "{first} {same}");
    assert_eq!(changed, first);
}

/// Into a DIB section or a monochrome bitmap the conversion took its
/// own time: on a Pentium II 350, 4.6 ms for 8-bit pixels into an 8-bit
/// section, 0.76 ms into a monochrome bitmap. CreateDIBitmap(CBM_INIT)
/// takes that of its upload and more (call_create_init).
#[test]
fn uploads_into_other_bitmaps_take_their_own_time() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    let raw = vec![7u8; 416 * 158];
    put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &raw);
    // A section of the same size and 8 bits, its own bits elsewhere.
    let bitmap = Bitmap {
        width: 416,
        height: 158,
        bpp: 8,
        planes: 1,
        stride: 416,
        dib: Some(Dib {
            bits: BITS + 0x4_0000,
            header: vec![0; 40],
            colors: game_colors(),
            masks: [0; 3],
            top_down: false,
            compression: 0,
            section: 0,
            offset: 0,
        }),
        ..Bitmap::default()
    };
    let section = add(&mut cpu, Kind::Bitmap { bitmap });
    upload_ns(&mut cpu, screen, section, info, 158);
    let ns = upload_ns(&mut cpu, screen, section, info, 158);
    assert!(ns.abs_diff(4_638_888) < 280_000, "section: {ns} ns");
    let mono = bitmap::create_bitmap(&mut cpu, &[416, 158, 1, 1, 0]).unwrap();
    upload_ns(&mut cpu, screen, mono, info, 158);
    let ns = upload_ns(&mut cpu, screen, mono, info, 158);
    assert!(ns.abs_diff(756_024) < 45_000, "mono: {ns} ns");

    put_dib(&mut cpu, info, 416, 158, 8, 1, 0, &probe_rle8(416, 158, 28));
    let ns = emulated_ns(&mut cpu, |cpu| {
        let made = bitmap::create_di_bitmap(cpu, &[screen, info, 4, BITS, info, 0]);
        assert_ne!(made, Some(0));
    });
    // The probe's 753 us less the 54 us of making the bitmap, which
    // takes no time here yet (#4347).
    assert!(ns.abs_diff(753_012 - 53_949) < 42_000, "CBM_INIT: {ns} ns");
}

/// Into a DIB section of 8 or 4 bits an upload takes the time of looking
/// the DIB's colors up in the section's table, each up to the one equal
/// to it, and of nothing like it if the two tables are the same: the
/// probe's times of 8-bit and 4-bit bits (t-*.txt in
/// fixtures/probe-gdi-upload/results).
#[test]
fn a_dib_sections_color_table_makes_its_uploads_time() {
    use crate::cpu::CpuModel::{I486, PentiumII};
    let other = |k: u32| k | (255 - k) << 8 | ((k * 5) & 0xFF) << 16;
    // put_dib's colors, as COLORREFs.
    let dib = |k: u32| (255 - k) | (k ^ 0x31) << 8 | k << 16;
    // The family, the section's depth, what its table is and its size,
    // the DIB's depth and colors, a 1x1 DIB or a 416x158 one, the ns.
    let cases = [
        (I486, 8, "other", 256, 8, 256, false, 106_625_000),
        (I486, 8, "other", 256, 8, 16, false, 6_815_789),
        (I486, 8, "same", 256, 8, 256, false, 233_208),
        (I486, 8, "same", 256, 8, 256, true, 1_157_407),
        (PentiumII, 8, "other", 256, 8, 256, false, 4_088_709),
        (PentiumII, 8, "other", 256, 8, 64, false, 1_037_190),
        (PentiumII, 8, "other", 256, 8, 16, false, 267_094),
        (PentiumII, 8, "other", 256, 8, 2, false, 44_515),
        (PentiumII, 8, "other", 16, 8, 256, false, 320_512),
        (PentiumII, 8, "one off", 256, 8, 256, false, 2_148_305),
        (PentiumII, 8, "one off", 256, 8, 256, true, 2_702_127),
        (PentiumII, 8, "same", 256, 8, 16, false, 23_200),
        (PentiumII, 8, "same", 256, 8, 256, false, 16_150),
        (PentiumII, 8, "same", 256, 8, 256, true, 177_556),
        (PentiumII, 8, "same", 16, 8, 16, false, 12_700),
        (PentiumII, 4, "other", 16, 8, 256, false, 316_455),
        (PentiumII, 4, "other", 16, 4, 16, true, 326_171),
        (PentiumII, 4, "same", 16, 4, 16, true, 127_811),
    ];
    for (model, bpp, alike, entries, from, used, large, want) in cases {
        let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
        cpu.model = model;
        let speed = if model == I486 { 13_569 } else { 102_494 };
        cpu.bus.set_cycles_per_ms(speed);
        let mut colors: Vec<u32> = (0..entries)
            .map(|k| {
                if alike != "other" && k < used {
                    dib(k)
                } else {
                    other(k)
                }
            })
            .collect();
        if alike == "one off" {
            colors[entries as usize / 2] ^= 0x4000;
        }
        let (w, h) = if large { (416, 158) } else { (1, 1) };
        let bitmap = Bitmap {
            width: w as i32,
            height: h as i32,
            bpp,
            planes: 1,
            stride: (w * u32::from(bpp)).div_ceil(32) * 4,
            dib: Some(Dib {
                bits: BITS + 0x4_0000,
                header: vec![0; 40],
                colors,
                masks: [0; 3],
                top_down: false,
                compression: 0,
                section: 0,
                offset: 0,
            }),
            ..Bitmap::default()
        };
        let section = add(&mut cpu, Kind::Bitmap { bitmap });
        let info = SCRATCH + 0x1000;
        let bits = vec![1u8; ((w * from).div_ceil(32) * 4 * h) as usize];
        put_dib(&mut cpu, info, w, h, from, 0, used, &bits);
        let ns = upload_ns(&mut cpu, screen, section, info, h);
        let name = format!("{model:?}: {used} of {from} bits into {entries} {alike} of {bpp}");
        assert!(ns.abs_diff(want) < want / 12, "{name}: {ns} ns, not {want}");
    }
}

/// The first SetDIBits into a new bitmap takes as long as
/// CreateDIBitmap(CBM_INIT) of the same bits, and a second one into it
/// less: on the probe's Pentium II 350, CreateCompatibleBitmap and
/// SetDIBits took 710 us, as CBM_INIT did (load-pii350-virge-w32-8.txt
/// in fixtures/probe-gdi-upload/results), where a SetDIBits into a
/// bitmap set before took about 65 us less.
#[test]
fn the_first_set_di_bits_into_a_new_bitmap_takes_cbm_inits_time() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &vec![7u8; 416 * 158]);
    // A first call converts the colors, which takes its own time.
    let warm = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    upload_ns(&mut cpu, screen, warm, info, 158);
    let init = emulated_ns(&mut cpu, |cpu| {
        let made = bitmap::create_di_bitmap(cpu, &[screen, info, 4, BITS, info, 0]);
        assert_ne!(made, Some(0));
    });
    let made = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    let first = upload_ns(&mut cpu, screen, made, info, 158);
    let again = upload_ns(&mut cpu, screen, made, info, 158);
    // Equal but for the clock's rounding.
    assert!(
        first.abs_diff(init) < 1_000,
        "first {first} ns, CBM_INIT {init} ns"
    );
    assert!(first > again + 50_000, "first {first} ns, again {again} ns");
}

/// The first SetDIBits into a monochrome bitmap takes what later ones
/// do, and one of fewer lines takes their share of the extra, as in
/// first.c's logs (first-pii350-virge-w32-8.txt in
/// fixtures/probe-gdi-upload/results: 63 us for 158 lines of 416, 31 for
/// 79). One of no lines leaves a bitmap as new as it was, a second
/// into the same half takes none (same_half_twice), and a bitmap drawn
/// into before takes none (first-486-trio64-w32-8.txt).
#[test]
fn the_first_set_di_bits_extra_is_the_displays_formats() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &vec![7u8; 416 * 158]);
    let warm = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    upload_ns(&mut cpu, screen, warm, info, 158);
    let mono = bitmap::create_bitmap(&mut cpu, &[416, 158, 1, 1, 0]).unwrap();
    let first = upload_ns(&mut cpu, screen, mono, info, 158);
    let again = upload_ns(&mut cpu, screen, mono, info, 158);
    assert!(
        first.abs_diff(again) < 1_000,
        "first {first} ns, again {again} ns"
    );

    let made = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    let none = emulated_ns(&mut cpu, |cpu| {
        bitmap::set_di_bits(cpu, &[screen, made, 0, 0, BITS, info, 0]);
    });
    assert!(none < 40_000, "no lines: {none} ns");
    let fresh = |cpu: &mut Cpu, b: u32| {
        let rows = &gdi(cpu).bitmap(b).unwrap().fresh;
        rows.iter().filter(|&&f| f).count()
    };
    assert_eq!(fresh(&mut cpu, made), 158);
    // In two halves: each half the extra, then none.
    let half = |cpu: &mut Cpu, start: u32| {
        emulated_ns(cpu, |cpu| {
            bitmap::set_di_bits(cpu, &[screen, made, start, 79, BITS, info, 0]);
        })
    };
    let (low, high, again) = (half(&mut cpu, 0), half(&mut cpu, 79), half(&mut cpu, 0));
    assert!(
        (low - again).abs_diff(31_400) < 5_000,
        "first half {low} ns, again {again} ns"
    );
    assert!(
        (high - again).abs_diff(31_400) < 5_000,
        "second half {high} ns, again {again} ns"
    );
    // The same half twice: the extra once (same_half_twice).
    let twice = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    let half_of = |cpu: &mut Cpu| {
        emulated_ns(cpu, |cpu| {
            bitmap::set_di_bits(cpu, &[screen, twice, 0, 79, BITS, info, 0]);
        })
    };
    let (once, second) = (half_of(&mut cpu), half_of(&mut cpu));
    assert!(
        (once - second).abs_diff(31_400) < 5_000,
        "first {once} ns, second {second} ns"
    );
    assert!(
        second.abs_diff(again) < 1_000,
        "second {second} ns, drawn half {again} ns"
    );
    assert_eq!(fresh(&mut cpu, twice), 79);

    let drawn = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[mem, drawn]);
    draw::pat_blt(&mut cpu, &[mem, 0, 0, 416, 158, 0x00FF_0062]);
    let first = upload_ns(&mut cpu, screen, drawn, info, 158);
    let again = upload_ns(&mut cpu, screen, drawn, info, 158);
    assert!(
        first.abs_diff(again) < 1_000,
        "drawn {first} ns, again {again} ns"
    );
}

/// Make the running process the Win16 one: a Win16 program's calls come
/// from it.
fn run_as_win16(cpu: &mut Cpu) {
    cpu.bus.win32.processes.push(Default::default());
    let at = cpu.bus.win32.processes.len() - 1;
    cpu.bus.win32.processes[at].id = 0x50;
    cpu.bus.win32.win16.pid = 0x50;
    cpu.bus.win32.running = at;
}

/// A Win16 program's SetDIBits takes less than a Win32 one's, by the
/// probe's Pentium II 350 at an 8-bit desktop (pii350-virge-w16.txt,
/// f16-pii350-trio64-8.txt in fixtures/probe-gdi-upload/results): about
/// 23 us less for 8-bit bits of 416x158, past 64 KB, a call that fails
/// on the bitmap's size took 2.8 us, not 7.7, and 8-bit bits into a
/// bitmap of 16 bits, which Windows can't convert into, 3.7 us, not 25.
#[test]
fn a_win16_programs_uploads_take_its_own_time() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 416, 158]).unwrap();
    let raw = vec![7u8; 416 * 158];
    put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &raw);
    upload_ns(&mut cpu, screen, bitmap, info, 158);
    let win32 = upload_ns(&mut cpu, screen, bitmap, info, 158);
    let smaller = bitmap::create_compatible_bitmap(&mut cpu, &[screen, 400, 150]).unwrap();
    put_dib(&mut cpu, info, 416, 158, 8, 1, 0, &probe_rle8(416, 158, 28));
    let failed = |cpu: &mut Cpu| {
        emulated_ns(cpu, |cpu| {
            let set = bitmap::set_di_bits(cpu, &[screen, smaller, 0, 158, BITS, info, 0]);
            assert_eq!(set, Some(0));
        })
    };
    let failed32 = failed(&mut cpu);
    assert!(
        failed32.abs_diff(7_700) < 500,
        "Win32's failing call: {failed32} ns"
    );

    run_as_win16(&mut cpu);
    assert!(
        failed(&mut cpu).abs_diff(2_800) < 300,
        "Win16's failing call"
    );
    put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &raw);
    let win16 = upload_ns(&mut cpu, screen, bitmap, info, 158);
    assert!(
        (win32 - win16).abs_diff(23_400) < 1_000,
        "Win32 {win32} ns, Win16 {win16} ns"
    );
    let deep = bitmap::create_bitmap(&mut cpu, &[416, 158, 1, 16, 0]).unwrap();
    let refused = emulated_ns(&mut cpu, |cpu| {
        let set = bitmap::set_di_bits(cpu, &[screen, deep, 0, 158, BITS, info, 0]);
        assert_eq!(set, Some(0));
    });
    assert!(
        refused.abs_diff(3_700) < 400,
        "Win16's refused call: {refused} ns"
    );
}

/// A Win16 program's 8-bit bits of 416x158, past 64 KB, took longer into
/// 24- and 32-bit DIB sections than a Win32 one's on the probe's Pentium
/// II 350: 1382 against 839 us and 1123 against 578
/// (y-pii350-virge-w16-8.txt, y-pii350-virge-8.txt).
#[test]
fn a_win16_programs_wide_8_bit_bits_into_deep_sections_take_longer() {
    let cases: [(u16, u64, u64); 2] = [(24, 838_926, 1_381_868), (32, 577_188, 1_122_767)];
    for (bpp, win32_ns, win16_ns) in cases {
        let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
        cpu.model = crate::cpu::CpuModel::PentiumII;
        cpu.bus.set_cycles_per_ms(102_494);
        let bitmap = Bitmap {
            width: 416,
            height: 158,
            bpp,
            planes: 1,
            stride: 416 * u32::from(bpp) / 8,
            dib: Some(Dib {
                bits: BITS + 0x4_0000,
                header: vec![0; 40],
                colors: Vec::new(),
                masks: [0; 3],
                top_down: false,
                compression: 0,
                section: 0,
                offset: 0,
            }),
            ..Bitmap::default()
        };
        let section = add(&mut cpu, Kind::Bitmap { bitmap });
        let info = SCRATCH + 0x1000;
        put_dib(&mut cpu, info, 416, 158, 8, 0, 0, &vec![7u8; 416 * 158]);
        upload_ns(&mut cpu, screen, section, info, 158);
        let win32 = upload_ns(&mut cpu, screen, section, info, 158);
        run_as_win16(&mut cpu);
        let win16 = upload_ns(&mut cpu, screen, section, info, 158);
        let name = format!("{bpp} bits: Win32 {win32} ns, Win16 {win16} ns");
        assert!(win32.abs_diff(win32_ns) < win32_ns / 10, "{name}");
        assert!(win16.abs_diff(win16_ns) < win16_ns / 10, "{name}");
    }
}

/// A Win16 program's RLE codes of 416x158 and 28 runs a row into 24- and
/// 32-bit DIB sections took Win32's time and more on the probe's Pentium
/// II 350, but for RLE4 into 32 bits, which took less: RLE4 into 24 bits
/// 1223 against 1133 us, into 32 bits 982 against 1066, RLE8 868
/// against 822 and 951 against 919 (y-pii350-virge-w16-8.txt,
/// y-pii350-virge-8.txt).
#[test]
fn a_win16_programs_rle_codes_into_deep_sections_take_windows_time() {
    // RLE4 or RLE8, the section's depth, and Win16's time less Win32's.
    let cases: [(bool, u16, i64); 4] = [
        (true, 24, 90_399),
        (true, 32, -83_330),
        (false, 24, 45_689),
        (false, 32, 31_656),
    ];
    for (four, bpp, more) in cases {
        let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
        cpu.model = crate::cpu::CpuModel::PentiumII;
        cpu.bus.set_cycles_per_ms(102_494);
        let bitmap = Bitmap {
            width: 416,
            height: 158,
            bpp,
            planes: 1,
            stride: 416 * u32::from(bpp) / 8,
            dib: Some(Dib {
                bits: BITS + 0x4_0000,
                header: vec![0; 40],
                colors: Vec::new(),
                masks: [0; 3],
                top_down: false,
                compression: 0,
                section: 0,
                offset: 0,
            }),
            ..Bitmap::default()
        };
        let section = add(&mut cpu, Kind::Bitmap { bitmap });
        // The probe's codes: 28 runs a row, as model.py's rle8 and rle4.
        let mut codes = Vec::new();
        for row in 0..158u32 {
            for part in 0..28u32 {
                let n = 416 / 28 + u32::from(part < 416 % 28);
                let v = if four {
                    ((row + part) & 15) << 4 | ((row + part + 3) & 15)
                } else {
                    (row + part * 7) % 256
                };
                codes.extend([n as u8, v as u8]);
            }
            codes.extend([0, 0]);
        }
        codes.extend([0, 1]);
        let info = SCRATCH + 0x1000;
        let (depth, compression, colors) = if four { (4, 2, 16) } else { (8, 1, 256) };
        put_dib(&mut cpu, info, 416, 158, depth, compression, colors, &codes);
        upload_ns(&mut cpu, screen, section, info, 158);
        let win32 = upload_ns(&mut cpu, screen, section, info, 158);
        run_as_win16(&mut cpu);
        let win16 = upload_ns(&mut cpu, screen, section, info, 158);
        let name = format!("rle4={four} {bpp} bits: Win32 {win32} ns, Win16 {win16} ns");
        let got = win16 as i64 - win32 as i64;
        assert!(got.abs_diff(more) < 10_000, "{name}");
    }
}

/// CreateDIBitmap(CBM_INIT) of a monochrome bitmap, from 1-bit bits of a
/// black and white table, takes longer than a SetDIBits into one: on the
/// probe's Pentium II 350 at an 8-bit desktop, 374 us for 416x158
/// (m-pii350-virge-w32-8.txt), of which making the bitmap took 54 us,
/// which takes no time here yet (#4347).
#[test]
fn cbm_init_of_a_monochrome_bitmap_takes_its_own_time() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    cpu.bus.set_cycles_per_ms(102_494);
    let info = SCRATCH + 0x1000;
    let bits: Vec<u8> = (0..52 * 158).map(|i| (i * 7) as u8).collect();
    put_dib(&mut cpu, info, 416, 158, 1, 0, 2, &bits);
    cpu.bus.guest_write_32(info + 40, 0);
    cpu.bus.guest_write_32(info + 44, 0xFF_FFFF);
    let ns = emulated_ns(&mut cpu, |cpu| {
        let made = bitmap::create_di_bitmap(cpu, &[screen, info, 4, BITS, info, 0]).unwrap();
        let b = gdi(cpu).bitmap(made).unwrap();
        assert_eq!((b.bpp, b.planes), (1, 1));
    });
    let want = 374_065 - 54_229;
    assert!(ns.abs_diff(want) < want / 20, "{ns} ns, {want} wanted");
}

/// On a desktop of 16 bits a pixel, whose rows GDI works on at 32, a
/// copy from memory takes the time of the mode's 2 bytes a pixel.
#[test]
fn a_blit_to_a_high_color_screen_takes_the_modes_bytes() {
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::HighColor, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let to_screen = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (0, 0, 344, 209), mem, 0, 0)
    });
    let want = 12_500 + 344 * 209 * 2 * 18;
    assert!(
        to_screen.abs_diff(want) < want / 100,
        "{to_screen} ns, {want} wanted"
    );
}

/// A blit that draws nothing, its rectangle empty or all of it off the
/// screen, still takes the call's time.
#[test]
fn a_blit_that_draws_nothing_takes_the_calls_time() {
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let off = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (2000, 2000, 344, 209), mem, 0, 0)
    });
    assert!(off.abs_diff(12_500) < 200, "{off} ns");
    let empty = emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (0, 0, 0, 209), mem, 0, 0)
    });
    assert!(empty.abs_diff(12_500) < 200, "{empty} ns");
}

/// SetDIBitsToDevice given a band of a DIB's scan lines draws those
/// only, and takes their time. It gives the DIB's height, as Windows 98
/// SE does on a desktop of 8 bits (fixtures/probe-dib-band-place, "desktop
/// of 8, 24 bits bottom-up: ... 0,6,0,3 6").
#[test]
fn a_band_of_scan_lines_takes_the_bands_time() {
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
    // A 64x64 bottom-up DIB of 24 bits a pixel.
    let info = SCRATCH + 0x1000;
    let header = [40, 64, 64, 1 | 24 << 16, 0, 0, 0, 0, 0, 0];
    for (i, &w) in header.iter().enumerate() {
        cpu.bus.guest_write_32(info + 4 * i as u32, w);
    }
    let bits = BITS + 0xA_0000;
    let band = emulated_ns(&mut cpu, |cpu| {
        // Scan lines 0 to 15 of the 64 the rectangle has.
        let args = [screen, 0, 0, 64, 64, 0, 0, 0, 16, bits, info, 0];
        assert_eq!(bitmap::set_di_bits_to_device(cpu, &args), Some(64));
    });
    let want = 12_500 + 64 * 16 * 18;
    assert!(band.abs_diff(want) < want / 100, "{band} ns, {want} wanted");
}

/// A copy of 344x209 from memory to a 256-colour screen at `cycles`:
/// the emulated time it takes.
fn screen_blit_ns_at(cycles: u32) -> u64 {
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
    cpu.bus.clock.set_cycles_per_ms(cycles);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    emulated_ns(&mut cpu, |cpu| {
        bit_blt(cpu, screen, (0, 0, 344, 209), mem, 0, 0)
    })
}

/// Up to the speed of the Pentium II 350 the rates were measured on, a
/// blit takes that PC's time, whatever the speed.
#[test]
fn a_blit_takes_the_period_pcs_time_up_to_its_speed() {
    let want = 12_500 + 344 * 209 * 18;
    for cycles in [3_000, 50_000, draw::PERIOD_CYCLES as u32] {
        let ns = screen_blit_ns_at(cycles);
        assert!(
            ns.abs_diff(want) < want / 100,
            "{ns} ns at {cycles} cycles, {want} wanted"
        );
    }
}

/// On a CPU faster than that PC, a blit is as much faster: it takes as
/// many instructions' time as it did there.
#[test]
fn a_blit_is_faster_on_a_faster_cpu() {
    let period = 12_500 + 344 * 209 * 18;
    for times in [2, 4] {
        let cycles = draw::PERIOD_CYCLES as u32 * times;
        let ns = screen_blit_ns_at(cycles);
        let want = period / times as u64;
        assert!(
            ns.abs_diff(want) < want / 100,
            "{ns} ns at {cycles} cycles, {want} wanted"
        );
    }
}

/// A program that blits until 100 ms have passed counts the same blits
/// on every run at a fixed speed, as Chaos Overlords' start does.
#[test]
fn blits_in_a_while_count_the_same_at_a_fixed_speed() {
    let count = |cycles: u32| {
        let colors = game_colors();
        let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
        cpu.bus.clock.set_cycles_per_ms(cycles);
        let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
        let end = cpu.bus.clock.now_ns() + 100_000_000;
        let mut n: u64 = 0;
        while cpu.bus.clock.now_ns() < end {
            bit_blt(&mut cpu, screen, (0, 0, 344, 209), mem, 0, 0);
            n += 1;
        }
        n
    };
    let cycles = 4 * draw::PERIOD_CYCLES as u32;
    let first = count(cycles);
    assert_eq!(count(cycles), first);
    // 1.31 ms a blit at the period PC's speed, a quarter of it here.
    let period = 12_500 + 344 * 209 * 18;
    let want = 100_000_000 / (period / 4);
    assert!(
        first.abs_diff(want) <= want / 100,
        "{first} blits, {want} wanted"
    );
    let slow = count(draw::PERIOD_CYCLES as u32);
    let want = 100_000_000 / period;
    assert!(slow.abs_diff(want) <= 1, "{slow} blits, {want} wanted");
}

/// The time a blit takes is work the host does in its own code, which
/// the host's speed counts as run (`Clock::offloaded`); a copy within
/// the screen and a blit that draws nothing too.
#[test]
fn a_blits_time_is_the_hosts_work() {
    let colors = game_colors();
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let blits = [
        ((0, 0, 344, 209), mem),
        ((0, 0, 344, 209), screen),
        ((2000, 2000, 344, 209), mem),
    ];
    for (rect, src) in blits {
        let (stalled, offloaded) = (cpu.bus.clock.stalled, cpu.bus.clock.offloaded);
        bit_blt(&mut cpu, screen, rect, src, 0, 0);
        let stalled = cpu.bus.clock.stalled - stalled;
        assert!(stalled > 0);
        assert_eq!(cpu.bus.clock.offloaded - offloaded, stalled);
    }
}

/// An upload's time is Windows' own work, which the emulator stands in
/// for at almost no cost (`Bus::charged`), not the host's
/// (`Clock::offloaded`): counted as the host's, Deadlock II's picture
/// loads as it starts took `Auto` to three times its speed.
#[test]
fn an_uploads_time_is_charged_not_the_hosts_work() {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
    let (width, height) = (416, 158);
    let info = SCRATCH + 0x1000;
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, width, height]).unwrap();
    put_dib(
        &mut cpu,
        info,
        width,
        height,
        8,
        1,
        0,
        &probe_rle8(width, height, 28),
    );
    let clock = &cpu.bus.clock;
    let (stalled, offloaded, charged) = (clock.stalled, clock.offloaded, cpu.bus.charged);
    upload_ns(&mut cpu, screen, bitmap, info, height);
    let clock = &cpu.bus.clock;
    let stalled = clock.stalled - stalled;
    assert!(stalled > 0);
    assert_eq!(cpu.bus.charged - charged, stalled);
    assert_eq!(clock.offloaded, offloaded);
}

/// Below the period CPU's rate an upload takes the period PC's time, as
/// a blit does: a Pentium II's 102,494 instructions are its ms, at
/// auto's starting 3000 as well. Above it, as many instructions' time.
#[test]
fn an_upload_takes_no_longer_than_the_period_pc_took() {
    let (mut cpu, _) = machine(DesktopDepth::Palette, &game_colors());
    cpu.model = crate::cpu::CpuModel::PentiumII;
    for (speed, counts) in [(3000, 3000), (200_000, 102_494)] {
        cpu.bus.set_cycles_per_ms(speed);
        let before = cpu.bus.clock.icount;
        super::upload::take(&mut cpu, 102_494.0);
        assert_eq!(cpu.bus.clock.icount - before, counts, "at {speed}");
    }
}

/// Windows 98 SE's msimg32 does a TransparentBlt on DIBs in user mode,
/// not on the card's blitter, so one within the screen takes a copy's
/// time from memory. An AlphaBlend of a constant alpha of 0 draws
/// nothing and takes the call's time.
#[test]
fn msimg32_blits_take_their_pixels_time_on_the_screen() {
    use crate::win32::msimg32;
    let colors = game_colors();
    let (mut cpu, screen) = pii_machine(DesktopDepth::Palette, &colors);
    let within = emulated_ns(&mut cpu, |cpu| {
        let args = [screen, 0, 0, 64, 64, screen, 100, 100, 64, 64, 0x0100_0000];
        assert_eq!(msimg32::transparent_blt(cpu, &args), Some(TRUE));
    });
    let want = 12_500 + 64 * 64 * 18;
    assert!(
        within.abs_diff(want) < want / 100,
        "{within} ns, {want} wanted"
    );
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let nothing = emulated_ns(&mut cpu, |cpu| {
        let args = [screen, 0, 0, 64, 64, mem, 0, 0, 64, 64, 0];
        assert_eq!(msimg32::alpha_blend(cpu, &args), Some(TRUE));
    });
    assert!(nothing.abs_diff(12_500) < 200, "{nothing} ns");
}

/// The emulated time, in ns, of each of a 486's blits of 344x209 that
/// `a_486s_blits_take_the_time_a_486_took` checks, at `cycles` on an
/// 8-bit desktop, by a Win16 program or a Win32 one.
fn blit_times_486(cycles: u32, win16: bool) -> [u64; 14] {
    let colors = game_colors();
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &colors);
    cpu.model = crate::cpu::CpuModel::I486;
    cpu.bus.clock.set_cycles_per_ms(cycles);
    let mem = dib_dc(&mut cpu, BITS, &colors, false, tile_pixel);
    let other = dib_dc(&mut cpu, BITS + 0x5_0000, &colors, false, tile_pixel);
    let mono = bitmap::create_bitmap(&mut cpu, &[344, 209, 1, 1, 0]).unwrap();
    let mono_dc = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    dc::select_object(&mut cpu, &[mono_dc, mono]);
    if win16 {
        run_as_win16(&mut cpu);
    }
    let blt = |cpu: &mut Cpu, dst: u32, at: u32, src: u32, rop: u32| {
        let args = [dst, at, at, 344, 209, src, 0, 0, rop];
        assert!(draw::bit_blt(cpu, &args).is_some_and(|r| r != 0));
    };
    let pat = |cpu: &mut Cpu, dst: u32, at: u32| {
        assert_eq!(
            draw::pat_blt(cpu, &[dst, at, at, 344, 209, 0x00F0_0021]),
            Some(TRUE)
        );
    };
    [
        emulated_ns(&mut cpu, |cpu| blt(cpu, screen, 0, mem, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, other, 0, mem, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, other, 0, screen, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, screen, 0, screen, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, screen, 0, mem, 0x0066_0046)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, screen, 0, mono_dc, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| {
            let args = [screen, 0, 0, 344, 209, mem, 0, 0, 172, 104, SRCCOPY];
            // The source's rows, from a DIB section to the screen.
            assert_eq!(draw::stretch_blt(cpu, &args), Some(104));
        }),
        emulated_ns(&mut cpu, |cpu| pat(cpu, screen, 0)),
        emulated_ns(&mut cpu, |cpu| pat(cpu, other, 0)),
        emulated_ns(&mut cpu, |cpu| blt(cpu, screen, 2000, mem, SRCCOPY)),
        emulated_ns(&mut cpu, |cpu| pat(cpu, screen, 2000)),
        emulated_ns(&mut cpu, |cpu| {
            let args = [screen, 0, 0, 0, 0, mem, 0, 0, SRCCOPY];
            assert_eq!(draw::bit_blt(cpu, &args), Some(TRUE));
        }),
        // Mirrored at 1:1, and from the screen into a monochrome bitmap.
        emulated_ns(&mut cpu, |cpu| {
            let left = (-344i32) as u32;
            let args = [screen, 0, 0, 344, 209, mem, 343, 0, left, 209, SRCCOPY];
            assert_eq!(draw::stretch_blt(cpu, &args), Some(TRUE));
        }),
        emulated_ns(&mut cpu, |cpu| blt(cpu, mono_dc, 0, screen, SRCCOPY)),
    ]
}

/// At a 486DX2-66's speed, a 486's blits take the time Windows 98 SE
/// took on one with a Trio64 (fixtures/probe-gdi-blit): a copy to the
/// screen 49.8 us, 42.6 ns a byte and 0.25 us a line, about 2.4 times
/// the Pentium II's; within memory 43.3 us, 11.5 ns a byte and 0.32 us
/// a line; from the screen to a bitmap 49.2 us, 321 ns a byte and 0.23
/// us a line; SRCINVERT to the screen 84.5 us and 416 ns a byte; from a
/// monochrome bitmap 60.6 us and 34.7 ns a pixel; a stretch to twice
/// the size 27.2 ns a byte more than a copy at 8 bits a pixel; the
/// card's copy and fill 31 and 17.6 us; a fill of a bitmap 28.6 us and
/// 16 ns a byte; a blit the clip hides 20.9 us, a PatBlt 9.2 us, an
/// empty blit 10.3 us. A Win32 program's took about 6.4 us more. The
/// model keeps these times on a slower 486 too, charges a mirrored copy
/// of the same size a copy's time, and a copy from the screen into a
/// monochrome bitmap the screen's bytes, which no probe measured
/// (#4712).
#[test]
fn a_486s_blits_take_the_time_a_486_took() {
    let (bytes, lines) = (344 * 209, 209);
    let win16 = [
        49_800 + bytes * 42_570 / 1000 + lines * 245,
        43_300 + bytes * 11_540 / 1000 + lines * 318,
        49_200 + bytes * 321_150 / 1000 + lines * 227,
        31_000,
        84_500 + bytes * 415_600 / 1000,
        60_600 + bytes * 34_660 / 1000,
        49_800 + bytes * 42_570 / 1000 + lines * 245 + bytes * 27_200 / 1000,
        17_600,
        28_600 + bytes * 16_010 / 1000,
        20_900,
        9_200,
        10_300,
        49_800 + bytes * 42_570 / 1000 + lines * 245,
        49_200 + bytes * 321_150 / 1000 + lines * 227,
    ];
    for cycles in [3_000, 13_569] {
        for (program, extra) in [(true, 0), (false, 6_400)] {
            let got = blit_times_486(cycles, program);
            for (i, (&ns, &want)) in got.iter().zip(&win16).enumerate() {
                let want = want + extra;
                // Time is charged in whole instructions: at 3,000 a ms,
                // one is 333 ns.
                let slack = want / 100 + 1_000_000 / u64::from(cycles);
                assert!(
                    ns.abs_diff(want) < slack,
                    "case {i} at {cycles}, win16 {program}: {ns} ns, {want} wanted"
                );
            }
        }
    }
}

/// Above a 486DX2-66's speed, the model gives a 486's blit as many
/// instructions' time as it took there (no faster 486 was measured,
/// #4712), but no less than the Pentium II's at that speed: at twice the
/// speed a copy to the screen takes half, and from about 2.4 times on
/// the Pentium II's, as on main.
#[test]
fn a_486s_blit_on_a_faster_cpu_takes_no_less_than_a_pentium_iis() {
    let on_486 = 49_800 + 6_400 + 344 * 209 * 42_570 / 1000 + 209 * 245;
    let [ns, ..] = blit_times_486(2 * 13_569, false);
    let want = on_486 / 2;
    assert!(ns.abs_diff(want) < want / 100, "{ns} ns, {want} wanted");
    let pii = 12_500 + 344 * 209 * 18;
    for cycles in [50_000, 141_500] {
        let [ns, ..] = blit_times_486(cycles, false);
        assert!(
            ns.abs_diff(pii) < pii / 100,
            "{ns} ns at {cycles}, {pii} wanted"
        );
    }
}

/// A 16-bit (5-6-5) DIB section of `width` by `height` pixels at `bits`,
/// its rows the top first, in a memory DC.
fn dib_dc_16(cpu: &mut Cpu, bits: u32, width: i32, height: i32) -> u32 {
    let bitmap = Bitmap {
        width,
        height,
        bpp: 16,
        planes: 1,
        stride: width as u32 * 2,
        bits: Vec::new(),
        dib: Some(Dib {
            bits,
            header: vec![0; 40],
            colors: Vec::new(),
            masks: [0xF800, 0x07E0, 0x001F],
            top_down: true,
            compression: 3,
            section: 0,
            offset: 0,
        }),
        dc: 0,
        dimension: (0, 0),
        ..Bitmap::default()
    };
    let dib = add(cpu, Kind::Bitmap { bitmap });
    let mem = dc::create_compatible_dc(cpu, &[0]).unwrap();
    dc::select_object(cpu, &[mem, dib]);
    mem
}

/// A SRCCOPY onto a DIB section in a Voodoo3's memory (a DirectDraw
/// surface's DC, the back buffer's) takes its turn behind the 3D drawing
/// queued before it without waiting for it, as a DirectDraw blit does:
/// it doesn't read the destination, and writes only the pixels it puts.
/// The render threads are held at a gate while it runs; if it waits for
/// them after all, a watchdog opens the gate after a while and the test
/// fails instead of waiting for ever. A blit that reads the destination
/// (SRCINVERT) then sees what both drew.
#[test]
fn a_copy_onto_the_card_through_a_dc_takes_its_turn_behind_the_3d_drawing() {
    use crate::voodoo::workers::Job;
    use crate::voodoo::{Board, Voodoo};
    use std::sync::{Arc, Condvar, Mutex};
    const SRCINVERT: u32 = 0x0066_0046;
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.configure_voodoo(Some(Board::Voodoo3));
    cpu.bus.voodoo = Some(Voodoo::with_workers(Board::Voodoo3, 2));
    crate::win32::screen::linear_memory(&mut cpu);
    const BACK: u32 = 0x1_0000;
    let (width, height) = (16, 4);
    let lfb = crate::win32::screen::physical_base(&cpu);
    let dst = dib_dc_16(&mut cpu, lfb + BACK, width, height);
    // A 4x2 source in system memory.
    let pixels: [u16; 8] = [0x1234, 1, 2, 3, 4, 5, 6, 0xF00F];
    for (i, &p) in pixels.iter().enumerate() {
        cpu.bus.guest_write_16(BITS + 2 * i as u32, p);
    }
    let src = dib_dc_16(&mut cpu, BITS, 4, 2);
    // The drawing queued before: the render threads wait at the gate,
    // then fill the buffer with 1111h.
    let gate: Arc<(Mutex<bool>, Condvar)> = Arc::default();
    let v = cpu.bus.voodoo.as_ref().unwrap();
    let fb = v.fbi.ram.clone();
    let filled = vec![0x11; (width * height * 2) as usize];
    v.submit_outside(Job::Hold(gate.clone()), None);
    v.submit_outside(Job::bytes(fb, BACK as usize, filled), None);
    let open = |gate: &Arc<(Mutex<bool>, Condvar)>| {
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    };
    let blit = |cpu: &mut Cpu, (x, y): (i32, i32), rop: u32| {
        let args = [dst, x as u32, y as u32, 4, 2, src, 0, 0, rop];
        assert_eq!(draw::bit_blt(cpu, &args), Some(TRUE));
    };
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let late = std::thread::scope(|s| {
        let (gate, open) = (&gate, &open);
        let watchdog = s.spawn(move || {
            let late = wait
                .recv_timeout(std::time::Duration::from_secs(10))
                .is_err();
            if late {
                open(gate);
            }
            late
        });
        blit(&mut cpu, (2, 1), SRCCOPY);
        // Gone if the watchdog gave up waiting.
        let _ = done.send(());
        watchdog.join().unwrap()
    });
    assert!(!late, "the GDI blit waited for the 3D drawing");
    open(&gate);
    blit(&mut cpu, (10, 2), SRCINVERT);
    let mut memory = vec![0; (width * height * 2) as usize];
    crate::win32::screen::read(&mut cpu, BACK, &mut memory);
    for y in 0..height {
        for x in 0..width {
            let i = ((y * width + x) * 2) as usize;
            let got = u16::from_le_bytes([memory[i], memory[i + 1]]);
            let want = match (x, y) {
                (2..6, 1..3) => pixels[((y - 1) * 4 + x - 2) as usize],
                (10..14, 2..4) => pixels[((y - 2) * 4 + x - 10) as usize] ^ 0x1111,
                _ => 0x1111,
            };
            assert_eq!(got, want, "pixel ({x}, {y})");
        }
    }
}

/// A 24-bit DIB of 256 by 4, top down, its header at SCRATCH and its
/// bits at BITS: in each row, red rising from 0 to 255 across, green half
/// of it and blue falling. Drawn on the screen at (0, 0) with the
/// halftone palette realized, through StretchDIBits or, with `halftone`,
/// as DrawDib draws it; the indices of the 256 by 4 pixels drawn.
fn draw_gradient(halftone: bool) -> (Vec<u8>, Vec<u32>) {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &palette::halftone_colors());
    let (w, h) = (256u32, 4u32);
    let mut header = [40, w, (-(h as i32)) as u32].map(u32::to_le_bytes).concat();
    header.extend_from_slice(&[1, 0, 24, 0]);
    header.resize(40, 0);
    cpu.bus.guest_write_bytes(SCRATCH, &header);
    let row: Vec<u8> = (0..w)
        .flat_map(|x| [255 - x as u8, (x / 2) as u8, x as u8])
        .collect();
    for y in 0..h {
        cpu.bus.guest_write_bytes(BITS + y * w * 3, &row);
    }
    let args = [screen, 0, 0, w, h, 0, 0, w, h, BITS, SCRATCH, 0, SRCCOPY];
    assert_eq!(bitmap::stretch_dib(&mut cpu, &args, halftone), Some(h));
    let pixels = screen_pixels(&mut cpu);
    let drawn = (0..h as usize)
        .flat_map(|y| pixels[y * 640..y * 640 + w as usize].to_vec())
        .collect();
    (drawn, palette::system_colors(&mut cpu))
}

/// StretchDIBits maps each pixel of a 24-bit DIB through Windows 98's
/// inverse colour table, whatever the stretch mode: no dither, so the
/// four rows of the gradient are the same, and each pixel takes the
/// palette's colour nearest to the middle of its cell of 5 bits a
/// channel (`DeviceMap::deep_color`).
#[test]
fn stretch_di_bits_maps_true_colour_through_the_cells() {
    let (drawn, system) = draw_gradient(false);
    let (top, rest) = drawn.split_at(256);
    for row in rest.chunks(256) {
        assert_eq!(row, top);
    }
    let halftone = palette::halftone_colors();
    for (x, &i) in top.iter().enumerate() {
        let x = x as u32;
        let want = x | (x / 2) << 8 | (255 - x) << 16;
        let middle = (want & 0xF8_F8F8) + 0x04_0404;
        let distance = |c: u32| {
            (0..3)
                .map(|s| {
                    ((c >> (8 * s)) & 0xFF)
                        .abs_diff((middle >> (8 * s)) & 0xFF)
                        .pow(2)
                })
                .sum::<u32>()
        };
        let best = halftone.iter().map(|&c| distance(c)).min().unwrap();
        assert_eq!(distance(system[i as usize]), best, "x {x}");
    }
}

/// DrawDib dithers the same gradient to the halftone palette's cube:
/// every pixel is a colour of the cube whose channels are the levels on
/// either side of the source's, the rows differ from each other in a
/// pattern, and the picture has more distinct colours than the nearest
/// colour mapping gives.
#[test]
fn drawdib_dithers_true_colour_to_the_halftone_cube() {
    let (drawn, system) = draw_gradient(true);
    for (at, &i) in drawn.iter().enumerate() {
        let x = (at % 256) as u32;
        let source = [x, x / 2, 255 - x];
        let color = system[i as usize];
        for (s, v) in source.into_iter().enumerate() {
            let c = (color >> (8 * s)) & 0xFF;
            assert_eq!(c % 51, 0, "pixel {at}: {color:06x} isn't the cube's");
            assert!(c / 51 == v / 51 || c / 51 == v.div_ceil(51), "pixel {at}");
        }
    }
    let differing = (0..256)
        .filter(|&x| (1..4).any(|y| drawn[y * 256 + x] != drawn[x]))
        .count();
    assert!(differing > 200, "{differing} columns differ between rows");
    let count = |pixels: &[u8]| {
        let mut seen = [false; 256];
        pixels.iter().for_each(|&i| seen[i as usize] = true);
        seen.iter().filter(|&&s| s).count()
    };
    let nearest = count(&draw_gradient(false).0);
    let dithered = count(&drawn);
    assert!(
        dithered > nearest + 10,
        "{dithered} colours dithered, {nearest} nearest"
    );
}

/// A 24-bit DIB of grey 128, `sw` by `sh`, drawn as DrawDib draws it to
/// `dw` by `dh` at (0, 0) of the screen with the halftone palette
/// realized; the rows drawn, '#' for the cube's grey 153 and '.' for 102.
fn draw_grey(sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<String> {
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &palette::halftone_colors());
    let mut header = [40, sw, sh].map(u32::to_le_bytes).concat();
    header.extend_from_slice(&[1, 0, 24, 0]);
    header.resize(40, 0);
    cpu.bus.guest_write_bytes(SCRATCH, &header);
    let stride = (sw * 3).div_ceil(4) * 4;
    cpu.bus.guest_write_bytes(BITS, &vec![128; (stride * sh) as usize]);
    let args = [screen, 0, 0, dw, dh, 0, 0, sw, sh, BITS, SCRATCH, 0, SRCCOPY];
    assert_eq!(bitmap::stretch_dib(&mut cpu, &args, true), Some(sh));
    let pixels = screen_pixels(&mut cpu);
    let system = palette::system_colors(&mut cpu);
    (0..dh as usize)
        .map(|y| {
            (0..dw as usize)
                .map(|x| match system[pixels[y * 640 + x] as usize] {
                    0x99_9999 => '#',
                    0x66_6666 => '.',
                    c => panic!("({x}, {y}) is {c:06x}"),
                })
                .collect()
        })
        .collect()
}

/// Grey 128 as Windows 98 SE's DrawDib draws it on an 8-bit desktop,
/// read back from the screen: the 4x4 matrix starts at the destination's
/// bottom row, and a stretched picture is dithered at the destination's
/// size.
#[test]
fn drawdib_dithers_as_windows_98_does() {
    // Rows from the top of a destination whose height is a multiple of
    // 4; one row less starts a row further down the matrix.
    let rows = [".#.#.#.#", "#.#.#.#.", "##.###.#", "#.#.#.#."];
    let expected = |dh: usize| -> Vec<String> {
        (0..dh)
            .map(|y| rows[(y + 8 - dh % 4) % 4].to_string())
            .collect()
    };
    assert_eq!(draw_grey(8, 8, 8, 8), expected(8));
    assert_eq!(draw_grey(8, 7, 8, 7), expected(7));
    assert_eq!(draw_grey(4, 4, 8, 8), expected(8));
    assert_eq!(draw_grey(8, 8, 8, 6), expected(6));
}

/// A memory DC on a top-down DIB section of `game_colors` filled with
/// index 5, and an RLE8 DIB of 4x2 at `info` with the same colors. Its
/// bottom row is 9, 9, skipped, 9 (a delta passes over the third pixel),
/// and its top row is skipped whole: the codes end the bitmap there.
fn rle_case() -> (Box<Cpu>, u32, u32, u32) {
    let colors = game_colors();
    let (mut cpu, _) = machine(DesktopDepth::Palette, &colors);
    let mem = dib_dc(&mut cpu, BITS, &colors, true, |_, _| 5);
    let codes = [2, 9, 0, 2, 1, 0, 1, 9, 0, 0, 0, 1];
    let info = SCRATCH + 0x1000;
    let header = [40, 4, 2, 1 | 8 << 16, 1, codes.len() as u32, 0, 0, 0, 0];
    for (i, &w) in header.iter().enumerate() {
        cpu.bus.guest_write_32(info + 4 * i as u32, w);
    }
    // RGBQUADs: blue in the low byte, where a COLORREF has red.
    for (i, &c) in colors.iter().enumerate() {
        let quad = (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        cpu.bus.guest_write_32(info + 40 + 4 * i as u32, quad);
    }
    let bits = SCRATCH + 0x2000;
    cpu.bus.guest_write_bytes(bits, &codes);
    (cpu, mem, info, bits)
}

/// The DIB section's rows `y` from `x`, `w` pixels wide each.
fn section_rows(cpu: &mut Cpu, x: u32, y: std::ops::Range<u32>, w: usize) -> Vec<Vec<u8>> {
    y.map(|y| {
        let mut row = vec![0; w];
        cpu.bus.guest_read_bytes(BITS + y * 640 + x, &mut row);
        row
    })
    .collect()
}

/// SetDIBitsToDevice of an RLE DIB leaves the pixels its codes skip as
/// they were, as Windows does: Autodesk's AAPLAY draws each frame of a
/// film as an RLE DIB of what changed (Outpost's introduction).
#[test]
fn an_rle_dib_leaves_the_pixels_it_skips() {
    let (mut cpu, mem, info, bits) = rle_case();
    let args = [mem, 10, 20, 4, 2, 0, 0, 0, 2, bits, info, 0];
    assert_eq!(bitmap::set_di_bits_to_device(&mut cpu, &args), Some(2));
    assert_eq!(
        section_rows(&mut cpu, 10, 20..22, 4),
        [vec![5, 5, 5, 5], vec![9, 9, 5, 9]]
    );
}

/// SetDIBitsToDevice draws and returns what it does on Windows 98 SE for
/// bands of scan lines and rows at every place of a DIB of 8 rows and past
/// it: the lines "section, 8 bits" and "window at 16 bits, 8 bits" of
/// fixtures/probe-dib-band-place. A film player of Tarmanian Tactics' has
/// both its rows and its band start at the height, and drew nothing.
#[test]
fn a_band_of_scan_lines_lands_where_windows_98_puts_it() {
    let results =
        include_str!("../../../fixtures/probe-dib-band-place/results-virge-win98se-86box.txt");
    let (mut cpu, mem, info, _) = rle_case();
    // Line `n` counted from the band's pointer, -24 to 39, is this pixel.
    let pixel = |line: i32| (line + 100) as u8;
    let (plain, rle) = (SCRATCH + 0x3000, SCRATCH + 0x4000);
    for line in -24..40 {
        let at = (line + 24) as u32;
        cpu.bus.guest_write_bytes(plain + 8 * at, &[pixel(line); 8]);
        // A run of 8 pixels and an end of line, the last of the bitmap.
        let end = u8::from(line == 39);
        cpu.bus
            .guest_write_bytes(rle + 4 * at, &[8, pixel(line), 0, end]);
    }
    // The last error is in the thread's block.
    crate::win32::process(&mut cpu).tib = SCRATCH + 0x5000;
    // The probe's 16-bit DIBs came first, so the section's DC had its first
    // stretch, which leaves no error (`first_stretch`), behind it.
    super::dc::first_stretch(&mut cpu, mem);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    let mut checked = 0;
    for text in results.lines() {
        // Of a window, whose rows are a section's, the result alone.
        let window = text.strip_prefix("window at 16 bits, 8 bits ");
        let Some(case) = text.strip_prefix("section, 8 bits ").or(window) else {
            continue;
        };
        let dc = if window.is_some() { screen } else { mem };
        let (call, answer) = case.split_once(": ").unwrap();
        let is_rle = call.starts_with("RLE");
        let height = if call.contains("top-down") { -8i32 } else { 8 };
        let words: Vec<&str> = call.split([' ', ',']).collect();
        let value = |name: &str| -> u32 {
            let at = words.iter().position(|w| *w == name).unwrap();
            words[at + 1].parse().unwrap()
        };
        let header = [
            40,
            8,
            height as u32,
            1 | 8 << 16,
            u32::from(is_rle),
            if is_rle { 160 } else { 0 },
        ];
        for (i, &w) in header.iter().enumerate() {
            cpu.bus.guest_write_32(info + 4 * i as u32, w);
        }
        let mut expected = [5u8; 64];
        // "8 err 0, row 0 x8 line 7 to 0".
        let (count, runs) = answer.split_once(" err ").unwrap();
        for run in runs.split("row ").skip(1) {
            let run: Vec<&str> = run.split_whitespace().collect();
            let number = |i: usize| run[i].trim_start_matches('x').parse::<i32>().unwrap();
            let (row, rows, first) = (number(0), number(1), number(3));
            let last = if rows > 1 { number(5) } else { first };
            for i in 0..rows {
                let line = first + (last - first).signum() * i;
                expected[(24 + row + i) as usize] = pixel(line);
            }
        }
        cpu.bus.guest_write_bytes(BITS, &[5; 64 * 640]);
        let bits = if is_rle { rle + 4 * 24 } else { plain + 8 * 24 };
        let (ys, cy) = (value("ys"), value("cy"));
        let (start, lines) = (value("start"), value("lines"));
        let args = [dc, 0, 24, 8, cy, 0, ys, start, lines, bits, info, 0];
        set_error(&mut cpu, 0);
        let got = bitmap::set_di_bits_to_device(&mut cpu, &args).unwrap() as i32;
        assert_eq!(got, count.parse::<i32>().unwrap(), "{text}");
        let error: u32 = runs.split(',').next().unwrap().parse().unwrap();
        assert_eq!(crate::win32::last_error(&mut cpu), error, "{text}");
        if window.is_none() {
            let rows = section_rows(&mut cpu, 0, 0..64, 8);
            let first: Vec<u8> = rows.iter().map(|row| row[0]).collect();
            assert_eq!(first, expected, "{text}");
        }
        checked += 1;
    }
    assert_eq!(checked, 330);
}

/// StretchDIBits of an RLE DIB to twice its size leaves the pixels
/// where it would have drawn the skipped ones as they were.
#[test]
fn a_stretched_rle_dib_leaves_the_pixels_it_skips() {
    let (mut cpu, mem, info, bits) = rle_case();
    let args = [mem, 10, 20, 8, 4, 0, 0, 4, 2, bits, info, 0, SRCCOPY];
    assert_eq!(bitmap::stretch_dib(&mut cpu, &args, false), Some(2));
    let top = vec![5; 8];
    let bottom = vec![9, 9, 9, 9, 5, 5, 9, 9];
    assert_eq!(
        section_rows(&mut cpu, 10, 20..24, 8),
        [top.clone(), top, bottom.clone(), bottom]
    );
}

/// RLE codes with biSizeImage 0 give no size for the codes, and Windows
/// 98 SE draws none of them: SetDIBitsToDevice returns 0, StretchDIBits
/// GDI_ERROR, and CreateDIBitmap with CBM_INIT makes no bitmap
/// (fixtures/probe-rle-size-zero). Deus Ex's splash screen has such
/// codes, which the built-in LoadBitmap reads to the end of the
/// resource.
#[test]
fn rle_codes_of_no_size_draw_nothing() {
    let (mut cpu, mem, info, bits) = rle_case();
    cpu.bus.guest_write_32(info + 20, 0);
    let args = [mem, 10, 20, 4, 2, 0, 0, 0, 2, bits, info, 0];
    assert_eq!(bitmap::set_di_bits_to_device(&mut cpu, &args), Some(0));
    let args = [mem, 10, 20, 8, 4, 0, 0, 4, 2, bits, info, 0, SRCCOPY];
    assert_eq!(bitmap::stretch_di_bits(&mut cpu, &args), Some(GDI_ERROR));
    assert_eq!(section_rows(&mut cpu, 10, 20..24, 8), vec![vec![5; 8]; 4]);
    const CBM_INIT: u32 = 4;
    let args = [mem, info, CBM_INIT, bits, info, 0];
    assert_eq!(bitmap::create_di_bitmap(&mut cpu, &args), Some(0));
}

/// DrawDibDraw's picks, from a bottom-up DIB of 8 and of 13 pixels,
/// across and down, as Windows 98 SE shows them (fixtures/probe-enh-
/// metafile, "DrawDibDraw sweep COLORONCOLOR ..."; 'c' is pixel 12).
#[test]
fn draw_dib_picks_the_pixels_windows_98_does() {
    for (from, to, down, want) in [
        (8, 5, false, "02457"),
        (8, 5, true, "02357"),
        (8, 3, false, "036"),
        (8, 3, true, "147"),
        (8, 10, false, "0012344567"),
        (8, 10, true, "0123345677"),
        (4, 1, true, "3"),
        (13, 4, false, "047a"),
        (13, 5, true, "1469c"),
    ] {
        let got: String = (0..to)
            .map(|p| draw::draw_dib_pick(p, (0, to), (0, from), down))
            .map(|v| char::from_digit(v as u32, 16).unwrap())
            .collect();
        assert_eq!(got, want, "{from} to {to}, down {down}");
    }
}

/// A SetDIBits that fails takes the time Windows 98 SE took to refuse
/// it on the Pentium II 350 (fixtures/probe-gdi-upload/results,
/// f2-*.txt): the probe's 416x158 bits into a narrower bitmap, from
/// past the last scan line and with 0x8000 lines.
#[test]
fn failed_uploads_take_the_time_windows_took_to_refuse_them() {
    let (width, height) = (416, 158);
    let cases = [
        // 8-bit bits, 24-bit bits and RLE8, into a narrower bitmap.
        (8, 0, width - 8, 0, height, 23_950),
        (24, 0, width - 8, 0, height, 26_432),
        (8, 1, width - 8, 0, height, 7_950),
        // From past the last scan line.
        (8, 0, width, height, height, 23_600),
        (8, 1, width, height, height, 7_650),
        // 0x8000 lines.
        (8, 0, width, 0, 0x8000, 37_313),
        (24, 0, width, 0, 0x8000, 29_384),
        (8, 1, width, 0, 0x8000, 21_150),
    ];
    for (bpp, compression, bitmap_width, start, lines, measured) in cases {
        let (mut cpu, screen) = machine(DesktopDepth::Palette, &game_colors());
        cpu.model = crate::cpu::CpuModel::PentiumII;
        cpu.bus.set_cycles_per_ms(102_494);
        let info = SCRATCH + 0x1000;
        let bits = if compression == 1 {
            probe_rle8(width, height, 28)
        } else {
            vec![7u8; (width * height * bpp / 8) as usize]
        };
        put_dib(&mut cpu, info, width, height, bpp, compression, 0, &bits);
        let bitmap =
            bitmap::create_compatible_bitmap(&mut cpu, &[screen, bitmap_width, height]).unwrap();
        let ns = emulated_ns(&mut cpu, |cpu| {
            let set = bitmap::set_di_bits(cpu, &[screen, bitmap, start, lines, BITS, info, 0]);
            assert_eq!(set, Some(0));
        });
        assert!(
            ns.abs_diff(measured) * 100 <= measured * 8,
            "{bpp} bits, compression {compression}, {bitmap_width} wide, from {start}, {lines} lines: {ns} ns, measured {measured}"
        );
    }
}

/// A stretched SRCCOPY goes a row at a time where it can, and leaves the
/// pixels that the loop for single pixels does. MERGECOPY with a white
/// brush goes through that one, and gives the source's pixels too.
#[test]
fn a_stretched_copy_by_rows_leaves_the_same_pixels() {
    const MERGECOPY: u32 = 0x00C0_00CA;
    let (w, h) = (37, 23);
    let source = |bpp: u32, origin: (i32, i32)| {
        let mut s = Surface::memory(w, h, bpp, Vec::new(), default_masks(bpp));
        if bpp <= 8 {
            s.colors = game_colors();
            s.colors.truncate(1 << bpp);
        }
        // Without a 32-bit pixel's top byte, which the brush hasn't.
        let mask = s.value_mask() & 0xFF_FFFF;
        for y in 0..h {
            for x in 0..w {
                let v = ((x + y * w) as u32).wrapping_mul(0x9E37_79B1) >> 7;
                s.put(x, y, v & mask);
            }
        }
        Source {
            surface: s,
            bk_color: 0xFF_FFFF,
            bk_through: None,
            origin,
            drawn: None,
        }
    };
    // Larger, as a film full screen, smaller, one way each, mirrored, part
    // of the source, past its edges and past the screen's.
    let all = (0, 0, w, h);
    let rects = [
        ((0, 0, 640, 480), all),
        ((10, 20, 10 + 2 * w, 20 + 2 * h), all),
        ((100, 50, 115, 60), all),
        ((200, 30, 300, 41), all),
        ((300, 200, 311, 390), all),
        ((420, 300, 320, 210), all),
        ((500, 100, 400, 200), all),
        ((450, 300, 550, 350), (5, 3, 20, 15)),
        ((30, 300, 130, 360), (-6, -4, w + 9, h + 7)),
        ((600, 440, 700, 520), all),
        ((-50, -40, 60, 70), all),
        ((560, 10, 564, 15), all),
    ];
    // The same source from its corner on, and with its first pixels before
    // the DC's origin.
    let origins = [(0, 0), (4, 3)];
    for depth in [
        DesktopDepth::Palette,
        DesktopDepth::HighColor,
        DesktopDepth::TrueColor32,
    ] {
        for (bpp, origin) in [4, 8, 16, 24, 32]
            .into_iter()
            .flat_map(|b| origins.map(|o| (b, o)))
        {
            for how in [Stretch::Plain, Stretch::Gdi, Stretch::DrawDib] {
                let pixels = [SRCCOPY, MERGECOPY].map(|rop| {
                    let (mut cpu, screen) = machine(depth, &game_colors());
                    // COLORONCOLOR, which merges no pixels.
                    dc::set_stretch_blt_mode(&mut cpu, &[screen, 3]);
                    dc::exclude_clip_rect(&mut cpu, &[screen, 220, 220, 240, 240]);
                    for (to, from) in rects {
                        let from = Some((source(bpp, origin), from));
                        assert!(draw::blit_with(&mut cpu, screen, to, from, rop, how));
                    }
                    screen_pixels(&mut cpu)
                });
                assert!(pixels[0].iter().any(|&b| b != pixels[0][0]));
                assert!(pixels[0] == pixels[1], "{depth:?}, {bpp} bits, {origin:?}");
            }
        }
    }
}

/// The side of `section_dc`'s square.
const SIDE: i32 = 64;

/// A memory DC with a DIB section of 64x64 pixels at 32 bits a pixel
/// whose bits are at `bits`, and the section.
fn section_dc(cpu: &mut Cpu, bits: u32) -> (u32, u32) {
    let mut header = vec![0; 40];
    header[0] = 40;
    header[14] = 32;
    let bitmap = Bitmap {
        width: SIDE,
        height: SIDE,
        bpp: 32,
        planes: 1,
        stride: SIDE as u32 * 4,
        dib: Some(Dib {
            bits,
            header,
            colors: Vec::new(),
            masks: [0; 3],
            top_down: true,
            compression: 0,
            section: 0,
            offset: 0,
        }),
        ..Bitmap::default()
    };
    let dib = add(cpu, Kind::Bitmap { bitmap });
    let mem = dc::create_compatible_dc(cpu, &[0]).unwrap();
    dc::select_object(cpu, &[mem, dib]);
    (mem, dib)
}

/// GDI's functions that only read a surface the ToadForce's host draws
/// into (its DC's DIB section is in card memory) have the rows they read
/// brought back, and no others: a whole picture for each read of a few
/// pixels is slow. What they read is what the host has.
#[test]
fn reads_of_a_toadforce_surface_bring_back_the_rows_they_read() {
    use crate::toadforce::format::{Format, Surface as CardSurface};

    const SIZE: i32 = SIDE;
    let (mut cpu, _) = machine_on(Adapter::ToadForce, DesktopDepth::TrueColor32, &[0]);
    let cpu = &mut *cpu;
    let colour = CardSurface {
        offset: 0x40_0000,
        pitch: SIZE as u32 * 4,
        width: SIZE as u32,
        height: SIZE as u32,
        format: Format::X8R8G8B8,
    };
    let bits = crate::video::vbe::LFB_BASE as u32 + colour.offset;
    let (source, section) = section_dc(cpu, bits);
    let (target, _) = section_dc(cpu, BITS);
    let (whole, rows, pixel) = crate::bus::toadforce::tests::host_ahead(&mut cpu.bus, colour);
    let copied = |cpu: &mut Cpu, x: u32, y: u32| {
        cpu.bus.guest_read_32(BITS + (y * SIZE as u32 + x) * 4) & 0xFF_FFFF
    };

    bit_blt(cpu, target, (0, 0, 8, 8), source, 3, 16);
    assert_eq!(rows.borrow_mut().split_off(0), [(16, 24)]);
    assert_eq!(copied(cpu, 0, 0), pixel(3, 16));
    assert_eq!(copied(cpu, 7, 7), pixel(10, 23));

    // Two of the rows are there from the blit before.
    let args = [target, 0, 0, 16, 16, source, 0, 22, 8, 8, SRCCOPY];
    draw::stretch_blt(cpu, &args).unwrap();
    assert_eq!(rows.borrow_mut().split_off(0), [(24, 30)]);
    assert_eq!(copied(cpu, 15, 15), pixel(7, 29));

    let color = draw::get_pixel(cpu, &[source, 5, 40]).unwrap();
    assert_eq!(rows.borrow_mut().split_off(0), [(40, 41)]);
    assert_eq!(color.swap_bytes() >> 8, pixel(5, 40));

    // From beside the surface, where the blit reads nothing.
    bit_blt(cpu, target, (0, 0, 8, 8), source, SIZE, 48);
    assert_eq!((whole.get(), rows.borrow().len()), (0, 0));

    // Scan lines 4 and 5 from the bottom.
    for i in 0..10 {
        cpu.bus.guest_write_32(SCRATCH + 4 * i, 0);
    }
    cpu.bus.guest_write_32(SCRATCH, 40);
    cpu.bus.guest_write_32(SCRATCH + 4, SIZE as u32);
    cpu.bus.guest_write_32(SCRATCH + 8, SIZE as u32);
    cpu.bus.guest_write_32(SCRATCH + 12, 1 | 32 << 16);
    let args = [target, section, 4, 2, BITS, SCRATCH, 0];
    assert_eq!(bitmap::get_di_bits(cpu, &args), Some(2));
    assert_eq!(rows.borrow_mut().split_off(0), [(58, 60)]);
    assert_eq!(copied(cpu, 9, 0), pixel(9, 59));
    assert_eq!(copied(cpu, 9, 1), pixel(9, 58));
    assert_eq!(whole.get(), 0);

    // The picture is still the host's: a row not read yet.
    let color = draw::get_pixel(cpu, &[source, 1, 1]).unwrap();
    assert_eq!(color.swap_bytes() >> 8, pixel(1, 1));
}

/// What a test draws with GDI into a DC.
type Draw = fn(&mut Cpu, u32);

/// GDI's functions that put pixels without reading any, each as a few
/// calls on a DC of a surface of `SIDE` pixels a side.
fn puts() -> [(&'static str, Draw); 10] {
    const TRANSPARENT: u32 = 1;
    let line = |cpu: &mut Cpu, hdc: u32| {
        draw::move_to_ex(cpu, &[hdc, 60, 58, 0]);
        draw::line_to(cpu, &[hdc, 21, 7]);
    };
    [
        ("LineTo", line),
        ("a wide pen", |cpu, hdc| {
            let pen = super::create_pen(cpu, &[0, 5, 0x20_80F0]).unwrap();
            dc::select_object(cpu, &[hdc, pen]);
            draw::move_to_ex(cpu, &[hdc, -3i32 as u32, 40, 0]);
            draw::line_to(cpu, &[hdc, 50, 9]);
        }),
        ("Rectangle", |cpu, hdc| {
            draw::rectangle(cpu, &[hdc, 5, 6, 40, 30]);
        }),
        ("a hatched Ellipse", |cpu, hdc| {
            dc::set_bk_mode(cpu, &[hdc, TRANSPARENT]);
            let brush = super::create_hatch_brush(cpu, &[4, 0xFF]).unwrap();
            dc::select_object(cpu, &[hdc, brush]);
            draw::ellipse(cpu, &[hdc, 1, 1, 63, 50]);
        }),
        ("SetPixel", |cpu, hdc| {
            assert!(draw::set_pixel(cpu, &[hdc, 9, 33, 0x12_3456]).is_some_and(|c| c >> 24 == 0));
        }),
        ("text", |cpu, hdc| {
            dc::set_bk_mode(cpu, &[hdc, TRANSPARENT]);
            cpu.bus.guest_write_bytes(SCRATCH, b"rust");
            font::text_out(cpu, &[hdc, 3, 20, SCRATCH, 4]);
        }),
        ("text on its background", |cpu, hdc| {
            dc::set_bk_color(cpu, &[hdc, 0x40_C020]);
            cpu.bus.guest_write_bytes(SCRATCH, b"dos");
            font::text_out(cpu, &[hdc, 30, 41, SCRATCH, 3]);
        }),
        ("Polygon", |cpu, hdc| {
            for (i, at) in [3, 60, 40, 5, 62, 44].into_iter().enumerate() {
                cpu.bus.guest_write_32(SCRATCH + 4 * i as u32, at);
            }
            draw::polygon(cpu, &[hdc, SCRATCH, 3]);
        }),
        ("FillRgn", |cpu, hdc| {
            let region = super::rgn::create_elliptic_rgn(cpu, &[10, 12, 50, 61]).unwrap();
            let brush = super::create_hatch_brush(cpu, &[0, 0x70_3010]).unwrap();
            draw::fill_rgn(cpu, &[hdc, region, brush]);
        }),
        ("BitBlt", |cpu, hdc| {
            let args = [hdc, 8, 8, 20, 20, 0, 0, 0, 0x0000_0042];
            draw::bit_blt(cpu, &args);
        }),
    ]
}

/// GDI's functions that put pixels without reading any have nothing of a
/// surface that the ToadForce's host draws into brought back, and leave it
/// as they leave the same picture in RAM: a game that draws one line into
/// every picture would wait for the whole picture each time.
#[test]
fn lines_shapes_and_text_on_a_toadforce_surface_bring_back_nothing() {
    use crate::toadforce::format::{Format, Surface as CardSurface};

    const XOR: u32 = 7;
    let colour = CardSurface {
        offset: 0x40_0000,
        pitch: SIDE as u32 * 4,
        width: SIDE as u32,
        height: SIDE as u32,
        format: Format::X8R8G8B8,
    };
    let bits = crate::video::vbe::LFB_BASE as u32 + colour.offset;
    let len = SIDE as u32 * SIDE as u32 * 4;
    // What each draws, how many times it had the whole surface fetched,
    // and whether it changed the picture.
    let drawn = |what: &str, draws: Draw, rop2: u32| {
        let (mut cpu, _) = machine_on(Adapter::ToadForce, DesktopDepth::TrueColor32, &[0]);
        let cpu = &mut *cpu;
        let (card, _) = section_dc(cpu, bits);
        let (ram, _) = section_dc(cpu, BITS);
        let (whole, rows, pixel) = crate::bus::toadforce::tests::host_ahead(&mut cpu.bus, colour);
        for (x, y) in (0..SIDE as u32).flat_map(|y| (0..SIDE as u32).map(move |x| (x, y))) {
            let at = BITS + (y * SIDE as u32 + x) * 4;
            cpu.bus.guest_write_32(at, pixel(x, y));
        }
        let pixels = |cpu: &mut Cpu, from: u32| -> Vec<u32> {
            let words = (0..len).step_by(4);
            words.map(|at| cpu.bus.guest_read_32(from + at) & 0xFF_FFFF).collect()
        };
        let before = pixels(cpu, BITS);
        for hdc in [ram, card] {
            dc::set_rop2(cpu, &[hdc, rop2]);
            draws(cpu, hdc);
        }
        assert!(rows.borrow().is_empty(), "{what}");
        let fetched = whole.get();
        let after = pixels(cpu, BITS);
        assert!(after != before, "{what} draws nothing");
        assert!(pixels(cpu, bits) == after, "{what} draws something else");
        fetched
    };
    for (what, draws) in puts() {
        assert_eq!(drawn(what, draws, dc::R2_COPYPEN), 0, "{what}");
    }
    // A pen that mixes its color with the pixels there needs them.
    let white_line = |cpu: &mut Cpu, hdc: u32| {
        let pen = super::create_pen(cpu, &[0, 1, 0xFF_FFFF]).unwrap();
        dc::select_object(cpu, &[hdc, pen]);
        draw::move_to_ex(cpu, &[hdc, 60, 58, 0]);
        draw::line_to(cpu, &[hdc, 21, 7]);
    };
    assert_eq!(drawn("an XOR pen", white_line, XOR), 1);
}

/// GDI's functions that put pixels without reading any leave every byte
/// of a surface in a ToadForce's memory, the padding of its rows and the
/// unused byte of its pixels included, as they leave the same surface in
/// RAM, where they read it first: in each depth, with the first row at
/// the top and at the bottom, and through a clip region of two
/// rectangles.
#[test]
fn what_gdi_puts_without_reading_is_the_same_in_every_depth() {
    const WHITENESS: u32 = 0x00FF_0062;
    const PATCOPY: u32 = 0x00F0_0021;
    const SOURCE: u32 = 0x0014_0000;
    /// A DC whose section, at `SOURCE`, the blits copy from.
    fn source(cpu: &mut Cpu) -> u32 {
        for i in 0..(SIDE * SIDE) as u32 {
            let pixel = i.wrapping_mul(0x9E37_79B1);
            cpu.bus.guest_write_32(SOURCE + 4 * i, pixel);
        }
        section_dc(cpu, SOURCE).0
    }
    let blits: [(&str, Draw); 6] = [
        ("SRCCOPY", |cpu, hdc| {
            let from = source(cpu);
            draw::bit_blt(cpu, &[hdc, 7, 5, 41, 50, from, 3, 9, SRCCOPY]);
        }),
        ("StretchBlt", |cpu, hdc| {
            let from = source(cpu);
            let args = [hdc, 2, 3, 57, 31, from, 0, 0, 19, 40, SRCCOPY];
            draw::stretch_blt(cpu, &args);
        }),
        ("a source that ends before the target", |cpu, hdc| {
            let from = source(cpu);
            draw::bit_blt(cpu, &[hdc, 0, 0, 40, 40, from, 40, 44, SRCCOPY]);
        }),
        ("a copy within the surface", |cpu, hdc| {
            draw::bit_blt(cpu, &[hdc, 9, 11, 40, 40, hdc, 4, 6, SRCCOPY]);
        }),
        ("PATCOPY of a hatch with gaps", |cpu, hdc| {
            dc::set_bk_mode(cpu, &[hdc, 1]);
            let brush = super::create_hatch_brush(cpu, &[5, 0x30_90F0]).unwrap();
            dc::select_object(cpu, &[hdc, brush]);
            draw::pat_blt(cpu, &[hdc, 6, 6, 50, 44, PATCOPY]);
        }),
        ("WHITENESS", |cpu, hdc| {
            draw::pat_blt(cpu, &[hdc, 60, 1, 9, 80, WHITENESS]);
        }),
    ];
    let card = crate::video::vbe::LFB_BASE as u32 + 0x40_0000;
    let depths = [
        (8, [0; 3]),
        (16, [0x7C00, 0x3E0, 0x1F]),
        (16, [0xF800, 0x7E0, 0x1F]),
        (24, [0; 3]),
        (32, [0; 3]),
    ];
    let draws = || puts().into_iter().chain(blits);
    for ((bpp, masks), top_down, clipped) in depths.into_iter().flat_map(|depth| {
        [(true, false), (false, false), (true, true), (false, true)].map(|(t, c)| (depth, t, c))
    }) {
        let (mut cpu, _) = machine_on(Adapter::ToadForce, DesktopDepth::TrueColor32, &[0]);
        let cpu = &mut *cpu;
        for (what, draw) in draws() {
            let what = format!("{what}, {bpp} bits {masks:X?}, {top_down}, {clipped}");
            let stride = (SIDE as u32 * bpp / 8 + 12).next_multiple_of(4);
            let len = stride * SIDE as u32;
            let mut left = Vec::new();
            for bits in [BITS, card] {
                let noise = |i: u32| (i.wrapping_mul(0x9E37_79B1) >> 13) as u8;
                let before: Vec<u8> = (0..len).map(noise).collect();
                cpu.bus.guest_write_bytes(bits, &before);
                let (hdc, dib) = section_dc(cpu, bits);
                let bitmap = gdi(cpu).bitmap_mut(dib).unwrap();
                (bitmap.bpp, bitmap.stride) = (bpp as u16, stride);
                let section = bitmap.dib.as_mut().unwrap();
                section.header[14] = bpp as u8;
                section.top_down = top_down;
                if bpp == 8 {
                    section.colors = (0..256).map(|i| i * 0x01_0101).collect();
                }
                if masks[0] == 0xF800 {
                    (section.compression, section.masks) = (3, masks);
                }
                if clipped {
                    let region = super::rgn::create_rect_rgn(cpu, &[4, 2, 30, 38]).unwrap();
                    let other = super::rgn::create_rect_rgn(cpu, &[22, 20, 61, 60]).unwrap();
                    super::rgn::combine_rgn(cpu, &[region, region, other, 2]);
                    dc::select_clip_rgn(cpu, &[hdc, region]);
                }
                draw(cpu, hdc);
                let mut after = vec![0; len as usize];
                cpu.bus.guest_read_bytes(bits, &mut after);
                assert!(clipped || after != before, "{what} draws nothing");
                left.push(after);
            }
            assert!(left[0] == left[1], "{what}");
        }
    }
}

/// GDI's drawing on a surface in a ToadForce's memory takes the same
/// emulated time whether the host's GPU has newer pixels of it or card
/// memory has them all: a program runs in step with itself under both of
/// the card's renderers.
#[test]
fn drawing_on_a_toadforce_surface_takes_the_same_time_with_either_renderer() {
    use crate::toadforce::format::{Format, Surface as CardSurface};

    let colour = CardSurface {
        offset: 0x40_0000,
        pitch: SIDE as u32 * 4,
        width: SIDE as u32,
        height: SIDE as u32,
        format: Format::X8R8G8B8,
    };
    let bits = crate::video::vbe::LFB_BASE as u32 + colour.offset;
    let time = |hosted: bool| {
        let (mut cpu, _) = machine_on(Adapter::ToadForce, DesktopDepth::TrueColor32, &[0]);
        let cpu = &mut *cpu;
        cpu.bus.set_video_card(cpu.model);
        let (hdc, _) = section_dc(cpu, bits);
        if hosted {
            crate::bus::toadforce::tests::host_ahead(&mut cpu.bus, colour);
        }
        cpu.bus.charge_video_reads();
        let before = cpu.bus.clock.icount;
        draw::move_to_ex(cpu, &[hdc, 60, 58, 0]);
        draw::line_to(cpu, &[hdc, 21, 7]);
        draw::rectangle(cpu, &[hdc, 5, 6, 40, 30]);
        draw::set_pixel(cpu, &[hdc, 9, 33, 0x12_3456]);
        // BLACKNESS.
        draw::bit_blt(cpu, &[hdc, 8, 8, 20, 20, 0, 0, 0, 0x0000_0042]);
        cpu.bus.charge_video_reads();
        cpu.bus.clock.icount - before
    };
    let software = time(false);
    assert!(software > 0);
    assert_eq!(time(true), software);
}

/// PatBlt of a negative width or height draws the pixels before its
/// start, as on Windows 98 SE (fixtures/probe-patblt-negative), and a
/// mapping that flips an axis turns a positive size round the same way.
/// It drew one pixel further on: a toolbar's line at -1 from its bottom
/// edge missed the toolbar.
#[test]
fn a_pat_blt_of_negative_size_ends_before_its_start() {
    const BLACKNESS: u32 = 0x0000_0042;
    const WHITENESS: u32 = 0x00FF_0062;
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &[0]);
    let cpu = &mut *cpu;
    let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let bm = bitmap::create_compatible_bitmap(cpu, &[screen, 12, 8]).unwrap();
    dc::select_object(cpu, &[mem, bm]);
    // The pixels that `at` (x, y, width, height) makes black: the first
    // column and row, and those after the last.
    let drawn = |cpu: &mut Cpu, flip: bool, at: [i32; 4]| {
        draw::pat_blt_api(cpu, &[mem, 0, 0, 12, 8, WHITENESS]);
        if flip {
            dc::set_map_mode(cpu, &[mem, 8]); // MM_ANISOTROPIC
            dc::set_viewport_ext_ex(cpu, &[mem, -1i32 as u32, -1i32 as u32, 0]);
            dc::set_viewport_org_ex(cpu, &[mem, 8, 6, 0]);
        }
        let [x, y, w, h] = at.map(|v| v as u32);
        assert_eq!(
            draw::pat_blt_api(cpu, &[mem, x, y, w, h, BLACKNESS]),
            Some(1)
        );
        if flip {
            dc::set_viewport_org_ex(cpu, &[mem, 0, 0, 0]);
            dc::set_map_mode(cpu, &[mem, 1]); // MM_TEXT
        }
        let black: Vec<(u32, u32)> = (0..12 * 8)
            .map(|i| (i % 12, i / 12))
            .filter(|&(x, y)| draw::get_pixel(cpu, &[mem, x, y]) == Some(0))
            .collect();
        let (xs, ys) = (black.iter().map(|p| p.0), black.iter().map(|p| p.1));
        let area = (
            xs.clone().min()?,
            ys.clone().min()?,
            xs.max()? + 1,
            ys.max()? + 1,
        );
        assert_eq!(
            black.len() as u32,
            (area.2 - area.0) * (area.3 - area.1),
            "{at:?}"
        );
        Some(area)
    };
    for (at, want) in [
        ([4, 3, 3, 2], Some((4, 3, 7, 5))),
        ([4, 3, -3, 2], Some((1, 3, 4, 5))),
        ([4, 3, 3, -2], Some((4, 1, 7, 3))),
        ([4, 3, -3, -2], Some((1, 1, 4, 3))),
        ([4, 3, -1, -1], Some((3, 2, 4, 3))),
        ([0, 8, 12, -1], Some((0, 7, 12, 8))),
        ([0, 0, 12, -1], None),
    ] {
        assert_eq!(drawn(cpu, false, at), want, "{at:?}");
    }
    // Both axes flipped about 8,6.
    assert_eq!(drawn(cpu, true, [4, 3, 3, 2]), Some((1, 1, 4, 3)));
    assert_eq!(drawn(cpu, true, [4, 3, -3, -2]), Some((4, 3, 7, 5)));
}

/// BitBlt and StretchBlt with an operation that has no source go by the
/// source they are given all the same, as on Windows 98 SE
/// (fixtures/probe-patblt-negative): with none BitBlt fills as PatBlt
/// does and StretchBlt fails; at the source's size a negative fill ends
/// before its start into a bitmap of the source's kind, but not into a
/// DIB section from a monochrome bitmap, nor as a stretch. Those two
/// fail where the source reaches past its bitmap.
#[test]
fn a_fill_of_negative_size_goes_by_its_source() {
    const PATCOPY: u32 = 0x00F0_0021;
    const WHITENESS: u32 = 0x00FF_0062;
    const BLACK_BRUSH: u32 = 4;
    let (mut cpu, screen) = machine(DesktopDepth::Palette, &[0]);
    let cpu = &mut *cpu;
    let source = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let mono = bitmap::create_bitmap(cpu, &[12, 8, 1, 1, 0]).unwrap();
    dc::select_object(cpu, &[source, mono]);
    let single = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let bitmap_dc = dc::create_compatible_dc(cpu, &[screen]).unwrap();
    let bm = bitmap::create_compatible_bitmap(cpu, &[screen, 12, 8]).unwrap();
    dc::select_object(cpu, &[bitmap_dc, bm]);
    let (section, _) = section_dc(cpu, BITS);
    let black = get_stock_object(cpu, &[BLACK_BRUSH]).unwrap();
    for hdc in [bitmap_dc, section] {
        dc::select_object(cpu, &[hdc, black]);
    }
    // The rows of column 5 from 0 to 7 that a fill at 4,3 of 3 by -2
    // makes black, from a source of `from` columns and rows, or with
    // BitBlt without that.
    let rows = |cpu: &mut Cpu, hdc: u32, src: u32, from: Option<[i32; 2]>| {
        draw::pat_blt(cpu, &[hdc, 0, 0, 12, 8, WHITENESS]);
        let back = -2i32 as u32;
        let done = match from {
            None => draw::bit_blt_api(cpu, &[hdc, 4, 3, 3, back, src, 5, 5, PATCOPY]),
            Some([w, h]) => draw::stretch_blt_api(
                cpu,
                &[hdc, 4, 3, 3, back, src, 5, 5, w as u32, h as u32, PATCOPY],
            ),
        };
        let black = (0..8).filter(|&y| draw::get_pixel(cpu, &[hdc, 5, y]) == Some(0));
        (done, black.collect::<Vec<u32>>())
    };
    for hdc in [bitmap_dc, section] {
        assert_eq!(rows(cpu, hdc, 0, None), (Some(1), vec![1, 2]));
        assert_eq!(rows(cpu, hdc, 0, Some([3, -2])), (Some(0), vec![]));
        assert_eq!(rows(cpu, hdc, source, Some([3, 2])), (Some(1), vec![2, 3]));
        // The source's rows 5 to 8 reach past its bitmap's 8, and
        // columns 5 down to -2 and 5 past a 1 by 1 bitmap's.
        assert_eq!(rows(cpu, hdc, source, Some([3, 4])), (Some(0), vec![]));
        assert_eq!(rows(cpu, hdc, source, Some([-8, -4])), (Some(0), vec![]));
        assert_eq!(rows(cpu, hdc, single, Some([-6, -4])), (Some(0), vec![]));
        // A source of no size, and one that isn't a DC.
        assert_eq!(rows(cpu, hdc, single, Some([0, 0])), (Some(1), vec![]));
        assert_eq!(rows(cpu, hdc, 0x1235, None), (Some(0), vec![]));
        assert_eq!(rows(cpu, hdc, 0x1235, Some([3, -2])), (Some(0), vec![]));
    }
    // At its size the 1 by 1 bitmap counts only for a mirrored copy.
    assert_eq!(rows(cpu, bitmap_dc, single, None), (Some(1), vec![1, 2]));
    assert_eq!(rows(cpu, section, single, None), (Some(0), vec![]));
    let same_size = [None, Some([3, -2])];
    for from in same_size {
        let (turned, mirrored) = ((Some(1), vec![1, 2]), (Some(1), vec![2, 3]));
        assert_eq!(rows(cpu, bitmap_dc, source, from), turned);
        assert_eq!(rows(cpu, section, source, from), mirrored);
    }
}
