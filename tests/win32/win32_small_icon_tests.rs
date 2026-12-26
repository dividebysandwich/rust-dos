//! The small icon in the caption of a window whose class gives only a big
//! one, as Windows 95 and 98 SE draw it (`fixtures/probe-class-icon`): the
//! icon's own 16 by 16 image, or an average of the 32 by 32 one.

use iced_x86::code_asm::*;
use rust_dos::config::{DesktopDepth, WindowsVersion};
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::voodoo::Board;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const WS_VISIBLE_OVERLAPPEDWINDOW: i32 = 0x10CF_0000;

const EGA: [u32; 16] = [
    0, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0xFF0000,
    0x00FF00, 0xFFFF00, 0x0000FF, 0xFF00FF, 0x00FFFF, 0xFFFFFF,
];

/// The 256 colours of the probe's ramp.
fn ramp() -> Vec<u32> {
    let greys = (0..128).map(|i| i * 0x01_0101);
    let ramps = (0..128).map(|i| (i * 2) << 16 | (255 - i * 2) << 8 | i);
    greys.chain(ramps).collect()
}

/// An icon image of `size` by `size` and the colours `palette` (16 or 256),
/// as the probe's `icons.py` makes it.
fn image_with(
    palette: &[u32],
    size: u32,
    index: fn(u32, u32) -> u32,
    clear: fn(u32, u32) -> bool,
) -> Vec<u8> {
    let bpp = palette.len().ilog2();
    let mut b = Vec::new();
    for v in [40, size, 2 * size, bpp << 16 | 1, 0, 0, 0, 0, 0, 0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for c in palette {
        b.extend_from_slice(&c.to_le_bytes());
    }
    let mut mask = Vec::new();
    for y in (0..size).rev() {
        let mut bits = 0u32;
        let pixel = |x| if clear(x, y) { 0 } else { index(x, y) as u8 };
        for x in (0..size).step_by(8 / bpp as usize) {
            b.push(if bpp == 8 {
                pixel(x)
            } else {
                pixel(x) << 4 | pixel(x + 1)
            });
        }
        for x in 0..size {
            bits |= u32::from(clear(x, y)) << (31 - x);
        }
        mask.extend_from_slice(&bits.to_be_bytes());
    }
    b.extend(mask);
    b
}

/// A 16-colour icon image.
fn image(size: u32, index: fn(u32, u32) -> u32, clear: fn(u32, u32) -> bool) -> Vec<u8> {
    image_with(&EGA, size, index, clear)
}

fn bit(n: u32, x: u32, y: u32) -> u32 {
    n >> (x % 2 + 2 * (y % 2)) & 1
}

fn pairs(x: u32, y: u32) -> u32 {
    let n = x / 2;
    match y {
        0..4 => 15 * bit(n, x, y),
        4..8 if x % 2 == 0 => 15,
        8..12 if y % 2 == 0 => 0,
        4..16 => n,
        _ if (x + y) % 2 != 0 => (n + 5 * (y / 2 - 8)) % 16,
        _ => n,
    }
}

fn solid(_: u32, y: u32) -> u32 {
    [0, 15, 9, 12][y as usize / 2 % 4]
}

fn holes(x: u32, y: u32) -> bool {
    y < 24 && bit(x / 2, x, y) != 0 || y >= 30
}

/// A window whose class has the program's icon 1. The program writes the
/// 16 by 16 pixels at (6, 5) of the window to C:\OUT.BIN.
fn program(images: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut data = vec![0u8; 0x600];
    data[..2].copy_from_slice(b"W\0");
    data[0x10..0x1B].copy_from_slice(b"C:\\OUT.BIN\0");
    let mut b = Builder::exe(BASE);
    let mut group = vec![0, 0, 1, 0, images.len() as u8, 0];
    for (id, (size, image)) in (1u16..).zip(images) {
        b.resource(RT_ICON, id, 0x409, image);
        // The bits a pixel of the image's own header, and 0 for 256 colours.
        let bpp = image[14];
        let count = if bpp == 8 { 0 } else { 16 };
        group.extend_from_slice(&[*size, *size, count, 0, 1, 0, bpp, 0]);
        group.extend_from_slice(&(image.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    b.resource(RT_GROUP_ICON, 1, 0x409, &group);
    let names = |n: &[&'static str]| n.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let iat = b
        .imports(&[
            (
                "KERNEL32.DLL",
                &names(&["ExitProcess", "_lcreat", "_lwrite"]),
            ),
            (
                "USER32.DLL",
                &names(&[
                    "LoadIconA",
                    "RegisterClassA",
                    "CreateWindowExA",
                    "DefWindowProcA",
                    "UpdateWindow",
                    "GetWindowDC",
                ]),
            ),
            ("GDI32.DLL", &names(&["GetPixel"])),
        ])
        .concat();
    let import = |i: usize| dword_ptr(iat[i] as u64);
    let writable = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, writable);
    let class = at + 0x40;
    let pixels = at + 0x100;

    let mut a = CodeAssembler::new(32).unwrap();
    let call = |a: &mut CodeAssembler, i: usize, args: &[i32]| {
        for &v in args.iter().rev() {
            a.push(v).unwrap();
        }
        a.call(import(i)).unwrap();
    };
    call(&mut a, 3, &[BASE as i32, 1]);
    a.mov(dword_ptr((class + 20) as u64), eax).unwrap();
    a.mov(eax, import(6)).unwrap();
    a.mov(dword_ptr((class + 4) as u64), eax).unwrap();
    a.mov(dword_ptr((class + 16) as u64), BASE).unwrap();
    a.mov(dword_ptr((class + 36) as u64), at).unwrap();
    call(&mut a, 4, &[class as i32]);
    let style = WS_VISIBLE_OVERLAPPEDWINDOW;
    let name = at as i32;
    let window = [
        0,
        name,
        name + 1,
        style,
        50,
        50,
        240,
        120,
        0,
        0,
        BASE as i32,
        0,
    ];
    call(&mut a, 5, &window);
    a.mov(esi, eax).unwrap();
    a.push(eax).unwrap();
    a.call(import(7)).unwrap();
    a.push(esi).unwrap();
    a.call(import(8)).unwrap();
    a.mov(esi, eax).unwrap();
    a.xor(ebx, ebx).unwrap();
    let mut pixel = a.create_label();
    a.set_label(&mut pixel).unwrap();
    a.mov(eax, ebx).unwrap();
    a.shr(eax, 4).unwrap();
    a.add(eax, 5).unwrap();
    a.push(eax).unwrap();
    a.mov(eax, ebx).unwrap();
    a.and(eax, 15).unwrap();
    a.add(eax, 6).unwrap();
    a.push(eax).unwrap();
    a.push(esi).unwrap();
    a.call(import(9)).unwrap();
    a.mov(dword_ptr(ebx * 4 + pixels), eax).unwrap();
    a.inc(ebx).unwrap();
    a.cmp(ebx, 256).unwrap();
    a.jne(pixel).unwrap();
    call(&mut a, 1, &[at as i32 + 0x10, 0]);
    a.push(0x400).unwrap();
    a.push(pixels as i32).unwrap();
    a.push(eax).unwrap();
    a.call(import(2)).unwrap();
    call(&mut a, 0, &[0]);

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE;
    b.section(".text", &code, flags);
    b.entry(code_rva);
    b.build()
}

/// The rows the program sees, as the probe's log has them.
fn seen(name: &str, exe: &[u8], version: WindowsVersion, depth: DesktopDepth) -> Vec<String> {
    let dir = PathBuf::from("target/test_win32_small_icon").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), exe).unwrap();
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.depth = depth;
    cpu.bus.win32.version = version;
    cpu.bus.configure_voodoo(Some(Board::Voodoo3));
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let out = fs::read(dir.join("OUT.BIN")).unwrap();
            let color = |c: &[u8]| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            return out
                .chunks(64)
                .map(|row| row.chunks(4).map(color).collect::<Vec<_>>().join(" "))
                .collect();
        }
    }
    panic!("the program didn't end");
}

