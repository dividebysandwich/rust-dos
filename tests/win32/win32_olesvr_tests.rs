//! OLESVR32.DLL, the OLE 1 server library, with no client: registering a
//! server and its documents, blocking and unblocking the server, and
//! revoking them, with the Release callbacks that revoking makes.
//! QuickTime 2.1's QTOLE32.DLL imports these functions (#2430).
//!
//! The results are those a probe of ours measured on Windows 98 SE,
//! booted in rust-dos: OleQueryServerVersion gives 1001h; a class that
//! isn't in the registry gives OLE_ERROR_CLASS (20) and leaves the handle
//! alone; registering a class twice gives two handles; a second
//! OleBlockServer gives OLE_ERROR_SERVER_BLOCKED (47); OleUnblockServer
//! with no waiting request gives OLE_OK and writes 0 to its flag; handle 0
//! gives OLE_ERROR_HANDLE (18) in all eight functions that take one;
//! OleRevokeServerDoc calls the document's Release and then the server's,
//! and OleRevokeServer the server's again, inside the calls; and a
//! revoked document's handle gives 18. The probe's source and its output
//! are in `data/win98-olesvr`. A class whose key has no
//! `protocol\StdFileEditing\server` gives 20 too
//! (fixtures/probe-win16-olesvr, class32.c).

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const OLE_OK: i32 = 0;
const OLE_ERROR_HANDLE: i32 = 18;
const OLE_ERROR_CLASS: i32 = 20;
const OLE_ERROR_SERVER_BLOCKED: i32 = 47;

const HKEY_CLASSES_ROOT: i32 = 0x8000_0000_u32 as i32;
const REG_SZ: i32 = 1;

const IMPORTS: &[(&str, &[&str])] = &[
    ("KERNEL32.DLL", &["ExitProcess"]),
    ("ADVAPI32.DLL", &["RegSetValueA"]),
    (
        "OLESVR32.DLL",
        &[
            "OleRegisterServer",
            "OleRevokeServer",
            "OleBlockServer",
            "OleUnblockServer",
            "OleRegisterServerDoc",
            "OleRevokeServerDoc",
            "OleRenameServerDoc",
            "OleRevertServerDoc",
            "OleSavedServerDoc",
            "OleQueryServerVersion",
        ],
    ),
];

/// The data's layout: the registered class's name, a class with a key
/// but no server in the registry, two document names, the registry value's text, the server
/// and document structures (each only a pointer to its table of
/// callbacks), the two tables, handles, the flag of OleUnblockServer, and
/// the log the Release callbacks write: 'S' for the server's, 'D' for the
/// document's.
const CLASS: u32 = 0;
const NO_CLASS: u32 = 0x20;
const DOC_NAME: u32 = 0x40;
const OTHER_NAME: u32 = 0x60;
const TEXT: u32 = 0x80;
const SERVER: u32 = 0x90;
const DOCUMENT: u32 = 0x94;
const SERVER_TABLE: u32 = 0xA0;
const DOCUMENT_TABLE: u32 = 0xC0;
const HANDLE: u32 = 0xE0;
const HANDLE2: u32 = 0xE4;
const DOC_HANDLE: u32 = 0xE8;
const FLAG: u32 = 0xEC;
const COUNT: u32 = 0xF0;
const LOG: u32 = 0x100;
/// The key that names the class's server.
const SERVER_KEY: u32 = 0x120;

/// Release is the sixth callback of both tables.
const RELEASE: u32 = 5 * 4;

struct Layout {
    data: u32,
    iat: Vec<Vec<u32>>,
}

impl Layout {
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    fn mem(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + offset) as u64)
    }

    fn f(&self, name: &str) -> AsmMemoryOperand {
        for (dll, (_, names)) in IMPORTS.iter().enumerate() {
            if let Some(i) = names.iter().position(|n| *n == name) {
                return dword_ptr(self.iat[dll][i] as u64);
            }
        }
        panic!("{name} isn't imported");
    }
}

