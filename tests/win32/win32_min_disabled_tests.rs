//! Minimized borderless WS_POPUP caption painting, minimized enabled
//! activation fallback, GetLastActivePopup tracking, and shell restore
//! of a minimized disabled owner with a hidden modal popup, against
//! Windows 98 SE (fixtures/probe-min-disabled, #4293, #3520).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

type Asm = Result<(), IcedError>;

const KERNEL32: &[&str] = &["ExitProcess"];
const GDI32: &[&str] = &["GetPixel"];
const USER32: &[&str] = &[
    "RegisterClassA",
    "CreateWindowExA",
    "DestroyWindow",
    "DefWindowProcA",
    "ShowWindow",
    "EnableWindow",
    "SetActiveWindow",
    "SetForegroundWindow",
    "GetActiveWindow",
    "GetForegroundWindow",
    "GetLastActivePopup",
    "IsIconic",
    "IsWindowVisible",
    "GetWindowRect",
    "SendMessageA",
    "PeekMessageA",
    "DispatchMessageA",
    "SetCursorPos",
    "mouse_event",
    "GetDC",
    "ReleaseDC",
];

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;

const SW_SHOWMINNOACTIVE: u32 = 7;
const SW_RESTORE: u32 = 9;

const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
const WM_SYSCOMMAND: u32 = 0x0112;
const HTCAPTION: u32 = 2;
const SC_RESTORE: u32 = 0xF120;

const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const PM_REMOVE: u32 = 1;

// Data layout offsets.
const NAME: u32 = 0x00;
const TITLE: u32 = 0x10;
const CLASS: u32 = 0x20;
const OWNER: u32 = 0x60;
const DLG: u32 = 0x64;
const OTHER: u32 = 0x68;
const RECT_BUF: u32 = 0x70;
const MSG_BUF: u32 = 0x90;

// Result bitmask flags.
const P2A_MIN_ENABLED_ACTIVATE: u32 = 1 << 0;
const P2B_MIN_DISABLED_LAP: u32 = 1 << 1;
const P3AB_DEFWND_IGNORES_DISABLED: u32 = 1 << 2;
const P3D_SHOWWINDOW_RESTORES: u32 = 1 << 3;
const MIN_BARE_POPUP_PAINTED: u32 = 1 << 4;
const DBLCLK_RESTORES_DISABLED_OWNER: u32 = 1 << 5;
const DBLCLK_NO_POPUP_STAYS_MINIMIZED: u32 = 1 << 6;
const DBLCLK_DISABLED_POPUP_STAYS_MINIMIZED: u32 = 1 << 7;

fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[NAME as usize..][..10].copy_from_slice(b"MinDisPrb\0");
    data[TITLE as usize..][..12].copy_from_slice(b"Air Warrior\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (k32, g32, u32_) = (list(KERNEL32), list(GDI32), list(USER32));
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &k32),
            ("GDI32.DLL", &g32),
            ("USER32.DLL", &u32_),
        ])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let import = |name: &str| {
        let names = [KERNEL32, GDI32, USER32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);
    let code_rva = b.next_rva();
    let start = BASE + code_rva;

    // Minimal window procedure: DefWindowProcA.
    let mut a = CodeAssembler::new(32).unwrap();
    a.jmp(import("DefWindowProcA")).unwrap();
    let mut code = a.assemble(start as u64).unwrap();
    let main = start + code.len() as u32;

    let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| -> Asm {
        for &v in args.iter().rev() {
            a.push(v as i32)?;
        }
        a.call(import(name))
    };

    let drain = |a: &mut CodeAssembler, limit: i32| -> Asm {
        let mut loop_lbl = a.create_label();
        let mut done_lbl = a.create_label();
        a.mov(esi, limit)?;
        a.set_label(&mut loop_lbl)?;
        a.test(esi, esi)?;
        a.jle(done_lbl)?;
        call(a, "PeekMessageA", &[at + MSG_BUF, 0, 0, 0, PM_REMOVE])?;
        a.test(eax, eax)?;
        a.je(done_lbl)?;
        call(a, "DispatchMessageA", &[at + MSG_BUF])?;
        a.dec(esi)?;
        a.jmp(loop_lbl)?;
        a.set_label(&mut done_lbl)
    };

    // Helper: double-click the center of OWNER's current window rect.
    let dblclk_owner = |a: &mut CodeAssembler| -> Asm {
        a.push((at + RECT_BUF) as i32)?;
        a.push(var(OWNER))?;
        a.call(import("GetWindowRect"))?;
        a.mov(eax, var(RECT_BUF))?;
        a.add(eax, var(RECT_BUF + 8))?;
        a.sar(eax, 1)?;
        a.mov(ecx, var(RECT_BUF + 4))?;
        a.add(ecx, var(RECT_BUF + 12))?;
        a.sar(ecx, 1)?;
        a.push(ecx)?;
        a.push(eax)?;
        a.call(import("SetCursorPos"))?;
        for _ in 0..2 {
            call(a, "mouse_event", &[MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0])?;
            call(a, "mouse_event", &[MOUSEEVENTF_LEFTUP, 0, 0, 0, 0])?;
        }
        drain(a, 30)
    };

    let body = |a: &mut CodeAssembler| -> Asm {
        a.xor(ebx, ebx)?;
        a.mov(var(CLASS + 4), start as i32)?;
        a.mov(var(CLASS + 16), BASE as i32)?;
        a.mov(var(CLASS + 24), 6)?;
        a.mov(var(CLASS + 36), (at + NAME) as i32)?;
        call(a, "RegisterClassA", &[at + CLASS])?;

        // --- P2a: Destroying OTHER activates minimized enabled OWNER ---
        call(
            a,
            "CreateWindowExA",
            &[
                0,
                at + NAME,
                at + TITLE,
                WS_POPUP | WS_VISIBLE,
                50,
                50,
                300,
                200,
                0,
                0,
                BASE,
                0,
            ],
        )?;
        a.mov(var(OWNER), eax)?;
        call(
            a,
            "CreateWindowExA",
            &[
                0,
                at + NAME,
                at + NAME,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                200,
                150,
                0,
                0,
                BASE,
                0,
            ],
        )?;
        a.mov(var(OTHER), eax)?;
        a.push(var(OTHER))?;
        a.call(import("SetForegroundWindow"))?;
        drain(a, 20)?;
        a.push(SW_SHOWMINNOACTIVE as i32)?;
        a.push(var(OWNER))?;
        a.call(import("ShowWindow"))?;
        drain(a, 20)?;
        a.push(var(OTHER))?;
        a.call(import("DestroyWindow"))?;
        drain(a, 20)?;
        {
            let mut fail = a.create_label();
            a.call(import("GetActiveWindow"))?;
            a.cmp(eax, var(OWNER))?;
            a.jne(fail)?;
            a.call(import("GetForegroundWindow"))?;
            a.cmp(eax, var(OWNER))?;
            a.jne(fail)?;
            a.or(ebx, P2A_MIN_ENABLED_ACTIVATE as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- Minimized bare WS_POPUP paints a non-black title bar ---
        a.push((at + RECT_BUF) as i32)?;
        a.push(var(OWNER))?;
        a.call(import("GetWindowRect"))?;
        call(a, "GetDC", &[0])?;
        a.mov(edi, eax)?;
        // Check a pixel in the middle of the caption bar (left + 120, top + 12).
        a.mov(ecx, var(RECT_BUF + 4))?;
        a.add(ecx, 12)?;
        a.mov(edx, var(RECT_BUF))?;
        a.add(edx, 120)?;
        a.push(ecx)?;
        a.push(edx)?;
        a.push(edi)?;
        a.call(import("GetPixel"))?;
        a.push(eax)?;
        a.push(edi)?;
        a.push(0)?;
        a.call(import("ReleaseDC"))?;
        a.pop(eax)?;
        {
            let mut fail = a.create_label();
            a.test(eax, eax)?;
            a.je(fail)?;
            a.cmp(eax, -1)?;
            a.je(fail)?;
            a.or(ebx, MIN_BARE_POPUP_PAINTED as i32)?;
            a.set_label(&mut fail)?;
        }
        a.push(var(OWNER))?;
        a.call(import("DestroyWindow"))?;
        drain(a, 20)?;

        // --- P2b: Minimized disabled OWNER + hidden DLG ---
        call(
            a,
            "CreateWindowExA",
            &[
                0,
                at + NAME,
                at + TITLE,
                WS_POPUP | WS_VISIBLE,
                50,
                50,
                300,
                200,
                0,
                0,
                BASE,
                0,
            ],
        )?;
        a.mov(var(OWNER), eax)?;
        // Owned DLG
        for v in [
            0,
            BASE,
            0,
            0,
            120,
            200,
            120,
            120,
            WS_POPUP | WS_CAPTION | WS_VISIBLE,
            at + NAME,
            at + NAME,
            0,
        ] {
            a.push(v as i32)?;
        }
        a.mov(eax, var(OWNER))?;
        a.mov(dword_ptr(esp + 32), eax)?;
        a.call(import("CreateWindowExA"))?;
        a.mov(var(DLG), eax)?;
        a.push(0)?;
        a.push(var(OWNER))?;
        a.call(import("EnableWindow"))?;
        a.push(var(DLG))?;
        a.call(import("SetActiveWindow"))?;
        call(
            a,
            "CreateWindowExA",
            &[
                0,
                at + NAME,
                at + NAME,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                200,
                100,
                200,
                150,
                0,
                0,
                BASE,
                0,
            ],
        )?;
        a.mov(var(OTHER), eax)?;
        a.push(var(OTHER))?;
        a.call(import("SetForegroundWindow"))?;
        drain(a, 20)?;
        a.push(SW_SHOWMINNOACTIVE as i32)?;
        a.push(var(OWNER))?;
        a.call(import("ShowWindow"))?;
        drain(a, 20)?;
        a.push(var(OTHER))?;
        a.call(import("DestroyWindow"))?;
        drain(a, 20)?;
        {
            let mut fail = a.create_label();
            a.call(import("GetActiveWindow"))?;
            a.test(eax, eax)?;
            a.jne(fail)?;
            a.call(import("GetForegroundWindow"))?;
            a.test(eax, eax)?;
            a.jne(fail)?;
            a.push(var(OWNER))?;
            a.call(import("GetLastActivePopup"))?;
            a.cmp(eax, var(DLG))?;
            a.jne(fail)?;
            a.or(ebx, P2B_MIN_DISABLED_LAP as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- P3a/P3b: DefWindowProc ignores SC_RESTORE & WM_NCLBUTTONDBLCLK on disabled ---
        a.push(0)?;
        a.push(SC_RESTORE as i32)?;
        a.push(WM_SYSCOMMAND as i32)?;
        a.push(var(OWNER))?;
        a.call(import("SendMessageA"))?;
        a.push(0)?;
        a.push(HTCAPTION as i32)?;
        a.push(WM_NCLBUTTONDBLCLK as i32)?;
        a.push(var(OWNER))?;
        a.call(import("SendMessageA"))?;
        drain(a, 20)?;
        {
            let mut fail = a.create_label();
            a.push(var(OWNER))?;
            a.call(import("IsIconic"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.push(var(DLG))?;
            a.call(import("IsWindowVisible"))?;
            a.test(eax, eax)?;
            a.jne(fail)?;
            a.or(ebx, P3AB_DEFWND_IGNORES_DISABLED as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- Double-clicking minimized disabled OWNER with hidden modal DLG restores both ---
        dblclk_owner(a)?;
        {
            let mut fail = a.create_label();
            a.push(var(OWNER))?;
            a.call(import("IsIconic"))?;
            a.test(eax, eax)?;
            a.jne(fail)?;
            a.push(var(DLG))?;
            a.call(import("IsWindowVisible"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.or(ebx, DBLCLK_RESTORES_DISABLED_OWNER as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- P3d: ShowWindow(OWNER, SW_RESTORE) restores OWNER, shows DLG, resets lap from DLG to OWNER ---
        a.push(var(DLG))?;
        a.call(import("SetActiveWindow"))?;
        drain(a, 10)?;
        a.push(SW_SHOWMINNOACTIVE as i32)?;
        a.push(var(OWNER))?;
        a.call(import("ShowWindow"))?;
        drain(a, 20)?;
        {
            let mut fail = a.create_label();
            a.push(var(OWNER))?;
            a.call(import("GetLastActivePopup"))?;
            a.cmp(eax, var(DLG))?;
            a.jne(fail)?;
            a.push(SW_RESTORE as i32)?;
            a.push(var(OWNER))?;
            a.call(import("ShowWindow"))?;
            drain(a, 20)?;
            a.push(var(OWNER))?;
            a.call(import("IsIconic"))?;
            a.test(eax, eax)?;
            a.jne(fail)?;
            a.push(var(DLG))?;
            a.call(import("IsWindowVisible"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.push(var(OWNER))?;
            a.call(import("GetLastActivePopup"))?;
            a.cmp(eax, var(OWNER))?;
            a.jne(fail)?;
            a.or(ebx, P3D_SHOWWINDOW_RESTORES as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- Double-clicking a minimized disabled window whose owned popup is disabled stays minimized ---
        a.push(0)?;
        a.push(var(DLG))?;
        a.call(import("EnableWindow"))?;
        a.push(SW_SHOWMINNOACTIVE as i32)?;
        a.push(var(OWNER))?;
        a.call(import("ShowWindow"))?;
        drain(a, 20)?;
        dblclk_owner(a)?;
        {
            let mut fail = a.create_label();
            a.push(var(OWNER))?;
            a.call(import("IsIconic"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.or(ebx, DBLCLK_DISABLED_POPUP_STAYS_MINIMIZED as i32)?;
            a.set_label(&mut fail)?;
        }

        // --- Double-clicking a minimized disabled window with NO owned popup leaves it minimized ---
        a.push(var(DLG))?;
        a.call(import("DestroyWindow"))?;
        drain(a, 20)?;
        a.push(SW_SHOWMINNOACTIVE as i32)?;
        a.push(var(OWNER))?;
        a.call(import("ShowWindow"))?;
        drain(a, 20)?;
        dblclk_owner(a)?;
        {
            let mut fail = a.create_label();
            a.push(var(OWNER))?;
            a.call(import("IsIconic"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.or(ebx, DBLCLK_NO_POPUP_STAYS_MINIMIZED as i32)?;
            a.set_label(&mut fail)?;
        }

        a.push(var(OWNER))?;
        a.call(import("DestroyWindow"))?;
        drain(a, 20)?;

        a.push(ebx)?;
        a.call(import("ExitProcess"))
    };

    let mut a = CodeAssembler::new(32).unwrap();
    body(&mut a).unwrap();
    code.extend(a.assemble(main as u64).unwrap());
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(main - BASE);
    b.build()
}

fn run(test: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_min_disabled").join(test);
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
            crate::assert_ended_by_itself(&cpu);
            return cpu.errorlevel;
        }
    }
    panic!("the program didn't end");
}

#[test]
fn minimized_disabled_owner_activation_restore_and_caption_match_win98() {
    let all = P2A_MIN_ENABLED_ACTIVATE
        | P2B_MIN_DISABLED_LAP
        | P3AB_DEFWND_IGNORES_DISABLED
        | P3D_SHOWWINDOW_RESTORES
        | MIN_BARE_POPUP_PAINTED
        | DBLCLK_RESTORES_DISABLED_OWNER
        | DBLCLK_NO_POPUP_STAYS_MINIMIZED
        | DBLCLK_DISABLED_POPUP_STAYS_MINIMIZED;
    assert_eq!(run("min_disabled", program()) as u32, all);
}
