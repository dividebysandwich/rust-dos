//! The built-in DLLs as files in the built-in Windows's system directory,
//! C:\WINDOWS\SYSTEM: programs open, read, search and look for them as
//! files, read their PE headers and export directories, and can't write
//! them. The programs are PE files made with rust-dos-pe's builder, their
//! code assembled with iced; each sets a bit of its exit code for each
//! check that passes.

use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::voodoo::Board;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

const BASE: u32 = 0x40_0000;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const CREATE_NEW: u32 = 1;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const OF_EXIST: u32 = 0x4000;
const ERROR_DLL_NOT_FOUND: u32 = 1157;

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    names: Vec<&'static str>,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> u32 {
        self.data + offset
    }

    /// The import address table slot of the function `name`.
    fn import(&self, name: &str) -> AsmMemoryOperand {
        let i = self.names.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

/// A program importing `imports`, with `data` and the code `f` makes.
fn program(
    imports: &[(&str, &[&'static str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    program_on(Builder::exe(BASE), imports, data, f)
}

/// `program`, on an image that has resources already.
fn program_on(
    mut b: Builder,
    imports: &[(&str, &[&'static str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = imports
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        names: imports
            .iter()
            .flat_map(|(_, n)| n.iter().copied())
            .collect(),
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

/// A C: drive for the test `name` with `files` on it, by their paths
/// there.
fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_dll_files").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    base
}

/// Run `program` as C:\T.EXE on a machine with the built-in Windows, the
/// 3dfx card `board` and `files` on C:, to its end: its exit code. The
/// programs print nothing: an exception, which ends a program with exit
/// code FFh, prints a message.
fn run(test: &str, board: Option<Board>, files: &[(&str, &[u8])], program: Vec<u8>) -> u8 {
    run_logged(test, board, files, program).0
}

/// `run`, and the lines the emulator logged meanwhile.
fn run_logged(
    test: &str,
    board: Option<Board>,
    files: &[(&str, &[u8])],
    program: Vec<u8>,
) -> (u8, Vec<String>) {
    let (cpu, lines) = run_machine(test, board, files, program);
    (cpu.errorlevel, lines)
}

/// `run_logged`, with the machine as the program left it in place of its
/// exit code.
fn run_machine(
    test: &str,
    board: Option<Board>,
    files: &[(&str, &[u8])],
    program: Vec<u8>,
) -> (Box<Cpu>, Vec<String>) {
    run_machine_on(test, None, board, files, program)
}

/// `run_machine` under the version of Windows `version`, or the default.
fn run_machine_on(
    test: &str,
    version: Option<WindowsVersion>,
    board: Option<Board>,
    files: &[(&str, &[u8])],
    program: Vec<u8>,
) -> (Box<Cpu>, Vec<String>) {
    run_configured(test, version, board, files, program, |_| {})
}

fn run_configured(
    test: &str,
    version: Option<WindowsVersion>,
    board: Option<Board>,
    files: &[(&str, &[u8])],
    program: Vec<u8>,
    configure: impl FnOnce(&mut Cpu),
) -> (Box<Cpu>, Vec<String>) {
    let mut all = files.to_vec();
    all.push(("T.EXE", &program));
    let mut cpu = Cpu::new(scratch(test, &all));
    configure(&mut cpu);
    if let Some(version) = version {
        cpu.bus.win32.version = version;
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    let lines = log.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        lines.borrow_mut().push(line.to_string())
    }));
    cpu.bus.win32.enabled = true;
    cpu.bus.configure_voodoo(board);
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let console = cpu.host_console.as_ref().unwrap();
            let printed = [&console.stdout[..], &console.stderr[..]].concat();
            assert!(printed.is_empty(), "{}", String::from_utf8_lossy(&printed));
            let lines = log.borrow().clone();
            return (cpu, lines);
        }
    }
    let console = cpu.host_console.as_ref().unwrap();
    panic!(
        "the program didn't end: {}",
        String::from_utf8_lossy(&console.stdout)
    );
}

/// Call `slot` with `args`, pushed last first.
fn call(a: &mut CodeAssembler, slot: AsmMemoryOperand, args: &[u32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.call(slot)
}

/// Set bit `bit` of EBX if the flags say not equal (`ne`) or equal.
fn check(a: &mut CodeAssembler, ne: bool, bit: u32) -> Result<(), IcedError> {
    if ne {
        a.setne(al)?;
    } else {
        a.sete(al)?;
    }
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

/// Set bit `bit` of EBX if the call just made failed with `error`.
fn failed_with(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: u32,
    error: u32,
    bit: u32,
) -> Result<(), IcedError> {
    let mut done = a.create_label();
    a.cmp(eax, fail as i32)?;
    a.jne(done)?;
    a.call(l.import("GetLastError"))?;
    a.cmp(eax, error as i32)?;
    check(a, false, bit)?;
    a.set_label(&mut done)?;
    Ok(())
}

/// Put `bytes` at `offset` of `data`.
fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    data[offset..offset + bytes.len()].copy_from_slice(bytes);
}

const KERNEL32: &[&str] = &[
    "CreateFileA",
    "ReadFile",
    "GetFileSize",
    "CloseHandle",
    "GetFileAttributesA",
    "SetFileAttributesA",
    "FindFirstFileA",
    "FindNextFileA",
    "FindClose",
    "OpenFile",
    "DeleteFileA",
    "MoveFileA",
    "CopyFileA",
    "LoadLibraryA",
    "GetProcAddress",
    "GetLastError",
];

const DDRAW: &[u8] = b"C:\\WINDOWS\\SYSTEM\\DDRAW.DLL\0";

/// LucasArts' launchers look for this file before starting the game.
/// It is part of the installed DirectX, not a file the game supplies.
#[test]
fn finds_directsound_vxd_in_the_system_directory() {
    let path = b"C:\\WINDOWS\\SYSTEM\\DSOUND.VXD\0";
    let mut data = vec![0; 0x200];
    put(&mut data, 0, path);
    let probe = program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import("FindFirstFileA"), &[l.at(0), l.at(0x40)])?;
        a.cmp(eax, -1)?;
        check(a, true, 0)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0)])?;
        a.cmp(eax, -1)?;
        check(a, true, 1)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let code = run("dsound_vxd", None, &[], probe);
    assert_eq!(code, 3, "the lookups that failed: {:02b}", !code & 3);
}

// The data of the program that reads DDRAW.DLL.
const NAME: u32 = 0x40;
const MODULE: u32 = 0x60;
const COUNT: u32 = 0x80;
const HANDLE: u32 = 0x84;
const SIZE: u32 = 0x88;
const SECTIONS: u32 = 0x90;
const SECTION_COUNT: u32 = 0x94;
const EXPORTS: u32 = 0x98;
const INDEX: u32 = 0x9C;
const FUNCTION: u32 = 0xA0;
const LOADED: u32 = 0xA4;
const BUFFER: u32 = 0x1000;
const BUFFER_SIZE: usize = 0x4_0000;

/// Reads C:\WINDOWS\SYSTEM\DDRAW.DLL whole, checks its MZ and PE headers,
/// and finds DirectDrawCreate by walking its export directory through
/// the section table: the RVA it has there is where GetProcAddress finds
/// it in the DLL LoadLibrary loaded, whose base is the file's image base.
fn reads_ddraw() -> Vec<u8> {
    let mut data = vec![0; BUFFER as usize + BUFFER_SIZE];
    put(&mut data, 0, DDRAW);
    put(&mut data, NAME as usize, b"DirectDrawCreate\0");
    put(&mut data, MODULE as usize, b"DDRAW.DLL\0");
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        let var = |offset: u32| dword_ptr(l.at(offset) as u64);
        let buffer = at(BUFFER);
        let mut to_pointer = a.create_label();
        a.xor(ebx, ebx)?;
        let open = [
            at(0),
            GENERIC_READ,
            FILE_SHARE_READ,
            0,
            OPEN_EXISTING,
            0x80,
            0,
        ];
        call(a, l.import("CreateFileA"), &open)?;
        a.mov(var(HANDLE), eax)?;
        a.cmp(eax, -1)?;
        check(a, true, 0)?;
        a.push(0)?;
        a.push(var(HANDLE))?;
        a.call(l.import("GetFileSize"))?;
        a.mov(var(SIZE), eax)?;
        a.push(0)?;
        a.push(at(COUNT) as i32)?;
        a.push(var(SIZE))?;
        a.push(buffer as i32)?;
        a.push(var(HANDLE))?;
        a.call(l.import("ReadFile"))?;
        a.mov(eax, var(COUNT))?;
        a.cmp(eax, 0x1000)?;
        a.setg(al)?;
        a.mov(ecx, var(COUNT))?;
        a.cmp(ecx, var(SIZE))?;
        a.sete(cl)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.push(var(HANDLE))?;
        a.call(l.import("CloseHandle"))?;
        a.cmp(word_ptr(buffer as u64), 0x5A4D)?;
        check(a, false, 2)?;
        a.mov(edi, dword_ptr((buffer + 0x3C) as u64))?;
        a.add(edi, buffer as i32)?;
        a.cmp(dword_ptr(edi), 0x4550)?;
        check(a, false, 3)?;
        // The section table, after the optional header.
        a.movzx(ecx, word_ptr(edi + 6))?;
        a.mov(var(SECTION_COUNT), ecx)?;
        a.movzx(eax, word_ptr(edi + 20))?;
        a.lea(eax, ptr(edi + eax + 24))?;
        a.mov(var(SECTIONS), eax)?;
        // The export directory: the first data directory.
        a.mov(edx, dword_ptr(edi + 24 + 96))?;
        a.call(to_pointer)?;
        a.mov(var(EXPORTS), eax)?;
        a.test(eax, eax)?;
        check(a, true, 4)?;
        let mut next = a.create_label();
        let mut found = a.create_label();
        let mut missing = a.create_label();
        a.mov(var(INDEX), 0)?;
        a.set_label(&mut next)?;
        a.mov(eax, var(EXPORTS))?;
        a.test(eax, eax)?;
        a.jz(missing)?;
        a.mov(ecx, var(INDEX))?;
        a.cmp(ecx, dword_ptr(eax + 24))?;
        a.jae(missing)?;
        a.mov(edx, dword_ptr(eax + 32))?;
        a.call(to_pointer)?;
        a.mov(ecx, var(INDEX))?;
        a.mov(edx, dword_ptr(eax + ecx * 4))?;
        a.call(to_pointer)?;
        a.mov(esi, eax)?;
        a.mov(edi, at(NAME) as i32)?;
        a.mov(ecx, 17)?;
        a.cld()?;
        a.repe().cmpsb()?;
        a.je(found)?;
        a.inc(var(INDEX))?;
        a.jmp(next)?;
        a.set_label(&mut found)?;
        a.mov(eax, var(EXPORTS))?;
        a.mov(edx, dword_ptr(eax + 36))?;
        a.call(to_pointer)?;
        a.mov(ecx, var(INDEX))?;
        a.movzx(ecx, word_ptr(eax + ecx * 2))?;
        a.mov(var(INDEX), ecx)?;
        a.mov(eax, var(EXPORTS))?;
        a.mov(edx, dword_ptr(eax + 28))?;
        a.call(to_pointer)?;
        a.mov(ecx, var(INDEX))?;
        a.mov(eax, dword_ptr(eax + ecx * 4))?;
        a.mov(var(FUNCTION), eax)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut missing)?;
        // The DLL LoadLibrary gives, at the file's image base, has it
        // there.
        call(a, l.import("LoadLibraryA"), &[at(MODULE)])?;
        a.mov(var(LOADED), eax)?;
        a.push(at(NAME) as i32)?;
        a.push(eax)?;
        a.call(l.import("GetProcAddress"))?;
        a.sub(eax, var(LOADED))?;
        a.cmp(eax, var(FUNCTION))?;
        check(a, false, 6)?;
        a.mov(edi, dword_ptr((buffer + 0x3C) as u64))?;
        a.mov(eax, dword_ptr(edi + (buffer as i32 + 24 + 28)))?;
        a.cmp(eax, var(LOADED))?;
        check(a, false, 7)?;
        a.mov(eax, ebx)?;
        a.ret()?;

        // EAX = where the RVA EDX is in the buffer, by the section that
        // has it; 0 if none does.
        a.set_label(&mut to_pointer)?;
        let mut section = a.create_label();
        let mut skip = a.create_label();
        a.mov(esi, var(SECTIONS))?;
        a.mov(ecx, var(SECTION_COUNT))?;
        a.set_label(&mut section)?;
        a.mov(eax, edx)?;
        a.sub(eax, dword_ptr(esi + 12))?;
        a.jb(skip)?;
        a.cmp(eax, dword_ptr(esi + 16))?;
        a.jae(skip)?;
        a.add(eax, dword_ptr(esi + 20))?;
        a.add(eax, buffer as i32)?;
        a.ret()?;
        a.set_label(&mut skip)?;
        a.add(esi, 40)?;
        a.dec(ecx)?;
        a.jnz(section)?;
        a.xor(eax, eax)?;
        a.ret()
    })
}

#[test]
fn ddraw_dll_is_a_pe_file_whose_exports_are_the_loaded_dlls() {
    assert_eq!(run("ddraw", None, &[], reads_ddraw()), 0xFF);
}

