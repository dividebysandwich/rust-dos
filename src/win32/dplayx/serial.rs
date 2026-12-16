//! DirectPlay session datagrams over an emulated null-modem cable.
//! Byte stuffing and a checksum allow the next delimiter to restore
//! framing after a UART overrun or a disconnected peer.

use std::collections::VecDeque;

use super::{DPERR_UNAVAILABLE, SERIAL, address, objects, play};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::net::frame::Mac;
use crate::serial::PortType;
use crate::serial::uart::{MSR_CTS, MSR_DSR};

const FLAG: u8 = 0x7e;
const ESCAPE: u8 = 0x7d;
const ESCAPE_MASK: u8 = 0x20;
const HEADER: usize = 6;
const CHECKSUM: usize = 4;
pub(super) const MAX_PAYLOAD: usize = 1500 - crate::net::ipx::HEADER;
const MAX_FRAME: usize = HEADER + MAX_PAYLOAD + CHECKSUM;

/// Append a frame to an already bounded transmit queue.
fn frame(from: Mac, payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER + payload.len() + CHECKSUM);
    packet.extend(from.0);
    packet.extend(payload);
    packet.extend(crc32fast::hash(&packet).to_le_bytes());
    let mut wire = Vec::with_capacity(packet.len() + 2);
    wire.push(FLAG);
    for byte in packet {
        if matches!(byte, FLAG | ESCAPE) {
            wire.extend([ESCAPE, byte ^ ESCAPE_MASK]);
        } else {
            wire.push(byte);
        }
    }
    wire.push(FLAG);
    wire
}

#[derive(Clone, Debug, Default)]
pub(super) struct Decoder {
    bytes: Vec<u8>,
    receiving: bool,
    escaped: bool,
}

crate::state_fields!(Decoder {
    bytes,
    receiving,
    escaped
});

impl Decoder {
    pub(super) fn receive(&mut self, byte: u8) -> Option<(Mac, Vec<u8>)> {
        if byte == FLAG {
            let frame = if self.receiving && !self.escaped {
                self.complete()
            } else {
                None
            };
            self.bytes.clear();
            self.receiving = true;
            self.escaped = false;
            return frame;
        }
        if !self.receiving {
            return None;
        }
        if byte == ESCAPE && !self.escaped {
            self.escaped = true;
            return None;
        }
        if self.bytes.len() == MAX_FRAME {
            self.bytes.clear();
            self.receiving = false;
            return None;
        }
        let decoded = if std::mem::take(&mut self.escaped) {
            byte ^ ESCAPE_MASK
        } else {
            byte
        };
        self.bytes.push(decoded);
        None
    }

    fn complete(&self) -> Option<(Mac, Vec<u8>)> {
        let data_len = self.bytes.len().checked_sub(CHECKSUM)?;
        let (data, trailer) = self.bytes.split_at(data_len);
        let (source, payload) = data.split_first_chunk::<HEADER>()?;
        let checksum = u32::from_le_bytes(trailer.try_into().ok()?);
        (crc32fast::hash(data) == checksum).then(|| (Mac(*source), payload.to_vec()))
    }
}

/// Limit queued data so a paused or removed peer does not accumulate an
/// unbounded backlog. The session layer retransmits reliable messages.
const TX_LIMIT: usize = 64 * 1024;
const RX_LIMIT: usize = 32;

#[derive(Clone, Debug, Default)]
pub(super) struct Channel {
    pub(super) owner: usize,
    pub(super) node: Mac,
    modem_lines: u8,
    outgoing: VecDeque<u8>,
    incoming: VecDeque<(Mac, Vec<u8>)>,
    decoder: Decoder,
}

crate::state_fields!(Channel {
    owner,
    node,
    modem_lines,
    outgoing,
    incoming,
    decoder
});

impl Channel {
    fn new(owner: usize, node: Mac, modem_lines: u8) -> Self {
        Self {
            owner,
            node,
            modem_lines,
            outgoing: VecDeque::new(),
            incoming: VecDeque::new(),
            decoder: Decoder::default(),
        }
    }

    pub(super) fn send(&mut self, data: &[u8]) {
        if data.len() > MAX_PAYLOAD {
            return;
        }
        let bytes = frame(self.node, data);
        if self.outgoing.len() + bytes.len() <= TX_LIMIT {
            self.outgoing.extend(bytes);
        }
    }

    pub(super) fn receive(&mut self, byte: u8) {
        if let Some(packet) = self.decoder.receive(byte)
            && self.incoming.len() < RX_LIMIT
        {
            self.incoming.push_back(packet);
        }
    }

    pub(super) fn next_byte(&mut self) -> Option<u8> {
        self.outgoing.pop_front()
    }

