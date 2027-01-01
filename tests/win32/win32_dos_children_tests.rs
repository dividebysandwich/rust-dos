//! Windows programs that a DOS program of the built-in Windows starts: a
//! batch file's commands, and a program's EXEC (src/win32/dosvm/
//! children.rs). What Windows 98 SE does with them is in
//! fixtures/probe-dos-starts-windows. Before they started, their DOS stub
//! ran, with exit code 1, so every test here failed.
//!
//! The programs of a test add lines to C:\LOG.TXT, whose order is the
//! order of what happened.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::savestate::machine as snapshot;
use rust_dos::video::{self, Frame, VideoMode};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::win16;

const BASE: u32 = 0x40_0000;

const KERNEL32: &[&str] = &[
    "CloseHandle",
    "CreateFileA",
    "CreatePipe",
    "CreateProcessA",
    "ExitProcess",
    "GetCommandLineA",
    "GetCurrentDirectoryA",
    "GetEnvironmentVariableA",
    "GetExitCodeProcess",
    "GetStdHandle",
    "GlobalMemoryStatus",
    "ReadFile",
    "SetFilePointer",
    "Sleep",
    "TerminateProcess",
    "WaitForSingleObject",
    "WinExec",
    "WriteFile",
    "lstrcatA",
    "lstrlenA",
];
const USER32: &[&str] = &["CreateWindowExA"];
const SHELL32: &[&str] = &["ShellExecuteA"];

/// A Win32 program that logs "<name> <command line>|<current directory>|
/// <PRB>", writes "out <name>" to its standard output, does what the
/// fields say, waits `ms`, logs "<name> ends" and ends with `code`.
#[derive(Clone, Copy)]
struct Program {
    name: char,
    console: bool,
    /// Read the standard input and log it.
    reads: bool,
    /// Show a window.
    window: bool,
    /// Start this command and wait for it, then log "<name> got " and its
    /// exit code's low byte as two digits.
    start: Option<&'static str>,
    /// Give that command this environment block.
    environment: Option<&'static str>,
    /// Start this command too, with WinExec.
    second: Option<&'static str>,
    /// Wait for the first command.
    waits: bool,
    /// Start it with ShellExecuteA, and don't wait for it.
    shell: bool,
    /// Give it a pipe as its standard output, and log what comes out of it
    /// once the command has ended.
    pipe: bool,
    /// End that command with TerminateProcess(9) after so many ms.
    kill_after: Option<i32>,
    /// Log "<name> free" after `ms` if GlobalMemoryStatus gives a megabyte of
    /// free memory or more.
    memory: bool,
    ms: i32,
    code: i32,
}

const CONSOLE: Program = Program {
    name: 'C',
    console: true,
    reads: false,
    window: false,
    start: None,
    environment: None,
    second: None,
    waits: true,
    shell: false,
    pipe: false,
    kill_after: None,
    memory: false,
    ms: 300,
    code: 5,
};
const GUI: Program = Program {
    name: 'G',
    console: false,
    ms: 1500,
    ..CONSOLE
};

/// The program that starts a test's DOS program, `command`, and waits.
fn starter(command: &'static str) -> Program {
    Program {
        name: 'T',
        console: false,
        start: Some(command),
        ms: 0,
        code: 0,
        ..CONSOLE
    }
}