/// The real Windows' rows for icon `icon` at `bits`: under the case's
/// title, or under the one that it names as the same.
fn windows(version: WindowsVersion, bits: u32, icon: u32) -> Vec<String> {
    let log = if version == WindowsVersion::Win95 {
        include_str!("../../fixtures/probe-class-icon/results-win95.txt")
    } else {
        include_str!("../../fixtures/probe-class-icon/results-win98se.txt")
    };
    let mut case = format!("voodoo3, Win32, {bits} bits, icon {icon}, class, active");
    loop {
        let title = format!("== {case}");
        let mut lines = log.lines().skip_while(|l| *l != title).skip(1).peekable();
        match lines.peek().and_then(|l| l.strip_prefix("same as ")) {
            Some(same) => case = same.to_string(),
            None => return lines.take(16).map(str::to_string).collect(),
        }
    }
}

/// The versions and depths that the probe measured with the Voodoo3.
const CASES: [(WindowsVersion, u32, DesktopDepth); 6] = [
    (WindowsVersion::Win95, 8, DesktopDepth::Palette),
    (WindowsVersion::Win95, 16, DesktopDepth::HighColor),
    (WindowsVersion::Win98Se, 8, DesktopDepth::Palette),
    (WindowsVersion::Win98Se, 16, DesktopDepth::HighColor),
    (WindowsVersion::Win98Se, 24, DesktopDepth::TrueColor24),
    (WindowsVersion::Win98Se, 32, DesktopDepth::TrueColor32),
];

