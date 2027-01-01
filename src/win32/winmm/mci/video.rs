//! MCI's digitalvideo devices: MPEGVideo, which plays MPEG-1 and AVI
//! files as Windows 98's MCIQTZ does with ActiveMovie, and AVIVideo,
//! which plays AVI files as its MCIAVI does (media.rs). They show the
//! pictures in a window and play the sound on the built-in sound
//! device, and differ in the files they take and their window's class
//! and caption.
//!
//! The device paints a window of its own, made when it opens: a child of
//! the window MCI_DGV_OPEN_PARENT names, with MCI_DGV_OPEN_WS's style,
//! or else an overlapped window, which shows when a play starts.
//! MCI_WINDOW's handle has it paint another window instead. The picture
//! is stretched from the source rectangle to the destination one, the
//! window's client area unless MCI_PUT sets it. MCI_WHERE and MCI_PUT
//! give and take a rectangle's width and height where RECT has its
//! right and bottom, as MCI does. A play with MCIAVI's "fullscreen"
//! draws into a window that covers the screen while it plays
//! (`full_screen`).
//!
//! A play shows the frame its emulated time is at on the process's
//! multimedia thread (`poll`), drawn as StretchDIBits draws, and the
//! sound plays as one sound from where the play starts. Positions are
//! in milliseconds or frames. The device's own window draws its frame
//! again when it gets WM_PAINT (`window_proc`).
//!
//! The window's calls into USER32 (CreateWindowExA, ShowWindow,
//! SetWindowTextA, MoveWindow) send its window procedures messages, so
//! a command that makes one returns `NEEDS_CALL`; the function that ran
//! it makes the call (`call_step`) and runs again, and the command then
//! finds what the call returned (`made`). Each invocation keeps its
//! own calls, even when a window procedure calls MCI again. A device
//! that opens a file through mmio calls WINMM the same way to use the
//! program's I/O procedure (`read_element`). Closing posts WM_CLOSE to
//! destroy the window.
//!
//! A save state keeps where the device is, not the file: it is read
//! again when it is next wanted. A file the program's I/O procedure read
//! is kept with the device instead (`Device::procedure_data`).

use super::film;
use super::media::{Kind as MediaKind, Media, Pictures};
use super::*;
use crate::savestate::Since;
use crate::win32::gdi32::draw::{self, Source};
use crate::win32::gdi32::palette;
use crate::win32::gdi32::surface::{Surface, default_masks, dib_stride};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::{self, window};
use crate::win32::winmm::{wave, write_text};
use std::sync::Arc;

/// The device type, and MPEGVideo's kind among MCI's devices.
pub const MCI_DEVTYPE_DIGITAL_VIDEO: u32 = 520;
/// AVIVideo's kind: the same device type, with a flag above it that
/// tells the two apart.
pub const AVI_VIDEO: u32 = 0x1_0000 | MCI_DEVTYPE_DIGITAL_VIDEO;

/// The digitalvideo commands.
pub const MCI_REALIZE: u32 = 0x0840;
pub const MCI_WINDOW: u32 = 0x0841;
pub const MCI_PUT: u32 = 0x0842;
pub const MCI_WHERE: u32 = 0x0843;
pub const MCI_UPDATE: u32 = 0x0854;
pub const MCI_SETAUDIO: u32 = 0x0873;
pub const MCI_SIGNAL: u32 = 0x0875;
pub const MCI_SETVIDEO: u32 = 0x0876;

/// MCI_SIGNAL's flags and the message it posts.
const MCI_DGV_SIGNAL_AT: u32 = 0x0001_0000;
const MCI_DGV_SIGNAL_EVERY: u32 = 0x0002_0000;
const MCI_DGV_SIGNAL_USERVAL: u32 = 0x0004_0000;
const MCI_DGV_SIGNAL_CANCEL: u32 = 0x0008_0000;
const MCI_DGV_SIGNAL_POSITION: u32 = 0x0010_0000;
const MM_MCISIGNAL: u32 = 0x03CB;

/// MCI_SETVIDEO's: an item and its value; the item that names the
/// palette the pictures are drawn with.
pub const MCI_DGV_SETVIDEO_ITEM: u32 = 0x0010_0000;
pub const MCI_DGV_SETVIDEO_VALUE: u32 = 0x0100_0000;
pub const MCI_DGV_SETVIDEO_PALHANDLE: u32 = 0x4007;
/// MCIAVI's error for a palette handle that is none.
const MCIERR_AVI_BADPALETTE: u32 = 620;
/// MCI_SETAUDIO's item.
pub const MCI_DGV_SETAUDIO_ITEM: u32 = 0x0080_0000;

/// MCI_OPEN's flags of digitalvideo: the window's style and parent, and
/// "nostatic", which MCIAVI takes. The static colors stay in the system
/// palette as without it (fixtures/probe-mciavi-keywords).
pub const MCI_DGV_OPEN_WS: u32 = 0x0001_0000;
pub const MCI_DGV_OPEN_PARENT: u32 = 0x0002_0000;
pub const MCI_DGV_OPEN_NOSTATIC: u32 = 0x0004_0000;

/// MCI_PLAY's.
const MCI_DGV_PLAY_REPEAT: u32 = 0x0001_0000;
const MCI_DGV_PLAY_REVERSE: u32 = 0x0002_0000;
/// MCI_INFO's (digitalv.h): "version", "window text", and an item,
/// such as "usage".
pub const MCI_INFO_VERSION: u32 = 0x0400;
pub const MCI_DGV_INFO_TEXT: u32 = 0x0001_0000;
pub const MCI_DGV_INFO_ITEM: u32 = 0x0002_0000;
pub const MCI_DGV_INFO_USAGE: u32 = 0x4000;
/// MCIAVI's (mciavi.h), which MCIQTZ takes too: the play shows in the
/// device's window, or covers the screen (`full_screen`), the picture
/// twice its size with FULLBY2.
pub const MCI_MCIAVI_PLAY_WINDOW: u32 = 0x0100_0000;
pub const MCI_MCIAVI_PLAY_FULLSCREEN: u32 = 0x0200_0000;
pub const MCI_MCIAVI_PLAY_FULLBY2: u32 = 0x0400_0000;

/// MCI_WINDOW's.
pub const MCI_DGV_WINDOW_HWND: u32 = 0x0001_0000;
pub const MCI_DGV_WINDOW_STATE: u32 = 0x0004_0000;
pub const MCI_DGV_WINDOW_TEXT: u32 = 0x0008_0000;
const MCI_DGV_WINDOW_DEFAULT: u32 = 0;

/// MCI_REALIZE's.
pub const MCI_DGV_REALIZE_NORM: u32 = 0x0001_0000;
pub const MCI_DGV_REALIZE_BKGD: u32 = 0x0002_0000;

/// MCI_PUT's and MCI_WHERE's, and MCI_UPDATE's.
pub const MCI_DGV_RECT: u32 = 0x0001_0000;
pub const MCI_DGV_PUT_SOURCE: u32 = 0x0002_0000;
pub const MCI_DGV_PUT_DESTINATION: u32 = 0x0004_0000;
const MCI_DGV_PUT_FRAME: u32 = 0x0008_0000;
const MCI_DGV_PUT_VIDEO: u32 = 0x0010_0000;
pub const MCI_DGV_PUT_WINDOW: u32 = 0x0020_0000;
const MCI_DGV_WHERE_MAX: u32 = 0x0040_0000;
/// MCI_PUT's "client", MCI_WHERE's "max" bit.
pub const MCI_DGV_PUT_CLIENT: u32 = 0x0040_0000;
pub const MCI_DGV_UPDATE_HDC: u32 = 0x0002_0000;

/// MCI_STATUS's items: the window; the palette; whether the window
/// shows, is minimized, is maximized.
pub const MCI_DGV_STATUS_HWND: u32 = 0x4001;
pub const MCI_DGV_STATUS_HPAL: u32 = 0x4004;
pub const MCI_DGV_STATUS_WINDOW_VISIBLE: u32 = 0x4021;
pub const MCI_DGV_STATUS_WINDOW_MINIMIZED: u32 = 0x4022;
pub const MCI_DGV_STATUS_WINDOW_MAXIMIZED: u32 = 0x4023;

/// MCI_STEP's.
const MCI_DGV_STEP_REVERSE: u32 = 0x0001_0000;
const MCI_DGV_STEP_FRAMES: u32 = 0x0002_0000;

/// The time formats besides milliseconds.
pub const MCI_FORMAT_FRAMES: u32 = 3;

const MCIERR_NONAPPLICABLE_FUNCTION: u32 = 302;
const MCIERR_NO_WINDOW: u32 = 346;
const MCIERR_CREATEWINDOW: u32 = 347;
/// MCIAVI's private error for a second mark with a different user value.
const MCIERR_AVI_SIGNAL_IN_USE: u32 = 0x0001_0200;

/// What a command returns when it needs a call into USER32 first.
pub const NEEDS_CALL: u32 = 0xFFFF_0001;

/// The class of MPEGVideo's window, and its caption; AVIVideo's class,
/// whose windows have the file's name as their caption.
pub const CLASS: &str = "VideoRenderer";
const CAPTION: &str = "ActiveMovie Window";
pub const AVI_CLASS: &str = "AVIWnd32";

/// Whether the device `i` is MPEGVideo.
fn is_mpeg(cpu: &mut Cpu, i: usize) -> bool {
    device(cpu, i).kind == MCI_DEVTYPE_DIGITAL_VIDEO
}

const WM_ACTIVATE: u32 = 0x0006;
const WM_CLOSE: u32 = 0x0010;
/// The video window's own message (WM_USER and up are its class's): a
/// film that covers the screen is to give it up.
const WM_MODE_LOST: u32 = 0x0400 + 0x3F0;
const SRCCOPY: u32 = 0x00CC_0020;
const BLACKNESS: u32 = 0x0000_0042;

pub const SIGNAL_SAVED: u16 = 156;
/// The save format that keeps the palette that waits for the next play.
pub const GIVEN_SAVED: u16 = 256;

/// MCIAVI has one position mark. It remembers the window that asked
/// for it, not necessarily the window the device paints.
#[derive(Clone, Copy, Debug, Default)]
struct Signal {
    hwnd: u32,
    at: u32,
    user: u32,
    value: u32,
    /// Delivery consumes the mark until a seek before it. Its user
    /// value stays reserved until the program cancels or replaces it.
    armed: bool,
    /// The play during which the application registered a mark that
    /// the live cursor had already reached.
    skip_play: Option<u64>,
}

