//! Input: the keyboard and the mouse of the emulated PC, as messages in
//! the queues of the threads whose windows they are for; the focus, the
//! active window and the capture; the caret, the cursor and the
//! clipboard.
//!
//! The devices are read when time passes (`poll`, from thread::wake)
//! and when the program looks at its input, while the desktop is on the
//! screen. A key that goes down or up is a WM_KEYDOWN or WM_KEYUP for
//! the focus (WM_SYSKEYDOWN with Alt held, or for the active window when
//! nothing has the focus); a keystroke the BIOS got for a key that was
//! already down is a repeat. The mouse's moves and buttons are messages
//! for the window under the cursor, or for the window that has the
//! capture.
//!
//! Each thread's input queue has its own active window and focus, and
//! one queue is in the foreground: see "Focus and activation" below.

use super::message::{
    self, Msg, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, WM_ACTIVATE, WM_ACTIVATEAPP, WM_CHAR,
    WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCACTIVATE,
    WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE, WM_QUERYNEWPALETTE, WM_SETFOCUS, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};
use super::resource::ANI_CURSORS;
use super::sysparams::{metric, screen_size};
use super::window::{
    self, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_CAPTION, WS_CHILD, WS_DISABLED,
    WS_EX_CLIENTEDGE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_HSCROLL, WS_MAXIMIZEBOX, WS_MINIMIZE,
    WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};
use super::{
    DESKTOP, ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE, FALSE, State, TRUE, address_of,
    current_tid, read_words, set_error, string_at, user, write_words,
};
use crate::cpu::Cpu;
use crate::savestate::{Lost, Since};
use crate::win32::Win32;
use crate::win32::gdi32::dc::{DCX_CACHE, DCX_USESTYLE};
use crate::win32::gdi32::{self, Rect};
use crate::win32::task::{self, Next, Task};
use crate::win32::winmm::mci::video::CLASS as FILM_CLASS;
use std::collections::BTreeMap;

pub const CURSOR_COUNTS_SAVED: u16 = 158;
pub const WIDE_CURSOR_COUNTS_SAVED: u16 = 159;
/// The W32 version that saves the threads AttachThreadInput joined.
pub const ATTACHED_SAVED: u16 = 165;
/// The W32 version that saves the new processes allowed in front.
pub const LAUNCHED_SAVED: u16 = 183;
/// The W32 version that saves the threads whose unowned windows open
/// behind (`Input::boxed`).
pub const BOXED_SAVED: u16 = 204;
/// The W32 version that saves the window that was active in front, and the
/// one before it (`Input::fronts`).
pub const FRONTS_SAVED: u16 = 250;
/// The W32 version that saves what Win16's EnableHardwareInput was given
/// (`Input::hardware_input`), and the messages' extra information
/// (`Queue::extras`).
pub const HARDWARE_INPUT_SAVED: u16 = 238;
/// The W32 version that saves the threads that may come back in front
/// (`Input::closed_front`).
pub const CLOSED_FRONT_SAVED: u16 = 248;

const WM_CAPTURECHANGED: u32 = 0x0215;

const WA_INACTIVE: u32 = 0;
pub(super) const WA_ACTIVE: u32 = 1;

const MK_LBUTTON: u32 = 0x01;
const MK_RBUTTON: u32 = 0x02;
const MK_SHIFT: u32 = 0x04;
const MK_CONTROL: u32 = 0x08;
const MK_MBUTTON: u32 = 0x10;

const VK_LBUTTON: usize = 0x01;
const VK_RBUTTON: usize = 0x02;
const VK_MBUTTON: usize = 0x04;
const VK_SHIFT: usize = 0x10;
const VK_CONTROL: usize = 0x11;
const VK_MENU: usize = 0x12;
const VK_CAPITAL: usize = 0x14;
const VK_F10: usize = 0x79;

/// Hit test codes, as WM_NCHITTEST returns them.
pub const HTERROR: u32 = -2i32 as u32;
pub const HTTRANSPARENT: u32 = -1i32 as u32;
pub const HTNOWHERE: u32 = 0;
pub const HTCLIENT: u32 = 1;
pub const HTCAPTION: u32 = 2;
pub const HTSYSMENU: u32 = 3;
pub const HTSIZE: u32 = 4;
pub const HTMENU: u32 = 5;
pub const HTHSCROLL: u32 = 6;
pub const HTVSCROLL: u32 = 7;
pub const HTMINBUTTON: u32 = 8;
pub const HTMAXBUTTON: u32 = 9;
pub const HTLEFT: u32 = 10;
pub const HTRIGHT: u32 = 11;
pub const HTTOP: u32 = 12;
pub const HTTOPLEFT: u32 = 13;
pub const HTTOPRIGHT: u32 = 14;
pub const HTBOTTOM: u32 = 15;
pub const HTBOTTOMLEFT: u32 = 16;
pub const HTBOTTOMRIGHT: u32 = 17;
pub const HTBORDER: u32 = 18;
pub const HTCLOSE: u32 = 20;

/// Milliseconds between the clicks of a double click.
const DOUBLE_CLICK_MS: u32 = 500;

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_CLIPBOARD_NOT_OPEN: u32 = 1418;

/// The input's state.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// The input queues' active windows and focus.
    pub queues: Vec<Activation>,
    /// The queue in the foreground, which gets the keyboard, or 0.
    pub foreground: u32,
    /// The process whose thread last took a key or a mouse button's
    /// message, or 0.
    pub last_input: u32,
    /// Win32 processes started since the last key or button press.
    /// They can take the foreground until the next press or until
    /// they give the foreground to another process.
    pub launched: Since<LAUNCHED_SAVED, Vec<u32>>,
    /// The queues, with their processes, whose thread has ended a message
    /// box owned by a window of another thread of its process, or parted
    /// from such a thread's queue that stayed in front (`part_gone`). Their
    /// unowned windows open behind that process's window in front
    /// (`shown_behind`).
    pub boxed: Since<BOXED_SAVED, Vec<(u32, u32)>>,
    /// The threads, each by the queue of its own (`State::own_queue`),
    /// whose window in front was destroyed or hidden, which gave the
    /// foreground to another thread, or whose window another program
    /// showed in front. The next window that each activates itself comes
    /// in front, whatever took the input meanwhile
    /// (fixtures/probe-second-window).
    pub closed_front: Since<CLOSED_FRONT_SAVED, Vec<u32>>,
    /// The window that was last activated in the foreground, and the one
    /// that was active before it, which is activated again as the first
    /// goes (`before_active`).
    pub fronts: Since<FRONTS_SAVED, [u32; 2]>,
    /// The Win16 process, whose tasks share an input queue.
    pub win16: u32,
    pub capture: u32,
    /// The value Win16's EnableHardwareInput was last given, if it was
    /// called: with 0, the keyboard and the mouse give no messages
    /// (`devices_disabled`).
    pub hardware_input: Since<HARDWARE_INPUT_SAVED, Option<u16>>,
    /// The extra information of the event that keybd_event or mouse_event
    /// is giving, 0 between them, so a state doesn't have it.
    pub extra: u32,
    /// BeginDeferWindowPos's lists, by the handle's place.
    pub defers: Vec<Option<Vec<Vec<u32>>>>,
    /// Where the cursor is on the screen.
    pub cursor: (i32, i32),
    /// The key state of the messages taken (GetKeyState): 80h down, 1
    /// toggled.
    pub keys: Vec<u8>,
    /// The keys as the devices have them (GetAsyncKeyState): 80h down, 1
    /// pressed since the last call.
    pub async_keys: Vec<u8>,
    /// ClipCursor's rectangle, as `clip_cursor` keeps it.
    pub clip: Option<Rect>,
    /// SetCursor's cursor and its picture.
    pub cursor_handle: u32,
    pub cursor_image: super::cursor::CursorImage,
    /// The one display count an old state held for all input queues.
    legacy_cursor_count: Lost<CURSOR_COUNTS_SAVED, i32>,
    /// When SetCursor last set another cursor, in emulated microseconds
    /// (`Clock::now_micros`): an animated cursor's steps count from it.
    pub cursor_since: Since<ANI_CURSORS, u64>,
    /// What the devices had when they were last read: the keys held, the
    /// mouse's place, its buttons and how often each was pressed and
    /// released.
    pub held: [u64; 8],
    pub device_pos: (i32, i32),
    pub buttons: u8,
    pub presses: [u16; 3],
    pub releases: [u16; 3],
    /// The last click: its message, window, time and place, for double
    /// clicks.
    pub last_click: [u32; 5],
    /// DefWindowProcA's menu keys: 1 when Alt went down alone, 2 when
    /// F10 did, so that their release opens the menu bar.
    pub menu_keys: u32,
    /// The key that last went down with Alt held, VK_MENU for Alt itself:
    /// Alt's release is WM_SYSKEYUP only after Alt alone.
    pub sys_key: usize,
    /// TrackMouseEvent's request, one for the desktop (track.rs).
    pub tracking: Option<super::track::Tracking>,
    /// The screen saver (saver.rs): whether it is on and its timeout in
    /// seconds, from WIN.INI or SystemParametersInfo; and in microseconds
    /// of the emulated clock, when the last key or mouse input came and
    /// when the timer ends (0 when it isn't set).
    pub saver_active: bool,
    pub saver_timeout: u32,
    pub idle_since: u64,
    pub saver_due: u64,
    /// Version 158 wrote each queue's count as a signed 16-bit value.
    narrow_cursor_counts:
        Lost<WIDE_CURSOR_COUNTS_SAVED, Since<CURSOR_COUNTS_SAVED, BTreeMap<u32, i16>>>,
    /// ShowCursor's count for each thread, by the queue of its own
    /// (`State::own_queue`), zero if absent. The count of an input queue is
    /// the sum of its threads' (`cursor_count`). Counts from old states keep
    /// their sign until ShowCursor steps them in 16 bits.
    cursor_counts: Since<WIDE_CURSOR_COUNTS_SAVED, BTreeMap<u32, i32>>,
    /// The pairs of threads that share an input queue, by AttachThreadInput
    /// or a window (`join_owner`): the thread, the one it was attached to,
    /// each by the queue of its own (`State::own_queue`), and how many
    /// attaches nothing has undone yet. All threads that such pairs connect
    /// share one queue (`group_key`).
    pub attached: Since<ATTACHED_SAVED, Vec<(u32, u32, u32)>>,
    /// SetCursorPos's last call made while the calling queue hid the
    /// cursor, if the last call was such a one (`Recentring`). Only the
    /// host's capture of the mouse and the mouse as a joystick look at
    /// it, so it isn't saved, and the program's next calls after a load
    /// note it again, within the second that the joystick keeps its place
    /// (`MouseState::stick_position`).
    pub recentred: Option<Recentring>,
}

/// A queue that hid the cursor and put it somewhere with SetCursorPos.
/// Once it puts it at the same place again within a second, it keeps
/// putting it back there after each move and steers with the mouse's
/// motion (`steers_with_mouse`), as Dungeon Siege does, which sets it to
/// the middle of the screen many times a second. A single call doesn't
/// count: a program that hides the cursor and draws its own may put it
/// at the middle once as it starts, and reads where the pointer is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recentring {
    pub queue: u32,
    /// Where the call put the cursor, and when, in emulated nanoseconds.
    pub at: (i32, i32),
    pub at_ns: u64,
    /// Whether the queue has put the cursor back at the same place
    /// within a second since it last showed the cursor or called
    /// SetCursorPos with the cursor showing.
    pub again: bool,
}

impl Input {
    /// ShowCursor's count for the queue `queue`: threads that share a queue
    /// add up their counts, and take their own along when they part, as on
    /// Windows 98 SE (fixtures/probe-thread-activation, `joins.c`).
    fn cursor_count(&self, queue: u32) -> i32 {
        let of_queue = |&(&own, _): &(&u32, &i32)| self.group_key(own) == queue;
        let counts = self.cursor_counts.iter().filter(of_queue);
        counts.fold(0i32, |sum, (_, &count)| sum.wrapping_add(count))
    }

    /// Sets the count of the thread whose own queue is `own`. Where its
    /// queue shows the cursor then, that ends the queue's `recentred`, and
    /// only SetCursorPos calls made after it hides the cursor again count.
    pub(super) fn set_cursor_count(&mut self, own: u32, count: i32) {
        if count == 0 {
            self.cursor_counts.remove(&own);
        } else {
            self.cursor_counts.insert(own, count);
        }
        let queue = self.group_key(own);
        if self.cursor_count(queue) >= 0 {
            self.forget_recentring(queue);
        }
    }

    pub(crate) fn forget_cursor_count(&mut self, own: u32) {
        self.set_cursor_count(own, 0);
    }

    fn forget_recentring(&mut self, queue: u32) {
        if self.recentred.is_some_and(|r| r.queue == queue) {
            self.recentred = None;
        }
    }

    pub(super) fn forget_win16_queue(&mut self, pid: u32) {
        if self.win16 == pid {
            self.forget_cursor_count(WIN16_QUEUE);
            self.queues.retain(|a| a.queue != WIN16_QUEUE);
            // The threads joined to it get their own queues back.
            self.attached
                .retain(|a| a.0 != WIN16_QUEUE && a.1 != WIN16_QUEUE);
            if self.foreground == WIN16_QUEUE {
                self.foreground = 0;
            }
        }
    }

    pub fn key(&self, vk: usize) -> u8 {
        self.keys.get(vk).copied().unwrap_or(0)
    }

    fn async_down(&self, vk: usize) -> bool {
        self.async_keys.get(vk).is_some_and(|&k| k & 0x80 != 0)
    }

    fn set_key(&mut self, vk: usize, down: bool) {
        if self.keys.len() < 256 {
            self.keys.resize(256, 0);
        }
        let k = &mut self.keys[vk & 0xFF];
        if down {
            if *k & 0x80 == 0 {
                *k ^= 1;
            }
            *k |= 0x80;
        } else {
            *k &= !0x80;
        }
    }

    fn set_async(&mut self, vk: usize, down: bool) {
        if self.async_keys.len() < 256 {
            self.async_keys.resize(256, 0);
        }
        let k = &mut self.async_keys[vk & 0xFF];
        if down {
            *k |= 0x81;
        } else {
            *k &= !0x80;
        }
    }
}

/// The caret.
#[derive(Clone, Debug, Default)]
pub struct Caret {
    pub hwnd: u32,
    pub bitmap: u32,
    pub width: i32,
    pub height: i32,
    pub pos: (i32, i32),
    /// HideCaret's count: it shows at 0.
    pub hidden: i32,
    /// Whether it is drawn now.
    pub on: bool,
    /// The blinking has it out of view: ShowCaret doesn't draw it, and the
    /// next blink does.
    pub dark: Since<CARET_BLINK_SAVED, bool>,
    /// The milliseconds between blinks that SetCaretBlinkTime gave, the
    /// whole system's. Without a call they are `BLINK_TIME`.
    pub blink: Since<CARET_BLINK_SAVED, Option<u32>>,
}

impl Caret {
    /// There is no caret any more. GetCaretPos goes on giving its place,
    /// as on Windows 98 SE (fixtures/probe-scrollbar-caret).
    pub fn go(&mut self) {
        *self = Self {
            pos: self.pos,
            blink: self.blink.clone(),
            ..Self::default()
        };
    }
}

/// The clipboard.
#[derive(Clone, Debug, Default)]
pub struct Clipboard {
    /// The thread that opened it and the window it gave, if it is open.
    pub open_tid: u32,
    pub open_hwnd: u32,
    pub owner: u32,
    /// The formats and their data's handles, in the order they came.
    pub formats: Vec<(u32, u32)>,
    text: crate::savestate::Since<CLIPBOARD_TEXT_SAVED, Vec<ClipboardText>>,
    text_copies: crate::savestate::Since<CLIPBOARD_TEXT_SAVED, Vec<(u32, u32)>>,
}

/// The W32 version that keeps text and its clipboard-owned handles.
const CLIPBOARD_TEXT_SAVED: u16 = 262;

#[derive(Clone, Debug, Default)]
struct ClipboardText {
    format: u32,
    bytes: Vec<u8>,
    convert_win32: bool,
    win16: u16,
    derived_from_text: bool,
}

/// The desktop came on the screen: the cursor is where the mouse is now.
/// `ensure_desktop` has warped the mouse to USER's cursor, unless a
/// DirectDraw mode owns the display, which keeps the host's pointer where
/// it is.
pub fn desktop_started(cpu: &mut Cpu) {
    let (x, y) = (cpu.bus.mouse.x, cpu.bus.mouse.y);
    let mouse = &cpu.bus.mouse;
    let (buttons, presses, releases) = (mouse.buttons, mouse.press_count, mouse.release_count);
    let held = cpu.bus.kbd.held_keys();
    let input = &mut user(cpu).input;
    input.cursor = (x, y);
    input.device_pos = (x, y);
    input.buttons = buttons;
    input.presses = presses;
    input.releases = releases;
    input.held = held;
    super::saver::desktop_started(cpu);
}

// The devices.

/// The virtual key of the key with scan code `scan` (E0 first when
/// `extended`), with Num Lock on or off.
fn vk_of(scan: u8, extended: bool, num_lock: bool) -> usize {
    const MAIN: [u8; 0x59] = [
        0, 0x1B, b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'0', 0xBD, 0xBB, 0x08,
        0x09, b'Q', b'W', b'E', b'R', b'T', b'Y', b'U', b'I', b'O', b'P', 0xDB, 0xDD, 0x0D, 0x11,
        b'A', b'S', b'D', b'F', b'G', b'H', b'J', b'K', b'L', 0xBA, 0xDE, 0xC0, 0x10, 0xDC, b'Z',
        b'X', b'C', b'V', b'B', b'N', b'M', 0xBC, 0xBE, 0xBF, 0x10, 0x6A, 0x12, 0x20, 0x14, 0x70,
        0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x90, 0x91, 0x24, 0x26, 0x21, 0x6D,
        0x25, 0x0C, 0x27, 0x6B, 0x23, 0x28, 0x22, 0x2D, 0x2E, 0, 0, 0xE2, 0x7A, 0x7B,
    ];
    if extended {
        return match scan {
            0x1C => 0x0D,
            0x1D => 0x11,
            0x35 => 0x6F,
            0x38 => 0x12,
            0x5B => 0x5B,
            0x5C => 0x5C,
            0x5D => 0x5D,
            0x47..=0x53 => MAIN[scan as usize] as usize,
            _ => 0,
        };
    }
    if num_lock {
        let pad = match scan {
            0x47 => 0x67,
            0x48 => 0x68,
            0x49 => 0x69,
            0x4B => 0x64,
            0x4C => 0x65,
            0x4D => 0x66,
            0x4F => 0x61,
            0x50 => 0x62,
            0x51 => 0x63,
            0x52 => 0x60,
            0x53 => 0x6E,
            _ => 0,
        };
        if pad != 0 {
            return pad;
        }
    }
    MAIN.get(scan as usize).copied().unwrap_or(0) as usize
}

/// The scan code of the virtual key `vk`, and whether it is extended.
fn scan_of(vk: usize) -> (u8, bool) {
    for extended in [false, true] {
        for scan in 1..0x59u8 {
            if vk_of(scan, extended, false) == vk || vk_of(scan, extended, true) == vk {
                return (scan, extended);
            }
        }
    }
    (0, false)
}

/// The left and right keys of Shift, Ctrl and Alt.
fn sided(vk: usize, scan: u8, extended: bool) -> Option<usize> {
    match vk {
        VK_SHIFT => Some(if scan == 0x36 { 0xA1 } else { 0xA0 }),
        VK_CONTROL => Some(if extended { 0xA3 } else { 0xA2 }),
        VK_MENU => Some(if extended { 0xA5 } else { 0xA4 }),
        _ => None,
    }
}

/// The character of `vk` with the shift state of `keys`, as ToAscii
/// makes it on the US keyboard.
fn char_of(vk: usize, keys: &dyn Fn(usize) -> u8) -> Option<u8> {
    let down = |v: usize| keys(v) & 0x80 != 0;
    let shift = down(VK_SHIFT);
    let ctrl = down(VK_CONTROL);
    let alt = down(VK_MENU);
    let caps = keys(VK_CAPITAL) & 1 != 0;
    if ctrl && alt {
        return None;
    }
    let c = match vk {
        0x41..=0x5A => {
            let upper = shift != caps;
            if ctrl {
                return Some(vk as u8 - 0x40);
            }
            if upper { vk as u8 } else { vk as u8 + 0x20 }
        }
        0x30..=0x39 => {
            if shift {
                b")!@#$%^&*("[vk - 0x30]
            } else {
                vk as u8
            }
        }
        0x60..=0x69 => b'0' + (vk - 0x60) as u8,
        0x6A => b'*',
        0x6B => b'+',
        0x6D => b'-',
        0x6E => b'.',
        0x6F => b'/',
        0x20 => b' ',
        0x0D => b'\r',
        0x08 => 0x08,
        0x09 => b'\t',
        0x1B => 0x1B,
        _ => {
            let (plain, shifted, control) = match vk {
                0xBA => (b';', b':', 0),
                0xBB => (b'=', b'+', 0),
                0xBC => (b',', b'<', 0),
                0xBD => (b'-', b'_', 0),
                0xBE => (b'.', b'>', 0),
                0xBF => (b'/', b'?', 0),
                0xC0 => (b'`', b'~', 0),
                0xDB => (b'[', b'{', 0x1B),
                0xDC => (b'\\', b'|', 0x1C),
                0xDD => (b']', b'}', 0x1D),
                0xDE => (b'\'', b'"', 0),
                _ => return None,
            };
            if ctrl {
                return (control != 0).then_some(control);
            }
            if shift { shifted } else { plain }
        }
    };
    if ctrl && !matches!(vk, 0x0D | 0x08 | 0x1B) {
        return None;
    }
    Some(c)
}

/// Read the keyboard and the mouse: what they did since they were last
/// read goes to the queues. DirectInput gets the keys that went down and
/// up, also while the desktop isn't on the screen, when USER takes none.
///
/// It runs when time passes (thread::wake) and whenever the program
/// looks at its input: when it takes or peeks at a message, asks what
/// its queue has or waits for it, and gets or sets the cursor or the
/// asynchronous keys. Windows' own input thread puts the devices' input
/// in the queues as it comes, so the program sees a move or a key before
/// it next asks, not only after the next interrupt.
pub fn poll(cpu: &mut Cpu) {
    let desktop = cpu.bus.win32.user.desktop;
    let acquired = crate::win32::dinput::mouse_acquired(cpu);
    let taken = acquired == Some(true);
    if steers_with_mouse(cpu, acquired) {
        let now = cpu.bus.clock.now_ns();
        cpu.bus.mouse.note_steering(now);
    } else if cpu.bus.mouse.steered.is_some() && display_cursor_count(&cpu.bus.win32) >= 0 {
        // The cursor shows again, where the program left it, and the mouse
        // as a joystick is at once where the player sees it. Without this
        // the stick would stay pushed for the rest of the note's second,
        // then jump there though nobody moved the mouse: Jane's F-15
        // leaves its mouse view with the cursor in the middle.
        cpu.bus.mouse.steered = None;
    }
    if super::hook::playing(cpu) {
        absorb_devices(cpu, desktop);
        return;
    }
    let devices = |input: &Input| (input.held, input.device_pos, input.presses, input.releases);
    let before = devices(&user(cpu).input);
    if desktop {
        poll_mouse(cpu, taken);
    }
    let pressed = poll_keyboard(cpu, desktop);
    // Any input puts the screen saver off.
    if pressed || devices(&user(cpu).input) != before {
        super::saver::input(cpu);
    }
}

/// While a journal playback hook is set, the keyboard and the mouse give
/// no messages: Microsoft's JournalPlaybackProc says that regular mouse
/// and keyboard input is disabled while one is installed. Their input is
/// read and thrown away, the BIOS's keystrokes with it, so none of it
/// comes out once the hook goes. The keys and the cursor are what the
/// hook's events made them.
fn absorb_devices(cpu: &mut Cpu, desktop: bool) {
    let held = cpu.bus.kbd.held_keys();
    let _ = cpu.bus.kbd.take_pressed();
    if desktop {
        crate::win32::dos(cpu, |cpu| {
            while crate::keyboard::take_keystroke(&mut cpu.bus).is_some() {}
        });
    }
    let mouse = &cpu.bus.mouse;
    let (pos, presses, releases) = ((mouse.x, mouse.y), mouse.press_count, mouse.release_count);
    let input = &mut user(cpu).input;
    input.held = held;
    input.device_pos = pos;
    input.presses = presses;
    input.releases = releases;
}

/// A journal playback hook's event (EVENTMSG's message, paramL and
/// paramH) as the devices would give it. A key's paramL has its virtual
/// key in the low byte and its scan code in the high byte, and bit 15 of
/// paramH says it is an extended key; the message has the scan code and
/// that bit in its lParam, as a key typed on the keyboard has, and a
/// repeat count of 1. A mouse event's paramL and paramH are the point on
/// the screen: the cursor goes there, and a button's message comes
/// without a WM_MOUSEMOVE before it. So Windows 98 SE plays them
/// (fixtures/probe-journal-playback). Other events are left out.
pub fn play_event(cpu: &mut Cpu, message: u32, param_l: u32, param_h: u32) {
    match message {
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            let (vk, scan) = (param_l & 0xFF, param_l >> 8 & 0xFF);
            let extended = param_h & 0x8000 != 0;
            let up = matches!(message, WM_KEYUP | WM_SYSKEYUP);
            let flags = extended as u32 | (up as u32) << 1;
            keybd_event(cpu, &[vk, scan, flags, 0]);
        }
        // From WM_MOUSEMOVE to WM_MBUTTONUP.
        WM_MOUSEMOVE..=0x0208 => {
            let screen = screen_size(cpu);
            let (x, y) = (param_l as u16 as i16 as i32, param_h as u16 as i16 as i32);
            let input = &mut user(cpu).input;
            input.cursor = clipped(input, screen, x, y);
            match message - WM_MOUSEMOVE {
                0 => mouse_event_at(cpu, WM_MOUSEMOVE, 0),
                // WM_LBUTTONDOWN and the rest, three apart a button.
                n @ (1 | 2 | 4 | 5 | 7 | 8) => button_event(cpu, (n as usize - 1) / 3, n % 3 == 1),
                _ => {}
            }
            crate::win32::thread::wake(cpu);
        }
        _ => {}
    }
}

/// What reading the devices (`poll`) may change, compared before and
/// after a look at the queue that is to have changed nothing, as an idle
/// proof's PeekMessage (message.rs). None when a key went down, which a
/// read takes from the keyboard whatever comes of it.
///
/// A program steering with the mouse doesn't count: the read notes it
/// (`MouseState::note_steering`), but only for the host's capture of the
/// mouse, which the program never sees, and for the mouse as a joystick
/// (`MouseState::stick_position`), which a note leaves where it is. The
/// reads at every interrupt (`thread::wake`) note it again after the
/// passes skipped, which end by the next timer event, long before the
/// note's second runs out.
#[derive(PartialEq)]
pub struct Seen {
    cursor: (i32, i32),
    device_pos: (i32, i32),
    held: [u64; 8],
    buttons: u8,
    presses: [u16; 3],
    releases: [u16; 3],
}

pub fn seen(cpu: &mut Cpu) -> Option<Seen> {
    if cpu.bus.kbd.has_pressed() {
        return None;
    }
    let input = &user(cpu).input;
    Some(Seen {
        cursor: input.cursor,
        device_pos: input.device_pos,
        held: input.held,
        buttons: input.buttons,
        presses: input.presses,
        releases: input.releases,
    })
}

/// Whether the program steers with the mouse's motion: DirectInput has
/// the mouse exclusively (`acquired` is Some(true)), or it hid the cursor
/// and has a capture that takes the mouse wherever it is
/// (`captures_mouse`), as games do that put the cursor back in the middle
/// after each move (Unreal), or it hid the cursor and reads the mouse
/// through DirectInput without taking it (Adrenix), or it hid the cursor
/// and keeps putting it back with SetCursorPos without a capture
/// (`Recentring`), as the program in the foreground or on the full screen
/// (Dungeon Siege, which reads GetCursorPos and sets it back to the
/// middle). The host's mouse then moves the emulated one by its motion
/// (`MouseState::note_steering`); where the host's pointer is on the
/// picture means nothing to such a program. A background queue's capture
/// takes only the clicks on its own windows, so the pointer's place
/// counts again.
fn steers_with_mouse(cpu: &mut Cpu, acquired: Option<bool>) -> bool {
    let win32 = &cpu.bus.win32;
    let state = &win32.user;
    let input = &state.input;
    match acquired {
        Some(true) => true,
        Some(false) => input.cursor_count(fullscreen_cursor_queue(win32)) < 0,
        None => {
            let capture = input.capture;
            let recentred = input.recentred;
            capture != 0
                && state.is_window(capture)
                && captures_mouse(state, capture)
                && input.cursor_count(state.window_queue(capture)) < 0
                || recentred.is_some_and(|r| {
                    r.again
                        && input.cursor_count(r.queue) < 0
                        && (r.queue == input.foreground
                            || r.queue == fullscreen_cursor_queue(win32))
                })
        }
    }
}

/// Read the keyboard: whether a key went down since the last read.
fn poll_keyboard(cpu: &mut Cpu, desktop: bool) -> bool {
    let held = cpu.bus.kbd.held_keys();
    let (pressed, struck) = cpu.bus.kbd.take_pressed();
    let any_pressed = pressed.iter().any(|&p| p != 0);
    let before = user(cpu).input.held;
    let mut events = Vec::new();
    // It runs at each wake of the threads and each message the program
    // looks for, many thousand times a second: most often no key
    // changed, and only the bits that did are visited.
    for (w, (&now, &was)) in held.iter().zip(&before).enumerate() {
        let mut changed = now ^ was;
        while changed != 0 {
            let bit = changed.trailing_zeros() as usize;
            changed &= changed - 1;
            events.push((w * 64 + bit, now >> bit & 1 != 0));
        }
    }
    user(cpu).input.held = held;
    for &(id, down) in &events {
        crate::win32::dinput::key(cpu, id as u8 & 0x7F, id >= 256, down);
    }
    if !desktop {
        // A key that went down and up again since the last read: USER
        // leaves the BIOS's keystrokes to the console, so the keyboard's
        // own record of it tells DirectInput.
        for (w, &went_down) in pressed.iter().enumerate() {
            let mut tapped = went_down & !(before[w] | held[w]);
            while tapped != 0 {
                let id = w * 64 + tapped.trailing_zeros() as usize;
                tapped &= tapped - 1;
                crate::win32::dinput::key(cpu, id as u8 & 0x7F, id >= 256, true);
                crate::win32::dinput::key(cpu, id as u8 & 0x7F, id >= 256, false);
            }
        }
        return any_pressed;
    }
    // The keystrokes the BIOS got: each is taken, so the buffer doesn't
    // fill.
    let strokes = crate::win32::dos(cpu, |cpu| {
        let mut keys = Vec::new();
        while keys.len() < 64
            && let Some(key) = crate::keyboard::take_keystroke(&mut cpu.bus)
        {
            keys.push(key);
        }
        keys
    });
    let has = |keys: &[u64; 8], id: usize| keys[id / 64] >> (id % 64) & 1 != 0;
    // The key of each keystroke. A grey key's keystroke can have 0 for its
    // character where E0h would say which key it was: the extended key of
    // the scan code, when that one went down since the last read (a repeat
    // counts), was held at it or is held now, and the other key of the
    // scan code is none of those. Each keystroke was typed since the last
    // read, so its key is one of those, even when it is up again now: a
    // grey arrow repeated and then let go, as happens when the cursor
    // goes back and forth, is still the grey arrow, not the keypad's key,
    // which types a digit with Num Lock on. A key held now counts for a
    // state loaded since the key went down, which forgets `pressed`.
    let known = |id: usize| has(&pressed, id) || has(&before, id) || has(&held, id);
    let ids: Vec<usize> = strokes
        .iter()
        .filter_map(|&key| {
            let scan = (key >> 8) as u8;
            if scan == 0 || scan > 0x58 {
                return None;
            }
            let id = scan as usize | ((key & 0xFF == 0xE0) as usize) << 8;
            let grey = key & 0xFF == 0 && !known(id) && known(id | 0x100);
            Some(if grey { id | 0x100 } else { id })
        })
        .collect();
    // The keystrokes of a key that was held at the last read are its
    // repeats, which came while it was down: before its release, when
    // this read finds it up. A key that was let go and went down again
    // since (`struck`) has its last keystroke from that new press, as a
    // repeat comes only after the typematic delay.
    let mut repeats = Vec::new();
    let mut others = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let new_press = has(&struck, id) && !ids[i + 1..].contains(&id);
        if has(&before, id) && !new_press {
            repeats.push(id);
        } else {
            others.push(id);
        }
    }
    for id in repeats {
        key_event(cpu, id as u8 & 0x7F, id >= 256, true, true);
    }
    let mut fresh: Vec<usize> = events.iter().filter(|e| e.1).map(|e| e.0).collect();
    for &(id, down) in &events {
        key_event(cpu, id as u8 & 0x7F, id >= 256, down, false);
    }
    for id in others {
        let scan = id as u8 & 0x7F;
        if let Some(i) = fresh.iter().position(|&f| f == id) {
            fresh.remove(i);
        } else if has(&held, id) && has(&before, id) {
            // Held at the last read and now, and let go and down again
            // between.
            crate::win32::dinput::key(cpu, scan, id >= 256, false);
            crate::win32::dinput::key(cpu, scan, id >= 256, true);
            key_event(cpu, scan, id >= 256, false, false);
            key_event(cpu, scan, id >= 256, true, false);
        } else if has(&held, id) {
            key_event(cpu, scan, id >= 256, true, true);
        } else {
            // Down and up again since the keyboard was last read.
            crate::win32::dinput::key(cpu, scan, id >= 256, true);
            crate::win32::dinput::key(cpu, scan, id >= 256, false);
            key_event(cpu, scan, id >= 256, true, false);
            key_event(cpu, scan, id >= 256, false, false);
        }
    }
    any_pressed
}

/// The key `vk` (and `side`, its left or right one) goes down or up:
/// the message and lParam for it. With Alt held and Ctrl not, keys are
/// WM_SYSKEYDOWN; Alt's own release is WM_SYSKEYUP only when no other
/// key went down since it did. For F10 every key message is a system
/// one. A key that the thread reads with no focus is one too, which the
/// read decides (message::key_target). Bit 30 is `was_down`.
fn key_message(
    input: &mut Input,
    vk: usize,
    side: Option<usize>,
    scan: u8,
    extended: bool,
    down: bool,
    was_down: bool,
) -> (u32, u32) {
    let mut sys = vk == VK_F10;
    if down {
        input.set_async(vk, true);
        if input.async_down(VK_MENU) && !input.async_down(VK_CONTROL) {
            sys = true;
            input.sys_key = vk;
        }
    } else {
        if input.async_down(VK_MENU)
            && (vk == VK_MENU || vk == VK_CONTROL || !input.async_down(VK_CONTROL))
        {
            sys |= input.sys_key == VK_MENU || vk != VK_MENU;
            input.sys_key = 0;
        }
        input.set_async(vk, false);
    }
    if let Some(side) = side {
        input.set_async(side, down);
    }
    let message = match (down, sys) {
        (true, false) => WM_KEYDOWN,
        (false, false) => WM_KEYUP,
        (true, true) => WM_SYSKEYDOWN,
        (false, true) => WM_SYSKEYUP,
    };
    let lparam = 1
        | (scan as u32) << 16
        | (extended as u32) << 24
        | (input.async_down(VK_MENU) as u32) << 29
        | (was_down as u32) << 30
        | (!down as u32) << 31;
    (message, lparam)
}

