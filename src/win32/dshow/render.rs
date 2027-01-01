//! IGraphBuilder::Render: the graph renders an output pin of a filter
//! that the program added, such as a source that reads a file out of the
//! program's own archive. Soldiers of Anarchy plays its music and speech
//! so, from MP3 files.
//!
//! The pin first tries the free input pins of the program's other
//! filters, with its own IPin::Connect, and the filter that takes it has
//! its outputs rendered in turn (filter.rs, `down_step`). If none does
//! and the pin offers a stream of bytes (MEDIATYPE_Stream), it connects
//! to a splitter of the graph's: the MPEG-I Stream Splitter, the Wave
//! Parser or the AVI Splitter, by the stream's subtype. The splitter pulls
//! the bytes through the pin's IAsyncReader, and the graph's MPEGVideo
//! device plays them as it plays a file of RenderFile's (graph.rs
//! `render_source`), with the pictures going to a renderer of the
//! program's if the graph has one.
//!
//! What Render returns is Windows 98 SE's, but for what the README of
//! fixtures/probe-dshow-render-pin lists. Of the calls that the pin gets,
//! some are left out or come in another order, as it says too: the
//! splitter reads the whole stream as it connects, where Windows reads
//! the start then and the rest while it plays. A pin that pushes sound of
//! its own (MEDIATYPE_Audio) finds no renderer here, where Windows gives
//! it its decoder and the DirectSound renderer.
//!
//! EnumFilters doesn't give the splitter, as it doesn't give RenderFile's
//! (filters.rs). The program sees it as the filter of the pin that its
//! own pin is connected to.

use super::filter::{self, Joint, MediaType, S_START, S_TARGET, call_method};
use super::graph::{self, graph, graph_of};
use super::layer3::{give_peer, refs, reserve};
use super::{
    D_AMSTREAM, E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, Guid, IID_IBASE_FILTER, IID_IMEDIA_FILTER,
    IID_IPERSIST, IID_IPIN, Iface, Kind, S_FALSE, S_OK, VFW_E_ALREADY_CONNECTED,
    VFW_E_NOT_CONNECTED, VFW_E_NOT_FOUND, VFW_E_NOT_STOPPED, guid, put32, renderer, sample,
};
use crate::cpu::Cpu;
use crate::win32::dmusic::{read_wide, write_wide};
use crate::win32::ole32::{task_alloc, task_free};
use crate::win32::task::{self, Next, Task};
use crate::win32::winmm::mci::media::Media;
use std::sync::Arc;

/// The W32 save-state version from which a graph keeps the splitter it
/// rendered a pin through (`Graph::source`).
pub const SAVED: u16 = 270;

pub(super) const SPLITTER: Iface = Iface(D_AMSTREAM, 12);
pub(super) const SPLITTER_PIN: Iface = Iface(D_AMSTREAM, 13);

const VFW_E_CANNOT_RENDER: u32 = 0x8004_0218;
const VFW_E_TYPE_NOT_ACCEPTED: u32 = 0x8004_022A;
const VFW_E_INVALID_FILE_FORMAT: u32 = 0x8004_022F;
const VFW_E_CIRCULAR_GRAPH: u32 = 0x8004_0231;
const VFW_E_NO_DECOMPRESSOR: u32 = 0x8004_0255;
const VFW_E_NOT_IN_GRAPH: u32 = 0x8004_025F;
const VFW_S_PARTIAL_RENDER: u32 = 0x0004_0242;

const IID_IASYNC_READER: Guid = super::quartz_iid(0x56A8_68AA);
const MEDIATYPE_STREAM: Guid = subtype(0xE436_EB83);

/// The stream subtypes, {E436EBxx-524F-11CE-9F53-0020AF0BA770}.
const fn subtype(d1: u32) -> Guid {
    guid(
        d1,
        0x524F,
        0x11CE,
        [0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70],
    )
}

/// The methods' places in their vtables.
const PIN_CONNECT: u32 = 3;
const PIN_CONNECTED_TO: u32 = 6;
const PIN_QUERY_PIN_INFO: u32 = 8;
const PIN_ENUM_MEDIA_TYPES: u32 = 12;
const ENUM_NEXT: u32 = 3;
const READER_REQUEST_ALLOCATOR: u32 = 3;
const READER_SYNC_READ: u32 = 7;
const READER_LENGTH: u32 = 8;

/// A splitter: its filter's name, its input pin's, its class and the
/// stream subtypes it is registered for.
struct Parser {
    name: &'static str,
    pin: &'static str,
    class: Guid,
    subtypes: &'static [Guid],
}

