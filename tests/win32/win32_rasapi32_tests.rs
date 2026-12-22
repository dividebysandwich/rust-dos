//! RASAPI32 against the log of `fixtures/probe-rasapi32` on Windows 98 SE
//! with Dial-Up Networking installed and nothing to dial.
//!
//! Dominant Species asks it whether an Internet connection is open, and
//! didn't start without the DLL.

use crate::win32_remove_directory_tests::{emit_write_and_exit, put_str, read_u32s, run_program};
use iced_x86::code_asm::*;
use rust_dos_pe::{self as pe, Builder, Imp};

const BASE: u32 = 0x40_0000;
const LOG: &str = include_str!("../../fixtures/probe-rasapi32/results-win98se.txt");
const KERNEL32: &[&str] = &[
    "SetLastError",
    "GetLastError",
    "CreateFileA",
    "WriteFile",
    "CloseHandle",
    "ExitProcess",
];
/// What the probe fills its buffer with.
const FILL: u32 = 0xCCCC_CCCC;

/// An argument: a number, the probe's buffer, its byte count and its
/// count, or a string.
#[derive(Clone, Copy)]
enum Arg {
    N(i32),
    Buf,
    Cb,
    Count,
    S(&'static str),
}
use Arg::{Buf, Cb, Count, N, S};

/// One call of the log: the start of its line, the function and its
/// arguments, the buffer's first dword, and the byte count.
struct Call {
    line: String,
    function: &'static str,
    args: Vec<Arg>,
    size: u32,
    bytes: u32,
    /// Put "None", an entry's name, after the size.
    named: bool,
}

fn call(line: &str, function: &'static str, args: &[Arg], size: u32, bytes: u32) -> Call {
    Call {
        line: line.to_string(),
        function,
        args: args.to_vec(),
        size,
        bytes,
        named: false,
    }
}

/// The calls of the log that a program can make without a fault: those
/// with address 1 for a pointer are left out.
fn calls() -> Vec<Call> {
    let mut all = Vec::new();
    for (function, want) in [("RasEnumConnectionsA", 412), ("RasEnumDevicesA", 152)] {
        let args = &[Buf, Cb, Count];
        for size in [0, 4, 32, u32::MAX, want, want + 4] {
            let line = format!("{function} dwSize {}", size as i32);
            all.push(call(&line, function, args, size, want * 2));
        }
        for bytes in [0, want - 1, want] {
            all.push(call(
                &format!("{function} cb {bytes}"),
                function,
                args,
                want,
                bytes,
            ));
        }
        for (what, args, bytes) in [
            ("NULL buffer", &[N(0), Cb, Count], want),
            ("NULL buffer cb 0", &[N(0), Cb, Count], 0),
            ("NULL cb", &[Buf, N(0), Count], want),
            ("NULL count", &[Buf, Cb, N(0)], want),
        ] {
            all.push(call(
                &format!("{function} {what}"),
                function,
                args,
                want,
                bytes,
            ));
        }
        let what = match function {
            "RasEnumDevicesA" => "devices",
            _ => "connections",
        };
        for bytes in [0, 3, want - 1, want] {
            all.push(call(
                &format!("{what} dwSize 0 cb {bytes}"),
                function,
                args,
                0,
                bytes,
            ));
        }
    }
    let entries = "RasEnumEntriesA";
    let usual = [N(0), N(0), Buf, Cb, Count];
    for (line, args, size, bytes) in [
        ("entries", usual, 264, 528),
        (
            "entries phone book name",
            [N(0), S("C:\\NONE.PBK"), Buf, Cb, Count],
            264,
            528,
        ),
        ("entries reserved", [S("x"), N(0), Buf, Cb, Count], 264, 528),
        (
            "entries NULL buffer",
            [N(0), N(0), N(0), Cb, Count],
            264,
            528,
        ),
        ("entries NULL cb", [N(0), N(0), Buf, N(0), Count], 264, 528),
        ("entries NULL count", [N(0), N(0), Buf, Cb, N(0)], 264, 528),
        ("entries cb 0", usual, 264, 0),
        ("entries cb 263", usual, 264, 263),
        ("entries dwSize 0", usual, 0, 528),
        ("entries dwSize 28", usual, 28, 528),
        ("entries dwSize 268", usual, 268, 528),
        ("entries dwSize 0 cb 0", usual, 0, 0),
        ("entries dwSize 0 cb 3", usual, 0, 3),
        ("entries dwSize 0 cb 263", usual, 0, 263),
        (
            "entries NULL buffer cb 0",
            [N(0), N(0), N(0), Cb, Count],
            0,
            0,
        ),
    ] {
        all.push(call(line, entries, &args, size, bytes));
    }
    for (line, function, args, size, bytes) in [
        ("status 0", "RasGetConnectStatusA", &[N(0), Buf][..], 160, 0),
        (
            "status 1234",
            "RasGetConnectStatusA",
            &[N(0x1234), Buf],
            160,
            0,
        ),
        ("status -1", "RasGetConnectStatusA", &[N(-1), Buf], 160, 0),
        (
            "status NULL",
            "RasGetConnectStatusA",
            &[N(0x1234), N(0)],
            160,
            0,
        ),
        (
            "status dwSize 0",
            "RasGetConnectStatusA",
            &[N(0x1234), Buf],
            0,
            0,
        ),
        (
            "projection IP 0",
            "RasGetProjectionInfoA",
            &[N(0), N(0x8021), Buf, Cb],
            40,
            40,
        ),
        (
            "projection IP 1234",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x8021), Buf, Cb],
            40,
            40,
        ),
        (
            "projection NBF 1234",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x803F), Buf, Cb],
            40,
            40,
        ),
        (
            "projection 0 1234",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0), Buf, Cb],
            40,
            40,
        ),
        (
            "projection NULL",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x8021), N(0), Cb],
            40,
            40,
        ),
        (
            "projection NULL cb",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x8021), Buf, N(0)],
            40,
            40,
        ),
        (
            "projection dwSize 0",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x8021), Buf, Cb],
            0,
            40,
        ),
        (
            "projection cb 0",
            "RasGetProjectionInfoA",
            &[N(0x1234), N(0x8021), Buf, Cb],
            40,
            0,
        ),
        ("hang up 0", "RasHangUpA", &[N(0)], 40, 0),
        ("hang up 1234", "RasHangUpA", &[N(0x1234)], 40, 0),
        ("hang up -1", "RasHangUpA", &[N(-1)], 40, 0),
        (
            "RasEnumConnectionsW",
            "RasEnumConnectionsW",
            &[Buf, Cb, Count],
            412,
            824,
        ),
        (
            "RasEnumEntriesW",
            "RasEnumEntriesW",
            &[N(0), N(0), Buf, Cb, Count],
            412,
            824,
        ),
        (
            "RasGetConnectStatusW",
            "RasGetConnectStatusW",
            &[N(0x1234), Buf],
            412,
            824,
        ),
        (
            "RasGetProjectionInfoW",
            "RasGetProjectionInfoW",
            &[N(0x1234), N(0x8021), Buf, Cb],
            412,
            824,
        ),
        (
            "RasGetErrorStringW",
            "RasGetErrorStringW",
            &[N(600), Buf, N(512)],
            412,
            824,
        ),
        ("RasHangUpW", "RasHangUpW", &[N(0x1234)], 412, 824),
        (
            "RasDialW",
            "RasDialW",
            &[N(0), N(0), Buf, N(0), N(0), Count],
            1052,
            0,
        ),
        (
            "RasGetEntryDialParamsW",
            "RasGetEntryDialParamsW",
            &[N(0), Buf, Count],
            1052,
            0,
        ),
        (
            "RasSetEntryDialParamsW",
            "RasSetEntryDialParamsW",
            &[N(0), Buf, N(0)],
            1052,
            0,
        ),
        (
            "string cb 0",
            "RasGetErrorStringA",
            &[N(600), Buf, N(0)],
            FILL,
            0,
        ),
        (
            "string cb 1",
            "RasGetErrorStringA",
            &[N(600), Buf, N(1)],
            FILL,
            0,
        ),
        (
            "string cb 5",
            "RasGetErrorStringA",
            &[N(600), Buf, N(5)],
            FILL,
            0,
        ),
        (
            "string NULL",
            "RasGetErrorStringA",
            &[N(600), N(0), N(512)],
            FILL,
            0,
        ),
        (
            "string 9999",
            "RasGetErrorStringA",
            &[N(9999), Buf, N(512)],
            FILL,
            0,
        ),
        (
            "string of 599",
            "RasGetErrorStringA",
            &[N(599), Buf, N(512)],
            FILL,
            0,
        ),
        (
            "string from 600",
            "RasGetErrorStringA",
            &[N(600), Buf, N(512)],
            FILL,
            0,
        ),
        (
            "string from 751",
            "RasGetErrorStringA",
            &[N(751), Buf, N(512)],
            FILL,
            0,
        ),
        (
            "validate NULL",
            "RasValidateEntryNameA",
            &[N(0), N(0)],
            0,
            0,
        ),
        (
            "validate with a phone book",
            "RasValidateEntryNameA",
            &[S("C:\\NONE.PBK"), S("Home")],
            0,
            0,
        ),
        (
            "rename",
            "RasRenameEntryA",
            &[N(0), S("None"), S("Other")],
            0,
            0,
        ),
        (
            "rename NULL",
            "RasRenameEntryA",
            &[N(0), N(0), S("Other")],
            0,
            0,
        ),
        (
            "rename to NULL",
            "RasRenameEntryA",
            &[N(0), S("None"), N(0)],
            0,
            0,
        ),
        (
            "rename to ''",
            "RasRenameEntryA",
            &[N(0), S("None"), S("")],
            0,
            0,
        ),
        (
            "rename to 'a*b'",
            "RasRenameEntryA",
            &[N(0), S("None"), S("a*b")],
            0,
            0,
        ),
        ("delete", "RasDeleteEntryA", &[N(0), S("None")], 0, 0),
        ("delete NULL", "RasDeleteEntryA", &[N(0), N(0)], 0, 0),
        ("delete ''", "RasDeleteEntryA", &[N(0), S("")], 0, 0),
    ] {
        all.push(call(line, function, args, size, bytes));
    }
    for (line, function, args, size) in [
        (
            "get params",
            "RasGetEntryDialParamsA",
            &[N(0), Buf, Count][..],
            1052,
        ),
        (
            "get params dwSize 0",
            "RasGetEntryDialParamsA",
            &[N(0), Buf, Count],
            0,
        ),
        (
            "get params dwSize 1060",
            "RasGetEntryDialParamsA",
            &[N(0), Buf, Count],
            1060,
        ),
        (
            "get params NULL",
            "RasGetEntryDialParamsA",
            &[N(0), N(0), Count],
            1052,
        ),
        (
            "get params NULL flag",
            "RasGetEntryDialParamsA",
            &[N(0), Buf, N(0)],
            1052,
        ),
        (
            "set params",
            "RasSetEntryDialParamsA",
            &[N(0), Buf, N(0)],
            1052,
        ),
        (
            "set params remove",
            "RasSetEntryDialParamsA",
            &[N(0), Buf, N(1)],
            1052,
        ),
        (
            "set params dwSize 0",
            "RasSetEntryDialParamsA",
            &[N(0), Buf, N(0)],
            0,
        ),
        (
            "set params NULL",
            "RasSetEntryDialParamsA",
            &[N(0), N(0), N(0)],
            1052,
        ),
        (
            "dial NULL params",
            "RasDialA",
            &[N(0), N(0), N(0), N(0), N(0), Cb],
            1052,
        ),
        (
            "dial NULL connection",
            "RasDialA",
            &[N(0), N(0), Buf, N(0), N(0), N(0)],
            1052,
        ),
        (
            "dial dwSize 0",
            "RasDialA",
            &[N(0), N(0), Buf, N(0), N(0), Cb],
            0,
        ),
        (
            "dial connection not 0",
            "RasDialA",
            &[N(0), N(0), Buf, N(0), N(0), Cb],
            1052,
        ),
    ] {
        let bytes = if line == "dial connection not 0" {
            0x1234
        } else {
            0
        };
        let mut c = call(line, function, args, size, bytes);
        c.named = true;
        all.push(c);
    }
    for line in LOG.lines().filter(|l| l.starts_with("validate '")) {
        let name = &line[10..line.rfind('\'').unwrap()];
        let args = &[N(0), S(name)];
        all.push(call(
            &line[..name.len() + 11],
            "RasValidateEntryNameA",
            args,
            0,
            0,
        ));
    }
    all
}

