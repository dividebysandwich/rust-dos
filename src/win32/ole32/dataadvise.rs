//! CreateDataAdviseHolder: the object that a data object keeps its
//! advise sinks in, to answer IDataObject::DAdvise, DUnadvise and
//! EnumDAdvise and to call the sinks' IAdviseSink::OnDataChange. ATL's
//! controls make one, Windows Media Player 6.4's among them.
//!
//! The holder lives in guest memory: after the interface's header, its
//! references, the number of its slots, the address of their array and
//! the last cookie it gave. A slot has the FORMATETC, the ADVF_ flags,
//! the sink (0 in a free slot) and its cookie. The FORMATETC's target
//! device is a copy of the holder's.
//!
//! The results, the references and the calls that the objects get are as
//! Windows 98 SE gives them (`fixtures/probe-ole-data`). A sink whose
//! IProxyManager answers wasn't probed, and nor were two sinks with a
//! target device, which each get data of their own here.

use super::{address_of, calls, dll_index, method, task_alloc, task_free, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN, S_FALSE, S_OK,
};
use crate::win32::task::{Next, Task};

const IID_IDATAADVISEHOLDER: Guid = Guid::new(0x110, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IENUMSTATDATA: Guid = Guid::new(0x105, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// What Advise asks each sink that is already there for.
const IID_IPROXYMANAGER: Guid = Guid::new(8, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// Unadvise's answer for a cookie that names no sink.
const OLE_E_NOCONNECTION: u32 = 0x8004_0004;
/// Advise's answer without a FORMATETC.
const DV_E_FORMATETC: u32 = 0x8004_0068;

const ADVF_NODATA: u32 = 1;
const ADVF_PRIMEFIRST: u32 = 2;
const ADVF_ONLYONCE: u32 = 4;
const ADVF_DATAONSTOP: u32 = 0x40;

/// IUnknown's methods, IAdviseSink's OnDataChange and IDataObject's
/// GetData.
const QUERY_INTERFACE: u32 = 0;
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
const ON_DATA_CHANGE: u32 = 3;
const GET_DATA: u32 = 3;

/// Where the holder's fields are, from its interface.
const REFS: u32 = com::HEADER;
const SLOTS: u32 = com::HEADER + 4;
const ARRAY: u32 = com::HEADER + 8;
const LAST_COOKIE: u32 = com::HEADER + 12;

/// A slot: the FORMATETC, with its target device second, and the rest.
const FORMATETC: u32 = 20;
const TARGET: u32 = 4;
const FLAGS: u32 = 20;
const SINK: u32 = 24;
const COOKIE: u32 = 28;
const SLOT: u32 = 32;

/// The slots a new array has, and how many more each growth adds.
const STEP: u32 = 4;

/// Where an enumerator's holder and place are, from its interface.
const HOLDER: u32 = com::HEADER + 4;
const AT: u32 = com::HEADER + 8;

fn is(cpu: &mut Cpu, this: u32, name: &str) -> bool {
    com::interface_of(cpu, dll_index(), this).is_some_and(|(v, _)| v == vtable(name))
}

fn is_holder(cpu: &mut Cpu, this: u32) -> bool {
    is(cpu, this, "IDataAdviseHolder")
}

/// A zeroed block of `size` bytes, or None.
fn alloc(cpu: &mut Cpu, size: u32) -> Option<u32> {
    let at = task_alloc(cpu, size);
    if at == 0 {
        return None;
    }
    cpu.bus.guest_fill(at, size as usize, 0);
    Some(at)
}

/// The addresses of the holder's slots.
fn slots(cpu: &mut Cpu, this: u32) -> impl Iterator<Item = u32> + use<> {
    let count = cpu.bus.guest_read_32(this + SLOTS);
    let array = cpu.bus.guest_read_32(this + ARRAY);
    (0..count).map(move |i| array + SLOT * i)
}

/// The slot at `slot`: its flags, sink and cookie.
fn read(cpu: &mut Cpu, slot: u32) -> (u32, u32, u32) {
    (
        cpu.bus.guest_read_32(slot + FLAGS),
        cpu.bus.guest_read_32(slot + SINK),
        cpu.bus.guest_read_32(slot + COOKIE),
    )
}

/// The slot of the sink with the cookie `cookie`, if the holder is there
/// and still has it.
fn slot_of(cpu: &mut Cpu, this: u32, cookie: u32) -> Option<u32> {
    if !is_holder(cpu, this) {
        return None;
    }
    slots(cpu, this).find(|&slot| {
        let (_, sink, its) = read(cpu, slot);
        sink != 0 && its == cookie
    })
}

/// Copy the FORMATETC at `from` to `to`, with a copy of its target
/// device; false when there is no memory for that.
fn copy_format(cpu: &mut Cpu, from: u32, to: u32) -> bool {
    let mut format = [0; FORMATETC as usize];
    cpu.bus.guest_read_bytes(from, &mut format);
    cpu.bus.guest_write_bytes(to, &format);
    let device = cpu.bus.guest_read_32(from + TARGET);
    if device == 0 {
        return true;
    }
    // A DVTARGETDEVICE starts with its size.
    let size = if cpu.bus.guest_probe(device, 4, false) {
        cpu.bus.guest_read_32(device)
    } else {
        0
    };
    let mut copy = 0;
    if size != 0 && cpu.bus.guest_probe(device, size as usize, false) {
        copy = task_alloc(cpu, size);
        if copy != 0 {
            let mut bytes = vec![0; size as usize];
            cpu.bus.guest_read_bytes(device, &mut bytes);
            cpu.bus.guest_write_bytes(copy, &bytes);
        }
    }
    cpu.bus.guest_write_32(to + TARGET, copy);
    copy != 0
}

/// Empty the slot: its sink, for the caller to release.
fn empty(cpu: &mut Cpu, slot: u32) -> u32 {
    let sink = cpu.bus.guest_read_32(slot + SINK);
    let device = cpu.bus.guest_read_32(slot + TARGET);
    task_free(cpu, device);
    cpu.bus.guest_fill(slot, SLOT as usize, 0);
    sink
}

/// The call of `sink`'s Release, if it has one.
fn release_call(cpu: &mut Cpu, sink: u32) -> Option<Vec<u32>> {
    let release = method(cpu, sink, RELEASE).filter(|&m| m != 0)?;
    Some(vec![release, sink])
}

/// CreateDataAdviseHolder(out): a new holder with no sinks and one
/// reference.
pub fn create_data_advise_holder(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let Some(this) = com::new_interface(cpu, dll_index(), vtable("IDataAdviseHolder"), 0, 16)
    else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

/// QueryInterface of the holder or the enumerator `name`, whose own
/// interface is `own`.
fn query(cpu: &mut Cpu, args: &[u32], name: &str, own: Guid) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !is(cpu, this, name) || iid != IID_IUNKNOWN && iid != own {
        return Some(E_NOINTERFACE);
    }
    count(cpu, this, 1);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

/// Add `change` to the references of `this`: how many there are then.
fn count(cpu: &mut Cpu, this: u32, change: i32) -> u32 {
    let refs = cpu.bus.guest_read_32(this + REFS);
    let refs = refs.saturating_add_signed(change);
    cpu.bus.guest_write_32(this + REFS, refs);
    refs
}

pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query(cpu, args, "IDataAdviseHolder", IID_IDATAADVISEHOLDER)
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_holder(cpu, args[0]) {
        return Some(0);
    }
    Some(count(cpu, args[0], 1))
}

/// Release(this): the last reference releases every sink and frees the
/// holder.
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_holder(cpu, this) {
        return Some(0);
    }
    let refs = count(cpu, this, -1);
    if refs != 0 {
        return Some(refs);
    }
    free_holder(cpu, this)
}

/// Free the holder and release its sinks: 0, what Release returns then.
fn free_holder(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let mut releases = Vec::new();
    for slot in slots(cpu, this) {
        let sink = empty(cpu, slot);
        if sink != 0 {
            releases.extend(release_call(cpu, sink));
        }
    }
    let array = cpu.bus.guest_read_32(this + ARRAY);
    task_free(cpu, array);
    com::free_interface(cpu, this);
    calls::call_list(cpu, 0, &releases)
}

/// A free slot of the holder, the array growing when there is none.
fn free_slot(cpu: &mut Cpu, this: u32) -> Option<u32> {
    if let Some(slot) = slots(cpu, this).find(|&s| cpu.bus.guest_read_32(s + SINK) == 0) {
        return Some(slot);
    }
    let count = cpu.bus.guest_read_32(this + SLOTS);
    let old = cpu.bus.guest_read_32(this + ARRAY);
    let grown = alloc(cpu, SLOT * (count + STEP))?;
    if count != 0 {
        let mut bytes = vec![0; (SLOT * count) as usize];
        cpu.bus.guest_read_bytes(old, &mut bytes);
        cpu.bus.guest_write_bytes(grown, &bytes);
    }
    task_free(cpu, old);
    cpu.bus.guest_write_32(this + SLOTS, count + STEP);
    cpu.bus.guest_write_32(this + ARRAY, grown);
    Some(grown + SLOT * count)
}

/// Unadvise(this, cookie): the sink of the cookie goes, and the holder's
/// reference to it. Cookie 0, which Advise gives for a sink that it
/// didn't keep, is accepted and does nothing.
pub fn unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, cookie] = args else {
        unreachable!()
    };
    if !is_holder(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if cookie == 0 {
        return Some(S_OK);
    }
    let Some(slot) = slot_of(cpu, this, cookie) else {
        return Some(OLE_E_NOCONNECTION);
    };
    let sink = empty(cpu, slot);
    let release = release_call(cpu, sink);
    calls::call_list(cpu, S_OK, &Vec::from_iter(release))
}

/// The task's scratch memory: a FORMATETC, a STGMEDIUM, an interface id
/// and an interface.
const S_FORMAT: u32 = 0;
const S_MEDIUM: u32 = 20;
const S_IID: u32 = 32;
const S_IFACE: u32 = 48;
const SCRATCH: u32 = 52;

/// The task's variables, after the function: whether it is Advise, the
/// holder, the data object, the flags (Advise's own, or those of the
/// slot being sent), the sink, the place for the cookie, the next slot
/// to look at, SendOnDataChange's flags and the slot's cookie.
const ADVISING: usize = 1;
const THIS: usize = 2;
const DATA: usize = 3;
const T_FLAGS: usize = 4;
const T_SINK: usize = 5;
const OUT: usize = 6;
const INDEX: usize = 7;
const SENT: usize = 8;
const T_COOKIE: usize = 9;

/// The task's steps: the start, GetData's, OnDataChange's and
/// ReleaseStgMedium's results, a sink's answer for IProxyManager and the
/// release of that, the end, the next sink to send to, and the next
/// medium to free.
const START: u16 = 0;
const GOT: u16 = 1;
const NOTIFIED: u16 = 2;
const FREED: u16 = 3;
const LOOK: u16 = 4;
const ASKED: u16 = 5;
const END: u16 = 6;
const NEXT_SINK: u16 = 7;
const FREE_DATA: u16 = 8;

/// From this variable on: what SendOnDataChange got from the data object,
/// each a FORMATETC and the STGMEDIUM, empty where GetData failed.
const GOTTEN: usize = 10;
const MEDIUM: usize = FORMATETC as usize / 4;
const ENTRY: usize = MEDIUM + 3;

/// Advise(this, data, format, flags, sink, cookie): keep the sink. With
/// ADVF_PRIMEFIRST it gets the data now, if the data object has it, and
/// with ADVF_ONLYONCE too it isn't kept, and the cookie is 0.
pub fn advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, data, format, flags, sink, out] = args else {
        unreachable!()
    };
    if !is_holder(cpu, this) || method(cpu, sink, ADD_REF).is_none_or(|m| m == 0) {
        return Some(E_INVALIDARG);
    }
    if format == 0 || !cpu.bus.guest_probe(format, FORMATETC as usize, false) {
        return Some(DV_E_FORMATETC);
    }
    let vars = vec![
        calls::DATA_ADVISE,
        1,
        this,
        data,
        flags,
        sink,
        out,
        0,
        format,
    ];
    calls::start(cpu, vars, SCRATCH)
}