/// The splitters, as `SplitterPin::parser` numbers them. The names and
/// classes are those that the program's pin saw on Windows 98 SE.
static PARSERS: [Parser; 3] = [
    Parser {
        name: "MPEG-I Stream Splitter",
        pin: "Input",
        class: guid(
            0x3364_75D0,
            0x942A,
            0x11CE,
            [0xA8, 0x70, 0x00, 0xAA, 0x00, 0x2F, 0xEA, 0xB5],
        ),
        // MPEG1System, MPEG1VideoCD, MPEG1Video and MPEG1Audio.
        subtypes: &[
            subtype(0xE436_EB84),
            subtype(0xE436_EB85),
            subtype(0xE436_EB86),
            subtype(0xE436_EB87),
        ],
    },
    Parser {
        name: "Wave Parser",
        pin: "input pin",
        class: guid(
            0xD51B_D5A1,
            0x7548,
            0x11CF,
            [0xA5, 0x20, 0x00, 0x80, 0xC7, 0x7E, 0xF5, 0x8A],
        ),
        subtypes: &[subtype(0xE436_EB8B)],
    },
    Parser {
        name: "AVI Splitter",
        pin: "input pin",
        class: guid(
            0x1B54_4C20,
            0xFD0B,
            0x11CE,
            [0x8C, 0x63, 0x00, 0xAA, 0x00, 0x44, 0xB5, 0x1E],
        ),
        subtypes: &[subtype(0xE436_EB88)],
    },
];
const MPEG: usize = 0;
const WAVE: usize = 1;
const AVI: usize = 2;

/// The splitter's filter: its graph and its input pin, which it holds a
/// reference on.
#[derive(Clone, Debug, Default)]
pub struct Splitter {
    pub graph: u32,
    pub pin: u32,
}

/// The splitter's input pin: its graph and its filter, without a
/// reference on either, and its place in `PARSERS`.
#[derive(Clone, Debug, Default)]
pub struct SplitterPin {
    pub graph: u32,
    pub filter: u32,
    pub parser: u32,
    /// The program's pin, its IAsyncReader and the allocator the reader
    /// gave, which it holds references on while connected: 0 when not.
    pub peer: u32,
    pub reader: u32,
    pub allocator: u32,
    /// The connection's media type: AM_MEDIA_TYPE and its format block.
    pub head: Vec<u8>,
    pub format: Vec<u8>,
    /// The stream's bytes and, until a restore, what they hold.
    pub data: Arc<Vec<u8>>,
    pub media: Option<Arc<Media>>,
}

fn splitter_pin(cpu: &mut Cpu, id: u32) -> Option<&mut SplitterPin> {
    match super::kind(cpu, id)? {
        Kind::SplitterPin { p } => Some(p),
        _ => None,
    }
}

/// The object of the splitter's filter or pin `this`, and its pin's.
fn owner(cpu: &mut Cpu, this: u32) -> Result<(u32, u32), u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::Splitter { s }) => Ok((id, s.pin)),
        Some(Kind::SplitterPin { .. }) => Ok((id, id)),
        _ => Err(E_POINTER),
    }
}

/// The splitter's pin `this`: its object and its state.
fn pin_of(cpu: &mut Cpu, this: u32) -> Result<(u32, &mut SplitterPin), u32> {
    let (_, id) = owner(cpu, this)?;
    splitter_pin(cpu, id).map(|p| (id, p)).ok_or(E_POINTER)
}

/// The splitter that `this` is. One that takes any stream hasn't found out
/// yet which it is, and says it is the AVI one.
fn parser_of(cpu: &mut Cpu, this: u32) -> Result<&'static Parser, u32> {
    let k = pin_of(cpu, this)?.1.parser as usize;
    Ok(PARSERS.get(k).unwrap_or(&PARSERS[AVI]))
}

/// The bytes that the graph `id` plays from a pin of the program's, what
/// they hold, and a name for them that no other stream of the graph's
/// has. None when it rendered no such pin.
pub(super) fn source(cpu: &mut Cpu, id: u32) -> Option<(Arc<Vec<u8>>, Arc<Media>, String)> {
    let at = *graph(cpu, id)?.source;
    let pin = match super::kind(cpu, at)? {
        Kind::Splitter { s } => s.pin,
        _ => return None,
    };
    let p = splitter_pin(cpu, pin)?;
    if p.peer == 0 {
        return None;
    }
    let media = match &p.media {
        Some(m) => m.clone(),
        None => {
            let m = Arc::new(Media::parse(&p.data, true)?);
            p.media = Some(m.clone());
            m
        }
    };
    Some((p.data.clone(), media, format!("DirectShow stream {at}")))
}

/// Whether the connection `j` of the graph `id` is the one to the splitter
/// it plays a stream through. It goes by the input pin, which the joint
/// keeps: `j.to` can name a splitter that is gone.
pub(super) fn plays_through(cpu: &mut Cpu, id: u32, j: &Joint) -> bool {
    let splitter = graph(cpu, id).map_or(0, |g| *g.source);
    let pin = match super::kind(cpu, splitter) {
        Some(Kind::Splitter { s }) => s.pin,
        _ => return false,
    };
    super::object_of(cpu, j.input) == Some(pin)
}

