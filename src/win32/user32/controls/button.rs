//! The Button class: push buttons, check boxes, radio buttons, group
//! boxes, user buttons and owner-drawn buttons, as Wine's button.c has
//! them, with Windows 95's look.
//!
//! Painting asks the parent for colors (WM_CTLCOLORBTN, or
//! WM_CTLCOLORSTATIC for check boxes, radio buttons and group boxes) and
//! so is a task, and so are clicks, which send the button BM_SETSTATE
//! and BM_SETCHECK and its parent WM_COMMAND. The painting steps here
//! (`open`, `prepare`, `close`) and the notification (`notify`) serve
//! the Static and ScrollBar classes as well.
//!
//! Wine's button.c is under the LGPL 2.1 or later: Copyright (C) 1993
//! Johannes Ruscheinski, Copyright (C) 1993 David Metcalfe, Copyright (C)
//! 1994 Alexandre Julliard.

use super::{BUTTON, kind, start};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect};
use crate::win32::task::{Next, Task};
use crate::win32::user32::message::{
    WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORMSGBOX, WM_CTLCOLORSTATIC, WM_DRAWITEM,
    WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WM_PRINTCLIENT, WM_SETFOCUS, WM_SETFONT, WM_SETTEXT, WM_SYSCOLORCHANGE,
};
use crate::win32::user32::paint::{
    self, BF_FLAT, BF_RECT, DFC_BUTTON, DFCS_BUTTON3STATE, DFCS_BUTTONCHECK, DFCS_BUTTONPUSH,
    DFCS_BUTTONRADIO, DFCS_CHECKED, DFCS_FLAT, DFCS_INACTIVE, DFCS_MONO, DFCS_PUSHED, DI_NORMAL,
    EDGE_ETCHED,
};
use crate::win32::user32::sysparams::{
    COLOR_BTNFACE, COLOR_BTNHIGHLIGHT, COLOR_BTNSHADOW, COLOR_BTNTEXT, COLOR_GRAYTEXT,
    COLOR_WINDOWFRAME,
};
use crate::win32::user32::text::{
    self, DT_BOTTOM, DT_CALCRECT, DT_CENTER, DT_NOCLIP, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK,
};
use crate::win32::user32::window::{self, WS_DISABLED, WS_POPUP, WS_TABSTOP};
use crate::win32::user32::{DESKTOP, address_of, defwnd, dialog, message, resource, user};

/// What a button keeps: its state (`CHECKED` and the rest — stored in
/// `w.extra[0..2]` when `w.extra.len() >= 2`, with this field as the
/// fallback), its font and its image (BM_SETIMAGE).
#[derive(Clone, Debug, Default)]
pub struct Button {
    pub state: u32,
    pub font: u32,
    pub image: u32,
}

// The kinds of buttons, the low four bits of the style.
const BS_PUSHBUTTON: u32 = 0x0;
const BS_DEFPUSHBUTTON: u32 = 0x1;
const BS_CHECKBOX: u32 = 0x2;
const BS_AUTOCHECKBOX: u32 = 0x3;
const BS_RADIOBUTTON: u32 = 0x4;
const BS_3STATE: u32 = 0x5;
const BS_AUTO3STATE: u32 = 0x6;
const BS_GROUPBOX: u32 = 0x7;
const BS_USERBUTTON: u32 = 0x8;
const BS_AUTORADIOBUTTON: u32 = 0x9;
const BS_PUSHBOX: u32 = 0xA;
const BS_OWNERDRAW: u32 = 0xB;

const BS_LEFTTEXT: u32 = 0x20;
const BS_ICON: u32 = 0x40;
const BS_BITMAP: u32 = 0x80;
const BS_LEFT: u32 = 0x100;
const BS_RIGHT: u32 = 0x200;
const BS_CENTER: u32 = 0x300;
const BS_TOP: u32 = 0x400;
const BS_BOTTOM: u32 = 0x800;
const BS_VCENTER: u32 = 0xC00;
const BS_PUSHLIKE: u32 = 0x1000;
const BS_MULTILINE: u32 = 0x2000;
const BS_NOTIFY: u32 = 0x4000;
const BS_FLAT: u32 = 0x8000;

const WS_EX_RIGHT: u32 = 0x1000;

// The state.
const CHECKED: u32 = 0x01;
const THREE_STATE: u32 = 0x02;
const HIGHLIGHTED: u32 = 0x04;
const HASFOCUS: u32 = 0x08;
/// Capture bits in the button's state word (fixtures/probe-button-extra):
/// `CAPTURED` (0x20) is set while the mouse button or space bar is down;
/// `MOUSE` (0x40) is additionally set for a mouse press (0x60 total).
const CAPTURED: u32 = 0x20;
const MOUSE: u32 = 0x40;
const PRESSED: u32 = CAPTURED | MOUSE;

pub const BM_GETCHECK: u32 = 0x00F0;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const BM_GETSTATE: u32 = 0x00F2;
pub const BM_SETSTATE: u32 = 0x00F3;
pub const BM_SETSTYLE: u32 = 0x00F4;
pub const BM_CLICK: u32 = 0x00F5;
pub const BM_GETIMAGE: u32 = 0x00F6;
pub const BM_SETIMAGE: u32 = 0x00F7;

const BN_CLICKED: u32 = 0;
const BN_PAINT: u32 = 1;
const BN_HILITE: u32 = 2;
const BN_UNHILITE: u32 = 3;
const BN_DISABLE: u32 = 4;
const BN_DOUBLECLICKED: u32 = 5;
const BN_SETFOCUS: u32 = 6;
const BN_KILLFOCUS: u32 = 7;

pub const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
pub const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
pub const DLGC_RADIOBUTTON: u32 = 0x0040;
pub const DLGC_STATIC: u32 = 0x0100;
pub const DLGC_BUTTON: u32 = 0x2000;

pub const ODT_BUTTON: u32 = 4;
pub const ODA_DRAWENTIRE: u32 = 1;
pub const ODA_SELECT: u32 = 2;
pub const ODA_FOCUS: u32 = 4;
pub const ODS_SELECTED: u32 = 0x01;
pub const ODS_DISABLED: u32 = 0x04;
pub const ODS_FOCUS: u32 = 0x10;

const IMAGE_BITMAP: u32 = 0;
const IMAGE_ICON: u32 = 1;

const WM_CAPTURECHANGED: u32 = 0x0215;
const VK_SPACE: u32 = 0x20;
const MK_LBUTTON: u32 = 0x01;
const HTTRANSPARENT: u32 = -1i32 as u32;
const TRANSPARENT: u32 = 1;
const OPAQUE: u32 = 2;

/// The size of the check box and the radio button.
const CHECK_SIZE: i32 = 13;

// Painting, for the controls of all the modules: the variables of a
// painting task after its kind.

/// The control.
pub const P_HWND: usize = 1;
/// The DC.
pub const P_HDC: usize = 2;
/// How the DC was had: one of `HOW_GIVEN`, `HOW_PAINT`, `HOW_DC`.
pub const P_HOW: usize = 3;
/// The DC's clip region before, or 0.
pub const P_CLIP: usize = 4;
/// The font that was selected before the control's, or 0.
pub const P_FONT: usize = 5;
/// What the task returns.
pub const P_RESULT: usize = 6;
/// The ODA_ action.
pub const P_ACTION: usize = 7;
/// The DC's background mode before, or 0.
pub const P_MODE: usize = 8;
/// The step that goes on after the painting, or 0 for none.
pub const P_THEN: usize = 9;
/// The first variable of the module's own.
pub const P_OWN: usize = 10;

