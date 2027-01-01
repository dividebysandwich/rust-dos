//! QUARTZ.DLL's filter graph manager (CLSID_FilterGraph): IGraphBuilder
//! renders a file, and IMediaControl, IMediaEventEx, IMediaPosition,
//! IMediaSeeking, IVideoWindow, IBasicVideo and IBasicAudio play it, as
//! the graph a program builds with RenderFile plays on Windows: the
//! pictures in the video renderer's window, "ActiveMovie Window", and
//! the sound on the sound device.
//!
//! A rendered graph plays through an MPEGVideo device of its own
//! (winmm/mci/video.rs), the player MCI's MCIQTZ has on Windows too:
//! its window is the video renderer's, made hidden when the file is
//! rendered and shown when the graph runs, unless AutoShow is off.
//! IVideoWindow's owner makes it a child of the owner's window, as the
//! renderer's put_Owner does, and its position and style are the
//! window's own. Full-screen mode makes it a top-level window over the
//! whole screen until the mode ends. The play's end (`play_ended`)
//! queues EC_COMPLETE, which sets the graph's event and posts its
//! notification message.
//!
//! The graph's own filters aren't seen by the program. A program adds
//! filters of its own with AddFilter, and RenderFile connects the
//! movie's pictures to one of their input pins when one takes them, and
//! that filter's output pins to the others' (filter.rs): the device then
//! opens without a window and plays the sound. Reconnect connects the
//! decoder to the program's pin again. The other methods that connect or
//! list filters themselves return E_NOTIMPL, and so do IDispatch's, but
//! for GetTypeInfoCount, which counts no type information.
//! Positions are in milliseconds within, in 100-nanosecond units
//! (TIME_FORMAT_MEDIA_TIME) or video frames (TIME_FORMAT_FRAME) through
//! IMediaSeeking, and in seconds through IMediaPosition. The play's rate
//! is always 1.
//!
//! A multimedia stream's graph (stream.rs) plays through the stream
//! instead: IBasicAudio is the stream's default audio renderer,
//! IMediaControl runs and stops the stream, IMediaSeeking and
//! IMediaPosition query and seek the stream, and the stream's end queues
//! EC_COMPLETE, unless a file was rendered into the graph or the program
//! added filters to it. A graph without an audio renderer has no volume:
//! IBasicAudio returns E_NOTIMPL.

use super::filter::{self, VFW_E_CANNOT_CONNECT};
use super::{
    BAD_PATHNAME, E_ABORT, E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER,
    FILE_NOT_FOUND, Kind, S_FALSE, S_OK, TIME_FORMAT_FRAME, TIME_FORMAT_MEDIA_TIME,
    TIME_FORMAT_NONE, VFW_E_IN_FULLSCREEN_MODE, VFW_E_NO_PALETTE_AVAILABLE, VFW_E_NOT_CONNECTED,
    VFW_E_NOT_FOUND, VFW_E_NOT_STOPPED, VFW_E_UNKNOWN_FILE_TYPE, VFW_E_WRONG_STATE,
    VFW_S_PARTIAL_RENDER, VFW_S_STATE_INTERMEDIATE, VFW_S_VIDEO_NOT_RENDERED, get64, put32, put64,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com::Guid;
use crate::win32::thread::{self, Wait};
use crate::win32::user32;
use crate::win32::winmm::mci::{
    self, MCI_FROM, MCI_OPEN_ALIAS, MCI_OPEN_ELEMENT, MCI_OPEN_TYPE, MCI_PAUSE, MCI_PLAY, MCI_SEEK,
    MCI_STOP, MCI_TO, MCIERR_FILE_NOT_FOUND, MCIERR_INVALID_FILE, Parms, media::Media, video,
};
use std::sync::Arc;

/// IMediaControl's states.
use filter::{STATE_PAUSED, STATE_RUNNING, STATE_STOPPED};

/// The events: the play's end, and its ends by the user and by an
/// error, the three WaitForCompletion ends with.
pub const EC_COMPLETE: u32 = 0x01;
const EC_USERABORT: u32 = 0x02;
const EC_ERRORABORT: u32 = 0x03;
/// Full-screen mode ended without the program asking for it.
const EC_FULLSCREEN_LOST: u32 = 0x12;

/// IMediaEventEx's flag that stops the notifications.
const AM_MEDIAEVENT_NONOTIFY: u32 = 0x01;

/// IMediaSeeking's capabilities: seeking to a time, forward and back;
/// the current and stop positions and the duration.
const SEEKING_CAPS: u32 = 0x3F;

/// SetPositions' flags.
const AM_SEEKING_POSITIONING_MASK: u32 = 0x03;
const AM_SEEKING_ABSOLUTE: u32 = 0x01;
const AM_SEEKING_RELATIVE: u32 = 0x02;
const AM_SEEKING_INCREMENTAL: u32 = 0x03;
const AM_SEEKING_RETURN_TIME: u32 = 0x08;

/// OLE's TRUE and FALSE.
const OATRUE: u32 = 0xFFFF_FFFF;
const OAFALSE: u32 = 0;

const INFINITE: u32 = 0xFFFF_FFFF;

/// 100-nanosecond units a millisecond.
const UNITS_MS: i64 = 10_000;

/// GWL_STYLE and GWL_EXSTYLE, and the styles put_Owner changes.
const GWL_STYLE: u32 = 0xFFFF_FFF0;
const GWL_EXSTYLE: u32 = 0xFFFF_FFEC;
const WS_CHILD: u32 = 0x4000_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_MINIMIZE: u32 = 0x2000_0000;
const WS_MAXIMIZE: u32 = 0x0100_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;

/// The last of the frame's mouse messages.
const WM_NCMBUTTONDBLCLK: u32 = 0x00A9;

/// SetWindowPos' place on top, and its flags.
const HWND_TOP: u32 = 0;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;

/// ShowWindow's commands.
const SW_HIDE: u32 = 0;
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOWMINIMIZED: u32 = 2;
const SW_SHOWMAXIMIZED: u32 = 3;
const SW_SHOW: u32 = 5;

/// The W32 save-state version from which a filter graph keeps whether
/// IMediaSeeking is in TIME_FORMAT_FRAME (`Graph::frame_format`).
pub const FRAME_FORMAT_SAVED: u16 = 196;

/// The W32 save-state version from which a filter graph keeps when its
/// renderers are ready (`Graph::ready_at`).
pub const READY_SAVED: u16 = 222;

/// The W32 save-state version from which a filter graph keeps how many of
/// the program's filters joined it after RenderFile's (`Graph::newer`).
pub const NEWER_SAVED: u16 = 247;

/// How long after a stopped graph pauses or runs its renderers have the
/// first of what they show or play, in emulated microseconds. On Windows
/// 98 SE it took between 1 and 10 ms (fixtures/probe-dshow-run).
const GETS_READY: u64 = 5_000;

/// How long GetState calls a run, or a stop when ready, intermediate: more
/// than 40 ms and less than 500 there.
const SETTLES: u64 = 50_000;

/// A filter graph's state, in its `Kind::Graph`.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    /// The file it renders, or none.
    pub file: String,
    /// IMediaControl's state.
    pub state: u32,
    /// The events queued: their codes and two parameters.
    pub events: Vec<(u32, u32, u32)>,
    /// Its event, set while events are queued: the handle the program
    /// gets and the object.
    pub event: (u32, u32),
    /// SetNotifyWindow's window, message and data, and SetNotifyFlags'.
    pub notify: (u32, u32, u32),
    pub notify_flags: u32,
    /// IVideoWindow's settings that aren't the window's own: whether
    /// AutoShow is off, the message drain, the border colour, whether
    /// the background palette and the hidden cursor are asked for.
    pub manual_show: bool,
    pub drain: u32,
    pub border_color: u32,
    pub background_palette: bool,
    pub cursor_hidden: bool,
    /// While full-screen mode is on, what turning it off gives back.
    pub full_screen: Option<FullScreen>,
    /// Whether a wait (GetEvent, WaitForCompletion) took the play's
    /// EC_COMPLETE before the play's end could queue it.
    pub complete_taken: bool,
    /// The program's filters (filter.rs), the connection of the movie's
    /// pictures to one of them, and the one being made while RenderFile
    /// connects; whether RenderFile tried to connect, so that it opens
    /// its device when it runs again.
    pub filters: Vec<filter::Filter>,
    /// The connections it made between the program's filters as it
    /// rendered the outputs of the one that took the pictures.
    pub joints: Vec<filter::Joint>,
    pub link: Option<filter::Link>,
    pub connecting: Option<filter::Link>,
    pub connect_tried: bool,
    /// The number the next filter's made name has.
    pub name_index: u32,
    /// The reference clock (sample.rs, by its object), which the graph
    /// holds, and whether its filters were given it.
    pub clock: u32,
    pub clock_given: bool,
    /// The state the program's filters were moved to by the method that
    /// runs, which runs again after the calls.
    pub filters_state: Option<u32>,
    /// Since when the graph runs, in the clock's 100-nanosecond units,
    /// and how long it ran before it paused.
    pub start: i64,
    pub elapsed: i64,
    /// Whether CancelDefaultHandling(EC_COMPLETE) passes each renderer's
    /// EC_COMPLETE on, and how many renderers told it since the graph
    /// started.
    pub cancelled: bool,
    pub completes: u32,
    /// The threads waiting for an event of a graph whose pictures go to
    /// the program's filter (GetEvent, WaitForCompletion), each with when
    /// its wait times out.
    pub waits: Vec<(u32, Option<u64>)>,
    /// The video renderer the device shows the film through, as the
    /// program sees it (renderer.rs).
    pub shown: Since<{ super::renderer::SAVED }, super::renderer::Shown>,
    /// Whether IMediaSeeking uses TIME_FORMAT_FRAME rather than
    /// TIME_FORMAT_MEDIA_TIME.
    pub frame_format: Since<FRAME_FORMAT_SAVED, bool>,
    /// When the renderers are ready, in emulated microseconds, after a
    /// method that moved the graph from its stop (`moved`), or after a
    /// filter of the program's answered that it isn't ready (filter.rs
    /// `then`).
    pub ready_at: Since<READY_SAVED, u64>,
    /// When GetState no longer calls a run intermediate, which is later.
    pub settles_at: Since<READY_SAVED, u64>,
    /// Whether the graph has paused or run.
    pub started: Since<READY_SAVED, bool>,
    /// How many of `filters`, the last ones, the program has added since
    /// RenderFile put the renderer and the decoder in: EnumFilters gives
    /// them before those two (`filter::in_graph`).
    pub newer: Since<NEWER_SAVED, u32>,
    /// The splitter through which the graph plays the stream of a pin of
    /// the program's (render.rs), by its object, which it holds a
    /// reference on. 0 for none.
    pub source: Since<{ super::render::SAVED }, u32>,
    /// Whether that stream was rendered while the graph ran: it doesn't
    /// play until the graph has left that run.
    pub late: Since<{ super::render::SAVED }, bool>,
}

/// The renderer's window as it was before full-screen mode: its style,
/// the window it was a child of (0 for none), its place in that
/// window's client area (left, top, width, height), and the destination
/// rectangle (None for the client area). `on` once the window covers
/// the screen.
#[derive(Clone, Debug, Default)]
pub struct FullScreen {
    pub on: bool,
    pub style: u32,
    pub owner: u32,
    pub rect: [i32; 4],
    pub dest: Option<[i32; 4]>,
}

/// CoCreateInstance's CLSID_FilterGraph: a graph with nothing in it.
pub fn create(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    let id = new(cpu);
    super::give_new(cpu, id, iid, out)
}

/// A new graph with nothing in it, with one reference: its id. amstream
/// makes its multimedia stream's graph with it.
pub fn new(cpu: &mut Cpu) -> u32 {
    let id = super::add(
        cpu,
        Kind::Graph {
            g: Graph::default(),
        },
    );
    let event = super::new_event(cpu);
    if let Some(g) = graph(cpu, id) {
        g.event = event;
    }
    id
}

/// The graph `id` goes: its device closes, its event too, and its link
/// and clock are let go.
pub fn close(cpu: &mut Cpu, id: u32) {
    close_player(cpu, id);
    filter::forget(cpu, id);
    super::renderer::forget(cpu, id);
    let event = graph(cpu, id).map_or((0, 0), |g| std::mem::take(&mut g.event));
    super::free_event(cpu, event);
}

/// The device the graph `id` plays through closes, if it has one, and
/// full-screen mode ends with the renderer's window.
pub(super) fn close_player(cpu: &mut Cpu, id: u32) {
    if let Some(i) = mci::graph_device(cpu, id) {
        mci::close_device(cpu, i);
    }
    drop_mode(cpu, id);
}

/// Full-screen mode ends as the renderer's window goes, which hid the
/// mouse pointer. For a video window without an owner it shows again
/// (`show_pointer`). One with an owner shares its thread's cursor, which
/// stays hidden until a window with a class cursor under it sets one
/// (Windows 98 SE, cases O, P, Q and T of
/// fixtures/probe-dshow-full-screen).
fn drop_mode(cpu: &mut Cpu, id: u32) {
    let mode = graph(cpu, id).and_then(|g| g.full_screen.take());
    if mode.is_some_and(|s| s.on && s.owner == 0) {
        show_pointer(cpu);
    }
}

