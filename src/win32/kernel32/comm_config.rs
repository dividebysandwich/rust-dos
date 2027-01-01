//! BuildCommDCBA, BuildCommDCBAndTimeoutsA and a port's default
//! configuration, as KERNEL32 of Windows 98 SE has them
//! (`fixtures/probe-comm-dcb/`). The default configuration is the DCB in
//! the port's registry key, with a line for it in WIN.INI's [ports]. A
//! port that opens takes that line here (`comm::open`), which a port of
//! Windows 98 SE doesn't (5b there).
//!
//! CommConfigDialogA's dialog is in comdlg32/commcfg.rs.

use super::comm::{
    COMMCONFIG, CONFIG_DCB, DCB_BAUD, DCB_BYTESIZE, DCB_FLAGS, DCB_LENGTH, DCB_PARITY, DCB_SIZE,
    DCB_STOPBITS, DTR_CONTROL_SHIFT, F_INX, F_OUTX, F_OUTX_CTS_FLOW, F_OUTX_DSR_FLOW,
    RTS_CONTROL_SHIFT, XOFF, XON, dcb_line, get_32, put_32,
};
use super::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error};
use crate::cpu::Cpu;
use crate::win32::registry::{self, HKEY_LOCAL_MACHINE, Open, REG_BINARY};

/// The last error of a definition for a printer's port, which is read all
/// the same: ERROR_NOT_CONNECTED.
const ERROR_NOT_CONNECTED: u32 = 2250;

/// The DCB's fDsrSensitivity, which "odsr" sets, as "idsr" sets
/// fOutxDsrFlow: Windows 98 SE has the two the other way round.
const F_DSR_SENSITIVITY: u32 = 0x0040;

/// BuildCommDCBAndTimeoutsA's total write timeout for "to=on", in
/// milliseconds.
const TIMEOUT: u32 = 60_000;

/// What a device definition asks for: the fields of the DCB that it
/// names, and whether it turns the timeouts on ("to").
#[derive(Default, Debug, PartialEq)]
struct Definition {
    baud: Option<u32>,
    parity: Option<u8>,
    size: Option<u8>,
    stop: Option<u8>,
    /// The flags to clear, then those to set.
    clear: u32,
    set: u32,
    timeouts: Option<bool>,
}

impl Definition {
    /// Turn the flags of `mask` on or off.
    fn flag(&mut self, mask: u32, on: bool) {
        self.control(mask, if on { mask } else { 0 });
    }

    /// Give the flags of `mask` the value `value`.
    fn control(&mut self, mask: u32, value: u32) {
        self.clear |= mask;
        self.set = self.set & !mask | value;
    }

    /// Put what the definition names into `dcb`. The stop bits are set
    /// without being named: one, or two at 110 bauds.
    fn apply(&self, dcb: &mut [u8]) {
        if let Some(baud) = self.baud {
            put_32(dcb, DCB_BAUD, baud);
        }
        let flags = get_32(dcb, DCB_FLAGS) & !self.clear | self.set;
        put_32(dcb, DCB_FLAGS, flags);
        if let Some(size) = self.size {
            dcb[DCB_BYTESIZE] = size;
        }
        if let Some(parity) = self.parity {
            dcb[DCB_PARITY] = parity;
        }
        let usual = if self.baud == Some(110) { 2 } else { 0 };
        dcb[DCB_STOPBITS] = self.stop.unwrap_or(usual);
    }
}

/// A baud rate in decimal, which wraps at 32 bits, or one of the codes
/// that stand for a rate by its first digits.
fn rate(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = text.bytes().fold(0u32, |n, b| {
        n.wrapping_mul(10).wrapping_add(u32::from(b - b'0'))
    });
    Some(match number {
        11 => 110,
        15 => 150,
        30 => 300,
        60 => 600,
        12 => 1200,
        24 => 2400,
        48 => 4800,
        96 => 9600,
        19 => 19200,
        rate => rate,
    })
}

fn parity(text: &str) -> Option<u8> {
    let place = ["n", "o", "e", "m", "s"]
        .iter()
        .position(|p| p.eq_ignore_ascii_case(text))?;
    Some(place as u8)
}

