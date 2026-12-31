//! VarFormat and the functions around it, which Visual Basic's Format$,
//! FormatNumber, FormatPercent, FormatCurrency, FormatDateTime,
//! MonthName and WeekdayName call: VarTokenizeFormatString turns a
//! format such as "#,##0.00" or "dd/mm/yyyy" into tokens, and
//! VarFormatFromTokens writes a value with them. A format names the
//! digits, separators, parts of a date or characters of a string to
//! write; the locale gives the separators, the names of days and months
//! and the date and time formats. The tokens and what each writes follow
//! Wine's oleaut32/varformat.c (LGPL 2.1 or later); a token's layout is
//! the one Windows' OLEAUT32 gives, which programs may keep.
//!
//! Copyright 2003 Jon Griffiths

use super::model::*;
use super::numparse::{self, NUMPRS_NEG, NUMPRS_STD};
use super::variant::{self, DISP_E_OVERFLOW, DISP_E_TYPEMISMATCH, Out, Val};
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, E_OUTOFMEMORY, S_OK};
use crate::win32::kernel32::{self, NumberStyle};
use crate::win32::nls;

const VT_NULL: u16 = 1;
const VT_DATE: u16 = 7;
const VT_BYREF: u16 = 0x4000;

const TYPE_E_BUFFERTOOSMALL: u32 = 0x8002_8016;

/// VarFormatFromTokens's flag that keeps a value it can't write in the
/// format from being written as text instead.
const VAR_FORMAT_NOSUBSTITUTE: u32 = 0x20;
/// VarBstrFromDate's flags: only the time, only the date.
const VAR_TIMEVALUEONLY: u32 = 0x1;
const VAR_DATEVALUEONLY: u32 = 0x2;
const LOCALE_USE_NLS: u32 = 0x1000_0000;
/// VariantChangeType's flag for NLS's conversions.
const VARIANT_USE_NLS: u32 = 0x80;
const LOCALE_USER_DEFAULT: u32 = 0x400;
/// English (United States), whose separators the numbers are read with.
const LCID_US: u32 = 0x409;

// The LCTYPEs read here.
const LOCALE_SDECIMAL: u32 = 0x0E;
const LOCALE_STHOUSAND: u32 = 0x0F;
const LOCALE_SCURRENCY: u32 = 0x14;
const LOCALE_SDATE: u32 = 0x1D;
const LOCALE_STIME: u32 = 0x1E;
const LOCALE_S1159: u32 = 0x28;
const LOCALE_S2359: u32 = 0x29;
const LOCALE_SDAYNAME1: u32 = 0x2A;
const LOCALE_SABBREVDAYNAME1: u32 = 0x31;
const LOCALE_SMONTHNAME1: u32 = 0x38;
const LOCALE_SABBREVMONTHNAME1: u32 = 0x44;
const LOCALE_SNEGATIVESIGN: u32 = 0x51;
const LOCALE_IFIRSTDAYOFWEEK: u32 = 0x100C;
const LOCALE_IFIRSTWEEKOFYEAR: u32 = 0x100D;

// The format's types.
const FMT_TYPE_UNKNOWN: u8 = 0;
const FMT_TYPE_GENERAL: u8 = 1;
const FMT_TYPE_NUMBER: u8 = 2;
const FMT_TYPE_DATE: u8 = 3;
const FMT_TYPE_STRING: u8 = 4;

/// The tokens of an empty format: write the value as text.
const FMT_TO_STRING: u8 = 0;

// A string section's flags.
const FMT_FLAG_LT: u8 = 0x1;
const FMT_FLAG_GT: u8 = 0x2;
const FMT_FLAG_RTL: u8 = 0x4;

// A number section's flags.
const FMT_FLAG_PERCENT: u8 = 0x1;
const FMT_FLAG_EXPONENT: u8 = 0x2;
const FMT_FLAG_THOUSANDS: u8 = 0x4;
const FMT_FLAG_BOOL: u8 = 0x20;

/// The size of the header (the size, the type and the starts of the
/// four sections) and of a section's header.
const HEADER: usize = 6;
const SECTION: usize = 5;

// The tokens.
const FMT_GEN_COPY: u8 = 0x00;
const FMT_GEN_INLINE: u8 = 0x01;
const FMT_GEN_END: u8 = 0x02;
const FMT_DATE_TIME_SEP: u8 = 0x03;
const FMT_DATE_DATE_SEP: u8 = 0x04;
const FMT_DATE_GENERAL: u8 = 0x05;
const FMT_DATE_QUARTER: u8 = 0x06;
const FMT_DATE_TIME_SYS: u8 = 0x07;
const FMT_DATE_DAY: u8 = 0x08;
const FMT_DATE_DAY_0: u8 = 0x09;
const FMT_DATE_DAY_SHORT: u8 = 0x0A;
const FMT_DATE_DAY_LONG: u8 = 0x0B;
const FMT_DATE_SHORT: u8 = 0x0C;
const FMT_DATE_LONG: u8 = 0x0D;
const FMT_DATE_MEDIUM: u8 = 0x0E;
const FMT_DATE_DAY_WEEK: u8 = 0x0F;
const FMT_DATE_WEEK_YEAR: u8 = 0x10;
const FMT_DATE_MON: u8 = 0x11;
const FMT_DATE_MON_0: u8 = 0x12;
const FMT_DATE_MON_SHORT: u8 = 0x13;
const FMT_DATE_MON_LONG: u8 = 0x14;
const FMT_DATE_YEAR_DOY: u8 = 0x15;
const FMT_DATE_YEAR_0: u8 = 0x16;
const FMT_DATE_YEAR_LONG: u8 = 0x18;
const FMT_DATE_MIN: u8 = 0x1A;
const FMT_DATE_MIN_0: u8 = 0x1B;
const FMT_DATE_SEC: u8 = 0x1C;
const FMT_DATE_SEC_0: u8 = 0x1D;
const FMT_DATE_HOUR: u8 = 0x1E;
const FMT_DATE_HOUR_0: u8 = 0x1F;
const FMT_DATE_HOUR_12: u8 = 0x20;
const FMT_DATE_HOUR_12_0: u8 = 0x21;
const FMT_DATE_TIME_UNK2: u8 = 0x23;
const FMT_DATE_AMPM_SYS1: u8 = 0x2E;
const FMT_DATE_AMPM_UPPER: u8 = 0x2F;
const FMT_DATE_A_UPPER: u8 = 0x30;
const FMT_DATE_AMPM_SYS2: u8 = 0x31;
const FMT_DATE_AMPM_LOWER: u8 = 0x32;
const FMT_DATE_A_LOWER: u8 = 0x33;
const FMT_NUM_COPY_ZERO: u8 = 0x34;
const FMT_NUM_COPY_SKIP: u8 = 0x35;
const FMT_NUM_DECIMAL: u8 = 0x36;
const FMT_NUM_EXP_POS_U: u8 = 0x37;
const FMT_NUM_EXP_NEG_U: u8 = 0x38;
const FMT_NUM_EXP_POS_L: u8 = 0x39;
const FMT_NUM_EXP_NEG_L: u8 = 0x3A;
const FMT_NUM_CURRENCY: u8 = 0x3B;
const FMT_NUM_TRUE_FALSE: u8 = 0x3D;
const FMT_NUM_YES_NO: u8 = 0x3E;
const FMT_NUM_ON_OFF: u8 = 0x3F;
const FMT_STR_COPY_SPACE: u8 = 0x40;
const FMT_STR_COPY_SKIP: u8 = 0x41;

