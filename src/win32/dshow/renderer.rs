//! The video renderer a graph renders a file to when none of the
//! program's filters takes its pictures: the graph's MPEGVideo device,
//! which shows them in its own window, seen by the program as a filter
//! named "Video Renderer" with one input pin, connected to the output
//! pin of the filter before it (`upstream`, the decoder's output pin of
//! filter.rs). A program finds it by its name, takes it out of the graph
//! and connects that output pin to a renderer of its own, as the Dark
//! engine's games (Thief) do to show their films through their own
//! renderer (#2913). A probe on Windows 98 SE
//! (`tests/win32/data/win98-graph-renderer.c`) shows what the calls
//! return: the renderer has one pin, which is connected to the filter
//! before it, both ends disconnect with S_OK, RemoveFilter takes the
//! renderer out, and IGraphBuilder::Connect connects the freed output
//! pin to the program's renderer.
//!
//! The filter, its pin, the upstream pin and its filter (the decoder) are
//! objects of their own, made the first time the program asks for one,
//! which the graph holds a reference on (`Shown`); the filter holds one
//! on its pin. The renderer is in the graph while the
//! graph's device shows a film in its window: it goes when the program
//! removes it, which closes the device, and when the decoder connects to
//! one of the program's filters, which opens the device without a
//! window.

use super::filter::{self, Pin, STATE_STOPPED};
use super::graph::graph;
use super::{
    CLSID_VIDEO_RENDERER, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, IID_IENUM_PINS, Kind, S_FALSE, S_OK,
    VFW_E_NO_ADVISE_SET, VFW_E_NO_COLOR_KEY_SET, VFW_E_NO_PALETTE_AVAILABLE, VFW_E_NOT_CONNECTED,
    VFW_E_NOT_FOUND, VFW_E_NOT_OVERLAY_CONNECTION, VFW_E_NOT_STOPPED, put32,
};
use crate::cpu::Cpu;
use crate::win32::dmusic::{read_wide, write_wide};
use crate::win32::gdi32::Rect;
use crate::win32::gdi32::region::{Op, Region};
use crate::win32::gdi32::rgn::write_region_data;
use crate::win32::user32::paint::get_dc_visible_region;
use crate::win32::winmm::mci::{self, media, video};

/// The save-state version from which a graph keeps its renderer
/// (`Graph::shown`).
pub const SAVED: u16 = 142;

/// The renderer's name in the graph, as Windows 98 SE's graph gives it.
pub const NAME: &str = "Video Renderer";
/// Its pin's name. The probe didn't read it back: "Input" is our own.
const PIN_NAME: &str = "Input";
const PINDIR_INPUT: u32 = 0;

/// The graph's renderer, by its objects: its filter, its input pin, the
/// output pin connected to it and that pin's filter (the decoder), 0
/// until the program first asks for one; and whether the output pin and
/// the input pin have disconnected. The graph holds a reference on each.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub filter: u32,
    pub pin: u32,
    pub upstream: u32,
    pub decoder: u32,
    pub cut: (bool, bool),
}

/// The renderer's filter: its graph, and its pin, which it holds a
/// reference on, so that a program that holds the filter after it left
/// the graph still finds the same pin.
#[derive(Clone, Debug, Default)]
pub struct Renderer {
    pub graph: u32,
    pub pin: u32,
}

/// The renderer's input pin: its graph and its filter, without a
/// reference, as a pin of the base classes refers to its filter.
#[derive(Clone, Debug, Default)]
pub struct RendererPin {
    pub graph: u32,
    pub filter: u32,
}

/// An enumerator of the pin of the renderer or the decoder (IEnumPins):
/// the pin, by its object, and whether it gave it. The pin is 0 for a
/// decoder that has left its graph, which has none here.
#[derive(Clone, Debug, Default)]
pub struct PinEnum {
    pub pin: u32,
    pub next: u32,
}

impl PinEnum {
    /// How many pins it has still to give.
    fn left(&self) -> u32 {
        u32::from(self.pin != 0 && self.next == 0)
    }
}

