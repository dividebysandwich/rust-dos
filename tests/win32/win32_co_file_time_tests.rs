//! CoFileTimeNow writes the time now, in UTC, as a FILETIME, with or
//! without CoInitialize: between what GetSystemTimeAsFileTime gives
//! before and after it. A null pointer gets E_INVALIDARG. Compare
//! against the Windows 98 SE probe in
//! fixtures/probe-win32-co-file-time-now.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
// FILETIMEs in the data: before, the one CoFileTimeNow writes, after.
const BEFORE: i32 = 0;
const NOW: i32 = 8;
const AFTER: i32 = 16;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;

#[test]
fn co_file_time_now_writes_the_system_time() {
    let path = std::env::temp_dir().join(format!("rust-dos-co-file-time-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("COFILE.EXE"), program().unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("COFILE.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            // A call of a function the built-in Windows doesn't have
            // ends the program with FF.
            assert_eq!(result, 0, "CoFileTimeNow probe failed at check {result}");
            return;
        }
    }
    panic!("the program didn't end");
}

fn program() -> Result<Vec<u8>, IcedError> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = b.imports(&[
        (
            "KERNEL32.DLL",
            &[
                Imp::Name("ExitProcess"),
                Imp::Name("GetSystemTimeAsFileTime"),
            ],
        ),
        (
            "OLE32.DLL",
            &[Imp::Name("CoFileTimeNow"), Imp::Name("CoInitialize")],
        ),
    ]);
    let data = b.section(
        ".data",
        &[0; 32],
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let data = (BASE + data) as i32;
    let rva = b.next_rva();
    let exit = dword_ptr(iat[0][0] as u64);
    let system_time = dword_ptr(iat[0][1] as u64);
    let co_file_time_now = dword_ptr(iat[1][0] as u64);
    let co_initialize = dword_ptr(iat[1][1] as u64);
    let low = |offset: i32| dword_ptr((data + offset) as u64);
    let high = |offset: i32| dword_ptr((data + offset + 4) as u64);

    let mut a = CodeAssembler::new(32)?;
    let mut fail = a.create_label();
    // Twice: without CoInitialize, then with it. EBX numbers the check
    // that failed.
    for round in 0..2 {
        if round == 1 {
            a.push(0)?;
            a.call(co_initialize)?;
        }
        let check = 1 + 3 * round;
        a.mov(low(NOW), 0xA5A5_A5A5_u32 as i32)?;
        a.mov(high(NOW), 0xA5A5_A5A5_u32 as i32)?;
        a.push(data + BEFORE)?;
        a.call(system_time)?;
        a.push(data + NOW)?;
        a.call(co_file_time_now)?;
        a.mov(ebx, check)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.push(data + AFTER)?;
        a.call(system_time)?;
        // before <= now and now <= after, as 64-bit numbers.
        for (check, (x, y)) in [(check + 1, (BEFORE, NOW)), (check + 2, (NOW, AFTER))] {
            let mut ok = a.create_label();
            a.mov(ebx, check)?;
            a.mov(eax, low(x))?;
            a.mov(edx, high(x))?;
            a.sub(eax, low(y))?;
            a.sbb(edx, high(y))?;
            // x - y <= 0: negative, or zero.
            a.js(ok)?;
            a.or(eax, edx)?;
            a.jne(fail)?;
            a.set_label(&mut ok)?;
        }
    }
    // A null pointer: E_INVALIDARG, check 7.
    a.push(0)?;
    a.call(co_file_time_now)?;
    a.mov(ebx, 7)?;
    a.cmp(eax, E_INVALIDARG)?;
    a.jne(fail)?;
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(exit)?;
    a.int3()?;
    let code = a.assemble((BASE + rva) as u64)?;
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    Ok(b.build())
}
