//! Printing on the built-in Windows: the printer's DCs, what
//! GetDeviceCaps and the printing escapes report of them, and the pages
//! a document prints, which come out as the `[printer]` output's files.

use super::*;
use crate::printer::{Paper, PrinterOutput, PrinterSettings};
use std::path::{Path, PathBuf};

/// Guest memory for the strings and structures the calls read.
const SCRATCH: u32 = 0x0008_0000;

/// GetDeviceCaps' indices.
const TECHNOLOGY: u32 = 2;
const HORZSIZE: u32 = 4;
const VERTSIZE: u32 = 6;
const HORZRES: u32 = 8;
const VERTRES: u32 = 10;
const BITSPIXEL: u32 = 12;
const NUMCOLORS: u32 = 24;
const RASTERCAPS: u32 = 38;
const LOGPIXELSX: u32 = 88;
const LOGPIXELSY: u32 = 90;
const PHYSICALWIDTH: u32 = 110;
const PHYSICALHEIGHT: u32 = 111;
const PHYSICALOFFSETX: u32 = 112;
const PHYSICALOFFSETY: u32 = 113;

const DT_RASPRINTER: u32 = 2;
const RC_BITBLT: u32 = 0x0001;
const RC_BANDING: u32 = 0x0002;
const RC_STRETCHDIB: u32 = 0x2000;

/// The escapes.
const NEWFRAME: u32 = 1;
const NEXTBAND: u32 = 3;
const QUERYESCSUPPORT: u32 = 8;
const STARTDOC: u32 = 10;
const ENDDOC: u32 = 11;
const GETPHYSPAGESIZE: u32 = 12;
const GETPRINTINGOFFSET: u32 = 13;
const PASSTHROUGH: u32 = 19;

const BLACKNESS: u32 = 0x0000_0042;
const SP_ERROR: u32 = 0xFFFF_FFFF;

/// GDI32's function `name` with `args`.
fn call(cpu: &mut Cpu, name: &str, args: &[u32]) -> u32 {
    let api = APIS
        .iter()
        .find(|a| a.name == name)
        .unwrap_or_else(|| panic!("GDI32 has no {}", name));
    (api.handler)(cpu, args).unwrap_or_else(|| panic!("{} didn't return", name))
}

/// The string `s` in guest memory at `at`, its address.
fn string(cpu: &mut Cpu, at: u32, s: &str) -> u32 {
    cpu.bus.guest_write_bytes(at, s.as_bytes());
    cpu.bus.guest_write_8(at + s.len() as u32, 0);
    at
}

/// A machine whose printer prints at 200 dots an inch on Letter paper,
/// into PNG pictures in the folder `dir` (emptied first), with a process
/// for the calls' last errors.
fn machine(dir: &Path, output: PrinterOutput) -> Box<Cpu> {
    let _ = std::fs::remove_dir_all(dir);
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.win32.processes.push(Default::default());
    let settings = PrinterSettings {
        output,
        dpi: 200,
        paper: Paper::Letter,
        docpath: dir.to_path_buf(),
        ..PrinterSettings::default()
    };
    cpu.bus.configure_printer(&settings, dir);
    cpu
}

/// CreateDCA("RUSTDOS", device) (CreateICA if `info`).
fn create(cpu: &mut Cpu, device: &str, info: bool) -> u32 {
    let driver = string(cpu, SCRATCH, "RUSTDOS");
    let device = string(cpu, SCRATCH + 0x20, device);
    let f = if info { "CreateICA" } else { "CreateDCA" };
    call(cpu, f, &[driver, device, 0, 0])
}

/// The printer's name, as WIN.INI has it.
const PRINTER: &str = "rust-dos Printer";

