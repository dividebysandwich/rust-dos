//! MSVCRT's calls on files, folders and the environment, in their ANSI,
//! wide and 64-bit forms, against what Windows 98 SE's MSVCRT gave
//! fixtures/probe-msvcrt-wide-files. On Windows 9x the wide calls that
//! name a file fail, as KERNEL32's wide functions do.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::disk::MountOptions;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const FAILED: u32 = u32::MAX;

/// An argument of a call, in the program's data or as it is.
enum Arg {
    Ansi(&'static str),
    Wide(&'static str),
    /// The call's own buffer of 64 bytes, filled with CCh.
    Buffer,
    Value(u32),
    /// What the call before this one returned.
    Previous,
}
use Arg::*;

/// What a call left: its result, errno, GetLastError and its buffer.
struct Left {
    result: u32,
    errno: u32,
    last: u32,
    buffer: Vec<u8>,
    /// Where the buffer is, for a result that points into it.
    at: u32,
}

impl Left {
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.buffer[at..at + 4].try_into().unwrap())
    }

    /// The text in the buffer, which the call must have returned.
    fn text(&self) -> String {
        assert_eq!(self.result, self.at);
        let end = self.buffer.iter().position(|&b| b == 0).unwrap();
        String::from_utf8(self.buffer[..end].to_vec()).unwrap()
    }

    /// The wide text in the buffer, which the call must have returned.
    fn wide_text(&self) -> String {
        assert_eq!(self.result, self.at);
        let (units, _) = self.buffer.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let end = units.iter().position(|&c| c == 0).unwrap();
        String::from_utf16(&units[..end]).unwrap()
    }
}

/// Each call's record: result, errno, last error, and the buffer at 16.
const RECORD: usize = 80;

/// Runs a program in a folder of `files` that makes `calls` of MSVCRT's
/// functions, each with errno and the last error cleared first.
fn run(test: &str, files: &[(&str, &[u8])], calls: &[(&str, Vec<Arg>)]) -> Vec<Left> {
    let dir = PathBuf::from("target/test_win32_msvcrt_files").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("SUB/DEEP")).unwrap();
    for (name, bytes) in files {
        fs::write(dir.join(name), bytes).unwrap();
    }
    fs::write(dir.join("T.EXE"), program(calls).unwrap()).unwrap();
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    // Another hard disk, for the moves between two.
    let other = dir.join("OTHER");
    fs::create_dir_all(&other).unwrap();
    let options = MountOptions::default();
    cpu.bus.mount_drive(4, &other, options, false).unwrap();
    let _ = cpu.bus.disk.set_file_attribute("RO.TXT", 1);
    assert!(cpu.load_executable("T.EXE", None));
    let ended = (0..300).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded
    });
    let _ = cpu.bus.disk.set_file_attribute("RO.TXT", 0);
    assert!(ended, "the program didn't end");
    assert_eq!(cpu.errorlevel, 0);
    let out = fs::read(dir.join("OUT.BIN")).unwrap();
    let left = |i: usize| {
        let record = &out[RECORD * i..RECORD * (i + 1)];
        let word = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        Left {
            result: word(0),
            errno: word(4),
            last: word(8),
            at: word(12),
            buffer: record[16..].to_vec(),
        }
    };
    (0..calls.len()).map(left).collect()
}

