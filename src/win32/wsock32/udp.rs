//! Winsock's datagram sockets: the program's socket numbers, their
//! addresses, options and queued datagrams, and the window messages
//! WSAAsyncSelect asks for. They are part of the machine and saved with
//! it. Datagrams to the machine's own addresses (127.0.0.0/8 and its
//! LAN address) go from socket to socket here. Others go to the LAN
//! room through the emulator's switch (src/net/winsock.rs), which
//! opens no host socket.
//!
//! What each call does, its errors and their order follow Windows 98
//! SE's Winsock as `fixtures/probe-winsock-udp/` found it; the section
//! of that probe is named where a choice rests on it.

use super::{SOCKET_ERROR, WSAEFAULT, WSAEINVAL, WSAENOBUFS, WSAENOTSOCK, set_error};
use crate::cpu::Cpu;
use crate::win32::user32::message::{Msg, now_ms, queue_window_notification};
use std::collections::{BTreeMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddrV4};

const WSAEACCES: u32 = 10013;
const WSAEWOULDBLOCK: u32 = 10035;
const WSAEMSGSIZE: u32 = 10040;
const WSAENOPROTOOPT: u32 = 10042;
const WSAEOPNOTSUPP: u32 = 10045;
const WSAEAFNOSUPPORT: u32 = 10047;
const WSAEADDRINUSE: u32 = 10048;
const WSAEADDRNOTAVAIL: u32 = 10049;
const WSAENETUNREACH: u32 = 10051;
const WSAEISCONN: u32 = 10056;
const WSAENOTCONN: u32 = 10057;
const WSAESHUTDOWN: u32 = 10058;
const WSAETIMEDOUT: u32 = 10060;
const WSANOTINITIALISED: u32 = 10093;

const FD_READ: u32 = 1;
const FD_WRITE: u32 = 2;
/// The events WSAEventSelect takes: FD_READ to FD_ADDRESS_LIST_CHANGE.
/// A bit above them gives WSAEINVAL (probe-winsock-eventselect, 1).
const FD_ALL_EVENTS: u32 = 0x3ff;
/// The last error a call on a handle that isn't an event leaves.
const ERROR_INVALID_HANDLE: u32 = 6;
/// The size of WSANETWORKEVENTS: lNetworkEvents and ten error codes.
const NETWORK_EVENTS: usize = 44;
/// The W32 version from which a socket keeps its WSAEventSelect.
pub(crate) const EVENT_SELECT_SAVED: u16 = 208;
const SOCKADDR_LEN: usize = 16;
const MSG_PEEK: u32 = 2;
const MSG_DONTROUTE: u32 = 4;
const FIONBIO: u32 = 0x8004_667e;
const FIONREAD: u32 = 0x4004_667f;
const SOCK_STREAM: u32 = 1;
const SOCK_DGRAM: u32 = 2;

/// The levels of options.
const SOL_SOCKET: u32 = 0xffff;
const IPPROTO_IP: u32 = 0;
const IPPROTO_TCP: u32 = 6;
const SO_DEBUG: u32 = 0x0001;
const SO_REUSEADDR: u32 = 0x0004;
const SO_KEEPALIVE: u32 = 0x0008;
const SO_DONTROUTE: u32 = 0x0010;
const SO_BROADCAST: u32 = 0x0020;
const SO_SNDBUF: u32 = 0x1001;
const SO_RCVBUF: u32 = 0x1002;
const SO_SNDTIMEO: u32 = 0x1005;
const SO_RCVTIMEO: u32 = 0x1006;
const SO_ERROR: u32 = 0x1007;
const SO_TYPE: u32 = 0x1008;
const SO_MAX_MSG_SIZE: u32 = 0x2003;
const SO_PROTOCOL_INFOA: u32 = 0x2004;
/// The size of WSAPROTOCOL_INFOA.
const PROTOCOL_INFO: usize = 372;
/// IPPROTO_IP's options as WSOCK32's winsock.h numbers them. WS2_32's
/// ws2tcpip.h gives them other numbers, which `ws2_option` maps.
const IP_MULTICAST_TTL: u32 = 3;
const IP_MULTICAST_LOOP: u32 = 4;
const IP_TTL: u32 = 7;

/// Emulator resource policy across all processes and socket types.
/// Windows 98 reports 32767 in WSAStartup's iMaxSockets.
const MAX_SOCKETS: usize = 1024;
/// SO_RCVBUF and SO_SNDBUF: 8192 until set. SO_RCVBUF takes at most
/// 0xFF00 (7); SO_SNDBUF keeps any value (18d).
const BUFFER: u32 = 8192;
const MAX_BUFFER: u32 = 0xFF00;
/// The largest datagram sendto takes (10): what WS2_32's
/// SO_MAX_MSG_SIZE says. Larger ones give WSAEINVAL.
pub(super) const MAX_DATAGRAM: usize = 65_527;
/// The largest datagram to the machine's own unicast address that
/// arrives, whatever SO_RCVBUF is (18a); larger ones are sent and lost.
/// Broadcasts of any size arrive (10).
const MAX_LOCAL_UNICAST: usize = 12_280;
/// The largest UDP payload an IPv4 packet carries: what goes to the
/// room. sendto takes larger ones (up to MAX_DATAGRAM), which reach
/// only the sockets of this machine.
#[cfg(not(target_arch = "wasm32"))]
const MAX_WIRE: usize = 65_507;
/// SO_SNDTIMEO and SO_RCVTIMEO until set: no time limit (7). 0 means
/// none too (18d).
const NO_TIMEOUT: u32 = u32::MAX;
/// The ports bind gives for port 0: Windows' from 1025 to 5000.
const EPHEMERAL: std::ops::RangeInclusive<u16> = 1025..=5000;
/// How often a thread blocked in recv or select looks again, by the
/// clock's microseconds.
const BLOCK_POLL: u64 = 1_000;

/// A socket's window notification request. `armed` is the set of
/// events that may post once before the program reenables them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Select {
    pub(crate) window: u32,
    pub(crate) message: u32,
    pub(crate) mask: u32,
    pub(crate) armed: u32,
}

/// A socket's network events (probe-winsock-eventselect): the event
/// object WSAEventSelect gave, held while it is selected, and the
/// events WSAEventSelect or WSAAsyncSelect gave since the last
/// WSAEnumNetworkEvents. `arrived` says that a datagram came since
/// `signal_events` last looked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EventSelect {
    event: Option<u32>,
    record: u32,
    arrived: bool,
    /// A datagram came while FD_READ wasn't selected, and no FD_READ
    /// was given for it since.
    unnoticed: bool,
}

/// The record of a socket loaded from a state saved before
/// `EVENT_SELECT_SAVED`, until `settle` works it out.
const RECORD_UNKNOWN: u32 = u32::MAX;

/// What a socket of a state saved before `EVENT_SELECT_SAVED` loads
/// as: its record unknown. `open` makes a new socket's empty.
impl Default for EventSelect {
    fn default() -> Self {
        Self {
            event: None,
            record: RECORD_UNKNOWN,
            arrived: false,
            unnoticed: false,
        }
    }
}

/// The record of a socket from an older state: what its WSAAsyncSelect
/// posted and no recv has reenabled since, so that the next datagram
/// posts no second FD_READ (probe-winsock-udp, 16).
fn settle(socket: &mut Socket) {
    if socket.events.record == RECORD_UNKNOWN {
        let select = &mut socket.select;
        socket.events.record = select.mask & !select.armed & (FD_READ | FD_WRITE);
        // An older state armed the events at the first WSAAsyncSelect
        // that asked for them, so those it didn't ask for are still to
        // be given (2a, 4a).
        select.armed |= !select.mask & (FD_READ | FD_WRITE);
    }
}

/// A datagram queued on a socket: where it came from and its bytes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Queued {
    from: u32,
    port: u16,
    data: Vec<u8>,
}

/// A datagram socket. Addresses are IPv4 addresses as numbers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Socket {
    owner: u32,
    /// Its address and port once bound, and when it was bound, among
    /// the sockets that share a port: the last one takes the unicasts.
    local: Option<(u32, u16)>,
    bound_at: u32,
    /// The address connect gave it: send's destination, and the only
    /// source it takes datagrams from.
    peer: Option<(u32, u16)>,
    broadcast: bool,
    nonblocking: bool,
    reuse: bool,
    debug: bool,
    dont_route: bool,
    no_send: bool,
    no_receive: bool,
    receive_buffer: u32,
    send_buffer: u32,
    receive_timeout: u32,
    send_timeout: u32,
    /// SO_ERROR, which setsockopt sets.
    error: u32,
    ttl: u32,
    multicast_ttl: u32,
    select: Select,
    queue: VecDeque<Queued>,
    queued: usize,
    events: crate::savestate::Since<EVENT_SELECT_SAVED, EventSelect>,
}

/// An unconnected stream can register interest in future changes, but
/// has no writable peer. Keep it out of datagram delivery and polling.
#[derive(Clone, Debug, Default)]
struct Stream {
    owner: u32,
    select: Select,
    nonblocking: bool,
    keepalive: crate::savestate::Since<214, bool>,
}

crate::state_fields!(Stream {
    owner,
    select,
    nonblocking,
    keepalive,
});

/// All processes' sockets, and the threads blocked in recv or select
/// with the time they give up.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sockets {
    list: BTreeMap<u32, Socket>,
    streams: crate::savestate::Since<213, BTreeMap<u32, Stream>>,
    waits: Vec<(u32, u64)>,
    next_port: u16,
    binds: u32,
    /// The machine's last LAN address, 0 before it had one.
    address: u32,
    /// The calls that wait for the machine's addresses to change.
    changes: crate::savestate::Since<{ crate::win32::IO_WAITS_SAVED }, Vec<ioctl::Change>>,
}

crate::state_fields!(Select {
    window,
    message,
    mask,
    armed
});
crate::state_fields!(EventSelect {
    event,
    record,
    arrived,
    unnoticed
});
crate::state_fields!(Queued { from, port, data });
crate::state_fields!(Socket {
    owner,
    local,
    bound_at,
    peer,
    broadcast,
    nonblocking,
    reuse,
    debug,
    dont_route,
    no_send,
    no_receive,
    receive_buffer,
    send_buffer,
    receive_timeout,
    send_timeout,
    error,
    ttl,
    multicast_ttl,
    select,
    queue,
    queued,
    events,
});
crate::state_fields!(Sockets {
    list,
    waits,
    next_port,
    binds,
    address,
    streams,
    changes,
});

/// Which sockets a datagram to the machine reaches.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    /// One socket: the last bound to the port at that address or at
    /// 0.0.0.0.
    Unicast,
    /// Every socket on the port bound to 0.0.0.0 or to the LAN
    /// address (11).
    Broadcast,
    /// 127.255.255.255: every socket on the port bound to 0.0.0.0 or
    /// to a loopback address.
    LoopbackBroadcast,
}

impl Sockets {
    pub(super) fn contains(&self, id: u32) -> bool {
        self.list.contains_key(&id) || self.streams.contains_key(&id)
    }

    /// Whether binding to `address`:`port` clashes with a socket bound
    /// there: one at the same address, unless the new one has
    /// SO_REUSEADDR (6). 0.0.0.0 and a given address don't clash.
    fn port_in_use(&self, port: u16, address: u32, reuse: bool) -> bool {
        !reuse && self.list.values().any(|s| s.local == Some((address, port)))
    }

    fn free_port(&mut self, address: u32) -> Option<u16> {
        if !EPHEMERAL.contains(&self.next_port) {
            self.next_port = *EPHEMERAL.start();
        }
        for _ in EPHEMERAL {
            let port = self.next_port;
            self.next_port = if port == *EPHEMERAL.end() {
                *EPHEMERAL.start()
            } else {
                port + 1
            };
            let taken = self.list.values().any(|s| {
                s.local
                    .is_some_and(|(a, p)| p == port && (a == address || a == 0))
            });
            if !taken {
                return Some(port);
            }
        }
        None
    }

    /// Queue `data` from `from` on the sockets that take a datagram to
    /// `to`. A socket keeps a datagram while it has at most SO_RCVBUF
    /// bytes queued, and drops it once it has more (10).
    fn deliver(&mut self, from: SocketAddrV4, to: SocketAddrV4, kind: To, own: u32, data: &[u8]) {
        let (from_ip, to_ip) = (u32::from(*from.ip()), u32::from(*to.ip()));
        let takes = |s: &Socket| {
            let Some((a, p)) = s.local else { return false };
            p == to.port()
                && match kind {
                    To::Unicast => a == 0 || a == to_ip,
                    To::Broadcast => a == 0 || a == own,
                    To::LoopbackBroadcast => a == 0 || Ipv4Addr::from(a).is_loopback(),
                }
                && s.peer.is_none_or(|peer| peer == (from_ip, from.port()))
        };
        let mut chosen = Vec::new();
        if kind == To::Unicast {
            let last = self
                .list
                .iter()
                .filter(|(_, s)| takes(s))
                .max_by_key(|(_, s)| (s.local.is_some_and(|(a, _)| a != 0), s.bound_at));
            chosen.extend(last.map(|(&id, _)| id));
        } else {
            chosen.extend(
                self.list
                    .iter()
                    .filter(|(_, s)| takes(s))
                    .map(|(&id, _)| id),
            );
        }
        for id in chosen {
            let socket = self.list.get_mut(&id).unwrap();
            if socket.queued > socket.receive_buffer as usize {
                continue;
            }
            socket.queued += data.len();
            socket.events.arrived = true;
            socket.queue.push_back(Queued {
                from: from_ip,
                port: from.port(),
                data: data.to_vec(),
            });
        }
    }
}

fn fail(cpu: &mut Cpu, error: u32) -> Option<u32> {
    set_error(cpu, error);
    Some(SOCKET_ERROR)
}

fn sockets(cpu: &mut Cpu) -> &mut Sockets {
    &mut cpu.bus.win32.winsock_sockets.0
}

/// The thread `tid` ended: the WSAIoctls that it has under way end.
pub(in crate::win32) fn thread_ended(cpu: &mut Cpu, tid: u32) {
    ioctl::cancel(cpu, false, |c| c.thread == tid);
}

fn started(cpu: &mut Cpu) -> bool {
    crate::win32::process(cpu).winsock_startups.0 != 0
}

/// The socket `id` if the running process has it.
fn owned(cpu: &mut Cpu, id: u32) -> Option<&mut Socket> {
    let owner = crate::win32::process(cpu).id;
    let socket = sockets(cpu)
        .list
        .get_mut(&id)
        .filter(|s| s.owner == owner)?;
    settle(socket);
    Some(socket)
}

/// The socket `id` of the running process, or the error: Winsock not
/// started, or a socket it doesn't have (17).
macro_rules! socket {
    ($cpu:expr, $id:expr) => {{
        if !started($cpu) {
            return fail($cpu, WSANOTINITIALISED);
        }
        match owned($cpu, $id) {
            Some(socket) => socket,
            None => return fail($cpu, WSAENOTSOCK),
        }
    }};
}

// Below the macro, which it uses.
mod ioctl;
pub(in crate::win32) use ioctl::{wsa_get_overlapped_result, wsa_ioctl};

/// The machine's endpoint in the LAN room, while it is in one. A change
/// of room drops the endpoint (`Net::select_room`), and the next call
/// that needs it makes it again, so the sockets that stay open reach
/// the new room.
#[cfg(not(target_arch = "wasm32"))]
fn lan(cpu: &mut Cpu) -> Option<&mut crate::net::winsock::Lan> {
    let net = &mut cpu.bus.net;
    if !net.winsock_available() {
        return None;
    }
    net.winsock_lan().ok()
}

/// The machine's LAN address: the endpoint's in the room, and the last
/// one it had while it is out of the room, as a machine keeps its
/// address when its network cable is pulled out. None before the
/// machine was ever in a room.
fn lan_address(cpu: &mut Cpu) -> Option<Ipv4Addr> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(address) = lan(cpu).map(|lan| lan.address()) {
        sockets(cpu).address = u32::from(address);
        return Some(address);
    }
    let last = sockets(cpu).address;
    (last != 0).then(|| Ipv4Addr::from(last))
}

/// Whether `address` is a broadcast for the machine: see
/// `net::winsock::Lan::is_broadcast`.
fn is_broadcast(cpu: &mut Cpu, address: Ipv4Addr) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(own) = lan_address(cpu) {
        return crate::net::winsock::is_broadcast(own, address);
    }
    let _ = cpu;
    address.is_broadcast()
}