/// The device's state, in its `Device`.
#[derive(Clone, Debug, Default)]
pub struct Video {
    /// The window it paints, and the one it made, which closes with it.
    pub hwnd: u32,
    pub own: u32,
    /// The source and destination rectangles, as left, top, width and
    /// height: the whole picture, and the client area for None.
    pub source: [i32; 4],
    pub dest: Option<[i32; 4]>,
    /// Where the device is, in milliseconds: where a play started, while
    /// it plays. Where the play ends.
    pub pos: u32,
    pub to: u32,
    /// When the play started, in the clock's microseconds, while it
    /// plays; whether it plays again from the start when it ends; its
    /// sound.
    pub started: Option<u64>,
    pub repeat: bool,
    pub sound: u32,
    pub paused: bool,
    /// MCI_SET_AUDIO's off.
    pub muted: bool,
    /// The sound's volume and balance, as a DirectShow graph that plays
    /// through the device sets them (IBasicAudio): hundredths of a
    /// decibel, 0 for full, and -10000 for the left channel's silence to
    /// 10000 for the right's. MCI leaves them at 0.
    pub volume: i32,
    pub balance: i32,
    /// Whether a play leaves the device's own window hidden: a graph's
    /// with IVideoWindow's AutoShow off.
    pub manual_show: bool,
    /// The frame drawn last.
    pub drawn: Option<u32>,
    /// The file, which a save state doesn't keep, and its decoder.
    pub media: Option<Arc<Media>>,
    pub pictures: Pictures,
    /// On a palette device, the palette the pictures are drawn with:
    /// the program's, given with MCI_SETVIDEO before a play or a seek, or
    /// the device's own, made once a frame was drawn, realized or asked for by
    /// MCI_STATUS (`movie_palette`); 0 before.
    pub palette: u32,
    /// Whether the palette is realized as a background palette: the
    /// last MCI_REALIZE had MCI_DGV_REALIZE_BKGD.
    pub background: bool,
    /// While a full-screen play goes on, the window that covers the
    /// screen (`full_screen`), or 0; whether the picture is twice its
    /// size.
    pub cover: u32,
    pub by_two: bool,
    signal: Since<SIGNAL_SAVED, Option<Signal>>,
    /// The palette that MCI_SETVIDEO gave and that no play, seek or step
    /// has taken yet; 0 for the device's own again.
    given: Since<GIVEN_SAVED, Option<u32>>,
    /// The codec that the program installed for the film (film.rs).
    pub(super) film: Since<{ film::SAVED }, Option<film::Film>>,
}

impl Video {
    /// Whether a command waits for a frame of the film's installed codec.
    pub fn film_wanted(&self) -> bool {
        self.film.as_ref().is_some_and(|f| f.wanted.is_some())
    }
}

/// A call into USER32, or into WINMM's mmio (`super::read_element`): the
/// function, its arguments, and the strings it passes, each with the
/// place of the argument that points to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub target: u32,
    pub args: Vec<u32>,
    pub strings: Vec<(u32, String)>,
}

/// A thread's command's calls, which the thread makes before the command
/// runs again: those made, with what they returned, and the one it asks
/// for next. Each thread has its own, so that commands two threads send
/// at once don't take each other's calls.
#[derive(Clone, Debug, Default)]
pub struct Calls {
    pub tid: u32,
    pub made: Vec<(Call, u32)>,
    pub next: Option<Call>,
    /// The file the command read, so that it isn't read again.
    pub media: Option<(String, Arc<Media>)>,
    /// The element the command read through the program's I/O procedure,
    /// and its bytes, kept from when mmioOpenA read them until the
    /// command runs again after its mmioClose (`super::read_element`).
    pub element: Since<{ super::PROCEDURE_SAVED }, Option<(String, Arc<Vec<u8>>)>>,
    stack: Since<CALL_STACK_SAVED, u32>,
    /// Whether this invocation stored the new AVI notification style.
    child_notify_style: Since<CHILD_NOTIFY_STYLE_SAVED, bool>,
}

/// The save format that records the invocation's stack address.
pub const CALL_STACK_SAVED: u16 = 193;

/// The save format that distinguishes old and new AVI child calls.
pub const CHILD_NOTIFY_STYLE_SAVED: u16 = 194;

/// The bytes of a call's scratch space for its strings.
const SCRATCH: u32 = 1024;

fn video(cpu: &mut Cpu, i: usize) -> &mut Video {
    &mut device(cpu, i).video
}

/// The current invocation's calls, made empty if it has none.
pub(super) fn calls(cpu: &mut Cpu) -> &mut Calls {
    let stack = cpu.esp();
    calls_at(cpu, stack)
}

fn calls_at(cpu: &mut Cpu, stack: u32) -> &mut Calls {
    let tid = user32::current_tid(cpu);
    let list = &mut mci(cpu).calls;
    let existing = list.iter().position(|c| c.tid == tid && *c.stack == stack);
    if let Some(k) = existing {
        return &mut list[k];
    }
    // A pre-193 state can be saved after the task returned and before
    // the command runs again. Its completed call has no task to key it.
    if let Some(k) = list.iter().position(|c| {
        c.tid == tid && *c.stack == 0 && c.next.is_none() && !c.made.is_empty()
    }) {
        *list[k].stack = stack;
        return &mut list[k];
    }

    list.push(Calls {
        tid,
        stack: Since(stack),
        child_notify_style: Since(true),
        ..Calls::default()
    });
    let k = list.len() - 1;
    &mut list[k]
}

/// What the call of USER32's `api(args)` returned, if the command made
/// it; else it asks for the call, and the command returns NEEDS_CALL.
/// `strings` are the strings the call passes, each with the place of its
/// argument.
pub fn made(cpu: &mut Cpu, api: &str, args: &[u32], strings: &[(u32, &str)]) -> Option<u32> {
    let target = user32::address_of(cpu, api);
    made_at(cpu, target, args, strings)
}

/// `made` for the function at `target`.
pub fn made_at(cpu: &mut Cpu, target: u32, args: &[u32], strings: &[(u32, &str)]) -> Option<u32> {
    made_with_old_args(cpu, target, args, strings, None)
}

/// Whether the command has made the call of the function at `target`
/// with `args`, and so runs again after it.
pub fn was_made(cpu: &mut Cpu, target: u32, args: &[u32]) -> bool {
    let made = &calls(cpu).made;
    made.iter()
        .any(|(c, _)| c.target == target && c.args == args)
}

fn made_with_old_args(
    cpu: &mut Cpu,
    target: u32,
    args: &[u32],
    strings: &[(u32, &str)],
    old_args: Option<&[u32]>,
) -> Option<u32> {
    let call = Call {
        target,
        args: args.to_vec(),
        strings: strings.iter().map(|&(k, s)| (k, s.to_string())).collect(),
    };
    let calls = calls(cpu);
    if let Some((_, value)) = calls.made.iter().find(|(c, _)| {
        c.target == call.target
            && c.strings == call.strings
            && (c.args == call.args
                || (!*calls.child_notify_style
                    && old_args.is_some_and(|args| c.args.as_slice() == args)))
    }) {
        return Some(*value);
    }
    calls.next = Some(call);
    None
}

/// Whether the running thread's command has made calls: it runs again
/// after one.
pub fn made_any(cpu: &mut Cpu) -> bool {
    !calls(cpu).made.is_empty()
}

/// Forget only the completed invocation's calls.
pub fn command_done(cpu: &mut Cpu) {
    let stack = cpu.esp();
    command_done_at(cpu, stack);
}

/// Drop the invocation even after a call has set up a different stack.
pub(super) fn command_done_at(cpu: &mut Cpu, stack: u32) {
    let tid = user32::current_tid(cpu);
    mci(cpu).calls.retain(|c| c.tid != tid || *c.stack != stack);
}

/// The function that ran a command that returned NEEDS_CALL makes the
/// call (its handler returns this), and then runs again.
pub fn make_call(cpu: &mut Cpu) -> Option<u32> {
    let stack = cpu.esp();
    let result = task::start(cpu, task::MCI_CALL, vec![stack], SCRATCH);
    if cpu.bus.guest_faulted() {
        command_done_at(cpu, stack);
    }
    result
}

/// The task of `make_call`.
pub fn call_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let stack = if let Some(&stack) = t.vars.first() {
        stack
    } else {
        // Old states kept only one continuation per thread. Its task
        // still records the original stack, so recover the key here.
        let stack = t.resume.1;
        let tid = user32::current_tid(cpu);
        if let Some(calls) = mci(cpu)
            .calls
            .iter_mut()
            .find(|c| c.tid == tid && *c.stack == 0)
        {
            *calls.stack = stack;
        }
        t.set(0, stack);
        stack
    };
    match t.step {
        0 => {
            let Some(call) = calls_at(cpu, stack).next.clone() else {
                command_done_at(cpu, stack);
                return Next::Done(MCIERR_INTERNAL);
            };
            // The strings go to the scratch space, one after another.
            let mut args = call.args;
            let mut at = t.scratch;
            let room = SCRATCH / call.strings.len().max(1) as u32;
            for (k, s) in &call.strings {
                let len = (s.len() as u32 + 1).min(room);
                if write_text(cpu, at, len, s).is_none() {
                    command_done_at(cpu, stack);
                    return Next::Done(MCIERR_INTERNAL);
                }
                if let Some(a) = args.get_mut(*k as usize) {
                    *a = at;
                }
                at += len;
            }
            Next::call(call.target, &args, 1)
        }
        _ => {
            let calls = calls_at(cpu, stack);
            if let Some(call) = calls.next.take() {
                calls.made.push((call, value));
            }
            t.retry(cpu);
            Next::Stop
        }
    }
}

/// The open device `i`'s file, read again after a restore.
pub fn media(cpu: &mut Cpu, i: usize) -> Option<Arc<Media>> {
    if let Some(m) = &video(cpu, i).media {
        return Some(m.clone());
    }
    let element = device(cpu, i).element.clone();
    if element.is_empty() {
        return None;
    }
    let mut m = read(cpu, i, media::read_again).ok()?;
    if m.needs_codec() && video(cpu, i).film.is_none() {
        m = m.sound_only()?;
    }
    let m = Arc::new(m);
    video(cpu, i).media = Some(m.clone());
    Some(m)
}

/// Reads the device `i`'s element (`element_bytes`) with `with`.
fn read(
    cpu: &mut Cpu,
    i: usize,
    with: fn(&mut Cpu, &str) -> Option<Vec<u8>>,
) -> Result<Media, u32> {
    let bytes = element_bytes(cpu, i, with)?;
    Media::parse(&bytes, is_mpeg(cpu, i)).ok_or(MCIERR_INVALID_FILE)
}

