//! What GetDIBits gives for a bitmap of a 16-bit display read at 8, 4
//! and 1 bits a pixel, as Windows 98 SE gave it on an S3 Trio64 at 16
//! bits in fixtures/probe-getdibits-depth (#4726).

use super::*;
use crate::config::DesktopDepth;
use crate::win32::user32::paint::get_dc;

/// Guest memory for the header and its table, the bitmap's bits and
/// what GetDIBits writes.
const INFO: u32 = 0x0008_0000;
const BITS: u32 = 0x0010_0000;
const OUT: u32 = 0x0014_0000;

const DIB_RGB_COLORS: u32 = 0;
const DIB_PAL_COLORS: u32 = 1;

/// The FNV-1a hash of full.c's F8.BIN, F4.BIN and F1.BIN: GetDIBits of
/// a 256x256 bitmap whose pixel (x, y) is the value y * 256 + x, at 8, 4
/// and 1 bits, top down.
const WINDOWS_8: u64 = 0x3033_fe95_1940_f325;
const WINDOWS_4: u64 = 0x7b35_ca51_d787_c061;
const WINDOWS_1: u64 = 0x69b2_de13_5109_5a7d;

/// The FNV-1a hash of full.c's C1.BIN: a 512x256 bitmap whose pixels
/// (2k, y) and (2k + 1, y) both hold y * 256 + k, at 1 bit.
const WINDOWS_COLUMNS_1: u64 = 0x7f6f_d432_4a1f_82bf;

/// The FNV-1a hashes of full.c's K8.BIN (all 256 lines with a
/// BITMAPCOREHEADER, bottom up) and S8.BIN (scan lines 10 to 29, bottom
/// up), at 8 bits.
const WINDOWS_CORE_8: u64 = 0xa1d5_eed7_c829_5325;
const WINDOWS_SCANS_8: u64 = 0xbcde_099b_84d4_cf25;

/// The words full.c's P lines got with DIB_PAL_COLORS and the default
/// palette: the FNV-1a hash of the 256 at 8 bits, the first 16 of them,
/// and all of them at 4 and 1 bits. Each is the palette's entry nearest
/// the table's color, the first of two as near (76 of the 256 have two).
const PAL_WORDS_8: u64 = 0x0a20_e8b0_5c37_a915;
const PAL_WORDS: [u16; 16] = [0, 0, 4, 16, 0, 0, 4, 16, 0, 0, 4, 16, 2, 2, 6, 16];
const PAL_WORDS_4: [u16; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19];
const PAL_WORDS_1: [u16; 2] = [0, 19];

/// The same with full.c's logical palette selected (its Q lines), and
/// realized (its R lines, which got the same words).
const LOGICAL_WORDS_8: u64 = 0x3608_1122_145c_3428;
const LOGICAL_WORDS_4: [u16; 16] = [
    232, 108, 170, 162, 174, 166, 112, 168, 104, 135, 179, 47, 116, 222, 63, 134,
];
const LOGICAL_WORDS_1: [u16; 2] = [232, 134];

/// Where the tests put a LOGPALETTE, and a DIB section's header and the
/// pointer to its bits.
const PALETTE: u32 = 0x0006_0000;
const SECTION: u32 = 0x0007_0000;
const SECTION_BITS: u32 = 0x0007_1000;

/// gdb.c's 16 pixels as the bitmap stored them, and the indices Windows
/// gave them at 8, 4 and 1 bits. FC54FC, stored as FA9F, is NFL
/// Football's magenta.
const STORED: [u16; 16] = [
    0xFA9F, 0xF81F, 0xFFFF, 0xFFDF, 0x0000, 0x7BEF, 0xBDF7, 0xFB3F, 0x07E0, 0xF800, 0x001F, 0x098A,
    0xA534, 0x528A, 0xFA8A, 0x529F,
];
const AT_8: [u8; 16] = [
    235, 227, 255, 255, 0, 109, 182, 239, 28, 224, 3, 5, 182, 73, 233, 75,
];
const AT_4: [u8; 16] = [13, 13, 15, 15, 0, 8, 7, 13, 10, 9, 12, 4, 8, 8, 9, 12];
const AT_1: [u8; 16] = [1, 1, 1, 1, 0, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1];

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// A machine at a 16-bit desktop, and a compatible bitmap of
/// `width` x `height` whose pixels are `values`, set with SetBitmapBits.
fn bitmap_of(width: u32, height: u32, values: &[u16]) -> (Box<Cpu>, u32, u32) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = DesktopDepth::HighColor;
    crate::win32::user32::paint::ensure_desktop(&mut cpu);
    let screen = get_dc(&mut cpu, &[0]).unwrap();
    let bitmap = bitmap::create_compatible_bitmap(&mut cpu, &[screen, width, height]).unwrap();
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    cpu.bus.guest_write_bytes(BITS, &bytes);
    let set = bitmap::set_bitmap_bits(&mut cpu, &[bitmap, bytes.len() as u32, BITS]);
    assert_eq!(set, Some(bytes.len() as u32));
    let mem = dc::create_compatible_dc(&mut cpu, &[screen]).unwrap();
    (cpu, mem, bitmap)
}

