//! The hot key control (msctls_hotkey32): a box that takes a key and
//! the modifiers held with it, shows them by name ("Ctrl + Shift + K",
//! "None" when empty), and gives them to the program as a word, the
//! key's virtual key code in its low byte and HOTKEYF_ flags in its
//! high byte.
//!
//! What it does follows Windows 98 SE's COMCTL32, as the probe in
//! `fixtures/probe-hotkey-control/` showed it, where that differs from
//! Wine's hotkey.c, whose structure this follows:
//!
//! - The modifiers come from the thread's key state (GetKeyState) when
//!   a key goes down, not from the modifier keys' own messages. Pressing
//!   Shift, Ctrl or Alt makes the hot key those modifiers with no key.
//!   A key going up changes nothing.
//! - Enter, Tab, Space, Delete, Esc and Backspace clear the hot key.
//! - A key whose message has the extended bit gets HOTKEYF_EXT.
//! - The parent gets WM_COMMAND with EN_CHANGE whenever a key changes
//!   the hot key, and not for HKM_SETHOTKEY, which keeps the word as
//!   given, rules or not.
//! - WM_CHAR and WM_SYSCHAR do nothing.
//! - A disabled control still takes the key messages it is sent; it
//!   draws in COLOR_GRAYTEXT on COLOR_BTNFACE.
//! - No WM_CTLCOLOR message goes to the parent.
//!
//! Ported from Wine's hotkey.c:
//!
//! Copyright 1998, 1999 Eric Kohl
//! Copyright 2002 Gyorgy 'Nog' Jeney
//! Copyright 2004 Robert Shearman
//!
//! This library is free software; you can redistribute it and/or modify
//! it under the terms of the GNU Lesser General Public License as
//! published by the Free Software Foundation; either version 2.1 of the
//! License, or (at your option) any later version.

