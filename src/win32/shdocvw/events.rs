//! The events a navigation fires, in the order and with the arguments that
//! Windows 98 SE's control gives them (SHDOCVW 5.0.2614 in
//! `fixtures/probe-webbrowser/events-win98se-86box.txt`,
//! `fail-win98se-86box.txt`, `click-win98se-86box.txt` and
//! `props-win98se-86box.txt`), and the task that sends them to the sinks.
//!
//! A navigation is planned as a list of steps when it starts: the events,
//! and between them what the control does, such as showing the new page.
//! The list is kept in the control, so that a save state has it. The task
//! sends each event to every sink, those of DWebBrowserEvents2 in the
//! order they were advised and then those of DWebBrowserEvents, before it
//! goes on to the next. Windows sends the first navigation's first events
//! while Navigate runs and the rest from the message loop, and all of a
//! later navigation's from the message loop: a `YIELD` step posts a
//! message to the control's window, whose procedure goes on with the list.

use super::{
    DISPATCH_METHOD, K_EVENTS, K_ONESHOT, S_OK, V_WEBBROWSER2, VARIANT_FALSE, VARIANT_TRUE,
    VT_BOOL, VT_BSTR, VT_BYREF, VT_DISPATCH, VT_EMPTY, VT_I4, VT_VARIANT, WebBrowser, alloc_bstr,
    browser, iface_for,
};
use crate::cpu::Cpu;
use crate::win32::ole32;
use crate::win32::oleaut32::{self, safearray};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32;

/// One step of a navigation: an event the sinks get, or, from `YIELD` on,
/// something the control does between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Ev {
    pub kind: u32,
    pub a: i32,
    pub b: i32,
    pub text: String,
    pub frame: String,
}

crate::state_fields!(Ev {
    kind,
    a,
    b,
    text,
    frame
});

// Events, with the dispids that DWebBrowserEvents2 gives them.
/// PropertyChange (112) of the property `text`.
pub(super) const PROPERTY: u32 = 1;
/// BeforeNavigate2 (250), or DWebBrowserEvents' BeforeNavigate (100), to
/// `text` in the frame `frame`, of the object `a` (`SELF` or `FRAME`).
pub(super) const BEFORE: u32 = 2;
/// DownloadBegin (106).
pub(super) const DL_BEGIN: u32 = 3;
/// DownloadComplete (104).
pub(super) const DL_DONE: u32 = 4;
/// StatusTextChange (102) to `text`.
pub(super) const STATUS: u32 = 5;
/// ProgressChange (108) of `a` out of `b`.
pub(super) const PROGRESS: u32 = 6;
/// CommandStateChange (105) of the command `a`: CSC_NAVIGATEBACK (2) or
/// CSC_NAVIGATEFORWARD (1), as the history has them then, or -1, which
/// is always FALSE.
pub(super) const COMMAND: u32 = 7;
/// TitleChange (113) to `text`.
pub(super) const TITLE: u32 = 8;
/// NavigateComplete2 (252), or DWebBrowserEvents' NavigateComplete (101).
pub(super) const NAV_DONE: u32 = 9;
/// DocumentComplete (259).
pub(super) const DOC_DONE: u32 = 10;
/// IPropertyNotifySink::OnChanged of DISPID_READYSTATE.
pub(super) const CHANGED: u32 = 11;
/// NewWindow2 (251) for the address `text`.
pub(super) const NEW_WINDOW: u32 = 12;

// What the control does between the events.
/// The rest comes from the message loop.
pub(super) const YIELD: u32 = 20;
/// The new address goes in the history.
pub(super) const HISTORY: u32 = 21;
/// The new page is shown, and the control's address becomes its.
pub(super) const COMMIT: u32 = 22;
/// ReadyState becomes `a`, and Busy `b`.
pub(super) const STATE: u32 = 23;
/// The frame `frame` shows the page at `text`.
pub(super) const FRAME_GO: u32 = 24;
/// The page that is shown goes to the place its new address names.
pub(super) const JUMP: u32 = 25;
/// The page that is shown is read again.
pub(super) const RELOAD: u32 = 26;
/// The navigation goes on to `text` instead.
pub(super) const PENDING: u32 = 27;
/// The control's window gets the focus.
pub(super) const FOCUS: u32 = 28;
/// The rest comes `a` milliseconds later, from a timer.
pub(super) const LATER: u32 = 29;
/// The file is read, after BeforeNavigate2 (1b), and the steps that
/// follow are planned from what it holds: `a` is the ReadyState before
/// the navigation, `b` the `READ_*` flags and `text` the address of the
/// page that is shown.
pub(super) const READ: u32 = 30;
/// The end of the steps that a sink's call started inside an event
/// (`run_now`): the task that took them ends there, returning `b` to the
/// call, and the one that sent the event goes on with its next sink. `a`
/// is 1 for such a call, 0 for one from outside any event, and
/// `RETURN_GO_ON` for one from outside whose sinks started steps that
/// follow it.
pub(super) const RETURN: u32 = 31;

/// `READ`'s flags: the control's first navigation, GoBack or GoForward,
/// and a page that is shown.
pub(super) const READ_FIRST: i32 = 1;
pub(super) const READ_HISTORY: i32 = 2;
pub(super) const READ_SHOWN: i32 = 4;

/// The id of the timer that `LATER` sets on the control's window.
pub(super) const EVENTS_TIMER_ID: u32 = 0x5742_0002;

/// How long the last ProgressChange of a page read from a file waits. In
/// every such navigation of the logs it comes after the probes' 20 ms
/// pump that follows DocumentComplete, and before the 500 ms that the
/// probes wait for more: 100 ms is a value between the two.
const LAST_PROGRESS_MS: i32 = 100;

/// The events' object: the control, or one of its frames.
pub(super) const SELF: i32 = 0;
pub(super) const FRAME: i32 = 1;

const C1: &str = "{265b75c1-4158-11d0-90f6-00c04fd497ea}";
const C0: &str = "{265b75c0-4158-11d0-90f6-00c04fd497ea}";
const P118: &str = "{118D6040-8494-11d2-BBFE-0060977B464C}";
const P04A: &str = "{04AED800-8494-11d2-BBFE-0060977B464C}";
const D0F: &str = "{D0FCA420-D3F5-11CF-B211-00AA004AE837}";
/// The status text of a server found, while the control waits for its
/// answer. The texts are ours; Windows sends its own words at the same
/// places.
const FOUND: &str = "Server located, awaiting its answer...";
const DONE: &str = "Done";
/// The empty page's address.
pub(super) const BLANK: &str = "about:blank";
/// The error page's address in its status texts.
pub(super) const ERROR_PAGE: &str = "res://C:\\WINDOWS\\SYSTEM\\SHDOCLC.DLL/dnserror.htm";
/// The title of the page shown for an address that can't be reached.
pub(super) const CANNOT_FIND: &str = "Address Not Reachable";
/// The error page's picture that Windows reads last, and how many files
/// are left then.
const PICTURE: &str = "res://C:\\WINDOWS\\SYSTEM\\SHDOCLC.DLL/refresh.gif";
const PICTURES_LEFT: i32 = 3;

/// The status text of a picture being read, with `n` files left.
fn pictures(n: i32, url: &str) -> Ev {
    status(&format!("{n} files left. Fetching image {url}..."))
}

/// The status text of a download from `url` that starts.
fn requesting(url: &str) -> Ev {
    status(&format!("Requesting {url}..."))
}

/// The status text of the document from `url` being received.
fn receiving(url: &str) -> Ev {
    status(&format!("Receiving data from {url}..."))
}

/// The status text of a host name being looked up.
fn looking_up(host: &str) -> String {
    format!("Looking up {host}...")
}

/// The status text of the check for a proxy before the first network
/// request.
const PROXY: &str = "Checking how this PC connects to the network...";

fn ev(kind: u32) -> Ev {
    Ev {
        kind,
        ..Ev::default()
    }
}

fn text(kind: u32, s: &str) -> Ev {
    Ev {
        kind,
        text: s.to_string(),
        ..Ev::default()
    }
}

fn status(s: &str) -> Ev {
    text(STATUS, s)
}

fn progress(a: i32, b: i32) -> Ev {
    Ev {
        kind: PROGRESS,
        a,
        b,
        ..Ev::default()
    }
}

fn later(ms: i32) -> Ev {
    Ev {
        kind: LATER,
        a: ms,
        ..Ev::default()
    }
}

fn command(a: i32) -> Ev {
    Ev {
        kind: COMMAND,
        a,
        ..Ev::default()
    }
}

pub(super) fn state(ready: i32, busy: bool) -> Ev {
    Ev {
        kind: STATE,
        a: ready,
        b: busy as i32,
        ..Ev::default()
    }
}

fn before(url: &str, frame: &str, who: i32) -> Ev {
    Ev {
        kind: BEFORE,
        a: who,
        text: url.to_string(),
        frame: frame.to_string(),
        ..Ev::default()
    }
}

fn done(kind: u32, url: &str, who: i32) -> Ev {
    Ev {
        kind,
        a: who,
        text: url.to_string(),
        ..Ev::default()
    }
}

/// NavigateComplete2 or DocumentComplete of the frame `frame`.
fn frame_done(kind: u32, url: &str, frame: &str) -> Ev {
    Ev {
        frame: frame.to_string(),
        ..done(kind, url, FRAME)
    }
}

