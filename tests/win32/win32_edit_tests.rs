//! The built-in USER32's EDIT control, driven by programs made here with
//! rust-dos-pe's builder, their code assembled with iced, as in
//! win32_comctl32_tests.rs. Each program makes its calls one after
//! another, keeps what each returned in its data, and spins; the test
//! reads the results while the program is still there.
//!
//! The expected values are what Windows 98 SE gives, as a probe program
//! run on it in 86Box showed (see `page_keys_scroll_a_page`). The tests
//! of RICHED32.DLL's rich edit control, which is the edit control with
//! Rich Edit 1.0's messages on top, are here too.

use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

// The data's layout.

/// An EDITSTREAM: dwCookie, dwError, pfnCallback. The program fills it
/// before its first call: the callback's address, and as the cookie the
/// address of a pair of dwords, the address of the text still to give
/// (from STREAM_TEXT on) and how many bytes of it there are, which the
/// test puts and the callback moves on.
const STREAM: u32 = 0x20;
const STREAM_LEFT: u32 = 0x30;
const STREAM_TEXT: u32 = 0x800;
/// The most the callback gives in a call, so that a text takes several.
const STREAM_PART: i32 = 7;

/// The EDITSTREAM of `take_callback`, and after it where the next bytes
/// go: STREAM_TEXT to begin with.
const STREAM_OUT: u32 = 0x320;
const STREAM_TO: u32 = STREAM_OUT + 12;

/// The results of the calls, in order.
const RESULTS: u32 = 0x40;
const MAX_CALLS: u32 = 128;
const DONE: u32 = RESULTS + 4 * MAX_CALLS;
/// Where the strings and structures the tests put start.
const FREE: u32 = 0x400;
const DATA_SIZE: usize = 0x1000;
/// The WM_COMMAND messages `parent_proc` gets: how many, and the wParam
/// of each, up to COMMANDS_KEPT of them.
const COMMANDS: u32 = 0x340;
const COMMANDS_KEPT: u32 = 23;
/// The WNDCLASSA of a window class with `parent_proc`, which the program
/// fills in (its procedure and its name, "P") before its calls.
const PARENT_CLASS: u32 = 0x3A0;
const PARENT_NAME: u32 = 0x3D0;

const IMPORTS: &[(&str, &[&str])] = &[
    (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "SendMessageA",
            "SetWindowTextA",
            "SetFocus",
            "ShowWindow",
            "GetUpdateRect",
            "GetClassInfoExA",
            "DestroyWindow",
            "GetWindowLongA",
            "RegisterClassA",
            "DefWindowProcA",
        ],
    ),
    ("GDI32.DLL", &["GetStockObject"]),
    (
        "KERNEL32.DLL",
        &["LoadLibraryA", "FreeLibrary", "InterlockedExchange"],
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

/// A program making `calls`, with `data` (DATA_SIZE bytes), and where
/// its data is.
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
    let at = BASE + data_rva;
    let import = |name: &str| {
        let index = IMPORTS
            .iter()
            .flat_map(|(_, names)| names.iter())
            .position(|n| *n == name)
            .unwrap_or_else(|| panic!("{name} isn't imported"));
        dword_ptr(iat[index] as u64)
    };
    // The callback comes first in the code, and the program after it.
    let code_rva = b.next_rva();
    let callback_at = BASE + code_rva;
    let mut c = CodeAssembler::new(32).unwrap();
    stream_callback(&mut c);
    let callback = c.assemble(callback_at as u64).unwrap();
    let parent_at = callback_at + callback.len() as u32;
    let mut p = CodeAssembler::new(32).unwrap();
    parent_proc(&mut p, at, import("DefWindowProcA"));
    let parent = p.assemble(parent_at as u64).unwrap();
    let take_at = parent_at + parent.len() as u32;
    let mut c = CodeAssembler::new(32).unwrap();
    take_callback(&mut c);
    let take = c.assemble(take_at as u64).unwrap();
    let main_at = take_at + take.len() as u32;
    let mut a = CodeAssembler::new(32).unwrap();
    a.mov(dword_ptr((at + PARENT_CLASS + 4) as u64), parent_at)
        .unwrap();
    a.mov(dword_ptr((at + PARENT_CLASS + 36) as u64), at + PARENT_NAME)
        .unwrap();
    a.mov(dword_ptr((at + PARENT_NAME) as u64), u32::from(b'P'))
        .unwrap();
    a.mov(dword_ptr((at + STREAM + 8) as u64), callback_at)
        .unwrap();
    a.mov(dword_ptr((at + STREAM_OUT) as u64), at + STREAM_TO)
        .unwrap();
    a.mov(dword_ptr((at + STREAM_OUT + 8) as u64), take_at)
        .unwrap();
    a.mov(dword_ptr((at + STREAM_TO) as u64), at + STREAM_TEXT)
        .unwrap();
    a.mov(dword_ptr((at + STREAM) as u64), at + STREAM_LEFT)
        .unwrap();
    a.mov(dword_ptr((at + STREAM_LEFT) as u64), at + STREAM_TEXT)
        .unwrap();
    for (i, Call(name, args)) in calls.iter().enumerate() {
        for arg in args.iter().rev() {
            match *arg {
                Arg::I(v) => a.push(v as i32).unwrap(),
                Arg::At(o) => a.push((at + o) as i32).unwrap(),
                Arg::Res(r) => a
                    .push(dword_ptr((at + RESULTS + 4 * r as u32) as u64))
                    .unwrap(),
            }
        }
        a.call(import(name)).unwrap();
        a.mov(dword_ptr((at + RESULTS + 4 * i as u32) as u64), eax)
            .unwrap();
    }
    a.mov(dword_ptr((at + DONE) as u64), 1u32).unwrap();
    let mut again = a.create_label();
    a.set_label(&mut again).unwrap();
    a.jmp(again).unwrap();
    let code = [
        callback.clone(),
        parent.clone(),
        take.clone(),
        a.assemble(main_at as u64).unwrap(),
    ]
    .concat();
    assert_eq!(
        b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ
        ),
        code_rva
    );
    b.entry(code_rva + (main_at - callback_at));
    (b.build(), at)
}

/// The EDITSTREAM callback, (cookie, buffer, bytes, read): it copies up
/// to STREAM_PART bytes, and no more than asked for, of the text the
/// cookie's pair points at, moves the pair on, and returns 0.
fn stream_callback(a: &mut CodeAssembler) {
    a.push(esi).unwrap();
    a.push(edi).unwrap();
    a.mov(edx, dword_ptr(esp + 12)).unwrap();
    a.mov(esi, dword_ptr(edx)).unwrap();
    a.mov(ecx, dword_ptr(edx + 4)).unwrap();
    let mut small = a.create_label();
    a.cmp(ecx, STREAM_PART).unwrap();
    a.jbe(small).unwrap();
    a.mov(ecx, STREAM_PART).unwrap();
    a.set_label(&mut small).unwrap();
    let mut fits = a.create_label();
    a.cmp(ecx, dword_ptr(esp + 20)).unwrap();
    a.jbe(fits).unwrap();
    a.mov(ecx, dword_ptr(esp + 20)).unwrap();
    a.set_label(&mut fits).unwrap();
    a.mov(eax, dword_ptr(esp + 24)).unwrap();
    a.mov(dword_ptr(eax), ecx).unwrap();
    a.add(dword_ptr(edx), ecx).unwrap();
    a.sub(dword_ptr(edx + 4), ecx).unwrap();
    a.mov(edi, dword_ptr(esp + 16)).unwrap();
    a.rep().movsb().unwrap();
    a.xor(eax, eax).unwrap();
    a.pop(edi).unwrap();
    a.pop(esi).unwrap();
    a.ret_1(16).unwrap();
}

/// EM_STREAMOUT's callback, (cookie, buffer, bytes, taken): it copies up
/// to STREAM_PART of the bytes to where the cookie points, moves that
/// on, and returns 0.
fn take_callback(a: &mut CodeAssembler) {
    a.push(esi).unwrap();
    a.push(edi).unwrap();
    let mut fits = a.create_label();
    a.mov(ecx, dword_ptr(esp + 20)).unwrap();
    a.cmp(ecx, STREAM_PART).unwrap();
    a.jbe(fits).unwrap();
    a.mov(ecx, STREAM_PART).unwrap();
    a.set_label(&mut fits).unwrap();
    a.mov(eax, dword_ptr(esp + 24)).unwrap();
    a.mov(dword_ptr(eax), ecx).unwrap();
    a.mov(edx, dword_ptr(esp + 12)).unwrap();
    a.mov(edi, dword_ptr(edx)).unwrap();
    a.mov(esi, dword_ptr(esp + 16)).unwrap();
    a.rep().movsb().unwrap();
    a.mov(dword_ptr(edx), edi).unwrap();
    a.xor(eax, eax).unwrap();
    a.pop(edi).unwrap();
    a.pop(esi).unwrap();
    a.ret_1(16).unwrap();
}

