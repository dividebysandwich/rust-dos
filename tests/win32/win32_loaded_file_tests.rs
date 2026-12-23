//! The file of a program that is running. Windows 98 keeps the files of
//! the programs and DLLs a process has loaded open, so they can't be
//! deleted, renamed or opened for writing until the process ends: KERNEL32
//! and DOS alike fail with access denied (5), and an open to read works
//! (fixtures/probe-delete-running-program). An InstallShield 3 setup
//! depends on it, as its helper deletes the engine's file while the
//! engine still runs from it (Smart Steps 2nd Grade).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const ERROR_ACCESS_DENIED: i32 = 5;

const KERNEL32: &[&str] = &[
    "DeleteFileA",
    "MoveFileA",
    "CreateProcessA",
    "WaitForSingleObject",
    "GetExitCodeProcess",
    "GetLastError",
    "ExitProcess",
];

/// Where the program's data is, and its imports' slots, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    fn f(&self, name: &str) -> AsmMemoryOperand {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

/// T.EXE, a console program, which ends with a bit for each check that
/// held: DeleteFileA of its own file fails with access denied (1), and so
/// does MoveFileA of it (2). It then runs D.COM, whose exit code it puts
/// in the bits above them.
fn win32_program() -> Vec<u8> {
    // T.EXE at 0, T2.EXE at 10h, D.COM at 20h, a STARTUPINFO at 40h, a
    // PROCESS_INFORMATION at 90h and an exit code at 0A0h.
    let mut data = vec![0u8; 0x100];
    data[..5].copy_from_slice(b"T.EXE");
    data[0x10..0x16].copy_from_slice(b"T2.EXE");
    data[0x20..0x25].copy_from_slice(b"D.COM");
    data[0x40] = 68;
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let names: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &names)]).concat();
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let l = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let asm = |a: &mut CodeAssembler| -> Result<(), IcedError> {
        // Set bit `bit` of EBX if the call before failed with access
        // denied.
        let denied = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            let mut skip = a.create_label();
            a.test(eax, eax)?;
            a.jnz(skip)?;
            a.call(l.f("GetLastError"))?;
            a.cmp(eax, ERROR_ACCESS_DENIED)?;
            a.jne(skip)?;
            a.or(ebx, 1i32 << bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        a.xor(ebx, ebx)?;
        a.push(l.at(0))?;
        a.call(l.f("DeleteFileA"))?;
        denied(a, 0)?;
        a.push(l.at(0x10))?;
        a.push(l.at(0))?;
        a.call(l.f("MoveFileA"))?;
        denied(a, 1)?;

        a.push(l.at(0x90))?;
        a.push(l.at(0x40))?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0x20))?;
        a.push(0)?;
        a.call(l.f("CreateProcessA"))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90) as u64))?;
        a.call(l.f("WaitForSingleObject"))?;
        a.push(l.at(0xA0))?;
        a.push(dword_ptr(l.at(0x90) as u64))?;
        a.call(l.f("GetExitCodeProcess"))?;
        a.mov(eax, dword_ptr(l.at(0xA0) as u64))?;
        a.and(eax, 0x3F)?;
        a.shl(eax, 2)?;
        a.or(ebx, eax)?;
        a.push(ebx)?;
        a.call(l.f("ExitProcess"))?;
        a.int3()
    };
    asm(&mut a).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

