//! WINSPOOL.DRV: the print spooler's functions, as far as programs ask
//! it which ports and printers there are. InstallShield's engine imports
//! EnumPortsA, and Motocross Madness's licence screen EnumPrintersA, to
//! offer its Print button. The ports are those Windows 98 SE lists on a
//! machine without printers or a network, and the printers the built-in
//! Windows' printer (gdi32/print.rs), while it has one.

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "WINSPOOL.DRV",
    base: 0xBFEA_0000,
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
    stdcall("EnumPortsA", 155, 6, enum_ports_a),
    stdcall("EnumPrintersA", 163, 7, enum_printers_a),
];

const ERROR_INVALID_LEVEL: u32 = 124;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_NOACCESS: u32 = 998;

/// PORT_INFO_2's fPortType: PORT_TYPE_WRITE, and PORT_TYPE_READ.
const PORT_TYPE_WRITE: u32 = 0x1;
const PORT_TYPE_READ_WRITE: u32 = 0x3;

/// The ports, with the description and type PORT_INFO_2 gives each, in
/// Windows 98 SE's order.
const PORTS: [(&str, &str, u32); 4] = [
    ("FILE:", "Creates a file on disk", PORT_TYPE_WRITE),
    ("LPT1:", "Printer Port", PORT_TYPE_READ_WRITE),
    ("COM1:", "Communications Port", PORT_TYPE_READ_WRITE),
    ("COM2:", "Communications Port", PORT_TYPE_READ_WRITE),
];
/// The monitor PORT_INFO_2 names for each port.
const MONITOR: &str = "Local Port";