impl Program {
    fn build(&self) -> Vec<u8> {
        const LOG: u32 = 0;
        const ENDS: u32 = 0x10;
        const OUT: u32 = 0x20;
        const GOT: u32 = 0x30;
        const VARIABLE: u32 = 0x40;
        const BAR: u32 = 0x48;
        const NEWLINE: u32 = 0x4C;
        const CLASS: u32 = 0x50;
        const DONE: u32 = 0x58;
        const PIPE: u32 = 0x5C;
        const STARTUP: u32 = 0x60;
        const INFO: u32 = 0xB0;
        const COMMAND: u32 = 0xC0;
        const NAME: u32 = 0x130;
        const TEXT: u32 = 0x140;
        const SOME: u32 = 0x340;
        const BLOCK: u32 = 0x540;
        const SECOND: u32 = 0x560;
        const FREE: u32 = 0x580;
        const STATUS: u32 = 0x590;
        let mut data = vec![0u8; 0x5B0];
        let mut put = |at: u32, text: &str| {
            data[at as usize..at as usize + text.len()].copy_from_slice(text.as_bytes());
        };
        put(LOG, "C:\\LOG.TXT");
        put(ENDS, &format!("{} ends\r\n", self.name));
        put(OUT, &format!("out {}\r\n", self.name));
        put(GOT, &format!("{} got __\r\n", self.name));
        put(FREE, &format!("{} free\r\n", self.name));
        put(VARIABLE, "PRB");
        put(BAR, "|");
        put(NEWLINE, "\r\n");
        put(CLASS, "STATIC");
        put(STARTUP, "D");
        put(COMMAND, self.start.unwrap_or(""));
        put(NAME, &format!("{} ", self.name));
        put(BLOCK, self.environment.unwrap_or(""));
        put(SECOND, self.second.unwrap_or(""));

        let mut b = Builder::exe(BASE);
        b.subsystem(match self.console {
            true => pe::SUBSYSTEM_CONSOLE,
            false => pe::SUBSYSTEM_GUI,
        });
        let names = |list: &[&'static str]| list.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
        let iat = b
            .imports(&[
                ("KERNEL32.DLL", names(KERNEL32).as_slice()),
                ("USER32.DLL", names(USER32).as_slice()),
                ("SHELL32.DLL", names(SHELL32).as_slice()),
            ])
            .concat();
        let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
        let at = BASE + b.section(".data", &data, flags);
        let code_rva = b.next_rva();
        let mut a = CodeAssembler::new(32).unwrap();
        let import = |name: &str| {
            let all = KERNEL32.iter().chain(USER32).chain(SHELL32);
            dword_ptr(iat[all.clone().position(|n| *n == name).unwrap()])
        };
        let call = |a: &mut CodeAssembler, name: &str, args: &[i32]| {
            for &arg in args.iter().rev() {
                a.push(arg).unwrap();
            }
            a.call(import(name)).unwrap();
        };
        let addr = |offset: u32| (at + offset) as i32;
        // Add the text at `offset` to the log.
        let log = |a: &mut CodeAssembler, offset: u32| {
            let open = [addr(LOG), 0x4000_0000, 3, 0, 4, 0x80, 0];
            call(a, "CreateFileA", &open);
            a.mov(esi, eax).unwrap();
            a.push(2).unwrap();
            a.push(0).unwrap();
            a.push(0).unwrap();
            a.push(esi).unwrap();
            a.call(import("SetFilePointer")).unwrap();
            call(a, "lstrlenA", &[addr(offset)]);
            a.push(0).unwrap();
            a.push(addr(DONE)).unwrap();
            a.push(eax).unwrap();
            a.push(addr(offset)).unwrap();
            a.push(esi).unwrap();
            a.call(import("WriteFile")).unwrap();
            a.push(esi).unwrap();
            a.call(import("CloseHandle")).unwrap();
        };
        let append = |a: &mut CodeAssembler, offset: u32| {
            call(a, "lstrcatA", &[addr(TEXT), addr(offset)]);
        };
        append(&mut a, NAME);
        call(&mut a, "GetCommandLineA", &[]);
        a.push(eax).unwrap();
        a.push(addr(TEXT)).unwrap();
        a.call(import("lstrcatA")).unwrap();
        append(&mut a, BAR);
        call(&mut a, "GetCurrentDirectoryA", &[0x100, addr(SOME)]);
        append(&mut a, SOME);
        append(&mut a, BAR);
        a.mov(byte_ptr(addr(SOME)), 0).unwrap();
        let variable = [addr(VARIABLE), addr(SOME), 0x100];
        call(&mut a, "GetEnvironmentVariableA", &variable);
        append(&mut a, SOME);
        append(&mut a, NEWLINE);
        log(&mut a, TEXT);

        call(&mut a, "GetStdHandle", &[-11]);
        a.push(0).unwrap();
        a.push(addr(DONE)).unwrap();
        a.push(7).unwrap();
        a.push(addr(OUT)).unwrap();
        a.push(eax).unwrap();
        a.call(import("WriteFile")).unwrap();
        if self.reads {
            call(&mut a, "GetStdHandle", &[-10]);
            a.push(0).unwrap();
            a.push(addr(DONE)).unwrap();
            a.push(0x40).unwrap();
            a.push(addr(TEXT)).unwrap();
            a.push(eax).unwrap();
            a.call(import("ReadFile")).unwrap();
            a.mov(eax, dword_ptr(addr(DONE))).unwrap();
            a.mov(byte_ptr(eax + addr(TEXT)), 0).unwrap();
            log(&mut a, TEXT);
        }
        if self.window {
            let shown = 0x10CF_0000;
            let window = [0, addr(CLASS), addr(CLASS), shown, 9, 9, 99, 99, 0, 0, 0, 0];
            call(&mut a, "CreateWindowExA", &window);
        }
        if self.shell {
            call(&mut a, "ShellExecuteA", &[0, 0, addr(COMMAND), 0, 0, 1]);
        } else if self.start.is_some() {
            let (startup, info) = (addr(STARTUP), addr(INFO));
            if self.pipe {
                // The read end and the write end, which goes in hStdOutput
                // and hStdError, with STARTF_USESTDHANDLES.
                let (read, write) = (addr(PIPE), addr(STARTUP + 60));
                call(&mut a, "CreatePipe", &[read, write, 0, 0]);
                a.mov(eax, dword_ptr(write)).unwrap();
                a.mov(dword_ptr(write + 4), eax).unwrap();
                a.mov(dword_ptr(addr(STARTUP + 44)), 0x100).unwrap();
            }
            let block = self.environment.map_or(0, |_| addr(BLOCK));
            let create = [0, addr(COMMAND), 0, 0, 0, 0, block, 0, startup, info];
            call(&mut a, "CreateProcessA", &create);
            if self.second.is_some() {
                call(&mut a, "WinExec", &[addr(SECOND), 1]);
            }
            if let Some(ms) = self.kill_after {
                call(&mut a, "Sleep", &[ms]);
                a.push(9).unwrap();
                a.push(dword_ptr(info)).unwrap();
                a.call(import("TerminateProcess")).unwrap();
            }
        }
        if self.start.is_some() && self.waits && !self.shell {
            let info = addr(INFO);
            a.push(-1).unwrap();
            a.push(dword_ptr(info)).unwrap();
            a.call(import("WaitForSingleObject")).unwrap();
            a.push(addr(DONE)).unwrap();
            a.push(dword_ptr(info)).unwrap();
            a.call(import("GetExitCodeProcess")).unwrap();
            a.mov(eax, dword_ptr(addr(DONE))).unwrap();
            a.aam(16).unwrap();
            a.xchg(al, ah).unwrap();
            a.add(ax, 0x3030).unwrap();
            a.mov(word_ptr(addr(GOT + 6)), ax).unwrap();
            log(&mut a, GOT);
        }
        if self.pipe {
            // Its own write end closed, a read finds the pipe's end once it
            // is empty: there is one for each write that is left, so it
            // reads until one fails.
            a.push(dword_ptr(addr(STARTUP + 60))).unwrap();
            a.call(import("CloseHandle")).unwrap();
            let mut more = a.create_label();
            let mut end = a.create_label();
            a.set_label(&mut more).unwrap();
            a.push(0).unwrap();
            a.push(addr(DONE)).unwrap();
            a.push(0x100).unwrap();
            a.push(addr(TEXT)).unwrap();
            a.push(dword_ptr(addr(PIPE))).unwrap();
            a.call(import("ReadFile")).unwrap();
            a.test(eax, eax).unwrap();
            a.je(end).unwrap();
            a.mov(eax, dword_ptr(addr(DONE))).unwrap();
            a.mov(byte_ptr(eax + addr(TEXT)), 0).unwrap();
            log(&mut a, TEXT);
            a.jmp(more).unwrap();
            a.set_label(&mut end).unwrap();
        }
        call(&mut a, "Sleep", &[self.ms]);
        if self.memory {
            let mut little = a.create_label();
            call(&mut a, "GlobalMemoryStatus", &[addr(STATUS)]);
            a.cmp(dword_ptr(addr(STATUS + 12)), 0x10_0000).unwrap();
            a.jb(little).unwrap();
            log(&mut a, FREE);
            a.set_label(&mut little).unwrap();
        }
        log(&mut a, ENDS);
        call(&mut a, "ExitProcess", &[self.code]);
        a.int3().unwrap();
        let code = a.assemble((BASE + code_rva) as u64).unwrap();
        let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
        assert_eq!(b.section(".text", &code, flags), code_rva);
        b.entry(code_rva);
        b.build()
    }
}

/// A DOS program (a COM file) that starts `program` with INT 21h
/// AX=4B00h, adds "X " and the AX that AH=4Dh gave to the log, and ends
/// with its AL.
fn exec_com(program: &str) -> Vec<u8> {
    exec_com_with(program, &[], None)
}

/// `exec_com`, which runs the code `first` before the start, and after it
/// waits for a key with the interrupt and function `key`.
fn exec_com_with(program: &str, first: &[u8], key: Option<(i32, i32)>) -> Vec<u8> {
    let (name, tail, block, log, text) = (0x200, 0x240, 0x250, 0x260, 0x270);
    let mut a = CodeAssembler::new(16).unwrap();
    if !first.is_empty() {
        a.db(first).unwrap();
    }
    a.mov(ah, 0x4A).unwrap();
    a.mov(bx, 0x1000).unwrap();
    a.int(0x21).unwrap();
    a.mov(word_ptr(block + 4), cs).unwrap();
    a.mov(dx, name).unwrap();
    a.mov(bx, block).unwrap();
    a.mov(ax, 0x4B00).unwrap();
    a.int(0x21).unwrap();
    a.push(cs).unwrap();
    a.pop(ds).unwrap();
    a.mov(ah, 0x4D).unwrap();
    a.int(0x21).unwrap();
    a.mov(word_ptr(text + 2), ax).unwrap();
    if let Some((interrupt, function)) = key {
        a.mov(ah, function).unwrap();
        a.int(interrupt).unwrap();
    }
    a.mov(ax, 0x3D42).unwrap();
    a.mov(dx, log).unwrap();
    a.int(0x21).unwrap();
    a.mov(bx, ax).unwrap();
    a.mov(ax, 0x4202).unwrap();
    a.xor(cx, cx).unwrap();
    a.xor(dx, dx).unwrap();
    a.int(0x21).unwrap();
    a.mov(ah, 0x40).unwrap();
    a.mov(cx, 6).unwrap();
    a.mov(dx, text).unwrap();
    a.int(0x21).unwrap();
    a.mov(ah, 0x3E).unwrap();
    a.int(0x21).unwrap();
    a.mov(al, byte_ptr(text + 2)).unwrap();
    a.mov(ah, 0x4C).unwrap();
    a.int(0x21).unwrap();
    let mut com = a.assemble(0x100).unwrap();
    let mut put = |at: i32, bytes: &[u8]| {
        let at = at as usize - 0x100;
        com.resize(com.len().max(at + bytes.len()), 0);
        com[at..at + bytes.len()].copy_from_slice(bytes);
    };
    put(name, format!("{program}\0").as_bytes());
    put(tail, b"\x02 x\r");
    put(block, &[0, 0, tail as u8, (tail >> 8) as u8]);
    put(log, b"C:\\LOG.TXT\0");
    put(text, b"X __\r\n");
    com
}

/// A DOS program (a COM file) that waits until C:\FILE.TXT is there, for
/// `ticks` of the timer at the most, and ends with 1 if it isn't then.
fn wait_com(ticks: i32) -> Vec<u8> {
    let name = 0x180;
    let mut a = CodeAssembler::new(16).unwrap();
    let mut again = a.create_label();
    let mut found = a.create_label();
    a.mov(ah, 0x4A).unwrap();
    a.mov(bx, 0x20).unwrap();
    a.int(0x21).unwrap();
    a.mov(ax, 0x40).unwrap();
    a.mov(es, ax).unwrap();
    a.mov(si, word_ptr(0x6C).es()).unwrap();
    a.set_label(&mut again).unwrap();
    a.mov(ax, 0x4300).unwrap();
    a.mov(dx, name).unwrap();
    a.int(0x21).unwrap();
    a.jnc(found).unwrap();
    a.hlt().unwrap();
    a.mov(ax, word_ptr(0x6C).es()).unwrap();
    a.sub(ax, si).unwrap();
    a.cmp(ax, ticks).unwrap();
    a.jb(again).unwrap();
    a.mov(ax, 0x4C01).unwrap();
    a.int(0x21).unwrap();
    a.set_label(&mut found).unwrap();
    a.mov(ax, 0x4C00).unwrap();
    a.int(0x21).unwrap();
    let mut com = a.assemble(0x100).unwrap();
    com.resize(name as usize - 0x100, 0);
    com.extend_from_slice(b"C:\\FILE.TXT\0");
    com
}

/// A DOS program (a COM file) that writes "2" with AH=02h, "6" with AH=06h
/// and "9" with AH=09h.
fn puts_com() -> Vec<u8> {
    vec![
        0xB2, b'2', 0xB4, 0x02, 0xCD, 0x21, // MOV DL, '2'; AH=02h
        0xB2, b'6', 0xB4, 0x06, 0xCD, 0x21, // MOV DL, '6'; AH=06h
        0xBA, 0x15, 0x01, 0xB4, 0x09, 0xCD, 0x21, // MOV DX, 115h; AH=09h
        0xCD, 0x20, // INT 20h
        b'9', b'$',
    ]
}

/// A DOS program (a COM file) that writes, with AH=02h, the characters that
/// AH=08h, 07h and 06h give it, after "1" if AH=0Bh finds one, and reads one
/// with AH=01h and a line with AH=0Ah.
fn keys_com() -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    for function in [0x0B, 0x08, 0x07, 0x06] {
        a.mov(dl, 0xFF).unwrap();
        a.mov(ah, function).unwrap();
        a.int(0x21).unwrap();
        a.mov(dl, al).unwrap();
        if function == 0x0B {
            a.add(dl, b'2' as i32).unwrap();
        }
        a.mov(ah, 2).unwrap();
        a.int(0x21).unwrap();
    }
    a.mov(ah, 1).unwrap();
    a.int(0x21).unwrap();
    a.mov(byte_ptr(0x200), 20).unwrap();
    a.mov(dx, 0x200).unwrap();
    a.mov(ah, 0x0A).unwrap();
    a.int(0x21).unwrap();
    a.int(0x20).unwrap();
    a.assemble(0x100).unwrap()
}