/// The driver: the command `msg` of the device `i`.
pub fn command(cpu: &mut Cpu, i: usize, msg: u32, flags: u32, p: &mut Parms) -> u32 {
    match msg {
        MCI_OPEN => open(cpu, i, flags, p),
        MCI_CLOSE => {
            halt(cpu, i);
            leave_full_screen(cpu, i);
            // The device's palette is the system's (`add_system`), so it
            // is still there when a process that ended closes its
            // devices. Only that palette is deleted: a program's, given
            // with MCI_SETVIDEO, stays the program's, and DeleteObject of
            // another handle sets the last error, of a process that may
            // be gone.
            let palette = std::mem::take(&mut video(cpu, i).palette);
            if own_palette(cpu, palette) {
                crate::win32::gdi32::delete_object(cpu, &[palette]);
            }
            // A process that ended has no windows left, and no process
            // to post to: its devices close after USER32's windows go.
            if let Some(film) = video(cpu, i).film.take() {
                let pid = device(cpu, i).pid;
                film::close(cpu, pid, &film);
            }
            let own = video(cpu, i).own;
            if own != 0 && user32::user(cpu).is_window(own) {
                user32::message::post_message(cpu, &[own, WM_CLOSE, 0, 0]);
            }
            0
        }
        MCI_PLAY => play(cpu, i, flags, p),
        MCI_STOP => {
            halt(cpu, i);
            leave_full_screen(cpu, i);
            video(cpu, i).paused = false;
            0
        }
        MCI_PAUSE => {
            if video(cpu, i).started.is_some() {
                halt(cpu, i);
                leave_full_screen(cpu, i);
                video(cpu, i).paused = true;
            }
            0
        }
        MCI_RESUME => {
            if video(cpu, i).paused {
                video(cpu, i).paused = false;
                start(cpu, i);
                // The old deadline may have expired while paused.
                super::super::schedule(cpu);
            }
            0
        }
        MCI_CUE => 0,
        MCI_SEEK => seek(cpu, i, flags, p),
        MCI_STEP => step(cpu, i, flags, p),
        MCI_STATUS => status(cpu, i, flags, p),
        MCI_SET => set(cpu, i, flags, p),
        MCI_GETDEVCAPS => capabilities(flags, p),
        MCI_INFO => {
            // Windows 98 SE's MCIAVI answers "Video for Windows" and
            // "4.03.1998", and with no file open has no file, window
            // text or usage to give (fixtures/probe-mciavi-info-version).
            // MCIQTZ wasn't probed: MPEGVideo answers only its product
            // and file.
            let mpeg = is_mpeg(cpu, i);
            let element = device(cpu, i).element.clone();
            if flags & MCI_INFO_PRODUCT != 0 {
                p.text = if mpeg {
                    "Built-in Windows MPEG video"
                } else {
                    "Video for Windows"
                }
                .to_string();
            } else if flags & MCI_INFO_FILE != 0 {
                if !mpeg && element.is_empty() {
                    return MCIERR_UNSUPPORTED_FUNCTION;
                }
                p.text = element;
            } else if mpeg {
                return MCIERR_MISSING_PARAMETER;
            } else if flags & MCI_DGV_INFO_TEXT != 0 {
                // The caption of the window the device paints, which
                // Microsoft's MCI reference has digitalvideo's "info
                // window text" give: the text USER keeps for it.
                let hwnd = video(cpu, i).hwnd;
                let caption = user32::user(cpu).window(hwnd).map(|w| w.text.clone());
                let Some(caption) = caption.filter(|_| !element.is_empty()) else {
                    return MCIERR_UNSUPPORTED_FUNCTION;
                };
                p.text = caption.iter().map(|&b| b as char).collect();
            } else if flags & MCI_DGV_INFO_ITEM != 0 {
                // What MCIAVI gives for "usage" with a file open wasn't
                // probed (#3675).
                return MCIERR_UNSUPPORTED_FUNCTION;
            } else if flags & MCI_INFO_VERSION != 0 {
                p.text = "4.03.1998".to_string();
            } else {
                return MCIERR_MISSING_PARAMETER;
            }
            p.ret_kind = Ret::Text;
            0
        }
        MCI_REALIZE => realize(cpu, i, flags),
        MCI_WINDOW => set_window(cpu, i, flags, p),
        MCI_PUT => put(cpu, i, flags, p),
        MCI_WHERE => place(cpu, i, flags, p),
        MCI_UPDATE => update(cpu, i, flags, p),
        MCI_SIGNAL if !is_mpeg(cpu, i) => signal(cpu, i, flags, p),
        MCI_SETVIDEO => set_video(cpu, i, flags, p),
        MCI_SETAUDIO => set_audio(cpu, i, flags, p),
        MCI_RECORD | MCI_SAVE => MCIERR_UNSUPPORTED_FUNCTION,
        _ => MCIERR_UNRECOGNIZED_COMMAND,
    }
}

/// MCI_OPEN: the file, and the window.
fn open(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    let element = device(cpu, i).element.clone();
    let media = if element.is_empty() {
        None
    } else {
        let cached = calls(cpu)
            .media
            .as_ref()
            .filter(|(e, _)| *e == element)
            .map(|(_, m)| m.clone())
            .or_else(|| p.given.as_ref().map(|(_, m)| m.clone()));
        let m = match cached {
            Some(m) => m,
            None => match read(cpu, i, media::open_file) {
                Ok(m) => Arc::new(m),
                Err(e) => return e,
            },
        };
        Some(m)
    };
    if let Some(m) = &media {
        calls(cpu).media = Some((element.clone(), m.clone()));
    }
    // A film for a codec that the program installed. Without one, a film
    // without sound doesn't open, as on Windows 98 SE
    // (fixtures/probe-vfw-installed-codec). One with sound, which the
    // probe didn't try, plays that alone.
    let mut opened = None;
    let media = match media {
        Some(m) if m.needs_codec() => {
            if !p.windowless {
                opened = match film::open(cpu, &m) {
                    Some(opened) => opened,
                    None => return NEEDS_CALL,
                };
            }
            if opened.is_some() {
                Some(m)
            } else {
                match m.sound_only() {
                    Some(sound) => Some(Arc::new(sound)),
                    None => return super::super::MMSYSERR_NODRIVER,
                }
            }
        }
        media => media,
    };
    let (w, h) = media
        .as_ref()
        .filter(|m| m.frames > 0)
        .map_or((0, 0), |m| (m.width as i32, m.height as i32));
    // The window: a child of the parent, or an overlapped one, the size
    // of the picture.
    let parent = if flags & MCI_DGV_OPEN_PARENT != 0 {
        p.parent
    } else {
        0
    };
    let mut style = if flags & MCI_DGV_OPEN_WS != 0 {
        p.style
    } else {
        WS_OVERLAPPEDWINDOW
    };
    if parent != 0 && style & window::WS_POPUP == 0 {
        style |= window::WS_CHILD;
    }
    let (x, y, cx, cy) = if style & (window::WS_CHILD | window::WS_POPUP) != 0 {
        (0, 0, w, h)
    } else {
        let r = window::adjust(
            crate::win32::gdi32::Rect::sized(0, 0, w, h),
            style,
            0,
            false,
        );
        let d = CW_USEDEFAULT;
        (d, d, r.width(), r.height())
    };
    if p.windowless {
        let v = video(cpu, i);
        v.source = [0, 0, w, h];
        v.media = media;
        return 0;
    }
    // The window is USER32's: map it in a program that doesn't import it.
    if crate::win32::loader::map_builtin_named(cpu, "USER32.DLL").is_none() {
        return MCIERR_CREATEWINDOW;
    }
    // The class and the caption are the second and third arguments.
    let ex_style = if p.no_parent_notify && !is_mpeg(cpu, i) {
        window::WS_EX_NOPARENTNOTIFY
    } else {
        0
    };
    let old_args = [
        0,
        0,
        0,
        style,
        x as u32,
        y as u32,
        cx as u32,
        cy as u32,
        parent,
        0,
        super::super::DLL.base,
        0,
    ];
    let title = element.rsplit(['\\', '/', ':']).next().unwrap_or_default();
    let (class, caption) = if is_mpeg(cpu, i) {
        (CLASS, CAPTION)
    } else {
        (AVI_CLASS, title)
    };
    let names = [(1, class), (2, caption)];
    let mut args = old_args;
    args[0] = ex_style;
    let target = user32::address_of(cpu, "CreateWindowExA");
    let previous = (ex_style != 0).then_some(old_args.as_slice());
    let Some(hwnd) = made_with_old_args(cpu, target, &args, &names, previous) else {
        return NEEDS_CALL;
    };
    if hwnd == 0 {
        if let Some(film) = &opened
            && film::give_up(cpu, film).is_none()
        {
            return NEEDS_CALL;
        }
        // "style child" without a parent makes none, and MCIAVI says so
        // with this error (fixtures/probe-mciavi-keywords). Another reason
        // to have none isn't probed and gives the same.
        return if is_mpeg(cpu, i) {
            MCIERR_NO_WINDOW
        } else {
            MCIERR_CREATEWINDOW
        };
    }
    let v = video(cpu, i);
    v.hwnd = hwnd;
    v.own = hwnd;
    v.source = [0, 0, w, h];
    v.media = media;
    *v.film = opened;
    0
}

/// The device's length in milliseconds.
fn length(cpu: &mut Cpu, i: usize) -> u32 {
    media(cpu, i).map_or(0, |m| m.length_ms())
}

/// A position in the device's time format, in milliseconds.
fn to_ms(cpu: &mut Cpu, i: usize, value: u32) -> u32 {
    if device(cpu, i).time_format != MCI_FORMAT_FRAMES {
        return value;
    }
    media(cpu, i).map_or(0, |m| m.frames_to_ms(value))
}

/// A position in milliseconds, in the device's time format.
fn from_ms(cpu: &mut Cpu, i: usize, ms: u32) -> u32 {
    if device(cpu, i).time_format != MCI_FORMAT_FRAMES {
        return ms;
    }
    media(cpu, i).map_or(0, |m| {
        if ms >= m.length_ms() {
            m.frames
        } else {
            m.frame_at(ms as u64)
        }
    })
}

/// Where the device is, in milliseconds: where its play has got to.
fn position(cpu: &mut Cpu, i: usize) -> u32 {
    let now = cpu.bus.clock.now_micros();
    let v = video(cpu, i);
    let Some(started) = v.started else {
        return v.pos;
    };
    let at = v.pos as u64 + now.saturating_sub(started) / 1000;
    at.min(v.to as u64) as u32
}

/// When the play of `d` ends, in the clock's microseconds, if it plays.
pub fn end_at(d: &Device) -> Option<u64> {
    let v = &d.video;
    Some(v.started? + (v.to.saturating_sub(v.pos) as u64) * 1000)
}

/// When the mark is due in this play, if it is in the range played.
fn signal_due(v: &Video) -> Option<u64> {
    let started = v.started?;
    let mark = v.signal.0?;
    (mark.armed && mark.skip_play != Some(started) && v.pos < mark.at && mark.at <= v.to)
        .then(|| started + u64::from(mark.at - v.pos) * 1000)
}

/// When the device `d` next shows a frame, reaches a mark, or its play
/// ends.
pub fn next_due(d: &Device) -> Option<u64> {
    let v = &d.video;
    // Between two frames of an installed codec the thread rests
    // (`film::decode`), unless the call for one is still to be made.
    let rest = v.film.as_ref().map_or(0, |f| match f.decoding {
        Some(_) => 0,
        None => f.rest,
    });
    let Some(started) = v.started else {
        // A frame wanted while the film stands still is decoded at once.
        // One still wanted as a play starts waits like the play's own.
        let wanted = v.film.as_ref().is_some_and(|f| f.wanted.is_some());
        return wanted.then_some(0);
    };
    let end = end_at(d)?.max(rest);
    let signal = signal_due(v).unwrap_or(end);
    if v.hwnd == 0 {
        return Some(end.min(signal));
    }
    // A file not read yet since a restore is read at once, by the next
    // draw; one without pictures (MPEG audio) has only its end to wait
    // for.
    let Some(m) = v.media.as_ref() else {
        return Some(started.min(end));
    };
    if m.frames == 0 {
        return Some(end.min(signal));
    }
    // The millisecond the next frame shows in, from the frame drawn
    // last. `draw` finds the frame from the position in whole
    // milliseconds, so waking any earlier finds the same frame again,
    // and the thread goes round its loop until the millisecond ends.
    let next = v.drawn.map_or(0, |n| n + 1);
    let at = m.frame_shown_ms(next) as u64;
    let due = started + at.saturating_sub(v.pos as u64) * 1000;
    Some(due.max(rest).min(end).min(signal))
}

