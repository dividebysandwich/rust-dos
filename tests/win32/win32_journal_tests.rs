//! A journal playback hook (WH_JOURNALPLAYBACK) gives the system its
//! keys: GetMessage asks it for an event with HC_GETNEXT, waits for the
//! time it returns and asks again, plays the event as the keyboard's
//! message and calls it with HC_SKIP before the program gets the
//! message, as Windows 98 SE does (fixtures/probe-journal-playback).
//! Visual Basic 3's SendKeys types through such a hook (Mordor: The
//! Depths of Dejenol, #3894). The program is a PE file made with
//! rust-dos-pe's builder, its code assembled with iced. It sets a bit of
//! its exit code for each check that passes.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

type Asm = Result<(), IcedError>;

const KERNEL32: &[&str] = &["GetModuleHandleA", "ExitProcess"];
const USER32: &[&str] = &[
    "CreateWindowExA",
    "SetForegroundWindow",
    "SetFocus",
    "SetWindowsHookExA",
    "UnhookWindowsHookEx",
    "GetMessageA",
    "DispatchMessageA",
];

const WH_JOURNALPLAYBACK: u32 = 1;
const HC_GETNEXT: u32 = 1;
const HC_SKIP: u32 = 2;
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WS_POPUP_VISIBLE: u32 = 0x9000_0000;

/// The program's data: the class's name, the MSG, the hook, the events
/// skipped, the times the first event was asked for, the window, the
/// messages taken, and the events skipped as the key went down.
const STATIC: u32 = 0x00;
const MSG: u32 = 0x10;
const HOOK: u32 = 0x30;
const SKIPPED: u32 = 0x34;
const ASKED: u32 = 0x38;
const WINDOW: u32 = 0x3C;
const TAKEN: u32 = 0x40;

/// The bits of the exit code: the key's message has 'A' as its wParam,
/// and 001E0001h (scan code 1Eh, a repeat count of 1) as its lParam; the
/// release's lParam is C01E0001h; HC_SKIP came before the program got the
/// key's message; the first event was asked for twice, before and after
/// its wait.
const KEY: u32 = 1;
const KEY_LPARAM: u32 = 2;
const RELEASE_LPARAM: u32 = 4;
const SKIP_FIRST: u32 = 8;
const ASKED_AGAIN: u32 = 16;

/// The hook's procedure: for HC_GETNEXT, the event `SKIPPED` says,
/// WM_KEYDOWN and then WM_KEYUP of 'A' (paramL 1E41h: the virtual key
/// and the scan code; paramH 1), with a wait of 30 ms the first time the
/// first is asked for; for HC_SKIP, the next event, and after the second
/// it takes itself away.
fn hook_proc(a: &mut CodeAssembler, at: u32, unhook: AsmMemoryOperand) -> Asm {
    let var = |o: u32| dword_ptr((at + o) as u64);
    let (mut skip, mut done, mut zero) = (a.create_label(), a.create_label(), a.create_label());
    a.mov(eax, dword_ptr(esp + 4))?;
    a.cmp(eax, HC_GETNEXT as i32)?;
    a.jne(skip)?;
    a.mov(edx, dword_ptr(esp + 12))?;
    a.mov(ecx, var(SKIPPED))?;
    a.lea(eax, ptr(ecx + WM_KEYDOWN))?;
    a.mov(dword_ptr(edx), eax)?;
    a.mov(dword_ptr(edx + 4), 0x1E41)?;
    a.mov(dword_ptr(edx + 8), 1)?;
    a.mov(dword_ptr(edx + 12), 0)?;
    a.mov(dword_ptr(edx + 16), 0)?;
    a.xor(eax, eax)?;
    a.test(ecx, ecx)?;
    a.jne(done)?;
    a.inc(var(ASKED))?;
    a.cmp(var(ASKED), 1)?;
    a.jne(done)?;
    a.mov(eax, 30)?;
    a.set_label(&mut done)?;
    a.ret_1(12)?;
    a.set_label(&mut skip)?;
    a.cmp(eax, HC_SKIP as i32)?;
    a.jne(zero)?;
    a.inc(var(SKIPPED))?;
    a.cmp(var(SKIPPED), 2)?;
    a.jne(zero)?;
    a.push(var(HOOK))?;
    a.call(unhook)?;
    a.set_label(&mut zero)?;
    a.xor(eax, eax)?;
    a.ret_1(12)
}