/// The named formats, by their names, the tokens each stands for.
const NAMED: [(&str, &[u8]); 16] = [
    (
        "Currency",
        &[
            0x26,
            FMT_TYPE_NUMBER,
            6,
            0x12,
            0,
            0,
            FMT_FLAG_THOUSANDS,
            0xcc,
            0,
            1,
            2,
            FMT_NUM_CURRENCY,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_GEN_END,
            FMT_FLAG_THOUSANDS,
            0xcc,
            0,
            1,
            2,
            FMT_GEN_INLINE,
            1,
            b'(',
            0,
            FMT_NUM_CURRENCY,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_GEN_INLINE,
            1,
            b')',
            0,
            FMT_GEN_END,
        ],
    ),
    (
        "Fixed",
        &[
            0x11,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            0,
            0,
            0,
            1,
            2,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_GEN_END,
        ],
    ),
    (
        "General Date",
        &[
            0x0a,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_GENERAL,
            FMT_GEN_END,
        ],
    ),
    ("General Number", &[6, FMT_TYPE_GENERAL, 6, 0, 0, 0]),
    (
        "Long Date",
        &[
            0x0a,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_LONG,
            FMT_GEN_END,
        ],
    ),
    (
        "Long Time",
        &[
            0x0a,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_TIME_SYS,
            FMT_GEN_END,
        ],
    ),
    (
        "Medium Date",
        &[
            0x0a,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_MEDIUM,
            FMT_GEN_END,
        ],
    ),
    (
        "Medium Time",
        &[
            0x11,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_HOUR_12_0,
            FMT_DATE_TIME_SEP,
            FMT_DATE_MIN_0,
            FMT_GEN_INLINE,
            1,
            b' ',
            0,
            FMT_DATE_AMPM_SYS1,
            FMT_GEN_END,
        ],
    ),
    (
        "On/Off",
        &[
            0x0d,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_BOOL,
            0,
            0,
            0,
            0,
            FMT_NUM_ON_OFF,
            FMT_GEN_END,
        ],
    ),
    (
        "Percent",
        &[
            0x15,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_PERCENT,
            1,
            0,
            1,
            2,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_GEN_INLINE,
            1,
            b'%',
            0,
            FMT_GEN_END,
        ],
    ),
    (
        "Scientific",
        &[
            0x13,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_EXPONENT,
            0,
            0,
            1,
            2,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_NUM_EXP_POS_U,
            2,
            FMT_GEN_END,
        ],
    ),
    (
        "Short Date",
        &[
            0x0a,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_SHORT,
            FMT_GEN_END,
        ],
    ),
    (
        "Short Time",
        &[
            0x0c,
            FMT_TYPE_DATE,
            3,
            0,
            0,
            0,
            0,
            0,
            FMT_DATE_TIME_UNK2,
            FMT_DATE_TIME_SEP,
            FMT_DATE_MIN_0,
            FMT_GEN_END,
        ],
    ),
    (
        "Standard",
        &[
            0x11,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_THOUSANDS,
            0,
            0,
            1,
            2,
            FMT_NUM_COPY_ZERO,
            1,
            FMT_NUM_DECIMAL,
            FMT_NUM_COPY_ZERO,
            2,
            FMT_GEN_END,
        ],
    ),
    (
        "True/False",
        &[
            0x0d,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_BOOL,
            0,
            0,
            0,
            0,
            FMT_NUM_TRUE_FALSE,
            FMT_GEN_END,
        ],
    ),
    (
        "Yes/No",
        &[
            0x0d,
            FMT_TYPE_NUMBER,
            6,
            0,
            0,
            0,
            FMT_FLAG_BOOL,
            0,
            0,
            0,
            0,
            FMT_NUM_YES_NO,
            FMT_GEN_END,
        ],
    ),
];

fn ascii(units: &[u16], i: usize) -> u8 {
    match units.get(i) {
        Some(&c) if c < 0x80 => c as u8,
        Some(_) => 0x80,
        None => 0,
    }
}

/// Whether the format at `i` starts with `word`, in any case.
fn starts_nocase(f: &[u16], i: usize, word: &[u8]) -> bool {
    word.iter()
        .enumerate()
        .all(|(k, &w)| ascii(f, i + k).eq_ignore_ascii_case(&w))
}

fn starts(f: &[u16], i: usize, word: &[u8]) -> bool {
    word.iter().enumerate().all(|(k, &w)| ascii(f, i + k) == w)
}

