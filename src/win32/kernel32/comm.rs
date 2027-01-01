//! Win32's serial ports: the handles CreateFileA gives for COM1 to COM4,
//! the comm functions on them (SetupComm to TransmitCommChar), and
//! ReadFile and WriteFile on them, which Windows 95 has VCOMM and its
//! port driver do. As Windows 3.1's (win16/comm.rs, whose UART code this
//! shares), they drive the machine's UARTs themselves, without their
//! interrupts: what a port received moves into its receive queue in the
//! comm functions and in ReadFile and WriteFile. While that waits, the
//! UART holds what comes from the other end outside the chip once its
//! FIFO is full, as a cable with flow control would, so nothing is lost
//! between calls.
//!
//! A port's state is kept by the DOS file table entry of the file object
//! CreateFileA made for it, and goes when that object goes. A port is
//! open once at a time, for Win32 and Win16 programs together.
//!
//! The structures are Win32's: the DCB of 28 bytes (DCBlength, BaudRate,
//! a dword of flags, wReserved, XonLim, XoffLim, ByteSize, Parity,
//! StopBits, XonChar, XoffChar, ErrorChar, EofChar, EvtChar, wReserved1),
//! COMSTAT of 12 (a dword of flags, cbInQue, cbOutQue) and COMMTIMEOUTS
//! of 20 (ReadIntervalTimeout, ReadTotalTimeoutMultiplier,
//! ReadTotalTimeoutConstant, WriteTotalTimeoutMultiplier,
//! WriteTotalTimeoutConstant).

use super::{
    ERROR_INVALID_FUNCTION, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error,
};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::win16::comm::{self as win16, Flow, Line};
use crate::win32::mapping::write_process_bytes;
use crate::win32::object::{self, Kind};
use crate::win32::process;
use std::collections::VecDeque;

/// The DCB's size and its fields' places.
pub(crate) const DCB_SIZE: usize = 28;
pub(crate) const DCB_LENGTH: usize = 0;
pub(crate) const DCB_BAUD: usize = 4;
pub(crate) const DCB_FLAGS: usize = 8;
pub(crate) const DCB_BYTESIZE: usize = 18;
pub(crate) const DCB_PARITY: usize = 19;
pub(crate) const DCB_STOPBITS: usize = 20;
const DCB_XONCHAR: usize = 21;
const DCB_XOFFCHAR: usize = 22;
const DCB_EVTCHAR: usize = 25;

/// A COMMCONFIG's size, and its DCB's place.
pub(crate) const COMMCONFIG: u32 = 52;
pub(crate) const CONFIG_DCB: u32 = 8;

pub(super) const ERROR_IO_PENDING: u32 = 997;
const ERROR_IO_INCOMPLETE: u32 = 996;

/// An OVERLAPPED's size.
const OVERLAPPED: usize = 20;

/// The DCB's flags.
const F_BINARY: u32 = 0x0001;
pub(crate) const F_PARITY: u32 = 0x0002;
pub(crate) const F_OUTX_CTS_FLOW: u32 = 0x0004;
pub(crate) const F_OUTX_DSR_FLOW: u32 = 0x0008;
pub(crate) const F_OUTX: u32 = 0x0100;
pub(crate) const F_INX: u32 = 0x0200;
/// fDtrControl, two bits: DTR_CONTROL_DISABLE, _ENABLE, _HANDSHAKE.
pub(crate) const DTR_CONTROL_SHIFT: u32 = 4;
const DTR_CONTROL_ENABLE: u32 = 1;
const DTR_CONTROL_HANDSHAKE: u32 = 2;
/// fRtsControl, two bits: RTS_CONTROL_DISABLE, _ENABLE, _HANDSHAKE,
/// _TOGGLE.
pub(crate) const RTS_CONTROL_SHIFT: u32 = 12;
const RTS_CONTROL_ENABLE: u32 = 1;
pub(crate) const RTS_CONTROL_HANDSHAKE: u32 = 2;

/// The XON and XOFF characters a port starts with.
pub(crate) const XON: u8 = 0x11;
pub(crate) const XOFF: u8 = 0x13;

/// The receive queue before SetupComm. The transmit queue starts at 0.
const QUEUE: u32 = 4096;

/// ClearCommError's errors.
const CE_OVERRUN: u32 = 0x0002;
const CE_RXPARITY: u32 = 0x0004;
const CE_FRAME: u32 = 0x0008;
const CE_BREAK: u32 = 0x0010;

/// COMSTAT's flag of transmission held by an XOFF.
const COMSTAT_XOFF_HOLD: u32 = 0x08;

/// SetCommMask's events.
const EV_RXCHAR: u32 = 0x0001;
const EV_RXFLAG: u32 = 0x0002;
const EV_TXEMPTY: u32 = 0x0004;
const EV_CTS: u32 = 0x0008;
const EV_DSR: u32 = 0x0010;
const EV_RLSD: u32 = 0x0020;
const EV_BREAK: u32 = 0x0040;
const EV_ERR: u32 = 0x0080;
const EV_RING: u32 = 0x0100;

/// PurgeComm's flags.
const PURGE_TXABORT: u32 = 1;
const PURGE_RXABORT: u32 = 2;
const PURGE_TXCLEAR: u32 = 4;
const PURGE_RXCLEAR: u32 = 8;

/// EscapeCommFunction's functions.
const SETXOFF: u32 = 1;
const SETXON: u32 = 2;
const SETRTS: u32 = 3;
const CLRRTS: u32 = 4;
const SETDTR: u32 = 5;
const CLRDTR: u32 = 6;
const RESETDEV: u32 = 7;
const SETBREAK: u32 = 8;
const CLRBREAK: u32 = 9;

/// The rates the UART's divisor makes from its 1.8432 MHz clock: 115200
/// bauds over the divisor.
const MAX_BAUD: u32 = 115_200;

/// MAXDWORD in a timeout.
const MAXDWORD: u32 = u32::MAX;

/// What a ReadFile that PurgeComm ended fails with.
const ERROR_OPERATION_ABORTED: u32 = 995;

/// How often a thread waiting in ReadFile looks for characters, in
/// microseconds. 115200 bauds bring 11 characters in that time, fewer
/// than the 16 the FIFO holds.
const READ_POLL: u64 = 1_000;

