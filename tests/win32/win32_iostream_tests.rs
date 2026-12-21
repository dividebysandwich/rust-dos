//! Visual C++ 2's iostream classes, which the built-in MSVCRT20.DLL
//! forwards to the built-in MSVCRT.DLL (src/win32/msvcrt/iostream.rs):
//! programs made here with rust-dos-pe's builder build the streams in
//! their own memory, as DUKDLL95.DLL, Magic: The Gathering -
//! BattleMage's Duck video codec DLL, does, and print what they read
//! back with printf.

use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// What the programs import from MSVCRT20.DLL.
const IMPORTS: &[&str] = &[
    "printf",
    "strlen",
    "fopen",
    "fclose",
    "??2@YAPAXI@Z",
    "??0ios@@IAE@XZ",
    "??1ios@@UAE@XZ",
    "?hex@@YAAAVios@@AAV1@@Z",
    "?dec@@YAAAVios@@AAV1@@Z",
    "?endl@@YAAAVostream@@AAV1@@Z",
    "?ends@@YAAAVostream@@AAV1@@Z",
    "??6ostream@@QAEAAV0@PBD@Z",
    "??6ostream@@QAEAAV0@H@Z",
    "??6ostream@@QAEAAV0@I@Z",
    "??6ostream@@QAEAAV0@G@Z",
    "??6ostream@@QAEAAV0@E@Z",
    "??6ostream@@QAEAAV0@PBX@Z",
    "??6ostream@@QAEAAV0@PAVstreambuf@@@Z",
    "??0ostrstream@@QAE@PADHH@Z",
    "??0ostrstream@@QAE@XZ",
    "??1ostrstream@@UAE@XZ",
    "?str@strstreambuf@@QAEPADXZ",
    "?freeze@strstreambuf@@QAEXH@Z",
    "??0ofstream@@QAE@PBDHH@Z",
    "??1ofstream@@UAE@XZ",
    "?close@ofstream@@QAEXXZ",
    "??0ifstream@@QAE@PBDHH@Z",
    "??1ifstream@@UAE@XZ",
    "?close@ifstream@@QAEXXZ",
    "??0fstream@@QAE@PBDHH@Z",
    "??1fstream@@UAE@XZ",
    "?close@fstream@@QAEXXZ",
    "?read@istream@@QAEAAV1@PADH@Z",
    "??0stdiobuf@@QAE@PAU_iobuf@@@Z",
    "??1stdiobuf@@UAE@XZ",
];

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> u32 {
        self.data + offset
    }

    /// The import address table slot of the function `name`.
    fn import(&self, name: &str) -> AsmMemoryOperand {
        let index = IMPORTS.iter().position(|&n| n == name).unwrap();
        dword_ptr(self.iat[index] as u64)
    }
}

/// A program importing `IMPORTS`, with `data` and the code `f` makes.
fn program(
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let list: Vec<Imp> = IMPORTS.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("MSVCRT20.DLL", &list)]).concat();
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

/// Run `program` as T.EXE, with `files` beside it, to its end: what it
/// printed, and its folder. printf writes to stdout in text mode, so
/// each line it prints ends in CR LF.
fn run(test: &str, program: Vec<u8>, files: &[(&str, &[u8])]) -> (String, PathBuf) {
    run_on(test, program, files, None)
}

/// `run`, under the Windows `version` if one is given.
fn run_on(
    test: &str,
    program: Vec<u8>,
    files: &[(&str, &[u8])],
    version: Option<WindowsVersion>,
) -> (String, PathBuf) {
    let base = PathBuf::from("target/test_win32_iostream").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    for (name, bytes) in files {
        fs::write(base.join(name), bytes).unwrap();
    }
    let mut cpu = Cpu::new(base.clone());
    cpu.bus.win32.enabled = true;
    if let Some(version) = version {
        cpu.bus.win32.version = version;
    }
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let printed = |cpu: &Cpu| {
        let console = cpu.host_console.as_ref().unwrap();
        let mut text = console.stdout.clone();
        text.extend(&console.stderr);
        String::from_utf8_lossy(&text).into_owned()
    };
    for _ in 0..200 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
            return (printed(&cpu), base);
        }
    }
    panic!("the program didn't end: {:?}", printed(&cpu));
}

