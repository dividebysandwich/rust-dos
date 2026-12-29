//! Messages: each thread's queue, sending and posting, GetMessageA and
//! PeekMessageA, DispatchMessageA, and timers.
//!
//! A message sent to a window of the thread that sends it is a call of
//! its window procedure, with the WH_CALLWNDPROC hooks around it. One
//! sent to another thread's window waits in that thread's queue until the
//! thread gets messages (or waits for a reply of its own), while the
//! sender waits for the reply, getting the messages sent to it meanwhile,
//! as on Windows.
//!
//! GetMessageA returns, in this order, the posted messages, WM_QUIT, the
//! input messages, WM_PAINT for a window that needs painting and
//! WM_TIMER for a timer that is due; with none, the thread waits, and
//! the function runs again when something comes (task::Task::retry).

use super::marshal::{self, MARSHAL_SAVED};
use super::{
    DESKTOP, ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE, FALSE, State, TRUE, address_of,
    current_tid, read_words, set_error, string_at, user, winhelp, write_words,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::comctl32::animate;
use crate::win32::object::{self, Kind};
use crate::win32::shims::Shim;
use crate::win32::task::{self, Next, Task};
use crate::win32::thread::{self, Wait};
use std::collections::VecDeque;

pub const WM_NULL: u32 = 0x0000;
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_ENABLE: u32 = 0x000A;
pub const WM_SETREDRAW: u32 = 0x000B;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_GETTEXT: u32 = 0x000D;
pub const WM_GETTEXTLENGTH: u32 = 0x000E;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_QUERYOPEN: u32 = 0x0013;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SYSCOLORCHANGE: u32 = 0x0015;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_SHOWWINDOW: u32 = 0x0018;
pub const WM_CTLCOLOR: u32 = 0x0019;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_ACTIVATEAPP: u32 = 0x001C;
pub const WM_FONTCHANGE: u32 = 0x001D;
pub const WM_CANCELMODE: u32 = 0x001F;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const WM_CHILDACTIVATE: u32 = 0x0022;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_ICONERASEBKGND: u32 = 0x0027;
pub const WM_NEXTDLGCTL: u32 = 0x0028;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_MEASUREITEM: u32 = 0x002C;
pub const WM_DELETEITEM: u32 = 0x002D;
pub const WM_VKEYTOITEM: u32 = 0x002E;
pub const WM_CHARTOITEM: u32 = 0x002F;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_GETFONT: u32 = 0x0031;
pub const WM_QUERYDRAGICON: u32 = 0x0037;
pub const WM_COMPAREITEM: u32 = 0x0039;
pub const WM_WINDOWPOSCHANGING: u32 = 0x0046;
pub const WM_WINDOWPOSCHANGED: u32 = 0x0047;
pub const WM_NOTIFY: u32 = 0x004E;
pub const WM_HELP: u32 = 0x0053;
pub const WM_NOTIFYFORMAT: u32 = 0x0055;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_STYLECHANGING: u32 = 0x007C;
pub const WM_STYLECHANGED: u32 = 0x007D;
pub const WM_GETICON: u32 = 0x007F;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_NCCREATE: u32 = 0x0081;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_NCCALCSIZE: u32 = 0x0083;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_NCPAINT: u32 = 0x0085;
pub const WM_NCACTIVATE: u32 = 0x0086;
pub const WM_GETDLGCODE: u32 = 0x0087;
pub const WM_NCMOUSEMOVE: u32 = 0x00A0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_NCLBUTTONUP: u32 = 0x00A2;
pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
pub const WM_NCRBUTTONDOWN: u32 = 0x00A4;
pub const WM_NCRBUTTONUP: u32 = 0x00A5;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_DEADCHAR: u32 = 0x0103;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCHAR: u32 = 0x0106;
pub const WM_SYSDEADCHAR: u32 = 0x0107;
pub const WM_INITDIALOG: u32 = 0x0110;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_HSCROLL: u32 = 0x0114;
pub const WM_VSCROLL: u32 = 0x0115;
pub const WM_INITMENU: u32 = 0x0116;
pub const WM_INITMENUPOPUP: u32 = 0x0117;
pub const WM_SYSTIMER: u32 = 0x0118;
pub const WM_MENUSELECT: u32 = 0x011F;
pub const WM_MENUCHAR: u32 = 0x0120;
pub const WM_ENTERIDLE: u32 = 0x0121;
pub const WM_CTLCOLORMSGBOX: u32 = 0x0132;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub const WM_CTLCOLORBTN: u32 = 0x0135;
pub const WM_CTLCOLORDLG: u32 = 0x0136;
pub const WM_CTLCOLORSCROLLBAR: u32 = 0x0137;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_RBUTTONDBLCLK: u32 = 0x0206;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MBUTTONDBLCLK: u32 = 0x0209;
pub const WM_PARENTNOTIFY: u32 = 0x0210;
pub const WM_ENTERMENULOOP: u32 = 0x0211;
pub const WM_EXITMENULOOP: u32 = 0x0212;
pub const WM_MDICREATE: u32 = 0x0220;
pub const WM_MDIDESTROY: u32 = 0x0221;
pub const WM_MDIACTIVATE: u32 = 0x0222;
pub const WM_MDIGETACTIVE: u32 = 0x0229;
pub const WM_ENTERSIZEMOVE: u32 = 0x0231;
pub const WM_EXITSIZEMOVE: u32 = 0x0232;
pub const WM_CUT: u32 = 0x0300;
pub const WM_COPY: u32 = 0x0301;
pub const WM_PASTE: u32 = 0x0302;
pub const WM_CLEAR: u32 = 0x0303;
pub const WM_UNDO: u32 = 0x0304;
pub const WM_QUERYNEWPALETTE: u32 = 0x030F;
pub const WM_PALETTEISCHANGING: u32 = 0x0310;
pub const WM_PALETTECHANGED: u32 = 0x0311;
pub const WM_PRINT: u32 = 0x0317;
pub const WM_PRINTCLIENT: u32 = 0x0318;
pub const WM_USER: u32 = 0x0400;
pub const WM_APP: u32 = 0x8000;

pub const SIZE_RESTORED: u32 = 0;
pub const SIZE_MINIMIZED: u32 = 1;
pub const SIZE_MAXIMIZED: u32 = 2;

pub const SC_SIZE: u32 = 0xF000;
pub const SC_MOVE: u32 = 0xF010;
pub const SC_MINIMIZE: u32 = 0xF020;
pub const SC_MAXIMIZE: u32 = 0xF030;
pub const SC_CLOSE: u32 = 0xF060;
pub const SC_KEYMENU: u32 = 0xF100;
pub const SC_RESTORE: u32 = 0xF120;

/// The queue status bits.
pub const QS_KEY: u32 = 0x0001;
pub const QS_MOUSEMOVE: u32 = 0x0002;
pub const QS_MOUSEBUTTON: u32 = 0x0004;
pub const QS_POSTMESSAGE: u32 = 0x0008;
pub const QS_TIMER: u32 = 0x0010;
pub const QS_PAINT: u32 = 0x0020;
pub const QS_SENDMESSAGE: u32 = 0x0040;
pub const QS_HOTKEY: u32 = 0x0080;
pub const QS_MOUSE: u32 = QS_MOUSEMOVE | QS_MOUSEBUTTON;
pub const QS_INPUT: u32 = QS_MOUSE | QS_KEY;
pub const QS_ALLINPUT: u32 = 0x00FF;

/// PeekMessageA's flags.
const PM_REMOVE: u32 = 0x0001;
const PM_NOYIELD: u32 = 0x0002;

pub const HWND_BROADCAST: u32 = 0xFFFF;

/// A message in a queue, as MSG has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Msg {
    pub hwnd: u32,
    pub message: u32,
    pub wparam: u32,
    pub lparam: u32,
    pub time: u32,
    pub x: i32,
    pub y: i32,
    /// Not the program's: a DDE message's entry or record of the
    /// system's lParams, or how it was posted (ddelparam.rs).
    pub dde: Since<{ super::ddelparam::LPARAMS_SAVED }, u64>,
}

impl Msg {
    pub fn words(&self) -> [u32; 7] {
        [
            self.hwnd,
            self.message,
            self.wparam,
            self.lparam,
            self.time,
            self.x as u32,
            self.y as u32,
        ]
    }

    pub fn read(cpu: &mut Cpu, at: u32) -> Msg {
        let w = read_words(cpu, at, 7);
        Msg::from_words(&w)
    }

    /// The message of a MSG's seven words, as `words` gives them.
    pub fn from_words(w: &[u32]) -> Msg {
        Msg {
            hwnd: w[0],
            message: w[1],
            wparam: w[2],
            lparam: w[3],
            time: w[4],
            x: w[5] as i32,
            y: w[6] as i32,
            ..Msg::default()
        }
    }
}

/// A message another thread sent: what it waits for the reply of
/// (`kind` 0), or a notification it doesn't (1), or one whose reply goes
/// to a callback of the sender (2: `callback` and its data), or one a
/// Win16 task sent to another task's window and waits for the reply of
/// (`SENT_WIN16`).
#[derive(Clone, Debug, Default)]
pub struct Sent {
    pub id: u32,
    pub from: u32,
    pub hwnd: u32,
    pub message: u32,
    pub wparam: u32,
    pub lparam: u32,
    pub kind: u32,
    pub callback: (u32, u32),
    /// What lParam points to, copied from the sender's process when the
    /// window is another process's (`marshal`), and where the receiver
    /// has its copy while it handles the message.
    pub data: Since<{ MARSHAL_SAVED }, Vec<u8>>,
    pub copy: Since<{ MARSHAL_SAVED }, u32>,
}

/// The `kind` of a message a Win16 task sent to another task's window
/// (`send_message16`): its sender waits for the reply, as for kind 0,
/// and the message is in Win16's form, as the sender gave it. The
/// receiving thread sends it there with the 16-bit SendMessage, which
/// calls a 16-bit window procedure with it as it is (`handle_sent`).
pub const SENT_WIN16: u32 = 3;

/// The `kind` of a ShowWindowAsync: `wparam` is the command, and `lparam`
/// whether the caller may take the foreground (`input::show_for_front`), or,
/// while the window's thread is in the ShowWindow it calls for it
/// (`handle_sent`), whether that right goes as it returns (`finish_sent`).
const SENT_SHOW: u32 = 4;

impl Sent {
    /// Whether its sender waits for the reply.
    fn awaited(&self) -> bool {
        self.kind == 0 || self.kind == SENT_WIN16
    }
}

/// A callback of SendMessageCallbackA to call in the sender's thread:
/// the callback, the window, the message, its data and the result.
#[derive(Clone, Debug, Default)]
pub struct Callback {
    pub proc: u32,
    pub hwnd: u32,
    pub message: u32,
    pub data: u32,
    pub result: u32,
}

/// A thread's message queue.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    /// Input classes still reported by GetQueueStatus after removal.
    pub retained_input: Since<INPUT_STATUS_SAVED, u32>,
    /// QS_PAINT's change bit: the thread went from no window to paint to
    /// some since GetQueueStatus, GetInputState or a look for WM_PAINT
    /// last made its paints old. One bit for the queue, as Windows keeps
    /// it, so painting or validating one window leaves the others as new
    /// as they were (`sync_paint`).
    pub paint_changed: Since<INPUT_STATUS_SAVED, bool>,
    /// Whether the thread had a window to paint when `paint_changed` was
    /// last brought up to date.
    pub paint_pending: Since<INPUT_STATUS_SAVED, bool>,
    pub tid: u32,
    pub posted: VecDeque<Msg>,
    /// Keyboard and mouse messages for the thread's windows.
    pub input: VecDeque<Msg>,
    /// Messages other threads sent that the thread hasn't taken yet.
    pub sent: VecDeque<Sent>,
    pub callbacks: VecDeque<Callback>,
    /// PostQuitMessage's exit code.
    pub quit: Option<u32>,
    /// Replies to the messages the thread sent, by id.
    pub replies: Vec<(u32, u32)>,
    /// What the receiver in another process left in the data of a
    /// message the thread sent (`marshal`), by id, for the sender to copy
    /// back to its lParam.
    pub reply_data: Since<{ MARSHAL_SAVED }, Vec<(u32, Vec<u8>)>>,
    /// The messages the thread waits for the replies of, the innermost
    /// last, with when they time out; 0 marks where it got a message
    /// sent to it meanwhile.
    pub waiting: Vec<(u32, u64)>,
    /// The messages other threads sent it that it handles, the innermost
    /// last; None for a callback of SendMessageCallbackA. Windows takes a
    /// sent message off the queue when the receiver gets it, so one being
    /// handled is here and no longer in `sent`, where a wait of the
    /// thread's own (for a reply, or a modal loop) would take it again.
    pub in_send: Vec<Option<Sent>>,
    /// Queue changes still unread by GetQueueStatus, GetInputState or the
    /// thread's message loop.
    pub changed: u32,
    /// The last message's time and place, for GetMessageTime and
    /// GetMessagePos.
    pub last_time: u32,
    pub last_pos: (i32, i32),
    /// Its GetMessageExtraInfo.
    pub last_extra: Since<{ super::input::HARDWARE_INPUT_SAVED }, u32>,
    /// What keybd_event and mouse_event were given for messages in
    /// `input`, where it isn't 0 (`extra_key`), the newest last.
    pub extras: Since<{ super::input::HARDWARE_INPUT_SAVED }, Vec<([u32; 4], u32)>>,
    /// What the thread is to do about the foreground when it next looks
    /// for messages (input::take_activation): what, the window, the
    /// thread on the other side and the input queue; zeros for nothing.
    pub activation: [u32; 4],
}

impl Queue {
    /// Whether a ShowWindowAsync comes next (`SENT_SHOW`).
    pub(super) fn shows(&self) -> bool {
        self.sent.front().is_some_and(|s| s.kind == SENT_SHOW)
    }

    // A normal removal clears the input status bits together when the
    // last message goes. Until then even the removed class still shows
    // up in the high word (fixtures/probe-input-state/edge.c).
    fn input_removed(&mut self, message: u32) {
        if self.input.is_empty() {
            *self.retained_input = 0;
        } else {
            *self.retained_input |= qs_of(message);
        }
    }
}

/// A timer of SetTimer.
#[derive(Clone, Debug, Default)]
pub struct Timer {
    pub hwnd: u32,
    pub id: u32,
    pub tid: u32,
    /// Milliseconds between its messages, and when the next is due, by
    /// the clock's microseconds.
    pub elapse: u32,
    pub due: u64,
    pub proc: u32,
    /// A system timer (SetSystemTimer: WM_SYSTIMER).
    pub system: bool,
    /// The thread has seen this timer's pending message.
    pub seen: Since<TIMER_STATUS_SAVED, bool>,
    /// When a seen message that still waits counts as new again: at the
    /// timer's next period, as on Windows 98 SE
    /// (fixtures/probe-window-timers, tmseen.c).
    pub new_again: Since<TIMER_NEW_AGAIN_SAVED, u64>,
}

impl Timer {
    /// A place in `State::timers` that no timer has.
    fn free() -> Timer {
        Timer { due: u64::MAX, ..Timer::default() }
    }

    /// When its message is new to a wait for new messages: None for one
    /// seen already that is new only `once`.
    fn new_at(&self, once: bool) -> Option<u64> {
        match *self.seen {
            false => Some(self.due),
            true => (!once).then_some(*self.new_again),
        }
    }

    fn is_free(&self) -> bool {
        (self.hwnd, self.id, self.elapse) == (0, 0, 0)
    }
}

/// Take the timers that `gone` says out of `timers`, and whether there was
/// one. The others keep their places, which decide whose message comes
/// first: on Windows 98 SE a timer that is killed and set gets its place
/// back (fixtures/probe-window-timers, tmagain.c).
pub(super) fn free_timers(timers: &mut Vec<Timer>, gone: impl Fn(&Timer) -> bool) -> bool {
    let mut any = false;
    for t in timers.iter_mut().filter(|t| !t.is_free() && gone(t)) {
        *t = Timer::free();
        any = true;
    }
    while timers.last().is_some_and(Timer::is_free) {
        timers.pop();
    }
    any
}

/// Give a new timer the first free place, or one after the others. For a
/// thread that `takes_oldest_first`, it goes after the others, and the free
/// places go, so that a timer killed and set over and over doesn't leave
/// more and more of them.
pub(super) fn add_timer(cpu: &mut Cpu, timer: Timer) {
    let last = takes_oldest_first(&cpu.bus.win32, timer.tid);
    let timers = &mut user(cpu).timers;
    if last {
        timers.retain(|t| !t.is_free());
    }
    match timers.iter_mut().find(|t| t.is_free()) {
        Some(place) => *place = timer,
        None => timers.push(timer),
    }
}

/// Whether the thread `tid` gets the messages of its due timers in the
/// order in which they were set, and each is new to a wait only once, as
/// in rust-dos 1.11: its window timers are fast
/// (`win32::has_fast_window_timers`), or it is a Win16 task with
/// `Win31Ticks`, as nothing shows what Windows 3.1 does.
pub(super) fn takes_oldest_first(win32: &crate::win32::Win32, tid: u32) -> bool {
    crate::win32::has_fast_window_timers(win32, tid)
        || crate::win16::thread_has_task_shim(win32, tid, Shim::Win31Ticks)
}

/// A message filter: the window (and its children), and the range of
/// messages (0, 0 for all).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub hwnd: u32,
    pub min: u32,
    pub max: u32,
}

impl Filter {
    fn wants(&self, state: &super::State, msg: &Msg) -> bool {
        self.wants_message(msg.message) && self.wants_window(state, msg.hwnd)
    }

    fn wants_window(&self, state: &super::State, hwnd: u32) -> bool {
        self.hwnd == 0
            || hwnd == self.hwnd
            || (self.hwnd == 0xFFFF_FFFF && hwnd == 0)
            || state.is_descendant(self.hwnd, hwnd)
    }

    fn wants_message(&self, message: u32) -> bool {
        (self.min == 0 && self.max == 0)
            || if self.min <= self.max {
                (self.min..=self.max).contains(&message)
            } else {
                message >= self.min || message <= self.max
            }
    }
}

/// What a waiting thread's queue must have for it to go on: the queue
/// status bits it waits for, the filter of GetMessageA, and the reply it
/// waits for, if any.
#[derive(Clone, Debug, Default)]
pub struct QueueWait {
    pub mask: u32,
    pub filter: Filter,
    pub reply: u32,
    /// Use the queue's change bits for input and posted messages.
    new_only: Since<WAIT_STATUS_SAVED, bool>,
    /// Input status can outlive the last message of an input class.
    retained: Since<WAIT_STATUS_SAVED, bool>,
    /// What a successful WaitMessage returns when the queue wakes it.
    pub(crate) wake_result: Since<WAIT_STATUS_SAVED, Option<u32>>,
}

/// The milliseconds since Windows started, as GetTickCount and message
/// times count them (`idle::windows_millis`).
pub fn now_ms(cpu: &Cpu) -> u32 {
    crate::idle::windows_millis(crate::idle::uptime_ms(cpu), cpu.bus.clock.now_micros())
}

/// Whether the queue of `tid` has what `wait` waits for, at the time
/// `now`.
pub fn wait_ready(win32: &crate::win32::Win32, tid: u32, wait: &QueueWait, now: u64) -> bool {
    let state = &win32.user;
    // A thread whose queue hasn't been made yet, because nothing was
    // posted or sent to it and it hasn't looked for messages, still has
    // its windows to paint and its timers, which another thread may have
    // set on its window.
    let empty;
    let q = match state.queue(tid) {
        Some(q) => q,
        None => {
            empty = Queue::default();
            &empty
        }
    };
    if wait.reply != 0 && q.replies.iter().any(|&(id, _)| id == wait.reply) {
        return true;
    }
    if wait.reply != 0
        && q.waiting
            .iter()
            .any(|&(id, deadline)| id == wait.reply && deadline != 0 && now >= deadline)
    {
        return true;
    }
    let mask = wait.mask;
    if mask & QS_SENDMESSAGE != 0 && (!q.sent.is_empty() || !q.callbacks.is_empty()) {
        return true;
    }
    if *wait.new_only && q.changed & mask != 0 {
        return true;
    }
    // The foreground came or went: a thread that waits for posted
    // messages looks for them, and does what it has to on the way. (One
    // that waits only for sent ones, as WaitForInputIdle does, wouldn't
    // look, and would wake again at once.)
    if mask & QS_POSTMESSAGE != 0 && wait.reply == 0 && q.activation[0] != 0 {
        return true;
    }
    let f = &wait.filter;
    if !*wait.new_only
        && mask & QS_POSTMESSAGE != 0
        && (q.posted.iter().any(|m| f.wants(state, m)) || q.quit.is_some())
    {
        return true;
    }
    // A key goes where the focus of the thread's own input queue is when
    // the thread reads it, as `take_queued_input` gives it.
    let key_queue = if q.input.iter().any(|m| qs_of(m.message) == QS_KEY) {
        let pid = thread::find(win32, tid).map_or(0, |(p, _)| win32.processes[p].id);
        state.queue_key(pid, tid)
    } else {
        0
    };
    if !*wait.new_only
        && mask & QS_INPUT != 0
        && q.input.iter().any(|m| {
            let class = qs_of(m.message);
            mask & class != 0
                && (input_may_match(state, tid, key_queue, f, m)
                    || (q.changed & class != 0
                        && f.hwnd != 0
                        && input_filter_mask(*f) & class != 0
                        && subclass_hit(state, m)))
        })
    {
        return true;
    }
    if *wait.retained && *q.retained_input & mask != 0 {
        return true;
    }
    // Its journal playback hook has the next event to give.
    if mask & QS_INPUT != 0 && super::hook::playing_in(state) && journal_due(win32, tid, now) {
        return true;
    }
    if mask & QS_PAINT != 0
        && f.wants_message(WM_PAINT)
        && (!*wait.new_only || *q.paint_changed || !*q.paint_pending)
        && paint_window(state, tid, f.hwnd).is_some()
    {
        return true;
    }
    wait_timer(win32, tid, wait).is_some_and(|due| due <= now)
}

/// When the first of the timers of `tid` that end `wait` is due.
pub(crate) fn wait_timer(
    win32: &crate::win32::Win32,
    tid: u32,
    wait: &QueueWait,
) -> Option<u64> {
    if wait.mask & QS_TIMER == 0 {
        return None;
    }
    let state = &win32.user;
    let once = *wait.new_only && takes_oldest_first(win32, tid);
    state
        .timers
        .iter()
        .filter(|t| t.tid == tid && timer_wanted(state, t, &wait.filter))
        .filter_map(|t| if *wait.new_only { t.new_at(once) } else { Some(t.due) })
        .min()
}

/// The queue status bit of an input message.
fn qs_of(message: u32) -> u32 {
    match message {
        WM_KEYDOWN..=WM_SYSDEADCHAR => QS_KEY,
        WM_MOUSEMOVE | WM_NCMOUSEMOVE => QS_MOUSEMOVE,
        _ => QS_MOUSEBUTTON,
    }
}

fn timer_wanted(state: &super::State, t: &Timer, f: &Filter) -> bool {
    let message = if t.system { WM_SYSTIMER } else { WM_TIMER };
    f.wants_message(message)
        && (f.hwnd == 0 || t.hwnd == f.hwnd || state.is_descendant(f.hwnd, t.hwnd))
}

/// When the next timer of `tid` is due, if it has one.
fn next_timer(state: &super::State, tid: u32) -> Option<u64> {
    state
        .timers
        .iter()
        .filter(|t| t.tid == tid)
        .map(|t| t.due)
        .min()
}

/// When WaitMessage should check again for an unread timer.
pub(crate) fn next_unseen_timer(win32: &crate::win32::Win32, tid: u32) -> Option<u64> {
    let once = takes_oldest_first(win32, tid);
    win32
        .user
        .timers
        .iter()
        .filter(|t| t.tid == tid)
        .filter_map(|t| t.new_at(once))
        .min()
}

/// The first window of `tid` (under `hwnd`, if it isn't 0) that needs
/// painting: parents before their children, the top of the z-order
/// first. A WS_EX_TRANSPARENT window waits for the siblings beneath it
/// and their children, so that it draws over what they paint, unless
/// `hwnd` names it: its siblings are then outside the filter. (Wine looks from the desktop
/// and, when the window it finds isn't under the filter, gives none.)
pub fn paint_window(state: &super::State, tid: u32, hwnd: u32) -> Option<u32> {
    // A filter of -1 takes only the messages posted to no window, so
    // never a WM_PAINT (probe-input-state/fresh.c, "paint A, peek -1").
    if hwnd == 0xFFFF_FFFF {
        return None;
    }
    let root = if hwnd == 0 { DESKTOP } else { hwnd };
    let order = super::window::pre_order(state, root);
    let found = order.into_iter().find(|&h| {
        h != DESKTOP
            && state.window(h).is_some_and(|w| {
                w.tid == tid
                    && w.style & super::window::WS_VISIBLE != 0
                    && super::paint::needs_paint(w)
            })
            && state.is_visible(h)
    })?;
    if found == root {
        return Some(found);
    }
    Some(sibling_below_to_paint(state, tid, found).unwrap_or(found))
}

/// For the window `hwnd` that needs painting, if it is WS_EX_TRANSPARENT:
/// the first window of the thread `tid` that needs painting in a visible
/// sibling beneath it that isn't transparent itself, the sibling or one
/// of its children. Windows documents WS_EX_TRANSPARENT so, and the
/// welcome page of InstallShield 6's wizard relies on it: its paragraph
/// lies, transparent, over a white static below it in the z-order, and
/// is drawn only if that one paints first. The children count too, as
/// they draw under it as well: the controls of Diablo's Select Hero
/// dialog lie under the full-screen transparent popup of STORM.DLL. A
/// child found there that is transparent itself waits for the siblings
/// beneath it in turn.
fn sibling_below_to_paint(state: &super::State, tid: u32, hwnd: u32) -> Option<u32> {
    use super::window::{WS_EX_TRANSPARENT, WS_VISIBLE};
    let w = state.window(hwnd)?;
    if w.ex_style & WS_EX_TRANSPARENT == 0 {
        return None;
    }
    super::window::siblings_below(state, hwnd)
        .iter()
        .copied()
        .filter(|&h| {
            state
                .window(h)
                .is_some_and(|s| s.style & WS_VISIBLE != 0 && s.ex_style & WS_EX_TRANSPARENT == 0)
        })
        .find_map(|h| {
            super::window::pre_order(state, h).into_iter().find(|&d| {
                state.window(d).is_some_and(|c| {
                    c.tid == tid && c.style & WS_VISIBLE != 0 && super::paint::needs_paint(c)
                }) && state.is_visible(d)
            })
        })
        .map(|d| sibling_below_to_paint(state, tid, d).unwrap_or(d))
}

/// Whether the window procedure `proc` may be called for a window: an
/// address, not 0.
fn callable(proc: u32) -> bool {
    proc >= 0x1_0000
}

/// The variables of SendMessageA's task.
const SEND_HWND: usize = 0;
const SEND_MSG: usize = 1;
const SEND_WP: usize = 2;
const SEND_LP: usize = 3;
const SEND_RESULT: usize = 4;
/// What it is: one of `SEND_HERE`, `SEND_WAIT`, `SEND_HERE_TIMEOUT` and
/// `SEND_WAIT_TIMEOUT`.
const SEND_KIND: usize = 5;
const SEND_ID: usize = 6;
const SEND_OUT: usize = 7;

/// The kinds of SendMessageA's task: a send within the thread, and the
/// wait for another thread's reply, which return the window procedure's
/// result.
const SEND_HERE: u32 = 0;
const SEND_WAIT: u32 = 1;
/// The same for SendMessageTimeoutA, which returns TRUE and puts the
/// result in its place for it (`SEND_OUT`), if it isn't NULL, as on
/// Windows 98 SE (fixtures/probe-send-message-timeout).
const SEND_HERE_TIMEOUT: u32 = 2;
const SEND_WAIT_TIMEOUT: u32 = 3;