/// Whether the graph `id` has its renderer: its device shows a film's
/// pictures in its window. A device opened for a program's filter has
/// no window, and stays so after the program's filter lets go of the
/// decoder: that graph has no renderer of its own.
pub fn present(cpu: &mut Cpu, id: u32) -> bool {
    if filter::linked(cpu, id) {
        return false;
    }
    let Some(i) = mci::graph_device(cpu, id) else {
        return false;
    };
    mci::device(cpu, i).video.own != 0
        && video::media(cpu, i).is_some_and(|m| !matches!(m.video, media::Kind::None))
}

/// The film the graph `id`'s device shows.
pub fn shown_media(cpu: &mut Cpu, id: u32) -> Option<std::sync::Arc<media::Media>> {
    let i = mci::graph_device(cpu, id)?;
    video::media(cpu, i)
}

/// The graph's renderer is new (RenderFile opened a device with a
/// window): its pin is connected again.
pub fn shown_again(cpu: &mut Cpu, id: u32) {
    if let Some(g) = graph(cpu, id) {
        g.shown.cut = (false, false);
    }
}

/// The graph `id`'s renderer's filter and pin, made together the first
/// time the program asks for one: their objects.
pub(super) fn objects(cpu: &mut Cpu, id: u32) -> Option<(u32, u32)> {
    let s = &graph(cpu, id)?.shown;
    if s.filter != 0 {
        return Some((s.filter, s.pin));
    }
    let pin = super::add(
        cpu,
        Kind::RendererPin {
            p: RendererPin {
                graph: id,
                filter: 0,
            },
        },
    );
    let filter = super::add(
        cpu,
        Kind::Renderer {
            r: Renderer { graph: id, pin },
        },
    );
    // The graph holds a reference on each, the filter one on its pin.
    super::hold(cpu, pin);
    if let Some(Kind::RendererPin { p }) = super::kind(cpu, pin) {
        p.filter = filter;
    }
    let s = &mut graph(cpu, id)?.shown;
    (s.filter, s.pin) = (filter, pin);
    Some((filter, pin))
}

/// The graph `id`'s upstream pin, made with its filter, the decoder, the
/// first time the program asks for it: its object.
fn upstream_object(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let at = graph(cpu, id)?.shown.upstream;
    if at != 0 {
        return Some(at);
    }
    let decoder = super::add(
        cpu,
        Kind::Decoder {
            d: filter::Decoder { graph: id },
        },
    );
    let pin = super::add(
        cpu,
        Kind::Pin {
            p: Pin { graph: id },
        },
    );
    let s = &mut graph(cpu, id)?.shown;
    (s.upstream, s.decoder) = (pin, decoder);
    Some(pin)
}

/// Make the decoder of the graph `id`, which has its renderer, if the
/// program hasn't seen one yet. One that the program took out isn't made
/// again: its output pin is cut from the renderer's (`remove_decoder`).
pub(super) fn make_decoder(cpu: &mut Cpu, id: u32) {
    if graph(cpu, id).is_some_and(|g| !g.shown.cut.0) {
        upstream_object(cpu, id);
    }
}

/// The decoder of the graph `id`'s upstream pin `pin`, if it is that
/// pin: its object.
pub fn upstream_decoder(cpu: &mut Cpu, id: u32, pin: u32) -> Option<u32> {
    let s = &graph(cpu, id)?.shown;
    (pin != 0 && s.upstream == pin && s.decoder != 0).then_some(s.decoder)
}

/// The graph `id`'s renderer, with a reference taken, for
/// FindFilterByName: 0 when it has none.
pub fn find(cpu: &mut Cpu, id: u32) -> u32 {
    if !present(cpu, id) {
        return 0;
    }
    objects(cpu, id).map_or(0, |(f, _)| super::pointer(cpu, f))
}

/// The graph `id`'s upstream pin, by its object: the decoder's output
/// pin the renderer's pin is connected to. 0 if the program hasn't
/// asked for it.
pub fn upstream(cpu: &mut Cpu, id: u32) -> u32 {
    graph(cpu, id).map_or(0, |g| g.shown.upstream)
}

