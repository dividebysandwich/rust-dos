use rust_dos::cpu::{Cpu, SHELL_SEGMENT};
use rust_dos::dos_data;
use rust_dos::exec::{self, ExecHook};
use rust_dos::shell;
use std::fs;
use std::path::PathBuf;

/// Fresh directory with the given files under target/.
fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_ivt").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

fn ivt(cpu: &Cpu, vector: usize) -> (u16, u16) {
    (cpu.bus.read_16(vector * 4 + 2), cpu.bus.read_16(vector * 4))
}

/// INT 3, INT 1 and INT 4, then AX = 1234h and HLT.
const INTS: &[u8] = &[0xCC, 0xCD, 0x01, 0xCD, 0x04, 0xB8, 0x34, 0x12, 0xF4];

/// Step `cpu` until it reaches a HLT in the program at `psp`.
fn run_to_hlt(cpu: &mut Cpu, psp: u16) {
    for _ in 0..1000 {
        let at = cpu.get_physical_addr(cpu.cs(), cpu.ip());
        if cpu.cs() == psp && cpu.bus.read_8(at) == 0xF4 {
            return;
        }
        cpu.step();
    }
    panic!("no HLT reached; at {:04X}:{:04X}", cpu.cs(), cpu.ip());
}

#[test]
fn int_1_3_and_4_point_at_an_iret_in_segment_0070_as_in_ms_dos() {
    // MS-DOS's IO.SYS points INT 1, 3 and 4 at an IRET in its own
    // segment, 0070h. Maelstrom takes the word at 0000:000E, INT 3's
    // segment, as the flags of a button it has no pointer to, and skips
    // calling it only when bit 4 is set, as it is in 0070h and not in the
    // BIOS's F000h.
    let base = scratch("dos_iret", &[("INTS.COM", INTS)]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    for vector in [0x01, 0x03, 0x04] {
        let (segment, offset) = ivt(&cpu, vector);
        assert_eq!(segment, SHELL_SEGMENT, "INT {vector:02X}h");
        assert_eq!(
            cpu.bus.read_8(cpu.get_physical_addr(segment, offset)),
            0xCF,
            "INT {vector:02X}h"
        );
    }
    assert_ne!(cpu.bus.read_16(0x0E) & 0x10, 0);

    // A program's INT 3, INT 1 and INT 4 come straight back.
    assert!(cpu.load_executable("INTS.COM", None));
    let psp = cpu.current_psp;
    run_to_hlt(&mut cpu, psp);
    assert_eq!(cpu.ax(), 0x1234);
}

#[test]
fn int_0_points_into_doss_data_segment_as_in_ms_dos() {
    // MS-DOS 6.22 and Windows 98 SE's DOS have their INT 00h handler in
    // DOS's data segment with DOS=HIGH (fixtures/probe-dos-int0-vector).
    // Jungle Jack takes the dword at 0000:0000 as a signed time when
    // Escape ends its intro, and crashes where it is negative, as with the
    // BIOS's F000h.
    //
    // XOR CX, CX; DIV CX; HLT, as a .COM and an .EXE.
    const DIV: &[u8] = &[0x31, 0xC9, 0xF7, 0xF1, 0xF4];
    let files: [(&str, &[u8]); 2] = [("DIV.COM", DIV), ("DIVX.EXE", &exe(DIV))];
    let mut cpu = Cpu::new(scratch("int_0", &files));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    for (name, _) in files {
        run_to_prompt(&mut cpu);
        assert!(cpu.load_executable(name, None));
        assert_eq!(ivt(&cpu, 0).0, dos_data::SEGMENT, "{name}");
        assert!((cpu.bus.read_32(0) as i32) > 0, "{name}");
        // The handler ends the program: it doesn't reach the HLT. From row
        // 10, column 5, the message is on a line of its own, as MS-DOS
        // 6.22's is.
        cpu.bus.write_16(0x450, 0x0A05);
        run_to_prompt(&mut cpu);
        assert_eq!(screen(&cpu).find("Divide overflow"), Some(11 * 80), "{name}");
        rust_dos::video::print_string(&mut cpu, &"\r\n".repeat(25));
        assert!(!screen(&cpu).contains("Divide overflow"));
    }
}

/// The characters of the text screen.
fn screen(cpu: &Cpu) -> String {
    (0..80 * 25)
        .map(|i| cpu.bus.read_8(0xB8000 + i * 2) as char)
        .collect()
}

/// Where the shell was each time it took a command line to run.
struct ShellAt(Vec<(u16, u16)>);

impl ExecHook for ShellAt {
    fn before_exec(&mut self, _cpu: &Cpu, _phys_ip: usize, _ram: &[u8]) -> bool {
        false
    }

    fn before_shell(&mut self, cpu: &Cpu) -> bool {
        self.0.push((cpu.cs(), cpu.ip()));
        false
    }
}

#[test]
fn a_handler_at_the_iret_is_not_the_shell() {
    // A resident program's handler can reach the IRET while the shell
    // waits at its prompt: an INT 3 or INTO in a timer hook, or code
    // traced with TF. It runs in the shell's segment, but the shell must
    // not take a batch line there: the line would run inside the handler,
    // which would never return or send its EOI.
    let base = scratch("not_the_shell", &[]);
    let mut cpu = Cpu::new(base);
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    let at_shell = (cpu.cs(), cpu.ip());
    // The handler, INT 3 and IRET, entered as an interrupt would be
    // before the shell's first instruction.
    let handler = 0x9000;
    cpu.bus.write_8(handler * 16, 0xCC);
    cpu.bus.write_8(handler * 16 + 1, 0xCF);
    cpu.push(cpu.flags16());
    cpu.push(at_shell.0);
    cpu.push(at_shell.1);
    cpu.set_cs(handler as u16);
    cpu.set_ip(0);
    cpu.queue_batch_lines(["REM"]);

    cpu.step();
    assert_eq!((cpu.cs(), cpu.ip()), (SHELL_SEGMENT, shell::labels().int_iret));
    assert!(!cpu.in_shell_code());
    assert!(!cpu.at_shell_prompt());
    assert!(!cpu.shell_idle());

    // The line waits until the handler has returned to the shell.
    let mut hook = ShellAt(Vec::new());
    cpu.bus.start_batch(cpu.bus.clock.icount + 100);
    exec::run_batch(&mut cpu, &mut hook, true);
    assert_eq!(hook.0.first(), Some(&at_shell));
}

#[test]
fn the_iret_is_there_before_the_shell_loads() {
    // The BIOS puts it there as it sets the vectors up, for a program
    // that runs on a machine whose shell hasn't loaded yet.
    let base = scratch("before_shell", &[]);
    let cpu = Cpu::new(base);
    let (segment, offset) = ivt(&cpu, 0x03);
    assert_eq!(segment, SHELL_SEGMENT);
    assert_eq!(cpu.bus.read_8(cpu.get_physical_addr(segment, offset)), 0xCF);
}

/// `INTS` in an .EXE.
fn ints_exe() -> Vec<u8> {
    exe(INTS)
}

/// An .EXE of the code `code`.
fn exe(code: &[u8]) -> Vec<u8> {
    let mut exe = vec![0u8; 0x20];
    exe[0..2].copy_from_slice(b"MZ");
    exe[2..4].copy_from_slice(&(0x20 + code.len() as u16).to_le_bytes());
    exe[4..6].copy_from_slice(&1u16.to_le_bytes());
    exe[8..10].copy_from_slice(&2u16.to_le_bytes()); // header paragraphs
    exe[10..12].copy_from_slice(&0x10u16.to_le_bytes()); // minimum allocation
    exe[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes()); // maximum
    exe[16..18].copy_from_slice(&0x100u16.to_le_bytes()); // SP
    exe.extend_from_slice(code);
    exe
}

#[test]
fn an_exe_from_the_shell_starts_with_the_iret_in_place() {
    // Starting an .EXE from the prompt or a batch file once cleared the
    // memory below the first MCB, with the IRET that INT 1, 3 and 4 point
    // at: James Bond: The Stealth Affair hung on an INT 3. The program's
    // INT 3, INT 1 and INT 4 come straight back.
    let exe = ints_exe();
    let base = scratch("exe_iret", &[("INTS.EXE", &exe)]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    let offset = shell::labels().int_iret;
    let at = cpu.get_physical_addr(SHELL_SEGMENT, offset);
    assert_eq!(cpu.bus.read_8(at), 0xCF);

    assert!(cpu.load_executable("INTS.EXE", None));
    for vector in [0x01, 0x03, 0x04] {
        assert_eq!(
            ivt(&cpu, vector),
            (SHELL_SEGMENT, offset),
            "INT {vector:02X}h"
        );
    }
    assert_eq!(cpu.bus.read_8(at), 0xCF, "after the program load");

    // Through INT 3, INT 1 and INT 4 to the HLT, wherever the .EXE
    // entry segment sits.
    let mut reached = false;
    for _ in 0..1000 {
        let here = cpu.get_physical_addr(cpu.cs(), cpu.ip());
        if cpu.bus.read_8(here) == 0xF4 {
            reached = true;
            break;
        }
        cpu.step();
    }
    assert!(
        reached,
        "no HLT reached; at {:04X}:{:04X}",
        cpu.cs(),
        cpu.ip()
    );
    assert_eq!(cpu.ax(), 0x1234);
}

/// Run `cpu` until the shell waits at its prompt again.
fn run_to_prompt(cpu: &mut Cpu) {
    for _ in 0..100 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        exec::run_batch(cpu, &mut exec::NoHook, false);
        if cpu.shell_idle() {
            return;
        }
    }
    panic!("no prompt; at {:04X}:{:04X}", cpu.cs(), cpu.ip());
}

/// Where the test leaves marks: at 0600h, which DOS has no use for, in the
/// first drive's parameter block, and in the XMS driver's entry, which
/// resident programs may hook.
fn marks() -> [usize; 3] {
    let entry = dos_data::address(dos_data::XMS_ENTRY);
    [0x600, dos_data::address(dos_data::dpb(2)) + 0x18, entry + 2]
}

#[test]
fn a_programs_start_and_end_leave_what_is_below_the_first_mcb() {
    // MS-DOS 6.22 clears none of it and keeps the mark at 0600h
    // (fixtures/probe-dos-load-memory), for a .COM and an .EXE:
    // MOV AX, 4C00h; INT 21h.
    const END: &[u8] = &[0xB8, 0x00, 0x4C, 0xCD, 0x21];
    let files: [(&str, &[u8]); 2] = [("END.COM", END), ("ENDX.EXE", &exe(END))];
    let base = scratch("low_memory", &files);
    let mut cpu = Cpu::new(base);
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    run_to_prompt(&mut cpu);
    for (name, _) in files {
        for at in marks() {
            cpu.bus.write_8(at, 0x5A);
        }
        assert!(cpu.load_executable(name, None));
        for at in marks() {
            assert_eq!(cpu.bus.read_8(at), 0x5A, "{at:05X} as {name} starts");
        }
        run_to_prompt(&mut cpu);
        for at in marks() {
            assert_eq!(cpu.bus.read_8(at), 0x5A, "{at:05X} after {name}");
        }
    }
}

#[test]
fn a_program_finds_the_free_memory_as_it_was() {
    // MS-DOS 6.22 and Windows 98 SE clear none of it, neither above the
    // program nor behind the image in its own segment. They write its PSP,
    // with zeros at 42h to 4Fh from the prompt.
    const END: &[u8] = &[0xB8, 0x00, 0x4C, 0xCD, 0x21];
    let files: [(&str, &[u8]); 2] = [("END.COM", END), ("ENDX.EXE", &exe(END))];
    let mut cpu = Cpu::new(scratch("free_memory", &files));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    run_to_prompt(&mut cpu);
    assert!(cpu.load_executable("END.COM", None));
    let psp = cpu.current_psp as usize * 16;
    run_to_prompt(&mut cpu);
    let kept = [psp + 0x8000, 0x60000];
    for (name, _) in files {
        for at in kept.into_iter().chain(psp + 0x42..psp + 0x50) {
            cpu.bus.write_8(at, 0x5A);
        }
        assert!(cpu.load_executable(name, None));
        assert_eq!(cpu.current_psp as usize * 16, psp);
        for at in kept {
            assert_eq!(cpu.bus.read_8(at), 0x5A, "{at:05X} as {name} starts");
        }
        for at in psp + 0x42..psp + 0x50 {
            assert_eq!(cpu.bus.read_8(at), 0, "{at:05X} as {name} starts");
        }
        if name == "END.COM" {
            let stack = cpu.get_physical_addr(cpu.ss(), cpu.sp());
            assert_eq!(cpu.bus.read_16(stack), 0);
        }
        run_to_prompt(&mut cpu);
        assert_eq!(cpu.bus.read_8(0x60000), 0x5A, "after {name}");
    }
}

#[test]
fn dos_starts_over_after_a_program_that_was_stopped() {
    // A program stopped in the middle may leave DOS's memory in any state.
    let base = scratch("stopped", &[("INTS.EXE", &ints_exe())]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    let nul = dos_data::address(dos_data::NUL_DEVICE);
    let (first_mcb, device) = (
        cpu.bus.read_16(dos_data::address(dos_data::SYSVARS) - 2),
        cpu.bus.read_32(nul),
    );
    assert!(cpu.load_executable("INTS.EXE", None));
    // The debugger's count may miss a program, as after a state was loaded
    // in a child: DOS starts over even so.
    cpu.programs.running = 0;
    for at in 0x500..first_mcb as usize * 16 {
        cpu.bus.write_8(at, 0x5A);
    }
    cpu.load_shell();
    assert_eq!(cpu.bus.read_32(nul), device);
    assert_eq!(cpu.bus.read_8(0x600), 0);
    assert!(cpu.load_executable("INTS.EXE", None));
    let (segment, offset) = ivt(&cpu, 0x03);
    assert_eq!(cpu.bus.read_8(cpu.get_physical_addr(segment, offset)), 0xCF);
}

#[test]
fn a_state_with_the_shells_code_cleared_gets_it_back() {
    // As older builds saved one in an .EXE that the shell started.
    let base = scratch("old_state", &[("INTS.EXE", &ints_exe())]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("INTS.EXE", None));
    let at = cpu.get_physical_addr(SHELL_SEGMENT, shell::labels().int_iret);
    let code = shell::get_shell_code();
    for i in 0..code.len() {
        cpu.bus.write_8(SHELL_SEGMENT as usize * 16 + 0x100 + i, 0);
    }
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(cpu.bus.read_8(at), 0xCF);
}

#[test]
fn a_state_without_the_drivers_low_code_gets_it_at_the_prompt() {
    // Builds before the XMS and mouse drivers' code and DOS's INT 00h
    // handler moved to low memory saved states with zeros there, and INT 1,
    // 3 and 4 at the BIOS's IRET. The program in the state hooked INT 33h
    // and INT 00h, and ends without giving them back: the prompt points the
    // vectors at the handlers in low memory.
    // MOV AX, 4C00h; INT 21h.
    let end = exe(&[0xB8, 0x00, 0x4C, 0xCD, 0x21]);
    let base = scratch("old_drivers", &[("ENDX.EXE", &end)]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("ENDX.EXE", None));
    let (mouse, xms, divide) = (
        dos_data::address(dos_data::MOUSE_ENTRY),
        dos_data::address(dos_data::XMS_ENTRY),
        dos_data::address(dos_data::DIVIDE_ENTRY),
    );
    let (handler, entry) = (cpu.bus.read_32(mouse), cpu.bus.read_32(xms));
    let overflow = cpu.bus.read_32(divide);
    assert!(handler != 0 && entry != 0 && overflow != 0);
    cpu.bus.write_32(mouse, 0);
    cpu.bus.write_32(xms, 0);
    cpu.bus.write_32(divide, 0);
    for vector in [1, 3, 4] {
        let rom = 0xF000_0000 | rust_dos::bios::IRET_HANDLER as u32;
        cpu.bus.write_32(vector * 4, rom);
    }
    cpu.bus.write_32(0x33 * 4, 0x5000_0000);
    cpu.bus.write_32(0, 0x5000_0000);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    // The program's memory isn't touched while it runs.
    assert_eq!(cpu.bus.read_32(mouse), 0);
    run_to_prompt(&mut cpu);
    assert_eq!(cpu.bus.read_32(0x33 * 4), rust_dos::mouse::vector());
    assert_eq!(cpu.bus.read_32(mouse), handler);
    assert_eq!(cpu.bus.read_32(xms), entry);
    assert_eq!(cpu.bus.read_32(0), rust_dos::interrupts::int00::vector());
    assert_eq!(cpu.bus.read_32(divide), overflow);
}

#[test]
fn a_divide_overflow_leaves_doss_memory_alone() {
    // XOR CX, CX; DIV CX: DOS ends the program.
    let base = scratch("divide", &[("DIV.COM", &[0x31, 0xC9, 0xF7, 0xF1])]);
    let mut cpu = Cpu::new(base);
    cpu.load_shell();
    assert!(cpu.load_executable("DIV.COM", None));
    cpu.bus.write_8(0x600, 0x5A);
    run_to_prompt(&mut cpu);
    assert_eq!(cpu.bus.read_8(0x600), 0x5A);
}

#[test]
fn the_list_of_lists_follows_the_memory_size_at_the_prompt() {
    let mut cpu = Cpu::new(scratch("memory_size", &[]));
    cpu.load_shell();
    let list = dos_data::address(dos_data::SYSVARS);
    cpu.bus.resize_ram(8);
    assert_eq!(cpu.bus.read_16(list + 0x45), 7 * 1024);
}

#[test]
fn dropped_resident_programs_take_their_hooks_along() {
    // Another machine's memory layout drops them: a hook they left in the
    // XMS driver's entry would lead into free memory.
    let mut cpu = Cpu::new(scratch("dropped", &[]));
    cpu.load_shell();
    let entry = dos_data::address(dos_data::XMS_ENTRY);
    let code = cpu.bus.read_32(entry);
    cpu.bus.write_32(entry, 0x5A5A_5A5A);
    cpu.relayout_conventional();
    assert_eq!(cpu.bus.read_32(entry), code);
}

#[test]
fn a_booted_system_gets_the_bioss_iret_for_int_0_1_3_and_4() {
    // A DOS booted from a disk sets these itself. Until then they point at
    // rust-dos's BIOS, not into the built-in DOS, which isn't there.
    let ivt = rust_dos::bios::boot_ivt();
    for vector in [0x00, 0x01, 0x03, 0x04] {
        assert_eq!(
            ivt[vector],
            0xF000_0000 | rust_dos::bios::IRET_HANDLER as u32
        );
    }
}
