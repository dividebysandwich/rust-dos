//! WSAIoctl, as Windows 98 SE's WS2_32 does it
//! (`fixtures/probe-wsaioctl/`; the sections named here are that
//! probe's). Its codes are ioctlsocket's FIONBIO and FIONREAD, the lists
//! of the machine's interfaces and addresses, and the two calls that wait
//! for a change of them. A code it doesn't know gives WSAEINVAL.

use super::*;
use crate::win32::mapping::write_process_bytes;

const WSA_IO_PENDING: u32 = 997;
const WSA_IO_INCOMPLETE: u32 = 996;
const WSA_OPERATION_ABORTED: u32 = 995;
const ERROR_NOT_DOS_DISK: u32 = 26;
/// An OVERLAPPED's status while the call is under way, and when its
/// socket was closed meanwhile.
const STATUS_PENDING: u32 = 0x103;
const STATUS_CANCELLED: u32 = 0x3E3;

const SIOCATMARK: u32 = 0x4004_7307;
const SIO_GET_INTERFACE_LIST: u32 = 0x4004_747F;
const SIO_GET_QOS: u32 = 0xC800_0007;
const SIO_GET_GROUP_QOS: u32 = 0xC800_0008;
const SIO_MULTIPOINT_LOOPBACK: u32 = 0x8800_0009;
const SIO_MULTICAST_SCOPE: u32 = 0x8800_000A;
const SIO_SET_QOS: u32 = 0x8800_000B;
const SIO_SET_GROUP_QOS: u32 = 0x8800_000C;
const SIO_ROUTING_INTERFACE_QUERY: u32 = 0xC800_0014;
const SIO_ROUTING_INTERFACE_CHANGE: u32 = 0x8800_0015;
const SIO_ADDRESS_LIST_QUERY: u32 = 0x4800_0016;
const SIO_ADDRESS_LIST_CHANGE: u32 = 0x2800_0017;

/// The size of INTERFACE_INFO: its flags and three sockaddr_gens.
const INTERFACE_INFO: usize = 76;
/// An interface's flags: up, and with broadcasts and multicasts; the
/// loopback's has IFF_LOOPBACK too.
const IFF_LAN: u32 = 0x13;
const IFF_LOOPBACK: u32 = 0x17;

/// A call that waits for the machine's addresses to change: an overlapped
/// one, which is under way until they do or its socket closes, or a
/// thread's that blocks in the call (`overlapped` 0).
#[derive(Clone, Debug, Default)]
pub(crate) struct Change {
    pub(super) socket: u32,
    owner: u32,
    pub(super) thread: u32,
    /// What changes: the interface a destination is reached through, or
    /// without one the machine's address. `seen` is what it was.
    to: Option<u32>,
    seen: u32,
    overlapped: u32,
    /// The OVERLAPPED's event, held, or the routine.
    event: Option<u32>,
    routine: u32,
}

crate::state_fields!(Change {
    socket,
    owner,
    thread,
    to,
    seen,
    overlapped,
    event,
    routine,
});

/// What a code gave: its output, or the error and the count it leaves.
enum Answer {
    /// What goes to the output's start, and to its end.
    Done(Vec<u8>, Vec<u8>),
    Failed(u32, u32),
    /// The two calls that wait for a change, of the interface to a
    /// destination or of the addresses.
    Change(Option<u32>),
    /// Reading the input faulted.
    Fault,
}

fn failed(error: u32) -> Answer {
    Answer::Failed(error, 0)
}