/// Full-screen mode, which hid the mouse pointer, ended: the pointer
/// shows again. On Windows 98 SE it is the arrow in some cases (D, E, AE
/// of fixtures/probe-dshow-full-screen) and another cursor in others (F,
/// G, M). Here it is the arrow, until a window under it sets another
/// cursor.
pub(super) fn show_pointer(cpu: &mut Cpu) {
    let arrow = user32::resource::system_cursor(cpu, user32::resource::IDC_ARROW);
    user32::cursor::set(cpu, arrow);
}

/// IUnknown::Release of the graph `id`'s last reference: the video
/// renderer's window is destroyed before the graph goes, as quartz's
/// renderer destroys it when the graph lets go of it. Destroying it
/// while it is active activates another window: on Windows 98 SE the
/// program's window is active again when Release returns, after
/// put_Owner(NULL) had made the renderer's window top-level and active
/// (fixtures/probe-show-maximized, dsprb.c). The device's close then
/// finds no window to post WM_CLOSE to.
///
/// The program's filters in the graph are told next (`filter::close`),
/// so a graph that has them loses its window too. The method runs again
/// after DestroyWindow, as `with_calls` runs one, and then finds the
/// window gone.
pub(super) fn release_last(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let window = mci::graph_device(cpu, id).map_or(0, |i| own(cpu, i));
    drop_mode(cpu, id);
    if window != 0
        && user32::user(cpu).is_window(window)
        && call(cpu, "DestroyWindow", &[window], &[]).is_err()
    {
        return video::make_call(cpu);
    }
    video::command_done(cpu);
    if filter::has_filters(cpu, id) {
        return filter::close(cpu, id);
    }
    Some(super::drop_ref(cpu, id))
}

pub(super) fn graph(cpu: &mut Cpu, id: u32) -> Option<&mut Graph> {
    match super::kind(cpu, id)? {
        Kind::Graph { g } => Some(g),
        _ => None,
    }
}

/// The graph `this` is an interface of.
pub(super) fn graph_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    if graph(cpu, id).is_some() {
        return Ok(id);
    }
    super::renderer::graph_shown_by(cpu, id)
}

/// The graph `this` is, and the device it plays through: E_NOINTERFACE
/// with no file rendered, as a graph without a renderer answers.
fn player(cpu: &mut Cpu, this: u32) -> Result<(u32, usize), u32> {
    let id = graph_of(cpu, this)?;
    let i = mci::graph_device(cpu, id).ok_or(E_NOINTERFACE)?;
    Ok((id, i))
}

/// The file the device `i` plays.
fn media(cpu: &mut Cpu, i: usize) -> Result<Arc<Media>, u32> {
    video::media(cpu, i).ok_or(E_FAIL)
}

/// The graph `this`, and the device that shows its pictures: for
/// IVideoWindow and IBasicVideo, which a file without pictures doesn't
/// have, nor one whose pictures go to the program's filter. They fail once
/// the renderer's pin is disconnected
/// (fixtures/probe-dshow-enum-filters).
fn renderer(cpu: &mut Cpu, this: u32) -> Result<(u32, usize, Arc<Media>), u32> {
    let (id, i) = player(cpu, this)?;
    let m = media(cpu, i)?;
    if m.frames == 0 || filter::linked(cpu, id) {
        return Err(E_NOINTERFACE);
    }
    if graph(cpu, id).is_some_and(|g| g.shown.cut.1) {
        return Err(VFW_E_NOT_CONNECTED);
    }
    Ok((id, i, m))
}

/// `renderer` for the methods of IVideoWindow that quartz refuses while
/// full-screen mode is on: all but those of that mode (Windows 98 SE,
/// case H of fixtures/probe-dshow-full-screen). IBasicVideo's work on, and
/// so do those of the renderer's own IVideoWindow
/// (fixtures/probe-dshow-enum-filters).
fn windowed(cpu: &mut Cpu, this: u32) -> Result<(u32, usize, Arc<Media>), u32> {
    let found = renderer(cpu, this)?;
    if full_screen(cpu, found.0).is_some() && !is_renderers(cpu, this) {
        return Err(VFW_E_IN_FULLSCREEN_MODE);
    }
    Ok(found)
}

/// Whether the interface `this` is the renderer filter's own: it has no
/// full-screen mode, which is the graph's.
fn is_renderers(cpu: &mut Cpu, this: u32) -> bool {
    let id = super::object_of(cpu, this).unwrap_or(0);
    matches!(super::kind(cpu, id), Some(Kind::Renderer { .. }))
}

/// The video renderer's window: the device's own.
fn own(cpu: &mut Cpu, i: usize) -> u32 {
    mci::device(cpu, i).video.own
}

/// Run a method that may call into USER32 (video.rs `made`): the call
/// is made and the method runs again.
pub(super) fn with_calls(
    cpu: &mut Cpu,
    f: impl FnOnce(&mut Cpu) -> Result<u32, u32>,
) -> Option<u32> {
    mci::with_calls(cpu, |cpu| Some(f(cpu).unwrap_or_else(|e| e)))
}

/// A USER32 call the method makes before it goes on, or `NEEDS_CALL`.
fn call(cpu: &mut Cpu, api: &str, args: &[u32], strings: &[(u32, &str)]) -> Result<u32, u32> {
    video::made(cpu, api, args, strings).ok_or(video::NEEDS_CALL)
}

/// Where the play is, in milliseconds, and where it stops.
fn positions(cpu: &mut Cpu, i: usize) -> (u32, u32) {
    (video::position_ms(cpu, i), mci::device(cpu, i).video.to)
}

/// An MCI command of the device `i`, as a method's result. It goes
/// through MCI's dispatch, as a program's command does, so that a play
/// wakes the multimedia thread, which draws its pictures and sees its
/// end (`play_ended`).
fn command(cpu: &mut Cpu, i: usize, msg: u32, flags: u32, from: u32, to: u32) -> Result<(), u32> {
    let mut p = Parms {
        from,
        to,
        ..Parms::default()
    };
    match mci::device_command(cpu, i, msg, flags, &mut p) {
        0 => Ok(()),
        video::NEEDS_CALL => Err(video::NEEDS_CALL),
        _ => Err(E_FAIL),
    }
}

// IGraphBuilder.

/// IGraphBuilder::RenderFile(this, file, play list). With filters of the
/// program's in the graph, the decoder connects to one of them first.
pub fn render_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, file) = (args[0], args[1]);
    if let Ok(id) = graph_of(cpu, this)
        && file != 0
        && graph(cpu, id).is_some_and(|g| !g.connect_tried && g.state == STATE_STOPPED)
        && filter::has_filters(cpu, id)
        && !filter::linked(cpu, id)
    {
        return filter::connect(cpu, id, file);
    }
    let done = with_calls(cpu, |cpu| render(cpu, this, file));
    if done.is_some()
        && let Ok(id) = graph_of(cpu, this)
        && let Some(g) = graph(cpu, id)
    {
        g.connect_tried = false;
    }
    done
}

/// IMediaControl::RenderFile(this, file): the same, with a BSTR.
pub fn control_render_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    render_file(cpu, &[args[0], args[1], 0])
}

/// Render the file named by the wide string at `file`: open a device of
/// the graph's for it, its window hidden. A file rendered before is let
/// go.
fn render(cpu: &mut Cpu, this: u32, file: u32) -> Result<u32, u32> {
    let id = graph_of(cpu, this)?;
    if file == 0 {
        return Err(E_POINTER);
    }
    if graph(cpu, id).is_some_and(|g| g.state != STATE_STOPPED) {
        return Err(VFW_E_NOT_STOPPED);
    }
    let path = crate::win32::dmusic::read_wide(cpu, file, 260);
    let done = render_path(cpu, id, path)?;
    // The renderer and the decoder are the filters added last now.
    if let Some(g) = graph(cpu, id) {
        *g.newer = 0;
    }
    Ok(done)
}

/// Render the file `path` for the graph `id`: open a device of the
/// graph's for it, without a window when its pictures go to a filter of
/// the program's, else with its window hidden.
pub(super) fn render_path(cpu: &mut Cpu, id: u32, path: String) -> Result<u32, u32> {
    // As Windows 98 SE does (fixtures/probe-mci-empty-element).
    if path.is_empty() {
        return Err(BAD_PATHNAME);
    }
    // The new renderer's window starts outside full-screen mode.
    close_player(cpu, id);
    // The stream of a pin that the graph played is let go as a file is: the
    // new device isn't its splitter's to close.
    let splitter = super::render::take_splitter(cpu, id);
    super::drop_ref(cpu, splitter);
    open_player(cpu, id, path, None)
}

/// Render what the graph `id` rendered last again: the stream of a pin of
/// the program's, or the file.
pub(super) fn render_again(cpu: &mut Cpu, id: u32) -> Result<u32, u32> {
    let path = graph(cpu, id).map_or_else(String::new, |g| g.file.clone());
    if super::render::source(cpu, id).is_some_and(|(_, _, name)| name == path) {
        return render_source(cpu, id);
    }
    render_path(cpu, id, path)
}

/// `render_path` for the stream of the program's pin that the graph's
/// splitter read (render.rs).
pub(super) fn render_source(cpu: &mut Cpu, id: u32) -> Result<u32, u32> {
    let (data, media, name) = super::render::source(cpu, id).ok_or(E_FAIL)?;
    close_player(cpu, id);
    open_player(cpu, id, name, Some((data, media)))
}

/// Open the graph `id`'s device for the file `path`, or for the bytes
/// `given` and what they hold, which have that name.
fn open_player(
    cpu: &mut Cpu,
    id: u32,
    path: String,
    given: Option<(Arc<Vec<u8>>, Arc<Media>)>,
) -> Result<u32, u32> {
    let mut p = Parms {
        open_type: "MPEGVideo".to_string(),
        element: path.clone(),
        given,
        alias: format!("DirectShow graph {id}"),
        windowless: filter::linked(cpu, id),
        ..Parms::default()
    };
    let flags = MCI_OPEN_TYPE | MCI_OPEN_ELEMENT | MCI_OPEN_ALIAS;
    match mci::open(cpu, flags, &mut p, false) {
        0 => {}
        video::NEEDS_CALL => return Err(video::NEEDS_CALL),
        MCIERR_FILE_NOT_FOUND => return Err(FILE_NOT_FOUND),
        MCIERR_INVALID_FILE => return Err(VFW_E_UNKNOWN_FILE_TYPE),
        _ => return Err(E_FAIL),
    }
    let i = mci::give_to_graph(cpu, p.ret, id).ok_or(E_FAIL)?;
    let media = video::media(cpu, i);
    let length = media.as_ref().map_or(0, |m| m.length_ms());
    // Windows 98 SE's answers for a file of which one part doesn't play
    // (fixtures/probe-dshow-render-pin).
    let done = match media {
        Some(m) if m.lacks_pictures => VFW_S_VIDEO_NOT_RENDERED,
        Some(m) if m.lacks_sound => VFW_S_PARTIAL_RENDER,
        _ => S_OK,
    };
    let manual = graph(cpu, id).is_some_and(|g| g.manual_show);
    let v = &mut mci::device(cpu, i).video;
    v.to = length;
    v.manual_show = manual;
    if let Some(g) = graph(cpu, id) {
        g.file = path;
        g.complete_taken = false;
        // frame_format resets so a subsequent audio-only file does not
        // inherit TIME_FORMAT_FRAME.
        *g.frame_format = false;
    }
    super::renderer::shown_again(cpu, id);
    Ok(done)
}