/// The DC is wParam's.
pub const HOW_GIVEN: u32 = 0;
/// BeginPaint gives it.
pub const HOW_PAINT: u32 = 1;
/// GetDC gives it.
pub const HOW_DC: u32 = 2;

/// `P_CLIP` of a painting that leaves the DC's clip region alone.
const UNCLIPPED: u32 = u32::MAX;

/// The scratch space of painting: the PAINTSTRUCT, then the
/// DRAWITEMSTRUCT.
pub const PAINT_SCRATCH: u32 = 112;
pub const DRAWITEM: u32 = 64;

/// The kind of task that sends the parent WM_COMMAND, in every module.
pub const K_NOTIFY: u32 = 0xFF;

/// The window a control notifies and asks for colors: its parent, a
/// popup's owner, or else itself (GetParent).
pub fn parent_of(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let Some(w) = user(cpu).window(hwnd) else {
        return hwnd;
    };
    let p = if window::is_child_style(w.style) {
        w.parent
    } else if w.style & WS_POPUP != 0 {
        w.owner
    } else {
        0
    };
    if p == 0 || p == DESKTOP { hwnd } else { p }
}

/// The client area of `hwnd`, in client coordinates.
pub fn client_rect(cpu: &mut Cpu, hwnd: u32) -> Rect {
    let c = user(cpu).window(hwnd).map(|w| w.client).unwrap_or_default();
    Rect::new(0, 0, c.width(), c.height())
}

/// What DefWindowProcA of `parent` does with WM_CTLCOLOR* (`msg`): set
/// the DC's colors for the kind of control and give its brush. A control
/// uses it when its parent gives no brush back.
pub fn default_color(cpu: &mut Cpu, parent: u32, hdc: u32, msg: u32) -> u32 {
    defwnd::control_color(cpu, parent, hdc, msg - WM_CTLCOLORMSGBOX)
}

/// Clip `hdc` to the client area of `hwnd`, as a control does while it
/// paints: the DC's clip region before, a new region for `unclip`, or 0
/// for none.
pub fn clip(cpu: &mut Cpu, hwnd: u32, hdc: u32) -> u32 {
    let rgn = gdi32::rgn::create_rect_rgn(cpu, &[0, 0, 1, 1]).unwrap_or(0);
    let saved = if rgn != 0 && gdi32::dc::get_clip_rgn(cpu, &[hdc, rgn]) == Some(1) {
        rgn
    } else {
        if rgn != 0 {
            gdi32::delete_object(cpu, &[rgn]);
        }
        0
    };
    let r = client_rect(cpu, hwnd);
    let args = [
        hdc,
        r.left as u32,
        r.top as u32,
        r.right as u32,
        r.bottom as u32,
    ];
    gdi32::dc::intersect_clip_rect(cpu, &args);
    saved
}

/// Give the DC back the clip region `clip` saved.
pub fn unclip(cpu: &mut Cpu, hdc: u32, saved: u32) {
    gdi32::dc::select_clip_rgn(cpu, &[hdc, saved]);
    if saved != 0 {
        gdi32::delete_object(cpu, &[saved]);
    }
}

/// DrawFocusRect on the logical rectangle `r`.
pub fn focus_rect(cpu: &mut Cpu, hdc: u32, r: Rect) {
    let Some(dc) = gdi32::gdi(cpu).dc(hdc) else {
        return;
    };
    let d = dc.rect_to_device(&r).ordered();
    gdi32::draw::focus_device_rect(cpu, hdc, d);
}

/// The variables of a painting task for `hwnd`, on the DC `hdc` if not
/// 0, else on one that BeginPaint (`begin`) or GetDC gives.
pub fn paint_vars(hwnd: u32, hdc: u32, begin: bool, action: u32) -> Vec<u32> {
    let how = if hdc != 0 {
        HOW_GIVEN
    } else if begin {
        HOW_PAINT
    } else {
        HOW_DC
    };
    let mut vars = vec![0; P_OWN - 1];
    vars[P_HWND - 1] = hwnd;
    vars[P_HDC - 1] = hdc;
    vars[P_HOW - 1] = how;
    vars[P_ACTION - 1] = action;
    vars
}

/// The first step of painting: have the DC as `P_HOW` says, going on
/// at `next`.
pub fn open(cpu: &mut Cpu, t: &mut Task, next: u16) -> Next {
    let hwnd = t.var(P_HWND);
    match t.var(P_HOW) {
        HOW_PAINT => Next::call(address_of(cpu, "BeginPaint"), &[hwnd, t.scratch], next),
        HOW_DC => {
            let hdc = paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
            t.set(P_HDC, hdc);
            Next::call(0, &[], next)
        }
        _ => Next::call(0, &[], next),
    }
}

/// At the step `open` went on to, with the value it went on with: the
/// DC, or 0 if there is none.
fn opened(t: &mut Task, value: u32) -> u32 {
    if t.var(P_HOW) == HOW_PAINT {
        t.set(P_HDC, value);
    }
    t.var(P_HDC)
}

/// At the step `open` went on to, with the value it went on with: clip
/// the DC to the control and select the font `font` (0 for the DC's
/// own). The DC, or 0 if there is none.
pub fn prepare(cpu: &mut Cpu, t: &mut Task, value: u32, font: u32) -> u32 {
    let hdc = opened(t, value);
    if hdc == 0 {
        return 0;
    }
    let hwnd = t.var(P_HWND);
    let saved = clip(cpu, hwnd, hdc);
    t.set(P_CLIP, saved);
    if font != 0 {
        let old = gdi32::dc::select_object(cpu, &[hdc, font]).unwrap_or(0);
        t.set(P_FONT, old);
    }
    hdc
}

/// Undo `prepare` and give the DC back. The painting is done at `done`
/// (after EndPaint), or at once.
pub fn close(cpu: &mut Cpu, t: &mut Task, done: u16) -> Next {
    let (hwnd, hdc) = (t.var(P_HWND), t.var(P_HDC));
    if hdc != 0 {
        if t.var(P_MODE) != 0 {
            gdi32::dc::set_bk_mode(cpu, &[hdc, t.var(P_MODE)]);
        }
        if t.var(P_FONT) != 0 {
            gdi32::dc::select_object(cpu, &[hdc, t.var(P_FONT)]);
        }
        if t.var(P_CLIP) != UNCLIPPED {
            unclip(cpu, hdc, t.var(P_CLIP));
        }
    }
    match t.var(P_HOW) {
        HOW_PAINT => Next::call(address_of(cpu, "EndPaint"), &[hwnd, t.scratch], done),
        HOW_DC => {
            if hdc != 0 {
                paint::release_dc(cpu, &[hwnd, hdc]);
            }
            Next::call(0, &[], done)
        }
        _ => Next::call(0, &[], done),
    }
}

/// The last step of painting: go on at `P_THEN`, or return `P_RESULT`.
pub fn finish(t: &mut Task) -> Next {
    match t.var(P_THEN) {
        0 => Next::Done(t.var(P_RESULT)),
        then => Next::call(0, &[], then as u16),
    }
}

/// Send the parent of `hwnd` WM_COMMAND with the notification `code`,
/// as the control's module `module` does; the window procedure then
/// returns `result`.
pub fn notify(cpu: &mut Cpu, module: u32, hwnd: u32, code: u32, result: u32) -> Option<u32> {
    let parent = parent_of(cpu, hwnd);
    let id = user(cpu).window(hwnd).map_or(0, |w| w.id);
    let vars = vec![parent, id & 0xFFFF | code << 16, hwnd, result];
    start(cpu, module, K_NOTIFY, vars, 0)
}

