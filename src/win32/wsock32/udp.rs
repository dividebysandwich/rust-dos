//! Winsock datagrams on the built-in Windows virtual LAN interface.
//! The program's socket numbers and window messages stay in Win32;
//! all Ethernet traffic uses the emulator switch, not host sockets.

use super::{SOCKET_ERROR, WSAEFAULT, WSAEINVAL, WSAENETDOWN, WSAENOBUFS, WSAENOTSOCK, set_error};
use crate::cpu::Cpu;
use crate::net::winsock::{GuestSocket, MAX_UDP_PAYLOAD, Select};
use crate::win32::user32::message::{Msg, queue_window_notification};
use smoltcp::wire::IpAddress;
use std::net::{Ipv4Addr, SocketAddrV4};

const WSAEACCES: u32 = 10013;
const WSAEMSGSIZE: u32 = 10040;
const WSAEWOULDBLOCK: u32 = 10035;
const WSAEOPNOTSUPP: u32 = 10045;
const WSAENOPROTOOPT: u32 = 10042;
const WSAEAFNOSUPPORT: u32 = 10047;
const WSAEADDRINUSE: u32 = 10048;
const WSAEADDRNOTAVAIL: u32 = 10049;
const WSAENETUNREACH: u32 = 10051;
const FD_READ: u32 = 1;
const FD_WRITE: u32 = 2;
const SOCKADDR_LEN: usize = 16;
const MSG_PEEK: u32 = 2;
const SOL_SOCKET: u32 = 0xffff;
const SO_BROADCAST: u32 = 0x20;
const FIONBIO: u32 = 0x8004_667e;
const FIONREAD: u32 = 0x4004_667f;

fn fail(cpu: &mut Cpu, error: u32) -> Option<u32> {
    set_error(cpu, error);
    Some(SOCKET_ERROR)
}

fn owned(cpu: &mut Cpu, id: u32) -> Option<&mut GuestSocket> {
    let owner = crate::win32::process(cpu).id;
    cpu.bus
        .net
        .winsock
        .as_mut()?
        .guests
        .get_mut(&id)
        .filter(|s| s.owner == owner)
}

pub(in crate::win32) fn open(cpu: &mut Cpu) -> Option<u32> {
    let owner = crate::win32::process(cpu).id;
    let id = super::next_token(cpu);
    let now = cpu.bus.clock.now_micros();
    let Ok(lan) = cpu.bus.net.winsock_lan(now) else {
        return fail(cpu, WSAENETDOWN);
    };
    if lan.guests.values().filter(|s| s.owner == owner).count() >= 64 {
        return fail(cpu, WSAENOBUFS);
    }
    lan.open_guest(id, owner);
    Some(id)
}

pub(in crate::win32) fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if owned(cpu, args[0]).is_none() {
        return fail(cpu, WSAENOTSOCK);
    }
    cpu.bus.net.winsock.as_mut()?.close_guest(args[0]);
    Some(0)
}

pub(in crate::win32) fn process_ended(cpu: &mut Cpu, owner: u32) {
    if let Some(lan) = &mut cpu.bus.net.winsock {
        lan.close_owner(owner);
    }
}

fn range(at: u32, size: usize) -> bool {
    size == 0 || at != 0 && at.checked_add((size - 1) as u32).is_some()
}

fn sockaddr(cpu: &mut Cpu, at: u32, size: u32) -> Result<SocketAddrV4, u32> {
    if (size as i32) < SOCKADDR_LEN as i32 || !range(at, SOCKADDR_LEN) {
        return Err(WSAEFAULT);
    }
    let mut bytes = [0; SOCKADDR_LEN];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    if cpu.bus.guest_faulted() {
        return Err(WSAEFAULT);
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != super::AF_INET {
        return Err(WSAEAFNOSUPPORT);
    }
    Ok(SocketAddrV4::new(
        Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]),
        u16::from_be_bytes([bytes[2], bytes[3]]),
    ))
}

pub(in crate::win32) fn bind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(handle) = owned(cpu, args[0]).map(|socket| socket.handle) else {
        return fail(cpu, WSAENOTSOCK);
    };
    let endpoint = match sockaddr(cpu, args[1], args[2]) {
        Ok(a) => a,
        Err(_) if cpu.bus.guest_faulted() => return None,
        Err(e) => return fail(cpu, e),
    };
    let lan = cpu.bus.net.winsock.as_mut()?;
    if lan.udp(handle).is_open() {
        return fail(cpu, WSAEINVAL);
    }
    if !endpoint.ip().is_unspecified() && *endpoint.ip() != lan.address() {
        return fail(cpu, WSAEADDRNOTAVAIL);
    }
    if !lan.bind_guest(handle, *endpoint.ip(), endpoint.port()) {
        return fail(cpu, WSAEADDRINUSE);
    }
    Some(0)
}