/// An open port.
#[derive(Clone, Debug, Default)]
pub struct Port {
    /// The DOS file table entry of the handle's file object.
    pub sft: u16,
    /// Its number: 0 for COM1.
    pub id: u8,
    /// The sizes of the receive and transmit queues (SetupComm).
    pub in_size: u32,
    pub out_size: u32,
    /// What came in and wasn't read yet.
    pub input: VecDeque<u8>,
    /// What waits to go out while transmission is held (SETXOFF,
    /// SetCommBreak), and whether it is.
    pub held: VecDeque<u8>,
    pub xoff: bool,
    pub brk: bool,
    /// The DCB the port was last set up with.
    pub dcb: [u8; DCB_SIZE],
    /// SetCommMask's events.
    pub mask: u32,
    /// The CE_ errors since ClearCommError last gave them.
    pub errors: u32,
    /// The COMMTIMEOUTS, its five dwords.
    pub timeouts: [u32; 5],
    /// When the last character came in, by the clock's microseconds.
    pub received_at: u64,
    /// The ReadFiles that wait for characters, one a thread.
    pub reads: Vec<Waiting>,
    /// Whether SetupComm took a transmit queue away, after which the port
    /// gets none until it is opened again.
    pub no_out: crate::savestate::Since<267, bool>,
    /// The events of the mask that came and no WaitCommEvent has taken,
    /// and whether characters are going out, whose end is EV_TXEMPTY.
    pub events: crate::savestate::Since<{ crate::win32::IO_WAITS_SAVED }, u32>,
    pub sending: crate::savestate::Since<{ crate::win32::IO_WAITS_SAVED }, bool>,
    /// Opened with FILE_FLAG_OVERLAPPED.
    pub overlapped: crate::savestate::Since<{ crate::win32::IO_WAITS_SAVED }, bool>,
}

crate::state_fields!(Port {
    sft,
    id,
    in_size,
    out_size,
    input,
    held,
    xoff,
    brk,
    dcb,
    mask,
    errors,
    timeouts,
    received_at,
    reads,
    no_out,
    events,
    sending,
    overlapped
});

/// A ReadFile that waits for characters: the thread it holds, when it
/// began by the clock's microseconds, and whether PurgeComm's
/// PURGE_RXABORT ended it.
#[derive(Clone, Debug, Default)]
pub struct Waiting {
    pub thread: u32,
    pub since: u64,
    pub aborted: bool,
}

crate::state_fields!(Waiting {
    thread,
    since,
    aborted
});

/// A WaitCommEvent under way (fixtures/probe-comm-events): an overlapped
/// one, or a thread's that waits in the call (`overlapped` 0).
#[derive(Clone, Debug, Default)]
pub(crate) struct EventWait {
    /// The DOS file table entry of its port's file. None once the port
    /// closed: a thread then goes on waiting, as on Windows 98 SE (2g).
    sft: Option<u16>,
    process: u32,
    thread: u32,
    /// The program's event mask and OVERLAPPED, and the latter's event,
    /// held.
    mask: u32,
    overlapped: u32,
    event: Option<u32>,
    /// What a thread's wait ended with, which it returns once it runs.
    ended: Option<u32>,
    /// When `tick` next looks for an overlapped one's events, by the
    /// clock's microseconds.
    look_at: u64,
}

crate::state_fields!(EventWait {
    sft,
    process,
    thread,
    mask,
    overlapped,
    event,
    ended,
    look_at,
});

/// Whether a Win32 program has port `n` open.
pub(crate) fn is_open(bus: &Bus, n: usize) -> bool {
    bus.win32.comm.iter().any(|p| p.id as usize == n)
}

/// Whether CreateFileA may open port `n`: the error it fails with, for a
/// port the machine doesn't have (ERROR_FILE_NOT_FOUND) or one that is
/// open already, by a Win32 or a Win16 program (ERROR_ACCESS_DENIED).
pub(super) fn may_open(cpu: &Cpu, n: usize) -> Result<(), u32> {
    if cpu.bus.serial.ports.get(n).is_none_or(Option::is_none) {
        return Err(super::file::ERROR_FILE_NOT_FOUND);
    }
    if is_open(&cpu.bus, n) || win16::is_open(cpu, n) {
        return Err(super::ERROR_ACCESS_DENIED);
    }
    Ok(())
}

/// Port `n` opens for the file of the DOS file table entry `sft`. It
/// starts with WIN.INI's settings for it ([ports], "COM1:=9600,n,8,1,x"),
/// or 9600,n,8,1, with DTR and RTS on, XON and XOFF the usual characters
/// and no timeouts. False for settings the UART can't do.
pub(super) fn open(cpu: &mut Cpu, sft: u16, n: usize) -> bool {
    let Some((line, flow)) = win16::port_settings(cpu, n) else {
        return false;
    };
    let mut dcb = [0u8; DCB_SIZE];
    put_32(&mut dcb, DCB_LENGTH, DCB_SIZE as u32);
    put_32(&mut dcb, DCB_BAUD, MAX_BAUD / line.divisor as u32);
    // fParity with a parity, and DTR and RTS on, or in handshake with
    // hardware flow control.
    let mut flags = match flow {
        Flow::None => {
            DTR_CONTROL_ENABLE << DTR_CONTROL_SHIFT | RTS_CONTROL_ENABLE << RTS_CONTROL_SHIFT
        }
        Flow::XonXoff => {
            F_OUTX
                | F_INX
                | DTR_CONTROL_ENABLE << DTR_CONTROL_SHIFT
                | RTS_CONTROL_ENABLE << RTS_CONTROL_SHIFT
        }
        Flow::Hardware => {
            F_OUTX_CTS_FLOW
                | F_OUTX_DSR_FLOW
                | DTR_CONTROL_HANDSHAKE << DTR_CONTROL_SHIFT
                | RTS_CONTROL_HANDSHAKE << RTS_CONTROL_SHIFT
        }
    };
    flags |= F_BINARY;
    if line.parity != 0 {
        flags |= F_PARITY;
    }
    put_32(&mut dcb, DCB_FLAGS, flags);
    dcb[DCB_BYTESIZE] = line.size;
    dcb[DCB_PARITY] = line.parity;
    dcb[DCB_STOPBITS] = line.stop;
    dcb[DCB_XONCHAR] = XON;
    dcb[DCB_XOFFCHAR] = XOFF;
    let bus = &mut cpu.bus;
    win16::set_line(bus, n, line, false);
    win16::set_modem_lines(bus, n, true, true);
    win16::take_over(bus, n);
    bus.serial_status(n);
    bus.win32.comm.push(Port {
        sft,
        id: n as u8,
        in_size: QUEUE,
        dcb,
        ..Port::default()
    });
    true
}

/// The file of the DOS file table entry `sft` closed: its port, if it has
/// one, closes too. What transmission held is dropped.
pub(crate) fn file_closed(bus: &mut Bus, sft: u16) {
    if let Some(i) = bus.win32.comm.iter().position(|p| p.sft == sft) {
        let port = bus.win32.comm.remove(i);
        win16::let_go(bus, port.id as usize);
        // A thread's WaitCommEvent goes on (2g), and an overlapped one's
        // event is never set (5j).
        let (of_port, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *bus.win32.comm_waits)
            .into_iter()
            .partition(|w| w.sft == Some(sft));
        for wait in of_port {
            if wait.overlapped == 0 {
                rest.push(EventWait { sft: None, ..wait });
            } else {
                drop_wait(bus, wait);
            }
        }
        *bus.win32.comm_waits = rest;
    }
}

/// The place in the open ports of the port of the file whose DOS file
/// table entry is `sft`.
pub(super) fn port_of_file(cpu: &Cpu, sft: u16) -> Option<usize> {
    cpu.bus.win32.comm.iter().position(|p| p.sft == sft)
}