#[test]
fn a_printer_dc_has_a_page_of_paper() {
    let dir = crate::test_dir::path("gdi-print-caps");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    let hdc = create(&mut cpu, PRINTER, false);
    assert_ne!(hdc, 0, "CreateDCA of the printer");
    let cap = |cpu: &mut Cpu, i: u32| call(cpu, "GetDeviceCaps", &[hdc, i]);
    assert_eq!(cap(&mut cpu, TECHNOLOGY), DT_RASPRINTER);
    assert_eq!(cap(&mut cpu, LOGPIXELSX), 200);
    assert_eq!(cap(&mut cpu, LOGPIXELSY), 200);
    // Letter paper, 8.5 by 11 inches, and a quarter of an inch it
    // doesn't print on around it.
    assert_eq!(cap(&mut cpu, PHYSICALWIDTH), 1700);
    assert_eq!(cap(&mut cpu, PHYSICALHEIGHT), 2200);
    assert_eq!(cap(&mut cpu, PHYSICALOFFSETX), 50);
    assert_eq!(cap(&mut cpu, PHYSICALOFFSETY), 50);
    assert_eq!(cap(&mut cpu, HORZRES), 1600);
    assert_eq!(cap(&mut cpu, VERTRES), 2100);
    // 8 by 10.5 inches, in millimetres.
    assert_eq!(cap(&mut cpu, HORZSIZE), 203);
    assert_eq!(cap(&mut cpu, VERTSIZE), 267);
    assert_eq!(cap(&mut cpu, BITSPIXEL), 24);
    assert_eq!(cap(&mut cpu, NUMCOLORS), u32::MAX);
    let raster = cap(&mut cpu, RASTERCAPS);
    assert_eq!(
        raster & (RC_BITBLT | RC_BANDING | RC_STRETCHDIB),
        RC_BITBLT | RC_BANDING | RC_STRETCHDIB
    );

    // An information context reports the same.
    let ic = create(&mut cpu, PRINTER, true);
    assert_ne!(ic, 0, "CreateICA of the printer");
    assert_eq!(call(&mut cpu, "GetDeviceCaps", &[ic, HORZRES]), 1600);
    assert_eq!(
        call(&mut cpu, "GetDeviceCaps", &[ic, TECHNOLOGY]),
        DT_RASPRINTER
    );

    // There is no other printer.
    assert_eq!(create(&mut cpu, "Another Printer", false), 0);
    call(&mut cpu, "DeleteDC", &[hdc]);
    call(&mut cpu, "DeleteDC", &[ic]);
}

#[test]
fn without_a_printer_there_is_no_printer_dc() {
    let dir = crate::test_dir::path("gdi-print-none");
    let mut cpu = machine(&dir, PrinterOutput::None);
    assert_eq!(create(&mut cpu, PRINTER, false), 0);
}

#[test]
fn the_screen_does_not_print() {
    let dir = crate::test_dir::path("gdi-print-screen");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    let display = string(&mut cpu, SCRATCH, "DISPLAY");
    let hdc = call(&mut cpu, "CreateDCA", &[display, 0, 0, 0]);
    assert_ne!(hdc, 0, "CreateDCA of the display");
    // StartDoc, StartPage, EndPage and EndDoc of the screen's DC fail
    // with SP_ERROR, as on Windows 98 (PRNPRB).
    let info = SCRATCH + 0x80;
    for (i, v) in [20, 0, 0, 0, 0].into_iter().enumerate() {
        cpu.bus.guest_write_32(info + 4 * i as u32, v);
    }
    assert_eq!(call(&mut cpu, "StartDocA", &[hdc, info]), SP_ERROR);
    for f in ["StartPage", "EndPage", "EndDoc"] {
        assert_eq!(call(&mut cpu, f, &[hdc]), SP_ERROR, "{}", f);
    }
    // It has no NEXTBAND.
    cpu.bus.guest_write_32(SCRATCH + 0x100, NEXTBAND);
    let query = [hdc, QUERYESCSUPPORT, 4, SCRATCH + 0x100, 0];
    assert_eq!(call(&mut cpu, "Escape", &query), 0);
    call(&mut cpu, "DeleteDC", &[hdc]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wait for the worker to finish all queued pages before counting
/// them. An incomplete PNG is then a failure, even for an extra page.
fn pictures(cpu: &mut Cpu, dir: &Path, n: usize) -> Vec<(u32, u32, Vec<u8>)> {
    cpu.bus.print_sync();
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "png") {
            pages.push(decode(&path).unwrap_or_else(|| panic!("invalid page {path:?}")));
        }
    }
    assert_eq!(pages.len(), n, "pages in {}", dir.display());
    pages
}

