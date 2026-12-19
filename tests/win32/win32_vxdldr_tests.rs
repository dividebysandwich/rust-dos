//! VxDs that a program loads from their files with CreateFileA
//! ("\\.\NAME.VXD") and talks to with DeviceIoControl, as Magic: The
//! Gathering (MicroProse, 1997) loads MPStime.vxd. The VxD here is an LE
//! module made by the test, with two objects: its code with the DDB, and
//! its data, which the code reaches through fixups. Its control
//! procedure counts its system control messages in its data and answers
//! W32_DEVICEIOCONTROL's codes, one of which calls VMM's
//! Get_Cur_Thread_Handle and _GetThreadExecTime, and another runs an
//! INT 3 first, as Airline Tycoon's VXFLAT.VXD does. The programs are
//! PE files made with rust-dos-pe's builder, their code assembled with
//! iced; each ends with exit code 100 when every check passed, or with
//! the number of the check that failed.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const PASSED: u8 = 100;

const INVALID_HANDLE_VALUE: u32 = 0xFFFF_FFFF;
const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_NOT_SUPPORTED: u32 = 50;

/// The functions the programs import, in this order.
const IMPORTS: &[&str] = &[
    "CreateFileA",
    "CloseHandle",
    "DeviceIoControl",
    "GetLastError",
    "SetLastError",
    "ExitProcess",
];

/// The data's places: the names, two handles, the count DeviceIoControl
/// gives back, and the output buffer.
const FILE_NAME: u32 = 0x000;
const LOADED_NAME: u32 = 0x020;
const NOSUCH_NAME: u32 = 0x040;
const HANDLE: u32 = 0x060;
const HANDLE2: u32 = 0x064;
const RETURNED: u32 = 0x068;
const OUT: u32 = 0x070;
const SAVED: u32 = 0x090;
const DATA_SIZE: usize = 0x100;

/// The test VxD's W32_DEVICEIOCONTROL codes: 1 gives the counts of its
/// messages (opens, closes, initializations, exits), 2 the running
/// thread's level 0 handle and run time, 3 fails with error 1234h, 4
/// runs an INT 3 and then gives the code back, and 5 calls VMM's
/// Out_Debug_String (0001:00C2h) with a string in the VxD's data.
const CODE_COUNTS: u32 = 1;
const CODE_THREAD: u32 = 2;
const CODE_FAILS: u32 = 3;
const CODE_INT3: u32 = 4;
const CODE_DEBUG_STRING: u32 = 5;
const ERROR_OF_CODE_3: u32 = 0x1234;

struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> u32 {
        self.data + offset
    }

    fn import(&self, name: &str) -> AsmMemoryOperand {
        let i = IMPORTS.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

fn program(
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let list: Vec<Imp> = IMPORTS.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.dll", list.as_slice())]).concat();
    let data_rva = b.section(
        ".data",
        data,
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

fn call(a: &mut CodeAssembler, l: &Layout, name: &str, args: &[u32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.call(l.import(name))
}

fn unless_equal(a: &mut CodeAssembler, l: &Layout, exit: u8) -> Result<(), IcedError> {
    let mut ok = a.create_label();
    a.je(ok)?;
    call(a, l, "ExitProcess", &[exit as u32])?;
    a.set_label(&mut ok)
}

fn expect_eax(a: &mut CodeAssembler, l: &Layout, value: u32, exit: u8) -> Result<(), IcedError> {
    a.cmp(eax, value as i32)?;
    unless_equal(a, l, exit)
}

fn expect_error(a: &mut CodeAssembler, l: &Layout, code: u32, exit: u8) -> Result<(), IcedError> {
    call(a, l, "GetLastError", &[])?;
    expect_eax(a, l, code, exit)
}

fn expect_dword(
    a: &mut CodeAssembler,
    l: &Layout,
    offset: u32,
    value: u32,
    exit: u8,
) -> Result<(), IcedError> {
    a.cmp(dword_ptr(l.at(offset) as u64), value as i32)?;
    unless_equal(a, l, exit)
}

/// CreateFileA of the name at `name` with FILE_FLAG_DELETE_ON_CLOSE, as
/// Magic: The Gathering opens its VxD; the handle to `to`.
fn open(a: &mut CodeAssembler, l: &Layout, name: u32, to: u32) -> Result<(), IcedError> {
    let args = [l.at(name), 0, 0, 0, 0, FILE_FLAG_DELETE_ON_CLOSE, 0];
    call(a, l, "CreateFileA", &args)?;
    a.mov(dword_ptr(l.at(to) as u64), eax)
}

/// DeviceIoControl on the handle at `handle` with `code`, no input and
/// OUT (32 bytes) as the output, the count to RETURNED.
fn request(a: &mut CodeAssembler, l: &Layout, handle: u32, code: u32) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(RETURNED) as u64), 0)?;
    for arg in [0, l.at(RETURNED), 32, l.at(OUT), 0, 0, code] {
        a.push(arg as i32)?;
    }
    a.push(dword_ptr(l.at(handle) as u64))?;
    a.call(l.import("DeviceIoControl"))
}

fn close(a: &mut CodeAssembler, l: &Layout, handle: u32, exit: u8) -> Result<(), IcedError> {
    a.push(dword_ptr(l.at(handle) as u64))?;
    a.call(l.import("CloseHandle"))?;
    expect_eax(a, l, 1, exit)
}

fn data() -> Vec<u8> {
    let mut data = vec![0u8; DATA_SIZE];
    for (at, name) in [
        (FILE_NAME, &b"\\\\.\\TESTVXD.VXD\0"[..]),
        (LOADED_NAME, b"\\\\.\\TESTVXD\0"),
        (NOSUCH_NAME, b"\\\\.\\NOSUCH.VXD\0"),
    ] {
        data[at as usize..][..name.len()].copy_from_slice(name);
    }
    data
}

/// The VxD's data object: the counts of its messages, each a dword.
const COUNT_OPENS: u32 = 0x00;
const COUNT_CLOSES: u32 = 0x04;
const COUNT_INITS: u32 = 0x08;
const COUNT_EXITS: u32 = 0x0C;
/// The data object's size in memory, past the page the file has of it.
const DATA_OBJECT_SIZE: u32 = 0x400;
/// What stands for the data object's address in the assembled code: the
/// loader's fixups put the address there.
const DATA_MARK: u32 = 0x7EAD_0000;
/// Where the code object has its control procedure, after the DDB.
const CONTROL: u32 = 0x60;
const PAGE: usize = 0x200;

/// The test VxD's control procedure, assembled at `CONTROL` in its code
/// object, with `DATA_MARK` where the data object's address goes.
fn control_procedure() -> Vec<u8> {
    let mut a = CodeAssembler::new(32).unwrap();
    let mut init = a.create_label();
    let mut exit = a.create_label();
    let mut dioc = a.create_label();
    let mut open = a.create_label();
    let mut closed = a.create_label();
    let mut counts = a.create_label();
    let mut thread = a.create_label();
    let mut fails = a.create_label();
    let mut int3 = a.create_label();
    let mut debug_str = a.create_label();
    a.cmp(eax, 0x1B).unwrap();
    a.je(init).unwrap();
    a.cmp(eax, 0x1C).unwrap();
    a.je(exit).unwrap();
    a.cmp(eax, 0x23).unwrap();
    a.je(dioc).unwrap();
    a.clc().unwrap();
    a.ret().unwrap();

    a.set_label(&mut init).unwrap();
    a.mov(edx, DATA_MARK as i32).unwrap();
    a.inc(dword_ptr(edx + COUNT_INITS)).unwrap();
    a.clc().unwrap();
    a.ret().unwrap();

    a.set_label(&mut exit).unwrap();
    a.mov(edx, DATA_MARK as i32).unwrap();
    a.inc(dword_ptr(edx + COUNT_EXITS)).unwrap();
    a.clc().unwrap();
    a.ret().unwrap();

    // ECX the code, ESI the DIOCParams: the output at +18h, its size at
    // +1Ch and the count's place at +20h.
    a.set_label(&mut dioc).unwrap();
    a.mov(edx, DATA_MARK as i32).unwrap();
    a.cmp(ecx, 0).unwrap();
    a.je(open).unwrap();
    a.cmp(ecx, -1).unwrap();
    a.je(closed).unwrap();
    a.cmp(ecx, CODE_COUNTS as i32).unwrap();
    a.je(counts).unwrap();
    a.cmp(ecx, CODE_THREAD as i32).unwrap();
    a.je(thread).unwrap();
    a.cmp(ecx, CODE_FAILS as i32).unwrap();
    a.je(fails).unwrap();
    a.cmp(ecx, CODE_INT3 as i32).unwrap();
    a.je(int3).unwrap();
    a.cmp(ecx, CODE_DEBUG_STRING as i32).unwrap();
    a.je(debug_str).unwrap();
    a.mov(eax, ERROR_NOT_SUPPORTED as i32).unwrap();
    a.ret().unwrap();

    a.set_label(&mut open).unwrap();
    a.inc(dword_ptr(edx + COUNT_OPENS)).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();

    a.set_label(&mut closed).unwrap();
    a.inc(dword_ptr(edx + COUNT_CLOSES)).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();

    a.set_label(&mut counts).unwrap();
    a.mov(edi, dword_ptr(esi + 0x18)).unwrap();
    for i in 0..4 {
        a.mov(eax, dword_ptr(edx + 4 * i)).unwrap();
        a.mov(dword_ptr(edi + 4 * i), eax).unwrap();
    }
    a.mov(edi, dword_ptr(esi + 0x20)).unwrap();
    a.mov(dword_ptr(edi), 16).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();

    // VMMCall Get_Cur_Thread_Handle, then VMMCall _GetThreadExecTime
    // with the handle, as MPStime.vxd makes them.
    a.set_label(&mut thread).unwrap();
    a.db(&[0xCD, 0x20, 0x08, 0x01, 0x01, 0x00]).unwrap();
    a.push(edi).unwrap();
    a.db(&[0xCD, 0x20, 0x06, 0x01, 0x01, 0x00]).unwrap();
    a.add(esp, 4).unwrap();
    a.mov(ebx, dword_ptr(esi + 0x18)).unwrap();
    a.mov(dword_ptr(ebx), eax).unwrap();
    a.mov(dword_ptr(ebx + 4), edi).unwrap();
    a.mov(ebx, dword_ptr(esi + 0x20)).unwrap();
    a.mov(dword_ptr(ebx), 8).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();

    a.set_label(&mut fails).unwrap();
    a.mov(eax, ERROR_OF_CODE_3 as i32).unwrap();
    a.ret().unwrap();

    // An INT 3, as Airline Tycoon's VXFLAT.VXD starts its handler of
    // W32_DEVICEIOCONTROL with one, then ECX, the code, to the output
    // through ESI's DIOCParams.
    a.set_label(&mut int3).unwrap();
    a.int3().unwrap();
    a.mov(edi, dword_ptr(esi + 0x18)).unwrap();
    a.mov(dword_ptr(edi), ecx).unwrap();
    a.mov(edi, dword_ptr(esi + 0x20)).unwrap();
    a.mov(dword_ptr(edi), 4).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();

    // VMMCall Out_Debug_String (0001:00C2h): ESI points to a NUL-terminated
    // ASCII string in the VxD's data object (edx + 0x10).
    a.set_label(&mut debug_str).unwrap();
    a.push(esi).unwrap();
    a.lea(esi, dword_ptr(edx + 0x10)).unwrap();
    a.mov(dword_ptr(esi), 0x7473_6574u32 as i32).unwrap(); // "test"
    a.mov(byte_ptr(esi + 4), 0).unwrap();
    a.mov(eax, 0x1122_3344i32).unwrap();
    a.mov(ebx, 0x5566_7788i32).unwrap();
    a.db(&[0xCD, 0x20, 0xC2, 0x00, 0x01, 0x00]).unwrap();
    a.pop(esi).unwrap();
    a.mov(edi, dword_ptr(esi + 0x18)).unwrap();
    a.mov(dword_ptr(edi), eax).unwrap();
    a.mov(dword_ptr(edi + 4), ebx).unwrap();
    a.mov(edi, dword_ptr(esi + 0x20)).unwrap();
    a.mov(dword_ptr(edi), 8).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    a.assemble(CONTROL as u64).unwrap()
}

/// The test VxD: an LE module of the Windows 386 kind with a code object
/// (the DDB, then the control procedure) and a data object, each a page
/// of `PAGE` bytes in the file, the data object larger in memory. Its
/// fixups: the DDB's control procedure (a 32-bit offset into the code
/// object) and each `DATA_MARK` (32-bit offsets into the data object).
fn test_vxd() -> Vec<u8> {
    let control = control_procedure();
    let mut code = vec![0u8; PAGE];
    // The DDB: next, DDK 4.0, no id, version 1.0, flags, name, init
    // order, control procedure, ..., its size and the signatures.
    code[0x04..0x06].copy_from_slice(&0x0400u16.to_le_bytes());
    code[0x08] = 1;
    code[0x0C..0x14].copy_from_slice(b"TESTVXD ");
    code[0x14..0x18].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    code[0x40..0x44].copy_from_slice(&0x50u32.to_le_bytes());
    code[0x44..0x50].copy_from_slice(b"1vsR2vsR3vsR");
    code[CONTROL as usize..][..control.len()].copy_from_slice(&control);
    let mut fixups: Vec<u8> = Vec::new();
    // DDB_Control_Proc: object 1 at CONTROL.
    fixups.extend_from_slice(&[0x07, 0x00, 0x18, 0x00, 0x01]);
    fixups.extend_from_slice(&(CONTROL as u16).to_le_bytes());
    let mark = DATA_MARK.to_le_bytes();
    let marks: Vec<usize> = (0..control.len() - 3)
        .filter(|&i| control[i..i + 4] == mark)
        .collect();
    assert_eq!(marks.len(), 3, "the data object's address in three places");
    // Those as one record with a list of places, with a 32-bit offset.
    fixups.extend_from_slice(&[0x27, 0x10, marks.len() as u8, 0x02]);
    fixups.extend_from_slice(&0u32.to_le_bytes());
    for m in &marks {
        fixups.extend_from_slice(&((CONTROL as usize + m) as u16).to_le_bytes());
    }
    let data = [0u8; 16];

    let le = 0x80usize;
    let header = 0xC4usize;
    let objects = le + header;
    let page_map = objects + 2 * 24;
    let entries = page_map + 2 * 4;
    let entry_table = [0x01u8, 0x03, 0x01, 0x00, 0x03, 0, 0, 0, 0, 0x00];
    let fixup_pages = entries + entry_table.len();
    let fixup_records = fixup_pages + 3 * 4;
    let data_pages = (fixup_records + fixups.len()).next_multiple_of(PAGE);
    let mut file = vec![0u8; data_pages + PAGE + data.len()];
    file[0..2].copy_from_slice(b"MZ");
    file[0x3C..0x40].copy_from_slice(&(le as u32).to_le_bytes());
    let mut put = |at: usize, value: u32| {
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    put(le + 0x14, 2);
    put(le + 0x28, PAGE as u32);
    put(le + 0x2C, data.len() as u32);
    put(le + 0x40, (objects - le) as u32);
    put(le + 0x44, 2);
    put(le + 0x48, (page_map - le) as u32);
    put(le + 0x5C, (entries - le) as u32);
    put(le + 0x68, (fixup_pages - le) as u32);
    put(le + 0x6C, (fixup_records - le) as u32);
    put(le + 0x80, data_pages as u32);
    // Objects: size, base, flags, first page, pages.
    for (i, (size, flags)) in [(PAGE as u32, 0x2045u32), (DATA_OBJECT_SIZE, 0x2043)]
        .into_iter()
        .enumerate()
    {
        let at = objects + 24 * i;
        put(at, size);
        put(at + 8, flags);
        put(at + 12, i as u32 + 1);
        put(at + 16, 1);
    }
    put(fixup_pages, 0);
    put(fixup_pages + 4, fixups.len() as u32);
    put(fixup_pages + 8, fixups.len() as u32);
    // Pages 1 and 2 of the file: each entry the page's number in three
    // bytes, the high one first, then its type (0, a page of the file).
    file[page_map..page_map + 8].copy_from_slice(&[0, 0, 1, 0, 0, 0, 2, 0]);
    file[le..le + 2].copy_from_slice(b"LE");
    file[le + 0x08..le + 0x0A].copy_from_slice(&2u16.to_le_bytes());
    file[le + 0x0A..le + 0x0C].copy_from_slice(&4u16.to_le_bytes());
    file[le + 0x10..le + 0x14].copy_from_slice(&0x38000u32.to_le_bytes());
    file[entries..entries + entry_table.len()].copy_from_slice(&entry_table);
    file[fixup_records..fixup_records + fixups.len()].copy_from_slice(&fixups);
    file[data_pages..data_pages + PAGE].copy_from_slice(&code);
    file[data_pages + PAGE..].copy_from_slice(&data);
    file
}

/// Run T.EXE, with TESTVXD.VXD beside it, in a folder of its own as C:,
/// to its end: its exit code and what it printed.
fn run(test: &str, exe: Vec<u8>) -> (u8, String) {
    let base = PathBuf::from("target/test_win32").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), exe).unwrap();
    fs::write(base.join("TESTVXD.VXD"), test_vxd()).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut ended = false;
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            ended = true;
            break;
        }
    }
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    let text = String::from_utf8_lossy(&text).into_owned();
    assert!(ended, "the program didn't end: {text:?}");
    (cpu.errorlevel, text)
}