/// The number after `field` in `line`, in base `radix`.
fn number(line: &str, field: &str, radix: u32) -> Option<u32> {
    let mut words = line.split_once(field)?.1.split_whitespace();
    u32::from_str_radix(words.next()?.trim_end_matches(','), radix).ok()
}

/// What the log's line for `call` says of the five dwords the test's
/// program writes: the result, the last error, the byte count, the count
/// and the buffer's first dword; None for what the line doesn't have.
fn expected(call: &Call) -> [Option<u32>; 5] {
    let start = format!("{}: ", call.line);
    let mut lines = LOG.lines().filter(|l| l.starts_with(&start));
    let line = lines
        .next()
        .unwrap_or_else(|| panic!("no line {start:?} in the log"));
    let connection = number(line, "connection ", 16);
    [
        number(line, &start, 10),
        // The first RasEnumDevicesA that Windows answers loads what it
        // needs, which leaves 0.
        number(line, " error ", 10).filter(|&e| e != 0),
        number(line, " cb ", 10).or(connection),
        number(line, " count ", 16),
        number(line, " size ", 16),
    ]
}

#[test]
fn rasapi32_answers_as_windows_98_with_nothing_to_dial() {
    let calls = calls();
    let mut functions: Vec<&str> = calls.iter().map(|c| c.function).collect();
    functions.sort_unstable();
    functions.dedup();
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let k32: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let ras: Vec<Imp> = functions.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &k32), ("RASAPI32.DLL", &ras)]);

    // The written count, the byte count, the count, the buffer, then five
    // dwords for each call.
    const BYTES: usize = 4;
    const COUNT: usize = 8;
    const BUFFER: usize = 16;
    const RESULTS: usize = BUFFER + 2048;
    let mut data = vec![0u8; RESULTS + calls.len() * 20];
    let out = put_str(&mut data, "C:\\OUT.BIN");
    let data_rva = b.next_rva();
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let args: Vec<Vec<i32>> = calls
        .iter()
        .map(|call| {
            let place = |arg: &Arg| match *arg {
                N(n) => n,
                Buf => at(BUFFER as u32),
                Cb => at(BYTES as u32),
                Count => at(COUNT as u32),
                S(s) => at(put_str(&mut data, s)),
            };
            call.args.iter().map(place).collect()
        })
        .collect();
    b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let f = |name: &str| {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[0][i] as u64)
    };

    let mut a = CodeAssembler::new(32).unwrap();
    for (i, (call, args)) in calls.iter().zip(&args).enumerate() {
        let result = at((RESULTS + i * 20) as u32);
        let name = if call.named {
            *b"None"
        } else {
            FILL.to_le_bytes()
        };
        for (offset, value) in [
            (BUFFER, call.size),
            (BUFFER + 4, u32::from_le_bytes(name)),
            (BUFFER + 8, 0),
            (BYTES, call.bytes),
            (COUNT, 0x77),
        ] {
            a.mov(dword_ptr(at(offset as u32)), value as i32).unwrap();
        }
        a.push(0x1234).unwrap();
        a.call(f("SetLastError")).unwrap();
        for &arg in args.iter().rev() {
            a.push(arg).unwrap();
        }
        let function = functions.iter().position(|n| *n == call.function).unwrap();
        a.call(dword_ptr(iat[1][function] as u64)).unwrap();
        a.mov(dword_ptr(result), eax).unwrap();
        a.call(f("GetLastError")).unwrap();
        a.mov(dword_ptr(result + 4), eax).unwrap();
        for (n, offset) in [BYTES, COUNT, BUFFER].into_iter().enumerate() {
            a.mov(eax, dword_ptr(at(offset as u32))).unwrap();
            a.mov(dword_ptr(result + 8 + 4 * n as i32), eax).unwrap();
        }
    }
    emit_write_and_exit(
        &mut a,
        &f,
        at(out),
        at(RESULTS as u32),
        at(0),
        calls.len() as i32 * 20,
    );
    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, drive) = run_program("rasapi32", b.build(), |_| {});
    let results = read_u32s(drive.join("OUT.BIN"));
    let wrong: Vec<_> = calls
        .iter()
        .zip(results.as_chunks::<5>().0)
        .filter_map(|(call, got)| {
            let want = expected(call);
            let same = want.iter().zip(got).all(|(w, g)| w.is_none_or(|w| w == *g));
            (!same).then(|| format!("{}\n    98: {want:x?}\n    here: {got:x?}", call.line))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let text = |line: &str| {
        let i = calls.iter().position(|c| c.line == line).unwrap();
        results[i * 5 + 4].to_le_bytes()
    };
    assert_eq!(text("string cb 0"), FILL.to_le_bytes());
    assert_eq!(text("string cb 1")[0], 0);
    assert!(text("string from 600").iter().all(u8::is_ascii_graphic));
    assert_eq!(text("string 9999"), FILL.to_le_bytes());
}
