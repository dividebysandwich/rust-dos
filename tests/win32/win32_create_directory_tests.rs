//! CreateDirectoryA, CreateDirectoryExA and msvcrt's _mkdir against the log of
//! `fixtures/probe-create-directory-ex` on Windows 98 SE.
//!
//! Blade Runner makes its folder for saved games with CreateDirectoryExA
//! the first time that the player saves.

use crate::win32_remove_directory_tests::{emit_write_and_exit, put_str, read_u32s, run_program};
use iced_x86::code_asm::*;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::Path;

const BASE: u32 = 0x40_0000;
const LOG: &str = include_str!("../../fixtures/probe-create-directory-ex/results-win98se.txt");
const KERNEL32: &[&str] = &[
    "CreateDirectoryA",
    "CreateDirectoryExA",
    "GetFileAttributesA",
    "SetCurrentDirectoryA",
    "SetLastError",
    "GetLastError",
    "CreateFileA",
    "WriteFile",
    "CloseHandle",
    "ExitProcess",
];
const MSVCRT: &[&str] = &["_mkdir", "_errno", "__doserrno"];
/// The attributes that a host drive keeps: directory and, on Windows,
/// read-only.
const KEPT: u32 = if cfg!(unix) { 0x10 } else { 0x11 };

#[derive(Clone, Copy, PartialEq)]
enum Function {
    CreateDirectory,
    /// With its template.
    CreateDirectoryEx(&'static str),
    Mkdir,
}

/// The security attributes of a call.
#[derive(Clone, Copy)]
enum Security {
    None,
    Unreadable,
    Given,
}

/// One call of the log, and what Windows gave: the result, the last
/// error, and the new directory's attributes if CreateDirectoryExA made
/// one, or _mkdir's errno and _doserrno (times 256).
struct Call {
    line: &'static str,
    function: Function,
    path: &'static str,
    security: Security,
    expected: [u32; 3],
}

fn calls() -> Vec<Call> {
    let mut calls = Vec::new();
    for line in LOG.lines() {
        let Some((names, answer)) = line.rsplit_once(": ") else {
            continue;
        };
        let (names, security) = match names {
            "security" => ("ex C:\\CDX\\TH -> C:\\CDX\\N30", Security::Given),
            "bad security" => ("ex C:\\CDX\\TH -> C:\\CDX\\N31", Security::Unreadable),
            "bad security, no template" => {
                ("ex C:\\CDX\\MISSING -> C:\\CDX\\N32", Security::Unreadable)
            }
            "bad security, a name that is there" => {
                ("ex C:\\CDX\\TH -> C:\\CDX\\T", Security::Unreadable)
            }
            "plain bad security" => ("plain C:\\CDX\\N40", Security::Unreadable),
            "plain bad security, a name that is there" => {
                ("plain C:\\CDX\\T", Security::Unreadable)
            }
            "plain bad security, an empty name" => ("plain ", Security::Unreadable),
            names => (names, Security::None),
        };
        let (function, path) = if let Some(names) = names.strip_prefix("ex ") {
            let (template, path) = names.split_once(" -> ").unwrap();
            (Function::CreateDirectoryEx(template), path)
        } else if let Some(path) = names.strip_prefix("plain ") {
            (Function::CreateDirectory, path)
        } else if let Some(path) = names.strip_prefix("_mkdir ") {
            (Function::Mkdir, path)
        } else {
            continue;
        };
        // The CD's lines: a unit test in kernel32/path.rs has a CD.
        if path.starts_with("D:") {
            continue;
        }
        // The numbers after "error", "attributes", "errno" and "doserrno".
        let words: Vec<_> = answer.split(' ').collect();
        let number = |i: usize| words[i].parse::<i32>().unwrap() as u32;
        let made = number(0);
        let more = match function {
            Function::Mkdir => number(4) | number(6) << 8,
            Function::CreateDirectoryEx(_) if made == 1 => {
                u32::from_str_radix(words[4], 16).unwrap() & KEPT
            }
            _ => 0,
        };
        calls.push(Call {
            line,
            function,
            path,
            security,
            expected: [made, number(2), more],
        });
    }
    calls
}

/// The probe's directories and files, in the program's drive C:.
fn templates(drive: &Path) {
    let root = drive.join("CDX");
    for name in ["T/SUB", "TR", "TH/U/V", "TS", "TA", "TALL"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    for name in ["F", "FH", "T/INSIDE.TXT"] {
        fs::write(root.join(name), b"").unwrap();
    }
    for name in ["TR", "TALL"] {
        set_read_only(&root.join(name), true);
    }
}

fn set_read_only(path: &Path, on: bool) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(on);
    fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn create_directory_matches_win98se_probe() {
    let calls = calls();
    assert!(calls.len() > 400, "{} calls read from the log", calls.len());
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let kernel32: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let msvcrt: Vec<Imp> = MSVCRT.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32), ("MSVCRT.DLL", &msvcrt)]);

    // The written count and a SECURITY_ATTRIBUTES without a descriptor,
    // then three dwords for each call.
    const SECURITY: usize = 4;
    const RESULTS: usize = SECURITY + 12;
    let mut data = vec![0u8; RESULTS + calls.len() * 12];
    data[SECURITY] = 12;
    data[SECURITY + 8] = 1;
    let out = put_str(&mut data, "C:\\OUT.BIN");
    let root = put_str(&mut data, "C:\\CDX");
    let data_rva = b.next_rva();
    let mut name = |s: &str| match s {
        "NULL" => 0,
        "1" => 1,
        s => (BASE + data_rva + put_str(&mut data, s)) as i32,
    };
    let names: Vec<_> = calls
        .iter()
        .map(|call| match call.function {
            Function::CreateDirectoryEx(template) => (name(template), name(call.path)),
            _ => (0, name(call.path)),
        })
        .collect();
    b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let f = |name: &str| {
        let place = |list: &[&str]| list.iter().position(|n| *n == name);
        let at = match place(KERNEL32) {
            Some(i) => iat[0][i],
            None => iat[1][place(MSVCRT).unwrap()],
        };
        dword_ptr(at as u64)
    };

    let mut a = CodeAssembler::new(32).unwrap();
    a.push(at(root)).unwrap();
    a.call(f("SetCurrentDirectoryA")).unwrap();
    for (i, (call, &(template, path))) in calls.iter().zip(&names).enumerate() {
        let result = at((RESULTS + i * 12) as u32);
        if call.function == Function::Mkdir {
            for error in ["_errno", "__doserrno"] {
                a.call(f(error)).unwrap();
                a.mov(dword_ptr(eax), 0).unwrap();
            }
        }
        a.push(0x1234).unwrap();
        a.call(f("SetLastError")).unwrap();
        if call.function != Function::Mkdir {
            let security = match call.security {
                Security::None => 0,
                Security::Unreadable => 1,
                Security::Given => at(SECURITY as u32),
            };
            a.push(security).unwrap();
        }
        a.push(path).unwrap();
        match call.function {
            Function::CreateDirectoryEx(_) => {
                a.push(template).unwrap();
                a.call(f("CreateDirectoryExA")).unwrap();
            }
            Function::CreateDirectory => a.call(f("CreateDirectoryA")).unwrap(),
            Function::Mkdir => {
                a.call(f("_mkdir")).unwrap();
                a.add(esp, 4).unwrap();
            }
        }
        a.mov(dword_ptr(result), eax).unwrap();
        a.call(f("GetLastError")).unwrap();
        a.mov(dword_ptr(result + 4), eax).unwrap();
        match call.function {
            Function::CreateDirectoryEx(_) if call.expected[0] == 1 => {
                a.push(path).unwrap();
                a.call(f("GetFileAttributesA")).unwrap();
                a.and(eax, KEPT as i32).unwrap();
                a.mov(dword_ptr(result + 8), eax).unwrap();
            }
            Function::Mkdir => {
                a.call(f("_errno")).unwrap();
                a.mov(eax, dword_ptr(eax)).unwrap();
                a.mov(dword_ptr(result + 8), eax).unwrap();
                a.call(f("__doserrno")).unwrap();
                a.mov(eax, dword_ptr(eax)).unwrap();
                a.shl(eax, 8).unwrap();
                a.or(dword_ptr(result + 8), eax).unwrap();
            }
            _ => {}
        }
    }
    emit_write_and_exit(
        &mut a,
        &f,
        at(out),
        at(RESULTS as u32),
        at(0),
        calls.len() as i32 * 12,
    );
    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, drive) = run_program("create", b.build(), |drive| templates(drive));
    // A folder that can't be written can't be deleted by the next run.
    for name in ["TR", "TALL", "N2", "N6"] {
        set_read_only(&drive.join("CDX").join(name), false);
    }
    let results = read_u32s(drive.join("OUT.BIN"));
    let wrong: Vec<_> = calls
        .iter()
        .zip(results.as_chunks::<3>().0)
        .filter(|(call, got)| call.expected != **got)
        .map(|(call, got)| format!("{}\n    here: {got:x?}", call.line))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