/// The VxD loads from its file at the open, gets Sys_Dynamic_Device_Init
/// once and DIOC_OPEN for each open (the second by its DDB's name, the
/// VxD being loaded), answers the program's requests with its counts and
/// its failure's error, gets DIOC_CLOSEHANDLE for each close, and goes
/// with its last handle: its name opens nothing then. A VxD file that
/// isn't there doesn't open.
#[test]
fn a_vxd_loads_from_its_file_and_answers_device_io_control() {
    let exe = program(&data(), |a, l| {
        open(a, l, NOSUCH_NAME, HANDLE)?;
        expect_eax(a, l, INVALID_HANDLE_VALUE, 1)?;
        expect_error(a, l, ERROR_FILE_NOT_FOUND, 2)?;
        // Before the load, its name opens nothing.
        open(a, l, LOADED_NAME, HANDLE)?;
        expect_eax(a, l, INVALID_HANDLE_VALUE, 3)?;
        expect_error(a, l, ERROR_FILE_NOT_FOUND, 4)?;

        open(a, l, FILE_NAME, HANDLE)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut opened = a.create_label();
        a.jne(opened)?;
        call(a, l, "ExitProcess", &[5])?;
        a.set_label(&mut opened)?;
        request(a, l, HANDLE, CODE_COUNTS)?;
        expect_eax(a, l, 1, 6)?;
        expect_dword(a, l, RETURNED, 16, 7)?;
        // One open, no close, one initialization, no exit.
        for (i, n) in [1u32, 0, 1, 0].into_iter().enumerate() {
            expect_dword(a, l, OUT + 4 * i as u32, n, 8 + i as u8)?;
        }

        // The second open, by the DDB's name.
        open(a, l, LOADED_NAME, HANDLE2)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut again = a.create_label();
        a.jne(again)?;
        call(a, l, "ExitProcess", &[12])?;
        a.set_label(&mut again)?;
        request(a, l, HANDLE2, CODE_COUNTS)?;
        expect_eax(a, l, 1, 13)?;
        for (i, n) in [2u32, 0, 1, 0].into_iter().enumerate() {
            expect_dword(a, l, OUT + 4 * i as u32, n, 14 + i as u8)?;
        }

        // The VxD's error is the call's.
        call(a, l, "SetLastError", &[0])?;
        request(a, l, HANDLE, CODE_FAILS)?;
        expect_eax(a, l, 0, 18)?;
        expect_error(a, l, ERROR_OF_CODE_3, 19)?;
        // Without a place for the count, as Magic: The Gathering asks:
        // the VxD writes it somewhere of the system's, and the call works.
        for arg in [0, 0, 32, l.at(OUT), 0, 0, CODE_COUNTS] {
            a.push(arg as i32)?;
        }
        a.push(dword_ptr(l.at(HANDLE) as u64))?;
        a.call(l.import("DeviceIoControl"))?;
        expect_eax(a, l, 1, 35)?;
        expect_dword(a, l, OUT, 2, 36)?;

        close(a, l, HANDLE2, 20)?;
        request(a, l, HANDLE, CODE_COUNTS)?;
        expect_eax(a, l, 1, 21)?;
        for (i, n) in [2u32, 1, 1, 0].into_iter().enumerate() {
            expect_dword(a, l, OUT + 4 * i as u32, n, 22 + i as u8)?;
        }
        // The last handle unloads it.
        close(a, l, HANDLE, 26)?;
        open(a, l, LOADED_NAME, HANDLE)?;
        expect_eax(a, l, INVALID_HANDLE_VALUE, 27)?;
        expect_error(a, l, ERROR_FILE_NOT_FOUND, 28)?;

        // Loaded again, it starts over.
        open(a, l, FILE_NAME, HANDLE)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut reloaded = a.create_label();
        a.jne(reloaded)?;
        call(a, l, "ExitProcess", &[29])?;
        a.set_label(&mut reloaded)?;
        request(a, l, HANDLE, CODE_COUNTS)?;
        for (i, n) in [1u32, 0, 1, 0].into_iter().enumerate() {
            expect_dword(a, l, OUT + 4 * i as u32, n, 30 + i as u8)?;
        }
        close(a, l, HANDLE, 34)?;
        call(a, l, "ExitProcess", &[PASSED as u32])
    });
    let (code, text) = run("vxdldr_load", exe);
    assert_eq!(code, PASSED, "{text}");
}