/// `e`, as a step of the frame `frame`: a frame's BeforeNavigate2 that a
/// sink cancels drops the steps of its frame that follow.
fn of_frame(frame: &str, e: Ev) -> Ev {
    Ev {
        frame: frame.to_string(),
        ..e
    }
}

/// The status text of the page at `url` being opened.
fn opening(url: &str) -> Ev {
    status(&format!("Rendering {url}..."))
}

/// CSC_NAVIGATEBACK and CSC_NAVIGATEFORWARD, as Windows sends them
/// together.
fn pair(v: &mut Vec<Ev>) {
    v.push(command(2));
    v.push(command(1));
}

fn properties(v: &mut Vec<Ev>) {
    for p in [C0, C1, P118, P04A] {
        v.push(text(PROPERTY, p));
    }
}

/// What the events of a navigation to a page name.
#[derive(Clone, Debug, Default)]
pub(super) struct Target {
    /// The address that BeforeNavigate2 and the other events carry.
    pub event_url: String,
    /// The address in the status texts: `file://` and the path for a file.
    pub status_url: String,
    /// The first TitleChange's text: the file's name without extension.
    pub name: String,
    /// The second TitleChange's: the page's title, or the event address.
    pub title: String,
    /// The page's frames: each one's name and the event address of its
    /// page.
    pub frames: Vec<(String, String)>,
}

/// The first steps of a navigation, which run while Navigate does: the
/// ReadyState goes to READYSTATE_LOADING (`props-win98se-86box.txt` and
/// `events-win98se-86box.txt` read 1 after Navigate returns, and 2a shows
/// OnChanged then). Only the first navigation of a control goes on there.
fn head(first: bool) -> Vec<Ev> {
    let mut v = vec![state(1, false), ev(CHANGED)];
    if !first {
        v.push(ev(YIELD));
    }
    v
}

/// A page read from a file (events 1a, 1b, 2a, 1h of
/// `events-win98se-86box.txt`). `first` is the control's first navigation,
/// whose first part runs in Navigate (1a).
pub(super) fn load_plan(t: &Target, first: bool) -> Vec<Ev> {
    // about:blank (10a and 10b of `fail-win98se-86box.txt`) has no status
    // of a found server and ends with other progress. Those navigate the
    // control itself; about:blank through GoBack or GoForward
    // (`history_plan`) or in a frame (`frame_plan`) wasn't probed, and
    // the control sends a file's steps there.
    let blank = t.event_url.eq_ignore_ascii_case(BLANK);
    let mut v = head(first);
    v.push(text(PROPERTY, C1));
    v.push(before(&t.event_url, "", SELF));
    v.push(ev(DL_BEGIN));
    if first {
        v.push(text(PROPERTY, D0F));
    }
    if !blank {
        v.push(status(FOUND));
        v.push(progress(0, 10000));
    }
    v.push(requesting(&t.status_url));
    v.push(receiving(&t.status_url));
    v.push(ev(CHANGED));
    v.push(ev(DL_DONE));
    v.push(status(""));
    properties(&mut v);
    v.push(status(""));
    pair(&mut v);
    if first {
        v.push(ev(YIELD));
    }
    v.push(ev(DL_BEGIN));
    v.push(ev(HISTORY));
    v.push(state(1, true));
    v.push(ev(CHANGED));
    if t.frames.is_empty() {
        pair(&mut v);
        v.push(status(""));
        v.push(opening(&t.status_url));
        pair(&mut v);
        v.push(command(-1));
        v.push(ev(COMMIT));
        v.push(text(TITLE, &t.name));
        v.push(done(NAV_DONE, &t.event_url, SELF));
        v.push(ev(CHANGED));
        v.push(command(-1));
        v.push(text(TITLE, &t.title));
        v.push(status(DONE));
        if blank {
            v.push(progress(-1, 0));
        } else {
            v.push(progress(10000, 10000));
            v.push(progress(-1, 10000));
        }
        v.push(ev(DL_DONE));
        v.push(state(4, false));
        v.push(ev(CHANGED));
        v.push(done(DOC_DONE, &t.event_url, SELF));
        if blank {
            v.push(progress(0, 0));
            if first {
                v.push(command(-1));
            }
            return v;
        }
        v.push(progress(10000, 10000));
        v.push(later(LAST_PROGRESS_MS));
        v.push(progress(0, 0));
        return v;
    }
    // A frameset (1h): the first frame's page is read before the frameset
    // is shown, the others' after it.
    let (first_name, first_url) = &t.frames[0];
    let rest = &t.frames[1..];
    let part = 1_000_000 / (t.frames.len() as i32 + 1) / 100 * 100;
    v.push(before(first_url, first_name, FRAME));
    v.push(ev(DL_DONE));
    pair(&mut v);
    v.push(progress(part, 1_000_000));
    pair(&mut v);
    pair(&mut v);
    v.push(frame_done(NAV_DONE, first_url, first_name));
    pair(&mut v);
    v.push(status(""));
    v.push(opening(&t.status_url));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(COMMIT));
    v.push(text(TITLE, &t.name));
    v.push(done(NAV_DONE, &t.event_url, SELF));
    v.push(ev(CHANGED));
    for (name, url) in rest {
        v.push(before(url, name, FRAME));
        pair(&mut v);
        v.push(of_frame(name, opening(&status_url_of(url))));
    }
    v.push(frame_done(DOC_DONE, first_url, first_name));
    pair(&mut v);
    v.push(status(""));
    pair(&mut v);
    for (name, url) in rest {
        v.push(frame_done(NAV_DONE, url, name));
        v.push(of_frame(name, opening(&t.status_url)));
        v.push(frame_done(DOC_DONE, url, name));
    }
    v.push(status(DONE));
    v.push(progress(1_000_000, 1_000_000));
    v.push(progress(-1, 1_000_000));
    v.push(ev(DL_DONE));
    v.push(text(TITLE, &t.title));
    v.push(state(4, false));
    v.push(ev(CHANGED));
    v.push(done(DOC_DONE, &t.event_url, SELF));
    v.push(progress(1_000_000, 1_000_000));
    for _ in 0..t.frames.len() + 1 {
        v.push(command(-1));
    }
    v.push(later(LAST_PROGRESS_MS));
    v.push(progress(0, 0));
    v
}

/// A mailto: address (10c of `fail-win98se-86box.txt`): Windows hands it
/// to the mail program. The control keeps its page and address, its
/// ReadyState stays at 1, and no NavigateComplete2 or DocumentComplete
/// comes. Two status texts "Done" end it, the first sent to the control
/// from another thread and the second from its message loop. On Windows
/// they came once the probe had closed the mail program's window, some
/// 18 seconds later; with no mail program here, they come from the
/// message loop once the rest is sent.
pub(super) fn mail_plan(url: &str, first: bool) -> Vec<Ev> {
    let mut v = head(first);
    v.push(text(PROPERTY, C1));
    v.push(before(url, "", SELF));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(DL_DONE));
    v.push(status(""));
    properties(&mut v);
    v.push(status(""));
    pair(&mut v);
    v.push(command(-1));
    v.push(command(-1));
    v.extend([ev(YIELD), status(DONE), ev(YIELD), status(DONE)]);
    v
}

/// An ftp: address (10e): Windows shows the server as a folder, with no
/// status texts or progress, and the control stays not busy.
pub(super) fn ftp_plan(url: &str, first: bool) -> Vec<Ev> {
    let mut v = head(first);
    v.push(text(PROPERTY, C1));
    v.push(before(url, "", SELF));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(ev(DL_DONE));
    v.push(ev(HISTORY));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(COMMIT));
    v.push(text(TITLE, url));
    v.push(done(NAV_DONE, url, SELF));
    v.push(state(4, false));
    v.push(ev(CHANGED));
    v.push(done(DOC_DONE, url, SELF));
    v
}

/// The status address of a frame's page, given by its event address.
fn status_url_of(event_url: &str) -> String {
    if event_url.len() >= 2 && event_url.as_bytes()[1] == b':' {
        format!("file://{event_url}")
    } else {
        event_url.to_string()
    }
}

/// A network address, which can't be reached: the error page shows, and
/// the address stays the control's (8a with Offline FALSE, 8b with TRUE,
/// in `fail-win98se-86box.txt`). `detect` is the process's first
/// address looked up online: only 8a has the status text of the check for
/// a proxy, and GoHome and GoSearch (8d, 8e), online after it, don't.
pub(super) fn network_plan(
    url: &str,
    host: &str,
    online: bool,
    detect: bool,
    first: bool,
) -> Vec<Ev> {
    let finding = looking_up(host);
    let mut v = head(first);
    v.push(text(PROPERTY, C1));
    v.push(before(url, "", SELF));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    if online && detect {
        v.push(command(-1));
        v.push(status(&finding));
        v.push(progress(100, 10000));
        v.push(status(PROXY));
    }
    v.push(status(&finding));
    v.push(progress(100, 10000));
    v.push(ev(DL_DONE));
    v.push(status(""));
    v.push(progress(10000, 10000));
    v.push(progress(10000, 10000));
    properties(&mut v);
    v.push(ev(DL_BEGIN));
    v.push(requesting(ERROR_PAGE));
    v.push(receiving(ERROR_PAGE));
    v.push(ev(CHANGED));
    v.push(ev(DL_DONE));
    v.push(status(""));
    properties(&mut v);
    v.push(status(""));
    v.push(status(""));
    if first {
        v.push(ev(YIELD));
    }
    v.push(ev(DL_BEGIN));
    v.push(ev(HISTORY));
    v.push(state(1, true));
    v.push(ev(CHANGED));
    pair(&mut v);
    v.push(status(""));
    v.push(opening(ERROR_PAGE));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(COMMIT));
    v.push(text(TITLE, url));
    v.push(done(NAV_DONE, url, SELF));
    v.push(ev(CHANGED));
    if online {
        v.push(command(-1));
        v.push(text(TITLE, CANNOT_FIND));
    }
    v.push(pictures(PICTURES_LEFT, PICTURE));
    v.push(progress(583_300, 1_000_000));
    v.push(status(DONE));
    v.push(progress(-1, 1_000_000));
    v.push(ev(DL_DONE));
    if !online {
        v.push(text(TITLE, CANNOT_FIND));
    }
    v.push(state(4, false));
    v.push(ev(CHANGED));
    v.push(done(DOC_DONE, url, SELF));
    v.push(progress(583_300, 1_000_000));
    if !online {
        v.push(command(-1));
    }
    v.push(progress(0, 0));
    v
}

