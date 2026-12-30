//! The standalone MPEG Layer-3 transform. Kar2ouche connects its own
//! source and renderer directly to In and Out, without a filter graph.
//! See fixtures/probe-dshow-layer3 for the Windows 98 SE calls.

use super::filter::{MediaType, call_method as call, fourcc_subtype};
use super::*;
use crate::win32::dmusic::{read_wide, write_wide};
use crate::win32::task::{self, Next, Task};

pub const CLASS: Guid = guid(
    0x38be3000,
    0xdbf4,
    0x11d0,
    [0x86, 0x0e, 0, 0xa0, 0x24, 0xcf, 0xef, 0x6d],
);
#[cfg(feature = "cdaudio")]
pub static CLASSES: &[com::Class] = &[com::Class {
    clsid: CLASS,
    dll: "QUARTZ.DLL",
    name: "MPEG Layer-3 Decoder",
    create: |cpu, iid, out| {
        let id = add(
            cpu,
            Kind::Layer3 {
                d: Decoder::default(),
            },
        );
        give_new(cpu, id, iid, out)
    },
}];

pub(super) const FILTER: Iface = Iface(D_AMSTREAM, 6);
const INPUT: Iface = Iface(D_AMSTREAM, 7);
const OUTPUT: Iface = Iface(D_AMSTREAM, 8);
const MEMORY: Iface = Iface(D_AMSTREAM, 9);
const PINS: Iface = Iface(D_AMSTREAM, 10);
const TYPES: Iface = Iface(D_AMSTREAM, 11);
const WAVE: Guid = guid(
    0x05589f81,
    0xc356,
    0x11ce,
    [0xbf, 1, 0, 0xaa, 0, 0x55, 0x59, 0x5a],
);
const AUDIO: Guid = fourcc_subtype(0x73647561);
const TYPE_REJECTED: u32 = 0x8004022a;

#[derive(Clone, Debug, Default)]
pub struct Decoder {
    state: u32,
    clock: u32,
    graph: u32,
    name: String,
    source: u32,
    sink: u32,
    receiver: u32,
    input_allocator: u32,
    output_allocator: u32,
    output_header: Vec<u8>,
    output_format: Vec<u8>,
    capacity: u32,
    header: Vec<u8>,
    format: Vec<u8>,
    // These remain set across guest callbacks. A callback can call
    // either pin before its caller resumes.
    transitioning: bool,
    receiving: bool,
    cancelled: bool,
    stream: Stream,
}
crate::state_fields!(Decoder {
    state,
    clock,
    graph,
    name,
    source,
    sink,
    receiver,
    input_allocator,
    output_allocator,
    output_header,
    output_format,
    capacity,
    header,
    format,
    transitioning,
    receiving,
    cancelled,
    stream
});

#[derive(Clone, Debug, Default)]
struct Stream {
    partial: Vec<u8>,
    history: Vec<Vec<u8>>,
    pcm: Vec<u8>,
    frames: Vec<(u32, u32)>,
    time: i64,
}
crate::state_fields!(Stream {
    partial,
    history,
    pcm,
    frames,
    time
});

#[derive(Clone, Debug, Default)]
pub struct Enumerator {
    pub owner: u32,
    pins: bool,
    output: bool,
    index: u32,
}
crate::state_fields!(Enumerator {
    owner,
    pins,
    output,
    index
});

impl Enumerator {
    pub(super) fn interfaces(&self) -> &'static [(Guid, Iface)] {
        if self.pins {
            &[(IID_IENUM_PINS, PINS)]
        } else {
            &[(IID_IENUM_MEDIA_TYPES, TYPES)]
        }
    }
}

fn object(cpu: &mut Cpu, this: u32) -> u32 {
    object_of(cpu, this).unwrap_or(0)
}

fn decoder(cpu: &mut Cpu, id: u32) -> Option<&mut Decoder> {
    match kind(cpu, id)? {
        Kind::Layer3 { d } => Some(d),
        _ => None,
    }
}

fn filter_of(cpu: &mut Cpu, this: u32) -> Option<&mut Decoder> {
    let id = object(cpu, this);
    decoder(cpu, id)
}

fn output(cpu: &mut Cpu, this: u32) -> bool {
    interface(cpu, this).is_some_and(|(_, v)| v == OUTPUT)
}

fn pin_name(cpu: &mut Cpu, this: u32) -> &'static str {
    if output(cpu, this) { "Out" } else { "In" }
}

fn pin(cpu: &mut Cpu, id: u32, v: Iface, out: u32) -> u32 {
    if put32(cpu, out, 0).is_err() {
        return E_POINTER;
    }
    let Some(at) = block(cpu, id, v) else {
        return E_OUTOFMEMORY;
    };
    hold(cpu, id);
    cpu.bus.guest_write_32(out, at);
    S_OK
}

// Both pins share the lifetime of the filter. Each has its own IUnknown.
pub(super) fn query_pin(cpu: &mut Cpu, this: u32, id: u32, iid: &Guid, out: u32) -> Option<u32> {
    if !matches!(kind(cpu, id), Some(Kind::Layer3 { .. })) {
        return None;
    }
    let (_, v) = interface(cpu, this)?;
    if v == FILTER {
        return None;
    }
    let iface = if *iid == com::IID_IUNKNOWN || *iid == IID_IPIN {
        if v == OUTPUT { OUTPUT } else { INPUT }
    } else if v != OUTPUT && *iid == IID_IMEM_INPUT_PIN {
        MEMORY
    } else {
        com::write_out(cpu, out, 0);
        return Some(E_NOINTERFACE);
    };
    Some(pin(cpu, id, iface, out))
}

pub fn find_pin(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    if a[1] == 0 || put32(cpu, a[2], 0).is_err() {
        return Some(E_POINTER);
    }
    let v = match read_wide(cpu, a[1], 128).as_str() {
        "In" => INPUT,
        "Out" => OUTPUT,
        _ => return Some(VFW_E_NOT_FOUND),
    };
    let id = object(cpu, a[0]);
    Some(pin(cpu, id, v, a[2]))
}

pub fn get_class_id(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    Some(if CLASS.write(cpu, a[1]) {
        S_OK
    } else {
        E_POINTER
    })
}