/// The steps of `notify`.
pub fn notify_step(cpu: &Cpu, t: &mut Task) -> Next {
    match t.step {
        0 => window::send(cpu, t.var(1), WM_COMMAND, t.var(2), t.var(3), 1),
        _ => Next::Done(t.var(4)),
    }
}

// The button's own tasks.

/// WM_PAINT, WM_PRINTCLIENT and painting at once (with GetDC).
const K_PAINT: u32 = 0;
/// An owner-drawn button's WM_ERASEBKGND.
const K_ERASE: u32 = 1;
const K_DOWN: u32 = 2;
const K_SPACE: u32 = 3;
const K_UP: u32 = 4;
const K_CAPTURE: u32 = 5;
const K_SETTEXT: u32 = 6;
const K_SETFOCUS: u32 = 7;
const K_KILLFOCUS: u32 = 8;
const K_CLICK: u32 = 9;
const K_SETCHECK: u32 = 10;

/// The steps painting starts at, in every kind of the button's task.
const STEP_PAINT: u16 = 20;

/// The variables of the button's own after the painting ones.
const V_A: usize = P_OWN;
const V_B: usize = P_OWN + 1;
/// The first window after a clicked radio button in its group.
const V_FIRST: usize = P_OWN + 2;

fn state_of(w: &window::Window) -> u32 {
    if w.extra.len() >= 2 {
        u16::from_le_bytes([w.extra[0], w.extra[1]]) as u32
    } else {
        w.control.button.state
    }
}

/// Whether the button `w` is checked, as BM_GETCHECK says.
pub fn is_checked(w: &window::Window) -> bool {
    state_of(w) & 3 != 0
}

fn button(cpu: &mut Cpu, hwnd: u32) -> Button {
    user(cpu)
        .window(hwnd)
        .map(|w| Button {
            state: state_of(w),
            ..w.control.button
        })
        .unwrap_or_default()
}

fn set_state(cpu: &mut Cpu, hwnd: u32, state: u32) {
    if let Some(w) = user(cpu).window_mut(hwnd) {
        if w.extra.len() >= 2 {
            w.extra[0..2].copy_from_slice(&(state as u16).to_le_bytes());
        } else {
            w.control.button.state = state;
        }
    }
}

fn style_of(cpu: &mut Cpu, hwnd: u32) -> u32 {
    user(cpu).window(hwnd).map_or(0, |w| w.style)
}

/// Whether the kind of button `kind` paints.
fn paints(kind: u32) -> bool {
    kind <= BS_AUTORADIOBUTTON || kind == BS_PUSHBOX || kind == BS_OWNERDRAW
}

/// Paint the button at once with `action`, if it is visible, and
/// return `result`.
fn repaint(cpu: &mut Cpu, hwnd: u32, action: u32, result: u32) -> Option<u32> {
    let kind = style_of(cpu, hwnd) & 0x0F;
    if !paints(kind) || !user(cpu).is_visible(hwnd) {
        return Some(result);
    }
    let mut vars = paint_vars(hwnd, 0, false, action);
    vars[P_RESULT - 1] = result;
    start(cpu, BUTTON, K_PAINT, vars, PAINT_SCRATCH)
}

/// In a task: paint the button at once with `action`, if it is
/// visible, and go on at `then` (0: return `result`).
fn repaint_then(cpu: &mut Cpu, t: &mut Task, action: u32, result: u32, then: u16) -> Next {
    let hwnd = t.var(P_HWND);
    t.set(P_RESULT, result);
    t.set(P_THEN, then as u32);
    let kind = style_of(cpu, hwnd) & 0x0F;
    if !paints(kind) || !user(cpu).is_visible(hwnd) {
        return finish(t);
    }
    t.set(P_HDC, 0);
    t.set(P_HOW, HOW_DC);
    t.set(P_ACTION, action);
    Next::call(0, &[], STEP_PAINT)
}

/// Start the task `kind` for `hwnd` with its own variables `own`.
fn begin(cpu: &mut Cpu, hwnd: u32, kind: u32, own: &[u32]) -> Option<u32> {
    let mut vars = paint_vars(hwnd, 0, false, ODA_DRAWENTIRE);
    vars.extend_from_slice(own);
    start(cpu, BUTTON, kind, vars, PAINT_SCRATCH)
}

