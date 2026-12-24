//! The arrow keys through IsDialogMessageA in a window that isn't a
//! dialog, as Windows 98 SE has them (`fixtures/probe-dialog-arrows`): the
//! focus goes to the next control of the group, and an automatic radio
//! button is then clicked. Windows Installer's pages are such windows, and
//! Fur Fighters' license couldn't be accepted by keyboard.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const BM_GETCHECK: i32 = 0xF0;
const BM_SETCHECK: i32 = 0xF1;
const WM_KEYDOWN: i32 = 0x100;
const VK_TAB: i32 = 9;
const VK_UP: i32 = 0x26;
const VK_RIGHT: i32 = 0x27;
const VK_DOWN: i32 = 0x28;
const WS_EX_CONTROLPARENT: i32 = 0x1_0000;
const WS_POPUP_VISIBLE: i32 = 0x9000_0000u32 as i32;
const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
const WS_GROUP: i32 = 0x2_0000;
const WS_TABSTOP: i32 = 0x1_0000;
const BS_DEFPUSHBUTTON: i32 = 1;
const BS_GROUPBOX: i32 = 7;
const BS_AUTOCHECKBOX: i32 = 3;
const BS_RADIOBUTTON: i32 = 4;
const BS_AUTORADIOBUTTON: i32 = 9;
const GWL_WNDPROC: i32 = -4;
const GWL_STYLE: i32 = -16;
const WM_COMMAND: i32 = 0x111;
const WM_LBUTTONDOWN: i32 = 0x201;
const MK_LBUTTON: i32 = 1;

/// Where the handles and the MSG are, after the class's name.
const HANDLES: u32 = 0x10;
const MSG: u32 = 0x40;

