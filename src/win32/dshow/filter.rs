//! The program's own filters in a filter graph (graph.rs): AddFilter
//! joins one to the graph, and RenderFile connects the MPEG video
//! decoder's output pin to one of their input pins, which then takes the
//! movie's pictures in media samples through IMemInputPin::Receive, as
//! a program's video renderer does on Windows. The graph moves them
//! through Pause, Run and Stop with itself, gives them its reference
//! clock (sample.rs), and passes on the events they tell it through
//! IMediaEventSink.
//!
//! How it is done follows Wine's quartz and strmbase (filtergraph.c,
//! strmbase's pin.c, quartz_transform.c), which follow Windows'. The
//! filters are tried from the one added last, as Windows' graph keeps
//! them (`newest`), and their pins in the order they give them. The
//! decoder's output pin tries the input pin's own media types first,
//! then its own, in the MPEG video decoder's order: YV12, YUY2, UYVY,
//! RGB24, RGB32, RGB565 and RGB555. A type is tried with
//! ReceiveConnection, and the pin that takes it gives its IMemInputPin.
//! The allocator is chosen as the base classes' DecideAllocator chooses
//! it: the pin's requirements (GetAllocatorRequirements), then the pin's
//! allocator (GetAllocator), sized for a picture with SetProperties and
//! given back with NotifyAllocator. When the pin has none, or the
//! allocator or the pin refuses, the decoder's own memory allocator is
//! sized and given instead. The pin's allocator may be a memory
//! allocator of the graph's, or one of the program's own, such as a
//! renderer's that hands out DirectDraw surfaces. The sound, if the file
//! has any, plays through the graph's MPEGVideo device, opened without
//! a window.
//!
//! The graph then renders the output pins of the filter that took the
//! pictures, as Windows' graph builder renders a filter's outputs after
//! it connects the filter's input (Wine's `autoplug_through`): each one
//! not yet connected is connected with its own IPin::Connect to a free
//! input pin of another of the program's filters, which renders that
//! filter's outputs in turn. A program's transform filter between the
//! decoder and its renderer gets its renderer so. The graph keeps those
//! connections (`Joint`) to undo them when a filter leaves it, and moves
//! the filters through the states from the renderers up.
//!
//! The decoder's output pin enumerates its types (EnumMediaTypes), which
//! a program's transform-in-place filter passes on as its own, and
//! IFilterGraph::Reconnect connects the decoder to the program's pin
//! again, as Wine's ReconnectEx does for a stopped graph: both ends
//! disconnect and the connection is made as RenderFile makes it, the
//! pin's own types first. The base classes' ReconnectPin calls it when
//! an in-place filter's output takes another type than its input has.
//!
//! Every call into the program goes through a task (task.rs): the
//! connection's steps (`connect_step`), lists of calls the graph's
//! methods make (`list_step`), and each call of the decoder's streaming
//! thread (`stream_thread`), a thread of the process's own that delivers
//! the pictures one after another while the graph is paused or runs.
//! It waits for a free sample of the allocator, fills it with the next
//! picture, timed from the segment's start, and hands it over; the
//! renderer holds it until its time on the clock comes. With the
//! program's allocator each of those is a call into the program
//! (`sample_step`): GetBuffer, the sample's methods, Receive and
//! Release, and the decoder's output pin commits and decommits the
//! allocator as the graph leaves Stopped and stops. After the last
//! picture it calls EndOfStream, and the renderer then tells the graph
//! EC_COMPLETE.
//!
//! Wine's quartz is under the LGPL 2.1 or later; what is taken from it
//! here is its behaviour, with credit to its authors.
//!
//! The files' notices: Copyright 2002 Lionel Ulmer, Copyright 2004
//! Christian Costa (filtergraph.c), Copyright 2003 Robert Shearman,
//! Copyright 2010 Aric Stewart, CodeWeavers (pin.c), Copyright 2022 Anton
//! Baskanov (quartz_transform.c).

use super::filters::Member;
use super::graph::{graph, graph_of};
use super::sample;
use super::{
    E_FAIL, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Kind, S_FALSE, S_OK, VFW_E_ALREADY_CONNECTED,
    VFW_E_NO_ACCEPTABLE_TYPES, VFW_E_NOT_CONNECTED, VFW_E_NOT_FOUND, VFW_E_NOT_STOPPED,
    VFW_S_DUPLICATE_NAME, put32,
};
use crate::cpu::Cpu;
use crate::win32::com::Guid;
use crate::win32::gdi32::surface::dib_stride;
use crate::win32::ole32::stream::method;
use crate::win32::task::{self, Next, Task};
use crate::win32::thread::{self, Wait};
use crate::win32::winmm::mci::media::{self, Media, Pictures};
use std::sync::Arc;

/// IMediaControl's states, which IMediaFilter's are too.
pub const STATE_STOPPED: u32 = 0;
pub const STATE_PAUSED: u32 = 1;
pub const STATE_RUNNING: u32 = 2;

/// PIN_DIRECTION's.
const PINDIR_INPUT: u32 = 0;
const PINDIR_OUTPUT: u32 = 1;

/// The methods' places in their vtables.
pub(super) const RELEASE: u32 = 2;
pub(super) const ADD_REF: u32 = 1;
pub(super) const QUERY_INTERFACE: u32 = 0;
const FILTER_STOP: u32 = 4;
const FILTER_PAUSE: u32 = 5;
const FILTER_RUN: u32 = 6;
const FILTER_SET_SYNC_SOURCE: u32 = 8;
const FILTER_ENUM_PINS: u32 = 10;
const FILTER_JOIN_FILTER_GRAPH: u32 = 13;
const ENUM_NEXT: u32 = 3;
const PIN_CONNECT: u32 = 3;
pub(super) const PIN_RECEIVE_CONNECTION: u32 = 4;
pub(super) const PIN_DISCONNECT: u32 = 5;
const PIN_CONNECTED_TO: u32 = 6;
const PIN_QUERY_PIN_INFO: u32 = 8;
pub(super) const PIN_QUERY_DIRECTION: u32 = 9;
const PIN_ENUM_MEDIA_TYPES: u32 = 12;
pub(super) const PIN_END_OF_STREAM: u32 = 14;
pub(super) const PIN_NEW_SEGMENT: u32 = 17;
pub(super) const INPUT_GET_ALLOCATOR: u32 = 3;
pub(super) const INPUT_NOTIFY_ALLOCATOR: u32 = 4;
pub(super) const INPUT_GET_ALLOCATOR_REQUIREMENTS: u32 = 5;
pub(super) const INPUT_RECEIVE: u32 = 6;
pub(super) const ALLOCATOR_SET_PROPERTIES: u32 = 3;
pub(super) const ALLOCATOR_COMMIT: u32 = 5;
pub(super) const ALLOCATOR_DECOMMIT: u32 = 6;
pub(super) const ALLOCATOR_GET_BUFFER: u32 = 7;
pub(super) const SAMPLE_GET_POINTER: u32 = 3;
pub(super) const SAMPLE_GET_SIZE: u32 = 4;
pub(super) const SAMPLE_SET_TIME: u32 = 6;
pub(super) const SAMPLE_SET_SYNC_POINT: u32 = 8;
pub(super) const SAMPLE_SET_ACTUAL_DATA_LENGTH: u32 = 12;
pub(super) const SAMPLE_SET_DISCONTINUITY: u32 = 16;
const SAMPLE_SET_MEDIA_TIME: u32 = 18;

/// The decoder's name and its output pin's, as Windows' MPEG video
/// decoder has them.
const DECODER_NAME: &str = "MPEG Video Decoder";
const PIN_NAME: &str = "Output";

/// MEDIATYPE_Video and FORMAT_VideoInfo.
const MEDIATYPE_VIDEO: Guid = Guid::new(
    0x7364_6976,
    0,
    0x10,
    [0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71],
);
const FORMAT_VIDEO_INFO: Guid = Guid::new(
    0x0558_9F80,
    0xC356,
    0x11CE,
    [0xBF, 0x01, 0x00, 0xAA, 0x00, 0x55, 0x59, 0x5A],
);

/// The subtype {fourcc-0000-0010-8000-00AA00389B71} of a FOURCC.
pub(super) const fn fourcc_subtype(fourcc: u32) -> Guid {
    Guid::new(fourcc, 0, 0x10, [0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71])
}

/// The RGB subtypes, {E436EBxx-524F-11CE-9F53-0020AF0BA770}.
const fn rgb_subtype(d1: u32) -> Guid {
    Guid::new(
        d1,
        0x524F,
        0x11CE,
        [0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70],
    )
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

/// AM_MEDIA_TYPE's size, VIDEOINFOHEADER's, and the most of a format
/// block of the program's that the connection copies.
pub(super) const MEDIA_TYPE: usize = 72;
const VIDEO_INFO: usize = 88;
const MAX_FORMAT: usize = 1200;

/// A kind of picture the decoder gives.
struct Format {
    subtype: Guid,
    compression: u32,
    bits: u16,
    /// RGB565's masks, after the header.
    masks: Option<[u32; 3]>,
}

/// The decoder's output types, in the order it offers them (Wine's
/// quartz_transform.c).
static FORMATS: [Format; 7] = [
    Format {
        subtype: fourcc_subtype(0x3231_5659),
        compression: 0x3231_5659,
        bits: 12,
        masks: None,
    },
    Format {
        subtype: fourcc_subtype(0x3259_5559),
        compression: 0x3259_5559,
        bits: 16,
        masks: None,
    },
    Format {
        subtype: fourcc_subtype(0x5956_5955),
        compression: 0x5956_5955,
        bits: 16,
        masks: None,
    },
    Format {
        subtype: rgb_subtype(0xE436_EB7D),
        compression: BI_RGB,
        bits: 24,
        masks: None,
    },
    Format {
        subtype: rgb_subtype(0xE436_EB7E),
        compression: BI_RGB,
        bits: 32,
        masks: None,
    },
    Format {
        subtype: rgb_subtype(0xE436_EB7B),
        compression: BI_BITFIELDS,
        bits: 16,
        masks: Some([0xF800, 0x07E0, 0x001F]),
    },
    Format {
        subtype: rgb_subtype(0xE436_EB7C),
        compression: BI_RGB,
        bits: 16,
        masks: None,
    },
];

const YV12: usize = 0;
const YUY2: usize = 1;
const UYVY: usize = 2;
const RGB24: usize = 3;
const RGB32: usize = 4;
const RGB565: usize = 5;

/// A program's filter in a graph: its IBaseFilter, which the graph
/// holds a reference on, and its name in the graph.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub iface: u32,
    pub name: String,
}

/// A connection the graph made between two of the program's filters,
/// from the output pin `out` of the filter `from` to the input pin
/// `input` of the filter `to`. The graph holds a reference on each pin
/// until it undoes the connection: a pin may be an object of its own,
/// which its filter can let go of while the graph still names it.
#[derive(Clone, Debug, Default)]
pub struct Joint {
    pub from: u32,
    pub out: u32,
    pub to: u32,
    pub input: u32,
}

/// The decoder's connection to a program's input pin, and its stream.
#[derive(Clone, Debug, Default)]
pub struct Link {
    /// The program's filter (its IBaseFilter), its input pin and the
    /// pin's IMemInputPin, which the link holds references on.
    pub filter: u32,
    pub pin: u32,
    pub input: u32,
    /// The allocator (by its object), the decoder and its output pin,
    /// which the link holds references on.
    pub allocator: u32,
    pub decoder: u32,
    /// The allocator the program's input pin gave (GetAllocator), an
    /// IMemAllocator of the program's own the link holds a reference
    /// on, which the samples come from instead of `allocator`: 0 when
    /// the decoder uses its own.
    pub given: u32,
    pub out_pin: u32,
    /// The connection's media type: AM_MEDIA_TYPE without its format
    /// block's pointer, and the block. Its place in `FORMATS`, and
    /// whether its RGB rows go from the bottom up.
    pub head: Vec<u8>,
    pub format: Vec<u8>,
    pub kind: u32,
    pub bottom_up: bool,
    /// The file.
    pub file: String,
    /// The streaming thread and the auto-reset event that wakes it, by
    /// its object; 0 until the graph first pauses.
    pub tid: u32,
    pub wake: u32,
    /// The next picture, and the segment the stream plays: where it
    /// starts and stops, in milliseconds.
    pub next: u32,
    pub from_ms: u32,
    pub to_ms: u32,
    /// Whether it streams (the graph is paused or runs), whether it sent
    /// EndOfStream, and whether the pin refused a sample, after which it
    /// sends no more until the graph stops.
    pub active: bool,
    pub ended: bool,
    pub refused: bool,
    /// Whether NewSegment is still to be sent, and the next sample is a
    /// discontinuity.
    pub segment: bool,
    pub discontinuity: bool,
    /// Counts the stream's restarts, so that a call that returns after
    /// one doesn't count for the stream that follows.
    pub generation: u32,
    /// The file, read again after a restore, and its decoder.
    pub media: Option<Arc<Media>>,
    pub pictures: Pictures,
}

/// The MPEG video decoder's filter, which is only seen through its pin:
/// its graph.
#[derive(Clone, Debug, Default)]
pub struct Decoder {
    pub graph: u32,
}

/// The decoder's output pin: its graph.
#[derive(Clone, Debug, Default)]
pub struct Pin {
    pub graph: u32,
}

/// An enumerator of the decoder's output types (IEnumMediaTypes): its
/// graph, its pin (by its object) and the place in `FORMATS` of the next
/// type it gives.
#[derive(Clone, Debug, Default)]
pub struct TypeEnum {
    pub graph: u32,
    pub pin: u32,
    pub next: u32,
}

/// The graph of the decoder or pin `this`.
fn owner_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::Decoder { d }) => Ok(d.graph),
        Some(Kind::Pin { p }) => Ok(p.graph),
        _ => Err(E_POINTER),
    }
}

fn link(cpu: &mut Cpu, id: u32) -> Option<&mut Link> {
    slot(cpu, id, false)
}

/// Whether the graph `id` has filters of the program's in it.
pub fn has_filters(cpu: &mut Cpu, id: u32) -> bool {
    graph(cpu, id).is_some_and(|g| !g.filters.is_empty() || g.link.is_some())
}

/// The filters in the graph `id` as EnumFilters gives them, the renderer
/// before the filters that lead to it. Windows' order comes from its own
/// filters, which mostly aren't here
/// (fixtures/probe-dshow-enum-filters). So this is the program's
/// filters added since RenderFile, the renderer and the decoder that
/// RenderFile put in, then the program's older filters. Windows 98 SE
/// gives a renderer that the program put in place of the graph's before
/// the filters of the file (`tests/win32/data/win98-graph-renderer.txt`).
pub(super) fn in_graph(cpu: &mut Cpu, id: u32) -> Vec<Member> {
    let mut own = Vec::new();
    if super::renderer::present(cpu, id) {
        own.extend(super::renderer::objects(cpu, id).map(|(f, _)| f));
    }
    own.extend(Some(decoder(cpu, id)).filter(|&d| d != 0));
    let own: Vec<Member> = own.iter().map(|&at| Member { own: true, at }).collect();
    let Some(g) = graph(cpu, id) else {
        return Vec::new();
    };
    let theirs = g.filters.iter().rev().map(|f| Member {
        own: false,
        at: f.iface,
    });
    let theirs: Vec<Member> = theirs.collect();
    let (newer, older) = theirs.split_at((*g.newer as usize).min(theirs.len()));
    [newer, &own[..], older].concat()
}

/// The decoder in the graph `id` that the program sees, by its object: the
/// one connected to the program's pin, or being connected to it, else the
/// one before the graph's renderer, made the first time the program looks.
/// 0 for none.
fn decoder(cpu: &mut Cpu, id: u32) -> u32 {
    if super::renderer::present(cpu, id) {
        super::renderer::make_decoder(cpu, id);
    }
    graph(cpu, id).map_or(0, |g| {
        let linked = g.link.as_ref().or(g.connecting.as_ref());
        linked.map_or(g.shown.decoder, |l| l.decoder)
    })
}