pub(in crate::win32) fn sendto(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, data, size, flags, to, to_len] = args else {
        unreachable!()
    };
    let Some((handle, allow_broadcast, nonblocking)) =
        owned(cpu, id).map(|s| (s.handle, s.broadcast, s.nonblocking))
    else {
        return fail(cpu, WSAENOTSOCK);
    };
    if flags != 0 {
        return fail(cpu, WSAEOPNOTSUPP);
    }
    if (size as i32) < 0 {
        return fail(cpu, WSAEINVAL);
    }
    if size as usize > MAX_UDP_PAYLOAD {
        return fail(cpu, WSAEMSGSIZE);
    }
    if !range(data, size as usize) {
        return fail(cpu, WSAEFAULT);
    }
    let endpoint = match sockaddr(cpu, to, to_len) {
        Ok(a) => a,
        Err(_) if cpu.bus.guest_faulted() => return None,
        Err(e) => return fail(cpu, e),
    };
    let address = *endpoint.ip();
    let broadcast = cpu.bus.net.winsock.as_ref()?.broadcast_destination(address);
    if broadcast && !allow_broadcast {
        return fail(cpu, WSAEACCES);
    }
    if endpoint.port() == 0 || address.is_unspecified() {
        return fail(cpu, WSAEADDRNOTAVAIL);
    }
    if !broadcast && address.octets()[0] != 10 {
        return fail(cpu, WSAENETUNREACH);
    }
    let mut scratch = [0; MAX_UDP_PAYLOAD];
    let bytes = &mut scratch[..size as usize];
    cpu.bus.guest_read_bytes(data, bytes);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let lan = cpu.bus.net.winsock.as_mut()?;
    if !lan.udp(handle).is_open() && !lan.bind_guest(handle, Ipv4Addr::UNSPECIFIED, 0) {
        return fail(cpu, WSAEADDRINUSE);
    }
    if address == lan.address() {
        let source = lan.udp(handle).endpoint().port;
        cpu.bus
            .net
            .winsock_send_local(source, endpoint.port(), bytes, cpu.bus.clock.now_micros());
        return Some(size);
    }
    let destination = if broadcast {
        SocketAddrV4::new(Ipv4Addr::BROADCAST, endpoint.port())
    } else {
        endpoint
    };
    if lan.udp(handle).send_slice(bytes, destination).is_err() {
        lan.guests.get_mut(&id)?.select.armed |= FD_WRITE;
        return fail(
            cpu,
            if nonblocking {
                WSAEWOULDBLOCK
            } else {
                WSAEOPNOTSUPP
            },
        );
    }
    cpu.bus.net.poll_winsock(cpu.bus.clock.now_micros());
    Some(size)
}

pub(in crate::win32) fn recv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    receive(cpu, args[0], args[1], args[2], args[3], 0, 0)
}

pub(in crate::win32) fn recvfrom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    receive(cpu, args[0], args[1], args[2], args[3], args[4], args[5])
}