/// VarTokenizeFormatString's work: the tokens of `format`, at most
/// `room` bytes (255 at most), the day and week that start the year's
/// weeks put in those tokens that need them. Each section of the format
/// (up to four, apart by ';') has a header and its tokens; a character
/// that is no token's is copied as it is.
fn tokenize(format: &[u16], room: usize, first_day: u8, first_week: u8) -> Result<Vec<u8>, u32> {
    let mut room = room.min(255) as i32;
    let mut need = |n: i32| {
        room -= n;
        if room < 0 {
            Err(TYPE_E_BUFFERTOOSMALL)
        } else {
            Ok(())
        }
    };
    if format.is_empty() {
        need(1)?;
        return Ok(vec![FMT_TO_STRING]);
    }
    let name = String::from_utf16_lossy(format);
    if let Some((_, tokens)) = NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
        need(tokens[0] as i32)?;
        return Ok(tokens.to_vec());
    }
    const OPEN_COPY: u32 = 1;
    const WROTE_DECIMAL: u32 = 2;
    const SEEN_HOURS: u32 = 4;
    const WROTE_MINUTES: u32 = 8;
    need((HEADER + SECTION) as i32)?;
    let mut out = vec![0u8; HEADER + SECTION];
    let mut section = HEADER;
    out[2] = HEADER as u8;
    let mut number = 0usize;
    let mut state = 0u32;
    let mut last_hours: Option<usize> = None;
    let could_be = |out: &[u8], number: usize, kind: u8| {
        (number == 0 && out[1] == FMT_TYPE_UNKNOWN) || out[1] == kind
    };
    let f = format;
    let mut i = 0;
    while i < f.len() && f[i] != 0 {
        let c = ascii(f, i);
        if c == b';' {
            while ascii(f, i) == b';' {
                number += 1;
                if number > 3 {
                    return Err(E_INVALIDARG);
                }
                i += 1;
            }
            if ascii(f, i) != 0 {
                need((1 + SECTION) as i32)?;
                out.push(FMT_GEN_END);
                out[2 + number] = out.len() as u8;
                section = out.len();
                out.extend([0; SECTION]);
                state = 0;
                last_hours = None;
            }
        } else if c == b'\\' {
            if ascii(f, i + 1) != 0 {
                need(3)?;
                i += 1;
                out.extend([FMT_GEN_COPY, i as u8, 1]);
                state |= OPEN_COPY;
            } else {
                state &= !OPEN_COPY;
            }
            i += 1;
        } else if c == b'"' {
            // A quoted literal; "" is nothing.
            if ascii(f, i + 1) == 0 {
                i += 1;
            } else if ascii(f, i + 1) == b'"' {
                i += 2;
            } else {
                i += 1;
                let start = i;
                while ascii(f, i) != 0 && ascii(f, i) != b'"' {
                    i += 1;
                }
                need(3)?;
                out.extend([FMT_GEN_COPY, start as u8, (i - start) as u8]);
                if ascii(f, i) == b'"' {
                    i += 1;
                }
            }
            state &= !OPEN_COPY;
        } else if (c == b'0' || c == b'#') && could_be(&out, number, FMT_TYPE_NUMBER) {
            out[1] = FMT_TYPE_NUMBER;
            need(2)?;
            let mut n = 0u8;
            while ascii(f, i) == c {
                n = n.wrapping_add(1);
                i += 1;
            }
            out.extend([
                if c == b'0' {
                    FMT_NUM_COPY_ZERO
                } else {
                    FMT_NUM_COPY_SKIP
                },
                n,
            ]);
            if state & WROTE_DECIMAL != 0 {
                out[section + 4] = out[section + 4].wrapping_add(n);
            } else {
                out[section + 3] = out[section + 3].wrapping_add(n);
            }
            state &= !OPEN_COPY;
        } else if c == b'.' && could_be(&out, number, FMT_TYPE_NUMBER) && state & WROTE_DECIMAL == 0
        {
            out[1] = FMT_TYPE_NUMBER;
            need(1)?;
            out.push(FMT_NUM_DECIMAL);
            state |= WROTE_DECIMAL;
            state &= !OPEN_COPY;
            i += 1;
        } else if (c == b'e' || c == b'E')
            && matches!(ascii(f, i + 1), b'-' | b'+')
            && out[1] == FMT_TYPE_NUMBER
        {
            out[section] |= FMT_FLAG_EXPONENT;
            need(2)?;
            let plus = ascii(f, i + 1) == b'+';
            out.push(match (c == b'e', plus) {
                (true, true) => FMT_NUM_EXP_POS_L,
                (true, false) => FMT_NUM_EXP_NEG_L,
                (false, true) => FMT_NUM_EXP_POS_U,
                (false, false) => FMT_NUM_EXP_NEG_U,
            });
            i += 2;
            let mut n = 0u8;
            while ascii(f, i) == b'0' {
                n = n.wrapping_add(1);
                i += 1;
            }
            out.push(n);
        } else if c == b',' && out[1] == FMT_TYPE_NUMBER {
            out[section] |= FMT_FLAG_THOUSANDS;
            i += 1;
            state &= !OPEN_COPY;
        } else if c == b'/' && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            out.push(FMT_DATE_DATE_SEP);
            i += 1;
            state &= !OPEN_COPY;
        } else if c == b':' && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            out.push(FMT_DATE_TIME_SEP);
            i += 1;
            state &= !OPEN_COPY;
        } else if (c == b'a' || c == b'A') && starts_nocase(f, i, b"AMPM") {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 4;
            out.push(if starts(f, i, b"ampm") {
                FMT_DATE_AMPM_SYS2
            } else {
                FMT_DATE_AMPM_SYS1
            });
            twelve_hours(&mut out, last_hours);
        } else if (c == b'a' || c == b'A')
            && ascii(f, i + 1) == b'/'
            && matches!(ascii(f, i + 2), b'p' | b'P')
        {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 3;
            out.push(if c == b'a' {
                FMT_DATE_A_LOWER
            } else {
                FMT_DATE_A_UPPER
            });
            twelve_hours(&mut out, last_hours);
        } else if c == b'a' && starts(f, i, b"am/pm") {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 5;
            out.push(FMT_DATE_AMPM_LOWER);
            twelve_hours(&mut out, last_hours);
        } else if c == b'A' && starts(f, i, b"AM/PM") {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 5;
            out.push(FMT_DATE_AMPM_UPPER);
            twelve_hours(&mut out, last_hours);
        } else if (c == b'c' || c == b'C') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 1;
            out.push(FMT_DATE_GENERAL);
        } else if (c == b'd' || c == b'D') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            let mut count = 0u8;
            while matches!(ascii(f, i), b'd' | b'D') && count < 7 {
                i += 1;
                count += 1;
            }
            need(1)?;
            out.push(FMT_DATE_DAY + count - 1);
            state &= !(OPEN_COPY | SEEN_HOURS);
        } else if (c == b'h' || c == b'H') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 1;
            last_hours = Some(out.len());
            if matches!(ascii(f, i), b'h' | b'H') {
                i += 1;
                out.push(FMT_DATE_HOUR_0);
            } else {
                out.push(FMT_DATE_HOUR);
            }
            state &= !OPEN_COPY;
            state |= SEEN_HOURS;
        } else if (c == b'm' || c == b'M') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            let mut count = 0u8;
            while matches!(ascii(f, i), b'm' | b'M') && count < 5 {
                i += 1;
                count += 1;
            }
            need(1)?;
            if count <= 2 && state & SEEN_HOURS != 0 && state & WROTE_MINUTES == 0 {
                // Minutes after hours, once; months after that.
                out.push(if count == 2 {
                    FMT_DATE_MIN_0
                } else {
                    FMT_DATE_MIN
                });
                state |= WROTE_MINUTES;
            } else {
                out.push(FMT_DATE_MON + count - 1);
            }
            state &= !OPEN_COPY;
        } else if (c == b'n' || c == b'N') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 1;
            if matches!(ascii(f, i), b'n' | b'N') {
                i += 1;
                out.push(FMT_DATE_MIN_0);
            } else {
                out.push(FMT_DATE_MIN);
            }
            state &= !OPEN_COPY;
        } else if (c == b'q' || c == b'Q') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            out.push(FMT_DATE_QUARTER);
            i += 1;
            state &= !OPEN_COPY;
        } else if (c == b's' || c == b'S') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            need(1)?;
            i += 1;
            if matches!(ascii(f, i), b's' | b'S') {
                i += 1;
                out.push(FMT_DATE_SEC_0);
            } else {
                out.push(FMT_DATE_SEC);
            }
            state &= !OPEN_COPY;
        } else if (c == b't' || c == b'T') && starts_nocase(f, i, b"ttttt") {
            out[1] = FMT_TYPE_DATE;
            i += 5;
            need(1)?;
            out.push(FMT_DATE_TIME_SYS);
            state &= !OPEN_COPY;
        } else if (c == b'w' || c == b'W') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            i += 1;
            if matches!(ascii(f, i), b'w' | b'W') {
                need(3)?;
                i += 1;
                out.extend([FMT_DATE_WEEK_YEAR, first_day, first_week]);
            } else {
                need(2)?;
                out.extend([FMT_DATE_DAY_WEEK, first_day]);
            }
            state &= !OPEN_COPY;
        } else if (c == b'y' || c == b'Y') && could_be(&out, number, FMT_TYPE_DATE) {
            out[1] = FMT_TYPE_DATE;
            let mut count = 0u8;
            while matches!(ascii(f, i), b'y' | b'Y') && count < 5 {
                i += 1;
                count += 1;
            }
            if count == 3 {
                // "yyy" is "yy" and a "y".
                count = 2;
                i -= 1;
            }
            need(1)?;
            out.push(FMT_DATE_YEAR_DOY + count - 1);
            state &= !OPEN_COPY;
        } else if (c == b'@' || c == b'&') && could_be(&out, number, FMT_TYPE_STRING) {
            out[1] = FMT_TYPE_STRING;
            need(2)?;
            let mut n = 0u8;
            while ascii(f, i) == c {
                n = n.wrapping_add(1);
                i += 1;
            }
            out[section + 3] = out[section + 3].wrapping_add(n);
            out.extend([
                if c == b'@' {
                    FMT_STR_COPY_SPACE
                } else {
                    FMT_STR_COPY_SKIP
                },
                n,
            ]);
            state &= !OPEN_COPY;
        } else if (c == b'<' || c == b'>') && could_be(&out, number, FMT_TYPE_STRING) {
            out[1] = FMT_TYPE_STRING;
            out[section] |= if c == b'<' { FMT_FLAG_LT } else { FMT_FLAG_GT };
            i += 1;
            state &= !OPEN_COPY;
        } else if c == b'!' && could_be(&out, number, FMT_TYPE_STRING) {
            out[1] = FMT_TYPE_STRING;
            out[section] |= FMT_FLAG_RTL;
            i += 1;
            state &= !OPEN_COPY;
        } else {
            // A literal; '%' in a number's format also multiplies it by
            // 100.
            if c == b'%' && out[1] == FMT_TYPE_NUMBER {
                out[section] |= FMT_FLAG_PERCENT;
            }
            if state & OPEN_COPY != 0 {
                let last = out.len() - 1;
                out[last] = out[last].wrapping_add(1);
            } else {
                need(3)?;
                out.extend([FMT_GEN_COPY, i as u8, 1]);
                state |= OPEN_COPY;
            }
            i += 1;
        }
    }
    out.push(FMT_GEN_END);
    out[0] = out.len() as u8;
    Ok(out)
}

/// An AM/PM marker makes the hours before it 12-hour ones.
fn twelve_hours(out: &mut [u8], last_hours: Option<usize>) {
    if let Some(at) = last_hours {
        out[at] += 2;
    }
}

/// The start of the section `k` of the tokens: positive, negative, zero,
/// null, each the first's if it has none.
fn section(tokens: &[u8], k: usize) -> usize {
    let start = tokens.get(2 + k).copied().unwrap_or(0);
    if start != 0 {
        start as usize
    } else {
        tokens[2] as usize
    }
}

const POSITIVE: usize = 0;
const NEGATIVE: usize = 1;
const ZERO: usize = 2;
const NULL: usize = 3;

/// The tokens read one at a time, a read past their end an error.
struct Reader<'a> {
    tokens: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&self, k: usize) -> Result<u8, u32> {
        if self.at > self.tokens[0] as usize {
            return Err(E_INVALIDARG);
        }
        self.tokens.get(self.at + k).copied().ok_or(E_INVALIDARG)
    }
}

