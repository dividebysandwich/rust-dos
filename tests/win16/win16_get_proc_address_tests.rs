//! The 16-bit GetProcAddress, given names such as "#6" (#2540). What
//! they should give was measured on a copy of Windows 98 SE with the
//! probe in `data/get-proc-address`, in a library of its own (HASHDLL),
//! in VER and in KERNEL. Its library is the one HASH.DLL is made like:
//! ordinal 6 has no name, and 7 is NAMED7.

use crate::win16;

use rust_dos_ne as ne;
use win16::{CODE, Code, program};

/// KERNEL's ordinals.
const GET_MODULE_HANDLE: u16 = 47;
const GET_PROC_ADDRESS: u16 = 50;
const LOAD_LIBRARY: u16 = 95;

/// The exit code of a program whose module isn't there.
const NO_MODULE: u8 = 0xFF;
/// Added to the case's number: the ordinal it names isn't there.
const NO_ORDINAL: u8 = 0x80;

/// A name, and the ordinal whose address it should give (None: 0).
type Case = (&'static str, Option<u16>);

/// HASH.DLL: LibMain, which returns 1, and ordinals 6 (with no name) and
/// 7 (NAMED7), at addresses of their own.
fn hash_dll() -> Vec<u8> {
    let mut b = ne::Builder::new("HASH", ne::LIBMODULE);
    let text = b.segment(ne::SegmentSpec {
        // Three times: mov ax, 1 (or 6, or 7); retf.
        data: vec![
            0xB8, 0x01, 0x00, 0xCB, 0xB8, 0x06, 0x00, 0xCB, 0xB8, 0x07, 0x00, 0xCB,
        ],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    for (ordinal, offset) in [(6, 4), (7, 8)] {
        b.entry(
            ordinal,
            ne::Entry::Code {
                segment: text as u8,
                offset,
                flags: ne::ENTRY_EXPORTED,
                moveable: true,
            },
        );
    }
    b.export("NAMED7", 7, false);
    b.entry_point(text, 0);
    b.build()
}

/// Looks the names of `cases` up in `module`, which `find` (LoadLibrary
/// or GetModuleHandle) finds. Each has to give the same address as its
/// ordinal, passed as a number, or 0.
fn check(test: &str, find: u16, module: &str, cases: &[Case]) {
    assert!(cases.len() < NO_ORDINAL as usize - 1);
    let mut code = Code::new();
    let mut strings = vec![(code.here() + 2, module)];
    code.push_far(0).call("KERNEL", find);
    code.emit(&[0x3D, 0x20, 0x00, 0x73, 0x06, 0xB0, NO_MODULE]) // cmp ax, 32; jae; mov al, NO_MODULE
        .exit_al()
        .emit(&[0x8B, 0xF0]); // mov si, ax
    for (i, &(name, ordinal)) in cases.iter().enumerate() {
        let number = i as u8 + 1;
        if let Some(ordinal) = ordinal {
            code.emit(&[0x56]) // push si
                .push(0)
                .push(ordinal)
                .call("KERNEL", GET_PROC_ADDRESS)
                .emit(&[0x0B, 0xD2, 0x75, 0x06, 0xB0, NO_ORDINAL + number]) // or dx, dx; jnz; mov al
                .exit_al()
                .emit(&[0x52, 0x50]); // push dx; push ax
        }
        code.emit(&[0x56]); // push si
        strings.push((code.here() + 2, name));
        code.push_far(0).call("KERNEL", GET_PROC_ADDRESS);
        if ordinal.is_some() {
            code.emit(&[0x59, 0x5B]) // pop cx; pop bx
                .emit(&[0x3B, 0xC1, 0x75, 0x04]) // cmp ax, cx; jne the mov below
                .emit(&[0x3B, 0xD3]); // cmp dx, bx
        } else {
            code.emit(&[0x0B, 0xC2]); // or ax, dx
        }
        code.emit(&[0x74, 0x06, 0xB0, number]) // je past the exit; mov al, number
            .exit_al();
    }
    code.emit(&[0xB0, 0x00]).exit_al(); // mov al, 0
    for (at, string) in strings {
        let here = code.here();
        code.patch(at, here);
        code.emit(string.as_bytes()).emit(&[0]);
    }

    let (exit, log) = win16::run_with(test, program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("HASH.DLL"), hash_dll()).unwrap();
    });
    let failed = match exit {
        0 => return,
        NO_MODULE => format!("{module} isn't there"),
        n => match cases.get((n & !NO_ORDINAL) as usize - 1) {
            Some(case) if n & NO_ORDINAL != 0 => format!("no such ordinal: {case:?}"),
            Some(case) => format!("the wrong address: {case:?}"),
            None => "no case has this exit code".to_string(),
        },
    };
    panic!("exit code {exit}, {failed} in {module}\n{log}");
}

#[test]
fn a_hash_and_digits_are_an_ordinal() {
    // Zeros in front change nothing. A number over 65535 is taken modulo
    // 65536, so 65542 (65536 + 6) and 4294967302 (2^32 + 6) are 6.
    check(
        "get_proc_address_hash",
        LOAD_LIBRARY,
        "HASH.DLL",
        &[
            ("#6", Some(6)),
            ("#7", Some(7)),
            ("#06", Some(6)),
            ("#0006", Some(6)),
            ("#65542", Some(6)),
            ("#4294967302", Some(6)),
        ],
    );
}

#[test]
fn a_hash_and_digits_are_a_built_in_librarys_ordinal() {
    // The three names that Carmen Sandiego USA looks up.
    check(
        "get_proc_address_hash_ver",
        LOAD_LIBRARY,
        "VER.DLL",
        &[("#6", Some(6)), ("#7", Some(7)), ("#11", Some(11))],
    );
}

#[test]
fn a_hash_and_digits_are_an_ordinal_of_kernel() {
    check(
        "get_proc_address_hash_kernel",
        GET_MODULE_HANDLE,
        "KERNEL",
        &[("#3", Some(3)), ("#6", Some(6))],
    );
}

#[test]
fn other_names_with_a_hash_give_0() {
    // Anything but digits after the #, no digits, and ordinals that the
    // library doesn't have (65536 is 0).
    check(
        "get_proc_address_not_hash",
        LOAD_LIBRARY,
        "HASH.DLL",
        &[
            ("# 6", None),
            (" #6", None),
            ("#6 ", None),
            ("#6x", None),
            ("#x6", None),
            ("#0x6", None),
            ("#+6", None),
            ("#-6", None),
            ("##6", None),
            ("#", None),
            ("#0", None),
            ("#00", None),
            ("#3", None),
            ("#11", None),
            ("#250", None),
            ("#999", None),
            ("#65535", None),
            ("#65536", None),
            ("6", None),
            ("", None),
        ],
    );
}

#[test]
fn plain_names_give_their_functions() {
    // The control: names with no #, in the same three modules.
    check(
        "get_proc_address_names",
        LOAD_LIBRARY,
        "HASH.DLL",
        &[
            ("NAMED7", Some(7)),
            ("named7", Some(7)),
            ("ANON6", None),
            ("NoSuchName", None),
        ],
    );
    check(
        "get_proc_address_names_ver",
        LOAD_LIBRARY,
        "VER.DLL",
        &[
            ("GetFileVersionInfoSize", Some(6)),
            ("VERQUERYVALUE", Some(11)),
            ("NoSuchName", None),
        ],
    );
    check(
        "get_proc_address_names_kernel",
        GET_MODULE_HANDLE,
        "KERNEL",
        &[("GetVersion", Some(3)), ("NoSuchName", None)],
    );
}