/// Two automatic radio buttons (0 and 1) in the window, and two (3 and 4)
/// in a group box (2) without WS_EX_CONTROLPARENT. The up key goes to 1,
/// which is checked, then to 4. The down key goes to a window (5) whose
/// first child (6) has WS_EX_CONTROLPARENT and holds a check box (7).
/// After the box comes a default push button (8), and the box has another
/// one (9). The exit code's bits: the focus went to 0, 0 is checked, 1
/// isn't, the focus stayed on 4, and went from 5 to 7, 8 kept the default
/// button's look, Tab went from 3 to 8, past 4, which has WS_TABSTOP too
/// but is in the box, and 9 kept its look then.
fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x80];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let user = [
        "CreateWindowExA",
        "SendMessageA",
        "SetFocus",
        "GetFocus",
        "IsDialogMessageA",
        "GetWindowLongA",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
        ])
        .concat();
    let [exit, create, send, set_focus, get_focus, dialog, get_long] =
        [0, 1, 2, 3, 4, 5, 6].map(|i| dword_ptr(iat[i] as u64));
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let handle = |i: u32| dword_ptr((at + HANDLES + 4 * i) as u64);
    let msg = |i: u32| dword_ptr((at + MSG + 4 * i) as u64);

    let mut a = CodeAssembler::new(32).unwrap();
    // The window is a button too, which needs no class of the program's.
    for v in [0, 0, 0, 0, 200, 200, 0, 0, WS_POPUP_VISIBLE, 0] {
        a.push(v).unwrap();
    }
    a.push(at as i32).unwrap();
    a.push(0).unwrap();
    a.call(create).unwrap();
    a.mov(esi, eax).unwrap();
    let kinds = [
        WS_GROUP | BS_AUTORADIOBUTTON,
        BS_AUTORADIOBUTTON,
        WS_GROUP | BS_GROUPBOX,
        WS_GROUP | BS_AUTORADIOBUTTON,
        WS_TABSTOP | BS_AUTORADIOBUTTON,
        WS_GROUP | BS_GROUPBOX,
        WS_GROUP | BS_GROUPBOX,
        WS_GROUP | BS_AUTOCHECKBOX,
        WS_GROUP | WS_TABSTOP | BS_DEFPUSHBUTTON,
        WS_GROUP | BS_DEFPUSHBUTTON,
    ];
    for (i, kind) in (0..).zip(kinds) {
        for v in [0, 0, 101 + i as i32] {
            a.push(v).unwrap();
        }
        match i {
            3 | 4 | 9 => a.push(handle(2)).unwrap(),
            6 | 7 => a.push(handle(i - 1)).unwrap(),
            _ => a.push(esi).unwrap(),
        }
        for v in [20, 80, 10 + 30 * i as i32, 10] {
            a.push(v).unwrap();
        }
        a.push(WS_CHILD_VISIBLE | kind).unwrap();
        a.push(0).unwrap();
        a.push(at as i32).unwrap();
        a.push(if i == 6 { WS_EX_CONTROLPARENT } else { 0 })
            .unwrap();
        a.call(create).unwrap();
        a.mov(handle(i), eax).unwrap();
    }
    let tell = |a: &mut CodeAssembler, i: u32, message: i32, w: i32| {
        a.push(0).unwrap();
        a.push(w).unwrap();
        a.push(message).unwrap();
        a.push(handle(i)).unwrap();
        a.call(send).unwrap();
    };
    // The focus goes to `i`, and the key to the window in EDI.
    let press = |a: &mut CodeAssembler, i: u32, key: i32| {
        a.push(handle(i)).unwrap();
        a.call(set_focus).unwrap();
        a.mov(eax, handle(i)).unwrap();
        a.mov(msg(0), eax).unwrap();
        a.mov(msg(1), WM_KEYDOWN).unwrap();
        a.mov(msg(2), key).unwrap();
        a.mov(msg(3), 1).unwrap();
        a.push((at + MSG) as i32).unwrap();
        a.push(edi).unwrap();
        a.call(dialog).unwrap();
    };
    // EBX gets a bit for EAX's equal.
    let bit = |a: &mut CodeAssembler, n: i32| {
        a.sete(al).unwrap();
        a.movzx(eax, al).unwrap();
        a.shl(eax, n).unwrap();
        a.or(ebx, eax).unwrap();
    };
    a.xor(ebx, ebx).unwrap();
    tell(&mut a, 1, BM_SETCHECK, 1);
    a.mov(edi, esi).unwrap();
    press(&mut a, 1, VK_UP);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(0)).unwrap();
    bit(&mut a, 0);
    for (i, checked) in [(0, 1), (1, 0)] {
        tell(&mut a, i, BM_GETCHECK, 0);
        a.cmp(eax, checked).unwrap();
        bit(&mut a, 1 + i as i32);
    }
    press(&mut a, 4, VK_UP);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(4)).unwrap();
    bit(&mut a, 3);
    a.mov(edi, handle(5)).unwrap();
    press(&mut a, 5, VK_DOWN);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(7)).unwrap();
    bit(&mut a, 4);
    let looks_default = |a: &mut CodeAssembler, i: u32| {
        a.push(GWL_STYLE).unwrap();
        a.push(handle(i)).unwrap();
        a.call(get_long).unwrap();
        a.and(eax, 0xF).unwrap();
        a.cmp(eax, BS_DEFPUSHBUTTON).unwrap();
    };
    looks_default(&mut a, 8);
    bit(&mut a, 5);
    a.mov(edi, esi).unwrap();
    press(&mut a, 3, VK_TAB);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(8)).unwrap();
    bit(&mut a, 6);
    looks_default(&mut a, 9);
    bit(&mut a, 7);
    a.push(ebx).unwrap();
    a.call(exit).unwrap();

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(code_rva);
    b.build()
}