/// The graph `id` no longer plays through its splitter, whatever its state:
/// the device closes. The splitter's object, with the graph's reference on
/// it, or 0 for none. Its pin stays connected to the program's until their
/// connection is undone.
pub(super) fn take_splitter(cpu: &mut Cpu, id: u32) -> u32 {
    let splitter = graph(cpu, id).map_or(0, |g| std::mem::take(&mut *g.source));
    if splitter != 0 {
        graph::close_player(cpu, id);
    }
    splitter
}

// Render.

/// IGraphBuilder::Render(this, pin). The calls into the program come
/// first (`step`). When they have connected a splitter, the method runs
/// again with the graph's `connect_tried` set, as RenderFile does, and
/// opens the graph's device.
pub fn render(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let pin = args[1];
    if pin == 0 {
        return Some(E_POINTER);
    }
    if !graph(cpu, id).is_some_and(|g| g.connect_tried) {
        return filter::render_pin(cpu, id, pin);
    }
    let done = graph::with_calls(cpu, |cpu| graph::render_source(cpu, id))?;
    if let Some(g) = graph(cpu, id) {
        g.connect_tried = false;
    }
    if (done as i32) < 0 {
        return filter::undo_source(cpu, id, done);
    }
    // The renderer and the decoder are the filters added last now.
    if let Some(g) = graph(cpu, id) {
        *g.newer = 0;
    }
    Some(done)
}

/// The steps of `filter::connect_step` that are Render's own, from
/// `filter::S_RENDER` on.
const R_START: u16 = filter::S_RENDER;
const R_INFO: u16 = R_START + 1;
const R_MEMBER: u16 = R_START + 2;
const R_CONNECTED: u16 = R_START + 3;
const R_BUSY: u16 = R_START + 4;
const R_FREE: u16 = R_START + 5;
const R_TYPES: u16 = R_START + 6;
const R_NEXT: u16 = R_START + 7;
const R_TYPE: u16 = R_START + 8;
const R_TYPED: u16 = R_START + 9;
const R_TARGETS: u16 = R_START + 10;
pub(super) const R_SPLITTER: u16 = R_START + 11;
const R_JOINED: u16 = R_START + 12;
const R_DONE: u16 = R_START + 13;

/// The connection's variables that Render uses for itself: the pin it
/// renders, which the joint made with it then holds, the pin's filter,
/// an enumerator, the splitter tried and the HRESULT that Render fails
/// with.
use filter::{V_ENUM, V_GRAPH, V_OUT, V_OWN, V_RENDER, V_SOURCE, V_TYPES};
const V_SPLITTER: usize = V_OWN;
const V_RESULT: usize = V_TYPES;

/// `V_RENDER`, which is less when the connection isn't Render's: the pin
/// has no connection yet; a filter of the program's took it; and one after
/// that filter has an output that nothing took.
pub(super) const UNCONNECTED: u32 = 2;
pub(super) const CONNECTED: u32 = 3;
pub(super) const PARTIAL: u32 = 4;

/// The place of the splitter for the pin's stream in `PARSERS`, while the
/// pin's types are read: `NO_PARSER` for none, and `ANY_PARSER` for a
/// stream without a subtype, which goes by the bytes it starts with.
const V_PARSER: usize = filter::V_ONLY;
const NO_PARSER: u32 = 0xFFFF_FFFF;
const ANY_PARSER: u32 = 0xFFFF_FFFE;

/// What Render returns once the filters after the pin are rendered, by
/// `V_RENDER`: None when the connection isn't Render's.
pub(super) fn result(state: u32) -> Option<u32> {
    match state {
        UNCONNECTED | CONNECTED => Some(S_OK),
        PARTIAL => Some(VFW_S_PARTIAL_RENDER),
        _ => None,
    }
}

fn goto(step: u16) -> Next {
    Next::call(0, &[], step)
}

