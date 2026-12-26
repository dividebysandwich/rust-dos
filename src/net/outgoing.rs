//! What a program in the machine sends to the host's network: the network
//! card's connections and UDP packets through the router (`nat`), and the
//! modem's calls (`serial`). Every TCP connection is opened here, and every
//! UDP packet's address is asked about here. The LAN rooms' relay is
//! reached apart from this, on this computer too (`tunnel`): two rust-dos
//! on one computer meet there. LAN JOIN and LAN LIST take its address from
//! a program too, but what they send is the relay's own protocol.
//!
//! This computer's own addresses are refused: what listens there (a web
//! server for development, a database, another program's control port)
//! often takes no password, as nothing but the user's programs reaches it.
//! `hostaccess` in the user's own configuration allows them
//! (`config::host_code`), and a number in the phonebook there is allowed
//! for the call that dials it. rust-dos's debug servers stay refused.
//!
//! An address is judged by itself, never by the name that led to it, and
//! again by what the connection has at its two ends once it is made.

use std::collections::HashSet;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

/// Gives the ports of the debug servers that run on this computer.
type Ports = Box<dyn Fn() -> Vec<u16> + Send + Sync>;

static DEBUG_SERVERS: RwLock<Option<Ports>> = RwLock::new(None);

/// Keep the machine from the debug servers whose ports `ports` gives. It
/// is asked at each connection to this computer, as others come and go.
pub fn keep_from_debug_servers(ports: impl Fn() -> Vec<u16> + Send + Sync + 'static) {
    *DEBUG_SERVERS.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(ports));
}

/// Why an address of this computer was refused, for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// `hostaccess` is off.
    Host(u16),
    /// A debug server, whatever `hostaccess` says.
    DebugServer(u16),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refused::Host(port) => write!(
                f,
                "A program tried to reach this computer at port {port}. \
                 hostaccess=true in [network] of your own configuration allows it"
            ),
            Refused::DebugServer(port) => write!(
                f,
                "A program tried to reach rust-dos's debug server at port {port}. \
                 No setting allows that"
            ),
        }
    }
}

impl std::error::Error for Refused {}

/// The refusal in `error`, if it is one of `connect`'s.
pub fn refusal(error: &io::Error) -> Option<Refused> {
    error.get_ref()?.downcast_ref().copied()
}

/// Whether the user lets the machine reach this computer's own addresses.
pub fn host_access() -> bool {
    crate::config::host_access()
}

/// Open a TCP connection for the machine to the first of `addresses` that
/// takes one. Those of this computer are passed over unless `host_access`.
pub async fn connect(
    addresses: impl IntoIterator<Item = SocketAddr>,
    host_access: bool,
) -> io::Result<TcpStream> {
    let mut failed = io::Error::new(io::ErrorKind::NotFound, "the name has no address");
    for address in addresses {
        match whose(address) {
            Whose::ThisComputers if !host_access => {
                failed = io::Error::other(Refused::Host(address.port()));
                continue;
            }
            // No connection is made to many computers (RFC 1122, 4.2.3.10).
            Whose::Everyones => {
                failed = io::ErrorKind::AddrNotAvailable.into();
                continue;
            }
            _ => {}
        }
        let stream = match TcpStream::connect(address).await {
            Ok(stream) => stream,
            Err(e) => {
                failed = e;
                continue;
            }
        };
        let (own, peer) = (stream.local_addr()?, stream.peer_addr()?);
        if own.ip() != peer.ip() && !is_this_host(peer) {
            return Ok(stream);
        }
        let refused = if is_debug_port(peer.port()) {
            Refused::DebugServer(peer.port())
        } else if !host_access {
            Refused::Host(peer.port())
        } else {
            return Ok(stream);
        };
        failed = io::Error::other(refused);
    }
    Err(failed)
}

fn is_debug_port(port: u16) -> bool {
    let servers = DEBUG_SERVERS.read().unwrap_or_else(|e| e.into_inner());
    servers
        .as_ref()
        .is_some_and(|ports| ports().contains(&port))
}