/// Run `program` in a folder named after `name`, and give its exit code.
fn run(name: &str, program: Vec<u8>) -> u8 {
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

#[test]
fn an_arrow_key_moves_the_focus_in_a_window_that_is_no_dialog() {
    let code = run("dialog_arrows", program());
    assert_eq!(code, 0b1111_1111, "{code:08b}");
}

/// Yes, No, Cancel and Help, which gets a message box a fourth button.
const BOX_STYLE: i32 = 0x4003;

/// A timer presses the right key four times in a message box with four
/// buttons, then ends it. The exit code's bits: the focus went to No, to
/// Cancel, to Help and to Yes, and Tab in a window without controls gave
/// TRUE.
fn box_program() -> Vec<u8> {
    let mut data = vec![0u8; 0x80];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let user = [
        "CreateWindowExA",
        "SetTimer",
        "KillTimer",
        "MessageBoxA",
        "GetFocus",
        "GetParent",
        "GetDlgCtrlID",
        "IsDialogMessageA",
        "PostMessageA",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
        ])
        .concat();
    let import = |i: usize| dword_ptr(iat[i] as u64);
    let [exit, create, set_timer, kill_timer, message_box] = [0, 1, 2, 3, 4].map(import);
    let [get_focus, get_parent, get_id, dialog, post] = [5, 6, 7, 8, 9].map(import);
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let bits = dword_ptr((at + HANDLES) as u64);
    let msg = |i: u32| dword_ptr((at + MSG + 4 * i) as u64);
    // A key for the window in EAX, whose dialog is in ESI.
    let press = |a: &mut CodeAssembler, key: i32| {
        a.mov(msg(0), eax).unwrap();
        a.mov(msg(1), WM_KEYDOWN).unwrap();
        a.mov(msg(2), key).unwrap();
        a.mov(msg(3), 1).unwrap();
        a.push((at + MSG) as i32).unwrap();
        a.push(esi).unwrap();
        a.call(dialog).unwrap();
    };

    let mut a = CodeAssembler::new(32).unwrap();
    let mut made = a.create_label();
    // The call pushes the address of the timer's procedure, the code after
    // it.
    a.call(made).unwrap();
    a.push(esi).unwrap();
    a.push(dword_ptr(esp + 16)).unwrap();
    a.push(0).unwrap();
    a.call(kill_timer).unwrap();
    a.call(get_focus).unwrap();
    a.push(eax).unwrap();
    a.call(get_parent).unwrap();
    a.mov(esi, eax).unwrap();
    for (n, id) in [(0, 7), (1, 2), (2, 9), (3, 6)] {
        a.call(get_focus).unwrap();
        press(&mut a, VK_RIGHT);
        a.call(get_focus).unwrap();
        a.push(eax).unwrap();
        a.call(get_id).unwrap();
        a.cmp(eax, id).unwrap();
        a.sete(al).unwrap();
        a.movzx(eax, al).unwrap();
        a.shl(eax, n).unwrap();
        a.or(bits, eax).unwrap();
    }
    for v in [0, 6, WM_COMMAND] {
        a.push(v).unwrap();
    }
    a.push(esi).unwrap();
    a.call(post).unwrap();
    a.pop(esi).unwrap();
    a.ret_1(16).unwrap();
    a.set_label(&mut made).unwrap();
    a.pop(eax).unwrap();
    a.push(eax).unwrap();
    for v in [100, 0, 0] {
        a.push(v).unwrap();
    }
    a.call(set_timer).unwrap();
    a.push(BOX_STYLE).unwrap();
    for v in [at as i32, at as i32, 0] {
        a.push(v).unwrap();
    }
    a.call(message_box).unwrap();
    for v in [0, 0, 0, 0, 200, 200, 0, 0, WS_POPUP_VISIBLE, 0] {
        a.push(v).unwrap();
    }
    a.push(at as i32).unwrap();
    a.push(0).unwrap();
    a.call(create).unwrap();
    a.mov(esi, eax).unwrap();
    press(&mut a, VK_TAB);
    a.shl(eax, 4).unwrap();
    a.or(eax, bits).unwrap();
    a.push(eax).unwrap();
    a.call(exit).unwrap();

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(code_rva);
    b.build()
}

/// The arrow keys go around a message box's buttons from left to right
/// (fixtures/probe-dialog-arrows, nested.c).
#[test]
fn the_arrow_keys_go_around_a_message_boxs_buttons() {
    let code = run("message_box_arrows", box_program());
    assert_eq!(code, 0b1_1111, "{code:05b}");
}

/// How many WM_COMMANDs the parent of `radio_program` has got.
const COMMANDS: u32 = 0x50;