fn program(calls: &[(&str, Vec<Arg>)]) -> Result<Vec<u8>, IcedError> {
    let mut crt = vec!["_errno"];
    for (name, _) in calls {
        if !crt.contains(name) {
            crt.push(name);
        }
    }
    let kernel = [
        "ExitProcess",
        "GetLastError",
        "SetLastError",
        "CreateFileA",
        "WriteFile",
    ];
    let named = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let crt_names: Vec<Imp> = crt.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[
        ("KERNEL32.DLL", &named(&kernel)),
        ("MSVCRT.DLL", &crt_names),
    ]);
    // The records, then the count WriteFile gives, the file's name and
    // the calls' texts.
    let mut data = vec![0xCCu8; RECORD * calls.len()];
    let count = data.len() as u32;
    data.extend([0; 4]);
    let out = data.len() as u32;
    data.extend(b"OUT.BIN\0");
    let mut texts = Vec::new();
    for (_, args) in calls {
        for arg in args {
            while !data.len().is_multiple_of(2) {
                data.push(0);
            }
            texts.push(data.len() as u32);
            match arg {
                Ansi(s) => data.extend(s.bytes().chain([0])),
                Wide(s) => data.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)),
                Buffer | Value(_) | Previous => {}
            }
        }
    }
    let data = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let data = BASE + data;
    let kernel_at = |name: &str| {
        let i = kernel.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[0][i])
    };
    let crt_at = |name: &str| {
        let i = crt.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[1][i])
    };
    let mut texts = texts.into_iter();
    let mut a = CodeAssembler::new(32)?;
    for (i, (name, args)) in calls.iter().enumerate() {
        let record = data + (RECORD * i) as u32;
        let args: Vec<(&Arg, u32)> = args.iter().zip(&mut texts).collect();
        a.call(crt_at("_errno"))?;
        a.mov(dword_ptr(eax), 0)?;
        a.push(0)?;
        a.call(kernel_at("SetLastError"))?;
        for (arg, text) in args.iter().rev() {
            match arg {
                Ansi(_) | Wide(_) => a.push((data + text) as i32)?,
                Buffer => a.push((record + 16) as i32)?,
                Value(value) => a.push(*value as i32)?,
                Previous => a.push(dword_ptr(record - RECORD as u32))?,
            }
        }
        a.call(crt_at(name))?;
        a.add(esp, 4 * args.len() as i32)?;
        a.mov(dword_ptr(record), eax)?;
        a.call(kernel_at("GetLastError"))?;
        a.mov(dword_ptr(record + 8), eax)?;
        a.call(crt_at("_errno"))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(record + 4), eax)?;
        a.mov(dword_ptr(record + 12), record + 16)?;
    }
    // GENERIC_WRITE, CREATE_ALWAYS.
    for arg in [0, 0x80, 2, 0, 0, 0x4000_0000, data + out] {
        a.push(arg as i32)?;
    }
    a.call(kernel_at("CreateFileA"))?;
    for arg in [0, data + count, count, data] {
        a.push(arg as i32)?;
    }
    a.push(eax)?;
    a.call(kernel_at("WriteFile"))?;
    a.push(0)?;
    a.call(kernel_at("ExitProcess"))?;
    let rva = b.next_rva();
    let code = a.assemble((BASE + rva) as u64)?;
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    Ok(b.build())
}

const FILES: &[(&str, &[u8])] = &[("A.TXT", b"hello"), ("RO.TXT", b"read only")];

/// `_open`'s _O_BINARY, and the first descriptor after the standard ones.
const BINARY: Arg = Value(0x8000);
const FIRST_FD: Arg = Value(3);

const ENOENT: u32 = 2;
const EACCES: u32 = 13;
const EEXIST: u32 = 17;
const EINVAL: u32 = 22;
const ERANGE: u32 = 34;
const NOT_IMPLEMENTED: u32 = 120;
const BAD_PATHNAME: u32 = 161;