/// A batch file of `lines`, with ECHO off.
fn batch(lines: &[&str]) -> Vec<u8> {
    format!("@echo off\r\n{}\r\n", lines.join("\r\n")).into_bytes()
}

struct Machine {
    cpu: Box<Cpu>,
    /// The emulator's log, which a failing test shows.
    lines: Arc<Mutex<Vec<String>>>,
    base: PathBuf,
}

/// A machine with `files` in C:, and T.EXE, which is `t`, started from the
/// prompt. An empty log is there.
fn machine(test: &str, t: Program, files: &[(&str, Vec<u8>)]) -> Machine {
    let base = PathBuf::from("target/test_win32").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("SUB")).unwrap();
    fs::write(base.join("T.EXE"), t.build()).unwrap();
    fs::write(base.join("LOG.TXT"), b"").unwrap();
    for (name, bytes) in files {
        fs::write(base.join(name), bytes).unwrap();
    }
    let mut cpu = Cpu::new(base.clone());
    let lines = win16::boot(&mut cpu);
    assert!(cpu.load_executable("T.EXE", None));
    Machine { cpu, lines, base }
}

impl Machine {
    /// Run until `done` says so, or the shell is back: whether `done` did.
    fn run_until(&mut self, done: impl Fn(&Machine) -> bool) -> bool {
        for _ in 0..3000 {
            if done(self) {
                return true;
            }
            self.cpu.bus.start_batch(self.cpu.bus.clock.icount + 50_000);
            if run_batch(&mut self.cpu, &mut NoHook, false) == StopReason::ShellReloaded {
                return false;
            }
        }
        let lines = self.lines.lock().unwrap().join("\n");
        panic!("the programs didn't end:\n{}\n{lines}", self.log());
    }

    /// Run to the end of the last program: the log's lines after T.EXE's
    /// first.
    fn finish(mut self) -> Vec<String> {
        assert!(!self.run_until(|_| false));
        assert!(!self.cpu.bus.win32.active());
        for line in self.lines.lock().unwrap().iter() {
            println!("{line}");
        }
        self.log().lines().skip(1).map(str::to_string).collect()
    }

    fn log(&self) -> String {
        let log = fs::read(self.base.join("LOG.TXT")).unwrap();
        log.iter().map(|&b| b as char).collect()
    }

    fn file(&self, name: &str) -> String {
        String::from_utf8(fs::read(self.base.join(name)).unwrap()).unwrap()
    }

    /// Whether the desktop, or another mode of Windows', is on the screen.
    fn shows_windows(&self) -> bool {
        self.cpu.bus.video_mode == VideoMode::Vesa
    }

    /// Run for `ms` more, the shell not coming back meanwhile.
    fn run_for(&mut self, ms: u64) {
        let end = self.cpu.bus.clock.now_micros() + ms * 1000;
        assert!(self.run_until(|m| m.cpu.bus.clock.now_micros() >= end));
    }

    /// The text in the first rows of the text screen.
    fn text(&self) -> String {
        let cells = self.cpu.bus.text_mem()[..80 * 25 * 2].chunks(2);
        cells.map(|c| c[0] as char).collect()
    }
}

/// The lines of a batch file that log ERRORLEVEL, if it is `level` or one
/// more.
fn errorlevel(level: u8) -> [String; 2] {
    [
        format!("if errorlevel {level} echo at least {level}>>C:\\LOG.TXT"),
        format!("if errorlevel {} echo more>>C:\\LOG.TXT", level as u16 + 1),
    ]
}

/// A batch file waits for a console program and gets the low byte of its
/// exit code as ERRORLEVEL. The program has the batch file's current
/// directory and environment, and its command line. The batch file has the
/// system's variables, and none that CreateProcessA gave (s3, #4448). The
/// DOS box's own exit code is COMMAND.COM's, 0 (probe cases b1, b6, c1 and
/// e2).
#[test]
fn a_batch_file_waits_for_a_console_program() {
    let [at_least, more] = errorlevel(5);
    let lines = [
        "echo %MARK%%windir%>>C:\\LOG.TXT",
        "set PRB=one",
        "cd \\SUB",
        "..\\C.EXE a  b",
        &at_least,
        &more,
    ];
    let program = Program {
        code: 0x1205,
        ..CONSOLE
    };
    let files = [("C.EXE", program.build()), ("B.BAT", batch(&lines))];
    let t = Program {
        environment: Some("MARK=given\0\0"),
        ..starter("C:\\B.BAT")
    };
    let log = machine("dos_child_console", t, &files).finish();
    let expected = [
        "C:\\WINDOWS",
        "C C:\\C.EXE a  b|C:\\SUB|one",
        "C ends",
        "at least 5",
        "T got 00",
        "T ends",
    ];
    assert_eq!(log, expected);
}

/// A program with windows, a Win32 or a Windows 3.1 one, returns to the
/// batch file at once, with ERRORLEVEL 0 also after another one, and goes
/// on after the batch file's end (cases b2, b3 and b7).
#[test]
fn a_batch_file_goes_on_beside_a_program_with_windows() {
    let mut code = win16::Code::new();
    code.emit(&[0xB0, 0x03]).exit_al();
    let w16 = win16::program_named("W", &code, win16::CODE);
    let nine = vec![0xB8, 0x09, 0x4C, 0xCD, 0x21];
    let [at_least, more] = errorlevel(0);
    let lines = ["NINE", "G", &at_least, &more, "NINE", "W", &at_least, &more];
    let files = [
        ("G.EXE", GUI.build()),
        ("W.EXE", w16),
        ("NINE.COM", nine),
        ("B.BAT", batch(&lines)),
    ];
    let mut log = machine("dos_child_gui", starter("C:\\B.BAT"), &files).finish();
    let at = log
        .iter()
        .position(|line| line.starts_with("G \""))
        .unwrap();
    assert_eq!(log.remove(at), "G \"C:\\G.EXE\" |C:\\|");
    let expected = ["at least 0", "at least 0", "T got 00", "T ends", "G ends"];
    assert_eq!(log, expected);
}

/// A Windows 3.1 program's DOS program starts Windows programs too (#5272).
/// From the first one on the task goes on beside the DOS program, whose
/// WinExec has returned, and doesn't wait for its end: a console program
/// that sends the task's window a message would never end otherwise.
#[test]
fn a_windows_31_programs_batch_file_starts_windows_programs() {
    let mut code = win16::Code::new();
    let at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", 166); // WinExec
    let mark = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", 166); // WinExec
    code.emit(&[0xB0, 0x03]).exit_al();
    for (at, text) in [(at, "COMMAND.COM /C C:\\B.BAT\0"), (mark, "C:\\N.EXE\0")] {
        let here = code.here();
        code.emit(text.as_bytes()).patch(at, here);
    }
    let next = Program {
        name: 'N',
        ms: 0,
        ..GUI
    };
    let [at_least, more] = errorlevel(5);
    let lines = ["G", "C", &at_least, &more];
    let base = std::cell::RefCell::new(PathBuf::new());
    let program = win16::program(&code, win16::CODE);
    let (_, log) = win16::run_with("dos_child_task", program, |_, dir| {
        fs::write(dir.join("LOG.TXT"), b"").unwrap();
        fs::write(dir.join("C.EXE"), CONSOLE.build()).unwrap();
        fs::write(dir.join("G.EXE"), GUI.build()).unwrap();
        fs::write(dir.join("N.EXE"), next.build()).unwrap();
        fs::write(dir.join("B.BAT"), batch(&lines)).unwrap();
        *base.borrow_mut() = dir.to_path_buf();
    });
    let text = fs::read_to_string(base.borrow().join("LOG.TXT")).unwrap();
    let ends: Vec<&str> = text.lines().filter(|l| !l.contains('|')).collect();
    assert_eq!(ends, ["N ends", "C ends", "at least 5", "G ends"], "{log}");
}