/// The VxD's code calls VMM's Get_Cur_Thread_Handle and
/// _GetThreadExecTime as MPStime.vxd does: the thread's handle is the
/// same at each call and not 0, and its run time in milliseconds grows
/// over a loop of some millions of instructions, by less than the
/// whole run could have taken.
#[test]
fn a_vxd_gets_the_thread_s_handle_and_run_time_from_vmm() {
    let exe = program(&data(), |a, l| {
        open(a, l, FILE_NAME, HANDLE)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut opened = a.create_label();
        a.jne(opened)?;
        call(a, l, "ExitProcess", &[1])?;
        a.set_label(&mut opened)?;
        request(a, l, HANDLE, CODE_THREAD)?;
        expect_eax(a, l, 1, 2)?;
        expect_dword(a, l, RETURNED, 8, 3)?;
        a.mov(eax, dword_ptr(l.at(OUT) as u64))?;
        a.mov(dword_ptr(l.at(SAVED) as u64), eax)?;
        a.mov(eax, dword_ptr(l.at(OUT + 4) as u64))?;
        a.mov(dword_ptr(l.at(SAVED + 4) as u64), eax)?;
        expect_eax_not_zero(a, l, 4)?;
        // Some 30 million instructions.
        a.mov(ecx, 10_000_000)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.dec(ecx)?;
        a.jnz(spin)?;
        request(a, l, HANDLE, CODE_THREAD)?;
        expect_eax(a, l, 1, 5)?;
        a.mov(eax, dword_ptr(l.at(OUT + 4) as u64))?;
        a.cmp(eax, dword_ptr(l.at(SAVED + 4) as u64))?;
        unless_equal(a, l, 6)?;
        // It ran for more time, but less than a minute.
        a.mov(eax, dword_ptr(l.at(OUT) as u64))?;
        a.sub(eax, dword_ptr(l.at(SAVED) as u64))?;
        a.cmp(eax, 0)?;
        let mut grew = a.create_label();
        a.jg(grew)?;
        call(a, l, "ExitProcess", &[7])?;
        a.set_label(&mut grew)?;
        a.cmp(eax, 60_000)?;
        let mut short = a.create_label();
        a.jb(short)?;
        call(a, l, "ExitProcess", &[8])?;
        a.set_label(&mut short)?;
        close(a, l, HANDLE, 9)?;
        call(a, l, "ExitProcess", &[PASSED as u32])
    });
    let (code, text) = run("vxdldr_thread", exe);
    assert_eq!(code, PASSED, "{text}");
}

