//! Messages between 16-bit and 32-bit code: a 16-bit window procedure
//! USER32 calls (through its 32-bit slot, thunk.rs), a 32-bit one 16-bit
//! code calls, and the messages 16-bit programs send and post. Windows
//! 3.1's messages pack some parameters differently (WM_COMMAND,
//! WM_ACTIVATE, the scroll bars' and menus' messages), have one
//! WM_CTLCOLOR for Win32's seven, number the controls' messages from
//! WM_USER, and point to structures of 16-bit fields; each is
//! translated, the structures copied to the other side's stack and
//! back. A message 16-bit code sends to a 16-bit window procedure of
//! its own thread isn't translated: the procedure gets it as it was
//! sent (`send16`).
//!
//! The translations follow Wine's user.exe16 message.c (LGPL 2.1 or
//! later, copyright 1993-1996 Alexandre Julliard and others).

use super::Thunk;
use super::handles::{icon16, icon32, menu16, menu32};
use super::thunk::{self, EAX, EDX, ESP, KIND_DLGPROC};
use crate::cpu::{Cpu, Seg};
use crate::dpmi::Context;

const WM_CREATE: u32 = 0x0001;
const WM_ACTIVATE: u32 = 0x0006;
const WM_SETTEXT: u32 = 0x000C;
const WM_GETTEXT: u32 = 0x000D;
const WM_CTLCOLOR16: u32 = 0x0019;
const WM_WININICHANGE: u32 = 0x001A;
const WM_DEVMODECHANGE: u32 = 0x001B;
const WM_ACTIVATEAPP: u32 = 0x001C;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_DRAWITEM: u32 = 0x002B;
const WM_MEASUREITEM: u32 = 0x002C;
/// CtlType of a menu's item in WM_DRAWITEM.
const ODT_MENU: u32 = 1;
const WM_DELETEITEM: u32 = 0x002D;
const WM_VKEYTOITEM: u32 = 0x002E;
const WM_CHARTOITEM: u32 = 0x002F;
const WM_GETFONT: u32 = 0x0031;
const WM_QUERYDRAGICON: u32 = 0x0037;
const WM_COMPAREITEM: u32 = 0x0039;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_GETICON: u32 = 0x007F;
const WM_SETICON: u32 = 0x0080;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_GETDLGCODE: u32 = 0x0087;
const WM_COMMAND: u32 = 0x0111;
const WM_HSCROLL: u32 = 0x0114;
const WM_VSCROLL: u32 = 0x0115;
const WM_INITMENU: u32 = 0x0116;
const WM_INITMENUPOPUP: u32 = 0x0117;
const WM_MENUSELECT: u32 = 0x011F;
const WM_MENUCHAR: u32 = 0x0120;
const WM_CTLCOLORMSGBOX: u32 = 0x0132;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_PARENTNOTIFY: u32 = 0x0210;
const WM_MDICREATE: u32 = 0x0220;
const WM_MDIACTIVATE: u32 = 0x0222;
const WM_MDIGETACTIVE: u32 = 0x0229;
const WM_MDISETMENU: u32 = 0x0230;
const WM_MDIREFRESHMENU: u32 = 0x0234;
const WS_EX_MDICHILD: u32 = 0x0040;
const WM_DESTROY: u32 = 0x0002;
const WM_USER: u32 = 0x0400;

/// The 16-bit and 32-bit numbers of the controls' messages: Windows 3.1
/// numbers them from WM_USER, Win32 below it.
const EM_GETSEL: u32 = 0x00B0;
const LB_ADDSTRING: u32 = 0x0180;
const CB_GETEDITSEL: u32 = 0x0140;
const BM_GETCHECK: u32 = 0x00F0;
const STM_SETICON: u32 = 0x0170;
const STM_GETICON: u32 = 0x0171;
const SBM_SETPOS: u32 = 0x00E0;
const SBM_ENABLE_ARROWS: u32 = 0x00E4;

/// The scroll bar's messages that pack the range differently: Windows
/// 3.1's SBM_SETRANGE takes it in lParam's two words and redraws when
/// wParam isn't 0, and its SBM_GETRANGE returns it the same way. Win32's
/// take and fill two integers.
const SBM_SETRANGE: u32 = 0x00E2;
const SBM_GETRANGE: u32 = 0x00E3;
const SBM_SETRANGEREDRAW: u32 = 0x00E6;

/// The edit control's message that packs the selection differently:
/// Windows 3.1's EM_SETSEL takes the start and the end in lParam's two
/// words, a start of FFFFh to remove the selection, and in wParam
/// whether to leave the caret out of view. Win32's takes them in wParam
/// and lParam, -1 for FFFFh.
const EM_SETSEL: u32 = 0x00B1;

/// The controls' messages that take strings and other pointers.
const EM_GETRECT: u32 = 0x00B2;
const EM_SETRECT: u32 = 0x00B3;
const EM_SETRECTNP: u32 = 0x00B4;
const EM_GETLINE: u32 = 0x00C4;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_SETTABSTOPS: u32 = 0x00CB;
const LB_INSERTSTRING: u32 = 0x0181;
const LB_SELECTSTRING: u32 = 0x018C;
const LB_DIR: u32 = 0x018D;
const LB_FINDSTRING: u32 = 0x018F;
const LB_GETTEXT: u32 = 0x0189;
const LB_GETSELITEMS: u32 = 0x0191;
const LB_SETTABSTOPS: u32 = 0x0192;
const LB_GETITEMRECT: u32 = 0x0198;
const LB_FINDSTRINGEXACT: u32 = 0x01A2;
const LB_ADDFILE: u32 = 0x0196;
const CB_ADDSTRING: u32 = 0x0143;
const CB_DIR: u32 = 0x0145;
const CB_FINDSTRING: u32 = 0x014C;
const CB_GETLBTEXT: u32 = 0x0148;
const CB_INSERTSTRING: u32 = 0x014A;
const CB_SELECTSTRING: u32 = 0x014D;
const CB_GETDROPPEDCONTROLRECT: u32 = 0x0152;
const CB_FINDSTRINGEXACT: u32 = 0x0158;

/// The controls' messages that take an item's index in wParam, which a
/// Win16 program passes as 16 bits: FFFFh is -1, as for those above.
/// NFL Football for Windows clears one list's selection with
/// LB_SETCURSEL FFFFh.
const LB_DELETESTRING: u32 = 0x0182;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETSEL: u32 = 0x0187;
const LB_GETTEXTLEN: u32 = 0x018A;
const LB_SETTOPINDEX: u32 = 0x0197;
const LB_GETITEMDATA: u32 = 0x0199;
const LB_SETITEMDATA: u32 = 0x019A;
const LB_SETCARETINDEX: u32 = 0x019E;
const CB_DELETESTRING: u32 = 0x0144;
const CB_GETLBTEXTLEN: u32 = 0x0149;
const CB_SETCURSEL: u32 = 0x014E;
const CB_GETITEMDATA: u32 = 0x0150;
const CB_SETITEMDATA: u32 = 0x0151;
const CB_SETITEMHEIGHT: u32 = 0x0153;
const CB_GETITEMHEIGHT: u32 = 0x0154;
/// LB_SETSEL takes the index in lParam's low word, FFFFh for every item.
const LB_SETSEL: u32 = 0x0185;

/// What is written back when a call returns, and how what it returned
/// is converted: `Fix` values in `data` after the message's number.
const FIX_NONE: u32 = 0;
/// A structure copied to the 16-bit side: its kind, the 32-bit and the
/// 16-bit addresses.
const FIX_MINMAX: u32 = 1;
const FIX_WINDOWPOS: u32 = 2;
const FIX_RECT: u32 = 3;
const FIX_NCCALC: u32 = 4;
const FIX_MEASURE: u32 = 5;
/// A buffer the callee filled: its length is what the call returned.
const FIX_TEXT: u32 = 6;
/// A buffer with a NUL-terminated string the callee filled.
const FIX_STRING: u32 = 7;
/// An array of `len` integers the callee filled, 16-bit and 32-bit.
const FIX_INTS: u32 = 8;
/// A scroll bar's range: the 32-bit addresses of its two integers, and
/// the value Windows 3.1's SBM_GETRANGE returns has both.
const FIX_RANGE: u32 = 9;
/// A buffer of `len` bytes the callee filled whatever it returned: a
/// list box's item data, for LB_GETTEXT on one without strings.
const FIX_BYTES: u32 = 10;
/// EM_GETLINE's buffer, a copy of the caller's of `len` bytes: the line
/// the call returned the length of and the byte after it, which the edit
/// control makes a NUL when the buffer has room.
const FIX_LINE: u32 = 11;
/// WM_MDIGETACTIVE: Win32 writes `fMaximized` to `*lParam` and returns
/// `hwndActive`; Win16 returns `MAKELONG(hwndActive, fMaximized)`.
const FIX_MDIGETACTIVE: u32 = 12;
/// WM_MDISETMENU / WM_MDIREFRESHMENU on an MDIClient: convert the returned
/// frame HMENU between 16-bit and 32-bit handles.
const FIX_MDISETMENU: u32 = 13;

fn is_mdiclient(cpu: &Cpu, hwnd: u32) -> bool {
    cpu.bus
        .win32
        .user
        .window(hwnd)
        .is_some_and(|w| w.control.mdi.client)
}

fn is_mdichild(cpu: &Cpu, hwnd: u32) -> bool {
    cpu.bus
        .win32
        .user
        .window(hwnd)
        .is_some_and(|w| w.ex_style & WS_EX_MDICHILD != 0 || is_mdiclient(cpu, w.parent))
}

fn lo(v: u32) -> u32 {
    v & 0xFFFF
}

fn hi(v: u32) -> u32 {
    v >> 16
}

fn make_long(low: u32, high: u32) -> u32 {
    (high & 0xFFFF) << 16 | low & 0xFFFF
}

pub(super) fn sx(v: u32) -> u32 {
    v as u16 as i16 as i32 as u32
}

/// Space on the 16-bit stack, below where a call's frame goes, for the
/// structures a 16-bit procedure is passed.
pub(super) struct Stack16 {
    pub(super) ss: u16,
    base: u32,
    pub(super) sp: u16,
}

impl Stack16 {
    pub(super) fn new(cpu: &Cpu, (ss, sp): (u16, u16)) -> Stack16 {
        let base = super::selector_base(cpu, ss).map_or(0, |(b, _, _)| b);
        Stack16 { ss, base, sp }
    }

