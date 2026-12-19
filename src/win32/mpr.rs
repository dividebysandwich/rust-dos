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

/// On the offline Windows 98 SE image, null and empty resource names
/// gave the same name as GetUserNameA. We share its registry lookup.
/// The short buffers got a terminated prefix when space allowed and
/// the required size. See tests/win32/data/wnetuser.c.
fn wnet_get_user_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[resource, buffer, length] = args else {
        unreachable!()
    };
    let code = get_user(cpu, resource, buffer, length);
    // A bad pointer fails the call. A page the system can bring in
    // must keep its pending fault so the dispatcher retries the call.
    if cpu.bus.guest_faulted() && !cpu.bus.take_access_violation() {
        return None;
    }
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
    // In tests/win32/data/wnetptr.c, Windows rejected a 128-byte
    // buffer crossing into an inaccessible page even with eight bytes
    // available for a five-byte result. We check the whole range as a
    // precaution for other layouts.
    if room != 0
        && (buffer == 0
            || buffer.checked_add(room - 1).is_none()
            || !cpu.bus.guest_probe(buffer, room as usize, true))
    {
        return ERROR_INVALID_ADDRESS;
    }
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

#[test]
fn wnet_get_user_follows_the_logon_and_reports_its_actual_size() {
    const BUFFER: u32 = 0x80000;
    const SIZE: u32 = BUFFER + 256;
    let mut cpu = Cpu::new(".".into());
    cpu.bus.win32.processes.push(Default::default());
    super::registry::get(&mut cpu).import(
        r#"[HKEY_LOCAL_MACHINE\Network\Logon]
"username"="TestAccount""#,
    );
    let api = super::advapi32::DLL
        .apis
        .iter()
        .find(|api| api.name == "GetUserNameA")
        .unwrap();
    cpu.bus.guest_write_32(SIZE, 128);
    assert_eq!((api.handler)(&mut cpu, &[BUFFER, SIZE]), Some(1));
    let needed = cpu.bus.guest_read_32(SIZE);
    assert_eq!(needed, 12);
    let mut expected = [0; 12];
    cpu.bus.guest_read_bytes(BUFFER, &mut expected);
    assert_eq!(&expected, b"TestAccount\0");

    cpu.bus.guest_write_32(SIZE, 5);
    let args = [0, BUFFER + 128, SIZE];
    assert_eq!(wnet_get_user_a(&mut cpu, &args), Some(234));
    assert_eq!(cpu.bus.guest_read_32(SIZE), needed);
    assert_eq!(wnet_get_user_a(&mut cpu, &args), Some(0));
    let mut actual = [0; 12];
    cpu.bus.guest_read_bytes(BUFFER + 128, &mut actual);
    assert_eq!(actual, expected);
}

#[test]
fn wnet_get_user_reports_inaccessible_pointers_without_faulting_the_caller() {
    use super::memory::{Memory, Pool, USER};
    use crate::cpu::paging::GuestPaging;

    const BUFFER: u32 = 0x80000;
    const SIZE: u32 = 0x81000;
    const RESOURCE: u32 = 0x82000;
    const READ_ONLY: u32 = 0x83000;
    const BAD: u32 = 0x85000;
    let mut cpu = Cpu::new(".".into());
    cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
    let mut memory = Memory::new(&mut cpu.bus).unwrap();
    memory.map(&mut cpu.bus, READ_ONLY, READ_ONLY, USER).unwrap();
    memory.map(&mut cpu.bus, BAD, BAD, 0).unwrap();
    // Windows keeps A20 enabled to reach the page tables above 1 MB.
    cpu.bus.set_a20(true);
    cpu.bus.guest_paging = Some(GuestPaging {
        cr3: memory.cr3,
        user: true,
        write_protect: false,
        pse: false,
    });
    cpu.bus.win32.processes.push(Default::default());
    super::process(&mut cpu).memory = memory;
    super::process(&mut cpu).tib = 0x70000;
    cpu.bus.guest_write_bytes(RESOURCE, b"C:\0");
    let mut results = String::new();
    for (tag, resource, buffer, size, room) in [
        ("local-ro-size", 0, BUFFER, READ_ONLY, 128),
        ("named-ro-size", RESOURCE, BUFFER, READ_ONLY, 128),
        ("local-ro-buffer", 0, READ_ONLY, SIZE, 128),
        ("named-ro-buffer", RESOURCE, READ_ONLY, SIZE, 128),
        ("short-ro-size", 0, BUFFER, READ_ONLY, 2),
        ("unreadable-resource", BAD, BUFFER, SIZE, 128),
        ("local-edge", 0, BAD - 8, SIZE, 128),
        ("named-edge", RESOURCE, BAD - 8, SIZE, 128),
        ("split-buffer", 0, BAD - 2, SIZE, 128),
    ] {
        // The first megabyte is identity mapped, including the page
        // made read-only above. Seed its physical bytes directly.
        cpu.bus.write_32(size as usize, room);
        cpu.bus.write_8(buffer as usize, b'#');
        super::set_last_error(&mut cpu, 4242);
        let rc = wnet_get_user_a(&mut cpu, &[resource, buffer, size]).unwrap();
        assert!(!cpu.bus.guest_faulted(), "{tag}");
        let error = super::last_error(&mut cpu);
        let len = cpu.bus.guest_read_32(size);
        let first = match cpu.bus.guest_read_8(buffer) {
            0 => 0,
            b'#' => 1,
            _ => 2,
        };
        use std::fmt::Write;
        writeln!(results, "{tag} {rc} {error} {len} {first}").unwrap();
    }
    results.push_str("done\n");
    let reference = include_str!("../../tests/win32/data/wnetptr.txt");
    assert_eq!(results, reference.replace("\r\n", "\n"));

    cpu.bus.guest_fault = Some((SIZE, 0));
    cpu.bus.guest_fault_waits = true;
    assert_eq!(wnet_get_user_a(&mut cpu, &[0, BUFFER, SIZE]), None);
    assert_eq!(cpu.bus.guest_fault, Some((SIZE, 0)));
}