/// SendOnDataChange(this, data, reserved, flags): each sink's
/// OnDataChange, with the data in its format unless it was advised with
/// ADVF_NODATA. The data object is asked once for each FORMATETC, and
/// the data goes when all sinks had it. With ADVF_DATAONSTOP only the
/// sinks advised with that are called, all with the data. Without it they
/// aren't, but for those that have ADVF_NODATA too.
pub fn send_on_data_change(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, data, _, flags] = args else {
        unreachable!()
    };
    if !is_holder(cpu, this) || data == 0 {
        return Some(E_INVALIDARG);
    }
    let vars = vec![calls::DATA_ADVISE, 0, this, data, 0, 0, 0, 0, flags, 0];
    calls::start(cpu, vars, SCRATCH)
}

/// A step of Advise or SendOnDataChange.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let advising = t.var(ADVISING) != 0;
    match t.step {
        START if advising => {
            // The caller's FORMATETC, which its variable gives here.
            let mut format = [0; FORMATETC as usize];
            cpu.bus.guest_read_bytes(t.var(SENT), &mut format);
            cpu.bus.guest_write_bytes(t.scratch + S_FORMAT, &format);
            if t.var(T_FLAGS) & ADVF_PRIMEFIRST != 0 && t.var(DATA) != 0 {
                get_data(cpu, t)
            } else {
                look(cpu, t)
            }
        }
        START | NEXT_SINK => next_sink(cpu, t),
        GOT => {
            let failed = value & 0x8000_0000 != 0;
            if failed {
                cpu.bus.guest_fill(t.scratch + S_MEDIUM, 12, 0);
            }
            // A sink that is being advised isn't told of data that isn't
            // there; one that is kept is told of the change without it.
            if advising {
                return if failed { primed(cpu, t) } else { notify(cpu, t) };
            }
            let entry = 4 * ENTRY as u32;
            for at in (0..entry).step_by(4) {
                t.vars.push(cpu.bus.guest_read_32(t.scratch + S_FORMAT + at));
            }
            // GetData may have taken the sink out of the holder, which let
            // go of it: it may be gone, so it isn't called.
            if slot_of(cpu, t.var(THIS), t.var(T_COOKIE)).is_none() {
                next_sink(cpu, t)
            } else {
                notify(cpu, t)
            }
        }
        NOTIFIED if advising => free_medium(t, FREED),
        NOTIFIED => sent(cpu, t),
        FREED => primed(cpu, t),
        FREE_DATA => free_data(cpu, t),
        LOOK => look(cpu, t),
        ASKED => {
            let proxy = cpu.bus.guest_read_32(t.scratch + S_IFACE);
            let release = if value & 0x8000_0000 == 0 && proxy != 0 {
                method(cpu, proxy, RELEASE).filter(|&m| m != 0)
            } else {
                None
            };
            match release {
                Some(release) => Next::call(release, &[proxy], LOOK),
                None => look(cpu, t),
            }
        }
        _ => Next::Done(S_OK),
    }
}