/// IDispatch::GetTypeInfoCount(this, out): no type information, which
/// is a count of 0 and S_OK.
pub fn get_type_info_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(put32(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

// IMediaControl.

/// The device the graph `id` plays through, for Run and Pause, or None for
/// one that only has the program's filters. A graph without any filter
/// answers E_NOINTERFACE and stays stopped (Windows 98 SE,
/// fixtures/probe-dshow-run).
fn graph_player(cpu: &mut Cpu, id: u32) -> Result<Option<usize>, u32> {
    let player = mci::graph_device(cpu, id);
    if player.is_none() && !filter::has_filters(cpu, id) {
        return Err(E_NOINTERFACE);
    }
    Ok(player)
}

/// The graph `id` moves to `state`, paused or running: what the method
/// answers. From a stop it is S_FALSE, as the renderers wait for what they
/// show and play first, and so is another move before they have it, which
/// doesn't make them start again. Once they do, a paused graph runs and a
/// running one pauses with S_OK, and GetState then has nothing to wait for
/// (Windows 98 SE, fixtures/probe-dshow-run). Flying Heroes plays its films
/// only when Run answers S_FALSE.
///
/// A film without sound that starts again answers S_FALSE too, but is
/// ready at once there. With sound that varied, and here it gets ready as
/// at the first start.
///
/// A graph that renders through the program's filters alone waits only for
/// those that answered S_FALSE as they paused or ran: S_OK means that all
/// filters completed the move (the DirectShow reference's
/// IMediaControl::Pause and Run, "Return value").
fn moved(cpu: &mut Cpu, id: u32, state: u32) -> u32 {
    let (stopped, started) = graph(cpu, id).map_or((false, false), |g| {
        let started = std::mem::replace(&mut *g.started, true);
        (g.state == STATE_STOPPED, started)
    });
    let own = stopped && own_renderer(cpu, id);
    if own {
        gets_ready(cpu, id);
    }
    set_state(cpu, id, state);
    if ready_later(cpu, id).is_none() {
        settled(cpu, id);
        return S_OK;
    }
    if own && started && !sound_renders(cpu, id) {
        settled(cpu, id);
    }
    S_FALSE
}

/// Whether the graph `id` has a renderer that isn't the program's: the
/// video renderer, unless the pictures go to the program's filter, or the
/// sound's.
fn own_renderer(cpu: &mut Cpu, id: u32) -> bool {
    mci::graph_device(cpu, id).is_some() && (!filter::linked(cpu, id) || sound_renders(cpu, id))
}

/// The renderers of the graph `id` start to get ready.
pub(super) fn gets_ready(cpu: &mut Cpu, id: u32) {
    let now = cpu.bus.clock.now_micros();
    if let Some(g) = graph(cpu, id) {
        *g.ready_at = now + GETS_READY;
        *g.settles_at = now + SETTLES;
    }
}

/// The move of the graph `id` to its state is over.
fn settled(cpu: &mut Cpu, id: u32) {
    if let Some(g) = graph(cpu, id) {
        *g.ready_at = 0;
        *g.settles_at = 0;
    }
}

/// When the renderers of the graph `id` are ready, in the clock's
/// microseconds, or None if they are.
fn ready_later(cpu: &mut Cpu, id: u32) -> Option<u64> {
    let now = cpu.bus.clock.now_micros();
    let at = *graph(cpu, id)?.ready_at;
    (at > now).then_some(at)
}

/// IMediaControl::Run(this): the play goes on from where it is, to the
/// stop position. One there already completes at once.
pub fn run(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if let Some(hr) = stream_control(cpu, this, STATE_RUNNING) {
        return Some(hr);
    }
    filters_first(cpu, this, STATE_RUNNING)?;
    let done = with_calls(cpu, |cpu| {
        let id = graph_of(cpu, this)?;
        let player = graph_player(cpu, id)?;
        if graph(cpu, id).is_some_and(|g| g.state == STATE_RUNNING) {
            return Ok(moved(cpu, id, STATE_RUNNING));
        }
        let Some(i) = player else {
            let answer = moved(cpu, id, STATE_RUNNING);
            if silent(cpu, id) {
                queue(cpu, id, EC_COMPLETE, S_OK, 0);
            }
            return Ok(answer);
        };
        let (pos, to) = positions(cpu, i);
        if pos >= to {
            let answer = moved(cpu, id, STATE_RUNNING);
            // The program's renderer tells its own end, after the
            // stream's; the sound's, already at its end, counts now, as
            // this Run counts the renderers again.
            if !filter::linked(cpu, id) {
                queue(cpu, id, EC_COMPLETE, S_OK, 0);
            } else if sound_renders(cpu, id) {
                complete(cpu, id, S_OK, 0);
            }
            return Ok(answer);
        }
        command(cpu, i, MCI_PLAY, MCI_FROM | MCI_TO, pos, to)?;
        Ok(moved(cpu, id, STATE_RUNNING))
    });
    filters_done(cpu, this, done)
}

/// Whether the graph `id` has a splitter whose sound goes nowhere, since
/// Reconnect connected the source's pin anew (`filter::reconnect`). On
/// Windows 98 SE its play is over at once, and it has no duration
/// (fixtures/probe-dshow-render-pin).
fn silent(cpu: &mut Cpu, id: u32) -> bool {
    mci::graph_device(cpu, id).is_none() && graph(cpu, id).is_some_and(|g| *g.source != 0)
}

/// IMediaControl's move of the graph `this` to `state`, when it is a
/// multimedia stream's graph (stream.rs) with no file rendered and no
/// filters of the program's: the graph runs the stream, so the stream
/// moves with it. None for another graph.
fn stream_control(cpu: &mut Cpu, this: u32, state: u32) -> Option<u32> {
    let id = graph_of(cpu, this).ok()?;
    let m = stream_of(cpu, id)?;
    Some(super::stream::control(cpu, m, state))
}

/// The multimedia stream (stream.rs) that the graph `id` runs: the one
/// whose graph it is, when no file was rendered into it and the program
/// added no filters to it. Such a graph's state is the stream's.
pub(super) fn stream_of(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let m = super::stream::of_graph(cpu, id)?;
    if mci::graph_device(cpu, id).is_some() || filter::has_filters(cpu, id) {
        return None;
    }
    Some(m)
}

/// The multimedia stream `m` that the graph `id` runs (`stream_of`)
/// moved to `state`, which the graph takes. Another graph's state stays,
/// as its file or its filters run it. A graph that starts to run with
/// its stream already at its end completes at once, as one whose device
/// is at its end does (`run`).
pub(super) fn stream_moved(cpu: &mut Cpu, id: u32, m: u32, state: u32) {
    if stream_of(cpu, id) != Some(m) {
        return;
    }
    let was = graph(cpu, id).map_or(STATE_STOPPED, |g| g.state);
    set_state(cpu, id, state);
    if state == STATE_RUNNING && was != STATE_RUNNING && super::stream::ended(cpu, m) {
        play_ended(cpu, id);
    }
}

/// The multimedia stream `m` that the graph `id` runs reached its end,
/// and so have the graph's renderers: EC_COMPLETE.
pub(super) fn stream_ended(cpu: &mut Cpu, id: u32, m: u32) {
    if stream_of(cpu, id) == Some(m) {
        play_ended(cpu, id);
    }
}

/// Before the graph `this` moves to `state`, its program's filters do
/// (filter.rs `change_state`): None while their calls are made, after
/// which the method runs again.
fn filters_first(cpu: &mut Cpu, this: u32, state: u32) -> Option<()> {
    let Ok(id) = graph_of(cpu, this) else {
        return Some(());
    };
    if graph(cpu, id).is_some_and(|g| g.state == state) {
        return Some(());
    }
    filter::change_state(cpu, id, state)
}

/// The method that moved the graph `this` is done with `done`: the
/// filters' move is forgotten.
fn filters_done(cpu: &mut Cpu, this: u32, done: Option<u32>) -> Option<u32> {
    if done.is_some()
        && let Ok(id) = graph_of(cpu, this)
        && let Some(g) = graph(cpu, id)
    {
        g.filters_state = None;
    }
    done
}

/// IMediaControl::Pause(this): the play stops where it is, its picture
/// shown.
pub fn pause(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if let Some(hr) = stream_control(cpu, this, STATE_PAUSED) {
        return Some(hr);
    }
    filters_first(cpu, this, STATE_PAUSED)?;
    let done = with_calls(cpu, |cpu| {
        let id = graph_of(cpu, this)?;
        let Some(i) = graph_player(cpu, id)? else {
            return Ok(moved(cpu, id, STATE_PAUSED));
        };
        if mci::device(cpu, i).video.started.is_some() {
            command(cpu, i, MCI_PAUSE, 0, 0, 0)?;
        } else {
            show(cpu, id, i)?;
            let (pos, _) = positions(cpu, i);
            command(cpu, i, MCI_SEEK, MCI_TO, 0, pos)?;
        }
        Ok(moved(cpu, id, STATE_PAUSED))
    });
    filters_done(cpu, this, done)
}

/// The video renderer's window shows, as it does when its graph pauses
/// or runs, unless AutoShow is off. A graph that plays sound alone has no
/// video renderer.
fn show(cpu: &mut Cpu, id: u32, i: usize) -> Result<(), u32> {
    let own = own(cpu, i);
    let manual = graph(cpu, id).is_some_and(|g| g.manual_show);
    let pictures = media(cpu, i).is_ok_and(|m| m.frames > 0);
    let state = user32::user(cpu);
    if pictures && !manual && state.is_window(own) && !state.is_visible(own) {
        call(cpu, "ShowWindow", &[own, user32::window::SW_SHOWNA], &[])?;
    }
    Ok(())
}

/// IMediaControl::Stop(this): the play stops where it is.
pub fn stop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if let Some(hr) = stream_control(cpu, this, STATE_STOPPED) {
        return Some(hr);
    }
    filters_first(cpu, this, STATE_STOPPED)?;
    let done = with_calls(cpu, |cpu| {
        let id = graph_of(cpu, this)?;
        if let Some(i) = mci::graph_device(cpu, id) {
            command(cpu, i, MCI_STOP, 0, 0, 0)?;
        }
        set_state(cpu, id, STATE_STOPPED);
        Ok(S_OK)
    });
    filters_done(cpu, this, done)
}

/// IMediaControl::StopWhenReady(this): paused, then stopped. It answers
/// S_FALSE while the pause isn't over, as Pause does (`moved`): for a
/// stopped graph, and for one that still gets ready.
pub fn stop_when_ready(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let stream = stream_of(cpu, id).is_some();
    let was = graph(cpu, id).map_or(STATE_STOPPED, |g| g.state);
    if !stream && let Err(hr) = graph_player(cpu, id) {
        return Some(hr);
    }
    let starts = was == STATE_STOPPED && own_renderer(cpu, id);
    let waits = starts || ready_later(cpu, id).is_some();
    let hr = stop(cpu, args)?;
    if hr != S_OK || !waits {
        return Some(hr);
    }
    gets_ready(cpu, id);
    Some(S_FALSE)
}

fn set_state(cpu: &mut Cpu, id: u32, state: u32) {
    if let Some(g) = graph(cpu, id) {
        g.state = state;
        if state != STATE_RUNNING {
            g.complete_taken = false;
            *g.late = false;
        }
        if state == STATE_STOPPED {
            settled(cpu, id);
        }
    }
}

/// IMediaControl::GetState(this, timeout, out): the state the graph is in
/// or moves to, with VFW_S_STATE_INTERMEDIATE until it is there. A pause is
/// over once the renderers are ready. A run and a stop when ready are
/// called intermediate for longer, and with a timeout too (Windows 98 SE,
/// fixtures/probe-dshow-run). With one, the thread waits for the renderers.
/// A timeout of 1 ms was enough for that there, so the wait, which is
/// `GETS_READY` at the most, lasts until they are ready.
pub fn get_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, timeout, out] = args else {
        return Some(E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    let now = cpu.bus.clock.now_micros();
    let (state, settles) = graph(cpu, id).map_or((STATE_STOPPED, 0), |g| (g.state, *g.settles_at));
    hr!(put32(cpu, out, state));
    let ready = ready_later(cpu, id);
    let answer = match state {
        STATE_PAUSED if ready.is_some() && timeout == 0 => VFW_S_STATE_INTERMEDIATE,
        STATE_PAUSED => S_OK,
        _ if settles > now => VFW_S_STATE_INTERMEDIATE,
        _ => S_OK,
    };
    if timeout == 0 || ready.is_none() {
        return Some(answer);
    }
    answer_at(cpu, ready, answer)
}

/// The running thread waits until `deadline`, or for good without one, and
/// its method then returns `result`.
fn answer_at(cpu: &mut Cpu, deadline: Option<u64>, result: u32) -> Option<u32> {
    cpu.set_eax(result);
    thread::block(
        cpu,
        Wait {
            deadline,
            timeout_result: result,
            ..Wait::default()
        },
    );
    None
}

// IMediaEventEx.

/// Queue the event `code`: the graph's event is set and its window
/// told, unless the notifications are off.
fn queue(cpu: &mut Cpu, id: u32, code: u32, p1: u32, p2: u32) {
    let Some(g) = graph(cpu, id) else {
        return;
    };
    g.events.push((code, p1, p2));
    if g.notify_flags & AM_MEDIAEVENT_NONOTIFY != 0 {
        return;
    }
    let (event, (hwnd, msg, data)) = (g.event.1, g.notify);
    super::set_event(cpu, event);
    if hwnd != 0 {
        user32::message::post_message(cpu, &[hwnd, msg, 0, data]);
    }
}

/// The play of the graph `id` reached its end (winmm/mci): EC_COMPLETE,
/// unless a wait has taken it already. When the pictures go to the
/// program's filter, the device is the sound's renderer, one of two.
pub fn play_ended(cpu: &mut Cpu, id: u32) {
    // What played to its end was ready.
    settled(cpu, id);
    if filter::linked(cpu, id) {
        if sound_renders(cpu, id) {
            complete(cpu, id, S_OK, 0);
        }
        return;
    }
    let Some(g) = graph(cpu, id) else {
        return;
    };
    if std::mem::take(&mut g.complete_taken) {
        return;
    }
    queue(cpu, id, EC_COMPLETE, S_OK, 0);
}

/// Whether the device of the graph `id` plays sound: whether it is a
/// renderer of a graph whose pictures go to the program's filter.
fn sound_renders(cpu: &mut Cpu, id: u32) -> bool {
    mci::graph_device(cpu, id)
        .and_then(|i| video::media(cpu, i))
        .is_some_and(|m| m.audio.is_some())
}

/// A renderer of the graph `id` reached its stream's end: EC_COMPLETE
/// when all have (Wine's filtergraph.c counts them), or each one's when
/// the program cancelled the default handling.
fn complete(cpu: &mut Cpu, id: u32, p1: u32, p2: u32) {
    let renderers = 1 + sound_renders(cpu, id) as u32;
    let Some(g) = graph(cpu, id) else {
        return;
    };
    if g.cancelled {
        queue(cpu, id, EC_COMPLETE, p1, p2);
        return;
    }
    g.completes += 1;
    if g.completes == renderers {
        queue(cpu, id, EC_COMPLETE, S_OK, 0);
    }
}

/// IMediaEventSink::Notify(this, code, param1, param2): an event of a
/// filter's. EC_COMPLETE counts the renderers, unless its default
/// handling is cancelled.
pub fn sink_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, code, p1, p2] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = hr!(graph_of(cpu, this));
    if code == EC_COMPLETE {
        complete(cpu, id, p1, p2);
    } else {
        queue(cpu, id, code, p1, p2);
    }
    Some(S_OK)
}