/// A Win32 program that a batch file's Windows 3.1 program starts has the
/// batch file's variables (case q5). One that a second Windows 3.1 program
/// starts hasn't: that has the system's (cases w2 and q3).
#[test]
fn a_batch_files_variables_reach_a_windows_31_programs_win32_program() {
    let starts = |name: &str, command: &str| {
        let mut code = win16::Code::new();
        let at = code.here() + 2;
        code.push_far(0).push(1).call("KERNEL", 166); // WinExec
        code.emit(&[0xB0, 0x00]).exit_al();
        let here = code.here();
        code.emit(command.as_bytes()).patch(at, here);
        win16::program_named(name, &code, win16::CODE)
    };
    let files = [
        ("A16.EXE", starts("A16", "C:\\G.EXE\0")),
        ("B16.EXE", starts("B16", "C:\\A16.EXE\0")),
        ("G.EXE", GUI.build()),
        (
            "B.BAT",
            batch(&["set PRB=one", "A16", "set PRB=two", "B16"]),
        ),
    ];
    let log = machine("dos_child_env16", starter("C:\\B.BAT"), &files).finish();
    let got = |value: &str| log.iter().filter(|l| l.ends_with(value)).count();
    assert_eq!((got("|one"), got("|two"), got("|")), (1, 0, 1), "{log:?}");
}

/// The files that a command line gives the program for its standard input
/// and output, in a file it adds to as well, reach a console program, and
/// for the output one with windows (case b4). The one with windows still
/// writes there after the batch file has ended.
#[test]
fn a_command_lines_files_reach_the_windows_programs() {
    let lines = [
        "echo first>OUT.TXT",
        "C.EXE>>OUT.TXT",
        "echo last>>OUT.TXT",
        "R.EXE<IN.TXT",
        "G.EXE>G.TXT",
    ];
    let reads = Program {
        name: 'R',
        reads: true,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", CONSOLE.build()),
        ("R.EXE", reads.build()),
        ("G.EXE", GUI.build()),
        ("IN.TXT", b"typed\r\n".to_vec()),
        ("B.BAT", batch(&lines)),
    ];
    let mut machine = machine("dos_child_files", starter("C:\\B.BAT"), &files);
    assert!(!machine.run_until(|_| false));
    assert_eq!(machine.file("OUT.TXT"), "first\r\nout C\r\nlast\r\n");
    assert_eq!(machine.file("G.TXT"), "out G\r\n");
    assert!(machine.log().contains("\ntyped\r\n"), "{}", machine.log());
}

/// EXEC (INT 21h AX=4B00h) of a console program returns after its end,
/// and AH=4Dh gives the low byte of its exit code with AH 0. Of one with
/// windows it returns at once, and AH=4Dh gives 0 (cases d1, d2 and d5).
#[test]
fn exec_returns_as_the_program_s_kind_says() {
    let files = [("C.EXE", CONSOLE.build()), ("X.COM", exec_com("C.EXE"))];
    let log = machine("dos_child_exec", starter("C:\\X.COM"), &files).finish();
    let expected = [
        "C C.EXE x|C:\\|",
        "C ends",
        "X \u{5}\0",
        "T got 05",
        "T ends",
    ];
    assert_eq!(log, expected);

    let files = [("G.EXE", GUI.build()), ("X.COM", exec_com("G.EXE"))];
    let mut log = machine("dos_child_exec_gui", starter("C:\\X.COM"), &files).finish();
    let at = log
        .iter()
        .position(|line| line.starts_with("G \""))
        .unwrap();
    assert_eq!(log.remove(at), "G \"C:\\G.EXE\" x|C:\\|");
    assert_eq!(log, ["X \0\0", "T got 00", "T ends", "G ends"]);
}

/// A console program that a batch file waits for starts a batch file of
/// its own and waits for that, which starts a console program too. Each
/// goes on when the one it waits for has ended (case n1).
#[test]
fn a_program_of_a_batch_file_starts_a_batch_file() {
    let outer = Program {
        start: Some("C:\\B2.BAT"),
        code: 6,
        ..CONSOLE
    };
    let inner = Program {
        name: 'D',
        code: 7,
        ..CONSOLE
    };
    let ([at_least_6, more_6], [at_least_7, more_7]) = (errorlevel(6), errorlevel(7));
    let files = [
        ("C.EXE", outer.build()),
        ("D.EXE", inner.build()),
        ("B.BAT", batch(&["C", &at_least_6, &more_6])),
        ("B2.BAT", batch(&["D", &at_least_7, &more_7])),
    ];
    let log = machine("dos_child_nested", starter("C:\\B.BAT"), &files).finish();
    let expected = [
        "C C:\\C.EXE |C:\\|",
        "D C:\\D.EXE |C:\\|",
        "D ends",
        "at least 7",
        "C got 00",
        "C ends",
        "at least 6",
        "T got 00",
        "T ends",
    ];
    assert_eq!(log, expected);
}

/// TerminateProcess of the DOS box ends the console program it waits for,
/// which never logs its end, and a program with windows goes on (cases t1
/// and t2). A DOS box over that one, which its console program started,
/// ends with it.
#[test]
fn the_end_of_a_dos_box_ends_its_console_program() {
    let t = Program {
        kill_after: Some(1500),
        ms: 2500,
        ..starter("C:\\B.BAT")
    };
    let long = Program {
        ms: 2500,
        ..CONSOLE
    };
    let gui = Program { ms: 2500, ..GUI };
    let nested = Program {
        name: 'N',
        start: Some("C:\\B2.BAT"),
        ..CONSOLE
    };
    for (test, line, programs) in [
        ("dos_child_killed", "C", vec!["C"]),
        ("dos_child_killed_nested", "N", vec!["N", "C"]),
    ] {
        let files = [
            ("C.EXE", long.build()),
            ("G.EXE", gui.build()),
            ("N.EXE", nested.build()),
            ("B.BAT", batch(&["G", line, "echo later>>C:\\LOG.TXT"])),
            ("B2.BAT", batch(&["C", "echo later>>C:\\LOG.TXT"])),
        ];
        let log = machine(test, t, &files).finish();
        let mut started: Vec<&str> = programs;
        started.push("G");
        for name in started {
            let first = format!("{name} ");
            assert!(log.iter().any(|l| l.starts_with(&first)), "{name}: {log:?}");
        }
        let after = log.iter().filter(|l| !l.contains('|')).collect::<Vec<_>>();
        assert!(after.contains(&&"G ends".to_string()), "{log:?}");
        assert_eq!(after[0], "T got 09", "{log:?}");
        assert_eq!(after.len(), 3, "{log:?}");
    }
}

/// A batch file goes on after the program that started it has ended, and
/// starts its Windows programs all the same: one that starts only then,
/// and one that runs as that program ends. No Windows program is left
/// between two of its own.
#[test]
fn a_batch_file_that_outlives_its_starter_starts_programs() {
    for (test, ms) in [("dos_child_outlives", 0), ("dos_child_outlives_busy", 450)] {
        let t = Program {
            waits: false,
            ms,
            ..starter("C:\\B.BAT")
        };
        let [at_least, more] = errorlevel(5);
        let files = [
            ("C.EXE", CONSOLE.build()),
            ("G.EXE", GUI.build()),
            ("B.BAT", batch(&["C", &at_least, &more, "C", "G", "C"])),
        ];
        let mut log = machine(test, t, &files).finish();
        log.retain(|line| !line.contains('|') && line != "T ends");
        let expected = ["C ends", "at least 5", "C ends", "C ends", "G ends"];
        assert_eq!(log, expected, "{test}");
    }
}

/// A saved state made while the batch file waits for its console program,
/// with another batch file over it, goes on where it was.
#[test]
fn a_saved_state_keeps_the_programs_that_wait() {
    let outer = Program {
        start: Some("C:\\B2.BAT"),
        ..CONSOLE
    };
    let inner = Program {
        name: 'D',
        ..CONSOLE
    };
    let files = [
        ("C.EXE", outer.build()),
        ("D.EXE", inner.build()),
        ("B.BAT", batch(&["C", "echo B>>C:\\LOG.TXT"])),
        ("B2.BAT", batch(&["D", "echo B2>>C:\\LOG.TXT"])),
    ];
    let mut machine = machine("dos_child_state", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.log().contains("\nD ")));
    let state = snapshot::save(&machine.cpu);
    let mut cpu = Cpu::new(machine.base.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    snapshot::load(&mut cpu, &state).unwrap();
    machine.cpu = cpu;
    let log = machine.finish();
    assert_eq!(
        log[2..],
        [
            "D ends", "B2", "C got 00", "C ends", "B", "T got 00", "T ends"
        ]
    );
}

/// A console program that a batch file waits for shows a window: the
/// desktop comes on the screen for it, where it stayed hidden until the
/// batch file's end. After the program the text is back as it was, with
/// what the batch file writes after it.
#[test]
fn a_window_shows_while_a_dos_program_waits_for_its_program() {
    let shows = Program {
        window: true,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", shows.build()),
        ("LONG.EXE", Program { ms: 500, ..CONSOLE }.build()),
        ("B.BAT", batch(&["echo before", "C", "echo after", "LONG"])),
    ];
    let mut machine = machine("dos_child_window", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.cpu.bus.video_mode == rust_dos::video::VideoMode::Vesa));
    assert!(!machine.log().contains("C ends"), "{}", machine.log());
    assert!(machine.run_until(|m| m.text().contains("after")));
    let text = machine.text();
    let places = ["before", "out C", "after"].map(|word| text.find(word));
    assert!(
        places.is_sorted() && places[0].is_some(),
        "{places:?}: {text}"
    );
    machine.finish();
}

