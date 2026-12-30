//! Windows: making and destroying them, their place in the tree and on
//! the screen, showing and hiding, and what GetWindowLongA reads.
//!
//! A window's rectangles are kept in its parent's client coordinates, as
//! Windows keeps them: `rect` the whole window, `client` its client area.
//! Children are in z-order, the top one first. A new child goes to the
//! bottom of its siblings and a new top-level window to the top, so a
//! dialog's controls are in the order its template has them.
//!
//! CreateWindowExA, DestroyWindow, ShowWindow and SetWindowPos send the
//! window the messages Windows 95 sends, in its order, as tasks.

use super::message::*;
use super::{
    DESKTOP, ERROR_INVALID_INDEX, ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE, FALSE,
    Name, State, TRUE, address_of, current_pid, current_tid, read_words, set_error, string_at,
    user, write_words,
};
use crate::cpu::Cpu;
use crate::win32::gdi32::{Rect, Region};
use crate::win32::loader::BUILTIN;
use crate::win32::shims::Shim;
use crate::win32::task::{self, Next, Task};

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_MINIMIZE: u32 = 0x2000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_DISABLED: u32 = 0x0800_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_MAXIMIZE: u32 = 0x0100_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_DLGFRAME: u32 = 0x0040_0000;
pub const WS_VSCROLL: u32 = 0x0020_0000;
pub const WS_HSCROLL: u32 = 0x0010_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_THICKFRAME: u32 = 0x0004_0000;
pub const WS_GROUP: u32 = 0x0002_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_MAXIMIZEBOX: u32 = 0x0001_0000;

pub const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
pub const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub const WS_EX_MDICHILD: u32 = 0x0000_0040;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
pub const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
pub const WS_EX_STATICEDGE: u32 = 0x0002_0000;
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;

/// Whether a window of `style` is a child window. One with WS_POPUP as
/// well as WS_CHILD is a top-level popup: Windows 98 SE makes it with
/// no owner, or owned by the top-level window of the parent it was
/// given, in the desktop's list of windows, at screen coordinates and
/// with its menu bar (fixtures/probe-child-popup, #3181).
pub fn is_child_style(style: u32) -> bool {
    style & (WS_CHILD | WS_POPUP) == WS_CHILD
}

/// SetWindowPos's flags.
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOREDRAW: u32 = 0x0008;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_HIDEWINDOW: u32 = 0x0080;
pub const SWP_NOCOPYBITS: u32 = 0x0100;
pub const SWP_NOOWNERZORDER: u32 = 0x0200;
pub const SWP_NOSENDCHANGING: u32 = 0x0400;
pub const SWP_DEFERERASE: u32 = 0x2000;
pub const SWP_ASYNCWINDOWPOS: u32 = 0x4000;
/// Windows' own flags in WINDOWPOS: the client area didn't move or
/// change size, and the window's state (minimized, maximized) changed.
pub const SWP_NOCLIENTSIZE: u32 = 0x0800;
pub const SWP_NOCLIENTMOVE: u32 = 0x1000;
pub const SWP_STATECHANGED: u32 = 0x8000;

pub const HWND_TOP: u32 = 0;
pub const HWND_BOTTOM: u32 = 1;
pub const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
pub const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;
pub const HWND_MESSAGE: u32 = 0xFFFF_FFFD;

/// ShowWindow's commands.
pub const SW_HIDE: u32 = 0;
pub const SW_SHOWNORMAL: u32 = 1;
pub const SW_SHOWMINIMIZED: u32 = 2;
pub const SW_SHOWMAXIMIZED: u32 = 3;
pub const SW_MAXIMIZE: u32 = 3;
pub const SW_SHOWNOACTIVATE: u32 = 4;
pub const SW_SHOW: u32 = 5;
pub const SW_MINIMIZE: u32 = 6;
pub const SW_SHOWMINNOACTIVE: u32 = 7;
pub const SW_SHOWNA: u32 = 8;
pub const SW_RESTORE: u32 = 9;
pub const SW_SHOWDEFAULT: u32 = 10;

/// WM_SHOWWINDOW's lParam when ShowOwnedPopups hides or shows the
/// window: its owner is minimized, or restored.
pub const SW_PARENTCLOSING: u32 = 1;
pub const SW_PARENTOPENING: u32 = 3;

pub const CW_USEDEFAULT: u32 = 0x8000_0000;

/// The W32 version whose sections have `State::cascade`.
pub const CASCADE_SAVED: u16 = 101;

/// The area overlapped windows of CW_USEDEFAULT share out, as Windows
/// 98 has it: the work area less a row of minimized windows
/// (SM_CYMINSPACING) at its bottom. On a 640x480 Windows 98 with its
/// taskbar, 640x428: such a window is 480x321, 800x600 gives 600x411.
/// The built-in Windows has no taskbar and its work area is the screen
/// (SPI_GETWORKAREA), so at 640x480 the area here is 640x456 and the
/// window 480x342.
pub fn tiled_area(cpu: &Cpu) -> (i32, i32) {
    let work = super::sysparams::work_area(cpu);
    (work.width(), work.height() - super::sysparams::metric(48))
}

/// The place of the next overlapped window of CW_USEDEFAULT, which
/// Windows 98 cascades for all programs alike: each one a step of
/// SM_CXSIZE + SM_CXFRAME (and SM_CYSIZE + SM_CYFRAME) further right
/// and down, 22 pixels, and back at the top-left corner when the place
/// would be past a quarter of the tiled area's width or height. The
/// first window after startup is one step in. Measured on Windows 98
/// SE at 640x480 and 800x600, with windows of programs and Explorer's
/// folder windows taking turns.
pub fn next_default_place(cpu: &mut Cpu) -> (i32, i32) {
    let (w, h) = tiled_area(cpu);
    let work = super::sysparams::work_area(cpu);
    let step_x = super::sysparams::metric(30) + super::sysparams::metric(32);
    let step_y = super::sysparams::metric(31) + super::sysparams::metric(33);
    let state = user(cpu);
    let mut n = *state.cascade + 1;
    let (mut x, mut y) = (n as i32 * step_x, n as i32 * step_y);
    if x > w / 4 || y > h / 4 {
        (x, y, n) = (0, 0, 0);
    }
    *state.cascade = n;
    (work.left + x, work.top + y)
}

/// GetWindowLongA's indices.
pub const GWL_WNDPROC: i32 = -4;
pub const GWL_HINSTANCE: i32 = -6;
pub const GWL_HWNDPARENT: i32 = -8;
pub const GWL_ID: i32 = -12;
pub const GWL_STYLE: i32 = -16;
pub const GWL_EXSTYLE: i32 = -20;
pub const GWL_USERDATA: i32 = -21;

/// GetWindow's relations.
const GW_HWNDFIRST: u32 = 0;
const GW_HWNDLAST: u32 = 1;
pub(crate) const GW_HWNDNEXT: u32 = 2;
const GW_HWNDPREV: u32 = 3;
const GW_OWNER: u32 = 4;
const GW_CHILD: u32 = 5;
const GW_ENABLEDPOPUP: u32 = 6;

/// The window's own flags.
pub const NEED_SIZE: u32 = 0x01;
pub const DESTROYING: u32 = 0x02;
/// WM_NCCREATE has returned, so the window is in its parent's list.
pub const LINKED: u32 = 0x04;
/// Its DC (CS_OWNDC) belongs to it.
pub const HAS_DC: u32 = 0x08;
pub const IN_DESTROY_MSG: u32 = 0x10;
/// WM_NCDESTROY has been sent to it: what remains is to free it.
pub const NC_DESTROYED: u32 = 0x20;
/// Its last WM_SIZE was sent.
pub const SIZE_SENT: u32 = 0x40;
/// A palette was selected into a DC of it or of a descendant on a
/// palette device (`palette::selected`). 0x80 is defwnd.rs's NC_ACTIVE.
pub const HAS_PALETTE: u32 = 0x100;
/// ShowOwnedPopups hid it as its owner was minimized, so it shows again
/// as the owner is restored.
pub const HIDDEN_BY_OWNER: u32 = 0x200;
/// It is a scroll bar control: the ScrollBar class's procedure made it
/// (WM_NCCREATE or WM_CREATE), also for a class of a program's own that
/// passes its messages on to that procedure, as Delphi's TScrollBar
/// does.
pub const SCROLL_CONTROL: u32 = 0x400;
/// WINDOWPLACEMENT's WPF_RESTORETOMAXIMIZED: it was maximized when it
/// was last minimized, so SW_RESTORE maximizes it again. Windows 98 SE
/// sets it as the window is maximized and keeps it until the window is
/// minimized from its normal size or SetWindowPlacement clears it
/// (fixtures/probe-restore-maximized). SetWindowPlacement clears it in any
/// state, a maximized window's too, for which GetWindowPlacement gives it
/// all the same (fixtures/probe-set-window-placement).
pub const RESTORE_MAX: u32 = 0x800;
/// SetWindowPos gave it the place of a minimized window: it is all
/// caption, until SetWindowPos gives it another.
pub const ALL_CAPTION: u32 = 0x2000;

/// A child window's flag: SetWindowPlacement gave it a ptMinPosition with
/// WPF_SETMINPOSITION, so it is minimized there (`minimize`).
const MIN_PLACED: u32 = 0x1000;

/// Its thread shares the input queue of its owner's or parent's thread on
/// its account (`State::join_owner`).
pub const SHARES_INPUT: u32 = 0x4000;

/// Its WM_NCCREATE hasn't returned, so it isn't in its parent's list yet
/// and nothing of it is drawn (`paint::in_tree`), unless SetWindowPos put
/// it on the screen (`shown_while_created`).
pub const CREATING: u32 = 0x8000;

/// A window.
#[derive(Clone, Debug, Default)]
pub struct Window {
    /// Its class's place in `State::classes`.
    pub class: u32,
    pub style: u32,
    pub ex_style: u32,
    /// Its parent: the desktop for a top-level window.
    pub parent: u32,
    pub owner: u32,
    /// Its children, the top of the z-order first.
    pub children: Vec<u32>,
    /// The window and its client area, in the parent's client
    /// coordinates.
    pub rect: Rect,
    pub client: Rect,
    pub text: Vec<u8>,
    /// A child's id, or a top-level window's menu.
    pub id: u32,
    pub instance: u32,
    pub proc: u32,
    pub user_data: u32,
    /// Its extra bytes (the class's cbWndExtra).
    pub extra: Vec<u8>,
    /// The thread and process it belongs to.
    pub tid: u32,
    pub pid: u32,
    pub props: Vec<(String, u32)>,
    /// What needs painting, relative to the window's top left corner:
    /// the frame and client area, what lay in them before the window
    /// got smaller, and for a CS_PARENTDC child what of its parent's
    /// client area it was given. `paint`'s flags say how.
    pub update: Region,
    pub paint: u32,
    pub flags: u32,
    /// Where it goes when it is restored, in the parent's client
    /// coordinates, and where it goes when minimized.
    pub normal: Rect,
    pub icon_pos: (i32, i32),
    pub menu: u32,
    pub sysmenu: u32,
    /// Its scroll bars' state: horizontal, vertical.
    pub scroll: [super::controls::scrollbar::ScrollInfo; 2],
    /// Its own DC (CS_OWNDC).
    pub dc: u32,
    /// WM_SETICON's icons: big, small.
    pub icons: [u32; 2],
    /// SetWindowRgn's region, in window coordinates.
    pub region: Option<Region>,
    /// What a system class's window procedure keeps.
    pub control: super::controls::Control,
    /// The popup of it that was active last.
    pub last_popup: u32,
    pub help_id: u32,
    pub bar: BarRoom,
}

/// How high the menu bar was when WM_NCCALCSIZE last made room for it, 0
/// before the first time. The menu can have other items since, or be
/// another window's too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarRoom(pub i32);

/// The W32 section version whose states keep `BarRoom`. In an older one
/// every bar has one row.
pub const BAR_ROOM_SAVED: u16 = 255;

impl crate::savestate::State for BarRoom {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.0.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        self.0 = 0;
        if r.version().is_none_or(|v| v >= BAR_ROOM_SAVED) {
            self.0.load(r)?;
        }
        Ok(())
    }
}

/// WM_NCCALCSIZE's and AdjustWindowRectEx's frame: whether the style has
/// a thick, dialog or thin frame.
pub fn has_dlg_frame(style: u32, ex: u32) -> bool {
    ex & WS_EX_DLGMODALFRAME != 0 || (style & WS_DLGFRAME != 0 && style & WS_THICKFRAME == 0)
}

pub fn has_thick_frame(style: u32, _ex: u32) -> bool {
    style & WS_THICKFRAME != 0 && style & (WS_DLGFRAME | WS_BORDER) != WS_DLGFRAME
}

/// The thin frame is WS_BORDER's, which WS_CAPTION includes. A top-level
/// window whose caption and frame were taken away with SetWindowLong has
/// none, as on Windows 95 and later: its client area is the whole window,
/// which full-screen games such as Railroad Tycoon II draw to. Only
/// Windows 3.x gave every overlapped window a thin frame.
pub fn has_thin_frame(style: u32) -> bool {
    style & WS_BORDER != 0
}

/// The outer frame's width and height for the style, as
/// AdjustWindowRectEx counts them: thick, dialog, thin or none.
pub fn frame_size(style: u32, ex: u32) -> (i32, i32) {
    let m = super::sysparams::metric;
    if has_thick_frame(style, ex) {
        (m(32), m(33))
    } else if has_dlg_frame(style, ex) {
        (m(7), m(8))
    } else if has_thin_frame(style) {
        (m(5), m(6))
    } else {
        (0, 0)
    }
}

/// The window rectangle around the client rectangle `r` for the style,
/// as AdjustWindowRectEx makes it.
pub fn adjust(r: Rect, style: u32, ex: u32, menu: bool) -> Rect {
    let m = super::sysparams::metric;
    // The outer frame and caption.
    let (dx, dy) = frame_size(style, ex);
    let mut r = r.inflate(dx, dy);
    if style & WS_CAPTION == WS_CAPTION {
        r.top -= if ex & WS_EX_TOOLWINDOW != 0 {
            m(51)
        } else {
            m(4)
        };
    }
    if menu {
        r.top -= m(15);
    }
    // The inner edges.
    if ex & WS_EX_CLIENTEDGE != 0 {
        r = r.inflate(m(45), m(46));
    }
    if ex & WS_EX_STATICEDGE != 0 {
        r = r.inflate(m(5), m(6));
    }
    r
}

/// The frame a maximized window puts off the screen: what
/// AdjustWindowRectEx puts around an empty rectangle, without the
/// caption. A WS_OVERLAPPEDWINDOW keeps its 4-pixel thick frame, so it
/// is maximized at (-4, -4), as on Windows 98.
///
/// A child window (an MDI child, say) takes WS_BORDER out of a
/// WS_CAPTION style first, leaving WS_DLGFRAME | WS_THICKFRAME, which
/// AdjustWindowRectEx gives no thick frame. Wine's user32 win.c tests
/// check that on Windows a maximized child with WS_CAPTION |
/// WS_THICKFRAME fills its parent's client area exactly.
fn max_frame(style: u32, ex: u32) -> Rect {
    if is_child_style(style) {
        let framed = if style & WS_CAPTION == WS_CAPTION {
            style & !WS_BORDER
        } else {
            style
        };
        return adjust(Rect::default(), framed, ex, false);
    }
    let mut frame = adjust(Rect::default(), style, ex, false);
    if style & WS_CAPTION == WS_CAPTION {
        frame.top += if ex & WS_EX_TOOLWINDOW != 0 {
            super::sysparams::metric(51)
        } else {
            super::sysparams::metric(4)
        };
    }
    frame
}

/// Whether the client area of `hwnd` starts a menu bar's height or more
/// below the top of its frame and caption: the room WM_NCCALCSIZE gave a
/// menu bar when it last computed the frame (`menu::has_bar`).
pub fn has_bar_room(state: &State, hwnd: u32) -> bool {
    let Some(w) = state.window(hwnd) else {
        return false;
    };
    let outer = adjust(Rect::default(), w.style, w.ex_style, false);
    w.client.top >= w.rect.top - outer.top + super::sysparams::metric(15)
}

/// The client area for the window rectangle `r`: what DefWindowProcA's
/// WM_NCCALCSIZE makes. It lays the menu bar out for the width of `r`.
pub fn client_for(cpu: &mut Cpu, hwnd: u32, r: Rect) -> Rect {
    let menu = super::menu::fit_bar(cpu, hwnd, r.width());
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return r;
    };
    let m = super::sysparams::metric;
    let (style, ex) = (w.style, w.ex_style);
    if super::class::is_class(state, hwnd, "#32768") {
        return r;
    }
    let outer = adjust(Rect::default(), style, ex, false);
    let mut c = Rect::new(
        r.left - outer.left,
        r.top - outer.top,
        r.right - outer.right,
        r.bottom - outer.bottom,
    );
    c.top += menu;
    if style & WS_VSCROLL != 0 {
        c.right -= m(2);
    }
    if style & WS_HSCROLL != 0 {
        c.bottom -= m(3);
    }
    // A minimized window has no client area.
    if style & WS_MINIMIZE != 0 {
        c = Rect::new(r.left, r.top, r.left, r.top);
    }
    if c.right < c.left {
        c.right = c.left;
    }
    if c.bottom < c.top {
        c.bottom = c.top;
    }
    c
}

/// The styles CreateWindowExA gives a window whatever was asked: a
/// top-level window clips its siblings, an overlapped one has a caption,
/// and WS_EX_WINDOWEDGE follows the frame.
fn fix_styles(style: u32, ex: u32) -> (u32, u32) {
    let mut style = style;
    if !is_child_style(style) {
        style |= WS_CLIPSIBLINGS;
        if style & WS_POPUP == 0 {
            style |= WS_CAPTION;
        }
    }
    (style, fix_ex_style(style, ex))
}

/// The extended style for `style`: WS_EX_WINDOWEDGE goes with the
/// thicker frames.
fn fix_ex_style(style: u32, ex: u32) -> u32 {
    let mut ex = ex;
    if ex & WS_EX_DLGMODALFRAME != 0 {
        ex |= WS_EX_WINDOWEDGE;
    } else if style & (WS_DLGFRAME | WS_THICKFRAME) != 0 {
        if !(ex & WS_EX_STATICEDGE != 0 && style & (WS_CHILD | WS_POPUP) != 0) {
            ex |= WS_EX_WINDOWEDGE;
        }
    } else {
        ex &= !WS_EX_WINDOWEDGE;
    }
    ex
}

fn is_topmost(state: &State, hwnd: u32) -> bool {
    state
        .window(hwnd)
        .is_some_and(|w| w.ex_style & WS_EX_TOPMOST != 0)
}

/// The owners of `hwnd`, its own owner first.
fn owners(state: &State, hwnd: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut o = state.window(hwnd).map_or(0, |w| w.owner);
    // An owner chain that loops is cut short.
    while o != 0 && o != hwnd && out.len() < 64 && !out.contains(&o) {
        out.push(o);
        o = state.window(o).map_or(0, |w| w.owner);
    }
    out
}

/// `hwnd` and the top-level windows it owns, directly or through other
/// owned windows, hidden ones too, top of the z-order first.
fn owned_tree(state: &State, hwnd: u32) -> Vec<u32> {
    state
        .top_levels()
        .into_iter()
        .filter(|&h| h == hwnd || owners(state, h).contains(&hwnd))
        .collect()
}

/// The top-level windows that can move with `hwnd` in the z-order: the
/// owner at the top of its chain, or itself, and the windows that one
/// owns.
fn owner_group(state: &State, hwnd: u32) -> Vec<u32> {
    let root = owners(state, hwnd).last().copied().unwrap_or(hwnd);
    owned_tree(state, root)
}

/// Change WS_EX_TOPMOST as SetWindowPos's `after` asks, on `hwnd` and the
/// windows that go with it, as Windows 98 SE does. HWND_TOPMOST, or a
/// place after a topmost window, makes the windows `hwnd` owns topmost
/// too, and leaves its owners as they are. HWND_NOTOPMOST, and for a
/// topmost window HWND_BOTTOM or a place after a window that isn't
/// topmost, take the flag from the windows `hwnd` owns as well, and,
/// when the owner at the top of its chain is topmost, from that owner
/// and every window it owns. Returns whether the owners of `hwnd` lost
/// it.
fn set_topmost(state: &mut State, hwnd: u32, after: u32) -> bool {
    if state.parent(hwnd) != DESKTOP {
        // A child window's flag changes alone.
        if let Some(w) = state.window_mut(hwnd) {
            match after {
                HWND_TOPMOST => w.ex_style |= WS_EX_TOPMOST,
                HWND_NOTOPMOST => w.ex_style &= !WS_EX_TOPMOST,
                _ => {}
            }
        }
        return false;
    }
    let topmost = is_topmost(state, hwnd);
    let make = match after {
        HWND_TOPMOST => Some(true),
        HWND_NOTOPMOST => Some(false),
        HWND_TOP => None,
        HWND_BOTTOM => topmost.then_some(false),
        h => Some(is_topmost(state, h)).filter(|&t| t != topmost),
    };
    match make {
        None => return false,
        Some(true) => {
            for h in owned_tree(state, hwnd) {
                if let Some(w) = state.window_mut(h) {
                    w.ex_style |= WS_EX_TOPMOST;
                }
            }
            return false;
        }
        Some(false) => {}
    }
    let root = owners(state, hwnd).last().copied().unwrap_or(hwnd);
    let with_owners = root != hwnd && is_topmost(state, root);
    let windows = owned_tree(state, if with_owners { root } else { hwnd });
    for h in windows {
        if let Some(w) = state.window_mut(h) {
            w.ex_style &= !WS_EX_TOPMOST;
        }
    }
    with_owners
}

/// The top-level windows `hwnd` owns that are in `moving`, those they
/// own above each, in the order they have in `list`. `root` is where
/// the walk started: SetWindowLong(GWL_HWNDPARENT) lets a program make
/// owners that loop, and a loop leads back to it.
fn stack_owned(
    list: &[u32],
    state: &State,
    root: u32,
    hwnd: u32,
    moving: &[u32],
    out: &mut Vec<u32>,
) {
    for &h in list {
        if h != hwnd && h != root && state.window(h).is_some_and(|w| w.owner == hwnd) {
            stack_owned(list, state, root, h, moving, out);
            if moving.contains(&h) {
                out.push(h);
            }
        }
    }
}

/// Bring the top-level windows `hwnd` owns, and those they own, to just
/// above it: the windows of each owner in the order they had, with the
/// windows each owns above it. Topmost ones stay where they are when
/// `hwnd` isn't topmost.
fn raise_owned(state: &mut State, hwnd: u32) {
    if state.parent(hwnd) != DESKTOP {
        return;
    }
    let topmost = is_topmost(state, hwnd);
    let list = state.top_levels();
    let moving: Vec<u32> = owned_tree(state, hwnd)
        .into_iter()
        .filter(|&h| h != hwnd && (topmost || !is_topmost(state, h)))
        .collect();
    if moving.is_empty() {
        return;
    }
    let mut stacked = Vec::new();
    stack_owned(&list, state, hwnd, hwnd, &moving, &mut stacked);
    let mut rest: Vec<u32> = list.into_iter().filter(|h| !moving.contains(h)).collect();
    let at = rest.iter().position(|&h| h == hwnd).unwrap_or(0);
    rest.splice(at..at, stacked);
    if let Some(d) = state.window_mut(DESKTOP) {
        d.children = rest;
    }
}

/// The owners of `hwnd` that are topmost if it is, or not if it isn't,
/// up to the first that is in the other band, its own owner first.
fn owners_in_band(state: &State, hwnd: u32) -> Vec<u32> {
    let topmost = is_topmost(state, hwnd);
    owners(state, hwnd)
        .into_iter()
        .take_while(|&o| is_topmost(state, o) == topmost)
        .collect()
}

/// Bring the owners of `hwnd` to the top of their band, the one at the
/// top of the chain first, each with the windows it owns above it, as
/// Windows 98 SE does before it brings an owned window to the top: the
/// window then lands above its owners, and each owner's branch that
/// leads to it above that owner's other windows.
fn raise_owners(state: &mut State, hwnd: u32) {
    if state.parent(hwnd) != DESKTOP {
        return;
    }
    for o in owners_in_band(state, hwnd).into_iter().rev() {
        link(state, o, HWND_TOP);
        raise_owned(state, o);
    }
}

/// Keep `hwnd` above its owners once it has moved below one of them, or
/// once it and its owners have left the topmost windows together
/// (`left_topmost`), as Windows 98 SE does: the owner at the top of the
/// chain and the windows it owns move to where `hwnd` is, with `hwnd`
/// and the windows it owns just above its owners and the others it owns
/// above those. Owners in the other band, topmost or not, stay.
fn keep_above_owners(state: &mut State, hwnd: u32, left_topmost: bool) {
    if state.parent(hwnd) != DESKTOP {
        return;
    }
    let topmost = is_topmost(state, hwnd);
    let chain = owners_in_band(state, hwnd);
    let Some(&root) = chain.last() else {
        return;
    };
    let list = state.top_levels();
    let Some(at) = list.iter().position(|&h| h == hwnd) else {
        return;
    };
    if !left_topmost && !chain.iter().any(|o| list[..at].contains(o)) {
        return;
    }
    let group: Vec<u32> = owned_tree(state, root)
        .into_iter()
        .filter(|&h| is_topmost(state, h) == topmost)
        .collect();
    let own = owned_tree(state, hwnd);
    let mut block: Vec<u32> = group
        .iter()
        .copied()
        .filter(|h| !own.contains(h) && !chain.contains(h))
        .collect();
    // An owner of `hwnd` is among the windows it owns only when the
    // owners loop; it goes with the owners then, once.
    block.extend(
        own.iter()
            .copied()
            .filter(|h| group.contains(h) && !chain.contains(h)),
    );
    block.extend(&chain);
    let at = list[..at].iter().filter(|h| !block.contains(h)).count();
    let mut rest: Vec<u32> = list.into_iter().filter(|h| !block.contains(h)).collect();
    rest.splice(at..at, block);
    if let Some(d) = state.window_mut(DESKTOP) {
        d.children = rest;
    }
}