/// WSAIoctl(s, code, in, in size, out, out size, count, overlapped,
/// routine). The socket is checked first (6a, 6b), then the pointers,
/// which leave the count as it was (2e, 2f, 3f, 3g); any later error
/// sets it, to 0 but for a list that doesn't fit. An OVERLAPPED is done
/// at once but for the two calls that wait, and one whose call failed
/// stays at STATUS_PENDING (5e, 5m).
pub(in crate::win32) fn wsa_ioctl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[
        id,
        code,
        input,
        in_size,
        output,
        out_size,
        count_at,
        overlapped,
        routine,
    ] = args
    else {
        unreachable!()
    };
    poll(cpu);
    if stream(cpu, id).is_none() {
        socket!(cpu, id);
    }
    if in_size != 0 && !range(input, in_size as usize)
        || out_size != 0 && !range(output, out_size as usize)
        || !range(count_at, 4)
    {
        return fail(cpu, WSAEFAULT);
    }
    if !cpu.bus.guest_probe(count_at, 4, true)
        || overlapped != 0 && !cpu.bus.guest_probe(overlapped, 20, true)
    {
        return None;
    }
    let answer = match blocked(cpu, id) {
        Some(to) if overlapped == 0 => Answer::Change(to),
        _ => answer(
            cpu,
            id,
            code,
            input,
            in_size as usize,
            output,
            out_size as usize,
        ),
    };
    if overlapped != 0 {
        cpu.bus.guest_write_32(overlapped, STATUS_PENDING);
        cpu.bus.guest_write_32(overlapped + 4, 0);
    }
    match answer {
        Answer::Fault => None,
        Answer::Failed(error, count) => {
            cpu.bus.guest_write_32(count_at, count);
            fail(cpu, error)
        }
        Answer::Change(to) => {
            cpu.bus.guest_write_32(count_at, 0);
            wait_for_change(cpu, id, to, overlapped, routine)
        }
        Answer::Done(start, end) => {
            let count = (start.len() + end.len()) as u32;
            let end_at = output.wrapping_add(out_size).wrapping_sub(end.len() as u32);
            if !cpu.bus.guest_probe(output, start.len(), true)
                || !cpu.bus.guest_probe(end_at, end.len(), true)
            {
                return None;
            }
            cpu.bus.guest_write_bytes(output, &start);
            cpu.bus.guest_write_bytes(end_at, &end);
            cpu.bus.guest_write_32(count_at, count);
            if overlapped != 0 {
                let call = overlapped_call(cpu, id, overlapped, routine);
                if call.event.is_none() && routine == 0 {
                    // Windows sets an event that isn't there (8b).
                    set_error(cpu, ERROR_INVALID_HANDLE);
                }
                finish(cpu, call, 0, 0, count);
            }
            Some(0)
        }
    }
}

fn answer(
    cpu: &mut Cpu,
    id: u32,
    code: u32,
    input: u32,
    in_size: usize,
    output: u32,
    out_size: usize,
) -> Answer {
    match code {
        FIONBIO | SIO_MULTIPOINT_LOOPBACK | SIO_MULTICAST_SCOPE => {
            if in_size < 4 {
                return failed(WSAEFAULT);
            }
            let value = cpu.bus.guest_read_32(input);
            if cpu.bus.guest_faulted() {
                return Answer::Fault;
            }
            let set = match code {
                FIONBIO => set_nonblocking(cpu, id, value != 0),
                SIO_MULTICAST_SCOPE => set_scope(cpu, id, value),
                // As IP_MULTICAST_LOOP, which can't be set either.
                _ => Err(WSAENOPROTOOPT),
            };
            set.map_or_else(failed, |()| Answer::Done(Vec::new(), Vec::new()))
        }
        FIONREAD | SIOCATMARK if out_size < 4 => failed(WSAEFAULT),
        FIONREAD => Answer::Done(first_queued(cpu, id).to_le_bytes().to_vec(), Vec::new()),
        SIO_GET_QOS | SIO_GET_GROUP_QOS | SIO_SET_QOS | SIO_SET_GROUP_QOS => failed(WSAEOPNOTSUPP),
        SIO_GET_INTERFACE_LIST => {
            // As many whole entries as there is room for, with no error
            // for the rest (4d). When only the loopback's is left out,
            // the last error is 26 (ERROR_NOT_DOS_DISK) all the same.
            let mut list = interfaces(lan_address(cpu));
            let room = out_size / INTERFACE_INFO * INTERFACE_INFO;
            if room + INTERFACE_INFO == list.len() {
                set_error(cpu, ERROR_NOT_DOS_DISK);
            }
            list.truncate(room);
            Answer::Done(list, Vec::new())
        }
        SIO_ROUTING_INTERFACE_QUERY | SIO_ROUTING_INTERFACE_CHANGE => {
            let query = code == SIO_ROUTING_INTERFACE_QUERY;
            if in_size < SOCKADDR_LEN || query && out_size < SOCKADDR_LEN {
                return failed(WSAEFAULT);
            }
            let to = match read_sockaddr(cpu, input, in_size as u32) {
                Ok(to) => *to.ip(),
                Err(Some(error)) => return failed(error),
                Err(None) => return Answer::Fault,
            };
            if !query {
                return Answer::Change(Some(u32::from(to)));
            }
            match interface_to(cpu, to) {
                Some(from) => Answer::Done(sockaddr(from).to_vec(), Vec::new()),
                None => failed(WSAENETUNREACH),
            }
        }
        SIO_ADDRESS_LIST_QUERY => address_list(lan_address(cpu), output, out_size),
        SIO_ADDRESS_LIST_CHANGE => Answer::Change(None),
        _ => failed(WSAEINVAL),
    }
}

