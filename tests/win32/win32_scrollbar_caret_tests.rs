//! The caret of a scroll bar control that has the focus: it moves with the
//! thumb each time the bar is drawn again at once, and stays where a
//! change without a redraw leaves it, as on Windows 98 SE
//! (fixtures/probe-scrollbar-caret). Resizing the control moves it too,
//! and GetCaretPos gives its last place once the focus is gone. It stayed
//! at its first place, and left a black box there (Space Empires II,
//! #5000). SetScrollInfo with SIF_DISABLENOSCROLL and a page as large as
//! the range disables the control, which loses the focus, and a larger
//! range enables it. The program is a PE file made with rust-dos-pe's
//! builder, its code assembled with iced. It has a bit for each check that
//! passes, more than an errorlevel holds, so it runs twice: its exit code
//! is the low 8 bits, then the rest.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const KERNEL32: &[&str] = &["ExitProcess"];
const USER32: &[&str] = &[
    "CreateWindowExA",
    "SetFocus",
    "SetScrollRange",
    "SetScrollPos",
    "GetCaretPos",
    "HideCaret",
    "MoveWindow",
    "GetDC",
    "SetScrollInfo",
    "GetFocus",
    "IsWindowEnabled",
    "GetScrollPos",
    "GetMessageA",
    "DispatchMessageA",
];
const GDI32: &[&str] = &["GetPixel"];

const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const SBS_VERT: u32 = 1;
const SB_CTL: u32 = 2;

/// The data: the class's name, the caret's place, and a SCROLLINFO.
const NAME: u32 = 0x00;
const POINT: u32 = 0x10;
const INFO: u32 = 0x20;

/// The bits of the checks: the caret starts two pixels inside the
/// thumb; it inverts every second pixel; it moves with the thumb; it stays
/// where a change without a redraw leaves it; once it is hidden, the
/// shaft is clean where the thumb was first; it moves as the control gets
/// shorter; its place is still told without the focus; a page as large as
/// the range takes the focus and the caret to the bar's start; a larger
/// range enables the control; and a small one cuts the position.
const PLACED: u32 = 1;
const GREY: u32 = 2;
const MOVED: u32 = 4;
const KEPT: u32 = 8;
const CLEAN: u32 = 16;
const RESIZED: u32 = 32;
const TOLD: u32 = 64;
const DISABLED: u32 = 128;
const PLACED_FIRST: u32 = 256;
const ENABLED: u32 = 512;
const CUT: u32 = 1024;
const ALL: u32 =
    PLACED | GREY | MOVED | KEPT | CLEAN | RESIZED | TOLD | DISABLED | PLACED_FIRST | ENABLED | CUT;