/// A key of the keyboard went down or up: the message for the window
/// that gets the keyboard. Num Lock's key (45h without E0h) has the
/// extended bit in its message, as Windows gives it: Microsoft's
/// "Keystroke Message Flags" lists NUM LOCK among the extended keys, and
/// Windows 98 SE's GetKeyNameTextA names 45h "Num Lock" only with the bit
/// and "Pause" without it (fixtures/probe-hotkey-control).
fn key_event(cpu: &mut Cpu, scan: u8, extended: bool, down: bool, repeat: bool) {
    let flagged = extended || scan == 0x45;
    // A key let go was down before, also one held since before the desktop
    // came, whose press USER didn't get.
    post_key(cpu, scan, extended, flagged, down, Some(repeat || !down));
}

/// Whether the key `vk` is down for the thread that gets the keyboard,
/// once it has read the key messages in its queue: bit 30 of
/// keybd_event's messages on Windows 98 SE. A press that came while
/// EnableHardwareInput had the devices disabled doesn't count, nor does
/// such a release (fixtures/probe-win16-user-31).
fn down_after_queue(state: &State, tid: u32, vk: usize) -> bool {
    let key = |m: &&Msg| {
        matches!(m.message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP)
            && m.wparam as usize == vk
    };
    let queued = state.queue(tid).and_then(|q| q.input.iter().rev().find(key));
    match queued {
        Some(m) => matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN),
        None => state.input.key(vk) & 0x80 != 0,
    }
}

/// The key `scan` (E0h first when `extended`) went down or up: the
/// message for the window that gets the keyboard, with `flagged` as its
/// extended bit. `held` is whether the keyboard has it down already or
/// lets it go, None for keybd_event's key (`down_after_queue`).
fn post_key(
    cpu: &mut Cpu,
    scan: u8,
    extended: bool,
    flagged: bool,
    down: bool,
    held: Option<bool>,
) {
    let num_lock = crate::keyboard::lock_lights(&cpu.bus) & 2 != 0;
    let vk = vk_of(scan, extended, num_lock);
    if vk == 0 {
        return;
    }
    let time = message::now_ms(cpu);
    let state = user(cpu);
    let side = sided(vk, scan, extended);
    let a = state.activation(state.input.foreground);
    let target = if a.focus != 0 { a.focus } else { a.active };
    let tid = state.window(target).map_or(0, |w| w.tid);
    let was_down = match held {
        Some(held) => held || state.input.async_down(vk),
        None => down_after_queue(state, tid, vk),
    };
    let input = &mut state.input;
    let (message, lparam) = key_message(input, vk, side, scan, flagged, down, was_down);
    let cursor = state.input.cursor;
    let Some(tid) = state.window(target).map(|w| w.tid) else {
        if target == 0 && held.is_some() && !devices_disabled(cpu) {
            crate::win16::flat::desktop_key(cpu, vk as u32, lparam);
        }
        return;
    };
    let msg = Msg {
        hwnd: target,
        message,
        wparam: vk as u32,
        lparam,
        time,
        x: cursor.0,
        y: cursor.1,
        ..Msg::default()
    };
    queue_input(cpu, tid, msg, QS_KEY);
}

/// The devices' message `msg` goes to the thread `tid`'s queue. One for a
/// DirectShow film that covers the screen goes to the film's message
/// drain at once: on Windows the film's window has a thread of its own,
/// which passes it on also while the program takes only its own window's
/// messages, or none. That thread shares its input state with the
/// program's while the film's window has an owner, so GetKeyState follows
/// only then (cases S and T of fixtures/probe-dshow-full-screen).
///
/// A key gives none while the devices are disabled (`devices_disabled`).
fn queue_input(cpu: &mut Cpu, tid: u32, msg: Msg, bit: u32) {
    if bit == QS_KEY && devices_disabled(cpu) {
        return;
    }
    if let Some((drain, shared)) = crate::win32::dshow::graph::covering_drain(cpu, msg.hwnd) {
        // The film's process took the key or button press: a new program
        // loses its permission to come in front. That is inferred from
        // other windows' input (`push_input`, message::input_taken), and
        // wasn't probed over a film.
        if message::is_input(msg.message) {
            let pid = user(cpu).window(msg.hwnd).map_or(0, |w| w.pid);
            let input = &mut user(cpu).input;
            input.launched.clear();
            input.last_input = pid;
        }
        if shared {
            message_taken(user(cpu), &msg);
        }
        // The film's window hides the pointer again as the mouse moves,
        // when the program had set a cursor (case AJ).
        if msg.message == WM_MOUSEMOVE {
            super::cursor::set(cpu, 0);
        }
        message::post_message(cpu, &[drain, msg.message, msg.wparam, msg.lparam]);
        // The film's thread translates its keys, so the drain gets the
        // character too.
        if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
            let input = &user(cpu).input;
            let mut keys = input.keys.clone();
            if !shared {
                // The keys that are down, which the program's own state
                // doesn't follow, with that state's locks.
                keys.resize(256, 0);
                for (key, now) in keys.iter_mut().zip(&input.async_keys) {
                    *key = *key & 1 | now & 0x80;
                }
            }
            post_character(cpu, Msg { hwnd: drain, ..msg }, &keys);
        }
        return;
    }
    let state = user(cpu);
    if state.input.extra != 0 {
        let extra = (message::extra_key(&msg), state.input.extra);
        let extras = &mut *state.queue_mut(tid).extras;
        // Those of messages that no read returned go in time.
        if extras.len() == 64 {
            extras.remove(0);
        }
        extras.push(extra);
    }
    push_input(state, tid, msg, bit);
}

fn push_input(state: &mut State, tid: u32, msg: Msg, bit: u32) {
    // A key or button press ends a new program's permission before
    // even a peek at the message, unlike the last recipient's rights
    // (message::input_taken). See cases 0 to 9, U, K and Y in
    // fixtures/probe-ddraw-launcher.
    if message::is_input(msg.message) {
        state.input.launched.clear();
    }
    let q = state.queue_mut(tid);
    // A move after a move of the same window replaces it.
    if (msg.message == WM_MOUSEMOVE || msg.message == WM_NCMOUSEMOVE)
        && let Some(last) = q.input.back_mut()
        && last.message == msg.message
        && last.hwnd == msg.hwnd
    {
        *last = msg;
        q.changed |= bit;
        return;
    }
    q.input.push_back(msg);
    q.changed |= bit;
}

/// Read the mouse; `taken` when DirectInput has it exclusively.
fn poll_mouse(cpu: &mut Cpu, taken: bool) {
    let mouse = &cpu.bus.mouse;
    let (x, y) = (mouse.x, mouse.y);
    let (presses, releases, buttons) = (mouse.press_count, mouse.release_count, mouse.buttons);
    if taken {
        // DirectInput has the mouse exclusively: the cursor stays and no
        // window gets its messages.
        let input = &mut user(cpu).input;
        input.device_pos = (x, y);
        input.presses = presses;
        input.releases = releases;
        input.buttons = buttons;
        return;
    }
    if devices_disabled(cpu) {
        // The mouse is read and thrown away: the cursor stays, and
        // GetAsyncKeyState has the buttons as they were.
        let input = &mut user(cpu).input;
        input.device_pos = (x, y);
        input.presses = presses;
        input.releases = releases;
        input.buttons = buttons;
        return;
    }
    let screen = screen_size(cpu);
    let input = &mut user(cpu).input;
    if (x, y) != input.device_pos {
        input.device_pos = (x, y);
        input.cursor = clipped(input, screen, x, y);
        mouse_event_at(cpu, WM_MOUSEMOVE, 0);
    }
    for b in 0..3 {
        let input = &mut user(cpu).input;
        let mut down_count = presses[b].wrapping_sub(input.presses[b]);
        let mut up_count = releases[b].wrapping_sub(input.releases[b]);
        input.presses[b] = presses[b];
        input.releases[b] = releases[b];
        let mut down = input.buttons & 1 << b != 0;
        while down_count > 0 || up_count > 0 {
            if !down && down_count > 0 {
                down_count -= 1;
                down = true;
            } else if down && up_count > 0 {
                up_count -= 1;
                down = false;
            } else {
                break;
            }
            button_event(cpu, b, down);
        }
    }
}

/// Win16's EnableHardwareInput(enable): the value it was given before, 1
/// at first. With 0, no key and nothing the mouse does gives a message
/// or moves the cursor, whatever program it is for, until a call enables
/// them again, also after the program that disabled them ended. What
/// came meanwhile is lost. Windows 98 SE does so
/// (fixtures/probe-win16-user-31). The next session starts with them
/// enabled (`release_session`).
pub fn enable_hardware_input(cpu: &mut Cpu, enable: u16) -> u16 {
    super::init(cpu);
    // What the devices did before the call still counts as it did then.
    poll(cpu);
    let old = user(cpu).input.hardware_input.replace(enable).unwrap_or(1);
    if old == 0 && enable != 0 {
        // The mouse moves on from where the cursor stayed.
        let (x, y) = user(cpu).input.cursor;
        cpu.bus.mouse.warp(x, y);
        user(cpu).input.device_pos = (cpu.bus.mouse.x, cpu.bus.mouse.y);
    }
    old
}

/// Whether EnableHardwareInput has the keyboard and the mouse disabled.
/// The events of a journal playback hook, which come through the same
/// functions, don't come from them.
fn devices_disabled(cpu: &Cpu) -> bool {
    *cpu.bus.win32.user.input.hardware_input == Some(0) && !super::hook::playing(cpu)
}

/// The cursor at (`x`, `y`), kept on the screen of size `(w, h)`, then in
/// ClipCursor's rectangle: past its left and top first, then before its
/// right and bottom. So a rectangle off the screen takes the cursor there,
/// and an empty one puts it a pixel to the left of it and above, as on
/// Windows 98 SE (fixtures/probe-win16-user-31).
fn clipped(input: &Input, (w, h): (i32, i32), x: i32, y: i32) -> (i32, i32) {
    let r = input.clip.unwrap_or(Rect::new(0, 0, w, h));
    (
        x.min(w - 1).max(0).max(r.left).min(r.right - 1),
        y.min(h - 1).max(0).max(r.top).min(r.bottom - 1),
    )
}

/// The display's mode changed (`sysparams::display_changed`): the cursor
/// stays on the new screen, ClipCursor's rectangle goes, and on the
/// desktop the mouse moves over all of the screen. Windows frees the
/// cursor on every mode change, whether ChangeDisplaySettings or
/// DirectDraw's SetDisplayMode made it (ReactOS's
/// UserChangeDisplaySettings calls UserClipCursor(NULL), and Wine's
/// display_mode_changed, which NtUserChangeDisplaySettings calls,
/// NtUserClipCursor(NULL)), so a program that confined the cursor to its
/// window at the desktop's size and then took a larger mode can move it
/// over the whole new screen (Zanzarah clips to its 640x480 window
/// before it sets 1024x768).
pub fn screen_changed(cpu: &mut Cpu) {
    let (w, h) = screen_size(cpu);
    if user(cpu).desktop {
        let mouse = &mut cpu.bus.mouse;
        (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (0, w - 1, 0, h - 1);
        let (x, y) = (mouse.x.min(w - 1), mouse.y.min(h - 1));
        if (x, y) != (mouse.x, mouse.y) {
            mouse.warp(x, y);
            let (x, y) = (mouse.x, mouse.y);
            user(cpu).input.device_pos = (x, y);
        }
    }
    let input = &mut user(cpu).input;
    input.clip = None;
    input.cursor = clipped(input, (w, h), input.cursor.0, input.cursor.1);
}

/// The mouse button `b` (left, right, middle) went down or up.
fn button_event(cpu: &mut Cpu, b: usize, down: bool) {
    let vk = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON][b];
    let input = &mut user(cpu).input;
    input.set_async(vk, down);
    if down {
        input.buttons |= 1 << b;
    } else {
        input.buttons &= !(1 << b);
    }
    // WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN and their ups.
    let message = WM_LBUTTONDOWN + 3 * b as u32 + !down as u32;
    mouse_event_at(cpu, message, b as u32);
}

/// The MK_ flags of the buttons and keys as the devices have them.
pub(super) fn mk_flags(input: &Input) -> u32 {
    mouse_flags(|vk| input.async_down(vk))
}

/// The MK_ flags of the thread's key state, GetKeyState's.
pub(super) fn queued_mouse_flags(input: &Input) -> u32 {
    mouse_flags(|vk| input.key(vk) & 0x80 != 0)
}

fn mouse_flags(down: impl Fn(usize) -> bool) -> u32 {
    let mut flags = 0;
    for (vk, mk) in [
        (VK_LBUTTON, MK_LBUTTON),
        (VK_RBUTTON, MK_RBUTTON),
        (VK_MBUTTON, MK_MBUTTON),
        (VK_SHIFT, MK_SHIFT),
        (VK_CONTROL, MK_CONTROL),
    ] {
        if down(vk) {
            flags |= mk;
        }
    }
    flags
}

/// The window under the cursor, for `window_moved`: 0 with no desktop.
pub fn under_cursor(state: &State) -> u32 {
    if !state.desktop {
        return 0;
    }
    let (x, y) = state.input.cursor;
    window::window_at(state, x, y)
}

/// SetWindowPos showed, hid, moved or resized `hwnd` (`changed`), and
/// `before` was the window under the cursor until then, 0 if the desktop
/// wasn't on the screen before `hwnd` showed. The window under the cursor
/// then gets a WM_MOUSEMOVE where the cursor is, when another window is
/// under it now, or when `hwnd` or a child of it is. Windows marks the
/// mouse moved for these changes (NT's SetWindowPos does, through
/// zzzSetFMouseMoved), and ReactOS's co_WinPosSetWindowPos inserts a move
/// when the cursor's window changed. A raise alone gives none, so two
/// windows that raise each other from their WM_MOUSEMOVE don't get moves
/// forever. A screen saver hides the cursor on the move, which otherwise
/// stays an arrow until the mouse moves, and since the cursor stays put,
/// the saver's next move is at the place it saw first and doesn't close
/// it. The message goes out as any mouse message does (`mouse_event_at`),
/// so a window holding the capture gets it in place of the window under
/// the cursor. A program that holds the mouse exclusively through
/// DirectInput gets no mouse messages (`poll_mouse`), so none here either.
pub fn window_moved(cpu: &mut Cpu, hwnd: u32, before: u32, changed: bool) {
    if !changed || !user(cpu).desktop || crate::win32::dinput::mouse_taken(cpu) {
        return;
    }
    let state = user(cpu);
    let now = under_cursor(state);
    if now != before || now == hwnd || state.is_descendant(hwnd, now) {
        mouse_event_at(cpu, WM_MOUSEMOVE, 0);
        // The window under the cursor can be another thread's, waiting
        // for a message: the wake paint::moved gave came before the move.
        crate::win32::thread::wake(cpu);
    }
}

/// Whether the capture window `capture` takes the mouse's messages
/// wherever the cursor is: only the foreground queue's capture does. A
/// window of a background queue that holds the capture gets them only
/// while the cursor is over it ("Only the foreground window can capture
/// mouse input", Microsoft's Mouse Input Overview), or over another
/// window of its queue, whose thread takes them for its capture window
/// (`mouse_event_at`). 3D Ultra Pinball: Thrillride keeps the capture on
/// its window while the Notepad it starts shows its readme, and Notepad,
/// in the foreground, takes its own clicks (#3241). With no foreground
/// queue the capture keeps the mouse.
fn captures_mouse(state: &State, capture: u32) -> bool {
    let foreground = state.input.foreground;
    foreground == 0 || state.window_queue(capture) == foreground
}

/// A mouse message (a client one) at the cursor, for the window that has
/// the capture or the one under the cursor.
fn mouse_event_at(cpu: &mut Cpu, message: u32, _button: u32) {
    if message == WM_MOUSEMOVE {
        super::track::mouse_moved(cpu);
    }
    let time = message::now_ms(cpu);
    let state = user(cpu);
    let (x, y) = state.input.cursor;
    let capture = state.input.capture;
    let held = capture != 0 && state.is_window(capture);
    let mut captured = held && captures_mouse(state, capture);
    let (hwnd, hit) = if captured {
        // The capture window gets the mouse's messages even where it, or
        // a window it is in, is disabled: Windows skips disabled windows
        // only when it looks for the window under the cursor. A button's
        // release then still reaches the window that took the capture
        // when it was pressed, after a modal dialog disabled its frame
        // in between, and it lets the capture go (Tribal Rage's view,
        // #1410).
        (capture, HTCLIENT)
    } else {
        let hwnd = if message == WM_MOUSEMOVE {
            window::window_at(state, x, y)
        } else {
            window::button_target(state, x, y)
        };
        if hwnd == DESKTOP || hwnd == 0 {
            return;
        }
        // Over a window of the queue that holds the capture, the queue's
        // thread takes the message for its capture window, as a client
        // message (`asks_hit_test`): a background queue's capture gets
        // the clicks on its own windows that way, and a class without
        // CS_DBLCLKS gets no double click from them.
        if held && state.window_queue(hwnd) == state.window_queue(capture) {
            captured = true;
            (capture, HTCLIENT)
        } else {
            if message != WM_MOUSEMOVE && takes_no_clicks(state, hwnd) {
                // Built-in shell restore: without an Explorer taskbar,
                // double-clicking a minimized disabled top-level window
                // that has an enabled owned popup (such as a modal
                // dialog hidden when the owner minimized) restores the
                // owner and reveals its dialog (#4293).
                if message == WM_LBUTTONDOWN
                    && state.window(hwnd).is_some_and(|w| {
                        !window::is_child_style(w.style)
                            && w.style & (WS_VISIBLE | WS_DISABLED | WS_MINIMIZE)
                                == WS_VISIBLE | WS_DISABLED | WS_MINIMIZE
                    })
                    && has_enabled_owned_popup(state, hwnd)
                {
                    restore_minimized_disabled_click(cpu, hwnd, time, x, y);
                }
                return;
            }
            (hwnd, hit_test(state, hwnd, x, y))
        }
    };
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let tid = w.tid;
    let dbl_class = super::class::style_of(state, hwnd) & 0x0008 != 0;
    let mut message = message;
    let client = hit == HTCLIENT;
    let is_down = message != WM_MOUSEMOVE && (message - WM_LBUTTONDOWN).is_multiple_of(3);
    // Without the capture, the thread that takes the click asks the
    // window which part of it the click is in, and only then is a double
    // click in the client area of a class without CS_DBLCLKS a second
    // press (`hit_tested`): the window can put it in a non-client part,
    // where every double click is one.
    if is_down {
        let [last_msg, last_hwnd, last_time, lx, ly] = state.input.last_click;
        let (lx, ly) = (lx as i32, ly as i32);
        let near = (x - lx).abs() <= metric(36) / 2 && (y - ly).abs() <= metric(37) / 2;
        if last_msg == message
            && last_hwnd == hwnd
            && time.wrapping_sub(last_time) <= DOUBLE_CLICK_MS
            && near
            && (dbl_class || !client || !captured)
        {
            message += 2;
            state.input.last_click = [0; 5];
        } else {
            state.input.last_click = [message, hwnd, time, x as u32, y as u32];
        }
    }
    let (wparam, lparam, message) = if client {
        let (cx, cy) = state.client_origin(hwnd);
        (
            mk_flags(&state.input),
            super::make_long(x - cx, y - cy),
            message,
        )
    } else {
        (
            hit,
            super::make_long(x, y),
            message - WM_MOUSEMOVE + WM_NCMOUSEMOVE,
        )
    };
    let bit = if message == WM_MOUSEMOVE || message == WM_NCMOUSEMOVE {
        QS_MOUSEMOVE
    } else {
        QS_MOUSEBUTTON
    };
    let msg = Msg {
        hwnd,
        message,
        wparam,
        lparam,
        time,
        x,
        y,
        ..Msg::default()
    };
    queue_input(cpu, tid, msg, bit);
}

/// What part of `hwnd` the screen point (`x`, `y`) is in, as
/// DefWindowProcA's WM_NCHITTEST has it.
pub fn hit_test(state: &State, hwnd: u32, x: i32, y: i32) -> u32 {
    let Some(w) = state.window(hwnd) else {
        return HTNOWHERE;
    };
    let mut r = state.screen_rect(hwnd);
    if !r.contains(x, y) {
        return HTNOWHERE;
    }
    let (style, ex) = (w.style, w.ex_style);
    if style & WS_MINIMIZE != 0 {
        // Windows 98 hit-tests a minimized window as its caption, buttons
        // and all, inside a 4-pixel frame whatever the window's own frame;
        // the frame is the caption (fixtures/probe-minimized, which shows
        // the right edge's 4 pixels; the other edges are taken to match).
        // Yoda Stories' Hide Me! leaves its window minimized for its
        // restore button to bring back (#3102).
        let inner = r.inflate(-metric(32), -metric(33));
        if !inner.contains(x, y) {
            return HTCAPTION;
        }
        return caption_hit(style, ex, inner, x);
    }
    if state.screen_client(hwnd).contains(x, y) {
        return HTCLIENT;
    }
    let m = metric;
    if window::has_thick_frame(style, ex) {
        let inner = r.inflate(-m(32), -m(33));
        if !inner.contains(x, y) {
            let corner = m(4);
            let left = x < r.left + corner;
            let right = x >= r.right - corner;
            let top = y < r.top + corner;
            let bottom = y >= r.bottom - corner;
            if y < inner.top {
                return if left {
                    HTTOPLEFT
                } else if right {
                    HTTOPRIGHT
                } else {
                    HTTOP
                };
            }
            if y >= inner.bottom {
                return if left {
                    HTBOTTOMLEFT
                } else if right {
                    HTBOTTOMRIGHT
                } else {
                    HTBOTTOM
                };
            }
            if x < inner.left {
                return if top {
                    HTTOPLEFT
                } else if bottom {
                    HTBOTTOMLEFT
                } else {
                    HTLEFT
                };
            }
            return if top {
                HTTOPRIGHT
            } else if bottom {
                HTBOTTOMRIGHT
            } else {
                HTRIGHT
            };
        }
        r = inner;
    } else if window::has_dlg_frame(style, ex) {
        let inner = r.inflate(-m(7), -m(8));
        if !inner.contains(x, y) {
            return HTBORDER;
        }
        r = inner;
    } else if window::has_thin_frame(style) {
        let inner = r.inflate(-m(5), -m(6));
        if !inner.contains(x, y) {
            return HTBORDER;
        }
        r = inner;
    }
    if style & WS_CAPTION == WS_CAPTION {
        let tool = ex & WS_EX_TOOLWINDOW != 0;
        let height = if tool { m(51) } else { m(4) };
        if y < r.top + height {
            return caption_hit(style, ex, r, x);
        }
        r.top += height;
    }
    if super::menu::has_bar(state, hwnd) {
        r.top += super::menu::bar_height(state, hwnd);
        if y < r.top {
            return HTMENU;
        }
    }
    if ex & WS_EX_CLIENTEDGE != 0 {
        r = r.inflate(-m(45), -m(46));
    }
    if style & WS_VSCROLL != 0 && x >= r.right - m(2) {
        if style & WS_HSCROLL != 0 && y >= r.bottom - m(3) {
            return HTSIZE;
        }
        return HTVSCROLL;
    }
    if style & WS_HSCROLL != 0 && y >= r.bottom - m(3) {
        return HTHSCROLL;
    }
    HTNOWHERE
}

/// What part of a caption the screen column `x` is in: the system menu,
/// a button or the rest of the caption. `r` is the window's rectangle
/// inside its frame, and `x` is inside it.
fn caption_hit(style: u32, ex: u32, r: Rect, x: i32) -> u32 {
    let m = metric;
    let tool = ex & WS_EX_TOOLWINDOW != 0;
    let button = if tool { m(52) } else { m(30) };
    if style & WS_SYSMENU != 0 {
        if !tool && x < r.left + m(31) {
            return HTSYSMENU;
        }
        let mut right = r.right;
        if x >= right - button {
            return HTCLOSE;
        }
        right -= button;
        if !tool && style & (WS_MAXIMIZEBOX | WS_MINIMIZEBOX) != 0 {
            if x >= right - button {
                return HTMAXBUTTON;
            }
            if x >= right - 2 * button {
                return HTMINBUTTON;
            }
        }
    }
    HTCAPTION
}

/// Whether `message` is a mouse message that a hit test places: from
/// WM_MOUSEMOVE to WM_MBUTTONDBLCLK, and their non-client forms. The
/// wheel's message goes to the focus, with no hit test.
pub fn is_hit_tested(message: u32) -> bool {
    (WM_MOUSEMOVE..=WM_MOUSEMOVE + 9).contains(&message)
        || (WM_NCMOUSEMOVE..=WM_NCMOUSEMOVE + 9).contains(&message)
}

/// The corresponding mouse message in the other window area.
pub(super) fn other_mouse_area(message: u32) -> u32 {
    let gap = WM_MOUSEMOVE - WM_NCMOUSEMOVE;
    if message >= WM_MOUSEMOVE {
        message - gap
    } else {
        message + gap
    }
}

/// Whether the thread that takes the devices' mouse message `m` first asks
/// its window which part of it the point is in, with WM_NCHITTEST, as
/// Windows does for each mouse message it takes from the input, before
/// the hooks, WM_SETCURSOR and the program see it. Motocross Madness
/// finds the menu button under the cursor there (#2896). The window that
/// has the capture of the thread's queue is asked nothing: its messages
/// are client messages. The capture is the state of a queue on Windows
/// 98 (`click_activates`), so another queue's capture asks nothing of
/// this one. Nor is a disabled window asked, which gets no clicks.
pub fn asks_hit_test(state: &State, m: &Msg) -> bool {
    let capture = state.input.capture;
    let captured = capture != 0
        && state.is_window(capture)
        && state.window_queue(capture) == state.window_queue(m.hwnd);
    let enabled = state
        .window(m.hwnd)
        .is_some_and(|w| w.style & WS_DISABLED == 0);
    is_hit_tested(m.message) && !captured && m.hwnd != DESKTOP && enabled
}

/// Whether `hwnd` is disabled or in a disabled window, and so gets no
/// clicks.
pub(super) fn takes_no_clicks(state: &State, hwnd: u32) -> bool {
    let mut h = hwnd;
    while let Some(w) = state.window(h) {
        if w.style & WS_DISABLED != 0 {
            return true;
        }
        if !window::is_child_style(w.style) {
            break;
        }
        h = w.parent;
    }
    false
}

/// Retarget a mouse message whose original window passed the hit on.
/// The new window can still put the hit elsewhere with WM_NCHITTEST. A
/// client message's buttons and keys are worked out as it is read
/// (message::mouse_message_for_delivery).
pub(super) fn retarget_mouse(state: &State, mut m: Msg, hwnd: u32) -> Msg {
    let was_client = m.message >= WM_MOUSEMOVE;
    let offset = m.message - if was_client {
        WM_MOUSEMOVE
    } else {
        WM_NCMOUSEMOVE
    };
    let hit = hit_test(state, hwnd, m.x, m.y);
    m.hwnd = hwnd;
    if hit == HTCLIENT {
        let (cx, cy) = state.client_origin(hwnd);
        m.message = WM_MOUSEMOVE + offset;
        m.lparam = super::make_long(m.x - cx, m.y - cy);
    } else {
        m.message = WM_NCMOUSEMOVE + offset;
        m.wparam = hit;
        m.lparam = super::make_long(m.x, m.y);
    }
    m
}

/// The devices' mouse message `m` as the hit test code `hit` that its
/// window answered to WM_NCHITTEST makes it: in the client area
/// (HTCLIENT), the client message, with the point in client coordinates,
/// whose buttons and keys are worked out as it is read
/// (message::mouse_message_for_delivery); anywhere else, the non-client
/// message, with the code in wParam and the point on the screen. A double
/// click in the client area of a window whose class lacks CS_DBLCLKS is a
/// second press. HTTRANSPARENT, which sends Windows on to the window
/// below of the same thread, keeps the code the emulator's own hit test
/// gave the message when it was queued, and so does a message whose
/// window wasn't asked.
pub fn hit_tested(state: &State, m: &Msg, hit: u32) -> Msg {
    let (offset, was_client) = if m.message >= WM_MOUSEMOVE {
        (m.message - WM_MOUSEMOVE, true)
    } else {
        (m.message - WM_NCMOUSEMOVE, false)
    };
    let hit = match hit {
        HTTRANSPARENT if was_client => HTCLIENT,
        HTTRANSPARENT => m.wparam,
        hit => hit,
    };
    let mut out = m.clone();
    if hit == HTCLIENT {
        let (cx, cy) = state.client_origin(m.hwnd);
        out.lparam = super::make_long(m.x - cx, m.y - cy);
        let dbl_class = super::class::style_of(state, m.hwnd) & 0x0008 != 0;
        let double = offset != 0 && offset.is_multiple_of(3);
        out.message = WM_MOUSEMOVE + offset - if double && !dbl_class { 2 } else { 0 };
    } else {
        out.wparam = hit;
        out.lparam = super::make_long(m.x, m.y);
        out.message = WM_NCMOUSEMOVE + offset;
    }
    out
}

/// GetMessageA took `msg` from the input: the key state follows it.
pub fn message_taken(state: &mut State, msg: &Msg) {
    let input = &mut state.input;
    match msg.message {
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let down = msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN;
            let vk = msg.wparam as usize & 0xFF;
            input.set_key(vk, down);
            let scan = (msg.lparam >> 16) as u8;
            if let Some(side) = sided(vk, scan, msg.lparam & 1 << 24 != 0) {
                input.set_key(side, down);
            }
        }
        m if (WM_LBUTTONDOWN..=0x0209).contains(&m) => {
            let b = ((m - WM_LBUTTONDOWN) / 3) as usize;
            let down = (m - WM_LBUTTONDOWN) % 3 != 1;
            input.set_key([VK_LBUTTON, VK_RBUTTON, VK_MBUTTON][b], down);
        }
        m if (WM_NCLBUTTONDOWN..=0x00A9).contains(&m) => {
            let b = ((m - WM_NCLBUTTONDOWN) / 3) as usize;
            let down = (m - WM_NCLBUTTONDOWN) % 3 != 1;
            input.set_key([VK_LBUTTON, VK_RBUTTON, VK_MBUTTON][b.min(2)], down);
        }
        _ => {}
    }
}

/// The WM_SETCURSOR Windows sends as the thread takes the mouse message
/// `msg`: the window under the cursor, and the lParam, the hit-test code
/// and the client mouse message. None for other messages, and while the
/// mouse is captured, when Windows sends none: by the foreground queue's
/// capture (`captures_mouse`), or by a capture in the queue of `msg`'s
/// window, which `mouse_event_at` gave the message to.
pub fn sets_cursor(cpu: &mut Cpu, msg: &Msg) -> Option<(u32, u32)> {
    let (hit, mouse) = match msg.message {
        m @ (WM_MOUSEMOVE..=0x0209) => (HTCLIENT, m),
        m @ (WM_NCMOUSEMOVE..=0x00A9) => (msg.wparam & 0xFFFF, m - WM_NCMOUSEMOVE + WM_MOUSEMOVE),
        _ => return None,
    };
    let state = user(cpu);
    let capture = state.input.capture;
    let captured = capture != 0
        && state.is_window(capture)
        && (captures_mouse(state, capture)
            || state.window_queue(capture) == state.window_queue(msg.hwnd));
    if captured || !state.is_window(msg.hwnd) {
        return None;
    }
    Some((msg.hwnd, super::make_long(hit as i32, mouse as i32)))
}

// Focus and activation.
//
// As on Windows 98, each thread has an input queue (the tasks of the
// Win16 process share one), and each queue has its own active window
// and its own focus, which GetActiveWindow and GetFocus give the
// thread. One queue is in the foreground: the keyboard's messages go to
// its focus, and its active window is drawn active and raised. A thread
// whose queue isn't in the foreground changes its own active window and
// focus behind the foreground one, except that a newly started program,
// and a window with an owner in the thread of its process that is in
// front, may take the foreground on activation (`launcher_foreground`). It
// also moves when SetForegroundWindow may move it, when a click
// activates a window, and when the foreground thread's active window
// goes and the next window is another thread's. The queue it leaves and
// the one it comes to learn of it when their threads next look for
// messages (`take_activation`), and send their windows the activation
// messages then, in their own threads.

const TASK_INPUT: u16 = 19;

const K_FOCUS: u32 = 0;
const K_ACTIVATE: u32 = 1;
const K_CAPTURE: u32 = 2;
const K_SWITCH: u32 = 3;
const K_DEACTIVATE: u32 = 4;
const K_LEFT: u32 = 5;

/// An activation's flags: it brings the queue to the foreground; the
/// foreground came to the queue from another one, which WM_ACTIVATEAPP
/// tells; a click activates (WA_CLICKACTIVE); SetFocus activates the
/// window of the one it gives the focus, so the activation gives the
/// window none.
const F_FOREGROUND: u32 = 1;
const F_SWITCHED: u32 = 2;
const F_CLICK: u32 = 4;
const F_NOFOCUS: u32 = 8;

const WA_CLICKACTIVE: u32 = 2;

/// What a queue has to do when its thread next looks for messages
/// (`message::Queue::activation`): activate a window, as the foreground
/// came to the queue (`EV_ACTIVATE`) or in the foreground queue
/// (`EV_SELECT`); deactivate, as the foreground went to another queue
/// (`EV_DEACTIVATE`); or restore a minimized disabled owner when the
/// user double-clicks its desktop bar (`EV_RESTORE`).
const EV_ACTIVATE: u32 = 1;
const EV_SELECT: u32 = 2;
const EV_DEACTIVATE: u32 = 3;
const EV_RESTORE: u32 = 4;
/// The foreground came back to the queue after a DOS program that took
/// it (`dos_program_ended`): its window is activated, and then restored
/// if it is minimized (`EV_TASKBAR_RESTORE`).
const EV_RETURN: u32 = 5;
const EV_TASKBAR_RESTORE: u32 = 6;
/// The DOS program ended before the queue took its deactivation, as its
/// thread didn't look for messages meanwhile: the queue is deactivated
/// first (`EV_LATE_DEACTIVATE`), and then has the foreground back
/// (`EV_LATE_RETURN`, as `EV_RETURN`).
const EV_LATE_DEACTIVATE: u32 = 7;
const EV_LATE_RETURN: u32 = 8;
/// The thread's window was active in a queue that was joined with another,
/// which has another active window (`State::retie`): it hears that it isn't
/// any more. The event has the focus in the place of the other thread.
const EV_LEFT: u32 = 9;
/// DeactivateQueue's argument for an `EV_LEFT`, which is no thread's ID.
const LEFT_QUEUE: u32 = u32::MAX;

/// The input queue the tasks of the Win16 process share.
const WIN16_QUEUE: u32 = u32::MAX;

/// An input queue's active window and focus.
#[derive(Clone, Copy, Debug, Default)]
pub struct Activation {
    pub queue: u32,
    pub active: u32,
    pub focus: u32,
}

impl Input {
    /// The threads that share a queue with the one of the queue `own`, each
    /// by its own queue.
    fn group(&self, own: u32) -> Vec<u32> {
        let mut group = vec![own];
        let mut at = 0;
        while at < group.len() {
            let n = group[at];
            for &(from, to, _) in self.attached.iter() {
                for (a, b) in [(from, to), (to, from)] {
                    if a == n && !group.contains(&b) {
                        group.push(b);
                    }
                }
            }
            at += 1;
        }
        group
    }

    /// The queue that the thread of the queue `own` uses: the Win16 tasks'
    /// if one of them shares it, or else that of a thread others are
    /// attached to and which isn't attached to one itself.
    fn group_key(&self, own: u32) -> u32 {
        let tied = |&(from, to, _): &(u32, u32, u32)| from == own || to == own;
        if !self.attached.iter().any(tied) {
            return own;
        }
        let group = self.group(own);
        if group.contains(&WIN16_QUEUE) {
            return WIN16_QUEUE;
        }
        let attaches = |n: u32| self.attached.iter().any(|t| t.0 == n);
        let last = group.iter().copied().filter(|&n| !attaches(n)).min();
        last.or(group.iter().copied().min()).unwrap_or(own)
    }