/// Whether the window `hwnd` belongs to a thread of a program made for
/// a version of Windows before 4.0: a Windows 3.x program's task
/// (`win16::task_expects_win3`), or a Win32 program whose header gives a
/// subsystem version below 4.0. Windows 98's USER keeps this version in
/// each thread's message queue, from KERNEL's GetExeVersion (the task's
/// expected version) when it makes the queue, and the controls check it
/// as the window's thread runs their procedure, whatever instance the
/// window was made with. Buttons alone go by the instance
/// (`instance_version`). A process loaded from a save state made before
/// the version was kept has 0, and counts as a 4.0 program.
pub(crate) fn thread_expects_win3(cpu: &mut Cpu, hwnd: u32) -> bool {
    let Some((pid, tid, instance)) = user(cpu).window(hwnd).map(|w| (w.pid, w.tid, w.instance))
    else {
        return false;
    };
    expects_win3(cpu, pid, tid, instance)
}

/// The same version check before a dialog has a window of its own.
pub(super) fn expects_win3(cpu: &Cpu, pid: u32, tid: u32, instance: u32) -> bool {
    if pid == cpu.bus.win32.win16.pid {
        return crate::win16::task_expects_win3(cpu, tid)
            .unwrap_or_else(|| crate::win16::expects_win3(cpu, pid, instance));
    }
    let processes = &cpu.bus.win32.processes;
    processes
        .iter()
        .find(|p| p.id == pid)
        .is_some_and(|p| p.subsystem_version != 0 && p.subsystem_version < 0x4_0000)
}

/// The version of Windows that the module whose instance the window `hwnd`
/// was made with is for, by its header, as major << 16 | minor: a button
/// goes by it, whatever program made it (fixtures/probe-button-settext).
/// The program's for a window made with no instance, and 4.0 for the
/// system's modules.
pub(super) fn instance_version(cpu: &mut Cpu, hwnd: u32) -> u32 {
    const WIN4: u32 = 0x4_0000;
    let Some((pid, tid, instance)) = user(cpu).window(hwnd).map(|w| (w.pid, w.tid, w.instance))
    else {
        return WIN4;
    };
    if pid == cpu.bus.win32.win16.pid {
        let version = match instance {
            0 => crate::win16::task_version(cpu, tid),
            _ => crate::win16::expected_version(cpu, instance),
        };
        return version.map_or(WIN4, |version| {
            u32::from(version >> 8) << 16 | u32::from(version & 0xFF)
        });
    }
    let Some(p) = cpu.bus.win32.processes.iter().find(|p| p.id == pid) else {
        return WIN4;
    };
    let version = match p.modules.iter().position(|m| m.base == instance) {
        // The program itself, or no instance.
        Some(0) | None => p.subsystem_version,
        Some(i) if p.modules[i].flags & BUILTIN != 0 => WIN4,
        Some(_) => {
            let pe = instance.wrapping_add(cpu.bus.guest_read_32(instance + 0x3C));
            // MajorSubsystemVersion and MinorSubsystemVersion.
            cpu.bus.guest_read_32(pe.wrapping_add(0x48)).rotate_left(16)
        }
    };
    if version == 0 { WIN4 } else { version }
}

/// Put `hwnd` in its parent's list of children, after `after` (HWND_TOP,
/// HWND_BOTTOM or a sibling). Topmost windows stay above the others.
pub fn link(state: &mut State, hwnd: u32, after: u32) {
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let (parent, topmost) = (w.parent, w.ex_style & WS_EX_TOPMOST != 0);
    let is_topmost = |state: &State, h: u32| {
        state
            .window(h)
            .is_some_and(|w| w.ex_style & WS_EX_TOPMOST != 0)
    };
    let siblings: Vec<u32> = state
        .window(parent)
        .map(|p| p.children.clone())
        .unwrap_or_default();
    let mut list: Vec<u32> = siblings.into_iter().filter(|&h| h != hwnd).collect();
    let first_plain = list
        .iter()
        .position(|&h| !is_topmost(state, h))
        .unwrap_or(list.len());
    let at = match after {
        HWND_TOP | HWND_TOPMOST | HWND_NOTOPMOST => {
            if topmost || parent != DESKTOP {
                0
            } else {
                first_plain
            }
        }
        HWND_BOTTOM => {
            if topmost && parent == DESKTOP {
                first_plain
            } else {
                list.len()
            }
        }
        h => match list.iter().position(|&x| x == h) {
            Some(i) => i + 1,
            None => 0,
        },
    };
    let at = if parent == DESKTOP && !topmost {
        at.max(first_plain)
    } else if parent == DESKTOP && topmost {
        at.min(first_plain)
    } else {
        at
    };
    list.insert(at.min(list.len()), hwnd);
    if let Some(p) = state.window_mut(parent) {
        p.children = list;
    }
}

/// A hidden top-level window of the system's own, of the class
/// `class_name` whose procedure is `proc` (registered the first time):
/// `w` with its class, style, parent, instance, procedure and flags set
/// here, put at the bottom. Its handle, or 0 when there is no room.
pub fn new_hidden(state: &mut State, class_name: &str, proc: u32, w: Window) -> u32 {
    new_system(
        state,
        class_name,
        proc,
        Window {
            style: WS_POPUP,
            parent: DESKTOP,
            ..w
        },
    )
}

/// A window owned by the system, with no guest thread. Its class,
/// instance and procedure are set here, and it goes at the bottom of
/// its parent's children.
pub(super) fn new_system(state: &mut State, class_name: &str, proc: u32, w: Window) -> u32 {
    if !state.is_window(w.parent) {
        return 0;
    }
    make_system(state, class_name, proc, w)
}

/// Windows 98 SE links windows made with HWND_MESSAGE under a
/// persistent hidden Message window outside the desktop's list
/// (fixtures/probe-window-instance).
fn message_parent(cpu: &mut Cpu) -> u32 {
    let state = user(cpu);
    if let Some(class) = super::class::find_system(state, "Message")
        && let Some(i) = state.windows.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|w| w.class == class && w.pid == 0 && w.parent == 0)
        })
    {
        return super::handle(i);
    }
    let proc = address_of(cpu, "DefWindowProcA");
    make_system(
        user(cpu),
        "Message",
        proc,
        Window {
            style: WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            ..Window::default()
        },
    )
}

fn make_system(state: &mut State, class_name: &str, proc: u32, w: Window) -> u32 {
    use super::class::{self, CS_GLOBALCLASS, Class};
    let class = match class::find_system(state, class_name) {
        Some(c) => c,
        None => {
            let atom = class::atom(state, class_name);
            state.classes.push(Some(Class {
                atom,
                name: class_name.to_string(),
                style: CS_GLOBALCLASS,
                proc,
                instance: super::DLL.base,
                global: true,
                system: true,
                ..Class::default()
            }));
            state.classes.len() as u32 - 1
        }
    };
    let c = state.classes[class as usize].as_ref().unwrap();
    let window = Window {
        class,
        instance: c.instance,
        proc,
        extra: vec![0; c.wnd_extra as usize],
        flags: LINKED,
        icon_pos: (-1, -1),
        ..w
    };
    let Some(hwnd) = state.new_window(window) else {
        return 0;
    };
    if let Some(c) = state.classes[class as usize].as_mut() {
        c.windows += 1;
    }
    link(state, hwnd, HWND_BOTTOM);
    hwnd
}

/// Take `hwnd` out of its parent's list.
pub fn unlink(state: &mut State, hwnd: u32) {
    let parent = state.parent(hwnd);
    if let Some(p) = state.window_mut(parent) {
        p.children.retain(|&h| h != hwnd);
    }
}

/// The desktop window, which every top-level window is a child of.
pub fn create_desktop(cpu: &mut Cpu) {
    let (w, h) = super::sysparams::screen_size(cpu);
    let class = super::class::find_system(user(cpu), "#32769").unwrap_or(0);
    let proc = user(cpu)
        .classes
        .get(class as usize)
        .and_then(|c| c.as_ref())
        .map_or(0, |c| c.proc);
    let desktop = Window {
        class,
        style: WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        rect: Rect::new(0, 0, w, h),
        client: Rect::new(0, 0, w, h),
        proc,
        flags: LINKED,
        ..Window::default()
    };
    let state = user(cpu);
    state.windows.clear();
    state.windows.push(Some(desktop));
    state.next_window = 1;
}

/// The places of the size in a CREATESTRUCT.
const CS_CY: u32 = 16;
const CS_CX: u32 = 20;

/// The scratch space of CreateWindowExA: the CREATESTRUCT, the hook's
/// CBT_CREATEWND, a MINMAXINFO and the rectangle of WM_NCCALCSIZE.
const CREATE_CS: u32 = 0;
const CREATE_CBT: u32 = 48;
const CREATE_MINMAX: u32 = 56;
const CREATE_RECT: u32 = 96;
/// An MDI child's MDICREATESTRUCT, which lpCreateParams points at.
const CREATE_MDI: u32 = 112;
const CREATE_SCRATCH: u32 = 148;

/// The variables of CreateWindowExA's task.
const C_HWND: usize = 0;
const C_STYLE: usize = 1;
const C_PARENT: usize = 2;
// Steps 0..2 keep the signed-coordinate decision from the original
// call, before a CBT hook can change the CREATESTRUCT. Step 9 reuses
// the slot for the parent to notify.
const C_POSITION: usize = 3;
const SIGNED_POS: u32 = 1;
const CASCADED: u32 = 2;
const C_NOTIFY: usize = 3;
// Step 0 discards the original arguments from slot 4 onwards.
const C_CALC_DX: usize = 4;
const C_CALC_DY: usize = 5;

/// The parent or owner that a program names for a new window, dialog or
/// message box. Windows 98 SE takes the handle's low word, so a handle
/// with nothing there is no owner (fixtures/probe-owner-handle): Ancient
/// Evil's setup gives MessageBoxA its instance.
pub(super) fn owner_of(cpu: &Cpu, hwnd: u32) -> u32 {
    if crate::win32::version::is_98(cpu) {
        hwnd & 0xFFFF
    } else {
        hwnd
    }
}

/// CreateWindowExA(ex_style, class, name, style, x, y, width, height,
/// parent, menu, instance, param).
pub fn create_window_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_window_with_class_name(cpu, args, false)
}

pub(super) fn create_window_ex16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_window_with_class_name(cpu, args, true)
}

fn create_window_with_class_name(cpu: &mut Cpu, args: &[u32], win16_name: bool) -> Option<u32> {
    let &[
        ex,
        class,
        name,
        style,
        x,
        y,
        cx,
        cy,
        parent,
        menu,
        instance,
        param,
    ] = args
    else {
        unreachable!()
    };
    super::init(cpu);
    let parent = owner_of(cpu, parent);
    let class_name = super::class::read_name(cpu, class, win16_name)?;
    let pid = current_pid(cpu);
    // Windows 98 SE puts the EXE in both GWL_HINSTANCE and CREATESTRUCT
    // for a null instance (fixtures/probe-window-instance). F1 World
    // Grand Prix's launcher loads its static bitmap through the latter.
    let win16 = pid == cpu.bus.win32.win16.pid;
    let instance = if instance == 0 && !win16 {
        crate::win32::running(cpu).map_or(0, |p| p.image_base)
    } else {
        instance
    };
    // The same probe shows that Windows 98 SE refuses a local class
    // of another module and leaves the last error alone on a miss.
    let legacy = win16 || !crate::win32::version::is_98(cpu);
    // A numeric local class belongs to the module that registered it.
    let numeric_class16 = win16_name && matches!(class_name, Name::Id(1..=0xBFFF));
    let other_local = legacy && !numeric_class16;
    let Some(class_index) =
        super::class::find(user(cpu), &class_name, instance, pid, other_local)
    else {
        if legacy {
            set_error(cpu, super::ERROR_CLASS_DOES_NOT_EXIST);
        }
        return Some(0);
    };
    if name != 0 && string_at(cpu, name).is_none() {
        return None;
    }
    // An MDI child gets its style, place and id from its MDI client; its
    // MDICREATESTRUCT keeps what the program asked for.
    let asked = [style, x, y, cx, cy];
    let (style, x, y, cx, cy, menu) = if ex & WS_EX_MDICHILD != 0 {
        let place = (x as i32, y as i32, cx as i32, cy as i32);
        let Some((style, (x, y, cx, cy), id)) =
            super::controls::mdi::child_create(cpu, parent, style, place)
        else {
            return Some(0);
        };
        (style, x as u32, y as u32, cx as u32, cy as u32, id)
    } else {
        (style, x, y, cx, cy, menu)
    };
    let state = user(cpu);
    // Windows 98 SE refuses a bad menu before HCBT_CREATEWND and
    // preserves the last error. WS_CHILD exempts even a window that
    // also has WS_POPUP (fixtures/probe-window-instance).
    if !legacy && style & WS_CHILD == 0 && menu != 0 && !super::menu::exists(state, menu) {
        return Some(0);
    }
    // The creation messages get the parent argument, even when the
    // window ends up owned by that parent's top-level window. On
    // Windows 98 SE either spelling of HWND_MESSAGE arrives as FFFD
    // (fixtures/probe-window-instance and fixtures/probe-child-popup).
    let message = !legacy && matches!(parent, HWND_MESSAGE | 0xfffd);
    let given_parent = if message { 0xfffd } else { parent };
    let mut parent = parent;
    let mut owner = 0;
    if message {
        parent = message_parent(cpu);
        if parent == 0 {
            set_error(cpu, super::ERROR_NOT_ENOUGH_MEMORY);
            return Some(0);
        }
    } else {
        if parent != 0 && !state.is_window(parent) {
            if legacy {
                set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            }
            return Some(0);
        }
        if is_child_style(style) {
            if parent == 0 {
                // Windows 9x leaves the last error as it was
                // (fixtures/probe-child-popup and Wine's win.c
                // test_parent_owner); NT sets ERROR_TLW_WITH_WSCHILD.
                return Some(0);
            }
        } else {
            if parent != 0 && parent != DESKTOP {
                owner = state.top_level(parent);
            }
            parent = DESKTOP;
        }
    }
    let state = user(cpu);
    // The CREATESTRUCT has the style as it was given, and the extended
    // style for that.
    let given = (style, fix_ex_style(style, ex));
    let (style, mut ex) = fix_styles(style, ex);
    // A window owned by a topmost one is topmost too.
    if state
        .window(owner)
        .is_some_and(|o| o.ex_style & WS_EX_TOPMOST != 0)
    {
        ex |= WS_EX_TOPMOST;
    }
    let class_info = state.classes[class_index as usize].clone().unwrap();
    // The window's procedure may be in COMCTL32's image.
    if !super::class::map_dll(cpu, class_index) {
        set_error(cpu, super::ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    }
    // CW_USEDEFAULT: an overlapped window gets the next place of the
    // cascade and three quarters of the tiled area, or with a place of
    // its own, three quarters of the screen less that place; a popup or
    // child window none.
    let (sw, sh) = super::sysparams::screen_size(cpu);
    let (mut x, mut y, mut cx, mut cy) = (x as i32, y as i32, cx as i32, cy as i32);
    let default = CW_USEDEFAULT as i32;
    // Windows 98 takes signed words here. Silent Thunder centers
    // its window at 65531 (-5) on a 640-pixel desktop. At creation
    // the low word 8000 denotes the default too. Keep the sentinel
    // in the CREATESTRUCT for a default y with an explicit x.
    // See fixtures/probe-window-position.
    let signed = !legacy && ex & WS_EX_MDICHILD == 0;
    if signed {
        x = if x == default || x as i16 == i16::MIN {
            default
        } else {
            x as i16 as i32
        };
        y = if y == default {
            i16::MIN as i32
        } else {
            y as i16 as i32
        };
    }
    // HCBT_CREATEWND sees the arguments before resolving defaults.
    let requested = [cy, cx, if y == i16::MIN as i32 { default } else { y }, x];
    if style & (WS_CHILD | WS_POPUP) == 0 {
        if x == default {
            // Only a default position *after* HCBT_CREATEWND takes
            // a cascade slot on the signed Win32 path.
            (x, y) = if signed {
                (0, 0)
            } else {
                next_default_place(cpu)
            };
            if cx == default {
                let (area_w, area_h) = tiled_area(cpu);
                cx = area_w * 3 / 4;
                cy = area_h * 3 / 4;
            }
        } else if cx == default {
            cx = sw * 3 / 4 - x;
            cy = sh * 3 / 4 - y;
        }
    } else {
        if x == default {
            x = 0;
            y = 0;
        }
        if cx == default {
            cx = 0;
            cy = 0;
        }
    }
    let menu_handle = if !is_child_style(style) && menu == 0 && class_info.menu_name != 0 {
        // A top-level window without a menu of its own gets its class's.
        let args = [class_info.instance, class_info.menu_name];
        super::menu::load_menu(cpu, &args).unwrap_or(0)
    } else {
        menu
    };
    let window = Window {
        class: class_index,
        // What the window gets besides is added after the CBT hook.
        style: given.0 & !WS_VISIBLE,
        ex_style: ex,
        parent,
        owner,
        // Its rectangles are empty until the CBT hook has seen the
        // CREATESTRUCT, which may change the place and size. Wine's
        // NtUserCreateWindowEx does the same; win.c's check of both
        // rectangles at HCBT_CREATEWND is there but turned off. A hook
        // that changes the frame then finds a client area of 0 by 0, so
        // the window gets no WM_SIZE before WM_CREATE (Encarta 97's
        // timeline, #2006). Its normal place is the one asked for, as
        // Wine sets it before the hook: GetWindowPlacement returns it for
        // a window made minimized or maximized.
        normal: Rect::sized(x, y, cx, cy),
        id: menu_handle,
        instance,
        proc: class_info.proc,
        extra: vec![0; class_info.wnd_extra as usize],
        tid: current_tid(cpu),
        pid,
        icon_pos: (-1, -1),
        flags: CREATING,
        ..Window::default()
    };
    let state = user(cpu);
    let Some(hwnd) = state.new_window(window) else {
        set_error(cpu, super::ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    };
    if let Some(c) = state.classes[class_index as usize].as_mut() {
        c.windows += 1;
    }
    super::input::join_owner(cpu, hwnd);
    super::controls::init(cpu, hwnd);
    super::paint::tree_changed(cpu);
    let vars = vec![hwnd, style, parent, if signed { SIGNED_POS } else { 0 }];
    // The CREATESTRUCT the messages point at, in the scratch space.
    let mut words = [
        param,
        instance,
        menu,
        if legacy && parent == DESKTOP && owner == 0 {
            0
        } else {
            given_parent
        },
        cy as u32,
        cx as u32,
        y as u32,
        x as u32,
        given.0,
        name,
        class,
        given.1,
    ];
    if signed {
        words[4..8].copy_from_slice(&requested.map(|v| v as u32));
    }
    let vars = [vars, words.to_vec(), asked.to_vec()].concat();
    task::start(cpu, TASK_CREATE, vars, CREATE_SCRATCH)
}

/// The tasks of this module, by their places in `task::TASKS`.
const TASK_CREATE: u16 = 3;
const TASK_DESTROY: u16 = 4;
const TASK_SHOW: u16 = 5;
const TASK_SET_POS: u16 = 6;
const TASK_ENUM: u16 = 9;
const TASK_MISC: u16 = 15;

/// HCBT_ hook codes.
pub const HCBT_MOVESIZE: u32 = 0;
pub const HCBT_MINMAX: u32 = 1;
pub const HCBT_CREATEWND: u32 = 3;
pub const HCBT_DESTROYWND: u32 = 4;
pub const HCBT_ACTIVATE: u32 = 5;
pub const HCBT_SETFOCUS: u32 = 9;
pub const WH_CBT: u32 = 5;

/// Resolve default positions after HCBT_CREATEWND. The creation
/// messages retain the sentinel for a child or popup, or for an
/// overlapped window that also requested its default width.
fn resolve_create_position(cpu: &mut Cpu, t: &mut Task, cs: u32) {
    if t.var(C_POSITION) & SIGNED_POS == 0 {
        return;
    }
    let overlapped = t.var(C_STYLE) & (WS_CHILD | WS_POPUP) == 0;
    let width_default = cpu.bus.guest_read_32(cs + CS_CX) == CW_USEDEFAULT;
    // The hook can supply a default, cancel it or write unsigned
    // low words. Resolve the edited coordinates before WM_NCCREATE.
    let x = cpu.bus.guest_read_32(cs + 28);
    let y = cpu.bus.guest_read_32(cs + 24);
    if x == CW_USEDEFAULT || x as i16 == i16::MIN {
        let (left, top) = if overlapped {
            t.set(C_POSITION, SIGNED_POS | CASCADED);
            next_default_place(cpu)
        } else {
            (0, 0)
        };
        let message_x = if overlapped && !width_default {
            left as u32
        } else {
            let win = user(cpu).window_mut(t.var(C_HWND)).unwrap();
            let normal = win.normal;
            win.normal = Rect::sized(left, top, normal.width(), normal.height());
            CW_USEDEFAULT
        };
        cpu.bus.guest_write_32(cs + 28, message_x);
        cpu.bus.guest_write_32(cs + 24, top as u32);
    } else {
        cpu.bus.guest_write_32(cs + 28, x as i16 as u32);
        if y != CW_USEDEFAULT {
            cpu.bus.guest_write_32(cs + 24, y as i16 as u32);
        }
    }
    if !overlapped && width_default {
        cpu.bus.guest_write_32(cs + CS_CY, 0);
    }
}

/// Read the CREATESTRUCT back into the window. A CBT hook may
/// change it. The live rectangle uses the defaults saved in normal
/// where the creation messages still carry CW_USEDEFAULT.
fn read_create_struct(cpu: &mut Cpu, hwnd: u32, cs: u32, signed: bool) {
    let w = read_words(cpu, cs, 12);
    if let Some(win) = user(cpu).window_mut(hwnd) {
        let x = if signed && w[7] == CW_USEDEFAULT {
            win.normal.left
        } else {
            w[7] as i32
        };
        let y = if signed && w[6] == CW_USEDEFAULT {
            i16::MIN as i32
        } else {
            w[6] as i32
        };
        let (cx, cy) = if signed && w[5] == CW_USEDEFAULT {
            (win.normal.width(), win.normal.height())
        } else {
            (w[5] as i32, w[4] as i32)
        };
        let rect = Rect::sized(x, y, cx, cy);
        win.rect = rect;
        win.client = rect;
        win.normal = rect;
    }
}

/// CreateWindowExA's steps.
pub fn create_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(C_HWND);
    let cs = t.scratch + CREATE_CS;
    loop {
        match t.step {
            0 => {
                let mut words: Vec<u32> = t.vars[4..16].to_vec();
                if words[11] & WS_EX_MDICHILD != 0 {
                    // The MDICREATESTRUCT: class, title, instance, x,
                    // y, width, height, style and the parameter.
                    let mdi = t.scratch + CREATE_MDI;
                    let w = &words;
                    let a: Vec<u32> = (16..21).map(|i| t.var(i)).collect();
                    let mcs = [w[10], w[9], w[1], a[1], a[2], a[3], a[4], a[0], w[0]];
                    write_words(cpu, mdi, &mcs);
                    words[0] = mdi;
                }
                write_words(cpu, cs, &words);
                t.vars.truncate(4);
                if super::hook::has(cpu, WH_CBT) {
                    let cbt = t.scratch + CREATE_CBT;
                    write_words(cpu, cbt, &[cs, HWND_TOP]);
                    return super::hook::call(cpu, WH_CBT, HCBT_CREATEWND, hwnd, cbt, 1);
                }
                t.step = 1;
            }
            1 => {
                if value != 0 && t.step == 1 && super::hook::has(cpu, WH_CBT) {
                    free_window(cpu, hwnd);
                    return Next::Done(0);
                }
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(0);
                }
                resolve_create_position(cpu, t, cs);
                read_create_struct(cpu, hwnd, cs, t.var(C_POSITION) & SIGNED_POS != 0);
                let style = t.var(C_STYLE);
                // HCBT_CREATEWND can clear control styles and an
                // EDIT's horizontal scroll bar with SetWindowLong
                // (fixtures/probe-edit-create-style).
                let mut add = style & 0xFFFF_0000 & !WS_VISIBLE;
                if add & WS_HSCROLL != 0 && super::class::is_class(user(cpu), hwnd, "Edit") {
                    add &= !WS_HSCROLL;
                }
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    w.style |= add;
                }
                if style & WS_THICKFRAME != 0 || style & (WS_POPUP | WS_CHILD) == 0 {
                    let mm = t.scratch + CREATE_MINMAX;
                    write_min_max(cpu, hwnd, mm);
                    return send(cpu, hwnd, WM_GETMINMAXINFO, 0, mm, 2);
                }
                t.step = 3;
            }
            2 => {
                // The window's size is kept within what WM_GETMINMAXINFO
                // says; the CREATESTRUCT keeps the size asked for.
                let mm = read_words(cpu, t.scratch + CREATE_MINMAX, 10);
                read_create_struct(cpu, hwnd, cs, t.var(C_POSITION) & SIGNED_POS != 0);
                let Some(rect) = user(cpu).window(hwnd).map(|w| w.rect) else {
                    return Next::Done(0);
                };
                let (cx, cy) = tracked_size(&mm, rect.width(), rect.height(), false);
                let (cx, cy) = (cx.max(0), cy.max(0));
                let (mut x, mut y) = (rect.left, rect.top);
                // Fit each axis of a cascaded window independently.
                // The CREATESTRUCT still gives the cascade position.
                if t.var(C_POSITION) & CASCADED != 0 {
                    let (sw, sh) = super::sysparams::screen_size(cpu);
                    x = x.min((sw - cx).max(0));
                    y = y.min((sh - cy).max(0));
                }
                if (cx != 0 || cy != 0)
                    && let Some(w) = user(cpu).window_mut(hwnd)
                {
                    let r = Rect::sized(x, y, cx, cy);
                    w.rect = r;
                    w.client = r;
                    w.normal = r;
                }
                t.step = 3;
            }
            3 => return send(cpu, hwnd, WM_NCCREATE, 0, cs, 4),
            4 => {
                if value == 0 || !user(cpu).is_window(hwnd) {
                    // The window goes, with WM_NCDESTROY.
                    t.set(C_NOTIFY, 0);
                    return send(cpu, hwnd, WM_NCDESTROY, 0, 0, 20);
                }
                // In its parent's list now.
                let state = user(cpu);
                let after = if is_child_style(t.var(C_STYLE)) {
                    HWND_BOTTOM
                } else {
                    HWND_TOP
                };
                link(state, hwnd, after);
                if let Some(w) = state.window_mut(hwnd) {
                    w.flags = w.flags & !CREATING | LINKED;
                }
                super::paint::tree_changed(cpu);
                // WM_NCCALCSIZE without wParam has the rectangle on the
                // screen.
                let state = user(cpu);
                let rect = state.window(hwnd).map(|w| w.rect).unwrap_or_default();
                let origin = state.screen_client(t.var(C_PARENT));
                let screen = rect.offset(origin.left, origin.top);
                let reported = reported_window_rect(cpu, screen);
                if signed_screen_coordinates(cpu) {
                    // Anchor the reply to the translation used here. The
                    // callback can move the window or its parent before
                    // it returns, even across a signed screen edge.
                    t.set(C_CALC_DX, rect.left.wrapping_sub(reported.left) as u32);
                    t.set(C_CALC_DY, rect.top.wrapping_sub(reported.top) as u32);
                }
                reported.write(cpu, t.scratch + CREATE_RECT);
                return send(cpu, hwnd, WM_NCCALCSIZE, 0, t.scratch + CREATE_RECT, 5);
            }
            5 => {
                let client = Rect::read(cpu, t.scratch + CREATE_RECT);
                let client = if t.vars.len() > C_CALC_DY {
                    client.offset(t.var(C_CALC_DX) as i32, t.var(C_CALC_DY) as i32)
                } else {
                    // Other profiles and tasks saved before the two
                    // offsets were recorded use the parent origin.
                    let origin = user(cpu).screen_client(t.var(C_PARENT));
                    client.offset(-origin.left, -origin.top)
                };
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    w.client = client;
                }
                return send(cpu, hwnd, WM_CREATE, 0, cs, 6);
            }
            6 => {
                if value as i32 == -1 || !user(cpu).is_window(hwnd) {
                    return Next::call(address_of(cpu, "DestroyWindow"), &[hwnd], 21);
                }
                crate::win32::ctl3d32::window_made(cpu, hwnd);
                let style = t.var(C_STYLE);
                if style & (WS_CHILD | WS_POPUP) != 0 {
                    let client = user(cpu).window(hwnd).map(|w| w.client).unwrap_or_default();
                    let size = super::make_long(client.width(), client.height());
                    return send(cpu, hwnd, WM_SIZE, SIZE_RESTORED, size, 7);
                }
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    w.flags |= NEED_SIZE;
                }
                t.step = 8;
            }
            7 => {
                let client = user(cpu).window(hwnd).map(|w| w.client).unwrap_or_default();
                let pos = super::make_long(client.left, client.top);
                return send(cpu, hwnd, WM_MOVE, 0, pos, 8);
            }
            8 => {
                // Created minimized or maximized: it becomes so now, and
                // comes to the top. The MDI client does this for its
                // children.
                let style = t.var(C_STYLE);
                let Some(w) = user(cpu).window_mut(hwnd) else {
                    return Next::Done(0);
                };
                if style & (WS_MINIMIZE | WS_MAXIMIZE) == 0 || w.ex_style & WS_EX_MDICHILD != 0 {
                    t.step = 9;
                    continue;
                }
                w.style &= !(WS_MINIMIZE | WS_MAXIMIZE);
                t.step = 30;
                if super::hook::has(cpu, WH_CBT) {
                    // Windows 98 SE passes SW_SHOWMINNOACTIVE for a
                    // window made minimized
                    // (fixtures/probe-showwindow-minmax, C).
                    let cmd = if style & WS_MINIMIZE != 0 {
                        SW_SHOWMINNOACTIVE
                    } else {
                        SW_MAXIMIZE
                    };
                    return super::hook::call(cpu, WH_CBT, HCBT_MINMAX, hwnd, cmd, 30);
                }
                continue;
            }
            30 => {
                // The CBT hook may keep the window as it is.
                if value != 0 && super::hook::has(cpu, WH_CBT) {
                    t.step = 9;
                    continue;
                }
                if t.var(C_STYLE) & WS_MINIMIZE != 0 {
                    t.step = 31;
                    continue;
                }
                let mm = t.scratch + CREATE_MINMAX;
                write_min_max(cpu, hwnd, mm);
                return send(cpu, hwnd, WM_GETMINMAXINFO, 0, mm, 31);
            }
            31 => {
                let new = if t.var(C_STYLE) & WS_MINIMIZE != 0 {
                    minimize(cpu, hwnd)
                } else {
                    // Where and how big WM_GETMINMAXINFO says.
                    maximize(cpu, hwnd);
                    let mm = read_words(cpu, t.scratch + CREATE_MINMAX, 6);
                    let (cx, cy) = (mm[2] as i32, mm[3] as i32);
                    Rect::sized(mm[4] as i32, mm[5] as i32, cx, cy)
                };
                let swp = SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_STATECHANGED;
                let (x, y) = (new.left as u32, new.top as u32);
                let (cx, cy) = (new.width() as u32, new.height() as u32);
                let args = [hwnd, HWND_TOP, x, y, cx, cy, swp];
                return Next::call(address_of(cpu, "SetWindowPos"), &args, 9);
            }
            9 => {
                // WM_PARENTNOTIFY goes to the parent, and on up through
                // parents that are child windows without
                // WS_EX_NOPARENTNOTIFY.
                let state = user(cpu);
                let Some(w) = state.window(hwnd) else {
                    return Next::Done(0);
                };
                if is_child_style(w.style) && w.ex_style & WS_EX_NOPARENTNOTIFY == 0 {
                    let id = w.id;
                    let parent = w.parent;
                    t.set(C_NOTIFY, parent);
                    let wp = WM_CREATE | (id & 0xFFFF) << 16;
                    t.set(C_PARENT, wp);
                    return send(cpu, parent, WM_PARENTNOTIFY, wp, hwnd, 10);
                }
                t.step = 11;
            }
            10 => {
                let state = user(cpu);
                let at = t.var(C_NOTIFY);
                match state.window(at) {
                    Some(p)
                        if is_child_style(p.style)
                            && p.ex_style & WS_EX_NOPARENTNOTIFY == 0
                            && p.parent != DESKTOP =>
                    {
                        let next = p.parent;
                        t.set(C_NOTIFY, next);
                        return send(cpu, next, WM_PARENTNOTIFY, t.var(C_PARENT), hwnd, 10);
                    }
                    _ => t.step = 11,
                }
            }
            11 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(0);
                }
                let style = t.var(C_STYLE);
                if style & WS_VISIBLE != 0 {
                    // A window made maximized or minimized is shown as it
                    // is, with WM_SHOWWINDOW and an activation: Windows
                    // 98 SE doesn't maximize or minimize it a second time
                    // (fixtures/probe-show-maximized, M;
                    // fixtures/probe-showwindow-minmax, C).
                    return Next::call(address_of(cpu, "ShowWindow"), &[hwnd, SW_SHOW], 12);
                }
                t.step = 12;
            }
            12 | 13 => {
                // A visible MDI child: its client's Window menu, and
                // the child activated, which ShowWindow doesn't do.
                let w = user(cpu).window(hwnd);
                let mdi = w.filter(|w| {
                    t.var(C_STYLE) & WS_VISIBLE != 0 && w.ex_style & WS_EX_MDICHILD != 0
                });
                if let Some(client) = mdi.map(|w| w.parent) {
                    let calls = super::controls::mdi::child_shown(cpu, hwnd, client);
                    let (at, args) = &calls[(t.step - 12) as usize];
                    return Next::call(*at, args, t.step + 1);
                }
                t.step = 14;
            }
            14 => {
                return Next::Done(if user(cpu).is_window(hwnd) { hwnd } else { 0 });
            }
            20 => {
                free_window(cpu, hwnd);
                return Next::Done(0);
            }
            21 => return Next::Done(0),
            _ => return Next::Done(0),
        }
    }
}