/// Whether the object `d` is a decoder in the graph `id`: the one of its
/// link, or the one before its renderer.
fn has_decoder(cpu: &mut Cpu, id: u32, d: u32) -> bool {
    graph(cpu, id)
        .is_some_and(|g| g.shown.decoder == d || g.link.as_ref().is_some_and(|l| l.decoder == d))
}

/// IFilterGraph::RemoveFilter of the decoder `d` of the graph `id`: it
/// leaves the graph with its output pin, which disconnects from the
/// program's pin or the renderer's. In a graph that isn't stopped it
/// stays, with VFW_E_NOT_STOPPED, as on Windows 98 SE
/// (fixtures/probe-dshow-enum-filters). A program that empties its graph
/// takes out the first filter that EnumFilters gives until there is none,
/// so a filter that stayed would keep it in that loop.
fn remove_decoder(cpu: &mut Cpu, id: u32, d: u32) -> Option<u32> {
    if graph(cpu, id).is_some_and(|g| g.state != STATE_STOPPED) {
        return Some(VFW_E_NOT_STOPPED);
    }
    let pin = super::renderer::remove_decoder(cpu, id, d);
    if link(cpu, id).is_none_or(|l| l.decoder != d) {
        decoder_left(cpu, d, pin);
        return Some(S_OK);
    }
    let mut list = List::new(S_OK, THEN_UNLINKED, id, d, 0);
    disconnect_calls(cpu, &mut list, id);
    list.start(cpu, 0)
}

/// The decoder `d` and its output pin `pin`, which the program may still
/// hold, have left their graph: they have none.
fn decoder_left(cpu: &mut Cpu, d: u32, pin: u32) {
    if let Some(Kind::Decoder { d }) = super::kind(cpu, d) {
        d.graph = 0;
    }
    if let Some(Kind::Pin { p }) = super::kind(cpu, pin) {
        p.graph = 0;
    }
}

/// Take a reference on each of the program's filters `them`, then return
/// `result` from the running method.
pub(super) fn add_refs(cpu: &mut Cpu, them: &[u32], result: u32) -> Option<u32> {
    if them.is_empty() {
        return Some(result);
    }
    let mut list = List::new(result, THEN_DONE, 0, 0, 0);
    for &f in them {
        list.call(cpu, f, ADD_REF, &[], 0);
    }
    list.start(cpu, 0)
}

/// Whether the graph `id`'s pictures go to a program's filter.
pub fn linked(cpu: &mut Cpu, id: u32) -> bool {
    graph(cpu, id).is_some_and(|g| g.link.is_some())
}

// The calls into the program.

/// Which of the tasks of `TASKS`' DSHOW entry runs: its first variable.
const JOB_CONNECT: u32 = 1;
const JOB_LIST: u32 = 2;
const JOB_STREAM: u32 = 3;
const JOB_SAMPLE: u32 = 4;
pub(super) const JOB_AMSTREAM: u32 = 5;
pub(super) const JOB_LAYER3: u32 = 6;
pub(super) const JOB_READ: u32 = 7;

/// The DSHOW task's steps (task.rs).
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        JOB_CONNECT => connect_step(cpu, t, value),
        JOB_LIST => list_step(cpu, t, value),
        JOB_STREAM => stream_step(cpu, t, value),
        JOB_SAMPLE => sample_step(cpu, t, value),
        JOB_AMSTREAM => super::stream::task_step(cpu, t, value),
        JOB_LAYER3 => super::layer3::step(cpu, t, value),
        JOB_READ => super::render::read_step(cpu, t, value),
        _ => Next::Done(E_FAIL),
    }
}

/// What a list of calls does when it is done (`list_step`).
const THEN_DONE: u32 = 0;
const THEN_STATE: u32 = 1;
const THEN_ADDED: u32 = 2;
const THEN_CLOSED: u32 = 3;
const THEN_UNLINKED: u32 = 4;
const THEN_JOINED: u32 = 5;

/// A call's flags in a list: the list stops when it fails, with its
/// HRESULT; the list's result is what it returns; the list's result is
/// S_FALSE when it returns that.
const STOP_ON_FAIL: u32 = 0x100;
const TAKE_RESULT: u32 = 0x200;
const KEEP_FALSE: u32 = 0x400;

/// The variables a list has before its calls: the job, where the next
/// call is, the result, what is done after, and its three arguments.
const LIST_HEAD: usize = 7;

/// A list of calls of the program's methods, made one after another.
struct List {
    vars: Vec<u32>,
}

impl List {
    fn new(result: u32, then: u32, arg: u32, arg2: u32, arg3: u32) -> List {
        List {
            vars: vec![JOB_LIST, LIST_HEAD as u32, result, then, arg, arg2, arg3],
        }
    }

    /// The method `index` of the interface `this`, with `args` after
    /// `this`. An interface that can't be read is skipped.
    fn call(&mut self, cpu: &mut Cpu, this: u32, index: u32, args: &[u32], flags: u32) {
        let Some(target) = method(cpu, this, index) else {
            return;
        };
        self.vars.push(flags | (args.len() as u32 + 1));
        self.vars.push(target);
        self.vars.push(this);
        self.vars.extend_from_slice(args);
    }

    fn release(&mut self, cpu: &mut Cpu, this: u32) {
        if this != 0 {
            self.call(cpu, this, RELEASE, &[], 0);
        }
    }

    /// Make the calls, from the running function: what it returns, or
    /// None while the calls are made.
    fn start(self, cpu: &mut Cpu, scratch: u32) -> Option<u32> {
        task::start(cpu, task::DSHOW, self.vars, scratch)
    }
}

fn list_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 {
        let at = t.var(1) as usize;
        let head = t.var(at);
        t.set(1, (at + 2 + (head & 0xFF) as usize) as u32);
        if head & TAKE_RESULT != 0 || (head & KEEP_FALSE != 0 && value == S_FALSE) {
            t.set(2, value);
        }
        if head & STOP_ON_FAIL != 0 && (value as i32) < 0 {
            t.set(2, value);
            return then(cpu, t, true);
        }
    }
    let at = t.var(1) as usize;
    if at >= t.vars.len() {
        return then(cpu, t, false);
    }
    let n = (t.var(at) & 0xFF) as usize;
    let target = t.var(at + 1);
    let end = (at + 2 + n).min(t.vars.len());
    let args = t.vars[at + 2..end].to_vec();
    Next::call(target, &args, 1)
}

/// A list of calls is done (or stopped at a call that failed).
fn then(cpu: &mut Cpu, t: &mut Task, failed: bool) -> Next {
    let (result, arg, arg2) = (t.var(2), t.var(4), t.var(5));
    match t.var(3) {
        THEN_STATE => {
            // A filter that answered S_FALSE to Pause or Run hasn't
            // completed the move, and so the graph hasn't.
            if result == S_FALSE {
                super::graph::gets_ready(cpu, arg);
            }
            moved(cpu, arg, arg2);
            t.retry(cpu);
            Next::Stop
        }
        THEN_ADDED => {
            let block = t.var(6);
            let name = crate::win32::dmusic::read_wide(cpu, block, 128);
            crate::win32::ole32::task_free(cpu, block);
            if !failed && let Some(g) = graph(cpu, arg) {
                g.filters.push(Filter { iface: arg2, name });
                *g.newer += 1;
                super::filters::out_of_sync(cpu, arg);
            }
            Next::Done(result)
        }
        THEN_CLOSED => {
            unlink(cpu, arg);
            Next::Done(super::drop_ref(cpu, arg))
        }
        THEN_UNLINKED => {
            let l = take_link(cpu, arg);
            if arg2 != 0 {
                // RemoveFilter took the decoder itself out.
                decoder_left(cpu, l.decoder, l.out_pin);
            }
            drop_link(cpu, l);
            Next::Done(result)
        }
        THEN_JOINED => {
            let block = arg2;
            let [from, to, out, input] = [0, PIN_INFO, 2 * PIN_INFO, 2 * PIN_INFO + 4]
                .map(|k| cpu.bus.guest_read_32(block + k));
            crate::win32::ole32::task_free(cpu, block);
            if failed {
                return Next::Done(result);
            }
            if let Some(g) = graph(cpu, arg) {
                g.joints.push(Joint {
                    from,
                    to,
                    out,
                    input,
                });
            }
            // QueryPinInfo's references on the filters go: the joint
            // names them without one.
            let mut rest = List::new(result, THEN_DONE, 0, 0, 0);
            rest.release(cpu, from);
            rest.release(cpu, to);
            t.set(3, THEN_DONE);
            let first = t.vars.len();
            t.vars.extend_from_slice(&rest.vars[LIST_HEAD..]);
            if first == t.vars.len() {
                return Next::Done(result);
            }
            // The list goes on at the calls added: `list_step` passes
            // each one as it returns.
            let n = (t.var(first) & 0xFF) as usize;
            let target = t.var(first + 1);
            let args = t.vars[first + 2..first + 2 + n].to_vec();
            Next::call(target, &args, 1)
        }
        _ => Next::Done(result),
    }
}

// IFilterGraph's methods for the program's filters.

/// The name the graph gives a filter: the one asked for, or one made
/// from a number when it is NULL or taken, and whether it was taken.
/// Windows 98 SE's numbers have five digits, from 1 on, and its own
/// renderer's name is taken too (fixtures/probe-dshow-enum-filters). So is
/// the decoder's here.
fn name_for(cpu: &mut Cpu, id: u32, asked: Option<String>) -> (String, bool) {
    let own = match asked.as_deref() {
        Some(super::renderer::NAME) => super::renderer::present(cpu, id),
        Some(DECODER_NAME) => decoder(cpu, id) != 0,
        _ => false,
    };
    let Some(g) = graph(cpu, id) else {
        return (String::new(), false);
    };
    let taken = |g: &super::graph::Graph, n: &str| g.filters.iter().any(|f| f.name == n);
    if let Some(name) = &asked
        && !own
        && !taken(g, name)
    {
        return (name.clone(), false);
    }
    loop {
        g.name_index = g.name_index.wrapping_add(1);
        let n = g.name_index;
        let name = match &asked {
            Some(a) => format!("{a} {n:05}"),
            None => format!("{n:05}"),
        };
        if !taken(g, &name) {
            return (name, asked.is_some());
        }
    }
}

/// IFilterGraph::AddFilter(this, filter, name): the filter joins the
/// graph (JoinFilterGraph), which holds a reference on it, and gets the
/// graph's clock if it has one. The name the filter is given is in a
/// block of the task heap while it joins, which filters copy.
pub fn add_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, filter, name] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    if filter == 0 {
        return Some(E_POINTER);
    }
    if graph(cpu, id).is_some_and(|g| g.filters.iter().any(|f| f.iface == filter)) {
        // Windows 98 SE lists it twice then, which isn't done here.
        return Some(super::E_INVALIDARG);
    }
    let asked = (name != 0).then(|| crate::win32::dmusic::read_wide(cpu, name, 127));
    let (name, renamed) = name_for(cpu, id, asked);
    let Some(me) = super::block(cpu, id, super::GRAPH_BUILDER) else {
        return Some(E_OUTOFMEMORY);
    };
    let clock = graph(cpu, id)
        .filter(|g| g.clock_given)
        .map_or(0, |g| g.clock);
    let clock = if clock != 0 {
        super::block(cpu, clock, super::CLOCK).unwrap_or(0)
    } else {
        0
    };
    let block = crate::win32::ole32::task_alloc(cpu, 256);
    if block == 0 {
        return Some(E_OUTOFMEMORY);
    }
    crate::win32::dmusic::write_wide(cpu, block, &name, 128);
    let result = if renamed { VFW_S_DUPLICATE_NAME } else { S_OK };
    let mut list = List::new(result, THEN_ADDED, id, filter, block);
    list.call(
        cpu,
        filter,
        FILTER_JOIN_FILTER_GRAPH,
        &[me, block],
        STOP_ON_FAIL,
    );
    list.call(cpu, filter, ADD_REF, &[], 0);
    if clock != 0 {
        list.call(cpu, filter, FILTER_SET_SYNC_SOURCE, &[clock], 0);
    }
    list.start(cpu, 0)
}

/// IFilterGraph::RemoveFilter(this, filter): the filter leaves the
/// graph, its connection with the decoder undone. A filter of a graph
/// that isn't stopped is stopped first (paused first when it runs), as
/// Wine's filtergraph.c does, so that its pins can disconnect. E_FAIL
/// for one that isn't in it.
pub fn remove_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let filter = args[1];
    let own = super::object_of(cpu, filter);
    if let Some(done) = super::renderer::remove(cpu, id, own) {
        return Some(done);
    }
    if let Some(d) = own
        && has_decoder(cpu, id, d)
    {
        return remove_decoder(cpu, id, d);
    }
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    let Some(k) = g.filters.iter().position(|f| f.iface == filter) else {
        return Some(E_FAIL);
    };
    // The splitter's pin can't be let go of while the graph plays through
    // it, and everything stays (fixtures/probe-dshow-render-pin).
    if g.state != STATE_STOPPED
        && let Some(j) = g.joints.iter().find(|j| j.from == filter).cloned()
        && super::render::plays_through(cpu, id, &j)
    {
        return Some(VFW_E_NOT_STOPPED);
    }
    let g = graph(cpu, id)?;
    if k + *g.newer as usize >= g.filters.len() {
        *g.newer -= 1;
    }
    g.filters.remove(k);
    let state = g.state;
    let linked = g.link.as_ref().is_some_and(|l| l.filter == filter);
    super::filters::out_of_sync(cpu, id);
    let then = if linked { THEN_UNLINKED } else { THEN_DONE };
    let mut list = List::new(S_OK, then, id, 0, 0);
    if state == STATE_RUNNING {
        list.call(cpu, filter, FILTER_PAUSE, &[], 0);
    }
    if state != STATE_STOPPED {
        list.call(cpu, filter, FILTER_STOP, &[], 0);
    }
    if linked {
        disconnect_calls(cpu, &mut list, id);
    }
    unjoin_calls(cpu, &mut list, id, Some(filter));
    list.call(cpu, filter, FILTER_JOIN_FILTER_GRAPH, &[0, 0], 0);
    list.release(cpu, filter);
    list.start(cpu, 0)
}

/// IFilterGraph::FindFilterByName(this, name, out).
pub fn find_filter_by_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, name, out] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    hr!(put32(cpu, out, 0));
    if name == 0 {
        return Some(E_POINTER);
    }
    let name = crate::win32::dmusic::read_wide(cpu, name, 128);
    if name == super::renderer::NAME {
        let at = super::renderer::find(cpu, id);
        if at != 0 {
            cpu.bus.guest_write_32(out, at);
            return Some(S_OK);
        }
    }
    let found = graph(cpu, id)
        .and_then(|g| g.filters.iter().find(|f| f.name == name))
        .map(|f| f.iface);
    let Some(filter) = found else {
        // The decoder, by the name its QueryFilterInfo gives.
        let d = if name == DECODER_NAME {
            decoder(cpu, id)
        } else {
            0
        };
        if d == 0 {
            return Some(VFW_E_NOT_FOUND);
        }
        let at = super::pointer(cpu, d);
        cpu.bus.guest_write_32(out, at);
        return Some(if at == 0 { E_OUTOFMEMORY } else { S_OK });
    };
    cpu.bus.guest_write_32(out, filter);
    let mut list = List::new(S_OK, THEN_DONE, id, 0, 0);
    list.call(cpu, filter, ADD_REF, &[], 0);
    list.start(cpu, 0)
}

