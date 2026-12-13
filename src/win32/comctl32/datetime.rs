//! The date and time picker (SysDateTimePick32): a box that shows a
//! date or a time in fields, the day, the month, the year, the hours and
//! so on, as a format picture lays them out, lets the user step the
//! selected field with the arrow keys or type its digits, and drops a
//! month calendar (SysMonthCal32, monthcal.rs) from a button at its
//! right to pick a day.
//!
//! What it answers follows Windows 98 SE's COMCTL32 (5.80), as the probe
//! in `fixtures/probe-datetime-picker/` showed it:
//!
//! - It starts at the machine's clock, valid, and DTM_GETSYSTEMTIME
//!   returns GDT_VALID (0).
//! - DTM_SETSYSTEMTIME with GDT_VALID returns 0 for a time that isn't
//!   one (a month past 12, a day past the month's end, an hour past 23,
//!   a minute or second past 59, 1000 ms), and 1 for a valid one, which
//!   it keeps only when the date is in the range: from 14 September 1752,
//!   or from the minimum DTM_SETRANGE gives, earlier ones included. The
//!   day of the week is worked out, in the Julian calendar before
//!   October 1752, whose September has 19 days, and in the Gregorian
//!   from then. GDT_NONE returns 1 with DTS_SHOWNONE and 0 without;
//!   other flags 0. No DTN_DATETIMECHANGE goes to the parent.
//! - DTM_GETRANGE returns GDTR_MIN with 14 September 1752 until
//!   DTM_SETRANGE sets a range. DTM_SETRANGE moves a date outside the
//!   new range to the end it passed, taking that end's year, month and
//!   day, keeping its own time and working out the day of the week, and
//!   tells the parent nothing.
//! - DTM_SETMCCOLOR returns the colour it replaces, and -1 for an index
//!   past MCSC_TRAILINGTEXT (also Microsoft's DTM_SETMCCOLOR reference,
//!   Return value). The calendar's colours start as the default scheme's
//!   window, text, caption and gray text colours.
//! - DTM_GETMONTHCAL is NULL while the calendar isn't down.
//!   DTM_SETMCFONT returns 0, and DTM_GETMCFONT gives the font it set,
//!   NULL before.
//! - DTM_SETFORMAT and DTM_SETFORMATW return 1; NULL goes back to the
//!   style's format.
//! - The window's text is the date as it shows it; WM_SETTEXT returns
//!   -1 and changes nothing. WM_GETDLGCODE asks for arrows and chars.
//! - No field is selected until Left or Right selects one: Left the
//!   last field, Right the first, and they go round. Up and Down step
//!   the selected field, Home and End take it to its first or last
//!   value, digits type it; a date outside the range moves to the end it
//!   passed, and the parent gets DTN_DATETIMECHANGE for every such key,
//!   even when the date stays the same.
//! - F4 drops a calendar, a popup owned by the dialog, 4 pixels in from
//!   the control's left and over its bottom edge, sends the parent
//!   DTN_DROPDOWN once DTM_GETMONTHCAL gives the calendar (Microsoft's
//!   DTN_DROPDOWN reference, Remarks), and runs a message loop until it
//!   closes: SendMessage of F4 returns only then. The focus stays on the
//!   control, which hands the keys to the calendar: the arrows move its
//!   selection, Return takes it (DTN_DATETIMECHANGE, then DTN_CLOSEUP)
//!   and Escape closes it (DTN_CLOSEUP alone). A click picks the day
//!   under it when the cursor is on the calendar, and closes it with no
//!   date when the cursor is elsewhere, whichever window the click is
//!   for.
//! - A calendar the program destroys leaves Windows 98 SE's loop
//!   running: F4 never returns. Here it ends the drop-down with
//!   DTN_CLOSEUP, as no program that works on Windows does this.
//!
//! The fields and keys follow Wine's datetime.c:
//!
//! Copyright 1998, 1999 Eric Kohl
//! Copyright 1999, 2000 Alex Priem <alexp@sci.kun.nl>
//! Copyright 2000 Chris Morgan <cmorgan@wpi.edu>
//!
//! This library is free software; you can redistribute it and/or modify
//! it under the terms of the GNU Lesser General Public License as
//! published by the Free Software Foundation; either version 2.1 of the
//! License, or (at your option) any later version.

use super::gfx::{self, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW};
use super::gfx::{COLOR_BTNFACE, COLOR_WINDOWTEXT};
use super::script::{self, Arg, Ctx, Op, Script};
use super::{DATETIME, DRAW, invalidate, paint_script, state};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect};
use crate::win32::user32::message::{
    WM_CHAR, WM_CREATE, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_GETTEXT,
    WM_GETTEXTLENGTH, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_NCCREATE, WM_NCDESTROY,
    WM_NOTIFY, WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SETTEXT, WM_SIZE, WM_SYSKEYDOWN,
};
use crate::win32::user32::window::{SW_SHOWNA, WS_DISABLED, WS_EX_CLIENTEDGE, WS_VISIBLE};
use crate::win32::user32::{self, defwnd, read_words, write_words};

const WM_PRINTCLIENT: u32 = 0x0318;

pub const DTM_GETSYSTEMTIME: u32 = 0x1001;
pub const DTM_SETSYSTEMTIME: u32 = 0x1002;
pub const DTM_GETRANGE: u32 = 0x1003;
pub const DTM_SETRANGE: u32 = 0x1004;
pub const DTM_SETFORMATA: u32 = 0x1005;
pub const DTM_SETMCCOLOR: u32 = 0x1006;
pub const DTM_GETMCCOLOR: u32 = 0x1007;
pub const DTM_GETMONTHCAL: u32 = 0x1008;
pub const DTM_SETMCFONT: u32 = 0x1009;
pub const DTM_GETMCFONT: u32 = 0x100A;
pub const DTM_SETFORMATW: u32 = 0x1032;

pub const GDT_VALID: u32 = 0;
pub const GDT_NONE: u32 = 1;
pub const GDTR_MIN: u32 = 1;
pub const GDTR_MAX: u32 = 2;

pub const DTS_UPDOWN: u32 = 0x0001;
pub const DTS_SHOWNONE: u32 = 0x0002;
pub const DTS_LONGDATEFORMAT: u32 = 0x0004;
pub const DTS_TIMEFORMAT: u32 = 0x0009;
/// COMCTL32 5.80's short date with a four-digit year.
pub const DTS_SHORTDATECENTURYFORMAT: u32 = 0x000C;
pub const DTS_RIGHTALIGN: u32 = 0x0020;

const DTN_DATETIMECHANGE: u32 = (-759i32) as u32;
const DTN_DROPDOWN: u32 = (-754i32) as u32;
const DTN_CLOSEUP: u32 = (-753i32) as u32;
const NM_SETFOCUS: u32 = (-7i32) as u32;
const NM_KILLFOCUS: u32 = (-8i32) as u32;

const DLGC_WANTARROWS: u32 = 0x01;
const DLGC_WANTCHARS: u32 = 0x80;
const DEFAULT_GUI_FONT: u32 = 17;

const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_F4: u32 = 0x73;

const DFC_SCROLL: u32 = 3;
const DFC_BUTTON: u32 = 4;
const DFCS_SCROLLUP: u32 = 0x0000;
const DFCS_SCROLLDOWN: u32 = 0x0001;
const DFCS_SCROLLCOMBOBOX: u32 = 0x0005;
const DFCS_BUTTONCHECK: u32 = 0x0000;
const DFCS_CHECKED: u32 = 0x0400;
const DFCS_INACTIVE: u32 = 0x0100;

/// A SYSTEMTIME: year, month, day of the week, day, hour, minute,
/// second, milliseconds.
pub type Time = [u16; 8];

const YEAR: usize = 0;
const MONTH: usize = 1;
const WEEKDAY: usize = 2;
const DAY: usize = 3;
const HOUR: usize = 4;
const MINUTE: usize = 5;
const SECOND: usize = 6;
const MS: usize = 7;

/// The earliest date the control takes: the first of the Gregorian
/// calendar in Britain.
pub const EARLIEST: Time = [1752, 9, 0, 14, 0, 0, 0, 0];

/// The month calendar's colours, by their MCSC_ index: the background,
/// the text, the title's background and text, the month's background,
/// and the days of the months before and after.
pub const MC_COLORS: usize = 6;