/// The port just opened as `sft`, if it is one, takes OVERLAPPEDs.
pub(super) fn set_overlapped(cpu: &mut Cpu, sft: u16) {
    if let Some(i) = port_of_file(cpu, sft) {
        *cpu.bus.win32.comm[i].overlapped = true;
    }
}

/// The open port `handle` is a handle of, brought up to now: its place.
/// Without one, the last error is ERROR_INVALID_HANDLE.
fn port(cpu: &mut Cpu, handle: u32) -> Option<usize> {
    let i = super::file::open_of(cpu, handle).and_then(|open| port_of_file(cpu, open.sft));
    match i {
        Some(i) => {
            pump(cpu, i, 0);
            Some(i)
        }
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            None
        }
    }
}

/// Bring the open port `i` up to now, as the port driver's interrupt
/// handler would have: what was received into its queue while it has
/// room, the line errors the UART noted, and the held characters out once
/// nothing holds them. A ReadFile of `want` characters takes them as they
/// come, so the queue then has room for at least that many: the driver
/// moves them into the read's buffer, past the queue's size.
fn pump(cpu: &mut Cpu, i: usize, want: usize) {
    let port = &cpu.bus.win32.comm[i];
    let n = port.id as usize;
    let size = (port.in_size as usize).max(want);
    let room = size.saturating_sub(port.input.len());
    let mut received = Vec::new();
    while received.len() < room {
        match cpu.bus.serial_receive(n) {
            Some(byte) => received.push(byte),
            None => break,
        }
    }
    let (lsr, msr) = cpu.bus.serial_status(n).unwrap_or((0, 0));
    let mut errors = 0;
    for (bit, error) in [
        (0x02, CE_OVERRUN),
        (0x04, CE_RXPARITY),
        (0x08, CE_FRAME),
        (0x10, CE_BREAK),
    ] {
        if lsr & bit != 0 {
            errors |= error;
        }
    }
    let port = &cpu.bus.win32.comm[i];
    if !port.xoff && !port.brk && !port.held.is_empty() {
        let held = std::mem::take(&mut cpu.bus.win32.comm[i].held);
        for byte in held {
            cpu.bus.serial_send(n, byte);
        }
    }
    let sent = cpu.bus.serial_sending(n).unwrap_or(0) == 0;
    let now = cpu.bus.clock.now_micros();
    let port = &mut cpu.bus.win32.comm[i];
    let mut events = 0;
    if !received.is_empty() {
        port.received_at = now;
        events |= EV_RXCHAR;
    }
    if received.contains(&port.dcb[DCB_EVTCHAR]) {
        events |= EV_RXFLAG;
    }
    if *port.sending && sent && port.held.is_empty() {
        *port.sending = false;
        events |= EV_TXEMPTY;
    }
    if errors & CE_BREAK != 0 {
        events |= EV_BREAK;
    }
    if errors & (CE_OVERRUN | CE_RXPARITY | CE_FRAME) != 0 {
        events |= EV_ERR;
    }
    // The ring's bit comes when the ring goes off: the UART has none for
    // its start (National Semiconductor's PC16550D datasheet, "Modem
    // Status Register", bit 2, TERI).
    for (bit, event) in [
        (0x01, EV_CTS),
        (0x02, EV_DSR),
        (0x04, EV_RING),
        (0x08, EV_RLSD),
    ] {
        if msr & bit != 0 {
            events |= event;
        }
    }
    port.input.extend(received);
    port.errors |= errors;
    *port.events |= events & port.mask;
    if *port.events != 0 {
        give_events(cpu, i);
    }
}

pub(super) fn get_32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub(super) fn put_32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Write `bytes` to the program's `at`: false when a page isn't there,
/// which then faults.
fn write_out(cpu: &mut Cpu, at: u32, bytes: &[u8]) -> bool {
    if !cpu.bus.guest_probe(at, bytes.len(), true) {
        return false;
    }
    cpu.bus.guest_write_bytes(at, bytes);
    !cpu.bus.guest_faulted()
}

/// `len` bytes of the program's `at`, or None when a page isn't there,
/// which then faults.
fn read_in(cpu: &mut Cpu, at: u32, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    (!cpu.bus.guest_faulted()).then_some(bytes)
}

/// FALSE with ERROR_INVALID_PARAMETER.
fn invalid(cpu: &mut Cpu) -> Option<u32> {
    set_error(cpu, ERROR_INVALID_PARAMETER);
    Some(FALSE)
}

/// SetupComm(handle, cbInQueue, cbOutQueue): the sizes of the port's
/// receive and transmit queues. What is in them stays. A transmit queue
/// taken away with a size of 0 can't be asked for again: the call fails
/// with ERROR_INVALID_HANDLE, though it sets the receive queue
/// (fixtures/probe-comm-properties).
pub(super) fn setup_comm(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let port = &mut cpu.bus.win32.comm[i];
    port.in_size = args[1];
    if port.no_out.0 && args[2] != 0 {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    port.no_out.0 |= port.out_size != 0 && args[2] == 0;
    port.out_size = args[2];
    Some(TRUE)
}

/// PurgeComm(handle, flags): PURGE_TXCLEAR empties the transmit queue
/// and the UART's but for the character going out, PURGE_RXCLEAR the
/// receive queue and the UART's. PURGE_RXABORT ends the ReadFiles other
/// threads wait in, which fail with ERROR_OPERATION_ABORTED.
/// PURGE_TXABORT ends the writes that wait, and none does: the UART takes
/// all of a WriteFile at once.
pub(super) fn purge_comm(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = args[1];
    let all = PURGE_TXABORT | PURGE_RXABORT | PURGE_TXCLEAR | PURGE_RXCLEAR;
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    if flags & !all != 0 {
        return invalid(cpu);
    }
    let n = cpu.bus.win32.comm[i].id as usize;
    if flags & PURGE_TXCLEAR != 0 {
        cpu.bus.win32.comm[i].held.clear();
        cpu.bus.serial_clear_tx(n);
    }
    if flags & PURGE_RXCLEAR != 0 {
        while cpu.bus.serial_receive(n).is_some() {}
        cpu.bus.win32.comm[i].input.clear();
    }
    if flags & PURGE_RXABORT != 0 {
        for read in &mut cpu.bus.win32.comm[i].reads {
            read.aborted = true;
        }
    }
    Some(TRUE)
}

/// GetCommProperties(handle, props): Windows 98 SE's serial driver
/// writes the same 64 bytes even for an initialized COMMPROP declaring
/// a shorter or longer packet. Only the two queue sizes change after
/// SetupComm (fixtures/probe-comm-properties).
pub(super) fn get_comm_properties(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let port = &cpu.bus.win32.comm[i];
    let mut props = [0; 64];
    put_32(&mut props, 0, 0x0002_0040); // version 2, length 64
    put_32(&mut props, 4, 1); // SP_SERIALCOMM
    put_32(&mut props, 20, 0x1000_0000); // BAUD_USER
    put_32(&mut props, 24, 1); // PST_RS232
    put_32(&mut props, 28, 0xff); // dwProvCapabilities
    put_32(&mut props, 32, 0x7f); // dwSettableParams
    put_32(&mut props, 36, 0x1000_ffff); // dwSettableBaud
    put_32(&mut props, 40, 0x1f07_000f); // stop bits, parity and data bits
    put_32(&mut props, 44, port.out_size);
    put_32(&mut props, 48, port.in_size);
    write_out(cpu, args[1], &props).then_some(TRUE)
}

/// GetCommState(handle, dcb): the DCB the port was last set up with.
pub(super) fn get_comm_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let dcb = cpu.bus.win32.comm[i].dcb;
    write_out(cpu, args[1], &dcb).then_some(TRUE)
}