/// FIONBIO's 0 fails while events are selected (2j).
pub(super) fn set_nonblocking(cpu: &mut Cpu, id: u32, on: bool) -> Result<(), u32> {
    if let Some(s) = stream(cpu, id) {
        if !on && s.select.mask != 0 {
            return Err(WSAEINVAL);
        }
        s.nonblocking = on;
    } else if let Some(s) = owned(cpu, id) {
        if !on && s.select.mask != 0 {
            return Err(WSAEINVAL);
        }
        s.nonblocking = on;
    }
    Ok(())
}

/// The size of the first datagram queued, which one recv reads.
pub(super) fn first_queued(cpu: &mut Cpu, id: u32) -> u32 {
    owned(cpu, id)
        .and_then(|s| s.queue.front())
        .map_or(0, |d| d.data.len() as u32)
}

/// SIO_MULTICAST_SCOPE sets what IP_MULTICAST_TTL does, on a bound
/// datagram socket alone.
fn set_scope(cpu: &mut Cpu, id: u32, value: u32) -> Result<(), u32> {
    let Some(socket) = owned(cpu, id) else {
        return Err(WSAENOPROTOOPT);
    };
    if socket.local.is_none() {
        return Err(WSAEINVAL);
    }
    socket.multicast_ttl = value;
    Ok(())
}

/// `address` as a SOCKADDR_IN without a port.
fn sockaddr(address: Ipv4Addr) -> [u8; SOCKADDR_LEN] {
    let mut bytes = [0; SOCKADDR_LEN];
    bytes[0] = super::super::AF_INET as u8;
    bytes[4..8].copy_from_slice(&address.octets());
    bytes
}

/// SIO_GET_INTERFACE_LIST's entries: the network card's, which a machine
/// has once it was in a LAN room, the dial-up adapter's, without an
/// address as it isn't connected, and the loopback's.
fn interfaces(own: Option<Ipv4Addr>) -> Vec<u8> {
    let none = Ipv4Addr::UNSPECIFIED;
    let mut list = Vec::new();
    let card = own.map(|own| (IFF_LAN, own, Ipv4Addr::new(255, 0, 0, 0)));
    let others = [
        (IFF_LAN, none, none),
        (
            IFF_LOOPBACK,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(255, 0, 0, 0),
        ),
    ];
    for (flags, address, mask) in card.into_iter().chain(others) {
        list.extend(flags.to_le_bytes());
        for part in [address, Ipv4Addr::BROADCAST, mask] {
            // A sockaddr_gen is 24 bytes, a SOCKADDR_IN 16 of them.
            list.extend(sockaddr(part));
            list.extend([0; 8]);
        }
    }
    list
}

/// SIO_ADDRESS_LIST_QUERY's SOCKET_ADDRESS_LIST in `room` bytes at `at`:
/// the count, a pointer and a length for each address, and the addresses
/// at the end of the buffer, with the bytes between left alone (4b). The
/// size it needs when it doesn't fit.
fn address_list(own: Option<Ipv4Addr>, at: u32, room: usize) -> Answer {
    let mut list = (own.is_some() as u32).to_le_bytes().to_vec();
    let mut addresses = Vec::new();
    if let Some(own) = own {
        let end = at.wrapping_add(room as u32);
        list.extend((end.wrapping_sub(SOCKADDR_LEN as u32)).to_le_bytes());
        list.extend((SOCKADDR_LEN as u32).to_le_bytes());
        addresses.extend(sockaddr(own));
    }
    let size = list.len() + addresses.len();
    if room < size {
        return Answer::Failed(WSAEFAULT, size as u32);
    }
    Answer::Done(list, addresses)
}

/// The address of the interface that reaches `to` (4a): the loopback's
/// for the machine's own, none for the limited broadcast, and the
/// network card's for the multicasts and the network's own addresses. No
/// other can be reached: the probe's machine has a gateway for them, and
/// the LAN room has none. Without a card only the first two can, as on
/// the probe's machine without one.
fn interface_to(cpu: &mut Cpu, to: Ipv4Addr) -> Option<Ipv4Addr> {
    let own = lan_address(cpu);
    if to.is_loopback() || Some(to) == own {
        return Some(Ipv4Addr::LOCALHOST);
    }
    if to.is_broadcast() {
        return Some(Ipv4Addr::UNSPECIFIED);
    }
    own.filter(|_| to.is_multicast() || in_network(cpu, to))
}