fn data() -> Vec<u8> {
    let mut data = vec![0u8; 0x160];
    for (at, text) in [
        (CLASS, &b"RdOleTest"[..]),
        (NO_CLASS, b"RdOleNoServer"),
        (DOC_NAME, b"one.doc"),
        (OTHER_NAME, b"two.doc"),
        (TEXT, b"x"),
        (SERVER_KEY, b"RdOleTest\\protocol\\StdFileEditing\\server"),
    ] {
        let at = at as usize;
        data[at..at + text.len()].copy_from_slice(text);
    }
    data
}

/// A console program with `IMPORTS`: its code registers the class
/// RdOleTest, points the server and the document at their tables, with
/// Release callbacks that log, then runs what `f` makes. Its exit code is
/// EBX, which `f` sets.
fn program(f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let imports: Vec<(&str, Vec<Imp>)> = IMPORTS
        .iter()
        .map(|(dll, names)| (*dll, names.iter().map(|n| Imp::Name(n)).collect()))
        .collect();
    let refs: Vec<(&str, &[Imp])> = imports.iter().map(|(d, n)| (*d, &n[..])).collect();
    let iat = b.imports(&refs);
    let data_rva = b.section(
        ".data",
        &data(),
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let l = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    // The Release callbacks first, each 32 bytes from the section's start:
    // the server's at 0, the document's at 20h. The program starts after
    // them.
    let mut callbacks = Vec::new();
    for &letter in b"SD" {
        let mut a = CodeAssembler::new(32).unwrap();
        a.mov(eax, l.mem(COUNT)).unwrap();
        a.mov(byte_ptr(eax + l.at(LOG)), letter as u32).unwrap();
        a.inc(l.mem(COUNT)).unwrap();
        a.xor(eax, eax).unwrap();
        a.ret_1(4).unwrap();
        let mut code = a.assemble(0).unwrap();
        assert!(code.len() <= 0x20);
        code.resize(0x20, 0xCC);
        callbacks.extend(code);
    }
    let release = BASE + code_rva;
    let mut a = CodeAssembler::new(32).unwrap();
    (|| -> Result<(), IcedError> {
        for key in [SERVER_KEY, NO_CLASS] {
            call(
                &mut a,
                &l,
                "RegSetValueA",
                &[HKEY_CLASSES_ROOT, l.at(key), REG_SZ, l.at(TEXT), 1],
            )?;
        }
        a.mov(l.mem(SERVER), l.at(SERVER_TABLE))?;
        a.mov(l.mem(DOCUMENT), l.at(DOCUMENT_TABLE))?;
        a.mov(l.mem(SERVER_TABLE + RELEASE), release as i32)?;
        a.mov(l.mem(DOCUMENT_TABLE + RELEASE), (release + 0x20) as i32)?;
        a.xor(ebx, ebx)?;
        f(&mut a, &l)?;
        a.push(ebx)?;
        a.call(l.f("ExitProcess"))?;
        a.int3()
    })()
    .unwrap();
    let start = callbacks.len() as u32;
    let mut code = callbacks;
    code.extend(a.assemble((release + start) as u64).unwrap());
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva + start);
    b.build()
}

/// Calls `name` with `args`, the first pushed last.
fn call(a: &mut CodeAssembler, l: &Layout, name: &str, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(l.f(name))
}