/// The line a DCB asks for, or None for one the port can't do: a rate
/// below 2 (the divisor has 16 bits) or above 115200 bauds, other than 5
/// to 8 data bits, a parity or stop bits Win32 doesn't have, or 6 to 8
/// data bits with 1.5 stop bits (fixtures/probe-comm-events, 8i). Windows
/// 98 SE takes two that SetCommState's documentation rules out: 5 data
/// bits with 2 stop bits, of which the UART sends 1.5, and XonChar the
/// same as XoffChar.
pub(super) fn dcb_line(dcb: &[u8]) -> Option<Line> {
    let rate = get_32(dcb, DCB_BAUD);
    if !(2..=MAX_BAUD).contains(&rate) {
        return None;
    }
    let (size, parity, stop) = (dcb[DCB_BYTESIZE], dcb[DCB_PARITY], dcb[DCB_STOPBITS]);
    let valid = (5..=8).contains(&size)
        && parity <= 4
        && match stop {
            0 | 2 => true,
            1 => size == 5,
            _ => false,
        };
    // The divisor nearest the rate.
    let divisor = ((MAX_BAUD + rate / 2) / rate).max(1) as u16;
    valid.then_some(Line {
        divisor,
        size,
        parity,
        stop,
    })
}

/// SetCommState(handle, dcb): the port set up as the DCB says: the rate,
/// the line format, and DTR and RTS, on for _ENABLE and _HANDSHAKE (the
/// receive queue always has room here), off for _DISABLE; RTS_CONTROL_
/// TOGGLE leaves RTS on. FALSE with ERROR_INVALID_HANDLE for a DCB the
/// port can't do (`dcb_line`), which leaves the port as it was
/// (fixtures/probe-comm-events, 8i).
pub(super) fn set_comm_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let set = set_dcb(cpu, i, args[1])?;
    if !set {
        set_error(cpu, ERROR_INVALID_HANDLE);
    }
    Some(u32::from(set))
}

/// Set the port `i` up as the DCB at `at` says: false for one it can't do.
fn set_dcb(cpu: &mut Cpu, i: usize, at: u32) -> Option<bool> {
    let bytes = read_in(cpu, at, DCB_SIZE)?;
    let mut dcb = [0u8; DCB_SIZE];
    dcb.copy_from_slice(&bytes);
    let Some(line) = dcb_line(&dcb) else {
        return Some(false);
    };
    let flags = get_32(&dcb, DCB_FLAGS);
    let dtr = (flags >> DTR_CONTROL_SHIFT) & 3 != 0;
    let rts = (flags >> RTS_CONTROL_SHIFT) & 3 != 0;
    let port = &cpu.bus.win32.comm[i];
    let (n, brk) = (port.id as usize, port.brk);
    win16::set_line(&mut cpu.bus, n, line, brk);
    win16::set_modem_lines(&mut cpu.bus, n, dtr, rts);
    put_32(&mut dcb, DCB_LENGTH, DCB_SIZE as u32);
    cpu.bus.win32.comm[i].dcb = dcb;
    Some(true)
}

/// ClearCommError(handle, errors, comstat): the errors since the last
/// call, which it clears, to `*errors`, and the port's state to the
/// COMSTAT, each when its pointer isn't NULL.
pub(super) fn clear_comm_error(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let n = cpu.bus.win32.comm[i].id as usize;
    let sending = cpu.bus.serial_sending(n).unwrap_or(0);
    let port = &cpu.bus.win32.comm[i];
    let mut stat = [0u8; 12];
    put_32(&mut stat, 0, if port.xoff { COMSTAT_XOFF_HOLD } else { 0 });
    put_32(&mut stat, 4, port.input.len() as u32);
    put_32(&mut stat, 8, (port.held.len() + sending) as u32);
    let errors = port.errors;
    if args[1] != 0 && !write_out(cpu, args[1], &errors.to_le_bytes()) {
        return None;
    }
    if args[2] != 0 && !write_out(cpu, args[2], &stat) {
        return None;
    }
    cpu.bus.win32.comm[i].errors = 0;
    Some(TRUE)
}

/// SetCommMask(handle, mask): the events the port is to watch for. It
/// ends the WaitCommEvent under way, also when the mask is the same, with
/// what came under the old mask, which the next one can still get
/// (fixtures/probe-comm-events, 2d, 2e, 4i, 5c, 5g).
pub(super) fn set_comm_mask(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let port = &mut cpu.bus.win32.comm[i];
    port.mask = args[1];
    let sft = port.sft;
    let came = *port.events;
    if let Some(at) = wait_on(cpu, sft) {
        end_wait(cpu, at, came);
    }
    Some(TRUE)
}

/// WaitCommEvent(handle, mask, overlapped): the events of the port's mask
/// that came since the last one, to `*mask`, which is 0 until then. It
/// waits for one in the call, or with an OVERLAPPED on a port opened for
/// them, gives ERROR_IO_PENDING and sets the OVERLAPPED's event then
/// (fixtures/probe-comm-events, 1 to 5). The events go to the last one.
/// An overlapped one's event is never set after the next call (5f, 5h).
pub(super) fn wait_comm_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, mask, overlapped] = args else {
        unreachable!()
    };
    let thread = process(cpu).current_thread().map_or(0, |t| t.id);
    if let Some(at) = cpu
        .bus
        .win32
        .comm_waits
        .iter()
        .position(|w| w.overlapped == 0 && w.thread == thread)
    {
        return go_on_waiting(cpu, at);
    }
    if !write_out(cpu, mask, &[0; 4]) {
        return None;
    }
    let Some(i) = port(cpu, handle) else {
        return Some(FALSE);
    };
    let (sft, overlapped) = match &cpu.bus.win32.comm[i] {
        port if *port.overlapped => (port.sft, overlapped),
        port => (port.sft, 0),
    };
    let event = match overlapped {
        0 => None,
        // It is written once the wait is under way.
        at => {
            if !cpu.bus.guest_probe(at, OVERLAPPED, true) {
                return None;
            }
            let handle = cpu.bus.guest_read_32(at + 16);
            object::event_of(cpu, handle)
        }
    };
    if let Some(events) = take_events(cpu, i) {
        cpu.bus.guest_write_32(mask, events);
        if let Some(event) = event {
            crate::win32::winmm::callback::set_event(cpu, event);
        }
        return Some(TRUE);
    }
    if let Some(at) = wait_on(cpu, sft)
        && cpu.bus.win32.comm_waits[at].overlapped != 0
    {
        let wait = cpu.bus.win32.comm_waits.remove(at);
        drop_wait(&mut cpu.bus, wait);
    }
    let owner = process(cpu).id;
    let look_at = cpu.bus.clock.now_micros() + READ_POLL;
    let waits = &mut cpu.bus.win32.comm_waits;
    waits.push(EventWait {
        sft: Some(sft),
        process: owner,
        thread,
        mask,
        overlapped,
        event,
        ended: None,
        look_at,
    });
    let at = waits.len() - 1;
    if overlapped == 0 {
        return go_on_waiting(cpu, at);
    }
    cpu.bus.reschedule_timers();
    if let Some(event) = event {
        object::objects(cpu).hold(event);
        set_signaled(cpu, event, false);
    }
    // InternalHigh is the mask's place on Windows 98 SE too (5c).
    cpu.bus.guest_write_32(overlapped, 0);
    cpu.bus.guest_write_32(overlapped + 4, mask);
    set_error(cpu, ERROR_IO_PENDING);
    Some(FALSE)
}

