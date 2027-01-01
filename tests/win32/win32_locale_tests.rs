//! The system locale of the built-in Windows (`windows_locale`): the code
//! pages, locale information and fonts a program sees under a localized
//! Windows 98, made by programs built here with rust-dos-pe's builder, as
//! in win32_comctl32_tests.rs. Each program makes its calls one after
//! another, keeps what each returned in its data, and spins; the test
//! reads the results while the program is still there.

use iced_x86::code_asm::*;
use rust_dos::config::Win32Locale;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// The results of the calls, in order.
const RESULTS: u32 = 0x40;
const MAX_CALLS: u32 = 64;
const DONE: u32 = RESULTS + 4 * MAX_CALLS;
const DATA_SIZE: usize = 0x2000;

const IMPORTS: &[(&str, &[&str])] = &[
    (
        "KERNEL32.DLL",
        &[
            "GetACP",
            "GetOEMCP",
            "GetSystemDefaultLCID",
            "MultiByteToWideChar",
            "WideCharToMultiByte",
            "GetLocaleInfoA",
            "CompareStringA",
            "GetDateFormatA",
            "SetLastError",
            "GetLastError",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "CharUpperBuffA",
            "CreateWindowExA",
            "GetSystemMetrics",
            "WINNLSEnableIME",
            "WINNLSGetEnableStatus",
        ],
    ),
    (
        "GDI32.DLL",
        &[
            "CreateCompatibleDC",
            "CreateDIBSection",
            "SelectObject",
            "SetTextColor",
            "SetBkMode",
            "TextOutA",
            "TextOutW",
            "GetTextExtentPoint32A",
            "GetTextCharset",
            "GetFontLanguageInfo",
            "GetStockObject",
            "CreateFontA",
            "GetCharWidth32A",
            "GetCharWidth32W",
            "GetCharABCWidthsA",
            "GetCharABCWidthsW",
            "GetKerningPairsA",
            "GetCharacterPlacementA",
            "GetGlyphOutlineA",
            "ExtTextOutA",
        ],
    ),
];

/// An argument a program passes.
#[derive(Clone, Copy, Debug)]
enum Arg {
    /// A value.
    I(u32),
    /// The address of the data's byte at an offset.
    At(u32),
    /// What the call of this index returned.
    Res(usize),
}

/// A call a program makes: the function's name and its arguments.
struct Call(&'static str, Vec<Arg>);

fn call(name: &'static str, args: &[Arg]) -> Call {
    Call(name, args.to_vec())
}

/// A program making `calls`, with `data` (DATA_SIZE bytes), and where its
/// data is.
fn program(data: &[u8], calls: &[Call]) -> (Vec<u8>, u32) {
    assert!(calls.len() as u32 <= MAX_CALLS);
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = IMPORTS
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = IMPORTS
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let data_at = BASE + data_rva;
    let at = |offset: u32| (data_at + offset) as u64;
    let import = |name: &str| {
        let index = IMPORTS
            .iter()
            .flat_map(|(_, names)| names.iter())
            .position(|n| *n == name)
            .unwrap_or_else(|| panic!("{name} isn't imported"));
        dword_ptr(iat[index] as u64)
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    for (i, Call(name, args)) in calls.iter().enumerate() {
        for arg in args.iter().rev() {
            match *arg {
                Arg::I(v) => a.push(v as i32).unwrap(),
                Arg::At(o) => a.push(at(o) as i32).unwrap(),
                Arg::Res(r) => a.push(dword_ptr(at(RESULTS + 4 * r as u32))).unwrap(),
            }
        }
        a.call(import(name)).unwrap();
        a.mov(dword_ptr(at(RESULTS + 4 * i as u32)), eax).unwrap();
    }
    a.mov(dword_ptr(at(DONE)), 1u32).unwrap();
    let mut again = a.create_label();
    a.set_label(&mut again).unwrap();
    a.jmp(again).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    (b.build(), data_at)
}

/// Run `calls` with `data` under the system locale `locale`: the
/// machine, still running the program, and where its data is.
fn run(test: &str, locale: Win32Locale, data: &[u8], calls: &[Call]) -> (Box<Cpu>, u32) {
    let (exe, at) = program(data, calls);
    let base = PathBuf::from("target/test_win32_locale").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), exe).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.locale = locale;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, at + DONE) == 1 {
            return (cpu, at);
        }
    }
    panic!("the program didn't finish, at {:X}", cpu.eip());
}

/// The physical address of the program's `lin`, through its page tables.
fn physical(cpu: &Cpu, lin: u32) -> usize {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    (pte & !0xFFF) as usize + (lin & 0xFFF) as usize
}

fn peek(cpu: &Cpu, lin: u32) -> u32 {
    cpu.bus.read_32(physical(cpu, lin))
}

fn peek_bytes(cpu: &Cpu, lin: u32, n: u32) -> Vec<u8> {
    (0..n)
        .map(|i| cpu.bus.read_8(physical(cpu, lin + i)))
        .collect()
}

fn results(cpu: &Cpu, data: u32, n: usize) -> Vec<u32> {
    (0..n as u32)
        .map(|i| peek(cpu, data + RESULTS + 4 * i))
        .collect()
}

fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

/// Where the data's strings and structures are: "При" in code page
/// 1251, the conversions' buffers, the month's name, "приz" for
/// CharUpperBuffA, Д in 1251 and in UTF-16, the DIB's BITMAPINFO and its
/// pixels' pointer.
const S_RUSSIAN: u32 = 0x400;
const S_WIDE: u32 = 0x440;
const S_BACK: u32 = 0x480;
const S_MONTH: u32 = 0x4C0;
const S_UPPER: u32 = 0x500;
const S_DE: u32 = 0x540;
const S_DE_WIDE: u32 = 0x548;
const BMI: u32 = 0x600;
const BITS: u32 = 0x680;

const CP_ACP: u32 = 0;
const LOCALE_USER_DEFAULT: u32 = 0x0400;
const LOCALE_SMONTHNAME1: u32 = 0x38;

/// The calls that read a locale's code pages and convert Russian text.
fn code_page_calls() -> (Vec<u8>, Vec<Call>) {
    use Arg::*;
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, S_RUSSIAN, b"\xCF\xF0\xE8\0");
    put(&mut data, S_UPPER, b"\xEF\xF0\xE8z\0");
    let calls = vec![
        call("GetACP", &[]),
        call("GetOEMCP", &[]),
        call("GetSystemDefaultLCID", &[]),
        call(
            "MultiByteToWideChar",
            &[
                I(CP_ACP),
                I(0),
                At(S_RUSSIAN),
                I(-1i32 as u32),
                At(S_WIDE),
                I(16),
            ],
        ),
        call(
            "WideCharToMultiByte",
            &[
                I(CP_ACP),
                I(0),
                At(S_WIDE),
                I(-1i32 as u32),
                At(S_BACK),
                I(16),
                I(0),
                I(0),
            ],
        ),
        call(
            "GetLocaleInfoA",
            &[
                I(LOCALE_USER_DEFAULT),
                I(LOCALE_SMONTHNAME1),
                At(S_MONTH),
                I(32),
            ],
        ),
        call("CharUpperBuffA", &[At(S_UPPER), I(4)]),
    ];
    (data, calls)
}

