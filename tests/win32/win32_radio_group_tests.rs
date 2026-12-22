//! What checks and unchecks an automatic radio button, as Windows 98 SE
//! has it (`fixtures/probe-radio-group`): BM_SETCHECK leaves the others of
//! the group alone, a click unchecks them. LEGO Island's CONFIG.EXE sets
//! three pairs of buttons in one run without WS_GROUP.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const BM_GETCHECK: i32 = 0xF0;
const BM_SETCHECK: i32 = 0xF1;
const BM_CLICK: i32 = 0xF5;
const WS_POPUP_VISIBLE: i32 = 0x9000_0000u32 as i32;
const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
const WS_GROUP: i32 = 0x2_0000;
const BS_RADIOBUTTON: i32 = 4;
const BS_AUTORADIOBUTTON: i32 = 9;
const KINDS: [i32; 4] = [
    BS_AUTORADIOBUTTON,
    BS_AUTORADIOBUTTON,
    BS_RADIOBUTTON,
    WS_GROUP | BS_AUTORADIOBUTTON,
];

/// Where the buttons' handles are, after the class's name.
const BUTTONS: u32 = 0x10;

/// Four radio buttons. The only WS_GROUP is the last one's, so the group
/// goes on from there to the first. The first three get BM_SETCHECK, then
/// the last a click. The exit code has a bit for each that is checked: 0
/// to 3 before the click, 4 to 7 after it.
fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x40];
    data[..7].copy_from_slice(b"Button\0");
    let mut b = Builder::exe(BASE);
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
            (
                "USER32.DLL",
                &[Imp::Name("CreateWindowExA"), Imp::Name("SendMessageA")],
            ),
        ])
        .concat();
    let [exit, create, send] = [0, 1, 2].map(|i| dword_ptr(iat[i] as u64));
    let at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let button = |i: u32| dword_ptr((at + BUTTONS + 4 * i) as u64);

    let mut a = CodeAssembler::new(32).unwrap();
    // The parent is a button too, which needs no class of the program's.
    for v in [0, 0, 0, 0, 200, 200, 0, 0, WS_POPUP_VISIBLE, 0] {
        a.push(v).unwrap();
    }
    a.push(at as i32).unwrap();
    a.push(0).unwrap();
    a.call(create).unwrap();
    a.mov(esi, eax).unwrap();
    for (i, kind) in (0..).zip(KINDS) {
        for v in [0, 0, 101 + i as i32] {
            a.push(v).unwrap();
        }
        a.push(esi).unwrap();
        for v in [20, 80, 10 + 30 * i as i32, 10] {
            a.push(v).unwrap();
        }
        a.push(WS_CHILD_VISIBLE | kind).unwrap();
        a.push(0).unwrap();
        a.push(at as i32).unwrap();
        a.push(0).unwrap();
        a.call(create).unwrap();
        a.mov(button(i), eax).unwrap();
    }
    let tell = |a: &mut CodeAssembler, i: u32, message: i32, w: i32| {
        a.push(0).unwrap();
        a.push(w).unwrap();
        a.push(message).unwrap();
        a.push(button(i)).unwrap();
        a.call(send).unwrap();
    };
    a.xor(ebx, ebx).unwrap();
    tell(&mut a, 0, BM_SETCHECK, 1);
    tell(&mut a, 1, BM_SETCHECK, 1);
    tell(&mut a, 2, BM_SETCHECK, 1);
    for bit in 0..8 {
        if bit == 4 {
            tell(&mut a, 3, BM_CLICK, 0);
        }
        tell(&mut a, bit % 4, BM_GETCHECK, 0);
        a.shl(eax, bit).unwrap();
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

#[test]
fn only_a_click_unchecks_the_other_radio_buttons() {
    let dir = PathBuf::from("target/test_win32_radio_group");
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
            let (set, clicked) = (cpu.errorlevel & 15, cpu.errorlevel >> 4);
            assert_eq!((set, clicked), (0b0111, 0b1000), "set, then clicked");
            return;
        }
    }
    panic!("the program didn't end");
}
