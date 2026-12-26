//! A machine for unit tests that need a process with memory of its own.

use crate::cpu::Cpu;
use crate::exec::{NoHook, run_batch};
use rust_dos_pe::{self as pe, Builder};

const BASE: u32 = 0x40_0000;

/// A machine in a Win32 program that only spins, its memory reached as a
/// call of the program's reaches it. `test` names the test's folder.
pub(crate) fn spinning(test: &str) -> Box<Cpu> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let code = b.section(".text", &[0xEB, 0xFE], flags);
    b.entry(code);
    let dir = crate::test_dir::path(test);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("T.EXE"), b.build()).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(Default::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && cpu.eip() == BASE + code {
            enter(&mut cpu);
            return cpu;
        }
    }
    panic!("the program didn't start, at {:X}", cpu.eip());
}

/// Reach memory through the program's page tables, as a call does.
pub(crate) fn enter(cpu: &mut Cpu) {
    cpu.bus.guest_paging = Some(cpu.guest_paging(true));
}