#[test]
fn a_russian_windows_has_its_code_pages_and_names() {
    let (data, calls) = code_page_calls();
    let (cpu, at) = run("russian_code_pages", Win32Locale::RuRu, &data, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[..3], &[1251, 866, 0x0419]);
    // MultiByteToWideChar reads 1251: П, р, и.
    assert_eq!(r[3], 4);
    let wide = peek_bytes(&cpu, at + S_WIDE, 8);
    assert_eq!(wide, [0x1F, 0x04, 0x40, 0x04, 0x38, 0x04, 0, 0]);
    // And back.
    assert_eq!(r[4], 4);
    assert_eq!(peek_bytes(&cpu, at + S_BACK, 4), b"\xCF\xF0\xE8\0");
    // January, "Январь", in 1251.
    assert_eq!(
        peek_bytes(&cpu, at + S_MONTH, 7),
        b"\xDF\xED\xE2\xE0\xF0\xFC\0"
    );
    // CharUpperBuffA knows the Cyrillic letters' cases: "приz" to "ПРИZ".
    assert_eq!(peek_bytes(&cpu, at + S_UPPER, 4), b"\xCF\xD0\xC8Z");
}

/// A state saved under one locale goes on under it, whatever the setting
/// is when it is loaded: the running programs keep the code pages they
/// started with, and the setting waits for the next first program. A
/// reset keeps the setting.
#[test]
fn a_state_keeps_the_locale_it_was_saved_with() {
    use rust_dos::win32::nls;
    let (data, calls) = code_page_calls();
    let (saved, _) = run("state_locale", Win32Locale::RuRu, &data, &calls);
    let state = rust_dos::savestate::machine::save(&saved);
    // Another machine, set to US English, loads it.
    let mut cpu = Cpu::new(PathBuf::from("target/test_win32_locale/state_locale"));
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.locale = Win32Locale::EnUs;
    assert_eq!(nls::current(&cpu).lcid, 0x0409);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(nls::current(&cpu).lcid, 0x0419);
    assert_eq!(nls::ansi(&cpu).number(), 1251);
    assert_eq!(cpu.bus.win32.locale, Win32Locale::EnUs);
    cpu.bus.win32.locale = Win32Locale::PlPl;
    cpu.bus.win32.reset();
    assert_eq!(cpu.bus.win32.locale, Win32Locale::PlPl);
}

#[test]
fn a_us_windows_keeps_code_page_1252() {
    let (data, calls) = code_page_calls();
    let (cpu, at) = run("us_code_pages", Win32Locale::EnUs, &data, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[..3], &[1252, 437, 0x0409]);
    // The same bytes are Ï, ð and è.
    let wide = peek_bytes(&cpu, at + S_WIDE, 6);
    assert_eq!(wide, [0xCF, 0, 0xF0, 0, 0xE8, 0]);
    assert_eq!(peek_bytes(&cpu, at + S_MONTH, 8), b"January\0");
}

/// A 64x16 DIB of 32 bits a pixel, top-down, its pixels at BITS's
/// pointer: Д drawn by TextOutA from its byte in the system's code page
/// at x 0, and by TextOutW at x 32, in white on black. The pixels and
/// the DC's character set.
fn draw_de(test: &str, locale: Win32Locale) -> (Vec<u8>, u32) {
    draw(test, locale, 0xC4, 0x0414)
}

/// As `draw_de`, with the byte `byte` and the character `wide`.
fn draw(test: &str, locale: Win32Locale, byte: u8, wide: u16) -> (Vec<u8>, u32) {
    use Arg::*;
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, S_DE, &[byte, 0]);
    put(&mut data, S_DE_WIDE, &[wide as u8, (wide >> 8) as u8, 0, 0]);
    let mut bmi = Vec::new();
    for v in [40u32, 64, -16i32 as u32] {
        bmi.extend_from_slice(&v.to_le_bytes());
    }
    bmi.extend_from_slice(&1u16.to_le_bytes());
    bmi.extend_from_slice(&32u16.to_le_bytes());
    put(&mut data, BMI, &bmi);
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI), I(0), At(BITS), I(0), I(0)],
        ),
        call("SelectObject", &[Res(0), Res(1)]),
        call("SetTextColor", &[Res(0), I(0xFF_FFFF)]),
        call("SetBkMode", &[Res(0), I(1)]),
        call("TextOutA", &[Res(0), I(0), I(0), At(S_DE), I(1)]),
        call("TextOutW", &[Res(0), I(32), I(0), At(S_DE_WIDE), I(1)]),
        call("GetTextCharset", &[Res(0)]),
    ];
    let (cpu, at) = run(test, locale, &data, &calls);
    let r = results(&cpu, at, calls.len());
    let bits = peek(&cpu, at + BITS);
    (peek_bytes(&cpu, bits, 64 * 16 * 4), r[7])
}

/// GetFontLanguageInfo of a memory DC with the system font, of a handle
/// that isn't a DC's, and the DC's character set, then the same of the
/// DC with the OEM font (OEM_FIXED_FONT), under `locale`.
fn font_language_info(test: &str, locale: Win32Locale) -> [u32; 5] {
    use Arg::*;
    let data = vec![0u8; DATA_SIZE];
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        call("GetFontLanguageInfo", &[Res(0)]),
        call("GetFontLanguageInfo", &[I(0x1234)]),
        call("GetTextCharset", &[Res(0)]),
        call("GetStockObject", &[I(10)]),
        call("SelectObject", &[Res(0), Res(4)]),
        call("GetFontLanguageInfo", &[Res(0)]),
        call("GetTextCharset", &[Res(0)]),
    ];
    let (cpu, at) = run(test, locale, &data, &calls);
    let r = results(&cpu, at, calls.len());
    [r[1], r[2], r[3], r[6], r[7]]
}

/// GetFontLanguageInfo gives GCP_DBCS (6) for a font whose bytes are in
/// a double-byte code page, such as a Japanese Windows's system font and
/// its OEM font (OEM_CHARSET, code page 932), no flags for a Western
/// one, as both are raster fonts, and GCP_ERROR (8000h) for a handle
/// that isn't a DC's. Director's TEXTXTRA.X32 calls
/// it as it starts (#3658).
#[test]
fn get_font_language_info_flags_double_byte_fonts() {
    assert_eq!(
        font_language_info("font_language_us", Win32Locale::EnUs),
        [0, 0x8000, 0, 0, 255]
    );
    assert_eq!(
        font_language_info("font_language_ja", Win32Locale::JaJp),
        [6, 0x8000, 128, 6, 255]
    );
}

