//! RASAPI32.DLL: Dial-Up Networking on a machine with no modem and no
//! dial-up connection set up. A game's Internet library asks it whether
//! a connection is open before it uses one, so a missing DLL kept such a
//! game from starting at all: Dominant Species' PlayLink calls
//! RasEnumConnectionsA.
//!
//! No connection is open, the phone book is empty and there is no device
//! to dial with, so every list is empty, no connection's handle is one
//! and no entry's name is known. The answers are Windows 98 SE's with
//! Dial-Up Networking installed (fixtures/probe-rasapi32), whose README
//! names the functions that aren't here. Its RAS functions give their
//! error as the result and leave the last error alone, but for RasDialA
//! when it finds no entry. (Windows' first RasEnumDevicesA in a process
//! that succeeds leaves 0, which isn't done here, #5090.) The Unicode ones are
//! there and do nothing.

use super::kernel32::virtual_memory::{allows, bad_string};
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "RASAPI32.DLL",
    base: 0xBF28_0000,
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
    stdcall("RasDialA", 561, 6, dial),
    stdcall("RasDialW", 562, 6, not_implemented),
    stdcall("RasEnumConnectionsA", 565, 3, enum_connections),
    stdcall("RasEnumConnectionsW", 566, 3, not_implemented),
    stdcall("RasEnumEntriesA", 567, 5, enum_entries),
    stdcall("RasEnumEntriesW", 568, 5, not_implemented),
    stdcall("RasGetConnectStatusA", 569, 2, get_connect_status),
    stdcall("RasGetConnectStatusW", 570, 2, not_implemented),
    stdcall("RasGetEntryDialParamsA", 571, 3, get_entry_dial_params),
    stdcall("RasGetEntryDialParamsW", 572, 3, not_implemented),
    stdcall("RasGetErrorStringA", 573, 3, get_error_string),
    stdcall("RasGetErrorStringW", 574, 3, not_implemented),
    stdcall("RasGetProjectionInfoA", 575, 4, get_projection_info),
    stdcall("RasGetProjectionInfoW", 576, 4, not_implemented),
    stdcall("RasHangUpA", 577, 1, hang_up),
    stdcall("RasHangUpW", 578, 1, not_implemented),
    stdcall("RasSetEntryDialParamsA", 579, 3, set_entry_dial_params),
    stdcall("RasSetEntryDialParamsW", 580, 3, not_implemented),
    // Windows 98 exports these five without the A too.
    stdcall("RasValidateEntryName", 552, 2, validate_entry_name),
    stdcall("RasRenameEntry", 553, 3, rename_entry),
    stdcall("RasDeleteEntry", 554, 2, delete_entry),
    stdcall("RasEnumDevices", 557, 3, enum_devices),
    stdcall("RasValidateEntryNameA", 612, 2, validate_entry_name),
    stdcall("RasRenameEntryA", 613, 3, rename_entry),
    stdcall("RasDeleteEntryA", 614, 2, delete_entry),
    stdcall("RasEnumDevicesA", 617, 3, enum_devices),
    stdcall("RasGetEntryProperties", 555, 6, get_entry_properties),
    stdcall("RasGetEntryPropertiesA", 615, 6, get_entry_properties),
];

const SUCCESS: u32 = 0;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_INVALID_NAME: u32 = 123;
const ERROR_INVALID_USER_BUFFER: u32 = 1784;
/// The first RAS error, the last one with a text, and the last number for
/// which RasGetErrorString leaves an empty string.
const RASBASE: u32 = 600;
const LAST_TEXT: u32 = 750;
const LAST_EMPTY: u32 = 756;
const ERROR_BUFFER_TOO_SMALL: u32 = 603;
const ERROR_INVALID_SIZE: u32 = 632;
const ERROR_CANNOT_OPEN_PHONEBOOK: u32 = 621;
const ERROR_CANNOT_FIND_PHONEBOOK_ENTRY: u32 = 623;
const ERROR_BUFFER_INVALID: u32 = 610;