/// IMediaEvent::CancelDefaultHandling(this, code): EC_COMPLETE's is the
/// one the graph has.
pub fn cancel_default_handling(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    default_handling(cpu, args, true)
}

/// IMediaEvent::RestoreDefaultHandling(this, code).
pub fn restore_default_handling(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    default_handling(cpu, args, false)
}

fn default_handling(cpu: &mut Cpu, args: &[u32], cancelled: bool) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    if args[1] == EC_COMPLETE
        && let Some(g) = graph(cpu, id)
    {
        g.cancelled = cancelled;
    }
    Some(S_OK)
}

/// When the play of the graph `id` ends, in the clock's microseconds, if
/// it plays and nothing has taken its EC_COMPLETE.
fn ends_at(cpu: &mut Cpu, id: u32) -> Option<u64> {
    if graph(cpu, id)?.complete_taken {
        return None;
    }
    let i = mci::graph_device(cpu, id)?;
    video::end_at(mci::device(cpu, i))
}

/// IMediaEvent::GetEventHandle(this, out).
pub fn get_event_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let handle = graph(cpu, id).map_or(0, |g| g.event.0);
    Some(put32(cpu, args[1], handle).map_or_else(|e| e, |_| S_OK))
}

/// IMediaEvent::GetEvent(this, code, param1, param2, timeout): the
/// first event queued, or the play's EC_COMPLETE when it comes before
/// the timeout; E_ABORT after the timeout without one.
pub fn get_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let done = take_event(cpu, id, args);
    waited(cpu, id, done)
}

fn take_event(cpu: &mut Cpu, id: u32, args: &[u32]) -> Option<u32> {
    let [_, code, p1, p2, timeout] = args[..] else {
        return Some(E_INVALIDARG);
    };
    for at in [code, p1, p2] {
        if at == 0 || !cpu.bus.guest_probe(at, 4, true) {
            return Some(E_POINTER);
        }
    }
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    if !g.events.is_empty() {
        let (c, a, b) = g.events.remove(0);
        let (empty, event) = (g.events.is_empty(), g.event.1);
        if empty {
            super::reset_event(cpu, event);
        }
        if c == EC_COMPLETE {
            settled(cpu, id);
        }
        write3(cpu, [code, p1, p2], [c, a, b]);
        return Some(S_OK);
    }
    write3(cpu, [code, p1, p2], [0, 0, 0]);
    wait_for(cpu, id, timeout, |cpu| {
        write3(cpu, [code, p1, p2], [EC_COMPLETE, S_OK, 0]);
    })
}

fn write3(cpu: &mut Cpu, at: [u32; 3], values: [u32; 3]) {
    for (a, v) in at.into_iter().zip(values) {
        cpu.bus.guest_write_32(a, v);
    }
}

/// Wait up to `timeout` milliseconds for the play's end: when it comes
/// first, `took` writes EC_COMPLETE, the play's end won't queue it, and
/// the thread waits until then for S_OK; else it waits for the timeout,
/// for E_ABORT.
fn wait_for(cpu: &mut Cpu, id: u32, timeout: u32, took: impl FnOnce(&mut Cpu)) -> Option<u32> {
    if timeout == 0 {
        return Some(E_ABORT);
    }
    // A multimedia stream's graph has no device to say when its play
    // ends: the stream queues EC_COMPLETE at its end (`stream_ended`).
    if filter::linked(cpu, id) || stream_of(cpu, id).is_some() {
        return wait_event(cpu, id, timeout);
    }
    let now = cpu.bus.clock.now_micros();
    let limit = (timeout != INFINITE).then(|| now + timeout as u64 * 1000);
    let end = ends_at(cpu, id);
    let (deadline, result) = match end {
        Some(end) if limit.is_none_or(|l| end <= l) => {
            took(cpu);
            if let Some(g) = graph(cpu, id) {
                g.complete_taken = true;
            }
            (Some(end), S_OK)
        }
        _ => (limit, E_ABORT),
    };
    answer_at(cpu, deadline, result)
}

/// Wait up to `timeout` milliseconds for an event of the graph `id`,
/// whose pictures go to the program's filter, which tells their end: the
/// method runs again when one comes, and E_ABORT when none came in time.
fn wait_event(cpu: &mut Cpu, id: u32, timeout: u32) -> Option<u32> {
    let tid = user32::current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let g = graph(cpu, id)?;
    let deadline = match g.waits.iter().find(|w| w.0 == tid) {
        Some(w) => w.1,
        None => {
            let d = (timeout != INFINITE).then(|| now + timeout as u64 * 1000);
            g.waits.push((tid, d));
            d
        }
    };
    if deadline.is_some_and(|d| d <= now) {
        return Some(E_ABORT);
    }
    let event = g.event.1;
    cpu.set_eip(cpu.eip().wrapping_sub(crate::win32::TRAP_LEN));
    thread::block(
        cpu,
        Wait {
            objects: vec![event],
            deadline,
            ..Wait::default()
        },
    );
    None
}

/// A method that waits for the graph `id`'s events is done with `done`:
/// its thread's wait is forgotten.
fn waited(cpu: &mut Cpu, id: u32, done: Option<u32>) -> Option<u32> {
    if done.is_some() {
        let tid = user32::current_tid(cpu);
        if let Some(g) = graph(cpu, id) {
            g.waits.retain(|w| w.0 != tid);
        }
    }
    done
}

/// IMediaEvent::WaitForCompletion(this, timeout, code): until the play
/// ends, its EC_COMPLETE taken with the events before it. A graph whose
/// pictures go to the program's filter also ends with EC_USERABORT and
/// EC_ERRORABORT, and the other events are dropped while it waits.
pub fn wait_for_completion(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let done = wait_completion(cpu, id, args);
    if done == Some(S_OK) {
        // A run from the end completes before its renderers are ready.
        settled(cpu, id);
    }
    waited(cpu, id, done)
}

fn wait_completion(cpu: &mut Cpu, id: u32, args: &[u32]) -> Option<u32> {
    let [_, timeout, code] = args[..] else {
        return Some(E_INVALIDARG);
    };
    hr!(put32(cpu, code, 0));
    let linked = filter::linked(cpu, id);
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    if g.state != STATE_RUNNING || *g.late {
        return Some(VFW_E_WRONG_STATE);
    }
    if linked {
        let ends = [EC_COMPLETE, EC_USERABORT, EC_ERRORABORT];
        let found = g.events.iter().position(|e| ends.contains(&e.0));
        let taken = match found {
            Some(k) => g.events.drain(..=k).next_back().map(|e| e.0),
            None => {
                g.events.clear();
                None
            }
        };
        let (empty, event) = (g.events.is_empty(), g.event.1);
        if empty {
            super::reset_event(cpu, event);
        }
        if let Some(c) = taken {
            cpu.bus.guest_write_32(code, c);
            return Some(S_OK);
        }
        return wait_for(cpu, id, timeout, |_| {});
    }
    // The EC_USERABORT of a WM_CLOSE to the video window ends a wait too.
    // A call with no time to wait takes one event, and ends if that is
    // one that ends the play (Windows 98 SE, cases V and AC of
    // fixtures/probe-dshow-full-screen).
    let ends = |e: u32| matches!(e, EC_COMPLETE | EC_USERABORT);
    let end = g.events.iter().position(|e| ends(e.0));
    if timeout == 0 && end != Some(0) && !g.events.is_empty() {
        g.events.remove(0);
        let (empty, event) = (g.events.is_empty(), g.event.1);
        if empty {
            super::reset_event(cpu, event);
        }
        return Some(E_ABORT);
    }
    if let Some(k) = end {
        let end = g.events[k].0;
        g.events.drain(..=k);
        let (empty, event) = (g.events.is_empty(), g.event.1);
        if empty {
            super::reset_event(cpu, event);
        }
        cpu.bus.guest_write_32(code, end);
        return Some(S_OK);
    }
    wait_for(cpu, id, timeout, |cpu| {
        cpu.bus.guest_write_32(code, EC_COMPLETE)
    })
}

/// IMediaEventEx::SetNotifyWindow(this, window, message, data).
pub fn set_notify_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    if args[1] != 0 && !user32::user(cpu).is_window(args[1]) {
        return Some(E_INVALIDARG);
    }
    if let Some(g) = graph(cpu, id) {
        g.notify = (args[1], args[2], args[3]);
    }
    Some(S_OK)
}

/// IMediaEventEx::SetNotifyFlags(this, flags).
pub fn set_notify_flags(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    if args[1] & !AM_MEDIAEVENT_NONOTIFY != 0 {
        return Some(E_INVALIDARG);
    }
    let Some(g) = graph(cpu, id) else {
        return Some(E_POINTER);
    };
    g.notify_flags = args[1];
    let (queued, event) = (!g.events.is_empty(), g.event.1);
    if args[1] & AM_MEDIAEVENT_NONOTIFY != 0 {
        super::reset_event(cpu, event);
    } else if queued {
        super::set_event(cpu, event);
    }
    Some(S_OK)
}

/// IMediaEventEx::GetNotifyFlags(this, out).
pub fn get_notify_flags(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(graph_of(cpu, args[0]));
    let flags = graph(cpu, id).map_or(0, |g| g.notify_flags);
    Some(put32(cpu, args[1], flags).map_or_else(|e| e, |_| S_OK))
}

// Positions: IMediaPosition and IMediaSeeking.

/// Move the play of the graph `id` to `ms`: a running graph plays on
/// from there, another shows the picture there.
fn seek_to(cpu: &mut Cpu, id: u32, i: usize, ms: u32) -> Result<(), u32> {
    let length = media(cpu, i)?.length_ms();
    let ms = ms.min(length);
    let running = graph(cpu, id).is_some_and(|g| g.state == STATE_RUNNING);
    if let Some(g) = graph(cpu, id) {
        g.complete_taken = false;
        g.completes = 0;
    }
    let to = mci::device(cpu, i).video.to;
    filter::seeked(cpu, id, ms, to);
    if running && ms < to {
        command(cpu, i, MCI_PLAY, MCI_FROM | MCI_TO, ms, to)
    } else {
        command(cpu, i, MCI_SEEK, MCI_TO, 0, ms)?;
        if running {
            queue(cpu, id, EC_COMPLETE, S_OK, 0);
        }
        Ok(())
    }
}

/// The stop position of the graph's play: where a play ends.
fn set_stop(cpu: &mut Cpu, i: usize, ms: u32) -> Result<(), u32> {
    let length = media(cpu, i)?.length_ms();
    mci::device(cpu, i).video.to = ms.min(length);
    crate::win32::winmm::schedule(cpu);
    Ok(())
}

/// A double the program passed as two arguments.
fn arg_f64(lo: u32, hi: u32) -> f64 {
    f64::from_bits((hi as u64) << 32 | lo as u64)
}

