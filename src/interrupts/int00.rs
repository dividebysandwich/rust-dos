use crate::cpu::Cpu;
use crate::dos_data;
use crate::video::print_string;

/// Write DOS's INT 00h handler into its data segment: the emulator's
/// service trap and an IRET.
pub fn install_entry(bus: &mut crate::bus::Bus) {
    bus.load_bytes(dos_data::address(dos_data::DIVIDE_ENTRY), &[0xFE, 0x38, 0x00, 0xCF]);
}

/// Where DOS points INT 00h, as segment:offset. MS-DOS 6.22 and Windows 98
/// SE's DOS have it in low memory, in DOS's data segment with DOS=HIGH and
/// elsewhere in DOS without, so the dword at 0000:0000 is positive
/// (fixtures/probe-dos-int0-vector). Jungle Jack reads it through a null
/// pointer as how long a picture of an animation stays up, when Escape
/// ends its intro. With the BIOS's segment, F000h, it was negative, and the
/// game went on to the next picture, through a null pointer as well, and
/// crashed.
pub const fn vector() -> u32 {
    dos_data::far(dos_data::DIVIDE_ENTRY)
}

pub fn handle(cpu: &mut Cpu) {
    cpu.bus.log_string("[CPU] EXCEPTION: Divide by Zero (INT 0).");
    print_string(cpu, "Divide overflow\r\n");
    // DOS leaves its own memory alone as it ends the program
    // (fixtures/probe-dos-load-memory).
    cpu.ended_itself = true;
    cpu.state = crate::cpu::CpuState::RebootShell;
}