/// IFilterGraph::Disconnect(this, pin): the pin disconnects, alone, as
/// on Windows, where the graph calls its IPin::Disconnect. The ends of
/// the graph's renderer (renderer.rs) disconnect themselves.
pub fn graph_disconnect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, pin] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    if pin == 0 {
        return Some(E_POINTER);
    }
    let own = super::object_of(cpu, pin);
    if let Some(result) = super::renderer::disconnect(cpu, id, own) {
        return Some(result);
    }
    // A list skips a call it can't make, which would leave S_OK.
    if method(cpu, pin, PIN_DISCONNECT).is_none() {
        return Some(E_POINTER);
    }
    let mut list = List::new(S_OK, THEN_DONE, id, 0, 0);
    list.call(cpu, pin, PIN_DISCONNECT, &[], TAKE_RESULT);
    list.start(cpu, 0)
}

/// What IGraphBuilder::Connect returns when it can't connect two pins.
pub(super) const VFW_E_CANNOT_CONNECT: u32 = 0x8004_0217;

/// IGraphBuilder::Connect(this, out, in). The upstream pin of the
/// graph's renderer, once it is free, connects to the program's input
/// pin as RenderFile connects the decoder (`connect_pin`), and the
/// graph's device opens again without a window. Other pins connect
/// directly, with the output pin's IPin::Connect, the first thing
/// Windows' graph tries; it doesn't put filters between them.
pub fn graph_connect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out, input] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    if out == 0 || input == 0 {
        return Some(E_POINTER);
    }
    let upstream = super::renderer::upstream(cpu, id);
    if upstream == 0 || super::object_of(cpu, out) != Some(upstream) {
        // A list skips a call it can't make, which would leave S_OK.
        if method(cpu, out, PIN_CONNECT).is_none() {
            return Some(E_POINTER);
        }
        return connect_direct(cpu, id, out, input);
    }
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    let (tried, state) = (g.connect_tried, g.state);
    let linked = linked(cpu, id);
    if tried {
        // The connection's calls are done: the device opens without its
        // window, as RenderFile's does after them. RenderFile's answer for
        // a film with a part that doesn't play isn't Connect's, which has
        // connected its two pins.
        let done = if linked {
            super::graph::with_calls(cpu, |cpu| {
                super::graph::render_again(cpu, id).map(|_| S_OK)
            })
        } else {
            Some(VFW_E_CANNOT_CONNECT)
        };
        if done.is_some()
            && let Some(g) = graph(cpu, id)
        {
            g.connect_tried = false;
        }
        return done;
    }
    if state != STATE_STOPPED {
        return Some(VFW_E_NOT_STOPPED);
    }
    if linked || super::renderer::upstream_connected(cpu, id, upstream) {
        return Some(VFW_E_ALREADY_CONNECTED);
    }
    connect_pin(cpu, id, upstream, input)
}

/// PIN_INFO's size: its filter, its direction and its name.
const PIN_INFO: u32 = 264;

/// IGraphBuilder::Connect of two of the program's pins, `out` and
/// `input`: the output pin's IPin::Connect, then, when it connects, the
/// graph keeps the connection as a `Joint` with a reference on each pin,
/// to undo it when either filter leaves the graph or the graph goes. The
/// pins' filters come from their QueryPinInfo, into a block of the task
/// heap that also holds the two pins (`then`, THEN_JOINED).
fn connect_direct(cpu: &mut Cpu, id: u32, out: u32, input: u32) -> Option<u32> {
    let block = crate::win32::ole32::task_alloc(cpu, 2 * PIN_INFO + 8);
    if block == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(block + 2 * PIN_INFO, out);
    cpu.bus.guest_write_32(block + 2 * PIN_INFO + 4, input);
    for at in [block, block + PIN_INFO] {
        cpu.bus.guest_write_32(at, 0);
    }
    let mut list = List::new(S_OK, THEN_JOINED, id, block, 0);
    list.call(
        cpu,
        out,
        PIN_CONNECT,
        &[input, 0],
        TAKE_RESULT | STOP_ON_FAIL,
    );
    list.call(cpu, out, PIN_QUERY_PIN_INFO, &[block], 0);
    list.call(cpu, input, PIN_QUERY_PIN_INFO, &[block + PIN_INFO], 0);
    list.call(cpu, out, ADD_REF, &[], 0);
    list.call(cpu, input, ADD_REF, &[], 0);
    list.start(cpu, 0)
}

/// The calls that undo the graph `id`'s link: its stream stops, the
/// program's pin disconnects, and the link lets go of its references on
/// the pin and on the program's allocator, if it has one. The link
/// itself goes after the calls (`unlink`): the pin lets go of the
/// decoder's pin as it disconnects.
fn disconnect_calls(cpu: &mut Cpu, list: &mut List, id: u32) {
    halt(cpu, id);
    let Some(l) = link(cpu, id) else {
        return;
    };
    let (pin, input) = (std::mem::take(&mut l.pin), std::mem::take(&mut l.input));
    let given = std::mem::take(&mut l.given);
    list.call(cpu, pin, PIN_DISCONNECT, &[], 0);
    let_go_of_given(cpu, list, given);
    list.release(cpu, input);
    list.release(cpu, pin);
}

/// The calls with which the decoder's output pin lets go of the
/// program's allocator `given` as it disconnects: Decommit, then
/// Release, as the base classes' CBaseOutputPin::Disconnect does.
fn let_go_of_given(cpu: &mut Cpu, list: &mut List, given: u32) {
    if given != 0 {
        list.call(cpu, given, ALLOCATOR_DECOMMIT, &[], 0);
        list.release(cpu, given);
    }
}

/// The calls that undo the graph `id`'s joints with the filter `filter`,
/// or all of them for None: each input pin disconnects, then its output
/// pin (Wine's RemoveFilter), and the graph lets go of both. The splitter
/// that the graph plays a stream through goes with its connection, in
/// whatever state the graph is: its pin refuses to disconnect while the
/// graph plays through it, and would keep the program's pin.
fn unjoin_calls(cpu: &mut Cpu, list: &mut List, id: u32, filter: Option<u32>) {
    let Some(g) = graph(cpu, id) else {
        return;
    };
    let touches = |j: &Joint| filter.is_none_or(|f| j.from == f || j.to == f);
    let undone: Vec<Joint> = g.joints.iter().filter(|j| touches(j)).cloned().collect();
    g.joints.retain(|j| !touches(j));
    for j in undone {
        let ours = super::render::plays_through(cpu, id, &j);
        if ours {
            // The list lets go of it once its pin is free.
            super::render::take_splitter(cpu, id);
        }
        list.call(cpu, j.input, PIN_DISCONNECT, &[], 0);
        list.call(cpu, j.out, PIN_DISCONNECT, &[], 0);
        list.release(cpu, j.input);
        list.release(cpu, j.out);
        if ours {
            list.release(cpu, j.to);
        }
    }
}

/// The graph `id`'s stream stops: the decoder's output pin decommits
/// the allocator, and the streaming thread waits.
fn halt(cpu: &mut Cpu, id: u32) {
    let Some(l) = link(cpu, id) else {
        return;
    };
    l.active = false;
    l.generation = l.generation.wrapping_add(1);
    let (a, wake) = (l.allocator, l.wake);
    sample::decommit_now(cpu, a);
    super::set_event(cpu, wake);
}

/// Take the graph `id`'s link out of it.
fn take_link(cpu: &mut Cpu, id: u32) -> Link {
    graph(cpu, id)
        .and_then(|g| g.link.take())
        .unwrap_or_default()
}

/// The link `l` is gone: its streaming thread ends (it finds no link
/// when it wakes), and the allocator, the decoder and its pin are let
/// go.
fn drop_link(cpu: &mut Cpu, l: Link) {
    sample::decommit_now(cpu, l.allocator);
    for id in [l.allocator, l.out_pin, l.decoder] {
        if id != 0 {
            super::drop_ref(cpu, id);
        }
    }
    if l.wake != 0 {
        super::set_event(cpu, l.wake);
        crate::win32::object::objects(cpu).release(l.wake);
    }
}

/// The graph `id` lets go of its link, after the calls that undo it.
fn unlink(cpu: &mut Cpu, id: u32) {
    let l = take_link(cpu, id);
    drop_link(cpu, l);
}

/// The graph's last reference goes, with filters of the program's in
/// it: they stop, the link is undone, and they leave the graph, each
/// let go of, before the graph goes (Wine's filtergraph.c). What
/// Release returns.
pub fn close(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let Some(g) = graph(cpu, id) else {
        return Some(0);
    };
    // They stop from the renderers up, as IMediaControl::Stop stops them.
    let order = downstream_first(g);
    let filters = std::mem::take(&mut g.filters);
    let running = g.state != STATE_STOPPED;
    let mut list = List::new(0, THEN_CLOSED, id, 0, 0);
    if running {
        for &f in &order {
            list.call(cpu, f, FILTER_STOP, &[], 0);
        }
    }
    if linked(cpu, id) {
        disconnect_calls(cpu, &mut list, id);
    }
    unjoin_calls(cpu, &mut list, id, None);
    for f in &filters {
        list.call(cpu, f.iface, FILTER_JOIN_FILTER_GRAPH, &[0, 0], 0);
        list.release(cpu, f.iface);
    }
    list.start(cpu, 0)
}

/// The graph `id` is gone without the calls (its process ended, or its
/// count reached 0 on the system's side): its link goes.
pub fn forget(cpu: &mut Cpu, id: u32) {
    unlink(cpu, id);
    let splitter = graph(cpu, id).map_or(0, |g| std::mem::take(&mut *g.source));
    if splitter != 0 {
        super::drop_ref(cpu, splitter);
    }
    let clock = graph(cpu, id).map_or(0, |g| std::mem::take(&mut g.clock));
    if clock != 0 {
        super::drop_ref(cpu, clock);
    }
}

// The graph's state changes.

/// Move the program's filters in the graph `id` to `state`, as the
/// graph does before it changes its own: from the renderers up, a Run
/// from Stopped going through Pause first, the clock given to every
/// filter the first time the graph leaves Stopped. Each Run counts the
/// renderers' EC_COMPLETE again (Wine's `graph_start`), since a renderer
/// at its stream's end tells it again when it runs. None while the calls
/// are made, after which the method runs again with `filters_state`
/// set; Some(()) when there is nothing to call.
pub fn change_state(cpu: &mut Cpu, id: u32, state: u32) -> Option<()> {
    let g = graph(cpu, id)?;
    if g.filters_state == Some(state) || !has_filters(cpu, id) {
        return Some(());
    }
    let g = graph(cpu, id)?;
    let from = g.state;
    let filters = downstream_first(g);
    let mut list = List::new(S_OK, THEN_STATE, id, state, 0);
    if from == STATE_STOPPED && state != STATE_STOPPED {
        give_clock(cpu, id, &mut list, &filters);
    }
    if state == STATE_RUNNING
        && let Some(g) = graph(cpu, id)
    {
        g.completes = 0;
    }
    let now = sample::now(cpu);
    // The decoder changes its state after the program's filters, its
    // output pin committing the program's allocator as it leaves Stopped
    // and decommitting it as it stops (the base classes' CBaseOutputPin
    // Active and Inactive). Its own allocator commits in `moved`.
    let given = link(cpu, id).map_or(0, |l| l.given);
    let g = graph(cpu, id)?;
    match state {
        STATE_RUNNING => {
            if from == STATE_STOPPED {
                for &f in &filters {
                    list.call(cpu, f, FILTER_PAUSE, &[], KEEP_FALSE);
                }
                if given != 0 {
                    list.call(cpu, given, ALLOCATOR_COMMIT, &[], 0);
                }
            }
            let g = graph(cpu, id)?;
            g.start = now - g.elapsed;
            let start = g.start as u64;
            let args = [start as u32, (start >> 32) as u32];
            for &f in &filters {
                list.call(cpu, f, FILTER_RUN, &args, KEEP_FALSE);
            }
        }
        STATE_PAUSED => {
            if from == STATE_RUNNING {
                g.elapsed = now - g.start;
            }
            for &f in &filters {
                list.call(cpu, f, FILTER_PAUSE, &[], KEEP_FALSE);
            }
            if from == STATE_STOPPED && given != 0 {
                list.call(cpu, given, ALLOCATOR_COMMIT, &[], 0);
            }
        }
        _ => {
            g.elapsed = 0;
            for &f in &filters {
                list.call(cpu, f, FILTER_STOP, &[], 0);
            }
            if given != 0 {
                list.call(cpu, given, ALLOCATOR_DECOMMIT, &[], 0);
            }
        }
    }
    if list.vars.len() == LIST_HEAD {
        moved(cpu, id, state);
        return Some(());
    }
    // The method runs again when the calls are done.
    if let Some(v) = list.start(cpu, 0) {
        cpu.set_eax(v);
    }
    None
}

/// The graph's filters in the order their states change: each after the
/// filters its output pins connect to, so the renderers come first (Wine's
/// `sort_filters`), and otherwise from the one added last.
fn downstream_first(g: &super::graph::Graph) -> Vec<u32> {
    let mut left: Vec<u32> = g.filters.iter().rev().map(|f| f.iface).collect();
    let mut order = Vec::with_capacity(left.len());
    while !left.is_empty() {
        // One whose downstream filters are all placed; the first left when
        // the joints make a loop.
        let k = left
            .iter()
            .position(|&f| {
                g.joints
                    .iter()
                    .all(|j| j.from != f || !left.contains(&j.to) || j.to == f)
            })
            .unwrap_or(0);
        order.push(left.remove(k));
    }
    order
}

/// The graph's clock goes to its filters (SetSyncSource) the first time
/// it leaves Stopped: the system clock, made then.
fn give_clock(cpu: &mut Cpu, id: u32, list: &mut List, filters: &[u32]) {
    let Some(g) = graph(cpu, id) else {
        return;
    };
    if g.clock_given {
        return;
    }
    g.clock_given = true;
    if g.clock == 0 {
        let clock = sample::new_clock(cpu);
        if let Some(g) = graph(cpu, id) {
            g.clock = clock;
        }
    }
    let clock = graph(cpu, id).map_or(0, |g| g.clock);
    let Some(at) = super::block(cpu, clock, super::CLOCK) else {
        return;
    };
    for &f in filters {
        list.call(cpu, f, FILTER_SET_SYNC_SOURCE, &[at], 0);
    }
}

/// The program's filters in the graph `id` moved to `state`: the
/// decoder does too, after them. Its output pin commits the allocator
/// and the stream starts where the graph's device is when it leaves
/// Stopped, and they stop when it stops.
fn moved(cpu: &mut Cpu, id: u32, state: u32) {
    let Some(g) = graph(cpu, id) else {
        return;
    };
    g.filters_state = Some(state);
    let from = g.state;
    if g.link.is_none() || (from == STATE_STOPPED) == (state == STATE_STOPPED) {
        return;
    }
    let (pos, to) = match crate::win32::winmm::mci::graph_device(cpu, id) {
        Some(i) => (
            crate::win32::winmm::mci::video::position_ms(cpu, i),
            crate::win32::winmm::mci::device(cpu, i).video.to,
        ),
        None => (0, 0),
    };
    if state == STATE_STOPPED {
        halt(cpu, id);
        return;
    }
    let (a, given) = link(cpu, id).map_or((0, 0), |l| (l.allocator, l.given));
    // The program's allocator was committed with the calls before.
    if given == 0 && sample::commit_now(cpu, a) != S_OK {
        return;
    }
    let media = stream_media(cpu, id);
    let Some(l) = link(cpu, id) else {
        return;
    };
    l.next = media.as_ref().map_or(0, |m| first_frame(m, pos));
    l.from_ms = pos;
    l.to_ms = to;
    l.active = true;
    l.ended = false;
    l.refused = false;
    l.segment = true;
    l.discontinuity = true;
    l.generation = l.generation.wrapping_add(1);
    if l.tid == 0 {
        start_thread(cpu, id);
    }
    let wake = link(cpu, id).map_or(0, |l| l.wake);
    super::set_event(cpu, wake);
}

/// The graph `id`'s play moved to `ms` (IMediaSeeking): the stream
/// goes on from there, as a new segment.
pub fn seeked(cpu: &mut Cpu, id: u32, ms: u32, to: u32) {
    let media = stream_media(cpu, id);
    let Some(l) = link(cpu, id) else {
        return;
    };
    l.next = media.as_ref().map_or(0, |m| first_frame(m, ms));
    l.from_ms = ms;
    l.to_ms = to;
    l.ended = false;
    l.refused = false;
    l.segment = true;
    l.discontinuity = true;
    l.generation = l.generation.wrapping_add(1);
    let wake = l.wake;
    super::set_event(cpu, wake);
}