/// An INT 3 in the VxD's handler of W32_DEVICEIOCONTROL, as Airline
/// Tycoon's VXFLAT.VXD starts its handler with one, goes on with the
/// next instruction. On Windows 98 SE with no debugger loaded, an INT 3
/// in level 0 code entered through an IDT gate goes on with the
/// registers as they were (fixtures/probe-ring0-int3), and a VxD's INT
/// 3 raises the same vector. The handler then has the code in ECX and
/// the DIOCParams in ESI, writes the code to the output, and the call
/// works. Ending the program at the INT gives FFh.
#[test]
fn an_int_3_in_a_vxd_s_control_procedure_goes_on() {
    let exe = program(&data(), |a, l| {
        open(a, l, FILE_NAME, HANDLE)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut opened = a.create_label();
        a.jne(opened)?;
        call(a, l, "ExitProcess", &[1])?;
        a.set_label(&mut opened)?;
        request(a, l, HANDLE, CODE_INT3)?;
        expect_eax(a, l, 1, 2)?;
        expect_dword(a, l, RETURNED, 4, 3)?;
        expect_dword(a, l, OUT, CODE_INT3, 4)?;
        close(a, l, HANDLE, 5)?;
        call(a, l, "ExitProcess", &[PASSED as u32])
    });
    let (code, text) = run("vxdldr_int3", exe);
    assert_eq!(code, PASSED, "{text}");
}