/// Looks for DDRAW.DLL with GetFileAttributes, FindFirstFile and
/// OpenFile, lists the system directory, and looks for GLIDE2X.DLL and
/// MSIMG32.DLL, which the machine, a Windows 95 one without a 3dfx card,
/// doesn't have.
fn finds_ddraw() -> Vec<u8> {
    let mut data = vec![0; 0x800];
    put(&mut data, 0, DDRAW);
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\0");
    put(&mut data, 0x60, b"C:\\WINDOWS\\SYSTEM\\*.DLL\0");
    put(&mut data, 0x80, b"C:\\WINDOWS\\SYSTEM\\GLIDE2X.DLL\0");
    put(&mut data, 0xA0, b"C:\\WINDOWS\\SYSTEM\\MSIMG32.DLL\0");
    put(&mut data, 0xC0, b"C:\\WINDOWS\\*.*\0");
    // WIN32_FIND_DATA at 200h, an OFSTRUCT at 400h, a count at 600h.
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        call(a, l.import("GetFileAttributesA"), &[at(0)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 0)?;
        call(a, l.import("GetFileAttributesA"), &[at(0x40)])?;
        a.cmp(eax, 0x10)?;
        check(a, false, 1)?;
        // Found by its name, with its size.
        call(a, l.import("FindFirstFileA"), &[at(0), at(0x200)])?;
        a.push(eax)?;
        a.call(l.import("FindClose"))?;
        a.cmp(
            dword_ptr(at(0x200 + 44) as u64),
            u32::from_le_bytes(*b"DDRA") as i32,
        )?;
        a.sete(al)?;
        a.cmp(dword_ptr(at(0x200 + 32) as u64), 0x1000)?;
        a.seta(cl)?;
        a.and(al, cl)?;
        a.cmp(dword_ptr(at(0x200) as u64), 0x20)?;
        a.sete(cl)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 2)?;
        a.or(ebx, eax)?;
        // The listing has the built-in DLLs: KERNEL32 to MPR.
        let mut more = a.create_label();
        let mut done = a.create_label();
        call(a, l.import("FindFirstFileA"), &[at(0x60), at(0x200)])?;
        a.mov(esi, eax)?;
        a.cmp(esi, -1)?;
        a.je(done)?;
        a.set_label(&mut more)?;
        a.inc(dword_ptr(at(0x600) as u64))?;
        a.push(at(0x200) as i32)?;
        a.push(esi)?;
        a.call(l.import("FindNextFileA"))?;
        a.test(eax, eax)?;
        a.jnz(more)?;
        a.push(esi)?;
        a.call(l.import("FindClose"))?;
        a.set_label(&mut done)?;
        a.cmp(dword_ptr(at(0x600) as u64), 20)?;
        a.setae(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 3)?;
        a.or(ebx, eax)?;
        call(a, l.import("OpenFile"), &[at(0), at(0x400), OF_EXIST])?;
        a.cmp(eax, 1)?;
        check(a, false, 4)?;
        call(a, l.import("GetFileAttributesA"), &[at(0x80)])?;
        a.cmp(eax, -1)?;
        check(a, false, 5)?;
        call(a, l.import("GetFileAttributesA"), &[at(0xA0)])?;
        a.cmp(eax, -1)?;
        check(a, false, 6)?;
        // C:\WINDOWS lists SYSTEM, by its whole name: SYSTEM.INI, a file
        // listed before the directories, starts the same way.
        call(a, l.import("FindFirstFileA"), &[at(0xC0), at(0x200)])?;
        a.mov(esi, eax)?;
        let mut next = a.create_label();
        let mut other = a.create_label();
        let mut end = a.create_label();
        a.set_label(&mut next)?;
        a.cmp(
            dword_ptr(at(0x200 + 44) as u64),
            u32::from_le_bytes(*b"SYST") as i32,
        )?;
        a.jne(other)?;
        a.cmp(
            dword_ptr(at(0x200 + 47) as u64),
            u32::from_le_bytes(*b"TEM\0") as i32,
        )?;
        a.je(end)?;
        a.set_label(&mut other)?;
        a.push(at(0x200) as i32)?;
        a.push(esi)?;
        a.call(l.import("FindNextFileA"))?;
        a.test(eax, eax)?;
        a.jnz(next)?;
        a.set_label(&mut end)?;
        a.cmp(dword_ptr(at(0x200) as u64), 0x10)?;
        check(a, false, 7)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn the_system_directory_shows_the_built_in_dlls_as_files() {
    assert_eq!(run("find", None, &[], finds_ddraw()), 0xFF);
}

#[test]
fn find_data_leaves_the_padding_after_its_last_field() {
    // WIN32_FIND_DATAA's fields end with cAlternateFileName, at 318;
    // Windows 95 writes them and leaves the 2 bytes of padding after
    // them alone. Encarta 97's Wise setup keeps a string right after a
    // struct of 318 bytes (#1965).
    assert_eq!(run("find_tail", None, &[], keeps_find_tail()), 3);
}

/// Searches C:\WINDOWS\SYSTEM with FindFirstFileA and FindNextFileA.
/// Before each call the dword at 316 holds 0x5AA5FFFF: the call must
/// succeed, clear the end of cAlternateFileName (316-317, past the
/// short names of the DLLs there) and leave the padding (318-319).
fn keeps_find_tail() -> Vec<u8> {
    let mut data = vec![0; 0x800];
    put(&mut data, 0x60, b"C:\\WINDOWS\\SYSTEM\\*.DLL\0");
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        let tail = at(0x200 + 316) as u64;
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(tail), 0x5AA5_FFFFu32 as i32)?;
        call(a, l.import("FindFirstFileA"), &[at(0x60), at(0x200)])?;
        a.mov(esi, eax)?;
        a.cmp(eax, -1)?;
        a.setne(cl)?;
        a.cmp(dword_ptr(tail), 0x5AA5_0000)?;
        a.sete(al)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.or(ebx, eax)?;
        a.mov(dword_ptr(tail), 0x5AA5_FFFFu32 as i32)?;
        a.push(at(0x200) as i32)?;
        a.push(esi)?;
        a.call(l.import("FindNextFileA"))?;
        a.test(eax, eax)?;
        a.setne(cl)?;
        a.cmp(dword_ptr(tail), 0x5AA5_0000)?;
        a.sete(al)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.push(esi)?;
        a.call(l.import("FindClose"))?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// Opens GLIDE2X.DLL as MPROFILE.EXE does, with CreateFileA and with
/// MSVCRT's fopen "rb", and loads it.
fn finds_glide() -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\WINDOWS\\SYSTEM\\GLIDE2X.DLL\0");
    put(&mut data, 0x40, b"rb\0");
    put(&mut data, 0x50, b"GLIDE2X.DLL\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", KERNEL32),
        ("MSVCRT.DLL", &["fopen", "fclose"]),
    ];
    program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        let open = [
            at(0),
            GENERIC_READ,
            FILE_SHARE_READ,
            0,
            OPEN_EXISTING,
            0x80,
            0,
        ];
        call(a, l.import("CreateFileA"), &open)?;
        a.cmp(eax, -1)?;
        check(a, true, 0)?;
        call(a, l.import("fopen"), &[at(0), at(0x40)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        call(a, l.import("LoadLibraryA"), &[at(0x50)])?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn glide2x_dll_is_there_with_a_3dfx_card_alone() {
    assert_eq!(run("glide", Some(Board::Voodoo2), &[], finds_glide()), 7);
    assert_eq!(
        run("glide-voodoo3", Some(Board::Voodoo3), &[], finds_glide()),
        7
    );
    assert_eq!(run("no-glide", None, &[], finds_glide()), 0);
}

/// Loads `path`, a DLL that isn't there, and checks that the load fails
/// with ERROR_DLL_NOT_FOUND. Wine's tests record that code for Windows 9x
/// when a DLL named without a path is missing; a full path to a missing
/// file is taken to fail the same way.
fn loads_a_missing_file(path: &str) -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, path.as_bytes());
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        failed_with(a, l, 0, ERROR_DLL_NOT_FOUND, 0)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// The line the emulator logs for the failed load of `path`, by the test
/// `test`.
fn missing_file_line(test: &str, path: &str) -> String {
    let (exit, log) = run_logged(test, None, &[], loads_a_missing_file(path));
    assert_eq!(exit, 1, "{}", path);
    let failed = format!("LoadLibrary({}) failed", path);
    log.into_iter()
        .find(|l| l.contains(&failed))
        .expect("the failed load's line")
}

/// A DLL a program loads by a path outside the Windows and system
/// directories is a file of its own: when it isn't there, the load fails,
/// and the log says the file is missing, since there is nothing the
/// built-in Windows lacks. No One Lives Forever loads the language DLL
/// it looks for in its rez files and doesn't find this way.
#[test]
fn a_missing_dll_file_is_logged_as_missing() {
    let line = missing_file_line("missing", r"C:\WINDOWS\TEMP\CRESL.DLL");
    assert!(line.ends_with("and there is no such file."), "{}", line);
}

/// A missing DLL by a path into the system or the Windows directory may
/// be one that Windows has there, so the log says the built-in Windows
/// lacks it.
#[test]
fn a_missing_windows_dll_is_logged_as_lacking() {
    for (test, path) in [
        ("missing-system", r"C:\WINDOWS\SYSTEM\NOSUCH.DLL"),
        ("missing-windows", r"C:\WINDOWS\TWAIN_32.DLL"),
    ] {
        let line = missing_file_line(test, path);
        let lacking = "which the built-in Windows doesn't have yet.";
        assert!(line.ends_with(lacking), "{}", line);
    }
}

/// Starts C:\NOSUCH.EXE, which isn't there, by a command line alone, as
/// Devastation's setup starts an OpenAL installer its disc doesn't have
/// (#2698), and checks that CreateProcessA fails with
/// ERROR_FILE_NOT_FOUND: bit 0 of the exit code.
fn starts_a_missing_program() -> Vec<u8> {
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\NOSUCH.EXE -s\0");
    // STARTUPINFOA at 0x40, its size first, PROCESS_INFORMATION at 0x90.
    data[0x40] = 68;
    let kernel32: &[&str] = &["CreateProcessA", "GetLastError"];
    program(&[("KERNEL32.DLL", kernel32)], &data, |a, l| {
        a.xor(ebx, ebx)?;
        let args = [0, l.at(0), 0, 0, 0, 0, 0, 0, l.at(0x40), l.at(0x90)];
        call(a, l.import("CreateProcessA"), &args)?;
        failed_with(a, l, 0, ERROR_FILE_NOT_FOUND, 0)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// A CreateProcessA that fails logs the application name and the command
/// line it was given, and the error: the API trace shows only the
/// strings' addresses, which the program may have reused by the time the
/// log is read.
#[test]
fn a_failed_create_process_logs_its_strings() {
    let test = "create-process-missing";
    let (exit, log) = run_logged(test, None, &[], starts_a_missing_program());
    assert_eq!(exit, 1, "CreateProcessA's result or error");
    let expected = concat!(
        r"[W32] CreateProcessA failed with error 2: application none, ",
        r#"command line "C:\NOSUCH.EXE -s", directory none"#,
    );
    assert!(log.iter().any(|l| l == expected), "{log:#?}");
}

/// Changes the attributes of DDRAW.DLL, deletes it, renames it to
/// OTHER.DLL, copies T.EXE over it and makes a file beside it, as setups
/// do with Windows' own DLLs. A bit of the exit code for each that works
/// as on Windows 98, where the files are writable.
fn writes_ddraw() -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, DDRAW);
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\\OTHER.DLL\0");
    put(&mut data, 0x60, b"C:\\T.EXE\0");
    put(&mut data, 0x80, b"C:\\WINDOWS\\SYSTEM\\NEW.DLL\0");
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        // An archive file, whose attributes can be set.
        call(a, l.import("GetFileAttributesA"), &[at(0)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 0)?;
        call(
            a,
            l.import("SetFileAttributesA"),
            &[at(0), FILE_ATTRIBUTE_NORMAL],
        )?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        // Deleted, it is still there: the built-in one can't go.
        call(a, l.import("DeleteFileA"), &[at(0)])?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        // Renamed, OTHER.DLL is a copy.
        call(a, l.import("MoveFileA"), &[at(0), at(0x40)])?;
        a.test(eax, eax)?;
        check(a, true, 3)?;
        // A copy over it takes its place.
        call(a, l.import("CopyFileA"), &[at(0x60), at(0), 0])?;
        a.test(eax, eax)?;
        check(a, true, 4)?;
        // A file of its own beside it.
        let new = [at(0x80), GENERIC_WRITE, 0, 0, CREATE_NEW, 0x80, 0];
        call(a, l.import("CreateFileA"), &new)?;
        a.cmp(eax, -1)?;
        check(a, true, 5)?;
        a.push(eax)?;
        a.call(l.import("CloseHandle"))?;
        a.or(ebx, 0xC0)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// Windows 98's DLLs in the system directory are files like others: a
/// setup can copy over them, and the copy is a file of the drive's. The
/// built-in one stays there until then, and deleting it does nothing.
#[test]
fn a_built_in_dll_file_can_be_written_over() {
    assert_eq!(run("write", None, &[], writes_ddraw()), 0xFF);
    let system = PathBuf::from("target/test_win32_dll_files/write/WINDOWS/SYSTEM");
    let other = fs::read(system.join("OTHER.DLL")).unwrap();
    assert_eq!(&other[..2], b"MZ");
    let exe = fs::read("target/test_win32_dll_files/write/T.EXE").unwrap();
    assert_eq!(fs::read(system.join("DDRAW.DLL")).unwrap(), exe);
    assert!(system.join("NEW.DLL").is_file());
}

/// Copies T.EXE to a temporary name beside DDRAW.DLL, deletes DDRAW.DLL
/// and moves the copy to its name, as InstallShield 6 puts a shared DLL
/// in place (Leadfoot's setup with its MSVCRT.DLL, #2183). Then makes
/// another copy and moves it there too, which DDRAW.DLL, now a file of
/// the drive's, refuses. A bit of the exit code for each call that works
/// as on Windows 98.
fn moves_over_ddraw() -> Vec<u8> {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let mut data = vec![0; 0x100];
    put(&mut data, 0, DDRAW);
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\\DDRA60bd.rra\0");
    put(&mut data, 0x60, b"C:\\T.EXE\0");
    put(&mut data, 0x80, b"C:\\WINDOWS\\SYSTEM\\DDRA60bc.rra\0");
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        call(a, l.import("CopyFileA"), &[at(0x60), at(0x40), 1])?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        call(a, l.import("DeleteFileA"), &[at(0)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        call(a, l.import("MoveFileA"), &[at(0x40), at(0)])?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        call(a, l.import("CopyFileA"), &[at(0x60), at(0x80), 1])?;
        a.test(eax, eax)?;
        check(a, true, 3)?;
        call(a, l.import("MoveFileA"), &[at(0x80), at(0)])?;
        failed_with(a, l, 0, ERROR_ALREADY_EXISTS, 4)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// A file moved to a built-in DLL's name, after the DLL was deleted,
/// takes its place: the delete succeeded, so the name is free as far as
/// the setup can tell. A file the drive has there takes the name, as on
/// Windows 98.
#[test]
fn a_file_moved_over_a_deleted_built_in_dll_takes_its_place() {
    assert_eq!(run("move-over", None, &[], moves_over_ddraw()), 0x1F);
    let base = PathBuf::from("target/test_win32_dll_files/move-over");
    let system = base.join("WINDOWS/SYSTEM");
    let exe = fs::read(base.join("T.EXE")).unwrap();
    assert_eq!(fs::read(system.join("DDRAW.DLL")).unwrap(), exe);
    assert!(!system.join("DDRA60bd.rra").exists());
    assert!(system.join("DDRA60bc.rra").is_file());
}

/// Copies T.EXE to a temporary name beside DDRAW.DLL, then removes
/// DDRAW.DLL and renames the copy to its name with msvcrt's remove and
/// rename. A bit of the exit code for each call that succeeds.
fn renames_over_ddraw() -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, DDRAW);
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\\DDRA60bd.rra\0");
    put(&mut data, 0x60, b"C:\\T.EXE\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", KERNEL32),
        ("MSVCRT.DLL", &["remove", "rename"]),
    ];
    program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        call(a, l.import("CopyFileA"), &[at(0x60), at(0x40), 1])?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        call(a, l.import("remove"), &[at(0)])?;
        a.add(esp, 4)?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        call(a, l.import("rename"), &[at(0x40), at(0)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// msvcrt's rename puts a file in a removed built-in DLL's place, as
/// MoveFileA, which it calls on Windows 98, does.
#[test]
fn a_file_renamed_over_a_removed_built_in_dll_takes_its_place() {
    assert_eq!(run("rename-over", None, &[], renames_over_ddraw()), 7);
    let base = PathBuf::from("target/test_win32_dll_files/rename-over");
    let system = base.join("WINDOWS/SYSTEM");
    let exe = fs::read(base.join("T.EXE")).unwrap();
    assert_eq!(fs::read(system.join("DDRAW.DLL")).unwrap(), exe);
    assert!(!system.join("DDRA60bd.rra").exists());
}

/// Reads the first 8 bytes of DDRAW.DLL, looks for it, and for DSOUND.DLL
/// beside it.
fn reads_host_ddraw() -> Vec<u8> {
    let mut data = vec![0; 0x600];
    put(&mut data, 0, DDRAW);
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\\DSOUND.DLL\0");
    // A count at 80h, the bytes at 90h, WIN32_FIND_DATA at 200h.
    program(&[("KERNEL32.DLL", KERNEL32)], &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        a.xor(ebx, ebx)?;
        let open = [
            at(0),
            GENERIC_READ,
            FILE_SHARE_READ,
            0,
            OPEN_EXISTING,
            0x80,
            0,
        ];
        call(a, l.import("CreateFileA"), &open)?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.push(at(0x80) as i32)?;
        a.push(16)?;
        a.push(at(0x90) as i32)?;
        a.push(esi)?;
        a.call(l.import("ReadFile"))?;
        a.cmp(
            dword_ptr(at(0x90) as u64),
            u32::from_le_bytes(*b"HOST") as i32,
        )?;
        check(a, false, 0)?;
        a.cmp(dword_ptr(at(0x80) as u64), 8)?;
        check(a, false, 1)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import("GetFileSize"))?;
        a.cmp(eax, 8)?;
        check(a, false, 2)?;
        a.push(esi)?;
        a.call(l.import("CloseHandle"))?;
        call(a, l.import("FindFirstFileA"), &[at(0), at(0x200)])?;
        a.push(eax)?;
        a.call(l.import("FindClose"))?;
        a.cmp(dword_ptr(at(0x200 + 32) as u64), 8)?;
        check(a, false, 3)?;
        call(a, l.import("GetFileAttributesA"), &[at(0)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 4)?;
        call(a, l.import("GetFileAttributesA"), &[at(0x40)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 5)?;
        a.or(ebx, 0xC0)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn a_file_of_the_same_name_on_the_drive_wins() {
    let files: &[(&str, &[u8])] = &[("WINDOWS/SYSTEM/DDRAW.DLL", b"HOSTFILE")];
    assert_eq!(run("host", None, files, reads_host_ddraw()), 0xFF);
}

/// A program that imports malloc from MSVCRT20.DLL and free from
/// MSVCRT40.DLL, as programs built with Visual C++ 2 and 4 do: it
/// loads, malloc gives a block, both DLLs are loaded under their own
/// names beside MSVCRT.DLL, the import resolved to MSVCRT's malloc, and
/// C:\WINDOWS\SYSTEM\MSVCRT20.DLL is a file. A bit of the exit code for
/// each.
fn imports_old_c_runtimes() -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"MSVCRT20.DLL\0");
    put(&mut data, 0x10, b"MSVCRT40.DLL\0");
    put(&mut data, 0x20, b"MSVCRT.DLL\0");
    put(&mut data, 0x30, b"malloc\0");
    put(&mut data, 0x40, b"C:\\WINDOWS\\SYSTEM\\MSVCRT20.DLL\0");
    let imports: &[(&str, &[&'static str])] = &[
        (
            "KERNEL32.DLL",
            &[
                "GetModuleHandleA",
                "GetProcAddress",
                "GetFileAttributesA",
                "ExitProcess",
            ],
        ),
        ("MSVCRT20.DLL", &["malloc"]),
        ("MSVCRT40.DLL", &["free"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.push(16)?;
        a.call(l.import("malloc"))?;
        a.add(esp, 4)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.push(eax)?;
        a.call(l.import("free"))?;
        a.add(esp, 4)?;
        call(a, l.import("GetModuleHandleA"), &[l.at(0x20)])?;
        a.mov(esi, eax)?;
        call(a, l.import("GetModuleHandleA"), &[l.at(0)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        a.cmp(eax, esi)?;
        check(a, true, 2)?;
        call(a, l.import("GetModuleHandleA"), &[l.at(0x10)])?;
        a.test(eax, eax)?;
        check(a, true, 3)?;
        a.push(l.at(0x30) as i32)?;
        a.push(esi)?;
        a.call(l.import("GetProcAddress"))?;
        a.cmp(eax, l.import("malloc"))?;
        check(a, false, 4)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0x40)])?;
        a.cmp(eax, -1)?;
        check(a, true, 5)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

#[test]
fn msvcrt20_and_msvcrt40_forward_to_msvcrt() {
    let code = run("old_c_runtimes", None, &[], imports_old_c_runtimes());
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

/// A program that imports from CRTDLL.DLL four of the C functions
/// Diablo's STORM.DLL takes from it loads and runs; a bit of its exit
/// code each: its _stricmp compares without case, is MSVCRT's, and
/// C:\WINDOWS\SYSTEM\CRTDLL.DLL is a file. That CRTDLL forwards all
/// twenty is `forwarders::tests::crtdll_has_storms_imports`.
#[test]
fn crtdll_forwards_to_msvcrt() {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"MSVCRT.DLL\0");
    put(&mut data, 0x10, b"_stricmp\0");
    put(&mut data, 0x20, b"C:\\WINDOWS\\SYSTEM\\CRTDLL.DLL\0");
    put(&mut data, 0x40, b"abc\0");
    put(&mut data, 0x50, b"ABC\0");
    let imports: &[(&str, &[&'static str])] = &[
        (
            "KERNEL32.DLL",
            &[
                "GetModuleHandleA",
                "GetProcAddress",
                "GetFileAttributesA",
                "ExitProcess",
            ],
        ),
        ("CRTDLL.DLL", &["_stricmp", "_ftol", "_CIpow", "_purecall"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.push(l.at(0x50) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import("_stricmp"))?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        call(a, l.import("GetModuleHandleA"), &[l.at(0)])?;
        a.push(l.at(0x10) as i32)?;
        a.push(eax)?;
        a.call(l.import("GetProcAddress"))?;
        a.cmp(eax, l.import("_stricmp"))?;
        check(a, false, 1)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0x20)])?;
        a.cmp(eax, -1)?;
        check(a, true, 2)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    });
    let code = run("crtdll", None, &[], exe);
    assert_eq!(code, 7, "the checks that failed: {:03b}", !code & 7);
}

/// A program that imports from MSVCRT20.DLL a function the built-in
/// MSVCRT.DLL doesn't have, one of Visual C++ 2's iostream classes,
/// loads as with a built-in DLL's missing function: the import gets a
/// stub that only a call stops at, and the program runs to its end.
#[test]
fn an_import_msvcrt_lacks_from_msvcrt20_loads() {
    let imports: &[(&str, &[&'static str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("MSVCRT20.DLL", &["malloc", "??0filebuf@@QAE@XZ"]),
    ];
    let exe = program(imports, &[0; 0x10], |a, l| {
        a.push(0x5A)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("old_c_runtime_missing", None, &[], exe), 0x5A);
}

/// A `windows_dll_folder` folder's MSVCIRT.DLL loads in place of the
/// built-in one, which forwards a small part of its exports: under
/// Windows 98 SE the system directory doesn't show the built-in file while
/// the folder has one, since LoadLibrary looks on the disks first. The
/// folder's DLL here exports `ws`, which the built-in one doesn't have,
/// under the ordinal Windows 98 SE's MSVCIRT.DLL gives it, and `ws`
/// returns 41.
#[test]
fn a_folders_msvcirt_loads_in_place_of_the_built_in_one() {
    let mut dll = Builder::dll(0x1000_0000, "MSVCIRT.DLL");
    let rva = dll.section(
        ".text",
        &[0xb8, 41, 0, 0, 0, 0xc3],
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    dll.export(Some("?ws@@YAAAVistream@@AAV1@@Z"), 436, rva);
    let folder = scratch("msvcirt_folder", &[("MSVCIRT.DLL", &dll.build())]);
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MSVCIRT.DLL\0",
        |a, l| {
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.push(436i32)?;
            a.push(eax)?;
            a.call(l.import("GetProcAddress"))?;
            a.call(eax)?;
            a.push(eax)?;
            a.call(l.import("ExitProcess"))
        },
    );
    let version = Some(WindowsVersion::Win98Se);
    let (cpu, _) = run_configured("msvcirt_config", version, None, &[], exe, |cpu| {
        cpu.bus.win32.guest_dlls = Some(folder);
    });
    assert_eq!(cpu.errorlevel, 41);
}

/// A DLL that exports Dep and nothing else, DEP.DLL.
fn dependency_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1100_0000;
    let mut b = Builder::dll(DLL_BASE, "DEP.DLL");
    let rva = b.next_rva();
    // DllMain, whose code Dep shares: it returns TRUE.
    let code = [0xB8, 1, 0, 0, 0, 0xC2, 12, 0];
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("Dep"), 1, rva);
    b.entry(rva);
    b.build()
}

/// A DLL to register, TESTREG.DLL, which imports from DEP.DLL in its own
/// folder: its DllRegisterServer succeeds, its DllUnregisterServer fails
/// with E_FAIL, and its DllInstall succeeds only for DllInstall(TRUE,
/// L"x y").
fn registered_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    const E_FAIL: i32 = 0x8000_4005_u32 as i32;
    let mut b = Builder::dll(DLL_BASE, "TESTREG.DLL");
    b.imports(&[("DEP.DLL", &[Imp::Name("Dep")])]);
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut register = a.create_label();
    let mut unregister = a.create_label();
    let mut install = a.create_label();
    let mut fail = a.create_label();
    // DllMain.
    a.mov(eax, 1).unwrap();
    a.ret_1(12).unwrap();
    a.set_label(&mut register).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    a.set_label(&mut unregister).unwrap();
    a.mov(eax, E_FAIL).unwrap();
    a.ret().unwrap();
    // DllInstall(bInstall, pszCmdLine).
    a.set_label(&mut install).unwrap();
    a.cmp(dword_ptr(esp + 4), 1).unwrap();
    a.jne(fail).unwrap();
    a.mov(ecx, dword_ptr(esp + 8)).unwrap();
    a.cmp(dword_ptr(ecx), 0x0020_0078).unwrap();
    a.jne(fail).unwrap();
    a.cmp(dword_ptr(ecx + 4), 0x79).unwrap();
    a.jne(fail).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(8).unwrap();
    a.set_label(&mut fail).unwrap();
    a.mov(eax, E_FAIL).unwrap();
    a.ret_1(8).unwrap();
    let ip = (DLL_BASE + rva) as u64;
    let assembled = a
        .assemble_options(
            ip,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let at = |label| (assembled.label_ip(&label).unwrap() - ip) as u32;
    let (register, unregister, install) = (at(register), at(unregister), at(install));
    let code = assembled.inner.code_buffer;
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("DllRegisterServer"), 1, rva + register);
    b.export(Some("DllUnregisterServer"), 2, rva + unregister);
    b.export(Some("DllInstall"), 3, rva + install);
    b.entry(rva);
    b.build()
}

/// REGSVR32's arguments and the exit codes they end with.
const REGSVR32_RUNS: &[(&str, u32)] = &[
    (r"/s C:\REG\TESTREG.DLL", 0),
    (r"/u /s C:\REG\TESTREG.DLL", 5),
    (r"/s C:\NONE.DLL", 3),
    (r"/s C:\REG\DEP.DLL", 4),
    (r#"/s /n /i:"x y" C:\REG\TESTREG.DLL"#, 0),
    (r#"/s /u /n /i:"x y" C:\REG\TESTREG.DLL"#, 5),
    ("/s", 1),
];

/// Runs REGSVR32.EXE with each command line of `REGSVR32_RUNS` and
/// waits for it to end; a bit of the exit code for each that ends with
/// the exit code Windows 98's REGSVR32 gives.
fn runs_regsvr32() -> Vec<u8> {
    // The command lines at 0x60 apart, STARTUPINFO at 0x300 (its cb
    // set), PROCESS_INFORMATION at 0x350 and the exit code at 0x360.
    assert!(REGSVR32_RUNS.len() * 0x60 <= 0x300);
    let mut data = vec![0u8; 0x400];
    data[0x300] = 68;
    for (i, (args, _)) in REGSVR32_RUNS.iter().enumerate() {
        let line = format!(r"C:\WINDOWS\SYSTEM\REGSVR32.EXE {args}") + "\0";
        put(&mut data, i * 0x60, line.as_bytes());
    }
    let imports: &[(&str, &[&'static str])] = &[(
        "KERNEL32.DLL",
        &[
            "ExitProcess",
            "CreateProcessA",
            "WaitForSingleObject",
            "GetExitCodeProcess",
        ],
    )];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (i, &(_, exit)) in REGSVR32_RUNS.iter().enumerate() {
            let (line, startup, info) = (l.at(i as u32 * 0x60), l.at(0x300), l.at(0x350));
            call(
                a,
                l.import("CreateProcessA"),
                &[0, line, 0, 0, 0, 0, 0, 0, startup, info],
            )?;
            a.mov(dword_ptr(l.at(0x360) as u64), 0xFF)?;
            a.mov(esi, dword_ptr(l.at(0x350) as u64))?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(l.import("WaitForSingleObject"))?;
            a.push(l.at(0x360) as i32)?;
            a.push(esi)?;
            a.call(l.import("GetExitCodeProcess"))?;
            a.cmp(dword_ptr(l.at(0x360) as u64), exit as i32)?;
            check(a, false, i as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// REGSVR32.EXE in the system folder registers a DLL, as Leadfoot's
/// setup runs `regsvr32.exe /s ir50_32.dll` (#2204): it calls the DLL's
/// DllRegisterServer, or DllUnregisterServer with /u, and DllInstall
/// with /i, and ends with 0 when that worked, 5 when it failed, 3 when
/// the DLL doesn't load, 4 when the function isn't there and 1 when no
/// DLL is named. The DLL loads with LOAD_WITH_ALTERED_SEARCH_PATH, so
/// DEP.DLL next to it is found although neither REGSVR32's folder nor
/// the current one holds it, and `/i:"x y"` gives DllInstall `x y`, as
/// the C runtime splits a command line.
#[test]
fn regsvr32_registers_a_dll() {
    let (dll, dep) = (registered_dll(), dependency_dll());
    let files: &[(&str, &[u8])] = &[("REG/TESTREG.DLL", &dll), ("REG/DEP.DLL", &dep)];
    let code = run("regsvr32", None, files, runs_regsvr32());
    assert_eq!(code, 0x7F, "the runs that failed: {:07b}", !code & 0x7F);
}

/// Reads a system file's version resource with VERSION.DLL; a bit of
/// the exit code for each check that passes.
fn reads_file_version(path: &[u8], version: (u32, u32), kind: (u32, u32)) -> Vec<u8> {
    // The path at 0, the handle at 0x40, "\" at 0x48, the value's
    // address and length at 0x50 and 0x54, and the resource at 0x100.
    let mut data = vec![0u8; 0x2000];
    put(&mut data, 0, path);
    put(&mut data, 0x40, &u32::MAX.to_le_bytes());
    put(&mut data, 0x48, b"\\\0");
    let imports: &[(&str, &[&'static str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        (
            "VERSION.DLL",
            &[
                "GetFileVersionInfoSizeA",
                "GetFileVersionInfoA",
                "VerQueryValueA",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let mut done = a.create_label();
        a.xor(ebx, ebx)?;
        let size = [l.at(0), l.at(0x40)];
        call(a, l.import("GetFileVersionInfoSizeA"), &size)?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.cmp(dword_ptr(l.at(0x40) as u64), 0)?;
        check(a, false, 1)?;
        a.push(l.at(0x100) as i32)?;
        a.push(esi)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import("GetFileVersionInfoA"))?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        let query = [l.at(0x100), l.at(0x48), l.at(0x50), l.at(0x54)];
        call(a, l.import("VerQueryValueA"), &query)?;
        a.test(eax, eax)?;
        a.jz(done)?;
        a.or(ebx, 1 << 3)?;
        // VS_FIXEDFILEINFO: the version at 8 and 12, the type and
        // subtype at 36 and 40.
        a.mov(esi, dword_ptr(l.at(0x50) as u64))?;
        a.cmp(dword_ptr(esi + 8), version.0 as i32)?;
        check(a, false, 4)?;
        a.cmp(dword_ptr(esi + 12), version.1 as i32)?;
        check(a, false, 5)?;
        a.cmp(dword_ptr(esi + 36), kind.0 as i32)?;
        a.jne(done)?;
        a.cmp(dword_ptr(esi + 40), kind.1 as i32)?;
        check(a, false, 6)?;
        a.set_label(&mut done)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// REGSVR32.EXE in the system folder has a version resource, as Windows
/// 98 SE's has: GetFileVersionInfoSizeA gives its size and a handle of
/// 0, and VerQueryValueA finds its fixed part, file version 5.00.1586.1
/// and type VFT_APP. Wine's version tests read it (info.c).
#[test]
fn regsvr32_has_a_version_resource() {
    let probe = reads_file_version(
        b"C:\\WINDOWS\\SYSTEM\\REGSVR32.EXE\0",
        (0x0005_0000, 0x0632_0001),
        (1, 0),
    );
    let code = run("regsvr32_version", None, &[], probe);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// VERSION.DLL reads the DirectX 8.0a version from the exposed LE file
/// under the default built-in Windows 95.
#[test]
fn directsound_vxd_has_a_version_resource() {
    let probe = reads_file_version(
        b"C:\\WINDOWS\\SYSTEM\\DSOUND.VXD\0",
        (0x0004_0008, 0x0000_0190),
        (5, 0x357E),
    );
    let code = run("dsound_vxd_version", None, &[], probe);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// RUNME.DLL, whose Go is an entry point for RUNDLL32: Go(hwnd, hinst,
/// cmdline, nCmdShow) ends the process with a bit of the exit code for
/// each check that passes, and nCmdShow in its second byte. The checks:
/// the window is a window, and hidden; the instance is RUNME.DLL's; the
/// command line is `a b  c`. Its Back returns at once, without taking
/// its arguments off the stack, as a function that isn't CALLBACK.
fn rundll_entry_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, "RUNME.DLL");
    let kernel32 = [
        Imp::Name("ExitProcess"),
        Imp::Name("GetModuleHandleA"),
        Imp::Name("lstrcmpA"),
    ];
    let user32 = [Imp::Name("IsWindow"), Imp::Name("IsWindowVisible")];
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)]);
    let slot = |dll: usize, i: usize| dword_ptr(iat[dll][i] as u64);
    let (exit, module, compare) = (slot(0, 0), slot(0, 1), slot(0, 2));
    let (is_window, is_visible) = (slot(1, 0), slot(1, 1));
    // The DLL's name at 0 and the expected command line at 0x20.
    let mut data = vec![0u8; 0x40];
    put(&mut data, 0, b"RUNME.DLL\0");
    put(&mut data, 0x20, b"a b  c\0");
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data_at = DLL_BASE + b.section(".data", &data, flags);
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut go = a.create_label();
    let mut back = a.create_label();
    let mut asm = |a: &mut CodeAssembler| -> Result<(), IcedError> {
        // DllMain.
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut go)?;
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.xor(ebx, ebx)?;
        a.push(dword_ptr(ebp + 8))?;
        a.call(is_window)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.push(dword_ptr(ebp + 8))?;
        a.call(is_visible)?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        a.push(data_at as i32)?;
        a.call(module)?;
        a.cmp(eax, dword_ptr(ebp + 12))?;
        check(a, false, 2)?;
        a.push((data_at + 0x20) as i32)?;
        a.push(dword_ptr(ebp + 16))?;
        a.call(compare)?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        a.mov(eax, dword_ptr(ebp + 20))?;
        a.shl(eax, 8)?;
        a.or(ebx, eax)?;
        a.push(ebx)?;
        a.call(exit)?;
        a.set_label(&mut back)?;
        a.ret()
    };
    asm(&mut a).unwrap();
    let ip = (DLL_BASE + rva) as u64;
    let assembled = a
        .assemble_options(
            ip,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let go = (assembled.label_ip(&go).unwrap() - ip) as u32;
    let back = (assembled.label_ip(&back).unwrap() - ip) as u32;
    let code = assembled.inner.code_buffer;
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("Go"), 1, rva + go);
    b.export(Some("Back"), 2, rva + back);
    b.entry(rva);
    b.build()
}

/// SW_SHOWMINNOACTIVE, the show state the first run asks for, and
/// SW_SHOWDEFAULT, which a program gets without one.
const SW_SHOWMINNOACTIVE: u32 = 7;
const SW_SHOWDEFAULT: u32 = 10;

/// Looks for RUNDLL32.EXE by its name alone, as SearchPathA and a
/// shortcut's SetPath look, then runs it twice with RUNME.DLL's Go: once
/// asking for SW_SHOWMINNOACTIVE, once, with the DLL's name in quotes,
/// asking for nothing. Then once with Back, after which RUNDLL32 ends
/// with exit code 0. A bit of the exit code for each that passes.
fn runs_rundll32() -> Vec<u8> {
    // The command lines at 0, 0x60 and 0x300, the STARTUPINFOs at 0x100
    // and 0x150 (their cb set, the first's STARTF_USESHOWWINDOW and
    // wShowWindow), PROCESS_INFORMATION at 0x1A0, the exit code at
    // 0x1B0, the name to look for at 0x1C0 and SearchPathA's buffer at
    // 0x200.
    let mut data = vec![0u8; 0x400];
    put(
        &mut data,
        0,
        b"C:\\WINDOWS\\RUNDLL32.EXE C:\\RUN\\RUNME.DLL,Go a b  c\0",
    );
    put(
        &mut data,
        0x60,
        b"RUNDLL32.EXE \"C:\\RUN\\RUNME.DLL\",Go a b  c\0",
    );
    put(&mut data, 0x300, b"RUNDLL32.EXE C:\\RUN\\RUNME.DLL,Back\0");
    for at in [0x100, 0x150] {
        put(&mut data, at, &68u32.to_le_bytes());
    }
    put(&mut data, 0x100 + 44, &1u32.to_le_bytes());
    let show = SW_SHOWMINNOACTIVE as u16;
    put(&mut data, 0x100 + 48, &show.to_le_bytes());
    put(&mut data, 0x1C0, b"RUNDLL32.EXE\0");
    let imports: &[(&str, &[&'static str])] = &[(
        "KERNEL32.DLL",
        &[
            "ExitProcess",
            "CreateProcessA",
            "WaitForSingleObject",
            "GetExitCodeProcess",
            "SearchPathA",
        ],
    )];
    let runs = [
        (0, 0x100, 0x0F | SW_SHOWMINNOACTIVE << 8),
        (0x60, 0x150, 0x0F | SW_SHOWDEFAULT << 8),
        (0x300, 0x150, 0),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let search = [0, l.at(0x1C0), 0, 0x100, l.at(0x200), 0];
        call(a, l.import("SearchPathA"), &search)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        for (i, &(line, startup, exit)) in runs.iter().enumerate() {
            let (line, startup, info) = (l.at(line), l.at(startup), l.at(0x1A0));
            call(
                a,
                l.import("CreateProcessA"),
                &[0, line, 0, 0, 0, 0, 0, 0, startup, info],
            )?;
            a.mov(dword_ptr(l.at(0x1B0) as u64), 0xFF)?;
            a.mov(esi, dword_ptr(l.at(0x1A0) as u64))?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(l.import("WaitForSingleObject"))?;
            a.push(l.at(0x1B0) as i32)?;
            a.push(esi)?;
            a.call(l.import("GetExitCodeProcess"))?;
            a.cmp(dword_ptr(l.at(0x1B0) as u64), exit as i32)?;
            check(a, false, i as u32 + 1)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// C:\WINDOWS\RUNDLL32.EXE is there, as on every Windows 95 and 98, and
/// runs an entry point of a DLL as Windows' does (#2737): The Tone
/// Rebellion's "View History" shortcut plays the intro with
/// `RunDll32.exe amovie.ocx,RunDll D:\thing2\intro.avi`. SearchPathA
/// finds it by its name alone, as the setup's IShellLinkA::SetPath looks
/// for it. It loads the DLL named before the comma, in quotes or not,
/// and calls the entry point named after it with a hidden window of its
/// own, the DLL's instance, the rest of the command line after the
/// blanks that follow the name, and the show state the process was
/// started with, SW_SHOWDEFAULT without one. When the entry point
/// returns, even without taking its arguments off the stack, RUNDLL32
/// ends with exit code 0.
#[test]
fn rundll32_calls_a_dll_entry_point() {
    let dll = rundll_entry_dll();
    let files: &[(&str, &[u8])] = &[("RUN/RUNME.DLL", &dll)];
    let code = run("rundll32", None, files, runs_rundll32());
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
}

/// X.DLL, whose Which returns `which`. Both copies prefer one base, and
/// have a base relocation, so the second can be moved, as Windows 95
/// moves it.
fn which_dll(which: u32) -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, "X.DLL");
    let rva = b.next_rva();
    // DllMain returns TRUE. Which, after it, reads `which` at +16 by its
    // address (mov eax, [moffs32]), which the relocation at +9 moves: a
    // copy moved without it would read the other copy's.
    let mut code = vec![0xB8, 1, 0, 0, 0, 0xC2, 12, 0, 0xA1];
    code.extend_from_slice(&(DLL_BASE + rva + 16).to_le_bytes());
    code.extend_from_slice(&[0xC3, 0xCC, 0xCC]);
    code.extend_from_slice(&which.to_le_bytes());
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.reloc(rva + 9);
    b.export(Some("Which"), 1, rva + 8);
    b.entry(rva);
    b.build()
}

/// Loads C:\ONE\X.DLL, then C:\TWO\X.DLL by its path, and asks for X.DLL
/// by its name and both by their paths: a bit for each answer that
/// matches Windows 95's.
fn loads_two_x_dlls() -> Vec<u8> {
    let names: &[&'static str] = &[
        "LoadLibraryA",
        "LoadLibraryExA",
        "GetModuleHandleA",
        "GetProcAddress",
    ];
    const ONE: usize = 0x100;
    const TWO: usize = 0x120;
    const BARE: usize = 0x140;
    const WHICH: usize = 0x150;
    const FIRST: u32 = 0x180;
    const SECOND: u32 = 0x184;
    let mut data = vec![0u8; 0x200];
    put(&mut data, ONE, b"C:\\ONE\\X.DLL\0");
    put(&mut data, TWO, b"C:\\TWO\\X.DLL\0");
    put(&mut data, BARE, b"X.DLL\0");
    put(&mut data, WHICH, b"Which\0");
    program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let at = |offset: usize| l.at(offset as u32);
        // Which of the module in EAX, or 0 for none.
        let which = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let mut none = a.create_label();
            let mut done = a.create_label();
            a.test(eax, eax)?;
            a.je(none)?;
            a.push(at(WHICH) as i32)?;
            a.push(eax)?;
            a.call(l.import("GetProcAddress"))?;
            a.test(eax, eax)?;
            a.je(none)?;
            a.call(eax)?;
            a.jmp(done)?;
            a.set_label(&mut none)?;
            a.xor(eax, eax)?;
            a.set_label(&mut done)?;
            Ok(())
        };
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[at(ONE)])?;
        a.mov(dword_ptr(l.at(FIRST) as u64), eax)?;
        which(a)?;
        a.cmp(eax, 1)?;
        check(a, false, 0)?;
        // The second file, a module of its own.
        call(a, l.import("LoadLibraryExA"), &[at(TWO), 0, 0])?;
        a.mov(dword_ptr(l.at(SECOND) as u64), eax)?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, true, 1)?;
        a.mov(eax, dword_ptr(l.at(SECOND) as u64))?;
        which(a)?;
        a.cmp(eax, 2)?;
        check(a, false, 2)?;
        // The bare name: the module loaded last.
        call(a, l.import("LoadLibraryA"), &[at(BARE)])?;
        a.cmp(eax, dword_ptr(l.at(SECOND) as u64))?;
        check(a, false, 3)?;
        call(a, l.import("GetModuleHandleA"), &[at(BARE)])?;
        a.cmp(eax, dword_ptr(l.at(SECOND) as u64))?;
        check(a, false, 4)?;
        // A path: the module loaded from that file.
        call(a, l.import("GetModuleHandleA"), &[at(ONE)])?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, false, 5)?;
        call(a, l.import("GetModuleHandleA"), &[at(TWO)])?;
        a.cmp(eax, dword_ptr(l.at(SECOND) as u64))?;
        check(a, false, 6)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// Windows 95 loads a DLL by its path as a module of its own while
/// another file of the same name is loaded, and a bare name then finds
/// the one loaded last (#2681; a probe on Windows 95 gives these
/// answers). InstallShield 7 loads its engine's ISRT.DLL, then the one
/// that came with the setup's script, and calls the second's functions.
#[test]
fn a_dll_loaded_by_its_path_is_its_own_module_beside_one_of_the_same_name() {
    let (one, two) = (which_dll(1), which_dll(2));
    let files: &[(&str, &[u8])] = &[("ONE/X.DLL", &one), ("TWO/X.DLL", &two)];
    let code = run("two_x_dlls", None, files, loads_two_x_dlls());
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// Loads C:\ONE\X.DLL by its path, then asks for it by its path without
/// the extension, which LoadLibraryA and GetModuleHandleA add (".DLL"),
/// with C:\TWO\X.DLL loaded too: a bit for each answer that gives the
/// module loaded from that file.
fn loads_x_dlls_by_paths_without_extension() -> Vec<u8> {
    let names: &[&'static str] = &["LoadLibraryA", "LoadLibraryExA", "GetModuleHandleA"];
    const ONE: usize = 0x100;
    const TWO: usize = 0x120;
    const ONE_BARE: usize = 0x140;
    const TWO_BARE: usize = 0x150;
    const FIRST: u32 = 0x180;
    const SECOND: u32 = 0x184;
    let mut data = vec![0u8; 0x200];
    put(&mut data, ONE, b"C:\\ONE\\X.DLL\0");
    put(&mut data, TWO, b"C:\\TWO\\X.DLL\0");
    put(&mut data, ONE_BARE, b"C:\\ONE\\X\0");
    put(&mut data, TWO_BARE, b"C:\\TWO\\X\0");
    program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let at = |offset: usize| l.at(offset as u32);
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[at(ONE)])?;
        a.mov(dword_ptr(l.at(FIRST) as u64), eax)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        // The same file, its extension left out: the same module.
        call(a, l.import("LoadLibraryA"), &[at(ONE_BARE)])?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, false, 1)?;
        call(a, l.import("LoadLibraryExA"), &[at(ONE_BARE), 0, 0])?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, false, 2)?;
        // Another file of that name, a module of its own.
        call(a, l.import("LoadLibraryExA"), &[at(TWO), 0, 0])?;
        a.mov(dword_ptr(l.at(SECOND) as u64), eax)?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, true, 3)?;
        a.cmp(dword_ptr(l.at(SECOND) as u64), 0)?;
        check(a, true, 6)?;
        // Each path finds its own file, not the module loaded last.
        call(a, l.import("GetModuleHandleA"), &[at(ONE_BARE)])?;
        a.cmp(eax, dword_ptr(l.at(FIRST) as u64))?;
        check(a, false, 4)?;
        call(a, l.import("LoadLibraryA"), &[at(TWO_BARE)])?;
        a.cmp(eax, dword_ptr(l.at(SECOND) as u64))?;
        check(a, false, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// LoadLibraryA adds ".DLL" to a file name without an extension, with a
/// path too, before it looks for a loaded module: a path to a loaded
/// DLL without its extension gives that module, and maps no second copy
/// (#2755). Star Trek Deep Space Nine: The Fallen's Core.dll binds its
/// packages as `C:\PROGRA~1\DS9THE~1\SYSTEM\Window`, and a second
/// WINDOW.DLL ran its static constructors again and stopped the game.
#[test]
fn a_path_without_an_extension_names_the_loaded_dll() {
    let (one, two) = (which_dll(1), which_dll(2));
    let files: &[(&str, &[u8])] = &[("ONE/X.DLL", &one), ("TWO/X.DLL", &two)];
    let code = run("x_dll_no_extension", None, files, loads_x_dlls_by_paths_without_extension());
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// The INF file ADVPACK installs in `launch_inf_section_installs`.
const ADVANCED_INF: &str = r#"[Version]
Signature="$Chicago$"
AdvancedINF=2.5

[Good]
CustomDestination=Dest
RunPreSetupCommands=Pre
CopyFiles=Files
AddReg=Reg
RegisterOCXs=Ocx
RunPostSetupCommands=Post

[NoRegistration]
RegisterOCXs=NoServer
RunPostSetupCommands=Post

[NoCommand]
RunPreSetupCommands=Missing,Later
CopyFiles=Never

[Again]
CustomDestination=Dest
CopyFiles=More

[Dest]
49000,49001=AppDir,5

[AppDir]
HKLM,"Software\Test","Folder",,"%24%\APP"

[DestinationDirs]
Files=49000
More=49001
Never=49000

[Files]
A.TXT
TESTREG.DLL
DEP.DLL

[More]
B.TXT

[Never]
C.TXT

[Reg]
HKLM,"Software\Test","Where",,"%49001%"

[Ocx]
%49000%\TESTREG.DLL

[NoServer]
%1%\DEP.DLL

[Pre]
"""%11%\REGSVR32.EXE""" /s C:\NONE.DLL

[Post]
%11%\REGSVR32.EXE /s C:\NONE.DLL

[Missing]
C:\NONE.EXE
C:\OTHER.EXE

[Later]
C:\LATER.EXE
"#;

/// The command lines of `calls_launch_inf_section`, by the function
/// that gets each (Ex or not), and what it returns.
const LAUNCHES: &[(bool, &str, u32)] = &[
    (false, r"C:\SETUP\TEST.INF,Good,1,N", 0),
    (false, r"C:\SETUP\TEST.INF,NoRegistration,1,N", 1),
    (false, r"C:\SETUP\TEST.INF,NoCommand,1,N", 1),
    (false, r"C:\SETUP\TEST.INF,Nowhere", 1),
    (true, r"TEST.INF,Again,,44", 0x8007_0057),
    (true, r#""C:\SETUP\TEST.INF",Again,,44"#, 0),
];

/// Calls ADVPACK's LaunchINFSection or LaunchINFSectionEx with each
/// command line of `LAUNCHES`; a bit of the exit code for each that
/// returns what Windows' ADVPACK does.
fn calls_launch_inf_section() -> Vec<u8> {
    let mut data = vec![0u8; LAUNCHES.len() * 0x60];
    for (i, (_, line, _)) in LAUNCHES.iter().enumerate() {
        put(&mut data, i * 0x60, format!("{line}\0").as_bytes());
    }
    let imports: &[(&str, &[&'static str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("ADVPACK.DLL", &["LaunchINFSection", "LaunchINFSectionEx"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (i, &(ex, _, result)) in LAUNCHES.iter().enumerate() {
            let function = if ex {
                "LaunchINFSectionEx"
            } else {
                "LaunchINFSection"
            };
            call(a, l.import(function), &[0, 0, l.at(i as u32 * 0x60), 1])?;
            a.cmp(eax, result as i32)?;
            check(a, false, i as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// ADVPACK's LaunchINFSection installs a section of an advanced INF, as
/// Windows Media Player 6.4's setup runs it for its INF files through
/// RUNDLL32 (#2271): the LDIDs of CustomDestination get the folder from
/// the registry or the line's default; RunPreSetupCommands runs its
/// command and waits for it; the files are copied from the INF's folder
/// and the registry written; RegisterOCXs calls DllRegisterServer of the
/// DLL just copied, which loads with the DLL it imports from its own
/// folder; RunPostSetupCommands runs last. A DLL without
/// DllRegisterServer, or a command that doesn't start, fails the
/// install: the rest of the command's list runs, and what comes after
/// the list isn't done. LaunchINFSectionEx wants the INF by its full
/// path, else E_INVALIDARG.
#[test]
fn launch_inf_section_installs() {
    let (dll, dep) = (registered_dll(), dependency_dll());
    let files: &[(&str, &[u8])] = &[
        ("SETUP/TEST.INF", ADVANCED_INF.as_bytes()),
        ("SETUP/A.TXT", b"a"),
        ("SETUP/B.TXT", b"b"),
        ("SETUP/C.TXT", b"c"),
        ("SETUP/TESTREG.DLL", &dll),
        ("SETUP/DEP.DLL", &dep),
    ];
    let test = "advpack_launch";
    let (code, lines) = run_logged(test, None, files, calls_launch_inf_section());
    assert_eq!(code, 0x3F, "the calls that failed: {:06b}", !code & 0x3F);
    let base = PathBuf::from("target/test_win32_dll_files").join(test);
    for (file, there) in [
        ("APP/A.TXT", true),
        ("APP/TESTREG.DLL", true),
        ("APP/B.TXT", true),
        ("APP/C.TXT", false),
    ] {
        assert_eq!(base.join(file).exists(), there, "{file}");
    }
    let find = |text: &str| {
        lines
            .iter()
            .position(|l| l.contains(text))
            .unwrap_or_else(|| panic!("no line with {text:?}: {lines:#?}"))
    };
    find("[W32] ADVPACK: LDID 49001 is C:\\APP");
    find("[INF] Set HKLM\\Software\\Test \"Where\"");
    let pre = find(r#"runs "C:\WINDOWS\SYSTEM\REGSVR32.EXE" /s C:\NONE.DLL"#);
    let copied = find(r"to C:\APP\A.TXT");
    let registered = find(r"DllRegisterServer of C:\APP\TESTREG.DLL returned 0x0");
    let post = find(r"runs C:\WINDOWS\SYSTEM\REGSVR32.EXE /s C:\NONE.DLL");
    assert!(pre < copied && copied < registered && registered < post);
    find(r"C:\SETUP\DEP.DLL has no DllRegisterServer");
    find(r"C:\NONE.EXE doesn't start");
    find(r"C:\OTHER.EXE doesn't start");
    let later = lines.iter().any(|l| l.contains("LATER.EXE"));
    assert!(!later, "the list after a failed one ran: {lines:#?}");
}


/// The REGINST resource of `reginst_dll`: what msxml3.dll's has, a
/// section that writes values with the strings RegInstall defines,
/// %REG_EXPAND_SZ% as the flags, and the INF's own [Strings].
const REGINST_INF: &str = r#"[Version]
Signature="$CHICAGO$"

[Reg]
AddReg=Probe.Reg

[Probe.Reg]
HKCU,Software\RegInstTest,ModPath,,"%_MOD_PATH%"
HKCU,Software\RegInstTest,SysModPath,%REG_EXPAND_SZ%,"%_SYS_MOD_PATH%"
HKCU,Software\RegInstTest,ExpandLiteral,0x00020000,"%10%"
HKCU,Software\RegInstTest,DwordLiteral,0x00010001,1
HKCU,Software\RegInstTest,FromTable,,"%TABLEONLY%"
HKCU,Software\RegInstTest,FromStrings,,"%INFONLY%"
HKCU,Software\RegInstTest,TableAndStrings,,"%BOTH%"
HKCU,Software\RegInstTest,Undefined,,"%NOSUCHSTRING%"

[Strings]
INFONLY="from the INF"
BOTH="the INF's value"
REG_EXPAND_SZ = 0x00020000
"#;

/// A DLL with nothing but a DllMain and the REGINST resource
/// `REGINST_INF`, as ADVPACK's RegInstall reads it.
fn reginst_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, "REGTEST.DLL");
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.mov(eax, 1).unwrap();
    a.ret_1(12).unwrap();
    let code = a.assemble((DLL_BASE + rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.entry(rva);
    b.named_named_resource("REGINST", "REGINST", 0x409, REGINST_INF.as_bytes());
    b.build()
}

/// Calls ADVPACK's RegInstall as msxml3.dll's DllRegisterServer does; a
/// bit of the exit code for each call that returns what Windows 98 SE's
/// does.
fn calls_reg_install() -> Vec<u8> {
    let mut data = vec![0u8; 0xE0];
    put(&mut data, 0x000, b"C:\\REG\\REGTEST.DLL\0");
    put(&mut data, 0x040, b"Reg\0");
    put(&mut data, 0x048, b"NoSuchSection\0");
    put(&mut data, 0x060, b"TABLEONLY\0");
    put(&mut data, 0x070, b"from the table\0");
    put(&mut data, 0x080, b"BOTH\0");
    put(&mut data, 0x090, b"the table's value\0");
    // 0x0B0: the table, a count and the address of its entries at 0x0C0.
    let imports: &[(&str, &[&'static str])] = &[
        ("KERNEL32.DLL", &["ExitProcess", "LoadLibraryA"]),
        ("ADVPACK.DLL", &["RegInstall"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(l.at(0xB0) as u64), 2)?;
        a.mov(dword_ptr(l.at(0xB4) as u64), l.at(0xC0) as i32)?;
        for (i, offset) in [0x60, 0x70, 0x80, 0x90].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(0xC0 + 4 * i as u32) as u64), l.at(offset) as i32)?;
        }
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(esi, eax)?;
        // RegInstall(dll, "Reg", table): S_OK.
        a.push(l.at(0xB0) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.push(esi)?;
        a.call(l.import("RegInstall"))?;
        a.cmp(eax, 0)?;
        check(a, false, 0)?;
        // A section the INF doesn't have installs nothing: S_OK.
        a.push(0)?;
        a.push(l.at(0x48) as i32)?;
        a.push(esi)?;
        a.call(l.import("RegInstall"))?;
        a.cmp(eax, 0)?;
        check(a, false, 1)?;
        // The program has no REGINST: E_FAIL.
        call(a, l.import("RegInstall"), &[BASE, l.at(0x40), 0])?;
        a.cmp(eax, E_FAIL as i32)?;
        check(a, false, 2)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// ADVPACK's RegInstall installs a section of the INF in a module's
/// REGINST resource, as msxml3.dll's DllRegisterServer has it do when
/// Etherlords II's setup registers MSXML 3 (#3891). What Windows 98 SE
/// does, from fixtures/probe-reginstall: with a table that doesn't name
/// _SYS_MOD_PATH, as MSXML 3's, _SYS_MOD_PATH is the module's path and
/// _MOD_PATH isn't defined, the table's strings come before the INF's
/// [Strings], a string that isn't defined stays as it is, %REG_EXPAND_SZ%
/// in the flags isn't put in (0: REG_SZ), and the flags 0x20000 write a
/// REG_SZ value. A section the INF lacks gives S_OK, a module without
/// REGINST E_FAIL. The temporary INF is deleted.
#[test]
fn reg_install_installs_a_modules_reginst() {
    let dll = reginst_dll();
    let files: &[(&str, &[u8])] = &[("REG/REGTEST.DLL", &dll)];
    let test = "advpack_reg_install";
    let (code, lines) = run_logged(test, None, files, calls_reg_install());
    assert_eq!(code, 7, "the calls that failed: {:03b}: {lines:#?}", !code & 7);
    let base = PathBuf::from("target/test_win32_dll_files").join(test);
    let registry = rust_dos::dosstr::from_bytes(&fs::read(base.join("REGISTRY.REG")).unwrap());
    // HKCU is .Default's key, as on Windows 98 without user profiles.
    let key = "[HKEY_USERS\\.Default\\Software\\RegInstTest]";
    let values = registry
        .split(key)
        .nth(1)
        .unwrap_or_else(|| panic!("{key} isn't in {registry}"))
        .replace("\r\n", "\n");
    let values = values.split("\n\n").next().unwrap();
    for line in [
        r#""ModPath"="%_MOD_PATH%""#,
        r#""SysModPath"="C:\\REG\\REGTEST.DLL""#,
        r#""ExpandLiteral"="C:\\WINDOWS""#,
        r#""DwordLiteral"=dword:00000001"#,
        r#""FromTable"="from the table""#,
        r#""FromStrings"="from the INF""#,
        r#""TableAndStrings"="the table's value""#,
        r#""Undefined"="%NOSUCHSTRING%""#,
    ] {
        assert!(values.contains(line), "{line} isn't in {values}");
    }
    let temp = base.join("WINDOWS/TEMP");
    let left: Vec<_> = fs::read_dir(&temp)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "left in TEMP: {left:?}");
}

/// A call of `calls_del_node`: DelNodeRunDLL32's command line or
/// DelNode's path, DelNode's flags, and what it returns.
type DelNodeCall = (bool, &'static str, u32, u32);

const E_FAIL: u32 = 0x8000_4005;

/// Calls ADVPACK's DelNodeRunDLL32 or DelNode for each of `calls`; a bit
/// of the exit code for each that returns what it should. Fewer than 8
/// calls, so that FFh, an exception's exit code, is never a pass.
fn calls_del_node(calls: &[DelNodeCall]) -> Vec<u8> {
    assert!(calls.len() < 8);
    let mut data = vec![0u8; calls.len() * 0x40];
    for (i, (_, path, _, _)) in calls.iter().enumerate() {
        put(&mut data, i * 0x40, format!("{path}\0").as_bytes());
    }
    let imports: &[(&str, &[&'static str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("ADVPACK.DLL", &["DelNode", "DelNodeRunDLL32"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (i, &(run_dll, _, flags, result)) in calls.iter().enumerate() {
            let path = l.at(i as u32 * 0x40);
            if run_dll {
                call(a, l.import("DelNodeRunDLL32"), &[0, 0, path, 1])?;
            } else {
                call(a, l.import("DelNode"), &[path, flags])?;
            }
            a.cmp(eax, result as i32)?;
            check(a, false, i as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// Runs `calls` on C: with `files`, checks that each returned what it
/// should, and that each of `after` is there or not.
fn del_node_case(
    test: &str,
    files: &[(&str, &[u8])],
    calls: &[DelNodeCall],
    after: &[(&str, bool)],
) {
    let (code, lines) = run_logged(test, None, files, calls_del_node(calls));
    let all = (1u8 << calls.len()) - 1;
    let failed = !code & all;
    assert_eq!(code, all, "the calls that failed: {failed:08b}: {lines:#?}");
    let base = PathBuf::from("target/test_win32_dll_files").join(test);
    for &(path, there) in after {
        assert_eq!(base.join(path).exists(), there, "{path}");
    }
}

/// ADVPACK's DelNode deletes a file, or a folder with its files and
/// subfolders, and DelNodeRunDLL32 does it for a RUNDLL32 command line,
/// as Windows Installer's own setup runs it from RunOnce after the
/// restart, to delete its temporary folder (Soldiers of Anarchy's setup
/// runs that setup first). The flags, from Microsoft's documentation of
/// DelNode: 1 deletes a folder only if it is empty, 2 keeps the
/// subfolders, 4 keeps the folder itself. E_FAIL when something to
/// delete stays, or there is nothing at the path.
#[test]
fn del_node_deletes_files_and_folders() {
    let files: &[(&str, &[u8])] = &[
        ("TREE/A.TXT", b"a"),
        ("TREE/SUB/B.TXT", b"b"),
        ("KEEP/C.TXT", b"c"),
        ("KEEP/SUB/D.TXT", b"d"),
        ("FULL/E.TXT", b"e"),
        ("EMPTY/G.TXT", b"g"),
        ("FILE.TXT", b"f"),
    ];
    let calls: &[DelNodeCall] = &[
        (true, r#""C:\TREE""#, 0, 0),
        (false, r"C:\KEEP", 2 | 4, 0),
        (false, r"C:\FULL", 1, E_FAIL),
        (false, r"C:\EMPTY\G.TXT", 0, 0),
        (false, r"C:\EMPTY", 1, 0),
        (false, r"C:\FILE.TXT", 0, 0),
        (false, r"C:\NONE.TXT", 0, E_FAIL),
    ];
    let after = [
        ("TREE", false),
        ("KEEP", true),
        ("KEEP/C.TXT", false),
        ("KEEP/SUB/D.TXT", true),
        ("FULL/E.TXT", true),
        ("EMPTY", false),
        ("FILE.TXT", false),
    ];
    del_node_case("advpack_del_node", files, calls, &after);
}

/// What Windows 98's DelNode does past Microsoft's documentation: it
/// deletes the subfolders with the flags 0, so flag 4 keeps only the
/// folder itself; with flag 2, a folder that its subfolders keep isn't
/// a failure; and it takes only a path on a drive, and never Windows'
/// own folders, the root of Windows' drive among them.
#[test]
fn del_node_does_what_windows_98s_does() {
    let files: &[(&str, &[u8])] = &[
        ("FOUR/F.TXT", b"f"),
        ("FOUR/SUB/S.TXT", b"s"),
        ("TWO/T.TXT", b"t"),
        ("TWO/SUB/U.TXT", b"u"),
        ("TWOE/V.TXT", b"v"),
        ("REL/R.TXT", b"r"),
    ];
    let calls: &[DelNodeCall] = &[
        (false, r"C:\FOUR", 4, 0),
        (false, r"C:\TWO", 2, 0),
        (true, r"C:\TWOE, 2", 0, 0),
        (false, "REL", 0, E_FAIL),
        (false, r"C:\", 0, E_FAIL),
        (false, "", 0, E_FAIL),
    ];
    let after = [
        ("FOUR", true),
        ("FOUR/F.TXT", false),
        ("FOUR/SUB", false),
        ("TWO", true),
        ("TWO/T.TXT", false),
        ("TWO/SUB/U.TXT", true),
        ("TWOE", false),
        ("REL/R.TXT", true),
    ];
    del_node_case("advpack_del_node_windows_98", files, calls, &after);
}

/// Loads DLLs by relative paths with a folder in them, with C:\OTHER the
/// current directory and C:\ the program's: a bit of the exit code for
/// each that does what Windows 98 SE does
/// (fixtures/probe-loadlibrary-relative). "SUB\DEP.DLL" is found in the
/// program's folder (bit 0), and a second load gives the same module
/// (bit 1); ".\SUB\DEP.DLL" names the current directory's alone and
/// fails (bit 2), as does a folder that isn't anywhere (bit 3). "SUB/DEP",
/// with a forward slash (probe case J) and no extension, to which ".DLL"
/// is added as for a full path (#2755), gives the module of the first
/// load again (bit 4). The mTropolis player loads its plug-ins as
/// "mPlugins\Basic.x32".
fn loads_by_relative_paths() -> Vec<u8> {
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\OTHER\0");
    put(&mut data, 0x20, b"SUB\\DEP.DLL\0");
    put(&mut data, 0x40, b".\\SUB\\DEP.DLL\0");
    put(&mut data, 0x60, b"NODIR\\DEP.DLL\0");
    put(&mut data, 0x80, b"SUB/DEP\0");
    let imports: &[(&str, &[&'static str])] = &[(
        "KERNEL32.DLL",
        &["SetCurrentDirectoryA", "LoadLibraryA", "GetLastError"],
    )];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import("SetCurrentDirectoryA"), &[l.at(0)])?;
        call(a, l.import("LoadLibraryA"), &[l.at(0x20)])?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0x20)])?;
        a.test(esi, esi)?;
        let mut differ = a.create_label();
        a.jz(differ)?;
        a.cmp(eax, esi)?;
        check(a, false, 1)?;
        a.set_label(&mut differ)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0x40)])?;
        failed_with(a, l, 0, ERROR_DLL_NOT_FOUND, 2)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0x60)])?;
        failed_with(a, l, 0, ERROR_DLL_NOT_FOUND, 3)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0x80)])?;
        a.test(esi, esi)?;
        let mut done = a.create_label();
        a.jz(done)?;
        a.cmp(eax, esi)?;
        check(a, false, 4)?;
        a.set_label(&mut done)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn a_relative_path_with_a_folder_is_searched_for() {
    let dll = dependency_dll();
    let files: &[(&str, &[u8])] = &[("SUB/DEP.DLL", &dll), ("OTHER/X.TXT", b"x")];
    assert_eq!(
        run("relative_path", None, files, loads_by_relative_paths()),
        31
    );
}

/// Starts EXPLORER.EXE on a folder with ShellExecuteExA and
/// SEE_MASK_NOCLOSEPROCESS, as Business Tycoon's Wise setup does at its
/// end (#4072), waits for it and reads its exit code. On Windows 98 SE
/// (fixtures/probe-explorer-exe) C:\WINDOWS\EXPLORER.EXE is there, the
/// with attributes 0x20, the call succeeds with a process, and the
/// process ends with exit code 1. A bit of the exit code for each.
fn starts_explorer() -> Vec<u8> {
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
    const SW_SHOWNORMAL: u32 = 1;
    let mut data = vec![0; 0x200];
    put(&mut data, 0x100, b"EXPLORER.EXE\0");
    put(&mut data, 0x120, b"C:\\WINDOWS\0");
    put(&mut data, 0x140, b"C:\\WINDOWS\\EXPLORER.EXE\0");
    // SHELLEXECUTEINFOA at 0: cbSize, fMask, lpFile, lpParameters,
    // nShow; hProcess comes back at 56. The exit code goes at 0x80.
    put(&mut data, 0, &60u32.to_le_bytes());
    put(&mut data, 4, &SEE_MASK_NOCLOSEPROCESS.to_le_bytes());
    put(&mut data, 28, &SW_SHOWNORMAL.to_le_bytes());
    let kernel32: &[&str] = &["WaitForSingleObject", "GetExitCodeProcess", "GetFileAttributesA"];
    let shell32: &[&str] = &["ShellExecuteExA"];
    program(&[("KERNEL32.DLL", kernel32), ("SHELL32.DLL", shell32)], &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(l.at(16) as u64), l.at(0x100) as i32)?;
        a.mov(dword_ptr(l.at(20) as u64), l.at(0x120) as i32)?;
        call(a, l.import("ShellExecuteExA"), &[l.at(0)])?;
        a.cmp(eax, 0)?;
        check(a, true, 0)?;
        a.mov(esi, dword_ptr(l.at(56) as u64))?;
        a.cmp(esi, 0)?;
        check(a, true, 1)?;
        a.push(10_000)?;
        a.push(esi)?;
        a.call(l.import("WaitForSingleObject"))?;
        a.cmp(eax, 0)?;
        check(a, false, 2)?;
        a.push(l.at(0x80) as i32)?;
        a.push(esi)?;
        a.call(l.import("GetExitCodeProcess"))?;
        a.cmp(dword_ptr(l.at(0x80) as u64), 1)?;
        check(a, false, 3)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0x140)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 4)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// The Explorer a setup starts as it ends isn't the program the settings
/// window then asks the almanac about: it is the built-in Windows's own.
#[test]
fn explorer_exe_is_there_and_ends_with_exit_code_1() {
    let (cpu, _) = run_machine("explorer-exe", None, &[], starts_explorer());
    let exit = cpu.errorlevel;
    assert_eq!(exit, 0x1F, "the checks that failed: {:05b}", !exit & 0x1F);
    let last = cpu.almanac.last_program.as_deref().unwrap_or("");
    assert!(
        !last.to_ascii_uppercase().ends_with("\\EXPLORER.EXE"),
        "{last}"
    );
}

/// Finds Internet Explorer as the Intel Indeo 5.11 setup on F1 World
/// Grand Prix's CD does (#4545): the default value of its App Paths key,
/// that file's version, and its Plugins folder; then starts the file and
/// waits for it. On Windows 98 SE (fixtures/probe-iexplore-exe) the key
/// names `C:\PROGRA~1\INTERN~1\iexplore.exe` (REG_SZ), whose file
/// version is 5.00.2614.3500, `PLUGINS` is a folder beside it, and the
/// long path of the file has attributes 0x20. The built-in program ends
/// at once with exit code 0, the code Windows 98 SE's ends with once its
/// window is closed. A bit of the exit code for each.
fn finds_internet_explorer() -> Vec<u8> {
    const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
    const KEY_READ: u32 = 0x2_0019;
    let mut data = vec![0; 0x2000];
    put(
        &mut data,
        0x100,
        b"Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\iexplore.exe\0",
    );
    put(&mut data, 0x160, b"\0");
    put(&mut data, 0x168, b"\\\0");
    put(&mut data, 0x170, b"C:\\Program Files\\Internet Explorer\\PLUGINS\0");
    put(&mut data, 0x1A0, b"C:\\Program Files\\Internet Explorer\\IEXPLORE.EXE\0");
    // The key at 0x40, the type at 0x44, the size at 0x48, the handle at
    // 0x4C, the value's address and length at 0x50 and 0x54, the exit
    // code at 0x58, STARTUPINFOA at 0x600 and PROCESS_INFORMATION at
    // 0x700, the path at 0x200 and the resource at 0x800.
    put(&mut data, 0x48, &0x100u32.to_le_bytes());
    put(&mut data, 0x600, &68u32.to_le_bytes());
    let kernel32: &[&str] = &[
        "GetFileAttributesA",
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
    ];
    let advapi32: &[&str] = &["RegOpenKeyExA", "RegQueryValueExA"];
    let version: &[&str] = &[
        "GetFileVersionInfoSizeA",
        "GetFileVersionInfoA",
        "VerQueryValueA",
    ];
    let imports = [
        ("KERNEL32.DLL", kernel32),
        ("ADVAPI32.DLL", advapi32),
        ("VERSION.DLL", version),
    ];
    program(&imports, &data, |a, l| {
        // Without the key the checks go on at `attributes`: iced allows
        // one label on an instruction, so that is also the key's label.
        let mut no_version = a.create_label();
        let mut attributes = a.create_label();
        a.xor(ebx, ebx)?;
        let open = [HKEY_LOCAL_MACHINE, l.at(0x100), 0, KEY_READ, l.at(0x40)];
        call(a, l.import("RegOpenKeyExA"), &open)?;
        a.test(eax, eax)?;
        a.jne(attributes)?;
        a.push(l.at(0x48) as i32)?;
        a.push(l.at(0x200) as i32)?;
        a.push(l.at(0x44) as i32)?;
        a.push(0)?;
        a.push(l.at(0x160) as i32)?;
        a.push(dword_ptr(l.at(0x40) as u64))?;
        a.call(l.import("RegQueryValueExA"))?;
        a.test(eax, eax)?;
        a.jne(attributes)?;
        a.cmp(dword_ptr(l.at(0x44) as u64), 1)?;
        check(a, false, 0)?;
        call(a, l.import("GetFileVersionInfoSizeA"), &[l.at(0x200), l.at(0x4C)])?;
        a.test(eax, eax)?;
        a.je(no_version)?;
        a.push(l.at(0x800) as i32)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(l.at(0x200) as i32)?;
        a.call(l.import("GetFileVersionInfoA"))?;
        a.test(eax, eax)?;
        a.je(no_version)?;
        let query = [l.at(0x800), l.at(0x168), l.at(0x50), l.at(0x54)];
        call(a, l.import("VerQueryValueA"), &query)?;
        a.test(eax, eax)?;
        a.je(no_version)?;
        // VS_FIXEDFILEINFO: the file version at 8 and 12, the type at 36.
        a.mov(esi, dword_ptr(l.at(0x50) as u64))?;
        a.cmp(dword_ptr(esi + 8), 0x0005_0000)?;
        check(a, false, 1)?;
        a.cmp(dword_ptr(esi + 12), 0x0A36_0DAC)?;
        check(a, false, 2)?;
        a.cmp(dword_ptr(esi + 36), 1)?;
        check(a, false, 3)?;
        a.set_label(&mut no_version)?;
        let start = [l.at(0x200), 0, 0, 0, 0, 0, 0, 0, l.at(0x600), l.at(0x700)];
        call(a, l.import("CreateProcessA"), &start)?;
        a.test(eax, eax)?;
        a.je(attributes)?;
        a.push(10_000)?;
        a.push(dword_ptr(l.at(0x700) as u64))?;
        a.call(l.import("WaitForSingleObject"))?;
        a.test(eax, eax)?;
        a.jne(attributes)?;
        a.push(l.at(0x58) as i32)?;
        a.push(dword_ptr(l.at(0x700) as u64))?;
        a.call(l.import("GetExitCodeProcess"))?;
        a.cmp(dword_ptr(l.at(0x58) as u64), 0)?;
        check(a, false, 4)?;
        a.set_label(&mut attributes)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0x170)])?;
        a.cmp(eax, 0x10)?;
        check(a, false, 5)?;
        call(a, l.import("GetFileAttributesA"), &[l.at(0x1A0)])?;
        a.cmp(eax, 0x20)?;
        check(a, false, 6)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// Internet Explorer is where Windows 98 SE has it, with its version and
/// its App Paths key, and ends when started (#4545). Under Windows 95
/// none of it is there.
#[test]
fn internet_explorer_is_there_from_windows_98_on() {
    let program = finds_internet_explorer();
    let (cpu, _) = run_machine_on(
        "iexplore-98se",
        Some(WindowsVersion::Win98Se),
        None,
        &[],
        program.clone(),
    );
    let exit = cpu.errorlevel;
    assert_eq!(exit, 0x7F, "the checks that failed: {:07b}", !exit & 0x7F);
    let (cpu, _) = run_machine_on("iexplore-95", None, None, &[], program);
    assert_eq!(cpu.errorlevel, 0, "the checks that passed: {:07b}", cpu.errorlevel);
}

/// A selector unpacked without its installer calls MFC by ordinal. The
/// CString belongs to the caller, which reads its header directly.
#[test]
fn mfc42_without_a_disk_copy_constructs_and_reuses_a_cstring() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0alpha\0\0AfxGetModuleState\0",
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            a.sub(esp, 4)?;
            a.mov(esi, esp)?;
            let method = |a: &mut CodeAssembler, ordinal: i32, arg: Option<u32>| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                if let Some(at) = arg {
                    a.push(at as i32)?;
                }
                a.mov(ecx, esi)?;
                a.call(eax)
            };
            a.push(l.at(17) as i32)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))?;
            a.test(eax, eax)?;
            check(a, false, 5)?;
            method(a, 540, None)?;
            a.mov(edx, dword_ptr(esi))?;
            a.cmp(dword_ptr(edx - 12), -1)?;
            check(a, false, 0)?;
            method(a, 860, Some(l.at(10)))?;
            a.mov(ebp, dword_ptr(esi))?;
            a.cmp(dword_ptr(ebp - 8), 5)?;
            check(a, false, 1)?;
            a.cmp(dword_ptr(ebp - 4), 64)?;
            check(a, false, 2)?;
            method(a, 860, Some(l.at(16)))?;
            a.cmp(dword_ptr(esi), ebp)?;
            check(a, false, 3)?;
            a.cmp(dword_ptr(ebp - 8), 0)?;
            check(a, false, 4)?;
            method(a, 800, None)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_cstring", None, &[], exe), 63);
}

/// A program for the calls of fixtures/probe-mfc42-exceptions: MFC42's
/// handle is in EDI and the passed checks in EBX.
fn mfc42_program(
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut data = vec![0; 0x800];
    put(&mut data, 0, b"MFC42.DLL");
    put(&mut data, 0x10, b"abcdef");
    put(&mut data, 0x20, b"fd");
    put(&mut data, 0x30, b"ABSENT.BIN");
    let imports: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "ExitProcess",
        "VirtualAlloc",
        "VirtualFree",
    ];
    program(&[("KERNEL32.DLL", imports)], &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        f(a, l)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// Calls MFC42's `ordinal` on the object at `this`.
fn mfc42_call(
    a: &mut CodeAssembler,
    l: &Layout,
    ordinal: u32,
    this: u32,
    args: &[u32],
) -> Result<(), IcedError> {
    a.push(ordinal as i32)?;
    a.push(edi)?;
    a.call(l.import("GetProcAddress"))?;
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.mov(ecx, this as i32)?;
    a.call(eax)
}

#[test]
fn mfc42_slices_strings_and_checks_addresses() {
    let exe = mfc42_program(|a, l| {
        let (text, part) = (l.at(0x100), l.at(0x104));
        mfc42_call(a, l, 537, text, &[l.at(0x10)])?;
        mfc42_call(a, l, 5710, text, &[part, 2])?;
        a.mov(edx, dword_ptr(part))?;
        a.cmp(dword_ptr(edx), 0x6665)?;
        check(a, false, 0)?;
        // A negative start counts as zero.
        mfc42_call(a, l, 4278, text, &[part, u32::MAX, 3])?;
        a.mov(edx, dword_ptr(part))?;
        a.cmp(dword_ptr(edx), 0x63_6261)?;
        check(a, false, 1)?;
        // The whole string shares its buffer.
        mfc42_call(a, l, 4278, text, &[part, 0, 100])?;
        a.mov(edx, dword_ptr(part))?;
        a.cmp(dword_ptr(text), edx)?;
        check(a, false, 2)?;
        mfc42_call(a, l, 2784, text, &[l.at(0x20)])?;
        a.cmp(eax, 3)?;
        check(a, false, 3)?;
        mfc42_call(a, l, 1187, 0, &[l.at(0), 4, 1])?;
        a.cmp(eax, 1)?;
        check(a, false, 4)?;
        mfc42_call(a, l, 1187, 0, &[0, 0, 0])?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        let array = l.at(0x110);
        mfc42_call(a, l, 559, array, &[])?;
        mfc42_call(a, l, 5862, array, &[3, 77])?;
        a.cmp(dword_ptr(array + 8), 4)?;
        check(a, false, 6)?;
        a.mov(edx, dword_ptr(array + 4))?;
        a.cmp(dword_ptr(edx + 12), 77)?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_slices", None, &[], exe), 255);
}

/// The settings that a program keeps with WriteProfileInt and
/// WriteProfileString, in the registry once it has named its key and in an
/// .INI file before (fixtures/probe-mfc42-profile-write).
#[test]
fn mfc42_keeps_the_applications_settings() {
    let exe = mfc42_program(|a, l| {
        let (app, text) = (l.at(0x200), l.at(0x100));
        let (section, entry) = (l.at(0x10), l.at(0x20));
        let file = l.at(0x110);
        for (i, part) in [*b"C:\\T", *b".INI"].into_iter().enumerate() {
            a.mov(dword_ptr(file + i as u32 * 4), i32::from_le_bytes(part))?;
        }
        mfc42_call(a, l, 561, app, &[0])?;
        a.mov(dword_ptr(app + 148), file as i32)?;
        mfc42_call(a, l, 6402, app, &[section, entry, -7i32 as u32])?;
        mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
        a.cmp(eax, -7)?;
        check(a, false, 0)?;
        mfc42_call(a, l, 6403, app, &[section, entry, 0])?;
        mfc42_call(a, l, 3522, app, &[text, section, entry, l.at(0x20)])?;
        a.mov(edx, dword_ptr(text))?;
        a.cmp(word_ptr(edx), 0x6466)?;
        check(a, false, 1)?;
        // SetRegistryKey frees the name, and this one isn't from the heap.
        a.mov(dword_ptr(app + 148), 0)?;
        mfc42_call(a, l, 6117, app, &[l.at(0x30)])?;
        mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
        a.cmp(eax, 71)?;
        check(a, false, 2)?;
        mfc42_call(a, l, 6402, app, &[section, entry, 42])?;
        a.cmp(eax, 1)?;
        check(a, false, 3)?;
        mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
        a.cmp(eax, 42)?;
        check(a, false, 4)?;
        mfc42_call(a, l, 6403, app, &[section, entry, l.at(0x10)])?;
        mfc42_call(a, l, 3522, app, &[text, section, entry, 0])?;
        a.mov(edx, dword_ptr(text))?;
        a.cmp(word_ptr(edx + 4), 0x6665)?;
        check(a, false, 5)?;
        // Without an entry the section goes, and then there is none.
        mfc42_call(a, l, 6403, app, &[section, 0, 0])?;
        a.cmp(eax, 1)?;
        check(a, false, 6)?;
        mfc42_call(a, l, 6403, app, &[section, 0, 0])?;
        a.test(eax, eax)?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_settings", None, &[], exe), 255);
}

/// WriteProfileString without an entry removes a section. NULL for the
/// section or a backslash before its name is refused: neither may take the
/// application's own key with all its settings
/// (fixtures/probe-mfc42-profile-write).
#[test]
fn mfc42_removes_no_settings_without_a_sections_name() {
    let exe = mfc42_program(|a, l| {
        let app = l.at(0x200);
        let (section, entry, slashed) = (l.at(0x11), l.at(0x20), l.at(0x100));
        mfc42_call(a, l, 561, app, &[l.at(0x10)])?;
        mfc42_call(a, l, 6117, app, &[l.at(0x30)])?;
        mfc42_call(a, l, 6402, app, &[section, entry, 42])?;
        // The section's name after a backslash.
        a.mov(eax, dword_ptr(section))?;
        a.mov(edx, dword_ptr(section + 4))?;
        a.mov(byte_ptr(slashed), 0x5C)?;
        a.mov(dword_ptr(slashed + 1), eax)?;
        a.mov(dword_ptr(slashed + 5), edx)?;
        for (i, name) in [0, slashed].into_iter().enumerate() {
            mfc42_call(a, l, 6403, app, &[name, 0, 0])?;
            a.test(eax, eax)?;
            check(a, false, i as u32 * 2)?;
            mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
            a.cmp(eax, 42)?;
            check(a, false, i as u32 * 2 + 1)?;
        }
        Ok(())
    });
    assert_eq!(run("mfc42_unnamed_section", None, &[], exe), 15);
}

/// An application without a name keeps its settings in the vendor's key
/// itself until AfxWinMain names it. Two backslashes in a row in a
/// section's name are refused, and a lone one stands for the application's
/// key. The destructor leaves its three texts' addresses
/// (fixtures/probe-mfc42-profile-write).
#[test]
fn mfc42_keeps_settings_before_the_application_has_a_name() {
    let exe = mfc42_program(|a, l| {
        let app = l.at(0x200);
        let (section, entry, slashes) = (l.at(0x10), l.at(0x20), l.at(0x100));
        let read = |a: &mut CodeAssembler, section: u32, value: i32, bit: u32| {
            mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
            a.cmp(eax, value)?;
            check(a, false, bit)
        };
        mfc42_call(a, l, 561, app, &[0])?;
        mfc42_call(a, l, 6117, app, &[l.at(0x30)])?;
        mfc42_call(a, l, 6402, app, &[section, entry, 42])?;
        read(a, section, 42, 0)?;
        a.mov(dword_ptr(app + 148), l.at(0x20) as i32)?;
        read(a, section, 71, 1)?;
        // "a\\\\b"
        a.mov(dword_ptr(slashes), i32::from_le_bytes(*b"a\\\\b"))?;
        mfc42_call(a, l, 6402, app, &[slashes, entry, 42])?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        read(a, slashes, 71, 3)?;
        // "\\", whose removal takes the application's key.
        a.mov(dword_ptr(slashes), i32::from(b'\\'))?;
        mfc42_call(a, l, 6402, app, &[slashes, entry, 42])?;
        read(a, l.at(0x40), 42, 4)?;
        mfc42_call(a, l, 6403, app, &[slashes, 0, 0])?;
        a.cmp(eax, 1)?;
        check(a, false, 5)?;
        read(a, l.at(0x40), 71, 6)?;
        a.mov(esi, dword_ptr(app + 128))?;
        mfc42_call(a, l, 815, app, &[])?;
        a.cmp(dword_ptr(app + 128), esi)?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_early_settings", None, &[], exe), 255);
}

/// A child that CWnd::Create couldn't make leaves the last error 0
/// (fixtures/probe-mfc42-string-list).
#[test]
fn mfc42_clears_the_last_error_when_no_window_is_made() {
    let exe = mfc42_program(|a, l| {
        let list = l.at(0x200);
        mfc42_call(a, l, 567, list, &[])?;
        // Windows 9x keeps the last error at offset 60h of the TIB.
        a.mov(ecx, dword_ptr(0x18).fs())?;
        a.mov(dword_ptr(ecx + 0x60), 4242)?;
        mfc42_call(a, l, 2099, list, &[0x4000_0000, l.at(0x100), 0, 77])?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        a.mov(ecx, dword_ptr(0x18).fs())?;
        a.cmp(dword_ptr(ecx + 0x60), 0)?;
        check(a, false, 1)
    });
    assert_eq!(run("mfc42_no_parent", None, &[], exe), 3);
}

/// CArchive::Read near the end of the file needs room only for the bytes
/// that there are, not for all it asks for: the page after the buffer
/// isn't there (fixtures/probe-mfc42-string-list).
#[test]
fn mfc42_reads_the_rest_of_a_file_into_a_short_buffer() {
    let exe = mfc42_program(|a, l| {
        let (file, ar, back) = (l.at(0x100), l.at(0x200), l.at(0x400));
        mfc42_call(a, l, 353, file, &[l.at(0x30), 0x1001])?;
        mfc42_call(a, l, 6385, file, &[l.at(0), 178])?;
        mfc42_call(a, l, 665, file, &[])?;
        mfc42_call(a, l, 353, file, &[l.at(0x30), 0])?;
        mfc42_call(a, l, 273, ar, &[file, 1, 128, 0])?;
        mfc42_call(a, l, 5440, ar, &[back, 128])?;
        call(a, l.import("VirtualAlloc"), &[0, 0x2000, 0x2000, 4])?;
        a.mov(esi, eax)?;
        a.push(4)?;
        a.push(0x1000)?;
        a.push(0x1000)?;
        a.push(esi)?;
        a.call(l.import("VirtualAlloc"))?;
        a.push(5440)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(100)?;
        a.lea(edx, dword_ptr(esi + 0x1000 - 60))?;
        a.push(edx)?;
        a.mov(ecx, ar as i32)?;
        a.call(eax)?;
        a.cmp(eax, 50)?;
        check(a, false, 0)?;
        // A read leaves the last error alone, which Windows 9x keeps at
        // offset 60h of the TIB.
        a.mov(ecx, dword_ptr(0x18).fs())?;
        a.mov(dword_ptr(ecx + 0x60), 4242)?;
        mfc42_call(a, l, 5440, ar, &[back, 1])?;
        a.mov(ecx, dword_ptr(0x18).fs())?;
        a.cmp(dword_ptr(ecx + 0x60), 4242)?;
        check(a, false, 1)
    });
    assert_eq!(run("mfc42_short_buffer", None, &[], exe), 3);
}

/// CStringList's nodes, and a count that an archive's window has no room
/// for (fixtures/probe-mfc42-string-list).
#[test]
fn mfc42_string_lists_and_counts_in_an_archive() {
    let exe = mfc42_program(|a, l| {
        let (list, mem, ar) = (l.at(0x100), l.at(0x200), l.at(0x300));
        mfc42_call(a, l, 542, list, &[2])?;
        mfc42_call(a, l, 1085, list, &[l.at(0x20)])?;
        mfc42_call(a, l, 1085, list, &[l.at(0x10)])?;
        // The tail, with its own copy of the text and the node before it.
        a.cmp(eax, dword_ptr(list + 8))?;
        check(a, false, 0)?;
        a.mov(eax, dword_ptr(list + 8))?;
        a.mov(edx, dword_ptr(eax + 8))?;
        a.cmp(word_ptr(edx + 4), 0x6665)?;
        check(a, false, 1)?;
        a.mov(eax, dword_ptr(list + 8))?;
        a.mov(edx, dword_ptr(eax + 4))?;
        a.cmp(edx, dword_ptr(list + 4))?;
        check(a, false, 2)?;
        mfc42_call(a, l, 5601, list, &[])?;
        a.cmp(dword_ptr(list + 12), 0)?;
        check(a, false, 3)?;
        mfc42_call(a, l, 802, list, &[])?;
        mfc42_call(a, l, 403, mem, &[1024])?;
        mfc42_call(a, l, 273, ar, &[mem, 0, 128, 0])?;
        mfc42_call(a, l, 6383, ar, &[l.at(0x10), 127])?;
        mfc42_call(a, l, 6394, ar, &[5])?;
        // The word starts the next window, after 127 bytes.
        a.cmp(dword_ptr(mem + 20), 127)?;
        check(a, false, 4)?;
        a.mov(edx, dword_ptr(ar + 36))?;
        a.sub(edx, dword_ptr(ar + 44))?;
        a.cmp(edx, 2)?;
        check(a, false, 5)?;
        // Whole windows leave an empty one.
        mfc42_call(a, l, 6383, ar, &[l.at(0x10), 126 + 256])?;
        a.cmp(dword_ptr(mem + 20), 127 + 128 + 256)?;
        check(a, false, 6)?;
        a.mov(edx, dword_ptr(ar + 36))?;
        a.cmp(edx, dword_ptr(ar + 44))?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_string_list", None, &[], exe), 255);
}

/// A machine that an older version saved has the vendor's key in the
/// module's state, and the .INI file's name still in the application. Its
/// settings are under the application's name all the same.
#[test]
fn mfc42_finds_the_settings_of_an_older_saved_machine() {
    let exe = mfc42_program(|a, l| {
        let (app, vendor) = (l.at(0x200), l.at(0x100));
        let (section, entry) = (l.at(0x10), l.at(0x20));
        mfc42_call(a, l, 561, app, &[l.at(0x10)])?;
        mfc42_call(a, l, 6117, app, &[l.at(0x30)])?;
        mfc42_call(a, l, 6402, app, &[section, entry, 42])?;
        // What SetRegistryKey of that version left.
        mfc42_call(a, l, 537, vendor, &[l.at(0x30)])?;
        mfc42_call(a, l, 1168, 0, &[])?;
        a.mov(edx, dword_ptr(vendor))?;
        a.mov(dword_ptr(eax + 0x1118), edx)?;
        a.mov(dword_ptr(app + 128), 0)?;
        a.mov(dword_ptr(app + 148), l.at(0x30) as i32)?;
        mfc42_call(a, l, 3521, app, &[section, entry, 71])?;
        a.cmp(eax, 42)?;
        check(a, false, 0)
    });
    assert_eq!(run("mfc42_old_settings", None, &[], exe), 1);
}

/// A call that meets a page that isn't there runs again once the program's
/// handler has committed it, and then has its effect once: CArchive::Read
/// loses nothing of the window, and CStringList::AddTail adds one node.
#[test]
fn mfc42_calls_have_one_effect_when_memory_is_committed_on_demand() {
    let exe = mfc42_program(|a, l| {
        let (file, ar, list) = (l.at(0x100), l.at(0x200), l.at(0x300));
        let (handler, bytes) = (dword_ptr(l.at(0x3C0)), l.at(0x400));
        let mut start = a.create_label();
        let mut next = a.create_label();
        // The handler, whose address the call leaves on the stack. It
        // commits the page at the address in the exception's record, and
        // goes on where it was raised.
        a.call(start)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.push(4)?;
        a.push(0x1000)?;
        a.push(1)?;
        a.push(dword_ptr(eax + 24))?;
        a.call(l.import("VirtualAlloc"))?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut start)?;
        a.pop(handler)?;
        // A file with the bytes 0 to 255.
        a.xor(ecx, ecx)?;
        a.set_label(&mut next)?;
        a.mov(byte_ptr(ecx + bytes), cl)?;
        a.inc(cl)?;
        a.jne(next)?;
        mfc42_call(a, l, 353, file, &[l.at(0x30), 0x1001])?;
        mfc42_call(a, l, 6385, file, &[bytes, 256])?;
        mfc42_call(a, l, 665, file, &[])?;
        mfc42_call(a, l, 353, file, &[l.at(0x30), 0])?;
        mfc42_call(a, l, 273, ar, &[file, 1, 128, 0])?;
        mfc42_call(a, l, 542, list, &[10])?;
        // Three pages, of which the first is there.
        call(a, l.import("VirtualAlloc"), &[0, 0x3000, 0x2000, 4])?;
        a.mov(esi, eax)?;
        a.push(4)?;
        a.push(0x1000)?;
        a.push(0x1000)?;
        a.push(esi)?;
        a.call(l.import("VirtualAlloc"))?;
        a.push(handler)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        // The first window's 128 bytes fit in the first page. The other 72
        // reach into the second.
        a.push(5440)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(200)?;
        a.lea(edx, dword_ptr(esi + 0x1000 - 150))?;
        a.push(edx)?;
        a.mov(ecx, ar as i32)?;
        a.call(eax)?;
        a.cmp(eax, 200)?;
        check(a, false, 0)?;
        a.cmp(byte_ptr(esi + 0x1000 - 150), 0)?;
        check(a, false, 1)?;
        a.cmp(byte_ptr(esi + 0x1000 - 150 + 199), 199)?;
        check(a, false, 2)?;
        // The text is in the third page.
        a.push(1085)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.lea(edx, dword_ptr(esi + 0x2000))?;
        a.push(edx)?;
        a.mov(ecx, list as i32)?;
        a.call(eax)?;
        a.cmp(dword_ptr(list + 12), 1)?;
        check(a, false, 3)?;
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)
    });
    assert_eq!(run("mfc42_commit_on_demand", None, &[], exe), 15);
}

/// A CPen that the built-in constructor makes has the class that its
/// accessor gives (fixtures/probe-mfc42-string-list).
#[test]
fn mfc42_a_pen_names_its_own_class() {
    let exe = mfc42_program(|a, l| {
        let pen = l.at(0x100);
        mfc42_call(a, l, 472, pen, &[0, 1, 0])?;
        a.mov(edx, dword_ptr(pen))?;
        a.mov(ecx, pen as i32)?;
        a.call(dword_ptr(edx))?;
        a.mov(esi, eax)?;
        mfc42_call(a, l, 3693, 0, &[])?;
        a.cmp(eax, esi)?;
        check(a, false, 0)
    });
    assert_eq!(run("mfc42_pen_class", None, &[], exe), 1);
}

/// CFile::Open of an absent file fills the exception, and ReportError
/// goes to the DoMessageBox of the program's own CWinApp.
#[test]
fn mfc42_reports_a_failed_open_through_the_application() {
    let exe = mfc42_program(|a, l| {
        let (file, error, app) = (l.at(0x100), l.at(0x120), l.at(0x200));
        let (table, room) = (l.at(0x300), l.at(0x400));
        let mut start = a.create_label();
        a.call(start)?;
        // DoMessageBox(text, type, help context), in the table's slot 37.
        a.mov(eax, dword_ptr(esp + 8))?;
        a.add(eax, 40)?;
        a.ret_1(12)?;
        a.set_label(&mut start)?;
        a.pop(dword_ptr(table + 37 * 4))?;
        mfc42_call(a, l, 354, file, &[])?;
        a.cmp(dword_ptr(file + 4), -1)?;
        check(a, false, 0)?;
        mfc42_call(a, l, 350, error, &[])?;
        a.cmp(dword_ptr(error + 4), 1)?;
        check(a, false, 1)?;
        mfc42_call(a, l, 540, error + 16, &[])?;
        mfc42_call(a, l, 5186, file, &[l.at(0x30), 0, error])?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.cmp(dword_ptr(error + 8), 2)?;
        check(a, false, 3)?;
        a.cmp(dword_ptr(error + 12), 2)?;
        check(a, false, 4)?;
        // The file's message cut to four characters, and its context.
        mfc42_call(a, l, 3127, error, &[room, 5, room + 16])?;
        a.cmp(byte_ptr(room + 4), 0)?;
        check(a, false, 5)?;
        a.cmp(dword_ptr(room + 16), 0xF1A2)?;
        check(a, false, 6)?;
        mfc42_call(a, l, 561, app, &[0])?;
        a.mov(dword_ptr(app), table as i32)?;
        mfc42_call(a, l, 5651, error, &[2, 0])?;
        a.cmp(eax, 42)?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_reports", None, &[], exe), 255);
}

/// CImageList::FromHandle gives the object that Attach mapped, before a
/// temporary one, and no object of a handle after the destructor. The
/// handles name no image list, which nothing checks
/// (fixtures/probe-mfc42-list-image).
#[test]
fn mfc42_image_lists_keep_their_own_handle_map() {
    let exe = mfc42_program(|a, l| {
        let object = l.at(0x100);
        mfc42_call(a, l, 384, object, &[])?;
        mfc42_call(a, l, 1642, object, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        mfc42_call(a, l, 1642, object, &[0x5678])?;
        a.cmp(eax, 1)?;
        check(a, false, 1)?;
        mfc42_call(a, l, 2862, 0, &[0x5678])?;
        a.cmp(eax, object as i32)?;
        check(a, false, 2)?;
        mfc42_call(a, l, 2862, 0, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        // A wrapper of its own for another handle, the same one each time.
        mfc42_call(a, l, 2862, 0, &[0x1234])?;
        a.mov(esi, eax)?;
        a.cmp(dword_ptr(esi + 4), 0x1234)?;
        check(a, false, 4)?;
        mfc42_call(a, l, 2862, 0, &[0x1234])?;
        a.cmp(eax, esi)?;
        check(a, false, 5)?;
        mfc42_call(a, l, 686, object, &[])?;
        a.cmp(dword_ptr(object + 4), 0)?;
        check(a, false, 6)?;
        mfc42_call(a, l, 2862, 0, &[0x5678])?;
        a.cmp(eax, object as i32)?;
        check(a, true, 7)
    });
    assert_eq!(run("mfc42_image_lists", None, &[], exe), 255);
}

/// CListCtrl's item methods on a list view, and its WM_NCDESTROY: the
/// image list that a CImageList has stays when the control goes, and the
/// one without an object goes with it
/// (fixtures/probe-mfc42-list-image).
#[test]
fn mfc42_a_list_control_leaves_the_image_lists_that_objects_have() {
    let mut data = vec![0; 0x800];
    put(&mut data, 0, b"MFC42.DLL");
    put(&mut data, 0x10, b"SysListView32");
    put(&mut data, 0x20, b"one");
    put(&mut data, 0x30, b"STATIC");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        ),
        ("USER32.DLL", &["CreateWindowExA", "SendMessageA"]),
        (
            "COMCTL32.DLL",
            &[
                "InitCommonControls",
                "ImageList_Create",
                "ImageList_SetImageCount",
                "ImageList_GetImageCount",
            ],
        ),
    ];
    let exe = program(imports, &data, |a, l| {
        let (list, table, owner) = (l.at(0x100), l.at(0x200), l.at(0x300));
        let (parent, window, images) = (l.at(0x310), l.at(0x314), l.at(0x318));
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        a.call(l.import("InitCommonControls"))?;
        let top = [0, l.at(0x30), 0, 0x8000_0000, 0, 0, 300, 200, 0, 0, 0, 0];
        call(a, l.import("CreateWindowExA"), &top)?;
        a.mov(dword_ptr(parent), eax)?;
        for _ in 0..3 {
            a.push(0)?;
        }
        a.push(dword_ptr(parent))?;
        // WS_CHILD and LVS_REPORT.
        let child = [0, l.at(0x10), 0, 0x4000_0001, 0, 0, 200, 100];
        call(a, l.import("CreateWindowExA"), &child)?;
        a.mov(dword_ptr(window), eax)?;

        // A CWnd with its own table, whose GetMessageMap is CListCtrl's.
        mfc42_call(a, l, 567, list, &[])?;
        a.mov(edx, dword_ptr(list))?;
        for slot in 0..48 {
            a.mov(eax, dword_ptr(edx + slot * 4))?;
            a.mov(dword_ptr(table + slot * 4), eax)?;
        }
        a.push(3370)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.mov(dword_ptr(table + 12 * 4), eax)?;
        a.mov(dword_ptr(list), table as i32)?;
        a.push(6242)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(dword_ptr(window))?;
        a.mov(ecx, list as i32)?;
        a.call(eax)?;

        // A column without a subitem, then an item with text and data.
        let calls: [(u32, &[u32], i32); 6] = [
            (3996, &[0, l.at(0x20), 0, 50, u32::MAX], 0),
            (3998, &[5, 0, l.at(0x20), 0, 0, 0, 0x1234], 0),
            (3286, &[0], 0x1234),
            (6007, &[0, 0, 4, 0, 0, 0, 0, 0x4321], 1),
            (3286, &[0], 0x4321),
            (3286, &[9], 0),
        ];
        for (bit, (ordinal, args, wanted)) in calls.into_iter().enumerate() {
            mfc42_call(a, l, ordinal, list, args)?;
            a.cmp(eax, wanted)?;
            check(a, false, bit as u32)?;
        }

        mfc42_call(a, l, 384, owner, &[])?;
        for i in 0..2 {
            let at = images + i * 4;
            call(a, l.import("ImageList_Create"), &[16, 16, 0, 1, 1])?;
            a.mov(dword_ptr(at), eax)?;
            a.push(1)?;
            a.push(eax)?;
            a.call(l.import("ImageList_SetImageCount"))?;
            // LVM_SETIMAGELIST.
            a.push(dword_ptr(at))?;
            a.push(i as i32)?;
            a.push(0x1003)?;
            a.push(dword_ptr(window))?;
            a.call(l.import("SendMessageA"))?;
        }
        a.push(1642)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(dword_ptr(images))?;
        a.mov(ecx, owner as i32)?;
        a.call(eax)?;
        mfc42_call(a, l, 2446, list, &[])?;
        for i in 0..2 {
            a.push(dword_ptr(images + i * 4))?;
            a.call(l.import("ImageList_GetImageCount"))?;
            a.cmp(eax, 1 - i as i32)?;
            check(a, false, 6 + i)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_list_control", None, &[], exe), 255);
}

/// Where `mfc42_exchange_program` keeps its handles and what its
/// DoMessageBox adds up, in the data.
const EXCHANGE_EDIT: u32 = 0x474;
const EXCHANGE_BOXES: u32 = 0x478;
const EXCHANGE_WINDOW: u32 = 0x300;

/// A program with a CWnd over a window that has the edit control 1001. Its
/// DoDataExchange is `exchange`, which finds the CDataExchange in EBP and
/// whose functions `pushed_call` calls. Texts of eight bytes each for the
/// control follow each other from 20h, and `cases` is the rest of the
/// program: the bits it leaves in EBX are the exit code.
fn mfc42_exchange_program(
    texts: &[&str],
    exchange: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
    cases: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut data = vec![0; 0x800];
    put(&mut data, 0, b"MFC42.DLL");
    put(&mut data, 0x10, b"EDIT");
    put(&mut data, 0x18, b"STATIC");
    for (i, text) in texts.iter().enumerate() {
        put(&mut data, 0x20 + i * 8, text.as_bytes());
    }
    let user = &[
        "CreateWindowExA",
        "SetWindowTextA",
        "GetWindowTextA",
        "SendMessageA",
        "GetFocus",
        "SetFocus",
    ];
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        ),
        ("USER32.DLL", user),
    ];
    program(imports, &data, |a, l| {
        let (app, app_table) = (l.at(0x100), l.at(0x200));
        let (window, table) = (l.at(EXCHANGE_WINDOW), l.at(0x380));
        let (parent, edit) = (l.at(0x470), l.at(EXCHANGE_EDIT));
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        mfc42_call(a, l, 561, app, &[0])?;
        mfc42_call(a, l, 567, window, &[])?;
        for (object, copy, slots) in [(app, app_table, 41), (window, table, 48)] {
            a.mov(edx, dword_ptr(object))?;
            for slot in 0..slots {
                a.mov(eax, dword_ptr(edx + slot * 4))?;
                a.mov(dword_ptr(copy + slot * 4), eax)?;
            }
            a.mov(dword_ptr(object), copy as i32)?;
        }
        // The application's DoMessageBox adds up the help contexts.
        let mut start = a.create_label();
        a.call(start)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.add(dword_ptr(l.at(EXCHANGE_BOXES)), eax)?;
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut start)?;
        a.pop(dword_ptr(app_table + 37 * 4))?;
        let mut after = a.create_label();
        a.call(after)?;
        a.push(ebp)?;
        a.mov(ebp, dword_ptr(esp + 8))?;
        exchange(a, l)?;
        a.pop(ebp)?;
        a.ret_1(4)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(table + 35 * 4))?;

        let top = [0, l.at(0x18), 0, 0x9000_0000, 0, 0, 300, 200, 0, 0, 0, 0];
        call(a, l.import("CreateWindowExA"), &top)?;
        a.mov(dword_ptr(parent), eax)?;
        for arg in [0, 0, 1001] {
            a.push(arg)?;
        }
        a.push(eax)?;
        let child = [0, l.at(0x10), 0, 0x5000_0000, 0, 0, 200, 20];
        call(a, l.import("CreateWindowExA"), &child)?;
        a.mov(dword_ptr(edit), eax)?;
        a.push(1651)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(dword_ptr(parent))?;
        a.mov(ecx, window as i32)?;
        a.call(eax)?;
        cases(a, l)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    })
}

/// Calls MFC42's `ordinal`, a global function whose arguments the program
/// has pushed.
fn pushed_call(a: &mut CodeAssembler, l: &Layout, ordinal: i32) -> Result<(), IcedError> {
    a.push(ordinal)?;
    a.push(edi)?;
    a.call(l.import("GetProcAddress"))?;
    a.call(eax)
}

/// Gives the edit control text `text` and the focus to its parent, saves
/// with UpdateData, and leaves 0 in ESI if that returned `result` and the
/// control has the focus exactly when it was refused.
fn save_exchange(
    a: &mut CodeAssembler,
    l: &Layout,
    text: u32,
    result: i32,
) -> Result<(), IcedError> {
    let edit = l.at(EXCHANGE_EDIT);
    a.push(dword_ptr(l.at(0x470)))?;
    a.call(l.import("SetFocus"))?;
    a.push(l.at(0x20 + text * 8) as i32)?;
    a.push(dword_ptr(edit))?;
    a.call(l.import("SetWindowTextA"))?;
    mfc42_call(a, l, 6334, l.at(EXCHANGE_WINDOW), &[1])?;
    a.mov(esi, eax)?;
    a.xor(esi, result)?;
    a.call(l.import("GetFocus"))?;
    a.xor(ecx, ecx)?;
    a.cmp(eax, dword_ptr(edit))?;
    a.sete(cl)?;
    a.xor(ecx, 1 - result)?;
    a.or(esi, ecx)
}

/// UpdateData with DDX_Text of a number and DDV_MinMaxInt: a value that is
/// refused shows a box, gives its control the focus, and makes UpdateData
/// return FALSE (fixtures/probe-mfc42-exchange).
#[test]
fn mfc42_data_exchange_reads_and_checks_numbers() {
    let (value, ranged) = (0x460, 0x464);
    let exchange = |a: &mut CodeAssembler, l: &Layout| {
        a.push(l.at(value) as i32)?;
        a.push(1001)?;
        a.push(ebp)?;
        pushed_call(a, l, 2362)?;
        let mut unchecked = a.create_label();
        a.cmp(dword_ptr(l.at(ranged)), 0)?;
        a.je(unchecked)?;
        a.push(10)?;
        a.push(5)?;
        a.push(dword_ptr(l.at(value)))?;
        a.push(ebp)?;
        pushed_call(a, l, 2294)?;
        a.set_label(&mut unchecked)?;
        a.nop()
    };
    let exe = mfc42_exchange_program(
        &[" -7 ", "-0", "3x", "4", "10", "11"],
        exchange,
        |a, l| {
            // Whether the range is checked, UpdateData's result and the
            // value after it. A refused text leaves the value alone.
            let cases = [
                (0, 1, -7),
                (0, 0, -7),
                (0, 0, -7),
                (1, 0, 4),
                (1, 1, 10),
                (1, 0, 11),
            ];
            for (i, (checked, result, wanted)) in cases.into_iter().enumerate() {
                a.mov(dword_ptr(l.at(ranged)), checked)?;
                save_exchange(a, l, i as u32, result)?;
                a.mov(eax, dword_ptr(l.at(value)))?;
                a.sub(eax, wanted)?;
                a.or(esi, eax)?;
                check(a, false, i as u32)?;
            }
            a.cmp(dword_ptr(l.at(EXCHANGE_BOXES)), 2 * 0xF110 + 2 * 0xF112)?;
            check(a, false, 6)?;
            // Loading shows the number.
            a.mov(dword_ptr(l.at(value)), -12)?;
            mfc42_call(a, l, 6334, l.at(EXCHANGE_WINDOW), &[0])?;
            a.push(8)?;
            a.push(l.at(0x20) as i32)?;
            a.push(dword_ptr(l.at(EXCHANGE_EDIT)))?;
            a.call(l.import("GetWindowTextA"))?;
            a.cmp(dword_ptr(l.at(0x20)), i32::from_le_bytes(*b"-12\0"))?;
            check(a, false, 7)
        },
    );
    assert_eq!(run("mfc42_exchange_numbers", None, &[], exe), 255);
}

/// The same with DDX_Text of a string and DDV_MaxChars, which also limits
/// what can be typed, and with a control that isn't there: a box without a
/// help context, and the focus stays.
#[test]
fn mfc42_data_exchange_limits_texts_and_misses_controls() {
    let (string, id) = (0x460, 0x464);
    let exchange = |a: &mut CodeAssembler, l: &Layout| {
        a.push(l.at(string) as i32)?;
        a.push(dword_ptr(l.at(id)))?;
        a.push(ebp)?;
        pushed_call(a, l, 2370)?;
        a.push(3)?;
        a.push(l.at(string) as i32)?;
        a.push(ebp)?;
        pushed_call(a, l, 2289)
    };
    let exe = mfc42_exchange_program(&["abc", "abcd"], exchange, |a, l| {
        mfc42_call(a, l, 540, l.at(string), &[])?;
        a.mov(dword_ptr(l.at(id)), 1001)?;
        for (text, result) in [(0, 1), (1, 0)] {
            save_exchange(a, l, text, result)?;
            // The text's length, from the string's header.
            a.mov(eax, dword_ptr(l.at(string)))?;
            a.mov(eax, dword_ptr(eax - 8))?;
            a.sub(eax, 3 + text as i32)?;
            a.or(esi, eax)?;
            check(a, false, text)?;
        }
        // EM_GETLIMITTEXT, which the text that fits has set.
        for arg in [0, 0, 0xD5] {
            a.push(arg)?;
        }
        a.push(dword_ptr(l.at(EXCHANGE_EDIT)))?;
        a.call(l.import("SendMessageA"))?;
        a.cmp(eax, 3)?;
        check(a, false, 2)?;
        a.mov(dword_ptr(l.at(id)), 1999)?;
        // The focus stays on the parent, so ESI holds that one difference.
        save_exchange(a, l, 0, 0)?;
        a.cmp(esi, 1)?;
        check(a, false, 3)?;
        a.cmp(dword_ptr(l.at(EXCHANGE_BOXES)), 0xF114)?;
        check(a, false, 4)?;
        // EM_LIMITTEXT takes 16 bits, and one line at most 32766.
        for (i, (asked, limit)) in [(0, 0x7FFE), (0x1_0005, 5)].into_iter().enumerate() {
            for (msg, wp) in [(0xC5, asked), (0xD5, 0)] {
                a.push(0)?;
                a.push(wp)?;
                a.push(msg)?;
                a.push(dword_ptr(l.at(EXCHANGE_EDIT)))?;
                a.call(l.import("SendMessageA"))?;
            }
            a.cmp(eax, limit)?;
            check(a, false, 5 + i as u32)?;
        }
        Ok(())
    });
    assert_eq!(run("mfc42_exchange_texts", None, &[], exe), 127);
}

/// CRichEditCtrl loads RICHED32 for its window. SetSel and the formats
/// reach the control, and the formats' sizes are filled in
/// (fixtures/probe-mfc42-exchange).
#[test]
fn mfc42_a_rich_edit_control_loads_its_library() {
    let mut data = vec![0; 0x800];
    put(&mut data, 0, b"MFC42.DLL");
    put(&mut data, 0x10, b"RICHED32.DLL");
    put(&mut data, 0x20, b"some words");
    for (i, side) in [10u32, 20, 110, 80].iter().enumerate() {
        put(&mut data, 0x30 + i * 4, &side.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &[
                "LoadLibraryA",
                "GetProcAddress",
                "ExitProcess",
                "GetModuleHandleA",
            ],
        ),
        ("USER32.DLL", &["SendMessageA", "SetWindowTextA", "IsWindow"]),
    ];
    let exe = program(imports, &data, |a, l| {
        let (rich, format, selection) = (l.at(0x100), l.at(0x200), l.at(0x300));
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        mfc42_call(a, l, 567, rich, &[])?;
        // WS_POPUP and ES_MULTILINE, without a parent.
        mfc42_call(a, l, 2111, rich, &[0x8000_0004, l.at(0x30), 0, 0])?;
        a.cmp(eax, 1)?;
        check(a, false, 0)?;
        call(a, l.import("GetModuleHandleA"), &[l.at(0x10)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        a.mov(esi, dword_ptr(rich + 32))?;
        a.push(l.at(0x20) as i32)?;
        a.push(esi)?;
        a.call(l.import("SetWindowTextA"))?;
        mfc42_call(a, l, 6134, rich, &[2, 5])?;
        // EM_EXGETSEL.
        a.push(selection as i32)?;
        a.push(0)?;
        a.push(0x434)?;
        a.push(esi)?;
        a.call(l.import("SendMessageA"))?;
        a.mov(eax, dword_ptr(selection))?;
        a.shl(eax, 8)?;
        a.or(eax, dword_ptr(selection + 4))?;
        a.cmp(eax, 0x205)?;
        check(a, false, 2)?;
        for (bit, ordinal, size) in [(3, 6136, 60), (4, 6070, 156)] {
            mfc42_call(a, l, ordinal, rich, &[format])?;
            a.sub(dword_ptr(format), size)?;
            a.cmp(dword_ptr(format), 0)?;
            check(a, false, bit)?;
        }
        mfc42_call(a, l, 781, rich, &[])?;
        a.push(esi)?;
        a.call(l.import("IsWindow"))?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_rich_edit", None, &[], exe), 63);
}

/// CGdiObject::Attach and CDC::Attach on an object that holds a handle
/// take the new one, and refuse none (fixtures/probe-mfc42-file-table).
#[test]
fn mfc42_a_graphics_object_takes_another_handle() {
    let exe = mfc42_program(|a, l| {
        let object = l.at(0x100);
        for (attach, first) in [(1641, 0), (1640, 4)] {
            for (handle, wanted, bit) in [(0x111, 1, 0), (0x222, 1, 1), (0, 0, 2)] {
                mfc42_call(a, l, attach, object, &[handle])?;
                a.cmp(eax, wanted)?;
                check(a, false, first + bit)?;
            }
            a.cmp(dword_ptr(object + 4), 0x222)?;
            check(a, false, first + 3)?;
        }
        Ok(())
    });
    assert_eq!(run("mfc42_attach_again", None, &[], exe), 255);
}

/// A program that made a CFile with new deletes it through its table.
#[test]
fn mfc42_deletes_a_file_through_its_table() {
    let exe = mfc42_program(|a, l| {
        mfc42_call(a, l, 823, 0, &[16])?;
        a.add(esp, 4)?;
        a.mov(esi, eax)?;
        a.push(354)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        // Open for writing with create, then write and take the length,
        // in the slots of fixtures/probe-mfc42-file-table.
        let mut slot = |slot: i32, args: &[u32]| {
            for &arg in args.iter().rev() {
                a.push(arg as i32)?;
            }
            a.mov(ecx, esi)?;
            a.mov(eax, dword_ptr(esi))?;
            a.call(dword_ptr(eax + 4 * slot))
        };
        slot(10, &[l.at(0x30), 0x1001, 0])?;
        slot(16, &[l.at(0x10), 6])?;
        slot(14, &[])?;
        a.cmp(eax, 6)?;
        check(a, false, 0)?;
        a.mov(eax, dword_ptr(esi))?;
        a.mov(ecx, esi)?;
        a.push(1)?;
        a.call(dword_ptr(eax + 4))?;
        a.cmp(eax, esi)?;
        check(a, false, 1)
    });
    assert_eq!(run("mfc42_delete_file", None, &[], exe), 3);
}

/// FindOneOf doesn't take the second byte of a double-byte character for
/// a character (fixtures/probe-mfc42-file-table).
#[test]
fn mfc42_find_one_of_skips_second_bytes() {
    let mut data = vec![0; 0x200];
    put(&mut data, 0, b"MFC42.DLL");
    // 81h 5Ch is one character of code page 932.
    put(&mut data, 0x10, b"\x81\\b\\");
    put(&mut data, 0x20, b"\\");
    let exe = program(
        &[
            (
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            ),
            ("MSVCRT.DLL", &["_setmbcp"]),
        ],
        &data,
        |a, l| {
            call(a, l.import("_setmbcp"), &[932])?;
            a.add(esp, 4)?;
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            let text = l.at(0x100);
            mfc42_call(a, l, 537, text, &[l.at(0x10)])?;
            mfc42_call(a, l, 2784, text, &[l.at(0x20)])?;
            a.push(eax)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_find_one_of", None, &[], exe), 3);
}

/// Each class accessor gives the exported descriptor, whose base is the
/// class that fixtures/probe-mfc42-classes and probe-mfc42-string-list
/// show.
#[test]
fn mfc42_exports_the_runtime_classes_of_controls_and_gdi_objects() {
    // The accessor, the descriptor and the base's descriptor.
    const CLASSES: [(u32, i32, i32); 22] = [
        (3571, 1792, 1843),
        (3573, 1794, 1843),
        (3574, 1795, 1949),
        (3577, 1797, 1847),
        (3582, 1802, 1949),
        (3584, 1804, 1936),
        (3597, 1816, 1949),
        (3610, 1829, 1949),
        (3619, 1838, 1843),
        (3626, 1843, 1871),
        (3639, 1847, 1949),
        (3640, 1848, 1949),
        (3692, 1900, 1843),
        (3693, 1901, 1843),
        (3702, 1910, 1871),
        (3706, 1914, 1843),
        (3708, 1916, 1949),
        (3711, 1919, 1949),
        (3719, 1927, 1949),
        (3721, 1929, 1949),
        (3742, 1949, 1829),
        (3738, 1946, 1829),
    ];
    // The last two rows' base isn't in the list: only their accessor and
    // descriptor are compared.
    let exe = mfc42_program(|a, l| {
        for (i, &(accessor, class, base)) in CLASSES.iter().enumerate() {
            let mut wrong = a.create_label();
            mfc42_call(a, l, accessor, 0, &[])?;
            a.mov(esi, eax)?;
            a.push(class)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))?;
            a.cmp(eax, esi)?;
            a.jne(wrong)?;
            if i < CLASSES.len() - 2 {
                a.push(base)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                a.push(eax)?;
                a.call(dword_ptr(esi + 16))?;
                a.pop(edx)?;
                a.cmp(eax, edx)?;
                a.jne(wrong)?;
            }
            a.inc(ebx)?;
            a.set_label(&mut wrong)?;
            a.nop()?;
        }
        Ok(())
    });
    assert_eq!(run("mfc42_classes", None, &[], exe), CLASSES.len() as u8);
}

/// CCmdTarget's constructor, and the maps that its methods return: only
/// the interface map has an entry, and each list has its end.
#[test]
fn mfc42_command_targets_answer_for_a_class_without_ole() {
    let exe = mfc42_program(|a, l| {
        let target = l.at(0x100);
        mfc42_call(a, l, 290, target, &[])?;
        a.cmp(dword_ptr(target + 4), 1)?;
        check(a, false, 0)?;
        // No IDispatch at 16 yet, and 1 in the field after it.
        a.cmp(dword_ptr(target + 16), 0)?;
        check(a, false, 1)?;
        a.cmp(dword_ptr(target + 20), 1)?;
        check(a, false, 2)?;
        // GetInterfaceMap, through the table: IDispatch at 16, then the
        // end.
        a.mov(edx, dword_ptr(target))?;
        a.mov(ecx, target as i32)?;
        a.call(dword_ptr(edx + 16 * 4))?;
        a.mov(edx, dword_ptr(eax + 4))?;
        a.cmp(dword_ptr(edx + 4), 16)?;
        check(a, false, 3)?;
        a.cmp(dword_ptr(edx + 8), 0)?;
        check(a, false, 4)?;
        a.cmp(dword_ptr(edx + 12), -1)?;
        check(a, false, 5)?;
        a.mov(edx, dword_ptr(edx))?;
        a.cmp(dword_ptr(edx), 0x20400)?;
        check(a, false, 6)?;
        // GetDispatchMap: only the end, whose seventh word is -1.
        mfc42_call(a, l, 3081, target, &[])?;
        a.mov(edx, dword_ptr(eax + 4))?;
        a.cmp(dword_ptr(edx + 24), -1)?;
        check(a, false, 7)
    });
    assert_eq!(run("mfc42_targets", None, &[], exe), 255);
}

/// The tables hold the exported functions, and the last release calls the
/// object's own destructor, or for a CWnd without a window its
/// PostNcDestroy, once.
#[test]
fn mfc42_last_release_calls_the_class_own_methods() {
    let exe = mfc42_program(|a, l| {
        let (target, window, table) = (l.at(0x100), l.at(0x200), l.at(0x300));
        let dialog = l.at(0x180);
        let mut start = a.create_label();
        a.call(start)?;
        // The destructor adds 10h times the flag, which is 1.
        a.mov(eax, dword_ptr(esp + 4))?;
        a.shl(eax, 4)?;
        a.add(ebx, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut start)?;
        a.pop(dword_ptr(table + 4))?;
        mfc42_call(a, l, 290, target, &[])?;
        mfc42_call(a, l, 567, window, &[])?;
        mfc42_call(a, l, 324, dialog, &[1, 0])?;
        // GetTypeLib, and CWnd's DestroyWindow, which CDialog has too, and
        // CheckAutoCenter (1776), which answers 1. MFC42 6.00 has one
        // function under 1776 and 4465.
        let slots = [
            (0, target, 11, 3830),
            (1, window, 24, 2446),
            (2, window, 45, 1776),
            (5, dialog, 24, 2446),
        ];
        for (bit, object, slot, ordinal) in slots {
            a.push(ordinal)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))?;
            a.mov(edx, dword_ptr(object))?;
            a.cmp(eax, dword_ptr(edx + slot * 4))?;
            check(a, false, bit)?;
        }
        // GetTypeLib fails, and takes both its arguments off.
        a.mov(esi, esp)?;
        mfc42_call(a, l, 3830, target, &[0x409, 0])?;
        a.sub(esi, esp)?;
        a.add(eax, esi)?;
        a.cmp(eax, 0x8002_9C4A_u32 as i32)?;
        check(a, false, 3)?;
        a.mov(dword_ptr(target), table as i32)?;
        mfc42_call(a, l, 4622, target, &[])?;
        // A stock CWnd's PostNcDestroy does nothing.
        a.mov(edx, dword_ptr(window))?;
        a.mov(ecx, window as i32)?;
        a.call(dword_ptr(edx + 6 * 4))?;
        a.mov(dword_ptr(window), table as i32)?;
        let mut after = a.create_label();
        a.call(after)?;
        // PostNcDestroy, the table's word 43.
        a.add(ebx, 0x40)?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(table + 43 * 4))?;
        mfc42_call(a, l, 4627, window, &[])
    });
    assert_eq!(run("mfc42_release", None, &[], exe), 0x7F);
}

/// CCmdTarget's fields are the same in each class that derives from it:
/// one reference, 1 at 20 and the module state at 28. The third word of a
/// dispatch map points at -1 (fixtures/probe-mfc42-classes).
#[test]
fn mfc42_constructors_set_the_command_targets_fields() {
    let exe = mfc42_program(|a, l| {
        let (target, window) = (l.at(0x100), l.at(0x180));
        let (dialog, app) = (l.at(0x200), l.at(0x300));
        mfc42_call(a, l, 290, target, &[])?;
        mfc42_call(a, l, 567, window, &[])?;
        mfc42_call(a, l, 324, dialog, &[1, 0])?;
        mfc42_call(a, l, 561, app, &[0])?;
        mfc42_call(a, l, 1168, 0, &[])?;
        for (bit, object) in [target, window, dialog, app].into_iter().enumerate() {
            a.mov(ecx, dword_ptr(object + 28))?;
            a.xor(ecx, eax)?;
            for field in [4, 20] {
                a.mov(edx, dword_ptr(object + field))?;
                a.xor(edx, 1)?;
                a.or(ecx, edx)?;
            }
            a.push(eax)?;
            a.test(ecx, ecx)?;
            check(a, false, bit as u32)?;
            a.pop(eax)?;
        }
        mfc42_call(a, l, 3081, target, &[])?;
        a.mov(edx, dword_ptr(eax + 8))?;
        a.cmp(dword_ptr(edx), -1)?;
        check(a, false, 4)
    });
    assert_eq!(run("mfc42_fields", None, &[], exe), 31);
}

/// The last release doesn't touch the object after its destructor, which
/// here gives the object's memory back: reading it again would fault.
#[test]
fn mfc42_last_release_leaves_a_destroyed_object_alone() {
    let exe = mfc42_program(|a, l| {
        let table = l.at(0x300);
        let mut start = a.create_label();
        a.call(start)?;
        // The destructor: VirtualFree(this, 0, MEM_RELEASE).
        a.push(0x8000)?;
        a.push(0)?;
        a.push(ecx)?;
        a.call(l.import("VirtualFree"))?;
        a.mov(ebx, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut start)?;
        a.pop(dword_ptr(table + 4))?;
        call(a, l.import("VirtualAlloc"), &[0, 0x1000, 0x3000, 4])?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(esi), table as i32)?;
        a.push(4622)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.mov(ecx, esi)?;
        a.call(eax)
    });
    assert_eq!(run("mfc42_last_release", None, &[], exe), 1);
}

/// As in fixtures/probe-mfc42-container, a null argument restores the
/// original default manager after the application supplied its own.
#[test]
fn mfc42_restores_the_default_control_manager_without_changing_cwnd() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0",
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))
            };
            resolve(a, 1168)?;
            a.call(eax)?;
            a.lea(esi, dword_ptr(eax + 4180))?;
            a.cmp(dword_ptr(esi), 0)?;
            check(a, false, 0)?;
            // The manager field must not alias the vtable of wndBottom.
            resolve(a, 6377)?;
            a.mov(edx, dword_ptr(eax))?;
            a.push(dword_ptr(edx + 21 * 4))?;
            a.push(edx)?;
            a.mov(ebp, esp)?;
            let enable = |a: &mut CodeAssembler, custom: bool| {
                resolve(a, 1134)?;
                if custom {
                    a.push(ebp)?;
                } else {
                    a.push(0)?;
                }
                a.call(eax)?;
                a.add(esp, 4)
            };
            enable(a, false)?;
            a.mov(edx, dword_ptr(esi))?;
            a.test(edx, edx)?;
            check(a, true, 1)?;
            a.push(edx)?;
            enable(a, false)?;
            a.mov(edx, dword_ptr(esp))?;
            a.cmp(dword_ptr(esi), edx)?;
            check(a, false, 2)?;
            enable(a, true)?;
            a.cmp(dword_ptr(esi), ebp)?;
            check(a, false, 3)?;
            enable(a, false)?;
            a.pop(edx)?;
            a.cmp(dword_ptr(esi), edx)?;
            check(a, false, 4)?;
            a.cmp(esp, ebp)?;
            check(a, false, 5)?;
            a.pop(edx)?;
            a.pop(ecx)?;
            a.cmp(dword_ptr(edx + 21 * 4), ecx)?;
            check(a, false, 6)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_container", None, &[], exe), 127);
}

/// A restored CWnd still points to the table at module offset 0x1000.
/// Recreate the old two populated slots and check that another CWnd
/// constructed in that process shares the table and dispatches through it.
#[test]
fn mfc42_restored_window_table_remains_shared_and_callable() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0",
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))
            };
            resolve(a, 1168)?;
            a.call(eax)?;
            a.lea(esi, dword_ptr(eax + 0x1000))?;
            resolve(a, 5290)?;
            a.mov(dword_ptr(esi + 38 * 4), eax)?;
            resolve(a, 6374)?;
            a.mov(dword_ptr(esi + 40 * 4), eax)?;

            a.sub(esp, 64)?;
            a.mov(ebp, esp)?;
            resolve(a, 567)?;
            a.mov(ecx, ebp)?;
            a.call(eax)?;
            a.mov(edx, dword_ptr(ebp))?;
            a.cmp(edx, esi)?;
            check(a, false, 0)?;

            // WindowProc on a window without a handle returns zero
            // and pops all three arguments.
            a.mov(ecx, ebp)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.call(dword_ptr(edx + 40 * 4))?;
            a.test(eax, eax)?;
            check(a, false, 1)?;
            a.cmp(esp, ebp)?;
            check(a, false, 2)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_old_table", None, &[], exe), 7);
}

/// Registration returns its receiver and chains the descriptors in
/// reverse order, keeping the previous descriptor intact.
#[test]
fn mfc42_class_initializers_prepend_runtime_classes_to_the_module() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0First\0Second\0",
        |a, l| {
            let mut failed = a.create_label();
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(edi, eax)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                a.test(eax, eax)?;
                a.jz(failed)
            };
            resolve(a, 1168)?;
            a.call(eax)?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(esi, eax)?;
            a.cmp(dword_ptr(esi + 32), 0)?;
            a.jne(failed)?;
            // An empty extension gets no class or factory list.
            resolve(a, 1182)?;
            for _ in 0..5 {
                a.push(0)?;
            }
            a.mov(ebp, esp)?;
            a.push(edi)?;
            a.push(ebp)?;
            a.call(eax)?;
            a.cmp(esp, ebp)?;
            a.jne(failed)?;
            a.cmp(eax, 1)?;
            a.jne(failed)?;
            for offset in [12, 16] {
                a.cmp(dword_ptr(ebp + offset), 0)?;
                a.jne(failed)?;
            }
            a.add(esp, 20)?;
            resolve(a, 266)?;
            a.mov(ebx, eax)?;
            for _ in 0..14 {
                a.push(0)?;
            }
            a.mov(ebp, esp)?;
            let records = [(0, 10, 48), (24, 16, 52)];
            for (record, name, _) in records {
                a.mov(dword_ptr(ebp + record), l.at(name) as i32)?;
                a.mov(dword_ptr(ebp + record + 4), 4)?;
                a.mov(dword_ptr(ebp + record + 8), 0xffff)?;
            }
            // Seed a real link so a missing write on the first insert
            // cannot pass merely because the record started zeroed.
            a.lea(eax, ptr(ebp + 24))?;
            a.mov(dword_ptr(ebp + 20), eax)?;
            for (record, _, receiver) in records {
                a.mov(dword_ptr(ebp + receiver), -1)?;
                a.lea(eax, ptr(ebp + record))?;
                a.push(eax)?;
                a.lea(ecx, ptr(ebp + receiver))?;
                a.call(ebx)?;
                a.lea(ecx, ptr(ebp + receiver))?;
                a.cmp(eax, ecx)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ecx), -1)?;
                a.jne(failed)?;
                a.cmp(esp, ebp)?;
                a.jne(failed)?;
                a.lea(eax, ptr(ebp + record))?;
                a.cmp(dword_ptr(esi + 32), eax)?;
                a.jne(failed)?;
                for (base, name, _) in records {
                    let fields = [l.at(name) as i32, 4, 0xffff, 0, 0];
                    for (index, value) in fields.into_iter().enumerate() {
                        a.cmp(dword_ptr(ebp + base + index as i32 * 4), value)?;
                        a.jne(failed)?;
                    }
                }
                a.cmp(dword_ptr(ebp + 20), 0)?;
                a.jne(failed)?;
            }
            a.cmp(dword_ptr(ebp + 44), ebp)?;
            a.jne(failed)?;
            // The extension takes both descriptors in order and keeps
            // them on a second call despite the now empty module list.
            resolve(a, 1182)?;
            a.mov(ebx, eax)?;
            for _ in 0..5 {
                a.push(0)?;
            }
            a.mov(ebp, esp)?;
            for _ in 0..2 {
                a.push(edi)?;
                a.push(ebp)?;
                a.call(ebx)?;
                a.cmp(esp, ebp)?;
                a.jne(failed)?;
                a.cmp(eax, 1)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp), 1)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp + 4), edi)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp + 8), edi)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp + 16), 0)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(esi + 32), 0)?;
                a.jne(failed)?;
                a.lea(eax, ptr(ebp + 44))?;
                a.cmp(dword_ptr(ebp + 12), eax)?;
                a.jne(failed)?;
                a.lea(ecx, ptr(ebp + 20))?;
                a.cmp(dword_ptr(eax + 20), ecx)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ecx + 20), 0)?;
                a.jne(failed)?;
            }
            a.push(37)?;
            a.call(l.import("ExitProcess"))?;
            a.set_label(&mut failed)?;
            a.push(1)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_registration", None, &[], exe), 37);
}

#[test]
fn mfc42_dynamic_libraries_prepend_and_keep_separate_resource_handles() {
    let mut dll = Builder::dll(0x1000_0000, "RES.DLL");
    dll.resource(10, 30101, 0x409, b"example");
    // A popup with no controls, menu, class or title.
    let mut dialog = [0u8; 24];
    dialog[..4].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    dialog[14] = 80;
    dialog[16] = 40;
    dll.resource(5, 30102, 0x409, &dialog);
    // String 48, the first of the sixteen in block 4.
    let mut strings = vec![3, 0];
    strings.extend("%d!".bytes().flat_map(|b| [b, 0]));
    strings.resize(strings.len() + 15 * 2, 0);
    dll.resource(6, 4, 0x409, &strings);
    let dll = dll.build();
    // The program has string 49, of the same sixteen
    // (fixtures/probe-mfc42-file-table).
    let mut strings = vec![0, 0, 1, 0, b'x', 0];
    strings.resize(strings.len() + 14 * 2, 0);
    let mut b = Builder::exe(BASE);
    b.resource(6, 4, 0x409, &strings);
    let exe = program_on(
        b,
        &[
            (
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            ),
            ("USER32.DLL", &["EndDialog"]),
        ],
        b"MFC42.DLL\0RES.DLL\0",
        |a, l| {
            let mut failed = a.create_label();
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(edi, eax)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                a.test(eax, eax)?;
                a.jz(failed)
            };
            resolve(a, 1168)?;
            a.call(eax)?;
            a.mov(esi, eax)?;
            a.mov(ebx, dword_ptr(esi + 4168))?;
            a.test(ebx, ebx)?;
            a.jz(failed)?;
            a.cmp(dword_ptr(esi + 4172), 60)?;
            a.jne(failed)?;
            a.cmp(dword_ptr(ebx + 32), edi)?;
            a.jne(failed)?;
            a.cmp(dword_ptr(ebx + 56), 1)?;
            a.jne(failed)?;
            a.cmp(dword_ptr(ebx + 60), 0)?;
            a.jne(failed)?;
            // CStringList comes before CObList among MFC's serial classes.
            resolve(a, 1935)?;
            a.cmp(dword_ptr(ebx + 40), eax)?;
            a.jne(failed)?;
            resolve(a, 1872)?;
            a.mov(ecx, dword_ptr(ebx + 40))?;
            a.cmp(dword_ptr(ecx + 20), eax)?;
            a.jne(failed)?;
            for system in [1, 0] {
                // Storage for the receiver and its extension record.
                a.sub(esp, 64)?;
                for _ in 0..5 {
                    a.push(0)?;
                }
                a.mov(ebp, esp)?;
                resolve(a, 1182)?;
                a.push(edi)?;
                a.push(ebp)?;
                a.call(eax)?;
                call(a, l.import("LoadLibraryA"), &[l.at(10)])?;
                a.test(eax, eax)?;
                a.jz(failed)?;
                a.mov(dword_ptr(ebp + 8), eax)?;
                if system == 0 {
                    resolve(a, 1870)?;
                    a.mov(dword_ptr(ebp + 12), eax)?;
                }
                resolve(a, 342)?;
                a.push(system)?;
                a.push(ebp)?;
                a.lea(ecx, ptr(ebp + 20))?;
                a.call(eax)?;
                a.cmp(esp, ebp)?;
                a.jne(failed)?;
                a.lea(ecx, ptr(ebp + 20))?;
                a.cmp(eax, ecx)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(esi + 4168), ecx)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ecx + 60), ebx)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ecx + 28), esi)?;
                a.jne(failed)?;
                for (offset, value) in [(4, 1), (20, 1), (44, 20), (52, 32), (56, system)] {
                    a.cmp(dword_ptr(ecx + offset), value)?;
                    a.jne(failed)?;
                }
                for (src, dst) in [(4, 32), (8, 36), (12, 40), (16, 48)] {
                    a.mov(eax, dword_ptr(ebp + src))?;
                    a.cmp(dword_ptr(ecx + dst), eax)?;
                    a.jne(failed)?;
                }
                a.mov(eax, dword_ptr(ecx))?;
                a.cmp(eax, dword_ptr(ebx))?;
                a.jne(failed)?;
                a.mov(ebx, ecx)?;
                a.call(dword_ptr(eax))?;
                a.push(eax)?;
                resolve(a, 1828)?;
                a.pop(edx)?;
                a.cmp(eax, edx)?;
                a.jne(failed)?;
                resolve(a, 1146)?;
                a.push(10)?;
                a.push(30101)?;
                a.call(eax)?;
                a.cmp(eax, dword_ptr(ebp + 8))?;
                a.jne(failed)?;
            }

            // CString::Format with an ID finds its text in RES.DLL,
            // which the program doesn't have.
            a.push(0)?;
            a.mov(ebx, esp)?;
            resolve(a, 540)?;
            a.mov(ecx, ebx)?;
            a.call(eax)?;
            resolve(a, 2817)?;
            a.push(7)?;
            a.push(48)?;
            a.push(ebx)?;
            a.call(eax)?;
            a.add(esp, 12)?;
            a.mov(eax, dword_ptr(ebx))?;
            a.cmp(dword_ptr(eax - 8), 2)?;
            a.jne(failed)?;
            // "7!"
            a.cmp(word_ptr(eax), 0x2137)?;
            a.jne(failed)?;

            // DoModal must find the template in RES.DLL, even though
            // the registered library's instance is a different DLL.
            resolve(a, 324)?;
            a.sub(esp, 320)?;
            a.mov(esi, esp)?;
            a.mov(ecx, esi)?;
            a.push(0)?;
            a.push(30102)?;
            a.call(eax)?;
            // Give the dialog a private copy of CDialog's 54 slots, with
            // an OnInitDialog that closes it. CALL leaves the override
            // address on top.
            a.mov(edx, dword_ptr(esi))?;
            for offset in (0..54 * 4).step_by(4) {
                a.mov(eax, dword_ptr(edx + offset))?;
                a.mov(dword_ptr(esi + 96 + offset), eax)?;
            }
            a.lea(eax, ptr(esi + 96))?;
            a.mov(dword_ptr(esi), eax)?;
            let mut ready = a.create_label();
            a.call(ready)?;
            a.push(73)?;
            a.push(dword_ptr(ecx + 32))?;
            a.call(l.import("EndDialog"))?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut ready)?;
            a.pop(dword_ptr(eax + 49 * 4))?;
            resolve(a, 2514)?;
            a.mov(ecx, esi)?;
            a.call(eax)?;
            a.cmp(eax, 73)?;
            a.jne(failed)?;
            // Of two calls of CDialog::EndDialog before the dialog's loop,
            // the first gives the result, as on Windows 98 SE
            // (fixtures/probe-mfc42-window-slots).
            resolve(a, 2645)?;
            a.mov(dword_ptr(esi + 312), eax)?;
            let mut ready = a.create_label();
            a.call(ready)?;
            a.push(esi)?;
            a.mov(esi, ecx)?;
            for result in [7, 9] {
                a.push(result)?;
                a.mov(ecx, esi)?;
                a.call(dword_ptr(esi + 312))?;
            }
            a.pop(esi)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut ready)?;
            a.pop(dword_ptr(esi + 96 + 49 * 4))?;
            resolve(a, 2514)?;
            a.mov(ecx, esi)?;
            a.call(eax)?;
            a.cmp(eax, 7)?;
            a.jne(failed)?;

            // Create destroys a dialog that its OnInitDialog ends, and
            // returns FALSE. One that stays has the flag 10h and -1 as its
            // result (fixtures/probe-mfc42-exchange).
            resolve(a, 2645)?;
            a.mov(dword_ptr(esi + 312), eax)?;
            for (ends, flags, result) in [(true, 0, 7), (false, 0x10, -1)] {
                let mut ready = a.create_label();
                a.call(ready)?;
                if ends {
                    a.push(7)?;
                    a.call(dword_ptr(ecx + 312))?;
                }
                a.mov(eax, 1)?;
                a.ret()?;
                a.set_label(&mut ready)?;
                a.mov(eax, dword_ptr(esi))?;
                a.pop(dword_ptr(eax + 49 * 4))?;
                resolve(a, 2086)?;
                a.push(0)?;
                a.push(30102)?;
                a.mov(ecx, esi)?;
                a.call(eax)?;
                a.cmp(eax, i32::from(!ends))?;
                a.jne(failed)?;
                a.cmp(dword_ptr(esi + 40), flags)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(esi + 48), result)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(esi + 32), 0)?;
                if ends {
                    a.jne(failed)?;
                } else {
                    a.je(failed)?;
                }
            }
            resolve(a, 641)?;
            a.mov(ecx, esi)?;
            a.call(eax)?;
            a.push(39)?;
            a.call(l.import("ExitProcess"))?;
            a.set_label(&mut failed)?;
            a.push(1)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_dynlink", None, &[("RES.DLL", &dll)], exe), 39);
}

