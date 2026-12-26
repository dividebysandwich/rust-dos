//! The Edit class: single-line and multi-line edit controls, after
//! Wine's edit.c, as Windows 95 has them, with the ANSI messages.
//!
//! The text and the rest of what the control keeps is in `Edit`. A
//! message does its work on it at once; what it then has to call
//! (notifications to the parent, SetFocus, SetScrollInfo) waits in a
//! list, `Calls`, that the controls' task goes through when the work is
//! done, so the program always sees the control whole. A change
//! invalidates the window, and WM_PAINT draws all of it but a
//! multi-line edit's background, which WM_ERASEBKGND fills.
//!
//! The list box and the combo box use `Calls` and the start of the
//! WM_PAINT task (`paint_head`) as well.
//!
//! Wine's edit.c is under the LGPL 2.1 or later: Copyright David W.
//! Metcalfe, 1994, Copyright William Magro, 1995, 1996, Copyright Frans van
//! Dorsselaer, 1996, 1997.

use super::super::class::is_class;
use super::super::defwnd::def_window_proc;
use super::super::message::{
    WM_CHAR, WM_CLEAR, WM_CLOSE, WM_COMMAND, WM_COPY, WM_CREATE, WM_CTLCOLOREDIT,
    WM_CTLCOLORSTATIC, WM_CUT, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_GETTEXT,
    WM_GETTEXTLENGTH, WM_HSCROLL, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NEXTDLGCTL, WM_PAINT,
    WM_PASTE, WM_PRINTCLIENT, WM_SETFOCUS, WM_SETFONT, WM_SETREDRAW, WM_SETTEXT, WM_SIZE,
    WM_STYLECHANGED, WM_STYLECHANGING, WM_SYSKEYDOWN, WM_UNDO, WM_USER, WM_VSCROLL,
};
use super::super::sysparams::{
    self, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWFRAME,
    COLOR_WINDOWTEXT,
};
use super::super::window::{WS_BORDER, WS_DISABLED, WS_HSCROLL, WS_VSCROLL, thread_expects_win3};
use super::super::{
    State, address_of, bytes_at, copy_out, input, make_long, paint, point_of, read_words, user,
    write_words,
};
use super::{EDIT, start};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect, dc, font};
use crate::win32::task::{Next, Task};
use std::borrow::Cow;

pub mod rich;

// The styles.
pub const ES_CENTER: u32 = 0x0001;
pub const ES_RIGHT: u32 = 0x0002;
pub const ES_MULTILINE: u32 = 0x0004;
pub const ES_UPPERCASE: u32 = 0x0008;
pub const ES_LOWERCASE: u32 = 0x0010;
pub const ES_PASSWORD: u32 = 0x0020;
pub const ES_AUTOVSCROLL: u32 = 0x0040;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_NOHIDESEL: u32 = 0x0100;
/// The edit of a combo box.
pub const ES_COMBO: u32 = 0x0200;
pub const ES_READONLY: u32 = 0x0800;
pub const ES_WANTRETURN: u32 = 0x1000;
pub const ES_NUMBER: u32 = 0x2000;

// The messages.
pub const EM_GETSEL: u32 = 0x00B0;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_GETRECT: u32 = 0x00B2;
pub const EM_SETRECT: u32 = 0x00B3;
pub const EM_SETRECTNP: u32 = 0x00B4;
pub const EM_SCROLL: u32 = 0x00B5;
pub const EM_LINESCROLL: u32 = 0x00B6;
pub const EM_SCROLLCARET: u32 = 0x00B7;
pub const EM_GETMODIFY: u32 = 0x00B8;
pub const EM_SETMODIFY: u32 = 0x00B9;
pub const EM_GETLINECOUNT: u32 = 0x00BA;
pub const EM_LINEINDEX: u32 = 0x00BB;
pub const EM_SETHANDLE: u32 = 0x00BC;
pub const EM_GETHANDLE: u32 = 0x00BD;
pub const EM_GETTHUMB: u32 = 0x00BE;
pub const EM_LINELENGTH: u32 = 0x00C1;
pub const EM_REPLACESEL: u32 = 0x00C2;
pub const EM_GETLINE: u32 = 0x00C4;
pub const EM_LIMITTEXT: u32 = 0x00C5;
pub const EM_CANUNDO: u32 = 0x00C6;
pub const EM_UNDO: u32 = 0x00C7;
pub const EM_FMTLINES: u32 = 0x00C8;
pub const EM_LINEFROMCHAR: u32 = 0x00C9;
pub const EM_SETTABSTOPS: u32 = 0x00CB;
pub const EM_SETPASSWORDCHAR: u32 = 0x00CC;
pub const EM_EMPTYUNDOBUFFER: u32 = 0x00CD;
pub const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
pub const EM_SETREADONLY: u32 = 0x00CF;
pub const EM_SETWORDBREAKPROC: u32 = 0x00D0;
pub const EM_GETWORDBREAKPROC: u32 = 0x00D1;
pub const EM_GETPASSWORDCHAR: u32 = 0x00D2;
pub const EM_SETMARGINS: u32 = 0x00D3;
pub const EM_GETMARGINS: u32 = 0x00D4;
pub const EM_GETLIMITTEXT: u32 = 0x00D5;
pub const EM_POSFROMCHAR: u32 = 0x00D6;
pub const EM_CHARFROMPOS: u32 = 0x00D7;

// The notifications.
pub const EN_SETFOCUS: u32 = 0x0100;
pub const EN_KILLFOCUS: u32 = 0x0200;
pub const EN_CHANGE: u32 = 0x0300;
pub const EN_UPDATE: u32 = 0x0400;
pub const EN_MAXTEXT: u32 = 0x0501;
pub const EN_HSCROLL: u32 = 0x0601;
pub const EN_VSCROLL: u32 = 0x0602;

// WM_GETDLGCODE's answers.
pub const DLGC_WANTARROWS: u32 = 0x0001;
pub const DLGC_WANTALLKEYS: u32 = 0x0004;
pub const DLGC_WANTMESSAGE: u32 = 0x0004;
pub const DLGC_HASSETSEL: u32 = 0x0008;
pub const DLGC_WANTCHARS: u32 = 0x0080;

/// DM_GETDEFID, and the high word of its answer when there is a default
/// button.
pub const DM_GETDEFID: u32 = WM_USER;
pub const DC_HASDEFID: u32 = 0x534B;

// The virtual keys.
pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_INSERT: u32 = 0x2D;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_F4: u32 = 0x73;

/// The mouse messages' key flags.
pub const MK_SHIFT: u32 = 0x0004;
pub const MK_CONTROL: u32 = 0x0008;

// The scroll bars' requests and SCROLLINFO.
pub const SB_HORZ: u32 = 0;
pub const SB_VERT: u32 = 1;
pub const SB_LINEUP: u32 = 0;
pub const SB_LINEDOWN: u32 = 1;
pub const SB_PAGEUP: u32 = 2;
pub const SB_PAGEDOWN: u32 = 3;
pub const SB_THUMBPOSITION: u32 = 4;
pub const SB_THUMBTRACK: u32 = 5;
pub const SB_TOP: u32 = 6;
pub const SB_BOTTOM: u32 = 7;
pub const SB_ENDSCROLL: u32 = 8;
pub const SIF_RANGE: u32 = 0x0001;
pub const SIF_PAGE: u32 = 0x0002;
pub const SIF_POS: u32 = 0x0004;
pub const SIF_DISABLENOSCROLL: u32 = 0x0008;

/// CF_TEXT, and GlobalAlloc's flags for the clipboard's text and
/// EM_GETHANDLE's buffer.
const CF_TEXT: u32 = 1;
const GMEM_MOVEABLE_SHARE: u32 = 0x2002;
const LMEM_MOVEABLE_ZERO: u32 = 0x0042;

/// The text's limit until EM_LIMITTEXT.
const BUFLIMIT_INITIAL: u32 = 30000;
/// How far the text scrolls sideways, as a part of the format width.
const HSCROLL_FRACTION: i32 = 3;
/// EM_SETMARGINS's flags.
const EC_LEFTMARGIN: u32 = 0x0001;
const EC_RIGHTMARGIN: u32 = 0x0002;
const EC_USEFONTINFO: u32 = 0xFFFF;
const GWL_STYLE: u32 = (-16i32) as u32;
const SIZE_RESTORED: u32 = 0;
const SIZE_MAXIMIZED: u32 = 2;

// What the control keeps besides the style (`Edit::flags`).
const EF_MODIFIED: u32 = 0x0001;
const EF_FOCUSED: u32 = 0x0002;
const EF_UPDATE: u32 = 0x0004;
const EF_AFTER_WRAP: u32 = 0x0080;
/// EM_FMTLINES(TRUE): WM_GETTEXT gives soft line breaks.
const EF_SOFT_BREAKS: u32 = 0x0100;
/// WM_GETDLGCODE came with a message: it is in a dialog.
const EF_DIALOGMODE: u32 = 0x0400;
/// It has the capture from a click.
const EF_CAPTURE: u32 = 0x1000;
const EF_DISABLED: u32 = 0x2000;
/// WM_NCCREATE has been: the state is there.
const EF_CREATED: u32 = 0x4000;
/// It is a rich edit control (`riched32`): it paints its background in
/// its own color and sends no WM_CTLCOLOR* for it.
const EF_RICH: u32 = 0x8000;
/// A rich edit control with ES_DISABLENOSCROLL: its scroll bars stay,
/// disabled, while its text fits.
const EF_KEEP_BARS: u32 = 0x0001_0000;
/// ES_DISABLENOSCROLL, a rich edit's style (ES_NUMBER's bit).
const ES_DISABLENOSCROLL: u32 = 0x2000;
/// A rich edit's event mask, the bits of it that ask for an edit's own
/// notifications (`ENM_KEPT`), shifted up by this much.
const EF_ENM_SHIFT: u32 = 17;
/// A rich edit doesn't show its selection: it has lost the focus without
/// ES_NOHIDESEL, or EM_HIDESELECTION hid it.
const EF_SEL_HIDDEN: u32 = 0x0010_0000;
/// It is Rich Edit 1.0's control.
const EF_RICH_10: u32 = 0x0020_0000;
/// Rich Edit's event mask bits for EN_CHANGE, EN_UPDATE and EN_HSCROLL
/// with EN_VSCROLL.
const ENM_CHANGE: u32 = 0x0001;
const ENM_UPDATE: u32 = 0x0002;
const ENM_SCROLL: u32 = 0x0004;
/// The event mask bits a rich edit keeps: those of the notifications it
/// sends. The rest ask for WM_NOTIFY messages it doesn't send.
const ENM_KEPT: u32 = ENM_CHANGE | ENM_UPDATE | ENM_SCROLL;

/// The W32 version that saves `Edit::back`.
pub const BACK_SAVED: u16 = 130;
/// `Edit::back` holds a color of its own.
const BACK_SET: u32 = 0x0100_0000;
/// The W32 version that saves `Edit::fore`.
pub const FORE_SAVED: u16 = 144;
/// `Edit::fore` holds a color of its own.
const FORE_SET: u32 = 0x0100_0000;
/// A rich edit control's text limit until EM_EXLIMITTEXT, as Rich Edit
/// 1.0 has it.
const RICH_LIMIT: u32 = 32767;
/// The styles that change the characters an edit takes. A rich edit
/// control has none of them: Rich Edit gives two of their bits other
/// meanings (ES_NOOLEDRAGDROP is ES_UPPERCASE's, ES_DISABLENOSCROLL is
/// ES_NUMBER's) and has no ES_LOWERCASE, so `make_rich` clears them.
const CHAR_STYLES: u32 = ES_UPPERCASE | ES_LOWERCASE | ES_NUMBER;

// The controls' task kinds of the three modules: each module's `step`
// sends these to the functions here.
pub(super) const K_CALLS: u32 = 0;
pub(super) const K_PAINT: u32 = 1;
const K_RETURN: u32 = 2;

// What an edit's K_PAINT task does, in its first own variable (`P_OWN`):
// WM_PAINT, WM_PRINTCLIENT, or a multi-line edit's WM_ERASEBKGND.
const PAINT_PAINT: u32 = 0;
const PAINT_PRINT: u32 = 1;
const PAINT_ERASE: u32 = 2;

// ExtTextOut's options.
const ETO_OPAQUE: u32 = 2;
const ETO_CLIPPED: u32 = 4;

/// The scratch space of a task that writes structures for the calls it
/// makes: a PAINTSTRUCT, then room for the others.
pub(super) const SCRATCH: u32 = 128;
/// Where the structures besides the PAINTSTRUCT go in it.
pub(super) const SCRATCH_DATA: u32 = 64;

/// What an edit control keeps.
#[derive(Clone, Debug, Default)]
pub struct Edit {
    /// The style as the control has it, which NCCREATE fixes.
    pub style: u32,
    /// The window its notifications go to.
    pub parent: u32,
    pub text: Vec<u8>,
    pub limit: u32,
    /// The selection: where it started and where it ends, at the caret.
    pub sel_start: u32,
    pub sel_end: u32,
    pub flags: u32,
    pub font: u32,
    pub line_height: i32,
    pub char_width: i32,
    /// Each byte's width in the font.
    pub widths: Vec<i32>,
    /// The text's scroll: in pixels for a multi-line edit, in characters
    /// for a single-line one; and the first line shown.
    pub x_offset: i32,
    pub y_offset: i32,
    pub left_margin: i32,
    pub right_margin: i32,
    /// Where the text goes, in client coordinates.
    pub format: Rect,
    pub password: u32,
    /// The undo: what was deleted, where, and how much was inserted.
    pub undo_text: Vec<u8>,
    pub undo_pos: u32,
    pub undo_count: u32,
    /// EM_SETTABSTOPS's stops, in dialog units.
    pub tabs: Vec<i32>,
    /// EM_SETWORDBREAKPROC's procedure, which is kept but not called.
    pub word_break: u32,
    /// EM_GETHANDLE's buffer.
    pub handle: u32,
    /// The scroll bars' last range, page and position sent.
    pub bars: Vec<i32>,
    /// A rich edit control's background: 0 for the window color, else
    /// `BACK_SET` and the color EM_SETBKGNDCOLOR gave.
    pub back: crate::savestate::Since<BACK_SAVED, u32>,
    /// The color of a rich edit control's new text: 0 for the window text
    /// color, else `FORE_SET` and the color EM_SETCHARFORMAT gave.
    pub fore: crate::savestate::Since<FORE_SAVED, u32>,
    /// A rich edit's character formats.
    pub formats: rich::Saved,
    /// What a rich edit has for MFC's programs: its interface, the
    /// program's callback, options and where its lines wrap.
    pub host: rich::SavedHost,
}

// Calls a message makes after its work.

const OP_CALL: u32 = 1;
const OP_WRITE: u32 = 2;

/// The calls a message's handler makes when its work is done, through
/// the controls' task, in order.
#[derive(Default)]
pub(super) struct Calls {
    ops: Vec<u32>,
    scratch: bool,
}

impl Calls {
    /// Call USER32's `name` with `args`; with `mask`, the arguments whose
    /// bits are set are places in the scratch space instead.
    pub fn call_with(&mut self, cpu: &Cpu, name: &str, args: &[u32], mask: u32, keep: bool) {
        self.op(cpu, name, args, mask, 0, keep);
    }

