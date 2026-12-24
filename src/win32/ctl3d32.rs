//! CTL3D32.DLL: Microsoft's 3D controls for dialogs, of version 2.31 as
//! Windows 98 SE has it. Programs from before Windows 95's look give their
//! dialogs a gray face and sunken controls with it. The Wise installer of
//! 1998 loads it and paints its pages in the button color only when it
//! finds Ctl3dRegister.
//!
//! A control gets a window procedure of this DLL, which calls the
//! control's own and then draws the frame. What gets one, and where the
//! frames' lines are, is what `fixtures/probe-ctl3d` logged on Windows 98
//! SE. The drawing and the code here are this project's own.
//!
//! The functions the probe called are here. The window procedures the DLL
//! exports, Ctl3dDlgProc and Ctl3dSetStyle aren't. Most programs bring a
//! copy of the DLL, which is loaded in this one's place
//! (`loader::supplied_wins`). It was seen on Windows 98 SE alone, so the DLL
//! is there only under Windows 98 (`loader::from_windows_98`).

use super::comctl32::gfx::{self, COLOR_BTNFACE, COLOR_BTNTEXT};
use super::gdi32::Rect;
use super::stubs::{self, Api, Conv, Dll};
use super::task::{self, Next, Task};
use super::user32::{self, class, defwnd, message, paint, window};
use crate::bus::Bus;
use crate::cpu::Cpu;

/// The W32 section's version that keeps `State`.
pub const SAVED: u16 = 234;