/// GetDIBits of the bitmap at `bpp` bits, top down: the bits, the table
/// and biSizeImage.
fn read(cpu: &mut Cpu, mem: u32, bitmap: u32, width: u32, height: u32, bpp: u32) -> Read {
    read_as(cpu, mem, bitmap, width, height, bpp, DIB_RGB_COLORS)
}

/// As `read`, with the table as `usage` asks for it.
fn read_as(
    cpu: &mut Cpu,
    mem: u32,
    bitmap: u32,
    width: u32,
    height: u32,
    bpp: u32,
    usage: u32,
) -> Read {
    let header = [
        40,
        width,
        (height as i32).wrapping_neg() as u32,
        1 | bpp << 16,
        0,
        0xAAAA,
        0,
        0,
        0,
        0,
    ];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    let got = bitmap::get_di_bits(cpu, &[mem, bitmap, 0, height, OUT, INFO, usage]);
    assert_eq!(got, Some(height));
    let stride = (width * bpp).div_ceil(32) * 4;
    let mut bits = vec![0; (stride * height) as usize];
    cpu.bus.guest_read_bytes(OUT, &mut bits);
    let table = (0..1u32 << bpp)
        .map(|i| {
            let quad = cpu.bus.guest_read_32(INFO + 40 + 4 * i);
            // RGBQUAD (blue first) as a COLORREF.
            (quad & 0xFF) << 16 | (quad & 0xFF00) | (quad >> 16 & 0xFF)
        })
        .collect();
    Read {
        bits,
        table,
        size_image: cpu.bus.guest_read_32(INFO + 20),
    }
}

struct Read {
    bits: Vec<u8>,
    table: Vec<u32>,
    size_image: u32,
}

/// Every value a 16-bit pixel can have gets the index Windows gave it,
/// at each depth; the probe's files hash as these do.
#[test]
fn every_value_gets_windows_index() {
    let values: Vec<u16> = (0..=0xFFFF).collect();
    let (mut cpu, mem, bitmap) = bitmap_of(256, 256, &values);
    for (bpp, hash) in [(8, WINDOWS_8), (4, WINDOWS_4), (1, WINDOWS_1)] {
        let read = read(&mut cpu, mem, bitmap, 256, 256, bpp);
        assert_eq!(fnv1a(&read.bits), hash, "the indices at {bpp} bits");
        // As the caller had it: full.c's marker came back.
        assert_eq!(read.size_image, 0xAAAA, "biSizeImage at {bpp} bits");
    }
}

/// The tables, and gdb.c's 16 colours: the magenta of NFL Football's
/// sprites (#4726) takes FF40FF at 8 bits, and light and dark grey
/// keep their own places at 4 bits.
#[test]
fn the_tables_and_test_colours_are_windows() {
    let (mut cpu, mem, bitmap) = bitmap_of(16, 1, &STORED);
    let r8 = read(&mut cpu, mem, bitmap, 16, 1, 8);
    assert_eq!(r8.bits[..16], AT_8);
    assert_eq!(r8.table[235], 0xFF40FF);
    // Red, green and blue each in their own place, as the probe's 8-bit
    // table gives 000040 at 1, 002000 at 4 and 200000 at 32 (RRGGBB).
    assert_eq!(
        (r8.table[1], r8.table[4], r8.table[32]),
        (0x400000, 0x002000, 0x000020)
    );
    assert_eq!(
        (r8.table[0], r8.table[109], r8.table[255]),
        (0, 0x406060, 0xFFFFFF)
    );
    let r4 = read(&mut cpu, mem, bitmap, 16, 1, 4);
    let at_4: Vec<u8> = r4.bits[..8].iter().flat_map(|b| [b >> 4, b & 15]).collect();
    assert_eq!(at_4, AT_4);
    // The probe's 4-bit table, as COLORREFs.
    assert_eq!(
        r4.table,
        [
            0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0,
            0x808080, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF,
        ]
    );
    let r1 = read(&mut cpu, mem, bitmap, 16, 1, 1);
    let at_1: Vec<u8> = (0..16).map(|i| r1.bits[i / 8] >> (7 - i % 8) & 1).collect();
    assert_eq!(at_1, AT_1);
    assert_eq!(r1.table, [0, 0xFFFFFF]);
}

