//! What a button asks its parent when its text is set, as on Windows 98 SE
//! (`fixtures/probe-button-settext`). MechCommander 2's setup sets the
//! text of its owner-drawn buttons, whose old label was cleared with the
//! brush for WM_CTLCOLORSTATIC, a gray box over the picture that the
//! program had drawn there (#4656).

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
    "SetWindowTextA",
    "GetWindowLongA",
    "GetDC",
];
const GDI32: &[&str] = &["GetPixel"];

const WM_DRAWITEM: i32 = 0x002B;
const WM_COMMAND: i32 = 0x0111;
const WM_CTLCOLORBTN: i32 = 0x0135;
const WM_CTLCOLORSTATIC: i32 = 0x0138;
const GWL_STYLE: i32 = -16;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_DISABLED: u32 = 0x0800_0000;

const BS_PUSHBUTTON: u32 = 0;
const BS_CHECKBOX: u32 = 2;
const BS_GROUPBOX: u32 = 7;
const BS_USERBUTTON: u32 = 8;
const BS_PUSHBOX: u32 = 10;
const BS_OWNERDRAW: u32 = 11;

const PARENT_CLS: u32 = 0x00;
const BTN_CLS: u32 = 0x10;
const OLD: u32 = 0x18;
const NEW: u32 = 0x24;
const WNDCLASS: u32 = 0x30;
const COUNT: u32 = 0x60;
const PIXEL: u32 = 0x64;
const LONG: u32 = 0x70;

/// A place on the parent, right of the button and as high as a group
/// box's label.
const BESIDE: (i32, i32) = (100, 15);

/// Makes a button of the style `style` with the label at `label`, sets its
/// text, and ends with what the parent got meanwhile: 1 for each
/// WM_CTLCOLORSTATIC, 4 for each WM_CTLCOLORBTN, 8 for each WM_COMMAND
/// and 16 for each WM_DRAWITEM; 64 if it is a push button by its style
/// then; and 128 if the parent's pixel `BESIDE` the button changed.
fn program(style: u32, label: u32) -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[PARENT_CLS as usize..][..10].copy_from_slice(b"BtnParent\0");
    data[BTN_CLS as usize..][..7].copy_from_slice(b"Button\0");
    data[OLD as usize..][..10].copy_from_slice(b"Old label\0");
    data[NEW as usize..][..4].copy_from_slice(b"New\0");
    data[LONG as usize..][..36].copy_from_slice(b"A label that is longer than its box\0");

    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (k32, u32_imps, gdi) = (list(KERNEL32), list(USER32), list(GDI32));
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &k32),
            ("USER32.DLL", &u32_imps),
            ("GDI32.DLL", &gdi),
        ])
        .concat();
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let imp = |name: &str| {
        let names = [KERNEL32, USER32, GDI32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);
    let start = BASE + b.next_rva();

    // The parent's window procedure counts the messages.
    let mut a = CodeAssembler::new(32).unwrap();
    for (msg, count) in [
        (WM_CTLCOLORSTATIC, 1),
        (WM_CTLCOLORBTN, 4),
        (WM_COMMAND, 8),
        (WM_DRAWITEM, 16),
    ] {
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), msg).unwrap();
        a.jne(other).unwrap();
        a.add(var(COUNT), count).unwrap();
        a.set_label(&mut other).unwrap();
    }
    a.jmp(imp("DefWindowProcA")).unwrap();
    let mut code = a.assemble(start as u64).unwrap();

    let main = start + code.len() as u32;
    let mut m = CodeAssembler::new(32).unwrap();
    m.mov(var(WNDCLASS + 4), start as i32).unwrap();
    m.mov(var(WNDCLASS + 36), (at + PARENT_CLS) as i32).unwrap();
    m.push((at + WNDCLASS) as i32).unwrap();
    m.call(imp("RegisterClassA")).unwrap();
    let window = WS_POPUP | WS_VISIBLE;
    for v in [0, 0, 0, 0, 200, 200, 0, 0, window, 0, at + PARENT_CLS, 0] {
        m.push(v as i32).unwrap();
    }
    m.call(imp("CreateWindowExA")).unwrap();
    m.mov(esi, eax).unwrap();
    let child = WS_CHILD | style;
    for v in [
        0,
        0,
        101,
        0,
        30,
        80,
        10,
        10,
        child,
        at + label,
        at + BTN_CLS,
        0,
    ] {
        m.push(v as i32).unwrap();
    }
    m.mov(dword_ptr(esp + 32), esi).unwrap();
    m.call(imp("CreateWindowExA")).unwrap();
    m.mov(edi, eax).unwrap();

    // The parent's DC, and its pixel beside the button before.
    m.push(esi).unwrap();
    m.call(imp("GetDC")).unwrap();
    m.mov(ebp, eax).unwrap();
    let pixel = |m: &mut CodeAssembler| {
        m.push(BESIDE.1).unwrap();
        m.push(BESIDE.0).unwrap();
        m.push(ebp).unwrap();
        m.call(imp("GetPixel")).unwrap();
    };
    pixel(&mut m);
    m.mov(var(PIXEL), eax).unwrap();

    m.mov(var(COUNT), 0).unwrap();
    m.push((at + NEW) as i32).unwrap();
    m.push(edi).unwrap();
    m.call(imp("SetWindowTextA")).unwrap();
    m.mov(ebx, var(COUNT)).unwrap();
    m.push(GWL_STYLE).unwrap();
    m.push(edi).unwrap();
    m.call(imp("GetWindowLongA")).unwrap();
    let mut other = m.create_label();
    m.and(eax, 0x0F).unwrap();
    m.jne(other).unwrap();
    m.add(ebx, 64).unwrap();
    m.set_label(&mut other).unwrap();
    pixel(&mut m);
    let mut same = m.create_label();
    m.cmp(eax, var(PIXEL)).unwrap();
    m.je(same).unwrap();
    m.add(ebx, 128).unwrap();
    m.set_label(&mut same).unwrap();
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

