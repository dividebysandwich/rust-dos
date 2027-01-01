use crate::cpu::Cpu;
use crate::dos_data;
use crate::video::{console_ready, console_write};

/// Write DOS's INT 00h handler into its data segment: the emulator's
/// service trap and an IRET.
pub fn install_entry(bus: &mut crate::bus::Bus) {
    bus.load_bytes(dos_data::address(dos_data::DIVIDE_ENTRY), &[0xFE, 0x38, 0x00, 0xCF]);
}

/// Where DOS points INT 00h, as segment:offset. MS-DOS 6.22 and Windows 98
/// SE's DOS have it in low memory, in DOS's data segment with DOS=HIGH and
/// elsewhere in DOS without, so the dword at 0000:0000 is positive
/// (fixtures/probe-dos-int0-vector). Here it is in the data segment also
/// with `dos_high=false`. Jungle Jack reads it through a null pointer as how
/// long a picture of an animation stays up, when Escape ends its intro.
/// With the BIOS's segment, F000h, it was negative, and the game went on to
/// the next picture, through a null pointer as well, and crashed.
pub const fn vector() -> u32 {
    dos_data::far(dos_data::DIVIDE_ENTRY)
}

/// A divide overflow that the program has no handler for: DOS says so on the
/// screen, also with the standard output redirected, and ends the program
/// without a call of its INT 23h handler. A process that another started
/// goes back to it, and so does one made with AH=55h whose terminate
/// address is in its maker. INT 21h AH=4Dh then gives the termination type
/// of Ctrl+C, 0100h (fixtures/probe-dos-int0-vector, whose MS-DOS 6.22 has
/// this text).
pub fn handle(cpu: &mut Cpu) {
    dos_data::load_process_state(cpu);
    // The screen is there before anything is done, as the handler runs
    // again from the start after a fault.
    if !console_ready(cpu) {
        return;
    }
    cpu.bus.log_string("[CPU] EXCEPTION: Divide by Zero (INT 0).");
    console_write(cpu, b"\r\nDivide overflow\r\n");
    let psp = cpu.current_psp;
    if cpu.exec_context(psp).is_some() || cpu.ends_in_its_maker(psp) {
        // A second COMMAND.COM ends like any other program, which is our
        // choice: what a real one does isn't known (#5800).
        crate::command_com::process_ended(cpu, psp);
        // A line half typed for a read of this process, which now never
        // ends, isn't for the next program that reads to the same address.
        // Another process's line, which an interrupt left, goes too (#5802).
        cpu.con_line = None;
        super::int21::exit_process(cpu, 0, 1);
        dos_data::store_process_state(cpu);
        // For the debugger, it has no exit of its own.
        if let Some(exit) = cpu.programs.last_exit.as_mut() {
            exit.code = None;
        }
        return;
    }
    // DOS leaves its own memory alone as it ends the program
    // (fixtures/probe-dos-load-memory).
    cpu.ended_itself = true;
    cpu.state = crate::cpu::CpuState::RebootShell;
}