/// The locale's text of `lctype`, or `default`.
fn locale(cpu: &Cpu, lcid: u32, lctype: u32, default: &str) -> Vec<u16> {
    kernel32::locale_text(cpu, lcid, lctype).unwrap_or_else(|| default.encode_utf16().collect())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// The text of `v` as VariantChangeTypeEx gives it.
fn as_text(cpu: &mut Cpu, v: &Val, given: u16, lcid: u32, flags: u32) -> Result<Vec<u16>, u32> {
    match change_value(cpu, v, given, VT_BSTR, flags, lcid)? {
        Out::Str(s) => Ok(s),
        _ => Err(DISP_E_TYPEMISMATCH),
    }
}

/// VariantChangeTypeEx of the value `v` of the type `given` with the
/// locale `lcid`: variant.rs's change, and a date to or from its text,
/// which needs the locale's formats. A text that is a number, such as
/// "35074", is no date, and a locale that isn't there is E_FAIL both ways
/// (`fixtures/probe-oleaut32-date`).
pub(super) fn change_value(
    cpu: &mut Cpu,
    v: &Val,
    given: u16,
    vt: u16,
    flags: u32,
    lcid: u32,
) -> Result<Out, u32> {
    if let (Val::Date(d), VT_BSTR) = (v, vt) {
        // VariantChangeType's flags aren't VarBstrFromDate's: the bits
        // of VAR_TIMEVALUEONLY and VAR_DATEVALUEONLY are its
        // VARIANT_NOVALUEPROP and VARIANT_ALPHABOOL, which say nothing
        // about dates (Microsoft's VariantChangeType page). Only
        // VARIANT_USE_NLS goes on, as LOCALE_USE_NLS, the way Wine's
        // VariantChangeType passes it; no probe has checked that yet.
        let use_nls = if flags & VARIANT_USE_NLS != 0 {
            LOCALE_USE_NLS
        } else {
            0
        };
        return date_text(cpu, *d, lcid, use_nls).map(Out::Str);
    }
    if let (Val::Str(s), VT_DATE) = (v, vt) {
        return variant::date_from_units(cpu, s, lcid, 0)
            .map(|date| Out::Bits(VT_DATE, date.to_bits()));
    }
    variant::change_typed(v, given, vt, flags)
}

/// VarBstrFromDate's text of `date`: the locale's short date, then its
/// time, without the time at midnight or the date on 30 December 1899
/// (with LOCALE_USE_NLS both), or only one with VAR_TIMEVALUEONLY or
/// VAR_DATEVALUEONLY. E_INVALIDARG for a date outside 100 to 9999, and
/// E_FAIL for a locale that isn't there (`fixtures/probe-oleaut32-date`,
/// "written").
pub(super) fn date_text(cpu: &Cpu, date: f64, lcid: u32, mut flags: u32) -> Result<Vec<u16>, u32> {
    let st = variant::date_to_system_time(date).ok_or(E_INVALIDARG)?;
    let mut lcid = variant::date_lcid(lcid);
    if nls::locale_of(cpu, lcid).is_none() {
        // Windows has formats for another country's locale of a language,
        // such as English (Canada). There is no table of them here, so the
        // user's stand in.
        if nls::by_lcid(lcid & 0x3FF | 1 << 10).is_none() {
            return Err(super::font::E_FAIL);
        }
        lcid = LOCALE_USER_DEFAULT;
    }
    if flags & LOCALE_USE_NLS != 0 {
        flags &= !(VAR_TIMEVALUEONLY | VAR_DATEVALUEONLY);
    } else {
        let whole = date.trunc();
        if whole == 0.0 {
            flags |= VAR_TIMEVALUEONLY;
        } else if date - whole < 1e-12 && date - whole > -1e-12 {
            flags |= VAR_DATEVALUEONLY;
        }
    }
    let mut text = Vec::new();
    if flags & VAR_TIMEVALUEONLY == 0 {
        text = kernel32::date_text(cpu, lcid, &st, None, false).ok_or(E_INVALIDARG)?;
    }
    if flags & VAR_DATEVALUEONLY == 0 {
        if !text.is_empty() {
            text.push(b' ' as u16);
        }
        text.extend(kernel32::time_text(cpu, lcid, &st, 0).ok_or(E_INVALIDARG)?);
    }
    Ok(text)
}

/// The value as a number's digits: VarParseNumFromStr of its text in
/// English (United States). The digits from the most significant, the
/// power of ten of the last, and whether it is negative.
fn digits_of(cpu: &mut Cpu, v: &Val, given: u16) -> Result<(Vec<u8>, i32, bool), u32> {
    let text = as_text(cpu, v, given, LCID_US, 0)?;
    let p = numparse::parse(&text, NUMPRS_STD, 256).map_err(|(e, _)| e)?;
    let mut digits = p.digits;
    let mut pwr10 = p.pwr10;
    if digits.is_empty() {
        digits.push(0);
        pwr10 = 0;
    }
    Ok((digits, pwr10, p.out_flags & NUMPRS_NEG != 0))
}

/// Write a number with the tokens' number section.
fn format_number(
    cpu: &mut Cpu,
    v: &Val,
    given: u16,
    format: &[u16],
    tokens: &[u8],
    lcid: u32,
) -> Result<Vec<u16>, u32> {
    let mut dig = [0u8; 256];
    let (mut have_int, mut have_frac, mut exponent): (i32, i32, i32) = (0, 0, 0);
    let mut need_int: i32 = 0;
    let mut pad: i32 = 0;
    let negative;
    let truth;
    let sec;
    if matches!(v, Val::Empty | Val::Null) {
        sec = section(tokens, NULL);
        truth = false;
        negative = false;
    } else {
        let (d, pwr10, neg) = digits_of(cpu, v, given)?;
        let n = d.len().min(256);
        dig[..n].copy_from_slice(&d[..n]);
        have_int = n as i32;
        exponent = pwr10;
        negative = neg;
        let zero = have_int == 1 && exponent == 0 && dig[0] == 0;
        if neg {
            sec = section(tokens, NEGATIVE);
            truth = true;
        } else if zero {
            sec = section(tokens, ZERO);
            truth = false;
        } else {
            sec = section(tokens, POSITIVE);
            truth = true;
        }
        let flags = *tokens.get(sec).ok_or(E_INVALIDARG)?;
        need_int = *tokens.get(sec + 3).ok_or(E_INVALIDARG)? as i32;
        let need_frac = *tokens.get(sec + 4).ok_or(E_INVALIDARG)? as i32;
        if flags & FMT_FLAG_PERCENT != 0 && !zero {
            exponent += 2;
        }
        if flags & FMT_FLAG_EXPONENT != 0 {
            // A fixed number of whole digits.
            pad = need_int - have_int;
            exponent -= pad;
            if pad < 0 {
                have_int = need_int;
                have_frac -= pad;
                pad = 0;
            }
        } else {
            pad = exponent.max(-have_int);
            exponent -= pad;
            if pad < 0 {
                have_int += pad;
                have_frac = -pad;
                pad = 0;
            }
            if exponent < 0 && exponent > -256 + have_int + have_frac {
                // Leading zeros of the fraction instead of an exponent.
                let len = (have_int + have_frac) as usize;
                let shift = (-exponent) as usize;
                dig.copy_within(0..len, shift);
                dig[..shift].fill(0);
                have_frac -= exponent;
                exponent = 0;
            }
        }
        if have_frac > need_frac {
            // Rounded half up to the format's decimals.
            let cut = (have_int + need_frac) as usize;
            have_frac = need_frac;
            if dig[cut] >= 5 {
                let mut k = cut as isize - 1;
                while k >= 0 && dig[k as usize] == 9 {
                    dig[k as usize] = 0;
                    k -= 1;
                }
                if k < 0 {
                    dig[0] = 1;
                    if flags & FMT_FLAG_EXPONENT != 0 {
                        exponent += 1;
                    } else {
                        dig[cut] = 0;
                        if exponent < 0 {
                            exponent += 1;
                        } else {
                            have_int += 1;
                        }
                    }
                } else {
                    dig[k as usize] += 1;
                }
            }
            while have_frac > 0 && dig[(have_int + have_frac - 1) as usize] == 0 {
                have_frac -= 1;
            }
        }
    }
    let flags = *tokens.get(sec).ok_or(E_INVALIDARG)?;
    let thousands = if flags & FMT_FLAG_THOUSANDS != 0 {
        locale(cpu, lcid, LOCALE_STHOUSAND, ",")
    } else {
        Vec::new()
    };
    const WROTE_DEC: u32 = 1;
    const WRITE_ON: u32 = 2;
    const WROTE_SIGN: u32 = 4;
    let has_negative = tokens[3] != 0;
    let mut state = 0u32;
    let mut out: Vec<u16> = Vec::new();
    let mut r = Reader {
        tokens,
        at: sec + SECTION,
    };
    let mut d = 0usize;
    let mut position: i32;
    let group = |out: &mut Vec<u16>, position: &mut i32| {
        if flags & FMT_FLAG_THOUSANDS != 0 && *position > 1 {
            *position -= 1;
            if *position % 3 == 0 {
                out.extend(&thousands);
            }
        }
    };
    loop {
        let t = r.byte(0)?;
        if t == FMT_GEN_END {
            break;
        }
        let mut advance = true;
        match t {
            FMT_GEN_COPY => {
                let (at, len) = (r.byte(1)? as usize, r.byte(2)? as usize);
                out.extend(format.get(at..at + len).ok_or(E_INVALIDARG)?);
                r.at += 2;
            }
            FMT_GEN_INLINE => {
                r.at += 2;
                while r.byte(0)? != 0 {
                    out.push(r.byte(0)? as u16);
                    r.at += 1;
                }
            }
            FMT_NUM_YES_NO | FMT_NUM_ON_OFF | FMT_NUM_TRUE_FALSE => {
                if r.byte(1)? != FMT_GEN_END {
                    return Err(E_INVALIDARG);
                }
                let words = match t {
                    FMT_NUM_YES_NO => ["Yes", "No"],
                    FMT_NUM_ON_OFF => ["On", "Off"],
                    _ => ["True", "False"],
                };
                out.extend(wide(if truth { words[0] } else { words[1] }));
            }
            FMT_NUM_DECIMAL => {
                if negative && state & WROTE_SIGN == 0 && !has_negative {
                    // The sign before ".#".
                    out.extend(locale(cpu, lcid, LOCALE_SNEGATIVESIGN, "-"));
                    state |= WROTE_SIGN;
                    advance = false;
                } else {
                    out.extend(locale(cpu, lcid, LOCALE_SDECIMAL, "."));
                    state |= WROTE_DEC;
                }
            }
            FMT_NUM_CURRENCY => out.extend(locale(cpu, lcid, LOCALE_SCURRENCY, "$")),
            FMT_NUM_EXP_POS_U | FMT_NUM_EXP_POS_L | FMT_NUM_EXP_NEG_U | FMT_NUM_EXP_NEG_L => {
                let lower = matches!(t, FMT_NUM_EXP_POS_L | FMT_NUM_EXP_NEG_L);
                out.push(if lower { b'e' } else { b'E' } as u16);
                let width = r.byte(1)? as usize;
                if exponent < 0 {
                    out.push(b'-' as u16);
                } else if matches!(t, FMT_NUM_EXP_POS_L | FMT_NUM_EXP_POS_U) {
                    out.push(b'+' as u16);
                }
                out.extend(wide(&format!("{:0width$}", exponent.unsigned_abs())));
                r.at += 1;
            }
            FMT_NUM_COPY_ZERO | FMT_NUM_COPY_SKIP => {
                if t == FMT_NUM_COPY_ZERO {
                    state |= WRITE_ON;
                }
                let n = r.byte(1)? as i32;
                if state & WROTE_DEC != 0 {
                    let count;
                    if flags & FMT_FLAG_EXPONENT == 0 && exponent < 0 {
                        // Zeros before the fraction's digits.
                        pad = exponent.max(-n);
                        exponent -= pad;
                        count = have_frac.min(n + pad);
                        for _ in 0..-pad {
                            out.push(b'0' as u16);
                        }
                    } else {
                        count = have_frac.min(n);
                    }
                    pad += n - count;
                    have_frac -= count;
                    for _ in 0..count.max(0) {
                        out.push((b'0' + dig[d]) as u16);
                        d += 1;
                    }
                    if t == FMT_NUM_COPY_ZERO {
                        while pad > 0 {
                            out.push(b'0' as u16);
                            pad -= 1;
                        }
                    }
                } else {
                    if negative && state & WROTE_SIGN == 0 && !has_negative {
                        out.extend(locale(cpu, lcid, LOCALE_SNEGATIVESIGN, "-"));
                        state |= WROTE_SIGN;
                        r.at += 0;
                        continue;
                    }
                    position = have_int + pad;
                    if state & WRITE_ON != 0 {
                        position = position.max(need_int);
                    }
                    need_int -= n;
                    let mut count_max = (have_int + pad - need_int).max(0);
                    if state & WRITE_ON != 0 {
                        for _ in 0..(n - count_max).max(0) {
                            out.push(b'0' as u16);
                            group(&mut out, &mut position);
                        }
                    }
                    if t == FMT_NUM_COPY_ZERO
                        || have_int > 1
                        || (have_int > 0 && dig.get(d).is_some_and(|&x| x > 0))
                    {
                        let count = count_max.min(have_int);
                        count_max -= count;
                        have_int -= count;
                        for _ in 0..count.max(0) {
                            state |= WRITE_ON;
                            out.push((b'0' + dig[d]) as u16);
                            d += 1;
                            group(&mut out, &mut position);
                        }
                    }
                    let count = count_max.min(pad);
                    pad -= count;
                    for _ in 0..count.max(0) {
                        out.push(b'0' as u16);
                        group(&mut out, &mut position);
                    }
                }
                r.at += 1;
            }
            _ => return Err(E_INVALIDARG),
        }
        if advance {
            r.at += 1;
        }
    }
    Ok(out)
}

/// The SYSTEMTIME of a UDATE and its day of the year.
type Udate = [u16; 9];

/// The week of the year of `u`, its weeks starting on `first_day` (1 for
/// Sunday to 7) and its first week the one with 1 January (1), the first
/// with four days of the year (2) or the first whole one (3).
fn week_of_year(u: &Udate, first_day: u32, first_week: u32) -> u32 {
    use chrono::{Datelike, NaiveDate};
    let week = |year: i32, day_of_year: u32| -> i64 {
        let jan1 =
            NaiveDate::from_ymd_opt(year, 1, 1).map_or(0, |d| d.weekday().num_days_from_sunday());
        // Days from the start of the week to 1 January.
        let lead = (jan1 as i64 + 1 - first_day as i64).rem_euclid(7);
        let mut w = (day_of_year as i64 - 1 + lead) / 7 + 1;
        if (first_week == 2 && lead >= 4) || (first_week == 3 && lead != 0) {
            w -= 1;
        }
        w
    };
    let w = week(u[0] as i32, u[8] as u32);
    if w > 0 {
        return w as u32;
    }
    // The last week of the year before.
    let year = u[0] as i32 - 1;
    let days = NaiveDate::from_ymd_opt(year, 12, 31).map_or(365, |d| d.ordinal());
    week(year, days).max(1) as u32
}

/// The locale's first day of the week, 1 for Sunday to 7.
fn locale_first_day(cpu: &Cpu, lcid: u32) -> u32 {
    let monday0 = String::from_utf16_lossy(&locale(cpu, lcid, LOCALE_IFIRSTDAYOFWEEK, "6"));
    (monday0.parse::<u32>().unwrap_or(6) + 1) % 7 + 1
}

/// Write a date with the tokens' date section.
fn format_date(
    cpu: &mut Cpu,
    v: &Val,
    given: u16,
    format: &[u16],
    tokens: &[u8],
    lcid: u32,
) -> Result<Vec<u16>, u32> {
    let (date, sec) = if matches!(v, Val::Empty | Val::Null) {
        (0.0, section(tokens, NEGATIVE))
    } else {
        // A text is read as a date in the locale the format is written
        // in, or else as a number that is one: the probe's "format
        // 35074". VarFormat's locale is the user's (Microsoft's VarFormat
        // page, "Remarks"), as VariantChangeType's is.
        let changed = change_value(cpu, v, given, VT_DATE, 0, lcid)
            .or_else(|_| variant::change_typed(v, given, VT_DATE, 0))?;
        let d = match changed {
            Out::Bits(_, b) => f64::from_bits(b),
            _ => return Err(DISP_E_TYPEMISMATCH),
        };
        (d, section(tokens, POSITIVE))
    };
    let u: Udate = variant::udate_of(date).ok_or(E_INVALIDARG)?;
    let (year, month, weekday, day, hour, minute, second) = (
        u[0] as u32,
        u[1] as u32,
        u[2] as u32,
        u[3] as u32,
        u[4] as u32,
        u[5] as u32,
        u[6] as u32,
    );
    let st = [u[0], u[1], u[2], u[3], u[4], u[5], u[6], u[7]];
    let hour12 = match hour {
        0 => 12,
        h if h > 12 => h - 12,
        h => h,
    };
    let num = |n: u32| wide(&n.to_string());
    let num2 = |n: u32| wide(&format!("{n:02}"));
    let mut out: Vec<u16> = Vec::new();
    let mut r = Reader {
        tokens,
        at: sec + SECTION,
    };
    loop {
        let t = r.byte(0)?;
        if t == FMT_GEN_END {
            break;
        }
        let text = match t {
            FMT_GEN_COPY => {
                let (at, len) = (r.byte(1)? as usize, r.byte(2)? as usize);
                r.at += 2;
                format.get(at..at + len).ok_or(E_INVALIDARG)?.to_vec()
            }
            FMT_GEN_INLINE => {
                r.at += 2;
                let mut s = Vec::new();
                while r.byte(0)? != 0 {
                    s.push(r.byte(0)? as u16);
                    r.at += 1;
                }
                s
            }
            FMT_DATE_TIME_SEP => locale(cpu, lcid, LOCALE_STIME, ":"),
            FMT_DATE_DATE_SEP => locale(cpu, lcid, LOCALE_SDATE, "/"),
            FMT_DATE_GENERAL => date_text(cpu, date, lcid, 0)?,
            FMT_DATE_QUARTER => num(month.div_ceil(3)),
            FMT_DATE_TIME_SYS => date_text(cpu, date, lcid, VAR_TIMEVALUEONLY)?,
            FMT_DATE_DAY => num(day),
            FMT_DATE_DAY_0 => num2(day),
            // The names from Monday; the SYSTEMTIME's days from Sunday.
            FMT_DATE_DAY_SHORT => {
                locale(cpu, lcid, LOCALE_SABBREVDAYNAME1 + (weekday + 6) % 7, "?")
            }
            FMT_DATE_DAY_LONG => locale(cpu, lcid, LOCALE_SDAYNAME1 + (weekday + 6) % 7, "?"),
            FMT_DATE_SHORT => {
                kernel32::date_text(cpu, lcid, &st, None, false).ok_or(E_INVALIDARG)?
            }
            FMT_DATE_LONG | FMT_DATE_MEDIUM => {
                kernel32::date_text(cpu, lcid, &st, None, true).ok_or(E_INVALIDARG)?
            }
            FMT_DATE_DAY_WEEK => {
                let first = match r.byte(1)? as u32 {
                    0 => locale_first_day(cpu, lcid),
                    n => n,
                };
                r.at += 1;
                num((weekday + 8 - first) % 7 + 1)
            }
            FMT_DATE_WEEK_YEAR => {
                let first_day = match r.byte(1)? as u32 {
                    0 => locale_first_day(cpu, lcid),
                    n => n,
                };
                let first_week = match r.byte(2)? as u32 {
                    0 => {
                        let w = locale(cpu, lcid, LOCALE_IFIRSTWEEKOFYEAR, "0");
                        String::from_utf16_lossy(&w).parse::<u32>().unwrap_or(0) + 1
                    }
                    n => n,
                };
                r.at += 2;
                num(week_of_year(&u, first_day, first_week))
            }
            FMT_DATE_MON => num(month),
            FMT_DATE_MON_0 => num2(month),
            FMT_DATE_MON_SHORT => locale(cpu, lcid, LOCALE_SABBREVMONTHNAME1 + month - 1, "?"),
            FMT_DATE_MON_LONG => locale(cpu, lcid, LOCALE_SMONTHNAME1 + month - 1, "?"),
            FMT_DATE_YEAR_DOY => num(u[8] as u32),
            FMT_DATE_YEAR_0 => num2(year % 100),
            FMT_DATE_YEAR_LONG => num(year),
            FMT_DATE_MIN => num(minute),
            FMT_DATE_MIN_0 => num2(minute),
            FMT_DATE_SEC => num(second),
            FMT_DATE_SEC_0 => num2(second),
            FMT_DATE_HOUR => num(hour),
            FMT_DATE_HOUR_0 | FMT_DATE_TIME_UNK2 => num2(hour),
            FMT_DATE_HOUR_12 => num(hour12),
            FMT_DATE_HOUR_12_0 => num2(hour12),
            FMT_DATE_AMPM_SYS1 | FMT_DATE_AMPM_SYS2 => {
                let kind = if hour < 12 {
                    LOCALE_S1159
                } else {
                    LOCALE_S2359
                };
                locale(cpu, lcid, kind, "?")
            }
            FMT_DATE_AMPM_UPPER => wide(if hour < 12 { "AM" } else { "PM" }),
            FMT_DATE_A_UPPER => wide(if hour < 12 { "A" } else { "P" }),
            FMT_DATE_AMPM_LOWER => wide(if hour < 12 { "am" } else { "pm" }),
            FMT_DATE_A_LOWER => wide(if hour < 12 { "a" } else { "p" }),
            _ => return Err(E_INVALIDARG),
        };
        out.extend(text);
        r.at += 1;
    }
    Ok(out)
}

/// Write a string with the tokens' string section: its characters in
/// lower case, or upper with '>', where the '@' and '&' are, then the
/// rest. An '@' with no character left writes a space, the first ones
/// when the string is shorter than the '@'s and '&'s.
fn format_string(
    cpu: &mut Cpu,
    v: &Val,
    given: u16,
    format: &[u16],
    tokens: &[u8],
) -> Result<Vec<u16>, u32> {
    let (src, sec) = if matches!(v, Val::Empty | Val::Null) {
        (Vec::new(), section(tokens, NEGATIVE))
    } else {
        let s = as_text(cpu, v, given, LCID_US, 0)?;
        let k = if s.is_empty() { NEGATIVE } else { POSITIVE };
        (s, section(tokens, k))
    };
    let flags = *tokens.get(sec).ok_or(E_INVALIDARG)?;
    let upper = flags & (FMT_FLAG_LT | FMT_FLAG_GT) == FMT_FLAG_GT;
    let case = |c: u16| -> u16 {
        let ch = char::from_u32(c as u32);
        let changed = ch.map(|ch| {
            let mut m = if upper {
                ch.to_uppercase().collect::<Vec<_>>()
            } else {
                ch.to_lowercase().collect()
            };
            if m.len() == 1 { m.pop().unwrap() } else { ch }
        });
        changed.map_or(c, |ch| {
            let mut b = [0u16; 2];
            let e = ch.encode_utf16(&mut b);
            if e.len() == 1 { e[0] } else { c }
        })
    };
    let copy_chars = *tokens.get(sec + 3).ok_or(E_INVALIDARG)? as i32;
    let mut blanks_first = copy_chars - src.len() as i32;
    let mut out = Vec::new();
    let mut s = 0usize;
    let mut r = Reader {
        tokens,
        at: sec + SECTION,
    };
    let mut result = Ok(());
    loop {
        let t = match r.byte(0) {
            Ok(t) => t,
            Err(e) => {
                result = Err(e);
                break;
            }
        };
        if t == FMT_GEN_END {
            break;
        }
        match t {
            FMT_GEN_COPY => {
                let (at, len) = (r.byte(1)? as usize, r.byte(2)? as usize);
                out.extend(format.get(at..at + len).ok_or(E_INVALIDARG)?);
                r.at += 2;
            }
            FMT_STR_COPY_SPACE | FMT_STR_COPY_SKIP => {
                let mut count = r.byte(1)? as i32;
                if t == FMT_STR_COPY_SPACE {
                    while count > 0 && blanks_first > 0 {
                        out.push(b' ' as u16);
                        count -= 1;
                        blanks_first -= 1;
                    }
                }
                while count > 0 && s < src.len() {
                    out.push(case(src[s]));
                    count -= 1;
                    s += 1;
                }
                if t == FMT_STR_COPY_SPACE {
                    for _ in 0..count {
                        out.push(b' ' as u16);
                    }
                }
                r.at += 1;
            }
            _ => {
                result = Err(E_INVALIDARG);
                break;
            }
        }
        r.at += 1;
    }
    out.extend(src[s..].iter().map(|&c| case(c)));
    result.map(|()| out)
}

/// The types VarFormatFromTokens writes as numbers when the format
/// doesn't say.
fn number_type(vt: u16) -> bool {
    matches!(
        vt,
        VT_I1
            | VT_UI1
            | VT_I2
            | VT_UI2
            | VT_I4
            | VT_UI4
            | 20
            | 21
            | 4
            | 5
            | 6
            | 14
            | VT_BOOL
            | VT_INT
            | VT_UINT
    )
}

/// VarFormatFromTokens's text of `v` (of the type `given`): the format's
/// kind, or the value's if it doesn't say, decides how it is written; a
/// value that the format can't take is written as text, unless
/// VAR_FORMAT_NOSUBSTITUTE. None for NULL, which has no text.
fn format_tokens(
    cpu: &mut Cpu,
    v: &Val,
    given: u16,
    format: &[u16],
    tokens: &[u8],
    flags: u32,
    lcid: u32,
) -> Result<Option<Vec<u16>>, u32> {
    if given == VT_NULL {
        return Ok(None);
    }
    let base = given & !VT_BYREF;
    let kind = tokens.get(1).copied().unwrap_or(0);
    if tokens[0] == FMT_TO_STRING || kind == FMT_TYPE_GENERAL {
        return as_text(cpu, v, given, lcid, flags).map(Some);
    }
    let r = if kind == FMT_TYPE_NUMBER || (kind == FMT_TYPE_UNKNOWN && number_type(base)) {
        format_number(cpu, v, given, format, tokens, lcid)
    } else if kind == FMT_TYPE_DATE || (kind == FMT_TYPE_UNKNOWN && base == VT_DATE) {
        format_date(cpu, v, given, format, tokens, lcid)
    } else if kind == FMT_TYPE_STRING || base == VT_BSTR {
        format_string(cpu, v, given, format, tokens)
    } else {
        return Err(E_INVALIDARG);
    };
    match r {
        Err(DISP_E_OVERFLOW | DISP_E_TYPEMISMATCH) if flags & VAR_FORMAT_NOSUBSTITUTE == 0 => {
            as_text(cpu, v, given, lcid, flags).map(Some)
        }
        r => r.map(Some),
    }
}

/// The VARIANT at `at`, its value and type, through VT_BYREF.
fn read_variant(cpu: &mut Cpu, at: u32) -> Result<(Val, u16), u32> {
    if at == 0 || !cpu.bus.guest_probe(at, 16, false) {
        return Err(E_INVALIDARG);
    }
    let given = cpu.bus.guest_read_16(at) & !VT_BYREF;
    let v = variant::value(cpu, at)?;
    Ok((v, given))
}

/// Put a new BSTR of `text` (or NULL for None) at `out`.
fn put_bstr(cpu: &mut Cpu, out: u32, text: Option<Vec<u16>>) -> u32 {
    let s = match text {
        Some(t) => {
            let s = super::alloc(cpu, 0, 2 * t.len() as u32);
            if s == 0 {
                return E_OUTOFMEMORY;
            }
            for (i, c) in t.iter().enumerate() {
                cpu.bus.guest_write_16(s + 2 * i as u32, *c);
            }
            s
        }
        None => 0,
    };
    cpu.bus.guest_write_32(out, s);
    S_OK
}

/// Whether `out` can take a BSTR's pointer, which it then holds NULL.
fn out_ok(cpu: &mut Cpu, out: u32) -> bool {
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return false;
    }
    cpu.bus.guest_write_32(out, 0);
    true
}

