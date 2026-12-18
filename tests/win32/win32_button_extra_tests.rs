//! Button state is backed by window extra bytes at offset 0: on Windows 98 SE
//! (`fixtures/probe-button-extra`), `ButtonWndProc` stores `BST_CHECKED`,
//! `BST_INDETERMINATE`, `BST_PUSHED`, `BST_FOCUS`, and its capture bits
//! (`0x20` / `0x40`) in the 16-bit word at offset 0 (`GetWindowWord(hwnd, 0)` /
//! `SetWindowWord(hwnd, 0, ...)`). Subclassed buttons such as Chessmaster
//! 8000's `CustomGUI.dll` intercept `BM_SETCHECK` and `BM_SETSTATE` and update
//! offset 0 directly without forwarding to `ButtonWndProc` (#4393).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const KERNEL32: &[&str] = &["ExitProcess"];
const USER32: &[&str] = &[
    "RegisterClassA",
    "CreateWindowExA",
    "DefWindowProcA",
    "SendMessageA",
    "GetWindowWord",
    "SetWindowWord",
    "SetWindowLongA",
    "CallWindowProcA",
];

const WM_COMMAND: i32 = 0x0111;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BM_SETSTATE: i32 = 0x00F3;
const GWL_WNDPROC: u32 = (-4i32) as u32;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_POPUP: u32 = 0x8000_0000;

const PARENT_CLS: u32 = 0x00;
const BTN_CLS: u32 = 0x10;
const WNDCLASS: u32 = 0x20;
const OLD_PROC: u32 = 0x60;
const CLICKS: u32 = 0x64;
const RESULTS: u32 = 0x80;

fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[PARENT_CLS as usize..][..10].copy_from_slice(b"BtnParent\0");
    data[BTN_CLS as usize..][..7].copy_from_slice(b"Button\0");

    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (k32, u32_imps) = (list(KERNEL32), list(USER32));
    let iat = b
        .imports(&[("KERNEL32.DLL", &k32), ("USER32.DLL", &u32_imps)])
        .concat();
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let imp = |name: &str| {
        let names = [KERNEL32, USER32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);

    let code_rva = b.next_rva();
    let start = BASE + code_rva;

    // 1. Parent WndProc: increments CLICKS on WM_COMMAND.
    let mut a = CodeAssembler::new(32).unwrap();
    let mut def = a.create_label();
    a.cmp(dword_ptr(esp + 8), WM_COMMAND).unwrap();
    a.jne(def).unwrap();
    a.inc(var(CLICKS)).unwrap();
    a.set_label(&mut def).unwrap();
    a.jmp(imp("DefWindowProcA")).unwrap();
    let mut code = a.assemble(start as u64).unwrap();

    // 2. Subclass WndProc for Button: intercepts BM_SETSTATE and updates
    // GetWindowWord/SetWindowWord(hwnd, 0) bit 0x04 without calling ButtonWndProc.
    let sub_proc = start + code.len() as u32;
    let mut s = CodeAssembler::new(32).unwrap();
    let mut forward = s.create_label();
    let mut clear = s.create_label();
    let mut write_word = s.create_label();
    s.cmp(dword_ptr(esp + 8), BM_SETSTATE).unwrap();
    s.jne(forward).unwrap();
    s.push(0).unwrap();
    s.push(dword_ptr(esp + 8)).unwrap();
    s.call(imp("GetWindowWord")).unwrap();
    s.cmp(dword_ptr(esp + 12), 0).unwrap();
    s.je(clear).unwrap();
    s.or(eax, 0x04).unwrap();
    s.jmp(write_word).unwrap();
    s.set_label(&mut clear).unwrap();
    s.and(eax, !0x04i32).unwrap();
    s.set_label(&mut write_word).unwrap();
    s.push(eax).unwrap();
    s.push(0).unwrap();
    s.push(dword_ptr(esp + 12)).unwrap();
    s.call(imp("SetWindowWord")).unwrap();
    s.xor(eax, eax).unwrap();
    s.ret_1(16).unwrap();
    s.set_label(&mut forward).unwrap();
    s.push(dword_ptr(esp + 16)).unwrap();
    s.push(dword_ptr(esp + 16)).unwrap();
    s.push(dword_ptr(esp + 16)).unwrap();
    s.push(dword_ptr(esp + 16)).unwrap();
    s.push(var(OLD_PROC)).unwrap();
    s.call(imp("CallWindowProcA")).unwrap();
    s.ret_1(16).unwrap();
    code.extend(s.assemble(sub_proc as u64).unwrap());

    // 3. Entry point.
    let main = start + code.len() as u32;
    let mut m = CodeAssembler::new(32).unwrap();
    // Register parent class.
    m.mov(var(WNDCLASS + 4), start as i32).unwrap();
    m.mov(var(WNDCLASS + 36), (at + PARENT_CLS) as i32).unwrap();
    m.push((at + WNDCLASS) as i32).unwrap();
    m.call(imp("RegisterClassA")).unwrap();

    // Create parent window (esi).
    for v in [
        0,
        0,
        0,
        0,
        200,
        200,
        0,
        0,
        WS_POPUP | WS_VISIBLE,
        0,
        at + PARENT_CLS,
        0,
    ] {
        m.push(v as i32).unwrap();
    }
    m.call(imp("CreateWindowExA")).unwrap();
    m.mov(esi, eax).unwrap();

    // Create Button child (edi), id = 101, BS_CHECKBOX (0x2) so BM_SETCHECK applies.
    for v in [
        0,
        0,
        101,
        0,
        30,
        80,
        10,
        10,
        WS_CHILD | WS_VISIBLE | 2,
        0,
        at + BTN_CLS,
        0,
    ] {
        m.push(v as i32).unwrap();
    }
    m.mov(dword_ptr(esp + 32), esi).unwrap();
    m.call(imp("CreateWindowExA")).unwrap();
    m.mov(edi, eax).unwrap();

    // Check 0: BM_SETCHECK(1) updates GetWindowWord(btn, 0).
    m.push(0).unwrap();
    m.push(1).unwrap();
    m.push(BM_SETCHECK as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SendMessageA")).unwrap();
    m.push(0).unwrap();
    m.push(edi).unwrap();
    m.call(imp("GetWindowWord")).unwrap();
    m.mov(var(RESULTS), eax).unwrap();

    // Check 1: SetWindowWord(btn, 0, 0) is observed by BM_GETCHECK -> 0.
    m.push(0).unwrap();
    m.push(0).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SetWindowWord")).unwrap();
    m.push(0).unwrap();
    m.push(0).unwrap();
    m.push(BM_GETCHECK as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SendMessageA")).unwrap();
    m.mov(var(RESULTS + 4), eax).unwrap();

    // Check 2: SetWindowWord(btn, 0, 1) is observed by BM_GETCHECK -> 1.
    m.push(1).unwrap();
    m.push(0).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SetWindowWord")).unwrap();
    m.push(0).unwrap();
    m.push(0).unwrap();
    m.push(BM_GETCHECK as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SendMessageA")).unwrap();
    m.mov(var(RESULTS + 8), eax).unwrap();

    // Clear state word back to 0 and subclass the button.
    m.push(0).unwrap();
    m.push(0).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SetWindowWord")).unwrap();
    m.push(sub_proc as i32).unwrap();
    m.push(GWL_WNDPROC as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SetWindowLongA")).unwrap();
    m.mov(var(OLD_PROC), eax).unwrap();

    // Click the subclassed button: WM_LBUTTONDOWN then WM_LBUTTONUP at (5, 5).
    m.push(0x0005_0005).unwrap();
    m.push(1).unwrap();
    m.push(WM_LBUTTONDOWN as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SendMessageA")).unwrap();

    m.push(0x0005_0005).unwrap();
    m.push(0).unwrap();
    m.push(WM_LBUTTONUP as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SendMessageA")).unwrap();

    // Check 3: final GetWindowWord(btn, 0) has BST_PUSHED (0x04) cleared.
    m.push(0).unwrap();
    m.push(edi).unwrap();
    m.call(imp("GetWindowWord")).unwrap();
    m.mov(var(RESULTS + 12), eax).unwrap();

    // Build exit code bitmask:
    // bit 0: RESULTS[0] & 3 == 1
    // bit 1: RESULTS[1] == 0
    // bit 2: RESULTS[2] == 1
    // bit 3: CLICKS == 1
    // bit 4: RESULTS[3] & 4 == 0
    m.xor(ebx, ebx).unwrap();
    let mut skip0 = m.create_label();
    m.mov(eax, var(RESULTS)).unwrap();
    m.and(eax, 3).unwrap();
    m.cmp(eax, 1).unwrap();
    m.jne(skip0).unwrap();
    m.or(ebx, 1).unwrap();
    m.set_label(&mut skip0).unwrap();

    let mut skip1 = m.create_label();
    m.cmp(var(RESULTS + 4), 0).unwrap();
    m.jne(skip1).unwrap();
    m.or(ebx, 2).unwrap();
    m.set_label(&mut skip1).unwrap();

    let mut skip2 = m.create_label();
    m.cmp(var(RESULTS + 8), 1).unwrap();
    m.jne(skip2).unwrap();
    m.or(ebx, 4).unwrap();
    m.set_label(&mut skip2).unwrap();

    let mut skip3 = m.create_label();
    m.cmp(var(CLICKS), 1).unwrap();
    m.jne(skip3).unwrap();
    m.or(ebx, 8).unwrap();
    m.set_label(&mut skip3).unwrap();

    let mut skip4 = m.create_label();
    m.test(var(RESULTS + 12), 4).unwrap();
    m.jne(skip4).unwrap();
    m.or(ebx, 16).unwrap();
    m.set_label(&mut skip4).unwrap();

    m.push(ebx).unwrap();
    m.call(imp("ExitProcess")).unwrap();

    code.extend(m.assemble(main as u64).unwrap());
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(main - BASE);
    b.build()
}

#[test]
fn button_state_is_backed_by_window_extra_word_zero() {
    let dir = PathBuf::from("target/test_win32_button_extra/state");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), program()).unwrap();

    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert_eq!(cpu.errorlevel, 0x1F);
            return;
        }
    }
    panic!("the program didn't end");
}