/// GetKerningPairsA and GetFontLanguageInfo as Windows 98 SE gives them
/// (fixtures/probe-get-kerning-pairs): Arial has kerning pairs, sorted,
/// from "11" to the no-break space's "\xA0Y", none of the space, with
/// "AV" closer by a pixel at 16 pixels and by 19 at 256, and FLI_GLYPHS
/// with GCP_USEKERNING. A buffer of 3 gets the first three of the font's
/// own order, the no-break space's, sorted. A count with no buffer, and
/// Courier New, which has no pairs, give 0 with ERROR_INVALID_PARAMETER;
/// Courier New has FLI_GLYPHS alone. The test machine draws Arial from
/// Liberation Sans, which has 104 of Windows' 105 pairs.
#[test]
fn kerning_pairs_come_from_the_font() {
    use Arg::*;
    const FACE: u32 = 0x600;
    const COURIER: u32 = 0x620;
    const PAIRS: u32 = 0x800;
    const MOST: u32 = 0x100;
    const THREE: u32 = PAIRS + 16 * MOST;
    let font = |height: i32, face: u32| {
        let mut args = vec![I(height as u32)];
        args.extend([I(0), I(0), I(0), I(400)]);
        args.extend([I(0); 8]);
        args.push(At(face));
        call("CreateFontA", &args)
    };
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        font(-16, FACE),
        call("SelectObject", &[Res(0), Res(1)]),
        call("GetKerningPairsA", &[Res(0), I(0), I(0)]),
        call("GetKerningPairsA", &[Res(0), I(MOST), At(PAIRS)]),
        call("GetFontLanguageInfo", &[Res(0)]),
        call("SetLastError", &[I(0)]),
        call("GetKerningPairsA", &[Res(0), I(5), I(0)]),
        call("GetLastError", &[]),
        font(-20, COURIER),
        call("SelectObject", &[Res(0), Res(9)]),
        call("SetLastError", &[I(0)]),
        call("GetKerningPairsA", &[Res(0), I(0), I(0)]),
        call("GetLastError", &[]),
        call("GetFontLanguageInfo", &[Res(0)]),
        font(-256, FACE),
        call("SelectObject", &[Res(0), Res(15)]),
        call("GetKerningPairsA", &[Res(0), I(MOST), At(PAIRS + 8 * MOST)]),
        call("SelectObject", &[Res(0), Res(1)]),
        call("GetKerningPairsA", &[Res(0), I(3), At(THREE)]),
    ];
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, FACE, b"Arial\0");
    put(&mut data, COURIER, b"Courier New\0");
    let (cpu, at) = run("kerning_pairs", Win32Locale::EnUs, &data, &calls);
    let r = results(&cpu, at, calls.len());
    let n = r[3];
    assert_eq!(n, 104);
    assert_eq!(r[4], n);
    assert_eq!(r[5], 0x4_0008);
    assert_eq!((r[7], r[8]), (0, 87));
    assert_eq!((r[12], r[13], r[14]), (0, 87, 0x4_0000));
    assert_eq!(r[17], n);
    let pair = |base: u32, i: u32| {
        let w = peek(&cpu, at + base + 8 * i);
        ((w & 0xFFFF) as u8, (w >> 16) as u8, peek(&cpu, at + base + 8 * i + 4) as i32)
    };
    let all: Vec<_> = (0..n).map(|i| pair(PAIRS, i)).collect();
    assert!(all.windows(2).all(|p| (p[0].0, p[0].1) < (p[1].0, p[1].1)));
    assert_eq!((all[0], all[n as usize - 1]), ((b'1', b'1', -1), (0xA0, b'Y', 0)));
    assert!(all.iter().all(|p| p.0 != b' ' && p.1 != b' '));
    assert_eq!(r[19], 3);
    assert_eq!(pair(THREE, 0), (0xA0, b'A', -1));
    assert_eq!(peek(&cpu, at + THREE + 24), 0);
    let av = |base: u32| {
        (0..n)
            .map(|i| pair(base, i))
            .find(|p| (p.0, p.1) == (b'A', b'V'))
            .map(|p| p.2)
    };
    assert_eq!(av(PAIRS), Some(-1));
    assert_eq!(av(PAIRS + 8 * MOST), Some(-19));
}

/// GetCharacterPlacementA's glyph indices, which GetGlyphOutlineA
/// (GGO_GLYPH_INDEX) and ExtTextOutA (ETO_GLYPH_INDEX) take, as Windows 98
/// SE gives them (fixtures/probe-gdi-glyph-index): a TrueType font's are
/// the glyph numbers of its file, a raster font's the characters. Soldiers
/// of Anarchy draws all of its text this way, and had none while the
/// indices were characters and GetGlyphOutlineA refused them.
#[test]
fn glyph_indices_name_the_glyphs() {
    use Arg::*;
    const ARIAL: u32 = 0x600;
    const SANS: u32 = 0x610;
    const TEXT: u32 = 0x620;
    const MATRIX: u32 = 0x630;
    const INFO: u32 = 0x640;
    const BITS: u32 = 0x670;
    const PLACED: u32 = 0x680;
    const KERNED: u32 = 0x6B0;
    const FITTED: u32 = 0x6E0;
    const RASTER: u32 = 0x710;
    const ARRAYS: u32 = 0x800;
    const METRICS: u32 = 0xC00;
    const BYTES: u32 = 0xD00;
    // The program's text: an e with acute and a euro sign at the end, and
    // a byte that code page 1252 doesn't have.
    let text = b"Bob AVA To \xE9\x80\x81";
    let n = text.len() as u32;
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, ARIAL, b"Arial\0");
    put(&mut data, SANS, b"MS Sans Serif\0");
    put(&mut data, TEXT, text);
    put(&mut data, MATRIX, &[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    // A BITMAPINFOHEADER of 64 by 32 pixels, the top row first.
    for (i, v) in [40, 64, -32i32 as u32, 1 | 32 << 16].into_iter().enumerate() {
        put(&mut data, INFO + 4 * i as u32, &v.to_le_bytes());
    }
    let place = |results: u32, max: u32, flags: u32| {
        let args = [Res(0), At(TEXT), I(n), I(max), At(results), I(flags)];
        call("GetCharacterPlacementA", &args)
    };
    let outline = |code: u32, format: u32, k: u32| {
        let args = [
            Res(0),
            I(code),
            I(format),
            At(METRICS + 20 * k),
            I(0x80),
            At(BYTES + 0x80 * k),
            At(MATRIX),
        ];
        call("GetGlyphOutlineA", &args)
    };
    let draw = |y: u32, options: u32, text: u32| {
        let args = [Res(0), I(0), I(y), I(options), I(0), At(text), I(n), I(0)];
        call("ExtTextOutA", &args)
    };
    let font = |height: i32, face: u32| {
        let mut args = vec![I(height as u32)];
        args.extend([I(0), I(0), I(0), I(400)]);
        args.extend([I(0); 8]);
        args.push(At(face));
        call("CreateFontA", &args)
    };
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        font(16, ARIAL),
        call("SelectObject", &[Res(0), Res(1)]),
        place(PLACED, 0, 0),
        place(KERNED, 0, 8),
        place(FITTED, 40, 0x10_0000),
        // The text and, 16 rows lower, its glyphs.
        call(
            "CreateDIBSection",
            &[Res(0), At(INFO), I(0), At(BITS), I(0), I(0)],
        ),
        call("SelectObject", &[Res(0), Res(6)]),
        call("SetTextColor", &[Res(0), I(0xFF_FFFF)]),
        call("SetBkMode", &[Res(0), I(1)]),
        draw(0, 0, TEXT),
        draw(16, 0x10, ARRAYS + 0x40),
        outline(b'B' as u32, 6, 0),
        outline(0x25, 0x86, 1),
        outline(5000, 0x86, 2),
        font(13, SANS),
        call("SelectObject", &[Res(0), Res(15)]),
        place(RASTER, 0, 0),
        outline(b'B' as u32, 0x86, 3),
    ];
    // The results' arrays of 16 characters: the widths, then the glyphs.
    for (i, at) in [PLACED, KERNED, FITTED, RASTER].into_iter().enumerate() {
        let arrays = ARRAYS + 0x80 * i as u32;
        put(&mut data, at, &36u32.to_le_bytes());
        put(&mut data, at + 28, &16u32.to_le_bytes());
        // The test's program adds its data's address below.
        put(&mut data, at + 12, &arrays.to_le_bytes());
        put(&mut data, at + 24, &(arrays + 0x40).to_le_bytes());
    }
    let at = program(&data, &calls).1;
    for place in [PLACED, KERNED, FITTED, RASTER] {
        for field in [place + 12, place + 24] {
            let i = field as usize;
            let v = u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
            put(&mut data, field, &(v + at).to_le_bytes());
        }
    }
    let (cpu, at) = run("glyph_indices", Win32Locale::EnUs, &data, &calls);
    let r = results(&cpu, at, calls.len());
    let words = |base: u32| -> Vec<u16> {
        (0..n)
            .map(|i| (peek(&cpu, at + base + 2 * i) & 0xFFFF) as u16)
            .collect()
    };
    let widths = |k: u32, n: u32| -> Vec<u32> {
        (0..n)
            .map(|i| peek(&cpu, at + ARRAYS + 0x80 * k + 4 * i))
            .collect()
    };
    let arial = [0x25, 0x52, 0x45, 3, 0x24, 0x39, 0x24, 3, 0x37, 0x52, 3];
    let indices = words(ARRAYS + 0x40);
    assert_eq!(indices[..11], arial);
    // The e with acute and the euro sign have a glyph of their own in each
    // font, and the byte without a character has the missing one.
    assert!(indices[11] != 0 && indices[12] != 0 && indices[11] != indices[12]);
    assert_eq!(indices[13], 0);
    assert_eq!(r[3], 0x10_0064);
    assert_eq!(widths(0, n), [9, 7, 7, 4, 9, 9, 9, 4, 7, 7, 4, 7, 7, 10]);
    assert_eq!(r[4], 0x10_0061);
    assert_eq!(widths(1, n), [9, 7, 7, 4, 8, 8, 9, 4, 6, 7, 4, 7, 7, 10]);
    // 40 pixels take the first five.
    assert_eq!(r[5], 0x10_0024);
    assert_eq!(peek(&cpu, at + FITTED + 28), 5);
    assert_eq!(peek(&cpu, at + FITTED + 32), 5);
    assert_eq!(words(ARRAYS + 0x100 + 0x40)[4..6], [0x24, 0]);
    // The glyph 25h is the character B's.
    assert_eq!((r[12], r[13]), (80, 80));
    let glyph = |k: u32| -> Vec<u32> {
        let metrics = (0..5).map(|i| peek(&cpu, at + METRICS + 20 * k + 4 * i));
        let bits = (0..20).map(|i| peek(&cpu, at + BYTES + 0x80 * k + 4 * i));
        metrics.chain(bits).collect()
    };
    assert_eq!(glyph(0), glyph(1));
    assert_eq!(glyph(1)[..2], [7, 10]);
    assert_eq!(r[14], u32::MAX);
    let characters: Vec<u16> = text.iter().map(|&b| b as u16).collect();
    assert_eq!(words(ARRAYS + 0x180 + 0x40), characters);
    assert_eq!(r[18], u32::MAX);
    let pixels = peek_bytes(&cpu, peek(&cpu, at + BITS), 64 * 32 * 4);
    let (drawn, indexed) = pixels.split_at(64 * 16 * 4);
    assert!(drawn.iter().any(|&b| b != 0));
    assert!(drawn == indexed, "ExtTextOutA draws the glyphs as the text");
}