fn write(cpu: &mut Cpu, out: u32, value: u32) -> Option<u32> {
    Some(put32(cpu, out, value).map_or_else(|e| e, |_| S_OK))
}

pub fn get_state(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let state = filter_of(cpu, a[0])?.state;
    write(cpu, a[2], state)
}

pub fn query_direction(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let dir = output(cpu, a[0]);
    write(cpu, a[1], dir as u32)
}

pub fn query_id(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let name = pin_name(cpu, a[0]);
    if put32(cpu, a[1], 0).is_err() {
        return Some(E_POINTER);
    }
    let at = crate::win32::ole32::task_alloc(cpu, (name.len() as u32 + 1) * 2);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    write_wide(cpu, at, name, name.len() + 1);
    write(cpu, a[1], at)
}

pub fn query_pin_info(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let at = a[1];
    if at == 0 || !cpu.bus.guest_probe(at, 264, true) {
        return Some(E_POINTER);
    }
    let id = object(cpu, a[0]);
    let name = pin_name(cpu, a[0]);
    write_wide(cpu, at + 8, name, 128);
    cpu.bus.guest_write_32(at + 4, (name == "Out") as u32);
    Some(give(cpu, id, &IID_IBASE_FILTER, at))
}

pub fn join_filter_graph(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let name = if a[2] == 0 {
        String::new()
    } else {
        read_wide(cpu, a[2], 128)
    };
    let d = filter_of(cpu, a[0])?;
    d.graph = a[1];
    d.name = name;
    Some(S_OK)
}

pub fn query_filter_info(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    if a[1] == 0 || !cpu.bus.guest_probe(a[1], 260, true) {
        return Some(E_POINTER);
    }
    let d = filter_of(cpu, a[0])?;
    let (name, graph) = (d.name.clone(), d.graph);
    write_wide(cpu, a[1], &name, 128);
    give_peer(cpu, a[1] + 256, graph)
}

impl Decoder {
    fn channels(&self) -> u16 {
        u16::from_le_bytes([self.format[2], self.format[3]])
    }
    fn rate(&self) -> u32 {
        u32::from_le_bytes(self.format[4..8].try_into().unwrap())
    }
    fn pcm_type(&self) -> Option<MediaType> {
        if self.source == 0 || self.format.len() < 16 {
            return None;
        }
        Self::pcm(self.rate(), self.channels())
    }

    // Out keeps its negotiated type until its own Disconnect. The
    // enumerator, on the other hand, follows the current input.
    fn output_type(&self) -> MediaType {
        MediaType {
            head: self.output_header.clone(),
            format: self.output_format.clone(),
        }
    }

    fn pcm(rate: u32, ch: u16) -> Option<MediaType> {
        // Windows enumerates even a zero rate or zero channels.
        // A zero-size sample is marked variable and given size one.
        let mut head = vec![0; 72];
        head[..16].copy_from_slice(&AUDIO.0);
        head[16..32].copy_from_slice(&fourcc_subtype(1).0);
        head[32] = u8::from(ch != 0);
        let frame_size = if rate < 32000 { 576 } else { 1152 } * u32::from(ch) * 2;
        head[40..44].copy_from_slice(&frame_size.max(1).to_le_bytes());
        head[44..60].copy_from_slice(&WAVE.0);
        head[64] = 18;
        let mut format = vec![0; 18];
        format[0] = 1;
        let block = ch.checked_mul(2)?;
        let bytes = rate.checked_mul(u32::from(block))?;
        format[2..4].copy_from_slice(&ch.to_le_bytes());
        format[4..8].copy_from_slice(&rate.to_le_bytes());
        format[8..12].copy_from_slice(&bytes.to_le_bytes());
        format[12..14].copy_from_slice(&block.to_le_bytes());
        format[14] = 16;
        Some(MediaType { head, format })
    }
}

fn mp3(t: &MediaType) -> bool {
    t.head[..16] == AUDIO.0
        && t.head[44..60] == WAVE.0
        && t.format.len() >= 16
        && t.format.starts_with(&[0x55, 0])
}

fn matches_pcm(t: &MediaType, pcm: &MediaType) -> bool {
    t.head[..32] == pcm.head[..32]
}

pub fn query_accept(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let Some(t) = filter::read_media_type(cpu, a[1]) else {
        return Some(E_POINTER);
    };
    let ok = if output(cpu, a[0]) {
        filter_of(cpu, a[0])?
            .pcm_type()
            .is_some_and(|p| matches_pcm(&t, &p))
    } else {
        mp3(&t)
    };
    Some(if ok { S_OK } else { S_FALSE })
}

pub fn connection_media_type(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    if a[1] == 0 || !cpu.bus.guest_probe(a[1], 72, true) {
        return Some(E_POINTER);
    }
    let out = output(cpu, a[0]);
    let d = filter_of(cpu, a[0])?;
    let t = if out && d.sink != 0 {
        Some(d.output_type())
    } else if !out && d.source != 0 {
        Some(MediaType {
            head: d.header.clone(),
            format: d.format.clone(),
        })
    } else {
        None
    };
    let Some(t) = t else {
        return Some(VFW_E_NOT_CONNECTED);
    };
    Some(if filter::write_media_type(cpu, a[1], &t.head, &t.format) {
        S_OK
    } else {
        E_OUTOFMEMORY
    })
}

fn enumeration(cpu: &mut Cpu, e: Enumerator, out: u32) -> Option<u32> {
    if put32(cpu, out, 0).is_err() {
        return Some(E_POINTER);
    }
    let iid = e.interfaces()[0].0;
    hold(cpu, e.owner);
    let id = add(cpu, Kind::Layer3Enum { e });
    Some(give_new(cpu, id, &iid, out))
}

pub fn enum_media_types(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let owner = object(cpu, a[0]);
    let output = output(cpu, a[0]);
    enumeration(
        cpu,
        Enumerator {
            owner,
            pins: false,
            output,
            index: 0,
        },
        a[1],
    )
}

pub fn enum_pins(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let owner = object(cpu, a[0]);
    enumeration(
        cpu,
        Enumerator {
            owner,
            pins: true,
            output: false,
            index: 0,
        },
        a[1],
    )
}