const TASK_SEND: u16 = 0;
const TASK_DISPATCH: u16 = 1;
const TASK_GET: u16 = 2;
const TASK_BROADCAST: u16 = 12;
const TASK_IDLE: u16 = task::INPUT_IDLE;

pub const WH_CALLWNDPROC: u32 = 4;
pub const WH_CALLWNDPROCRET: u32 = 12;
pub const WH_GETMESSAGE: u32 = 3;

/// SendMessageA(hwnd, message, wParam, lParam).
pub fn send_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    send(cpu, args[0], args[1], args[2], args[3], None)
}

/// Send a message, waiting for the reply of another thread until
/// `timeout` (milliseconds) passes if it is given: then the result goes
/// to `out` too.
fn send(
    cpu: &mut Cpu,
    hwnd: u32,
    msg: u32,
    wp: u32,
    lp: u32,
    timeout: Option<(u32, u32)>,
) -> Option<u32> {
    if hwnd == HWND_BROADCAST || hwnd == 0xFFFF_FFFF {
        let Some(windows) = broadcast_windows(cpu, msg) else {
            return Some(TRUE);
        };
        // SendMessageTimeoutA's broadcast gives each window the whole
        // timeout (Microsoft's documentation of SendMessageTimeout,
        // uTimeout).
        if let Some((ms, _)) = timeout {
            let mut vars = vec![msg, wp, lp, BROADCAST_TIMEOUT, 0, ms];
            vars.extend(windows);
            return task::start(cpu, TASK_BROADCAST, vars, 0);
        }
        return broadcast(cpu, msg, wp, lp, BROADCAST_SEND, windows);
    }
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        if let Some(next) = resume_wait(cpu, hwnd, msg, wp, lp, timeout) {
            return next;
        }
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    let (tid, proc, class, pid) = (w.tid, w.proc, w.class, w.pid);
    let me = current_tid(cpu);
    if tid != me && hwnd != DESKTOP && tid != 0 {
        // A window of another process gets a copy of the data lParam
        // points to (`marshal`). A send that runs again after its wait
        // takes the reply and sends nothing (`send_other`): no copy.
        let data = if pid != super::current_pid(cpu) && awaited_reply(cpu).is_none() {
            let data = marshal::pack(cpu, msg, wp, lp);
            if cpu.bus.guest_faulted() {
                return None;
            }
            data.unwrap_or_default()
        } else {
            Vec::new()
        };
        let sent = Sent {
            hwnd,
            message: msg,
            wparam: wp,
            lparam: lp,
            data: Since(data),
            ..Sent::default()
        };
        return send_other(cpu, tid, sent, timeout);
    }
    // The shell's controls have no guest thread. Their procedure runs in
    // the sender's process, which needn't link COMCTL32 itself.
    if !callable(proc) || (tid == 0 && !super::class::map_dll(cpu, class)) {
        // A window procedure that can't be called answers 0, and
        // SendMessageTimeoutA returns TRUE with it, as `send_step` does.
        if let Some((_, out)) = timeout {
            if out != 0 {
                cpu.bus.guest_write_32(out, 0);
            }
            return Some(TRUE);
        }
        return Some(0);
    }
    let hooks = super::hook::has(cpu, WH_CALLWNDPROC) || super::hook::has(cpu, WH_CALLWNDPROCRET);
    // SendMessageTimeoutA's result goes to its `out` too, and it returns
    // TRUE.
    let vars = match timeout {
        Some((_, out)) => vec![hwnd, msg, wp, lp, 0, SEND_HERE_TIMEOUT, 0, out],
        None => vec![hwnd, msg, wp, lp, 0, SEND_HERE],
    };
    task::start(cpu, TASK_SEND, vars, if hooks { 20 } else { 0 })
}

/// What SendMessageA's task returns for the window procedure's `result`.
fn send_result(cpu: &mut Cpu, t: &Task, result: u32) -> u32 {
    if matches!(t.var(SEND_KIND), SEND_HERE_TIMEOUT | SEND_WAIT_TIMEOUT) {
        if t.var(SEND_OUT) != 0 {
            cpu.bus.guest_write_32(t.var(SEND_OUT), result);
        }
        return TRUE;
    }
    result
}

/// Send the message `sent` (its window, message, wParam, lParam and
/// kind, 0 or `SENT_WIN16`) to the window of another thread, `tid`:
/// queued there, and the thread waits for the reply. A function that
/// runs again after its wait finds its own message among those it waits
/// for.
fn send_other(cpu: &mut Cpu, tid: u32, mut sent: Sent, timeout: Option<(u32, u32)>) -> Option<u32> {
    let me = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let state = user(cpu);
    let waiting = state.queue_mut(me).waiting.last().copied();
    let id = match waiting {
        Some((id, _)) if id != 0 => id,
        _ if !thread_alive(&cpu.bus.win32, tid) => {
            // The thread whose window it is has ended: nothing replies.
            return Some(0);
        }
        _ => {
            let deadline = timeout.map(|(ms, _)| now + ms as u64 * 1000);
            sent.from = me;
            queue_send(cpu, tid, sent.clone(), deadline)
        }
    };
    let (kind, out) = wait_kind(timeout);
    let (hwnd, msg, wp, lp) = (sent.hwnd, sent.message, sent.wparam, sent.lparam);
    task::start(cpu, TASK_SEND, vec![hwnd, msg, wp, lp, 0, kind, id, out], 0)
}

/// The kind of the wait for another thread's reply, and where the result
/// goes: SendMessageTimeoutA's, with a timeout, puts it in `out`.
fn wait_kind(timeout: Option<(u32, u32)>) -> (u32, u32) {
    match timeout {
        Some((_, out)) => (SEND_WAIT_TIMEOUT, out),
        None => (SEND_WAIT, 0),
    }
}

/// SendMessage16(hwnd, message, wParam, lParam), the built-in Windows's
/// own: Win16's SendMessage to a window of another Win16 task. Windows
/// 3.1 switches to that task and calls the window procedure there with
/// the caller's wParam and lParam, which point into the address space
/// all tasks share. So the message is queued for the task's thread as it
/// is (`SENT_WIN16`), and the thread sends it with the 16-bit
/// SendMessage (`handle_sent`); the result is the window procedure's
/// DX:AX.
pub fn send_message16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    let me = current_tid(cpu);
    let Some(tid) = user(cpu).window(hwnd).map(|w| w.tid) else {
        if let Some(next) = resume_wait(cpu, hwnd, msg, wp, lp, None) {
            return next;
        }
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    if tid == me || tid == 0 || hwnd == DESKTOP {
        // The 16-bit SendMessage sends to these itself.
        return Some(0);
    }
    let sent = Sent {
        hwnd,
        message: msg,
        wparam: wp,
        lparam: lp,
        kind: SENT_WIN16,
        ..Sent::default()
    };
    send_other(cpu, tid, sent, None)
}

/// Queue `sent` (of kind 0 or `SENT_WIN16`) for the thread `tid`, whose
/// reply its sender waits for until `deadline` (in the clock's
/// microseconds), if there is one: the message's id.
fn queue_send(cpu: &mut Cpu, tid: u32, mut sent: Sent, deadline: Option<u64>) -> u32 {
    let me = sent.from;
    let state = user(cpu);
    state.last_sent += 1;
    let id = state.last_sent;
    sent.id = id;
    let deadline = deadline.map_or(0, |d| d.max(1));
    state.queue_mut(me).waiting.push((id, deadline));
    state.queue_mut(tid).sent.push_back(sent);
    state.queue_mut(tid).changed |= QS_SENDMESSAGE;
    crate::win16::task::hand_turn(&mut cpu.bus.win32, me, tid);
    thread::wake(cpu);
    id
}

/// Whether the current thread's function runs again after a send to
/// another thread: `send` then takes up its wait for the reply.
pub fn waiting_for_reply(cpu: &mut Cpu) -> bool {
    awaited_reply(cpu).is_some()
}

/// The message the current thread waits for the reply of, if that is
/// where it is: not while it handles one sent to it meanwhile.
fn awaited_reply(cpu: &mut Cpu) -> Option<u32> {
    let me = current_tid(cpu);
    let q = user(cpu).queues.iter().find(|q| q.tid == me)?;
    q.waiting.last().map(|&(id, _)| id).filter(|&id| id != 0)
}

/// Whether the thread `tid` is there and hasn't ended.
pub fn thread_alive(win32: &crate::win32::Win32, tid: u32) -> bool {
    thread::find(win32, tid).is_some_and(|(p, t)| win32.processes[p].threads[t].exit_code.is_none())
}

/// The queue of the thread `tid`, which sent a message, for the reply or
/// the callback's result. None once the thread has ended: its queue went
/// with it (`thread_ended`), and nothing would take the result from a new
/// one. A living thread may have no queue yet (SendMessageCallbackA makes
/// none for its sender), and gets one.
fn sender_queue(win32: &mut crate::win32::Win32, tid: u32) -> Option<&mut Queue> {
    thread_alive(win32, tid).then(|| win32.user.queue_mut(tid))
}

/// A send that waited for another thread's reply runs again, and the
/// window is gone: the other thread destroyed it while it handled the
/// message, or was a Win16 task that ended. The send takes that reply,
/// or waits on for it, instead of failing and leaving its wait on top of
/// the thread's list, where the thread's next send would take the reply
/// for its own. A function that looks for its window before it sends
/// asks `waiting_for_reply` first, so that it gets here too.
fn resume_wait(
    cpu: &mut Cpu,
    hwnd: u32,
    msg: u32,
    wp: u32,
    lp: u32,
    timeout: Option<(u32, u32)>,
) -> Option<Option<u32>> {
    let id = awaited_reply(cpu)?;
    let (kind, out) = wait_kind(timeout);
    Some(task::start(
        cpu,
        TASK_SEND,
        vec![hwnd, msg, wp, lp, 0, kind, id, out],
        0,
    ))
}

/// The thread `tid` ended, or its windows went (`forget_windows`), which
/// comes first when a Win16 task ends by itself and isn't the last one:
/// its queue goes, and the messages other threads sent it and wait for
/// the reply of get 0, so that they don't wait for ever, those it was
/// handling as well as those it hadn't taken. They go with the queue, so
/// a second call doesn't answer them again. Left for the process's end,
/// the queue could stay after it: CreateThread gives an ended thread's
/// place in the process's list to a new thread, and the process's end
/// finds only the threads in the list.
pub fn thread_ended(win32: &mut crate::win32::Win32, tid: u32) {
    // Its joins with other threads' queues end, and those threads keep
    // their own windows' activation.
    win32.user.part_from_all(tid);
    win32.user.input.boxed.retain(|&(_, queue)| queue != tid);
    let queues = &mut win32.user.queues;
    let Some(i) = queues.iter().position(|q| q.tid == tid) else {
        return;
    };
    let ended = queues.remove(i);
    // The DDE messages that wait in it go with it, and so do their
    // entries and records: PackDDElParam never takes the ID of an entry
    // whose message waits, so they would keep theirs until the process
    // ends.
    let dde: Vec<u64> = ended.posted.iter().map(|m| *m.dde).collect();
    win32.dde.lparams.dropped(&dde);
    let handled = ended.in_send.into_iter().flatten();
    for sent in handled.chain(ended.sent).filter(Sent::awaited) {
        if let Some(q) = sender_queue(win32, sent.from) {
            q.replies.push((sent.id, 0));
        }
    }
}

/// SendMessageA's steps.
pub fn send_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if matches!(t.var(SEND_KIND), SEND_WAIT | SEND_WAIT_TIMEOUT) {
        return reply_step(cpu, t, value);
    }
    let hwnd = t.var(SEND_HWND);
    let args = [hwnd, t.var(SEND_MSG), t.var(SEND_WP), t.var(SEND_LP)];
    loop {
        match t.step {
            0 => {
                if t.scratch != 0 && super::hook::has(cpu, WH_CALLWNDPROC) {
                    write_words(cpu, t.scratch, &[args[3], args[2], args[1], args[0]]);
                    return super::hook::call(cpu, WH_CALLWNDPROC, 0, 1, t.scratch, 1);
                }
                t.step = 1;
            }
            1 => {
                let Some(w) = user(cpu).window(hwnd) else {
                    return Next::Done(0);
                };
                let proc = w.proc;
                if !callable(proc) {
                    return Next::Done(send_result(cpu, t, 0));
                }
                return Next::call(proc, &args, 2);
            }
            2 => {
                t.set(SEND_RESULT, value);
                if t.scratch != 0 && super::hook::has(cpu, WH_CALLWNDPROCRET) {
                    write_words(cpu, t.scratch, &[value, args[3], args[2], args[1], args[0]]);
                    return super::hook::call(cpu, WH_CALLWNDPROCRET, 0, 1, t.scratch, 3);
                }
                return Next::Done(send_result(cpu, t, value));
            }
            _ => return Next::Done(send_result(cpu, t, t.var(SEND_RESULT))),
        }
    }
}

/// The wait for another thread's reply: the reply, or a message sent to
/// this thread meanwhile, which it handles before it waits on.
fn reply_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let me = current_tid(cpu);
    let id = t.var(SEND_ID);
    loop {
        match t.step {
            0 => {
                let now = cpu.bus.clock.now_micros();
                let state = user(cpu);
                let q = state.queue_mut(me);
                if let Some(i) = q.replies.iter().position(|&(r, _)| r == id) {
                    let (_, result) = q.replies.remove(i);
                    q.waiting.retain(|&(w, _)| w != id);
                    // What a window of another process left in its copy
                    // of the data comes back over the data here.
                    if let Some(i) = q.reply_data.iter().position(|&(r, _)| r == id) {
                        let (_, data) = q.reply_data.remove(i);
                        let (msg, wp, lp) = (t.var(SEND_MSG), t.var(SEND_WP), t.var(SEND_LP));
                        marshal::unpack(cpu, msg, wp, lp, &data);
                    }
                    return Next::Done(send_result(cpu, t, result));
                }
                let deadline = q
                    .waiting
                    .iter()
                    .find(|&&(w, _)| w == id)
                    .map_or(0, |&(_, d)| d);
                if deadline != 0 && now >= deadline {
                    q.waiting.retain(|&(w, _)| w != id);
                    take_back_send(&mut state.queues, id);
                    // Windows 98 SE leaves the last error as it was and
                    // the result 0 (fixtures/probe-send-message-timeout).
                    if t.var(SEND_OUT) != 0 {
                        cpu.bus.guest_write_32(t.var(SEND_OUT), 0);
                    }
                    return Next::Done(0);
                }
                if let Some(next) = handle_sent(cpu, 1) {
                    return next;
                }
                // Wait for the reply, or for a message sent to it.
                let wait = Wait {
                    deadline: (deadline != 0).then_some(deadline),
                    timeout_result: thread::WAIT_TIMEOUT,
                    queue: Some(QueueWait {
                        mask: QS_SENDMESSAGE,
                        reply: id,
                        ..QueueWait::default()
                    }),
                    ..Wait::default()
                };
                t.retry(cpu);
                thread::block(cpu, wait);
                return Next::Stop;
            }
            1 => {
                // A message sent to this thread was handled: reply.
                if reply_sent(cpu, value) {
                    return sender_goes_on(cpu, t);
                }
                t.step = 0;
            }
            _ => return Next::Done(0),
        }
    }
}

/// The send `id` timed out. A message the other thread hasn't taken yet
/// is taken back, as Windows does: it never reaches the window (Wine's
/// msg.c test_SendMessageTimeout, whose timed-out sends Windows 98
/// doesn't deliver later either), and with none left to handle,
/// QS_SENDMESSAGE no longer counts as new there (`handle_sent`). One the
/// thread is handling runs to its end, and the reply goes nowhere.
fn take_back_send(queues: &mut [Queue], id: u32) {
    for q in queues {
        let before = q.sent.len();
        q.sent.retain(|s| s.id != id);
        if q.sent.len() < before && q.sent.is_empty() && q.callbacks.is_empty() {
            q.changed &= !QS_SENDMESSAGE;
        }
        for s in q.in_send.iter_mut().flatten() {
            if s.id == id {
                s.kind = 1;
            }
        }
    }
}

/// Start handling the first message another thread sent to this one, or
/// the first callback of SendMessageCallbackA due, taking it off the
/// queue: a call, going on at `step` with its result. None when there is
/// none. A message sent goes to SendMessageA, and one a Win16 task sent
/// (`SENT_WIN16`) to the 16-bit SendMessage, as it is.
fn handle_sent(cpu: &mut Cpu, step: u16) -> Option<Next> {
    let me = current_tid(cpu);
    let q = user(cpu).queue_mut(me);
    let win16 = q.callbacks.is_empty() && q.sent.front().is_some_and(|s| s.kind == SENT_WIN16);
    let send = if win16 {
        crate::win16::send_message_slot(cpu)
    } else {
        address_of(cpu, "SendMessageA")
    };
    let show_window = address_of(cpu, "ShowWindow");
    let state = user(cpu);
    let q = state.queue_mut(me);
    let (call, args) = if let Some(cb) = q.callbacks.pop_front() {
        q.in_send.push(None);
        (cb.proc, [cb.hwnd, cb.message, cb.data, cb.result])
    } else if let Some(mut show) = q.sent.pop_front_if(|s| s.kind == SENT_SHOW) {
        let args = [show.hwnd, show.wparam, 0, 0];
        let front = show.lparam != 0 && super::input::show_for_front(cpu, show.wparam);
        show.lparam = front as u32;
        user(cpu).queue_mut(me).in_send.push(Some(show));
        (show_window, args)
    } else {
        let mut sent = q.sent.pop_front()?;
        let mut args = [sent.hwnd, sent.message, sent.wparam, sent.lparam];
        if !sent.data.is_empty() {
            // The data from another process goes in this one's memory.
            let data = std::mem::take(&mut *sent.data);
            let placed = marshal::place(cpu, sent.message, sent.wparam, &data);
            *sent.data = data;
            if let Some(at) = placed {
                args[3] = at;
                *sent.copy = at;
            }
        }
        user(cpu).queue_mut(me).in_send.push(Some(sent));
        (send, args)
    };
    let q = user(cpu).queue_mut(me);
    q.waiting.push((0, 0));
    // With none left to handle, QS_SENDMESSAGE no longer counts as new.
    // Windows (and Wine's receive_message) clears it when the receiver
    // gets the last one, not when it replies: else
    // MsgWaitForMultipleObjects would return at once while the window
    // procedure handles it, and for ever after a message another thread
    // sent.
    if q.sent.is_empty() && q.callbacks.is_empty() {
        q.changed &= !QS_SENDMESSAGE;
    }
    Some(Next::call(call, &args, step))
}

/// The message `handle_sent` started handling returned `result`: the
/// sender gets the reply, and the thread's wait that the handling put on
/// its list goes. True when this task must give the sender its turn at
/// once (`finish_sent`).
fn reply_sent(cpu: &mut Cpu, result: u32) -> bool {
    let switch = finish_sent(cpu, result);
    let me = current_tid(cpu);
    let q = user(cpu).queue_mut(me);
    if q.waiting.last() == Some(&(0, 0)) {
        q.waiting.pop();
    }
    switch
}

/// The running task replied to a message another task sent it, and gives
/// up its turn: the sender goes on first, and the function the reply was
/// made in (GetMessage, PeekMessage, SendMessage) runs again from its
/// start when this task's turn comes back.
fn sender_goes_on(cpu: &mut Cpu, t: &Task) -> Next {
    t.retry(cpu);
    crate::win16::task::give_up_turn(cpu);
    Next::Stop
}

/// The message `handle_sent` started handling returned `result`: the
/// sender gets the reply. True when both are Win16 tasks: Windows 95's
/// USER switches to the sender as it replies, and the sender runs until
/// it yields or waits before the receiver's GetMessage or PeekMessage
/// returns. Memphis Math's shell replies, in the GetMessage that gets its
/// WM_QUIT, to a message its log-in task sent while it closed its files;
/// it then tells every task still there to close them again, and the
/// log-in task, which hadn't ended, closed them twice.
fn finish_sent(cpu: &mut Cpu, result: u32) -> bool {
    let me = current_tid(cpu);
    let state = user(cpu);
    // A callback ran when it is None.
    let Some(Some(sent)) = state.queue_mut(me).in_send.pop() else {
        return false;
    };
    let mut switch = false;
    if *sent.copy != 0 {
        // The data that came from another process goes back to it.
        if sent.kind == 0 {
            give_back(cpu, &sent, result);
        }
        marshal::free(cpu, *sent.copy, sent.data.len());
    }
    match sent.kind {
        0 | SENT_WIN16 => {
            let win32 = &mut cpu.bus.win32;
            if let Some(q) = sender_queue(win32, sent.from) {
                q.replies.push((sent.id, result));
            }
            crate::win16::task::hand_turn(win32, me, sent.from);
            switch = me != sent.from && crate::win16::task::both_tasks(win32, me, sent.from);
        }
        2 => {
            // As in Wine, the result comes to the sender as a sent
            // message does, and wakes a MsgWaitForMultipleObjects that
            // waits for one.
            if let Some(q) = sender_queue(&mut cpu.bus.win32, sent.from) {
                q.callbacks.push_back(Callback {
                    proc: sent.callback.0,
                    hwnd: sent.hwnd,
                    message: sent.message,
                    data: sent.callback.1,
                    result,
                });
                q.changed |= QS_SENDMESSAGE;
            }
        }
        SENT_SHOW if sent.lparam != 0 => super::input::shown_for_front(cpu),
        _ => {}
    }
    thread::wake(cpu);
    switch
}

/// The data of `sent` that the receiver handled in its copy of it, from
/// another process (`marshal`), goes to the sender with the reply
/// `result`, if the message gives it back.
fn give_back(cpu: &mut Cpu, sent: &Sent, result: u32) {
    if !marshal::returns(sent.message) {
        return;
    }
    let data = marshal::take(cpu, sent.message, *sent.copy, sent.data.len(), result);
    if let Some(q) = sender_queue(&mut cpu.bus.win32, sent.from) {
        q.reply_data.push((sent.id, data));
    }
}

/// SendMessageTimeoutA(hwnd, message, wParam, lParam, flags, timeout,
/// result): TRUE, with the result in `result`, or 0 when it timed out.
pub fn send_message_timeout(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp, _flags, timeout, out] = args else {
        unreachable!()
    };
    if hwnd != HWND_BROADCAST && hwnd != 0xFFFF_FFFF && !user(cpu).is_window(hwnd) {
        if let Some(next) = resume_wait(cpu, hwnd, msg, wp, lp, Some((timeout, out))) {
            return next;
        }
        // Windows 98 SE leaves the last error as it was
        // (fixtures/probe-send-message-timeout).
        return Some(0);
    }
    send(cpu, hwnd, msg, wp, lp, Some((timeout, out)))
}

/// ShowWindowAsync(hwnd, command): the window's own thread shows it when it
/// next looks for messages, also where that is the caller. TRUE, whether
/// the window was visible or not (Windows 98 SE,
/// fixtures/probe-show-other-thread, 43 to 51). A client task's window (one
/// that 16-bit code a Win32 process called made, flat.rs) is shown at once,
/// with ShowWindow's result: between calls its thread waits in Win16Serve,
/// which takes no message.
pub fn show_window_async(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, cmd) = (args[0], args[1]);
    let Some(tid) = user(cpu).window(hwnd).map(|w| w.tid) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if tid == 0 || crate::win16::flat::is_client(&cpu.bus.win32, tid) {
        return super::window::show_window(cpu, args).map(|_| TRUE);
    }
    let from = current_tid(cpu);
    let front = super::input::may_take_foreground(cpu);
    let state = user(cpu);
    state.last_sent += 1;
    let show = Sent {
        id: state.last_sent,
        from,
        hwnd,
        wparam: cmd,
        lparam: front as u32,
        kind: SENT_SHOW,
        ..Sent::default()
    };
    let q = state.queue_mut(tid);
    q.sent.push_back(show);
    q.changed |= QS_SENDMESSAGE;
    thread::wake(cpu);
    Some(TRUE)
}

/// SendNotifyMessageA: within the thread a send; to another thread's
/// window queued without a wait for the reply. To the broadcast address
/// each top-level window gets it so, one after the other (`broadcast`):
/// on Windows 98 SE the windows of the calling thread get it before the
/// call returns, and those of other threads when they next get messages
/// (fixtures/probe-display-change-sent).
pub fn send_notify_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    if hwnd == HWND_BROADCAST || hwnd == 0xFFFF_FFFF {
        let Some(windows) = broadcast_windows(cpu, msg) else {
            return Some(TRUE);
        };
        return broadcast(cpu, msg, wp, lp, BROADCAST_NOTIFY, windows);
    }
    let Some(w) = user(cpu).window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    let tid = w.tid;
    // A window that SendMessageA handles in place, as the desktop, gets
    // it so too.
    if tid == current_tid(cpu) || hwnd == DESKTOP || tid == 0 {
        return send(cpu, hwnd, msg, wp, lp, None).map(|_| TRUE);
    }
    queue_notify(
        cpu,
        tid,
        Msg {
            hwnd,
            message: msg,
            wparam: wp,
            lparam: lp,
            ..Msg::default()
        },
    );
    Some(TRUE)
}

/// Queue an asynchronous sent message. It is handled before a window
/// or message-range filter is applied to the posted-message queue.
pub(crate) fn queue_notify(cpu: &mut Cpu, tid: u32, msg: Msg) {
    let from = current_tid(cpu);
    let state = user(cpu);
    state.last_sent += 1;
    let id = state.last_sent;
    state.queue_mut(tid).sent.push_back(Sent {
        id,
        from,
        hwnd: msg.hwnd,
        message: msg.message,
        wparam: msg.wparam,
        lparam: msg.lparam,
        kind: 1,
        ..Sent::default()
    });
    state.queue_mut(tid).changed |= QS_SENDMESSAGE;
    thread::wake(cpu);
}

/// SendMessageCallbackA(hwnd, message, wParam, lParam, callback, data):
/// the callback gets the result in the sender's thread, when it next
/// gets messages. To a window of the sender's own thread (or one that
/// SendMessageA handles in place, as the desktop) the message is sent at
/// once and the callback called as soon as the window procedure returns,
/// as Windows documents and Wine does. The message is never queued, so
/// InSendMessage is FALSE while it is handled, and a callback due from
/// an earlier send doesn't run in its place.
pub fn send_message_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp, callback, data] = args else {
        unreachable!()
    };
    let Some(w) = user(cpu).window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    let tid = w.tid;
    let me = current_tid(cpu);
    if tid == me || hwnd == DESKTOP || tid == 0 {
        let vars = vec![DISPATCH_CALLBACK_NOW, hwnd, msg, wp, lp, callback, data];
        return task::start(cpu, TASK_DISPATCH, vars, 0);
    }
    let state = user(cpu);
    state.last_sent += 1;
    let id = state.last_sent;
    state.queue_mut(tid).sent.push_back(Sent {
        id,
        from: me,
        hwnd,
        message: msg,
        wparam: wp,
        lparam: lp,
        kind: 2,
        callback: (callback, data),
        ..Sent::default()
    });
    state.queue_mut(tid).changed |= QS_SENDMESSAGE;
    thread::wake(cpu);
    Some(TRUE)
}

/// Post `msg` to the queue of the thread `tid`.
pub fn post(cpu: &mut Cpu, tid: u32, msg: Msg) {
    queue_post(user(cpu), tid, msg);
    thread::wake(cpu);
}

fn queue_post(state: &mut State, tid: u32, msg: Msg) {
    let q = state.queue_mut(tid);
    q.posted.push_back(msg);
    q.changed |= QS_POSTMESSAGE;
}