    /// `len` bytes: their 16:16 address and their linear one.
    pub(super) fn alloc(&mut self, len: u32) -> (u32, u32) {
        self.sp = self.sp.wrapping_sub((len as u16 + 3) & !3);
        let lin = self.base.wrapping_add(self.sp as u32);
        ((self.ss as u32) << 16 | self.sp as u32, lin)
    }
}

/// Space on the 32-bit stack, below where a call goes.
struct Stack32 {
    top: u32,
}

impl Stack32 {
    fn alloc(&mut self, len: u32) -> u32 {
        self.top = (self.top - len.next_multiple_of(4)) & !3;
        self.top
    }
}

fn r16(cpu: &Cpu, at: u32) -> u32 {
    super::read_16(cpu, at) as u32
}

fn r32(cpu: &Cpu, at: u32) -> u32 {
    super::read_32(cpu, at)
}

fn w16(cpu: &mut Cpu, at: u32, v: u32) {
    super::write_16(cpu, at, v as u16);
}

fn w32(cpu: &mut Cpu, at: u32, v: u32) {
    super::write_32(cpu, at, v);
}

/// Copy `n` 32-bit integers at `from` to 16-bit ones at `to`, or back
/// (sign-extended) with `widen`.
fn copy_ints(cpu: &mut Cpu, from: u32, to: u32, n: u32, widen: bool) {
    for i in 0..n {
        if widen {
            let v = sx(r16(cpu, from + 2 * i));
            w32(cpu, to + 4 * i, v);
        } else {
            let v = r32(cpu, from + 4 * i);
            w16(cpu, to + 2 * i, v);
        }
    }
}

/// Copy `n` 16-bit RECTs at `from` to 32-bit ones at `to`: the left and
/// top edges sign-extended, the right and bottom ones that far from them.
/// A window near x = 32767 has a right edge that wraps to a negative
/// number in 16 bits; widened alone, it would make the rectangle empty.
fn widen_rects(cpu: &mut Cpu, from: u32, to: u32, n: u32) {
    for k in 0..n {
        for j in 0..2 {
            let (at16, at) = (from + 8 * k + 2 * j, to + 16 * k + 4 * j);
            let first = r16(cpu, at16);
            let second = r16(cpu, at16 + 4);
            let size = (second as u16).wrapping_sub(first as u16) as i16 as i32 as u32;
            w32(cpu, at, sx(first));
            w32(cpu, at + 8, sx(first).wrapping_add(size));
        }
    }
}

/// Copy `n` 16-bit integers at `from` back over the 32-bit ones at `to`
/// that they were made from, each widened to the value nearest the one
/// it replaces. A 16-bit procedure works on coordinates modulo 64K, as
/// Windows 3.1's USER does: a window moved to x = 32700 has a right
/// edge that wraps to a negative number, and the client rectangle its
/// WM_NCCALCSIZE gives back has to keep the 32-bit edges it came from,
/// or the client area stays empty after the window moves back.
fn copy_ints_back(cpu: &mut Cpu, from: u32, to: u32, n: u32) {
    for i in 0..n {
        let old = r32(cpu, to + 4 * i);
        let delta = (r16(cpu, from + 2 * i) as u16).wrapping_sub(old as u16) as i16;
        w32(cpu, to + 4 * i, old.wrapping_add(delta as i32 as u32));
    }
}

/// Copy a string (with its NUL) at the linear `from` to `to`.
fn copy_string(cpu: &mut Cpu, from: u32, to: u32) {
    let mut s = super::string_bytes(cpu, from, 0x1_0000);
    s.push(0);
    super::poke(cpu, to, &s);
}

/// The class of the window `hwnd`, by the names USER32 gives the
/// system's, lower case. A scroll bar control of a program's own class
/// (`SCROLL_CONTROL`, Delphi's TScrollBar) is a "scrollbar": USER32's
/// SetScrollRange and GetScrollRange with SB_CTL send it SBM_SETRANGE
/// and SBM_GETRANGE, whose two integers and pointers have to reach its
/// 16-bit procedure packed as Windows 3.1's, as for SCROLLBAR's own.
fn class_name(cpu: &Cpu, hwnd: u32) -> String {
    let user = &cpu.bus.win32.user;
    if user
        .window(hwnd)
        .is_some_and(|w| w.flags & crate::win32::user32::window::SCROLL_CONTROL != 0)
    {
        return "scrollbar".into();
    }
    user.window(hwnd)
        .and_then(|w| user.classes.get(w.class as usize))
        .and_then(|c| c.as_ref())
        .map_or(String::new(), |c| c.name.to_ascii_lowercase())
}

/// The system's control whose window procedure `proc` is, by the name
/// of its class, lower case: the system class with that procedure, if
/// it is one of the controls whose messages Win32 numbers differently.
/// The classes' procedures are looked at, not USER32's exports by name,
/// as this runs for every WM_USER message 16-bit code sends.
fn control_of_proc(cpu: &Cpu, proc: u32) -> Option<String> {
    const CONTROLS: [&str; 7] = [
        "edit",
        "listbox",
        "combolbox",
        "combobox",
        "button",
        "static",
        "scrollbar",
    ];
    if proc == 0 {
        return None;
    }
    let class = cpu
        .bus
        .win32
        .user
        .classes
        .iter()
        .flatten()
        .find(|c| c.system && c.proc == proc)?;
    let name = class.name.to_ascii_lowercase();
    CONTROLS.contains(&name.as_str()).then_some(name)
}

/// A 16-bit program's message to the window `hwnd` as Win32 numbers it:
/// the controls' messages of the system's classes moved down from
/// WM_USER. `target` is the 32-bit procedure that gets it, when it is
/// known: a control's procedure takes them as its own control's
/// messages whatever the window's class is called. A superclass of a
/// control (Delphi's TListBox, whose procedure passes what it doesn't
/// handle on to LISTBOX's with CallWindowProc) gets the message as the
/// control's procedure would get it on Windows 3.1, and it is the call
/// of that procedure that translates it.
fn control_msg32(cpu: &Cpu, hwnd: u32, msg: u32, target: u32) -> u32 {
    if !(WM_USER..WM_USER + 0x40).contains(&msg) {
        return msg;
    }
    let n = msg - WM_USER;
    let class = control_of_proc(cpu, target).unwrap_or_else(|| class_name(cpu, hwnd));
    match class.as_str() {
        "edit" if n <= 0x29 => EM_GETSEL + n,
        "listbox" | "combolbox" if (1..=0x2A).contains(&n) => LB_ADDSTRING + n - 1,
        "combobox" if n <= 0x1C => CB_GETEDITSEL + n,
        "button" if n <= 4 => BM_GETCHECK + n,
        "static" if n <= 3 => STM_SETICON + n,
        "scrollbar" if n <= 4 => SBM_SETPOS + n,
        _ => msg,
    }
}

/// Win32's number of a control's message back to Windows 3.1's, for the
/// window `hwnd`.
fn control_msg16(cpu: &Cpu, hwnd: u32, msg: u32) -> u32 {
    let class = class_name(cpu, hwnd);
    match class.as_str() {
        "edit" if (EM_GETSEL..=EM_GETSEL + 0x29).contains(&msg) => msg - EM_GETSEL + WM_USER,
        "listbox" | "combolbox" if (LB_ADDSTRING..=LB_ADDSTRING + 0x29).contains(&msg) => {
            msg - LB_ADDSTRING + WM_USER + 1
        }
        "combobox" if (CB_GETEDITSEL..=CB_GETEDITSEL + 0x1C).contains(&msg) => {
            msg - CB_GETEDITSEL + WM_USER
        }
        "button" if (BM_GETCHECK..=BM_GETCHECK + 4).contains(&msg) => msg - BM_GETCHECK + WM_USER,
        "static" if (STM_SETICON..=STM_SETICON + 3).contains(&msg) => msg - STM_SETICON + WM_USER,
        "scrollbar" if (SBM_SETPOS..=SBM_ENABLE_ARROWS).contains(&msg) => {
            msg - SBM_SETPOS + WM_USER
        }
        "scrollbar" if msg == SBM_SETRANGEREDRAW => SBM_SETRANGE - SBM_SETPOS + WM_USER,
        _ => msg,
    }
}

/// Whether the message targets an MCIWndClass window or MCIWndProc
/// (directly or through CallWindowProc from a 16-bit subclass).
fn is_mciwnd(cpu: &Cpu, hwnd: u32, target: u32) -> bool {
    let proc = crate::win32::vfw::mciwnd::proc_address(cpu);
    proc != 0
        && (target == proc
            || crate::win32::user32::class::of(&cpu.bus.win32.user, hwnd)
                .is_some_and(|class| class.proc == proc))
}

/// MCIWnd messages handled by `win32::vfw::mciwnd` whose 16-bit lParam
/// carries a far pointer (probed on Windows 98 SE in
/// `fixtures/probe-win16-mciwnd` and `fixtures/probe-mciwnd-create`).
const MCI_OPEN: u32 = 0x0803;
const MCIWNDM_GETPOSITIONA: u32 = WM_USER + 102;
const MCIWNDM_GETMODEA: u32 = WM_USER + 106;
const MCIWNDM_SETTIMERS: u32 = WM_USER + 129;
const MCIWNDM_GET_SOURCE: u32 = WM_USER + 140;
const MCIWNDM_PUT_SOURCE: u32 = WM_USER + 141;
const MCIWNDM_GET_DEST: u32 = WM_USER + 142;
const MCIWNDM_PUT_DEST: u32 = WM_USER + 143;
const MCIWNDM_OPENA: u32 = WM_USER + 153;
/// Past MCIWNDM_LAST (WM_USER + 252) so DefWindowProc returns 0 silently.
const MCIWNDM_IGNORED16: u32 = WM_USER + 253;