/// A file that isn't there (8c in `fail-win98se-86box.txt`): the
/// navigation to it ends, with a DocumentComplete for the page that is
/// still shown, `shown`, if there is one, and `ready` its ReadyState
/// again; then the control goes to the error page at `error_url`, whose
/// address names the file.
pub(super) fn missing_plan(
    path: &str,
    shown: Option<&str>,
    ready: i32,
    error_url: &str,
    first: bool,
) -> Vec<Ev> {
    let mut v = head(first);
    v.push(text(PROPERTY, C1));
    v.push(before(path, "", SELF));
    v.push(ev(DL_BEGIN));
    v.push(status(FOUND));
    v.push(progress(0, 10000));
    v.push(ev(DL_DONE));
    v.push(status(""));
    v.push(progress(10000, 10000));
    v.push(progress(10000, 10000));
    properties(&mut v);
    v.push(progress(0, 0));
    pair(&mut v);
    v.push(command(-1));
    v.push(state(ready, false));
    if let Some(shown) = shown {
        v.push(done(DOC_DONE, shown, SELF));
    }
    pair(&mut v);
    v.push(text(PENDING, error_url));
    v.push(text(PROPERTY, C1));
    v.push(before(error_url, "", SELF));
    v.push(ev(DL_BEGIN));
    v.push(requesting(ERROR_PAGE));
    v.push(receiving(ERROR_PAGE));
    v.push(ev(CHANGED));
    v.push(ev(DL_DONE));
    v.push(status(""));
    properties(&mut v);
    v.push(status(""));
    pair(&mut v);
    if first {
        v.push(ev(YIELD));
    }
    v.push(ev(DL_BEGIN));
    v.push(ev(HISTORY));
    v.push(state(1, true));
    v.push(ev(CHANGED));
    pair(&mut v);
    v.push(status(""));
    v.push(opening(ERROR_PAGE));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(COMMIT));
    // READYSTATE_INTERACTIVE at NavigateComplete2 (8c).
    v.push(state(3, true));
    v.push(text(TITLE, CANNOT_FIND));
    v.push(done(NAV_DONE, error_url, SELF));
    v.push(ev(CHANGED));
    v.push(pictures(PICTURES_LEFT, PICTURE));
    v.push(progress(583_300, 1_000_000));
    v.push(status(DONE));
    v.push(progress(1_000_000, 1_000_000));
    v.push(progress(-1, 1_000_000));
    v.push(ev(DL_DONE));
    v.push(text(TITLE, CANNOT_FIND));
    v.push(state(4, false));
    v.push(ev(CHANGED));
    v.push(done(DOC_DONE, error_url, SELF));
    v.push(progress(1_000_000, 1_000_000));
    v.push(command(-1));
    v.push(later(LAST_PROGRESS_MS));
    v.push(progress(0, 0));
    v
}

/// GoBack and GoForward (1d's "first GoBack from C" and GoForward): the
/// page is read again, without the download's events.
pub(super) fn history_plan(t: &Target) -> Vec<Ev> {
    // GoBack and GoForward send the Back and Forward states twice before
    // they return, as they are before the move.
    let mut v = vec![state(1, false), ev(CHANGED)];
    pair(&mut v);
    pair(&mut v);
    v.push(ev(YIELD));
    v.push(text(PROPERTY, C1));
    v.push(before(&t.event_url, "", SELF));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(ev(HISTORY));
    v.push(state(1, true));
    pair(&mut v);
    v.push(status(""));
    v.push(opening(&t.status_url));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(COMMIT));
    v.push(text(TITLE, &t.name));
    v.push(done(NAV_DONE, &t.event_url, SELF));
    v.push(ev(CHANGED));
    v.push(command(-1));
    v.push(text(TITLE, &t.title));
    v.push(status(DONE));
    v.push(progress(-1, 0));
    v.push(ev(DL_DONE));
    v.push(state(4, false));
    v.push(ev(CHANGED));
    v.push(done(DOC_DONE, &t.event_url, SELF));
    v.push(progress(0, 0));
    v
}

/// A place in the page that is shown (6b and 6c): the page stays, and
/// Busy stays FALSE.
pub(super) fn fragment_plan(t: &Target) -> Vec<Ev> {
    let mut v = head(false);
    v.push(text(PROPERTY, C1));
    v.push(before(&t.event_url, "", SELF));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(status(""));
    v.push(ev(DL_DONE));
    v.push(ev(HISTORY));
    pair(&mut v);
    v.push(command(-1));
    v.push(ev(JUMP));
    v.push(text(TITLE, &t.name));
    v.push(done(NAV_DONE, &t.event_url, SELF));
    v.push(state(4, false));
    v.push(done(DOC_DONE, &t.event_url, SELF));
    v.push(command(-1));
    v
}

/// A page for the frame `frame` of the frameset that is shown (1i): the
/// control's own address and ReadyState stay. `go` is the address that the
/// frame keeps.
pub(super) fn frame_plan(frame: &str, t: &Target, go: &str) -> Vec<Ev> {
    let mut v = vec![ev(YIELD)];
    v.push(before(&t.event_url, frame, FRAME));
    v.push(ev(DL_BEGIN));
    v.push(status(FOUND));
    v.push(requesting(&t.status_url));
    v.push(receiving(&t.status_url));
    v.push(ev(DL_DONE));
    v.push(status(""));
    v.push(status(""));
    pair(&mut v);
    v.push(opening(&t.status_url));
    v.push(ev(DL_BEGIN));
    pair(&mut v);
    v.push(status(""));
    pair(&mut v);
    v.push(Ev {
        kind: FRAME_GO,
        text: go.to_string(),
        frame: frame.to_string(),
        ..Ev::default()
    });
    v.push(done(NAV_DONE, &t.event_url, FRAME));
    v.push(status(DONE));
    v.push(ev(DL_DONE));
    v.push(done(DOC_DONE, &t.event_url, FRAME));
    v.push(command(-1));
    // All of it is the frame's: its BeforeNavigate2 cancelled, the frame
    // keeps its page and nothing more comes.
    v.into_iter()
        .map(|e| match e.kind {
            YIELD => e,
            _ => of_frame(frame, e),
        })
        .collect()
}

/// Refresh and Refresh2 (6d and 6e): the page is read again, with no
/// BeforeNavigate2, NavigateComplete2 or DocumentComplete.
pub(super) fn refresh_plan(status_url: &str, title: &str) -> Vec<Ev> {
    vec![
        ev(YIELD),
        status(""),
        opening(status_url),
        ev(DL_BEGIN),
        ev(RELOAD),
        status(DONE),
        progress(-1, 0),
        ev(DL_DONE),
        text(TITLE, title),
        command(-1),
    ]
}

/// NewWindow2, then DWebBrowserEvents' NewWindow with the address and
/// `target`, the frame name that Navigate was given (1j to 1o), or its
/// FrameNewWindow when `who` is `FRAME`, for a link in a frame
/// (`click-win98se-86box.txt`, 7e).
fn new_window_ev(url: &str, target: &str, who: i32) -> Ev {
    Ev {
        a: who,
        frame: target.to_string(),
        ..text(NEW_WINDOW, url)
    }
}

/// A navigation to a new window (1j to 1m): NewWindow2 while Navigate
/// runs, then a CommandStateChange from the message loop. Opening the
/// window is #4461's.
pub(super) fn new_window_plan(url: &str, target: &str, who: i32) -> Vec<Ev> {
    vec![new_window_ev(url, target, who), ev(YIELD), command(-1)]
}

/// A navigation to a new window that a sink starts inside an event (1p):
/// NewWindow2 before the call returns, and no CommandStateChange of its
/// own after it.
pub(super) fn new_window_now(url: &str, target: &str, who: i32) -> Vec<Ev> {
    vec![new_window_ev(url, target, who), ev(RETURN)]
}

/// GoBack or GoForward with nowhere to go, on a control that has
/// navigated (14 of `props-win98se-86box.txt`): the Back and Forward
/// states before the call returns `result`.
pub(super) fn cannot_go(result: u32) -> Vec<Ev> {
    let mut v = Vec::new();
    pair(&mut v);
    v.push(Ev {
        kind: RETURN,
        b: result as i32,
        ..Ev::default()
    });
    v
}