    /// `call_with`, and the arguments whose bits are set in `read` are
    /// the words at those places of the scratch space when it is made.
    fn op(&mut self, cpu: &Cpu, name: &str, args: &[u32], mask: u32, read: u32, keep: bool) {
        self.ops.push(OP_CALL);
        self.ops.push(address_of(cpu, name));
        let head = args.len() as u32 | (keep as u32) << 8 | read << 9 | mask << 16;
        self.ops.push(head);
        self.ops.extend_from_slice(args);
        if mask | read != 0 {
            self.scratch = true;
        }
    }

    pub fn call(&mut self, cpu: &Cpu, name: &str, args: &[u32]) {
        self.call_with(cpu, name, args, 0, false);
    }

    /// Call the method at `index` of the vtable of the program's COM
    /// object `object`, which takes the object alone.
    pub fn method(&mut self, cpu: &mut Cpu, object: u32, index: u32) {
        if object == 0 || !cpu.bus.guest_probe(object, 4, false) {
            return;
        }
        let entry = cpu.bus.guest_read_32(object).wrapping_add(4 * index);
        if cpu.bus.guest_probe(entry, 4, false) {
            let target = cpu.bus.guest_read_32(entry);
            self.ops.extend([OP_CALL, target, 1, object]);
        }
    }

    pub fn send(&mut self, cpu: &Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32) {
        self.call(cpu, "SendMessageA", &[hwnd, msg, wp, lp]);
    }

    /// Send a message whose answer the handler returns.
    pub fn send_keep(&mut self, cpu: &Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32) {
        self.call_with(cpu, "SendMessageA", &[hwnd, msg, wp, lp], 0, true);
    }

    /// Send a message with a structure at `lp` of the scratch space.
    pub fn send_struct(&mut self, cpu: &Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32, keep: bool) {
        self.call_with(cpu, "SendMessageA", &[hwnd, msg, wp, lp], 8, keep);
    }

    /// Send a message whose lParam is the word at `at` of the scratch
    /// space when it is sent: what an earlier call left there.
    pub fn send_read(&mut self, cpu: &Cpu, hwnd: u32, msg: u32, wp: u32, at: u32) {
        self.op(cpu, "SendMessageA", &[hwnd, msg, wp, at], 0, 8, false);
    }

    /// Write `words` at `offset` of the scratch space.
    pub fn write(&mut self, offset: u32, words: &[u32]) {
        self.ops.push(OP_WRITE);
        self.ops.push(offset);
        self.ops.push(words.len() as u32);
        self.ops.extend_from_slice(words);
        self.scratch = true;
    }

    /// The calls of `other` after these.
    pub fn append(&mut self, other: Calls) {
        self.ops.extend(other.ops);
        self.scratch |= other.scratch;
    }

    /// The variables of a task that makes the calls with `ops_step`, from
    /// the variable `base` on.
    pub fn into_vars(self, base: usize) -> Vec<u32> {
        let mut vars = vec![base as u32 + 3, 0, 0];
        vars.extend(self.ops);
        vars
    }
}

/// Return `result` from a handler of the module `module` once `calls`
/// are made.
pub(super) fn run(cpu: &mut Cpu, module: u32, calls: Calls, result: u32) -> Option<u32> {
    if calls.ops.is_empty() {
        return Some(result);
    }
    let mut vars = vec![4, 0, result];
    vars.extend(calls.ops);
    let scratch = if calls.scratch { SCRATCH } else { 0 };
    start(cpu, module, K_CALLS, vars, scratch)
}

/// The steps of `run`'s task.
pub(super) fn calls_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    ops_step(cpu, t, 1, value).unwrap_or_else(|| Next::Done(t.var(3)))
}

/// Make `calls` in a task of one of the modules from its next step: the
/// variable `ops_step` is then given. The task needs a scratch space if
/// they use it.
pub(super) fn ops_push(t: &mut Task, calls: Calls) -> usize {
    let base = t.vars.len();
    t.vars.extend(calls.into_vars(base));
    base
}

/// The next of the calls whose list starts at variable `base` (where it
/// is, whether the call gives the value, the value kept, then the list),
/// staying at the task's step; None when they are made.
pub(super) fn ops_step(cpu: &mut Cpu, t: &mut Task, base: usize, value: u32) -> Option<Next> {
    if t.var(base + 1) != 0 {
        t.set(base + 2, value);
        t.set(base + 1, 0);
    }
    let mut at = t.var(base) as usize;
    loop {
        match t.var(at) {
            OP_WRITE => {
                let (offset, n) = (t.var(at + 1), t.var(at + 2) as usize);
                let words: Vec<u32> = (0..n).map(|i| t.var(at + 3 + i)).collect();
                write_words(cpu, t.scratch + offset, &words);
                at += 3 + n;
            }
            OP_CALL => {
                let (target, head) = (t.var(at + 1), t.var(at + 2));
                let n = (head & 0xFF) as usize;
                let (mask, read) = (head >> 16, head >> 9 & 0x7F);
                let args: Vec<u32> = (0..n)
                    .map(|i| {
                        let a = t.var(at + 3 + i);
                        if mask >> i & 1 != 0 {
                            t.scratch + a
                        } else if read >> i & 1 != 0 {
                            cpu.bus.guest_read_32(t.scratch + a)
                        } else {
                            a
                        }
                    })
                    .collect();
                t.set(base, (at + 3 + n) as u32);
                t.set(base + 1, head >> 8 & 1);
                return Some(Next::call(target, &args, t.step));
            }
            _ => {
                t.set(base, at as u32);
                return None;
            }
        }
    }
}

// The start of a WM_PAINT task, which the three modules share. Its
// variables after the kind: the window, wParam's DC, the DC it paints
// on, whether BeginPaint gave it, the WM_CTLCOLOR* message, the brush
// and the window the message goes to; the module's own from 8.

pub(super) const P_HWND: usize = 1;
pub(super) const P_HDC: usize = 3;
pub(super) const P_BRUSH: usize = 6;
pub(super) const P_OWN: usize = 8;

/// Start a WM_PAINT task of `module` for `hwnd`, painting on `hdc` (0
/// for BeginPaint's), with the brush `msg` gets from `to`.
pub(super) fn paint_start(
    cpu: &mut Cpu,
    module: u32,
    hwnd: u32,
    hdc: u32,
    msg: u32,
    to: u32,
    own: &[u32],
) -> Option<u32> {
    let mut vars = vec![hwnd, hdc, 0, 0, msg, 0, to];
    vars.extend_from_slice(own);
    start(cpu, module, K_PAINT, vars, SCRATCH)
}

/// The steps of a WM_PAINT task before the module draws: None at step 3
/// and after, when `P_HDC` and `P_BRUSH` are set. The brush is 0 when
/// neither the window nor DefWindowProcA gave one.
pub(super) fn paint_head(cpu: &Cpu, t: &mut Task, value: u32) -> Option<Next> {
    let (hwnd, msg, to) = (t.var(P_HWND), t.var(5), t.var(7));
    match t.step {
        0 => {
            if t.var(2) != 0 {
                t.set(P_HDC, t.var(2));
                return Some(Next::call(0, &[], 1));
            }
            t.set(4, 1);
            Some(Next::call(
                address_of(cpu, "BeginPaint"),
                &[hwnd, t.scratch],
                1,
            ))
        }
        1 => {
            if t.var(4) != 0 {
                t.set(P_HDC, value);
            }
            if t.var(P_HDC) == 0 {
                return Some(Next::Done(0));
            }
            let args = [to, msg, t.var(P_HDC), hwnd];
            let target = if to != 0 {
                address_of(cpu, "SendMessageA")
            } else {
                0
            };
            Some(Next::call(target, &args, 2))
        }
        2 => {
            if value != 0 || to == 0 {
                t.set(P_BRUSH, value);
                return Some(Next::call(0, &[], 3));
            }
            let args = [to, msg, t.var(P_HDC), hwnd];
            Some(Next::call(address_of(cpu, "DefWindowProcA"), &args, 3))
        }
        3 => {
            if t.var(P_BRUSH) == 0 {
                t.set(P_BRUSH, value);
            }
            None
        }
        _ => None,
    }
}

/// The end of a WM_PAINT task: EndPaint if BeginPaint gave the DC, going
/// on at `step`, which is done.
pub(super) fn paint_end(cpu: &Cpu, t: &Task, step: u16) -> Next {
    if t.var(4) != 0 {
        return Next::call(
            address_of(cpu, "EndPaint"),
            &[t.var(P_HWND), t.scratch],
            step,
        );
    }
    Next::Done(0)
}

/// The brush a control paints with when the WM_CTLCOLOR* message gave
/// none: the window's color, with its text color on the DC.
pub(super) fn default_brush(cpu: &mut Cpu, hdc: u32, brush: u32, background: u32) -> u32 {
    if brush != 0 {
        return brush;
    }
    let state = user(cpu);
    let (text, bk) = (state.color(COLOR_WINDOWTEXT), state.color(background));
    dc::set_text_color(cpu, &[hdc, text]);
    dc::set_bk_color(cpu, &[hdc, bk]);
    sysparams::brush(cpu, background)
}

/// A font's widths of each byte, its height and its average width (0 for
/// the system font). In a font of a double-byte code page a lead byte's
/// width is that of a whole character, and 256 more entries follow, 1
/// for each lead byte, which `Edit::extent` steps over a character
/// with. A proportional Japanese font has three more, those of
/// `font::japanese_of`, which give each character its own width
/// (`pair_width`). (A font of a single-byte code page has 256 entries, as
/// a save state made before them has.)
pub(super) fn measure(cpu: &mut Cpu, font: u32) -> (Vec<i32>, i32, i32) {
    let hdc = dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    if hdc == 0 {
        return (vec![8; 256], 16, 8);
    }
    let f = if font != 0 {
        font
    } else {
        gdi32::gdi(cpu).stock(gdi32::SYSTEM_FONT)
    };
    dc::select_object(cpu, &[hdc, f]);
    let page = font::page_of(cpu, hdc);
    let mut widths: Vec<i32> = (0..=255u8)
        .map(|b| font::byte_advance(cpu, hdc, &[b]))
        .collect();
    if let Some(d) = page.dbcs() {
        let mut lead = vec![0; 256];
        for b in (0x80..=0xFFu8).filter(|&b| d.is_lead(b)) {
            lead[b as usize] = 1;
            // The width of the first character this lead byte starts.
            if let Some(t) = (0x40..=0xFEu8).find(|&t| d.pair(b, t).is_some()) {
                widths[b as usize] = font::byte_advance(cpu, hdc, &[b, t]);
            }
        }
        widths.extend(lead);
        widths.extend(font::japanese_of(cpu, hdc).into_iter().flatten());
    }
    let m = font::metrics(cpu, hdc).unwrap_or_default();
    dc::delete_dc(cpu, &[hdc]);
    (widths, m.height.max(1), m.average_width.max(1))
}

/// The width of the double-byte character `pair` in the font whose
/// `measure` gave `widths`, if it isn't that of every character that its
/// lead byte starts.
fn pair_width(widths: &[i32], pair: [u8; 2]) -> Option<i32> {
    font::japanese_width(widths.get(512..)?, pair)
}

/// Select `font` (0: the system font) on `hdc`: the font it had.
pub(super) fn select_font(cpu: &mut Cpu, hdc: u32, font: u32) -> u32 {
    let f = if font != 0 {
        font
    } else {
        gdi32::gdi(cpu).stock(gdi32::SYSTEM_FONT)
    };
    dc::select_object(cpu, &[hdc, f]).unwrap_or(0)
}

/// Draw `text` at (`x`, `y`) on `hdc`, in the highlight's colors when
/// `selected`.
pub(super) fn text_out(cpu: &mut Cpu, hdc: u32, (x, y): (i32, i32), text: &[u8], selected: bool) {
    if text.is_empty() {
        return;
    }
    if !selected {
        font::draw_text(cpu, hdc, (x, y), 0, None, text, None);
        return;
    }
    let bk = dc::get_bk_color(cpu, &[hdc]).unwrap_or(0);
    let fg = dc::get_text_color(cpu, &[hdc]).unwrap_or(0);
    let mode = dc::get_bk_mode(cpu, &[hdc]).unwrap_or(dc::OPAQUE);
    let (hb, hf) = (
        user(cpu).color(COLOR_HIGHLIGHT),
        user(cpu).color(COLOR_HIGHLIGHTTEXT),
    );
    dc::set_bk_color(cpu, &[hdc, hb]);
    dc::set_text_color(cpu, &[hdc, hf]);
    dc::set_bk_mode(cpu, &[hdc, dc::OPAQUE]);
    font::draw_text(cpu, hdc, (x, y), 0, None, text, None);
    dc::set_bk_color(cpu, &[hdc, bk]);
    dc::set_text_color(cpu, &[hdc, fg]);
    dc::set_bk_mode(cpu, &[hdc, mode]);
}

/// The child of `parent` with the id `id`, or 0.
pub(super) fn child_with_id(state: &State, parent: u32, id: u32) -> u32 {
    let Some(w) = state.window(parent) else {
        return 0;
    };
    w.children
        .iter()
        .copied()
        .find(|&c| {
            state
                .window(c)
                .is_some_and(|cw| cw.id & 0xFFFF == id & 0xFFFF)
        })
        .unwrap_or(0)
}

/// The client area of `hwnd` at the origin.
pub(super) fn client_of(state: &State, hwnd: u32) -> Rect {
    state.window(hwnd).map_or(Rect::default(), |w| {
        Rect::new(0, 0, w.client.width(), w.client.height())
    })
}

/// Whether the key `vk` is down.
pub(super) fn key_down(cpu: &mut Cpu, vk: u32) -> bool {
    input::get_key_state(cpu, &[vk]).unwrap_or(0) & 0x8000 != 0
}

/// GlobalAlloc's handle of a block holding `text` and a 0 after it.
pub(super) fn global_text(cpu: &mut Cpu, flags: u32, text: &[u8]) -> u32 {
    let handle = crate::win32::kernel32::global_alloc(cpu, flags, text.len() as u32 + 1);
    let at = crate::win32::kernel32::global_address(cpu, handle);
    if at == 0 {
        return 0;
    }
    let mut bytes = text.to_vec();
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
    handle
}

// The lines of the text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// The text's end.
    Zero,
    /// A soft break, "\r\r\n".
    Soft,
    /// A hard break, "\r\n".
    Hard,
    /// A "\n" alone.
    Rich,
    /// Word wrap.
    Wrap,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    /// Where it starts, its length without and with its break, and its
    /// width.
    index: usize,
    net: usize,
    length: usize,
    width: i32,
    end: End,
    /// Where it is below the first line's top, its height, and where its
    /// base line is in it (0 for the control's own font), as
    /// `Edit::place_lines` sets them.
    top: i32,
    height: i32,
    ascent: i32,
}

/// The default word break procedure's WB_LEFT and WB_RIGHT on the
/// `count` characters of `s`.
fn word_break(s: &[u8], index: usize, count: usize, right: bool) -> usize {
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    if count == 0 {
        return 0;
    }
    let mut i = index.saturating_sub(1);
    if !right {
        if at(i) == b' ' {
            while i > 0 && at(i) == b' ' {
                i -= 1;
            }
            if i > 0 {
                while i > 0 && at(i) != b' ' {
                    i -= 1;
                }
                if at(i) == b' ' {
                    i += 1;
                }
            }
        } else {
            while i > 0 && at(i) != b' ' {
                i -= 1;
            }
            if at(i) == b' ' {
                i += 1;
            }
        }
        return i;
    }
    if at(i) == b' ' {
        while i < count && at(i) == b' ' {
            i += 1;
        }
    } else {
        while at(i) != 0 && at(i) != b' ' && i < count {
            i += 1;
        }
        while at(i) == b' ' && i < count {
            i += 1;
        }
    }
    i
}