/// Whether `address` is in the machine's LAN network.
fn in_network(cpu: &mut Cpu, address: Ipv4Addr) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(own) = lan_address(cpu) {
        return crate::net::winsock::reaches(own, address);
    }
    let _ = (cpu, address);
    false
}

// probe-winsock-stream: explicit TCP and the default protocol produce
// distinct handles that fit below 0xffff. Space Empires IV Gold stores
// them in words. The shared socket limit guarantees a free number.
pub(super) fn open_stream(cpu: &mut Cpu) -> Option<u32> {
    if full(cpu) {
        return fail(cpu, WSAENOBUFS);
    }
    let owner = crate::win32::process(cpu).id;
    let id = loop {
        let id = super::next_token(cpu) & 0xffff;
        if id != 0 && id != 0xffff && !sockets(cpu).contains(id) {
            break id;
        }
    };
    sockets(cpu).streams.insert(
        id,
        Stream {
            owner,
            ..Stream::default()
        },
    );
    Some(id)
}

fn full(cpu: &mut Cpu) -> bool {
    let table = sockets(cpu);
    table.list.len() + table.streams.len() >= MAX_SOCKETS
}

fn stream(cpu: &mut Cpu, id: u32) -> Option<&mut Stream> {
    let owner = crate::win32::process(cpu).id;
    sockets(cpu).streams.get_mut(&id).filter(|s| s.owner == owner)
}

/// socket(AF_INET, SOCK_DGRAM, 0 or IPPROTO_UDP), in a LAN room or out
/// of one. Windows 98 SE with TCP/IP makes the socket whether the
/// network cable is in or not (19), and with no network card at all
/// (`results-win98se-86box-no-card.txt`). A machine out of the room
/// that was in one keeps its LAN address, as with the cable pulled. One
/// that was never in a room is the machine with no card: its sockets
/// reach each other through 127.0.0.0/8 and nothing else.
pub(in crate::win32) fn open(cpu: &mut Cpu) -> Option<u32> {
    if full(cpu) {
        return fail(cpu, WSAENOBUFS);
    }
    let owner = crate::win32::process(cpu).id;
    let id = super::next_token(cpu);
    sockets(cpu).list.insert(
        id,
        Socket {
            owner,
            receive_buffer: BUFFER,
            send_buffer: BUFFER,
            receive_timeout: NO_TIMEOUT,
            send_timeout: NO_TIMEOUT,
            ttl: 32,
            multicast_ttl: 1,
            // A new socket's first WSAEventSelect gives FD_WRITE, and
            // FD_READ if a datagram is there (probe-winsock-eventselect,
            // 2 and 7).
            select: Select {
                armed: FD_READ | FD_WRITE,
                ..Select::default()
            },
            events: crate::savestate::Since(EventSelect {
                record: 0,
                ..EventSelect::default()
            }),
            ..Socket::default()
        },
    );
    Some(id)
}

/// closesocket: the socket goes, and lets go of its event, which it
/// doesn't set (probe-winsock-eventselect, 5d).
pub(in crate::win32) fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if stream(cpu, args[0]).is_some() {
        sockets(cpu).streams.remove(&args[0]);
        ioctl::cancel(cpu, true, |c| c.socket == args[0]);
        return Some(0);
    }
    socket!(cpu, args[0]);
    if let Some(socket) = sockets(cpu).list.remove(&args[0]) {
        release_event(cpu, socket.events.event);
    }
    ioctl::cancel(cpu, true, |c| c.socket == args[0]);
    Some(0)
}

/// The process's last WSACleanup, or its end: its sockets close.
pub(in crate::win32) fn process_ended(cpu: &mut Cpu, owner: u32) {
    let mut events = Vec::new();
    let table = sockets(cpu);
    let streams = table.streams.iter().filter(|(_, s)| s.owner == owner);
    let datagrams = table.list.iter().filter(|(_, s)| s.owner == owner);
    let gone: Vec<u32> = streams
        .map(|(&id, _)| id)
        .chain(datagrams.map(|(&id, _)| id))
        .collect();
    ioctl::cancel(cpu, false, |c| gone.contains(&c.socket));
    sockets(cpu).streams.retain(|_, s| s.owner != owner);
    sockets(cpu).list.retain(|_, s| {
        if s.owner == owner {
            events.push(s.events.event);
        }
        s.owner != owner
    });
    for event in events {
        release_event(cpu, event);
    }
}

fn release_event(cpu: &mut Cpu, event: Option<u32>) {
    if let Some(event) = event {
        crate::win32::object::objects(cpu).release(event);
    }
}

fn range(at: u32, size: usize) -> bool {
    size == 0 || at != 0 && at.checked_add((size - 1) as u32).is_some()
}

/// The SOCKADDR_IN at `at`, `size` bytes long. Err(None) when reading it
/// faulted and the program gets the exception.
fn read_sockaddr(cpu: &mut Cpu, at: u32, size: u32) -> Result<SocketAddrV4, Option<u32>> {
    if (size as i32) < SOCKADDR_LEN as i32 || !range(at, SOCKADDR_LEN) {
        return Err(Some(WSAEFAULT));
    }
    let mut bytes = [0; SOCKADDR_LEN];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    if cpu.bus.guest_faulted() {
        return Err(None);
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != super::AF_INET {
        return Err(Some(WSAEAFNOSUPPORT));
    }
    Ok(SocketAddrV4::new(
        Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]),
        u16::from_be_bytes([bytes[2], bytes[3]]),
    ))
}

/// Write `address` as a SOCKADDR_IN at `at`, and its length at
/// `len_at`, which says how much room there is. None when the program
/// gets an exception.
fn write_sockaddr(cpu: &mut Cpu, at: u32, len_at: u32, address: SocketAddrV4) -> Option<u32> {
    if !range(len_at, 4) || !range(at, SOCKADDR_LEN) {
        return fail(cpu, WSAEFAULT);
    }
    let room = cpu.bus.guest_read_32(len_at) as i32;
    if cpu.bus.guest_faulted() {
        return None;
    }
    if room < SOCKADDR_LEN as i32 {
        return fail(cpu, WSAEFAULT);
    }
    if !cpu.bus.guest_probe(len_at, 4, true) || !cpu.bus.guest_probe(at, SOCKADDR_LEN, true) {
        return None;
    }
    let mut bytes = [0; SOCKADDR_LEN];
    bytes[..2].copy_from_slice(&super::AF_INET.to_le_bytes());
    bytes[2..4].copy_from_slice(&address.port().to_be_bytes());
    bytes[4..8].copy_from_slice(&address.ip().octets());
    cpu.bus.guest_write_bytes(at, &bytes);
    cpu.bus.guest_write_32(len_at, SOCKADDR_LEN as u32);
    Some(0)
}

/// Bind socket `id` to `address`:`port`, a free port for port 0. Any
/// loopback address and the LAN address can be bound (6). Any other
/// address isn't the machine's, and gives WSAEADDRNOTAVAIL, as the
/// Windows Sockets reference says under bind's return values. A machine
/// that was never in a room has no LAN address, so it binds 0.0.0.0 and
/// 127.0.0.0/8, as Windows 98 SE with no network card does (6 of
/// `results-win98se-86box-no-card.txt`; that run's "dead(.77)" and
/// "subnet-bcast" binds were of 0.0.0.0, as the probe works them out
/// from an own address it didn't have).
fn bind_to(cpu: &mut Cpu, id: u32, address: Ipv4Addr, port: u16) -> Result<(), u32> {
    let own = lan_address(cpu);
    if !address.is_unspecified() && !address.is_loopback() && Some(address) != own {
        return Err(WSAEADDRNOTAVAIL);
    }
    let address = u32::from(address);
    let sockets = sockets(cpu);
    let reuse = sockets.list[&id].reuse;
    let port = match port {
        0 => sockets.free_port(address).ok_or(WSAENOBUFS)?,
        port if sockets.port_in_use(port, address, reuse) => return Err(WSAEADDRINUSE),
        port => port,
    };
    sockets.binds = sockets.binds.wrapping_add(1);
    let bound_at = sockets.binds;
    let socket = sockets.list.get_mut(&id).unwrap();
    socket.local = Some((address, port));
    socket.bound_at = bound_at;
    Ok(())
}

pub(in crate::win32) fn bind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if socket!(cpu, args[0]).local.is_some() {
        return fail(cpu, WSAEINVAL);
    }
    let endpoint = match read_sockaddr(cpu, args[1], args[2]) {
        Ok(a) => a,
        Err(e) => return e.and_then(|e| fail(cpu, e)),
    };
    match bind_to(cpu, args[0], *endpoint.ip(), endpoint.port()) {
        Ok(()) => Some(0),
        Err(e) => fail(cpu, e),
    }
}

/// connect on a datagram socket: the address send uses and the only one
/// it takes datagrams from, whatever it is (13). 0.0.0.0:0 forgets it.
pub(in crate::win32) fn connect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bound = socket!(cpu, args[0]).local.is_some();
    let peer = match read_sockaddr(cpu, args[1], args[2]) {
        Ok(a) => a,
        Err(e) => return e.and_then(|e| fail(cpu, e)),
    };
    if !bound && let Err(e) = bind_to(cpu, args[0], Ipv4Addr::UNSPECIFIED, 0) {
        return fail(cpu, e);
    }
    owned(cpu, args[0])?.peer = (peer != SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
        .then(|| (u32::from(*peer.ip()), peer.port()));
    Some(0)
}

pub(in crate::win32) fn getsockname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((address, port)) = socket!(cpu, args[0]).local else {
        return fail(cpu, WSAEINVAL);
    };
    write_sockaddr(
        cpu,
        args[1],
        args[2],
        SocketAddrV4::new(address.into(), port),
    )
}

pub(in crate::win32) fn getpeername(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((address, port)) = socket!(cpu, args[0]).peer else {
        return fail(cpu, WSAENOTCONN);
    };
    write_sockaddr(
        cpu,
        args[1],
        args[2],
        SocketAddrV4::new(address.into(), port),
    )
}

/// sendto: a NULL address sends to a connected socket's peer, and any
/// other address on a connected socket is WSAEISCONN (9, 13).
pub(in crate::win32) fn sendto(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, data, size, flags, to, to_len] = args else {
        unreachable!()
    };
    let peer = socket!(cpu, id).peer;
    if to == 0 {
        let Some((address, port)) = peer else {
            return fail(cpu, WSAENOTCONN);
        };
        let to = SocketAddrV4::new(address.into(), port);
        return send_datagram(cpu, id, data, size, flags, to, true);
    }
    let to = match read_sockaddr(cpu, to, to_len) {
        Ok(a) => a,
        Err(e) => return e.and_then(|e| fail(cpu, e)),
    };
    if peer.is_some() {
        return fail(cpu, WSAEISCONN);
    }
    send_datagram(cpu, id, data, size, flags, to, false)
}

pub(in crate::win32) fn send(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, data, size, flags] = args else {
        unreachable!()
    };
    let Some((address, port)) = socket!(cpu, id).peer else {
        return fail(cpu, WSAENOTCONN);
    };
    let to = SocketAddrV4::new(address.into(), port);
    send_datagram(cpu, id, data, size, flags, to, true)
}

/// Send `size` bytes at `data` from socket `id` to `to`. A connected
/// socket sends to its peer, a broadcast too, without SO_BROADCAST (13).
fn send_datagram(
    cpu: &mut Cpu,
    id: u32,
    data: u32,
    size: u32,
    flags: u32,
    to: SocketAddrV4,
    connected: bool,
) -> Option<u32> {
    let socket = owned(cpu, id)?;
    let (no_send, allow_broadcast) = (socket.no_send, socket.broadcast);
    if no_send {
        return fail(cpu, WSAESHUTDOWN);
    }
    if flags & !MSG_DONTROUTE != 0 {
        return fail(cpu, WSAEOPNOTSUPP);
    }
    if size as usize > MAX_DATAGRAM {
        return fail(cpu, WSAEINVAL);
    }
    if !range(data, size as usize) {
        return fail(cpu, WSAEFAULT);
    }
    let address = *to.ip();
    // Only the limited broadcast needs SO_BROADCAST; a subnet's goes
    // without it (11).
    if address.is_broadcast() && !allow_broadcast && !connected {
        return fail(cpu, WSAEACCES);
    }
    let own = lan_address(cpu);
    // A machine that was never in a room sends with no error, and only
    // what goes to 127.0.0.0/8 arrives, as on Windows 98 SE with no
    // network card: what goes to 0.0.0.0 and to 255.255.255.255 is sent
    // and lost (9 to 13 of `results-win98se-86box-no-card.txt`). That
    // run sent to no other address, so a unicast to another host goes
    // the same way until a probe shows otherwise (#3927).
    let nowhere = own.is_none() && !address.is_loopback();
    let to_room = is_broadcast(cpu, address) || in_network(cpu, address);
    if !nowhere
        && !address.is_loopback()
        && !address.is_unspecified()
        && !to_room
        && Some(address) != own
    {
        return fail(cpu, WSAENETUNREACH);
    }
    let mut bytes = vec![0; size as usize];
    cpu.bus.guest_read_bytes(data, &mut bytes);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if owned(cpu, id)?.local.is_none()
        && let Err(e) = bind_to(cpu, id, Ipv4Addr::UNSPECIFIED, 0)
    {
        return fail(cpu, e);
    }
    let (bound, source_port) = owned(cpu, id)?.local?;
    let bound = Ipv4Addr::from(bound);
    let own_bits = own.map_or(0, u32::from);
    // The source the receiver sees: the address the sender is bound
    // to, else the one the datagram went to on this machine, else the
    // LAN address (9, 11).
    let source = |to: Ipv4Addr| {
        let address = if !bound.is_unspecified() {
            bound
        } else if to == Ipv4Addr::new(127, 255, 255, 255) {
            Ipv4Addr::LOCALHOST
        } else if to.is_loopback() || Some(to) == own {
            to
        } else {
            own.unwrap_or(Ipv4Addr::UNSPECIFIED)
        };
        SocketAddrV4::new(address, source_port)
    };
    if nowhere || address.is_unspecified() || to.port() == 0 {
        // Sent, and arrives nowhere (9).
    } else if address == Ipv4Addr::new(127, 255, 255, 255) {
        let kind = To::LoopbackBroadcast;
        sockets(cpu).deliver(source(address), to, kind, own_bits, &bytes);
    } else if address.is_loopback() || Some(address) == own {
        if bytes.len() <= MAX_LOCAL_UNICAST {
            sockets(cpu).deliver(source(address), to, To::Unicast, own_bits, &bytes);
        }
    } else if bound.is_loopback() {
        // A socket bound to a loopback address reaches only this
        // machine's other addresses (9, 11).
    } else {
        if is_broadcast(cpu, address) {
            sockets(cpu).deliver(source(address), to, To::Broadcast, own_bits, &bytes);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if bytes.len() <= MAX_WIRE {
            let now = cpu.bus.clock.now_micros();
            cpu.bus.net.winsock_send(source_port, to, &bytes, now);
        }
    }
    // A thread of this machine may wait for what came.
    crate::win32::thread::wake(cpu);
    Some(size)
}

pub(in crate::win32) fn recv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    may_wait(cpu, |cpu| receive(cpu, args[0], args[1], args[2], args[3], 0, 0))
}

pub(in crate::win32) fn recvfrom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    may_wait(cpu, |cpu| receive(cpu, args[0], args[1], args[2], args[3], args[4], args[5]))
}

fn current_tid(cpu: &mut Cpu) -> u32 {
    crate::win32::process(cpu)
        .current_thread()
        .map_or(0, |thread| thread.id)
}

/// Run `call`, recv's or select's, for the running thread. Unless the
/// call left the thread asleep until something arrives, the thread's
/// wait ends with it. A call can end in an error while the thread
/// waits, as when another thread closes the socket (probe-winsock-udp,
/// 18d), and its deadline would otherwise be the next call's.
fn may_wait(cpu: &mut Cpu, call: impl FnOnce(&mut Cpu) -> Option<u32>) -> Option<u32> {
    let tid = current_tid(cpu);
    let result = call(cpu);
    let asleep = cpu
        .bus
        .win32
        .processes
        .iter()
        .flat_map(|p| &p.threads)
        .any(|t| t.id == tid && t.wait.is_some());
    if !asleep {
        sockets(cpu).waits.retain(|w| w.0 != tid);
    }
    result
}

