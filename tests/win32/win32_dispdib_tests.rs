//! DISPDIB.DLL's full-screen window on the built-in Windows, as a Win32
//! program uses it through `dispdib.h`'s macros: LoadModule finds
//! DISPDIB.DLL and gives an instance handle over 31, CreateWindowExA
//! makes a "DisplayDibWindow", the pictures' format goes in WM_COPYDATA
//! with DDM_SETFMT, DDM_BEGIN puts the VGA in the format's mode, a
//! picture goes in WM_COPYDATA with DDM_DRAW, and DDM_END gives the
//! screen back. Monster Truck Madness plays its films and races this
//! way, writing 320x400 pictures to video memory itself.
//!
//! The program is a PE file made with rust-dos-pe's builder, its code
//! assembled with iced. It reads the VGA's registers and planes through
//! the ports, as the game does, and ends with its checks as the bits of
//! its exit code.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const WM_COPYDATA: i32 = 0x4A;
const DDM_SETFMT: i32 = 0x400;
const DDM_DRAW: i32 = 0x401;
const DDM_BEGIN: i32 = 0x403;
const DDM_END: i32 = 0x404;
/// DISPLAYDIB_ results.
const NOTACTIVE: i32 = 6;
const BADSIZE: i32 = 7;

// The data's layout.

const DLL: u32 = 0x00;
const CLASS: u32 = 0x10;
/// LoadModule's LOADPARMS32: no environment, no arguments, no show.
const PARAMS: u32 = 0x30;
const WINDOW: u32 = 0x40;
/// A COPYDATASTRUCT: what, its size, where.
const COPY: u32 = 0x50;
/// A BITMAPINFO: its header, then 256 colors.
const FORMAT: u32 = 0x100;
const HEADER: u32 = 40;
/// A 320x400 picture.
const PICTURE: u32 = 0x600;
const PICTURE_SIZE: u32 = 320 * 400;

const KERNEL32: &[&str] = &["ExitProcess", "LoadModule"];
const USER32: &[&str] = &["CreateWindowExA", "SendMessageA", "DestroyWindow"];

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

/// The data: the names, and a 320x400 format whose color 1 is pure red
/// and color 2 pure blue. The picture is 0 but for its top row, which
/// is the rows' last (bottom-up): pixel x is 1 + x % 2.
fn data(height: i32) -> Vec<u8> {
    let mut data = vec![0u8; (PICTURE + PICTURE_SIZE) as usize];
    data[DLL as usize..][..11].copy_from_slice(b"DISPDIB.DLL");
    data[CLASS as usize..][..16].copy_from_slice(b"DisplayDibWindow");
    let f = FORMAT as usize;
    data[f..f + 4].copy_from_slice(&HEADER.to_le_bytes());
    data[f + 4..f + 8].copy_from_slice(&320i32.to_le_bytes());
    data[f + 8..f + 12].copy_from_slice(&height.to_le_bytes());
    data[f + 12..f + 14].copy_from_slice(&1u16.to_le_bytes());
    data[f + 14..f + 16].copy_from_slice(&8u16.to_le_bytes());
    // RGBQUADs: blue, green, red.
    let colors = f + HEADER as usize;
    data[colors + 4 + 2] = 0xFF;
    data[colors + 8] = 0xFF;
    let top = (PICTURE + 320 * 399) as usize;
    for x in 0..320 {
        data[top + x] = 1 + (x % 2) as u8;
    }
    data
}