/// The window procedure of `PARENT_CLASS`, (hwnd, msg, wParam, lParam):
/// the wParam of each WM_COMMAND goes in the list at COMMANDS, and every
/// message goes on to DefWindowProcA (`def`).
fn parent_proc(a: &mut CodeAssembler, at: u32, def: AsmMemoryOperand) {
    let mut done = a.create_label();
    a.cmp(dword_ptr(esp + 8), 0x0111).unwrap();
    a.jne(done).unwrap();
    a.mov(eax, dword_ptr((at + COMMANDS) as u64)).unwrap();
    a.cmp(eax, COMMANDS_KEPT).unwrap();
    a.jae(done).unwrap();
    a.mov(ecx, dword_ptr(esp + 12)).unwrap();
    a.mov(dword_ptr(eax * 4 + (at + COMMANDS + 4) as i32), ecx)
        .unwrap();
    a.inc(dword_ptr((at + COMMANDS) as u64)).unwrap();
    a.set_label(&mut done).unwrap();
    a.jmp(def).unwrap();
}

/// A machine with the built-in Windows on, as Windows `version`, and
/// `program` loaded from the shell as T.EXE.
fn machine(test: &str, program: Vec<u8>, version: WindowsVersion) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_edit").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = version;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// The program's dword at `lin`, through its page tables.
fn peek(cpu: &Cpu, lin: u32) -> u32 {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .read_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize)
}

/// Run `calls` with `data`: what each call returned, and the data's
/// dwords from FREE on.
fn run(test: &str, data: &[u8], calls: &[Call]) -> (Vec<u32>, Box<Cpu>, u32) {
    run_on(WindowsVersion::default(), test, data, calls)
}

/// `run` as Windows `version`.
fn run_on(
    version: WindowsVersion,
    test: &str,
    data: &[u8],
    calls: &[Call],
) -> (Vec<u32>, Box<Cpu>, u32) {
    let (exe, at) = program(data, calls);
    let mut cpu = machine(test, exe, version);
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, at + DONE) == 1 {
            let r = (0..calls.len() as u32)
                .map(|i| peek(&cpu, at + RESULTS + 4 * i))
                .collect();
            return (r, cpu, at);
        }
    }
    panic!("the program didn't finish, at {:X}", cpu.eip());
}

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_NOHIDESEL: u32 = 0x0100;
const SYSTEM_FIXED_FONT: u32 = 16;
const WM_SETFONT: u32 = 0x0030;
const WM_KEYDOWN: u32 = 0x0100;
const WM_VSCROLL: u32 = 0x0115;
const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const EM_GETRECT: u32 = 0x00B2;
const EM_SCROLL: u32 = 0x00B5;
const EM_LINESCROLL: u32 = 0x00B6;
const EM_SCROLLCARET: u32 = 0x00B7;
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
const SB_PAGEUP: u32 = 2;
const SB_PAGEDOWN: u32 = 3;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;

const S_STATIC: u32 = FREE;
const S_EDIT: u32 = FREE + 0x10;
const RECT: u32 = FREE + 0x20;
const TEXT: u32 = FREE + 0x40;

/// SendMessageA to the edit, the result of call 1.
fn send(msg: u32, wp: u32, lp: u32) -> Call {
    call(
        "SendMessageA",
        &[Arg::Res(1), Arg::I(msg), Arg::I(wp), Arg::I(lp)],
    )
}

/// Where column `col` of line `line` is: each line is 9 bytes with its
/// break.
fn at(line: u32, col: u32) -> u32 {
    line * 9 + col
}

/// The data and the first calls of a program that makes a window with an
/// edit `height` pixels high in it (call 1), in the fixed font, with 100
/// lines "line 00" to "line 99", the focus, and its format rectangle at
/// RECT.
fn edit_program(height: u32) -> (Vec<u8>, Vec<Call>) {
    use Arg::*;
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_STATIC, b"Static\0");
    put(&mut d, S_EDIT, b"Edit\0");
    let text: Vec<String> = (0..100).map(|i| format!("line {i:02}")).collect();
    put(&mut d, TEXT, text.join("\r\n").as_bytes());
    let calls = vec![
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
                I(0),
                I(0),
                I(400),
                I(400),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_EDIT),
                I(0),
                I(WS_CHILD
                    | WS_VISIBLE
                    | WS_BORDER
                    | WS_VSCROLL
                    | ES_MULTILINE
                    | ES_AUTOVSCROLL
                    | ES_NOHIDESEL),
                I(0),
                I(0),
                I(300),
                I(height),
                Res(0),
                I(1),
                I(0),
                I(0),
            ],
        ),
        call("GetStockObject", &[I(SYSTEM_FIXED_FONT)]),
        call("SendMessageA", &[Res(1), I(WM_SETFONT), Res(2), I(0)]),
        call("SetWindowTextA", &[Res(1), At(TEXT)]),
        call("SetFocus", &[Res(1)]),
        call("SendMessageA", &[Res(1), I(EM_GETRECT), I(0), At(RECT)]),
    ];
    (d, calls)
}

/// Put the caret at `caret` and the view at line `first`, whether or not
/// EM_SETSEL scrolls the caret into view (#2237).
fn place(calls: &mut Vec<Call>, first: u32, caret: u32) {
    calls.push(send(EM_SETSEL, caret, caret));
    calls.push(send(EM_LINESCROLL, 0, (-100i32) as u32));
    calls.push(send(EM_LINESCROLL, 0, first));
}

