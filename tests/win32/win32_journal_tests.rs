//! A journal playback hook (WH_JOURNALPLAYBACK) gives the system its
//! keys: GetMessage asks it for an event with HC_GETNEXT, waits for the
//! time it returns and asks again, plays the event as the keyboard's
//! message and calls it with HC_SKIP before the program gets the
//! message, as Windows 98 SE does (fixtures/probe-journal-playback).
//! Visual Basic 3's SendKeys types through such a hook (Mordor: The
//! Depths of Dejenol, #3894). The programs are PE files made with
//! rust-dos-pe's builder, their code assembled with iced. Each sets a bit
//! of its exit code for each check that passes.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

type Asm = Result<(), IcedError>;

const KERNEL32: &[&str] = &[
    "GetModuleHandleA",
    "ExitProcess",
    "CreateThread",
    "GetCurrentThreadId",
];
const USER32: &[&str] = &[
    "CreateWindowExA",
    "SetForegroundWindow",
    "SetFocus",
    "SetWindowsHookExA",
    "SetWindowsHookA",
    "UnhookWindowsHookEx",
    "GetMessageA",
    "DispatchMessageA",
    "PostThreadMessageA",
];

const WH_JOURNALPLAYBACK: u32 = 1;
const HC_GETNEXT: u32 = 1;
const HC_SKIP: u32 = 2;
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_USER: u32 = 0x400;
const WS_POPUP_VISIBLE: u32 = 0x9000_0000;

/// The programs' data: the class's name, the MSG, the hook, the events
/// skipped, the times the first event was asked for, the window, the
/// messages taken, the id of the thread that sets the hook and that
/// thread's MSG.
const STATIC: u32 = 0x00;
const MSG: u32 = 0x10;
const HOOK: u32 = 0x30;
const SKIPPED: u32 = 0x34;
const ASKED: u32 = 0x38;
const WINDOW: u32 = 0x3C;
const TAKEN: u32 = 0x40;
const HOOK_TID: u32 = 0x44;
const HOOK_MSG: u32 = 0x50;

/// The bits of the exit code: the key's message has 'A' as its wParam,
/// and 001E0001h (scan code 1Eh, a repeat count of 1) as its lParam; the
/// release's lParam is C01E0001h; HC_SKIP came before the program got the
/// key's message, and the next event wasn't asked for before; the first
/// event was asked for twice, before and after its wait.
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

/// A part of a program's code: it assembles it, given the program's
/// image and the addresses of all of its parts.
type Part = dyn Fn(&Image, &mut CodeAssembler, &[u32]) -> Asm;

/// A program's image: the builder with its imports and data, and the
/// data's address.
struct Image {
    b: Builder,
    at: u32,
    iat: Vec<u32>,
}

impl Image {
    fn new() -> Image {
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
        Image { b, at, iat }
    }