/// The lit pixels of the 16 columns from `x`, a row a u16.
fn glyph(pixels: &[u8], x: usize) -> Vec<u16> {
    (0..16)
        .map(|y| {
            (0..16).fold(0u16, |row, col| {
                let lit = pixels[(y * 64 + x + col) * 4] != 0;
                row | (lit as u16) << col
            })
        })
        .collect()
}

#[test]
fn a_russian_windows_draws_cyrillic_from_ansi_and_unicode() {
    let (ru, charset) = draw_de("russian_text", Win32Locale::RuRu);
    // The system font is Cyrillic (RUSSIAN_CHARSET).
    assert_eq!(charset, 204);
    let from_ansi = glyph(&ru, 0);
    assert!(from_ansi.iter().any(|&row| row != 0), "Д is drawn");
    assert_eq!(
        from_ansi,
        glyph(&ru, 32),
        "TextOutA and TextOutW draw the same Д"
    );
    // A US Windows draws the byte as Ä, and the Unicode Д as '?', since
    // its system font is Western.
    let (us, charset) = draw_de("us_text", Win32Locale::EnUs);
    assert_eq!(charset, 0);
    assert_ne!(glyph(&us, 0), from_ansi);
}

/// What a program reads under `locale`, in its ANSI code page: the
/// system's locale id, January's name, and 2 January 2000 (a Sunday) in
/// the short and the long date format.
fn dates(test: &str, locale: Win32Locale) -> (u32, [Vec<u8>; 3]) {
    use Arg::*;
    const TIME: u32 = 0x700;
    const SHORT: u32 = 0x740;
    const LONG: u32 = 0x780;
    const DATE_SHORTDATE: u32 = 1;
    const DATE_LONGDATE: u32 = 2;
    let mut data = vec![0u8; DATA_SIZE];
    let time: Vec<u8> = [2000u16, 1, 0, 2, 0, 0, 0, 0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    put(&mut data, TIME, &time);
    let user = I(LOCALE_USER_DEFAULT);
    let calls = vec![
        call("GetSystemDefaultLCID", &[]),
        call(
            "GetLocaleInfoA",
            &[user, I(LOCALE_SMONTHNAME1), At(S_MONTH), I(32)],
        ),
        call(
            "GetDateFormatA",
            &[user, I(DATE_SHORTDATE), At(TIME), I(0), At(SHORT), I(64)],
        ),
        call(
            "GetDateFormatA",
            &[user, I(DATE_LONGDATE), At(TIME), I(0), At(LONG), I(64)],
        ),
    ];
    let (cpu, at) = run(test, locale, &data, &calls);
    let r = results(&cpu, at, calls.len());
    let text = |offset: u32, len: u32| peek_bytes(&cpu, at + offset, len - 1);
    let read = [text(S_MONTH, r[1]), text(SHORT, r[2]), text(LONG, r[3])];
    (r[0], read)
}

/// Latvian (1257), Ukrainian (1251), Romanian (1250) and German (1252):
/// each locale's id, names and date formats reach the program in its
/// code page, and its system font draws its letters from their bytes as
/// from Unicode.
#[test]
fn locales_of_each_code_page_give_their_names_and_dates() {
    use rust_dos::win32::nls::CodePage;
    let cases = [
        (
            Win32Locale::LvLv,
            0x0426,
            1257,
            [
                "janvāris",
                "2000.01.02.",
                "svētdiena, 2000. gada 2. janvāris",
            ],
            'ā',
        ),
        (
            Win32Locale::UkUa,
            0x0422,
            1251,
            ["Січень", "02.01.2000", "2 Січень 2000 р."],
            'ї',
        ),
        (
            Win32Locale::RoRo,
            0x0418,
            1250,
            ["ianuarie", "02.01.2000", "2 ianuarie 2000"],
            'ş',
        ),
        (
            Win32Locale::DeDe,
            0x0407,
            1252,
            ["Januar", "02.01.2000", "Sonntag, 2. Januar 2000"],
            'ß',
        ),
    ];
    for (locale, lcid, number, expected, letter) in cases {
        let page = CodePage::by_number(number).unwrap();
        let ansi = |s: &str| page.encode(&s.encode_utf16().collect::<Vec<_>>());
        let name = locale.name();
        let (read_lcid, read) = dates(&format!("dates_{name}"), locale);
        assert_eq!(read_lcid, lcid, "{name}");
        for (got, want) in read.iter().zip(expected) {
            assert_eq!(*got, ansi(want), "{name}: {want}");
        }
        let wide = letter as u16;
        let byte = ansi(&letter.to_string())[0];
        assert!(byte >= 0x80, "{name}: {letter} has a byte of its own");
        let (pixels, _) = draw(&format!("letter_{name}"), locale, byte, wide);
        let from_ansi = glyph(&pixels, 0);
        assert!(
            from_ansi.iter().any(|&row| row != 0),
            "{name}: {letter} is drawn"
        );
        assert_eq!(from_ansi, glyph(&pixels, 32), "{name}: {letter}");
    }
}

#[test]
fn a_russian_windows_measures_unicode_in_its_code_page() {
    use Arg::*;
    const WIDTHS: u32 = 0x700;
    let width = |i: u32| At(WIDTHS + 4 * i);
    // і (Ukrainian i) is B3h in code page 1251, and ³ (U+00B3) isn't
    // there at all.
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        call("GetCharWidth32A", &[Res(0), I(0xB3), I(0xB3), width(0)]),
        call("GetCharWidth32W", &[Res(0), I(0x456), I(0x456), width(1)]),
        call("GetCharWidth32W", &[Res(0), I(0xB3), I(0xB3), width(2)]),
        call("GetCharWidth32A", &[Res(0), I(0x3F), I(0x3F), width(3)]),
    ];
    let data = vec![0u8; DATA_SIZE];
    let (cpu, at) = run("russian_widths", Win32Locale::RuRu, &data, &calls);
    assert_eq!(results(&cpu, at, calls.len())[1..], [1, 1, 1, 1]);
    let w: Vec<u32> = (0..4).map(|i| peek(&cpu, at + WIDTHS + 4 * i)).collect();
    // і's byte and і itself are as wide, and ³ is the '?' it is drawn
    // as, not the byte B3h.
    assert_ne!(w[0], w[3], "і and '?' are as wide: the test can't tell");
    assert_eq!(w[1], w[0]);
    assert_eq!(w[2], w[3]);
}

