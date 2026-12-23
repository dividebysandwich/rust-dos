//! WSOCK32.DLL: Winsock datagrams and unconnected stream handles.
//! Lookups resolve the local machine and dotted addresses without
//! calling the host's network services. The built-in Windows
//! interface reaches peers only through the emulator's switch.
//! The byte order functions, inet_addr and inet_ntoa work. Programs
//! import the functions by their ordinals, which are Windows 95's.

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub(super) mod udp;

pub static DLL: Dll = Dll {
    name: "WSOCK32.DLL",
    base: 0xBFCC_0000,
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
    stdcall("accept", 1, 3, not_socket),
    stdcall("bind", 2, 3, udp::bind),
    stdcall("closesocket", 3, 1, udp::close),
    stdcall("connect", 4, 3, udp::connect),
    stdcall("getpeername", 5, 3, udp::getpeername),
    stdcall("getsockname", 6, 3, udp::getsockname),
    stdcall("getsockopt", 7, 5, udp::getsockopt),
    stdcall("htonl", 8, 1, swap32),
    stdcall("htons", 9, 1, swap16),
    stdcall("inet_addr", 10, 1, inet_addr),
    stdcall("inet_ntoa", 11, 1, inet_ntoa),
    stdcall("ioctlsocket", 12, 3, udp::ioctl),
    stdcall("listen", 13, 2, not_socket),
    stdcall("ntohl", 14, 1, swap32),
    stdcall("ntohs", 15, 1, swap16),
    stdcall("recv", 16, 4, udp::recv),
    stdcall("recvfrom", 17, 6, udp::recvfrom),
    stdcall("select", 18, 5, udp::select),
    stdcall("send", 19, 4, udp::send),
    stdcall("sendto", 20, 6, udp::sendto),
    stdcall("setsockopt", 21, 5, udp::setsockopt),
    stdcall("shutdown", 22, 2, udp::shutdown),
    stdcall("socket", 23, 3, socket),
    stdcall("gethostbyaddr", 51, 3, gethostbyaddr),
    stdcall("gethostbyname", 52, 1, gethostbyname),
    stdcall("getprotobyname", 53, 1, getprotobyname),
    stdcall("getprotobynumber", 54, 1, getprotobynumber),
    stdcall("getservbyname", 55, 2, getservbyname),
    stdcall("getservbyport", 56, 2, getservbyport),
    stdcall("gethostname", 57, 2, gethostname),
    stdcall("WSAAsyncSelect", 101, 4, udp::async_select),
    stdcall("WSAGetLastError", 111, 0, wsa_get_last_error),
    stdcall("WSASetLastError", 112, 1, wsa_set_last_error),
    stdcall("WSAStartup", 115, 2, wsa_startup),
    stdcall("WSACleanup", 116, 0, cleanup),
    stdcall("__WSAFDIsSet", 151, 2, udp::fd_is_set),
    stdcall("WSAIsBlocking", 114, 0, zero),
    stdcall("WSACancelBlockingCall", 113, 0, zero),
    stdcall("WSAAsyncGetHostByName", 103, 5, async_gethostbyname),
    stdcall("WSAAsyncGetServByName", 107, 6, async_getservbyname),
    stdcall("WSACancelAsyncRequest", 108, 1, cancel_async_request),
];

const SOCKET_ERROR: u32 = u32::MAX;
const WSAENOTSOCK: u32 = 10038;
const WSAEAFNOSUPPORT: u32 = 10047;
const WSAENETDOWN: u32 = 10050;
const WSANOTINITIALISED: u32 = 10093;
const WSAVERNOTSUPPORTED: u32 = 10092;
const WSAHOST_NOT_FOUND: u32 = 11001;
const WSAEFAULT: u32 = 10014;
const WSAEINVAL: u32 = 10022;
const WSAENOBUFS: u32 = 10055;
const WSANO_DATA: u32 = 11004;
/// The host's name, as gethostname gives it.
const HOST_NAME: &[u8] = b"RUSTDOS\0";

fn set_error(cpu: &mut Cpu, code: u32) {
    super::set_last_error(cpu, code);
}

