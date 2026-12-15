//! DrawDibDraw source-rectangle tests: `ySrc` is measured from the top of
//! the source DIB (unlike StretchDIBits, which measures from the bottom).
//! Matches Windows 98 SE (`fixtures/probe-drawdib-ysrc`).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const HDD: u32 = 0x00;
const DC: u32 = 0x04;
const SCR: u32 = 0x08;
const BMP: u32 = 0x0C;
const OLD: u32 = 0x10;
const BI24: u32 = 0x40;
const BITS24: u32 = 0x80;
const BI8: u32 = 0x400;
const BITS8: u32 = 0x900;
const DATA_SIZE: u32 = 0xB00;

const KERNEL32: &[&str] = &["ExitProcess"];
const USER32: &[&str] = &["GetDC", "ReleaseDC"];
const GDI32: &[&str] = &[
    "CreateCompatibleDC",
    "CreateCompatibleBitmap",
    "SelectObject",
    "DeleteObject",
    "DeleteDC",
    "GetPixel",
];
const MSVFW32: &[&str] = &["DrawDibOpen", "DrawDibDraw", "DrawDibClose"];

struct Layout {
    data: u32,
    names: Vec<&'static str>,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

    fn f(&self, name: &str) -> AsmMemoryOperand {
        let i = self.names.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

/// Build a 16x16 bottom-up 24-bit DIB (top 8 rows red, bottom 8 rows blue)
/// and a 16x16 bottom-up 8-bit palettized DIB (index 1 red, index 2 blue).
fn data() -> Vec<u8> {
    let mut data = vec![0u8; DATA_SIZE as usize];
    let h24 = BI24 as usize;
    data[h24..h24 + 4].copy_from_slice(&40u32.to_le_bytes());
    data[h24 + 4..h24 + 8].copy_from_slice(&16i32.to_le_bytes());
    data[h24 + 8..h24 + 12].copy_from_slice(&16i32.to_le_bytes());
    data[h24 + 12..h24 + 14].copy_from_slice(&1u16.to_le_bytes());
    data[h24 + 14..h24 + 16].copy_from_slice(&24u16.to_le_bytes());
    for y in 0..16 {
        for x in 0..16 {
            let off = BITS24 as usize + (y * 16 + x) * 3;
            if y < 8 {
                // Bottom visually -> blue (BGR = 255, 0, 0).
                data[off] = 0xFF;
            } else {
                // Top visually -> red (BGR = 0, 0, 255).
                data[off + 2] = 0xFF;
            }
        }
    }

    let h8 = BI8 as usize;
    data[h8..h8 + 4].copy_from_slice(&40u32.to_le_bytes());
    data[h8 + 4..h8 + 8].copy_from_slice(&16i32.to_le_bytes());
    data[h8 + 8..h8 + 12].copy_from_slice(&16i32.to_le_bytes());
    data[h8 + 12..h8 + 14].copy_from_slice(&1u16.to_le_bytes());
    data[h8 + 14..h8 + 16].copy_from_slice(&8u16.to_le_bytes());
    data[h8 + 32..h8 + 36].copy_from_slice(&256u32.to_le_bytes());
    let pal = h8 + 40;
    // Index 1: red (RGBQUAD: B, G, R, 0).
    data[pal + 4 + 2] = 0xFF;
    // Index 2: blue.
    data[pal + 8] = 0xFF;
    for y in 0..16 {
        let idx = if y < 8 { 2u8 } else { 1u8 };
        let row = BITS8 as usize + y * 16;
        data[row..row + 16].fill(idx);
    }
    data
}

fn check_rgb(a: &mut CodeAssembler, expected: i32, bit: i32) {
    let mut skip = a.create_label();
    a.cmp(eax, expected).unwrap();
    a.jne(skip).unwrap();
    a.or(ebx, bit).unwrap();
    a.set_label(&mut skip).unwrap();
    a.nop().unwrap();
}

#[allow(clippy::too_many_arguments)]
fn draw_dib(
    a: &mut CodeAssembler,
    l: &Layout,
    bi: u32,
    bits: u32,
    yd: i32,
    dyd: i32,
    ys: i32,
    dys: i32,
) {
    a.push(0).unwrap(); // flags
    a.push(dys).unwrap();
    a.push(16).unwrap(); // dxs
    a.push(ys).unwrap();
    a.push(0).unwrap(); // xs
    a.push(l.at(bits) as i32).unwrap();
    a.push(l.at(bi) as i32).unwrap();
    a.push(dyd).unwrap();
    a.push(16).unwrap(); // dxd
    a.push(yd).unwrap();
    a.push(0).unwrap(); // xd
    a.push(dword_ptr(l.at(DC))).unwrap();
    a.push(dword_ptr(l.at(HDD))).unwrap();
    a.call(l.f("DrawDibDraw")).unwrap();
}

fn get_pixel(a: &mut CodeAssembler, l: &Layout, x: i32, y: i32) {
    a.push(y).unwrap();
    a.push(x).unwrap();
    a.push(dword_ptr(l.at(DC))).unwrap();
    a.call(l.f("GetPixel")).unwrap();
}

fn run(test: &str, exe: Vec<u8>) -> u8 {
    let base = PathBuf::from("target/test_win32_drawdib").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), exe).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..1000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return cpu.errorlevel;
        }
    }
    panic!("DrawDib test did not finish");
}