/// A message 16-bit code sends or passes on, as 32-bit code gets it:
/// (msg, wParam, lParam), the structures it points to copied to `stack`,
/// and what to write back when it returns (`data` grows).
#[allow(clippy::too_many_arguments)]
fn to32(
    cpu: &mut Cpu,
    hwnd: u32,
    msg16: u32,
    wp: u32,
    lp: u32,
    target: u32,
    stack: &mut Stack32,
    data: &mut Vec<u32>,
) -> (u32, u32, u32) {
    let msg = control_msg32(cpu, hwnd, msg16, target);
    let flat = |cpu: &Cpu, lp: u32| super::linear(cpu, lp);
    data.push(msg);

    match msg {
        WM_CREATE | WM_NCCREATE => {
            let cs16 = flat(cpu, lp);
            let cs = stack.alloc(48);
            if cs16 != 0 {
                let instance = super::handles::instance32(cpu, r16(cpu, cs16 + 4) as u16);
                let menu = menu32(r16(cpu, cs16 + 6) as u16);
                let name = r32(cpu, cs16 + 22);
                let class = r32(cpu, cs16 + 26);
                let fields = [
                    r32(cpu, cs16),
                    instance,
                    menu,
                    r16(cpu, cs16 + 8),
                    sx(r16(cpu, cs16 + 10)),
                    sx(r16(cpu, cs16 + 12)),
                    sx(r16(cpu, cs16 + 14)),
                    sx(r16(cpu, cs16 + 16)),
                    r32(cpu, cs16 + 18),
                    flat(cpu, name),
                    if hi(class) == 0 {
                        class
                    } else {
                        flat(cpu, class)
                    },
                    r32(cpu, cs16 + 30),
                ];
                for (i, f) in fields.into_iter().enumerate() {
                    w32(cpu, cs + 4 * i as u32, f);
                }
            }
            data.push(FIX_NONE);
            (msg, wp, if cs16 == 0 { 0 } else { cs })
        }
        WM_MDICREATE => {
            // MDICREATESTRUCT: the names flat, the owner an instance of
            // 32-bit code, the position and size widened (CW_USEDEFAULT
            // to Win32's).
            let mc16 = flat(cpu, lp);
            let mc = stack.alloc(36);
            if mc16 != 0 {
                let class = r32(cpu, mc16);
                let coord = |v: u32| if v == 0x8000 { 0x8000_0000 } else { sx(v) };
                let fields = [
                    if hi(class) == 0 {
                        class
                    } else {
                        flat(cpu, class)
                    },
                    flat(cpu, r32(cpu, mc16 + 4)),
                    super::handles::instance32(cpu, r16(cpu, mc16 + 8) as u16),
                    coord(r16(cpu, mc16 + 10)),
                    coord(r16(cpu, mc16 + 12)),
                    coord(r16(cpu, mc16 + 14)),
                    coord(r16(cpu, mc16 + 16)),
                    r32(cpu, mc16 + 18),
                    r32(cpu, mc16 + 22),
                ];
                for (i, f) in fields.into_iter().enumerate() {
                    w32(cpu, mc + 4 * i as u32, f);
                }
            }
            data.push(FIX_NONE);
            (msg, wp, if mc16 == 0 { 0 } else { mc })
        }
        WM_MDIACTIVATE if is_mdiclient(cpu, hwnd) => {
            data.push(FIX_NONE);
            (msg, lo(wp), lp)
        }
        WM_MDIACTIVATE if is_mdichild(cpu, hwnd) => {
            data.push(FIX_NONE);
            // Sent to an MDI child (e.g. DefMDIChildProc / CallWindowProc):
            // Win16 lParam = MAKELONG(hwndActivate, hwndDeactivate), while
            // Win32 has wParam = hwndDeactivate, lParam = hwndActivate
            // (Microsoft Win32 SDK, Multiple Document Interface Messages:
            // WM_MDIACTIVATE; fixtures/probe-win16-mdi).
            (msg, hi(lp), lo(lp))
        }
        WM_MDIGETACTIVE if is_mdiclient(cpu, hwnd) => {
            let zoomed = stack.alloc(4);
            w32(cpu, zoomed, 0);
            data.extend([FIX_MDIGETACTIVE, zoomed, 0]);
            (msg, 0, zoomed)
        }
        WM_MDISETMENU if is_mdiclient(cpu, hwnd) => {
            // Windows 98 SE returns MAKELONG(old_frame_menu, old_window_menu)
            // for Win16 WM_MDISETMENU (both wParam == 0 and wParam != 0),
            // whereas WM_MDIREFRESHMENU (0x0234) returns HIWORD = 0
            // (fixtures/probe-win16-mdi).
            let old_win = cpu
                .bus
                .win32
                .user
                .window(hwnd)
                .map_or(0, |w| w.control.mdi.window_menu);
            data.extend([FIX_MDISETMENU, old_win, 0]);
            if wp != 0 {
                (WM_MDIREFRESHMENU, 0, 0)
            } else {
                (msg, menu32(lo(lp) as u16), menu32(hi(lp) as u16))
            }
        }
        WM_MDIREFRESHMENU if is_mdiclient(cpu, hwnd) => {
            data.extend([FIX_MDISETMENU, 0, 0]);
            (msg, 0, 0)
        }
        WM_GETMINMAXINFO => {
            let p16 = flat(cpu, lp);
            let p = stack.alloc(40);
            copy_ints(cpu, p16, p, 10, true);
            data.extend([FIX_MINMAX, p, p16]);
            (msg, wp, p)
        }
        WM_GETDLGCODE => {
            let m16 = flat(cpu, lp);
            let m = if m16 == 0 {
                0
            } else {
                let m = stack.alloc(28);
                stack.top = msg32(cpu, m16, m);
                m
            };
            data.push(FIX_NONE);
            (msg, lo(wp), m)
        }
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => {
            let p16 = flat(cpu, lp);
            let p = stack.alloc(28);
            windowpos32(cpu, p16, p);
            data.extend([FIX_WINDOWPOS, p, p16]);
            (msg, wp, p)
        }
        WM_NCCALCSIZE => {
            let p16 = flat(cpu, lp);
            if wp != 0 {
                let p = stack.alloc(52);
                widen_rects(cpu, p16, p, 3);
                let pos16 = flat(cpu, r32(cpu, p16 + 24));
                let pos = stack.alloc(28);
                if pos16 != 0 {
                    windowpos32(cpu, pos16, pos);
                }
                w32(cpu, p + 48, if pos16 == 0 { 0 } else { pos });
                data.extend([FIX_NCCALC, p, p16]);
                (msg, wp, p)
            } else {
                let p = stack.alloc(16);
                widen_rects(cpu, p16, p, 1);
                data.extend([FIX_RECT, p, p16]);
                (msg, wp, p)
            }
        }
        WM_DRAWITEM => {
            let d16 = flat(cpu, lp);
            let d = stack.alloc(48);
            let menu = r16(cpu, d16) == ODT_MENU;
            for i in 0..7 {
                let mut v = r16(cpu, d16 + 2 * i);
                if menu && i == 5 {
                    v = super::handles::menu32(v as u16);
                }
                w32(cpu, d + 4 * i, v);
            }
            copy_ints(cpu, d16 + 14, d + 28, 4, true);
            let v = r32(cpu, d16 + 22);
            w32(cpu, d + 44, v);
            data.push(FIX_NONE);
            (msg, wp, d)
        }
        WM_MEASUREITEM => {
            let m16 = flat(cpu, lp);
            let m = stack.alloc(24);
            for i in 0..5 {
                let v = r16(cpu, m16 + 2 * i);
                w32(cpu, m + 4 * i, v);
            }
            let v = r32(cpu, m16 + 10);
            w32(cpu, m + 20, v);
            data.extend([FIX_MEASURE, m, m16]);
            (msg, wp, m)
        }
        WM_DELETEITEM => {
            let d16 = flat(cpu, lp);
            let d = stack.alloc(20);
            for i in 0..4 {
                let v = r16(cpu, d16 + 2 * i);
                w32(cpu, d + 4 * i, v);
            }
            let v = r32(cpu, d16 + 8);
            w32(cpu, d + 16, v);
            data.push(FIX_NONE);
            (msg, wp, d)
        }
        WM_COMPAREITEM => {
            let c16 = flat(cpu, lp);
            let c = stack.alloc(32);
            let fields = [
                r16(cpu, c16),
                r16(cpu, c16 + 2),
                r16(cpu, c16 + 4),
                r16(cpu, c16 + 6),
                r32(cpu, c16 + 8),
                r16(cpu, c16 + 12),
                r32(cpu, c16 + 14),
                0,
            ];
            for (i, f) in fields.into_iter().enumerate() {
                w32(cpu, c + 4 * i as u32, f);
            }
            data.push(FIX_NONE);
            (msg, wp, c)
        }
        WM_COMMAND => {
            data.push(FIX_NONE);
            (msg, make_long(wp, hi(lp)), lo(lp))
        }
        WM_ACTIVATE | WM_CHARTOITEM | WM_VKEYTOITEM => {
            data.push(FIX_NONE);
            (msg, make_long(wp, hi(lp)), lo(lp))
        }
        WM_HSCROLL | WM_VSCROLL => {
            data.push(FIX_NONE);
            (msg, make_long(wp, lo(lp)), hi(lp))
        }
        WM_MENUSELECT => {
            data.push(FIX_NONE);
            let flags = lo(lp);
            if flags == 0xFFFF && hi(lp) == 0 {
                (msg, 0xFFFF_0000, 0)
            } else {
                (msg, make_long(wp, flags), menu32(hi(lp) as u16))
            }
        }
        WM_MENUCHAR => {
            data.push(FIX_NONE);
            (msg, make_long(wp, lo(lp)), menu32(hi(lp) as u16))
        }
        WM_INITMENU | WM_INITMENUPOPUP => {
            data.push(FIX_NONE);
            (msg, menu32(wp as u16), lp)
        }
        WM_CTLCOLOR16 => {
            let last = data.len() - 1;
            data[last] = WM_CTLCOLORMSGBOX + hi(lp).min(6);
            data.push(FIX_NONE);
            (WM_CTLCOLORMSGBOX + hi(lp).min(6), wp, lo(lp))
        }
        WM_PARENTNOTIFY => {
            data.push(FIX_NONE);
            if wp == WM_CREATE || wp == WM_DESTROY {
                (msg, make_long(wp, hi(lp)), lo(lp))
            } else {
                (msg, wp, lp)
            }
        }
        WM_SETTEXT | WM_WININICHANGE | WM_DEVMODECHANGE | WM_GETTEXT | EM_REPLACESEL
        | LB_ADDSTRING | LB_INSERTSTRING | LB_FINDSTRING | LB_FINDSTRINGEXACT | LB_SELECTSTRING
        | LB_DIR | LB_ADDFILE | LB_GETTEXT | CB_ADDSTRING | CB_INSERTSTRING | CB_FINDSTRING
        | CB_FINDSTRINGEXACT | CB_SELECTSTRING | CB_DIR | CB_GETLBTEXT | EM_GETLINE => {
            data.push(FIX_NONE);
            // A list box without strings has item data, not pointers.
            let strings = !matches!(
                msg,
                LB_ADDSTRING
                    | LB_INSERTSTRING
                    | LB_FINDSTRING
                    | LB_FINDSTRINGEXACT
                    | LB_SELECTSTRING
                    | CB_ADDSTRING
                    | CB_INSERTSTRING
                    | CB_FINDSTRING
                    | CB_FINDSTRINGEXACT
                    | CB_SELECTSTRING
            ) || has_strings(cpu, hwnd, msg);
            (
                msg,
                sx_wparam(msg, wp),
                if strings { flat(cpu, lp) } else { lp },
            )
        }
        EM_GETRECT | LB_GETITEMRECT | CB_GETDROPPEDCONTROLRECT => {
            let r16 = flat(cpu, lp);
            let r = stack.alloc(16);
            data.extend([FIX_RECT, r, r16]);
            (msg, sx_wparam(msg, wp), r)
        }
        MCIWNDM_SETTIMERS if is_mciwnd(cpu, hwnd, target) => {
            // 16-bit MSVIDEO truncates lParam to 16 bits (fixtures/probe-mciwnd-create).
            data.push(FIX_NONE);
            (msg, lo(wp), lo(lp))
        }
        MCIWNDM_GET_SOURCE | MCIWNDM_GET_DEST if is_mciwnd(cpu, hwnd, target) => {
            let r16 = if lp == 0 { 0 } else { flat(cpu, lp) };
            if r16 == 0 {
                data.push(FIX_NONE);
                (msg, wp, 0)
            } else {
                let r = stack.alloc(16);
                copy_ints(cpu, r16, r, 4, true);
                data.extend([FIX_RECT, r, r16]);
                (msg, wp, r)
            }
        }
        MCIWNDM_PUT_SOURCE | MCIWNDM_PUT_DEST if is_mciwnd(cpu, hwnd, target) => {
            data.push(FIX_NONE);
            let r16 = if lp == 0 { 0 } else { flat(cpu, lp) };
            if r16 == 0 {
                (msg, wp, 0)
            } else {
                let r = stack.alloc(16);
                copy_ints(cpu, r16, r, 4, true);
                (msg, wp, r)
            }
        }
        EM_SETRECT | EM_SETRECTNP => {
            let r16 = flat(cpu, lp);
            let r = stack.alloc(16);
            copy_ints(cpu, r16, r, 4, true);
            data.push(FIX_NONE);
            (msg, wp, r)
        }
        EM_SETTABSTOPS | LB_SETTABSTOPS => {
            let a16 = flat(cpu, lp);
            let n = wp.min(64);
            let a = stack.alloc(4 * n.max(1));
            copy_ints(cpu, a16, a, n, true);
            data.push(FIX_NONE);
            (msg, wp, if a16 == 0 { 0 } else { a })
        }
        LB_GETSELITEMS => {
            let a16 = flat(cpu, lp);
            let n = wp.min(0x1000);
            let a = stack.alloc(4 * n.max(1));
            data.extend([FIX_INTS, a, a16]);
            (msg, wp, a)
        }
        WM_SETICON => {
            data.push(FIX_NONE);
            super::shapes::changed(cpu, lp as u16);
            (msg, wp, icon32(lp as u16))
        }
        SBM_SETRANGE if msg16 != msg => {
            let msg = if wp != 0 {
                SBM_SETRANGEREDRAW
            } else {
                SBM_SETRANGE
            };
            let last = data.len() - 1;
            data[last] = msg;
            data.push(FIX_NONE);
            (msg, sx(lo(lp)), sx(hi(lp)))
        }
        EM_SETSEL if msg16 != msg => {
            // The edit control scrolls the caret into view for a 16-bit
            // program whatever wParam is, so Windows 3.1's "don't scroll"
            // isn't kept.
            let pos = |v: u32| if v == 0xFFFF { u32::MAX } else { v };
            data.push(FIX_NONE);
            (msg, pos(lo(lp)), pos(hi(lp)))
        }
        SBM_GETRANGE if msg16 != msg => {
            let range = stack.alloc(8);
            data.extend([FIX_RANGE, range, range + 4]);
            (msg, range, range + 4)
        }
        STM_SETICON => {
            data.push(FIX_NONE);
            super::shapes::changed(cpu, wp as u16);
            (msg, icon32(wp as u16), lp)
        }
        MCI_OPEN if is_mciwnd(cpu, hwnd, target) => {
            // Win16 MSVIDEO opens via MCI_OPEN (0x0803), whereas Win32
            // MSVFW32 opens via MCIWNDM_OPENA (WM_USER + 153)
            // (fixtures/probe-win16-mciwnd). Per Microsoft Video for
            // Windows / Platform SDK (`vfw.h`, `MCIWndOpenDialog`),
            // lParam == -1 requests the open dialog.
            let last = data.len() - 1;
            data[last] = MCIWNDM_OPENA;
            data.push(FIX_NONE);
            let path = if lp == u32::MAX {
                u32::MAX
            } else {
                flat(cpu, lp)
            };
            (MCIWNDM_OPENA, wp, path)
        }
        MCIWNDM_OPENA if is_mciwnd(cpu, hwnd, target) => {
            // Win16 MSVIDEO ignores WM_USER + 153 (returns 0, opens
            // nothing; fixtures/probe-win16-mciwnd).
            let last = data.len() - 1;
            data[last] = MCIWNDM_IGNORED16;
            data.push(FIX_NONE);
            (MCIWNDM_IGNORED16, 0, 0)
        }
        MCIWNDM_GETPOSITIONA | MCIWNDM_GETMODEA if is_mciwnd(cpu, hwnd, target) => {
            data.push(FIX_NONE);
            (msg, wp, flat(cpu, lp))
        }
        LB_SETSEL => {
            data.push(FIX_NONE);
            (msg, wp & 0xFFFF, sx(lo(lp)))
        }
        _ => {
            data.push(FIX_NONE);
            (msg, sx_wparam(msg, wp), lp)
        }
    }
}