/// The steps of a navigation to a file up to its BeforeNavigate2, then
/// `READ`, which reads the file and plans the rest with `rest_of`.
pub(super) fn read_first(plan: Vec<Ev>, read: Ev) -> Vec<Ev> {
    let mut v = plan;
    let at = v.iter().position(|e| e.kind == BEFORE).map_or(v.len(), |at| at + 1);
    v.truncate(at);
    v.push(read);
    v
}

/// The steps of `plan` that follow its first BeforeNavigate2: what comes
/// after `READ`.
pub(super) fn rest_of(plan: Vec<Ev>) -> Vec<Ev> {
    let at = plan.iter().position(|e| e.kind == BEFORE).map_or(0, |at| at + 1);
    plan.into_iter().skip(at).collect()
}

/// Stop (props test 10): a CommandStateChange from the message loop.
pub(super) fn stop_plan() -> Vec<Ev> {
    vec![ev(YIELD), command(-1)]
}

/// What follows a BeforeNavigate2 that a sink cancelled (1n): the page
/// that is still shown, `shown`, gets a DocumentComplete again.
pub(super) fn cancelled_plan(shown: Option<&str>) -> Vec<Ev> {
    let mut v = Vec::new();
    if let Some(shown) = shown {
        v.push(done(DOC_DONE, shown, SELF));
    }
    pair(&mut v);
    v.push(command(-1));
    v
}

/// Whose an event is: a DWebBrowserEvents2 sink's, a DWebBrowserEvents
/// sink's or an IPropertyNotifySink's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    V2,
    V1,
    Notify,
}

impl Who {
    fn of(code: u32) -> Who {
        match code >> 16 {
            0 => Who::V2,
            1 => Who::V1,
            _ => Who::Notify,
        }
    }

    fn code(self) -> u32 {
        match self {
            Who::V2 => 0,
            Who::V1 => 1,
            Who::Notify => 2,
        }
    }
}

/// The sinks advised as `who`'s, by cookie: 0 where one was unadvised.
fn sink_list(b: &WebBrowser, who: Who) -> &[u32] {
    match who {
        Who::V2 => &b.sinks_events2,
        Who::V1 => &b.sinks_events,
        Who::Notify => &b.sinks_prop,
    }
}

/// The sinks that get `e`, in the order they get it: DWebBrowserEvents2's
/// before DWebBrowserEvents', except for CommandStateChange (2a of
/// `events-win98se-86box.txt`), each in the order it was advised (5).
/// DWebBrowserEvents has no DocumentComplete. A frame's BeforeNavigate2
/// and NavigateComplete2 are its FrameBeforeNavigate and
/// FrameNavigateComplete, and NewWindow2 its NewWindow (1h to 1q). Each
/// is given as its list and place there (`who << 16 | place`), and the
/// sink.
fn sinks_for(b: &WebBrowser, e: &Ev) -> Vec<(u32, u32)> {
    let live = |who: Who| {
        sink_list(b, who)
            .iter()
            .enumerate()
            .filter(|&(_, &s)| s != 0)
            .map(|(at, &s)| (who.code() << 16 | at as u32, s))
            .collect::<Vec<_>>()
    };
    if e.kind == CHANGED {
        return live(Who::Notify);
    }
    let v2 = live(Who::V2);
    let v1 = if e.kind == DOC_DONE {
        Vec::new()
    } else {
        live(Who::V1)
    };
    if e.kind == COMMAND {
        [v1, v2].concat()
    } else {
        [v2, v1].concat()
    }
}

/// Whether `sink` is still advised at the place `code` names. A sink that
/// an earlier one unadvised in the same event doesn't get it, and one
/// advised in it doesn't either.
fn still_advised(b: &WebBrowser, code: u32, sink: u32) -> bool {
    let place = (code & 0xFFFF) as usize;
    sink_list(b, Who::of(code)).get(place) == Some(&sink)
}

/// Whether going back and forward can be done, as the history has it
/// then: a navigation's address goes in it in the middle of its events
/// (`events-win98se-86box.txt`, 1b and 1e).
pub(super) fn can_go(b: &WebBrowser) -> (bool, bool) {
    let back = b.history_pos > 0;
    let forward = b.history_pos + 1 < b.history.len();
    (back, forward)
}

// The task's variables.
const V_SLOT: usize = 1;
const V_GEN: usize = 2;
/// The next of the event's sinks.
const V_SINK: usize = 3;
/// The event's text as a BSTR and an empty BSTR, for the arguments
/// passed by value.
const V_TEXT: usize = 4;
const V_EMPTY: usize = 5;
/// Whether a command can be done.
const V_FLAG: usize = 6;
/// The VARIANTs of `CLEARED` that the last sink could change, one bit
/// each: they are cleared before the next sink gets fresh ones.
const V_CLEAR: usize = 7;
/// The last sink cancelled BeforeNavigate2.
const V_CANCELLED: usize = 8;
/// The object that NewWindow2 gave, until it is released, and whether
/// that was done.
const V_OBJ: usize = 9;
const V_NEW_WINDOW_DONE: usize = 10;
/// The sinks of the event, as `sinks_for` gives them when it starts: their
/// number, then a pair of variables for each.
const V_COUNT: usize = 11;
const V_LIST: usize = 12;

// The steps it goes on at.
const STEP_BEFORE: u16 = 1;
const STEP_ACT: u16 = 2;
const STEP_SINK: u16 = 3;
const STEP_CLEARED: u16 = 4;
const STEP_NAVIGATED: u16 = 5;
const STEP_RELEASED: u16 = 6;

// Its scratch space: DISPPARAMS, the arguments, and what they point to.
const SCRATCH: u32 = 320;
const DP: u32 = 0;
const ARGS: u32 = 16;
const URL_VAR: u32 = 128;
const FLAGS_VAR: u32 = 144;
const FRAME_VAR: u32 = 160;
const POST_OUTER: u32 = 176;
const POST_INNER: u32 = 192;
const HEADERS_VAR: u32 = 208;
const CANCEL: u32 = 224;
const PPDISP: u32 = 228;
const IID_NULL: u32 = 240;
/// The BSTR of the frame's name that BeforeNavigate2, FrameBeforeNavigate
/// and NewWindow pass, or 0 for none.
const NAME: u32 = 256;
/// What the call returns once the steps after its `RETURN_GO_ON` are
/// taken, and whether there is one (`finish`).
const RESULT: u32 = 260;
const KEPT: u32 = 264;

/// The VARIANTs that a sink gets by reference, which it can change: VB's
/// `URL = LCase(URL)` frees the BSTR that was there.
const CLEARED: [u32; 6] = [
    URL_VAR,
    FLAGS_VAR,
    FRAME_VAR,
    POST_OUTER,
    POST_INNER,
    HEADERS_VAR,
];
const CLEAR_URL: u32 = 1;
const CLEAR_POST: u32 = 1 << 4;
const CLEAR_ALL: u32 = (1 << CLEARED.len()) - 1;

/// The private message that the control's window gets to go on with
/// the list.
pub(super) const WM_EVENTS: u32 = 0x0400 + 0x5744;

/// Send the control's events from the front of its list on, until the
/// list ends or a `YIELD` leaves the rest to the message loop. What
/// Navigate or the window procedure that runs it returns.
pub(super) fn run(cpu: &mut Cpu, slot: usize) -> Option<u32> {
    let Some(list) = browser(cpu, slot).map(|b| b.event_gen) else {
        return Some(S_OK);
    };
    let vars = vec![K_EVENTS, slot as u32, list];
    task::start(cpu, task::SHDOCVW, vars, SCRATCH)
}

/// Give the control the steps `plan` in place of those it hasn't taken,
/// and take them.
pub(super) fn start(cpu: &mut Cpu, slot: usize, plan: Vec<Ev>) -> Option<u32> {
    super::state(cpu).renumber(slot);
    if let Some(b) = browser(cpu, slot) {
        b.events = plan.into();
        // The last navigation's `LATER` timer would run these early.
        let hwnd = b.hwnd;
        if hwnd != 0 {
            user32::message::kill_timer(cpu, &[hwnd, EVENTS_TIMER_ID]);
        }
    }
    run(cpu, slot)
}

/// Whether the control is sending an event, one whose sink may be what
/// calls it now.
pub(super) fn firing(cpu: &mut Cpu, slot: usize) -> bool {
    browser(cpu, slot).is_some_and(|b| b.firing_gen != 0 && b.firing_gen == b.event_gen)
}

/// Take the steps `steps`, which end with `RETURN`, before the event
/// that is being sent goes on, as a call that a sink makes inside it
/// does on Windows (1p).
pub(super) fn run_now(cpu: &mut Cpu, slot: usize, steps: Vec<Ev>) -> Option<u32> {
    let Some(b) = browser(cpu, slot) else {
        return Some(S_OK);
    };
    // `RETURN` leaves the control sending an event only if it was.
    let was_firing = b.firing_gen != 0 && b.firing_gen == b.event_gen;
    for mut e in steps.into_iter().rev() {
        if e.kind == RETURN {
            e.a = was_firing as i32;
        }
        b.events.push_front(e);
    }
    run(cpu, slot)
}

/// The frame plan's steps after its BeforeNavigate2, where its
/// `FRAME_GO` is among them and how many there are (`frame_plan`).
const FRAME_GO_AT: usize = 16;
const FRAME_REST: usize = 22;