pub static DLL: Dll = Dll {
    name: "CTL3D32.DLL",
    base: 0xBF24_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: Some(term),
    vtables: &[],
    resources: None,
};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: stubs::Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The procedures that dialogs and controls get. Windows' DLL has one for
/// each kind of control.
const CONTROL_PROC: &str = "Ctl3dControlProc";
const DIALOG_PROC: &str = "Ctl3dDialogProc";

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`). The two of ordinal 0 are this project's own.
static APIS: &[Api] = &[
    stdcall("Ctl3dGetVer", 1, 0, get_ver),
    stdcall("Ctl3dSubclassDlg", 2, 2, subclass_dlg),
    stdcall("Ctl3dSubclassCtl", 3, 1, subclass_ctl),
    stdcall("Ctl3dEnabled", 5, 0, enabled),
    stdcall("Ctl3dColorChange", 6, 0, enabled),
    stdcall("Ctl3dRegister", 12, 1, register),
    stdcall("Ctl3dUnregister", 13, 1, unregister),
    stdcall("Ctl3dAutoSubclass", 16, 1, auto_subclass),
    stdcall("Ctl3dCtlColorEx", 18, 3, ctl_color_ex),
    stdcall("Ctl3dDlgFramePaint", 20, 4, dlg_frame_paint),
    stdcall("Ctl3dSubclassDlgEx", 21, 2, subclass_dlg_ex),
    stdcall("Ctl3dIsAutoSubclass", 23, 0, is_auto_subclass),
    stdcall(CONTROL_PROC, 0, 4, control_proc),
    stdcall(DIALOG_PROC, 0, 4, dialog_proc),
    stdcall("Ctl3dCtlColor", 4, 2, ctl_color),
    stdcall("Ctl3dWinIniChange", 22, 0, enabled),
    stdcall("Ctl3dUnAutoSubclass", 24, 0, un_auto_subclass),
    stdcall("Ctl3dSubclassCtlEx", 25, 2, subclass_ctl_ex),
    stdcall("Ctl3dUnsubclassCtl", 26, 1, unsubclass_ctl),
    stdcall("Ctl3dAutoSubclassEx", 27, 2, auto_subclass_ex),
];

fn address_of(name: &str) -> u32 {
    let dll = stubs::DLLS.iter().position(|d| std::ptr::eq(*d, &DLL));
    let api = APIS.iter().position(|a| a.name == name);
    stubs::stub_address(dll.expect("a built-in DLL"), api.expect("a function"))
}

/// What a process set up.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// Ctl3dRegister's calls less Ctl3dUnregister's.
    clients: i32,
    /// The flags of the controls that Ctl3dAutoSubclass or
    /// Ctl3dAutoSubclassEx gives the look by itself, or 0.
    auto: u32,
}

crate::state_fields!(State { clients, auto });

/// The last FreeLibrary: loaded again, the DLL starts anew.
fn term(_: &mut Bus, process: &mut super::Process) {
    process.ctl3d.0 = State::default();
}

fn state(cpu: &mut Cpu) -> &mut State {
    let win32 = &mut cpu.bus.win32;
    let running = win32.running;
    &mut win32.processes[running].ctl3d
}

/// Ctl3dGetVer(): the major version above the minor one.
fn get_ver(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x0231)
}

/// Ctl3dRegister(instance): whether the 3D look is on. It isn't after an
/// Ctl3dUnregister too many, which counts.
fn register(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    state(cpu).clients += 1;
    enabled(cpu, &[])
}

/// Ctl3dUnregister(instance): TRUE, registered or not.
fn unregister(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let state = state(cpu);
    state.clients -= 1;
    if state.clients <= 0 {
        state.auto = 0;
    }
    Some(1)
}

/// Ctl3dEnabled(), and Ctl3dColorChange() and Ctl3dWinIniChange(), which
/// have nothing to renew as the colors are looked up at each drawing.
fn enabled(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(u32::from(state(cpu).clients > 0))
}

/// Ctl3dAutoSubclass(instance): the dialogs of the process get the 3D look
/// by themselves from now on (`dialog_made`).
fn auto_subclass(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    auto_subclass_ex(cpu, &[args[0], ALL])
}

/// Ctl3dAutoSubclassEx(instance, flags).
fn auto_subclass_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let state = state(cpu);
    if state.clients > 0 {
        state.auto = args[1] & ALL;
    }
    Some(u32::from(state.clients > 0))
}

/// Ctl3dUnAutoSubclass(): TRUE, also a second time.
fn un_auto_subclass(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    state(cpu).auto = 0;
    Some(1)
}

fn is_auto_subclass(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(u32::from(state(cpu).auto != 0))
}

/// Ctl3dSubclassDlg's and Ctl3dSubclassDlgEx's flags: the kinds of
/// controls that get the look. The buttons (1) and combo boxes (8) keep
/// their own.
const LISTBOXES: u32 = 0x02;
const EDITS: u32 = 0x04;
const STATIC_TEXTS: u32 = 0x10;
const STATIC_FRAMES: u32 = 0x20;
const ALL: u32 = 0xFFFF;

/// A static control's SS_ types: an icon, and the frames and rectangles.
const SS_TYPE: u32 = 0x1F;
const SS_ICON: u32 = 3;
const SS_BLACKRECT: u32 = 4;
const SS_GRAYRECT: u32 = 5;
const SS_WHITERECT: u32 = 6;
const SS_GRAYFRAME: u32 = 8;
const SS_WHITEFRAME: u32 = 9;

/// The flag of the control `hwnd`'s kind, or 0.
fn kind(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let state = user32::user(cpu);
    let style = state.window(hwnd).map_or(0, |w| w.style);
    if class::is_class(state, hwnd, "Edit") {
        EDITS
    } else if class::is_class(state, hwnd, "ListBox") {
        LISTBOXES
    } else if !class::is_class(state, hwnd, "Static") {
        0
    } else if style & SS_TYPE == SS_ICON {
        0
    } else if (SS_BLACKRECT..=SS_WHITEFRAME).contains(&(style & SS_TYPE)) {
        STATIC_FRAMES
    } else {
        STATIC_TEXTS
    }
}

/// The window property that has the procedure a window had before.
const PROC: &str = "CTL3D32PROC";

/// The procedure `hwnd` had before it got this DLL's, or 0.
fn old_proc(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let window = user32::user(cpu).window(hwnd);
    let prop = window.and_then(|w| w.props.iter().find(|p| p.0 == PROC));
    prop.map_or(0, |p| p.1)
}

/// Give `hwnd` this DLL's procedure `name`, once.
fn subclass(cpu: &mut Cpu, hwnd: u32, name: &str) {
    if old_proc(cpu, hwnd) != 0 {
        return;
    }
    let new = address_of(name);
    if let Some(w) = user32::user(cpu).window_mut(hwnd) {
        let old = std::mem::replace(&mut w.proc, new);
        w.props.push((PROC.to_string(), old));
    }
}

/// Ctl3dSubclassCtl(control): FALSE for a kind that keeps its look.
fn subclass_ctl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = state(cpu).clients > 0;
    let takes = on && kind(cpu, args[0]) != 0;
    if takes {
        subclass(cpu, args[0], CONTROL_PROC);
    }
    Some(u32::from(takes))
}

/// Ctl3dSubclassCtlEx(control, type): TRUE. The types are the control's
/// kind in the order button, list box, edit control, combo box, static
/// control; buttons and combo boxes keep their look.
fn subclass_ctl_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = state(cpu).clients > 0;
    if on && matches!(args[1], 1 | 2 | 4) {
        subclass(cpu, args[0], CONTROL_PROC);
    }
    Some(u32::from(on))
}

/// Ctl3dUnsubclassCtl(control): TRUE, also for a control without the look,
/// but FALSE with nothing registered.
fn unsubclass_ctl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    restore(cpu, args[0]);
    Some((state(cpu).clients > 0) as u32)
}

/// Give `hwnd` the procedure back that it had, unless it has another one
/// than this DLL's by now.
fn restore(cpu: &mut Cpu, hwnd: u32) {
    let old = old_proc(cpu, hwnd);
    let mine = [address_of(CONTROL_PROC), address_of(DIALOG_PROC)];
    if old != 0
        && let Some(w) = user32::user(cpu).window_mut(hwnd)
        && mine.contains(&w.proc)
    {
        w.proc = old;
        w.props.retain(|p| p.0 != PROC);
    }
}

/// Ctl3dCtlColor(dc, lParam), for the WM_CTLCOLOR of 16-bit Windows: 0, and
/// the DC stays as it is.
fn ctl_color(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn subclass_children(cpu: &mut Cpu, dialog: u32, flags: u32) {
    let window = user32::user(cpu).window(dialog);
    for child in window.map_or(Vec::new(), |w| w.children.clone()) {
        if kind(cpu, child) & flags != 0 {
            subclass(cpu, child, CONTROL_PROC);
        }
    }
}

/// Ctl3dSubclassDlg(dialog, flags): the controls that are there get the
/// look.
fn subclass_dlg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = state(cpu).clients > 0;
    if on {
        subclass_children(cpu, args[0], args[1] & ALL);
    }
    Some(u32::from(on))
}

/// Ctl3dSubclassDlgEx(dialog, flags): the dialog's face gets the button
/// color too.
fn subclass_dlg_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = subclass_dlg(cpu, args);
    if on == Some(1) {
        subclass(cpu, args[0], DIALOG_PROC);
    }
    on
}

/// DS_3DLOOK, with which Windows gives a dialog the look itself.
const DS_3DLOOK: u32 = 0x04;
/// WS_CAPTION and DS_MODALFRAME, which the windows have whose frame
/// Ctl3dDlgFramePaint draws.
const FRAMED: u32 = 0xC0_0080;

/// The controls that get the look by themselves in the dialog `hwnd`, as
/// flags. A program for Windows 95 has none: its dialogs have the look
/// from Windows.
fn automatic(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let flags = state(cpu).auto;
    if flags != 0 && window::thread_expects_win3(cpu, hwnd) {
        flags
    } else {
        0
    }
}

/// The dialog `hwnd` and its controls are made, and it is about to get
/// WM_INITDIALOG.
pub fn dialog_made(cpu: &mut Cpu, hwnd: u32) {
    let flags = automatic(cpu, hwnd);
    let window = user32::user(cpu).window(hwnd);
    if flags != 0 && window.is_some_and(|w| w.style & DS_3DLOOK == 0) {
        subclass_dlg_ex(cpu, &[hwnd, flags]);
    }
}

/// The window `hwnd` is made: a control in a dialog that got the look by
/// itself gets it too.
pub fn window_made(cpu: &mut Cpu, hwnd: u32) {
    let flags = automatic(cpu, hwnd);
    if flags == 0 {
        return;
    }
    // The dialog's procedure can be the program's own by now.
    let parent = user32::user(cpu).window(hwnd).map_or(0, |w| w.parent);
    let dialog = old_proc(cpu, parent) != 0 && kind(cpu, parent) == 0;
    if dialog && kind(cpu, hwnd) & flags != 0 {
        subclass(cpu, hwnd, CONTROL_PROC);
    }
}

const WM_DESTROY: u32 = 0x0002;
const WM_SETTEXT: u32 = 0x000C;
const WM_PAINT: u32 = 0x000F;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_CTLCOLORMSGBOX: u32 = 0x0132;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CTLCOLORLISTBOX: u32 = 0x0134;
const WM_CTLCOLORBTN: u32 = 0x0135;
const WM_CTLCOLORDLG: u32 = 0x0136;
const WM_CTLCOLORSTATIC: u32 = 0x0138;

/// The messages for what is in the button color.
const FACES: [u32; 4] = [
    WM_CTLCOLORMSGBOX,
    WM_CTLCOLORBTN,
    WM_CTLCOLORDLG,
    WM_CTLCOLORSTATIC,
];

/// Ctl3dCtlColorEx(message, dc, control): the brush for a WM_CTLCOLOR
/// message, with the DC's colors set, or 0 for one whose control keeps its
/// own.
fn ctl_color_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !FACES.contains(&args[0]) || state(cpu).clients <= 0 {
        return Some(0);
    }
    let (text, face) = (
        gfx::sys_color(cpu, COLOR_BTNTEXT),
        gfx::sys_color(cpu, COLOR_BTNFACE),
    );
    gfx::set_text_color(cpu, args[1], text);
    gfx::set_bk_color(cpu, args[1], face);
    Some(gfx::sys_brush(cpu, COLOR_BTNFACE))
}

/// Ctl3dDlgFramePaint(dialog, message, wParam, lParam): what DefWindowProc
/// does, then the 3D frame over the one it drew (`has_dialog_frame`).
/// WM_SETTEXT gives 0, for any window and with nothing registered too.
fn dlg_frame_paint(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mine = match args[1] {
        WM_SETTEXT => true,
        WM_NCPAINT | WM_NCACTIVATE => has_dialog_frame(cpu, args[0]),
        _ => false,
    };
    if !mine {
        return defwnd::def_window_proc(cpu, args);
    }
    let vars = [&[FRAME][..], args].concat();
    task::start(cpu, task::CTL3D32, vars, 0)
}

/// Whether Ctl3dDlgFramePaint draws the 3D frame of the window `hwnd`: one
/// of any class with a caption and DS_MODALFRAME. The other frames that the
/// probe tried stay as they are.
fn has_dialog_frame(cpu: &mut Cpu, hwnd: u32) -> bool {
    let window = user32::user(cpu).window(hwnd);
    let modal = window.is_some_and(|w| w.style & FRAMED == FRAMED);
    modal && state(cpu).clients > 0
}

/// A dialog's outer line in the shadow's color, at its top and left too,
/// and a sunken frame around the caption. That takes the pixel above the
/// caption for a program for Windows 3.1, and lies in the caption, with a
/// line of the face beside it, for one for 4.0 (fixtures/probe-ctl3d).
fn draw_dialog_frame(cpu: &mut Cpu, hwnd: u32) {
    let state = user32::user(cpu);
    if !state.is_visible(hwnd) {
        return;
    }
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let outer = Rect::new(0, 0, w.rect.width() - 1, w.rect.height() - 1);
    let bar = defwnd::caption_rect(state, hwnd);
    let old = window::thread_expects_win3(cpu, hwnd);
    let dc = paint::get_window_dc(cpu, &[hwnd]).unwrap_or(0);
    let brush = gfx::sys_brush(cpu, SHADOW);
    gfx::frame(cpu, dc, outer, brush);
    if let Some(bar) = bar {
        let mut r = bar;
        if old {
            r.top -= 1;
        } else {
            let brush = gfx::sys_brush(cpu, COLOR_BTNFACE);
            for x in [bar.left, bar.right - 1] {
                gfx::fill(cpu, dc, Rect::new(x, bar.top, x + 1, bar.bottom), brush);
            }
            r = Rect::new(bar.left + 1, bar.top, bar.right - 1, bar.bottom);
        }
        paint::edge(cpu, dc, r, BDR_SUNKENOUTER, BF_RECT);
    }
    paint::release_dc(cpu, &[hwnd, dc]);
}

/// The variables of this DLL's task: which of the procedures it is, and
/// the message.
const T_PROC: usize = 0;
const T_HWND: usize = 1;
const T_MSG: usize = 2;
const T_WP: usize = 3;
const T_LP: usize = 4;
const CONTROL: u32 = 0;
const DIALOG: u32 = 1;
const FRAME: u32 = 2;

/// The window procedure of a dialog that Ctl3dSubclassDlgEx got.
fn dialog_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let colors = matches!(args[1], WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
    procedure(cpu, DIALOG, args, colors || FACES.contains(&args[1]))
}

/// The window procedure of a control with the look.
fn control_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let kind = kind(cpu, args[0]);
    let mine = match kind {
        STATIC_FRAMES => args[1] == WM_PAINT,
        EDITS | LISTBOXES => {
            let goes = match args[1] {
                WM_SHOWWINDOW => args[2] == 0,
                WM_WINDOWPOSCHANGING => moves(cpu, args[3]),
                WM_DESTROY => true,
                _ => false,
            };
            if goes {
                erase_outside(cpu, args[0]);
            }
            match args[1] {
                // Without a border the frame's inner lines are on the
                // client area.
                WM_NCPAINT | WM_PAINT => true,
                WM_WINDOWPOSCHANGED => moves(cpu, args[3]),
                _ => false,
            }
        }
        _ => false,
    };
    procedure(cpu, CONTROL, args, mine)
}

/// Whether the WINDOWPOS at `at` moves, sizes or hides its window.
fn moves(cpu: &mut Cpu, at: u32) -> bool {
    const FLAGS: u32 = 24;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_HIDEWINDOW: u32 = 0x0080;
    let flags = cpu.bus.guest_read_32(at + FLAGS);
    flags & SWP_HIDEWINDOW != 0 || flags & (SWP_NOSIZE | SWP_NOMOVE) != SWP_NOSIZE | SWP_NOMOVE
}

/// The message goes to the procedure the window had, or for one that is
/// `mine` to `step`.
fn procedure(cpu: &mut Cpu, which: u32, args: &[u32], mine: bool) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    let old = old_proc(cpu, hwnd);
    if old == 0 {
        return defwnd::def_window_proc(cpu, args);
    }
    if msg == WM_NCDESTROY {
        restore(cpu, hwnd);
    }
    if mine {
        return task::start(cpu, task::CTL3D32, vec![which, hwnd, msg, wp, lp], 0);
    }
    message::call_window_proc(cpu, &[old, hwnd, msg, wp, lp])
}

const DWL_DLGPROC: u32 = 4;

/// The steps of a message that this DLL's procedures don't only pass on.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (hwnd, msg) = (t.var(T_HWND), t.var(T_MSG));
    let args = [hwnd, msg, t.var(T_WP), t.var(T_LP)];
    let old = old_proc(cpu, hwnd);
    match (t.var(T_PROC), t.step) {
        // The dialog's own procedure can name other colors.
        (DIALOG, 0) => match window::get_window_long(cpu, &[hwnd, DWL_DLGPROC]) {
            Some(own) if own != 0 => Next::call(own, &args, 1),
            _ => Next::Done(ctl_color_ex(cpu, &args[1..]).unwrap_or(0)),
        },
        (DIALOG, 1) if value != 0 => Next::Done(value),
        // The dialog's procedure gets these twice, as on Windows 98 SE.
        (DIALOG, 1) if !FACES.contains(&msg) && old != 0 => Next::call(old, &args, 2),
        (DIALOG, 2) => Next::Done(value),
        (DIALOG, _) => Next::Done(ctl_color_ex(cpu, &args[1..]).unwrap_or(0)),
        (FRAME, 0) => Next::call(user32::address_of(cpu, "DefWindowProcA"), &args, 1),
        (FRAME, _) => {
            if has_dialog_frame(cpu, hwnd) {
                draw_dialog_frame(cpu, hwnd);
            }
            // Windows 98 SE's DefWindowProc gives 0 for it.
            Next::Done(if msg == WM_SETTEXT { 0 } else { value })
        }
        (_, 0) if msg == WM_PAINT && kind(cpu, hwnd) == STATIC_FRAMES => {
            draw_static(cpu, hwnd);
            Next::Done(0)
        }
        (_, 0) if old != 0 => Next::call(old, &args, 1),
        _ => {
            draw_sunken(cpu, hwnd);
            Next::Done(value)
        }
    }
}

const BDR_SUNKENOUTER: u32 = 2;
const BDR_RAISEDINNER: u32 = 4;
const EDGE_SUNKEN: u32 = 0xA;
const BF_RECT: u32 = 0xF;
/// COLOR_BTNSHADOW and COLOR_BTNHIGHLIGHT, the etched frame's lines.
const SHADOW: u32 = gfx::COLOR_BTNSHADOW;
const HIGHLIGHT: u32 = gfx::COLOR_BTNHIGHLIGHT;

/// The control's rectangle in its parent's client area, a pixel wider on
/// each side, and the parent. It has the frame with or without a border.
fn around(cpu: &mut Cpu, hwnd: u32) -> Option<(u32, Rect)> {
    let state = user32::user(cpu);
    let w = state.window(hwnd)?;
    if !window::is_child_style(w.style) || !state.is_visible(hwnd) {
        return None;
    }
    let parent = w.parent;
    let r = state.screen_rect(hwnd);
    let origin = state.client_origin(parent);
    let r = Rect::new(
        r.left - origin.0 - 1,
        r.top - origin.1 - 1,
        r.right - origin.0 + 1,
        r.bottom - origin.1 + 1,
    );
    Some((parent, r))
}

/// The sunken frame of an edit control or a list box: over its border, and
/// a pixel further out, on the parent.
fn draw_sunken(cpu: &mut Cpu, hwnd: u32) {
    let Some((parent, r)) = around(cpu, hwnd) else {
        return;
    };
    // The parent's own DC would leave out what its children cover.
    let dc = paint::get_dc(cpu, &[parent]).unwrap_or(0);
    paint::edge(cpu, dc, r, BDR_SUNKENOUTER, BF_RECT);
    paint::release_dc(cpu, &[parent, dc]);
    let dc = paint::get_window_dc(cpu, &[hwnd]).unwrap_or(0);
    let own = Rect::new(-1, -1, r.right - r.left - 1, r.bottom - r.top - 1);
    paint::edge(cpu, dc, own, EDGE_SUNKEN, BF_RECT);
    paint::release_dc(cpu, &[hwnd, dc]);
}

/// The frame outside a control that hides goes with it.
fn erase_outside(cpu: &mut Cpu, hwnd: u32) {
    if let Some((parent, r)) = around(cpu, hwnd) {
        paint::erase_area(cpu, parent, r);
    }
}

/// A static control's frame or rectangle: sunken, raised for a white one,
/// and etched for a gray one. What is inside stays as it was.
fn draw_static(cpu: &mut Cpu, hwnd: u32) {
    let Some(w) = user32::user(cpu).window(hwnd) else {
        return;
    };
    let kind = w.style & SS_TYPE;
    let r = user32::user(cpu).screen_client(hwnd);
    let r = Rect::new(0, 0, r.width(), r.height());
    let dc = paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
    match kind {
        SS_GRAYRECT | SS_GRAYFRAME => {
            for (at, color) in [(1, HIGHLIGHT), (0, SHADOW)] {
                let line = Rect::new(at, at, r.right - 1 + at, r.bottom - 1 + at);
                let brush = gfx::sys_brush(cpu, color);
                gfx::frame(cpu, dc, line, brush);
            }
        }
        SS_WHITERECT | SS_WHITEFRAME => {
            paint::edge(cpu, dc, r, BDR_RAISEDINNER, BF_RECT);
        }
        _ => {
            paint::edge(cpu, dc, r, BDR_SUNKENOUTER, BF_RECT);
        }
    }
    paint::release_dc(cpu, &[hwnd, dc]);
    paint::validate_rect(cpu, &[hwnd, 0]);
}