pub(super) fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// What there is no socket for: SOCKET_ERROR, WSAENOTSOCK.
pub(super) fn not_socket(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, WSAENOTSOCK);
    Some(SOCKET_ERROR)
}

/// Datagrams use the virtual LAN or loopback. A stream can be opened,
/// queried for its type and closed, but has no transport.
pub(super) fn socket(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(SOCKET_ERROR);
    }
    match args {
        [2, 1, 0 | 6] => return udp::open_stream(cpu),
        [2, 2, 0 | 17] => return udp::open(cpu),
        // A datagram socket of another protocol (probe-winsock-udp, 6).
        [2, 2, _] => {
            set_error(cpu, WSAEAFNOSUPPORT);
            return Some(SOCKET_ERROR);
        }
        _ => {}
    }
    set_error(cpu, WSAENETDOWN);
    Some(SOCKET_ERROR)
}

pub(super) fn cleanup(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let process = super::process(cpu);
    let Some(remaining) = process.winsock_startups.0.checked_sub(1) else {
        set_error(cpu, WSANOTINITIALISED);
        return Some(SOCKET_ERROR);
    };
    process.winsock_startups.0 = remaining;
    if remaining == 0 {
        let owner = process.id;
        udp::process_ended(cpu, owner);
    }
    Some(0)
}

/// A host that needs a name server: NULL.
pub(super) fn no_host(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, WSAHOST_NOT_FOUND);
    Some(0)
}

/// Whether the process has started Winsock: if not, the error is set
/// and lookups give NULL (probe-winsock-udp, 17 and 18k).
fn not_started(cpu: &mut Cpu) -> bool {
    let idle = super::process(cpu).winsock_startups.0 == 0;
    if idle {
        set_error(cpu, WSANOTINITIALISED);
    }
    idle
}

/// gethostbyaddr(addr, len, type): 127.0.0.1 is named "127.0.0.1" and
/// the machine's LAN address its own name. Any other address, or a
/// length other than 4 or a type other than AF_INET, gives NULL with
/// WSANO_DATA, as Windows 98 does without a name server for it (2, 18g).
pub(super) fn gethostbyaddr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, len, kind] = args else {
        unreachable!()
    };
    if not_started(cpu) {
        return Some(0);
    }
    if len != 4 || kind != u32::from(AF_INET) {
        set_error(cpu, WSANO_DATA);
        return Some(0);
    }
    let mut address = [0; 4];
    cpu.bus.guest_read_bytes(at, &mut address);
    if cpu.bus.guest_faulted() {
        return None;
    }
    // The own address, as gethostbyname gives it, before any socket.
    #[cfg(not(target_arch = "wasm32"))]
    let own = cpu.bus.net.winsock_lan().ok().map(|lan| lan.address().octets());
    #[cfg(target_arch = "wasm32")]
    let own: Option<[u8; 4]> = None;
    let name: &[u8] = if address == LOOPBACK {
        b"127.0.0.1"
    } else if Some(address) == own {
        &HOST_NAME[..HOST_NAME.len() - 1]
    } else {
        set_error(cpu, WSANO_DATA);
        return Some(0);
    };
    let Some(block) = answer_block(cpu) else {
        return no_host(cpu, args);
    };
    let mut data = [0; TEXT as usize];
    write_hostent(&mut data, block, name, address);
    cpu.bus.guest_write_bytes(block, &data);
    Some(block)
}

/// The W32 version the processes' block of Winsock's answers
/// (`Process::winsock_block`) came in.
pub const BLOCK_SAVED: u16 = 151;
/// The W32 version that records startup references and opaque tokens.
pub const STARTUP_SAVED: u16 = 162;
/// The W32 version that keeps separate answer buffers for each thread.
pub const ANSWER_BLOCK_SAVED: u16 = 163;
/// The W32 version that saves the datagram sockets and keeps a block
/// for each thread's service and protocol answers.
pub const SOCKETS_SAVED: u16 = 164;
fn next_token(cpu: &mut Cpu) -> u32 {
    loop {
        let sequence = &mut cpu.bus.win32.winsock_next.0;
        *sequence = sequence.wrapping_add(1) & 0x0fff_ffff;
        let token = 0x6000_0000 | *sequence;
        if cpu.bus.win32.winsock_sockets.contains(token) {
            continue;
        }
        return token;
    }
}

