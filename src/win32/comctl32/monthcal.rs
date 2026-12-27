//! The month calendar (SysMonthCal32): a month's days in a grid under a
//! title with the month and the year and arrows to the months before and
//! after, with the selected day marked and today's date at the bottom.
//! The date and time picker (datetime.rs) drops one down; programs make
//! their own too.
//!
//! What it answers follows Windows 98 SE's COMCTL32 (5.80), as the probe
//! in `fixtures/probe-datetime-picker/` showed it for the picker's:
//! MCM_GETCURSEL returns 1 with the selected day, its colours start as
//! the picker's, and the picker's drop-down is a popup with a border,
//! 190 by 153 pixels with the GUI font, just below the picker.
//!
//! The layout, the messages and the hit test follow Wine's monthcal.c:
//!
//! Copyright 1998, 1999 Eric Kohl (ekohl@abo.rhein-zeitung.de)
//! Copyright 1999 Alex Priem (alexp@sci.kun.nl)
//! Copyright 1999 Chris Morgan <cmorgan@wpi.edu> and
//!           James Abbatiello <abbeyj@wpi.edu>
//!
//! This library is free software; you can redistribute it and/or modify
//! it under the terms of the GNU Lesser General Public License as
//! published by the Free Software Foundation; either version 2.1 of the
//! License, or (at your option) any later version.

use super::datetime::{
    self, DateTime, GDTR_MAX, GDTR_MIN, MC_COLORS, Time, date_key, days_in_month, day_of_week,
    in_range, is_valid, read_time, with_weekday, write_time,
};
use super::gfx::{self, COLOR_WINDOW};
use super::script::{self, Script};
use super::{DRAW, MONTHCAL, invalidate, paint_script, state};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect};
use crate::win32::user32::message::{
    WM_CREATE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETFONT,
};
use crate::win32::user32::window::{WS_BORDER, WS_CLIPSIBLINGS, WS_POPUP, WS_VISIBLE};
use crate::win32::user32::{self, defwnd, read_words, write_words};

const WM_PRINTCLIENT: u32 = 0x0318;

pub const MCM_GETCURSEL: u32 = 0x1001;
pub const MCM_SETCURSEL: u32 = 0x1002;
pub const MCM_GETMAXSELCOUNT: u32 = 0x1003;
pub const MCM_SETMAXSELCOUNT: u32 = 0x1004;
pub const MCM_GETMINREQRECT: u32 = 0x1009;
pub const MCM_SETCOLOR: u32 = 0x100A;
pub const MCM_GETCOLOR: u32 = 0x100B;
pub const MCM_SETTODAY: u32 = 0x100C;
pub const MCM_GETTODAY: u32 = 0x100D;
pub const MCM_HITTEST: u32 = 0x100E;
pub const MCM_SETFIRSTDAYOFWEEK: u32 = 0x100F;
pub const MCM_GETFIRSTDAYOFWEEK: u32 = 0x1010;
pub const MCM_GETRANGE: u32 = 0x1011;
pub const MCM_SETRANGE: u32 = 0x1012;
pub const MCM_GETMONTHDELTA: u32 = 0x1013;
pub const MCM_SETMONTHDELTA: u32 = 0x1014;

const MCN_SELCHANGE: u32 = (-749i32) as u32;
const MCN_SELECT: u32 = (-746i32) as u32;

pub const MCHT_TITLEBTNNEXT: u32 = 0x0101_0003;
pub const MCHT_TITLEBTNPREV: u32 = 0x0201_0003;
pub const MCHT_TITLE: u32 = 0x0001_0000;
pub const MCHT_CALENDARDATE: u32 = 0x0002_0001;
pub const MCHT_CALENDARDATENEXT: u32 = 0x0102_0001;
pub const MCHT_CALENDARDATEPREV: u32 = 0x0202_0001;
pub const MCHT_CALENDARDAY: u32 = 0x0002_0002;
pub const MCHT_TODAYLINK: u32 = 0x0003_0000;
pub const MCHT_NOWHERE: u32 = 0;