/// Ask the data object for the data of the scratch memory's FORMATETC,
/// or go on to the sink without it for ADVF_NODATA, which doesn't count
/// for a change sent with ADVF_DATAONSTOP.
fn get_data(cpu: &mut Cpu, t: &mut Task) -> Next {
    cpu.bus.guest_fill(t.scratch + S_MEDIUM, 12, 0);
    let advising = t.var(ADVISING) != 0;
    let stopping = !advising && t.var(SENT) & ADVF_DATAONSTOP != 0;
    if t.var(T_FLAGS) & ADVF_NODATA != 0 && !stopping {
        return notify(cpu, t);
    }
    if !advising {
        let format: Vec<u32> = (0..MEDIUM as u32)
            .map(|i| cpu.bus.guest_read_32(t.scratch + S_FORMAT + 4 * i))
            .collect();
        let gotten = t.vars.get(GOTTEN..).unwrap_or_default();
        let (entries, _) = gotten.as_chunks::<ENTRY>();
        // The clipboard format is a word, with two bytes of padding after it.
        let same = entries.iter().find(|e| {
            e[0] as u16 == format[0] as u16 && e[1..MEDIUM] == format[1..] && format[1] == 0
        });
        if let Some(&entry) = same {
            put_medium(cpu, t, &entry[MEDIUM..]);
            return notify(cpu, t);
        }
    }
    let data = t.var(DATA);
    match method(cpu, data, GET_DATA).filter(|&m| m != 0) {
        Some(get) => {
            let args = [data, t.scratch + S_FORMAT, t.scratch + S_MEDIUM];
            Next::call(get, &args, GOT)
        }
        None => Next::Done(E_INVALIDARG),
    }
}