/// The local host's address: the loopback one, which Windows 98 SE
/// with no network adapter gives for the machine's own name and for ""
/// (probe-winsock-udp, 2 of `results-win98se-86box-no-card.txt`).
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

/// The layout of the block of Winsock's answers: the HOSTENT, the empty
/// list of aliases, the list of addresses, the address and the name
/// (gethostbyname's), then the text of inet_ntoa, which a lookup
/// leaves as it is.
const ALIASES: u32 = 16;
const ADDRESSES: u32 = 20;
const ADDRESS: u32 = 28;
const NAME: u32 = 32;
const NAME_SIZE: u32 = 256;
const TEXT: u32 = NAME + NAME_SIZE;
/// "255.255.255.255" and its 0.
const TEXT_SIZE: u32 = 16;
const BLOCK_SIZE: u32 = TEXT + TEXT_SIZE;
const AF_INET: u16 = 2;

/// The address of the dotted `text`, four decimal numbers of up to
/// three digits each.
fn dotted(text: &[u8]) -> Option<[u8; 4]> {
    let mut address = [0u8; 4];
    let mut parts = text.split(|&b| b == b'.');
    for byte in &mut address {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let value = part.iter().fold(0u16, |v, &d| v * 10 + u16::from(d - b'0'));
        *byte = u8::try_from(value).ok()?;
    }
    parts.next().is_none().then_some(address)
}

/// The address the host `name` has without a name server: the local
/// host's for its own name, an empty one or "localhost", and a dotted
/// address's own.
fn local_address(name: &[u8]) -> Option<[u8; 4]> {
    let own = &HOST_NAME[..HOST_NAME.len() - 1];
    if name.is_empty() || name.eq_ignore_ascii_case(own) || name.eq_ignore_ascii_case(b"localhost")
    {
        return Some(LOOPBACK);
    }
    dotted(name)
}

fn host_address(cpu: &mut Cpu, name: &[u8]) -> Option<[u8; 4]> {
    #[cfg(not(target_arch = "wasm32"))]
    if (name.is_empty() || name.eq_ignore_ascii_case(&HOST_NAME[..HOST_NAME.len() - 1]))
        && let Ok(lan) = cpu.bus.net.winsock_lan()
    {
        return Some(lan.address().octets());
    }
    let _ = cpu;
    local_address(name)
}

/// The running thread's block of Winsock's answers, allocated in its
/// process's heap at the first call that needs it.
fn answer_block(cpu: &mut Cpu) -> Option<u32> {
    if let Some(block) = super::process(cpu).current_thread()?.winsock_block.0 {
        return Some(block);
    }
    super::with_process(cpu, |process, bus| {
        let thread = process.threads.get_mut(process.current?)?;
        let block = process.heap.alloc(&mut process.memory, bus, BLOCK_SIZE)?;
        thread.winsock_block.0 = Some(block);
        Some(block)
    })
}

/// The running thread's block of the service and protocol answers:
/// Winsock keeps one structure of each kind for each thread, so a
/// SERVENT and a PROTOENT don't overwrite gethostbyname's HOSTENT or
/// each other. Allocated in its process's heap at the first call that
/// needs it.
const SERVENT_AT: u32 = 0;
const PROTOENT_AT: u32 = 64;
const DATABASE_SIZE: u32 = 128;

fn database_block(cpu: &mut Cpu) -> Option<u32> {
    if let Some(block) = super::process(cpu).current_thread()?.winsock_database.0 {
        return Some(block);
    }
    super::with_process(cpu, |process, bus| {
        let thread = process.threads.get_mut(process.current?)?;
        let block = process.heap.alloc(&mut process.memory, bus, DATABASE_SIZE)?;
        thread.winsock_database.0 = Some(block);
        Some(block)
    })
}

/// Keep the old result at its guest address. Old states didn't say
/// which thread filled it, so let the current thread use it.
pub(super) fn restore_answer_blocks(win32: &mut super::Win32) {
    for process in &mut win32.processes {
        let Some(thread) = process.threads.get_mut(process.current.unwrap_or(0)) else {
            continue;
        };
        if let Some(block) = process.winsock_block.0.take() {
            thread.winsock_block.0 = Some(block);
        }
    }
}