fn size(text: &str) -> Option<u8> {
    match text {
        "5" | "6" | "7" | "8" => text.parse().ok(),
        _ => None,
    }
}

fn stop(text: &str) -> Option<u8> {
    ["1", "1.5", "2"]
        .iter()
        .position(|s| *s == text)
        .map(|place| place as u8)
}

/// The settings of the device definition `text`, without the device it
/// may begin with ("COM1:", "COM1 "), and whether that is a printer's
/// port. None for a device that there can't be.
fn device(text: &str) -> Option<(&str, bool)> {
    let bytes = text.as_bytes();
    let printer = match bytes.get(..3) {
        Some(name) if name.eq_ignore_ascii_case(b"COM") => false,
        Some(name) if name.eq_ignore_ascii_case(b"LPT") => true,
        _ => return Some((text, false)),
    };
    let end = text.find([':', ' '])?;
    let number = &text[3..end];
    if !number.bytes().all(|b| b.is_ascii_digit()) || number.parse::<u32>().ok()? == 0 {
        return None;
    }
    let rest = &text[end + 1..];
    Some((rest.trim_start_matches(' '), printer))
}

/// Read the settings of a device definition: "9600,n,8,1,x", whose fields
/// may be left out, or "baud=9600 parity=n data=8 stop=1 ...". None for
/// those Windows 98 SE doesn't read.
fn settings(text: &str) -> Option<Definition> {
    let mut d = Definition::default();
    if text.contains('=') {
        // One space between two settings, and none anywhere else.
        for setting in text.split(' ') {
            let (name, value) = setting.split_once('=')?;
            let on = match value.to_ascii_lowercase().as_str() {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            match name.to_ascii_lowercase().as_str() {
                "baud" => d.baud = Some(rate(value)?),
                "parity" => d.parity = Some(parity(value)?),
                "data" => d.size = Some(size(value)?),
                "stop" => d.stop = Some(stop(value)?),
                "xon" => d.flag(F_OUTX | F_INX, on?),
                "odsr" => d.flag(F_DSR_SENSITIVITY, on?),
                "idsr" => d.flag(F_OUTX_DSR_FLOW, on?),
                "octs" => d.flag(F_OUTX_CTS_FLOW, on?),
                "dtr" => d.control(3 << DTR_CONTROL_SHIFT, u32::from(on?) << DTR_CONTROL_SHIFT),
                "rts" => d.control(3 << RTS_CONTROL_SHIFT, u32::from(on?) << RTS_CONTROL_SHIFT),
                "to" => d.timeouts = Some(on?),
                _ => return None,
            }
        }
        return Some(d);
    }
    if text.is_empty() {
        return Some(d);
    }
    let fields: Vec<&str> = text.split(',').map(|f| f.trim_matches(' ')).collect();
    if fields.len() > 5 {
        return None;
    }
    d.baud = Some(rate(fields[0])?);
    let field = |i: usize| fields.get(i).copied().filter(|f| !f.is_empty());
    if let Some(text) = field(1) {
        d.parity = Some(parity(text)?);
    }
    if let Some(text) = field(2) {
        d.size = Some(size(text)?);
    }
    if let Some(text) = field(3) {
        d.stop = Some(stop(text)?);
    }
    if let Some(text) = fields.get(4) {
        let on = match text.to_ascii_lowercase().as_str() {
            "x" => true,
            "p" | "" => false,
            _ => return None,
        };
        d.flag(F_OUTX | F_INX, on);
    }
    Some(d)
}

/// BuildCommDCBA(definition, dcb).
pub(super) fn build_comm_dcb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    build(cpu, args[0], args[1]).map(|d| u32::from(d.is_some()))
}

/// BuildCommDCBAndTimeoutsA(definition, dcb, timeouts): the same, and the
/// COMMTIMEOUTS where the definition has "to": all zero but the total
/// write timeout for "to=on".
pub(super) fn build_comm_dcb_and_timeouts(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !cpu.bus.guest_probe(args[2], 20, true) {
        return None;
    }
    let Some(d) = build(cpu, args[0], args[1])? else {
        return Some(FALSE);
    };
    if let Some(on) = d.timeouts {
        cpu.bus.guest_fill(args[2], 16, 0);
        let total = if on { TIMEOUT } else { 0 };
        cpu.bus.guest_write_32(args[2] + 16, total);
    }
    Some(TRUE)
}