/// The first picture of a segment from `ms`: the one shown there.
fn first_frame(m: &Media, ms: u32) -> u32 {
    if ms == 0 { 0 } else { m.frame_at(ms as u64) }
}

/// Start the link's streaming thread, with the event that wakes it.
fn start_thread(cpu: &mut Cpu, id: u32) {
    let Some(dll) = crate::win32::stubs::find_dll(super::QUARTZ.name) else {
        return;
    };
    let Some(index) = super::QUARTZ
        .apis
        .iter()
        .position(|a| a.name == "StreamThread")
    else {
        return;
    };
    let start = crate::win32::stubs::stub_address(dll, index);
    let wake = crate::win32::object::objects(cpu).add(
        crate::win32::object::Kind::Event {
            manual: false,
            signaled: false,
        },
        None,
    );
    let tid = crate::win32::kernel32::create_system_thread(cpu, start).unwrap_or(0);
    match link(cpu, id) {
        Some(l) if tid != 0 => {
            l.tid = tid;
            l.wake = wake;
        }
        _ => crate::win32::object::objects(cpu).release(wake),
    }
}

/// The file the link of the graph `id` streams, read again after a
/// restore.
fn stream_media(cpu: &mut Cpu, id: u32) -> Option<Arc<Media>> {
    media_of(cpu, id, false)
}

/// The file of the connection RenderFile is making in the graph `id`,
/// read again after a restore.
fn connecting_media(cpu: &mut Cpu, id: u32) -> Option<Arc<Media>> {
    media_of(cpu, id, true)
}

/// The graph `id`'s link, or the one being made while RenderFile
/// connects.
fn slot(cpu: &mut Cpu, id: u32, connecting: bool) -> Option<&mut Link> {
    let g = graph(cpu, id)?;
    if connecting {
        g.connecting.as_mut()
    } else {
        g.link.as_mut()
    }
}

/// The file of a link (`slot`), which a save state doesn't keep: read
/// again when it isn't there.
fn media_of(cpu: &mut Cpu, id: u32, connecting: bool) -> Option<Arc<Media>> {
    let l = slot(cpu, id, connecting)?;
    if let Some(m) = &l.media {
        return Some(m.clone());
    }
    let file = l.file.clone();
    let m = match streamed(cpu, id, &file) {
        Some(m) => m,
        None => Arc::new(read_media(cpu, &file, media::read_again)?),
    };
    slot(cpu, id, connecting)?.media = Some(m.clone());
    Some(m)
}

/// What the stream of a program's pin holds that the graph `id` plays
/// (render.rs), when `name` is its name.
fn streamed(cpu: &mut Cpu, id: u32, name: &str) -> Option<Arc<Media>> {
    super::render::source(cpu, id)
        .filter(|(_, _, n)| n == name)
        .map(|(_, m, _)| m)
}

/// The media file at `path`, read with `read` (`media::open_file` or
/// `read_again`).
fn read_media(
    cpu: &mut Cpu,
    path: &str,
    read: fn(&mut Cpu, &str) -> Option<Vec<u8>>,
) -> Option<Media> {
    let bytes = read(cpu, path)?;
    Media::parse(&bytes, true)
}

// The streaming thread.

/// The streaming thread's loop (a stub that jumps back to its trap):
/// what the stream has to do next, a call of the program's input pin,
/// or a wait until there is something.
pub fn stream_thread(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = crate::win32::user32::current_tid(cpu);
    // Reconnect moves the link to `connecting` while it connects again,
    // and the thread goes on with it after.
    let found = super::state(cpu)
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            Kind::Graph { g } => [g.link.as_ref(), g.connecting.as_ref()]
                .into_iter()
                .flatten()
                .find(|l| l.tid == tid)
                .map(|l| (o.id, l.wake)),
            _ => None,
        });
    let Some((id, wake)) = found else {
        // Its link is gone, or a program called the stub.
        thread::exit_current(cpu, 0);
        return None;
    };
    let Some(l) = link(cpu, id).map(|l| l.clone_shallow()) else {
        // Reconnect is making the link again.
        return wait(cpu, vec![wake]);
    };
    if !l.active || l.ended || l.refused {
        return wait(cpu, vec![l.wake]);
    }
    if l.segment {
        if let Some(l) = link(cpu, id) {
            l.segment = false;
        }
        let start = l.from_ms as u64 * 10_000;
        let stop = l.to_ms as u64 * 10_000;
        let rate = 1.0f64.to_bits();
        let args = [
            start as u32,
            (start >> 32) as u32,
            stop as u32,
            (stop >> 32) as u32,
            rate as u32,
            (rate >> 32) as u32,
        ];
        return stream_call(cpu, id, l.generation, 0, l.pin, PIN_NEW_SEGMENT, &args);
    }
    let Some(m) = stream_media(cpu, id) else {
        return end_stream(cpu, id, &l);
    };
    let last = if l.to_ms >= m.length_ms() {
        m.frames
    } else {
        (0..m.frames)
            .find(|&n| m.frame_ms(n) >= l.to_ms)
            .unwrap_or(m.frames)
    };
    if l.next >= last {
        return end_stream(cpu, id, &l);
    }
    if l.given != 0 {
        return given_sample(cpu, id, &l);
    }
    let s = match sample::take_buffer(cpu, l.allocator) {
        Ok(Some(s)) => s,
        Ok(None) => {
            let freed = sample::freed_event(cpu, l.allocator);
            return wait(cpu, vec![l.wake, freed]);
        }
        // Decommitted: the graph stopped.
        Err(_) => return wait(cpu, vec![l.wake]),
    };
    fill(cpu, id, &l, &m, s);
    let Some(at) = super::block(cpu, s, super::MEDIA_SAMPLE) else {
        super::drop_ref(cpu, s);
        return wait(cpu, vec![l.wake]);
    };
    stream_call(cpu, id, l.generation, s, l.input, INPUT_RECEIVE, &[at])
}

impl Link {
    /// The link's state without its file, its media type and its
    /// decoder, to read while the link changes.
    fn clone_shallow(&self) -> Link {
        // The fields left are numbers and flags, which copy.
        Link {
            head: Vec::new(),
            format: Vec::new(),
            file: String::new(),
            media: None,
            pictures: Pictures::default(),
            ..*self
        }
    }
}

/// The streaming thread waits for one of `objects`, then loops.
fn wait(cpu: &mut Cpu, objects: Vec<u32>) -> Option<u32> {
    let wait = Wait {
        objects: objects.into_iter().filter(|&o| o != 0).collect(),
        ..Wait::default()
    };
    if thread::wait_now(cpu, &wait).is_some() {
        return Some(0);
    }
    thread::block(cpu, wait);
    None
}

/// The stream's last picture went: EndOfStream.
fn end_stream(cpu: &mut Cpu, id: u32, l: &Link) -> Option<u32> {
    if let Some(l) = link(cpu, id) {
        l.ended = true;
    }
    stream_call(cpu, id, l.generation, 0, l.pin, PIN_END_OF_STREAM, &[])
}

/// The streaming thread calls the method `index` of `this` with `args`,
/// for the sample `s` (0 for none).
fn stream_call(
    cpu: &mut Cpu,
    id: u32,
    generation: u32,
    s: u32,
    this: u32,
    index: u32,
    args: &[u32],
) -> Option<u32> {
    let Some(target) = method(cpu, this, index) else {
        if s != 0 {
            super::drop_ref(cpu, s);
        }
        if let Some(l) = link(cpu, id) {
            l.refused = true;
        }
        return Some(0);
    };
    let mut vars = vec![JOB_STREAM, id, generation, s, target, this];
    vars.extend_from_slice(args);
    task::start(cpu, task::DSHOW, vars, 0)
}

fn stream_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 0 {
        return Next::call(t.var(4), &t.vars[5..], 1);
    }
    let (id, generation, s) = (t.var(1), t.var(2), t.var(3));
    if s == 0 {
        return Next::Done(0);
    }
    // The sample comes back to the allocator when the pin has let go of
    // it too.
    super::drop_ref(cpu, s);
    received(cpu, id, generation, value);
    Next::Done(0)
}

/// The program's Receive returned `value` for the picture of the stream
/// `generation`: the next picture goes after S_OK. S_FALSE or an error
/// says the pin wants no more (strmbase's source pins stop their
/// thread).
fn received(cpu: &mut Cpu, id: u32, generation: u32, value: u32) {
    if let Some(l) = link(cpu, id)
        && l.generation == generation
    {
        if value == S_OK {
            l.next += 1;
            l.discontinuity = false;
        } else {
            l.refused = true;
        }
    }
}

/// The link's next picture in the connection's format (None when it
/// can't be decoded), its size, and its times from the segment's start.
struct Picture {
    data: Option<Vec<u8>>,
    len: u32,
    start: i64,
    stop: i64,
}

fn picture(cpu: &mut Cpu, id: u32, l: &Link, m: &Media) -> Picture {
    let (w, h) = (m.width, m.height);
    let stride = dib_stride(w as i32, 24);
    let mut pictures =
        link(cpu, id).map_or_else(Pictures::default, |l| std::mem::take(&mut l.pictures));
    let yuv = matches!(l.kind as usize, YV12 | YUY2 | UYVY);
    let rows = pictures.rows_for(m, l.next, stride, yuv);
    if let Some(lk) = link(cpu, id) {
        lk.pictures = pictures;
    }
    let data = rows.map(|rows| convert(l.kind as usize, &rows, w, h, stride, l.bottom_up));
    let from = l.from_ms as i64;
    Picture {
        data,
        len: image_size(l.kind as usize, w, h),
        start: (m.frame_ms(l.next) as i64 - from).max(0) * 10_000,
        stop: (m.frame_ms(l.next + 1) as i64 - from).max(0) * 10_000,
    }
}

/// Write the picture `p` at `buffer`, a buffer of `size` bytes: the
/// number of bytes it takes there.
fn put_picture(cpu: &mut Cpu, p: &Picture, buffer: u32, size: u32) -> u32 {
    let len = p.len.min(size);
    if let Some(data) = &p.data {
        let n = data.len().min(len as usize);
        cpu.bus.guest_write_bytes(buffer, &data[..n]);
    }
    len
}

/// Fill the sample `s` of the decoder's own allocator with the link's
/// next picture, timed from the segment's start.
fn fill(cpu: &mut Cpu, id: u32, l: &Link, m: &Media, s: u32) {
    let p = picture(cpu, id, l, m);
    let Some(Kind::MediaSample { s: ms }) = super::kind(cpu, s) else {
        return;
    };
    let mut flags =
        sample::AM_SAMPLE_TIMEVALID | sample::AM_SAMPLE_STOPVALID | sample::AM_SAMPLE_SPLICEPOINT;
    if l.discontinuity {
        flags |= sample::AM_SAMPLE_DATADISCONTINUITY;
    }
    ms.flags = flags;
    ms.start = p.start;
    ms.stop = p.stop;
    ms.media_time = Some((l.next as i64, l.next as i64 + 1));
    let (buffer, size) = (ms.buffer, ms.size);
    let len = put_picture(cpu, &p, buffer, size);
    if let Some(Kind::MediaSample { s: ms }) = super::kind(cpu, s) {
        ms.actual = len;
    }
}

// The streaming thread with the program's allocator.

/// The scratch space of a sample's calls: the sample GetBuffer gives,
/// its buffer, and its start, stop and media times.
const P_SAMPLE: u32 = 0;
const P_POINTER: u32 = 4;
const P_START: u32 = 8;
const P_STOP: u32 = 16;
const P_MEDIA_START: u32 = 24;
const P_MEDIA_STOP: u32 = 32;
const P_SCRATCH: u32 = 40;

/// A sample's variables: the graph, the stream's generation, the
/// program's allocator, the sample, and the picture's size in it.
const P_GRAPH: usize = 1;
const P_GENERATION: usize = 2;
const P_GIVEN: usize = 3;
const P_THE_SAMPLE: usize = 4;
const P_LEN: usize = 5;

/// A sample's steps.
const P_GOT: u16 = 1;
const P_POINTED: u16 = 2;
const P_SIZED: u16 = 3;
const P_TIMED: u16 = 4;
const P_MEDIA_TIMED: u16 = 5;
const P_LENGTH: u16 = 6;
const P_SYNC: u16 = 7;
const P_DISCONTINUITY: u16 = 8;
const P_RECEIVED: u16 = 9;
const P_RELEASED: u16 = 10;

/// The streaming thread hands the next picture over in a sample of the
/// program's allocator, through the program's own methods, as the base
/// classes' output pins and Wine's MPEG video decoder do: GetBuffer,
/// which waits for a free sample, GetPointer and GetSize, the picture
/// written, SetTime, SetMediaTime, SetActualDataLength, SetSyncPoint
/// and SetDiscontinuity, then Receive and Release.
fn given_sample(cpu: &mut Cpu, id: u32, l: &Link) -> Option<u32> {
    let mut vars = vec![0u32; P_LEN + 1];
    vars[0] = JOB_SAMPLE;
    vars[P_GRAPH] = id;
    vars[P_GENERATION] = l.generation;
    vars[P_GIVEN] = l.given;
    task::start(cpu, task::DSHOW, vars, P_SCRATCH)
}

/// The stream of the graph `id` sends no more until the graph starts it
/// again, unless it went on already (`generation`).
fn refuse(cpu: &mut Cpu, id: u32, generation: u32) {
    if let Some(l) = link(cpu, id)
        && l.generation == generation
    {
        l.refused = true;
    }
}

fn sample_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (id, generation) = (t.var(P_GRAPH), t.var(P_GENERATION));
    let s = t.scratch;
    let the_sample = t.var(P_THE_SAMPLE);
    // Whether the stream is still the one the sample is for: the graph
    // may have stopped or seeked, or Reconnect made the link again, while
    // the program ran. A sample for none goes back unsent.
    let current = link(cpu, id).is_some_and(|l| l.generation == generation);
    match t.step {
        0 => {
            let given = t.var(P_GIVEN);
            call_method(
                cpu,
                given,
                ALLOCATOR_GET_BUFFER,
                &[s + P_SAMPLE, 0, 0, 0],
                P_GOT,
            )
        }
        P_GOT => {
            let got = cpu.bus.guest_read_32(s + P_SAMPLE);
            if failed(value) || got == 0 {
                // Decommitted, or the allocator fails: the base classes'
                // output pins stop streaming on GetBuffer's error.
                refuse(cpu, id, generation);
                return Next::Done(0);
            }
            t.set(P_THE_SAMPLE, got);
            if !current {
                return call_method(cpu, got, RELEASE, &[], P_RELEASED);
            }
            call_method(cpu, got, SAMPLE_GET_POINTER, &[s + P_POINTER], P_POINTED)
        }
        P_POINTED => {
            if failed(value) || cpu.bus.guest_read_32(s + P_POINTER) == 0 {
                refuse(cpu, id, generation);
                return call_method(cpu, the_sample, RELEASE, &[], P_RELEASED);
            }
            call_method(cpu, the_sample, SAMPLE_GET_SIZE, &[], P_SIZED)
        }
        P_SIZED => {
            let size = value;
            let media = stream_media(cpu, id);
            let l = link(cpu, id).map(|l| l.clone_shallow());
            let (Some(m), Some(l), true) = (media, l, current) else {
                return call_method(cpu, the_sample, RELEASE, &[], P_RELEASED);
            };
            let p = picture(cpu, id, &l, &m);
            let buffer = cpu.bus.guest_read_32(s + P_POINTER);
            let fits = cpu.bus.guest_probe(buffer, p.len.min(size) as usize, true);
            let len = if fits {
                put_picture(cpu, &p, buffer, size)
            } else {
                0
            };
            t.set(P_LEN, len);
            let times = [
                (P_START, p.start),
                (P_STOP, p.stop),
                (P_MEDIA_START, l.next as i64),
                (P_MEDIA_STOP, l.next as i64 + 1),
            ];
            for (at, v) in times {
                cpu.bus.guest_write_32(s + at, v as u32);
                cpu.bus.guest_write_32(s + at + 4, (v >> 32) as u32);
            }
            let args = [s + P_START, s + P_STOP];
            call_method(cpu, the_sample, SAMPLE_SET_TIME, &args, P_TIMED)
        }
        P_TIMED => {
            let args = [s + P_MEDIA_START, s + P_MEDIA_STOP];
            call_method(cpu, the_sample, SAMPLE_SET_MEDIA_TIME, &args, P_MEDIA_TIMED)
        }
        P_MEDIA_TIMED => {
            let len = t.var(P_LEN);
            call_method(
                cpu,
                the_sample,
                SAMPLE_SET_ACTUAL_DATA_LENGTH,
                &[len],
                P_LENGTH,
            )
        }
        P_LENGTH => call_method(cpu, the_sample, SAMPLE_SET_SYNC_POINT, &[1], P_SYNC),
        P_SYNC => {
            let discontinuity = link(cpu, id).is_some_and(|l| l.discontinuity);
            call_method(
                cpu,
                the_sample,
                SAMPLE_SET_DISCONTINUITY,
                &[discontinuity as u32],
                P_DISCONTINUITY,
            )
        }
        P_DISCONTINUITY => {
            let input = link(cpu, id).map_or(0, |l| l.input);
            if !current || input == 0 || method(cpu, input, INPUT_RECEIVE).is_none() {
                refuse(cpu, id, generation);
                return call_method(cpu, the_sample, RELEASE, &[], P_RELEASED);
            }
            call_method(cpu, input, INPUT_RECEIVE, &[the_sample], P_RECEIVED)
        }
        P_RECEIVED => {
            received(cpu, id, generation, value);
            call_method(cpu, the_sample, RELEASE, &[], P_RELEASED)
        }
        _ => Next::Done(0),
    }
}