impl Edit {
    fn ml(&self) -> bool {
        self.style & ES_MULTILINE != 0
    }

    fn len(&self) -> usize {
        self.text.len()
    }

    fn width_of(&self, b: u8) -> i32 {
        self.widths
            .get(b as usize)
            .copied()
            .unwrap_or(self.char_width)
    }

    /// Whether `b` starts a double-byte character in the font's code
    /// page (see `measure`).
    fn is_lead(&self, b: u8) -> bool {
        self.widths.get(256 + b as usize).is_some_and(|&l| l != 0)
    }

    fn line_height(&self) -> i32 {
        self.line_height.max(1)
    }

    /// The text as it shows: a single-line edit's with a password
    /// character is all that character.
    fn shown(&self) -> Cow<'_, [u8]> {
        if !self.ml() && self.style & ES_PASSWORD != 0 && self.password != 0 {
            Cow::Owned(vec![self.password as u8; self.text.len()])
        } else {
            Cow::Borrowed(&self.text)
        }
    }

    /// The distance from `x` to the next tab stop after it, `x` being
    /// from the line's start.
    fn tab(&self, x: i32) -> i32 {
        let unit = |du: i32| (du * self.char_width / 4).max(1);
        let stops: Vec<i32> = self.tabs.iter().map(|&t| unit(t)).collect();
        let step = match stops.len() {
            0 => (8 * self.char_width).max(1),
            1 => stops[0],
            _ => {
                if let Some(&s) = stops.iter().find(|&&s| s > x) {
                    return s - x;
                }
                (8 * self.char_width).max(1)
            }
        };
        (x / step + 1) * step - x
    }

    /// The width of the text from `from` to `to` of the line starting at
    /// `start`, with a multi-line edit's tabs.
    fn extent(&self, start: usize, from: usize, to: usize) -> i32 {
        let shown = self.shown();
        let to = to.min(shown.len());
        let ml = self.ml();
        // A single-line edit has one line, from 0, and its tabs are
        // characters of the font. The walk starts at the line's start, as
        // only there is it known which bytes are trail bytes.
        let start = if ml { start } else { 0 };
        let mut x = 0;
        let mut at_from = 0;
        let mut i = start;
        let mut run = self.run_of(start);
        while i < to {
            if i == from {
                at_from = x;
            }
            let b = shown[i];
            let (mut width, lead, widths) = match self.step_run(&mut run, i) {
                Some(f) => (f.width_of(b), f.is_lead(b), &f.widths),
                None => (self.width_of(b), self.is_lead(b), &self.widths),
            };
            if lead && let Some(&trail) = shown.get(i + 1) {
                width = pair_width(widths, [b, trail]).unwrap_or(width);
            }
            if b == b'\t' && ml {
                x += self.tab(x);
                i += 1;
            } else if lead && i + 1 < shown.len() {
                // A double-byte character: its lead byte has its width,
                // and a position at its trail byte is after it.
                x += width;
                if i + 1 == from {
                    at_from = x;
                }
                i += 2;
            } else {
                x += width;
                i += 1;
            }
        }
        if from >= to {
            at_from = x;
        }
        x - at_from
    }

    fn format_width(&self) -> i32 {
        self.format.right - self.format.left
    }

    /// The lines, as EDIT_BuildLineDefs_ML makes them.
    fn lines(&self) -> Vec<Line> {
        let len = self.len();
        if !self.ml() {
            let width = self.extent(0, 0, len);
            let mut out = vec![Line {
                index: 0,
                net: len,
                length: len,
                width,
                end: End::Zero,
                top: 0,
                height: 0,
                ascent: 0,
            }];
            self.place_lines(&mut out);
            return out;
        }
        let t = &self.text;
        let fw = self.wrap_width();
        let wrap = self.wraps();
        let mut out = Vec::new();
        let mut pos = 0;
        loop {
            let mut cp = pos;
            while cp < len && t[cp] != b'\n' && !(t[cp] == b'\r' && t.get(cp + 1) == Some(&b'\n')) {
                cp += 1;
            }
            let (mut end, mut net) = if cp >= len {
                (End::Zero, len - pos)
            } else if cp > pos && t[cp - 1] == b'\r' {
                (End::Soft, cp - pos - 1)
            } else if t[cp] == b'\n' {
                (End::Rich, cp - pos)
            } else {
                (End::Hard, cp - pos)
            };
            let mut width = self.extent(pos, pos, pos + net);
            if wrap && width > fw {
                let line = &t[pos..pos + net];
                let mut next = 0;
                let mut prev;
                loop {
                    prev = next;
                    next = word_break(line, prev + 1, net, true);
                    width = self.extent(pos, pos, pos + next);
                    if width > fw || next <= prev || next >= net {
                        break;
                    }
                }
                if width <= fw {
                    prev = next;
                }
                if prev == 0 {
                    next = 0;
                    loop {
                        prev = next;
                        next += 1;
                        width = self.extent(pos, pos, pos + next);
                        if width > fw || next >= net {
                            break;
                        }
                    }
                    if prev == 0 {
                        prev = 1;
                    }
                }
                net = prev;
                end = End::Wrap;
                width = self.extent(pos, pos, pos + net);
            }
            let length = match end {
                End::Soft => net + 3,
                End::Rich => net + 1,
                End::Hard => net + 2,
                End::Wrap | End::Zero => net,
            };
            out.push(Line {
                index: pos,
                net,
                length,
                width,
                end,
                top: 0,
                height: 0,
                ascent: 0,
            });
            pos += length;
            if end == End::Zero || length == 0 && end != End::Wrap {
                break;
            }
        }
        self.place_lines(&mut out);
        out
    }

    fn text_width(&self, lines: &[Line]) -> i32 {
        lines.iter().map(|l| l.width).max().unwrap_or(0)
    }

    /// How many lines the format rectangle shows.
    fn vlc(&self) -> i32 {
        ((self.format.bottom - self.format.top) / self.line_height()).max(1)
    }

    /// The height of the format rectangle that lines show in: whole lines
    /// of an edit's, all of a rich edit's.
    fn view_height(&self) -> i32 {
        if self.flags & EF_RICH != 0 {
            self.format.bottom - self.format.top
        } else {
            self.vlc() * self.line_height()
        }
    }

    /// The top of the first line shown.
    fn top_shown(&self, lines: &[Line]) -> i32 {
        lines[self.y_offset.clamp(0, lines.len() as i32 - 1) as usize].top
    }

    /// The first line shown when the view is as far down as it goes, with
    /// the last line at its bottom.
    fn last_first(&self, lines: &[Line]) -> i32 {
        self.first_for(lines, lines.len() as i32 - 1)
    }

    /// The first line shown when the line `l` is the last that shows
    /// whole.
    fn first_for(&self, lines: &[Line], l: i32) -> i32 {
        let bottom = lines[l as usize].top + lines[l as usize].height;
        let hidden = |d: &Line| bottom - d.top > self.view_height();
        (lines.partition_point(hidden) as i32).min(l)
    }

    /// How many lines show whole from the first one shown on, at least 1.
    fn rows(&self, lines: &[Line]) -> i32 {
        if self.formats.runs.is_empty() {
            return self.vlc();
        }
        let bottom = self.top_shown(lines) + self.view_height();
        let end = lines.partition_point(|d| d.top + d.height <= bottom) as i32;
        (end - self.y_offset).max(1)
    }

    fn line_from_char(&self, lines: &[Line], index: i32) -> i32 {
        if !self.ml() {
            return 0;
        }
        if index > self.len() as i32 {
            return lines.len() as i32 - 1;
        }
        let mut index = if index == -1 {
            self.sel_start.min(self.sel_end) as i32
        } else {
            index
        };
        let mut line = 0;
        index -= lines[0].length as i32;
        while index >= 0 && line + 1 < lines.len() {
            line += 1;
            index -= lines[line].length as i32;
        }
        line as i32
    }

    fn line_index(&self, lines: &[Line], line: i32) -> i32 {
        if !self.ml() {
            return 0;
        }
        if line >= lines.len() as i32 {
            return -1;
        }
        let line = if line == -1 {
            self.line_from_char(lines, self.sel_end as i32)
        } else {
            line
        };
        lines[line.max(0) as usize].index as i32
    }

    fn line_length(&self, lines: &[Line], index: i32) -> i32 {
        if !self.ml() {
            return self.len() as i32;
        }
        if index == -1 {
            let l = self.line_from_char(lines, self.sel_start as i32);
            let mut count = self.sel_start as i32 - self.line_index(lines, l);
            let l = self.line_from_char(lines, self.sel_end as i32);
            let li = self.line_index(lines, l);
            count += li + self.line_length(lines, li) - self.sel_end as i32;
            return count;
        }
        let l = self.line_from_char(lines, index);
        lines[l as usize].net as i32
    }

    /// The line of a multi-line edit that the character `index` shows
    /// on: its own, or with `after_wrap` the line before when that one
    /// wraps into it, the caret then showing at that line's end.
    fn shown_line(&self, lines: &[Line], index: i32, after_wrap: bool) -> i32 {
        let l = self.line_from_char(lines, index);
        if after_wrap
            && l > 0
            && self.line_index(lines, l) == index
            && lines[l as usize - 1].end == End::Wrap
        {
            l - 1
        } else {
            l
        }
    }

    /// Where the character `index` shows, in client coordinates.
    fn pos_from_char(&self, lines: &[Line], index: i32, after_wrap: bool) -> (i32, i32) {
        let len = self.len() as i32;
        let index = index.clamp(0, len);
        let (mut x, mut y);
        if self.ml() {
            let l = self.shown_line(lines, index, after_wrap);
            y = lines[l as usize].top - self.top_shown(lines);
            let li = self.line_index(lines, l) as usize;
            let line = lines[l as usize];
            let w = self.format_width();
            let index = index as usize;
            x = if self.style & ES_RIGHT != 0 {
                w - (self.extent(li, index, li + line.net) - self.x_offset)
            } else if self.style & ES_CENTER != 0 {
                self.extent(li, li, index) - self.x_offset + (w - line.width) / 2
            } else {
                self.extent(li, li, index) - self.x_offset
            };
        } else {
            let xo = self.x_offset.clamp(0, len);
            if index < xo {
                x = -self.extent(0, index as usize, xo as usize);
            } else {
                x = self.extent(0, xo as usize, index as usize);
                if xo == 0 && self.style & (ES_RIGHT | ES_CENTER) != 0 {
                    let w = self.format_width();
                    let tw = lines[0].width;
                    if w > tw {
                        x += if self.style & ES_RIGHT != 0 {
                            w - tw
                        } else {
                            (w - tw) / 2
                        };
                    }
                }
            }
            y = 0;
        }
        x += self.format.left;
        y += self.format.top;
        (x as i16 as i32, y as i16 as i32)
    }

    /// The character nearest the point (`x`, `y`), which may be outside
    /// the format rectangle, and whether it is at the end of a wrapped
    /// line.
    fn char_from_pos(&self, lines: &[Line], x: i32, y: i32) -> (i32, bool) {
        if self.ml() {
            let at = y - self.format.top + self.top_shown(lines);
            let l = lines.partition_point(|d| d.top <= at).saturating_sub(1);
            let def = lines[l];
            let mut x = x + self.x_offset - self.format.left;
            if self.style & ES_RIGHT != 0 {
                x -= self.format_width() - def.width;
            } else if self.style & ES_CENTER != 0 {
                x -= (self.format_width() - def.width) / 2;
            }
            if x >= def.width {
                return ((def.index + def.net) as i32, def.end == End::Wrap);
            }
            if x <= 0 {
                return (def.index as i32, false);
            }
            let index = self.nearest(def.index, def.index, def.index + def.net, x, false);
            let after = index == def.index + def.net && def.end == End::Wrap;
            return (index as i32, after);
        }
        let mut x = x - self.format.left;
        if x == 0 {
            return (self.x_offset, false);
        }
        let len = self.len();
        let xo = self.x_offset.clamp(0, len as i32) as usize;
        if xo == 0 {
            let indent = self.format_width() - lines[0].width;
            if self.style & ES_RIGHT != 0 {
                x -= indent;
            } else if self.style & ES_CENTER != 0 {
                x -= indent / 2;
            }
        }
        if x < 0 {
            // Left of the scroll: the character whose distance to it is
            // nearest -x.
            let mut best = xo;
            let mut best_d = i32::MAX;
            for i in (0..=xo).rev() {
                let d = (self.extent(0, i, xo) + x).abs();
                if d <= best_d {
                    best_d = d;
                    best = i;
                }
            }
            return (best as i32, false);
        }
        (self.nearest(0, xo, len, x, true) as i32, false)
    }

    /// The place from `from` to `to` (of the line starting at `start`)
    /// whose distance from `from` is nearest `x`.
    fn nearest(&self, start: usize, from: usize, to: usize, x: i32, single: bool) -> usize {
        let (mut low, mut x_low) = (from, 0);
        let (mut high, mut x_high) = (from, 0);
        for i in from..=to {
            let w = self.extent(start, from, i);
            if w > x {
                high = i;
                x_high = w;
                break;
            }
            low = i;
            x_low = w;
            high = i;
            x_high = w;
        }
        if high == low {
            return low;
        }
        let pick_high = if single {
            (x_high - x).abs() <= (x_low - x).abs() + 1
        } else {
            (x_high - x).abs() < (x_low - x).abs()
        };
        if pick_high { high } else { low }
    }

    /// The text with soft breaks where lines wrap, for EM_FMTLINES.
    fn text_with_breaks(&self) -> Vec<u8> {
        if self.flags & EF_SOFT_BREAKS == 0 || !self.ml() {
            return self.text.clone();
        }
        let mut out = Vec::with_capacity(self.text.len());
        for l in self.lines() {
            out.extend_from_slice(&self.text[l.index..l.index + l.length]);
            if l.end == End::Wrap {
                out.extend_from_slice(b"\r\r\n");
            }
        }
        out
    }

    fn can_undo(&self) -> bool {
        self.undo_count != 0 || !self.undo_text.is_empty()
    }

    fn empty_undo(&mut self) {
        self.undo_count = 0;
        self.undo_text.clear();
        self.formats.undone.clear();
    }
}

// A message's work: the state taken out of the window, put back when it
// is done.

struct Ctx {
    hwnd: u32,
    id: u32,
    client: Rect,
    e: Edit,
    out: Calls,
    /// Whether the window needs painting again.
    redraw: bool,
}

impl Ctx {
    fn load(cpu: &mut Cpu, hwnd: u32) -> Option<Ctx> {
        let state = user(cpu);
        let w = state.window(hwnd)?;
        Some(Ctx {
            hwnd,
            id: w.id & 0xFFFF,
            client: client_of(state, hwnd),
            e: w.control.edit.clone(),
            out: Calls::default(),
            redraw: false,
        })
    }

    /// Return `result` once the state is back (`finish`) and the calls
    /// are made.
    fn store(self, cpu: &mut Cpu, result: u32) -> Option<u32> {
        let out = self.finish(cpu);
        run(cpu, EDIT, out, result)
    }

