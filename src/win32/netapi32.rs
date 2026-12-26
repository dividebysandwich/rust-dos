//! NETAPI32.DLL: NetBIOS on a machine with no network installed.
//!
//! On Windows 98 SE the DLL exports Netbios alone, at ordinal 1, which
//! it forwards to NETBIOS.DLL's _Netbios. That opens `\\.\VNETBIOS`, the
//! NetBIOS VxD, which only a network install with a NetBIOS protocol
//! loads. On a machine without one the open fails, and every command,
//! NCBENUM included, completes at once with NRC_OPENERR: the code is put
//! in the NCB's ncb_retcode and ncb_cmd_cplt and returned. No event is
//! set and no post routine is called, ASYNCH or not. The emulated PC has
//! no network, so the built-in Windows answers that way.
//!
//! Games that play over a network link their transports whole, and call
//! Netbios only when the player picks that one: Enemy Nations' VDMPlay
//! imports it, and the game didn't start without the DLL.

use super::kernel32::virtual_memory::allows;
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "NETAPI32.DLL",
    base: 0xBF46_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[Api {
    name: "Netbios",
    ordinal: 1,
    args: 1,
    conv: Conv::Stdcall,
    handler: netbios,
}];

/// The NCB's address isn't a multiple of 4.
const NRC_BADDR: u8 = 0x07;
/// The NetBIOS driver couldn't be opened.
const NRC_OPENERR: u8 = 0x3F;
/// Where an NCB keeps the code a command ended with...
const RETCODE: u32 = 0x01;
/// ...and the code it completed with, which is FFh while it is pending.
const CMD_CPLT: u32 = 0x31;

/// Netbios(ncb): NRC_OPENERR for every command, written to the NCB's
/// ncb_retcode and ncb_cmd_cplt, as NETBIOS.DLL gives without its VxD.
/// An NCB whose address isn't a multiple of 4 gets NRC_BADDR, which
/// Windows checks first. Where Windows would fault on an NCB the program
/// can't write, the code is only returned.
fn netbios(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ncb = args[0];
    let code = if ncb & 3 != 0 { NRC_BADDR } else { NRC_OPENERR };
    if allows(cpu, ncb, CMD_CPLT + 1, true) {
        cpu.bus.guest_write_bytes(ncb + RETCODE, &[code]);
        cpu.bus.guest_write_bytes(ncb + CMD_CPLT, &[code]);
    }
    Some(u32::from(code))
}
