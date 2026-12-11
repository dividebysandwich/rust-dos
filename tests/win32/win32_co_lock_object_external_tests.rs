//! CoLockObjectExternal: a strong lock on an object, which COM holds
//! with a reference of its own while the object has locks, and tells the
//! object of through IExternalConnection. Spearhead's mission editor
//! calls it as it starts.

use iced_x86::BlockEncoderOptions;
use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
/// The object's references, its strong connections, the last
/// ReleaseConnection's fLastReleaseCloses, and its two interfaces.
const REFS: i32 = 0;
const STRONG: i32 = 4;
const LAST: i32 = 8;
const UNKNOWN: i32 = 16;
const CONNECTION: i32 = 20;
const UNK_TABLE: i32 = 32;
const CONN_TABLE: i32 = 48;
/// The cookie and the class of its registration as an active object.
const COOKIE: i32 = 68;
const CLSID: i32 = 72;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;

#[test]
fn locks_hold_the_object_and_tell_its_external_connection() {
    let path = std::env::temp_dir().join(format!("rust-dos-co-lock-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("COLOCK.EXE"), program().unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("COLOCK.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert!(!cpu.bus.win32.active());
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            assert_eq!(
                result, 0,
                "CoLockObjectExternal probe failed at check {result}"
            );
            return;
        }
    }
    panic!("CoLockObjectExternal probe did not exit");
}