/// Fail with `result` once the pin has been let go of.
fn fail(cpu: &mut Cpu, t: &mut Task, result: u32) -> Next {
    t.set(V_RESULT, result);
    let pin = t.var(V_OUT);
    t.set(V_OUT, 0);
    call_method(cpu, pin, filter::RELEASE, &[], R_DONE)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let id = t.var(V_GRAPH);
    let s = t.scratch;
    let out = cpu.bus.guest_read_32(s);
    let failed = (value as i32) < 0;
    let pin = t.var(V_OUT);
    match t.step {
        R_START => {
            // The reference that the joint takes over.
            if crate::win32::ole32::stream::method(cpu, pin, PIN_QUERY_PIN_INFO).is_none() {
                return Next::Done(E_POINTER);
            }
            call_method(cpu, pin, filter::ADD_REF, &[], R_INFO)
        }
        R_INFO => {
            let info = s + filter::C_TYPE;
            cpu.bus.guest_write_32(info, 0);
            call_method(cpu, pin, PIN_QUERY_PIN_INFO, &[info], R_MEMBER)
        }
        R_MEMBER => {
            let from = cpu.bus.guest_read_32(s + filter::C_TYPE);
            if failed {
                return fail(cpu, t, value);
            }
            // The graph holds its own reference on a filter in it.
            t.set(V_SOURCE, from);
            call_method(cpu, from, filter::RELEASE, &[], R_CONNECTED)
        }
        R_CONNECTED => {
            let from = t.var(V_SOURCE);
            let own = super::object_of(cpu, from);
            let within = filter::in_graph(cpu, id)
                .iter()
                .any(|m| if m.own { Some(m.at) == own } else { m.at == from });
            if !within {
                return fail(cpu, t, VFW_E_NOT_IN_GRAPH);
            }
            if cpu.bus.guest_read_32(s + filter::C_TYPE + 4) != 1 {
                return fail(cpu, t, VFW_E_CANNOT_RENDER);
            }
            cpu.bus.guest_write_32(s, 0);
            call_method(cpu, pin, PIN_CONNECTED_TO, &[s], R_BUSY)
        }
        R_BUSY => {
            if out != 0 {
                t.set(V_RESULT, VFW_E_ALREADY_CONNECTED);
                t.set(V_ENUM, pin);
                t.set(V_OUT, 0);
                // ConnectedTo's reference, then the pin's.
                return call_method(cpu, out, filter::RELEASE, &[], R_DONE);
            }
            // A connection of the graph's whose output pin let go of it
            // alone: the graph does too.
            let stale = graph(cpu, id).and_then(|g| {
                let k = g.joints.iter().position(|j| j.out == pin)?;
                Some(g.joints.remove(k))
            });
            let Some(j) = stale else {
                return goto(R_FREE);
            };
            if plays_through(cpu, id, &j) {
                // Its pin, which the joint held too, disconnects next.
                let splitter = take_splitter(cpu, id);
                super::drop_ref(cpu, splitter);
            }
            t.set(V_ENUM, j.input);
            call_method(cpu, pin, filter::RELEASE, &[], R_TARGETS)
        }
        R_TARGETS => {
            // The stale connection's input pin.
            let input = t.var(V_ENUM);
            if t.var(V_TYPES) == 0 {
                t.set(V_TYPES, 1);
                return call_method(cpu, input, filter::PIN_DISCONNECT, &[], R_TARGETS);
            }
            t.set(V_TYPES, 0);
            t.set(V_ENUM, 0);
            call_method(cpu, input, filter::RELEASE, &[], R_FREE)
        }
        R_FREE => {
            t.set(V_PARSER, NO_PARSER);
            cpu.bus.guest_write_32(s, 0);
            call_method(cpu, pin, PIN_ENUM_MEDIA_TYPES, &[s], R_TYPES)
        }
        R_TYPES => {
            if failed || out == 0 {
                return fail(cpu, t, if failed { value } else { VFW_E_CIRCULAR_GRAPH });
            }
            t.set(V_ENUM, out);
            t.set(V_OWN, 0);
            goto(R_NEXT)
        }
        R_NEXT => {
            cpu.bus.guest_write_32(s, 0);
            let e = t.var(V_ENUM);
            call_method(cpu, e, ENUM_NEXT, &[1, s, s + filter::C_FETCHED], R_TYPE)
        }
        R_TYPE => {
            if value != S_OK || out == 0 {
                let e = t.var(V_ENUM);
                t.set(V_ENUM, 0);
                return call_method(cpu, e, filter::RELEASE, &[], R_TYPED);
            }
            // The type is the caller's to free.
            let mt = filter::read_media_type(cpu, out);
            sample::free_media_type(cpu, out);
            t.set(V_OWN, t.var(V_OWN) + 1);
            if t.var(V_PARSER) == NO_PARSER
                && let Some(mt) = mt
            {
                t.set(V_PARSER, parser_for(&mt));
            }
            goto(R_NEXT)
        }
        R_TYPED => {
            // A decoder's output pin before its input has a type.
            if t.var(V_OWN) == 0 {
                return fail(cpu, t, VFW_E_CIRCULAR_GRAPH);
            }
            t.set(V_RENDER, UNCONNECTED);
            goto(S_TARGET)
        }
        R_SPLITTER => {
            // None of the program's filters took the pin.
            let parser = t.var(V_PARSER);
            // One stream plays through the graph's device.
            let busy = crate::win32::winmm::mci::graph_device(cpu, id).is_some();
            if parser == NO_PARSER || busy {
                return fail(cpu, t, VFW_E_CANNOT_RENDER);
            }
            let Some((splitter, input)) = make_splitter(cpu, id, parser) else {
                return fail(cpu, t, E_OUTOFMEMORY);
            };
            t.set(V_SPLITTER, splitter);
            t.set(V_ENUM, input);
            call_method(cpu, pin, PIN_CONNECT, &[input, 0], R_JOINED)
        }
        R_JOINED => {
            let (splitter, input) = (t.var(V_SPLITTER), t.var(V_ENUM));
            t.set(V_ENUM, 0);
            // A pin that connected without asking ours has no stream.
            let connected = super::object_of(cpu, input)
                .and_then(|p| splitter_pin(cpu, p))
                .is_some_and(|p| p.peer != 0);
            if failed || !connected {
                // The reference for the joint, and the graph's own.
                if let Some(p) = super::object_of(cpu, input) {
                    super::drop_ref(cpu, p);
                }
                super::drop_ref(cpu, splitter);
                // Windows' graph goes on to other splitters after the
                // MPEG one refused what isn't MPEG, and finds none.
                let result = if failed && value != E_INVALIDARG {
                    value
                } else {
                    VFW_E_CANNOT_RENDER
                };
                return fail(cpu, t, result);
            }
            let to = super::block(cpu, splitter, SPLITTER).unwrap_or(0);
            let joint = Joint {
                from: t.var(V_SOURCE),
                out: pin,
                to,
                input,
            };
            // One left from a stream whose device is gone already.
            let old = take_splitter(cpu, id);
            super::drop_ref(cpu, old);
            if let Some(g) = graph(cpu, id) {
                g.joints.push(joint);
                *g.source = splitter;
                *g.late = g.state == filter::STATE_RUNNING;
            }
            if let Some((_, _, name)) = source(cpu, id)
                && let Some(g) = graph(cpu, id)
            {
                g.file = name;
            }
            // The stream's pictures try the program's other filters as a
            // file's do, and then the method runs again.
            for v in [V_OUT, V_SOURCE, V_SPLITTER, V_PARSER, V_RENDER] {
                t.set(v, 0);
            }
            goto(S_START)
        }
        _ => {
            // R_DONE, which lets go of the pin left in `V_ENUM`.
            let left = t.var(V_ENUM);
            if left != 0 {
                t.set(V_ENUM, 0);
                return call_method(cpu, left, filter::RELEASE, &[], R_DONE);
            }
            Next::Done(t.var(V_RESULT))
        }
    }
}