/// A batch file that waits for a key stands aside for the window of a
/// program it started, which would otherwise stay hidden behind it, and
/// has the screen and the key after the program's end.
#[test]
fn a_dos_program_that_waits_for_a_key_shows_the_window_of_its_program() {
    let shows = Program {
        window: true,
        ..GUI
    };
    let files = [
        ("G.EXE", shows.build()),
        (
            "B.BAT",
            batch(&["echo before", "G", "pause", "echo B>>C:\\LOG.TXT"]),
        ),
    ];
    let mut machine = machine("dos_child_aside", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.cpu.bus.video_mode == rust_dos::video::VideoMode::Vesa));
    assert!(machine.run_until(|m| m.log().contains("G ends") && m.text().contains("before")));
    assert!(!machine.log().contains("\nB\r"), "{}", machine.log());
    machine.cpu.bus.keyboard_buffer.push_back(0x1C0D);
    let log = machine.finish();
    assert_eq!(log[1..], ["G ends", "B", "T got 00", "T ends"], "{log:?}");
}

/// A DOS program that waits for a key in a BIOS or DOS call, INT 16h
/// AH=00h or INT 21h AH=08h, stands aside for the window of the program it
/// started too. The call runs in the ROM, where the DOS program's turn
/// never ended: the Windows program didn't run until a key came. The DOS
/// program hid its text cursor, which is still hidden after the window.
#[test]
fn a_dos_program_in_a_call_that_waits_for_a_key_shows_the_window() {
    let hides_cursor = [0xB4, 0x01, 0xB9, 0x00, 0x20, 0xCD, 0x10];
    for (test, key) in [
        ("dos_child_bios_key", (0x16, 0x00)),
        ("dos_child_dos_key", (0x21, 0x08)),
    ] {
        let shows = Program {
            window: true,
            ..GUI
        };
        let waits = exec_com_with("G.EXE", &hides_cursor, Some(key));
        let files = [("G.EXE", shows.build()), ("X.COM", waits)];
        let mut machine = machine(test, starter("C:\\X.COM"), &files);
        assert!(machine.run_until(Machine::shows_windows), "{test}");
        assert!(
            machine.run_until(|m| m.log().contains("G ends") && !m.shows_windows()),
            "{test}"
        );
        assert!(!machine.log().contains("\nX "), "{}", machine.log());
        let cursor_start = machine.cpu.bus.vga.crtc_regs[0x0A];
        assert_ne!(cursor_start & 0x20, 0, "{test}: the cursor shows");
        machine.cpu.bus.keyboard_buffer.push_back(0x1C0D);
        let log = machine.finish();
        assert_eq!(log[1..], ["G ends", "X \0\0", "T got 00", "T ends"]);
    }
}

/// CHOICE /T goes on by itself after its time, which is how a batch file
/// waits for some seconds. It doesn't stand aside for a window: the batch
/// file goes on while the program it started runs.
#[test]
fn a_choice_with_a_time_goes_on_beside_a_window() {
    let shows = Program {
        window: true,
        ms: 4000,
        ..GUI
    };
    let lines = ["G", "choice /c:yn /t:y,1", "echo B>>C:\\LOG.TXT"];
    let files = [("G.EXE", shows.build()), ("B.BAT", batch(&lines))];
    let log = machine("dos_child_choice", starter("C:\\B.BAT"), &files).finish();
    assert_eq!(log[1..], ["B", "T got 00", "T ends", "G ends"], "{log:?}");
}

/// A program with windows that shows none, such as one that works in the
/// background, doesn't keep the batch file that started it from the key it
/// waits for, though the window of the program that started the batch file
/// has been on the screen.
#[test]
fn a_dos_program_has_its_key_beside_a_program_that_shows_no_window() {
    let t = Program {
        window: true,
        ..starter("C:\\B.BAT")
    };
    let shows = Program {
        name: 'S',
        window: true,
        ..CONSOLE
    };
    let background = Program { ms: 6000, ..GUI };
    let lines = ["S", "G", "pause", "echo B>>C:\\LOG.TXT"];
    let files = [
        ("S.EXE", shows.build()),
        ("G.EXE", background.build()),
        ("B.BAT", batch(&lines)),
    ];
    let mut machine = machine("dos_child_background", t, &files);
    assert!(machine.run_until(|m| m.log().contains("\nG ")));
    machine.run_for(1000);
    assert!(!machine.shows_windows(), "{}", machine.log());
    machine.cpu.bus.keyboard_buffer.push_back(0x1C0D);
    let mut log = machine.finish();
    log.retain(|line| !line.contains('|'));
    let expected = ["S ends", "B", "T got 00", "T ends", "G ends"];
    assert_eq!(log, expected);
}

/// SET in a batch file adds a variable after the one that Windows names in
/// small letters, whose value a later line still gets (cases v1 and v2).
#[test]
fn a_batch_files_windir_stays_windows_folder() {
    let lines = ["set windir=C:\\X", "echo %WINDIR%>>C:\\LOG.TXT"];
    let files = [("B.BAT", batch(&lines))];
    let log = machine("dos_child_windir", starter("C:\\B.BAT"), &files).finish();
    assert_eq!(log, ["C:\\WINDOWS", "T got 00", "T ends"]);
}

/// `program` with a DLL that isn't there in the place of KERNEL32.DLL.
fn without_dll(program: Program) -> Vec<u8> {
    let mut file = program.build();
    let name = b"KERNEL32.DLL\0";
    let at = file.windows(name.len()).position(|w| w == name).unwrap();
    file[at..at + 8].copy_from_slice(b"KERNELXX");
    file
}