/// Whether the object `pin` is the graph `id`'s upstream pin and still
/// connected to the renderer's.
pub fn upstream_connected(cpu: &mut Cpu, id: u32, pin: u32) -> bool {
    pin != 0
        && graph(cpu, id).is_some_and(|g| g.shown.upstream == pin && !g.shown.cut.0)
        && present(cpu, id)
}

/// The renderer's pin, with a reference taken, for its upstream pin's
/// ConnectedTo.
pub fn pin_pointer(cpu: &mut Cpu, id: u32) -> u32 {
    objects(cpu, id).map_or(0, |(_, p)| super::pointer(cpu, p))
}

/// IFilterGraph::RemoveFilter of the object `f`: Some with the result when
/// it is the graph `id`'s renderer, which then leaves the graph and closes
/// its device. Its pin can't disconnect while the graph isn't stopped, as
/// on Windows 98 SE (fixtures/probe-dshow-enum-filters).
pub fn remove(cpu: &mut Cpu, id: u32, f: Option<u32>) -> Option<u32> {
    let f = f?;
    if !graph(cpu, id).is_some_and(|g| g.shown.filter == f) || !present(cpu, id) {
        return None;
    }
    if graph(cpu, id).is_some_and(|g| g.state != STATE_STOPPED && !g.shown.cut.1) {
        return Some(VFW_E_NOT_STOPPED);
    }
    // The decoder stays in the graph, also when the program sees it first
    // after this.
    make_decoder(cpu, id);
    super::graph::close_player(cpu, id);
    // A program that still holds the filter or its pin finds them out of
    // the graph; the next renderer is new.
    let (filter, pin) = graph(cpu, id).map_or((0, 0), |g| {
        (
            std::mem::take(&mut g.shown.filter),
            std::mem::take(&mut g.shown.pin),
        )
    });
    for o in [filter, pin] {
        if o != 0 {
            super::drop_ref(cpu, o);
        }
    }
    Some(S_OK)
}

/// The graph `id` lets go of the decoder `decoder` before its renderer,
/// and of its output pin, if it has them: the pin's object, or 0. The
/// renderer stays in the graph, and its pin isn't connected any more.
pub(super) fn remove_decoder(cpu: &mut Cpu, id: u32, decoder: u32) -> u32 {
    let Some(g) = graph(cpu, id) else {
        return 0;
    };
    if decoder == 0 || g.shown.decoder != decoder {
        return 0;
    }
    g.shown.cut = (true, true);
    g.shown.decoder = 0;
    let pin = std::mem::take(&mut g.shown.upstream);
    for o in [pin, decoder] {
        super::drop_ref(cpu, o);
    }
    pin
}

/// IFilterGraph::Disconnect of the object `pin`: Some with the result
/// when it is the graph `id`'s renderer's pin or its upstream pin while
/// the renderer is there, which disconnects that end alone, as each end
/// does on Windows. S_FALSE for an end disconnected already.
pub fn disconnect(cpu: &mut Cpu, id: u32, pin: Option<u32>) -> Option<u32> {
    let pin = pin?;
    if !present(cpu, id) {
        return None;
    }
    let g = graph(cpu, id)?;
    let (upstream, own) = (g.shown.upstream == pin, g.shown.pin == pin);
    if pin == 0 || !(upstream || own) {
        return None;
    }
    if g.state != STATE_STOPPED {
        return Some(VFW_E_NOT_STOPPED);
    }
    let cut = if upstream {
        &mut g.shown.cut.0
    } else {
        &mut g.shown.cut.1
    };
    let was = std::mem::replace(cut, true);
    Some(if was { S_FALSE } else { S_OK })
}

/// The graph `id` lets go of its renderer's objects.
pub fn forget(cpu: &mut Cpu, id: u32) {
    let shown = graph(cpu, id).map(|g| std::mem::take(&mut g.shown.0));
    for o in shown.map_or([0; 4], |s| [s.filter, s.pin, s.upstream, s.decoder]) {
        if o != 0 {
            super::drop_ref(cpu, o);
        }
    }
}