    /// The thread whose own queue is `own` may bring its next window in
    /// front (`closed_front`). No other thread may for it, neither one of
    /// its program nor one whose input it shares (cases `G`, `H`, `J` and
    /// `L` of fixtures/probe-second-window). The Win16 tasks have one queue,
    /// so one task's right would be every task's, and no probe ran one.
    /// Returns whether this call gave it that.
    fn give_front(&mut self, own: u32) -> bool {
        let new = own != 0 && own != WIN16_QUEUE && !self.closed_front.contains(&own);
        if new {
            self.closed_front.push(own);
        }
        new
    }

    /// The thread whose own queue is `own` has used up what `closed_front`
    /// gave it. Whether it had it.
    fn use_closed_front(&mut self, own: u32) -> bool {
        let before = self.closed_front.len();
        self.closed_front.retain(|&o| o != own);
        self.closed_front.len() < before
    }

    /// The active window and the focus of the queue `queue`.
    pub fn activation(&self, queue: u32) -> Activation {
        if queue == 0 {
            return Activation::default();
        }
        let found = self.queues.iter().find(|a| a.queue == queue);
        found.copied().unwrap_or_default()
    }
}

impl State {
    /// The input queue of the thread `tid` of the process `pid`: the
    /// thread's own, the one it shares with others, or for a task of the
    /// Win16 process the one they share.
    pub fn queue_key(&self, pid: u32, tid: u32) -> u32 {
        self.input.group_key(self.own_queue(pid, tid))
    }

    /// The queue that the thread `tid` of the process `pid` has when it is
    /// attached to no other.
    fn own_queue(&self, pid: u32, tid: u32) -> u32 {
        if pid != 0 && pid == self.input.win16 {
            WIN16_QUEUE
        } else {
            tid
        }
    }

    /// The input queue of `hwnd`'s thread, or 0.
    pub fn window_queue(&self, hwnd: u32) -> u32 {
        self.window(hwnd)
            .map_or(0, |w| self.queue_key(w.pid, w.tid))
    }

    /// The active window and the focus of the queue `queue`.
    pub fn activation(&self, queue: u32) -> Activation {
        self.input.activation(queue)
    }

    fn activation_mut(&mut self, queue: u32) -> &mut Activation {
        let queues = &mut self.input.queues;
        let i = match queues.iter().position(|a| a.queue == queue) {
            Some(i) => i,
            None => {
                queues.push(Activation {
                    queue,
                    ..Activation::default()
                });
                queues.len() - 1
            }
        };
        &mut queues[i]
    }

    /// The active window of `hwnd`'s queue.
    pub fn active_of(&self, hwnd: u32) -> u32 {
        self.activation(self.window_queue(hwnd)).active
    }

    /// The focus of `hwnd`'s queue.
    pub fn focus_of(&self, hwnd: u32) -> u32 {
        self.activation(self.window_queue(hwnd)).focus
    }

    /// Whether `hwnd` is the active window of its queue.
    pub fn is_active(&self, hwnd: u32) -> bool {
        hwnd != 0 && self.active_of(hwnd) == hwnd
    }

    /// The foreground window (GetForegroundWindow): the foreground
    /// queue's active window.
    pub fn foreground_window(&self) -> u32 {
        match self.input.foreground {
            0 => 0,
            queue => self.activation(queue).active,
        }
    }

    /// The windows `gone` says went: no queue has them active or
    /// focused.
    pub fn forget_activation(&mut self, gone: impl Fn(u32) -> bool) {
        for a in &mut self.input.queues {
            if a.active != 0 && gone(a.active) {
                a.active = 0;
            }
            if a.focus != 0 && gone(a.focus) {
                a.focus = 0;
            }
        }
        self.forget_fronts(gone);
    }

    /// The windows `gone` says went are none that was active before.
    pub fn forget_fronts(&mut self, gone: impl Fn(u32) -> bool) {
        for h in self.input.fronts.iter_mut() {
            if *h != 0 && gone(*h) {
                *h = GONE;
            }
        }
    }
}

/// `hwnd` becomes the foreground's active window, or none is as it is 0.
/// After a time without one, or as the last went and none took its place,
/// none was active before the next: on Windows the shell's was, whatever
/// this program had in front earlier.
fn activated_in_front(state: &mut State, hwnd: u32) {
    let last = state.input.fronts[0];
    if last != hwnd {
        *state.input.fronts = [hwnd, if last == GONE { 0 } else { last }];
    }
}

/// A state from before `FRONTS_SAVED` was loaded: a window is active, and
/// which one was before it isn't known.
pub fn fronts_after_load(state: &mut State) {
    let front = state.foreground_window();
    if front != 0 && state.input.fronts[0] == 0 {
        *state.input.fronts = [front, GONE];
    }
}

/// In `Input::fronts`, a window that went. A new one may have its handle.
const GONE: u32 = u32::MAX;

/// The running thread's input queue.
pub fn current_queue(cpu: &Cpu) -> u32 {
    let user = &cpu.bus.win32.user;
    user.queue_key(super::current_pid(cpu), current_tid(cpu))
}

/// The queue the running thread has when it is attached to no other.
fn current_own_queue(cpu: &Cpu) -> u32 {
    let user = &cpu.bus.win32.user;
    user.own_queue(super::current_pid(cpu), current_tid(cpu))
}

fn process_cursor_queue(win32: &Win32, process: &crate::win32::Process) -> u32 {
    let state = &win32.user;
    let foreground = state.input.foreground;
    if foreground != 0
        && process
            .threads
            .iter()
            .any(|t| t.exit_code.is_none() && state.queue_key(process.id, t.id) == foreground)
    {
        return foreground;
    }
    let thread = process.threads.iter().find(|t| t.exit_code.is_none());
    state.queue_key(process.id, thread.map_or(0, |t| t.id))
}

/// The foreground queue, or a stable fallback when no window is active.
fn foreground_cursor_queue(win32: &Win32) -> u32 {
    let foreground = win32.user.input.foreground;
    if foreground != 0 {
        return foreground;
    }
    win32
        .processes
        .first()
        .map_or(0, |process| process_cursor_queue(win32, process))
}

/// A program that owns the display can keep it while a different
/// window acquires the foreground. Prefer the display's own window or
/// process so that other programs cannot change its cursor count.
fn fullscreen_cursor_queue(win32: &Win32) -> u32 {
    let display = if win32.glide_open() {
        None
    } else {
        win32.ddraw.object(win32.ddraw.display.mode_owner)
    };
    if let Some(draw) = display.and_then(|object| object.ddraw.as_ref()) {
        let queue = win32.user.window_queue(draw.hwnd);
        if queue != 0 {
            return queue;
        }
    }
    let owner = display.map_or(win32.glide.owner, |object| object.pid);
    win32
        .processes
        .iter()
        .find(|process| owner != 0 && process.id == owner)
        .map_or_else(
            || foreground_cursor_queue(win32),
            |process| process_cursor_queue(win32, process),
        )
}

/// On the desktop, the pointer follows the queue of the window under
/// it, including a background window. Capture changes mouse message
/// routing; the native probe shows that it leaves cursor visibility
/// tied to the window under the pointer. Use the display owner when a
/// program took the screen.
fn display_cursor_queue(win32: &Win32) -> u32 {
    let state = &win32.user;
    if !state.desktop || win32.ddraw.display.mode.0 != 0 || win32.glide_open() {
        return fullscreen_cursor_queue(win32);
    }
    state.window_queue(under_cursor(state))
}

pub(super) fn display_cursor_count(win32: &Win32) -> i32 {
    win32.user.input.cursor_count(display_cursor_queue(win32))
}

/// Restore older cursor counts. A state with one count gives it to
/// the pointer's queue, or the foreground application over the bare
/// desktop. The state cannot say what the other queues had.
pub(crate) fn mend_cursor_count(win32: &mut Win32) {
    let input = &mut win32.user.input;
    if let Some(Since(counts)) = input.narrow_cursor_counts.0.take() {
        input.cursor_counts.0 = counts
            .into_iter()
            .map(|(queue, count)| (queue, i32::from(count)))
            .collect();
    }
    if let Some(count) = input.legacy_cursor_count.0.take() {
        let queue = display_cursor_queue(win32);
        let queue = if queue == 0 {
            foreground_cursor_queue(win32)
        } else {
            queue
        };
        win32.user.input.set_cursor_count(queue, count);
    }
}

/// The running thread's active window.
pub fn active(cpu: &Cpu) -> u32 {
    cpu.bus.win32.user.activation(current_queue(cpu)).active
}

/// The active window of the input queue for `tid` in `pid`.
pub(crate) fn active_in(cpu: &Cpu, pid: u32, tid: u32) -> u32 {
    let user = &cpu.bus.win32.user;
    user.activation(user.queue_key(pid, tid)).active
}

/// The running thread's focus.
pub fn focus(cpu: &Cpu) -> u32 {
    cpu.bus.win32.user.activation(current_queue(cpu)).focus
}

/// The process of the thread that reads the queue `queue`, or 0 when
/// it has ended.
fn queue_pid(cpu: &Cpu, queue: u32) -> u32 {
    let win32 = &cpu.bus.win32;
    let found = if queue == WIN16_QUEUE {
        let win16 = win32.user.input.win16;
        win32.processes.iter().find(|p| p.id == win16)
    } else {
        win32
            .processes
            .iter()
            .find(|p| p.threads.iter().any(|t| t.id == queue))
    };
    found.map_or(0, |p| p.id)
}

/// Whether a thread is still to activate a window of the queue `queue`
/// as the foreground came to it (`EV_ACTIVATE`, `EV_SELECT`).
fn activation_pending(state: &State, queue: u32) -> bool {
    state
        .queues
        .iter()
        .any(|q| matches!(q.activation[0], EV_ACTIVATE | EV_SELECT) && q.activation[3] == queue)
}

/// Whether the running thread may bring a window to the foreground, by
/// Windows 98's rules for SetForegroundWindow: no queue is in the
/// foreground, or the thread's own is; the foreground queue has no
/// active window and none on its way; its process took the last input;
/// its process started since that input, or its window in front has gone
/// (`launcher_foreground`); or its
/// process is the foreground one, or was started by it or by the
/// process that took the last input.
///
/// A program started by the process that took the last input may take
/// the foreground. DirectX 7's package (DX7AENG.EXE), whose licence the
/// user had just accepted, closed its window, which gave the foreground
/// back to the setup that started it, and then started DXSETUP.EXE.
/// DXSETUP's message box comes in front of the setup's window on
/// Windows 98; refused the foreground, it stayed behind it, and
/// Demolition Racer's setup waited for it for ever (#2150).
///
/// Apart from the new process's permission, only the caller's parent
/// counts, and as things are when it calls. After further input a
/// program that parent's child starts is refused, and one started before
/// its parent took the input is let through. Whether Windows 98 passes
/// the permission further down, and when it decides, waits for a probe
/// (#2168).
pub(super) fn may_take_foreground(cpu: &Cpu) -> bool {
    let queue = current_queue(cpu);
    let pid = super::current_pid(cpu);
    let user = &cpu.bus.win32.user;
    let input = &user.input;
    let foreground = input.foreground;
    let last_input = pid != 0 && input.last_input == pid;
    if foreground == 0
        || foreground == queue
        || last_input
        || input.launched.contains(&pid)
        || input.closed_front.contains(&current_own_queue(cpu))
    {
        return true;
    }
    // No foreground window, and thus no foreground process.
    if user.foreground_window() == 0 && !activation_pending(user, foreground) {
        return true;
    }
    let owner = queue_pid(cpu, foreground);
    let running = crate::win32::running(cpu);
    let started_by = |parent: u32| parent != 0 && (parent == owner || parent == input.last_input);
    owner == 0 || running.is_some_and(|p| p.id == owner || started_by(p.parent))
}

/// The running thread is about to show a window with ShowWindow's `cmd` for
/// another one, which called ShowWindowAsync and may take the foreground
/// (`may_take_foreground`). A command that activates the window brings it in
/// front then, as where the caller had shown it: on Windows 98 SE a program
/// in front brings the one that started it back so
/// (fixtures/probe-show-other-thread, 63). Whether that gave the thread a
/// right it didn't have, which `shown_for_front` takes back.
pub(super) fn show_for_front(cpu: &mut Cpu, cmd: u32) -> bool {
    use window::{SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, SW_SHOWMAXIMIZED, SW_SHOWNORMAL};
    let own = current_own_queue(cpu);
    let activates = matches!(
        cmd & 0xFFFF,
        SW_SHOWNORMAL | SW_SHOWMAXIMIZED | SW_SHOW | SW_RESTORE | SW_SHOWDEFAULT
    );
    activates && user(cpu).input.give_front(own)
}

/// The ShowWindow of `show_for_front` returned: what is left of its right
/// goes, where the window was in view already or refused to be restored.
/// So does one that a window closed in the middle of it gave the thread.
pub(super) fn shown_for_front(cpu: &mut Cpu) {
    let own = current_own_queue(cpu);
    user(cpu).input.use_closed_front(own);
}

/// Whether the running thread may bring its own window `hwnd` in front
/// with SetForegroundWindow, which ShowWindow and WS_VISIBLE go through
/// too: it may bring any window there, or the program in front owns this
/// one or another of the thread's, whoever started the running program
/// (`owned_beside_front`, `joined_to_front`), or the thread owns the window
/// in front (`owns_the_front`).
fn may_bring_own_in_front(cpu: &Cpu, hwnd: u32) -> bool {
    may_take_foreground(cpu)
        || owned_beside_front(cpu, hwnd)
        || joined_to_front(cpu)
        || owns_the_front(cpu)
}

/// The window `hwnd`, which was in front, of the queue `queue`, goes: its
/// thread may bring its next window there (`Input::closed_front`). One that
/// was minimized gives nothing (`m` and `N` of fixtures/probe-second-window).
/// The Help viewer's windows are of the thread that opened them, but another
/// program's on Windows, and a film's own window is another thread's there
/// (fixtures/probe-dshow-full-screen).
fn gone_from_front(state: &mut State, hwnd: u32, queue: u32) {
    let closed = state
        .window(hwnd)
        .filter(|w| w.style & WS_MINIMIZE == 0 && state.queue_key(w.pid, w.tid) == queue)
        .filter(|_| !super::winhelp::is_viewer_window(state, hwnd))
        .filter(|_| super::class::of(state, hwnd).is_none_or(|c| c.name != FILM_CLASS))
        .map(|w| state.own_queue(w.pid, w.tid));
    if let Some(own) = closed {
        state.input.give_front(own);
    }
}

/// SetWindowPos hid the window `hwnd`. If it is the one in front, it stays
/// active, and its thread may bring its next window in front all the same,
/// once a click has given the foreground to another program (`A` of
/// fixtures/probe-second-window).
pub fn hidden_in_front(state: &mut State, hwnd: u32) {
    if state.foreground_window() == hwnd {
        gone_from_front(state, hwnd, state.input.foreground);
    }
}

/// The active window `hwnd` shows again: what its hiding gave its thread
/// (`hidden_in_front`) goes, if it is the one in front. No probe has this
/// case: the thread then has what it had before the window hid.
pub fn shown_in_front_again(state: &mut State, hwnd: u32) {
    if state.foreground_window() == hwnd
        && let Some(w) = state.window(hwnd)
    {
        let own = state.own_queue(w.pid, w.tid);
        state.input.use_closed_front(own);
    }
}

/// The running thread shows or raises the window `hwnd` with SetWindowPos or
/// ShowWindow, and it comes in front. If it is another program's, its thread
/// may then bring one more window there (`Input::closed_front`), as cases
/// `uy0`, `Xy0`, `X20` and `X30` of fixtures/probe-second-window show.
/// SetForegroundWindow for it doesn't give that (`XH0`).
pub fn showing_in_front(cpu: &mut Cpu, hwnd: u32) {
    let pid = super::current_pid(cpu);
    if !may_take_foreground(cpu) {
        return;
    }
    let state = user(cpu);
    if let Some(w) = state.window(hwnd).filter(|w| w.pid != pid) {
        let own = state.own_queue(w.pid, w.tid);
        state.input.give_front(own);
    }
}

/// The foreground moved to or from the queue `queue` while another
/// thread runs. The thread of `hwnd` (`EV_ACTIVATE`, `EV_SELECT`), or
/// of the queue's active window (`EV_DEACTIVATE`), does what `kind`
/// says when it next looks for messages, instead of what the queue was
/// still to do. `other` is the thread on the other side of the move,
/// for WM_ACTIVATEAPP.
fn post_activation(cpu: &mut Cpu, queue: u32, kind: u32, hwnd: u32, other: u32) {
    let state = user(cpu);
    cancel_activation(state, queue);
    let a = state.activation(queue);
    let target = match kind {
        EV_DEACTIVATE => [a.active, a.focus]
            .into_iter()
            .find(|&h| state.is_window(h)),
        _ => Some(hwnd),
    };
    let tid = match target.and_then(|h| state.window(h)) {
        Some(w) => w.tid,
        None if queue != WIN16_QUEUE => queue,
        None => return,
    };
    if tid == 0 {
        return;
    }
    state.queue_mut(tid).activation = [kind, hwnd, other, queue];
    crate::win32::thread::wake(cpu);
}

/// A Windows program started a DOS program, which takes the foreground,
/// as its window does on Windows 98 SE: the queue in the foreground
/// loses it (`EV_DEACTIVATE`), and a full-screen DirectDraw or Direct3D
/// 8 program there gives the screen back to the desktop's mode and is
/// minimized (`ddraw::directdraw::app_step`;
/// fixtures/probe-dos-child-suspended, `dosscr.c`). WM_ACTIVATEAPP's
/// lParam is 0 here, where Windows 98 SE gives the DOS program's thread.
/// The queue and its active window, which `dos_program_ended` gives the
/// foreground back to, or zeros if no queue had it.
pub fn dos_program_starts(cpu: &mut Cpu) -> (u32, u32) {
    let state = user(cpu);
    let from = state.input.foreground;
    if from == 0 {
        return (0, 0);
    }
    let active = state.activation(from).active;
    state.input.foreground = 0;
    post_activation(cpu, from, EV_DEACTIVATE, 0, 0);
    (from, active)
}

/// The DOS program that took the foreground from the queue `queue`
/// (`dos_program_starts`) ended: unless another took the foreground
/// meanwhile, the queue has it again and `hwnd` is activated, minimized
/// if it was. The activation sends WM_ACTIVATEAPP, as Windows 98 SE does
/// to a window that isn't minimized; DirectDraw keeps it from a
/// minimized program that gave up the screen (`ddraw::directdraw`), which
/// on Windows 98 SE gets none. If the queue's thread hasn't taken its
/// deactivation yet, as it didn't look for messages while the program
/// ran, it takes it first: a program that waits for the DOS program
/// gets the messages of both when it looks again, in their order.
pub fn dos_program_ended(cpu: &mut Cpu, (queue, hwnd): (u32, u32)) {
    let state = user(cpu);
    if queue == 0 || state.input.foreground != 0 || !state.is_window(hwnd) {
        return;
    }
    let untaken = state
        .queues
        .iter()
        .any(|q| q.activation[0] == EV_DEACTIVATE && q.activation[3] == queue);
    if untaken {
        post_activation(cpu, queue, EV_LATE_DEACTIVATE, hwnd, 0);
        return;
    }
    state.input.foreground = queue;
    post_activation(cpu, queue, EV_RETURN, hwnd, 0);
}

/// `dos_program_starts` is undone, as the service that started the DOS
/// program runs again: a deactivation that the queue `queue` hasn't taken
/// yet goes, and the queue has the foreground again without a message.
/// One it took is answered as at the program's end.
pub fn dos_program_undone(cpu: &mut Cpu, (queue, hwnd): (u32, u32)) {
    let state = user(cpu);
    if queue == 0 || state.input.foreground != 0 {
        return;
    }
    let untaken = state
        .queues
        .iter()
        .any(|q| q.activation[0] == EV_DEACTIVATE && q.activation[3] == queue);
    if !untaken {
        return dos_program_ended(cpu, (queue, hwnd));
    }
    cancel_activation(state, queue);
    state.input.foreground = queue;
    crate::win32::dosvm::window_back(&mut cpu.bus.win32, queue);
}

/// The one step after a DOS program that Windows 98 SE leaves to the
/// player: a window that the DOS program had minimized
/// (`dos_program_starts`) stays minimized there when the program ends,
/// until the player restores it from the taskbar. The built-in Windows
/// has no taskbar, so it restores the window itself, with
/// ShowWindow(SW_RESTORE). A taskbar would take the place of this.
/// DirectDraw then sets the program's mode again, as on Windows 98 SE
/// (`ddraw::directdraw::app_step`).
fn taskbar_restore(cpu: &mut Cpu, hwnd: u32, step: u16) -> Option<Next> {
    let state = user(cpu);
    let minimized = state.window(hwnd).is_some_and(|w| w.style & WS_MINIMIZE != 0);
    if !minimized {
        let queue = state.window_queue(hwnd);
        crate::win32::dosvm::window_back(&mut cpu.bus.win32, queue);
        return None;
    }
    let args = [hwnd, window::SW_RESTORE];
    Some(Next::call(address_of(cpu, "ShowWindow"), &args, step))
}

/// What the queue `queue` was still to do about the foreground isn't
/// done: its thread does it now, or it has gone stale.
fn cancel_activation(state: &mut State, queue: u32) {
    for q in &mut state.queues {
        if !matches!(q.activation[0], 0 | EV_LEFT) && q.activation[3] == queue {
            q.activation = [0; 4];
        }
    }
}

/// What the running thread's queue has to do about the foreground,
/// which GetMessageA and PeekMessageA do before they look for messages:
/// the call that does it, which returns to `step`.
pub fn take_activation(cpu: &mut Cpu, step: u16) -> Option<Next> {
    let tid = current_tid(cpu);
    let state = user(cpu);
    let q = state.queues.iter_mut().find(|q| q.tid == tid)?;
    let [kind, hwnd, other, queue] = std::mem::take(&mut q.activation);
    let foreground = state.input.foreground == queue;
    match kind {
        EV_ACTIVATE | EV_SELECT if foreground && state.is_window(hwnd) => {
            let flags = if kind == EV_ACTIVATE { F_SWITCHED } else { 0 };
            let args = [hwnd, flags, other];
            Some(Next::call(address_of(cpu, "ActivateInQueue"), &args, step))
        }
        EV_RETURN if foreground && state.is_window(hwnd) => {
            // The restore comes when the thread next looks for messages,
            // once the activation is done.
            state.queue_mut(tid).activation = [EV_TASKBAR_RESTORE, hwnd, 0, queue];
            let args = [hwnd, F_SWITCHED, other];
            Some(Next::call(address_of(cpu, "ActivateInQueue"), &args, step))
        }
        EV_TASKBAR_RESTORE if foreground => taskbar_restore(cpu, hwnd, step),
        // Another queue may have taken the foreground meanwhile; the
        // deactivation comes all the same, and the return only if none did.
        EV_LATE_DEACTIVATE if state.input.foreground != queue => {
            state.queue_mut(tid).activation = [EV_LATE_RETURN, hwnd, 0, queue];
            Some(Next::call(address_of(cpu, "DeactivateQueue"), &[0], step))
        }
        EV_LATE_RETURN if state.input.foreground == 0 && state.is_window(hwnd) => {
            state.input.foreground = queue;
            state.queue_mut(tid).activation = [EV_TASKBAR_RESTORE, hwnd, 0, queue];
            let args = [hwnd, F_SWITCHED, other];
            Some(Next::call(address_of(cpu, "ActivateInQueue"), &args, step))
        }
        EV_LEFT if state.activation(queue).active != hwnd => {
            // DeactivateQueue takes it from there.
            state.queue_mut(tid).activation = [EV_LEFT, hwnd, other, queue];
            let args = [LEFT_QUEUE];
            Some(Next::call(address_of(cpu, "DeactivateQueue"), &args, step))
        }
        EV_DEACTIVATE if !foreground => Some(Next::call(
            address_of(cpu, "DeactivateQueue"),
            &[other],
            step,
        )),
        EV_RESTORE
            if state.window(hwnd).is_some_and(|w| {
                !window::is_child_style(w.style)
                    && w.style & (WS_VISIBLE | WS_DISABLED | WS_MINIMIZE)
                        == WS_VISIBLE | WS_DISABLED | WS_MINIMIZE
            }) && has_enabled_owned_popup(state, hwnd) =>
        {
            Some(Next::call(
                address_of(cpu, "ShowWindow"),
                &[hwnd, window::SW_RESTORE],
                step,
            ))
        }
        _ => None,
    }
}

/// The window, if it belongs to the running thread.
fn own(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let tid = current_tid(cpu);
    match user(cpu).window(hwnd) {
        Some(w) if w.tid == tid => hwnd,
        _ => 0,
    }
}

/// GetFocus: the running thread's queue's focus.
pub fn get_focus(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let focus = focus(cpu);
    Some(if user(cpu).is_window(focus) { focus } else { 0 })
}

/// GetActiveWindow: the running thread's queue's active window.
pub fn get_active_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // This only reads the input queue and the window list. Operations
    // that change either end the idle proof.
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let active = active(cpu);
    Some(if user(cpu).is_window(active) {
        active
    } else {
        0
    })
}

/// GetForegroundWindow.
pub fn get_foreground_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(user(cpu).foreground_window())
}

/// GetCapture.
pub fn get_capture(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let capture = user(cpu).input.capture;
    Some(own(cpu, capture))
}

/// AttachThreadInput(idAttach, idAttachTo, fAttach). Attaching gives the
/// thread `idAttach` the input queue of `idAttachTo` to share: its
/// active window and focus, and the foreground when its own queue had
/// it. Attaches count, and each detach undoes one. When the last is
/// undone the thread gets a queue of its own again, with the active
/// window and the focus that are its own windows. FALSE, with no error
/// set, for a thread attached to itself, a thread that doesn't exist or
/// has ended, or a detach with no attach to undo, as Windows 98 SE gives
/// (fixtures/probe-attach-thread-input).
///
/// The queue's active window is the one there was, or the newest thread's
/// (`retie`), which also comes in front if the other one was there.
pub fn attach_thread_input(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[from, to, attach] = args else {
        return Some(0);
    };
    let win32 = &cpu.bus.win32;
    let pid = |tid| {
        let (p, t) = crate::win32::thread::find(win32, tid)?;
        let process = &win32.processes[p];
        process.threads[t].exit_code.is_none().then_some(process.id)
    };
    let (Some(from_pid), Some(to_pid)) = (pid(from), pid(to)) else {
        return Some(0);
    };
    if from == to {
        return Some(0);
    }
    let state = user(cpu);
    let from = state.own_queue(from_pid, from);
    let to = state.own_queue(to_pid, to);
    if attach == 0 {
        return Some(state.part(from, to) as u32);
    }
    state.join(from, to);
    crate::win32::thread::wake(cpu);
    Some(1)
}

/// The new window `hwnd` has an owner or a parent of another thread: its
/// thread shares that thread's input queue until the window goes or loses
/// the owner (`part_owner`), as if AttachThreadInput had joined them.
/// Windows 98 SE does so for a window that CreateWindowEx makes, for a
/// WS_CHILD window that SetParent moves, though not for a popup, and for a
/// window that gets the owner with SetWindowLong
/// (fixtures/probe-thread-activation). CreateWindowEx does so for windows
/// of two processes too (fixtures/probe-second-window, steps `p` and `r`),
/// which this doesn't do yet: `owned_beside_front` and `joined_to_front`
/// only let such a thread bring its windows in front. Not for 16-bit tasks,
/// which share a queue already, or for a client's task (flat.rs), which
/// takes no messages between its calls.
pub(super) fn join_owner(cpu: &mut Cpu, hwnd: u32) {
    let win32 = &cpu.bus.win32;
    let takes_messages = |tid: u32| !crate::win16::flat::is_client(win32, tid);
    let Some((from, to)) = win32.user.owner_pair(hwnd) else {
        return;
    };
    if from == to || !takes_messages(from) || !takes_messages(to) {
        return;
    }
    let state = user(cpu);
    state.join(from, to);
    if let Some(w) = state.window_mut(hwnd) {
        w.flags |= window::SHARES_INPUT;
    }
    cpu.bus.log_string(&format!(
        "[USER] Threads {from:#x} and {to:#x} share an input queue for window {hwnd:#x}"
    ));
    crate::win32::thread::wake(cpu);
}

/// The window `hwnd` goes, or is about to lose or change its owner or
/// parent: its thread no longer shares that one's input queue on its
/// account.
pub(super) fn part_owner(state: &mut State, hwnd: u32) {
    let shares = |w: &window::Window| w.flags & window::SHARES_INPUT != 0;
    if !state.window(hwnd).is_some_and(shares) {
        return;
    }
    if let Some((from, to)) = state.owner_pair(hwnd) {
        state.part(from, to);
    }
    if let Some(w) = state.window_mut(hwnd) {
        w.flags &= !window::SHARES_INPUT;
    }
}

/// The window `hwnd` goes: `part_owner`, and if its queue was in front and
/// stays so with the other thread, its thread's next unowned windows open
/// behind (`Input::boxed`), as they do after a message box, and on Windows
/// 98 SE after an owned or a child window too
/// (fixtures/probe-thread-activation).
pub(super) fn part_gone(state: &mut State, hwnd: u32) {
    let pair = state.owner_pair(hwnd);
    let front = state.input.foreground;
    let was_in_front = pair.is_some_and(|(from, _)| state.input.group_key(from) == front);
    part_owner(state, hwnd);
    if let Some((from, _)) = pair
        && was_in_front
        && state.input.group_key(from) != state.input.foreground
    {
        let pid = state.window(hwnd).map_or(0, |w| w.pid);
        state.opens_behind(pid, from);
    }
}

/// The windows `gone` go (`part_gone`), so those they own and their
/// children share no queue on their account any more either. That a window
/// stays and its owner goes makes none open behind: it doesn't part the
/// threads on Windows 98 SE.
pub(super) fn part_window(state: &mut State, gone: &[u32]) {
    if state.input.attached.is_empty() {
        return;
    }
    for i in 1..state.windows.len() {
        let hwnd = super::handle(i);
        let goes = |w: &window::Window| [hwnd, w.owner, w.parent].iter().any(|h| gone.contains(h));
        if !state.window(hwnd).is_some_and(goes) {
            continue;
        }
        if gone.contains(&hwnd) {
            part_gone(state, hwnd);
        } else {
            part_owner(state, hwnd);
        }
    }
}

impl State {
    /// The next unowned windows of the thread of the queue `queue`, in the
    /// process `pid`, open behind (`shown_behind`).
    fn opens_behind(&mut self, pid: u32, queue: u32) {
        if !self.input.boxed.contains(&(pid, queue)) {
            self.input.boxed.push((pid, queue));
        }
    }

    /// The threads of `hwnd` and of its owner or parent, in one process, by
    /// their own queues. None for a window without one.
    fn owner_pair(&self, hwnd: u32) -> Option<(u32, u32)> {
        let w = self.window(hwnd)?;
        let of = if w.owner != 0 { w.owner } else { w.parent };
        let to = self
            .window(of)
            .filter(|to| of != DESKTOP && to.pid == w.pid)?;
        let from = self.own_queue(w.pid, w.tid);
        Some((from, self.own_queue(to.pid, to.tid)))
    }

    /// The thread of the queue `from` shares the queue of the thread of the
    /// queue `to`. Joins count.
    fn join(&mut self, from: u32, to: u32) {
        self.retie(
            |ties| match ties.iter_mut().find(|t| (t.0, t.1) == (from, to)) {
                Some(t) => t.2 += 1,
                None => ties.push((from, to, 1)),
            },
        );
    }

    /// Undoes one `join` of `from` and `to`; whether there was one.
    fn part(&mut self, from: u32, to: u32) -> bool {
        let Some(i) = (self.input.attached.iter()).position(|t| (t.0, t.1) == (from, to)) else {
            return false;
        };
        self.retie(|ties| {
            ties[i].2 -= 1;
            if ties[i].2 == 0 {
                ties.remove(i);
            }
        });
        true
    }

    /// Whether a window of the thread `tid` has to hear that it isn't
    /// active any more, since its queue was joined with another (`retie`).
    pub(super) fn has_left(&self, tid: u32) -> bool {
        let q = self.queues.iter().find(|q| q.tid == tid);
        q.is_some_and(|q| q.activation[0] == EV_LEFT)
    }

    /// Whether the thread `tid` has a window to activate as it comes in
    /// front, and then one to show (ShowWindowAsync).
    pub(super) fn shows_next(&self, tid: u32) -> bool {
        let q = self.queues.iter().find(|q| q.tid == tid);
        q.is_some_and(|q| matches!(q.activation[0], EV_ACTIVATE | EV_SELECT) && q.shows())
    }

    /// The thread `tid` ended, and with it what joined it to others.
    pub(super) fn part_from_all(&mut self, tid: u32) {
        self.retie(|ties| ties.retain(|t| t.0 != tid && t.1 != tid));
    }