/// The program: the data for `height`, and the code `f` makes, which
/// sets bits of EBX for its checks. It ends with 0 when EBX has the bits
/// of `all`, else with the number of the first check that failed (the
/// lowest bit missing, from 1).
fn program(height: i32, all: i32, f: impl FnOnce(&mut CodeAssembler, &Layout)) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = [KERNEL32, USER32]
        .iter()
        .map(|names| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = ["KERNEL32.DLL", "USER32.DLL"]
        .into_iter()
        .zip(&lists)
        .map(|(dll, list)| (dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data_rva = b.section(".data", &data(height), flags);
    let layout = Layout {
        data: BASE + data_rva,
        names: [KERNEL32, USER32].concat(),
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.xor(ebx, ebx).unwrap();
    f(&mut a, &layout);
    let mut done = a.create_label();
    a.mov(eax, ebx).unwrap();
    a.xor(eax, all).unwrap();
    a.je(done).unwrap();
    a.bsf(eax, eax).unwrap();
    a.inc(eax).unwrap();
    a.set_label(&mut done).unwrap();
    a.push(eax).unwrap();
    a.call(layout.f("ExitProcess")).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

/// Set `bit` in EBX if EAX is `value`.
fn check(a: &mut CodeAssembler, value: i32, bit: i32) {
    let mut skip = a.create_label();
    a.cmp(eax, value).unwrap();
    a.jne(skip).unwrap();
    a.or(ebx, bit).unwrap();
    a.set_label(&mut skip).unwrap();
    a.nop().unwrap();
}

/// SendMessageA(window, msg, wparam, lparam), its result in EAX.
fn send(a: &mut CodeAssembler, l: &Layout, msg: i32, wparam: i32, lparam: u64) {
    a.push(lparam as i32).unwrap();
    a.push(wparam).unwrap();
    a.push(msg).unwrap();
    a.push(dword_ptr(l.at(WINDOW))).unwrap();
    a.call(l.f("SendMessageA")).unwrap();
}

/// WM_COPYDATA with `what` and the `len` bytes at `at`.
fn copy(a: &mut CodeAssembler, l: &Layout, what: i32, at: u32, len: u32) {
    a.mov(dword_ptr(l.at(COPY)), what).unwrap();
    a.mov(dword_ptr(l.at(COPY + 4)), len as i32).unwrap();
    a.mov(dword_ptr(l.at(COPY + 8)), l.at(at) as i32).unwrap();
    send(a, l, WM_COPYDATA, 0, l.at(COPY));
}

/// LoadModule, then the window: bits 1 and 2.
fn open(a: &mut CodeAssembler, l: &Layout) {
    a.push(l.at(PARAMS) as i32).unwrap();
    a.push(l.at(DLL) as i32).unwrap();
    a.call(l.f("LoadModule")).unwrap();
    let mut low = a.create_label();
    a.cmp(eax, 32).unwrap();
    a.jb(low).unwrap();
    a.or(ebx, 1).unwrap();
    a.set_label(&mut low).unwrap();
    a.nop().unwrap();
    // CreateWindowExA(0, class, "", WS_POPUP, 0, 0, 320, 200, 0, 0,
    // instance, 0).
    for v in [0, BASE as i32, 0, 0, 200, 320, 0, 0, 0x8000_0000u32 as i32] {
        a.push(v).unwrap();
    }
    a.push(l.at(DLL + 11) as i32).unwrap();
    a.push(l.at(CLASS) as i32).unwrap();
    a.push(0).unwrap();
    a.call(l.f("CreateWindowExA")).unwrap();
    a.mov(dword_ptr(l.at(WINDOW)), eax).unwrap();
    let mut none = a.create_label();
    a.test(eax, eax).unwrap();
    a.je(none).unwrap();
    a.or(ebx, 2).unwrap();
    a.set_label(&mut none).unwrap();
    a.nop().unwrap();
}

/// The VGA's register `index` behind the index port `port` in AL.
fn read_register(a: &mut CodeAssembler, port: i32, index: i32) {
    a.mov(dx, port).unwrap();
    a.mov(al, index).unwrap();
    a.out(dx, al).unwrap();
    a.inc(dx).unwrap();
    a.in_(al, dx).unwrap();
    a.movzx(eax, al).unwrap();
}

fn run(test: &str, exe: Vec<u8>) -> u8 {
    let base = PathBuf::from("target/test_win32_dispdib").join(test);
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
            crate::assert_ended_by_itself(&cpu);
            return cpu.errorlevel;
        }
    }
    panic!("{test}: T.EXE didn't end");
}

/// The format and DDM_BEGIN put the VGA in 320x400 with four planes,
/// the format's colors in the DAC; DDM_DRAW's picture is in the planes,
/// its top row first; DDM_END and the window's end give the screen back.
#[test]
fn dispdib_shows_a_320x400_picture_in_the_vgas_planes() {
    let exe = program(400, 0xFFF, |a, l| {
        open(a, l);
        // DDM_DRAW before DDM_BEGIN: DISPLAYDIB_NOTACTIVE.
        copy(a, l, DDM_DRAW, PICTURE, PICTURE_SIZE);
        check(a, NOTACTIVE, 4);
        copy(a, l, DDM_SETFMT, FORMAT, HEADER + 1024);
        check(a, 0, 8);
        send(a, l, DDM_BEGIN, 0, 0);
        check(a, 0, 0x10);
        copy(a, l, DDM_DRAW, PICTURE, PICTURE_SIZE);
        check(a, 0, 0x20);
        // Chain 4 off (memory mode 06h), one scan line a row (09h's low
        // bits 0).
        read_register(a, 0x3C4, 4);
        check(a, 0x06, 0x40);
        read_register(a, 0x3D4, 9);
        a.and(eax, 0x1F).unwrap();
        check(a, 0, 0x80);
        // Plane 1 (read map select) holds pixels 1, 5, 9...: color 2.
        a.mov(dx, 0x3CE).unwrap();
        a.mov(ax, 0x0104).unwrap();
        a.out(dx, ax).unwrap();
        a.movzx(eax, byte_ptr(0xA0000u64)).unwrap();
        check(a, 2, 0x100);
        // Color 1 in the DAC: red at its 6 bits' top.
        a.mov(dx, 0x3C7).unwrap();
        a.mov(al, 1).unwrap();
        a.out(dx, al).unwrap();
        a.mov(dx, 0x3C9).unwrap();
        a.in_(al, dx).unwrap();
        a.movzx(eax, al).unwrap();
        check(a, 0x3F, 0x200);
        send(a, l, DDM_END, 0, 0);
        check(a, 0, 0x400);
        // The desktop's mode or text again: chain 4 isn't off any more.
        read_register(a, 0x3C4, 4);
        let mut same = a.create_label();
        a.cmp(eax, 0x06).unwrap();
        a.je(same).unwrap();
        a.or(ebx, 0x800).unwrap();
        a.set_label(&mut same).unwrap();
        a.nop().unwrap();
        a.push(dword_ptr(l.at(WINDOW))).unwrap();
        a.call(l.f("DestroyWindow")).unwrap();
    });
    let code = run("planes", exe);
    assert_eq!(code, 0, "check {code} failed");
}

/// A format DISPDIB has no mode for: DISPLAYDIB_BADSIZE, and DDM_BEGIN
/// then has no format to show.
#[test]
fn dispdib_refuses_a_size_it_has_no_mode_for() {
    let exe = program(480, 0x0F, |a, l| {
        open(a, l);
        copy(a, l, DDM_SETFMT, FORMAT, HEADER + 1024);
        check(a, BADSIZE, 4);
        send(a, l, DDM_BEGIN, 0, 0);
        let mut zero = a.create_label();
        a.test(eax, eax).unwrap();
        a.je(zero).unwrap();
        a.or(ebx, 8).unwrap();
        a.set_label(&mut zero).unwrap();
        a.nop().unwrap();
    });
    let code = run("bad_size", exe);
    assert_eq!(code, 0, "check {code} failed");
}