/// CDialog::OnInitDialog adds the strings of the dialog's resource of type
/// 240 to its combo box and list box, before the program's part of
/// OnInitDialog goes on (fixtures/probe-mfc42-dialog-init).
#[test]
fn mfc42_on_init_dialog_fills_lists_from_the_dialogs_resource() {
    const CB_GETCOUNT: u32 = 0x146;
    const LB_GETCOUNT: u32 = 0x18B;
    const TABLE: i32 = 96;
    const METHODS: i32 = TABLE + 54 * 4;
    let words = |words: &[u16]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
    // A popup with a drop-down list, 10, and a list box, 11.
    let mut dialog = words(&[0, 0x8000, 0, 0, 2, 0, 0, 80, 60, 0, 0, 0]);
    for (style, id, class) in [(3, 10, 0x85), (0, 11, 0x83)] {
        dialog.extend(words(&[style, 0x4000, 0, 0, 0, 0, 40, 40, id]));
        dialog.extend(words(&[0xFFFF, class, 0, 0, 0]));
    }
    // The 16-bit CB_ADDSTRING, LB_ADDSTRING and a message that isn't sent.
    let mut data = Vec::new();
    for (id, message) in [(10, 0x403), (10, 0x143), (11, 0x401), (11, 0xC)] {
        data.extend(words(&[id, message, 3, 0]));
        data.extend(b"ab\0");
    }
    data.extend([0, 0]);
    let mut b = Builder::exe(BASE);
    b.resource(5, 101, 0x409, &dialog);
    b.resource(240, 101, 0x409, &data);
    let kernel32: &[&str] = &["LoadLibraryA", "GetProcAddress", "ExitProcess"];
    let user32: &[&str] = &["SendDlgItemMessageA", "EndDialog"];
    let imports = [("KERNEL32.DLL", kernel32), ("USER32.DLL", user32)];
    let exe = program_on(b, &imports, b"MFC42.DLL\0", |a, l| {
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        let resolve = |a: &mut CodeAssembler, ordinal: i32| {
            a.push(ordinal)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))
        };
        a.sub(esp, 400)?;
        a.mov(esi, esp)?;
        resolve(a, 324)?;
        a.mov(ecx, esi)?;
        a.push(0)?;
        a.push(101)?;
        a.call(eax)?;
        a.mov(edx, dword_ptr(esi))?;
        for offset in (0..54 * 4).step_by(4) {
            a.mov(eax, dword_ptr(edx + offset))?;
            a.mov(dword_ptr(esi + TABLE + offset), eax)?;
        }
        a.lea(eax, ptr(esi + TABLE))?;
        a.mov(dword_ptr(esi), eax)?;
        resolve(a, 4710)?;
        a.mov(dword_ptr(esi + METHODS), eax)?;
        // The result is what OnInitDialog returned, and the lists' counts.
        let mut ready = a.create_label();
        a.call(ready)?;
        a.push(esi)?;
        a.push(ebx)?;
        a.mov(esi, ecx)?;
        a.call(dword_ptr(esi + METHODS))?;
        a.mov(ebx, eax)?;
        for (id, message) in [(10, CB_GETCOUNT), (11, LB_GETCOUNT)] {
            a.push(0)?;
            a.push(0)?;
            a.push(message as i32)?;
            a.push(id)?;
            a.push(dword_ptr(esi + 32))?;
            a.call(l.import("SendDlgItemMessageA"))?;
            a.shl(ebx, 2)?;
            a.add(ebx, eax)?;
        }
        a.push(ebx)?;
        a.push(dword_ptr(esi + 32))?;
        a.call(l.import("EndDialog"))?;
        a.pop(ebx)?;
        a.pop(esi)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut ready)?;
        a.pop(dword_ptr(esi + TABLE + 49 * 4))?;
        resolve(a, 2514)?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        a.push(eax)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_dialog_init", None, &[], exe), 25);
}