/// D.COM, a DOS program that T.EXE runs, which ends with a bit for each
/// check on T.EXE that held: AH=41h (1), AX=7141h with SI=1 (2), AH=56h
/// (4) and AX=3D02h (8) fail with access denied (05h), AX=3D00h opens
/// the file (10h), and AX=6C00h opening it to read and write and AH=3Ch
/// both fail with 05h (20h).
fn dos_program() -> Vec<u8> {
    const NAME: u16 = 0x200;
    const NEW_NAME: u16 = 0x210;
    let mut a = CodeAssembler::new(16).unwrap();
    let asm = |a: &mut CodeAssembler| -> Result<(), IcedError> {
        // Set bit `bit` of BP if the call fails with 05h.
        let denied = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            let mut skip = a.create_label();
            a.mov(dx, NAME as u32)?;
            a.int(0x21)?;
            a.jnc(skip)?;
            a.cmp(ax, 0x05)?;
            a.jne(skip)?;
            a.or(bp, 1i32 << bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        a.xor(bp, bp)?;
        a.mov(ah, 0x41)?;
        denied(a, 0)?;
        a.mov(ax, 0x7141)?;
        a.mov(si, 1u32)?;
        a.xor(cx, cx)?;
        denied(a, 1)?;
        a.mov(ah, 0x56)?;
        a.mov(di, NEW_NAME as u32)?;
        denied(a, 2)?;
        a.mov(ax, 0x3D02)?;
        denied(a, 3)?;
        a.mov(ax, 0x3D00)?;
        a.mov(dx, NAME as u32)?;
        a.int(0x21)?;
        let mut end = a.create_label();
        a.jc(end)?;
        a.or(bp, 0x10)?;
        a.mov(bx, ax)?;
        a.mov(ah, 0x3E)?;
        a.int(0x21)?;
        a.set_label(&mut end)?;
        // 6Ch and 3Ch: bit 20h only if both are denied.
        a.mov(ax, 0x6C00)?;
        a.mov(bx, 0x0042u32)?;
        a.xor(cx, cx)?;
        a.mov(dx, 0x0001u32)?;
        a.mov(si, NAME as u32)?;
        a.int(0x21)?;
        let mut done = a.create_label();
        a.jnc(done)?;
        a.cmp(ax, 0x05)?;
        a.jne(done)?;
        a.mov(ah, 0x3C)?;
        a.xor(cx, cx)?;
        denied(a, 5)?;
        a.set_label(&mut done)?;
        a.mov(ax, bp)?;
        a.mov(ah, 0x4C)?;
        a.int(0x21)
    };
    asm(&mut a).unwrap();
    let mut com = a.assemble(0x100).unwrap();
    assert!(com.len() <= (NAME - 0x100) as usize);
    com.resize((NAME - 0x100) as usize, 0);
    com.extend_from_slice(b"T.EXE\0");
    com.resize((NEW_NAME - 0x100) as usize, 0);
    com.extend_from_slice(b"T2.EXE\0");
    com
}

/// E.COM, a DOS program that deletes T.EXE with AH=41h and ends with
/// the error, or 0 once it is gone.
fn delete_program() -> Vec<u8> {
    const NAME: u16 = 0x120;
    let mut a = CodeAssembler::new(16).unwrap();
    let asm = |a: &mut CodeAssembler| -> Result<(), IcedError> {
        let mut done = a.create_label();
        a.mov(ah, 0x41)?;
        a.mov(dx, NAME as u32)?;
        a.int(0x21)?;
        a.jc(done)?;
        a.xor(ax, ax)?;
        a.set_label(&mut done)?;
        a.mov(ah, 0x4C)?;
        a.int(0x21)
    };
    asm(&mut a).unwrap();
    let mut com = a.assemble(0x100).unwrap();
    assert!(com.len() <= (NAME - 0x100) as usize);
    com.resize((NAME - 0x100) as usize, 0);
    com.extend_from_slice(b"T.EXE\0");
    com
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_loaded_file").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// Run `program` from the shell until it ends: its exit code.
fn run(cpu: &mut Cpu, program: &str) -> u8 {
    assert!(cpu.load_executable(program, None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(cpu);
            return cpu.errorlevel;
        }
    }
    panic!("{program} didn't end");
}

#[test]
fn a_running_programs_file_cant_be_deleted_renamed_or_written() {
    let dir = scratch(
        "running",
        &[
            ("T.EXE", win32_program()),
            ("D.COM", dos_program()),
            ("E.COM", delete_program()),
        ],
    );
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    let code = run(&mut cpu, "T.EXE");
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
    assert!(dir.join("T.EXE").exists());
    assert!(!dir.join("T2.EXE").exists());
    // Once the program has ended, its file goes.
    assert_eq!(run(&mut cpu, "E.COM"), 0, "E.COM's delete of T.EXE");
    assert!(!dir.join("T.EXE").exists());
}