fn decode(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    reader.finish().ok()?;
    let rgb = match info.color_type {
        png::ColorType::Grayscale => buf[..info.buffer_size()]
            .iter()
            .flat_map(|&g| [g, g, g])
            .collect(),
        png::ColorType::Rgb => buf[..info.buffer_size()].to_vec(),
        other => panic!("a page of {:?}", other),
    };
    Some((info.width, info.height, rgb))
}

/// Whether the pixel at (`x`, `y`) of a page is black.
fn black(page: &(u32, u32, Vec<u8>), x: u32, y: u32) -> bool {
    let i = ((y * page.0 + x) * 3) as usize;
    page.2[i..i + 3] == [0, 0, 0]
}

/// Whether it is white.
fn white(page: &(u32, u32, Vec<u8>), x: u32, y: u32) -> bool {
    let i = ((y * page.0 + x) * 3) as usize;
    page.2[i..i + 3] == [255, 255, 255]
}

#[test]
fn a_document_prints_its_pages() {
    let dir = crate::test_dir::path("gdi-print-pages");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    let hdc = create(&mut cpu, PRINTER, false);
    assert_ne!(hdc, 0);
    // DOCINFOA: its size, the document's name, no output file.
    let name = string(&mut cpu, SCRATCH + 0x40, "Two pages");
    let info = SCRATCH + 0x80;
    for (i, v) in [20, name, 0, 0, 0].into_iter().enumerate() {
        cpu.bus.guest_write_32(info + 4 * i as u32, v);
    }
    let job = call(&mut cpu, "StartDocA", &[hdc, info]) as i32;
    assert!(job > 0, "StartDocA gave {}", job);
    // A black square at the corner of the first page's printable area,
    // and one further right on the second.
    assert!(call(&mut cpu, "StartPage", &[hdc]) as i32 > 0);
    // A page is started once, and ended once, as on Windows 98.
    assert_eq!(call(&mut cpu, "StartPage", &[hdc]), SP_ERROR);
    call(&mut cpu, "PatBlt", &[hdc, 0, 0, 100, 100, BLACKNESS]);
    assert!(call(&mut cpu, "EndPage", &[hdc]) as i32 > 0);
    assert_eq!(call(&mut cpu, "EndPage", &[hdc]), SP_ERROR);
    assert!(call(&mut cpu, "StartPage", &[hdc]) as i32 > 0);
    call(&mut cpu, "PatBlt", &[hdc, 200, 0, 100, 100, BLACKNESS]);
    assert!(call(&mut cpu, "EndPage", &[hdc]) as i32 > 0);
    assert!(call(&mut cpu, "EndDoc", &[hdc]) as i32 > 0);
    call(&mut cpu, "DeleteDC", &[hdc]);

    let pages = pictures(&mut cpu, &dir, 2);
    for page in &pages {
        assert_eq!(
            (page.0, page.1),
            (1700, 2200),
            "a page of Letter paper at 200 dpi"
        );
        // The margin stays white.
        assert!(white(page, 10, 10));
    }
    let first = pages
        .iter()
        .filter(|p| black(p, 60, 60) && white(p, 260, 60))
        .count();
    let second = pages
        .iter()
        .filter(|p| white(p, 60, 60) && black(p, 260, 60))
        .count();
    assert_eq!(
        (first, second),
        (1, 1),
        "each page has its own square, on white"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_aborted_document_takes_no_more_pages() {
    let dir = crate::test_dir::path("gdi-print-abort");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    std::fs::create_dir_all(&dir).unwrap();
    let hdc = create(&mut cpu, PRINTER, false);
    // StartPage before StartDoc fails.
    assert_eq!(call(&mut cpu, "StartPage", &[hdc]), SP_ERROR);
    cpu.bus.guest_write_32(SCRATCH + 0x80, 20);
    for i in 1..5 {
        cpu.bus.guest_write_32(SCRATCH + 0x80 + 4 * i, 0);
    }
    assert!(call(&mut cpu, "StartDocA", &[hdc, SCRATCH + 0x80]) as i32 > 0);
    assert!(call(&mut cpu, "StartPage", &[hdc]) as i32 > 0);
    assert!(call(&mut cpu, "AbortDoc", &[hdc]) as i32 > 0);
    assert_eq!(call(&mut cpu, "EndPage", &[hdc]), SP_ERROR);
    assert_eq!(call(&mut cpu, "EndDoc", &[hdc]), SP_ERROR);
    call(&mut cpu, "DeleteDC", &[hdc]);
    pictures(&mut cpu, &dir, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_printer_answers_the_printing_escapes() {
    let dir = crate::test_dir::path("gdi-print-escapes");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    let hdc = create(&mut cpu, PRINTER, false);
    let (inp, out) = (SCRATCH + 0x100, SCRATCH + 0x200);
    let escape = |cpu: &mut Cpu, code: u32, len: u32, inp: u32, out: u32| {
        call(cpu, "Escape", &[hdc, code, len, inp, out])
    };
    // QUERYESCSUPPORT: Windows 98's GDI32 has NEXTBAND and the page's
    // sizes for a Win32 program, and not the escapes that print a
    // document, which it fails, nor the driver's PASSTHROUGH here.
    for (code, has) in [
        (NEXTBAND, 1),
        (GETPHYSPAGESIZE, 1),
        (GETPRINTINGOFFSET, 1),
        (STARTDOC, 0),
        (NEWFRAME, 0),
        (PASSTHROUGH, 0),
    ] {
        cpu.bus.guest_write_32(inp, code);
        assert_eq!(
            escape(&mut cpu, QUERYESCSUPPORT, 4, inp, 0),
            has,
            "escape {}",
            code
        );
    }
    let name = string(&mut cpu, inp, "Banded");
    assert_eq!(escape(&mut cpu, STARTDOC, 6, name, 0), SP_ERROR);
    assert_eq!(escape(&mut cpu, NEWFRAME, 0, 0, 0), SP_ERROR);
    assert_eq!(escape(&mut cpu, ENDDOC, 0, 0, 0), SP_ERROR);
    assert!(escape(&mut cpu, GETPHYSPAGESIZE, 0, 0, out) as i32 > 0);
    assert_eq!(
        (cpu.bus.guest_read_32(out), cpu.bus.guest_read_32(out + 4)),
        (1700, 2200)
    );
    assert!(escape(&mut cpu, GETPRINTINGOFFSET, 0, 0, out) as i32 > 0);
    assert_eq!(
        (cpu.bus.guest_read_32(out), cpu.bus.guest_read_32(out + 4)),
        (50, 50)
    );
    // NEXTBAND without a document fails, with an empty band.
    assert_eq!(escape(&mut cpu, NEXTBAND, 0, 0, out), SP_ERROR);
    let band: Vec<u32> = (0..4).map(|i| cpu.bus.guest_read_32(out + 4 * i)).collect();
    assert_eq!(band, [0, 0, 0, 0], "the band without a document");

    // A page in bands: all of it in one, then an empty band that ends
    // it.
    cpu.bus.guest_write_32(SCRATCH + 0x80, 20);
    for i in 1..5 {
        cpu.bus.guest_write_32(SCRATCH + 0x80 + 4 * i, 0);
    }
    assert!(call(&mut cpu, "StartDocA", &[hdc, SCRATCH + 0x80]) as i32 > 0);
    assert!(call(&mut cpu, "StartPage", &[hdc]) as i32 > 0);
    assert!(escape(&mut cpu, NEXTBAND, 0, 0, out) as i32 > 0);
    let band: Vec<u32> = (0..4).map(|i| cpu.bus.guest_read_32(out + 4 * i)).collect();
    assert_eq!(band, [0, 0, 1600, 2100], "the first band is the page");
    call(&mut cpu, "PatBlt", &[hdc, 0, 0, 100, 100, BLACKNESS]);
    assert!(escape(&mut cpu, NEXTBAND, 0, 0, out) as i32 > 0);
    let band: Vec<u32> = (0..4).map(|i| cpu.bus.guest_read_32(out + 4 * i)).collect();
    assert_eq!(band, [0, 0, 0, 0], "an empty band ends the page");
    // The page has ended.
    assert_eq!(call(&mut cpu, "EndPage", &[hdc]), SP_ERROR);
    assert!(call(&mut cpu, "EndDoc", &[hdc]) as i32 > 0);
    call(&mut cpu, "DeleteDC", &[hdc]);

    let pages = pictures(&mut cpu, &dir, 1);
    assert!(black(&pages[0], 60, 60) && white(&pages[0], 260, 60));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A page's 32-bit bitmap is GDI's, not the display driver's, whatever
/// the desktop's depth: a DIB of four pixels stretched to five on it
/// repeats the last, as from a DIB to a DIB (`draw::Picking`), on a
/// desktop of 32 bits as on one of 16. A 32-bit bitmap a program makes
/// is the driver's on a desktop of 32 bits, and repeats the second.
#[test]
fn a_page_stretches_the_same_on_any_desktop() {
    use crate::config::DesktopDepth;
    const SRCCOPY: u32 = 0x00CC_0020;
    let (info, bits) = (SCRATCH, SCRATCH + 0x40);
    for depth in [DesktopDepth::HighColor, DesktopDepth::TrueColor32] {
        let dir = crate::test_dir::path("gdi-print-stretch");
        let mut cpu = machine(&dir, PrinterOutput::Png);
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        cpu.bus.win32.desktop_depth = depth;
        let hdc = create(&mut cpu, PRINTER, false);
        assert_ne!(hdc, 0);
        // A 24-bit DIB of 4 by 1: blue 0x10, 0x20, 0x30 and 0x40.
        let mut header = [40, 4, 1].map(u32::to_le_bytes).concat();
        header.extend_from_slice(&[1, 0, 24, 0]);
        header.resize(40, 0);
        cpu.bus.guest_write_bytes(info, &header);
        let row: Vec<u8> = (1..=4).flat_map(|i| [i * 0x10, 0, 0]).collect();
        cpu.bus.guest_write_bytes(bits, &row);
        let stretched = |cpu: &mut Cpu, hdc: u32| -> Vec<u32> {
            let args = [hdc, 0, 0, 5, 1, 0, 0, 4, 1, bits, info, 0, SRCCOPY];
            assert_eq!(call(cpu, "StretchDIBits", &args), 1);
            (0..5)
                .map(|x| call(cpu, "GetPixel", &[hdc, x, 0]) >> 16)
                .collect()
        };
        let bpp = crate::win32::screen::desktop_bpp(&cpu);
        let drawn = stretched(&mut cpu, hdc);
        assert_eq!(drawn, [0x10, 0x20, 0x30, 0x40, 0x40], "{bpp}-bit desktop");
        // A memory DC takes a bitmap of the screen's depth (or of 1
        // bit), so only a 32-bit desktop has one to compare.
        if matches!(depth, DesktopDepth::TrueColor32) {
            let mem = call(&mut cpu, "CreateCompatibleDC", &[0]);
            let bitmap = call(&mut cpu, "CreateBitmap", &[5, 1, 1, 32, 0]);
            assert_ne!(call(&mut cpu, "SelectObject", &[mem, bitmap]), 0);
            let drawn = stretched(&mut cpu, mem);
            assert_eq!(drawn, [0x10, 0x20, 0x20, 0x30, 0x40], "a bitmap");
            call(&mut cpu, "DeleteDC", &[mem]);
            call(&mut cpu, "DeleteObject", &[bitmap]);
        }
        call(&mut cpu, "DeleteDC", &[hdc]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The mapping modes' extents on a printer, as Windows 98 SE gives them
/// on the HP LaserJet Series II and the Canon Bubble-Jet BJC-4000: the
/// window the mode's units of an inch both ways, the viewport the
/// printer's dots an inch (LOGPIXELSX, not HORZSIZE and HORZRES), its
/// height negative, MM_ISOTROPIC from MM_TEXT as MM_LOMETRIC and
/// MM_ANISOTROPIC keeping what it finds. Each "map printer" line of
/// PASS.EXE (results-pass-win98se-86box.txt), at the emulator's 200 dots
/// an inch for the logged printer's, with LPtoDP of 1000,1000 rounded to
/// the nearest as there ("twips: ... 1000,1000 to 208,-208" at 300).
#[test]
fn a_printers_mapping_modes_have_windows_98s_extents() {
    let log = include_str!("../../../fixtures/probe-enh-metafile/results-pass-win98se-86box.txt");
    let dir = crate::test_dir::path("gdi-print-map");
    let mut cpu = machine(&dir, PrinterOutput::Png);
    let hdc = create(&mut cpu, PRINTER, false);
    let modes = [
        "lometric",
        "himetric",
        "loenglish",
        "hienglish",
        "twips",
        "isotropic",
        "anisotropic",
    ];
    let (mut dpi, mut lines) = (0, 0);
    for line in log.lines() {
        let Some(rest) = line.strip_prefix("map printer \"") else {
            continue;
        };
        let (_, rest) = rest.split_once("\" ").unwrap();
        let (what, want) = rest.split_once(": ").unwrap();
        if what == "caps" {
            let dots = want.rsplit(' ').next().unwrap().split(',').next().unwrap();
            dpi = dots.parse().unwrap();
            continue;
        }
        let (name, after) = match what.strip_suffix(" after lometric") {
            Some(name) => (name, true),
            None => (what, false),
        };
        let mode = 2 + modes.iter().position(|&n| n == name).unwrap() as u32;
        // The logged line at 200 dots an inch: the viewport's, and LPtoDP
        // from the window's units.
        let n: Vec<i32> = want
            .split([' ', ','])
            .filter_map(|w| w.parse().ok())
            .collect();
        // set, window x y, viewport x y, 1000 1000, to x y.
        let scale = |v: i32| v / dpi * 200;
        let to = |units: i32, dots: i32| (1000 * dots + units / 2) / units;
        let expect = if n[1] == 1 && n[3] == 1 {
            n.clone()
        } else {
            // The rounding gives the logged point at the logged printer's.
            assert_eq!([to(n[1], dpi), -to(n[2], dpi)], [n[7], n[8]], "{line}");
            let (x, y) = (to(n[1], 200), -to(n[2], 200));
            vec![n[0], n[1], n[2], scale(n[3]), scale(n[4]), 1000, 1000, x, y]
        };
        call(&mut cpu, "SetMapMode", &[hdc, 1]);
        if after {
            call(&mut cpu, "SetMapMode", &[hdc, 2]);
        }
        let r = call(&mut cpu, "SetMapMode", &[hdc, mode]);
        let at = SCRATCH + 0x100;
        for (i, v) in [0, 0, 0, 0, 1000, 1000].iter().enumerate() {
            cpu.bus.guest_write_32(at + 4 * i as u32, *v);
        }
        call(&mut cpu, "GetWindowExtEx", &[hdc, at]);
        call(&mut cpu, "GetViewportExtEx", &[hdc, at + 8]);
        call(&mut cpu, "LPtoDP", &[hdc, at + 16, 1]);
        let v: Vec<i32> = (0..6)
            .map(|i| cpu.bus.guest_read_32(at + 4 * i) as i32)
            .collect();
        let got = vec![r as i32, v[0], v[1], v[2], v[3], 1000, 1000, v[4], v[5]];
        assert_eq!(got, expect, "{line}");
        lines += 1;
    }
    assert_eq!(lines, 18);
    let _ = std::fs::remove_dir_all(&dir);
}