/// A program that needs a DLL that isn't there gives 8 as ERRORLEVEL, one
/// with windows 255, and a Windows 3.1 program with only its headers too
/// (cases x21, x22 and x26). A file for another processor runs its DOS stub,
/// which ends with 5 here (case x19), and one marked as a library starts and
/// ends with its own code (case x14).
#[test]
fn a_program_that_cant_start_gives_windows_exit_code() {
    let mut alpha = CONSOLE.build();
    let pe = u32::from_le_bytes(alpha[0x3C..0x40].try_into().unwrap()) as usize;
    alpha[pe + 4..pe + 6].copy_from_slice(&[0x84, 0x01]);
    let ends = [0xB8, 0x01, 0x4C, 0xCD, 0x21];
    let stub = alpha.windows(5).position(|code| code == ends).unwrap();
    alpha[stub + 1] = 5;
    let mut library = CONSOLE.build();
    library[pe + 23] |= 0x20;
    // The MZ header, and an NE header for Windows whose tables are missing.
    let mut cut = alpha[..pe].to_vec();
    cut.resize(pe + 0x40, 0);
    cut[pe..pe + 2].copy_from_slice(b"NE");
    cut[pe + 0x1C] = 9;
    cut[pe + 0x36] = 2;
    let mut lines = Vec::new();
    for name in ["ALPHA", "NODLL", "NODLLG", "CUT", "LIB"] {
        lines.push(name.to_string());
        for level in [5, 6, 8, 9, 255] {
            lines.push(format!("if errorlevel {level} echo {name} {level}>>LOG.TXT"));
        }
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let files = [
        ("ALPHA.EXE", alpha),
        ("NODLL.EXE", without_dll(CONSOLE)),
        ("NODLLG.EXE", without_dll(GUI)),
        ("CUT.EXE", cut),
        ("LIB.EXE", library),
        ("B.BAT", batch(&lines)),
    ];
    let log = machine("dos_child_cant_start", starter("C:\\B.BAT"), &files).finish();
    let expected = [
        "ALPHA 5",
        "NODLL 5",
        "NODLL 6",
        "NODLL 8",
        "NODLLG 5",
        "NODLLG 6",
        "NODLLG 8",
        "NODLLG 9",
        "NODLLG 255",
        "CUT 5",
        "CUT 6",
        "CUT 8",
        "CUT 9",
        "CUT 255",
        "C C:\\LIB.EXE |C:\\|",
        "C ends",
        "LIB 5",
        "T got 00",
        "T ends",
    ];
    assert_eq!(log, expected);
}

/// A console program that a batch file waits for gives the batch file it
/// starts the variables that it gives CreateProcessA, as it runs in the
/// same DOS box (case k6), and so does one that a Windows program started
/// (case k5). One with windows gives it none: that has a DOS box of its own
/// (case q1).
#[test]
fn a_console_programs_batch_file_has_its_variables() {
    let starts = |console| Program {
        name: 'N',
        console,
        start: Some("C:\\B2.BAT"),
        environment: Some("MARK=own\0\0"),
        ms: 0,
        ..CONSOLE
    };
    for (test, console, first, expected) in [
        ("dos_child_box_console", true, "C:\\B.BAT", "[own]"),
        ("dos_child_own_console", true, "C:\\N.EXE", "[own]"),
        ("dos_child_box_windows", false, "C:\\B.BAT", "[]"),
    ] {
        let files = [
            ("N.EXE", starts(console).build()),
            ("B.BAT", batch(&["N"])),
            ("B2.BAT", batch(&["echo [%MARK%]>>C:\\LOG.TXT"])),
        ];
        let log = machine(test, starter(first), &files).finish();
        assert!(log.iter().any(|l| l == expected), "{test}: {log:?}");
    }
}

/// TerminateProcess of a DOS box ends the console program in it, and not a
/// batch file that another program started meanwhile, which goes on with
/// ERRORLEVEL and its later lines (case r1).
#[test]
fn the_end_of_a_dos_box_leaves_another_box_alone() {
    let t = Program {
        kill_after: Some(1500),
        ms: 1500,
        ..starter("C:\\B.BAT")
    };
    let long = Program {
        ms: 4000,
        ..CONSOLE
    };
    let other = Program {
        name: 'O',
        console: false,
        start: Some("C:\\B2.BAT"),
        ms: 0,
        ..CONSOLE
    };
    let short = Program {
        name: 'S',
        ms: 2000,
        ..CONSOLE
    };
    let [at_least, _] = errorlevel(5);
    let files = [
        ("C.EXE", long.build()),
        ("O.EXE", other.build()),
        ("S.EXE", short.build()),
        ("B.BAT", batch(&["O", "C", "echo later>>C:\\LOG.TXT"])),
        ("B2.BAT", batch(&["S", &at_least])),
    ];
    let log = machine("dos_child_other_box", t, &files).finish();
    let after: Vec<&str> = (log.iter().map(String::as_str)).filter(|l| !l.contains('|')).collect();
    assert_eq!(after[0], "T got 09", "{log:?}");
    let position = |line: &str| after.iter().position(|l| *l == line);
    assert!(position("S ends") < position("at least 5"), "{log:?}");
    assert!(position("at least 5") < position("O got 00"), "{log:?}");
    assert!(position("S ends").is_some(), "{log:?}");
    assert!(position("C ends").is_none() && position("later").is_none(), "{log:?}");
}

/// A DOS program (a COM file) that ends with 1 if the XMS driver has a free
/// block of 1 MB (function 08h), else with 0.
fn has_xms_com() -> Vec<u8> {
    vec![
        0xB8, 0x10, 0x43, 0xCD, 0x2F, // MOV AX, 4310h; INT 2Fh
        0x89, 0x1E, 0x40, 0x01, // MOV [140h], BX
        0x8C, 0x06, 0x42, 0x01, // MOV [142h], ES
        0xB4, 0x08, 0xFF, 0x1E, 0x40, 0x01, // MOV AH, 8; CALL FAR [140h]
        0x3D, 0x00, 0x04, // CMP AX, 1024
        0xB8, 0x00, 0x4C, // MOV AX, 4C00h
        0x72, 0x02, 0xB0, 0x01, // JB +2; MOV AL, 1
        0xCD, 0x21,
    ]
}

/// The DOS programs of a batch file have extended memory beside a program
/// with windows that it started, and after a program that couldn't start,
/// as every DOS box of Windows 98 has.
#[test]
fn a_batch_files_dos_programs_keep_extended_memory() {
    for (test, first) in [("dos_child_xms_gui", "G"), ("dos_child_xms_failed", "BAD")] {
        let lines = [first, "XMS", "if errorlevel 1 echo memory>>C:\\LOG.TXT"];
        let files = [
            ("G.EXE", GUI.build()),
            ("BAD.EXE", without_dll(CONSOLE)),
            ("XMS.COM", has_xms_com()),
            ("B.BAT", batch(&lines)),
        ];
        let mut log = machine(test, starter("C:\\B.BAT"), &files).finish();
        log.retain(|line| !line.contains('|') && line != "G ends");
        assert_eq!(log, ["memory", "T got 00", "T ends"], "{test}");
    }
}

/// The desktop that comes on the screen for a DOS program's program is
/// painted there, also after the DOS program showed a VESA mode, for which
/// GDI drew into a copy of the desktop.
#[test]
fn the_desktop_is_painted_after_a_dos_programs_vesa_mode() {
    let vesa_and_back = [
        0xB8, 0x02, 0x4F, 0xBB, 0x01, 0x01, 0xCD, 0x10, // INT 10h AX=4F02h BX=0101h
        0x1E, 0x6A, 0x40, 0x1F, // PUSH DS; PUSH 40h; POP DS
        0x8B, 0x1E, 0x6C, 0x00, // MOV BX, [6Ch]
        0xA1, 0x6C, 0x00, 0x29, 0xD8, // MOV AX, [6Ch]; SUB AX, BX
        0x3D, 0x06, 0x00, 0x72, 0xF6, // CMP AX, 6; JB the MOV AX
        0x1F, 0xB8, 0x03, 0x00, 0xCD, 0x10, // POP DS; MOV AX, 3; INT 10h
    ];
    let shows = Program {
        window: true,
        ms: 1500,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", shows.build()),
        ("X.COM", exec_com_with("C.EXE", &vesa_and_back, None)),
    ];
    let mut machine = machine("dos_child_after_vesa", starter("C:\\X.COM"), &files);
    assert!(machine.run_until(|m| m.log().contains("\nC ") && m.shows_windows()));
    machine.run_for(500);
    assert!(machine.shows_windows() && !machine.log().contains("C ends"));
    let (width, height) = video::frame_size(&machine.cpu.bus);
    let mut frame = Frame::new(width, height);
    video::render_screen(&mut frame, &machine.cpu.bus);
    let painted = frame.rgba.chunks(4).filter(|p| p[..3] != [0, 0, 0]).count();
    assert!(
        painted > frame.rgba.len() / 8,
        "{painted} pixels that aren't black"
    );
    machine.finish();
}

/// Two DOS boxes run at once (case m1): a batch file waits for a file that
/// one of a program that it started writes. On main the second starts only
/// once the first has given up.
#[test]
fn a_batch_file_waits_for_another_dos_boxs_file() {
    let other = Program {
        name: 'O',
        console: false,
        start: Some("C:\\B2.BAT"),
        ms: 0,
        ..CONSOLE
    };
    let files = [
        ("O.EXE", other.build()),
        ("WAIT.COM", wait_com(180)),
        ("B.BAT", batch(&["O", "WAIT", "if not errorlevel 1 echo came>>C:\\LOG.TXT"])),
        ("B2.BAT", batch(&["echo there>C:\\FILE.TXT"])),
    ];
    let log = machine("dos_child_two_boxes", starter("C:\\B.BAT"), &files).finish();
    assert!(log.iter().any(|line| line == "came"), "{log:?}");
}

/// A console program of the second of two DOS boxes runs (case a2). The
/// first box had the memory that the Windows programs could do without, and
/// has it again while the program runs and after the second box's end.
#[test]
fn a_second_dos_box_runs_a_console_program() {
    let lines = [
        "WAIT",
        "choice /c:yn /t:y,1 >NUL",
        "XMS",
        "if errorlevel 1 echo memory>>C:\\LOG.TXT",
        "choice /c:yn /t:y,5 >NUL",
        "XMS",
        "if errorlevel 1 echo again>>C:\\LOG.TXT",
    ];
    let t = Program {
        second: Some("C:\\B2.BAT"),
        ..starter("C:\\B.BAT")
    };
    let files = [
        ("C.EXE", Program { ms: 3000, ..CONSOLE }.build()),
        ("WAIT.COM", wait_com(180)),
        ("XMS.COM", has_xms_com()),
        ("B.BAT", batch(&lines)),
        ("B2.BAT", batch(&["echo there>C:\\FILE.TXT", "C"])),
    ];
    let log = machine("dos_child_second_memory", t, &files).finish();
    let at = |text: &str| log.iter().position(|line| line == text);
    assert!(at("memory").is_some() && at("memory") < at("C ends"), "{log:?}");
    assert!(at("again") > at("C ends"), "{log:?}");
}

/// A program with windows has memory left beside a second DOS box, while the
/// DOS box that started it runs and after that has ended. The second box got
/// all of it.
#[test]
fn a_program_with_windows_keeps_memory_beside_a_second_dos_box() {
    for (test, seconds) in [("dos_child_keeps", "6"), ("dos_child_keeps_after", "1")] {
        let program = Program {
            memory: true,
            ms: 4000,
            ..GUI
        };
        let other = Program {
            waits: false,
            ..starter("C:\\B2.BAT")
        };
        let waits = format!("choice /c:yn /t:y,{seconds} >NUL");
        let files = [
            ("G.EXE", program.build()),
            ("O.EXE", other.build()),
            ("B.BAT", batch(&["G", "O", &waits, "echo first>>C:\\LOG.TXT"])),
            (
                "B2.BAT",
                batch(&["choice /c:yn /t:y,7 >NUL", "echo second>>C:\\LOG.TXT"]),
            ),
        ];
        let log = machine(test, starter("C:\\B.BAT"), &files).finish();
        let at = |text: &str| log.iter().position(|line| line == text);
        assert!(at("G free").is_some(), "{test}: {log:?}");
        assert_eq!(at("first") < at("G ends"), seconds == "1", "{test}: {log:?}");
        assert!(at("G ends") < at("second"), "{test}: {log:?}");
    }
}

/// A DOS program that a batch file's console program starts has all of the
/// memory that the Windows programs can do without, as one that a Windows
/// program starts does: a game's launcher needs none while it waits.
#[test]
fn a_launchers_dos_program_has_all_the_memory() {
    let launcher = Program {
        start: Some("C:\\XMS.BAT"),
        ms: 0,
        ..CONSOLE
    };
    let lent = |test: &str, command: &'static str| {
        let files = [
            ("C.EXE", launcher.build()),
            ("XMS.BAT", batch(&["rem"])),
            ("B.BAT", batch(&["C"])),
        ];
        let mut m = machine(test, starter(command), &files);
        assert!(!m.run_until(|_| false));
        let lines = m.lines.lock().unwrap();
        let line = lines.iter().find(|l| l.contains("XMS.BAT starts, with")).unwrap();
        let (_, lent) = line.split_once('(').unwrap();
        lent.split(' ').next().unwrap().parse::<u32>().unwrap()
    };
    let alone = lent("dos_child_memory_alone", "C:\\XMS.BAT");
    let launched = lent("dos_child_memory_launched", "C:\\B.BAT");
    assert!(launched > alone / 4 * 3, "{launched} of {alone} KB");
}