    /// Put the state back, invalidate the window if it changed, and move
    /// the caret: the calls to make.
    fn finish(mut self, cpu: &mut Cpu) -> Calls {
        let lines = self.e.lines();
        self.scroll_info(cpu, &lines);
        let hwnd = self.hwnd;
        let caret = (self.e.flags & EF_FOCUSED != 0).then(|| {
            let after = self.e.flags & EF_AFTER_WRAP != 0;
            self.e.pos_from_char(&lines, self.e.sel_end as i32, after)
        });
        let text = self.e.text.clone();
        if let Some(w) = user(cpu).window_mut(hwnd) {
            w.control.edit = self.e;
            w.text = text;
        }
        if self.redraw {
            paint::invalidate_rect(cpu, &[hwnd, 0, 1]);
        }
        if let Some((x, y)) = caret
            && user(cpu).caret.hwnd == hwnd
        {
            input::set_caret_pos(cpu, &[x as u32, y as u32]);
        }
        self.out
    }

    /// WM_COMMAND with `code` to the parent. A rich edit sends EN_CHANGE,
    /// EN_UPDATE, EN_HSCROLL and EN_VSCROLL only when its event mask
    /// asks for them, and the mask is empty at first.
    fn notify(&mut self, cpu: &Cpu, code: u32) {
        if self.e.flags & EF_RICH != 0 {
            let asks = match code {
                EN_CHANGE => ENM_CHANGE,
                EN_UPDATE => ENM_UPDATE,
                EN_HSCROLL | EN_VSCROLL => ENM_SCROLL,
                _ => 0,
            };
            if asks != 0 && (self.e.flags >> EF_ENM_SHIFT) & asks == 0 {
                return;
            }
        }
        let lp = self.hwnd;
        let wp = self.id | code << 16;
        self.out.send(cpu, self.e.parent, WM_COMMAND, wp, lp);
    }

    /// SetScrollInfo for the scroll bars whose values changed.
    fn scroll_info(&mut self, cpu: &Cpu, lines: &[Line]) {
        let e = &self.e;
        let mut bars = e.bars.clone();
        bars.resize(6, -1);
        // A rich edit's scroll bars go while its text fits, unless it has
        // ES_DISABLENOSCROLL; an edit's stay, disabled.
        let mut mask = SIF_PAGE | SIF_POS | SIF_RANGE;
        if e.flags & EF_RICH == 0 || e.flags & EF_KEEP_BARS != 0 {
            mask |= SIF_DISABLENOSCROLL;
        }
        if e.style & WS_VSCROLL != 0 {
            let page = if e.formats.runs.is_empty() {
                (e.format.bottom - e.format.top) / e.line_height()
            } else {
                lines.len() as i32 - e.last_first(lines)
            };
            let v = [lines.len() as i32 - 1, page, e.y_offset];
            if bars[0..3] != v {
                bars[0..3].copy_from_slice(&v);
                let si = [28, mask, 0, v[0] as u32, v[1] as u32, v[2] as u32, 0];
                self.out.write(SCRATCH_DATA, &si);
                let args = [self.hwnd, SB_VERT, SCRATCH_DATA, 1];
                self.out.call_with(cpu, "SetScrollInfo", &args, 4, false);
            }
        }
        if e.style & WS_HSCROLL != 0 {
            let v = [e.text_width(lines) - 1, e.format_width(), e.x_offset];
            if bars[3..6] != v {
                bars[3..6].copy_from_slice(&v);
                let si = [28, mask, 0, v[0] as u32, v[1] as u32, v[2] as u32, 0];
                self.out.write(SCRATCH_DATA + 32, &si);
                let args = [self.hwnd, SB_HORZ, SCRATCH_DATA + 32, 1];
                self.out.call_with(cpu, "SetScrollInfo", &args, 4, false);
            }
        }
        self.e.bars = bars;
    }

    fn in_combo(&self, cpu: &mut Cpu) -> bool {
        self.e.style & ES_COMBO != 0 && is_class(user(cpu), self.e.parent, "ComboBox")
    }

    // The format rectangle.

    fn adjust_format_rect(&mut self) {
        let e = &mut self.e;
        e.format.right = e.format.right.max(e.format.left + e.char_width);
        if e.ml() {
            if e.flags & EF_RICH == 0 {
                e.format.bottom = e.format.top + e.view_height();
            }
            let lines = e.lines();
            let max_x = (e.text_width(&lines) - e.format_width()).max(0);
            e.x_offset = e.x_offset.min(max_x);
            e.y_offset = e.y_offset.min(e.last_first(&lines));
        } else {
            e.format.bottom = e.format.top + e.lines()[0].height;
        }
        e.format.bottom = e.format.bottom.min(self.client.bottom);
    }

    fn set_rect_np(&mut self, cpu: &mut Cpu, rc: Rect) {
        let ex = user(cpu).window(self.hwnd).map_or(0, |w| w.ex_style);
        let e = &mut self.e;
        e.format = rc;
        let lh = e.line_height();
        if ex & super::super::window::WS_EX_CLIENTEDGE != 0 {
            e.format.left += 1;
            e.format.right -= 1;
            if e.format.bottom - e.format.top >= lh + 2 {
                e.format.top += 1;
                e.format.bottom -= 1;
            }
        } else if e.style & WS_BORDER != 0 {
            let (bw, bh) = (sysparams::metric(5) + 1, sysparams::metric(6) + 1);
            e.format.left += bw;
            e.format.right -= bw;
            if e.format.bottom - e.format.top >= lh + 2 * bh {
                e.format.top += bh;
                e.format.bottom -= bh;
            }
        }
        e.format.left += e.left_margin;
        e.format.right -= e.right_margin;
        self.adjust_format_rect();
    }

    fn set_margins(&mut self, action: u32, left: u32, right: u32) {
        let e = &mut self.e;
        // The fonts here are raster fonts, whose default margins are 0.
        if action & EC_LEFTMARGIN != 0 {
            e.format.left -= e.left_margin;
            e.left_margin = if left != EC_USEFONTINFO {
                left as i32
            } else {
                0
            };
            e.format.left += e.left_margin;
        }
        if action & EC_RIGHTMARGIN != 0 {
            e.format.right += e.right_margin;
            e.right_margin = if right != EC_USEFONTINFO {
                right as i32
            } else {
                0
            };
            e.format.right -= e.right_margin;
        }
        if action & (EC_LEFTMARGIN | EC_RIGHTMARGIN) != 0 {
            self.adjust_format_rect();
        }
    }

    fn set_font(&mut self, cpu: &mut Cpu, font: u32, redraw: bool) {
        let (widths, height, average) = measure(cpu, font);
        self.e.font = font;
        self.e.widths = widths;
        self.e.line_height = height;
        self.e.char_width = average;
        rich::own_font_set(cpu, &mut self.e, font);
        if self.e.flags & EF_RICH != 0 {
            // A rich edit's rectangle and margins stay
            // (fixtures/probe-rich-edit, change.c).
            self.adjust_format_rect();
        } else {
            let client = self.client;
            self.set_rect_np(cpu, client);
            self.set_margins(
                EC_LEFTMARGIN | EC_RIGHTMARGIN,
                EC_USEFONTINFO,
                EC_USEFONTINFO,
            );
        }
        if redraw {
            self.redraw = true;
        }
        if self.e.flags & EF_FOCUSED != 0 {
            input::destroy_caret(cpu, &[]);
            input::create_caret(cpu, &[self.hwnd, 0, 1, self.e.line_height as u32]);
            input::show_caret(cpu, &[self.hwnd]);
        }
    }

    // The selection and scrolling.

    fn set_sel(&mut self, start: u32, end: u32, after_wrap: bool) {
        let e = &mut self.e;
        let len = e.len() as u32;
        let (start, end) = if start == u32::MAX {
            (e.sel_end, e.sel_end)
        } else {
            (start.min(len), end.min(len))
        };
        if (start, end) != (e.sel_start, e.sel_end) {
            self.redraw = true;
            e.formats.next.clear();
        }
        e.sel_start = start;
        e.sel_end = end;
        if after_wrap {
            e.flags |= EF_AFTER_WRAP;
        } else {
            e.flags &= !EF_AFTER_WRAP;
        }
    }

    fn line_scroll_internal(&mut self, cpu: &Cpu, mut dx: i32, dy: i32) -> bool {
        let lines = self.e.lines();
        let e = &mut self.e;
        let (x_px, dy) = if e.ml() {
            (e.x_offset, dy)
        } else {
            (e.pos_from_char(&lines, e.x_offset, false).0, 0)
        };
        let tw = e.text_width(&lines);
        if -dx > x_px {
            dx = -x_px;
        }
        if dx > tw - x_px {
            dx = tw - x_px;
        }
        let ny = (e.y_offset + dy).clamp(0, e.last_first(&lines));
        let dy = e.y_offset - ny;
        if dx != 0 || dy != 0 {
            e.y_offset = ny;
            if e.ml() {
                e.x_offset += dx;
            } else {
                e.x_offset += dx / e.char_width.max(1);
            }
            self.redraw = true;
        }
        if dx != 0 {
            self.notify(cpu, EN_HSCROLL);
        }
        if dy != 0 {
            self.notify(cpu, EN_VSCROLL);
        }
        true
    }

    fn scroll_caret(&mut self, cpu: &Cpu) {
        let lines = self.e.lines();
        let e = &self.e;
        if e.ml() {
            let l = e.line_from_char(&lines, e.sel_end as i32);
            let x = e
                .pos_from_char(&lines, e.sel_end as i32, e.flags & EF_AFTER_WRAP != 0)
                .0;
            let cw = e.char_width.max(1);
            let mut dy = 0;
            let mut dx = 0;
            let first = e.first_for(&lines, l);
            if first > e.y_offset {
                dy = first - e.y_offset;
            }
            if l < e.y_offset {
                dy = l - e.y_offset;
            }
            let ww = e.format_width();
            if x < e.format.left {
                dx = x - e.format.left - ww / HSCROLL_FRACTION / cw * cw;
            }
            if x > e.format.right {
                dx = x - e.format.left - (HSCROLL_FRACTION - 1) * ww / HSCROLL_FRACTION / cw * cw;
            }
            let short = e.y_offset > e.last_first(&lines);
            if dy != 0 || dx != 0 || short {
                let tw = e.text_width(&lines);
                if e.x_offset + dx + ww > tw {
                    dx = tw - ww - e.x_offset;
                }
                if dx != 0 || dy != 0 || short {
                    self.line_scroll_internal(cpu, dx, dy);
                }
            }
        } else {
            let mut e = self.e.clone();
            let mut x = e.pos_from_char(&lines, e.sel_end as i32, false).0;
            let fw = e.format_width();
            let len = e.len() as i32;
            if x < e.format.left {
                let goal = e.format.left + fw / HSCROLL_FRACTION;
                loop {
                    e.x_offset -= 1;
                    x = e.pos_from_char(&lines, e.sel_end as i32, false).0;
                    if x >= goal || e.x_offset <= 0 {
                        break;
                    }
                }
                e.x_offset = e.x_offset.max(0);
                self.redraw = true;
            } else if x > e.format.right {
                let goal = e.format.right - fw / HSCROLL_FRACTION;
                loop {
                    e.x_offset += 1;
                    x = e.pos_from_char(&lines, e.sel_end as i32, false).0;
                    let last = e.pos_from_char(&lines, len, false).0;
                    if x <= goal || last <= e.format.right || e.x_offset >= len {
                        break;
                    }
                }
                self.redraw = true;
            }
            self.e = e;
        }
    }

    // Changing the text.

    fn replace_sel(
        &mut self,
        cpu: &Cpu,
        can_undo: bool,
        replace: &[u8],
        send_update: bool,
        honor: bool,
    ) {
        let e = &mut self.e;
        let (mut s, mut e_) = (e.sel_start as usize, e.sel_end as usize);
        let mut insert = replace.to_vec();
        if s == e_ && insert.is_empty() {
            return;
        }
        if e_ < s {
            std::mem::swap(&mut s, &mut e_);
        }
        let tl = e.len();
        let size = tl - (e_ - s) + insert.len();
        if honor && size as u64 > e.limit as u64 {
            self.notify(cpu, EN_MAXTEXT);
            let e = &mut self.e;
            let keep = (e.limit as usize).saturating_sub(tl - (e_ - s));
            insert.truncate(keep);
        }
        let e = &mut self.e;
        if e.style & ES_UPPERCASE != 0 {
            insert.make_ascii_uppercase();
        } else if e.style & ES_LOWERCASE != 0 {
            insert.make_ascii_lowercase();
        }
        let deleted: Vec<u8> = e.text.splice(s..e_, insert.iter().copied()).collect();
        let mut strl = insert.len();
        let mut maxed = false;
        // A rich edit's text is limited by its text limit alone, not by
        // the lines or the width it shows: its EM_STREAMIN with
        // SFF_SELECTION comes here, through EM_REPLACESEL.
        let fit = honor && e.flags & EF_RICH == 0;
        if e.ml() {
            if fit && e.style & ES_AUTOVSCROLL == 0 && e.lines().len() as i32 > e.vlc() {
                // Too many lines: none of it.
                e.text.splice(s..s + strl, deleted.iter().copied());
                strl = 0;
                e_ = s;
                maxed = true;
            }
        } else if fit && e.style & ES_AUTOHSCROLL == 0 {
            let fw = e.format_width();
            if e.lines()[0].width > fw {
                while e.lines()[0].width > fw && strl > 0 {
                    e.text.remove(s + strl - 1);
                    strl -= 1;
                }
                maxed = true;
            }
        }
        if maxed {
            self.notify(cpu, EN_MAXTEXT);
        }
        let e = &mut self.e;
        let mut gone = e.runs_between(s, e_);
        e.runs_replaced(s, e_, strl);
        if e_ != s {
            if can_undo {
                let deleted = &deleted[..e_ - s];
                if e.undo_count == 0 && !e.undo_text.is_empty() && s as u32 == e.undo_pos {
                    rich::join(&mut e.formats.undone, gone);
                    e.undo_text.extend_from_slice(deleted);
                } else if e.undo_count == 0 && !e.undo_text.is_empty() && e_ as u32 == e.undo_pos {
                    let mut t = deleted.to_vec();
                    t.extend_from_slice(&e.undo_text);
                    rich::join(&mut gone, std::mem::take(&mut e.formats.undone));
                    e.formats.undone = gone;
                    e.undo_text = t;
                    e.undo_pos = s as u32;
                } else {
                    e.formats.undone = gone;
                    e.undo_text = deleted.to_vec();
                    e.undo_pos = s as u32;
                }
                e.undo_count = 0;
            } else {
                e.empty_undo();
            }
        }
        if strl > 0 {
            if can_undo {
                if s as u32 == e.undo_pos
                    || e.undo_count != 0 && s as u32 == e.undo_pos + e.undo_count
                {
                    e.undo_count += strl as u32;
                } else {
                    e.undo_pos = s as u32;
                    e.undo_count = strl as u32;
                    e.undo_text.clear();
                    e.formats.undone.clear();
                }
            } else {
                e.empty_undo();
            }
        }
        let new_end = s + strl;
        if e.style & (ES_RIGHT | ES_CENTER) != 0 {
            let delta = strl as i32 - (e.sel_end as i32 - e.sel_start as i32).abs();
            if delta < 0 && e.x_offset != 0 {
                if -delta > e.x_offset {
                    e.x_offset = 0;
                } else {
                    e.x_offset += delta;
                }
            }
        }
        self.set_sel(new_end as u32, new_end as u32, false);
        self.e.flags |= EF_MODIFIED;
        self.redraw = true;
        if send_update {
            self.notify(cpu, EN_UPDATE);
        }
        self.scroll_caret(cpu);
        if send_update {
            self.e.flags &= !EF_UPDATE;
            self.notify(cpu, EN_CHANGE);
        }
    }