fn program() -> Result<Vec<u8>, IcedError> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = b.imports(&[
        ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
        (
            "OLE32.DLL",
            &[
                Imp::Name("CoInitialize"),
                Imp::Name("CoLockObjectExternal"),
                Imp::Name("CoDisconnectObject"),
            ],
        ),
        (
            "OLEAUT32.DLL",
            &[
                Imp::Name("RegisterActiveObject"),
                Imp::Name("RevokeActiveObject"),
            ],
        ),
    ]);
    let data = b.section(
        ".data",
        &[0; 96],
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let data = (BASE + data) as i32;
    let rva = b.next_rva();
    let code = BASE + rva;
    let exit = dword_ptr(iat[0][0] as u64);
    let co_initialize = dword_ptr(iat[1][0] as u64);
    let lock = dword_ptr(iat[1][1] as u64);
    let disconnect = dword_ptr(iat[1][2] as u64);
    let register_active = dword_ptr(iat[2][0] as u64);
    let revoke_active = dword_ptr(iat[2][1] as u64);
    let mem = |offset| dword_ptr((data + offset) as u64);

    // The object's methods. Both interfaces share its reference count.
    let mut a = CodeAssembler::new(32)?;
    let mut query = a.create_label();
    let mut add_ref = a.create_label();
    let mut release = a.create_label();
    let mut add_connection = a.create_label();
    let mut release_connection = a.create_label();
    let mut bad_arg = a.create_label();
    let mut no_interface = a.create_label();

    // QueryInterface(this, iid, out): IExternalConnection, with a
    // reference, or E_NOINTERFACE.
    a.set_label(&mut query)?;
    a.mov(eax, dword_ptr(esp + 8))?;
    for (offset, value) in [(0, 0x19), (4, 0), (8, 0xC0), (12, 0x4600_0000)] {
        a.cmp(dword_ptr(eax + offset), value)?;
        a.jne(no_interface)?;
    }
    a.mov(edx, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(edx), data + CONNECTION)?;
    a.inc(mem(REFS))?;
    a.xor(eax, eax)?;
    a.ret_1(12)?;
    a.set_label(&mut no_interface)?;
    a.mov(edx, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(edx), 0)?;
    a.mov(eax, E_NOINTERFACE)?;
    a.ret_1(12)?;

    a.set_label(&mut add_ref)?;
    a.inc(mem(REFS))?;
    a.mov(eax, mem(REFS))?;
    a.ret_1(4)?;

    a.set_label(&mut release)?;
    a.dec(mem(REFS))?;
    a.mov(eax, mem(REFS))?;
    a.ret_1(4)?;

    // AddConnection(this, EXTCONN_STRONG, 0).
    a.set_label(&mut add_connection)?;
    a.cmp(dword_ptr(esp + 4), data + CONNECTION)?;
    a.jne(bad_arg)?;
    a.cmp(dword_ptr(esp + 8), 1)?;
    a.jne(bad_arg)?;
    a.cmp(dword_ptr(esp + 12), 0)?;
    a.jne(bad_arg)?;
    a.inc(mem(STRONG))?;
    a.mov(eax, mem(STRONG))?;
    a.ret_1(12)?;

    // ReleaseConnection(this, EXTCONN_STRONG, 0, last).
    a.set_label(&mut release_connection)?;
    a.cmp(dword_ptr(esp + 4), data + CONNECTION)?;
    a.jne(bad_arg)?;
    a.cmp(dword_ptr(esp + 8), 1)?;
    a.jne(bad_arg)?;
    a.cmp(dword_ptr(esp + 12), 0)?;
    a.jne(bad_arg)?;
    a.mov(eax, dword_ptr(esp + 16))?;
    a.mov(mem(LAST), eax)?;
    a.dec(mem(STRONG))?;
    a.mov(eax, mem(STRONG))?;
    a.ret_1(16)?;

    a.set_label(&mut bad_arg)?;
    a.push(99)?;
    a.call(exit)?;
    a.int3()?;
    let callbacks = a.assemble_options(
        code as u64,
        BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
    )?;
    let entry_offset = callbacks.inner.code_buffer.len() as u32;

    let mut a = CodeAssembler::new(32)?;
    let mut fail = a.create_label();
    for (slot, label) in [query, add_ref, release].into_iter().enumerate() {
        a.mov(
            mem(UNK_TABLE + slot as i32 * 4),
            callbacks.label_ip(&label)? as i32,
        )?;
    }
    let conn = [query, add_ref, release, add_connection, release_connection];
    for (slot, label) in conn.into_iter().enumerate() {
        a.mov(
            mem(CONN_TABLE + slot as i32 * 4),
            callbacks.label_ip(&label)? as i32,
        )?;
    }
    a.mov(mem(UNKNOWN), data + UNK_TABLE)?;
    a.mov(mem(CONNECTION), data + CONN_TABLE)?;
    a.mov(mem(LAST), -1)?;
    a.push(0)?;
    a.call(co_initialize)?;

    // An unlock without a lock leaves the references of the object's
    // other holders, here the Running Object Table's, as they are.
    a.mov(ebx, 30)?;
    a.push(data + COOKIE)?;
    a.push(0)?;
    a.push(data + CLSID)?;
    a.push(data + UNKNOWN)?;
    a.call(register_active)?;
    a.cmp(eax, 0)?;
    a.jne(fail)?;
    a.cmp(mem(REFS), 1)?;
    a.jne(fail)?;
    a.mov(ebx, 31)?;
    a.push(1)?;
    a.push(0)?;
    a.push(data + UNKNOWN)?;
    a.call(lock)?;
    a.cmp(eax, 0)?;
    a.jne(fail)?;
    a.cmp(mem(REFS), 1)?;
    a.jne(fail)?;
    a.cmp(mem(STRONG), 0)?;
    a.jne(fail)?;
    a.cmp(mem(LAST), -1)?;
    a.jne(fail)?;
    a.mov(ebx, 32)?;
    a.push(0)?;
    a.push(mem(COOKIE))?;
    a.call(revoke_active)?;
    a.cmp(eax, 0)?;
    a.jne(fail)?;
    a.cmp(mem(REFS), 0)?;
    a.jne(fail)?;

    // (object, lock, last unlock releases, result, references, strong
    // connections, last ReleaseConnection's flag) for each call.
    let none = -1;
    let steps = [
        // The first lock adds COM's reference; the second doesn't.
        (UNKNOWN, 1, 1, 0, 1, 1, none),
        (UNKNOWN, 1, 1, 0, 1, 2, none),
        (UNKNOWN, 0, 1, 0, 1, 1, 1),
        // The last unlock with fLastUnlockReleases releases it.
        (UNKNOWN, 0, 1, 0, 0, 0, 1),
        // An unlock without a lock does nothing.
        (UNKNOWN, 0, 1, 0, 0, 0, 1),
        // Without fLastUnlockReleases the object stays held, with the
        // reference that serves the next lock, whose last unlock
        // releases it...
        (UNKNOWN, 1, 0, 0, 1, 1, 1),
        (UNKNOWN, 0, 0, 0, 1, 0, 0),
        (UNKNOWN, 1, 1, 0, 1, 1, 0),
        (UNKNOWN, 1, 1, 0, 1, 2, 0),
        (UNKNOWN, 0, 1, 0, 1, 1, 1),
        (UNKNOWN, 0, 1, 0, 0, 0, 1),
        // ...or CoDisconnectObject lets it go.
        (UNKNOWN, 1, 0, 0, 1, 1, 1),
        (UNKNOWN, 0, 0, 0, 1, 0, 0),
    ];
    for (i, (object, locks, releases, result, refs, strong, last)) in steps.into_iter().enumerate()
    {
        a.mov(ebx, (i + 1) as u32)?;
        a.push(releases)?;
        a.push(locks)?;
        a.push(data + object)?;
        a.call(lock)?;
        a.cmp(eax, result)?;
        a.jne(fail)?;
        a.cmp(mem(REFS), refs)?;
        a.jne(fail)?;
        a.cmp(mem(STRONG), strong)?;
        a.jne(fail)?;
        a.cmp(mem(LAST), last)?;
        a.jne(fail)?;
    }
    a.mov(ebx, 20)?;
    a.push(0)?;
    a.push(data + UNKNOWN)?;
    a.call(disconnect)?;
    a.cmp(eax, 0)?;
    a.jne(fail)?;
    a.cmp(mem(REFS), 0)?;
    a.jne(fail)?;
    a.mov(ebx, 21)?;
    a.push(1)?;
    a.push(1)?;
    a.push(0)?;
    a.call(lock)?;
    a.cmp(eax, E_INVALIDARG)?;
    a.jne(fail)?;
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(exit)?;
    a.int3()?;
    let mut bytes = callbacks.inner.code_buffer;
    bytes.extend(a.assemble((code + entry_offset) as u64)?);
    b.section(
        ".text",
        &bytes,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva + entry_offset);
    Ok(b.build())
}