/// GetCharABCWidthsA and W as Windows 98 SE gives them
/// (fixtures/probe-get-char-abc-widths-w): W fails with
/// ERROR_CALL_NOT_IMPLEMENTED. A takes a range past FFh, a code modulo
/// 10000h, and one from 100h to FFFFh as 7Fh; a range that ends before
/// it starts, and a raster font, fail with no error set.
#[test]
fn abc_widths_take_codes_past_ffh_and_w_is_a_stub() {
    use Arg::*;
    const FACE: u32 = 0x600;
    const ABC: u32 = 0x800;
    const RANGE: u32 = 0xF00;
    let abc = |i: u32| At(ABC + 0x20 * i);
    let calls = vec![
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateFontA",
            &[
                I(-20i32 as u32),
                I(0),
                I(0),
                I(0),
                I(400),
                I(0),
                I(0),
                I(0),
                I(0),
                I(0),
                I(0),
                I(0),
                I(0),
                At(FACE),
            ],
        ),
        call("SelectObject", &[Res(0), Res(1)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x41), I(0x41), abc(0)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x7F), I(0x7F), abc(1)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x141), I(0x141), abc(2)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x1_0041), I(0x1_0041), abc(3)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x20), I(0x17F), At(RANGE)]),
        call("SetLastError", &[I(0)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x43), I(0x41), abc(4)]),
        call("GetLastError", &[]),
        call("GetCharABCWidthsW", &[Res(0), I(0x41), I(0x41), abc(5)]),
        call("GetLastError", &[]),
        // SYSTEM_FONT, a raster font.
        call("GetStockObject", &[I(13)]),
        call("SelectObject", &[Res(0), Res(13)]),
        call("SetLastError", &[I(0)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x41), I(0x41), abc(6)]),
        call("GetLastError", &[]),
        // No buffer, in the TrueType font: Windows 98 ends the program,
        // rust-dos fails the call.
        call("SelectObject", &[Res(0), Res(1)]),
        call("SetLastError", &[I(0)]),
        call("GetCharABCWidthsA", &[Res(0), I(0x41), I(0x41), I(0)]),
        call("GetLastError", &[]),
    ];
    let mut data = vec![0u8; DATA_SIZE];
    data[FACE as usize..][..6].copy_from_slice(b"Arial\0");
    let (cpu, at) = run("abc_widths", Win32Locale::EnUs, &data, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[3..8], [1, 1, 1, 1, 1]);
    assert_eq!((r[9], r[10]), (0, 0));
    assert_eq!((r[11], r[12]), (0, 120));
    assert_eq!((r[16], r[17]), (0, 0));
    assert_eq!((r[20], r[21]), (0, 87));
    let triple = |lin: u32| [0, 4, 8].map(|o| peek(&cpu, at + lin + o));
    let (a41, a7f) = (triple(ABC), triple(ABC + 0x20));
    assert_ne!(a41, a7f, "A and 7Fh are alike: the test can't tell");
    assert_eq!(triple(ABC + 0x40), a7f);
    assert_eq!(triple(ABC + 0x60), a41);
    assert_eq!(triple(RANGE + 12 * (0x41 - 0x20)), a41);
    assert_eq!(triple(RANGE + 12 * (0x141 - 0x20)), a7f);
}