use super::gfx::{self, COLOR_BTNFACE, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT};
use super::script::{Arg, Ctx, Op, Script};
use super::{DRAW, HOTKEY, invalidate, paint_script, state};
use crate::cpu::Cpu;
use crate::win32::gdi32;
use crate::win32::user32::message::{
    WM_CHAR, WM_COMMAND, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETFOCUS, WM_SETFONT,
    WM_SETTEXT, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use crate::win32::user32::window::{WS_DISABLED, WS_EX_CLIENTEDGE};
use crate::win32::user32::{self, defwnd, input};

const WM_PRINTCLIENT: u32 = 0x0318;

pub const HKM_SETHOTKEY: u32 = 0x0401;
pub const HKM_GETHOTKEY: u32 = 0x0402;
pub const HKM_SETRULES: u32 = 0x0403;

pub const HOTKEYF_SHIFT: u8 = 0x01;
pub const HOTKEYF_CONTROL: u8 = 0x02;
pub const HOTKEYF_ALT: u8 = 0x04;
pub const HOTKEYF_EXT: u8 = 0x08;

const EN_CHANGE: u32 = 0x0300;
const DLGC_WANTARROWS: u32 = 0x01;
const DLGC_WANTCHARS: u32 = 0x80;
const SYSTEM_FONT: u32 = 13;

const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;
const VK_DELETE: u32 = 0x2E;

/// What the control shows when it has no hot key: COMCTL32's string.
const NONE: &[u8] = b"None";
/// What goes between two names.
const PLUS: &[u8] = b" + ";

/// What a hot key control keeps.
#[derive(Clone, Debug, Default)]
pub struct Hotkey {
    /// The hot key: the virtual key in the low byte, HOTKEYF_ flags in
    /// the high byte; HKM_SETHOTKEY keeps any word.
    pub hot: u32,
    /// HKM_SETRULES: the HKCOMB_ combinations that aren't valid, and the
    /// HOTKEYF_ flags that replace them.
    pub invalid: u32,
    pub replace: u32,
    pub font: u32,
    /// The height of the font, the caret's.
    pub height: i32,
    /// Where the caret goes: after the text drawn last.
    pub caret_x: i32,
    pub focused: bool,
}

crate::state_fields!(Hotkey {
    hot,
    invalid,
    replace,
    font,
    height,
    caret_x,
    focused
});

/// The HKCOMB_ bit of each set of modifiers, by its HOTKEYF_SHIFT,
/// _CONTROL and _ALT bits: none, S, C, SC, A, SA, CA, SCA.
const COMBINATIONS: [u32; 8] = [0x01, 0x02, 0x04, 0x10, 0x08, 0x20, 0x40, 0x80];

/// The modifiers held now, as the thread's key state has them.
fn held(cpu: &mut Cpu) -> u8 {
    let input = &user32::user(cpu).input;
    let mut mods = 0;
    for (vk, flag) in [
        (VK_SHIFT, HOTKEYF_SHIFT),
        (VK_CONTROL, HOTKEYF_CONTROL),
        (VK_MENU, HOTKEYF_ALT),
    ] {
        if input.key(vk as usize) & 0x80 != 0 {
            mods |= flag;
        }
    }
    mods
}

/// `mods` with the rules applied: the replacement if their combination
/// isn't valid.
fn ruled(h: &Hotkey, mods: u8) -> u8 {
    if h.invalid & COMBINATIONS[mods as usize & 7] != 0 {
        h.replace as u8
    } else {
        mods
    }
}

/// The hot key that a key going down makes: `vk`, and `extended` from its
/// message's bit 24.
fn hot_key_of(h: &Hotkey, vk: u32, extended: bool, mods: u8) -> u32 {
    match vk {
        VK_RETURN | VK_TAB | VK_SPACE | VK_DELETE | VK_ESCAPE | VK_BACK => 0,
        VK_SHIFT | VK_CONTROL | VK_MENU => (ruled(h, mods) as u32) << 8,
        _ => {
            let mut flags = ruled(h, mods);
            if extended {
                flags |= HOTKEYF_EXT;
            }
            (flags as u32) << 8 | (vk & 0xFF)
        }
    }
}

/// GetKeyNameText's name of the key `vk`, extended or not, through
/// MapVirtualKey's scan code.
fn key_name(vk: u32, extended: bool) -> Vec<u8> {
    let scan = input::scan_code_of(vk);
    input::key_name_text(scan, extended)
        .unwrap_or_default()
        .into_bytes()
}

/// What the control shows for the hot key `hot`: the modifiers' names,
/// Ctrl, Shift and Alt in that order, each followed by " + ", then the
/// key's; "None" for 0.
pub fn text(hot: u32) -> Vec<u8> {
    if hot & 0xFFFF == 0 {
        return NONE.to_vec();
    }
    let flags = (hot >> 8) as u8;
    let mut s = Vec::new();
    for (flag, vk) in [
        (HOTKEYF_CONTROL, VK_CONTROL),
        (HOTKEYF_SHIFT, VK_SHIFT),
        (HOTKEYF_ALT, VK_MENU),
    ] {
        if flags & flag != 0 {
            s.extend(key_name(vk, false));
            s.extend_from_slice(PLUS);
        }
    }
    let vk = hot & 0xFF;
    if vk != 0 {
        s.extend(key_name(vk, flags & HOTKEYF_EXT != 0));
    }
    s
}

fn disabled(cpu: &mut Cpu, hwnd: u32) -> bool {
    super::style(cpu, hwnd) & WS_DISABLED != 0
}

/// Paint the hot key's name on `hdc`, at the border's width from the
/// corner, and put the caret after it.
pub fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let Some(h) = state(cpu).hotkey.get(&hwnd).cloned() else {
        return;
    };
    let name = text(h.hot);
    let x = user32::sysparams::metric(5);
    let y = user32::sysparams::metric(6);
    let old_font = if h.font != 0 {
        gfx::select(cpu, hdc, h.font)
    } else {
        0
    };
    let (fore, back) = if disabled(cpu, hwnd) {
        (COLOR_GRAYTEXT, COLOR_BTNFACE)
    } else {
        (COLOR_WINDOWTEXT, COLOR_WINDOW)
    };
    let fore = gfx::sys_color(cpu, fore);
    let back = gfx::sys_color(cpu, back);
    let old_fore = gfx::set_text_color(cpu, hdc, fore);
    let old_back = gfx::set_bk_color(cpu, hdc, back);
    gdi32::font::draw_text(cpu, hdc, (x, y), 0, None, &name, None);
    let (width, _) = gfx::text_size(cpu, hdc, &name);
    gfx::set_bk_color(cpu, hdc, old_back);
    gfx::set_text_color(cpu, hdc, old_fore);
    if h.font != 0 {
        gfx::select(cpu, hdc, old_font);
    }
    let caret_x = x + width;
    if let Some(h) = state(cpu).hotkey.get_mut(&hwnd) {
        h.caret_x = caret_x;
    }
    if h.focused {
        input::set_caret_pos(cpu, &[caret_x as u32, y as u32]);
    }
}