// The pictures' formats.

/// The bytes of a `w` by `h` picture of the format `k`.
fn image_size(k: usize, w: u32, h: u32) -> u32 {
    match k {
        YV12 => w * h + 2 * (w.div_ceil(2) * h.div_ceil(2)),
        YUY2 | UYVY => w.div_ceil(2) * 4 * h,
        _ => dib_stride(w as i32, FORMATS[k].bits as u32) as u32 * h,
    }
}

/// BT.601's Y, U and V of a pixel.
fn yuv(b: u8, g: u8, r: u8) -> (u8, u8, u8) {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
    let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
    let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
    (
        y.clamp(0, 255) as u8,
        u.clamp(0, 255) as u8,
        v.clamp(0, 255) as u8,
    )
}

/// A picture of 24-bit rows from the top (`stride` bytes each) in the
/// format `k`: RGB from the bottom up when `bottom_up` says so, YUV from
/// the top.
fn convert(k: usize, rows: &[u8], w: u32, h: u32, stride: usize, bottom_up: bool) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let px = |x: usize, y: usize| -> (u8, u8, u8) {
        let at = y * stride + x.min(w.saturating_sub(1)) * 3;
        match rows.get(at..at + 3) {
            Some(p) => (p[0], p[1], p[2]),
            None => (0, 0, 0),
        }
    };
    let mut out = vec![0u8; image_size(k, w as u32, h as u32) as usize];
    match k {
        YV12 => {
            let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
            for y in 0..h {
                for x in 0..w {
                    let (b, g, r) = px(x, y);
                    out[y * w + x] = yuv(b, g, r).0;
                }
            }
            let (v_at, u_at) = (w * h, w * h + cw * ch);
            for y in 0..ch {
                for x in 0..cw {
                    let (b, g, r) = px(2 * x, (2 * y).min(h - 1));
                    let (_, u, v) = yuv(b, g, r);
                    out[v_at + y * cw + x] = v;
                    out[u_at + y * cw + x] = u;
                }
            }
        }
        YUY2 | UYVY => {
            let line = w.div_ceil(2) * 4;
            for y in 0..h {
                for x in (0..w).step_by(2) {
                    let (b0, g0, r0) = px(x, y);
                    let (b1, g1, r1) = px(x + 1, y);
                    let (y0, u, v) = yuv(b0, g0, r0);
                    let y1 = yuv(b1, g1, r1).0;
                    let at = y * line + x * 2;
                    let quad = if k == YUY2 {
                        [y0, u, y1, v]
                    } else {
                        [u, y0, v, y1]
                    };
                    out[at..at + 4].copy_from_slice(&quad);
                }
            }
        }
        _ => {
            let bits = FORMATS[k].bits as u32;
            let line = dib_stride(w as i32, bits);
            for y in 0..h {
                let row = if bottom_up { h - 1 - y } else { y };
                for x in 0..w {
                    let (b, g, r) = px(x, y);
                    let at = row * line;
                    match k {
                        RGB24 => out[at + 3 * x..at + 3 * x + 3].copy_from_slice(&[b, g, r]),
                        RGB32 => out[at + 4 * x..at + 4 * x + 4].copy_from_slice(&[b, g, r, 0]),
                        _ => {
                            let p = if k == RGB565 {
                                (r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3
                            } else {
                                (r as u16 >> 3) << 10 | (g as u16 >> 3) << 5 | b as u16 >> 3
                            };
                            out[at + 2 * x..at + 2 * x + 2].copy_from_slice(&p.to_le_bytes());
                        }
                    }
                }
            }
        }
    }
    out
}

/// The decoder's media type of the format `k` for `m`: AM_MEDIA_TYPE
/// with no format pointer, and its VIDEOINFOHEADER (with RGB565's
/// masks after it).
fn own_type(m: &Media, k: usize) -> (Vec<u8>, Vec<u8>) {
    let f = &FORMATS[k];
    let (w, h) = (m.width, m.height);
    let size = image_size(k, w, h);
    let mut format = vec![0u8; VIDEO_INFO + if f.masks.is_some() { 12 } else { 0 }];
    let put = |b: &mut [u8], at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    // rcSource and rcTarget: the whole picture.
    for base in [0, 16] {
        put(&mut format, base + 8, w);
        put(&mut format, base + 12, h);
    }
    let (num, den) = m.rate;
    let per_frame = den as u64 * 10_000_000 / num.max(1) as u64;
    format[40..48].copy_from_slice(&per_frame.to_le_bytes());
    put(&mut format, 48, 40);
    put(&mut format, 52, w);
    put(&mut format, 56, h);
    format[60..62].copy_from_slice(&1u16.to_le_bytes());
    format[62..64].copy_from_slice(&f.bits.to_le_bytes());
    put(&mut format, 64, f.compression);
    put(&mut format, 68, size);
    put(&mut format, 72, 2000);
    put(&mut format, 76, 2000);
    if let Some(masks) = f.masks {
        for (j, mask) in masks.into_iter().enumerate() {
            put(&mut format, VIDEO_INFO + 4 * j, mask);
        }
    }
    let mut head = vec![0u8; MEDIA_TYPE];
    head[0..16].copy_from_slice(&MEDIATYPE_VIDEO.0);
    head[16..32].copy_from_slice(&f.subtype.0);
    put(&mut head, 32, 1);
    put(&mut head, 40, size);
    head[44..60].copy_from_slice(&FORMAT_VIDEO_INFO.0);
    put(&mut head, 64, format.len() as u32);
    (head, format)
}

/// An AM_MEDIA_TYPE the program passed: its 72 bytes with the format
/// pointer, and its format block.
pub struct MediaType {
    pub head: Vec<u8>,
    pub format: Vec<u8>,
}

fn word(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()))
}

/// The AM_MEDIA_TYPE at `at`, if it and its format block can be read.
pub fn read_media_type(cpu: &mut Cpu, at: u32) -> Option<MediaType> {
    if at == 0 || !cpu.bus.guest_probe(at, MEDIA_TYPE, false) {
        return None;
    }
    let mut head = vec![0u8; MEDIA_TYPE];
    cpu.bus.guest_read_bytes(at, &mut head);
    let (n, p) = (word(&head, 64) as usize, word(&head, 68));
    if n > MAX_FORMAT || (n > 0 && (p == 0 || !cpu.bus.guest_probe(p, n, false))) {
        return None;
    }
    let mut format = vec![0u8; n];
    if n > 0 {
        cpu.bus.guest_read_bytes(p, &mut format);
    }
    Some(MediaType { head, format })
}

/// Write the media type `mt` at `at`, its format block in a new block
/// of the task heap (CoTaskMemAlloc), as CopyMediaType does: false when
/// the heap is full.
pub(super) fn write_media_type(cpu: &mut Cpu, at: u32, head: &[u8], format: &[u8]) -> bool {
    let mut head = head.to_vec();
    let block = if format.is_empty() {
        0
    } else {
        let b = crate::win32::ole32::task_alloc(cpu, format.len() as u32);
        if b == 0 {
            return false;
        }
        cpu.bus.guest_write_bytes(b, format);
        b
    };
    head[64..68].copy_from_slice(&(format.len() as u32).to_le_bytes());
    head[68..72].copy_from_slice(&block.to_le_bytes());
    // The type's IUnknown isn't passed on.
    head[60..64].fill(0);
    cpu.bus.guest_write_bytes(at, &head);
    true
}

/// A new AM_MEDIA_TYPE of the task heap with a copy of `mt`
/// (CreateMediaType): 0 when the heap is full.
pub fn new_media_type(cpu: &mut Cpu, mt: &MediaType) -> u32 {
    let at = crate::win32::ole32::task_alloc(cpu, MEDIA_TYPE as u32);
    if at == 0 {
        return 0;
    }
    if !write_media_type(cpu, at, &mt.head, &mt.format) {
        crate::win32::ole32::task_free(cpu, at);
        return 0;
    }
    at
}

/// The place in `FORMATS` of a type the decoder can give for `m`, and
/// whether its rows go from the bottom up: a video type of
/// FORMAT_VideoInfo of one of its subtypes, the picture's size and the
/// subtype's depth.
fn accepts(m: &Media, mt: &MediaType) -> Option<(usize, bool)> {
    let (head, f) = (&mt.head, &mt.format);
    if head[0..16] != MEDIATYPE_VIDEO.0 || head[44..60] != FORMAT_VIDEO_INFO.0 {
        return None;
    }
    if f.len() < VIDEO_INFO {
        return None;
    }
    let k = FORMATS.iter().position(|x| head[16..32] == x.subtype.0)?;
    let width = word(f, 52);
    let height = word(f, 56) as i32;
    let bits = u16::from_le_bytes([f[62], f[63]]);
    let compression = word(f, 64);
    let fmt = &FORMATS[k];
    if width != m.width || height.unsigned_abs() != m.height || bits != fmt.bits {
        return None;
    }
    if compression != fmt.compression && !(k == RGB565 && compression == BI_RGB) {
        return None;
    }
    let rgb = k >= RGB24;
    Some((k, rgb && height > 0))
}

// The connection (RenderFile).

/// The scratch space of the connection's calls: the pointer a call
/// gives back, a count, a pin's direction, IID_IMemInputPin, the
/// allocator's properties asked for and those it has, and the media
/// type tried, with its format block.
const C_OUT: u32 = 0;
pub(super) const C_FETCHED: u32 = 4;
const C_DIR: u32 = 8;
const C_IID: u32 = 12;
const C_PROPS: u32 = 28;
const C_ACTUAL: u32 = 44;
pub(super) const C_TYPE: u32 = 60;
const C_FORMAT: u32 = C_TYPE + MEDIA_TYPE as u32;
const C_SCRATCH: u32 = C_FORMAT + MAX_FORMAT as u32;

/// The connection's variables. A state saved while the program runs one of
/// the connection's calls has them (task.rs), so their places stay.
pub(super) const V_GRAPH: usize = 1;
const V_FILTER: usize = 2;
pub(super) const V_ENUM: usize = 3;
const V_PIN: usize = 4;
pub(super) const V_TYPES: usize = 5;
pub(super) const V_OWN: usize = 6;
const V_INPUT: usize = 7;
const V_ALLOC: usize = 8;
const V_PEER: usize = 9;
const V_THEN: usize = 10;
const V_RELEASE: usize = 11;
const V_FILE: usize = 12;
const V_KIND: usize = 13;
const V_BOTTOM_UP: usize = 14;
/// Rendering a filter's outputs: the filter and its pins' enumerator,
/// its output pin, the place in the graph's filters of the filter tried
/// for it, that filter's enumerator and its input pin. The filters whose
/// outputs are still to render follow, from `V_QUEUE`.
pub(super) const V_SOURCE: usize = 15;
const V_SOURCE_ENUM: usize = 16;
pub(super) const V_OUT: usize = 17;
const V_TARGET: usize = 18;
const V_TARGET_ENUM: usize = 19;
const V_IN: usize = 20;
/// 1 when Reconnect makes the connection again (`reconnect`), and for
/// IGraphBuilder::Render, by its other name, how far it got (render.rs
/// `UNCONNECTED` and the two after it).
const V_AGAIN: usize = 21;
pub(super) const V_RENDER: usize = V_AGAIN;
/// The filter tried for the output pin (`V_TARGET`), by its interface.
const V_TARGET_FILTER: usize = 22;
/// The allocator the input pin gave (GetAllocator), a memory allocator
/// of the graph's or one of the program's own, while the connection
/// tries it; for Reconnect, the program's allocator the link had, until
/// it is let go of.
const V_GIVEN: usize = 23;
/// For IGraphBuilder::Connect, the program's input pin to connect to,
/// the only one tried, whose filter's outputs aren't rendered after,
/// and the graph's upstream pin (renderer.rs), the decoder's output pin
/// the program holds; 0 for RenderFile.
pub(super) const V_ONLY: usize = 24;
const V_UPSTREAM: usize = 25;
const V_QUEUE: usize = 26;

/// The connection's steps.
pub(super) const S_START: u16 = 0;
const S_FILTER: u16 = 1;
const S_PINS: u16 = 2;
const S_NEXT_PIN: u16 = 3;
const S_PIN: u16 = 4;
const S_NEXT_FILTER: u16 = 5;
const S_DIRECTION: u16 = 6;
const S_CONNECTED: u16 = 7;
const S_SKIP_PIN: u16 = 8;
const S_TYPES: u16 = 9;
const S_NEXT_TYPE: u16 = 10;
const S_TYPE: u16 = 11;
const S_OWN_START: u16 = 12;
const S_OWN: u16 = 13;
const S_ATTEMPT: u16 = 14;
const S_RECEIVED: u16 = 15;
const S_NEXT_CANDIDATE: u16 = 16;
const S_INPUT: u16 = 17;
const S_ALLOCATOR: u16 = 18;
const S_REQUIRED: u16 = 19;
const S_DECIDE: u16 = 20;
const S_NOTIFIED: u16 = 21;
const S_FAILED: u16 = 22;
const S_DISCONNECT: u16 = 23;
const S_DONE: u16 = 24;
const S_RELEASE: u16 = 25;
const S_FINISH: u16 = 26;
const S_DOWN: u16 = 27;
const S_DOWN_PINS: u16 = 28;
const S_DOWN_NEXT: u16 = 29;
const S_DOWN_PIN: u16 = 30;
const S_DOWN_DIRECTION: u16 = 31;
const S_DOWN_CONNECTED: u16 = 32;
const S_DOWN_SKIP: u16 = 33;
pub(super) const S_TARGET: u16 = 34;
const S_TARGET_PINS: u16 = 35;
const S_TARGET_NEXT: u16 = 36;
const S_TARGET_PIN: u16 = 37;
const S_TARGET_DIRECTION: u16 = 38;
const S_TARGET_CONNECTED: u16 = 39;
const S_TARGET_SKIP: u16 = 40;
const S_JOINED: u16 = 41;
const S_TARGET_DONE: u16 = 42;
const S_DOWN_DONE: u16 = 43;
const S_AGAIN_DISCONNECTED: u16 = 44;
const S_AGAIN: u16 = 45;
const S_GIVEN_SIZED: u16 = 46;
const S_GIVEN_FAILED: u16 = 47;
const S_AGAIN_UNGIVEN: u16 = 48;
const S_AGAIN_DECOMMITTED: u16 = 49;
/// Render's own steps (render.rs), from this one on.
pub(super) const S_RENDER: u16 = 64;