/// The graph of the renderer's filter or pin `this`, its object, and
/// the other one's: the filter's pin, or the pin's filter.
fn owner(cpu: &mut Cpu, this: u32) -> Result<(u32, u32, u32), u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::Renderer { r }) => Ok((r.graph, id, r.pin)),
        Some(Kind::RendererPin { p }) => Ok((p.graph, id, p.filter)),
        _ => Err(E_POINTER),
    }
}

/// The graph that the object `f` is the renderer of: an error when it is
/// another object, or when its pin isn't connected, as once it has left
/// its graph.
pub(super) fn graph_shown_by(cpu: &mut Cpu, f: u32) -> Result<u32, u32> {
    let Some(Kind::Renderer { r }) = super::kind(cpu, f) else {
        return Err(E_POINTER);
    };
    let id = r.graph;
    let cut = graph(cpu, id).is_none_or(|g| g.shown.cut.1);
    if cut || !in_graph(cpu, id, f) {
        return Err(VFW_E_NOT_CONNECTED);
    }
    Ok(id)
}

/// Whether the renderer `f` (its filter's object) is the graph `id`'s.
fn in_graph(cpu: &mut Cpu, id: u32, f: u32) -> bool {
    graph(cpu, id).is_some_and(|g| g.shown.filter == f) && present(cpu, id)
}

// The filter's IBaseFilter.

/// IPersist::GetClassID(this, out): CLSID_VideoRenderer.
pub fn get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], 16, true) {
        return Some(E_POINTER);
    }
    CLSID_VIDEO_RENDERER.write(cpu, args[1]);
    Some(S_OK)
}

/// IMediaFilter::GetState(this, timeout, out): the graph's state.
pub fn get_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(owner(cpu, args[0]));
    let state = graph(cpu, id).map_or(STATE_STOPPED, |g| g.state);
    Some(put32(cpu, args[2], state).map_or_else(|e| e, |_| S_OK))
}

/// IMediaFilter::GetSyncSource(this, out): no clock.
pub fn get_sync_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(put32(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

/// IBaseFilter::EnumPins(this, out): an enumerator of its one pin.
pub fn enum_pins(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, pin) = hr!(owner(cpu, args[0]));
    give_pin_enum(cpu, pin, args[1])
}

/// Give an enumerator of the one pin `pin` (its object, 0 for none) to
/// `out`.
pub(super) fn give_pin_enum(cpu: &mut Cpu, pin: u32, out: u32) -> Option<u32> {
    hr!(put32(cpu, out, 0));
    super::hold(cpu, pin);
    let e = super::add(
        cpu,
        Kind::PinEnum {
            e: PinEnum { pin, next: 0 },
        },
    );
    Some(super::give_new(cpu, e, &IID_IENUM_PINS, out))
}

/// IBaseFilter::FindPin(this, id, out): its pin, by its name.
pub fn find_pin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, pin) = hr!(owner(cpu, args[0]));
    hr!(put32(cpu, args[2], 0));
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    if read_wide(cpu, args[1], 128) != PIN_NAME {
        return Some(VFW_E_NOT_FOUND);
    }
    let at = super::pointer(cpu, pin);
    cpu.bus.guest_write_32(args[2], at);
    Some(if at == 0 { E_OUTOFMEMORY } else { S_OK })
}

/// IBaseFilter::QueryFilterInfo(this, info): its name, and its graph
/// with a reference taken while it is in it.
pub fn query_filter_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, f, _) = hr!(owner(cpu, args[0]));
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 260, true) {
        return Some(E_POINTER);
    }
    write_wide(cpu, info, NAME, 128);
    let at = if in_graph(cpu, id, f) {
        super::pointer(cpu, id)
    } else {
        0
    };
    cpu.bus.guest_write_32(info + 256, at);
    Some(S_OK)
}

// The pin's IPin.