/// CreateEx gives the object its window before the first message:
/// PreSubclassWindow runs with a handle. A window's end calls
/// PostNcDestroy, and a second window of another class brings its own
/// former procedure. See fixtures/probe-mfc42-window-slots.
#[test]
fn mfc42_creation_attaches_the_window_and_replaces_the_former_procedure() {
    const TABLE: i32 = 64;
    const ATTACHED: i32 = TABLE + 48 * 4;
    const ENDED: i32 = ATTACHED + 4;
    let exe = program(
        &[
            (
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            ),
            ("USER32.DLL", &["DestroyWindow"]),
        ],
        b"MFC42.DLL\0STATIC\0EDIT\0",
        |a, l| {
            let mut failed = a.create_label();
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(edi, eax)?;
            for _ in 0..=ENDED / 4 {
                a.push(0)?;
            }
            // The CWnd, its table and the two counters.
            a.mov(ebp, esp)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                a.test(eax, eax)?;
                a.jz(failed)
            };
            resolve(a, 567)?;
            a.mov(ecx, ebp)?;
            a.call(eax)?;
            a.mov(edx, dword_ptr(ebp))?;
            for offset in (0..48 * 4).step_by(4) {
                a.mov(eax, dword_ptr(edx + offset))?;
                a.mov(dword_ptr(ebp + TABLE + offset), eax)?;
            }
            a.lea(eax, ptr(ebp + TABLE))?;
            a.mov(dword_ptr(ebp), eax)?;
            // CALL leaves each override's address on top.
            for (slot, counter, attached) in [(22, ATTACHED, true), (43, ENDED, false)] {
                let mut after = a.create_label();
                let mut skip = a.create_label();
                a.call(after)?;
                a.cmp(dword_ptr(ecx + 32), 0)?;
                if attached {
                    a.je(skip)?;
                } else {
                    a.jne(skip)?;
                }
                a.inc(dword_ptr(ecx + counter))?;
                a.set_label(&mut skip)?;
                a.ret()?;
                a.set_label(&mut after)?;
                a.pop(dword_ptr(ebp + TABLE + slot * 4))?;
            }
            for (i, class) in [10, 17].into_iter().enumerate() {
                resolve(a, 2152)?;
                for _ in 0..3 {
                    a.push(0)?; // The parameter, the menu and the parent.
                }
                for size in [20, 20, 0, 0] {
                    a.push(size)?;
                }
                a.push(0x8000_0000u32 as i32)?; // WS_POPUP
                a.push(0)?;
                a.push(l.at(class) as i32)?;
                a.push(0)?;
                a.mov(ecx, ebp)?;
                a.call(eax)?;
                a.cmp(eax, 1)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp + ATTACHED), i as i32 + 1)?;
                a.jne(failed)?;
                if i == 0 {
                    a.mov(ebx, dword_ptr(ebp + 44))?;
                    a.test(ebx, ebx)?;
                    a.jz(failed)?;
                } else {
                    a.cmp(dword_ptr(ebp + 44), ebx)?;
                    a.je(failed)?;
                }
                a.push(dword_ptr(ebp + 32))?;
                a.call(l.import("DestroyWindow"))?;
                a.cmp(dword_ptr(ebp + ENDED), i as i32 + 1)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(ebp + 32), 0)?;
                a.jne(failed)?;
            }
            a.push(41)?;
            a.call(l.import("ExitProcess"))?;
            a.set_label(&mut failed)?;
            a.push(1)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_creation", None, &[], exe), 41);
}