/// A HOSTENT and the data it points to, all in the caller's address
/// space. The caller of an asynchronous lookup supplies the base.
fn write_hostent(data: &mut [u8], base: u32, name: &[u8], address: [u8; 4]) {
    let mut put = |at: u32, bytes: &[u8]| {
        data[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(0, &base.wrapping_add(NAME).to_le_bytes());
    put(4, &base.wrapping_add(ALIASES).to_le_bytes());
    put(8, &AF_INET.to_le_bytes());
    put(10, &4u16.to_le_bytes());
    put(12, &base.wrapping_add(ADDRESSES).to_le_bytes());
    put(ADDRESSES, &base.wrapping_add(ADDRESS).to_le_bytes());
    put(ADDRESS, &address);
    put(NAME, name);
}

fn answer_name(name: &[u8], address: [u8; 4]) -> &[u8] {
    if name.is_empty() || address == LOOPBACK && !name.contains(&b'.') {
        &HOST_NAME[..HOST_NAME.len() - 1]
    } else {
        name
    }
}

/// gethostbyname(name): the HOSTENT of the host `name`, which a NULL or
/// empty name makes the local host, in a block this thread's next
/// lookup fills again. A host that needs a name server gives NULL with
/// WSAHOST_NOT_FOUND.
pub(super) fn gethostbyname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if not_started(cpu) {
        return Some(0);
    }
    let name = if args[0] == 0 {
        Vec::new()
    } else {
        let name = cpu.bus.guest_read_asciiz(args[0], NAME_SIZE as usize - 1);
        if cpu.bus.guest_faulted() {
            return None;
        }
        name
    };
    let Some(address) = host_address(cpu, &name) else {
        return no_host(cpu, args);
    };
    let Some(block) = answer_block(cpu) else {
        return no_host(cpu, args);
    };
    let mut data = [0; TEXT as usize];
    write_hostent(&mut data, block, answer_name(&name, address), address);
    cpu.bus.guest_write_bytes(block, &data);
    Some(block)
}

/// Queue a completed local lookup. No host resolver runs here. The
/// caller gets a task handle before its window consumes the message.
fn complete_lookup(
    cpu: &mut Cpu,
    hwnd: u32,
    message: u32,
    buffer: u32,
    capacity: u32,
    result: Option<Vec<u8>>,
    not_found: u32,
) -> Option<u32> {
    if buffer == 0 || (capacity as i32) < 0 {
        set_error(cpu, WSAEFAULT);
        return Some(0);
    }
    if cpu.bus.win32.user.window(hwnd).is_none() {
        set_error(cpu, WSAEINVAL);
        return Some(0);
    }
    let (size, error) = match result {
        None => (0, not_found),
        Some(data) if data.len() > capacity as usize => (data.len() as u32, WSAENOBUFS),
        Some(data) => {
            if buffer.checked_add((data.len() as u32).saturating_sub(1)).is_none() {
                set_error(cpu, WSAEFAULT);
                return Some(0);
            }
            if !cpu.bus.guest_probe(buffer, data.len(), true) {
                return None;
            }
            cpu.bus.guest_write_bytes(buffer, &data);
            (data.len() as u32, 0)
        }
    };
    let task = next_token(cpu);
    let lparam = (error << 16) | size;
    if !super::user32::message::post_window_notification(cpu, hwnd, message, task, lparam) {
        set_error(cpu, WSAEINVAL);
        return Some(0);
    }
    super::thread::wake(cpu);
    Some(task)
}

pub(super) fn async_gethostbyname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, message, name, buffer, capacity] = args else {
        unreachable!()
    };
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(0);
    }
    if name == 0 {
        set_error(cpu, WSAEFAULT);
        return Some(0);
    }
    let name = cpu.bus.guest_read_asciiz(name, NAME_SIZE as usize - 1);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let result = host_address(cpu, &name).map(|address| {
        let name = answer_name(&name, address);
        let mut data = vec![0; NAME as usize + name.len() + 1];
        write_hostent(&mut data, buffer, name, address);
        data
    });
    complete_lookup(cpu, hwnd, message, buffer, capacity, result, WSAHOST_NOT_FOUND)
}