/// Sets bit `bit` of EBX when the last comparison found them equal.
fn bit_if_equal(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    a.sete(al)?;
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

/// Calls `name` and sets bit `bit` of EBX if it returned `expected`.
fn expect(
    a: &mut CodeAssembler,
    l: &Layout,
    name: &str,
    args: &[i32],
    expected: i32,
    bit: u32,
) -> Result<(), IcedError> {
    call(a, l, name, args)?;
    a.cmp(eax, expected)?;
    bit_if_equal(a, bit)
}

/// Clears bit `bit` of EBX unless the last comparison found them equal.
fn and_equal(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    a.setne(al)?;
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.not(eax)?;
    a.and(ebx, eax)
}

fn register_server(
    a: &mut CodeAssembler,
    l: &Layout,
    class: u32,
    handle: u32,
) -> Result<(), IcedError> {
    call(
        a,
        l,
        "OleRegisterServer",
        &[l.at(class), l.at(SERVER), l.at(handle), BASE as i32, 0],
    )
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_olesvr").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// Runs `exe` with the built-in Windows to its end: its exit code.
fn run(test: &str, exe: Vec<u8>) -> u8 {
    let mut cpu = Cpu::new(scratch(test, &[("T.EXE", exe)]));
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

/// Bit 0: OleQueryServerVersion gives 1001h. Bit 1: a class without a
/// server in the registry gives 20 and leaves the handle. Bits 2 and 3: a registered
/// class gives OLE_OK twice, with two handles. Bits 4 and 5: the first
/// OleBlockServer gives OLE_OK, the second 47. Bits 6 and 7:
/// OleUnblockServer gives OLE_OK and writes 0 to its flag, after the
/// blocks and again with no block.
#[test]
fn a_server_registers_blocks_and_unblocks() {
    let exe = program(|a, l| {
        expect(a, l, "OleQueryServerVersion", &[], 0x1001, 0)?;
        a.mov(l.mem(HANDLE), 0x1234)?;
        register_server(a, l, NO_CLASS, HANDLE)?;
        a.cmp(eax, OLE_ERROR_CLASS)?;
        bit_if_equal(a, 1)?;
        a.cmp(l.mem(HANDLE), 0x1234)?;
        and_equal(a, 1)?;

        register_server(a, l, CLASS, HANDLE)?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 2)?;
        a.cmp(l.mem(HANDLE), 0x1234)?;
        a.setne(al)?;
        a.cmp(l.mem(HANDLE), 0)?;
        a.setne(cl)?;
        a.and(al, cl)?;
        a.cmp(al, 1)?;
        and_equal(a, 2)?;
        register_server(a, l, CLASS, HANDLE2)?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 3)?;
        a.mov(eax, l.mem(HANDLE2))?;
        a.cmp(eax, l.mem(HANDLE))?;
        a.setne(al)?;
        a.cmp(l.mem(HANDLE2), 0)?;
        a.setne(cl)?;
        a.and(al, cl)?;
        a.cmp(al, 1)?;
        and_equal(a, 3)?;

        a.mov(esi, l.mem(HANDLE))?;
        a.push(esi)?;
        a.call(l.f("OleBlockServer"))?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 4)?;
        a.push(esi)?;
        a.call(l.f("OleBlockServer"))?;
        a.cmp(eax, OLE_ERROR_SERVER_BLOCKED)?;
        bit_if_equal(a, 5)?;
        for bit in [6, 7] {
            a.mov(l.mem(FLAG), 0x55)?;
            a.push(l.at(FLAG))?;
            a.push(esi)?;
            a.call(l.f("OleUnblockServer"))?;
            a.cmp(eax, OLE_OK)?;
            bit_if_equal(a, bit)?;
            a.cmp(l.mem(FLAG), 0)?;
            and_equal(a, bit)?;
        }
        Ok(())
    });
    let code = run("register", exe);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// Handle 0 gives OLE_ERROR_HANDLE (18) in each of the eight functions
/// that take a handle, one bit each. OleUnblockServer leaves its flag as
/// it was, and OleRegisterServerDoc its handle.
#[test]
fn handle_0_gives_ole_error_handle() {
    let exe = program(|a, l| {
        expect(a, l, "OleRevokeServer", &[0], OLE_ERROR_HANDLE, 0)?;
        expect(a, l, "OleBlockServer", &[0], OLE_ERROR_HANDLE, 1)?;
        a.mov(l.mem(FLAG), 0x55)?;
        expect(
            a,
            l,
            "OleUnblockServer",
            &[0, l.at(FLAG)],
            OLE_ERROR_HANDLE,
            2,
        )?;
        a.cmp(l.mem(FLAG), 0x55)?;
        and_equal(a, 2)?;
        a.mov(l.mem(DOC_HANDLE), 0x1234)?;
        let args = [0, l.at(DOC_NAME), l.at(DOCUMENT), l.at(DOC_HANDLE)];
        expect(a, l, "OleRegisterServerDoc", &args, OLE_ERROR_HANDLE, 3)?;
        a.cmp(l.mem(DOC_HANDLE), 0x1234)?;
        and_equal(a, 3)?;
        expect(a, l, "OleRevokeServerDoc", &[0], OLE_ERROR_HANDLE, 4)?;
        expect(a, l, "OleSavedServerDoc", &[0], OLE_ERROR_HANDLE, 5)?;
        expect(a, l, "OleRevertServerDoc", &[0], OLE_ERROR_HANDLE, 6)?;
        let args = [0, l.at(OTHER_NAME)];
        expect(a, l, "OleRenameServerDoc", &args, OLE_ERROR_HANDLE, 7)
    });
    let code = run("handle_0", exe);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// Bit 0: OleRegisterServerDoc gives OLE_OK and a handle. Bit 1: save,
/// rename and revert give OLE_OK, and call no Release. Bits 2 and 3:
/// OleRevokeServerDoc gives OLE_OK, after the document's Release and then
/// the server's. Bits 4 and 5: OleRevokeServer gives OLE_OK, after the
/// server's Release again. Bit 6: the revoked document's handle gives 18
/// in the four document functions.
#[test]
fn revoking_a_document_and_then_its_server_releases_them() {
    let exe = program(|a, l| {
        register_server(a, l, CLASS, HANDLE)?;
        a.mov(esi, l.mem(HANDLE))?;
        a.push(l.at(DOC_HANDLE))?;
        a.push(l.at(DOCUMENT))?;
        a.push(l.at(DOC_NAME))?;
        a.push(esi)?;
        a.call(l.f("OleRegisterServerDoc"))?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 0)?;
        a.mov(edi, l.mem(DOC_HANDLE))?;
        a.cmp(edi, 0)?;
        a.setne(al)?;
        a.cmp(al, 1)?;
        and_equal(a, 0)?;

        a.or(ebx, 1 << 1)?;
        for name in ["OleSavedServerDoc", "OleRevertServerDoc"] {
            a.push(edi)?;
            a.call(l.f(name))?;
            a.cmp(eax, OLE_OK)?;
            and_equal(a, 1)?;
        }
        a.push(l.at(OTHER_NAME))?;
        a.push(edi)?;
        a.call(l.f("OleRenameServerDoc"))?;
        a.cmp(eax, OLE_OK)?;
        and_equal(a, 1)?;
        a.cmp(l.mem(COUNT), 0)?;
        and_equal(a, 1)?;

        a.push(edi)?;
        a.call(l.f("OleRevokeServerDoc"))?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 2)?;
        a.cmp(l.mem(LOG), 0x5344)?; // "DS"
        bit_if_equal(a, 3)?;
        a.push(esi)?;
        a.call(l.f("OleRevokeServer"))?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 4)?;
        a.cmp(l.mem(LOG), 0x0053_5344)?; // "DSS"
        bit_if_equal(a, 5)?;

        a.or(ebx, 1 << 6)?;
        for name in [
            "OleSavedServerDoc",
            "OleRevertServerDoc",
            "OleRevokeServerDoc",
        ] {
            a.push(edi)?;
            a.call(l.f(name))?;
            a.cmp(eax, OLE_ERROR_HANDLE)?;
            and_equal(a, 6)?;
        }
        a.push(l.at(OTHER_NAME))?;
        a.push(edi)?;
        a.call(l.f("OleRenameServerDoc"))?;
        a.cmp(eax, OLE_ERROR_HANDLE)?;
        and_equal(a, 6)
    });
    let code = run("documents", exe);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// OleRevokeServer with a document still registered gives OLE_OK (bit 0),
/// after the document's Release and then the server's (bit 1).
#[test]
fn revoking_a_server_releases_its_documents_first() {
    let exe = program(|a, l| {
        register_server(a, l, CLASS, HANDLE)?;
        a.mov(esi, l.mem(HANDLE))?;
        a.push(l.at(DOC_HANDLE))?;
        a.push(l.at(DOCUMENT))?;
        a.push(l.at(DOC_NAME))?;
        a.push(esi)?;
        a.call(l.f("OleRegisterServerDoc"))?;
        a.push(esi)?;
        a.call(l.f("OleRevokeServer"))?;
        a.cmp(eax, OLE_OK)?;
        bit_if_equal(a, 0)?;
        a.cmp(l.mem(LOG), 0x5344)?; // "DS"
        bit_if_equal(a, 1)
    });
    let code = run("revoke_server", exe);
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}