/// What is known of this computer's addresses.
#[derive(Default)]
struct Interfaces {
    own: HashSet<IpAddr>,
    /// Those of its networks that reach every computer there, itself
    /// among them.
    broadcast: HashSet<IpAddr>,
    /// Those asked about that are other computers'.
    others: HashSet<IpAddr>,
}

impl Interfaces {
    fn list() -> io::Result<Self> {
        let mut found = Self::default();
        for interface in if_addrs::get_if_addrs()? {
            found.own.insert(interface.ip());
            if let if_addrs::IfAddr::V4(v4) = interface.addr {
                // The system's own answer can be a tunnel's other end.
                let broadcast = broadcast(v4.ip, v4.netmask);
                found.broadcast.extend(broadcast.map(IpAddr::from));
            }
        }
        Ok(found)
    }
}

/// The address that reaches every computer of the network of `ip`. One of
/// two addresses (RFC 3021) or one has none.
fn broadcast(ip: Ipv4Addr, netmask: Ipv4Addr) -> Option<Ipv4Addr> {
    let host = !u32::from(netmask);
    (host > 1).then(|| Ipv4Addr::from(u32::from(ip) | host))
}

/// How long the list of interfaces and the other computers' addresses are
/// good for: a program can send many packets, and a network comes and
/// goes while it runs.
const LISTED: Duration = Duration::from_secs(2);
/// How many other computers' addresses are kept.
const OTHERS: usize = 1024;

/// Whose an address is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    ThisComputers,
    /// All computers of one of its networks, this one among them.
    Everyones,
    Anothers,
}

/// Whose the address `to` is. If the system doesn't say, it counts as
/// this computer's.
fn whose(to: SocketAddr) -> Whose {
    static KNOWN: Mutex<Option<(Instant, Interfaces)>> = Mutex::new(None);
    let ip = to.ip().to_canonical();
    if ip.is_loopback() || ip.is_unspecified() {
        return Whose::ThisComputers;
    }
    // Linux lets a socket have these.
    if ip.is_multicast() || ip == IpAddr::V4(Ipv4Addr::BROADCAST) {
        return Whose::Everyones;
    }
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if known.as_ref().is_none_or(|(at, _)| at.elapsed() > LISTED) {
        *known = Interfaces::list().ok().map(|list| (Instant::now(), list));
    }
    let Some((_, list)) = known.as_mut() else {
        return Whose::ThisComputers;
    };
    if list.others.contains(&ip) {
        return Whose::Anothers;
    }
    if list.broadcast.contains(&ip) {
        return Whose::Everyones;
    }
    if list.own.contains(&ip) || can_be_bound(to) {
        return Whose::ThisComputers;
    }
    if list.others.len() < OTHERS {
        list.others.insert(ip);
    }
    Whose::Anothers
}

fn is_this_host(to: SocketAddr) -> bool {
    whose(to) == Whose::ThisComputers
}

/// Whether a socket can have the address `to`, as it can one of this
/// computer's that no interface lists: those of a network that Linux's
/// loopback interface has, or an IPv6 address on its way out. True if the
/// system can't say, but not on one where a socket can have any address
/// (Linux's `ip_nonlocal_bind`), which says nothing.
fn can_be_bound(to: SocketAddr) -> bool {
    let bound = |mut to: SocketAddr| {
        to.set_port(0);
        // An IPv6 address without the interface it is for is invalid.
        !UdpSocket::bind(to).is_err_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::AddrNotAvailable | io::ErrorKind::InvalidInput
            ) || e.raw_os_error() == Some(NO_FAMILY)
        })
    };
    // Kept for documentation, so no computer has it.
    let nobodys: SocketAddr = match to {
        SocketAddr::V4(_) => (Ipv4Addr::new(192, 0, 2, 1), 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1), 0).into(),
    };
    bound(to) && UdpSocket::bind(nobodys).is_err()
}

/// The system's error for a kind of address it doesn't have, such as IPv6
/// where that is off (EAFNOSUPPORT).
const NO_FAMILY: i32 = if cfg!(windows) {
    10047
} else if cfg!(any(target_os = "linux", target_os = "android")) {
    97
} else {
    47
};