fn in_client(cpu: &mut Cpu, hwnd: u32, lp: u32) -> bool {
    let (x, y) = (lp as u16 as i16 as i32, (lp >> 16) as u16 as i16 as i32);
    let r = client_rect(cpu, hwnd);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// Whether a button of the style `style` lets the mouse through
/// (WM_NCHITTEST's HTTRANSPARENT): a group box does.
pub fn transparent(style: u32) -> bool {
    style & 0x0F == BS_GROUPBOX
}

/// The Button class's window procedure.
pub fn button_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    let Some(w) = user(cpu).window(hwnd) else {
        return Some(0);
    };
    let style = w.style;
    let kind = style & 0x0F;
    let b = Button {
        state: state_of(w),
        ..w.control.button
    };
    match msg {
        WM_GETDLGCODE => Some(match kind {
            BS_USERBUTTON | BS_PUSHBUTTON => DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON,
            BS_DEFPUSHBUTTON => DLGC_BUTTON | DLGC_DEFPUSHBUTTON,
            BS_RADIOBUTTON | BS_AUTORADIOBUTTON => DLGC_BUTTON | DLGC_RADIOBUTTON,
            BS_GROUPBOX => DLGC_STATIC,
            _ => DLGC_BUTTON,
        }),
        WM_ENABLE => repaint(cpu, hwnd, ODA_DRAWENTIRE, 0),
        WM_CREATE => {
            set_state(cpu, hwnd, 0);
            // The button of Windows 2.x is a push button, but for a
            // program made for a version before 3.10, which draws it on
            // BN_PAINT, and before 4.0 where it has the later BS_ICON or
            // BS_BITMAP (fixtures/probe-button-settext).
            let since = if style & (BS_ICON | BS_BITMAP) == 0 {
                0x3_000A
            } else {
                0x4_0000
            };
            if kind == BS_USERBUTTON
                && window::instance_version(cpu, hwnd) >= since
                && let Some(w) = user(cpu).window_mut(hwnd)
            {
                w.style = style & !0x0F | BS_PUSHBUTTON;
            }
            Some(0)
        }
        WM_ERASEBKGND => {
            if kind == BS_OWNERDRAW {
                let mut vars = paint_vars(hwnd, wp, false, 0);
                vars[P_RESULT - 1] = 1;
                return start(cpu, BUTTON, K_ERASE, vars, 0);
            }
            Some(1)
        }
        WM_PAINT | WM_PRINTCLIENT => {
            if !paints(kind) {
                return defwnd::def_window_proc(cpu, args);
            }
            let vars = paint_vars(hwnd, wp, true, ODA_DRAWENTIRE);
            start(cpu, BUTTON, K_PAINT, vars, PAINT_SCRATCH)
        }
        WM_KEYDOWN => {
            if wp == VK_SPACE {
                return begin(cpu, hwnd, K_SPACE, &[]);
            }
            Some(0)
        }
        WM_LBUTTONDBLCLK
            if style & BS_NOTIFY != 0
                || matches!(kind, BS_RADIOBUTTON | BS_USERBUTTON | BS_OWNERDRAW) =>
        {
            notify(cpu, BUTTON, hwnd, BN_DOUBLECLICKED, 0)
        }
        WM_LBUTTONDBLCLK | WM_LBUTTONDOWN => begin(cpu, hwnd, K_DOWN, &[]),
        WM_KEYUP if wp != VK_SPACE => Some(0),
        WM_KEYUP | WM_LBUTTONUP => {
            let key = (msg == WM_KEYUP) as u32;
            begin(cpu, hwnd, K_UP, &[lp, key])
        }
        WM_CAPTURECHANGED => {
            if b.state & CAPTURED != 0 {
                let state = b.state & !PRESSED;
                set_state(cpu, hwnd, state);
                if state & HIGHLIGHTED != 0 {
                    return begin(cpu, hwnd, K_CAPTURE, &[]);
                }
            }
            Some(0)
        }
        WM_MOUSEMOVE => {
            if wp & MK_LBUTTON != 0 && user(cpu).input.capture == hwnd {
                let inside = in_client(cpu, hwnd, lp) as u32;
                return message::send_message(cpu, &[hwnd, BM_SETSTATE, inside, 0]);
            }
            Some(0)
        }
        WM_SETTEXT => begin(cpu, hwnd, K_SETTEXT, &[wp, lp]),
        WM_SETFONT => {
            if let Some(w) = user(cpu).window_mut(hwnd) {
                w.control.button.font = wp;
            }
            if lp != 0 {
                paint::invalidate_rect(cpu, &[hwnd, 0, 1]);
            }
            Some(0)
        }
        WM_GETFONT => Some(b.font),
        WM_SETFOCUS => {
            set_state(cpu, hwnd, b.state | HASFOCUS);
            begin(cpu, hwnd, K_SETFOCUS, &[])
        }
        WM_KILLFOCUS => {
            set_state(cpu, hwnd, b.state & !HASFOCUS);
            begin(cpu, hwnd, K_KILLFOCUS, &[b.state])
        }
        WM_SYSCOLORCHANGE => {
            paint::invalidate_rect(cpu, &[hwnd, 0, 0]);
            Some(0)
        }
        BM_SETSTYLE => {
            if let Some(w) = user(cpu).window_mut(hwnd) {
                w.style = (w.style & !0x0F) | (wp & 0x0F);
            }
            if lp != 0 {
                paint::invalidate_rect(cpu, &[hwnd, 0, 1]);
            }
            Some(0)
        }
        BM_CLICK => begin(cpu, hwnd, K_CLICK, &[]),
        BM_SETIMAGE => {
            let fits = match style & (BS_BITMAP | BS_ICON) {
                BS_BITMAP => wp == IMAGE_BITMAP,
                BS_ICON => wp == IMAGE_ICON,
                _ => false,
            };
            if !fits {
                return Some(0);
            }
            if let Some(w) = user(cpu).window_mut(hwnd) {
                w.control.button.image = lp;
            }
            paint::invalidate_rect(cpu, &[hwnd, 0, 0]);
            Some(b.image)
        }
        BM_GETIMAGE => Some(b.image),
        BM_GETCHECK => Some(b.state & 3),
        BM_SETCHECK => begin(cpu, hwnd, K_SETCHECK, &[wp]),
        BM_GETSTATE => Some(b.state),
        BM_SETSTATE => {
            let state = if wp != 0 {
                b.state | HIGHLIGHTED
            } else {
                b.state & !HIGHLIGHTED
            };
            set_state(cpu, hwnd, state);
            repaint(cpu, hwnd, ODA_SELECT, 0)
        }
        WM_NCHITTEST if transparent(style) => Some(HTTRANSPARENT),
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// The steps of the button's tasks.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let k = kind(t);
    if k == K_NOTIFY {
        return notify_step(cpu, t);
    }
    if t.step >= STEP_PAINT {
        return paint_step(cpu, t, value);
    }
    let hwnd = t.var(P_HWND);
    match k {
        K_ERASE => erase_step(cpu, t, value),
        K_PAINT => Next::call(0, &[], STEP_PAINT),
        K_DOWN => match t.step {
            0 => Next::call(address_of(cpu, "SetCapture"), &[hwnd], 1),
            1 => Next::call(address_of(cpu, "SetFocus"), &[hwnd], 2),
            2 => {
                let state = button(cpu, hwnd).state;
                set_state(cpu, hwnd, state | PRESSED);
                window::send(cpu, hwnd, BM_SETSTATE, 1, 0, 3)
            }
            _ => Next::Done(0),
        },
        K_SPACE => match t.step {
            0 => window::send(cpu, hwnd, BM_SETSTATE, 1, 0, 1),
            1 => {
                let state = button(cpu, hwnd).state;
                set_state(cpu, hwnd, state | CAPTURED);
                Next::call(address_of(cpu, "SetCapture"), &[hwnd], 2)
            }
            _ => Next::Done(0),
        },
        K_UP => up_step(cpu, t, value),
        K_CAPTURE => match t.step {
            0 => window::send(cpu, hwnd, BM_SETSTATE, 0, 0, 1),
            _ => Next::Done(0),
        },
        K_SETTEXT => settext_step(cpu, t, value),
        K_SETFOCUS => match t.step {
            0 => repaint_then(cpu, t, ODA_FOCUS, 0, 1),
            1 if style_of(cpu, hwnd) & BS_NOTIFY != 0 => notify_from(cpu, t, BN_SETFOCUS, 2),
            1 | 2 if focus_clicks(cpu, hwnd) => notify_from(cpu, t, BN_CLICKED, 3),
            _ => Next::Done(0),
        },
        K_KILLFOCUS => match t.step {
            0 => repaint_then(cpu, t, ODA_FOCUS, 0, 1),
            1 => {
                if t.var(V_A) & CAPTURED != 0 && user(cpu).input.capture == hwnd {
                    return Next::call(address_of(cpu, "ReleaseCapture"), &[], 2);
                }
                Next::call(0, &[], 2)
            }
            2 if style_of(cpu, hwnd) & BS_NOTIFY != 0 => notify_from(cpu, t, BN_KILLFOCUS, 3),
            _ => {
                paint::invalidate_rect(cpu, &[hwnd, 0, 0]);
                Next::Done(0)
            }
        },
        K_CLICK => match t.step {
            0 => window::send(cpu, hwnd, WM_LBUTTONDOWN, 0, 0, 1),
            1 => window::send(cpu, hwnd, WM_LBUTTONUP, 0, 0, 2),
            _ => Next::Done(0),
        },
        K_SETCHECK => setcheck_step(cpu, t),
        _ => Next::Done(0),
    }
}

/// Whether WM_SETFOCUS makes the button send BN_CLICKED: a radio button of
/// either kind that isn't checked does so on Windows 98 SE, but when a
/// mouse press, which captures the mouse first, gives it the focus
/// (`fixtures/probe-dialog-arrows`, radio.c). That is how a program with
/// BS_RADIOBUTTONs learns of the choice made with an arrow key.
fn focus_clicks(cpu: &mut Cpu, hwnd: u32) -> bool {
    matches!(style_of(cpu, hwnd) & 0x0F, BS_RADIOBUTTON | BS_AUTORADIOBUTTON)
        && button(cpu, hwnd).state & CHECKED == 0
        && user(cpu).input.capture != hwnd
}

/// In a task: send the parent WM_COMMAND with `code`, going on at
/// `next`.
fn notify_from(cpu: &mut Cpu, t: &Task, code: u32, next: u16) -> Next {
    let hwnd = t.var(P_HWND);
    let parent = parent_of(cpu, hwnd);
    let id = user(cpu).window(hwnd).map_or(0, |w| w.id);
    window::send(
        cpu,
        parent,
        WM_COMMAND,
        id & 0xFFFF | code << 16,
        hwnd,
        next,
    )
}

/// The most windows a radio button's click goes to, in case the group
/// changes meanwhile and never comes back to it.
const MAX_GROUP: u32 = 0x4000;

/// WM_LBUTTONUP, or WM_KEYUP of the space bar: the click.
fn up_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(P_HWND);
    match t.step {
        0 => {
            let state = button(cpu, hwnd).state;
            if state & CAPTURED == 0 {
                return Next::Done(0);
            }
            if state & HIGHLIGHTED == 0 {
                set_state(cpu, hwnd, state & !PRESSED);
                return Next::call(address_of(cpu, "ReleaseCapture"), &[], 9);
            }
            // Send BM_SETSTATE(0) before clearing capture bits, matching
            // Windows 98 SE (fixtures/probe-button-extra: sub_seen up_w0=0064).
            window::send(cpu, hwnd, BM_SETSTATE, 0, 0, 1)
        }
        1 => {
            let state = button(cpu, hwnd).state;
            set_state(cpu, hwnd, state & !PRESSED);
            Next::call(address_of(cpu, "ReleaseCapture"), &[], 2)
        }
        2 => {
            if t.var(V_B) == 0 && !in_client(cpu, hwnd, t.var(V_A)) {
                return Next::Done(0);
            }
            let state = button(cpu, hwnd).state;
            match style_of(cpu, hwnd) & 0x0F {
                BS_AUTOCHECKBOX => {
                    let check = (state & CHECKED == 0) as u32;
                    window::send(cpu, hwnd, BM_SETCHECK, check, 0, 3)
                }
                BS_AUTORADIOBUTTON => {
                    t.set(V_A, hwnd);
                    t.set(V_B, 0);
                    Next::call(0, &[], 4)
                }
                BS_AUTO3STATE => {
                    let check = if state & THREE_STATE != 0 {
                        0
                    } else {
                        (state & 3) + 1
                    };
                    window::send(cpu, hwnd, BM_SETCHECK, check, 0, 3)
                }
                _ => Next::call(0, &[], 3),
            }
        }
        3 => notify_from(cpu, t, BN_CLICKED, 9),
        // An auto radio button's click goes once around its group, from the
        // button itself. It checks this one and unchecks the others that
        // say they are radio buttons (fixtures/probe-radio-group).
        4 => window::send(cpu, t.var(V_A), WM_GETDLGCODE, 0, 0, 5),
        5 if value & DLGC_RADIOBUTTON != 0 => {
            let at = t.var(V_A);
            window::send(cpu, at, BM_SETCHECK, u32::from(at == hwnd), 0, 6)
        }
        5 | 6 => {
            let (at, count) = (t.var(V_A), t.var(V_B) + 1);
            let next = match window::is_child_style(style_of(cpu, hwnd)) {
                true => {
                    let parent = parent_of(cpu, hwnd);
                    dialog::next_group_item(user(cpu), parent, at, false)
                }
                false => 0,
            };
            if count == 1 {
                t.set(V_FIRST, next);
            }
            // A button that is disabled or hidden isn't in the walk, which
            // then comes back to the first window after it.
            let round = count > 1 && next == t.var(V_FIRST);
            if next == 0 || next == hwnd || round || count > MAX_GROUP {
                return Next::call(0, &[], 3);
            }
            t.set(V_A, next);
            t.set(V_B, count);
            Next::call(0, &[], 4)
        }
        _ => Next::Done(0),
    }
}