/// The splitter for a pin that offers `mt`.
fn parser_for(mt: &MediaType) -> u32 {
    if mt.head[..16] != MEDIATYPE_STREAM.0 {
        return NO_PARSER;
    }
    if mt.head[16..32] == [0; 16] {
        return ANY_PARSER;
    }
    PARSERS
        .iter()
        .position(|p| p.subtypes.iter().any(|s| s.0 == mt.head[16..32]))
        .map_or(NO_PARSER, |k| k as u32)
}

/// A splitter of the graph `id`: its filter's object, with the graph's
/// reference, and its input pin's interface, with one for the joint.
fn make_splitter(cpu: &mut Cpu, id: u32, parser: u32) -> Option<(u32, u32)> {
    let pin = super::add(
        cpu,
        Kind::SplitterPin {
            p: SplitterPin {
                graph: id,
                parser,
                ..SplitterPin::default()
            },
        },
    );
    let splitter = super::add(
        cpu,
        Kind::Splitter {
            s: Splitter { graph: id, pin },
        },
    );
    splitter_pin(cpu, pin)?.filter = splitter;
    let input = super::pointer(cpu, pin);
    if input == 0 || super::block(cpu, splitter, SPLITTER).is_none() {
        if input != 0 {
            super::drop_ref(cpu, pin);
        }
        super::drop_ref(cpu, splitter);
        return None;
    }
    Some((splitter, input))
}

// The splitter's input pin.

/// The steps of ReceiveConnection, and its variables after the job: the
/// pin's object, the program's pin, its IAsyncReader, the allocator
/// offered and the one the reader gave, how much is read and of how much,
/// the block it is read into, the result and where the release list is.
const C_PIN: usize = 1;
const C_PEER: usize = 2;
const C_READER: usize = 3;
const C_OFFERED: usize = 4;
const C_GIVEN: usize = 5;
const C_AT: usize = 6;
const C_LENGTH: usize = 7;
const C_BLOCK: usize = 8;
const C_RESULT: usize = 9;
const C_VARS: usize = 10;

const READ_START: u16 = 0;
const READ_QUERIED: u16 = 1;
const READ_ALLOCATED: u16 = 2;
const READ_MEASURED: u16 = 3;
const READ_NEXT: u16 = 4;
const READ_DONE: u16 = 5;
const READ_FAILED: u16 = 6;
const READ_RELEASED: u16 = 7;
const READ_KEPT: u16 = 8;