fn enumerator(cpu: &mut Cpu, this: u32) -> Option<&mut Enumerator> {
    let id = object(cpu, this);
    match kind(cpu, id)? {
        Kind::Layer3Enum { e } => Some(e),
        _ => None,
    }
}

pub fn reset(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    enumerator(cpu, a[0])?.index = 0;
    Some(S_OK)
}

pub fn clone_enum(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let e = enumerator(cpu, a[0])?.clone();
    enumeration(cpu, e, a[1])
}

fn advance(cpu: &mut Cpu, a: &[u32], skip: bool) -> Option<u32> {
    let mut e = enumerator(cpu, a[0])?.clone();
    let t = if e.output {
        decoder(cpu, e.owner)?.pcm_type()
    } else {
        None
    };
    let n = if e.pins { 2 } else { u32::from(t.is_some()) };
    let count = a[1].min(n.saturating_sub(e.index));
    if !skip {
        if (a[3] == 0 && a[1] != 1)
            || (a[3] != 0 && put32(cpu, a[3], 0).is_err())
            || a[2] == 0
            || !cpu.bus.guest_probe(a[2], count as usize * 4, true)
        {
            return Some(E_POINTER);
        }
        // Prepare both blocks before taking references or publishing
        // either pointer. The filter owns the cached blocks.
        let mut blocks = [0; 2];
        for i in 0..count {
            let at = if let Some(t) = &t {
                filter::new_media_type(cpu, t)
            } else {
                let v = if i + e.index == 0 { INPUT } else { OUTPUT };
                block(cpu, e.owner, v).unwrap_or(0)
            };
            if at == 0 {
                return Some(E_OUTOFMEMORY);
            }
            blocks[i as usize] = at;
        }
        for i in 0..count {
            if e.pins {
                hold(cpu, e.owner);
            }
            cpu.bus.guest_write_32(a[2] + 4 * i, blocks[i as usize]);
        }
        if a[3] != 0 {
            cpu.bus.guest_write_32(a[3], count);
        }
    }
    e.index += count;
    *enumerator(cpu, a[0])? = e;
    Some(if count == a[1] { S_OK } else { S_FALSE })
}

pub fn skip(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    advance(cpu, a, true)
}

pub fn next(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    advance(cpu, a, false)
}

// Calls on external objects must run as guest code. All continuation
// arguments live in the task or the filter, including a pending sample.
const REFERENCES: u32 = 1;
const ACCEPT: u32 = 2;
const CONNECT: u32 = 3;
const FORWARD: u32 = 4;
const RECEIVE: u32 = 5;
const SET_STATE: u32 = 6;
const SCRATCH: u32 = 192;

// Fault in the task and callback stack before changing references.
// Otherwise a stack growth retry could take or drop a reference twice.
pub(super) fn reserve(cpu: &mut Cpu) -> Option<()> {
    task::reach(cpu, SCRATCH, 7);
    (!cpu.bus.guest_faulted()).then_some(())
}

fn start(cpu: &mut Cpu, job: u32, id: u32, args: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    if job == RECEIVE {
        let d = decoder(cpu, id)?;
        if d.receiving || d.transitioning {
            return Some(VFW_E_WRONG_STATE);
        }
        d.receiving = true;
        d.cancelled = false;
    }
    let mut vars = vec![filter::JOB_LAYER3, job, id];
    vars.extend_from_slice(args);
    task::start(cpu, task::DSHOW, vars, SCRATCH)
}

fn refs(cpu: &mut Cpu, retain: u32, release: &[u32]) -> Option<u32> {
    let mut list = vec![retain];
    list.extend_from_slice(release);
    start(cpu, REFERENCES, 0, &list)
}

fn give_peer(cpu: &mut Cpu, out: u32, peer: u32) -> Option<u32> {
    if put32(cpu, out, peer).is_err() {
        return Some(E_POINTER);
    }
    refs(cpu, peer, &[])
}

pub fn set_sync_source(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    let old = std::mem::replace(&mut filter_of(cpu, a[0])?.clock, a[1]);
    refs(cpu, a[1], &[old])
}

pub fn get_sync_source(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let p = filter_of(cpu, a[0])?.clock;
    give_peer(cpu, a[1], p)
}

pub fn connected_to(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    let out = output(cpu, a[0]);
    let d = filter_of(cpu, a[0])?;
    let p = if out { d.sink } else { d.source };
    if p == 0 {
        if put32(cpu, a[1], 0).is_err() {
            return Some(E_POINTER);
        }
        return Some(VFW_E_NOT_CONNECTED);
    }
    give_peer(cpu, a[1], p)
}

fn new_allocator(cpu: &mut Cpu) -> u32 {
    let id = sample::new_allocator(cpu);
    let p = pointer(cpu, id);
    drop_ref(cpu, id);
    p
}

pub fn get_allocator(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    let id = object(cpu, a[0]);
    let mut p = decoder(cpu, id)?.input_allocator;
    if p == 0 {
        p = new_allocator(cpu);
        if p == 0 {
            return Some(E_OUTOFMEMORY);
        }
        decoder(cpu, id)?.input_allocator = p;
    }
    give_peer(cpu, a[1], p)
}

pub fn notify_allocator(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    if a[1] == 0 {
        return Some(E_POINTER);
    }
    let old = std::mem::replace(&mut filter_of(cpu, a[0])?.input_allocator, a[1]);
    refs(cpu, a[1], &[old])
}

pub fn receive_connection(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    if output(cpu, a[0]) {
        return Some(E_UNEXPECTED);
    }
    let id = object(cpu, a[0]);
    let d = decoder(cpu, id)?;
    if d.source != 0 || d.transitioning {
        return Some(VFW_E_ALREADY_CONNECTED);
    }
    if d.state != 0 {
        return Some(VFW_E_NOT_STOPPED);
    }
    if a[1] == 0 {
        return Some(E_POINTER);
    }
    let Some(t) = filter::read_media_type(cpu, a[2]) else {
        return Some(E_POINTER);
    };
    if !mp3(&t) {
        return Some(TYPE_REJECTED);
    }
    // Take the checked format before calling the guest source.
    let d = decoder(cpu, id)?;
    d.header = t.head;
    d.format = t.format;
    d.transitioning = true;
    start(cpu, ACCEPT, id, &[a[1]])
}