/// Under an East Asian locale (ja-JP), an `ANSI_CHARSET` font (`Arial`, as
/// created with `lfCharSet = 0` by InstallShield 3) decodes Shift-JIS bytes
/// and UTF-16 CJK via the system DBCS code page while `GetTextCharset`
/// keeps `ANSI_CHARSET` (0), which `DEFAULT_CHARSET` gives as well.
/// `SHIFTJIS_CHARSET` gives MS P Gothic
/// (`fixtures/probe-japanese-faces`). Under `en-US`
/// or with `RUSSIAN_CHARSET`, single-byte glyphs are used instead (#4370;
/// exact East Asian Windows 98 SE Font Association details are unprobed,
/// #4374).
#[cfg(feature = "cjk-font")]
#[test]
fn ansi_charset_font_draws_dbcs_on_east_asian_locale() {
    use Arg::*;
    const FACE: u32 = 0x600;
    const TEXT: u32 = 0x620;
    const SIZE: u32 = 0x640;
    const DIB_BMI: u32 = 0x680;
    const DIB_BITS: u32 = 0x700;
    // Draw "の" (Shift-JIS 82h CCh via TextOutA, or UTF-16 U+306E via
    // TextOutW) in Arial with `charset` under `locale`; return
    // (GetTextCharset, extent.cx, 32x20 RGBA pixels).
    let render =
        |test: &str, locale: Win32Locale, charset: u32, wide: bool| -> (u32, i32, Vec<u8>) {
            let mut data = vec![0u8; DATA_SIZE];
            put(&mut data, FACE, b"Arial\0");
            if wide {
                put(&mut data, TEXT, &[0x6E, 0x30, 0, 0]);
            } else {
                put(&mut data, TEXT, &[0x82, 0xCC, 0]);
            }
            let mut bmi = Vec::new();
            for v in [40u32, 32, -20i32 as u32] {
                bmi.extend_from_slice(&v.to_le_bytes());
            }
            bmi.extend_from_slice(&1u16.to_le_bytes());
            bmi.extend_from_slice(&32u16.to_le_bytes());
            put(&mut data, DIB_BMI, &bmi);
            let text_out = if wide {
                call("TextOutW", &[Res(0), I(0), I(0), At(TEXT), I(1)])
            } else {
                call("TextOutA", &[Res(0), I(0), I(0), At(TEXT), I(2)])
            };
            let calls = vec![
                call("CreateCompatibleDC", &[I(0)]),
                call(
                    "CreateDIBSection",
                    &[Res(0), At(DIB_BMI), I(0), At(DIB_BITS), I(0), I(0)],
                ),
                call("SelectObject", &[Res(0), Res(1)]),
                call(
                    "CreateFontA",
                    &[
                        I(-16i32 as u32),
                        I(0),
                        I(0),
                        I(0),
                        I(400),
                        I(0),
                        I(0),
                        I(0),
                        I(charset),
                        I(0),
                        I(0),
                        I(0),
                        I(0),
                        At(FACE),
                    ],
                ),
                call("SelectObject", &[Res(0), Res(3)]),
                call("SetTextColor", &[Res(0), I(0xFF_FFFF)]),
                call("SetBkMode", &[Res(0), I(1)]),
                call("GetTextCharset", &[Res(0)]),
                call("GetTextExtentPoint32A", &[Res(0), At(TEXT), I(2), At(SIZE)]),
                text_out,
            ];
            let (cpu, at) = run(test, locale, &data, &calls);
            let r = results(&cpu, at, calls.len());
            let width = peek(&cpu, at + SIZE) as i32;
            let bits = peek(&cpu, at + DIB_BITS);
            (r[7], width, peek_bytes(&cpu, bits, 32 * 20 * 4))
        };

    let (cs_ansi_ja, cx_ansi_ja, px_ansi_ja) =
        render("fontassoc_ansi_ja", Win32Locale::JaJp, 0, false);
    let (cs_sjis_ja, cx_sjis_ja, px_sjis_ja) =
        render("fontassoc_sjis_ja", Win32Locale::JaJp, 128, false);
    let (cs_default_ja, cx_default_ja, px_default_ja) =
        render("fontassoc_default_ja", Win32Locale::JaJp, 1, false);
    let (cs_ru_ja, _, px_ru_ja) = render("fontassoc_ru_ja", Win32Locale::JaJp, 204, false);
    let (cs_ansi_us, _, px_ansi_us) = render("fontassoc_ansi_us", Win32Locale::EnUs, 0, false);
    let (_, _, px_ansi_ja_w) = render("fontassoc_ansi_ja_w", Win32Locale::JaJp, 0, true);
    let (_, _, px_ansi_us_w) = render("fontassoc_ansi_us_w", Win32Locale::EnUs, 0, true);

    assert_eq!(cs_ansi_ja, 0);
    assert_eq!(cs_sjis_ja, 128);
    assert_eq!(cs_default_ja, 0);
    assert_eq!(cs_ru_ja, 204);
    assert_eq!(cs_ansi_us, 0);
    assert!(px_sjis_ja.iter().any(|&b| b != 0));
    // U+306E is an em wide in MS P Gothic too.
    assert!(cx_sjis_ja > 0 && cx_sjis_ja <= cx_ansi_ja);
    assert!(px_ansi_ja.iter().any(|&b| b != 0));
    assert_eq!(cx_ansi_ja, cx_default_ja);
    assert_eq!(px_ansi_ja, px_default_ja);
    assert_eq!(px_ansi_ja_w, px_ansi_ja);
    assert_ne!(px_ansi_us, px_ansi_ja);
    assert_ne!(px_ansi_us_w, px_ansi_ja);
    assert_ne!(px_ru_ja, px_ansi_ja);
}

/// EnumCalendarInfoA: enumerates calendar info strings (months, abbreviated
/// months, short date formats) via the stdcall callback, stops early when the
/// callback returns 0, and rejects NULL callbacks, unsupported calendars, and
/// invalid CalType flags (#4391).
#[test]
fn enum_calendar_info_a_enumerates_and_validates() {
    const K32: &[&str] = &[
        "EnumCalendarInfoA",
        "GetLastError",
        "SetLastError",
        "lstrcatA",
    ];
    const COUNT: u32 = 0x00;
    const STOP_AT: u32 = 0x04;
    const FINISHED: u32 = 0x08;
    const RES: u32 = 0x10;
    const SEP: u32 = 0xB0;
    const BUF: u32 = 0xC0;

    let mut data = vec![0u8; 0x400];
    data[SEP as usize..][..2].copy_from_slice(b"|\0");

    let mut b = Builder::exe(BASE);
    let imps: Vec<Imp> = K32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &imps)]).concat();
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let imp = |name: &str| {
        let i = K32.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);

    let code_rva = b.next_rva();
    let start = BASE + code_rva;

    // Callback: BOOL CALLBACK cb(LPSTR s): appends s + "|" to BUF, increments
    // COUNT, and returns 0 once COUNT >= STOP_AT (when STOP_AT != 0).
    let mut a = CodeAssembler::new(32).unwrap();
    let mut keep_going = a.create_label();
    a.push(dword_ptr(esp + 4)).unwrap();
    a.push((at + BUF) as i32).unwrap();
    a.call(imp("lstrcatA")).unwrap();
    a.push((at + SEP) as i32).unwrap();
    a.push((at + BUF) as i32).unwrap();
    a.call(imp("lstrcatA")).unwrap();
    a.inc(var(COUNT)).unwrap();
    a.mov(eax, 1).unwrap();
    a.mov(ecx, var(STOP_AT)).unwrap();
    a.test(ecx, ecx).unwrap();
    a.je(keep_going).unwrap();
    a.cmp(var(COUNT), ecx).unwrap();
    a.jb(keep_going).unwrap();
    a.xor(eax, eax).unwrap();
    a.set_label(&mut keep_going).unwrap();
    a.ret_1(4).unwrap();
    let mut code = a.assemble(start as u64).unwrap();
    let main = start + code.len() as u32;

    let mut m = CodeAssembler::new(32).unwrap();
    let call_enum = |m: &mut CodeAssembler, cb: u32, lcid: u32, cal: u32, ct: u32, slot: u32| {
        m.push(0).unwrap();
        m.call(imp("SetLastError")).unwrap();
        m.push(ct as i32).unwrap();
        m.push(cal as i32).unwrap();
        m.push(lcid as i32).unwrap();
        m.push(cb as i32).unwrap();
        m.call(imp("EnumCalendarInfoA")).unwrap();
        m.mov(var(RES + slot * 8), eax).unwrap();
        m.call(imp("GetLastError")).unwrap();
        m.mov(var(RES + slot * 8 + 4), eax).unwrap();
    };
    // 0: CAL_SMONTHNAME1 (0x15) with LOCALE_USER_DEFAULT and ENUM_ALL_CALENDARS.
    call_enum(&mut m, start, 0x0400, 0xFFFF_FFFF, 0x15, 0);
    // 1: CAL_SABBREVMONTHNAME12 (0x2D) with US English and CAL_GREGORIAN.
    call_enum(&mut m, start, 0x0409, 1, 0x2D, 1);
    // 2: CAL_ICALINTVALUE (0x01).
    call_enum(&mut m, start, 0x0409, 1, 0x01, 2);
    // 3: CAL_SSHORTDATE (0x05) with early stop after 2 more items (COUNT == 5).
    m.mov(var(STOP_AT), 5).unwrap();
    call_enum(&mut m, start, 0x0409, 0xFFFF_FFFF, 0x05, 3);
    // 4: NULL callback -> FALSE, ERROR_INVALID_PARAMETER (87).
    call_enum(&mut m, 0, 0x0409, 1, 0x15, 4);
    // 5: Unsupported calendar 99 -> FALSE, ERROR_INVALID_PARAMETER (87).
    call_enum(&mut m, start, 0x0409, 99, 0x15, 5);
    // 6: Invalid CalType 0x99 -> FALSE, ERROR_INVALID_FLAGS (1004).
    call_enum(&mut m, start, 0x0409, 1, 0x99, 6);
    // 7: CAL_IYEAROFFSETRANGE (0x03) -> TRUE with 0 callback invocations.
    call_enum(&mut m, start, 0x0409, 1, 0x03, 7);
    // 8: Invalid LCID 0xDEAD -> FALSE, ERROR_INVALID_PARAMETER (87).
    call_enum(&mut m, start, 0xDEAD, 1, 0x15, 8);
    // 9: CAL_NOUSEROVERRIDE (0x8000_0000) | CAL_SSHORTDATE -> FALSE, ERROR_INVALID_FLAGS (1004) on Win98 SE.
    call_enum(&mut m, start, 0x0409, 1, 0x8000_0005, 9);
    // 10: CAL_USE_CP_ACP (0x4000_0000) | CAL_SSHORTDATE -> FALSE, ERROR_INVALID_FLAGS (1004) on Win98 SE.
    call_enum(&mut m, start, 0x0409, 1, 0x4000_0005, 10);
    // 11: CAL_SCALNAME (0x02) -> TRUE with "Gregorian Calendar".
    m.mov(var(STOP_AT), 0).unwrap();
    call_enum(&mut m, start, 0x0409, 1, 0x02, 11);
    m.mov(var(FINISHED), 1).unwrap();
    let mut spin = m.create_label();
    m.set_label(&mut spin).unwrap();
    m.jmp(spin).unwrap();

    code.extend(m.assemble(main as u64).unwrap());
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(main - BASE);
    let image = b.build();

    let dir = PathBuf::from("target/test_win32_locale/enum_calendar_info_a");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), &image).unwrap();

    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.locale = Win32Locale::EnUs;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut finished = false;
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, at + FINISHED) == 1 {
            finished = true;
            break;
        }
    }
    assert!(finished, "the program didn't finish, at {:X}", cpu.eip());

    let pair = |slot: u32| {
        (
            peek(&cpu, at + RES + slot * 8),
            peek(&cpu, at + RES + slot * 8 + 4),
        )
    };
    assert_eq!(pair(0).0, 1);
    assert_eq!(pair(1).0, 1);
    assert_eq!(pair(2).0, 1);
    assert_eq!(pair(3).0, 1);
    assert_eq!(pair(4), (0, 87));
    assert_eq!(pair(5), (0, 87));
    assert_eq!(pair(6), (0, 1004));
    assert_eq!(pair(7).0, 1);
    assert_eq!(pair(8), (0, 87));
    assert_eq!(pair(9), (0, 1004));
    assert_eq!(pair(10), (0, 1004));
    assert_eq!(pair(11).0, 1);
    assert_eq!(peek(&cpu, at + COUNT), 6);
    let raw = peek_bytes(&cpu, at + BUF, 0x100);
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let text = std::str::from_utf8(&raw[..end]).unwrap();
    assert_eq!(text, "January|Dec|1|M/d/yy|M/d/yyyy|Gregorian Calendar|");
}