/// Read the definition at `text` into the DCB at `at`, which gets its
/// DCBlength also when that fails, with ERROR_INVALID_PARAMETER. None for
/// a fault.
fn build(cpu: &mut Cpu, text: u32, at: u32) -> Option<Option<Definition>> {
    let text = super::text::read_string(cpu, text)?;
    if !cpu.bus.guest_probe(at, DCB_SIZE, true) {
        return None;
    }
    let mut dcb = [0; DCB_SIZE];
    cpu.bus.guest_read_bytes(at, &mut dcb);
    put_32(&mut dcb, DCB_LENGTH, DCB_SIZE as u32);
    let text = String::from_utf8_lossy(&text);
    let found = device(&text).and_then(|(rest, printer)| Some((settings(rest)?, printer)));
    match &found {
        Some((d, printer)) => {
            d.apply(&mut dcb);
            if *printer {
                set_error(cpu, ERROR_NOT_CONNECTED);
            }
        }
        None => set_error(cpu, ERROR_INVALID_PARAMETER),
    }
    cpu.bus.guest_write_bytes(at, &dcb);
    Some(found.map(|(d, _)| d))
}

/// The port that the name at `name` has, by its number from 0: "COM1",
/// without a colon, of a port the machine has. None for a fault, and
/// Some(None) with ERROR_INVALID_PARAMETER for any other name.
pub(in crate::win32) fn named_port(cpu: &mut Cpu, name: u32) -> Option<Option<usize>> {
    let name = super::text::read_string(cpu, name)?.to_ascii_uppercase();
    let port = match name.as_slice() {
        [b'C', b'O', b'M', digit @ b'1'..=b'9'] => Some(usize::from(digit - b'1')),
        _ => None,
    };
    let port = port.filter(|&n| matches!(cpu.bus.serial.ports.get(n), Some(Some(_))));
    if port.is_none() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
    }
    Some(port)
}

/// The registry key of port `n`, under HKEY_LOCAL_MACHINE.
fn port_key(n: usize) -> String {
    format!("System\\CurrentControlSet\\Services\\Class\\Ports\\{n:04}")
}

fn machine_key(cpu: &mut Cpu) -> Option<u32> {
    match registry::get(cpu).open(HKEY_LOCAL_MACHINE, 0) {
        Open::Key(key) => Some(key),
        _ => None,
    }
}

/// The DCB of port `n`'s default configuration: the registry's, or what a
/// port of Windows 98 SE has before one is set, of which it keeps 26
/// bytes.
fn default_dcb(cpu: &mut Cpu, n: usize) -> Vec<u8> {
    let stored = machine_key(cpu).and_then(|root| {
        let registry = registry::get(cpu);
        let key = registry.find(root, &port_key(n))?;
        let value = registry.value(key, "DCB")?;
        (value.kind == REG_BINARY && !value.data.is_empty()).then(|| value.data.clone())
    });
    if let Some(mut dcb) = stored {
        dcb.truncate(DCB_SIZE);
        return dcb;
    }
    let mut dcb = vec![0; DCB_SIZE - 2];
    put_32(&mut dcb, DCB_LENGTH, DCB_SIZE as u32);
    put_32(&mut dcb, DCB_BAUD, 9600);
    // fBinary, DTR on, XON and XOFF both ways, and RTS in
    // RTS_CONTROL_TOGGLE.
    put_32(&mut dcb, DCB_FLAGS, 0x3311);
    // XonLim and XoffLim.
    dcb[14] = 10;
    dcb[16] = 10;
    dcb[DCB_BYTESIZE] = 8;
    dcb[21] = XON;
    dcb[22] = XOFF;
    dcb
}

