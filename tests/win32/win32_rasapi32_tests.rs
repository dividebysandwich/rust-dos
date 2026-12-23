//! RASAPI32 against the log of `fixtures/probe-rasapi32` on Windows 98 SE
//! with Dial-Up Networking installed and nothing to dial.
//!
//! Dominant Species asks it whether an Internet connection is open, and
//! didn't start without the DLL.

use crate::win32_remove_directory_tests::{emit_write_and_exit, put_str, read_u32s, run_program};
use iced_x86::code_asm::*;
use rust_dos_pe::{self as pe, Builder, Imp};

const BASE: u32 = 0x40_0000;
const LOGS: [&str; 2] = [
    include_str!("../../fixtures/probe-rasapi32/results-win98se.txt"),
    include_str!("../../fixtures/probe-rasapi32/results-more-win98se.txt"),
];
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

/// An argument: a number, the probe's buffer, a place later in it, its
/// byte count, its count, the byte count of a device's data, or a string.
#[derive(Clone, Copy)]
enum Arg {
    N(i32),
    Buf,
    Later,
    Cb,
    Count,
    DeviceCb,
    S(&'static str),
}
use Arg::{Buf, Cb, Count, DeviceCb, Later, N, S};

/// One call of the logs: the start of its line, the function and its
/// arguments, the buffer's first dword, and the byte count.
struct Call {
    line: String,
    function: &'static str,
    args: Vec<Arg>,
    size: u32,
    bytes: u32,
    /// Put "None", an entry's name, after the size.
    named: bool,
    /// The byte count of a device's data.
    device: u32,
    /// Only the result is that of the line, which is another call's.
    result_only: bool,
}

fn call(line: &str, function: &'static str, args: &[Arg], size: u32, bytes: u32) -> Call {
    Call {
        line: line.to_string(),
        function,
        args: args.to_vec(),
        size,
        bytes,
        named: false,
        device: 512,
        result_only: false,
    }
}

/// The calls of the logs that a program can make without a fault: those
/// with an address for a pointer that can't be read are left out.
fn calls() -> Vec<Call> {
    let mut all = Vec::new();
    let mut last = Vec::new();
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
    // The sizes that aren't refused, which the log has in one line for each
    // function.
    for (function, args, sizes) in [
        ("RasGetConnectStatusA", &[N(0x1234), Buf][..], [60, 64]),
        ("RasDialA", &[N(0), N(0), Buf, N(0), N(0), Cb], [736, 1052]),
    ] {
        for size in sizes {
            let answer = match function {
                "RasDialA" => "dial connection not 0",
                _ => "hang up 1234",
            };
            let mut c = call(answer, function, args, size, 0x1234);
            c.result_only = true;
            c.named = true;
            all.push(c);
        }
    }
    // The second probe's: every call that Windows answered.
    for (what, function, size) in [
        ("connections", "RasEnumConnectionsA", 412),
        ("entries", entries, 264),
        ("devices", "RasEnumDevicesA", 152),
    ] {
        for bytes in 1..5 {
            let args: &[Arg] = if function == entries {
                &usual
            } else {
                &[Buf, Cb, Count]
            };
            let line = format!("{what} sized, cb {bytes}");
            all.push(call(&line, function, args, size, bytes));
        }
    }
    for (shown, name) in [
        ("NULL", N(0)),
        ("", S("")),
        ("None", S("None")),
        ("a*b", S("a*b")),
        ("  ", S("  ")),
    ] {
        let mut add = |what: &str, entry, bytes, device, device_cb, size, room| {
            let line = format!("properties '{shown}' {what}");
            let args = [N(0), name, entry, bytes, device, device_cb];
            all.push(call(&line, "RasGetEntryPropertiesA", &args, size, room));
        };
        add("ask", N(0), Cb, N(0), DeviceCb, 0, 0);
        add("ask 4096", N(0), Cb, N(0), DeviceCb, 0, 4096);
        for room in [0, 1767, 1768] {
            add(&format!("cb {room}"), Buf, Cb, N(0), DeviceCb, 1768, room);
        }
        add("device buffer", Buf, Cb, Later, DeviceCb, 1768, 1768);
        add("no device cb", Buf, Cb, N(0), N(0), 1768, 1768);
        add("NULL cb", Buf, N(0), N(0), DeviceCb, 1768, 1768);
        for size in [0, 4, 1764, 1768, 1772, 2088] {
            let what = format!("dwSize {size}");
            add(&what, Buf, Cb, N(0), DeviceCb, size, 4096);
        }
    }
    for (line, function, book, size, bytes, device, device_cb) in [
        (
            "without the A, '' ask",
            "RasGetEntryProperties",
            N(0),
            0,
            0,
            512,
            DeviceCb,
        ),
        (
            "properties named book",
            "RasGetEntryPropertiesA",
            S("C:\\NONE.PBK"),
            1768,
            1768,
            512,
            DeviceCb,
        ),
        (
            "properties '' cb 1767, no device cb",
            "RasGetEntryPropertiesA",
            N(0),
            1768,
            1767,
            512,
            N(0),
        ),
        (
            "properties '' dwSize 0 cb 1767",
            "RasGetEntryPropertiesA",
            N(0),
            0,
            1767,
            512,
            DeviceCb,
        ),
        (
            "properties '' no device buffer, 0 bytes",
            "RasGetEntryPropertiesA",
            N(0),
            1768,
            1768,
            0,
            DeviceCb,
        ),
        // The last call: the test looks at what it leaves in the buffer.
        (
            "properties '' cb 4096, no device cb",
            "RasGetEntryPropertiesA",
            N(0),
            1768,
            4096,
            512,
            N(0),
        ),
    ] {
        let mut c = call(
            line,
            function,
            &[book, S(""), Buf, Cb, N(0), device_cb],
            size,
            bytes,
        );
        c.device = device;
        last.push(c);
    }
    for line in LOGS[0].lines().filter(|l| l.starts_with("validate '")) {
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
    // The names that the log gives by their length or in one line. These
    // three functions have a second name, without the A.
    for (line, name) in [
        ("validate 256", "x".repeat(256)),
        ("validate 257", "x".repeat(257)),
        ("validate 299", "x".repeat(299)),
        ("validate ''", "\t".to_string()),
        ("validate ''", "a\tb".to_string()),
    ] {
        let args = &[N(0), S(name.leak())];
        all.push(call(line, "RasValidateEntryName", args, 0, 0));
    }
    let (old, new) = (S("None"), S("Other"));
    all.push(call("rename", "RasRenameEntry", &[N(0), old, new], 0, 0));
    all.push(call("delete", "RasDeleteEntry", &[N(0), old], 0, 0));
    let devices = &[Buf, Cb, Count];
    for (size, line) in [
        (152, "RasEnumDevicesA cb 152"),
        (0, "devices dwSize 0 cb 152"),
    ] {
        all.push(call(line, "RasEnumDevices", devices, size, 152));
    }
    all.extend(last);
    all
}

/// The number after the word `field` in `answer`, in base `radix`.
fn number(answer: &str, field: &str, radix: u32) -> Option<u32> {
    let mut words = answer.split_whitespace();
    words.find(|word| *word == field)?;
    let digits = words.next().unwrap().trim_end_matches(',');
    Some(u32::from_str_radix(digits, radix).unwrap_or_else(|_| panic!("{answer:?}, {field}")))
}

/// What the log's line for `call` says of the dwords that the test's
/// program writes: the result, the last error, the byte count, the count,
/// the buffer's first dword and the byte count of a device's data; None for
/// what the line doesn't have.
fn expected(call: &Call) -> [Option<u32>; 6] {
    let start = format!("{}: ", call.line);
    let answer = LOGS
        .iter()
        .flat_map(|log| log.lines())
        .find_map(|line| line.strip_prefix(&start))
        .unwrap_or_else(|| panic!("no line {start:?} in the logs"));
    let result = answer.split([' ', ',']).next().unwrap().parse().unwrap();
    if call.result_only {
        return [Some(result), None, None, None, None, None];
    }
    // "device cb" is the last field with this name.
    let (answer, device) = match answer.split_once(" device cb ") {
        Some((answer, rest)) => (format!("{answer} {rest}"), rest.split(' ').next()),
        None => (answer.to_string(), None),
    };
    // The first RasEnumDevicesA that Windows answers loads what it needs,
    // which leaves 0.
    let first = matches!(
        call.line.as_str(),
        "RasEnumDevicesA dwSize 152" | "devices sized, cb 1"
    );
    [
        Some(result),
        number(&answer, "error", 10).filter(|_| !first),
        number(&answer, "cb", 10).or(number(&answer, "connection", 16)),
        number(&answer, "count", 16),
        number(&answer, "size", 16),
        device.map(|bytes| bytes.parse().unwrap()),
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

    // The written count, the byte count, the count, the device's byte
    // count, the buffer, then for each call the dwords of `expected` and
    // what it left on the stack.
    const BYTES: usize = 4;
    const COUNT: usize = 8;
    const DEVICE: usize = 12;
    const BUFFER: usize = 16;
    const LATER: usize = BUFFER + 2560;
    const RESULTS: usize = BUFFER + 4096;
    const EACH: usize = 7;
    let mut data = vec![0u8; RESULTS + calls.len() * EACH * 4];
    let out = put_str(&mut data, "C:\\OUT.BIN");
    let data_rva = b.next_rva();
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let args: Vec<Vec<i32>> = calls
        .iter()
        .map(|call| {
            let place = |arg: &Arg| match *arg {
                N(n) => n,
                Buf => at(BUFFER as u32),
                Later => at(LATER as u32),
                Cb => at(BYTES as u32),
                DeviceCb => at(DEVICE as u32),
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
        let result = at((RESULTS + i * EACH * 4) as u32);
        let name = if call.named {
            *b"None"
        } else {
            FILL.to_le_bytes()
        };
        a.mov(edi, at(BUFFER as u32)).unwrap();
        a.mov(ecx, 1024).unwrap();
        a.mov(eax, FILL as i32).unwrap();
        a.rep().stosd().unwrap();
        for (offset, value) in [
            (BUFFER, call.size),
            (BUFFER + 4, u32::from_le_bytes(name)),
            (BUFFER + 8, 0),
            (BYTES, call.bytes),
            (COUNT, 0x77),
            (DEVICE, call.device),
        ] {
            a.mov(dword_ptr(at(offset as u32)), value as i32).unwrap();
        }
        a.push(0x1234).unwrap();
        a.call(f("SetLastError")).unwrap();
        a.mov(ebx, esp).unwrap();
        for &arg in args.iter().rev() {
            a.push(arg).unwrap();
        }
        let function = functions.iter().position(|n| *n == call.function).unwrap();
        a.call(dword_ptr(iat[1][function] as u64)).unwrap();
        a.mov(dword_ptr(result), eax).unwrap();
        a.sub(ebx, esp).unwrap();
        a.mov(dword_ptr(result + 24), ebx).unwrap();
        a.add(esp, ebx).unwrap();
        a.call(f("GetLastError")).unwrap();
        a.mov(dword_ptr(result + 4), eax).unwrap();
        for (n, offset) in [BYTES, COUNT, BUFFER, DEVICE].into_iter().enumerate() {
            a.mov(eax, dword_ptr(at(offset as u32))).unwrap();
            a.mov(dword_ptr(result + 8 + 4 * n as i32), eax).unwrap();
        }
    }
    emit_write_and_exit(
        &mut a,
        &f,
        at(out),
        at(BUFFER as u32),
        at(0),
        (RESULTS - BUFFER + calls.len() * EACH * 4) as i32,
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
    let written = read_u32s(drive.join("OUT.BIN"));
    let (buffer, results) = written.split_at((RESULTS - BUFFER) / 4);
    let wrong: Vec<_> = calls
        .iter()
        .zip(results.as_chunks::<EACH>().0)
        .filter_map(|(call, got)| {
            let want = expected(call);
            let same = want.iter().zip(got).all(|(w, g)| w.is_none_or(|w| w == *g)) && got[6] == 0;
            (!same).then(|| format!("{}\n    98: {want:x?}\n    here: {got:x?}", call.line))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let text = |line: &str| {
        let i = calls.iter().position(|c| c.line == line).unwrap();
        results[i * EACH + 4].to_le_bytes()
    };
    assert_eq!(text("string cb 0"), FILL.to_le_bytes());
    assert_eq!(text("string cb 1")[0], 0);
    assert!(text("string from 600").iter().all(u8::is_ascii_graphic));
    assert_eq!(text("string 9999"), FILL.to_le_bytes());
    // What the last call says a new entry starts with: the dwords that
    // aren't 0, and nothing after the structure.
    let mut entry = LOGS[1].lines().skip_while(|l| !l.starts_with("defaults: "));
    assert_eq!(entry.next(), Some("defaults: 0"));
    let mut want = vec![0; 442];
    for line in entry.map_while(|l| l.strip_prefix("  +")) {
        let (at, value) = line.split_once(' ').unwrap();
        want[at.parse::<usize>().unwrap() / 4] = u32::from_str_radix(value, 16).unwrap();
    }
    assert_eq!(buffer[..442], want);
    assert!(buffer[442..].iter().all(|&dword| dword == FILL));
}
