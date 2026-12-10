//! WINSPOOL.DRV: the print spooler's functions, as far as programs ask
//! it which ports and printers there are. InstallShield's engine imports
//! EnumPortsA, and Motocross Madness's licence screen EnumPrintersA, to
//! offer its Print button. The ports are those Windows 98 SE lists on a
//! machine without printers or a network, and the printers the built-in
//! Windows' printer (gdi32/print.rs), while it has one. OpenPrinterA,
//! ClosePrinter and DocumentPropertiesA open that printer and give its
//! DEVMODEA; Setup Factory 7's runtime imports them.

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
    stdcall("OpenPrinterA", 183, 3, open_printer_a),
    stdcall("ClosePrinter", 122, 1, close_printer),
    stdcall("DocumentPropertiesA", 145, 6, document_properties_a),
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

/// The handle OpenPrinterA gives the printer. There is one printer and
/// nothing is kept for an open handle, so every open gives the same one.
const PRINTER_HANDLE: u32 = 0x5052_0001;

const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_PRINTER_NAME: u32 = 1801;

/// Whether the string at `name` is the built-in Windows' printer's name
/// (case ignored), while there is a printer.
fn names_printer(cpu: &mut Cpu, name: u32) -> bool {
    name != 0 && cpu.bus.windows_printer() && {
        let bytes = cpu.bus.guest_read_asciiz(name, 0x1_0000);
        crate::dosstr::from_bytes(&bytes).eq_ignore_ascii_case(super::gdi32::print::DEVICE)
    }
}

/// OpenPrinterA(name, handle, defaults): the printer's handle in
/// `handle`, when the built-in Windows has a printer and `name` is its
/// name (case ignored); else 0 there, and FALSE with
/// ERROR_INVALID_PRINTER_NAME.
fn open_printer_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, handle, _defaults] = args else {
        unreachable!()
    };
    if handle == 0 || !cpu.bus.guest_probe(handle, 4, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    if !names_printer(cpu, name) {
        cpu.bus.guest_write_32(handle, 0);
        return fail(cpu, ERROR_INVALID_PRINTER_NAME);
    }
    cpu.bus.guest_write_32(handle, PRINTER_HANDLE);
    Some(1)
}

/// ClosePrinter(handle): TRUE for the printer's handle, else FALSE with
/// ERROR_INVALID_HANDLE.
fn close_printer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] != PRINTER_HANDLE {
        return fail(cpu, ERROR_INVALID_HANDLE);
    }
    Some(1)
}

/// DocumentPropertiesA's modes: copy the DEVMODEA to the output buffer,
/// and take the input buffer's changes.
const DM_OUT_BUFFER: u32 = 2;
const DM_IN_BUFFER: u32 = 8;
/// What it returns for a mode that changes or asks for nothing, and when
/// it fails.
const IDOK: u32 = 1;
const FAILED: u32 = u32::MAX;

/// DocumentPropertiesA(window, printer, device, output, input, mode): the
/// size of the printer's DEVMODEA for mode 0; else IDOK, with the DEVMODEA
/// in `output` for DM_OUT_BUFFER, its orientation the one of `input` for
/// DM_IN_BUFFER. The printer has no settings dialog, so DM_IN_PROMPT shows
/// none and gives IDOK. Windows 98 SE accepts a null handle with the
/// printer's name. If that lookup fails it leaves last error alone. An
/// invalid non-null handle gives -1 with ERROR_INVALID_HANDLE
/// (tests/win32/data/win98-printer-name.c).
fn document_properties_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use super::gdi32::print;
    let &[_window, printer, device, output, input, mode] = args else {
        unreachable!()
    };
    if printer == 0 {
        if !names_printer(cpu, device) {
            return Some(FAILED);
        }
    } else if printer != PRINTER_HANDLE || !cpu.bus.windows_printer() {
        super::set_last_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FAILED);
    }
    let landscape = mode & DM_IN_BUFFER != 0 && print::landscape(cpu, input);
    let devmode = print::devmode(cpu, landscape);
    if mode == 0 {
        return Some(devmode.len() as u32);
    }
    if mode & DM_OUT_BUFFER != 0 {
        if output == 0 || !cpu.bus.guest_probe(output, devmode.len(), true) {
            super::set_last_error(cpu, ERROR_NOACCESS);
            return Some(FAILED);
        }
        cpu.bus.guest_write_bytes(output, &devmode);
    }
    Some(IDOK)
}

fn fail(cpu: &mut Cpu, code: u32) -> Option<u32> {
    super::set_last_error(cpu, code);
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printer::PrinterOutput;
    use crate::win32::gdi32::print::{DEVICE, devmode};
    use crate::win32::{Process, last_error, set_last_error};

    #[test]
    fn document_properties_finds_a_printer_by_name_without_a_handle() {
        let mut cpu = Cpu::new(crate::test_dir::path("document-properties-printer-name"));
        cpu.bus.win32.processes.push(Process {
            tib: 0x81000,
            ..Default::default()
        });
        cpu.bus.printer_settings.output = PrinterOutput::Pdf;
        let name = 0x7000;
        let output = 0x8000;
        cpu.bus
            .guest_write_bytes(name, format!("{DEVICE}\0").as_bytes());
        set_last_error(&mut cpu, 4242);
        let size = document_properties_a(&mut cpu, &[0, 0, name, 0, 0, 0]).unwrap();
        assert_eq!(size, devmode(&cpu, false).len() as u32);
        assert_eq!(last_error(&mut cpu), 4242);
        assert_eq!(
            document_properties_a(&mut cpu, &[0, 0, name, output, 0, DM_OUT_BUFFER]),
            Some(IDOK)
        );
        assert_eq!(last_error(&mut cpu), 4242);

        assert_eq!(
            document_properties_a(&mut cpu, &[0, 0, 0, 0, 0, 0]),
            Some(FAILED)
        );
        assert_eq!(last_error(&mut cpu), 4242);
        assert_eq!(
            document_properties_a(&mut cpu, &[0, 0x1234, name, 0, 0, 0]),
            Some(FAILED)
        );
        assert_eq!(last_error(&mut cpu), ERROR_INVALID_HANDLE);
    }
}