/// The checks a test makes of the first line in view and the caret: what
/// was done, the call that gives the first line, the one that gives the
/// selection, and the line and caret expected.
type Checks = Vec<(&'static str, usize, usize, u32, u32)>;

/// Ask for the first line in view and the selection, and expect `line`
/// and an empty selection at `caret`.
fn check(calls: &mut Vec<Call>, checks: &mut Checks, what: &'static str, line: u32, caret: u32) {
    calls.push(send(EM_GETFIRSTVISIBLELINE, 0, 0));
    calls.push(send(EM_GETSEL, 0, 0));
    checks.push((what, calls.len() - 2, calls.len() - 1, line, caret));
}

/// Run the program `calls` with `d`, check that its edit shows `shown`
/// lines and that the calls returned what `checks` expects, and give
/// what each call returned.
fn run_checks(test: &str, d: &[u8], calls: &[Call], shown: u32, checks: Checks) -> Vec<u32> {
    let (r, cpu, data) = run(test, d, calls);
    assert_ne!(r[1], 0, "the edit is made");
    let top = peek(&cpu, data + RECT + 4);
    let bottom = peek(&cpu, data + RECT + 12);
    assert_eq!((bottom - top) / 15, shown, "the edit shows {shown} lines");
    for (what, first, sel, line, caret) in checks {
        assert_eq!(
            (r[first], r[sel] >> 16, r[sel] & 0xFFFF),
            (line, caret, caret),
            "{what}: the first line in view, and the selection"
        );
    }
    r
}

/// EM_SETSEL leaves the view of an edit with several lines as it is, so a
/// text that is selected as a property sheet opens shows its beginning.
/// A program that writes a log puts the selection at the end and adds a
/// line with EM_REPLACESEL, which scrolls to it. So do EM_SCROLLCARET and
/// typing (fixtures/probe-edit-scroll, on Windows 98 SE).
#[test]
fn em_setsel_leaves_the_view_and_a_log_shows_its_end() {
    const WM_CHAR: u32 = 0x0102;
    const EM_REPLACESEL: u32 = 0x00C2;
    const LINE: u32 = TEXT + 0x400;
    const END: u32 = 100 * 9 - 2;
    let (mut d, mut calls) = edit_program(141);
    d[LINE as usize..LINE as usize + 7].copy_from_slice(b"\r\nnext\0");
    let mut checks = Checks::new();
    for i in 0..3 {
        let end = END + 6 * i;
        calls.push(send(EM_SETSEL, end, end));
        let line = if i == 0 { 0 } else { 91 + i };
        check(&mut calls, &mut checks, "EM_SETSEL", line, end);
        let args = [Arg::Res(1), Arg::I(EM_REPLACESEL), Arg::I(0), Arg::At(LINE)];
        calls.push(call("SendMessageA", &args));
        check(&mut calls, &mut checks, "EM_REPLACESEL", 92 + i, end + 6);
    }
    calls.push(send(EM_SETSEL, 0, 0));
    check(&mut calls, &mut checks, "EM_SETSEL to the start", 94, 0);
    calls.push(send(EM_SCROLLCARET, 0, 0));
    check(&mut calls, &mut checks, "EM_SCROLLCARET", 0, 0);
    calls.push(send(EM_SETSEL, END, END));
    calls.push(send(WM_CHAR, u32::from(b'x'), 1));
    check(&mut calls, &mut checks, "typing", 91, END + 1);
    run_checks("setsel_view", &d, &calls, 9, checks);
}

/// Page Down and Page Up in a multi-line edit, and EM_SCROLL's and
/// WM_VSCROLL's pages. Windows 98 SE scrolls a page of one line less
/// than the edit shows, and puts the caret where a click at its old
/// place in the window would: it keeps its row and column, and one out
/// of view goes to the line next to the view on its side. A probe on
/// Windows 98 SE in 86Box sent these keys and messages to edits of 9,
/// 10 and 1 lines from these starting points; the values below are what
/// it gave for 9 lines. Only the setting up differs: there EM_SETSEL
/// leaves the view as it is (#2237), so the calls here put the view in
/// place after it.
#[test]
fn page_keys_scroll_a_page() {
    // Nine lines of the fixed font, 15 pixels high, the border and 4 pixels.
    let (d, mut calls) = edit_program(141);
    let mut checks = Checks::new();
    let key = |vk: u32| send(WM_KEYDOWN, vk, 1);
    // From the top: a page is 8 lines, and the caret keeps its row.
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down from the top",
        8,
        at(8, 0),
    );
    calls.push(key(VK_NEXT));
    check(&mut calls, &mut checks, "Page Down again", 16, at(16, 0));
    calls.push(key(VK_PRIOR));
    check(&mut calls, &mut checks, "Page Up", 8, at(8, 0));
    // The caret keeps its column too.
    calls.push(send(EM_SETSEL, 0, 0));
    calls.push(send(EM_SCROLLCARET, 0, 0));
    calls.push(send(EM_SETSEL, at(3, 4), at(3, 4)));
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down from row 3",
        8,
        at(11, 4),
    );
    calls.push(key(VK_PRIOR));
    check(&mut calls, &mut checks, "Page Up to row 3", 0, at(3, 4));
    // At the end the view stops with the last line at its bottom, and
    // the caret moves as far as the view did.
    calls.push(send(EM_LINESCROLL, 0, 85));
    calls.push(send(EM_SETSEL, at(86, 0), at(86, 0)));
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down near the end",
        91,
        at(92, 0),
    );
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down at the end",
        91,
        at(92, 0),
    );
    // A caret below the view: the line just below the page's view,
    // which the view then follows by one line.
    calls.push(send(EM_SETSEL, 0, 0));
    calls.push(send(EM_SCROLLCARET, 0, 0));
    calls.push(send(EM_SETSEL, at(30, 3), at(30, 3)));
    calls.push(send(EM_LINESCROLL, 0, (-30i32) as u32));
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down, caret below",
        9,
        at(17, 3),
    );
    // A caret above the view: the line just above it. Line 10 is in
    // view, so the view stays at 9 and then moves to 40.
    calls.push(send(EM_SETSEL, at(10, 3), at(10, 3)));
    calls.push(send(EM_LINESCROLL, 0, 31));
    calls.push(key(VK_PRIOR));
    check(
        &mut calls,
        &mut checks,
        "Page Up, caret above",
        31,
        at(31, 3),
    );
    // EM_SCROLL's page: the lines it moved in the low word, 1 above.
    calls.push(send(EM_SETSEL, 0, 0));
    calls.push(send(EM_SCROLLCARET, 0, 0));
    let scrolls = calls.len();
    calls.push(send(EM_SCROLL, SB_PAGEDOWN, 0));
    calls.push(send(EM_SCROLL, SB_PAGEDOWN, 0));
    calls.push(send(EM_SCROLL, SB_PAGEUP, 0));
    check(&mut calls, &mut checks, "EM_SCROLL pages", 8, 0);
    // Page up from line 3 moves 3 lines.
    calls.push(send(EM_LINESCROLL, 0, (-5i32) as u32));
    let up = calls.len();
    calls.push(send(EM_SCROLL, SB_PAGEUP, 0));
    calls.push(send(EM_SCROLL, SB_PAGEUP, 0));
    check(
        &mut calls,
        &mut checks,
        "EM_SCROLL page up to the top",
        0,
        0,
    );
    calls.push(send(WM_VSCROLL, SB_PAGEDOWN, 0));
    check(&mut calls, &mut checks, "WM_VSCROLL page down", 8, 0);
    calls.push(send(EM_LINESCROLL, 0, 82));
    let end = calls.len();
    calls.push(send(EM_SCROLL, SB_PAGEDOWN, 0));
    calls.push(send(EM_SCROLL, SB_PAGEDOWN, 0));
    check(
        &mut calls,
        &mut checks,
        "EM_SCROLL page down to the end",
        91,
        0,
    );

    let r = run_checks("page_keys", &d, &calls, 9, checks);
    assert_eq!(&r[scrolls..scrolls + 3], &[0x1_0008, 0x1_0008, 0x1_FFF8]);
    // From line 3, after EM_LINESCROLL took 8 - 5.
    assert_eq!(&r[up..up + 2], &[0x1_FFFD, 0]);
    // From line 8 + 82 = 90, one line to go.
    assert_eq!(&r[end..end + 2], &[0x1_0001, 0]);
}

/// An edit that shows one line has pages of no lines: EM_SCROLL's pages
/// move nothing, and Page Down and Page Up move only a caret out of
/// view, to the line next to the view on its side, which the view then
/// follows. The values are what the probe of `page_keys_scroll_a_page`
/// gave on Windows 98 SE for an edit of one line.
#[test]
fn page_keys_in_a_one_line_edit() {
    // One line of the fixed font and the border.
    let (d, mut calls) = edit_program(17);
    let mut checks = Checks::new();
    let key = |vk: u32| send(WM_KEYDOWN, vk, 1);
    // The view at 0 and the caret below it, at line 30.
    for (vk, what) in [
        (VK_NEXT, "Page Down, caret below"),
        (VK_PRIOR, "Page Up, caret below"),
    ] {
        place(&mut calls, 0, at(30, 3));
        calls.push(key(vk));
        check(&mut calls, &mut checks, what, 1, at(1, 3));
    }
    // The view at 40 and the caret above it, at line 10.
    place(&mut calls, 40, at(10, 3));
    calls.push(key(VK_PRIOR));
    check(
        &mut calls,
        &mut checks,
        "Page Up, caret above",
        39,
        at(39, 3),
    );
    // The view at 85 and the caret below it, at line 99.
    place(&mut calls, 85, at(99, 2));
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down near the end",
        86,
        at(86, 2),
    );
    // A caret in view stays where it is, and so does the view.
    place(&mut calls, 3, at(3, 4));
    calls.push(key(VK_NEXT));
    check(
        &mut calls,
        &mut checks,
        "Page Down, caret in view",
        3,
        at(3, 4),
    );
    calls.push(key(VK_PRIOR));
    check(
        &mut calls,
        &mut checks,
        "Page Up, caret in view",
        3,
        at(3, 4),
    );
    // EM_SCROLL's pages move nothing and return 0.
    let scrolls = calls.len();
    calls.push(send(EM_SCROLL, SB_PAGEDOWN, 0));
    calls.push(send(EM_SCROLL, SB_PAGEUP, 0));
    check(&mut calls, &mut checks, "EM_SCROLL pages", 3, at(3, 4));

    let r = run_checks("page_keys_one_line", &d, &calls, 1, checks);
    assert_eq!(&r[scrolls..scrolls + 2], &[0, 0]);
}