/// The fields of _stat's 36 bytes and _stati64's 48, and what lies between
/// them, which stays as it was. A read-only file has no write bits, open
/// or not. A name that ends with a slash isn't found, but for a root and
/// a path up from a folder, and one that ends with two isn't either. A name that isn't found leaves the last error
/// of FindFirstFileA, unless it isn't asked, as for "C:".
#[test]
fn the_stat_calls_fill_the_fields_of_their_structures() {
    let left = run(
        "stat",
        FILES,
        &[
            ("_stat", vec![Ansi("A.TXT"), Buffer]),
            ("_stati64", vec![Ansi("A.TXT"), Buffer]),
            ("_stati64", vec![Ansi("C:\\RO.TXT"), Buffer]),
            ("_stati64", vec![Ansi("C:\\"), Buffer]),
            ("_stat", vec![Ansi("C:\\SUB\\"), Buffer]),
            ("_stati64", vec![Ansi("C:"), Buffer]),
            ("_open", vec![Ansi("RO.TXT"), BINARY]),
            ("_fstat", vec![FIRST_FD, Buffer]),
            ("_fstati64", vec![FIRST_FD, Buffer]),
            ("_stat", vec![Ansi("C:\\\\"), Buffer]),
            ("_stati64", vec![Ansi("SUB\\..\\"), Buffer]),
            ("_stati64", vec![Ansi("NONE"), Buffer]),
            ("_stati64", vec![Ansi("NODIR\\X"), Buffer]),
            ("_stati64", vec![Ansi(""), Buffer]),
            ("_stati64", vec![Ansi("*.TXT"), Buffer]),
            ("_stat", vec![Ansi("C:\\SUB\\DEEP\\..\\"), Buffer]),
            ("_stat", vec![Ansi("\\\\"), Buffer]),
        ],
    );
    for i in [0, 1, 2, 3, 7, 8, 10, 15] {
        assert_eq!((left[i].result, left[i].errno), (0, 0), "call {i}");
    }
    const KEPT: u32 = 0xCCCC_CCCC;
    let (short, long) = (&left[0], &left[1]);
    for stat in [short, long] {
        assert_eq!(stat.word(0), 2);
        assert_eq!(stat.word(4), 0x81B6_0000);
        assert_eq!(stat.word(8), 1);
        assert_eq!(stat.word(12), 0xCCCC_0000);
        assert_eq!(stat.word(16), 2);
    }
    assert_eq!((short.word(20), short.word(36)), (5, KEPT));
    assert_eq!((long.word(20), long.word(24)), (KEPT, 5));
    assert_eq!((long.word(28), long.word(44)), (0, KEPT));
    assert_eq!(long.buffer[32..44], short.buffer[24..36]);
    assert_eq!(left[2].word(4), 0x8124_0000);
    for i in [3, 10, 15] {
        assert_eq!(left[i].word(4), 0x41FF_0000, "call {i}");
    }
    let missing = [
        (4, 3),
        (5, 0),
        (9, 53),
        (11, 2),
        (12, 3),
        (13, 161),
        (14, 0),
        (16, 161),
    ];
    for (i, last) in missing {
        let failed = (left[i].result, left[i].errno, left[i].last);
        assert_eq!(failed, (FAILED, ENOENT, last), "call {i}");
    }
    assert_eq!(left[6].result, 3);
    assert_eq!((left[7].word(4), left[7].word(20)), (0x8124_0000, 9));
    assert_eq!((left[8].word(4), left[8].word(24)), (0x8124_0000, 9));
}