/// The steps of the frame whose BeforeNavigate2 is being sent, `rest`
/// (those after it), and the frame plan `plan` of another frame that a
/// sink of that event started, as Windows interleaves them (1q): each
/// frame's first steps, then each one's page, then their last steps.
/// None when they aren't two frame plans as `frame_plan` makes them.
pub(super) fn merge_frames(rest: &[Ev], plan: &[Ev]) -> Option<Vec<Ev>> {
    let first = &rest.first()?.frame;
    let other = &plan.get(1)?.frame;
    let frame_plan = |v: &[Ev], frame: &str| {
        v.iter().all(|e| e.frame == *frame) && v[FRAME_GO_AT].kind == FRAME_GO
    };
    if first.is_empty()
        || first == other
        || rest.len() < FRAME_REST
        || plan.len() != FRAME_REST + 2
        || plan[0].kind != YIELD
        || !frame_plan(&rest[..FRAME_REST], first)
        || !frame_plan(&plan[2..], other)
    {
        return None;
    }
    let (l, r) = (&rest[..FRAME_REST], &plan[2..]);
    let mut v = l[..9].to_vec();
    v.extend_from_slice(&plan[1..2]);
    v.extend_from_slice(&r[..9]);
    v.extend_from_slice(&l[9..18]);
    v.extend_from_slice(&r[11..18]);
    v.extend([l[21].clone(), r[21].clone(), l[18].clone(), l[19].clone()]);
    v.extend([l[20].clone(), r[20].clone()]);
    v.extend_from_slice(&rest[FRAME_REST..]);
    Some(v)
}

/// Take the steps `plan` before those that the control hasn't taken,
/// which stay: a navigation of a frame or to a new window doesn't stop
/// the one of the page. Inside an event, they come after it, and a
/// frame's that a sink of another frame's BeforeNavigate2 starts goes
/// along with that frame's (1q).
pub(super) fn insert(cpu: &mut Cpu, slot: usize, plan: Vec<Ev>) -> Option<u32> {
    let Some(b) = browser(cpu, slot) else {
        return Some(S_OK);
    };
    if b.events.is_empty() {
        return start(cpu, slot, plan);
    }
    let firing = b.firing_gen == b.event_gen;
    if firing && b.events.front().is_some_and(|e| e.kind == BEFORE && e.a == FRAME) {
        let rest: Vec<Ev> = b.events.iter().skip(1).cloned().collect();
        if let Some(merged) = merge_frames(&rest, &plan) {
            b.events.truncate(1);
            b.events.extend(merged);
            return Some(S_OK);
        }
    }
    let at = insert_at(&mut b.events, firing);
    for (i, e) in plan.into_iter().enumerate() {
        b.events.insert(at + i, e);
    }
    if firing {
        // The task that sends the event goes on with these.
        return Some(S_OK);
    }
    run(cpu, slot)
}

/// Where `insert` puts its steps in `events`: at the front, or while an
/// event is sent, after it. A sink's call inside that event may have put
/// steps before it that end with `RETURN` (`run_now`), and the event
/// that one of their sinks gets is being sent then: the steps go after
/// the event whose sink made the first such call, so that each `RETURN`
/// still ends the task that took its steps.
///
/// When that first call came from outside any event (PutProperty, or
/// GoBack with nowhere to go, called by the program), its `RETURN` ends
/// the only task there is: the steps go right after it, and it is marked
/// `RETURN_GO_ON`, so that the task takes them before the call returns.
fn insert_at(events: &mut std::collections::VecDeque<Ev>, firing: bool) -> usize {
    if !firing {
        return 0;
    }
    match events.iter().rposition(|e| e.kind == RETURN) {
        Some(at) if events[at].a != 1 => {
            events[at].a = RETURN_GO_ON;
            at + 1
        }
        last_return => last_return.map_or(1, |at| at + 2).min(events.len()),
    }
}

/// A `RETURN`'s `a` for the end of a call from outside any event whose
/// sinks started steps that come after it (`insert_at`).
const RETURN_GO_ON: i32 = 2;

/// The task's end: the result that a `RETURN_GO_ON` kept, or S_OK.
fn finish(cpu: &mut Cpu, t: &mut Task) -> Next {
    free_temps(cpu, t);
    if cpu.bus.guest_read_32(t.scratch + KEPT) != 0 {
        return Next::Done(cpu.bus.guest_read_32(t.scratch + RESULT));
    }
    Next::Done(S_OK)
}

fn free_temps(cpu: &mut Cpu, t: &mut Task) {
    for i in [V_TEXT, V_EMPTY] {
        let s = t.var(i);
        if s != 0 {
            oleaut32::free_bstr(cpu, s);
            t.set(i, 0);
        }
    }
    let name = cpu.bus.guest_read_32(t.scratch + NAME);
    if name != 0 {
        oleaut32::free_bstr(cpu, name);
        cpu.bus.guest_write_32(t.scratch + NAME, 0);
    }
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let slot = t.var(V_SLOT) as usize;
    let list = t.var(V_GEN);
    loop {
        let back_from = std::mem::replace(&mut t.step, 0);
        if back_from == STEP_BEFORE && cpu.bus.guest_read_16(t.scratch + CANCEL) != 0 {
            t.set(V_CANCELLED, 1);
        }
        if back_from == STEP_NAVIGATED {
            let obj = t.var(V_OBJ);
            t.set(V_OBJ, 0);
            if let Some(release) = ole32::method(cpu, obj, 2) {
                return Next::call(release, &[obj], STEP_RELEASED);
            }
        }
        // What the last sink left in the arguments it got by reference
        // is cleared: ours, or what it put there.
        let mask = t.var(V_CLEAR);
        if mask != 0 {
            let bit = mask.trailing_zeros();
            t.set(V_CLEAR, mask & !(1 << bit));
            let at = t.scratch + CLEARED[bit as usize];
            return Next::call(oleaut32::address_of("VariantClear"), &[at], STEP_CLEARED);
        }
        if !browser(cpu, slot).is_some_and(|b| b.event_gen == list) {
            // Gone, or another navigation took the list.
            return finish(cpu, t);
        }
        if t.var(V_CANCELLED) != 0 {
            t.set(V_CANCELLED, 0);
            free_temps(cpu, t);
            t.set(V_SINK, 0);
            if let Some(hwnd) = super::cancel_navigation(cpu, slot) {
                let invalidate = super::user32_fn(cpu, "InvalidateRect");
                return Next::call(invalidate, &[hwnd, 0, 1], STEP_ACT);
            }
            continue;
        }
        let Some(b) = browser(cpu, slot) else {
            return finish(cpu, t);
        };
        b.firing_gen = list;
        let Some(e) = b.events.front().cloned() else {
            b.firing_gen = 0;
            return finish(cpu, t);
        };
        if e.kind >= YIELD {
            b.events.pop_front();
            if e.kind == RETURN {
                if e.a != 1 {
                    b.firing_gen = 0;
                }
                if e.a == RETURN_GO_ON && !b.events.is_empty() {
                    // The steps that a sink started come before the call
                    // returns, as they would from a call of its own.
                    cpu.bus.guest_write_32(t.scratch + RESULT, e.b as u32);
                    cpu.bus.guest_write_32(t.scratch + KEPT, 1);
                    continue;
                }
                free_temps(cpu, t);
                return Next::Done(e.b as u32);
            }
            if e.kind == YIELD || e.kind == LATER {
                let hwnd = b.hwnd;
                if hwnd != 0 {
                    b.firing_gen = 0;
                    if e.kind == YIELD {
                        user32::message::post_message(cpu, &[hwnd, WM_EVENTS, 0, 0]);
                    } else {
                        let ms = e.a as u32;
                        user32::message::set_timer(cpu, &[hwnd, EVENTS_TIMER_ID, ms, 0]);
                    }
                    return finish(cpu, t);
                }
                continue;
            }
            if let Some(hwnd) = super::act(cpu, slot, &e) {
                let f = if e.kind == FOCUS {
                    "SetFocus"
                } else {
                    "InvalidateRect"
                };
                let args: &[u32] = if e.kind == FOCUS {
                    &[hwnd]
                } else {
                    &[hwnd, 0, 1]
                };
                return Next::call(super::user32_fn(cpu, f), args, STEP_ACT);
            }
            continue;
        }
        let idx = t.var(V_SINK) as usize;
        if idx == 0 {
            prepare(cpu, slot, t, &e);
        }
        if idx >= t.var(V_COUNT) as usize {
            if e.kind == NEW_WINDOW && t.var(V_NEW_WINDOW_DONE) == 0 {
                t.set(V_NEW_WINDOW_DONE, 1);
                if let Some(next) = new_window(cpu, t) {
                    return next;
                }
            }
            if let Some(b) = browser(cpu, slot) {
                b.events.pop_front();
            }
            free_temps(cpu, t);
            t.set(V_SINK, 0);
            t.set(V_NEW_WINDOW_DONE, 0);
            continue;
        }
        t.set(V_SINK, (idx + 1) as u32);
        let (code, sink) = (t.var(V_LIST + 2 * idx), t.var(V_LIST + 2 * idx + 1));
        if !browser(cpu, slot).is_some_and(|b| still_advised(b, code, sink)) {
            continue;
        }
        // NewWindow comes only when no sink of NewWindow2 cancelled it
        // (1l) or gave an object. Windows wasn't probed with an object
        // given: the control leaves NewWindow out then too.
        if e.kind == NEW_WINDOW
            && Who::of(code) == Who::V1
            && (cpu.bus.guest_read_16(t.scratch + CANCEL) != 0
                || cpu.bus.guest_read_32(t.scratch + PPDISP) != 0)
        {
            continue;
        }
        if let Some(next) = call(cpu, slot, t, &e, sink, Who::of(code)) {
            return next;
        }
    }
}