/// The 16-bit wParam widened: the controls' indexes are signed.
fn sx_wparam(msg: u32, wp: u32) -> u32 {
    match msg {
        LB_GETTEXT | LB_INSERTSTRING | LB_FINDSTRING | LB_FINDSTRINGEXACT | LB_SELECTSTRING
        | CB_GETLBTEXT | CB_INSERTSTRING | CB_FINDSTRING | CB_FINDSTRINGEXACT | CB_SELECTSTRING
        | LB_GETITEMRECT | SBM_SETPOS | LB_DELETESTRING | LB_SETCURSEL | LB_GETSEL
        | LB_GETTEXTLEN | LB_SETTOPINDEX | LB_GETITEMDATA | LB_SETITEMDATA | LB_SETCARETINDEX
        | CB_DELETESTRING | CB_GETLBTEXTLEN | CB_SETCURSEL | CB_GETITEMDATA | CB_SETITEMDATA
        | CB_SETITEMHEIGHT | CB_GETITEMHEIGHT => sx(wp),
        _ => wp & 0xFFFF,
    }
}

/// Whether the list box or combo box `hwnd`, which gets the message
/// `msg`, keeps strings. A CB_ message says it is a combo box, whose
/// CBS_HASSTRINGS is another bit than LBS_HASSTRINGS, whatever its class
/// is called: a superclass's (Delphi's TComboBox) is too.
fn has_strings(cpu: &Cpu, hwnd: u32, msg: u32) -> bool {
    let style = cpu.bus.win32.user.window(hwnd).map_or(0, |w| w.style);
    let (owner_draw, strings) = if (CB_GETEDITSEL..LB_ADDSTRING).contains(&msg) {
        (0x0030, 0x0200)
    } else {
        (0x0030, 0x0040)
    };
    style & owner_draw == 0 || style & strings != 0
}

/// The length of the text of the item `index` that USER32's list box
/// `hwnd` keeps, or the one of the combo box `hwnd` for CB_GETLBTEXT:
/// none for a window that is neither or an index it doesn't have.
fn item_text_len(cpu: &Cpu, hwnd: u32, msg: u32, index: u32) -> Option<u32> {
    let user = &cpu.bus.win32.user;
    let list = if msg == CB_GETLBTEXT {
        user.window(hwnd)?.control.combo.list
    } else {
        hwnd
    };
    let item = user.window(list)?.control.list.items.get(index as usize)?;
    Some(item.text.len() as u32)
}

/// A WINDOWPOS16 at `p16` as a WINDOWPOS at `p`.
fn windowpos32(cpu: &mut Cpu, p16: u32, p: u32) {
    let fields = [
        r16(cpu, p16),
        r16(cpu, p16 + 2),
        sx(r16(cpu, p16 + 4)),
        sx(r16(cpu, p16 + 6)),
        sx(r16(cpu, p16 + 8)),
        sx(r16(cpu, p16 + 10)),
        r16(cpu, p16 + 12),
    ];
    for (i, f) in fields.into_iter().enumerate() {
        w32(cpu, p + 4 * i as u32, f);
    }
}

/// A WINDOWPOS at `p` as a WINDOWPOS16 at `p16`.
fn windowpos16(cpu: &mut Cpu, p: u32, p16: u32) {
    for i in 0..7 {
        let v = r32(cpu, p + 4 * i);
        w16(cpu, p16 + 2 * i, v);
    }
}

/// What 32-bit code returned for a message 16-bit code sent (`data`,
/// from `to32`): the structures written back to the 16-bit side, the
/// value as 16-bit code gets it.
fn returned16(cpu: &mut Cpu, value: u32, data: &[u32]) -> u32 {
    let msg = data.first().copied().unwrap_or(0);
    let fix = &data[1.min(data.len())..];
    if let [kind, p, p16, ..] = *fix {
        match kind {
            FIX_MINMAX => copy_ints(cpu, p, p16, 10, false),
            FIX_WINDOWPOS => windowpos16(cpu, p, p16),
            FIX_RECT => copy_ints(cpu, p, p16, 4, false),
            FIX_NCCALC => copy_ints(cpu, p, p16, 12, false),
            FIX_MEASURE => {
                for i in 3..5 {
                    let v = r32(cpu, p + 4 * i);
                    w16(cpu, p16 + 2 * i, v);
                }
            }
            FIX_INTS => {
                let n = (value as i32).max(0) as u32;
                copy_ints(cpu, p, p16, n.min(0x1000), false);
            }
            FIX_RANGE => return make_long(r32(cpu, p), r32(cpu, p16)),
            FIX_MDIGETACTIVE => {
                let zoomed = (r32(cpu, p) != 0) as u32;
                return make_long(value, zoomed);
            }
            FIX_MDISETMENU => {
                let hi_menu = if p != 0 { menu16(p) as u32 } else { 0 };
                return make_long(menu16(value) as u32, hi_menu);
            }
            _ => {}
        }
    }
    match msg {
        WM_GETICON | WM_QUERYDRAGICON | STM_SETICON | STM_GETICON => icon16(value) as u32,
        _ => value,
    }
}

