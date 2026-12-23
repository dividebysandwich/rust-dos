//! KERNEL32's local atom table: AddAtomA, FindAtomA, DeleteAtom and
//! GetAtomNameA. Each process has a table of its own, apart from the
//! global one (GlobalAddAtomA and the others), as the Windows 3.1
//! Programmer's Reference describes local atoms and as the Win32 API
//! keeps them. QuickTime 2.1's QTOLE32.DLL adds a local atom as it
//! starts (#2430).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const KERNEL32: &[&str] = &[
    "AddAtomA",
    "FindAtomA",
    "DeleteAtom",
    "GetAtomNameA",
    "GlobalAddAtomA",
    "GlobalFindAtomA",
    "GlobalDeleteAtom",
    "CreateProcessA",
    "WaitForSingleObject",
    "GetExitCodeProcess",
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

/// A console program importing KERNEL32's `KERNEL32` functions, with
/// the data `data` makes and the code `f` makes.
fn program(f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let names: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &names)]).concat();
    let data_rva = b.section(
        ".data",
        &data(),
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

/// Names at 0, 10h, 20h, 30h, 40h and 50h, C.EXE (a command line) at
/// 60h, a STARTUPINFO at 80h, a PROCESS_INFORMATION at 0D0h, an exit
/// code at 0E0h and a buffer at 100h.
fn data() -> Vec<u8> {
    let mut data = vec![0u8; 0x180];
    let names: [&[u8]; 7] = [
        b"QTOLE1234",
        b"qtole1234",
        b"QTOLE1234",
        b"#123",
        b"OnlyGlobal",
        b"OnlyLocal",
        b"C.EXE",
    ];
    for (i, name) in names.into_iter().enumerate() {
        data[0x10 * i..0x10 * i + name.len()].copy_from_slice(name);
    }
    data[0x80] = 68; // STARTUPINFO's cb
    data
}

/// Sets bit `bit` of EBX when the last comparison found them equal.
fn bit_if_equal(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    a.sete(al)?;
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

fn call1(a: &mut CodeAssembler, l: &Layout, f: &str, arg: i32) -> Result<(), IcedError> {
    a.push(arg)?;
    a.call(l.f(f))
}

fn exit_with_ebx(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.push(ebx)?;
    a.call(l.f("ExitProcess"))?;
    a.int3()
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_local_atoms").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// Runs T.EXE of `files` with the built-in Windows to its end: its exit
/// code.
fn run(test: &str, files: &[(&str, Vec<u8>)]) -> u8 {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert!(!cpu.bus.win32.active());
            crate::assert_ended_by_itself(&cpu);
            return cpu.errorlevel;
        }
    }
    panic!("T.EXE didn't end");
}

/// A name's local atom is a string atom (bit 0); the name in other case
/// gives the same atom (bit 1); FindAtomA finds it (bit 2);
/// GetAtomNameA gives the name as it was first added (bit 3); after two
/// adds, one delete leaves it and a second takes it out (bit 4); "#123"
/// and MAKEINTATOM(77) are integer atoms (bit 5).
#[test]
fn local_atoms_count_their_adds_and_deletes() {
    let exe = program(|a, l| {
        let mut name_checked = a.create_label();
        let mut deletes_checked = a.create_label();
        a.xor(ebx, ebx)?;
        call1(a, l, "AddAtomA", l.at(0))?;
        a.mov(esi, eax)?;
        a.cmp(eax, 0xC000)?;
        a.setae(al)?;
        a.movzx(eax, al)?;
        a.or(ebx, eax)?;
        call1(a, l, "AddAtomA", l.at(0x10))?;
        a.cmp(eax, esi)?;
        bit_if_equal(a, 1)?;
        call1(a, l, "FindAtomA", l.at(0x20))?;
        a.cmp(eax, esi)?;
        bit_if_equal(a, 2)?;
        a.push(64)?;
        a.push(l.at(0x100))?;
        a.push(esi)?;
        a.call(l.f("GetAtomNameA"))?;
        a.cmp(eax, 9)?;
        a.jne(name_checked)?;
        a.cmp(dword_ptr(l.at(0x100) as u64), 0x4C4F_5451)?; // "QTOL"
        bit_if_equal(a, 3)?;
        a.set_label(&mut name_checked)?;
        call1(a, l, "DeleteAtom", 0)?;
        a.push(esi)?;
        a.call(l.f("DeleteAtom"))?;
        call1(a, l, "FindAtomA", l.at(0))?;
        a.cmp(eax, esi)?;
        a.jne(deletes_checked)?;
        a.push(esi)?;
        a.call(l.f("DeleteAtom"))?;
        call1(a, l, "FindAtomA", l.at(0))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 4)?;
        a.set_label(&mut deletes_checked)?;
        call1(a, l, "AddAtomA", l.at(0x30))?;
        a.mov(esi, eax)?;
        call1(a, l, "AddAtomA", 77)?;
        a.cmp(eax, 77)?;
        a.sete(al)?;
        a.cmp(esi, 123)?;
        a.sete(cl)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 5)?;
        a.or(ebx, eax)?;
        exit_with_ebx(a, l)
    });
    let code = run("count", &[("T.EXE", exe)]);
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

