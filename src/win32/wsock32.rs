//! WSOCK32.DLL: Windows Sockets 1.1 datagrams on a virtual LAN.
//! Lookups resolve the local machine and dotted addresses without
//! calling the host's network services. The built-in Windows
//! interface reaches peers only through the emulator's switch.
//! The byte order functions, inet_addr and inet_ntoa work. Programs
//! import the functions by their ordinals, which are Windows 95's.

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

#[cfg(not(target_arch = "wasm32"))]
pub(super) mod udp;
#[cfg(target_arch = "wasm32")]
pub(super) mod udp {
    pub(in crate::win32) use super::not_socket as bind;
    pub(in crate::win32) use super::not_socket as close;
    pub(in crate::win32) use super::not_socket as ioctl;
    pub(in crate::win32) use super::not_socket as recv;
    pub(in crate::win32) use super::not_socket as recvfrom;
    pub(in crate::win32) use super::not_socket as select;
    pub(in crate::win32) use super::not_socket as sendto;
    pub(in crate::win32) use super::not_socket as setsockopt;
}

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
    stdcall("connect", 4, 3, not_socket),
    stdcall("getpeername", 5, 3, not_socket),
    stdcall("getsockname", 6, 3, not_socket),
    stdcall("getsockopt", 7, 5, not_socket),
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
    stdcall("select", 18, 5, not_socket),
    stdcall("send", 19, 4, not_socket),
    stdcall("sendto", 20, 6, udp::sendto),
    stdcall("setsockopt", 21, 5, udp::setsockopt),
    stdcall("shutdown", 22, 2, not_socket),
    stdcall("socket", 23, 3, socket),
    stdcall("gethostbyaddr", 51, 3, no_host),
    stdcall("gethostbyname", 52, 1, gethostbyname),
    stdcall("getprotobyname", 53, 1, no_host),
    stdcall("getprotobynumber", 54, 1, no_host),
    stdcall("getservbyname", 55, 2, getservbyname),
    stdcall("getservbyport", 56, 2, getservbyport),
    stdcall("gethostname", 57, 2, gethostname),
    stdcall("WSAAsyncSelect", 101, 4, udp::select),
    stdcall("WSAGetLastError", 111, 0, wsa_get_last_error),
    stdcall("WSASetLastError", 112, 1, wsa_set_last_error),
    stdcall("WSAStartup", 115, 2, wsa_startup),
    stdcall("WSACleanup", 116, 0, cleanup),
    stdcall("__WSAFDIsSet", 151, 2, zero),
    stdcall("WSAIsBlocking", 114, 0, zero),
    stdcall("WSACancelBlockingCall", 113, 0, zero),
    stdcall("WSAAsyncGetHostByName", 103, 5, async_gethostbyname),
    stdcall("WSAAsyncGetServByName", 107, 6, async_getservbyname),
    stdcall("WSACancelAsyncRequest", 108, 1, cancel_async_request),
];

const SOCKET_ERROR: u32 = u32::MAX;
const WSAENOTSOCK: u32 = 10038;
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