/// The open device `i` at the time `now`: its frame drawn, and true when
/// its play ended.
pub fn poll(cpu: &mut Cpu, i: usize, now: u64) -> bool {
    if video(cpu, i).film.is_some() {
        decode(cpu, i, now);
    }
    if video(cpu, i).started.is_none() {
        return false;
    }
    let ended = end_at(device(cpu, i)).is_some_and(|end| end <= now);
    draw(cpu, i, None);
    let v = video(cpu, i);
    if signal_due(v).is_some_and(|at| at <= now) {
        let mark = v.signal.0.as_mut().unwrap();
        mark.armed = false;
        let Signal { hwnd, value, .. } = *mark;
        let id = device(cpu, i).id;
        if user32::user(cpu).is_window(hwnd) {
            user32::message::post_message(cpu, &[hwnd, MM_MCISIGNAL, id, value]);
        }
    }
    if !ended {
        return false;
    }
    let repeat = video(cpu, i).repeat;
    halt(cpu, i);
    if !repeat {
        leave_full_screen(cpu, i);
    }
    let v = video(cpu, i);
    if repeat {
        // The frames come again from the first, which `next_due` waits
        // for from the frame drawn last.
        v.pos = 0;
        v.drawn = None;
        start(cpu, i);
        return false;
    }
    // An installed codec that was late hasn't decoded the last frame yet:
    // the thread draws it once it is there (`decode`).
    if v.film.is_some() {
        draw(cpu, i, None);
    }
    true
}

/// On the multimedia thread, the installed codec's next frame on the
/// way to the one the play is at, or the one wanted while the device
/// doesn't play, which is drawn when it is there.
fn decode(cpu: &mut Cpu, i: usize, now: u64) {
    film::decoded(cpu, i, now);
    let Some(m) = media(cpu, i).filter(|m| m.needs_codec()) else {
        // The file isn't there any more after a restore. A frame still
        // wanted would keep the thread busy (`next_due`).
        if let Some(film) = video(cpu, i).film.as_mut() {
            film.wanted = None;
        }
        return;
    };
    // The file read again after a restore can have fewer frames.
    let last = m.frames.saturating_sub(1);
    let wanted = video(cpu, i).film.as_ref().and_then(|f| f.wanted);
    let target = if video(cpu, i).started.is_some() {
        m.frame_at(position(cpu, i) as u64)
    } else if let Some(wanted) = wanted {
        wanted.min(last)
    } else {
        return;
    };
    if film::decode(cpu, i, &m, target, now) && wanted.is_some() {
        if let Some(film) = video(cpu, i).film.as_mut() {
            film.wanted = None;
        }
        video(cpu, i).drawn = None;
        draw(cpu, i, None);
    }
}

/// The play stops where it is.
fn halt(cpu: &mut Cpu, i: usize) {
    if video(cpu, i).started.is_none() {
        return;
    }
    let at = position(cpu, i);
    let v = video(cpu, i);
    v.pos = at;
    v.started = None;
    let sound = std::mem::take(&mut v.sound);
    if sound != 0 {
        wave::stop_sound(cpu, sound);
    }
}

/// The play goes from `pos` to `to`, from now.
fn start(cpu: &mut Cpu, i: usize) {
    let (pos, to) = (video(cpu, i).pos, video(cpu, i).to);
    if pos >= to {
        return;
    }
    let audio = media(cpu, i).and_then(|m| {
        let (f, data) = m.audio.as_ref()?;
        let block = f.block() as u64;
        let at =
            |ms: u32| ((ms as u64 * f.bytes_per_second() as u64 / 1000) / block * block) as usize;
        let (a, b) = (at(pos).min(data.len()), at(to).min(data.len()));
        (a < b).then(|| (*f, data[a..b].to_vec()))
    });
    let (volume, balance) = (video(cpu, i).volume, video(cpu, i).balance);
    let sound = match audio {
        Some((f, mut samples)) if !video(cpu, i).muted && volume > -10000 => {
            attenuate(&f, &mut samples, volume, balance);
            wave::play_wav(cpu, f, samples, false)
        }
        _ => 0,
    };
    let now = cpu.bus.clock.now_micros();
    let v = video(cpu, i);
    v.sound = sound;
    v.started = Some(now);
}

/// Scale PCM `samples` of the format `f` by a volume and a balance in
/// hundredths of a decibel (`Video::volume`): a channel turned down by
/// 20 dB has a tenth of its amplitude.
pub fn attenuate(
    f: &crate::win32::dsound::device::Format,
    samples: &mut [u8],
    volume: i32,
    balance: i32,
) {
    if volume == 0 && balance == 0 {
        return;
    }
    let gain = |db: i32| 10f32.powf(db.clamp(-10000, 0) as f32 / 2000.0);
    let left = gain(volume - balance.max(0));
    let right = gain(volume + balance.min(0));
    let channels = f.channels.max(1) as usize;
    let scale = |k: usize| if channels == 2 && k % 2 == 1 { right } else { left };
    let mono = (left + right) / 2.0;
    let pick = |k: usize| if channels == 1 { mono } else { scale(k) };
    match f.bits {
        8 => {
            for (k, s) in samples.iter_mut().enumerate() {
                let v = (*s as f32 - 128.0) * pick(k);
                *s = (v.round() + 128.0).clamp(0.0, 255.0) as u8;
            }
        }
        16 => {
            for (k, s) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let v = i16::from_le_bytes(*s) as f32 * pick(k);
                *s = (v.round() as i16).to_le_bytes();
            }
        }
        _ => {}
    }
}

/// MCI_PLAY: from where the device is, or `from`, to its end, or `to`.
/// A window of its own that is hidden shows, when it is the one the
/// device paints. With MCI_MCIAVI_PLAY_FULLSCREEN or _FULLBY2 the
/// pictures cover the screen instead (`full_screen`); a play without
/// them, or with MCI_MCIAVI_PLAY_WINDOW, shows in the window.
fn play(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & MCI_DGV_PLAY_REVERSE != 0 {
        return MCIERR_UNSUPPORTED_FUNCTION;
    }
    let full = flags & (MCI_MCIAVI_PLAY_FULLSCREEN | MCI_MCIAVI_PLAY_FULLBY2) != 0;
    if full && flags & MCI_MCIAVI_PLAY_WINDOW != 0 {
        return MCIERR_FLAGS_NOT_COMPATIBLE;
    }
    let Some(m) = media(cpu, i) else {
        return MCIERR_NONAPPLICABLE_FUNCTION;
    };
    let length = length(cpu, i);
    let from = if flags & MCI_FROM != 0 {
        to_ms(cpu, i, p.from)
    } else {
        position(cpu, i)
    };
    let to = if flags & MCI_TO != 0 {
        to_ms(cpu, i, p.to)
    } else {
        length
    };
    if from > length || to > length {
        return MCIERR_OUTOFRANGE;
    }
    let cover = if full && m.frames > 0 {
        match full_screen(cpu, i) {
            Some(cover) => cover,
            None => return NEEDS_CALL,
        }
    } else {
        leave_full_screen(cpu, i);
        if show_own(cpu, i).is_none() {
            return NEEDS_CALL;
        }
        0
    };
    halt(cpu, i);
    take_given_palette(cpu, i);
    // A position at the end plays from the start.
    let from = if from >= to && flags & MCI_FROM == 0 {
        0
    } else {
        from
    };
    let v = video(cpu, i);
    v.pos = from;
    v.to = to;
    v.paused = false;
    v.repeat = flags & MCI_DGV_PLAY_REPEAT != 0;
    v.drawn = None;
    v.cover = cover;
    v.by_two = flags & MCI_MCIAVI_PLAY_FULLBY2 != 0;
    start(cpu, i);
    0
}

/// The window a full-screen play covers the screen with: the one it has,
/// or a new one, which is made and shown. None while a call into USER32
/// is to be made first (`made`).
///
/// MCIAVI shows a full-screen play in a display mode of its own, 320 by
/// 240, and gives the screen back when the play stops. The device's
/// window stays as it is: its handle, place and visibility don't change,
/// and it shows the frame where the play stopped. Here the play draws
/// into a window of the device's class that covers the screen, a
/// topmost popup with nothing around the picture but black (`cover`).
/// It isn't activated, so the program's window keeps the keyboard, as
/// it does when MCIAVI's play takes the screen. The window goes when the
/// play stops, whatever stops it (`leave_full_screen`), so a play that
/// is paused, or resumed after a pause, shows in the device's window.
fn full_screen(cpu: &mut Cpu, i: usize) -> Option<u32> {
    let cover = video(cpu, i).cover;
    if cover != 0 && user32::user(cpu).is_window(cover) {
        return Some(cover);
    }
    let (w, h) = user32::sysparams::screen_size(cpu);
    let args = [
        window::WS_EX_TOPMOST,
        0,
        0,
        window::WS_POPUP,
        0,
        0,
        w as u32,
        h as u32,
        0,
        0,
        super::super::DLL.base,
        0,
    ];
    let class = if is_mpeg(cpu, i) { CLASS } else { AVI_CLASS };
    let cover = made(cpu, "CreateWindowExA", &args, &[(1, class), (2, "")])?;
    if cover != 0 {
        made(cpu, "ShowWindow", &[cover, window::SW_SHOWNA], &[])?;
    }
    Some(cover)
}

/// A full-screen play stopped: the window that covered the screen goes
/// at once, and the windows under it are painted again.
///
/// It goes without messages (`free_window`), as the end of a play is
/// found on the multimedia thread. MCIAVI's own thread puts its
/// full-screen window away, so the program's message loop takes no part
/// in it, and a WM_CLOSE posted to the window would wait for a thread
/// that may never take it: one that only takes its own window's
/// messages (PeekMessageA with a window), or has no message loop.
fn leave_full_screen(cpu: &mut Cpu, i: usize) {
    let cover = std::mem::take(&mut video(cpu, i).cover);
    if cover == 0 {
        return;
    }
    // The device's window has the frame drawn before the play took the
    // screen: the next draw gives it the one the play got to.
    video(cpu, i).drawn = None;
    if user32::user(cpu).is_window(cover) {
        window::free_window(cpu, cover);
    }
}