/// What a date and time picker keeps.
#[derive(Clone, Debug, Default)]
pub struct DateTime {
    pub time: Time,
    /// DTS_SHOWNONE's box is clear: no date.
    pub none: bool,
    /// GDTR_MIN and GDTR_MAX: which ends of the range are set.
    pub range: u32,
    pub min: Time,
    pub max: Time,
    /// DTM_SETFORMAT's picture; empty for the style's.
    pub format: Vec<u8>,
    pub colors: [u32; MC_COLORS],
    pub mc_font: u32,
    pub font: u32,
    /// The selected field, an index into the picture's parts; none is
    /// `usize::MAX`.
    pub field: u32,
    /// Digits typed into the field so far.
    pub typed: u32,
    /// The date the digits typed so far made, before the range moved it:
    /// the next digit goes on from this.
    pub entry: Time,
    pub focused: bool,
    /// The calendar while it is down.
    pub calendar: u32,
}

crate::state_fields!(DateTime {
    time,
    none,
    range,
    min,
    max,
    format,
    colors,
    mc_font,
    font,
    field,
    typed,
    entry,
    focused,
    calendar
});

const NO_FIELD: u32 = u32::MAX;

pub fn is_leap(year: u16) -> bool {
    let y = year as u32;
    // Julian before 1753: Windows 98 SE's COMCTL32 takes 1700-02-29.
    y.is_multiple_of(4) && (year < 1753 || !y.is_multiple_of(100) || y.is_multiple_of(400))
}

/// Whether Windows 98 SE's picker shows the date of `t`: it shows one
/// from before 1601 or one the Gregorian calendar hasn't, such as
/// 1600-03-01 or 1700-02-29, with empty fields ("//" for the short
/// date), as GetDateFormat refuses it.
fn formattable(t: &Time) -> bool {
    let y = t[YEAR] as u32;
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    y >= 1601 && (t[MONTH] != 2 || t[DAY] != 29 || leap)
}

pub fn days_in_month(year: u16, month: u16) -> u16 {
    match month {
        // Windows 98 SE's COMCTL32 takes 1752-09-19 and refuses
        // 1752-09-20 and 1752-09-30.
        9 if year == 1752 => 19,
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The day of the week, 0 for Sunday. Windows 98 SE's COMCTL32 counts
/// the dates before October 1752 in the Julian calendar and those from
/// 1752-10-01 in the Gregorian, with a September 1752 of 19 days that
/// runs on into October: it gave Monday for 1752-09-14 and Tuesday for
/// 1752-09-15, the Julian weekdays, and Sunday for 1752-10-01, the
/// Gregorian one (the probe in `fixtures/probe-datetime-picker`).
pub fn day_of_week(year: u16, month: u16, day: u16) -> u16 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year as i32;
    if month < 3 {
        y -= 1;
    }
    let m = (month.clamp(1, 12) - 1) as usize;
    let centuries = if (year, month) < (1752, 10) {
        5
    } else {
        y / 400 - y / 100
    };
    ((y + y / 4 + centuries + T[m] + day as i32).rem_euclid(7)) as u16
}

/// Whether `t` is a time: its month, day, hours, minutes, seconds and
/// milliseconds in their ranges. The year and the day of the week
/// aren't looked at.
pub fn is_valid(t: &Time) -> bool {
    (1..=12).contains(&t[MONTH])
        && t[DAY] >= 1
        && t[DAY] <= days_in_month(t[YEAR], t[MONTH])
        && t[HOUR] < 24
        && t[MINUTE] < 60
        && t[SECOND] < 60
        && t[MS] < 1000
}

/// `t` with its day of the week worked out.
pub fn with_weekday(mut t: Time) -> Time {
    t[WEEKDAY] = day_of_week(t[YEAR], t[MONTH], t[DAY]);
    t
}

/// The date of `t`, to compare.
pub fn date_key(t: &Time) -> (u16, u16, u16) {
    (t[YEAR], t[MONTH], t[DAY])
}

/// Whether the date of `t` is in the range: from `min` with GDTR_MIN,
/// else from the earliest date, to `max` with GDTR_MAX. A minimum before
/// the earliest date takes its place: on Windows 98 SE, after
/// DTM_SETRANGE with GDTR_MIN and 1600-01-01, DTM_SETSYSTEMTIME keeps
/// 1700-01-01.
pub fn in_range(range: u32, min: &Time, max: &Time, t: &Time) -> bool {
    let d = date_key(t);
    let floor = if range & GDTR_MIN != 0 { min } else { &EARLIEST };
    d >= date_key(floor) && (range & GDTR_MAX == 0 || d <= date_key(max))
}

/// `t` moved into the range: the date of the end it passed, its own time.
pub fn clamp(range: u32, min: &Time, max: &Time, t: Time) -> Time {
    let mut out = t;
    let take = |out: &mut Time, end: &Time| {
        for i in [YEAR, MONTH, WEEKDAY, DAY] {
            out[i] = end[i];
        }
    };
    if range & GDTR_MIN != 0 && date_key(&t) < date_key(min) {
        take(&mut out, min);
    } else if range & GDTR_MAX != 0 && date_key(&t) > date_key(max) {
        take(&mut out, max);
    }
    // The end's day of the week is the program's, which needn't be right.
    with_weekday(out)
}

/// A part of a format picture: text to show as it is, or a field, its
/// letter and how many times it is repeated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(Vec<u8>),
    Field(u8, u8),
}

