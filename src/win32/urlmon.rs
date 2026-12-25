//! URLMON.DLL: Internet Explorer 5's moniker library, of version
//! 5.0.2614.3500 as Windows 98 SE has it. Programs that link MFC as a
//! library import it for MFC's asynchronous monikers, which few of them
//! ever use: Deer Hunter 2's configuration program doesn't start without
//! the DLL and calls none of its functions.
//!
//! Only the functions that setups and COM call are here, answering what
//! `fixtures/probe-urlmon-server` logged on Windows 98 SE. A program that
//! calls another one ends with the message for a missing function, and
//! GetProcAddress doesn't find it.
//!
//! Windows 95 has the DLL only from an Internet Explorer's setup, so it is
//! there only under Windows 98 (`loader::from_windows_98`).

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "URLMON.DLL",
    base: 0xBF26_0000,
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
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("DllCanUnloadNow", 23, 0, dll_can_unload_now),
    stdcall("DllRegisterServer", 26, 0, dll_register_server),
];

const S_OK: u32 = 0;

/// DllCanUnloadNow(): S_OK, as the DLL has made no object.
fn dll_can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// DllRegisterServer(): S_OK. It writes none of the keys Windows' does,
/// since the built-in Windows has none of the DLL's protocol handlers.
fn dll_register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}
