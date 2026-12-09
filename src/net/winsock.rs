//! Built-in Windows' IPv4 endpoint on the emulator's Ethernet switch:
//! ARP, IPv4 with fragments and UDP, which is all a Winsock datagram
//! socket needs. Frames go to the switch's `Winsock` port, which the
//! LAN room's tunnel carries to the other members; this stack has no
//! default route and opens no host socket.
//!
//! The sockets themselves are the built-in Windows' (src/win32/wsock32/
//! udp.rs), and they are saved with the machine. This endpoint holds
//! only what the network gives: the neighbours' addresses, the
//! datagrams waiting for an address, and fragments being put together.
//! A load leaves it as it is, as the room stays joined.

use super::frame::{self, ETHERTYPE_ARP, ETHERTYPE_IPV4, Mac};
use super::nat::packet::{PROTO_UDP, checksum};
use std::collections::{BTreeMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddrV4};

/// The room's network: 10.0.0.0/8.
const PREFIX: u8 = 8;
/// Ethernet's MTU: the largest IPv4 packet in one frame.
const MTU: usize = frame::MAX_FRAME - frame::HEADER;
const IP_HEADER: usize = 20;
const UDP_HEADER: usize = 8;
/// The largest UDP payload one frame carries without fragments.
#[cfg(test)]
const MAX_UNFRAGMENTED: usize = MTU - IP_HEADER - UDP_HEADER;
/// The largest UDP payload IPv4 can carry: a 65,535-byte packet.
#[cfg(test)]
const MAX_UDP_PAYLOAD: usize = 65_535 - IP_HEADER - UDP_HEADER;

/// ARP, after RFC 1122 section 2.3.2: at most one request a second for
/// each address, a few tries before the datagrams waiting for it are
/// dropped, and an entry that ages out. Each address waits on its own,
/// so one that never answers holds up nothing else.
const ARP_INTERVAL: u64 = 1_000_000;
const ARP_TRIES: u8 = 3;
const ARP_LIFETIME: u64 = 600_000_000;
/// The datagrams kept for an address being asked for, newest last.
/// RFC 1122 asks for at least the latest one.
const ARP_QUEUE: usize = 32;
/// Datagrams being put together from fragments, and how long the
/// fragments wait: RFC 1122 section 3.3.2 recommends 60 to 120 s.
const REASSEMBLIES: usize = 16;
const REASSEMBLY_TIME: u64 = 60_000_000;

/// A UDP datagram the room sent to this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Datagram {
    pub(crate) from: SocketAddrV4,
    /// Its destination: this machine's address or a broadcast.
    pub(crate) to: SocketAddrV4,
    pub(crate) data: Vec<u8>,
}

enum Neighbor {
    Known {
        mac: Mac,
        expires: u64,
    },
    /// Asked for `tries` times, the last at `asked`; the datagrams that
    /// wait for the answer, each as the IPv4 packets that carry it, so
    /// a full queue drops a whole datagram and never some of its
    /// fragments.
    Asking {
        tries: u8,
        asked: u64,
        waiting: VecDeque<Vec<Vec<u8>>>,
    },
}

/// A datagram arriving in fragments: (offset, bytes) by offset, and the
/// payload's whole length once the last fragment came.
struct Reassembly {
    source: Ipv4Addr,
    destination: Ipv4Addr,
    id: u16,
    pieces: BTreeMap<usize, Vec<u8>>,
    total: Option<usize>,
    expires: u64,
}

pub(crate) struct Lan {
    mac: Mac,
    addr: Ipv4Addr,
    neighbors: BTreeMap<Ipv4Addr, Neighbor>,
    reassembly: Vec<Reassembly>,
    next_id: u16,
}

/// Whether `destination` is a broadcast for a machine at `own`: see
/// `Lan::is_broadcast`.
pub(crate) fn is_broadcast(own: Ipv4Addr, destination: Ipv4Addr) -> bool {
    let [a, b, c, _] = own.octets();
    destination.is_broadcast()
        || destination == Ipv4Addr::new(10, 255, 255, 255)
        || destination == Ipv4Addr::new(a, b, c, 255)
}