const WS_POPUP: u32 = 0x8000_0000;
const ES_READONLY: u32 = 0x0800;
/// Rich Edit's styles with the bits of ES_UPPERCASE and ES_NUMBER.
const ES_NOOLEDRAGDROP: u32 = 0x0008;
const ES_DISABLENOSCROLL: u32 = 0x2000;
const WM_GETTEXT: u32 = 0x000D;
const EM_SETBKGNDCOLOR: u32 = 0x0443;
const EM_STREAMIN: u32 = 0x0449;
const SF_RTF: u32 = 0x0002;

/// RICHED32.DLL's rich edit control: loading the DLL registers the
/// "RICHEDIT" class, EM_SETBKGNDCOLOR gives the color the control had,
/// the window's to begin with, and EM_STREAMIN reads an RTF document
/// through the program's callback, in parts, and shows its text, its
/// case kept although ES_NOOLEDRAGDROP is ES_UPPERCASE's bit. Age of
/// Empires Gold Edition's setup shows its license this way (#1492).
#[test]
fn a_rich_edit_takes_rtf_through_its_callback() {
    use Arg::*;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const OUT: u32 = FREE + 0x100;
    let rtf = br"{\rtf1\ansi{\fonttbl{\f0\fswiss Arial;}}{\colortbl;\red0\green0\blue0;}
\pard\plain\f0\fs20 END-USER LICENSE\par
\b Read\b0  it.}";
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit\0");
    put(&mut d, STREAM_TEXT, rtf);
    put(&mut d, STREAM_LEFT + 4, &(rtf.len() as u32).to_le_bytes());
    let style = WS_POPUP | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_READONLY;
    let style = style | ES_NOOLEDRAGDROP | ES_DISABLENOSCROLL;
    let calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_CLASS),
                I(0),
                I(style),
                I(0),
                I(0),
                I(300),
                I(200),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        send(EM_SETBKGNDCOLOR, 0, 0x00CF_D3DE),
        send(EM_SETBKGNDCOLOR, 1, 0),
        call(
            "SendMessageA",
            &[Res(1), I(EM_STREAMIN), I(SF_RTF), At(STREAM)],
        ),
        call("SendMessageA", &[Res(1), I(WM_GETTEXT), I(0x100), At(OUT)]),
    ];
    let (r, cpu, data) = run("rich_edit_stream", &d, &calls);
    assert_ne!(r[0], 0, "RICHED32.DLL loads");
    assert_ne!(r[1], 0, "the rich edit is made");
    assert_eq!(r[2], 0x00FF_FFFF, "the color it had: the window's");
    assert_eq!(r[3], 0x00CF_D3DE, "the color EM_SETBKGNDCOLOR gave it");
    let text = b"END-USER LICENSE\r\nRead it.";
    assert_eq!(r[4], text.len() as u32, "EM_STREAMIN: the characters read");
    assert_eq!(r[5], text.len() as u32, "WM_GETTEXT: its length");
    let shown: Vec<u8> = (0..text.len() as u32)
        .map(|i| (peek(&cpu, data + OUT + (i & !3)) >> (8 * (i & 3))) as u8)
        .collect();
    assert_eq!(shown, text, "the text");
    assert_eq!(peek(&cpu, data + STREAM + 4), 0, "dwError");
    assert_eq!(peek(&cpu, data + STREAM_LEFT + 4), 0, "all of it was read");
}

/// EM_STREAMOUT gives a rich edit's text to the program's callback, what
/// is left of it again until all is taken, and the selection alone with
/// SFF_SELECTION, as fixtures/probe-rich-edit shows Windows 98 SE doing.
/// Dark Side of the Moon reads a saved game's name with it, and saved
/// nothing without it.
#[test]
fn a_rich_edit_gives_its_text_through_the_callback() {
    use Arg::*;
    const EM_STREAMOUT: u32 = 0x044A;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const S_TEXT: u32 = FREE + 0x20;
    let text = b"END-USER\r\nLICENSE";
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit\0");
    put(&mut d, S_TEXT, text);
    put(&mut d, STREAM_OUT + 4, &99u32.to_le_bytes());
    let window = [
        I(0),
        At(S_CLASS),
        At(S_TEXT),
        I(WS_POPUP | WS_VISIBLE | ES_MULTILINE),
        I(0),
        I(0),
        I(300),
        I(200),
        I(0),
        I(0),
        I(0),
        I(0),
    ];
    let stream = |format| {
        let args = [Res(1), I(EM_STREAMOUT), I(format), At(STREAM_OUT)];
        call("SendMessageA", &args)
    };
    let calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        call("CreateWindowExA", &window),
        stream(1),      // SF_TEXT
        stream(0x8001), // SFF_SELECTION: nothing is selected
        send(EM_SETSEL, 4, 8),
        stream(0x8001),
    ];
    let (r, cpu, data) = run("rich_edit_stream_out", &d, &calls);
    assert_eq!([r[2], r[3], r[5]], [text.len() as u32, 0, 4]);
    let given: Vec<u8> = (0..text.len() as u32 + 4)
        .map(|i| (peek(&cpu, data + STREAM_TEXT + (i & !3)) >> (8 * (i & 3))) as u8)
        .collect();
    assert_eq!(given, [&text[..], b"USER"].concat());
    assert_eq!(peek(&cpu, data + STREAM_OUT + 4), 0, "dwError");
}

