//! MPR.DLL: the network provider router. Wise's installer imports
//! WNetGetConnectionA to ask whether the drive it installs to is a
//! network share; on the built-in Windows no drive is one.

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "MPR.DLL",
    base: 0xBFEE_0000,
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

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("WNetGetConnectionA", 71, 3, wnet_get_connection_a),
    stdcall("WNetGetUserA", 87, 3, wnet_get_user_a),
];

/// The local device isn't redirected to a network resource.
const ERROR_NOT_CONNECTED: u32 = 2250;
/// The name isn't a device's.
const ERROR_BAD_DEVICE: u32 = 1200;

/// WNetGetConnectionA(local, remote, length): the network name of a
/// redirected drive or port. None is redirected, so a drive ("C:") or a
/// port ("LPT1") gets ERROR_NOT_CONNECTED, with an empty string in a
/// buffer of at least one byte, and any other name ERROR_BAD_DEVICE, as
/// on Windows 98 SE. The length stays as it was.
fn wnet_get_connection_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[local, remote, length] = args else {
        unreachable!()
    };
    let name = if local == 0 {
        String::new()
    } else {
        super::user32::string_at(cpu, local)?.to_ascii_uppercase()
    };
    let b = name.as_bytes();
    let drive = b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let port = b.len() == 4
        && (name.starts_with("LPT") || name.starts_with("COM"))
        && b[3].is_ascii_digit();
    let code = if !(drive || port) {
        ERROR_BAD_DEVICE
    } else {
        let room = if length != 0 && cpu.bus.guest_probe(length, 4, false) {
            cpu.bus.guest_read_32(length)
        } else {
            0
        };
        if remote != 0 && room > 0 && cpu.bus.guest_probe(remote, 1, true) {
            cpu.bus.guest_write_bytes(remote, &[0]);
        }
        ERROR_NOT_CONNECTED
    };
    super::set_last_error(cpu, code);
    Some(code)
}

/// Windows 98 SE without networking returns the local logon for a null
/// or empty resource. Only a short buffer changes the size, even though
/// it still gets a terminated prefix. See tests/win32/data/wnetuser.c.
fn wnet_get_user_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[resource, buffer, length] = args else {
        unreachable!()
    };
    let code = get_user(cpu, resource, buffer, length);
    super::set_last_error(cpu, code);
    Some(code)
}

fn get_user(cpu: &mut Cpu, resource: u32, buffer: u32, length: u32) -> u32 {
    const ERROR_NOT_SUPPORTED: u32 = 50;
    const ERROR_MORE_DATA: u32 = 234;
    const ERROR_INVALID_ADDRESS: u32 = 487;

    if length == 0 {
        return ERROR_MORE_DATA;
    }
    if !cpu.bus.guest_probe(length, 4, true)
        || (resource != 0 && !cpu.bus.guest_probe(resource, 1, false))
    {
        return ERROR_INVALID_ADDRESS;
    }
    let room = cpu.bus.guest_read_32(length);
    let local = resource == 0 || cpu.bus.guest_read_8(resource) == 0;
    let name = if local {
        match super::advapi32::logon_name(cpu) {
            Ok(name) => name,
            Err(code) => return code,
        }
    } else {
        Vec::new()
    };
    let need = name.len() as u32 + 1;
    let count = room.min(need);
    if count > 0 {
        if buffer == 0 || !cpu.bus.guest_probe(buffer, count as usize, true) {
            return ERROR_INVALID_ADDRESS;
        }
        let bytes = count - 1;
        cpu.bus.guest_write_bytes(buffer, &name[..bytes as usize]);
        cpu.bus.guest_write_8(buffer.wrapping_add(bytes), 0);
    }
    if !local {
        ERROR_NOT_SUPPORTED
    } else if room < need {
        cpu.bus.guest_write_32(length, need);
        ERROR_MORE_DATA
    } else {
        0
    }
}

#[test]
fn wnet_get_user_preserves_size_on_success_and_terminates_short_buffers() {
    const RESOURCE: u32 = 0x80000;
    const BUFFER: u32 = RESOURCE + 256;
    const LENGTH: u32 = BUFFER + 256;
    let mut cpu = Cpu::new(".".into());
    cpu.bus.win32.processes.push(Default::default());
    super::process(&mut cpu).tib = 0x70000;
    let api = APIS.iter().find(|api| api.name == "WNetGetUserA").unwrap();
    assert_eq!((api.ordinal, api.args), (87, 3));

    // The reference and built-in accounts both have four bytes. The
    // probe compares the prefix with GetUserNameA without logging it.
    for line in include_str!("../../tests/win32/data/wnetuser.txt").lines() {
        if line == "done" {
            break;
        }
        let (input, output) = line.rsplit_once(": ").unwrap();
        let mut fields = input.split_whitespace();
        let resource = match fields.next().unwrap() {
            "(null)" => 0,
            value => {
                let name = if value == "(empty)" { "" } else { value };
                cpu.bus.guest_write_bytes(RESOURCE, format!("{name}\0").as_bytes());
                RESOURCE
            }
        };
        let room = fields.next().unwrap().parse().unwrap();
        let flags = fields.next().unwrap();
        let buffer = if flags == "1" { 0 } else { BUFFER };
        let length = if flags == "2" { 0 } else { LENGTH };
        cpu.bus.guest_write_bytes(BUFFER, &[0xcc; 256]);
        cpu.bus.guest_write_32(LENGTH, room);
        super::set_last_error(&mut cpu, 4242);
        let rc = (api.handler)(&mut cpu, &[resource, buffer, length]).unwrap();
        let error = super::last_error(&mut cpu);
        let size = cpu.bus.guest_read_32(LENGTH);
        let mut buf = [0; 256];
        cpu.bus.guest_read_bytes(BUFFER, &mut buf);
        let used = buf.iter().rposition(|&b| b != 0xcc).map_or(0, |i| i + 1);
        let empty = u8::from(buf[0] == 0);
        let prefix = u8::from(
            used > 0 && buf[used - 1] == 0 && b"User".starts_with(&buf[..used - 1]),
        );
        let result = format!("{rc} {error} {size} {used} {empty} {prefix}");
        assert_eq!(result, output, "{input}");
    }
}
