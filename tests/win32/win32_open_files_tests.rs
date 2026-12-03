//! How many files a Win32 process can open. On Windows 9x, CONFIG.SYS's
//! FILES= sizes only DOS's System File Table, which DOS programs' opens
//! use; IFSMgr gives Win32 programs file handles as they need them. The
//! Sims 2 Body Shop holds about 125 .package files open and then opens
//! its graphics rules, which failed with ERROR_TOO_MANY_OPEN_FILES when
//! the built-in Windows kept Win32 opens to DOS's 127 entries (#2886).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const GENERIC_READ: i32 = 0x8000_0000_u32 as i32;
const FILE_SHARE_READ_WRITE: i32 = 3;
const OPEN_EXISTING: i32 = 3;
const FILE_ATTRIBUTE_NORMAL: i32 = 0x80;

/// How many times the program opens DATA.BIN: more than DOS's table has
/// entries, and fewer than an exit code can count.
const OPENS: i32 = 200;

const KERNEL32: &[&str] = &["CreateFileA", "CloseHandle", "ExitProcess"];

/// A console program that opens DATA.BIN `OPENS` times, keeping every
/// handle, and then closes those it got and ends with their count.
fn program() -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let names: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &names)]).concat();
    // The file's name at 0, the handles from 10h.
    let mut data = vec![0u8; 0x10 + 4 * OPENS as usize];
    data[..8].copy_from_slice(b"DATA.BIN");
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let f = |name: &str| {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut open = a.create_label();
    let mut failed = a.create_label();
    let mut close = a.create_label();
    let mut done = a.create_label();
    // EBX counts the handles got, ESI the opens left.
    a.xor(ebx, ebx).unwrap();
    a.mov(esi, OPENS).unwrap();
    a.set_label(&mut open).unwrap();
    a.push(0).unwrap();
    a.push(FILE_ATTRIBUTE_NORMAL).unwrap();
    a.push(OPEN_EXISTING).unwrap();
    a.push(0).unwrap();
    a.push(FILE_SHARE_READ_WRITE).unwrap();
    a.push(GENERIC_READ).unwrap();
    a.push(at(0)).unwrap();
    a.call(f("CreateFileA")).unwrap();
    a.cmp(eax, -1).unwrap();
    a.je(failed).unwrap();
    a.mov(dword_ptr(ebx * 4 + at(0x10)), eax).unwrap();
    a.inc(ebx).unwrap();
    a.set_label(&mut failed).unwrap();
    a.dec(esi).unwrap();
    a.jnz(open).unwrap();
    a.mov(edi, ebx).unwrap();
    a.set_label(&mut close).unwrap();
    a.test(edi, edi).unwrap();
    a.jz(done).unwrap();
    a.dec(edi).unwrap();
    a.push(dword_ptr(edi * 4 + at(0x10))).unwrap();
    a.call(f("CloseHandle")).unwrap();
    a.jmp(close).unwrap();
    a.set_label(&mut done).unwrap();
    a.push(ebx).unwrap();
    a.call(f("ExitProcess")).unwrap();
    a.int3().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

/// A machine with the built-in Windows on, T.EXE and DATA.BIN in C:'s
/// folder, and the shell loaded.
fn machine() -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_open_files");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program()).unwrap();
    fs::write(base.join("DATA.BIN"), b"data").unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    cpu
}

#[test]
fn a_win32_process_opens_more_files_than_dos_s_table_has() {
    let mut cpu = machine();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert_eq!(cpu.errorlevel, OPENS as u8);
            // The handles closed, a DOS program opens the file again.
            let psp = cpu.current_psp;
            let sft = cpu.bus.disk.open_file("DATA.BIN", 0x40, psp).unwrap();
            assert!(sft < rust_dos::disk::FILES);
            return;
        }
    }
    panic!("T.EXE didn't end");
}