fn receive(
    cpu: &mut Cpu,
    id: u32,
    data: u32,
    size: u32,
    flags: u32,
    from: u32,
    from_len: u32,
) -> Option<u32> {
    let Some(socket) = owned(cpu, id) else {
        return fail(cpu, WSAENOTSOCK);
    };
    let (handle, nonblocking) = (socket.handle, socket.nonblocking);
    socket.select.armed |= FD_READ;
    if flags & !MSG_PEEK != 0 {
        return fail(cpu, WSAEOPNOTSUPP);
    }
    if (size as i32) < 0 {
        return fail(cpu, WSAEINVAL);
    }
    let lan = cpu.bus.net.winsock.as_mut()?;
    if !lan.udp(handle).is_open() {
        return fail(cpu, WSAEINVAL);
    }
    let Ok((packet, source)) = lan.udp(handle).peek() else {
        return fail(
            cpu,
            if nonblocking {
                WSAEWOULDBLOCK
            } else {
                WSAEOPNOTSUPP
            },
        );
    };
    let len = packet.len().min(size as usize).min(MAX_UDP_PAYLOAD);
    let truncated = len < packet.len();
    let mut scratch = [0; MAX_UDP_PAYLOAD];
    let bytes = &mut scratch[..len];
    bytes.copy_from_slice(&packet[..len]);
    let source = source.endpoint;
    if !range(data, bytes.len()) || from != 0 && (!range(from, SOCKADDR_LEN) || !range(from_len, 4))
    {
        return fail(cpu, WSAEFAULT);
    }
    if from != 0 {
        let len = cpu.bus.guest_read_32(from_len) as i32;
        if cpu.bus.guest_faulted() {
            return None;
        }
        if len < SOCKADDR_LEN as i32 {
            return fail(cpu, WSAEFAULT);
        }
        if !cpu.bus.guest_probe(from_len, 4, true) || !cpu.bus.guest_probe(from, SOCKADDR_LEN, true)
        {
            return None;
        }
    }
    if !bytes.is_empty() && !cpu.bus.guest_probe(data, bytes.len(), true) {
        return None;
    }
    if flags & MSG_PEEK == 0 {
        let _ = cpu.bus.net.winsock.as_mut()?.udp(handle).recv();
    }
    if from != 0 {
        let IpAddress::Ipv4(address) = source.addr;
        let mut sockaddr = [0; SOCKADDR_LEN];
        sockaddr[..2].copy_from_slice(&super::AF_INET.to_le_bytes());
        sockaddr[2..4].copy_from_slice(&source.port.to_be_bytes());
        sockaddr[4..8].copy_from_slice(&address.octets());
        cpu.bus.guest_write_bytes(from, &sockaddr);
        cpu.bus.guest_write_32(from_len, SOCKADDR_LEN as u32);
    }
    if !bytes.is_empty() {
        cpu.bus.guest_write_bytes(data, bytes);
    }
    if truncated {
        fail(cpu, WSAEMSGSIZE)
    } else {
        Some(bytes.len() as u32)
    }
}

pub(in crate::win32) fn setsockopt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, level, option, at, size] = args else {
        unreachable!()
    };
    if owned(cpu, id).is_none() {
        return fail(cpu, WSAENOTSOCK);
    }
    if level != SOL_SOCKET || option != SO_BROADCAST {
        return fail(cpu, WSAENOPROTOOPT);
    }
    if (size as i32) < 4 || !range(at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    let value = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    owned(cpu, id)?.broadcast = value != 0;
    Some(0)
}

pub(in crate::win32) fn ioctl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, cmd, at] = args else { unreachable!() };
    let Some(socket) = owned(cpu, id) else {
        return fail(cpu, WSAENOTSOCK);
    };
    let (handle, selected) = (socket.handle, socket.select.mask != 0);
    if !range(at, 4) {
        return fail(cpu, WSAEFAULT);
    }
    match cmd {
        FIONBIO => {
            let value = cpu.bus.guest_read_32(at);
            if cpu.bus.guest_faulted() {
                return None;
            }
            if value == 0 && selected {
                return fail(cpu, WSAEINVAL);
            }
            owned(cpu, id)?.nonblocking = value != 0;
        }
        FIONREAD => {
            let lan = cpu.bus.net.winsock.as_mut()?;
            let size = lan.udp(handle).recv_queue() as u32;
            if !cpu.bus.guest_probe(at, 4, true) {
                return None;
            }
            cpu.bus.guest_write_32(at, size);
        }
        _ => return fail(cpu, WSAEINVAL),
    }
    Some(0)
}

pub(in crate::win32) fn select(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, window, message, mask] = args else {
        unreachable!()
    };
    if owned(cpu, id).is_none() {
        return fail(cpu, WSAENOTSOCK);
    }
    if mask != 0 && cpu.bus.win32.user.window(window).is_none() {
        return fail(cpu, WSAEINVAL);
    }
    let socket = owned(cpu, id)?;
    socket.nonblocking = true;
    socket.select = Select {
        window,
        message,
        mask,
        armed: mask,
    };
    crate::win32::thread::wake(cpu);
    Some(0)
}