/// The scratch space: what a call gives back, IID_IAsyncReader, and the
/// allocator's properties, or the stream's length and how much of it is
/// there.
const SCRATCH: u32 = 64;
const IID: u32 = 8;
const PROPS: u32 = 32;

/// How much of the stream each SyncRead asks for.
const PIECE: u32 = 64 * 1024;

/// IPin::ReceiveConnection(this, pin, type): the splitter takes the
/// stream of the program's pin, and reads it.
pub fn receive_connection(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    let (id, p) = hr!(pin_of(cpu, args[0]));
    if p.peer != 0 {
        return Some(VFW_E_ALREADY_CONNECTED);
    }
    let parser = p.parser;
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    let Some(mt) = filter::read_media_type(cpu, args[2]) else {
        return Some(E_POINTER);
    };
    if parser_for(&mt) != parser {
        return Some(VFW_E_TYPE_NOT_ACCEPTED);
    }
    let p = splitter_pin(cpu, id)?;
    (p.head, p.format) = (mt.head, mt.format);
    let mut vars = vec![0; C_VARS];
    vars[0] = filter::JOB_READ;
    vars[C_PIN] = id;
    vars[C_PEER] = args[1];
    task::start(cpu, task::DSHOW, vars, SCRATCH)
}

/// What the bytes are that the pin `id` has read: S_OK, and the splitter
/// that reads them for one that took a stream without a subtype.
fn recognize(cpu: &mut Cpu, id: u32) -> u32 {
    let Some(p) = splitter_pin(cpu, id) else {
        return E_POINTER;
    };
    let form = p.data.get(8..12).filter(|_| p.data.starts_with(b"RIFF"));
    let found = match form {
        Some(b"WAVE") => Some(WAVE),
        Some(b"AVI ") => Some(AVI),
        Some(_) => None,
        None => Some(MPEG),
    };
    if p.parser == ANY_PARSER {
        // Each splitter but the MPEG one looks at the bytes of a stream
        // without a subtype.
        match found {
            Some(k) if k != MPEG => p.parser = k as u32,
            _ => return VFW_E_TYPE_NOT_ACCEPTED,
        }
    }
    let media = (found == Some(p.parser as usize))
        .then(|| Media::parse(&p.data, true))
        .flatten();
    match media {
        Some(m) => {
            p.media = Some(Arc::new(m));
            S_OK
        }
        None if p.parser as usize == MPEG => E_INVALIDARG,
        None if p.parser as usize == WAVE => VFW_E_INVALID_FILE_FORMAT,
        None if found == Some(AVI) => VFW_E_NO_DECOMPRESSOR,
        None => VFW_E_TYPE_NOT_ACCEPTED,
    }
}