/// GetDefaultCommConfigA(name, config, size): a COMMCONFIG without
/// provider data. Where `*size` is too small, it gets the size needed,
/// with ERROR_INSUFFICIENT_BUFFER (4a, 4b).
pub(super) fn get_default_comm_config(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, at, size_at] = args else {
        unreachable!()
    };
    let Some(n) = named_port(cpu, name)? else {
        return Some(FALSE);
    };
    if !cpu.bus.guest_probe(size_at, 4, true) {
        return None;
    }
    let room = cpu.bus.guest_read_32(size_at);
    if room >= COMMCONFIG && !cpu.bus.guest_probe(at, COMMCONFIG as usize, true) {
        return None;
    }
    cpu.bus.guest_write_32(size_at, COMMCONFIG);
    if room < COMMCONFIG {
        set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(FALSE);
    }
    let dcb = default_dcb(cpu, n);
    cpu.bus.guest_write_32(at, COMMCONFIG);
    cpu.bus.guest_write_bytes(at + 4, &[1, 0]);
    cpu.bus.guest_write_bytes(at + CONFIG_DCB, &dcb);
    // PST_RS232, and no provider data.
    let mut end = [0; 12];
    put_32(&mut end, 0, 1);
    cpu.bus
        .guest_write_bytes(at + CONFIG_DCB + DCB_SIZE as u32, &end);
    Some(TRUE)
}

/// SetDefaultCommConfigA(name, config, size): the COMMCONFIG's DCB,
/// unchecked, becomes the port's default. The structure's own dwSize has
/// to be large enough, with ERROR_INSUFFICIENT_BUFFER if it isn't, and
/// `size` doesn't count (5b to 5e).
pub(super) fn set_default_comm_config(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, at, _] = args else { unreachable!() };
    let Some(n) = named_port(cpu, name)? else {
        return Some(FALSE);
    };
    if !cpu.bus.guest_probe(at, COMMCONFIG as usize, false) {
        return None;
    }
    if cpu.bus.guest_read_32(at) < COMMCONFIG {
        set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(FALSE);
    }
    let mut dcb = vec![0; DCB_SIZE];
    cpu.bus.guest_read_bytes(at + CONFIG_DCB, &mut dcb);
    if let Some(line) = ini_line(&dcb) {
        super::profile::update_profile(cpu, b"WIN.INI", b"ports", |lines| {
            let key = format!("COM{}:", n + 1);
            match lines.iter_mut().find(|l| l.0.eq_ignore_ascii_case(&key)) {
                Some(found) => found.1 = Some(line),
                None => lines.push((key, Some(line))),
            }
        });
    }
    if let Some(root) = machine_key(cpu) {
        let registry = registry::get(cpu);
        let (key, _) = registry.create(root, &port_key(n));
        registry.set_value(key, "DCB", REG_BINARY, dcb);
    }
    Some(TRUE)
}