pub fn connect(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    if !output(cpu, a[0]) {
        return Some(E_UNEXPECTED);
    }
    let id = object(cpu, a[0]);
    let d = decoder(cpu, id)?;
    if d.sink != 0 || d.transitioning {
        return Some(VFW_E_ALREADY_CONNECTED);
    }
    if d.state != 0 {
        return Some(VFW_E_NOT_STOPPED);
    }
    if a[1] == 0 {
        return Some(E_POINTER);
    }
    let Some(mut pcm) = d.pcm_type() else {
        return Some(VFW_E_NO_ACCEPTABLE_TYPES);
    };
    if a[2] != 0 {
        let Some(t) = filter::read_media_type(cpu, a[2]) else {
            return Some(E_POINTER);
        };
        // The decoder checks only audio and PCM. A partial type
        // selects its proposal. Preserve a supplied complete type.
        let compatible =
            |i| t.head[i..i + 16] == [0; 16] || t.head[i..i + 16] == pcm.head[i..i + 16];
        if !compatible(0) || !compatible(16) {
            return Some(TYPE_REJECTED);
        }
        if matches_pcm(&t, &pcm) && t.head[44..60] != [0; 16] {
            pcm = t;
        }
    }
    let d = decoder(cpu, id)?;
    d.output_header = pcm.head;
    d.output_format = pcm.format;
    d.transitioning = true;
    start(cpu, CONNECT, id, a)
}

pub fn disconnect(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    let out = output(cpu, a[0]);
    let d = filter_of(cpu, a[0])?;
    if d.state != 0 {
        return Some(VFW_E_NOT_STOPPED);
    }
    if d.transitioning {
        return Some(VFW_E_WRONG_STATE);
    }
    use std::mem::take;
    let list = if out {
        if d.sink == 0 {
            return Some(S_FALSE);
        }
        vec![
            take(&mut d.receiver),
            take(&mut d.output_allocator),
            take(&mut d.sink),
        ]
    } else {
        if d.source == 0 {
            return Some(S_FALSE);
        }
        d.stream = Stream::default();
        vec![take(&mut d.input_allocator), take(&mut d.source)]
    };
    refs(cpu, 0, &list)
}
pub(super) fn close(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let d = decoder(cpu, id)?;
    let list = [
        d.output_allocator,
        d.receiver,
        d.sink,
        d.input_allocator,
        d.source,
        d.clock,
    ];
    drop_ref(cpu, id);
    refs(cpu, 0, &list)
}

fn change(cpu: &mut Cpu, this: u32, state: u32) -> Option<u32> {
    reserve(cpu)?;
    let id = object(cpu, this);
    let d = decoder(cpu, id)?;
    if d.transitioning {
        return Some(VFW_E_WRONG_STATE);
    }
    if state == 0 {
        d.cancelled = true;
    }
    if d.state == state {
        return Some(S_OK);
    }
    if (d.output_allocator == 0 && (state != 0 || d.input_allocator == 0))
        || (d.state != 0 && state != 0)
    {
        d.state = state;
        return Some(S_OK);
    }
    // Commit and Decommit may call either pin or the filter again.
    d.transitioning = true;
    start(cpu, SET_STATE, id, &[state])
}

pub fn run(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    change(cpu, a[0], 2)
}

pub fn pause(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    change(cpu, a[0], 1)
}

pub fn stop(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    change(cpu, a[0], 0)
}