/// What the machine has now of what a change of `to` is about.
fn seen(cpu: &mut Cpu, to: Option<u32>) -> u32 {
    let address = match to {
        Some(to) => interface_to(cpu, Ipv4Addr::from(to)),
        None => lan_address(cpu),
    };
    address.map_or(0, u32::from)
}

/// The change that the running thread blocks in a call on `id` for.
fn blocked(cpu: &mut Cpu, id: u32) -> Option<Option<u32>> {
    let thread = current_tid(cpu);
    let change = sockets(cpu)
        .changes
        .iter()
        .find(|c| c.overlapped == 0 && c.thread == thread && c.socket == id)?;
    Some(change.to)
}

/// SIO_ADDRESS_LIST_CHANGE and SIO_ROUTING_INTERFACE_CHANGE. Without an
/// OVERLAPPED, WSAEWOULDBLOCK on a nonblocking socket, and a wait in the
/// call on a blocking one, which goes on when another thread makes the
/// socket nonblocking meanwhile (7).
/// With one, WSA_IO_PENDING on either (5h, 5k), any number of them at
/// once.
fn wait_for_change(
    cpu: &mut Cpu,
    id: u32,
    to: Option<u32>,
    overlapped: u32,
    routine: u32,
) -> Option<u32> {
    let now_seen = seen(cpu, to);
    if overlapped != 0 {
        let call = Change {
            to,
            seen: now_seen,
            ..overlapped_call(cpu, id, overlapped, routine)
        };
        sockets(cpu).changes.push(call);
        return fail(cpu, WSA_IO_PENDING);
    }
    let thread = current_tid(cpu);
    let changes = &mut sockets(cpu).changes;
    let under_way = changes
        .iter()
        .position(|c| c.overlapped == 0 && c.thread == thread && c.socket == id);
    if let Some(at) = under_way {
        if changes[at].seen != now_seen {
            changes.remove(at);
            return Some(0);
        }
    } else {
        let nonblocking = match stream(cpu, id) {
            Some(s) => s.nonblocking,
            None => owned(cpu, id)?.nonblocking,
        };
        if nonblocking {
            return fail(cpu, WSAEWOULDBLOCK);
        }
        sockets(cpu).changes.push(Change {
            socket: id,
            thread,
            to,
            seen: now_seen,
            ..Change::default()
        });
    }
    let due = cpu.bus.clock.now_micros() + BLOCK_POLL;
    crate::win32::kernel32::retry_at(cpu, Some(due));
    None
}

/// The overlapped call the running thread makes, with the OVERLAPPED's
/// event held, or the routine in its place.
fn overlapped_call(cpu: &mut Cpu, id: u32, overlapped: u32, routine: u32) -> Change {
    let handle = cpu.bus.guest_read_32(overlapped + 16);
    let event = (routine == 0)
        .then(|| crate::win32::object::event_of(cpu, handle))
        .flatten();
    if let Some(event) = event {
        crate::win32::object::objects(cpu).hold(event);
    }
    Change {
        socket: id,
        owner: crate::win32::process(cpu).id,
        thread: current_tid(cpu),
        overlapped,
        event,
        routine,
        ..Change::default()
    }
}

/// End the overlapped call `call`: its OVERLAPPED's status and count, and
/// its event set, or its routine queued for the thread that made the
/// call, whose next alertable wait runs it (5c, 5j).
fn finish(cpu: &mut Cpu, call: Change, status: u32, error: u32, count: u32) {
    let mut bytes = status.to_le_bytes().to_vec();
    bytes.extend(count.to_le_bytes());
    write_process_bytes(cpu, call.owner, call.overlapped, &bytes);
    if let Some(event) = call.event {
        crate::win32::winmm::callback::set_event(cpu, event);
    }
    release_event(cpu, call.event);
    if call.routine != 0 {
        let now = cpu.bus.clock.now_micros();
        let args = [error, count, call.overlapped, 0];
        let win32 = &mut cpu.bus.win32;
        if let Some(at) = crate::win32::thread::find(win32, call.thread) {
            crate::win32::thread::queue_call(win32, at, call.routine, &args, now);
            crate::win32::thread::schedule_waits(&mut cpu.bus);
        }
    }
}