/// EnumPortsA(server, level, buffer, size, needed, returned): the ports,
/// as PORT_INFO_1 (their names) or PORT_INFO_2, with the strings after
/// the structures. A buffer too small for them gets nothing, and the size
/// needed is in `needed`.
fn enum_ports_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_server, level, buffer, size, needed, returned] = args else {
        unreachable!()
    };
    let entry = match level {
        1 => 4,
        2 => 20,
        _ => return fail(cpu, ERROR_INVALID_LEVEL),
    };
    // The structures, then each one's strings.
    let mut strings: Vec<&str> = Vec::new();
    for (name, description, _) in PORTS {
        strings.push(name);
        if level == 2 {
            strings.extend([MONITOR, description]);
        }
    }
    let structs = entry * PORTS.len() as u32;
    let total = structs + strings.iter().map(|s| s.len() as u32 + 1).sum::<u32>();
    if needed == 0 || !cpu.bus.guest_probe(needed, 4, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    cpu.bus.guest_write_32(needed, total);
    if returned != 0 && cpu.bus.guest_probe(returned, 4, true) {
        cpu.bus.guest_write_32(returned, 0);
    }
    if size < total || buffer == 0 {
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    if !cpu.bus.guest_probe(buffer, total as usize, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    let mut text = buffer + structs;
    let mut place = |cpu: &mut Cpu, s: &str| {
        cpu.bus
            .guest_write_bytes(text, &[s.as_bytes(), &[0]].concat());
        text += s.len() as u32 + 1;
        text - s.len() as u32 - 1
    };
    for (i, (name, description, kind)) in PORTS.iter().enumerate() {
        let at = buffer + i as u32 * entry;
        let name = place(cpu, name);
        cpu.bus.guest_write_32(at, name);
        if level == 2 {
            let monitor = place(cpu, MONITOR);
            let description = place(cpu, description);
            cpu.bus.guest_write_32(at + 4, monitor);
            cpu.bus.guest_write_32(at + 8, description);
            cpu.bus.guest_write_32(at + 12, *kind);
            cpu.bus.guest_write_32(at + 16, 0);
        }
    }
    if returned != 0 && cpu.bus.guest_probe(returned, 4, true) {
        cpu.bus.guest_write_32(returned, PORTS.len() as u32);
    }
    Some(1)
}

/// EnumPrintersA's flags: the default printer (Windows 95 and 98 only),
/// the local ones, those of the server `name` names, and of those only
/// the shared ones.
const PRINTER_ENUM_DEFAULT: u32 = 0x1;
const PRINTER_ENUM_LOCAL: u32 = 0x2;
const PRINTER_ENUM_NAME: u32 = 0x8;
const PRINTER_ENUM_SHARED: u32 = 0x20;
/// PRINTER_INFO_1's flags: a printer, drawn with the printer's icon.
const PRINTER_ENUM_ICON8: u32 = 0x0080_0000;
/// The printer's attributes: the default printer, and a local one.
const PRINTER_ATTRIBUTE_DEFAULT: u32 = 0x4;
const PRINTER_ATTRIBUTE_LOCAL: u32 = 0x40;

/// A field of a PRINTER_INFO structure: a number, a string after the
/// structures (None for a null pointer), or the printer's DEVMODEA.
enum Field {
    Num(u32),
    Str(Option<String>),
    DevMode,
}

/// EnumPrintersA(flags, name, level, buffer, size, needed, returned): the
/// built-in Windows' printer, when there is one and the flags ask for the
/// default printer, the local ones, or those of the local machine (a
/// null or empty `name`), as PRINTER_INFO_1, 2 or 5, the levels Windows
/// 98 has. Other flags find no printer, as on a machine without a
/// network, and so does PRINTER_ENUM_SHARED, since the printer isn't
/// shared. The structures come first in the buffer, then the DEVMODEA
/// of PRINTER_INFO_2, then the strings. A buffer too small for them gets
/// nothing, and the size needed is in `needed`.
fn enum_printers_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use super::gdi32::print::{self, DEVICE, DRIVER, PORT};
    let &[flags, name, level, buffer, size, needed, returned] = args else {
        unreachable!()
    };
    if !matches!(level, 1 | 2 | 5) {
        return fail(cpu, ERROR_INVALID_LEVEL);
    }
    let local = name == 0 || cpu.bus.guest_read_8(name) == 0;
    let shared_only = flags & PRINTER_ENUM_SHARED != 0;
    let asked = flags & (PRINTER_ENUM_DEFAULT | PRINTER_ENUM_LOCAL) != 0
        || (flags & PRINTER_ENUM_NAME != 0 && local);
    let asked = asked && !shared_only;
    let attributes = PRINTER_ATTRIBUTE_DEFAULT | PRINTER_ATTRIBUTE_LOCAL;
    let s = |v: &str| Field::Str(Some(v.to_string()));
    let fields: Vec<Field> = if !(asked && cpu.bus.windows_printer()) {
        Vec::new()
    } else {
        match level {
            1 => vec![
                Field::Num(PRINTER_ENUM_ICON8),
                s(&format!("{DEVICE},{DRIVER},{PORT}")),
                s(DEVICE),
                s(""),
            ],
            2 => vec![
                Field::Str(None),
                s(DEVICE),
                s(""),
                s(PORT),
                s(DRIVER),
                s(""),
                s(""),
                Field::DevMode,
                s(""),
                s("WinPrint"),
                s("RAW"),
                s(""),
                Field::Num(0),
                Field::Num(attributes),
                Field::Num(0),
                Field::Num(0),
                Field::Num(0),
                Field::Num(0),
                Field::Num(0),
                Field::Num(0),
                Field::Num(0),
            ],
            // The timeouts WIN.INI's [PrinterPorts] line gives, 15 and 45
            // seconds, in milliseconds.
            _ => vec![
                s(DEVICE),
                s(PORT),
                Field::Num(attributes),
                Field::Num(15_000),
                Field::Num(45_000),
            ],
        }
    };
    let count = !fields.is_empty() as u32;
    let devmode = if fields.iter().any(|f| matches!(f, Field::DevMode)) {
        print::devmode(cpu, false)
    } else {
        Vec::new()
    };
    let structs = 4 * fields.len() as u32;
    let strings: u32 = fields
        .iter()
        .map(|f| match f {
            Field::Str(Some(v)) => v.len() as u32 + 1,
            _ => 0,
        })
        .sum();
    let total = structs + devmode.len() as u32 + strings;
    if needed == 0 || !cpu.bus.guest_probe(needed, 4, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    cpu.bus.guest_write_32(needed, total);
    if returned != 0 && cpu.bus.guest_probe(returned, 4, true) {
        cpu.bus.guest_write_32(returned, 0);
    }
    if size < total || (buffer == 0 && total != 0) {
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    if total != 0 && !cpu.bus.guest_probe(buffer, total as usize, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    let devmode_at = buffer + structs;
    cpu.bus.guest_write_bytes(devmode_at, &devmode);
    let mut text = devmode_at + devmode.len() as u32;
    for (i, f) in fields.iter().enumerate() {
        let value = match f {
            Field::Num(v) => *v,
            Field::Str(None) => 0,
            Field::Str(Some(v)) => {
                cpu.bus
                    .guest_write_bytes(text, &[v.as_bytes(), &[0]].concat());
                text += v.len() as u32 + 1;
                text - v.len() as u32 - 1
            }
            Field::DevMode => devmode_at,
        };
        cpu.bus.guest_write_32(buffer + 4 * i as u32, value);
    }
    if returned != 0 && cpu.bus.guest_probe(returned, 4, true) {
        cpu.bus.guest_write_32(returned, count);
    }
    Some(1)
}

fn fail(cpu: &mut Cpu, code: u32) -> Option<u32> {
    super::set_last_error(cpu, code);
    Some(0)
}