/// The picker's drop-down: a visible popup with a border.
pub const POPUP_STYLE: u32 = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_BORDER;

const DEFAULT_GUI_FONT: u32 = 17;
const DLGC_WANTARROWS: u32 = 0x01;
const DFC_SCROLL: u32 = 3;
const DFCS_SCROLLLEFT: u32 = 0x0002;
const DFCS_SCROLLRIGHT: u32 = 0x0003;
const DT_CENTER: u32 = 0x0001;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const TRANSPARENT: u32 = 1;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;

const MCSC_BACKGROUND: usize = 0;
const MCSC_TEXT: usize = 1;
const MCSC_TITLEBK: usize = 2;
const MCSC_TITLETEXT: usize = 3;
const MCSC_MONTHBK: usize = 4;
const MCSC_TRAILINGTEXT: usize = 5;

/// What a month calendar keeps.
#[derive(Clone, Debug, Default)]
pub struct MonthCal {
    pub cursel: Time,
    pub today: Time,
    /// The month shown: its year and month.
    pub year: u16,
    pub month: u16,
    pub colors: [u32; MC_COLORS],
    pub font: u32,
    pub range: u32,
    pub min: Time,
    pub max: Time,
    /// 0 for Monday to 6 for Sunday.
    pub first_day: u32,
    /// The picker that dropped it down, or 0.
    pub picker: u32,
    /// The months a scroll button moves, from MCM_SETMONTHDELTA, or 0
    /// while none was set.
    pub month_delta: u32,
}

crate::state_fields!(MonthCal {
    cursel,
    today,
    year,
    month,
    colors,
    font,
    range,
    min,
    max,
    first_day,
    picker,
    month_delta
});

fn get(cpu: &mut Cpu, hwnd: u32) -> Option<MonthCal> {
    state(cpu).monthcal.get(&hwnd).cloned()
}

fn put(cpu: &mut Cpu, hwnd: u32, m: MonthCal) {
    state(cpu).monthcal.insert(hwnd, m);
}

/// The sizes of the layout for a font `height` pixels high.
struct Metrics {
    cell_w: i32,
    cell_h: i32,
    margin: i32,
    title_h: i32,
    names_top: i32,
    names_h: i32,
    days_top: i32,
    today_top: i32,
    today_h: i32,
    width: i32,
    height: i32,
}

fn metrics(height: i32) -> Metrics {
    let h = height.max(8);
    let cell_w = 2 * h;
    let cell_h = h;
    let margin = 3;
    let title_h = 2 * h + 2;
    let names_top = title_h + 3;
    let names_h = h + 2;
    // Windows 98 SE's MCM_HITTEST puts the fourth week's top at 91 or 92
    // with the GUI font (h 13); its window is 153 high, as here.
    let days_top = names_top + names_h + 6;
    let today_top = days_top + 6 * cell_h;
    let today_h = h + 8;
    Metrics {
        cell_w,
        cell_h,
        margin,
        title_h,
        names_top,
        names_h,
        days_top,
        today_top,
        today_h,
        width: 7 * cell_w + 2 * margin,
        height: today_top + today_h,
    }
}

fn font_or_default(cpu: &mut Cpu, font: u32) -> u32 {
    if font != 0 {
        font
    } else {
        gfx::stock(cpu, DEFAULT_GUI_FONT)
    }
}

/// The client size one month takes in `font` (0 for the GUI font).
fn client_size(cpu: &mut Cpu, font: u32) -> (i32, i32) {
    let font = font_or_default(cpu, font);
    let m = metrics(super::header::font_height_of(cpu, font));
    (m.width, m.height)
}