/// The graph of the renderer's pin `this`, and whether it is connected.
fn pin_state(cpu: &mut Cpu, this: u32) -> Result<(u32, bool), u32> {
    let (id, pin, _) = owner(cpu, this)?;
    let connected =
        graph(cpu, id).is_some_and(|g| g.shown.pin == pin && !g.shown.cut.1) && present(cpu, id);
    Ok((id, connected))
}

/// IPin::Disconnect(this): the pin lets go of the upstream pin. The
/// graph must be stopped. S_FALSE when not connected.
pub fn pin_disconnect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, connected) = hr!(pin_state(cpu, args[0]));
    if !connected {
        return Some(S_FALSE);
    }
    let pin = super::object_of(cpu, args[0]);
    Some(disconnect(cpu, id, pin).unwrap_or(S_FALSE))
}

/// IPin::ConnectedTo(this, out): the upstream pin, with a reference
/// taken.
pub fn pin_connected_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, connected) = hr!(pin_state(cpu, args[0]));
    hr!(put32(cpu, args[1], 0));
    if !connected {
        return Some(VFW_E_NOT_CONNECTED);
    }
    let at = upstream_object(cpu, id).map_or(0, |p| super::pointer(cpu, p));
    cpu.bus.guest_write_32(args[1], at);
    Some(if at == 0 { E_OUTOFMEMORY } else { S_OK })
}

/// IPin::QueryPinInfo(this, info): its filter, with a reference taken,
/// its direction and its name.
pub fn pin_query_pin_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, filter) = hr!(owner(cpu, args[0]));
    let info = args[1];
    if info == 0 || !cpu.bus.guest_probe(info, 264, true) {
        return Some(E_POINTER);
    }
    // 0 once the program let go of the filter.
    let at = super::pointer(cpu, filter);
    cpu.bus.guest_write_32(info, at);
    cpu.bus.guest_write_32(info + 4, PINDIR_INPUT);
    write_wide(cpu, info + 8, PIN_NAME, 128);
    Some(S_OK)
}

/// IPin::ConnectionMediaType(this, out): the type of its connection to
/// the upstream pin, while they are connected.
pub fn pin_connection_media_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, connected) = hr!(pin_state(cpu, args[0]));
    let at = args[1];
    if at == 0 || !cpu.bus.guest_probe(at, filter::MEDIA_TYPE, true) {
        return Some(E_POINTER);
    }
    if connected {
        return Some(filter::shown_type(cpu, id, at));
    }
    cpu.bus.guest_fill(at, filter::MEDIA_TYPE, 0);
    Some(VFW_E_NOT_CONNECTED)
}

/// IPin::QueryDirection(this, out): an input pin.
pub fn pin_query_direction(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(put32(cpu, args[1], PINDIR_INPUT).map_or_else(|e| e, |_| S_OK))
}

/// IPin::QueryId(this, out): its name, in a block of the task heap.
pub fn pin_query_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    // Checked before the block is taken, which a failed write would lose.
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(E_POINTER);
    }
    let n = (PIN_NAME.len() as u32 + 1) * 2;
    let at = crate::win32::ole32::task_alloc(cpu, n);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    write_wide(cpu, at, PIN_NAME, PIN_NAME.len() + 1);
    Some(put32(cpu, args[1], at).map_or_else(|e| e, |_| S_OK))
}

// The pin's IOverlay.

// Windows 98 SE's renderer draws its pictures into its window too, and has
// no overlay (fixtures/probe-dshow-enum-filters, whose README lists where
// the results here differ).

/// A COLORKEY: its type, palette index, and lowest and highest colour.
const COLORKEY: usize = 16;
const CK_NOCOLORKEY: u32 = 0;
/// CK_INDEX and CK_RGB.
const CK_BOTH: u32 = 3;