pub fn receive_can_block(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn forward(cpu: &mut Cpu, a: &[u32], method: u32) -> Option<u32> {
    reserve(cpu)?;
    if output(cpu, a[0]) {
        return Some(E_UNEXPECTED);
    }
    let d = filter_of(cpu, a[0])?;
    if method == 15 || method == 16 {
        // The Windows filter keeps a partial frame across either
        // flush call. Cancel only delivery already in progress.
        d.cancelled = true;
    }
    if d.sink == 0 {
        return Some(VFW_E_NOT_CONNECTED);
    }
    let mut args = vec![d.sink, method];
    args.extend_from_slice(&a[1..]);
    start(cpu, FORWARD, 0, &args)
}

pub fn end_of_stream(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    forward(cpu, a, filter::PIN_END_OF_STREAM)
}

pub fn begin_flush(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    forward(cpu, a, 15)
}

pub fn end_flush(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    forward(cpu, a, 16)
}

pub fn new_segment(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    forward(cpu, a, filter::PIN_NEW_SEGMENT)
}

pub fn step(cpu: &mut Cpu, t: &mut Task, hr: u32) -> Next {
    let id = t.var(2);
    let s = t.scratch;
    let next = match t.var(1) {
        REFERENCES => {
            for i in (3 + t.step as usize)..t.vars.len() {
                let p = t.var(i);
                if p != 0 {
                    return call(
                        cpu,
                        p,
                        if i == 3 {
                            filter::ADD_REF
                        } else {
                            filter::RELEASE
                        },
                        &[],
                        (i - 2) as u16,
                    );
                }
            }
            Next::Done(S_OK)
        }
        FORWARD if t.step == 0 => call(cpu, t.var(3), t.var(4), &t.vars[5..], 1),
        FORWARD => Next::Done(hr),
        ACCEPT => match t.step {
            0 => call(cpu, t.var(3), filter::PIN_QUERY_DIRECTION, &[s], 1),
            1 if hr != S_OK => Next::Done(hr),
            1 if cpu.bus.guest_read_32(s) != 1 => Next::Done(0x80040208),
            1 => {
                let Some(d) = decoder(cpu, id) else {
                    return Next::Done(E_FAIL);
                };
                d.source = t.var(3);
                call(cpu, t.var(3), filter::ADD_REF, &[], 2)
            }
            _ => Next::Done(S_OK),
        },
        CONNECT => connect_step(cpu, t, hr),
        RECEIVE => receive_step(cpu, t, hr),
        SET_STATE => {
            let Some(d) = decoder(cpu, id) else {
                return Next::Done(E_FAIL);
            };
            // Stop decommits both allocators. A failing Decommit
            // still leaves the filter stopped, unlike failed Commit.
            if t.step == 0 && t.var(3) == 0 && d.input_allocator != 0 {
                let alloc = d.input_allocator;
                return call(cpu, alloc, filter::ALLOCATOR_DECOMMIT, &[], 2);
            }
            if t.step == 0 || t.step == 2 {
                let alloc = d.output_allocator;
                if alloc == 0 {
                    d.state = 0;
                    d.stream = Stream::default();
                    d.transitioning = false;
                    return Next::Done(S_OK);
                }
                return call(
                    cpu,
                    alloc,
                    if t.var(3) == 0 {
                        filter::ALLOCATOR_DECOMMIT
                    } else {
                        filter::ALLOCATOR_COMMIT
                    },
                    &[],
                    1,
                );
            }
            let hr = if t.var(3) == 0 { S_OK } else { hr };
            if hr == S_OK {
                d.state = t.var(3);
                if d.state == 0 {
                    d.stream = Stream::default();
                }
            }
            Next::Done(hr)
        }
        _ => Next::Done(E_FAIL),
    };
    if matches!(next, Next::Done(_))
        && let Some(d) = decoder(cpu, id)
    {
        match t.var(1) {
            CONNECT | ACCEPT | SET_STATE => d.transitioning = false,
            RECEIVE => {
                d.receiving = false;
                d.stream.pcm.clear();
                d.stream.frames.clear();
            }
            _ => {}
        }
    }
    next
}

// Output connection. The scratch block holds a media type and its
// format pointer, the receiver IID, two COM out pointers and two sets
// of allocator properties. The receiver can supply its own allocator.
fn connect_step(cpu: &mut Cpu, t: &mut Task, hr: u32) -> Next {
    let id = t.var(2);
    let pin = t.var(3);
    let peer = t.var(4);
    let s = t.scratch;
    let receiver = cpu.bus.guest_read_32(s + 112);
    let allocator = cpu.bus.guest_read_32(s + 116);
    let want = s + 120;
    let actual = s + 136;

    let sufficient = if t.step == 5 {
        let [count, bytes, align, prefix] = sample::read_props(cpu, actual);
        t.set(9, bytes);
        let [want_count, want_bytes, want_align, want_prefix] = sample::read_props(cpu, want);
        count == want_count
            && bytes == want_bytes
            && align != 0
            && want_align != 0
            && align.is_multiple_of(want_align)
            && prefix >= want_prefix
    } else {
        true
    };
    if t.step == 1 && t.var(8) != 0 {
        crate::win32::ole32::task_free(cpu, t.var(8));
    }
    let Some(d) = decoder(cpu, id) else {
        return Next::Done(E_FAIL);
    };
    let size = u32::from_le_bytes(d.output_header[40..44].try_into().unwrap());
    match t.step {
        0 => {
            IID_IMEM_INPUT_PIN.write(cpu, s + 96);
            call(cpu, peer, filter::QUERY_INTERFACE, &[s + 96, s + 112], 2)
        }
        2 if hr != S_OK || receiver == 0 => Next::Done(E_NOINTERFACE),
        2 => {
            let pcm = d.output_type();
            if !filter::write_media_type(cpu, s, &pcm.head, &pcm.format) {
                t.set(6, E_OUTOFMEMORY);
                return call(cpu, receiver, filter::RELEASE, &[], 12);
            }
            t.set(8, cpu.bus.guest_read_32(s + 68));
            call(cpu, peer, filter::PIN_RECEIVE_CONNECTION, &[pin, s], 1)
        }
        1 if hr != S_OK => {
            t.set(
                6,
                if t.var(5) == 0 {
                    VFW_E_NO_ACCEPTABLE_TYPES
                } else {
                    hr
                },
            );
            call(cpu, receiver, filter::RELEASE, &[], 12)
        }
        1 => call(
            cpu,
            receiver,
            filter::INPUT_GET_ALLOCATOR_REQUIREMENTS,
            &[want],
            3,
        ),
        3 => {
            for (i, n) in [16, size, 1, 0].into_iter().enumerate() {
                let at = want + 4 * i as u32;
                // Windows sets count and size itself and keeps the
                // renderer's alignment and prefix.
                let x = if i >= 2 && hr == S_OK {
                    cpu.bus.guest_read_32(at)
                } else {
                    0
                };
                cpu.bus.guest_write_32(at, n.max(x));
            }
            call(cpu, receiver, filter::INPUT_GET_ALLOCATOR, &[s + 116], 4)
        }
        5 if hr != S_OK || !sufficient => {
            if t.var(7) != 0 {
                t.set(
                    6,
                    if t.var(5) == 0 {
                        VFW_E_NO_ACCEPTABLE_TYPES
                    } else if hr == S_OK {
                        E_FAIL
                    } else {
                        hr
                    },
                );
                return call(cpu, peer, filter::PIN_DISCONNECT, &[], 10);
            }
            call(cpu, allocator, filter::RELEASE, &[], 6)
        }
        4 => {
            if hr == S_OK && allocator != 0 {
                return call(
                    cpu,
                    allocator,
                    filter::ALLOCATOR_SET_PROPERTIES,
                    &[want, actual],
                    5,
                );
            }
            own_allocator(cpu, t)
        }
        6 => own_allocator(cpu, t),
        5 => call(
            cpu,
            receiver,
            filter::INPUT_NOTIFY_ALLOCATOR,
            &[allocator, 0],
            7,
        ),
        7 if hr != S_OK && t.var(7) == 0 => call(cpu, allocator, filter::RELEASE, &[], 6),
        7 if hr != S_OK => {
            t.set(
                6,
                if t.var(5) == 0 {
                    VFW_E_NO_ACCEPTABLE_TYPES
                } else {
                    hr
                },
            );
            call(cpu, peer, filter::PIN_DISCONNECT, &[], 10)
        }
        7 => {
            d.capacity = t.var(9);
            d.sink = peer;
            d.receiver = receiver;
            d.output_allocator = allocator;
            call(cpu, peer, filter::ADD_REF, &[], 8)
        }
        8 => Next::Done(S_OK),
        10 if allocator != 0 => call(cpu, allocator, filter::RELEASE, &[], 11),
        10 | 11 if receiver != 0 => call(cpu, receiver, filter::RELEASE, &[], 12),
        _ => Next::Done(t.var(6)),
    }
}

fn own_allocator(cpu: &mut Cpu, t: &mut Task) -> Next {
    let p = new_allocator(cpu);
    t.set(7, 1);
    let s = t.scratch;
    cpu.bus.guest_write_32(s + 116, p);
    if p == 0 {
        t.set(6, E_OUTOFMEMORY);
        return call(cpu, t.var(4), 5, &[], 10);
    }
    call(
        cpu,
        p,
        filter::ALLOCATOR_SET_PROPERTIES,
        &[s + 120, s + 136],
        5,
    )
}

// Parse a complete Layer-3 frame without treating the end of one
// compressed sample as EOF. The padding bit may change each frame.
#[cfg(feature = "cdaudio")]
fn frame(h: &[u8]) -> Option<(usize, u32, u16)> {
    if h.len() < 4 || h[0] != 255 || h[1] & 0xe6 != 0xe2 {
        return None;
    }
    let ver = (h[1] >> 3) & 3;
    let rate = *([44100u32, 48000, 32000].get(((h[2] >> 2) & 3) as usize)?)
        / match ver {
            3 => 1,
            2 => 2,
            0 => 4,
            _ => return None,
        };
    let kbps = if ver == 3 {
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
        ]
    } else {
        [
            0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
        ]
    }[(h[2] >> 4) as usize];
    if kbps == 0 {
        return None;
    }
    let scale = if ver == 3 { 144000 } else { 72000 };
    let len = kbps * scale / rate + u32::from((h[2] >> 1) & 1);
    Some((len as usize, rate, if h[3] >> 6 == 3 { 1 } else { 2 }))
}