fn notify(cpu: &mut Cpu, t: &mut Task) -> Next {
    let sink = t.var(T_SINK);
    match method(cpu, sink, ON_DATA_CHANGE).filter(|&m| m != 0) {
        Some(change) => {
            let args = [sink, t.scratch + S_FORMAT, t.scratch + S_MEDIUM];
            Next::call(change, &args, NOTIFIED)
        }
        None => Next::Done(E_INVALIDARG),
    }
}

/// Free what the data object put in the scratch memory's STGMEDIUM.
fn free_medium(t: &Task, step: u16) -> Next {
    let free = address_of("ReleaseStgMedium");
    Next::call(free, &[t.scratch + S_MEDIUM], step)
}

fn put_medium(cpu: &mut Cpu, t: &Task, medium: &[u32]) {
    for (i, &field) in medium.iter().enumerate() {
        cpu.bus
            .guest_write_32(t.scratch + S_MEDIUM + 4 * i as u32, field);
    }
}

/// Every sink had the change: free the data, in the order it came.
fn free_data(cpu: &mut Cpu, t: &mut Task) -> Next {
    while t.vars.len() >= GOTTEN + ENTRY {
        let entry: Vec<u32> = t.vars.drain(GOTTEN..GOTTEN + ENTRY).collect();
        if entry[MEDIUM..] != [0; 3] {
            put_medium(cpu, t, &entry[MEDIUM..]);
            return free_medium(t, FREE_DATA);
        }
    }
    Next::Done(S_OK)
}