/// On main at d6ece32f7 every second pixel of the big icon was left out.
#[test]
fn a_caption_averages_a_class_icon_without_a_small_image() {
    let opaque = |_, _| false;
    let colors = program(&[(32, image(32, pairs, opaque))]);
    let masked = program(&[(32, image(32, solid, holes))]);
    let greys = |x, y| (x * (y / 2 + 1) + 7 * y) % 256;
    let ramp = program(&[(32, image_with(&ramp(), 32, greys, opaque))]);
    for (version, bits, depth) in CASES {
        for (icon, exe) in [(1, &colors), (2, &masked), (3, &ramp)] {
            let name = format!("average_{version:?}_{bits}_{icon}");
            let expected = windows(version, bits, icon);
            let got = seen(&name, exe, version, depth);
            assert_eq!(got, expected, "{name}");
        }
    }
}

/// On main at d6ece32f7 the caption had the 32 by 32 image, shrunk.
#[test]
fn a_caption_shows_a_class_icons_own_small_image() {
    let index = |x, y| (x + 3 * y) % 16;
    let clear = |x, y| (x + y) % 5 == 0;
    let exe = program(&[(32, image(32, index, clear)), (16, image(16, index, clear))]);
    for (version, bits, depth) in CASES {
        let name = format!("small_{version:?}_{bits}");
        let expected = windows(version, bits, 5);
        let got = seen(&name, &exe, version, depth);
        assert_eq!(got, expected, "{name}");
    }
}

/// Where Windows 98 SE's picture is one pixel too far to the right, a
/// colour can fall on a transparent pixel, which it then inverts.
#[test]
fn a_shifted_colour_inverts_a_transparent_pixel() {
    let index = |x, y| (x / 2 * 3 + y / 2) % 16;
    let clear = |x, y| (x / 2 + y / 2) % 3 == 0;
    let exe = program(&[(32, image(32, index, clear))]);
    for (version, bits, depth) in CASES {
        if version == WindowsVersion::Win95 {
            continue;
        }
        // The driver's palette has a colour in entry 243, which is the static
        // a0a0a4 inverted on the caption. rust-dos's entry is black there.
        let mut expected = windows(version, bits, 6);
        if bits == 8 {
            expected
                .iter_mut()
                .for_each(|row| *row = row.replace("9fdfbf", "000000"));
        }
        let got = seen(&format!("blocks_{bits}"), &exe, version, depth);
        assert_eq!(got, expected, "{bits} bits");
    }
}

/// A colour under the mask inverts the caption's bar. At 16 bits that is
/// an XOR of the pixels' values, which GetPixel gives a level higher: white
/// on 000080 is ffff88. On main at 1c4523500, whose GDI had the screen's
/// pixels in 32 bits, it was ffff7b (#5025).
#[test]
fn a_colour_under_the_mask_inverts_the_caption() {
    let opaque = |_, _| false;
    let under = |x, y| y % 4 == 1 || x >= 28;
    // The colours of one image and the mask of the other.
    let mut icon = image(32, pairs, opaque);
    let masked = image(32, pairs, under);
    let mask = icon.len() - 32 * 32 / 8;
    icon[mask..].copy_from_slice(&masked[mask..]);
    let exe = program(&[(32, icon)]);
    for (bits, depth) in [
        (16, DesktopDepth::HighColor),
        (24, DesktopDepth::TrueColor24),
        (32, DesktopDepth::TrueColor32),
    ] {
        let version = WindowsVersion::Win98Se;
        let expected = windows(version, bits, 8);
        let got = seen(&format!("under_{bits}"), &exe, version, depth);
        assert_eq!(got, expected, "{bits} bits");
    }
}

/// Of two small images, a 256-colour desktop shows the one with 16 colours.
#[test]
fn a_caption_shows_the_small_image_for_the_desktops_depth() {
    let opaque = |_, _| false;
    let blue = |_, _| 12;
    let exe = program(&[
        (32, image(32, blue, opaque)),
        (16, image(16, blue, opaque)),
        (16, image_with(&ramp(), 16, |x, y| x + 16 * y, opaque)),
    ]);
    for (bits, depth) in [
        (8, DesktopDepth::Palette),
        (16, DesktopDepth::HighColor),
        (24, DesktopDepth::TrueColor24),
        (32, DesktopDepth::TrueColor32),
    ] {
        let version = WindowsVersion::Win98Se;
        let expected = windows(version, bits, 7);
        let got = seen(&format!("depths_{bits}"), &exe, version, depth);
        assert_eq!(got, expected, "{bits} bits");
    }
}