/// Write the renderer's default colour key at `at`, with the type `kind`:
/// one of those that Windows 98 SE gave on a display with a palette, and
/// else the one it gave with 16 bits per pixel. With a palette it differs from
/// graph to graph there (fixtures/probe-dshow-enum-filters).
fn write_color_key(cpu: &mut Cpu, at: u32, kind: u32) -> Result<(), u32> {
    if at == 0 || !cpu.bus.guest_probe(at, COLORKEY, true) {
        return Err(E_POINTER);
    }
    let palette = crate::win32::gdi32::dc::device_depth(cpu) <= 8;
    let (index, color) = if palette {
        (0xFD, 0xFF_00FF)
    } else {
        (0, 0x10_0010)
    };
    crate::win32::user32::write_words(cpu, at, &[kind, index, color, color]);
    Ok(())
}

/// IOverlay::GetPalette(this, count, entries): none, also on a display with
/// a palette, where Windows 98 SE gives its 256 colours.
pub fn overlay_get_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(if args[1] == 0 || args[2] == 0 {
        E_POINTER
    } else {
        VFW_E_NO_PALETTE_AVAILABLE
    })
}

/// IOverlay::SetPalette(this, count, entries), which is for an overlay.
pub fn overlay_set_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(VFW_E_NOT_OVERLAY_CONNECTION)
}

/// IOverlay::GetDefaultColorKey(this, key).
pub fn overlay_get_default_color_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(write_color_key(cpu, args[1], CK_BOTH).map_or_else(|e| e, |_| S_OK))
}

/// IOverlay::GetColorKey(this, key): none is set. The key it writes is
/// the default one with the type for none.
pub fn overlay_get_color_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    let written = write_color_key(cpu, args[1], CK_NOCOLORKEY);
    Some(written.map_or_else(|e| e, |_| VFW_E_NO_COLOR_KEY_SET))
}

/// IOverlay::SetColorKey(this, key), which is for an overlay.
pub fn overlay_set_color_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(if args[1] == 0 {
        E_POINTER
    } else {
        VFW_E_NOT_OVERLAY_CONNECTION
    })
}

/// The graph `id`'s film: what of its picture shows, and where on the
/// screen, as RECTs.
fn position(cpu: &mut Cpu, id: u32) -> Option<[Rect; 2]> {
    let i = mci::graph_device(cpu, id)?;
    let own = mci::device(cpu, i).video.own;
    let [source, dest] =
        super::graph::video_rects(cpu, i).map(|[x, y, w, h]| Rect::new(x, y, x + w, y + h));
    let (x, y) = crate::win32::user32::user(cpu).client_origin(own);
    Some([source, dest.offset(x, y)])
}

/// IOverlay::GetVideoPosition(this, source, dest).
pub fn overlay_get_video_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    overlay_position(cpu, args[0], [args[1], args[2]], None)
}

/// IOverlay::GetClipList(this, source, dest, region): the position, and
/// what shows of the film's window, in a block of the task allocator.
pub fn overlay_get_clip_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    overlay_position(cpu, args[0], [args[1], args[2]], Some(args[3]))
}

/// GetVideoPosition, or with a place for a region GetClipList.
fn overlay_position(cpu: &mut Cpu, this: u32, to: [u32; 2], region: Option<u32>) -> Option<u32> {
    let (id, _, filter) = hr!(owner(cpu, this));
    let places = to.map(|at| (at, 16)).into_iter();
    for (at, size) in places.chain(region.map(|at| (at, 4))) {
        if at == 0 || !cpu.bus.guest_probe(at, size, true) {
            return Some(E_POINTER);
        }
    }
    hr!(graph_shown_by(cpu, filter));
    let Some(rects) = position(cpu, id) else {
        return Some(VFW_E_NOT_CONNECTED);
    };
    if let Some(out) = region {
        let own = mci::graph_device(cpu, id).map_or(0, |i| mci::device(cpu, i).video.own);
        let state = crate::win32::user32::user(cpu);
        let film = Region::from_rect(rects[1]);
        let shows = get_dc_visible_region(state, own).combine(&film, Op::And);
        let size = write_region_data(cpu, &shows, 0, 0);
        let block = crate::win32::ole32::task_alloc(cpu, size);
        cpu.bus.guest_write_32(out, block);
        if block == 0 {
            return Some(E_OUTOFMEMORY);
        }
        write_region_data(cpu, &shows, size, block);
    }
    for (at, r) in to.into_iter().zip(rects) {
        r.write(cpu, at);
    }
    Some(S_OK)
}