pub(in crate::win32) fn post_window_notification(
    cpu: &mut Cpu,
    hwnd: u32,
    message: u32,
    wparam: u32,
    lparam: u32,
) -> bool {
    let msg = Msg {
        hwnd,
        message,
        wparam,
        lparam,
        time: now_ms(cpu),
        ..Msg::default()
    };
    queue_window_notification(user(cpu), msg)
}

/// Queue a device's notification without recursing into the scheduler.
/// A device polled in `thread::wake` runs before the scheduler checks
/// the receiving thread's wait.
pub(in crate::win32) fn queue_window_notification(state: &mut State, mut msg: Msg) -> bool {
    let Some(window) = state.window(msg.hwnd) else {
        return false;
    };
    let tid = window.tid;
    (msg.x, msg.y) = state.input.cursor;
    queue_post(state, tid, msg);
    true
}

/// The time and cursor position a message posted now has.
pub(crate) fn stamp(cpu: &Cpu, mut msg: Msg) -> Msg {
    msg.time = now_ms(cpu);
    let (x, y) = cpu.bus.win32.user.input.cursor;
    msg.x = x;
    msg.y = y;
    msg
}

/// PostMessageA(hwnd, message, wParam, lParam): 0 for the window goes to
/// the thread's own queue.
pub fn post_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    let m = stamp(
        cpu,
        Msg {
            hwnd,
            message: msg,
            wparam: wp,
            lparam: lp,
            ..Msg::default()
        },
    );
    if hwnd == 0 {
        let (tid, pid) = (current_tid(cpu), super::current_pid(cpu));
        let mut m = m;
        super::ddelparam::posting(cpu, tid, pid, &mut m);
        post(cpu, tid, m);
        return Some(TRUE);
    }
    let progman = super::progman::proc_address(cpu);
    if hwnd == HWND_BROADCAST || hwnd == 0xFFFF_FFFF {
        let Some(windows) = broadcast_windows(cpu, msg) else {
            return Some(TRUE);
        };
        for h in windows {
            // Program Manager's window has no thread whose queue is read.
            let Some(tid) = user(cpu)
                .window(h)
                .filter(|w| !super::progman::is_server(w, progman))
                .map(|w| w.tid)
            else {
                continue;
            };
            post(
                cpu,
                tid,
                Msg {
                    hwnd: h,
                    ..m.clone()
                },
            );
        }
        return Some(TRUE);
    }
    let Some(w) = user(cpu).window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    // Program Manager's window, of no thread, handles what is posted to
    // it now.
    if super::progman::is_server(w, progman) {
        return super::progman::posted(cpu, hwnd, msg, wp, lp);
    }
    let (tid, pid) = (w.tid, w.pid);
    let mut m = m;
    super::ddelparam::posting(cpu, tid, pid, &mut m);
    post(cpu, tid, m);
    Some(TRUE)
}

/// PostThreadMessageA(tid, message, wParam, lParam).
pub fn post_thread_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[tid, msg, wp, lp] = args else {
        unreachable!()
    };
    let Some((p, _)) = thread::find(&cpu.bus.win32, tid) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    };
    let pid = cpu.bus.win32.processes[p].id;
    let mut m = stamp(
        cpu,
        Msg {
            hwnd: 0,
            message: msg,
            wparam: wp,
            lparam: lp,
            ..Msg::default()
        },
    );
    super::ddelparam::posting(cpu, tid, pid, &mut m);
    post(cpu, tid, m);
    Some(TRUE)
}

/// PostQuitMessage(code): GetMessageA returns WM_QUIT once the queue has
/// no posted messages left.
pub fn post_quit_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let q = user(cpu).queue_mut(tid);
    q.quit = Some(args[0]);
    q.changed |= QS_POSTMESSAGE;
    Some(0)
}

/// The variables of GetMessageA's task.
const GET_MSG: usize = 0;
const GET_HWND: usize = 1;
const GET_MIN: usize = 2;
const GET_MAX: usize = 3;
/// PM_REMOVE and the like for PeekMessageA; for GetMessageA, PM_REMOVE
/// and that it waits.
const GET_FLAGS: usize = 4;
const GET_RESULT: usize = 5;
const GET_REMOVE: usize = 6;
/// The window to send WM_SETCURSOR to (0 for none), and its lParam.
const GET_CURSOR_HWND: usize = 7;
const GET_CURSOR_LP: usize = 8;
/// The window a click activates, while WM_MOUSEACTIVATE is asked; then
/// whether the click is eaten.
const GET_ACTIVATE: usize = 9;
/// The devices' message the keyboard's or the mouse's hook is asked
/// about, its seven words. It is kept here, not in the program's MSG,
/// which a hook that peeks at the queue with the same MSG overwrites.
const GET_HOOKED: usize = 10;
/// The devices' mouse message its window is asked about with
/// WM_NCHITTEST, its seven words, and then its place in the input queue.
const GET_TESTED: usize = 17;
const GET_TESTED_AT: usize = 24;
const GET_RETARGETED: usize = 25;
/// Whether the call has made what its filter covers old (`look_starts`).
const GET_LOOKED: usize = 26;
/// The input classes of the clicks for a disabled window that the call
/// threw away after asking WM_NCHITTEST, which stay in the high word of
/// GetQueueStatus though its next scan finds the queue empty
/// (`hit_answered`).
const GET_RETAIN: usize = 27;
/// How many mouse messages the call asked WM_NCHITTEST about and passed
/// over as its filter didn't want them, and their words, seven each,
/// from GET_ASKED + 1 (`asked`). Past ASKED_MAX the call keeps no more,
/// and asks about no message its filter doesn't want as queued.
const GET_ASKED: usize = 28;
const ASKED_MAX: u32 = 8;
/// The original mouse message while a filtered read tries a
/// transparent subclass. A later read starts at the top again.
const GET_ORIGINAL: usize = GET_ASKED + 1 + ASKED_MAX as usize * 7;
const WAITS: u32 = 0x8000_0000;

/// GetMessageA(msg, hwnd, min, max).
///
/// A Win16 task first makes the calls queued for it, as Windows makes them
/// at interrupt time, and then the function runs again from its start. So
/// a multimedia timer's call that came due with a window timer, which
/// ended the task's wait here, runs before the WM_TIMER is taken, and what
/// it posts comes first (fixtures/probe-timer-phase).
pub fn get_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if crate::win16::call_queued16(cpu) {
        return None;
    }
    let &[msg, hwnd, min, max] = args else {
        unreachable!()
    };
    if hwnd != 0 && hwnd != 0xFFFF_FFFF && !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(-1i32 as u32);
    }
    task::start(
        cpu,
        TASK_GET,
        vec![msg, hwnd, min, max, PM_REMOVE | WAITS, 0],
        0,
    )
}

/// PeekMessageA(msg, hwnd, min, max, flags). A Win16 task makes its
/// queued calls first, as in `get_message`.
pub fn peek_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if crate::win16::call_queued16(cpu) {
        return None;
    }
    let &[msg, hwnd, min, max, flags] = args else {
        unreachable!()
    };
    if hwnd != 0 && hwnd != 0xFFFF_FFFF && !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    let before = cpu.bus.observe.on.then(|| quiet(cpu)).flatten();
    let result = task::start(
        cpu,
        TASK_GET,
        vec![msg, hwnd, min, max, flags & !WAITS, 0],
        0,
    );
    // A loop that peeks and finds nothing waits for a message, as one
    // that reads GetTickCount waits for the time: its place is armed for
    // an idle proof once that happened enough times close together
    // (`idle::message_peeked`).
    if result == Some(FALSE) {
        cpu.bus.observe.peeked = true;
    } else if result.is_some() {
        crate::idle::message_found(cpu);
    }
    // Found nothing and changed nothing: an idle proof goes through it,
    // up to when the thread's next timer is due. It read no RAM but its
    // arguments: the queue it looked in is the system's, and the message
    // is written only where one is found.
    if let Some(before) = before
        && result == Some(FALSE)
        && quiet(cpu).is_some_and(|after| after == before)
    {
        let tid = current_tid(cpu);
        let now = cpu.bus.clock.now_micros();
        // Once the wait a journal playback hook of the thread asked for
        // ends, the peek asks it for the event.
        let journal = super::hook::has(cpu, WH_JOURNALPLAYBACK)
            .then_some(*user(cpu).journal_wait)
            .flatten()
            .filter(|&due| due > now);
        let due = user(cpu)
            .timers
            .iter()
            .filter(|t| t.tid == tid && t.due > now)
            .map(|t| t.due)
            .chain(journal)
            .min();
        let until = due.map(|due| cpu.bus.clock.icount_at_micros(due));
        crate::idle::pure_call(cpu, until);
        crate::idle::reads_arguments(cpu);
        // From when a timer whose message the peek takes is due, the peek
        // finds that message, and from the end of the journal's wait, the
        // event the hook gives.
        let f = Filter { hwnd, min, max };
        let state: &super::State = user(cpu);
        let found = state
            .timers
            .iter()
            .filter(|t| t.tid == tid && t.due > now && timer_wanted(state, t, &f))
            .map(|t| t.due)
            .chain(journal)
            .min();
        if let Some(due) = found {
            let at = cpu.bus.clock.icount_at_micros(due);
            crate::idle::found_at(cpu, at);
        }
    }
    result
}

/// What a PeekMessage that finds nothing may change, compared before and
/// after it during an idle proof: the queue's own state, what reading
/// the devices changes (`input::seen`) and the idle event that
/// WaitForInputIdle waits for. None when a read of the devices changes
/// something whatever it finds.
#[derive(PartialEq)]
struct Quiet {
    activation: [u32; 4],
    changed: u32,
    retained_input: u32,
    lengths: [usize; 7],
    seen: super::input::Seen,
    idle: Option<bool>,
}

fn quiet(cpu: &mut Cpu) -> Option<Quiet> {
    let seen = super::input::seen(cpu)?;
    let idle = crate::win32::running(cpu).and_then(|p| p.idle_event);
    let idle = idle.and_then(|id| match cpu.bus.win32.objects.get(id).map(|o| &o.kind) {
        Some(Kind::Event { signaled, .. }) => Some(*signaled),
        _ => None,
    });
    let tid = current_tid(cpu);
    let q = user(cpu).queue(tid)?;
    Some(Quiet {
        activation: q.activation,
        changed: q.changed,
        retained_input: *q.retained_input,
        lengths: [
            q.posted.len(),
            q.input.len(),
            q.sent.len(),
            q.callbacks.len(),
            q.in_send.len(),
            q.waiting.len(),
            q.replies.len(),
        ],
        seen,
        idle,
    })
}

/// WaitMessage: the thread waits for a message to come.
pub fn wait_message(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::input::poll(cpu);
    input_idle(cpu);
    let tid = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let wait = QueueWait {
        mask: QS_ALLINPUT,
        new_only: Since(true),
        wake_result: Since(Some(TRUE)),
        ..QueueWait::default()
    };
    if wait_ready(&cpu.bus.win32, tid, &wait, now) {
        return Some(TRUE);
    }
    let deadline = next_unseen_timer(&cpu.bus.win32, tid);
    thread::block(
        cpu,
        Wait {
            deadline,
            timeout_result: TRUE,
            queue: Some(wait),
            ..Wait::default()
        },
    );
    None
}

/// Where take_message found a message.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Taken {
    /// A message the thread's queue held, or a WM_TIMER.
    Queued,
    /// The devices' input, at this place in the input queue.
    Input(ScannedInput),
    /// A WM_PAINT for a window that needs painting, or PostQuitMessage's
    /// WM_QUIT, which Windows makes as the thread takes it.
    Made,
}

/// Which classes of input the filter can make Windows look through.
fn input_filter_mask(f: Filter) -> u32 {
    let overlaps = |first, last| {
        f.wants_message(first) || f.wants_message(last) || (first..=last).contains(&f.min)
    };
    let mut mask = 0;
    if overlaps(WM_KEYDOWN, WM_SYSDEADCHAR) {
        mask |= QS_KEY;
    }
    if f.wants_message(WM_MOUSEMOVE) || f.wants_message(WM_NCMOUSEMOVE) {
        mask |= QS_MOUSEMOVE;
    }
    if overlaps(WM_LBUTTONDOWN, WM_MOUSEMOVE + 10)
        || overlaps(WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE + 9)
    {
        mask |= QS_MOUSEBUTTON;
    }
    mask
}

/// An uncaptured click on a transparent system control can go past
/// the thread's windows. A subclass can answer the hit test itself.
fn transparent_target(state: &State, m: &Msg) -> bool {
    super::input::asks_hit_test(state, m)
        && super::controls::builtin_hit_transparent(state, m.hwnd)
}

/// The control normally passes clicks through but a subclass may
/// take them. Windows asks it even for a sibling's filtered read
/// (fixtures/probe-subclass-hit).
fn subclass_hit(state: &State, m: &Msg) -> bool {
    qs_of(m.message) == QS_MOUSEBUTTON
        && super::input::asks_hit_test(state, m)
        && super::controls::hit_transparent(state, m.hwnd)
        && !super::controls::builtin_hit_transparent(state, m.hwnd)
}

fn behind_hit(state: &State, tid: u32, m: &Msg) -> Option<u32> {
    let button = qs_of(m.message) == QS_MOUSEBUTTON;
    super::window::behind_transparent(state, m.hwnd, tid, m.x, m.y, button)
}

/// A filtered GetMessage can wake for a mouse message whose definitive
/// client or non-client ID depends on the replacement window's reply. It
/// matches what `take_queued_input` takes: no click for a window that
/// takes none, and a move for a disabled window as it was retargeted,
/// since that window isn't asked.
fn input_may_match(state: &State, tid: u32, key_queue: u32, f: &Filter, m: &Msg) -> bool {
    if qs_of(m.message) == QS_KEY {
        // A key no window takes is still there until a read throws it
        // away (`key_target`).
        return match key_target(state, tid, key_queue, m) {
            Some((hwnd, message)) => f.wants_window(state, hwnd) && f.wants_message(message),
            None => f.wants_message(m.message),
        };
    }
    if *f == Filter::default() || !transparent_target(state, m) {
        return f.wants(state, m);
    }
    let Some(hwnd) = behind_hit(state, tid, m) else {
        return false;
    };
    let target = super::input::retarget_mouse(state, m.clone(), hwnd);
    if qs_of(target.message) == QS_MOUSEBUTTON && super::input::takes_no_clicks(state, hwnd) {
        return false;
    }
    let asks = super::input::asks_hit_test(state, &target);
    f.wants_window(state, hwnd) && wants_input_message(f, target.message, asks)
}

// A raw key whose original window was destroyed still belongs to the
// thread's input queue. It gets its new HWND when the thread reads it.
const DEFERRED_KEY_HWND: u32 = u32::MAX;

/// The window and the message that the key `m` in the queue of the thread
/// `tid` goes to as the thread reads it, with `queue` its input queue.
/// Windows 98 SE gives a queued key to the queue's focus at that time,
/// not to the window that had the focus when the key came, also while
/// that window lives and while another thread has the foreground
/// (probe-input-state/details.c, "live child"; routes3.c, "live A, focus
/// B" and "A destroyed, other thread in front"). With no focus it goes to
/// the active window as WM_SYSKEYDOWN or WM_SYSKEYUP (routes3.c, "live A,
/// no focus"), as Microsoft's documentation of WM_SYSKEYDOWN says. Where
/// the thread has neither, the key keeps the window it was queued for;
/// None where that window went (`kill_window_timers`), and the read
/// throws the key away (routes3.c, "key for the last window"). Windows
/// 98 SE throws it away also while the window lives ("key for a hidden
/// window"). rust-dos keeps it there, as it clears a thread's focus and
/// active window when another thread takes the foreground, which
/// Windows 98 SE keeps, and keeps one key state for the machine, so
/// "other thread in front" there reads the key elsewhere (issue #4307).
/// Throwing the key away would lose the keys of such a thread.
fn key_target(state: &State, tid: u32, queue: u32, m: &Msg) -> Option<(u32, u32)> {
    let own = |hwnd: u32| state.window(hwnd).is_some_and(|w| w.tid == tid);
    let a = state.activation(queue);
    if own(a.focus) {
        return Some((a.focus, m.message));
    }
    if !state.is_window(a.focus) && own(a.active) {
        let message = match m.message {
            WM_KEYDOWN => WM_SYSKEYDOWN,
            WM_KEYUP => WM_SYSKEYUP,
            message => message,
        };
        return Some((a.active, message));
    }
    (m.hwnd != DEFERRED_KEY_HWND).then_some((m.hwnd, m.message))
}