/// Select the button's font, if it has one, into the DC of its painting:
/// after its parent was asked for the colors
/// (fixtures/probe-button-settext).
fn select_font(cpu: &mut Cpu, t: &mut Task) {
    let (hwnd, hdc) = (t.var(P_HWND), t.var(P_HDC));
    let font = button(cpu, hwnd).font;
    // A save state can have it selected before.
    if font != 0 && t.var(P_FONT) == 0 {
        let old = gdi32::dc::select_object(cpu, &[hdc, font]).unwrap_or(0);
        t.set(P_FONT, old);
    }
}

/// The message that asks the parent of the button `hwnd`, which has the
/// style `style`, for its colors: WM_CTLCOLORBTN for each kind that is a
/// push button or drawn by its parent, and for every kind made with the
/// instance of a program for a version of Windows before 4.0
/// (fixtures/probe-button-settext).
fn color_message(cpu: &mut Cpu, hwnd: u32, style: u32) -> u32 {
    let kind = style & 0x0F;
    let push = kind <= BS_DEFPUSHBUTTON || style & BS_PUSHLIKE != 0;
    let button =
        kind != BS_GROUPBOX && (push || kind == BS_USERBUTTON || kind == BS_OWNERDRAW);
    if button || window::instance_version(cpu, hwnd) < 0x4_0000 {
        WM_CTLCOLORBTN
    } else {
        WM_CTLCOLORSTATIC
    }
}

/// WM_SETTEXT: DefWindowProcA sets the text, and the button is painted at
/// once, all of it. Only a group box, whose painting leaves its inside
/// alone, clears its old label before that, and is painted once more
/// later for the place it had. A hidden button asks its parent for
/// nothing (fixtures/probe-button-settext).
fn settext_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(P_HWND);
    match t.step {
        0 => {
            let group = style_of(cpu, hwnd) & 0x0F == BS_GROUPBOX;
            if !group || !user(cpu).is_visible(hwnd) {
                return Next::call(0, &[], 2);
            }
            let hdc = paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
            t.set(P_HDC, hdc);
            if hdc == 0 {
                return Next::call(0, &[], 2);
            }
            let parent = parent_of(cpu, hwnd);
            let msg = color_message(cpu, hwnd, BS_GROUPBOX);
            window::send(cpu, parent, msg, hdc, hwnd, 1)
        }
        1 => {
            let hdc = t.var(P_HDC);
            let brush = if value != 0 {
                value
            } else {
                let parent = parent_of(cpu, hwnd);
                let msg = color_message(cpu, hwnd, BS_GROUPBOX);
                default_color(cpu, parent, hdc, msg)
            };
            // The DC reaches over the parent (CS_PARENTDC), and nothing
            // clips a label longer than its box to the box: Windows clears
            // the parent beside it too, and leaves it so.
            select_font(cpu, t);
            let style = style_of(cpu, hwnd);
            if let Some(back) = group_back(cpu, hwnd, hdc, style) {
                paint::fill(cpu, hdc, back, brush);
                paint::erase_area(cpu, hwnd, back);
            }
            if t.var(P_FONT) != 0 {
                gdi32::dc::select_object(cpu, &[hdc, t.var(P_FONT)]);
                t.set(P_FONT, 0);
            }
            paint::release_dc(cpu, &[hwnd, hdc]);
            t.set(P_HDC, 0);
            Next::call(0, &[], 2)
        }
        2 => {
            let args = [hwnd, WM_SETTEXT, t.var(V_A), t.var(V_B)];
            Next::call(address_of(cpu, "DefWindowProcA"), &args, 3)
        }
        _ => repaint_then(cpu, t, ODA_DRAWENTIRE, 1, 0),
    }
}

/// BM_SETCHECK: a radio button's WS_TABSTOP follows the check. The other
/// buttons of its group keep theirs, for an auto radio button too: only a
/// click unchecks them (fixtures/probe-radio-group).
fn setcheck_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hwnd = t.var(P_HWND);
    let style = style_of(cpu, hwnd);
    let kind = style & 0x0F;
    match t.step {
        0 => {
            let max = match kind {
                BS_CHECKBOX | BS_AUTOCHECKBOX | BS_RADIOBUTTON | BS_AUTORADIOBUTTON => CHECKED,
                BS_3STATE | BS_AUTO3STATE => THREE_STATE,
                _ => 0,
            };
            let check = t.var(V_A).min(max);
            t.set(V_A, check);
            if matches!(kind, BS_RADIOBUTTON | BS_AUTORADIOBUTTON)
                && let Some(w) = user(cpu).window_mut(hwnd)
            {
                if check != 0 {
                    w.style |= WS_TABSTOP;
                } else {
                    w.style &= !WS_TABSTOP;
                }
            }
            let state = button(cpu, hwnd).state;
            if state & 3 != check {
                set_state(cpu, hwnd, (state & !3) | check);
                return repaint_then(cpu, t, ODA_SELECT, 0, 1);
            }
            Next::call(0, &[], 1)
        }
        _ => Next::Done(0),
    }
}