/// A call without the bits gets the image's size in biSizeImage, as
/// full.c's calls without them did.
#[test]
fn a_call_without_bits_keeps_the_size() {
    let (mut cpu, mem, bitmap) = bitmap_of(16, 2, &[0; 32]);
    for (bpp, size) in [(8, 32), (4, 16), (1, 8)] {
        let header = [40, 16, 2, 1 | bpp << 16, 0, 0xAAAA, 0, 0, 0, 0];
        for (i, &word) in header.iter().enumerate() {
            cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
        }
        let got = bitmap::get_di_bits(&mut cpu, &[mem, bitmap, 0, 2, 0, INFO, 0]);
        assert_eq!(got, Some(2));
        assert_eq!(
            cpu.bus.guest_read_32(INFO + 20),
            size,
            "biSizeImage at {bpp} bits"
        );
    }
}

/// At 1 bit, a value's index depends on its column: full.c put every
/// value in an even and in an odd column.
#[test]
fn every_value_in_both_columns_gets_windows_index() {
    let values: Vec<u16> = (0..512 * 256u32)
        .map(|i| ((i >> 9 << 8) | (i & 511) >> 1) as u16)
        .collect();
    let (mut cpu, mem, bitmap) = bitmap_of(512, 256, &values);
    let read = read(&mut cpu, mem, bitmap, 512, 256, 1);
    assert_eq!(fnv1a(&read.bits), WINDOWS_COLUMNS_1);
}

/// The first `n` words of the table after the header at INFO.
fn words(cpu: &mut Cpu, n: u32) -> Vec<u16> {
    (0..n)
        .map(|i| cpu.bus.guest_read_16(INFO + 40 + 2 * i))
        .collect()
}

/// GetDIBits of the 256x256 bitmap of every value with DIB_PAL_COLORS
/// at 8, 4 and 1 bits gives the words `want` (the hash of the 256 at 8
/// bits, then those at 4 and 1) and the indices of DIB_RGB_COLORS.
fn check_pal_words(cpu: &mut Cpu, mem: u32, bitmap: u32, want: (u64, &[u16], &[u16]), what: &str) {
    for (bpp, hash) in [(8, WINDOWS_8), (4, WINDOWS_4), (1, WINDOWS_1)] {
        let read = read_as(cpu, mem, bitmap, 256, 256, bpp, DIB_PAL_COLORS);
        assert_eq!(fnv1a(&read.bits), hash, "the indices at {bpp} bits, {what}");
    }
    read_as(cpu, mem, bitmap, 256, 256, 8, DIB_PAL_COLORS);
    let at_8: Vec<u8> = words(cpu, 256)
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    assert_eq!(fnv1a(&at_8), want.0, "the 256 words at 8 bits, {what}");
    read_as(cpu, mem, bitmap, 256, 256, 4, DIB_PAL_COLORS);
    assert_eq!(words(cpu, 16), want.1, "the words at 4 bits, {what}");
    read_as(cpu, mem, bitmap, 256, 256, 1, DIB_PAL_COLORS);
    assert_eq!(words(cpu, 2), want.2, "the words at 1 bit, {what}");
}

/// With DIB_PAL_COLORS, the table's words are the entries of the DC's
/// palette nearest the table's colors, the first of two as near, at
/// each depth, and the indices don't change.
#[test]
fn pal_colors_get_the_nearest_entries() {
    let values: Vec<u16> = (0..=0xFFFF).collect();
    let (mut cpu, mem, bitmap) = bitmap_of(256, 256, &values);
    read_as(&mut cpu, mem, bitmap, 256, 256, 8, DIB_PAL_COLORS);
    assert_eq!(words(&mut cpu, 16), PAL_WORDS);
    let default = (PAL_WORDS_8, &PAL_WORDS_4[..], &PAL_WORDS_1[..]);
    check_pal_words(&mut cpu, mem, bitmap, default, "the default palette");
}

