//! OleRun queries the controlling unknown for IRunnableObject and
//! calls Run with a null binding context before releasing the returned
//! interface. Compare against the Windows 98 SE probe in
//! data/win98-ole-run.

use iced_x86::BlockEncoderOptions;
use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
const QI_RESULT: i32 = 0;
const RUN_RESULT: i32 = 4;
const CALLS: i32 = 8;
const UNKNOWN: i32 = 16;
const RUNNABLE: i32 = 20;
const UNK_TABLE: i32 = 32;
const RUN_TABLE: i32 = 48;
const AFTER_RUN_TABLE: i32 = 80;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_FAIL: i32 = 0x8000_4005_u32 as i32;
const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;

#[test]
fn ole_run_calls_runnable_object_and_releases_it() {
    let path = std::env::temp_dir().join(format!("rust-dos-ole-run-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("OLERUN.EXE"), program().unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("OLERUN.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert!(!cpu.bus.win32.active());
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            assert_eq!(result, 0, "OleRun probe failed (scenario or argument)");
            return;
        }
    }
    panic!("OLE probe did not exit");
}

fn program() -> Result<Vec<u8>, IcedError> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = b.imports(&[
        ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
        ("OLE32.DLL", &[Imp::Name("OleRun")]),
    ]);
    let data = b.section(
        ".data",
        &[0; 112],
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let data = (BASE + data) as i32;
    let rva = b.next_rva();
    let code = BASE + rva;
    let exit = dword_ptr(iat[0][0] as u64);
    let ole_run = dword_ptr(iat[1][0] as u64);
    let mem = |offset| dword_ptr((data + offset) as u64);

    let mut a = CodeAssembler::new(32)?;
    let mut query = a.create_label();
    let mut run = a.create_label();
    let mut release = a.create_label();
    let mut bad_arg = a.create_label();
    let mut query_done = a.create_label();
    a.set_label(&mut query)?;
    a.cmp(dword_ptr(esp + 4), data + UNKNOWN)?;
    a.jne(bad_arg)?;
    a.cmp(mem(CALLS), 0)?;
    a.jne(bad_arg)?;
    a.mov(eax, dword_ptr(esp + 8))?;
    for (offset, value) in [(0, 0x126), (4, 0), (8, 0xC0), (12, 0x4600_0000)] {
        a.cmp(dword_ptr(eax + offset), value)?;
        a.jne(bad_arg)?;
    }
    a.mov(mem(CALLS), 1)?;
    a.mov(eax, mem(QI_RESULT))?;
    a.test(eax, eax)?;
    a.js(query_done)?;
    a.mov(edx, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(edx), data + RUNNABLE)?;
    a.set_label(&mut query_done)?;
    a.ret_1(12)?;

    a.set_label(&mut run)?;
    a.cmp(dword_ptr(esp + 4), data + RUNNABLE)?;
    a.jne(bad_arg)?;
    a.cmp(dword_ptr(esp + 8), 0)?;
    a.jne(bad_arg)?;
    a.cmp(mem(CALLS), 1)?;
    a.jne(bad_arg)?;
    // Release must use the interface's vtable after Run returns.
    a.mov(mem(RUNNABLE), data + AFTER_RUN_TABLE)?;
    a.mov(mem(CALLS), 12)?;
    a.mov(eax, mem(RUN_RESULT))?;
    a.ret_1(8)?;

    a.set_label(&mut release)?;
    a.cmp(dword_ptr(esp + 4), data + RUNNABLE)?;
    a.jne(bad_arg)?;
    a.cmp(mem(CALLS), 12)?;
    a.jne(bad_arg)?;
    a.mov(mem(CALLS), 123)?;
    a.mov(eax, 17)?;
    a.ret_1(4)?;

    a.set_label(&mut bad_arg)?;
    a.push(9)?;
    a.call(exit)?;
    a.int3()?;
    let callbacks = a.assemble_options(
        code as u64,
        BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
    )?;
    let entry_offset = callbacks.inner.code_buffer.len() as u32;

    let mut a = CodeAssembler::new(32)?;
    let mut fail = a.create_label();
    for (table, slot, label) in [
        (UNK_TABLE, 0, query),
        (UNK_TABLE, 1, bad_arg),
        (UNK_TABLE, 2, release),
    ] {
        a.mov(mem(table + slot * 4), callbacks.label_ip(&label)? as i32)?;
    }
    for (table, release) in [(RUN_TABLE, bad_arg), (AFTER_RUN_TABLE, release)] {
        let slots = [query, bad_arg, release, bad_arg, run, bad_arg, bad_arg, bad_arg];
        for (slot, label) in slots.into_iter().enumerate() {
            a.mov(
                mem(table + slot as i32 * 4),
                callbacks.label_ip(&label)? as i32,
            )?;
        }
    }
    a.mov(mem(UNKNOWN), data + UNK_TABLE)?;
    for (i, (qi_result, run_result, expected, calls)) in [
        (0, 0, 0, 123),
        (0, 1, 1, 123),
        (0, E_FAIL, E_FAIL, 123),
        (E_NOINTERFACE, E_FAIL, 0, 1),
        (E_FAIL, E_FAIL, 0, 1),
    ]
    .into_iter()
    .enumerate()
    {
        a.mov(ebx, (i + 1) as u32)?;
        a.mov(mem(QI_RESULT), qi_result)?;
        a.mov(mem(RUN_RESULT), run_result)?;
        a.mov(mem(CALLS), 0)?;
        a.mov(mem(RUNNABLE), data + RUN_TABLE)?;
        a.push(data + UNKNOWN)?;
        a.call(ole_run)?;
        a.cmp(eax, expected)?;
        a.jne(fail)?;
        a.cmp(mem(CALLS), calls)?;
        a.jne(fail)?;
    }
    a.mov(ebx, 6)?;
    a.push(0)?;
    a.call(ole_run)?;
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