    /// Change which threads share a queue (`Input::attached`), and take the
    /// active windows, the focus and the foreground along to the queues the
    /// threads have then.
    ///
    /// Where queues with an active window each are joined, the newest
    /// thread's stays active, with its focus, whichever thread attached and
    /// whichever window was in front or activated last. If one of them was
    /// in front, the one that stays is now. Another one's active window
    /// hears that it isn't active any more when its thread next looks for
    /// messages (`EV_LEFT`). All that is as on Windows 98 SE
    /// (fixtures/probe-thread-activation, `joins.c`). A queue that has yet
    /// to hear that it isn't in front any more (`EV_DEACTIVATE`) comes after
    /// the others here, which no probe tried. Where a queue is split, each part
    /// keeps the active window and the focus that are its own threads', and
    /// the foreground goes with the active window.
    fn retie(&mut self, change: impl FnOnce(&mut Vec<(u32, u32, u32)>)) {
        // Each thread concerned, with its queue before and after.
        let mut threads: Vec<(u32, u32, u32)> = Vec::new();
        let ends = |ties: &[(u32, u32, u32)]| -> Vec<u32> {
            ties.iter().flat_map(|&(from, to, _)| [from, to]).collect()
        };
        for own in ends(&self.input.attached) {
            if !threads.iter().any(|t| t.0 == own) {
                threads.push((own, self.input.group_key(own), 0));
            }
        }
        change(&mut self.input.attached);
        for own in ends(&self.input.attached) {
            if !threads.iter().any(|t| t.0 == own) {
                threads.push((own, own, 0));
            }
        }
        for t in &mut threads {
            t.2 = self.input.group_key(t.0);
        }
        let after = |own: u32| threads.iter().find(|t| t.0 == own).map(|t| t.2);
        // The queue after of the thread of the window `hwnd`.
        let of_window = |state: &State, hwnd: u32| {
            let w = state.window(hwnd)?;
            after(state.own_queue(w.pid, w.tid))
        };
        let distinct = |mut keys: Vec<u32>| {
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        let old_keys = distinct(threads.iter().map(|t| t.1).collect());
        let new_keys = distinct(threads.iter().map(|t| t.2).collect());
        let old: Vec<Activation> = old_keys.iter().map(|&k| self.activation(k)).collect();
        let front = self.input.foreground;
        let mut left = Vec::new();
        let mut new = Vec::new();
        for &key in &new_keys {
            let from_old = |a: &&Activation| threads.iter().any(|t| t.1 == a.queue && t.2 == key);
            let mut parts: Vec<Activation> = (old_keys.iter().zip(&old))
                .map(|(&queue, a)| Activation { queue, ..*a })
                .filter(|a| from_old(&a))
                .map(|a| {
                    let own = |hwnd: u32| {
                        if of_window(self, hwnd) == Some(key) {
                            hwnd
                        } else {
                            0
                        }
                    };
                    let (active, focus) = (own(a.active), own(a.focus));
                    Activation { active, focus, ..a }
                })
                .collect();
            let leaves = |queue: u32| {
                let events = self.queues.iter().map(|q| q.activation);
                events
                    .filter(|e| e[0] == EV_DEACTIVATE)
                    .any(|e| e[3] == queue)
            };
            // Threads get their IDs in ascending order.
            let thread = |hwnd: u32| self.window(hwnd).map_or(0, |w| w.tid);
            parts.sort_by_key(|a| {
                let newest = std::cmp::Reverse(thread(a.active));
                let late = leaves(a.queue);
                (
                    a.active == 0,
                    late,
                    newest,
                    a.queue != front,
                    a.queue != key,
                )
            });
            let mut parts = parts.into_iter();
            let kept = parts.next().unwrap_or_default();
            new.push(Activation { queue: key, ..kept });
            left.extend(parts.filter(|a| a.active != 0).map(|a| (a, key)));
        }
        if old_keys.contains(&front) {
            let active = old[old_keys.iter().position(|&k| k == front).unwrap()].active;
            let to = of_window(self, active).or(after(front));
            self.input.foreground = to.unwrap_or(front);
        }
        if let Some(r) = self.input.recentred
            && threads.iter().any(|t| t.1 == r.queue && t.2 != r.queue)
        {
            self.input.recentred = None;
        }
        let queues = &mut self.input.queues;
        queues.retain(|a| !old_keys.contains(&a.queue) && !new_keys.contains(&a.queue));
        queues.extend(new);
        for q in &mut self.queues {
            if q.activation[0] != 0 && old_keys.contains(&q.activation[3]) {
                let of = q.activation[3];
                q.activation[3] = after(q.tid).or(after(of)).unwrap_or(of);
            }
        }
        for (a, key) in left {
            if let Some(tid) = self.window(a.active).map(|w| w.tid) {
                self.queue_mut(tid).activation = [EV_LEFT, a.active, a.focus, key];
            }
        }
    }
}

/// SetFocus(hwnd): the window that had the focus. Its top-level window
/// is activated first. Only a window of the running thread's queue can
/// get it.
pub fn set_focus(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let queue = current_queue(cpu);
    let state = user(cpu);
    let previous = state.activation(queue).focus;
    if hwnd != 0 {
        if hwnd == previous {
            return Some(previous);
        }
        if !state.is_window(hwnd) {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(0);
        }
        if state.window_queue(hwnd) != queue {
            return Some(0);
        }
        // Not a minimized or disabled window, or one in one.
        let mut top = hwnd;
        loop {
            let Some(w) = state.window(top) else {
                return Some(0);
            };
            if w.style & (WS_MINIMIZE | WS_DISABLED) != 0 {
                return Some(0);
            }
            if w.parent == DESKTOP || w.parent == 0 || !window::is_child_style(w.style) {
                break;
            }
            top = w.parent;
        }
        let vars = vec![K_FOCUS, hwnd, previous, top];
        return task::start(cpu, TASK_INPUT, vars, 0);
    }
    if previous == 0 {
        return Some(0);
    }
    task::start(cpu, TASK_INPUT, vec![K_FOCUS, 0, previous, 0], 0)
}

fn focus_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (hwnd, top) = (t.var(1), t.var(3));
    let queue = current_queue(cpu);
    loop {
        match t.step {
            0 => {
                // The CBT hook may refuse the change.
                if super::hook::has(cpu, super::window::WH_CBT) {
                    let previous = t.var(2);
                    let (cbt, code) = (super::window::WH_CBT, super::window::HCBT_SETFOCUS);
                    return super::hook::call(cpu, cbt, code, hwnd, previous, 9);
                }
                t.step = 10;
            }
            9 => {
                if value != 0 {
                    return Next::Done(0);
                }
                t.step = 10;
            }
            10 => {
                // The SetActiveWindow(top) that USER does here, but
                // without the focus the activation would give `top`: a
                // dialog would select the text of the control it gives it
                // (Windows 98 doesn't, nor does Wine). SetActiveWindow
                // leaves a child window, or one of another queue, as it
                // is, and then the focus stays where it was (step 1).
                let state = user(cpu);
                let activatable = state.window(top).is_some_and(|w| {
                    w.style & (WS_POPUP | WS_CHILD) != WS_CHILD
                        && state.window_queue(top) == queue
                });
                if hwnd != 0 && top != active(cpu) && activatable {
                    let mut flags = F_NOFOCUS | launcher_foreground(cpu, top);
                    // Behind, a queue without an active window has its
                    // windows hear that their program is active, too
                    // (fixtures/probe-show-other-thread, `own 9`).
                    if active(cpu) == 0 && user(cpu).input.foreground != queue {
                        flags |= F_SWITCHED;
                    }
                    let args = [top, flags, 0];
                    return Next::call(address_of(cpu, "ActivateInQueue"), &args, 1);
                }
                t.step = 1;
            }
            1 => {
                let state = user(cpu);
                let a = state.activation(queue);
                if hwnd != 0 && (!state.is_window(hwnd) || top != a.active) {
                    return Next::Done(0);
                }
                let previous = a.focus;
                t.set(2, previous);
                if previous == hwnd {
                    return Next::Done(previous);
                }
                state.activation_mut(queue).focus = hwnd;
                if state.is_window(previous) {
                    return activate_send(cpu, previous, WM_KILLFOCUS, hwnd, 0, 2);
                }
                t.step = 2;
            }
            2 => {
                let state = user(cpu);
                let previous = t.var(2);
                if state.activation(queue).focus != hwnd || !state.is_window(hwnd) {
                    return Next::Done(previous);
                }
                return activate_send(cpu, hwnd, WM_SETFOCUS, previous, 0, 3);
            }
            _ => return Next::Done(t.var(2)),
        }
    }
}

/// A new process can take the foreground even from a third program
/// and even for a hidden window. A click there after the launch makes
/// the same activation stay behind (fixtures/probe-ddraw-launcher on
/// Windows 98 SE). Bob the Builder activates its window through
/// DirectDraw before acquiring the foreground mouse. Waiting for
/// ShowWindow loses that acquisition.
///
/// So can a thread whose window in front was destroyed or hidden, once,
/// after a click in the program that got the foreground too
/// (`Input::closed_front`, fixtures/probe-second-window). F1 Championship
/// Season 2000's registration program closes its first dialog, gives a
/// control of the hidden second one the focus and then shows it, which
/// stayed behind the setup that covers the screen.
///
/// A window takes the foreground from another thread of its process that
/// owns it too: on Windows 98 SE a message box that a second thread
/// opens for the main thread's window comes in front with the keyboard,
/// as does an owned window it activates (fixtures/probe-thread-msgbox).
/// F1 Championship Season 2000's setup waited for a click on its last
/// message boxes, which stayed inactive.
fn launcher_foreground(cpu: &Cpu, hwnd: u32) -> u32 {
    let input = &cpu.bus.win32.user.input;
    if input.launched.contains(&super::current_pid(cpu))
        || input.closed_front.contains(&current_own_queue(cpu))
        || owned_beside_front(cpu, hwnd)
        || joined_to_front(cpu)
        || owns_the_front(cpu)
    {
        F_FOREGROUND
    } else {
        0
    }
}

/// Whether the foreground queue is another thread's and has an owner of
/// `hwnd`'s top-level window, or an owner of that owner and so on. It can
/// be another program's (fixtures/probe-second-window). The owner needn't
/// be the window in front: it may be behind it, be disabled, or be owned
/// by it (fixtures/probe-thread-msgbox, `owned.c`). InstallShield 6's
/// wizard opens its pages for the setup's main window while a disabled
/// popup of the main thread is in front. A window whose owners are all the
/// running thread's own stays behind (`gone.c`). Between a Win16 task and a
/// Win32 program it doesn't apply: no probe has two such programs.
fn owned_beside_front(cpu: &Cpu, hwnd: u32) -> bool {
    let state = &cpu.bus.win32.user;
    let foreground = state.input.foreground;
    let queue = current_queue(cpu);
    if foreground == 0 || foreground == queue || [foreground, queue].contains(&WIN16_QUEUE) {
        return false;
    }
    owned_by_queue(state, hwnd, foreground)
}

/// Whether the running thread owns the window in front, of another program:
/// on Windows 98 SE the two share an input queue, so the thread's own
/// windows come in front when it activates them (cases `s60` and `x60` of
/// fixtures/probe-second-window).
fn owns_the_front(cpu: &Cpu) -> bool {
    let state = &cpu.bus.win32.user;
    let foreground = state.input.foreground;
    let queue = current_queue(cpu);
    foreground != 0
        && foreground != queue
        && ![foreground, queue].contains(&WIN16_QUEUE)
        && queue_pid(cpu, foreground) != super::current_pid(cpu)
        && owned_by_queue(state, state.foreground_window(), queue)
}

/// Whether a window of the queue `queue` owns `hwnd`'s top-level window, or
/// an owner of that one and so on.
fn owned_by_queue(state: &State, hwnd: u32, queue: u32) -> bool {
    let owner = |h: u32| state.window(h).map_or(0, |w| w.owner);
    // More steps than there are windows would be a loop.
    let limit = state.top_levels().len();
    std::iter::successors(Some(owner(state.top_level(hwnd))), |&h| Some(owner(h)))
        .take(limit)
        .take_while(|&h| h != 0)
        .any(|h| state.window_queue(h) == queue)
}

/// Whether the program in front, another than the running one, owns a
/// top-level window of the running thread's (`owned_beside_front`). On
/// Windows 98 SE the two threads share an input queue from then on, and the
/// thread's unowned windows come in front too (cases `ui0` and `uj0` of
/// fixtures/probe-second-window).
fn joined_to_front(cpu: &Cpu) -> bool {
    let state = &cpu.bus.win32.user;
    let (pid, tid) = (super::current_pid(cpu), current_tid(cpu));
    let own = |h: u32| state.window(h).is_some_and(|w| w.owner != 0 && w.tid == tid);
    queue_pid(cpu, state.input.foreground) != pid
        && state
            .top_levels()
            .into_iter()
            .any(|h| own(h) && owned_beside_front(cpu, h))
}

/// Whether the foreground queue is another thread's of the running
/// process.
fn other_thread_in_front(cpu: &Cpu) -> bool {
    let foreground = cpu.bus.win32.user.input.foreground;
    let pid = super::current_pid(cpu);
    foreground != 0
        && foreground != current_queue(cpu)
        && pid != 0
        && queue_pid(cpu, foreground) == pid
}

/// A message box of the running thread, owned by `owner`, has ended. If
/// `owner` is another thread's window of the same process, the running
/// thread's unowned windows open behind from now on (`shown_behind`):
/// Windows 98 SE does so after such a box, whether EndDialog from a
/// timer or Enter closed it, and not after a box with no owner, the main
/// window disabled and enabled again, a thread timer, GetMessage, an
/// owned window or a key (fixtures/probe-thread-msgbox, `first.c` and
/// `msgbox.c`). A box that ends another way (WM_QUIT, its window or its
/// owner destroyed) wasn't probed (#4539).
pub(super) fn message_box_ended(cpu: &mut Cpu, owner: u32) {
    let pid = super::current_pid(cpu);
    let tid = current_tid(cpu);
    // The box still joins the thread's queue with the owner's here.
    let state = user(cpu);
    let queue = state.own_queue(pid, tid);
    let theirs = state.window(owner).map(|w| (w.pid, w.tid));
    let Some((their_pid, their_tid)) = theirs else {
        return;
    };
    if pid == 0 || their_pid != pid || state.own_queue(their_pid, their_tid) == queue {
        return;
    }
    state.opens_behind(pid, queue);
}

/// Whether showing `hwnd`, an unowned top-level window of the running
/// thread's queue, leaves it behind the foreground, active in its queue.
/// On Windows 98 SE a second thread of the program in front shows its
/// unowned windows so, whether they are made visible or shown with
/// ShowWindow, once it has ended a message box owned by a window of
/// another thread of its process (`message_box_ended`), or a window that
/// joined it to such a thread went while that thread's queue stayed in
/// front (`part_gone`). Before that, they
/// come in front in one probe (fixtures/probe-thread-msgbox) and open behind
/// in most cases of another (fixtures/probe-thread-activation, `joins.c`).
/// Here they come in front. A newly started program's windows come in
/// front all the same; no probe ran a box in a child process (#4539).
/// So, as on main, does any window while the foreground queue has no
/// active window and none on its way, which `may_take_foreground` lets
/// any thread take; the probe didn't try that case.
pub(super) fn shown_behind(cpu: &Cpu, hwnd: u32) -> bool {
    let state = &cpu.bus.win32.user;
    let foreground = state.input.foreground;
    let in_front = state.foreground_window() != 0 || activation_pending(state, foreground);
    let queue = current_queue(cpu);
    state.window_queue(hwnd) == queue
        && state.window(hwnd).is_some_and(|w| w.owner == 0)
        && state
            .input
            .boxed
            .contains(&(super::current_pid(cpu), queue))
        && other_thread_in_front(cpu)
        && in_front
        && launcher_foreground(cpu, hwnd) == 0
}

/// SetActiveWindow(hwnd): the window that was active. Only a window of
/// the running thread's queue can be activated. A background queue
/// stays behind unless the program has just started, no queue is in
/// the foreground, or a thread of the same process is in front that has an
/// owner of the window (`launcher_foreground`).
pub fn set_active_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let queue = current_queue(cpu);
    let state = user(cpu);
    let previous = state.activation(queue).active;
    if hwnd != 0 {
        let Some(w) = state.window(hwnd) else {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(0);
        };
        if w.style & (WS_POPUP | WS_CHILD) == WS_CHILD {
            return get_active_window(cpu, &[]);
        }
        if state.window_queue(hwnd) != queue {
            return Some(0);
        }
    }
    if hwnd == previous && (hwnd == 0 || state.input.foreground != 0) {
        return Some(previous);
    }
    start_activation(cpu, hwnd, launcher_foreground(cpu, hwnd), 0)
}

/// ActivateInQueue(hwnd, flags, thread), an internal function: `hwnd`
/// becomes the active window of the running thread's queue, which
/// F_FOREGROUND in `flags` brings to the foreground; with F_SWITCHED
/// the foreground came to the queue from `thread`'s; with F_NOFOCUS
/// the activation gives `hwnd` no focus. It doesn't check the window as
/// SetActiveWindow does.
pub fn activate_in_queue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start_activation(cpu, args[0], args[1], args[2])
}

fn start_activation(cpu: &mut Cpu, hwnd: u32, flags: u32, other: u32) -> Option<u32> {
    let previous = active(cpu);
    let vars = vec![K_ACTIVATE, hwnd, previous, 0, 0, flags, other];
    // Room for the CBTACTIVATESTRUCT that a CBT hook gets.
    let scratch = if super::hook::has(cpu, window::WH_CBT) {
        8
    } else {
        0
    };
    task::start(cpu, TASK_INPUT, vars, scratch)
}

/// The places of the activation's variables: whether WM_QUERYNEWPALETTE
/// was sent, the place in the list of WM_ACTIVATEAPP messages to send
/// (after them, the window a disabled one takes the focus from), the
/// flags, the thread the foreground came from, and the list, three words
/// a message.
const A_PALETTE: usize = 3;
const A_AT: usize = 4;
const A_FLAGS: usize = 5;
const A_OTHER: usize = 6;
const A_LIST: usize = 7;

/// Whether activating `hwnd` with `flags` in the queue `queue`, whose
/// active window is `previous`, while `from` is the foreground queue,
/// changes the active window or the foreground. The foreground comes to
/// the queue with F_FOREGROUND, or when no queue has it. Only such an
/// activation asks the CBT hook, which can refuse it (`activate_step`).
fn activation_changes(from: u32, queue: u32, hwnd: u32, previous: u32, flags: u32) -> bool {
    let take = flags & F_FOREGROUND != 0 || from == 0;
    hwnd != previous || (take && from != queue)
}

fn iconic(state: &State, hwnd: u32) -> u32 {
    if state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_MINIMIZE != 0)
    {
        0x20
    } else {
        0
    }
}

/// An activation message for `hwnd`: sent, or to a window of another
/// input queue queued without waiting for it, as its thread may be
/// waiting for this one. To a thread that shares the running one's queue
/// (AttachThreadInput, or an owned or child window: `join_owner`) it is
/// sent, as Windows 98 SE does (fixtures/probe-thread-activation): its
/// window has handled the message before the activation goes on. Queued,
/// the messages came after it and could be overtaken by the next.
/// Windows 3.1 sends a task's window its WM_NCACTIVATE, WM_ACTIVATE and
/// WM_ACTIVATEAPP too, and a task that waits for a message or a reply
/// takes a message sent to it meanwhile: the Metal Marines CD's launcher
/// handled the WM_ACTIVATE of its own activation after the Video for
/// Windows setup's dialog had been activated, and the SetFocus to its
/// child window that it answers with took the activation back from the
/// dialog. A client task's window (one that 16-bit code a Win32 process
/// called made, flat.rs) still gets them queued: between calls its thread
/// waits in Win16Serve, which takes no message sent to it, and the
/// activation would wait for ever.
fn activate_send(cpu: &mut Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32, step: u16) -> Next {
    let queue = current_queue(cpu);
    let state = user(cpu);
    let tid = state.window(hwnd).map_or(0, |w| w.tid);
    let shared = state.window_queue(hwnd) == queue;
    let me = current_tid(cpu);
    let win32 = &cpu.bus.win32;
    let waits = (shared || crate::win16::task::both_tasks(win32, me, tid))
        && !crate::win16::flat::is_client(win32, tid);
    if tid != me && !waits {
        let args = [hwnd, msg, wp, lp];
        return Next::call(address_of(cpu, "SendNotifyMessageA"), &args, step);
    }
    // A thread that doesn't wait for messages may never look for them, and
    // this wait then never ends, as on Windows (fixtures/
    // probe-thread-activation, `tied.c`). The log's last line says why.
    let takes_sent = |win32: &crate::win32::Win32| {
        let (p, t) = crate::win32::thread::find(win32, tid)?;
        let wait = win32.processes[p].threads[t].wait.as_ref()?;
        Some(wait.queue.as_ref()?.mask & super::message::QS_SENDMESSAGE != 0)
    };
    if tid != me && queue != WIN16_QUEUE && takes_sent(win32) != Some(true) {
        cpu.bus.log_string(&format!(
            "[USER] Thread {me:#x} waits until thread {tid:#x} looks for messages: \
             {msg:#06x} to window {hwnd:#x}, whose input queue it shares"
        ));
    }
    window::send(cpu, hwnd, msg, wp, lp, step)
}

/// The application of the window `hwnd` for WM_ACTIVATEAPP: its
/// thread, or `winhelp::APP` for a top-level window of the help viewer
/// or one that the viewer's windows own, as the viewer is a program of
/// its own on Windows (`winhelp::is_viewer_window`); 0 for no window.
fn app_of(state: &State, hwnd: u32) -> u32 {
    match state.window(hwnd) {
        Some(_) if super::winhelp::is_viewer_window(state, hwnd) => super::winhelp::APP,
        Some(w) => w.tid,
        None => 0,
    }
}

/// The top-level windows of the application `app` (`app_of`), each with
/// WM_ACTIVATEAPP's wParam and lParam, for an activation's list.
fn activate_app_list(state: &State, app: u32, wp: u32, lp: u32, list: &mut Vec<u32>) {
    if app == 0 {
        return;
    }
    for top in state.top_levels() {
        if app_of(state, top) == app {
            list.extend([top, wp, lp]);
        }
    }
}

fn activate_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (hwnd, previous) = (t.var(1), t.var(2));
    let queue = current_queue(cpu);
    loop {
        match t.step {
            0 => {
                // The CBT hook is asked first, with HCBT_ACTIVATE and a
                // CBTACTIVATESTRUCT (fMouse, hWndActive), for an
                // activation that changes the active window or the
                // foreground. A nonzero answer stops it before anything
                // changes, and the window that was active stays so, as
                // on Windows 98 SE (fixtures/probe-cbt-activate).
                let state = user(cpu);
                let flags = t.var(A_FLAGS);
                let from = state.input.foreground;
                if hwnd != 0
                    && activation_changes(from, queue, hwnd, previous, flags)
                    && t.scratch != 0
                    && state.is_window(hwnd)
                    && super::hook::has(cpu, window::WH_CBT)
                {
                    let mouse = (flags & F_CLICK != 0) as u32;
                    write_words(cpu, t.scratch, &[mouse, previous]);
                    let code = window::HCBT_ACTIVATE;
                    return super::hook::call(cpu, window::WH_CBT, code, hwnd, t.scratch, 50);
                }
                t.step = 51;
            }
            50 => {
                if value != 0 {
                    return Next::Done(previous);
                }
                t.step = 51;
            }
            51 => {
                // The queue comes to the foreground: the one that was
                // there learns it when its thread next looks for
                // messages.
                let state = user(cpu);
                let mut flags = t.var(A_FLAGS);
                let from = state.input.foreground;
                let take = flags & F_FOREGROUND != 0 || from == 0;
                if hwnd != 0 && take && from != queue {
                    let other = state.window(state.foreground_window()).map_or(0, |w| w.tid);
                    state.input.foreground = queue;
                    cancel_activation(state, queue);
                    flags |= F_SWITCHED;
                    t.set(A_FLAGS, flags);
                    t.set(A_OTHER, other);
                    if from != 0 {
                        let tid = current_tid(cpu);
                        post_activation(cpu, from, EV_DEACTIVATE, 0, tid);
                    }
                }
                // An activation that may take the foreground, the thread's
                // own or a user's click, uses up its right to
                // (`Input::closed_front`). One that another program asked
                // for comes without F_FOREGROUND and doesn't.
                if hwnd != 0 && flags & F_FOREGROUND != 0 {
                    let own = current_own_queue(cpu);
                    let used = user(cpu).input.use_closed_front(own);
                    if used && flags & F_SWITCHED != 0 {
                        cpu.bus.log_string(&format!(
                            "[W32] Window {hwnd:08X} comes in front, where its program had one before"
                        ));
                    }
                }
                if hwnd != 0 && from == queue {
                    // An activation that another thread of the queue still
                    // had to do would take this one back.
                    let tid = current_tid(cpu);
                    for q in &mut user(cpu).queues {
                        let [kind, _, _, of] = q.activation;
                        if q.tid != tid && of == queue && matches!(kind, EV_ACTIVATE | EV_SELECT) {
                            q.activation = [0; 4];
                        }
                    }
                }
                if hwnd == previous && flags & F_SWITCHED == 0 {
                    return Next::Done(previous);
                }
                if previous != hwnd && user(cpu).is_window(previous) {
                    let wp = FALSE | iconic(user(cpu), previous) << 16;
                    return activate_send(cpu, previous, WM_NCACTIVATE, wp, hwnd, 1);
                }
                t.step = 2;
            }
            1 => {
                let state = user(cpu);
                if state.is_window(previous) {
                    let wp = WA_INACTIVE | iconic(state, previous) << 16;
                    return activate_send(cpu, previous, WM_ACTIVATE, wp, hwnd, 2);
                }
                t.step = 2;
            }
            2 => {
                let state = user(cpu);
                if hwnd != 0 && !state.is_window(hwnd) {
                    return Next::Done(previous);
                }
                state.activation_mut(queue).active = hwnd;
                if state.input.foreground == queue {
                    activated_in_front(state, hwnd);
                }
                if hwnd != 0 {
                    // Track the most recently activated popup on the
                    // root owner for GetLastActivePopup
                    // (fixtures/probe-min-disabled, P2b/P3c/E3a/E3c).
                    let mut root = hwnd;
                    let mut depth = 0;
                    while depth < 32 {
                        let next = state.window(root).map_or(0, |w| w.owner);
                        if next == 0 {
                            break;
                        }
                        root = next;
                        depth += 1;
                    }
                    if let Some(w) = state.window_mut(root) {
                        w.last_popup = hwnd;
                    }
                }
                // In the foreground the window comes to the top.
                let first = state.top_levels().into_iter().find(|&h| {
                    state
                        .window(h)
                        .is_some_and(|w| w.ex_style & WS_EX_TOPMOST == 0 || h == hwnd)
                });
                let is_top = state.window(hwnd).is_some_and(|w| !window::is_child_style(w.style));
                let foreground = state.input.foreground == queue;
                if hwnd != 0 && is_top && foreground && first != Some(hwnd) {
                    let args = [
                        hwnd,
                        HWND_TOP,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                    ];
                    return Next::call(address_of(cpu, "SetWindowPos"), &args, 3);
                }
                t.step = 3;
            }
            3 => {
                // On a palette device (a desktop of 256 colours, or an
                // 8-bit mode DirectDraw set) the window may realize its
                // palette in the foreground: WM_QUERYNEWPALETTE, once.
                if t.var(A_PALETTE) == 0
                    && crate::win32::gdi32::palette::palette_device(cpu)
                    && user(cpu).is_window(hwnd)
                    && user(cpu).input.foreground == queue
                {
                    t.set(A_PALETTE, 1);
                    return activate_send(cpu, hwnd, WM_QUERYNEWPALETTE, 0, 0, 3);
                }
                // WM_ACTIVATEAPP: to the thread the foreground came to;
                // in the foreground queue when the active window's thread
                // changes, as when a window is activated where none was,
                // or between the Win16 tasks in the queue they share. The
                // help viewer's windows count as another thread's
                // (`app_of`).
                let state = user(cpu);
                let old_app = app_of(state, previous);
                let new_app = app_of(state, hwnd);
                let in_front = state.input.foreground == queue;
                let mut list = Vec::new();
                if t.var(A_FLAGS) & F_SWITCHED != 0 {
                    activate_app_list(state, new_app, TRUE, t.var(A_OTHER), &mut list);
                } else if old_app != new_app && (old_app != 0 || in_front) {
                    activate_app_list(state, old_app, FALSE, new_app, &mut list);
                    activate_app_list(state, new_app, TRUE, old_app, &mut list);
                }
                for (i, v) in list.into_iter().enumerate() {
                    t.set(A_LIST + i, v);
                }
                t.set(A_AT, 0);
                t.step = 4;
            }
            4 => {
                let at = t.var(A_AT) as usize;
                if A_LIST + 3 * at + 2 < t.vars.len() {
                    t.set(A_AT, at as u32 + 1);
                    let (h, wp, lp) = (
                        t.var(A_LIST + 3 * at),
                        t.var(A_LIST + 3 * at + 1),
                        t.var(A_LIST + 3 * at + 2),
                    );
                    if user(cpu).is_window(h) {
                        return activate_send(cpu, h, WM_ACTIVATEAPP, wp, lp, 4);
                    }
                    continue;
                }
                t.step = 5;
            }
            5 => {
                let state = user(cpu);
                if state.is_window(hwnd) {
                    let foreground = (state.input.foreground == queue) as u32;
                    let wp = foreground | iconic(state, hwnd) << 16;
                    return activate_send(cpu, hwnd, WM_NCACTIVATE, wp, previous, 6);
                }
                t.step = 7;
            }
            6 => {
                let state = user(cpu);
                if state.is_window(hwnd) {
                    let code = if t.var(A_FLAGS) & F_CLICK != 0 {
                        WA_CLICKACTIVE
                    } else {
                        WA_ACTIVE
                    };
                    let wp = code | iconic(state, hwnd) << 16;
                    return activate_send(cpu, hwnd, WM_ACTIVATE, wp, previous, 7);
                }
                t.step = 7;
            }
            7 => {
                // The focus goes into the active window.
                let state = user(cpu);
                let a = state.activation(queue);
                let focus = a.focus;
                if a.active == hwnd
                    && t.var(A_FLAGS) & F_NOFOCUS == 0
                    && (focus == 0 || hwnd == 0 || state.top_level(focus) != hwnd)
                    && (hwnd != 0 || focus != 0)
                {
                    let style = state.window(hwnd).map_or(0, |w| w.style);
                    if style & WS_DISABLED == 0 {
                        return Next::call(address_of(cpu, "SetFocus"), &[hwnd], 8);
                    }
                    // SetFocus refuses a disabled window, but activating
                    // one gives it the focus on Windows 98 SE, without
                    // asking the CBT hook, and takes it from every window
                    // if the disabled one is minimized
                    // (fixtures/probe-propsheet-close, S1, S4, S19 and
                    // S22).
                    let new = if style & WS_MINIMIZE != 0 { 0 } else { hwnd };
                    t.set(A_AT, focus);
                    state.activation_mut(queue).focus = new;
                    if state.is_window(focus) {
                        return activate_send(cpu, focus, WM_KILLFOCUS, new, 0, 9);
                    }
                    t.step = 9;
                } else {
                    return Next::Done(previous);
                }
            }
            9 => {
                let state = user(cpu);
                if state.activation(queue).focus == hwnd && state.is_window(hwnd) {
                    let from = t.var(A_AT);
                    return activate_send(cpu, hwnd, WM_SETFOCUS, from, 0, 10);
                }
                return Next::Done(previous);
            }
            _ => return Next::Done(previous),
        }
    }
}

/// DeactivateQueue(thread), an internal function: the foreground went
/// from the running thread's queue to `thread`'s. The active window is
/// deactivated, the thread's top-level windows get WM_ACTIVATEAPP, and
/// the queue is left with no active window and no focus, as Windows
/// leaves a queue in the background.
///
/// With `LEFT_QUEUE` for the thread, the window of the running thread's
/// `EV_LEFT` alone is deactivated.
pub fn deactivate_queue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let event = &mut user(cpu).queue_mut(tid).activation;
    if args[0] == LEFT_QUEUE {
        let [_, hwnd, focus, _] = std::mem::take(event);
        return task::start(cpu, TASK_INPUT, vec![K_LEFT, hwnd, focus, 0], 0);
    }
    task::start(cpu, TASK_INPUT, vec![K_DEACTIVATE, args[0], 0, 0], 0)
}

/// The places of DeactivateQueue's variables: the active window, the
/// place in the list of WM_ACTIVATEAPP messages, and the list.
const D_ACTIVE: usize = 2;
const D_AT: usize = 3;
const D_LIST: usize = 4;

fn deactivate_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let other = t.var(1);
    let queue = current_queue(cpu);
    loop {
        match t.step {
            0 => {
                let state = user(cpu);
                if state.input.foreground == queue {
                    // It came back before its thread looked.
                    return Next::Done(0);
                }
                let active = state.activation(queue).active;
                t.set(D_ACTIVE, active);
                if state.is_window(active) {
                    let wp = FALSE | iconic(state, active) << 16;
                    return activate_send(cpu, active, WM_NCACTIVATE, wp, 0, 1);
                }
                t.step = 2;
            }
            1 => {
                let state = user(cpu);
                let active = t.var(D_ACTIVE);
                if state.is_window(active) {
                    let wp = WA_INACTIVE | iconic(state, active) << 16;
                    let to = state.foreground_window();
                    return activate_send(cpu, active, WM_ACTIVATE, wp, to, 2);
                }
                t.step = 2;
            }
            2 => {
                let running = current_tid(cpu);
                let state = user(cpu);
                let app = match app_of(state, t.var(D_ACTIVE)) {
                    0 => running,
                    app => app,
                };
                let mut list = Vec::new();
                activate_app_list(state, app, FALSE, other, &mut list);
                for (i, v) in list.into_iter().enumerate() {
                    t.set(D_LIST + i, v);
                }
                t.step = 3;
            }
            3 => {
                let at = t.var(D_AT) as usize;
                if D_LIST + 3 * at + 2 < t.vars.len() {
                    t.set(D_AT, at as u32 + 1);
                    let (h, wp, lp) = (
                        t.var(D_LIST + 3 * at),
                        t.var(D_LIST + 3 * at + 1),
                        t.var(D_LIST + 3 * at + 2),
                    );
                    if user(cpu).is_window(h) {
                        return activate_send(cpu, h, WM_ACTIVATEAPP, wp, lp, 3);
                    }
                    continue;
                }
                t.step = 4;
            }
            4 => {
                let state = user(cpu);
                if state.input.foreground == queue {
                    return Next::Done(0);
                }
                let a = state.activation_mut(queue);
                if a.active == t.var(D_ACTIVE) {
                    a.active = 0;
                }
                let focus = std::mem::take(&mut a.focus);
                if state.is_window(focus) {
                    return activate_send(cpu, focus, WM_KILLFOCUS, 0, 0, 5);
                }
                return Next::Done(0);
            }
            _ => return Next::Done(0),
        }
    }
}

/// The steps of `EV_LEFT`: the messages for a window that was active, and
/// for the one that had the focus. Its variables are the window, the focus,
/// the place in the list of WM_ACTIVATEAPP messages, and the list.
fn left_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    const LIST: usize = 4;
    let (hwnd, focus) = (t.var(1), t.var(2));
    loop {
        let state = user(cpu);
        let to = state.active_of(hwnd);
        let there = state.is_window(hwnd) && to != hwnd;
        match t.step {
            0 | 1 if !there => t.step = 4,
            0 => {
                let wp = FALSE | iconic(state, hwnd) << 16;
                return activate_send(cpu, hwnd, WM_NCACTIVATE, wp, to, 1);
            }
            1 => {
                let mut list = Vec::new();
                let (old, new) = (app_of(state, hwnd), app_of(state, to));
                if old != new {
                    activate_app_list(state, old, FALSE, new, &mut list);
                }
                for (i, v) in list.into_iter().enumerate() {
                    t.set(LIST + i, v);
                }
                let wp = WA_INACTIVE | iconic(state, hwnd) << 16;
                return activate_send(cpu, hwnd, WM_ACTIVATE, wp, to, 3);
            }
            3 => {
                let at = LIST + 3 * t.var(3) as usize;
                if at + 2 >= t.vars.len() {
                    t.step = 4;
                    continue;
                }
                t.set(3, t.var(3) + 1);
                let (h, wp, lp) = (t.var(at), t.var(at + 1), t.var(at + 2));
                if state.is_window(h) {
                    return activate_send(cpu, h, WM_ACTIVATEAPP, wp, lp, 3);
                }
            }
            4 => {
                let now = state.focus_of(focus);
                if state.is_window(focus) && now != focus {
                    return activate_send(cpu, focus, WM_KILLFOCUS, 0, 0, 5);
                }
                return Next::Done(0);
            }
            _ => return Next::Done(0),
        }
    }
}

/// A task that deactivates the running thread's queue (`deactivate`,
/// with the thread the foreground went to) and then activates a window
/// in it (`activate`: the window, the flags and the thread, as
/// ActivateInQueue has them), and returns `result`.
fn start_switch(
    cpu: &mut Cpu,
    result: u32,
    deactivate: Option<u32>,
    activate: Option<[u32; 3]>,
) -> Option<u32> {
    let [d, other] = deactivate.map_or([0, 0], |tid| [1, tid]);
    let [a, hwnd, flags, from] = activate.map_or([0; 4], |[h, f, o]| [1, h, f, o]);
    let vars = vec![K_SWITCH, result, d, other, a, hwnd, flags, from];
    task::start(cpu, TASK_INPUT, vars, 0)
}