/// Connect the decoder of the file named by the wide string at `file`
/// to an input pin of the program's filters in the graph `id`, before
/// RenderFile opens its device: None while the calls are made, after
/// which RenderFile runs again with `connect_tried` set.
pub fn connect(cpu: &mut Cpu, id: u32, file: u32) -> Option<u32> {
    let mut vars = vec![0u32; V_QUEUE];
    vars[0] = JOB_CONNECT;
    vars[V_GRAPH] = id;
    vars[V_FILE] = file;
    task::start(cpu, task::DSHOW, vars, C_SCRATCH)
}

/// Connect the decoder of the graph `id`'s file, through its output pin
/// `upstream` (an object), to the program's input pin `pin` alone, as
/// connect does: None while the calls are made, after which
/// IGraphBuilder::Connect runs again with `connect_tried` set.
fn connect_pin(cpu: &mut Cpu, id: u32, upstream: u32, pin: u32) -> Option<u32> {
    let mut vars = vec![0u32; V_QUEUE];
    vars[0] = JOB_CONNECT;
    vars[V_GRAPH] = id;
    vars[V_ONLY] = pin;
    vars[V_UPSTREAM] = upstream;
    task::start(cpu, task::DSHOW, vars, C_SCRATCH)
}

/// Render the program's output pin `pin` in the graph `id` (render.rs).
/// What IGraphBuilder::Render returns, or None while the calls are made.
pub(super) fn render_pin(cpu: &mut Cpu, id: u32, pin: u32) -> Option<u32> {
    let mut vars = vec![0u32; V_QUEUE];
    vars[0] = JOB_CONNECT;
    vars[V_GRAPH] = id;
    vars[V_OUT] = pin;
    task::start_at(cpu, task::DSHOW, S_RENDER, vars, C_SCRATCH)
}

/// The graph `id` couldn't play the stream it connected: the connection
/// is undone. What Render returns is `result`.
pub(super) fn undo_source(cpu: &mut Cpu, id: u32, result: u32) -> Option<u32> {
    let splitter = graph(cpu, id).map_or(0, |g| *g.source);
    let Some(at) = super::block(cpu, splitter, super::render::SPLITTER) else {
        return Some(result);
    };
    let mut list = List::new(result, THEN_DONE, id, 0, 0);
    unjoin_calls(cpu, &mut list, id, Some(at));
    list.start(cpu, 0)
}

/// The program's filter `k` of the graph `id`, counted from the one
/// added last: the order Windows' graph keeps its filters in, which
/// EnumFilters gives and Render tries them in (Wine's AddFilter puts a
/// filter at the head of its list, and its tests, run on Windows, find
/// a pin rendered to the filter added last).
fn newest(cpu: &mut Cpu, id: u32, k: usize) -> Option<u32> {
    let g = graph(cpu, id)?;
    g.filters.iter().rev().nth(k).map(|f| f.iface)
}

/// Go on at `step` at once.
fn goto(step: u16) -> Next {
    Next::call(0, &[], step)
}

/// Release `this`, then go on at `then`.
fn release_then(t: &mut Task, this: u32, then: u16) -> Next {
    if this == 0 {
        return goto(then);
    }
    t.set(V_RELEASE, this);
    t.set(V_THEN, then as u32);
    goto(S_RELEASE)
}

/// Call the method `index` of `this` with `args` after it.
pub(super) fn call_method(cpu: &mut Cpu, this: u32, index: u32, args: &[u32], then: u16) -> Next {
    let Some(target) = method(cpu, this, index) else {
        // Not an interface: the call fails.
        return Next::call(0, &[], then);
    };
    let mut all = vec![this];
    all.extend_from_slice(args);
    Next::call(target, &all, then)
}

fn out(cpu: &mut Cpu, t: &Task) -> u32 {
    cpu.bus.guest_read_32(t.scratch + C_OUT)
}

fn clear_out(cpu: &mut Cpu, t: &Task) {
    cpu.bus.guest_write_32(t.scratch + C_OUT, 0);
}

fn failed(value: u32) -> bool {
    (value as i32) < 0
}

fn connect_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let id = t.var(V_GRAPH);
    let s = t.scratch;
    // A call that couldn't be made (not an interface) went on with 0,
    // which reads as S_OK: the steps that check results treat a missing
    // method by what it leaves in the scratch space.
    match t.step {
        S_START if t.var(V_AGAIN) != 0 => {
            // Reconnect: the program's pin disconnects, the link's
            // reference on its IMemInputPin goes, and the pin is tried
            // again.
            super::IID_IMEM_INPUT_PIN.write(cpu, s + C_IID);
            let pin = t.var(V_PIN);
            call_method(cpu, pin, PIN_DISCONNECT, &[], S_AGAIN_DISCONNECTED)
        }
        S_START => {
            let file = t.var(V_FILE);
            let path = match file {
                0 => graph(cpu, id).map_or_else(String::new, |g| g.file.clone()),
                file => crate::win32::dmusic::read_wide(cpu, file, 260),
            };
            let media = match streamed(cpu, id, &path) {
                Some(m) => Some(m),
                None => read_media(cpu, &path, media::open_file).map(Arc::new),
            };
            let Some(m) = media.filter(|m| m.frames > 0) else {
                return goto(S_FINISH);
            };
            // Connect's output pin is the one the program holds, of the
            // decoder the program can find through it.
            let upstream = t.var(V_UPSTREAM);
            let (decoder, out_pin) = match super::renderer::upstream_decoder(cpu, id, upstream) {
                Some(decoder) => {
                    super::hold(cpu, decoder);
                    super::hold(cpu, upstream);
                    (decoder, upstream)
                }
                None => {
                    let decoder = super::add(
                        cpu,
                        Kind::Decoder {
                            d: Decoder { graph: id },
                        },
                    );
                    let pin = Kind::Pin {
                        p: Pin { graph: id },
                    };
                    (decoder, super::add(cpu, pin))
                }
            };
            let Some(g) = graph(cpu, id) else {
                return goto(S_FINISH);
            };
            g.connecting = Some(Link {
                decoder,
                out_pin,
                file: path,
                media: Some(m),
                ..Link::default()
            });
            super::IID_IMEM_INPUT_PIN.write(cpu, s + C_IID);
            goto(S_FILTER)
        }
        S_FILTER => {
            let k = t.var(V_FILTER) as usize;
            let Some(f) = newest(cpu, id, k) else {
                return goto(S_FINISH);
            };
            // The filter the link goes to if one of its pins takes the
            // pictures, kept as it is chosen: the program's calls may add
            // filters, which moves the places `newest` counts.
            if let Some(l) = graph(cpu, id).and_then(|g| g.connecting.as_mut()) {
                l.filter = f;
            }
            clear_out(cpu, t);
            call_method(cpu, f, FILTER_ENUM_PINS, &[s + C_OUT], S_PINS)
        }
        S_PINS => {
            let e = out(cpu, t);
            if failed(value) || e == 0 {
                return goto(S_NEXT_FILTER);
            }
            t.set(V_ENUM, e);
            goto(S_NEXT_PIN)
        }
        S_NEXT_PIN => {
            clear_out(cpu, t);
            let e = t.var(V_ENUM);
            call_method(cpu, e, ENUM_NEXT, &[1, s + C_OUT, s + C_FETCHED], S_PIN)
        }
        S_PIN => {
            let pin = out(cpu, t);
            if value != S_OK || pin == 0 {
                let e = t.var(V_ENUM);
                return release_then(t, e, S_NEXT_FILTER);
            }
            t.set(V_PIN, pin);
            let only = t.var(V_ONLY);
            if only != 0 && pin != only {
                return goto(S_SKIP_PIN);
            }
            cpu.bus.guest_write_32(s + C_DIR, 0xFFFF_FFFF);
            call_method(cpu, pin, PIN_QUERY_DIRECTION, &[s + C_DIR], S_DIRECTION)
        }
        S_NEXT_FILTER => {
            t.set(V_ENUM, 0);
            t.set(V_FILTER, t.var(V_FILTER) + 1);
            goto(S_FILTER)
        }
        S_DIRECTION => {
            let dir = cpu.bus.guest_read_32(s + C_DIR);
            if failed(value) || dir != PINDIR_INPUT {
                return goto(S_SKIP_PIN);
            }
            clear_out(cpu, t);
            let pin = t.var(V_PIN);
            call_method(cpu, pin, PIN_CONNECTED_TO, &[s + C_OUT], S_CONNECTED)
        }
        S_CONNECTED => {
            let other = out(cpu, t);
            if other != 0 {
                // Connected already.
                return release_then(t, other, S_SKIP_PIN);
            }
            clear_out(cpu, t);
            let pin = t.var(V_PIN);
            call_method(cpu, pin, PIN_ENUM_MEDIA_TYPES, &[s + C_OUT], S_TYPES)
        }
        S_SKIP_PIN => {
            let pin = t.var(V_PIN);
            t.set(V_PIN, 0);
            // Reconnect tries its pin alone.
            let then = if t.var(V_AGAIN) != 0 {
                S_FINISH
            } else {
                S_NEXT_PIN
            };
            release_then(t, pin, then)
        }
        S_TYPES => {
            let e = out(cpu, t);
            if failed(value) || e == 0 {
                return goto(S_OWN_START);
            }
            t.set(V_TYPES, e);
            goto(S_NEXT_TYPE)
        }
        S_NEXT_TYPE => {
            clear_out(cpu, t);
            let e = t.var(V_TYPES);
            call_method(cpu, e, ENUM_NEXT, &[1, s + C_OUT, s + C_FETCHED], S_TYPE)
        }
        S_TYPE => {
            let at = out(cpu, t);
            if value != S_OK || at == 0 {
                let e = t.var(V_TYPES);
                t.set(V_TYPES, 0);
                return release_then(t, e, S_OWN_START);
            }
            // The type is the caller's to free (DeleteMediaType), its
            // format block too when it can't be read.
            let mt = read_media_type(cpu, at);
            sample::free_media_type(cpu, at);
            let media = connecting_media(cpu, id);
            let found = mt
                .as_ref()
                .zip(media)
                .and_then(|(mt, m)| accepts(&m, mt).map(|k| (mt, k)));
            let Some((mt, (k, bottom_up))) = found else {
                return goto(S_NEXT_TYPE);
            };
            put_type(cpu, s, &mt.head, &mt.format);
            t.set(V_PEER, 1);
            t.set(V_KIND, k as u32);
            t.set(V_BOTTOM_UP, bottom_up as u32);
            goto(S_ATTEMPT)
        }
        S_OWN_START => {
            t.set(V_OWN, 0);
            goto(S_OWN)
        }
        S_OWN => {
            let k = t.var(V_OWN) as usize;
            let media = connecting_media(cpu, id);
            let (Some(m), true) = (media, k < FORMATS.len()) else {
                return goto(S_SKIP_PIN);
            };
            let (head, format) = own_type(&m, k);
            put_type(cpu, s, &head, &format);
            t.set(V_PEER, 0);
            t.set(V_KIND, k as u32);
            t.set(V_BOTTOM_UP, (k >= RGB24) as u32);
            goto(S_ATTEMPT)
        }
        S_ATTEMPT => {
            let out_pin = graph(cpu, id)
                .and_then(|g| g.connecting.as_ref())
                .map_or(0, |l| l.out_pin);
            let Some(me) = super::block(cpu, out_pin, super::PIN) else {
                return goto(S_SKIP_PIN);
            };
            let pin = t.var(V_PIN);
            // A missing method fails the attempt (`call_method` goes on
            // with 0, which E_FAIL stands for here).
            if method(cpu, pin, PIN_RECEIVE_CONNECTION).is_none() {
                return goto(S_NEXT_CANDIDATE);
            }
            call_method(
                cpu,
                pin,
                PIN_RECEIVE_CONNECTION,
                &[me, s + C_TYPE],
                S_RECEIVED,
            )
        }
        S_RECEIVED => {
            if failed(value) {
                return goto(S_NEXT_CANDIDATE);
            }
            clear_out(cpu, t);
            let pin = t.var(V_PIN);
            call_method(cpu, pin, QUERY_INTERFACE, &[s + C_IID, s + C_OUT], S_INPUT)
        }
        S_NEXT_CANDIDATE => {
            if t.var(V_PEER) != 0 {
                goto(S_NEXT_TYPE)
            } else {
                t.set(V_OWN, t.var(V_OWN) + 1);
                goto(S_OWN)
            }
        }
        S_INPUT => {
            let input = out(cpu, t);
            if failed(value) || input == 0 {
                return goto(S_DISCONNECT);
            }
            t.set(V_INPUT, input);
            // The base classes' DecideAllocator: the pin's requirements
            // first, then its allocator.
            cpu.bus.guest_fill(s + C_PROPS, 16, 0);
            if method(cpu, input, INPUT_GET_ALLOCATOR_REQUIREMENTS).is_none() {
                return goto(S_REQUIRED);
            }
            call_method(
                cpu,
                input,
                INPUT_GET_ALLOCATOR_REQUIREMENTS,
                &[s + C_PROPS],
                S_REQUIRED,
            )
        }
        S_REQUIRED => {
            if failed(value) {
                cpu.bus.guest_fill(s + C_PROPS, 16, 0);
            }
            clear_out(cpu, t);
            let input = t.var(V_INPUT);
            call_method(cpu, input, INPUT_GET_ALLOCATOR, &[s + C_OUT], S_ALLOCATOR)
        }
        S_ALLOCATOR => {
            let given = out(cpu, t);
            if failed(value) || given == 0 {
                return goto(S_GIVEN_FAILED);
            }
            // The pin's allocator is tried first, and the reference
            // GetAllocator gave is the connection's.
            t.set(V_GIVEN, given);
            goto(S_DECIDE)
        }
        S_DECIDE => {
            // The requirements, zero when the pin gave none (S_REQUIRED).
            let req = sample::read_props(cpu, s + C_PROPS);
            let k = t.var(V_KIND) as usize;
            let size = connecting_media(cpu, id).map_or(0, |m| image_size(k, m.width, m.height));
            // DecideBufferSize: a buffer at least, a picture's size at
            // least, an alignment of 1 at least (quartz_transform.c).
            let props = [req[0].max(1), req[1].max(size), req[2].max(1), req[3]];
            let given = t.var(V_GIVEN);
            // The memory allocator the pin gave, one the program made
            // (CLSID_MemoryAllocator), or the decoder's own without one.
            let ours = if given != 0 {
                sample::allocator_of(cpu, given)
            } else {
                Some(t.var(V_ALLOC))
            };
            let Some(a) = ours else {
                // One of the program's own, which the samples come from
                // if it takes the properties and the pin takes it back.
                for (j, v) in props.into_iter().enumerate() {
                    cpu.bus.guest_write_32(s + C_PROPS + 4 * j as u32, v);
                }
                cpu.bus.guest_fill(s + C_ACTUAL, 16, 0);
                if method(cpu, given, ALLOCATOR_SET_PROPERTIES).is_none() {
                    return goto(S_GIVEN_FAILED);
                }
                let args = [s + C_PROPS, s + C_ACTUAL];
                return call_method(cpu, given, ALLOCATOR_SET_PROPERTIES, &args, S_GIVEN_SIZED);
            };
            // The pin's allocator refused: the decoder's own is tried
            // next (S_GIVEN_FAILED), as for one of the program's.
            let refused = if given != 0 { S_GIVEN_FAILED } else { S_FAILED };
            if sample::set_props(cpu, a, props).is_err() {
                return goto(refused);
            }
            let Some(at) = super::block(cpu, a, super::ALLOCATOR) else {
                return goto(refused);
            };
            let input = t.var(V_INPUT);
            call_method(cpu, input, INPUT_NOTIFY_ALLOCATOR, &[at, 0], S_NOTIFIED)
        }
        S_NOTIFIED => {
            if failed(value) {
                // The pin's allocator, refused: the decoder's own is
                // tried next, as the base classes' DecideAllocator does.
                return goto(if t.var(V_GIVEN) != 0 {
                    S_GIVEN_FAILED
                } else {
                    S_FAILED
                });
            }
            let mut head = vec![0u8; MEDIA_TYPE];
            cpu.bus.guest_read_bytes(s + C_TYPE, &mut head);
            let n = (word(&head, 64) as usize).min(MAX_FORMAT);
            let mut format = vec![0u8; n];
            cpu.bus.guest_read_bytes(s + C_FORMAT, &mut format);
            head[68..72].fill(0);
            // The link keeps the pin's allocator: by its object when it
            // is a memory allocator of the graph's.
            let given = t.var(V_GIVEN);
            let (allocator, given) = match sample::allocator_of(cpu, given) {
                Some(a) if given != 0 => (a, 0),
                _ => (t.var(V_ALLOC), given),
            };
            let Some(g) = graph(cpu, id) else {
                return goto(S_FINISH);
            };
            let Some(mut l) = g.connecting.take() else {
                return goto(S_FINISH);
            };
            l.pin = t.var(V_PIN);
            l.input = t.var(V_INPUT);
            l.allocator = allocator;
            l.given = given;
            t.set(V_GIVEN, 0);
            l.head = head;
            l.format = format;
            l.kind = t.var(V_KIND);
            l.bottom_up = t.var(V_BOTTOM_UP) != 0;
            let filter = l.filter;
            g.link = Some(l);
            // Its outputs are rendered next, but after Reconnect, whose
            // filter's outputs are connected already, and after
            // IGraphBuilder::Connect, which connects its two pins only.
            if t.var(V_AGAIN) == 0 && t.var(V_ONLY) == 0 {
                t.vars.push(filter);
            }
            t.set(V_PIN, 0);
            let e = t.var(V_TYPES);
            t.set(V_TYPES, 0);
            release_then(t, e, S_DONE)
        }
        S_FAILED => {
            let a = t.var(V_ALLOC);
            t.set(V_ALLOC, 0);
            if a != 0 {
                super::drop_ref(cpu, a);
            }
            let input = t.var(V_INPUT);
            t.set(V_INPUT, 0);
            release_then(t, input, S_DISCONNECT)
        }
        S_DISCONNECT => {
            let pin = t.var(V_PIN);
            call_method(cpu, pin, PIN_DISCONNECT, &[], S_NEXT_CANDIDATE)
        }
        S_DONE => {
            let e = t.var(V_ENUM);
            t.set(V_ENUM, 0);
            release_then(t, e, S_DOWN)
        }
        S_RELEASE => {
            let this = t.var(V_RELEASE);
            let then = t.var(V_THEN) as u16;
            call_method(cpu, this, RELEASE, &[], then)
        }
        S_GIVEN_SIZED => {
            if failed(value) {
                return goto(S_GIVEN_FAILED);
            }
            // DecideBufferSize passes on SetProperties' result, and the
            // input pin takes the allocator back (NotifyAllocator).
            let (given, input) = (t.var(V_GIVEN), t.var(V_INPUT));
            call_method(cpu, input, INPUT_NOTIFY_ALLOCATOR, &[given, 0], S_NOTIFIED)
        }
        S_GIVEN_FAILED => {
            // The base classes' CBaseOutputPin::DecideAllocator: without
            // an allocator from the pin, or with one it can't use, the
            // output pin makes its own (InitAllocator) and sizes it.
            let a = sample::new_allocator(cpu);
            t.set(V_ALLOC, a);
            let given = t.var(V_GIVEN);
            t.set(V_GIVEN, 0);
            release_then(t, given, S_DECIDE)
        }
        S_AGAIN_UNGIVEN => {
            // Reconnect: the output pin's Disconnect decommits the
            // program's allocator, then lets go of the link's reference
            // on it (`let_go_of_given`).
            let given = t.var(V_GIVEN);
            if given == 0 {
                return goto(S_AGAIN);
            }
            call_method(cpu, given, ALLOCATOR_DECOMMIT, &[], S_AGAIN_DECOMMITTED)
        }
        S_AGAIN_DECOMMITTED => {
            let given = t.var(V_GIVEN);
            t.set(V_GIVEN, 0);
            release_then(t, given, S_AGAIN)
        }
        S_RENDER.. => super::render::step(cpu, t, value),
        S_DOWN.. => down_step(cpu, t, value),
        _ => {
            // S_FINISH: without a connection, the decoder and its pin go.
            if let Some(l) = graph(cpu, id).and_then(|g| g.connecting.take()) {
                for o in [l.out_pin, l.decoder] {
                    super::drop_ref(cpu, o);
                }
                if l.wake != 0 {
                    super::set_event(cpu, l.wake);
                    crate::win32::object::objects(cpu).release(l.wake);
                }
            }
            if let Some(done) = super::render::result(t.var(V_RENDER)) {
                return Next::Done(done);
            }
            if t.var(V_AGAIN) != 0 {
                let made = linked(cpu, id);
                return Next::Done(if made { S_OK } else { VFW_E_NO_ACCEPTABLE_TYPES });
            }
            if let Some(g) = graph(cpu, id) {
                g.connect_tried = true;
            }
            t.retry(cpu);
            Next::Stop
        }
    }
}