/// Advise has given the sink its first data, or found none.
fn primed(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.var(T_FLAGS) & ADVF_ONLYONCE != 0 {
        let out = t.var(OUT);
        if out != 0 {
            com::write_out(cpu, out, 0);
        }
        return Next::Done(S_OK);
    }
    look(cpu, t)
}

/// Advise asks each sink that the holder has for IProxyManager, and then
/// puts the new one in the first free slot.
fn look(cpu: &mut Cpu, t: &mut Task) -> Next {
    let this = t.var(THIS);
    if !is_holder(cpu, this) {
        return Next::Done(E_INVALIDARG);
    }
    for (i, slot) in slots(cpu, this).enumerate().skip(t.var(INDEX) as usize) {
        let sink = cpu.bus.guest_read_32(slot + SINK);
        let Some(ask) = method(cpu, sink, QUERY_INTERFACE).filter(|&m| m != 0) else {
            continue;
        };
        t.set(INDEX, i as u32 + 1);
        IID_IPROXYMANAGER.write(cpu, t.scratch + S_IID);
        cpu.bus.guest_write_32(t.scratch + S_IFACE, 0);
        return Next::call(ask, &[sink, t.scratch + S_IID, t.scratch + S_IFACE], ASKED);
    }
    let Some(slot) = free_slot(cpu, this) else {
        return Next::Done(E_OUTOFMEMORY);
    };
    if !copy_format(cpu, t.scratch + S_FORMAT, slot) {
        cpu.bus.guest_fill(slot, SLOT as usize, 0);
        return Next::Done(E_OUTOFMEMORY);
    }
    let (sink, out) = (t.var(T_SINK), t.var(OUT));
    let cookie = cpu
        .bus
        .guest_read_32(this + LAST_COOKIE)
        .wrapping_add(1)
        .max(1);
    cpu.bus.guest_write_32(this + LAST_COOKIE, cookie);
    cpu.bus.guest_write_32(slot + FLAGS, t.var(T_FLAGS));
    cpu.bus.guest_write_32(slot + SINK, sink);
    cpu.bus.guest_write_32(slot + COOKIE, cookie);
    if out != 0 {
        com::write_out(cpu, out, cookie);
    }
    match method(cpu, sink, ADD_REF).filter(|&m| m != 0) {
        Some(add_ref) => Next::call(add_ref, &[sink], END),
        None => Next::Done(S_OK),
    }
}