/// What the sinks of `e` share: its strings, whether a command can be
/// done, and the sinks that get it, as they are when it starts.
fn prepare(cpu: &mut Cpu, slot: usize, t: &mut Task, e: &Ev) {
    if matches!(
        e.kind,
        PROPERTY | BEFORE | STATUS | TITLE | NAV_DONE | DOC_DONE | NEW_WINDOW
    ) {
        let s = alloc_bstr(cpu, &e.text);
        t.set(V_TEXT, s);
    }
    if matches!(e.kind, BEFORE | NEW_WINDOW) {
        let s = alloc_bstr(cpu, "");
        t.set(V_EMPTY, s);
        let name = super::frame_name(&e.frame);
        let s = if name.is_empty() {
            0
        } else {
            alloc_bstr(cpu, name)
        };
        cpu.bus.guest_write_32(t.scratch + NAME, s);
    }
    if e.kind == COMMAND {
        let (back, forward) = browser(cpu, slot).map_or((false, false), |b| can_go(b));
        let on = match e.a {
            2 => back,
            1 => forward,
            _ => false,
        };
        t.set(V_FLAG, on as u32);
    }
    let sinks = browser(cpu, slot).map(|b| sinks_for(b, e)).unwrap_or_default();
    t.vars.truncate(V_LIST);
    t.set(V_COUNT, sinks.len() as u32);
    for (code, sink) in sinks {
        t.vars.extend([code, sink]);
    }
    cpu.bus.guest_write_16(t.scratch + CANCEL, 0);
    cpu.bus.guest_write_32(t.scratch + PPDISP, 0);
}

/// After NewWindow2's sinks: the object that one gave in ppDisp, with
/// Cancel FALSE, goes to the address, as Windows sends a browser that a
/// host gives there, and is released. With no object nothing opens: a
/// window of the control's own is #4461's.
fn new_window(cpu: &mut Cpu, t: &mut Task) -> Option<Next> {
    let s = t.scratch;
    let obj = cpu.bus.guest_read_32(s + PPDISP);
    if obj == 0 {
        return None;
    }
    let cancel = cpu.bus.guest_read_16(s + CANCEL) != 0;
    if !cancel && let Some(invoke) = ole32::method(cpu, obj, 6) {
        t.set(V_OBJ, obj);
        // Navigate (104) with the address, its only argument.
        variant(cpu, s + ARGS, VT_BSTR, t.var(V_TEXT));
        cpu.bus.guest_fill(s + DP, 16, 0);
        cpu.bus.guest_write_32(s + DP, s + ARGS);
        cpu.bus.guest_write_32(s + DP + 8, 1);
        cpu.bus.guest_fill(s + IID_NULL, 16, 0);
        let args = [obj, 104, s + IID_NULL, 0, DISPATCH_METHOD, s + DP, 0, 0, 0];
        return Some(Next::call(invoke, &args, STEP_NAVIGATED));
    }
    let release = ole32::method(cpu, obj, 2)?;
    Some(Next::call(release, &[obj], STEP_RELEASED))
}

/// Write a VARIANT of the type `vt` that holds `value` at `at`.
fn variant(cpu: &mut Cpu, at: u32, vt: u16, value: u32) {
    cpu.bus.guest_fill(at, 16, 0);
    cpu.bus.guest_write_16(at, vt);
    cpu.bus.guest_write_32(at + 8, value);
}

/// A new SAFEARRAY of the program's post data for BeforeNavigate2, or 0.
fn post_array(cpu: &mut Cpu, slot: usize, e: &Ev) -> u32 {
    let post = browser(cpu, slot)
        .filter(|_| e.a == SELF)
        .and_then(|b| b.pending_post.clone());
    let Some(bytes) = post.filter(|p| !p.is_empty()) else {
        return 0;
    };
    let Some(array) = safearray::create(cpu, 17, 0, &[(bytes.len() as u32, 0)]) else {
        return 0;
    };
    cpu.bus.guest_write_bytes(array.data, &bytes);
    array.at
}

/// Call `sink` with `e`: Invoke, or OnChanged for an IPropertyNotifySink.
/// None when the sink has no such method. What it gets by reference is
/// its own: new BSTRs and arrays, cleared after it returns.
fn call(cpu: &mut Cpu, slot: usize, t: &mut Task, e: &Ev, sink: u32, who: Who) -> Option<Next> {
    if who == Who::Notify {
        let m = ole32::method(cpu, sink, 3)?;
        // DISPID_READYSTATE
        return Some(Next::call(m, &[sink, -525i32 as u32], STEP_SINK));
    }
    let invoke = ole32::method(cpu, sink, 6)?;
    let s = t.scratch;
    let v2 = who == Who::V2;
    let disp = |cpu: &mut Cpu| {
        if e.a == FRAME {
            super::frame_disp(cpu, slot, &e.frame)
        } else {
            iface_for(cpu, slot, V_WEBBROWSER2)
        }
    };
    let text = t.var(V_TEXT);
    // The arguments, first to last: rgvarg has them last first.
    let mut args: Vec<(u16, u32)> = Vec::new();
    let mut clear = 0;
    let (dispid, step) = match e.kind {
        PROPERTY => {
            args.push((VT_BSTR, text));
            (112, STEP_SINK)
        }
        STATUS => {
            args.push((VT_BSTR, text));
            (102, STEP_SINK)
        }
        TITLE => {
            args.push((VT_BSTR, text));
            (113, STEP_SINK)
        }
        DL_BEGIN => (106, STEP_SINK),
        DL_DONE => (104, STEP_SINK),
        PROGRESS => {
            args.push((VT_I4, e.a as u32));
            args.push((VT_I4, e.b as u32));
            (108, STEP_SINK)
        }
        COMMAND => {
            let on = if t.var(V_FLAG) != 0 {
                VARIANT_TRUE
            } else {
                VARIANT_FALSE
            };
            args.push((VT_I4, e.a as u32));
            args.push((VT_BOOL, on as u32));
            (105, STEP_SINK)
        }
        BEFORE if v2 => {
            let d = disp(cpu)?;
            let url = alloc_bstr(cpu, &e.text);
            // A frame with no name gives none (1o).
            let name = super::frame_name(&e.frame);
            let frame = if name.is_empty() {
                0
            } else {
                alloc_bstr(cpu, name)
            };
            let post = post_array(cpu, slot, e);
            variant(cpu, s + URL_VAR, VT_BSTR, url);
            variant(cpu, s + FLAGS_VAR, VT_I4, 0);
            variant(cpu, s + FRAME_VAR, VT_BSTR, frame);
            variant(cpu, s + POST_OUTER, VT_BYREF | VT_VARIANT, s + POST_INNER);
            post_data(cpu, s + POST_INNER, post);
            variant(cpu, s + HEADERS_VAR, VT_BSTR, 0);
            args.push((VT_DISPATCH, d));
            args.push((VT_BYREF | VT_VARIANT, s + URL_VAR));
            args.push((VT_BYREF | VT_VARIANT, s + FLAGS_VAR));
            args.push((VT_BYREF | VT_VARIANT, s + FRAME_VAR));
            args.push((VT_BYREF | VT_VARIANT, s + POST_OUTER));
            args.push((VT_BYREF | VT_VARIANT, s + HEADERS_VAR));
            args.push((VT_BYREF | VT_BOOL, s + CANCEL));
            clear = CLEAR_ALL;
            (250, STEP_BEFORE)
        }
        BEFORE | NEW_WINDOW if !v2 => {
            // DWebBrowserEvents' BeforeNavigate (2a), FrameBeforeNavigate
            // and NewWindow (1h to 1q): BSTRs, the frame's name or an
            // empty one, and empty headers. NewWindow's last argument is
            // Processed.
            let empty = t.var(V_EMPTY);
            let name = match cpu.bus.guest_read_32(s + NAME) {
                0 => empty,
                name => name,
            };
            // NewWindow's PostData is empty (1j).
            let post = if e.kind == BEFORE {
                post_array(cpu, slot, e)
            } else {
                0
            };
            post_data(cpu, s + POST_INNER, post);
            args.push((VT_BSTR, text));
            args.push((VT_I4, 0));
            args.push((VT_BSTR, name));
            args.push((VT_BYREF | VT_VARIANT, s + POST_INNER));
            args.push((VT_BSTR, empty));
            args.push((VT_BYREF | VT_BOOL, s + CANCEL));
            clear = CLEAR_POST;
            match (e.kind, e.a) {
                (NEW_WINDOW, FRAME) => (204, STEP_SINK),
                (NEW_WINDOW, _) => (107, STEP_SINK),
                (_, FRAME) => (200, STEP_BEFORE),
                _ => (100, STEP_BEFORE),
            }
        }
        NAV_DONE | DOC_DONE if v2 => {
            let d = disp(cpu)?;
            let url = alloc_bstr(cpu, &e.text);
            variant(cpu, s + URL_VAR, VT_BSTR, url);
            args.push((VT_DISPATCH, d));
            args.push((VT_BYREF | VT_VARIANT, s + URL_VAR));
            clear = CLEAR_URL;
            (if e.kind == NAV_DONE { 252 } else { 259 }, STEP_SINK)
        }
        NAV_DONE => {
            args.push((VT_BSTR, text));
            (if e.a == FRAME { 201 } else { 101 }, STEP_SINK)
        }
        NEW_WINDOW => {
            args.push((VT_BYREF | VT_DISPATCH, s + PPDISP));
            args.push((VT_BYREF | VT_BOOL, s + CANCEL));
            (251, STEP_SINK)
        }
        _ => return None,
    };
    t.set(V_CLEAR, clear);
    let n = args.len() as u32;
    for (i, &(vt, value)) in args.iter().enumerate() {
        variant(cpu, s + ARGS + 16 * (n - 1 - i as u32), vt, value);
    }
    cpu.bus.guest_fill(s + DP, 16, 0);
    cpu.bus.guest_write_32(s + DP, s + ARGS);
    cpu.bus.guest_write_32(s + DP + 8, n);
    cpu.bus.guest_fill(s + IID_NULL, 16, 0);
    Some(Next::call(
        invoke,
        &[
            sink,
            dispid,
            s + IID_NULL,
            0,
            DISPATCH_METHOD,
            s + DP,
            0,
            0,
            0,
        ],
        step,
    ))
}