/// A batch file and a console program that start each other, until there is no
/// memory for more: then all of them end. The sixth or so waited for ever for
/// room on the one stack that the EXEC of each waited on, for those that
/// waited for it.
#[test]
fn nested_dos_programs_end_when_no_more_fit() {
    let again = Program {
        start: Some("C:\\B.BAT"),
        ms: 0,
        ..CONSOLE
    };
    let files = [("C.EXE", again.build()), ("B.BAT", batch(&["C"]))];
    let log = machine("dos_child_deep", starter("C:\\B.BAT"), &files).finish();
    let ends = log.iter().filter(|line| *line == "C ends").count();
    assert!(ends >= 7, "{log:?}");
    assert_eq!(log.last().map(String::as_str), Some("T ends"));
}

/// A DOS program (a COM file) that fills 20 KB of memory, waits for
/// C:\FILE.TXT and ends with 1 if the memory has changed.
fn keep_com() -> Vec<u8> {
    let name = 0x180;
    let mut a = CodeAssembler::new(16).unwrap();
    let mut again = a.create_label();
    let mut found = a.create_label();
    let mut same = a.create_label();
    a.mov(ah, 0x4A).unwrap();
    a.mov(bx, 0x20).unwrap();
    a.mov(sp, 0x200).unwrap();
    a.int(0x21).unwrap();
    a.mov(ah, 0x48).unwrap();
    a.mov(bx, 0x500).unwrap();
    a.int(0x21).unwrap();
    a.mov(es, ax).unwrap();
    a.cld().unwrap();
    a.xor(di, di).unwrap();
    a.mov(cx, 0x2800).unwrap();
    a.mov(ax, 0xCCCC).unwrap();
    a.rep().stosw().unwrap();
    a.set_label(&mut again).unwrap();
    a.mov(ax, 0x4300).unwrap();
    a.mov(dx, name).unwrap();
    a.int(0x21).unwrap();
    a.jnc(found).unwrap();
    a.hlt().unwrap();
    a.jmp(again).unwrap();
    a.set_label(&mut found).unwrap();
    a.xor(di, di).unwrap();
    a.mov(cx, 0x2800).unwrap();
    a.mov(ax, 0xCCCC).unwrap();
    a.repe().scasw().unwrap();
    a.mov(ax, 0x4C00).unwrap();
    a.je(same).unwrap();
    a.mov(al, 1).unwrap();
    a.set_label(&mut same).unwrap();
    a.int(0x21).unwrap();
    let mut com = a.assemble(0x100).unwrap();
    assert!(com.len() <= name as usize - 0x100);
    com.resize(name as usize - 0x100, 0);
    com.extend_from_slice(b"C:\\FILE.TXT\0");
    com
}

/// Nine DOS boxes, each started by a program of the one before, which has
/// ended, all run at once: each runs to its end, and its program's memory
/// stays as it is. The EXEC of each waited on one stack, which had no room
/// for so many and went on into that memory.
#[test]
fn nine_dos_boxes_run_to_their_ends() {
    const STARTS: [&str; 9] = [
        "C:\\B1.BAT",
        "C:\\B2.BAT",
        "C:\\B3.BAT",
        "C:\\B4.BAT",
        "C:\\B5.BAT",
        "C:\\B6.BAT",
        "C:\\B7.BAT",
        "C:\\B8.BAT",
        "C:\\B9.BAT",
    ];
    let leaves = |command| Program {
        waits: false,
        ..starter(command)
    };
    let mut names = Vec::new();
    for n in 1..=9 {
        let next = format!("O{}", n + 1);
        let mut lines = vec![next.as_str(), "KEEP"];
        if n == 9 {
            lines = vec!["echo there>C:\\FILE.TXT", "KEEP"];
        }
        lines.push("if errorlevel 1 echo changed>>C:\\LOG.TXT");
        let end = format!("echo box {n}>>C:\\LOG.TXT");
        lines.push(&end);
        names.push((format!("B{n}.BAT"), batch(&lines)));
        names.push((format!("O{n}.EXE"), leaves(STARTS[n - 1]).build()));
    }
    names.push(("KEEP.COM".to_string(), keep_com()));
    let files: Vec<_> = names.iter().map(|(name, bytes)| (name.as_str(), bytes.clone())).collect();
    let log = machine("dos_child_many_boxes", leaves(STARTS[0]), &files).finish();
    assert!(!log.iter().any(|line| line == "changed"), "{log:?}");
    for n in 1..=9 {
        let line = format!("box {n}");
        assert_eq!(log.iter().filter(|l| **l == line).count(), 1, "{line}: {log:?}");
    }
}

/// TerminateProcess of a DOS program that a console program started in its
/// DOS box gives it the exit code at once, but the program runs to its end,
/// and the batch file of the box goes on after that (cases r5, r8 and
/// r10).
#[test]
fn a_dos_program_in_its_starters_box_runs_to_its_end() {
    let kills = Program {
        name: 'K',
        start: Some("C:\\B2.BAT"),
        kill_after: Some(200),
        ms: 0,
        ..CONSOLE
    };
    let files = [
        ("K.EXE", kills.build()),
        ("WAIT.COM", wait_com(27)),
        ("B.BAT", batch(&["K", "echo box>>C:\\LOG.TXT"])),
        ("B2.BAT", batch(&["WAIT", "echo inner>>C:\\LOG.TXT"])),
    ];
    let log = machine("dos_child_runs_on", starter("C:\\B.BAT"), &files).finish();
    let expected = ["K got 09", "K ends", "inner", "box", "T got 00", "T ends"];
    assert_eq!(log[1..], expected);
}

/// A pipe that CreateProcessA gives as the standard output gets what a batch
/// file, and the console program that this starts, write (cases HP1 and
/// HP3), and what a DOS program writes with AH=02h, 06h and 09h (case p1).
/// Its reader finds the end once they have ended, which is our choice. A DOS
/// program's output goes to the file that its starter's own does (case hb).
#[test]
fn a_dos_program_has_the_standard_handles_of_its_starter() {
    let t = Program {
        pipe: true,
        ..starter("C:\\B.BAT")
    };
    let inner = Program {
        name: 'N',
        start: Some("C:\\B2.BAT"),
        ms: 0,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", CONSOLE.build()),
        ("N.EXE", inner.build()),
        ("PUTS.COM", puts_com()),
        ("B.BAT", batch(&["echo first", "PUTS", "N>OUT.TXT", "C"])),
        ("B2.BAT", batch(&["echo second"])),
    ];
    let mut machine = machine("dos_child_pipe", t, &files);
    assert!(!machine.run_until(|_| false));
    let log = machine.log();
    assert!(log.contains("T got 00\r\nfirst\r\n269out C\r\nT ends"), "{log}");
    assert_eq!(machine.file("OUT.TXT"), "out N\r\nsecond\r\n");
}

/// A COMMAND.COM whose standard input is a file takes its command lines
/// from there, until EXIT or the end of the file, and ends with 0 (case
/// o4b). It waited for them to be typed.
#[test]
fn a_command_com_takes_its_command_lines_from_a_file() {
    let typed = "echo one>>C:\\LOG.TXT\r\nC\r\n";
    let files = [
        ("C.EXE", CONSOLE.build()),
        ("IN.TXT", format!("{typed}EXIT\r\necho two>>C:\\LOG.TXT\r\n").into_bytes()),
        ("END.TXT", typed.as_bytes().to_vec()),
        ("B.BAT", batch(&["COMMAND <IN.TXT", "COMMAND <END.TXT", "echo last>>C:\\LOG.TXT"])),
    ];
    let log = machine("dos_child_lines", starter("C:\\B.BAT"), &files).finish();
    let once = ["one", "C C:\\C.EXE |C:\\|", "C ends"];
    let mut expected = [once, once].concat();
    expected.extend(["last", "T got 00", "T ends"]);
    assert_eq!(log, expected);
}