/// Send `msg` to `hwnd` through SendMessageA, going on at `step`.
pub fn send(cpu: &Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32, step: u16) -> Next {
    Next::call(address_of(cpu, "SendMessageA"), &[hwnd, msg, wp, lp], step)
}

/// Fill the MINMAXINFO at `at` for `hwnd`, as WM_GETMINMAXINFO's sender
/// does: the maximized size and place, and the tracking limits.
pub fn write_min_max(cpu: &mut Cpu, hwnd: u32, at: u32) {
    let m = super::sysparams::metric;
    let (sw, sh) = super::sysparams::screen_size(cpu);
    // SM_CXMAXTRACK and SM_CYMAXTRACK.
    let max_track = [59, 60].map(|i| super::sysparams::screen_metric(cpu, i) as u32);
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let (style, ex) = (w.style, w.ex_style);
    // The maximized window's frame is off the screen.
    let frame = max_frame(style, ex);
    let (xinc, yinc) = (-frame.left, -frame.top);
    let (max_w, max_h) = if is_child_style(style) {
        let parent = state.window(w.parent).map(|p| p.client).unwrap_or_default();
        (parent.width() + 2 * xinc, parent.height() + 2 * yinc)
    } else {
        (sw + 2 * xinc, sh + 2 * yinc)
    };
    // Without a border, a window can shrink to its frame.
    let (min_w, min_h) = if style & (WS_DLGFRAME | WS_BORDER) != 0 {
        (m(34), m(35))
    } else {
        (2 * xinc, 2 * yinc)
    };
    let words = [
        0,
        0,
        max_w as u32,
        max_h as u32,
        (-xinc) as u32,
        (-yinc) as u32,
        min_w as u32,
        min_h as u32,
        max_track[0],
        max_track[1],
    ];
    write_words(cpu, at, &words);
}

/// The size `cx` by `cy` kept within the tracking limits of the
/// MINMAXINFO `m` (its ten words): ptMaxTrackSize, and ptMinTrackSize
/// unless the window is minimized. Wine's CreateWindowEx and its
/// DefWindowProc's WM_WINDOWPOSCHANGING take these limits. ptMaxSize,
/// the maximized size, limits neither: a program that wants a window
/// bigger than SM_CXMAXTRACK by SM_CYMAXTRACK raises ptMaxTrackSize.
pub fn tracked_size(m: &[u32], cx: i32, cy: i32, minimized: bool) -> (i32, i32) {
    let (min_x, min_y) = (m[6] as i32, m[7] as i32);
    let (max_x, max_y) = (m[8] as i32, m[9] as i32);
    let (cx, cy) = (cx.min(max_x), cy.min(max_y));
    if minimized {
        (cx, cy)
    } else {
        (cx.max(min_x), cy.max(min_y))
    }
}

/// Free the window `hwnd` and what it holds, with no messages: its
/// children must be gone. Its timers stop and the focus, capture and
/// activation leave it.
pub fn free_window(cpu: &mut Cpu, hwnd: u32) {
    super::message::kill_window_timers(cpu, hwnd);
    super::track::window_destroyed(user(cpu), hwnd);
    crate::win32::opengl32::wgl::window_destroyed(cpu, hwnd);
    crate::win32::comctl32::window_gone(cpu, hwnd);
    let state = user(cpu);
    let Some(slot) = super::slot(hwnd) else {
        return;
    };
    let Some(w) = state.windows.get(slot).and_then(|w| w.clone()) else {
        return;
    };
    // A window still on the screen goes off it as a hide takes it, so
    // what it showed is painted again as SetWindowPos's hide paints it.
    // A child of a window hidden before it (DestroyWindow hides the
    // window it destroys before it frees the children) keeps WS_VISIBLE
    // but showed nothing, and uncovers nothing.
    if state.is_visible(hwnd) {
        let old = state.screen_rect(hwnd);
        let old_shown = super::paint::shown_region(state, hwnd);
        if let Some(w) = state.window_mut(hwnd) {
            w.style &= !WS_VISIBLE;
        }
        super::paint::tree_changed(cpu);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW;
        super::paint::moved(cpu, hwnd, old, &old_shown, true, false, flags);
    }
    super::input::part_window(user(cpu), &[hwnd]);
    let state = user(cpu);
    for &child in &w.children {
        if let Some(c) = state.window_mut(child) {
            c.parent = DESKTOP;
        }
    }
    unlink(state, hwnd);
    for other in state.windows.iter_mut().flatten() {
        if other.owner == hwnd {
            other.owner = 0;
        }
        if other.last_popup == hwnd {
            other.last_popup = 0;
        }
    }
    if let Some(c) = state
        .classes
        .get_mut(w.class as usize)
        .and_then(|c| c.as_mut())
    {
        c.windows = c.windows.saturating_sub(1);
    }
    state.forget_activation(|h| h == hwnd);
    state.saved_bits.retain(|s| s.hwnd != hwnd);
    let input = &mut state.input;
    if input.capture == hwnd {
        input.capture = 0;
    }
    if state.caret.hwnd == hwnd {
        state.caret.go();
    }
    state.windows[slot] = None;
    if !is_child_style(w.style) && w.id != 0 {
        super::menu::destroy(cpu, w.id);
    }
    if w.sysmenu != 0 {
        super::menu::destroy(cpu, w.sysmenu);
    }
    if w.dc != 0 {
        crate::win32::gdi32::dc::free_window_dc(cpu, w.dc);
    }
    crate::win32::gdi32::dc::window_gone(cpu, hwnd);
    super::paint::tree_changed(cpu);
}

/// The variables of DestroyWindow's task.
const D_HWND: usize = 0;
const D_CHILD: usize = 1;
const D_AT: usize = 2;
const D_LIST: usize = 3;
/// The window activated next, while the palette is to go, before the
/// list is there.
const D_NEXT: usize = 3;
/// Whether the window was the first one active (`input::first_active`),
/// before the list is there.
const D_FIRST: usize = 4;

/// DestroyWindow(hwnd).
pub fn destroy_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let state = user(cpu);
    let Some(w) = state.window(hwnd).cloned() else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if hwnd == DESKTOP {
        set_error(cpu, super::ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    if w.tid != current_tid(cpu) {
        set_error(cpu, 5);
        return Some(FALSE);
    }
    let child = is_child_style(w.style);
    task::start(cpu, TASK_DESTROY, vec![hwnd, child as u32, 0], 0)
}

/// DestroyWindow's steps.
pub fn destroy_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(D_HWND);
    loop {
        match t.step {
            0 => {
                if super::hook::has(cpu, WH_CBT) {
                    return super::hook::call(cpu, WH_CBT, HCBT_DESTROYWND, hwnd, 0, 1);
                }
                t.step = 2;
            }
            1 => {
                if value != 0 {
                    return Next::Done(FALSE);
                }
                t.step = 2;
            }
            2 => {
                let state = user(cpu);
                let Some(w) = state.window(hwnd) else {
                    return Next::Done(TRUE);
                };
                if is_child_style(w.style) && w.ex_style & WS_EX_NOPARENTNOTIFY == 0 {
                    let wp = WM_DESTROY | (w.id & 0xFFFF) << 16;
                    let parent = w.parent;
                    t.set(D_AT, parent);
                    return send(cpu, parent, WM_PARENTNOTIFY, wp, hwnd, 3);
                }
                t.step = 4;
            }
            3 => {
                let state = user(cpu);
                let at = t.var(D_AT);
                let id = state.window(hwnd).map_or(0, |w| w.id);
                match state.window(at) {
                    Some(p)
                        if is_child_style(p.style)
                            && p.ex_style & WS_EX_NOPARENTNOTIFY == 0
                            && p.parent != DESKTOP =>
                    {
                        let next = p.parent;
                        t.set(D_AT, next);
                        let wp = WM_DESTROY | (id & 0xFFFF) << 16;
                        return send(cpu, next, WM_PARENTNOTIFY, wp, hwnd, 3);
                    }
                    _ => t.step = 4,
                }
            }
            4 => {
                // The owner's thread gets its input queue back before the
                // window hides, so the window after it is activated as
                // one of another queue. A child window's thread shares
                // the queue until the window is gone.
                if t.var(D_CHILD) == 0 {
                    super::input::part_gone(user(cpu), hwnd);
                }
                let state = user(cpu);
                let Some(w) = state.window(hwnd) else {
                    return Next::Done(TRUE);
                };
                if w.style & WS_VISIBLE != 0 {
                    if t.var(D_CHILD) != 0 {
                        return Next::call(address_of(cpu, "ShowWindow"), &[hwnd, SW_HIDE], 5);
                    }
                    let flags =
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW;
                    return Next::call(
                        address_of(cpu, "SetWindowPos"),
                        &[hwnd, 0, 0, 0, 0, 0, flags],
                        5,
                    );
                }
                t.step = 5;
            }
            5 => {
                // Owned windows go first; those of other threads lose
                // their owner.
                let state = user(cpu);
                if !state.is_window(hwnd) {
                    return Next::Done(TRUE);
                }
                if t.var(D_CHILD) == 0 {
                    let tid = current_tid(cpu);
                    let state = user(cpu);
                    let owned = state
                        .windows
                        .iter()
                        .enumerate()
                        .filter_map(|(i, w)| w.as_ref().map(|w| (super::handle(i), w)))
                        .find(|(_, w)| w.owner == hwnd && w.flags & DESTROYING == 0)
                        .map(|(h, w)| (h, w.tid));
                    match owned {
                        Some((h, owner_tid)) if owner_tid == tid => {
                            if let Some(w) = state.window_mut(h) {
                                w.flags |= DESTROYING;
                            }
                            return Next::call(address_of(cpu, "DestroyWindow"), &[h], 5);
                        }
                        Some((h, _)) => {
                            super::input::part_owner(state, h);
                            if let Some(w) = state.window_mut(h) {
                                w.owner = 0;
                            }
                            continue;
                        }
                        None => {}
                    }
                }
                // Still the active window, as SWP_HIDEWINDOW leaves it, or
                // one hidden before: another is activated before
                // WM_DESTROY, as Wine's WIN_SendDestroyMsg does (its
                // WmDestroyOverlappedSeq). In Wine's test_SetActiveWindow
                // the owner of a popup hidden so and destroyed is active.
                t.step = 9;
                if user(cpu).is_active(hwnd) {
                    // Windows 3.1 first makes the default palette the
                    // foreground one, also when the next window has a
                    // palette (`palette`).
                    let state = user(cpu);
                    if state.foreground_window() == hwnd
                        && super::palette::destroy_restores(state, hwnd)
                        && crate::win16::has_task_shim(cpu, Shim::Win31PaletteAtDestroy)
                    {
                        let args = [DESKTOP, hwnd];
                        return Next::call(address_of(cpu, "RestoreDefaultPalette"), &args, 12);
                    }
                    let how = super::input::DESTROYED;
                    let first = super::input::first_active(user(cpu), hwnd, how);
                    t.set(D_FIRST, first as u32);
                    t.step = 11;
                    // Windows 98 then lets a palette the window kept in
                    // the foreground go (`palette`).
                    if super::palette::destroy_restores(user(cpu), hwnd) {
                        let next = super::input::other_window(cpu, hwnd, super::input::DESTROYED);
                        t.set(D_NEXT, next);
                        t.step = 10;
                    }
                    let step = t.step;
                    let args = [hwnd, super::input::DESTROYED];
                    return Next::call(address_of(cpu, "ActivateOtherWindow"), &args, step);
                }
            }
            10 => {
                t.step = 11;
                let args = [t.var(D_NEXT), hwnd];
                return Next::call(address_of(cpu, "RestoreDefaultPalette"), &args, 11);
            }
            12 => {
                // With Windows 3.1's palette: the next window is activated
                // after it, unless a window's WM_PALETTECHANGED did that.
                t.step = 9;
                if user(cpu).is_active(hwnd) {
                    let how = super::input::DESTROYED;
                    let first = super::input::first_active(user(cpu), hwnd, how);
                    t.set(D_FIRST, first as u32);
                    return Next::call(address_of(cpu, "ActivateOtherWindow"), &[hwnd, how], 11);
                }
            }
            11 => {
                // The capture ends as it does when the window hides
                // (ShowWindow's step 8).
                t.step = 9;
                let queue = super::input::current_queue(cpu);
                let first = t.var(D_FIRST) != 0;
                let state = user(cpu);
                if let Some(capture) = super::input::capture_to_cancel(state, queue, first) {
                    return send(cpu, capture, WM_CANCELMODE, 0, 0, 9);
                }
            }
            9 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(TRUE);
                }
                // WM_DESTROY to the window, then to its children, each
                // before its own children.
                let list = pre_order(user(cpu), hwnd);
                for &h in &list {
                    if let Some(w) = user(cpu).window_mut(h) {
                        w.flags |= DESTROYING;
                    }
                }
                destroy_focus(cpu, &list);
                t.vars.truncate(D_LIST);
                t.set(D_AT, 0);
                t.vars.extend(list);
                t.step = 6;
            }
            6 => {
                let at = t.var(D_AT) as usize;
                let Some(&h) = t.vars.get(D_LIST + at) else {
                    t.step = 7;
                    // Children before their parents now.
                    let list: Vec<u32> = t.vars[D_LIST..].iter().rev().copied().collect();
                    t.vars.truncate(D_LIST);
                    t.vars.extend(list);
                    t.set(D_AT, 0);
                    continue;
                };
                t.set(D_AT, at as u32 + 1);
                let state = user(cpu);
                let fresh = state
                    .window(h)
                    .is_some_and(|w| w.flags & IN_DESTROY_MSG == 0);
                if state.is_window(h) && (h == hwnd || fresh) {
                    if let Some(w) = user(cpu).window_mut(h) {
                        w.flags |= IN_DESTROY_MSG;
                    }
                    super::input::destroy_caret_of(cpu, h);
                    return send(cpu, h, WM_DESTROY, 0, 0, 6);
                }
            }
            7 => {
                let at = t.var(D_AT) as usize;
                let Some(&h) = t.vars.get(D_LIST + at) else {
                    return Next::Done(TRUE);
                };
                t.set(D_AT, at as u32 + 1);
                let state = user(cpu);
                if let Some(w) = state.window_mut(h)
                    && w.flags & NC_DESTROYED == 0
                {
                    w.flags |= NC_DESTROYED;
                    return send(cpu, h, WM_NCDESTROY, 0, 0, 8);
                }
            }
            8 => {
                // Free the window WM_NCDESTROY went to.
                let at = t.var(D_AT) as usize;
                let h = t.vars[D_LIST + at - 1];
                if user(cpu).is_window(h) {
                    free_window(cpu, h);
                }
                t.step = 7;
            }
            _ => return Next::Done(TRUE),
        }
    }
}

/// The focus and the capture leave windows that are going: no
/// WM_KILLFOCUS or WM_CAPTURECHANGED, as on Windows.
fn destroy_focus(cpu: &mut Cpu, list: &[u32]) {
    let state = user(cpu);
    for a in &mut state.input.queues {
        if list.contains(&a.focus) {
            a.focus = 0;
        }
    }
    if list.contains(&state.input.capture) {
        state.input.capture = 0;
        // The move that hiding the window brought went to the capture
        // window and goes with it. The window under the cursor gets one
        // now, as on Windows 98 SE (fixtures/probe-capture-hidden,
        // "DestroyWindow").
        super::input::window_moved(cpu, list[0], list[0], true);
    }
}

/// The windows below `hwnd` in its parent's Z order, from top to bottom.
pub(super) fn siblings_below(state: &State, hwnd: u32) -> &[u32] {
    let Some(parent) = state.window(hwnd).and_then(|w| state.window(w.parent)) else {
        return &[];
    };
    match parent.children.iter().position(|&h| h == hwnd) {
        Some(at) => &parent.children[at + 1..],
        None => &[],
    }
}

/// `hwnd` and its descendants, each before its own children.
pub fn pre_order(state: &State, hwnd: u32) -> Vec<u32> {
    let mut out = Vec::new();
    // Depth first: the children go on the stack last first, so the first
    // comes off next.
    let mut stack = vec![hwnd];
    while let Some(h) = stack.pop() {
        out.push(h);
        if let Some(w) = state.window(h) {
            stack.extend(w.children.iter().rev());
        }
    }
    out
}

/// The variables of ShowWindow's task.
const S_HWND: usize = 0;
const S_CMD: usize = 1;
const S_WAS: usize = 2;
const S_FLAGS: usize = 3;
/// The place and size SetWindowPos gets. Until step 30 sets them, its
/// first two hold the ptMaxPosition offered to a hidden window
/// maximized again.
const S_RECT: usize = 4;
/// Whether WM_GETMINMAXINFO filled the MINMAXINFO in the scratch space.
const S_MINMAX: usize = 8;
/// Whether it minimizes a top-level window with a palette, whose
/// palette is then to go (`palette`).
const S_PALETTE: usize = 9;
/// Whether it restores a minimized top-level window, whose owned
/// windows are then to show again.
const S_OWNED: usize = 10;
/// What the focus does: 1, a window minimized loses it if it is in it;
/// 2, a top-level window restored from minimized takes it, and gets
/// WM_ACTIVATE.
const S_FOCUS: usize = 11;
/// Whether SW_MINIMIZE minimizes the foreground window, which then
/// gives the activation to another window (step 4).
const S_DEACTIVATE: usize = 12;
/// Whether step 30 has taken the focus from the window SW_MINIMIZE
/// minimizes, before it moves.
const S_UNFOCUSED: usize = 13;
/// The window that SW_MINIMIZE's ActivateOtherWindow activates (step
/// 4), or 0, which RestoreDefaultPalette is given.
const S_ACTIVATED: usize = 14;
/// Whether the active window that hides was the first one active
/// (`input::first_active`), or the window that SW_MINIMIZE minimized is
/// another thread's and leaves the front, for step 8.
const S_CANCEL: usize = 15;
const SHOW_SCRATCH: u32 = 40;