/// The zero-ended wide string at `at`, empty for NULL.
fn format_at(cpu: &mut Cpu, at: u32) -> Vec<u16> {
    if at == 0 {
        return Vec::new();
    }
    variant::wide_z(cpu, at).unwrap_or_default()
}

/// VarTokenizeFormatString(format, tokens, size, first_day, first_week,
/// lcid, first_token).
pub fn var_tokenize_format_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[format, to, size, first_day, first_week, _lcid, actual] = args else {
        unreachable!()
    };
    if to == 0 || first_day > 7 || first_week > 3 {
        return Some(E_INVALIDARG);
    }
    let f = format_at(cpu, format);
    let room = (size as i32).max(0) as usize;
    match tokenize(&f, room, first_day as u8, first_week as u8) {
        Ok(tokens) => {
            if !cpu.bus.guest_probe(to, tokens.len(), true) {
                return Some(E_INVALIDARG);
            }
            cpu.bus.guest_write_bytes(to, &tokens);
            if actual != 0 && tokens.len() > 1 && cpu.bus.guest_probe(actual, 4, true) {
                cpu.bus.guest_write_32(actual, tokens[0] as u32);
            } else if actual != 0 && cpu.bus.guest_probe(actual, 4, true) {
                cpu.bus.guest_write_32(actual, FMT_TO_STRING as u32);
            }
            Some(S_OK)
        }
        Err(e) => Some(e),
    }
}