/// Where a full-screen play shows the picture `w` by `h` in the window
/// that covers the screen, as left, top, width and height: its place in
/// MCIAVI's 320 by 240 mode, at the middle, at its size or twice it,
/// made as big as the screen is to that mode. A picture bigger than the
/// screen is made smaller to fit, keeping its shape.
fn full_screen_rect(cpu: &mut Cpu, w: i32, h: i32, by_two: bool) -> [i32; 4] {
    let (sw, sh) = user32::sysparams::screen_size(cpu);
    let mode = (sw as f64 / 320.0).min(sh as f64 / 240.0);
    let mut scale = mode * if by_two { 2.0 } else { 1.0 };
    scale = scale.min(sw as f64 / w.max(1) as f64);
    scale = scale.min(sh as f64 / h.max(1) as f64);
    let (pw, ph) = (
        (w as f64 * scale).round() as i32,
        (h as f64 * scale).round() as i32,
    );
    [(sw - pw) / 2, (sh - ph) / 2, pw, ph]
}

/// The sound's volume and balance (`Video::volume`): a play goes on from
/// where it is with them.
pub fn set_gain(cpu: &mut Cpu, i: usize, volume: i32, balance: i32) {
    let playing = video(cpu, i).started.is_some();
    halt(cpu, i);
    let v = video(cpu, i);
    v.volume = volume;
    v.balance = balance;
    if playing {
        start(cpu, i);
    }
}

/// Where the device `i` is, in milliseconds.
pub fn position_ms(cpu: &mut Cpu, i: usize) -> u32 {
    position(cpu, i)
}

/// MCI_SIGNAL plants a mark for playback, or cancels an existing one.
fn signal(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    let test = flags & MCI_TEST != 0;
    let user = flags & MCI_DGV_SIGNAL_USERVAL != 0;
    if flags & MCI_DGV_SIGNAL_CANCEL != 0 {
        if flags & (MCI_DGV_SIGNAL_AT | MCI_DGV_SIGNAL_EVERY | MCI_DGV_SIGNAL_POSITION) != 0 {
            return MCIERR_FLAGS_NOT_COMPATIBLE;
        }
        let v = video(cpu, i);
        if !v.signal.0.is_some_and(|mark| !user || mark.user == p.signal_value) {
            return MCIERR_NONAPPLICABLE_FUNCTION;
        }
        if !test {
            v.signal.0 = None;
        }
        return 0;
    }
    if flags & MCI_DGV_SIGNAL_EVERY != 0 {
        return MCIERR_UNSUPPORTED_FUNCTION;
    }
    if flags & MCI_DGV_SIGNAL_AT == 0 {
        return MCIERR_MISSING_PARAMETER;
    }
    let len = length(cpu, i);
    if p.signal_position > from_ms(cpu, i, len) {
        return MCIERR_OUTOFRANGE;
    }
    let at = to_ms(cpu, i, p.signal_position);
    let user = if user { p.signal_value } else { 0 };
    if video(cpu, i).signal.0.is_some_and(|mark| mark.user != user) {
        return MCIERR_AVI_SIGNAL_IN_USE;
    }
    let value = if flags & MCI_DGV_SIGNAL_POSITION != 0 {
        p.signal_position
    } else {
        user
    };
    if !test {
        // MCIAVI reserves a late mark's value without delivering it
        // during the play that has already passed it.
        let skip_play = if at <= position(cpu, i) {
            video(cpu, i).started
        } else {
            None
        };
        video(cpu, i).signal.0 = Some(Signal {
            hwnd: p.callback,
            at,
            user,
            value,
            armed: true,
            skip_play,
        });
    }
    0
}

/// MCI_SEEK: to the start, the end or a position; it stops the play,
/// and the frame there is drawn.
fn seek(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    let ways = [MCI_SEEK_TO_START, MCI_SEEK_TO_END, MCI_TO]
        .iter()
        .filter(|&&f| flags & f != 0)
        .count();
    if ways > 1 {
        return MCIERR_FLAGS_NOT_COMPATIBLE;
    }
    let length = length(cpu, i);
    let to = if flags & MCI_SEEK_TO_START != 0 {
        0
    } else if flags & MCI_SEEK_TO_END != 0 {
        length
    } else if flags & MCI_TO != 0 {
        let to = to_ms(cpu, i, p.to);
        if to > length {
            return MCIERR_OUTOFRANGE;
        }
        to
    } else {
        return MCIERR_MISSING_PARAMETER;
    };
    halt(cpu, i);
    leave_full_screen(cpu, i);
    let v = video(cpu, i);
    v.pos = to;
    v.paused = false;
    if let Some(mark) = &mut v.signal.0
        && to < mark.at
    {
        mark.armed = true;
        mark.skip_play = None;
    }
    take_given_palette(cpu, i);
    draw(cpu, i, None);
    0
}

/// MCI_STEP: frames on, or back.
fn step(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    let Some(m) = media(cpu, i) else {
        return MCIERR_NONAPPLICABLE_FUNCTION;
    };
    let frames = if flags & MCI_DGV_STEP_FRAMES != 0 {
        p.number
    } else {
        1
    };
    halt(cpu, i);
    leave_full_screen(cpu, i);
    let at = m.frame_at(video(cpu, i).pos as u64);
    let n = if flags & MCI_DGV_STEP_REVERSE != 0 {
        at.saturating_sub(frames)
    } else {
        at.saturating_add(frames).min(m.frames.saturating_sub(1))
    };
    video(cpu, i).pos = m.frame_shown_ms(n);
    take_given_palette(cpu, i);
    draw(cpu, i, None);
    0
}

fn status(cpu: &mut Cpu, i: usize, flags: u32, p: &mut Parms) -> u32 {
    if flags & MCI_STATUS_ITEM == 0 {
        return MCIERR_MISSING_PARAMETER;
    }
    let (ret, kind) = match p.item {
        MCI_STATUS_LENGTH => {
            let length = length(cpu, i);
            (from_ms(cpu, i, length), Ret::Int)
        }
        MCI_STATUS_POSITION => {
            let at = if flags & MCI_STATUS_START != 0 {
                0
            } else {
                position(cpu, i)
            };
            (from_ms(cpu, i, at), Ret::Int)
        }
        MCI_STATUS_NUMBER_OF_TRACKS | MCI_STATUS_CURRENT_TRACK => (1, Ret::Int),
        MCI_STATUS_MODE => {
            let v = video(cpu, i);
            let mode = if v.started.is_some() {
                MCI_MODE_PLAY
            } else if v.paused {
                MCI_MODE_PAUSE
            } else {
                MCI_MODE_STOP
            };
            (mode, Ret::Constant)
        }
        MCI_STATUS_MEDIA_PRESENT | MCI_STATUS_READY => (TRUE, Ret::Bool),
        MCI_STATUS_TIME_FORMAT => (device(cpu, i).time_format, Ret::TimeFormat),
        // MPEGVideo has no window for sound alone
        // (fixtures/probe-dshow-render-pin).
        MCI_DGV_STATUS_HWND if is_mpeg(cpu, i) && media(cpu, i).is_some_and(|m| m.frames == 0) => {
            return MCIERR_UNSUPPORTED_FUNCTION;
        }
        MCI_DGV_STATUS_HWND => (video(cpu, i).hwnd, Ret::Int),
        MCI_DGV_STATUS_HPAL => (status_palette(cpu, i), Ret::Int),
        MCI_DGV_STATUS_WINDOW_VISIBLE
        | MCI_DGV_STATUS_WINDOW_MINIMIZED
        | MCI_DGV_STATUS_WINDOW_MAXIMIZED => {
            let hwnd = video(cpu, i).hwnd;
            let state = user32::user(cpu);
            let Some(style) = state.window(hwnd).map(|w| w.style) else {
                return MCIERR_NO_WINDOW;
            };
            let on = match p.item {
                MCI_DGV_STATUS_WINDOW_VISIBLE => state.is_visible(hwnd),
                MCI_DGV_STATUS_WINDOW_MINIMIZED => style & window::WS_MINIMIZE != 0,
                _ => style & window::WS_MAXIMIZE != 0,
            };
            (on as u32, Ret::Bool)
        }
        _ => return MCIERR_UNSUPPORTED_FUNCTION,
    };
    p.ret = ret;
    p.ret_kind = kind;
    // The mode changes only by a command or at the play's end, which the
    // multimedia thread finds at its time (`poll`), after a task switch;
    // the others here change only by a command. The position moves on
    // with time, and the window's and the palette's items read USER's and
    // GDI's state, which other threads change.
    p.steady = matches!(
        p.item,
        MCI_STATUS_MODE
            | MCI_STATUS_MEDIA_PRESENT
            | MCI_STATUS_READY
            | MCI_STATUS_TIME_FORMAT
            | MCI_STATUS_NUMBER_OF_TRACKS
            | MCI_STATUS_CURRENT_TRACK
    );
    0
}

/// MCI_SET: the time format, and the sound on or off.
fn set(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & MCI_SET_TIME_FORMAT != 0 {
        if !matches!(p.time_format, MCI_FORMAT_MILLISECONDS | MCI_FORMAT_FRAMES) {
            return MCIERR_BAD_TIME_FORMAT;
        }
        device(cpu, i).time_format = p.time_format;
    }
    if flags & MCI_SET_AUDIO != 0 && flags & (MCI_SET_ON | MCI_SET_OFF) != 0 {
        let muted = flags & MCI_SET_OFF != 0;
        if video(cpu, i).muted != muted {
            let playing = video(cpu, i).started.is_some();
            halt(cpu, i);
            video(cpu, i).muted = muted;
            if playing {
                start(cpu, i);
            }
        }
    }
    0
}

/// MCI_GETDEVCAPS.
fn capabilities(flags: u32, p: &mut Parms) -> u32 {
    if flags & MCI_GETDEVCAPS_ITEM == 0 {
        return MCIERR_MISSING_PARAMETER;
    }
    let (ret, kind) = match p.item {
        MCI_GETDEVCAPS_DEVICE_TYPE => (MCI_DEVTYPE_DIGITAL_VIDEO, Ret::Constant),
        MCI_GETDEVCAPS_HAS_AUDIO
        | MCI_GETDEVCAPS_HAS_VIDEO
        | MCI_GETDEVCAPS_USES_FILES
        | MCI_GETDEVCAPS_COMPOUND_DEVICE
        | MCI_GETDEVCAPS_CAN_PLAY => (TRUE, Ret::Bool),
        MCI_GETDEVCAPS_CAN_RECORD | MCI_GETDEVCAPS_CAN_EJECT | MCI_GETDEVCAPS_CAN_SAVE => {
            (FALSE, Ret::Bool)
        }
        _ => return MCIERR_UNSUPPORTED_FUNCTION,
    };
    p.ret = ret;
    p.ret_kind = kind;
    0
}

/// Whether `hpal` is a palette a device made (`movie_palette`), a
/// system object, rather than one a program gave it with MCI_SETVIDEO,
/// and no open device draws with it. A program can give one device the
/// palette of another (`status palette handle`), which stays that
/// device's until it closes.
fn own_palette(cpu: &mut Cpu, hpal: u32) -> bool {
    if mci(cpu).devices.iter().any(|d| d.video.palette == hpal) {
        return false;
    }
    let gdi = crate::win32::gdi32::gdi(cpu);
    gdi.palette(hpal).is_some() && gdi.get(hpal).is_some_and(|o| o.pid == 0)
}