/// The parts of the picture `format`: runs of d, M, y, g, h, H, m, s and
/// t are fields, text in single quotes ('' for a quote) and other
/// characters are shown as they are.
pub fn parse(format: &[u8]) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut text = Vec::new();
    let mut i = 0;
    while i < format.len() {
        let c = format[i];
        if c == b'\'' {
            i += 1;
            while i < format.len() {
                if format[i] == b'\'' {
                    if format.get(i + 1) == Some(&b'\'') {
                        text.push(b'\'');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                text.push(format[i]);
                i += 1;
            }
            continue;
        }
        if b"dMyghHmst".contains(&c) {
            let mut n = 0u8;
            while format.get(i) == Some(&c) && n < 255 {
                n += 1;
                i += 1;
            }
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            parts.push(Part::Field(c, n));
            continue;
        }
        text.push(c);
        i += 1;
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    parts
}

/// The names a picture's fields show, in the program's code page.
pub struct Names {
    pub days: [Vec<u8>; 7],
    pub abbrev_days: [Vec<u8>; 7],
    pub months: [Vec<u8>; 12],
    pub abbrev_months: [Vec<u8>; 12],
    pub am: Vec<u8>,
    pub pm: Vec<u8>,
}

/// The names of the system's locale.
pub fn names(cpu: &Cpu) -> Names {
    let l = crate::win32::nls::current(cpu);
    let page = l.ansi();
    let enc = |s: &str| page.encode(&s.encode_utf16().collect::<Vec<_>>());
    let i = l.info;
    Names {
        days: std::array::from_fn(|k| enc(i.days[k])),
        abbrev_days: std::array::from_fn(|k| enc(i.abbrev_days[k])),
        months: std::array::from_fn(|k| enc(i.months[k])),
        abbrev_months: std::array::from_fn(|k| enc(i.abbrev_months[k])),
        am: enc(i.am),
        pm: enc(i.pm),
    }
}

/// The picture of a style: the locale's short date, long date or time.
/// DTS_SHORTDATECENTURYFORMAT, which has DTS_LONGDATEFORMAT's bit, is
/// the short date with a four-digit year (Microsoft's "Date and Time
/// Picker Control Styles").
fn style_format(cpu: &Cpu, style: u32) -> Vec<u8> {
    let i = crate::win32::nls::current(cpu).info;
    if style & DTS_SHORTDATECENTURYFORMAT == DTS_SHORTDATECENTURYFORMAT {
        return with_century(i.short_date.as_bytes());
    }
    let picture = if style & DTS_TIMEFORMAT == DTS_TIMEFORMAT {
        i.time_format
    } else if style & DTS_LONGDATEFORMAT != 0 {
        i.long_date
    } else {
        i.short_date
    };
    picture.as_bytes().to_vec()
}

/// The picture `format` with its one- and two-digit years made four
/// digits; quoted text stays as it is.
fn with_century(format: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut quoted = false;
    let mut i = 0;
    while i < format.len() {
        let c = format[i];
        if c == b'y' && !quoted {
            let run = format[i..].iter().take_while(|&&b| b == b'y').count();
            out.extend(std::iter::repeat_n(b'y', run.max(4)));
            i += run;
            continue;
        }
        if c == b'\'' {
            quoted = !quoted;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn number(v: u32, digits: u8) -> Vec<u8> {
    format!("{:0width$}", v, width = digits as usize).into_bytes()
}

/// What the field `c` repeated `n` times shows for `t`.
pub fn field_text(names: &Names, c: u8, n: u8, t: &Time) -> Vec<u8> {
    let hour12 = match t[HOUR] % 12 {
        0 => 12,
        h => h,
    };
    // The locale's lists start on Monday.
    let weekday = (t[WEEKDAY] as usize + 6) % 7;
    let month = (t[MONTH].clamp(1, 12) - 1) as usize;
    match (c, n) {
        (b'd', 1) => number(t[DAY] as u32, 1),
        (b'd', 2) => number(t[DAY] as u32, 2),
        (b'd', 3) => names.abbrev_days[weekday].clone(),
        (b'd', _) => names.days[weekday].clone(),
        (b'M', 1) => number(t[MONTH] as u32, 1),
        (b'M', 2) => number(t[MONTH] as u32, 2),
        (b'M', 3) => names.abbrev_months[month].clone(),
        (b'M', _) => names.months[month].clone(),
        (b'y', 1) => number(t[YEAR] as u32 % 100, 1),
        (b'y', 2) => number(t[YEAR] as u32 % 100, 2),
        (b'y', _) => number(t[YEAR] as u32, 4),
        (b'g', _) => Vec::new(),
        (b'h', 1) => number(hour12 as u32, 1),
        (b'h', _) => number(hour12 as u32, 2),
        (b'H', 1) => number(t[HOUR] as u32, 1),
        (b'H', _) => number(t[HOUR] as u32, 2),
        (b'm', 1) => number(t[MINUTE] as u32, 1),
        (b'm', _) => number(t[MINUTE] as u32, 2),
        (b's', 1) => number(t[SECOND] as u32, 1),
        (b's', _) => number(t[SECOND] as u32, 2),
        (b't', n) => {
            let marker = if t[HOUR] < 12 { &names.am } else { &names.pm };
            if n == 1 {
                marker.iter().take(1).copied().collect()
            } else {
                marker.clone()
            }
        }
        _ => Vec::new(),
    }
}

/// The text of each part for `t`.
pub fn part_texts(names: &Names, parts: &[Part], t: &Time) -> Vec<Vec<u8>> {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(s) => s.clone(),
            &Part::Field(_, _) if !formattable(t) => Vec::new(),
            &Part::Field(c, n) => field_text(names, c, n, t),
        })
        .collect()
}

/// Whether the part is a field the user can change.
fn editable(p: &Part) -> bool {
    matches!(p, Part::Field(c, _) if *c != b'g')
}

/// `t` with the field `c` stepped by `delta`: days, months, hours,
/// minutes and seconds wrap round, the year doesn't, AM and PM swap.
pub fn step(c: u8, t: &Time, delta: i32) -> Time {
    let mut t = *t;
    let wrap = |v: u16, lo: i32, hi: i32| -> u16 {
        let span = hi - lo + 1;
        ((v as i32 - lo + delta).rem_euclid(span) + lo) as u16
    };
    match c {
        b'd' => t[DAY] = wrap(t[DAY], 1, days_in_month(t[YEAR], t[MONTH]) as i32),
        b'M' => t[MONTH] = wrap(t[MONTH], 1, 12),
        b'y' => t[YEAR] = (t[YEAR] as i32 + delta).clamp(1, 9999) as u16,
        b'h' | b'H' => t[HOUR] = wrap(t[HOUR], 0, 23),
        b'm' => t[MINUTE] = wrap(t[MINUTE], 0, 59),
        b's' => t[SECOND] = wrap(t[SECOND], 0, 59),
        b't' => t[HOUR] = (t[HOUR] + 12) % 24,
        _ => {}
    }
    t[DAY] = t[DAY].min(days_in_month(t[YEAR], t[MONTH]));
    with_weekday(t)
}

/// `t` with the digit `digit` typed into the field `c`, `typed` digits
/// having gone before it: the value so far times ten plus the digit, or
/// the digit alone once that is too big. `t` is the date those digits
/// made (`DateTime::entry`), not the one the range moved it to. None for
/// a field that takes no digits.
pub fn type_digit(c: u8, n: u8, t: &Time, typed: u32, digit: u16) -> Option<Time> {
    let mut t = *t;
    let (index, lo, hi): (usize, u16, u16) = match c {
        b'd' if n <= 2 => (DAY, 1, days_in_month(t[YEAR], t[MONTH])),
        b'M' if n <= 2 => (MONTH, 1, 12),
        b'y' => (YEAR, 0, 9999),
        b'h' => (HOUR, 1, 12),
        b'H' => (HOUR, 0, 23),
        b'm' => (MINUTE, 0, 59),
        b's' => (SECOND, 0, 59),
        _ => return None,
    };
    if c == b'y' {
        let width = if n <= 2 { 2 } else { 4 };
        let shown = u32::from(if n <= 2 { t[YEAR] % 100 } else { t[YEAR] });
        let v = if typed == 0 {
            u32::from(digit)
        } else {
            (shown * 10 + u32::from(digit)) % 10u32.pow(width)
        };
        let v = v as u16;
        t[YEAR] = if n <= 2 { t[YEAR] - t[YEAR] % 100 + v } else { v };
    } else {
        let current = if c == b'h' {
            match t[HOUR] % 12 {
                0 => 12,
                h => h,
            }
        } else {
            t[index]
        };
        let joined = current * 10 + digit;
        let mut v = if typed != 0 && joined <= hi { joined } else { digit };
        if v < lo {
            v = if c == b'h' { 12 } else { lo };
            if digit != 0 && digit >= lo {
                v = digit;
            }
        }
        if c == b'h' {
            let pm = t[HOUR] >= 12;
            t[HOUR] = v % 12 + if pm { 12 } else { 0 };
        } else {
            t[index] = v;
        }
    }
    t[DAY] = t[DAY].min(days_in_month(t[YEAR], t[MONTH]));
    if t[YEAR] == 0 {
        return None;
    }
    Some(with_weekday(t))
}

/// How many digits the field `c` repeated `n` times takes.
pub fn field_digits(c: u8, _n: u8) -> u32 {
    match c {
        b'y' => 4,
        _ => 2,
    }
}

fn get(cpu: &mut Cpu, hwnd: u32) -> Option<DateTime> {
    state(cpu).datetime.get(&hwnd).cloned()
}

fn put(cpu: &mut Cpu, hwnd: u32, d: DateTime) {
    state(cpu).datetime.insert(hwnd, d);
}

/// The picture the control shows.
fn picture(cpu: &mut Cpu, hwnd: u32, d: &DateTime) -> Vec<u8> {
    if d.format.is_empty() {
        let style = super::style(cpu, hwnd);
        style_format(cpu, style)
    } else {
        d.format.clone()
    }
}

/// The parts as the control shows them: a two-digit year shows four
/// digits while its field is selected. Windows 98 SE showed "9/14/1752"
/// after Home on the year and "6/2/2000" after DTM_SETSYSTEMTIME with the
/// year still selected, and two digits again once the drop-down had
/// closed.
fn shown(parts: Vec<Part>, d: &DateTime) -> Vec<Part> {
    let mut parts = parts;
    if let Some(p @ Part::Field(b'y', 1..=2)) = parts.get_mut(d.field as usize) {
        *p = Part::Field(b'y', 4);
    }
    parts
}

/// The text the control shows: its window text.
pub fn text(cpu: &mut Cpu, hwnd: u32) -> Vec<u8> {
    let Some(d) = get(cpu, hwnd) else {
        return Vec::new();
    };
    let parts = shown(parse(&picture(cpu, hwnd, &d)), &d);
    part_texts(&names(cpu), &parts, &d.time).concat()
}

/// The control's layout: the check box (DTS_SHOWNONE), the text's
/// start, and the button or the arrows at the right.
struct Layout {
    check: Option<Rect>,
    text_x: i32,
    button: Rect,
}

fn layout(cpu: &mut Cpu, hwnd: u32) -> Layout {
    let style = super::style(cpu, hwnd);
    let r = super::client(cpu, hwnd);
    let width = user32::sysparams::metric(2).max(16);
    let button = Rect::new(r.right - width, r.top, r.right, r.bottom);
    let check = (style & DTS_SHOWNONE != 0).then(|| {
        let side = 13.min(r.height() - 2).max(0);
        let top = r.top + (r.height() - side) / 2;
        Rect::new(r.left + 2, top, r.left + 2 + side, top + side)
    });
    let text_x = check.map_or(r.left + 2, |c| c.right + 4);
    Layout {
        check,
        text_x,
        button,
    }
}

/// The x of each part's start and end on `hdc`, from `x`.
fn part_spans(cpu: &mut Cpu, hdc: u32, texts: &[Vec<u8>], x: i32) -> Vec<(i32, i32)> {
    let mut at = x;
    texts
        .iter()
        .map(|t| {
            let (w, _) = gfx::text_size(cpu, hdc, t);
            let span = (at, at + w);
            at += w;
            span
        })
        .collect()
}

/// Paint the date's parts on `hdc`, the selected field highlighted while
/// the control has the focus, and the button or the arrows.
pub fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let Some(d) = get(cpu, hwnd) else {
        return;
    };
    let style = super::style(cpu, hwnd);
    let disabled = style & WS_DISABLED != 0;
    let parts = shown(parse(&picture(cpu, hwnd, &d)), &d);
    let texts = part_texts(&names(cpu), &parts, &d.time);
    let l = layout(cpu, hwnd);
    let r = super::client(cpu, hwnd);
    let old_font = gfx::select(cpu, hdc, d.font);
    let height = gfx::font_height(cpu, hdc);
    let y = r.top + (r.height() - height) / 2;
    let gray = disabled || d.none;
    let fore = gfx::sys_color(cpu, if gray { COLOR_GRAYTEXT } else { COLOR_WINDOWTEXT });
    let back = gfx::sys_color(cpu, if disabled { COLOR_BTNFACE } else { COLOR_WINDOW });
    let old_fore = gfx::set_text_color(cpu, hdc, fore);
    let old_back = gfx::set_bk_color(cpu, hdc, back);
    let spans = part_spans(cpu, hdc, &texts, l.text_x);
    for (i, text) in texts.iter().enumerate() {
        let selected = d.focused && !gray && i as u32 == d.field;
        if selected {
            let (x0, x1) = spans[i];
            let hl = Rect::new(x0, y, x1, y + height);
            gfx::fill_sys(cpu, hdc, hl, COLOR_HIGHLIGHT);
            let text_color = gfx::sys_color(cpu, COLOR_HIGHLIGHTTEXT);
            let bk_color = gfx::sys_color(cpu, COLOR_HIGHLIGHT);
            gfx::set_text_color(cpu, hdc, text_color);
            gfx::set_bk_color(cpu, hdc, bk_color);
        }
        gdi32::font::draw_text(cpu, hdc, (spans[i].0, y), 0, None, text, None);
        if selected {
            gfx::set_text_color(cpu, hdc, fore);
            gfx::set_bk_color(cpu, hdc, back);
        }
    }
    gfx::set_bk_color(cpu, hdc, old_back);
    gfx::set_text_color(cpu, hdc, old_fore);
    gfx::select(cpu, hdc, old_font);
    if let Some(c) = l.check {
        let state = DFCS_BUTTONCHECK
            | if d.none { 0 } else { DFCS_CHECKED }
            | if disabled { DFCS_INACTIVE } else { 0 };
        user32::paint::frame_control(cpu, hdc, c, DFC_BUTTON, state);
    }
    let b = l.button;
    if style & DTS_UPDOWN != 0 {
        let mid = b.top + b.height() / 2;
        let up = Rect::new(b.left, b.top, b.right, mid);
        let down = Rect::new(b.left, mid, b.right, b.bottom);
        let off = if disabled { DFCS_INACTIVE } else { 0 };
        user32::paint::frame_control(cpu, hdc, up, DFC_SCROLL, DFCS_SCROLLUP | off);
        user32::paint::frame_control(cpu, hdc, down, DFC_SCROLL, DFCS_SCROLLDOWN | off);
    } else {
        let off = if disabled { DFCS_INACTIVE } else { 0 };
        user32::paint::frame_control(cpu, hdc, b, DFC_SCROLL, DFCS_SCROLLCOMBOBOX | off);
    }
}

fn erase(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let color = if super::style(cpu, hwnd) & WS_DISABLED != 0 {
        COLOR_BTNFACE
    } else {
        COLOR_WINDOW
    };
    let r = super::client(cpu, hwnd);
    gfx::fill_sys(cpu, hdc, r, color);
}

/// The continuations.
const T_CALENDAR: u16 = 1;
const T_CLOSED: u16 = 2;
const T_LOOP: u16 = 3;
const T_GOT: u16 = 4;

/// The drop-down's continuations get, in this order, the offsets in its
/// script's scratch space of the loop's MSG and of the NMHDRs of
/// DTN_DROPDOWN and DTN_CLOSEUP, which `drop_down` wrote there.
const AT_MSG: usize = 0;
const AT_DROPDOWN: usize = 1;
const AT_CLOSEUP: usize = 2;

pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    let hwnd = c.hwnd;
    match id {
        DRAW if c.last != 0 => draw(cpu, hwnd, c.last),
        // CreateWindowEx made the calendar: keep it, give it the date,
        // the range, the colours and the font, show it, and tell the
        // parent, whose DTN_DROPDOWN handler gets it from DTM_GETMONTHCAL.
        T_CALENDAR => {
            let cal = c.last;
            let Some(mut d) = get(cpu, hwnd) else {
                return Vec::new();
            };
            d.calendar = cal;
            put(cpu, hwnd, d.clone());
            if cal != 0 {
                super::monthcal::setup_from_picker(cpu, cal, hwnd, &d);
                let mut ops = vec![Op::Call {
                    target: user32::address_of(cpu, "ShowWindow"),
                    args: vec![Arg::V(cal), Arg::V(SW_SHOWNA)],
                }];
                ops.extend(notify_op(cpu, hwnd, c.word(AT_DROPDOWN)));
                return ops;
            }
        }
        T_CLOSED => {
            if let Some(mut d) = get(cpu, hwnd) {
                d.calendar = 0;
                put(cpu, hwnd, d);
            }
        }
        T_LOOP => return run_loop(cpu, c),
        T_GOT => return got_message(cpu, c),
        _ => {}
    }
    Vec::new()
}

/// WM_NOTIFY to the parent with the NMHDR at `at` in the script's
/// scratch space; none without a parent.
fn notify_op(cpu: &mut Cpu, hwnd: u32, at: u32) -> Option<Op> {
    let parent = super::parent(cpu, hwnd);
    if parent == 0 {
        return None;
    }
    let id = super::id_of(cpu, hwnd);
    Some(super::header::send_op(cpu, parent, WM_NOTIFY, Arg::V(id), Arg::S(at)))
}

/// Run `s`, which returns 0 unless one of its steps returns first.
fn run_script(cpu: &mut Cpu, mut s: Script) -> Option<u32> {
    s.ret(0);
    script::run(cpu, DATETIME, s)
}

/// Send the parent DTN_DATETIMECHANGE with the date the control has now.
fn notify_change(cpu: &mut Cpu, s: &mut Script, hwnd: u32, d: &DateTime) {
    let parent = super::parent(cpu, hwnd);
    if parent == 0 {
        return;
    }
    let flag = if d.none { GDT_NONE } else { GDT_VALID };
    let mut words = vec![flag];
    words.extend(time_words(&d.time));
    super::notify(cpu, s, hwnd, parent, DTN_DATETIMECHANGE, &words);
}

/// A SYSTEMTIME as four words.
pub fn time_words(t: &Time) -> [u32; 4] {
    std::array::from_fn(|i| t[2 * i] as u32 | (t[2 * i + 1] as u32) << 16)
}

/// The SYSTEMTIME at `at`.
pub fn read_time(cpu: &mut Cpu, at: u32) -> Option<Time> {
    let w = read_words(cpu, at, 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(std::array::from_fn(|i| {
        (w[i / 2] >> (16 * (i % 2))) as u16
    }))
}

pub fn write_time(cpu: &mut Cpu, at: u32, t: &Time) {
    write_words(cpu, at, &time_words(t));
}

/// The local time now.
fn now(cpu: &mut Cpu) -> Time {
    let at = crate::idle::nested(cpu, crate::win32::kernel32::time::now);
    let st = crate::win32::convert::system_time_of(at);
    std::array::from_fn(|i| st[i])
}

/// The editable fields' indices.
fn fields(parts: &[Part]) -> Vec<u32> {
    (0..parts.len() as u32)
        .filter(|&i| editable(&parts[i as usize]))
        .collect()
}

/// An edit made `new`: moved into the range (to the date of the end it
/// passed), kept, repainted, and told to the parent, even when the date
/// is the same, as Windows 98 SE tells it for each key. The steps go on
/// `s`, after those already there.
fn change(
    cpu: &mut Cpu,
    hwnd: u32,
    mut d: DateTime,
    new: Time,
    commit: bool,
    mut s: Script,
) -> Option<u32> {
    let mut range = d.range;
    let mut min = d.min;
    if range & GDTR_MIN == 0 || date_key(&min) < date_key(&EARLIEST) {
        range |= GDTR_MIN;
        min = EARLIEST;
    }
    let new = clamp(range, &min, &d.max, new);
    let committed = d.clone();
    d.time = new;
    put(cpu, hwnd, d.clone());
    invalidate(cpu, hwnd, true);
    if commit {
        notify_change(cpu, &mut s, hwnd, &committed);
    }
    notify_change(cpu, &mut s, hwnd, &d);
    run_script(cpu, s)
}

/// Drop the calendar down: make it just below the control, owned by the
/// control's parent, give it the control's date, show it and tell the
/// parent; then run a message loop until it closes, as Windows 98 SE's
/// does: F4 or the click returns only then. The keys still go to the
/// control, which has the focus and hands them to the calendar. The
/// steps go on `s`, after those already there.
fn drop_down(cpu: &mut Cpu, hwnd: u32, d: &DateTime, mut s: Script) -> Option<u32> {
    if d.calendar != 0 || super::style(cpu, hwnd) & (WS_DISABLED | DTS_UPDOWN) != 0 {
        return run_script(cpu, s);
    }
    // The calendar can change the date, so digits typed before it dropped
    // don't go on from `entry` after it. No field stays selected: Windows
    // 98 SE's short date shows a two-digit year again after it.
    if d.typed != 0 || d.field != NO_FIELD {
        let mut d = d.clone();
        d.typed = 0;
        d.field = NO_FIELD;
        put(cpu, hwnd, d);
        invalidate(cpu, hwnd, true);
    }
    let parent = super::parent(cpu, hwnd);
    let id = super::id_of(cpu, hwnd);
    let msg = s.alloc(28);
    let dropdown = s.data(&[hwnd, id, DTN_DROPDOWN]);
    let closeup = s.data(&[hwnd, id, DTN_CLOSEUP]);
    // In the order of AT_MSG, AT_DROPDOWN and AT_CLOSEUP.
    let at = [msg, dropdown, closeup];
    let (w, h) = super::monthcal::min_size(cpu, d.mc_font);
    let rect = user32::user(cpu).screen_rect(hwnd);
    // Windows 98 SE put it 4 pixels in from the control's left and one
    // up into its bottom edge.
    let mut left = rect.left + 4;
    if super::style(cpu, hwnd) & DTS_RIGHTALIGN != 0 {
        left = rect.right - w;
    }
    let screen_h = user32::sysparams::metric(1);
    let top = if rect.bottom - 1 + h > screen_h && rect.top - h >= 0 {
        rect.top - h
    } else {
        rect.bottom - 1
    };
    let class = s.string(b"SysMonthCal32");
    s.call(
        user32::address_of(cpu, "CreateWindowExA"),
        &[
            Arg::V(0),
            Arg::S(class),
            Arg::V(0),
            // Made hidden and shown with SW_SHOWNA: on Windows 98 SE the
            // focus stays on the picker and the dialog stays active.
            Arg::V(super::monthcal::POPUP_STYLE & !WS_VISIBLE),
            Arg::V(left as u32),
            Arg::V(top as u32),
            Arg::V(w as u32),
            Arg::V(h as u32),
            Arg::V(parent),
            Arg::V(0),
            Arg::V(0),
            Arg::V(0),
        ],
    )
    .then(T_CALENDAR, &at)
    .then(T_LOOP, &at);
    run_script(cpu, s)
}

/// The drop-down's loop: the next message while the calendar is down. A
/// calendar the program destroyed ends the drop-down as Escape does.
fn run_loop(cpu: &mut Cpu, c: &Ctx) -> Vec<Op> {
    let cal = get(cpu, c.hwnd).map_or(0, |d| d.calendar);
    if cal == 0 {
        return Vec::new();
    }
    if !user32::user(cpu).is_window(cal) {
        return close_ops(cpu, c, cal);
    }
    vec![
        Op::Call {
            target: user32::address_of(cpu, "GetMessageA"),
            args: vec![Arg::S(c.word(AT_MSG)), Arg::V(0), Arg::V(0), Arg::V(0)],
        },
        Op::Then {
            id: T_GOT,
            data: c.data.clone(),
        },
    ]
}

/// A message came in the drop-down's loop: WM_QUIT goes back in the
/// queue and closes the calendar; a click outside it closes it and goes
/// no further; others are dispatched.
fn got_message(cpu: &mut Cpu, c: &Ctx) -> Vec<Op> {
    let hwnd = c.hwnd;
    let cal = get(cpu, hwnd).map_or(0, |d| d.calendar);
    let msg = c.word(AT_MSG);
    let at = c.scratch + msg;
    let w = read_words(cpu, at, 2);
    let (target, message) = (w[0], w[1]);
    if c.last == 0 || c.last == u32::MAX {
        if c.last == 0 {
            let code = cpu.bus.guest_read_32(at + 8);
            user32::message::post_quit_message(cpu, &[code]);
        }
        return close_ops(cpu, c, cal);
    }
    // A click closes the calendar unless the cursor's place in the message
    // is on it: on Windows 98 SE a click posted to the calendar with the
    // cursor away from it closes it without a date, and one posted with
    // the cursor on a day picks the day (the probe's rounds 4 and 5).
    let click = matches!(message, 0x0201 | 0x0204 | 0x0207 | 0x00A1 | 0x00A4 | 0x00A7);
    if click {
        let pt = read_words(cpu, at + 20, 2);
        let (x, y) = (pt[0] as i32, pt[1] as i32);
        let r = user32::user(cpu).screen_rect(cal);
        let on_it = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if target != cal || !on_it {
            return close_ops(cpu, c, cal);
        }
    }
    let mut ops = Vec::new();
    for name in ["TranslateMessage", "DispatchMessageA"] {
        ops.push(Op::Call {
            target: user32::address_of(cpu, name),
            args: vec![Arg::S(msg)],
        });
    }
    ops.push(Op::Then {
        id: T_LOOP,
        data: c.data.clone(),
    });
    ops
}

/// The steps that close the drop-down calendar `cal` without a date, as
/// Escape does: it goes, and the parent hears DTN_CLOSEUP. They don't go
/// through the control's window procedure, which the program may have
/// subclassed: a key sent there would reach the program's handlers (a
/// Delphi form's OnKeyDown with KeyPreview), which could also keep it
/// from the control and leave the calendar down.
fn close_ops(cpu: &mut Cpu, c: &Ctx, cal: u32) -> Vec<Op> {
    if cal == 0 {
        return Vec::new();
    }
    let mut ops = Vec::new();
    if user32::user(cpu).is_window(cal) {
        ops.push(Op::Call {
            target: user32::address_of(cpu, "DestroyWindow"),
            args: vec![Arg::V(cal)],
        });
    }
    ops.push(Op::Then {
        id: T_CLOSED,
        data: Vec::new(),
    });
    ops.extend(notify_op(cpu, c.hwnd, c.word(AT_CLOSEUP)));
    ops
}

/// Close the drop-down calendar `cal`, taking the date `picked` if there
/// is one. On Windows 98 SE a mouse click on a day takes the focus to
/// the calendar first, so the picker tells its parent NM_KILLFOCUS, and
/// then DTN_DATETIMECHANGE twice; a key gives one
/// (`fixtures/probe-datetime-picker`). A click posted with PostMessage
/// gives the two without the focus change there, but the built-in USER32
/// doesn't tell a posted click from the mouse's, so it moves the focus
/// for both.
pub fn close_up(
    cpu: &mut Cpu,
    hwnd: u32,
    cal: u32,
    picked: Option<Time>,
    clicked: bool,
) -> Option<u32> {
    let Some(mut d) = get(cpu, hwnd) else {
        return Some(0);
    };
    if d.calendar != cal {
        return Some(0);
    }
    let mut s = Script::new(hwnd);
    let parent = super::parent(cpu, hwnd);
    if clicked {
        s.user(cpu, "SetFocus", &[cal]);
    }
    if let Some(p) = picked {
        let mut t = d.time;
        t[YEAR] = p[YEAR];
        t[MONTH] = p[MONTH];
        t[DAY] = p[DAY];
        let t = with_weekday(t);
        if (t != d.time || d.none) && in_range(d.range, &d.min, &d.max, &t) {
            d.time = t;
            d.none = false;
            put(cpu, hwnd, d.clone());
            invalidate(cpu, hwnd, true);
            notify_change(cpu, &mut s, hwnd, &d);
            if clicked {
                notify_change(cpu, &mut s, hwnd, &d);
            }
        }
    }
    s.user(cpu, "DestroyWindow", &[cal]).then(T_CLOSED, &[]);
    if parent != 0 {
        super::notify(cpu, &mut s, hwnd, parent, DTN_CLOSEUP, &[]);
    }
    s.ret(0);
    script::run(cpu, DATETIME, s)
}

/// A key, its steps going on `s` after those already there.
fn key_down(cpu: &mut Cpu, hwnd: u32, mut d: DateTime, vk: u32, mut s: Script) -> Option<u32> {
    if d.calendar != 0 {
        return super::monthcal::key(cpu, d.calendar, vk);
    }
    // A key that leaves digits being typed tells the parent the date
    // they made first (Windows 98 SE).
    let commit = d.typed != 0
        && matches!(vk, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_F4);
    let parts = parse(&picture(cpu, hwnd, &d));
    let fields = fields(&parts);
    let at = fields.iter().position(|&f| f == d.field);
    match vk {
        VK_F4 => return drop_down(cpu, hwnd, &d, s),
        VK_LEFT | VK_RIGHT => {
            // No field is selected until an arrow selects one; they go
            // round from the last to the first (Windows 98 SE).
            let n = fields.len();
            let next = match (at, vk) {
                _ if n == 0 => None,
                (None, VK_LEFT) => fields.last().copied(),
                (None, _) => fields.first().copied(),
                (Some(i), VK_LEFT) => Some(fields[(i + n - 1) % n]),
                (Some(i), _) => Some(fields[(i + 1) % n]),
            };
            if let Some(f) = next {
                d.field = f;
                d.typed = 0;
                put(cpu, hwnd, d.clone());
                invalidate(cpu, hwnd, true);
            }
            if commit {
                notify_change(cpu, &mut s, hwnd, &d);
            }
            return run_script(cpu, s);
        }
        _ => {}
    }
    let Some(i) = at else {
        return run_script(cpu, s);
    };
    let Part::Field(c, _) = parts[fields[i] as usize] else {
        return run_script(cpu, s);
    };
    if d.none {
        return run_script(cpu, s);
    }
    let delta = match vk {
        VK_UP => 1,
        VK_DOWN => -1,
        VK_HOME | VK_END => {
            let mut t = d.time;
            let end = vk == VK_END;
            match c {
                b'd' => t[DAY] = if end { days_in_month(t[YEAR], t[MONTH]) } else { 1 },
                b'M' => t[MONTH] = if end { 12 } else { 1 },
                b'h' | b'H' => t[HOUR] = if end { 23 } else { 0 },
                b'm' => t[MINUTE] = if end { 59 } else { 0 },
                b's' => t[SECOND] = if end { 59 } else { 0 },
                // The range's ends: the date moves to them.
                b'y' => t[YEAR] = if end { 9999 } else { 1 },
                _ => return run_script(cpu, s),
            }
            t[DAY] = t[DAY].min(days_in_month(t[YEAR], t[MONTH]));
            d.typed = 0;
            return change(cpu, hwnd, d, with_weekday(t), commit, s);
        }
        _ => return run_script(cpu, s),
    };
    d.typed = 0;
    let t = step(c, &d.time, delta);
    change(cpu, hwnd, d, t, commit, s)
}

fn char_typed(cpu: &mut Cpu, hwnd: u32, mut d: DateTime, ch: u32) -> Option<u32> {
    if d.none || !(b'0' as u32..=b'9' as u32).contains(&ch) {
        return Some(0);
    }
    let parts = parse(&picture(cpu, hwnd, &d));
    let Some(Part::Field(c, n)) = parts.get(d.field as usize).cloned() else {
        return Some(0);
    };
    // The digits go on from the date they made, not from the one the
    // range moved it to: a four-digit year's first digits make a year
    // before the earliest, which the range moves to 1752.
    let base = if d.typed == 0 { d.time } else { d.entry };
    let Some(t) = type_digit(c, n, &base, d.typed, (ch - b'0' as u32) as u16) else {
        return Some(0);
    };
    d.entry = t;
    d.typed += 1;
    if d.typed >= field_digits(c, n) {
        d.typed = 0;
    }
    change(cpu, hwnd, d, t, false, Script::new(hwnd))
}

/// A click: on the check box it sets or clears the date, on the button
/// it drops the calendar, on the arrows it steps the field, on a field
/// it selects it.
fn click(cpu: &mut Cpu, hwnd: u32, mut d: DateTime, x: i32, y: i32) -> Option<u32> {
    let style = super::style(cpu, hwnd);
    if style & WS_DISABLED != 0 {
        return Some(0);
    }
    let l = layout(cpu, hwnd);
    // The control takes the focus first. What the click does goes on the
    // same script, after SetFocus: a second script started here would
    // run before the first one's calls, so a drop-down's loop would run
    // with the focus still elsewhere and take it only once it closed.
    let mut s = Script::new(hwnd);
    if !d.focused {
        s.user(cpu, "SetFocus", &[hwnd]);
    }
    if let Some(c) = l.check
        && x >= c.left
        && x < c.right
        && y >= c.top
        && y < c.bottom
    {
        d.none = !d.none;
        put(cpu, hwnd, d.clone());
        invalidate(cpu, hwnd, true);
        notify_change(cpu, &mut s, hwnd, &d);
        return run_script(cpu, s);
    }
    let b = l.button;
    if x >= b.left && x < b.right {
        if style & DTS_UPDOWN != 0 {
            let vk = if y < b.top + b.height() / 2 { VK_UP } else { VK_DOWN };
            return key_down(cpu, hwnd, d, vk, s);
        }
        return drop_down(cpu, hwnd, &d, s);
    }
    let parts = parse(&picture(cpu, hwnd, &d));
    let texts = part_texts(&names(cpu), &parts, &d.time);
    let hdc = user32::paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
    let old = gfx::select(cpu, hdc, d.font);
    let spans = part_spans(cpu, hdc, &texts, l.text_x);
    gfx::select(cpu, hdc, old);
    user32::paint::release_dc(cpu, &[hwnd, hdc]);
    let fields = fields(&parts);
    let hit = fields
        .iter()
        .copied()
        .find(|&f| x >= spans[f as usize].0 && x < spans[f as usize].1)
        .or_else(|| {
            // Past the text: the last field; before it, the first.
            if spans.last().is_some_and(|s| x >= s.1) {
                fields.last().copied()
            } else {
                fields.first().copied()
            }
        });
    if let Some(f) = hit {
        d.field = f;
        d.typed = 0;
        put(cpu, hwnd, d);
        invalidate(cpu, hwnd, false);
    }
    run_script(cpu, s)
}

/// The date and time picker's window procedure.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == WM_NCCREATE {
        return nc_create(cpu, args);
    }
    let Some(mut d) = get(cpu, hwnd) else {
        return defwnd::def_window_proc(cpu, args);
    };
    match msg {
        DTM_GETSYSTEMTIME => {
            if d.none {
                return Some(GDT_NONE);
            }
            if lp == 0 {
                return Some(u32::MAX);
            }
            write_time(cpu, lp, &d.time);
            Some(GDT_VALID)
        }
        DTM_SETSYSTEMTIME => {
            match wp {
                GDT_VALID => {
                    if lp == 0 {
                        return Some(0);
                    }
                    let t = read_time(cpu, lp)?;
                    if !is_valid(&t) {
                        return Some(0);
                    }
                    let t = with_weekday(t);
                    if in_range(d.range, &d.min, &d.max, &t) {
                        d.time = t;
                        d.none = false;
                    }
                }
                GDT_NONE if super::style(cpu, hwnd) & DTS_SHOWNONE != 0 => d.none = true,
                _ => return Some(0),
            }
            d.typed = 0;
            put(cpu, hwnd, d);
            invalidate(cpu, hwnd, true);
            Some(1)
        }
        DTM_GETRANGE => {
            // With no range set, Windows 98 SE gives the earliest date it
            // takes as the least, with GDTR_MIN.
            let (range, min, max) = if d.range == 0 {
                (GDTR_MIN, EARLIEST, [0u16; 8])
            } else {
                (d.range, d.min, d.max)
            };
            if lp != 0 {
                let zero = [0u16; 8];
                write_time(cpu, lp, if range & GDTR_MIN != 0 { &min } else { &zero });
                write_time(cpu, lp + 16, if range & GDTR_MAX != 0 { &max } else { &zero });
            }
            Some(range)
        }
        DTM_SETRANGE => {
            if lp == 0 {
                return Some(0);
            }
            let min = read_time(cpu, lp)?;
            let max = read_time(cpu, lp + 16)?;
            d.range = wp & (GDTR_MIN | GDTR_MAX);
            d.min = if wp & GDTR_MIN != 0 { min } else { [0; 8] };
            d.max = if wp & GDTR_MAX != 0 { max } else { [0; 8] };
            if d.range == GDTR_MIN | GDTR_MAX && date_key(&d.min) > date_key(&d.max) {
                std::mem::swap(&mut d.min, &mut d.max);
            }
            d.time = clamp(d.range, &d.min, &d.max, d.time);
            put(cpu, hwnd, d);
            invalidate(cpu, hwnd, true);
            Some(1)
        }
        // Microsoft's DTM_SETFORMAT reference names DTM_SETFORMATW its
        // Unicode form. Its picture is kept in the ANSI code page, as the
        // A form gives it.
        DTM_SETFORMATA | DTM_SETFORMATW => {
            d.format = if lp == 0 {
                Vec::new()
            } else if msg == DTM_SETFORMATW {
                let units = crate::win32::kernel32::read_wide_string(cpu, lp)?;
                crate::win32::nls::ansi(cpu).encode(&units)
            } else {
                user32::bytes_at(cpu, lp)?
            };
            d.field = NO_FIELD;
            d.typed = 0;
            put(cpu, hwnd, d);
            invalidate(cpu, hwnd, true);
            Some(1)
        }
        DTM_SETMCCOLOR => {
            let Some(c) = d.colors.get_mut(wp as usize) else {
                return Some(u32::MAX);
            };
            let old = std::mem::replace(c, lp);
            let cal = d.calendar;
            put(cpu, hwnd, d);
            if cal != 0 {
                super::monthcal::set_color(cpu, cal, wp, lp);
            }
            Some(old)
        }
        DTM_GETMCCOLOR => Some(d.colors.get(wp as usize).copied().unwrap_or(u32::MAX)),
        DTM_GETMONTHCAL => Some(d.calendar),
        DTM_SETMCFONT => {
            d.mc_font = wp;
            put(cpu, hwnd, d);
            Some(0)
        }
        DTM_GETMCFONT => Some(d.mc_font),
        WM_GETTEXT => {
            let t = text(cpu, hwnd);
            let n = user32::copy_out(cpu, lp, wp, &t);
            if cpu.bus.guest_faulted() {
                return None;
            }
            Some(n)
        }
        WM_GETTEXTLENGTH => Some(text(cpu, hwnd).len() as u32),
        WM_SETTEXT => Some(u32::MAX),
        WM_GETDLGCODE => Some(DLGC_WANTARROWS | DLGC_WANTCHARS),
        WM_GETFONT => Some(d.font),
        WM_SETFONT => {
            d.font = wp;
            put(cpu, hwnd, d);
            if lp & 0xFFFF != 0 {
                invalidate(cpu, hwnd, true);
            }
            Some(0)
        }
        WM_KEYDOWN => key_down(cpu, hwnd, d, wp & 0xFF, Script::new(hwnd)),
        WM_SYSKEYDOWN if wp & 0xFF == VK_DOWN => drop_down(cpu, hwnd, &d, Script::new(hwnd)),
        WM_CHAR => char_typed(cpu, hwnd, d, wp & 0xFF),
        WM_LBUTTONDOWN => click(cpu, hwnd, d, lp as i16 as i32, (lp >> 16) as i16 as i32),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let on = msg == WM_SETFOCUS;
            d.focused = on;
            d.typed = 0;
            put(cpu, hwnd, d);
            invalidate(cpu, hwnd, false);
            let parent = super::parent(cpu, hwnd);
            if parent == 0 {
                return Some(0);
            }
            let mut s = Script::new(hwnd);
            let code = if on { NM_SETFOCUS } else { NM_KILLFOCUS };
            super::notify(cpu, &mut s, hwnd, parent, code, &[]);
            s.ret(0);
            script::run(cpu, DATETIME, s)
        }
        WM_NOTIFY => Some(0),
        WM_SIZE => {
            invalidate(cpu, hwnd, true);
            defwnd::def_window_proc(cpu, args)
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
            script::run(cpu, DATETIME, paint_script(cpu, hwnd))
        }
        WM_ENABLE => {
            invalidate(cpu, hwnd, true);
            Some(0)
        }
        WM_CREATE => Some(0),
        WM_NCDESTROY => {
            let cal = d.calendar;
            state(cpu).datetime.remove(&hwnd);
            if cal != 0 {
                user32::window::destroy_window(cpu, &[cal]);
            }
            defwnd::def_window_proc(cpu, args)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// The calendar's colours to start with, by MCSC_ index.
pub fn default_colors(cpu: &mut Cpu) -> [u32; MC_COLORS] {
    const COLOR_ACTIVECAPTION: u32 = 2;
    [
        COLOR_WINDOW,
        COLOR_WINDOWTEXT,
        COLOR_ACTIVECAPTION,
        COLOR_WINDOW,
        COLOR_WINDOW,
        COLOR_GRAYTEXT,
    ]
    .map(|c| gfx::sys_color(cpu, c))
}

/// WM_NCCREATE: a sunken edge, the GUI font, the local time.
fn nc_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    if let Some(w) = user32::user(cpu).window_mut(hwnd) {
        w.ex_style |= WS_EX_CLIENTEDGE;
    }
    let font = gfx::stock(cpu, DEFAULT_GUI_FONT);
    let time = now(cpu);
    let colors = default_colors(cpu);
    put(
        cpu,
        hwnd,
        DateTime {
            time: with_weekday(time),
            font,
            colors,
            field: NO_FIELD,
            ..DateTime::default()
        },
    );
    Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_en() -> Names {
        let enc = |s: &str| s.as_bytes().to_vec();
        Names {
            days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
                .map(enc),
            abbrev_days: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(enc),
            months: [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
            .map(enc),
            abbrev_months: [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .map(enc),
            am: enc("AM"),
            pm: enc("PM"),
        }
    }

    fn show(format: &str, t: Time) -> String {
        let parts = parse(format.as_bytes());
        String::from_utf8(part_texts(&names_en(), &parts, &with_weekday(t)).concat()).unwrap()
    }

    /// The texts Windows 98 SE's control showed for these dates in the
    /// English (United States) locale (fixtures/probe-datetime-picker).
    #[test]
    fn texts_are_windows_98s() {
        assert_eq!(show("M/d/yy", [2000, 11, 0, 15, 0, 0, 0, 0]), "11/15/00");
        assert_eq!(show("M/d/yy", [1752, 9, 0, 14, 0, 0, 0, 0]), "9/14/52");
        assert_eq!(show("M/d/yy", [9999, 12, 0, 31, 0, 0, 0, 0]), "12/31/99");
        assert_eq!(show("M/d/yy", [2000, 6, 0, 1, 0, 0, 0, 0]), "6/1/00");
        assert_eq!(show("yyyy'/'MM'/'dd", [2000, 6, 0, 1, 0, 0, 0, 0]), "2000/06/01");
        // Empty fields for dates GetDateFormat refuses.
        assert_eq!(show("M/d/yy", [1600, 3, 0, 1, 0, 0, 0, 0]), "//");
        assert_eq!(show("M/d/yy", [1700, 2, 0, 29, 0, 0, 0, 0]), "//");
        assert_eq!(show("M/d/yy", [1700, 3, 0, 1, 0, 0, 0, 0]), "3/1/00");
        // From Wine's tests, not the probe: a quoted picture letter stays
        // text.
        assert_eq!(show("'hh' hh", [2000, 1, 0, 1, 0, 0, 0, 0]), "hh 12");
        assert_eq!(
            show("dddd, MMMM dd, yyyy", [2000, 11, 0, 15, 0, 0, 0, 0]),
            "Wednesday, November 15, 2000"
        );
        assert_eq!(show("h:mm:ss tt", [2000, 11, 0, 15, 13, 45, 30, 0]), "1:45:30 PM");
    }

    /// The days of the week Windows 98 SE gave back (0 for Sunday).
    #[test]
    fn weekdays() {
        assert_eq!(day_of_week(2000, 11, 15), 3);
        // Julian before October 1752, as Windows 98 SE counts it: the
        // Gregorian calendar gives Thursday for 1752-09-14.
        assert_eq!(day_of_week(1600, 3, 1), 6);
        assert_eq!(day_of_week(1700, 1, 1), 1);
        assert_eq!(day_of_week(1752, 9, 2), 3);
        assert_eq!(day_of_week(1752, 9, 13), 0);
        assert_eq!(day_of_week(1752, 9, 14), 1);
        assert_eq!(day_of_week(1752, 9, 15), 2);
        // Gregorian from 1752-10-01.
        assert_eq!(day_of_week(1752, 10, 1), 0);
        assert_eq!(day_of_week(1752, 11, 30), 4);
        assert_eq!(day_of_week(1752, 12, 31), 0);
        assert_eq!(day_of_week(1753, 1, 1), 1);
        assert_eq!(day_of_week(9999, 12, 31), 5);
        assert_eq!(day_of_week(2000, 6, 1), 4);
        assert_eq!(day_of_week(2009, 10, 1), 4);
    }

    /// What DTM_SETSYSTEMTIME takes, as the probe found it.
    #[test]
    fn valid_times() {
        assert!(is_valid(&[2000, 11, 0, 15, 13, 45, 30, 500]));
        assert!(!is_valid(&[1999, 2, 0, 29, 0, 0, 0, 0]));
        assert!(is_valid(&[2000, 2, 0, 29, 0, 0, 0, 0]));
        assert!(!is_valid(&[2000, 13, 0, 1, 0, 0, 0, 0]));
        assert!(!is_valid(&[2000, 1, 0, 1, 24, 0, 0, 0]));
        assert!(!is_valid(&[2000, 1, 0, 1, 0, 0, 0, 1000]));
        assert!(!is_valid(&[2000, 3, 0, 1, 0, 60, 0, 0]));
        assert!(!is_valid(&[2000, 3, 0, 1, 0, 0, 60, 0]));
        // Julian leap years before 1753; September 1752 has 19 days.
        assert!(is_valid(&[1700, 2, 0, 29, 0, 0, 0, 0]));
        assert!(is_valid(&[1752, 9, 0, 19, 0, 0, 0, 0]));
        assert!(!is_valid(&[1752, 9, 0, 20, 0, 0, 0, 0]));
        assert!(!is_valid(&[1752, 9, 0, 30, 0, 0, 0, 0]));
        // Valid, but before the earliest date: kept out of the range.
        let t = [1600, 1, 0, 1, 0, 0, 0, 0];
        assert!(is_valid(&t));
        assert!(!in_range(0, &[0; 8], &[0; 8], &t));
        assert!(in_range(0, &[0; 8], &[0; 8], &EARLIEST));
        // A minimum before the earliest date takes its place.
        let min = [1600, 1, 0, 1, 0, 0, 0, 0];
        assert!(in_range(GDTR_MIN, &min, &[0; 8], &[1700, 1, 0, 1, 0, 0, 0, 0]));
        assert!(!in_range(GDTR_MAX, &[0; 8], &[2030, 1, 0, 1, 0, 0, 0, 0], &t));
    }

    /// DTM_SETRANGE moves a date past the end to the end's date, keeping
    /// the time and working out the day of the week, whatever the end
    /// holds there: on Windows 98 SE a minimum of 2001-03-04 that said
    /// Saturday moved 2000-06-01 13:45:30 to 2001-03-04 13:45:30, a
    /// Sunday.
    #[test]
    fn range_clamps_the_date() {
        let min = [2000, 1, 0, 1, 0, 0, 0, 0];
        let max = [2000, 12, 3, 31, 0, 0, 0, 0];
        let t = [9999, 12, 5, 31, 23, 59, 59, 999];
        let both = GDTR_MIN | GDTR_MAX;
        assert_eq!(clamp(both, &min, &max, t), [2000, 12, 0, 31, 23, 59, 59, 999]);
        let t = [1999, 6, 2, 1, 0, 0, 0, 0];
        assert!(!in_range(both, &min, &max, &t));
        assert!(in_range(both, &min, &max, &[2000, 12, 0, 31, 23, 59, 0, 0]));
        // Below the minimum: its date, the time kept, and the weekday
        // worked out (2001-03-04 was a Sunday).
        let min = [2001, 3, 6, 4, 8, 0, 0, 0];
        let max = [2001, 12, 1, 31, 0, 0, 0, 0];
        let t = [2000, 6, 4, 1, 13, 45, 30, 0];
        assert_eq!(clamp(both, &min, &max, t), [2001, 3, 0, 4, 13, 45, 30, 0]);
    }

    #[test]
    fn stepping_and_typing() {
        let t = with_weekday([2000, 1, 0, 31, 13, 0, 0, 0]);
        assert_eq!(step(b'M', &t, 1)[DAY], 29);
        assert_eq!(step(b'd', &t, 1)[DAY], 1);
        assert_eq!(step(b't', &t, 1)[HOUR], 1);
        assert_eq!(step(b'M', &t, -1)[MONTH], 12);
        let t = with_weekday([2000, 1, 0, 1, 0, 0, 0, 0]);
        let a = type_digit(b'M', 1, &t, 0, 1).unwrap();
        assert_eq!(a[MONTH], 1);
        let b = type_digit(b'M', 1, &a, 1, 2).unwrap();
        assert_eq!(b[MONTH], 12);
        let c = type_digit(b'M', 1, &b, 1, 5).unwrap();
        assert_eq!(c[MONTH], 5);
        let y = type_digit(b'y', 2, &t, 0, 9).unwrap();
        assert_eq!(y[YEAR], 2009);
        let y = type_digit(b'y', 2, &y, 1, 8).unwrap();
        assert_eq!(y[YEAR], 2098);
    }

    /// A four-digit year's digits go on from the years they made, which
    /// are before the earliest until the last one.
    #[test]
    fn typing_a_four_digit_year() {
        let mut t = with_weekday([2000, 7, 0, 19, 0, 0, 0, 0]);
        for (typed, digit) in [2, 0, 0, 1].into_iter().enumerate() {
            t = type_digit(b'y', 4, &t, typed as u32, digit).unwrap();
        }
        assert_eq!(t, with_weekday([2001, 7, 0, 19, 0, 0, 0, 0]));
    }

    /// DTS_SHORTDATECENTURYFORMAT's picture: the short date's year in four
    /// digits, quoted text as it is.
    #[test]
    fn century_pictures() {
        assert_eq!(with_century(b"M/d/yy"), b"M/d/yyyy");
        assert_eq!(with_century(b"dd.MM.yyyy"), b"dd.MM.yyyy");
        assert_eq!(with_century(b"'yy' y"), b"'yy' yyyy");
    }
}
