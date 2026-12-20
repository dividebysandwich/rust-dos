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

/// The FNV-1a hash of full.c's F8.BIN, F4.BIN and F1.BIN: GetDIBits of
/// a 256x256 bitmap whose pixel (x, y) is the value y * 256 + x, at 8, 4
/// and 1 bits, top down.
const WINDOWS_8: u64 = 0x3033_fe95_1940_f325;
const WINDOWS_4: u64 = 0x7b35_ca51_d787_c061;
const WINDOWS_1: u64 = 0x69b2_de13_5109_5a7d;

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
    let got = bitmap::get_di_bits(cpu, &[mem, bitmap, 0, height, OUT, INFO, 0]);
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
        assert_eq!(read.size_image, 0, "biSizeImage at {bpp} bits");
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

/// A call without the bits still gets biSizeImage, so a program that
/// allocates the bits by it gets room for them. The probe only called
/// with the bits, where Windows 98 SE left it 0.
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