/// MCI_SETVIDEO: the palette the pictures are drawn and realized with,
/// a program's (MCI_DGV_SETVIDEO_PALHANDLE), as MCIAVI takes it for
/// DrawDib. A program that shares one identity palette between its own
/// pictures and the movie's gives it so: with the device's own palette
/// realized in its window the program's goes to the background, and its
/// pictures to the nearest colors of the movie's. The next play, seek or
/// step takes the palette, and a resume doesn't; until then the device
/// draws with the one it has. A handle of 0 gives the device a palette of
/// its own again, as DrawDibSetPalette of NULL does. The device's window is
/// to paint, and a handle that is no object of GDI's gives MCIAVI's own
/// error, with the device's id in the high word
/// (fixtures/probe-mciwnd-palette on Windows 98 SE; its README has where
/// this differs). MPEGVideo does the same here, and Windows' wasn't probed.
/// "on" and "off" are taken and change nothing.
fn set_video(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & MCI_SET_ON != 0 && flags & MCI_SET_OFF != 0 {
        return MCIERR_FLAGS_NOT_COMPATIBLE;
    }
    if flags & MCI_DGV_SETVIDEO_ITEM == 0 {
        return if flags & (MCI_SET_ON | MCI_SET_OFF) != 0 {
            0
        } else {
            MCIERR_MISSING_PARAMETER
        };
    }
    if p.item != MCI_DGV_SETVIDEO_PALHANDLE {
        return MCIERR_UNSUPPORTED_FUNCTION;
    }
    if flags & MCI_DGV_SETVIDEO_VALUE == 0 {
        return MCIERR_MISSING_PARAMETER;
    }
    let gdi = crate::win32::gdi32::gdi(cpu);
    let is_palette = gdi.palette(p.value).is_some();
    if p.value != 0 && !is_palette && gdi.get(p.value).is_none() {
        return device(cpu, i).id << 16 | MCIERR_AVI_BADPALETTE;
    }
    if flags & MCI_TEST != 0 {
        return 0;
    }
    let whole = client(cpu, i);
    to_paint(cpu, i, whole);
    // Another object of GDI's is taken too, but nothing draws with it.
    if p.value != 0 && !is_palette {
        return 0;
    }
    video(cpu, i).given.0 = Some(p.value);
    0
}

/// A play, a seek or a step: the device takes the palette that MCI_SETVIDEO
/// gave it.
fn take_given_palette(cpu: &mut Cpu, i: usize) {
    let v = video(cpu, i);
    let Some(given) = v.given.0.take() else {
        return;
    };
    // The frame shown is drawn again, with its colours.
    v.drawn = None;
    let old = std::mem::replace(&mut v.palette, given);
    if old == given || !own_palette(cpu, old) {
        return;
    }
    if given == 0 {
        // It has its own already.
        video(cpu, i).palette = old;
    } else {
        crate::win32::gdi32::delete_object(cpu, &[old]);
    }
}

/// The rectangle `[x, y, w, h]` of the device's window is to paint, with an
/// erase.
fn to_paint(cpu: &mut Cpu, i: usize, [x, y, w, h]: [i32; 4]) {
    let hwnd = video(cpu, i).hwnd;
    let area = crate::win32::gdi32::Rect::new(x, y, x + w, y + h);
    user32::paint::erase_area(cpu, hwnd, area);
}

/// MCI_SETAUDIO: "on" and "off" do as MCI_SET's audio on and off. Its
/// items (the volume, the stream) aren't kept.
fn set_audio(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    let (on, off) = (flags & MCI_SET_ON != 0, flags & MCI_SET_OFF != 0);
    if on && off {
        return MCIERR_FLAGS_NOT_COMPATIBLE;
    }
    if !on && !off {
        return if flags & MCI_DGV_SETAUDIO_ITEM != 0 {
            MCIERR_UNSUPPORTED_FUNCTION
        } else {
            MCIERR_MISSING_PARAMETER
        };
    }
    if flags & MCI_TEST != 0 {
        return 0;
    }
    let audio = MCI_SET_AUDIO | (flags & (MCI_SET_ON | MCI_SET_OFF));
    set(cpu, i, audio, p)
}

/// MCI_WINDOW: the window it paints, how that shows, its caption.
fn set_window(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & MCI_DGV_WINDOW_HWND != 0 {
        let hwnd = if p.hwnd == MCI_DGV_WINDOW_DEFAULT {
            video(cpu, i).own
        } else if user32::user(cpu).is_window(p.hwnd) {
            p.hwnd
        } else {
            return MCIERR_NO_WINDOW;
        };
        let v = video(cpu, i);
        v.hwnd = hwnd;
        v.drawn = None;
    }
    let hwnd = video(cpu, i).hwnd;
    if flags & (MCI_DGV_WINDOW_STATE | MCI_DGV_WINDOW_TEXT) != 0 && hwnd == 0 {
        return MCIERR_NO_WINDOW;
    }
    if flags & MCI_DGV_WINDOW_STATE != 0
        && made(cpu, "ShowWindow", &[hwnd, p.cmd_show], &[]).is_none()
    {
        return NEEDS_CALL;
    }
    if flags & MCI_DGV_WINDOW_TEXT != 0 {
        let text = p.window_text.clone();
        if made(cpu, "SetWindowTextA", &[hwnd, 0], &[(1, &text)]).is_none() {
            return NEEDS_CALL;
        }
    }
    0
}

/// The client area of the window the device paints, as left, top, width
/// and height.
fn client(cpu: &mut Cpu, i: usize) -> [i32; 4] {
    let hwnd = video(cpu, i).hwnd;
    user32::user(cpu)
        .window(hwnd)
        .map_or([0; 4], |w| [0, 0, w.client.width(), w.client.height()])
}

/// Shows the device's own window, when it paints that one, it is hidden,
/// and a DirectShow graph hasn't turned IVideoWindow's AutoShow off
/// (`manual_show`): a play, and AVIVideo's put of the window, do. A
/// window that "window ... state hide" hid shows again too. An MPEGVideo
/// device's file without pictures shows none: DirectShow, which plays it,
/// makes no video renderer for it (fixtures/probe-dshow-render-pin). None
/// while ShowWindow's call is made.
fn show_own(cpu: &mut Cpu, i: usize) -> Option<()> {
    if is_mpeg(cpu, i) && media(cpu, i).is_some_and(|m| m.frames == 0) {
        return Some(());
    }
    let (own, hwnd) = (video(cpu, i).own, video(cpu, i).hwnd);
    let manual = video(cpu, i).manual_show;
    let state = user32::user(cpu);
    if own != 0 && hwnd == own && !manual && state.is_window(own) && !state.is_visible(own) {
        made(cpu, "ShowWindow", &[own, window::SW_SHOWNA], &[])?;
    }
    Some(())
}

/// MCI_PUT: the source or destination rectangle, or where the window is.
fn put(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & (MCI_DGV_PUT_FRAME | MCI_DGV_PUT_VIDEO) != 0 {
        return MCIERR_UNSUPPORTED_FUNCTION;
    }
    let rect = (flags & MCI_DGV_RECT != 0).then_some(p.rect);
    let which = MCI_DGV_PUT_SOURCE | MCI_DGV_PUT_DESTINATION | MCI_DGV_PUT_WINDOW;
    if flags & MCI_DGV_PUT_CLIENT != 0 && !is_mpeg(cpu, i) {
        match flags & which {
            MCI_DGV_PUT_WINDOW => {}
            0 => return MCIERR_MISSING_PARAMETER,
            _ => return MCIERR_FLAGS_NOT_COMPATIBLE,
        }
    }
    if flags & MCI_DGV_PUT_WINDOW != 0 {
        let hwnd = video(cpu, i).hwnd;
        let avi = !is_mpeg(cpu, i);
        let whole = media(cpu, i).map_or((0, 0), |m| (m.width as i32, m.height as i32));
        let window = user32::user(cpu).window(hwnd);
        // How far the frame goes out from the client area.
        let zero = crate::win32::gdi32::Rect::default();
        let frame = window
            .filter(|_| avi && (flags & MCI_DGV_PUT_CLIENT != 0 || rect.is_none()))
            .map_or(zero, |w| window::adjust(zero, w.style, w.ex_style, false));
        let place = window.filter(|_| avi).map(|w| w.rect);
        // AVIVideo: "client" gives the client area's place and size, and
        // a put without a rectangle gives the client area the picture's
        // size where the window is
        // (fixtures/probe-mciavi-put-window/mcicli.c). Mayday: Conflict
        // Earth puts its intro's films so.
        let [x, y, w, h] = match (rect, place) {
            (Some([x, y, w, h]), _) => [
                x + frame.left,
                y + frame.top,
                if w == 0 { 0 } else { w + frame.width() },
                if h == 0 { 0 } else { h + frame.height() },
            ],
            (None, Some(r)) => [
                r.left,
                r.top,
                whole.0 + frame.width(),
                whole.1 + frame.height(),
            ],
            (None, None) => return MCIERR_MISSING_PARAMETER,
        };
        // AVIVideo: a width or height of 0 keeps the window's own, and
        // the put shows the device's own window, as Windows 98 SE's
        // MCIAVI does (fixtures/probe-mciavi-put-window). Close Combat
        // puts its films' window "at 237 158 0 0". MPEGVideo, Windows 98
        // SE's MCIQTZ, wasn't probed, and moves the window as asked.
        let now = place;
        let w = now.filter(|_| w == 0).map_or(w, |r| r.width());
        let h = now.filter(|_| h == 0).map_or(h, |r| r.height());
        let args = [hwnd, x as u32, y as u32, w as u32, h as u32, TRUE];
        if made(cpu, "MoveWindow", &args, &[]).is_none() {
            return NEEDS_CALL;
        }
        if avi && show_own(cpu, i).is_none() {
            return NEEDS_CALL;
        }
    }
    if flags & MCI_DGV_PUT_SOURCE != 0 {
        let whole = media(cpu, i).map_or([0; 4], |m| [0, 0, m.width as i32, m.height as i32]);
        video(cpu, i).source = match rect {
            Some([x, y, w, h]) if !is_mpeg(cpu, i) => {
                // AVIVideo (Windows 98 SE MCIAVI): non-positive w/h reaches
                // the media right/bottom edge, then intersect with [0,0,mw,mh];
                // empty intersection returns MCIERR_OUTOFRANGE (282)
                // (fixtures/probe-mciwnd-create). MPEGVideo wasn't probed and
                // stores the rectangle as given.
                let [_, _, mw, mh] = whole;
                let right = if w <= 0 { mw } else { x.saturating_add(w) };
                let bottom = if h <= 0 { mh } else { y.saturating_add(h) };
                let x0 = x.max(0);
                let y0 = y.max(0);
                let x1 = right.min(mw);
                let y1 = bottom.min(mh);
                if x0 >= x1 || y0 >= y1 {
                    return MCIERR_OUTOFRANGE;
                }
                [x0, y0, x1 - x0, y1 - y0]
            }
            Some(r) => r,
            None => whole,
        };
    }
    if flags & MCI_DGV_PUT_DESTINATION != 0 {
        let avi = !is_mpeg(cpu, i);
        video(cpu, i).dest = rect.map(|[x, y, w, h]| {
            if !avi {
                return [x, y, w, h];
            }
            // AVIVideo (Windows 98 SE MCIAVI): replace non-positive
            // destination width/height with the current destination extent
            // (fixtures/probe-mciwnd-create). MPEGVideo wasn't probed.
            let [_, _, cur_w, cur_h] = video(cpu, i).dest.unwrap_or_else(|| client(cpu, i));
            let w = if w <= 0 { cur_w } else { w };
            let h = if h <= 0 { cur_h } else { h };
            [x, y, w, h]
        });
    }
    video(cpu, i).drawn = None;
    0
}