/// The sizes of the structures Windows 98 SE takes, each as its first
/// versions had it and as Windows 95's later ones and 98's do.
const RASCONN: [u32; 2] = [32, 412];
const RASENTRYNAME: [u32; 2] = [28, 264];
const RASCONNSTATUS: [u32; 3] = [60, 64, 160];
const RASDIALPARAMS: u32 = 1052;
const RASDIALPARAMS_OLD: u32 = 736;
const RASDEVINFO: u32 = 152;
const RASENTRY: u32 = 1768;

/// The Unicode functions, which Windows 98 has as stubs. Unlike
/// KERNEL32's, they don't set the last error.
fn not_implemented(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(ERROR_CALL_NOT_IMPLEMENTED)
}

/// RasEnumConnectionsA(connections, bytes, count): none is open.
fn enum_connections(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(list(cpu, args[0], args[1], args[2], &RASCONN))
}

/// RasEnumEntriesA(reserved, phone book, entries, bytes, count): the
/// phone book is empty. Windows 98 has one and ignores its name.
fn enum_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(list(cpu, args[2], args[3], args[4], &RASENTRYNAME))
}

/// An empty list for the structures at `buffer`, the first of which has
/// its size, one of `sizes`: the bytes needed and the count are 0. With 0
/// bytes, as a program asks for the size it needs, the buffer isn't read.
fn list(cpu: &mut Cpu, buffer: u32, bytes: u32, count: u32, sizes: &[u32]) -> u32 {
    if bytes == 0 || count == 0 {
        return ERROR_BUFFER_INVALID;
    }
    let room = cpu.bus.guest_read_32(bytes);
    if room != 0 {
        if buffer == 0 {
            return ERROR_BUFFER_INVALID;
        }
        let size = cpu.bus.guest_read_32(buffer);
        if !cpu.bus.guest_faulted() && !sizes.contains(&size) {
            return ERROR_BUFFER_INVALID;
        }
    }
    if !cpu.bus.guest_faulted() {
        cpu.bus.guest_write_32(count, 0);
        cpu.bus.guest_write_32(bytes, 0);
    }
    SUCCESS
}

/// RasEnumDevicesA(devices, bytes, count): there is no modem. Windows
/// wants all three writable. How much of the buffer it checks isn't
/// measured (#5090).
fn enum_devices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[buffer, bytes, count] = args else {
        unreachable!()
    };
    let valid = |cpu: &mut Cpu, at| at != 0 && allows(cpu, at, 4, true);
    if !valid(cpu, bytes) || !valid(cpu, count) {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let room = cpu.bus.guest_read_32(bytes);
    if room != 0 {
        let sized = buffer != 0
            && allows(cpu, buffer, 4, true)
            && cpu.bus.guest_read_32(buffer) == RASDEVINFO;
        if !sized {
            return Some(ERROR_INVALID_USER_BUFFER);
        }
    }
    cpu.bus.guest_write_32(bytes, 0);
    cpu.bus.guest_write_32(count, 0);
    Some(SUCCESS)
}

/// RasGetConnectStatusA(connection, status): no handle is a connection's.
fn get_connect_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let status = args[1];
    if status == 0 {
        return Some(ERROR_BUFFER_INVALID);
    }
    let sized = RASCONNSTATUS.contains(&cpu.bus.guest_read_32(status));
    Some(if sized {
        ERROR_INVALID_HANDLE
    } else {
        ERROR_INVALID_SIZE
    })
}

/// RasGetProjectionInfoA(connection, protocol, projection, bytes): no
/// handle is a connection's, which Windows finds before it reads the
/// projection's size, but after it reads the bytes.
fn get_projection_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] == 0 || args[3] == 0 {
        return Some(ERROR_BUFFER_INVALID);
    }
    cpu.bus.guest_read_32(args[3]);
    Some(ERROR_INVALID_HANDLE)
}