/// ReceiveConnection's calls into the program.
pub(super) fn read_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let out = cpu.bus.guest_read_32(s);
    let failed = (value as i32) < 0;
    let fail = |t: &mut Task, result: u32| {
        t.set(C_RESULT, result);
        goto(READ_FAILED)
    };
    match t.step {
        READ_START => {
            IID_IASYNC_READER.write(cpu, s + IID);
            let peer = t.var(C_PEER);
            call_method(
                cpu,
                peer,
                filter::QUERY_INTERFACE,
                &[s + IID, s],
                READ_QUERIED,
            )
        }
        READ_QUERIED => {
            if failed || out == 0 {
                // A pin that pushes its stream has none.
                return fail(t, E_INVALIDARG);
            }
            t.set(C_READER, out);
            let a = sample::new_allocator(cpu);
            t.set(C_OFFERED, a);
            let Some(offered) = super::block(cpu, a, super::ALLOCATOR) else {
                return fail(t, E_OUTOFMEMORY);
            };
            // The buffers, their size, alignment and prefix.
            for (k, v) in [4, PIECE, 1, 0].into_iter().enumerate() {
                cpu.bus.guest_write_32(s + PROPS + 4 * k as u32, v);
            }
            cpu.bus.guest_write_32(s, 0);
            let args = [offered, s + PROPS, s];
            call_method(cpu, out, READER_REQUEST_ALLOCATOR, &args, READ_ALLOCATED)
        }
        READ_ALLOCATED => {
            if failed {
                return fail(t, value);
            }
            t.set(C_GIVEN, out);
            cpu.bus.guest_fill(s + PROPS, 16, 0);
            let reader = t.var(C_READER);
            let args = [s + PROPS, s + PROPS + 8];
            call_method(cpu, reader, READER_LENGTH, &args, READ_MEASURED)
        }
        READ_MEASURED => {
            let length = super::get64(cpu, s + PROPS).unwrap_or(0);
            if failed {
                return fail(t, value);
            }
            if length == 0 {
                return fail(t, VFW_E_TYPE_NOT_ACCEPTED);
            }
            let (Ok(length), block) = (i32::try_from(length), task_alloc(cpu, PIECE)) else {
                return fail(t, E_OUTOFMEMORY);
            };
            t.set(C_BLOCK, block);
            if block == 0 {
                return fail(t, E_OUTOFMEMORY);
            }
            t.set(C_LENGTH, length as u32);
            goto(READ_NEXT)
        }
        READ_NEXT => {
            let (at, length) = (t.var(C_AT), t.var(C_LENGTH));
            if at >= length {
                let result = recognize(cpu, t.var(C_PIN));
                t.set(C_RESULT, result);
                return goto(if result == S_OK {
                    READ_KEPT
                } else {
                    READ_FAILED
                });
            }
            let (reader, block) = (t.var(C_READER), t.var(C_BLOCK));
            let n = PIECE.min(length - at);
            cpu.bus.guest_fill(block, n as usize, 0);
            let args = [at, 0, n, block];
            call_method(cpu, reader, READER_SYNC_READ, &args, READ_DONE)
        }
        READ_DONE => {
            if failed {
                return fail(t, value);
            }
            let (at, length) = (t.var(C_AT), t.var(C_LENGTH));
            let mut piece = vec![0; PIECE.min(length - at) as usize];
            cpu.bus.guest_read_bytes(t.var(C_BLOCK), &mut piece);
            // S_FALSE: fewer bytes than asked for, from a reader whose
            // Length says more than it has. They are the stream's last, and
            // zeros follow them here.
            let short = value == S_FALSE;
            t.set(C_AT, if short { length } else { at + piece.len() as u32 });
            if let Some(p) = splitter_pin(cpu, t.var(C_PIN)) {
                Arc::make_mut(&mut p.data).extend_from_slice(&piece);
            }
            goto(READ_NEXT)
        }
        READ_KEPT => {
            // The connection takes over the references on the reader and
            // the allocator, and takes one on the program's pin.
            let (peer, reader, allocator) = (t.var(C_PEER), t.var(C_READER), t.var(C_GIVEN));
            t.set(C_READER, 0);
            t.set(C_GIVEN, 0);
            if let Some(p) = splitter_pin(cpu, t.var(C_PIN)) {
                (p.peer, p.reader, p.allocator) = (peer, reader, allocator);
            }
            call_method(cpu, peer, filter::ADD_REF, &[], READ_RELEASED)
        }
        READ_FAILED => {
            if let Some(p) = splitter_pin(cpu, t.var(C_PIN)) {
                p.data = Arc::default();
            }
            goto(READ_RELEASED)
        }
        _ => {
            // READ_RELEASED: what the connection doesn't keep goes.
            for v in [C_GIVEN, C_READER] {
                let this = t.var(v);
                if this != 0 {
                    t.set(v, 0);
                    return call_method(cpu, this, filter::RELEASE, &[], READ_RELEASED);
                }
            }
            if t.var(C_BLOCK) != 0 {
                task_free(cpu, t.var(C_BLOCK));
            }
            if t.var(C_OFFERED) != 0 {
                super::drop_ref(cpu, t.var(C_OFFERED));
            }
            Next::Done(t.var(C_RESULT))
        }
    }
}

/// IPin::Disconnect(this): the splitter lets go of the program's pin, and
/// the graph's device, which played its stream, closes. S_FALSE when not
/// connected.
pub fn disconnect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reserve(cpu)?;
    let (id, p) = hr!(pin_of(cpu, args[0]));
    if p.peer == 0 {
        return Some(S_FALSE);
    }
    let (owner, filter) = (p.graph, p.filter);
    if graph(cpu, owner).is_some_and(|g| g.state != filter::STATE_STOPPED && *g.source == filter) {
        return Some(VFW_E_NOT_STOPPED);
    }
    let p = splitter_pin(cpu, id)?;
    let held = [p.allocator, p.reader, p.peer];
    *p = SplitterPin {
        graph: p.graph,
        filter: p.filter,
        parser: p.parser,
        ..SplitterPin::default()
    };
    if graph(cpu, owner).is_some_and(|g| *g.source == filter) {
        let splitter = take_splitter(cpu, owner);
        // The program may have let go of it: this call still has its pin.
        super::hold(cpu, id);
        super::drop_ref(cpu, splitter);
        super::drop_ref(cpu, id);
    }
    refs(cpu, 0, &held)
}

/// IPin::ConnectedTo(this, out).
pub fn connected_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let peer = hr!(pin_of(cpu, args[0])).1.peer;
    if peer == 0 {
        hr!(put32(cpu, args[1], 0));
        return Some(VFW_E_NOT_CONNECTED);
    }
    give_peer(cpu, args[1], peer)
}