/// A small, deterministic table of well-known service names. Avoid the
/// host's services file, whose contents vary and are not guest state.
fn service(
    proto: Option<&[u8]>,
    matches_service: impl Fn(&[u8], u16) -> bool,
) -> Option<(&'static [u8], &'static [u8], u16)> {
    const UDP: &[u8] = b"udp";
    const TCP: &[u8] = b"tcp";
    const COMMON: &[(&[u8], u16)] = &[
        (b"echo", 7),
        (b"discard", 9),
        (b"daytime", 13),
        (b"chargen", 19),
        (b"time", 37),
        (b"domain", 53),
    ];
    const UDP_ONLY: &[(&[u8], u16)] = &[(b"tftp", 69), (b"ntp", 123), (b"nbname", 137)];
    const TCP_ONLY: &[(&[u8], u16)] = &[(b"ftp", 21), (b"telnet", 23), (b"smtp", 25)];
    for (p, names) in [(TCP, TCP_ONLY), (UDP, UDP_ONLY)] {
        if proto.is_none_or(|proto| proto.eq_ignore_ascii_case(p)) {
            for &(canonical, port) in COMMON.iter().chain(names) {
                let mut names =
                    std::iter::once(canonical).chain(aliases(canonical).iter().copied());
                if names.any(|name| matches_service(name, port)) {
                    return Some((canonical, p, port));
                }
            }
        }
    }
    None
}

/// The aliases of the services that have them in Windows 98's SERVICES
/// file (probe-winsock-udp, 4).
fn aliases(service: &[u8]) -> &'static [&'static [u8]] {
    match service {
        b"discard" => &[b"sink", b"null"],
        b"chargen" => &[b"ttytst", b"source"],
        b"time" => &[b"timserver"],
        b"domain" => &[b"nameserver"],
        b"ntp" => &[b"ntpd", b"ntp"],
        b"smtp" => &[b"mail"],
        _ => &[],
    }
}

/// A SERVENT at `base`: its pointers, the alias list (its entries and
/// NULL), then the name, the protocol and the aliases.
fn servent(base: u32, name: &[u8], proto: &[u8], port: u16) -> Vec<u8> {
    const ALIASES: usize = 16;
    let aliases = aliases(name);
    let name_at = ALIASES + 4 * (aliases.len() + 1);
    let protocol = name_at + name.len() + 1;
    let mut end = protocol + proto.len() + 1;
    let mut data = vec![0; end + aliases.iter().map(|a| a.len() + 1).sum::<usize>()];
    let at = |offset: usize| base.wrapping_add(offset as u32).to_le_bytes();
    data[..4].copy_from_slice(&at(name_at));
    data[4..8].copy_from_slice(&at(ALIASES));
    data[8..10].copy_from_slice(&port.to_be_bytes());
    data[12..16].copy_from_slice(&at(protocol));
    for (i, alias) in aliases.iter().enumerate() {
        data[ALIASES + 4 * i..ALIASES + 4 * i + 4].copy_from_slice(&at(end));
        data[end..end + alias.len()].copy_from_slice(alias);
        end += alias.len() + 1;
    }
    data[name_at..name_at + name.len()].copy_from_slice(name);
    data[protocol..protocol + proto.len()].copy_from_slice(proto);
    data
}

fn service_protocol(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    (at != 0).then(|| cpu.bus.guest_read_asciiz(at, 15))
}

fn service_answer(
    cpu: &mut Cpu,
    protocol: u32,
    matches_service: impl Fn(&[u8], u16) -> bool,
) -> Option<u32> {
    let proto = service_protocol(cpu, protocol);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some((name, proto, port)) = service(proto.as_deref(), matches_service) else {
        set_error(cpu, WSANO_DATA);
        return Some(0);
    };
    let Some(block) = database_block(cpu).map(|block| block + SERVENT_AT) else {
        set_error(cpu, WSAENOBUFS);
        return Some(0);
    };
    cpu.bus.guest_write_bytes(block, &servent(block, name, proto, port));
    Some(block)
}