fn asked(name: &str, exe: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_button_settext").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), exe).unwrap();

    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return cpu.errorlevel as u8;
        }
    }
    panic!("the program didn't end");
}

/// One painting's messages, and for a group box, which clears its old
/// label, one more. The code before asked every button for the brush of
/// its old label.
#[test]
fn set_window_text_paints_a_button_once() {
    let shown = |name, style| asked(name, program(WS_VISIBLE | style, OLD));
    assert_eq!(shown("push", BS_PUSHBUTTON), 64 + 4);
    assert_eq!(shown("check", BS_CHECKBOX), 1);
    assert_eq!(shown("group", BS_GROUPBOX), 2);
    assert_eq!(shown("pushbox", BS_PUSHBOX), 1);
    assert_eq!(shown("owner", BS_OWNERDRAW), 16 + 4);
    // Windows 2.x's own-drawn button is a push button.
    assert_eq!(shown("user", BS_USERBUTTON), 64 + 4);
}

#[test]
fn a_hidden_button_asks_for_nothing() {
    let hidden = |name, style| asked(name, program(style, OLD));
    assert_eq!(hidden("hidden-check", BS_CHECKBOX), 0);
    assert_eq!(hidden("hidden-group", BS_GROUPBOX), 0);
    assert_eq!(hidden("hidden-owner", BS_OWNERDRAW), 0);
}

/// A button draws with its parent's DC (CS_PARENTDC), and nothing clips a
/// label that is longer than its group box: setting a shorter one clears
/// the parent beside the box too.
#[test]
fn a_long_old_label_is_cleared_beside_its_group_box_too() {
    let exe = program(WS_VISIBLE | BS_GROUPBOX, LONG);
    assert_eq!(asked("long", exe), 2 + 128);
}

/// `program` marked as made for the Windows version 3.`minor`, in the
/// optional header's subsystem version.
fn old_program(style: u32, minor: u8) -> Vec<u8> {
    let mut exe = program(WS_VISIBLE | style, OLD);
    let pe = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
    exe[pe + 0x48..][..4].copy_from_slice(&[3, 0, minor, 0]);
    exe
}

/// A program made for Windows 3.10 is asked with WM_CTLCOLORBTN for each
/// kind of button.
#[test]
fn an_older_program_is_asked_for_a_buttons_colors() {
    for (name, kind, answer) in [("check", BS_CHECKBOX, 4), ("group", BS_GROUPBOX, 8)] {
        let exe = old_program(kind, 10);
        assert_eq!(asked(&format!("old-{name}"), exe), answer, "{name}");
    }
}

/// A program made for a version before 3.10 draws its user buttons itself,
/// on BN_PAINT. BN_DISABLE follows for one that is disabled.
#[test]
fn an_older_programs_user_button_tells_its_parent() {
    assert_eq!(asked("old-user", old_program(BS_USERBUTTON, 0)), 4 + 8);
    let disabled = old_program(BS_USERBUTTON | WS_DISABLED, 0);
    assert_eq!(asked("old-user-disabled", disabled), 4 + 2 * 8);
}