/// An owner-drawn button's WM_ERASEBKGND: the client area in the
/// WM_CTLCOLORBTN brush.
fn erase_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (hwnd, hdc) = (t.var(P_HWND), t.var(P_HDC));
    match t.step {
        0 => {
            let parent = parent_of(cpu, hwnd);
            window::send(cpu, parent, WM_CTLCOLORBTN, hdc, hwnd, 1)
        }
        _ => {
            let brush = if value != 0 {
                value
            } else {
                let parent = parent_of(cpu, hwnd);
                default_color(cpu, parent, hdc, WM_CTLCOLORBTN)
            };
            let r = client_rect(cpu, hwnd);
            paint::fill(cpu, hdc, r, brush);
            Next::Done(1)
        }
    }
}

/// The painting steps, `STEP_PAINT` on.
fn paint_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(P_HWND);
    let Some(w) = user(cpu).window(hwnd) else {
        return Next::Done(t.var(P_RESULT));
    };
    let style = w.style;
    let b = Button {
        state: state_of(w),
        ..w.control.button
    };
    let kind = style & 0x0F;
    let push = kind <= BS_DEFPUSHBUTTON || style & BS_PUSHLIKE != 0;
    match t.step - STEP_PAINT {
        0 => open(cpu, t, STEP_PAINT + 1),
        1 => {
            let hdc = if kind == BS_GROUPBOX {
                // A label longer than its box goes past it.
                t.set(P_CLIP, UNCLIPPED);
                opened(t, value)
            } else {
                prepare(cpu, t, value, 0)
            };
            if hdc == 0 {
                return close(cpu, t, STEP_PAINT + 4);
            }
            if t.var(P_HOW) != HOW_DC {
                let old = gdi32::dc::set_bk_mode(cpu, &[hdc, OPAQUE]).unwrap_or(0);
                t.set(P_MODE, old);
            }
            let msg = color_message(cpu, hwnd, style);
            let parent = parent_of(cpu, hwnd);
            window::send(cpu, parent, msg, hdc, hwnd, STEP_PAINT + 2)
        }
        2 => {
            let hdc = t.var(P_HDC);
            let action = t.var(P_ACTION);
            let brush = if value != 0 {
                value
            } else {
                let msg = color_message(cpu, hwnd, style);
                let parent = parent_of(cpu, hwnd);
                default_color(cpu, parent, hdc, msg)
            };
            select_font(cpu, t);
            match kind {
                BS_OWNERDRAW => {
                    let dis = t.scratch + DRAWITEM;
                    write_draw_item(cpu, hwnd, hdc, dis, action, b.state, style);
                    let parent = parent_of(cpu, hwnd);
                    let id = user(cpu).window(hwnd).map_or(0, |w| w.id);
                    return window::send(cpu, parent, WM_DRAWITEM, id, dis, STEP_PAINT + 3);
                }
                BS_USERBUTTON => {
                    // Its parent draws it, but for the background of the
                    // whole and the rectangle of the focus.
                    let rc = client_rect(cpu, hwnd);
                    let whole = action == ODA_DRAWENTIRE;
                    if whole && style & BS_PUSHLIKE == 0 {
                        paint::fill(cpu, hdc, rc, brush);
                    }
                    let shown = style & (BS_ICON | BS_BITMAP) == 0
                        || label_rect(cpu, hwnd, hdc, rc, style).is_some();
                    if shown && (action == ODA_FOCUS || whole && b.state & HASFOCUS != 0) {
                        let r = if push { push_focus(rc) } else { rc };
                        focus_rect(cpu, hdc, r);
                    }
                    let code = match action {
                        // WM_SETFOCUS and WM_KILLFOCUS tell of the focus,
                        // for a button with BS_NOTIFY.
                        ODA_FOCUS => return close(cpu, t, STEP_PAINT + 4),
                        ODA_SELECT if b.state & HIGHLIGHTED != 0 => BN_HILITE,
                        ODA_SELECT => BN_UNHILITE,
                        _ if style & WS_DISABLED != 0 => {
                            return notify_from(cpu, t, BN_PAINT, STEP_PAINT + 5);
                        }
                        _ => BN_PAINT,
                    };
                    return notify_from(cpu, t, code, STEP_PAINT + 3);
                }
                // Pressed, or as it gets the focus, it stays as it is.
                BS_GROUPBOX if action != ODA_DRAWENTIRE => {}
                BS_GROUPBOX => paint_group(cpu, hwnd, hdc, brush, style),
                // Pressed and let go, it is drawn as a push button.
                BS_PUSHBOX if action == ODA_SELECT => {
                    paint_push(cpu, hwnd, hdc, action, style, b.state)
                }
                BS_PUSHBOX => paint_check(cpu, hwnd, hdc, action, brush, style, b.state),
                _ if push => paint_push(cpu, hwnd, hdc, action, style, b.state),
                _ => paint_check(cpu, hwnd, hdc, action, brush, style, b.state),
            }
            close(cpu, t, STEP_PAINT + 4)
        }
        3 => close(cpu, t, STEP_PAINT + 4),
        // A disabled user button painted whole.
        5 => notify_from(cpu, t, BN_DISABLE, STEP_PAINT + 3),
        _ => finish(t),
    }
}

/// Fill the DRAWITEMSTRUCT at `at` for an owner-drawn button.
fn write_draw_item(
    cpu: &mut Cpu,
    hwnd: u32,
    hdc: u32,
    at: u32,
    action: u32,
    state: u32,
    style: u32,
) {
    let id = user(cpu).window(hwnd).map_or(0, |w| w.id);
    let item_state = if state & HASFOCUS != 0 { ODS_FOCUS } else { 0 }
        | if state & HIGHLIGHTED != 0 {
            ODS_SELECTED
        } else {
            0
        }
        | if style & WS_DISABLED != 0 {
            ODS_DISABLED
        } else {
            0
        };
    let r = client_rect(cpu, hwnd);
    let words = [
        ODT_BUTTON,
        id,
        0,
        action,
        item_state,
        hwnd,
        hdc,
        r.left as u32,
        r.top as u32,
        r.right as u32,
        r.bottom as u32,
        0,
    ];
    crate::win32::user32::write_words(cpu, at, &words);
}

/// The DrawText flags of the label for the style (BUTTON_BStoDT).
fn text_flags(style: u32, ex: u32) -> u32 {
    let mut style = style;
    let mut flags = DT_NOCLIP;
    if style & BS_PUSHLIKE != 0 {
        style &= !0x0F;
    }
    if style & BS_MULTILINE == 0 {
        flags |= DT_SINGLELINE;
    } else {
        flags |= DT_WORDBREAK;
    }
    match style & BS_CENTER {
        BS_LEFT => {}
        BS_RIGHT => flags |= DT_RIGHT,
        BS_CENTER => flags |= DT_CENTER,
        _ => {
            if style & 0x0F <= BS_DEFPUSHBUTTON {
                flags |= DT_CENTER;
            }
        }
    }
    if ex & WS_EX_RIGHT != 0 {
        flags = DT_RIGHT | (flags & !DT_CENTER);
    }
    if style & 0x0F != BS_GROUPBOX {
        match style & BS_VCENTER {
            BS_TOP => {}
            BS_BOTTOM => flags |= DT_BOTTOM,
            _ => flags |= DT_VCENTER,
        }
    } else {
        flags |= DT_SINGLELINE;
    }
    flags
}