    pub(super) fn packets(&mut self) -> impl Iterator<Item = (Mac, Vec<u8>)> {
        self.incoming.drain(..)
    }
}

pub(super) fn settings(cpu: &mut Cpu, connection: u32) -> Option<[u32; 5]> {
    let at = address::chunk_of_address(cpu, connection, address::DPAID_COM_PORT, 20)?;
    Some(std::array::from_fn(|i| {
        cpu.bus.guest_read_32(at + 4 * i as u32)
    }))
}

pub(super) fn claim(cpu: &mut Cpu, id: usize) -> Result<(), u32> {
    if play(cpu, id).provider != SERIAL {
        return Ok(());
    }
    let settings = *objects(cpu)[id].as_ref().unwrap().serial_settings;
    let [com, baud, stop, parity, flow] = settings.ok_or(DPERR_UNAVAILABLE)?;
    let index = com
        .checked_sub(1)
        .filter(|&n| n < 4)
        .ok_or(DPERR_UNAVAILABLE)? as usize;
    if let Some(channel) = &cpu.bus.win32.dplay.serial[index] {
        return if channel.owner == id {
            Ok(())
        } else {
            Err(DPERR_UNAVAILABLE)
        };
    }
    if cpu.bus.serial.settings.ports[index] != PortType::NullModem
        || crate::win32::kernel32::comm::is_open(&cpu.bus, index)
        || crate::win16::comm::is_open(cpu, index)
    {
        return Err(DPERR_UNAVAILABLE);
    }
    let divisor = 115200u32
        .checked_div(baud)
        .filter(|&x| x != 0 && x <= 65535)
        .ok_or(DPERR_UNAVAILABLE)? as u16;
    let parity = match parity {
        0 => 0,
        1 => 8,
        2 => 24,
        3 => 40,
        4 => 56,
        _ => return Err(DPERR_UNAVAILABLE),
    };
    let stop = match stop {
        0 => 0,
        2 => 4,
        _ => return Err(DPERR_UNAVAILABLE),
    };
    let lines = match flow {
        0 => 0,
        2 => MSR_CTS,
        3 => MSR_DSR,
        4 => MSR_CTS | MSR_DSR,
        _ => return Err(DPERR_UNAVAILABLE),
    };
    for (offset, value) in [
        (3, 0x80),
        (0, divisor as u8),
        (1, (divisor >> 8) as u8),
        (3, 3 | stop | parity),
        (1, 0),
        (2, 7),
        (4, 3),
    ] {
        if !cpu.bus.serial_set(index, offset, value) {
            return Err(DPERR_UNAVAILABLE);
        }
    }
    let node = Mac::random_local();
    let play = play(cpu, id);
    play.node = node;
    play.room = MAX_PAYLOAD as u32;
    cpu.bus.win32.dplay.serial[index] = Some(Channel::new(id, node, lines));
    Ok(())
}

pub(super) fn release(cpu: &mut Cpu, id: usize) {
    for index in 0..4 {
        if cpu.bus.win32.dplay.serial[index]
            .as_ref()
            .is_some_and(|c| c.owner == id)
        {
            cpu.bus.win32.dplay.serial[index] = None;
            cpu.bus.serial_clear_tx(index);
            cpu.bus.serial_set(index, 4, 0);
        }
    }
}

pub(crate) fn service(bus: &mut Bus, index: usize) {
    let Some(mut channel) = bus.win32.dplay.serial[index].take() else {
        return;
    };
    if bus.serial.settings.ports[index] != PortType::NullModem {
        return;
    }
    while let Some(byte) = bus.serial_receive(index) {
        channel.receive(byte);
    }
    if bus
        .serial_status(index)
        .is_some_and(|(_, msr)| msr & channel.modem_lines == channel.modem_lines)
        && let Some(pending) = bus.serial_sending(index)
    {
        for _ in pending..2 {
            let Some(byte) = channel.next_byte() else {
                break;
            };
            bus.serial_send(index, byte);
        }
    }
    bus.win32.dplay.serial[index] = Some(channel);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_frames_recover_after_a_dropped_byte() {
        let from = Mac([2, 0, FLAG, ESCAPE, 0, 1]);
        let payload = vec![FLAG, ESCAPE, 0, 1];
        let good = frame(from, &payload);
        let mut damaged = good.clone();
        damaged.remove(2);
        damaged.extend(good);
        let mut decoder = Decoder::default();
        let packets: Vec<_> = damaged
            .into_iter()
            .filter_map(|byte| decoder.receive(byte))
            .collect();
        assert_eq!(packets, [(from, payload)]);
    }
}