/// ExitInstance returns the wParam of the application's m_msgCur, which the
/// program's own loop may have put there (fixtures/probe-mfc42-application).
/// Combat Flight Simulator does so, and ended with 1 after a mission.
#[test]
fn mfc42_exit_instance_returns_the_last_messages_wparam() {
    let kernel32: &[&str] = &["LoadLibraryA", "GetProcAddress", "ExitProcess"];
    let imports = [("KERNEL32.DLL", kernel32)];
    let exe = program(&imports, b"MFC42.DLL\0", |a, l| {
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        // The application object, with a wParam in m_msgCur.
        for _ in 0..64 {
            a.push(0)?;
        }
        a.mov(esi, esp)?;
        a.push(561)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.push(0)?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        a.mov(dword_ptr(esi + 60), 42)?;
        a.push(2725)?;
        a.push(edi)?;
        a.call(l.import("GetProcAddress"))?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        a.push(eax)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_exit_instance", None, &[], exe), 42);
}

/// After a modal dialog that a posted Cancel ended, ExitInstance returns
/// that message's wParam. A sent Cancel leaves the old one
/// (fixtures/probe-mfc42-dialog).
#[test]
fn mfc42_exit_instance_returns_a_modal_dialogs_last_wparam() {
    assert_eq!(exit_code_after_a_cancelled_dialog("PostMessageA"), 2);
    assert_eq!(exit_code_after_a_cancelled_dialog("SendMessageA"), 42);
}

/// What ExitInstance returns after a dialog whose OnInitDialog posts or sends
/// Cancel. m_msgCur.wParam was 42 before.
fn exit_code_after_a_cancelled_dialog(give: &'static str) -> u8 {
    const TABLE: i32 = 96;
    const BASE_INIT: i32 = TABLE + 54 * 4;
    const WM_COMMAND: i32 = 0x111;
    // An empty popup.
    let dialog: [u16; 12] = [0, 0x8000, 0, 0, 0, 0, 0, 80, 60, 0, 0, 0];
    let mut b = Builder::exe(BASE);
    b.resource(5, 101, 0x409, &dialog.map(u16::to_le_bytes).concat());
    let kernel32: &[&str] = &["LoadLibraryA", "GetProcAddress", "ExitProcess"];
    let user32: &[&str] = &[give];
    let imports = [("KERNEL32.DLL", kernel32), ("USER32.DLL", user32)];
    let exe = program_on(b, &imports, b"MFC42.DLL\0", |a, l| {
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        let resolve = |a: &mut CodeAssembler, ordinal: i32| {
            a.push(ordinal)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))
        };
        // The application, and below it the dialog with its own table.
        for _ in 0..64 {
            a.push(0)?;
        }
        a.mov(ebx, esp)?;
        resolve(a, 561)?;
        a.push(0)?;
        a.mov(ecx, ebx)?;
        a.call(eax)?;
        a.sub(esp, 400)?;
        a.mov(esi, esp)?;
        resolve(a, 324)?;
        a.mov(ecx, esi)?;
        a.push(0)?;
        a.push(101)?;
        a.call(eax)?;
        a.mov(edx, dword_ptr(esi))?;
        for offset in (0..54 * 4).step_by(4) {
            a.mov(eax, dword_ptr(edx + offset))?;
            a.mov(dword_ptr(esi + TABLE + offset), eax)?;
        }
        a.lea(eax, ptr(esi + TABLE))?;
        a.mov(dword_ptr(esi), eax)?;
        resolve(a, 4710)?;
        a.mov(dword_ptr(esi + BASE_INIT), eax)?;
        // OnInitDialog: gives Cancel, then goes on with the base's.
        let mut ready = a.create_label();
        a.call(ready)?;
        a.push(ecx)?;
        a.push(0)?;
        a.push(2)?;
        a.push(WM_COMMAND)?;
        a.push(dword_ptr(ecx + 32))?;
        a.call(l.import(give))?;
        a.pop(ecx)?;
        a.jmp(dword_ptr(ecx + BASE_INIT))?;
        a.set_label(&mut ready)?;
        a.pop(dword_ptr(esi + TABLE + 49 * 4))?;
        a.mov(dword_ptr(ebx + 60), 42)?;
        resolve(a, 2514)?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        resolve(a, 2725)?;
        a.mov(ecx, ebx)?;
        a.call(eax)?;
        a.push(eax)?;
        a.call(l.import("ExitProcess"))
    });
    run(&format!("mfc42_dialog_exit_{give}"), None, &[], exe)
}