/// The rectangle in `rc` of the label that a button of the style `style`
/// shows, and its DrawText flags (BUTTON_CalcLabelRect), or None when there
/// is no label.
fn label_rect(
    cpu: &mut Cpu,
    hwnd: u32,
    hdc: u32,
    rc: Rect,
    style: u32,
) -> Option<(u32, Rect)> {
    let w = user(cpu).window(hwnd)?;
    let ex = w.ex_style;
    let label = w.text.clone();
    let image = w.control.button.image;
    let flags = text_flags(style, ex);
    let mut r = rc;
    match style & (BS_ICON | BS_BITMAP) {
        0 => {
            if label.is_empty() {
                return None;
            }
            text::draw_text_bytes(cpu, hdc, &label, &mut r, flags | DT_CALCRECT);
        }
        BS_ICON => {
            let icon = resource::icon(cpu, image)?;
            r.right = r.left + icon.width;
            r.bottom = r.top + icon.height;
        }
        BS_BITMAP => {
            let (w, h) = gdi32::gdi(cpu).bitmap(image).map(|b| (b.width, b.height))?;
            r.right = r.left + w;
            r.bottom = r.top + h;
        }
        _ => return None,
    }
    match flags & (DT_CENTER | DT_RIGHT) {
        DT_CENTER => {
            let n = r.width();
            r.left = rc.left + (rc.width() - n) / 2;
            r.right = r.left + n;
        }
        DT_RIGHT => {
            let n = r.width();
            r.right = rc.right - 1;
            r.left = r.right - n;
        }
        _ => {
            r.left += 1;
            r.right += 1;
        }
    }
    match flags & (DT_VCENTER | DT_BOTTOM) {
        DT_VCENTER => {
            let n = r.height();
            r.top = rc.top + (rc.height() - n) / 2;
            r.bottom = r.top + n;
        }
        DT_BOTTOM => {
            let n = r.height();
            r.bottom = rc.bottom - 1;
            r.top = r.bottom - n;
        }
        _ => {
            r.top += 1;
            r.bottom += 1;
        }
    }
    Some((flags, r))
}

/// Draw the label in `r` (BUTTON_DrawLabel): a disabled button's text
/// embossed, as DrawState's DSS_DISABLED does.
fn draw_label(cpu: &mut Cpu, hwnd: u32, hdc: u32, flags: u32, r: Rect) {
    let Some(w) = user(cpu).window(hwnd) else {
        return;
    };
    let (style, label, b) = (
        w.style,
        w.text.clone(),
        Button {
            state: state_of(w),
            ..w.control.button
        },
    );
    let enabled = style & WS_DISABLED == 0;
    match style & (BS_ICON | BS_BITMAP) {
        0 => {
            let gray = style & BS_PUSHLIKE != 0 && b.state & THREE_STATE != 0;
            if enabled {
                let old = if gray {
                    let c = user(cpu).color(COLOR_GRAYTEXT);
                    gdi32::dc::set_text_color(cpu, &[hdc, c])
                } else {
                    None
                };
                let mut r = r;
                text::draw_text_bytes(cpu, hdc, &label, &mut r, flags);
                if let Some(old) = old {
                    gdi32::dc::set_text_color(cpu, &[hdc, old]);
                }
                return;
            }
            let mode = gdi32::dc::set_bk_mode(cpu, &[hdc, TRANSPARENT]).unwrap_or(0);
            let light = user(cpu).color(COLOR_BTNHIGHLIGHT);
            let old = gdi32::dc::set_text_color(cpu, &[hdc, light]).unwrap_or(0);
            let mut moved = r.offset(1, 1);
            text::draw_text_bytes(cpu, hdc, &label, &mut moved, flags);
            let dark = user(cpu).color(COLOR_BTNSHADOW);
            gdi32::dc::set_text_color(cpu, &[hdc, dark]);
            let mut r = r;
            text::draw_text_bytes(cpu, hdc, &label, &mut r, flags);
            gdi32::dc::set_text_color(cpu, &[hdc, old]);
            if mode != 0 {
                gdi32::dc::set_bk_mode(cpu, &[hdc, mode]);
            }
        }
        BS_ICON => {
            if let Some(icon) = resource::icon(cpu, b.image) {
                let size = (icon.width, icon.height);
                paint::draw_icon_at(cpu, hdc, (r.left, r.top), b.image, size, DI_NORMAL);
            }
        }
        BS_BITMAP => {
            text::draw_bitmap(cpu, hdc, b.image, (r.left, r.top), (0, 0));
        }
        _ => {}
    }
}

/// Where a push button in `rc` shows that it has the focus.
fn push_focus(rc: Rect) -> Rect {
    Rect::new(rc.left + 2, rc.top + 2, rc.right - 2, rc.bottom - 2)
}

/// A push button, or a check box or radio button with BS_PUSHLIKE
/// (PB_Paint).
fn paint_push(cpu: &mut Cpu, hwnd: u32, hdc: u32, action: u32, style: u32, state: u32) {
    let mut rc = client_rect(cpu, hwnd);
    let pushed = state & HIGHLIGHTED != 0;
    let default = style & 0x0F == BS_DEFPUSHBUTTON;
    let mode = gdi32::dc::set_bk_mode(cpu, &[hdc, TRANSPARENT]).unwrap_or(0);
    if default {
        if action != ODA_FOCUS {
            // Rectangle with the window frame's pen and the face's
            // brush.
            paint::fill_color(cpu, hdc, rc, COLOR_WINDOWFRAME);
            let inner = Rect::new(rc.left + 1, rc.top + 1, rc.right - 1, rc.bottom - 1);
            paint::fill_color(cpu, hdc, inner, COLOR_BTNFACE);
        }
        rc = Rect::new(rc.left + 1, rc.top + 1, rc.right - 1, rc.bottom - 1);
    }
    let mut focus = true;
    if action != ODA_FOCUS {
        let mut flags = DFCS_BUTTONPUSH;
        if style & BS_FLAT != 0 {
            flags |= DFCS_MONO;
        } else if pushed {
            flags |= if default { DFCS_FLAT } else { DFCS_PUSHED };
        }
        if state & (CHECKED | THREE_STATE) != 0 {
            flags |= DFCS_CHECKED;
        }
        paint::frame_control(cpu, hdc, rc, DFC_BUTTON, flags);
        match label_rect(cpu, hwnd, hdc, rc, style) {
            Some((flags, r)) => {
                let r = if pushed { r.offset(1, 1) } else { r };
                let text = user(cpu).color(COLOR_BTNTEXT);
                let old = gdi32::dc::set_text_color(cpu, &[hdc, text]).unwrap_or(0);
                draw_label(cpu, hwnd, hdc, flags, r);
                gdi32::dc::set_text_color(cpu, &[hdc, old]);
            }
            None => focus = false,
        }
    } else if style & (BS_ICON | BS_BITMAP) != 0 {
        focus = label_rect(cpu, hwnd, hdc, rc, style).is_some();
    }
    if focus && (action == ODA_FOCUS || state & HASFOCUS != 0) {
        focus_rect(cpu, hdc, push_focus(rc));
    }
    if mode != 0 {
        gdi32::dc::set_bk_mode(cpu, &[hdc, mode]);
    }
}