/// The VARIANT that BeforeNavigate's PostData points to: the program's
/// bytes as a VT_ARRAY | VT_UI1, or VT_EMPTY (1f of
/// `events-win98se-86box.txt`).
fn post_data(cpu: &mut Cpu, at: u32, array: u32) {
    if array == 0 {
        variant(cpu, at, VT_EMPTY, 0);
    } else {
        variant(cpu, at, 0x2011, array);
    }
}

// The variables of a property event's task.
const P_SLOT: usize = 1;
const P_DISPID: usize = 2;
const P_VALUE: usize = 3;
const P_NEXT: usize = 4;
const P_SERIAL: usize = 5;
const P_LIST: usize = 6;

/// Fire the property event `dispid` (OnVisible, OnToolBar and the like)
/// with the VARIANT_BOOL `value` to the DWebBrowserEvents2 sinks, as the
/// property's put does on Windows 98 SE (props test 10). What the put
/// returns.
pub(super) fn fire_property(cpu: &mut Cpu, slot: usize, dispid: i32, value: u16) -> Option<u32> {
    let Some(b) = browser(cpu, slot) else {
        return Some(S_OK);
    };
    let sinks: Vec<u32> = b
        .sinks_events2
        .iter()
        .enumerate()
        .filter(|&(_, &s)| s != 0)
        .flat_map(|(at, &s)| [at as u32, s])
        .collect();
    if sinks.is_empty() {
        return Some(S_OK);
    }
    let mut vars = vec![K_ONESHOT, slot as u32, dispid as u32, value as u32, 0, b.serial];
    vars.extend(sinks);
    task::start(cpu, task::SHDOCVW, vars, 64)
}