fn wants_input_message(f: &Filter, message: u32, retargeted: bool) -> bool {
    f.wants_message(message)
        || (retargeted && f.wants_message(super::input::other_mouse_area(message)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScannedInput {
    at: usize,
    retargeted: bool,
}

fn take_queued_input(
    state: &mut State,
    tid: u32,
    pid: u32,
    f: Filter,
    remove: bool,
    asked: Option<&[Msg]>,
) -> Option<(Msg, ScannedInput)> {
    // A filtered search can encounter an undeliverable mouse message
    // even when looking for keys. Without a matching status bit Windows
    // skips the search. Capture keeps the mouse in this queue.
    let queue = state.queues.iter().position(|q| q.tid == tid)?;
    let key_queue = state.queue_key(pid, tid);
    let q = &mut state.queues[queue];
    let mut i = 0;
    let mask = input_filter_mask(f);
    // Looking makes the input the filter covers old, found or not: on
    // Windows 98 SE a peek that skips a key for another window leaves its
    // class out of GetQueueStatus's low word (probe-input-state/queues.c,
    // "after wrong window"), and MsgWaitForMultipleObjects waits only for
    // input that came after the thread last checked the queue. So a
    // change bit with no message behind it (a returned move, `found`)
    // lasts until the next look, and a message loop doesn't wake for it
    // again. A move for another window that the search passes over is new
    // again (below).
    q.changed &= !mask;
    let scanning =
        *q.retained_input & mask != 0 || q.input.iter().any(|m| qs_of(m.message) & mask != 0);
    if scanning && q.input.is_empty() {
        *q.retained_input = 0;
    }
    if !scanning {
        return None;
    }
    while let Some(m) = state.queues[queue].input.get(i) {
        let key = if qs_of(m.message) == QS_KEY {
            let Some((hwnd, message)) = key_target(state, tid, key_queue, m) else {
                let q = &mut state.queues[queue];
                let dropped = q.input.remove(i).unwrap();
                q.input_removed(dropped.message);
                super::input::message_taken(state, &dropped);
                continue;
            };
            Some(Msg {
                hwnd,
                message,
                ..m.clone()
            })
        } else {
            None
        };
        let target = if transparent_target(state, m) {
            let Some(hwnd) = behind_hit(state, tid, m) else {
                // With no window of the thread there, a look throws the
                // click away, one that leaves messages in the queue too,
                // and the key state takes it as if read
                // (probe-input-state/routes3.c, "desktop below, peek,
                // window, read" and "foreign below, read").
                let q = &mut state.queues[queue];
                let dropped = q.input.remove(i).unwrap();
                q.input_removed(dropped.message);
                super::input::message_taken(state, &dropped);
                continue;
            };
            Some(super::input::retarget_mouse(state, m.clone(), hwnd))
        } else {
            None
        };
        let retargeted = target.is_some();
        let candidate = key.as_ref().or(target.as_ref()).unwrap_or(m);
        let class = qs_of(candidate.message);
        // A replacement window can turn a client message into a
        // non-client message, or the reverse, when asked to hit-test, and
        // so can the message's own window: Windows 98 SE asks it first,
        // so a filter for client clicks gets a click on a caption that
        // the program says is client area (probe-input-state/routes3.c,
        // "wp caption as client, left first"). A message the call asked
        // about already and passed over isn't asked again (`asked`). A
        // disabled window isn't asked, so a move retargeted to one keeps
        // the part `retarget_mouse` found.
        let asks = super::input::asks_hit_test(state, candidate);
        let ask_first = asks && asked.is_some_and(|asked| !asked.contains(candidate));
        if !wants_input_message(&f, candidate.message, (retargeted && asks) || ask_first) {
            i += 1;
            continue;
        }
        let matches = if asked.is_some() && subclass_hit(state, candidate) {
            ask_first
        } else {
            f.wants_window(state, candidate.hwnd)
        };
        if !matches {
            // On Windows 98 SE a look that passes over a key or a button
            // for another window makes it old, but one that passes over
            // a mouse move makes the move new again, even after
            // GetQueueStatus made it old (probe-input-state/queues.c,
            // "after wrong window", and hwndpeek.c). Wine's user32 win.c
            // peeks for one window and then waits for new input to drain
            // the queue: it relies on the move waking that wait.
            if class == QS_MOUSEMOVE {
                state.queues[queue].changed |= QS_MOUSEMOVE;
            } else {
                state.queues[queue].changed &= !class;
            }
            i += 1;
            continue;
        }
        if class == QS_MOUSEBUTTON
            && candidate.hwnd != state.input.capture
            && super::input::takes_no_clicks(state, candidate.hwnd)
        {
            // A click for a disabled window: a look that leaves messages
            // in the queue leaves it there for when the window is
            // enabled, and one that removes them throws it away, keeps
            // its class in the high word of GetQueueStatus and leaves the
            // key state as it was (probe-input-state/routes3.c,
            // "disabled, peek, enable, read" and "disabled behind popup";
            // queues.c, "disabled right"). A button's release thrown away
            // lets the button go (`release_dropped`).
            if remove {
                let q = &mut state.queues[queue];
                let dropped = q.input.remove(i).unwrap();
                *q.retained_input |= class;
                release_dropped(state, &dropped);
            } else {
                i += 1;
            }
            continue;
        }
        let q = &mut state.queues[queue];
        if let Some(resolved) = target {
            q.input[i] = resolved;
        }
        let m = if remove {
            q.input.remove(i).unwrap()
        } else {
            q.input[i].clone()
        };
        // A key's window and message are worked out at each read
        // (`key_target`), so a peek that leaves the key in the queue
        // leaves it as it came.
        let m = key.unwrap_or(m);
        // A mouse message is taken once its window has said which part
        // of it the message is in (`hit_answered`), which can make it one
        // the filter doesn't want.
        if remove && !super::input::is_hit_tested(m.message) {
            input_taken(state, tid, pid, &m);
        }
        return Some((m, ScannedInput { at: i, retargeted }));
    }
    None
}

/// Take the message the filter `f` wants from the thread `tid`'s queue,
/// if one is there, and where it was; `remove` takes it out.
fn take_message(
    cpu: &mut Cpu,
    tid: u32,
    f: Filter,
    remove: bool,
    asked: Option<&[Msg]>,
) -> Option<(Msg, Taken)> {
    // What the devices did since they were last read comes first: a move
    // replaces the one SetCursorPos queued, which the program's next
    // SetCursorPos would otherwise undo before any poll saw it.
    super::input::poll(cpu);
    let now = cpu.bus.clock.now_micros();
    let uptime = crate::idle::uptime_ms(cpu);
    let pid = super::current_pid(cpu);
    // Of the timers that are due, the one in the last place, which was set
    // last, comes first on Windows 98 SE, whichever was due before, and the
    // others wait as long as it is due again at each look
    // (fixtures/probe-window-timers, tmtie.c).
    let oldest_first =
        user(cpu).timers.len() > 1 && takes_oldest_first(&cpu.bus.win32, tid);
    let state = user(cpu);
    // Posted messages.
    let q = state.queue(tid)?;
    if let Some(i) = q.posted.iter().position(|m| f.wants(state, m)) {
        if super::ddelparam::is_dde(q.posted[i].message) {
            super::ddelparam::taken(cpu, tid, i, remove);
        }
        let q = user(cpu).queue_mut(tid);
        let m = if remove {
            q.posted.remove(i).unwrap()
        } else {
            q.posted[i].clone()
        };
        return Some((m, Taken::Queued));
    }
    // WM_QUIT.
    if let Some(code) = q.quit
        && f.wants_message(WM_QUIT)
    {
        if remove {
            state.queue_mut(tid).quit = None;
        }
        // It has the time and the cursor's place when it is taken, as on
        // Windows 98 SE (fixtures/probe-boot-ticks/).
        let (x, y) = state.input.cursor;
        let m = Msg {
            message: WM_QUIT,
            wparam: code,
            time: crate::idle::windows_millis(uptime, now),
            x,
            y,
            ..Msg::default()
        };
        return Some((m, Taken::Made));
    }
    if let Some((m, scanned)) = take_queued_input(state, tid, pid, f, remove, asked) {
        return Some((m, Taken::Input(scanned)));
    }
    let due_timer = |state: &State, wanted: fn(&State, &Timer) -> bool| {
        let due = |t: &Timer| {
            t.tid == tid && t.due <= now && timer_wanted(state, t, &f) && wanted(state, t)
        };
        if oldest_first {
            state.timers.iter().position(due)
        } else {
            state.timers.iter().rposition(due)
        }
    };
    // On Windows the help viewer is a program of its own, with a message
    // queue of its own. So its paints come first here, then its timers, and
    // neither waits until the caller has nothing to paint: Hard Truck's
    // menu always has.
    let mut dirty = None;
    if f.wants_message(WM_PAINT) {
        dirty = paint_window(state, tid, f.hwnd);
        if dirty.is_some() && f.hwnd == 0 {
            dirty = winhelp::window_to_paint(state, tid).or(dirty);
        }
    }
    let viewer_timer = due_timer(state, |state, t| winhelp::is_in_viewer(state, t.hwnd));
    // WM_PAINT.
    if let Some(hwnd) = dirty
        && (viewer_timer.is_none() || winhelp::is_in_viewer(state, hwnd))
    {
        // A WM_PAINT that only an internal paint asked for comes once:
        // taken from the queue, it takes the internal paint back, so a
        // window procedure that paints without BeginPaint doesn't get it
        // again and again. Microsoft's documentation of WM_PAINT says
        // so: "The system sends an internal WM_PAINT message only once."
        if let Some(w) = state.window_mut(hwnd)
            && w.update.is_empty()
        {
            w.paint &= !super::paint::PAINT_INTERNAL;
        }
        let (x, y) = state.input.cursor;
        let m = Msg {
            hwnd,
            message: WM_PAINT,
            time: crate::idle::windows_millis(uptime, now),
            x,
            y,
            ..Msg::default()
        };
        return Some((m, Taken::Made));
    }
    // WM_TIMER.
    let i = match viewer_timer {
        Some(i) => i,
        None => due_timer(state, |_, _| true)?,
    };
    let Timer { elapse, due, .. } = state.timers[i];
    let (hwnd, id) = (state.timers[i].hwnd, state.timers[i].id);
    let clip = animate::plays_on_a_thread(cpu, hwnd, id);
    let due = timer_due(cpu, tid, clip, Some(due), now, elapse);
    let state = user(cpu);
    let t = &mut state.timers[i];
    t.due = due;
    *t.seen = false;
    let (x, y) = state.input.cursor;
    let m = Msg {
        hwnd: t.hwnd,
        message: if t.system { WM_SYSTIMER } else { WM_TIMER },
        wparam: t.id,
        lparam: t.proc,
        time: crate::idle::windows_millis(uptime, now),
        x,
        y,
        ..Msg::default()
    };
    if !remove {
        // A non-removing peek materializes the timer as an already-read
        // post. It can still be removed after KillTimer.
        state.queue_mut(tid).posted.push_back(m.clone());
    }
    Some((m, Taken::Queued))
}

/// What a call of GetMessage or PeekMessage makes old as it starts
/// looking, for MsgWaitForMultipleObjects and the low word of
/// GetQueueStatus, whether it finds a message or not and whichever window
/// it looks for. On Windows 98 SE every look makes a posted message old,
/// one filtered to keys too, and one that covers WM_PAINT or WM_TIMER
/// makes the thread's paint and due timers old (probe-input-state/fresh.c:
/// "post A, peek B", "post A, peek -1", "key, post B timer B, peek keys",
/// "timer A, peek B", "paint A, peek B noremove", "timer A, post B, peek
/// B" and "timer A behind post A, peek posted"; GetMessage alike, "get
/// keys, post A queued" and "get all, timer A behind post A"). What a hook
/// or a hit test of the same call posts, paints or sets is new afterwards
/// ("kbd hook posts and rejects, peek keys", "hit test posts, peek all"),
/// and so is what a message another thread sent posts, paints or sets as
/// the call handles it ("sent B posts, peek A"). So this runs as the call
/// starts, before it handles sent messages, and not after a hook. A
/// GetMessage that waits starts over when it wakes (`Task::retry`), and
/// so runs this again; no probe shows what a GetMessage that waited
/// makes old.
fn look_starts(cpu: &mut Cpu, tid: u32, f: Filter) {
    let now = cpu.bus.clock.now_micros();
    let state = user(cpu);
    state.queue_mut(tid).changed &= QS_INPUT;
    let mut seen = 0;
    if f.wants_message(WM_PAINT) {
        seen |= QS_PAINT;
    }
    if f.wants_message(WM_TIMER) {
        seen |= QS_TIMER;
    }
    mark_seen(state, tid, now, seen);
}

/// Whether `message` is a key or a mouse button going down: the input
/// that lets the thread that takes it bring a window to the foreground.
pub(super) fn is_input(message: u32) -> bool {
    // The downs and double clicks of the three buttons.
    let button = |first: u32| (first..first + 9).contains(&message) && (message - first) % 3 != 1;
    let key = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    key || button(WM_LBUTTONDOWN) || button(WM_NCLBUTTONDOWN)
}

/// GetMessageA's and PeekMessageA's steps.
pub fn get_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let tid = current_tid(cpu);
    loop {
        match t.step {
            0 => {
                let f = Filter {
                    hwnd: t.var(GET_HWND),
                    min: t.var(GET_MIN),
                    max: t.var(GET_MAX),
                };
                if t.var(GET_LOOKED) == 0 {
                    t.set(GET_LOOKED, 1);
                    look_starts(cpu, tid, f);
                }
                // A window that was active before its queue was joined with
                // another hears so before what the other thread sends it.
                // So does one that came in front, before a ShowWindowAsync
                // (fixtures/probe-show-other-thread, 47).
                let state = user(cpu);
                if (state.has_left(tid) || state.shows_next(tid))
                    && let Some(next) = super::input::take_activation(cpu, 4)
                {
                    return next;
                }
                // Messages other threads sent come first.
                if let Some(next) = handle_sent(cpu, 1) {
                    return next;
                }
                // So does what the queue has to do as the foreground came
                // or went.
                if let Some(next) = super::input::take_activation(cpu, 4) {
                    return next;
                }
                if let Some(next) = journal_next(cpu, t, tid, &f) {
                    return next;
                }
                let flags = t.var(GET_FLAGS);
                let remove = flags & PM_REMOVE != 0;
                let asked = asked(t);
                let taken = take_message(cpu, tid, f, remove, asked.as_deref());
                if t.var(GET_RETAIN) != 0 {
                    *user(cpu).queue_mut(tid).retained_input |= t.var(GET_RETAIN);
                }
                if let Some((m, taken)) = taken {
                    // Make the input the filter covers old before guest
                    // hooks or hit tests can queue new work. A look that
                    // finds another window's message after passing over
                    // a move for A leaves the move old
                    // (probe-input-state/fresh.c, "move A, key B, peek B
                    // once" and "move A, post B, peek B once").
                    user(cpu).queue_mut(tid).changed &= !input_filter_mask(f);
                    if matches!(m.message, WM_TIMER | WM_SYSTIMER) && flags & PM_NOYIELD == 0 {
                        input_idle(cpu);
                    }
                    t.set(GET_REMOVE, remove as u32);
                    // The window under the cursor tells which part of it
                    // a mouse message is in, before anything else sees
                    // the message. One whose window isn't asked keeps
                    // the part it was queued with.
                    if let Taken::Input(ScannedInput { at, retargeted }) = taken
                        && super::input::is_hit_tested(m.message)
                    {
                        for (k, w) in m.words().into_iter().enumerate() {
                            t.set(GET_TESTED + k, w);
                        }
                        t.set(GET_TESTED_AT, at as u32);
                        t.set(GET_RETARGETED, retargeted as u32);
                        if asked.is_some() && subclass_hit(user(cpu), &m) {
                            for (k, word) in m.words().into_iter().enumerate() {
                                t.set(GET_ORIGINAL + k, word);
                            }
                        } else if t.var(GET_ORIGINAL) != 0 {
                            t.set(GET_ORIGINAL, 0);
                        }
                        if super::input::asks_hit_test(user(cpu), &m) {
                            let lp = super::make_long(m.x, m.y);
                            return super::window::send(cpu, m.hwnd, WM_NCHITTEST, 0, lp, 8);
                        }
                        if let Some(next) = hit_answered(cpu, t, tid, None) {
                            return next;
                        }
                        continue;
                    }
                    if let Some(next) = deliver(cpu, t, tid, &m, taken) {
                        return next;
                    }
                    continue;
                }
                if flags & PM_NOYIELD == 0 {
                    input_idle(cpu);
                }
                if flags & WAITS == 0 {
                    return Next::Done(FALSE);
                }
                let mut deadline = next_timer(user(cpu), tid);
                if super::hook::has(cpu, WH_JOURNALPLAYBACK)
                    && let Some(due) = *user(cpu).journal_wait
                {
                    deadline = Some(deadline.map_or(due, |d| d.min(due)));
                }
                let wait = Wait {
                    deadline,
                    timeout_result: 0,
                    queue: Some(QueueWait {
                        mask: QS_ALLINPUT,
                        filter: f,
                        ..QueueWait::default()
                    }),
                    ..Wait::default()
                };
                t.retry(cpu);
                thread::block(cpu, wait);
                return Next::Stop;
            }
            1 => {
                if reply_sent(cpu, value) {
                    return sender_goes_on(cpu, t);
                }
                t.step = 0;
            }
            4 => t.step = 0,
            5 => {
                // The answer to WM_MOUSEACTIVATE: 0 activates as
                // MA_ACTIVATE does. A click that is eaten isn't returned:
                // the thread looks for the next message.
                use super::input::{MA_ACTIVATE, MA_ACTIVATEANDEAT, MA_NOACTIVATEANDEAT};
                let top = t.var(GET_ACTIVATE);
                let eat = value == MA_ACTIVATEANDEAT || value == MA_NOACTIVATEANDEAT;
                t.set(GET_ACTIVATE, eat as u32);
                t.step = 6;
                let activates = matches!(value, 0 | MA_ACTIVATE | MA_ACTIVATEANDEAT);
                if activates && user(cpu).is_window(top) {
                    return Next::call(address_of(cpu, "ActivateByClick"), &[top], 6);
                }
            }
            6 => {
                t.step = if t.var(GET_ACTIVATE) != 0 { 0 } else { 3 };
            }
            3 => {
                // Windows sends WM_SETCURSOR for the mouse message, and
                // the window's answer sets the cursor.
                let hwnd = t.var(GET_CURSOR_HWND);
                if hwnd != 0 {
                    t.set(GET_CURSOR_HWND, 0);
                    if user(cpu).is_window(hwnd) {
                        let lp = t.var(GET_CURSOR_LP);
                        return super::window::send(cpu, hwnd, WM_SETCURSOR, hwnd, lp, 3);
                    }
                }
                if super::hook::due(cpu, WH_GETMESSAGE) {
                    let remove = t.var(GET_REMOVE);
                    return super::hook::call(cpu, WH_GETMESSAGE, 0, remove, t.var(GET_MSG), 2);
                }
                return Next::Done(t.var(GET_RESULT));
            }
            8 => {
                // The window's answer to WM_NCHITTEST.
                if let Some(next) = hit_answered(cpu, t, tid, Some(value)) {
                    return next;
                }
            }
            9 => {
                // What the journal playback hook returned for HC_GETNEXT:
                // the milliseconds to wait before its event plays. After
                // the wait it is asked again, for the same event.
                if value != 0 {
                    let now = cpu.bus.clock.now_micros();
                    *user(cpu).journal_wait = Some(now + value as u64 * 1000);
                    t.step = 0;
                    continue;
                }
                *user(cpu).journal_wait = None;
                let w = read_words(cpu, t.scratch, 3);
                let queues = user(cpu).queues.iter();
                let before: Vec<_> = queues
                    .map(|q| (q.tid, q.input.len(), q.input.back().cloned()))
                    .collect();
                super::input::play_event(cpu, w[0], w[1], w[2]);
                let state = user(cpu);
                *state.journal_to = input_changed(state, &before);
                return super::hook::call(cpu, WH_JOURNALPLAYBACK, HC_SKIP, 0, 0, 10);
            }
            10 => t.step = 0,
            7 => {
                // What the keyboard's or the mouse's hook returned.
                let w: [u32; 7] = std::array::from_fn(|k| t.var(GET_HOOKED + k));
                let m = Msg::from_words(&w);
                let remove = t.var(GET_REMOVE) != 0;
                if remove {
                    user(cpu).queue_mut(tid).input_removed(m.message);
                }
                if value != 0 {
                    // Thrown away, also by a peek that leaves messages
                    // in the queue: the thread looks for the next one.
                    if !remove {
                        drop_input(cpu, tid, &m, true);
                    }
                    t.step = 0;
                    continue;
                }
                if let Some(next) = found(
                    cpu,
                    t,
                    tid,
                    &m,
                    Taken::Input(ScannedInput {
                        at: 0,
                        retargeted: false,
                    }),
                ) {
                    return next;
                }
            }
            _ => return Next::Done(t.var(GET_RESULT)),
        }
    }
}

/// WH_JOURNALPLAYBACK, and the codes it is called with: for the event to
/// play, and to go on to the next.
const WH_JOURNALPLAYBACK: u32 = super::hook::WH_JOURNALPLAYBACK as u32;
const HC_GETNEXT: u32 = 1;
const HC_SKIP: u32 = 2;

/// The W32 version that first keeps a journal playback hook's wait and
/// the thread its last event went to.
pub const JOURNAL_SAVED: u16 = 173;

/// While a journal playback hook is set, the keys and the mouse come from
/// it, one event each time the thread `tid` looks for a message of the
/// devices and the hook is due (`journal_due`), unless a message posted
/// to it that the filter `f` lets through waits, as those come before the
/// devices' (as the WM_CHAR of a key does). The hook is called with
/// HC_GETNEXT and an EVENTMSG to fill (in the task's scratch space): it
/// returns the milliseconds to wait, and once it returns 0 the event
/// plays (`input::play_event`) and the hook is called with HC_SKIP, before
/// the thread takes the event's message. So Windows 98 SE does it: it asks
/// for the same event again after the wait, and calls HC_SKIP before the
/// program gets the message (fixtures/probe-journal-playback). What comes
/// next, if it calls the hook.
fn journal_next(cpu: &mut Cpu, t: &mut Task, tid: u32, f: &Filter) -> Option<Next> {
    if !super::hook::playing(cpu) {
        let state = user(cpu);
        *state.journal_wait = None;
        *state.journal_to = 0;
        return None;
    }
    let now = cpu.bus.clock.now_micros();
    if !journal_due(&cpu.bus.win32, tid, now) {
        return None;
    }
    let state = user(cpu);
    let posted = state
        .queue(tid)
        .is_some_and(|q| q.posted.iter().any(|m| f.wants(state, m)));
    if posted {
        return None;
    }
    let at = scratch(cpu, t)?;
    write_words(cpu, at, &[0; 5]);
    let next = super::hook::call(cpu, WH_JOURNALPLAYBACK, HC_GETNEXT, 0, at, 9);
    Some(next)
}

/// Whether the thread `tid` is to ask a journal playback hook for its
/// next event at `now`: one of the thread's hooks would run
/// (`hook::runs_for`), the wait the hook asked for has passed, and neither
/// the thread's own queue nor that of the thread the last event went to
/// holds a message of the devices. Windows asks for the next event only
/// once the program took the last one (fixtures/probe-journal-playback).
/// The thread that took it may not be the one whose hook plays: a thread
/// waiting for a message is ready when this holds (`wait_ready`), so the
/// hook's thread goes on once the other took the event. Input left in
/// other threads' queues, which may never take it, doesn't hold the hook
/// back.
fn journal_due(win32: &crate::win32::Win32, tid: u32, now: u64) -> bool {
    let Some((p, _)) = crate::win32::thread::find(win32, tid) else {
        return false;
    };
    let pid = win32.processes[p].id;
    let state = &win32.user;
    let input = |tid: u32| state.queue(tid).is_some_and(|q| !q.input.is_empty());
    super::hook::runs_for(state, tid, pid, super::hook::WH_JOURNALPLAYBACK)
        && state.journal_wait.is_none_or(|due| now >= due)
        && !input(tid)
        && !input(*state.journal_to)
}

/// The thread whose input queue changed between `before` (each queue's
/// thread, length and last message) and now, 0 for none: the one a
/// journal playback hook's event went to.
fn input_changed(state: &super::State, before: &[(u32, usize, Option<Msg>)]) -> u32 {
    let same = |q: &Queue| {
        let now = (q.input.len(), q.input.back());
        before
            .iter()
            .any(|(tid, len, last)| *tid == q.tid && (*len, last.as_ref()) == now)
    };
    state.queues.iter().find(|q| !same(q)).map_or(0, |q| q.tid)
}

/// The task's scratch space for a hook's structure (a MOUSEHOOKSTRUCT or
/// an EVENTMSG), made on the stack the first time; None where the stack
/// can't take it.
fn scratch(cpu: &mut Cpu, t: &mut Task) -> Option<u32> {
    if t.scratch == 0 {
        let at = cpu.esp().wrapping_sub(SCRATCH_SIZE) & !3;
        if !cpu.bus.guest_probe(at, SCRATCH_SIZE as usize, true) {
            return None;
        }
        cpu.set_esp(at);
        t.scratch = at;
    }
    Some(t.scratch)
}

/// The scratch space's size: MOUSEHOOKSTRUCT's and EVENTMSG's.
const SCRATCH_SIZE: u32 = 20;

/// HC_ACTION and HC_NOREMOVE: the code a keyboard or mouse hook gets
/// for a message taken out of the queue, and for one left in it.
const HC_ACTION: u32 = 0;
const HC_NOREMOVE: u32 = 3;

/// Return the message `m` that the thread took from where `taken` says:
/// the keyboard's and the mouse's hooks see what the devices did before
/// the program does, and a hook that returns nonzero throws it away.
/// What comes next, if it calls into the program; otherwise the task goes
/// on at the step this sets.
fn deliver(cpu: &mut Cpu, t: &mut Task, tid: u32, m: &Msg, taken: Taken) -> Option<Next> {
    let input = matches!(taken, Taken::Input(_));
    // Even a hook that swallows this message has seen its input class.
    if input {
        user(cpu).queue_mut(tid).changed &= !qs_of(m.message);
    }
    if input && let Some((kind, wp, lp)) = input_hook(cpu, t, m) {
        for (k, w) in m.words().into_iter().enumerate() {
            t.set(GET_HOOKED + k, w);
        }
        let code = if t.var(GET_REMOVE) != 0 {
            // Inside a removing hook the input is no longer new, but
            // Windows still reports its class in the high word.
            *user(cpu).queue_mut(tid).retained_input |= qs_of(m.message);
            HC_ACTION
        } else {
            HC_NOREMOVE
        };
        return Some(super::hook::call(cpu, kind, code, wp, lp, 7));
    }
    found(cpu, t, tid, m, taken)
}

/// The window's answer to WM_NCHITTEST for the devices' mouse message
/// the thread found (GET_TESTED), or None where the window wasn't asked,
/// which keeps the part the message was queued with: the message as the
/// answer makes it (`input::hit_tested`). A peek that leaves it in the
/// queue leaves it there as it now is. One the filter doesn't want as it
/// now is stays where it was in the queue, as Windows leaves a message
/// the filter skips there, and the thread looks for another. What comes
/// next, if it calls into the program; otherwise the task goes on at the
/// step this sets.
///
/// A window that answers HTTRANSPARENT passes the message on to the
/// thread's window below it at the point: a child's sibling below it,
/// else its parent, which is asked in turn, as Windows 98 SE does
/// (probe-input-state/routes3.c, "transparent child over sibling" and
/// "transparent child, no sibling"). A click for a disabled window there
/// goes as `take_queued_input` says (routes3.c, "own transparent over
/// disabled"). A move for a disabled window there goes to it unasked, as
/// one over it does: a disabled window ends the search and isn't asked
/// (`input::asks_hit_test`). With none of the thread's windows there, the
/// message is thrown away, also by a peek that leaves messages in the
/// queue, and the key state takes it as if read (queues.c, "foreign
/// right"; routes3.c, "foreign below, peek, read").
fn hit_answered(cpu: &mut Cpu, t: &mut Task, tid: u32, answer: Option<u32>) -> Option<Next> {
    let w: [u32; 7] = std::array::from_fn(|k| t.var(GET_TESTED + k));
    let m = Msg::from_words(&w);
    let pid = super::current_pid(cpu);
    let state = user(cpu);
    let remove = t.var(GET_REMOVE) != 0;
    let retargeted = t.var(GET_RETARGETED) != 0;
    let hit = answer.unwrap_or(super::input::HTTRANSPARENT);
    if answer == Some(super::input::HTTRANSPARENT) {
        let Some(hwnd) = behind_hit(state, tid, &m) else {
            if remove {
                state.queue_mut(tid).input_removed(m.message);
                super::input::message_taken(state, &m);
            } else {
                drop_input(cpu, tid, &m, true);
            }
            t.step = 0;
            return None;
        };
        let next = super::input::retarget_mouse(state, m.clone(), hwnd);
        if !remove
            && let Some(queued) = state.queue_mut(tid).input.iter_mut().find(|x| **x == m)
        {
            *queued = next.clone();
        }
        let class = qs_of(m.message);
        if class == QS_MOUSEBUTTON && super::input::takes_no_clicks(state, hwnd) {
            // A peek that leaves messages in the queue leaves it there for
            // that window, where the next scan passes over it; a removing
            // read has thrown it away, and a release lets its button go
            // (`release_dropped`).
            if remove {
                t.set(GET_RETAIN, t.var(GET_RETAIN) | class);
                release_dropped(state, &m);
            }
            t.step = 0;
            return None;
        }
        let asks = super::input::asks_hit_test(state, &next);
        for (k, word) in next.words().into_iter().enumerate() {
            t.set(GET_TESTED + k, word);
        }
        t.set(GET_RETARGETED, 1);
        if !asks {
            return hit_answered(cpu, t, tid, None);
        }
        let lp = super::make_long(m.x, m.y);
        return Some(super::window::send(cpu, hwnd, WM_NCHITTEST, 0, lp, 8));
    }
    let tested = super::input::hit_tested(state, &m, hit);
    let f = Filter {
        hwnd: t.var(GET_HWND),
        min: t.var(GET_MIN),
        max: t.var(GET_MAX),
    };
    let wanted = f.wants(state, &tested);
    let retained = if t.var(GET_ORIGINAL) != 0 {
        // A later read starts at the top even if PM_NOREMOVE found
        // a matching window below the subclass.
        let raw: [u32; 7] = std::array::from_fn(|k| t.var(GET_ORIGINAL + k));
        Some(Msg::from_words(&raw))
    } else {
        None
    };
    let queued_msg = retained.as_ref().unwrap_or(&tested);
    if !remove {
        let q = state.queue_mut(tid);
        if let Some(queued) = q.input.iter_mut().find(|x| **x == m) {
            *queued = queued_msg.clone();
        }
    } else if wanted {
        input_taken(state, tid, pid, &tested);
    } else {
        let q = state.queue_mut(tid);
        let at = (t.var(GET_TESTED_AT) as usize).min(q.input.len());
        q.input.insert(at, queued_msg.clone());
    }
    if !wanted {
        let n = t.var(GET_ASKED);
        if n < ASKED_MAX {
            for (k, word) in queued_msg.words().into_iter().enumerate() {
                t.set(GET_ASKED + 1 + 7 * n as usize + k, word);
            }
        }
        t.set(GET_ASKED, n.saturating_add(1));
        t.step = 0;
        return None;
    }
    let visible = mouse_message_for_delivery(state, &tested);
    let at = t.var(GET_TESTED_AT) as usize;
    deliver(
        cpu,
        t,
        tid,
        &visible,
        Taken::Input(ScannedInput { at, retargeted }),
    )
}

/// A mouse button's release `m` thrown away unread lets the button go in
/// the key state, as one read does, so a button pressed over a window
/// that is then disabled or destroyed isn't held down for good, and
/// later moves don't carry it in wParam (`mouse_message_for_delivery`).
/// A press thrown away keeps the rules of where it was dropped. The
/// captures agree: a release thrown away behind a transparent popup
/// leaves the button up (probe-input-state/routes3.c, "disabled behind
/// popup, up": state=0001).
fn release_dropped(state: &mut super::State, m: &Msg) {
    let offset = if m.message >= WM_MOUSEMOVE {
        m.message - WM_MOUSEMOVE
    } else {
        m.message.wrapping_sub(WM_NCMOUSEMOVE)
    };
    if matches!(offset, 2 | 5 | 8) {
        let up = Msg {
            message: WM_MOUSEMOVE + offset,
            ..m.clone()
        };
        super::input::message_taken(state, &up);
    }
}

/// The mouse messages the call asked WM_NCHITTEST about and passed over
/// (GET_ASKED), or None once there were too many to keep.
fn asked(t: &Task) -> Option<Vec<Msg>> {
    let n = t.var(GET_ASKED);
    (n <= ASKED_MAX).then(|| {
        (0..n as usize)
            .map(|i| {
                let w: [u32; 7] = std::array::from_fn(|k| t.var(GET_ASKED + 1 + 7 * i + k));
                Msg::from_words(&w)
            })
            .collect()
    })
}

/// The client mouse message `m` as the program gets it: Windows 98 SE
/// works out its buttons and keys from the thread's key state as the
/// thread reads it, after a read that removes it has taken the message
/// in, before one that leaves it. Right down, left down and right up,
/// queued before the first read, give MK_RBUTTON, both and MK_LBUTTON
/// read in turn, and MK_LBUTTON, both and MK_LBUTTON with the left down
/// read first; a PM_NOREMOVE peek gives none. It is so on an opaque
/// window, through a transparent popup and on a caption the program
/// says is client area (probe-input-state/routes3.c, "wp opaque", "wp
/// through popup" and "wp caption as client"; routes2.c, "caption
/// becomes client, peek").
fn mouse_message_for_delivery(state: &State, m: &Msg) -> Msg {
    let mut visible = m.clone();
    if (WM_MOUSEMOVE..=WM_MOUSEMOVE + 9).contains(&m.message) {
        visible.wparam = super::input::queued_mouse_flags(&state.input);
    }
    visible
}

/// What tells the input message `m` from the others in `Queue::extras`,
/// also after the read made another message of it: its class, time and
/// place.
pub fn extra_key(m: &Msg) -> [u32; 4] {
    [qs_of(m.message), m.time, m.x as u32, m.y as u32]
}

/// Whether the queued message `queued` is the one `m` a look found:
/// `m` has the window and the message a key got as it was read
/// (`key_target`), and a client mouse message's buttons and keys as
/// they were then (`mouse_message_for_delivery`).
fn same_input(queued: &Msg, m: &Msg) -> bool {
    if qs_of(m.message) == QS_KEY {
        let key = |k: &Msg| (k.wparam, k.lparam, k.time, k.x, k.y);
        return qs_of(queued.message) == QS_KEY && key(queued) == key(m);
    }
    if (WM_MOUSEMOVE..=WM_MOUSEMOVE + 9).contains(&m.message) {
        let mut original = queued.clone();
        original.wparam = m.wparam;
        return original == *m;
    }
    queued == m
}

/// The thread took the devices' message `m` out of its queue: the key
/// state follows it, and a key or button the user pressed lets its
/// process `pid` bring a window to the foreground. A message a program
/// posts, even one of these, doesn't count.
fn input_taken(state: &mut super::State, tid: u32, pid: u32, m: &Msg) {
    state.queue_mut(tid).input_removed(m.message);
    super::input::message_taken(state, m);
    if is_input(m.message) {
        state.input.last_input = pid;
    }
}

/// WH_KEYBOARD and WH_MOUSE.
const WH_KEYBOARD: u32 = super::hook::WH_KEYBOARD as u32;
const WH_MOUSE: u32 = super::hook::WH_MOUSE as u32;

/// The hook a message of the devices goes to, if the thread has one,
/// with its wParam and lParam: for a key, its virtual key and the
/// message's lParam; for the mouse, the message and a MOUSEHOOKSTRUCT
/// (the point on the screen, the window, the hit test code and the extra
/// information) in the task's scratch space, which this makes on the
/// stack the first time.
fn input_hook(cpu: &mut Cpu, t: &mut Task, m: &Msg) -> Option<(u32, u32, u32)> {
    let hit = match m.message {
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            if !super::hook::has(cpu, WH_KEYBOARD) {
                return None;
            }
            return Some((WH_KEYBOARD, m.wparam, m.lparam));
        }
        // From WM_MOUSEMOVE to WM_MOUSEWHEEL, then the non-client
        // messages, whose wParam is the hit test code.
        WM_MOUSEMOVE..=0x020A => super::input::HTCLIENT,
        WM_NCMOUSEMOVE..=0x00A9 => m.wparam,
        _ => return None,
    };
    if !super::hook::has(cpu, WH_MOUSE) {
        return None;
    }
    let at = scratch(cpu, t)?;
    let words = [m.x as u32, m.y as u32, m.hwnd, hit, 0];
    write_words(cpu, at, &words);
    Some((WH_MOUSE, m.message, at))
}

/// Take the devices' message `m`, which a hook threw away (`read`) or
/// which no window of the thread takes, out of the thread `tid`'s queue,
/// where a peek left it. Input a hook threw away moves the key state as
/// input read does (probe-input-state/routes3.c, "key down rejected" and
/// "button down rejected"); input no window took leaves it.
fn drop_input(cpu: &mut Cpu, tid: u32, m: &Msg, read: bool) {
    let state = user(cpu);
    let index = state.queue(tid).and_then(|q| {
        q.input.iter().position(|queued| same_input(queued, m))
    });
    if let Some(i) = index {
        let q = state.queue_mut(tid);
        q.input.remove(i);
        q.input_removed(m.message);
        if read {
            super::input::message_taken(state, m);
        }
    }
}

/// A message GetMessageA or PeekMessageA found where `taken` says and
/// returns: it goes to the program's MSG, the queue keeps its time and
/// place, and a mouse message of the devices sets the cursor and may
/// activate the window clicked. What comes next, if it calls into the
/// program; otherwise the task goes on at the step this sets.
fn found(cpu: &mut Cpu, t: &mut Task, tid: u32, m: &Msg, taken: Taken) -> Option<Next> {
    write_words(cpu, t.var(GET_MSG), &m.words());
    let flags = t.var(GET_FLAGS);
    let remove = t.var(GET_REMOVE) != 0;
    let input = matches!(taken, Taken::Input(_));
    let state = user(cpu);
    let q = state.queue_mut(tid);
    // GetMessageTime and GetMessagePos keep the last message's time and
    // place through a WM_PAINT or a WM_QUIT that Windows makes as it is
    // taken, also when a peek leaves it there, and follow every other
    // message, a WM_PAINT or a WM_QUIT the program posted and a WM_TIMER
    // included, as on Windows 98 SE (fixtures/probe-boot-ticks/).
    if taken != Taken::Made {
        q.last_time = m.time;
        q.last_pos = (m.x, m.y);
        let at = q.extras.iter().position(|e| input && e.0 == extra_key(m));
        *q.last_extra = at.map_or(0, |i| q.extras[i].1);
        if let Some(i) = at.filter(|_| remove) {
            q.extras.drain(..=i);
        }
    }
    // A mouse move the call returns, client or non-client, removed or
    // not, from an opaque window or through a transparent popup, by
    // PeekMessage or GetMessage, stays new for MsgWaitForMultipleObjects
    // and GetQueueStatus while no input is queued behind it, until the
    // next look that covers moves finds none. A click or a key queued
    // behind the move makes it old (probe-input-state/fresh.c: "move over
    // B, wait", "move over B, read all", "nc move over B, read all",
    // "move over B, get all", "move through popup, read all", "move over
    // B, peek move noremove", "move and click K, move over B, peek B
    // once" and "move over B, empty peek, wait"; against "move over B,
    // click B, read move", "move over B, key, read move" and "move A,
    // key A, click B, peek B once"). GET_TESTED_AT is where the move was
    // in the queue.
    if input && qs_of(m.message) == QS_MOUSEMOVE {
        let after = t.var(GET_TESTED_AT) as usize + usize::from(!remove);
        let input = QS_KEY | QS_MOUSEMOVE | QS_MOUSEBUTTON;
        if !q.input.iter().skip(after).any(|x| qs_of(x.message) & input != 0) {
            q.changed |= QS_MOUSEMOVE;
        }
    }
    let result = if flags & WAITS != 0 {
        (m.message != WM_QUIT) as u32
    } else {
        TRUE
    };
    t.set(GET_RESULT, result);
    // A mouse message that was posted sets no cursor and activates
    // nothing: on Windows 98 SE a window that a film's window posts its
    // mouse messages to gets no WM_SETCURSOR, WM_MOUSEACTIVATE or
    // WM_ACTIVATE with them (fixtures/probe-dshow-full-screen, cases H
    // and J).
    let from_mouse = remove && matches!(taken, Taken::Input(_));
    let cursor = super::input::sets_cursor(cpu, m).filter(|_| from_mouse);
    let (hwnd, lp) = cursor.unwrap_or((0, 0));
    t.set(GET_CURSOR_HWND, hwnd);
    t.set(GET_CURSOR_LP, lp);
    // A click on a window that isn't the active one in the foreground:
    // WM_MOUSEACTIVATE asks the window under the cursor whether it
    // activates its top-level window, and whether the click is still
    // delivered.
    if from_mouse && let Some((top, lp)) = super::input::click_activates(cpu, m) {
        t.set(GET_ACTIVATE, top);
        return Some(super::window::send(
            cpu,
            m.hwnd,
            WM_MOUSEACTIVATE,
            top,
            lp,
            5,
        ));
    }
    t.step = 3;
    None
}

/// The variables of DispatchMessageA's task.
const DISPATCH_KIND: usize = 0;
const DISPATCH_MSG: usize = 1;
const DISPATCH_NORMAL: u32 = 0;
/// SendMessageCallbackA within the thread: send the message, then call
/// the callback with its result. Its variables after the kind: the
/// window, the message, its parameters, the callback and its data.
const DISPATCH_CALLBACK_NOW: u32 = 1;
/// CallWindowProcA: call the window procedure directly, without
/// DispatchMessageA's post-WM_PAINT handling.
const DISPATCH_CALL_PROC: u32 = 2;

/// DispatchMessageA(msg): the window procedure's result.
pub fn dispatch_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let m = Msg::read(cpu, args[0]);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let caret = m.message == WM_SYSTIMER && m.lparam == super::input::CARET_PROC;
    if (m.message == WM_TIMER || m.message == WM_SYSTIMER) && m.lparam != 0 && !caret {
        // A timer's callback, if the timer is there.
        let state = user(cpu);
        let found = state
            .timers
            .iter()
            .any(|t| t.proc == m.lparam && t.id == m.wparam && t.hwnd == m.hwnd);
        if !found {
            return Some(0);
        }
        // GetTickCount's time, Windows 3.1's for a Win16 task with its
        // GetTickCount (`win16::task_now`).
        let time = crate::win16::task_now(cpu);
        return task::start(
            cpu,
            TASK_DISPATCH,
            vec![DISPATCH_NORMAL, m.lparam, m.hwnd, m.message, m.wparam, time],
            0,
        );
    }
    if m.hwnd == 0 {
        return Some(0);
    }
    let tid = current_tid(cpu);
    let Some(w) = user(cpu).window(m.hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    if w.tid != tid {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    // The hover's system timer (track.rs): DispatchMessage runs it, and
    // the window procedure doesn't see it, as NT's and ReactOS's system
    // timer procedures and Wine's dispatch_message do.
    if m.message == WM_SYSTIMER && m.wparam == super::track::ID_TRACK_MOUSE {
        super::track::hover_timer(cpu, m.hwnd);
        return Some(0);
    }
    // The caret's too, with 1 for the result (fixtures/probe-caret-blink).
    if caret {
        super::input::blink(cpu, m.hwnd);
        return Some(1);
    }
    let proc = w.proc;
    if !callable(proc) {
        return Some(0);
    }
    let mut vars = vec![DISPATCH_NORMAL, proc, m.hwnd, m.message, m.wparam, m.lparam];
    if m.message == WM_PAINT {
        let mask = super::paint::PAINT_IN_DISPATCH | super::paint::PAINT_BEGUN;
        let prev = user(cpu).window_mut(m.hwnd).map_or(0, |w| {
            let p = w.paint & mask;
            w.paint = (w.paint & !mask) | super::paint::PAINT_IN_DISPATCH;
            p
        });
        vars.push(prev);
    }
    task::start(cpu, TASK_DISPATCH, vars, 0)
}

/// DispatchMessageA's steps.
pub fn dispatch_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let kind = t.var(DISPATCH_KIND);
    if kind == DISPATCH_CALLBACK_NOW {
        let [hwnd, msg, wp, lp, callback, data] = [1, 2, 3, 4, 5, 6].map(|i| t.var(i));
        return match t.step {
            0 => Next::call(address_of(cpu, "SendMessageA"), &[hwnd, msg, wp, lp], 1),
            1 if callable(callback) => Next::call(callback, &[hwnd, msg, data, value], 2),
            _ => Next::Done(TRUE),
        };
    }
    let args: Vec<u32> = t.vars[DISPATCH_MSG + 1..DISPATCH_MSG + 5].to_vec();
    match t.step {
        0 => Next::call(t.var(DISPATCH_MSG), &args, 1),
        1 => {
            let (hwnd, msg) = (args[0], args[1]);
            if kind == DISPATCH_NORMAL && msg == WM_PAINT {
                let mask = super::paint::PAINT_IN_DISPATCH | super::paint::PAINT_BEGUN;
                let prev = t.var(DISPATCH_MSG + 5);
                let begun = user(cpu).window_mut(hwnd).is_some_and(|w| {
                    let b = w.paint & super::paint::PAINT_BEGUN != 0;
                    w.paint = (w.paint & !mask) | prev;
                    b
                });
                // A window that painted without BeginPaint still gets
                // WM_NCPAINT and WM_ERASEBKGND it needs. If BeginPaint
                // ran and the window invalidated itself afterwards,
                // Windows 98 SE defers WM_ERASEBKGND to the next
                // WM_PAINT (fixtures/probe-child-zorder, C8).
                t.set(DISPATCH_MSG + 6, value);
                if !begun && let Some(next) = super::paint::pending_erase(cpu, hwnd, 2) {
                    return next;
                }
            }
            Next::Done(value)
        }
        _ => Next::Done(t.var(DISPATCH_MSG + 6)),
    }
}

/// How a broadcast's task (`broadcast_step`) gives each window the
/// message: with SendMessageA, returning TRUE; with SendNotifyMessageA,
/// returning TRUE; with SendNotifyMessageA at the end of a call of the
/// system's that returns 0 when it succeeds (`notify_all`).
const BROADCAST_SEND: u32 = 0;
const BROADCAST_NOTIFY: u32 = 1;
const BROADCAST_SYSTEM: u32 = 2;
/// With SendMessageTimeoutA and the timeout that follows the next
/// window's place, returning TRUE.
const BROADCAST_TIMEOUT: u32 = 3;

/// The top-level windows that a broadcast of `msg` by the running thread
/// goes to, or None when it goes to none and the call returns TRUE.
///
/// On Windows 98 SE PostMessageA, SendMessageA and SendNotifyMessageA of
/// a Win32 program to the broadcast address give a message from WM_USER
/// to 0xBFFF to no window, and one of RegisterWindowMessageA's to all
/// (fixtures/probe-display-change-sent). A Win16 task's SendMessage and
/// PostMessage to the broadcast address, which 16-bit USER hands on to
/// these, give such a message to the windows of Win16 tasks, its own
/// and another's, and not to a Win32 program's window, and return 1; a
/// registered message goes to all of them
/// (fixtures/probe-win16-private-broadcast). The launcher that
/// Civilization II Multiplayer Gold's IVI_95NT.EXE starts broadcasts
/// WM_USER with SendMessage.
///
/// Program Manager's window, which Explorer has on Windows 98 from the
/// start, is made here by the first broadcast of WM_DDE_INITIATE, before
/// the windows are listed, so that it gets the message: SendMessageA's
/// and SendNotifyMessageA's broadcasts reach it, and PostMessageA's skip
/// it, as it has no queue.
fn broadcast_windows(cpu: &mut Cpu, msg: u32) -> Option<Vec<u32>> {
    if msg == super::progman::WM_DDE_INITIATE {
        super::progman::server(cpu);
    }
    let win32 = &cpu.bus.win32;
    let windows = win32.user.top_levels();
    if !(WM_USER..0xC000).contains(&msg) {
        return Some(windows);
    }
    if !crate::win16::is_task(win32, current_tid(cpu)) {
        return None;
    }
    let of_task = |h: &u32| {
        let tid = win32.user.window(*h).map_or(0, |w| w.tid);
        crate::win16::is_task(win32, tid)
    };
    Some(windows.into_iter().filter(of_task).collect())
}

/// Give `msg` with `wp` and `lp` to `windows`, one after the other, as
/// `how` says.
fn broadcast(
    cpu: &mut Cpu,
    msg: u32,
    wp: u32,
    lp: u32,
    how: u32,
    windows: Vec<u32>,
) -> Option<u32> {
    let mut vars = vec![msg, wp, lp, how, 0];
    vars.extend(windows);
    task::start(cpu, TASK_BROADCAST, vars, 0)
}

/// SendNotifyMessageA(HWND_BROADCAST, msg, wp, lp) as the system makes
/// it at the end of a call that returns 0 when it succeeds, as
/// ChangeDisplaySettings does with WM_DISPLAYCHANGE: the call returns 0.
pub fn notify_all(cpu: &mut Cpu, msg: u32, wp: u32, lp: u32) -> Option<u32> {
    let windows = user(cpu).top_levels();
    broadcast(cpu, msg, wp, lp, BROADCAST_SYSTEM, windows)
}

/// WM_SYSCOLORCHANGE to every top-level window, at the end of
/// SetSysColors, which returns TRUE: the calling thread's windows get it
/// before the call returns (fixtures/probe-win16-sys-colors).
pub fn sys_colors_changed(cpu: &mut Cpu) -> Option<u32> {
    let windows = user(cpu).top_levels();
    broadcast(cpu, WM_SYSCOLORCHANGE, 0, 0, BROADCAST_NOTIFY, windows)
}

/// The variables of a broadcast: the message, its parameters, how the
/// windows get it (`BROADCAST_SEND` and the others), the next window's
/// place, SendMessageTimeoutA's timeout with `BROADCAST_TIMEOUT`, then
/// the windows.
pub fn broadcast_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let how = t.var(3);
    let first = if how == BROADCAST_TIMEOUT { 6 } else { 5 };
    loop {
        let at = t.var(4) as usize;
        let Some(&hwnd) = t.vars.get(first + at) else {
            return Next::Done(if how == BROADCAST_SYSTEM { 0 } else { TRUE });
        };
        t.set(4, at as u32 + 1);
        if user(cpu).is_window(hwnd) {
            let args = [hwnd, t.var(0), t.var(1), t.var(2)];
            if how == BROADCAST_TIMEOUT {
                let [hwnd, msg, wp, lp] = args;
                let timed = [hwnd, msg, wp, lp, 0, t.var(5), 0];
                return Next::call(address_of(cpu, "SendMessageTimeoutA"), &timed, 1);
            }
            let call = if how == BROADCAST_SEND {
                "SendMessageA"
            } else {
                "SendNotifyMessageA"
            };
            return Next::call(address_of(cpu, call), &args, 1);
        }
    }
}