/// What becomes of a packet of the machine's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet {
    Goes,
    /// Nothing is answered to one for every computer of a network
    /// (RFC 1122, 3.2.2).
    Dropped,
    Refused(Refused),
}

/// Whether a packet of the machine's may go to `to`.
pub fn check_udp(to: SocketAddr) -> Packet {
    if host_access() {
        return Packet::Goes;
    }
    match whose(to) {
        Whose::Anothers => Packet::Goes,
        Whose::Everyones => Packet::Dropped,
        Whose::ThisComputers => Packet::Refused(Refused::Host(to.port())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::hub::Command;
    use crate::net::nat::{Action, Event, host::NatHost};
    use crate::net::serial::SerialCommand;
    use crate::net::serial::tcp::{TcpEvent, dial};
    use std::net::TcpListener;

    /// The address this computer has on its network, where there is one.
    /// Tests only ask about it: listening there can bring up a question of
    /// the firewall's.
    /// 192.0.2.1 is kept for documentation: nothing is sent to it.
    fn own_address(any: &str, far: &str) -> Option<IpAddr> {
        let socket = UdpSocket::bind(any).ok()?;
        socket.connect(far).ok()?;
        Some(socket.local_addr().ok()?.ip())
    }

    fn own_addresses() -> Vec<IpAddr> {
        let mut own: Vec<IpAddr> = vec!["127.0.0.1".parse().unwrap(), "127.3.2.1".parse().unwrap()];
        own.extend(own_address("0.0.0.0:0", "192.0.2.1:9"));
        own.push("::1".parse().unwrap());
        own.push("::ffff:127.0.0.1".parse().unwrap());
        own.extend(own_address("[::]:0", "[2001:db8::1]:9"));
        own
    }

    #[test]
    fn this_computer_is_known_by_each_of_its_addresses() {
        for ip in own_addresses() {
            assert!(is_this_host(SocketAddr::new(ip, 80)), "{ip}");
        }
        for far in ["192.0.2.1:80", "[2001:db8::1]:80"] {
            assert!(!is_this_host(far.parse().unwrap()), "{far}");
        }
    }

    /// A second address of an interface isn't one the system sends from,
    /// and a packet to a network's broadcast address comes back here.
    #[test]
    fn every_listed_address_and_broadcast_is_this_computers() {
        let list = Interfaces::list().unwrap();
        assert!(list.own.contains(&Ipv4Addr::LOCALHOST.into()));
        for &ip in &list.own {
            assert_eq!(whose(SocketAddr::new(ip, 80)), Whose::ThisComputers, "{ip}");
        }
        // The loopback network's is this computer's, as all of it is.
        for &ip in list.broadcast.iter().filter(|ip| !ip.is_loopback()) {
            assert_eq!(whose(SocketAddr::new(ip, 80)), Whose::Everyones, "{ip}");
        }
        for ip in ["255.255.255.255", "224.0.0.1", "ff02::1"] {
            assert_eq!(
                whose(SocketAddr::new(ip.parse().unwrap(), 80)),
                Whose::Everyones,
                "{ip}"
            );
        }
        let v4 = |ip: &str| ip.parse::<Ipv4Addr>().unwrap();
        let of = |ip, mask| broadcast(v4(ip), v4(mask));
        assert_eq!(of("10.1.2.3", "255.255.0.0"), Some(v4("10.1.255.255")));
        assert_eq!(
            of("10.0.0.0", "255.255.255.254"),
            None,
            "the other end of a link"
        );
        assert_eq!(of("10.0.0.1", "255.255.255.255"), None);
    }

    /// Nothing connects at this computer's own addresses, whatever leads to
    /// them, unless the user allows it. The debug server's port stays shut.
    #[test]
    fn this_computer_is_refused_unless_allowed() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let server = |ip: IpAddr| {
            let server = TcpListener::bind((ip, 0)).ok()?;
            server.set_nonblocking(true).unwrap();
            Some(server)
        };
        let reached = |server: &TcpListener| server.accept().is_ok();
        let error = |result: io::Result<TcpStream>| refusal(&result.unwrap_err());
        for ip in own_addresses() {
            let refused = Some(Refused::Host(80));
            let address = SocketAddr::new(ip, 80);
            assert_eq!(
                error(runtime.block_on(connect([address], false))),
                refused,
                "{ip}"
            );
            if !ip.to_canonical().is_loopback() {
                continue;
            }
            // No IPv6 here, or no second loopback address (macOS).
            let Some(server) = server(ip) else { continue };
            let address = server.local_addr().unwrap();
            let refused = Some(Refused::Host(address.port()));
            assert_eq!(
                error(runtime.block_on(connect([address], false))),
                refused,
                "{ip}"
            );
            assert!(!reached(&server), "{ip}");
            assert!(runtime.block_on(connect([address], true)).is_ok(), "{ip}");
            assert!(reached(&server), "{ip}");
        }
        // A name's several addresses: none of this computer's is taken.
        let local = server(Ipv4Addr::LOCALHOST.into()).unwrap();
        let address = local.local_addr().unwrap();
        let both = [
            address,
            SocketAddr::new(Ipv6Addr::LOCALHOST.into(), address.port()),
        ];
        assert!(error(runtime.block_on(connect(both, false))).is_some());
        assert!(!reached(&local));

        let debug = server(Ipv4Addr::LOCALHOST.into()).unwrap();
        let debug = debug.local_addr().unwrap();
        keep_from_debug_servers(move || vec![debug.port()]);
        let refused = Some(Refused::DebugServer(debug.port()));
        assert_eq!(error(runtime.block_on(connect([debug], true))), refused);
    }

    /// A TCP and a UDP socket on one port of 127.0.0.1. The port that TCP
    /// gets can be taken or reserved for UDP, so it tries others then.
    fn tcp_and_udp() -> (TcpListener, UdpSocket) {
        let mut tried = Vec::new();
        loop {
            let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
            match UdpSocket::bind(tcp.local_addr().unwrap()) {
                Ok(udp) => return (tcp, udp),
                Err(e) => assert!(tried.len() < 50, "no port for both: {e}"),
            }
            // Held until the end, so that no try gets the same port again.
            tried.push(tcp);
        }
    }

    /// The router's connections and packets and the modem's calls come here.
    #[test]
    #[cfg_attr(
        feature = "skip-host-network-tests",
        ignore = "binds a socket on all interfaces"
    )]
    fn the_card_and_the_modem_are_refused() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (server, listener) = tcp_and_udp();
            server.set_nonblocking(true).unwrap();
            listener.set_nonblocking(true).unwrap();
            let to = server.local_addr().unwrap();
            let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
            let mut next = async || events.recv().await.unwrap();
            let told =
                |command| matches!(command, Command::Refused(Refused::Host(p)) if p == to.port());

            let mut router = NatHost::new(tx.downgrade());
            router.run(Action::Connect { flow: 1, to });
            assert!(told(next().await), "the player is told");
            assert!(matches!(
                next().await,
                Command::Nat(Event::ConnectFailed { flow: 1 })
            ));
            router.run(Action::UdpOpen { id: 2 });
            router.run(Action::UdpSend {
                id: 2,
                to,
                data: vec![1],
                head: vec![0; 28],
            });
            assert!(told(next().await), "the player is told");
            assert!(matches!(
                next().await,
                Command::Nat(Event::UdpRefused { .. })
            ));
            for name in ["localhost", "127.0.0.1"] {
                let _call = dial(3, format!("{name}:{}", to.port()), false, tx.downgrade());
                assert!(told(next().await), "{name}: the player is told");
                let failed = next().await;
                let Command::Serial(SerialCommand::Tcp(TcpEvent::Failed { id: 3, .. })) = failed
                else {
                    panic!("{name}: the call went on")
                };
            }
            assert!(server.accept().is_err(), "no connection came");
            assert!(listener.recv_from(&mut [0]).is_err(), "no packet came");

            // A number in the user's own phonebook.
            let _call = dial(4, to.to_string(), true, tx.downgrade());
            let through = next().await;
            assert!(matches!(
                through,
                Command::Serial(SerialCommand::Tcp(TcpEvent::Connected { id: 4 }))
            ));
            assert!(server.accept().is_ok());
        });
    }
}
