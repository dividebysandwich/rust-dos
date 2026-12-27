//! The connection points of OLE's standard font and picture objects
//! (font.rs, picture.rs): a program advises one of its sinks of an
//! object's changes through IConnectionPoint::Advise, and each property
//! put calls the sinks. A font has two points, for IPropertyNotifySink
//! and IFontEventsDisp; a picture one, for IPropertyNotifySink.
//!
//! A point's interface is a block of its own, its id the object's and its
//! extra word the object's kind and the point's place. Its references are
//! its object's, which keeps the point with it.
//!
//! What the methods do follows Wine's oleaut32/connpt.c (LGPL 2.1 or
//! later):
//!
//! Copyright 2000 Huw D M Davies for CodeWeavers

use super::{dll_index, font, picture, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{self, E_INVALIDARG, E_NOINTERFACE, E_POINTER, Guid, S_OK};
use crate::win32::task::{self, Next, Task};

/// The kinds of objects that have points, in a point's extra word.
pub const FONT: u32 = 0;
pub const PICTURE: u32 = 1;

pub const IID_ICONNECTIONPOINTCONTAINER: Guid = Guid::new(
    0xB196_B284,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const IID_ICONNECTIONPOINT: Guid = Guid::new(
    0xB196_B286,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
pub const IID_IPROPERTYNOTIFYSINK: Guid = Guid::new(
    0x9BFB_BC02,
    0xEFF1,
    0x101A,
    [0x84, 0xED, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
pub const IID_IFONTEVENTSDISP: Guid = Guid::new(
    0x4EF6_100A,
    0xAF88,
    0x11D0,
    [0x98, 0x46, 0x00, 0xC0, 0x4F, 0xC2, 0x99, 0x93],
);

/// HRESULTs.
pub const CONNECT_E_NOCONNECTION: u32 = 0x8004_0200;
const CONNECT_E_CANNOTCONNECT: u32 = 0x8004_0202;

/// IUnknown's QueryInterface and Release, IPropertyNotifySink's
/// OnChanged, IDispatch's Invoke.
const QUERY_INTERFACE: u32 = 0;
const RELEASE: u32 = 2;
const ON_CHANGED: u32 = 3;
const INVOKE: u32 = 6;

/// IFontEventsDisp's FontChanged, and IDispatch::Invoke's call of a
/// method.
const DISPID_FONT_CHANGED: u32 = 9;
const DISPATCH_METHOD: u32 = 1;
const VT_BSTR: u16 = 8;

/// The sink interface of the point `point` of an object of `kind`.
fn sink_iid(kind: u32, point: u32) -> Guid {
    if kind == FONT && point == font::FONT_EVENTS {
        IID_IFONTEVENTSDISP
    } else {
        IID_IPROPERTYNOTIFYSINK
    }
}

/// A new point of the object `id` of `kind`: its interface, or None when
/// the heap is full.
pub fn new_point(cpu: &mut Cpu, kind: u32, id: usize, point: u32) -> Option<u32> {
    let at = com::new_interface(cpu, dll_index(), vtable("IConnectionPoint"), id as u32, 4)?;
    cpu.bus.guest_write_32(at + com::HEADER, kind << 8 | point);
    Some(at)
}

/// The point `this` is: its object's kind and id, and its place.
fn point_of(cpu: &mut Cpu, this: u32) -> Option<(u32, usize, u32)> {
    let (v, id) = com::interface_of(cpu, dll_index(), this)?;
    if v != vtable("IConnectionPoint") {
        return None;
    }
    let word = cpu.bus.guest_read_32(this + com::HEADER);
    let (kind, point) = (word >> 8, word & 0xFF);
    sinks(cpu, kind, id as usize, point)?;
    Some((kind, id as usize, point))
}

/// The sinks of a point, by their cookies less one: the interface Advise
/// got from each sink, 0 for a free cookie. None when the object is gone.
fn sinks(cpu: &mut Cpu, kind: u32, id: usize, point: u32) -> Option<&mut Vec<u32>> {
    match kind {
        FONT => font::sinks(cpu, id, point),
        PICTURE => picture::sinks(cpu, id, point),
        _ => None,
    }
}

fn add_ref(cpu: &mut Cpu, kind: u32, id: usize) -> u32 {
    match kind {
        FONT => font::add_ref(cpu, id),
        _ => picture::add_ref(cpu, id),
    }
}

/// The calls that release each sink of `sinks`, for an object that goes.
pub fn release_calls(cpu: &mut Cpu, sinks: impl IntoIterator<Item = u32>) -> Vec<(u32, u32)> {
    sinks
        .into_iter()
        .filter(|&s| s != 0)
        .filter_map(|s| crate::win32::ole32::method(cpu, s, RELEASE).map(|m| (m, s)))
        .collect()
}

pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let (Some((kind, id, _)), Some(iid)) = (point_of(cpu, this), Guid::read(cpu, iid)) else {
        return Some(E_INVALIDARG);
    };
    if iid != IID_ICONNECTIONPOINT && iid != com::IID_IUNKNOWN {
        com::write_out(cpu, out, 0);
        return Some(E_NOINTERFACE);
    }
    add_ref(cpu, kind, id);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn method_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(point_of(cpu, args[0]).map_or(0, |(kind, id, _)| add_ref(cpu, kind, id)))
}

pub fn method_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match point_of(cpu, args[0]) {
        Some((FONT, id, _)) => font::release_ref(cpu, id),
        Some((_, id, _)) => picture::release_ref(cpu, id),
        None => Some(0),
    }
}

pub fn get_connection_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((kind, _, point)) = point_of(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    Some(if sink_iid(kind, point).write(cpu, args[1]) {
        S_OK
    } else {
        E_POINTER
    })
}

pub fn get_connection_point_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((kind, id, _)) = point_of(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    Some(match kind {
        FONT => font::query(cpu, id, &IID_ICONNECTIONPOINTCONTAINER, args[1]),
        _ => picture::query(cpu, id, &IID_ICONNECTIONPOINTCONTAINER, args[1]),
    })
}

/// Advise(this, sink, cookie): the sink's interface of the point's IID
/// is asked for and kept, its cookie the place it takes, from 1.
pub fn advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, sink, cookie] = args else {
        unreachable!()
    };
    let Some((kind, id, point)) = point_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    com::write_out(cpu, cookie, 0);
    let vars = vec![super::ADVISE, kind, id as u32, point, sink, cookie];
    task::start(cpu, task::OLEAUT32_OBJECTS, vars, A_SCRATCH)
}

/// ADVISE's scratch space: the sink interface's IID, and the interface
/// QueryInterface gives.
const A_IID: u32 = 0;
const A_OUT: u32 = 16;
const A_SCRATCH: u32 = 20;

/// ADVISE: variables the object's kind, its id, the point, the sink and
/// where the cookie goes.
pub fn advise_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let (kind, id, point, sink, cookie) =
        (t.var(1), t.var(2) as usize, t.var(3), t.var(4), t.var(5));
    match t.step {
        0 => {
            sink_iid(kind, point).write(cpu, s + A_IID);
            let Some(method) = crate::win32::ole32::method(cpu, sink, QUERY_INTERFACE) else {
                return Next::Done(CONNECT_E_CANNOTCONNECT);
            };
            Next::call(method, &[sink, s + A_IID, s + A_OUT], 1)
        }
        1 => {
            let got = cpu.bus.guest_read_32(s + A_OUT);
            if value >> 31 != 0 || got == 0 {
                return Next::Done(CONNECT_E_CANNOTCONNECT);
            }
            let Some(sinks) = sinks(cpu, kind, id, point) else {
                // The object went during QueryInterface: the reference it
                // gave goes too.
                return match crate::win32::ole32::method(cpu, got, RELEASE) {
                    Some(release) => Next::call(release, &[got], 2),
                    None => Next::Done(CONNECT_E_CANNOTCONNECT),
                };
            };
            let i = match sinks.iter().position(|&x| x == 0) {
                Some(i) => {
                    sinks[i] = got;
                    i
                }
                None => {
                    sinks.push(got);
                    sinks.len() - 1
                }
            };
            com::write_out(cpu, cookie, i as u32 + 1);
            Next::Done(S_OK)
        }
        _ => Next::Done(CONNECT_E_CANNOTCONNECT),
    }
}