/// ShowWindow(hwnd, command): whether it was visible.
pub fn show_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, cmd) = (args[0], args[1]);
    let Some(w) = user(cpu).window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if hwnd == DESKTOP {
        return Some(FALSE);
    }
    let was = w.style & WS_VISIBLE != 0;
    // Windows 98 SE takes the command's low word, does nothing for 11
    // (SW_FORCEMINIMIZE), 12 and 13, and minimizes for -1 (PLACE3.EXE of
    // fixtures/probe-set-window-placement). It shows the window for 256
    // (#5101); the others past 13 weren't tried.
    let cmd = match cmd & 0xFFFF {
        0xFFFF => SW_SHOWMINIMIZED,
        c if c > SW_SHOWDEFAULT => return Some(was as u32),
        c => c,
    };
    let vars = vec![hwnd, cmd, was as u32, 0, 0, 0, 0, 0, 0];
    task::start(cpu, TASK_SHOW, vars, SHOW_SCRATCH)
}

/// ShowWindow's steps.
pub fn show_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(S_HWND);
    let cmd = t.var(S_CMD);
    let was = t.var(S_WAS) != 0;
    loop {
        match t.step {
            0 => {
                // A change between minimized, maximized and restored goes
                // by the CBT hook, and a window to maximize is asked its
                // size. SW_SHOWMAXIMIZED and the commands that minimize
                // go by the hook even for a window maximized or
                // minimized already, as on Windows 98 SE
                // (fixtures/probe-show-maximized,
                // fixtures/probe-showwindow-minmax).
                let style = user(cpu).window(hwnd).map_or(0, |w| w.style);
                let changes = match cmd {
                    SW_SHOWMINNOACTIVE | SW_MINIMIZE | SW_SHOWMINIMIZED => true,
                    SW_SHOWMAXIMIZED => true,
                    SW_HIDE | SW_SHOWNA | SW_SHOW => false,
                    _ => style & (WS_MINIMIZE | WS_MAXIMIZE) != 0,
                };
                if !changes {
                    t.step = 30;
                    continue;
                }
                t.step = 20;
                if super::hook::has(cpu, WH_CBT) {
                    return super::hook::call(cpu, WH_CBT, HCBT_MINMAX, hwnd, cmd, 20);
                }
            }
            20 => {
                if value != 0 && super::hook::has(cpu, WH_CBT) {
                    return Next::Done(was as u32);
                }
                // A window maximized, or restored to maximized from
                // minimized (`restores_to_max`), is asked its size.
                if cmd != SW_SHOWMAXIMIZED && !restores_to_max(cpu, hwnd, cmd) {
                    t.step = 25;
                    continue;
                }
                let style = user(cpu).window(hwnd).map_or(0, |w| w.style);
                // A window shown and maximized already stays as it is.
                // One maximized but hidden is maximized again: from where
                // it is now, which is where WM_GETMINMAXINFO's
                // ptMaxPosition says it goes, at the maximized size
                // (fixtures/probe-show-maximized, A, C and E).
                if cmd == SW_SHOWMAXIMIZED && style & WS_MAXIMIZE != 0 {
                    if style & WS_VISIBLE != 0 {
                        return Next::Done(was as u32);
                    }
                    write_min_max(cpu, hwnd, t.scratch);
                    let rect = user(cpu).window(hwnd).map_or_else(Rect::default, |w| w.rect);
                    let offered = [rect.left as u32, rect.top as u32];
                    write_words(cpu, t.scratch + 16, &offered);
                    t.set(S_RECT, offered[0]);
                    t.set(S_RECT + 1, offered[1]);
                } else {
                    write_min_max(cpu, hwnd, t.scratch);
                }
                t.set(S_MINMAX, 1);
                return send(cpu, hwnd, WM_GETMINMAXINFO, 0, t.scratch, 25);
            }
            25 => {
                // A minimized window to restore or maximize is asked
                // with WM_QUERYOPEN, after the hook and WM_GETMINMAXINFO,
                // and stays minimized if it answers FALSE (Windows 98 SE,
                // fixtures/probe-showwindow-minmax; the Win32 SDK's
                // WM_QUERYOPEN).
                let style = user(cpu).window(hwnd).map_or(0, |w| w.style);
                let opens = !matches!(
                    cmd,
                    SW_HIDE
                        | SW_SHOW
                        | SW_SHOWNA
                        | SW_SHOWMINNOACTIVE
                        | SW_MINIMIZE
                        | SW_SHOWMINIMIZED
                );
                if opens && style & WS_MINIMIZE != 0 {
                    return send(cpu, hwnd, WM_QUERYOPEN, 0, 0, 26);
                }
                t.step = 30;
            }
            26 => {
                if value == 0 {
                    return Next::Done(was as u32);
                }
                t.step = 30;
            }
            30 => {
                // SW_MINIMIZE of the foreground window takes the focus
                // from it first, before it moves, and gives the
                // activation to another window once it is minimized
                // (step 4), as Windows 98 SE does
                // (fixtures/probe-showwindow-minmax). SW_SHOWMINIMIZED
                // and SW_SHOWMINNOACTIVE leave it active.
                if cmd == SW_MINIMIZE && t.var(S_UNFOCUSED) == 0 {
                    t.set(S_UNFOCUSED, 1);
                    let focus = super::input::focus(cpu);
                    let state = user(cpu);
                    let style = state.window(hwnd).map_or(0, |w| w.style);
                    if style & WS_MINIMIZE == 0 && !is_child_style(style) {
                        let foreground = state.foreground_window() == hwnd;
                        t.set(S_DEACTIVATE, foreground as u32);
                        let inside =
                            focus != 0 && (focus == hwnd || state.is_descendant(hwnd, focus));
                        if inside {
                            return Next::call(address_of(cpu, "SetFocus"), &[0], 30);
                        }
                    }
                }
                let state = user(cpu);
                let Some(w) = state.window(hwnd) else {
                    return Next::Done(was as u32);
                };
                let (style, rect) = (w.style, w.rect);
                let child = is_child_style(style);
                let mut swp = 0;
                let mut new = rect;
                let mut show = true;
                // No WM_SHOWWINDOW: a hidden window minimized already
                // shown with a command that minimizes.
                let mut quiet = false;
                match cmd {
                    SW_HIDE => {
                        if !was {
                            return Next::Done(FALSE);
                        }
                        show = false;
                        swp |= SWP_HIDEWINDOW | SWP_NOSIZE | SWP_NOMOVE;
                        // Only the caller's own active window hides as an
                        // active one. Another thread's isn't raised either
                        // (fixtures/probe-show-other-thread, 17 and 18).
                        if super::input::active(cpu) != hwnd {
                            swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                        }
                    }
                    SW_SHOWMINNOACTIVE | SW_MINIMIZE | SW_SHOWMINIMIZED => {
                        // A window minimized already got only the hook's
                        // HCBT_MINMAX if it is shown. One hidden is shown
                        // where it is, with no WM_SHOWWINDOW and no frame
                        // change (Windows 98 SE,
                        // fixtures/probe-showwindow-minmax, 20 to 23).
                        if style & WS_MINIMIZE != 0 {
                            if was {
                                return Next::Done(TRUE);
                            }
                            quiet = true;
                        }
                        swp |= SWP_SHOWWINDOW;
                        if style & WS_MINIMIZE == 0 {
                            swp |= SWP_FRAMECHANGED;
                        }
                        // SW_SHOWMINIMIZED activates a window it
                        // minimizes; one minimized already is shown
                        // without an activation, as by the others (M).
                        if cmd != SW_SHOWMINIMIZED || style & WS_MINIMIZE != 0 {
                            swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                        }
                        if style & WS_MINIMIZE == 0 {
                            let state = user(cpu);
                            let palette = state
                                .window(hwnd)
                                .is_some_and(|w| w.parent == DESKTOP && w.flags & HAS_PALETTE != 0);
                            t.set(S_PALETTE, palette as u32);
                            new = minimize(cpu, hwnd);
                            swp |= SWP_STATECHANGED;
                        } else {
                            swp |= SWP_NOSIZE | SWP_NOMOVE;
                        }
                    }
                    SW_SHOWMAXIMIZED | 3 if cmd == SW_SHOWMAXIMIZED => {
                        swp |= SWP_SHOWWINDOW | SWP_FRAMECHANGED;
                        // A hidden window maximized already is maximized
                        // again (step 20), with no change of state.
                        let again = style & WS_MAXIMIZE != 0;
                        let default = maximize(cpu, hwnd);
                        new = default;
                        if t.var(S_MINMAX) != 0 {
                            // Where and how big WM_GETMINMAXINFO says.
                            let mm = read_words(cpu, t.scratch, 6);
                            let (cx, cy) = (mm[2] as i32, mm[3] as i32);
                            new = Rect::sized(mm[4] as i32, mm[5] as i32, cx, cy);
                            // A top-level window with a sizing border
                            // maximized again, whose WM_GETMINMAXINFO left
                            // ptMaxPosition as step 20 offered it, goes
                            // where a first maximize offers instead, as
                            // Windows 98 SE does
                            // (fixtures/probe-show-maximized, D and J). A
                            // popup without one (A, I), a position the
                            // window procedure gave (K) and a child (L)
                            // stay where ptMaxPosition says.
                            let offered = (t.var(S_RECT) as i32, t.var(S_RECT + 1) as i32);
                            if again
                                && !child
                                && style & WS_THICKFRAME != 0
                                && (mm[4] as i32, mm[5] as i32) == offered
                            {
                                new = Rect::sized(default.left, default.top, cx, cy);
                            }
                        }
                        if !again {
                            swp |= SWP_STATECHANGED;
                        }
                    }
                    SW_SHOWNA => {
                        swp |= SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOMOVE;
                        if child {
                            swp |= SWP_NOZORDER;
                        }
                    }
                    SW_SHOW => {
                        if was {
                            return Next::Done(TRUE);
                        }
                        swp |= SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOMOVE;
                        if child {
                            swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                        }
                    }
                    _ => {
                        // SW_SHOWNOACTIVATE, SW_RESTORE, SW_SHOWNORMAL,
                        // SW_SHOWDEFAULT and the rest. A window shown
                        // already, neither minimized nor maximized, is
                        // left as it is: Windows 98 SE doesn't activate
                        // it (fixtures/probe-child-popup's H), and Wine's
                        // show_window returns there too. Streets of
                        // SimCity's Urban Renewal Kit shows its palette
                        // again each time its city window is activated,
                        // and activating the palette each time made a
                        // loop that ran out of stack (#3181).
                        if was && style & (WS_MINIMIZE | WS_MAXIMIZE) == 0 {
                            return Next::Done(TRUE);
                        }
                        if cmd == SW_SHOWNOACTIVATE {
                            swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                        }
                        swp |= SWP_SHOWWINDOW;
                        if style & (WS_MINIMIZE | WS_MAXIMIZE) != 0 {
                            new = restore(cpu, hwnd, cmd);
                            // Restored to maximized: where and how big
                            // WM_GETMINMAXINFO says. `restore` decides
                            // again, after the window procedure ran, so
                            // its result counts.
                            let now = user(cpu).window(hwnd).map_or(0, |w| w.style);
                            if t.var(S_MINMAX) != 0 && now & WS_MAXIMIZE != 0 {
                                let mm = read_words(cpu, t.scratch, 6);
                                let (cx, cy) = (mm[2] as i32, mm[3] as i32);
                                new = Rect::sized(mm[4] as i32, mm[5] as i32, cx, cy);
                            }
                            swp |= SWP_FRAMECHANGED | SWP_STATECHANGED;
                        } else {
                            swp |= SWP_NOSIZE | SWP_NOMOVE;
                        }
                        if child {
                            swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                        }
                    }
                }
                // A window minimized hides the windows it owns before it
                // moves, and one restored or maximized from minimized
                // shows them again after its WM_SIZE, as on Windows 98
                // SE (ShowOwnedPopups, fixtures/probe-ddraw-deactivate).
                let mut hide_owned = false;
                if swp & SWP_STATECHANGED != 0 && !child {
                    let now = user(cpu).window(hwnd).map_or(0, |w| w.style);
                    hide_owned = now & WS_MINIMIZE != 0;
                    let restored = !hide_owned && style & WS_MINIMIZE != 0;
                    t.set(S_OWNED, restored as u32);
                    t.set(S_FOCUS, if hide_owned { 1 } else { 2 * restored as u32 });
                }
                t.set(S_FLAGS, swp);
                t.set(S_RECT, new.left as u32);
                t.set(S_RECT + 1, new.top as u32);
                t.set(S_RECT + 2, new.width() as u32);
                t.set(S_RECT + 3, new.height() as u32);
                if (show != was || cmd == SW_SHOWNA)
                    && !quiet
                    && cmd != SW_SHOWMAXIMIZED
                    && swp & SWP_STATECHANGED == 0
                {
                    return send(cpu, hwnd, WM_SHOWWINDOW, show as u32, 0, 1);
                }
                t.step = 1;
                if hide_owned {
                    return Next::call(address_of(cpu, "ShowOwnedPopups"), &[hwnd, FALSE], 1);
                }
            }
            1 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(was as u32);
                }
                let mut swp = t.var(S_FLAGS) & !SWP_STATECHANGED;
                let child = user(cpu)
                    .window(hwnd)
                    .is_some_and(|w| is_child_style(w.style));
                if child && cmd != SW_MAXIMIZE {
                    swp |= SWP_NOACTIVATE | SWP_NOZORDER;
                }
                let state_changed = t.var(S_FLAGS) & SWP_STATECHANGED;
                let args = [
                    hwnd,
                    HWND_TOP,
                    t.var(S_RECT),
                    t.var(S_RECT + 1),
                    t.var(S_RECT + 2),
                    t.var(S_RECT + 3),
                    swp | state_changed,
                ];
                return Next::call(address_of(cpu, "SetWindowPos"), &args, 2);
            }
            2 => {
                // The active window hidden: another is activated, after
                // WM_WINDOWPOSCHANGED, as in Wine's WmHideOverlappedSeq.
                // Another thread's window stays the active one, hidden
                // (fixtures/probe-show-other-thread).
                if cmd == SW_HIDE && super::input::active(cpu) == hwnd {
                    t.step = 8;
                    let how = super::input::HIDDEN;
                    let first = super::input::first_active(user(cpu), hwnd, how);
                    t.set(S_CANCEL, first as u32);
                    let args = [hwnd, super::input::HIDDEN];
                    return Next::call(address_of(cpu, "ActivateOtherWindow"), &args, 8);
                }
                t.step = 6;
            }
            8 => {
                // When the program loses the foreground so, its window
                // that has the capture gets WM_CANCELMODE, whose
                // DefWindowProc answer releases it. A window hidden
                // otherwise keeps it (fixtures/probe-capture-hidden).
                // A queue that lost the foreground has no active window
                // by now (DeactivateQueue). Another thread's window gets it
                // from its own thread, just before that hears that it
                // isn't active any more (fixtures/probe-show-other-thread,
                // 41).
                t.step = if cmd == SW_HIDE { 6 } else { 4 };
                let state = user(cpu);
                let queue = state.window_queue(hwnd);
                let first = t.var(S_CANCEL) != 0;
                if let Some(capture) = super::input::capture_to_cancel(state, queue, first) {
                    let of = state.window_queue(capture);
                    if of != super::input::current_queue(cpu) {
                        let args = [capture, WM_CANCELMODE, 0, 0];
                        return Next::call(address_of(cpu, "SendNotifyMessageA"), &args, t.step);
                    }
                    return send(cpu, capture, WM_CANCELMODE, 0, 0, t.step);
                }
            }
            6 => {
                if cmd == SW_HIDE {
                    let focus = super::input::focus(cpu);
                    let state = user(cpu);
                    if focus == hwnd || state.is_descendant(hwnd, focus) {
                        let mut parent = state.parent(hwnd);
                        if parent == DESKTOP {
                            parent = 0;
                        }
                        t.step = 5;
                        return Next::call(address_of(cpu, "SetFocus"), &[parent], 5);
                    }
                    return Next::Done(was as u32);
                }
                // A window minimized loses the focus if it is in it, as on
                // Windows 98 SE (fixtures/probe-savebits-static). Another
                // thread's keeps it (fixtures/probe-show-other-thread).
                let focus_rule = t.var(S_FOCUS);
                // The windows it owns show before it takes the focus
                // (fixtures/probe-ddraw-deactivate, 95 to 103).
                if focus_rule == 2 && t.var(S_OWNED) != 0 {
                    t.set(S_OWNED, 0);
                    return Next::call(address_of(cpu, "ShowOwnedPopups"), &[hwnd, TRUE], 6);
                }
                t.set(S_FOCUS, 0);
                if focus_rule == 1 {
                    let focus = super::input::focus(cpu);
                    let state = user(cpu);
                    if focus != 0 && (focus == hwnd || state.is_descendant(hwnd, focus)) {
                        return Next::call(address_of(cpu, "SetFocus"), &[0], 6);
                    }
                }
                // One restored from minimized takes it, which activates it
                // in its queue. That only works in the caller's own queue,
                // so another thread's window gets the focus from its
                // DefWindowProc, as it answers the WM_ACTIVATE that every
                // top-level window restored so is sent.
                if focus_rule == 2 {
                    t.step = 9;
                    let queue = super::input::current_queue(cpu);
                    if user(cpu).window_queue(hwnd) == queue {
                        return Next::call(address_of(cpu, "SetFocus"), &[hwnd], 9);
                    }
                    continue;
                }
                let state = user(cpu);
                let Some(w) = state.window_mut(hwnd) else {
                    return Next::Done(was as u32);
                };
                if w.flags & NEED_SIZE != 0 {
                    w.flags &= !NEED_SIZE;
                    let wp = if w.style & WS_MAXIMIZE != 0 {
                        SIZE_MAXIMIZED
                    } else if w.style & WS_MINIMIZE != 0 {
                        SIZE_MINIMIZED
                    } else {
                        SIZE_RESTORED
                    };
                    let size = super::make_long(w.client.width(), w.client.height());
                    return send(cpu, hwnd, WM_SIZE, wp, size, 3);
                }
                t.step = 4;
            }
            9 => {
                t.step = 6;
                if user(cpu).is_window(hwnd) {
                    return send(cpu, hwnd, WM_ACTIVATE, super::input::WA_ACTIVE, 0, 6);
                }
            }
            3 => {
                let client = user(cpu).window(hwnd).map(|w| w.client).unwrap_or_default();
                return send(
                    cpu,
                    hwnd,
                    WM_MOVE,
                    0,
                    super::make_long(client.left, client.top),
                    4,
                );
            }
            4 => {
                if t.var(S_OWNED) != 0 {
                    t.set(S_OWNED, 0);
                    return Next::call(address_of(cpu, "ShowOwnedPopups"), &[hwnd, TRUE], 4);
                }
                // The foreground window minimized by SW_MINIMIZE: another
                // is activated, or none, after its WM_SIZE (step 30).
                if t.var(S_DEACTIVATE) != 0 {
                    t.set(S_DEACTIVATE, 0);
                    if user(cpu).is_active(hwnd) {
                        // The window ActivateOtherWindow picks. One of
                        // another thread is activated by that thread
                        // later, so the foreground window isn't it yet.
                        let next = super::input::other_window(cpu, hwnd, super::input::MINIMIZED);
                        t.set(S_ACTIVATED, next);
                        let state = user(cpu);
                        let leaves = state.foreground_window() == hwnd
                            && state.window_queue(next) != state.window_queue(hwnd);
                        let theirs = super::input::active(cpu) != hwnd;
                        t.set(S_CANCEL, (leaves && theirs) as u32);
                        let args = [hwnd, super::input::MINIMIZED];
                        return Next::call(address_of(cpu, "ActivateOtherWindow"), &args, 8);
                    }
                }
                // A window with a palette was minimized. Windows 98 passes
                // the window SW_MINIMIZE activates, and none for the other
                // commands or when it activates none, which means the
                // active window.
                t.step = 7;
                if t.var(S_PALETTE) != 0 {
                    let args = [t.var(S_ACTIVATED), hwnd];
                    return Next::call(address_of(cpu, "RestoreDefaultPalette"), &args, 7);
                }
            }
            _ => return Next::Done(was as u32),
        }
    }
}

/// Where the child window `hwnd`, `w` by `h` once minimized, goes in its
/// parent's client area: the first place that no minimized sibling covers,
/// from the bottom left to the right and then up a row, as on Windows 98 SE
/// (PLACE3.EXE of fixtures/probe-set-window-placement).
fn free_icon_place(state: &State, hwnd: u32, (w, h): (i32, i32)) -> (i32, i32) {
    let parent = state.parent(hwnd);
    let area = state.screen_client(parent);
    let taken: Vec<Rect> = state
        .window(parent)
        .map_or(&[][..], |p| &p.children)
        .iter()
        .filter(|&&c| c != hwnd)
        .filter_map(|&c| state.window(c))
        .filter(|c| c.style & (WS_MINIMIZE | WS_VISIBLE) == WS_MINIMIZE | WS_VISIBLE)
        .map(|c| c.rect)
        .collect();
    let across = (area.width() / w.max(1)).max(1);
    let up = (area.height() / h.max(1)).max(1);
    (0..up)
        .flat_map(|row| (0..across).map(move |column| (column * w, area.height() - (row + 1) * h)))
        .find(|&(x, y)| {
            let at = Rect::sized(x, y, w, h);
            taken.iter().all(|r| r.intersect(&at).is_empty())
        })
        .unwrap_or((0, area.height() - h))
}

/// Make the window minimized (its style; WM_GETMINMAXINFO isn't asked):
/// the rectangle it then has.
fn minimize(cpu: &mut Cpu, hwnd: u32) -> Rect {
    let m = super::sysparams::metric;
    let state = user(cpu);
    let Some(w) = state.window_mut(hwnd) else {
        return Rect::default();
    };
    if w.style & WS_MAXIMIZE == 0 {
        w.normal = w.rect;
        w.flags &= !RESTORE_MAX;
    } else {
        // SetWindowPlacement may have cleared it since.
        w.flags |= RESTORE_MAX;
    }
    w.style = (w.style | WS_MINIMIZE) & !WS_MAXIMIZE;
    // Windows 98 SE minimizes a window with a taskbar button to its own
    // place whatever ptMinPosition a program set, and GetWindowPlacement
    // gives that place from then on (fixtures/probe-set-window-placement).
    // Here every top-level window has the place that a tool window, which
    // has no button, gets there. A child window goes to the ptMinPosition
    // that SetWindowPlacement gave it with WPF_SETMINPOSITION, else to the
    // first free place in its parent.
    let (child, flags, placed) = (is_child_style(w.style), w.flags, w.icon_pos);
    let (x, y) = if child && flags & MIN_PLACED != 0 {
        placed
    } else if child {
        free_icon_place(state, hwnd, (m(57), m(58)))
    } else {
        (0, super::sysparams::screen_size(cpu).1 - m(58))
    };
    if let Some(w) = user(cpu).window_mut(hwnd) {
        w.icon_pos = (x, y);
    }
    Rect::sized(x, y, m(57), m(58))
}

/// The display's mode went from `old` to `new` (widths and heights): a
/// minimized top-level window that was on the old screen and that the
/// new one leaves partly off it moves back onto it, as little as it
/// takes. On Windows 98 a minimized window is a button on the taskbar,
/// which stays on the screen in any mode; the built-in Windows has no
/// taskbar and shows the minimized caption (`minimize`) in its place, so
/// the caption has to stay where it can be clicked. 3D Ultra Pinball:
/// Thrillride minimizes its window in its 800x600 mode, which puts the
/// caption at y = 576, and the desktop's 640x480 comes back as Notepad
/// shows the game's readme: the caption was off the screen and the game
/// couldn't be restored (#3248). It moves as DestroyWindow hides a
/// window, with no messages to it; the window under the cursor gets the
/// WM_MOUSEMOVE that SetWindowPos would give (`input::window_moved`). A
/// hidden one moves too, unpainted: shown again while minimized
/// (ShowWindow's SW_SHOW and the like leave it where it is), it shows
/// there, as the taskbar's button of a window that shows again is on the
/// screen.
pub fn keep_minimized_on_screen(cpu: &mut Cpu, old: (i32, i32), new: (i32, i32)) {
    let inside =
        |r: &Rect, (w, h): (i32, i32)| r.left >= 0 && r.top >= 0 && r.right <= w && r.bottom <= h;
    for hwnd in user(cpu).top_levels() {
        let state = user(cpu);
        let Some(w) = state.window(hwnd) else {
            continue;
        };
        let r = w.rect;
        if w.style & WS_MINIMIZE == 0 || !inside(&r, old) || inside(&r, new) {
            continue;
        }
        let visible = w.style & WS_VISIBLE != 0;
        let x = r.left.min(new.0 - r.width()).max(0);
        let y = r.top.min(new.1 - r.height()).max(0);
        let old_screen = state.screen_rect(hwnd);
        let old_shown = super::paint::shown_region(state, hwnd);
        let under = super::input::under_cursor(state);
        let w = state.window_mut(hwnd).unwrap();
        w.rect = w.rect.offset(x - r.left, y - r.top);
        w.client = w.client.offset(x - r.left, y - r.top);
        w.icon_pos = (x, y);
        super::paint::tree_changed(cpu);
        if visible {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            super::paint::moved(cpu, hwnd, old_screen, &old_shown, true, true, flags);
            super::input::window_moved(cpu, hwnd, under, true);
        }
    }
}

fn maximize(cpu: &mut Cpu, hwnd: u32) -> Rect {
    let (sw, sh) = super::sysparams::screen_size(cpu);
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return Rect::default();
    };
    let (style, ex, parent) = (w.style, w.ex_style, w.parent);
    let frame = max_frame(style, ex);
    let area = if is_child_style(style) {
        state.window(parent).map(|p| p.client).unwrap_or_default()
    } else {
        Rect::new(0, 0, sw, sh)
    };
    let area = Rect::sized(0, 0, area.width(), area.height());
    let w = state.window_mut(hwnd).unwrap();
    // A window minimized or maximized already keeps the normal rectangle
    // it had before.
    if w.style & (WS_MINIMIZE | WS_MAXIMIZE) == 0 {
        w.normal = w.rect;
    }
    w.flags |= RESTORE_MAX;
    w.style = (w.style | WS_MAXIMIZE) & !WS_MINIMIZE;
    Rect::new(
        area.left + frame.left,
        area.top + frame.top,
        area.right + frame.right,
        area.bottom + frame.bottom,
    )
}