/// Whether `destination` is in the network of a machine at `own`.
pub(crate) fn reaches(own: Ipv4Addr, destination: Ipv4Addr) -> bool {
    let mask = u32::MAX << (32 - PREFIX);
    u32::from(destination) & mask == u32::from(own) & mask
}

impl Lan {
    pub(crate) fn new(mac: Mac) -> Self {
        // Keep 24 bits of node identity in the private room, except
        // the host octets a class-C application treats as special.
        let [_, _, _, a, b, c] = mac.0;
        Self {
            mac,
            addr: Ipv4Addr::new(10, a, b, c.clamp(1, 254)),
            neighbors: BTreeMap::new(),
            reassembly: Vec::new(),
            next_id: 1,
        }
    }

    pub(crate) fn mac(&self) -> Mac {
        self.mac
    }

    pub(crate) fn address(&self) -> Ipv4Addr {
        self.addr
    }

    /// Whether `destination` is a broadcast in the room: the limited
    /// one, the 10/8 network's, or a class-C one made, as old games do,
    /// by putting 255 in the last octet of the machine's own address.
    pub(crate) fn is_broadcast(&self, destination: Ipv4Addr) -> bool {
        is_broadcast(self.addr, destination)
    }

    /// Whether `destination` is in the room's network.
    fn reaches(&self, destination: Ipv4Addr) -> bool {
        reaches(self.addr, destination)
    }

    /// Send a UDP datagram from `source_port` to `to`, in fragments if
    /// it doesn't fit one frame. A broadcast goes to every member as the
    /// limited broadcast, which each of them takes whatever its own
    /// address. The frames to put on the switch are added to `out`.
    pub(crate) fn send(
        &mut self,
        source_port: u16,
        to: SocketAddrV4,
        payload: &[u8],
        now: u64,
        out: &mut Vec<Vec<u8>>,
    ) {
        let broadcast = self.is_broadcast(*to.ip());
        let destination = if broadcast {
            Ipv4Addr::BROADCAST
        } else {
            *to.ip()
        };
        let udp = udp_segment(self.addr, source_port, destination, to.port(), payload);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let packets = fragments(self.addr, destination, id, &udp);
        if broadcast {
            for packet in packets {
                out.push(frame::build(
                    Mac::BROADCAST,
                    self.mac,
                    ETHERTYPE_IPV4,
                    &packet,
                ));
            }
        } else {
            self.send_ip(destination, packets.collect(), now, out);
        }
    }

    /// Send the IPv4 `packets` of one datagram to `destination`, or keep
    /// them until its address is known.
    fn send_ip(
        &mut self,
        destination: Ipv4Addr,
        packets: Vec<Vec<u8>>,
        now: u64,
        out: &mut Vec<Vec<u8>>,
    ) {
        match self.neighbors.get_mut(&destination) {
            Some(Neighbor::Known { mac, expires }) if now < *expires => {
                for packet in &packets {
                    out.push(frame::build(*mac, self.mac, ETHERTYPE_IPV4, packet));
                }
            }
            Some(Neighbor::Asking { waiting, .. }) => {
                if waiting.len() == ARP_QUEUE {
                    waiting.pop_front();
                }
                waiting.push_back(packets);
            }
            _ => {
                self.neighbors.insert(
                    destination,
                    Neighbor::Asking {
                        tries: 1,
                        asked: now,
                        waiting: VecDeque::from([packets]),
                    },
                );
                out.push(self.arp(1, Mac::BROADCAST, Mac([0; 6]), destination));
            }
        }
    }

    /// An ARP frame from this machine: `operation` 1 asks for `ip`, 2
    /// answers `mac` with this machine's address.
    fn arp(&self, operation: u16, to: Mac, mac: Mac, ip: Ipv4Addr) -> Vec<u8> {
        let mut arp = vec![0, 1, 8, 0, 6, 4];
        arp.extend_from_slice(&operation.to_be_bytes());
        arp.extend_from_slice(&self.mac.0);
        arp.extend_from_slice(&self.addr.octets());
        arp.extend_from_slice(&mac.0);
        arp.extend_from_slice(&ip.octets());
        frame::build(to, self.mac, ETHERTYPE_ARP, &arp)
    }