/// GetQueueStatus(flags): what is in the queue (the high word) and what
/// came since it was last asked (the low word).
pub fn get_queue_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::input::poll(cpu);
    let tid = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let mask = args[0];
    let mut have = 0;
    let mut changed = 0;
    for bit in [
        QS_KEY,
        QS_MOUSEMOVE,
        QS_MOUSEBUTTON,
        QS_POSTMESSAGE,
        QS_TIMER,
        QS_PAINT,
        QS_SENDMESSAGE,
    ] {
        if mask & bit == 0 {
            continue;
        }
        let wait = QueueWait {
            mask: bit,
            ..QueueWait::default()
        };
        if wait_ready(&cpu.bus.win32, tid, &wait, now) {
            have |= bit;
            if matches!(bit, QS_PAINT | QS_TIMER) {
                let fresh = QueueWait {
                    new_only: Since(true),
                    ..wait
                };
                if wait_ready(&cpu.bus.win32, tid, &fresh, now) {
                    changed |= bit;
                }
            }
        }
    }
    let state = user(cpu);
    mark_seen(state, tid, now, have & (QS_PAINT | QS_TIMER));
    let q = state.queue_mut(tid);
    have |= *q.retained_input;
    changed |= q.changed & mask;
    q.changed &= !mask;
    Some((have & mask) << 16 | changed)
}

/// Bring the thread `tid`'s QS_PAINT change bit up to date: it is set
/// when the thread goes from no window to paint to some, and cleared when
/// none is left, as Windows 98 SE sets and clears QS_PAINT's bits with
/// the queue's count of windows to paint. Invalidating a second window
/// while one waits doesn't make paint new again
/// (probe-input-state/details.c, "new dirty window"). Every change to the
/// update regions calls this before and after (`paint::redraw_tree`);
/// a window that comes to need painting otherwise, as one that shows
/// with its region, counts as new until this next runs, since
/// `paint_pending` didn't know of it.
pub(super) fn sync_paint(state: &mut State, tid: u32) {
    let pending = paint_window(state, tid, 0).is_some();
    let Some(q) = state.queues.iter_mut().find(|q| q.tid == tid) else {
        return;
    };
    if pending && !*q.paint_pending {
        *q.paint_changed = true;
    }
    if !pending {
        *q.paint_changed = false;
    }
    *q.paint_pending = pending;
}

/// Make the thread's pending paints (QS_PAINT in `classes`) and due
/// timers (QS_TIMER) old, so a wait for new messages doesn't count them. A
/// timer's is new again at its next period, but for a thread that
/// `takes_oldest_first` (`Timer::new_at`).
fn mark_seen(state: &mut State, tid: u32, now: u64, classes: u32) {
    if classes & QS_PAINT != 0 {
        state.queue_mut(tid);
        sync_paint(state, tid);
        *state.queue_mut(tid).paint_changed = false;
    }
    if classes & QS_TIMER != 0 {
        for t in state
            .timers
            .iter_mut()
            .filter(|t| t.tid == tid && t.due <= now)
        {
            *t.seen = true;
            *t.new_again = crate::idle::window_timer_again(t.due, now, t.elapse);
        }
    }
}

/// Windows 98 SE reports unread key or button changes together, leaving
/// the messages queued (fixtures/probe-input-state). NFL Football checks
/// this in a loop that never removes mouse moves. The call makes all
/// that is queued old for MsgWaitForMultipleObjects and WaitMessage,
/// posted messages and paints included, but not a due timer
/// (fixtures/probe-input-state/peekwait.c).
pub fn get_input_state(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::input::poll(cpu);
    let tid = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let state = user(cpu);
    mark_seen(state, tid, now, QS_PAINT);
    let q = state.queue_mut(tid);
    let changed = std::mem::take(&mut q.changed);
    Some((changed & (QS_KEY | QS_MOUSEBUTTON) != 0) as u32)
}

pub fn get_message_pos(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let (x, y) = user(cpu).queue_mut(tid).last_pos;
    Some(super::make_long(x, y))
}

/// GetMessageTime: the time of the thread's last message, as a Win16
/// task with Windows 3.1's GetTickCount finds it (`win16::task_time`).
pub fn get_message_time(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let time = user(cpu).queue_mut(tid).last_time;
    Some(crate::win16::task_time(cpu, time))
}

/// GetMessageExtraInfo: what keybd_event or mouse_event was given for the
/// thread's last message, 0 for one from the devices or a program.
pub fn get_message_extra_info(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    Some(*user(cpu).queue_mut(tid).last_extra)
}

/// InSendMessage: whether the thread handles a message another thread
/// sent, which a ShowWindowAsync isn't.
pub fn in_send_message(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let in_send = user(cpu)
        .queue(tid)
        .is_some_and(|q| matches!(q.in_send.last(), Some(Some(s)) if s.kind != SENT_SHOW));
    Some(in_send as u32)
}

/// Whether the window procedure that runs got its message from
/// DispatchMessageA, also where a subclass handed it on with
/// CallWindowProcA. False for a message sent with SendMessageA, by this
/// thread too, which InSendMessage doesn't tell.
pub fn dispatching(cpu: &Cpu) -> bool {
    let from = task::innermost(cpu, |kind, vars| match kind {
        TASK_SEND => true,
        TASK_DISPATCH => vars.first() == Some(&DISPATCH_NORMAL),
        _ => false,
    });
    from == Some(TASK_DISPATCH)
}

/// ReplyMessage(result): the sender gets `result` now, and the window
/// procedure's own result later goes nowhere. Between two Win16 tasks the
/// sender goes on first, as after a reply in GetMessage, PeekMessage or
/// SendMessage's wait (`sender_goes_on`): Windows 95 runs it until it
/// yields or waits before ReplyMessage returns.
pub fn reply_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let state = user(cpu);
    let q = state.queue_mut(tid);
    let Some(Some(sent)) = q.in_send.last_mut() else {
        return Some(FALSE);
    };
    if !sent.awaited() {
        return Some(FALSE);
    }
    let copied = (sent.kind == 0 && *sent.copy != 0).then(|| sent.clone());
    sent.kind = 1;
    let (from, id) = (sent.from, sent.id);
    if let Some(sent) = copied {
        give_back(cpu, &sent, args[0]);
    }
    let win32 = &mut cpu.bus.win32;
    if let Some(q) = sender_queue(win32, from) {
        q.replies.push((id, args[0]));
    }
    crate::win16::task::hand_turn(win32, tid, from);
    let switch = tid != from && crate::win16::task::both_tasks(win32, tid, from);
    thread::wake(cpu);
    if !switch {
        return Some(TRUE);
    }
    // ReplyMessage returns TRUE when this task's turn comes back.
    cpu.set_eax(TRUE);
    crate::win16::task::give_up_turn(cpu);
    None
}

/// CallWindowProcA(proc, hwnd, message, wParam, lParam).
pub fn call_window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !callable(args[0]) {
        return Some(0);
    }
    task::start(
        cpu,
        TASK_DISPATCH,
        vec![DISPATCH_CALL_PROC, args[0], args[1], args[2], args[3], args[4]],
        0,
    )
}

/// RegisterWindowMessageA(name): a message id from USER's atom table.
pub fn register_window_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[0])?;
    if name.is_empty() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(super::class::atom(user(cpu), &name) as u32)
}

/// MsgWaitForMultipleObjects(count, handles, all, timeout, mask).
pub fn msg_wait_for_multiple_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = u32::from(args[2] != 0);
    msg_wait(cpu, args[0], args[1], args[3], args[4], flags)
}

/// MsgWaitForMultipleObjectsEx(count, handles, timeout, mask, flags).
pub fn msg_wait_for_multiple_objects_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    msg_wait(cpu, args[0], args[1], args[2], args[3], args[4])
}

const MWMO_WAITALL: u32 = 0x0001;
const MWMO_ALERTABLE: u32 = 0x0002;
const MWMO_INPUTAVAILABLE: u32 = 0x0004;

fn msg_wait(
    cpu: &mut Cpu,
    count: u32,
    handles: u32,
    timeout: u32,
    mask: u32,
    flags: u32,
) -> Option<u32> {
    let alertable = flags & MWMO_ALERTABLE != 0;
    if alertable
        && thread::take_apc_reentry(cpu)
        && crate::win32::kernel32::run_apcs(cpu)
    {
        return None;
    }
    super::input::poll(cpu);
    input_idle(cpu);
    let tid = current_tid(cpu);
    let now = cpu.bus.clock.now_micros();
    let all = flags & MWMO_WAITALL != 0;
    let wait = QueueWait {
        mask,
        new_only: Since(flags & MWMO_INPUTAVAILABLE == 0),
        retained: Since(flags & MWMO_INPUTAVAILABLE != 0),
        ..QueueWait::default()
    };
    let input_ready = wait_ready(&cpu.bus.win32, tid, &wait, now);
    let check_waitall_objects =
        all && flags & MWMO_INPUTAVAILABLE != 0 && !alertable;
    // Windows 98 can return ready input even when a handle is invalid.
    // Non-alertable WAITALL with INPUTAVAILABLE takes signaled objects
    // before input.
    if input_ready && !check_waitall_objects {
        return Some(count);
    }
    let mut objects = Vec::new();
    for i in 0..count {
        let handle = cpu.bus.guest_read_32(handles + 4 * i);
        match crate::win32::object::waitable(cpu, handle) {
            Some(id) => objects.push(id),
            None => {
                if input_ready {
                    return Some(count);
                }
                set_error(cpu, super::ERROR_INVALID_HANDLE);
                return Some(0xFFFF_FFFF);
            }
        }
    }
    let mut w = Wait {
        objects,
        all,
        deadline: None,
        timeout_result: thread::WAIT_TIMEOUT,
        alertable: Since(crate::win32::kernel32::past_trap(cpu, alertable)),
        ..Wait::default()
    };
    if input_ready {
        if check_waitall_objects
            && let Some(result) = thread::wait_now(cpu, &w)
        {
            return Some(result);
        }
        return Some(count);
    }
    if alertable && crate::win32::kernel32::run_apcs(cpu) {
        return None;
    }
    if !all && let Some(result) = thread::wait_now(cpu, &w) {
        return Some(result);
    }
    if timeout == 0 {
        return Some(thread::WAIT_TIMEOUT);
    }
    if timeout != 0xFFFF_FFFF {
        w.deadline = Some(now + timeout as u64 * 1000);
    }
    w.queue = Some(wait);
    thread::block(cpu, w);
    None
}

/// The running thread looks for input and finds none, or waits for it:
/// its process is idle. Its input idle event is signaled, which ends
/// WaitForInputIdle in the process that started it. As in Wine, it stays
/// signaled after that, and getting a timer's message counts too. Unlike
/// Wine, so does a PeekMessageA that finds nothing, as on older Windows
/// (the answers Wine's tests take as theirs) and ReactOS: else a program
/// that only peeks would make WinExec wait out its time-out.
fn input_idle(cpu: &mut Cpu) {
    let now = cpu.bus.clock.now_micros();
    let Some(id) = crate::win32::running(cpu).and_then(|p| p.idle_event) else {
        return;
    };
    let win32 = &mut cpu.bus.win32;
    match win32.objects.get_mut(id).map(|o| &mut o.kind) {
        Some(Kind::Event { signaled, .. }) if !*signaled => *signaled = true,
        _ => return,
    }
    // A thread that waits for it goes on now, not at the next tick.
    thread::object_changed(win32, id, now);
}

const WAIT_FAILED: u32 = 0xFFFF_FFFF;
const INFINITE: u32 = 0xFFFF_FFFF;

/// The variables of WaitForInputIdle's task: the process's handle, a
/// handle of its idle event, the time-out and when the wait started, in
/// milliseconds.
const IDLE_PROCESS: usize = 0;
const IDLE_EVENT: usize = 1;
const IDLE_MS: usize = 2;
const IDLE_START: usize = 3;

/// WaitForInputIdle(process, ms): wait until the process is idle (see
/// `input_idle`) or ends, handling the messages other threads send
/// meanwhile, as Wine does. 0 then, or WAIT_TIMEOUT once `ms` passed.
/// WAIT_FAILED at once for a process that has no idle event, a console
/// one or one that ended, and for a handle that isn't a process's.
pub fn wait_for_input_idle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, ms] = args else { unreachable!() };
    let Some(Kind::Process { id, .. }) = object::kind_of(cpu, handle) else {
        set_error(cpu, super::ERROR_INVALID_HANDLE);
        return Some(WAIT_FAILED);
    };
    // A DOS program that hasn't ended: WAIT_TIMEOUT for a timeout of 0,
    // as on Windows 98 SE (fixtures/probe-dos-child-suspended, cases W
    // and X). What a longer timeout gives isn't known (#4218): the call
    // fails at once as for an ended program.
    if ms == 0 && crate::win32::dosvm::is_process(&mut cpu.bus.win32, id) {
        return Some(thread::WAIT_TIMEOUT);
    }
    let processes = &cpu.bus.win32.processes;
    let Some(idle) = processes
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.idle_event)
    else {
        return Some(WAIT_FAILED);
    };
    object::objects(cpu).hold(idle);
    let event = object::new_handle(cpu, idle);
    let start = now_ms(cpu);
    task::start(cpu, TASK_IDLE, vec![handle, event, ms, start], 8)
}

/// WaitForInputIdle's steps: MsgWaitForMultipleObjects for the process
/// and its idle event, and for messages sent to the thread, which it
/// handles before it waits on.
pub fn idle_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    loop {
        match t.step {
            0 => {
                let ms = t.var(IDLE_MS);
                let mut left = ms;
                if ms != INFINITE {
                    let elapsed = now_ms(cpu).wrapping_sub(t.var(IDLE_START));
                    if elapsed > ms {
                        return idle_done(cpu, t, thread::WAIT_TIMEOUT);
                    }
                    left = ms - elapsed;
                }
                write_words(cpu, t.scratch, &[t.var(IDLE_PROCESS), t.var(IDLE_EVENT)]);
                let args = [2, t.scratch, FALSE, left, QS_SENDMESSAGE];
                return Next::call(address_of(cpu, "MsgWaitForMultipleObjects"), &args, 1);
            }
            1 => match value {
                2 => {
                    if let Some(next) = handle_sent(cpu, 2) {
                        return next;
                    }
                    // Nothing was sent after all: that it changed no
                    // longer ends the wait at once.
                    let tid = current_tid(cpu);
                    if let Some(q) = user(cpu).queues.iter_mut().find(|q| q.tid == tid) {
                        q.changed &= !QS_SENDMESSAGE;
                    }
                    t.step = 0;
                }
                thread::WAIT_TIMEOUT | WAIT_FAILED => return idle_done(cpu, t, value),
                _ => return idle_done(cpu, t, 0),
            },
            2 => {
                // A task waits here only in KERNEL's WinExec of a
                // Win32 program (win16/kernel.rs, `exec_result`). A
                // reply to another task hands it the next turn
                // (`hand_turn`), which it takes as this task waits
                // again. If the wait ends at once instead, the program
                // being idle or ended by then, this task goes on first,
                // where a reply in GetMessage gives the sender the turn
                // (`sender_goes_on`). Running WaitForInputIdle again
                // from its start for that would open a second handle of
                // the idle event and start the time-out over.
                reply_sent(cpu, value);
                t.step = 0;
            }
            _ => return idle_done(cpu, t, 0),
        }
    }
}