/// Restore the window from minimized or maximized with ShowWindow's
/// `cmd`: the rectangle it then has. One that was maximized when it was
/// minimized is maximized again (`restores_to_max`).
fn restore(cpu: &mut Cpu, hwnd: u32, cmd: u32) -> Rect {
    if restores_to_max(cpu, hwnd, cmd) {
        return maximize(cpu, hwnd);
    }
    let Some(w) = user(cpu).window_mut(hwnd) else {
        return Rect::default();
    };
    w.style &= !(WS_MINIMIZE | WS_MAXIMIZE);
    w.normal
}

/// Whether ShowWindow's `cmd` maximizes the window: it is minimized with
/// RESTORE_MAX, and `cmd` is SW_RESTORE or SW_SHOWNOACTIVATE, which
/// Windows 98 SE restores such a window to maximized with (WM_SYSCOMMAND's
/// SC_RESTORE and a double click on the caption give SW_RESTORE).
/// SW_SHOWNORMAL, SW_SHOWDEFAULT and OpenIcon give it its normal size
/// (fixtures/probe-restore-maximized).
fn restores_to_max(cpu: &mut Cpu, hwnd: u32, cmd: u32) -> bool {
    matches!(cmd, SW_RESTORE | SW_SHOWNOACTIVATE)
        && user(cpu)
            .window(hwnd)
            .is_some_and(|w| w.style & WS_MINIMIZE != 0 && w.flags & RESTORE_MAX != 0)
}

/// WINDOWPLACEMENT's flag for a minimized window that a restore
/// maximizes.
const WPF_RESTORETOMAXIMIZED: u32 = 2;

/// WINDOWPLACEMENT's WPF_SETMINPOSITION: ptMinPosition is to be used.
const WPF_SETMINPOSITION: u32 = 0x1;

/// SetWindowPos's scratch space: the WINDOWPOS, then WM_NCCALCSIZE's
/// NCCALCSIZE_PARAMS (three rectangles and a pointer to the WINDOWPOS).
const P_WINPOS: u32 = 0;
const P_CALC: u32 = 28;
const P_SCRATCH: u32 = 28 + 52;

/// The variables of SetWindowPos's task: the window, its old rectangles
/// and its old style, and whether it was active.
const P_HWND: usize = 0;
const P_OLD: usize = 1;
const P_OLD_CLIENT: usize = 5;
const P_WAS_VISIBLE: usize = 9;
const P_RESTACK_ERASE: usize = P_WAS_VISIBLE + 9;

/// Where Windows 98 puts a window that a 32-bit program asks for at `x`,
/// `y`: it takes their signed low words, so 65531 is -5. Here 8000 is a
/// position, not a request for the default
/// (fixtures/probe-window-position).
fn signed_place(cpu: &Cpu, x: i32, y: i32) -> (i32, i32) {
    let win16 = current_pid(cpu) == cpu.bus.win32.win16.pid;
    if !win16 && crate::win32::version::is_98(cpu) {
        (x as i16 as i32, y as i16 as i32)
    } else {
        (x, y)
    }
}

/// SetWindowPos(hwnd, after, x, y, cx, cy, flags).
pub fn set_window_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, after, x, y, cx, cy, flags] = args else {
        unreachable!()
    };
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if hwnd == DESKTOP {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let (style, rect, client) = (w.style, w.rect, w.client);
    let mut flags = flags & !(SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE);
    let state_changed = flags & SWP_STATECHANGED;
    flags &= !SWP_STATECHANGED;
    let visible = style & WS_VISIBLE != 0;
    // What doesn't change isn't done.
    if visible {
        flags &= !SWP_SHOWWINDOW;
    } else {
        flags &= !SWP_HIDEWINDOW;
    }
    let (cx, cy) = (cx as i32, cy as i32);
    let (cx, cy) = (cx.max(0), cy.max(0));
    // Windows 98 SE doesn't move a minimized top-level window: MoveWindow
    // and SetWindowPos leave it at 3000,3000, where its taskbar button
    // stands for it (fixtures/probe-minimized-move). The built-in Windows
    // shows its caption at the bottom left instead, and leaves it there
    // too. Thrillride moves its minimized window 38 pixels down, as it
    // hides a window's caption and menu above the screen, which put the
    // caption below the screen (#3248). ShowWindow's own moves, as it
    // minimizes or restores the window, carry SWP_STATECHANGED. A window
    // with WS_CHILD and WS_POPUP is a top-level one (`is_child_style`).
    if style & WS_MINIMIZE != 0 && !is_child_style(style) && state_changed == 0 {
        flags |= SWP_NOMOVE;
    }
    // Windows adds no SWP_NOACTIVATE for a child: WM_WINDOWPOSCHANGING
    // gets the caller's flags, and the child gets WM_CHILDACTIVATE unless
    // they hold SWP_NOACTIVATE or SWP_HIDEWINDOW (msg.c's
    // WmShowChildSeq_2 and WmReparentButtonSeq). A top-level window
    // already active in the foreground isn't activated again. Showing
    // a window already active behind it leaves it there (step 3).
    // Hiding it adds nothing: Windows passes the flags as they were
    // (WM_WINDOWPOSCHANGING of Wine's WmHideOverlappedSeq and
    // WmSWP_HideOverlappedSeq).
    if !is_child_style(style) && state.foreground_window() == hwnd && flags & SWP_HIDEWINDOW == 0 {
        flags |= SWP_NOACTIVATE;
    }
    let mut after = after;
    if flags & SWP_NOZORDER == 0
        && after != HWND_TOP
        && after != HWND_BOTTOM
        && after != HWND_TOPMOST
        && after != HWND_NOTOPMOST
    {
        if !state.is_window(after) || state.parent(after) != state.parent(hwnd) {
            if !state.is_window(after) {
                set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
                return Some(FALSE);
            }
            after = HWND_TOP;
        }
        if after == hwnd {
            flags |= SWP_NOZORDER;
        }
    }
    // WM_WINDOWPOSCHANGING sees the signed words even for NOMOVE.
    let (x, y) = signed_place(cpu, x as i32, y as i32);
    let words = [
        hwnd,
        after,
        x as u32,
        y as u32,
        cx as u32,
        cy as u32,
        flags | state_changed,
    ];
    let mut vars = vec![hwnd];
    vars.extend([rect.left, rect.top, rect.right, rect.bottom].map(|v| v as u32));
    vars.extend([client.left, client.top, client.right, client.bottom].map(|v| v as u32));
    vars.push(visible as u32);
    vars.extend(words);
    task::start(cpu, TASK_SET_POS, vars, P_SCRATCH)
}

/// Whether SetWindowPos's `after` leaves `hwnd` where it already is
/// among its siblings, so the call adds SWP_NOZORDER: HWND_TOP for the
/// first sibling, HWND_BOTTOM for the last one that isn't topmost,
/// HWND_TOPMOST for a topmost first sibling, or the sibling that already
/// comes before it (for a top-level window, when both are topmost or
/// neither is). Windows decides this after WM_WINDOWPOSCHANGING, which
/// still gets the caller's flags, so a call that changes nothing ends
/// without WM_WINDOWPOSCHANGED (msg.c's WmSwitchNotMaximizedChild and
/// WmCreateMDIchildVisibleSeq, recorded on Windows; Wine's
/// fixup_swp_flags).
///
/// Wine also adds it for HWND_NOTOPMOST on a window that isn't topmost,
/// and for the sibling before a top-level window whatever their topmost
/// flags. Windows 98 SE doesn't (win32_zorder_tests.rs, recorded there):
/// HWND_NOTOPMOST on such a window still takes the flag from the windows
/// it owns and puts them below the topmost ones, and a top-level window
/// placed after the topmost window just above it becomes topmost.
fn zorder_unchanged(state: &State, hwnd: u32, after: u32, flags: u32) -> bool {
    if flags & SWP_NOZORDER != 0 {
        return false;
    }
    let Some(w) = state.window(hwnd) else {
        return false;
    };
    let topmost = w.ex_style & WS_EX_TOPMOST != 0;
    let siblings: &[u32] = state
        .window(w.parent)
        .map(|p| p.children.as_slice())
        .unwrap_or_default();
    let first = siblings.first() == Some(&hwnd);
    match after {
        HWND_TOP => first,
        HWND_BOTTOM => !topmost && siblings.last() == Some(&hwnd),
        HWND_TOPMOST => topmost && first,
        HWND_NOTOPMOST => false,
        h => {
            // Only top-level windows have a topmost band: a child placed
            // after a sibling keeps its WS_EX_TOPMOST (`set_topmost`).
            let same_band = w.parent != DESKTOP
                || state
                    .window(h)
                    .is_some_and(|a| (a.ex_style & WS_EX_TOPMOST != 0) == topmost);
            h == hwnd
                || (same_band
                    && siblings
                        .iter()
                        .position(|&s| s == h)
                        .and_then(|i| siblings.get(i + 1))
                        == Some(&hwnd))
        }
    }
}

/// Whether SetWindowPos with `flags` puts the window `w` on the screen
/// though its WM_NCCREATE hasn't returned (`CREATING`). On Windows 98 SE a
/// visible child gets its clip region then, and is painted later
/// (fixtures/probe-window-creating). A window that ShowWindow shows there
/// hangs that Windows, and SWP_SHOWWINDOW isn't measured. Here such a
/// window is drawn from then on, as nothing would paint it once it is made.
fn shown_while_created(w: &Window, flags: u32) -> bool {
    w.flags & CREATING != 0
        && (flags & SWP_SHOWWINDOW != 0 || is_child_style(w.style) && w.style & WS_VISIBLE != 0)
}

/// SetWindowPos's steps.
pub fn set_pos_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let hwnd = t.var(P_HWND);
    let winpos = t.scratch + P_WINPOS;
    loop {
        match t.step {
            0 => {
                let words: Vec<u32> = t.vars[P_WAS_VISIBLE + 1..].to_vec();
                t.vars.truncate(P_WAS_VISIBLE + 1);
                write_words(cpu, winpos, &words);
                if words[6] & SWP_NOSENDCHANGING == 0 {
                    // The flags it sees are without SWP_STATECHANGED's
                    // own place in them.
                    return send(cpu, hwnd, WM_WINDOWPOSCHANGING, 0, winpos, 1);
                }
                t.step = 1;
            }
            1 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(FALSE);
                }
                let mut p = read_words(cpu, winpos, 7);
                // The callback may have supplied new unsigned low
                // words. The move and WM_WINDOWPOSCHANGED both use
                // the signed values (fixtures/probe-window-position).
                let (x, y) = signed_place(cpu, p[2] as i32, p[3] as i32);
                (p[2], p[3]) = (x as u32, y as u32);
                // WM_WINDOWPOSCHANGING sees the requested move and
                // size even if they are unchanged. Windows 98 also
                // adds NOREDRAW for a hidden window only afterwards
                // (fixtures/probe-windowpos-flags).
                let old = rect_var(t, P_OLD);
                let (cx, cy) = (p[4] as i32, p[5] as i32);
                if old.width() == cx && old.height() == cy {
                    p[6] |= SWP_NOSIZE;
                }
                if old.left == x && old.top == y {
                    p[6] |= SWP_NOMOVE;
                }
                if t.var(P_WAS_VISIBLE) == 0 && p[6] & SWP_SHOWWINDOW == 0 {
                    p[6] |= SWP_NOREDRAW;
                }
                if zorder_unchanged(user(cpu), hwnd, p[1], p[6]) {
                    p[6] |= SWP_NOZORDER;
                }
                let flags = p[6];
                cpu.bus.guest_write_32(winpos + 24, flags);
                let mut new = old;
                if flags & SWP_NOMOVE == 0 {
                    new = new.offset(x - old.left, y - old.top);
                }
                if flags & SWP_NOSIZE == 0 {
                    new.right = new.left + cx.max(0);
                    new.bottom = new.top + cy.max(0);
                }
                t.vars
                    .extend([new.left, new.top, new.right, new.bottom].map(|v| v as u32));
                if flags & SWP_NOSIZE == 0 || flags & SWP_FRAMECHANGED != 0 {
                    // WM_NCCALCSIZE with the new rectangle, the old one,
                    // the old client area and the WINDOWPOS.
                    // Both client flags are provisional until the
                    // procedure supplies the new client rectangle.
                    cpu.bus
                        .guest_write_32(winpos + 24, flags | SWP_NOCLIENTMOVE | SWP_NOCLIENTSIZE);
                    let calc = t.scratch + P_CALC;
                    let old_client = rect_var(t, P_OLD_CLIENT);
                    let mut bytes = Vec::new();
                    bytes.extend_from_slice(&new.bytes());
                    bytes.extend_from_slice(&old.bytes());
                    bytes.extend_from_slice(&old_client.bytes());
                    bytes.extend_from_slice(&winpos.to_le_bytes());
                    cpu.bus.guest_write_bytes(calc, &bytes);
                    return send(cpu, hwnd, WM_NCCALCSIZE, TRUE, calc, 2);
                }
                // The client area moves with the window.
                let old_client = rect_var(t, P_OLD_CLIENT);
                let client = old_client.offset(new.left - old.left, new.top - old.top);
                t.vars.extend(
                    [client.left, client.top, client.right, client.bottom].map(|v| v as u32),
                );
                t.step = 3;
            }
            2 => {
                let client = Rect::read(cpu, t.scratch + P_CALC);
                t.vars.extend(
                    [client.left, client.top, client.right, client.bottom].map(|v| v as u32),
                );
                t.step = 3;
            }
            3 => {
                // Move the window, change its place among its siblings,
                // show or hide it.
                let p = read_words(cpu, winpos, 7);
                // SWP_NOCLIENTSIZE and SWP_NOCLIENTMOVE say what this call
                // did to the client area (below), whatever the program's
                // WM_WINDOWPOSCHANGING wrote there, as a frame change with
                // both leaves the client area unpainted.
                let mut flags = p[6] & !(SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE);
                if let Some(w) = user(cpu).window_mut(hwnd)
                    && shown_while_created(w, flags)
                {
                    w.flags &= !CREATING;
                }
                let after = p[1];
                let new = rect_var(t, P_WAS_VISIBLE + 1);
                let client = rect_var(t, P_WAS_VISIBLE + 5);
                let old_client = rect_var(t, P_OLD_CLIENT);
                let old_screen = user(cpu).screen_rect(hwnd);
                let was_visible = user(cpu).is_visible(hwnd);
                let state = user(cpu);
                let old_shown = super::paint::shown_region(state, hwnd);
                let under = super::input::under_cursor(state);
                // What siblings above it cover, which a raise shows.
                let restacked = flags & (SWP_NOZORDER | SWP_NOREDRAW) == 0;
                let was_covered = if was_visible && restacked {
                    super::paint::covered(state, hwnd)
                } else {
                    super::paint::Cover {
                        any: Region::new(),
                        opaque: Region::new(),
                    }
                };
                // The transparent siblings above it, which paint over it
                // again if it goes under others (`paint::restacked`).
                let above_before = if restacked {
                    super::paint::transparent_above(state, hwnd)
                } else {
                    Vec::new()
                };
                // The same for its owners and the windows they own, which
                // may move with it, leaving out what it covers: its own
                // move paints that.
                let group_covered: Vec<(u32, super::paint::Cover)> = if restacked {
                    owner_group(state, hwnd)
                        .into_iter()
                        .filter(|&h| h != hwnd && state.is_visible(h))
                        .map(|h| (h, super::paint::covered_but(state, h, hwnd)))
                        .filter(|(_, r)| !r.is_empty())
                        .collect()
                } else {
                    Vec::new()
                };
                // What they show: when they go down with it (HWND_BOTTOM
                // takes its owned windows along), the windows that come
                // above them show the part they cover then.
                let group_shown: Vec<(u32, Region, Vec<u32>)> = if restacked {
                    owner_group(state, hwnd)
                        .into_iter()
                        .filter(|&h| h != hwnd && state.is_visible(h))
                        .map(|h| {
                            let shown = super::paint::shown_region(state, h);
                            (h, shown, super::paint::transparent_above(state, h))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let Some(w) = state.window_mut(hwnd) else {
                    return Next::Done(FALSE);
                };
                w.rect = new;
                w.client = client;
                if w.style & WS_MINIMIZE != 0 {
                    w.flags |= ALL_CAPTION;
                } else {
                    w.flags &= !ALL_CAPTION;
                }
                if w.style & (WS_MINIMIZE | WS_MAXIMIZE) == 0 {
                    w.normal = new;
                }
                if flags & SWP_SHOWWINDOW != 0 {
                    w.style |= WS_VISIBLE;
                }
                if flags & SWP_HIDEWINDOW != 0 {
                    w.style &= !WS_VISIBLE;
                }
                if flags & SWP_NOZORDER == 0 {
                    let left_topmost = set_topmost(state, hwnd, after);
                    // SWP_NOOWNERZORDER leaves the owners where they are,
                    // unless they left the topmost windows with it and
                    // have to leave their band.
                    let owners_move = flags & SWP_NOOWNERZORDER == 0;
                    if owners_move
                        && matches!(after, HWND_TOP | HWND_TOPMOST | HWND_NOTOPMOST)
                        && !left_topmost
                    {
                        raise_owners(state, hwnd);
                    }
                    link(state, hwnd, after);
                    raise_owned(state, hwnd);
                    if owners_move || left_topmost {
                        keep_above_owners(state, hwnd, left_topmost);
                    }
                }
                if client.width() == old_client.width() && client.height() == old_client.height() {
                    flags |= SWP_NOCLIENTSIZE;
                }
                let client_moved = client.left != old_client.left || client.top != old_client.top;
                if !client_moved {
                    flags |= SWP_NOCLIENTMOVE;
                }
                super::paint::tree_changed(cpu);
                // What it uncovered and what it shows now need painting.
                let now_visible = user(cpu).is_visible(hwnd);
                let mut restack_erase = Vec::new();
                if flags & SWP_NOREDRAW == 0 || flags & (SWP_SHOWWINDOW | SWP_HIDEWINDOW) != 0 {
                    restack_erase.extend(super::paint::moved(
                        cpu,
                        hwnd,
                        old_screen,
                        &old_shown,
                        was_visible,
                        now_visible,
                        flags,
                    ));
                }
                // Moved or shown, it is painted whole; raised in place,
                // where the windows above it were.
                if now_visible
                    && flags & SWP_NOREDRAW == 0
                    && !was_covered.is_empty()
                    && user(cpu).screen_rect(hwnd) == old_screen
                {
                    for h in super::paint::raised(cpu, hwnd, &was_covered) {
                        if !restack_erase.contains(&h) {
                            restack_erase.push(h);
                        }
                    }
                }
                if !restack_erase.is_empty()
                    && was_visible
                    && now_visible
                    && user(cpu).screen_rect(hwnd) == old_screen
                    && flags
                        & (SWP_NOZORDER
                            | SWP_NOREDRAW
                            | SWP_DEFERERASE
                            | SWP_HIDEWINDOW
                            | SWP_SHOWWINDOW
                            | SWP_FRAMECHANGED)
                        == 0
                {
                    t.vars.extend(restack_erase);
                }
                // Restacked in place, the transparent windows it went
                // under paint over it; `paint::moved` saw to a move or a
                // show.
                if was_visible
                    && now_visible
                    && restacked
                    && user(cpu).screen_rect(hwnd) == old_screen
                {
                    super::paint::restacked(cpu, hwnd, &above_before);
                }
                for (h, before) in group_covered {
                    if user(cpu).is_visible(h) {
                        super::paint::raised_but(cpu, h, &before, hwnd);
                    }
                }
                for (h, before, above_before) in group_shown {
                    if user(cpu).is_visible(h) {
                        super::paint::lowered(cpu, h, &before, &above_before);
                    }
                }
                if flags & SWP_HIDEWINDOW != 0 {
                    super::input::hidden_in_front(user(cpu), hwnd);
                }
                // The window under the cursor gets a move if the window
                // moved, resized, showed or hid (`input::window_moved`
                // says which changes count). After paint::moved, which
                // puts the desktop on the screen as a program's first
                // window shows (`under` is 0 then, as nothing was under
                // the cursor). A window hidden keeps the capture, and gets
                // the move and the button's release that follow: Dare to
                // Dream's buttons are pictures that hide themselves as
                // they are pressed (fixtures/probe-capture-hidden).
                // Its place counts as changed if its place on the screen
                // or its client area's did, not because the flags asked
                // for a move: a WM_WINDOWPOSCHANGING that keeps the window
                // where it is gives no move, which a program answering
                // the move by moving the window again would otherwise get
                // forever.
                let changed = user(cpu).screen_rect(hwnd) != old_screen
                    || client_moved
                    || was_visible != now_visible;
                super::input::window_moved(cpu, hwnd, under, changed);
                cpu.bus.guest_write_32(winpos + 24, flags);
                // Activate it. A window hidden here stays active: Windows
                // activates another in ShowWindow(SW_HIDE), EndDialog and
                // DestroyWindow, not here (Wine's test_SetActiveWindow and
                // msg.c's test_messages check it, on Windows 9x too).
                let child = user(cpu)
                    .window(hwnd)
                    .is_some_and(|w| is_child_style(w.style));
                // Windows 98 SE leaves the foreground alone when
                // showing a window already active behind it, even
                // when the process received the last key (the hidden
                // parent of fixtures/probe-ddraw-launcher).
                let showing_active = !was_visible && now_visible && user(cpu).is_active(hwnd);
                if showing_active {
                    super::input::shown_in_front_again(user(cpu), hwnd);
                }
                if flags & (SWP_NOACTIVATE | SWP_HIDEWINDOW) == 0 && !child && !showing_active {
                    // A second thread of the program in front activates an
                    // unowned window it shows behind it once it has ended
                    // a message box for another thread's window
                    // (`shown_behind`). Its other activations here, a move
                    // or a raise of a window already shown, which the probe
                    // didn't cover, go through SetForegroundWindow.
                    let shown = !was_visible && now_visible;
                    // A show or a raise, whose SWP_SHOWWINDOW is gone here if
                    // the window showed already. The probe has a raise to the
                    // top with that flag, and no move, new frame or raise
                    // without it (fixtures/probe-second-window).
                    let in_place = flags & (SWP_NOMOVE | SWP_NOSIZE) == SWP_NOMOVE | SWP_NOSIZE;
                    if shown || now_visible && in_place {
                        super::input::showing_in_front(cpu, hwnd);
                    }
                    let call = if shown && super::input::shown_behind(cpu, hwnd) {
                        "SetActiveWindow"
                    } else {
                        "SetForegroundWindow"
                    };
                    return Next::call(address_of(cpu, call), &[hwnd], 4);
                }
                // A child gets WM_CHILDACTIVATE instead, whether this
                // shows it or only moves it or brings it to the top, as
                // BringWindowToTop does (msg.c's WmReparentButtonSeq,
                // recorded on Windows, has it for a SWP_NOSIZE move). An
                // MDI child activates itself there (DefMDIChildProc):
                // MFC's CMDIChildWnd shows a new child while its frame is
                // still hidden, which ShowWindow leaves at WS_VISIBLE, and
                // then brings it to the top, which makes it the active
                // one that WM_MDIGETACTIVE returns.
                if child && flags & (SWP_NOACTIVATE | SWP_HIDEWINDOW) == 0 {
                    return send(cpu, hwnd, WM_CHILDACTIVATE, 0, 0, 4);
                }
                t.step = 4;
            }
            4 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(TRUE);
                }
                // A child window hidden has its parent erase now what it
                // uncovered (WM_ERASEBKGND before WM_WINDOWPOSCHANGED, as
                // in the sequence Wine's msg.c recorded from Windows for
                // ShowWindow(SW_HIDE) of a child), unless SWP_DEFERERASE
                // says not to. The parent's WM_PAINT that comes later has
                // nothing left to erase, so a page shown in the place of
                // the one hidden, as a tab control's pages are, keeps what
                // it drew. Only the parent erases: the siblings wait for
                // their BeginPaint. A child's move, resize or frame change
                // erases nothing here: Windows sends no WM_NCPAINT or
                // WM_ERASEBKGND within SetWindowPos then (msg.c's
                // SetScrollRange sequence on a child, updown.c's buddy
                // resized), and Windows 98 keeps a pending frame through a
                // resize. A top-level window's erase is step 7's.
                let flags = cpu.bus.guest_read_32(winpos + 24);
                t.step = 7;
                let parent = user(cpu).parent(hwnd);
                if flags & SWP_HIDEWINDOW != 0
                    && flags & SWP_DEFERERASE == 0
                    && parent != 0
                    && parent != DESKTOP
                {
                    let erase = super::paint::RDW_ERASENOW | super::paint::RDW_NOCHILDREN;
                    return Next::call(address_of(cpu, "RedrawWindow"), &[parent, 0, 0, erase], 7);
                }
            }
            7 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(TRUE);
                }
                // A top-level window shown is erased now (WM_NCPAINT,
                // WM_ERASEBKGND), after its activation and before
                // WM_WINDOWPOSCHANGED and its WM_PAINT, unless
                // SWP_DEFERERASE says not to: a program that draws with
                // GetDC in WM_PAINT keeps what it drew, as on Windows. A
                // child window shown has its parent erased then, if it was
                // invalidated, and after it the child itself if the parent
                // has WS_CLIPCHILDREN, with the siblings it was shown over:
                // on Windows 98 SE, ShowWindow of a child of such a parent,
                // WM_MDIRESTORE of a hidden MDI child and CreateWindow of a
                // visible child send it WM_NCPAINT and WM_ERASEBKGND before
                // they return
                // (fixtures/probe-setredraw-children). Visual Basic 3
                // sends its MDI client WM_SETREDRAW FALSE after it showed a
                // form, which validates the form before its WM_PAINT, so
                // the erase is all the form gets (Mordor, #3901).
                //
                // At each level, the children of a window without
                // WS_CLIPCHILDREN wait for their BeginPaint
                // (fixtures/probe-shown-child-erase). The Tower II's
                // settings dialog has none and fills its client area in
                // WM_PAINT, after it showed its page. The page draws its
                // controls in WM_ERASEBKGND, which came too early here and
                // left the page empty.
                let flags = cpu.bus.guest_read_32(winpos + 24);
                let child = user(cpu)
                    .window(hwnd)
                    .is_some_and(|w| is_child_style(w.style));
                if flags & SWP_SHOWWINDOW != 0
                    && flags & SWP_DEFERERASE == 0
                    && user(cpu).is_visible(hwnd)
                {
                    if child {
                        let parent = user(cpu).parent(hwnd);
                        let clips = super::paint::clips_children(user(cpu), parent);
                        let pending = user(cpu)
                            .window(parent)
                            .is_some_and(|w| w.paint & super::paint::PAINT_ERASE != 0);
                        if pending && parent != DESKTOP {
                            let erase =
                                super::paint::RDW_ERASENOW | super::paint::RDW_CLIPPED_CHILDREN;
                            return Next::call(
                                address_of(cpu, "RedrawWindow"),
                                &[parent, 0, 0, erase],
                                5,
                            );
                        }
                        t.step = if clips { 8 } else { 5 };
                        continue;
                    }
                    let erase = super::paint::RDW_ERASENOW | super::paint::RDW_CLIPPED_CHILDREN;
                    return Next::call(address_of(cpu, "RedrawWindow"), &[hwnd, 0, 0, erase], 5);
                }
                // A top-level window whose frame changed and which stayed
                // where it was, its client area too, has its frame painted
                // now, and nothing is left for a WM_PAINT: none follows on
                // Windows (msg.c's WmDrawMenuBarSeq and
                // WmSWP_FrameChanged_clip). DrawMenuBar is such a change:
                // Galapagos calls it in every WM_PAINT, and a frame left
                // for later gave it another WM_PAINT each time, so its
                // queue was never empty and its dialogs never showed
                // (#2682). A child window waits for its BeginPaint
                // (WmSetScrollRangeHVSeq has no WM_NCPAINT for one), and
                // SWP_NOREDRAW paints nothing. The children erase now too
                // where the window clips them out, as RedrawWindow does
                // without RDW_ALLCHILDREN or RDW_NOCHILDREN
                // (WmSWP_FrameChanged_clip and _noclip).
                let old = rect_var(t, P_OLD);
                let new = rect_var(t, P_WAS_VISIBLE + 1);
                let was_visible = t.var(P_WAS_VISIBLE) != 0;
                if frame_changed_in_place(flags, was_visible, old, new)
                    && flags & (SWP_DEFERERASE | SWP_SHOWWINDOW | SWP_NOREDRAW) == 0
                    && !child
                    && user(cpu).is_visible(hwnd)
                {
                    let clips = user(cpu)
                        .window(hwnd)
                        .is_some_and(|w| w.style & WS_CLIPCHILDREN != 0);
                    let mut erase = super::paint::RDW_ERASENOW;
                    if !clips {
                        erase |= super::paint::RDW_NOCHILDREN;
                    }
                    return Next::call(address_of(cpu, "RedrawWindow"), &[hwnd, 0, 0, erase], 5);
                }
                // Any other change to a visible top-level window erases
                // now what it has to erase: an update region invalidated
                // with an erase before the call, or the part a larger size
                // uncovered (WM_NCPAINT, WM_ERASEBKGND before
                // WM_WINDOWPOSCHANGED). Windows 98 SE does so for
                // DirectDraw's SetWindowPos calls, z-order only ones
                // included, and not for one that changes nothing
                // (tests/win32/data/win98-ddraw-erase-order.c). An update
                // without an erase, a frame invalidated alone included,
                // waits for WM_PAINT as before: the probe recorded only
                // windows with an erase pending. Prince of Persia 3D
                // ignores the erases that come while it changes screens,
                // and from the first one on all later ones too; one left
                // for its WM_PAINT went to its back buffer (#3321).
                // A child window restacked in place erases synchronously
                // only the windows this restack invalidated (step 3): the
                // parent alone when it lacks WS_CLIPCHILDREN, or only the
                // invalidated child subtrees when the parent has
                // WS_CLIPCHILDREN (fixtures/probe-child-zorder,
                // C3/C3b/C5/C5b/C3p/C3bp/C10-C14). No-op restacks,
                // SWP_FRAMECHANGED, and pre-existing dirty windows are
                // left alone.
                let parent = user(cpu).parent(hwnd);
                let has_parent = !matches!(parent, 0 | DESKTOP);
                if t.vars.len() > P_RESTACK_ERASE && flags & (SWP_DEFERERASE | SWP_NOREDRAW) == 0 {
                    let clips = user(cpu)
                        .window(parent)
                        .is_some_and(|p| p.style & WS_CLIPCHILDREN != 0);
                    if !clips {
                        t.vars.truncate(P_RESTACK_ERASE);
                        if user(cpu)
                            .window(parent)
                            .is_some_and(|p| p.paint & super::paint::PAINT_ERASE != 0)
                        {
                            let erase = super::paint::RDW_ERASENOW | super::paint::RDW_NOCHILDREN;
                            return Next::call(
                                address_of(cpu, "RedrawWindow"),
                                &[parent, 0, 0, erase],
                                5,
                            );
                        }
                    } else {
                        t.step = 9;
                        continue;
                    }
                }
                let erase_pending = user(cpu)
                    .window(hwnd)
                    .is_some_and(|w| w.paint & super::paint::PAINT_ERASE != 0);
                if erase_pending
                    && changes_something(flags)
                    && flags & (SWP_DEFERERASE | SWP_NOREDRAW) == 0
                    && !child
                    && !has_parent
                    && user(cpu).is_visible(hwnd)
                {
                    let erase = super::paint::RDW_ERASENOW | super::paint::RDW_NOCHILDREN;
                    return Next::call(address_of(cpu, "RedrawWindow"), &[hwnd, 0, 0, erase], 5);
                }
                t.step = 5;
            }
            9 => {
                // Erase each child subtree invalidated by an in-place
                // child restack under a WS_CLIPCHILDREN parent, leaving
                // the parent and unrelated siblings untouched.
                while t.vars.len() > P_RESTACK_ERASE {
                    let target = t.vars.remove(P_RESTACK_ERASE);
                    let state = user(cpu);
                    if state.is_window(target)
                        && pre_order(state, target).into_iter().any(|h| {
                            state.window(h).is_some_and(|w| {
                                w.paint & (super::paint::PAINT_ERASE | super::paint::PAINT_FRAME)
                                    != 0
                            })
                        })
                    {
                        // An affected child erases now. Its descendants
                        // wait for BeginPaint at each parent that does
                        // not clip its children, as on Windows 98 SE
                        // (probe-child-zorder's Win16 restack cases).
                        let erase =
                            super::paint::RDW_ERASENOW | super::paint::RDW_CLIPPED_CHILDREN;
                        return Next::call(
                            address_of(cpu, "RedrawWindow"),
                            &[target, 0, 0, erase],
                            9,
                        );
                    }
                }
                t.step = 5;
            }
            8 => {
                // The child window shown is erased alone, and its children
                // too if it has WS_CLIPCHILDREN.
                t.step = 5;
                if user(cpu).is_visible(hwnd) {
                    let erase = super::paint::RDW_ERASENOW | super::paint::RDW_CLIPPED_CHILDREN;
                    return Next::call(address_of(cpu, "RedrawWindow"), &[hwnd, 0, 0, erase], 5);
                }
            }
            5 => {
                if !user(cpu).is_window(hwnd) {
                    return Next::Done(TRUE);
                }
                let flags = cpu.bus.guest_read_32(winpos + 24);
                // SWP_NOSENDCHANGING leaves out WM_WINDOWPOSCHANGING
                // only: WM_WINDOWPOSCHANGED still comes. Its WINDOWPOS
                // holds the place and size this call gave the window,
                // relative to its parent, whatever the flags kept from
                // changing (Wine's win.c checks the place on Windows).
                // That is the call's own rectangle, as in Wine's
                // set_window_pos and ReactOS's co_WinPosSetWindowPos, so
                // a SetWindowPos that the window's WM_ACTIVATE made on
                // the way doesn't change what this message says. Myth
                // II's window thread learns that its window is active
                // only from this message, after its main thread resizes
                // the window with that flag.
                if changes_something(flags) {
                    let r = rect_var(t, P_WAS_VISIBLE + 1);
                    let place = [r.left, r.top, r.width(), r.height()];
                    write_words(cpu, winpos + 8, &place.map(|v| v as u32));
                    return send(cpu, hwnd, WM_WINDOWPOSCHANGED, 0, winpos, 6);
                }
                return Next::Done(TRUE);
            }
            _ => return Next::Done(TRUE),
        }
    }
}