/// MSVCRT's `isleadbyte`, `_isctype(c, _LEADBYTE)`, `_pctype`, `_ctype`, and
/// `__mb_cur_max` match Windows 98 SE (US and Japanese 86Box probes in
/// `fixtures/probe-msvcrt-isleadbyte/`).
#[test]
fn msvcrt_isleadbyte_follows_lc_ctype() {
    fn run_probe(test: &str, locale: Win32Locale) -> [u32; 42] {
        let mut data = vec![0u8; 0x200];
        // "C\0" at offset 0, "\0" at offset 2, results at offset 0x40, done at 0x180.
        data[0] = b'C';
        const C_STR: u32 = 0;
        const EMPTY_STR: u32 = 2;
        const RES: u32 = 0x40;
        const DONE: u32 = 0x180;

        let mut b = Builder::exe(BASE);
        let msvcrt = [
            Imp::Name("setlocale"),
            Imp::Name("isleadbyte"),
            Imp::Name("_isctype"),
            Imp::Name("__p___mb_cur_max"),
            Imp::Name("_pctype"),
            Imp::Name("_setmbcp"),
            Imp::Name("_ctype"),
        ];
        let iat = b.imports(&[("MSVCRT.DLL", &msvcrt)]).concat();
        let data_rva = b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
        let at = BASE + data_rva;
        let code_rva = b.next_rva();
        let mut a = CodeAssembler::new(32).unwrap();
        let mut slot = 0u32;
        let check = |a: &mut CodeAssembler, slot: &mut u32, val: i32| {
            a.push(val).unwrap();
            a.call(dword_ptr(iat[1] as u64)).unwrap();
            a.add(esp, 4).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let check_isctype = |a: &mut CodeAssembler, slot: &mut u32, val: i32| {
            a.push(0x8000i32).unwrap();
            a.push(val).unwrap();
            a.call(dword_ptr(iat[2] as u64)).unwrap();
            a.add(esp, 8).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let check_mb_cur_max = |a: &mut CodeAssembler, slot: &mut u32| {
            a.call(dword_ptr(iat[3] as u64)).unwrap();
            a.mov(eax, dword_ptr(eax)).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let check_pctype = |a: &mut CodeAssembler, slot: &mut u32, val: u32| {
            a.mov(eax, dword_ptr(iat[4] as u64)).unwrap();
            a.mov(eax, dword_ptr(eax)).unwrap();
            a.movzx(eax, word_ptr(eax + val * 2)).unwrap();
            a.and(eax, 0x8000u32).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let check_ctype = |a: &mut CodeAssembler, slot: &mut u32, val: u32| {
            a.mov(eax, dword_ptr(iat[6] as u64)).unwrap();
            a.movzx(eax, word_ptr(eax + (val + 1) * 2)).unwrap();
            a.and(eax, 0x8000u32).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let check_pctype_is_ctype = |a: &mut CodeAssembler, slot: &mut u32| {
            a.mov(eax, dword_ptr(iat[4] as u64)).unwrap();
            a.mov(eax, dword_ptr(eax)).unwrap();
            a.mov(ecx, dword_ptr(iat[6] as u64)).unwrap();
            a.add(ecx, 2).unwrap();
            a.cmp(eax, ecx).unwrap();
            a.sete(al).unwrap();
            a.movzx(eax, al).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };
        let set_loc = |a: &mut CodeAssembler, slot: &mut u32, cat: i32, name_off: u32| {
            a.push((at + name_off) as i32).unwrap();
            a.push(cat).unwrap();
            a.call(dword_ptr(iat[0] as u64)).unwrap();
            a.add(esp, 8).unwrap();
            a.mov(dword_ptr((at + RES + *slot * 4) as u64), eax)
                .unwrap();
            *slot += 1;
        };

        // 0..3: initial "C" locale
        check(&mut a, &mut slot, 0x81);
        check(&mut a, &mut slot, 0xE0);
        check(&mut a, &mut slot, b'A' as i32);
        check_mb_cur_max(&mut a, &mut slot);
        // 4..5: LC_NUMERIC (4) does not change LC_CTYPE
        set_loc(&mut a, &mut slot, 4, EMPTY_STR);
        check(&mut a, &mut slot, 0x81);
        // 6..20: LC_CTYPE (2) enables native code page lead bytes
        set_loc(&mut a, &mut slot, 2, EMPTY_STR);
        check(&mut a, &mut slot, 0x00);
        check(&mut a, &mut slot, b'A' as i32);
        check(&mut a, &mut slot, 0x80);
        check(&mut a, &mut slot, 0x81);
        check(&mut a, &mut slot, 0x9F);
        check(&mut a, &mut slot, 0xA0);
        check(&mut a, &mut slot, 0xDF);
        check(&mut a, &mut slot, 0xE0);
        check(&mut a, &mut slot, 0xFC);
        check(&mut a, &mut slot, 0xFD);
        check(&mut a, &mut slot, 0xFF);
        check(&mut a, &mut slot, -1);
        check(&mut a, &mut slot, -127);
        check(&mut a, &mut slot, 0x181);
        // 21..26: _isctype, _pctype, and __mb_cur_max in LC_CTYPE
        check_isctype(&mut a, &mut slot, 0x81);
        check_isctype(&mut a, &mut slot, 0x80);
        check_isctype(&mut a, &mut slot, 0x181);
        check_pctype(&mut a, &mut slot, 0x81);
        check_pctype(&mut a, &mut slot, 0x80);
        check_mb_cur_max(&mut a, &mut slot);
        // 27..30: LC_ALL (0) back to "C" clears lead bytes (Win98 SE keeps __mb_cur_max)
        set_loc(&mut a, &mut slot, 0, C_STR);
        check(&mut a, &mut slot, 0x81);
        check_pctype(&mut a, &mut slot, 0x81);
        check_mb_cur_max(&mut a, &mut slot);
        // 31..33: _setmbcp(932) leaves isleadbyte and __mb_cur_max untouched
        a.push(932i32).unwrap();
        a.call(dword_ptr(iat[5] as u64)).unwrap();
        a.add(esp, 4).unwrap();
        a.mov(dword_ptr((at + RES + slot * 4) as u64), eax).unwrap();
        slot += 1;
        check(&mut a, &mut slot, 0x81);
        check_mb_cur_max(&mut a, &mut slot);
        // 34..36: *_pctype == _ctype + 1 in "C", extra out-of-range checks
        check_pctype_is_ctype(&mut a, &mut slot);
        check(&mut a, &mut slot, 0x141);
        check(&mut a, &mut slot, -191);
        // 37..41: LC_ALL "" keeps _ctype clean while *_pctype points elsewhere
        set_loc(&mut a, &mut slot, 0, EMPTY_STR);
        check_pctype_is_ctype(&mut a, &mut slot);
        check_ctype(&mut a, &mut slot, 0x81);
        check_isctype(&mut a, &mut slot, -127);
        check(&mut a, &mut slot, 0x181);
        assert_eq!(slot, 42);
        a.mov(dword_ptr((at + DONE) as u64), 1u32).unwrap();
        let mut done = a.create_label();
        a.set_label(&mut done).unwrap();
        a.jmp(done).unwrap();

        let code = a.assemble((BASE + code_rva) as u64).unwrap();
        assert_eq!(
            b.section(
                ".text",
                &code,
                pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE
            ),
            code_rva
        );
        b.entry(code_rva);

        let dir = PathBuf::from("target/test_win32_locale").join(test);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("T.EXE"), b.build()).unwrap();

        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.enabled = true;
        cpu.bus.win32.locale = locale;
        cpu.host_console = Some(HostConsole::default());
        cpu.load_shell();
        assert!(cpu.load_executable("T.EXE", None));
        let mut finished = false;
        for _ in 0..2000 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
            run_batch(&mut cpu, &mut NoHook, false);
            let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
            if paged && peek(&cpu, at + DONE) == 1 {
                finished = true;
                break;
            }
        }
        assert!(finished, "the program didn't finish, at {:X}", cpu.eip());
        std::array::from_fn(|i| peek(&cpu, at + RES + (i as u32) * 4))
    }

    let jp = run_probe("isleadbyte_jp", Win32Locale::JaJp);
    assert_eq!(&jp[0..4], &[0, 0, 0, 1]);
    assert_ne!(jp[4], 0);
    assert_eq!(jp[5], 0);
    assert_ne!(jp[6], 0);
    // 0x00, 'A', 0x80, 0x81, 0x9F, 0xA0, 0xDF, 0xE0, 0xFC, 0xFD, 0xFF, -1, -127, 0x181
    assert_eq!(
        &jp[7..21],
        &[0, 0, 0, 0x8000, 0x8000, 0, 0, 0x8000, 0x8000, 0, 0, 0, 0x8000, 0x8000]
    );
    assert_eq!(&jp[21..27], &[0x8000, 0, 0, 0x8000, 0, 2]);
    assert_ne!(jp[27], 0);
    assert_eq!(&jp[28..31], &[0, 0, 2]);
    assert_eq!(&jp[31..34], &[0, 0, 2]);
    assert_eq!(&jp[34..37], &[1, 0, 0]);
    assert_ne!(jp[37], 0);
    assert_eq!(&jp[38..42], &[0, 0, 0, 0x8000]);

    let us = run_probe("isleadbyte_us", Win32Locale::EnUs);
    assert_ne!(us[6], 0);
    assert_eq!(&us[7..21], &[0; 14]);
    assert_eq!(&us[21..27], &[0, 0, 0, 0, 0, 1]);
    assert_eq!(&us[28..31], &[0, 0, 1]);
    assert_eq!(&us[31..34], &[0, 0, 1]);
    assert_eq!(&us[34..37], &[1, 0, 0]);
    assert_ne!(us[37], 0);
    assert_eq!(&us[38..42], &[0, 0, 0, 0]);
}

/// WINNLSEnableIME and WINNLSGetEnableStatus under `locale`: the statuses
/// and what the calls gave, before and after the thread has a window, and
/// the last error at the end. Brandish 4 turns the input method off with
/// them.
fn input_method(test: &str, locale: Win32Locale) -> Vec<u32> {
    use Arg::*;
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, 0x600, b"STATIC\0");
    let window = [
        I(0),
        At(0x600),
        At(0x600),
        I(0x10CF_0000), // WS_OVERLAPPEDWINDOW | WS_VISIBLE
        I(0),
        I(0),
        I(100),
        I(100),
        I(0),
        I(0),
        I(0),
        I(0),
    ];
    let calls = [
        call("SetLastError", &[I(77)]),
        call("WINNLSGetEnableStatus", &[I(0)]),
        call("WINNLSEnableIME", &[I(0), I(1)]),
        call("CreateWindowExA", &window),
        call("SetLastError", &[I(77)]),
        call("WINNLSGetEnableStatus", &[Res(3)]),
        call("WINNLSEnableIME", &[Res(3), I(0)]),
        call("WINNLSGetEnableStatus", &[I(0)]),
        call("WINNLSEnableIME", &[I(0), I(0)]),
        call("WINNLSEnableIME", &[I(0), I(5)]),
        call("WINNLSGetEnableStatus", &[I(0)]),
        call("GetLastError", &[]),
        call("GetSystemMetrics", &[I(42)]), // SM_DBCSENABLED
    ];
    let (cpu, at) = run(test, locale, &data, &calls);
    let r = results(&cpu, at, calls.len());
    [&r[1..3], &r[5..]].concat()
}

/// The results are the ones fixtures/probe-winnls shows on the Japanese
/// and the English Windows 98 SE.
#[test]
fn the_input_methods_flag_is_a_double_byte_windows_own() {
    let japanese = input_method("ime_ja", Win32Locale::JaJp);
    assert_eq!(japanese, [0, 0, 1, 1, 0, 0, 0, 1, 77, 1]);
    let english = input_method("ime_en", Win32Locale::EnUs);
    assert_eq!(english, [0, 0, 0, 0, 0, 0, 0, 0, 120, 0]);
}