/// Seconds (REFTIME) as milliseconds, 0 for less.
fn seconds_ms(s: f64) -> u32 {
    (s * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32
}

fn put_seconds(cpu: &mut Cpu, at: u32, ms: u32) -> Option<u32> {
    let s = ms as f64 / 1000.0;
    Some(put64(cpu, at, s.to_bits()).map_or_else(|e| e, |_| S_OK))
}

/// What a graph's IMediaSeeking / IMediaPosition operates on: its
/// rendered MCI device, or the multimedia stream whose graph it is.
enum Source {
    Device(usize),
    Stream(u32),
}

/// The graph `this` is, its playable source (MCI device or multimedia
/// stream) and its opened media. E_NOINTERFACE when neither has a file.
fn source(cpu: &mut Cpu, this: u32) -> Result<(u32, Source, Arc<Media>), u32> {
    let id = graph_of(cpu, this)?;
    if let Some(i) = mci::graph_device(cpu, id) {
        let m = media(cpu, i)?;
        return Ok((id, Source::Device(i), m));
    }
    if let Some(s) = stream_of(cpu, id)
        && let Some(m) = super::stream::stream_media(cpu, s)
    {
        return Ok((id, Source::Stream(s), m));
    }
    if silent(cpu, id) {
        return Err(E_NOTIMPL);
    }
    Err(E_NOINTERFACE)
}

fn is_frame_format(cpu: &mut Cpu, id: u32) -> bool {
    graph(cpu, id).is_some_and(|g| *g.frame_format)
}

fn format_supported(m: &Media, g: Guid) -> bool {
    g == TIME_FORMAT_MEDIA_TIME || (g == TIME_FORMAT_FRAME && m.frames > 0)
}

fn frame_to_100ns(m: &Media, f: u64) -> u64 {
    let (num, den) = (m.rate.0.max(1) as u128, m.rate.1.max(1) as u128);
    let t = (f as u128)
        .saturating_mul(den)
        .saturating_mul(10_000_000)
        .div_ceil(num);
    t.min(i64::MAX as u128) as u64
}

fn t100ns_to_frame(m: &Media, t: u64) -> u64 {
    let (num, den) = (m.rate.0.max(1) as u128, m.rate.1.max(1) as u128);
    let f = (t as u128).saturating_mul(num) / (den * 10_000_000);
    f.min(i64::MAX as u128) as u64
}

fn ms_to_frame(m: &Media, ms: u64) -> u64 {
    if ms >= m.length_ms() as u64 {
        m.frames as u64
    } else {
        m.frame_at(ms) as u64
    }
}

fn source_positions_ms(cpu: &mut Cpu, src: &Source, m: &Media) -> (u32, u32) {
    match *src {
        Source::Device(i) => positions(cpu, i),
        Source::Stream(s) => {
            let len = m.length_ms();
            let pos = if super::stream::ended(cpu, s) {
                len
            } else {
                (super::stream::current_time(cpu, s) / UNITS_MS as u64).min(len as u64) as u32
            };
            (pos, len)
        }
    }
}

fn source_positions_100ns(cpu: &mut Cpu, src: &Source, m: &Media) -> (u64, u64) {
    match *src {
        Source::Device(i) => {
            let (pos, to) = positions(cpu, i);
            (pos as u64 * UNITS_MS as u64, to as u64 * UNITS_MS as u64)
        }
        Source::Stream(s) => {
            let len = m.length_ms() as u64 * UNITS_MS as u64;
            let pos = if super::stream::ended(cpu, s) {
                len
            } else {
                super::stream::current_time(cpu, s).min(len)
            };
            (pos, len)
        }
    }
}

fn source_positions(cpu: &mut Cpu, id: u32, src: &Source, m: &Media) -> (u64, u64) {
    if is_frame_format(cpu, id) {
        match *src {
            Source::Device(i) => {
                let (pos, to) = positions(cpu, i);
                (ms_to_frame(m, pos as u64), ms_to_frame(m, to as u64))
            }
            Source::Stream(s) => {
                let len = m.length_ms() as u64 * UNITS_MS as u64;
                let pos = if super::stream::ended(cpu, s) {
                    m.frames as u64
                } else {
                    let t = super::stream::current_time(cpu, s);
                    if t >= len {
                        m.frames as u64
                    } else {
                        t100ns_to_frame(m, t).min(m.frames as u64)
                    }
                };
                (pos, m.frames as u64)
            }
        }
    } else {
        source_positions_100ns(cpu, src, m)
    }
}

/// IMediaPosition::get_Duration(this, out).
pub fn get_duration_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(source(cpu, args[0]));
    put_seconds(cpu, args[1], m.length_ms())
}

/// IMediaPosition::get_CurrentPosition(this, out).
pub fn get_current_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, src, m) = hr!(source(cpu, args[0]));
    let (pos, _) = source_positions_ms(cpu, &src, &m);
    put_seconds(cpu, args[1], pos)
}

/// IMediaPosition::put_CurrentPosition(this, seconds).
pub fn put_current_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, ms) = (args[0], seconds_ms(arg_f64(args[1], args[2])));
    with_calls(cpu, |cpu| {
        let (id, src, _) = source(cpu, this)?;
        match src {
            Source::Device(i) => seek_to(cpu, id, i, ms)?,
            Source::Stream(s) => super::stream::seek_to(cpu, s, ms as u64 * UNITS_MS as u64)?,
        }
        Ok(S_OK)
    })
}

/// IMediaPosition::get_StopTime(this, out).
pub fn get_stop_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, src, m) = hr!(source(cpu, args[0]));
    let (_, to) = source_positions_ms(cpu, &src, &m);
    put_seconds(cpu, args[1], to)
}

/// IMediaPosition::put_StopTime(this, seconds).
/// Note: custom stop positions are currently only tracked on MCI device
/// graphs; multimedia stream graphs always play to the stream's end.
pub fn put_stop_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, src, _) = hr!(source(cpu, args[0]));
    if let Source::Device(i) = src {
        hr!(set_stop(cpu, i, seconds_ms(arg_f64(args[1], args[2]))));
    }
    Some(S_OK)
}

/// IMediaPosition::get_PrerollTime(this, out): none.
pub fn get_zero_seconds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    put_seconds(cpu, args[1], 0)
}

/// IMediaPosition::put_Rate and IMediaSeeking::SetRate(this, rate):
/// only 1.
pub fn put_rate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(if arg_f64(args[1], args[2]) == 1.0 {
        S_OK
    } else {
        E_NOTIMPL
    })
}

/// IMediaPosition::get_Rate and IMediaSeeking::GetRate(this, out): 1.
pub fn get_rate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(put64(cpu, args[1], 1f64.to_bits()).map_or_else(|e| e, |_| S_OK))
}

/// IMediaPosition::CanSeekForward and CanSeekBackward(this, out).
pub fn can_seek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(put32(cpu, args[1], OATRUE).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::GetCapabilities(this, out).
pub fn get_capabilities(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(put32(cpu, args[1], SEEKING_CAPS).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::CheckCapabilities(this, caps): those of them the
/// graph has; S_FALSE for some, E_FAIL for none.
pub fn check_capabilities(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(E_POINTER);
    }
    let asked = cpu.bus.guest_read_32(args[1]);
    let has = asked & SEEKING_CAPS;
    cpu.bus.guest_write_32(args[1], has);
    Some(if has == asked {
        S_OK
    } else if has != 0 {
        S_FALSE
    } else {
        E_FAIL
    })
}

/// IMediaSeeking::IsFormatSupported(this, format): media time, and
/// frames when the media has video.
pub fn is_format_supported(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(source(cpu, args[0]));
    match Guid::read(cpu, args[1]) {
        Some(g) if format_supported(&m, g) => Some(S_OK),
        Some(_) => Some(S_FALSE),
        None => Some(E_POINTER),
    }
}

/// IMediaSeeking::QueryPreferredFormat(this, out): media time.
pub fn query_preferred_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(if TIME_FORMAT_MEDIA_TIME.write(cpu, args[1]) {
        S_OK
    } else {
        E_POINTER
    })
}

/// IMediaSeeking::GetTimeFormat(this, out).
pub fn get_time_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(source(cpu, args[0]));
    let fmt = if is_frame_format(cpu, id) {
        TIME_FORMAT_FRAME
    } else {
        TIME_FORMAT_MEDIA_TIME
    };
    Some(if fmt.write(cpu, args[1]) {
        S_OK
    } else {
        E_POINTER
    })
}

/// IMediaSeeking::IsUsingTimeFormat(this, format).
pub fn is_using_time_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(source(cpu, args[0]));
    let cur = if is_frame_format(cpu, id) {
        TIME_FORMAT_FRAME
    } else {
        TIME_FORMAT_MEDIA_TIME
    };
    match Guid::read(cpu, args[1]) {
        Some(g) if g == cur => Some(S_OK),
        Some(_) => Some(S_FALSE),
        None => Some(E_POINTER),
    }
}

/// IMediaSeeking::SetTimeFormat(this, format): media time, or frames
/// when the media has video. TIME_FORMAT_NONE succeeds as a no-op and
/// other unsupported formats return E_FAIL (fixtures/probe-dshow-seeking).
pub fn set_time_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, src, m) = hr!(source(cpu, args[0]));
    if matches!(src, Source::Device(_)) && graph(cpu, id).is_some_and(|g| g.state != STATE_STOPPED)
    {
        return Some(VFW_E_WRONG_STATE);
    }
    match Guid::read(cpu, args[1]) {
        Some(g) if g == TIME_FORMAT_MEDIA_TIME => {
            if let Some(gr) = graph(cpu, id) {
                *gr.frame_format = false;
            }
            Some(S_OK)
        }
        Some(g) if g == TIME_FORMAT_FRAME && m.frames > 0 => {
            if let Some(gr) = graph(cpu, id) {
                *gr.frame_format = true;
            }
            Some(S_OK)
        }
        Some(g) if g == TIME_FORMAT_NONE => Some(S_OK),
        Some(_) => Some(E_FAIL),
        None => Some(E_POINTER),
    }
}

/// IMediaSeeking::GetDuration(this, out).
pub fn get_duration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, m) = hr!(source(cpu, args[0]));
    let dur = if is_frame_format(cpu, id) {
        m.frames as u64
    } else {
        m.length_ms() as u64 * UNITS_MS as u64
    };
    Some(put64(cpu, args[1], dur).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::GetStopPosition(this, out).
pub fn get_stop_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, src, m) = hr!(source(cpu, args[0]));
    let (_, to) = source_positions(cpu, id, &src, &m);
    Some(put64(cpu, args[1], to).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::GetCurrentPosition(this, out).
pub fn get_current_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, src, m) = hr!(source(cpu, args[0]));
    let (pos, _) = source_positions(cpu, id, &src, &m);
    Some(put64(cpu, args[1], pos).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::GetPositions(this, current, stop): either may be NULL.
pub fn get_positions(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, src, m) = hr!(source(cpu, args[0]));
    let (pos, to) = source_positions(cpu, id, &src, &m);
    for (at, v) in [(args[1], pos), (args[2], to)] {
        if at != 0 {
            hr!(put64(cpu, at, v));
        }
    }
    Some(S_OK)
}

/// IMediaSeeking::GetAvailable(this, earliest, latest): all of it.
pub fn get_available(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, m) = hr!(source(cpu, args[0]));
    let latest = if is_frame_format(cpu, id) {
        m.frames as u64
    } else {
        m.length_ms() as u64 * UNITS_MS as u64
    };
    for (at, v) in [(args[1], 0u64), (args[2], latest)] {
        if at != 0 {
            hr!(put64(cpu, at, v));
        }
    }
    Some(S_OK)
}