    /// Ask again for the addresses that haven't answered, drop the
    /// datagrams of those that never did, and forget fragments that
    /// waited too long.
    pub(crate) fn poll(&mut self, now: u64, out: &mut Vec<Vec<u8>>) {
        let mut ask = Vec::new();
        self.neighbors.retain(|&ip, neighbor| match neighbor {
            Neighbor::Known { expires, .. } => now < *expires,
            Neighbor::Asking { tries, asked, .. } => {
                if now < *asked + ARP_INTERVAL {
                    return true;
                }
                if *tries >= ARP_TRIES {
                    return false;
                }
                *tries += 1;
                *asked = now;
                ask.push(ip);
                true
            }
        });
        for ip in ask {
            out.push(self.arp(1, Mac::BROADCAST, Mac([0; 6]), ip));
        }
        self.reassembly.retain(|r| now < r.expires);
    }

    /// Take a frame from the switch: answer and learn from ARP, and give
    /// back the UDP datagram it completes, if any.
    pub(crate) fn receive(
        &mut self,
        ethernet: &[u8],
        now: u64,
        out: &mut Vec<Vec<u8>>,
    ) -> Option<Datagram> {
        let payload = ethernet.get(frame::HEADER..)?;
        match u16::from_be_bytes([ethernet[12], ethernet[13]]) {
            ETHERTYPE_ARP => {
                self.receive_arp(payload, now, out);
                None
            }
            ETHERTYPE_IPV4 => self.receive_ip(payload, now),
            _ => None,
        }
    }

    fn receive_arp(&mut self, arp: &[u8], now: u64, out: &mut Vec<Vec<u8>>) {
        // Ethernet and IPv4, with addresses of 6 and 4 bytes.
        if arp.len() < 28 || arp[0..6] != [0, 1, 8, 0, 6, 4] {
            return;
        }
        let operation = u16::from_be_bytes([arp[6], arp[7]]);
        let sender = Mac(arp[8..14].try_into().unwrap());
        let sender_ip = Ipv4Addr::new(arp[14], arp[15], arp[16], arp[17]);
        let target_ip = Ipv4Addr::new(arp[24], arp[25], arp[26], arp[27]);
        if sender.is_group() || sender_ip == self.addr || !self.reaches(sender_ip) {
            return;
        }
        // RFC 826: update the sender's entry if there is one, and add it
        // if the frame is for this machine.
        let for_us = target_ip == self.addr;
        if for_us || self.neighbors.contains_key(&sender_ip) {
            let old = self.neighbors.insert(
                sender_ip,
                Neighbor::Known {
                    mac: sender,
                    expires: now + ARP_LIFETIME,
                },
            );
            if let Some(Neighbor::Asking { waiting, .. }) = old {
                for packet in waiting.into_iter().flatten() {
                    out.push(frame::build(sender, self.mac, ETHERTYPE_IPV4, &packet));
                }
            }
        }
        if for_us && operation == 1 {
            out.push(self.arp(2, sender, sender, sender_ip));
        }
    }

