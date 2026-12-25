//! Files on a CD aren't checked for sharing, and a handle of one tells
//! that it is read-only, as Windows 98 SE does
//! (fixtures/probe-cd-change, cdmore.c).

use crate::win32_remove_directory_tests::{put_str, read_u32s, run_program};
use iced_x86::code_asm::*;
use rust_dos_pe::{self as pe, Builder, Imp};

const BASE: u32 = 0x40_0000;
const KERNEL32: &[&str] = &[
    "CreateFileA",
    "GetFileInformationByHandle",
    "WriteFile",
    "CloseHandle",
    "ExitProcess",
];

#[test]
fn a_file_on_a_cd_opens_again_while_it_is_open_for_one_alone() {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let imports: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &imports)]).concat();
    // 0: what WriteFile wrote; 10h: the results; 40h: the file's
    // information.
    let mut data = vec![0u8; 0x80];
    let out = put_str(&mut data, "C:\\OUT.BIN");
    let on_cd = put_str(&mut data, "D:\\HELLO.TXT");
    let on_disk = put_str(&mut data, "C:\\HELLO.TXT");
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
    let open = |a: &mut CodeAssembler, name: u32, access: i32, share: i32, how: i32| {
        for arg in [0, 0, how, 0, share, access, at(name)] {
            a.push(arg).unwrap();
        }
        a.call(f("CreateFileA")).unwrap();
    };

    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    // Each file is opened with no sharing, then again: the second handle
    // is INVALID_HANDLE_VALUE if it is refused.
    for (i, name) in [on_cd, on_disk].into_iter().enumerate() {
        open(&mut a, name, i32::MIN, 0, 3);
        if name == on_cd {
            a.push(at(0x40)).unwrap();
            a.push(eax).unwrap();
            a.call(f("GetFileInformationByHandle")).unwrap();
            a.mov(eax, dword_ptr(at(0x40))).unwrap();
            a.mov(dword_ptr(at(0x18)), eax).unwrap();
        }
        open(&mut a, name, i32::MIN, 1, 3);
        a.xor(ecx, ecx).unwrap();
        a.cmp(eax, -1).unwrap();
        a.setne(cl).unwrap();
        a.mov(dword_ptr(at(0x10 + 4 * i as u32)), ecx).unwrap();
    }
    open(&mut a, out, 0x4000_0000, 0, 2);
    a.mov(esi, eax).unwrap();
    for arg in [0, at(0), 12, at(0x10)] {
        a.push(arg).unwrap();
    }
    a.push(esi).unwrap();
    a.call(f("WriteFile")).unwrap();
    a.push(esi).unwrap();
    a.call(f("CloseHandle")).unwrap();
    a.push(0).unwrap();
    a.call(f("ExitProcess")).unwrap();
    a.int3().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, base) = run_program("cd_sharing", b.build(), |base| {
        std::fs::write(base.join("HELLO.TXT"), b"hello").unwrap();
    });
    // The CD's file opened again, the hard disk's didn't; attributes.
    assert_eq!(read_u32s(base.join("OUT.BIN")), [1, 0, 1]);
}