/// A radio button (0) that isn't checked, one (1) that is and a check box
/// (2) in a window that counts its WM_COMMANDs. The exit code has the
/// count so far, two bits for each step: the focus goes to 0, to 1, to 2,
/// and a mouse press gives it to 0.
fn radio_program() -> Vec<u8> {
    let mut data = vec![0u8; 0x60];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let user = [
        "CreateWindowExA",
        "SendMessageA",
        "SetFocus",
        "SetWindowLongA",
        "DefWindowProcA",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
        ])
        .concat();
    let [exit, create, send, set_focus, set_long, def_proc] =
        [0, 1, 2, 3, 4, 5].map(|i| dword_ptr(iat[i] as u64));
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let handle = |i: u32| dword_ptr((at + HANDLES + 4 * i) as u64);
    let commands = dword_ptr((at + COMMANDS) as u64);

    let mut a = CodeAssembler::new(32).unwrap();
    let mut made = a.create_label();
    let mut other = a.create_label();
    for v in [0, 0, 0, 0, 200, 200, 0, 0, WS_POPUP_VISIBLE, 0] {
        a.push(v).unwrap();
    }
    a.push(at as i32).unwrap();
    a.push(0).unwrap();
    a.call(create).unwrap();
    a.mov(esi, eax).unwrap();
    // The call pushes the address of the window procedure, the code after
    // it.
    a.call(made).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_COMMAND).unwrap();
    a.jne(other).unwrap();
    a.inc(commands).unwrap();
    a.set_label(&mut other).unwrap();
    a.jmp(def_proc).unwrap();
    a.set_label(&mut made).unwrap();
    a.pop(eax).unwrap();
    a.push(eax).unwrap();
    a.push(GWL_WNDPROC).unwrap();
    a.push(esi).unwrap();
    a.call(set_long).unwrap();
    for (i, kind) in (0..).zip([BS_RADIOBUTTON, BS_AUTORADIOBUTTON, BS_AUTOCHECKBOX]) {
        for v in [0, 0, 101 + i as i32] {
            a.push(v).unwrap();
        }
        a.push(esi).unwrap();
        for v in [20, 80, 10 + 30 * i as i32, 10] {
            a.push(v).unwrap();
        }
        a.push(WS_CHILD_VISIBLE | WS_GROUP | kind).unwrap();
        a.push(0).unwrap();
        a.push(at as i32).unwrap();
        a.push(0).unwrap();
        a.call(create).unwrap();
        a.mov(handle(i), eax).unwrap();
    }
    let tell = |a: &mut CodeAssembler, i: u32, message: i32, w: i32| {
        a.push(0).unwrap();
        a.push(w).unwrap();
        a.push(message).unwrap();
        a.push(handle(i)).unwrap();
        a.call(send).unwrap();
    };
    tell(&mut a, 1, BM_SETCHECK, 1);
    a.xor(ebx, ebx).unwrap();
    for step in 0..4 {
        if step < 3 {
            a.push(handle(step)).unwrap();
            a.call(set_focus).unwrap();
        } else {
            tell(&mut a, 0, WM_LBUTTONDOWN, MK_LBUTTON);
        }
        a.mov(eax, commands).unwrap();
        a.shl(eax, 2 * step as i32).unwrap();
        a.or(ebx, eax).unwrap();
    }
    a.push(ebx).unwrap();
    a.call(exit).unwrap();

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(code_rva);
    b.build()
}

/// A radio button that isn't checked tells its parent of a click when it
/// gets the focus, except from a mouse press
/// (`fixtures/probe-dialog-arrows`, radio.c). A program with
/// BS_RADIOBUTTONs learns from it which one an arrow key chose.
#[test]
fn an_unchecked_radio_button_sends_a_click_on_getting_the_focus() {
    let code = run("radio_focus", radio_program());
    assert_eq!(code, 0b01_01_01_01, "{code:08b}");
}