/// RICHED20.DLL, Rich Edit 2.0, which Windows 98 has: loading it
/// registers "RichEdit20A" and "RichEdit20W", which GetClassInfoExA then
/// finds with no instance, as Unreal's windowing code asks before it
/// makes its own classes from them (Adventure Pinball: Forgotten
/// Island's setup), and whose window is the same rich edit control.
/// Once its window is gone, FreeLibrary takes the classes out again.
#[test]
fn rich_edit_20_registers_its_class() {
    use Arg::*;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const S_CLASS_W: u32 = FREE + 0x20;
    const INFO: u32 = FREE + 0x80;
    const OUT: u32 = FREE + 0x100;
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED20.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit20A\0");
    put(&mut d, S_CLASS_W, b"RichEdit20W\0");
    put(&mut d, INFO, &48u32.to_le_bytes());
    put(&mut d, TEXT, b"Forgotten Island\0");
    let calls = vec![
        call("GetClassInfoExA", &[I(0), At(S_CLASS), At(INFO)]),
        call("LoadLibraryA", &[At(S_DLL)]),
        call("GetClassInfoExA", &[I(0), At(S_CLASS), At(INFO)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_CLASS),
                At(TEXT),
                I(WS_POPUP | WS_VISIBLE | ES_MULTILINE),
                I(0),
                I(0),
                I(300),
                I(200),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        call("SendMessageA", &[Res(3), I(WM_GETTEXT), I(0x100), At(OUT)]),
        call("GetClassInfoExA", &[I(0), At(S_CLASS_W), At(INFO)]),
        call("DestroyWindow", &[Res(3)]),
        call("FreeLibrary", &[Res(1)]),
        call("GetClassInfoExA", &[I(0), At(S_CLASS), At(INFO)]),
        call("GetClassInfoExA", &[I(0), At(S_CLASS_W), At(INFO)]),
    ];
    let (r, _, _) = run_on(WindowsVersion::Win98Se, "rich_edit_20_class", &d, &calls);
    assert_eq!(r[0], 0, "no RichEdit20A before RICHED20.DLL loads");
    assert_ne!(r[1], 0, "RICHED20.DLL loads");
    assert_ne!(r[2], 0, "GetClassInfoExA finds RichEdit20A");
    assert_ne!(r[3], 0, "the rich edit is made");
    assert_eq!(r[4], 16, "WM_GETTEXT: its window text");
    assert_ne!(r[5], 0, "GetClassInfoExA finds RichEdit20W");
    assert_ne!(r[6], 0, "the rich edit is destroyed");
    assert_ne!(r[7], 0, "RICHED20.DLL is freed");
    assert_eq!(r[8], 0, "no RichEdit20A once it is freed");
    assert_eq!(r[9], 0, "no RichEdit20W once it is freed");
}

/// A rich edit takes the colour for the text EM_STREAMIN takes in from
/// the RTF document, its colour table and `\cf` (the colour `foreground`
/// gives, which the control's drawing sets on its DC): Outpost 2
/// gives its mission briefings and objectives a black background and
/// writes them in green (#3219). EM_SETCHARFORMAT's colour for all the
/// text (SCF_ALL, or SCF_SELECTION with all of it selected), or for an
/// empty control's (SCF_DEFAULT), is the colour too, and CFE_AUTOCOLOR
/// goes back to the window text's.
#[test]
fn a_rich_edit_takes_the_text_colour_given() {
    use Arg::*;
    use rust_dos::win32::user32::controls::edit::foreground;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const S_X: u32 = FREE + 0x20;
    const S_XY: u32 = FREE + 0x30;
    /// CHARFORMATs: red (CFM_COLOR), and the automatic colour.
    const RED: u32 = FREE + 0x40;
    const AUTO: u32 = FREE + 0x80;
    const SCF_SELECTION: u32 = 1;
    const SCF_ALL: u32 = 4;
    const EM_SETCHARFORMAT: u32 = 0x0444;
    const CFM_COLOR: u32 = 0x4000_0000;
    const CFE_AUTOCOLOR: u32 = 0x4000_0000;
    let rtf = br"{\rtf1\ansi{\colortbl;\red0\green0\blue0;\red0\green0\blue255;
\red0\green255\blue255;\red0\green255\blue0;}\pard\plain \f4\fs20 {\f5\cf4 Evacuate a Basic Lab kit.
\par Evacuate the Earthworker.\par }}";
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit\0");
    put(&mut d, S_X, b"x\0");
    put(&mut d, S_XY, b"xy\0");
    for (at, effects, color) in [(RED, 0, 0x0000_00FFu32), (AUTO, CFE_AUTOCOLOR, 0)] {
        put(&mut d, at, &60u32.to_le_bytes());
        put(&mut d, at + 4, &CFM_COLOR.to_le_bytes());
        put(&mut d, at + 8, &effects.to_le_bytes());
        put(&mut d, at + 20, &color.to_le_bytes());
    }
    put(&mut d, STREAM_TEXT, rtf);
    put(&mut d, STREAM_LEFT + 4, &(rtf.len() as u32).to_le_bytes());
    let style = WS_POPUP | WS_VISIBLE | ES_MULTILINE | ES_READONLY;
    let make = || {
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_CLASS),
                I(0),
                I(style),
                I(0),
                I(0),
                I(300),
                I(200),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        )
    };
    let to =
        |n: usize, msg: u32, wp: u32, lp: Arg| call("SendMessageA", &[Res(n), I(msg), I(wp), lp]);
    let calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        // 1: the RTF document.
        make(),
        to(1, EM_SETBKGNDCOLOR, 0, I(0)),
        to(1, EM_STREAMIN, SF_RTF, At(STREAM)),
        // 4: red for all of it, then the automatic colour again.
        make(),
        to(4, EM_SETCHARFORMAT, SCF_ALL, At(RED)),
        to(4, EM_SETCHARFORMAT, SCF_ALL, At(AUTO)),
        // 7: red as the default format of an empty control.
        make(),
        to(7, EM_SETCHARFORMAT, 0, At(RED)),
        // 9: the default format of a control with text, whose first
        // characters of one format get it (fixtures/probe-rich-edit,
        // change.c).
        make(),
        call("SetWindowTextA", &[Res(9), At(S_X)]),
        to(9, EM_SETCHARFORMAT, 0, At(RED)),
        // 12: a selection of part of the text, which takes the colour.
        make(),
        call("SetWindowTextA", &[Res(12), At(S_XY)]),
        to(12, EM_SETSEL, 0, I(1)),
        to(12, EM_SETCHARFORMAT, SCF_SELECTION, At(RED)),
        // 16: a selection of all of it takes the colour, as SCF_ALL
        // does.
        make(),
        call("SetWindowTextA", &[Res(16), At(S_XY)]),
        to(16, EM_SETSEL, 0, I(u32::MAX)),
        to(16, EM_SETCHARFORMAT, SCF_SELECTION, At(RED)),
    ];
    let (r, mut cpu, _) = run("rich_edit_colour", &d, &calls);
    assert_eq!(r[3], 54, "EM_STREAMIN: the characters read");
    // Rich Edit 1.0's answers: the characters formatted, with the last
    // paragraph's CR and LF for all of the text, and for an empty
    // control's new text, else 1 for new text (fixtures/probe-rich-edit).
    for (at, answer) in [(5, 2), (6, 2), (8, 2), (11, 1), (15, 1), (19, 2)] {
        assert_eq!(r[at], answer, "EM_SETCHARFORMAT, call {at}");
    }
    assert_eq!(
        foreground(&mut cpu, r[1]),
        Some(0x0000_FF00),
        "the RTF's green"
    );
    assert_eq!(foreground(&mut cpu, r[4]), None, "CFE_AUTOCOLOR");
    assert_eq!(
        foreground(&mut cpu, r[7]),
        Some(0x0000_00FF),
        "an empty control's default"
    );
    assert_eq!(
        foreground(&mut cpu, r[9]),
        Some(0x0000_00FF),
        "the text's first characters"
    );
    assert_eq!(
        foreground(&mut cpu, r[12]),
        Some(0x0000_00FF),
        "the part selected"
    );
    assert_eq!(
        foreground(&mut cpu, r[16]),
        Some(0x0000_00FF),
        "all of the text selected"
    );
}