/// MCI_WHERE: the source or destination rectangle, or where the window
/// is.
fn place(cpu: &mut Cpu, i: usize, flags: u32, p: &mut Parms) -> u32 {
    p.rect = if flags & MCI_DGV_PUT_SOURCE != 0 {
        if flags & MCI_DGV_WHERE_MAX != 0 {
            media(cpu, i).map_or([0; 4], |m| [0, 0, m.width as i32, m.height as i32])
        } else {
            video(cpu, i).source
        }
    } else if flags & MCI_DGV_PUT_DESTINATION != 0 {
        match video(cpu, i).dest {
            Some(r) if flags & MCI_DGV_WHERE_MAX == 0 => r,
            _ => client(cpu, i),
        }
    } else if flags & MCI_DGV_PUT_WINDOW != 0 {
        // AVIVideo: the window's rectangle on the screen, as GetWindowRect
        // gives it, also for a child window, as Windows 98 SE's MCIAVI
        // gives it (fixtures/probe-mciavi-put-window). MPEGVideo, which
        // wasn't probed, gives its place in its parent.
        let avi = !is_mpeg(cpu, i);
        let hwnd = video(cpu, i).hwnd;
        let state = user32::user(cpu);
        let Some(w) = state.window(hwnd) else {
            return MCIERR_NO_WINDOW;
        };
        let r = if avi { state.screen_rect(hwnd) } else { w.rect };
        [r.left, r.top, r.width(), r.height()]
    } else if flags & (MCI_DGV_PUT_FRAME | MCI_DGV_PUT_VIDEO) != 0 {
        return MCIERR_UNSUPPORTED_FUNCTION;
    } else {
        return MCIERR_MISSING_PARAMETER;
    };
    p.ret_kind = Ret::Rect;
    0
}

/// MCI_UPDATE: the frame drawn again, to a DC.
fn update(cpu: &mut Cpu, i: usize, flags: u32, p: &Parms) -> u32 {
    if flags & MCI_DGV_UPDATE_HDC == 0 {
        return MCIERR_MISSING_PARAMETER;
    }
    video(cpu, i).drawn = None;
    let rect = (flags & MCI_DGV_RECT != 0).then_some(p.rect);
    draw(cpu, i, Some((p.hdc, rect)));
    0
}

/// Draws the frame the device is at: to the window it paints, or the
/// one a full-screen play covers the screen with, or to the DC `to` (in
/// the rectangle, or the destination one), unless it was drawn last.
fn draw(cpu: &mut Cpu, i: usize, to: Option<(u32, Option<[i32; 4]>)>) {
    let Some(m) = media(cpu, i) else {
        return;
    };
    if m.frames == 0 {
        return;
    }
    let mut n = m.frame_at(position(cpu, i) as u64);
    // An installed codec's picture is the one it decoded last. While the
    // device doesn't play, the multimedia thread draws the frame it is
    // at once the codec has it (`decode`).
    let v = video(cpu, i);
    let film = match (&mut *v.film, v.started) {
        (Some(film), started) => {
            if started.is_none() && film.at != Some(n) {
                film.wanted = Some(n);
            }
            Some(film.clone())
        }
        _ => None,
    };
    if let Some(film) = &film {
        if film.wanted.is_some() {
            super::super::schedule(cpu);
        }
        match film.at {
            Some(at) => n = at,
            None => return,
        }
    }
    let cover = video(cpu, i).cover;
    let hwnd = if cover != 0 {
        cover
    } else {
        video(cpu, i).hwnd
    };
    // A window that covers the screen is black around the picture: all
    // of it is drawn black when nothing was drawn in it yet, or when it
    // is painted (`window_proc`).
    let graph = mci(cpu).devices[i].graph;
    let covers = cover != 0
        || graph != 0 && crate::win32::dshow::graph::covers_screen(cpu, graph);
    let blacken = covers && video(cpu, i).drawn.is_none();
    if to.is_none() {
        if video(cpu, i).drawn == Some(n) {
            return;
        }
        // Done with this frame even when it can't be drawn (its window
        // is gone, or it doesn't decode): `next_due` waits for the next
        // one rather than for this one again.
        video(cpu, i).drawn = Some(n);
        if !user32::user(cpu).is_window(hwnd) {
            return;
        }
    }
    let (w, h) = (m.width as i32, m.height as i32);
    let stride = dib_stride(w, 24);
    let rows = match &film {
        Some(film) => film::rows(cpu, film, &m),
        None => video(cpu, i).pictures.rows(&m, n, stride),
    };
    let Some(rows) = rows else {
        return;
    };
    video(cpu, i).drawn = Some(n);
    let mut surface = Surface::memory(w, h, 24, Vec::new(), default_masks(24));
    surface.data = rows;
    let [sx, sy, sw, sh] = video(cpu, i).source;
    let (hdc, dest) = match to {
        Some((hdc, rect)) => (hdc, rect.or(video(cpu, i).dest).unwrap_or([0, 0, w, h])),
        None => {
            let dest = if cover != 0 {
                let by_two = video(cpu, i).by_two;
                full_screen_rect(cpu, w, h, by_two)
            } else {
                video(cpu, i).dest.unwrap_or_else(|| client(cpu, i))
            };
            let flags = crate::win32::gdi32::dc::DCX_USESTYLE | crate::win32::gdi32::dc::DCX_CACHE;
            (user32::paint::window_dc(cpu, hwnd, flags, None), dest)
        }
    };
    let Some(dc) = crate::win32::gdi32::gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    let [dx, dy, dw, dh] = dest;
    let (x0, y0) = dc.to_device(dx, dy);
    let (x1, y1) = dc.to_device(dx + dw, dy + dh);
    let mut src = (sx, sy, sx + sw, sy + sh);
    // MCIAVI draws through DrawDib, which on a display of 256 colours
    // stretches a movie of more than 8 bits to the destination and
    // dithers that to the halftone palette `select_movie_palette`
    // selects. A movie with colours of its own is drawn in them. A
    // Cinepak movie is decoded to 8 bits by the codec, in the palette
    // `select_movie_palette` selects for it, at twice the size when it
    // is drawn whole at twice the size, which the codec does itself, and
    // DrawDib stretches that 8-bit picture to other sizes.
    let deep = matches!(&m.video, MediaKind::Avi(v) if v.colors().is_empty());
    let table = matches!(&m.video, MediaKind::Avi(v) if !v.colors().is_empty());
    let cinepak = match &m.video {
        MediaKind::Avi(v) if v.cinepak() => {
            Some(v.cinepak_palette(crate::win32::gdi32::static_colors()))
        }
        _ => None,
    };
    let (pw, ph) = (x1 - x0, y1 - y0);
    let shown = pw > 0 && ph > 0 && sw > 0 && sh > 0 && palette::palette_device(cpu);
    let zoom = if src == (0, 0, w, h) && (pw, ph) == (2 * w, 2 * h) {
        2
    } else {
        1
    };
    // A Cinepak picture the codec can't give in 8 bits (its frames are
    // of another size than the movie's) is dithered as other movies are.
    let cinepak = match cinepak {
        Some(colors) if shown => video(cpu, i)
            .pictures
            .cinepak_8(&m, n, zoom as u32)
            .map(|indexes| (indexes, colors)),
        _ => None,
    };
    if let Some((indexes, colors)) = cinepak {
        let from = if zoom == 2 { (0, 0, pw, ph) } else { src };
        surface = crate::win32::gdi32::dither::stretch_8(&indexes, w * zoom, colors, from, pw, ph);
        src = (0, 0, pw, ph);
    } else if deep && shown {
        surface = crate::win32::gdi32::dither::to_halftone(&surface, src, pw, ph);
        src = (0, 0, pw, ph);
    } else if table
        && let (16, masks) = crate::win32::gdi32::dc::pixel_format(cpu, &dc)
    {
        // DrawDib draws an 8-bit movie as SetDIBitsToDevice draws its
        // color table, where 24-bit pixels are only cut off
        // (fixtures/probe-dib-to-16bit, `avivideo's frame of 8 bits` and
        // `of RLE8`). MPEGVideo does the same. The codecs' 8-bit movies
        // weren't probed and are drawn like RLE8's.
        surface = surface.as_table_colors(masks);
    } else if matches!(&m.video, MediaKind::Avi(v) if v.plain_555()) {
        // Drawn as the 5:5:5 pixels they are: green's sixth bit is 0 in
        // 5:6:5 (`avivideo's frame of 16 bits` there).
        surface = surface.as_pixels(default_masks(16));
    }
    let source = Source {
        surface,
        bk_color: 0xFF_FFFF,
        bk_through: None,
        origin: (0, 0),
        drawn: None,
    };
    if blacken && to.is_none() {
        let (cw, ch) = user32::user(cpu)
            .window(hwnd)
            .map_or((0, 0), |w| (w.client.width(), w.client.height()));
        draw::blit_from(cpu, hdc, (0, 0, cw, ch), None, BLACKNESS);
    }
    let old = select_movie_palette(cpu, i, &m, hdc).map(|(old, _)| old);
    draw::blit_from(cpu, hdc, (x0, y0, x1, y1), Some((source, src)), SRCCOPY);
    if let Some(old) = old {
        palette::select_palette(cpu, &[hdc, old, 1]);
    }
    if to.is_none() {
        user32::paint::release_dc(cpu, &[hwnd, hdc]);
    }
}

/// MCI_REALIZE: the movie's palette is realized in the device's window
/// now, as a program does when its window gets WM_QUERYNEWPALETTE or
/// WM_PALETTECHANGED. With MCI_DGV_REALIZE_BKGD it is a background
/// palette, for this and the frames drawn after it, until an
/// MCI_REALIZE without it. If the palette's colours went to other entries
/// of the system palette, the movie's place in the window is to paint
/// (fixtures/probe-mciwnd-palette on Windows 98 SE).
fn realize(cpu: &mut Cpu, i: usize, flags: u32) -> u32 {
    if flags & MCI_TEST != 0 {
        return 0;
    }
    video(cpu, i).background = flags & MCI_DGV_REALIZE_BKGD != 0;
    let hwnd = video(cpu, i).hwnd;
    if !palette::palette_device(cpu) || !user32::user(cpu).is_window(hwnd) {
        return 0;
    }
    let Some(m) = media(cpu, i) else {
        return 0;
    };
    let flags = crate::win32::gdi32::dc::DCX_USESTYLE | crate::win32::gdi32::dc::DCX_CACHE;
    let hdc = user32::paint::window_dc(cpu, hwnd, flags, None);
    let selected = select_movie_palette(cpu, i, &m, hdc);
    if let Some((old, _)) = selected {
        palette::select_palette(cpu, &[hdc, old, 1]);
    }
    user32::paint::release_dc(cpu, &[hwnd, hdc]);
    if selected.is_some_and(|(_, changed)| changed != 0) {
        let place = video(cpu, i).dest;
        let place = place.unwrap_or_else(|| client(cpu, i));
        to_paint(cpu, i, place);
    }
    0
}