fn switch_step(cpu: &Cpu, t: &mut Task) -> Next {
    loop {
        match t.step {
            0 => {
                t.step = 1;
                if t.var(2) != 0 {
                    return Next::call(address_of(cpu, "DeactivateQueue"), &[t.var(3)], 1);
                }
            }
            1 => {
                t.step = 2;
                if t.var(4) != 0 {
                    // The active window and the foreground queue before
                    // the activation, to tell a refusal (below).
                    t.set(S_ACTIVE, active(cpu));
                    t.set(S_FOREGROUND, cpu.bus.win32.user.input.foreground);
                    let args = [t.var(5), t.var(6), t.var(7)];
                    return Next::call(address_of(cpu, "ActivateInQueue"), &args, 2);
                }
            }
            // SetForegroundWindow fails when a CBT hook refused the
            // activation (fixtures/probe-cbt-activate).
            _ if t.var(4) != 0 && switch_refused(cpu, t) => return Next::Done(FALSE),
            _ => return Next::Done(t.var(1)),
        }
    }
}

/// The places of the switch's variables after the eight that
/// `start_switch` sets: the active window and the foreground queue
/// before its activation.
const S_ACTIVE: usize = 8;
const S_FOREGROUND: usize = 9;

/// Whether the switch `t`'s activation was refused: it was to change the
/// active window or the foreground (`activation_changes`), and neither
/// changed. So a refused activation of the window that was already
/// active in a background queue counts, and an activation whose
/// messages activate another window in its place doesn't.
fn switch_refused(cpu: &Cpu, t: &Task) -> bool {
    let (hwnd, flags) = (t.var(5), t.var(6));
    let (before, from) = (t.var(S_ACTIVE), t.var(S_FOREGROUND));
    activation_changes(from, current_queue(cpu), hwnd, before, flags)
        && active(cpu) == before
        && cpu.bus.win32.user.input.foreground == from
}

/// SetForegroundWindow(hwnd): its top-level window becomes the active
/// window of its queue, and the queue comes to the foreground, if the
/// running thread may bring it there (`may_bring_own_in_front` for a
/// window of its own queue, `may_take_foreground` for another's). When it
/// may not, the call fails; a window of the thread's own queue is then
/// activated in it, behind the foreground. Another thread's window is
/// activated by its thread, when it next looks for messages.
pub fn set_foreground_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let state = user(cpu);
    if !state.is_window(hwnd) {
        return Some(FALSE);
    }
    let top = state.top_level(hwnd);
    // The desktop's: no queue.
    let target = state.window_queue(top);
    let from = state.input.foreground;
    let queue = current_queue(cpu);
    if target == queue && target != 0 {
        if may_bring_own_in_front(cpu, top) {
            return start_switch(cpu, TRUE, None, Some([top, F_FOREGROUND, 0]));
        }
        return start_switch(cpu, FALSE, None, Some([top, 0, 0]));
    }
    if target == from && target != 0 {
        post_activation(cpu, target, EV_SELECT, top, 0);
        return Some(TRUE);
    }
    if !may_take_foreground(cpu) {
        return Some(FALSE);
    }
    // Passing the foreground to another process gives up a new
    // program's permission. Naming the window already in front does
    // not (cases B, C, E and R of fixtures/probe-ddraw-launcher).
    let pid = super::current_pid(cpu);
    if target != from && target != 0 && queue_pid(cpu, target) != pid {
        let own = current_own_queue(cpu);
        let input = &mut user(cpu).input;
        input.launched.retain(|&id| id != pid);
        // So does what a closed window gave the thread (cases `nz0` and
        // `sz0` of fixtures/probe-second-window).
        input.use_closed_front(own);
    }
    let state = user(cpu);
    let from_tid = state.window(state.foreground_window()).map_or(0, |w| w.tid);
    let to_tid = state.window(top).map_or(0, |w| w.tid);
    state.input.foreground = target;
    if target != 0 {
        post_activation(cpu, target, EV_ACTIVATE, top, from_tid);
    }
    if from == queue {
        return start_switch(cpu, TRUE, Some(to_tid), None);
    }
    if from != 0 {
        post_activation(cpu, from, EV_DEACTIVATE, 0, to_tid);
    }
    Some(TRUE)
}

/// Whether `h` is a top-level window that can become active when another
/// goes: shown, enabled, not minimized and not a tool window.
fn can_activate(state: &State, h: u32) -> bool {
    state.window(h).is_some_and(|w| {
        w.style & (WS_VISIBLE | WS_DISABLED | WS_MINIMIZE) == WS_VISIBLE
            && w.ex_style & WS_EX_TOOLWINDOW == 0
            && !window::is_child_style(w.style)
    })
}

/// Same as `can_activate`, allowing minimized windows (including tool
/// windows) as a fallback when no non-minimized window can be activated,
/// or when activating a destroyed popup's minimized owner
/// (fixtures/probe-min-disabled, P2a/E2a/E2b/E2c).
fn can_activate_minimized(state: &State, h: u32) -> bool {
    state.window(h).is_some_and(|w| {
        w.style & (WS_VISIBLE | WS_DISABLED) == WS_VISIBLE && !window::is_child_style(w.style)
    })
}

/// Whether `owner` has a top-level owned popup that is enabled and either
/// visible or hidden with its minimized owner.
fn has_enabled_owned_popup(state: &State, owner: u32) -> bool {
    state.top_levels().into_iter().any(|h| {
        if h == owner {
            return false;
        }
        let Some(w) = state.window(h) else {
            return false;
        };
        if w.style & WS_DISABLED != 0
            || (w.style & WS_VISIBLE == 0 && w.flags & window::HIDDEN_BY_OWNER == 0)
        {
            return false;
        }
        window::owned_by(state, h, owner)
    })
}

/// Handle a left button press on a minimized disabled owner window: on a
/// double-click, schedule `ShowWindow(hwnd, SW_RESTORE)` on its thread so
/// the owner and its hidden modal popup can be restored without a taskbar.
fn restore_minimized_disabled_click(cpu: &mut Cpu, hwnd: u32, time: u32, x: i32, y: i32) {
    let state = user(cpu);
    let [last_msg, last_hwnd, last_time, lx, ly] = state.input.last_click;
    let (lx, ly) = (lx as i32, ly as i32);
    let near = (x - lx).abs() <= metric(36) / 2 && (y - ly).abs() <= metric(37) / 2;
    if last_msg == WM_LBUTTONDOWN
        && last_hwnd == hwnd
        && time.wrapping_sub(last_time) <= DOUBLE_CLICK_MS
        && near
    {
        state.input.last_click = [0; 5];
        let pid = state.window(hwnd).map_or(0, |w| w.pid);
        if pid != 0 {
            state.input.last_input = pid;
        }
        let queue = state.window_queue(hwnd);
        // Do not overwrite a pending EV_DEACTIVATE on the target queue.
        if !state
            .queues
            .iter()
            .any(|q| q.activation[0] == EV_DEACTIVATE && q.activation[3] == queue)
        {
            post_activation(cpu, queue, EV_RESTORE, hwnd, 0);
        }
    } else {
        state.input.last_click = [WM_LBUTTONDOWN, hwnd, time, x as u32, y as u32];
    }
}

/// ActivateOtherWindow(hwnd, how): `hwnd`, the running thread's active
/// window, is going away (`HIDDEN` and the others say how). Its owner, or
/// the first other top-level window that can be, becomes active. In the
/// foreground that may be another thread's window, whose queue the
/// foreground then goes to; a queue in the background keeps to its own
/// windows. SW_MINIMIZE calls it for another thread's window too. If that
/// is in front, a window of the caller's comes in front (`other_window`),
/// and the window's thread hears that it isn't active any more when it next
/// looks for messages (fixtures/probe-show-other-thread, 12 and 13). With
/// no window to take its place none is in front, where Windows has the
/// taskbar (40).
pub fn activate_other_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, how) = (args[0], args[1]);
    let queue = current_queue(cpu);
    let next = other_window(cpu, hwnd, how);
    let state = user(cpu);
    let target = state.window_queue(next);
    let of = state.window_queue(hwnd);
    if how == MINIMIZED && of != queue && of != 0 {
        if state.input.foreground != of {
            // Another window came in front meanwhile. The queue's own
            // deactivation, which it may still have to do, stands.
            return Some(0);
        }
        if target == of {
            post_activation(cpu, of, EV_SELECT, next, 0);
            return Some(0);
        }
        if target == queue {
            return start_switch(cpu, 0, None, Some([next, F_FOREGROUND, 0]));
        }
        let from_tid = state.window(hwnd).map_or(0, |w| w.tid);
        let to_tid = state.window(next).map_or(0, |w| w.tid);
        state.input.foreground = target;
        if next == 0 {
            activated_in_front(state, 0);
        } else {
            post_activation(cpu, target, EV_ACTIVATE, next, from_tid);
        }
        post_activation(cpu, of, EV_DEACTIVATE, 0, to_tid);
        return Some(0);
    }
    // A window gives its thread nothing if another of the thread's takes its
    // place (`l`, `j`, `q` and `I` of fixtures/probe-second-window), and nor
    // does a dialog or a message box that ends and goes to its owner, of
    // another program too (`d`, `i`). Nor may its hiding have
    // (`hidden_in_front`).
    let to_owner = how == DIALOG_ENDED && state.window(hwnd).is_some_and(|w| w.owner != 0);
    if to_owner || next != 0 && target == queue {
        let own = current_own_queue(cpu);
        user(cpu).input.use_closed_front(own);
    }
    let state = user(cpu);
    if next == 0 || target == queue {
        return start_switch(cpu, 0, None, Some([next, 0, 0]));
    }
    let to_tid = state.window(next).map_or(0, |w| w.tid);
    // Only the queue in front gets another queue's window here
    // (`other_window`), so `hwnd` was in front if it is of this queue. The
    // foreground may go to another program or to another thread of this one
    // (cases `s` and `E` of fixtures/probe-second-window).
    if !to_owner {
        gone_from_front(state, hwnd, queue);
    }
    state.input.foreground = target;
    let tid = current_tid(cpu);
    post_activation(cpu, target, EV_ACTIVATE, next, tid);
    start_switch(cpu, 0, Some(to_tid), None)
}

/// Why a window goes, for ActivateOtherWindow: it is hidden, it is
/// destroyed, it is a dialog that EndDialog ended, or it is minimized.
pub const HIDDEN: u32 = 0;
pub const DESTROYED: u32 = 1;
pub const DIALOG_ENDED: u32 = 2;
pub const MINIMIZED: u32 = 3;

/// The owner that is activated when `hwnd` goes as `how` says, or 0 for
/// none, where `usable` accepts a visible and enabled window. On Windows
/// 98 SE (fixtures/probe-thread-msgbox, `gone.c`) a window that is hidden
/// leaves only its own owner, and one that is destroyed also that
/// window's owner, but none further up. The end of a message box makes its
/// owner active even when that is hidden. A window that is minimized
/// doesn't go to its owner (fixtures/probe-capture-hidden, `nextwin.c`,
/// "A's owner, active before C").
fn next_owner(state: &State, hwnd: u32, how: u32, usable: impl Fn(u32) -> bool) -> u32 {
    let owner_of = |h: u32| state.window(h).map_or(0, |w| w.owner);
    let owner = owner_of(hwnd);
    if how == MINIMIZED {
        return 0;
    }
    if usable(owner) {
        return owner;
    }
    match how {
        DESTROYED => Some(owner_of(owner)).filter(|&h| usable(h)).unwrap_or(0),
        DIALOG_ENDED if state.is_window(owner) && owner != DESKTOP => owner,
        _ => 0,
    }
}

/// The window that was active before `hwnd`, the foreground's active one,
/// or 0 if it can't be active as `hwnd` goes as `how` says; None where
/// there was none, or a dialog ends. Windows 98 SE activates it wherever
/// it is in the Z order, unless `hwnd` is a popup that goes to its owner:
/// also a tool window or a minimized one as `hwnd` hides or is destroyed,
/// but neither as `hwnd` is minimized (fixtures/probe-capture-hidden,
/// `nextwin.c`).
fn before_active(state: &State, hwnd: u32, how: u32) -> Option<u32> {
    let [last, before] = *state.input.fronts;
    let known = last == hwnd && before != 0 && before != hwnd;
    if !known || how == DIALOG_ENDED || state.foreground_window() != hwnd {
        return None;
    }
    let usable = match how {
        MINIMIZED => can_activate(state, before),
        _ => can_activate_minimized(state, before),
    };
    Some(if usable { before } else { 0 })
}

/// Whether `hwnd` is the foreground's active window, no window was active
/// before it, and it isn't a popup whose owner becomes active as `hwnd`
/// goes as `how` says. On Windows the shell's window was active before:
/// `hwnd`'s program then has no active window once `hwnd` hides or is
/// destroyed. Here there is no shell, and another window of the program
/// becomes active.
pub fn first_active(state: &State, hwnd: u32, how: u32) -> bool {
    *state.input.fronts == [hwnd, 0]
        && state.foreground_window() == hwnd
        && !(is_popup(state, hwnd)
            && next_owner(state, hwnd, how, |h| can_activate_minimized(state, h)) != 0)
}

/// Whether `hwnd` has the style WS_POPUP.
fn is_popup(state: &State, hwnd: u32) -> bool {
    state.window(hwnd).is_some_and(|w| w.style & WS_POPUP != 0)
}

/// The window with the capture that gets WM_CANCELMODE as the active
/// window of `queue` hid, was minimized or is destroyed: the program has
/// no active window left, or would have none on Windows
/// (`first_active`). A program behind has none before either, and its
/// window keeps the capture (fixtures/probe-capture-hidden).
pub fn capture_to_cancel(state: &State, queue: u32, first: bool) -> Option<u32> {
    let capture = state.input.capture;
    let lost = first || state.activation(queue).active == 0;
    (lost && capture != 0 && state.window_queue(capture) == queue).then_some(capture)
}

/// The window ActivateOtherWindow activates when `hwnd`, its queue's
/// active window, goes, or 0 for none. A popup that hides or is
/// destroyed goes to its owner. Any other window goes to the one active
/// before it, of any program, even when it has an owner. If that can't be
/// active any more, it goes to the top one in the Z order, or, as it is
/// destroyed, to the next one under it (fixtures/probe-capture-hidden,
/// `nextwin.c`). As SW_MINIMIZE minimizes another thread's window, one of
/// the caller's comes first, also where one of the window's thread or of a
/// third thread was active before (fixtures/probe-show-other-thread, 38
/// and 39): the one active before, below another too (52), else the top
/// one, which no case there tries.
pub fn other_window(cpu: &Cpu, hwnd: u32, how: u32) -> u32 {
    let state = &cpu.bus.win32.user;
    let caller = current_queue(cpu);
    let queue = match state.window_queue(hwnd) {
        of if of != 0 && how == MINIMIZED => of,
        _ => caller,
    };
    let foreground = state.input.foreground == queue;
    let usable = |h: u32| {
        h != hwnd && can_activate(state, h) && (foreground || state.window_queue(h) == queue)
    };
    let usable_min = |h: u32| {
        h != hwnd
            && can_activate_minimized(state, h)
            && (foreground || state.window_queue(h) == queue)
    };
    let before = before_active(state, hwnd, how);
    if queue != caller && foreground {
        let mine = |h: u32| state.window_queue(h) == caller && usable(h);
        if let Some(h) = before.filter(|&h| mine(h)) {
            return h;
        }
        if let Some(&h) = state.top_levels().iter().find(|&&h| mine(h)) {
            return h;
        }
    }
    let owner = next_owner(state, hwnd, how, usable_min);
    let mut tops = state.top_levels();
    if how == DESTROYED
        && before == Some(0)
        && let Some(at) = tops.iter().position(|&h| h == hwnd)
    {
        tops.rotate_left(at);
    }
    let reached = foreground || state.window_queue(owner) == queue;
    if owner != 0 && reached && (before.is_none() || is_popup(state, hwnd)) {
        owner
    } else if let Some(before) = before.filter(|&h| h != 0) {
        before
    } else if let Some(&h) = tops.iter().find(|&&h| usable(h)) {
        h
    } else if how == MINIMIZED {
        // Neither a tool window nor another minimized one (`nextwin.c`).
        0
    } else {
        tops.iter().copied().find(|&h| usable_min(h)).unwrap_or(0)
    }
}

/// The window `hwnd` is about to be freed without DestroyWindow's
/// messages, as a DLL's own window can be: if it is the active window of
/// the foreground queue, its owner, else the next window of the queue in
/// the Z order, is activated by its thread when it next looks for
/// messages. A queue in the background has nothing to activate until the
/// foreground comes back to it.
pub fn pass_activation_on(cpu: &mut Cpu, hwnd: u32) {
    let state = user(cpu);
    let queue = state.window_queue(hwnd);
    if state.input.foreground != queue || state.activation(queue).active != hwnd {
        return;
    }
    let usable = |h: u32| h != hwnd && can_activate(state, h) && state.window_queue(h) == queue;
    let usable_min =
        |h: u32| h != hwnd && can_activate_minimized(state, h) && state.window_queue(h) == queue;
    let owner = next_owner(state, hwnd, DESTROYED, usable_min);
    let tops = state.top_levels();
    let next = if owner != 0 {
        owner
    } else if let Some(&h) = tops.iter().find(|&&h| usable(h)) {
        h
    } else {
        tops.iter().copied().find(|&h| usable_min(h)).unwrap_or(0)
    };
    if next != 0 {
        post_activation(cpu, queue, EV_SELECT, next, 0);
    }
}

/// The foreground window went without its thread activating another,
/// as its thread or its process ended: the first top-level window that
/// can be active is activated by its thread, and its queue comes to the
/// foreground, as Windows activates the next window.
pub fn foreground_gone(cpu: &mut Cpu) {
    let state = user(cpu);
    let tops = state.top_levels();
    let next = tops
        .iter()
        .copied()
        .find(|&h| can_activate(state, h))
        .or_else(|| {
            tops.iter()
                .copied()
                .find(|&h| can_activate_minimized(state, h))
        });
    let Some(next) = next else {
        return;
    };
    let target = state.window_queue(next);
    let kind = if target == state.input.foreground {
        EV_SELECT
    } else {
        EV_ACTIVATE
    };
    state.input.foreground = target;
    post_activation(cpu, target, kind, next, 0);
}

/// Whether the button message `msg`, which GetMessageA takes, activates
/// a window first: the top-level window it is for, if that isn't the
/// active window of the foreground queue. With it the window under the
/// cursor (`msg`'s), the hit-test code and the client mouse message,
/// for WM_MOUSEACTIVATE.
///
/// While a window of the running thread's queue has the capture, a click
/// activates nothing and sends no WM_MOUSEACTIVATE. On Windows 98 SE a
/// click with the capture on a window goes to that window, which gets no
/// WM_MOUSEACTIVATE, and leaves the active window as it was, whether the
/// click is on the capture window or on a dialog box in front of it;
/// without the capture the same click on the same window asks it with
/// WM_MOUSEACTIVATE and activates it (#745). The capture is the state of
/// a queue there, so another queue's capture, taken after the click was
/// queued, leaves this queue's click to activate as usual. InstallShield
/// 6's engine holds the capture on its background window while it copies
/// files and keeps it while its "Setup Needs the Next Disk" dialog box
/// asks for the next disc: a click on the box's OK reaches the background
/// window, and the box keeps the keyboard, so Enter takes it.
pub fn click_activates(cpu: &mut Cpu, msg: &Msg) -> Option<(u32, u32)> {
    let (down, hit, mouse) = match msg.message {
        m @ (WM_LBUTTONDOWN..=0x0209) => ((m - WM_LBUTTONDOWN).is_multiple_of(3), HTCLIENT, m),
        m @ (WM_NCLBUTTONDOWN..=0x00A9) => (
            (m - WM_NCLBUTTONDOWN).is_multiple_of(3),
            msg.wparam & 0xFFFF,
            m - WM_NCMOUSEMOVE + WM_MOUSEMOVE,
        ),
        _ => return None,
    };
    if !down {
        return None;
    }
    let queue = current_queue(cpu);
    let state = user(cpu);
    let capture = state.input.capture;
    if capture != 0 && state.is_window(capture) && state.window_queue(capture) == queue {
        return None;
    }
    let top = state.top_level(msg.hwnd);
    let w = state.window(top)?;
    let front = state.input.foreground == queue && state.activation(queue).active == top;
    if front || w.style & (WS_DISABLED | WS_VISIBLE) != WS_VISIBLE {
        return None;
    }
    Some((top, super::make_long(hit as i32, mouse as i32)))
}

/// WM_MOUSEACTIVATE's answers.
pub const MA_ACTIVATE: u32 = 1;
pub const MA_ACTIVATEANDEAT: u32 = 2;
pub const MA_NOACTIVATEANDEAT: u32 = 4;

/// ActivateByClick(hwnd), an internal function: a click activates
/// `hwnd`, a top-level window of the running thread, and brings its
/// queue to the foreground.
pub fn activate_by_click(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start_activation(cpu, args[0], F_FOREGROUND | F_CLICK, 0)
}

/// SetCapture(hwnd): the window that had the capture.
pub fn set_capture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let state = user(cpu);
    if hwnd != 0 && !state.is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    let previous = state.input.capture;
    state.input.capture = hwnd;
    if previous != 0 && previous != hwnd && state.is_window(previous) {
        return task::start(
            cpu,
            TASK_INPUT,
            vec![K_CAPTURE, previous, hwnd, previous],
            0,
        );
    }
    Some(own(cpu, previous))
}

/// ReleaseCapture.
pub fn release_capture(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let state = user(cpu);
    let previous = state.input.capture;
    state.input.capture = 0;
    if previous != 0 && state.is_window(previous) {
        return task::start(cpu, TASK_INPUT, vec![K_CAPTURE, previous, 0, TRUE], 0);
    }
    Some(TRUE)
}

fn capture_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    match t.step {
        0 => window::send(cpu, t.var(1), WM_CAPTURECHANGED, 0, t.var(2), 1),
        _ => Next::Done(t.var(3)),
    }
}

/// The input functions' steps.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        K_FOCUS => focus_step(cpu, t, value),
        K_ACTIVATE => activate_step(cpu, t, value),
        K_CAPTURE => capture_step(cpu, t, value),
        K_DEACTIVATE => deactivate_step(cpu, t, value),
        K_LEFT => left_step(cpu, t),
        _ => switch_step(cpu, t),
    }
}

/// SwapMouseButton(swap): whether the buttons were swapped before. They
/// never are here (SwapMouseButton(TRUE) doesn't swap them yet, #2329),
/// and a call that keeps them as they are changes nothing, so an idle
/// proof goes through it. Warhammer: Shadow of the Horned Rat reads the
/// setting with SwapMouseButton(FALSE) twice in every pass of the loop it
/// waits in on its screens (#1284).
pub fn swap_mouse_button(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == FALSE {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
    }
    Some(FALSE)
}

// The keyboard's functions.

/// GetKeyState(vk).
pub fn get_key_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let k = user(cpu).input.key(args[0] as usize & 0xFF);
    let mut v = (k & 1) as u32;
    if k & 0x80 != 0 {
        v |= 0xFFFF_FF80;
    }
    Some(v)
}

/// GetAsyncKeyState(vk): 8000h down, 1 pressed since the last call; the
/// devices as they are now. A call that found the key not pressed since
/// the last one, with nothing new from the devices, changed nothing, and
/// an idle proof goes through it (`read_quiet`): The War of the Worlds
/// plays its films in a loop of timeGetTime and
/// GetAsyncKeyState(VK_ESCAPE) (#1284).
pub fn get_async_key_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vk = args[0] as usize & 0xFF;
    let mut k = 0;
    read_quiet(cpu, |cpu| {
        let input = &mut user(cpu).input;
        if input.async_keys.len() < 256 {
            input.async_keys.resize(256, 0);
        }
        k = input.async_keys[vk];
        input.async_keys[vk] &= !1;
        k & 1 == 0
    });
    let mut v = (k & 1) as u32;
    if k & 0x80 != 0 {
        v |= 0xFFFF_8000;
    }
    Some(v)
}

/// Read the devices (`poll`), then run `read`, which looks at what they
/// have and says whether it left the system as it was. During an idle
/// proof a call whose read of the devices changed nothing either is
/// followed by the proof: no key went down, the mouse stayed, and no
/// message came of the read in any thread's queue (`settled`). The
/// thread may have no queue: The War of the Worlds polls in a thread of
/// its film player. The passes after it read the same until an input
/// comes, which comes with an interrupt or between the host's frames,
/// either of which ends the passes skipped. It reads no RAM but its
/// arguments, and what it writes is noted as it writes it.
fn read_quiet(cpu: &mut Cpu, read: impl FnOnce(&mut Cpu) -> bool) {
    let before = cpu.bus.observe.on.then(|| settled(cpu)).flatten();
    cpu.bus.win32.call_counts.device_reads += 1;
    if unread_input(cpu) {
        cpu.bus.win32.call_counts.device_polls += 1;
        poll(cpu);
    }
    let kept = read(cpu);
    if let Some(before) = before
        && kept
        && settled(cpu).is_some_and(|after| after == before)
    {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
    }
}

/// Whether the devices may have something that `poll` hasn't read: a key
/// that went down or up since, and while the desktop is on the screen, a
/// keystroke waiting or the mouse moved or clicked. Without the desktop
/// `poll` takes no keystrokes and doesn't read the mouse, so the mouse's
/// place there never catches up with it: a console program, or one that
/// has shown no window yet, would poll at every read once the mouse
/// moved. When none has, a `poll` finds the devices as the last one left
/// them and changes nothing but the note that the program steers with
/// the mouse (`MouseState::note_steering`), or drops the joystick's place
/// once the cursor shows. Only the host's capture of the mouse and the
/// mouse as a joystick look at these, and the reads at every wake of the
/// threads keep them up to date.
/// So the asynchronous reads (GetAsyncKeyState, GetCursorPos) poll only
/// when this holds, and find what the system already has, as on Windows
/// 98, where they read the state that the keyboard's and the mouse's
/// interrupts keep: Alien Earth calls GetAsyncKeyState 37 times in each
/// pass of the loop its films wait in (#2730).
fn unread_input(cpu: &mut Cpu) -> bool {
    let input = &cpu.bus.win32.user.input;
    let (kbd, mouse) = (&cpu.bus.kbd, &cpu.bus.mouse);
    if kbd.held_keys() != input.held || kbd.has_pressed() {
        return true;
    }
    if !cpu.bus.win32.user.desktop {
        return false;
    }
    if (mouse.x, mouse.y) != input.device_pos
        || mouse.press_count != input.presses
        || mouse.release_count != input.releases
        || mouse.buttons != input.buttons
    {
        return true;
    }
    crate::win32::dos(cpu, |cpu| crate::keyboard::keystroke_waiting(&mut cpu.bus))
}

/// What a read of the devices may change (`seen`), and the messages in
/// every queue it may post input to. None when a key went down.
pub(crate) fn settled(cpu: &mut Cpu) -> Option<(Seen, usize, u32)> {
    let seen = seen(cpu)?;
    let queues = &user(cpu).queues;
    let messages = queues.iter().map(|q| q.posted.len() + q.input.len()).sum();
    let changed = queues.iter().fold(0, |all, q| all | q.changed);
    Some((seen, messages, changed))
}

/// GetKeyboardState(buffer): the 256 keys' states.
pub fn get_keyboard_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut keys = user(cpu).input.keys.clone();
    keys.resize(256, 0);
    cpu.bus.guest_write_bytes(args[0], &keys);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(TRUE)
}

/// SetKeyboardState(buffer).
pub fn set_keyboard_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut keys = vec![0u8; 256];
    cpu.bus.guest_read_bytes(args[0], &mut keys);
    if cpu.bus.guest_faulted() {
        return None;
    }
    user(cpu).input.keys = keys;
    Some(TRUE)
}

/// MapVirtualKeyA(vk, 0): the scan code of the virtual key `vk`.
pub fn scan_code_of(vk: u32) -> u8 {
    let code = vk as usize;
    let vk = match code {
        0xA0 | 0xA1 => VK_SHIFT,
        0xA2 | 0xA3 => VK_CONTROL,
        0xA4 | 0xA5 => VK_MENU,
        _ => code,
    };
    if code == 0xA1 { 0x36 } else { scan_of(vk).0 }
}

/// MapVirtualKeyA(code, type).
pub fn map_virtual_key(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (code, kind) = (args[0] as usize, args[1]);
    Some(match kind {
        0 => scan_code_of(args[0]) as u32,
        1 | 3 => {
            let vk = vk_of(code as u8, false, false) as u32;
            if kind == 3 {
                match (vk as usize, code) {
                    (VK_SHIFT, 0x36) => 0xA1,
                    (VK_SHIFT, _) => 0xA0,
                    (VK_CONTROL, _) => 0xA2,
                    (VK_MENU, _) => 0xA4,
                    _ => vk,
                }
            } else {
                vk
            }
        }
        2 => {
            let none = |_: usize| 0u8;
            match char_of(code, &none) {
                Some(c) if c.is_ascii_lowercase() => c.to_ascii_uppercase() as u32,
                Some(c) => c as u32,
                None => 0,
            }
        }
        _ => 0,
    })
}

/// VkKeyScanA(char): the key and the shift state that type it.
pub fn vk_key_scan(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = args[0] as u8;
    for shift in [0u32, 1, 2] {
        let keys = |vk: usize| match (vk, shift) {
            (VK_SHIFT, 1) | (VK_CONTROL, 2) => 0x80,
            _ => 0,
        };
        for vk in 1..0xFF {
            if char_of(vk, &keys) == Some(c) {
                return Some(vk as u32 | shift << 8);
            }
        }
    }
    Some(0xFFFF)
}

/// OemKeyScan(char): the scan code and shift state.
pub fn oem_key_scan(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = vk_key_scan(cpu, args)?;
    if v == 0xFFFF {
        return Some(0xFFFF_FFFF);
    }
    let scan = scan_of(v as usize & 0xFF).0 as u32;
    Some(scan | (v >> 8) << 16)
}

/// The keys' names, by scan code.
pub fn key_name(scan: u8, extended: bool) -> Option<String> {
    let name = match (scan, extended) {
        (0x01, _) => "Esc",
        (0x0E, _) => "Backspace",
        (0x0F, _) => "Tab",
        (0x1C, false) => "Enter",
        (0x1C, true) => "Num Enter",
        (0x1D, false) => "Ctrl",
        (0x1D, true) => "Right Ctrl",
        (0x2A, _) => "Shift",
        (0x36, _) => "Right Shift",
        (0x37, _) => "Num *",
        (0x38, false) => "Alt",
        (0x38, true) => "Right Alt",
        (0x39, _) => "Space",
        (0x3A, _) => "Caps Lock",
        (0x45, _) => "Num Lock",
        (0x46, _) => "Scroll Lock",
        (0x47, true) => "Home",
        (0x48, true) => "Up",
        (0x49, true) => "Page Up",
        (0x4B, true) => "Left",
        (0x4D, true) => "Right",
        (0x4F, true) => "End",
        (0x50, true) => "Down",
        (0x51, true) => "Page Down",
        (0x52, true) => "Insert",
        (0x53, true) => "Delete",
        (0x35, true) => "Num /",
        (0x47, false) => "Num 7",
        (0x48, false) => "Num 8",
        (0x49, false) => "Num 9",
        (0x4A, _) => "Num -",
        (0x4B, false) => "Num 4",
        (0x4C, _) => "Num 5",
        (0x4D, false) => "Num 6",
        (0x4E, _) => "Num +",
        (0x4F, false) => "Num 1",
        (0x50, false) => "Num 2",
        (0x51, false) => "Num 3",
        (0x52, false) => "Num 0",
        (0x53, false) => "Num Del",
        (0x3B..=0x44, _) => return Some(format!("F{}", scan - 0x3A)),
        (0x57, _) => "F11",
        (0x58, _) => "F12",
        _ => {
            let vk = vk_of(scan, extended, false);
            let none = |_: usize| 0u8;
            let c = char_of(vk, &none)?;
            if !c.is_ascii_graphic() {
                return None;
            }
            return Some((c.to_ascii_uppercase() as char).to_string());
        }
    };
    Some(name.to_string())
}

/// GetKeyNameTextA's name of the key with the scan code `scan`, as
/// Windows 98 SE's US keyboard gives it (fixtures/probe-hotkey-control):
/// with the extended bit, only the keys of the extended layout and the
/// keys that type a character have a name, and Esc's is "Print Screen";
/// without it, 45h is "Pause".
pub fn key_name_text(scan: u8, extended: bool) -> Option<String> {
    let typed = matches!(
        scan,
        0x02..=0x0D | 0x10..=0x1B | 0x1E..=0x29 | 0x2B..=0x34 | 0x56
    );
    let name = match (scan, extended) {
        (0x56, _) => "\\",
        (_, false) if typed => return key_name(scan, false),
        (0x45, false) => "Pause",
        (0x54 | 0x55, false) => return None,
        (_, false) => return key_name(scan, false),
        (0x01, true) => "Print Screen",
        (0x35, true) => "Num /",
        (0x45, true) => "Num Lock",
        (0x52, true) => "Ins",
        (0x53, true) => "Del",
        (0x1C | 0x1D | 0x38 | 0x47..=0x49 | 0x4B | 0x4D | 0x4F..=0x51, true) => {
            return key_name(scan, true);
        }
        (_, true) if typed => return key_name(scan, false),
        (_, true) => return None,
    };
    Some(name.to_string())
}

/// GetKeyNameTextA(lParam, buffer, size).
pub fn get_key_name_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (lp, buffer, size) = (args[0], args[1], args[2]);
    let scan = (lp >> 16) as u8;
    let extended = lp & 1 << 24 != 0;
    let name = key_name_text(scan, extended).unwrap_or_default();
    Some(super::copy_out(cpu, buffer, size, name.as_bytes()))
}

/// ToAscii(vk, scan, keys, buffer, flags) and ToAsciiEx.
pub fn to_ascii(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (vk, scan, state, buffer) = (args[0] as usize & 0xFF, args[1], args[2], args[3]);
    if scan & 0x8000 != 0 {
        // A key going up types nothing.
        return Some(0);
    }
    let mut keys = vec![0u8; 256];
    if state != 0 {
        cpu.bus.guest_read_bytes(state, &mut keys);
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    let get = |v: usize| keys[v & 0xFF];
    match char_of(vk, &get) {
        Some(c) => {
            cpu.bus.guest_write_bytes(buffer, &[c, 0]);
            Some(1)
        }
        None => Some(0),
    }
}

/// TranslateMessage(msg): WM_KEYDOWN posts the WM_CHAR it types.
pub fn translate_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let m = Msg::read(cpu, args[0]);
    if cpu.bus.guest_faulted() {
        return None;
    }
    match m.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => {}
        WM_KEYUP | WM_SYSKEYUP => return Some(TRUE),
        _ => return Some(FALSE),
    }
    let keys = user(cpu).input.keys.clone();
    post_character(cpu, m, &keys);
    Some(TRUE)
}

/// Post the character that the key press `m` types with the key state
/// `keys`, if it types one, to the window of `m`.
fn post_character(cpu: &mut Cpu, m: Msg, keys: &[u8]) {
    let get = |v: usize| keys.get(v).copied().unwrap_or(0);
    let Some(c) = char_of(m.wparam as usize & 0xFF, &get) else {
        return;
    };
    let Some(tid) = user(cpu).window(m.hwnd).map(|w| w.tid) else {
        return;
    };
    let message = if m.message == WM_KEYDOWN {
        WM_CHAR
    } else {
        WM_SYSCHAR
    };
    message::post(
        cpu,
        tid,
        Msg {
            message,
            wparam: c as u32,
            ..m
        },
    );
}

/// GetKeyboardLayout(tid), ActivateKeyboardLayout and
/// LoadKeyboardLayoutA: US English, whatever the system locale, as the
/// keys type the US layout's characters.
pub fn get_keyboard_layout(_cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x0409_0409)
}

/// GetKeyboardLayoutList(count, list).
pub fn get_keyboard_layout_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] > 0 && args[1] != 0 {
        cpu.bus.guest_write_32(args[1], 0x0409_0409);
    }
    Some(1)
}