/// The running thread waits for something to arrive until `deadline`
/// (None: for ever), and then calls the function again: false. True
/// when the deadline has passed.
fn block(cpu: &mut Cpu, deadline: Option<u64>) -> bool {
    let tid = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let processes = &cpu.bus.win32.processes;
    let alive = |id: u32| {
        processes
            .iter()
            .flat_map(|p| &p.threads)
            .any(|t| t.id == id && t.exit_code.is_none())
    };
    let sockets = &mut cpu.bus.win32.winsock_sockets.0;
    sockets.waits.retain(|&(t, _)| alive(t));
    let until = match sockets.waits.iter().find(|w| w.0 == tid) {
        Some(&(_, until)) => until,
        None => {
            let until = deadline.unwrap_or(u64::MAX);
            sockets.waits.push((tid, until));
            until
        }
    };
    if now >= until {
        sockets.waits.retain(|w| w.0 != tid);
        return true;
    }
    crate::win32::kernel32::retry_at(cpu, Some(until.min(now + BLOCK_POLL)));
    false
}

/// recv and recvfrom. MSG_PEEK is the only flag a datagram socket
/// takes (9). A datagram longer than the buffer fills it, gives
/// WSAEMSGSIZE and is lost, unless peeked at.
fn receive(
    cpu: &mut Cpu,
    id: u32,
    data: u32,
    size: u32,
    flags: u32,
    from: u32,
    from_len: u32,
) -> Option<u32> {
    poll(cpu);
    let socket = socket!(cpu, id);
    socket.select.armed |= FD_READ;
    let (bound, no_receive, nonblocking, timeout) = (
        socket.local.is_some(),
        socket.no_receive,
        socket.nonblocking,
        socket.receive_timeout,
    );
    if flags & !MSG_PEEK != 0 {
        return fail(cpu, WSAEOPNOTSUPP);
    }
    if !bound {
        return fail(cpu, WSAEINVAL);
    }
    if no_receive {
        return fail(cpu, WSAESHUTDOWN);
    }
    if (size as i32) < 0 {
        return fail(cpu, WSAEINVAL);
    }
    let front = owned(cpu, id)?.queue.front().cloned();
    let Some(datagram) = front else {
        if nonblocking {
            return fail(cpu, WSAEWOULDBLOCK);
        }
        let now = cpu.bus.clock.now_micros();
        let deadline =
            (timeout != NO_TIMEOUT && timeout != 0).then(|| now + u64::from(timeout) * 1000);
        if block(cpu, deadline) {
            return fail(cpu, WSAETIMEDOUT);
        }
        return None;
    };
    let len = datagram.data.len().min(size as usize);
    let truncated = len < datagram.data.len();
    if !range(data, len) || from != 0 && (!range(from, SOCKADDR_LEN) || !range(from_len, 4)) {
        return fail(cpu, WSAEFAULT);
    }
    if len != 0 && !cpu.bus.guest_probe(data, len, true) {
        return None;
    }
    if from != 0 {
        let source = SocketAddrV4::new(datagram.from.into(), datagram.port);
        if write_sockaddr(cpu, from, from_len, source)? == SOCKET_ERROR {
            return Some(SOCKET_ERROR);
        }
    }
    cpu.bus.guest_write_bytes(data, &datagram.data[..len]);
    if flags & MSG_PEEK == 0 {
        let socket = owned(cpu, id)?;
        socket.queue.pop_front();
        socket.queued -= datagram.data.len();
        // A recv that empties the queue takes FD_READ out of the record
        // (probe-winsock-eventselect, 10c).
        if socket.queue.is_empty() {
            socket.events.record &= !FD_READ;
        }
    }
    // A datagram left gives FD_READ again (probe-winsock-eventselect,
    // 3d).
    signal_events(cpu);
    if truncated {
        fail(cpu, WSAEMSGSIZE)
    } else {
        Some(len as u32)
    }
}

/// shutdown(s, how): SD_RECEIVE (0), SD_SEND (1) or SD_BOTH (2). After
/// SD_RECEIVE datagrams still queue, but recv fails (14).
pub(in crate::win32) fn shutdown(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let socket = socket!(cpu, args[0]);
    let how = args[1];
    if how > 2 {
        return fail(cpu, WSAEINVAL);
    }
    socket.no_receive |= how != 1;
    socket.no_send |= how != 0;
    Some(0)
}

/// An option of a datagram socket, as Windows 98 has it (7). Flags read
/// back as Windows keeps them: SO_DEBUG as 2, SO_REUSEADDR as 0x20,
/// SO_DONTROUTE as 4.
#[derive(Clone, Copy)]
enum Opt {
    Debug,
    Reuse,
    DontRoute,
    Broadcast,
    SendBuffer,
    ReceiveBuffer,
    SendTimeout,
    ReceiveTimeout,
    Error,
    Type,
    MaxMessage,
    Ttl,
    MulticastTtl,
    MulticastLoop,
}

/// The option `name` of `level`, or the error for one that isn't there:
/// WSAEINVAL for a level Windows doesn't know, else WSAENOPROTOOPT.
/// `ws2` maps WS2_32's numbers for IPPROTO_IP to WSOCK32's.
fn option(level: u32, name: u32, ws2: bool) -> Result<Opt, u32> {
    let name = match (level, ws2, name) {
        (IPPROTO_IP, true, 4) => IP_TTL,
        (IPPROTO_IP, true, 10) => IP_MULTICAST_TTL,
        (IPPROTO_IP, true, 11) => IP_MULTICAST_LOOP,
        (IPPROTO_IP, true, _) => 0,
        _ => name,
    };
    Ok(match (level, name) {
        (SOL_SOCKET, SO_DEBUG) => Opt::Debug,
        (SOL_SOCKET, SO_REUSEADDR) => Opt::Reuse,
        (SOL_SOCKET, SO_DONTROUTE) => Opt::DontRoute,
        (SOL_SOCKET, SO_BROADCAST) => Opt::Broadcast,
        (SOL_SOCKET, SO_SNDBUF) => Opt::SendBuffer,
        (SOL_SOCKET, SO_RCVBUF) => Opt::ReceiveBuffer,
        (SOL_SOCKET, SO_SNDTIMEO) => Opt::SendTimeout,
        (SOL_SOCKET, SO_RCVTIMEO) => Opt::ReceiveTimeout,
        (SOL_SOCKET, SO_ERROR) => Opt::Error,
        (SOL_SOCKET, SO_TYPE) => Opt::Type,
        (SOL_SOCKET, SO_MAX_MSG_SIZE) => Opt::MaxMessage,
        (IPPROTO_IP, IP_TTL) => Opt::Ttl,
        (IPPROTO_IP, IP_MULTICAST_TTL) => Opt::MulticastTtl,
        (IPPROTO_IP, IP_MULTICAST_LOOP) => Opt::MulticastLoop,
        (SOL_SOCKET | IPPROTO_IP | IPPROTO_TCP, _) => return Err(WSAENOPROTOOPT),
        _ => return Err(WSAEINVAL),
    })
}

pub(in crate::win32) fn setsockopt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_option(cpu, args, false)
}

pub(in crate::win32) fn ws2_setsockopt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_option(cpu, args, true)
}

pub(in crate::win32) fn getsockopt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_option(cpu, args, false)
}

pub(in crate::win32) fn ws2_getsockopt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_option(cpu, args, true)
}

fn set_option(cpu: &mut Cpu, args: &[u32], ws2: bool) -> Option<u32> {
    let &[id, level, name, at, size] = args else {
        unreachable!()
    };
    if stream(cpu, id).is_some() {
        if level == SOL_SOCKET && name == SO_KEEPALIVE {
            if (size as i32) < 4 || !range(at, 4) {
                return fail(cpu, WSAEFAULT);
            }
            let value = cpu.bus.guest_read_32(at);
            if cpu.bus.guest_faulted() {
                return None;
            }
            *stream(cpu, id)?.keepalive = value != 0;
            return Some(0);
        }
        // The unknown level used by Space Empires IV gives WSAEINVAL
        // (probe-winsock-stream), as it does for datagram sockets.
        return fail(cpu, option(level, name, ws2).err().unwrap_or(WSAENOPROTOOPT));
    }
    socket!(cpu, id);
    let opt = match option(level, name, ws2) {
        Ok(opt) => opt,
        Err(e) => return fail(cpu, e),
    };
    if matches!(opt, Opt::Type | Opt::MaxMessage | Opt::MulticastLoop) {
        return fail(cpu, WSAENOPROTOOPT);
    }
    if (size as i32) < 4 || !range(at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    let value = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let socket = owned(cpu, id)?;
    let on = value != 0;
    match opt {
        Opt::Debug => socket.debug = on,
        Opt::Reuse => socket.reuse = on,
        Opt::DontRoute => socket.dont_route = on,
        Opt::Broadcast => socket.broadcast = on,
        Opt::SendBuffer => socket.send_buffer = value,
        Opt::ReceiveBuffer => socket.receive_buffer = value.min(MAX_BUFFER),
        Opt::SendTimeout => socket.send_timeout = value,
        Opt::ReceiveTimeout => socket.receive_timeout = value,
        Opt::Error => socket.error = value,
        Opt::Ttl => socket.ttl = value,
        Opt::MulticastTtl => socket.multicast_ttl = value,
        Opt::Type | Opt::MaxMessage | Opt::MulticastLoop => unreachable!(),
    }
    Some(0)
}

/// The WSAPROTOCOL_INFOA of Windows 98 SE's UDP provider, as WS2_32's
/// getsockopt gives it (probe-winsock-udp, 7 and 18i). The catalog
/// entry's number is one here; Windows' is some nonzero number.
fn protocol_info() -> [u8; PROTOCOL_INFO] {
    let mut info = [0; PROTOCOL_INFO];
    let mut put = |at: usize, value: u32| info[at..at + 4].copy_from_slice(&value.to_le_bytes());
    put(0, 0x0002_0609); // dwServiceFlags1
    put(16, 8); // dwProviderFlags
    put(36, 1); // dwCatalogEntryId
    put(40, 1); // ProtocolChain.ChainLen
    put(72, 1); // iVersion
    put(76, u32::from(super::AF_INET));
    put(80, SOCKADDR_LEN as u32); // iMaxSockAddr
    put(84, SOCKADDR_LEN as u32); // iMinSockAddr
    put(88, SOCK_DGRAM);
    put(92, 17); // iProtocol: IPPROTO_UDP
    put(108, 1); // dwMessageSize
    // ProviderId {FF017DE0-CAE9-11CF-8A99-00AA0062C609}.
    info[20..36].copy_from_slice(&[
        0xe0, 0x7d, 0x01, 0xff, 0xe9, 0xca, 0xcf, 0x11, 0x8a, 0x99, 0x00, 0xaa, 0x00, 0x62, 0xc6,
        0x09,
    ]);
    let name = b"MS.w95.spi.udp";
    info[116..116 + name.len()].copy_from_slice(name);
    info
}

/// getsockopt(SO_PROTOCOL_INFOA) through WS2_32: the structure, or
/// WSAEFAULT and its size in `optlen` when the room is short (18i).
fn get_protocol_info(cpu: &mut Cpu, at: u32, len_at: u32) -> Option<u32> {
    if !range(len_at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    let room = cpu.bus.guest_read_32(len_at) as i32;
    if cpu.bus.guest_faulted() {
        return None;
    }
    if room < PROTOCOL_INFO as i32 || !range(at, PROTOCOL_INFO) {
        if !cpu.bus.guest_probe(len_at, 4, true) {
            return None;
        }
        cpu.bus.guest_write_32(len_at, PROTOCOL_INFO as u32);
        return fail(cpu, WSAEFAULT);
    }
    if !cpu.bus.guest_probe(at, PROTOCOL_INFO, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, &protocol_info());
    Some(0)
}

fn get_option(cpu: &mut Cpu, args: &[u32], ws2: bool) -> Option<u32> {
    let &[id, level, name, at, len_at] = args else {
        unreachable!()
    };
    if let Some(s) = stream(cpu, id) {
        // An idle handle has no pending error. Windows reports the
        // option bit itself when keepalive is enabled.
        let value = match (level, name) {
            (SOL_SOCKET, SO_TYPE) => SOCK_STREAM,
            (SOL_SOCKET, SO_ERROR) => 0,
            (SOL_SOCKET, SO_KEEPALIVE) => u32::from(*s.keepalive) * SO_KEEPALIVE,
            _ => return fail(cpu, WSAENOPROTOOPT),
        };
        return write_option(cpu, at, len_at, value);
    }
    let socket = socket!(cpu, id);
    if ws2 && level == SOL_SOCKET && name == SO_PROTOCOL_INFOA {
        return get_protocol_info(cpu, at, len_at);
    }
    let flag = |on: bool, value: u32| if on { value } else { 0 };
    let value = match option(level, name, ws2) {
        Ok(Opt::Debug) => flag(socket.debug, 2),
        Ok(Opt::Reuse) => flag(socket.reuse, 0x20),
        Ok(Opt::DontRoute) => flag(socket.dont_route, 4),
        Ok(Opt::Broadcast) => flag(socket.broadcast, 1),
        Ok(Opt::SendBuffer) => socket.send_buffer,
        Ok(Opt::ReceiveBuffer) => socket.receive_buffer,
        Ok(Opt::SendTimeout) => socket.send_timeout,
        Ok(Opt::ReceiveTimeout) => socket.receive_timeout,
        Ok(Opt::Error) => socket.error,
        Ok(Opt::Type) => SOCK_DGRAM,
        Ok(Opt::MaxMessage) => MAX_DATAGRAM as u32,
        Ok(Opt::Ttl) => socket.ttl,
        Ok(Opt::MulticastTtl) => socket.multicast_ttl,
        Ok(Opt::MulticastLoop) => 1,
        Err(e) => return fail(cpu, e),
    };
    write_option(cpu, at, len_at, value)
}

fn write_option(cpu: &mut Cpu, at: u32, len_at: u32, value: u32) -> Option<u32> {
    if !range(len_at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    let room = cpu.bus.guest_read_32(len_at) as i32;
    if cpu.bus.guest_faulted() {
        return None;
    }
    if room < 4 || !range(at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    if !cpu.bus.guest_probe(at, 4, true) || !cpu.bus.guest_probe(len_at, 4, true) {
        return None;
    }
    cpu.bus.guest_write_32(at, value);
    cpu.bus.guest_write_32(len_at, 4);
    Some(0)
}

/// ioctlsocket: FIONBIO, and FIONREAD, the size of the first datagram
/// queued, which one recv reads (8). Other commands, SIOCATMARK
/// included, give WSAEINVAL, on a stream too (probe-wsaioctl, 6g).
pub(in crate::win32) fn ioctl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, cmd, at] = args else { unreachable!() };
    poll(cpu);
    if stream(cpu, id).is_none() {
        socket!(cpu, id);
    }
    if cmd != FIONBIO && cmd != FIONREAD {
        return fail(cpu, WSAEINVAL);
    }
    if !range(at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    if cmd == FIONBIO {
        let value = cpu.bus.guest_read_32(at);
        if cpu.bus.guest_faulted() {
            return None;
        }
        if let Err(error) = ioctl::set_nonblocking(cpu, id, value != 0) {
            return fail(cpu, error);
        }
    } else {
        if !cpu.bus.guest_probe(at, 4, true) {
            return None;
        }
        let first = ioctl::first_queued(cpu, id);
        cpu.bus.guest_write_32(at, first);
    }
    Some(0)
}

/// WSAAsyncSelect(s, window, message, events). FD_WRITE posts once, at
/// once, and FD_READ once for the datagrams that come until a recv
/// (probe-winsock-udp, 16). It takes the place of a WSAEventSelect, and
/// gives what `reselect` says. A handle that isn't a window fails,
/// whatever the events, through WSOCK32 too
/// (probe-winsock-eventselect, 9i, 10g).
pub(in crate::win32) fn async_select(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, window, message, mask] = args else {
        unreachable!()
    };
    let is_stream = stream(cpu, id).is_some();
    if !is_stream {
        socket!(cpu, id);
    }
    if cpu.bus.win32.user.window(window).is_none() {
        return fail(cpu, WSAEINVAL);
    }
    if is_stream {
        // Unlike a datagram socket, an unconnected stream posts no
        // FD_WRITE here. FIONBIO 0 fails until the request is removed
        // (probe-winsock-stream).
        let s = stream(cpu, id)?;
        s.nonblocking = true;
        s.select = Select {
            window,
            message,
            mask,
            armed: 0,
        };
        return Some(0);
    }
    let socket = owned(cpu, id)?;
    socket.nonblocking = true;
    socket.select.window = window;
    socket.select.message = message;
    socket.select.mask = mask;
    let event = std::mem::take(&mut socket.events.event);
    release_event(cpu, event);
    reselect(cpu, id);
    crate::win32::thread::wake(cpu);
    Some(0)
}

/// WSAEventSelect(s, event, events), as Windows 98 SE's WS2_32 does it
/// (probe-winsock-eventselect). It takes the place of WSAAsyncSelect
/// and of an earlier WSAEventSelect, and makes the socket nonblocking:
/// FIONBIO 0 fails until events 0 is selected (1i, 1n), and the socket
/// stays nonblocking after it (9m). Neither it nor events 0 resets the
/// event (7a, 7b). It gives what `reselect` says. Events 0 takes any
/// handle, and leaves
/// ERROR_INVALID_HANDLE as the last error for one that isn't an event
/// (1h, 8e).
pub(in crate::win32) fn event_select(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, handle, mask] = args else {
        unreachable!()
    };
    socket!(cpu, id);
    let event = if mask == 0 {
        if crate::win32::object::event_of(cpu, handle).is_none() {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        None
    } else {
        if mask & !FD_ALL_EVENTS != 0 {
            return fail(cpu, WSAEINVAL);
        }
        let Some(event) = crate::win32::object::event_of(cpu, handle) else {
            return fail(cpu, WSAEINVAL);
        };
        crate::win32::object::objects(cpu).hold(event);
        Some(event)
    };
    let socket = owned(cpu, id)?;
    socket.nonblocking |= mask != 0;
    socket.select.window = 0;
    socket.select.message = 0;
    socket.select.mask = mask;
    let old = std::mem::replace(&mut socket.events.event, event);
    release_event(cpu, old);
    reselect(cpu, id);
    Some(0)
}

/// What a WSAEventSelect or WSAAsyncSelect gives, once it has set the
/// socket's new selection (probe-winsock-eventselect, 8 to 11). It
/// gives again at once the recorded events it asks for: the event is
/// set, or a message posted for each (8f, 9c, 9i, 10b, 10h, 11a, 11c,
/// 11f), but not once WSAEnumNetworkEvents cleared them (4e, 8b, 9b,
/// 9f, 10a, 10f, 11a, 11b). Recorded events it doesn't ask for stay in
/// the record, out of the enum's sight, for a later select that asks
/// for them (11f, 12a to 12d).
/// A datagram that came while FD_READ wasn't selected gets its FD_READ
/// once it is (7d, 8a, 9a, 10k). Then come the events not given yet
/// (`signal_events`).
fn reselect(cpu: &mut Cpu, id: u32) {
    let Some(socket) = owned(cpu, id) else {
        return;
    };
    let mask = socket.select.mask;
    if mask & FD_READ != 0 && std::mem::take(&mut socket.events.unnoticed) {
        socket.select.armed |= FD_READ;
    }
    let again = socket.events.record & mask;
    // What it gives again counts as given: no second message for it
    // from `signal_events` (12e).
    socket.select.armed &= !again;
    notify(cpu, id, again);
    signal_events(cpu);
}

/// Give a socket's events `bits`: set the event WSAEventSelect gave, or
/// post WSAAsyncSelect's message for each.
fn notify(cpu: &mut Cpu, id: u32, bits: u32) {
    let Some(socket) = sockets(cpu).list.get(&id) else {
        return;
    };
    if bits == 0 {
        return;
    }
    let (event, window, message) = (
        socket.events.event,
        socket.select.window,
        socket.select.message,
    );
    if let Some(event) = event {
        crate::win32::winmm::callback::set_event(cpu, event);
        return;
    }
    if window == 0 {
        return;
    }
    // The messages' time, on GetTickCount's count as every message's is.
    let time = now_ms(cpu);
    for lparam in [FD_READ, FD_WRITE] {
        if bits & lparam != 0 {
            queue_window_notification(
                &mut cpu.bus.win32.user,
                Msg {
                    hwnd: window,
                    message,
                    wparam: id,
                    lparam,
                    time,
                    ..Msg::default()
                },
            );
        }
    }
}

/// WSAEnumNetworkEvents(s, event, record): the events recorded since
/// the last call that the selection asks for, with an error code of 0
/// for each of them and the other codes left as they are
/// (probe-winsock-eventselect, 2a). Those are cleared from the record,
/// and the event, if one is given, reset; a handle
/// that isn't an event leaves ERROR_INVALID_HANDLE as the last error,
/// and the call still succeeds (1l, 1m).
pub(in crate::win32) fn enum_network_events(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, handle, at] = args else {
        unreachable!()
    };
    socket!(cpu, id);
    if at == 0 {
        return fail(cpu, WSAEINVAL);
    }
    if !cpu.bus.guest_probe(at, NETWORK_EVENTS, true) {
        return None;
    }
    signal_events(cpu);
    if handle != 0 {
        match crate::win32::object::event_of(cpu, handle) {
            Some(event) => crate::win32::dshow::reset_event(cpu, event),
            None => set_error(cpu, ERROR_INVALID_HANDLE),
        }
    }
    // It gives and clears what the selection asks for; the rest stays
    // in the record for a later select (8d, 9g, 10e, 11f).
    let socket = owned(cpu, id)?;
    let record = socket.events.record & socket.select.mask;
    socket.events.record &= !record;
    cpu.bus.guest_write_32(at, record);
    for bit in 0..10 {
        if record & 1 << bit != 0 {
            cpu.bus.guest_write_32(at + 4 + 4 * bit, 0);
        }
    }
    Some(0)
}

/// The sockets in the fd_set at `at`, None if it can't be read (the
/// program gets the exception).
fn read_set(cpu: &mut Cpu, at: u32) -> Option<Vec<u32>> {
    if at == 0 {
        return Some(Vec::new());
    }
    let count = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let count = count.min(64) as usize;
    let mut set = Vec::with_capacity(count);
    for i in 0..count {
        let id = cpu.bus.guest_read_32(at + 4 + 4 * i as u32);
        if cpu.bus.guest_faulted() {
            return None;
        }
        set.push(id);
    }
    Some(set)
}

fn write_set(cpu: &mut Cpu, at: u32, set: &[u32]) {
    if at == 0 {
        return;
    }
    cpu.bus.guest_write_32(at, set.len() as u32);
    for (i, &id) in set.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 + 4 * i as u32, id);
    }
}