/// Whether the SetWindowPos whose WINDOWPOS has `flags` (with
/// SWP_NOCLIENTSIZE and SWP_NOCLIENTMOVE as it set them) changed the
/// window: its place, size, z-order, frame, or whether it shows.
fn changes_something(flags: u32) -> bool {
    const AGG: u32 = SWP_NOSIZE
        | SWP_NOMOVE
        | SWP_NOZORDER
        | SWP_SHOWWINDOW
        | SWP_HIDEWINDOW
        | SWP_FRAMECHANGED
        | SWP_NOCLIENTSIZE
        | SWP_NOCLIENTMOVE;
    let nothing = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE;
    flags & AGG != nothing
}

/// Whether SetWindowPos changed the frame of a window that was visible
/// and left the window and its client area where they were: `flags` as
/// SetWindowPos set SWP_NOCLIENTSIZE and SWP_NOCLIENTMOVE in them, `old`
/// and `new` the window's rectangle before and after. Only its frame is
/// painted again then, and on Windows no WM_PAINT follows (msg.c's
/// WmDrawMenuBarSeq and WmSWP_FrameChanged_clip).
pub fn frame_changed_in_place(flags: u32, was_visible: bool, old: Rect, new: Rect) -> bool {
    let in_place = SWP_FRAMECHANGED | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE;
    was_visible && old == new && flags & in_place == in_place
}

fn rect_var(t: &Task, at: usize) -> Rect {
    Rect::new(
        t.var(at) as i32,
        t.var(at + 1) as i32,
        t.var(at + 2) as i32,
        t.var(at + 3) as i32,
    )
}

/// MoveWindow(hwnd, x, y, width, height, repaint).
pub fn move_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    if args[5] == 0 {
        flags |= SWP_NOREDRAW;
    }
    set_window_pos(
        cpu,
        &[args[0], 0, args[1], args[2], args[3], args[4], flags],
    )
}

/// The window `hwnd`, or the last error set for a bad handle.
fn get(cpu: &mut Cpu, hwnd: u32) -> Option<&Window> {
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return None;
    }
    user(cpu).window(hwnd)
}

pub fn is_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(user(cpu).is_window(args[0]) as u32)
}

pub fn is_window_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(user(cpu).is_visible(args[0]) as u32)
}

pub fn is_window_enabled(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(get(cpu, args[0]).is_some_and(|w| w.style & WS_DISABLED == 0) as u32)
}

/// EnableWindow(hwnd, enable): whether it was disabled. A window that is
/// disabled gets WM_CANCELMODE, whose DefWindowProc answer releases the
/// capture if the window has it, loses the focus if it has it, and gets
/// WM_ENABLE, as on Windows 98 SE (#2142, and the WM_CANCELMODE before
/// WM_ENABLE in fixtures/probe-savebits-static). A window disabled
/// while a window inside it has the focus leaves the focus there:
/// Windows 98 SE sends a dialog disabled by a message box its WM_ENABLE
/// and WM_ACTIVATE with the focus still on the button that had it, which
/// the dialog saves and gives back as the box closes
/// (fixtures/probe-savebits-static). Disabling a window that is disabled
/// already does the same without WM_ENABLE (fixtures/probe-propsheet-close,
/// cases 9 and 38, and S12).
pub fn enable_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, enable) = (args[0], args[1] != 0);
    let Some(w) = get(cpu, hwnd) else {
        return Some(FALSE);
    };
    let was_disabled = w.style & WS_DISABLED != 0;
    // Windows 98 SE returns 8 for an already disabled window,
    // even on a repeated disable (fixtures/probe-mfc42-controls).
    // Keep the existing TRUE on editions we did not measure.
    let previous = if !was_disabled {
        0
    } else if super::super::version::current(cpu) == crate::config::WindowsVersion::Win98Se {
        8
    } else {
        1
    };
    if enable && !was_disabled {
        return Some(previous);
    }
    let focus = super::input::focus(cpu);
    let state = user(cpu);
    if let Some(w) = state.window_mut(hwnd) {
        if enable {
            w.style &= !WS_DISABLED;
        } else {
            w.style |= WS_DISABLED;
        }
    }
    // WM_CANCELMODE, then the focus goes nowhere, then WM_ENABLE.
    let unfocus = (!enable && focus == hwnd) as u32;
    let unchanged = (enable != was_disabled) as u32;
    let vars = vec![
        MISC_ENABLE,
        hwnd,
        enable as u32,
        previous,
        unfocus,
        unchanged,
    ];
    task::start(cpu, TASK_MISC, vars, 0)
}

/// The small tasks of this module, by their first variable.
const MISC_ENABLE: u32 = 0;
const MISC_SET_TEXT: u32 = 1;
const MISC_SET_PARENT: u32 = 2;
const MISC_CLOSE: u32 = 3;
const MISC_SET_LONG: u32 = 4;
const MISC_PLACEMENT: u32 = 5;

/// The small tasks' steps.
pub fn misc_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        MISC_ENABLE => {
            let hwnd = t.var(1);
            match t.step {
                0 if t.var(2) == 0 => send(cpu, hwnd, WM_CANCELMODE, 0, 0, 1),
                0 | 1 if t.var(4) != 0 => Next::call(address_of(cpu, "SetFocus"), &[0], 2),
                0..=2 if t.var(5) == 0 => send(cpu, hwnd, WM_ENABLE, t.var(2), 0, 3),
                _ => Next::Done(t.var(3)),
            }
        }
        MISC_SET_TEXT => match t.step {
            // SetWindowTextA: WM_SETTEXT.
            0 => send(cpu, t.var(1), WM_SETTEXT, 0, t.var(2), 1),
            _ => Next::Done(value),
        },
        MISC_SET_PARENT => set_parent_step(cpu, t, value),
        MISC_CLOSE => match t.step {
            0 => send(cpu, t.var(1), WM_SYSCOMMAND, SC_MINIMIZE, 0, 1),
            _ => Next::Done(TRUE),
        },
        MISC_SET_LONG => match t.step {
            // SetWindowLongA of the style: WM_STYLECHANGING, the change,
            // WM_STYLECHANGED. The STYLESTRUCT is in the scratch space.
            0 => {
                let (hwnd, which) = (t.var(1), t.var(2));
                let ss = t.scratch;
                write_words(cpu, ss, &[t.var(3), t.var(4)]);
                send(cpu, hwnd, WM_STYLECHANGING, which, ss, 1)
            }
            1 => {
                let (hwnd, which) = (t.var(1), t.var(2));
                let ss = t.scratch;
                let new = cpu.bus.guest_read_32(ss + 4);
                let state = user(cpu);
                let Some(w) = state.window_mut(hwnd) else {
                    return Next::Done(0);
                };
                if which as i32 == GWL_STYLE {
                    // WS_VISIBLE changes the window's state without
                    // painting it.
                    w.style = new;
                } else {
                    w.ex_style = new;
                }
                super::paint::tree_changed(cpu);
                send(cpu, hwnd, WM_STYLECHANGED, which, ss, 2)
            }
            _ => Next::Done(t.var(3)),
        },
        MISC_PLACEMENT => match t.step {
            // A window that isn't minimized or maximized (variable 8) goes
            // to its place first, whatever the show command: Windows 98 SE
            // moves a hidden one too. So does a minimized child given a
            // ptMinPosition.
            0 if t.var(8) != 0 => {
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let [l, top, r, b] = [4, 5, 6, 7].map(|i| t.var(i));
                let (w, h) = (r.wrapping_sub(l), b.wrapping_sub(top));
                let args = [t.var(1), 0, l, top, w, h, flags];
                Next::call(address_of(cpu, "SetWindowPos"), &args, 2)
            }
            // ShowWindow returns to step 1, as in the states older builds
            // saved.
            0 | 2 => {
                let (hwnd, cmd) = (t.var(1), t.var(2));
                Next::call(address_of(cpu, "ShowWindow"), &[hwnd, cmd], 1)
            }
            _ => {
                let (hwnd, flags) = (t.var(1), t.var(3));
                // A state an older rust-dos saved within ShowWindow has no
                // variable 8: the window hasn't been to its place, and
                // gets it here for when it is restored.
                let older = t.vars.len() <= 8;
                let [l, top, r, b] = [4, 5, 6, 7].map(|i| t.var(i) as i32);
                // The flags say whether SW_RESTORE maximizes a window
                // that the call leaves minimized. In another state Windows
                // 98 SE doesn't keep WPF_RESTORETOMAXIMIZED.
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    if older && w.style & (WS_MINIMIZE | WS_MAXIMIZE) != 0 {
                        w.normal = Rect::new(l, top, r, b);
                    }
                    if w.style & WS_MINIMIZE != 0 && flags & WPF_RESTORETOMAXIMIZED != 0 {
                        w.flags |= RESTORE_MAX;
                    } else {
                        w.flags &= !RESTORE_MAX;
                    }
                }
                Next::Done(TRUE)
            }
        },
        _ => Next::Done(0),
    }
}

/// IsChild(parent, hwnd).
pub fn is_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(user(cpu).is_descendant(args[0], args[1]) as u32)
}

/// IsIconic(hwnd). It reads the window's style, which only a call or a
/// message changes, so an idle proof goes through it (#1306): Biosys
/// asks it in every pass of the loop it waits in.
pub fn is_iconic(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    Some(
        user(cpu)
            .window(args[0])
            .is_some_and(|w| w.style & WS_MINIMIZE != 0) as u32,
    )
}

pub fn is_zoomed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        user(cpu)
            .window(args[0])
            .is_some_and(|w| w.style & WS_MAXIMIZE != 0) as u32,
    )
}

/// GetParent: a child's parent, a popup's owner, or 0. It reads the
/// window list, which only a call or a message changes, so an idle proof
/// goes through it: Metal Marines asks it three times in every pass of
/// the PeekMessage loop it waits in.
pub fn get_parent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    Some(parent_of(user(cpu), args[0]))
}

/// GetParent's answer: a popup's owner (even if it is a child too), a
/// child's parent, nothing for an overlapped window.
pub fn parent_of(state: &State, hwnd: u32) -> u32 {
    let Some(w) = state.window(hwnd) else {
        return 0;
    };
    if w.style & WS_POPUP != 0 {
        w.owner
    } else if is_child_style(w.style) {
        w.parent
    } else {
        0
    }
}

/// GWL_HWNDPARENT: a window's parent, or the owner of one whose parent
/// is the desktop, whatever its style says.
pub fn hwnd_parent_of(w: &Window) -> u32 {
    if w.parent == DESKTOP || w.parent == 0 {
        w.owner
    } else {
        w.parent
    }
}

/// GetAncestor(hwnd, GA_PARENT, GA_ROOT or GA_ROOTOWNER).
pub fn get_ancestor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, kind) = (args[0], args[1]);
    let state = user(cpu);
    if !state.is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    if hwnd == DESKTOP {
        return Some(0);
    }
    Some(match kind {
        1 => state.parent(hwnd),
        2 => {
            let mut h = hwnd;
            while state.parent(h) != DESKTOP && state.parent(h) != 0 {
                h = state.parent(h);
            }
            h
        }
        3 => {
            // Up GetParent's chain as far as it goes.
            let mut h = hwnd;
            loop {
                let parent = parent_of(state, h);
                if parent == 0 || parent == h {
                    break h;
                }
                h = parent;
            }
        }
        _ => 0,
    })
}

/// SetParent(hwnd, parent): the old parent. The window is hidden while it
/// moves, as Windows does, and keeps its place relative to its new
/// parent's client area.
pub fn set_parent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, parent) = (args[0], args[1]);
    let state = user(cpu);
    if !state.is_window(hwnd) || hwnd == DESKTOP {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    let parent = if parent == 0 { DESKTOP } else { parent };
    if !state.is_window(parent) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    if parent == hwnd || state.is_descendant(hwnd, parent) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let old = state.parent(hwnd);
    let visible = state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_VISIBLE != 0);
    task::start(
        cpu,
        TASK_MISC,
        vec![MISC_SET_PARENT, hwnd, parent, old, visible as u32],
        0,
    )
}

pub(super) fn set_parent_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let (hwnd, parent, old, visible) = (t.var(1), t.var(2), t.var(3), t.var(4) != 0);
    match t.step {
        0 if visible => Next::call(address_of(cpu, "ShowWindow"), &[hwnd, SW_HIDE], 1),
        0 | 1 => {
            let state = user(cpu);
            super::input::part_owner(state, hwnd);
            unlink(state, hwnd);
            if let Some(w) = state.window_mut(hwnd) {
                w.parent = parent;
                if parent == DESKTOP && !is_child_style(w.style) {
                    w.owner = 0;
                }
            }
            let child = state.window(hwnd).is_some_and(|w| is_child_style(w.style));
            link(state, hwnd, HWND_TOP);
            super::paint::tree_changed(cpu);
            if child {
                super::input::join_owner(cpu, hwnd);
            }
            // It keeps its position relative to its new parent, at the
            // top of the z-order, and shows again if it showed.
            let flags = SWP_NOSIZE | SWP_NOMOVE | if visible { SWP_SHOWWINDOW } else { 0 };
            Next::call(
                address_of(cpu, "SetWindowPos"),
                &[hwnd, HWND_TOP, 0, 0, 0, 0, flags],
                2,
            )
        }
        _ => Next::Done(if old == DESKTOP { DESKTOP } else { old }),
    }
}

/// GetWindow(hwnd, relation).
pub fn get_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rel) = (args[0], args[1]);
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    let siblings = state
        .window(w.parent)
        .map(|p| p.children.clone())
        .unwrap_or_default();
    let at = siblings.iter().position(|&h| h == hwnd);
    Some(match rel {
        GW_HWNDFIRST => {
            if hwnd == DESKTOP {
                0
            } else {
                siblings.first().copied().unwrap_or(0)
            }
        }
        GW_HWNDLAST => {
            if hwnd == DESKTOP {
                0
            } else {
                siblings.last().copied().unwrap_or(0)
            }
        }
        GW_HWNDNEXT => at.and_then(|i| siblings.get(i + 1)).copied().unwrap_or(0),
        GW_HWNDPREV => at
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| siblings.get(i))
            .copied()
            .unwrap_or(0),
        GW_OWNER => w.owner,
        GW_CHILD => w.children.first().copied().unwrap_or(0),
        GW_ENABLEDPOPUP => 0,
        _ => {
            set_error(cpu, super::ERROR_INVALID_FLAGS);
            0
        }
    })
}

pub fn get_top_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = if args[0] == 0 { DESKTOP } else { args[0] };
    let Some(w) = get(cpu, hwnd) else {
        return Some(0);
    };
    Some(w.children.first().copied().unwrap_or(0))
}

pub fn get_desktop_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::init(cpu);
    Some(DESKTOP)
}

/// The offsets of DWL_ values in a dialog's extra bytes.
pub const DWL_MSGRESULT: i32 = 0;
pub const DWL_DLGPROC: i32 = 4;
pub const DWL_USER: i32 = 8;

/// GetWindowLongA(hwnd, index).
pub fn get_window_long(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // It only reads the window (an index it doesn't know sets the last
    // error, which a proof allows), so an idle proof goes through it, as
    // through IsIconic.
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let (hwnd, index) = (args[0], args[1] as i32);
    let Some(w) = get(cpu, hwnd) else {
        return Some(0);
    };
    let value = match index {
        GWL_WNDPROC => w.proc,
        GWL_HINSTANCE => w.instance,
        GWL_HWNDPARENT => hwnd_parent_of(w),
        GWL_ID => w.id,
        GWL_STYLE => w.style,
        GWL_EXSTYLE => w.ex_style,
        GWL_USERDATA => w.user_data,
        i if i >= 0 && (i as usize + 4) <= w.extra.len() => {
            let i = i as usize;
            u32::from_le_bytes(w.extra[i..i + 4].try_into().unwrap())
        }
        _ => {
            set_error(cpu, ERROR_INVALID_INDEX);
            return Some(0);
        }
    };
    Some(value)
}

/// GetWindowWord(hwnd, index): the extra bytes, or GWL_ID and
/// GWL_HINSTANCE as words.
pub fn get_window_word(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Only a read of the window, as GetWindowLongA.
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let (hwnd, index) = (args[0], args[1] as i32);
    let Some(w) = get(cpu, hwnd) else {
        return Some(0);
    };
    let value = match index {
        GWL_ID => w.id & 0xFFFF,
        GWL_HINSTANCE => w.instance & 0xFFFF,
        GWL_HWNDPARENT => hwnd_parent_of(w),
        i if i >= 0 && (i as usize + 2) <= w.extra.len() => {
            let i = i as usize;
            u16::from_le_bytes(w.extra[i..i + 2].try_into().unwrap()) as u32
        }
        _ => {
            set_error(cpu, ERROR_INVALID_INDEX);
            return Some(0);
        }
    };
    Some(value)
}