/// A rich edit's text keeps the fonts and colours of its parts, and the
/// messages that find and format characters work on them, as
/// fixtures/probe-rich-edit shows on Windows 98 SE. Dark Side of the
/// Moon's dialogue finds the choice under the pointer with EM_CHARFROMPOS,
/// whose point is a POINTL, and gives it another colour with
/// EM_SETCHARFORMAT.
#[test]
fn a_rich_edit_finds_and_formats_the_parts_of_its_text() {
    use Arg::*;
    use rust_dos::win32::user32::controls::edit::foreground;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    /// A CHARFORMAT that makes the text blue, and those the control fills.
    const BLUE: u32 = FREE + 0x20;
    const FIRST: u32 = FREE + 0x60;
    const MIXED: u32 = FREE + 0xA0;
    const CHANGED: u32 = FREE + 0xE0;
    /// POINTLs: of characters 0, 12 and 14, and a point on "Second".
    const P0: u32 = FREE + 0x120;
    const P12: u32 = FREE + 0x128;
    const P14: u32 = FREE + 0x130;
    const POINT: u32 = FREE + 0x138;
    const BELOW: u32 = FREE + 0x140;
    /// A TEXTRANGE and where its text goes.
    const RANGE: u32 = FREE + 0x148;
    const TEXT: u32 = FREE + 0x158;
    const EM_POSFROMCHAR: u32 = 0x00D6;
    const EM_CHARFROMPOS: u32 = 0x00D7;
    const EM_GETCHARFORMAT: u32 = 0x043A;
    const EM_SELECTIONTYPE: u32 = 0x0442;
    const EM_SETCHARFORMAT: u32 = 0x0444;
    const EM_GETTEXTRANGE: u32 = 0x044B;
    const CFM_COLOR: u32 = 0x4000_0000;
    let rtf = br"{\rtf1\ansi\deff0{\fonttbl{\f0\fnil Arial;}{\f1\fnil Courier New;}}
{\colortbl;\red0\green128\blue0;\red200\green0\blue0;}
{\plain\f1\fs60 \cf1 First line}{\par}{\par}{\plain\f1\fs60 \cf2\b Second}}";
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    let words = |d: &mut [u8], at: u32, words: &[u32]| {
        for (i, w) in words.iter().enumerate() {
            put(d, at + 4 * i as u32, &w.to_le_bytes());
        }
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit\0");
    words(&mut d, BLUE, &[60, CFM_COLOR, 0, 0, 0, 0x00C8_0000]);
    for at in [FIRST, MIXED, CHANGED] {
        words(&mut d, at, &[60]);
    }
    // The second line is one row of the control's font high, and the third
    // starts below 40 pixels of the first.
    words(&mut d, POINT, &[1, 70, 1, 1000]);
    put(&mut d, STREAM_TEXT, rtf);
    put(&mut d, STREAM_LEFT + 4, &(rtf.len() as u32).to_le_bytes());
    let style = WS_POPUP | WS_VISIBLE | ES_MULTILINE | ES_READONLY;
    let to = |msg: u32, wp: Arg, lp: Arg| call("SendMessageA", &[Res(1), I(msg), wp, lp]);
    let mut calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_CLASS),
                I(0),
                I(style),
                I(0),
                I(0),
                I(500),
                I(300),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        to(EM_STREAMIN, I(SF_RTF), At(STREAM)),
        // 3: where the lines are, and what is at two points.
        to(EM_POSFROMCHAR, At(P0), I(0)),
        to(EM_POSFROMCHAR, At(P12), I(12)),
        to(EM_POSFROMCHAR, At(P14), I(14)),
        to(EM_CHARFROMPOS, I(0), At(POINT)),
        to(EM_CHARFROMPOS, I(0), At(BELOW)),
        // 8: the first line's format, then that of both.
        to(EM_SETSEL, I(0), I(10)),
        to(EM_GETCHARFORMAT, I(1), At(FIRST)),
        to(EM_SELECTIONTYPE, I(0), I(0)),
        to(EM_SETSEL, I(0), I(20)),
        to(EM_GETCHARFORMAT, I(1), At(MIXED)),
        // 13: the first line in blue.
        to(EM_SETSEL, I(0), I(10)),
        to(EM_SETCHARFORMAT, I(1), At(BLUE)),
        to(EM_GETCHARFORMAT, I(1), At(CHANGED)),
    ];
    words(&mut d, RANGE, &[6, 16]);
    // 16: TEXTRANGE's pointer, then the text.
    calls.push(call("InterlockedExchange", &[At(RANGE + 8), At(TEXT)]));
    calls.push(to(EM_GETTEXTRANGE, I(0), At(RANGE)));
    let (r, mut cpu, data) = run("rich_edit_formats", &d, &calls);
    let peek = |cpu: &rust_dos::cpu::Cpu, at: u32| peek(cpu, data + at);
    assert_eq!(r[2], 20, "EM_STREAMIN: the characters read");
    assert_eq!(peek(&cpu, P0 + 4), 0, "the first line's top");
    let (second, third) = (peek(&cpu, P12 + 4), peek(&cpu, P14 + 4));
    assert!(second >= 40, "the first line has its own font: {second}");
    let empty = third - second;
    assert!(empty < 30, "the empty line has the control's: {empty}");
    assert_eq!(r[6], 14, "the character at the point");
    assert_eq!(r[7], 20, "below the text: its end");
    assert_eq!(r[8], 10, "EM_SETSEL: the selection's end");
    assert_eq!(r[9], 0xF800_003F, "one format");
    let format = |at: u32| [4, 8, 12, 20].map(|field| peek(&cpu, at + field));
    assert_eq!(format(FIRST), [0xF800_003F, 0, 600, 0x0000_8000]);
    assert_eq!(peek(&cpu, FIRST + 26 - 2) >> 16, 0x6F43, "Courier New");
    assert_eq!(r[10], 5, "SEL_TEXT | SEL_MULTICHAR");
    // The breaks have the system font in 12 points, and "Second" is bold.
    assert_eq!(r[12] & 0xE000_0001, 0, "size, colour, face and bold differ");
    assert_eq!(r[14], 10, "EM_SETCHARFORMAT: the selection's end");
    assert_eq!(format(CHANGED), [0xF800_003F, 0, 600, 0x00C8_0000]);
    assert_eq!(foreground(&mut cpu, r[1]), Some(0x00C8_0000));
    assert_eq!(r[17], 10, "EM_GETTEXTRANGE");
    let text: Vec<u8> = (0..3)
        .flat_map(|i| peek(&cpu, TEXT + 4 * i).to_le_bytes())
        .collect();
    assert_eq!(&text[..11], b"line\r\n\r\nSe\0");
}

/// What becomes of the formats of a rich edit's text as the text and the
/// control's own format change, as fixtures/probe-rich-edit (change.c)
/// shows on Windows 98 SE for both versions: the format of an empty
/// selection is that of what is put in next, text in place of other text
/// has that one's, undo brings the formats back, a new format of new text
/// changes the first run in 1.0 alone, and the format rectangle stays.
/// The scroll bar is there when the text needs it in its own fonts. As
/// edge.c shows, SCF_ALL's format goes on in the text that WM_SETTEXT
/// puts in, a selection of several formats has the first one's in 1.0 and
/// the last one's in 2.0, and a control of one line has formats too.
#[test]
fn a_rich_edits_formats_go_on_as_its_text_changes() {
    use Arg::*;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const S_XY: u32 = FREE + 0x1C;
    /// CHARFORMATs: a color, a size, and one that the control fills.
    const COLOR: u32 = FREE + 0x20;
    const SIZE: u32 = FREE + 0x60;
    const GOT: u32 = FREE + 0xA0;
    const RECT: u32 = FREE + 0xE0;
    const EM_SETRECT: u32 = 0x00B3;
    const EM_REPLACESEL: u32 = 0x00C2;
    const EM_UNDO: u32 = 0x00C7;
    const EM_GETCHARFORMAT: u32 = 0x043A;
    const EM_SETCHARFORMAT: u32 = 0x0444;
    const GWL_STYLE: u32 = (-16i32) as u32;
    let rtf = br"{\rtf1{\fonttbl{\f0 Arial;}{\f1 \'43ourier New;}}
{\colortbl;\red1\green0\blue0;\red2\green0\blue0;}
\f0\fs20\cf1 abc\f1\fs80\cf2 def\par ghi}";
    // The colors after a new default, EM_SETSEL's answer and the color of a
    // selection of two formats.
    let versions = [
        ("RICHED32.DLL", "RICHEDIT", [5, 2], [5, 1]),
        ("RICHED20.DLL", "RichEdit20A", [1, 2], [0, 2]),
    ];
    for (dll, class, after_default, mixed) in versions {
        let mut d = vec![0u8; DATA_SIZE];
        let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
            d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
        };
        put(&mut d, S_DLL, dll.as_bytes());
        put(&mut d, S_CLASS, class.as_bytes());
        put(&mut d, S_XY, b"XY");
        for (at, words) in [
            (COLOR, vec![60, 0x4000_0000, 0, 0, 0, 5]),
            (SIZE, vec![60, 0x8000_0000, 0, 600]),
            (GOT, vec![60]),
            (RECT, vec![20, 10, 200, 70]),
        ] {
            for (i, w) in words.iter().enumerate() {
                put(&mut d, at + 4 * i as u32, &u32::to_le_bytes(*w));
            }
        }
        put(&mut d, STREAM_TEXT, rtf);
        let style = I(WS_POPUP | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL);
        let mut calls = vec![
            call("LoadLibraryA", &[At(S_DLL)]),
            call(
                "CreateWindowExA",
                &[
                    I(0),
                    At(S_CLASS),
                    I(0),
                    style,
                    I(0),
                    I(0),
                    I(400),
                    I(90),
                    I(0),
                    I(0),
                    I(0),
                    I(0),
                ],
            ),
        ];
        let to = |msg: u32, wp: Arg, lp: Arg| call("SendMessageA", &[Res(1), I(msg), wp, lp]);
        // The document again.
        let stream = |calls: &mut Vec<Call>| {
            let text = [At(STREAM_LEFT), At(STREAM_TEXT)];
            calls.push(call("InterlockedExchange", &text));
            let left = [At(STREAM_LEFT + 4), I(rtf.len() as u32)];
            calls.push(call("InterlockedExchange", &left));
            calls.push(to(EM_STREAMIN, I(SF_RTF), At(STREAM)));
        };
        // The color of the character `i`: the call that gives it.
        let color = |calls: &mut Vec<Call>, i: u32| {
            calls.push(to(EM_SETSEL, I(i), I(i + 1)));
            calls.push(to(EM_GETCHARFORMAT, I(1), At(GOT)));
            calls.push(call("InterlockedExchange", &[At(GOT + 20), I(0)]));
            calls.len() - 1
        };
        stream(&mut calls);
        calls.push(call("GetWindowLongA", &[Res(1), I(GWL_STYLE)]));
        let bar = calls.len() - 1;
        calls.push(to(EM_SETSEL, I(4), I(4)));
        calls.push(to(EM_SETCHARFORMAT, I(0), At(COLOR)));
        let default = [0, 3].map(|i| color(&mut calls, i));
        stream(&mut calls);
        calls.push(to(EM_SETSEL, I(1), I(1)));
        calls.push(to(EM_SETCHARFORMAT, I(1), At(COLOR)));
        calls.push(to(EM_REPLACESEL, I(0), At(S_XY)));
        let next = [0, 1, 2, 3].map(|i| color(&mut calls, i));
        stream(&mut calls);
        calls.push(to(EM_SETSEL, I(2), I(5)));
        calls.push(to(EM_REPLACESEL, I(1), At(S_XY)));
        let replaced = [2, 3, 4].map(|i| color(&mut calls, i));
        calls.push(to(EM_UNDO, I(0), I(0)));
        let undone = [2, 3, 5].map(|i| color(&mut calls, i));
        calls.push(to(EM_SETRECT, I(0), At(RECT)));
        calls.push(to(EM_SETCHARFORMAT, I(0), At(SIZE)));
        calls.push(to(EM_GETRECT, I(0), At(RECT)));
        calls.push(to(EM_SETCHARFORMAT, I(4), At(COLOR)));
        calls.push(call("SetWindowTextA", &[Res(1), At(S_XY)]));
        let set = [0, 1].map(|i| color(&mut calls, i));
        stream(&mut calls);
        calls.push(to(EM_SETSEL, I(0), I(5)));
        calls.push(to(EM_GETCHARFORMAT, I(1), At(GOT)));
        calls.push(call("InterlockedExchange", &[At(GOT + 20), I(0)]));
        let both = [calls.len() - 3, calls.len() - 1];
        let args = [I(0), At(S_CLASS), At(S_XY), I(WS_POPUP | WS_VISIBLE)];
        let place = [I(0), I(0), I(400), I(90), I(0), I(0), I(0), I(0)];
        calls.push(call("CreateWindowExA", &[args.as_slice(), &place].concat()));
        let line = calls.len() - 1;
        let to = |msg: u32, wp: Arg, lp: Arg| call("SendMessageA", &[Res(line), I(msg), wp, lp]);
        calls.push(to(EM_SETSEL, I(0), I(1)));
        calls.push(to(EM_SETCHARFORMAT, I(1), At(COLOR)));
        let one = [0, 1].map(|i| {
            calls.push(to(EM_SETSEL, I(i), I(i + 1)));
            calls.push(to(EM_GETCHARFORMAT, I(1), At(GOT)));
            calls.push(call("InterlockedExchange", &[At(GOT + 20), I(0)]));
            calls.len() - 1
        });
        // The answer for a selection that doesn't begin the text, and the
        // size that 1.0's first characters get with a new default.
        calls.push(to(EM_SETCHARFORMAT, I(1), At(COLOR)));
        let answer = calls.len() - 1;
        calls.push(to(EM_SETCHARFORMAT, I(0), At(SIZE)));
        calls.push(to(EM_SETSEL, I(0), I(1)));
        calls.push(to(EM_GETCHARFORMAT, I(1), At(GOT)));
        calls.push(call("InterlockedExchange", &[At(GOT + 12), I(0)]));
        let height = calls.len() - 1;
        let name = format!("rich_edit_changes_{class}");
        let (r, cpu, data) = run_on(WindowsVersion::Win98Se, &name, &d, &calls);
        assert_ne!(r[bar] & WS_VSCROLL, 0, "{class}: the scroll bar");
        assert_eq!(default.map(|i| r[i]), after_default, "{class}: default");
        assert_eq!(next.map(|i| r[i]), [1, 5, 5, 1], "{class}: put in");
        assert_eq!(replaced.map(|i| r[i]), [1, 1, 2], "{class}: replaced");
        assert_eq!(undone.map(|i| r[i]), [1, 2, 2], "{class}: undone");
        let rect = [0, 4, 8].map(|i| peek(&cpu, data + RECT + i));
        assert_eq!(rect, [20, 10, 200], "{class}: the rectangle");
        assert_eq!(set.map(|i| r[i]), [5, 5], "{class}: SCF_ALL, WM_SETTEXT");
        assert_eq!(both.map(|i| r[i]), mixed, "{class}: two formats");
        assert_eq!(one.map(|i| r[i]), [5, 0], "{class}: one line");
        assert_eq!(r[answer], 1, "{class}: one character formatted");
        if class == "RICHEDIT" {
            assert_eq!(r[height], 600, "the size asked for");
        }
    }
}