/// MCI_STATUS's MCI_DGV_STATUS_HPAL: the palette the device draws with
/// (`movie_palette`), as MCIAVI answers with DrawDib's palette. It is
/// made now if no frame was drawn yet, so the handle is the one the
/// frames are drawn and realized with. On a device of more than 256
/// colours DrawDib realizes no palette and the answer is 0, as it is for
/// a device with no file, or with a file of no pictures, which DrawDib
/// never begins to draw (`draw`).
fn status_palette(cpu: &mut Cpu, i: usize) -> u32 {
    if !palette::palette_device(cpu) {
        return 0;
    }
    match media(cpu, i) {
        Some(m) if m.frames > 0 => movie_palette(cpu, i, &m),
        _ => 0,
    }
}

/// The palette the device `i` draws `m` with on a palette device: the
/// movie's own colours for an 8-bit movie, the palette of iccvid.dll's
/// 8-bit output for a Cinepak movie, the halftone palette for one of
/// more bits, unless a program gave its own with MCI_SETVIDEO. It is
/// made the first time it is asked for and kept in `Video::palette`
/// until the device closes or takes another (`take_given_palette`).
fn movie_palette(cpu: &mut Cpu, i: usize, m: &Media) -> u32 {
    let hpal = video(cpu, i).palette;
    if crate::win32::gdi32::gdi(cpu).palette(hpal).is_some() {
        return hpal;
    }
    let mut colors = match &m.video {
        MediaKind::Avi(v) if v.cinepak() => v.cinepak_palette(crate::win32::gdi32::static_colors()),
        MediaKind::Avi(v) => v.colors(),
        _ => Vec::new(),
    };
    if colors.is_empty() {
        colors = palette::halftone_colors();
    }
    let hpal = palette::system_palette_of(cpu, &colors);
    video(cpu, i).palette = hpal;
    hpal
}

/// On a palette device, select the movie's palette into `hdc` and
/// realize it, as MCIAVI's DrawDib does before it draws
/// (`movie_palette`). Unless MCI_REALIZE asked for the background, it
/// is selected as a foreground palette, so in the foreground window or a
/// child of it, its colours take the system palette's free entries.
/// Returns the palette it replaced, which goes back in after the
/// picture is drawn, and how many entries the realize moved.
fn select_movie_palette(cpu: &mut Cpu, i: usize, m: &Media, hdc: u32) -> Option<(u32, u32)> {
    if !palette::palette_device(cpu) {
        return None;
    }
    let hpal = movie_palette(cpu, i, m);
    // A full-screen play has the screen to itself, as in MCIAVI's display
    // mode of its own: its palette is the foreground one, though the
    // window that covers the screen is never the foreground window, so
    // it goes to GDISelectPalette with wBkg FALSE past USER's rules.
    let cover = video(cpu, i).cover;
    let gdi = crate::win32::gdi32::gdi(cpu);
    let covers = cover != 0 && gdi.dc(hdc).is_some_and(|d| d.hwnd == cover);
    let old = if covers {
        palette::gdi_select_palette(cpu, hdc, hpal, false)
    } else {
        let background = video(cpu, i).background as u32;
        palette::select_palette(cpu, &[hdc, hpal, background])
    };
    let old = old.filter(|&o| o != 0)?;
    let changed = palette::realize_posted(cpu, hdc);
    Some((old, changed))
}

/// The window procedure of the devices' windows (`CLASS`, `AVI_CLASS`),
/// and of those that full-screen plays cover the screen with: WM_PAINT
/// draws the frame the device is at again, as MCIAVI's and MCIQTZ's
/// windows do when they are uncovered or the play is stopped, the input
/// of a DirectShow renderer's window goes to its message drain, one in
/// full-screen mode hides the pointer, and the rest goes to
/// DefWindowProcA.
pub fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, msg) = (args[0], args[1]);
    if msg == user32::message::WM_PAINT {
        let painted = mci(cpu).devices.iter().position(|d| {
            let v = &d.video;
            let shows = if v.cover != 0 { v.cover } else { v.hwnd };
            matches!(d.kind, MCI_DEVTYPE_DIGITAL_VIDEO | AVI_VIDEO) && shows == hwnd
        });
        if let Some(i) = painted {
            video(cpu, i).drawn = None;
            draw(cpu, i, None);
        }
    }
    let graph = mci(cpu)
        .devices
        .iter()
        .find(|d| d.graph != 0 && d.video.own == hwnd)
        .map(|d| d.graph);
    if graph.is_some_and(|id| crate::win32::dshow::graph::drained(cpu, id, args)) {
        return Some(0);
    }
    // A device that closes has no graph any more when the WM_CLOSE it
    // posted comes, which destroys the window below.
    if msg == WM_CLOSE
        && let Some(id) = graph
    {
        return crate::win32::dshow::graph::close_asked(cpu, id);
    }
    // A film loses the screen when another window is activated. It gives
    // it up once the activation is done, by a message of its own.
    if msg == WM_ACTIVATE
        && args[2] & 0xFFFF == 0
        && graph.is_some_and(|id| crate::win32::dshow::graph::covers_screen(cpu, id))
    {
        user32::message::post_message(cpu, &[hwnd, WM_MODE_LOST, 0, 0]);
    }
    // Turning the mode off deactivates the film too. The mode may be on
    // again by now, and the film active.
    if msg == WM_MODE_LOST
        && let Some(id) = graph
    {
        let state = user32::user(cpu);
        if state.activation(state.window_queue(hwnd)).active == hwnd {
            return Some(0);
        }
        return crate::win32::dshow::graph::mode_lost(cpu, id);
    }
    // The pointer is hidden over a film that covers the screen.
    if msg == user32::message::WM_SETCURSOR
        && graph.is_some_and(|id| crate::win32::dshow::graph::covers_screen(cpu, id))
    {
        user32::cursor::set(cpu, 0);
        return Some(1);
    }
    user32::defwnd::def_window_proc(cpu, args)
}

/// CreateWindowExA's default place.
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
/// An overlapped window with a caption, a frame and its boxes.
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;

crate::state_fields!(Video {
    hwnd,
    own,
    source,
    dest,
    pos,
    to,
    started,
    repeat,
    sound,
    paused,
    muted,
    volume,
    balance,
    manual_show,
    drawn,
    palette,
    given,
    background,
    cover,
    by_two,
    signal,
    film
} skip {
    media,
    pictures
});

crate::state_fields!(Signal {
    hwnd,
    at,
    user,
    value,
    armed,
    skip_play
});

crate::state_fields!(Call {
    target,
    args,
    strings
});

crate::state_fields!(Calls {
    tid,
    made,
    next,
    element,
    stack,
    child_notify_style
} skip {
    media
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_mci_continuation_reuses_a_completed_call_after_restore() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.set_esp(0x8000);
        let tid = user32::current_tid(&cpu);
        let call = Call {
            target: 0x1234,
            args: vec![7],
            strings: Vec::new(),
        };
        mci(&mut cpu).calls.push(Calls {
            tid,
            made: vec![(call.clone(), 42)],
            ..Calls::default()
        });

        assert_eq!(made_at(&mut cpu, 0x1234, &[7], &[]), Some(42));
        assert_eq!(mci(&mut cpu).calls.len(), 1);
        assert_eq!(*mci(&mut cpu).calls[0].stack, 0x8000);
        command_done(&mut cpu);
        assert!(mci(&mut cpu).calls.is_empty());

        mci(&mut cpu).calls.push(Calls {
            tid,
            next: Some(call),
            ..Calls::default()
        });
        assert_eq!(made_at(&mut cpu, 0xABCD, &[], &[]), None);
        let calls = &mci(&mut cpu).calls;
        assert_eq!(calls.len(), 2);
        assert_eq!(*calls[0].stack, 0);
        assert_eq!(calls[0].next.as_ref().unwrap().target, 0x1234);
    }

    #[test]
    fn legacy_mci_continuation_reuses_an_avi_child_with_the_old_style() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.set_esp(0x8000);
        let target = 0x1234;
        let old_args = [0, 0, 0, window::WS_CHILD];
        let mut new_args = old_args;
        new_args[0] = window::WS_EX_NOPARENTNOTIFY;
        let names = [(1, AVI_CLASS), (2, "TEST.AVI")];

        // A fresh invocation distinguishes both argument lists.
        assert_eq!(made_at(&mut cpu, target, &old_args, &names), None);
        let cached = calls(&mut cpu);
        let original = cached.next.take().unwrap();
        cached.made.push((original, 42));
        assert_eq!(
            made_with_old_args(&mut cpu, target, &new_args, &names, Some(&old_args)),
            None
        );
        let cached = calls(&mut cpu);
        assert!(cached.next.take().is_some());

        // The serialized old call has no notification-style marker.
        *cached.child_notify_style = false;
        assert_eq!(
            made_with_old_args(&mut cpu, target, &new_args, &names, Some(&old_args)),
            Some(42)
        );
        assert!(calls(&mut cpu).next.is_none());
    }

    /// A device playing a film of 136 frames at 15 a second into a
    /// window, from 0, started at 1 s, with the frame `drawn` drawn.
    fn playing(drawn: u32) -> Device {
        let mut d = Device::default();
        let media = Media {
            width: 8,
            height: 8,
            frames: 136,
            rate: (15, 1),
            ..Media::default()
        };
        d.video.to = media.length_ms();
        d.video.media = Some(Arc::new(media));
        d.video.hwnd = 1;
        d.video.started = Some(1_000_000);
        d.video.drawn = Some(drawn);
        d
    }

    #[test]
    fn the_next_frame_is_due_when_it_shows() {
        // Frame 1 starts 66.67 ms in and shows from the 67th millisecond:
        // at 66 ms `draw` would find frame 0 again.
        assert_eq!(next_due(&playing(0)), Some(1_067_000));
        assert_eq!(next_due(&playing(2)), Some(1_200_000));
        // After the last frame, the end.
        assert_eq!(next_due(&playing(135)), Some(1_000_000 + 9_066_000));
    }

    #[test]
    fn a_mark_between_frames_wakes_the_multimedia_thread() {
        let mut d = playing(0);
        d.video.signal.0 = Some(Signal {
            at: 25,
            armed: true,
            ..Signal::default()
        });
        assert_eq!(next_due(&d), Some(1_025_000));
        d.video.signal.0.as_mut().unwrap().armed = false;
        assert_eq!(next_due(&d), Some(1_067_000));
    }
}