/// The background: COLOR_WINDOW, or COLOR_BTNFACE when disabled.
fn erase(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let color = if disabled(cpu, hwnd) {
        COLOR_BTNFACE
    } else {
        COLOR_WINDOW
    };
    let r = super::client(cpu, hwnd);
    gfx::fill_sys(cpu, hdc, r, color);
}

/// The continuations: painting.
pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    if id == DRAW && c.last != 0 {
        draw(cpu, c.hwnd, c.last);
    }
    Vec::new()
}

/// The height of `font` (the system font for 0), with its leading.
fn font_height(cpu: &mut Cpu, font: u32) -> i32 {
    super::header::font_height_of(cpu, font)
}

/// A key went down: the new hot key, repainted and told to the parent if
/// it changed.
fn key_down(cpu: &mut Cpu, hwnd: u32, mut h: Hotkey, vk: u32, lp: u32) -> Option<u32> {
    let mods = held(cpu);
    let new = hot_key_of(&h, vk, lp & 1 << 24 != 0, mods);
    if new == h.hot {
        return Some(0);
    }
    h.hot = new;
    state(cpu).hotkey.insert(hwnd, h);
    invalidate(cpu, hwnd, true);
    let parent = super::parent(cpu, hwnd);
    if parent == 0 {
        return Some(0);
    }
    let id = super::id_of(cpu, hwnd) & 0xFFFF;
    let mut s = Script::new(hwnd);
    s.send(
        cpu,
        parent,
        WM_COMMAND,
        Arg::V(id | EN_CHANGE << 16),
        Arg::V(hwnd),
    )
    .ret(0);
    super::script::run(cpu, HOTKEY, s)
}

