//! Built-in Windows' IPv4 endpoint on the emulator's Ethernet switch.
//! This stack has no default route and never calls a host socket API.

use super::frame::{MAX_FRAME, Mac};
use super::port::PortQueue;
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::udp;
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpCidr};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4};

const PREFIX: u8 = 8;
pub(crate) const MAX_UDP_PAYLOAD: usize = MAX_FRAME - 14 - 20 - 8;
const FIRST_EPHEMERAL: u16 = 49152;

/// A guest socket and its window notification request. `armed` is the
/// set of events that may post once before the guest reenables them.
#[derive(Clone, Copy, Default)]
pub(crate) struct Select {
    pub(crate) window: u32,
    pub(crate) message: u32,
    pub(crate) mask: u32,
    pub(crate) armed: u32,
}

pub(crate) struct GuestSocket {
    pub(crate) owner: u32,
    pub(crate) handle: SocketHandle,
    pub(crate) broadcast: bool,
    pub(crate) nonblocking: bool,
    pub(crate) select: Select,
}

/// A separate link and socket set, so this interface cannot use any of
/// the emulated card's routes or the host's network addresses.
pub(crate) struct Lan {
    mac: Mac,
    addr: Ipv4Addr,
    iface: Interface,
    sockets: SocketSet<'static>,
    pub(crate) guests: BTreeMap<u32, GuestSocket>,
    next_ephemeral: u16,
}

impl Lan {
    pub(crate) fn new(mac: Mac, now: u64) -> Self {
        // Keep 24 bits of node identity in the private room, except
        // the host octets a class-C application treats as special.
        let [_, _, _, a, b, c] = mac.0;
        let addr = Ipv4Addr::new(10, a, b, c.clamp(1, 254));
        let queue = PortQueue::default();
        let mut link = Link {
            rx: &queue,
            tx: Vec::new(),
        };
        let config = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac.0)));
        let mut iface = Interface::new(config, &mut link, Instant::from_micros(now as i64));
        iface.update_ip_addrs(|addresses| {
            addresses.push(IpCidr::new(addr.into(), PREFIX)).unwrap();
        });
        Self {
            mac,
            addr,
            iface,
            sockets: SocketSet::new(Vec::new()),
            guests: BTreeMap::new(),
            next_ephemeral: FIRST_EPHEMERAL,
        }
    }

    pub(crate) fn mac(&self) -> Mac {
        self.mac
    }

    pub(crate) fn address(&self) -> Ipv4Addr {
        self.addr
    }

    /// Old games also construct a class-C broadcast by replacing the
    /// last octet of their own address. Carry it as the room's limited
    /// broadcast, not as a unicast that would wait for an ARP reply.
    pub(crate) fn broadcast_destination(&self, destination: Ipv4Addr) -> bool {
        let [a, b, c, _] = self.addr.octets();
        destination.is_broadcast()
            || destination == Ipv4Addr::new(10, 255, 255, 255)
            || destination == Ipv4Addr::new(a, b, c, 255)
    }

    /// Check readiness and disarm the events the caller is about to post.
    pub(crate) fn take_ready(
        &mut self,
        read: u32,
        write: u32,
    ) -> impl Iterator<Item = (u32, Select, u32)> + '_ {
        let sockets = &self.sockets;
        self.guests.iter_mut().filter_map(move |(&id, guest)| {
            let select = &mut guest.select;
            let armed = select.mask & select.armed & (read | write);
            if armed == 0 {
                return None;
            }
            let socket = sockets.get::<udp::Socket>(guest.handle);
            let ready = (if socket.can_recv() { read } else { 0 }
                | if socket.is_open() && socket.can_send() {
                    write
                } else {
                    0
                })
                & armed;
            if ready == 0 {
                return None;
            }
            select.armed &= !ready;
            Some((id, *select, ready))
        })
    }

    pub(crate) fn open_udp(&mut self) -> SocketHandle {
        let buffer =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 32], vec![0; 32 * 1024]);
        self.sockets.add(udp::Socket::new(buffer(), buffer()))
    }

    pub(crate) fn udp(&mut self, socket: SocketHandle) -> &mut udp::Socket<'static> {
        self.sockets.get_mut(socket)
    }

    pub(crate) fn close(&mut self, socket: SocketHandle) {
        self.sockets.remove(socket);
    }

    pub(crate) fn open_guest(&mut self, id: u32, owner: u32) {
        let handle = self.open_udp();
        self.guests.insert(
            id,
            GuestSocket {
                owner,
                handle,
                broadcast: false,
                nonblocking: false,
                select: Select::default(),
            },
        );
    }

    pub(crate) fn close_guest(&mut self, id: u32) {
        if let Some(socket) = self.guests.remove(&id) {
            self.close(socket.handle);
        }
    }

    pub(crate) fn close_owner(&mut self, owner: u32) {
        let ids: Vec<_> = self
            .guests
            .iter()
            .filter(|(_, s)| s.owner == owner)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.close_guest(id);
        }
    }

    fn port_in_use(&self, port: u16) -> bool {
        self.guests
            .values()
            .any(|s| self.sockets.get::<udp::Socket>(s.handle).endpoint().port == port)
    }

    pub(crate) fn bind_guest(
        &mut self,
        handle: SocketHandle,
        address: Ipv4Addr,
        mut port: u16,
    ) -> bool {
        if port == 0 {
            for _ in FIRST_EPHEMERAL..=u16::MAX {
                let candidate = self.next_ephemeral;
                self.next_ephemeral = self
                    .next_ephemeral
                    .checked_add(1)
                    .unwrap_or(FIRST_EPHEMERAL);
                if !self.port_in_use(candidate) {
                    port = candidate;
                    break;
                }
            }
        }
        if port == 0 || self.port_in_use(port) {
            return false;
        }
        let socket = self.udp(handle);
        if address.is_unspecified() {
            socket.bind(port).is_ok()
        } else {
            socket.bind(SocketAddrV4::new(address, port)).is_ok()
        }
    }

    pub(crate) fn poll(&mut self, now: u64, queue: &PortQueue) -> Vec<Vec<u8>> {
        let mut link = Link {
            rx: queue,
            tx: Vec::new(),
        };
        self.iface.poll(
            Instant::from_micros(now as i64),
            &mut link,
            &mut self.sockets,
        );
        link.tx
    }
}

