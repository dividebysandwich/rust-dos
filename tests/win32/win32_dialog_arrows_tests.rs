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
const VK_UP: i32 = 0x26;
const WS_POPUP_VISIBLE: i32 = 0x9000_0000u32 as i32;
const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
const WS_GROUP: i32 = 0x2_0000;
const BS_GROUPBOX: i32 = 7;
const BS_AUTORADIOBUTTON: i32 = 9;

/// Where the handles and the MSG are, after the class's name.
const HANDLES: u32 = 0x10;
const MSG: u32 = 0x30;

/// Two automatic radio buttons (0 and 1) in the window, and two (3 and 4)
/// in a group box (2) without WS_EX_CONTROLPARENT. The up key goes to 1,
/// which is checked, then to 4. The exit code's bits: the focus went to 0,
/// 0 is checked, 1 isn't, and the focus stayed on 4.
fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x60];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let user = [
        "CreateWindowExA",
        "SendMessageA",
        "SetFocus",
        "GetFocus",
        "IsDialogMessageA",
    ];
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            ("USER32.DLL", &user.map(Imp::Name)),
        ])
        .concat();
    let [exit, create, send, set_focus, get_focus, dialog] =
        [0, 1, 2, 3, 4, 5].map(|i| dword_ptr(iat[i] as u64));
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
        BS_AUTORADIOBUTTON,
    ];
    for (i, kind) in (0..).zip(kinds) {
        for v in [0, 0, 101 + i as i32] {
            a.push(v).unwrap();
        }
        if i > 2 {
            a.push(handle(2)).unwrap();
        } else {
            a.push(esi).unwrap();
        }
        for v in [20, 80, 10 + 30 * i as i32, 10] {
            a.push(v).unwrap();
        }
        a.push(WS_CHILD_VISIBLE | kind).unwrap();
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
    let up = |a: &mut CodeAssembler, i: u32| {
        a.push(handle(i)).unwrap();
        a.call(set_focus).unwrap();
        a.mov(eax, handle(i)).unwrap();
        a.mov(msg(0), eax).unwrap();
        a.mov(msg(1), WM_KEYDOWN).unwrap();
        a.mov(msg(2), VK_UP).unwrap();
        a.mov(msg(3), 1).unwrap();
        a.push((at + MSG) as i32).unwrap();
        a.push(esi).unwrap();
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
    up(&mut a, 1);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(0)).unwrap();
    bit(&mut a, 0);
    for (i, checked) in [(0, 1), (1, 0)] {
        tell(&mut a, i, BM_GETCHECK, 0);
        a.cmp(eax, checked).unwrap();
        bit(&mut a, 1 + i as i32);
    }
    up(&mut a, 4);
    a.call(get_focus).unwrap();
    a.cmp(eax, handle(4)).unwrap();
    bit(&mut a, 3);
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

#[test]
fn an_arrow_key_moves_the_focus_in_a_window_that_is_no_dialog() {
    let dir = PathBuf::from("target/test_win32_dialog_arrows");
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
            assert_eq!(cpu.errorlevel, 0b1111, "{:04b}", cpu.errorlevel);
            return;
        }
    }
    panic!("the program didn't end");
}