impl Stream {
    // Rebuild the reservoir before the frames that warm up the hybrid
    // and synthesis filters. MPEG-1's main_data_begin has nine bits,
    // MPEG-2's eight. At 8 kb/s a stereo frame may contribute just one
    // byte after the four-byte header, CRC and side information.
    #[cfg(feature = "cdaudio")]
    fn remember(&mut self, frame: Vec<u8>, rate: u32, channels: u16) {
        const WARMUP: usize = 4;
        self.history.push(frame);
        let Some(before) = self.history.len().checked_sub(WARMUP) else {
            return;
        };
        let (limit, side) = match (rate >= 32000, channels) {
            (true, 1) => (511, 17),
            (true, _) => (511, 32),
            (false, 1) => (255, 9),
            (false, _) => (255, 17),
        };
        let mut bytes = 0;
        for i in (0..before).rev() {
            let b = &self.history[i];
            let crc = if b.get(1).is_some_and(|x| x & 1 == 0) {
                2
            } else {
                0
            };
            bytes += b.len().saturating_sub(4 + crc + side);
            if bytes >= limit || before - i == 255 {
                self.history.drain(..i);
                break;
            }
        }
    }

    // Replaying the compressed prefix avoids serializing a host decoder.
    #[cfg(feature = "cdaudio")]
    fn decode(&mut self, bytes: &[u8]) {
        use symphonia::core::{
            codecs::audio::{AudioCodecParameters, AudioDecoderOptions, well_known::CODEC_ID_MP3},
            packet::Packet,
            units::{Duration, Timestamp},
        };
        let mut params = AudioCodecParameters::new();
        params.codec = CODEC_ID_MP3;
        let make = || {
            symphonia::default::get_codecs()
                .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(false))
        };
        let Ok(mut decoder) = make() else {
            return;
        };
        // Compressed frames determine the actual rate, duration and
        // channel count. They can differ from the pin's declaration.
        let frames = |rate| if rate < 32000 { 576u64 } else { 1152 };
        let packet =
            |b: &[u8], rate| Packet::new(0, Timestamp::ZERO, Duration::new(frames(rate)), b);
        let mut active = None;
        for b in &self.history {
            if let Some((_, rate, channels)) = frame(b) {
                let _ = decoder.decode(&packet(b, rate));
                active = Some((rate, channels));
            }
        }
        self.partial.extend_from_slice(bytes);
        let mut offset = 0;
        let mut samples = Vec::<i16>::new();
        while self.partial.len() - offset >= 4 {
            let b = &self.partial[offset..];
            let Some((n, rate, channels)) = frame(b) else {
                offset += 1;
                continue;
            };
            // Establish the initial sync with a second header. Once
            // locked, Windows delivers a complete frame immediately.
            if n > b.len() || (active.is_none() && n + 4 > b.len()) {
                break;
            }
            if active.is_none() && frame(&b[n..]).is_none() {
                offset += 1;
                continue;
            }
            if active != Some((rate, channels)) {
                if active.is_some() {
                    self.history.clear();
                    // Reset alone keeps the initial output format.
                    let Ok(next) = make() else { break };
                    decoder = next;
                }
                active = Some((rate, channels));
            }
            let b = &b[..n];
            if let Ok(pcm) = decoder.decode(&packet(b, rate)) {
                samples.clear();
                pcm.copy_to_vec_interleaved(&mut samples);
                if samples.len() == frames(rate) as usize * channels as usize {
                    let duration = frames(rate) * 10_000_000 / u64::from(rate);
                    self.frames
                        .push((samples.len() as u32 * 2, duration as u32));
                    self.pcm
                        .extend(samples.iter().flat_map(|x| x.to_le_bytes()));
                }
            }
            self.remember(b.to_vec(), rate, channels);
            offset += n;
        }
        self.partial.drain(..offset);
    }
    #[cfg(not(feature = "cdaudio"))]
    fn decode(&mut self, _: &[u8]) {}
}

pub fn receive(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    if a[1] == 0 {
        return Some(E_POINTER);
    }
    let id = object(cpu, a[0]);
    start(cpu, RECEIVE, id, &[a[1], 0, 1, 0])
}

pub fn receive_multiple(cpu: &mut Cpu, a: &[u32]) -> Option<u32> {
    if put32(cpu, a[3], 0).is_err() {
        return Some(E_POINTER);
    }
    if a[2] == 0 {
        return Some(S_OK);
    }
    if a[1] == 0 || a[2] > u32::MAX / 4 || !cpu.bus.guest_probe(a[1], a[2] as usize * 4, false) {
        return Some(E_POINTER);
    }
    let id = object(cpu, a[0]);
    let first = cpu.bus.guest_read_32(a[1]);
    start(cpu, RECEIVE, id, &[first, a[1], a[2], a[3]])
}

