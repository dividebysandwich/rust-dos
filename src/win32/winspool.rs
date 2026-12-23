//! WINSPOOL.DRV: the print spooler's functions, as far as programs ask
//! it which ports and printers there are. InstallShield's engine imports
//! EnumPortsA, and Motocross Madness's licence screen EnumPrintersA, to
//! offer its Print button. The ports are those Windows 98 SE lists on a
//! machine without printers or a network, and the printers the built-in
//! Windows' printer (gdi32/print.rs), while it has one. OpenPrinterA,
//! ClosePrinter and DocumentPropertiesA open that printer and give its
//! DEVMODEA; Setup Factory 7's runtime imports them. GetPrinterA and
//! SetPrinterA read and change its settings: Deer Hunter 2 turns the paper
//! to landscape with them to print its trophy room, and back. What the two
//! do is what `fixtures/probe-set-printer` logged on Windows 98 SE.
//! DeviceCapabilitiesA says what the printer can do.

use super::gdi32::print;
use super::registry::{self, HKEY_LOCAL_MACHINE, REG_BINARY, REG_DWORD};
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
    stdcall("GetPrinterA", 175, 5, get_printer_a),
    stdcall("SetPrinterA", 197, 4, set_printer_a),
    stdcall("DeviceCapabilitiesA", 143, 5, device_capabilities_a),
];

const ERROR_INVALID_LEVEL: u32 = 124;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_NOACCESS: u32 = 998;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_INVALID_PRINTER_COMMAND: u32 = 1803;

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

/// The text of the value `name` in the printer's registry key, or None
/// (a null pointer in the structures) when it is empty or not there.
fn printer_text(cpu: &mut Cpu, name: &str) -> Field {
    let text = registry::string_value(cpu, HKEY_LOCAL_MACHINE, &print::registry_key(), name);
    Field::Str(text.filter(|t| !t.is_empty()))
}