/// SetWindowLongA(hwnd, index, value): the old value. The style goes
/// through WM_STYLECHANGING and WM_STYLECHANGED.
pub fn set_window_long(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, index, value) = (args[0], args[1] as i32, args[2]);
    let Some(w) = get(cpu, hwnd).cloned() else {
        return Some(0);
    };
    // The desktop is the system's, and another process's procedure stays.
    if hwnd == DESKTOP || (w.pid != current_pid(cpu) && index == GWL_WNDPROC) {
        set_error(cpu, 5);
        return Some(0);
    }
    if index == GWL_WNDPROC && value == 0 {
        // Windows 95 keeps the procedure, and says nothing.
        return Some(0);
    }
    let old = match index {
        GWL_STYLE | GWL_EXSTYLE => {
            let old = if index == GWL_STYLE {
                w.style
            } else {
                w.ex_style
            };
            let mut new = value;
            if index == GWL_EXSTYLE {
                // WS_EX_WINDOWEDGE follows the frame.
                let style = w.style;
                new = if is_child_style(style) {
                    fix_ex_style(style, value)
                } else {
                    fix_styles(style, value).1
                };
            }
            return task::start(
                cpu,
                TASK_MISC,
                vec![MISC_SET_LONG, hwnd, index as u32, old, new],
                8,
            );
        }
        GWL_WNDPROC => {
            let w = user(cpu).window_mut(hwnd).unwrap();
            std::mem::replace(&mut w.proc, value)
        }
        GWL_HINSTANCE => {
            let w = user(cpu).window_mut(hwnd).unwrap();
            std::mem::replace(&mut w.instance, value)
        }
        GWL_HWNDPARENT => {
            // The owner of a window on the desktop, else the parent.
            let w = user(cpu).window_mut(hwnd).unwrap();
            if w.parent != DESKTOP && w.parent != 0 {
                return set_parent(cpu, &[hwnd, value]);
            }
            super::input::part_owner(user(cpu), hwnd);
            let w = user(cpu).window_mut(hwnd).unwrap();
            let old = std::mem::replace(&mut w.owner, value);
            super::input::join_owner(cpu, hwnd);
            old
        }
        GWL_ID => {
            let w = user(cpu).window_mut(hwnd).unwrap();
            std::mem::replace(&mut w.id, value)
        }
        GWL_USERDATA => {
            let w = user(cpu).window_mut(hwnd).unwrap();
            std::mem::replace(&mut w.user_data, value)
        }
        i if i >= 0 && (i as usize + 4) <= w.extra.len() => {
            let w = user(cpu).window_mut(hwnd).unwrap();
            let i = i as usize;
            let old = u32::from_le_bytes(w.extra[i..i + 4].try_into().unwrap());
            w.extra[i..i + 4].copy_from_slice(&value.to_le_bytes());
            old
        }
        _ => {
            set_error(cpu, ERROR_INVALID_INDEX);
            return Some(0);
        }
    };
    Some(old)
}

/// SetWindowWord(hwnd, index, value): the extra bytes, or the id.
pub fn set_window_word(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, index, value) = (args[0], args[1] as i32, args[2] & 0xFFFF);
    let Some(w) = get(cpu, hwnd) else {
        return Some(0);
    };
    let len = w.extra.len();
    let w = user(cpu).window_mut(hwnd).unwrap();
    match index {
        GWL_ID => {
            let old = w.id & 0xFFFF;
            w.id = (w.id & 0xFFFF_0000) | value;
            Some(old)
        }
        GWL_HINSTANCE => {
            let old = w.instance & 0xFFFF;
            w.instance = (w.instance & 0xFFFF_0000) | value;
            Some(old)
        }
        i if i >= 0 && (i as usize + 2) <= len => {
            let i = i as usize;
            let old = u16::from_le_bytes(w.extra[i..i + 2].try_into().unwrap()) as u32;
            w.extra[i..i + 2].copy_from_slice(&(value as u16).to_le_bytes());
            Some(old)
        }
        _ => {
            set_error(cpu, ERROR_INVALID_INDEX);
            Some(0)
        }
    }
}

fn signed_screen_coordinates(cpu: &Cpu) -> bool {
    current_pid(cpu) != cpu.bus.win32.win16.pid && crate::win32::version::is_98(cpu)
}

/// Win98 passes the same signed screen edges to WM_NCCALCSIZE(FALSE)
/// as GetWindowRect returns during creation. Apply this after adding
/// the parent's origin, before DefWindowProc calculates the client
/// area (fixtures/probe-window-position/calc.c).
fn reported_window_rect(cpu: &Cpu, r: Rect) -> Rect {
    if signed_screen_coordinates(cpu) {
        let edge = |v: i32| v as i16 as i32;
        Rect::new(edge(r.left), edge(r.top), edge(r.right), edge(r.bottom))
    } else {
        r
    }
}

/// GetWindowRect(hwnd, rect): its rectangle on the screen. It reads the
/// window, which only a call or a message moves, and writes the rectangle
/// (noted as it writes it), so an idle proof goes through it: Warhammer:
/// Shadow of the Horned Rat asks it in every pass of the loop it waits in
/// on its screens (#1284).
pub fn get_window_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    if get(cpu, args[0]).is_none() {
        return Some(FALSE);
    }
    let screen = user(cpu).screen_rect(args[0]);
    let r = reported_window_rect(cpu, screen);
    r.write(cpu, args[1]);
    Some(TRUE)
}

/// GetClientRect(hwnd, rect): its client area's size.
pub fn get_client_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let r = Rect::new(0, 0, w.client.width(), w.client.height());
    r.write(cpu, args[1]);
    Some(TRUE)
}

// On Win98 these two calls use a signed screen origin but keep
// the full point offset. MapWindowPoints instead narrows each result
// (fixtures/probe-window-position/calc.c). Wrapping protects the
// Win98 conversion from i32 overflow, outside the measured cases.
pub fn client_to_screen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if get(cpu, args[0]).is_none() {
        return Some(FALSE);
    }
    let (x, y) = user(cpu).client_origin(args[0]);
    let px = cpu.bus.guest_read_32(args[1]) as i32;
    let py = cpu.bus.guest_read_32(args[1] + 4) as i32;
    let (x, y) = if signed_screen_coordinates(cpu) {
        (
            px.wrapping_add(x as i16 as i32),
            py.wrapping_add(y as i16 as i32),
        )
    } else {
        (px + x, py + y)
    };
    write_words(cpu, args[1], &[x as u32, y as u32]);
    Some(TRUE)
}

pub fn screen_to_client(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if get(cpu, args[0]).is_none() {
        return Some(FALSE);
    }
    let (x, y) = user(cpu).client_origin(args[0]);
    let px = cpu.bus.guest_read_32(args[1]) as i32;
    let py = cpu.bus.guest_read_32(args[1] + 4) as i32;
    let (x, y) = if signed_screen_coordinates(cpu) {
        (
            px.wrapping_sub(x as i16 as i32),
            py.wrapping_sub(y as i16 as i32),
        )
    } else {
        (px - x, py - y)
    };
    write_words(cpu, args[1], &[x as u32, y as u32]);
    Some(TRUE)
}

/// MapWindowPoints(from, to, points, count): the offset it moved them by,
/// as LOWORD x and HIWORD y.
pub fn map_window_points(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (from, to, points, count) = (args[0], args[1], args[2], args[3]);
    let state = user(cpu);
    for h in [from, to] {
        if h != 0 && !state.is_window(h) {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            return Some(0);
        }
    }
    let origin = |h: u32| {
        if h == 0 || h == DESKTOP {
            (0, 0)
        } else {
            state.client_origin(h)
        }
    };
    let (fx, fy) = origin(from);
    let (tx, ty) = origin(to);
    let (dx, dy) = (fx - tx, fy - ty);
    let signed = signed_screen_coordinates(cpu);
    let map = |p: i32, delta: i32| {
        if signed {
            p.wrapping_add(delta) as i16 as u32
        } else {
            (p + delta) as u32
        }
    };
    for i in 0..count {
        let at = points + 8 * i;
        let px = cpu.bus.guest_read_32(at) as i32;
        let py = cpu.bus.guest_read_32(at + 4) as i32;
        write_words(cpu, at, &[map(px, dx), map(py, dy)]);
    }
    Some(super::make_long(dx, dy))
}

/// GetWindowTextA(hwnd, buffer, size): a window of this process's text
/// through WM_GETTEXT, another's from where USER keeps it.
pub fn get_window_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Windows 98 SE keeps the size's low word. A size of 0 still ends a
    // live window's text in a NUL, and still sends the message. See
    // fixtures/probe-mfc42-members.
    let (hwnd, buffer, size) = (args[0], args[1], args[2] & 0xffff);
    // Sent to another thread's window, the function runs again when the
    // reply comes, with the text in the buffer. It only takes the reply.
    if super::message::waiting_for_reply(cpu) {
        return send_message_now(cpu, hwnd, WM_GETTEXT, size, buffer);
    }
    let Some(w) = get(cpu, hwnd).cloned() else {
        if size > 0 && buffer != 0 {
            cpu.bus.guest_write_8(buffer, 0);
        }
        return Some(0);
    };
    if buffer == 0 {
        return Some(0);
    }
    if w.pid != current_pid(cpu) {
        cpu.bus.guest_write_8(buffer, 0);
        if size == 0 {
            return Some(0);
        }
        let text = w.text.clone();
        return Some(super::copy_out(cpu, buffer, size, &text));
    }
    cpu.bus.guest_write_8(buffer, 0);
    send_message_now(cpu, hwnd, WM_GETTEXT, size, buffer)
}

/// Send a message from a function's handler, which returns what the
/// window procedure returns: through SendMessageA's own task.
fn send_message_now(cpu: &mut Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32) -> Option<u32> {
    super::message::send_message(cpu, &[hwnd, msg, wp, lp])
}

/// SetWindowTextA(hwnd, text): WM_SETTEXT, for a window of the process.
pub fn set_window_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, text) = (args[0], args[1]);
    let Some(pid) = get(cpu, hwnd).map(|w| w.pid) else {
        return Some(FALSE);
    };
    if pid != current_pid(cpu) {
        // Windows 98 SE sends a window of another process no
        // WM_SETTEXT, and its text changes all the same
        // (fixtures/probe-cross-process-messages). Its caption is drawn
        // with the new title.
        let text = match text {
            0 => Vec::new(),
            at => super::bytes_at(cpu, at)?,
        };
        if let Some(w) = user(cpu).window_mut(hwnd) {
            w.text = text;
        }
        super::defwnd::paint_caption(cpu, hwnd);
        return Some(TRUE);
    }
    task::start(cpu, TASK_MISC, vec![MISC_SET_TEXT, hwnd, text], 0)
}

/// GetWindowTextLengthA(hwnd): WM_GETTEXTLENGTH.
pub fn get_window_text_length(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    // As in GetWindowTextA: the window can be gone by the time the reply
    // comes, and the reply has to be taken all the same.
    if super::message::waiting_for_reply(cpu) {
        return send_message_now(cpu, hwnd, WM_GETTEXTLENGTH, 0, 0);
    }
    let Some(w) = get(cpu, hwnd).cloned() else {
        return Some(0);
    };
    if w.pid != current_pid(cpu) {
        return Some(w.text.len() as u32);
    }
    send_message_now(cpu, hwnd, WM_GETTEXTLENGTH, 0, 0)
}

/// The class name and window name a find matches: None matches any.
fn finds(state: &State, hwnd: u32, class: &Option<Name>, title: &Option<Vec<u8>>) -> bool {
    let Some(w) = state.window(hwnd) else {
        return false;
    };
    if let Some(class) = class
        && !super::class::matches(state, w.class, class)
    {
        return false;
    }
    if let Some(title) = title
        && !w.text.eq_ignore_ascii_case(title)
    {
        return false;
    }
    true
}

/// FindWindowA(class, title).
pub fn find_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_window_ex(cpu, &[0, 0, args[0], args[1]])
}

pub(super) fn find_window16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_window_by_class_name(cpu, &[0, 0, args[0], args[1]], true)
}

/// FindWindowExA(parent, after, class, title).
///
/// It reads the window list and the windows' classes and titles, which
/// during an idle proof only a call or a message of the threads its
/// passes run changes, as no other thread runs then
/// (`idle::changes_object`), so a proof goes through it unless it made
/// windows: USER's first ones (`init`) or Program Manager's. Monster
/// Truck Madness's 16-bit setup waits for its 32-bit ACMSETUP.EXE in a
/// loop of FindWindow and PeekMessage (#3197).
pub fn find_window_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_window_by_class_name(cpu, args, false)
}

fn find_window_by_class_name(cpu: &mut Cpu, args: &[u32], win16_name: bool) -> Option<u32> {
    let (parent, after, class, title) = (args[0], args[1], args[2], args[3]);
    let mut made = user(cpu).windows.is_empty();
    super::init(cpu);
    let class = if class == 0 {
        None
    } else {
        Some(super::class::read_name(cpu, class, win16_name)?)
    };
    let title = if title == 0 {
        None
    } else {
        Some(super::bytes_at(cpu, title)?)
    };
    let parent = if parent == 0 { DESKTOP } else { parent };
    // Program Manager's window is there for a program that looks for it
    // as well as for one that broadcasts WM_DDE_INITIATE.
    let progman = match &class {
        Some(Name::Text(name)) => name.eq_ignore_ascii_case(super::progman::CLASS),
        Some(Name::Id(_)) => false,
        None => title
            .as_ref()
            .is_some_and(|t| t.eq_ignore_ascii_case(super::progman::TITLE)),
    };
    if parent == DESKTOP && progman {
        made |= super::progman::existing_server(cpu).is_none();
        super::progman::server(cpu);
    }
    if !made {
        crate::idle::pure_call(cpu, None);
    }
    let state = user(cpu);
    let Some(p) = state.window(parent) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    let children = p.children.clone();
    let start = if after == 0 {
        0
    } else {
        match children.iter().position(|&h| h == after) {
            Some(i) => i + 1,
            None => return Some(0),
        }
    };
    let found = children[start..]
        .iter()
        .copied()
        .find(|&h| finds(state, h, &class, &title));
    if found.is_none() {
        set_error(cpu, 2);
    }
    Some(found.unwrap_or(0))
}

/// The enumerations' kinds.
const ENUM_WINDOWS: u32 = 0;
const ENUM_CHILDREN: u32 = 1;
const ENUM_THREAD: u32 = 2;
const ENUM_PROPS: u32 = 3;

/// The variables of an enumeration: its kind, the callback, its
/// argument, the next window's place, then the windows.
const E_KIND: usize = 0;
const E_PROC: usize = 1;
const E_PARAM: usize = 2;
const E_AT: usize = 3;
const E_LIST: usize = 4;

/// EnumWindows(proc, param): the top-level windows.
pub fn enum_windows(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let list = user(cpu).top_levels();
    let mut vars = vec![ENUM_WINDOWS, args[0], args[1], 0];
    vars.extend(list);
    task::start(cpu, TASK_ENUM, vars, 0)
}

/// EnumChildWindows(parent, proc, param): its descendants, each before
/// its own children. FALSE, without a call, when it has none.
pub fn enum_child_windows(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let parent = if args[0] == 0 { DESKTOP } else { args[0] };
    let state = user(cpu);
    if !state.is_window(parent) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    let mut list = pre_order(state, parent);
    list.remove(0);
    if list.is_empty() {
        return Some(FALSE);
    }
    let mut vars = vec![ENUM_CHILDREN, args[1], args[2], 0];
    vars.extend(list);
    task::start(cpu, TASK_ENUM, vars, 0)
}

/// EnumThreadWindows(tid, proc, param): the thread's top-level windows.
pub fn enum_thread_windows(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let tid = args[0];
    let state = user(cpu);
    let list: Vec<u32> = state
        .top_levels()
        .into_iter()
        .filter(|&h| state.window(h).is_some_and(|w| w.tid == tid))
        .collect();
    let mut vars = vec![ENUM_THREAD, args[1], args[2], 0];
    vars.extend(list);
    task::start(cpu, TASK_ENUM, vars, 0)
}

/// EnumPropsA(hwnd, proc): proc(hwnd, name, data) for each property.
pub fn enum_props(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    props(cpu, args[0], args[1], 0, false)
}

/// EnumPropsExA(hwnd, proc, param): proc(hwnd, name, data, param).
pub fn enum_props_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    props(cpu, args[0], args[1], args[2], true)
}

/// The enumeration of a window's properties: -1 when it has none. A
/// name is on the stack, in the scratch space, while the callback runs.
fn props(cpu: &mut Cpu, hwnd: u32, proc: u32, param: u32, ex: bool) -> Option<u32> {
    let Some(w) = get(cpu, hwnd) else {
        return Some(-1i32 as u32);
    };
    if w.props.is_empty() {
        return Some(-1i32 as u32);
    }
    let size = w
        .props
        .iter()
        .map(|(k, _)| k.len() as u32 + 1)
        .max()
        .unwrap_or(0);
    let vars = vec![ENUM_PROPS, proc, param, 0, hwnd, ex as u32];
    task::start(cpu, TASK_ENUM, vars, size.next_multiple_of(4))
}

/// The enumerations' steps: the callback for each window until one
/// returns FALSE.
pub fn enum_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 && value == 0 {
        return Next::Done(if t.var(E_KIND) == ENUM_PROPS {
            0
        } else {
            FALSE
        });
    }
    if t.var(E_KIND) == ENUM_PROPS {
        let hwnd = t.var(E_LIST);
        let at = t.var(E_AT) as usize;
        let props = user(cpu)
            .window(hwnd)
            .map(|w| w.props.clone())
            .unwrap_or_default();
        let Some((name, data)) = props.get(at).cloned() else {
            return Next::Done(value);
        };
        t.set(E_AT, at as u32 + 1);
        let key = match name.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()) {
            Some(atom) => atom,
            None => {
                let mut bytes = crate::dosstr::to_bytes(&name);
                bytes.push(0);
                cpu.bus.guest_write_bytes(t.scratch, &bytes);
                t.scratch
            }
        };
        if t.var(E_LIST + 1) != 0 {
            return Next::call(t.var(E_PROC), &[hwnd, key, data, t.var(E_PARAM)], 1);
        }
        return Next::call(t.var(E_PROC), &[hwnd, key, data], 1);
    }
    loop {
        let at = t.var(E_AT) as usize;
        let Some(&hwnd) = t.vars.get(E_LIST + at) else {
            return Next::Done(TRUE);
        };
        t.set(E_AT, at as u32 + 1);
        if user(cpu).is_window(hwnd) {
            return Next::call(t.var(E_PROC), &[hwnd, t.var(E_PARAM)], 1);
        }
    }
}

/// GetWindowThreadProcessId(hwnd, pid).
pub fn get_window_thread_process_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(0);
    };
    let (tid, pid) = (w.tid, w.pid);
    let (tid, pid) = if args[0] == DESKTOP {
        (current_tid(cpu), current_pid(cpu))
    } else {
        (tid, pid)
    };
    if args[1] != 0 {
        cpu.bus.guest_write_32(args[1], pid);
    }
    Some(tid)
}

/// The visible, enabled window at the screen point (`x`, `y`): the
/// deepest child there. As WindowFromPoint and the mouse's messages do,
/// a child that answers WM_NCHITTEST with HTTRANSPARENT (a group box, a
/// static control) is passed over for the windows below it, so the
/// check boxes inside a group box get their clicks. Its own children
/// are searched first, as Windows asks a window's children before the
/// window itself for WM_NCHITTEST: Adventure Pinball puts a dialog of
/// buttons inside a static frame of its start-up dialog, and those
/// buttons take clicks on Windows 98. WS_EX_TRANSPARENT changes only
/// the order windows paint in: Windows passes the mouse through a
/// window with it only when the window is layered too (Windows 2000's
/// WS_EX_LAYERED), and Windows 98 has no layered windows. CyberStorm 2
/// sets it on every control of its dialogs, and they take clicks.
///
/// A disabled child is passed over too, with its children, as Wine's
/// server and ReactOS search for the window at a point: a click on it
/// goes to the window it is in, which can tell which child was under it
/// with ChildWindowFromPoint. A disabled top-level window is the window
/// there, and gets nothing.
pub fn window_at(state: &State, x: i32, y: i32) -> u32 {
    child_at(state, DESKTOP, x, y, false).unwrap_or(DESKTOP)
}

/// A queued button event can ask the subclass for WM_NCHITTEST
/// before delivery. A direct point lookup cannot do that here.
pub(super) fn button_target(state: &State, x: i32, y: i32) -> u32 {
    child_at(state, DESKTOP, x, y, true).unwrap_or(DESKTOP)
}

/// The deepest window at the screen point among `parent`'s children and
/// theirs, as `window_at` finds it, or None if none of them is there.
fn child_at(state: &State, parent: u32, x: i32, y: i32, queued: bool) -> Option<u32> {
    let w = state.window(parent)?;
    child_at_in(state, &w.children, x, y, queued)
}

fn child_at_in(state: &State, children: &[u32], x: i32, y: i32, queued: bool) -> Option<u32> {
    for &child in children {
        let Some(c) = state.window(child) else {
            continue;
        };
        let at = state.screen_rect(child);
        // A window with a region isn't where the region doesn't reach, and
        // nor are its children (fixtures/probe-window-region).
        let cut = |r: &Region| !r.contains(x - at.left, y - at.top);
        if c.style & WS_VISIBLE == 0
            || !at.contains(x, y)
            || super::paint::cut_to(c).is_some_and(cut)
        {
            continue;
        }
        let is_child = is_child_style(c.style);
        if is_child && c.style & WS_DISABLED != 0 {
            continue;
        }
        // A disabled top-level window is the window there, without a
        // search of its children; so is a minimized window. A minimized
        // child is asked for WM_NCHITTEST all the same, and one that
        // answers HTTRANSPARENT is passed over below.
        let searched = c.style & (WS_DISABLED | WS_MINIMIZE) == 0;
        if searched
            && state.screen_client(child).contains(x, y)
            && let Some(found) = child_at(state, child, x, y, queued)
        {
            return Some(found);
        }
        // A subclass can claim a hit its class would pass on (Flight
        // Simulator 2002, fixtures/probe-subclass-hit).
        let transparent = if queued {
            super::controls::builtin_hit_transparent
        } else {
            super::controls::hit_transparent
        };
        if is_child && transparent(state, child) {
            continue;
        }
        return Some(child);
    }
    None
}

/// Find the mouse target behind a transparent window: a top-level
/// control, or a window that answered WM_NCHITTEST with HTTRANSPARENT.
/// The search goes on among the window's siblings below it, and for a
/// child ends at its parent, which holds the point, as Windows 98 SE
/// asks the windows at a point in z-order, children before their parent
/// (probe-input-state/routes3.c, "transparent child over sibling":
/// order=TU; "transparent child, no sibling": order=TP). A window of
/// another thread ends the search in this thread's queue. A disabled
/// window blocks the search and is returned to the caller.
pub(super) fn behind_transparent(
    state: &State,
    mut hwnd: u32,
    tid: u32,
    x: i32,
    y: i32,
    button: bool,
) -> Option<u32> {
    loop {
        let w = state.window(hwnd)?;
        let parent = if is_child_style(w.style) {
            w.parent
        } else {
            DESKTOP
        };
        let siblings = &state.window(parent)?.children;
        let at = siblings.iter().position(|&w| w == hwnd)?;
        hwnd = match child_at_in(state, &siblings[at + 1..], x, y, button) {
            Some(below) => below,
            None if parent != DESKTOP => parent,
            None => return None,
        };
        let w = state.window(hwnd)?;
        if w.tid != tid {
            return None;
        }
        if w.style & WS_DISABLED != 0 || !super::controls::builtin_hit_transparent(state, hwnd) {
            return Some(hwnd);
        }
    }
}

/// WindowFromPoint(x, y).
pub fn window_from_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let state = user(cpu);
    let hwnd = window_at(state, args[0] as i32, args[1] as i32);
    Some(if hwnd == DESKTOP { DESKTOP } else { hwnd })
}

/// ChildWindowFromPoint(parent, x, y): the child of `parent` at the point
/// in its client coordinates, or the parent itself.
pub fn child_window_from_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    child_window_from_point_ex(cpu, &[args[0], args[1], args[2], 0])
}

/// ChildWindowFromPointEx(parent, x, y, flags): CWP_SKIPINVISIBLE (1),
/// CWP_SKIPDISABLED (2), CWP_SKIPTRANSPARENT (4).
pub fn child_window_from_point_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (parent, x, y, flags) = (args[0], args[1] as i32, args[2] as i32, args[3]);
    let Some(w) = get(cpu, parent).cloned() else {
        return Some(0);
    };
    let client = Rect::new(0, 0, w.client.width(), w.client.height());
    if !client.contains(x, y) {
        return Some(0);
    }
    // Within its region, and the child's, if they have one
    // (fixtures/probe-window-region).
    let cut = |w: &Window, x: i32, y: i32| w.region.as_ref().is_some_and(|r| !r.contains(x, y));
    let (left, top) = (w.client.left - w.rect.left, w.client.top - w.rect.top);
    if cut(&w, x + left, y + top) {
        return Some(0);
    }
    let state = user(cpu);
    for &child in &w.children.clone() {
        let Some(c) = state.window(child) else {
            continue;
        };
        if flags & 1 != 0 && c.style & WS_VISIBLE == 0 {
            continue;
        }
        if flags & 2 != 0 && c.style & WS_DISABLED != 0 {
            continue;
        }
        if flags & 4 != 0 && c.ex_style & WS_EX_TRANSPARENT != 0 {
            continue;
        }
        if c.rect.contains(x, y) && !cut(c, x - c.rect.left, y - c.rect.top) {
            return Some(child);
        }
    }
    Some(parent)
}

/// AdjustWindowRect(rect, style, menu).
pub fn adjust_window_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    adjust_window_rect_ex(cpu, &[args[0], args[1], args[2], 0])
}

/// AdjustWindowRectEx(rect, style, menu, ex_style).
pub fn adjust_window_rect_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = Rect::read(cpu, args[0]);
    let (style, ex) = (args[1], args[3]);
    // Windows 95 ignores WS_EX_WINDOWEDGE here as it adds it itself.
    let out = adjust(r, style, ex, args[2] != 0);
    out.write(cpu, args[0]);
    Some(TRUE)
}

/// GetWindowPlacement(hwnd, placement).
pub fn get_window_placement(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let show = if w.style & WS_MINIMIZE != 0 {
        SW_SHOWMINIMIZED
    } else if w.style & WS_MAXIMIZE != 0 {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOWNORMAL
    };
    let normal = if w.style & (WS_MINIMIZE | WS_MAXIMIZE) != 0 {
        w.normal
    } else {
        w.rect
    };
    let icon = w.icon_pos;
    let mut flags = if w.flags & RESTORE_MAX != 0 || w.style & WS_MAXIMIZE != 0 {
        WPF_RESTORETOMAXIMIZED
    } else {
        0
    };
    if w.flags & MIN_PLACED != 0 {
        flags |= WPF_SETMINPOSITION;
    }
    let words = [
        44,
        flags,
        show,
        icon.0 as u32,
        icon.1 as u32,
        -1i32 as u32,
        -1i32 as u32,
    ];
    write_words(cpu, args[1], &words);
    normal.write(cpu, args[1] + 28);
    Some(TRUE)
}