/// The running thread's WaitCommEvent at `at`: its events once it ended,
/// else the thread sleeps and the call runs again. One whose port closed
/// never ends (2g).
fn go_on_waiting(cpu: &mut Cpu, at: usize) -> Option<u32> {
    let EventWait {
        sft, mask, ended, ..
    } = cpu.bus.win32.comm_waits[at];
    if let Some(events) = ended {
        // Its page may have left the memory meanwhile: the events then
        // stay for when the call runs again.
        if !write_out(cpu, mask, &events.to_le_bytes()) {
            return None;
        }
        cpu.bus.win32.comm_waits.remove(at);
        return Some(TRUE);
    }
    if let Some(i) = sft.and_then(|sft| port_of_file(cpu, sft)) {
        pump(cpu, i, 0);
        if cpu.bus.win32.comm_waits[at].ended.is_some() {
            return go_on_waiting(cpu, at);
        }
    }
    let poll = cpu.bus.clock.now_micros() + READ_POLL;
    super::file::retry_at(cpu, sft.map(|_| poll));
    None
}

fn set_signaled(cpu: &mut Cpu, event: u32, to: bool) {
    if to {
        crate::win32::winmm::callback::set_event(cpu, event);
    } else if let Some(o) = object::objects(cpu).get_mut(event)
        && let Kind::Event { signaled, .. } = &mut o.kind
    {
        *signaled = false;
    }
}

/// The place of the last WaitCommEvent under way on the port `sft`.
fn wait_on(cpu: &Cpu, sft: u16) -> Option<usize> {
    let waits = &cpu.bus.win32.comm_waits;
    waits
        .iter()
        .rposition(|w| w.sft == Some(sft) && w.ended.is_none())
}

/// The events that came to the port `i`, once one of its mask has.
fn take_events(cpu: &mut Cpu, i: usize) -> Option<u32> {
    let port = &mut cpu.bus.win32.comm[i];
    (*port.events & port.mask != 0).then(|| std::mem::take(&mut *port.events))
}

/// Give the events that came to the port `i` to the WaitCommEvent under
/// way on it. Without one they stay for the next.
fn give_events(cpu: &mut Cpu, i: usize) {
    if let Some(at) = wait_on(cpu, cpu.bus.win32.comm[i].sft)
        && let Some(events) = take_events(cpu, i)
    {
        end_wait(cpu, at, events);
    }
}

/// End the WaitCommEvent at `at` with `events`. An overlapped one's mask
/// is written and its event set; a thread's returns them when it looks
/// again, and so do those of other threads on the port, with no events
/// (3g).
fn end_wait(cpu: &mut Cpu, at: usize, events: u32) {
    let waits = &mut cpu.bus.win32.comm_waits;
    if waits[at].overlapped == 0 {
        let sft = waits[at].sft;
        for wait in waits
            .iter_mut()
            .filter(|w| w.sft == sft && w.overlapped == 0)
        {
            wait.ended.get_or_insert(0);
        }
        waits[at].ended = Some(events);
        return;
    }
    let wait = waits.remove(at);
    write_process_bytes(cpu, wait.process, wait.mask, &events.to_le_bytes());
    if let Some(event) = wait.event {
        set_signaled(cpu, event, true);
    }
    drop_wait(&mut cpu.bus, wait);
}

/// Let go of the event of a WaitCommEvent that is over.
fn drop_wait(bus: &mut Bus, wait: EventWait) {
    if let Some(event) = wait.event {
        bus.win32.objects.release(event);
    }
}

/// The thread `tid` ended. Its WaitCommEvents take no more events, which
/// stay for the next one, and an overlapped one's event isn't set
/// (fixtures/probe-comm-events, 6a).
pub(crate) fn thread_ended(win32: &mut crate::win32::Win32, tid: u32) {
    let (gone, rest) = std::mem::take(&mut *win32.comm_waits)
        .into_iter()
        .partition(|w: &EventWait| w.thread == tid);
    *win32.comm_waits = rest;
    for event in gone.into_iter().filter_map(|w| w.event) {
        win32.objects.release(event);
    }
}

/// Whether a ReadFile or WriteFile with `overlapped` of the file `sft`
/// writes it: on a port opened with FILE_FLAG_OVERLAPPED.
fn takes_overlapped(cpu: &Cpu, sft: u16, overlapped: u32) -> bool {
    overlapped != 0 && port_of_file(cpu, sft).is_some_and(|i| *cpu.bus.win32.comm[i].overlapped)
}

/// Whether `done_in_call` can write the OVERLAPPED of a ReadFile or
/// WriteFile, or has none to write. False when its page isn't there,
/// which then faults: this comes before the characters go out or are
/// taken, as the call runs again.
pub(super) fn can_be_done(cpu: &mut Cpu, sft: u16, overlapped: u32) -> bool {
    !takes_overlapped(cpu, sft, overlapped) || cpu.bus.guest_probe(overlapped, OVERLAPPED, true)
}

/// The OVERLAPPED of a ReadFile or WriteFile of `count` characters, which
/// was done in the call, as Windows 98 SE leaves it: its event set, and a
/// status that isn't one (fixtures/probe-comm-events, 5k to 5m). Windows
/// sets a WriteFile's event when the characters have been sent (6b). False, with
/// nothing written, for a file that isn't a port opened with
/// FILE_FLAG_OVERLAPPED.
pub(super) fn done_in_call(cpu: &mut Cpu, sft: u16, overlapped: u32, count: u32) -> bool {
    if !takes_overlapped(cpu, sft, overlapped) {
        return false;
    }
    cpu.bus.guest_write_32(overlapped, u32::MAX);
    cpu.bus.guest_write_32(overlapped + 4, count);
    let handle = cpu.bus.guest_read_32(overlapped + 16);
    if let Some(event) = object::event_of(cpu, handle) {
        set_signaled(cpu, event, true);
    }
    true
}