/// With full.c's logical palette selected in the DC, the words are its
/// nearest entries, before RealizePalette and after it. Entries 200 to
/// 215 repeat 40 to 55, and the words name the first of each pair.
#[test]
fn pal_colors_take_the_selected_palette() {
    let values: Vec<u16> = (0..=0xFFFF).collect();
    let (mut cpu, mem, bitmap) = bitmap_of(256, 256, &values);
    cpu.bus.guest_write_32(PALETTE, 0x300 | 256 << 16);
    for k in 0..256u32 {
        let from = if (200..216).contains(&k) { k - 160 } else { k };
        let (r, g, b) = (from * 53 + 7, from * 97 + 31, from * 29 + 200);
        let entry = (r & 0xFF) | (g & 0xFF) << 8 | (b & 0xFF) << 16;
        cpu.bus.guest_write_32(PALETTE + 4 + 4 * k, entry);
    }
    let hpal = palette::create_palette(&mut cpu, &[PALETTE]).unwrap();
    assert_ne!(hpal, 0);
    assert_ne!(palette::select_palette(&mut cpu, &[mem, hpal, 0]), Some(0));
    let logical = (LOGICAL_WORDS_8, &LOGICAL_WORDS_4[..], &LOGICAL_WORDS_1[..]);
    check_pal_words(&mut cpu, mem, bitmap, logical, "selected");
    palette::realize_palette(&mut cpu, &[mem]);
    check_pal_words(&mut cpu, mem, bitmap, logical, "realized");
}