/// The wide calls that name a file fail whatever they are given, with the
/// error of KERNEL32's stubs as each maps it. _wstat refuses "C:" and
/// wildcards, and _wgetdcwd a drive's number past 26, before they ask one.
#[test]
fn the_wide_file_calls_fail_as_on_windows_98() {
    let left = run(
        "wide",
        FILES,
        &[
            ("_wstat", vec![Wide("A.TXT"), Buffer]),
            ("_wstati64", vec![Wide("A.TXT"), Buffer]),
            ("_waccess", vec![Wide("A.TXT"), Value(0)]),
            ("_wrename", vec![Wide("A.TXT"), Wide("B.TXT")]),
            ("_wfullpath", vec![Buffer, Wide("A.TXT"), Value(32)]),
            ("_wfullpath", vec![Buffer, Wide("A.TXT"), Value(0)]),
            ("_wfullpath", vec![Buffer, Wide(""), Value(32)]),
            ("_wgetdcwd", vec![Value(3), Buffer, Value(32)]),
            ("_wgetdcwd", vec![Value(27), Buffer, Value(32)]),
            ("_wstat", vec![Wide("C:"), Buffer]),
            ("_wstati64", vec![Wide("*.TXT"), Buffer]),
        ],
    );
    let results: Vec<_> = left.iter().map(|l| (l.result, l.errno, l.last)).collect();
    assert_eq!(
        results,
        [
            (FAILED, ENOENT, NOT_IMPLEMENTED),
            (FAILED, ENOENT, NOT_IMPLEMENTED),
            (FAILED, EINVAL, NOT_IMPLEMENTED),
            (FAILED, EINVAL, NOT_IMPLEMENTED),
            (0, EINVAL, NOT_IMPLEMENTED),
            (0, ERANGE, NOT_IMPLEMENTED),
            (0, 0, NOT_IMPLEMENTED),
            (0, 0, NOT_IMPLEMENTED),
            (0, EACCES, BAD_PATHNAME),
            (FAILED, ENOENT, 0),
            (FAILED, ENOENT, 0),
        ]
    );
}

/// rename and _access give MoveFileA's and GetFileAttributesA's errors.
#[test]
fn rename_and_access_give_the_errors_of_the_calls_they_make() {
    let left = run(
        "rename",
        FILES,
        &[
            ("rename", vec![Ansi("RO.TXT"), Ansi("A.TXT")]),
            ("rename", vec![Ansi("NONE"), Ansi("B.TXT")]),
            ("rename", vec![Ansi("A.TXT"), Ansi("NODIR\\B.TXT")]),
            ("rename", vec![Ansi("A.TXT"), Ansi("")]),
            ("_access", vec![Ansi(""), Value(0)]),
            ("rename", vec![Ansi("SUB\\"), Ansi("SUB2\\")]),
            ("rename", vec![Ansi("A.TXT"), Ansi("a.txt")]),
            ("rename", vec![Ansi("A.TXT"), Ansi("Q:\\A")]),
            ("rename", vec![Ansi("SUB2"), Ansi("Q:\\SUB")]),
            // Z: is rust-dos's own.
            ("rename", vec![Ansi("A.TXT"), Ansi("Z:\\A")]),
            // To another disk: a folder doesn't move, and a read-only file
            // leaves the error of the first try to delete it.
            ("rename", vec![Ansi("SUB2"), Ansi("E:\\SUB")]),
            ("rename", vec![Ansi("RO.TXT"), Ansi("E:\\RO.TXT")]),
            ("_access", vec![Ansi("RO.TXT"), Value(0)]),
            ("_access", vec![Ansi("E:\\RO.TXT"), Value(2)]),
            ("rename", vec![Ansi("A.TXT"), Ansi("B*.TXT")]),
            ("_access", vec![Ansi("*.TXT"), Value(0)]),
            ("_access", vec![Ansi("A.TXT"), Value(1)]),
            ("_access", vec![Ansi("A.TXT"), Value(8)]),
            // Onto a read-only name there, and into a folder that isn't.
            ("rename", vec![Ansi("A.TXT"), Ansi("E:\\RO.TXT")]),
            ("rename", vec![Ansi("A.TXT"), Ansi("E:\\NODIR\\A.TXT")]),
        ],
    );
    let results: Vec<_> = left.iter().map(|l| (l.result, l.errno, l.last)).collect();
    // A drive that isn't there, for a file and a folder.
    assert_eq!(results[7..11], [(FAILED, EACCES, 5); 4]);
    assert_eq!(results[11], (0, 0, 5));
    assert_eq!(results[12], (FAILED, ENOENT, 2));
    assert_eq!((results[13].0, results[13].1), (FAILED, EACCES));
    assert_eq!(results[14..16], [(FAILED, ENOENT, 2); 2]);
    assert_eq!(results[16..18], [(0, 0, 0); 2]);
    assert_eq!(results[18..], [(FAILED, EACCES, 5), (FAILED, ENOENT, 3)]);
    assert_eq!(
        results[..5],
        [
            (FAILED, EEXIST, 183),
            (FAILED, ENOENT, 2),
            (FAILED, ENOENT, 3),
            (FAILED, ENOENT, BAD_PATHNAME),
            (FAILED, ENOENT, BAD_PATHNAME),
        ]
    );
    assert_eq!((results[5].0, results[6].0), (0, 0));
}