/// Windows' table of protocols (its PROTOCOL file): the name, the
/// alias and the number.
const PROTOCOLS: &[(&[u8], &[u8], u16)] = &[
    (b"ip", b"IP", 0),
    (b"icmp", b"ICMP", 1),
    (b"ggp", b"GGP", 3),
    (b"tcp", b"TCP", 6),
    (b"egp", b"EGP", 8),
    (b"pup", b"PUP", 12),
    (b"udp", b"UDP", 17),
    (b"hmp", b"HMP", 20),
    (b"xns-idp", b"XNS-IDP", 22),
    (b"rdp", b"RDP", 27),
    (b"rvd", b"RVD", 66),
];

/// A PROTOENT for `base`: its name, a list of the one alias, and the
/// number, then the list and the text.
fn protoent(base: u32, (name, alias, number): (&[u8], &[u8], u16)) -> Vec<u8> {
    const ALIASES: usize = 12;
    const NAME: usize = 20;
    let alias_at = NAME + name.len() + 1;
    let mut data = vec![0; alias_at + alias.len() + 1];
    data[..4].copy_from_slice(&base.wrapping_add(NAME as u32).to_le_bytes());
    data[4..8].copy_from_slice(&base.wrapping_add(ALIASES as u32).to_le_bytes());
    data[8..10].copy_from_slice(&number.to_le_bytes());
    data[ALIASES..ALIASES + 4].copy_from_slice(&base.wrapping_add(alias_at as u32).to_le_bytes());
    data[NAME..NAME + name.len()].copy_from_slice(name);
    data[alias_at..alias_at + alias.len()].copy_from_slice(alias);
    data
}

fn protocol_answer(cpu: &mut Cpu, found: Option<(&[u8], &[u8], u16)>) -> Option<u32> {
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(0);
    }
    let Some(entry) = found else {
        set_error(cpu, WSANO_DATA);
        return Some(0);
    };
    let Some(block) = database_block(cpu).map(|block| block + PROTOENT_AT) else {
        set_error(cpu, WSAENOBUFS);
        return Some(0);
    };
    cpu.bus.guest_write_bytes(block, &protoent(block, entry));
    Some(block)
}

/// getprotobyname(name): a protocol by its name or alias, in any case.
pub(super) fn getprotobyname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return protocol_answer(cpu, None);
    }
    let name = cpu.bus.guest_read_asciiz(args[0], 255);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let found = PROTOCOLS.iter().copied().find(|&(canonical, alias, _)| {
        name.eq_ignore_ascii_case(canonical) || name.eq_ignore_ascii_case(alias)
    });
    protocol_answer(cpu, found)
}

/// getprotobynumber(number).
pub(super) fn getprotobynumber(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let found = PROTOCOLS.iter().copied().find(|e| u32::from(e.2) == args[0]);
    protocol_answer(cpu, found)
}

pub(super) fn getservbyname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(0);
    }
    if args[0] == 0 {
        set_error(cpu, WSAEFAULT);
        return Some(0);
    }
    let name = cpu.bus.guest_read_asciiz(args[0], 255);
    if cpu.bus.guest_faulted() {
        return None;
    }
    service_answer(cpu, args[1], |canonical, _| name.eq_ignore_ascii_case(canonical))
}

pub(super) fn getservbyport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(0);
    }
    let port = u16::from_be(args[0] as u16);
    service_answer(cpu, args[1], |_, candidate| candidate == port)
}

pub(super) fn async_getservbyname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, message, name, proto, buffer, capacity] = args else { unreachable!() };
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(0);
    }
    if name == 0 {
        set_error(cpu, WSAEFAULT);
        return Some(0);
    }
    let name = cpu.bus.guest_read_asciiz(name, 255);
    let proto = service_protocol(cpu, proto);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let result = service(proto.as_deref(), |canonical, _| name.eq_ignore_ascii_case(canonical))
        .map(|(name, proto, port)| servent(buffer, name, proto, port));
    complete_lookup(cpu, hwnd, message, buffer, capacity, result, WSANO_DATA)
}