/// A check box or a radio button (CB_Paint), or a BS_PUSHBOX, which is a
/// label alone, and with BS_PUSHLIKE has no background and a push button's
/// rectangle for the focus (fixtures/probe-button-settext).
fn paint_check(
    cpu: &mut Cpu,
    hwnd: u32,
    hdc: u32,
    action: u32,
    brush: u32,
    style: u32,
    state: u32,
) {
    let client = client_rect(cpu, hwnd);
    let (mut rbox, mut rtext) = (client, client);
    let boxed = style & 0x0F != BS_PUSHBOX;
    if !boxed {
        // The label takes the whole client area.
    } else if style & BS_LEFTTEXT != 0 {
        rtext.right -= CHECK_SIZE + 4;
        rbox.left = rbox.right - CHECK_SIZE;
    } else {
        rtext.left += CHECK_SIZE + 4;
        rbox.right = CHECK_SIZE;
    }
    if action == ODA_SELECT {
        paint::fill(cpu, hdc, rbox, brush);
    }
    if action == ODA_DRAWENTIRE && (boxed || style & BS_PUSHLIKE == 0) {
        paint::fill(cpu, hdc, client, brush);
    }
    let area = rtext;
    let label = label_rect(cpu, hwnd, hdc, rtext, style);
    if let Some((_, r)) = label {
        rtext = r;
        rbox.top = r.top;
        rbox.bottom = r.bottom;
    }
    if boxed && (action == ODA_DRAWENTIRE || action == ODA_SELECT) {
        let kind = style & 0x0F;
        let mut flags = if kind == BS_RADIOBUTTON || kind == BS_AUTORADIOBUTTON {
            DFCS_BUTTONRADIO
        } else if state & THREE_STATE != 0 {
            DFCS_BUTTON3STATE
        } else {
            DFCS_BUTTONCHECK
        };
        if state & (CHECKED | THREE_STATE) != 0 {
            flags |= DFCS_CHECKED;
        }
        if state & HIGHLIGHTED != 0 {
            flags |= DFCS_PUSHED;
        }
        if style & WS_DISABLED != 0 {
            flags |= DFCS_INACTIVE;
        }
        let delta = rbox.height() - CHECK_SIZE;
        if style & BS_VCENTER == BS_TOP {
            if delta > 0 {
                rbox.bottom = rbox.top + CHECK_SIZE;
            } else {
                rbox.top -= -delta / 2 + 1;
                rbox.bottom = rbox.top + CHECK_SIZE;
            }
        } else if style & BS_VCENTER == BS_BOTTOM {
            if delta > 0 {
                rbox.top = rbox.bottom - CHECK_SIZE;
            } else {
                rbox.bottom += -delta / 2 + 1;
                rbox.top = rbox.bottom - CHECK_SIZE;
            }
        } else if delta > 0 {
            rbox.bottom -= delta / 2 + 1;
            rbox.top = rbox.bottom - CHECK_SIZE;
        } else if delta < 0 {
            rbox.top -= -delta / 2 + 1;
            rbox.bottom = rbox.top + CHECK_SIZE;
        }
        paint::frame_control(cpu, hdc, rbox, DFC_BUTTON, flags);
    }
    let Some((flags, _)) = label else {
        return;
    };
    if action == ODA_DRAWENTIRE {
        draw_label(cpu, hwnd, hdc, flags, rtext);
    }
    // DrawFocusRect inverts. A change of the check leaves the label and the
    // rectangle on it as they are (`fixtures/probe-dialog-arrows`,
    // focusr.c).
    if action == ODA_FOCUS || action == ODA_DRAWENTIRE && state & HASFOCUS != 0 {
        let r = Rect::new(rtext.left - 1, rtext.top, rtext.right + 1, rtext.bottom);
        let r = match style & BS_PUSHLIKE {
            0 => r.intersect(&area),
            _ => push_focus(client),
        };
        focus_rect(cpu, hdc, r);
    }
}

/// A group box (GB_Paint): an etched frame, its top through the middle
/// of the label.
fn paint_group(cpu: &mut Cpu, hwnd: u32, hdc: u32, brush: u32, style: u32) {
    let rc = client_rect(cpu, hwnd);
    let height = gdi32::font::metrics(cpu, hdc).map_or(16, |m| m.height);
    let mut frame = rc;
    frame.top += height / 2 - 1;
    let flat = if style & BS_FLAT != 0 { BF_FLAT } else { 0 };
    paint::edge(cpu, hdc, frame, EDGE_ETCHED, BF_RECT | flat);
    if let Some(back) = group_back(cpu, hwnd, hdc, style) {
        paint::fill(cpu, hdc, back, brush);
    }
    let inner = group_inner(cpu, hwnd);
    if let Some((flags, r)) = label_rect(cpu, hwnd, hdc, inner, style) {
        draw_label(cpu, hwnd, hdc, flags, r);
    }
}

/// The part of the group box `hwnd` that its label goes in.
fn group_inner(cpu: &mut Cpu, hwnd: u32) -> Rect {
    let rc = client_rect(cpu, hwnd);
    Rect::new(rc.left + 7, rc.top - 1, rc.right - 7, rc.bottom + 1)
}

/// The place that a group box of the style `style` clears for its label:
/// that of its text, for one that shows an image too. None without a text.
fn group_back(cpu: &mut Cpu, hwnd: u32, hdc: u32, style: u32) -> Option<Rect> {
    let inner = group_inner(cpu, hwnd);
    let (_, r) = label_rect(cpu, hwnd, hdc, inner, style & !(BS_ICON | BS_BITMAP))?;
    Some(Rect::new(r.left - 1, r.top, r.right + 1, r.bottom + 1))
}

/// Migrate pre-PR save states that stored button state in `control.button.state`
/// while leaving `extra[0..2]` zero. Since `set_state` never writes
/// `control.button.state` when `extra.len() >= 2`, a non-zero value there can
/// only come from an older save state.
pub(crate) fn mend_extra_state(w32: &mut crate::win32::Win32) {
    for w in w32.user.windows.iter_mut().flatten() {
        if w.extra.len() >= 2 && w.control.button.state != 0 {
            if w.extra[0..2] == [0, 0] {
                w.extra[0..2].copy_from_slice(&(w.control.button.state as u16).to_le_bytes());
            }
            w.control.button.state = 0;
        }
    }
}

crate::state_fields!(Button { state, font, image });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_buttons_center_their_text() {
        let f = text_flags(BS_PUSHBUTTON, 0);
        assert_eq!(f & (DT_CENTER | DT_RIGHT), DT_CENTER);
        assert_ne!(f & DT_VCENTER, 0);
        assert_ne!(f & DT_SINGLELINE, 0);
    }

    #[test]
    fn check_boxes_put_their_text_left() {
        let f = text_flags(BS_AUTOCHECKBOX, 0);
        assert_eq!(f & (DT_CENTER | DT_RIGHT), 0);
        let f = text_flags(BS_AUTOCHECKBOX | BS_RIGHT | BS_MULTILINE, 0);
        assert_eq!(f & (DT_CENTER | DT_RIGHT), DT_RIGHT);
        assert_ne!(f & DT_WORDBREAK, 0);
    }

    #[test]
    fn group_boxes_have_one_line_at_the_top() {
        let f = text_flags(BS_GROUPBOX | BS_VCENTER, 0);
        assert_eq!(f & (DT_VCENTER | DT_BOTTOM), 0);
        assert_ne!(f & DT_SINGLELINE, 0);
    }

    #[test]
    fn a_push_box_paints() {
        assert!(!paints(0xC));
        assert!(paints(BS_PUSHBOX));
        assert!(paints(BS_OWNERDRAW));
        assert!(paints(BS_AUTORADIOBUTTON));
    }
}