/// select(nfds, readfds, writefds, exceptfds, timeout): nfds is
/// ignored, as Windows Sockets says. A datagram socket is always ready
/// to write, and never has an exception; each entry of a set counts,
/// one listed twice too (15).
pub(in crate::win32) fn select(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    may_wait(cpu, |cpu| select_sockets(cpu, args))
}

fn select_sockets(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, read_at, write_at, except_at, timeout_at] = args else {
        unreachable!()
    };
    if !started(cpu) {
        return fail(cpu, WSANOTINITIALISED);
    }
    poll(cpu);
    let mut sets = [Vec::new(), Vec::new(), Vec::new()];
    for (set, at) in sets.iter_mut().zip([read_at, write_at, except_at]) {
        *set = read_set(cpu, at)?;
    }
    if sets.iter().all(Vec::is_empty) {
        return fail(cpu, WSAEINVAL);
    }
    for &id in sets.iter().flatten() {
        if owned(cpu, id).is_none() {
            return fail(cpu, WSAENOTSOCK);
        }
    }
    let deadline = if timeout_at == 0 {
        None
    } else {
        let seconds = cpu.bus.guest_read_32(timeout_at);
        let micros = cpu.bus.guest_read_32(timeout_at + 4);
        if cpu.bus.guest_faulted() {
            return None;
        }
        Some(u64::from(seconds) * 1_000_000 + u64::from(micros))
    };
    let [read, write, _] = &sets;
    let readable: Vec<u32> = read
        .iter()
        .copied()
        .filter(|&id| owned(cpu, id).is_some_and(|s| !s.queue.is_empty()))
        .collect();
    let writable = write.clone();
    let ready = readable.len() + writable.len();
    if ready == 0 && deadline != Some(0) {
        let now = cpu.bus.clock.now_micros();
        if !block(cpu, deadline.map(|d| now + d)) {
            return None;
        }
    }
    write_set(cpu, read_at, &readable);
    write_set(cpu, write_at, &writable);
    write_set(cpu, except_at, &[]);
    Some(ready as u32)
}

/// __WSAFDIsSet(s, set): whether `s` is in the fd_set.
pub(in crate::win32) fn fd_is_set(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(read_set(cpu, args[1])?.contains(&args[0]) as u32)
}

/// Give the sockets' network events that weren't given yet, and record
/// them for WSAEnumNetworkEvents (probe-winsock-eventselect, 3, 4, 9d,
/// 10j). FD_WRITE is given once in a socket's life, at the first select
/// that asks for it (2, 8b, 9f). FD_READ is given when a datagram is
/// queued and the program has reenabled it with a recv since it was
/// last given (probe-winsock-udp, 16), and when a datagram comes while
/// FD_READ isn't in the record: a datagram that comes after
/// WSAEnumNetworkEvents cleared it gives FD_READ again without a recv
/// (3i, 9h), but the datagrams queued then don't (4e, 10i). One that
/// comes while FD_READ isn't selected waits for `reselect`.
fn signal_events(cpu: &mut Cpu) {
    let mut given = Vec::new();
    for (&id, socket) in sockets(cpu).list.iter_mut() {
        settle(socket);
        let events = &mut *socket.events;
        let arrived = std::mem::take(&mut events.arrived);
        let select = &mut socket.select;
        let selected = events.event.is_some() || select.window != 0;
        let mask = if selected { select.mask } else { 0 };
        let readable = if socket.queue.is_empty() { 0 } else { FD_READ };
        let mut ready = mask & select.armed & (readable | FD_WRITE);
        if arrived && readable != 0 && events.record & FD_READ == 0 {
            if mask & FD_READ != 0 {
                ready |= FD_READ;
            } else {
                events.unnoticed = true;
            }
        }
        if ready == 0 {
            continue;
        }
        select.armed &= !ready;
        events.record |= ready;
        if ready & FD_READ != 0 {
            events.unnoticed = false;
        }
        given.push((id, ready));
    }
    for (id, ready) in given {
        notify(cpu, id, ready);
    }
}