/// IPin::ConnectionMediaType(this, out).
pub fn connection_media_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let p = hr!(pin_of(cpu, args[0])).1;
    let (connected, head, format) = (p.peer != 0, p.head.clone(), p.format.clone());
    let at = args[1];
    if at == 0 || !cpu.bus.guest_probe(at, filter::MEDIA_TYPE, true) {
        return Some(E_POINTER);
    }
    if !connected {
        cpu.bus.guest_fill(at, filter::MEDIA_TYPE, 0);
        return Some(VFW_E_NOT_CONNECTED);
    }
    Some(if filter::write_media_type(cpu, at, &head, &format) {
        S_OK
    } else {
        E_OUTOFMEMORY
    })
}

/// IPin::QueryPinInfo(this, info): its filter, with a reference taken,
/// its direction and its name.
pub fn query_pin_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = hr!(parser_of(cpu, args[0])).pin;
    let filter = hr!(pin_of(cpu, args[0])).1.filter;
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 264, true) {
        return Some(E_POINTER);
    }
    // 0 once the filter is gone.
    let at = super::pointer(cpu, filter);
    cpu.bus.guest_write_32(info, at);
    cpu.bus.guest_write_32(info + 4, 0);
    write_wide(cpu, info + 8, name, 128);
    Some(S_OK)
}

/// IPin::QueryDirection(this, out): an input pin.
pub fn query_direction(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(pin_of(cpu, args[0]));
    Some(put32(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

/// IPin::QueryId(this, out): its name, in a block of the task heap.
pub fn query_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = hr!(parser_of(cpu, args[0])).pin;
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(E_POINTER);
    }
    let at = task_alloc(cpu, (name.len() as u32 + 1) * 2);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    write_wide(cpu, at, name, name.len() + 1);
    Some(put32(cpu, args[1], at).map_or_else(|e| e, |_| S_OK))
}

/// IPin::QueryAccept(this, type).
pub fn query_accept(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let parser = hr!(pin_of(cpu, args[0])).1.parser;
    let Some(mt) = filter::read_media_type(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    Some(if parser_for(&mt) == parser {
        S_OK
    } else {
        S_FALSE
    })
}

// The splitter's filter, which has nothing to do as the graph moves.

/// IPersist::GetClassID(this, out).
pub fn get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let class = hr!(parser_of(cpu, args[0])).class;
    Some(if class.write(cpu, args[1]) {
        S_OK
    } else {
        E_POINTER
    })
}

/// IMediaFilter::GetState(this, timeout, out): the graph's state.
pub fn get_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(pin_of(cpu, args[0])).1.graph;
    let state = graph(cpu, id).map_or(filter::STATE_STOPPED, |g| g.state);
    Some(put32(cpu, args[2], state).map_or_else(|e| e, |_| S_OK))
}

/// IMediaFilter::GetSyncSource(this, out): no clock.
pub fn get_sync_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(put32(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

/// IBaseFilter::EnumPins(this, out): its input pin.
pub fn enum_pins(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, pin) = hr!(owner(cpu, args[0]));
    renderer::give_pin_enum(cpu, pin, args[1])
}

/// IBaseFilter::FindPin(this, id, out): its input pin, by its name.
pub fn find_pin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, pin) = hr!(owner(cpu, args[0]));
    let name = hr!(parser_of(cpu, args[0])).pin;
    hr!(put32(cpu, args[2], 0));
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    if read_wide(cpu, args[1], 128) != name {
        return Some(VFW_E_NOT_FOUND);
    }
    let at = super::pointer(cpu, pin);
    cpu.bus.guest_write_32(args[2], at);
    Some(if at == 0 { E_OUTOFMEMORY } else { S_OK })
}

/// IBaseFilter::QueryFilterInfo(this, info): its name, and its graph with
/// a reference taken while it is in it.
pub fn query_filter_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _) = hr!(owner(cpu, args[0]));
    let name = hr!(parser_of(cpu, args[0])).name;
    let owner = hr!(pin_of(cpu, args[0])).1.graph;
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 260, true) {
        return Some(E_POINTER);
    }
    write_wide(cpu, info, name, 128);
    let at = if graph(cpu, owner).is_some_and(|g| *g.source == id) {
        super::pointer(cpu, owner)
    } else {
        0
    };
    cpu.bus.guest_write_32(info + 256, at);
    Some(S_OK)
}

/// The interfaces of the splitter and of its pin.
pub(super) static FILTER_INTERFACES: &[(Guid, Iface)] = &[
    (IID_IBASE_FILTER, SPLITTER),
    (IID_IMEDIA_FILTER, SPLITTER),
    (IID_IPERSIST, SPLITTER),
];
pub(super) static PIN_INTERFACES: &[(Guid, Iface)] = &[(IID_IPIN, SPLITTER_PIN)];

crate::state_fields!(Splitter { graph, pin });
crate::state_fields!(SplitterPin {
    graph,
    filter,
    parser,
    peer,
    reader,
    allocator,
    head,
    format,
    data
} skip {
    media
});