/// The 16-bit form of the word `i` of a DRAWITEMSTRUCT or a
/// MEASUREITEMSTRUCT. A menu's handle is one there too: hwndItem has the
/// menu's (5), and itemID a popup's (2), as on Windows 98 SE
/// (fixtures/probe-menu-template-data). Chessmaster 4000 Turbo asks for the
/// item's state with them.
fn item_word16(i: u32, v: u32) -> u32 {
    if i == 2 || i == 5 { super::handles::menu16(v) as u32 } else { v }
}

/// A message 32-bit code sends a 16-bit window procedure, as that gets
/// it: (msg, wParam, lParam), the structures copied to `stack`, what to
/// write back after (`data` grows).
pub(super) fn to16(
    cpu: &mut Cpu,
    hwnd: u32,
    msg: u32,
    wp: u32,
    lp: u32,
    stack: &mut Stack16,
    data: &mut Vec<u32>,
) -> (u32, u32, u32) {
    data.push(msg);
    match msg {
        WM_CREATE | WM_NCCREATE => {
            data.push(FIX_NONE);
            (msg, wp, create_struct16(cpu, lp, stack))
        }
        WM_GETMINMAXINFO => {
            let (seg, p16) = stack.alloc(20);
            copy_ints(cpu, lp, p16, 10, false);
            data.extend([FIX_MINMAX, lp, p16]);
            (msg, wp, seg)
        }
        WM_GETDLGCODE => {
            let seg = if lp == 0 {
                0
            } else {
                let (seg, m16) = stack.alloc(18);
                msg16(cpu, lp, m16);
                seg
            };
            data.push(FIX_NONE);
            (msg, lo(wp), seg)
        }
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => {
            let (seg, p16) = stack.alloc(14);
            windowpos16(cpu, lp, p16);
            data.extend([FIX_WINDOWPOS, lp, p16]);
            (msg, wp, seg)
        }
        WM_NCCALCSIZE => {
            if wp != 0 {
                let (seg, p16) = stack.alloc(28);
                copy_ints(cpu, lp, p16, 12, false);
                let pos = r32(cpu, lp + 48);
                let (pos_seg, pos16) = stack.alloc(14);
                if pos != 0 {
                    windowpos16(cpu, pos, pos16);
                }
                w32(cpu, p16 + 24, if pos == 0 { 0 } else { pos_seg });
                data.extend([FIX_NCCALC, lp, p16]);
                (msg, wp, seg)
            } else {
                let (seg, p16) = stack.alloc(8);
                copy_ints(cpu, lp, p16, 4, false);
                data.extend([FIX_RECT, lp, p16]);
                (msg, wp, seg)
            }
        }
        WM_DRAWITEM => {
            let (seg, d16) = stack.alloc(26);
            for i in 0..7 {
                let v = r32(cpu, lp + 4 * i);
                w16(cpu, d16 + 2 * i, item_word16(i, v));
            }
            copy_ints(cpu, lp + 28, d16 + 14, 4, false);
            let v = r32(cpu, lp + 44);
            w32(cpu, d16 + 22, v);
            data.push(FIX_NONE);
            (msg, wp, seg)
        }
        WM_MEASUREITEM => {
            let (seg, m16) = stack.alloc(14);
            for i in 0..5 {
                let v = r32(cpu, lp + 4 * i);
                w16(cpu, m16 + 2 * i, item_word16(i, v));
            }
            let v = r32(cpu, lp + 20);
            w32(cpu, m16 + 10, v);
            data.extend([FIX_MEASURE, lp, m16]);
            (msg, wp, seg)
        }
        WM_DELETEITEM => {
            let (seg, d16) = stack.alloc(12);
            for i in 0..4 {
                let v = r32(cpu, lp + 4 * i);
                w16(cpu, d16 + 2 * i, v);
            }
            let v = r32(cpu, lp + 16);
            w32(cpu, d16 + 8, v);
            data.push(FIX_NONE);
            (msg, wp, seg)
        }
        WM_COMPAREITEM => {
            let (seg, c16) = stack.alloc(18);
            for (i, at) in [0u32, 4, 8, 12].into_iter().enumerate() {
                let v = r32(cpu, lp + at);
                w16(cpu, c16 + 2 * i as u32, v);
            }
            let v = r32(cpu, lp + 16);
            w32(cpu, c16 + 8, v);
            let v = r32(cpu, lp + 20);
            w16(cpu, c16 + 12, v);
            let v = r32(cpu, lp + 24);
            w32(cpu, c16 + 14, v);
            data.push(FIX_NONE);
            (msg, wp, seg)
        }
        WM_GETTEXT => {
            let size = wp.min(0x800);
            let (seg, b16) = stack.alloc(size.max(1));
            data.extend([FIX_TEXT, lp, b16, size]);
            (msg, size, seg)
        }
        WM_SETTEXT | WM_WININICHANGE | WM_DEVMODECHANGE => {
            let seg = if lp == 0 { 0 } else { string16(cpu, stack, lp) };
            data.push(FIX_NONE);
            (msg, wp, seg)
        }
        // The list box, combo box and edit messages that carry a string
        // or a buffer for one. A 16-bit procedure that subclasses the
        // control (CTL3D, Borland's BWCC, Memphis Math's SDSC) gets a
        // 16:16 copy, as Windows 95's thunks give it; a list without
        // strings has item data in lParam, which goes as it is.
        LB_ADDSTRING | LB_INSERTSTRING | LB_FINDSTRING | LB_FINDSTRINGEXACT | LB_SELECTSTRING
        | LB_DIR | LB_ADDFILE | CB_ADDSTRING | CB_INSERTSTRING | CB_FINDSTRING
        | CB_FINDSTRINGEXACT | CB_SELECTSTRING | CB_DIR | EM_REPLACESEL => {
            let strings = !matches!(
                msg,
                LB_ADDSTRING
                    | LB_INSERTSTRING
                    | LB_FINDSTRING
                    | LB_FINDSTRINGEXACT
                    | LB_SELECTSTRING
                    | CB_ADDSTRING
                    | CB_INSERTSTRING
                    | CB_FINDSTRING
                    | CB_FINDSTRINGEXACT
                    | CB_SELECTSTRING
            ) || has_strings(cpu, hwnd, msg);
            let seg = if lp == 0 || !strings {
                lp
            } else {
                string16(cpu, stack, lp)
            };
            data.push(FIX_NONE);
            (control_msg16(cpu, hwnd, msg), lo(wp), seg)
        }
        // The text of an item, into the caller's buffer once the 16-bit
        // procedure returned its length; a list without strings copies
        // the item's data, a DWORD. The control the procedure passes the
        // message on to writes the whole text, so the buffer holds at
        // least that.
        LB_GETTEXT | CB_GETLBTEXT => {
            let msg16 = control_msg16(cpu, hwnd, msg);
            if lp == 0 {
                data.push(FIX_NONE);
                return (msg16, lo(wp), 0);
            }
            if has_strings(cpu, hwnd, msg) {
                let size = item_text_len(cpu, hwnd, msg, wp)
                    .map_or(0, |len| len + 1)
                    .clamp(0x800, 0x8000);
                let (seg, b16) = stack.alloc(size);
                data.extend([FIX_TEXT, lp, b16, size]);
                (msg16, lo(wp), seg)
            } else {
                let (seg, b16) = stack.alloc(4);
                data.extend([FIX_BYTES, lp, b16, 4]);
                (msg16, lo(wp), seg)
            }
        }
        // The line's buffer starts with its size in a word, which the
        // procedure gets as the caller set it. The copy has the caller's
        // bytes, so that the ones the procedure doesn't write go back as
        // they were, as through a mapped pointer.
        EM_GETLINE => {
            let msg16 = control_msg16(cpu, hwnd, msg);
            if lp == 0 {
                data.push(FIX_NONE);
                return (msg16, lo(wp), 0);
            }
            let size = r16(cpu, lp).min(0x800);
            let len = size.max(2);
            let (seg, b16) = stack.alloc(len);
            let bytes = super::peek(cpu, lp, len as usize).unwrap_or_default();
            super::poke(cpu, b16, &bytes);
            w16(cpu, b16, size);
            data.extend([FIX_LINE, lp, b16, len]);
            (msg16, lo(wp), seg)
        }
        WM_COMMAND => {
            data.push(FIX_NONE);
            (msg, lo(wp), make_long(lp, hi(wp)))
        }
        WM_ACTIVATE | WM_CHARTOITEM | WM_VKEYTOITEM => {
            data.push(FIX_NONE);
            (msg, lo(wp), make_long(lp, hi(wp)))
        }
        WM_HSCROLL | WM_VSCROLL => {
            data.push(FIX_NONE);
            (msg, lo(wp), make_long(hi(wp), lp))
        }
        WM_MENUSELECT => {
            data.push(FIX_NONE);
            if hi(wp) == 0xFFFF && lp == 0 {
                (msg, 0, make_long(0xFFFF, 0))
            } else {
                (msg, lo(wp), make_long(hi(wp), menu16(lp) as u32))
            }
        }
        WM_MENUCHAR => {
            data.push(FIX_NONE);
            (msg, lo(wp), make_long(hi(wp), menu16(lp) as u32))
        }
        WM_INITMENU | WM_INITMENUPOPUP => {
            data.push(FIX_NONE);
            (msg, menu16(wp) as u32, lp)
        }
        WM_CTLCOLORMSGBOX..=WM_CTLCOLORSTATIC => {
            data.push(FIX_NONE);
            (
                WM_CTLCOLOR16,
                lo(wp),
                make_long(lp, msg - WM_CTLCOLORMSGBOX),
            )
        }
        WM_PARENTNOTIFY => {
            data.push(FIX_NONE);
            if lo(wp) == WM_CREATE || lo(wp) == WM_DESTROY {
                (msg, lo(wp), make_long(lp, hi(wp)))
            } else {
                (msg, lo(wp), lp)
            }
        }
        WM_ACTIVATEAPP => {
            data.push(FIX_NONE);
            let task = cpu
                .bus
                .win32
                .win16
                .tasks
                .iter()
                .find(|t| t.tid == lp)
                .map_or(0, |t| t.handle);
            (msg, lo(wp), task as u32)
        }
        WM_SETICON => {
            data.push(FIX_NONE);
            (msg, lo(wp), icon16(lp) as u32)
        }
        STM_SETICON => {
            data.push(FIX_NONE);
            (control_msg16(cpu, hwnd, msg), icon16(wp) as u32, lp)
        }
        SBM_SETRANGE | SBM_SETRANGEREDRAW if class_name(cpu, hwnd) == "scrollbar" => {
            data.push(FIX_NONE);
            let redraw = (msg == SBM_SETRANGEREDRAW) as u32;
            (control_msg16(cpu, hwnd, msg), redraw, make_long(wp, lp))
        }
        EM_SETSEL if class_name(cpu, hwnd) == "edit" => {
            data.push(FIX_NONE);
            (control_msg16(cpu, hwnd, msg), 0, make_long(lo(wp), lo(lp)))
        }
        SBM_GETRANGE if class_name(cpu, hwnd) == "scrollbar" => {
            data.extend([FIX_RANGE, wp, lp]);
            (control_msg16(cpu, hwnd, msg), 0, 0)
        }
        WM_MDIACTIVATE if is_mdiclient(cpu, hwnd) => {
            data.push(FIX_NONE);
            (msg, lo(wp), lp)
        }
        WM_MDIACTIVATE if is_mdichild(cpu, hwnd) => {
            data.push(FIX_NONE);
            // Win32 delivers wParam = hwndDeactivate, lParam = hwndActivate;
            // Win16 expects wParam = (hwnd == hwndActivate),
            // lParam = MAKELONG(hwndActivate, hwndDeactivate)
            // (fixtures/probe-win16-mdi).
            (msg, (hwnd != 0 && hwnd == lp) as u32, make_long(lp, wp))
        }
        WM_MDIGETACTIVE if is_mdiclient(cpu, hwnd) => {
            data.extend([FIX_MDIGETACTIVE, lp, 0]);
            (msg, 0, 0)
        }
        WM_MDISETMENU if is_mdiclient(cpu, hwnd) => {
            data.extend([FIX_MDISETMENU, 0, 0]);
            if wp != 0 && hi(wp) == 0 {
                // Win16 PostMessage / DispatchMessage with fRefresh != 0: keep
                // Win16 wParam and lParam intact (32-bit HMENUs have MENU_BASE
                // in hi(wp); fixtures/probe-win16-mdi: peek_setmenu_w1 and
                // client_sub both see msg=0x0230, wp=1, lo=hAlt, hi=hAltWin).
                (msg, lo(wp), lp)
            } else {
                (msg, 0, make_long(menu16(wp) as u32, menu16(lp) as u32))
            }
        }
        WM_MDIREFRESHMENU if is_mdiclient(cpu, hwnd) => {
            data.extend([FIX_MDISETMENU, 0, 0]);
            (msg, 0, 0)
        }
        _ => {
            data.push(FIX_NONE);
            let msg16 = control_msg16(cpu, hwnd, msg);
            (msg16, lo(wp), lp)
        }
    }
}