/// What full.c's U and V lines and gdb.c show: GetDIBits leaves
/// biClrUsed, biClrImportant and both resolutions as the caller set
/// them, whatever biClrUsed holds, writes the depth's whole table (or
/// the three masks for BI_BITFIELDS), and writes biSizeImage only when
/// it isn't given the bits, so a zeroed header keeps biSizeImage 0.
/// Windows 98 SE did so at 8, 16 and 32 bits a pixel for every bitmap it
/// read: the display's bitmap, a monochrome bitmap and DIB sections of
/// each depth, BI_BITFIELDS ones included, with either usage, at every
/// depth, but for the calls it failed (#4417, #4767). Bottom-up headers
/// and DIB_PAL_COLORS above 8 bits were probed only for the display's,
/// monochrome and 8-bit section's bitmaps with BI_RGB headers, so the
/// test reads only those that way. Main wrote 0 to
/// biClrUsed at 8, 4 and 1 bits, and the image's size to biSizeImage of
/// every call but those for a 16-bit display's bitmap at 8, 4 and 1
/// bits.
#[test]
fn the_header_keeps_what_windows_leaves() {
    let (mut cpu, mem, high) = bitmap_of(16, 2, &[0x1234; 32]);
    // A DIB section's bits come from the process's pages.
    crate::win32::memory::init_test_pool(&mut cpu.bus);
    let mono = bitmap::create_bitmap(&mut cpu, &[16, 2, 1, 1, 0]).unwrap();
    // An 8-bit section, and a 32-bit BI_BITFIELDS one with full.c's
    // masks. Wine's bitmap.c:1999 reads one with the masks in the other
    // order, which 98 SE may refuse to make (#4766).
    let mut sections = Vec::new();
    for (bpp, compression) in [(8, 0), (32, 3)] {
        let header = [40, 16, 2, 1 | bpp << 16, compression, 0, 0, 0, 0, 0];
        for (i, &word) in header.iter().enumerate() {
            cpu.bus.guest_write_32(SECTION + 4 * i as u32, word);
        }
        for (i, mask) in [0xFF_0000, 0xFF00, 0xFF].into_iter().enumerate() {
            cpu.bus.guest_write_32(SECTION + 40 + 4 * i as u32, mask);
        }
        let args = [0, SECTION, DIB_RGB_COLORS, SECTION_BITS, 0, 0];
        sections.push(bitmap::create_dib_section(&mut cpu, &args).unwrap());
    }
    let bitmaps = [
        (high, "16-bit"),
        (mono, "monochrome"),
        (sections[0], "8-bit section"),
        (sections[1], "32-bit BI_BITFIELDS section"),
    ];
    for (bitmap, name) in bitmaps {
        assert_ne!(bitmap, 0, "{name}");
        let depths = [
            (8, 0),
            (4, 0),
            (1, 0),
            (16, 0),
            (24, 0),
            (32, 0),
            (16, 3),
            (32, 3),
        ];
        for (bpp, compression) in depths {
            for (usage, height) in [
                (DIB_RGB_COLORS, 2u32.wrapping_neg()),
                (DIB_RGB_COLORS, 2),
                (DIB_PAL_COLORS, 2u32.wrapping_neg()),
                (DIB_PAL_COLORS, 2),
            ] {
                // No probe read with DIB_PAL_COLORS and a BI_BITFIELDS
                // header. Bottom-up headers and DIB_PAL_COLORS above 8 bits
                // were probed (gdb.c's M lines) with BI_RGB headers, for
                // every bitmap here but the BI_BITFIELDS section.
                let probed = compression == 0 && bitmap != sections[1];
                if usage == DIB_PAL_COLORS && compression == 3
                    || height == 2 && !probed
                    || usage == DIB_PAL_COLORS && bpp > 8 && !probed
                {
                    continue;
                }
                for out in [0, OUT] {
                    // 0: a zeroed header, biSizeImage 0 too (full.c's mark=0).
                    for used in [1, 0x5555, 0] {
                        let what = format!(
                            "{name} at {bpp} bits ({compression}), usage {usage}, height \
                             {height:x}, out {out:x}, biClrUsed {used:x}"
                        );
                        let header = [
                            40,
                            16,
                            height,
                            1 | bpp << 16,
                            compression,
                            if used == 0 { 0 } else { 0xAAAA },
                            0x7777,
                            0x8888,
                            used,
                            0x6666,
                        ];
                        for (i, &word) in header.iter().enumerate() {
                            cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
                        }
                        cpu.bus.guest_write_bytes(INFO + 40, &[0xCD; 1024]);
                        let args = [mem, bitmap, 0, 2, out, INFO, usage];
                        assert_eq!(bitmap::get_di_bits(&mut cpu, &args), Some(2), "{what}");
                        let fields: Vec<u32> = (6..10)
                            .map(|i| cpu.bus.guest_read_32(INFO + 4 * i))
                            .collect();
                        assert_eq!(fields, [0x7777, 0x8888, used, 0x6666], "{what}");
                        let image = (16 * bpp).div_ceil(32) * 4 * 2;
                        let size = match (out, used) {
                            (0, _) => image,
                            (_, 0) => 0,
                            _ => 0xAAAA,
                        };
                        assert_eq!(cpu.bus.guest_read_32(INFO + 20), size, "{what}");
                        // The entries written: the table's bytes that aren't
                        // CD any more, by the entry's size.
                        let mut table = [0u8; 1024];
                        cpu.bus.guest_read_bytes(INFO + 40, &mut table);
                        let entry = if usage == DIB_PAL_COLORS { 2 } else { 4 };
                        let written = table
                            .chunks(entry)
                            .filter(|e| e.iter().any(|&b| b != 0xCD))
                            .count();
                        let want = match (bpp, compression) {
                            (..=8, _) => 1 << bpp,
                            (_, 3) => 3,
                            _ => 0,
                        };
                        assert_eq!(written, want, "the entries written, {what}");
                    }
                }
            }
        }
    }
}