/// What a console program writes to NUL isn't on the screen (case z5).
#[test]
fn a_console_programs_output_to_nul_isnt_on_the_screen() {
    // PAUSE keeps the text on the screen.
    let lines = ["C>NUL", "echo shown", "echo done>>C:\\LOG.TXT", "pause"];
    let files = [("C.EXE", CONSOLE.build()), ("B.BAT", batch(&lines))];
    let mut machine = machine("dos_child_nul", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.log().contains("done")));
    let text = machine.text();
    assert!(text.contains("shown") && !text.contains("out C"), "{text}");
}

/// START starts a program and goes on, with /W it waits and gives the exit
/// code, and it gives 255 for a program that isn't there (cases b5, st1 and
/// st3).
#[test]
fn start_starts_programs_from_a_batch_file() {
    let (of_g, of_c, of_none) = (errorlevel(0), errorlevel(5), errorlevel(255));
    let lines = [
        "START C:\\G",
        &of_g[1],
        "START /MIN /W C x",
        &of_c[0],
        &of_c[1],
        "START NOSUCH",
        &of_none[0],
    ];
    let files = [
        ("C.EXE", CONSOLE.build()),
        ("G.EXE", Program { ms: 4000, ..GUI }.build()),
        ("B.BAT", batch(&lines)),
    ];
    let mut log = machine("dos_child_start", starter("C:\\B.BAT"), &files).finish();
    let at = log.iter().position(|line| line.starts_with("G \""));
    log.remove(at.unwrap());
    let expected = [
        "C \"C:\\C.exe\" x|C:\\|",
        "C ends",
        "at least 5",
        "at least 255",
        "T got 00",
        "T ends",
        "G ends",
    ];
    assert_eq!(log, expected);
}

/// A batch file that a console program starts with ShellExecuteA has a
/// console of its own, with the system's variables (case k10).
#[test]
fn shell_execute_gives_a_batch_file_a_dos_box_of_its_own() {
    let shell = Program {
        start: Some("C:\\B2.BAT"),
        shell: true,
        ms: 1500,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", shell.build()),
        ("B.BAT", batch(&["set MARK=box", "C"])),
        ("B2.BAT", batch(&["echo [%MARK%]>>C:\\LOG.TXT"])),
    ];
    let log = machine("dos_child_shell", starter("C:\\B.BAT"), &files).finish();
    assert!(log.iter().any(|line| line == "[]"), "{log:?}");
}

/// DOS's console input functions read the file that is the standard input,
/// and echo to the standard output (case i1). They read the keyboard, which
/// has nothing here.
#[test]
fn dos_console_input_reads_the_standard_input() {
    let files = [
        ("KEYS.COM", keys_com()),
        ("IN.TXT", b"abcdli\tne\r\n".to_vec()),
        ("B.BAT", batch(&["KEYS<IN.TXT>OUT.TXT"])),
    ];
    let mut machine = machine("dos_child_keys", starter("C:\\B.BAT"), &files);
    assert!(!machine.run_until(|_| false));
    assert_eq!(machine.file("OUT.TXT"), "1abcdli\tne\r");
}

/// A DOS program that ends with the keyboard off at the keyboard controller
/// (command ADh), by itself or with TerminateProcess, leaves the next DOS box
/// a keyboard that types: DOS has a key only once its IRQ 1 came.
#[test]
fn a_dos_program_that_turned_the_keyboard_off_leaves_the_next_box_keys() {
    let off = [0xB0, 0xAD, 0xE6, 0x64]; // MOV AL,ADh; OUT 64h,AL
    let waits = vec![0xB4, 0x08, 0xCD, 0x21, 0xCD, 0x20]; // MOV AH,8; INT 21h; INT 20h
    for (test, kill_after, rest) in [
        ("dos_child_keyboard_off", None, &[0xCD, 0x20][..]), // INT 20h
        ("dos_child_keyboard_off_killed", Some(500), &waits[..]),
    ] {
        let t = Program {
            second: Some("C:\\B.BAT"),
            kill_after,
            ..starter("C:\\OFF.COM")
        };
        let lines = ["KEY", "echo a key>>C:\\LOG.TXT"];
        let files = [
            ("OFF.COM", [&off[..], rest].concat()),
            ("KEY.COM", waits.clone()),
            ("B.BAT", batch(&lines)),
        ];
        let mut machine = machine(test, t, &files);
        assert!(machine.run_until(|m| m.log().contains("T got")), "{test}");
        machine.run_for(1000);
        assert!(!machine.log().contains("a key"), "{test}");
        for down in [true, false] {
            rust_dos::keyboard::key_event(&mut machine.cpu.bus, 0x1E, false, down, None);
        }
        // The last program ends with the key, and the shell may be back by
        // then.
        machine.run_until(|m| m.log().contains("a key"));
        assert!(machine.log().contains("a key"), "{test}");
    }
}

/// The commands of a COMMAND.COM with files as its standard handles: CON is
/// the screen all the same, CLS leaves that alone, PAUSE, DATE and SORT read
/// the file that the lines come from, and what a line has past its longest
/// length goes. A Ctrl+Z ends the lines. No probe asked for these: they are
/// what the same commands do with a redirection of their own, or our choice.
#[test]
fn a_command_coms_built_ins_use_its_files() {
    let long = format!("rem {}echo tail>>C:\\LOG.TXT\r\n", "x".repeat(130));
    let lines = [
        "@echo off\r\necho shown>CON\r\ncls\r\npause\r\nkecho after\r\n",
        &long,
        "date\r\n99-99-99\r\n01-02-99\r\nsort\r\nzz\r\nyy\r\n\x1Aecho never\r\n",
    ];
    let files = [
        ("IN.TXT", lines.concat().into_bytes()),
        ("B.BAT", batch(&["COMMAND <IN.TXT >OUT.TXT", "echo done>>C:\\LOG.TXT", "pause"])),
    ];
    let mut machine = machine("dos_child_built_ins", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.log().contains("done")));
    let (text, out) = (machine.text(), machine.file("OUT.TXT"));
    assert!(text.contains("shown") && !text.contains("after"), "{text}");
    assert!(!out.contains("\r\nshown") && out.contains("\x1B[2J"), "{out:?}");
    assert!(out.contains("after\r\n"), "{out:?}");
    assert_eq!(out.matches("nter new date").count(), 2, "{out:?}");
    assert!(out.contains("yy\r\nzz\r\n") && !out.contains("never"), "{out:?}");
    assert!(!machine.log().contains("tail"));
}

/// Two DOS boxes go on taking turns after the last Windows program has
/// ended: one waits for the other's file.
#[test]
fn dos_boxes_take_turns_after_the_last_windows_program() {
    let leaves = |name, command| Program {
        name,
        console: false,
        start: Some(command),
        waits: false,
        ms: 0,
        ..CONSOLE
    };
    let files = [
        ("O.EXE", leaves('O', "C:\\B2.BAT").build()),
        ("WAIT.COM", wait_com(180)),
        ("B.BAT", batch(&["O", "WAIT", "if not errorlevel 1 echo came>>C:\\LOG.TXT"])),
        ("B2.BAT", batch(&["echo there>C:\\FILE.TXT"])),
    ];
    let log = machine("dos_child_alone", leaves('T', "C:\\B.BAT"), &files).finish();
    assert!(log.iter().any(|line| line == "came"), "{log:?}");
}

/// TerminateProcess of a DOS box whose text gave way to the window of its
/// program, while another box waits for a console program too: the text
/// screen is there again for that one.
#[test]
fn the_end_of_a_dos_box_beside_another_gives_the_screen_back() {
    let other = Program {
        name: 'O',
        console: false,
        start: Some("C:\\B2.BAT"),
        kill_after: Some(2000),
        waits: false,
        ms: 0,
        ..CONSOLE
    };
    let shows = Program {
        name: 'S',
        window: true,
        ms: 9000,
        ..CONSOLE
    };
    let starts = Program {
        start: Some("C:\\O.EXE"),
        waits: false,
        ms: 4000,
        ..CONSOLE
    };
    let files = [
        ("C.EXE", starts.build()),
        ("O.EXE", other.build()),
        ("S.EXE", shows.build()),
        ("B.BAT", batch(&["C", "echo first box", "echo done>>C:\\LOG.TXT", "pause"])),
        ("B2.BAT", batch(&["S"])),
    ];
    let mut machine = machine("dos_child_text_back", starter("C:\\B.BAT"), &files);
    assert!(machine.run_until(|m| m.log().contains("S C:") && m.shows_windows()));
    assert!(machine.run_until(|m| m.log().contains("done")));
    machine.run_for(300);
    assert!(machine.cpu.bus.video_mode.is_text());
    assert!(machine.text().contains("first box"), "{}", machine.text());
}