/// Unadvise(this, cookie): the sink of the cookie is released.
pub fn unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, cookie] = args else {
        unreachable!()
    };
    let Some((kind, id, point)) = point_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let sinks = sinks(cpu, kind, id, point).expect("a point's sinks");
    if cookie == 0 || cookie as usize > sinks.len() {
        return Some(E_INVALIDARG);
    }
    let sink = std::mem::take(&mut sinks[cookie as usize - 1]);
    if sink == 0 {
        return Some(CONNECT_E_NOCONNECTION);
    }
    let calls = release_calls(cpu, [sink]);
    crate::win32::ole32::call_all(cpu, S_OK, &calls)
}

/// EnumConnections(this, out): an enumerator of the point's sinks and
/// their cookies, which holds a reference to each sink, an empty one
/// with no sinks, as on Windows 98 SE (fixtures/probe-fontdisp-win98).
pub fn enum_connections(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let Some((kind, id, point)) = point_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    let list: Vec<(u32, u32)> = sinks(cpu, kind, id, point)
        .expect("a point's sinks")
        .iter()
        .enumerate()
        .filter(|&(_, &s)| s != 0)
        .map(|(i, &s)| (s, i as u32 + 1))
        .collect();
    new_enum(cpu, &list, 0, out)
}

/// An IEnumConnections's block after its header: its references, its
/// place, its count, then each CONNECTDATA (the sink and its cookie).
const E_REFS: u32 = com::HEADER;
const E_AT: u32 = com::HEADER + 4;
const E_COUNT: u32 = com::HEADER + 8;
const E_LIST: u32 = com::HEADER + 12;