/// WSACancelAsyncRequest(handle). Every lookup here has finished and
/// queued its message by the time the call returns, so there is nothing
/// to cancel: WSAEINVAL, and the message still comes. Windows 98 does
/// the same for its own lookups, cancelled at once or later, and for an
/// unknown handle; a handle of 0 gives 0 (probe-winsock-udp, 5).
pub(super) fn cancel_async_request(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    set_error(cpu, WSAEINVAL);
    Some(SOCKET_ERROR)
}

pub(super) fn swap32(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0].swap_bytes())
}

pub(super) fn swap16(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some((args[0] as u16).swap_bytes() as u32)
}

/// inet_addr: a dotted address in network order, or INADDR_NONE. An
/// empty string gives 0.0.0.0, as on Windows 98 (probe-winsock-udp, 2).
pub(super) fn inet_addr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(u32::MAX);
    }
    let bytes = cpu.bus.guest_read_asciiz(args[0], 64);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if bytes.is_empty() {
        return Some(0);
    }
    Some(dotted(bytes.trim_ascii()).map_or(u32::MAX, u32::from_le_bytes))
}

/// inet_ntoa(in): the dotted text of the address `in`, in this thread's
/// answer block apart from gethostbyname's HOSTENT; NULL when the heap
/// has no room for the block.
pub(super) fn inet_ntoa(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(block) = answer_block(cpu) else {
        return Some(0);
    };
    let [a, b, c, d] = args[0].to_le_bytes();
    let mut text = format!("{a}.{b}.{c}.{d}").into_bytes();
    text.push(0);
    cpu.bus.guest_write_bytes(block + TEXT, &text);
    Some(block + TEXT)
}

/// gethostname(name, len).
pub(super) fn gethostname(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [at, len] = args[..] else {
        return Some(SOCKET_ERROR);
    };
    if not_started(cpu) {
        return Some(SOCKET_ERROR);
    }
    if at == 0 || (len as usize) < HOST_NAME.len() {
        set_error(cpu, WSAEFAULT);
        return Some(SOCKET_ERROR);
    }
    if !cpu.bus.guest_probe(at, HOST_NAME.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, HOST_NAME);
    Some(0)
}

pub(super) fn wsa_get_last_error(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::last_error(cpu))
}

pub(super) fn wsa_set_last_error(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_error(cpu, args[0]);
    Some(0)
}

/// WSAStartup(version, data). Windows 98 SE's WSOCK32 is Winsock 2.2's
/// too, and takes every version up to 2.2 (probe-winsock-udp, 1).
fn wsa_startup(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    startup(cpu, args, false, b"WinSock 1.1")
}