/// WIN.INI's line for a port with `dcb`: "9600,n,8,1,x". None for a DCB
/// that the UART can't do, or with a rate that `comm::open` can't read
/// from the line, one between 57600 and 115200: the port wouldn't open
/// any more, or at another rate.
fn ini_line(dcb: &[u8]) -> Option<String> {
    let baud = get_32(dcb, DCB_BAUD);
    if dcb_line(dcb).is_none() || (57_601..115_200).contains(&baud) {
        return None;
    }
    let parity = ["n", "o", "e", "m", "s"].get(usize::from(dcb[DCB_PARITY]))?;
    let stop = ["1", "1.5", "2"].get(usize::from(dcb[DCB_STOPBITS]))?;
    let flags = get_32(dcb, DCB_FLAGS);
    let flow = if flags & (F_OUTX | F_INX) != 0 {
        ",x"
    } else if flags & F_OUTX_CTS_FLOW != 0 {
        ",p"
    } else {
        ""
    };
    Some(format!(
        "{baud},{parity},{},{stop}{flow}",
        dcb[DCB_BYTESIZE]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serial::{PortType, SerialPort, SerialSettings};

    /// The DCB that `text` makes of one filled with `fill`, as the probe
    /// has it: its seven dwords, each in the order of its bytes, without
    /// DCBlength.
    fn built(text: &str, fill: u8) -> Option<String> {
        let (rest, _) = device(text)?;
        let d = settings(rest)?;
        let mut dcb = [fill; DCB_SIZE];
        d.apply(&mut dcb);
        let hex = |w: &[u8]| w.iter().map(|b| format!("{b:02X}")).collect::<String>();
        let words: Vec<String> = dcb[4..].chunks(4).map(hex).collect();
        Some(words.join(" "))
    }

    /// Lines of fixtures/probe-comm-dcb's results: what Windows 98 SE
    /// makes of each definition.
    #[test]
    fn definitions_are_read_as_windows_98_reads_them() {
        for (text, fill, want) in [
            (
                "9600,n,8,1",
                0xAB,
                "80250000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "com2:1200,e,7,2",
                0xAB,
                "B0040000 ABABABAB ABABABAB ABAB0702 02ABABAB ABABABAB",
            ),
            (
                "COM1 9600,n,8,1",
                0,
                "80250000 00000000 00000000 00000800 00000000 00000000",
            ),
            (
                "LPT1:9600,n,8,1",
                0xAB,
                "80250000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "COM1:",
                0xAB,
                "ABABABAB ABABABAB ABABABAB ABABABAB 00ABABAB ABABABAB",
            ),
            (
                "",
                0xAB,
                "ABABABAB ABABABAB ABABABAB ABABABAB 00ABABAB ABABABAB",
            ),
            (
                "9600,,8",
                0xAB,
                "80250000 ABABABAB ABABABAB ABAB08AB 00ABABAB ABABABAB",
            ),
            (
                "9600,,,",
                0xAB,
                "80250000 ABABABAB ABABABAB ABABABAB 00ABABAB ABABABAB",
            ),
            (
                "15,n,8,1",
                0xAB,
                "96000000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "110,n,8,1",
                0xAB,
                "6E000000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "110",
                0xAB,
                "6E000000 ABABABAB ABABABAB ABABABAB 02ABABAB ABABABAB",
            ),
            (
                "4294967296,n,8,1",
                0xAB,
                "00000000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "9600, n, 8, 1 ",
                0xAB,
                "80250000 ABABABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "9600,n,8,1,x",
                0,
                "80250000 00030000 00000000 00000800 00000000 00000000",
            ),
            (
                "9600,n,8,1,p",
                0xFF,
                "80250000 FFFCFFFF FFFFFFFF FFFF0800 00FFFFFF FFFFFFFF",
            ),
            (
                "9600,n,8,1,",
                0xAB,
                "80250000 ABA8ABAB ABABABAB ABAB0800 00ABABAB ABABABAB",
            ),
            (
                "xon=on",
                0,
                "00000000 00030000 00000000 00000000 00000000 00000000",
            ),
            (
                "odsr=on",
                0,
                "00000000 40000000 00000000 00000000 00000000 00000000",
            ),
            (
                "idsr=on",
                0,
                "00000000 08000000 00000000 00000000 00000000 00000000",
            ),
            (
                "octs=off",
                0xFF,
                "FFFFFFFF FBFFFFFF FFFFFFFF FFFFFFFF 00FFFFFF FFFFFFFF",
            ),
            (
                "dtr=on",
                0xFF,
                "FFFFFFFF DFFFFFFF FFFFFFFF FFFFFFFF 00FFFFFF FFFFFFFF",
            ),
            (
                "rts=off",
                0xAB,
                "ABABABAB AB8BABAB ABABABAB ABABABAB 00ABABAB ABABABAB",
            ),
            (
                "BAUD=2400 PARITY=E DATA=7 STOP=2",
                0xAB,
                "60090000 ABABABAB ABABABAB ABAB0702 02ABABAB ABABABAB",
            ),
            (
                "baud=11",
                0xAB,
                "6E000000 ABABABAB ABABABAB ABABABAB 02ABABAB ABABABAB",
            ),
            (
                "baud=2400 baud=1200",
                0xAB,
                "B0040000 ABABABAB ABABABAB ABABABAB 00ABABAB ABABABAB",
            ),
        ] {
            assert_eq!(built(text, fill).as_deref(), Some(want), "{text:?}");
        }
        for text in [
            "COM0:9600,n,8,1",
            "COM1",
            " ",
            ",n,8,1",
            "9600,x,8,1",
            "9600,n,4,1",
            "9600,n,8,3",
            "9600,n,8,1,b",
            "9600,n,8,1,x,1",
            "9600 n 8 1",
            "abc",
            "9600 dtr=on",
            "dtr=hs",
            "rts=tg",
            "baud = 2400",
            "baud=2400,parity=e",
            "baud=2400;parity=e",
            "  baud=2400  ",
            "baud=2400\tparity=e",
            "baud=",
            "parity=none",
            "foo=1 baud=2400",
        ] {
            assert_eq!(built(text, 0xAB), None, "{text:?}");
        }
    }

    /// A default that the port can't start with gets no line in WIN.INI.
    #[test]
    fn only_a_line_that_opens_the_port_is_written() {
        let line = |baud: u32, size: u8, stop: u8| {
            let mut dcb = [0; DCB_SIZE];
            put_32(&mut dcb, DCB_BAUD, baud);
            dcb[DCB_BYTESIZE] = size;
            dcb[DCB_STOPBITS] = stop;
            ini_line(&dcb)
        };
        assert_eq!(line(57_600, 8, 0).as_deref(), Some("57600,n,8,1"));
        assert_eq!(line(115_200, 7, 2).as_deref(), Some("115200,n,7,2"));
        assert_eq!(line(9600, 5, 1).as_deref(), Some("9600,n,5,1.5"));
        for (baud, size, stop) in [(1, 8, 0), (76_800, 8, 0), (9600, 8, 1), (9600, 4, 0)] {
            assert_eq!(line(baud, size, stop), None, "{baud},{size},{stop}");
        }
    }

    /// Sections 3 to 5 of fixtures/probe-comm-dcb: the calls' results,
    /// errors and sizes, and the default that is kept.
    #[test]
    fn a_default_configuration_is_kept_as_on_windows_98() {
        const NAME: u32 = 0x8000;
        const CONFIG: u32 = 0x8100;
        const SIZE: u32 = 0x8200;
        let dir = crate::test_dir::path("comm-default-config");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.processes.push(crate::win32::Process {
            id: 100,
            tib: 0x81000,
            ..Default::default()
        });
        let settings = SerialSettings::default();
        cpu.bus.serial.ports[0] = Some(SerialPort::new(0, PortType::Mouse, &settings));
        let call = |cpu: &mut Cpu, f: fn(&mut Cpu, &[u32]) -> Option<u32>, name: &[u8]| {
            cpu.bus.guest_write_bytes(NAME, name);
            set_error(cpu, 12345);
            let result = f(cpu, &[NAME, CONFIG, SIZE]);
            (result, crate::win32::last_error(cpu))
        };
        let get: fn(&mut Cpu, &[u32]) -> Option<u32> = get_default_comm_config;
        let dword = |cpu: &mut Cpu, at| cpu.bus.guest_read_32(at);

        cpu.bus.guest_write_32(SIZE, 51);
        assert_eq!(call(&mut cpu, get, b"COM1\0"), (Some(0), 122));
        assert_eq!(dword(&mut cpu, SIZE), 52);
        cpu.bus.guest_write_32(SIZE, 256);
        for name in [&b"COM1:\0"[..], b"COM9\0", b"LPT1\0", b"\0"] {
            assert_eq!(call(&mut cpu, get, name), (Some(0), 87));
        }
        assert_eq!(dword(&mut cpu, SIZE), 256);
        cpu.bus.guest_fill(CONFIG, 52, 0xAB);
        assert_eq!(call(&mut cpu, get, b"com1\0"), (Some(1), 12345));
        let words: Vec<u32> = (0..12).map(|i| dword(&mut cpu, CONFIG + 4 * i)).collect();
        assert_eq!(
            words,
            [
                52,
                0xABAB_0001,
                28,
                9600,
                0x3311,
                0x000A_0000,
                0x0008_000A,
                0x0013_1100,
                0xABAB_0000,
                1,
                0,
                0
            ]
        );
    }
}