    fn receive_ip(&mut self, ip: &[u8], now: u64) -> Option<Datagram> {
        if ip.len() < IP_HEADER || ip[0] >> 4 != 4 {
            return None;
        }
        let header = (ip[0] & 0x0F) as usize * 4;
        let total = u16::from_be_bytes([ip[2], ip[3]]) as usize;
        if header < IP_HEADER || total < header || total > ip.len() {
            return None;
        }
        if checksum(&ip[..header], 0) != 0 || ip[9] != PROTO_UDP {
            return None;
        }
        let source = Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]);
        let destination = Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]);
        if destination != self.addr && !self.is_broadcast(destination) {
            return None;
        }
        let flags = u16::from_be_bytes([ip[6], ip[7]]);
        let more = flags & 0x2000 != 0;
        let offset = (flags & 0x1FFF) as usize * 8;
        let data = &ip[header..total];
        let segment = if more || offset != 0 {
            let id = u16::from_be_bytes([ip[4], ip[5]]);
            self.reassemble(source, destination, id, offset, more, data, now)?
        } else {
            data.to_vec()
        };
        udp_datagram(source, destination, &segment)
    }

    #[allow(clippy::too_many_arguments)]
    fn reassemble(
        &mut self,
        source: Ipv4Addr,
        destination: Ipv4Addr,
        id: u16,
        offset: usize,
        more: bool,
        data: &[u8],
        now: u64,
    ) -> Option<Vec<u8>> {
        let end = offset + data.len();
        if end > 65_535 - IP_HEADER || (more && !data.len().is_multiple_of(8)) {
            return None;
        }
        let at = match self
            .reassembly
            .iter()
            .position(|r| (r.source, r.destination, r.id) == (source, destination, id))
        {
            Some(at) => at,
            None => {
                if self.reassembly.len() == REASSEMBLIES {
                    self.reassembly.remove(0);
                }
                self.reassembly.push(Reassembly {
                    source,
                    destination,
                    id,
                    pieces: BTreeMap::new(),
                    total: None,
                    expires: now + REASSEMBLY_TIME,
                });
                self.reassembly.len() - 1
            }
        };
        let r = &mut self.reassembly[at];
        if !more {
            r.total = Some(end);
        }
        r.pieces.insert(offset, data.to_vec());
        let total = r.total?;
        let mut whole = Vec::with_capacity(total);
        for (&offset, piece) in &r.pieces {
            if offset > whole.len() {
                return None;
            }
            let skip = whole.len() - offset;
            if skip < piece.len() {
                whole.extend_from_slice(&piece[skip..]);
            }
        }
        if whole.len() < total {
            return None;
        }
        whole.truncate(total);
        self.reassembly.remove(at);
        Some(whole)
    }
}

/// A UDP segment, with its checksum, from `source`:`source_port` to
/// `destination`:`destination_port`.
fn udp_segment(
    source: Ipv4Addr,
    source_port: u16,
    destination: Ipv4Addr,
    destination_port: u16,
    payload: &[u8],
) -> Vec<u8> {
    let len = UDP_HEADER + payload.len();
    let mut udp = Vec::with_capacity(len);
    udp.extend_from_slice(&source_port.to_be_bytes());
    udp.extend_from_slice(&destination_port.to_be_bytes());
    udp.extend_from_slice(&(len as u16).to_be_bytes());
    udp.extend_from_slice(&[0, 0]);
    udp.extend_from_slice(payload);
    let sum = match checksum(&udp, pseudo_sum(source, destination, len)) {
        0 => 0xFFFF,
        sum => sum,
    };
    udp[6..8].copy_from_slice(&sum.to_be_bytes());
    udp
}

fn pseudo_sum(source: Ipv4Addr, destination: Ipv4Addr, len: usize) -> u32 {
    let [a, b, c, d] = source.octets();
    let [e, f, g, h] = destination.octets();
    [[a, b], [c, d], [e, f], [g, h]]
        .iter()
        .map(|&pair| u32::from(u16::from_be_bytes(pair)))
        .sum::<u32>()
        + u32::from(PROTO_UDP)
        + len as u32
}

/// The UDP datagram in `segment`, if its lengths and checksum are good.
fn udp_datagram(source: Ipv4Addr, destination: Ipv4Addr, segment: &[u8]) -> Option<Datagram> {
    if segment.len() < UDP_HEADER {
        return None;
    }
    let len = u16::from_be_bytes([segment[4], segment[5]]) as usize;
    if len < UDP_HEADER || len > segment.len() {
        return None;
    }
    let segment = &segment[..len];
    if segment[6..8] != [0, 0] && checksum(segment, pseudo_sum(source, destination, len)) != 0 {
        return None;
    }
    let port = |at: usize| u16::from_be_bytes([segment[at], segment[at + 1]]);
    Some(Datagram {
        from: SocketAddrV4::new(source, port(0)),
        to: SocketAddrV4::new(destination, port(2)),
        data: segment[UDP_HEADER..].to_vec(),
    })
}