const IID_IENUMCONNECTIONS: Guid = Guid::new(
    0xB196_B287,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const ADD_REF: u32 = 1;
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// A new enumerator of `list` at `at`, put at `out`; it adds a reference
/// to each sink.
fn new_enum(cpu: &mut Cpu, list: &[(u32, u32)], at: u32, out: u32) -> Option<u32> {
    let size = 12 + 8 * list.len() as u32;
    let Some(this) =
        com::new_interface(cpu, dll_index(), vtable("IEnumConnections"), 0, size)
    else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(this + E_REFS, 1);
    cpu.bus.guest_write_32(this + E_AT, at);
    cpu.bus.guest_write_32(this + E_COUNT, list.len() as u32);
    for (i, &(sink, cookie)) in list.iter().enumerate() {
        cpu.bus.guest_write_32(this + E_LIST + 8 * i as u32, sink);
        cpu.bus.guest_write_32(this + E_LIST + 8 * i as u32 + 4, cookie);
    }
    com::write_out(cpu, out, this);
    let calls = method_calls(cpu, list.iter().map(|&(s, _)| s), ADD_REF);
    crate::win32::ole32::call_all(cpu, S_OK, &calls)
}

/// The calls of the method `index` of each of `objects`.
fn method_calls(cpu: &mut Cpu, objects: impl IntoIterator<Item = u32>, index: u32) -> Vec<(u32, u32)> {
    objects
        .into_iter()
        .filter_map(|s| crate::win32::ole32::method(cpu, s, index).map(|m| (m, s)))
        .collect()
}

/// Whether `this` is an IEnumConnections.
fn is_enum(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this)
        .is_some_and(|(v, _)| v == vtable("IEnumConnections"))
}

/// The sinks and cookies of the enumerator `this`.
fn enum_list(cpu: &mut Cpu, this: u32) -> Vec<(u32, u32)> {
    let n = cpu.bus.guest_read_32(this + E_COUNT);
    (0..n)
        .map(|i| {
            let at = this + E_LIST + 8 * i;
            (cpu.bus.guest_read_32(at), cpu.bus.guest_read_32(at + 4))
        })
        .collect()
}

pub fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    let Some(iid) = Guid::read(cpu, iid).filter(|_| is_enum(cpu, this)) else {
        return Some(E_INVALIDARG);
    };
    if iid != IID_IENUMCONNECTIONS && iid != com::IID_IUNKNOWN {
        com::write_out(cpu, out, 0);
        return Some(E_NOINTERFACE);
    }
    enum_add_ref(cpu, &[this]);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn enum_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_enum(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + E_REFS) + 1;
    cpu.bus.guest_write_32(this + E_REFS, refs);
    Some(refs)
}

/// Release(this): the last reference frees the enumerator and releases
/// its sinks.
pub fn enum_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_enum(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + E_REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + E_REFS, refs);
    if refs != 0 {
        return Some(refs);
    }
    let list = enum_list(cpu, this);
    com::free_interface(cpu, this);
    let calls = release_calls(cpu, list.into_iter().map(|(s, _)| s));
    crate::win32::ole32::call_all(cpu, 0, &calls)
}

/// Next(this, count, out, fetched): up to `count` CONNECTDATAs, each
/// sink with a reference for the caller. Windows 98 SE's returns S_OK
/// however many were left, and E_INVALIDARG with no `fetched`.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, count, out, fetched] = args else {
        unreachable!()
    };
    if !is_enum(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if out == 0 || fetched == 0 {
        return Some(E_INVALIDARG);
    }
    let list = enum_list(cpu, this);
    let at = cpu.bus.guest_read_32(this + E_AT) as usize;
    let given: Vec<(u32, u32)> = list.iter().skip(at).take(count as usize).copied().collect();
    if !cpu.bus.guest_probe(out, 8 * given.len(), true) {
        return Some(E_POINTER);
    }
    for (i, &(sink, cookie)) in given.iter().enumerate() {
        cpu.bus.guest_write_32(out + 8 * i as u32, sink);
        cpu.bus.guest_write_32(out + 8 * i as u32 + 4, cookie);
    }
    cpu.bus.guest_write_32(this + E_AT, (at + given.len()) as u32);
    com::write_out(cpu, fetched, given.len() as u32);
    let calls = method_calls(cpu, given.iter().map(|&(s, _)| s), ADD_REF);
    crate::win32::ole32::call_all(cpu, S_OK, &calls)
}