/// RasHangUpA(connection): no handle is a connection's.
fn hang_up(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(ERROR_INVALID_HANDLE)
}

/// RasDialA(extensions, phone book, parameters, notifier type, notifier,
/// connection): the phone book has no entry to dial, and a number without
/// an entry's name fails the same way. That leaves the last error 6, and
/// the notifier, of any type, isn't called.
fn dial(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (params, connection) = (args[2], args[5]);
    if connection == 0 {
        return Some(ERROR_BUFFER_INVALID);
    }
    cpu.bus.guest_write_32(connection, 0);
    let sizes = [RASDIALPARAMS_OLD, RASDIALPARAMS];
    // Windows refuses parameters in read-only memory that name no entry.
    // Those that name one weren't tried (#5090).
    if !reads_size(cpu, params, &sizes) || !allows(cpu, params, 4, true) {
        return Some(ERROR_BUFFER_INVALID);
    }
    if !cpu.bus.guest_faulted() {
        super::set_last_error(cpu, ERROR_INVALID_HANDLE);
    }
    Some(ERROR_CANNOT_FIND_PHONEBOOK_ENTRY)
}

/// RasGetEntryDialParamsA(phone book, parameters, password found): no
/// entry has the name in the parameters.
fn get_entry_dial_params(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sized = reads_size(cpu, args[1], &[RASDIALPARAMS]);
    Some(if sized && args[2] != 0 {
        ERROR_CANNOT_FIND_PHONEBOOK_ENTRY
    } else {
        ERROR_BUFFER_INVALID
    })
}

/// RasSetEntryDialParamsA(phone book, parameters, remove the password).
fn set_entry_dial_params(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if reads_size(cpu, args[1], &[RASDIALPARAMS]) {
        ERROR_CANNOT_FIND_PHONEBOOK_ENTRY
    } else {
        ERROR_BUFFER_INVALID
    })
}

/// RasGetEntryPropertiesA(phone book, name, entry, bytes, device's data,
/// its bytes): what a new entry starts with, for no name or an empty one.
/// No entry has another name. The phone book isn't looked at.
fn get_entry_properties(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, name, entry, bytes, device, device_bytes] = args else {
        unreachable!()
    };
    let device_room = match device_bytes {
        0 => 0,
        at => cpu.bus.guest_read_32(at),
    };
    let named = name != 0 && cpu.bus.guest_read_8(name) != 0;
    if cpu.bus.guest_faulted() {
        return Some(SUCCESS);
    }
    if named || bytes == 0 || !allows(cpu, bytes, 4, true) {
        return Some(ERROR_INVALID_PARAMETER);
    }
    // A program asks for the size first.
    if cpu.bus.guest_read_32(bytes) < RASENTRY {
        cpu.bus.guest_write_32(bytes, RASENTRY);
        return Some(ERROR_BUFFER_TOO_SMALL);
    }
    let device_bad = device_room != 0 && device != 0 && !allows(cpu, device, device_room, true);
    if !has_size(cpu, entry, &[RASENTRY]) || !allows(cpu, entry, RASENTRY, true) || device_bad {
        return Some(ERROR_INVALID_USER_BUFFER);
    }
    if device_room != 0 && device == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    // The options, the protocols (NetBEUI, IPX and TCP/IP) and PPP, as
    // Windows 98 SE starts an entry.
    cpu.bus.guest_fill(entry, RASENTRY as usize, 0);
    for (at, value) in [(0, RASENTRY), (4, 0x2100), (184, 7), (188, 1)] {
        cpu.bus.guest_write_32(entry + at, value);
    }
    cpu.bus.guest_write_32(bytes, RASENTRY);
    if device_bytes != 0 {
        cpu.bus.guest_write_32(device_bytes, 0);
    }
    Some(SUCCESS)
}