/// Run gives IsIdleMessage each message that it pumped, and calls OnIdle
/// again, from 0, only after one for which it returns TRUE
/// (fixtures/probe-mfc42-application).
#[test]
fn mfc42_run_asks_which_messages_bring_idle_work() {
    const TABLE: i32 = 512;
    // The messages judged, the calls of OnIdle, and the sum of its counts.
    const JUDGED: i32 = 1000;
    const IDLE: i32 = JUDGED + 4;
    const COUNTS: i32 = JUDGED + 8;
    const WM_USER: u32 = 0x400;
    let kernel32: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "GetCurrentThreadId",
        "ExitProcess",
    ];
    let user32: &[&str] = &["PostThreadMessageA", "PostQuitMessage", "SetTimer"];
    let imports = [("KERNEL32.DLL", kernel32), ("USER32.DLL", user32)];
    let exe = program(&imports, b"MFC42.DLL\0", |a, l| {
        let post = |a: &mut CodeAssembler, message: u32| {
            a.push(0)?;
            a.push(0)?;
            a.push((WM_USER + message) as i32)?;
            a.call(l.import("GetCurrentThreadId"))?;
            a.push(eax)?;
            a.call(l.import("PostThreadMessageA"))
        };
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        let resolve = |a: &mut CodeAssembler, ordinal: i32| {
            a.push(ordinal)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))
        };
        for _ in 0..=COUNTS / 4 {
            a.push(0)?;
        }
        a.mov(esi, esp)?;
        a.xor(ebx, ebx)?;
        resolve(a, 561)?;
        a.push(0)?;
        a.mov(ecx, esi)?;
        a.call(eax)?;
        a.mov(edx, dword_ptr(esi))?;
        for offset in (0..41 * 4).step_by(4) {
            a.mov(eax, dword_ptr(edx + offset))?;
            a.mov(dword_ptr(esi + TABLE + offset), eax)?;
        }
        a.lea(eax, ptr(esi + TABLE))?;
        a.mov(dword_ptr(esi), eax)?;
        // Run ends at once in a program without a main window. The object
        // is never used.
        a.mov(dword_ptr(esi + 32), esi)?;
        // InitInstance. CALL leaves each override's address on top.
        let mut after = a.create_label();
        a.call(after)?;
        post(a, 0)?;
        post(a, 1)?;
        a.mov(eax, 1)?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(esi + TABLE + 22 * 4))?;
        // OnIdle: the first call asks for another. The second one sends
        // a message, after which nothing waits until a timer's. The third
        // one, after that, ends the loop.
        let mut after = a.create_label();
        let (mut again, mut third) = (a.create_label(), a.create_label());
        a.call(after)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.add(dword_ptr(ecx + COUNTS), eax)?;
        a.inc(dword_ptr(ecx + IDLE))?;
        a.cmp(dword_ptr(ecx + IDLE), 2)?;
        a.jb(again)?;
        a.ja(third)?;
        post(a, 2)?;
        call(a, l.import("SetTimer"), &[0, 0, 200, 0])?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut third)?;
        call(a, l.import("PostQuitMessage"), &[0])?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut again)?;
        a.mov(eax, 1)?;
        a.ret_1(4)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(esi + TABLE + 26 * 4))?;
        // IsIdleMessage: the third message brings no idle work.
        let mut after = a.create_label();
        a.call(after)?;
        a.inc(dword_ptr(ecx + JUDGED))?;
        a.mov(edx, dword_ptr(esp + 4))?;
        a.xor(eax, eax)?;
        a.cmp(dword_ptr(edx + 4), WM_USER as i32 + 2)?;
        a.setne(al)?;
        a.ret_1(4)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(esi + TABLE + 27 * 4))?;
        resolve(a, 1576)?;
        a.push(1)?;
        a.push(l.at(9) as i32)?;
        a.push(0)?;
        a.push(BASE as i32)?;
        a.call(eax)?;
        for (bit, (field, expected)) in [(JUDGED, 4), (IDLE, 3), (COUNTS, 1)]
            .into_iter()
            .enumerate()
        {
            a.cmp(dword_ptr(esi + field), expected)?;
            check(a, false, bit as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_idle", None, &[], exe), 7);
}

/// A check list box keeps each item's check beside the program's own data,
/// and a click on the check changes it unless the item is disabled
/// (fixtures/probe-mfc42-check-list).
#[test]
fn mfc42_check_list_box_keeps_checks_beside_the_items_data() {
    const LB_ADDSTRING: u32 = 0x180;
    const LB_GETITEMDATA: u32 = 0x199;
    const LB_SETITEMDATA: u32 = 0x19A;
    const WM_LBUTTONDOWN: u32 = 0x201;
    // LBS_OWNERDRAWFIXED and LBS_HASSTRINGS on a popup.
    const STYLE: u32 = 0x9000_0050;
    let mut data = b"MFC42.DLL\0LISTBOX\0Item\0".to_vec();
    data.resize(0x400, 0);
    let imports: [(&str, &[&str]); 2] = [
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        ),
        ("USER32.DLL", &["SendMessageA"]),
    ];
    let exe = program(&imports, &data, |a, l| {
        let (list, table) = (l.at(0x100), l.at(0x200));
        let resolve = |a: &mut CodeAssembler, ordinal: u32| {
            a.push(ordinal as i32)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))
        };
        let method = |a: &mut CodeAssembler, ordinal: u32, args: &[u32]| {
            resolve(a, ordinal)?;
            for &arg in args.iter().rev() {
                a.push(arg as i32)?;
            }
            a.mov(ecx, list as i32)?;
            a.call(eax)
        };
        let send = |a: &mut CodeAssembler, message: u32, wp: u32, lp: u32| {
            for arg in [lp, wp, message] {
                a.push(arg as i32)?;
            }
            a.push(dword_ptr(list + 32))?;
            a.call(l.import("SendMessageA"))
        };
        a.xor(ebx, ebx)?;
        call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
        a.mov(edi, eax)?;
        method(a, 567, &[])?;
        // The class's own table: CWnd's 48 words, then CListBox's and
        // CCheckListBox's.
        a.mov(edx, dword_ptr(list))?;
        for offset in (0..48 * 4).step_by(4) {
            a.mov(eax, dword_ptr(edx + offset))?;
            a.mov(dword_ptr(table + offset), eax)?;
        }
        for (slot, ordinal) in [(44, 4397), (48, 2576), (49, 4217), (54, 4644)] {
            resolve(a, ordinal)?;
            a.mov(dword_ptr(table + slot * 4), eax)?;
        }
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(eax, dword_ptr(l.at(0x3F0)))?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(table + 12 * 4))?;
        resolve(a, 4225)?;
        a.mov(dword_ptr(l.at(0x3F0)), eax)?;
        a.mov(dword_ptr(list), table as i32)?;
        method(a, 2152, &[0, l.at(10), 0, STYLE, 0, 0, 100, 100, 0, 0, 0])?;
        a.cmp(eax, 1)?;
        check(a, false, 0)?;
        send(a, LB_ADDSTRING, 0, l.at(18))?;
        send(a, LB_SETITEMDATA, 0, 1234)?;
        method(a, 5890, &[0, 1])?;
        send(a, LB_GETITEMDATA, 0, 0)?;
        a.cmp(eax, 1234)?;
        check(a, false, 1)?;
        method(a, 2937, &[0])?;
        a.cmp(eax, 1)?;
        check(a, false, 2)?;
        method(a, 4060, &[0])?;
        a.cmp(eax, 1)?;
        check(a, false, 3)?;
        // On the check, 13 pixels wide, and beside it.
        send(a, WM_LBUTTONDOWN, 1, 5 << 16 | 12)?;
        method(a, 2937, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 4)?;
        send(a, WM_LBUTTONDOWN, 1, 5 << 16 | 13)?;
        method(a, 2937, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        method(a, 2615, &[0, 0])?;
        method(a, 4060, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 6)?;
        send(a, WM_LBUTTONDOWN, 1, 5 << 16 | 5)?;
        method(a, 2937, &[0])?;
        a.test(eax, eax)?;
        check(a, false, 7)?;
        a.push(ebx)?;
        a.call(l.import("ExitProcess"))
    });
    assert_eq!(run("mfc42_check_list", None, &[], exe), 255);
}