// Decode at most 4 KiB of input at a time. The source retains its
// sample for the duration of Receive, even during calls to the renderer.
fn read_chunk(cpu: &mut Cpu, t: &mut Task) -> Result<(), u32> {
    let offset = t.var(16);
    let len = (t.var(13) - offset).min(4096) as usize;
    let base = cpu.bus.guest_read_32(t.scratch + 16);
    let ptr = base.checked_add(offset).ok_or(E_POINTER)?;
    if ptr.checked_add(len as u32).is_none()
        || (len != 0 && (ptr == 0 || !cpu.bus.guest_probe(ptr, len, false)))
    {
        return Err(E_POINTER);
    }
    let mut bytes = vec![0; len];
    if len != 0 {
        cpu.bus.guest_read_bytes(ptr, &mut bytes);
    }
    let d = decoder(cpu, t.var(2)).ok_or(E_FAIL)?;
    if d.source == 0 {
        return Err(VFW_E_NOT_CONNECTED);
    }
    if offset == 0 && bytes.starts_with(b"ID3") {
        // A new tagged stream starts here, even if the previous one
        // ended with an incomplete frame.
        d.stream.partial.clear();
        d.stream.history.clear();
    }
    d.stream.pcm.clear();
    d.stream.frames.clear();
    d.stream.decode(&bytes);
    t.set(16, offset + len as u32);
    t.set(14, 0);
    t.set(17, 0);
    Ok(())
}

// Pack complete frames into the renderer's sample. Write each chunk
// straight to the guest so the decoded batch stays bounded even when
// the renderer chooses a large sample that spans input chunks.
fn fill_output(cpu: &mut Cpu, t: &mut Task) -> Result<u32, u32> {
    let ptr = cpu.bus.guest_read_32(t.scratch + 36);
    let mut written = 0u32;
    let mut ticks = 0i64;
    let id = t.var(2);
    loop {
        let d = decoder(cpu, id).ok_or(E_FAIL)?;
        let pos = t.var(14) as usize;
        let mut i = t.var(17) as usize;
        let mut size = 0u32;
        while let Some(&(n, duration)) = d.stream.frames.get(i) {
            if n > d.capacity - written - size {
                break;
            }
            size += n;
            ticks = ticks.saturating_add(i64::from(duration));
            i += 1;
        }
        let more =
            i == d.stream.frames.len() && t.var(16) < t.var(13) && written + size < d.capacity;
        if size > 0 {
            let end = pos + size as usize;
            let bytes = d.stream.pcm.get(pos..end).ok_or(S_FALSE)?.to_vec();
            if t.var(18) < written + size {
                return Err(VFW_E_BUFFER_OVERFLOW);
            }
            if ptr == 0
                || ptr.checked_add(written + size).is_none()
                || !cpu.bus.guest_probe(ptr + written, size as usize, true)
            {
                return Err(E_POINTER);
            }
            cpu.bus.guest_write_bytes(ptr + written, &bytes);
            written += size;
            t.set(14, end as u32);
            t.set(17, i as u32);
        }
        if !more {
            break;
        }
        read_chunk(cpu, t)?;
    }
    let d = decoder(cpu, id).ok_or(E_FAIL)?;
    let start = d.stream.time;
    let end = start.saturating_add(ticks);
    d.stream.time = end;
    cpu.bus.guest_write_bytes(t.scratch, &start.to_le_bytes());
    cpu.bus.guest_write_bytes(t.scratch + 8, &end.to_le_bytes());
    Ok(written)
}