/// A copy of the string at the linear `at` on the 16-bit stack: its
/// 16:16 address.
fn string16(cpu: &mut Cpu, stack: &mut Stack16, at: u32) -> u32 {
    let mut s = super::string_bytes(cpu, at, 0x800);
    s.push(0);
    let (seg, lin) = stack.alloc(s.len() as u32);
    super::poke(cpu, lin, &s);
    seg
}

/// The MDICREATESTRUCT at `mc`, which an MDI child's CREATESTRUCT
/// points at, as a 16-bit one on `stack`: its 16:16 address. The names
/// are copies, the owner a 16-bit instance, the position and size
/// words (Win32's CW_USEDEFAULT the 16-bit one).
fn mdi_create16(cpu: &mut Cpu, stack: &mut Stack16, mc: u32) -> u32 {
    let class = r32(cpu, mc);
    let title = r32(cpu, mc + 4);
    let class16 = if class < 0x1_0000 {
        class
    } else {
        string16(cpu, stack, class)
    };
    let title16 = if title == 0 {
        0
    } else {
        string16(cpu, stack, title)
    };
    let owner = super::handles::instance16(cpu, r32(cpu, mc + 8));
    let (seg, mc16) = stack.alloc(26);
    w32(cpu, mc16, class16);
    w32(cpu, mc16 + 4, title16);
    w16(cpu, mc16 + 8, owner as u32);
    for i in 0..4 {
        let v = r32(cpu, mc + 12 + 4 * i);
        let v = if v == 0x8000_0000 { 0x8000 } else { v };
        w16(cpu, mc16 + 10 + 2 * i, v);
    }
    w32(cpu, mc16 + 18, r32(cpu, mc + 28));
    w32(cpu, mc16 + 22, r32(cpu, mc + 32));
    seg
}

/// What a 16-bit window procedure returned in DX:AX for a message 32-bit
/// code sent (`data`, from `to16`): the structures written back, the
/// value as 32-bit code gets it.
fn returned32(cpu: &mut Cpu, value: u32, data: &[u32], dialog: bool) -> u32 {
    let msg = data.first().copied().unwrap_or(0);
    let fix = &data[1.min(data.len())..];
    if let [kind, p, p16, ..] = *fix {
        match kind {
            FIX_MINMAX => copy_ints_back(cpu, p16, p, 10),
            FIX_WINDOWPOS => windowpos32(cpu, p16, p),
            FIX_RECT => copy_ints_back(cpu, p16, p, 4),
            FIX_NCCALC => copy_ints_back(cpu, p16, p, 12),
            FIX_MEASURE => {
                for i in 3..5 {
                    let v = r16(cpu, p16 + 2 * i);
                    w32(cpu, p + 4 * i, v);
                }
            }
            FIX_TEXT => {
                let size = fix.get(3).copied().unwrap_or(0);
                // LB_ERR and CB_ERR (-1) leave the caller's buffer as it
                // was.
                if size > 0 && (value as u16 as i16) >= 0 {
                    let len = (value & 0xFFFF).min(size - 1);
                    let mut text = super::peek(cpu, p16, len as usize).unwrap_or_default();
                    text.push(0);
                    super::poke(cpu, p, &text);
                }
            }
            FIX_STRING => copy_string(cpu, p16, p),
            FIX_BYTES if (value as u16 as i16) >= 0 => {
                let len = fix.get(3).copied().unwrap_or(0);
                let bytes = super::peek(cpu, p16, len as usize).unwrap_or_default();
                super::poke(cpu, p, &bytes);
            }
            FIX_LINE => {
                let size = fix.get(3).copied().unwrap_or(0);
                let len = ((value & 0xFFFF) + 1).min(size);
                let bytes = super::peek(cpu, p16, len as usize).unwrap_or_default();
                super::poke(cpu, p, &bytes);
            }
            FIX_RANGE => {
                // Into the integers Win32's caller gave (p, then p16).
                for (at, v) in [(p, lo(value)), (p16, hi(value))] {
                    if at != 0 {
                        w32(cpu, at, sx(v));
                    }
                }
            }
            FIX_MDIGETACTIVE => {
                if p != 0 {
                    w32(cpu, p, (hi(value) != 0) as u32);
                }
                return lo(value);
            }
            FIX_MDISETMENU => return menu32(value as u16),
            _ => {}
        }
    }
    if dialog {
        return value & 0xFFFF;
    }
    match msg {
        WM_NCHITTEST => sx(value),
        WM_CTLCOLORMSGBOX..=WM_CTLCOLORSTATIC | WM_GETFONT => value & 0xFFFF,
        WM_QUERYDRAGICON | WM_GETICON | STM_SETICON | STM_GETICON => icon32(value as u16),
        WM_GETTEXT => value & 0xFFFF,
        _ => value,
    }
}

/// USER32 (or other 32-bit code) called the 32-bit slot of a 16-bit
/// window or dialog procedure: (hwnd, msg, wParam, lParam), stdcall.
pub fn call_wndproc16(cpu: &mut Cpu, thunk: &Thunk) {
    let esp = cpu.esp();
    let ret = cpu.bus.guest_read_32(esp);
    let args: Vec<u32> = (0..4)
        .map(|i| cpu.bus.guest_read_32(esp + 4 + 4 * i))
        .collect();
    let (hwnd, msg, wp, lp) = (args[0], args[1], args[2], args[3]);
    let mut resume = Context::of(cpu);
    resume.eip = ret;
    resume.gpr[ESP] = esp + 20;
    let at = thunk::stack16_for(cpu, &resume);
    let mut stack = Stack16::new(cpu, at);
    let mut data = vec![thunk.kind as u32];
    let (msg16, wp16, lp16) = to16(cpu, hwnd, msg, wp, lp, &mut stack, &mut data);
    // As Windows' USER calls a window procedure: DS and ES the task's
    // stack, which lasts as long as the task, and AX the instance's data
    // segment for the prologue to load. DS can't be the instance's own:
    // a procedure may free its window's instance block while it runs
    // (Delphi's TMemo frees its edit control's in WM_NCDESTROY) and then
    // restore a DS that is gone. After SwitchStackTo, DS and ES are the
    // segment it switched to, which may not last as long as the task.
    // Whether Windows gives them that segment isn't known.
    let mut regs = Context::default();
    regs.gpr[EAX] = window_ds(cpu, hwnd, thunk) as u32;
    thunk::call16_regs(
        cpu,
        thunk.target,
        &[
            hwnd as u16,
            msg16 as u16,
            wp16 as u16,
            (lp16 >> 16) as u16,
            lp16 as u16,
        ],
        regs,
        resume,
        thunk::THEN_MESSAGE,
        data,
        (stack.ss, stack.sp),
    );
}

/// The data segment a 16-bit window procedure of `hwnd` gets in AX:
/// its window's instance's, else its thunk's.
fn window_ds(cpu: &Cpu, hwnd: u32, thunk: &Thunk) -> u16 {
    let instance = cpu
        .bus
        .win32
        .user
        .window(hwnd)
        .map_or(0, |w| super::handles::instance16(cpu, w.instance));
    let instance = if instance != 0 {
        instance
    } else {
        thunk.extra as u16
    };
    instance_ds(cpu, instance)
}

/// The automatic data segment of the instance `instance`: its selector,
/// or 0 for none or one that is gone.
pub(super) fn instance_ds(cpu: &Cpu, instance: u16) -> u16 {
    if instance == 0 {
        return 0;
    }
    let sel = super::global::handle_to_sel(instance);
    if super::selector_base(cpu, sel).is_some() {
        sel
    } else {
        0
    }
}