/// GetOverlappedResult on a serial port: the OVERLAPPED's event says
/// whether its call is done. The count is its InternalHigh, 0 before
/// that, which for a WaitCommEvent is written only when the program asked
/// to wait (fixtures/probe-comm-events, 5c, 5d, 5i, 5k, 5n).
pub(super) fn overlapped_result(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, overlapped, transferred, wait] = args else {
        unreachable!()
    };
    let bytes = read_in(cpu, overlapped, 20)?;
    let owner = process(cpu).id;
    let done = match object::event_of(cpu, get_32(&bytes, 16)) {
        Some(event) => matches!(
            object::objects(cpu).get(event).map(|o| &o.kind),
            Some(Kind::Event { signaled: true, .. })
        ),
        None => {
            let waits = &cpu.bus.win32.comm_waits;
            !waits
                .iter()
                .any(|w| w.overlapped == overlapped && w.process == owner)
        }
    };
    if !done && wait != 0 {
        let poll = cpu.bus.clock.now_micros() + READ_POLL;
        super::file::retry_at(cpu, Some(poll));
        return None;
    }
    let count = if done { &bytes[4..8] } else { &[0; 4] };
    if (wait != 0 || get_32(&bytes, 0) != 0) && !write_out(cpu, transferred, count) {
        return None;
    }
    if !done {
        set_error(cpu, ERROR_IO_INCOMPLETE);
    }
    Some(u32::from(done))
}

/// GetCommConfig(handle, config, size): a COMMCONFIG without provider
/// data, whose size goes to `*size` (fixtures/probe-comm-events, 8c, 8d).
/// Windows 98 SE succeeds also where `*size` was too small, and writes
/// none of it. It leaves the structure's reserved fields alone.
pub(super) fn get_comm_config(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, at, size_at] = args else {
        unreachable!()
    };
    let Some(i) = port(cpu, handle) else {
        return Some(FALSE);
    };
    let dcb = cpu.bus.win32.comm[i].dcb;
    let room = get_32(&read_in(cpu, size_at, 4)?, 0);
    if !cpu.bus.guest_probe(size_at, 4, true) {
        return None;
    }
    if room >= COMMCONFIG {
        // wVersion, then the DCB up to wReserved1, then PST_RS232, no
        // provider data and its first byte.
        let mut end = [0; 13];
        put_32(&mut end, 0, 1);
        if !cpu.bus.guest_probe(at, COMMCONFIG as usize, true) {
            return None;
        }
        cpu.bus.guest_write_32(at, COMMCONFIG);
        cpu.bus.guest_write_bytes(at + 4, &[0, 1]);
        cpu.bus
            .guest_write_bytes(at + CONFIG_DCB, &dcb[..DCB_EVTCHAR + 1]);
        cpu.bus
            .guest_write_bytes(at + CONFIG_DCB + DCB_SIZE as u32, &end);
    }
    cpu.bus.guest_write_32(size_at, COMMCONFIG);
    Some(TRUE)
}

/// SetCommConfig(handle, config, size): SetCommState with the
/// COMMCONFIG's DCB. Nothing else in it counts. A `size` too small for one
/// and a DCB the port can't do give ERROR_INVALID_FUNCTION
/// (fixtures/probe-comm-events, 8e to 8i).
pub(super) fn set_comm_config(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, at, size] = args else {
        unreachable!()
    };
    let Some(i) = port(cpu, handle) else {
        return Some(FALSE);
    };
    let set = size >= COMMCONFIG && set_dcb(cpu, i, at.wrapping_add(CONFIG_DCB))?;
    if !set {
        set_error(cpu, ERROR_INVALID_FUNCTION);
    }
    Some(u32::from(set))
}

/// Look for the events that WaitCommEvents wait for, and whether an
/// overlapped one ended. Called on every scheduler tick, and when `due`.
pub(crate) fn tick(cpu: &mut Cpu) -> bool {
    if cpu.bus.win32.comm_waits.is_empty() {
        return false;
    }
    let before = overlapped_waits(&cpu.bus.win32).count();
    for i in 0..cpu.bus.win32.comm.len() {
        if wait_on(cpu, cpu.bus.win32.comm[i].sft).is_some() {
            pump(cpu, i, 0);
        }
    }
    let next = cpu.bus.clock.now_micros() + READ_POLL;
    for wait in cpu.bus.win32.comm_waits.iter_mut() {
        wait.look_at = next;
    }
    overlapped_waits(&cpu.bus.win32).count() < before
}

/// When `tick` has to look next: while an overlapped WaitCommEvent is
/// under way, as often as a waiting ReadFile looks. A thread that waits
/// in the call looks by itself (`go_on_waiting`).
pub(crate) fn due(win32: &crate::win32::Win32) -> Option<u64> {
    overlapped_waits(win32).map(|w| w.look_at).min()
}

fn overlapped_waits(win32: &crate::win32::Win32) -> impl Iterator<Item = &EventWait> {
    win32.comm_waits.iter().filter(|w| w.overlapped != 0)
}

/// GetCommMask(handle, mask): SetCommMask's events to `*mask`.
pub(super) fn get_comm_mask(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let mask = cpu.bus.win32.comm[i].mask;
    write_out(cpu, args[1], &mask.to_le_bytes()).then_some(TRUE)
}

/// GetCommModemStatus(handle, status): the modem status lines to
/// `*status`: MS_CTS_ON, MS_DSR_ON, MS_RING_ON and MS_RLSD_ON, the
/// modem status register's top four bits.
pub(super) fn get_comm_modem_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let n = cpu.bus.win32.comm[i].id as usize;
    let msr = cpu.bus.serial_status(n).map_or(0, |(_, msr)| msr);
    let status = (msr & 0xF0) as u32;
    write_out(cpu, args[1], &status.to_le_bytes()).then_some(TRUE)
}

/// EscapeCommFunction(handle, function): SETXOFF and SETXON hold
/// transmission and let it go on, as an XOFF and an XON from the other
/// end do; SETRTS, CLRRTS, SETDTR and CLRDTR set the lines; SETBREAK and
/// CLRBREAK are SetCommBreak and ClearCommBreak. RESETDEV does nothing
/// to a serial port. FALSE with ERROR_INVALID_PARAMETER for another
/// function.
pub(super) fn escape_comm_function(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let n = cpu.bus.win32.comm[i].id as usize;
    match args[1] {
        SETXOFF => cpu.bus.win32.comm[i].xoff = true,
        SETXON => cpu.bus.win32.comm[i].xoff = false,
        SETRTS => win16::set_modem_line(&mut cpu.bus, n, false, true),
        CLRRTS => win16::set_modem_line(&mut cpu.bus, n, false, false),
        SETDTR => win16::set_modem_line(&mut cpu.bus, n, true, true),
        CLRDTR => win16::set_modem_line(&mut cpu.bus, n, true, false),
        RESETDEV => {}
        SETBREAK => comm_break(cpu, i, true),
        CLRBREAK => comm_break(cpu, i, false),
        _ => return invalid(cpu),
    }
    pump(cpu, i, 0);
    Some(TRUE)
}