/// IMediaSeeking::GetPreroll(this, out): none.
pub fn get_preroll(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(source(cpu, args[0]));
    Some(put64(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::ConvertTimeFormat(this, target, target format, source
/// (64 bits), source format): converts between TIME_FORMAT_MEDIA_TIME and
/// TIME_FORMAT_FRAME. A NULL format is the one the graph uses.
pub fn convert_time_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, target, to_format, lo, hi, from_format] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let (id, _, m) = hr!(source(cpu, this));
    let cur = if is_frame_format(cpu, id) {
        TIME_FORMAT_FRAME
    } else {
        TIME_FORMAT_MEDIA_TIME
    };
    let resolve = |cpu: &mut Cpu, ptr: u32| -> Result<Guid, u32> {
        if ptr == 0 {
            Ok(cur)
        } else {
            let g = Guid::read(cpu, ptr).ok_or(E_POINTER)?;
            if format_supported(&m, g) {
                Ok(g)
            } else {
                Err(E_INVALIDARG)
            }
        }
    };
    let to = hr!(resolve(cpu, to_format));
    let from = hr!(resolve(cpu, from_format));
    let value = ((hi as u64) << 32 | lo as u64) as i64;
    let out = if to == from {
        value as u64
    } else {
        let neg = value < 0;
        let mag = value.unsigned_abs();
        let converted = if from == TIME_FORMAT_MEDIA_TIME && to == TIME_FORMAT_FRAME {
            t100ns_to_frame(&m, mag)
        } else {
            frame_to_100ns(&m, mag)
        };
        if neg {
            (-(converted as i64)) as u64
        } else {
            converted
        }
    };
    Some(put64(cpu, target, out).map_or_else(|e| e, |_| S_OK))
}

/// IMediaSeeking::SetPositions(this, current, its flags, stop, its
/// flags): each absolute, relative to where it is, or (the stop)
/// relative to the new current position; with AM_SEEKING_ReturnTime
/// the resulting position is written back in TIME_FORMAT_MEDIA_TIME
/// (100-nanosecond units), regardless of the active time format
/// (fixtures/probe-dshow-seeking).
pub fn set_positions(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, current, current_flags, stop_at, stop_flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    with_calls(cpu, |cpu| {
        let (id, src, m) = source(cpu, this)?;
        let frames = is_frame_format(cpu, id);
        let (cur_units, stop_units) = source_positions(cpu, id, &src, &m);
        let to_ms = |v: i64| -> u32 {
            if frames {
                m.frames_to_ms(v.clamp(0, m.frames as i64) as u32)
            } else {
                (v / UNITS_MS).clamp(0, m.length_ms() as i64) as u32
            }
        };
        let to_100ns = |v: i64| -> u64 {
            let max_t = m.length_ms() as u64 * UNITS_MS as u64;
            if frames {
                frame_to_100ns(&m, v.clamp(0, m.frames as i64) as u64).min(max_t)
            } else {
                (v.max(0) as u64).min(max_t)
            }
        };
        let mut new_pos = None;
        match current_flags & AM_SEEKING_POSITIONING_MASK {
            AM_SEEKING_ABSOLUTE => {
                let v = get64(cpu, current)? as i64;
                if v < 0 {
                    return Err(E_INVALIDARG);
                }
                new_pos = Some(v);
            }
            AM_SEEKING_RELATIVE => {
                new_pos = Some((cur_units as i64).saturating_add(get64(cpu, current)? as i64))
            }
            0 => {}
            _ => return Err(E_INVALIDARG),
        }
        let clamped_pos = new_pos.map(|p| p.max(0));
        let base = clamped_pos.unwrap_or(cur_units as i64);
        let new_stop = match stop_flags & AM_SEEKING_POSITIONING_MASK {
            AM_SEEKING_ABSOLUTE => {
                let v = get64(cpu, stop_at)? as i64;
                if v < 0 {
                    return Err(E_INVALIDARG);
                }
                Some(v)
            }
            AM_SEEKING_RELATIVE => {
                Some((stop_units as i64).saturating_add(get64(cpu, stop_at)? as i64))
            }
            AM_SEEKING_INCREMENTAL => Some(base.saturating_add(get64(cpu, stop_at)? as i64)),
            _ => None,
        };
        // Custom stop positions are currently only tracked on MCI device graphs (#4385).
        if let (Some(s), Source::Device(i)) = (new_stop, &src) {
            set_stop(cpu, *i, to_ms(s))?;
        }
        if let Some(p) = clamped_pos {
            match src {
                Source::Device(i) => seek_to(cpu, id, i, to_ms(p))?,
                Source::Stream(s) => super::stream::seek_to(cpu, s, to_100ns(p))?,
            }
        }
        let (pos_100ns, to_100ns_out) = source_positions_100ns(cpu, &src, &m);
        if current_flags & AM_SEEKING_RETURN_TIME != 0 && new_pos.is_some() {
            put64(cpu, current, pos_100ns)?;
        }
        if stop_flags & AM_SEEKING_RETURN_TIME != 0 && new_stop.is_some() {
            put64(cpu, stop_at, to_100ns_out)?;
        }
        Ok(S_OK)
    })
}

// IVideoWindow.

/// The window's rectangle in its parent's client area: left, top,
/// width, height.
fn window_rect(cpu: &mut Cpu, hwnd: u32) -> [i32; 4] {
    user32::user(cpu).window(hwnd).map_or([0; 4], |w| {
        let r = w.rect;
        [r.left, r.top, r.width(), r.height()]
    })
}

fn put_window_rect(cpu: &mut Cpu, this: u32, f: impl Fn([i32; 4]) -> [i32; 4]) -> Option<u32> {
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        let [x, y, w, h] = f(window_rect(cpu, own));
        let args = [own, x as u32, y as u32, w as u32, h as u32, 1];
        call(cpu, "MoveWindow", &args, &[])?;
        Ok(S_OK)
    })
}

fn get_window_value(cpu: &mut Cpu, args: &[u32], k: usize) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let value = window_rect(cpu, own)[k];
    Some(put32(cpu, args[1], value as u32).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_Left, put_Top, put_Width, put_Height(this, value).
pub fn put_left(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = args[1] as i32;
    put_window_rect(cpu, args[0], |[_, y, w, h]| [v, y, w, h])
}

pub fn put_top(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = args[1] as i32;
    put_window_rect(cpu, args[0], |[x, _, w, h]| [x, v, w, h])
}

pub fn put_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = args[1] as i32;
    put_window_rect(cpu, args[0], |[x, y, _, h]| [x, y, v, h])
}

pub fn put_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = args[1] as i32;
    put_window_rect(cpu, args[0], |[x, y, w, _]| [x, y, w, v])
}

/// IVideoWindow::get_Left, get_Top, get_Width, get_Height(this, out).
pub fn get_left(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_window_value(cpu, args, 0)
}

pub fn get_top(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_window_value(cpu, args, 1)
}

pub fn get_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_window_value(cpu, args, 2)
}

pub fn get_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_window_value(cpu, args, 3)
}

/// IVideoWindow::SetWindowPosition(this, left, top, width, height).
pub fn set_window_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = [args[1], args[2], args[3], args[4]].map(|v| v as i32);
    put_window_rect(cpu, args[0], |_| r)
}

/// IVideoWindow::GetWindowPosition(this, left, top, width, height).
pub fn get_window_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let r = window_rect(cpu, own);
    put_rect(cpu, &args[1..5], r)
}

/// IVideoWindow::GetRestorePosition(this, left, top, width, height):
/// where the window is, since full-screen mode refuses the method.
pub fn get_restore_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_window_position(cpu, args)
}

/// Write the rectangle `r` to the four places `at`.
fn put_rect(cpu: &mut Cpu, at: &[u32], r: [i32; 4]) -> Option<u32> {
    for (at, v) in at.iter().zip(r) {
        hr!(put32(cpu, *at, v as u32));
    }
    Some(S_OK)
}

/// IVideoWindow::put_Caption(this, text).
pub fn put_caption(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, text) = (args[0], args[1]);
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        let text = crate::win32::dmusic::read_wide(cpu, text, 1024);
        call(cpu, "SetWindowTextA", &[own, 0], &[(1, &text)])?;
        Ok(S_OK)
    })
}

/// IVideoWindow::get_Caption(this, out): a new BSTR.
pub fn get_caption(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let text = user32::user(cpu)
        .window(own)
        .map(|w| String::from_utf8_lossy(&w.text).into_owned())
        .unwrap_or_default();
    let bstr = crate::win32::oleaut32::new_bstr(cpu, &text);
    if bstr == 0 {
        return Some(super::E_OUTOFMEMORY);
    }
    Some(put32(cpu, args[1], bstr).map_or_else(|e| e, |_| S_OK))
}

fn set_long(cpu: &mut Cpu, this: u32, index: u32, value: u32) -> Option<u32> {
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        call(cpu, "SetWindowLongA", &[own, index, value], &[])?;
        Ok(S_OK)
    })
}

/// IVideoWindow::put_WindowStyle and put_WindowStyleEx(this, style).
pub fn put_window_style(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_long(cpu, args[0], GWL_STYLE, args[1])
}

pub fn put_window_style_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_long(cpu, args[0], GWL_EXSTYLE, args[1])
}

/// IVideoWindow::get_WindowStyle and get_WindowStyleEx(this, out).
pub fn get_window_style(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let style = user32::user(cpu).window(own).map_or(0, |w| w.style);
    Some(put32(cpu, args[1], style).map_or_else(|e| e, |_| S_OK))
}

pub fn get_window_style_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let style = user32::user(cpu).window(own).map_or(0, |w| w.ex_style);
    Some(put32(cpu, args[1], style).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_AutoShow(this, on): whether running or pausing
/// the graph shows the window.
pub fn put_auto_show(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, i, _) = hr!(windowed(cpu, args[0]));
    let manual = args[1] == OAFALSE;
    if let Some(g) = graph(cpu, id) {
        g.manual_show = manual;
    }
    mci::device(cpu, i).video.manual_show = manual;
    Some(S_OK)
}

pub fn get_auto_show(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    let manual = graph(cpu, id).is_some_and(|g| g.manual_show);
    let value = if manual { OAFALSE } else { OATRUE };
    Some(put32(cpu, args[1], value).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_WindowState(this, SW_*).
pub fn put_window_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, cmd) = (args[0], args[1]);
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        call(cpu, "ShowWindow", &[own, cmd], &[])?;
        Ok(S_OK)
    })
}

/// IVideoWindow::get_WindowState(this, out): hidden, minimized,
/// maximized or shown.
pub fn get_window_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let state = user32::user(cpu);
    let style = state.window(own).map_or(0, |w| w.style);
    let value = if !state.is_visible(own) {
        SW_HIDE
    } else if style & WS_MINIMIZE != 0 {
        SW_SHOWMINIMIZED
    } else if style & WS_MAXIMIZE != 0 {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOWNORMAL
    };
    Some(put32(cpu, args[1], value).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_BackgroundPalette(this, on).
pub fn put_background_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    if let Some(g) = graph(cpu, id) {
        g.background_palette = args[1] != OAFALSE;
    }
    Some(S_OK)
}

pub fn get_background_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    let on = graph(cpu, id).is_some_and(|g| g.background_palette);
    Some(put32(cpu, args[1], if on { OATRUE } else { OAFALSE }).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_Visible(this, on).
pub fn put_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let cmd = if args[1] == OAFALSE { SW_HIDE } else { SW_SHOW };
    put_window_state(cpu, &[args[0], cmd])
}

pub fn get_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let on = user32::user(cpu).is_visible(own);
    Some(put32(cpu, args[1], if on { OATRUE } else { OAFALSE }).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_Owner(this, window): the video window becomes a
/// child of `window`, or with 0 a top-level window again, as the video
/// renderer's put_Owner makes it: WS_CHILD set or cleared, then the new
/// parent.
pub fn put_owner(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, owner) = (args[0], args[1]);
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        if owner != 0 && !user32::user(cpu).is_window(owner) {
            return Err(E_INVALIDARG);
        }
        let style = user32::user(cpu).window(own).map_or(0, |w| w.style);
        let style = if owner != 0 {
            (style | WS_CHILD) & !WS_POPUP
        } else {
            style & !WS_CHILD
        };
        call(cpu, "SetWindowLongA", &[own, GWL_STYLE, style], &[])?;
        call(cpu, "SetParent", &[own, owner], &[])?;
        Ok(S_OK)
    })
}