/// The hot key control's window procedure.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == WM_NCCREATE {
        return nc_create(cpu, args);
    }
    let Some(mut h) = state(cpu).hotkey.get(&hwnd).cloned() else {
        return defwnd::def_window_proc(cpu, args);
    };
    match msg {
        HKM_GETHOTKEY => Some(h.hot & 0xFFFF),
        HKM_SETHOTKEY => {
            h.hot = wp & 0xFFFF;
            state(cpu).hotkey.insert(hwnd, h);
            invalidate(cpu, hwnd, true);
            Some(0)
        }
        HKM_SETRULES => {
            h.invalid = wp & 0xFFFF;
            h.replace = lp & 0xFFFF;
            state(cpu).hotkey.insert(hwnd, h);
            Some(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => key_down(cpu, hwnd, h, wp & 0xFF, lp),
        WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => Some(0),
        WM_GETDLGCODE => Some(DLGC_WANTCHARS | DLGC_WANTARROWS),
        WM_GETFONT => Some(h.font),
        WM_SETFONT => {
            h.font = wp;
            h.height = font_height(cpu, wp);
            state(cpu).hotkey.insert(hwnd, h);
            if lp & 0xFFFF != 0 {
                invalidate(cpu, hwnd, true);
            }
            Some(0)
        }
        WM_SETFOCUS => {
            h.focused = true;
            let (x, height) = (h.caret_x, h.height);
            state(cpu).hotkey.insert(hwnd, h);
            input::create_caret(cpu, &[hwnd, 0, 1, height as u32]);
            let y = user32::sysparams::metric(6);
            input::set_caret_pos(cpu, &[x as u32, y as u32]);
            input::show_caret(cpu, &[hwnd]);
            Some(0)
        }
        WM_KILLFOCUS => {
            h.focused = false;
            state(cpu).hotkey.insert(hwnd, h);
            input::destroy_caret(cpu, &[]);
            Some(0)
        }
        WM_LBUTTONDOWN => {
            if disabled(cpu, hwnd) {
                return Some(0);
            }
            let mut s = Script::new(hwnd);
            s.user(cpu, "SetFocus", &[hwnd]).ret(0);
            super::script::run(cpu, HOTKEY, s)
        }
        WM_ERASEBKGND => {
            if wp != 0 {
                erase(cpu, hwnd, wp);
            }
            Some(1)
        }
        WM_PAINT | WM_PRINTCLIENT => {
            if wp != 0 {
                draw(cpu, hwnd, wp);
                return Some(0);
            }
            super::script::run(cpu, HOTKEY, paint_script(cpu, hwnd))
        }
        // Repainted in the colours of its new state.
        WM_ENABLE => {
            invalidate(cpu, hwnd, true);
            Some(0)
        }
        // The text is kept, and the control returns 0 (Windows 98 SE).
        WM_SETTEXT => {
            defwnd::def_window_proc(cpu, args);
            Some(0)
        }
        WM_NCDESTROY => {
            state(cpu).hotkey.remove(&hwnd);
            defwnd::def_window_proc(cpu, args)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// WM_NCCREATE: a sunken edge, the system font, no hot key and no
/// rules. The window name CreateWindowEx gave isn't kept: on Windows 98
/// SE the window's text starts empty, and WM_SETTEXT sets it.
fn nc_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    if let Some(w) = user32::user(cpu).window_mut(hwnd) {
        w.ex_style |= WS_EX_CLIENTEDGE;
    }
    let font = gfx::stock(cpu, SYSTEM_FONT);
    let height = font_height(cpu, font);
    state(cpu).hotkey.insert(
        hwnd,
        Hotkey {
            font,
            height,
            caret_x: user32::sysparams::metric(5),
            ..Hotkey::default()
        },
    );
    Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names Windows 98 SE's control drew for these hot keys
    /// (fixtures/probe-hotkey-control): the modifiers in the order Ctrl,
    /// Shift, Alt, the key named through its scan code, with the
    /// extended bit from HOTKEYF_EXT.
    #[test]
    fn names_are_windows_98s() {
        for (hot, name) in [
            (0x0000, "None"),
            (0x004B, "K"),
            (0x064B, "Ctrl + Alt + K"),
            (0x034B, "Ctrl + Shift + K"),
            (0x044B, "Alt + K"),
            (0x0141, "Shift + A"),
            (0xFF4B, "Ctrl + Shift + Alt + K"),
            (0x0300, "Ctrl + Shift + "),
            (0x0200, "Ctrl + "),
            (0x0600, "Ctrl + Alt + "),
            (0x082D, "Ins"),
            (0x002D, "Num 0"),
            (0x0827, "Right"),
            (0x0824, "Home"),
            (0x0074, "F5"),
            (0x0065, "Num 5"),
            (0x00BE, "."),
            (0x0247, "Ctrl + G"),
        ] {
            assert_eq!(String::from_utf8(text(hot)).unwrap(), name, "{hot:04X}");
        }
    }

    /// The hot key a key makes, from the modifiers held and the rules,
    /// as the probe found it on Windows 98 SE.
    #[test]
    fn keys_make_the_hot_keys_windows_98_makes() {
        let none = Hotkey::default();
        let ctrl_shift = HOTKEYF_CONTROL | HOTKEYF_SHIFT;
        assert_eq!(hot_key_of(&none, 0x4B, false, 0), 0x004B);
        assert_eq!(hot_key_of(&none, 0x4B, false, ctrl_shift), 0x034B);
        assert_eq!(
            hot_key_of(&none, VK_CONTROL, false, HOTKEYF_CONTROL),
            0x0200
        );
        assert_eq!(hot_key_of(&none, VK_SHIFT, false, 0), 0);
        assert_eq!(hot_key_of(&none, 0x2D, true, 0), 0x082D);
        assert_eq!(hot_key_of(&none, 0xA2, false, 0), 0x00A2);
        for vk in [VK_RETURN, VK_TAB, VK_SPACE, VK_DELETE, VK_ESCAPE, VK_BACK] {
            assert_eq!(hot_key_of(&none, vk, false, HOTKEYF_SHIFT), 0, "{vk:02X}");
        }
        // HKCOMB_NONE | HKCOMB_S, replaced by Ctrl + Alt.
        let rules = Hotkey {
            invalid: 0x03,
            replace: 0x06,
            ..Hotkey::default()
        };
        assert_eq!(hot_key_of(&rules, 0x4B, false, 0), 0x064B);
        assert_eq!(hot_key_of(&rules, 0x4B, false, HOTKEYF_SHIFT), 0x064B);
        assert_eq!(hot_key_of(&rules, VK_SHIFT, false, HOTKEYF_SHIFT), 0x0600);
        assert_eq!(hot_key_of(&rules, 0x4B, false, ctrl_shift), 0x034B);
    }
}