/// A 16-bit window procedure returned (`call_wndproc16`): DX:AX
/// converted, the structures written back.
pub fn then(cpu: &mut Cpu, value: u32, data: &[u32], _: &mut Context) -> Option<u32> {
    let dialog = data.first() == Some(&(KIND_DLGPROC as u32));
    Some(returned32(cpu, value, &data[1..], dialog))
}

/// 16-bit code called the 16-bit slot of a 32-bit window procedure, as
/// CallWindowProc does with one: (hwnd, msg, wParam, lParam), Pascal's.
pub fn call_wndproc32(cpu: &mut Cpu, thunk: &Thunk) {
    let base = cpu.seg_cache(Seg::SS).base;
    let sp = cpu.sp() as u32;
    let at = |i: u32| base.wrapping_add((sp + i) & 0xFFFF);
    let lp = cpu.bus.guest_read_32(at(4));
    let wp = cpu.bus.guest_read_16(at(8)) as u32;
    let msg = cpu.bus.guest_read_16(at(10)) as u32;
    let hwnd = cpu.bus.guest_read_16(at(12)) as u32;
    send32(cpu, thunk.target, hwnd, msg, wp, lp);
}

/// Call the 32-bit procedure `target` with the message 16-bit code
/// passes (`msg`, its wParam and lParam), translated; DX:AX what it
/// returns, translated back.
pub fn send32(cpu: &mut Cpu, target: u32, hwnd: u32, msg: u32, wp: u32, lp: u32) {
    send32_with(cpu, target, hwnd, &[], msg, wp, lp);
}

/// `send32` for a procedure that takes `extra` after the window (as
/// DefFrameProc takes the MDI client).
pub fn send32_with(
    cpu: &mut Cpu,
    target: u32,
    hwnd: u32,
    extra: &[u32],
    msg: u32,
    wp: u32,
    lp: u32,
) {
    let ctx = Context::of(cpu);
    send32_from(cpu, ctx, target, hwnd, extra, msg, wp, lp);
}

/// `send32_with` with the 16-bit context `ctx` that goes on afterwards.
#[allow(clippy::too_many_arguments)]
fn send32_from(
    cpu: &mut Cpu,
    ctx: Context,
    target: u32,
    hwnd: u32,
    extra: &[u32],
    msg: u32,
    wp: u32,
    lp: u32,
) {
    let mut stack = Stack32 {
        top: thunk::scratch32(cpu, 0x400),
    };
    let mut data = Vec::new();
    let (msg32, wp32, lp32) = to32(cpu, hwnd, msg, wp, lp, target, &mut stack, &mut data);
    let top = stack.top;
    let mut args = vec![hwnd];
    args.extend_from_slice(extra);
    args.extend([msg32, wp32, lp32]);
    thunk::enter32_at(cpu, ctx, top, target, &args, thunk::POST_MESSAGE, data);
}

/// A 32-bit function 16-bit code sent a message through returned: the
/// structures written back, the value as 16-bit code gets it.
pub fn post(cpu: &mut Cpu, value: u32, data: &[u32], _: &mut Context) -> Option<u32> {
    Some(returned16(cpu, value, data))
}

/// The address of USER32's function `name`.
pub(super) fn user32(cpu: &Cpu, name: &str) -> u32 {
    crate::win32::user32::address_of(cpu, name)
}

/// SendMessage(hwnd, msg, wParam, lParam) of 16-bit code (`send16`).
pub fn send_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    send16(cpu, args[0], args[1], args[2], args[3]);
    None
}

/// The 16-bit window procedure of `hwnd` that a message 16-bit code
/// sends goes to as it is: the window's procedure when that is 16-bit
/// code (USER32 keeps the 32-bit slot standing for it) and the window
/// is the running thread's. None for a window whose procedure is 32-bit
/// code (USER32's controls, DefDlgProc for a dialog), and for another
/// task's window (`other_task`).
pub(super) fn window_proc16(cpu: &Cpu, hwnd: u32) -> Option<Thunk> {
    let w = cpu.bus.win32.user.window(hwnd)?;
    let me = crate::win32::user32::current_tid(cpu);
    if hwnd == crate::win32::user32::DESKTOP || w.tid != me {
        return None;
    }
    thunk::thunk32_of(cpu, w.proc).filter(|t| t.kind == thunk::KIND_WNDPROC)
}

/// Whether `hwnd` is a window of another Win16 task than the running
/// one, which a message 16-bit code sends goes to as it is (`send16`).
pub(super) fn other_task(cpu: &Cpu, hwnd: u32) -> bool {
    let Some(w) = cpu.bus.win32.user.window(hwnd) else {
        return false;
    };
    let me = crate::win32::user32::current_tid(cpu);
    hwnd != crate::win32::user32::DESKTOP && w.tid != me && super::is_task(&cpu.bus.win32, w.tid)
}

/// USER's ordinal of SendMessage.
const SEND_MESSAGE: u16 = 111;

/// The 16:16 address of USER's SendMessage, 0 without USER.
pub(super) fn send_message_entry(cpu: &Cpu) -> u32 {
    let win16 = &cpu.bus.win32.win16;
    let Some(user) = win16.modules.iter().find(|m| m.name == "USER") else {
        return 0;
    };
    super::module::entry_point(cpu, user.handle, SEND_MESSAGE)
}

/// The 32-bit slot of USER's SendMessage (`thunk::proc32`), through
/// which a task's thread sends a message another task sent it in
/// Win16's form (USER32's `handle_sent`): (hwnd, msg, wParam, lParam),
/// stdcall, EAX the window procedure's DX:AX. 0 when there is no room
/// for the slot.
pub fn send_message_slot(cpu: &mut Cpu) -> u32 {
    let target = send_message_entry(cpu);
    // Four arguments, the fourth (lParam) a long.
    thunk::proc32(cpu, target, thunk::KIND_PLAIN, 4 | 1 << 3 << 8)
}

/// Send a message of 16-bit code: SendMessage, SendDlgItemMessage, and
/// the functions Windows 3.1 makes of a message (GetWindowText and
/// SetWindowText, GetDlgItemText and SetDlgItemText). DX:AX what the
/// window procedure returns.
///
/// Windows 3.1's USER calls a 16-bit window procedure with the caller's
/// own message: the same wParam and lParam, so a procedure that writes
/// into lParam's buffer writes into the caller's, whatever it returns.
/// Windows 95 does the same when 16-bit code sends to a 16-bit
/// procedure, and Wine's SendMessage16 too. So a window of the running
/// thread whose procedure is 16-bit (`window_proc16`) has it called
/// here, directly, with the message untranslated. Going through
/// SendMessageA would translate the message twice, to Win32's and back
/// (`to32`, then `to16` in the procedure's slot), and the round trip
/// isn't the identity: a buffer becomes a copy on the 16-bit stack, of
/// which WM_GETTEXT gives back as many bytes as the procedure says it
/// wrote (Memphis Math's answer field writes the text and returns 0), a
/// string is cut at the copy's size, and the procedure sees another
/// pointer than the one the caller passed.
///
/// To a window of another Win16 task (`other_task`), Windows 3.1
/// switches to that task and calls the procedure there, with the same
/// wParam and lParam: every task has the one address space. Windows
/// 98's 16-bit USER queues the message for the other task as it is too,
/// and translates it only for a 32-bit thread. So USER32's
/// `send_message16` queues it for the task's thread untranslated, and
/// that thread sends it with this function, as a message of its own
/// (`send_message_slot`), while this one waits for the reply.
///
/// A window whose procedure is 32-bit code gets the message through
/// SendMessageA, translated. A WH_CALLWNDPROC hook runs before the
/// procedure and a WH_CALLWNDPROCRET hook after it, as SendMessageA runs
/// them, with the message translated for them; the procedure gets the
/// caller's message (`post_send16_hooks`, `then_send16`).
pub fn send16(cpu: &mut Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32) {
    let ctx = Context::of(cpu);
    if other_task(cpu, hwnd) && send_message_slot(cpu) != 0 {
        let target = user32(cpu, "SendMessage16");
        thunk::enter32(
            cpu,
            ctx,
            target,
            &[hwnd, msg, wp, lp],
            thunk::POST_MESSAGE,
            Vec::new(),
        );
        return;
    }
    let Some(proc) = window_proc16(cpu, hwnd) else {
        let target = user32(cpu, "SendMessageA");
        send32_from(cpu, ctx, target, hwnd, &[], msg, wp, lp);
        return;
    };
    let hook = crate::win32::user32::hook::WH_CALLWNDPROC as u32;
    if !crate::win32::user32::hook::has(cpu, hook) {
        call_proc16(cpu, ctx, &proc, hwnd, msg, wp, lp);
        return;
    }
    // CallHooks(WH_CALLWNDPROC, 0, sent by this thread, the CWPSTRUCT),
    // the message in it as 32-bit code gets it. The hook only sees the
    // message: what it would change in a structure's copy is dropped.
    let mut stack = Stack32 {
        top: thunk::scratch32(cpu, 0x400),
    };
    let mut fixes = Vec::new();
    let (msg32, wp32, lp32) = to32(cpu, hwnd, msg, wp, lp, 0, &mut stack, &mut fixes);
    let cwp = stack.alloc(16);
    for (i, v) in [lp32, wp32, msg32, hwnd].into_iter().enumerate() {
        w32(cpu, cwp + 4 * i as u32, v);
    }
    let target = user32(cpu, "CallHooks");
    thunk::enter32_at(
        cpu,
        ctx,
        stack.top,
        target,
        &[hook, 0, 1, cwp],
        thunk::POST_SEND16_HOOKS,
        vec![hwnd, msg, wp, lp],
    );
}

/// The WH_CALLWNDPROC hooks of a message 16-bit code sent (`send16`)
/// returned: the window procedure gets the message. The hooks may have
/// given the window another procedure, or destroyed it.
pub fn post_send16_hooks(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let [hwnd, msg, wp, lp] = *data else {
        return Some(0);
    };
    if let Some(proc) = window_proc16(cpu, hwnd) {
        call_proc16(cpu, *ctx, &proc, hwnd, msg, wp, lp);
        return None;
    }
    let target = cpu.bus.win32.user.window(hwnd).map_or(0, |w| w.proc);
    if target < 0x1_0000 {
        return Some(0);
    }
    send32_from(cpu, *ctx, target, hwnd, &[], msg, wp, lp);
    None
}