/// UserYield16, which KERNEL's Yield and USER's WaitMessage call for a
/// Win16 task: the messages other threads sent to this one, and the
/// callbacks of SendMessageCallbackA due, are handled, so that their
/// senders get the reply. Windows 3.1's USER does it in UserYield
/// (Wine's UserYield16 peeks with PM_QS_SENDMESSAGE). Returns 0 when
/// none is left.
pub fn user_yield16(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::RECEIVE, Vec::new(), 0)
}

/// UserYield16's steps: `handle_sent` until none is left. A reply to
/// another task gives that task the turn at once, and UserYield16 runs
/// again from its start when the turn comes back: on Windows 95 the
/// sender runs on, to its end if it doesn't wait, before the Yield that
/// replied returns (#1913's measurements in 86Box).
pub fn receive_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 {
        let tid = current_tid(cpu);
        let from = match user(cpu).queue_mut(tid).in_send.last() {
            Some(Some(sent)) if sent.awaited() => sent.from,
            _ => tid,
        };
        finish_sent(cpu, value);
        let win32 = &mut cpu.bus.win32;
        let q = win32.user.queue_mut(tid);
        if q.waiting.last() == Some(&(0, 0)) {
            q.waiting.pop();
        }
        if from != tid && crate::win16::task::both_tasks(win32, tid, from) {
            t.retry(cpu);
            crate::win16::task::give_up_turn(cpu);
            return Next::Stop;
        }
    }
    t.step = 0;
    handle_sent(cpu, 1).unwrap_or(Next::Done(0))
}

/// Whether the running thread has messages sent to it, or callbacks of
/// SendMessageCallbackA, to handle.
pub fn has_sent(cpu: &mut Cpu) -> bool {
    let tid = current_tid(cpu);
    user(cpu)
        .queue(tid)
        .is_some_and(|q| !q.sent.is_empty() || !q.callbacks.is_empty())
}

/// WaitForInputIdle is done: it returns `result`, having closed its
/// handle of the idle event.
fn idle_done(cpu: &mut Cpu, t: &Task, result: u32) -> Next {
    object::close(cpu, t.var(IDLE_EVENT));
    Next::Done(result)
}

/// The smallest period a timer keeps, in milliseconds.
pub(super) const MIN_ELAPSE: u32 = 10;

/// When a timer of the thread `owner` with a period of `elapse`
/// milliseconds is due that is set at `now`, or, with `was`, whose message
/// due then is taken at `now`: at a tick of the PC's timer for a Win16
/// task with the shim `Win31Ticks`, as on Windows 3.1
/// (`idle::win31_timer_due`), `elapse` after `now` with fast window timers
/// (`win32::has_fast_window_timers`) and for the timer of a `clip` that
/// Windows plays on a thread (`animate::plays_on_a_thread`), and at one of
/// Windows 98's ticks, 55 ms apart, for others (`idle::window_timer_due`,
/// `idle::window_timer_again`).
pub(super) fn timer_due(
    cpu: &Cpu,
    owner: u32,
    clip: bool,
    was: Option<u64>,
    now: u64,
    elapse: u32,
) -> u64 {
    if crate::win16::thread_has_task_shim(&cpu.bus.win32, owner, Shim::Win31Ticks) {
        return crate::idle::win31_timer_due(now, elapse.max(MIN_ELAPSE));
    }
    if clip || crate::win32::has_fast_window_timers(&cpu.bus.win32, owner) {
        return now + u64::from(elapse.max(MIN_ELAPSE)) * 1000;
    }
    let uptime = crate::idle::uptime_ms(cpu);
    match was {
        Some(due) => {
            let due = crate::idle::window_timer_tick(uptime, due);
            crate::idle::window_timer_again(due, now, elapse)
        }
        None => crate::idle::window_timer_due(uptime, now, elapse),
    }
}

/// SetTimer(hwnd, id, elapse, proc): the timer's id.
pub fn set_timer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    timer(cpu, args, false)
}

pub fn set_system_timer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    timer(cpu, args, true)
}

fn timer(cpu: &mut Cpu, args: &[u32], system: bool) -> Option<u32> {
    let &[hwnd, id, elapse, proc] = args else {
        unreachable!()
    };
    let tid = current_tid(cpu);
    let pid = super::current_pid(cpu);
    let now = cpu.bus.clock.now_micros();
    let state = user(cpu);
    // The thread whose queue gets the timer's messages: the window's. A
    // window of another thread of the process takes a timer, as Age of
    // Empires II's setup sets one on its main window from the thread that
    // copies the files (#2832). Wine's set_win_timer refuses only a
    // window of another process.
    let owner = if hwnd != 0 {
        let Some(w) = state.window(hwnd) else {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(0);
        };
        // The caret's timer starts again when any process sets the time.
        let caret = system && proc == super::input::CARET_PROC;
        if w.pid != pid && !caret {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(0);
        }
        w.tid
    } else {
        tid
    };
    // At Windows 98's ticks the first message counts the time asked for:
    // with `MIN_ELAPSE`, a timer of 1 ms set 50 ms after a tick would miss
    // the next one.
    let elapse = elapse.clamp(1, 0x7FFF_FFFF);
    let clip = animate::plays_on_a_thread(cpu, hwnd, id);
    let due = timer_due(cpu, owner, clip, None, now, elapse);
    let elapse = elapse.max(MIN_ELAPSE);
    let state = user(cpu);
    let mine = |t: &Timer| t.hwnd == 0 && t.id == id && t.tid == tid && t.system == system;
    let id = if hwnd == 0 && (id == 0 || !state.timers.iter().any(mine)) {
        // A timer without a window gets an id of its own, unless `id` is
        // one of the thread's, which it replaces.
        let mut new = 1;
        while state.timers.iter().any(|t| t.hwnd == 0 && t.id == new) {
            new += 1;
        }
        new
    } else {
        id
    };
    let timer = Timer {
        hwnd,
        id,
        tid: owner,
        elapse,
        due,
        proc,
        system,
        seen: Since(false),
        new_again: Since(0),
    };
    match state
        .timers
        .iter_mut()
        .find(|t| t.hwnd == hwnd && t.id == id && t.system == system && (hwnd != 0 || t.tid == tid))
    {
        Some(t) => *t = timer,
        None => add_timer(cpu, timer),
    }
    if owner != tid {
        wake_for_timer(cpu, owner, hwnd, system, due);
        // A wait whose deadline stays may end with the timer all the same
        // (`thread::wait_due`).
        if !crate::win32::has_fast_window_timers(&cpu.bus.win32, owner) {
            thread::schedule_waits(&mut cpu.bus);
        }
    }
    // A wait for messages wakes in time for it.
    thread::wake(cpu);
    // With a window, a timer whose id is 0 still returns nonzero.
    Some(if hwnd == 0 || id != 0 { id } else { 1 })
}

/// A timer that another thread set for a window of `owner` is due at
/// `due`. `owner` blocked in GetMessageA, a waiting PeekMessageA or
/// WaitMessage took its deadline from its own timers then
/// (`next_timer`), so such a wait that takes this timer's message gets
/// the earlier deadline, and the system wakes it then. Those waits look
/// at the queue again when their deadline passes, so one whose timer was
/// set again or killed meanwhile only looks early. A wait of
/// MsgWaitForMultipleObjects keeps its deadline: that is its time-out,
/// which returns WAIT_TIMEOUT when the queue has nothing, so an earlier
/// one would end even an INFINITE wait if the timer went or moved. The
/// system wakes it as the timer is due (`thread::wait_due`), and with fast
/// window timers at the next interrupt after that.
fn wake_for_timer(cpu: &mut Cpu, owner: u32, hwnd: u32, system: bool, due: u64) {
    let probe = Timer {
        hwnd,
        id: 0,
        tid: owner,
        elapse: 0,
        due,
        proc: 0,
        system,
        seen: Since(false),
        new_again: Since(0),
    };
    let win32 = &mut cpu.bus.win32;
    let Some(queue) = win32
        .processes
        .iter()
        .flat_map(|p| &p.threads)
        .find(|t| t.id == owner)
        .and_then(|t| t.wait.as_ref())
        .filter(|w| w.timeout_result != thread::WAIT_TIMEOUT)
        .and_then(|w| w.queue.clone())
    else {
        return;
    };
    if queue.mask & QS_TIMER == 0 || !timer_wanted(&win32.user, &probe, &queue.filter) {
        return;
    }
    let Some(wait) = win32
        .processes
        .iter_mut()
        .flat_map(|p| &mut p.threads)
        .find(|t| t.id == owner)
        .and_then(|t| t.wait.as_mut())
    else {
        return;
    };
    wait.deadline = Some(wait.deadline.map_or(due, |d| d.min(due)));
    thread::schedule_waits(&mut cpu.bus);
}

/// KillTimer(hwnd, id).
pub fn kill_timer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kill(cpu, args[0], args[1], false)
}

pub fn kill_system_timer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kill(cpu, args[0], args[1], true)
}

fn kill(cpu: &mut Cpu, hwnd: u32, id: u32, system: bool) -> Option<u32> {
    let tid = current_tid(cpu);
    let state = user(cpu);
    let killed = free_timers(&mut state.timers, |t| {
        t.hwnd == hwnd && t.id == id && t.system == system && (hwnd != 0 || t.tid == tid)
    });
    if !killed {
        return Some(FALSE);
    }
    // Its WM_TIMER messages already posted stay; none are, here.
    Some(TRUE)
}

/// The timers of a window that goes stop.
pub fn kill_window_timers(cpu: &mut Cpu, hwnd: u32) {
    let state = user(cpu);
    free_timers(&mut state.timers, |t| t.hwnd == hwnd);
    let mut dde = Vec::new();
    let mut dropped = Vec::new();
    for q in state.queues.iter_mut() {
        dde.extend(q.posted.iter().filter(|m| m.hwnd == hwnd).map(|m| *m.dde));
        q.posted.retain(|m| m.hwnd != hwnd);
        // Such a key stays queued for the thread, which gives it to its
        // focus or its active window as it reads it, or throws it away
        // then and moves the key state as a key read does, where it has
        // neither (`key_target`): on Windows 98 SE GetKeyState right after
        // DestroyWindow is as before (probe-input-state/routes3.c, "down,
        // last window gone" and "down and up, last window gone").
        q.input.retain_mut(|m| {
            if m.hwnd != hwnd {
                return true;
            }
            let class = qs_of(m.message);
            if class == QS_KEY {
                m.hwnd = DEFERRED_KEY_HWND;
                return true;
            }
            *q.retained_input |= class;
            dropped.push(m.clone());
            false
        });
    }
    for m in &dropped {
        release_dropped(state, m);
    }
    super::ddelparam::dropped(cpu, &dde);
}

crate::state_fields!(Msg {
    hwnd,
    message,
    wparam,
    lparam,
    time,
    x,
    y,
    dde
});
crate::state_fields!(Sent {
    id,
    from,
    hwnd,
    message,
    wparam,
    lparam,
    kind,
    callback,
    data,
    copy
});
crate::state_fields!(Callback {
    proc,
    hwnd,
    message,
    data,
    result
});
pub const INPUT_STATUS_SAVED: u16 = 189;

crate::state_fields!(Queue {
    retained_input,
    paint_changed,
    paint_pending,
    tid,
    posted,
    input,
    sent,
    callbacks,
    quit,
    replies,
    reply_data,
    waiting,
    in_send,
    changed,
    last_time,
    last_pos,
    activation,
    last_extra,
    extras
});
pub const TIMER_STATUS_SAVED: u16 = 189;
/// The W32 section's version that added when a seen timer is new again.
pub const TIMER_NEW_AGAIN_SAVED: u16 = 249;

crate::state_fields!(Timer {
    hwnd,
    id,
    tid,
    elapse,
    due,
    proc,
    system,
    seen,
    new_again
});
crate::state_fields!(Filter { hwnd, min, max });
pub const WAIT_STATUS_SAVED: u16 = 189;

crate::state_fields!(QueueWait {
    mask,
    filter,
    reply,
    new_only,
    retained,
    wake_result
});

#[cfg(test)]
pub(crate) mod tests {
    use super::super::input;
    use super::*;
    use crate::win32::shims::Shims;