/// VMMCall Out_Debug_String (0001:00C2h) from a VxD's control procedure
/// returns without ending the program and preserves registers, as
/// GameOS.vxd (MechCommander 2) calls it during load.
#[test]
fn a_vxd_can_call_vmm_out_debug_string() {
    let exe = program(&data(), |a, l| {
        open(a, l, FILE_NAME, HANDLE)?;
        a.cmp(eax, INVALID_HANDLE_VALUE as i32)?;
        let mut opened = a.create_label();
        a.jne(opened)?;
        call(a, l, "ExitProcess", &[1])?;
        a.set_label(&mut opened)?;
        request(a, l, HANDLE, CODE_DEBUG_STRING)?;
        expect_eax(a, l, 1, 2)?;
        expect_dword(a, l, RETURNED, 8, 3)?;
        expect_dword(a, l, OUT, 0x1122_3344, 4)?;
        expect_dword(a, l, OUT + 4, 0x5566_7788, 5)?;
        close(a, l, HANDLE, 6)?;
        call(a, l, "ExitProcess", &[PASSED as u32])
    });
    let (code, text) = run("vxdldr_out_debug_string", exe);
    assert_eq!(code, PASSED, "{text}");
}

fn expect_eax_not_zero(a: &mut CodeAssembler, l: &Layout, exit: u8) -> Result<(), IcedError> {
    a.test(eax, eax)?;
    let mut ok = a.create_label();
    a.jne(ok)?;
    call(a, l, "ExitProcess", &[exit as u32])?;
    a.set_label(&mut ok)
}