/// A multi-line Rich Edit 1.0 control wraps its lines unless it has
/// ES_AUTOHSCROLL, WS_HSCROLL or not, and goes without WS_HSCROLL then;
/// its vertical scroll bar goes while its text fits. Windows 98 SE's
/// RICHED32 gives these lines and styles for a control 230 pixels wide
/// (`tests/win32/data/win98-richedit-wrap.md`), the first for the style
/// of Outpost 2's mission briefings, whose paragraphs ran off the box
/// (#3228). The built-in font fits fewer words on a line, so only "more
/// than one" is checked.
#[test]
fn a_rich_edit_wraps_unless_it_has_es_autohscroll() {
    use Arg::*;
    const S_DLL: u32 = FREE;
    const S_CLASS: u32 = FREE + 0x10;
    const S_TOP: u32 = FREE + 0x20;
    const WS_EX_CLIENTEDGE: u32 = 0x0200;
    const WM_SETTEXT: u32 = 0x000C;
    const EM_GETLINECOUNT: u32 = 0x00BA;
    const GWL_STYLE: u32 = (-16i32) as u32;
    // The style asked for, and the one Windows 98 SE gives it.
    let styles: [(u32, u32, bool); 6] = [
        (0x5030_C804, 0x5000_C804, true),
        (0x5020_C804, 0x5000_C804, true),
        (0x5030_C884, 0x5010_C884, false),
        (0x5020_C884, 0x5000_C884, false),
        (0x5000_0004, 0x5000_0004, true),
        (0x5010_0004, 0x5000_0004, true),
    ];
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_CLASS, b"RichEdit\0");
    put(&mut d, S_TOP, b"Static\0");
    put(
        &mut d,
        TEXT,
        b"A volcanic eruption is imminent and the colony must be evacuated \
before the lava reaches the base, so load the transports now.\0",
    );
    let mut calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_TOP),
                I(0),
                I(WS_POPUP | WS_VISIBLE),
                I(0),
                I(0),
                I(600),
                I(400),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
    ];
    for (i, (asked, _, _)) in styles.iter().enumerate() {
        let e = calls.len();
        calls.push(call(
            "CreateWindowExA",
            &[
                I(WS_EX_CLIENTEDGE),
                At(S_CLASS),
                I(0),
                I(*asked),
                I(10),
                I(10),
                I(230),
                I(120),
                Res(1),
                I(100 + i as u32),
                I(0),
                I(0),
            ],
        ));
        calls.push(call("SendMessageA", &[Res(e), I(WM_SETTEXT), I(0), At(TEXT)]));
        calls.push(call("SendMessageA", &[Res(e), I(EM_GETLINECOUNT), I(0), I(0)]));
        calls.push(call("GetWindowLongA", &[Res(e), I(GWL_STYLE)]));
        calls.push(call("DestroyWindow", &[Res(e)]));
    }
    let (r, _, _) = run_on(WindowsVersion::Win98Se, "rich_edit_wrap", &d, &calls);
    assert_ne!(r[0], 0, "RICHED32.DLL loads");
    for (i, (asked, style, wraps)) in styles.iter().enumerate() {
        let at = 2 + i * 5;
        assert_ne!(r[at], 0, "{asked:08X}: the rich edit is made");
        let lines = r[at + 2];
        if *wraps {
            assert!(lines > 1, "{asked:08X}: wraps, {lines} lines");
        } else {
            assert_eq!(lines, 1, "{asked:08X}: one line, scrolled");
        }
        assert_eq!(r[at + 3], *style, "{asked:08X}: the style");
    }
}