/// IOverlay::Advise(this, sink, interests): not written. Windows 98 SE
/// tells the sink the position, the clip and the palette before it returns.
pub fn overlay_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(if args[1] == 0 { E_POINTER } else { E_NOTIMPL })
}

/// IOverlay::Unadvise(this): no sink is advised, as Advise isn't there.
pub fn overlay_unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(owner(cpu, args[0]));
    Some(VFW_E_NO_ADVISE_SET)
}

/// IOverlay::GetWindowHandle(this, out): the film's window. The Windows
/// Media Player control shows its film by it: it turns AutoShow off, finds
/// the window here and shows it itself with SetWindowPos
/// (fixtures/probe-dshow-enum-filters). Windows' renderer keeps its window
/// when it leaves the graph; this one's goes with the graph's device.
pub fn overlay_get_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, filter) = hr!(owner(cpu, args[0]));
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    if !in_graph(cpu, id, filter) {
        return Some(VFW_E_NOT_CONNECTED);
    }
    let own = mci::graph_device(cpu, id).map_or(0, |i| mci::device(cpu, i).video.own);
    Some(put32(cpu, args[1], own).map_or_else(|e| e, |_| S_OK))
}

// The pins' enumerator.

fn pin_enum(cpu: &mut Cpu, this: u32) -> Result<(u32, &mut PinEnum), u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(Kind::PinEnum { e }) => Ok((id, e)),
        _ => Err(E_POINTER),
    }
}

/// IEnumPins::Next(this, count, pins, fetched): the pin, if it isn't
/// given yet, with a reference taken. S_FALSE when fewer than `count`
/// are given.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, pins, fetched] = args[..] else {
        return Some(super::E_INVALIDARG);
    };
    let (_, e) = hr!(pin_enum(cpu, this));
    if pins == 0 || (fetched == 0 && count != 1) {
        return Some(E_POINTER);
    }
    let (pin, n) = (e.pin, e.left().min(count));
    if n == 1 {
        // The array is checked before the reference is taken, which a
        // failed write would leave behind.
        if !cpu.bus.guest_probe(pins, 4, true) {
            return Some(E_POINTER);
        }
        let at = super::pointer(cpu, pin);
        if at == 0 {
            return Some(E_OUTOFMEMORY);
        }
        cpu.bus.guest_write_32(pins, at);
        hr!(pin_enum(cpu, this)).1.next = 1;
    }
    if fetched != 0 {
        hr!(put32(cpu, fetched, n));
    }
    Some(if n == count { S_OK } else { S_FALSE })
}

/// IEnumPins::Skip(this, count).
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, e) = hr!(pin_enum(cpu, args[0]));
    let left = e.left();
    e.next += args[1].min(left);
    Some(if args[1] <= left { S_OK } else { S_FALSE })
}

/// IEnumPins::Reset(this).
pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(pin_enum(cpu, args[0])).1.next = 0;
    Some(S_OK)
}

/// IEnumPins::Clone(this, out): an enumerator at the same place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, e) = hr!(pin_enum(cpu, args[0]));
    let copy = e.clone();
    hr!(put32(cpu, args[1], 0));
    super::hold(cpu, copy.pin);
    let id = super::add(cpu, Kind::PinEnum { e: copy });
    Some(super::give_new(cpu, id, &IID_IENUM_PINS, args[1]))
}

/// A pins' enumerator goes: it lets go of its pin.
pub fn enum_closed(cpu: &mut Cpu, pin: u32) {
    super::drop_ref(cpu, pin);
}

crate::state_fields!(Shown {
    filter,
    pin,
    upstream,
    decoder,
    cut
});

crate::state_fields!(Renderer { graph, pin });

crate::state_fields!(RendererPin { graph, filter });

crate::state_fields!(PinEnum { pin, next });