/// The window size of a drop-down in `font`: the client and its border.
pub fn min_size(cpu: &mut Cpu, font: u32) -> (i32, i32) {
    let (w, h) = client_size(cpu, font);
    let bx = user32::sysparams::metric(5);
    let by = user32::sysparams::metric(6);
    (w + 2 * bx, h + 2 * by)
}

/// The first day of the week of the system's locale, 0 for Monday.
fn locale_first_day(cpu: &Cpu) -> u32 {
    crate::win32::nls::current(cpu)
        .info
        .first_day
        .parse()
        .unwrap_or(6)
}

/// The picker `picker` dropped the calendar `cal` down: its date, range,
/// colours and font.
pub fn setup_from_picker(cpu: &mut Cpu, cal: u32, picker: u32, d: &DateTime) {
    let Some(mut m) = get(cpu, cal) else {
        return;
    };
    m.picker = picker;
    m.cursel = d.time;
    m.year = d.time[0];
    m.month = d.time[1];
    m.colors = d.colors;
    m.font = d.mc_font;
    m.range = d.range;
    m.min = d.min;
    m.max = d.max;
    put(cpu, cal, m);
    invalidate(cpu, cal, true);
}

pub fn set_color(cpu: &mut Cpu, cal: u32, index: u32, color: u32) {
    if let Some(mut m) = get(cpu, cal)
        && let Some(c) = m.colors.get_mut(index as usize)
    {
        *c = color;
        put(cpu, cal, m);
        invalidate(cpu, cal, true);
    }
}

/// The day in the grid's cell `(row, col)` of the month shown: its year,
/// month and day, and -1, 0 or 1 for the month before, this one or the
/// one after.
fn cell_date(m: &MonthCal, row: i32, col: i32) -> (Time, i32) {
    let (y, mo) = (m.year, m.month);
    let first = day_of_week(y, mo, 1) as i32;
    // The column of the 1st: Sunday is 0 in day_of_week, Monday 0 in
    // first_day.
    let start = (first - (m.first_day as i32 + 1) % 7).rem_euclid(7);
    let start = if start == 0 { 7 } else { start };
    let n = row * 7 + col - start + 1;
    let dim = days_in_month(y, mo) as i32;
    let (py, pm) = if mo == 1 { (y - 1, 12) } else { (y, mo - 1) };
    let (ny, nm) = if mo == 12 { (y + 1, 1) } else { (y, mo + 1) };
    let (t, which) = if n < 1 {
        let pd = days_in_month(py, pm) as i32;
        ([py, pm, 0, (pd + n) as u16, 0, 0, 0, 0], -1)
    } else if n > dim {
        ([ny, nm, 0, (n - dim) as u16, 0, 0, 0, 0], 1)
    } else {
        ([y, mo, 0, n as u16, 0, 0, 0, 0], 0)
    };
    (with_weekday(t), which)
}

/// MCM_HITTEST's answer for the client point `(x, y)`: what is there,
/// and the date for a day.
fn hit_test(cpu: &mut Cpu, hwnd: u32, m: &MonthCal, x: i32, y: i32) -> (u32, Time) {
    let font = font_or_default(cpu, m.font);
    let g = metrics(super::header::font_height_of(cpu, font));
    let r = super::client(cpu, hwnd);
    if x < 0 || y < 0 || x >= r.right || y >= r.bottom {
        return (MCHT_NOWHERE, [0; 8]);
    }
    if y < g.title_h {
        let arrow = g.title_h;
        if x < g.margin + arrow {
            return (MCHT_TITLEBTNPREV, [0; 8]);
        }
        if x >= g.width - g.margin - arrow {
            return (MCHT_TITLEBTNNEXT, [0; 8]);
        }
        return (MCHT_TITLE, [0; 8]);
    }
    if y >= g.names_top && y < g.names_top + g.names_h {
        return (MCHT_CALENDARDAY, [0; 8]);
    }
    if y >= g.days_top && y < g.days_top + 6 * g.cell_h && x >= g.margin {
        let col = (x - g.margin) / g.cell_w;
        let row = (y - g.days_top) / g.cell_h;
        if col < 7 {
            let (t, which) = cell_date(m, row, col);
            let hit = match which {
                -1 => MCHT_CALENDARDATEPREV,
                1 => MCHT_CALENDARDATENEXT,
                _ => MCHT_CALENDARDATE,
            };
            return (hit, t);
        }
    }
    if y >= g.today_top {
        return (MCHT_TODAYLINK, [0; 8]);
    }
    (MCHT_NOWHERE, [0; 8])
}