/// End the overlapped calls whose interface or address has changed.
pub(super) fn poll_changes(cpu: &mut Cpu) {
    let mut i = 0;
    while let Some(change) = sockets(cpu).changes.get(i) {
        let (to, was) = (change.to, change.seen);
        if change.overlapped != 0 && seen(cpu, to) != was {
            let change = sockets(cpu).changes.remove(i);
            finish(cpu, change, 0, 0, 0);
        } else {
            i += 1;
        }
    }
}

/// End the calls that `which` names, with their socket, their thread or
/// Winsock: an overlapped one as cancelled, with its event set (5h to 5l,
/// 8e, 8g). closesocket, which has `routines`, also gives a routine
/// WSA_OPERATION_ABORTED (5j), and WSACleanup doesn't run it (8g).
pub(super) fn cancel(cpu: &mut Cpu, routines: bool, which: impl Fn(&Change) -> bool) {
    let (gone, rest) = std::mem::take(&mut *sockets(cpu).changes)
        .into_iter()
        .partition(|c: &Change| which(c));
    *sockets(cpu).changes = rest;
    for mut change in gone {
        if change.overlapped != 0 {
            if !routines {
                change.routine = 0;
            }
            finish(cpu, change, STATUS_CANCELLED, WSA_OPERATION_ABORTED, 0);
        }
    }
}

/// WSAGetOverlappedResult(socket, overlapped, transferred, wait, flags):
/// how a WSAIoctl with an OVERLAPPED went. Its status alone says whether
/// it is done, so a call that failed at once stays ERROR_IO_INCOMPLETE,
/// and a cancelled one counts as done (8a to 8e). With `wait` it waits for
/// the event of a call that is under way, which the program can set as
/// well, and without one it gives ERROR_INVALID_HANDLE (9). An event that
/// resets itself is reset by the wait, as by any other: that is from
/// CreateEvent's documentation, and the probe's events don't.
pub(in crate::win32) fn wsa_get_overlapped_result(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, overlapped, transferred, wait, flags] = args else {
        unreachable!()
    };
    poll(cpu);
    // A socket that closed while this call waits ends the wait as done
    // (9). The call runs again then, and knows it by the status. A new
    // call that waits looks the same and gets the same, which no probe
    // shows.
    let waited = wait != 0
        && range(overlapped, 20)
        && cpu.bus.guest_probe(overlapped, 20, false)
        && cpu.bus.guest_read_32(overlapped) == STATUS_CANCELLED;
    if !waited && stream(cpu, id).is_none() && (!started(cpu) || owned(cpu, id).is_none()) {
        let error = if started(cpu) {
            WSAENOTSOCK
        } else {
            WSANOTINITIALISED
        };
        set_error(cpu, error);
        return Some(0);
    }
    if !range(overlapped, 20) || !range(transferred, 4) || !range(flags, 4) {
        set_error(cpu, WSAEFAULT);
        return Some(0);
    }
    if !cpu.bus.guest_probe(overlapped, 20, false)
        || !cpu.bus.guest_probe(transferred, 4, true)
        || !cpu.bus.guest_probe(flags, 4, true)
    {
        return None;
    }
    let mut done = cpu.bus.guest_read_32(overlapped) != STATUS_PENDING;
    let mut error = WSA_IO_INCOMPLETE;
    if wait != 0 {
        let handle = cpu.bus.guest_read_32(overlapped + 16);
        match crate::win32::object::event_of(cpu, handle) {
            Some(event) => done |= wait_takes(cpu, event),
            None => error = ERROR_INVALID_HANDLE,
        }
    }
    if !done && wait != 0 && error != ERROR_INVALID_HANDLE {
        let due = cpu.bus.clock.now_micros() + BLOCK_POLL;
        crate::win32::kernel32::retry_at(cpu, Some(due));
        return None;
    }
    let count = if done {
        cpu.bus.guest_read_32(overlapped + 4)
    } else {
        0
    };
    cpu.bus.guest_write_32(transferred, count);
    cpu.bus.guest_write_32(flags, 0);
    if !done {
        set_error(cpu, error);
    }
    Some(u32::from(done))
}

/// Whether the event `event` is set. One that resets itself isn't any more
/// after it.
fn wait_takes(cpu: &mut Cpu, event: u32) -> bool {
    let object = crate::win32::object::objects(cpu).get_mut(event);
    let Some(crate::win32::object::Kind::Event { manual, signaled }) = object.map(|o| &mut o.kind)
    else {
        return false;
    };
    let set = *signaled;
    *signaled &= *manual;
    set
}