    /// The slot of the import `name`.
    fn import(&self, name: &str) -> AsmMemoryOperand {
        let names = [KERNEL32, USER32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }

    /// The variable at `o` in the data.
    fn var(&self, o: u32) -> AsmMemoryOperand {
        dword_ptr((self.at + o) as u64)
    }

    /// Call `name` with `args`.
    fn call(&self, a: &mut CodeAssembler, name: &str, args: &[u32]) -> Asm {
        for &v in args.iter().rev() {
            a.push(v as i32)?;
        }
        a.call(self.import(name))
    }

    /// Make a window with the focus, its handle in `WINDOW`.
    fn window(&self, a: &mut CodeAssembler) -> Asm {
        let at = self.at;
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
        self.call(a, "CreateWindowExA", &window)?;
        a.mov(self.var(WINDOW), eax)?;
        a.push(eax)?;
        a.call(self.import("SetForegroundWindow"))?;
        a.push(self.var(WINDOW))?;
        a.call(self.import("SetFocus"))
    }

    /// The PE file with `parts` of code one after the other from the
    /// start of its code section, each made by a function given the
    /// addresses of all of them; the program starts at the last.
    fn build(mut self, parts: &[&Part]) -> Vec<u8> {
        let code_rva = self.b.next_rva();
        // Each part's size doesn't depend on the addresses it is given,
        // so a first pass with its own start gives them.
        let mut starts = Vec::new();
        let mut next = BASE + code_rva;
        for part in parts {
            let mut a = CodeAssembler::new(32).unwrap();
            part(&self, &mut a, &vec![next; parts.len()]).unwrap();
            starts.push(next);
            next += a.assemble(next as u64).unwrap().len() as u32;
        }
        let mut code = Vec::new();
        for (part, &start) in parts.iter().zip(&starts) {
            assert_eq!(BASE + code_rva + code.len() as u32, start);
            let mut a = CodeAssembler::new(32).unwrap();
            part(&self, &mut a, &starts).unwrap();
            code.extend(a.assemble(start as u64).unwrap());
        }
        assert_eq!(BASE + code_rva + code.len() as u32, next);
        let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
        assert_eq!(self.b.section(".text", &code, flags), code_rva);
        self.b.entry(starts[parts.len() - 1] - BASE);
        self.b.build()
    }
}

/// Take messages into `MSG` and check the key's, as they come: its
/// down's wParam and lParam, and that HC_SKIP of its down came before
/// it, then its release's lParam; it ends after the release, or after 300
/// messages, with the bits of the checks that passed in EBX.
fn take_keys(m: &Image, a: &mut CodeAssembler) -> Asm {
    let var = |o: u32| m.var(o);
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
    m.call(a, "GetMessageA", &[m.at + MSG, 0, 0, 0])?;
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
    m.call(a, "DispatchMessageA", &[m.at + MSG])?;
    a.jmp(again)?;
    a.set_label(&mut end)?;
    a.push(ebx)?;
    a.call(m.import("ExitProcess"))
}

/// The program: a window with the focus, the hook, and the messages the
/// hook plays, checked as they come.
fn program() -> Vec<u8> {
    let hook = |m: &Image, a: &mut CodeAssembler, _: &[u32]| {
        hook_proc(a, m.at, m.import("UnhookWindowsHookEx"))
    };
    let main = |m: &Image, a: &mut CodeAssembler, starts: &[u32]| -> Asm {
        a.xor(ebx, ebx)?;
        m.window(a)?;
        m.call(a, "GetModuleHandleA", &[0])?;
        a.push(0)?;
        a.push(eax)?;
        a.push(starts[0] as i32)?;
        a.push(WH_JOURNALPLAYBACK as i32)?;
        a.call(m.import("SetWindowsHookExA"))?;
        a.mov(m.var(HOOK), eax)?;
        take_keys(m, a)
    };
    Image::new().build(&[&hook, &main])
}

/// The program with two threads: the first sets the hook with
/// SetWindowsHookA, which only its own GetMessage calls, once the second
/// made a window with the focus and posted it WM_USER; the second takes
/// the keys the hook plays and checks them. The first only waits for
/// messages meanwhile, so the hook's next event comes only if its thread
/// goes on when the other took the last.
fn two_threads() -> Vec<u8> {
    let hook = |m: &Image, a: &mut CodeAssembler, _: &[u32]| {
        hook_proc(a, m.at, m.import("UnhookWindowsHookEx"))
    };
    let keys = |m: &Image, a: &mut CodeAssembler, _: &[u32]| -> Asm {
        a.xor(ebx, ebx)?;
        m.window(a)?;
        a.push(0)?;
        a.push(0)?;
        a.push(WM_USER as i32)?;
        a.push(m.var(HOOK_TID))?;
        a.call(m.import("PostThreadMessageA"))?;
        take_keys(m, a)
    };
    let main = |m: &Image, a: &mut CodeAssembler, starts: &[u32]| -> Asm {
        let mut again = a.create_label();
        a.call(m.import("GetCurrentThreadId"))?;
        a.mov(m.var(HOOK_TID), eax)?;
        m.call(a, "CreateThread", &[0, 0, starts[1], 0, 0, 0])?;
        a.set_label(&mut again)?;
        m.call(a, "GetMessageA", &[m.at + HOOK_MSG, 0, 0, 0])?;
        a.cmp(m.var(HOOK_MSG + 4), WM_USER as i32)?;
        a.jne(again)?;
        m.call(a, "SetWindowsHookA", &[WH_JOURNALPLAYBACK, starts[0]])?;
        a.mov(m.var(HOOK), eax)?;
        a.jmp(again)
    };
    Image::new().build(&[&hook, &keys, &main])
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
            crate::assert_ended_by_itself(&cpu);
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

/// A thread that sets the hook and only waits for messages plays the next
/// event once another thread took the last, as a Visual Basic program's
/// SendKeys types into another program's window.
#[test]
fn a_journal_playback_hook_types_into_another_thread() {
    let all = KEY | KEY_LPARAM | RELEASE_LPARAM | SKIP_FIRST | ASKED_AGAIN;
    assert_eq!(run("threads", two_threads()) as u32, all);
}