/// A rich edit sends its parent EN_CHANGE, EN_UPDATE, EN_HSCROLL and
/// EN_VSCROLL only when its event mask asks for them (ENM_CHANGE,
/// ENM_UPDATE, ENM_SCROLL), and the mask is empty at first, as Rich
/// Edit's documentation of each notification says. An edit sends them
/// always. Outpost 2's briefing dialog takes any WM_COMMAND from its
/// rich edit as a press of the focused button, so a click on the
/// briefing's scroll bar, which sent EN_HSCROLL, switched it to the
/// objectives (#3235).
#[test]
fn a_rich_edit_notifies_only_what_its_event_mask_asks_for() {
    use Arg::*;
    const S_DLL: u32 = FREE;
    const S_RICH_CLASS: u32 = FREE + 0x10;
    const S_EDIT_CLASS: u32 = FREE + 0x20;
    const S_X: u32 = FREE + 0x30;
    const LINES: u32 = FREE + 0x40;
    const WM_SETTEXT: u32 = 0x000C;
    const EM_REPLACESEL: u32 = 0x00C2;
    const EM_GETEVENTMASK: u32 = 0x043B;
    const EM_SETEVENTMASK: u32 = 0x0445;
    const ENM_CHANGE: u32 = 0x0001;
    const ENM_SCROLL: u32 = 0x0004;
    const EN_CHANGE: u32 = 0x0300;
    const EN_VSCROLL: u32 = 0x0602;
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_RICH_CLASS, b"RichEdit\0");
    put(&mut d, S_EDIT_CLASS, b"Edit\0");
    put(&mut d, S_X, b"x\0");
    let lines: Vec<String> = (1..=20).map(|n| format!("line {n}")).collect();
    put(
        &mut d,
        LINES,
        format!("{}\0", lines.join("\r\n")).as_bytes(),
    );
    let style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE;
    let make = |class: u32, parent: usize, id: u32| {
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(class),
                I(0),
                I(style),
                I(10),
                I(10),
                I(200),
                I(60),
                Res(parent),
                I(id),
                I(0),
                I(0),
            ],
        )
    };
    let to =
        |n: usize, msg: u32, wp: u32, lp: Arg| call("SendMessageA", &[Res(n), I(msg), I(wp), lp]);
    let calls = vec![
        call("LoadLibraryA", &[At(S_DLL)]),
        call("RegisterClassA", &[At(PARENT_CLASS)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(PARENT_NAME),
                I(0),
                I(WS_POPUP | WS_VISIBLE),
                I(0),
                I(0),
                I(400),
                I(300),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        // 3: a rich edit with the empty mask.
        make(S_RICH_CLASS, 2, 7),
        to(3, WM_SETTEXT, 0, At(LINES)),
        to(3, WM_VSCROLL, SB_PAGEDOWN, I(0)),
        // 6: a rich edit that asks for EN_HSCROLL and EN_VSCROLL.
        make(S_RICH_CLASS, 2, 9),
        to(6, EM_SETEVENTMASK, 0, I(ENM_SCROLL)),
        to(6, EM_GETEVENTMASK, 0, I(0)),
        to(6, WM_SETTEXT, 0, At(LINES)),
        to(6, WM_VSCROLL, SB_PAGEDOWN, I(0)),
        // 11: an edit.
        make(S_EDIT_CLASS, 2, 8),
        to(11, WM_SETTEXT, 0, At(LINES)),
        to(11, WM_VSCROLL, SB_PAGEDOWN, I(0)),
        to(3, EM_GETFIRSTVISIBLELINE, 0, I(0)),
        // 15: a change to rich edit 7 with the empty mask, then one with
        // ENM_CHANGE alone.
        to(3, EM_REPLACESEL, 1, At(S_X)),
        to(3, EM_SETEVENTMASK, 0, I(ENM_CHANGE)),
        to(3, EM_REPLACESEL, 1, At(S_X)),
    ];
    let (r, cpu, data) = run("rich_edit_event_mask", &d, &calls);
    assert_ne!(r[0], 0, "RICHED32.DLL loads");
    assert_ne!(r[1], 0, "the parent's class is registered");
    for (at, what) in [
        (2, "the parent"),
        (3, "rich edit 7"),
        (6, "rich edit 9"),
        (11, "the edit"),
    ] {
        assert_ne!(r[at], 0, "{what} is made");
    }
    assert_ne!(r[14], 0, "rich edit 7 scrolled");
    assert_eq!(r[7], 0, "the event mask is empty at first");
    assert_eq!(r[8], ENM_SCROLL, "EM_GETEVENTMASK");
    assert_eq!(r[16], 0, "rich edit 7's mask was empty");
    let count = peek(&cpu, data + COMMANDS);
    let all: Vec<u32> = (0..count.min(COMMANDS_KEPT))
        .map(|i| peek(&cpu, data + COMMANDS + 4 + 4 * i))
        .collect();
    let from = |id: u32| -> Vec<u32> {
        all.iter()
            .filter(|&&wp| wp & 0xFFFF == id)
            .map(|wp| wp >> 16)
            .collect()
    };
    assert_eq!(
        from(7),
        [EN_CHANGE],
        "nothing without a mask, then EN_CHANGE alone for ENM_CHANGE"
    );
    let rich = from(9);
    assert!(!rich.is_empty(), "ENM_SCROLL: EN_VSCROLL");
    assert!(
        rich.iter().all(|&n| n == EN_VSCROLL),
        "ENM_SCROLL: only EN_VSCROLL"
    );
    assert!(from(8).contains(&EN_VSCROLL), "an edit's EN_VSCROLL");
}

const WM_SETREDRAW: u32 = 0x000B;
const SW_HIDE: u32 = 0;
const SW_SHOW: u32 = 5;

/// WM_SETREDRAW TRUE makes a multiline edit invalid, so that it paints,
/// and leaves a one-line edit and a multiline rich edit as they were, as
/// on Windows 98 SE (fixtures/probe-setredraw). Yoda Stories hides its speech bubble, a
/// multiline edit, sends WM_SETREDRAW FALSE, sets the text, sends
/// WM_SETREDRAW TRUE, which makes it visible again, and shows it, which
/// then changes nothing: only the invalidation paints the text (#3049).
/// Hiding the edit dropped what it had to paint, and nothing invalidates
/// a hidden window, so only WM_SETREDRAW TRUE can make it invalid here.
#[test]
fn setredraw_true_makes_a_multiline_edit_paint() {
    use Arg::*;
    let mut d = vec![0u8; DATA_SIZE];
    let put = |d: &mut [u8], at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut d, S_STATIC, b"Static\0");
    put(&mut d, S_EDIT, b"Edit\0");
    put(&mut d, TEXT, b"Luke, a Jedi you are not\0");
    const S_DLL: u32 = FREE + 0x80;
    const S_RICH: u32 = FREE + 0x90;
    put(&mut d, S_DLL, b"RICHED32.DLL\0");
    put(&mut d, S_RICH, b"RichEdit\0");
    let edit = |class: u32, style: u32| {
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(class),
                I(0),
                I(WS_CHILD | WS_VISIBLE | style),
                I(10),
                I(10),
                I(130),
                I(40),
                Res(0),
                I(1),
                I(0),
                I(0),
            ],
        )
    };
    let mut calls = vec![
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
                I(0),
                I(0),
                I(400),
                I(400),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        edit(S_EDIT, ES_MULTILINE),
        edit(S_EDIT, 0),
        call("LoadLibraryA", &[At(S_DLL)]),
        edit(S_RICH, ES_MULTILINE),
    ];
    let first = calls.len();
    for e in [1, 2, 4] {
        let send = |msg: u32, wp: u32| call("SendMessageA", &[Res(e), I(msg), I(wp), I(0)]);
        calls.extend([
            call("ShowWindow", &[Res(e), I(SW_HIDE)]),
            send(WM_SETREDRAW, 0),
            call("SetWindowTextA", &[Res(e), At(TEXT)]),
            send(WM_SETREDRAW, 1),
            call("GetUpdateRect", &[Res(e), I(0), I(0)]),
            call("ShowWindow", &[Res(e), I(SW_SHOW)]),
            call("GetUpdateRect", &[Res(e), I(0), I(0)]),
        ]);
    }
    let (r, _, _) = run("setredraw", &d, &calls);
    assert_ne!(r[4], 0, "the rich edit is made");
    let block = |i: usize| &r[first + 7 * i..first + 7 * (i + 1)];
    let (ml, one, rich) = (block(0), block(1), block(2));
    assert_eq!(ml[4], 1, "a multiline edit is invalid after WM_SETREDRAW TRUE");
    assert_ne!(ml[5], 0, "it was visible before ShowWindow");
    assert_eq!(ml[6], 1, "and is still to paint");
    assert_eq!(one[4], 0, "a one-line edit isn't invalidated");
    assert_ne!(one[5], 0, "it was visible before ShowWindow");
    assert_eq!(one[6], 0, "and has nothing to paint");
    assert_eq!(rich[4], 0, "a multiline rich edit isn't invalidated");
    assert_ne!(rich[5], 0, "it was visible before ShowWindow");
    assert_eq!(rich[6], 0, "and has nothing to paint");
}