/// The steps that render the output pins of the filters in the queue
/// (`V_QUEUE`): each output pin not yet connected tries the free input
/// pins of the program's other filters, from the one added last,
/// with its own IPin::Connect, and the filter of the one that takes it
/// joins the queue. An output pin none takes stays free, as a partial
/// render leaves it on Windows.
fn down_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let id = t.var(V_GRAPH);
    let s = t.scratch;
    match t.step {
        S_AGAIN_DISCONNECTED => {
            let input = t.var(V_INPUT);
            t.set(V_INPUT, 0);
            release_then(t, input, S_AGAIN_UNGIVEN)
        }
        S_AGAIN => {
            // As if ConnectedTo found the pin free (S_CONNECTED).
            clear_out(cpu, t);
            t.step = S_CONNECTED;
            connect_step(cpu, t, S_OK)
        }
        S_DOWN => {
            if t.vars.len() <= V_QUEUE {
                return goto(S_FINISH);
            }
            let f = t.vars.pop().unwrap_or(0);
            t.set(V_SOURCE, f);
            clear_out(cpu, t);
            call_method(cpu, f, FILTER_ENUM_PINS, &[s + C_OUT], S_DOWN_PINS)
        }
        S_DOWN_PINS => {
            let e = out(cpu, t);
            if failed(value) || e == 0 {
                return goto(S_DOWN);
            }
            t.set(V_SOURCE_ENUM, e);
            goto(S_DOWN_NEXT)
        }
        S_DOWN_NEXT => {
            clear_out(cpu, t);
            let e = t.var(V_SOURCE_ENUM);
            call_method(cpu, e, ENUM_NEXT, &[1, s + C_OUT, s + C_FETCHED], S_DOWN_PIN)
        }
        S_DOWN_PIN => {
            let pin = out(cpu, t);
            if value != S_OK || pin == 0 {
                let e = t.var(V_SOURCE_ENUM);
                t.set(V_SOURCE_ENUM, 0);
                return release_then(t, e, S_DOWN);
            }
            t.set(V_OUT, pin);
            cpu.bus.guest_write_32(s + C_DIR, 0xFFFF_FFFF);
            call_method(cpu, pin, PIN_QUERY_DIRECTION, &[s + C_DIR], S_DOWN_DIRECTION)
        }
        S_DOWN_DIRECTION => {
            let dir = cpu.bus.guest_read_32(s + C_DIR);
            if failed(value) || dir != PINDIR_OUTPUT {
                return goto(S_DOWN_SKIP);
            }
            clear_out(cpu, t);
            let pin = t.var(V_OUT);
            call_method(cpu, pin, PIN_CONNECTED_TO, &[s + C_OUT], S_DOWN_CONNECTED)
        }
        S_DOWN_CONNECTED => {
            let other = out(cpu, t);
            if other != 0 {
                return release_then(t, other, S_DOWN_SKIP);
            }
            t.set(V_TARGET, 0);
            goto(S_TARGET)
        }
        S_DOWN_SKIP => {
            let pin = t.var(V_OUT);
            t.set(V_OUT, 0);
            release_then(t, pin, S_DOWN_NEXT)
        }
        S_TARGET => {
            let k = t.var(V_TARGET) as usize;
            let source = t.var(V_SOURCE);
            let Some(f) = newest(cpu, id, k) else {
                // No filter takes this output.
                return goto(match t.var(V_RENDER) {
                    super::render::UNCONNECTED => super::render::R_SPLITTER,
                    super::render::CONNECTED => {
                        t.set(V_RENDER, super::render::PARTIAL);
                        S_DOWN_SKIP
                    }
                    _ => S_DOWN_SKIP,
                });
            };
            if f == source {
                t.set(V_TARGET, k as u32 + 1);
                return goto(S_TARGET);
            }
            t.set(V_TARGET_FILTER, f);
            clear_out(cpu, t);
            call_method(cpu, f, FILTER_ENUM_PINS, &[s + C_OUT], S_TARGET_PINS)
        }
        S_TARGET_PINS => {
            let e = out(cpu, t);
            if failed(value) || e == 0 {
                t.set(V_TARGET, t.var(V_TARGET) + 1);
                return goto(S_TARGET);
            }
            t.set(V_TARGET_ENUM, e);
            goto(S_TARGET_NEXT)
        }
        S_TARGET_NEXT => {
            clear_out(cpu, t);
            let e = t.var(V_TARGET_ENUM);
            call_method(cpu, e, ENUM_NEXT, &[1, s + C_OUT, s + C_FETCHED], S_TARGET_PIN)
        }
        S_TARGET_PIN => {
            let pin = out(cpu, t);
            if value != S_OK || pin == 0 {
                return goto(S_TARGET_DONE);
            }
            t.set(V_IN, pin);
            cpu.bus.guest_write_32(s + C_DIR, 0xFFFF_FFFF);
            call_method(cpu, pin, PIN_QUERY_DIRECTION, &[s + C_DIR], S_TARGET_DIRECTION)
        }
        S_TARGET_DIRECTION => {
            let dir = cpu.bus.guest_read_32(s + C_DIR);
            if failed(value) || dir != PINDIR_INPUT {
                return goto(S_TARGET_SKIP);
            }
            clear_out(cpu, t);
            let pin = t.var(V_IN);
            call_method(cpu, pin, PIN_CONNECTED_TO, &[s + C_OUT], S_TARGET_CONNECTED)
        }
        S_TARGET_CONNECTED => {
            let other = out(cpu, t);
            if other != 0 {
                return release_then(t, other, S_TARGET_SKIP);
            }
            let (pin, input) = (t.var(V_OUT), t.var(V_IN));
            // A missing method fails the attempt.
            if method(cpu, pin, PIN_CONNECT).is_none() {
                return goto(S_TARGET_SKIP);
            }
            call_method(cpu, pin, PIN_CONNECT, &[input, 0], S_JOINED)
        }
        S_TARGET_SKIP => {
            let pin = t.var(V_IN);
            t.set(V_IN, 0);
            release_then(t, pin, S_TARGET_NEXT)
        }
        S_JOINED => {
            if failed(value) {
                return goto(S_TARGET_SKIP);
            }
            // The filter chosen at S_TARGET: the program's Connect may
            // have added filters, which moves the places `newest` counts.
            let to = t.var(V_TARGET_FILTER);
            let joint = Joint {
                from: t.var(V_SOURCE),
                out: t.var(V_OUT),
                to,
                input: t.var(V_IN),
            };
            if let Some(g) = graph(cpu, id) {
                g.joints.push(joint);
            }
            t.vars.push(to);
            if t.var(V_RENDER) == super::render::UNCONNECTED {
                t.set(V_RENDER, super::render::CONNECTED);
            }
            // The references on both pins go to the joint. The target's
            // enumerator goes (S_DOWN_DONE), and the next output pin is
            // rendered.
            t.set(V_IN, 0);
            t.set(V_OUT, 0);
            goto(S_DOWN_DONE)
        }
        S_TARGET_DONE => {
            let e = t.var(V_TARGET_ENUM);
            t.set(V_TARGET_ENUM, 0);
            t.set(V_TARGET, t.var(V_TARGET) + 1);
            release_then(t, e, S_TARGET)
        }
        _ => {
            // S_DOWN_DONE.
            let e = t.var(V_TARGET_ENUM);
            t.set(V_TARGET_ENUM, 0);
            release_then(t, e, S_DOWN_SKIP)
        }
    }
}

/// Put the media type `head` with the format block `format` in the
/// connection's scratch space, pointing at its block there.
fn put_type(cpu: &mut Cpu, s: u32, head: &[u8], format: &[u8]) {
    let mut head = head.to_vec();
    let n = format.len().min(MAX_FORMAT);
    head[64..68].copy_from_slice(&(n as u32).to_le_bytes());
    head[68..72].copy_from_slice(&(s + C_FORMAT).to_le_bytes());
    cpu.bus.guest_write_bytes(s + C_TYPE, &head);
    cpu.bus.guest_write_bytes(s + C_FORMAT, &format[..n]);
}

/// IFilterGraph::Reconnect(this, pin): the decoder's connection to the
/// program's pin `pin`, or the one of the decoder's own pin, is made
/// again, as Wine's ReconnectEx does it: both ends disconnect, and the
/// decoder's output pin connects to the pin again as RenderFile does,
/// the pin's own types first. The streaming thread, if there is one,
/// goes on with the new connection. A pin of a connection the graph
/// made between two of the program's filters (`Joint`) is connected
/// again the same way, with the output pin's own IPin::Connect, so that
/// a second transform-in-place filter's ReconnectPin works too.
/// The connection to the splitter that the graph plays a stream through
/// (render.rs) is there again too, but the filters after the splitter are
/// not, and the graph is silent from then on
/// (fixtures/probe-dshow-render-pin). While the graph runs the answer is
/// S_OK there too; that the sound then goes on is a choice made here.
/// VFW_E_NOT_CONNECTED for a pin of neither, VFW_E_NOT_STOPPED while the
/// graph plays.
pub fn reconnect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, pin] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    if pin == 0 {
        return Some(E_POINTER);
    }
    let own = super::object_of(cpu, pin);
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    let stopped = g.state == STATE_STOPPED;
    let joint = g
        .joints
        .iter()
        .find(|j| j.out == pin || j.input == pin)
        .cloned();
    let streams = joint
        .as_ref()
        .is_some_and(|j| super::render::plays_through(cpu, id, j));
    // A graph that runs doesn't refuse, and plays on here.
    if streams {
        if stopped {
            super::graph::close_player(cpu, id);
        }
        return Some(S_OK);
    }
    if !stopped {
        return Some(VFW_E_NOT_STOPPED);
    }
    let g = graph(cpu, id)?;
    if let Some(j) = joint {
        // The joint keeps its references on both pins, and stays when the
        // connection isn't made again: undoing it then disconnects pins
        // already free, which tells them nothing.
        let mut list = List::new(S_OK, THEN_DONE, id, 0, 0);
        list.call(cpu, j.input, PIN_DISCONNECT, &[], 0);
        list.call(cpu, j.out, PIN_DISCONNECT, &[], 0);
        list.call(cpu, j.out, PIN_CONNECT, &[j.input, 0], TAKE_RESULT);
        return list.start(cpu, 0);
    }
    let found = g
        .link
        .as_ref()
        .is_some_and(|l| l.pin == pin || Some(l.out_pin) == own);
    if !found {
        return Some(VFW_E_NOT_CONNECTED);
    }
    let Some(l) = g.link.take() else {
        return Some(VFW_E_NOT_CONNECTED);
    };
    sample::decommit_now(cpu, l.allocator);
    if l.allocator != 0 {
        super::drop_ref(cpu, l.allocator);
    }
    let (program_pin, input, given) = (l.pin, l.input, l.given);
    if let Some(g) = graph(cpu, id) {
        g.connecting = Some(Link {
            pin: 0,
            input: 0,
            allocator: 0,
            given: 0,
            head: Vec::new(),
            format: Vec::new(),
            ..l
        });
    }
    let mut vars = vec![0u32; V_QUEUE];
    vars[0] = JOB_CONNECT;
    vars[V_GRAPH] = id;
    // The link's references on the pin and its IMemInputPin go to the
    // connection, which lets go of them as RenderFile's does.
    vars[V_PIN] = program_pin;
    vars[V_INPUT] = input;
    vars[V_GIVEN] = given;
    vars[V_AGAIN] = 1;
    task::start(cpu, task::DSHOW, vars, C_SCRATCH)
}