    fn set_text(&mut self, cpu: &mut Cpu, text: &[u8]) {
        let kept = self.e.kept_run(text.is_empty());
        self.set_sel(0, u32::MAX, false);
        self.e.formats.forget();
        self.replace_sel(cpu, false, text, false, false);
        self.e.keep_run(kept);
        self.e.x_offset = 0;
        self.e.flags &= !EF_MODIFIED;
        self.set_sel(0, 0, false);
        if !(self.e.ml() || self.in_combo(cpu)) {
            self.notify(cpu, EN_UPDATE);
            self.notify(cpu, EN_CHANGE);
        }
        self.scroll_caret(cpu);
    }

    fn undo(&mut self, cpu: &Cpu) -> u32 {
        let e = &self.e;
        if e.style & ES_READONLY != 0 {
            return !e.ml() as u32;
        }
        let text = e.undo_text.clone();
        let (pos, count) = (e.undo_pos, e.undo_count);
        let runs = std::mem::take(&mut self.e.formats.undone);
        self.set_sel(pos, pos + count, false);
        self.e.empty_undo();
        self.replace_sel(cpu, true, &text, true, true);
        self.e.runs_undone(pos as usize, runs);
        let (pos, count) = (self.e.undo_pos, self.e.undo_count);
        self.set_sel(pos, pos + count, false);
        self.notify(cpu, EN_CHANGE);
        self.scroll_caret(cpu);
        1
    }

    fn selected(&self) -> Vec<u8> {
        let (s, e) = order(self.e.sel_start, self.e.sel_end);
        self.e.text[s as usize..e as usize].to_vec()
    }

    fn copy(&mut self, cpu: &mut Cpu) {
        let text = self.selected();
        if text.is_empty() {
            return;
        }
        let handle = global_text(cpu, GMEM_MOVEABLE_SHARE, &text);
        input::open_clipboard(cpu, &[self.hwnd]);
        input::empty_clipboard(cpu, &[]);
        input::set_clipboard_data(cpu, &[CF_TEXT, handle]);
        input::close_clipboard(cpu, &[]);
    }

    fn clear(&mut self, cpu: &Cpu) {
        if self.e.style & ES_READONLY != 0 {
            return;
        }
        self.replace_sel(cpu, true, &[], true, true);
    }

    fn paste(&mut self, cpu: &mut Cpu) {
        if self.e.style & ES_READONLY != 0 {
            return;
        }
        input::open_clipboard(cpu, &[self.hwnd]);
        let handle = input::get_clipboard_data(cpu, &[CF_TEXT]).unwrap_or(0);
        let at = crate::win32::kernel32::global_address(cpu, handle);
        if handle != 0 && at != 0 {
            let text = bytes_at(cpu, at).unwrap_or_default();
            self.replace_sel(cpu, true, &text, true, true);
        } else if self.e.style & ES_PASSWORD != 0 {
            self.replace_sel(cpu, true, &[], true, true);
        }
        input::close_clipboard(cpu, &[]);
    }

    // Moving the caret.

    fn sel_to(&mut self, cpu: &Cpu, extend: bool, e: i32, after_wrap: bool) {
        let s = if extend { self.e.sel_start } else { e as u32 };
        self.set_sel(s, e as u32, after_wrap);
        self.scroll_caret(cpu);
    }

    fn move_backward(&mut self, cpu: &Cpu, extend: bool) {
        let t = &self.e.text;
        let mut e = self.e.sel_end as usize;
        if e > 0 {
            e -= 1;
            if self.e.ml() && e > 0 && t[e - 1] == b'\r' && t.get(e) == Some(&b'\n') {
                e -= 1;
                if e > 0 && t[e - 1] == b'\r' {
                    e -= 1;
                }
            }
        }
        self.sel_to(cpu, extend, e as i32, false);
    }

    fn move_forward(&mut self, cpu: &Cpu, extend: bool) {
        let t = &self.e.text;
        let mut e = self.e.sel_end as usize;
        if e < t.len() {
            e += 1;
            if self.e.ml() && t[e - 1] == b'\r' {
                if t.get(e) == Some(&b'\n') {
                    e += 1;
                } else if t.get(e) == Some(&b'\r') && t.get(e + 1) == Some(&b'\n') {
                    e += 2;
                }
            }
        }
        self.sel_to(cpu, extend, e as i32, false);
    }

    /// Move to the place `dy` pixels below the caret.
    fn move_vertically(&mut self, cpu: &Cpu, extend: bool, dy: i32) {
        let lines = self.e.lines();
        let after = self.e.flags & EF_AFTER_WRAP != 0;
        let end = self.e.sel_end as i32;
        let (x, y) = self.e.pos_from_char(&lines, end, after);
        let dy = if self.e.formats.runs.is_empty() {
            dy
        } else if dy > 0 {
            lines[self.e.shown_line(&lines, end, after) as usize].height
        } else {
            -1
        };
        let (e, after) = self.e.char_from_pos(&lines, x, y + dy);
        self.sel_to(cpu, extend, e, after);
    }

    /// Page Up or Page Down: as Windows 98 does, scroll the view a page
    /// (SB_PAGEUP or SB_PAGEDOWN) and put the caret where a click at
    /// its old place in the window would. It keeps its row and column
    /// when it was in view. A caret above the view goes to the line just
    /// above it, one below the view to the line just below, and the view
    /// then follows the caret.
    fn move_page(&mut self, cpu: &Cpu, extend: bool, down: bool) {
        let lines = self.e.lines();
        let after = self.e.flags & EF_AFTER_WRAP != 0;
        let end = self.e.sel_end as i32;
        let x = self.e.pos_from_char(&lines, end, after).0;
        // The caret's row comes from its line: pos_from_char's y is cut
        // to 16 bits, so a caret 2048 lines of 16 pixels below the view
        // would read as one above it.
        let line = lines[self.e.shown_line(&lines, end, after) as usize];
        let y = line.top - self.e.top_shown(&lines);
        scroll(cpu, self, if down { SB_PAGEDOWN } else { SB_PAGEUP });
        let y = y.clamp(-1, self.e.view_height());
        let top = self.e.format.top;
        let (e, after) = self.e.char_from_pos(&lines, x, top + y);
        self.sel_to(cpu, extend, e, after);
    }

    fn move_home(&mut self, cpu: &Cpu, extend: bool, ctrl: bool) {
        let e = if !ctrl && self.e.ml() {
            let lines = self.e.lines();
            let after = self.e.flags & EF_AFTER_WRAP != 0;
            let y = self.e.pos_from_char(&lines, self.e.sel_end as i32, after).1;
            self.e.char_from_pos(&lines, -self.e.x_offset, y).0
        } else {
            0
        };
        self.sel_to(cpu, extend, e, false);
    }

    fn move_end(&mut self, cpu: &Cpu, extend: bool, ctrl: bool) {
        let (e, after) = if !ctrl && self.e.ml() {
            let lines = self.e.lines();
            let after = self.e.flags & EF_AFTER_WRAP != 0;
            let y = self.e.pos_from_char(&lines, self.e.sel_end as i32, after).1;
            self.e.char_from_pos(&lines, 0x3FFF_FFFF, y)
        } else {
            (self.e.len() as i32, false)
        };
        self.sel_to(cpu, extend, e, after);
    }

    fn move_word(&mut self, cpu: &Cpu, extend: bool, right: bool) {
        let lines = self.e.lines();
        let e = &self.e;
        let mut end = e.sel_end as i32;
        let l = e.line_from_char(&lines, end);
        let ll = e.line_length(&lines, end);
        let li = e.line_index(&lines, l);
        let text = &e.text[li as usize..];
        if !right {
            if end - li == 0 {
                if l > 0 {
                    let li = e.line_index(&lines, l - 1);
                    end = li + e.line_length(&lines, li);
                }
            } else {
                end = li + word_break(text, (end - li) as usize, ll as usize, false) as i32;
            }
        } else if end - li == ll {
            if e.ml() && l != lines.len() as i32 - 1 {
                end = e.line_index(&lines, l + 1);
            }
        } else {
            end = li + word_break(text, (end - li + 1) as usize, ll as usize, true) as i32;
        }
        self.sel_to(cpu, extend, end, false);
    }

    fn select_word(&mut self, cpu: &Cpu) {
        let lines = self.e.lines();
        let e = &self.e;
        let end = e.sel_end as i32;
        let l = e.line_from_char(&lines, end);
        let li = e.line_index(&lines, l);
        let ll = e.line_length(&lines, end) as usize;
        let text = &e.text[li as usize..];
        let s = li + word_break(text, (end - li) as usize, ll, false) as i32;
        let en = li + word_break(text, (end - li) as usize, ll, true) as i32;
        self.set_sel(s as u32, en as u32, false);
        self.scroll_caret(cpu);
    }

    /// The point moved into the format rectangle.
    fn confine(&self, x: i32, y: i32) -> (i32, i32) {
        let f = &self.e.format;
        (
            x.max(f.left).min(f.right - 1),
            y.max(f.top).min(f.bottom - 1),
        )
    }

    /// What EDIT_CheckCombo does for a key in a combo box's edit: the key
    /// goes to the list box. Whether it is in one.
    fn check_combo(&mut self, cpu: &mut Cpu, msg: u32, key: u32) -> bool {
        if !self.in_combo(cpu) {
            return false;
        }
        let combo = self.e.parent;
        let (list, extended, dropped) = super::combobox::state_of(cpu, combo);
        let mut eui = 0;
        let mut is_dropped = true;
        let mut key = key;
        if key == VK_UP || key == VK_DOWN {
            if extended {
                eui = 1;
            }
            if msg == WM_KEYDOWN || eui != 0 {
                is_dropped = dropped;
            }
        }
        match msg {
            WM_KEYDOWN => {
                if !is_dropped && eui != 0 && (key == VK_UP || key == VK_DOWN) {
                    super::combobox::set_extended_ui(cpu, combo, false);
                    key = VK_F4;
                    eui = 2;
                }
                self.out.send(cpu, list, WM_KEYDOWN, key, 0);
            }
            _ => {
                if eui != 0 {
                    let show = !is_dropped as u32;
                    self.out
                        .send(cpu, combo, super::combobox::CB_SHOWDROPDOWN, show, 0);
                } else {
                    self.out.send(cpu, list, WM_KEYDOWN, VK_F4, 0);
                }
            }
        }
        if eui == 2 {
            // The extended UI comes back after the key.
            self.out
                .send(cpu, combo, super::combobox::CB_SETEXTENDEDUI, 1, 0);
        }
        true
    }
}

fn order(a: u32, b: u32) -> (u32, u32) {
    if b < a { (b, a) } else { (a, b) }
}

// The window procedure.