/// The program: a window with the focus, the hook, and the messages the
/// hook plays, checked as they come; it ends after the release, or after
/// 300 messages.
fn program() -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[STATIC as usize..][..7].copy_from_slice(b"STATIC\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (kernel32, user32) = (list(KERNEL32), list(USER32));
    let iat = b
        .imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let names = [KERNEL32, USER32].concat();
    let import = |name: &str| {
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);

    let code_rva = b.next_rva();
    let proc_at = BASE + code_rva;
    let mut h = CodeAssembler::new(32).unwrap();
    hook_proc(&mut h, at, import("UnhookWindowsHookEx")).unwrap();
    let hook = h.assemble(proc_at as u64).unwrap();
    let main_at = proc_at + hook.len() as u32;

    let mut a = CodeAssembler::new(32).unwrap();
    let main = |a: &mut CodeAssembler| -> Asm {
        let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| -> Asm {
            for &v in args.iter().rev() {
                a.push(v as i32)?;
            }
            a.call(import(name))
        };
        a.xor(ebx, ebx)?;
        let window = [
            0,
            at + STATIC,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            100,
            100,
            0,
            0,
            0,
            0,
        ];
        call(a, "CreateWindowExA", &window)?;
        a.mov(var(WINDOW), eax)?;
        a.push(eax)?;
        a.call(import("SetForegroundWindow"))?;
        a.push(var(WINDOW))?;
        a.call(import("SetFocus"))?;
        call(a, "GetModuleHandleA", &[0])?;
        a.push(0)?;
        a.push(eax)?;
        a.push(proc_at as i32)?;
        a.push(WH_JOURNALPLAYBACK as i32)?;
        a.call(import("SetWindowsHookExA"))?;
        a.mov(var(HOOK), eax)?;
        let (mut again, mut not_down, mut other, mut end) = (
            a.create_label(),
            a.create_label(),
            a.create_label(),
            a.create_label(),
        );
        let check = |a: &mut CodeAssembler, bit: u32| -> Asm {
            let mut no = a.create_label();
            a.jne(no)?;
            a.or(ebx, bit as i32)?;
            a.set_label(&mut no)?;
            a.nop()
        };
        a.set_label(&mut again)?;
        a.inc(var(TAKEN))?;
        a.cmp(var(TAKEN), 300)?;
        a.ja(end)?;
        call(a, "GetMessageA", &[at + MSG, 0, 0, 0])?;
        a.cmp(var(MSG + 4), WM_KEYDOWN as i32)?;
        a.jne(not_down)?;
        a.cmp(var(MSG + 8), 0x41)?;
        check(a, KEY)?;
        a.cmp(var(MSG + 12), 0x001E_0001)?;
        check(a, KEY_LPARAM)?;
        a.cmp(var(SKIPPED), 1)?;
        check(a, SKIP_FIRST)?;
        a.set_label(&mut not_down)?;
        a.cmp(var(MSG + 4), WM_KEYUP as i32)?;
        a.jne(other)?;
        a.cmp(var(MSG + 12), 0xC01E_0001u32 as i32)?;
        check(a, RELEASE_LPARAM)?;
        a.cmp(var(ASKED), 2)?;
        check(a, ASKED_AGAIN)?;
        a.jmp(end)?;
        a.set_label(&mut other)?;
        call(a, "DispatchMessageA", &[at + MSG])?;
        a.jmp(again)?;
        a.set_label(&mut end)?;
        a.push(ebx)?;
        a.call(import("ExitProcess"))
    };
    main(&mut a).unwrap();
    let code = [hook, a.assemble(main_at as u64).unwrap()].concat();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(main_at - BASE);
    b.build()
}

/// Run `program` as T.EXE on the built-in Windows to its end: its exit
/// code.
fn run(test: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_journal").join(test);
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
fn a_journal_playback_hook_types_its_keys() {
    let all = KEY | KEY_LPARAM | RELEASE_LPARAM | SKIP_FIRST | ASKED_AGAIN;
    assert_eq!(run("types", program()) as u32, all);
}