    /// A timer killed and set over and over beside another leaves no free
    /// places for a program with fast window timers, whose new timers go
    /// after the others, and at most one for another program.
    #[test]
    fn a_timer_killed_and_set_over_and_over_leaves_no_free_places() {
        for shims in [Shims::NONE, Shims::of(&[Shim::FastWindowTimers])] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.win32.window_timers = crate::config::WindowTimers::Win98;
            cpu.bus.win32.processes.push(crate::win32::Process {
                shims: Since(shims),
                threads: vec![crate::win32::thread::Thread {
                    id: 42,
                    ..Default::default()
                }],
                ..Default::default()
            });
            let timer = |id| Timer {
                hwnd: 1,
                id,
                tid: 42,
                elapse: 40,
                ..Timer::default()
            };
            add_timer(&mut cpu, timer(1));
            add_timer(&mut cpu, timer(2));
            for i in 0..100 {
                let id = 1 + i % 2;
                assert!(free_timers(&mut user(&mut cpu).timers, |t| t.id == id));
                add_timer(&mut cpu, timer(id));
                assert_eq!(user(&mut cpu).timers.len(), 2, "{shims:?}");
            }
        }
    }

    /// A timer's message that the thread has seen ends no wait for new
    /// ones with fast window timers, whatever time a state holds for it,
    /// and with `window_timers=win98` it does at the timer's next period.
    /// One from a state older than that time is new at once there.
    #[test]
    fn a_seen_timer_is_new_again_only_at_windows_98s_ticks() {
        use crate::config::WindowTimers;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let wait = QueueWait {
            mask: QS_TIMER,
            new_only: Since(true),
            ..QueueWait::default()
        };
        for new_again in [0, 165_000] {
            user(&mut cpu).timers = vec![Timer {
                hwnd: 1,
                id: 1,
                tid: 42,
                elapse: 40,
                due: 110_000,
                seen: Since(true),
                new_again: Since(new_again),
                ..Timer::default()
            }];
            for (timers, at) in [
                (WindowTimers::Fast, None),
                (WindowTimers::Win98, Some(new_again)),
            ] {
                cpu.bus.win32.window_timers = timers;
                assert_eq!(wait_timer(&cpu.bus.win32, 42, &wait), at, "{timers:?}");
                assert_eq!(next_unseen_timer(&cpu.bus.win32, 42), at, "{timers:?}");
            }
        }
    }

    /// A desktop with one window, which has the capture: the thread that
    /// gets its mouse messages.
    fn captured(cpu: &mut Cpu) -> u32 {
        let hwnd = user(cpu).new_window(super::super::window::Window::default());
        let hwnd = hwnd.expect("a window");
        user(cpu).desktop = true;
        user(cpu).input.capture = hwnd;
        user(cpu).window(hwnd).map(|w| w.tid).unwrap_or(0)
    }

    /// The next message for `tid`, taken: its message and lParam.
    fn take(cpu: &mut Cpu, tid: u32) -> Option<(u32, u32)> {
        take_message(cpu, tid, Filter::default(), true, None).map(|(m, _)| (m.message, m.lparam))
    }

    /// A hook's DLL that waits to go isn't a hook: none would run, and a
    /// mouse message gets no scratch space for one. The message is off
    /// the queue by then, and a page missing there would lose it.
    #[test]
    fn a_hooks_dll_that_waits_to_go_is_no_hook() {
        use super::super::hook::{self, HookModule};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let module = HookModule {
            pid: super::super::current_pid(&cpu),
            path: "C:\\HOOK.DLL".into(),
            base: 0x1000_0000,
        };
        user(&mut cpu).hook_modules.push(module);
        let has = |kind: &i32| hook::has(&cpu, *kind as u32);
        let kinds: Vec<i32> = (-1..=12).filter(has).collect();
        assert_eq!(kinds, [0; 0]);
        let mut t = Task::default();
        let m = Msg {
            message: WM_MOUSEMOVE,
            ..Msg::default()
        };
        assert_eq!(input_hook(&mut cpu, &mut t, &m), None);
        assert_eq!(t.scratch, 0);
    }

    /// A WS_EX_TRANSPARENT child gets WM_PAINT after the siblings beneath
    /// it that need painting, and before none above it; a child without
    /// the style goes first, from the top of the z-order. InstallShield
    /// 6's welcome page draws its paragraph, transparent, over a white
    /// static beneath it (#1265).
    #[test]
    fn a_transparent_window_paints_after_the_siblings_beneath_it() {
        use super::super::paint::PAINT_INTERNAL;
        use super::super::window::{WS_CHILD, WS_EX_TRANSPARENT, WS_VISIBLE, Window};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let visible = Window {
            style: WS_VISIBLE,
            ..Window::default()
        };
        let parent = user(&mut cpu).new_window(visible).unwrap();
        let child = |ex_style| Window {
            style: WS_CHILD | WS_VISIBLE,
            ex_style,
            parent,
            paint: PAINT_INTERNAL,
            ..Window::default()
        };
        let top = user(&mut cpu).new_window(child(0)).unwrap();
        let text = user(&mut cpu).new_window(child(WS_EX_TRANSPARENT)).unwrap();
        let white = user(&mut cpu).new_window(child(0)).unwrap();
        let hidden = Window {
            style: WS_CHILD,
            ..child(0)
        };
        let hidden = user(&mut cpu).new_window(hidden).unwrap();
        if let Some(w) = user(&mut cpu).window_mut(parent) {
            w.children = vec![top, text, hidden, white];
        }
        let mut order = Vec::new();
        while let Some(h) = paint_window(user(&mut cpu), 0, parent) {
            order.push(h);
            if let Some(w) = user(&mut cpu).window_mut(h) {
                w.paint = 0;
            }
        }
        assert_eq!(order, [top, white, text]);
    }

    /// A WS_EX_TRANSPARENT child doesn't wait for a sibling beneath it of
    /// another thread, and it stays the pick when the message filter
    /// names it, since the siblings it would wait for are then outside
    /// the filter.
    #[test]
    fn a_transparent_window_waits_only_for_siblings_the_call_can_take() {
        use super::super::paint::PAINT_INTERNAL;
        use super::super::window::{WS_CHILD, WS_EX_TRANSPARENT, WS_VISIBLE, Window};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let visible = Window {
            style: WS_VISIBLE,
            ..Window::default()
        };
        let parent = user(&mut cpu).new_window(visible).unwrap();
        let child = |ex_style, tid| Window {
            style: WS_CHILD | WS_VISIBLE,
            ex_style,
            tid,
            parent,
            paint: PAINT_INTERNAL,
            ..Window::default()
        };
        let text = user(&mut cpu)
            .new_window(child(WS_EX_TRANSPARENT, 0))
            .unwrap();
        let other = user(&mut cpu).new_window(child(0, 1)).unwrap();
        let white = user(&mut cpu).new_window(child(0, 0)).unwrap();
        if let Some(w) = user(&mut cpu).window_mut(parent) {
            w.children = vec![text, other, white];
        }
        assert_eq!(paint_window(user(&mut cpu), 0, parent), Some(white));
        assert_eq!(paint_window(user(&mut cpu), 0, text), Some(text));
        if let Some(w) = user(&mut cpu).window_mut(white) {
            w.paint = 0;
        }
        assert_eq!(paint_window(user(&mut cpu), 0, parent), Some(text));
    }

    /// A WS_EX_TRANSPARENT window waits for the children of the siblings
    /// beneath it too, which draw under it as their parent does: the
    /// controls of Diablo's Select Hero dialog lie under STORM.DLL's
    /// transparent popup. The parent paints before its children, and a
    /// transparent child waits for the one beneath it.
    #[test]
    fn a_transparent_window_paints_after_the_children_beneath_it() {
        use super::super::paint::PAINT_INTERNAL;
        use super::super::window::{WS_CHILD, WS_EX_TRANSPARENT, WS_VISIBLE, Window};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let visible = Window {
            style: WS_VISIBLE,
            ..Window::default()
        };
        let parent = user(&mut cpu).new_window(visible).unwrap();
        let child = |ex_style, parent, paint| Window {
            style: WS_CHILD | WS_VISIBLE,
            ex_style,
            parent,
            paint,
            ..Window::default()
        };
        let glass = user(&mut cpu)
            .new_window(child(WS_EX_TRANSPARENT, parent, PAINT_INTERNAL))
            .unwrap();
        let dialog = user(&mut cpu)
            .new_window(child(0, parent, PAINT_INTERNAL))
            .unwrap();
        let label = user(&mut cpu)
            .new_window(child(WS_EX_TRANSPARENT, dialog, PAINT_INTERNAL))
            .unwrap();
        let control = user(&mut cpu)
            .new_window(child(0, dialog, PAINT_INTERNAL))
            .unwrap();
        if let Some(w) = user(&mut cpu).window_mut(dialog) {
            w.children = vec![label, control];
        }
        if let Some(w) = user(&mut cpu).window_mut(parent) {
            w.children = vec![glass, dialog];
        }
        let mut order = Vec::new();
        while let Some(h) = paint_window(user(&mut cpu), 0, parent) {
            order.push(h);
            if let Some(w) = user(&mut cpu).window_mut(h) {
                w.paint = 0;
            }
        }
        assert_eq!(order, [dialog, control, label, glass]);
    }

    /// A program that puts the cursor back in the middle after each move
    /// (Xenocracy's dialogs in flight) gets the move the mouse made while
    /// it drew its frame, not the one its SetCursorPos queued.
    #[test]
    fn a_move_between_frames_outlives_set_cursor_pos() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = captured(&mut cpu);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 100)));
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        // The frame: the mouse moves before the program asks again.
        cpu.bus.mouse.move_by(50.0, 0.0);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 150)));
        assert_eq!(take(&mut cpu, tid), None);
    }

    /// A window that took the capture when the button went down gets its
    /// release though a modal dialog disabled the frame it is in
    /// meanwhile, as on Windows: Tribal Rage's view lets the capture go
    /// there, and otherwise kept it and every click after it (#1410).
    #[test]
    fn the_capture_window_gets_the_mouse_in_a_disabled_frame() {
        use super::super::window::{WS_CHILD, WS_DISABLED, Window};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let frame = user(&mut cpu).new_window(Window::default()).unwrap();
        let view = Window {
            style: WS_CHILD,
            parent: frame,
            ..Window::default()
        };
        let view = user(&mut cpu).new_window(view).unwrap();
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.capture = view;
        let tid = user(&mut cpu).window(view).map(|w| w.tid).unwrap_or(0);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        cpu.bus.mouse.button_down(0);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 100)));
        assert_eq!(take(&mut cpu, tid), Some((WM_LBUTTONDOWN, 100 << 16 | 100)));
        // The dialog disables the frame; the button comes up.
        if let Some(w) = user(&mut cpu).window_mut(frame) {
            w.style |= WS_DISABLED;
        }
        cpu.bus.mouse.button_up(0);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        let got: Vec<u32> = std::iter::from_fn(|| take(&mut cpu, tid))
            .map(|m| m.0)
            .collect();
        assert!(got.contains(&WM_LBUTTONUP), "{got:X?}");
    }

    /// Windows 98 SE works out a click's buttons from the thread's key
    /// state as the thread reads it: with right down, left down and right
    /// up queued, a PM_NOREMOVE peek gives none, and reading the left
    /// down first gives MK_LBUTTON, then both, then MK_LBUTTON
    /// (probe-input-state/routes3.c, "wp opaque, left first"). The left
    /// down had the buttons held as it was queued, both.
    #[test]
    fn a_click_gets_the_buttons_of_the_key_state_as_it_is_read() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = captured(&mut cpu);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 100)));
        cpu.bus.mouse.button_down(1);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        cpu.bus.mouse.button_down(0);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        cpu.bus.mouse.button_up(1);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        let mut peek = |message: u32, flags: u32| {
            let args = [0x10000, 0, message, message, flags];
            (peek_message(&mut cpu, &args) == Some(TRUE)).then(|| {
                let words: Vec<u32> =
                    (0..3).map(|k| cpu.bus.guest_read_32(0x10000 + 4 * k)).collect();
                (words[1], words[2])
            })
        };
        let (left, right) = (0x0001, 0x0002);
        assert_eq!(peek(WM_LBUTTONDOWN, 0), Some((WM_LBUTTONDOWN, 0)));
        assert_eq!(peek(WM_LBUTTONDOWN, 1), Some((WM_LBUTTONDOWN, left)));
        assert_eq!(peek(WM_RBUTTONDOWN, 1), Some((WM_RBUTTONDOWN, left | right)));
        assert_eq!(peek(WM_RBUTTONUP, 1), Some((WM_RBUTTONUP, left)));
    }

    /// A click the mouse made before the program put the cursor back is
    /// where the mouse was, not where the cursor went.
    #[test]
    fn a_click_before_set_cursor_pos_stays_where_it_was() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = captured(&mut cpu);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 100)));
        cpu.bus.mouse.move_by(50.0, 0.0);
        cpu.bus.mouse.button_down(0);
        input::set_cursor_pos(&mut cpu, &[100, 100]);
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 150)));
        assert_eq!(take(&mut cpu, tid), Some((WM_LBUTTONDOWN, 100 << 16 | 150)));
        assert_eq!(take(&mut cpu, tid), Some((WM_MOUSEMOVE, 100 << 16 | 100)));
        assert_eq!(take(&mut cpu, tid), None);
    }

    /// A thread that handles a message another thread sent, and sends
    /// one back to that thread from its window procedure, waits for the
    /// reply without taking the message it handles again: Windows took
    /// it off the queue when the thread got it. Sierra's ISDEL.EXE does
    /// this when INSTALL.EXE broadcasts that it ends; taken again, the
    /// message called the window procedure until the stack ran out.
    #[test]
    fn a_message_being_handled_is_not_taken_again() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let me = current_tid(&cpu);
        let sent = |id| Sent {
            id,
            from: 7,
            hwnd: 0x418,
            message: 0x1D96,
            ..Sent::default()
        };
        user(&mut cpu).queue_mut(me).sent.push_back(sent(1));
        let send_wait = QueueWait {
            mask: QS_SENDMESSAGE,
            reply: 2,
            ..QueueWait::default()
        };
        user(&mut cpu).queue_mut(me).changed |= QS_SENDMESSAGE;
        assert!(wait_ready(&cpu.bus.win32, me, &send_wait, 0));
        assert!(handle_sent(&mut cpu, 1).is_some());
        // Its window procedure sends to thread 7 and waits for the reply:
        // nothing else was sent to it, and nothing counts as new.
        assert!(!wait_ready(&cpu.bus.win32, me, &send_wait, 0));
        assert_eq!(user(&mut cpu).queue_mut(me).changed & QS_SENDMESSAGE, 0);
        assert!(handle_sent(&mut cpu, 1).is_none());
        // A message sent meanwhile is handled within the wait.
        user(&mut cpu).queue_mut(me).sent.push_back(sent(3));
        assert!(wait_ready(&cpu.bus.win32, me, &send_wait, 0));
        assert!(handle_sent(&mut cpu, 1).is_some());
        finish_sent(&mut cpu, 0);
        finish_sent(&mut cpu, 5);
        let q = user(&mut cpu).queue_mut(me);
        assert!(q.sent.is_empty() && q.in_send.is_empty());
        let replies = &user(&mut cpu).queue_mut(7).replies;
        assert_eq!(replies, &vec![(3, 0), (1, 5)]);
    }

    /// A send that timed out takes its message back from a thread that
    /// hasn't taken it, so the window never gets it, and leaves the other
    /// senders' messages queued. One the thread is handling runs on, and
    /// its reply goes nowhere.
    #[test]
    fn a_timed_out_send_is_taken_back_unless_it_is_being_handled() {
        let sent = |id| Sent {
            id,
            from: 7,
            hwnd: 0x418,
            message: 0x400,
            ..Sent::default()
        };
        let mut queues = vec![Queue {
            tid: 9,
            sent: VecDeque::from([sent(1), sent(2)]),
            in_send: vec![Some(sent(3))],
            changed: QS_SENDMESSAGE,
            ..Queue::default()
        }];
        take_back_send(&mut queues, 2);
        let ids: Vec<u32> = queues[0].sent.iter().map(|s| s.id).collect();
        assert_eq!(ids, [1]);
        // One is still there to take: still new.
        assert_eq!(queues[0].changed, QS_SENDMESSAGE);
        take_back_send(&mut queues, 1);
        assert!(queues[0].sent.is_empty());
        assert_eq!(queues[0].changed, 0);
        take_back_send(&mut queues, 3);
        let handled = queues[0].in_send[0].as_ref().unwrap();
        assert_eq!((handled.id, handled.kind), (3, 1));
        assert!(!handled.awaited());
    }

    /// The reply of another thread is what SendMessageA returns, and
    /// SendMessageTimeoutA returns TRUE for it, whatever the window
    /// procedure returned, as on Windows 98 SE
    /// (fixtures/probe-send-message-timeout): a reply of 0 isn't a
    /// timeout.
    #[test]
    fn send_message_timeout_returns_true_for_another_threads_reply() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let me = current_tid(&cpu);
        let cases = [
            (SEND_WAIT, 0, 0),
            (SEND_WAIT, 42, 42),
            (SEND_WAIT_TIMEOUT, 0, TRUE),
            (SEND_WAIT_TIMEOUT, 42, TRUE),
        ];
        for (kind, result, returned) in cases {
            let id = 5;
            let q = user(&mut cpu).queue_mut(me);
            q.waiting.push((id, 0));
            q.replies.push((id, result));
            let mut t = Task {
                kind: TASK_SEND,
                vars: vec![0x418, 0x400, 0, 0, 0, kind, id, 0],
                ..Task::default()
            };
            let next = send_step(&mut cpu, &mut t, 0);
            assert!(matches!(next, Next::Done(r) if r == returned));
            let q = user(&mut cpu).queue_mut(me);
            assert!(q.waiting.is_empty() && q.replies.is_empty());
        }
    }

    /// A process with the threads `tids`, the first of which is the
    /// running one.
    pub(crate) fn process_with_threads(cpu: &mut Cpu, tids: &[u32]) {
        let win32 = &mut cpu.bus.win32;
        let mut process = crate::win32::Process {
            id: 0x50,
            ..Default::default()
        };
        process.threads = tids
            .iter()
            .map(|&id| thread::Thread {
                id,
                ..Default::default()
            })
            .collect();
        process.current = Some(0);
        win32.processes = vec![process];
        win32.running = 0;
    }

    /// A Win16 process whose tasks run the threads `tids`, the first of
    /// which is the running one, for tests of how tasks take turns.
    pub(crate) fn win16_process(cpu: &mut Cpu, tids: &[u32]) {
        process_with_threads(cpu, tids);
        let win32 = &mut cpu.bus.win32;
        win32.win16.pid = 0x50;
        win32.win16.tasks = tids
            .iter()
            .map(|&tid| crate::win16::Task16 {
                tid,
                ..Default::default()
            })
            .collect();
    }

    /// Whether the task of thread `tid` may run, as the Win16 lock goes.
    fn may_run(cpu: &Cpu, tid: u32) -> bool {
        let win32 = &cpu.bus.win32;
        let t = win32.processes[0].threads.iter().position(|h| h.id == tid);
        crate::win16::task::may_run(win32, 0, t.expect("a thread"))
    }

    /// The thread `tid` waits (true) or is ready.
    fn set_waiting(cpu: &mut Cpu, tid: u32, waiting: bool) {
        let threads = &mut cpu.bus.win32.processes[0].threads;
        let h = threads.iter_mut().find(|h| h.id == tid).expect("a thread");
        h.wait = waiting.then(Wait::default);
    }

    /// A task that sends a message to another task's window hands it the
    /// next turn, and the reply hands the turn back, as Windows 3.1's
    /// SendMessage switches to the task it sends to and back: a third
    /// task that is ready doesn't run in between. The Video for Windows
    /// setup of the Metal Marines CD hid its window, which activated the
    /// CD's launcher; the setup task's next program ran while the
    /// launcher was to handle WM_WINDOWPOSCHANGING, activated its dialog,
    /// and the rest of the launcher's activation then brought the
    /// launcher back over the dialog.
    #[test]
    fn a_task_sending_to_another_task_hands_it_the_turn() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // Task 1 (the setup) sends; task 2 (the launcher) handles the
        // message; task 3 (the setup's new program) is ready too.
        win16_process(&mut cpu, &[1, 2, 3]);
        crate::win16::task::entered(&mut cpu.bus.win32, 1);
        let sent = Sent {
            from: 1,
            hwnd: 0x404,
            message: 0x46,
            ..Sent::default()
        };
        let id = queue_send(&mut cpu, 2, sent, None);
        // Task 1 waits for the reply: task 2 runs, task 3 doesn't.
        set_waiting(&mut cpu, 1, true);
        assert!(may_run(&cpu, 2));
        assert!(!may_run(&cpu, 3));
        // Task 2 runs, handles the message and replies.
        crate::win16::task::entered(&mut cpu.bus.win32, 2);
        cpu.bus.win32.processes[0].current = Some(1);
        assert!(handle_sent(&mut cpu, 2).is_some());
        finish_sent(&mut cpu, 0);
        assert_eq!(user(&mut cpu).queue_mut(1).replies, vec![(id, 0)]);
        set_waiting(&mut cpu, 1, false);
        // Task 2 goes on until it waits; then task 1 goes on, not 3.
        assert!(!may_run(&cpu, 1));
        set_waiting(&mut cpu, 2, true);
        assert!(may_run(&cpu, 1));
        assert!(!may_run(&cpu, 3));
        // Once task 1 had its turn and waits, the others take turns.
        crate::win16::task::entered(&mut cpu.bus.win32, 1);
        set_waiting(&mut cpu, 1, true);
        assert!(may_run(&cpu, 3));
    }

    /// A message the thread took off its queue is still the one
    /// InSendMessage and ReplyMessage see, and its sender still gets a
    /// reply when the thread ends while it handles it.
    #[test]
    fn a_message_being_handled_is_still_replied_to() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let me = current_tid(&cpu);
        let sent = |id| Sent {
            id,
            from: 7,
            hwnd: 0x418,
            ..Sent::default()
        };
        user(&mut cpu).queue_mut(me).sent.push_back(sent(1));
        assert!(handle_sent(&mut cpu, 1).is_some());
        assert_eq!(in_send_message(&mut cpu, &[]), Some(TRUE));
        assert_eq!(reply_message(&mut cpu, &[9]), Some(TRUE));
        // A second ReplyMessage, and the window procedure's own result,
        // go nowhere.
        assert_eq!(reply_message(&mut cpu, &[10]), Some(FALSE));
        finish_sent(&mut cpu, 11);
        assert_eq!(in_send_message(&mut cpu, &[]), Some(FALSE));
        // The thread ends while it handles the next one.
        user(&mut cpu).queue_mut(me).sent.push_back(sent(2));
        assert!(handle_sent(&mut cpu, 1).is_some());
        thread_ended(&mut cpu.bus.win32, me);
        assert!(!has_queue(&cpu, me));
        let replies = &user(&mut cpu).queue_mut(7).replies;
        assert_eq!(replies, &vec![(1, 9), (2, 0)]);
    }

    /// A thread's queue goes when the thread ends, while its process goes
    /// on. By the process's end a new thread may have its place in the
    /// process's list, and nothing would remove the queue.
    #[test]
    fn the_queue_of_a_thread_that_ends_goes() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        for tid in [1, 7] {
            user(&mut cpu).queue_mut(tid);
        }
        thread::end(&mut cpu, 0, 1, 0);
        assert!(!has_queue(&cpu, 7));
        assert!(has_queue(&cpu, 1));
    }

    /// The ways a reply or a callback's result gets to the sender.
    #[derive(Clone, Copy, Debug)]
    enum Route {
        /// The window procedure returns, for SendMessage.
        Returns,
        /// The same, for the 16-bit SendMessage.
        Returns16,
        /// The same, for SendMessageCallbackA.
        Callback,
        /// The window procedure calls ReplyMessage.
        ReplyMessage,
        /// The receiver ends while it handles the message.
        EndsHandling,
        /// The receiver ends before it takes the message.
        EndsBefore,
    }

    const ROUTES: [Route; 6] = [
        Route::Returns,
        Route::Returns16,
        Route::Callback,
        Route::ReplyMessage,
        Route::EndsHandling,
        Route::EndsBefore,
    ];

    /// Thread 7, which has no queue, sent the running thread 1 a message.
    /// `before` runs, and then the reply goes by `route`.
    fn reply_by(route: Route, before: impl Fn(&mut Cpu)) -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let kind = match route {
            Route::Returns16 => SENT_WIN16,
            Route::Callback => 2,
            _ => 0,
        };
        let sent = Sent {
            id: 3,
            from: 7,
            hwnd: 0x418,
            kind,
            callback: (0x1000, 0x2000),
            ..Sent::default()
        };
        // A message being handled is where `handle_sent` leaves it. That
        // isn't called here, since the 16-bit SendMessage it would call
        // isn't there.
        let q = user(&mut cpu).queue_mut(1);
        if let Route::EndsBefore = route {
            q.sent.push_back(sent);
        } else {
            q.in_send.push(Some(sent));
        }
        before(&mut cpu);
        assert!(!has_queue(&cpu, 7), "{route:?}");
        match route {
            Route::Returns | Route::Returns16 | Route::Callback => {
                finish_sent(&mut cpu, 5);
            }
            Route::ReplyMessage => {
                assert_eq!(reply_message(&mut cpu, &[5]), Some(TRUE));
            }
            Route::EndsHandling | Route::EndsBefore => {
                thread_ended(&mut cpu.bus.win32, 1);
            }
        }
        cpu
    }

    fn has_queue(cpu: &Cpu, tid: u32) -> bool {
        cpu.bus.win32.user.queues.iter().any(|q| q.tid == tid)
    }

    /// A reply, or a callback's result, to a thread that ended goes
    /// nowhere, and makes no queue for it: its process may go on without
    /// it, or may have ended too.
    #[test]
    fn a_reply_to_a_thread_that_ended_makes_no_queue() {
        for route in ROUTES {
            let cpu = reply_by(route, |cpu| thread::end(cpu, 0, 1, 0));
            assert!(!has_queue(&cpu, 7), "{route:?}, the thread ended");
            let cpu = reply_by(route, |cpu| {
                cpu.bus.win32.processes[0].threads.truncate(1);
            });
            assert!(!has_queue(&cpu, 7), "{route:?}, the thread is gone");
        }
    }

    /// Control: a thread that hasn't ended gets the reply, or the
    /// callback's result, though it has no queue yet. SendMessageCallbackA
    /// makes none for its sender. The thread may be ready, wait (as one
    /// that waits for the reply does), be suspended, or be in a process
    /// other than the receiver's.
    #[test]
    fn a_reply_to_a_living_thread_without_a_queue_arrives() {
        let senders: [(&str, fn(&mut Cpu)); 4] = [
            ("ready", |_| {}),
            ("waiting", |cpu| set_waiting(cpu, 7, true)),
            ("suspended", |cpu| {
                cpu.bus.win32.processes[0].threads[1].suspended = 1;
            }),
            ("in another process", |cpu| {
                let processes = &mut cpu.bus.win32.processes;
                let threads = processes[0].threads.split_off(1);
                processes.push(crate::win32::Process {
                    id: 0x51,
                    threads,
                    ..Default::default()
                });
            }),
        ];
        for route in ROUTES {
            for (sender, before) in senders {
                let mut cpu = reply_by(route, before);
                assert!(has_queue(&cpu, 7), "{route:?}, {sender}");
                let q = user(&mut cpu).queue_mut(7);
                if let Route::Callback = route {
                    let got: Vec<_> = q
                        .callbacks
                        .iter()
                        .map(|c| (c.proc, c.data, c.result))
                        .collect();
                    assert_eq!(got, [(0x1000, 0x2000, 5)], "{sender}");
                    assert!(q.replies.is_empty(), "{sender}");
                    assert_eq!(q.changed & QS_SENDMESSAGE, QS_SENDMESSAGE, "{sender}");
                } else {
                    let result = match route {
                        Route::EndsHandling | Route::EndsBefore => 0,
                        _ => 5,
                    };
                    assert_eq!(q.replies, [(3, result)], "{route:?}, {sender}");
                }
            }
        }
    }

    /// A function's handler.
    type Function = fn(&mut Cpu, &[u32]) -> Option<u32>;

    /// The handle of a window that isn't there, and a buffer's address.
    const GONE: u32 = 0x418;
    const TEXT: u32 = 0x8000;

    /// Functions that send a message from their handlers, with arguments
    /// that name a window, or a dialog, that is gone.
    fn sends_to_a_window_that_is_gone() -> [(&'static str, Function, &'static [u32]); 8] {
        use super::super::controls::scrollbar::{SB_CTL, set_scroll_pos};
        use super::super::dialog::{
            get_dlg_item_text, is_dlg_button_checked, send_dlg_item_message, set_dlg_item_text,
        };
        use super::super::window::{get_window_text, get_window_text_length};
        [
            ("SendMessageA", send_message, &[GONE, WM_USER, 0, 0]),
            ("GetWindowTextA", get_window_text, &[GONE, TEXT, 10]),
            ("GetWindowTextLengthA", get_window_text_length, &[GONE]),
            ("SetDlgItemTextA", set_dlg_item_text, &[GONE, 1, TEXT]),
            ("GetDlgItemTextA", get_dlg_item_text, &[GONE, 1, TEXT, 10]),
            (
                "SendDlgItemMessageA",
                send_dlg_item_message,
                &[GONE, 1, WM_USER, 0, 0],
            ),
            ("IsDlgButtonChecked", is_dlg_button_checked, &[GONE, 1]),
            ("SetScrollPos", set_scroll_pos, &[GONE, SB_CTL, 5, 0]),
        ]
    }

    /// A function that sent a message to another thread's window runs
    /// again when the reply comes, and the window can be gone, as when
    /// the window's Win16 task ended. The function takes the reply: left
    /// behind, it would answer the thread's next send, which would never
    /// reach its window.
    #[test]
    fn functions_take_the_reply_of_a_window_that_is_gone() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2]);
        let me = current_tid(&cpu);
        let mut wrong = Vec::new();
        for (name, function, args) in sends_to_a_window_that_is_gone() {
            let q = user(&mut cpu).queue_mut(me);
            q.waiting = vec![(5, 0)];
            q.replies = vec![(5, 9)];
            let result = function(&mut cpu, args);
            let q = user(&mut cpu).queue_mut(me);
            if result != Some(9) || !q.waiting.is_empty() || !q.replies.is_empty() {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "left the reply: {wrong:?}");
    }

    /// The same functions called while the thread, in its wait for a
    /// reply, handles a message: they are new calls, find no window and
    /// return 0. The reply is for the wait they are called in, and stays.
    #[test]
    fn calls_made_in_a_wait_leave_its_reply() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2]);
        let me = current_tid(&cpu);
        let mut wrong = Vec::new();
        for (name, function, args) in sends_to_a_window_that_is_gone() {
            let q = user(&mut cpu).queue_mut(me);
            // `handle_sent` puts (0, 0) on the list.
            q.waiting = vec![(5, 0), (0, 0)];
            q.replies = vec![(5, 9)];
            let result = function(&mut cpu, args);
            let q = user(&mut cpu).queue_mut(me);
            if result != Some(0) || q.waiting != [(5, 0), (0, 0)] || q.replies != [(5, 9)] {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "took the reply: {wrong:?}");
    }

    /// GetDlgItemTextA runs again when the reply of another thread's
    /// control comes. The control's thread has put the text in the buffer
    /// by then, and it stays there. A new call empties the buffer.
    #[test]
    fn get_dlg_item_text_keeps_the_text_another_thread_put_in_the_buffer() {
        use super::super::dialog::get_dlg_item_text;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2]);
        let me = current_tid(&cpu);
        cpu.bus.guest_write_8(TEXT, b'x');
        let q = user(&mut cpu).queue_mut(me);
        q.waiting = vec![(5, 0)];
        q.replies = vec![(5, 1)];
        get_dlg_item_text(&mut cpu, &[GONE, 1, TEXT, 10]);
        assert_eq!(cpu.bus.guest_read_8(TEXT), b'x');
        let q = user(&mut cpu).queue_mut(me);
        q.waiting.clear();
        q.replies.clear();
        get_dlg_item_text(&mut cpu, &[GONE, 1, TEXT, 10]);
        assert_eq!(cpu.bus.guest_read_8(TEXT), 0);
    }

    /// SendDlgItemMessageA runs again when the reply of another thread's
    /// control comes. That control is gone, and its id now finds one of
    /// the thread's own controls. The function takes the reply instead of
    /// sending the message to that control.
    #[test]
    fn a_reply_is_taken_when_the_id_finds_the_threads_own_control() {
        use super::super::dialog::send_dlg_item_message;
        use super::super::window::Window;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2]);
        let me = current_tid(&cpu);
        let state = user(&mut cpu);
        assert_eq!(state.new_window(Window::default()), Some(DESKTOP));
        let dlg = state.new_window(Window::default()).expect("a dialog");
        let own = Window {
            parent: dlg,
            id: 1,
            tid: me,
            ..Window::default()
        };
        let own = state.new_window(own).expect("a control");
        state.window_mut(dlg).expect("the dialog").children = vec![own];
        let q = state.queue_mut(me);
        q.waiting = vec![(5, 0)];
        q.replies = vec![(5, 9)];
        let result = send_dlg_item_message(&mut cpu, &[dlg, 1, WM_USER, 0, 0]);
        assert_eq!(result, Some(9));
        let q = user(&mut cpu).queue_mut(me);
        assert!(q.waiting.is_empty() && q.replies.is_empty());
    }

    /// A callback that another thread sent (SendMessageCallbackA) is a sent
    /// message, so InSendMessage is TRUE while its window procedure runs,
    /// as MSDN describes InSendMessage. The callback itself runs after it,
    /// when the reply is finished, and InSendMessage is FALSE again.
    #[test]
    fn a_cross_thread_callback_message_is_in_send() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let me = current_tid(&cpu);
        let sent = Sent {
            id: 1,
            from: 7,
            hwnd: 0x418,
            kind: 2,
            callback: (0x1000, 0x2000),
            ..Sent::default()
        };
        user(&mut cpu).queue_mut(me).sent.push_back(sent);
        assert!(handle_sent(&mut cpu, 1).is_some());
        assert_eq!(in_send_message(&mut cpu, &[]), Some(TRUE));
        finish_sent(&mut cpu, 2);
        assert_eq!(in_send_message(&mut cpu, &[]), Some(FALSE));
    }

    /// The thread that shows a window for ShowWindowAsync's caller, which
    /// may take the foreground, may too until that ShowWindow returns. What
    /// it had before stays, and a command that activates nothing gives
    /// nothing.
    #[test]
    fn a_window_shown_for_another_thread_may_come_in_front_once() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 7]);
        let me = current_tid(&cpu);
        for (cmd, had, during) in [(9, false, true), (9, true, true), (4, false, false)] {
            *user(&mut cpu).input.closed_front = if had { vec![me] } else { vec![] };
            user(&mut cpu).queue_mut(me).sent.push_back(Sent {
                from: 7,
                hwnd: 0x418,
                wparam: cmd,
                lparam: 1,
                kind: SENT_SHOW,
                ..Sent::default()
            });
            assert!(handle_sent(&mut cpu, 1).is_some());
            assert_eq!(in_send_message(&mut cpu, &[]), Some(FALSE));
            let turn = |cpu: &mut Cpu| user(cpu).input.closed_front.contains(&me);
            assert_eq!(turn(&mut cpu), during);
            finish_sent(&mut cpu, 1);
            assert_eq!(turn(&mut cpu), had);
        }
    }

    #[test]
    fn queue_status_sees_a_fresh_move() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        captured(&mut cpu);
        cpu.bus.mouse.move_by(10.0, 0.0);
        let status = get_queue_status(&mut cpu, &[QS_MOUSEMOVE]);
        assert_eq!(status, Some(QS_MOUSEMOVE << 16 | QS_MOUSEMOVE));
        assert_eq!(get_input_state(&mut cpu, &[]), Some(0));
    }

    #[test]
    fn peeking_a_key_leaves_the_button_fresh() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = captured(&mut cpu);
        let q = user(&mut cpu).queue_mut(tid);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed |= QS_KEY;
        cpu.bus.mouse.button_down(0);
        let args = [0x10000, 0, WM_KEYDOWN, WM_KEYDOWN, 0];
        assert_eq!(peek_message(&mut cpu, &args), Some(TRUE));
        assert_eq!(
            user(&mut cpu).queue_mut(tid).changed & QS_INPUT,
            QS_MOUSEBUTTON
        );
        assert_eq!(get_input_state(&mut cpu, &[]), Some(1));
        assert_eq!(get_queue_status(&mut cpu, &[QS_KEY]), Some(QS_KEY << 16));
    }

    #[test]
    fn a_key_rejected_by_a_hook_is_no_longer_fresh() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let args = [WH_KEYBOARD, 0x10000, 0, 1];
        let hook = super::super::hook::set_windows_hook_ex(&mut cpu, &args);
        assert_ne!(hook, Some(0));
        let q = user(&mut cpu).queue_mut(1);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed |= QS_KEY;
        let mut t = Task::default();
        t.set(GET_FLAGS, PM_REMOVE);
        let Next::Call { step, .. } = get_step(&mut cpu, &mut t, 0) else {
            panic!("expected a keyboard hook");
        };
        assert_eq!(get_queue_status(&mut cpu, &[QS_KEY]), Some(QS_KEY << 16));
        t.step = step;
        assert!(matches!(get_step(&mut cpu, &mut t, 1), Next::Done(FALSE)));
        assert_eq!(get_input_state(&mut cpu, &[]), Some(0));
        assert_eq!(get_queue_status(&mut cpu, &[QS_KEY]), Some(0));
    }

    /// What a keyboard hook posts while PeekMessage asks it about a key is
    /// new once the peek returns the key, as on Windows 98 SE
    /// (probe-input-state/fresh.c, "kbd hook posts, peek all": new=0038,
    /// the post, the timer and the paint the hook made). The look makes
    /// what was there old before it calls the hook (`look_starts`).
    #[test]
    fn a_keyboard_hook_can_post_fresh_work() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let args = [WH_KEYBOARD, 0x10000, 0, 1];
        assert_ne!(
            super::super::hook::set_windows_hook_ex(&mut cpu, &args),
            Some(0)
        );
        let q = user(&mut cpu).queue_mut(1);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;
        let mut t = Task::default();
        t.set(GET_MSG, 0x11000);
        t.set(GET_FLAGS, PM_REMOVE);
        let Next::Call { step, .. } = get_step(&mut cpu, &mut t, 0) else {
            panic!("expected a keyboard hook");
        };
        post(
            &mut cpu,
            1,
            Msg {
                message: WM_USER,
                ..Msg::default()
            },
        );
        t.step = step;
        assert!(matches!(get_step(&mut cpu, &mut t, 0), Next::Done(TRUE)));
        assert_eq!(
            msg_wait_for_multiple_objects(&mut cpu, &[0, 0, 0, 0, QS_POSTMESSAGE]),
            Some(0)
        );
    }

    #[test]
    fn first_queue_queries_and_an_empty_window_peek_make_paint_old() {
        use super::super::paint::PAINT_INTERNAL;
        use super::super::window::{WS_VISIBLE, Window};

        for query in 0..4 {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            process_with_threads(&mut cpu, &[1]);
            let state = user(&mut cpu);
            assert_eq!(state.new_window(Window::default()), Some(DESKTOP));
            let window = Window {
                tid: 1,
                style: WS_VISIBLE,
                ..Window::default()
            };
            let b = state.new_window(window.clone()).expect("window B");
            let a = state
                .new_window(Window {
                    paint: PAINT_INTERNAL,
                    ..window
                })
                .expect("window A");
            state.window_mut(DESKTOP).unwrap().children = vec![a, b];
            assert!(state.queue(1).is_none());
            match query {
                0 => assert_eq!(
                    get_queue_status(&mut cpu, &[QS_PAINT]),
                    Some(QS_PAINT << 16 | QS_PAINT)
                ),
                1 => assert_eq!(get_input_state(&mut cpu, &[]), Some(0)),
                2 => assert_eq!(
                    peek_message(&mut cpu, &[0x10000, b, 0, 0, PM_REMOVE]),
                    Some(FALSE)
                ),
                // A filter of -1 gets no WM_PAINT and makes paint old
                // (probe-input-state/fresh.c, "paint A, peek -1":
                // found=0 new=0000). It used to return A's WM_PAINT.
                _ => assert_eq!(
                    peek_message(&mut cpu, &[0x10000, u32::MAX, 0, 0, PM_REMOVE]),
                    Some(FALSE),
                    "a peek for -1"
                ),
            }
            assert_eq!(
                msg_wait_for_multiple_objects(&mut cpu, &[0, 0, 0, 0, QS_PAINT]),
                Some(thread::WAIT_TIMEOUT)
            );
            assert_eq!(
                get_queue_status(&mut cpu, &[QS_PAINT]),
                Some(QS_PAINT << 16)
            );
        }
    }

    #[test]
    fn wait_message_leaves_fresh_posted_status_available() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = current_tid(&cpu);
        post(
            &mut cpu,
            tid,
            Msg {
                message: WM_USER,
                ..Msg::default()
            },
        );
        assert_eq!(wait_message(&mut cpu, &[]), Some(TRUE));
        assert_eq!(
            get_queue_status(&mut cpu, &[QS_POSTMESSAGE]),
            Some(QS_POSTMESSAGE << 16 | QS_POSTMESSAGE)
        );
    }

    #[test]
    fn peeking_a_posted_message_leaves_button_input_fresh() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let tid = captured(&mut cpu);
        cpu.bus.mouse.button_down(0);
        super::super::input::poll(&mut cpu);
        let msg = Msg {
            message: WM_USER,
            ..Msg::default()
        };
        post(&mut cpu, tid, msg);
        let args = [0x10000, 0, WM_USER, WM_USER, PM_REMOVE];
        assert_eq!(peek_message(&mut cpu, &args), Some(TRUE));
        assert_eq!(get_input_state(&mut cpu, &[]), Some(1));
    }

    #[test]
    fn input_state_reports_new_buttons_once_and_leaves_messages_queued() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        captured(&mut cpu);
        assert_eq!(get_input_state(&mut cpu, &[]), Some(0));
        cpu.bus.mouse.move_by(10.0, 0.0);
        assert_eq!(get_input_state(&mut cpu, &[]), Some(0));
        assert_eq!(
            get_queue_status(&mut cpu, &[QS_INPUT]),
            Some(QS_MOUSEMOVE << 16)
        );
        cpu.bus.mouse.move_by(10.0, 0.0);
        cpu.bus.mouse.button_down(0);
        assert_eq!(get_input_state(&mut cpu, &[]), Some(1));
        assert_eq!(get_input_state(&mut cpu, &[]), Some(0));
        assert_eq!(
            get_queue_status(&mut cpu, &[QS_INPUT]),
            Some(QS_MOUSE << 16)
        );
    }

    #[test]
    fn input_available_waits_see_a_key_after_get_input_state() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        captured(&mut cpu);
        let tid = current_tid(&cpu);
        let hwnd = user(&mut cpu).input.capture;
        let q = user(&mut cpu).queue_mut(tid);
        q.input.push_back(Msg {
            hwnd,
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;
        assert_eq!(get_input_state(&mut cpu, &[]), Some(TRUE));
        let wait_for_new =
            |cpu: &mut Cpu| msg_wait_for_multiple_objects_ex(cpu, &[0, 0, 0, QS_KEY, 0]);
        let wait_for_any = |cpu: &mut Cpu| {
            msg_wait_for_multiple_objects_ex(cpu, &[0, 0, 0, QS_KEY, MWMO_INPUTAVAILABLE])
        };
        assert_eq!(wait_for_new(&mut cpu), Some(thread::WAIT_TIMEOUT));
        assert_eq!(wait_for_any(&mut cpu), Some(0));
        kill_window_timers(&mut cpu, hwnd);
        assert_eq!(wait_for_any(&mut cpu), Some(0));
        assert_eq!(
            peek_message(&mut cpu, &[0x10000, 0, 0, 0, PM_REMOVE]),
            Some(FALSE)
        );
        assert_eq!(wait_for_any(&mut cpu), Some(thread::WAIT_TIMEOUT));
    }

    #[test]
    fn ready_waitall_objects_win_only_with_inputavailable() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let tid = current_tid(&cpu);
        let q = user(&mut cpu).queue_mut(tid);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;

        let handle = crate::win32::object::create(
            &mut cpu,
            Kind::Event {
                manual: false,
                signaled: false,
            },
            None,
        );
        cpu.bus.guest_write_32(0x10000, handle);
        assert_eq!(
            msg_wait_for_multiple_objects_ex(
                &mut cpu,
                &[1, 0x10000, 0, QS_KEY, MWMO_WAITALL | MWMO_INPUTAVAILABLE],
            ),
            Some(1)
        );
        let id = crate::win32::object::resolve(&mut cpu, handle).unwrap();
        assert_eq!(
            cpu.bus.win32.objects.get(id).unwrap().kind,
            Kind::Event {
                manual: false,
                signaled: false
            }
        );
        cpu.bus.win32.objects.get_mut(id).unwrap().kind = Kind::Event {
            manual: false,
            signaled: true,
        };
        assert_eq!(
            msg_wait_for_multiple_objects_ex(
                &mut cpu,
                &[1, 0x10000, 0, QS_KEY, MWMO_WAITALL]
            ),
            Some(1)
        );
        assert_eq!(
            cpu.bus.win32.objects.get(id).unwrap().kind,
            Kind::Event {
                manual: false,
                signaled: true
            }
        );
        cpu.bus.win32.objects.get_mut(id).unwrap().kind = Kind::Event {
            manual: false,
            signaled: true,
        };
        assert_eq!(
            msg_wait_for_multiple_objects_ex(
                &mut cpu,
                &[1, 0x10000, 0, QS_KEY, MWMO_WAITALL | MWMO_INPUTAVAILABLE],
            ),
            Some(thread::WAIT_OBJECT_0)
        );
        assert_eq!(
            cpu.bus.win32.objects.get(id).unwrap().kind,
            Kind::Event {
                manual: false,
                signaled: false
            }
        );
        assert_eq!(user(&mut cpu).queue(tid).unwrap().input.len(), 1);
    }

    #[test]
    fn ready_input_still_wins_over_an_invalid_waitall_handle() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let tid = current_tid(&cpu);
        let q = user(&mut cpu).queue_mut(tid);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;
        cpu.bus.guest_write_32(0x10000, 0xFFFF_FFFC);

        assert_eq!(
            msg_wait_for_multiple_objects_ex(
                &mut cpu,
                &[1, 0x10000, 0, QS_KEY, MWMO_WAITALL | MWMO_INPUTAVAILABLE],
            ),
            Some(1)
        );
        assert_eq!(
            msg_wait_for_multiple_objects_ex(
                &mut cpu,
                &[
                    1,
                    0x10000,
                    0,
                    QS_KEY,
                    MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE,
                ],
            ),
            Some(1)
        );
    }

    /// A look at the queue makes the input classes its filter covers old,
    /// whether it finds a message or not, as MsgWaitForMultipleObjects
    /// waits only for input that came after the thread last checked the
    /// queue. A move read leaves QS_MOUSEMOVE's change bit with no move
    /// queued (`found`). On Windows 98 SE, with nothing between the read
    /// and the next look, a look for keys leaves it new and an empty look
    /// for all makes it old (probe-input-state/fresh.c, "move through
    /// popup, key peek, wait": new=0002; "move through popup, empty
    /// peek, wait": new=0000). Kept until a message turned up, it made a
    /// loop of MsgWaitForMultipleObjects and PeekMessage spin without
    /// ever waiting.
    #[test]
    fn an_empty_peek_makes_what_it_covers_old() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        user(&mut cpu).queue_mut(1).changed = QS_MOUSEMOVE;
        let wait = |cpu: &mut Cpu| msg_wait_for_multiple_objects(cpu, &[0, 0, 0, 0, QS_ALLINPUT]);
        let keys = [0x10000, 0, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE];
        assert_eq!(peek_message(&mut cpu, &keys), Some(FALSE));
        assert_eq!(wait(&mut cpu), Some(0), "a peek for keys leaves the move new");
        let all = [0x10000, 0, 0, 0, PM_REMOVE];
        assert_eq!(peek_message(&mut cpu, &all), Some(FALSE));
        assert_eq!(wait(&mut cpu), Some(thread::WAIT_TIMEOUT));
    }

    /// Two windows of one thread, A and B, on a desktop, as
    /// probe-input-state/fresh.c has them.
    fn windows_a_and_b(cpu: &mut Cpu) -> (u32, u32) {
        use super::super::window::Window;
        process_with_threads(cpu, &[1]);
        let state = user(cpu);
        assert_eq!(state.new_window(Window::default()), Some(DESKTOP));
        let window = || Window {
            tid: 1,
            style: super::super::window::WS_VISIBLE,
            ..Window::default()
        };
        let a = state.new_window(window()).expect("window A");
        let b = state.new_window(window()).expect("window B");
        state.window_mut(DESKTOP).unwrap().children = vec![a, b];
        (a, b)
    }

    /// The help viewer's WM_PAINTs and timers come before its caller's
    /// WM_PAINT, though the caller's window is above the viewer's and
    /// always has something to paint, as Hard Truck's menu has. On
    /// Windows the viewer is a program of its own, with a queue of its own.
    /// No `Viewer` goes with the windows, as after a state is loaded.
    #[test]
    fn the_help_viewers_messages_come_before_its_callers_paints() {
        use super::super::class;
        use super::super::paint::PAINT_INTERNAL;
        use super::super::window::{WS_CHILD, WS_VISIBLE, Window};
        // The next message, with the caller's window to paint again.
        fn next(cpu: &mut Cpu, caller: u32) -> Option<(u32, u32)> {
            user(cpu).window_mut(caller).unwrap().paint = PAINT_INTERNAL;
            let taken = take_message(cpu, 1, Filter::default(), true, None);
            taken.map(|(m, _)| (m.hwnd, m.message))
        }
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        assert!(state.help.viewer.is_none());
        state.queue_mut(1);
        let frame_class = class::find_system(state, winhelp::FRAME_CLASS).unwrap();
        let topic_class = class::find_system(state, winhelp::TOPIC_CLASS).unwrap();
        let window = |class, style, parent| Window {
            tid: 1,
            class,
            style: style | WS_VISIBLE,
            parent,
            paint: PAINT_INTERNAL,
            ..Window::default()
        };
        let caller = state.new_window(window(0, 0, DESKTOP)).unwrap();
        let frame = state.new_window(window(frame_class, 0, DESKTOP)).unwrap();
        let topic = window(topic_class, WS_CHILD, frame);
        let topic = state.new_window(topic).unwrap();
        state.window_mut(DESKTOP).unwrap().children = vec![caller, frame];
        state.window_mut(frame).unwrap().children = vec![topic];
        assert_eq!(next(&mut cpu, caller), Some((frame, WM_PAINT)));
        assert_eq!(next(&mut cpu, caller), Some((topic, WM_PAINT)));
        assert_eq!(next(&mut cpu, caller), Some((caller, WM_PAINT)));
        // A timer of the caller's waits for its paints, as on Windows.
        for (hwnd, system) in [(caller, false), (topic, true)] {
            user(&mut cpu).timers.push(Timer {
                hwnd,
                tid: 1,
                elapse: 50,
                system,
                ..Timer::default()
            });
        }
        assert_eq!(next(&mut cpu, caller), Some((topic, WM_SYSTIMER)));
        assert_eq!(next(&mut cpu, caller), Some((caller, WM_PAINT)));
    }

    /// A look for window B that finds nothing makes A's posted message
    /// and A's due timer old, in both remove modes, as on Windows 98 SE
    /// (probe-input-state/fresh.c, "post A, peek B", "post A, peek B
    /// noremove", "timer A, peek B" and "timer A, peek B noremove": all
    /// new=0000). An empty look used to leave both new, so a loop of
    /// PeekMessage for one window and MsgWaitForMultipleObjects never
    /// waited.
    #[test]
    fn an_empty_look_for_another_window_makes_posts_and_timers_old() {
        for flags in [PM_REMOVE, 0] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (a, b) = windows_a_and_b(&mut cpu);
            let msg = Msg {
                hwnd: a,
                message: WM_USER,
                ..Msg::default()
            };
            post(&mut cpu, 1, msg);
            user(&mut cpu).timers.push(Timer {
                hwnd: a,
                id: 1,
                tid: 1,
                elapse: 300,
                ..Timer::default()
            });
            let wait =
                |cpu: &mut Cpu, mask| msg_wait_for_multiple_objects(cpu, &[0, 0, 0, 0, mask]);
            assert_eq!(wait(&mut cpu, QS_POSTMESSAGE), Some(0), "the post is new");
            assert_eq!(wait(&mut cpu, QS_TIMER), Some(0), "the timer is new");
            let peek_b = [0x10000, b, 0, 0, flags];
            assert_eq!(peek_message(&mut cpu, &peek_b), Some(FALSE));
            let timeout = Some(thread::WAIT_TIMEOUT);
            assert_eq!(wait(&mut cpu, QS_POSTMESSAGE), timeout, "flags {flags}");
            assert_eq!(wait(&mut cpu, QS_TIMER), timeout, "flags {flags}");
        }
    }

    /// A move PeekMessage returns stays new while nothing of the mouse is
    /// queued behind it, removed or not; a click queued behind it makes
    /// it old, as on Windows 98 SE (probe-input-state/fresh.c, "move over
    /// B, wait": new=0002, "move over B, peek move noremove": new=0002;
    /// "move over B, click B, read move": new=0004). A move read from an
    /// opaque window used to be old at once.
    #[test]
    fn a_move_peek_returns_stays_new_unless_a_click_follows() {
        for (flags, click) in [(PM_REMOVE, false), (0, false), (PM_REMOVE, true)] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            process_with_threads(&mut cpu, &[1]);
            captured(&mut cpu);
            let hwnd = user(&mut cpu).input.capture;
            let q = user(&mut cpu).queue_mut(1);
            for message in [WM_MOUSEMOVE, WM_RBUTTONDOWN].into_iter().take(1 + click as usize) {
                q.input.push_back(Msg {
                    hwnd,
                    message,
                    ..Msg::default()
                });
            }
            let peek = [0x10000, 0, WM_MOUSEMOVE, WM_MOUSEMOVE, flags];
            assert_eq!(peek_message(&mut cpu, &peek), Some(TRUE));
            let wait = msg_wait_for_multiple_objects(&mut cpu, &[0, 0, 0, 0, QS_MOUSEMOVE]);
            let new = if click { thread::WAIT_TIMEOUT } else { 0 };
            assert_eq!(wait, Some(new), "flags {flags}, click {click}");
        }
    }

    /// A child that answers WM_NCHITTEST with HTTRANSPARENT passes the
    /// click on to its sibling below at the point, and with none there to
    /// its parent, which are asked in turn, as on Windows 98 SE
    /// (probe-input-state/routes3.c, "transparent child over sibling":
    /// order=TU target=U; "transparent child, no sibling": order=TP
    /// target=P). A top-level window that passes it on to a disabled one
    /// below takes the click away unread, keeps its class in the high
    /// word of GetQueueStatus, and the key state stays as it was
    /// (routes3.c, "own transparent over disabled, read": read=0
    /// status=00040000 state=0000). One with only another thread's window
    /// below throws the click away too, and the key state takes it
    /// ("foreign below, read": read=0 status=00000000 state=ff80). The
    /// window that answered HTTRANSPARENT got the click, and the class
    /// went from the high word.
    #[test]
    fn a_transparent_window_passes_the_click_to_the_window_below() {
        use super::super::input::HTTRANSPARENT;
        use super::super::window::{WS_CHILD, WS_DISABLED, WS_VISIBLE, Window};
        use crate::win32::gdi32::Rect;
        // A sibling below the child, none, or a disabled or another
        // thread's top-level window below a top-level one.
        for case in ["sibling", "parent", "disabled", "foreign"] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            process_with_threads(&mut cpu, &[1]);
            let screen = Rect::new(0, 0, 400, 350);
            let window = |parent, style| Window {
                rect: screen,
                client: screen,
                style: WS_VISIBLE | style,
                parent,
                tid: 1,
                ..Window::default()
            };
            let state = user(&mut cpu);
            assert_eq!(state.new_window(window(0, 0)), Some(DESKTOP));
            let parent = state.new_window(window(DESKTOP, 0)).expect("a window");
            let (top, expected) = if case == "disabled" || case == "foreign" {
                let top = state.new_window(window(DESKTOP, 0)).expect("a window");
                if case == "disabled" {
                    state.window_mut(parent).unwrap().style |= WS_DISABLED;
                } else {
                    state.window_mut(parent).unwrap().tid = 2;
                }
                state.window_mut(DESKTOP).unwrap().children = vec![top, parent];
                (top, None)
            } else {
                let top = state.new_window(window(parent, WS_CHILD)).expect("a child");
                let mut children = vec![top];
                let mut expected = Some(parent);
                if case == "sibling" {
                    let under = state.new_window(window(parent, WS_CHILD));
                    expected = under;
                    children.push(under.expect("a child"));
                }
                state.window_mut(DESKTOP).unwrap().children = vec![parent];
                state.window_mut(parent).unwrap().children = children;
                (top, expected)
            };
            state.desktop = true;
            state.queue_mut(1).input.push_back(Msg {
                hwnd: top,
                message: WM_RBUTTONDOWN,
                wparam: 2,
                x: 100,
                y: 100,
                ..Msg::default()
            });
            let mut t = Task::default();
            t.set(GET_MSG, 0x11000);
            t.set(GET_FLAGS, PM_REMOVE);
            let asked = |next: Next| match next {
                Next::Call { args, step, .. } if args[1] == WM_NCHITTEST => Some((args[0], step)),
                _ => None,
            };
            let Some((hwnd, step)) = asked(get_step(&mut cpu, &mut t, 0)) else {
                panic!("{case}: the window at the point is asked first");
            };
            assert_eq!(hwnd, top, "{case}");
            t.step = step;
            let next = asked(get_step(&mut cpu, &mut t, HTTRANSPARENT));
            assert_eq!(next.map(|(h, _)| h), expected, "{case}");
            if expected.is_none() {
                let state = user(&mut cpu);
                let q = state.queue(1).unwrap();
                assert!(q.input.is_empty(), "{case}: the click is gone");
                let kept = (case == "disabled") as u32 * QS_MOUSEBUTTON;
                assert_eq!(*q.retained_input, kept, "{case}: the high word");
                let down = (case == "foreign") as u8 * 0x80;
                assert_eq!(state.input.key(0x02) & 0x80, down, "{case}: the key state");
            }
        }
    }

    /// A move that a window passes on with HTTRANSPARENT to a disabled
    /// window of the thread below it goes to that window unasked, as a
    /// move over the disabled window does: the search for the window
    /// below ends at a disabled one (`window::behind_transparent`), which
    /// isn't asked about the point (`input::asks_hit_test`). The disabled
    /// window was asked.
    #[test]
    fn a_transparent_window_passes_a_move_to_a_disabled_window_unasked() {
        use super::super::input::HTTRANSPARENT;
        use super::super::window::{WS_DISABLED, WS_VISIBLE, Window};
        use crate::win32::gdi32::Rect;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let screen = Rect::new(0, 0, 400, 350);
        let window = |parent, style| Window {
            rect: screen,
            client: screen,
            style: WS_VISIBLE | style,
            parent,
            tid: 1,
            ..Window::default()
        };
        let state = user(&mut cpu);
        assert_eq!(state.new_window(window(0, 0)), Some(DESKTOP));
        let below = state.new_window(window(DESKTOP, 0)).expect("a window");
        let top = state.new_window(window(DESKTOP, 0)).expect("a window");
        state.window_mut(below).unwrap().style |= WS_DISABLED;
        state.window_mut(DESKTOP).unwrap().children = vec![top, below];
        state.desktop = true;
        state.queue_mut(1).input.push_back(Msg {
            hwnd: top,
            message: WM_MOUSEMOVE,
            x: 100,
            y: 100,
            ..Msg::default()
        });
        let mut t = Task::default();
        t.set(GET_MSG, 0x11000);
        t.set(GET_FLAGS, PM_REMOVE);
        let asked = |next: &Next| match next {
            Next::Call { args, step, .. } if args[1] == WM_NCHITTEST => Some((args[0], *step)),
            _ => None,
        };
        let Some((hwnd, step)) = asked(&get_step(&mut cpu, &mut t, 0)) else {
            panic!("the window at the point is asked first");
        };
        assert_eq!(hwnd, top);
        t.step = step;
        let next = get_step(&mut cpu, &mut t, HTTRANSPARENT);
        assert_eq!(asked(&next), None, "the disabled window isn't asked");
        assert_eq!(cpu.bus.guest_read_32(0x11000), below, "the move's window");
        assert_eq!(cpu.bus.guest_read_32(0x11004), WM_MOUSEMOVE);
    }

    /// A peek filtered to WM_LBUTTONDOWN asks the window of a click
    /// queued as WM_NCLBUTTONDOWN, and gets it where the window says the
    /// point is client area, as on Windows 98 SE (probe-input-state/
    /// routes3.c, "wp caption as client, left first": read
    /// 1:0201/Y/0001). Where the window says caption, the call passes the
    /// click over without asking again and leaves it queued. The filter
    /// passed the click over unasked.
    #[test]
    fn a_filtered_peek_asks_about_a_click_queued_as_non_client() {
        use super::super::input::HTCLIENT;
        use super::super::window::{WS_VISIBLE, Window};
        use crate::win32::gdi32::Rect;
        for answer in [HTCLIENT, 2] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            process_with_threads(&mut cpu, &[1]);
            let screen = Rect::new(0, 0, 400, 350);
            let window = |parent| Window {
                rect: screen,
                client: screen,
                style: WS_VISIBLE,
                parent,
                tid: 1,
                ..Window::default()
            };
            let state = user(&mut cpu);
            assert_eq!(state.new_window(window(0)), Some(DESKTOP));
            let top = state.new_window(window(DESKTOP)).expect("a window");
            state.desktop = true;
            state.queue_mut(1).input.push_back(Msg {
                hwnd: top,
                message: WM_NCLBUTTONDOWN,
                wparam: 2,
                x: 100,
                y: 10,
                ..Msg::default()
            });
            let mut t = Task::default();
            t.set(GET_MSG, 0x11000);
            t.set(GET_MIN, WM_LBUTTONDOWN);
            t.set(GET_MAX, WM_LBUTTONDOWN);
            t.set(GET_FLAGS, PM_REMOVE);
            let asked = |next: &Next| match next {
                Next::Call { args, step, .. } if args[1] == WM_NCHITTEST => Some(*step),
                _ => None,
            };
            let next = get_step(&mut cpu, &mut t, 0);
            let Some(step) = asked(&next) else {
                panic!("{answer}: the click's window is asked");
            };
            t.step = step;
            let next = get_step(&mut cpu, &mut t, answer);
            assert_eq!(asked(&next), None, "{answer}: asked once");
            if answer == HTCLIENT {
                assert_eq!(cpu.bus.guest_read_32(0x11004), WM_LBUTTONDOWN);
            } else {
                assert!(matches!(next, Next::Done(FALSE)), "{answer}: not found");
                let q = user(&mut cpu).queue(1).unwrap();
                assert_eq!(q.input.front().map(|m| m.message), Some(WM_NCLBUTTONDOWN));
            }
        }
    }

    /// A left button pressed over a window that its WM_LBUTTONDOWN then
    /// disables, as a click that opens a modal dialog does, or destroys,
    /// with the release still queued: the release thrown away lets the
    /// button go, so GetKeyState and later moves' MK_LBUTTON don't keep it
    /// held. The button stayed down.
    #[test]
    fn a_release_thrown_away_lets_the_button_go() {
        use super::super::window::{WS_DISABLED, WS_VISIBLE, Window};
        for how in ["disabled", "destroyed"] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            process_with_threads(&mut cpu, &[1]);
            let window = |parent| Window {
                style: WS_VISIBLE,
                parent,
                tid: 1,
                ..Window::default()
            };
            let state = user(&mut cpu);
            assert_eq!(state.new_window(window(0)), Some(DESKTOP));
            let w = state.new_window(window(DESKTOP)).expect("a window");
            let press = Msg {
                message: WM_LBUTTONDOWN,
                ..Msg::default()
            };
            input::message_taken(state, &press);
            state.queue_mut(1).input.push_back(Msg {
                hwnd: w,
                message: WM_LBUTTONUP,
                x: 10,
                y: 10,
                ..Msg::default()
            });
            if how == "disabled" {
                state.window_mut(w).unwrap().style |= WS_DISABLED;
                let args = [0x10000, 0, 0, 0, PM_REMOVE];
                assert_eq!(peek_message(&mut cpu, &args), Some(FALSE), "{how}");
            } else {
                kill_window_timers(&mut cpu, w);
            }
            let state = user(&mut cpu);
            assert!(state.queue(1).unwrap().input.is_empty(), "{how}");
            assert_eq!(state.input.key(0x01) & 0x80, 0, "{how}: the button is up");
        }
    }

    /// A peek for window B that passes over a mouse move for window A
    /// makes the move new for MsgWaitForMultipleObjects, even when it was
    /// old, and one that passes over a key for A makes the key old, as on
    /// Windows 98 SE (probe-input-state/hwndpeek.c and queues.c). Wine's
    /// user32 win.c drains a move left from such peeks only once a wait
    /// for new input wakes for it.
    #[test]
    fn a_peek_for_another_window_makes_a_move_new_and_a_key_old() {
        use super::super::window::Window;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1]);
        let tid = current_tid(&cpu);
        let state = user(&mut cpu);
        assert_eq!(state.new_window(Window::default()), Some(DESKTOP));
        let window = || Window {
            tid,
            style: super::super::window::WS_VISIBLE,
            ..Window::default()
        };
        let a = state.new_window(window()).expect("window A");
        let b = state.new_window(window()).expect("window B");
        let q = state.queue_mut(tid);
        q.input.push_back(Msg {
            hwnd: a,
            message: WM_MOUSEMOVE,
            ..Msg::default()
        });
        q.changed = 0;
        let wait = |cpu: &mut Cpu| msg_wait_for_multiple_objects(cpu, &[0, 0, 0, 0, QS_ALLINPUT]);
        assert_eq!(wait(&mut cpu), Some(thread::WAIT_TIMEOUT), "the move is old");
        let peek_b = [0x10000, b, 0, 0, PM_REMOVE];
        assert_eq!(peek_message(&mut cpu, &peek_b), Some(FALSE));
        assert_eq!(user(&mut cpu).queue(tid).unwrap().input.len(), 1);
        assert_eq!(wait(&mut cpu), Some(0), "passing over the move makes it new");

        let q = user(&mut cpu).queue_mut(tid);
        q.input.clear();
        q.input.push_back(Msg {
            hwnd: a,
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;
        assert_eq!(peek_message(&mut cpu, &peek_b), Some(FALSE));
        assert_eq!(wait(&mut cpu), Some(thread::WAIT_TIMEOUT), "the key is old");
    }

    /// An APC that comes to an alertable WAITALL message wait while its
    /// queue is ready leaves it waiting, so that a ready object can win
    /// first. Once the queue isn't ready, the next wake ends the wait for
    /// the APC with WAIT_IO_COMPLETION, as nothing else would: an
    /// INFINITE wait kept its APC queued for good.
    #[test]
    fn an_alertable_message_waitall_runs_its_apc_once_the_queue_is_not_ready() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 2]);
        let event = Kind::Event {
            manual: false,
            signaled: false,
        };
        let event = object::create(&mut cpu, event, None);
        let id = object::resolve(&mut cpu, event).expect("an event");
        let msg = Msg {
            message: WM_USER,
            ..Msg::default()
        };
        post(&mut cpu, 2, msg);
        let past_trap = 0x1000;
        let waiter = &mut cpu.bus.win32.processes[0].threads[1];
        waiter.ctx.eip = past_trap;
        waiter.wait = Some(Wait {
            objects: vec![id],
            all: true,
            queue: Some(QueueWait {
                mask: QS_POSTMESSAGE,
                ..QueueWait::default()
            }),
            alertable: Since(past_trap),
            ..Wait::default()
        });
        thread::queue_apc(&mut cpu.bus.win32, (0, 1), 0x2000, 0, 0);
        let waiter = &cpu.bus.win32.processes[0].threads[1];
        assert!(waiter.wait.is_some(), "the queue is ready");
        user(&mut cpu).queue_mut(2).posted.clear();
        thread::wake(&mut cpu);
        let waiter = &cpu.bus.win32.processes[0].threads[1];
        assert!(waiter.wait.is_none(), "the APC ends the wait");
        let result = waiter.ctx.gpr[crate::win32::EAX];
        assert_eq!(result, thread::WAIT_IO_COMPLETION);
    }

    /// A timed alertable wait with an APC queued, whose context
    /// SetThreadContext replaced, ends at its deadline with
    /// WAIT_IO_COMPLETION and goes on where its context says. It isn't
    /// called again to run the APC, so the thread's next alertable
    /// MsgWaitForMultipleObjectsEx looks at its input first and returns
    /// for the key, as Windows 98 SE does
    /// (probe-input-state/waits.c, "alertable APC with input").
    #[test]
    fn a_moved_alertable_wait_leaves_the_next_wait_to_its_input() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        process_with_threads(&mut cpu, &[1, 2]);
        let waiter = &mut cpu.bus.win32.processes[0].threads[1];
        waiter.ctx.eip = 0x3000;
        waiter.apcs.push((0x2000, 0));
        waiter.wait = Some(Wait {
            deadline: Some(0),
            alertable: Since(0x1000),
            ..Wait::default()
        });
        thread::wake(&mut cpu);
        let waiter = &cpu.bus.win32.processes[0].threads[1];
        assert!(waiter.wait.is_none(), "the deadline ends the wait");
        assert_eq!(waiter.ctx.gpr[crate::win32::EAX], thread::WAIT_IO_COMPLETION);
        assert_eq!(waiter.ctx.eip, 0x3000);
        cpu.bus.win32.processes[0].current = Some(1);
        let q = user(&mut cpu).queue_mut(2);
        q.input.push_back(Msg {
            message: WM_KEYDOWN,
            ..Msg::default()
        });
        q.changed = QS_KEY;
        let args = [0, 0, 0, QS_KEY, MWMO_ALERTABLE];
        assert_eq!(msg_wait_for_multiple_objects_ex(&mut cpu, &args), Some(0));
    }
}