/// A BITMAPCOREHEADER, a range of scan lines and a bitmap of
/// CreateBitmap give the indices full.c's K8, S8 and B8 got.
#[test]
fn other_calls_get_windows_indices() {
    let values: Vec<u16> = (0..=0xFFFF).collect();
    let (mut cpu, mem, bitmap) = bitmap_of(256, 256, &values);
    for (i, word) in [12u32, 256 | 256 << 16, 1 | 8 << 16]
        .into_iter()
        .enumerate()
    {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    let got = bitmap::get_di_bits(&mut cpu, &[mem, bitmap, 0, 256, OUT, INFO, 0]);
    assert_eq!(got, Some(256));
    let mut bits = vec![0; 65536];
    cpu.bus.guest_read_bytes(OUT, &mut bits);
    assert_eq!(fnv1a(&bits), WINDOWS_CORE_8, "with a core header");

    let header = [40, 256, 256, 1 | 8 << 16, 0, 0, 0, 0, 0, 0];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    let got = bitmap::get_di_bits(&mut cpu, &[mem, bitmap, 10, 20, OUT, INFO, 0]);
    assert_eq!(got, Some(20));
    let mut bits = vec![0; 20 * 256];
    cpu.bus.guest_read_bytes(OUT, &mut bits);
    assert_eq!(fnv1a(&bits), WINDOWS_SCANS_8, "scan lines 10 to 29");

    let made = bitmap::create_bitmap(&mut cpu, &[256, 256, 1, 16, 0]).unwrap();
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    cpu.bus.guest_write_bytes(BITS, &bytes);
    let set = bitmap::set_bitmap_bits(&mut cpu, &[made, bytes.len() as u32, BITS]);
    assert_eq!(set, Some(bytes.len() as u32));
    let read = read(&mut cpu, mem, made, 256, 256, 8);
    assert_eq!(fnv1a(&read.bits), WINDOWS_8, "from CreateBitmap");
}

/// gdb.c's Z and Y lines: a call with biBitCount 0 fills in the
/// bitmap's format, zeroes the resolutions and biClrUsed (the Y lines
/// preset it to 5555), and leaves biClrImportant as the caller set it.
/// Main wrote 0 to it.
#[test]
fn a_format_query_leaves_clr_important() {
    let (mut cpu, mem, bitmap) = bitmap_of(16, 2, &[0x1234; 32]);
    let header = [40, 16, 2, 1, 0, 0, 0x7777, 0x8888, 0x5555, 0x6666];
    for (i, &word) in header.iter().enumerate() {
        cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
    }
    let args = [mem, bitmap, 0, 2, 0, INFO, DIB_RGB_COLORS];
    assert_eq!(bitmap::get_di_bits(&mut cpu, &args), Some(2));
    let fields: Vec<u32> = (3..10)
        .map(|i| cpu.bus.guest_read_32(INFO + 4 * i))
        .collect();
    // 16 bits a pixel, BI_BITFIELDS, 64 bytes, as Windows wrote for the
    // 16-bit display's bitmap.
    assert_eq!(fields, [1 | 16 << 16, 3, 64, 0, 0, 0, 0x6666]);
}

/// gdb.c's V4 lines: with a 108-byte BITMAPV4HEADER, GetDIBits treats
/// the first 40 bytes as it does a BITMAPINFOHEADER's, changes none of
/// the fields after them, and writes the table after the whole header.
#[test]
fn a_v4_header_keeps_its_fields() {
    let (mut cpu, mem, bitmap) = bitmap_of(16, 2, &[0x1234; 32]);
    for bpp in [8, 24, 32] {
        for out in [0, OUT] {
            let what = format!("{bpp} bits, out {out:x}");
            let header = [108, 16, 2u32.wrapping_neg(), 1 | bpp << 16, 0, 0xAAAA];
            cpu.bus.guest_write_bytes(INFO, &[0xCD; 108 + 1024]);
            for (i, &word) in header.iter().enumerate() {
                cpu.bus.guest_write_32(INFO + 4 * i as u32, word);
            }
            for (i, word) in [0x7777, 0x8888, 1, 0x6666].into_iter().enumerate() {
                cpu.bus.guest_write_32(INFO + 24 + 4 * i as u32, word);
            }
            let args = [mem, bitmap, 0, 2, out, INFO, DIB_RGB_COLORS];
            assert_eq!(bitmap::get_di_bits(&mut cpu, &args), Some(2), "{what}");
            let fields: Vec<u32> = (5..10)
                .map(|i| cpu.bus.guest_read_32(INFO + 4 * i))
                .collect();
            let size = if out == 0 {
                (16 * bpp).div_ceil(32) * 4 * 2
            } else {
                0xAAAA
            };
            assert_eq!(fields, [size, 0x7777, 0x8888, 1, 0x6666], "{what}");
            let mut rest = [0u8; 68];
            cpu.bus.guest_read_bytes(INFO + 40, &mut rest);
            assert!(rest.iter().all(|&b| b == 0xCD), "the V4 fields, {what}");
            let mut table = [0u8; 1024];
            cpu.bus.guest_read_bytes(INFO + 108, &mut table);
            let written = table
                .chunks(4)
                .filter(|e| e.iter().any(|&b| b != 0xCD))
                .count();
            let want = if bpp == 8 { 256 } else { 0 };
            assert_eq!(written, want, "the entries written, {what}");
        }
    }
}