/// Skip(this, count): S_OK, the place at the end when fewer than `count`
/// were left, as on Windows 98 SE.
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, count] = args else { unreachable!() };
    if !is_enum(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let n = cpu.bus.guest_read_32(this + E_COUNT);
    let at = cpu.bus.guest_read_32(this + E_AT);
    let left = n.saturating_sub(at);
    cpu.bus.guest_write_32(this + E_AT, at + count.min(left));
    Some(S_OK)
}

pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_enum(cpu, args[0]) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(args[0] + E_AT, 0);
    Some(S_OK)
}

/// Clone(this, out): another enumerator of the same sinks at the same
/// place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if !is_enum(cpu, this) {
        return Some(E_INVALIDARG);
    }
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    let list = enum_list(cpu, this);
    let at = cpu.bus.guest_read_32(this + E_AT);
    new_enum(cpu, &list, at, out)
}

/// A property `dispid` of the object `id` of `kind` changed: its
/// IPropertyNotifySinks hear of it through OnChanged, then its
/// IFontEventsDisps through FontChanged with the property's name `name`.
/// S_OK when they have.
pub fn notify(
    cpu: &mut Cpu,
    kind: u32,
    id: usize,
    dispid: u32,
    notify: &[u32],
    events: &[u32],
    name: &str,
) -> Option<u32> {
    let notify: Vec<u32> = notify.iter().copied().filter(|&s| s != 0).collect();
    let events: Vec<u32> = events.iter().copied().filter(|&s| s != 0).collect();
    if notify.is_empty() && events.is_empty() {
        return Some(S_OK);
    }
    let name = if events.is_empty() {
        0
    } else {
        super::new_bstr(cpu, name)
    };
    let mut vars = vec![
        super::NOTIFY,
        dispid,
        name,
        notify.len() as u32,
        kind,
        id as u32,
    ];
    vars.extend(notify);
    vars.extend(events);
    task::start(cpu, task::OLEAUT32_OBJECTS, vars, N_SCRATCH)
}

/// NOTIFY's scratch space: IID_NULL, the FontChanged argument's VARIANT
/// and its DISPPARAMS.
const N_IID: u32 = 0;
const N_ARG: u32 = 16;
const N_PARAMS: u32 = 32;
const N_SCRATCH: u32 = 48;

/// NOTIFY: variables the DISPID, the name's BSTR (0 without
/// IFontEventsDisps), the count of IPropertyNotifySinks, the object's
/// kind and id, and the sinks, those first. The list holds no references
/// of its own, so a sink an earlier sink's call unadvised, which went
/// with its last reference, is passed over.
pub fn notify_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    const FIRST: usize = 6;
    let (dispid, name, notify) = (t.var(1), t.var(2), t.var(3) as usize);
    let (kind, id) = (t.var(4), t.var(5) as usize);
    let mut step = t.step as usize;
    let sink = loop {
        let i = FIRST + step;
        if i >= t.vars.len() {
            if name != 0 {
                super::free_bstr(cpu, name);
            }
            return Next::Done(S_OK);
        }
        // The IPropertyNotifySinks are those of the first point.
        let point = if step < notify { 0 } else { font::FONT_EVENTS };
        step += 1;
        let sink = t.vars[i];
        if sinks(cpu, kind, id, point).is_some_and(|s| s.contains(&sink)) {
            break sink;
        }
    };
    let next = step as u16;
    if step <= notify {
        let method = crate::win32::ole32::method(cpu, sink, ON_CHANGED).unwrap_or(0);
        return Next::call(method, &[sink, dispid], next);
    }
    let s = t.scratch;
    cpu.bus.guest_fill(s, N_SCRATCH as usize, 0);
    cpu.bus.guest_write_16(s + N_ARG, VT_BSTR);
    cpu.bus.guest_write_32(s + N_ARG + 8, name);
    cpu.bus.guest_write_32(s + N_PARAMS, s + N_ARG);
    cpu.bus.guest_write_32(s + N_PARAMS + 8, 1);
    let method = crate::win32::ole32::method(cpu, sink, INVOKE).unwrap_or(0);
    Next::call(
        method,
        &[
            sink,
            DISPID_FONT_CHANGED,
            s + N_IID,
            0,
            DISPATCH_METHOD,
            s + N_PARAMS,
            0,
            0,
            0,
        ],
        next,
    )
}