struct Link<'a> {
    rx: &'a PortQueue,
    tx: Vec<Vec<u8>>,
}

struct Rx(Vec<u8>);

impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

struct Tx<'a>(&'a mut Vec<Vec<u8>>);

impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0; len];
        let result = f(&mut frame);
        self.0.push(frame);
        result
    }
}

impl Device for Link<'_> {
    type RxToken<'a>
        = Rx
    where
        Self: 'a;
    type TxToken<'a>
        = Tx<'a>
    where
        Self: 'a;

    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        Some((Rx(self.rx.pop()?), Tx(&mut self.tx)))
    }

    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.tx))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = MAX_FRAME;
        caps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddrV4;

    #[test]
    fn recognizes_class_c_discovery_without_matching_unicast() {
        let lan = Lan::new(Mac([2, 0, 0, 16, 32, 1]), 0);
        assert!(lan.broadcast_destination(Ipv4Addr::new(10, 16, 32, 255)));
        assert!(lan.broadcast_destination(Ipv4Addr::BROADCAST));
        assert!(!lan.broadcast_destination(Ipv4Addr::new(10, 16, 32, 2)));
        assert!(!lan.broadcast_destination(Ipv4Addr::new(10, 16, 33, 255)));
    }

    #[test]
    fn broadcast_discovery_and_unicast_reply_on_the_virtual_link() {
        let mut a = Lan::new(Mac([2, 0, 0, 0, 0, 1]), 0);
        let mut b = Lan::new(Mac([2, 0, 0, 0, 0, 2]), 0);
        let qa = PortQueue::default();
        let qb = PortQueue::default();
        let sa = a.open_udp();
        let sb = b.open_udp();
        a.udp(sa).bind(4700).unwrap();
        b.udp(sb).bind(4700).unwrap();
        a.udp(sa)
            .send_slice(b"discover", SocketAddrV4::new(Ipv4Addr::BROADCAST, 4700))
            .unwrap();
        for frame in a.poll(0, &qa) {
            qb.push(frame);
        }
        b.poll(1_000, &qb);
        let (discovery, from) = b.udp(sb).recv().unwrap();
        assert_eq!(discovery, b"discover");
        assert_eq!(from.endpoint.addr, a.address().into());
        b.udp(sb).send_slice(b"reply", from.endpoint).unwrap();
        for t in (2_000..20_000).step_by(1_000) {
            for frame in b.poll(t, &qb) {
                qa.push(frame);
            }
            for frame in a.poll(t, &qa) {
                qb.push(frame);
            }
        }
        let (reply, from) = a.udp(sa).recv().unwrap();
        assert_eq!(reply, b"reply");
        assert_eq!(from.endpoint.addr, b.address().into());
    }
}