/// Whether the structure at `at` can be read and starts with one of
/// `sizes`.
fn has_size(cpu: &mut Cpu, at: u32, sizes: &[u32]) -> bool {
    at != 0 && allows(cpu, at, 4, false) && sizes.contains(&cpu.bus.guest_read_32(at))
}

/// Whether the structure at `at` starts with one of `sizes`. A pointer
/// that can't be read faults, but for NULL.
fn reads_size(cpu: &mut Cpu, at: u32, sizes: &[u32]) -> bool {
    at != 0 && sizes.contains(&cpu.bus.guest_read_32(at))
}

/// RasGetErrorStringA(error, buffer, bytes): the text of a RAS error, cut
/// to fit. An error that isn't RAS's, or a buffer with no room for a
/// character, fails with ERROR_INVALID_PARAMETER.
fn get_error_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[error, buffer, bytes] = args else {
        unreachable!()
    };
    if buffer == 0 {
        return Some(ERROR_BUFFER_INVALID);
    }
    if !(RASBASE..=LAST_EMPTY).contains(&error) || bytes == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let mut text = match error {
        ..=LAST_TEXT => error_text(error).into_bytes(),
        _ => Vec::new(),
    };
    text.truncate(bytes as usize - 1);
    let empty = text.is_empty();
    text.push(0);
    cpu.bus.guest_write_bytes(buffer, &text);
    Some(if empty {
        ERROR_INVALID_PARAMETER
    } else {
        SUCCESS
    })
}

/// The text of the RAS error `error`, in our own words: those of the
/// errors the functions here give, and the number for the others.
fn error_text(error: u32) -> String {
    let text = match error {
        ERROR_BUFFER_INVALID => "The program gave a buffer that can't be used.",
        ERROR_CANNOT_OPEN_PHONEBOOK => "The phone book can't be opened.",
        ERROR_CANNOT_FIND_PHONEBOOK_ENTRY => "The phone book has no such connection.",
        ERROR_INVALID_SIZE => "The program gave a structure of the wrong size.",
        _ => return format!("Dial-Up Networking failed with error {error}."),
    };
    text.to_string()
}

/// RasValidateEntryNameA(phone book, name): whether a new entry could
/// have the name.
fn validate_entry_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if is_entry_name(cpu, args[1]) {
        SUCCESS
    } else {
        ERROR_INVALID_NAME
    })
}

/// RasRenameEntryA(phone book, old name, new name): with a new name that
/// could be an entry's, Windows finds no phone book. Of the old name it
/// checks the length alone.
fn rename_entry(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let names = name_at(cpu, args[1]).is_some() && is_entry_name(cpu, args[2]);
    Some(if names {
        ERROR_CANNOT_OPEN_PHONEBOOK
    } else {
        ERROR_INVALID_NAME
    })
}

/// RasDeleteEntryA(phone book, name): Windows gives the same error for a
/// name no entry has as for one that can't be a name.
fn delete_entry(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(ERROR_INVALID_NAME)
}

/// The string at `at`, if all of it can be read and it has 1 to 256
/// characters. Windows refuses a name that can't be read without a fault.
fn name_at(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    if at == 0 || bad_string(cpu, at, 257, 1) != 0 {
        return None;
    }
    let name = cpu.bus.guest_read_asciiz(at, 257);
    (1..=256).contains(&name.len()).then_some(name)
}

/// Whether the string at `at` can be a phone-book entry's name: 1 to 256
/// characters, not all spaces, with no control character (01h to 1Fh) and
/// none of `\/:*?"<>|`.
fn is_entry_name(cpu: &mut Cpu, at: u32) -> bool {
    name_at(cpu, at).is_some_and(|name| {
        name.iter().any(|&c| c != b' ')
            && !name
                .iter()
                .any(|&c| c < b' ' || b"\\/:*?\"<>|".contains(&c))
    })
}