/// VarFormatFromTokens(value, format, tokens, flags, out, lcid).
pub fn var_format_from_tokens(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, format, tokens_at, flags, out, lcid] = args else {
        unreachable!()
    };
    if !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    if value == 0 || tokens_at == 0 || !cpu.bus.guest_probe(tokens_at, 1, false) {
        return Some(E_INVALIDARG);
    }
    let size = cpu.bus.guest_read_8(tokens_at).max(1) as u32;
    let mut tokens = vec![0u8; size.max(HEADER as u32) as usize];
    if !cpu.bus.guest_probe(tokens_at, tokens.len(), false) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_read_bytes(tokens_at, &mut tokens);
    let f = format_at(cpu, format);
    let (v, given) = match read_variant(cpu, value) {
        Ok(r) => r,
        Err(e) => return Some(e),
    };
    match format_tokens(cpu, &v, given, &f, &tokens, flags, lcid) {
        Ok(text) => Some(put_bstr(cpu, out, text)),
        Err(e) => Some(e),
    }
}

/// VarFormat(value, format, first_day, first_week, flags, out): Format$.
pub fn var_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, format, first_day, first_week, flags, out] = args else {
        unreachable!()
    };
    if !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    if first_day > 7 || first_week > 3 {
        return Some(E_INVALIDARG);
    }
    let f = format_at(cpu, format);
    let tokens = match tokenize(&f, 256, first_day as u8, first_week as u8) {
        Ok(t) => t,
        Err(e) => return Some(e),
    };
    let (v, given) = match read_variant(cpu, value) {
        Ok(r) => r,
        Err(e) => return Some(e),
    };
    match format_tokens(cpu, &v, given, &f, &tokens, flags, LOCALE_USER_DEFAULT) {
        Ok(text) => Some(put_bstr(cpu, out, text)),
        Err(e) => Some(e),
    }
}