/// A check box and a push button in a window. The exit code has a bit for
/// each thing that holds: the focus draws on the check box's label, a
/// check leaves the drawing as it is, and the focus going to the other one
/// takes it away.
fn focus_program() -> Vec<u8> {
    let mut data = vec![0u8; 0x60];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let user = [
        "CreateWindowExA",
        "SendMessageA",
        "SetFocus",
        "UpdateWindow",
        "GetDC",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
            ("GDI32.DLL", &[Imp::Name("GetPixel")]),
        ])
        .concat();
    let [exit, create, send, set_focus, update, get_dc, get_pixel] =
        [0, 1, 2, 3, 4, 5, 6].map(|i| dword_ptr(iat[i] as u64));
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let handle = |i: u32| dword_ptr((at + HANDLES + 4 * i) as u64);
    // The sums of the label's pixels after each step.
    let sum = |i: u32| dword_ptr((at + COMMANDS + 4 * i) as u64);

    let mut a = CodeAssembler::new(32).unwrap();
    for v in [0, 0, 0, 0, 200, 200, 0, 0, WS_POPUP_VISIBLE, 0] {
        a.push(v).unwrap();
    }
    a.push(at as i32).unwrap();
    a.push(0).unwrap();
    a.call(create).unwrap();
    a.mov(esi, eax).unwrap();
    for (i, kind) in (0..).zip([BS_AUTOCHECKBOX, 0]) {
        for v in [0, 0, 101 + i as i32] {
            a.push(v).unwrap();
        }
        a.push(esi).unwrap();
        for v in [24, 100, 10 + 30 * i as i32, 10] {
            a.push(v).unwrap();
        }
        a.push(WS_CHILD_VISIBLE | WS_GROUP | kind).unwrap();
        a.push(at as i32).unwrap();
        a.push(at as i32).unwrap();
        a.push(0).unwrap();
        a.call(create).unwrap();
        a.mov(handle(i), eax).unwrap();
        a.push(eax).unwrap();
        a.call(update).unwrap();
    }
    a.push(handle(0)).unwrap();
    a.call(get_dc).unwrap();
    a.mov(ebx, eax).unwrap();
    for step in 0..4 {
        match step {
            0 | 1 | 3 => {
                a.push(handle(1 - step % 2 + (step / 3))).unwrap();
                a.call(set_focus).unwrap();
            }
            _ => {
                for v in [0, 1, BM_SETCHECK] {
                    a.push(v).unwrap();
                }
                a.push(handle(0)).unwrap();
                a.call(send).unwrap();
            }
        }
        a.push(handle(0)).unwrap();
        a.call(update).unwrap();
        // The pixels right of the check box, from 16 to 99 by 0 to 23.
        a.mov(edi, 23).unwrap();
        let mut row = a.create_label();
        let mut pixel = a.create_label();
        a.set_label(&mut row).unwrap();
        a.mov(esi, 99).unwrap();
        a.set_label(&mut pixel).unwrap();
        for v in [edi, esi, ebx] {
            a.push(v).unwrap();
        }
        a.call(get_pixel).unwrap();
        a.add(sum(step), eax).unwrap();
        a.dec(esi).unwrap();
        a.cmp(esi, 16).unwrap();
        a.jge(pixel).unwrap();
        a.dec(edi).unwrap();
        a.jns(row).unwrap();
    }
    a.xor(ebx, ebx).unwrap();
    let mut same = a.create_label();
    a.mov(eax, sum(1)).unwrap();
    a.cmp(eax, sum(0)).unwrap();
    a.je(same).unwrap();
    a.or(ebx, 1).unwrap();
    a.set_label(&mut same).unwrap();
    for (bit, x, y) in [(2, 2, 1), (4, 3, 0)] {
        let mut differs = a.create_label();
        a.mov(eax, sum(x)).unwrap();
        a.cmp(eax, sum(y)).unwrap();
        a.jne(differs).unwrap();
        a.or(ebx, bit).unwrap();
        a.set_label(&mut differs).unwrap();
        a.nop().unwrap();
    }
    a.push(ebx).unwrap();
    a.call(exit).unwrap();

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(code_rva);
    b.build()
}

/// The focus rectangle of a check box or a radio button stays when its
/// check changes, and goes with the focus (`fixtures/probe-dialog-arrows`,
/// focusr.c). The rectangle inverts, so drawing it once too often takes it
/// away.
#[test]
fn a_change_of_the_check_leaves_the_focus_rectangle() {
    let code = run("focus_rectangle", focus_program());
    assert_eq!(code, 0b111, "{code:03b}");
}