/// CObArray initializes an empty collection over nonzero storage.
/// Runtime creation must give the same vtable as the constructor.
#[test]
fn mfc42_object_array_constructs_empty_and_shares_its_runtime_class() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0",
        |a, l| {
            let mut failed = a.create_label();
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(edi, eax)?;
            a.push(0)?; // Save the first backing address above the array.
            for _ in 0..5 {
                a.push(-1)?;
            }
            a.mov(ebp, esp)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                a.test(eax, eax)?;
                a.jz(failed)
            };
            resolve(a, 414)?;
            a.mov(ecx, ebp)?;
            a.call(eax)?;
            a.cmp(eax, ebp)?;
            a.jne(failed)?;
            for field in 1..=4 {
                a.cmp(dword_ptr(ebp + field * 4), 0)?;
                a.jne(failed)?;
            }
            a.mov(esi, dword_ptr(ebp))?;
            a.test(esi, esi)?;
            a.jz(failed)?;
            a.cmp(dword_ptr(esi), 0)?;
            a.je(failed)?;
            a.mov(ecx, ebp)?;
            a.call(dword_ptr(esi))?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.cmp(dword_ptr(eax + 4), 20)?;
            a.jne(failed)?;
            a.mov(ebx, eax)?;
            resolve(a, 1870)?;
            a.cmp(eax, ebx)?;
            a.jne(failed)?;
            for (class, expected) in [(1870, 1), (1871, 1), (1872, 0)] {
                resolve(a, class)?;
                a.push(eax)?;
                resolve(a, 4083)?;
                a.mov(ecx, ebp)?;
                a.call(eax)?;
                a.cmp(eax, expected)?;
                a.jne(failed)?;
            }
            a.cmp(dword_ptr(ebx + 12), 0)?;
            a.je(failed)?;
            a.cmp(dword_ptr(esi + 4), 0)?;
            a.je(failed)?;
            for direct in [true, false] {
                if direct {
                    a.call(dword_ptr(ebx + 12))?;
                } else {
                    resolve(a, 2233)?;
                    a.mov(ecx, ebx)?;
                    a.call(eax)?;
                }
                a.test(eax, eax)?;
                a.jz(failed)?;
                a.mov(ecx, eax)?;
                a.cmp(dword_ptr(ecx), esi)?;
                a.jne(failed)?;
                for field in 1..=4 {
                    a.cmp(dword_ptr(ecx + field * 4), 0)?;
                    a.jne(failed)?;
                }
                a.push(1)?;
                a.call(dword_ptr(esi + 4))?;
            }
            // A shrink followed by growth must clear the old second
            // pointer. Growth past capacity preserves the first one.
            resolve(a, 6141)?;
            a.mov(ebx, eax)?;
            for (size, grow, cap, step) in [
                (0, -1, 0, 0),
                (2, -1, 2, 0),
                (1, 7, 2, 7),
                (2, -1, 2, 7),
                (3, -1, 9, 7),
                (0, -1, 0, 7),
            ] {
                a.push(grow)?;
                a.push(size)?;
                a.mov(ecx, ebp)?;
                a.call(ebx)?;
                a.cmp(esp, ebp)?;
                a.jne(failed)?;
                for (offset, value) in [(8, size), (12, cap), (16, step)] {
                    a.cmp(dword_ptr(ebp + offset), value)?;
                    a.jne(failed)?;
                }
                a.mov(edx, dword_ptr(ebp + 4))?;
                a.test(edx, edx)?;
                if size == 0 {
                    a.jnz(failed)?;
                    continue;
                }
                a.jz(failed)?;
                if size == 2 && step == 0 {
                    a.mov(dword_ptr(ebp + 20), edx)?;
                    a.cmp(dword_ptr(edx), 0)?;
                    a.jne(failed)?;
                    a.mov(dword_ptr(edx), ebp)?;
                    a.mov(dword_ptr(edx + 4), ebp)?;
                } else {
                    a.cmp(dword_ptr(edx), ebp)?;
                    a.jne(failed)?;
                    if size == 2 {
                        a.cmp(edx, dword_ptr(ebp + 20))?;
                        a.jne(failed)?;
                    }
                    if size >= 2 {
                        a.cmp(dword_ptr(edx + 4), 0)?;
                        a.jne(failed)?;
                    }
                }
            }
            // The cleared array still has a growth step of seven.
            // Grow over a gap, extend with null, then replace in place.
            resolve(a, 5859)?;
            a.mov(ebx, eax)?;
            for (index, size, capacity) in [(3, 4, 4), (4, 5, 11), (0, 5, 11)] {
                if index == 4 {
                    a.push(0)?;
                } else {
                    a.push(ebp)?;
                }
                a.push(index)?;
                a.mov(ecx, ebp)?;
                a.call(ebx)?;
                a.cmp(esp, ebp)?;
                a.jne(failed)?;
                for (offset, value) in [(8, size), (12, capacity), (16, 7)] {
                    a.cmp(dword_ptr(ebp + offset), value)?;
                    a.jne(failed)?;
                }
                a.mov(edx, dword_ptr(ebp + 4))?;
                a.test(edx, edx)?;
                a.jz(failed)?;
                for i in 0..size {
                    if i == 3 || (index == 0 && i == 0) {
                        a.cmp(dword_ptr(edx + 4 * i), ebp)?;
                    } else {
                        a.cmp(dword_ptr(edx + 4 * i), 0)?;
                    }
                    a.jne(failed)?;
                }
            }
            resolve(a, 713)?;
            a.mov(ecx, ebp)?;
            a.call(eax)?;
            a.mov(ebx, dword_ptr(ebp))?;
            a.test(ebx, ebx)?;
            a.jz(failed)?;
            a.cmp(ebx, esi)?;
            a.je(failed)?;
            // Compare only final table identities, never call a dead object.
            a.sub(esp, 28)?;
            a.mov(ebp, esp)?;
            resolve(a, 415)?;
            a.mov(ecx, ebp)?;
            a.push(10)?;
            a.call(eax)?;
            resolve(a, 715)?;
            a.mov(ecx, ebp)?;
            a.call(eax)?;
            a.cmp(dword_ptr(ebp), ebx)?;
            a.jne(failed)?;
            a.push(37)?;
            a.call(l.import("ExitProcess"))?;
            a.set_label(&mut failed)?;
            a.push(1)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_array", None, &[], exe), 37);
}

/// The permanent mapping must take precedence over a temporary
/// wrapper without replacing the original window procedure.
#[test]
fn mfc42_attach_and_detach_preserve_the_window_and_temporary_wrapper() {
    let exe = program(
        &[
            (
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            ),
            ("USER32.DLL", &["GetDesktopWindow", "GetWindowLongA"]),
        ],
        b"MFC42.DLL\0",
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            a.call(l.import("GetDesktopWindow"))?;
            a.mov(esi, eax)?;
            a.sub(esp, 64)?;
            a.mov(ebp, esp)?;
            let method = |a: &mut CodeAssembler, ordinal: i32, handle: bool| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))?;
                if handle {
                    a.push(esi)?;
                }
                a.mov(ecx, ebp)?;
                a.call(eax)
            };
            let proc = |a: &mut CodeAssembler| {
                a.push(-4)?;
                a.push(esi)?;
                a.call(l.import("GetWindowLongA"))
            };
            method(a, 567, false)?;
            method(a, 2864, true)?;
            a.push(eax)?;
            proc(a)?;
            a.push(eax)?;
            method(a, 1651, true)?;
            a.cmp(eax, 1)?;
            check(a, false, 0)?;
            a.cmp(dword_ptr(ebp + 32), esi)?;
            check(a, false, 1)?;
            method(a, 2864, true)?;
            a.cmp(eax, ebp)?;
            check(a, false, 2)?;
            proc(a)?;
            a.pop(edx)?;
            a.cmp(eax, edx)?;
            check(a, false, 3)?;
            method(a, 2463, false)?;
            a.cmp(eax, esi)?;
            check(a, false, 4)?;
            a.cmp(dword_ptr(ebp + 32), 0)?;
            check(a, false, 5)?;
            method(a, 2864, true)?;
            a.pop(edx)?;
            a.cmp(eax, edx)?;
            check(a, false, 6)?;
            // Detach the temporary wrapper itself, then look it up.
            a.mov(ebp, edx)?;
            method(a, 2463, false)?;
            a.cmp(dword_ptr(ebp + 32), 0)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.push(eax)?;
            method(a, 2864, true)?;
            a.cmp(eax, ebp)?;
            a.sete(cl)?;
            a.pop(edx)?;
            a.and(dl, cl)?;
            a.cmp(dword_ptr(ebp + 32), esi)?;
            a.sete(cl)?;
            a.and(dl, cl)?;
            a.cmp(dl, 1)?;
            check(a, false, 7)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_attach", None, &[], exe), 255);
}