/// SendOnDataChange goes on to the next sink that gets this change.
///
/// A sink's method, or the data object's, may change the holder, or
/// release its last reference: each step reads the slots again, and the
/// calls end once the holder is gone.
fn next_sink(cpu: &mut Cpu, t: &mut Task) -> Next {
    let this = t.var(THIS);
    if !is_holder(cpu, this) {
        return free_data(cpu, t);
    }
    let stopping = t.var(SENT) & ADVF_DATAONSTOP != 0;
    for (i, slot) in slots(cpu, this).enumerate().skip(t.var(INDEX) as usize) {
        let (flags, sink, cookie) = read(cpu, slot);
        let called = match flags & (ADVF_DATAONSTOP | ADVF_NODATA) {
            ADVF_DATAONSTOP => stopping,
            0 | ADVF_NODATA => !stopping,
            _ => true,
        };
        if sink == 0 || !called {
            continue;
        }
        t.set(INDEX, i as u32 + 1);
        t.set(T_FLAGS, flags);
        t.set(T_SINK, sink);
        t.set(T_COOKIE, cookie);
        let mut format = [0; FORMATETC as usize];
        cpu.bus.guest_read_bytes(slot, &mut format);
        cpu.bus.guest_write_bytes(t.scratch + S_FORMAT, &format);
        return get_data(cpu, t);
    }
    free_data(cpu, t)
}

/// A sink has had the change: one advised with ADVF_ONLYONCE goes, if its
/// slot still has it.
fn sent(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.var(T_FLAGS) & ADVF_ONLYONCE == 0 {
        return next_sink(cpu, t);
    }
    let found = slot_of(cpu, t.var(THIS), t.var(T_COOKIE));
    let release = found.and_then(|slot| {
        let sink = empty(cpu, slot);
        release_call(cpu, sink)
    });
    match release {
        Some(call) => Next::call(call[0], &call[1..], NEXT_SINK),
        None => next_sink(cpu, t),
    }
}

/// EnumAdvise(this, out): an enumerator of the holder's sinks, which
/// keeps the holder.
pub fn enum_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    if !is_holder(cpu, this) {
        return Some(E_INVALIDARG);
    }
    new_enumerator(cpu, this, 0, out)
}

fn new_enumerator(cpu: &mut Cpu, holder: u32, at: u32, out: u32) -> Option<u32> {
    let Some(new) = com::new_interface(cpu, dll_index(), vtable("IEnumSTATDATA"), 0, 12) else {
        return Some(E_OUTOFMEMORY);
    };
    count(cpu, holder, 1);
    cpu.bus.guest_write_32(new + REFS, 1);
    cpu.bus.guest_write_32(new + HOLDER, holder);
    cpu.bus.guest_write_32(new + AT, at);
    com::write_out(cpu, out, new);
    Some(S_OK)
}