/// IVideoWindow::get_Owner(this, out): the window it is a child of.
pub fn get_owner(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(windowed(cpu, args[0]));
    let own = own(cpu, i);
    let state = user32::user(cpu);
    let owner = state
        .window(own)
        .filter(|w| w.style & WS_CHILD != 0)
        .map_or(0, |w| w.parent);
    Some(put32(cpu, args[1], owner).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_MessageDrain(this, window): the window that gets
/// the renderer's window's keyboard and mouse messages (`drained`).
pub fn put_message_drain(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    if let Some(g) = graph(cpu, id) {
        g.drain = args[1];
    }
    Some(S_OK)
}

/// Whether the message `args` that a renderer's window got goes to the
/// message drain of its graph `id`: the window posts these there and does
/// nothing with them itself, full-screen or not (Windows 98 SE, cases H,
/// I and J of fixtures/probe-dshow-full-screen). A message the program
/// sends with SendMessage stays with the window. The window is on the
/// program's thread here, where InSendMessage is false for such a
/// message, so only what DispatchMessageA delivers goes to the drain.
pub fn drained(cpu: &mut Cpu, id: u32, args: &[u32]) -> bool {
    use user32::message as m;
    let msg = args[1];
    let input = matches!(
        msg,
        m::WM_KEYDOWN..=m::WM_SYSDEADCHAR
            | m::WM_MOUSEMOVE..=m::WM_MBUTTONDBLCLK
            | m::WM_NCMOUSEMOVE..=WM_NCMBUTTONDBLCLK
    );
    let drain = graph(cpu, id).map_or(0, |g| g.drain);
    if !input || drain == 0 || !m::dispatching(cpu) {
        return false;
    }
    m::post_message(cpu, &[drain, msg, args[2], args[3]]);
    true
}

pub fn get_message_drain(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    let drain = graph(cpu, id).map_or(0, |g| g.drain);
    Some(put32(cpu, args[1], drain).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::put_BorderColor and get_BorderColor: kept.
pub fn put_border_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    if let Some(g) = graph(cpu, id) {
        g.border_color = args[1];
    }
    Some(S_OK)
}

pub fn get_border_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    let color = graph(cpu, id).map_or(0, |g| g.border_color);
    Some(put32(cpu, args[1], color).map_or_else(|e| e, |_| S_OK))
}

/// IVideoWindow::get_FullScreenMode(this, out): OATRUE while the window
/// covers the screen.
pub fn get_full_screen_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(renderer(cpu, args[0]));
    if is_renderers(cpu, args[0]) {
        return Some(E_NOTIMPL);
    }
    let on = full_screen(cpu, id).is_some();
    Some(put32(cpu, args[1], if on { OATRUE } else { OAFALSE }).map_or_else(|e| e, |_| S_OK))
}

/// What the graph `id` keeps while full-screen mode is on.
fn full_screen(cpu: &mut Cpu, id: u32) -> Option<FullScreen> {
    graph(cpu, id)?.full_screen.clone().filter(|s| s.on)
}

/// Whether the graph's video covers the screen in full-screen mode.
pub fn covers_screen(cpu: &mut Cpu, id: u32) -> bool {
    full_screen(cpu, id).is_some_and(|s| s.on)
}

/// The message drain of the graph whose renderer's window is `hwnd`,
/// when its video covers the screen, and whether that window had an owner
/// before; None otherwise.
pub fn covering_drain(cpu: &mut Cpu, hwnd: u32) -> Option<(u32, bool)> {
    let ours = |o: &super::Object| match &o.kind {
        Kind::Graph { g } => {
            let mode = g.full_screen.as_ref().filter(|s| s.on && g.drain != 0)?;
            Some((o.id, (g.drain, mode.owner != 0)))
        }
        _ => None,
    };
    let covering: Vec<_> = super::state(cpu).objects.iter().filter_map(ours).collect();
    covering
        .into_iter()
        .find(|&(id, _)| mci::graph_device(cpu, id).is_some_and(|i| own(cpu, i) == hwnd))
        .map(|(_, drain)| drain)
}

/// IVideoWindow::put_FullScreenMode(this, on): the renderer's window
/// covers the screen, a top-level WS_POPUP window at its top left corner
/// with the display mode's size, and the picture is as large as it fits
/// there in its own shape. The window shows at once, whatever AutoShow and
/// put_Visible asked for, before the graph runs, and is active in the
/// foreground: the keyboard's messages reach the program through the
/// message drain (`drained`). The mouse pointer is hidden, and stays so
/// when the mouse moves. Turning the mode off gives the window back its
/// style, owner, place and destination rectangle, leaves it shown, and
/// shows the pointer. It also ends when another window is activated
/// (`mode_lost`). So Windows 98 SE does it
/// (fixtures/probe-dshow-full-screen). S_FALSE when the mode is already
/// as asked.
///
/// SetParent activates a top-level window it moves, so the window leaves
/// its owner while it is still a child, and comes back to it once it is
/// a child again. A window without an owner keeps its parent, the
/// desktop.
pub fn put_full_screen_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, on) = (args[0], args[1] != OAFALSE);
    with_calls(cpu, |cpu| {
        let (id, i, m) = renderer(cpu, this)?;
        if is_renderers(cpu, this) {
            return Ok(E_NOTIMPL);
        }
        let own = own(cpu, i);
        // Kept by the first run of the method; it is `on` once the
        // calls that make the window full-screen are made.
        let saved = graph(cpu, id).and_then(|g| g.full_screen.clone());
        let window = user32::user(cpu).window(own).map(|w| (w.style, w.parent));
        let (style, parent) = window.unwrap_or_default();
        let shown = style & WS_VISIBLE;
        if on {
            match saved {
                Some(s) if s.on => return Ok(S_FALSE),
                Some(_) => {}
                None => {
                    let s = FullScreen {
                        on: false,
                        style,
                        owner: if style & WS_CHILD != 0 { parent } else { 0 },
                        rect: window_rect(cpu, own),
                        dest: mci::device(cpu, i).video.dest,
                    };
                    if let Some(g) = graph(cpu, id) {
                        g.full_screen = Some(s);
                    }
                }
            }
            let (w, h) = user32::sysparams::screen_size(cpu);
            if style & WS_CHILD != 0 {
                call(cpu, "SetParent", &[own, 0], &[])?;
            }
            let style = WS_POPUP | WS_CLIPSIBLINGS | shown;
            call(cpu, "SetWindowLongA", &[own, GWL_STYLE, style], &[])?;
            let args = [own, HWND_TOP, 0, 0, w as u32, h as u32, SWP_SHOWWINDOW];
            call(cpu, "SetWindowPos", &args, &[])?;
            call(cpu, "SetForegroundWindow", &[own], &[])?;
            let video = &mut mci::device(cpu, i).video;
            video.dest = Some(fitted((w, h), (m.width, m.height)));
            video.drawn = None;
            if let Some(s) = graph(cpu, id).and_then(|g| g.full_screen.as_mut()) {
                s.on = true;
            }
            user32::cursor::set(cpu, 0);
        } else {
            let Some(s) = saved else {
                return Ok(S_FALSE);
            };
            give_back(cpu, (id, i), own, &s)?;
        }
        Ok(S_OK)
    })
}

/// The largest rectangle with the shape of a `film` in the middle of a
/// `screen`: left, top, width and height.
fn fitted(screen: (i32, i32), film: (u32, u32)) -> [i32; 4] {
    let (w, h) = (i64::from(screen.0), i64::from(screen.1));
    let (fw, fh) = (i64::from(film.0).max(1), i64::from(film.1).max(1));
    let (dw, dh) = if w * fh <= h * fw {
        (w, w * fh / fw)
    } else {
        (h * fw / fh, h)
    };
    [(w - dw) / 2, (h - dh) / 2, dw, dh].map(|v| v as i32)
}

/// Full-screen mode ends: the renderer's window `own` of the graph and
/// device `from` gets back what `s` kept.
fn give_back(cpu: &mut Cpu, from: (u32, usize), own: u32, s: &FullScreen) -> Result<(), u32> {
    let style = user32::user(cpu).window(own).map_or(0, |w| w.style);
    let style = (s.style & !WS_VISIBLE) | (style & WS_VISIBLE);
    call(cpu, "SetWindowLongA", &[own, GWL_STYLE, style], &[])?;
    if s.owner != 0 {
        call(cpu, "SetParent", &[own, s.owner], &[])?;
    }
    let [x, y, w, h] = s.rect.map(|v| v as u32);
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    call(cpu, "SetWindowPos", &[own, 0, x, y, w, h, flags], &[])?;
    let (id, i) = from;
    mci::device(cpu, i).video.dest = s.dest;
    if let Some(g) = graph(cpu, id) {
        g.full_screen = None;
    }
    // As in `drop_mode`: with an owner the pointer stays hidden until the
    // window under it sets a cursor, as the film's own does at once
    // (cases K, N, R and AI). Which cursor it is varies on Windows
    // (`show_pointer`).
    if s.owner == 0 || user32::input::under_cursor(user32::user(cpu)) == own {
        show_pointer(cpu);
    }
    Ok(())
}

/// Another window was activated while the film of the graph `id` covered
/// the screen: full-screen mode ends, and EC_FULLSCREEN_LOST tells the
/// program (Windows 98 SE, case W of fixtures/probe-dshow-full-screen).
pub fn mode_lost(cpu: &mut Cpu, id: u32) -> Option<u32> {
    with_calls(cpu, |cpu| {
        let mode = full_screen(cpu, id);
        if let (Some(s), Some(i)) = (mode, mci::graph_device(cpu, id)) {
            let own = own(cpu, i);
            give_back(cpu, (id, i), own, &s)?;
            queue(cpu, id, EC_FULLSCREEN_LOST, 0, 0);
        }
        Ok(0)
    })
}

/// WM_CLOSE came to the renderer's window of the graph `id`, such as
/// Alt+F4's: the window stays, the graph goes on, and EC_USERABORT tells
/// the program. Full-screen mode ends, with EC_FULLSCREEN_LOST too;
/// otherwise the window is hidden. So Windows 98 SE does it (cases L to N,
/// X and Y of fixtures/probe-dshow-full-screen).
pub fn close_asked(cpu: &mut Cpu, id: u32) -> Option<u32> {
    with_calls(cpu, |cpu| {
        let Some(i) = mci::graph_device(cpu, id) else {
            return Ok(0);
        };
        let own = own(cpu, i);
        let covered = full_screen(cpu, id);
        if let Some(s) = &covered {
            give_back(cpu, (id, i), own, s)?;
        } else {
            call(cpu, "ShowWindow", &[own, SW_HIDE], &[])?;
        }
        queue(cpu, id, EC_USERABORT, 0, 0);
        if covered.is_some() {
            queue(cpu, id, EC_FULLSCREEN_LOST, 0, 0);
        }
        Ok(0)
    })
}

/// IVideoWindow::SetWindowForeground(this, focus).
pub fn set_window_foreground(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    with_calls(cpu, |cpu| {
        let (_, i, _) = windowed(cpu, this)?;
        let own = own(cpu, i);
        call(cpu, "SetForegroundWindow", &[own], &[])?;
        Ok(S_OK)
    })
}

/// IVideoWindow::NotifyOwnerMessage(this, window, message, wparam,
/// lparam): the renderer has nothing to do with the owner's palette and
/// display changes.
pub fn notify_owner_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(windowed(cpu, args[0]));
    Some(S_OK)
}

/// IVideoWindow::GetMinIdealImageSize and GetMaxIdealImageSize(this,
/// width, height): the picture's own size.
pub fn get_ideal_image_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(windowed(cpu, args[0]));
    put_size(cpu, args, &m)
}

/// Write the size of the pictures of `m` to the places of `args` after
/// the interface: width, height.
fn put_size(cpu: &mut Cpu, args: &[u32], m: &Media) -> Option<u32> {
    hr!(put32(cpu, args[1], m.width));
    hr!(put32(cpu, args[2], m.height));
    Some(S_OK)
}

/// IVideoWindow::HideCursor and IsCursorHidden: kept.
pub fn hide_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    if let Some(g) = graph(cpu, id) {
        g.cursor_hidden = args[1] != OAFALSE;
    }
    Some(S_OK)
}

pub fn is_cursor_hidden(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _, _) = hr!(windowed(cpu, args[0]));
    let on = graph(cpu, id).is_some_and(|g| g.cursor_hidden);
    Some(put32(cpu, args[1], if on { OATRUE } else { OAFALSE }).map_or_else(|e| e, |_| S_OK))
}

// IBasicVideo.

/// IBasicVideo::get_AvgTimePerFrame(this, out): seconds.
pub fn get_avg_time_per_frame(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(renderer(cpu, args[0]));
    let (num, den) = m.rate;
    let s = den as f64 / num.max(1) as f64;
    Some(put64(cpu, args[1], s.to_bits()).map_or_else(|e| e, |_| S_OK))
}

/// IBasicVideo::get_BitRate(this, out): the pictures' bits a second.
pub fn get_bit_rate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(renderer(cpu, args[0]));
    let rate = (m.video_bytes() as u64 * 8 * 1000 / m.length_ms().max(1) as u64) as u32;
    Some(put32(cpu, args[1], rate).map_or_else(|e| e, |_| S_OK))
}

/// IBasicVideo::get_BitErrorRate(this, out): none.
pub fn get_bit_error_rate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(renderer(cpu, args[0]));
    Some(put32(cpu, args[1], 0).map_or_else(|e| e, |_| S_OK))
}

/// IBasicVideo::get_VideoWidth and get_VideoHeight(this, out).
pub fn get_video_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(renderer(cpu, args[0]));
    Some(put32(cpu, args[1], m.width).map_or_else(|e| e, |_| S_OK))
}

pub fn get_video_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(renderer(cpu, args[0]));
    Some(put32(cpu, args[1], m.height).map_or_else(|e| e, |_| S_OK))
}

/// IBasicVideo::GetVideoSize(this, width, height). Full-screen mode
/// doesn't refuse it, as it does GetMinIdealImageSize.
pub fn get_video_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, m) = hr!(renderer(cpu, args[0]));
    put_size(cpu, args, &m)
}

/// The source rectangle (`source`) or the destination one: left, top,
/// width, height. The destination is the window's client area unless
/// one was set.
fn video_rect(cpu: &mut Cpu, i: usize, source: bool) -> [i32; 4] {
    let v = &mci::device(cpu, i).video;
    if source {
        return v.source;
    }
    if let Some(d) = v.dest {
        return d;
    }
    let own = v.hwnd;
    user32::user(cpu)
        .window(own)
        .map_or([0; 4], |w| [0, 0, w.client.width(), w.client.height()])
}

/// The source and the destination rectangle of the device `i`.
pub(super) fn video_rects(cpu: &mut Cpu, i: usize) -> [[i32; 4]; 2] {
    [true, false].map(|source| video_rect(cpu, i, source))
}

/// Set a rectangle of the graph `this`: the source must be inside the
/// picture, and neither may be empty.
fn set_video_rect(
    cpu: &mut Cpu,
    this: u32,
    source: bool,
    f: impl Fn([i32; 4]) -> [i32; 4],
) -> Option<u32> {
    let (_, i, m) = hr!(renderer(cpu, this));
    let r = f(video_rect(cpu, i, source));
    let [x, y, w, h] = r;
    if w <= 0 || h <= 0 {
        return Some(E_INVALIDARG);
    }
    if source && (x < 0 || y < 0 || x + w > m.width as i32 || y + h > m.height as i32) {
        return Some(E_INVALIDARG);
    }
    let v = &mut mci::device(cpu, i).video;
    if source {
        v.source = r;
    } else {
        v.dest = Some(r);
    }
    v.drawn = None;
    Some(S_OK)
}

fn get_video_value(cpu: &mut Cpu, args: &[u32], source: bool, k: usize) -> Option<u32> {
    let (_, i, _) = hr!(renderer(cpu, args[0]));
    let value = video_rect(cpu, i, source)[k];
    Some(put32(cpu, args[1], value as u32).map_or_else(|e| e, |_| S_OK))
}

/// IBasicVideo's put_Source* and put_Destination*(this, value), and
/// their get_*(this, out): one side of a rectangle each.
macro_rules! rect_value {
    ($put:ident, $get:ident, $source:expr, $k:expr) => {
        pub fn $put(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
            let v = args[1] as i32;
            set_video_rect(cpu, args[0], $source, |mut r| {
                r[$k] = v;
                r
            })
        }

        pub fn $get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
            get_video_value(cpu, args, $source, $k)
        }
    };
}