/// An installed runtime can have more exports than the fallback.
#[test]
fn mfc42_keeps_the_applications_own_runtime() {
    let mut dll = Builder::dll(0x1000_0000, "MFC42.DLL");
    let rva = dll.section(
        ".text",
        &[0xb8, 41, 0, 0, 0, 0xc3],
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    dll.export(None, 1168, rva);
    let bytes = dll.build();
    let configured = scratch("mfc42_folder", &[("MFC42.DLL", &bytes)]);
    for (name, path) in [
        ("mfc42_config", ""),
        ("mfc42_local", "MFC42.DLL"),
        ("mfc42_system", "WINDOWS/SYSTEM/MFC42.DLL"),
        ("mfc42_windows", "WINDOWS/MFC42.DLL"),
        ("mfc42_loaded", "LIB/MFC42.DLL"),
    ] {
        let exe = program(
            &[(
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            )],
            b"MFC42.DLL\0C:\\LIB\\MFC42.DLL\0",
            |a, l| {
                if path == "LIB/MFC42.DLL" {
                    call(a, l.import("LoadLibraryA"), &[l.at(10)])?;
                }
                call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
                a.push(1168i32)?;
                a.push(eax)?;
                a.call(l.import("GetProcAddress"))?;
                a.call(eax)?;
                a.push(eax)?;
                a.call(l.import("ExitProcess"))
            },
        );
        if path.is_empty() {
            let (cpu, _) = run_configured(name, None, None, &[], exe, |cpu| {
                cpu.bus.win32.guest_dlls = Some(configured.clone());
            });
            assert_eq!(cpu.errorlevel, 41);
        } else {
            assert_eq!(run(name, None, &[(path, &bytes)], exe), 41);
        }
    }
}

/// A deliberately replaced CRT must not share allocations with the
/// fallback's built-in CRT heap.
#[test]
fn mfc42_fallback_requires_the_builtin_crt() {
    let crt = Builder::dll(0x1000_0000, "MSVCRT.DLL").build();
    let folder = scratch("mfc42_crt", &[("MSVCRT.DLL", &crt)]);
    let exe = program(
        &[("KERNEL32.DLL", &["LoadLibraryA", "ExitProcess"])],
        b"MFC42.DLL\0",
        |a, l| {
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.test(eax, eax)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.push(eax)?;
            a.call(l.import("ExitProcess"))
        },
    );
    let (cpu, _) = run_configured("mfc42_replaced", None, None, &[], exe, |cpu| {
        cpu.bus.win32.guest_dlls = Some(folder);
        cpu.bus.win32.guest_replace = vec!["msvcrt".into()];
    });
    assert_eq!(cpu.errorlevel, 1);
}

// The ANSI runtime publishes the same name through the module and
// the application. See fixtures/probe-mfc42-name.
#[test]
fn mfc42_win_main_supplies_the_missing_application_name() {
    for (name, initial) in [(0, b'T'), (10, b'Q')] {
        let exe = program(
            &[(
                "KERNEL32.DLL",
                &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
            )],
            b"MFC42.DLL\0Q\0",
            |a, l| {
                call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
                a.mov(edi, eax)?;
                let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                    a.push(ordinal)?;
                    a.push(edi)?;
                    a.call(l.import("GetProcAddress"))
                };
                a.sub(esp, 1024)?;
                a.mov(esi, esp)?;
                a.xor(ebx, ebx)?;
                resolve(a, 561)?;
                a.push(if name == 0 { 0 } else { l.at(name) as i32 })?;
                a.mov(ecx, esi)?;
                a.call(eax)?;
                resolve(a, 1168)?;
                a.call(eax)?;
                a.mov(ebp, eax)?;
                a.cmp(dword_ptr(ebp + 16), 0)?;
                check(a, false, 0)?;

                // Supply a derived InitInstance returning FALSE. Copy
                // the base class's InitApplication and ExitInstance.
                a.mov(edx, dword_ptr(esi))?;
                for slot in [35i32, 28] {
                    a.mov(eax, dword_ptr(edx + 4 * slot))?;
                    a.mov(dword_ptr(esi + 512 + 4 * slot), eax)?;
                }
                let mut install = a.create_label();
                a.call(install)?;
                a.xor(eax, eax)?;
                a.ret()?;
                a.set_label(&mut install)?;
                a.lea(edx, ptr(esi + 512))?;
                a.pop(dword_ptr(edx + 4 * 22))?;
                a.mov(dword_ptr(esi), edx)?;
                resolve(a, 1576)?;
                a.push(1)?;
                a.push(l.at(11) as i32)?;
                a.push(0)?;
                a.push(BASE as i32)?;
                a.call(eax)?;
                a.mov(edx, dword_ptr(ebp + 16))?;
                a.cmp(edx, dword_ptr(esi + 124))?;
                check(a, false, 1)?;
                let mut end = a.create_label();
                a.test(edx, edx)?;
                a.jz(end)?;
                a.cmp(word_ptr(edx), i32::from(initial))?;
                check(a, false, 2)?;
                // The program's name, its help file and its profile
                // (fixtures/probe-mfc42-application).
                for (bit, field, text) in [(4, 140, *b"T\0"), (5, 144, *b"C:"), (6, 148, *b"T.")] {
                    a.mov(edx, dword_ptr(esi + field))?;
                    a.test(edx, edx)?;
                    a.jz(end)?;
                    a.cmp(word_ptr(edx), i32::from(u16::from_le_bytes(text)))?;
                    check(a, false, bit)?;
                }
                a.set_label(&mut end)?;
                resolve(a, 815)?;
                a.mov(ecx, esi)?;
                a.call(eax)?;
                a.cmp(dword_ptr(ebp + 16), 0)?;
                check(a, false, 3)?;
                a.push(ebx)?;
                a.call(l.import("ExitProcess"))
            },
        );
        assert_eq!(run("mfc42_name", None, &[], exe), 127, "name={name}");
    }
}

// A derived dialog imports the stock map as data. The entry for
// Cancel must already exist before any call to GetMessageMap.
#[test]
fn mfc42_exports_the_stock_dialog_map_before_construction() {
    let exe = program(
        &[(
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess"],
        )],
        b"MFC42.DLL\0",
        |a, l| {
            call(a, l.import("LoadLibraryA"), &[l.at(0)])?;
            a.mov(edi, eax)?;
            let resolve = |a: &mut CodeAssembler, ordinal: i32| {
                a.push(ordinal)?;
                a.push(edi)?;
                a.call(l.import("GetProcAddress"))
            };
            let mut done = a.create_label();
            a.xor(ebx, ebx)?;
            resolve(a, 4234)?;
            a.test(eax, eax)?;
            a.jz(done)?;
            a.mov(ebp, eax)?;
            a.mov(edx, dword_ptr(ebp + 4))?;
            a.cmp(dword_ptr(edx + 24), 0x111)?;
            check(a, false, 0)?;
            a.cmp(dword_ptr(edx + 32), 2)?;
            check(a, false, 1)?;
            a.cmp(dword_ptr(edx + 40), 12)?;
            check(a, false, 2)?;

            a.sub(esp, 256)?;
            a.mov(esi, esp)?;
            resolve(a, 324)?;
            a.push(0)?;
            a.push(105)?;
            a.mov(ecx, esi)?;
            a.call(eax)?;
            a.mov(edx, dword_ptr(esi))?;
            a.mov(ecx, esi)?;
            a.mov(eax, dword_ptr(edx + 12 * 4))?;
            a.call(eax)?;
            a.cmp(eax, ebp)?;
            check(a, false, 3)?;
            resolve(a, 641)?;
            a.mov(ecx, esi)?;
            a.call(eax)?;
            a.set_label(&mut done)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("mfc42_dialog_map", None, &[], exe), 15);
}

// Windows 98 SE keeps the first root alive through IDirect3DRM2.
// See fixtures/probe-d3drm-identity.
#[test]
fn d3drm_second_interface_can_reacquire_the_released_first() {
    let mut data = [0u8; 60];
    // IID_IDirect3DRM2, IID_IUnknown and an unsupported IID.
    data[..16].copy_from_slice(&[
        0xc8, 0xec, 0x16, 0x45, 0x20, 0x8f, 0xd0, 0x11, 0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3,
    ]);
    data[24] = 0xc0;
    data[31] = 0x46;
    data[32..36].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    let exe = program(
        &[
            ("D3DRM.DLL", &["Direct3DRMCreate"]),
            ("KERNEL32.DLL", &["ExitProcess"]),
        ],
        &data,
        |a, l| {
            let mut done = a.create_label();
            a.xor(ebx, ebx)?;
            call(a, l.import("Direct3DRMCreate"), &[l.at(48)])?;
            a.mov(esi, dword_ptr(l.at(48) as u64))?;
            a.push(l.at(52) as i32)?;
            a.push(l.at(0) as i32)?;
            a.push(esi)?;
            a.mov(edx, dword_ptr(esi))?;
            a.call(dword_ptr(edx))?;
            a.test(eax, eax)?;
            a.jnz(done)?;
            a.mov(edi, dword_ptr(l.at(52) as u64))?;
            a.cmp(esi, edi)?;
            check(a, true, 0)?;

            a.push(esi)?;
            a.mov(edx, dword_ptr(esi))?;
            a.call(dword_ptr(edx + 8))?;
            a.test(eax, eax)?;
            check(a, false, 1)?;
            for iid in [16, 32] {
                a.push(l.at(56) as i32)?;
                a.push(l.at(iid) as i32)?;
                a.push(edi)?;
                a.mov(edx, dword_ptr(edi))?;
                a.call(dword_ptr(edx))?;
                if iid == 16 {
                    a.cmp(dword_ptr(l.at(56) as u64), esi)?;
                    check(a, false, 2)?;
                    a.push(esi)?;
                    a.mov(edx, dword_ptr(esi))?;
                    a.call(dword_ptr(edx + 8))?;
                } else {
                    a.cmp(eax, 0x8004_0111u32 as i32)?;
                    check(a, false, 3)?;
                    a.cmp(dword_ptr(l.at(56) as u64), 0)?;
                    check(a, false, 4)?;
                }
            }
            a.push(edi)?;
            a.mov(edx, dword_ptr(edi))?;
            a.call(dword_ptr(edx + 8))?;
            a.test(eax, eax)?;
            check(a, false, 5)?;
            a.set_label(&mut done)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("d3drm_identity", None, &[], exe), 63);
}

// See fixtures/probe-d3drm-defaults. LEGO Island starts with 32
// shades. Windows also accepts zero for either default.
#[test]
fn d3drm_texture_defaults_accept_zero_and_island_shade_count() {
    let mut data = [0u8; 36];
    data[..16].copy_from_slice(&[
        0xc8, 0xec, 0x16, 0x45, 0x20, 0x8f, 0xd0, 0x11, 0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3,
    ]);
    data[24..34].copy_from_slice(b"D3DRM.DLL\0");
    let exe = program(
        &[
            ("D3DRM.DLL", &["Direct3DRMCreate"]),
            ("KERNEL32.DLL", &["GetModuleHandleA", "ExitProcess"]),
        ],
        &data,
        |a, l| {
            let mut done = a.create_label();
            a.xor(ebx, ebx)?;
            // Read the mapped PE32 BaseOfData. The defaults follow
            // three eight-byte slots for the seed and two owners.
            call(a, l.import("GetModuleHandleA"), &[l.at(24)])?;
            a.mov(edx, dword_ptr(eax + 0x3c))?;
            a.mov(ebp, dword_ptr(eax + edx + 24 + 24))?;
            a.add(ebp, eax)?;
            let verify = |a: &mut CodeAssembler, colors: i32, shades: i32| {
                a.cmp(dword_ptr(ebp + 24), colors ^ 8)?;
                a.jne(done)?;
                a.cmp(dword_ptr(ebp + 28), shades ^ 16)?;
                a.jne(done)
            };
            call(a, l.import("Direct3DRMCreate"), &[l.at(16)])?;
            a.mov(esi, dword_ptr(l.at(16) as u64))?;
            a.mov(edx, dword_ptr(esi))?;
            a.push(l.at(20) as i32)?;
            a.push(l.at(0) as i32)?; // IID_IDirect3DRM2
            a.push(esi)?;
            a.call(dword_ptr(edx))?;
            a.test(eax, eax)?;
            a.jnz(done)?;
            a.mov(edi, dword_ptr(l.at(20) as u64))?;
            verify(a, 8, 16)?;
            for (root, slot, value, colors, shades) in [
                (esi, 29, 32, 8, 32),
                (edi, 28, 0, 0, 32),
                (esi, 29, 0, 0, 0),
                (edi, 28, 512, 512, 0),
                (edi, 29, 33, 512, 33),
            ] {
                a.push(value)?;
                a.push(root)?;
                a.mov(edx, dword_ptr(root))?;
                a.call(dword_ptr(edx + slot * 4))?;
                a.test(eax, eax)?;
                a.jnz(done)?;
                verify(a, colors, shades)?;
            }
            for root in [edi, esi] {
                a.push(root)?;
                a.mov(edx, dword_ptr(root))?;
                a.call(dword_ptr(edx + 8))?;
            }
            call(a, l.import("Direct3DRMCreate"), &[l.at(16)])?;
            a.test(eax, eax)?;
            a.jnz(done)?;
            verify(a, 512, 33)?;
            a.mov(esi, dword_ptr(l.at(16) as u64))?;
            a.push(esi)?;
            a.mov(edx, dword_ptr(esi))?;
            a.call(dword_ptr(edx + 8))?;
            a.inc(ebx)?;
            a.set_label(&mut done)?;
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("d3drm_defaults", None, &[], exe), 1);
}

// Windows 98 SE, fixtures/probe-d3drm-frames. The parent owns a
// reference to the child, but the child does not own its parent.
#[test]
fn d3drm_surviving_child_becomes_its_own_scene() {
    let exe = program(
        &[
            ("D3DRM.DLL", &["Direct3DRMCreate"]),
            ("KERNEL32.DLL", &["ExitProcess"]),
        ],
        &[0u8; 16],
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import("Direct3DRMCreate"), &[l.at(0)])?;
            a.mov(esi, dword_ptr(l.at(0) as u64))?;
            for offset in [4, 8] {
                a.push(l.at(offset) as i32)?;
                if offset == 4 {
                    a.push(0)?;
                } else {
                    a.push(dword_ptr(l.at(4) as u64))?;
                }
                a.push(esi)?;
                a.mov(edx, dword_ptr(esi))?;
                a.call(dword_ptr(edx + 4 * 4))?;
            }
            a.mov(edi, dword_ptr(l.at(8) as u64))?;
            for (slot, expected, bit) in [(23, 4, 0), (26, 8, 2)] {
                a.push(l.at(12) as i32)?;
                a.push(edi)?;
                a.mov(edx, dword_ptr(edi))?;
                a.call(dword_ptr(edx + slot * 4))?;
                a.mov(esi, dword_ptr(l.at(12) as u64))?;
                a.cmp(esi, dword_ptr(l.at(expected) as u64))?;
                check(a, false, bit)?;
                // Release both the returned pointer and the original.
                for _ in 0..2 {
                    a.push(esi)?;
                    a.mov(edx, dword_ptr(esi))?;
                    a.call(dword_ptr(edx + 8))?;
                }
                a.test(eax, eax)?;
                check(a, false, bit + 1)?;
            }
            a.push(ebx)?;
            a.call(l.import("ExitProcess"))
        },
    );
    assert_eq!(run("d3drm_scene", None, &[], exe), 15);
}

/// End with exit code `step` unless EAX is `want`; `fail` sets EAX to EBX
/// and returns.
fn expect_eax(
    a: &mut CodeAssembler,
    fail: CodeLabel,
    step: u32,
    want: u32,
) -> Result<(), IcedError> {
    a.mov(ebx, step)?;
    a.cmp(eax, want as i32)?;
    a.jne(fail)
}

/// Call the function whose address is at `slot` in the data with `args`,
/// with ESI keeping ESP, and end with exit code `step` unless it returns
/// `want` and pops its arguments, as stdcall does.
fn call_at(
    a: &mut CodeAssembler,
    fail: CodeLabel,
    step: u32,
    slot: u32,
    args: &[u32],
    want: u32,
) -> Result<(), IcedError> {
    a.mov(esi, esp)?;
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.call(dword_ptr(slot as u64))?;
    a.mov(ebx, step + 100)?;
    a.cmp(esi, esp)?;
    a.jne(fail)?;
    expect_eax(a, fail, step, want)
}

/// Call method `index` of the object whose pointer is at `object` in the
/// data, as `call_at` calls a function.
fn call_method(
    a: &mut CodeAssembler,
    fail: CodeLabel,
    step: u32,
    (object, index): (u32, i32),
    args: &[u32],
    want: u32,
) -> Result<(), IcedError> {
    a.mov(esi, esp)?;
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.mov(eax, dword_ptr(object as u64))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * index))?;
    a.mov(ebx, step + 100)?;
    a.cmp(esi, esp)?;
    a.jne(fail)?;
    expect_eax(a, fail, step, want)
}

/// End with exit code `step` unless the number at `at` is `want`.
fn expect_value(
    a: &mut CodeAssembler,
    fail: CodeLabel,
    step: u32,
    at: u32,
    want: u32,
) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(at as u64))?;
    expect_eax(a, fail, step, want)
}

/// DPNHPAST.DLL, DirectPlay 8's NAT helper, does what the real one does
/// on Windows 98 SE with DirectX 9.0c on a machine whose network finds no
/// NAT server (fixtures/probe-dpnh-win98): COM makes its object through
/// the file as DirectX's setup left it registered, before any
/// DllRegisterServer; its functions pop their arguments;
/// DllRegisterServer and DllUnregisterServer write and delete its class
/// and ProgIDs, and the second DllUnregisterServer fails with E_FAIL;
/// DirectPlayNATHelpCreate and its class factory make its object for its
/// interfaces alone, and DllCanUnloadNow gives S_FALSE while one lives;
/// the object checks DPNHCAPS' size before whether it is initialized,
/// initializes once, gives caps with no server, still gives the time
/// until the next GetCaps after Close and Initialize, fails QueryAddress
/// with no addresses with E_POINTER and leaves the out pointer of a
/// QueryInterface it fails alone; DllGetClassObject gives no factory of
/// the other helper's class; COM makes no object after
/// DllUnregisterServer (REGDB_E_CLASSNOTREG is the emulator's choice,
/// which the probe didn't try: #4826); and DPNET's DirectPlay8Create and
/// DllGetClassObject make no NAT helper object or factory, as they did
/// before the helpers were there.
#[test]
fn the_nat_helper_does_what_the_real_one_does() {
    const E_NOINTERFACE: u32 = 0x8000_4002;
    const E_FAIL: u32 = 0x8000_4005;
    const E_POINTER: u32 = 0x8000_4003;
    const E_INVALIDARG: u32 = 0x8007_0057;
    const CLASS_E_CLASSNOTAVAILABLE: u32 = 0x8004_0111;
    const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
    const DPNHERR_ALREADYINITIALIZED: u32 = 0x8015_F010;
    const DPNHERR_NOTINITIALIZED: u32 = 0x8015_F070;
    const HKEY_CLASSES_ROOT: u32 = 0x8000_0000;
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    // The data: names, GUIDs, then the functions' addresses and outputs.
    const FUNCTIONS: u32 = 0x200;
    const NAMES: [&str; 5] = [
        "DirectPlayNATHelpCreate",
        "DllRegisterServer",
        "DllCanUnloadNow",
        "DllGetClassObject",
        "DllUnregisterServer",
    ];
    let [create, register, can_unload, get_class, unregister] =
        [0, 1, 2, 3, 4].map(|i| FUNCTIONS + 4 * i);
    const GUIDS: u32 = 0x100;
    let guid = |i: u32| GUIDS + 16 * i;
    let (null, iid_nat, iid_nat_2, iid_factory, clsid_past, clsid_upnp) =
        (guid(0), guid(1), guid(2), guid(3), guid(4), guid(5));
    const OBJECT: u32 = 0x240;
    const OTHER: u32 = 0x244;
    const FACTORY: u32 = 0x248;
    const KEY: u32 = 0x24C;
    const CAPS: u32 = 0x260;
    let mut data = vec![0; 0x400];
    put(&mut data, 0, b"DPNHPAST.DLL\0");
    put(&mut data, 0x20, b"DirectPlayNATHelperPAST\\CLSID\0");
    for (i, name) in NAMES.iter().enumerate() {
        put(&mut data, 0x40 + 0x20 * i, name.as_bytes());
    }
    let guids: [[u8; 16]; 6] = [
        [0; 16],
        guid_bytes(
            0x1549_40B6,
            0x2278,
            0x4A2F,
            [0x91, 1, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 3],
        ),
        guid_bytes(
            0x1549_40B7,
            0x2278,
            0x4A2F,
            [0x91, 1, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 3],
        ),
        guid_bytes(1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]),
        guid_bytes(
            0x963A_B779,
            0x16A1,
            0x477C,
            [0xA3, 0x6D, 0xCB, 0x5E, 0x71, 0x19, 0x38, 0xF7],
        ),
        guid_bytes(
            0xB9C2_E9C4,
            0x68C1,
            0x4D42,
            [0xA7, 0xA1, 0xE7, 0x6A, 0x26, 0x98, 0x2A, 0xD6],
        ),
    ];
    for (i, g) in guids.iter().enumerate() {
        put(&mut data, (GUIDS + 16 * i as u32) as usize, g);
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", KERNEL32),
        ("ADVAPI32.DLL", &["RegOpenKeyA", "RegCloseKey"]),
        ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]),
        ("DPNET.DLL", &["DirectPlay8Create", "DllGetClassObject"]),
    ];
    let probe = program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset);
        let mut fail = a.create_label();
        a.push(ebx)?;
        a.push(esi)?;
        a.mov(ebx, 1)?;
        call(a, l.import("LoadLibraryA"), &[at(0)])?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(edi, eax)?;
        for i in 0..5 {
            a.mov(ebx, 2 + i)?;
            a.push(at(0x40 + 0x20 * i) as i32)?;
            a.push(edi)?;
            a.call(l.import("GetProcAddress"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            a.mov(dword_ptr(at(FUNCTIONS + 4 * i) as u64), eax)?;
        }
        // Registered as DirectX's setup leaves it, before any
        // DllRegisterServer: COM makes the object through the file.
        call(a, l.import("CoInitialize"), &[0])?;
        let co_create = [at(clsid_past), 0, 1, at(iid_nat), at(OBJECT)];
        call(a, l.import("CoCreateInstance"), &co_create)?;
        expect_eax(a, fail, 7, 0)?;
        call_method(a, fail, 8, (at(OBJECT), 2), &[], 0)?;
        // Registration.
        call_at(a, fail, 10, at(register), &[], 0)?;
        let open = [HKEY_CLASSES_ROOT, at(0x20), at(KEY)];
        call(a, l.import("RegOpenKeyA"), &open)?;
        expect_eax(a, fail, 11, 0)?;
        a.push(dword_ptr(at(KEY) as u64))?;
        a.call(l.import("RegCloseKey"))?;
        call_at(a, fail, 12, at(unregister), &[], 0)?;
        call(a, l.import("RegOpenKeyA"), &open)?;
        expect_eax(a, fail, 13, ERROR_FILE_NOT_FOUND)?;
        call_at(a, fail, 14, at(unregister), &[], E_FAIL)?;
        // COM finds no registered class now. The code is the emulator's
        // choice: the probe didn't try this (#4826).
        call(a, l.import("CoCreateInstance"), &co_create)?;
        expect_eax(a, fail, 15, REGDB_E_CLASSNOTREG)?;
        call_at(a, fail, 16, at(register), &[], 0)?;
        call_at(a, fail, 17, at(register), &[], 0)?;
        call(a, l.import("CoCreateInstance"), &co_create)?;
        expect_eax(a, fail, 18, 0)?;
        call_method(a, fail, 19, (at(OBJECT), 2), &[], 0)?;
        call_at(a, fail, 20, at(can_unload), &[], 0)?;
        // DirectPlayNATHelpCreate.
        a.mov(dword_ptr(at(OBJECT) as u64), 1)?;
        call_at(
            a,
            fail,
            21,
            at(create),
            &[at(null), at(OBJECT)],
            E_NOINTERFACE,
        )?;
        expect_value(a, fail, 22, at(OBJECT), 0)?;
        call_at(a, fail, 23, at(create), &[at(iid_nat), at(OBJECT)], 0)?;
        // DllCanUnloadNow gives S_FALSE while an object lives.
        call_at(a, fail, 48, at(can_unload), &[], 1)?;
        // The object. GetCaps checks DPNHCAPS' size, 20, before whether
        // the object is initialized.
        let caps = [at(CAPS), 0];
        call_method(a, fail, 24, (at(OBJECT), 5), &caps, E_INVALIDARG)?;
        a.mov(dword_ptr(at(CAPS) as u64), 20)?;
        call_method(a, fail, 49, (at(OBJECT), 5), &caps, DPNHERR_NOTINITIALIZED)?;
        call_method(a, fail, 25, (at(OBJECT), 3), &[0], 0)?;
        call_method(
            a,
            fail,
            26,
            (at(OBJECT), 3),
            &[0],
            DPNHERR_ALREADYINITIALIZED,
        )?;
        call_method(a, fail, 27, (at(OBJECT), 5), &[at(CAPS), 1], 0)?;
        expect_value(a, fail, 28, at(CAPS + 4), 0)?;
        expect_value(a, fail, 29, at(CAPS + 12), 0xFFFF_FFFF)?;
        expect_value(a, fail, 30, at(CAPS + 16), 25_000)?;
        // QueryAddress with no addresses.
        let query = [0, 0, 0, 0, 0];
        call_method(a, fail, 31, (at(OBJECT), 9), &query, E_POINTER)?;
        a.mov(dword_ptr(at(OTHER) as u64), 1)?;
        let qi = [at(null), at(OTHER)];
        call_method(a, fail, 32, (at(OBJECT), 0), &qi, E_NOINTERFACE)?;
        expect_value(a, fail, 33, at(OTHER), 1)?;
        call_method(a, fail, 34, (at(OBJECT), 0), &[at(iid_nat_2), at(OTHER)], 0)?;
        call_method(a, fail, 35, (at(OBJECT), 2), &[], 1)?;
        call_method(a, fail, 36, (at(OBJECT), 4), &[0], 0)?;
        call_method(a, fail, 37, (at(OBJECT), 4), &[0], DPNHERR_NOTINITIALIZED)?;
        // After Close and Initialize, GetCaps with no flags still gives
        // the time until the next GetCaps, as the real object does.
        call_method(a, fail, 50, (at(OBJECT), 3), &[0], 0)?;
        a.mov(dword_ptr(at(CAPS + 16) as u64), 0xCCCC_CCCCu32 as i32)?;
        call_method(a, fail, 51, (at(OBJECT), 5), &[at(CAPS), 0], 0)?;
        expect_value(a, fail, 52, at(CAPS + 16), 25_000)?;
        call_method(a, fail, 53, (at(OBJECT), 4), &[0], 0)?;
        call_method(a, fail, 38, (at(OBJECT), 2), &[], 0)?;
        // DllGetClassObject and the class factory.
        let own = [at(clsid_past), at(iid_factory), at(FACTORY)];
        call_at(a, fail, 39, at(get_class), &own, 0)?;
        let make = [0, at(iid_nat_2), at(OBJECT)];
        call_method(a, fail, 40, (at(FACTORY), 3), &make, 0)?;
        call_method(a, fail, 41, (at(OBJECT), 2), &[], 0)?;
        call_method(a, fail, 42, (at(FACTORY), 2), &[], 0)?;
        let other = [at(clsid_upnp), at(iid_factory), at(FACTORY)];
        call_at(
            a,
            fail,
            43,
            at(get_class),
            &other,
            CLASS_E_CLASSNOTAVAILABLE,
        )?;
        expect_value(a, fail, 44, at(FACTORY), 0)?;
        // DPNET's own entry points make no NAT helper object and give no
        // factory of a helper's class, as before the helpers were there:
        // DirectPlay8Create fails with DPNERR_INVALIDPARAM (E_INVALIDARG)
        // for an IID of no class of DPNET's.
        let dp8 = [at(iid_nat), at(OBJECT), 0];
        call(a, l.import("DirectPlay8Create"), &dp8)?;
        expect_eax(a, fail, 45, E_INVALIDARG)?;
        call(a, l.import("DllGetClassObject"), &own)?;
        expect_eax(a, fail, 46, CLASS_E_CLASSNOTAVAILABLE)?;
        let no_out = [at(clsid_past), at(iid_factory), 0];
        call(a, l.import("DllGetClassObject"), &no_out)?;
        expect_eax(a, fail, 47, E_POINTER)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.pop(esi)?;
        a.pop(ebx)?;
        a.ret()
    });
    // Windows 98 SE, whose DirectX 9.0c has the NAT helpers.
    let version = Some(WindowsVersion::Win98Se);
    let (cpu, log) = run_machine_on("nat-helper", version, None, &[], probe);
    let exit = cpu.errorlevel;
    assert_eq!(exit, 0, "the step that failed: {exit}\n{}", log.join("\n"));
}

/// A GUID's bytes.
const fn guid_bytes(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> [u8; 16] {
    let a = d1.to_le_bytes();
    let b = d2.to_le_bytes();
    let c = d3.to_le_bytes();
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d4[0], d4[1], d4[2], d4[3], d4[4], d4[5],
        d4[6], d4[7],
    ]
}
