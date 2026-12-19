//! IPHLPAPI.DLL on Windows 98 SE with Dial-Up Networking installed
//! and no connection. See tests/win32/data/getadaptersinfo.

use super::kernel32::virtual_memory::allows;
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "IPHLPAPI.DLL",
    base: 0xBF20_0000,
    apis: &[Api {
        name: "GetAdaptersInfo",
        ordinal: 17,
        args: 2,
        conv: Conv::Stdcall,
        handler: get_adapters_info,
    }],
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

fn get_adapters_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const SIZE: u32 = 640;
    let (out, len) = (args[0], args[1]);
    // The probe covers a null length pointer. For inaccessible guest
    // memory, reject the request before writing through that pointer.
    // The error for bad non-null pointers is a defensive choice.
    if len == 0 || !allows(cpu, len, 4, true) {
        return Some(87); // ERROR_INVALID_PARAMETER
    }
    let room = cpu.bus.guest_read_32(len);
    super::set_last_error(cpu, 0);
    if out == 0 || room < SIZE {
        cpu.bus.guest_write_32(len, SIZE);
        return Some(111); // ERROR_BUFFER_OVERFLOW
    }
    if !allows(cpu, out, room, true) {
        return Some(87);
    }

    // Windows clears even the space past the IP_ADAPTER_INFO and
    // leaves the caller's length alone on success.
    cpu.bus.guest_fill(out, room as usize, 0);
    cpu.bus.guest_write_bytes(out + 268, b"PPP Adapter.");
    cpu.bus.guest_write_32(out + 400, 6);
    cpu.bus.guest_write_bytes(out + 404, b"DEST\0\0");
    cpu.bus.guest_write_32(out + 412, 0x0100_0002); // Index
    cpu.bus.guest_write_32(out + 416, 6); // Type
    cpu.bus.guest_write_32(out + 420, 1); // DhcpEnabled
    cpu.bus.guest_write_bytes(out + 432, b"0.0.0.0");
    cpu.bus.guest_write_bytes(out + 448, b"0.0.0.0");
    cpu.bus.guest_write_32(out + 464, 1); // IpAddressList.Context
    cpu.bus.guest_write_bytes(out + 512, b"255.255.255.255");
    cpu.bus.guest_write_bytes(out + 528, b"0.0.0.0");
    cpu.bus.guest_write_32(out + 632, 0x12ce_a600); // LeaseObtained
    cpu.bus.guest_write_32(out + 636, 0x12ce_a600); // LeaseExpires
    Some(0)
}