/// SetWindowPlacement(hwnd, placement): on Windows 98 SE, SetWindowPos
/// to rcNormalPosition, then ShowWindow with the show command. A minimized
/// or maximized window only keeps the rectangle for when it is restored.
/// FALSE for a structure of another length
/// (fixtures/probe-set-window-placement). Flight Simulator 2000 creates
/// its window at 20000, 20000 and gives it its place with SW_SHOWDEFAULT.
pub fn set_window_placement(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let words = read_words(cpu, args[1], 7);
    if words[0] != 44 {
        return Some(FALSE);
    }
    let Some(w) = get(cpu, hwnd) else {
        return Some(FALSE);
    };
    let sized = w.style & (WS_MINIMIZE | WS_MAXIMIZE) != 0;
    let child = is_child_style(w.style);
    // A tool window stays where it is asked for.
    let tool = w.ex_style & WS_EX_TOOLWINDOW != 0;
    // The edges' signed words count: at 65531, which is -5, a window isn't
    // off the work area.
    let asked = Rect::read(cpu, args[1] + 28);
    let (left, top) = signed_place(cpu, asked.left, asked.top);
    let (right, bottom) = signed_place(cpu, asked.right, asked.bottom);
    let mut normal = Rect::new(left, top, right, bottom);
    if !child && !tool {
        normal = onto_the_work_area(cpu, normal);
    }
    let w = user(cpu).window_mut(hwnd).unwrap();
    // SW_RESTORE among the commands gives the window its normal size.
    w.flags &= !RESTORE_MAX;
    if sized {
        w.normal = normal;
    }
    // A minimized window keeps the place it was minimized to, but a child
    // goes to another with WPF_SETMINPOSITION.
    let minimized = w.style & WS_MINIMIZE != 0;
    let placed = child && words[1] & WPF_SETMINPOSITION != 0;
    if placed || !minimized {
        w.icon_pos = (words[3] as i32, words[4] as i32);
    }
    if placed {
        w.flags |= MIN_PLACED;
    } else {
        w.flags &= !MIN_PLACED;
    }
    // Where the window goes before ShowWindow.
    let mut to = normal;
    if placed && minimized {
        to = Rect::sized(words[3] as i32, words[4] as i32, w.rect.width(), w.rect.height());
    }
    let vars = vec![
        MISC_PLACEMENT,
        hwnd,
        words[2],
        words[1],
        to.left as u32,
        to.top as u32,
        to.right as u32,
        to.bottom as u32,
        u32::from(!sized || (placed && minimized)),
    ];
    task::start(cpu, TASK_MISC, vars, 0)
}

/// Where SetWindowPlacement puts a top-level window asked for `r`: one
/// wholly off the work area moves the least that brings it back on, to the
/// top left corner if it is larger. One that touches the work area's edge
/// or reaches into it stays (fixtures/probe-set-window-placement).
fn onto_the_work_area(cpu: &Cpu, r: Rect) -> Rect {
    let work = super::sysparams::work_area(cpu);
    if r.left <= work.right && r.right >= work.left && r.top <= work.bottom && r.bottom >= work.top
    {
        return r;
    }
    let x = r.left.min(work.right - r.width()).max(work.left);
    let y = r.top.min(work.bottom - r.height()).max(work.top);
    r.offset(x - r.left, y - r.top)
}

/// BringWindowToTop(hwnd).
pub fn bring_window_to_top(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_window_pos(
        cpu,
        &[args[0], HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE],
    )
}

/// CloseWindow(hwnd): minimizes it.
pub fn close_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    if is_child_style(w.style) {
        return Some(FALSE);
    }
    show_window(cpu, &[args[0], SW_MINIMIZE]).map(|_| TRUE)
}

pub fn open_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    if w.style & WS_MINIMIZE == 0 {
        return Some(TRUE);
    }
    show_window(cpu, &[args[0], SW_SHOWNORMAL]).map(|_| TRUE)
}

/// A property's key: an atom as "#n", or its name.
fn prop_key(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at < 0x1_0000 {
        return Some(format!("#{}", at));
    }
    Some(string_at(cpu, at)?.to_ascii_uppercase())
}

pub fn get_prop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let key = prop_key(cpu, args[1])?;
    let Some(w) = user(cpu).window(args[0]) else {
        return Some(0);
    };
    Some(
        w.props
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0, |&(_, v)| v),
    )
}

pub fn set_prop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let key = prop_key(cpu, args[1])?;
    let Some(w) = user(cpu).window_mut(args[0]) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    match w.props.iter_mut().find(|(k, _)| *k == key) {
        Some(p) => p.1 = args[2],
        None => w.props.insert(0, (key, args[2])),
    }
    Some(TRUE)
}

pub fn remove_prop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let key = prop_key(cpu, args[1])?;
    let Some(w) = user(cpu).window_mut(args[0]) else {
        return Some(0);
    };
    match w.props.iter().position(|(k, _)| *k == key) {
        Some(i) => Some(w.props.remove(i).1),
        None => Some(0),
    }
}

pub fn get_last_active_popup(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(0);
    };
    let popup = w.last_popup;
    Some(if popup != 0 && user(cpu).is_window(popup) {
        popup
    } else {
        args[0]
    })
}

/// AnyPopup: whether a visible owned or popup top-level window exists.
pub fn any_popup(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let state = user(cpu);
    let any = state.top_levels().into_iter().any(|h| {
        state
            .window(h)
            .is_some_and(|w| w.style & WS_VISIBLE != 0 && (w.owner != 0 || w.style & WS_POPUP != 0))
    });
    Some(any as u32)
}

/// ShowOwnedPopups(owner, show): the top-level windows `owner` owns, and
/// those that they own in turn, are sent WM_SHOWWINDOW, which
/// DefWindowProc acts on. Hiding goes to the visible ones
/// (SW_PARENTCLOSING) and marks them; showing goes to the marked ones
/// (SW_PARENTOPENING). ShowWindow calls it as it minimizes a window and
/// as it restores one from minimized, so a full-screen popup that a
/// minimized window owns doesn't cover the screen. On Windows 98 SE a
/// popup owned by an owned popup gets the message too, before the popup
/// below it (`fixtures/probe-ddraw-deactivate`), so the windows go from
/// the top of the z-order down.
pub fn show_owned_popups(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (owner, show) = (args[0], args[1] != 0);
    if get(cpu, owner).is_none() {
        return Some(FALSE);
    }
    let send = address_of(cpu, "SendMessageA");
    let state = user(cpu);
    let mut calls = Vec::new();
    for h in state.top_levels() {
        if !owned_by(state, h, owner) {
            continue;
        }
        let Some(w) = state.window_mut(h) else {
            continue;
        };
        if show {
            if w.flags & HIDDEN_BY_OWNER != 0 {
                w.flags &= !HIDDEN_BY_OWNER;
                calls.push((send, vec![h, WM_SHOWWINDOW, SW_SHOWNORMAL, SW_PARENTOPENING]));
            }
        } else if w.style & WS_VISIBLE != 0 {
            w.flags |= HIDDEN_BY_OWNER;
            calls.push((send, vec![h, WM_SHOWWINDOW, FALSE, SW_PARENTCLOSING]));
        }
    }
    if calls.is_empty() {
        return Some(TRUE);
    }
    super::defwnd::call_each(cpu, TRUE, &calls)
}

/// Whether `owner` is `hwnd`'s owner, or its owner's, and so on.
pub(super) fn owned_by(state: &State, hwnd: u32, owner: u32) -> bool {
    let mut h = hwnd;
    // A chain of owners has no loop, but each step is a window more.
    for _ in 0..state.windows.len() {
        h = state.window(h).map_or(0, |w| w.owner);
        if h == 0 {
            return false;
        }
        if h == owner {
            return true;
        }
    }
    false
}

/// DeferWindowPos's handles hold the calls to make, which
/// EndDeferWindowPos makes one after the other.
pub fn begin_defer_window_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if (args[0] as i32) < 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let state = user(cpu);
    state.input.defers.push(Some(Vec::new()));
    Some(0xD000 + state.input.defers.len() as u32 - 1)
}

/// DeferWindowPos(hdwp, hwnd, after, x, y, cx, cy, flags).
pub fn defer_window_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdwp = args[0];
    if !user(cpu).is_window(args[1]) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    let state = user(cpu);
    let Some(Some(list)) = state
        .input
        .defers
        .get_mut(hdwp.wrapping_sub(0xD000) as usize)
    else {
        set_error(cpu, super::ERROR_INVALID_HANDLE);
        return Some(0);
    };
    list.retain(|c| c[0] != args[1]);
    list.push(args[1..8].to_vec());
    Some(hdwp)
}

/// EndDeferWindowPos(hdwp): the calls, made by a task.
pub fn end_defer_window_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let state = user(cpu);
    let Some(list) = state
        .input
        .defers
        .get_mut(args[0].wrapping_sub(0xD000) as usize)
        .and_then(|l| l.take())
    else {
        set_error(cpu, super::ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let mut vars = vec![ENUM_DEFER, 0, 0, 0];
    for call in list {
        vars.extend(call);
    }
    task::start(cpu, TASK_ENUM_DEFER, vars, 0)
}

const ENUM_DEFER: u32 = 4;
const TASK_ENUM_DEFER: u16 = 16;

/// EndDeferWindowPos's steps: SetWindowPos for each.
pub fn defer_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let at = t.var(E_AT) as usize;
    let Some(call) = t
        .vars
        .get(E_LIST + 7 * at..E_LIST + 7 * at + 7)
        .map(<[u32]>::to_vec)
    else {
        return Next::Done(TRUE);
    };
    t.set(E_AT, at as u32 + 1);
    Next::call(address_of(cpu, "SetWindowPos"), &call, 1)
}

/// SetWindowRgn(hwnd, region, redraw): the window takes the region,
/// which the program mustn't use any more. With `redraw` what it uncovers
/// and what it shows now are painted.
pub fn set_window_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if get(cpu, args[0]).is_none() {
        return Some(FALSE);
    }
    let old_shown = super::paint::shown_region(user(cpu), args[0]);
    let region = if args[1] == 0 {
        None
    } else {
        let r = crate::win32::gdi32::region_of(cpu, args[1]);
        crate::win32::gdi32::delete_object_now(cpu, args[1]);
        r
    };
    if let Some(w) = user(cpu).window_mut(args[0]) {
        w.region = region;
    }
    super::paint::tree_changed(cpu);
    if args[2] != 0 && user(cpu).is_visible(args[0]) {
        super::paint::region_changed(cpu, args[0], &old_shown);
    }
    // The window under the cursor gets a mouse move after every call, for a
    // hidden window or one elsewhere too (Windows 98 SE, RGNMOVE.EXE of
    // fixtures/probe-window-region).
    let under = super::input::under_cursor(user(cpu));
    super::input::window_moved(cpu, under, under, true);
    Some(TRUE)
}

/// GetWindowRgn(hwnd, region): copies the window's region into `region`.
pub fn get_window_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(0);
    };
    let Some(region) = w.region.clone() else {
        return Some(0);
    };
    let kind = region.kind();
    if !crate::win32::gdi32::set_region(cpu, args[1], region) {
        return Some(0);
    }
    Some(kind)
}

/// GetWindowModuleFileNameA(hwnd, buffer, size).
pub fn get_window_module_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(0);
    };
    let instance = w.instance;
    let path = crate::win32::running(cpu)
        .and_then(|p| p.modules.iter().find(|m| m.base == instance))
        .map(|m| m.path.clone())
        .unwrap_or_default();
    let bytes = crate::dosstr::to_bytes(&path);
    Some(super::copy_out(cpu, args[1], args[2], &bytes))
}

/// GetWindowInfo(hwnd, info).
pub fn get_window_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(w) = get(cpu, args[0]) else {
        return Some(FALSE);
    };
    let (style, ex, class) = (w.style, w.ex_style, w.class);
    let state = user(cpu);
    let window = state.screen_rect(args[0]);
    let client = state.screen_client(args[0]);
    let active = state.is_active(args[0]);
    let atom = state
        .classes
        .get(class as usize)
        .and_then(|c| c.as_ref())
        .map_or(0, |c| c.atom);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&60u32.to_le_bytes());
    bytes.extend_from_slice(&window.bytes());
    bytes.extend_from_slice(&client.bytes());
    for v in [style, ex, if active { 1 } else { 0 }] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    let border = (client.left - window.left) as u32;
    bytes.extend_from_slice(&border.to_le_bytes());
    bytes.extend_from_slice(&((client.top - window.top) as u32).to_le_bytes());
    bytes.extend_from_slice(&atom.to_le_bytes());
    bytes.extend_from_slice(&0x0400u16.to_le_bytes());
    cpu.bus.guest_write_bytes(args[1], &bytes);
    Some(TRUE)
}

crate::state_fields!(Window {
    class,
    style,
    ex_style,
    parent,
    owner,
    children,
    rect,
    client,
    text,
    id,
    instance,
    proc,
    user_data,
    extra,
    tid,
    pid,
    props,
    update,
    paint,
    flags,
    normal,
    icon_pos,
    menu,
    sysmenu,
    scroll,
    dc,
    icons,
    region,
    control,
    last_popup,
    help_id,
    bar
});

#[cfg(test)]
mod tests {
    use super::*;

    /// SetWindowPos in WM_NCCREATE gives a visible child its clip region,
    /// and a visible top-level window none (Windows 98 SE,
    /// fixtures/probe-window-creating). A child left without one was never
    /// painted.
    #[test]
    fn set_window_pos_shows_a_visible_child_that_is_being_created() {
        let window = |style: u32, flags: u32| Window {
            style,
            flags,
            ..Window::default()
        };
        let child = window(WS_CHILD | WS_VISIBLE, CREATING);
        assert!(shown_while_created(&child, SWP_FRAMECHANGED));
        assert!(!shown_while_created(&window(WS_CHILD, CREATING), SWP_FRAMECHANGED));
        assert!(shown_while_created(&window(WS_CHILD, CREATING), SWP_SHOWWINDOW));
        let top = window(WS_CAPTION | WS_VISIBLE, CREATING);
        assert!(!shown_while_created(&top, SWP_FRAMECHANGED));
        assert!(!shown_while_created(&window(child.style, LINKED), SWP_FRAMECHANGED));
    }

    /// A child that answers WM_NCHITTEST with HTTRANSPARENT passes the
    /// click on to its parent when no sibling below it is at the point,
    /// as Windows 98 SE does (probe-input-state/routes3.c, "transparent
    /// child, no sibling": order=TP target=P). The search used to look for
    /// the child among the desktop's children, found nothing, and the
    /// click was thrown away. A top-level window with nothing below it
    /// has nothing behind it.
    #[test]
    fn the_window_behind_a_transparent_child_is_its_parent() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let state = user(&mut cpu);
        let tid = 7;
        let desktop = Window {
            style: WS_VISIBLE,
            ..Window::default()
        };
        assert_eq!(state.new_window(desktop), Some(DESKTOP));
        let top = Window {
            style: WS_VISIBLE,
            tid,
            parent: DESKTOP,
            ..Window::default()
        };
        let back = state.new_window(top).expect("a window");
        let child = Window {
            style: WS_CHILD | WS_VISIBLE,
            tid,
            parent: back,
            ..Window::default()
        };
        let first = state.new_window(child.clone()).expect("a window");
        // A sibling below it that isn't at the point.
        let second = state.new_window(child).expect("a window");
        state.window_mut(DESKTOP).unwrap().children = vec![back];
        state.window_mut(back).unwrap().children = vec![first, second];
        assert_eq!(behind_transparent(state, first, tid, 5, 5, true), Some(back));
        assert_eq!(behind_transparent(state, back, tid, 5, 5, true), None);
        // A parent of another thread ends the search in this queue.
        assert_eq!(behind_transparent(state, first, tid + 1, 5, 5, true), None);
    }

    /// WS_POPUP with WS_CHILD makes a top-level popup, which clips its
    /// siblings and gets WS_EX_WINDOWEDGE with a caption, as Windows 98
    /// SE gave it D4C00000 and 100 for D0C00000 (#3181).
    #[test]
    fn a_child_style_with_ws_popup_is_top_level() {
        assert!(is_child_style(WS_CHILD | WS_VISIBLE));
        assert!(!is_child_style(WS_CHILD | WS_POPUP));
        assert!(!is_child_style(WS_POPUP));
        assert!(!is_child_style(WS_OVERLAPPED));
        let asked = WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION;
        assert_eq!(fix_styles(asked, 0), (asked | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE));
        assert_eq!(fix_styles(WS_CHILD | WS_VISIBLE, 0), (WS_CHILD | WS_VISIBLE, 0));
    }

    /// Windows 98 SE maximizes a WS_OVERLAPPEDWINDOW with a menu bar at
    /// (-4, -4), its 4-pixel thick frame off the screen, and its client
    /// area starts at (0, 38): Win32 and Win16 programs alike.
    #[test]
    fn a_maximized_overlapped_window_hides_its_thick_frame() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // A menu with an item: one with none takes no room.
        let bar = super::super::menu::build_bar(&mut cpu, &[("File", &[])]);
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            id: bar,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let at = 0x8000;
        write_min_max(&mut cpu, hwnd, at);
        let mm = read_words(&mut cpu, at, 6);
        assert_eq!((mm[2], mm[3]), (648, 488), "the maximized size");
        assert_eq!(
            (mm[4] as i32, mm[5] as i32),
            (-4, -4),
            "the maximized place"
        );
        let c = client_for(&mut cpu, hwnd, Rect::new(-4, -4, 644, 484));
        assert_eq!((c.left, c.top, c.width(), c.height()), (0, 38, 640, 442));
    }

    /// A top-level window whose style SetWindowLong set to WS_VISIBLE |
    /// WS_CLIPSIBLINGS, as Railroad Tycoon II's full-screen window, has
    /// no frame: its client area is the whole window, and the screen's
    /// corner is in it. Windows 11 gives a 640x480 client area and
    /// HTCLIENT at (0, 0) for such a window, and AdjustWindowRectEx adds
    /// nothing for style 0 and one pixel for WS_BORDER. The client area
    /// the hit test sees is WM_NCCALCSIZE's, as SWP_FRAMECHANGED sets it.
    #[test]
    fn a_frameless_top_level_window_is_all_client_area() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let style = WS_VISIBLE | WS_CLIPSIBLINGS;
        let r = Rect::new(0, 0, 640, 480);
        assert_eq!(adjust(r, style, 0, false), r);
        assert_eq!(adjust(r, WS_BORDER, 0, false), Rect::new(-1, -1, 641, 481));
        let w = Window {
            style,
            rect: r,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let client = client_for(&mut cpu, hwnd, r);
        assert_eq!(client, r);
        user(&mut cpu).window_mut(hwnd).expect("the window").client = client;
        let hit = super::super::input::hit_test(user(&mut cpu), hwnd, 0, 0);
        assert_eq!(hit, super::super::input::HTCLIENT);
    }

    /// A caption without a thick frame keeps its 3-pixel dialog frame
    /// off the screen.
    #[test]
    fn a_maximized_dialog_frame_window_hides_3_pixels() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let at = 0x8000;
        write_min_max(&mut cpu, hwnd, at);
        let mm = read_words(&mut cpu, at, 6);
        assert_eq!(
            (mm[2], mm[3], mm[4] as i32, mm[5] as i32),
            (646, 486, -3, -3)
        );
    }

    /// A window's size is held to the tracking size, SM_CXMAXTRACK by
    /// SM_CYMAXTRACK (the screen's size and 12) unless WM_GETMINMAXINFO
    /// raises it, and not to the smaller maximized size. A size between
    /// the two stays as asked. Thrillride raises ptMaxTrackSize to fit a
    /// captioned window with a menu whose client area fills the screen.
    #[test]
    fn a_window_is_held_to_its_tracking_size() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU,
            id: 1,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let at = 0x8000;
        write_min_max(&mut cpu, hwnd, at);
        let mut m = read_words(&mut cpu, at, 10);
        assert_eq!((m[2], m[3]), (646, 486), "the maximized size");
        assert_eq!((m[8], m[9]), (652, 492), "the tracking size");
        assert_eq!(tracked_size(&m, 649, 489, false), (649, 489));
        assert_eq!(tracked_size(&m, 900, 524, false), (652, 492));
        assert_eq!(tracked_size(&m, 1, 1, false), (m[6] as i32, m[7] as i32));
        assert_eq!(tracked_size(&m, 1, 1, true), (1, 1));
        m[8] = 646;
        m[9] = 524;
        assert_eq!(tracked_size(&m, 646, 524, false), (646, 524));
    }

    /// A child with WS_CAPTION | WS_THICKFRAME, an MDI child say, is
    /// maximized to its parent's client area with no frame off it, as
    /// Wine's win.c tests check on Windows.
    #[test]
    fn a_maximized_thick_frame_child_fills_its_parent() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let parent = Window {
            client: Rect::new(0, 0, 374, 235),
            ..Window::default()
        };
        let parent = user(&mut cpu).new_window(parent).expect("a parent");
        let w = Window {
            style: WS_CHILD | WS_CAPTION | WS_THICKFRAME,
            parent,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let at = 0x8000;
        write_min_max(&mut cpu, hwnd, at);
        let mm = read_words(&mut cpu, at, 6);
        assert_eq!(
            (mm[2], mm[3], mm[4] as i32, mm[5] as i32),
            (374, 235, 0, 0)
        );
    }

    /// A child of a hidden window shows nothing, so freeing it leaves
    /// nothing to paint. DestroyWindow hides the window it destroys and
    /// then frees its children, which keep WS_VISIBLE: Shadow of the
    /// Horned Rat's camp screen, drawn after its regiment book went, was
    /// erased by its parents' WM_PAINT that the book's buttons asked for.
    /// A visible child still uncovers its parent where it was, and
    /// nothing of a window under the parent.
    #[test]
    fn a_child_of_a_hidden_window_uncovers_nothing() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        create_desktop(&mut cpu);
        let state = user(&mut cpu);
        let r = Rect::new(0, 0, 640, 480);
        let top_level = || Window {
            style: WS_VISIBLE,
            parent: DESKTOP,
            rect: r,
            client: r,
            ..Window::default()
        };
        let under = state.new_window(top_level()).expect("a window");
        link(state, under, HWND_TOP);
        let top = state.new_window(top_level()).expect("a window");
        link(state, top, HWND_TOP);
        let child = |parent, style| Window {
            style: WS_CHILD | style,
            parent,
            rect: Rect::new(10, 10, 100, 40),
            client: Rect::new(10, 10, 100, 40),
            ..Window::default()
        };
        let page = state.new_window(child(top, 0)).expect("a page");
        link(state, page, HWND_TOP);
        let button = state.new_window(child(page, WS_VISIBLE)).expect("a button");
        link(state, button, HWND_TOP);
        let shown = state.new_window(child(top, WS_VISIBLE)).expect("a child");
        link(state, shown, HWND_TOP);
        free_window(&mut cpu, button);
        let w = user(&mut cpu).window(top).expect("the window");
        assert!(w.update.is_empty(), "a hidden button uncovered {:?}", w.update);
        free_window(&mut cpu, shown);
        let state = user(&mut cpu);
        let w = state.window(top).expect("the window");
        assert_eq!(w.update.bounds(), Rect::new(10, 10, 100, 40));
        let w = state.window(under).expect("the window under");
        assert!(w.update.is_empty(), "the window under uncovered {:?}", w.update);
    }

    /// A disabled child isn't the window at a point: the window it is in
    /// is, as Wine's server and ReactOS find it, so a click on a disabled
    /// button goes to its dialog. A disabled top-level window is still
    /// the window there.
    #[test]
    fn a_disabled_child_leaves_the_point_to_its_parent() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        create_desktop(&mut cpu);
        let state = user(&mut cpu);
        let r = Rect::new(0, 0, 640, 480);
        let dialog = Window {
            style: WS_VISIBLE,
            parent: DESKTOP,
            rect: r,
            client: r,
            ..Window::default()
        };
        let dialog = state.new_window(dialog).expect("a window");
        link(state, dialog, HWND_TOP);
        let button = Window {
            style: WS_CHILD | WS_VISIBLE | WS_DISABLED,
            parent: dialog,
            rect: Rect::new(10, 10, 100, 40),
            client: Rect::new(10, 10, 100, 40),
            ..Window::default()
        };
        let button = state.new_window(button).expect("a button");
        link(state, button, HWND_TOP);
        assert_eq!(window_at(state, 20, 20), dialog);
        state.window_mut(button).expect("the button").style &= !WS_DISABLED;
        assert_eq!(window_at(state, 20, 20), button);
        state.window_mut(dialog).expect("the dialog").style |= WS_DISABLED;
        assert_eq!(window_at(state, 20, 20), dialog);
    }

    /// SetWindowLong(GWL_HWNDPARENT) can make two top-level windows own
    /// each other. Restacking them ends, and leaves each in the list
    /// once.
    #[test]
    fn owners_that_loop_restack_once() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let state = user(&mut cpu);
        let desktop = state.new_window(Window::default()).expect("a desktop");
        assert_eq!(desktop, DESKTOP);
        let top_level = || Window {
            parent: DESKTOP,
            ..Window::default()
        };
        let a = state.new_window(top_level()).expect("a window");
        let b = state.new_window(top_level()).expect("a window");
        let d = state.new_window(top_level()).expect("a window");
        for h in [a, b, d] {
            link(state, h, HWND_TOP);
        }
        state.window_mut(a).expect("a").owner = b;
        state.window_mut(b).expect("b").owner = a;
        raise_owned(state, a);
        raise_owners(state, a);
        link(state, a, d);
        keep_above_owners(state, a, false);
        let mut list = state.top_levels();
        assert_eq!(list.len(), 3, "{list:X?}");
        list.sort_unstable();
        list.dedup();
        assert_eq!(list.len(), 3, "a window is in the list twice");
    }
}