#[test]
fn drawdib_draw_uses_top_down_ysrc_for_bottom_up_dibs() {
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = [KERNEL32, USER32, GDI32, MSVFW32]
        .iter()
        .map(|names| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = ["KERNEL32.DLL", "USER32.DLL", "GDI32.DLL", "MSVFW32.DLL"]
        .into_iter()
        .zip(&lists)
        .map(|(dll, list)| (dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data_rva = b.section(".data", &data(), flags);
    let l = Layout {
        data: BASE + data_rva,
        names: [KERNEL32, USER32, GDI32, MSVFW32].concat(),
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.xor(ebx, ebx).unwrap();

    // Set up a 32x32 compatible bitmap DC.
    a.push(0).unwrap();
    a.call(l.f("GetDC")).unwrap();
    a.mov(dword_ptr(l.at(SCR)), eax).unwrap();
    a.push(eax).unwrap();
    a.call(l.f("CreateCompatibleDC")).unwrap();
    a.mov(dword_ptr(l.at(DC)), eax).unwrap();
    a.push(32).unwrap();
    a.push(32).unwrap();
    a.push(dword_ptr(l.at(SCR))).unwrap();
    a.call(l.f("CreateCompatibleBitmap")).unwrap();
    a.mov(dword_ptr(l.at(BMP)), eax).unwrap();
    a.push(eax).unwrap();
    a.push(dword_ptr(l.at(DC))).unwrap();
    a.call(l.f("SelectObject")).unwrap();
    a.mov(dword_ptr(l.at(OLD)), eax).unwrap();

    a.call(l.f("DrawDibOpen")).unwrap();
    a.mov(dword_ptr(l.at(HDD)), eax).unwrap();

    // COLORREF: 0x00BBGGRR -> red is 0x000000FF, blue is 0x00FF0000.
    // On a 16-bit desktop RGB565 round-trip keeps pure red (0xF8/0xFF) and
    // pure blue distinct; mask out low 3 bits per channel when checking, or
    // check top byte vs low byte (red has R >= 0xF0 and B == 0; blue has
    // B >= 0xF0 and R == 0).
    let mask_and_check = |a: &mut CodeAssembler, expected: i32, bit: i32| {
        a.and(eax, 0x00F0_F0F0u32 as i32).unwrap();
        check_rgb(a, expected, bit);
    };
    let red = 0x0000_00F0i32;
    let blue = 0x00F0_0000i32;

    // 1. 24-bit bottom-up: ySrc=0, dySrc=8 -> top half (red).
    draw_dib(&mut a, &l, BI24, BITS24, 0, 8, 0, 8);
    get_pixel(&mut a, &l, 4, 4);
    mask_and_check(&mut a, red, 1);

    // 2. 24-bit bottom-up: ySrc=8, dySrc=8 -> bottom half (blue).
    draw_dib(&mut a, &l, BI24, BITS24, 0, 8, 8, 8);
    get_pixel(&mut a, &l, 4, 4);
    mask_and_check(&mut a, blue, 2);

    // 3 & 4. 24-bit bottom-up: ySrc=4, dySrc=8 -> top 4 rows red, bottom 4 rows blue.
    draw_dib(&mut a, &l, BI24, BITS24, 0, 8, 4, 8);
    get_pixel(&mut a, &l, 4, 1);
    mask_and_check(&mut a, red, 4);
    get_pixel(&mut a, &l, 4, 6);
    mask_and_check(&mut a, blue, 8);

    // 5. 8-bit bottom-up: ySrc=0, dySrc=8 -> top half (red).
    draw_dib(&mut a, &l, BI8, BITS8, 0, 8, 0, 8);
    get_pixel(&mut a, &l, 4, 4);
    mask_and_check(&mut a, red, 16);

    // 6. 8-bit bottom-up: ySrc=8, dySrc=8 -> bottom half (blue).
    draw_dib(&mut a, &l, BI8, BITS8, 0, 8, 8, 8);
    get_pixel(&mut a, &l, 4, 4);
    mask_and_check(&mut a, blue, 32);

    a.push(dword_ptr(l.at(HDD))).unwrap();
    a.call(l.f("DrawDibClose")).unwrap();
    a.push(dword_ptr(l.at(OLD))).unwrap();
    a.push(dword_ptr(l.at(DC))).unwrap();
    a.call(l.f("SelectObject")).unwrap();
    a.push(dword_ptr(l.at(BMP))).unwrap();
    a.call(l.f("DeleteObject")).unwrap();
    a.push(dword_ptr(l.at(DC))).unwrap();
    a.call(l.f("DeleteDC")).unwrap();
    a.push(dword_ptr(l.at(SCR))).unwrap();
    a.push(0).unwrap();
    a.call(l.f("ReleaseDC")).unwrap();

    let all = 63i32;
    let mut done = a.create_label();
    a.mov(eax, ebx).unwrap();
    a.xor(eax, all).unwrap();
    a.je(done).unwrap();
    a.bsf(eax, eax).unwrap();
    a.inc(eax).unwrap();
    a.set_label(&mut done).unwrap();
    a.push(eax).unwrap();
    a.call(l.f("ExitProcess")).unwrap();

    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    let exit = run("ysrc_top_down", b.build());
    assert_eq!(exit, 0, "failed check #{exit}");
}