/// The built-in Windows' printer as PRINTER_INFO_1, 2 or 5 (`level`), the
/// levels Windows 98 has. An empty string is a null pointer there.
fn printer_info(cpu: &mut Cpu, level: u32) -> Vec<Field> {
    use print::{DEVICE, DRIVER, PORT};
    let attributes = PRINTER_ATTRIBUTE_DEFAULT | PRINTER_ATTRIBUTE_LOCAL;
    let s = |v: &str| Field::Str(Some(v.to_string()));
    let comment = printer_text(cpu, COMMENT);
    let location = printer_text(cpu, LOCATION);
    match level {
        1 => {
            let place = match &location {
                Field::Str(Some(place)) => place,
                _ => "",
            };
            vec![
                Field::Num(PRINTER_ENUM_ICON8),
                s(&format!("{DEVICE},{DRIVER},{place}")),
                s(DEVICE),
                comment,
            ]
        }
        2 => vec![
            Field::Str(None),
            s(DEVICE),
            Field::Str(None),
            s(PORT),
            s(DRIVER),
            comment,
            location,
            Field::DevMode,
            Field::Str(None),
            s("WinPrint"),
            s("RAW"),
            Field::Str(None),
            Field::Num(0),
            Field::Num(attributes),
            Field::Num(0),
            Field::Num(0),
            Field::Num(0),
            Field::Num(0),
            Field::Num(printer_status(cpu)),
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
}

/// Write `fields`, a PRINTER_INFO structure or nothing, to the `size`
/// bytes at `buffer`: the structure first, then the DEVMODEA of
/// PRINTER_INFO_2, then the strings. The size needed goes to `needed`,
/// unless that is 0. A buffer too small for them gets nothing: an error
/// code then.
fn write_info(
    cpu: &mut Cpu,
    fields: &[Field],
    buffer: u32,
    size: u32,
    needed: u32,
) -> Result<(), u32> {
    let devmode = if fields.iter().any(|f| matches!(f, Field::DevMode)) {
        print::devmode(cpu, None)
    } else {
        Vec::new()
    };
    let structs = 4 * fields.len() as u32;
    let texts: Vec<Vec<u8>> = fields
        .iter()
        .map(|f| match f {
            Field::Str(Some(v)) => [&crate::dosstr::to_bytes(v)[..], &[0]].concat(),
            _ => Vec::new(),
        })
        .collect();
    let strings: u32 = texts.iter().map(|t| t.len() as u32).sum();
    let total = structs + devmode.len() as u32 + strings;
    if needed != 0 {
        cpu.bus.guest_write_32(needed, total);
    }
    if size < total || (buffer == 0 && total != 0) {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }
    if total != 0 && !cpu.bus.guest_probe(buffer, total as usize, true) {
        return Err(ERROR_NOACCESS);
    }
    let devmode_at = buffer + structs;
    cpu.bus.guest_write_bytes(devmode_at, &devmode);
    let mut text = devmode_at + devmode.len() as u32;
    for (i, (f, bytes)) in fields.iter().zip(&texts).enumerate() {
        let value = match f {
            Field::Num(v) => *v,
            Field::Str(None) => 0,
            Field::Str(Some(_)) => {
                cpu.bus.guest_write_bytes(text, bytes);
                text += bytes.len() as u32;
                text - bytes.len() as u32
            }
            Field::DevMode => devmode_at,
        };
        cpu.bus.guest_write_32(buffer + 4 * i as u32, value);
    }
    Ok(())
}

/// EnumPrintersA(flags, name, level, buffer, size, needed, returned): the
/// built-in Windows' printer, when there is one and the flags ask for the
/// default printer, the local ones, or those of the local machine (a
/// null or empty `name`), as PRINTER_INFO_1, 2 or 5. Other flags find no
/// printer, as on a machine without a network, and so does
/// PRINTER_ENUM_SHARED, since the printer isn't shared.
fn enum_printers_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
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
    let fields = if asked && cpu.bus.windows_printer() {
        printer_info(cpu, level)
    } else {
        Vec::new()
    };
    if needed == 0 || !cpu.bus.guest_probe(needed, 4, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    let returned = Some(returned).filter(|&at| at != 0 && cpu.bus.guest_probe(at, 4, true));
    if let Some(at) = returned {
        cpu.bus.guest_write_32(at, 0);
    }
    if let Err(code) = write_info(cpu, &fields, buffer, size, needed) {
        return fail(cpu, code);
    }
    if let Some(at) = returned {
        cpu.bus.guest_write_32(at, !fields.is_empty() as u32);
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
        crate::dosstr::from_bytes(&bytes).eq_ignore_ascii_case(print::DEVICE)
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

/// The values of the printer's registry key that SetPrinterA sets beside
/// its DEVMODEA: its comment, its location and its status.
const COMMENT: &str = "Description";
const LOCATION: &str = "Location";
const STATUS: &str = "Status";

/// PRINTER_INFO_2's status of a paused printer.
const PRINTER_STATUS_PAUSED: u32 = 1;

fn printer_status(cpu: &mut Cpu) -> u32 {
    let key = print::registry_key();
    registry::value_data(cpu, HKEY_LOCAL_MACHINE, &key, STATUS, REG_DWORD)
        .and_then(|data| Some(u32::from_le_bytes(data.try_into().ok()?)))
        .unwrap_or(0)
}

/// GetPrinterA(printer, level, buffer, size, needed): the printer as
/// PRINTER_INFO_1, 2 or 5, and the size that takes in `needed`, which can
/// be null. TRUE sets the last error to 0. Levels 3 and 4 fail with
/// ERROR_NOT_SUPPORTED and leave `needed` alone. Windows 98 SE has no
/// other level either, but answers TRUE with 0 bytes needed when there is
/// no buffer, and faults when there is one; here that gives TRUE and 0
/// bytes needed too, and the buffer is left alone. It also faults at level
/// 2 for a null buffer with a size, which is one too small here.
fn get_printer_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[printer, level, buffer, size, needed] = args else {
        unreachable!()
    };
    if printer != PRINTER_HANDLE || !cpu.bus.windows_printer() {
        return fail(cpu, ERROR_INVALID_HANDLE);
    }
    let fields = match level {
        1 | 2 | 5 => printer_info(cpu, level),
        3 | 4 => return fail(cpu, ERROR_NOT_SUPPORTED),
        _ => Vec::new(),
    };
    if needed != 0 && !cpu.bus.guest_probe(needed, 4, true) {
        return fail(cpu, ERROR_NOACCESS);
    }
    if let Err(code) = write_info(cpu, &fields, buffer, size, needed) {
        return fail(cpu, code);
    }
    super::set_last_error(cpu, 0);
    Some(1)
}

/// SetPrinterA(printer, level, info, command): change the printer.
///
/// - Level 0 takes a command: PRINTER_CONTROL_PAUSE (1), which GetPrinterA
///   shows in the status, RESUME (2), PURGE (3) and SET_STATUS (4). The
///   built-in Windows' printer holds no jobs, so the pages of a paused one
///   still go out.
/// - Level 2 takes a PRINTER_INFO_2. Its DEVMODEA, when it has one,
///   becomes the printer's, which GetPrinterA, EnumPrintersA and
///   DocumentPropertiesA give from then on, and which a DC made without
///   one has. It takes the comment and the location too. The printer stays
///   the default one, as on Windows 98 SE. What else the structure has
///   isn't looked at here: the printer has one name, port and driver, and
///   no jobs that a priority or a time would hold back.
/// - Level 5 takes a PRINTER_INFO_5 and changes nothing here.
///
/// TRUE sets the last error to 0. No window gets a message.
fn set_printer_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[printer, level, info, command] = args else {
        unreachable!()
    };
    if printer != PRINTER_HANDLE || !cpu.bus.windows_printer() {
        return fail(cpu, ERROR_INVALID_HANDLE);
    }
    let key = print::registry_key();
    let set = |cpu: &mut Cpu, name: &str, kind: u32, data: Vec<u8>| {
        registry::set_value_now(cpu, HKEY_LOCAL_MACHINE, &key, name, kind, data)
    };
    match level {
        0 => {
            let old = printer_status(cpu);
            let status = match command {
                0 => return fail(cpu, ERROR_INVALID_PRINTER_COMMAND),
                1 => old | PRINTER_STATUS_PAUSED,
                2 => old & !PRINTER_STATUS_PAUSED,
                3 => old,
                // The status itself is in `info`'s place. Only a pause and
                // a resume change whether the printer is paused.
                4 => info & !PRINTER_STATUS_PAUSED | old & PRINTER_STATUS_PAUSED,
                _ => return fail(cpu, ERROR_INVALID_PARAMETER),
            };
            set(cpu, STATUS, REG_DWORD, status.to_le_bytes().to_vec());
        }
        2 | 5 if info == 0 => return fail(cpu, ERROR_INVALID_PARAMETER),
        2 => {
            if !cpu.bus.guest_probe(info, 84, false) {
                return fail(cpu, ERROR_NOACCESS);
            }
            // All is read before anything is set: a pointer that faults
            // leaves the printer as it was.
            let texts = [(20, COMMENT), (24, LOCATION)].map(|(at, name)| {
                let text = match cpu.bus.guest_read_32(info + at) {
                    0 => String::new(),
                    at => crate::dosstr::from_bytes(&cpu.bus.guest_read_asciiz(at, 0x1_0000)),
                };
                (name, text)
            });
            if cpu.bus.guest_faulted() {
                return Some(0);
            }
            let devmode = cpu.bus.guest_read_32(info + 28);
            if devmode != 0 {
                if !cpu.bus.guest_probe(devmode, 40, false) {
                    return fail(cpu, ERROR_NOACCESS);
                }
                // dmSize and dmDriverExtra.
                let public = cpu.bus.guest_read_16(devmode + 36) as usize;
                let size = public + cpu.bus.guest_read_16(devmode + 38) as usize;
                if !cpu.bus.guest_probe(devmode, size, false) {
                    return fail(cpu, ERROR_NOACCESS);
                }
                let mut bytes = vec![0; size];
                cpu.bus.guest_read_bytes(devmode, &mut bytes);
                // One with a dmSize of 0 changes nothing.
                if public != 0 {
                    set(cpu, print::DEFAULT_DEVMODE, REG_BINARY, bytes);
                }
            }
            for (name, text) in texts {
                registry::set_string_now(cpu, HKEY_LOCAL_MACHINE, &key, name, &text);
            }
        }
        5 => {}
        _ => return fail(cpu, ERROR_INVALID_LEVEL),
    }
    super::set_last_error(cpu, 0);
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
    let landscape = (mode & DM_IN_BUFFER != 0).then(|| print::landscape(cpu, input));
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

/// DeviceCapabilitiesA(device, port, capability, output, devmode): what
/// the printer can do, written to `output` if there is one, for the
/// capabilities that give a list; -1 for one it doesn't know and for
/// another printer. It leaves the last error alone and doesn't look at the
/// port (fixtures/probe-device-capabilities). The answers are those of the
/// built-in printer, which has the one paper and resolution of
/// `[printer]`: Simba's Pride Active Play asks for the resolutions before
/// it prints.
fn device_capabilities_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::printer::Paper;
    const DC_FIELDS: u32 = 1;
    const DC_PAPERS: u32 = 2;
    const DC_PAPERSIZE: u32 = 3;
    const DC_MINEXTENT: u32 = 4;
    const DC_MAXEXTENT: u32 = 5;
    const DC_BINS: u32 = 6;
    const DC_DUPLEX: u32 = 7;
    const DC_SIZE: u32 = 8;
    const DC_EXTRA: u32 = 9;
    const DC_VERSION: u32 = 10;
    const DC_DRIVER: u32 = 11;
    const DC_BINNAMES: u32 = 12;
    const DC_ENUMRESOLUTIONS: u32 = 13;
    const DC_TRUETYPE: u32 = 15;
    const DC_PAPERNAMES: u32 = 16;
    const DC_ORIENTATION: u32 = 17;
    const DC_COPIES: u32 = 18;
    const DC_BINADJUST: u32 = 19;
    const DC_EMF_COMPLIANT: u32 = 20;
    const DCTT_BITMAP: u32 = 1;
    let &[device, _port, capability, output, _devmode] = args else {
        unreachable!()
    };
    if !names_printer(cpu, device) {
        return Some(FAILED);
    }
    let devmode = print::devmode(cpu, None);
    let word = |at: usize| u32::from(u16::from_le_bytes([devmode[at], devmode[at + 1]]));
    // In tenths of a millimetre.
    let (width, height, name) = match cpu.bus.printer_settings.paper {
        Paper::Letter => (2159, 2794, "Letter"),
        Paper::Legal => (2159, 3556, "Legal"),
        Paper::A4 => (2100, 2970, "A4"),
        Paper::Custom(w, h) => (w * 254 / 100, h * 254 / 100, "Custom"),
    };
    let string = |s: &str| [s.as_bytes(), &[0]].concat();
    let two = |a: u32, b: u32| [a.to_le_bytes(), b.to_le_bytes()].concat();
    // The answer, and the list's one entry.
    // `capability` is a WORD.
    let (answer, entry) = match capability & 0xFFFF {
        DC_FIELDS => (print::driver_fields(cpu), Vec::new()),
        DC_PAPERS => (1, devmode[46..48].to_vec()),
        DC_PAPERSIZE => (1, two(width, height)),
        DC_MINEXTENT | DC_MAXEXTENT => (height << 16 | width, Vec::new()),
        DC_BINS => (1, vec![1, 0]),
        DC_BINNAMES => (1, string("Paper tray")),
        DC_SIZE => (word(36), Vec::new()),
        DC_EXTRA => (word(38), Vec::new()),
        DC_VERSION => (word(32), Vec::new()),
        DC_DRIVER => (word(34), Vec::new()),
        DC_ENUMRESOLUTIONS => {
            let dpi = print::dpi(cpu);
            (1, two(dpi, dpi))
        }
        DC_TRUETYPE => (DCTT_BITMAP, Vec::new()),
        DC_PAPERNAMES => (1, string(name)),
        DC_ORIENTATION => (90, Vec::new()),
        DC_COPIES | DC_EMF_COMPLIANT => (1, Vec::new()),
        // And the two after DC_COLLATE, as on Windows 98 SE.
        DC_DUPLEX | DC_BINADJUST | 23 | 24 => (0, Vec::new()),
        _ => return Some(FAILED),
    };
    if output != 0 && !entry.is_empty() {
        if !cpu.bus.guest_probe(output, entry.len(), true) {
            return Some(FAILED);
        }
        cpu.bus.guest_write_bytes(output, &entry);
    }
    Some(answer)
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
        assert_eq!(size, devmode(&mut cpu, None).len() as u32);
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

    /// A machine with a printer and a process, and a buffer.
    fn printer_machine(name: &str) -> (Box<Cpu>, u32) {
        let mut cpu = Cpu::new(crate::test_dir::path(name));
        cpu.bus.win32.processes.push(Process {
            tib: 0x81000,
            ..Default::default()
        });
        cpu.bus.printer_settings.output = PrinterOutput::Pdf;
        (cpu, 0x8000)
    }

    const ORIENTATION: u32 = 44;
    const QUALITY: u32 = 58;

    /// The resolutions Simba's Pride Active Play asks for, the paper as
    /// `[printer]` has it, and the answers that Windows 98 SE gives
    /// whatever the printer is (fixtures/probe-device-capabilities).
    #[test]
    fn device_capabilities_are_the_printers() {
        let (mut cpu, out) = printer_machine("device-capabilities");
        cpu.bus.printer_settings.paper = crate::printer::Paper::A4;
        let (name, other) = (0x7000, 0x7100);
        cpu.bus
            .guest_write_bytes(name, format!("{DEVICE}\0").as_bytes());
        cpu.bus.guest_write_bytes(other, b"No printer\0");
        set_last_error(&mut cpu, 4242);
        let mut ask = |device: u32, capability: u32, out: u32| {
            device_capabilities_a(&mut cpu, &[device, 0, capability, out, 0]).unwrap()
        };
        let (resolutions, paper, size) = (13, 2, 3);
        assert_eq!(ask(name, resolutions, 0), 1);
        assert_eq!(ask(name, resolutions, out), 1);
        assert_eq!(ask(name, paper, out + 8), 1);
        assert_eq!(ask(name, size, out + 12), 1);
        assert_eq!(ask(name, 10, 0), 0x400, "DC_VERSION");
        assert_eq!(ask(name, 0xABCD_000A, 0), 0x400, "a WORD");
        assert_eq!(ask(name, 17, 0), 90, "DC_ORIENTATION");
        for unknown in [0, 14, 21, 30] {
            assert_eq!(ask(name, unknown, 0), FAILED, "{unknown}");
        }
        for device in [other, 0] {
            assert_eq!(ask(device, resolutions, 0), FAILED);
        }
        let dpi = print::dpi(&cpu);
        let written = [0, 4, 12, 16].map(|at| cpu.bus.guest_read_32(out + at));
        assert_eq!(written, [dpi, dpi, 2100, 2970]);
        assert_eq!(cpu.bus.guest_read_16(out + 8), 9, "DMPAPER_A4");
        assert_eq!(last_error(&mut cpu), 4242);
    }

    /// What Deer Hunter 2 does to print its trophy room: it asks for the
    /// size of PRINTER_INFO_2, gets it twice, sets landscape and
    /// DMRES_LOW in one, makes a DC without a DEVMODE, and sets the other
    /// again (fixtures/probe-set-printer).
    #[test]
    fn set_printer_turns_the_paper_and_back() {
        let (mut cpu, needed) = printer_machine("set-printer-landscape");
        let (changed, kept, out) = (0x9000, 0xA000, 0xB000);
        let get = |cpu: &mut Cpu, buffer: u32, size: u32| {
            set_last_error(cpu, 4242);
            let r = get_printer_a(cpu, &[PRINTER_HANDLE, 2, buffer, size, needed]).unwrap();
            (r, last_error(cpu), cpu.bus.guest_read_32(needed))
        };
        let (r, error, size) = get(&mut cpu, 0, 0);
        assert_eq!((r, error), (0, ERROR_INSUFFICIENT_BUFFER));
        assert_eq!(get(&mut cpu, changed, size - 1).0, 0, "one byte short");
        assert_eq!(get(&mut cpu, changed, size), (1, 0, size));
        assert_eq!(get(&mut cpu, kept, size), (1, 0, size));
        let page = |cpu: &mut Cpu| {
            let hdc = print::create(cpu, true, 0);
            let p = cpu.bus.win32.gdi.dc(hdc).unwrap().print.0.clone().unwrap();
            p.printable()
        };
        let (w, h) = page(&mut cpu);
        assert!(w < h, "portrait at first: {w} by {h}");

        let mode = cpu.bus.guest_read_32(changed + 28);
        cpu.bus.guest_write_16(mode + ORIENTATION, 2);
        cpu.bus.guest_write_16(mode + QUALITY, -2i16 as u16);
        set_last_error(&mut cpu, 4242);
        let set = [PRINTER_HANDLE, 2, changed, 0];
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(last_error(&mut cpu), 0);
        assert_eq!(page(&mut cpu), (h, w), "landscape");
        let args = [0, PRINTER_HANDLE, 0, out, 0, DM_OUT_BUFFER];
        assert_eq!(document_properties_a(&mut cpu, &args), Some(IDOK));
        assert_eq!(cpu.bus.guest_read_16(out + ORIENTATION), 2);
        assert_eq!(cpu.bus.guest_read_16(out + QUALITY) as i16, -2);

        // A DEVMODEA that says nothing of the orientation leaves it, and so
        // does one with a dmSize of 0. The printer still can't print
        // copies, and says so (DC_FIELDS), but keeps the number. The
        // printer's own orientation counts without its bit in dmFields.
        let fields = print::driver_fields(&cpu);
        cpu.bus.guest_write_32(mode + 40, 0x100);
        cpu.bus.guest_write_16(mode + 54, 3);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(page(&mut cpu), (h, w), "landscape without its field");
        cpu.bus.guest_write_16(mode + ORIENTATION, 1);
        let both = DM_OUT_BUFFER | DM_IN_BUFFER;
        let args = [0, PRINTER_HANDLE, 0, out, mode, both];
        assert_eq!(document_properties_a(&mut cpu, &args), Some(IDOK));
        assert_eq!(cpu.bus.guest_read_16(out + ORIENTATION), 2);
        assert!(print::landscape(&mut cpu, mode));
        cpu.bus.guest_write_16(mode + ORIENTATION, 2);
        cpu.bus.guest_write_32(mode + 40, 0x101);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        let name = 0x7000;
        cpu.bus
            .guest_write_bytes(name, format!("{DEVICE}\0").as_bytes());
        let ask = [name, 0, 1, 0, 0];
        assert_eq!(device_capabilities_a(&mut cpu, &ask), Some(fields));
        let kept_mode = devmode(&mut cpu, None);
        assert_eq!((kept_mode[41] & 1, kept_mode[54]), (0, 3), "copies");
        cpu.bus.guest_write_16(mode + 36, 0);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(page(&mut cpu), (h, w), "still landscape");

        // One that is too short gives the driver's defaults.
        cpu.bus.guest_write_16(mode + 36, 66);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(page(&mut cpu), (w, h), "the defaults");
        cpu.bus.guest_write_16(mode + 36, 148);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(page(&mut cpu), (h, w), "landscape again");

        // A PRINTER_INFO_2 without a DEVMODEA leaves the printer's.
        cpu.bus.guest_write_32(changed + 28, 0);
        assert_eq!(set_printer_a(&mut cpu, &set), Some(1));
        assert_eq!(page(&mut cpu), (h, w), "still landscape");

        assert_eq!(
            set_printer_a(&mut cpu, &[PRINTER_HANDLE, 2, kept, 0]),
            Some(1)
        );
        assert_eq!(page(&mut cpu), (w, h), "portrait again");
    }

    /// The levels, commands and handles that Windows 98 SE refuses, with
    /// its errors, and the ones it takes.
    #[test]
    fn printer_calls_give_windows_errors() {
        let (mut cpu, needed) = printer_machine("set-printer-errors");
        let info = 0x9000;
        let get = |cpu: &mut Cpu, printer: u32, level: u32, size: u32| {
            set_last_error(cpu, 4242);
            cpu.bus.guest_write_32(needed, 0x7777);
            let buffer = if size == 0 { 0 } else { info };
            let r = get_printer_a(cpu, &[printer, level, buffer, size, needed]);
            (r.unwrap(), last_error(cpu), cpu.bus.guest_read_32(needed))
        };
        let h = PRINTER_HANDLE;
        assert_eq!(
            get(&mut cpu, 0x1234, 2, 0),
            (0, ERROR_INVALID_HANDLE, 0x7777)
        );
        assert_eq!(get(&mut cpu, 0, 7, 0), (0, ERROR_INVALID_HANDLE, 0x7777));
        for level in [3, 4] {
            assert_eq!(get(&mut cpu, h, level, 0), (0, ERROR_NOT_SUPPORTED, 0x7777));
        }
        for level in [0, 6] {
            assert_eq!(get(&mut cpu, h, level, 0), (1, 0, 0), "level {level}");
        }
        assert_eq!(get_printer_a(&mut cpu, &[h, 2, info, 0x800, 0]), Some(1));
        let set = |cpu: &mut Cpu, printer: u32, level: u32, info: u32, command: u32| {
            set_last_error(cpu, 4242);
            let r = set_printer_a(cpu, &[printer, level, info, command]);
            (r.unwrap(), last_error(cpu))
        };
        assert_eq!(set(&mut cpu, 0x1234, 2, info, 0), (0, ERROR_INVALID_HANDLE));
        assert_eq!(set(&mut cpu, h, 2, 0, 0), (0, ERROR_INVALID_PARAMETER));
        assert_eq!(set(&mut cpu, h, 1, info, 0), (0, ERROR_INVALID_LEVEL));
        assert_eq!(
            set(&mut cpu, h, 0, 0, 0),
            (0, ERROR_INVALID_PRINTER_COMMAND)
        );
        assert_eq!(set(&mut cpu, h, 0, 0, 5), (0, ERROR_INVALID_PARAMETER));
        assert_eq!(set(&mut cpu, h, 0, 0, 1), (1, 0), "pause");
        assert_eq!(printer_status(&mut cpu), PRINTER_STATUS_PAUSED);
        assert_eq!(set(&mut cpu, h, 0, 0x2_0000, 4), (1, 0), "toner low");
        assert_eq!(set(&mut cpu, h, 0, 0, 3), (1, 0), "purge");
        assert_eq!(printer_status(&mut cpu), 0x2_0001);
        assert_eq!(set(&mut cpu, h, 0, 0, 4), (1, 0), "no status");
        assert_eq!(printer_status(&mut cpu), PRINTER_STATUS_PAUSED);
        assert_eq!(set(&mut cpu, h, 0, 0x2_0000, 4), (1, 0), "toner low");
        assert_eq!(set(&mut cpu, h, 0, 0, 2), (1, 0), "resume");
        assert_eq!(printer_status(&mut cpu), 0x2_0000);
        assert_eq!(set(&mut cpu, h, 0, 1, 4), (1, 0), "not paused by this");
        assert_eq!(printer_status(&mut cpu), 0);
    }

    /// The comment and the location come back in PRINTER_INFO_2, and are
    /// null pointers before.
    #[test]
    fn set_printer_keeps_the_comment_and_the_location() {
        let (mut cpu, needed) = printer_machine("set-printer-comment");
        let (info, comment, place) = (0x9000, 0x7000, 0x7100);
        let get = [PRINTER_HANDLE, 2, info, 0x800, needed];
        assert_eq!(get_printer_a(&mut cpu, &get), Some(1));
        assert_eq!(cpu.bus.guest_read_32(info + 20), 0);
        assert_eq!(cpu.bus.guest_read_32(info + 24), 0);
        cpu.bus.guest_write_bytes(comment, b"A comment\0");
        cpu.bus.guest_write_bytes(place, b"A place\0");
        cpu.bus.guest_write_32(info + 20, comment);
        cpu.bus.guest_write_32(info + 24, place);
        assert_eq!(
            set_printer_a(&mut cpu, &[PRINTER_HANDLE, 2, info, 0]),
            Some(1)
        );
        assert_eq!(get_printer_a(&mut cpu, &get), Some(1));
        for (at, text) in [(20, &b"A comment"[..]), (24, b"A place")] {
            let at = cpu.bus.guest_read_32(info + at);
            assert_eq!(cpu.bus.guest_read_asciiz(at, 80), text);
        }
    }
}