/// GetKeyboardLayoutNameA(buffer).
pub fn get_keyboard_layout_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    cpu.bus.guest_write_bytes(args[0], b"00000409\0");
    Some(TRUE)
}

/// GetKeyboardType(which): an enhanced 101-key keyboard.
pub fn get_keyboard_type(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match args[0] {
        0 => 4,
        1 => 0,
        2 => 12,
        _ => 0,
    })
}

/// GetKBCodePage: the system's OEM code page.
pub fn get_kb_code_page(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(crate::win32::nls::oem(cpu).number())
}

/// keybd_event(vk, scan, flags, extra): a key as if it was typed.
pub fn keybd_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (vk, scan, flags) = (args[0] as usize & 0xFF, args[1] as u8, args[2]);
    user(cpu).input.extra = args[3];
    let (scan, extended) = if scan != 0 {
        (scan, flags & 1 != 0)
    } else {
        let (s, e) = scan_of(vk);
        (s, e || flags & 1 != 0)
    };
    let down = flags & 2 == 0;
    let num_lock = crate::keyboard::lock_lights(&cpu.bus) & 2 != 0;
    if args[1] != 0 && vk_of(scan, extended, num_lock) == vk {
        post_key(cpu, scan, extended, extended, down, None);
    } else {
        // The message has the scan code and extended flag as given,
        // 0 and all.
        let side = sided(vk, scan, extended);
        synthetic_key(cpu, vk, side, args[1] as u8, flags & 1 != 0, down);
    }
    user(cpu).input.extra = 0;
    crate::win32::thread::wake(cpu);
    Some(0)
}

/// A key message for `vk` whatever key the scan code is.
fn synthetic_key(
    cpu: &mut Cpu,
    vk: usize,
    side: Option<usize>,
    scan: u8,
    extended: bool,
    down: bool,
) {
    let time = message::now_ms(cpu);
    let state = user(cpu);
    let a = state.activation(state.input.foreground);
    let target = if a.focus != 0 { a.focus } else { a.active };
    let tid = state.window(target).map_or(0, |w| w.tid);
    let was_down = down_after_queue(state, tid, vk);
    let input = &mut state.input;
    let (message, lparam) = key_message(input, vk, side, scan, extended, down, was_down);
    let cursor = state.input.cursor;
    let Some(tid) = state.window(target).map(|w| w.tid) else {
        return;
    };
    let msg = Msg {
        hwnd: target,
        message,
        wparam: vk as u32,
        lparam,
        time,
        x: cursor.0,
        y: cursor.1,
        ..Msg::default()
    };
    queue_input(cpu, tid, msg, QS_KEY);
}

/// SendInput(count, inputs, size): each INPUT as mouse_event or
/// keybd_event would give it. How many it gave.
pub fn send_input(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (count, at, size) = (args[0], args[1], args[2]);
    if size != 28 {
        set_error(cpu, super::ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    for i in 0..count {
        let w = read_words(cpu, at + i * 28, 7);
        if cpu.bus.guest_faulted() {
            return None;
        }
        match w[0] {
            // MOUSEINPUT: dx, dy, data, flags, time, extra.
            0 => mouse_event(cpu, &[w[4], w[1], w[2], w[3], w[6]])?,
            // KEYBDINPUT: the key and scan code, flags, time, extra.
            1 => keybd_event(cpu, &[w[1] & 0xFFFF, w[1] >> 16, w[2], w[4]])?,
            _ => 0,
        };
    }
    Some(count)
}

/// mouse_event(flags, dx, dy, data, extra).
pub fn mouse_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // A relative move starts from the place the system starts the cursor
    // at. `init` overwrites the cursor, so it runs before the move, as
    // the cursor calls do.
    super::init(cpu);
    if devices_disabled(cpu) {
        return Some(0);
    }
    let (flags, dx, dy) = (args[0], args[1] as i32, args[2] as i32);
    user(cpu).input.extra = args[4];
    const MOVE: u32 = 0x0001;
    const ABSOLUTE: u32 = 0x8000;
    if flags & MOVE != 0 {
        let (w, h) = screen_size(cpu);
        let input = &mut user(cpu).input;
        let (x, y) = if flags & ABSOLUTE != 0 {
            (dx * w / 65536, dy * h / 65536)
        } else {
            (input.cursor.0 + dx, input.cursor.1 + dy)
        };
        input.cursor = clipped(input, (w, h), x, y);
        mouse_event_at(cpu, WM_MOUSEMOVE, 0);
    }
    for (b, down_bit) in [(0usize, 0x0002u32), (1, 0x0008), (2, 0x0020)] {
        if flags & down_bit != 0 {
            button_event(cpu, b, true);
        }
        if flags & down_bit << 1 != 0 {
            button_event(cpu, b, false);
        }
    }
    user(cpu).input.extra = 0;
    crate::win32::thread::wake(cpu);
    Some(0)
}

// The cursor.

/// GetCursorPos(point): where the mouse is now. A read that found the
/// mouse where it was changed nothing but the point, and an idle proof
/// goes through it (`read_quiet`): Shadow of the Horned Rat calls it in
/// every pass of the loop its screens wait in (#1284).
pub fn get_cursor_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    read_quiet(cpu, |cpu| {
        let (x, y) = user(cpu).input.cursor;
        write_words(cpu, args[0], &[x as u32, y as u32]);
        !cpu.bus.guest_faulted()
    });
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(TRUE)
}

/// SetCursorPos(x, y): the mouse goes there too. What the mouse did
/// before is read first: a button that went down while it was elsewhere
/// went down there, not where the cursor is put.
pub fn set_cursor_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The system starts first, so the place it starts the cursor at
    // doesn't replace this one.
    super::init(cpu);
    poll(cpu);
    let screen = screen_size(cpu);
    let input = &mut user(cpu).input;
    let (x, y) = clipped(input, screen, args[0] as i32, args[1] as i32);
    input.cursor = (x, y);
    cpu.bus.mouse.warp(x, y);
    // A program that hid the cursor and keeps putting it back steers
    // with the mouse's motion (`Recentring`), as Dungeon Siege does.
    let queue = current_queue(cpu);
    let now = cpu.bus.clock.now_ns();
    let input = &mut user(cpu).input;
    let again = input.recentred.is_some_and(|r| {
        r.queue == queue
            && (r.again || (r.at == (x, y) && now.saturating_sub(r.at_ns) < 1_000_000_000))
    });
    let hidden = input.cursor_count(queue) < 0;
    input.recentred = hidden.then_some(Recentring {
        queue,
        at: (x, y),
        at_ns: now,
        again,
    });
    let (mx, my) = (cpu.bus.mouse.x, cpu.bus.mouse.y);
    user(cpu).input.device_pos = (mx, my);
    if user(cpu).desktop {
        mouse_event_at(cpu, WM_MOUSEMOVE, 0);
    }
    Some(TRUE)
}

/// ClipCursor(rect): 0 frees it. The rectangle is kept as it was given, cut
/// to 16 bits, also where it goes past the screen (Windows 98 SE,
/// fixtures/probe-win16-user-31).
pub fn clip_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let screen = screen_size(cpu);
    let clip = if args[0] == 0 {
        None
    } else {
        let w = read_words(cpu, args[0], 4);
        if cpu.bus.guest_faulted() {
            return None;
        }
        // USER keeps 16 bits of each.
        let c = |i: usize| w[i] as i16 as i32;
        Some(Rect::new(c(0), c(1), c(2), c(3)))
    };
    let input = &mut user(cpu).input;
    input.clip = clip;
    input.cursor = clipped(input, screen, input.cursor.0, input.cursor.1);
    Some(TRUE)
}

/// GetClipCursor(rect): ClipCursor's rectangle, or the screen's when the
/// cursor is free.
pub fn get_clip_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (w, h) = screen_size(cpu);
    let r = user(cpu).input.clip.unwrap_or(Rect::new(0, 0, w, h));
    write_words(
        cpu,
        args[0],
        &[r.left as u32, r.top as u32, r.right as u32, r.bottom as u32],
    );
    Some(TRUE)
}

/// SetCursor(cursor): the cursor it had. Setting the cursor that is set
/// changes nothing, so a busy-wait loop that calls it in every pass can
/// still be skipped (`idle::pure_call`): Warhammer 40,000: Chaos Gate's
/// frame wait calls SetCursor(NULL) between PeekMessageA and timeGetTime
/// (#2953), and Wages of War's wait while a movie plays sets the cursor
/// that LoadCursorA gave it (#2615). The call reads no RAM but its
/// argument.
pub fn set_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    if user(cpu).input.cursor_handle == args[0] {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
    }
    Some(super::cursor::set(cpu, args[0]))
}

/// GetCursor: the arrow until a program sets another.
pub fn get_cursor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::init(cpu);
    Some(user(cpu).input.cursor_handle)
}

/// ShowCursor(show): the calling queue's count after the change of the
/// thread's own.
/// Windows 9x's USER32 thunks to 16-bit USER's ShowCursor, whose count
/// wraps from -32768 to 32767. USER32 returns it sign-extended.
/// Warhammer: Dark Omen calls ShowCursor(FALSE) while the count is
/// below 0. The loop ends after at most 32768 calls; a 32-bit count
/// would take 2^31.
pub fn show_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let queue = current_queue(cpu);
    let (pid, tid) = (super::current_pid(cpu), current_tid(cpu));
    let state = user(cpu);
    let own = state.own_queue(pid, tid);
    let input = &mut state.input;
    let step = if args[0] != 0 { 1 } else { -1 };
    let count = input.cursor_counts.get(&own).copied().unwrap_or_default();
    let hidden = input.cursor_count(queue) < 0;
    input.set_cursor_count(own, i32::from((count as i16).wrapping_add(step)));
    let count = i32::from(input.cursor_count(queue) as i16);
    if hidden && count >= 0 {
        super::cursor::shown_again(cpu);
    }
    Some(count as u32)
}

/// GetDoubleClickTime.
pub fn get_double_click_time(_cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DOUBLE_CLICK_MS)
}

// The caret.

/// The id of the caret's system timer: Wine's SYSTEM_TIMER_CARET.
pub const ID_CARET: u32 = 0xFFFF;

/// The lParam of the caret's timer messages, where Windows 98 SE has an
/// address: a 118h that a program makes with an lParam of 0 doesn't blink
/// the caret (fixtures/probe-caret-blink). Nothing is at this one.
pub const CARET_PROC: u32 = 0xFFFF_0118;

/// The milliseconds between two blinks where no program set them, as the
/// Windows 98 SE of fixtures/probe-caret-blink has them.
const BLINK_TIME: u32 = 500;

/// Count the time to the caret's next blink from now. The blinks are a
/// system timer's messages in the queue of the window's thread
/// (`ID_CARET`), and DispatchMessage inverts the caret (`blink`): a
/// thread that takes no messages, or takes them without dispatching them,
/// has a caret that stays (fixtures/probe-caret-blink).
fn start_blinking(cpu: &mut Cpu) {
    let hwnd = user(cpu).caret.hwnd;
    if hwnd == 0 {
        return;
    }
    let time = blink_time(cpu);
    super::message::set_system_timer(cpu, &[hwnd, ID_CARET, time, CARET_PROC]);
}

fn blink_time(cpu: &mut Cpu) -> u32 {
    user(cpu).caret.blink.0.unwrap_or(BLINK_TIME)
}

/// DispatchMessage of the caret's timer for the window `hwnd`: the caret
/// goes, or comes back. One that HideCaret hides blinks on unseen.
pub fn blink(cpu: &mut Cpu, hwnd: u32) {
    let caret = &mut user(cpu).caret;
    if caret.hwnd != hwnd {
        return;
    }
    caret.dark.0 = !caret.dark.0;
    if caret.hidden == 0 && caret.on == caret.dark.0 {
        toggle_caret(cpu);
    }
}

/// Draw or take away the caret: it inverts what is under it, a grey one
/// (CreateCaret with the bitmap 1) every second pixel of it.
fn toggle_caret(cpu: &mut Cpu) {
    let c = user(cpu).caret.clone();
    if c.hwnd == 0 || !user(cpu).is_visible(c.hwnd) {
        return;
    }
    // A DC of the cache: the window's own has the program's clip region
    // and mapping, which a blink in the middle of its work must not meet.
    let hdc = super::paint::window_dc(cpu, c.hwnd, DCX_CACHE | DCX_USESTYLE, None);
    if hdc == 0 {
        return;
    }
    let r = Rect::new(c.pos.0, c.pos.1, c.pos.0 + c.width, c.pos.1 + c.height);
    if c.bitmap > 1 {
        let mem = gdi32::dc::create_compatible_dc(cpu, &[hdc]).unwrap_or(0);
        if mem != 0 {
            gdi32::dc::select_object(cpu, &[mem, c.bitmap]);
            let args = [
                hdc,
                r.left as u32,
                r.top as u32,
                c.width as u32,
                c.height as u32,
                mem,
                0,
                0,
                0x0066_0046,
            ];
            gdi32::draw::bit_blt(cpu, &args);
            gdi32::dc::delete_dc(cpu, &[mem]);
        }
    } else if c.bitmap == 1 {
        gdi32::draw::grey_device_rect(cpu, hdc, r);
    } else {
        gdi32::draw::invert_device_rect(cpu, hdc, r);
    }
    super::paint::release_dc(cpu, &[c.hwnd, hdc]);
    super::paint::caret_changed(cpu, c.hwnd, r);
    let caret = &mut user(cpu).caret;
    caret.on = !caret.on;
}

/// CreateCaret(hwnd, bitmap, width, height). The caret is where the last
/// one was, in another window too (fixtures/probe-caret-blink).
pub fn create_caret(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, bitmap, width, height) = (args[0], args[1], args[2] as i32, args[3] as i32);
    let tid = current_tid(cpu);
    match user(cpu).window(hwnd) {
        Some(w) if w.tid == tid => {}
        _ => {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(FALSE);
        }
    }
    destroy_caret(cpu, &[]);
    let Caret { pos, blink, .. } = user(cpu).caret.clone();
    let (width, height) = if bitmap > 1 {
        gdi32::gdi(cpu)
            .bitmap(bitmap)
            .map_or((width, height), |b| (b.width, b.height))
    } else {
        (
            if width == 0 { metric(5) } else { width },
            if height == 0 { metric(6) } else { height },
        )
    };
    user(cpu).caret = Caret {
        hwnd,
        bitmap,
        width,
        height,
        pos,
        hidden: 1,
        on: false,
        dark: Since(false),
        blink,
    };
    start_blinking(cpu);
    Some(TRUE)
}

/// DestroyCaret.
pub fn destroy_caret(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let c = user(cpu).caret.clone();
    if c.hwnd == 0 {
        return Some(FALSE);
    }
    if c.on {
        toggle_caret(cpu);
    }
    super::message::kill_system_timer(cpu, &[c.hwnd, ID_CARET]);
    user(cpu).caret.go();
    Some(TRUE)
}

/// The window `hwnd` goes: its caret goes with it.
pub fn destroy_caret_of(cpu: &mut Cpu, hwnd: u32) {
    if user(cpu).caret.hwnd == hwnd {
        user(cpu).caret.go();
    }
}

/// ShowCaret(hwnd).
pub fn show_caret(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = user(cpu).caret.clone();
    if c.hwnd == 0 || (args[0] != 0 && args[0] != c.hwnd) {
        return Some(FALSE);
    }
    if c.hidden > 0 {
        user(cpu).caret.hidden -= 1;
        if c.hidden == 1 && !c.on && !c.dark.0 {
            toggle_caret(cpu);
        }
    }
    Some(TRUE)
}

/// HideCaret(hwnd).
pub fn hide_caret(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = user(cpu).caret.clone();
    if c.hwnd == 0 || (args[0] != 0 && args[0] != c.hwnd) {
        return Some(FALSE);
    }
    if c.on {
        toggle_caret(cpu);
    }
    user(cpu).caret.hidden += 1;
    Some(TRUE)
}

/// SetCaretPos(x, y): at another place the caret is in view, and its next
/// blink a whole time away.
pub fn set_caret_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let c = user(cpu).caret.clone();
    if c.hwnd == 0 {
        return Some(FALSE);
    }
    let pos = (args[0] as i32, args[1] as i32);
    if pos == c.pos {
        return Some(TRUE);
    }
    if c.on {
        toggle_caret(cpu);
    }
    user(cpu).caret.pos = pos;
    user(cpu).caret.dark.0 = false;
    if c.hidden == 0 {
        toggle_caret(cpu);
    }
    start_blinking(cpu);
    Some(TRUE)
}

/// GetCaretPos(point).
pub fn get_caret_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (x, y) = user(cpu).caret.pos;
    write_words(cpu, args[0], &[x as u32, y as u32]);
    Some(TRUE)
}

/// GetCaretBlinkTime.
pub fn get_caret_blink_time(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(blink_time(cpu))
}

/// SetCaretBlinkTime(ms): for every caret from now on. One there is counts
/// its next blink from now. Windows 98 SE keeps 16 bits of the time, so
/// that INFINITE is 65535 ms (fixtures/probe-caret-blink).
pub fn set_caret_blink_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    user(cpu).caret.blink.0 = Some(args[0] & 0xFFFF);
    start_blinking(cpu);
    Some(TRUE)
}

// The clipboard.

fn open_by_me(cpu: &mut Cpu) -> bool {
    let tid = current_tid(cpu);
    user(cpu).clipboard.open_tid == tid && tid != 0
}

/// OpenClipboard(hwnd).
pub fn open_clipboard(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let clip = &mut user(cpu).clipboard;
    if clip.open_tid != 0 && clip.open_tid != tid {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    }
    clip.open_tid = tid;
    clip.open_hwnd = args[0];
    Some(TRUE)
}

/// CloseClipboard.
pub fn close_clipboard(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return Some(FALSE);
    }
    finish_clipboard_text(cpu);
    let clip = &mut user(cpu).clipboard;
    clip.open_tid = 0;
    clip.open_hwnd = 0;
    drop_clipboard_text_copies(cpu);
    Some(TRUE)
}

/// EmptyClipboard: the window that opened it owns it.
pub fn empty_clipboard(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return Some(FALSE);
    }
    let clip = &mut user(cpu).clipboard;
    let formats = std::mem::take(&mut clip.formats);
    let text = std::mem::take(&mut *clip.text);
    clip.owner = clip.open_hwnd;
    for entry in text {
        crate::win16::clipboard::free_owned_text(cpu, entry.win16);
    }
    drop_clipboard_text_copies(cpu);
    let mut gone: Vec<u32> = formats
        .iter()
        .filter(|f| ENH_META_FILES.contains(&f.0))
        .map(|f| f.1)
        .collect();
    // Both formats may hold the same metafile.
    gone.dedup();
    for h in gone {
        free_enh_meta_file(cpu, h);
    }
    crate::win16::ole_clipboard_replaced(cpu);
    Some(TRUE)
}

/// CF_ENHMETAFILE and CF_DSPENHMETAFILE.
const ENH_META_FILES: [u32; 2] = [14, 0x8E];

/// The system owns the data put on the clipboard (SetClipboardData in
/// the Platform SDK): an enhanced metafile outlives the program that put
/// it there, and goes when the clipboard is emptied or the format is set
/// again. One from GetEnhMetaFileA keeps its file open until then.
fn free_enh_meta_file(cpu: &mut Cpu, handle: u32) {
    if crate::win32::gdi32::emf::is_system_owned(cpu, handle) {
        crate::win32::gdi32::emf::delete_enh_meta_file(cpu, &[handle]);
    }
}

const CF_TEXT: u32 = crate::win16::clipboard::CF_TEXT;
const CF_OEMTEXT: u32 = 7;
const CF_LOCALE: u32 = 16;

fn clipboard_text_format(format: u32) -> bool {
    matches!(format, CF_TEXT | CF_OEMTEXT | CF_LOCALE)
}

/// Windows 98 SE makes the keyboard-layout handle and OEM text
/// available when the clipboard is closed after publishing ANSI text.
fn finish_clipboard_text(cpu: &mut Cpu) {
    let Some(i) = clipboard_text_index(cpu, CF_TEXT) else {
        return;
    };
    if is_clipboard_format_available(cpu, &[CF_LOCALE]) == Some(FALSE) {
        let handle = get_keyboard_layout(cpu, &[]).unwrap_or(0);
        add_derived_text(cpu, CF_LOCALE, handle.to_le_bytes().to_vec());
    }
    if is_clipboard_format_available(cpu, &[CF_OEMTEXT]) == Some(FALSE) {
        let bytes = &user(cpu).clipboard.text[i].bytes;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let ansi = bytes[..end].to_vec();
        let units = crate::win32::nls::ansi(cpu).decode(&ansi);
        let mut oem = crate::win32::nls::oem(cpu).encode(&units);
        oem.push(0);
        add_derived_text(cpu, CF_OEMTEXT, oem);
    }
}

fn add_derived_text(cpu: &mut Cpu, format: u32, bytes: Vec<u8>) {
    let text = ClipboardText {
        format,
        bytes,
        convert_win32: true,
        win16: 0,
        derived_from_text: true,
    };
    publish_clipboard_data(cpu, format, 0, Some(text));
}

fn drop_clipboard_text_copies(cpu: &mut Cpu) {
    for (pid, handle) in std::mem::take(&mut *user(cpu).clipboard.text_copies) {
        crate::win32::kernel32::free_clipboard_copy(cpu, pid, handle);
    }
}

pub(crate) fn forget_clipboard_text_copy(cpu: &mut Cpu, handle: u32) {
    let pid = super::current_pid(cpu);
    user(cpu).clipboard.text_copies.retain(|copy| *copy != (pid, handle));
}

fn publish_clipboard_data(
    cpu: &mut Cpu,
    format: u32,
    data: u32,
    text: Option<ClipboardText>,
) -> u32 {
    if format == CF_TEXT {
        for derived in [CF_LOCALE, CF_OEMTEXT] {
            let clip = &mut user(cpu).clipboard;
            if let Some(i) = clip.text.iter().position(|entry| {
                entry.format == derived && entry.derived_from_text
            }) {
                let previous = clip.text.remove(i);
                clip.formats.retain(|entry| entry.0 != derived);
                crate::win16::clipboard::free_owned_text(cpu, previous.win16);
            }
        }
    }
    let clip = &mut user(cpu).clipboard;
    let old_data = match clip.formats.iter_mut().find(|f| f.0 == format) {
        Some(f) => std::mem::replace(&mut f.1, data),
        None => {
            clip.formats.push((format, data));
            0
        }
    };
    let old_text = clip.text.iter().position(|entry| entry.format == format)
        .map(|index| clip.text.remove(index));
    let keep_win16 = text.as_ref().map_or(0, |entry| entry.win16);
    if let Some(old_text) = old_text
        && old_text.win16 != keep_win16
    {
        crate::win16::clipboard::free_owned_text(cpu, old_text.win16);
    }
    if let Some(text) = text {
        user(cpu).clipboard.text.push(text);
    }
    if ENH_META_FILES.contains(&format) && old_data != data {
        crate::win32::gdi32::emf::give_to_system(cpu, data);
        // The old one goes even where the other format holds it too, as
        // on Windows 98 SE (fixtures/probe-enh-metafile, "one in both",
        // "the first replaced").
        free_enh_meta_file(cpu, old_data);
    }
    if data == 0 { format } else { data }
}

/// SetClipboardData(format, data).
pub fn set_clipboard_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (format, data) = (args[0], args[1]);
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return Some(0);
    }
    let text = if clipboard_text_format(format) && data != 0 {
        forget_clipboard_text_copy(cpu, data);
        crate::win32::kernel32::global_bytes(cpu, data).map(|bytes| ClipboardText {
            format,
            bytes,
            convert_win32: false,
            win16: 0,
            derived_from_text: false,
        })
    } else {
        None
    };
    Some(publish_clipboard_data(cpu, format, data, text))
}

pub(crate) fn set_win16_clipboard_text(cpu: &mut Cpu, handle: u16, bytes: Vec<u8>) -> u32 {
    set_win16_clipboard_block(cpu, CF_TEXT, handle, bytes)
}

pub(crate) fn set_win16_clipboard_block(
    cpu: &mut Cpu,
    format: u32,
    handle: u16,
    bytes: Vec<u8>,
) -> u32 {
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return 0;
    }
    let text = ClipboardText {
        format,
        bytes,
        convert_win32: true,
        win16: handle,
        derived_from_text: false,
    };
    publish_clipboard_data(cpu, format, u32::from(handle), Some(text))
}

/// The native handle in the system clipboard, when this task opened it.
fn clipboard_handle(cpu: &mut Cpu, format: u32) -> Option<u32> {
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return None;
    }
    user(cpu).clipboard.formats.iter().find(|f| f.0 == format).map(|f| f.1)
}

// Older saves contain untyped handles. Only new publications can be
// copied between tasks because they record the data and its source.
fn clipboard_text_index(cpu: &mut Cpu, format: u32) -> Option<usize> {
    user(cpu).clipboard.text.iter().position(|entry| entry.format == format)
}

/// GetClipboardData(format). Copies of Win16 text in a Win32 heap
/// remain live while the clipboard is open.
pub fn get_clipboard_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(handle) = clipboard_handle(cpu, args[0]) else {
        return Some(0);
    };
    let Some(i) = clipboard_text_index(cpu, args[0]) else {
        return Some(handle);
    };
    let pid = super::current_pid(cpu);
    let entry = &user(cpu).clipboard.text[i];
    if !entry.convert_win32 {
        return Some(handle);
    }
    let bytes = entry.bytes.clone();
    let Some(copy) = crate::win32::kernel32::global_moveable_of(cpu, &bytes) else {
        return Some(0);
    };
    user(cpu).clipboard.text_copies.push((pid, copy));
    Some(copy)
}

/// The Win16 caller's clipboard handle, making a single system-owned
/// Win16 block on the first read of text supplied by a Win32 program.
pub(crate) fn get_win16_clipboard_text(cpu: &mut Cpu, format: u32) -> Option<u16> {
    clipboard_handle(cpu, format)?;
    let i = clipboard_text_index(cpu, format)?;
    let entry = &user(cpu).clipboard.text[i];
    if entry.win16 != 0 {
        return Some(entry.win16);
    }
    let bytes = entry.bytes.clone();
    let handle = crate::win16::clipboard::copy_owned_text(cpu, &bytes)?;
    user(cpu).clipboard.text[i].win16 = handle;
    Some(handle)
}

pub(crate) fn clipboard_has_global_data(cpu: &mut Cpu, format: u32) -> bool {
    clipboard_text_index(cpu, format).is_some()
}

/// Clipboard-owned text used by the Win16 OLE data object.
pub(crate) fn clipboard_bytes(cpu: &mut Cpu, format: u32) -> Option<Vec<u8>> {
    let i = clipboard_text_index(cpu, format)?;
    Some(user(cpu).clipboard.text[i].bytes.clone())
}

/// IsClipboardFormatAvailable(format).
pub fn is_clipboard_format_available(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let clip = &user(cpu).clipboard;
    Some(clip.formats.iter().any(|f| f.0 == args[0]) as u32)
}

/// GetClipboardOwner.
pub fn get_clipboard_owner(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(user(cpu).clipboard.owner)
}

/// Win16's GetPriorityClipboardFormat: the first of `formats` that the
/// clipboard has, -1 when it has none of them, and 0 when it is empty.
pub fn priority_clipboard_format(cpu: &mut Cpu, formats: &[u16]) -> i32 {
    let clip = &user(cpu).clipboard;
    if clip.formats.is_empty() {
        return 0;
    }
    let has = |format: u16| clip.formats.iter().any(|f| f.0 == format as u32);
    formats.iter().find(|&&f| has(f)).map_or(-1, |&f| f as i32)
}

/// GetOpenClipboardWindow.
pub fn get_open_clipboard_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(user(cpu).clipboard.open_hwnd)
}

/// CountClipboardFormats.
pub fn count_clipboard_formats(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(user(cpu).clipboard.formats.len() as u32)
}

/// EnumClipboardFormats(format): the one after it, 0 after the last.
pub fn enum_clipboard_formats(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !open_by_me(cpu) {
        set_error(cpu, ERROR_CLIPBOARD_NOT_OPEN);
        return Some(0);
    }
    let formats = &user(cpu).clipboard.formats;
    let next = if args[0] == 0 {
        formats.first()
    } else {
        let i = formats.iter().position(|f| f.0 == args[0]);
        i.and_then(|i| formats.get(i + 1))
    };
    let next = next.map_or(0, |f| f.0);
    set_error(cpu, 0);
    Some(next)
}

/// RegisterClipboardFormatA(name): an atom, as RegisterWindowMessageA's.
pub fn register_clipboard_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[0])?;
    if name.is_empty() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(super::class::atom(user(cpu), &name) as u32)
}

/// GetClipboardFormatNameA(format, buffer, size).
pub fn get_clipboard_format_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (format, buffer, size) = (args[0], args[1], args[2]);
    let name = format
        .checked_sub(0xC000)
        .and_then(|i| user(cpu).registered.get(i as usize).cloned());
    match name {
        Some(name) => Some(super::copy_out(cpu, buffer, size, name.as_bytes())),
        None => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            Some(0)
        }
    }
}

/// SetLastErrorEx(code, type).
pub fn set_last_error_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_error(cpu, args[0]);
    Some(0)
}

crate::state_fields!(Input {
    queues,
    foreground,
    last_input,
    launched,
    win16,
    capture,
    defers,
    cursor,
    keys,
    async_keys,
    clip,
    cursor_handle,
    cursor_image,
    legacy_cursor_count,
    cursor_since,
    held,
    device_pos,
    buttons,
    presses,
    releases,
    last_click,
    menu_keys,
    sys_key,
    tracking,
    saver_active,
    saver_timeout,
    idle_since,
    saver_due,
    narrow_cursor_counts,
    cursor_counts,
    attached,
    boxed,
    hardware_input,
    closed_front,
    fronts
} skip {
    recentred,
    extra
});
crate::state_fields!(Activation {
    queue,
    active,
    focus
});
pub const CARET_BLINK_SAVED: u16 = 224;

crate::state_fields!(Caret {
    hwnd,
    bitmap,
    width,
    height,
    pos,
    hidden,
    on,
    dark,
    blink
});
crate::state_fields!(Clipboard {
    open_tid,
    open_hwnd,
    owner,
    formats,
    text,
    text_copies
});
crate::state_fields!(ClipboardText { format, bytes, convert_win32, win16, derived_from_text });

#[cfg(test)]
mod tests {
    use super::*;

    /// GetKeyNameTextA names every scan code up to 58h as Windows 98 SE
    /// does, with and without the extended bit: the table the probe in
    /// fixtures/probe-hotkey-control logged there.
    #[test]
    fn key_names_are_windows_98s() {
        let log = include_str!("../../../fixtures/probe-hotkey-control/results-win98se-86box.txt");
        let table = log
            .split("GetKeyNameTextA by scan code")
            .nth(1)
            .expect("the probe's table of key names");
        let mut rows = 0;
        for line in table.lines().skip(1) {
            let Some((code, names)) = line.trim().split_once(": ") else {
                continue;
            };
            let Ok(scan) = u8::from_str_radix(code, 16) else {
                continue;
            };
            let (normal, extended) = names.split_once(" / ").unwrap();
            let unquote = |s: &str| s.trim_matches('"').to_string();
            let name = |e| key_name_text(scan, e).unwrap_or_default();
            assert_eq!(name(false), unquote(normal), "scan {scan:02X}");
            assert_eq!(name(true), unquote(extended), "scan {scan:02X} extended");
            rows += 1;
        }
        assert_eq!(rows, 0x58);
    }

    /// The function an activation message for `hwnd` calls.
    fn activation_call(cpu: &mut Cpu, hwnd: u32) -> u32 {
        match activate_send(cpu, hwnd, WM_ACTIVATE, WA_INACTIVE, 0, 1) {
            Next::Call { target, .. } => target,
            _ => 0,
        }
    }