/// _wgetenv has what _putenv and _wputenv set, before and after the wide
/// environment is made, and finds a name in any case. A character that the
/// code page lacks is lost in getenv's text alone, and stays in _wgetenv's
/// when another variable is set.
#[test]
fn the_wide_environment_follows_the_ansi_one() {
    let left = run(
        "environment",
        FILES,
        &[
            ("_putenv", vec![Ansi("GAME=first")]),
            ("_wgetenv", vec![Wide("game")]),
            ("wcscpy", vec![Buffer, Previous]),
            ("_putenv", vec![Ansi("GAME=second")]),
            ("_wgetenv", vec![Wide("GAME")]),
            ("wcscpy", vec![Buffer, Previous]),
            ("_wputenv", vec![Wide("GAME=third \u{416}")]),
            ("getenv", vec![Ansi("GAME")]),
            ("strcpy", vec![Buffer, Previous]),
            ("_putenv", vec![Ansi("OTHER=1")]),
            ("_wgetenv", vec![Wide("GAME")]),
            ("wcscpy", vec![Buffer, Previous]),
            ("_wgetenv", vec![Wide("GAM")]),
            ("_wgetenv", vec![Wide("")]),
            ("_wputenv", vec![Wide("GAME=")]),
            ("_wgetenv", vec![Wide("GAME")]),
        ],
    );
    assert_eq!(left[2].wide_text(), "first");
    assert_eq!(left[5].wide_text(), "second");
    assert_eq!(left[6].last, NOT_IMPLEMENTED);
    assert_eq!(left[8].text(), "third ?");
    assert_eq!(left[11].wide_text(), "third \u{416}");
    // The calls that set a variable, and those that find none.
    for i in [0, 3, 6, 9, 12, 13, 14, 15] {
        assert_eq!(left[i].result, 0, "call {i}");
    }
}

/// _fullpath, whose drive needn't be there, and _getdcwd, whose must.
#[test]
fn the_ansi_path_calls_give_whole_paths() {
    let left = run(
        "paths",
        FILES,
        &[
            ("_fullpath", vec![Buffer, Ansi("sub/z"), Value(64)]),
            ("_fullpath", vec![Buffer, Ansi("A.TXT"), Value(8)]),
            ("_getdcwd", vec![Value(3), Buffer, Value(64)]),
            ("_getdcwd", vec![Value(27), Buffer, Value(64)]),
            ("_getdcwd", vec![Value(26), Buffer, Value(64)]),
            ("_fullpath", vec![Buffer, Ansi("D:Q"), Value(64)]),
            ("_fullpath", vec![Buffer, Ansi("Z:Q"), Value(64)]),
            ("_fullpath", vec![Buffer, Ansi("C:"), Value(64)]),
        ],
    );
    assert_eq!(left[0].text(), "C:\\sub\\z");
    assert_eq!((left[1].result, left[1].errno, left[1].last), (0, ERANGE, 111));
    assert_eq!(left[2].text(), "C:\\");
    let failed = (left[3].result, left[3].errno, left[3].last);
    assert_eq!(failed, (0, EACCES, BAD_PATHNAME));
    assert_eq!((left[4].result, left[4].errno), (0, EACCES));
    assert_eq!(left[5].text(), "D:\\Q");
    assert_eq!(left[6].text(), "Z:\\Q");
    assert_eq!(left[7].text(), "C:\\");
}