// The decoder's IBaseFilter.

/// IPersist::GetClassID(this, out): CLSID_CMpegVideoCodec.
pub fn decoder_get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner_of(cpu, args[0]));
    if args[1] == 0 || !super::CLSID_MPEG_VIDEO_CODEC.write(cpu, args[1]) {
        return Some(E_POINTER);
    }
    Some(S_OK)
}

/// IMediaFilter::GetState(this, timeout, out): the graph's.
pub fn decoder_get_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(owner_of(cpu, args[0]));
    let state = graph(cpu, id).map_or(STATE_STOPPED, |g| g.state);
    Some(put32(cpu, args[2], state).map_or_else(|e| e, |_| S_OK))
}

/// IMediaFilter::GetSyncSource(this, out): the graph's clock once it
/// gave it, else NULL.
pub fn decoder_get_sync_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(owner_of(cpu, args[0]));
    let clock = graph(cpu, id)
        .filter(|g| g.clock_given)
        .map_or(0, |g| g.clock);
    let at = if clock != 0 {
        super::pointer(cpu, clock)
    } else {
        0
    };
    Some(put32(cpu, args[1], at).map_or_else(|e| e, |_| S_OK))
}

/// The output pin of the decoder `this`, by its object, while the graph
/// has them: its link's, the one of a connection being made, or the one
/// connected to the graph's renderer. 0 once they have left it.
fn decoder_pin(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let id = owner_of(cpu, this)?;
    let d = super::object_of(cpu, this).ok_or(E_POINTER)?;
    Ok(graph(cpu, id).map_or(0, |g| {
        let mut links = [&g.link, &g.connecting].into_iter().flatten();
        match links.find(|l| l.decoder == d) {
            Some(l) => l.out_pin,
            None if g.shown.decoder == d => g.shown.upstream,
            None => 0,
        }
    }))
}

/// IBaseFilter::EnumPins(this, out): an enumerator of its output pin, the
/// one the program sees.
pub fn decoder_enum_pins(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pin = hr!(decoder_pin(cpu, args[0]));
    super::renderer::give_pin_enum(cpu, pin, args[1])
}

/// IBaseFilter::FindPin(this, id, out): "Output", the pin the program
/// sees. Its input pin is the graph's own.
pub fn decoder_find_pin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pin = hr!(decoder_pin(cpu, args[0]));
    hr!(put32(cpu, args[2], 0));
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    let name = crate::win32::dmusic::read_wide(cpu, args[1], 128);
    if name != PIN_NAME || pin == 0 {
        return Some(VFW_E_NOT_FOUND);
    }
    let at = super::pointer(cpu, pin);
    cpu.bus.guest_write_32(args[2], at);
    Some(if at == 0 { E_OUTOFMEMORY } else { S_OK })
}

/// IBaseFilter::QueryFilterInfo(this, info): its name and its graph,
/// with a reference taken, or NULL once RemoveFilter took it out.
pub fn decoder_query_filter_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(owner_of(cpu, args[0]));
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 260, true) {
        return Some(E_POINTER);
    }
    crate::win32::dmusic::write_wide(cpu, info, DECODER_NAME, 128);
    let at = super::pointer(cpu, id);
    cpu.bus.guest_write_32(info + 256, at);
    Some(S_OK)
}

// The decoder's output pin.

/// The graph of the pin `this`, and its link if it is connected.
fn pin_link(cpu: &mut Cpu, this: u32) -> Result<(u32, Option<Link>), u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    let Some(Kind::Pin { p }) = super::kind(cpu, id) else {
        return Err(E_POINTER);
    };
    let graph_id = p.graph;
    let l = link(cpu, graph_id)
        .filter(|l| l.out_pin == id)
        .map(|l| Link {
            head: l.head.clone(),
            format: l.format.clone(),
            ..l.clone_shallow()
        });
    Ok((graph_id, l))
}

/// IPin::Connect(this, peer, type): the pin is connected when the graph
/// renders its file, and only then.
pub fn pin_connect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, l) = hr!(pin_link(cpu, args[0]));
    Some(if l.is_some() {
        VFW_E_ALREADY_CONNECTED
    } else {
        E_NOTIMPL
    })
}

/// IPin::Disconnect(this): the program's pin is told, and the link let
/// go of. The graph must be stopped. S_FALSE when not connected.
pub fn pin_disconnect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, l) = hr!(pin_link(cpu, args[0]));
    let Some(l) = l else {
        // The graph's renderer's upstream pin disconnects from it.
        let pin = super::object_of(cpu, args[0]);
        if pin.is_some_and(|p| super::renderer::upstream_connected(cpu, id, p)) {
            return Some(super::renderer::disconnect(cpu, id, pin).unwrap_or(S_FALSE));
        }
        return Some(S_FALSE);
    };
    if graph(cpu, id).is_some_and(|g| g.state != STATE_STOPPED) {
        return Some(VFW_E_NOT_STOPPED);
    }
    let mut list = List::new(S_OK, THEN_UNLINKED, id, 0, 0);
    let_go_of_given(cpu, &mut list, l.given);
    list.release(cpu, l.input);
    list.release(cpu, l.pin);
    if let Some(l) = link(cpu, id) {
        // Its pin, which has let go of this one, isn't told again.
        l.pin = 0;
        l.input = 0;
        l.given = 0;
    }
    list.start(cpu, 0)
}

/// IPin::ConnectedTo(this, out): the program's pin, with a reference
/// taken.
pub fn pin_connected_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, l) = hr!(pin_link(cpu, args[0]));
    hr!(put32(cpu, args[1], 0));
    let Some(l) = l else {
        // The graph's renderer's upstream pin is connected to its pin.
        let pin = super::object_of(cpu, args[0]).unwrap_or(0);
        if super::renderer::upstream_connected(cpu, id, pin) {
            let at = super::renderer::pin_pointer(cpu, id);
            cpu.bus.guest_write_32(args[1], at);
            return Some(if at == 0 { E_OUTOFMEMORY } else { S_OK });
        }
        return Some(VFW_E_NOT_CONNECTED);
    };
    cpu.bus.guest_write_32(args[1], l.pin);
    let mut list = List::new(S_OK, THEN_DONE, id, 0, 0);
    list.call(cpu, l.pin, ADD_REF, &[], 0);
    list.start(cpu, 0)
}

/// IPin::ConnectionMediaType(this, type): a copy of the connection's.
pub fn pin_connection_media_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, l) = hr!(pin_link(cpu, args[0]));
    let at = args[1];
    if at == 0 || !cpu.bus.guest_probe(at, MEDIA_TYPE, true) {
        return Some(E_POINTER);
    }
    let Some(l) = l else {
        let pin = super::object_of(cpu, args[0]).unwrap_or(0);
        if super::renderer::upstream_connected(cpu, id, pin) {
            return Some(shown_type(cpu, id, at));
        }
        cpu.bus.guest_fill(at, MEDIA_TYPE, 0);
        return Some(VFW_E_NOT_CONNECTED);
    };
    if !write_media_type(cpu, at, &l.head, &l.format) {
        return Some(E_OUTOFMEMORY);
    }
    Some(S_OK)
}

/// The type of the connection between the graph `id`'s renderer and its
/// upstream pin, written at `at`: RGB24 pictures of the film's size, our
/// own choice of the decoder's types.
pub fn shown_type(cpu: &mut Cpu, id: u32, at: u32) -> u32 {
    let Some(m) = super::renderer::shown_media(cpu, id) else {
        cpu.bus.guest_fill(at, MEDIA_TYPE, 0);
        return VFW_E_NOT_CONNECTED;
    };
    let (head, format) = own_type(&m, RGB24);
    if !write_media_type(cpu, at, &head, &format) {
        return E_OUTOFMEMORY;
    }
    S_OK
}

/// IPin::QueryPinInfo(this, info): its filter, with a reference taken,
/// its direction and its name.
pub fn pin_query_pin_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(super::object_of(cpu, args[0]).ok_or(E_POINTER));
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 264, true) {
        return Some(E_POINTER);
    }
    let graph_id = hr!(owner_of(cpu, args[0]));
    let decoder = link(cpu, graph_id)
        .filter(|l| l.out_pin == id)
        .map(|l| l.decoder)
        .or_else(|| {
            graph(cpu, graph_id)
                .and_then(|g| g.connecting.as_ref())
                .filter(|l| l.out_pin == id)
                .map(|l| l.decoder)
        })
        .or_else(|| super::renderer::upstream_decoder(cpu, graph_id, id))
        .unwrap_or(0);
    let at = if decoder != 0 {
        super::pointer(cpu, decoder)
    } else {
        0
    };
    cpu.bus.guest_write_32(info, at);
    cpu.bus.guest_write_32(info + 4, PINDIR_OUTPUT);
    crate::win32::dmusic::write_wide(cpu, info + 8, PIN_NAME, 128);
    Some(S_OK)
}

/// IPin::QueryDirection(this, out): an output pin.
pub fn pin_query_direction(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner_of(cpu, args[0]));
    Some(put32(cpu, args[1], PINDIR_OUTPUT).map_or_else(|e| e, |_| S_OK))
}

/// IPin::QueryId(this, out): its name, in a block of the task heap.
pub fn pin_query_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner_of(cpu, args[0]));
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    let n = (PIN_NAME.len() as u32 + 1) * 2;
    let at = crate::win32::ole32::task_alloc(cpu, n);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    crate::win32::dmusic::write_wide(cpu, at, PIN_NAME, PIN_NAME.len() + 1);
    Some(put32(cpu, args[1], at).map_or_else(|e| e, |_| S_OK))
}

/// The file of the decoder whose output pin is the object `pin`, of the
/// graph `id`: its link's, or the one RenderFile is connecting's.
fn pin_media(cpu: &mut Cpu, id: u32, pin: u32) -> Option<Arc<Media>> {
    let g = graph(cpu, id)?;
    if g.link.as_ref().is_some_and(|l| l.out_pin == pin) {
        stream_media(cpu, id)
    } else if g.connecting.as_ref().is_some_and(|l| l.out_pin == pin) {
        connecting_media(cpu, id)
    } else {
        None
    }
}

/// IPin::EnumMediaTypes(this, out): an enumerator of the decoder's
/// types, in the order it offers them (`FORMATS`).
pub fn pin_enum_media_types(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(owner_of(cpu, args[0]));
    let pin = hr!(super::object_of(cpu, args[0]).ok_or(E_POINTER));
    hr!(put32(cpu, args[1], 0));
    let e = super::add(
        cpu,
        Kind::TypeEnum {
            e: TypeEnum {
                graph: id,
                pin,
                next: 0,
            },
        },
    );
    Some(super::give_new(cpu, e, &super::IID_IENUM_MEDIA_TYPES, args[1]))
}

/// The enumerator `this`.
fn type_enum(cpu: &mut Cpu, this: u32) -> Result<&mut TypeEnum, u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::TypeEnum { e }) => Ok(e),
        _ => Err(E_POINTER),
    }
}

/// IEnumMediaTypes::Next(this, count, types, fetched): up to `count` of
/// the decoder's types, each a new AM_MEDIA_TYPE of the task heap, which
/// the caller frees; S_FALSE when fewer were left. E_POINTER for more
/// than one without `fetched`, which COM's IEnum methods allow only for
/// one, and E_OUTOFMEMORY when the heap has no room for the first.
pub fn type_enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, out, fetched] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let e = hr!(type_enum(cpu, this)).clone();
    if out == 0 || (count > 1 && fetched == 0) {
        return Some(E_POINTER);
    }
    let media = pin_media(cpu, e.graph, e.pin);
    let mut given = 0;
    let mut next = e.next;
    while given < count && (next as usize) < FORMATS.len() {
        let Some(m) = &media else {
            break;
        };
        let (head, format) = own_type(m, next as usize);
        let at = new_media_type(cpu, &MediaType { head, format });
        if at == 0 {
            if given == 0 {
                return Some(E_OUTOFMEMORY);
            }
            break;
        }
        cpu.bus.guest_write_32(out + 4 * given, at);
        given += 1;
        next += 1;
    }
    if let Ok(e) = type_enum(cpu, this) {
        e.next = next;
    }
    if fetched != 0 {
        cpu.bus.guest_write_32(fetched, given);
    }
    Some(if given == count { S_OK } else { S_FALSE })
}

/// IEnumMediaTypes::Skip(this, count).
pub fn type_enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let e = hr!(type_enum(cpu, args[0]));
    let next = e.next.saturating_add(args[1]);
    e.next = next.min(FORMATS.len() as u32);
    Some(if next as usize <= FORMATS.len() {
        S_OK
    } else {
        S_FALSE
    })
}

/// IEnumMediaTypes::Reset(this).
pub fn type_enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(type_enum(cpu, args[0])).next = 0;
    Some(S_OK)
}

/// IEnumMediaTypes::Clone(this, out): a new enumerator at the same place.
pub fn type_enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let e = hr!(type_enum(cpu, args[0])).clone();
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    let copy = super::add(cpu, Kind::TypeEnum { e });
    Some(super::give_new(cpu, copy, &super::IID_IENUM_MEDIA_TYPES, args[1]))
}

/// IPin::QueryAccept(this, type): whether the decoder can give it.
pub fn pin_query_accept(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _) = hr!(pin_link(cpu, args[0]));
    let Some(mt) = read_media_type(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    let media = stream_media(cpu, id).or_else(|| connecting_media(cpu, id));
    let ok = media.is_some_and(|m| accepts(&m, &mt).is_some());
    Some(if ok { S_OK } else { S_FALSE })
}

crate::state_fields!(Filter { iface, name });
crate::state_fields!(Joint {
    from,
    out,
    to,
    input
});
crate::state_fields!(Link {
    filter,
    pin,
    input,
    allocator,
    decoder,
    given,
    out_pin,
    head,
    format,
    kind,
    bottom_up,
    file,
    tid,
    wake,
    next,
    from_ms,
    to_ms,
    active,
    ended,
    refused,
    segment,
    discontinuity,
    generation
} skip {
    media,
    pictures
});
crate::state_fields!(Decoder { graph });
crate::state_fields!(Pin { graph });
crate::state_fields!(TypeEnum { graph, pin, next });

#[cfg(test)]
mod tests {
    use super::*;

    /// A taken name gets a number of five digits, and so does a filter
    /// without a name, from 1 on (fixtures/probe-dshow-enum-filters).
    #[test]
    fn a_taken_name_gets_the_next_number() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let g = Default::default();
        let id = super::super::add(&mut cpu, Kind::Graph { g });
        for (asked, name, renamed) in [
            (Some("A"), "A", false),
            (Some("A"), "A 00001", true),
            (None, "00002", false),
        ] {
            let made = name_for(&mut cpu, id, asked.map(String::from));
            assert_eq!(made, (name.to_string(), renamed));
            let filter = Filter {
                name: made.0,
                ..Filter::default()
            };
            graph(&mut cpu, id).expect("a graph").filters.push(filter);
        }
    }
}