/// EditWndProc(hwnd, msg, wParam, lParam).
pub fn edit_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, msg, wp, lp) = (args[0], args[1], args[2], args[3]);
    let created = user(cpu)
        .window(hwnd)
        .is_some_and(|w| w.control.edit.flags & EF_CREATED != 0);
    if msg == WM_NCCREATE {
        return Some(nc_create(cpu, hwnd, lp));
    }
    if !created {
        return def_window_proc(cpu, args);
    }
    let mut c = Ctx::load(cpu, hwnd)?;
    let result = match msg {
        EM_GETSEL => {
            let (s, e) = order(c.e.sel_start, c.e.sel_end);
            if wp != 0 {
                write_words(cpu, wp, &[s]);
            }
            if lp != 0 {
                write_words(cpu, lp, &[e]);
            }
            return Some(make_long(s as i32, e as i32));
        }
        EM_SETSEL => {
            c.set_sel(wp, lp, false);
            // Windows 98 SE leaves an edit's view of several lines as it
            // is, and scrolls one of a single line
            // (fixtures/probe-edit-scroll). A rich edit scrolls. 16-bit
            // programs aren't probed: they ask for it with a flag that
            // `win16::message` drops.
            let tid = user(cpu).window(hwnd).map_or(0, |w| w.tid);
            let win16 = crate::win16::is_task(&cpu.bus.win32, tid);
            if !c.e.ml() || c.e.flags & EF_RICH != 0 || win16 {
                c.scroll_caret(cpu);
            }
            1
        }
        EM_GETRECT => {
            if lp != 0 {
                c.e.format.write(cpu, lp);
            }
            return Some(0);
        }
        EM_SETRECT | EM_SETRECTNP => {
            if c.e.ml() && lp != 0 {
                let r = Rect::read(cpu, lp);
                c.set_rect_np(cpu, r);
                if msg == EM_SETRECT {
                    c.redraw = true;
                }
            }
            0
        }
        EM_SCROLL => scroll(cpu, &mut c, wp),
        EM_LINESCROLL => {
            if !c.e.ml() {
                0
            } else {
                let dx = wp as i32 * c.e.char_width;
                c.line_scroll_internal(cpu, dx, lp as i32) as u32
            }
        }
        EM_SCROLLCARET => {
            c.scroll_caret(cpu);
            1
        }
        EM_GETMODIFY => return Some((c.e.flags & EF_MODIFIED != 0) as u32),
        EM_SETMODIFY => {
            if wp != 0 {
                c.e.flags |= EF_MODIFIED;
            } else {
                c.e.flags &= !(EF_MODIFIED | EF_UPDATE);
            }
            0
        }
        EM_GETLINECOUNT => {
            return Some(if c.e.ml() {
                c.e.lines().len() as u32
            } else {
                1
            });
        }
        EM_LINEINDEX => return Some(c.e.line_index(&c.e.lines(), wp as i32) as u32),
        EM_LINELENGTH => return Some(c.e.line_length(&c.e.lines(), wp as i32) as u32),
        EM_LINEFROMCHAR => return Some(c.e.line_from_char(&c.e.lines(), wp as i32) as u32),
        EM_SETHANDLE => {
            if c.e.ml() && wp != 0 {
                let at = crate::win32::kernel32::global_address(cpu, wp);
                let text = if at != 0 {
                    bytes_at(cpu, at).unwrap_or_default()
                } else {
                    vec![]
                };
                c.e.text = text;
                c.e.formats.forget();
                c.e.handle = wp;
                c.e.x_offset = 0;
                c.e.y_offset = 0;
                c.e.sel_start = 0;
                c.e.sel_end = 0;
                c.e.empty_undo();
                c.e.flags &= !(EF_MODIFIED | EF_UPDATE);
                c.redraw = true;
                c.scroll_caret(cpu);
            }
            0
        }
        EM_GETHANDLE => {
            if !c.e.ml() {
                0
            } else {
                get_handle(cpu, &mut c)
            }
        }
        EM_GETTHUMB => {
            let lines = c.e.lines();
            let count = lines.len() as i32;
            let v = if count > 1 {
                c.e.y_offset * 100 / (count - 1)
            } else {
                0
            };
            let tw = c.e.text_width(&lines);
            let fw = c.e.format_width();
            let h = if tw > fw {
                c.e.x_offset * 100 / (tw - fw)
            } else {
                0
            };
            return Some(make_long(v, h));
        }
        EM_REPLACESEL => {
            let text = if lp != 0 {
                bytes_at(cpu, lp).unwrap_or_default()
            } else {
                vec![]
            };
            c.replace_sel(cpu, wp != 0, &text, true, true);
            1
        }
        EM_GETLINE => return Some(get_line(cpu, &c, wp as i32, lp)),
        EM_LIMITTEXT => {
            // Windows 98's edit controls take the low 16 bits, and a rich
            // edit all of them (fixtures/probe-mfc42-exchange).
            let (asked, most) = if c.e.flags & EF_RICH != 0 {
                (wp, 0x1_0000)
            } else if c.e.ml() {
                (wp & 0xFFFF, 0xFFFF)
            } else {
                ((wp & 0xFFFF).min(0x7FFE), 0x7FFE)
            };
            c.e.limit = if asked == 0 { most } else { asked };
            0
        }
        EM_CANUNDO => return Some(c.e.can_undo() as u32),
        EM_UNDO | WM_UNDO => c.undo(cpu),
        EM_FMTLINES => {
            c.e.flags &= !EF_SOFT_BREAKS;
            if wp != 0 {
                c.e.flags |= EF_SOFT_BREAKS;
            }
            wp
        }
        EM_SETTABSTOPS => {
            if !c.e.ml() {
                0
            } else {
                let count = wp as usize;
                c.e.tabs = read_words(cpu, lp, count)
                    .iter()
                    .map(|&t| t as i32)
                    .collect();
                1
            }
        }
        EM_SETPASSWORDCHAR => {
            if !c.e.ml() && c.e.password != wp & 0xFF {
                c.e.password = wp & 0xFF;
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    if wp & 0xFF != 0 {
                        w.style |= ES_PASSWORD;
                    } else {
                        w.style &= !ES_PASSWORD;
                    }
                }
                if wp & 0xFF != 0 {
                    c.e.style |= ES_PASSWORD;
                } else {
                    c.e.style &= !ES_PASSWORD;
                }
                c.redraw = true;
            }
            0
        }
        EM_EMPTYUNDOBUFFER => {
            c.e.empty_undo();
            0
        }
        EM_GETFIRSTVISIBLELINE => {
            return Some(if c.e.ml() { c.e.y_offset } else { c.e.x_offset } as u32);
        }
        EM_SETREADONLY => {
            let old = c.e.style;
            if let Some(w) = user(cpu).window_mut(hwnd) {
                if wp != 0 {
                    w.style |= ES_READONLY;
                } else {
                    w.style &= !ES_READONLY;
                }
            }
            if wp != 0 {
                c.e.style |= ES_READONLY;
            } else {
                c.e.style &= !ES_READONLY;
            }
            if old != c.e.style {
                c.redraw = true;
            }
            1
        }
        EM_SETWORDBREAKPROC => {
            c.e.word_break = lp;
            0
        }
        EM_GETWORDBREAKPROC => return Some(c.e.word_break),
        EM_GETPASSWORDCHAR => return Some(c.e.password),
        EM_SETMARGINS => {
            c.set_margins(wp, lp & 0xFFFF, lp >> 16);
            c.redraw = true;
            0
        }
        EM_GETMARGINS => return Some(make_long(c.e.left_margin, c.e.right_margin)),
        EM_GETLIMITTEXT => return Some(c.e.limit),
        EM_POSFROMCHAR => {
            if wp as i32 >= c.e.len() as i32 || (wp as i32) < 0 {
                return Some(u32::MAX);
            }
            let (x, y) = c.e.pos_from_char(&c.e.lines(), wp as i32, false);
            return Some(make_long(x, y));
        }
        EM_CHARFROMPOS => {
            let (x, y) = point_of(lp);
            if !c.client.contains(x, y) {
                return Some(u32::MAX);
            }
            let lines = c.e.lines();
            let index = c.e.char_from_pos(&lines, x, y).0;
            let line = c.e.line_from_char(&lines, index);
            return Some(make_long(index, line));
        }
        WM_NCDESTROY => {
            let Some(calls) = rich::destroyed(cpu, hwnd) else {
                return Some(0);
            };
            if let Some(w) = user(cpu).window_mut(hwnd) {
                w.control.edit = Edit::default();
            }
            return run(cpu, EDIT, calls, 0);
        }
        WM_GETDLGCODE => {
            let mut code = DLGC_HASSETSEL | DLGC_WANTCHARS | DLGC_WANTARROWS;
            if c.e.ml() {
                code |= DLGC_WANTALLKEYS;
            }
            if lp != 0 {
                c.e.flags |= EF_DIALOGMODE;
                let m = read_words(cpu, lp, 3);
                if m[1] == WM_KEYDOWN
                    && (m[2] == VK_RETURN || m[2] == VK_ESCAPE)
                    && c.in_combo(cpu)
                    && super::combobox::state_of(cpu, c.e.parent).2
                {
                    code |= DLGC_WANTMESSAGE;
                }
            }
            code
        }
        WM_CHAR => {
            let ch = wp & 0xFF;
            if c.in_combo(cpu) && (ch == VK_RETURN || ch == VK_ESCAPE) {
                if super::combobox::state_of(cpu, c.e.parent).2 {
                    c.out.send(cpu, c.e.parent, WM_KEYDOWN, ch, 0);
                }
                0
            } else {
                char_(cpu, &mut c, ch as u8);
                1
            }
        }
        WM_CLEAR => {
            c.clear(cpu);
            0
        }
        WM_COMMAND => {
            if wp >> 16 == 0 && lp == 0 {
                match wp & 0xFFFF {
                    EM_UNDO => c.out.send(cpu, hwnd, WM_UNDO, 0, 0),
                    WM_CUT | WM_COPY | WM_PASTE | WM_CLEAR => {
                        c.out.send(cpu, hwnd, wp & 0xFFFF, 0, 0)
                    }
                    EM_SETSEL => {
                        c.set_sel(0, u32::MAX, false);
                        c.scroll_caret(cpu);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_COPY => {
            c.copy(cpu);
            0
        }
        WM_CUT => {
            c.copy(cpu);
            c.clear(cpu);
            0
        }
        WM_PASTE => {
            c.paste(cpu);
            0
        }
        WM_CREATE => create(cpu, &mut c, lp),
        WM_ENABLE => {
            if wp != 0 {
                c.e.flags &= !EF_DISABLED;
            } else {
                c.e.flags |= EF_DISABLED;
            }
            c.redraw = true;
            0
        }
        // A multi-line edit erases its background here and its WM_PAINT
        // draws only its border and its lines, as Windows 98's USER.EXE
        // does (its multi-line procedure fills the window with the
        // WM_CTLCOLOR brush in WM_ERASEBKGND). A program that draws on
        // the control between the erase and the WM_PAINT keeps what it
        // drew below the text: Memphis Math draws an objective's sample
        // on an empty edit control that way. A single-line edit draws
        // all of itself in WM_PAINT, as on Windows.
        WM_ERASEBKGND if c.e.ml() && wp != 0 => {
            let (ctl, to) = ctl_color(cpu, &c);
            return paint_start(cpu, EDIT, hwnd, wp, ctl, to, &[PAINT_ERASE]);
        }
        WM_ERASEBKGND => return Some(1),
        WM_GETFONT => return Some(c.e.font),
        WM_GETTEXT => {
            if wp == 0 {
                return Some(0);
            }
            let text = c.e.text_with_breaks();
            return Some(copy_out(cpu, lp, wp, &text));
        }
        WM_GETTEXTLENGTH => return Some(c.e.text_with_breaks().len() as u32),
        WM_HSCROLL => h_scroll(cpu, &mut c, wp & 0xFFFF, (wp >> 16) as i16 as i32),
        WM_VSCROLL => v_scroll(cpu, &mut c, wp & 0xFFFF, (wp >> 16) as i16 as i32),
        WM_KEYDOWN => {
            if key_down(cpu, VK_MENU) {
                return Some(0);
            }
            let wants = !c.e.ml() || c.e.style & ES_WANTRETURN == 0;
            let dialog = c.e.flags & EF_DIALOGMODE != 0;
            if wp == VK_RETURN && wants && dialog && !key_down(cpu, VK_CONTROL) {
                // DM_GETDEFID, and the default button gets the key.
                return start(cpu, EDIT, K_RETURN, vec![hwnd, c.e.parent], 0);
            }
            keydown(cpu, &mut c, wp);
            1
        }
        WM_KILLFOCUS => {
            c.e.flags &= !EF_FOCUSED;
            if c.e.style & ES_NOHIDESEL == 0 {
                c.e.flags |= EF_SEL_HIDDEN;
            }
            input::destroy_caret(cpu, &[]);
            if c.e.style & ES_NOHIDESEL == 0 {
                c.redraw = true;
            }
            c.notify(cpu, EN_KILLFOCUS);
            0
        }
        WM_LBUTTONDBLCLK => {
            c.e.flags |= EF_CAPTURE;
            c.out.call(cpu, "SetCapture", &[hwnd]);
            c.select_word(cpu);
            0
        }
        WM_LBUTTONDOWN => {
            c.e.flags |= EF_CAPTURE;
            c.out.call(cpu, "SetCapture", &[hwnd]);
            let (x, y) = point_of(lp);
            let (x, y) = c.confine(x, y);
            let lines = c.e.lines();
            let (e, after) = c.e.char_from_pos(&lines, x, y);
            let s = if wp & MK_SHIFT != 0 {
                c.e.sel_start
            } else {
                e as u32
            };
            c.set_sel(s, e as u32, after);
            c.scroll_caret(cpu);
            if c.e.flags & EF_FOCUSED == 0 {
                c.out.call(cpu, "SetFocus", &[hwnd]);
            }
            0
        }
        WM_LBUTTONUP => {
            if c.e.flags & EF_CAPTURE != 0 && user(cpu).input.capture == hwnd {
                c.out.call(cpu, "ReleaseCapture", &[]);
            }
            c.e.flags &= !EF_CAPTURE;
            0
        }
        WM_MBUTTONDOWN => {
            c.out.send(cpu, hwnd, WM_PASTE, 0, 0);
            0
        }
        WM_MOUSEMOVE => {
            if c.e.flags & EF_CAPTURE != 0 && user(cpu).input.capture == hwnd {
                let (x, y) = point_of(lp);
                let (x, y) = c.confine(x, y);
                let lines = c.e.lines();
                let (e, after) = c.e.char_from_pos(&lines, x, y);
                c.set_sel(c.e.sel_start, e as u32, after);
            }
            0
        }
        WM_PAINT | WM_PRINTCLIENT => {
            let (ctl, to) = ctl_color(cpu, &c);
            let (hdc, mode) = if msg == WM_PAINT {
                (wp, PAINT_PAINT)
            } else {
                (wp.max(1), PAINT_PRINT)
            };
            return paint_start(cpu, EDIT, hwnd, hdc, ctl, to, &[mode]);
        }
        WM_SETFOCUS => {
            c.e.flags |= EF_FOCUSED;
            c.e.flags &= !EF_SEL_HIDDEN;
            if c.e.style & ES_NOHIDESEL == 0 {
                c.redraw = true;
            }
            input::create_caret(cpu, &[hwnd, 0, 1, c.e.line_height as u32]);
            let lines = c.e.lines();
            let after = c.e.flags & EF_AFTER_WRAP != 0;
            let (x, y) = c.e.pos_from_char(&lines, c.e.sel_end as i32, after);
            input::set_caret_pos(cpu, &[x as u32, y as u32]);
            input::show_caret(cpu, &[hwnd]);
            c.notify(cpu, EN_SETFOCUS);
            0
        }
        WM_SETFONT => {
            c.set_font(cpu, wp, lp & 0xFFFF != 0);
            0
        }
        WM_SETREDRAW => {
            // DefWindowProc sets or clears WS_VISIBLE. Windows 98's
            // multiline edit then makes itself invalid, so that it shows
            // what changed while it didn't draw; a one-line edit and
            // RICHED32's rich edit don't (fixtures/probe-setredraw).
            // Yoda Stories' speech bubbles rely on it (#3049).
            def_window_proc(cpu, args);
            if wp != 0 && c.e.ml() && c.e.flags & EF_RICH == 0 {
                c.redraw = true;
            }
            0
        }
        WM_SETTEXT => {
            let text = if lp != 0 {
                bytes_at(cpu, lp).unwrap_or_default()
            } else {
                vec![]
            };
            c.set_text(cpu, &text);
            1
        }
        WM_SIZE => {
            if wp == SIZE_MAXIMIZED || wp == SIZE_RESTORED {
                let r = Rect::new(0, 0, (lp & 0xFFFF) as i32, (lp >> 16) as i32);
                c.client = r;
                c.set_rect_np(cpu, r);
                c.redraw = true;
            }
            0
        }
        WM_STYLECHANGED => {
            if wp == GWL_STYLE && lp != 0 {
                let new = cpu.bus.guest_read_32(lp + 4);
                let mut mask = if c.e.flags & EF_RICH != 0 {
                    0
                } else {
                    CHAR_STYLES
                };
                if c.e.ml() {
                    mask |= ES_WANTRETURN;
                }
                let mut new = new & mask;
                if new & ES_NUMBER != 0 {
                } else if new & ES_LOWERCASE != 0 {
                    new &= !ES_UPPERCASE;
                }
                c.e.style = (c.e.style & !mask) | new;
            }
            0
        }
        WM_STYLECHANGING => 0,
        WM_SYSKEYDOWN => {
            if wp == VK_BACK && lp & 0x2000_0000 != 0 {
                if c.e.can_undo() {
                    c.undo(cpu);
                }
                0
            } else if (wp == VK_UP || wp == VK_DOWN) && c.check_combo(cpu, WM_SYSKEYDOWN, wp) {
                0
            } else {
                return def_window_proc(cpu, args);
            }
        }
        _ => return def_window_proc(cpu, args),
    };
    c.store(cpu, result)
}

/// WM_NCCREATE: the state, from the CREATESTRUCT at `cs`.
/// WM_SETTEXT's work on the edit `hwnd`, for a combo box that sets the
/// text of its edit: the calls it makes (the notifications).
pub(super) fn set_window_text(cpu: &mut Cpu, hwnd: u32, text: &[u8]) -> Calls {
    let created = user(cpu)
        .window(hwnd)
        .is_some_and(|w| w.control.edit.flags & EF_CREATED != 0);
    if !created {
        return Calls::default();
    }
    let Some(mut c) = Ctx::load(cpu, hwnd) else {
        return Calls::default();
    };
    c.set_text(cpu, text);
    c.finish(cpu)
}

fn nc_create(cpu: &mut Cpu, hwnd: u32, cs: u32) -> u32 {
    let parent = cpu.bus.guest_read_32(cs + 12);
    let mut style = cpu.bus.guest_read_32(cs + 32);
    // On Windows 98 SE the window decides whether an edit wraps.
    // A CBT hook can make its style differ from the CREATESTRUCT
    // (Flight Simulator 2002, fixtures/probe-edit-create-style).
    // Rich Edit shares this routine but normalizes the requested
    // styles separately in make_rich.
    if is_class(user(cpu), hwnd, "Edit")
        && let Some(w) = user(cpu).window(hwnd)
    {
        let mut layout = ES_MULTILINE;
        if w.style & ES_MULTILINE != 0 {
            layout |= ES_AUTOHSCROLL | ES_CENTER | ES_RIGHT | WS_HSCROLL;
        }
        style = (style & !layout) | (w.style & layout);
    }
    let ex = cpu.bus.guest_read_32(cs + 44);
    let mut e = Edit {
        parent,
        flags: EF_CREATED,
        limit: BUFLIMIT_INITIAL,
        ..Edit::default()
    };
    if style & WS_DISABLED != 0 {
        e.flags |= EF_DISABLED;
    }
    const WS_EX_RIGHT: u32 = 0x1000;
    if ex & WS_EX_RIGHT != 0 {
        style |= ES_RIGHT;
    }
    if style & ES_NUMBER == 0 && style & ES_LOWERCASE != 0 {
        style &= !ES_UPPERCASE;
    }
    if style & ES_MULTILINE != 0 {
        if style & WS_VSCROLL != 0 {
            style |= ES_AUTOVSCROLL;
        }
        if style & WS_HSCROLL != 0 {
            style |= ES_AUTOHSCROLL;
        }
        style &= !ES_PASSWORD;
        if style & (ES_CENTER | ES_RIGHT) != 0 {
            if style & ES_RIGHT != 0 {
                style &= !ES_CENTER;
            }
            style &= !(WS_HSCROLL | ES_AUTOHSCROLL);
        }
    } else {
        if style & ES_RIGHT != 0 && style & ES_CENTER != 0 {
            style &= !ES_CENTER;
        }
        style &= !(WS_HSCROLL | WS_VSCROLL);
        if style & ES_PASSWORD != 0 {
            e.password = b'*' as u32;
        }
    }
    let client_edge = ex & super::super::window::WS_EX_CLIENTEDGE != 0;
    if client_edge {
        style &= !WS_BORDER;
    }
    e.style = style;
    if let Some(w) = user(cpu).window_mut(hwnd) {
        // A WS_BORDER edit without WS_EX_CLIENTEDGE draws its own border,
        // so the window has none.
        if !client_edge && style & WS_BORDER != 0 {
            w.style &= !WS_BORDER;
        }
        w.control.edit = e;
    }
    1
}

/// WM_CREATE: the system font, the format rectangle, and the window's
/// name as the text.
fn create(cpu: &mut Cpu, c: &mut Ctx, cs: u32) -> u32 {
    c.set_font(cpu, 0, false);
    c.e.empty_undo();
    let client = c.client;
    c.set_rect_np(cpu, client);
    let name = if cs != 0 {
        cpu.bus.guest_read_32(cs + 36)
    } else {
        0
    };
    if name >= 0x1_0000 {
        let text = bytes_at(cpu, name).unwrap_or_default();
        if !text.is_empty() {
            c.replace_sel(cpu, false, &text, false, false);
            c.e.sel_start = 0;
            c.e.sel_end = 0;
            c.scroll_caret(cpu);
        }
    }
    1
}

/// EM_GETHANDLE: a buffer of the local heap with the text.
fn get_handle(cpu: &mut Cpu, c: &mut Ctx) -> u32 {
    let text = c.e.text.clone();
    let at = crate::win32::kernel32::global_address(cpu, c.e.handle);
    let size = crate::win32::kernel32::global_size(cpu, c.e.handle);
    if c.e.handle != 0 && at != 0 && size as usize > text.len() {
        let mut bytes = text;
        bytes.push(0);
        cpu.bus.guest_write_bytes(at, &bytes);
        return c.e.handle;
    }
    c.e.handle = global_text(cpu, LMEM_MOVEABLE_ZERO, &text);
    c.e.handle
}

/// EM_GETLINE(line, buffer): the buffer's first word is its size.
fn get_line(cpu: &mut Cpu, c: &Ctx, line: i32, dst: u32) -> u32 {
    let lines = c.e.lines();
    let line = if c.e.ml() {
        if line >= lines.len() as i32 || line < 0 {
            return 0;
        }
        line
    } else {
        0
    };
    let i = c.e.line_index(&lines, line).max(0) as usize;
    let len = c.e.line_length(&lines, i as i32).max(0) as usize;
    let size = (cpu.bus.guest_read_32(dst) & 0xFFFF) as usize;
    let n = len.min(size);
    let mut bytes = c.e.text[i..i + n].to_vec();
    if n < size {
        bytes.push(0);
    }
    cpu.bus.guest_write_bytes(dst, &bytes);
    n as u32
}

/// EM_SCROLL(action), which WM_VSCROLL's line and page actions use too.
/// A page is one line less than the lines in view, as on Windows 98, so
/// the last line of one page is the first of the next, and an edit that
/// shows one line doesn't scroll by pages at all. The view stops at the
/// top and where the last line is at its bottom, and the reply has the
/// lines it moved, or 0 if it didn't.
fn scroll(cpu: &Cpu, c: &mut Ctx, action: u32) -> u32 {
    if !c.e.ml() {
        return 0;
    }
    let lines = c.e.lines();
    let count = lines.len() as i32;
    let page = c.e.rows(&lines) - 1;
    let y = c.e.y_offset;
    let mut dy = match action {
        SB_LINEUP if y != 0 => -1,
        SB_LINEDOWN if y < count - 1 => 1,
        SB_PAGEUP if y != 0 => -page,
        SB_PAGEDOWN if y < count - 1 => page,
        SB_LINEUP | SB_LINEDOWN | SB_PAGEUP | SB_PAGEDOWN => 0,
        _ => return 0,
    };
    if dy != 0 {
        let last = c.e.last_first(&lines);
        if y + dy > last {
            dy = last - y;
        }
        if y + dy < 0 {
            dy = -y;
        }
        if dy != 0 {
            c.line_scroll_internal(cpu, 0, dy);
            return make_long(dy, 1);
        }
    }
    0
}

/// WM_HSCROLL(action, position).
fn h_scroll(cpu: &Cpu, c: &mut Ctx, action: u32, pos: i32) -> u32 {
    let lines = c.e.lines();
    let fw = c.e.format_width();
    let tw = c.e.text_width(&lines);
    let cw = c.e.char_width.max(1);
    let x = c.e.x_offset;
    if !c.e.ml() || c.e.wraps() && c.e.style & WS_HSCROLL == 0 {
        return 0;
    }
    let dx = match action {
        SB_LINEUP if x != 0 => -cw,
        SB_LINEDOWN if x < tw => cw,
        SB_PAGEUP if x != 0 => -fw / HSCROLL_FRACTION / cw * cw,
        SB_PAGEDOWN if x < tw => fw / HSCROLL_FRACTION / cw * cw,
        SB_TOP => -x,
        SB_BOTTOM => tw - fw - x,
        SB_THUMBTRACK | SB_THUMBPOSITION => pos - x,
        _ => 0,
    };
    if dx != 0 {
        c.line_scroll_internal(cpu, dx, 0);
    }
    0
}

/// WM_VSCROLL(action, position).
fn v_scroll(cpu: &Cpu, c: &mut Ctx, action: u32, pos: i32) -> u32 {
    if !c.e.ml() {
        return 0;
    }
    match action {
        SB_LINEUP | SB_LINEDOWN | SB_PAGEUP | SB_PAGEDOWN => {
            scroll(cpu, c, action);
        }
        SB_TOP => {
            let dy = -c.e.y_offset;
            c.line_scroll_internal(cpu, 0, dy);
        }
        SB_BOTTOM => {
            let count = c.e.lines().len() as i32;
            let dy = count - 1 - c.e.y_offset;
            c.line_scroll_internal(cpu, 0, dy);
        }
        SB_THUMBTRACK | SB_THUMBPOSITION => {
            let dy = pos - c.e.y_offset;
            c.line_scroll_internal(cpu, 0, dy);
        }
        _ => {}
    }
    0
}

/// WM_CHAR.
fn char_(cpu: &mut Cpu, c: &mut Ctx, ch: u8) {
    let control = key_down(cpu, VK_CONTROL);
    let style = c.e.style;
    let ml = c.e.ml();
    let readonly = style & ES_READONLY != 0;
    let dialog = c.e.flags & EF_DIALOGMODE != 0;
    match ch {
        b'\r' | b'\n' => {
            if ch == b'\r' && ml && style & ES_WANTRETURN == 0 && dialog {
                return;
            }
            if ml {
                if readonly {
                    c.move_home(cpu, false, false);
                    let lh = c.e.line_height();
                    c.move_vertically(cpu, false, lh);
                } else {
                    c.replace_sel(cpu, true, b"\r\n", true, true);
                }
            }
        }
        b'\t' => {
            if ml && !readonly && !dialog {
                c.replace_sel(cpu, true, b"\t", true, true);
            }
        }
        0x08 => {
            if !readonly && !control {
                if c.e.sel_start != c.e.sel_end {
                    c.clear(cpu);
                } else {
                    c.set_sel(u32::MAX, 0, false);
                    c.move_backward(cpu, true);
                    c.clear(cpu);
                }
            }
        }
        0x03 => {
            if style & ES_PASSWORD == 0 {
                c.out.send(cpu, c.hwnd, WM_COPY, 0, 0);
            }
        }
        0x16 => {
            if !readonly {
                c.out.send(cpu, c.hwnd, WM_PASTE, 0, 0);
            }
        }
        0x18 => {
            if !readonly && style & ES_PASSWORD == 0 {
                c.out.send(cpu, c.hwnd, WM_CUT, 0, 0);
            }
        }
        0x1A => {
            if !readonly {
                c.out.send(cpu, c.hwnd, WM_UNDO, 0, 0);
            }
        }
        _ => {
            if style & ES_NUMBER != 0 && !ch.is_ascii_digit() {
                return;
            }
            if !readonly && ch >= b' ' && ch != 127 {
                c.replace_sel(cpu, true, &[ch], true, true);
            }
        }
    }
}

/// WM_KEYDOWN, but for VK_RETURN in a dialog.
fn keydown(cpu: &mut Cpu, c: &mut Ctx, key: u32) {
    let shift = key_down(cpu, VK_SHIFT);
    let control = key_down(cpu, VK_CONTROL);
    let ml = c.e.ml();
    let readonly = c.e.style & ES_READONLY != 0;
    let dialog = c.e.flags & EF_DIALOGMODE != 0;
    let lh = c.e.line_height();
    match key {
        VK_F4 | VK_UP | VK_LEFT => {
            if key != VK_LEFT && (c.check_combo(cpu, WM_KEYDOWN, key) || key == VK_F4) {
                return;
            }
            if ml && key == VK_UP {
                c.move_vertically(cpu, shift, -lh);
            } else if control {
                c.move_word(cpu, shift, false);
            } else {
                c.move_backward(cpu, shift);
            }
        }
        VK_DOWN | VK_RIGHT => {
            if key == VK_DOWN && c.check_combo(cpu, WM_KEYDOWN, key) {
                return;
            }
            if ml && key == VK_DOWN {
                c.move_vertically(cpu, shift, lh);
            } else if control {
                c.move_word(cpu, shift, true);
            } else {
                c.move_forward(cpu, shift);
            }
        }
        VK_HOME => c.move_home(cpu, shift, control),
        VK_END => c.move_end(cpu, shift, control),
        VK_PRIOR | VK_NEXT => {
            if ml {
                c.move_page(cpu, shift, key == VK_NEXT);
            } else {
                c.check_combo(cpu, WM_KEYDOWN, key);
            }
        }
        VK_DELETE => {
            if !readonly && !(shift && control) {
                if c.e.sel_start != c.e.sel_end {
                    if shift {
                        c.copy(cpu);
                    }
                    c.clear(cpu);
                } else {
                    c.set_sel(u32::MAX, 0, false);
                    if shift {
                        c.move_backward(cpu, true);
                    } else if control {
                        c.move_end(cpu, true, false);
                    } else {
                        c.move_forward(cpu, true);
                    }
                    c.clear(cpu);
                }
            }
        }
        VK_INSERT => {
            if shift {
                if !readonly {
                    c.paste(cpu);
                }
            } else if control {
                c.copy(cpu);
            }
        }
        VK_ESCAPE => {
            if ml && dialog {
                super::super::message::post_message(cpu, &[c.e.parent, WM_CLOSE, 0, 0]);
            }
        }
        VK_TAB if ml && dialog => c.out.send(cpu, c.e.parent, WM_NEXTDLGCTL, shift as u32, 0),
        _ => {}
    }
}

// The tasks.

/// The Edit module's steps of the controls' task.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match super::kind(t) {
        K_CALLS => calls_step(cpu, t, value),
        K_PAINT => paint_step(cpu, t, value),
        _ => return_step(cpu, t, value),
    }
}