    /// An activation message to a window of another Win16 task is sent,
    /// and the task that activates waits for it, as Windows 3.1's
    /// activation does; to a window of a thread that isn't a task, or of
    /// a client task, which takes no sent message between its calls, it
    /// is queued.
    #[test]
    fn activation_messages_between_tasks_are_sent() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::message::tests::win16_process(&mut cpu, &[1, 2, 4]);
        cpu.bus.win32.win16.clients.push(crate::win16::flat::Client {
            tid: 4,
            ..Default::default()
        });
        let window = |tid| window::Window {
            tid,
            ..Default::default()
        };
        let task = user(&mut cpu).new_window(window(2)).expect("a window");
        let other = user(&mut cpu).new_window(window(3)).expect("a window");
        let client = user(&mut cpu).new_window(window(4)).expect("a window");
        let send = address_of(&cpu, "SendMessageA");
        assert_eq!(activation_call(&mut cpu, task), send);
        let notify = address_of(&cpu, "SendNotifyMessageA");
        assert_eq!(activation_call(&mut cpu, other), notify);
        assert_eq!(activation_call(&mut cpu, client), notify);
    }

    /// The hit test codes across the caption of a window, every second
    /// pixel from 64 in from its right edge, as letters: the code plus
    /// 'A' (C caption, D system menu, I minimize, J maximize, U close,
    /// S border).
    fn caption_codes(cpu: &mut Cpu, style: u32, rect: Rect) -> String {
        let w = window::Window {
            style,
            rect,
            client: Rect::new(rect.left, rect.bottom, rect.left, rect.bottom),
            ..Default::default()
        };
        let state = user(cpu);
        let hwnd = state.new_window(w).expect("a window");
        let y = rect.top + metric(33) + metric(4) / 2;
        (rect.right - 64..rect.right)
            .step_by(2)
            .map(|x| char::from(b'A' + hit_test(state, hwnd, x, y) as u8))
            .collect()
    }

    /// A minimized window is hit-tested as its caption, buttons and all,
    /// inside a 4-pixel frame whatever its own frame, and the frame is the
    /// caption. Windows 98 SE gives the codes across the right end, and
    /// the system menu 4 pixels in from the left and the caption in the
    /// middle (fixtures/probe-minimized); the frame on the left, the top
    /// and the bottom is taken to be like the right's. The window of
    /// Yoda Stories' Hide Me! has a minimize box and no maximize box
    /// (#3102).
    #[test]
    fn a_minimized_window_hit_tests_its_caption_buttons() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE;
        let normal = caption_codes(&mut cpu, style, Rect::new(50, 50, 350, 250));
        assert_eq!(normal, "CCCCIIIIIIIIIJJJJJJJJJUUUUUUUUUS");
        let r = Rect::new(0, 456, 160, 480);
        let minimized = caption_codes(&mut cpu, style | WS_MINIMIZE, r);
        assert_eq!(minimized, "CCCIIIIIIIIIJJJJJJJJJUUUUUUUUUCC");
        let state = user(&mut cpu);
        let w = window::Window {
            style: style | WS_MINIMIZE,
            rect: r,
            ..Default::default()
        };
        let hwnd = state.new_window(w).expect("a window");
        assert_eq!(hit_test(state, hwnd, 4, 468), HTSYSMENU);
        assert_eq!(hit_test(state, hwnd, 80, 468), HTCAPTION);
        assert_eq!(hit_test(state, hwnd, 2, 468), HTCAPTION);
        assert_eq!(hit_test(state, hwnd, 150, 468), HTCLOSE);
        assert_eq!(hit_test(state, hwnd, 150, 457), HTCAPTION);
        assert_eq!(hit_test(state, hwnd, 150, 478), HTCAPTION);
    }

    /// The caret's blinks are messages of a system timer that
    /// DispatchMessage runs, 500 ms apart where no program set the time.
    /// Another place shows the caret and starts the time again, the same
    /// place and SetCaretBlinkTime don't show it, and ShowCaret leaves a
    /// caret that blinked away as it is (fixtures/probe-caret-blink).
    #[test]
    fn the_caret_blinks_when_its_timer_is_dispatched() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let hwnd = user(&mut cpu)
            .new_window(window::Window {
                style: WS_VISIBLE,
                rect: Rect::new(0, 0, 100, 100),
                client: Rect::new(0, 0, 100, 100),
                ..Default::default()
            })
            .expect("a window");
        let timer = |cpu: &mut Cpu| {
            let mut own = user(cpu).timers.iter().filter(|t| t.hwnd == hwnd && t.system);
            let t = own.next().map(|t| (t.id, t.elapse));
            assert!(own.next().is_none(), "one timer");
            t
        };
        let dispatch = |cpu: &mut Cpu| {
            write_words(cpu, 0x5000, &[hwnd, 0x118, ID_CARET, CARET_PROC, 0, 0, 0]);
            super::super::message::dispatch_message(cpu, &[0x5000]);
            user(cpu).caret.on
        };
        assert_eq!(create_caret(&mut cpu, &[hwnd, 0, 2, 16]), Some(TRUE));
        show_caret(&mut cpu, &[hwnd]);
        assert_eq!(timer(&mut cpu), Some((ID_CARET, 500)));
        assert!(user(&mut cpu).caret.on);
        assert!(!dispatch(&mut cpu));
        assert!(dispatch(&mut cpu));
        assert!(!dispatch(&mut cpu));
        // The caret starts at (0, 0).
        set_caret_pos(&mut cpu, &[0, 0]);
        assert!(!user(&mut cpu).caret.on, "the same place");
        hide_caret(&mut cpu, &[hwnd]);
        show_caret(&mut cpu, &[hwnd]);
        assert!(!user(&mut cpu).caret.on, "hidden and shown while away");
        hide_caret(&mut cpu, &[hwnd]);
        assert!(!dispatch(&mut cpu));
        show_caret(&mut cpu, &[hwnd]);
        assert!(user(&mut cpu).caret.on, "a blink while hidden");
        hide_caret(&mut cpu, &[hwnd]);
        dispatch(&mut cpu);
        show_caret(&mut cpu, &[hwnd]);
        assert!(!user(&mut cpu).caret.on, "another blink while hidden");
        set_caret_pos(&mut cpu, &[5, 0]);
        assert!(user(&mut cpu).caret.on, "another place");
        assert!(!dispatch(&mut cpu));
        assert_eq!(set_caret_blink_time(&mut cpu, &[200]), Some(TRUE));
        assert_eq!(timer(&mut cpu), Some((ID_CARET, 200)));
        assert!(!user(&mut cpu).caret.on, "another time");
        // The time keeps 16 bits, and outlives the caret.
        set_caret_blink_time(&mut cpu, &[100_000]);
        assert_eq!(timer(&mut cpu), Some((ID_CARET, 34464)));
        set_caret_blink_time(&mut cpu, &[u32::MAX]);
        destroy_caret(&mut cpu, &[]);
        assert_eq!(get_caret_blink_time(&mut cpu, &[]), Some(0xFFFF));
        set_caret_blink_time(&mut cpu, &[300]);
        create_caret(&mut cpu, &[hwnd, 0, 2, 16]);
        assert_eq!(timer(&mut cpu), Some((ID_CARET, 300)));
        assert_eq!(user(&mut cpu).caret.pos, (5, 0), "the last one's place");
        destroy_caret(&mut cpu, &[]);
        assert_eq!(timer(&mut cpu), None);
    }

    /// ShowCursor's count is 16 bits, as Windows 9x's USER keeps it: it
    /// wraps from -32768 to 32767 and back, and comes back sign-extended.
    /// Dark Omen's loop that calls ShowCursor(FALSE) while the count is
    /// below 0 ends at the wrap, from any count it starts at. That
    /// includes F231607Ch, the 32-bit count a state saved by an older
    /// build inside the loop holds: its low 16 bits are taken.
    #[test]
    fn show_cursor_counts_in_16_bits() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(u32::MAX));
        assert_eq!(show_cursor(&mut cpu, &[1]), Some(0));
        user(&mut cpu).input.set_cursor_count(0, i32::from(i16::MIN));
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(32767));
        assert_eq!(show_cursor(&mut cpu, &[1]), Some(-32768i32 as u32));
        for start in [-1, -2, i32::from(i16::MIN), 0xF231_607C_u32 as i32] {
            user(&mut cpu).input.legacy_cursor_count = Lost(Some(start));
            mend_cursor_count(&mut cpu.bus.win32);
            assert_eq!(display_cursor_count(&cpu.bus.win32), start);
            let calls = (1..=65536)
                .find(|_| show_cursor(&mut cpu, &[0]).is_some_and(|c| (c as i32) >= 0))
                .expect("the loop ends");
            assert!(calls <= 32768, "{calls} calls from {start}");
        }
    }

    #[test]
    fn version_158_cursor_counts_load_and_round_trip() {
        use crate::savestate::{Reader, State as _, Writer};

        let tag = b"W32 ";
        let mut saved = Writer::new();
        saved.section(tag, CURSOR_COUNTS_SAVED, |w| {
            let input = Input::default();
            let start = w.buf.len();
            input.save(w);
            // Remove the launcher list between last_input and win16.
            let mut prefix = Writer::new();
            input.queues.save(&mut prefix);
            input.foreground.save(&mut prefix);
            input.last_input.save(&mut prefix);
            let before = start + prefix.buf.len();
            input.launched.save(&mut prefix);
            w.buf.drain(before..start + prefix.buf.len());

            // Strip the fields appended after version 158, then put
            // the old map where it had it.
            let mut newer = Writer::new();
            input.cursor_counts.save(&mut newer);
            input.attached.save(&mut newer);
            input.boxed.save(&mut newer);
            input.fronts.save(&mut newer);
            input.hardware_input.save(&mut newer);
            input.closed_front.save(&mut newer);
            w.buf.truncate(w.buf.len() - newer.buf.len());
            BTreeMap::from([(10u32, -2i16), (20, 3)]).save(w);
            42u32.save(w);
        });
        let mut reader = Reader::new(&saved.buf).section(tag, CURSOR_COUNTS_SAVED).unwrap();
        let mut win32 = Win32::default();
        win32.user.input.load(&mut reader).unwrap();
        let mut next = 0u32;
        next.load(&mut reader).unwrap();
        assert_eq!(next, 42, "the old map ends before the next field");
        mend_cursor_count(&mut win32);
        assert_eq!(win32.user.input.cursor_count(10), -2);
        assert_eq!(win32.user.input.cursor_count(20), 3);

        let legacy = 0xF231_607C_u32 as i32;
        win32.user.input.set_cursor_count(30, legacy);
        // Saved and loaded in this build's own layout, which has the
        // wide counts.
        let mut saved = Writer::new();
        win32.user.input.save(&mut saved);
        let mut reader = Reader::new(&saved.buf);
        win32.user.input.load(&mut reader).unwrap();
        assert!(reader.is_empty());
        mend_cursor_count(&mut win32);
        assert_eq!(win32.user.input.cursor_count(10), -2);
        assert_eq!(win32.user.input.cursor_count(20), 3);
        assert_eq!(win32.user.input.cursor_count(30), legacy);
    }

    #[test]
    fn show_cursor_counts_follow_the_calling_thread() {
        use crate::win32::{
            Process,
            thread::{self, Thread},
        };

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let parent = Process {
            id: 1,
            threads: vec![
                Thread {
                    id: 10,
                    ..Thread::default()
                },
                Thread {
                    id: 11,
                    ..Thread::default()
                },
            ],
            current: Some(0),
            ..Process::default()
        };
        let child = Process {
            id: 2,
            threads: vec![Thread {
                id: 20,
                ..Thread::default()
            }],
            current: Some(0),
            ..Process::default()
        };
        cpu.bus.win32.processes = vec![parent, child];
        user(&mut cpu).input.foreground = 10;

        assert_eq!(show_cursor(&mut cpu, &[1]), Some(1));
        cpu.bus.win32.processes[0].current = Some(1);
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(-1i32 as u32));
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(-2i32 as u32));
        assert_eq!(display_cursor_count(&cpu.bus.win32), 1);
        thread::end(&mut cpu, 0, 1, 0);
        assert_eq!(user(&mut cpu).input.cursor_count(11), 0);
        cpu.bus.win32.processes[0].current = Some(0);
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(0));

        cpu.bus.win32.running = 1;
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(-1i32 as u32));
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(-2i32 as u32));
        user(&mut cpu).input.foreground = 20;
        assert_eq!(display_cursor_count(&cpu.bus.win32), -2);
        thread::end(&mut cpu, 1, 0, 0);
        cpu.bus.win32.running = 0;
        user(&mut cpu).input.foreground = 10;
        assert_eq!(display_cursor_count(&cpu.bus.win32), 0);
        assert_eq!(show_cursor(&mut cpu, &[0]), Some(-1i32 as u32));
        assert_eq!(show_cursor(&mut cpu, &[1]), Some(0));
    }

    #[test]
    fn fullscreen_cursor_follows_the_display_owner() {
        use crate::win32::{Process, ddraw, thread::Thread};

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let win32 = &mut cpu.bus.win32;
        win32.processes = [(1, 10), (2, 20)]
            .into_iter()
            .map(|(id, tid)| Process {
                id,
                threads: vec![Thread {
                    id: tid,
                    ..Thread::default()
                }],
                ..Process::default()
            })
            .collect();
        let state = &mut win32.user;
        let hwnd = state
            .new_window(window::Window {
                pid: 2,
                tid: 20,
                ..Default::default()
            })
            .expect("a window");
        state.desktop = true;
        state.input.foreground = 10;
        state.input.set_cursor_count(20, -1);

        let mut draw = ddraw::Object {
            pid: 2,
            ..Default::default()
        };
        draw.ddraw.get_or_insert_with(Default::default).hwnd = hwnd;
        win32.ddraw.objects.push(Some(draw));
        win32.ddraw.display.mode = (640, 480, 16);
        win32.ddraw.display.mode_owner = 1;
        assert_eq!(display_cursor_count(win32), -1, "DirectDraw window");

        win32.glide.owner = 1;
        win32.user.input.foreground = 20;
        assert_eq!(display_cursor_count(win32), 0, "Glide process");
    }

    #[test]
    fn a_retired_win16_queue_no_longer_controls_the_cursor() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.processes.push(crate::win32::Process {
            id: 2,
            threads: vec![crate::win32::thread::Thread {
                id: 20,
                ..Default::default()
            }],
            current: Some(0),
            ..Default::default()
        });
        let input = &mut user(&mut cpu).input;
        input.win16 = 1;
        input.foreground = WIN16_QUEUE;
        input.set_cursor_count(WIN16_QUEUE, 1);
        input.set_cursor_count(20, -1);
        assert_eq!(display_cursor_count(&cpu.bus.win32), 1);

        super::super::process_ended(&mut cpu, 1, &[]);

        assert_eq!(user(&mut cpu).input.cursor_count(WIN16_QUEUE), 0);
        assert_eq!(display_cursor_count(&cpu.bus.win32), -1);
    }

    /// GetAsyncKeyState reads the devices only when they have something
    /// it hasn't read: a key that goes down, and then up, is seen at the
    /// next call after each, and the calls in between read the state the
    /// system has.
    #[test]
    fn get_async_key_state_polls_only_for_new_input() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        user(&mut cpu).desktop = true;
        let esc = |cpu: &mut Cpu| get_async_key_state(cpu, &[0x1B]);
        assert_eq!(esc(&mut cpu), Some(0));
        assert_eq!(cpu.bus.win32.call_counts.device_polls, 0);
        crate::keyboard::key_event(&mut cpu.bus, 0x01, false, true, None);
        assert_eq!(esc(&mut cpu), Some(0xFFFF_8001), "pressed and down");
        assert_eq!(esc(&mut cpu), Some(0xFFFF_8000), "down");
        crate::keyboard::key_event(&mut cpu.bus, 0x01, false, false, None);
        assert_eq!(esc(&mut cpu), Some(0), "up");
        assert_eq!(esc(&mut cpu), Some(0), "up");
        let counts = cpu.bus.win32.call_counts;
        assert_eq!((counts.device_reads, counts.device_polls), (5, 2));
    }

    /// The asynchronous reads poll for the mouse only while the desktop
    /// is on the screen, where `poll` reads it, and then once for a move:
    /// the read after it finds the mouse where USER last saw it.
    #[test]
    fn async_reads_poll_for_a_moved_mouse_only_on_the_desktop() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let left = |cpu: &mut Cpu| get_async_key_state(cpu, &[0x01]);
        cpu.bus.mouse.move_by(10.0, 10.0);
        assert_ne!((cpu.bus.mouse.x, cpu.bus.mouse.y), (0, 0));
        assert_eq!(left(&mut cpu), Some(0));
        assert_eq!(left(&mut cpu), Some(0));
        assert_eq!(cpu.bus.win32.call_counts.device_polls, 0, "no desktop");
        user(&mut cpu).desktop = true;
        assert_eq!(left(&mut cpu), Some(0));
        assert_eq!(left(&mut cpu), Some(0));
        assert_eq!(cpu.bus.win32.call_counts.device_polls, 1, "the move, once");
        let mouse = (cpu.bus.mouse.x, cpu.bus.mouse.y);
        assert_eq!(user(&mut cpu).input.device_pos, mouse);
    }

    /// A program that hid the cursor and took the capture steers with
    /// the mouse: the host's mouse then counts as in use and moving by
    /// its motion, for a second after the last poll that saw it.
    #[test]
    fn a_hidden_captured_cursor_steers_with_the_mouse() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let now = cpu.bus.clock.now_ns();
        let hwnd = user(&mut cpu).new_window(window::Window::default());
        let hwnd = hwnd.expect("a window");
        user(&mut cpu).input.capture = hwnd;
        poll(&mut cpu);
        assert!(!cpu.bus.mouse.in_use(now), "the cursor shows");
        user(&mut cpu).input.set_cursor_count(0, -1);
        poll(&mut cpu);
        assert!(cpu.bus.mouse.in_use(now) && cpu.bus.mouse.moves_by_motion(now));
        assert!(!cpu.bus.mouse.moves_by_motion(now + 2_000_000_000));
        let mut other = Cpu::new(std::path::PathBuf::from("."));
        user(&mut other).input.set_cursor_count(0, -1);
        poll(&mut other);
        assert!(!other.bus.mouse.in_use(now), "no capture");
    }

    /// A program that hid the cursor and keeps putting it back with
    /// SetCursorPos steers with the mouse without a capture, as Dungeon
    /// Siege does (issue 3721), while it is in the foreground. One that
    /// moves a cursor that shows doesn't, nor one that puts the hidden
    /// cursor somewhere once.
    #[test]
    fn a_hidden_cursor_put_back_with_set_cursor_pos_steers_with_the_mouse() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let now = cpu.bus.clock.now_ns();
        set_cursor_pos(&mut cpu, &[320, 240]);
        poll(&mut cpu);
        assert!(!cpu.bus.mouse.in_use(now), "the cursor shows");
        user(&mut cpu).input.set_cursor_count(0, -1);
        poll(&mut cpu);
        assert!(!cpu.bus.mouse.in_use(now), "not put back while hidden");
        set_cursor_pos(&mut cpu, &[320, 240]);
        poll(&mut cpu);
        assert!(!cpu.bus.mouse.in_use(now), "put there once");
        set_cursor_pos(&mut cpu, &[320, 240]);
        poll(&mut cpu);
        assert!(cpu.bus.mouse.in_use(now) && cpu.bus.mouse.moves_by_motion(now));
        user(&mut cpu).input.foreground = 7;
        assert!(!steers_with_mouse(&mut cpu, None), "in the background");
        user(&mut cpu).input.foreground = 0;
        assert!(steers_with_mouse(&mut cpu, None));
        user(&mut cpu).input.set_cursor_count(0, 0);
        assert!(!steers_with_mouse(&mut cpu, None), "the cursor shows again");
        user(&mut cpu).input.set_cursor_count(0, -1);
        assert!(
            !steers_with_mouse(&mut cpu, None),
            "hidden again, not put back"
        );
    }

    /// With the mouse as the joystick, a program that keeps putting the
    /// hidden cursor back in the middle (Jane's F-15, #5677) doesn't put
    /// the stick back: it stays where the mouse went, by the host's
    /// pointer or by motion, until the program shows the cursor again. The
    /// stick is then at the cursor at once.
    #[test]
    fn a_cursor_put_back_leaves_the_mouse_joystick_where_it_is() {
        use crate::joystick::{JoystickSettings, JoystickType, TRIP_MIN, TRIP_RANGE};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_joystick(JoystickSettings {
            kind: JoystickType::Mouse,
            ..Default::default()
        });
        crate::win32::winmm::joy::tests::windows_screen(&mut cpu, 640, 480);
        let thread = current_own_queue(&cpu);
        let queue = current_queue(&cpu);
        user(&mut cpu).input.foreground = queue;
        let stick = |cpu: &mut Cpu| {
            set_cursor_pos(cpu, &[320, 240]);
            let (axes, _) = cpu.bus.joystick.joystick(&cpu.bus.mouse_stick(), 0).unwrap();
            (axes[0], axes[1])
        };
        let end = TRIP_MIN + TRIP_RANGE;
        let middle = (
            TRIP_MIN + TRIP_RANGE * 320 / 639,
            TRIP_MIN + TRIP_RANGE * 240 / 479,
        );
        cpu.bus.mouse.set_position(0, 479);
        assert_eq!(stick(&mut cpu), middle, "the cursor shows");
        user(&mut cpu).input.set_cursor_count(thread, -1);
        assert_eq!(stick(&mut cpu), middle);
        assert_eq!(stick(&mut cpu), middle);
        poll(&mut cpu);
        cpu.bus.mouse.set_position(639, 0);
        for _ in 0..3 {
            assert_eq!(stick(&mut cpu), (end, TRIP_MIN), "the pointer's place");
        }
        cpu.bus.mouse.move_by(-1000.0, 1000.0);
        assert_eq!(stick(&mut cpu), (TRIP_MIN, end), "the motion, to the edges");
        cpu.bus.mouse.move_by(320.0, -239.0);
        assert_eq!(stick(&mut cpu), middle);
        cpu.bus.mouse.move_by(1000.0, 0.0);
        user(&mut cpu).input.set_cursor_count(thread, 0);
        assert_eq!(stick(&mut cpu), middle, "the cursor is the stick again");
    }

    /// A program that hides the cursor and reads the mouse through
    /// DirectInput steers with it, whether it took the mouse or not
    /// (Adrenix acquires it non-exclusively, issue 917); with the cursor
    /// showing, only a mouse taken exclusively steers.
    #[test]
    fn a_hidden_cursor_with_a_directinput_mouse_steers_with_the_mouse() {
        use crate::win32::dinput;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let now = cpu.bus.clock.now_ns();
        dinput::acquired_mouse(&mut cpu, false);
        poll(&mut cpu);
        assert!(!cpu.bus.mouse.in_use(now), "the cursor shows");
        user(&mut cpu).input.set_cursor_count(0, -1);
        poll(&mut cpu);
        assert!(cpu.bus.mouse.in_use(now) && cpu.bus.mouse.moves_by_motion(now));
        let mut other = Cpu::new(std::path::PathBuf::from("."));
        user(&mut other).input.set_cursor_count(0, -1);
        poll(&mut other);
        assert!(!other.bus.mouse.in_use(now), "no DirectInput mouse");
        let mut taken = Cpu::new(std::path::PathBuf::from("."));
        dinput::acquired_mouse(&mut taken, true);
        poll(&mut taken);
        assert!(taken.bus.mouse.moves_by_motion(now), "taken exclusively");
    }

    /// Reading the devices while a program steers with the mouse changes
    /// nothing the program sees, so an idle proof's PeekMessage can still
    /// find that it changed nothing.
    #[test]
    fn steering_leaves_what_a_read_sees_as_it_was() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::dinput::acquired_mouse(&mut cpu, false);
        user(&mut cpu).input.set_cursor_count(0, -1);
        poll(&mut cpu);
        let before = seen(&mut cpu);
        poll(&mut cpu);
        assert!(cpu.bus.mouse.moves_by_motion(cpu.bus.clock.now_ns()));
        assert!(before.is_some() && seen(&mut cpu) == before);
    }

    /// A window shown under the cursor gets a WM_MOUSEMOVE where the
    /// cursor is, as a screen saver that hides the cursor on it expects.
    /// A move that leaves it under the cursor gives another. A raise that
    /// puts it under the cursor, or a change that leaves the same window
    /// under the cursor unmoved, gives none.
    #[test]
    fn a_window_shown_under_the_cursor_gets_a_mouse_move() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let screen = Rect::new(0, 0, 640, 480);
        // The desktop first, then a hidden window on it covering the
        // screen.
        let desktop = window::Window {
            rect: screen,
            client: screen,
            style: WS_VISIBLE,
            ..window::Window::default()
        };
        let desktop = user(&mut cpu).new_window(desktop).expect("the desktop");
        assert_eq!(desktop, DESKTOP);
        let w = window::Window {
            tid: 1,
            rect: screen,
            client: screen,
            parent: DESKTOP,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let state = user(&mut cpu);
        if let Some(d) = state.window_mut(DESKTOP) {
            d.children.push(hwnd);
        }
        state.desktop = true;
        state.input.cursor = (100, 120);
        let before = under_cursor(state);
        assert_ne!(before, hwnd, "hidden, it isn't under the cursor");
        let moves = |cpu: &mut Cpu| -> Vec<(u32, u32, u32)> {
            let q = user(cpu).queue_mut(1);
            let moves = q
                .input
                .iter()
                .map(|m| (m.hwnd, m.message, m.lparam))
                .collect();
            q.input.clear();
            moves
        };
        if let Some(w) = user(&mut cpu).window_mut(hwnd) {
            w.style |= WS_VISIBLE;
        }
        window_moved(&mut cpu, hwnd, before, true);
        assert_eq!(moves(&mut cpu), [(hwnd, WM_MOUSEMOVE, 120 << 16 | 100)]);
        window_moved(&mut cpu, hwnd, hwnd, false);
        assert_eq!(moves(&mut cpu), [], "nothing changed under the cursor");
        window_moved(&mut cpu, hwnd, DESKTOP, false);
        assert_eq!(moves(&mut cpu), [], "a raise alone gives none");
        window_moved(&mut cpu, hwnd, hwnd, true);
        assert_eq!(moves(&mut cpu), [(hwnd, WM_MOUSEMOVE, 120 << 16 | 100)]);
        // SetWindowRgn, without a redraw: taking the region away puts the
        // window under the cursor, and another call keeps it there. Each
        // gives a move (fixtures/probe-window-region).
        let nowhere = gdi32::region::Region::new();
        user(&mut cpu).window_mut(hwnd).expect("the window").region = Some(nowhere);
        for _ in 0..2 {
            window::set_window_rgn(&mut cpu, &[hwnd, 0, 0]);
            assert_eq!(moves(&mut cpu), [(hwnd, WM_MOUSEMOVE, 120 << 16 | 100)]);
        }
        assert_eq!(user(&mut cpu).input.cursor, (100, 120), "the cursor stays");
    }

    /// A window moved with its child under the cursor leaves the child
    /// under it, and the child gets the move, as the window it is in did.
    #[test]
    fn a_parent_moved_over_its_child_under_the_cursor_gives_the_child_a_move() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let screen = Rect::new(0, 0, 640, 480);
        let desktop = window::Window {
            rect: screen,
            client: screen,
            style: WS_VISIBLE,
            ..window::Window::default()
        };
        assert_eq!(
            user(&mut cpu).new_window(desktop).expect("the desktop"),
            DESKTOP
        );
        let parent = window::Window {
            tid: 1,
            rect: screen,
            client: screen,
            style: WS_VISIBLE,
            parent: DESKTOP,
            ..window::Window::default()
        };
        let parent = user(&mut cpu).new_window(parent).expect("a window");
        let child = window::Window {
            tid: 1,
            rect: screen,
            client: screen,
            style: WS_CHILD | WS_VISIBLE,
            parent,
            ..window::Window::default()
        };
        let child = user(&mut cpu).new_window(child).expect("a child");
        if let Some(d) = user(&mut cpu).window_mut(DESKTOP) {
            d.children.push(parent);
        }
        if let Some(p) = user(&mut cpu).window_mut(parent) {
            p.children.push(child);
        }
        let state = user(&mut cpu);
        state.desktop = true;
        state.input.cursor = (100, 120);
        let before = under_cursor(state);
        assert_eq!(before, child, "the child is under the cursor");
        window_moved(&mut cpu, parent, before, true);
        let q = user(&mut cpu).queue_mut(1);
        let got: Vec<(u32, u32, u32)> = q
            .input
            .iter()
            .map(|m| (m.hwnd, m.message, m.lparam))
            .collect();
        assert_eq!(got, [(child, WM_MOUSEMOVE, 120 << 16 | 100)]);
    }

    /// USER32 starts under a DirectDraw mode set before it: the cursor
    /// starts in the middle of that mode's screen. The desktop's middle
    /// would be off a mode smaller than the desktop.
    #[test]
    fn the_cursor_starts_in_the_middle_of_a_directdraw_mode_set_before_user32() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.ddraw.display.mode = (320, 200, 8);
        super::super::init(&mut cpu);
        assert_eq!(user(&mut cpu).input.cursor, (160, 100));
    }

    /// A relative mouse_event before any window moves from the middle of
    /// the screen, where the system starts the cursor. The system's start
    /// doesn't put the cursor back in the middle after the move.
    #[test]
    fn a_relative_mouse_event_before_user32_starts_moves_from_the_middle() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (w, h) = screen_size(&cpu);
        // MOUSEEVENTF_MOVE, 10 right and 5 down.
        mouse_event(&mut cpu, &[0x0001, 10, 5, 0, 0]);
        assert_eq!(user(&mut cpu).input.cursor, (w / 2 + 10, h / 2 + 5));
    }

    /// The window that becomes active as another goes, on Windows 98 SE
    /// (fixtures/probe-capture-hidden, `nextwin.c`): the owner for a popup,
    /// and the one active before for an overlapped window, also when it has
    /// an owner, whichever program's that one is. Then the next in the Z
    /// order. A minimize goes back to the one before too, but passes over
    /// tool windows and minimized ones. A capture is cancelled where
    /// Windows leaves the program no active window (`first_active`), so
    /// not as a popup's owner becomes active.
    #[test]
    fn the_window_active_before_follows_the_one_that_goes() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        window::create_desktop(&mut cpu);
        message::tests::process_with_threads(&mut cpu, &[1]);
        let mut add = |pid: u32, owner: u32, style: u32, ex_style: u32| {
            let state = user(&mut cpu);
            let w = window::Window {
                style: WS_VISIBLE | style,
                ex_style,
                parent: DESKTOP,
                owner,
                pid,
                tid: pid,
                ..Default::default()
            };
            let h = state.new_window(w).expect("a window");
            window::link(state, h, window::HWND_TOP);
            h
        };
        let shell = add(2, 0, 0, 0);
        let owner = add(1, 0, 0, 0);
        let peer = add(1, 0, 0, 0);
        let a = add(1, owner, 0, 0);
        let popup = add(1, owner, WS_POPUP, 0);
        let alone = add(1, 0, 0, 0);
        let top = add(1, 0, 0, 0);
        let mut next = |front: u32, before: u32, how: u32| {
            let state = user(&mut cpu);
            let queue = state.window_queue(front);
            state.input.foreground = queue;
            state.activation_mut(queue).active = front;
            *state.input.fronts = [front, before];
            other_window(&cpu, front, how)
        };
        for how in [HIDDEN, DESTROYED] {
            for before in [shell, peer] {
                assert_eq!(next(a, before, how), before);
                assert_eq!(next(popup, before, how), owner);
            }
            assert_eq!(next(popup, 0, how), owner);
            assert_eq!(next(alone, peer, how), peer);
            assert_eq!(next(alone, 0, how), top);
        }
        for h in [alone, a, popup] {
            assert_eq!(next(h, peer, MINIMIZED), peer);
            assert_eq!(next(h, 0, MINIMIZED), top);
            assert_eq!(next(h, GONE, MINIMIZED), top);
        }
        // The one before has gone: the Z order, not the owner. As `a` is
        // destroyed, the next one under it.
        assert_eq!(next(a, GONE, HIDDEN), top);
        assert_eq!(next(a, GONE, DESTROYED), peer);
        for how in [HIDDEN, DESTROYED] {
            assert_eq!(next(popup, GONE, how), owner);
        }
        let state = user(&mut cpu);
        // The one before is a tool window or minimized: only a minimize
        // passes over it.
        state.activation_mut(1).active = alone;
        state.input.foreground = 1;
        *state.input.fronts = [alone, peer];
        for (style, ex_style) in [(WS_MINIMIZE, 0), (0, WS_EX_TOOLWINDOW)] {
            let w = user(&mut cpu).window_mut(peer).unwrap();
            (w.style, w.ex_style) = (WS_VISIBLE | style, ex_style);
            assert_eq!(other_window(&cpu, alone, HIDDEN), peer);
            assert_eq!(other_window(&cpu, alone, DESTROYED), peer);
            assert_eq!(other_window(&cpu, alone, MINIMIZED), top);
        }
        let w = user(&mut cpu).window_mut(peer).unwrap();
        (w.style, w.ex_style) = (WS_VISIBLE | WS_DISABLED, 0);
        assert_eq!(other_window(&cpu, alone, HIDDEN), top);
        let state = user(&mut cpu);
        state.window_mut(peer).unwrap().style = WS_VISIBLE;
        for (h, first) in [(popup, false), (a, true), (alone, true)] {
            let queue = state.window_queue(h);
            state.activation_mut(queue).active = h;
            *state.input.fronts = [h, 0];
            assert_eq!(first_active(state, h, HIDDEN), first);
        }
        // What was active before: `a`, which then goes, and nothing after
        // the window in front went or none was in front.
        *state.input.fronts = [a, 0];
        activated_in_front(state, alone);
        assert_eq!(*state.input.fronts, [alone, a]);
        state.forget_fronts(|h| h == a);
        assert_eq!(*state.input.fronts, [alone, GONE]);
        state.forget_fronts(|h| h == alone);
        activated_in_front(state, top);
        assert_eq!(*state.input.fronts, [top, 0]);
        activated_in_front(state, 0);
        activated_in_front(state, a);
        assert_eq!(*state.input.fronts, [a, 0]);
        state.activation_mut(1).active = alone;
        for h in [shell, owner, peer, a, popup, top] {
            state.window_mut(h).unwrap().style |= WS_MINIMIZE;
        }
        state.window_mut(top).unwrap().style &= !WS_MINIMIZE;
        state.window_mut(top).unwrap().ex_style |= WS_EX_TOOLWINDOW;
        assert_eq!(other_window(&cpu, alone, MINIMIZED), 0);
    }

    /// A process whose second thread, 2, has a window `gone` with a key
    /// `message` for it queued, and the focus of its queue on another
    /// window, `focus`, while thread 1 has the foreground. Then `gone`
    /// goes, which keeps the key for the focus, and thread 2 runs.
    fn a_key_for_a_window_that_goes(cpu: &mut Cpu, message: u32) -> u32 {
        message::tests::process_with_threads(cpu, &[1, 2]);
        let state = user(cpu);
        let window = |tid| window::Window {
            tid,
            ..window::Window::default()
        };
        assert_eq!(state.new_window(window(0)), Some(DESKTOP));
        let front = state.new_window(window(1)).expect("a window");
        let gone = state.new_window(window(2)).expect("a window");
        let focus = state.new_window(window(2)).expect("a window");
        state.desktop = true;
        state.input.foreground = 1;
        state.activation_mut(1).focus = front;
        state.activation_mut(2).focus = focus;
        state.queue_mut(2).input.push_back(Msg {
            hwnd: gone,
            message,
            wparam: b'A' as u32,
            ..Msg::default()
        });
        message::kill_window_timers(cpu, gone);
        cpu.bus.win32.processes[0].current = Some(1);
        focus
    }

    /// A key queued for a window that is destroyed goes to the focus of
    /// its own thread's queue, also when another thread has the
    /// foreground, as on Windows 98 SE (probe-input-state/routes3.c, "A
    /// destroyed, other thread in front": target=C, the thread's focus,
    /// with another thread's window in the foreground). The key used to
    /// look for the foreground queue's focus, and a thread in the
    /// background lost it.
    #[test]
    fn a_key_for_a_destroyed_window_goes_to_its_threads_focus() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let focus = a_key_for_a_window_that_goes(&mut cpu, WM_KEYDOWN);
        let args = [0x10000, 0, 0, 0, 1];
        assert_eq!(message::peek_message(&mut cpu, &args), Some(TRUE));
        assert_eq!(cpu.bus.guest_read_32(0x10000), focus);
        assert_eq!(cpu.bus.guest_read_32(0x10004), WM_KEYDOWN);
    }

    /// A key thrown away, as one for a destroyed window is once its
    /// thread has no window to take it, moves the key state as one a
    /// hook throws away does. On Windows 98 SE a key down queued for the
    /// thread's last window, which went before the thread read it, isn't
    /// returned, and GetKeyState then has the key down, though it hadn't
    /// right after DestroyWindow; with an up queued behind the down, it
    /// has the key up (probe-input-state/routes3.c, "down, last window
    /// gone": after=0001, then state=ff80; "down and up, last window
    /// gone": state=0001). So a lost WM_KEYUP doesn't leave GetKeyState
    /// with the key held down for good.
    #[test]
    fn a_key_up_thrown_away_lets_the_key_go() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        a_key_for_a_window_that_goes(&mut cpu, WM_KEYUP);
        let state = user(&mut cpu);
        state.activation_mut(2).focus = 0;
        state.input.set_key(b'A' as usize, true);
        let args = [0x10000, 0, 0, 0, 1];
        assert_eq!(message::peek_message(&mut cpu, &args), Some(FALSE));
        assert!(user(&mut cpu).queue(2).is_some_and(|q| q.input.is_empty()));
        assert_eq!(user(&mut cpu).input.key(b'A' as usize) & 0x80, 0);
    }

    /// A thread with a root window and its children `a` and `b`, the
    /// foreground, and a key for `a` queued, which the thread then peeks
    /// at with PeekMessage's `flags`. The focus and active window are what
    /// `focus` and `active` say.
    fn a_key_read_with(
        cpu: &mut Cpu,
        focus: usize,
        active: usize,
        flags: u32,
    ) -> (Vec<u32>, Msg) {
        message::tests::process_with_threads(cpu, &[1]);
        let state = user(cpu);
        let window = |parent| window::Window {
            tid: 1,
            parent,
            ..window::Window::default()
        };
        assert_eq!(state.new_window(window(0)), Some(DESKTOP));
        let root = state.new_window(window(DESKTOP)).expect("a window");
        let a = state.new_window(window(root)).expect("a window");
        let b = state.new_window(window(root)).expect("a window");
        let windows = vec![0, root, a, b];
        state.desktop = true;
        state.input.foreground = 1;
        state.activation_mut(1).focus = windows[focus];
        state.activation_mut(1).active = windows[active];
        state.queue_mut(1).input.push_back(Msg {
            hwnd: a,
            message: WM_KEYDOWN,
            wparam: b'A' as u32,
            ..Msg::default()
        });
        let args = [0x10000, 0, 0, 0, flags];
        assert_eq!(message::peek_message(cpu, &args), Some(TRUE));
        let words: Vec<u32> = (0..7).map(|k| cpu.bus.guest_read_32(0x10000 + 4 * k)).collect();
        (windows, Msg::from_words(&words))
    }

    /// Windows 98 SE gives a queued key to the focus the thread has when
    /// it reads the key, though the window that had the focus when the
    /// key came still lives (probe-input-state/routes3.c, "live A, focus
    /// B": target=B; details.c, "live child": target=C). The key went to
    /// the window it was queued for.
    #[test]
    fn a_key_goes_to_the_focus_the_thread_has_when_it_reads_it() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (windows, m) = a_key_read_with(&mut cpu, 3, 1, 1);
        assert_eq!((m.hwnd, m.message), (windows[3], WM_KEYDOWN));
    }

    /// With no focus, Windows 98 SE gives a queued key to the active
    /// window as WM_SYSKEYDOWN (probe-input-state/routes3.c, "live A, no
    /// focus": msg=0104 target=R), as Microsoft's documentation of
    /// WM_SYSKEYDOWN says. It went to the window it was queued for as
    /// WM_KEYDOWN.
    #[test]
    fn a_key_with_no_focus_goes_to_the_active_window_as_a_system_key() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (windows, m) = a_key_read_with(&mut cpu, 0, 1, 1);
        assert_eq!((m.hwnd, m.message), (windows[1], WM_SYSKEYDOWN));
    }

    /// A PM_NOREMOVE peek with no focus sees the key as the active
    /// window's WM_SYSKEYDOWN, and the read after B gets the focus gives
    /// it to B as WM_KEYDOWN (probe-input-state/routes3.c, "no focus,
    /// peek" and "then focus B, read"). The peek stored its WM_SYSKEYDOWN
    /// in the queue, and the read gave that to B.
    #[test]
    fn a_peek_with_no_focus_leaves_the_key_as_it_came() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (windows, m) = a_key_read_with(&mut cpu, 0, 1, 0);
        assert_eq!((m.hwnd, m.message), (windows[1], WM_SYSKEYDOWN));
        let state = user(&mut cpu);
        let queued = state.queue(1).and_then(|q| q.input.front()).cloned();
        assert_eq!(queued.map(|m| m.message), Some(WM_KEYDOWN));
        state.activation_mut(1).focus = windows[3];
        let args = [0x10000, 0, 0, 0, 1];
        assert_eq!(message::peek_message(&mut cpu, &args), Some(TRUE));
        let words: Vec<u32> = (0..7).map(|k| cpu.bus.guest_read_32(0x10000 + 4 * k)).collect();
        let m = Msg::from_words(&words);
        assert_eq!((m.hwnd, m.message), (windows[3], WM_KEYDOWN));
    }

    #[test]
    fn input_state_reports_a_key_once_with_a_move_pending() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        message::tests::process_with_threads(&mut cpu, &[1]);
        let tid = current_tid(&cpu);
        let state = user(&mut cpu);
        let hwnd = state
            .new_window(window::Window {
                tid,
                ..window::Window::default()
            })
            .expect("a window");
        state.desktop = true;
        state.input.capture = hwnd;
        state.input.foreground = tid;
        state.activation_mut(tid).focus = hwnd;
        cpu.bus.mouse.move_by(10.0, 0.0);
        keybd_event(&mut cpu, &[b'A' as u32, 30, 0, 0]);
        assert_eq!(message::get_input_state(&mut cpu, &[]), Some(1));
        assert_eq!(message::get_input_state(&mut cpu, &[]), Some(0));
        assert_eq!(
            message::get_queue_status(&mut cpu, &[message::QS_INPUT]),
            Some((QS_MOUSEMOVE | QS_KEY) << 16)
        );
    }

    /// A grey arrow held down is one WM_KEYDOWN, extended, and stays
    /// down: its keystroke doesn't make another key go down and up.
    #[test]
    fn a_held_grey_arrow_stays_down() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        crate::keyboard::key_event(&mut cpu.bus, 0x48, true, true, None);
        poll(&mut cpu);
        assert!(user(&mut cpu).input.async_down(0x26), "Up is down");
        let tid = user(&mut cpu).window(hwnd).map(|w| w.tid).unwrap_or(0);
        let keys: Vec<(u32, u32)> = user(&mut cpu)
            .queue_mut(tid)
            .input
            .iter()
            .map(|m| (m.message, m.lparam))
            .collect();
        assert_eq!(keys, [(WM_KEYDOWN, 0x0148_0001)]);
    }

    /// Num Lock's message has the extended bit, as on Windows, so
    /// GetKeyNameTextA names it "Num Lock" and not "Pause".
    #[test]
    fn num_lock_is_an_extended_key() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        crate::keyboard::key_event(&mut cpu.bus, 0x45, false, true, None);
        poll(&mut cpu);
        let tid = user(&mut cpu).window(hwnd).map(|w| w.tid).unwrap_or(0);
        let keys: Vec<(u32, u32, u32)> = user(&mut cpu)
            .queue_mut(tid)
            .input
            .iter()
            .map(|m| (m.message, m.wparam, m.lparam))
            .collect();
        assert_eq!(keys, [(WM_KEYDOWN, 0x90, 0x0145_0001)]);
        let name = key_name_text(0x45, keys[0].2 & 1 << 24 != 0);
        assert_eq!(name.as_deref(), Some("Num Lock"));
    }

    /// With Num Lock on, the grey Left repeats and goes up, and Right goes
    /// down, before USER reads the keyboard: the repeat's keystroke, whose
    /// character is 0, is the grey Left's repeat, before its release. It
    /// isn't the keypad's 4, which would type a digit (issue 1193).
    #[test]
    fn a_grey_arrow_repeated_and_let_go_is_no_keypad_digit() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        // Num Lock on, in the BIOS's flags.
        cpu.bus.write_8(0x417, 0x20);
        crate::keyboard::key_event(&mut cpu.bus, 0x4B, true, true, None);
        poll(&mut cpu);
        // The keyboard's typematic repeat of the held Left comes due.
        cpu.bus.clock.icount += 100_000_000;
        crate::keyboard::typematic(&mut cpu.bus);
        crate::keyboard::key_event(&mut cpu.bus, 0x4B, true, false, None);
        crate::keyboard::key_event(&mut cpu.bus, 0x4D, true, true, None);
        poll(&mut cpu);
        let tid = user(&mut cpu).window(hwnd).map(|w| w.tid).unwrap_or(0);
        let keys: Vec<(u32, u32, u32)> = user(&mut cpu)
            .queue_mut(tid)
            .input
            .iter()
            .map(|m| (m.message, m.wparam, m.lparam))
            .collect();
        assert_eq!(
            keys,
            [
                (WM_KEYDOWN, 0x25, 0x014B_0001),
                (WM_KEYDOWN, 0x25, 0x414B_0001),
                (WM_KEYUP, 0x25, 0xC14B_0001),
                (WM_KEYDOWN, 0x27, 0x014D_0001),
            ]
        );
    }

    /// Win16's EnableHardwareInput, as Windows 98 SE has it
    /// (fixtures/probe-win16-user-31): it returns the value it was given
    /// before. While the devices are disabled, a key gives no message and
    /// GetAsyncKeyState still follows it, and the mouse does nothing: the
    /// cursor stays, and a button let go stays down. None of it comes
    /// once they are enabled.
    #[test]
    fn disabled_hardware_input_gives_no_messages() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        super::super::init(&mut cpu);
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        // The input goes to the window with the capture.
        user(&mut cpu).input.capture = hwnd;
        let taken = |cpu: &mut Cpu| -> Vec<u32> {
            poll(cpu);
            let q = &mut user(cpu).queue_mut(1).input;
            q.drain(..).map(|m| m.message).collect()
        };
        cpu.bus.mouse.button_down(0);
        assert_eq!(taken(&mut cpu), [WM_LBUTTONDOWN]);

        assert_eq!(enable_hardware_input(&mut cpu, 1), 1);
        assert_eq!(enable_hardware_input(&mut cpu, 0), 1);
        let cursor = user(&mut cpu).input.cursor;
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, true, None);
        cpu.bus.mouse.button_up(0);
        cpu.bus.mouse.move_by(30.0, 20.0);
        assert_eq!(taken(&mut cpu), [0; 0]);
        mouse_event(&mut cpu, &[1, 5, 5, 0, 0]);
        keybd_event(&mut cpu, &[0x42, 0x30, 0, 0]);
        assert_eq!(taken(&mut cpu), [0; 0]);
        let input = &user(&mut cpu).input;
        assert_eq!(input.cursor, cursor);
        assert!(input.async_down(0x41) && input.async_down(0x42));
        assert!(input.async_down(VK_LBUTTON));

        assert_eq!(enable_hardware_input(&mut cpu, 0), 0);
        assert_eq!(enable_hardware_input(&mut cpu, 5), 0);
        assert_eq!(taken(&mut cpu), [0; 0]);
        cpu.bus.mouse.move_by(3.0, 2.0);
        assert_eq!(taken(&mut cpu), [WM_MOUSEMOVE]);
        let moved = user(&mut cpu).input.cursor;
        assert_eq!(moved, (cursor.0 + 3, cursor.1 + 2), "it moves on from there");
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, false, None);
        assert_eq!(taken(&mut cpu), [WM_KEYUP]);
        assert_eq!(enable_hardware_input(&mut cpu, 1), 5);
    }

    /// Bit 30 of a key's release, as Windows 98 SE has it
    /// (fixtures/probe-win16-user-31): set when the window saw the key go
    /// down, for keybd_event also when a release came while the devices
    /// were disabled. The keyboard's own release always has it, also of a
    /// key held since before the desktop came, as Enter is when it started
    /// the program.
    #[test]
    fn a_release_says_whether_the_window_saw_the_key_down() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        super::super::init(&mut cpu);
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        // The high words of the keys' messages that came, read as a
        // message loop does.
        let read = |cpu: &mut Cpu| -> Vec<u32> {
            poll(cpu);
            let msgs: Vec<Msg> = user(cpu).queue_mut(1).input.drain(..).collect();
            for m in &msgs {
                message_taken(user(cpu), m);
            }
            msgs.iter().map(|m| m.lparam >> 16).collect()
        };
        let up = [0x41, 0x1E, 2, 0];
        keybd_event(&mut cpu, &[0x41, 0x1E, 0, 0]);
        keybd_event(&mut cpu, &up);
        assert_eq!(read(&mut cpu), [0x001E, 0xC01E]);
        keybd_event(&mut cpu, &up);
        assert_eq!(read(&mut cpu), [0x801E], "it is up already");

        enable_hardware_input(&mut cpu, 0);
        keybd_event(&mut cpu, &[0x41, 0x1E, 0, 0]);
        enable_hardware_input(&mut cpu, 1);
        keybd_event(&mut cpu, &up);
        assert_eq!(read(&mut cpu), [0x801E], "down while disabled");
        keybd_event(&mut cpu, &[0x41, 0x1E, 0, 0]);
        assert_eq!(read(&mut cpu), [0x001E]);
        enable_hardware_input(&mut cpu, 0);
        keybd_event(&mut cpu, &up);
        enable_hardware_input(&mut cpu, 1);
        keybd_event(&mut cpu, &up);
        assert_eq!(read(&mut cpu), [0xC01E], "let go while disabled");

        key_event(&mut cpu, 0x1C, false, false, false);
        assert_eq!(read(&mut cpu), [0xC01C], "held from before");
    }

    /// Where ClipCursor's rectangle keeps the cursor, as on Windows 98 SE
    /// (fixtures/probe-win16-user-31).
    #[test]
    fn a_clip_off_the_screen_takes_the_cursor_there() {
        let at = |clip: [i32; 4], x, y| {
            let input = Input {
                clip: Some(Rect::new(clip[0], clip[1], clip[2], clip[3])),
                ..Input::default()
            };
            clipped(&input, (640, 480), x, y)
        };
        assert_eq!(at([-20, -30, 220, 130], 0, -5), (0, 0));
        assert_eq!(at([-20, -30, 220, 130], 600, 400), (219, 129));
        assert_eq!(at([50, 60, 50, 60], 10, 10), (49, 59));
        assert_eq!(at([200, 150, 100, 50], 600, 400), (99, 49));
        assert_eq!(at([5000, 5000, 6000, 6000], 10, 10), (5000, 5000));
    }

    /// GetPriorityClipboardFormat, as Windows 98 SE has it
    /// (fixtures/probe-win16-user-31).
    #[test]
    fn the_first_format_the_clipboard_has_comes_first() {
        const CF_TEXT: u16 = 1;
        const CF_BITMAP: u16 = 2;
        const CF_OEMTEXT: u16 = 7;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let wanted = [CF_BITMAP, CF_TEXT, CF_OEMTEXT];
        assert_eq!(priority_clipboard_format(&mut cpu, &wanted), 0);
        user(&mut cpu).clipboard.formats.push((CF_TEXT as u32, 0x1234));
        assert_eq!(priority_clipboard_format(&mut cpu, &wanted), 1);
        assert_eq!(priority_clipboard_format(&mut cpu, &[CF_BITMAP]), -1);
        assert_eq!(priority_clipboard_format(&mut cpu, &[]), -1);
    }

    #[test]
    fn clipboard_text_survives_the_publisher_and_is_retired_on_replacement() {
        const CF_TEXT: u32 = crate::win16::clipboard::CF_TEXT;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let handle = 0x1234;
        let text = ClipboardText {
            format: CF_TEXT,
            bytes: b"Clipboard check\0".to_vec(),
            convert_win32: false,
            win16: 0,
            derived_from_text: false,
        };

        // This publisher has exited. Its window and heap are gone.
        publish_clipboard_data(&mut cpu, CF_TEXT, handle, Some(text));
        assert_eq!(
            clipboard_bytes(&mut cpu, CF_TEXT).as_deref(),
            Some(b"Clipboard check\0".as_slice())
        );
        // A delayed-rendering replacement must not expose the old bytes.
        publish_clipboard_data(&mut cpu, CF_TEXT, 0, None);
        assert!(clipboard_bytes(&mut cpu, CF_TEXT).is_none());
    }

    /// A held at a read, then let go, pressed and let go again before the
    /// next: the second press's keystroke is a new WM_KEYDOWN after A's
    /// WM_KEYUP, not a repeat of the first press, which a program that
    /// skips repeats would lose.
    #[test]
    fn a_key_pressed_again_before_the_read_is_no_repeat() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = window::Window {
            tid: 1,
            ..window::Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        user(&mut cpu).desktop = true;
        user(&mut cpu).input.foreground = 1;
        user(&mut cpu).activation_mut(1).focus = hwnd;
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, true, None);
        poll(&mut cpu);
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, false, None);
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, true, None);
        crate::keyboard::key_event(&mut cpu.bus, 0x1E, false, false, None);
        poll(&mut cpu);
        let tid = user(&mut cpu).window(hwnd).map(|w| w.tid).unwrap_or(0);
        let keys: Vec<(u32, u32, u32)> = user(&mut cpu)
            .queue_mut(tid)
            .input
            .iter()
            .map(|m| (m.message, m.wparam, m.lparam))
            .collect();
        assert_eq!(
            keys,
            [
                (WM_KEYDOWN, 0x41, 0x001E_0001),
                (WM_KEYUP, 0x41, 0xC01E_0001),
                (WM_KEYDOWN, 0x41, 0x001E_0001),
                (WM_KEYUP, 0x41, 0xC01E_0001),
            ]
        );
    }

    /// A program clips the cursor to its window at the desktop's 640x480,
    /// `set_mode` changes the display to 1024x768, and the program puts
    /// the cursor in the middle of the new screen: the clip is gone and
    /// the mouse takes the cursor to the new screen's far corner.
    fn check_mode_change_frees_clip(set_mode: impl FnOnce(&mut Cpu)) {
        use crate::video::adapter::{Adapter, VideoSetup};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        super::super::init(&mut cpu);
        user(&mut cpu).desktop = true;
        assert_eq!(screen_size(&cpu), (640, 480));
        let rect = 0x1_0000;
        write_words(&mut cpu, rect, &[0, 0, 640, 480]);
        clip_cursor(&mut cpu, &[rect]);
        assert_eq!(user(&mut cpu).input.clip, Some(Rect::new(0, 0, 640, 480)));
        set_mode(&mut cpu);
        assert_eq!(screen_size(&cpu), (1024, 768));
        assert_eq!(user(&mut cpu).input.clip, None);
        set_cursor_pos(&mut cpu, &[512, 384]);
        assert_eq!(user(&mut cpu).input.cursor, (512, 384));
        cpu.bus.mouse.move_by(1000.0, 1000.0);
        poll(&mut cpu);
        assert_eq!(user(&mut cpu).input.cursor, (1023, 767));
    }

    /// ChangeDisplaySettings frees the cursor that ClipCursor confined,
    /// as Windows does.
    #[test]
    fn change_display_settings_frees_the_clipped_cursor() {
        check_mode_change_frees_clip(|cpu| {
            let mode = Some((1024, 768, 32));
            let changed = super::super::sysparams::set_display_mode(cpu, mode);
            assert_eq!(changed, 0, "DISP_CHANGE_SUCCESSFUL");
        });
    }

    /// DirectDraw's SetDisplayMode frees it too: Zanzarah clips the
    /// cursor to its 640x480 window and then sets 1024x768 this way.
    #[test]
    fn set_display_mode_frees_the_clipped_cursor() {
        check_mode_change_frees_clip(|cpu| {
            let owner = 0x1000;
            let hr = crate::win32::ddraw::display::set_mode(cpu, owner, 1024, 768, 32);
            assert_eq!(hr, 0, "DD_OK");
        });
    }

    /// A process with the threads 10 and 11, each with a window that is
    /// its queue's active window and focus, and 10's queue in the
    /// foreground: the two windows.
    fn two_threads_with_windows(cpu: &mut Cpu) -> (u32, u32) {
        use crate::win32::{Process, thread::Thread};
        let threads = [10, 11].map(|id| Thread {
            id,
            ..Thread::default()
        });
        cpu.bus.win32.processes = vec![Process {
            id: 1,
            threads: threads.into(),
            current: Some(0),
            ..Process::default()
        }];
        let state = user(cpu);
        // The first handle is the desktop's.
        state.new_window(window::Window::default());
        let hwnds = [10, 11].map(|tid| {
            let w = window::Window {
                pid: 1,
                tid,
                ..Default::default()
            };
            let hwnd = state.new_window(w).expect("a window");
            let a = state.activation_mut(tid);
            a.active = hwnd;
            a.focus = hwnd;
            hwnd
        });
        state.input.foreground = 10;
        (hwnds[0], hwnds[1])
    }

    /// Thread 10 minimizes thread 11's window in front. With no window to
    /// take its place, 11's queue gives the foreground up all the same, and
    /// 10's active window stays as it is. Where the foreground left the
    /// queue meanwhile, the deactivation it has to do stays, also with
    /// another window of 11's to activate.
    #[test]
    fn a_window_another_thread_minimizes_leaves_the_front() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, theirs) = two_threads_with_windows(&mut cpu);
        user(&mut cpu).input.foreground = 11;
        assert_eq!(activate_other_window(&mut cpu, &[theirs, MINIMIZED]), Some(0));
        let state = user(&mut cpu);
        assert_eq!(state.input.foreground, 0);
        assert_eq!(state.queue_mut(11).activation, [EV_DEACTIVATE, 0, 0, 11]);
        assert_eq!(state.activation(10).active, mine);

        let second = window::Window {
            style: WS_VISIBLE,
            ..state.window(theirs).unwrap().clone()
        };
        let second = state.new_window(second).expect("a window");
        state.window_mut(DESKTOP).unwrap().children = vec![second];
        state.input.foreground = 10;
        let deactivate = [EV_DEACTIVATE, 0, 10, 11];
        state.queue_mut(11).activation = deactivate;
        assert_eq!(activate_other_window(&mut cpu, &[theirs, MINIMIZED]), Some(0));
        let state = user(&mut cpu);
        assert_eq!(state.input.foreground, 10);
        assert_eq!(state.queue_mut(11).activation, deactivate);
    }

    /// Thread 10 minimizes thread 11's window in front. Of 10's two windows
    /// the one that was active before comes in front, though the other is
    /// over it (fixtures/probe-show-other-thread, `process 52`), and else
    /// the top one.
    #[test]
    fn a_window_another_thread_minimizes_leaves_the_front_to_the_one_before() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, theirs) = two_threads_with_windows(&mut cpu);
        let state = user(&mut cpu);
        for hwnd in [mine, theirs] {
            state.window_mut(hwnd).unwrap().style = WS_VISIBLE;
        }
        let top = state.window(mine).unwrap().clone();
        let top = state.new_window(top).expect("a window");
        state.window_mut(DESKTOP).unwrap().children = vec![top, theirs, mine];
        state.input.foreground = 11;
        *state.input.fronts = [theirs, mine];
        assert_eq!(other_window(&cpu, theirs, MINIMIZED), mine);
        *user(&mut cpu).input.fronts = [theirs, 0];
        assert_eq!(other_window(&cpu, theirs, MINIMIZED), top);
    }

    /// The attaching thread's queue had the foreground and the other one no
    /// active window: the first one's active window and focus come to the
    /// shared queue, so the foreground window stays, and the last detach
    /// takes them back.
    #[test]
    fn attach_keeps_the_attaching_thread_s_foreground_window() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, _) = two_threads_with_windows(&mut cpu);
        *user(&mut cpu).activation_mut(11) = Activation {
            queue: 11,
            ..Activation::default()
        };
        assert_eq!(attach_thread_input(&mut cpu, &[10, 11, 1]), Some(1));
        let state = user(&mut cpu);
        assert_eq!(state.foreground_window(), mine);
        assert_eq!(state.activation(state.queue_key(1, 10)).focus, mine);
        assert_eq!(attach_thread_input(&mut cpu, &[10, 11, 0]), Some(1));
        let state = user(&mut cpu);
        assert_eq!(state.input.foreground, 10);
        assert_eq!(state.foreground_window(), mine);
        assert_eq!(state.activation(10).focus, mine);
    }

    /// Three threads joined in a chain, by a window of each that the next
    /// one's owns, share one queue in whatever order they are joined. When
    /// the one in the middle parts from the last, it still shares with the
    /// first, and a second join of two threads keeps them together.
    #[test]
    fn joined_threads_share_one_queue_in_any_order() {
        for turned in [false, true] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let state = user(&mut cpu);
            let mut pairs = [(12, 11), (11, 10)];
            if turned {
                pairs.reverse();
            }
            let keys = |state: &State| [10, 11, 12].map(|tid| state.queue_key(1, tid));
            for (from, to) in pairs {
                state.join(from, to);
            }
            assert_eq!(keys(state), [10; 3], "turned {turned}");
            state.join(10, 11);
            assert!(state.part(11, 10));
            let k = keys(state);
            assert!(k[0] == k[1] && k[1] == k[2], "turned {turned}: {k:?}");
            assert!(state.part(10, 11));
            assert_eq!(keys(state), [10, 11, 11], "turned {turned}");
            assert!(!state.part(10, 11));
            state.part_from_all(11);
            assert_eq!(keys(state), [10, 11, 12], "turned {turned}");
        }
    }

    /// A thread whose window is active and in the foreground is attached to
    /// one that hasn't taken its deactivation yet: the other's window hears
    /// of it all the same. (No probe has the threads joined that early.) An
    /// activation that is still to come for one of
    /// the threads stays in the shared queue.
    #[test]
    fn a_join_keeps_what_the_threads_have_to_hear() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, theirs) = two_threads_with_windows(&mut cpu);
        let state = user(&mut cpu);
        state.queue_mut(11).activation = [EV_DEACTIVATE, 0, 10, 11];
        state.join(10, 11);
        assert_eq!(state.foreground_window(), mine);
        assert_eq!(
            state.queue_mut(11).activation,
            [EV_LEFT, theirs, theirs, 11]
        );
        state.part(10, 11);
        state.queue_mut(10).activation = [EV_ACTIVATE, mine, 11, 10];
        state.queue_mut(11).activation = [0; 4];
        state.join(10, 11);
        assert_eq!(state.queue_mut(10).activation, [EV_ACTIVATE, mine, 11, 11]);
        assert_eq!(state.input.foreground, 11);
    }

    /// Two threads with an active window each are joined, by AttachThreadInput
    /// in either direction or by a window that gets an owner, or whose child
    /// goes to the other's window with SetParent: the
    /// newer thread's window is active in the joined queue, and in front in
    /// place of the older one's, which hears of it. It stays in front when
    /// the threads part (fixtures/probe-thread-activation, `joins.c`).
    #[test]
    fn a_join_keeps_the_newest_thread_s_active_window() {
        type Step = fn(&mut Cpu, u32, u32, bool);
        let attach: Step = |cpu, _, _, on| {
            attach_thread_input(cpu, &[10, 11, on as u32]);
        };
        let attach_to_old: Step = |cpu, _, _, on| {
            attach_thread_input(cpu, &[11, 10, on as u32]);
        };
        let owner: Step = |cpu, old, new, on| {
            let owner = if on { old } else { 0 };
            window::set_window_long(cpu, &[new, window::GWL_HWNDPARENT as u32, owner]);
        };
        let parent: Step = |cpu, old, new, on| {
            let state = user(cpu);
            // The window made last.
            let child = crate::win32::user32::handle(state.windows.len() - 1);
            let vars = vec![0, child, if on { old } else { new }, 0, 0];
            let mut t = Task {
                kind: 0,
                step: 1,
                scratch: 0,
                vars,
                resume: (0, 0),
            };
            window::set_parent_step(cpu, &mut t, 0);
        };
        for (name, step) in [
            ("child", parent),
            ("attach", attach),
            ("attach to the older thread", attach_to_old),
            ("owner", owner),
        ] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (old, new) = two_threads_with_windows(&mut cpu);
            let state = user(&mut cpu);
            let child = window::Window {
                pid: 1,
                tid: 11,
                parent: new,
                style: WS_CHILD,
                ..Default::default()
            };
            let child = state.new_window(child).expect("a window");
            state.window_mut(new).unwrap().children.push(child);
            step(&mut cpu, old, new, true);
            let state = user(&mut cpu);
            assert_eq!(state.queue_key(1, 10), state.queue_key(1, 11), "{name}");
            assert_eq!(state.foreground_window(), new, "{name}");
            assert_eq!(state.active_of(old), new, "{name}");
            let event = state.queue_mut(10).activation;
            assert_eq!(event[..3], [EV_LEFT, old, old], "{name}");
            step(&mut cpu, old, new, false);
            let state = user(&mut cpu);
            assert_eq!(state.foreground_window(), new, "{name}");
            assert_eq!(state.activation(10).active, 0, "{name}");
        }
    }

    /// A thread's window that another thread's owns goes: if the owner is in
    /// front and stays so, the thread's next unowned windows open behind.
    /// If the window that goes was in front, they don't
    /// (fixtures/probe-thread-activation, `joins.c` and `tied.c`).
    #[test]
    fn a_thread_that_parts_behind_opens_its_windows_behind() {
        for owned_in_front in [false, true] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (main, owned) = two_threads_with_windows(&mut cpu);
            let state = user(&mut cpu);
            state.window_mut(owned).unwrap().owner = main;
            if !owned_in_front {
                state.activation_mut(11).active = 0;
            }
            join_owner(&mut cpu, owned);
            let state = user(&mut cpu);
            assert_eq!(state.queue_key(1, 11), state.queue_key(1, 10));
            let front = if owned_in_front { owned } else { main };
            assert_eq!(state.foreground_window(), front);
            // Losing the owner alone doesn't count, which no probe shows.
            part_owner(state, owned);
            assert!(state.input.boxed.is_empty());
            join_owner(&mut cpu, owned);
            let state = user(&mut cpu);
            // As DestroyWindow does it: before the window hides, and again
            // as it is freed.
            part_gone(state, owned);
            part_window(state, &[owned]);
            assert_eq!(state.queue_key(1, 11), 11);
            assert_eq!(state.foreground_window(), front);
            assert_eq!(state.input.boxed.contains(&(1, 11)), !owned_in_front);
        }
    }

    /// What a thread's closed window gave it (`Input::closed_front`) is that
    /// thread's alone, also while it shares another thread's queue: only it
    /// may bring a window in front then
    /// (fixtures/probe-second-window, cases `J` and `L`).
    #[test]
    fn what_a_closed_window_gave_stays_with_its_thread_in_a_join() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (one, _) = two_threads_with_windows(&mut cpu);
        let state = user(&mut cpu);
        state.input.give_front(11);
        state.join(11, 10);
        assert_eq!(state.queue_key(1, 11), 10);
        for (thread, flags) in [(0, 0), (1, F_FOREGROUND)] {
            cpu.bus.win32.processes[0].current = Some(thread);
            assert_eq!(launcher_foreground(&cpu, one), flags);
        }
        let state = user(&mut cpu);
        assert!(!state.input.use_closed_front(10));
        assert!(state.input.use_closed_front(11));
        assert!(!state.input.use_closed_front(11));
    }

    /// Which window that goes from the front gives its thread the next turn
    /// (`Input::closed_front`), from the cases of
    /// fixtures/probe-second-window: one that SetWindowPos hides (`A`), but
    /// not one behind; and one destroyed, but not a dialog that hides and
    /// ends with the foreground going to its owner (`d`, `i`), nor one whose
    /// thread has another window that takes its place (`I`, `l`, `j`).
    #[test]
    fn an_ended_dialog_of_the_window_in_front_gives_no_turn() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (one, two) = two_threads_with_windows(&mut cpu);
        let state = user(&mut cpu);
        hidden_in_front(state, two);
        assert!(state.input.closed_front.is_empty());
        hidden_in_front(state, one);
        assert_eq!(*state.input.closed_front, [10]);

        for (how, turns) in [(DIALOG_ENDED, &[][..]), (DESTROYED, &[10])] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (one, two) = two_threads_with_windows(&mut cpu);
            let state = user(&mut cpu);
            state.window_mut(DESKTOP).unwrap().children = vec![one, two];
            state.window_mut(two).unwrap().style = WS_VISIBLE;
            state.window_mut(one).unwrap().owner = two;
            activate_other_window(&mut cpu, &[one, how]);
            let input = &user(&mut cpu).input;
            assert_eq!(input.foreground, 11, "{how}");
            assert_eq!(*input.closed_front, turns, "{how}");
        }

        for (how, owned) in [(DIALOG_ENDED, true), (DESTROYED, false), (HIDDEN, false)] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (one, two) = two_threads_with_windows(&mut cpu);
            let state = user(&mut cpu);
            let own = window::Window {
                tid: 10,
                style: WS_VISIBLE,
                ..state.window(two).unwrap().clone()
            };
            let own = state.new_window(own).expect("a window");
            state.window_mut(DESKTOP).unwrap().children = vec![one, own, two];
            state.window_mut(one).unwrap().owner = if owned { own } else { 0 };
            hidden_in_front(state, one);
            activate_other_window(&mut cpu, &[one, how]);
            let input = &user(&mut cpu).input;
            assert_eq!(input.foreground, 10, "{how}");
            assert!(input.closed_front.is_empty(), "{how}");
        }
    }

    /// A window that a window of the program in front owns may come in
    /// front as another program activates or shows it, also when the one
    /// in front didn't start that program (`YT0` of
    /// fixtures/probe-second-window). One with no owner or with an owner of
    /// the running program's own may not (`Yf0`, `xo0`), unless the thread
    /// has a window that the program in front owns (`ui0`, `uj0`).
    #[test]
    fn a_window_that_the_program_in_front_owns_comes_in_front() {
        use crate::win32::Process;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (setup, other) = two_threads_with_windows(&mut cpu);
        // The second thread is another program's, which runs.
        let win32 = &mut cpu.bus.win32;
        let thread = win32.processes[0].threads.remove(1);
        win32.processes.push(Process {
            id: 2,
            threads: vec![thread],
            current: Some(0),
            ..Process::default()
        });
        win32.running = 1;
        let state = user(&mut cpu);
        state.window_mut(other).unwrap().pid = 2;
        let [unowned, by_setup, by_own] = [0, setup, other].map(|owner| {
            let w = window::Window {
                pid: 2,
                tid: 11,
                owner,
                ..Default::default()
            };
            state.new_window(w).expect("a window")
        });
        state.window_mut(DESKTOP).unwrap().children = vec![setup, other, unowned, by_own];
        for hwnd in [unowned, by_own] {
            assert_eq!(launcher_foreground(&cpu, hwnd), 0);
            assert!(!may_bring_own_in_front(&cpu, hwnd));
        }
        let state = user(&mut cpu);
        state.window_mut(DESKTOP).unwrap().children.push(by_setup);
        for hwnd in [by_setup, unowned, by_own] {
            assert_eq!(launcher_foreground(&cpu, hwnd), F_FOREGROUND);
            assert!(may_bring_own_in_front(&cpu, hwnd));
        }

        // With that window in front, the setup's own windows may come there
        // (`s60`, `x60`), and no longer once another one is.
        cpu.bus.win32.running = 0;
        for (front, flags) in [(by_setup, F_FOREGROUND), (unowned, 0)] {
            let state = user(&mut cpu);
            state.input.foreground = 11;
            state.activation_mut(11).active = front;
            assert_eq!(launcher_foreground(&cpu, setup), flags);
        }
    }

    /// Threads that share a queue add up their ShowCursor counts, and take
    /// their own along when they part (fixtures/probe-thread-activation,
    /// "ShowCursor's count").
    #[test]
    fn joined_threads_add_up_their_cursor_counts() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        two_threads_with_windows(&mut cpu);
        let show = |cpu: &mut Cpu, thread: usize, show: u32| {
            cpu.bus.win32.processes[0].current = Some(thread);
            show_cursor(cpu, &[show]).unwrap() as i32
        };
        assert_eq!(show(&mut cpu, 0, 0), -1);
        assert_eq!(show(&mut cpu, 0, 0), -2);
        user(&mut cpu).join(11, 10);
        assert_eq!(show(&mut cpu, 1, 0), -3);
        assert_eq!(show(&mut cpu, 0, 0), -4);
        let state = user(&mut cpu);
        assert_eq!(state.input.cursor_count(state.queue_key(1, 11)), -4);
        state.part(11, 10);
        assert_eq!(show(&mut cpu, 1, 0), -2);
        assert_eq!(show(&mut cpu, 0, 1), -2);
    }

    /// An ended thread can't be attached to, and the end of the thread
    /// whose queue another shares gives that one its own queue back,
    /// with its windows' activation and the foreground.
    #[test]
    fn attaches_end_with_the_thread_attached_to() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, _) = two_threads_with_windows(&mut cpu);
        *user(&mut cpu).activation_mut(11) = Activation {
            queue: 11,
            ..Activation::default()
        };
        assert_eq!(attach_thread_input(&mut cpu, &[10, 11, 1]), Some(1));
        crate::win32::thread::end(&mut cpu, 0, 1, 0);
        let state = user(&mut cpu);
        assert!(state.input.attached.is_empty());
        assert_eq!(state.queue_key(1, 10), 10);
        assert_eq!(state.input.foreground, 10);
        assert_eq!(state.activation(10).active, mine);
        assert_eq!(state.activation(10).focus, mine);
        assert_eq!(attach_thread_input(&mut cpu, &[10, 11, 1]), Some(0));
        assert!(user(&mut cpu).input.attached.is_empty());
    }

    /// A thread that ends while its process goes on takes its windows
    /// with it, and their children, another thread's child too
    /// (fixtures/probe-thread-exit-windows). The other thread's own
    /// windows stay.
    #[test]
    fn a_thread_s_windows_go_when_it_ends() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let (mine, theirs) = two_threads_with_windows(&mut cpu);
        let state = user(&mut cpu);
        let child = window::Window {
            pid: 1,
            tid: 10,
            parent: theirs,
            ..Default::default()
        };
        let child = state.new_window(child).expect("a window");
        let parent = state.window_mut(theirs).expect("their window");
        parent.children.push(child);
        crate::win32::thread::end_alone(&mut cpu, 0, 1, 0);
        let state = user(&mut cpu);
        assert!(!state.is_window(theirs));
        assert!(!state.is_window(child));
        assert!(state.is_window(mine));
    }
}