rect_value!(put_source_left, get_source_left, true, 0);
rect_value!(put_source_top, get_source_top, true, 1);
rect_value!(put_source_width, get_source_width, true, 2);
rect_value!(put_source_height, get_source_height, true, 3);
rect_value!(put_dest_left, get_dest_left, false, 0);
rect_value!(put_dest_top, get_dest_top, false, 1);
rect_value!(put_dest_width, get_dest_width, false, 2);
rect_value!(put_dest_height, get_dest_height, false, 3);

/// IBasicVideo::SetSourcePosition and SetDestinationPosition(this,
/// left, top, width, height).
pub fn set_source_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = [args[1], args[2], args[3], args[4]].map(|v| v as i32);
    set_video_rect(cpu, args[0], true, |_| r)
}

pub fn set_dest_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = [args[1], args[2], args[3], args[4]].map(|v| v as i32);
    set_video_rect(cpu, args[0], false, |_| r)
}

fn get_video_position(cpu: &mut Cpu, args: &[u32], source: bool) -> Option<u32> {
    let (_, i, _) = hr!(renderer(cpu, args[0]));
    let r = video_rect(cpu, i, source);
    for (at, v) in args[1..5].iter().zip(r) {
        hr!(put32(cpu, *at, v as u32));
    }
    Some(S_OK)
}

/// IBasicVideo::GetSourcePosition and GetDestinationPosition(this,
/// left, top, width, height).
pub fn get_source_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_video_position(cpu, args, true)
}

pub fn get_dest_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_video_position(cpu, args, false)
}

/// IBasicVideo::SetDefaultSourcePosition(this): the whole picture.
pub fn set_default_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, m) = hr!(renderer(cpu, args[0]));
    let v = &mut mci::device(cpu, i).video;
    v.source = [0, 0, m.width as i32, m.height as i32];
    v.drawn = None;
    Some(S_OK)
}

/// IBasicVideo::SetDefaultDestinationPosition(this): the client area.
pub fn set_default_dest(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(renderer(cpu, args[0]));
    let v = &mut mci::device(cpu, i).video;
    v.dest = None;
    v.drawn = None;
    Some(S_OK)
}

/// IBasicVideo::IsUsingDefaultSource(this): S_OK or S_FALSE.
pub fn is_using_default_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, m) = hr!(renderer(cpu, args[0]));
    let whole = [0, 0, m.width as i32, m.height as i32];
    Some(if mci::device(cpu, i).video.source == whole {
        S_OK
    } else {
        S_FALSE
    })
}

/// IBasicVideo::IsUsingDefaultDestination(this).
pub fn is_using_default_dest(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, i, _) = hr!(renderer(cpu, args[0]));
    Some(if mci::device(cpu, i).video.dest.is_none() {
        S_OK
    } else {
        S_FALSE
    })
}

/// IBasicVideo::GetVideoPaletteEntries: the pictures are never of a
/// palette's colours here (24-bit DIBs).
pub fn get_video_palette_entries(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(renderer(cpu, args[0]));
    Some(VFW_E_NO_PALETTE_AVAILABLE)
}

/// IBasicVideo::GetCurrentImage(this, size, image): the picture the
/// play is at, as a BITMAPINFOHEADER and a 24-bit bottom-up DIB. With a
/// NULL image, the size it needs.
pub fn get_current_image(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, size_at, image] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let (_, i, m) = hr!(renderer(cpu, this));
    let (w, h) = (m.width as i32, m.height as i32);
    let stride = crate::win32::gdi32::surface::dib_stride(w, 24);
    let need = 40 + stride as u32 * h as u32;
    if size_at == 0 || !cpu.bus.guest_probe(size_at, 4, true) {
        return Some(E_POINTER);
    }
    if image == 0 {
        cpu.bus.guest_write_32(size_at, need);
        return Some(S_OK);
    }
    if cpu.bus.guest_read_32(size_at) < need || !cpu.bus.guest_probe(image, need as usize, true) {
        return Some(E_OUTOFMEMORY_IMAGE);
    }
    let (pos, _) = positions(cpu, i);
    let n = m.frame_at(pos as u64);
    let rows = {
        let v = &mut mci::device(cpu, i).video;
        match v.pictures.rows(&m, n, stride) {
            Some(r) => r,
            None => return Some(E_FAIL),
        }
    };
    let mut out = Vec::with_capacity(need as usize);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(stride as u32 * h as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for row in rows.chunks_exact(stride).rev() {
        out.extend_from_slice(row);
    }
    cpu.bus.guest_write_bytes(image, &out);
    cpu.bus.guest_write_32(size_at, need);
    Some(S_OK)
}

/// GetCurrentImage's error for a buffer too small: E_OUTOFMEMORY.
const E_OUTOFMEMORY_IMAGE: u32 = super::E_OUTOFMEMORY;

// IBasicAudio.

/// The audio renderer IBasicAudio of a graph sets.
enum Sound {
    /// The default renderer of the multimedia stream (stream.rs) whose
    /// graph it is.
    Stream(u32),
    /// The graph's device, which plays the sound of the file it renders.
    Device(usize),
}

/// The audio renderer of the graph `this`: E_NOTIMPL without one, as in
/// a graph that rendered no file or a file without sound, which is what
/// DirectShow's reference gives for each of IBasicAudio's methods there
/// ("The filter graph does not contain an audio renderer filter").
fn sound(cpu: &mut Cpu, this: u32) -> Result<Sound, u32> {
    let id = graph_of(cpu, this)?;
    if let Some(m) = super::stream::renderer_of_graph(cpu, id) {
        return Ok(Sound::Stream(m));
    }
    let i = mci::graph_device(cpu, id).ok_or(E_NOTIMPL)?;
    if media(cpu, i)?.audio.is_none() {
        return Err(E_NOTIMPL);
    }
    Ok(Sound::Device(i))
}

/// The renderer's volume and balance.
fn gain(cpu: &mut Cpu, sound: &Sound) -> (i32, i32) {
    match *sound {
        Sound::Stream(m) => super::stream::gain(cpu, m),
        Sound::Device(i) => {
            let v = &mci::device(cpu, i).video;
            (v.volume, v.balance)
        }
    }
}

fn set_gain(cpu: &mut Cpu, sound: &Sound, volume: i32, balance: i32) {
    match *sound {
        Sound::Stream(m) => super::stream::set_gain(cpu, m, volume, balance),
        Sound::Device(i) => video::set_gain(cpu, i, volume, balance),
    }
}

/// IBasicAudio::put_Volume(this, volume): -10000 (silence) to 0 (full),
/// in hundredths of a decibel.
pub fn put_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let s = hr!(sound(cpu, args[0]));
    let volume = args[1] as i32;
    if !(-10000..=0).contains(&volume) {
        return Some(E_INVALIDARG);
    }
    let (_, balance) = gain(cpu, &s);
    set_gain(cpu, &s, volume, balance);
    Some(S_OK)
}

pub fn get_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let s = hr!(sound(cpu, args[0]));
    let (volume, _) = gain(cpu, &s);
    Some(put32(cpu, args[1], volume as u32).map_or_else(|e| e, |_| S_OK))
}

/// IBasicAudio::put_Balance(this, balance): -10000 (left only) to 10000
/// (right only).
pub fn put_balance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let s = hr!(sound(cpu, args[0]));
    let balance = args[1] as i32;
    if !(-10000..=10000).contains(&balance) {
        return Some(E_INVALIDARG);
    }
    let (volume, _) = gain(cpu, &s);
    set_gain(cpu, &s, volume, balance);
    Some(S_OK)
}

pub fn get_balance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let s = hr!(sound(cpu, args[0]));
    let (_, balance) = gain(cpu, &s);
    Some(put32(cpu, args[1], balance as u32).map_or_else(|e| e, |_| S_OK))
}

// The DLL's own functions.

/// The texts AMGetErrorText gives, for the errors the graph and a
/// multimedia stream's OpenFile return.
const ERROR_TEXTS: &[(u32, &str)] = &[
    (
        VFW_E_UNKNOWN_FILE_TYPE,
        "The media type of this file is not recognized.",
    ),
    (VFW_E_NOT_FOUND, "An object or name was not found."),
    (
        VFW_E_CANNOT_CONNECT,
        "There are no filters that can play this data.",
    ),
    (
        VFW_E_NOT_STOPPED,
        "The operation could not be performed because the filter is not stopped.",
    ),
    (
        VFW_E_WRONG_STATE,
        "The operation cannot be performed at this time.",
    ),
    (VFW_E_NO_PALETTE_AVAILABLE, "No palette is available."),
    (
        VFW_E_IN_FULLSCREEN_MODE,
        "This can't be done while the video covers the screen.",
    ),
];

fn error_text(hr: u32) -> Option<&'static str> {
    ERROR_TEXTS.iter().find(|(h, _)| *h == hr).map(|(_, t)| *t)
}

/// AMGetErrorTextA(hr, buffer, characters): the text's length, or 0 for
/// an error it has no text for or a buffer too small.
pub fn am_get_error_text_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hr, buf, max] = args[..] else {
        return Some(0);
    };
    let Some(text) = error_text(hr) else {
        return Some(0);
    };
    let n = text.len() as u32;
    if buf == 0 || max <= n || !cpu.bus.guest_probe(buf, n as usize + 1, true) {
        return Some(0);
    }
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    cpu.bus.guest_write_bytes(buf, &bytes);
    Some(n)
}

/// AMGetErrorTextW(hr, buffer, characters).
pub fn am_get_error_text_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hr, buf, max] = args[..] else {
        return Some(0);
    };
    let Some(text) = error_text(hr) else {
        return Some(0);
    };
    let n = text.len() as u32;
    if buf == 0 || max <= n || !cpu.bus.guest_probe(buf, 2 * (n as usize + 1), true) {
        return Some(0);
    }
    crate::win32::dmusic::write_wide(cpu, buf, text, n as usize + 1);
    Some(n)
}

/// AmpFactorToDB(factor): an amplitude, 65536 for 1, in hundredths of a
/// decibel, -10000 at the least.
pub fn amp_factor_to_db(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(to_db(args[0] as i32) as u32)
}

fn to_db(factor: i32) -> i32 {
    if factor <= 0 {
        return -10000;
    }
    let db = 2000.0 * (factor as f64 / 65536.0).log10();
    (db.round() as i32).max(-10000)
}

/// DBToAmpFactor(db): the amplitude of hundredths of a decibel, 65536 for
/// 0.
pub fn db_to_amp_factor(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(to_amp(args[0] as i32))
}

fn to_amp(db: i32) -> u32 {
    let db = db.min(0);
    if db <= -10000 {
        return 0;
    }
    (65536.0 * 10f64.powf(db as f64 / 2000.0)).round() as u32
}

crate::state_fields!(Graph {
    file,
    state,
    events,
    event,
    notify,
    notify_flags,
    manual_show,
    drain,
    border_color,
    background_palette,
    cursor_hidden,
    full_screen,
    complete_taken,
    filters,
    joints,
    link,
    connecting,
    connect_tried,
    name_index,
    clock,
    clock_given,
    filters_state,
    start,
    elapsed,
    cancelled,
    completes,
    waits,
    shown,
    frame_format,
    ready_at,
    settles_at,
    started,
    newer,
    source,
    late
});

crate::state_fields!(FullScreen {
    on,
    style,
    owner,
    rect,
    dest
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amplitudes_and_decibels_convert_both_ways() {
        assert_eq!(to_db(65536), 0);
        assert_eq!(to_db(6554), -2000);
        assert_eq!(to_db(0), -10000);
        assert_eq!(to_amp(0), 65536);
        assert_eq!(to_amp(-2000), 6554);
        assert_eq!(to_amp(-10000), 0);
        assert_eq!(to_amp(500), 65536);
    }

    #[test]
    fn seconds_round_to_milliseconds() {
        assert_eq!(seconds_ms(1.5), 1500);
        assert_eq!(seconds_ms(-3.0), 0);
        let b = 2.25f64.to_bits();
        assert_eq!(arg_f64(b as u32, (b >> 32) as u32), 2.25);
    }

    #[test]
    fn frame_and_100ns_conversions_match_win98se() {
        let mut m30 = Media::default();
        m30.rate = (30, 1);
        m30.frames = 12;
        assert_eq!(frame_to_100ns(&m30, 1), 333_334);
        assert_eq!(t100ns_to_frame(&m30, 333_333), 0);
        assert_eq!(t100ns_to_frame(&m30, 333_334), 1);

        let mut m25 = Media::default();
        m25.rate = (25, 1);
        m25.frames = 12;
        assert_eq!(frame_to_100ns(&m25, 6), 2_400_000);
        assert_eq!(t100ns_to_frame(&m25, 2_400_000), 6);
    }

    #[test]
    fn every_error_the_graph_returns_has_a_text() {
        for hr in [
            VFW_E_UNKNOWN_FILE_TYPE,
            VFW_E_NOT_FOUND,
            VFW_E_CANNOT_CONNECT,
            VFW_E_NOT_STOPPED,
            VFW_E_WRONG_STATE,
            VFW_E_IN_FULLSCREEN_MODE,
        ] {
            assert!(error_text(hr).is_some(), "{hr:08X}");
        }
        assert!(error_text(0x8000_0001).is_none());
    }
}