/// VarFormatDateTime(value, kind, flags, out): FormatDateTime, as the
/// general date (0), the long (1) or short (2) date, or the long (3) or
/// short (4) time.
pub fn var_format_date_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, kind, flags, out] = args else {
        unreachable!()
    };
    if value == 0 || kind > 4 || !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    let name = [
        "General Date",
        "Long Date",
        "Short Date",
        "Long Time",
        "Short Time",
    ][kind as usize];
    let tokens = NAMED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
        .unwrap_or(&[]);
    let (v, given) = match read_variant(cpu, value) {
        Ok(r) => r,
        Err(e) => return Some(e),
    };
    match format_tokens(cpu, &v, given, &[], tokens, flags, LOCALE_USER_DEFAULT) {
        Ok(text) => Some(put_bstr(cpu, out, text)),
        Err(e) => Some(e),
    }
}

/// A tri-state argument of the VarFormatNumber functions: -2 for the
/// locale's choice, -1 for yes, 0 for no.
fn tristate(n: u32) -> Option<bool> {
    match n as i32 {
        -2 => None,
        0 => Some(false),
        _ => Some(true),
    }
}

/// The value as the plain decimal text GetNumberFormat reads ("-1234.5"),
/// times 100 with `percent`.
fn plain_number(cpu: &mut Cpu, v: &Val, given: u16, percent: bool) -> Result<String, u32> {
    let (digits, mut pwr10, negative) = digits_of(cpu, v, given)?;
    if percent {
        pwr10 += 2;
    }
    let mut s = String::new();
    if negative && digits.iter().any(|&d| d != 0) {
        s.push('-');
    }
    let n = digits.len() as i32;
    // The position of the point: after `n + pwr10` digits.
    let point = n + pwr10;
    if point <= 0 {
        s.push_str("0.");
        s.extend(std::iter::repeat_n('0', (-point) as usize));
        s.extend(digits.iter().map(|&d| (b'0' + d) as char));
    } else {
        for k in 0..point.max(n) {
            if k == point {
                s.push('.');
            }
            let d = if k < n { digits[k as usize] } else { 0 };
            s.push((b'0' + d) as char);
        }
    }
    Ok(s)
}

/// What VarFormatNumber, VarFormatPercent and VarFormatCurrency share:
/// the value written as the locale writes numbers or money, with the
/// digits after the point (-1 for the locale's), a leading zero,
/// parentheses for a negative number and groups of digits as asked.
fn format_with(cpu: &mut Cpu, args: &[u32], percent: bool, money: bool) -> Option<u32> {
    let &[value, digits, leading, parens, grouping, _flags, out] = args else {
        unreachable!()
    };
    if value == 0 || !out_ok(cpu, out) || digits as i32 > 9 {
        return Some(E_INVALIDARG);
    }
    let (v, given) = match read_variant(cpu, value) {
        Ok(r) => r,
        Err(e) => return Some(e),
    };
    let text = match plain_number(cpu, &v, given, percent) {
        Ok(t) => t,
        Err(e) => return Some(e),
    };
    let style = NumberStyle {
        digits: ((digits as i32) >= 0).then_some(digits),
        leading_zero: tristate(leading),
        parens: tristate(parens),
        grouping: tristate(grouping),
    };
    let lcid = LOCALE_USER_DEFAULT;
    let Some(mut t) = kernel32::number_text(cpu, lcid, &text, style, money) else {
        return Some(DISP_E_TYPEMISMATCH);
    };
    if percent {
        // The sign goes inside the parentheses.
        if t.last() == Some(&(b')' as u16)) {
            t.insert(t.len() - 1, b'%' as u16);
        } else {
            t.push(b'%' as u16);
        }
    }
    Some(put_bstr(cpu, out, Some(t)))
}