/// The open port `i`'s line in a break, with transmission held, or back.
fn comm_break(cpu: &mut Cpu, i: usize, on: bool) {
    let port = &mut cpu.bus.win32.comm[i];
    port.brk = on;
    let n = port.id as usize;
    win16::set_break(&mut cpu.bus, n, on);
}

/// SetCommBreak(handle) and ClearCommBreak(handle): the line in a break,
/// with transmission held, and back.
pub(super) fn set_comm_break(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    escape_comm_function(cpu, &[args[0], SETBREAK])
}

pub(super) fn clear_comm_break(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    escape_comm_function(cpu, &[args[0], CLRBREAK])
}

/// TransmitCommChar(handle, char): the character out at once, ahead of
/// what transmission holds. FALSE with ERROR_INVALID_PARAMETER in a
/// break. Its end is EV_TXEMPTY (fixtures/probe-comm-events, 3h and 3i).
pub(super) fn transmit_comm_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let port = &mut cpu.bus.win32.comm[i];
    if port.brk {
        return invalid(cpu);
    }
    *port.sending = true;
    let n = port.id as usize;
    cpu.bus.serial_send(n, args[1] as u8);
    Some(TRUE)
}

/// GetCommTimeouts(handle, timeouts): the COMMTIMEOUTS ReadFile and
/// WriteFile go by.
pub(super) fn get_comm_timeouts(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let bytes: Vec<u8> = cpu.bus.win32.comm[i]
        .timeouts
        .iter()
        .flat_map(|t| t.to_le_bytes())
        .collect();
    write_out(cpu, args[1], &bytes).then_some(TRUE)
}

/// SetCommTimeouts(handle, timeouts): the COMMTIMEOUTS from now on.
pub(super) fn set_comm_timeouts(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = port(cpu, args[0]) else {
        return Some(FALSE);
    };
    let bytes = read_in(cpu, args[1], 20)?;
    cpu.bus.win32.comm[i].timeouts = std::array::from_fn(|k| get_32(&bytes, k * 4));
    Some(TRUE)
}