fn is_enumerator(cpu: &mut Cpu, this: u32) -> bool {
    is(cpu, this, "IEnumSTATDATA")
}

pub fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query(cpu, args, "IEnumSTATDATA", IID_IENUMSTATDATA)
}

pub fn enum_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_enumerator(cpu, args[0]) {
        return Some(0);
    }
    Some(count(cpu, args[0], 1))
}

pub fn enum_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_enumerator(cpu, this) {
        return Some(0);
    }
    let refs = count(cpu, this, -1);
    if refs != 0 {
        return Some(refs);
    }
    let holder = cpu.bus.guest_read_32(this + HOLDER);
    com::free_interface(cpu, this);
    if is_holder(cpu, holder) && count(cpu, holder, -1) == 0 {
        return free_holder(cpu, holder);
    }
    Some(0)
}

/// The slots with a sink from the enumerator's place on, each with its
/// place.
fn left(cpu: &mut Cpu, this: u32) -> Vec<(u32, u32)> {
    let holder = cpu.bus.guest_read_32(this + HOLDER);
    let at = cpu.bus.guest_read_32(this + AT);
    let found = slots(cpu, holder).zip(0..).skip(at as usize);
    found
        .filter(|&(slot, _)| cpu.bus.guest_read_32(slot + SINK) != 0)
        .collect()
}

/// IEnumSTATDATA::Next(this, count, out, fetched): STATDATAs, each with a
/// reference of its sink for the caller; S_FALSE when fewer than `count`
/// are left.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, wanted, out, fetched] = args else {
        unreachable!()
    };
    if !is_enumerator(cpu, this) || out == 0 || (wanted != 1 && fetched == 0) {
        return Some(E_INVALIDARG);
    }
    let found = left(cpu, this);
    let mut references = Vec::new();
    let mut n = 0;
    for &(slot, i) in found.iter().take(wanted as usize) {
        // A STATDATA has a slot's fields with its flags after the format.
        let to = out + n * SLOT;
        if !cpu.bus.guest_probe(to, SLOT as usize, true) || !copy_format(cpu, slot, to) {
            break;
        }
        let (flags, sink, cookie) = read(cpu, slot);
        cpu.bus.guest_write_32(to + FLAGS, flags);
        cpu.bus.guest_write_32(to + SINK, sink);
        cpu.bus.guest_write_32(to + COOKIE, cookie);
        if let Some(add_ref) = method(cpu, sink, ADD_REF).filter(|&m| m != 0) {
            references.push(vec![add_ref, sink]);
        }
        cpu.bus.guest_write_32(this + AT, i + 1);
        n += 1;
    }
    if fetched != 0 {
        com::write_out(cpu, fetched, n);
    }
    let hr = if n == wanted { S_OK } else { S_FALSE };
    calls::call_list(cpu, hr, &references)
}

/// IEnumSTATDATA::Skip(this, count).
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, skipped] = args else {
        unreachable!()
    };
    if !is_enumerator(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let found = left(cpu, this);
    let last = found.iter().take(skipped as usize).next_back();
    if let Some(&(_, i)) = last {
        cpu.bus.guest_write_32(this + AT, i + 1);
    }
    let all = found.len() >= skipped as usize;
    Some(if all { S_OK } else { S_FALSE })
}

/// IEnumSTATDATA::Reset(this).
pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_enumerator(cpu, args[0]) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(args[0] + AT, 0);
    Some(S_OK)
}

/// IEnumSTATDATA::Clone(this, out): another enumerator at the same place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if !is_enumerator(cpu, this) || out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let holder = cpu.bus.guest_read_32(this + HOLDER);
    let at = cpu.bus.guest_read_32(this + AT);
    new_enumerator(cpu, holder, at, out)
}