/// The program: a vertical control of 16 by 200 pixels at the desktop's
/// corner, with its thumb at 16 for the position 0 and at 92 for 50. It
/// exits with the bits from `shift` up.
fn program(shift: u32) -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[NAME as usize..][..10].copy_from_slice(b"SCROLLBAR\0");
    // SIF_PAGE and SIF_DISABLENOSCROLL, with a page of 200.
    for (i, v) in [28, 0x0A, 0, 0, 200].into_iter().enumerate() {
        data[INFO as usize + 4 * i..][..4].copy_from_slice(&u32::to_le_bytes(v));
    }
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &list(KERNEL32)),
            ("USER32.DLL", &list(USER32)),
            ("GDI32.DLL", &list(GDI32)),
        ])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let names = [KERNEL32, USER32, GDI32].concat();
    let import = |name: &str| dword_ptr(iat[names.iter().position(|n| *n == name).unwrap()] as u64);
    let var = |o: u32| dword_ptr((at + o) as u64);
    // Call `name` with `first`, a register, before `args`.
    let call = |a: &mut CodeAssembler, name: &str, first: AsmRegister32, args: &[u32]| {
        for &v in args.iter().rev() {
            a.push(v as i32)?;
        }
        a.push(first)?;
        a.call(import(name))
    };
    // Set `bit` where the caret is at (2, `y`).
    let caret_at = |a: &mut CodeAssembler, y: i32, bit: u32| -> Result<(), IcedError> {
        let mut no = a.create_label();
        a.push((at + POINT) as i32)?;
        a.call(import("GetCaretPos"))?;
        a.cmp(var(POINT), 2)?;
        a.jne(no)?;
        a.cmp(var(POINT + 4), y)?;
        a.jne(no)?;
        a.or(ebx, bit as i32)?;
        a.set_label(&mut no)
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut body = || -> Result<(), IcedError> {
        a.xor(ebx, ebx)?;
        let style = WS_POPUP | WS_VISIBLE | SBS_VERT;
        for v in [0, 0, 0, 0, 200, 16, 0, 0, style, 0, at + NAME, 0] {
            a.push(v as i32)?;
        }
        a.call(import("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        call(&mut a, "GetDC", esi, &[])?;
        a.mov(edi, eax)?;
        call(&mut a, "SetScrollRange", esi, &[SB_CTL, 0, 100, 1])?;
        call(&mut a, "SetFocus", esi, &[])?;
        caret_at(&mut a, 18, PLACED)?;
        // The caret shows at once: two pixels of the thumb, one under the
        // other, differ.
        call(&mut a, "GetPixel", edi, &[4, 24])?;
        a.mov(ebp, eax)?;
        call(&mut a, "GetPixel", edi, &[4, 25])?;
        let mut same = a.create_label();
        a.cmp(eax, ebp)?;
        a.je(same)?;
        a.or(ebx, GREY as i32)?;
        a.set_label(&mut same)?;
        call(&mut a, "SetScrollPos", esi, &[SB_CTL, 50, 1])?;
        caret_at(&mut a, 94, MOVED)?;
        call(&mut a, "SetScrollPos", esi, &[SB_CTL, 80, 0])?;
        caret_at(&mut a, 94, KEPT)?;
        // Two pixels of the shaft at places of one colour in its pattern.
        call(&mut a, "HideCaret", esi, &[])?;
        call(&mut a, "GetPixel", edi, &[4, 24])?;
        a.mov(ebp, eax)?;
        call(&mut a, "GetPixel", edi, &[4, 60])?;
        let mut dirty = a.create_label();
        a.cmp(eax, ebp)?;
        a.jne(dirty)?;
        a.or(ebx, CLEAN as i32)?;
        a.set_label(&mut dirty)?;
        call(&mut a, "SetScrollPos", esi, &[SB_CTL, 40, 1])?;
        call(&mut a, "MoveWindow", esi, &[0, 0, 16, 150, 1])?;
        caret_at(&mut a, 59, RESIZED)?;
        a.push(0)?;
        a.call(import("SetFocus"))?;
        caret_at(&mut a, 59, TOLD)?;
        call(&mut a, "SetFocus", esi, &[])?;
        call(&mut a, "SetScrollInfo", esi, &[SB_CTL, at + INFO, 1])?;
        caret_at(&mut a, 18, PLACED_FIRST)?;
        a.call(import("GetFocus"))?;
        let mut focused = a.create_label();
        a.cmp(eax, esi)?;
        a.je(focused)?;
        a.or(ebx, DISABLED as i32)?;
        a.set_label(&mut focused)?;
        call(&mut a, "SetScrollRange", esi, &[SB_CTL, 0, 1000, 1])?;
        call(&mut a, "IsWindowEnabled", esi, &[])?;
        let mut off = a.create_label();
        a.test(eax, eax)?;
        a.je(off)?;
        a.or(ebx, ENABLED as i32)?;
        a.set_label(&mut off)?;
        call(&mut a, "SetScrollPos", esi, &[SB_CTL, 90, 1])?;
        call(&mut a, "SetScrollRange", esi, &[SB_CTL, 0, 0, 1])?;
        call(&mut a, "GetScrollPos", esi, &[SB_CTL])?;
        let mut past = a.create_label();
        a.test(eax, eax)?;
        a.jne(past)?;
        a.or(ebx, CUT as i32)?;
        a.set_label(&mut past)?;
        a.shr(ebx, shift)?;
        a.push(ebx)?;
        a.call(import("ExitProcess"))
    };
    body().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

/// The same control with the focus, in a loop with GetMessage and
/// DispatchMessage. The exit code's bits: the caret shows at first (1), is
/// gone after its first timer message (2), and back after the next (4).
fn blinking_program() -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[NAME as usize..][..10].copy_from_slice(b"SCROLLBAR\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &list(KERNEL32)),
            ("USER32.DLL", &list(USER32)),
            ("GDI32.DLL", &list(GDI32)),
        ])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let names = [KERNEL32, USER32, GDI32].concat();
    let import = |name: &str| dword_ptr(iat[names.iter().position(|n| *n == name).unwrap()] as u64);
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut body = || -> Result<(), IcedError> {
        a.xor(ebx, ebx)?;
        let style = WS_POPUP | WS_VISIBLE | SBS_VERT;
        for v in [0, 0, 0, 0, 200, 16, 0, 0, style, 0, at + NAME, 0] {
            a.push(v as i32)?;
        }
        a.call(import("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.call(import("GetDC"))?;
        a.mov(edi, eax)?;
        for v in [1, 100, 0, SB_CTL as i32] {
            a.push(v)?;
        }
        a.push(esi)?;
        a.call(import("SetScrollRange"))?;
        a.push(esi)?;
        a.call(import("SetFocus"))?;
        for (bit, shown) in [(1, true), (2, false), (4, true)] {
            if bit > 1 {
                // Messages up to the caret's next blink.
                let mut next = a.create_label();
                a.set_label(&mut next)?;
                for v in [0, 0, 0, at + INFO] {
                    a.push(v as i32)?;
                }
                a.call(import("GetMessageA"))?;
                a.push((at + INFO) as i32)?;
                a.call(import("DispatchMessageA"))?;
                a.cmp(dword_ptr((at + INFO + 4) as u64), 0x118)?;
                a.jne(next)?;
            }
            // The caret inverts every second pixel of the thumb.
            for (y, to) in [(24, ebp), (25, eax)] {
                a.push(y)?;
                a.push(4)?;
                a.push(edi)?;
                a.call(import("GetPixel"))?;
                if to == ebp {
                    a.mov(ebp, eax)?;
                }
            }
            let mut other = a.create_label();
            a.cmp(eax, ebp)?;
            if shown {
                a.je(other)?;
            } else {
                a.jne(other)?;
            }
            a.or(ebx, bit)?;
            a.set_label(&mut other)?;
            a.nop()?;
        }
        a.push(ebx)?;
        a.call(import("ExitProcess"))
    };
    body().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

/// The caret goes and comes back as its timer's messages are dispatched
/// (fixtures/probe-caret-blink). It never blinked (#5099).
#[test]
fn a_caret_blinks_in_a_message_loop() {
    let bits = run_program("caret_blinks", blinking_program());
    assert_eq!(bits, 0b111, "{bits:#05b}");
}

#[test]
fn a_scroll_bars_caret_moves_with_its_thumb() {
    let bits = u32::from(run(0)) | u32::from(run(8)) << 8;
    assert_eq!(bits, ALL, "{bits:#013b}");
}

/// The errorlevel that the program for `shift` ends with.
fn run(shift: u32) -> u8 {
    run_program(&format!("scrollbar_caret{shift}"), program(shift))
}

/// The errorlevel that `program` ends with, run in a folder with `name`.
fn run_program(name: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from(format!("target/test_win32_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return cpu.errorlevel;
        }
    }
    panic!("the program didn't end");
}