/// When a ReadFile of `n` characters that began at `since` (the clock's
/// microseconds) ends by its timeouts, the last character having come at
/// `received_at` and `queued` waiting: never (None), or by the total
/// timeout of ReadTotalTimeoutMultiplier times `n` plus
/// ReadTotalTimeoutConstant milliseconds, or ReadIntervalTimeout after a
/// character once one came, as Microsoft's documentation of COMMTIMEOUTS
/// describes them; a timeout of 0 is one not used.
///
/// The documentation leaves most forms with ReadIntervalTimeout MAXDWORD
/// open (`read_now` has the two it gives). For the others this goes by
/// what Windows NT's serial driver does: there is no interval timeout, a
/// constant of MAXDWORD sets no total timeout, and a multiplier of
/// MAXDWORD makes the constant the time to wait for one character, so a
/// constant of 0 ends the wait at once. Windows 98's port driver wasn't
/// measured.
fn read_due(
    timeouts: &[u32; 5],
    n: u32,
    since: u64,
    received_at: u64,
    queued: usize,
) -> Option<u64> {
    let &[interval, multiplier, constant, ..] = timeouts;
    let ms = |ms: u64| ms.saturating_mul(1000);
    let total = if interval == MAXDWORD {
        match (multiplier, constant) {
            (_, MAXDWORD) => None,
            (MAXDWORD, _) => Some(constant as u64),
            _ => Some((multiplier as u64).saturating_mul(n as u64) + constant as u64),
        }
    } else if multiplier != 0 || constant != 0 {
        Some((multiplier as u64).saturating_mul(n as u64) + constant as u64)
    } else {
        None
    };
    let total = total.map(|t| since.saturating_add(ms(t)));
    let interval = (interval != 0 && interval != MAXDWORD && queued > 0)
        .then(|| received_at.max(since).saturating_add(ms(interval as u64)));
    match (total, interval) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Whether a ReadFile of `n` characters returns at once with the
/// `queued` the receive queue has, `first` when it hasn't waited yet.
/// It does with all `n`. COMMTIMEOUTS's documentation gives two more:
/// with ReadIntervalTimeout MAXDWORD and both totals 0 a read takes what
/// is there, even nothing; with ReadIntervalTimeout and the multiplier
/// MAXDWORD and a constant above 0 and below MAXDWORD it takes what is
/// there if anything is, else the first character to come within the
/// constant. The rest goes by Windows NT's serial driver (`read_due`):
/// with ReadIntervalTimeout MAXDWORD, a constant below MAXDWORD and other
/// totals, a read that finds characters queued when it starts takes them,
/// and one that finds none waits for all `n` within the total timeout.
fn read_now(timeouts: &[u32; 5], n: u32, queued: usize, first: bool) -> bool {
    let &[interval, multiplier, constant, ..] = timeouts;
    queued >= n as usize
        || (interval == MAXDWORD && multiplier == 0 && constant == 0)
        || (interval == MAXDWORD
            && constant != MAXDWORD
            && queued > 0
            && (first || multiplier == MAXDWORD))
}

/// ReadFile of the open port `i`: up to `n` characters of its receive
/// queue to `buffer`, as its timeouts say. Without them it waits for all
/// `n`. The count read and no error, or ERROR_OPERATION_ABORTED for a
/// read PurgeComm ended; None when a page isn't there, or the thread
/// waits for characters, and the call runs again then.
pub(super) fn read(cpu: &mut Cpu, i: usize, buffer: u32, n: u32) -> Option<(u32, Option<u32>)> {
    pump(cpu, i, n as usize);
    let now = cpu.bus.clock.now_micros();
    let thread = process(cpu).current_thread().map_or(0, |t| t.id);
    let port = &mut cpu.bus.win32.comm[i];
    let waiting = port.reads.iter().position(|r| r.thread == thread);
    if let Some(w) = waiting
        && port.reads[w].aborted
    {
        port.reads.remove(w);
        return Some((0, Some(ERROR_OPERATION_ABORTED)));
    }
    let queued = port.input.len();
    if !read_now(&port.timeouts, n, queued, waiting.is_none()) {
        let since = waiting.map_or(now, |w| port.reads[w].since);
        let due = read_due(&port.timeouts, n, since, port.received_at, queued);
        if due.is_none_or(|due| now < due) {
            if waiting.is_none() {
                // The reads of threads that ended while they waited go.
                let processes = &cpu.bus.win32.processes;
                let alive = |id: u32| {
                    processes
                        .iter()
                        .flat_map(|p| &p.threads)
                        .any(|t| t.id == id && t.exit_code.is_none())
                };
                let port = &mut cpu.bus.win32.comm[i];
                port.reads.retain(|r| alive(r.thread));
                port.reads.push(Waiting {
                    thread,
                    since,
                    aborted: false,
                });
            }
            let poll = now + READ_POLL;
            super::file::retry_at(cpu, Some(due.map_or(poll, |due| due.min(poll))));
            return None;
        }
    }
    port.reads.retain(|r| r.thread != thread);
    let count = queued.min(n as usize);
    let bytes: Vec<u8> = port.input.iter().take(count).copied().collect();
    if !write_out(cpu, buffer, &bytes) {
        return None;
    }
    cpu.bus.win32.comm[i].input.drain(..count);
    Some((count as u32, None))
}

/// WriteFile of the open port `i`: the `n` characters at `buffer` out,
/// or into what transmission holds while it is held. The UART takes all
/// of them at once, so the write timeouts never end one. The count
/// written; None when a page isn't there.
pub(super) fn write(cpu: &mut Cpu, i: usize, buffer: u32, n: u32) -> Option<(u32, Option<u32>)> {
    let bytes = read_in(cpu, buffer, n as usize)?;
    pump(cpu, i, 0);
    let port = &mut cpu.bus.win32.comm[i];
    *port.sending |= n != 0;
    if port.xoff || port.brk {
        port.held.extend(&bytes);
    } else {
        let id = port.id as usize;
        for byte in bytes {
            cpu.bus.serial_send(id, byte);
        }
    }
    Some((n, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dcb(rate: u32, size: u8, parity: u8, stop: u8) -> Vec<u8> {
        let mut dcb = vec![0u8; DCB_SIZE];
        put_32(&mut dcb, DCB_BAUD, rate);
        dcb[DCB_BYTESIZE] = size;
        dcb[DCB_PARITY] = parity;
        dcb[DCB_STOPBITS] = stop;
        dcb[DCB_XONCHAR] = XON;
        dcb[DCB_XOFFCHAR] = XOFF;
        dcb
    }

    #[test]
    fn dcb_lines_the_uart_can_do() {
        let line = dcb_line(&dcb(1200, 7, 0, 0)).unwrap();
        assert_eq!(
            (line.divisor, line.size, line.parity, line.stop),
            (96, 7, 0, 0)
        );
        assert_eq!(dcb_line(&dcb(115_200, 8, 2, 2)).unwrap().divisor, 1);
        assert_eq!(dcb_line(&dcb(110, 5, 1, 1)).unwrap().divisor, 1047);
        for bad in [
            dcb(0, 8, 0, 0),
            dcb(1, 8, 0, 0),
            dcb(230_400, 8, 0, 0),
            dcb(9600, 4, 0, 0),
            dcb(9600, 9, 0, 0),
            dcb(9600, 8, 5, 0),
            dcb(9600, 8, 0, 1),
            dcb(9600, 8, 0, 3),
        ] {
            assert_eq!(dcb_line(&bad), None, "{bad:?}");
        }
        let mut same = dcb(9600, 8, 0, 0);
        same[DCB_XOFFCHAR] = XON;
        // Windows 98 SE takes this, and 5 data bits with 2 stop bits.
        assert!(dcb_line(&same).is_some());
        assert!(dcb_line(&dcb(9600, 5, 0, 2)).is_some());
    }

    /// A port is looked at again a while after the last look, which isn't
    /// a thread's wait that is overdue: a DOS program's turn would end for
    /// it each time. A thread that ended waits no more.
    #[test]
    fn an_overlapped_wait_has_a_time_to_look_at_its_port() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let wait = |thread, overlapped| EventWait {
            sft: Some(5),
            thread,
            overlapped,
            ..EventWait::default()
        };
        cpu.bus.win32.comm_waits.push(wait(7, 0));
        assert_eq!(due(&cpu.bus.win32), None);
        cpu.bus.win32.comm_waits.push(wait(7, 0x1000));
        assert!(!tick(&mut cpu));
        let next = cpu.bus.clock.now_micros() + READ_POLL;
        assert_eq!(due(&cpu.bus.win32), Some(next));
        assert_eq!(crate::win32::thread::wait_due(&cpu.bus.win32, 0), None);
        cpu.bus.win32.comm_waits.push(wait(8, 0x2000));
        thread_ended(&mut cpu.bus.win32, 7);
        assert_eq!(cpu.bus.win32.comm_waits.len(), 1);
        assert_eq!(cpu.bus.win32.comm_waits[0].thread, 8);
    }

    #[test]
    fn reads_end_as_the_timeouts_say() {
        // No timeouts: all of it, however long that takes.
        assert!(!read_now(&[0; 5], 4, 3, true));
        assert!(read_now(&[0; 5], 4, 4, false));
        assert_eq!(read_due(&[0; 5], 4, 1000, 0, 3), None);
        // What there is, at once.
        assert!(read_now(&[MAXDWORD, 0, 0, 0, 0], 4, 0, true));
        // One character or more, waiting up to the constant for one.
        let one = [MAXDWORD, MAXDWORD, 50, 0, 0];
        assert!(!read_now(&one, 4, 0, true));
        assert!(read_now(&one, 4, 1, false));
        assert_eq!(read_due(&one, 4, 1000, 0, 0), Some(51_000));
        // With a constant of 0 the wait for one character ends at once,
        // as Windows NT's serial driver ends it.
        let none = [MAXDWORD, MAXDWORD, 0, 0, 0];
        assert_eq!(read_due(&none, 4, 1000, 0, 0), Some(1000));
        // With a constant of MAXDWORD there is no timeout: all of it.
        let never = [MAXDWORD, MAXDWORD, MAXDWORD, 0, 0];
        assert!(!read_now(&never, 4, 1, true));
        assert_eq!(read_due(&never, 4, 1000, 0, 1), None);
        // ReadIntervalTimeout MAXDWORD with other totals: what there is
        // when the read starts with something, else all of it within the
        // total timeout.
        let some = [MAXDWORD, 10, 5, 0, 0];
        assert!(read_now(&some, 4, 1, true));
        assert!(!read_now(&some, 4, 0, true));
        assert!(!read_now(&some, 4, 1, false));
        assert_eq!(read_due(&some, 4, 1000, 0, 1), Some(46_000));
        // A total timeout of 10 ms a character plus 5 ms.
        let total = [0, 10, 5, 0, 0];
        assert_eq!(read_due(&total, 4, 1000, 0, 0), Some(46_000));
        // An interval of 20 ms, counted once a character came.
        let interval = [20, 0, 0, 0, 0];
        assert_eq!(read_due(&interval, 4, 1000, 0, 0), None);
        assert_eq!(read_due(&interval, 4, 1000, 5000, 1), Some(25_000));
        // Both: the earlier.
        let both = [20, 10, 5, 0, 0];
        assert_eq!(read_due(&both, 4, 1000, 5000, 1), Some(25_000));
        assert_eq!(read_due(&both, 1, 1000, 5000, 1), Some(16_000));
    }
}