/// The local table and the global one are apart: a global atom isn't
/// found by FindAtomA (bit 0), a local one isn't found by
/// GlobalFindAtomA (bit 1), and each is found in its own (bits 2 and 3).
#[test]
fn local_atoms_are_apart_from_global_ones() {
    let exe = program(|a, l| {
        a.xor(ebx, ebx)?;
        call1(a, l, "GlobalAddAtomA", l.at(0x40))?;
        a.mov(esi, eax)?;
        call1(a, l, "AddAtomA", l.at(0x50))?;
        a.mov(edi, eax)?;
        call1(a, l, "FindAtomA", l.at(0x40))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 0)?;
        call1(a, l, "GlobalFindAtomA", l.at(0x50))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 1)?;
        call1(a, l, "GlobalFindAtomA", l.at(0x40))?;
        a.cmp(eax, esi)?;
        bit_if_equal(a, 2)?;
        call1(a, l, "FindAtomA", l.at(0x50))?;
        a.cmp(eax, edi)?;
        bit_if_equal(a, 3)?;
        a.push(esi)?;
        a.call(l.f("GlobalDeleteAtom"))?;
        exit_with_ebx(a, l)
    });
    let code = run("apart", &[("T.EXE", exe)]);
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
}

/// Each process has its own local table. T.EXE adds a local atom, then
/// starts C.EXE, which ends with 1 when FindAtomA doesn't find the name
/// and with 2 when it does, then adds the name and deletes it in its own
/// table. T.EXE ends with the child's code, and 4 more when its own atom
/// is still there after the child.
#[test]
fn each_process_has_its_own_local_atoms() {
    let child = program(|a, l| {
        let mut found = a.create_label();
        let mut done = a.create_label();
        call1(a, l, "FindAtomA", l.at(0))?;
        a.test(eax, eax)?;
        a.jne(found)?;
        a.mov(ebx, 1)?;
        a.jmp(done)?;
        a.set_label(&mut found)?;
        a.mov(ebx, 2)?;
        a.set_label(&mut done)?;
        call1(a, l, "AddAtomA", l.at(0))?;
        a.push(eax)?;
        a.call(l.f("DeleteAtom"))?;
        exit_with_ebx(a, l)
    });
    let parent = program(|a, l| {
        call1(a, l, "AddAtomA", l.at(0))?;
        a.mov(esi, eax)?;
        a.push(l.at(0xD0))?;
        a.push(l.at(0x80))?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0x60))?;
        a.push(0)?;
        a.call(l.f("CreateProcessA"))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0xD0) as u64))?;
        a.call(l.f("WaitForSingleObject"))?;
        a.push(l.at(0xE0))?;
        a.push(dword_ptr(l.at(0xD0) as u64))?;
        a.call(l.f("GetExitCodeProcess"))?;
        a.mov(ebx, dword_ptr(l.at(0xE0) as u64))?;
        call1(a, l, "FindAtomA", l.at(0))?;
        a.cmp(eax, esi)?;
        bit_if_equal(a, 2)?;
        exit_with_ebx(a, l)
    });
    let code = run("processes", &[("T.EXE", parent), ("C.EXE", child)]);
    assert_eq!(code, 5, "1: the child didn't find it, 2: it did; 4: kept");
}