/// VK_RETURN in a dialog: the default button gets it.
fn return_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let parent = t.var(2);
    match t.step {
        0 => super::super::window::send(cpu, parent, DM_GETDEFID, 0, 0, 1),
        1 => {
            if value >> 16 != DC_HASDEFID {
                return Next::Done(1);
            }
            let child = child_with_id(user(cpu), parent, value & 0xFFFF);
            if child == 0 {
                return Next::Done(1);
            }
            t.set(3, child);
            super::super::window::send(cpu, parent, WM_NEXTDLGCTL, child, 1, 2)
        }
        _ => {
            let child = t.var(3);
            super::super::message::post_message(cpu, &[child, WM_KEYDOWN, VK_RETURN, 0]);
            Next::Done(1)
        }
    }
}

fn paint_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if let Some(next) = paint_head(cpu, t, value) {
        return next;
    }
    if t.step == 3 {
        let (hwnd, hdc, brush) = (t.var(P_HWND), t.var(P_HDC), t.var(P_BRUSH));
        let mode = t.var(P_OWN);
        if mode == PAINT_ERASE {
            let client = client_of(user(cpu), hwnd);
            let back = user(cpu).window(hwnd).map_or(0, |w| *w.control.edit.back);
            let (brush, made) = edit_brush(cpu, hdc, brush, back);
            paint::fill(cpu, hdc, client, brush);
            if made {
                gdi32::delete_object_now(cpu, brush);
            }
            return Next::Done(1);
        }
        draw(cpu, hwnd, hdc, brush, mode == PAINT_PRINT);
        return paint_end(cpu, t, 4);
    }
    Next::Done(0)
}

/// The WM_CTLCOLOR* message an edit's painting sends and the window it
/// goes to (0 for a control on the desktop, which takes
/// DefWindowProcA's). A read-only or disabled edit asks for
/// WM_CTLCOLORSTATIC, but only in a program made for Windows 4.0 or
/// later: Windows 98's USER.EXE sends a program made for an older
/// version CTLCOLOR_EDIT for every edit, in WM_ERASEBKGND and WM_PAINT
/// alike, as Windows 3.1 did.
fn ctl_color(cpu: &mut Cpu, c: &Ctx) -> (u32, u32) {
    if c.e.flags & EF_RICH != 0 {
        return (WM_CTLCOLOREDIT, 0);
    }
    let parent = user(cpu).window(c.hwnd).map_or(0, |w| w.parent);
    let to = if parent == super::super::DESKTOP {
        0
    } else {
        parent
    };
    let static_ = (c.e.flags & EF_DISABLED != 0 || c.e.style & ES_READONLY != 0)
        && !thread_expects_win3(cpu, c.hwnd);
    let ctl = if static_ {
        WM_CTLCOLORSTATIC
    } else {
        WM_CTLCOLOREDIT
    };
    (ctl, to)
}