/// WSAStartup(version, data), in WSADATA (400 bytes), of WSOCK32 or of
/// WS2_32 (`ws2`), as Windows 98 SE answers (probe-winsock-udp, 1 and
/// 18c): the version asked for, 1.1 for a later 1.x and 2.2 for a later
/// 2.x. A major version above 2 gets 2.2 from WS2_32 and
/// WSAVERNOTSUPPORTED from WSOCK32. iMaxSockets and iMaxUdpDg are 32767
/// and 65467, and 0 from WS2_32 for version 2, as Winsock 2 says
/// programs of version 2 ignore them.
pub(super) fn startup(cpu: &mut Cpu, args: &[u32], ws2: bool, text: &[u8]) -> Option<u32> {
    let [version, at] = args[..] else {
        return Some(WSAEFAULT);
    };
    const HIGHEST: u16 = 0x0202;
    let asked = version as u16;
    let used = match asked.to_le_bytes() {
        [1, minor] if minor > 1 => 0x0101,
        [2, minor] if minor > 2 => HIGHEST,
        [1 | 2, _] => asked,
        [major, _] if major != 0 && ws2 => HIGHEST,
        // WSAGetLastError gives the error too (probe-winsock-udp, 1).
        _ => {
            set_error(cpu, WSAVERNOTSUPPORTED);
            return Some(WSAVERNOTSUPPORTED);
        }
    };
    if at == 0 {
        return Some(WSAEFAULT);
    }
    if !cpu.bus.guest_probe(at, 400, true) {
        return None;
    }
    let mut data = vec![0u8; 400];
    data[0..2].copy_from_slice(&used.to_le_bytes());
    data[2..4].copy_from_slice(&HIGHEST.to_le_bytes());
    data[4..4 + text.len()].copy_from_slice(text);
    #[cfg(not(target_arch = "wasm32"))]
    let lan = cpu.bus.net.winsock_available();
    #[cfg(target_arch = "wasm32")]
    let lan = false;
    if !lan {
        let suffix = b" (no network)";
        let end = 4 + text.len();
        data[end..end + suffix.len()].copy_from_slice(suffix);
    }
    let status = b"Running";
    data[261..261 + status.len()].copy_from_slice(status);
    // iMaxSockets and iMaxUdpDg.
    let (sockets, datagram) = if ws2 && used & 0xff >= 2 {
        (0u16, 0u16)
    } else {
        (32_767, 65_467)
    };
    data[390..392].copy_from_slice(&sockets.to_le_bytes());
    data[392..394].copy_from_slice(&datagram.to_le_bytes());
    cpu.bus.guest_write_bytes(at, &data);
    let startups = &mut super::process(cpu).winsock_startups.0;
    *startups = startups.saturating_add(1);
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_answer_buffer_stays_at_the_same_guest_address() {
        let mut win32 = super::super::Win32::default();
        let mut process = super::super::Process {
            current: Some(1),
            threads: vec![Default::default(), Default::default()],
            ..Default::default()
        };
        process.winsock_block.0 = Some(0x10000);
        win32.processes.push(process);
        restore_answer_blocks(&mut win32);
        let process = &win32.processes[0];
        assert_eq!(process.winsock_block.0, None);
        assert_eq!(process.threads[0].winsock_block.0, None);
        assert_eq!(process.threads[1].winsock_block.0, Some(0x10000));
    }

    #[test]
    fn host_lookup_points_at_the_callers_buffer() {
        let mut host = [0; 37];
        write_hostent(&mut host, 0x1000, b"peer", [10, 0, 0, 1]);
        assert_eq!(&host[0..4], &0x1020u32.to_le_bytes());
        assert_eq!(&host[4..8], &0x1010u32.to_le_bytes());
        assert_eq!(&host[8..12], &[2, 0, 4, 0]);
        assert_eq!(&host[12..16], &0x1014u32.to_le_bytes());
        assert_eq!(&host[16..20], &[0; 4]);
        assert_eq!(&host[20..24], &0x101cu32.to_le_bytes());
        assert_eq!(&host[24..28], &[0; 4]);
        assert_eq!(&host[28..], b"\x0a\0\0\x01peer\0");
    }

    #[test]
    fn service_lookup_returns_a_network_order_port_and_canonical_protocol() {
        let (name, proto, port) =
            service(Some(b"uDp"), |name, _| b"ECHO".eq_ignore_ascii_case(name)).unwrap();
        let entry = servent(0x1000, name, proto, port);
        assert_eq!(&entry[0..4], &0x1014u32.to_le_bytes());
        assert_eq!(&entry[4..8], &0x1010u32.to_le_bytes());
        assert_eq!(&entry[8..12], &[0, 7, 0, 0]);
        assert_eq!(&entry[12..16], &0x1019u32.to_le_bytes());
        assert_eq!(&entry[16..20], &[0; 4]);
        assert_eq!(&entry[20..], b"echo\0udp\0");
        let entry = servent(0x1000, b"domain", b"tcp", 53);
        assert_eq!(&entry[0..4], &0x1018u32.to_le_bytes());
        assert_eq!(&entry[16..20], &0x1023u32.to_le_bytes());
        assert_eq!(&entry[20..24], &[0; 4]);
        assert_eq!(&entry[24..], b"domain\0tcp\0nameserver\0");
        assert_eq!(
            service(Some(b"udp"), |name, _| name == b"nameserver"),
            Some((&b"domain"[..], &b"udp"[..], 53))
        );
        assert!(service(None, |name, _| name == b"http").is_none());
        assert!(service(Some(b"tcp"), |name, _| name == b"tftp").is_none());
        assert!(service(Some(b""), |name, _| name == b"tftp").is_none());
        assert_eq!(
            service(None, |_, port| port == 69),
            Some((&b"tftp"[..], &b"udp"[..], 69))
        );
    }
}