pub(super) fn oneshot_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let slot = t.var(P_SLOT) as usize;
    loop {
        let idx = t.var(P_NEXT) as usize;
        let at = P_LIST + 2 * idx;
        if at + 1 >= t.vars.len() {
            return Next::Done(S_OK);
        }
        t.set(P_NEXT, (idx + 1) as u32);
        let (place, sink) = (t.var(at), t.var(at + 1));
        // The control is still the one that fired it, and the sink is
        // still advised.
        let live = browser(cpu, slot).is_some_and(|b| {
            b.serial == t.var(P_SERIAL) && still_advised(b, Who::V2.code() << 16 | place, sink)
        });
        if !live {
            continue;
        }
        let Some(invoke) = ole32::method(cpu, sink, 6) else {
            continue;
        };
        let s = t.scratch;
        variant(cpu, s + 16, VT_BOOL, t.var(P_VALUE));
        cpu.bus.guest_fill(s, 16, 0);
        cpu.bus.guest_write_32(s, s + 16);
        cpu.bus.guest_write_32(s + 8, 1);
        cpu.bus.guest_fill(s + 32, 16, 0);
        return Next::call(
            invoke,
            &[sink, t.var(P_DISPID), s + 32, 0, DISPATCH_METHOD, s, 0, 0, 0],
            1,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            event_url: "C:\\WBEV\\page2.htm".into(),
            status_url: "file://C:\\WBEV\\page2.htm".into(),
            name: "page2".into(),
            title: "Page Two".into(),
            frames: Vec::new(),
        }
    }

    /// What the sinks get, as `events-win98se-86box.txt` writes it:
    /// the dispid and its text or numbers.
    fn shown(plan: &[Ev]) -> Vec<String> {
        plan.iter()
            .filter(|e| e.kind < YIELD)
            .map(|e| match e.kind {
                PROPERTY => format!("112 {}", e.text),
                BEFORE => format!("250 {} {}", e.text, e.frame),
                DL_BEGIN => "106".into(),
                DL_DONE => "104".into(),
                STATUS => format!("102 {}", e.text),
                PROGRESS => format!("108 {} {}", e.a, e.b),
                COMMAND => format!("105 {}", e.a),
                TITLE => format!("113 {}", e.text),
                NAV_DONE => format!("252 {}", e.text),
                DOC_DONE => format!("259 {}", e.text),
                CHANGED => "PN".into(),
                _ => format!("{}", e.kind),
            })
            .collect()
    }

    fn blank() -> Target {
        Target {
            event_url: BLANK.into(),
            status_url: BLANK.into(),
            name: BLANK.into(),
            title: BLANK.into(),
            frames: Vec::new(),
        }
    }

    /// 10a and 10b of `fail-win98se-86box.txt`: about:blank has no status
    /// of a found server, and its progress ends at -1 of 0, then 0 of 0
    /// right after DocumentComplete, on a fresh control with one more
    /// CommandStateChange.
    #[test]
    fn about_blank_has_its_own_progress() {
        for first in [true, false] {
            let plan = load_plan(&blank(), first);
            let all = shown(&plan);
            assert!(!all.contains(&format!("102 {FOUND}")), "{all:?}");
            assert!(!all.iter().any(|e| e == "108 0 10000"), "{all:?}");
            let done = all.iter().position(|e| e == "102 Done").unwrap();
            let mut tail = vec!["102 Done", "108 -1 0", "104", "PN", "259 about:blank"];
            tail.push("108 0 0");
            if first {
                tail.push("105 -1");
            }
            assert_eq!(all[done..], tail[..], "first: {first}");
            assert!(!plan.iter().any(|e| e.kind == LATER));
        }
    }

    /// 10c: mailto: leaves the control where it was: no page, address or
    /// history of its own. Two status texts "Done" end it.
    #[test]
    fn mailto_leaves_the_page() {
        let plan = mail_plan("mailto:a@b.c", false);
        let kinds: Vec<u32> = plan.iter().map(|e| e.kind).collect();
        for kind in [NAV_DONE, DOC_DONE, COMMIT, HISTORY, READ] {
            assert!(!kinds.contains(&kind), "{kinds:?}");
        }
        let all = shown(&plan);
        let tail = ["105 2", "105 1", "105 -1", "105 -1", "102 Done", "102 Done"];
        assert_eq!(all[all.len() - 6..], tail);
    }

    /// 10e: ftp: has no status texts or progress, and is not busy when
    /// NavigateComplete2 comes.
    #[test]
    fn ftp_has_no_status_or_progress() {
        let url = "ftp://ftp.example.com/";
        let plan = ftp_plan(url, false);
        assert!(!plan.iter().any(|e| e.kind == STATUS || e.kind == PROGRESS));
        assert!(!plan.iter().any(|e| e.kind == STATE && e.b != 0));
        let all = shown(&plan);
        let title = all.iter().position(|e| *e == format!("113 {url}")).unwrap();
        assert_eq!(all[title + 1], format!("252 {url}"));
        assert_eq!(all.last().unwrap(), &format!("259 {url}"));
    }

    /// 1b of `events-win98se-86box.txt`, a later navigation to a file,
    /// copied from the log: everything comes from the message loop.
    #[test]
    fn a_later_navigation_fires_the_logs_events() {
        let plan = load_plan(&target(), false);
        let yield_at = plan.iter().position(|e| e.kind == YIELD).unwrap();
        assert!(
            plan[..yield_at]
                .iter()
                .all(|e| matches!(e.kind, STATE | CHANGED)),
            "only the ReadyState changes in Navigate: {plan:?}"
        );
        let want = [
            "112 {265b75c1-4158-11d0-90f6-00c04fd497ea}",
            "250 C:\\WBEV\\page2.htm ",
            "106",
            "102 Server located, awaiting its answer...",
            "108 0 10000",
            "102 Requesting file://C:\\WBEV\\page2.htm...",
            "102 Receiving data from file://C:\\WBEV\\page2.htm...",
            "104",
            "102 ",
            "112 {265b75c0-4158-11d0-90f6-00c04fd497ea}",
            "112 {265b75c1-4158-11d0-90f6-00c04fd497ea}",
            "112 {118D6040-8494-11d2-BBFE-0060977B464C}",
            "112 {04AED800-8494-11d2-BBFE-0060977B464C}",
            "102 ",
            "105 2",
            "105 1",
            "106",
            "105 2",
            "105 1",
            "102 ",
            "102 Rendering file://C:\\WBEV\\page2.htm...",
            "105 2",
            "105 1",
            "105 -1",
            "113 page2",
            "252 C:\\WBEV\\page2.htm",
            "105 -1",
            "113 Page Two",
            "102 Done",
            "108 10000 10000",
            "108 -1 10000",
            "104",
            "259 C:\\WBEV\\page2.htm",
            "108 10000 10000",
            "108 0 0",
        ];
        let got: Vec<String> = shown(&plan).into_iter().filter(|s| s != "PN").collect();
        assert_eq!(got, want);
    }

    /// 1a: the control's first navigation runs up to the second
    /// DownloadBegin while Navigate does.
    #[test]
    fn the_first_navigation_starts_in_navigate() {
        let plan = load_plan(&target(), true);
        let yield_at = plan.iter().position(|e| e.kind == YIELD).unwrap();
        let sync = shown(&plan[..yield_at]);
        assert_eq!(sync.iter().filter(|s| s.starts_with("250")).count(), 1);
        assert_eq!(
            sync[sync.len() - 2..],
            ["105 2".to_string(), "105 1".to_string()]
        );
        assert!(sync.contains(&"112 {D0FCA420-D3F5-11CF-B211-00AA004AE837}".to_string()));
        assert_eq!(shown(&plan[yield_at..])[0], "106");
    }

    /// 2a: IPropertyNotifySink::OnChanged comes in Navigate, then after
    /// the download's status texts, after the second DownloadBegin, after
    /// NavigateComplete2 and before DocumentComplete.
    #[test]
    fn on_changed_comes_where_the_log_has_it() {
        let got = shown(&load_plan(&target(), false));
        let before = |s: &str| got[got.iter().position(|g| g == s).unwrap() - 1].clone();
        assert_eq!(got[0], "PN");
        assert_eq!(
            before("104"),
            "PN",
            "OnChanged before the first DownloadComplete"
        );
        assert_eq!(before("259 C:\\WBEV\\page2.htm"), "PN");
        let nav = got.iter().position(|g| g.starts_with("252")).unwrap();
        assert_eq!(got[nav + 1], "PN");
        assert_eq!(got.iter().filter(|g| *g == "PN").count(), 5);
    }

    /// 1a and 1b: the last ProgressChange of a page read from a file
    /// comes after the probe's 20 ms pump that follows DocumentComplete,
    /// so from a timer, not with the events before it.
    #[test]
    fn the_last_progress_waits_for_a_timer() {
        for first in [true, false] {
            let plan = load_plan(&target(), first);
            let n = plan.len();
            assert_eq!(plan[n - 2].kind, LATER, "first={first}");
            assert_eq!(shown(&plan[n - 1..]), ["108 0 0"]);
        }
    }

    /// 1d: GoBack and GoForward send Back's and Forward's states twice
    /// before they return.
    #[test]
    fn going_back_sends_the_command_states_at_once() {
        let plan = history_plan(&target());
        let yield_at = plan.iter().position(|e| e.kind == YIELD).unwrap();
        assert_eq!(
            shown(&plan[..yield_at]),
            ["PN", "105 2", "105 1", "105 2", "105 1"]
        );
    }

    /// 1b: the file is read after BeforeNavigate2. The steps up to it
    /// come first, then `READ`; what `READ` puts after it are the rest of
    /// the plan, none lost or doubled.
    #[test]
    fn the_file_is_read_after_before_navigate2() {
        for first in [true, false] {
            let plan = load_plan(&target(), first);
            let read = Ev {
                kind: READ,
                ..Ev::default()
            };
            let head = read_first(plan.clone(), read.clone());
            let n = head.len();
            assert_eq!(head[n - 1], read, "first={first}");
            assert_eq!(head[n - 2].kind, BEFORE, "first={first}");
            let mut again = head[..n - 1].to_vec();
            again.extend(rest_of(plan.clone()));
            assert_eq!(again, plan, "first={first}");
        }
    }

    /// The steps of a frameset's frames name their frame: those a
    /// cancelled BeforeNavigate2 of that frame drops. The control's own
    /// stay, and so do the other frame's.
    #[test]
    fn a_frames_steps_name_it() {
        let mut t = target();
        t.frames = vec![
            ("left".into(), "C:\\l.htm".into()),
            ("right".into(), "C:\\r.htm".into()),
        ];
        let plan = load_plan(&t, false);
        let of = |frame: &str| -> Vec<String> {
            let steps = plan.iter().filter(|e| e.frame == frame);
            shown(&steps.cloned().collect::<Vec<_>>())
        };
        assert_eq!(
            of("left"),
            ["250 C:\\l.htm left", "252 C:\\l.htm", "259 C:\\l.htm"]
        );
        let right = of("right");
        assert_eq!(right[0], "250 C:\\r.htm right");
        assert_eq!(&right[2..], ["252 C:\\r.htm", "102 Rendering file://C:\\WBEV\\page2.htm...", "259 C:\\r.htm"]);
        let own = plan.iter().filter(|e| matches!(e.kind, NAV_DONE | DOC_DONE) && e.a == SELF);
        assert_eq!(own.count(), 2, "the frameset's own events name no frame");
    }

    /// 8a and 8d: the status text of the check for a proxy comes only the
    /// first time an address is looked up online.
    #[test]
    fn the_proxy_is_detected_once() {
        let url = "http://www.msn.com/";
        let has = |detect| {
            shown(&network_plan(url, "www.msn.com", true, detect, false))
                .contains(&format!("102 {PROXY}"))
        };
        assert!(has(true));
        assert!(!has(false));
    }

    /// 1q: a sink of the left frame's BeforeNavigate2 navigates the right
    /// one. Windows sends both frames' first steps, then their pages, then
    /// their last steps.
    #[test]
    fn a_frame_that_a_sink_navigates_goes_along() {
        let at = |page: &str| Target {
            event_url: format!("C:\\WBEV\\{page}"),
            status_url: format!("file://C:\\WBEV\\{page}"),
            ..Target::default()
        };
        let left = frame_plan("left", &at("page3.htm"), "C:\\WBEV\\page3.htm");
        let right = frame_plan("right", &at("page2.htm"), "C:\\WBEV\\page2.htm");
        assert_eq!(left[1].kind, BEFORE);
        let merged = merge_frames(&left[2..], &right).expect("two frame plans");
        let page3 = "file://C:\\WBEV\\page3.htm";
        let page2 = "file://C:\\WBEV\\page2.htm";
        let head = |url: &str| {
            [
                "106".to_string(),
                format!("102 {FOUND}"),
                format!("102 Requesting {url}..."),
                format!("102 Receiving data from {url}..."),
                "104".into(),
                "102 ".into(),
                "102 ".into(),
                "105 2".into(),
                "105 1".into(),
            ]
        };
        let mut want: Vec<String> = head(page3).to_vec();
        want.push("250 C:\\WBEV\\page2.htm right".into());
        want.extend(head(page2));
        want.push(format!("102 Rendering {page3}..."));
        for s in ["106", "105 2", "105 1", "102 ", "105 2", "105 1"] {
            want.push(s.into());
        }
        want.push("252 C:\\WBEV\\page3.htm".into());
        for s in ["105 2", "105 1", "102 ", "105 2", "105 1"] {
            want.push(s.into());
        }
        want.push("252 C:\\WBEV\\page2.htm".into());
        for s in ["105 -1", "105 -1", "102 Done", "104"] {
            want.push(s.into());
        }
        want.push("259 C:\\WBEV\\page3.htm".into());
        want.push("259 C:\\WBEV\\page2.htm".into());
        assert_eq!(shown(&merged), want);
        // One Rendering, DownloadBegin, Done and DownloadComplete for both.
        assert_eq!(merged.len(), left.len() - 2 + right.len() - 5);
        let goes = merged.iter().filter(|e| e.kind == FRAME_GO).count();
        assert_eq!(goes, 2);
        assert!(merge_frames(&left[2..], &new_window_plan("C:\\x.htm", "", SELF)).is_none());
    }

    /// DWebBrowserEvents gets a frame's BeforeNavigate2 and
    /// NavigateComplete2, as FrameBeforeNavigate and FrameNavigateComplete,
    /// and NewWindow2, as NewWindow, but no DocumentComplete (1h to 1q).
    #[test]
    fn dwebbrowserevents_gets_frames_and_new_windows() {
        let b = WebBrowser {
            sinks_events2: vec![10],
            sinks_events: vec![20],
            ..WebBrowser::default()
        };
        let both = vec![(0, 10), (1 << 16, 20)];
        let frame = |kind| Ev {
            kind,
            a: FRAME,
            frame: "Main".into(),
            ..Ev::default()
        };
        assert_eq!(sinks_for(&b, &frame(BEFORE)), both);
        assert_eq!(sinks_for(&b, &frame(NAV_DONE)), both);
        assert_eq!(sinks_for(&b, &frame(DOC_DONE)), [(0, 10)]);
        let window = &new_window_plan("C:\\x.htm", "main", SELF)[0];
        assert_eq!(window.frame, "main");
        assert_eq!(sinks_for(&b, window), both);
    }

    /// 1p: a new window that a sink opens inside an event gets its
    /// NewWindow2 before the call returns, and no CommandStateChange of
    /// its own.
    #[test]
    fn a_new_window_inside_an_event_comes_at_once() {
        let now = new_window_now("C:\\x.htm", "", SELF);
        assert_eq!(now.len(), 2);
        assert_eq!(now[0].kind, NEW_WINDOW);
        assert_eq!(now[1].kind, RETURN);
    }
}