/// A dialog with the push buttons 6 and 7 and no default one.
fn two_buttons() -> Vec<u8> {
    let words = |t: &mut Vec<u8>, w: &[u16]| t.extend(w.iter().flat_map(|w| w.to_le_bytes()));
    let mut t = Vec::new();
    t.extend(WS_POPUP_VISIBLE.to_le_bytes());
    // No extended style, two items, the size, and no menu, class or title.
    words(&mut t, &[0, 0, 2, 0, 0, 100, 60, 0, 0, 0]);
    for (y, id) in [(5, 6), (30, 7)] {
        t.resize(t.len().next_multiple_of(4), 0);
        t.extend((WS_CHILD_VISIBLE | WS_TABSTOP).to_le_bytes());
        // 0x80 is the button class. No text and no data.
        words(&mut t, &[0, 0, 5, y, 60, 18, id, 0xFFFF, 0x80, 0, 0]);
    }
    t
}

/// Shows the dialog three times and presses Enter on its first button. Its
/// WM_INITDIALOG returns FALSE, then TRUE, then TRUE in a dialog with
/// DS_CONTROL, and it ends with the id of the WM_COMMAND. The exit code
/// has three bits for each id, the first one highest.
fn first_button_program() -> Vec<u8> {
    const WM_INITDIALOG: i32 = 0x110;
    const VK_RETURN: i32 = 0xD;
    let mut b = Builder::exe(BASE);
    let user = [
        "DialogBoxIndirectParamA",
        "EndDialog",
        "GetDlgItem",
        "PostMessageA",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
        ])
        .concat();
    let [exit, dialog_box, end, item, post] = [0, 1, 2, 3, 4].map(|i| dword_ptr(iat[i] as u64));
    // The template, and the same with DS_CONTROL.
    let mut data = two_buttons();
    data.resize(data.len().next_multiple_of(4), 0);
    let control = data.len() as u32;
    data.extend(two_buttons());
    data[control as usize + 1] |= 0x04;
    let template = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ,
        );

    let mut a = CodeAssembler::new(32).unwrap();
    let mut made = a.create_label();
    let mut other = a.create_label();
    let mut command = a.create_label();
    // The call pushes the address of the dialog procedure, the code after
    // it.
    a.call(made).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_COMMAND).unwrap();
    a.je(command).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_INITDIALOG).unwrap();
    a.jne(other).unwrap();
    a.push(1).unwrap();
    a.push(VK_RETURN).unwrap();
    a.push(WM_KEYDOWN).unwrap();
    a.push(6).unwrap();
    a.push(dword_ptr(esp + 20)).unwrap();
    a.call(item).unwrap();
    a.push(eax).unwrap();
    a.call(post).unwrap();
    a.mov(eax, dword_ptr(esp + 16)).unwrap();
    a.ret_1(16).unwrap();
    a.set_label(&mut command).unwrap();
    a.movzx(eax, word_ptr(esp + 12)).unwrap();
    a.push(eax).unwrap();
    a.push(dword_ptr(esp + 8)).unwrap();
    a.call(end).unwrap();
    a.set_label(&mut other).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(16).unwrap();
    a.set_label(&mut made).unwrap();
    a.pop(esi).unwrap();
    a.xor(ebx, ebx).unwrap();
    for (init, at) in [(0, 0), (1, 0), (1, control)] {
        a.push(init).unwrap();
        a.push(esi).unwrap();
        a.push(0).unwrap();
        a.push((template + at) as i32).unwrap();
        a.push(BASE as i32).unwrap();
        a.call(dialog_box).unwrap();
        a.shl(ebx, 3).unwrap();
        a.or(ebx, eax).unwrap();
    }
    a.push(ebx).unwrap();
    a.call(exit).unwrap();

    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_READ | pe::SCN_EXECUTE,
    );
    b.entry(code_rva);
    b.build()
}

/// Enter presses the push button that has the focus as a dialog opens,
/// also when the template has no default button, if WM_INITDIALOG returned
/// TRUE and the dialog has no DS_CONTROL
/// (fixtures/probe-dialog-default-button). The uninstaller of Emergency:
/// Fighters for Life left the game's folder there, since it got IDOK in
/// place of its Yes button's id.
#[test]
fn enter_presses_the_first_push_button_of_a_new_dialog() {
    let code = run("dialog_first_button", first_button_program());
    assert_eq!(code, 0o161, "{code:03o}");
}