/// Call the 16-bit window procedure `proc` of `hwnd` with a message
/// 16-bit code sent, as it is, and go on with `ctx`, DX:AX what the
/// procedure returned (`then_send16`). The registers as
/// `call_wndproc16` gives them: DS and ES the stack, AX the window's
/// instance's data segment.
fn call_proc16(cpu: &mut Cpu, ctx: Context, proc: &Thunk, hwnd: u32, msg: u32, wp: u32, lp: u32) {
    let at = thunk::stack16_for(cpu, &ctx);
    let mut regs = Context::default();
    regs.gpr[EAX] = window_ds(cpu, hwnd, proc) as u32;
    thunk::call16_regs(
        cpu,
        proc.target,
        &[
            hwnd as u16,
            msg as u16,
            wp as u16,
            (lp >> 16) as u16,
            lp as u16,
        ],
        regs,
        ctx,
        thunk::THEN_SEND16,
        vec![hwnd, msg, wp, lp],
        at,
    );
}

/// A 16-bit window procedure `call_proc16` called returned: DX:AX as it
/// gave them to the 16-bit code that sent the message. A WH_CALLWNDPROCRET
/// hook runs first, as SendMessageA runs it after the procedure, with
/// the message translated for it (`post_send16_ret`).
pub fn then_send16(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let hook = crate::win32::user32::hook::WH_CALLWNDPROCRET as u32;
    if let [hwnd, msg, wp, lp] = *data
        && crate::win32::user32::hook::has(cpu, hook)
    {
        // CallHooks(WH_CALLWNDPROCRET, 0, sent by this thread, the
        // CWPRETSTRUCT: lResult, lParam, wParam, message, hwnd). The
        // 16-bit context goes on, so the 32-bit stack's top is the one
        // its calls use.
        let mut stack = Stack32 {
            top: thunk::scratch32(cpu, 0x400),
        };
        let mut fixes = Vec::new();
        let (msg32, wp32, lp32) = to32(cpu, hwnd, msg, wp, lp, 0, &mut stack, &mut fixes);
        let cwp = stack.alloc(20);
        for (i, v) in [value, lp32, wp32, msg32, hwnd].into_iter().enumerate() {
            w32(cpu, cwp + 4 * i as u32, v);
        }
        let target = user32(cpu, "CallHooks");
        thunk::enter32_at(
            cpu,
            *ctx,
            stack.top,
            target,
            &[hook, 0, 1, cwp],
            thunk::POST_SEND16_RET,
            vec![value],
        );
        return None;
    }
    ctx.gpr[EDX] = ctx.gpr[EDX] & 0xFFFF_0000 | value >> 16;
    Some(ctx.gpr[EAX] & 0xFFFF_0000 | value & 0xFFFF)
}

/// The WH_CALLWNDPROCRET hooks of a message `then_send16` saw returned:
/// DX:AX what the window procedure returned.
pub fn post_send16_ret(_: &mut Cpu, _: u32, data: &[u32], _: &mut Context) -> Option<u32> {
    Some(data.first().copied().unwrap_or(0))
}

/// DefWindowProc, DefDlgProc and the others that take a message.
pub fn send32_fn(cpu: &mut Cpu, name: &str, args: &[u32]) {
    let target = user32(cpu, name);
    send32(cpu, target, args[0], args[1], args[2], args[3]);
}

/// PostMessage and PostAppMessage: USER32's with the message translated
/// (its structures can't be copied, as it returns at once).
pub fn post_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ((msg, wp, lp), top) = posted32(cpu, args);
    let target = user32(cpu, "PostMessageA");
    let ctx = Context::of(cpu);
    thunk::enter32_at(
        cpu,
        ctx,
        top,
        target,
        &[args[0], msg, wp, lp],
        thunk::POST_PLAIN,
        Vec::new(),
    );
    None
}

/// The message `args` (window, message, wParam, lParam) that 16-bit code
/// posts, as 32-bit code posts it, and the top of the 32-bit stack below
/// what it points to.
pub(super) fn posted32(cpu: &mut Cpu, args: &[u32]) -> ((u32, u32, u32), u32) {
    let mut data = Vec::new();
    let mut stack = Stack32 {
        top: thunk::scratch32(cpu, 0x400),
    };
    let message = if args[1] == WM_MDIGETACTIVE && is_mdiclient(cpu, args[0]) {
        // PostMessage returns immediately, so do not queue a temporary scratch
        // pointer for lpfMaximized (fixtures/probe-win16-mdi).
        (WM_MDIGETACTIVE, 0, 0)
    } else if args[1] == WM_MDISETMENU && is_mdiclient(cpu, args[0]) && lo(args[2]) != 0 {
        // Preserve Win16 fRefresh != 0 and lParam through PeekMessage
        // (fixtures/probe-win16-mdi: peek_setmenu_w1 reads msg=0x0230, wp=1,
        // lo=hAlt, hi=hAltWin); DispatchMessage's msg32/to32 converts it to
        // WM_MDIREFRESHMENU when dispatched.
        (WM_MDISETMENU, lo(args[2]), args[3])
    } else {
        to32(
            cpu, args[0], args[1], args[2], args[3], 0, &mut stack, &mut data,
        )
    };
    (message, stack.top)
}

/// The CREATESTRUCT at `lp` as a CREATESTRUCT16 on `stack`, with its
/// strings: its 16:16 address, or 0 for none.
pub(super) fn create_struct16(cpu: &mut Cpu, lp: u32, stack: &mut Stack16) -> u32 {
    if lp == 0 {
        return 0;
    }
    let (seg, cs16) = stack.alloc(34);
    let name = r32(cpu, lp + 36);
    let class = r32(cpu, lp + 40);
    let name16 = if name == 0 {
        0
    } else {
        string16(cpu, stack, name)
    };
    let class16 = if class < 0x1_0000 {
        class
    } else {
        string16(cpu, stack, class)
    };
    let instance = super::handles::instance16(cpu, r32(cpu, lp + 4));
    let mut params = r32(cpu, lp);
    if r32(cpu, lp + 44) & WS_EX_MDICHILD != 0 && params != 0 {
        params = mdi_create16(cpu, stack, params);
    }
    w32(cpu, cs16, params);
    w16(cpu, cs16 + 4, instance as u32);
    let menu = menu16(r32(cpu, lp + 8)) as u32;
    w16(cpu, cs16 + 6, menu);
    for (i, at) in [12u32, 16, 20, 24, 28].into_iter().enumerate() {
        let v = r32(cpu, lp + at);
        w16(cpu, cs16 + 8 + 2 * i as u32, v);
    }
    let style = r32(cpu, lp + 32);
    w32(cpu, cs16 + 18, style);
    w32(cpu, cs16 + 22, name16);
    w32(cpu, cs16 + 26, class16);
    let ex = r32(cpu, lp + 44) & !super::user::WS_EX_WINDOWEDGE;
    w32(cpu, cs16 + 30, ex);
    seg
}

/// A MSG16 at `m16` as a MSG at `m`, the message translated as one
/// posted. The structures a message takes go on the 32-bit stack below
/// `m`: the stack's top below them.
pub fn msg32(cpu: &mut Cpu, m16: u32, m: u32) -> u32 {
    let hwnd = r16(cpu, m16);
    let msg = r16(cpu, m16 + 2);
    let wp = r16(cpu, m16 + 4);
    let lp = r32(cpu, m16 + 6);
    let mut data = Vec::new();
    let mut stack = Stack32 { top: m };
    let (msg, wp, lp) = if msg == WM_MDISETMENU
        && is_mdiclient(cpu, hwnd)
        && wp != 0
        && window_proc16(cpu, hwnd).is_some()
    {
        // Keep Win16 fRefresh != 0 intact when dispatching to a 16-bit subclass
        // of MDIClient (fixtures/probe-win16-mdi: client_sub sees 0x0230 wp=1);
        // CallWindowProc to the 32-bit MDIClient proc translates it via to32.
        (WM_MDISETMENU, wp, lp)
    } else if msg == WM_GETDLGCODE {
        // Avoid unbounded recursion (to32 <-> msg32) if a synthetic MSG16
        // carries WM_GETDLGCODE pointing back to itself; WM_GETDLGCODE is
        // never a posted message and a raw 16:16 pointer is invalid in 32-bit.
        (msg, lo(wp), 0)
    } else {
        to32(cpu, hwnd, msg, wp, lp, 0, &mut stack, &mut data)
    };
    let time = super::task_time32(cpu, r32(cpu, m16 + 10));
    let x = sx(r16(cpu, m16 + 14));
    let y = sx(r16(cpu, m16 + 16));
    for (i, v) in [hwnd, msg, wp, lp, time, x, y].into_iter().enumerate() {
        w32(cpu, m + 4 * i as u32, v);
    }
    stack.top
}

/// A MSG at `m` as a MSG16 at `m16`.
pub fn msg16(cpu: &mut Cpu, m: u32, m16: u32) {
    let hwnd = r32(cpu, m);
    let msg = r32(cpu, m + 4);
    let wp = r32(cpu, m + 8);
    let lp = r32(cpu, m + 12);
    let (msg, wp, lp) = posted16(cpu, hwnd, msg, wp, lp);
    w16(cpu, m16, hwnd);
    w16(cpu, m16 + 2, msg);
    w16(cpu, m16 + 4, wp);
    w32(cpu, m16 + 6, lp);
    let time = super::task_time(cpu, r32(cpu, m + 16));
    w32(cpu, m16 + 10, time);
    let x = r32(cpu, m + 20);
    w16(cpu, m16 + 14, x);
    let y = r32(cpu, m + 24);
    w16(cpu, m16 + 16, y);
}

/// A posted message (no structures) as 16-bit code gets it.
pub(super) fn posted16(cpu: &mut Cpu, hwnd: u32, msg: u32, wp: u32, lp: u32) -> (u32, u32, u32) {
    match msg {
        WM_COMMAND | WM_ACTIVATE | WM_CHARTOITEM | WM_VKEYTOITEM | WM_HSCROLL | WM_VSCROLL
        | WM_MENUSELECT | WM_MENUCHAR | WM_INITMENU | WM_INITMENUPOPUP | WM_PARENTNOTIFY
        | WM_MDIACTIVATE | WM_MDISETMENU | WM_MDIREFRESHMENU | EM_SETSEL | SBM_SETRANGE
        | SBM_SETRANGEREDRAW => {
            let mut stack = Stack16 {
                ss: 0,
                base: 0,
                sp: 0,
            };
            let mut data = Vec::new();
            to16(cpu, hwnd, msg, wp, lp, &mut stack, &mut data)
        }
        _ => (control_msg16(cpu, hwnd, msg), lo(wp), lp),
    }
}
