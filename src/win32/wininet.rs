//! WININET.DLL: the Internet functions of Internet Explorer 5, which
//! Windows 98 SE ships (version 5.00.2614.3500), on a machine with no
//! connection to the Internet. Windows 95 has the DLL only once Internet
//! Explorer 3 or later is installed, so it is there under Windows 98
//! alone, as SHLWAPI is (`loader::from_windows_98`).
//!
//! Programs ask it whether the machine is online before they offer
//! anything that goes there. EA's registration program (EReg.exe, run by
//! the setups of Need for Speed Underground 2 and The Sims 2) imports
//! InternetGetConnectedState, and without the DLL it didn't start: the
//! setup showed "Error executing 'D:\Support\EReg.exe'". QuickTime 5's
//! QuickTime.qts (Myth III installs it) loads the DLL for the same call.
//!
//! The emulated PC has no network card and no dial-up networking, so
//! there is neither a LAN connection nor a modem one, and no connection
//! is set up: the connected-state functions return FALSE with no flags.
//! Windows 98 SE's DLL also asks SENS whether a LAN is up, and may set
//! INTERNET_CONNECTION_LAN where this sets nothing; a probe on Windows 98
//! SE is to tell (#3378).

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "WININET.DLL",
    base: 0xBF3C_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`). InternetGetConnectedStateEx is the ANSI function under
/// another name: Windows exports both names at the same address.
static APIS: &[Api] = &[
    stdcall(
        "InternetGetConnectedState",
        236,
        2,
        internet_get_connected_state,
    ),
    stdcall(
        "InternetGetConnectedStateEx",
        237,
        4,
        internet_get_connected_state_ex_a,
    ),
    stdcall(
        "InternetGetConnectedStateExA",
        238,
        4,
        internet_get_connected_state_ex_a,
    ),
];

const FALSE: u32 = 0;
const ERROR_INVALID_PARAMETER: u32 = 87;

/// InternetGetConnectedState(flags, reserved): whether the machine has a
/// connection to the Internet, and how it would make one. It has none,
/// and no LAN, modem or proxy to make one with. Windows' function calls
/// InternetGetConnectedStateExA with no name buffer, and so does this.
fn internet_get_connected_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, reserved] = args else {
        unreachable!()
    };
    connected_state(cpu, flags, 0, 0, reserved)
}

/// InternetGetConnectedStateExA(flags, name, length, reserved): the same,
/// with the name of the dial-up connection in use, of which there is
/// none.
fn internet_get_connected_state_ex_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, name, length, reserved] = args else {
        unreachable!()
    };
    connected_state(cpu, flags, name, length, reserved)
}

/// What Windows 98 SE's InternetGetConnectedStateExA does with its
/// arguments before it looks for a connection: it fails with
/// ERROR_INVALID_PARAMETER, writing nothing, when the 4 bytes at `flags`
/// or the `length` bytes at `name` can't be written (IsBadWritePtr, for
/// a pointer that isn't 0) or `reserved` isn't 0. Otherwise it sets the
/// flags to 0 and puts a 0 at `name`, even when `length` is 0. With no
/// connection it returns FALSE.
fn connected_state(
    cpu: &mut Cpu,
    flags: u32,
    name: u32,
    length: u32,
    reserved: u32,
) -> Option<u32> {
    use super::kernel32::virtual_memory::allows;
    let bad = |cpu: &Cpu, at: u32, len: u32| at != 0 && !allows(cpu, at, len, true);
    if bad(cpu, flags, 4) || bad(cpu, name, length) || reserved != 0 {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    if flags != 0 {
        cpu.bus.guest_write_32(flags, 0);
    }
    if name != 0 && cpu.bus.guest_probe(name, 1, true) {
        cpu.bus.guest_write_bytes(name, &[0]);
    }
    Some(FALSE)
}