/// The IPv4 packets that carry `payload`, in fragments of at most the
/// MTU, each but the last a multiple of 8 bytes long.
fn fragments(
    source: Ipv4Addr,
    destination: Ipv4Addr,
    id: u16,
    payload: &[u8],
) -> impl Iterator<Item = Vec<u8>> {
    let step = (MTU - IP_HEADER) & !7;
    let count = payload.len().div_ceil(step).max(1);
    (0..count).map(move |i| {
        let start = i * step;
        let end = (start + step).min(payload.len());
        let more = end < payload.len();
        let mut ip = Vec::with_capacity(IP_HEADER + end - start);
        ip.extend_from_slice(&[0x45, 0]);
        ip.extend_from_slice(&((IP_HEADER + end - start) as u16).to_be_bytes());
        ip.extend_from_slice(&id.to_be_bytes());
        let flags = (start / 8) as u16 | if more { 0x2000 } else { 0 };
        ip.extend_from_slice(&flags.to_be_bytes());
        ip.extend_from_slice(&[64, PROTO_UDP, 0, 0]);
        ip.extend_from_slice(&source.octets());
        ip.extend_from_slice(&destination.octets());
        let sum = checksum(&ip, 0);
        ip[10..12].copy_from_slice(&sum.to_be_bytes());
        ip.extend_from_slice(&payload[start..end]);
        ip
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Mac = Mac([2, 0, 0, 0, 0, 1]);
    const B: Mac = Mac([2, 0, 0, 0, 0, 2]);

    /// Carry every frame between `a` and `b` until both are quiet, from
    /// time `now`, and give back what each received.
    fn exchange(
        a: &mut Lan,
        b: &mut Lan,
        mut to_b: Vec<Vec<u8>>,
        now: u64,
    ) -> (Vec<Datagram>, Vec<Datagram>) {
        let (mut got_a, mut got_b) = (Vec::new(), Vec::new());
        let mut to_a: Vec<Vec<u8>> = Vec::new();
        while !to_a.is_empty() || !to_b.is_empty() {
            let mut next_b = Vec::new();
            for frame in to_a.drain(..) {
                got_a.extend(a.receive(&frame, now, &mut next_b));
            }
            let mut next_a = Vec::new();
            for frame in to_b.drain(..) {
                got_b.extend(b.receive(&frame, now, &mut next_a));
            }
            to_a = next_a;
            to_b = next_b;
        }
        (got_a, got_b)
    }

    #[test]
    fn recognizes_class_c_discovery_without_matching_unicast() {
        let lan = Lan::new(Mac([2, 0, 0, 16, 32, 1]));
        assert!(lan.is_broadcast(Ipv4Addr::new(10, 16, 32, 255)));
        assert!(lan.is_broadcast(Ipv4Addr::BROADCAST));
        assert!(!lan.is_broadcast(Ipv4Addr::new(10, 16, 32, 2)));
        assert!(!lan.is_broadcast(Ipv4Addr::new(10, 16, 33, 255)));
    }

    #[test]
    fn broadcast_discovery_and_unicast_reply_after_arp() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let mut out = Vec::new();
        let class_c = Ipv4Addr::new(10, 0, 0, 255);
        a.send(
            4700,
            SocketAddrV4::new(class_c, 4700),
            b"discover",
            0,
            &mut out,
        );
        let (_, got) = exchange(&mut a, &mut b, out, 0);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, b"discover");
        assert_eq!(got[0].from, SocketAddrV4::new(a.address(), 4700));
        assert_eq!(*got[0].to.ip(), Ipv4Addr::BROADCAST);

        let mut out = Vec::new();
        b.send(4701, got[0].from, b"reply", 0, &mut out);
        // An ARP request first: the reply waits for its answer.
        assert_eq!(out.len(), 1);
        let (got_b, got_a) = exchange(&mut b, &mut a, out, 0);
        assert!(got_b.is_empty());
        assert_eq!(got_a.len(), 1);
        assert_eq!(got_a[0].data, b"reply");
        assert_eq!(got_a[0].from, SocketAddrV4::new(b.address(), 4701));
        // A has learned B from B's request, so its answer needs no ARP.
        let mut out = Vec::new();
        a.send(4700, got_a[0].from, b"ack", 0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(frame::destination(&out[0]), Some(B));
    }

    #[test]
    fn an_address_that_never_answers_holds_up_nothing_else() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let gone = Ipv4Addr::new(10, 9, 9, 9);
        let mut out = Vec::new();
        for _ in 0..100 {
            a.send(1, SocketAddrV4::new(gone, 2), b"x", 0, &mut out);
        }
        // One request for the address, whatever waits for it.
        assert_eq!(out.len(), 1);
        // Another address is asked for at once, and answers.
        let mut more = Vec::new();
        a.send(1, SocketAddrV4::new(b.address(), 2), b"y", 0, &mut more);
        let (_, got) = exchange(&mut a, &mut b, more, 0);
        assert_eq!(got.len(), 1);
        // The unanswered address is asked for once a second, three times
        // in all, and then its datagrams are dropped.
        let mut asks = 0;
        for t in 1..=5 {
            let mut out = Vec::new();
            a.poll(t * ARP_INTERVAL, &mut out);
            asks += out.len();
        }
        assert_eq!(asks, 2);
        assert!(!a.neighbors.contains_key(&gone));
    }

    #[test]
    fn large_datagrams_go_in_fragments_and_come_back_whole() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let payload: Vec<u8> = (0..MAX_UDP_PAYLOAD).map(|i| i as u8).collect();
        for size in [
            MAX_UNFRAGMENTED,
            MAX_UNFRAGMENTED + 1,
            2000,
            MAX_UDP_PAYLOAD,
        ] {
            let mut out = Vec::new();
            a.send(
                5,
                SocketAddrV4::new(Ipv4Addr::BROADCAST, 6),
                &payload[..size],
                0,
                &mut out,
            );
            assert_eq!(out.len(), (size + UDP_HEADER).div_ceil(MTU - IP_HEADER));
            assert!(out.iter().all(|f| f.len() <= frame::MAX_FRAME));
            // Out of order, as a relay may deliver them.
            out.reverse();
            let (_, got) = exchange(&mut a, &mut b, out, 0);
            assert_eq!(got.len(), 1, "size {size}");
            assert_eq!(got[0].data, &payload[..size]);
        }
    }

    #[test]
    fn a_large_datagram_waits_whole_for_its_address() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let payload: Vec<u8> = (0..MAX_UDP_PAYLOAD).map(|i| i as u8).collect();
        let mut out = Vec::new();
        a.send(5, SocketAddrV4::new(b.address(), 6), &payload, 0, &mut out);
        // An ARP request: the datagram's 45 fragments, more than
        // ARP_QUEUE, wait for its answer.
        assert_eq!(out.len(), 1);
        let (_, got) = exchange(&mut a, &mut b, out, 0);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, payload);
    }

    #[test]
    fn unfinished_fragments_are_forgotten() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let mut out = Vec::new();
        a.send(
            5,
            SocketAddrV4::new(Ipv4Addr::BROADCAST, 6),
            &[1; 3000],
            0,
            &mut out,
        );
        out.pop();
        let (_, got) = exchange(&mut a, &mut b, out, 0);
        assert!(got.is_empty());
        assert_eq!(b.reassembly.len(), 1);
        b.poll(REASSEMBLY_TIME, &mut Vec::new());
        assert!(b.reassembly.is_empty());
    }

    #[test]
    fn bad_checksums_and_other_hosts_datagrams_are_dropped() {
        let (mut a, mut b) = (Lan::new(A), Lan::new(B));
        let mut out = Vec::new();
        a.send(
            5,
            SocketAddrV4::new(Ipv4Addr::BROADCAST, 6),
            b"data",
            0,
            &mut out,
        );
        let mut bad = out[0].clone();
        let last = frame::HEADER + IP_HEADER + UDP_HEADER + 3;
        bad[last] ^= 1;
        assert!(b.receive(&bad, 0, &mut Vec::new()).is_none());
        let elsewhere = udp_segment(a.address(), 5, Ipv4Addr::new(10, 1, 2, 3), 6, b"x");
        let packet = fragments(a.address(), Ipv4Addr::new(10, 1, 2, 3), 9, &elsewhere)
            .next()
            .unwrap();
        let frame = frame::build(B, A, ETHERTYPE_IPV4, &packet);
        assert!(b.receive(&frame, 0, &mut Vec::new()).is_none());
    }
}
