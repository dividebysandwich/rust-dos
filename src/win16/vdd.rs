//! The virtual display device's protected-mode API. Its entry is called
//! with a far call and its arguments in registers, not as a GDI export.

use crate::cpu::Cpu;
use crate::win32::ddraw::display;

const VDD_DEVICE: u16 = 0x000A;
pub const SYSTEM_VM: u16 = 1;

pub fn entry(cpu: &Cpu, device: u16) -> u32 {
    if device != VDD_DEVICE {
        return 0;
    }
    super::builtin::stub_address(cpu, 0, "VddPmApi").unwrap_or(0)
}

pub fn call(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    match (cpu.ax(), cpu.bx()) {
        // The system VM takes the physical display. On Windows 98 SE
        // this returns with the registers and carry unchanged and the
        // VGA in text mode, ready for the task to program it.
        (0x0081, SYSTEM_VM) => {
            if let Some(task) = super::current_task(cpu) {
                let tid = cpu.bus.win32.win16.tasks[task].tid;
                display::take_vdd(cpu, tid);
            }
        }
        (service, vm) => cpu.bus.log_string(&format!(
            "[W16] VDD service {service:04X}h for VM {vm:04X}h isn't implemented"
        )),
    }
    None
}