/// Draw the edit `hwnd` on `hdc` with `brush`, as EDIT_WM_Paint does.
/// A single-line edit fills all of itself with the brush, and so does
/// WM_PRINTCLIENT (`print`), which gets no WM_ERASEBKGND before it. A
/// multi-line edit's WM_PAINT leaves the background to WM_ERASEBKGND:
/// it fills only the band of each line it draws, from the formatting
/// rectangle's left to its right, in the DC's background color when the
/// background mode is OPAQUE. That is what Windows 98's MLDrawText does:
/// each line ends with an ExtTextOut, ETO_OPAQUE in OPAQUE mode, of the
/// rest of the line out to the right edge, an empty line included.
fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32, brush: u32, print: bool) {
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let e = w.control.edit.clone();
    let client = client_of(state, hwnd);
    let (brush, made) = edit_brush(cpu, hdc, brush, *e.back);
    if *e.fore & FORE_SET != 0 {
        dc::set_text_color(cpu, &[hdc, *e.fore & 0x00FF_FFFF]);
    }
    let fill_all = !e.ml() || print;
    let enabled = e.flags & EF_DISABLED == 0;
    let rev = enabled
        && if e.flags & EF_RICH != 0 {
            e.flags & EF_SEL_HIDDEN == 0
        } else {
            e.flags & EF_FOCUSED != 0 || e.style & ES_NOHIDESEL != 0
        };
    dc::save_dc(cpu, &[hdc]);
    clip(cpu, hdc, client);
    let mut inner = client;
    if e.style & WS_BORDER != 0 {
        let mut rc = client;
        if e.ml() {
            if e.style & WS_HSCROLL != 0 {
                rc.bottom += 1;
            }
            if e.style & WS_VSCROLL != 0 {
                rc.right += 1;
            }
        }
        let frame = sysparams::brush(cpu, COLOR_WINDOWFRAME);
        paint::fill(
            cpu,
            hdc,
            Rect::new(rc.left, rc.top, rc.right, rc.top + 1),
            frame,
        );
        paint::fill(
            cpu,
            hdc,
            Rect::new(rc.left, rc.top, rc.left + 1, rc.bottom),
            frame,
        );
        paint::fill(
            cpu,
            hdc,
            Rect::new(rc.left, rc.bottom - 1, rc.right, rc.bottom),
            frame,
        );
        paint::fill(
            cpu,
            hdc,
            Rect::new(rc.right - 1, rc.top, rc.right, rc.bottom),
            frame,
        );
        inner = Rect::new(
            rc.left + 1,
            rc.top + 1,
            (rc.right - 1).max(rc.left + 1),
            (rc.bottom - 1).max(rc.top + 1),
        );
        clip(cpu, hdc, inner);
    }
    if fill_all {
        paint::fill(cpu, hdc, inner, brush);
    }
    clip(cpu, hdc, e.format);
    select_font(cpu, hdc, e.font);
    // A disabled edit's text is gray, unless that is the background's
    // color, as Windows 98's USER.EXE paints it. A multi-line edit of a
    // program made for a Windows before 4.0 keeps the WM_CTLCOLOR text
    // color there.
    if !enabled && (!e.ml() || !thread_expects_win3(cpu, hwnd)) {
        let gray = user(cpu).color(COLOR_GRAYTEXT);
        if dc::get_bk_color(cpu, &[hdc]) != Some(gray) {
            dc::set_text_color(cpu, &[hdc, gray]);
        }
    }
    let lines = e.lines();
    let (first, last) = if e.ml() {
        let end = e.top_shown(&lines) + e.format.bottom - e.format.top;
        let after = lines.partition_point(|l| l.top < end) as i32;
        // Fewer lines than before can end above the first one shown.
        let most = lines.len() as i32 - 1;
        let first = e.y_offset.min(most);
        (first, (after - 1).clamp(first, most))
    } else {
        (0, 0)
    };
    let shown = e.shown().into_owned();
    // The colors of runs, but for a disabled edit, whose text is gray.
    let auto = dc::get_text_color(cpu, &[hdc]).unwrap_or(0);
    let window_text = user(cpu).color(COLOR_WINDOWTEXT);
    let (s, en) = order(e.sel_start, e.sel_end);
    for l in first.max(0)..=last {
        let line = lines[l as usize];
        let (x, y) = e.pos_from_char(&lines, line.index as i32, false);
        if !fill_all && dc::get_bk_mode(cpu, &[hdc]) == Some(dc::OPAQUE) {
            let band = Rect::new(e.format.left, y, e.format.right, y + line.height);
            let opaque = ETO_OPAQUE | ETO_CLIPPED;
            font::draw_text(cpu, hdc, (band.left, y), opaque, Some(band), b"", None);
        }
        let li = line.index;
        let end = li + line.net;
        let s = (s as usize).clamp(li, end);
        let en = (en as usize).clamp(li, end);
        let segments = if rev && s != en {
            vec![(li, s, false), (s, en, true), (en, end, false)]
        } else {
            vec![(li, end, false)]
        };
        let mut x = x;
        for (from, to, selected) in segments {
            for (from, to, run) in e.pieces(from, to) {
                let mut y = y;
                if let Some(run) = run {
                    let (top, handle, color) = e.run_drawn(run, y, line.ascent);
                    select_font(cpu, hdc, handle);
                    let color = match color {
                        _ if !enabled => auto,
                        c if c & FORE_SET != 0 => c & 0x00FF_FFFF,
                        _ => window_text,
                    };
                    dc::set_text_color(cpu, &[hdc, color]);
                    if selected {
                        // The font's box can be lower than the line.
                        let right = x + e.extent(li, from, to);
                        let r = Rect::new(x, y, right, y + line.height);
                        let b = sysparams::brush(cpu, COLOR_HIGHLIGHT);
                        paint::fill(cpu, hdc, r, b);
                    }
                    y = top;
                }
                x += draw_run(cpu, hdc, &e, &shown, (x, y), li, from, to, selected);
            }
        }
    }
    dc::restore_dc(cpu, &[hdc, u32::MAX]);
    if made {
        gdi32::delete_object_now(cpu, brush);
    }
}

/// The brush an edit paints its background with, and whether it was made
/// for this paint, to delete after it: a rich edit's own color
/// (`Edit::back`) with the window text color on the DC, else what
/// `default_brush` gives.
fn edit_brush(cpu: &mut Cpu, hdc: u32, brush: u32, back: u32) -> (u32, bool) {
    if back & BACK_SET == 0 {
        return (default_brush(cpu, hdc, brush, COLOR_WINDOW), false);
    }
    let color = back & 0x00FF_FFFF;
    let text = user(cpu).color(COLOR_WINDOWTEXT);
    dc::set_text_color(cpu, &[hdc, text]);
    dc::set_bk_color(cpu, &[hdc, color]);
    let made = gdi32::create_solid_brush(cpu, &[color]).unwrap_or(0);
    if made == 0 {
        return (default_brush(cpu, hdc, 0, COLOR_WINDOW), false);
    }
    (made, true)
}

/// Make the edit `hwnd` a rich edit control (`riched32`), once its
/// WM_NCCREATE has been: it paints its background itself, its text
/// limit is Rich Edit 1.0's, and it has none of `CHAR_STYLES`.
///
/// A Rich Edit 1.0 control (`rich_10`) that is multi-line wraps its
/// lines unless it asked for ES_AUTOHSCROLL: WS_HSCROLL alone doesn't
/// stop it, as it does an edit's, and Rich Edit takes WS_HSCROLL out of
/// such a control's style. Windows 98 SE's RICHED32 does that
/// (`tests/win32/data/win98-richedit-wrap.md`), and Outpost 2's
/// mission briefings need it (#3228). Rich Edit 2.0 takes WS_HSCROLL as
/// ES_AUTOHSCROLL, as an edit does (fixtures/probe-rich-edit-ole), so its
/// control keeps the edit's style. The scroll bars of either show only while the text
/// doesn't fit, unless the control has ES_DISABLENOSCROLL.
///
/// Rich Edit 1.0 shows its selection before it first has the focus, and
/// 2.0 doesn't (fixtures/probe-rich-edit).
pub fn make_rich(cpu: &mut Cpu, hwnd: u32, rich_10: bool) {
    if let Some(w) = user(cpu).window_mut(hwnd) {
        let asked = w.style;
        let e = &mut w.control.edit;
        if e.flags & EF_CREATED != 0 && e.flags & EF_RICH == 0 {
            e.flags |= EF_RICH;
            if rich_10 {
                e.flags |= EF_RICH_10;
            }
            if !rich_10 && asked & ES_NOHIDESEL == 0 {
                e.flags |= EF_SEL_HIDDEN;
            }
            if asked & ES_DISABLENOSCROLL != 0 {
                e.flags |= EF_KEEP_BARS;
            }
            if rich_10 && e.style & ES_MULTILINE != 0 && asked & ES_AUTOHSCROLL == 0 {
                e.style &= !(ES_AUTOHSCROLL | WS_HSCROLL);
                w.style &= !WS_HSCROLL;
            }
            e.style &= !CHAR_STYLES;
            e.host.options = asked & rich::ES_SELECTIONBAR;
            if e.limit == BUFLIMIT_INITIAL {
                e.limit = RICH_LIMIT;
            }
        }
    }
}

/// How many bytes of new text the edit `hwnd` takes under its text
/// limit: in place of all its text, or with `selection` in place of its
/// selection, as EM_REPLACESEL counts.
pub fn room(cpu: &mut Cpu, hwnd: u32, selection: bool) -> u32 {
    user(cpu).window(hwnd).map_or(0, |w| {
        let e = &w.control.edit;
        let kept = if selection {
            let (s, t) = order(e.sel_start, e.sel_end);
            (e.len() as u32).saturating_sub(t - s)
        } else {
            0
        };
        e.limit.saturating_sub(kept)
    })
}

/// EM_SETBKGNDCOLOR's work on the rich edit `hwnd`: its background is
/// `color`, or the window color for None. Gives the color it had, and
/// repaints it.
pub fn set_background(cpu: &mut Cpu, hwnd: u32, color: Option<u32>) -> u32 {
    let window = user(cpu).color(COLOR_WINDOW);
    let Some(w) = user(cpu).window_mut(hwnd) else {
        return 0;
    };
    let back = &mut w.control.edit.back;
    let old = if **back & BACK_SET != 0 {
        **back & 0x00FF_FFFF
    } else {
        window
    };
    **back = color.map_or(0, |c| BACK_SET | (c & 0x00FF_FFFF));
    paint::invalidate_rect(cpu, &[hwnd, 0, 1]);
    old
}

/// EM_SETEVENTMASK for the rich edit `hwnd`: keeps the bits of `mask`
/// that ask for notifications it sends (`ENM_KEPT`) and gives the mask
/// it had, those bits of it.
pub fn set_event_mask(cpu: &mut Cpu, hwnd: u32, mask: u32) -> u32 {
    let Some(w) = user(cpu).window_mut(hwnd) else {
        return 0;
    };
    let flags = &mut w.control.edit.flags;
    let old = (*flags >> EF_ENM_SHIFT) & ENM_KEPT;
    *flags = (*flags & !(ENM_KEPT << EF_ENM_SHIFT)) | ((mask & ENM_KEPT) << EF_ENM_SHIFT);
    old
}

/// EM_GETEVENTMASK for the rich edit `hwnd`, as `set_event_mask` keeps it.
pub fn event_mask(cpu: &mut Cpu, hwnd: u32) -> u32 {
    user(cpu)
        .window(hwnd)
        .map_or(0, |w| (w.control.edit.flags >> EF_ENM_SHIFT) & ENM_KEPT)
}

/// Whether the edit `hwnd` has no text.
pub fn is_empty(cpu: &mut Cpu, hwnd: u32) -> bool {
    user(cpu)
        .window(hwnd)
        .is_some_and(|w| w.control.edit.len() == 0)
}

/// The text of the edit `hwnd`.
pub fn text_of(cpu: &mut Cpu, hwnd: u32) -> Vec<u8> {
    user(cpu)
        .window(hwnd)
        .map_or_else(Vec::new, |w| w.control.edit.text.clone())
}

/// Where the selection of the edit `hwnd` ends.
pub fn selection_end(cpu: &mut Cpu, hwnd: u32) -> u32 {
    user(cpu).window(hwnd).map_or(0, |w| {
        let e = &w.control.edit;
        order(e.sel_start, e.sel_end).1
    })
}

/// The color of the first character of the rich edit `hwnd`, or that of
/// new text in an empty one. None is the window text color.
pub fn foreground(cpu: &mut Cpu, hwnd: u32) -> Option<u32> {
    let fore = user(cpu).window(hwnd).map_or(0, |w| {
        let e = &w.control.edit;
        e.formats.runs.first().map_or(*e.fore, |r| r.color)
    });
    (fore & FORE_SET != 0).then_some(fore & 0x00FF_FFFF)
}

/// Draw `from` to `to` of the line starting at `start` at (`x`, `y`),
/// a multi-line edit's tabs as gaps: its width.
#[allow(clippy::too_many_arguments)]
fn draw_run(
    cpu: &mut Cpu,
    hdc: u32,
    e: &Edit,
    shown: &[u8],
    (x, y): (i32, i32),
    start: usize,
    from: usize,
    to: usize,
    selected: bool,
) -> i32 {
    if from >= to {
        return 0;
    }
    let mut cx = x;
    let mut run = from;
    for i in from..=to {
        if i == to || e.ml() && shown[i] == b'\t' {
            text_out(cpu, hdc, (cx, y), &shown[run..i], selected);
            cx += e.extent(start, run, i);
            if i < to {
                let w = e.extent(start, i, i + 1);
                if selected {
                    let r = Rect::new(cx, y, cx + w, y + e.line_height());
                    let b = sysparams::brush(cpu, COLOR_HIGHLIGHT);
                    paint::fill(cpu, hdc, r, b);
                }
                cx += w;
            }
            run = i + 1;
        }
    }
    cx - x
}

/// Clip `hdc` to `r` as well.
pub(super) fn clip(cpu: &mut Cpu, hdc: u32, r: Rect) {
    let args = [
        hdc,
        r.left as u32,
        r.top as u32,
        r.right as u32,
        r.bottom as u32,
    ];
    dc::intersect_clip_rect(cpu, &args);
}

crate::state_fields!(Edit {
    style,
    parent,
    text,
    limit,
    sel_start,
    sel_end,
    flags,
    font,
    line_height,
    char_width,
    widths,
    x_offset,
    y_offset,
    left_margin,
    right_margin,
    format,
    password,
    undo_text,
    undo_pos,
    undo_count,
    tabs,
    word_break,
    handle,
    bars,
    back,
    fore,
    formats,
    host
});

#[cfg(test)]
mod tests {
    use super::*;

    /// A font of 8 pixels a byte, where 82h is a lead byte whose
    /// characters are 16 wide.
    fn shift_jis_edit(text: &[u8]) -> Edit {
        let mut widths = vec![8; 512];
        widths[256..].fill(0);
        widths[0x82] = 16;
        widths[256 + 0x82] = 1;
        Edit {
            text: text.to_vec(),
            widths,
            ..Edit::default()
        }
    }

    /// A double-byte character takes its own width once, and a position
    /// at its trail byte is after it.
    #[test]
    fn a_double_byte_character_is_measured_once() {
        // "a", あ (82h A0h), "b".
        let e = shift_jis_edit(&[b'a', 0x82, 0xA0, b'b']);
        assert_eq!(e.extent(0, 0, 4), 8 + 16 + 8);
        assert_eq!(e.extent(0, 0, 3), 8 + 16);
        assert_eq!(e.extent(0, 2, 4), 8);
        // Without lead bytes each byte is a character.
        let mut w = shift_jis_edit(&[b'a', 0x82, 0xA0, b'b']);
        w.widths.truncate(256);
        assert_eq!(w.extent(0, 0, 4), 8 + 16 + 8 + 8);
    }

    /// EM_SETTARGETDEVICE's width can be any number. One that came out
    /// negative in pixels had the lines go on past the text's end, which
    /// ended the emulator.
    #[test]
    fn lines_hold_all_of_the_text_at_any_page_width() {
        let mut e = shift_jis_edit(b"ab");
        e.style = ES_MULTILINE;
        for twips in [3, i32::MAX as u32, i32::MIN as u32, u32::MAX] {
            e.host.wrap = twips;
            let length: usize = e.lines().iter().map(|l| l.length).sum();
            assert_eq!(length, 2, "{twips:X}");
        }
    }
}