/// VarFormatNumber(value, digits, leading, parens, grouping, flags, out).
pub fn var_format_number(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    format_with(cpu, args, false, false)
}

/// VarFormatPercent: VarFormatNumber of 100 times the value, and '%'.
pub fn var_format_percent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    format_with(cpu, args, true, false)
}

/// VarFormatCurrency: VarFormatNumber as money, with the locale's symbol.
pub fn var_format_currency(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    format_with(cpu, args, false, true)
}

/// VarMonthName(month, abbreviated, flags, out): the locale's name of
/// month 1 to 12.
pub fn var_month_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[month, abbrev, _flags, out] = args else {
        unreachable!()
    };
    if !(1..=12).contains(&(month as i32)) || !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    let base = if abbrev != 0 {
        LOCALE_SABBREVMONTHNAME1
    } else {
        LOCALE_SMONTHNAME1
    };
    let name = locale(cpu, LOCALE_USER_DEFAULT, base + month - 1, "");
    Some(put_bstr(cpu, out, Some(name)))
}

/// VarWeekdayName(day, abbreviated, first_day, flags, out): the locale's
/// name of the day `day` (1 to 7) of a week that starts on `first_day`
/// (1 for Sunday to 7, 0 for the locale's).
pub fn var_weekday_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[day, abbrev, first, _flags, out] = args else {
        unreachable!()
    };
    let (day, first) = (day as i32, first as i32);
    if !(1..=7).contains(&day) || !(0..=7).contains(&first) || !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    let first = if first == 0 {
        locale_first_day(cpu, LOCALE_USER_DEFAULT) as i32
    } else {
        first
    };
    let base = if abbrev != 0 {
        LOCALE_SABBREVDAYNAME1
    } else {
        LOCALE_SDAYNAME1
    };
    // The names start on Monday, day 2 of a week from Sunday.
    let index = (7 + day - 1 + first - 2) % 7;
    let name = locale(cpu, LOCALE_USER_DEFAULT, base + index as u32, "");
    Some(put_bstr(cpu, out, Some(name)))
}

/// VarBstrFromDate(date, lcid, flags, out).
pub fn var_bstr_from_date(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, lcid, flags, out] = args else {
        unreachable!()
    };
    if !out_ok(cpu, out) {
        return Some(E_INVALIDARG);
    }
    let date = f64::from_bits((hi as u64) << 32 | lo as u64);
    match date_text(cpu, date, lcid, flags) {
        Ok(t) => Some(put_bstr(cpu, out, Some(t))),
        Err(e) => Some(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::nls::Win32Locale;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_number_format_has_its_digits_in_its_header() {
        // "#,##0.00": thousands, 1 + 2 whole digits ('#' and '0'
        // counted), 2 decimals; as Windows' tokens are laid out.
        let t = tokenize(&w("#,##0.00"), 255, 0, 0).unwrap();
        assert_eq!(t[1], FMT_TYPE_NUMBER);
        assert_eq!(t[2], HEADER as u8);
        let s = HEADER;
        assert_eq!(t[s] & FMT_FLAG_THOUSANDS, FMT_FLAG_THOUSANDS);
        assert_eq!((t[s + 3], t[s + 4]), (4, 2));
        assert_eq!(*t.last().unwrap(), FMT_GEN_END);
        assert_eq!(t[0] as usize, t.len());
    }

    #[test]
    fn formats_that_do_not_fit_are_refused() {
        assert_eq!(tokenize(&w("0.00"), 5, 0, 0), Err(TYPE_E_BUFFERTOOSMALL));
        assert_eq!(tokenize(&w("a;b;c;d;e"), 255, 0, 0), Err(E_INVALIDARG));
        assert_eq!(tokenize(&[], 255, 0, 0), Ok(vec![FMT_TO_STRING]));
    }

    /// VarFormat's text of the text `text` in a date's format, on a
    /// built-in Windows of the locale `locale`.
    fn text_as_date(text: &str, locale: Win32Locale) -> String {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.os_locale = locale;
        let format = w("yyyy-mm-dd hh:nn");
        let tokens = tokenize(&format, 256, 0, 0).unwrap();
        let v = Val::Str(w(text));
        let lcid = LOCALE_USER_DEFAULT;
        let out = format_tokens(&mut cpu, &v, VT_BSTR, &format, &tokens, 0, lcid);
        String::from_utf16(&out.unwrap().unwrap()).unwrap()
    }

    /// The rows "format" of fixtures/probe-oleaut32-date, from Windows 98
    /// SE. A date's text stayed as it was.
    #[test]
    fn a_text_is_formatted_as_the_date_it_gives() {
        for (text, date) in [
            ("1/10/1996", "1996-01-10 00:00"),
            ("13/2/30", "1930-02-13 00:00"),
            ("35074", "1996-01-10 00:00"),
            ("0", "1899-12-30 00:00"),
            ("8:30 PM", "1899-12-30 20:30"),
            ("1.5", "1899-12-30 01:05"),
            ("13.50", "1899-12-30 13:50"),
            ("1,234", "0234-01-01 00:00"),
            ("10.01.1996", "10.01.1996"),
            ("x", "x"),
        ] {
            assert_eq!(text_as_date(text, Win32Locale::EnUs), date, "{text}");
        }
    }

    /// A text's day and month are in the user's order, as
    /// VariantChangeType reads them: read as English (United States),
    /// this one was 1 October.
    #[test]
    fn a_text_is_read_as_a_date_of_the_users_locale() {
        let date = "1996-01-10 00:00";
        assert_eq!(text_as_date("10.01.1996", Win32Locale::DeDe), date);
    }

    /// VariantChangeTypeEx's text of a date: the rows "text" 0409 and 1234
    /// of fixtures/probe-oleaut32-date. A locale of Windows' that has no
    /// table here isn't one that isn't there: Spanish's modern sort has
    /// the day first, as VarDateFromStr reads it. English (Canada) gets
    /// the user's formats, where Windows has some of its own.
    #[test]
    fn a_dates_text_is_in_the_locales_formats() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let v = Val::Date(35_074.854_456_018_52);
        let mut text =
            |lcid| as_text(&mut cpu, &v, VT_DATE, lcid, 0).map(|t| String::from_utf16(&t).unwrap());
        let us = "1/10/96 8:30:25 PM".to_string();
        assert_eq!(text(0x0409), Ok(us.clone()));
        assert_eq!(text(0x1009), Ok(us));
        assert_eq!(text(0x1234), Err(super::super::font::E_FAIL));
        assert_eq!(text(0x0C0A), text(0x040A));
        assert!(text(0x0C0A).unwrap().starts_with("10/01/"));
    }

    /// A BSTR may hold characters after a NUL (a buffer's rest). The
    /// conversions from a text stop at it, that to a date too.
    #[test]
    fn a_dates_text_ends_at_its_nul() {
        let date = "1996-01-10 00:00";
        assert_eq!(text_as_date("1/10/1996\0rest", Win32Locale::EnUs), date);
    }

    #[test]
    fn hours_before_am_pm_are_twelve_hour_ones() {
        let t = tokenize(&w("h:mm AM/PM"), 255, 0, 0).unwrap();
        let body = &t[HEADER + SECTION..];
        assert_eq!(
            body,
            [
                FMT_DATE_HOUR_12,
                FMT_DATE_TIME_SEP,
                FMT_DATE_MIN_0,
                FMT_GEN_COPY,
                4,
                1,
                FMT_DATE_AMPM_UPPER,
                FMT_GEN_END
            ]
        );
    }

    #[test]
    fn weeks_of_the_year() {
        // 1 January 2000 was a Saturday, day 1; 2 January a Sunday.
        let u = |doy: u16, year: u16| [year, 1, 0, 1, 0, 0, 0, 0, doy];
        assert_eq!(week_of_year(&u(1, 2000), 1, 1), 1);
        assert_eq!(week_of_year(&u(2, 2000), 1, 1), 2);
        // With the first four-day week first, 1 January 2000 is in the
        // last week of 1999 (52).
        assert_eq!(week_of_year(&u(1, 2000), 1, 2), 52);
        assert_eq!(week_of_year(&u(2, 2000), 1, 2), 1);
    }
}