pub(in crate::win32) fn poll(cpu: &mut Cpu) {
    let Some(lan) = &mut cpu.bus.net.winsock else {
        return;
    };
    for (id, select, events) in lan.take_ready(FD_READ, FD_WRITE) {
        let time = (cpu.bus.clock.now_micros() / 1000) as u32;
        for event in [FD_READ, FD_WRITE] {
            if events & event != 0 {
                queue_window_notification(
                    &mut cpu.bus.win32.user,
                    Msg {
                        hwnd: select.window,
                        message: select.message,
                        wparam: id,
                        lparam: event,
                        time,
                        ..Msg::default()
                    },
                );
            }
        }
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

    fn write_address(cpu: &mut Cpu, addr: Ipv4Addr, port: u16) {
        let mut bytes = [0; SOCKADDR_LEN];
        bytes[..2].copy_from_slice(&2u16.to_le_bytes());
        bytes[2..4].copy_from_slice(&port.to_be_bytes());
        bytes[4..8].copy_from_slice(&addr.octets());
        cpu.bus.guest_write_bytes(ADDR, &bytes);
    }

    #[test]
    fn guest_reads_rearm_notifications_and_survive_nonfinal_cleanup() {
        let dir = crate::test_dir::path("winsock-guest-datagrams");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        let (pid, tid) = (100, 101);
        cpu.bus.win32.processes.push(Process {
            id: pid,
            tib: 0x81000,
            ..Process::default()
        });
        assert_eq!(
            super::super::wsa_startup(&mut cpu, &[0x101, DATA]),
            Some(0)
        );
        let mut description = [0; b"WinSock 1.1 (no network)\0".len()];
        cpu.bus.guest_read_bytes(DATA + 4, &mut description);
        assert_eq!(&description, b"WinSock 1.1 (no network)\0");
        assert_eq!(cpu.bus.guest_read_16(DATA + 392), 512);
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));

        let lan = Lan::new(Mac([2, 0, 0, 11, 12, 13]), 0);
        assert_eq!(lan.address(), Ipv4Addr::new(10, 11, 12, 13));
        let own = lan.address();
        assert!(lan.guests.is_empty());
        cpu.bus.net.winsock = Some(lan);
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

        for _ in 0..2 {
            assert_eq!(
                super::super::startup(&mut cpu, &[0x101, DATA], 0x101, 0x101, b"Winsock"),
                Some(0)
            );
            assert_eq!(cpu.bus.guest_read_16(DATA + 392), MAX_UDP_PAYLOAD as u16);
        }
        let tx = super::super::socket(&mut cpu, &[2, 2, 17]).unwrap();
        let rx = super::super::socket(&mut cpu, &[2, 2, 17]).unwrap();
        assert_ne!(tx, SOCKET_ERROR);
        assert_ne!(rx, SOCKET_ERROR);
        assert_ne!(tx, rx);
        write_address(&mut cpu, Ipv4Addr::UNSPECIFIED, 4111);
        assert_eq!(bind(&mut cpu, &[tx, ADDR, 16]), Some(0));
        write_address(&mut cpu, Ipv4Addr::UNSPECIFIED, 4222);
        assert_eq!(bind(&mut cpu, &[rx, ADDR, 16]), Some(0));
        assert_eq!(select(&mut cpu, &[rx, window, 0x401, FD_READ]), Some(0));
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));

        write_address(&mut cpu, own, 4222);
        let large_datagram = [0x5a; 607];
        for bytes in [&large_datagram[..], &b"three"[..]] {
            cpu.bus.guest_write_bytes(DATA, bytes);
            assert_eq!(
                sendto(&mut cpu, &[tx, DATA, bytes.len() as u32, 0, ADDR, 16]),
                Some(bytes.len() as u32)
            );
        }
        assert_eq!(ioctl(&mut cpu, &[rx, FIONREAD, COUNT]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(COUNT), 612);
        poll(&mut cpu);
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
            recvfrom(
                &mut cpu,
                &[rx, DATA, MAX_UDP_PAYLOAD as u32, 0, ADDR, ADDR_LEN],
            ),
            Some(607)
        );
        let mut bytes = [0; 8];
        cpu.bus.guest_read_bytes(ADDR, &mut bytes);
        assert_eq!(bytes, [2, 0, 0x10, 0x0f, 10, 11, 12, 13]);
        let mut payload = [0; 607];
        cpu.bus.guest_read_bytes(DATA, &mut payload);
        assert_eq!(payload, large_datagram);
        poll(&mut cpu);
        assert_eq!(cpu.bus.win32.user.queue_mut(tid).posted.len(), 1);
        assert_eq!(recv(&mut cpu, &[rx, DATA, 256, 0]), Some(5));
        assert_eq!(super::super::cleanup(&mut cpu, &[]), Some(0));
        assert_eq!(close(&mut cpu, &[rx]), Some(SOCKET_ERROR));
        assert_eq!(crate::win32::last_error(&mut cpu), WSAENOTSOCK);
    }
}