/// Built-in Windows only has a datagram provider on its virtual LAN.
pub(super) fn socket(cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    if super::process(cpu).winsock_startups.0 == 0 {
        set_error(cpu, WSANOTINITIALISED);
        return Some(SOCKET_ERROR);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(_args, [2, 2, 0 | 17]) {
        return udp::open(cpu);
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
    #[cfg(not(target_arch = "wasm32"))]
    if remaining == 0 {
        let owner = process.id;
        udp::process_ended(cpu, owner);
    }
    Some(0)
}

/// The lookups of hosts, protocols and services: NULL.
pub(super) fn no_host(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, WSAHOST_NOT_FOUND);
    Some(0)
}

/// The W32 version the processes' block of Winsock's answers
/// (`Process::winsock_block`) came in.
pub const BLOCK_SAVED: u16 = 151;
/// The W32 version that records startup references and opaque tokens.
pub const STARTUP_SAVED: u16 = 161;
/// The W32 version that keeps separate answer buffers for each thread.
pub const ANSWER_BLOCK_SAVED: u16 = 162;

fn next_token(cpu: &mut Cpu) -> u32 {
    loop {
        let sequence = &mut cpu.bus.win32.winsock_next.0;
        *sequence = sequence.wrapping_add(1) & 0x0fff_ffff;
        let token = 0x6000_0000 | *sequence;
        #[cfg(not(target_arch = "wasm32"))]
        if cpu.bus.net.winsock.as_ref().is_some_and(|lan| lan.guests.contains_key(&token)) {
            continue;
        }
        return token;
    }
}

/// The local host's address: the loopback one, which a Winsock with
/// only the loopback interface gives for the machine's own name. What
/// Windows 98 gives there with no network adapter isn't probed.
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
        && let Ok(lan) = cpu.bus.net.winsock_lan(cpu.bus.clock.now_micros())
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
            if buffer.checked_add(data.len() as u32 - 1).is_none() {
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
    if !super::user32::message::post_window_notification(cpu, hwnd, message, task, (error << 16) | size)
    {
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
        (b"echo", 7), (b"discard", 9), (b"daytime", 13), (b"chargen", 19),
        (b"time", 37), (b"domain", 53),
    ];
    const UDP_ONLY: &[(&[u8], u16)] = &[(b"tftp", 69), (b"ntp", 123), (b"netbios-ns", 137)];
    const TCP_ONLY: &[(&[u8], u16)] = &[(b"ftp", 21), (b"telnet", 23), (b"smtp", 25), (b"http", 80)];
    for (p, names) in [(TCP, TCP_ONLY), (UDP, UDP_ONLY)] {
        if proto.is_none_or(|proto| proto.eq_ignore_ascii_case(p)) {
            for &(canonical, port) in COMMON.iter().chain(names) {
                if matches_service(canonical, port) {
                    return Some((canonical, p, port));
                }
            }
        }
    }
    None
}

fn servent(base: u32, name: &[u8], proto: &[u8], port: u16) -> Vec<u8> {
    const NAME: usize = 20;
    let protocol = NAME + name.len() + 1;
    let mut data = vec![0; protocol + proto.len() + 1];
    data[..4].copy_from_slice(&base.wrapping_add(NAME as u32).to_le_bytes());
    data[4..8].copy_from_slice(&base.wrapping_add(16).to_le_bytes());
    data[8..10].copy_from_slice(&port.to_be_bytes());
    data[12..16].copy_from_slice(&base.wrapping_add(protocol as u32).to_le_bytes());
    data[NAME..NAME + name.len()].copy_from_slice(name);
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
    let Some(block) = answer_block(cpu) else {
        set_error(cpu, WSAENOBUFS);
        return Some(0);
    };
    cpu.bus.guest_write_bytes(block, &servent(block, name, proto, port));
    Some(block)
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

pub(super) fn cancel_async_request(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // The local lookup has already finished and queued its message.
    set_error(cpu, WSAEINVAL);
    Some(SOCKET_ERROR)
}

pub(super) fn swap32(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0].swap_bytes())
}

pub(super) fn swap16(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some((args[0] as u16).swap_bytes() as u32)
}

/// inet_addr: a dotted address in network order, or INADDR_NONE.
pub(super) fn inet_addr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(u32::MAX);
    }
    let bytes = cpu.bus.guest_read_asciiz(args[0], 64);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(dotted(bytes.trim_ascii()).map_or(u32::MAX, u32::from_le_bytes))
}

/// inet_ntoa(in): the dotted text of the address `in`, in the block of
/// the process's that the next call fills again (Winsock's is one for
/// each thread), apart from gethostbyname's HOSTENT; NULL when the heap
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

/// WSAStartup(version, data): Winsock 1.1, in WSADATA (400 bytes).
fn wsa_startup(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    startup(cpu, args, 0x0101, 0x0101, b"WinSock 1.1")
}

/// WSAStartup(version, data) of a Winsock whose versions go from
/// `lowest` to `highest` (minor version in the high byte, as WSADATA has
/// it): the version asked for, or the highest if it asks for a later
/// one, and WSAVERNOTSUPPORTED below the lowest.
pub(super) fn startup(
    cpu: &mut Cpu,
    args: &[u32],
    lowest: u16,
    highest: u16,
    text: &[u8],
) -> Option<u32> {
    let [version, at] = args[..] else {
        return Some(WSAEFAULT);
    };
    let asked = version as u16;
    if asked.swap_bytes() < lowest.swap_bytes() {
        return Some(WSAVERNOTSUPPORTED);
    }
    let used = if asked.swap_bytes() < highest.swap_bytes() {
        asked
    } else {
        highest
    };
    if at == 0 {
        return Some(WSAEFAULT);
    }
    if !cpu.bus.guest_probe(at, 400, true) {
        return None;
    }
    let mut data = vec![0u8; 400];
    data[0..2].copy_from_slice(&used.to_le_bytes());
    data[2..4].copy_from_slice(&highest.to_le_bytes());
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
    data[390..392].copy_from_slice(&64u16.to_le_bytes());
    let max_udp = 512u16;
    #[cfg(not(target_arch = "wasm32"))]
    let max_udp = if used as u8 == 1 && lan {
        // Winsock 1.1 callers use this limit to size their datagrams.
        crate::net::winsock::MAX_UDP_PAYLOAD as u16
    } else {
        max_udp
    };
    data[392..394].copy_from_slice(&max_udp.to_le_bytes());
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
        assert_eq!(&entry[20..], b"echo\0udp\0");
        assert!(service(Some(b"tcp"), |name, _| name == b"tftp").is_none());
        assert!(service(Some(b""), |name, _| name == b"tftp").is_none());
        assert_eq!(
            service(None, |_, port| port == 69),
            Some((&b"tftp"[..], &b"udp"[..], 69))
        );
    }
}
