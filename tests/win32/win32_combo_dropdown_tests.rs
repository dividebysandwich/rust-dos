//! What a combo box's owner finds in the notifications about its list, as
//! on Windows 98 SE (fixtures/probe-combo-dropdown): at CBN_DROPDOWN the
//! list isn't open yet, so the owner can resize the combo box as Borland's
//! VCL does, and it is still open at CBN_SELENDCANCEL. The resize closed
//! the list for the combo box but left it on the screen, where nothing
//! closed it (Space Empires III's ship design). A press of the mouse button
//! gives the combo box the capture once the list is open, also when the
//! owner hid the combo box. A combo box hidden while the button is held
//! closes its list with CBN_CLOSEUP and lets the capture go
//! (fixtures/probe-capture-hidden). The program is a PE file made with
//! rust-dos-pe's builder, its code assembled with iced. It sets a bit of
//! its exit code for each check that passes.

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
    "SetWindowPos",
    "FindWindowA",
    "IsWindowVisible",
    "GetCapture",
    "ShowWindow",
];

const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const CBS_DROPDOWNLIST: u32 = 3;
const WM_COMMAND: i32 = 0x111;
const WM_LBUTTONDOWN: i32 = 0x201;
const CB_SHOWDROPDOWN: u32 = 0x14F;
const CB_GETDROPPEDSTATE: u32 = 0x157;
const CBN_DROPDOWN: i32 = 7;
const CBN_CLOSEUP: i32 = 8;
const CBN_SELENDCANCEL: i32 = 10;
/// SetWindowPos's flags as the VCL gives them: hide the combo box, then
/// show it.
const HIDE: u32 = 0x9E;
const SHOW: u32 = 0x5F;

/// The data: a WNDCLASS, the two classes' names, and the checks' bits.
const CLASS: u32 = 0x00;
const OWNER: u32 = 0x40;
const COMBO: u32 = 0x50;
const BITS: u32 = 0x60;
const LIST: u32 = 0x70;

/// The bits of the exit code: the list isn't open at CBN_DROPDOWN; it is
/// once CB_SHOWDROPDOWN has returned; it still is at CBN_SELENDCANCEL; it
/// isn't at CBN_CLOSEUP, nor afterwards, when it isn't on the screen
/// either; the combo box has the capture after a press on its arrow; and
/// nothing has it once the combo box is hidden. CLOSED_UP is cleared before
/// that, so it is the hide's CBN_CLOSEUP too.
const NOT_YET: u32 = 1;
const OPEN: u32 = 2;
const STILL_OPEN: u32 = 4;
const CLOSED_UP: u32 = 8;
const CLOSED: u32 = 16;
const HIDDEN: u32 = 32;
const CAPTURED: u32 = 64;
const RELEASED: u32 = 128;

fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[OWNER as usize..][..6].copy_from_slice(b"owner\0");
    data[COMBO as usize..][..9].copy_from_slice(b"COMBOBOX\0");
    data[LIST as usize..][..10].copy_from_slice(b"ComboLBox\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &list(KERNEL32)),
            ("USER32.DLL", &list(USER32)),
        ])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let names = [KERNEL32, USER32].concat();
    let import = |name: &str| dword_ptr(iat[names.iter().position(|n| *n == name).unwrap()] as u64);
    let var = |o: u32| dword_ptr((at + o) as u64);
    // Set `bit` if the combo box in esi says that its list is `open`.
    let check = |a: &mut CodeAssembler, open: i32, bit: u32| -> Result<(), IcedError> {
        let mut no = a.create_label();
        for v in [0, 0, CB_GETDROPPEDSTATE] {
            a.push(v as i32)?;
        }
        a.push(esi)?;
        a.call(import("SendMessageA"))?;
        a.cmp(eax, open)?;
        a.jne(no)?;
        a.or(var(BITS), bit as i32)?;
        a.set_label(&mut no)
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut body = || -> Result<(), IcedError> {
        // The window procedure's address: that of a jump to it, which the
        // call leaves on the stack.
        let mut owner = a.create_label();
        let mut start = a.create_label();
        a.call(start)?;
        a.jmp(owner)?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(var(CLASS + 4), eax)?;
        a.mov(var(CLASS + 36), (at + OWNER) as i32)?;
        a.push((at + CLASS) as i32)?;
        a.call(import("RegisterClassA"))?;
        let style = WS_POPUP | WS_VISIBLE;
        for v in [0, 0, 0, 0, 200, 200, 0, 0, style, 0, at + OWNER, 0] {
            a.push(v as i32)?;
        }
        a.call(import("CreateWindowExA"))?;
        for v in [0, 0, 5] {
            a.push(v)?;
        }
        a.push(eax)?;
        let style = WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST;
        for v in [100, 120, 0, 0, style, 0, at + COMBO, 0] {
            a.push(v as i32)?;
        }
        a.call(import("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        for (show, open, bit) in [(1, 1, OPEN), (0, 0, CLOSED)] {
            for v in [0, show, CB_SHOWDROPDOWN] {
                a.push(v as i32)?;
            }
            a.push(esi)?;
            a.call(import("SendMessageA"))?;
            check(&mut a, open, bit)?;
        }
        a.push(0)?;
        a.push((at + LIST) as i32)?;
        a.call(import("FindWindowA"))?;
        a.push(eax)?;
        a.call(import("IsWindowVisible"))?;
        let mut shown = a.create_label();
        a.test(eax, eax)?;
        a.jne(shown)?;
        a.or(var(BITS), HIDDEN as i32)?;
        a.set_label(&mut shown)?;
        // The button goes down on the arrow, at 110, 10.
        for v in [10 << 16 | 110, 1, WM_LBUTTONDOWN] {
            a.push(v)?;
        }
        a.push(esi)?;
        a.call(import("SendMessageA"))?;
        a.call(import("GetCapture"))?;
        let mut other = a.create_label();
        a.cmp(eax, esi)?;
        a.jne(other)?;
        a.or(var(BITS), CAPTURED as i32)?;
        a.set_label(&mut other)?;
        a.and(var(BITS), !CLOSED_UP as i32)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(import("ShowWindow"))?;
        a.call(import("GetCapture"))?;
        let mut held = a.create_label();
        a.test(eax, eax)?;
        a.jne(held)?;
        a.or(var(BITS), RELEASED as i32)?;
        a.set_label(&mut held)?;
        a.push(var(BITS))?;
        a.call(import("ExitProcess"))?;

        // The owner's window procedure.
        a.set_label(&mut owner)?;
        let mut default = a.create_label();
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_COMMAND)?;
        a.jne(default)?;
        a.push(esi)?;
        a.push(ebx)?;
        a.mov(esi, dword_ptr(esp + 8 + 16))?;
        a.movzx(ebx, word_ptr(esp + 8 + 14))?;
        for (code, open, bit) in [
            (CBN_DROPDOWN, 0, NOT_YET),
            (CBN_SELENDCANCEL, 1, STILL_OPEN),
            (CBN_CLOSEUP, 0, CLOSED_UP),
        ] {
            let mut other = a.create_label();
            a.cmp(ebx, code)?;
            a.jne(other)?;
            check(&mut a, open, bit)?;
            if code == CBN_DROPDOWN {
                for (width, height, flags) in [(120, 120, HIDE), (0, 0, SHOW)] {
                    for v in [flags, height, width, 0, 0, 0] {
                        a.push(v as i32)?;
                    }
                    a.push(esi)?;
                    a.call(import("SetWindowPos"))?;
                }
            }
            a.jmp(done)?;
            a.set_label(&mut other)?;
        }
        // An instruction has one label, and the last `other` is here too.
        a.nop()?;
        a.set_label(&mut done)?;
        a.pop(ebx)?;
        a.pop(esi)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut default)?;
        a.jmp(import("DefWindowProcA"))
    };
    body().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

#[test]
fn a_combo_boxs_list_opens_after_cbn_dropdown_and_closes_after_cbn_selendcancel() {
    let dir = PathBuf::from("target/test_win32_combo_dropdown");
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
            let all = NOT_YET
                | OPEN
                | STILL_OPEN
                | CLOSED_UP
                | CLOSED
                | HIDDEN
                | CAPTURED
                | RELEASED;
            assert_eq!(cpu.errorlevel as u32, all, "{:#010b}", cpu.errorlevel);
            return;
        }
    }
    panic!("the program didn't end");
}