// Release each output sample after the downstream Receive returns.
fn receive_step(cpu: &mut Cpu, t: &mut Task, hr: u32) -> Next {
    let id = t.var(2);
    let input = t.var(3);
    let s = t.scratch;
    let out = cpu.bus.guest_read_32(s + 32);
    let Some(d) = decoder(cpu, id) else {
        return Next::Done(E_FAIL);
    };
    // A flush or stop can finish inside a downstream callback. Even
    // when it has already ended, don't deliver a pre-flush sample.
    if d.cancelled {
        if (6..=14).contains(&t.step) && out != 0 && (t.step != 6 || hr == S_OK) {
            return call(cpu, out, filter::RELEASE, &[], 16);
        }
        return Next::Done(S_FALSE);
    }
    if t.step == 0 {
        if input == 0 {
            return Next::Done(E_POINTER);
        }
        if d.state == 0 {
            return Next::Done(VFW_E_WRONG_STATE);
        }
        if d.source == 0 || d.receiver == 0 {
            return Next::Done(VFW_E_NOT_CONNECTED);
        }
        return call(cpu, input, 5, &[s, s + 8], 1);
    }
    if t.step == 1 {
        if (hr == S_OK || hr == VFW_S_NO_STOP_TIME)
            && let Ok(time) = get64(cpu, s)
        {
            t.set(9, 1);
            t.set(10, time as u32);
            t.set(11, (time >> 32) as u32)
        }
        return call(cpu, input, 15, &[], 2);
    }
    if t.step == 2 {
        if hr == S_OK {
            d.stream = Stream::default()
        }
        if t.var(9) != 0 {
            d.stream.time = (t.var(10) as i64) | ((t.var(11) as i64) << 32)
        }
        return call(cpu, input, 9, &[], 3);
    }
    if t.step == 3 {
        t.set(12, (hr == S_OK) as u32);
        return call(cpu, input, 11, &[], 4);
    }
    if t.step == 4 {
        if (hr as i32) < 0 {
            return Next::Done(E_INVALIDARG);
        }
        t.set(13, hr);
        t.set(16, 0);
        return call(cpu, input, filter::SAMPLE_GET_SIZE, &[], 18);
    }
    if t.step == 18 {
        if (hr as i32) < 0 || t.var(13) > hr {
            return Next::Done(E_INVALIDARG);
        }
        return call(cpu, input, filter::SAMPLE_GET_POINTER, &[s + 16], 5);
    }
    if t.step == 5 {
        if hr != S_OK {
            return Next::Done(hr);
        }
        if let Err(hr) = read_chunk(cpu, t) {
            return Next::Done(hr);
        }
    }
    let Some(d) = decoder(cpu, id) else {
        return Next::Done(E_FAIL);
    };
    let pos = t.var(14) as usize;
    if t.step == 5 || t.step == 16 {
        if t.step == 16 && t.var(15) != S_OK {
            return Next::Done(t.var(15));
        }
        if d.state == 0 {
            return Next::Done(S_FALSE);
        }
        // Pack whole frames in the negotiated buffer. A smaller
        // frame can share it with its neighbours. Windows sends no
        // sample when a single frame exceeds the available space.
        let mut i = t.var(17) as usize;
        let mut at = pos;
        while let Some(&(n, _)) = d.stream.frames.get(i) {
            if n <= d.capacity {
                break;
            }
            at += n as usize;
            i += 1;
        }
        if i < d.stream.frames.len() {
            let alloc = d.output_allocator;
            t.set(14, at as u32);
            t.set(17, i as u32);
            cpu.bus.guest_write_32(s + 32, 0);
            return call(
                cpu,
                alloc,
                filter::ALLOCATOR_GET_BUFFER,
                &[s + 32, 0, 0, 0],
                6,
            );
        }
        if t.var(16) < t.var(13) {
            return Next::call(0, &[], 5);
        }
        let n = t.var(7) + 1;
        if t.var(6) != 0 {
            cpu.bus.guest_write_32(t.var(6), n)
        }
        if n >= t.var(5) {
            return Next::Done(S_OK);
        }
        t.set(7, n);
        t.set(9, 0);
        t.set(3, cpu.bus.guest_read_32(t.var(4) + n * 4));
        t.step = 0;
        return receive_step(cpu, t, 0);
    }
    if t.step == 6 {
        if hr != S_OK {
            return Next::Done(hr);
        }
        if out == 0 {
            return Next::Done(E_FAIL);
        }
        return call(cpu, out, filter::SAMPLE_GET_SIZE, &[], 7);
    }
    if t.step == 7 && (hr as i32) <= 0 {
        t.set(15, VFW_E_BUFFER_OVERFLOW);
        return call(cpu, out, filter::RELEASE, &[], 16);
    }
    if t.step >= 8 && hr != S_OK {
        t.set(15, hr);
        return call(cpu, out, filter::RELEASE, &[], 16);
    }
    match t.step {
        7 => {
            t.set(18, hr);
            call(cpu, out, filter::SAMPLE_GET_POINTER, &[s + 36], 8)
        }
        8 => match fill_output(cpu, t) {
            Ok(size) => call(cpu, out, filter::SAMPLE_SET_ACTUAL_DATA_LENGTH, &[size], 9),
            Err(hr) => {
                t.set(15, hr);
                call(cpu, out, filter::RELEASE, &[], 16)
            }
        },
        9 => call(cpu, out, filter::SAMPLE_SET_TIME, &[s, s + 8], 10),
        10 => call(cpu, out, filter::SAMPLE_SET_SYNC_POINT, &[1], 11),
        11 => call(cpu, out, 10, &[t.var(12)], 12),
        12 => call(cpu, out, filter::SAMPLE_SET_DISCONTINUITY, &[0], 13),
        13 => {
            let receiver = d.receiver;
            call(cpu, receiver, filter::INPUT_RECEIVE, &[out], 14)
        }
        14 => {
            t.set(15, hr);
            call(cpu, out, filter::RELEASE, &[], 16)
        }
        _ => Next::Done(E_FAIL),
    }
}

#[cfg(all(test, feature = "cdaudio"))]
mod tests {
    use super::*;
    const TONE: &[u8] = include_bytes!("../../../tests/common/cdimage/audio/tone.mp3");

    #[test]
    fn split_frames_keep_the_reservoir_and_deliver_all_samples() {
        // Counts and format from probe-dshow-layer3 on Windows 98 SE.
        let mut stream = Stream::default();
        for (i, chunk) in TONE.chunks(1000).enumerate() {
            stream.decode(chunk);
            assert_eq!(stream.pcm.len(), [2, 4, 7, 9, 11, 14][i] * 4608);
        }
        assert!(stream.pcm.iter().any(|&b| b != 0));
        let mut whole = Stream::default();
        whole.decode(TONE);
        assert_eq!(stream.pcm, whole.pcm);

        // A sample boundary beyond the history window must not drop
        // samples or introduce a click at the join.
        let long = TONE.repeat(4);
        let mut split = Stream::default();
        for part in long.chunks(1000) {
            split.decode(part);
        }
        let mut all = Stream::default();
        all.decode(&long);
        assert_eq!(split.pcm.len(), 56 * 4608);
        assert!(split.pcm == all.pcm);
    }

    #[test]
    fn small_main_data_frames_need_more_than_sixteen_frames_of_history() {
        // The probe README describes how to encode this test tone.
        let tone = include_bytes!("../../../tests/common/cdimage/audio/low-rate.mp3");
        let mut split = Stream::default();
        for part in tone.chunks(509) {
            split.decode(part);
        }
        // Each 24-byte frame contributes only three main-data bytes.
        // The last four frames also prime the synthesis filter.
        assert_eq!(split.history.len(), 255 / 3 + 4);
        let mut whole = Stream::default();
        whole.decode(tone);
        assert!(whole.pcm.iter().any(|&b| b != 0));
        assert!(split.pcm == whole.pcm);
    }

    #[test]
    fn mono_pcm_buffer_size_tracks_mpeg_version() {
        for (rate, size) in [(22050u32, 1152u32), (44100, 2304)] {
            let mut d = Decoder {
                source: 1,
                format: vec![0; 18],
                ..Default::default()
            };
            d.format[2] = 1;
            d.format[4..8].copy_from_slice(&rate.to_le_bytes());
            let pcm = d.pcm_type().unwrap();
            assert_eq!(&pcm.head[40..44], &size.to_le_bytes());
            assert_eq!(&pcm.format[8..12], &(rate * 2).to_le_bytes());
            assert_eq!(&pcm.format[12..16], &[2, 0, 16, 0]);
        }
    }
}