fn month_title(cpu: &Cpu, m: &MonthCal) -> Vec<u8> {
    let names = datetime::names(cpu);
    let mut t = names.months[(m.month.clamp(1, 12) - 1) as usize].clone();
    t.push(b' ');
    t.extend(m.year.to_string().into_bytes());
    t
}

fn short_date(cpu: &Cpu, t: &Time) -> Vec<u8> {
    let i = crate::win32::nls::current(cpu).info;
    let parts = datetime::parse(i.short_date.as_bytes());
    datetime::part_texts(&datetime::names(cpu), &parts, t).concat()
}

/// Paint the month on `hdc`.
pub fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let Some(m) = get(cpu, hwnd) else {
        return;
    };
    let font = font_or_default(cpu, m.font);
    let old_font = gfx::select(cpu, hdc, font);
    let g = metrics(gfx::font_height(cpu, hdc));
    let r = super::client(cpu, hwnd);
    let old_mode = gfx::set_bk_mode(cpu, hdc, TRANSPARENT);
    gfx::fill_rgb(cpu, hdc, r, m.colors[MCSC_BACKGROUND]);
    let month = Rect::new(r.left, g.title_h, r.right, g.today_top);
    gfx::fill_rgb(cpu, hdc, month, m.colors[MCSC_MONTHBK]);
    // The title, with its arrows.
    let title = Rect::new(r.left, r.top, r.right, g.title_h);
    gfx::fill_rgb(cpu, hdc, title, m.colors[MCSC_TITLEBK]);
    let a = (g.title_h - 6).max(8);
    let ay = (g.title_h - a) / 2;
    let prev = Rect::new(g.margin, ay, g.margin + a, ay + a);
    let next = Rect::new(g.width - g.margin - a, ay, g.width - g.margin, ay + a);
    user32::paint::frame_control(cpu, hdc, prev, DFC_SCROLL, DFCS_SCROLLLEFT);
    user32::paint::frame_control(cpu, hdc, next, DFC_SCROLL, DFCS_SCROLLRIGHT);
    gfx::set_text_color(cpu, hdc, m.colors[MCSC_TITLETEXT]);
    let mut tr = title;
    gfx::draw_text(
        cpu,
        hdc,
        &month_title(cpu, &m),
        &mut tr,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    // The days of the week, from the first, and a line under them.
    let names = datetime::names(cpu);
    gfx::set_text_color(cpu, hdc, m.colors[MCSC_TITLEBK]);
    for col in 0..7 {
        let day = (m.first_day as usize + col) % 7;
        let name: Vec<u8> = names.abbrev_days[day].iter().take(1).copied().collect();
        let x = g.margin + col as i32 * g.cell_w;
        let mut cr = Rect::new(x, g.names_top, x + g.cell_w, g.names_top + g.names_h);
        gfx::draw_text(cpu, hdc, &name, &mut cr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    let line_y = g.names_top + g.names_h;
    let pen_color = m.colors[MCSC_TEXT];
    let line = Rect::new(g.margin, line_y, g.width - g.margin, line_y + 1);
    gfx::fill_rgb(cpu, hdc, line, pen_color);
    // The days.
    for row in 0..6 {
        for col in 0..7 {
            let (t, which) = cell_date(&m, row, col);
            let x = g.margin + col * g.cell_w;
            let y = g.days_top + row * g.cell_h;
            let mut cr = Rect::new(x, y, x + g.cell_w, y + g.cell_h);
            let selected = which == 0 && date_key(&t) == date_key(&m.cursel);
            let color = if selected {
                let sel = Rect::new(x + 2, y, x + g.cell_w - 2, y + g.cell_h);
                gfx::fill_rgb(cpu, hdc, sel, m.colors[MCSC_TITLEBK]);
                m.colors[MCSC_MONTHBK]
            } else if which != 0 {
                m.colors[MCSC_TRAILINGTEXT]
            } else {
                m.colors[MCSC_TEXT]
            };
            gfx::set_text_color(cpu, hdc, color);
            let text = t[3].to_string().into_bytes();
            gfx::draw_text(cpu, hdc, &text, &mut cr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            if which == 0 && date_key(&t) == date_key(&m.today) {
                let brush = gdi32::create_solid_brush(cpu, &[0x0000_00FF]).unwrap_or(0);
                if brush != 0 {
                    let r = Rect::new(x + 1, y, x + g.cell_w - 1, y + g.cell_h);
                    gfx::frame(cpu, hdc, r, brush);
                    gdi32::delete_object(cpu, &[brush]);
                }
            }
        }
    }
    // Today's date.
    let mut today = b"Today: ".to_vec();
    today.extend(short_date(cpu, &m.today));
    gfx::set_text_color(cpu, hdc, m.colors[MCSC_TEXT]);
    let mut tr = Rect::new(g.margin, g.today_top, g.width - g.margin, g.today_top + g.today_h);
    gfx::draw_text(cpu, hdc, &today, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    gfx::set_bk_mode(cpu, hdc, old_mode);
    gfx::select(cpu, hdc, old_font);
}

pub fn then(cpu: &mut Cpu, id: u16, c: &mut script::Ctx) -> Vec<script::Op> {
    if id == DRAW && c.last != 0 {
        draw(cpu, c.hwnd, c.last);
    }
    Vec::new()
}

/// The date `t` picked: the selection moves there, the month shown with
/// it, and the owner hears of it. For the picker's drop-down a pick ends
/// it (`select`).
fn pick(cpu: &mut Cpu, hwnd: u32, mut m: MonthCal, t: Time, select: bool) -> Option<u32> {
    if !in_range(m.range, &m.min, &m.max, &t) {
        return Some(0);
    }
    let mut keep = m.cursel;
    keep[0] = t[0];
    keep[1] = t[1];
    keep[3] = t[3];
    m.cursel = with_weekday(keep);
    m.year = t[0];
    m.month = t[1];
    let picker = m.picker;
    put(cpu, hwnd, m.clone());
    invalidate(cpu, hwnd, true);
    if picker != 0 && select {
        return datetime::close_up(cpu, picker, hwnd, Some(m.cursel), true);
    }
    let owner = if picker != 0 {
        picker
    } else {
        super::parent(cpu, hwnd)
    };
    if owner == 0 || picker != 0 {
        return Some(0);
    }
    let mut s = Script::new(hwnd);
    let mut words = datetime::time_words(&m.cursel).to_vec();
    words.extend(datetime::time_words(&m.cursel));
    words.push(0);
    super::notify(cpu, &mut s, hwnd, owner, MCN_SELCHANGE, &words);
    if select {
        super::notify(cpu, &mut s, hwnd, owner, MCN_SELECT, &words);
    }
    s.ret(0);
    script::run(cpu, MONTHCAL, s)
}

/// Show the month `delta` months on.
fn scroll(cpu: &mut Cpu, hwnd: u32, mut m: MonthCal, delta: i32) -> Option<u32> {
    let n = m.year as i32 * 12 + m.month as i32 - 1 + delta;
    let (y, mo) = ((n / 12) as u16, (n % 12 + 1) as u16);
    if !(1753..=9999).contains(&y) && !(y == 1752 && mo >= 9) {
        return Some(0);
    }
    m.year = y;
    m.month = mo;
    put(cpu, hwnd, m);
    invalidate(cpu, hwnd, true);
    Some(0)
}

/// A key: the arrows move the selection a day or a week, Page Up and Page
/// Down a month; for the drop-down Return picks the selection and Escape
/// closes it. The picker hands keys here too, so a calendar that is gone
/// returns 0 for them: None would tell the caller that a call into the
/// program is under way.
pub fn key(cpu: &mut Cpu, hwnd: u32, vk: u32) -> Option<u32> {
    let Some(m) = get(cpu, hwnd) else {
        return Some(0);
    };
    let days = match vk {
        VK_LEFT => -1,
        VK_RIGHT => 1,
        VK_UP => -7,
        VK_DOWN => 7,
        VK_PRIOR | VK_NEXT => {
            let mut t = m.cursel;
            let n = t[0] as i32 * 12 + t[1] as i32 - 1 + if vk == VK_NEXT { 1 } else { -1 };
            t[0] = (n / 12) as u16;
            t[1] = (n % 12 + 1) as u16;
            t[3] = t[3].min(days_in_month(t[0], t[1]));
            return pick(cpu, hwnd, m, with_weekday(t), false);
        }
        VK_RETURN if m.picker != 0 => {
            return datetime::close_up(cpu, m.picker, hwnd, Some(m.cursel), false);
        }
        VK_ESCAPE if m.picker != 0 => {
            return datetime::close_up(cpu, m.picker, hwnd, None, false);
        }
        _ => return Some(0),
    };
    let t = add_days(&m.cursel, days);
    pick(cpu, hwnd, m, t, false)
}

/// `t` moved `days` days.
fn add_days(t: &Time, days: i32) -> Time {
    let mut t = *t;
    let mut n = days;
    while n > 0 {
        if t[3] < days_in_month(t[0], t[1]) {
            t[3] += 1;
        } else {
            t[3] = 1;
            if t[1] == 12 {
                t[1] = 1;
                t[0] += 1;
            } else {
                t[1] += 1;
            }
        }
        n -= 1;
    }
    while n < 0 {
        if t[3] > 1 {
            t[3] -= 1;
        } else {
            if t[1] == 1 {
                t[1] = 12;
                t[0] -= 1;
            } else {
                t[1] -= 1;
            }
            t[3] = days_in_month(t[0], t[1]);
        }
        n += 1;
    }
    with_weekday(t)
}

/// A click at the client point `(x, y)`.
pub fn click(cpu: &mut Cpu, hwnd: u32, x: i32, y: i32) -> Option<u32> {
    let m = get(cpu, hwnd)?;
    let (hit, t) = hit_test(cpu, hwnd, &m, x, y);
    match hit {
        MCHT_TITLEBTNPREV => {
            let d = m.month_delta.max(1) as i32;
            scroll(cpu, hwnd, m, -d)
        }
        MCHT_TITLEBTNNEXT => {
            let d = m.month_delta.max(1) as i32;
            scroll(cpu, hwnd, m, d)
        }
        MCHT_CALENDARDATE | MCHT_CALENDARDATEPREV | MCHT_CALENDARDATENEXT => {
            pick(cpu, hwnd, m, t, true)
        }
        MCHT_TODAYLINK => {
            let today = m.today;
            pick(cpu, hwnd, m, today, true)
        }
        _ => Some(0),
    }
}

/// The month calendar's window procedure.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == WM_NCCREATE {
        return nc_create(cpu, args);
    }
    let Some(mut m) = get(cpu, hwnd) else {
        return defwnd::def_window_proc(cpu, args);
    };
    match msg {
        MCM_GETCURSEL => {
            if lp == 0 {
                return Some(0);
            }
            write_time(cpu, lp, &m.cursel);
            Some(1)
        }
        MCM_SETCURSEL => {
            if lp == 0 {
                return Some(0);
            }
            let t = read_time(cpu, lp)?;
            if !is_valid(&t) || !in_range(m.range, &m.min, &m.max, &t) {
                return Some(0);
            }
            let t = with_weekday(t);
            m.cursel = t;
            m.year = t[0];
            m.month = t[1];
            put(cpu, hwnd, m);
            invalidate(cpu, hwnd, true);
            Some(1)
        }
        MCM_GETMAXSELCOUNT => Some(1),
        MCM_SETMAXSELCOUNT => Some(0),
        MCM_GETMINREQRECT => {
            if lp == 0 {
                return Some(0);
            }
            let (w, h) = client_size(cpu, m.font);
            write_words(cpu, lp, &[0, 0, w as u32, h as u32]);
            Some(1)
        }
        MCM_SETCOLOR => {
            let Some(c) = m.colors.get_mut(wp as usize) else {
                return Some(u32::MAX);
            };
            let old = std::mem::replace(c, lp);
            put(cpu, hwnd, m);
            invalidate(cpu, hwnd, true);
            Some(old)
        }
        MCM_GETCOLOR => Some(m.colors.get(wp as usize).copied().unwrap_or(u32::MAX)),
        // NULL goes back to the real date (Microsoft's MCM_SETTODAY
        // reference, Parameters).
        MCM_SETTODAY => {
            m.today = if lp != 0 {
                with_weekday(read_time(cpu, lp)?)
            } else {
                today(cpu)
            };
            put(cpu, hwnd, m);
            invalidate(cpu, hwnd, true);
            Some(0)
        }
        MCM_GETTODAY => {
            if lp == 0 {
                return Some(0);
            }
            write_time(cpu, lp, &m.today);
            Some(1)
        }
        MCM_HITTEST => {
            if lp == 0 {
                return Some(u32::MAX);
            }
            let w = read_words(cpu, lp, 3);
            let (hit, t) = hit_test(cpu, hwnd, &m, w[1] as i32, w[2] as i32);
            write_words(cpu, lp + 12, &[hit]);
            write_time(cpu, lp + 16, &t);
            Some(hit)
        }
        // The day is in lParam, -1 for the locale's. Both messages answer
        // with the day in the low word and, in the high word, whether it
        // differs from the locale's (Microsoft's MCM_SETFIRSTDAYOFWEEK and
        // MCM_GETFIRSTDAYOFWEEK references, Return value).
        MCM_SETFIRSTDAYOFWEEK => {
            let old = first_day_answer(cpu, m.first_day);
            m.first_day = if lp < 7 { lp } else { locale_first_day(cpu) };
            put(cpu, hwnd, m);
            invalidate(cpu, hwnd, true);
            Some(old)
        }
        MCM_GETFIRSTDAYOFWEEK => Some(first_day_answer(cpu, m.first_day)),
        MCM_GETRANGE => {
            if lp != 0 {
                let zero = [0u16; 8];
                write_time(cpu, lp, if m.range & GDTR_MIN != 0 { &m.min } else { &zero });
                write_time(cpu, lp + 16, if m.range & GDTR_MAX != 0 { &m.max } else { &zero });
            }
            Some(m.range)
        }
        MCM_SETRANGE => {
            if lp == 0 {
                return Some(0);
            }
            m.range = wp & (GDTR_MIN | GDTR_MAX);
            m.min = read_time(cpu, lp)?;
            m.max = read_time(cpu, lp + 16)?;
            put(cpu, hwnd, m);
            Some(1)
        }
        // The scroll rate: MCM_SETMONTHDELTA gives the one set before, 0
        // if none was, and MCM_GETMONTHDELTA gives the one set, or the
        // months shown, 1 (Microsoft's references, Return value).
        MCM_GETMONTHDELTA => Some(m.month_delta.max(1)),
        MCM_SETMONTHDELTA => {
            let old = m.month_delta;
            m.month_delta = wp;
            put(cpu, hwnd, m);
            Some(old)
        }
        WM_GETDLGCODE => Some(DLGC_WANTARROWS),
        WM_KEYDOWN => key(cpu, hwnd, wp & 0xFF),
        WM_LBUTTONDOWN => click(cpu, hwnd, lp as i16 as i32, (lp >> 16) as i16 as i32),
        WM_GETFONT => Some(m.font),
        WM_SETFONT => {
            m.font = wp;
            put(cpu, hwnd, m);
            if lp & 0xFFFF != 0 {
                invalidate(cpu, hwnd, true);
            }
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        WM_PAINT | WM_PRINTCLIENT => {
            if wp != 0 {
                draw(cpu, hwnd, wp);
                return Some(0);
            }
            script::run(cpu, MONTHCAL, paint_script(cpu, hwnd))
        }
        WM_CREATE => Some(0),
        WM_NCDESTROY => {
            state(cpu).monthcal.remove(&hwnd);
            defwnd::def_window_proc(cpu, args)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// The machine's date, with no time of day.
fn today(cpu: &mut Cpu) -> Time {
    let at = crate::idle::nested(cpu, crate::win32::kernel32::time::now);
    let st = crate::win32::convert::system_time_of(at);
    let mut today: Time = std::array::from_fn(|i| st[i]);
    for f in &mut today[4..] {
        *f = 0;
    }
    with_weekday(today)
}

/// MCM_GETFIRSTDAYOFWEEK's answer for `day`: the day, and 1 in the high
/// word when it isn't the locale's.
fn first_day_answer(cpu: &Cpu, day: u32) -> u32 {
    day | u32::from(day != locale_first_day(cpu)) << 16
}

/// WM_NCCREATE: today's date selected and shown, the picker's colours.
fn nc_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let today = today(cpu);
    let colors = datetime::default_colors(cpu);
    let first_day = locale_first_day(cpu);
    let _ = COLOR_WINDOW;
    put(
        cpu,
        hwnd,
        MonthCal {
            cursel: today,
            today,
            year: today[0],
            month: today[1],
            colors,
            first_day,
            ..MonthCal::default()
        },
    );
    Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(y: u16, mo: u16, first_day: u32) -> MonthCal {
        MonthCal {
            year: y,
            month: mo,
            first_day,
            ..MonthCal::default()
        }
    }

    /// The grid starts on the locale's first day, with at least one day
    /// of the month before.
    #[test]
    fn grid() {
        // June 2000 starts on a Thursday; Sunday first.
        let m = cal(2000, 6, 6);
        assert_eq!(cell_date(&m, 0, 0).0[..4], [2000, 5, 0, 28]);
        assert_eq!(cell_date(&m, 0, 4), (with_weekday([2000, 6, 0, 1, 0, 0, 0, 0]), 0));
        assert_eq!(cell_date(&m, 5, 6).1, 1);
        // October 2000 starts on a Sunday: a week of September first.
        let m = cal(2000, 10, 6);
        assert_eq!(cell_date(&m, 0, 0).1, -1);
        assert_eq!(cell_date(&m, 1, 0).0[3], 1);
    }

    #[test]
    fn days_move() {
        let t = with_weekday([2000, 12, 0, 31, 0, 0, 0, 0]);
        assert_eq!(add_days(&t, 1)[..4], with_weekday([2001, 1, 0, 1, 0, 0, 0, 0])[..4]);
        assert_eq!(add_days(&t, -31)[..4], with_weekday([2000, 11, 0, 30, 0, 0, 0, 0])[..4]);
    }

    /// The drop-down's size with the GUI font, 13 pixels high: Windows
    /// 98 SE's was 190 by 153 with its border.
    #[test]
    fn size_with_the_gui_font() {
        let g = metrics(13);
        assert_eq!((g.width + 2, g.height + 2), (190, 153));
    }
}