/// `data` with the zero-ended `text` at `offset`.
fn put(data: &mut [u8], offset: usize, text: &[u8]) {
    data[offset..offset + text.len()].copy_from_slice(text);
}

/// A thiscall of `name` on `this` with `args`, pushed last first.
fn thiscall(
    a: &mut CodeAssembler,
    l: &Layout,
    name: &str,
    this: u32,
    args: &[u32],
) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.mov(ecx, this)?;
    a.call(l.import(name))
}

/// A cdecl call of `name` with `args`.
fn cdecl(a: &mut CodeAssembler, l: &Layout, name: &str, args: &[u32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg as i32)?;
    }
    a.call(l.import(name))?;
    a.add(esp, 4 * args.len() as i32)
}

/// An ostrstream on the program's 64-byte array writes its text there, as
/// the format flags say; `seekoff` through the buffer's vtable takes it
/// back to the start of the array, as DUKDLL95.DLL does before each of
/// its error messages, and `str` gives the array. The stream's `ios` is
/// 8 bytes into it, the buffer at the `ios`'s 4 and the state at its 8.
#[test]
fn an_ostrstream_writes_into_the_programs_array() {
    const FORMAT: usize = 0x00;
    const N: usize = 0x10;
    const AGAIN: usize = 0x18;
    const OS: u32 = 0x100;
    const ARRAY: u32 = 0x180;
    let mut data = vec![0u8; 0x200];
    put(&mut data, FORMAT, b"%s|%d|%d\n\0");
    put(&mut data, N, b"n=\0");
    put(&mut data, AGAIN, b"again\0");
    let exe = program(&data, |a, l| {
        let os = l.at(OS);
        let ios = os + 8;
        thiscall(
            a,
            l,
            "??0ostrstream@@QAE@PADHH@Z",
            os,
            &[l.at(ARRAY), 64, 2, 1],
        )?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBD@Z", os, &[l.at(N as u32)])?;
        a.mov(ecx, eax)?;
        a.push(42)?;
        a.call(l.import("??6ostream@@QAEAAV0@H@Z"))?;
        cdecl(a, l, "?hex@@YAAAVios@@AAV1@@Z", &[ios])?;
        thiscall(a, l, "??6ostream@@QAEAAV0@I@Z", os, &[255])?;
        thiscall(a, l, "??6ostream@@QAEAAV0@G@Z", os, &[0xFFFF_FFFE])?;
        cdecl(a, l, "?dec@@YAAAVios@@AAV1@@Z", &[ios])?;
        thiscall(a, l, "??6ostream@@QAEAAV0@H@Z", os, &[-5i32 as u32])?;
        thiscall(a, l, "??6ostream@@QAEAAV0@E@Z", os, &[b'!' as u32])?;
        cdecl(a, l, "?ends@@YAAAVostream@@AAV1@@Z", &[os])?;
        // printf("%s|%d|%d\n", str(), state, the ios's vtable is set).
        a.mov(ecx, dword_ptr((ios + 4) as u64))?;
        a.call(l.import("?str@strstreambuf@@QAEPADXZ"))?;
        a.xor(edx, edx)?;
        a.cmp(dword_ptr(ios as u64), 0)?;
        a.setne(dl)?;
        a.push(edx)?;
        a.push(dword_ptr((ios + 8) as u64))?;
        a.push(eax)?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 16)?;
        // rdbuf()->seekoff(0, ios::beg, ios::out), then more text.
        a.mov(ecx, dword_ptr((ios + 4) as u64))?;
        a.mov(eax, dword_ptr(ecx))?;
        a.push(2)?;
        a.push(0)?;
        a.push(0)?;
        a.call(dword_ptr(eax + 0xC))?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBD@Z", os, &[l.at(AGAIN as u32)])?;
        cdecl(a, l, "?ends@@YAAAVostream@@AAV1@@Z", &[os])?;
        a.mov(ecx, dword_ptr((ios + 4) as u64))?;
        a.call(l.import("?str@strstreambuf@@QAEPADXZ"))?;
        a.push(0)?;
        a.push(dword_ptr((ios + 8) as u64))?;
        a.push(eax)?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 16)?;
        thiscall(a, l, "??1ostrstream@@UAE@XZ", ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", ios, &[])?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, _) = run("ostrstream_array", exe, &[]);
    assert_eq!(text, "n=42fffffe-5!|0|1\r\nagain|0|0\r\n");
}

/// A full array fails the stream: the bad and fail bits, and the text
/// up to the array's end.
#[test]
fn a_full_array_fails_the_stream() {
    const FORMAT: usize = 0x00;
    const TEXT: usize = 0x10;
    const OS: u32 = 0x100;
    const ARRAY: u32 = 0x180;
    let mut data = vec![0u8; 0x200];
    put(&mut data, FORMAT, b"%.8s|%d\n\0");
    put(&mut data, TEXT, b"0123456789\0");
    let exe = program(&data, |a, l| {
        let os = l.at(OS);
        let ios = os + 8;
        thiscall(
            a,
            l,
            "??0ostrstream@@QAE@PADHH@Z",
            os,
            &[l.at(ARRAY), 8, 2, 1],
        )?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBD@Z", os, &[l.at(TEXT as u32)])?;
        a.push(dword_ptr((ios + 8) as u64))?;
        a.push(l.at(ARRAY) as i32)?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 12)?;
        thiscall(a, l, "??1ostrstream@@UAE@XZ", ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", ios, &[])?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, _) = run("ostrstream_full", exe, &[]);
    assert_eq!(text, "01234567|6\r\n");
}

/// An ostrstream of its own grows its array as text comes, 3000 bytes of
/// it here, and keeps it after `str` until `freeze(0)`. One made with
/// `operator new` goes through its `ios`'s vtable, as `delete` does.
#[test]
fn an_ostrstream_of_its_own_grows() {
    const FORMAT: usize = 0x00;
    const XS: usize = 0x20;
    const OS: u32 = 0x100;
    let mut data = vec![0u8; 0x200];
    put(&mut data, FORMAT, b"%d|%c|%d\n\0");
    data[XS..XS + 100].fill(b'x');
    let exe = program(&data, |a, l| {
        let os = l.at(OS);
        let ios = os + 8;
        thiscall(a, l, "??0ostrstream@@QAE@XZ", os, &[1])?;
        a.mov(esi, 30)?;
        let mut more = a.create_label();
        a.set_label(&mut more)?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBD@Z", os, &[l.at(XS as u32)])?;
        a.dec(esi)?;
        a.jnz(more)?;
        cdecl(a, l, "?ends@@YAAAVostream@@AAV1@@Z", &[os])?;
        a.mov(ecx, dword_ptr((ios + 4) as u64))?;
        a.call(l.import("?str@strstreambuf@@QAEPADXZ"))?;
        a.mov(edi, eax)?;
        a.push(dword_ptr((ios + 8) as u64))?;
        a.movzx(eax, byte_ptr(edi + 2999))?;
        a.push(eax)?;
        a.push(edi)?;
        a.call(l.import("strlen"))?;
        a.add(esp, 4)?;
        a.push(eax)?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 16)?;
        a.mov(ecx, dword_ptr((ios + 4) as u64))?;
        a.push(0)?;
        a.call(l.import("?freeze@strstreambuf@@QAEXH@Z"))?;
        thiscall(a, l, "??1ostrstream@@UAE@XZ", ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", ios, &[])?;
        // new ostrstream, then delete through the ios's vtable.
        cdecl(a, l, "??2@YAPAXI@Z", &[0x58])?;
        a.mov(esi, eax)?;
        a.push(1)?;
        a.mov(ecx, esi)?;
        a.call(l.import("??0ostrstream@@QAE@XZ"))?;
        a.lea(ecx, dword_ptr(esi + 8))?;
        a.mov(eax, dword_ptr(ecx))?;
        a.push(1)?;
        a.call(dword_ptr(eax))?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, _) = run("ostrstream_grows", exe, &[]);
    assert_eq!(text, "3000|x|0\r\n");
}

/// A class derived from ofstream, as DUKDLL95.DLL has: its own table of
/// virtual base offsets, its `ios` built first and the ofstream's
/// constructor told not to build it. It writes a text file, line feeds
/// as CR LF; an ifstream reads it back, `gcount` saying how many bytes
/// each read took and the end-of-file and fail bits a short one.
#[test]
fn file_streams_write_and_read_a_file() {
    const FORMAT: usize = 0x00;
    const NAME: usize = 0x20;
    const LINE: usize = 0x30;
    const TABLE: u32 = 0x40;
    const SAVED: u32 = 0x60;
    const OUT: u32 = 0x100;
    const IN: u32 = 0x180;
    const BUFFER: u32 = 0x200;
    let mut data = vec![0u8; 0x300];
    put(&mut data, FORMAT, b"%d %d %d %d %d [%s]\n\0");
    put(&mut data, NAME, b"OUT.TXT\0");
    put(&mut data, LINE, b"line\0");
    data[TABLE as usize + 4] = 0x10;
    let exe = program(&data, |a, l| {
        let out = l.at(OUT);
        let out_ios = out + 0x10;
        a.mov(dword_ptr(out as u64), l.at(TABLE))?;
        thiscall(a, l, "??0ios@@IAE@XZ", out_ios, &[])?;
        let name = l.at(NAME as u32);
        thiscall(a, l, "??0ofstream@@QAE@PBDHH@Z", out, &[name, 2, 0x1B6, 0])?;
        a.mov(eax, dword_ptr((out_ios + 8) as u64))?;
        a.mov(dword_ptr(l.at(SAVED) as u64), eax)?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBD@Z", out, &[l.at(LINE as u32)])?;
        a.push(eax)?;
        a.call(l.import("?endl@@YAAAVostream@@AAV1@@Z"))?;
        a.add(esp, 4)?;
        a.mov(ecx, eax)?;
        a.push(7)?;
        a.call(l.import("??6ostream@@QAEAAV0@H@Z"))?;
        thiscall(a, l, "?close@ofstream@@QAEXXZ", out, &[])?;
        a.mov(eax, dword_ptr((out_ios + 8) as u64))?;
        a.mov(dword_ptr(l.at(SAVED + 4) as u64), eax)?;
        thiscall(a, l, "??1ofstream@@UAE@XZ", out + 8, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", out_ios, &[])?;

        let input = l.at(IN);
        let in_ios = input + 0xC;
        thiscall(
            a,
            l,
            "??0ifstream@@QAE@PBDHH@Z",
            input,
            &[name, 1, 0x1B6, 1],
        )?;
        thiscall(
            a,
            l,
            "?read@istream@@QAEAAV1@PADH@Z",
            input,
            &[l.at(BUFFER), 4],
        )?;
        a.mov(eax, dword_ptr((input + 8) as u64))?;
        a.mov(dword_ptr(l.at(SAVED + 8) as u64), eax)?;
        let rest = l.at(BUFFER + 4);
        thiscall(a, l, "?read@istream@@QAEAAV1@PADH@Z", input, &[rest, 0x40])?;
        a.push(l.at(BUFFER) as i32)?;
        a.push(dword_ptr((in_ios + 8) as u64))?;
        a.push(dword_ptr((input + 8) as u64))?;
        a.push(dword_ptr(l.at(SAVED + 8) as u64))?;
        a.push(dword_ptr(l.at(SAVED + 4) as u64))?;
        a.push(dword_ptr(l.at(SAVED) as u64))?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 28)?;
        thiscall(a, l, "?close@ifstream@@QAEXXZ", input, &[])?;
        thiscall(a, l, "??1ifstream@@UAE@XZ", in_ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", in_ios, &[])?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, folder) = run("file_streams", exe, &[]);
    assert_eq!(text, "0 0 4 2 3 [line\r\n7]\r\n");
    assert_eq!(fs::read(folder.join("OUT.TXT")).unwrap(), b"line\r\n7");
}

/// An fstream opens a file for reading and writing as its mode says: a
/// binary one keeps its line feeds; closing it twice fails the second
/// time.
#[test]
fn an_fstream_reads_and_writes() {
    const FORMAT: usize = 0x00;
    const NAME: usize = 0x20;
    const TEXT: usize = 0x30;
    const SAVED: u32 = 0x60;
    const FS: u32 = 0x100;
    let mut data = vec![0u8; 0x200];
    put(&mut data, FORMAT, b"%d %d %d\n\0");
    put(&mut data, NAME, b"DATA.BIN\0");
    put(&mut data, TEXT, b"a\nb\0");
    let exe = program(&data, |a, l| {
        let stream = l.at(FS);
        let ios = stream + 0x14;
        let name = l.at(NAME as u32);
        // ios::in | ios::out | ios::binary
        thiscall(a, l, "??0fstream@@QAE@PBDHH@Z", stream, &[name, 0x83, 0x1B6, 1])?;
        a.mov(eax, dword_ptr((ios + 8) as u64))?;
        a.mov(dword_ptr(l.at(SAVED) as u64), eax)?;
        thiscall(
            a,
            l,
            "??6ostream@@QAEAAV0@PBD@Z",
            stream + 0xC,
            &[l.at(TEXT as u32)],
        )?;
        thiscall(a, l, "?close@fstream@@QAEXXZ", stream, &[])?;
        a.mov(eax, dword_ptr((ios + 8) as u64))?;
        a.mov(dword_ptr(l.at(SAVED + 4) as u64), eax)?;
        thiscall(a, l, "?close@fstream@@QAEXXZ", stream, &[])?;
        a.push(dword_ptr((ios + 8) as u64))?;
        a.push(dword_ptr(l.at(SAVED + 4) as u64))?;
        a.push(dword_ptr(l.at(SAVED) as u64))?;
        a.push(l.at(FORMAT as u32) as i32)?;
        a.call(l.import("printf"))?;
        a.add(esp, 16)?;
        thiscall(a, l, "??1fstream@@UAE@XZ", ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", ios, &[])?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, folder) = run("fstream", exe, &[]);
    assert_eq!(text, "0 0 2\r\n");
    assert_eq!(fs::read(folder.join("DATA.BIN")).unwrap(), b"a\nb");
}

/// A stdiobuf in 50h bytes of the program's memory reads its FILE, which
/// `operator<<(streambuf *)` copies into an ostrstream, after which a
/// pointer prints as "0x" and eight digits.
#[test]
fn a_stdiobuf_reads_its_file_into_a_stream() {
    const FORMAT: usize = 0x00;
    const NAME: usize = 0x10;
    const MODE: usize = 0x1C;
    const OS: u32 = 0x100;
    const BUF: u32 = 0x160;
    const ARRAY: u32 = 0x1C0;
    let mut data = vec![0u8; 0x240];
    put(&mut data, FORMAT, b"[%s]\n\0");
    put(&mut data, NAME, b"IN.TXT\0");
    put(&mut data, MODE, b"rb\0");
    let exe = program(&data, |a, l| {
        let os = l.at(OS);
        let ios = os + 8;
        let sb = l.at(BUF);
        cdecl(a, l, "fopen", &[l.at(NAME as u32), l.at(MODE as u32)])?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.mov(ecx, sb)?;
        a.call(l.import("??0stdiobuf@@QAE@PAU_iobuf@@@Z"))?;
        thiscall(
            a,
            l,
            "??0ostrstream@@QAE@PADHH@Z",
            os,
            &[l.at(ARRAY), 64, 2, 1],
        )?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PAVstreambuf@@@Z", os, &[sb])?;
        thiscall(a, l, "??6ostream@@QAEAAV0@PBX@Z", os, &[0x1234])?;
        cdecl(a, l, "?ends@@YAAAVostream@@AAV1@@Z", &[os])?;
        cdecl(a, l, "printf", &[l.at(FORMAT as u32), l.at(ARRAY)])?;
        thiscall(a, l, "??1stdiobuf@@UAE@XZ", sb, &[])?;
        a.push(esi)?;
        a.call(l.import("fclose"))?;
        a.add(esp, 4)?;
        thiscall(a, l, "??1ostrstream@@UAE@XZ", ios, &[])?;
        thiscall(a, l, "??1ios@@UAE@XZ", ios, &[])?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (text, _) = run("stdiobuf", exe, &[("IN.TXT", b"abc")]);
    assert_eq!(text, "[abc0x00001234]\r\n");
}

/// MSVCIRT.DLL's standard streams, as Windows 98 SE's MSVCIRT.DLL
/// (4.20.0.6164) has them when it loads (fixtures/probe-msvcirt-streams):
/// `cout` on descriptor 1, `cerr` and `clog` on 2, `cerr` with
/// `ios::unitbuf` and tied to `cout`, each `ios` 8 bytes into its
/// stream with precision 6 and spaces to fill. A program imports the
/// three as data, and the strings it writes with `operator<<` and `endl`
/// reach the descriptors, as DirectX 9's PSISDECD.DLL writes to `cerr`.
/// The built-in Windows 95 shows no MSVCIRT.DLL, so the program runs on
/// Windows 98 SE.
#[test]
fn msvcirt_standard_streams_write_to_their_descriptors() {
    const NAMES: &[&str] = &[
        "?cout@@3Vostream_withassign@@A",
        "?cerr@@3Vostream_withassign@@A",
        "?clog@@3Vostream_withassign@@A",
        "??6ostream@@QAEAAV0@PBD@Z",
        "?endl@@YAAAVostream@@AAV1@@Z",
    ];
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, b"%x %x %x %x %x %d|\0");
    put(&mut data, 0x20, b"to cout\0");
    put(&mut data, 0x30, b"to cerr\0");
    put(&mut data, 0x40, b"to clog\0");
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let list: Vec<Imp> = NAMES.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("MSVCIRT.DLL", &list), ("MSVCRT.DLL", &[Imp::Name("printf")])]);
    let slot = |i: usize| dword_ptr(iat[0][i] as u64);
    let data_at = BASE
        + b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    // For each stream: printf its ios's state, tie, flags, precision,
    // fill and its filebuf's descriptor; then `stream << text << endl`.
    for (stream, text) in [(0usize, 0x20u32), (1, 0x30), (2, 0x40)] {
        a.mov(ebx, slot(stream)).unwrap();
        a.lea(esi, dword_ptr(ebx + 8)).unwrap();
        a.mov(eax, dword_ptr(esi + 4)).unwrap();
        a.push(dword_ptr(eax + 0x4C)).unwrap();
        for field in [0x2C, 0x28, 0x24] {
            a.push(dword_ptr(esi + field)).unwrap();
        }
        // The tie: 1 for `cout`, 0 for none.
        a.mov(eax, dword_ptr(esi + 0x20)).unwrap();
        a.xor(edx, edx).unwrap();
        a.cmp(eax, slot(0)).unwrap();
        a.sete(dl).unwrap();
        a.push(edx).unwrap();
        a.push(dword_ptr(esi + 0x08)).unwrap();
        a.push(data_at as i32).unwrap();
        a.call(dword_ptr(iat[1][0] as u64)).unwrap();
        a.add(esp, 28).unwrap();
        a.push((data_at + text) as i32).unwrap();
        a.mov(ecx, ebx).unwrap();
        a.call(slot(3)).unwrap();
        a.push(eax).unwrap();
        a.call(slot(4)).unwrap();
        a.add(esp, 4).unwrap();
    }
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(".text", &code, pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ);
    b.entry(code_rva);
    let (text, _) = run_on(
        "msvcirt_standard_streams",
        b.build(),
        &[],
        Some(WindowsVersion::Win98Se),
    );
    // What went to standard output, printf's and `cout`'s, then what
    // went to standard error. Each stream's line: its state, whether it
    // is tied to `cout`, its flags, precision, fill and descriptor.
    assert_eq!(
        text,
        "0 0 0 6 20 1|to cout\r\n0 1 2000 6 20 2|0 1 0 6 20 2|\
         to cerr\r\nto clog\r\n"
    );
}