/// Queue on the sockets the datagrams the LAN room brought, and post
/// the notifications WSAAsyncSelect asked for.
pub(in crate::win32) fn poll(cpu: &mut Cpu) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Sockets that stayed open while the room changed make the new
        // room's endpoint, and so take what comes there.
        if !sockets(cpu).list.is_empty() {
            let _ = lan(cpu);
        }
        let now = cpu.bus.clock.now_micros();
        cpu.bus.net.poll_winsock(now);
        let own = cpu.bus.net.winsock.as_ref().map_or(0, |lan| u32::from(lan.address()));
        while let Some(d) = cpu.bus.net.winsock_arrivals.pop_front() {
            let kind = if u32::from(*d.to.ip()) == own {
                To::Unicast
            } else {
                To::Broadcast
            };
            sockets(cpu).deliver(d.from, d.to, kind, own, &d.data);
        }
    }
    signal_events(cpu);
    if !sockets(cpu).changes.is_empty() {
        ioctl::poll_changes(cpu);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::frame::Mac;
    use crate::net::winsock::Lan;
    use crate::win32::Process;
    use crate::win32::user32::Window;

    const DATA: u32 = 0x80000;
    const ADDR: u32 = 0x80800;
    const ADDR_LEN: u32 = 0x80810;
    const COUNT: u32 = 0x80820;
    const SET: u32 = 0x80900;
    const TIMEOUT: u32 = 0x80a00;

    fn write_address(cpu: &mut Cpu, addr: Ipv4Addr, port: u16) {
        let mut bytes = [0; SOCKADDR_LEN];
        bytes[..2].copy_from_slice(&2u16.to_le_bytes());
        bytes[2..4].copy_from_slice(&port.to_be_bytes());
        bytes[4..8].copy_from_slice(&addr.octets());
        cpu.bus.guest_write_bytes(ADDR, &bytes);
    }

    fn read_address(cpu: &mut Cpu) -> SocketAddrV4 {
        let mut bytes = [0; 8];
        cpu.bus.guest_read_bytes(ADDR, &mut bytes);
        SocketAddrV4::new(
            Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]),
            u16::from_be_bytes([bytes[2], bytes[3]]),
        )
    }

    /// A machine with a process, a window of its thread and a LAN
    /// endpoint at 10.11.12.13, and Winsock started.
    fn machine(name: &str) -> (Box<Cpu>, u32, u32) {
        let dir = crate::test_dir::path(name);
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        let (pid, tid) = (100, 101);
        cpu.bus.win32.processes.push(Process {
            id: pid,
            tib: 0x81000,
            ..Process::default()
        });
        cpu.bus.net.winsock = Some(Lan::new(Mac([2, 0, 0, 11, 12, 13])));
        let window = cpu
            .bus
            .win32
            .user
            .new_window(Window {
                tid,
                pid,
                ..Window::default()
            })
            .unwrap();
        assert_eq!(
            super::super::startup(&mut cpu, &[0x101, DATA], false, b"Winsock"),
            Some(0)
        );
        (cpu, window, tid)
    }

    fn udp(cpu: &mut Cpu) -> u32 {
        let id = open(cpu).unwrap();
        assert_ne!(id, SOCKET_ERROR);
        id
    }

    fn bound(cpu: &mut Cpu, address: Ipv4Addr, port: u16) -> u32 {
        let id = udp(cpu);
        write_address(cpu, address, port);
        assert_eq!(bind(cpu, &[id, ADDR, 16]), Some(0));
        id
    }

    fn send_to(cpu: &mut Cpu, id: u32, address: Ipv4Addr, port: u16, bytes: &[u8]) -> u32 {
        cpu.bus.guest_write_bytes(DATA, bytes);
        write_address(cpu, address, port);
        sendto(cpu, &[id, DATA, bytes.len() as u32, 0, ADDR, 16]).unwrap()
    }

    fn error(cpu: &mut Cpu) -> u32 {
        crate::win32::last_error(cpu)
    }

    #[test]
    fn guest_reads_rearm_notifications_and_survive_nonfinal_cleanup() {
        let (mut cpu, window, tid) = machine("winsock-guest-datagrams");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        assert_eq!(
            super::super::startup(&mut cpu, &[0x101, DATA], false, b"Winsock"),
            Some(0)
        );
        let tx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 4111);
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 4222);
        assert_ne!(tx, rx);
        assert_eq!(
            async_select(&mut cpu, &[rx, window, 0x401, FD_READ]),
            Some(0)
        );
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));

        let large_datagram = [0x5a; 607];
        for bytes in [&large_datagram[..], &b"three"[..]] {
            assert_eq!(send_to(&mut cpu, tx, own, 4222, bytes), bytes.len() as u32);
        }
        assert_eq!(ioctl(&mut cpu, &[rx, FIONREAD, COUNT]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(COUNT), 607);
        poll(&mut cpu);
        let queue = cpu.bus.win32.user.queue_mut(tid);
        assert_eq!(queue.posted.len(), 1);
        let note = queue.posted.pop_front().unwrap();
        assert_eq!(
            (note.hwnd, note.message, note.wparam, note.lparam),
            (window, 0x401, rx, FD_READ)
        );
        cpu.bus.guest_write_32(ADDR_LEN, 16);
        assert_eq!(
            recvfrom(&mut cpu, &[rx, DATA, 2000, 0, ADDR, ADDR_LEN]),
            Some(607)
        );
        assert_eq!(read_address(&mut cpu), SocketAddrV4::new(own, 4111));
        let mut payload = [0; 607];
        cpu.bus.guest_read_bytes(DATA, &mut payload);
        assert_eq!(payload, large_datagram);
        // The read armed FD_READ again, and a datagram is still there.
        poll(&mut cpu);
        assert_eq!(cpu.bus.win32.user.queue_mut(tid).posted.len(), 1);
        assert_eq!(recv(&mut cpu, &[rx, DATA, 256, 0]), Some(5));
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));
        assert_eq!(close(&mut cpu, &[rx]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSANOTINITIALISED);
    }

    #[test]
    fn loopback_and_names_of_the_ends() {
        let (mut cpu, _, _) = machine("winsock-loopback");
        let rx = udp(&mut cpu);
        cpu.bus.guest_write_32(ADDR_LEN, 16);
        assert_eq!(
            getsockname(&mut cpu, &[rx, ADDR, ADDR_LEN]),
            Some(SOCKET_ERROR)
        );
        assert_eq!(error(&mut cpu), WSAEINVAL);
        write_address(&mut cpu, Ipv4Addr::LOCALHOST, 0);
        assert_eq!(bind(&mut cpu, &[rx, ADDR, 16]), Some(0));
        assert_eq!(getsockname(&mut cpu, &[rx, ADDR, ADDR_LEN]), Some(0));
        let name = read_address(&mut cpu);
        assert_eq!(*name.ip(), Ipv4Addr::LOCALHOST);
        assert!(EPHEMERAL.contains(&name.port()));
        assert_eq!(
            getpeername(&mut cpu, &[rx, ADDR, ADDR_LEN]),
            Some(SOCKET_ERROR)
        );
        assert_eq!(error(&mut cpu), WSAENOTCONN);

        let tx = udp(&mut cpu);
        assert_eq!(
            send_to(&mut cpu, tx, Ipv4Addr::LOCALHOST, name.port(), b"hi"),
            2
        );
        cpu.bus.guest_write_32(ADDR_LEN, 16);
        assert_eq!(
            recvfrom(&mut cpu, &[rx, DATA, 16, 0, ADDR, ADDR_LEN]),
            Some(2)
        );
        let from = read_address(&mut cpu);
        assert_eq!(*from.ip(), Ipv4Addr::LOCALHOST);
        // A socket bound to the loopback address sends to the LAN, and
        // what it sends goes nowhere.
        assert_eq!(
            send_to(&mut cpu, rx, Ipv4Addr::new(10, 1, 1, 1), 9, b"x"),
            1
        );
    }

    #[test]
    fn connected_sockets_send_to_and_take_only_their_peer() {
        let (mut cpu, _, _) = machine("winsock-connected");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 5000);
        let peer = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 5001);
        let other = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 5002);
        cpu.bus.guest_write_bytes(DATA, b"x");
        assert_eq!(send(&mut cpu, &[rx, DATA, 1, 0]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAENOTCONN);
        write_address(&mut cpu, own, 5001);
        assert_eq!(connect(&mut cpu, &[rx, ADDR, 16]), Some(0));
        assert_eq!(send_to(&mut cpu, other, own, 5000, b"no"), 2);
        assert_eq!(send_to(&mut cpu, peer, own, 5000, b"yes"), 3);
        assert_eq!(recv(&mut cpu, &[rx, DATA, 16, 0]), Some(3));
        cpu.bus.guest_write_bytes(DATA, b"back");
        assert_eq!(send(&mut cpu, &[rx, DATA, 4, 0]), Some(4));
        assert_eq!(recv(&mut cpu, &[peer, DATA, 16, 0]), Some(4));
        assert_eq!(shutdown(&mut cpu, &[rx, 1]), Some(0));
        assert_eq!(send(&mut cpu, &[rx, DATA, 4, 0]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAESHUTDOWN);
    }

    #[test]
    fn options_and_reuse_of_a_port() {
        let (mut cpu, _, _) = machine("winsock-options");
        let a = udp(&mut cpu);
        let b = udp(&mut cpu);
        for id in [a, b] {
            cpu.bus.guest_write_32(COUNT, 1);
            assert_eq!(
                setsockopt(&mut cpu, &[id, SOL_SOCKET, SO_REUSEADDR, COUNT, 4]),
                Some(0)
            );
            write_address(&mut cpu, Ipv4Addr::UNSPECIFIED, 6000);
            assert_eq!(bind(&mut cpu, &[id, ADDR, 16]), Some(0));
        }
        let c = udp(&mut cpu);
        write_address(&mut cpu, Ipv4Addr::UNSPECIFIED, 6000);
        assert_eq!(bind(&mut cpu, &[c, ADDR, 16]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEADDRINUSE);
        cpu.bus.guest_write_32(COUNT, 32768);
        assert_eq!(
            setsockopt(&mut cpu, &[c, SOL_SOCKET, SO_RCVBUF, COUNT, 4]),
            Some(0)
        );
        cpu.bus.guest_write_32(ADDR_LEN, 4);
        assert_eq!(
            getsockopt(&mut cpu, &[c, SOL_SOCKET, SO_RCVBUF, COUNT, ADDR_LEN]),
            Some(0)
        );
        assert_eq!(cpu.bus.guest_read_32(COUNT), 32768);
        assert_eq!(
            getsockopt(&mut cpu, &[c, SOL_SOCKET, SO_TYPE, COUNT, ADDR_LEN]),
            Some(0)
        );
        assert_eq!(cpu.bus.guest_read_32(COUNT), SOCK_DGRAM);
        assert_eq!(
            setsockopt(&mut cpu, &[c, SOL_SOCKET, 0x7777, COUNT, 4]),
            Some(SOCKET_ERROR)
        );
        assert_eq!(error(&mut cpu), WSAENOPROTOOPT);
    }

    #[test]
    fn select_polls_and_times_out() {
        let (mut cpu, _, _) = machine("winsock-select");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7000);
        let set = |cpu: &mut Cpu| {
            cpu.bus.guest_write_32(SET, 1);
            cpu.bus.guest_write_32(SET + 4, rx);
        };
        set(&mut cpu);
        cpu.bus.guest_write_32(TIMEOUT, 0);
        cpu.bus.guest_write_32(TIMEOUT + 4, 0);
        assert_eq!(select(&mut cpu, &[0, SET, 0, 0, TIMEOUT]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(SET), 0);
        assert_eq!(fd_is_set(&mut cpu, &[rx, SET]), Some(0));
        assert_eq!(send_to(&mut cpu, rx, own, 7000, b"me"), 2);
        set(&mut cpu);
        assert_eq!(select(&mut cpu, &[0, SET, 0, 0, TIMEOUT]), Some(1));
        assert_eq!(fd_is_set(&mut cpu, &[rx, SET]), Some(1));
        assert_eq!(select(&mut cpu, &[0, 0, 0, 0, TIMEOUT]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEINVAL);
    }

    #[test]
    fn startup_streams_survive_nonfinal_cleanup_without_becoming_datagrams() {
        let (mut cpu, window, _) = machine("winsock-unconnected");
        super::super::startup(&mut cpu, &[0x101, DATA], false, b"Winsock");
        let a = super::super::socket(&mut cpu, &[2, 1, 6]).unwrap();
        let b = super::super::socket(&mut cpu, &[2, 1, 0]).unwrap();
        assert!((1..0xffff).contains(&a));
        assert!((1..0xffff).contains(&b));
        assert_ne!(a, b);
        assert_eq!(set(&mut cpu, a, 0xff7f, 0x80, 0), Err(WSAEINVAL));
        assert_eq!(async_select(&mut cpu, &[a, window, 0x465, 0x3f]), Some(0));
        cpu.bus.guest_write_32(DATA, 0);
        assert_eq!(ioctl(&mut cpu, &[a, FIONBIO, DATA]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEINVAL);
        assert_eq!(async_select(&mut cpu, &[a, window, 0, 0]), Some(0));
        assert_eq!(ioctl(&mut cpu, &[a, FIONBIO, DATA]), Some(0));
        assert_eq!(option(&mut cpu, a, SOL_SOCKET, SO_TYPE), Ok(SOCK_STREAM));
        assert_eq!(close(&mut cpu, &[a]), Some(0));
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));
        assert!(!sockets(&mut cpu).contains(a));
        assert!(owned(&mut cpu, b).is_none());
        assert_eq!(option(&mut cpu, b, SOL_SOCKET, SO_TYPE), Ok(SOCK_STREAM));
        let d = udp(&mut cpu);
        assert_eq!(option(&mut cpu, d, SOL_SOCKET, SO_TYPE), Ok(SOCK_DGRAM));
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));
        assert!(!sockets(&mut cpu).contains(b));
        assert!(!sockets(&mut cpu).contains(d));
    }

    #[test]
    fn idle_stream_registration_survives_restore_without_posting_fd_write() {
        use crate::savestate::{Reader, State, Writer};

        let (mut cpu, window, tid) = machine("winsock-stream-restore");
        let id = super::super::socket(&mut cpu, &[2, 1, 6]).unwrap();
        assert_eq!(async_select(&mut cpu, &[id, window, 0x465, 0x3f]), Some(0));
        poll(&mut cpu);
        assert!(cpu.bus.win32.user.queue_mut(tid).posted.is_empty());

        // Version 213 ended each stream record after nonblocking.
        let table = sockets(&mut cpu);
        let mut old = Writer::new();
        old.section(b"W32 ", 213, |w| {
            table.list.save(w);
            table.waits.save(w);
            table.next_port.save(w);
            table.binds.save(w);
            table.address.save(w);
            table.streams.len().save(w);
            let s = &table.streams[&id];
            id.save(w);
            s.owner.save(w);
            s.select.save(w);
            s.nonblocking.save(w);
        });
        let mut section = Reader::new(&old.buf).section(b"W32 ", 213).unwrap();
        let mut loaded = Sockets::default();
        loaded.load(&mut section).unwrap();
        assert!(section.is_empty());
        *table = loaded;
        assert_eq!(option(&mut cpu, id, SOL_SOCKET, SO_ERROR), Ok(0));
        assert_eq!(option(&mut cpu, id, SOL_SOCKET, SO_KEEPALIVE), Ok(0));
        assert_eq!(set(&mut cpu, id, SOL_SOCKET, SO_KEEPALIVE, 1), Ok(()));
        cpu.bus.guest_write_32(COUNT, 42);
        assert_eq!(ioctl(&mut cpu, &[id, FIONREAD, COUNT]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(COUNT), 0);
        let mut w = Writer::new();
        let version = crate::win32::IO_WAITS_SAVED;
        w.section(b"W32 ", version, |w| sockets(&mut cpu).save(w));
        let mut section = Reader::new(&w.buf).section(b"W32 ", version).unwrap();
        let mut loaded = Sockets::default();
        loaded.load(&mut section).unwrap();
        assert!(section.is_empty());
        *sockets(&mut cpu) = loaded;

        let s = stream(&mut cpu, id).unwrap();
        assert_eq!(s.owner, 100);
        assert!(s.nonblocking);
        assert_eq!(s.select.window, window);
        assert_eq!(s.select.message, 0x465);
        assert_eq!(s.select.mask, 0x3f);
        assert_eq!(option(&mut cpu, id, SOL_SOCKET, SO_KEEPALIVE), Ok(8));
        assert_eq!(option(&mut cpu, id, SOL_SOCKET, SO_TYPE), Ok(SOCK_STREAM));
        poll(&mut cpu);
        assert!(cpu.bus.win32.user.queue_mut(tid).posted.is_empty());
    }

    #[test]
    fn version_212_loads_bound_udp_without_reading_a_stream_table() {
        use crate::savestate::{Reader, State, Writer};

        let (mut cpu, _, _) = machine("winsock-before-streams");
        let id = bound(&mut cpu, Ipv4Addr::LOCALHOST, 7100);
        let mut w = Writer::new();
        let table = sockets(&mut cpu);
        // The entire socket table in version 212, in its saved order.
        w.section(b"W32 ", 212, |w| {
            table.list.save(w);
            table.waits.save(w);
            table.next_port.save(w);
            table.binds.save(w);
            table.address.save(w);
        });
        let mut section = Reader::new(&w.buf).section_of(b"W32 ", &[212, 213, 214]).unwrap();
        let mut loaded = Sockets::default();
        loaded.load(&mut section).unwrap();
        assert!(section.is_empty());
        assert!(loaded.streams.is_empty());
        assert_eq!(loaded.list[&id].local, table.list[&id].local);
        *table = loaded;
        assert_eq!(option(&mut cpu, id, SOL_SOCKET, SO_TYPE), Ok(SOCK_DGRAM));
    }

    #[test]
    fn restored_datagrams_reach_guest_memory_in_order() {
        let (mut cpu, _, _) = machine("winsock-saved");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7100);
        assert_eq!(send_to(&mut cpu, rx, own, 7100, b"kept"), 4);
        assert_eq!(send_to(&mut cpu, rx, own, 7100, b"next"), 4);
        let mut w = crate::savestate::Writer::new();
        crate::savestate::State::save(&cpu.bus.win32.winsock_sockets.0, &mut w);
        let mut loaded = Sockets::default();
        let mut r = crate::savestate::Reader::new(&w.buf);
        crate::savestate::State::load(&mut loaded, &mut r).unwrap();
        cpu.bus.win32.winsock_sockets.0 = loaded;
        for expected in [b"kept", b"next"] {
            // send_to used the same guest buffer. Overwrite it so
            // returning a length without copying the bytes fails.
            cpu.bus.guest_write_bytes(DATA, &[0xCC; 5]);
            assert_eq!(recv(&mut cpu, &[rx, DATA, 16, 0]), Some(4), "{expected:?}");
            let mut data = [0; 5];
            cpu.bus.guest_read_bytes(DATA, &mut data);
            assert_eq!(&data[..4], expected);
            assert_eq!(data[4], 0xCC, "past {expected:?}");
        }
    }

    fn option(cpu: &mut Cpu, id: u32, level: u32, name: u32) -> Result<u32, u32> {
        cpu.bus.guest_write_32(ADDR_LEN, 4);
        match getsockopt(cpu, &[id, level, name, COUNT, ADDR_LEN]) {
            Some(0) => Ok(cpu.bus.guest_read_32(COUNT)),
            _ => Err(error(cpu)),
        }
    }

    fn set(cpu: &mut Cpu, id: u32, level: u32, name: u32, value: u32) -> Result<(), u32> {
        cpu.bus.guest_write_32(COUNT, value);
        match setsockopt(cpu, &[id, level, name, COUNT, 4]) {
            Some(0) => Ok(()),
            _ => Err(error(cpu)),
        }
    }

    /// Options as Windows 98 SE has them (probe-winsock-udp, 7, 18d).
    #[test]
    fn options_read_back_as_windows_98_keeps_them() {
        let (mut cpu, _, _) = machine("winsock-win98-options");
        let s = udp(&mut cpu);
        let defaults = [
            (SOL_SOCKET, SO_SNDBUF, 8192),
            (SOL_SOCKET, SO_RCVBUF, 8192),
            (SOL_SOCKET, SO_RCVTIMEO, u32::MAX),
            (SOL_SOCKET, SO_TYPE, SOCK_DGRAM),
            (SOL_SOCKET, SO_MAX_MSG_SIZE, 65_527),
            (IPPROTO_IP, IP_TTL, 32),
            (IPPROTO_IP, IP_MULTICAST_TTL, 1),
            (IPPROTO_IP, IP_MULTICAST_LOOP, 1),
        ];
        for (level, name, value) in defaults {
            assert_eq!(option(&mut cpu, s, level, name), Ok(value), "{name:#x}");
        }
        for (name, back) in [(SO_DEBUG, 2), (SO_REUSEADDR, 0x20), (SO_DONTROUTE, 4)] {
            assert_eq!(set(&mut cpu, s, SOL_SOCKET, name, 1), Ok(()));
            assert_eq!(option(&mut cpu, s, SOL_SOCKET, name), Ok(back));
        }
        assert_eq!(set(&mut cpu, s, SOL_SOCKET, SO_RCVBUF, 1_000_000), Ok(()));
        assert_eq!(option(&mut cpu, s, SOL_SOCKET, SO_RCVBUF), Ok(0xFF00));
        assert_eq!(set(&mut cpu, s, SOL_SOCKET, SO_SNDBUF, 1_000_000), Ok(()));
        assert_eq!(option(&mut cpu, s, SOL_SOCKET, SO_SNDBUF), Ok(1_000_000));
        // SO_LINGER, SO_KEEPALIVE and TCP_NODELAY aren't a datagram
        // socket's; SO_TYPE reads but doesn't set; a level Windows
        // doesn't know is WSAEINVAL.
        for (level, name) in [(SOL_SOCKET, 0x80), (SOL_SOCKET, 8), (IPPROTO_TCP, 1)] {
            assert_eq!(option(&mut cpu, s, level, name), Err(WSAENOPROTOOPT));
            assert_eq!(set(&mut cpu, s, level, name, 1), Err(WSAENOPROTOOPT));
        }
        assert_eq!(
            set(&mut cpu, s, SOL_SOCKET, SO_TYPE, 1),
            Err(WSAENOPROTOOPT)
        );
        assert_eq!(option(&mut cpu, s, 0x1234, SO_BROADCAST), Err(WSAEINVAL));
        // WS2_32 numbers IP_TTL 4.
        cpu.bus.guest_write_32(ADDR_LEN, 4);
        assert_eq!(
            ws2_getsockopt(&mut cpu, &[s, IPPROTO_IP, 4, COUNT, ADDR_LEN]),
            Some(0)
        );
        assert_eq!(cpu.bus.guest_read_32(COUNT), 32);
        // SO_PROTOCOL_INFOA: WSAEFAULT and the size when the room is short.
        cpu.bus.guest_write_32(ADDR_LEN, 100);
        assert_eq!(
            ws2_getsockopt(
                &mut cpu,
                &[s, SOL_SOCKET, SO_PROTOCOL_INFOA, DATA, ADDR_LEN]
            ),
            Some(SOCKET_ERROR)
        );
        assert_eq!(cpu.bus.guest_read_32(ADDR_LEN), PROTOCOL_INFO as u32);
        assert_eq!(
            ws2_getsockopt(
                &mut cpu,
                &[s, SOL_SOCKET, SO_PROTOCOL_INFOA, DATA, ADDR_LEN]
            ),
            Some(0)
        );
        let mut name = [0; 14];
        cpu.bus.guest_read_bytes(DATA + 116, &mut name);
        assert_eq!(&name, b"MS.w95.spi.udp");
    }

    /// Who gets a datagram to the machine, and what is kept
    /// (probe-winsock-udp, 10, 11, 18a, 18e, 18f).
    #[test]
    fn local_datagrams_reach_sockets_as_on_windows_98() {
        let (mut cpu, _, _) = machine("winsock-win98-delivery");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        // A socket on the own address takes what is sent there, in
        // either order of binding, and the 0.0.0.0 one the rest.
        let any = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7000);
        let mine = bound(&mut cpu, own, 7000);
        let tx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7001);
        assert_eq!(send_to(&mut cpu, tx, own, 7000, b"own"), 3);
        assert_eq!(send_to(&mut cpu, tx, Ipv4Addr::LOCALHOST, 7000, b"lo"), 2);
        assert_eq!(recv(&mut cpu, &[mine, DATA, 64, 0]), Some(3));
        assert_eq!(recv(&mut cpu, &[any, DATA, 64, 0]), Some(2));
        // Up to 12280 bytes arrive at the own address; larger ones are
        // sent and lost.
        for (size, arrives) in [(12_280, true), (12_281, false)] {
            let data = vec![1; size];
            assert_eq!(send_to(&mut cpu, tx, own, 7000, &data), size as u32);
            let queued = owned(&mut cpu, mine).unwrap().queue.len();
            assert_eq!(queued == 1, arrives, "{size}");
            owned(&mut cpu, mine).unwrap().queue.clear();
            owned(&mut cpu, mine).unwrap().queued = 0;
        }
        // A queue takes datagrams until it holds more than SO_RCVBUF.
        for _ in 0..32 {
            assert_eq!(send_to(&mut cpu, tx, own, 7000, &[0; 1024]), 1024);
        }
        assert_eq!(owned(&mut cpu, mine).unwrap().queue.len(), 9);
        // Only the limited broadcast needs SO_BROADCAST.
        let subnet = Ipv4Addr::new(10, 255, 255, 255);
        assert_eq!(send_to(&mut cpu, tx, subnet, 7002, b"x"), 1);
        assert_eq!(
            send_to(&mut cpu, tx, Ipv4Addr::BROADCAST, 7002, b"x"),
            SOCKET_ERROR
        );
        assert_eq!(error(&mut cpu), WSAEACCES);
        // A connected socket refuses another address in sendto.
        write_address(&mut cpu, Ipv4Addr::LOCALHOST, 7000);
        assert_eq!(connect(&mut cpu, &[tx, ADDR, 16]), Some(0));
        assert_eq!(
            send_to(&mut cpu, tx, Ipv4Addr::LOCALHOST, 7000, b"x"),
            SOCKET_ERROR
        );
        assert_eq!(error(&mut cpu), WSAEISCONN);
        assert_eq!(sendto(&mut cpu, &[tx, DATA, 1, 0, 0, 16]), Some(1));
    }

    /// WSAStartup's versions and limits (probe-winsock-udp, 1, 18c).
    #[test]
    fn startup_answers_versions_as_windows_98() {
        let (mut cpu, _, _) = machine("winsock-win98-startup");
        let start = |cpu: &mut Cpu, ws2: bool, version: u32| {
            let result = super::super::startup(cpu, &[version, DATA], ws2, b"Winsock");
            let mut data = [0; 400];
            cpu.bus.guest_read_bytes(DATA, &mut data);
            let word = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
            (result, word(0), word(2), word(390), word(392))
        };
        assert_eq!(
            start(&mut cpu, false, 0x0101),
            (Some(0), 0x0101, 0x0202, 32767, 65467)
        );
        assert_eq!(
            start(&mut cpu, false, 0x0202),
            (Some(0), 0x0202, 0x0202, 32767, 65467)
        );
        assert_eq!(
            start(&mut cpu, false, 0x0303).0,
            Some(super::super::WSAVERNOTSUPPORTED)
        );
        assert_eq!(error(&mut cpu), super::super::WSAVERNOTSUPPORTED);
        assert_eq!(
            start(&mut cpu, true, 0x0303),
            (Some(0), 0x0202, 0x0202, 0, 0)
        );
        assert_eq!(
            start(&mut cpu, true, 0x0201),
            (Some(0), 0x0101, 0x0202, 32767, 65467)
        );
        assert_eq!(
            start(&mut cpu, true, 0x0002),
            (Some(0), 0x0002, 0x0202, 0, 0)
        );
    }

    /// Out of the room, the machine keeps its address, and sends to the
    /// room's network go nowhere, as with the network cable pulled out
    /// (probe-winsock-udp, 19).
    #[test]
    fn sockets_keep_sending_while_out_of_the_room() {
        let (mut cpu, _, _) = machine("winsock-out-of-room");
        let own = Ipv4Addr::new(10, 11, 12, 13);
        let peer = Ipv4Addr::new(10, 1, 2, 3);
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7100);
        let tx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7101);
        assert_eq!(send_to(&mut cpu, tx, peer, 7100, b"in"), 2);
        cpu.bus.net.winsock = None;
        assert_eq!(send_to(&mut cpu, tx, peer, 7100, b"out"), 3);
        // The machine's own address and its broadcasts still reach its
        // sockets.
        assert_eq!(send_to(&mut cpu, tx, own, 7100, b"own"), 3);
        let subnet = Ipv4Addr::new(10, 11, 12, 255);
        assert_eq!(send_to(&mut cpu, tx, subnet, 7100, b"all"), 3);
        assert_eq!(owned(&mut cpu, rx).unwrap().queue.len(), 2);
    }

    /// A machine that was never in a room makes sockets, which reach
    /// each other through loopback and wait in select for the timeout,
    /// as Etherlords II's network thread does. It has no LAN address.
    #[test]
    fn sockets_work_on_a_machine_never_in_a_room() {
        let (mut cpu, _, _) = machine("winsock-never-in-room");
        cpu.bus.net.winsock = None;
        let rx = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7200);
        let tx = bound(&mut cpu, Ipv4Addr::LOCALHOST, 0);
        assert_eq!(send_to(&mut cpu, tx, Ipv4Addr::LOCALHOST, 7200, b"lo"), 2);
        assert_eq!(owned(&mut cpu, rx).unwrap().queue.len(), 1);
        // Only 0.0.0.0 and loopback addresses bind. What goes anywhere
        // but loopback is sent and arrives nowhere, broadcasts too.
        write_address(&mut cpu, Ipv4Addr::new(10, 11, 12, 13), 0);
        let other = udp(&mut cpu);
        assert_eq!(bind(&mut cpu, &[other, ADDR, 16]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEADDRNOTAVAIL);
        let far = Ipv4Addr::new(10, 1, 2, 3);
        assert_eq!(send_to(&mut cpu, tx, far, 7200, b"far"), 3);
        let anyone = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 0);
        cpu.bus.guest_write_32(COUNT, 1);
        let on = [anyone, SOL_SOCKET, SO_BROADCAST, COUNT, 4];
        assert_eq!(setsockopt(&mut cpu, &on), Some(0));
        assert_eq!(send_to(&mut cpu, anyone, Ipv4Addr::BROADCAST, 7200, b"all"), 3);
        assert_eq!(owned(&mut cpu, rx).unwrap().queue.len(), 1);
        let quiet = bound(&mut cpu, Ipv4Addr::UNSPECIFIED, 7201);
        cpu.bus.guest_write_32(SET, 1);
        cpu.bus.guest_write_32(SET + 4, quiet);
        cpu.bus.guest_write_32(TIMEOUT, 1);
        cpu.bus.guest_write_32(TIMEOUT + 4, 0);
        // The thread sleeps until a datagram or the timeout: select
        // doesn't return yet.
        assert_eq!(select(&mut cpu, &[0, SET, 0, 0, TIMEOUT]), None);
    }

    const EVENTS: u32 = 0x80b00;

    /// A new event of the running process, auto-reset or manual: its
    /// handle and its object.
    fn event(cpu: &mut Cpu, manual: bool) -> (u32, u32) {
        use crate::win32::object;
        let kind = object::Kind::Event {
            manual,
            signaled: false,
        };
        let handle = object::create(cpu, kind, None);
        (handle, object::resolve(cpu, handle).unwrap())
    }

    /// Whether the event is set, and then not, as a wait for it leaves an
    /// auto-reset event.
    fn take(cpu: &mut Cpu, id: u32) -> bool {
        poll(cpu);
        let object = crate::win32::object::objects(cpu).get_mut(id).unwrap();
        let crate::win32::object::Kind::Event { signaled, .. } = &mut object.kind else {
            panic!("not an event");
        };
        std::mem::take(signaled)
    }

    /// WSAEnumNetworkEvents' lNetworkEvents, and the error codes it
    /// wrote: those it left as the CCh it was filled with aren't listed.
    fn enumerate(cpu: &mut Cpu, id: u32, handle: u32) -> (u32, Vec<(u32, u32)>) {
        cpu.bus.guest_write_bytes(EVENTS, &[0xcc; NETWORK_EVENTS]);
        assert_eq!(enum_network_events(cpu, &[id, handle, EVENTS]), Some(0));
        let codes = (0..10)
            .map(|i| (i, cpu.bus.guest_read_32(EVENTS + 4 + 4 * i)))
            .filter(|&(_, code)| code != 0xcccc_cccc)
            .collect();
        (cpu.bus.guest_read_32(EVENTS), codes)
    }

    /// What WSAEventSelect takes and what it does to the socket, as
    /// probe-winsock-eventselect's section 1 and 2 found: without it,
    /// Black & White's multiplayer library has no WSAEventSelect to call.
    #[test]
    fn event_select_checks_and_gives_fd_write_once() {
        let (mut cpu, _, _) = machine("winsock-event-select-checks");
        let (handle, id) = event(&mut cpu, true);
        let mutex = crate::win32::object::create(
            &mut cpu,
            crate::win32::object::Kind::Mutex {
                owner: 0,
                count: 0,
                abandoned: false,
            },
            None,
        );
        let s = udp(&mut cpu);
        assert_eq!(
            event_select(&mut cpu, &[0x1234, handle, FD_READ]),
            Some(SOCKET_ERROR)
        );
        assert_eq!(error(&mut cpu), WSAENOTSOCK);
        for (h, mask) in [
            (0, FD_READ),
            (0x1234, FD_READ),
            (mutex, FD_READ),
            (handle, 0x400),
        ] {
            assert_eq!(event_select(&mut cpu, &[s, h, mask]), Some(SOCKET_ERROR));
            assert_eq!(error(&mut cpu), WSAEINVAL);
        }
        crate::win32::set_last_error(&mut cpu, 0);
        assert_eq!(event_select(&mut cpu, &[s, 0, 0]), Some(0));
        assert_eq!(error(&mut cpu), ERROR_INVALID_HANDLE);
        assert!(!take(&mut cpu, id));

        // FD_WRITE at once, then never again for this socket.
        assert_eq!(
            event_select(&mut cpu, &[s, handle, FD_READ | FD_WRITE]),
            Some(0)
        );
        assert!(take(&mut cpu, id));
        cpu.bus.guest_write_32(COUNT, 0);
        assert_eq!(ioctl(&mut cpu, &[s, FIONBIO, COUNT]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEINVAL);
        assert_eq!(enumerate(&mut cpu, s, handle), (FD_WRITE, vec![(1, 0)]));
        assert_eq!(enumerate(&mut cpu, s, handle), (0, vec![]));
        assert_eq!(event_select(&mut cpu, &[s, handle, FD_WRITE]), Some(0));
        assert!(!take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, s, 0), (0, vec![]));

        // The enum's checks: a NULL record, and a handle that isn't an
        // event, which it takes.
        assert_eq!(
            enum_network_events(&mut cpu, &[s, handle, 0]),
            Some(SOCKET_ERROR)
        );
        assert_eq!(error(&mut cpu), WSAEINVAL);
        crate::win32::set_last_error(&mut cpu, 0);
        assert_eq!(enumerate(&mut cpu, s, mutex), (0, vec![]));
        assert_eq!(error(&mut cpu), ERROR_INVALID_HANDLE);

        // Events 0 ends it, and the socket may block again.
        assert_eq!(event_select(&mut cpu, &[s, handle, 0]), Some(0));
        assert_eq!(ioctl(&mut cpu, &[s, FIONBIO, COUNT]), Some(0));
    }

    /// FD_READ with an auto-reset event that a thread waits for, and no
    /// WSAEnumNetworkEvents, as Black & White uses it
    /// (probe-winsock-eventselect, 3).
    #[test]
    fn event_select_sets_the_event_for_datagrams() {
        let (mut cpu, _, _) = machine("winsock-event-select-read");
        let (handle, id) = event(&mut cpu, false);
        let lo = Ipv4Addr::LOCALHOST;
        let r = bound(&mut cpu, lo, 2611);
        let s = udp(&mut cpu);
        assert_eq!(event_select(&mut cpu, &[r, handle, FD_READ]), Some(0));
        assert!(!take(&mut cpu, id));
        send_to(&mut cpu, s, lo, 2611, b"1");
        assert!(take(&mut cpu, id));
        // A second, with no recv since: nothing.
        send_to(&mut cpu, s, lo, 2611, b"22");
        assert!(!take(&mut cpu, id));
        // A recv that leaves one sets it again; one that leaves none
        // doesn't.
        assert_eq!(recv(&mut cpu, &[r, DATA, 16, 0]), Some(1));
        assert!(take(&mut cpu, id));
        assert_eq!(recv(&mut cpu, &[r, DATA, 16, 0]), Some(2));
        assert!(!take(&mut cpu, id));
        assert_eq!(recv(&mut cpu, &[r, DATA, 16, 0]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEWOULDBLOCK);
        send_to(&mut cpu, s, lo, 2611, b"333");
        assert!(take(&mut cpu, id));
        send_to(&mut cpu, s, lo, 2611, b"4444");
        assert!(!take(&mut cpu, id));
        // After the enum, a datagram sets it with no recv.
        assert_eq!(enumerate(&mut cpu, r, 0), (FD_READ, vec![(0, 0)]));
        send_to(&mut cpu, s, lo, 2611, b"55555");
        assert!(take(&mut cpu, id));
        // closesocket doesn't set it.
        send_to(&mut cpu, s, lo, 2611, b"6");
        assert_eq!(close(&mut cpu, &[r]), Some(0));
        assert!(!take(&mut cpu, id));
    }

    /// When a WSAEventSelect gives FD_READ for datagrams already queued:
    /// for those no FD_READ was given for (probe-winsock-eventselect, 4
    /// and 7), whatever WSAEnumNetworkEvents cleared.
    #[test]
    fn event_select_gives_fd_read_for_queued_datagrams_once() {
        let (mut cpu, _, _) = machine("winsock-event-select-queued");
        let (handle, id) = event(&mut cpu, true);
        let lo = Ipv4Addr::LOCALHOST;
        let s = udp(&mut cpu);
        let r = bound(&mut cpu, lo, 3000);
        send_to(&mut cpu, s, lo, 3000, b"a");
        assert_eq!(event_select(&mut cpu, &[r, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, r, handle), (FD_READ, vec![(0, 0)]));
        assert_eq!(recv(&mut cpu, &[r, DATA, 16, 0]), Some(1));
        send_to(&mut cpu, s, lo, 3000, b"b");
        assert_eq!(enumerate(&mut cpu, r, handle), (FD_READ, vec![(0, 0)]));
        // The datagram is still there, but had its FD_READ: only
        // FD_WRITE, given once in the socket's life.
        assert_eq!(
            event_select(&mut cpu, &[r, handle, FD_READ | FD_WRITE]),
            Some(0)
        );
        assert_eq!(enumerate(&mut cpu, r, handle), (FD_WRITE, vec![(1, 0)]));

        // One that came while the socket had no events selected.
        let q = bound(&mut cpu, lo, 3001);
        assert_eq!(event_select(&mut cpu, &[q, handle, FD_READ]), Some(0));
        assert!(!take(&mut cpu, id));
        assert_eq!(event_select(&mut cpu, &[q, handle, 0]), Some(0));
        send_to(&mut cpu, s, lo, 3001, b"c");
        assert!(!take(&mut cpu, id));
        assert_eq!(event_select(&mut cpu, &[q, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, q, handle), (FD_READ, vec![(0, 0)]));
    }

    /// WSAAsyncSelect and WSAEventSelect on one socket, as
    /// probe-winsock-eventselect's section 8 found: what each gives
    /// again after the other, and the record.
    #[test]
    fn async_and_event_select_take_each_others_place() {
        let (mut cpu, window, tid) = machine("winsock-event-select-switch");
        let (handle, id) = event(&mut cpu, true);
        let lo = Ipv4Addr::LOCALHOST;
        let s = udp(&mut cpu);
        let posted = |cpu: &mut Cpu| {
            poll(cpu);
            let queue = &mut cpu.bus.win32.user.queue_mut(tid).posted;
            let lparams: Vec<u32> = queue.iter().map(|m| m.lparam).collect();
            queue.clear();
            lparams
        };

        // 8a: an async select of nothing leaves both to be given.
        let a = bound(&mut cpu, lo, 3100);
        assert_eq!(async_select(&mut cpu, &[a, window, 0x402, 0]), Some(0));
        send_to(&mut cpu, s, lo, 3100, b"a");
        assert_eq!(
            event_select(&mut cpu, &[a, handle, FD_READ | FD_WRITE]),
            Some(0)
        );
        assert!(posted(&mut cpu).is_empty());
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, a, handle).0, FD_READ | FD_WRITE);

        // 8b: the FD_WRITE an event select gave isn't posted after it,
        // nor given by the event select after that.
        let b = bound(&mut cpu, lo, 3101);
        assert_eq!(event_select(&mut cpu, &[b, handle, FD_WRITE]), Some(0));
        assert_eq!(enumerate(&mut cpu, b, handle).0, FD_WRITE);
        assert_eq!(
            async_select(&mut cpu, &[b, window, 0x403, FD_WRITE]),
            Some(0)
        );
        assert!(posted(&mut cpu).is_empty());
        assert_eq!(event_select(&mut cpu, &[b, handle, FD_WRITE]), Some(0));
        assert!(!take(&mut cpu, id));

        // 8d: the async select clears the record.
        let d = bound(&mut cpu, lo, 3103);
        assert_eq!(event_select(&mut cpu, &[d, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3103, b"d");
        assert!(take(&mut cpu, id));
        assert_eq!(async_select(&mut cpu, &[d, window, 0x404, 0]), Some(0));
        assert_eq!(enumerate(&mut cpu, d, handle).0, 0);

        // 8f: a second async select posts both again; an event select
        // after it gives FD_READ for the same datagram. An async select
        // after that posts the FD_READ still in the record again (10b).
        let f = bound(&mut cpu, lo, 3105);
        assert_eq!(
            async_select(&mut cpu, &[f, window, 0x405, FD_READ | FD_WRITE]),
            Some(0)
        );
        send_to(&mut cpu, s, lo, 3105, b"f");
        assert_eq!(posted(&mut cpu).len(), 2);
        assert_eq!(
            async_select(&mut cpu, &[f, window, 0x405, FD_READ | FD_WRITE]),
            Some(0)
        );
        assert_eq!(posted(&mut cpu).len(), 2);
        assert_eq!(event_select(&mut cpu, &[f, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, f, 0).0, FD_READ);
        send_to(&mut cpu, s, lo, 3105, b"ff");
        assert_eq!(
            async_select(&mut cpu, &[f, window, 0x405, FD_READ]),
            Some(0)
        );
        assert_eq!(posted(&mut cpu), vec![FD_READ]);
        assert_eq!(enumerate(&mut cpu, f, handle).0, FD_READ);
    }

    /// The cases the evidence pass asked about, as
    /// probe-winsock-eventselect's section 9 found them.
    #[test]
    fn event_select_follow_ups() {
        let (mut cpu, window, tid) = machine("winsock-event-select-follow-ups");
        let (handle, id) = event(&mut cpu, true);
        let lo = Ipv4Addr::LOCALHOST;
        let s = udp(&mut cpu);
        let posted = |cpu: &mut Cpu| {
            poll(cpu);
            let queue = &mut cpu.bus.win32.user.queue_mut(tid).posted;
            let lparams: Vec<u32> = queue.iter().map(|m| m.lparam).collect();
            queue.clear();
            lparams
        };

        // 9a: a datagram that came under events 0 gets its FD_READ at
        // the next select, though one before it had one.
        let a = bound(&mut cpu, lo, 3200);
        assert_eq!(event_select(&mut cpu, &[a, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3200, b"a");
        assert_eq!(enumerate(&mut cpu, a, handle).0, FD_READ);
        assert_eq!(event_select(&mut cpu, &[a, handle, 0]), Some(0));
        send_to(&mut cpu, s, lo, 3200, b"aa");
        assert_eq!(event_select(&mut cpu, &[a, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, a, handle).0, FD_READ);

        // 9b: an async select after an event select posts no FD_READ
        // for a datagram that had one.
        let b = bound(&mut cpu, lo, 3201);
        assert_eq!(event_select(&mut cpu, &[b, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3201, b"b");
        assert_eq!(enumerate(&mut cpu, b, handle).0, FD_READ);
        let args = [b, window, 0x406, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert!(posted(&mut cpu).is_empty());
        assert_eq!(enumerate(&mut cpu, b, handle).0, 0);

        // 9c: an event select gives FD_WRITE after an async select
        // posted it.
        let c = bound(&mut cpu, lo, 3202);
        let args = [c, window, 0x407, FD_READ | FD_WRITE];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);
        assert_eq!(event_select(&mut cpu, &[c, handle, FD_WRITE]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, c, handle).0, FD_WRITE);

        // 9g: events 0 clears the record, and the socket stays
        // nonblocking (9m).
        let g = bound(&mut cpu, lo, 3203);
        assert_eq!(event_select(&mut cpu, &[g, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3203, b"g");
        assert_eq!(event_select(&mut cpu, &[g, handle, 0]), Some(0));
        assert_eq!(enumerate(&mut cpu, g, handle).0, 0);
        assert_eq!(recv(&mut cpu, &[g, DATA, 16, 0]), Some(1));
        assert_eq!(recv(&mut cpu, &[g, DATA, 16, 0]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEWOULDBLOCK);

        // 9h: an async-selected socket posts FD_READ again for a
        // datagram that comes after the enum, with no recv.
        let h = bound(&mut cpu, lo, 3204);
        let args = [h, window, 0x408, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        send_to(&mut cpu, s, lo, 3204, b"h");
        assert_eq!(posted(&mut cpu), vec![FD_READ]);
        assert_eq!(enumerate(&mut cpu, h, handle).0, FD_READ);
        send_to(&mut cpu, s, lo, 3204, b"hh");
        assert_eq!(posted(&mut cpu), vec![FD_READ]);

        // 9i, 10g: an async select with window 0, or a handle that
        // isn't a window, fails, even of no events.
        assert_eq!(async_select(&mut cpu, &[h, 0, 0, 0]), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEINVAL);
        let args = [h, 0x1234, 0x408, 0];
        assert_eq!(async_select(&mut cpu, &args), Some(SOCKET_ERROR));
        assert_eq!(error(&mut cpu), WSAEINVAL);
    }

    /// What a select gives again from the record, as
    /// probe-winsock-eventselect's section 10 found it.
    #[test]
    fn a_select_gives_the_record_again() {
        let (mut cpu, window, tid) = machine("winsock-event-select-record");
        let (handle, id) = event(&mut cpu, true);
        let lo = Ipv4Addr::LOCALHOST;
        let s = udp(&mut cpu);
        let posted = |cpu: &mut Cpu| {
            poll(cpu);
            let queue = &mut cpu.bus.win32.user.queue_mut(tid).posted;
            let lparams: Vec<u32> = queue.iter().map(|m| m.lparam).collect();
            queue.clear();
            lparams
        };

        // 10a: after the enum and events 0, async selects post nothing.
        let a = bound(&mut cpu, lo, 3300);
        assert_eq!(event_select(&mut cpu, &[a, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3300, b"a");
        assert_eq!(enumerate(&mut cpu, a, handle).0, FD_READ);
        assert_eq!(event_select(&mut cpu, &[a, handle, 0]), Some(0));
        let args = [a, window, 0x410, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert!(posted(&mut cpu).is_empty());
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert!(posted(&mut cpu).is_empty());

        // 10c: a recv that empties the queue takes FD_READ out of the
        // record.
        let c = bound(&mut cpu, lo, 3301);
        assert_eq!(event_select(&mut cpu, &[c, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3301, b"c");
        assert_eq!(recv(&mut cpu, &[c, DATA, 16, 0]), Some(1));
        assert_eq!(enumerate(&mut cpu, c, handle).0, 0);

        // 10d: the same select again sets the event for what is
        // recorded; after the enum and events 0, nothing.
        let d = bound(&mut cpu, lo, 3302);
        assert_eq!(event_select(&mut cpu, &[d, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3302, b"d");
        assert!(take(&mut cpu, id));
        send_to(&mut cpu, s, lo, 3302, b"dd");
        assert!(!take(&mut cpu, id));
        assert_eq!(event_select(&mut cpu, &[d, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, d, handle).0, FD_READ);
        assert_eq!(event_select(&mut cpu, &[d, handle, 0]), Some(0));
        assert_eq!(event_select(&mut cpu, &[d, handle, FD_READ]), Some(0));
        assert!(!take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, d, handle).0, 0);

        // 10e: a select keeps only what it asks for in the record.
        let e = bound(&mut cpu, lo, 3303);
        let args = [e, handle, FD_READ | FD_WRITE];
        assert_eq!(event_select(&mut cpu, &args), Some(0));
        send_to(&mut cpu, s, lo, 3303, b"e");
        assert_eq!(event_select(&mut cpu, &[e, handle, FD_READ]), Some(0));
        assert_eq!(enumerate(&mut cpu, e, handle).0, FD_READ);

        // 10h: the FD_WRITE an event select gave and no enum cleared is
        // posted at each async select.
        let h = bound(&mut cpu, lo, 3304);
        assert_eq!(event_select(&mut cpu, &[h, handle, FD_WRITE]), Some(0));
        let args = [h, window, 0x411, FD_WRITE];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);

        // 10j: what an async select posts is recorded, FD_WRITE too.
        let j = bound(&mut cpu, lo, 3305);
        let args = [j, window, 0x412, FD_WRITE];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);
        assert_eq!(enumerate(&mut cpu, j, handle).0, FD_WRITE);

        // 10k: a datagram that came while only FD_WRITE was selected
        // gets FD_READ at the async select that asks for it.
        let k = bound(&mut cpu, lo, 3306);
        assert_eq!(event_select(&mut cpu, &[k, handle, FD_WRITE]), Some(0));
        send_to(&mut cpu, s, lo, 3306, b"k");
        let args = [k, window, 0x413, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_READ]);

        // 11a: a second datagram while FD_READ is recorded gets nothing
        // after the enum, but events 0 only hides the record (12a).
        let a = bound(&mut cpu, lo, 3307);
        assert_eq!(event_select(&mut cpu, &[a, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3307, b"a");
        send_to(&mut cpu, s, lo, 3307, b"aa");
        assert_eq!(enumerate(&mut cpu, a, handle).0, FD_READ);
        assert_eq!(event_select(&mut cpu, &[a, handle, FD_READ]), Some(0));
        assert!(!take(&mut cpu, id));
        let b = bound(&mut cpu, lo, 3308);
        assert_eq!(event_select(&mut cpu, &[b, handle, FD_READ]), Some(0));
        send_to(&mut cpu, s, lo, 3308, b"b");
        send_to(&mut cpu, s, lo, 3308, b"bb");
        assert_eq!(event_select(&mut cpu, &[b, handle, 0]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(event_select(&mut cpu, &[b, handle, FD_READ]), Some(0));
        assert!(take(&mut cpu, id));

        // 11b: FD_WRITE that an async select posted and the enum
        // cleared isn't given again.
        let w = bound(&mut cpu, lo, 3309);
        let args = [w, window, 0x415, FD_WRITE];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);
        assert_eq!(enumerate(&mut cpu, w, handle).0, FD_WRITE);
        assert_eq!(event_select(&mut cpu, &[w, handle, FD_WRITE]), Some(0));
        assert!(!take(&mut cpu, id));

        // 12c: FD_WRITE hidden by events 0 is given again.
        let c = bound(&mut cpu, lo, 3311);
        assert_eq!(event_select(&mut cpu, &[c, handle, FD_WRITE]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(event_select(&mut cpu, &[c, handle, 0]), Some(0));
        assert_eq!(event_select(&mut cpu, &[c, handle, FD_WRITE]), Some(0));
        assert!(take(&mut cpu, id));
        assert_eq!(enumerate(&mut cpu, c, handle).0, FD_WRITE);

        // 12e: a select gives a hidden FD_READ once, though a recv
        // reenabled it.
        let r = bound(&mut cpu, lo, 3312);
        let args = [r, window, 0x418, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        send_to(&mut cpu, s, lo, 3312, b"r");
        send_to(&mut cpu, s, lo, 3312, b"rr");
        assert_eq!(posted(&mut cpu), vec![FD_READ]);
        assert_eq!(event_select(&mut cpu, &[r, handle, 0]), Some(0));
        assert_eq!(recv(&mut cpu, &[r, DATA, 16, 0]), Some(1));
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_READ]);

        // 11f: what the enum doesn't give stays for a later select.
        let f = bound(&mut cpu, lo, 3310);
        let args = [f, handle, FD_READ | FD_WRITE];
        assert_eq!(event_select(&mut cpu, &args), Some(0));
        send_to(&mut cpu, s, lo, 3310, b"f");
        let args = [f, window, 0x416, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_READ]);
        assert_eq!(enumerate(&mut cpu, f, handle).0, FD_READ);
        assert_eq!(event_select(&mut cpu, &[f, handle, FD_WRITE]), Some(0));
        assert!(take(&mut cpu, id));
    }

    /// A socket of a state saved before `EVENT_SELECT_SAVED` keeps what
    /// its WSAAsyncSelect posted: a second datagram with no recv posts
    /// nothing (probe-winsock-udp, 16).
    #[test]
    fn an_older_state_keeps_what_was_posted() {
        let (mut cpu, window, tid) = machine("winsock-event-select-old-state");
        let lo = Ipv4Addr::LOCALHOST;
        let s = udp(&mut cpu);
        let posted = |cpu: &mut Cpu| {
            poll(cpu);
            let queue = &mut cpu.bus.win32.user.queue_mut(tid).posted;
            let lparams: Vec<u32> = queue.iter().map(|m| m.lparam).collect();
            queue.clear();
            lparams
        };
        let a = bound(&mut cpu, lo, 3400);
        let args = [a, window, 0x414, FD_READ];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        send_to(&mut cpu, s, lo, 3400, b"a");
        assert_eq!(posted(&mut cpu), vec![FD_READ]);
        let socket = sockets(&mut cpu).list.get_mut(&a).unwrap();
        *socket.events = EventSelect::default();
        send_to(&mut cpu, s, lo, 3400, b"aa");
        assert!(posted(&mut cpu).is_empty());

        // A socket that an older state never selected still gets its
        // FD_WRITE at the first select (2a).
        let b = bound(&mut cpu, lo, 3401);
        let socket = sockets(&mut cpu).list.get_mut(&b).unwrap();
        *socket.events = EventSelect::default();
        socket.select.armed = 0;
        let args = [b, window, 0x417, FD_WRITE];
        assert_eq!(async_select(&mut cpu, &args), Some(0));
        assert_eq!(posted(&mut cpu), vec![FD_WRITE]);
    }

    const OUT: u32 = 0x80b00;
    const BYTES: u32 = 0x80c00;
    const FLAGS: u32 = 0x80c10;
    const OVERLAPPED: u32 = 0x80c20;

    /// WSAIoctl with `input`, and `room` bytes of output filled with ABh:
    /// what it returns, the last error and the count, with the output's
    /// DWORDs.
    fn wsa(
        cpu: &mut Cpu,
        id: u32,
        code: u32,
        input: &[u8],
        room: u32,
        call: u32,
    ) -> ((u32, u32, u32), Vec<u32>) {
        set_error(cpu, 0);
        cpu.bus.guest_write_bytes(DATA, input);
        cpu.bus.guest_fill(OUT, 0x100, 0xAB);
        cpu.bus.guest_write_32(BYTES, 0xABAB_ABAB);
        let (input_at, len) = (if input.is_empty() { 0 } else { DATA }, input.len() as u32);
        let out = if room == 0 { 0 } else { OUT };
        let args = [id, code, input_at, len, out, room, BYTES, call, 0];
        let ret = wsa_ioctl(cpu, &args).unwrap();
        let words = (0..room / 4).map(|i| cpu.bus.guest_read_32(OUT + i * 4));
        let words = words.collect();
        let count = cpu.bus.guest_read_32(BYTES);
        ((ret, error(cpu), count), words)
    }

    fn sockaddr(a: u8, b: u8, c: u8, d: u8) -> [u8; 16] {
        let mut bytes = [0; 16];
        bytes[0] = 2;
        bytes[4..8].copy_from_slice(&[a, b, c, d]);
        bytes
    }

    const SIOCATMARK: u32 = 0x4004_7307;
    const INTERFACE_LIST: u32 = 0x4004_747F;
    const ADDRESS_LIST_QUERY: u32 = 0x4800_0016;
    const ADDRESS_LIST_CHANGE: u32 = 0x2800_0017;
    const ROUTING_QUERY: u32 = 0xC800_0014;
    const FAILED: u32 = SOCKET_ERROR;

    /// What WSAIoctl answers on Windows 98 SE for codes, sizes and
    /// pointers (probe-wsaioctl, 1 to 3 and 6). Need for Speed
    /// Underground 2 doesn't start without the function.
    #[test]
    fn wsa_ioctl_answers_codes_as_windows_98() {
        let (mut cpu, _, _) = machine("winsock-ioctl-codes");
        let cpu = &mut cpu;
        let one = 1u32.to_le_bytes();
        let none = 0xABAB_ABAB;
        let (lo, s) = (Ipv4Addr::LOCALHOST, udp(cpu));
        assert_eq!(wsa(cpu, 0x1234, 0, &one, 4, 0).0, (FAILED, WSAENOTSOCK, none));
        assert_eq!(wsa(cpu, s, 0x1234_5678, &one, 4, 0).0, (FAILED, WSAEINVAL, 0));
        assert_eq!(wsa(cpu, s, SIOCATMARK, &[], 4, 0).0, (FAILED, WSAEINVAL, 0));
        assert_eq!(wsa(cpu, s, SIOCATMARK, &[], 0, 0).0, (FAILED, WSAEFAULT, 0));
        // SIO_GET_QOS, SIO_MULTIPOINT_LOOPBACK, and SIO_MULTICAST_SCOPE
        // before and after the socket is bound.
        assert_eq!(wsa(cpu, s, 0xC800_0007, &one, 4, 0).0, (FAILED, WSAEOPNOTSUPP, 0));
        assert_eq!(wsa(cpu, s, 0x8800_0009, &one, 0, 0).0, (FAILED, WSAENOPROTOOPT, 0));
        assert_eq!(wsa(cpu, s, 0x8800_000A, &one, 0, 0).0, (FAILED, WSAEINVAL, 0));
        let b = bound(cpu, lo, 3500);
        assert_eq!(wsa(cpu, b, 0x8800_000A, &one, 0, 0).0, (0, 0, 0));

        assert_eq!(wsa(cpu, b, FIONBIO, &one, 0, 0).0, (0, 0, 0));
        assert!(owned(cpu, b).unwrap().nonblocking);
        assert_eq!(wsa(cpu, b, FIONBIO, &one[..2], 0, 0).0, (FAILED, WSAEFAULT, 0));
        // A null pointer with a size leaves the count alone.
        let args = [b, FIONBIO, 0, 4, 0, 0, BYTES, 0, 0];
        cpu.bus.guest_write_32(BYTES, none);
        assert_eq!(wsa_ioctl(cpu, &args), Some(FAILED));
        assert_eq!((error(cpu), cpu.bus.guest_read_32(BYTES)), (WSAEFAULT, none));

        assert_eq!(wsa(cpu, b, FIONREAD, &[], 4, 0), ((0, 0, 4), vec![0]));
        send_to(cpu, s, lo, 3500, b"0123456789");
        send_to(cpu, s, lo, 3500, b"abc");
        assert_eq!(wsa(cpu, b, FIONREAD, &[], 8, 0), ((0, 0, 4), vec![10, none]));
        assert_eq!(wsa(cpu, b, FIONREAD, &[], 2, 0).0, (FAILED, WSAEFAULT, 0));
    }

    /// The machine's interfaces, addresses and routes (probe-wsaioctl, 4),
    /// with a network card's address and on a machine that never had one.
    #[test]
    fn wsa_ioctl_lists_interfaces_as_windows_98() {
        let (mut cpu, _, _) = machine("winsock-ioctl-lists");
        let cpu = &mut cpu;
        let s = udp(cpu);
        let own = u32::from_le_bytes([10, 11, 12, 13]);
        let (at, list) = wsa(cpu, s, INTERFACE_LIST, &[], 228, 0);
        assert_eq!(at, (0, 0, 228));
        let entry = |list: &[u32], n: usize| [0, 2, 8, 14].map(|i| list[n * 19 + i]);
        assert_eq!(entry(&list, 0), [0x13, own, u32::MAX, 0xFF]);
        assert_eq!(entry(&list, 1), [0x13, 0, u32::MAX, 0]);
        assert_eq!(entry(&list, 2), [0x17, 0x0100_007F, u32::MAX, 0xFF]);
        assert_eq!(wsa(cpu, s, INTERFACE_LIST, &[], 76, 0).0, (0, 0, 76));
        assert_eq!(wsa(cpu, s, INTERFACE_LIST, &[], 152, 0).0, (0, 26, 152));
        assert_eq!(wsa(cpu, s, INTERFACE_LIST, &[], 0, 0).0, (0, 0, 0));

        let (at, list) = wsa(cpu, s, ADDRESS_LIST_QUERY, &[], 32, 0);
        assert_eq!(at, (0, 0, 28));
        assert_eq!(list, [1, OUT + 16, 16, 0xABAB_ABAB, 2, own, 0, 0]);
        let short = wsa(cpu, s, ADDRESS_LIST_QUERY, &[], 24, 0).0;
        assert_eq!(short, (FAILED, WSAEFAULT, 28));

        let route = |cpu: &mut Cpu, to: [u8; 16]| {
            let (at, out) = wsa(cpu, s, ROUTING_QUERY, &to, 16, 0);
            (at, out[1])
        };
        let done = (0, 0, 16);
        assert_eq!(route(cpu, sockaddr(127, 0, 0, 1)), (done, 0x0100_007F));
        assert_eq!(route(cpu, sockaddr(10, 11, 12, 13)), (done, 0x0100_007F));
        assert_eq!(route(cpu, sockaddr(10, 1, 2, 3)), (done, own));
        assert_eq!(route(cpu, sockaddr(224, 0, 0, 1)), (done, own));
        // No gateway leads out of the LAN room.
        let unreachable = route(cpu, sockaddr(192, 0, 2, 1)).0;
        assert_eq!(unreachable, (FAILED, WSAENETUNREACH, 0));
        assert_eq!(route(cpu, sockaddr(255, 255, 255, 255)), (done, 0));
        let mut ipx = sockaddr(10, 1, 2, 3);
        ipx[0] = 5;
        assert_eq!(route(cpu, ipx).0, (FAILED, WSAEAFNOSUPPORT, 0));
        let short = wsa(cpu, s, ROUTING_QUERY, &ipx[..8], 16, 0).0;
        assert_eq!(short, (FAILED, WSAEFAULT, 0));

        cpu.bus.net.winsock = None;
        sockets(cpu).address = 0;
        let (at, list) = wsa(cpu, s, INTERFACE_LIST, &[], 228, 0);
        assert_eq!((at, list[0], list[19]), ((0, 0, 152), 0x13, 0x17));
        let (at, list) = wsa(cpu, s, ADDRESS_LIST_QUERY, &[], 8, 0);
        assert_eq!((at, list[0]), ((0, 0, 4), 0));
        let to = sockaddr(10, 1, 2, 3);
        let no_route = wsa(cpu, s, ROUTING_QUERY, &to, 16, 0).0;
        assert_eq!(no_route, (FAILED, WSAENETUNREACH, 0));
    }

    /// Overlapped calls (probe-wsaioctl, 5): one done at once sets its
    /// event, a failed one stays pending, and a wait for a change of the
    /// addresses ends when they change or as cancelled with its socket.
    #[test]
    fn wsa_ioctl_overlapped_as_windows_98() {
        let (mut cpu, _, _) = machine("winsock-ioctl-overlapped");
        let cpu = &mut cpu;
        // The OVERLAPPED is written through its process's page tables:
        // the first megabyte as it is.
        let (directory, table) = (0x9_0000u32, 0x9_1000);
        cpu.bus.write_32(directory as usize, table | 7);
        for page in 0..256 {
            cpu.bus.write_32((table + 4 * page) as usize, page << 12 | 7);
        }
        cpu.bus.win32.processes[0].memory.cr3 = directory;
        let s = udp(cpu);
        let (handle, id) = event(cpu, true);
        cpu.bus.guest_write_32(OVERLAPPED + 16, handle);
        let state = |cpu: &mut Cpu| {
            let status = cpu.bus.guest_read_32(OVERLAPPED);
            (status, cpu.bus.guest_read_32(OVERLAPPED + 4), take(cpu, id))
        };
        assert_eq!(wsa(cpu, s, FIONREAD, &[], 4, OVERLAPPED).0, (0, 0, 4));
        assert_eq!(state(cpu), (0, 4, true));
        let bad = wsa(cpu, s, 0x1234_5678, &[], 4, OVERLAPPED).0;
        assert_eq!(bad, (FAILED, WSAEINVAL, 0));
        assert_eq!(state(cpu), (0x103, 0, false));

        let pending = (FAILED, 997, 0);
        let wait = |cpu: &mut Cpu, s| wsa(cpu, s, ADDRESS_LIST_CHANGE, &[], 0, OVERLAPPED).0;
        assert_eq!(wait(cpu, s), pending);
        poll(cpu);
        assert_eq!(state(cpu), (0x103, 0, false));
        cpu.bus.net.winsock = Some(Lan::new(Mac([2, 0, 0, 11, 12, 14])));
        poll(cpu);
        assert_eq!(state(cpu), (0, 0, true));

        assert_eq!(wait(cpu, s), pending);
        assert_eq!(close(cpu, &[s]), Some(0));
        assert_eq!(state(cpu), (0x3E3, 0, true));

        // The thread's end and the last WSACleanup end such a call too.
        let s = udp(cpu);
        let result = |cpu: &mut Cpu, s| {
            cpu.bus.guest_write_32(BYTES, 0xABAB_ABAB);
            let ok = wsa_get_overlapped_result(cpu, &[s, OVERLAPPED, BYTES, 0, FLAGS]);
            (ok, error(cpu), cpu.bus.guest_read_32(BYTES))
        };
        set_error(cpu, 0);
        assert_eq!(result(cpu, 0x1234), (Some(0), WSAENOTSOCK, 0xABAB_ABAB));
        assert_eq!(wait(cpu, s), pending);
        assert_eq!(result(cpu, s), (Some(0), 996, 0));
        let tid = current_tid(cpu);
        thread_ended(cpu, tid);
        assert_eq!(state(cpu), (0x3E3, 0, true));
        set_error(cpu, 0);
        assert_eq!(result(cpu, s), (Some(1), 0, 0));
        assert_eq!(wait(cpu, s), pending);
        // One that waits goes by the event, and needs one.
        let waits = [s, OVERLAPPED, BYTES, 1, FLAGS];
        assert_eq!(wsa_get_overlapped_result(cpu, &waits), None);
        crate::win32::winmm::callback::set_event(cpu, id);
        assert_eq!(wsa_get_overlapped_result(cpu, &waits), Some(1));
        assert!(take(cpu, id));
        // It resets an event that resets itself, so the next one waits.
        let (auto, auto_id) = event(cpu, false);
        cpu.bus.guest_write_32(OVERLAPPED + 16, auto);
        crate::win32::winmm::callback::set_event(cpu, auto_id);
        assert_eq!(wsa_get_overlapped_result(cpu, &waits), Some(1));
        assert_eq!(wsa_get_overlapped_result(cpu, &waits), None);
        cpu.bus.guest_write_32(OVERLAPPED + 16, 0);
        assert_eq!(wsa_get_overlapped_result(cpu, &waits), Some(0));
        assert_eq!(error(cpu), 6);
        cpu.bus.guest_write_32(OVERLAPPED + 16, handle);
        let owner = crate::win32::process(cpu).id;
        process_ended(cpu, owner);
        assert_eq!(state(cpu), (0x3E3, 0, true));

        let s = udp(cpu);
        assert_eq!(ioctl::set_nonblocking(cpu, s, true), Ok(()));
        let at_once = wsa(cpu, s, ADDRESS_LIST_CHANGE, &[], 0, 0).0;
        assert_eq!(at_once, (FAILED, WSAEWOULDBLOCK, 0));
    }

    /// A call that a thread blocks in goes on when its socket is made
    /// nonblocking, and nothing of it is left for the thread's next calls
    /// once it or the thread ended.
    #[test]
    fn wsa_ioctl_blocked_leaves_nothing_behind() {
        let (mut cpu, _, _) = machine("winsock-ioctl-blocked");
        let cpu = &mut cpu;
        let s = udp(cpu);
        let args = [s, ADDRESS_LIST_CHANGE, 0, 0, 0, 0, BYTES, 0, 0];
        assert_eq!(wsa_ioctl(cpu, &args), None);
        assert_eq!(ioctl::set_nonblocking(cpu, s, true), Ok(()));
        assert_eq!(wsa_ioctl(cpu, &args), None);
        cpu.bus.net.winsock = Some(Lan::new(Mac([2, 0, 0, 11, 12, 14])));
        assert_eq!(wsa_ioctl(cpu, &args), Some(0));
        assert_eq!(wsa_ioctl(cpu, &args), Some(SOCKET_ERROR));
        assert_eq!(wsa(cpu, s, FIONREAD, &[], 4, 0), ((0, 0, 4), vec![0]));

        assert_eq!(ioctl::set_nonblocking(cpu, s, false), Ok(()));
        assert_eq!(wsa_ioctl(cpu, &args), None);
        let tid = current_tid(cpu);
        thread_ended(cpu, tid);
        assert_eq!(wsa(cpu, s, FIONREAD, &[], 4, 0), ((0, 0, 4), vec![0]));
    }
}
