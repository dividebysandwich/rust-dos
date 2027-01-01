//! VariantCopy and VariantChangeType: copies of VARIANTs, and their
//! values changed to another type. A VARIANT is its VARTYPE at 0 and its
//! value at 8, or with VT_BYREF a pointer to the value there.
//!
//! The changes are those between the numbers, VT_BOOL, VT_BSTR, VT_CY,
//! VT_DECIMAL, VT_DATE as a number and the interfaces, as Wine's
//! oleaut32/variant.c and vartype.c make them (LGPL 2.1 or later): numbers
//! round half to even, a number too big for the type is DISP_E_OVERFLOW,
//! and a BSTR from a real number is C's "%.15G" (R8) or "%.7G" (R4). A
//! string is read as VarParseNumFromStr reads it (numparse.rs). A DECIMAL
//! (decimal.rs) of a real number takes its first 15 significant digits (an
//! R4's 7), and its text has all its decimals. A date's text is the
//! user's locale's short date and time (varformat.rs's VarBstrFromDate);
//! a string isn't read as a date, and it and records give
//! DISP_E_TYPEMISMATCH.
//!
//! Copyright 1998 Jean-Claude Cote
//! Copyright 2003 Jon Griffiths
//! Copyright 2005 Daniel Remenak
//! Copyright 2006 Google (Benjamin Arai)

use super::decimal::{self, Decimal};
use super::model::*;
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, S_OK};
use crate::win32::task::Next;

const VT_NULL: u16 = 1;
const VT_R4: u16 = 4;
const VT_R8: u16 = 5;
const VT_CY: u16 = 6;
const VT_DATE: u16 = 7;
const VT_I8: u16 = 20;
const VT_DECIMAL: u16 = 14;
const VT_UI8: u16 = 21;
const VT_BYREF: u16 = 0x4000;
const VT_ARRAY: u16 = 0x2000;

pub const DISP_E_TYPEMISMATCH: u32 = 0x8002_0005;
pub const DISP_E_BADVARTYPE: u32 = 0x8002_0008;
pub const DISP_E_OVERFLOW: u32 = 0x8002_000A;

/// VariantChangeType's flags: an object's Value property not read, and
/// VT_BOOL as "True" and "False".
const VARIANT_NOVALUEPROP: u32 = 0x01;
const VARIANT_ALPHABOOL: u32 = 0x02;
const VARIANT_LOCALBOOL: u32 = 0x10;

const VARIANT_TRUE: u64 = 0xFFFF;

/// A VARIANT's value, read from the program's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Empty,
    Null,
    Int(i64),
    UInt(u64),
    Real(f64),
    /// A VARIANT_BOOL as it is held: VARIANT_TRUE is -1, but a program
    /// may put any value there, and the arithmetic takes that value (1
    /// is 1 on Windows 98 SE, fixtures/probe-vartest-win98).
    Bool(i16),
    Str(Vec<u16>),
    /// Currency: the value times 10000.
    Cy(i64),
    Date(f64),
    Error(u32),
    /// VT_DISPATCH or VT_UNKNOWN, and the pointer.
    Iface(u16, u32),
    Dec(Decimal),
}

/// The bytes of the value of the type `vt` at `at`, if it can be read.
fn bits(cpu: &mut Cpu, at: u32, size: usize) -> Option<u64> {
    if !cpu.bus.guest_probe(at, size, false) {
        return None;
    }
    let mut b = [0u8; 8];
    cpu.bus.guest_read_bytes(at, &mut b[..size]);
    Some(u64::from_le_bytes(b))
}

/// The value of the VARIANT at `at`: Err with the HRESULT for a type
/// that isn't one or isn't taken.
fn read(cpu: &mut Cpu, at: u32, depth: u32) -> Result<Val, u32> {
    if !cpu.bus.guest_probe(at, 16, false) {
        return Err(E_INVALIDARG);
    }
    let vt = cpu.bus.guest_read_16(at);
    let mut place = at + 8;
    if vt & VT_BYREF != 0 {
        place = cpu.bus.guest_read_32(at + 8);
        if place == 0 {
            return Err(DISP_E_TYPEMISMATCH);
        }
        if vt & !VT_BYREF == VT_VARIANT && depth == 0 {
            return read(cpu, place, 1);
        }
    }
    if vt & VT_ARRAY != 0 {
        return Err(DISP_E_TYPEMISMATCH);
    }
    let base = vt & !VT_BYREF;
    let size = match base {
        VT_EMPTY | VT_NULL => 0,
        VT_I1 | VT_UI1 => 1,
        VT_I2 | VT_UI2 | VT_BOOL => 2,
        VT_I4 | VT_UI4 | VT_INT | VT_UINT | VT_R4 | VT_ERROR | VT_BSTR | VT_DISPATCH
        | VT_UNKNOWN => 4,
        VT_R8 | VT_CY | VT_DATE | VT_I8 | VT_UI8 => 8,
        // A DECIMAL fills the VARIANT, its first field where the type is.
        VT_DECIMAL => {
            let place = if vt & VT_BYREF != 0 { place } else { at };
            return decimal::read(cpu, place).map(Val::Dec);
        }
        // Records, and VT_VARIANT alone, which is no value.
        36 | VT_VARIANT => return Err(DISP_E_TYPEMISMATCH),
        _ => return Err(DISP_E_BADVARTYPE),
    };
    let b = if size > 0 {
        bits(cpu, place, size).ok_or(E_INVALIDARG)?
    } else {
        0
    };
    if base == VT_EMPTY && vt & VT_BYREF != 0 {
        return Err(DISP_E_BADVARTYPE);
    }
    Ok(decode(cpu, base, b))
}

/// The value of the type `base` (no VT_BYREF, VT_ARRAY or VT_DECIMAL)
/// whose bytes are `b`; a BSTR's characters are read from the program.
fn decode(cpu: &mut Cpu, base: u16, b: u64) -> Val {
    match base {
        VT_EMPTY => Val::Empty,
        VT_NULL => Val::Null,
        VT_I1 => Val::Int(b as u8 as i8 as i64),
        VT_UI1 => Val::Int(b as u8 as i64),
        VT_I2 => Val::Int(b as u16 as i16 as i64),
        VT_UI2 => Val::Int(b as u16 as i64),
        VT_I4 | VT_INT => Val::Int(b as u32 as i32 as i64),
        VT_UI4 | VT_UINT => Val::Int(b as u32 as i64),
        VT_I8 => Val::Int(b as i64),
        VT_UI8 => Val::UInt(b),
        VT_R4 => Val::Real(f32::from_bits(b as u32) as f64),
        VT_R8 => Val::Real(f64::from_bits(b)),
        VT_DATE => Val::Date(f64::from_bits(b)),
        VT_CY => Val::Cy(b as i64),
        VT_BOOL => Val::Bool(b as u16 as i16),
        VT_ERROR => Val::Error(b as u32),
        VT_BSTR => Val::Str(bstr_value(cpu, b as u32)),
        _ => Val::Iface(base, b as u32),
    }
}

/// The value of a VARIANT held outside the program's memory, `b` its 16
/// bytes: Err with the HRESULT for VT_BYREF, VT_ARRAY, or a type that
/// isn't one, as `read` gives for a VARIANT in the program's memory.
pub(super) fn of_bytes(cpu: &mut Cpu, b: &[u8; 16]) -> Result<Val, u32> {
    let vt = u16::from_le_bytes([b[0], b[1]]);
    if vt & (VT_BYREF | VT_ARRAY) != 0 {
        return Err(DISP_E_TYPEMISMATCH);
    }
    let value = u64::from_le_bytes(b[8..].try_into().expect("8 bytes"));
    let size = match vt {
        VT_EMPTY | VT_NULL => 0,
        VT_I1 | VT_UI1 => 1,
        VT_I2 | VT_UI2 | VT_BOOL => 2,
        VT_I4 | VT_UI4 | VT_INT | VT_UINT | VT_R4 | VT_ERROR | VT_BSTR | VT_DISPATCH
        | VT_UNKNOWN => 4,
        VT_R8 | VT_CY | VT_DATE | VT_I8 | VT_UI8 => 8,
        VT_DECIMAL => return Decimal::from_bytes(b).map(Val::Dec),
        36 | VT_VARIANT => return Err(DISP_E_TYPEMISMATCH),
        _ => return Err(DISP_E_BADVARTYPE),
    };
    let mask = if size == 8 { u64::MAX } else { (1u64 << (8 * size)) - 1 };
    Ok(decode(cpu, vt, value & mask))
}

/// The value of the VARIANT at `at`, for the built-in DLLs whose methods
/// take one (MSXML's): Err with the HRESULT for a type that isn't one.
pub(crate) fn value(cpu: &mut Cpu, at: u32) -> Result<Val, u32> {
    read(cpu, at, 0)
}

/// `v` as text, as VariantChangeType makes a BSTR of it.
pub(crate) fn text(v: &Val) -> Result<String, u32> {
    match change(v, VT_BSTR, 0)? {
        Out::Str(units) => Ok(String::from_utf16_lossy(&units)),
        _ => Err(DISP_E_TYPEMISMATCH),
    }
}

/// The text of the BSTR `s`, empty for NULL.
pub(crate) fn bstr_text(cpu: &mut Cpu, s: u32) -> String {
    String::from_utf16_lossy(&bstr_units(cpu, s))
}

/// The characters of the BSTR `s`.
pub(super) fn bstr_units(cpu: &mut Cpu, s: u32) -> Vec<u16> {
    if s == 0 {
        return Vec::new();
    }
    let n = super::byte_len(cpu, s) / 2;
    if !cpu.bus.guest_probe(s, 2 * n as usize, false) {
        return Vec::new();
    }
    let mut bytes = vec![0u8; 2 * n as usize];
    cpu.bus.guest_read_bytes(s, &mut bytes);
    let (units, _) = bytes.as_chunks::<2>();
    units.iter().map(|&c| u16::from_le_bytes(c)).collect()
}

/// The characters of the BSTR `s` as a VARIANT's value: its length's
/// worth, as VariantCopy takes them, where a NUL ends them as it ends
/// every BSTR SysAllocString makes; otherwise the characters up to the
/// first NUL. Windows' conversions read the string to its first NUL,
/// so a VARIANT that holds a plain string, which Wine's vartest.c gives
/// VarAbs and VarNot, converts as that string on Windows 98 SE
/// (fixtures/probe-vartest-win98).
pub(super) fn bstr_value(cpu: &mut Cpu, s: u32) -> Vec<u16> {
    let units = bstr_units(cpu, s);
    let end = s.wrapping_add(2 * units.len() as u32);
    if s != 0 && !(cpu.bus.guest_probe(end, 2, false) && cpu.bus.guest_read_16(end) == 0) {
        return wide_z(cpu, s).unwrap_or(units);
    }
    units
}

/// `units` up to the first NUL, where the conversions from a string stop.
fn to_nul(units: &[u16]) -> &[u16] {
    &units[..units.iter().position(|&c| c == 0).unwrap_or(units.len())]
}

/// A number, as the changes between the numeric types take it.
pub(crate) enum Num {
    Int(i128),
    Real(f64),
}

/// A string as a number, as the Var<type>FromStr functions read one:
/// VarParseNumFromStr's parser with all its features (NUMPRS_STD), as
/// Microsoft's page on VarParseNumFromStr says VarI2FromStr reads it.
/// DISP_E_OVERFLOW for what that parser or VarNumFromParseNum says is
/// too big (too many hexadecimal digits, a hexadecimal number past 32
/// bits), else DISP_E_TYPEMISMATCH if it isn't a number.
fn parse_number(units: &[u16]) -> Result<Num, u32> {
    use super::numparse;
    let units = to_nul(units);
    let p = numparse::parse(units, numparse::NUMPRS_STD, 30).map_err(numparse::parse_error)?;
    numparse::number(&p)
}

/// A string as VarR8FromStr reads it: `parse_number`'s number, but one
/// past a double's range is ±infinity, as Windows 98 SE gives "1e400"
/// (fixtures/probe-msxml-dom, "VarR8FromStr" and "VariantChangeType R8").
pub(crate) fn r8_from_str(units: &[u16]) -> Result<f64, u32> {
    use super::numparse;
    let units = to_nul(units);
    let p = numparse::parse(units, numparse::NUMPRS_STD, 30).map_err(numparse::parse_error)?;
    numparse::real(&p)
}

fn number(v: &Val) -> Result<Num, u32> {
    Ok(match v {
        Val::Empty => Num::Int(0),
        Val::Int(i) => Num::Int(*i as i128),
        Val::UInt(u) => Num::Int(*u as i128),
        Val::Bool(b) => Num::Int(*b as i128),
        Val::Real(f) | Val::Date(f) => Num::Real(*f),
        Val::Cy(c) => Num::Real(*c as f64 / 10000.0),
        Val::Dec(d) => match d.whole() {
            Some(i) => Num::Int(i),
            None => Num::Real(d.to_f64()),
        },
        Val::Str(s) => parse_number(s)?,
        _ => return Err(DISP_E_TYPEMISMATCH),
    })
}

/// The integer of `n`, rounded half to even, if it is in `min..=max`.
fn integer(n: Num, min: i128, max: i128) -> Result<i128, u32> {
    let i = match n {
        Num::Int(i) => i,
        Num::Real(f) => {
            let r = f.round_ties_even();
            if !r.is_finite() || r < min as f64 - 1.0 || r > max as f64 + 1.0 {
                return Err(DISP_E_OVERFLOW);
            }
            r as i128
        }
    };
    if i < min || i > max {
        return Err(DISP_E_OVERFLOW);
    }
    Ok(i)
}

fn real(n: Num) -> f64 {
    match n {
        Num::Int(i) => i as f64,
        Num::Real(f) => f,
    }
}

/// C's "%.<precision>G" of `f`.
pub(crate) fn format_g(f: f64, precision: usize) -> String {
    if f == 0.0 {
        return "0".into();
    }
    if !f.is_finite() {
        return if f.is_nan() {
            "NAN".into()
        } else if f > 0.0 {
            "INF".into()
        } else {
            "-INF".into()
        };
    }
    let sci = format!("{:.*e}", precision - 1, f);
    let (mantissa, exponent) = sci.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a number");
    let trim = |s: String| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    };
    if exponent < -4 || exponent >= precision as i32 {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{}E{}{:02}",
            trim(mantissa.to_string()),
            sign,
            exponent.abs()
        )
    } else {
        let decimals = (precision as i32 - 1 - exponent).max(0) as usize;
        trim(format!("{:.*}", decimals, f))
    }
}

fn currency_text(c: i64) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    let whole = a / 10000;
    let fraction = a % 10000;
    if fraction == 0 {
        format!("{sign}{whole}")
    } else {
        let f = format!("{fraction:04}");
        format!("{sign}{whole}.{}", f.trim_end_matches('0'))
    }
}

/// What the destination gets.
pub(crate) enum Out {
    Bits(u16, u64),
    Str(Vec<u16>),
    Iface(u16, u32),
    Dec(Decimal),
}

/// The DECIMAL of `v`: a real number from its first 15 significant
/// digits (a VT_R4's 7, `change_from`), a string read as
/// VarNumFromParseNum makes a DECIMAL of it.
fn to_decimal(v: &Val) -> Result<Decimal, u32> {
    let whole = |i: i128| decimal::from_digits(i < 0, i.unsigned_abs(), 0);
    match v {
        Val::Empty => Ok(Decimal::default()),
        Val::Int(i) => whole(*i as i128),
        Val::UInt(u) => whole(*u as i128),
        Val::Bool(b) => whole(*b as i128),
        Val::Real(f) | Val::Date(f) => decimal::from_f64(*f, 15),
        Val::Cy(c) => Ok(Decimal {
            mantissa: c.unsigned_abs() as u128,
            scale: 4,
            negative: *c < 0,
        }),
        Val::Str(s) => {
            use super::numparse::{self, NUMPRS_STD, Number};
            let p = numparse::parse(to_nul(s), NUMPRS_STD, 30).map_err(numparse::parse_error)?;
            match numparse::value(&p, 1 << VT_DECIMAL)? {
                Number::Dec(d) => Ok(d),
                Number::Bits(..) => Err(DISP_E_TYPEMISMATCH),
            }
        }
        Val::Dec(d) => Ok(*d),
        _ => Err(DISP_E_TYPEMISMATCH),
    }
}

/// The value `v` changed to the type `vt`.
pub(crate) fn change(v: &Val, vt: u16, flags: u32) -> Result<Out, u32> {
    if matches!(v, Val::Null) && vt != VT_NULL && vt != VT_EMPTY {
        return Err(DISP_E_TYPEMISMATCH);
    }
    let int = |min: i128, max: i128| -> Result<u64, u32> {
        // A DECIMAL rounds by all its digits, which a double doesn't
        // hold: 2.50000000000000000001 is 3.
        if let Val::Dec(d) = v {
            return Ok(integer(Num::Int(d.scaled(0)), min, max)? as u64);
        }
        Ok(integer(number(v)?, min, max)? as u64)
    };
    let bits = |b: u64| Ok(Out::Bits(vt, b));
    match vt {
        VT_EMPTY if matches!(v, Val::Null) => Err(DISP_E_TYPEMISMATCH),
        VT_EMPTY => bits(0),
        VT_NULL if matches!(v, Val::Empty | Val::Null) => bits(0),
        VT_NULL => Err(DISP_E_TYPEMISMATCH),
        VT_I1 => bits(int(-128, 127)? & 0xFF),
        VT_UI1 => bits(int(0, 255)?),
        VT_I2 => bits(int(-0x8000, 0x7FFF)? & 0xFFFF),
        VT_UI2 => bits(int(0, 0xFFFF)?),
        VT_I4 | VT_INT => bits(int(i32::MIN as i128, i32::MAX as i128)? & 0xFFFF_FFFF),
        VT_UI4 | VT_UINT => bits(int(0, u32::MAX as i128)?),
        VT_I8 => bits(int(i64::MIN as i128, i64::MAX as i128)?),
        VT_UI8 => bits(int(0, u64::MAX as i128)?),
        VT_BOOL => {
            let b = match v {
                // "True" and "False" in any case, "#TRUE#" and "#FALSE#"
                // in capitals, without white space around; anything else
                // is read as a double. On Windows 98 SE, "0.4", "1e-320"
                // and "1e400" are true, "1e-400" false, and " TRUE " and
                // "#true#" not booleans (fixtures/probe-msxml-dom,
                // "VariantChangeType VT_BOOL").
                Val::Str(s) => {
                    let s = to_nul(s);
                    let t = String::from_utf16_lossy(s);
                    if t.eq_ignore_ascii_case("true") || t == "#TRUE#" {
                        true
                    } else if t.eq_ignore_ascii_case("false") || t == "#FALSE#" {
                        false
                    } else {
                        r8_from_str(s)? != 0.0
                    }
                }
                _ => match number(v)? {
                    Num::Int(i) => i != 0,
                    Num::Real(f) => f != 0.0,
                },
            };
            bits(if b { VARIANT_TRUE } else { 0 })
        }
        VT_R4 => {
            // A string reads as a double first, so that a negative zero
            // keeps its sign: "-0", "(0)" and "0-" are -0 on Windows 98
            // SE (fixtures/probe-msxml-dom, "VarR4FromStr").
            let f = match v {
                Val::Str(s) => match r8_from_str(s)? {
                    f if f.is_infinite() => return Err(DISP_E_OVERFLOW),
                    f => f,
                },
                _ => real(number(v)?),
            };
            if f.is_finite() && f.abs() > f32::MAX as f64 {
                return Err(DISP_E_OVERFLOW);
            }
            bits((f as f32).to_bits() as u64)
        }
        VT_R8 => bits(
            match v {
                Val::Str(s) => r8_from_str(s)?,
                _ => real(number(v)?),
            }
            .to_bits(),
        ),
        VT_DATE => bits(real(number(v)?).to_bits()),
        VT_CY => {
            let c = match (v, number(v)?) {
                // Exactly, as for the integers.
                (Val::Dec(d), _) => d.scaled(4),
                (_, Num::Int(i)) => i.checked_mul(10000).ok_or(DISP_E_OVERFLOW)?,
                (_, Num::Real(f)) => integer(Num::Real(f * 10000.0), i128::MIN, i128::MAX)?,
            };
            if c < i64::MIN as i128 || c > i64::MAX as i128 {
                return Err(DISP_E_OVERFLOW);
            }
            bits(c as i64 as u64)
        }
        VT_ERROR => match v {
            Val::Error(e) => bits(*e as u64),
            _ => Err(DISP_E_TYPEMISMATCH),
        },
        VT_BSTR => {
            let text = match v {
                Val::Empty => String::new(),
                Val::Str(s) => return Ok(Out::Str(s.clone())),
                Val::Int(i) => i.to_string(),
                Val::UInt(u) => u.to_string(),
                Val::Bool(b) if flags & (VARIANT_ALPHABOOL | VARIANT_LOCALBOOL) != 0 => {
                    (if *b != 0 { "True" } else { "False" }).to_string()
                }
                Val::Bool(b) => b.to_string(),
                Val::Real(f) => format_g(*f, 15),
                Val::Cy(c) => currency_text(*c),
                Val::Dec(d) => d.text(),
                _ => return Err(DISP_E_TYPEMISMATCH),
            };
            Ok(Out::Str(text.encode_utf16().collect()))
        }
        VT_DISPATCH => match v {
            Val::Iface(VT_DISPATCH, p) => Ok(Out::Iface(vt, *p)),
            _ => Err(DISP_E_TYPEMISMATCH),
        },
        // An IDispatch is an IUnknown.
        VT_UNKNOWN => match v {
            Val::Iface(_, p) => Ok(Out::Iface(vt, *p)),
            _ => Err(DISP_E_TYPEMISMATCH),
        },
        VT_DECIMAL => Ok(Out::Dec(to_decimal(v)?)),
        36 => Err(DISP_E_TYPEMISMATCH),
        _ => Err(DISP_E_BADVARTYPE),
    }
}

/// A VT_R4's text is "%.7G" of the single value, and its DECIMAL is
/// from its first 7 significant digits.
pub(super) fn change_from(cpu: &mut Cpu, src: u32, vt: u16, flags: u32) -> Result<Out, u32> {
    change_from_in(cpu, src, vt, flags, LOCALE_USER_DEFAULT)
}

/// `change_from` with the locale `lcid` for a date's text.
fn change_from_in(
    cpu: &mut Cpu,
    src: u32,
    vt: u16,
    flags: u32,
    lcid: u32,
) -> Result<Out, u32> {
    let v = read(cpu, src, 0)?;
    let given = cpu.bus.guest_read_16(src) & !VT_BYREF;
    super::varformat::change_value(cpu, &v, given, vt, flags, lcid)
}

/// The locale a VARIANT's date is written in, and VariantChangeType's.
const LOCALE_USER_DEFAULT: u32 = 0x400;

/// `change` of the value `v` of the type `given`, for which a VT_R4
/// counts as its 7 digits.
pub(super) fn change_typed(v: &Val, given: u16, vt: u16, flags: u32) -> Result<Out, u32> {
    if let Val::Real(f) = *v
        && given == VT_R4
    {
        match vt {
            VT_BSTR => return Ok(Out::Str(format_g(f, 7).encode_utf16().collect())),
            VT_DECIMAL => return Ok(Out::Dec(decimal::from_f64(f, 7)?)),
            _ => {}
        }
    }
    change(v, vt, flags)
}

/// Put `out` in the VARIANT at `dest`, after clearing what it held: the
/// calls to make, AddRef of the new interface and Release of the old.
const VT_CLSID: u16 = 72;

/// Whether `vt` is a type a VARIANT can have, as VariantClear and
/// VariantCopy check it: a base type below VT_VOID other than 15 and
/// the 64-bit integers, which OLEAUT32 2.40 doesn't have, or VT_RECORD
/// or VT_CLSID, which VT_ARRAY or VT_BYREF may modify unless it is
/// VT_EMPTY or VT_NULL; never with VT_VECTOR or VT_RESERVED. So Windows
/// 98 SE checks (fixtures/probe-safearray-records).
pub(super) fn valid_type(vt: u16) -> bool {
    let base = vt & 0xFFF;
    let extra = vt & 0xF000;
    if extra & (0x1000 | 0x8000) != 0 {
        return false;
    }
    let known =
        base < VT_VOID && !matches!(base, 15 | VT_I8 | VT_UI8) || base == 36 || base == VT_CLSID;
    known && !(extra & (VT_BYREF | VT_ARRAY) != 0 && base <= 1)
}

pub(super) fn store(cpu: &mut Cpu, dest: u32, out: Out) -> Result<super::safearray::Calls, u32> {
    let mut calls = Vec::new();
    let mut dec = None;
    let (vt, value) = match out {
        Out::Bits(vt, b) => (vt, b),
        Out::Dec(d) => {
            dec = Some(d);
            (VT_DECIMAL, 0)
        }
        Out::Str(units) => {
            let s = super::alloc(cpu, 0, 2 * units.len() as u32);
            if s == 0 {
                return Err(crate::win32::com::E_OUTOFMEMORY);
            }
            for (i, u) in units.iter().enumerate() {
                cpu.bus.guest_write_16(s + 2 * i as u32, *u);
            }
            (VT_BSTR, s as u64)
        }
        Out::Iface(vt, p) => {
            if let Some(m) = crate::win32::ole32::method(cpu, p, 1) {
                calls.push(vec![m, p]);
            }
            (vt, p as u64)
        }
    };
    let old_vt = cpu.bus.guest_read_16(dest);
    let old = cpu.bus.guest_read_32(dest + 8);
    if old_vt & (VT_BYREF | VT_ARRAY) == 0 {
        match old_vt {
            VT_BSTR => super::free(cpu, old),
            VT_DISPATCH | VT_UNKNOWN => {
                if let Some(m) = crate::win32::ole32::method(cpu, old, 2) {
                    calls.push(vec![m, old]);
                }
            }
            // The record is let go of as VariantClear lets go of it, as
            // Microsoft's VariantCopy page (Remarks) says the destination
            // is freed first.
            36 => super::safearray::clear_variant(cpu, dest, &mut calls),
            _ => {}
        }
    }
    cpu.bus.guest_fill(dest, 16, 0);
    match dec {
        // The DECIMAL fills the VARIANT but for the type.
        Some(d) => cpu.bus.guest_write_bytes(dest, &d.to_bytes()),
        None => cpu.bus.guest_write_bytes(dest + 8, &value.to_le_bytes()),
    }
    cpu.bus.guest_write_16(dest, vt);
    Ok(calls)
}

/// VariantChangeType(dest, src, flags, vt).
pub fn variant_change_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dest, src, flags, vt] = args else {
        unreachable!()
    };
    change_type(cpu, dest, src, LOCALE_USER_DEFAULT, flags & 0xFFFF, vt as u16, (0, 0))
}

/// VariantChangeTypeEx(dest, src, lcid, flags, vt): a date's text is in
/// the locale's formats (`fixtures/probe-oleaut32-date`), a number's in
/// those of English (United States) whatever the locale.
pub fn variant_change_type_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dest, src, lcid, flags, vt] = args else {
        unreachable!()
    };
    change_type(cpu, dest, src, lcid, flags & 0xFFFF, vt as u16, (0, 0))
}

/// The types an object's value changes to: VariantChangeType fetches the
/// value, DISPID_VALUE, of a VT_DISPATCH and changes that, as the
/// VarXxFromDisp functions do.
const FROM_DISPATCH: [u16; 15] = [
    VT_I1, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4, VT_UI8, VT_I8, VT_R4, VT_R8, VT_DATE, VT_BOOL,
    VT_BSTR, VT_CY, VT_DECIMAL,
];

/// VariantChangeTypeEx's work. `argerr` is DispGetParam's: where the
/// argument's place `argerr.1` goes when the value can't be changed, 0
/// for nowhere.
pub(super) fn change_type(
    cpu: &mut Cpu,
    dest: u32,
    src: u32,
    lcid: u32,
    flags: u32,
    vt: u16,
    argerr: (u32, u32),
) -> Option<u32> {
    if !cpu.bus.guest_probe(dest, 16, true) || !cpu.bus.guest_probe(src, 16, false) {
        return Some(E_INVALIDARG);
    }
    let given = cpu.bus.guest_read_16(src);
    if !valid_type(given) || !valid_type(vt) {
        return Some(DISP_E_BADVARTYPE);
    }
    // VT_CLSID is a type a VARIANT can have, but nothing changes to or
    // from it.
    if given & 0xFFF == VT_CLSID || vt & 0xFFF == VT_CLSID {
        return Some(DISP_E_BADVARTYPE);
    }
    // Nothing changes to a VT_BYREF type or to VT_VARIANT.
    if vt & VT_BYREF != 0 || vt == VT_VARIANT {
        return Some(DISP_E_TYPEMISMATCH);
    }
    // An array in a VARIANT that a VT_BYREF|VT_VARIANT points to counts
    // as the value.
    let inner = if given == VT_BYREF | VT_VARIANT {
        let p = cpu.bus.guest_read_32(src + 8);
        if cpu.bus.guest_probe(p, 2, false) {
            cpu.bus.guest_read_16(p)
        } else {
            0
        }
    } else {
        given
    };
    if (inner | vt) & VT_ARRAY != 0 {
        return super::safearray::change_array(cpu, dest, src, vt);
    }
    if given & !VT_BYREF == VT_DISPATCH && FROM_DISPATCH.contains(&vt) {
        // VARIANT_NOVALUEPROP keeps the object's Value property from
        // being read, so the object changes to none of these types
        // (Microsoft's VariantChangeType page).
        if flags & VARIANT_NOVALUEPROP != 0 {
            return Some(DISP_E_TYPEMISMATCH);
        }
        let mut object = cpu.bus.guest_read_32(src + 8);
        if given & VT_BYREF != 0 {
            if object == 0 || !cpu.bus.guest_probe(object, 4, false) {
                return Some(DISP_E_TYPEMISMATCH);
            }
            object = cpu.bus.guest_read_32(object);
        }
        if object == 0 {
            return Some(DISP_E_TYPEMISMATCH);
        }
        let vars = vec![
            super::CHANGE_DISPATCH,
            dest,
            object,
            lcid,
            flags,
            vt as u32,
            0,
            argerr.0,
            argerr.1,
        ];
        return crate::win32::task::start(
            cpu,
            crate::win32::task::OLEAUT32_OBJECTS,
            vars,
            D_SCRATCH,
        );
    }
    let result = change_from_in(cpu, src, vt, flags, lcid).and_then(|out| store(cpu, dest, out));
    match result {
        Ok(calls) => crate::win32::ole32::call_list(cpu, S_OK, &calls),
        Err(e) => Some(e),
    }
}

/// CHANGE_DISPATCH's scratch space: IID_NULL, an empty DISPPARAMS and
/// the VARIANT the value comes in.
const D_IID: u32 = 0;
const D_PARAMS: u32 = 16;
const D_VALUE: u32 = 32;
const D_SCRATCH: u32 = 48;

/// CHANGE_DISPATCH: variables the destination, the object, the locale,
/// the flags, the type, the result, and DispGetParam's argerr and place.
/// The object's IDispatch::Invoke gets its
/// DISPID_VALUE, VariantChangeTypeEx changes that into the destination,
/// and VariantClear lets the value go. A null object and a failed
/// Invoke are DISP_E_TYPEMISMATCH, as on Windows 98 SE
/// (fixtures/probe-fontdisp-win98).
pub fn change_dispatch_step(cpu: &mut Cpu, t: &mut crate::win32::task::Task, value: u32) -> Next {
    let s = t.scratch;
    let (dest, object, lcid, flags, vt) = (t.var(1), t.var(2), t.var(3), t.var(4), t.var(5));
    match t.step {
        0 => {
            let Some(invoke) = crate::win32::ole32::method(cpu, object, 6) else {
                return dispatch_done(cpu, t, DISP_E_TYPEMISMATCH);
            };
            let call = [object, 0, s + D_IID, lcid, 2, s + D_PARAMS, s + D_VALUE, 0, 0];
            Next::call(invoke, &call, 1)
        }
        1 => {
            if value >> 31 != 0 {
                return dispatch_done(cpu, t, DISP_E_TYPEMISMATCH);
            }
            let change = super::address_of("VariantChangeTypeEx");
            Next::call(change, &[dest, s + D_VALUE, lcid, flags, vt], 2)
        }
        2 => {
            t.set(6, value);
            let clear = super::address_of("VariantClear");
            Next::call(clear, &[s + D_VALUE], 3)
        }
        _ => {
            let hr = t.var(6);
            dispatch_done(cpu, t, hr)
        }
    }
}

/// CHANGE_DISPATCH's end: a value that couldn't be changed, a failed
/// Invoke included, puts the argument's place in DispGetParam's argerr.
fn dispatch_done(cpu: &mut Cpu, t: &crate::win32::task::Task, hr: u32) -> Next {
    let argerr = t.var(7);
    if hr == DISP_E_TYPEMISMATCH && argerr != 0 {
        crate::win32::com::write_out(cpu, argerr, t.var(8));
    }
    Next::Done(hr)
}

/// VariantCopy(dest, src): a BSTR copied, an interface with a reference
/// added, an array copied with its elements, a VT_BYREF pointer as it
/// is.
pub fn variant_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dest, src] = args else { unreachable!() };
    if !cpu.bus.guest_probe(dest, 16, true) || !cpu.bus.guest_probe(src, 16, false) {
        return Some(E_INVALIDARG);
    }
    // VT_CLSID is a type a VARIANT can have, but not one it copies.
    let given = cpu.bus.guest_read_16(src);
    if !valid_type(given) || given & 0xFFF == VT_CLSID {
        return Some(DISP_E_BADVARTYPE);
    }
    if dest == src {
        return Some(S_OK);
    }
    // The destination is cleared first, which a type VariantClear
    // doesn't know fails (Wine's vartest.c, fixtures/probe-vartest-win98).
    if !valid_type(cpu.bus.guest_read_16(dest)) {
        return Some(DISP_E_BADVARTYPE);
    }
    let vt = cpu.bus.guest_read_16(src);
    if vt & !VT_BYREF == 36 {
        // A record has its IRecordInfo beside the pointer to it.
        let (record, info) = (
            cpu.bus.guest_read_32(src + 8),
            cpu.bus.guest_read_32(src + 12),
        );
        if record != 0 && info == 0 {
            return Some(E_INVALIDARG);
        }
        if vt == 36 {
            return super::safearray::copy_record(cpu, dest, record, info);
        }
        // A VT_BYREF one is copied as it is, with no AddRef.
        let mut releases = Vec::new();
        super::safearray::clear_variant(cpu, dest, &mut releases);
        let mut b = [0u8; 16];
        cpu.bus.guest_read_bytes(src, &mut b);
        cpu.bus.guest_write_bytes(dest, &b);
        return crate::win32::ole32::call_list(cpu, S_OK, &releases);
    }
    let out = if vt & VT_BYREF != 0 {
        Out::Bits(vt, cpu.bus.guest_read_32(src + 8) as u64)
    } else if vt & VT_ARRAY != 0 {
        // A copy of the array and its elements.
        let mut releases = Vec::new();
        super::safearray::clear_variant(cpu, dest, &mut releases);
        let mut calls = Vec::new();
        let copied = super::safearray::copy_variant(cpu, dest, src, &mut calls);
        calls.extend(releases);
        let result = if copied { S_OK } else { crate::win32::com::E_OUTOFMEMORY };
        return crate::win32::ole32::call_list(cpu, result, &calls);
    } else if vt == VT_BSTR {
        // As many bytes as its length gives, NULs included, and an odd
        // number of them for a string of bytes, as an array's elements
        // are copied. A NULL BSTR's copy is an empty BSTR, as on Windows
        // 98 SE (Wine's vartest.c, fixtures/probe-vartest-win98).
        let s = cpu.bus.guest_read_32(src + 8);
        let copy = if s == 0 { super::alloc(cpu, 0, 0) } else { super::copy_bstr(cpu, s) };
        if copy == 0 {
            return Some(crate::win32::com::E_OUTOFMEMORY);
        }
        Out::Bits(VT_BSTR, copy as u64)
    } else {
        match read(cpu, src, 0) {
            Ok(Val::Str(units)) => Out::Str(units),
            Ok(Val::Iface(vt, p)) => Out::Iface(vt, p),
            Ok(Val::Dec(d)) => Out::Dec(d),
            Ok(_) => Out::Bits(vt, bits(cpu, src + 8, 8).unwrap_or(0)),
            // VT_VARIANT alone isn't a value, but Windows 98 SE copies it.
            Err(_) if vt == VT_VARIANT => Out::Bits(vt, bits(cpu, src + 8, 8).unwrap_or(0)),
            Err(e) => return Some(e),
        }
    };
    match store(cpu, dest, out) {
        Ok(calls) => crate::win32::ole32::call_list(cpu, S_OK, &calls),
        Err(e) => Some(e),
    }
}

/// VarUI4FromStr(text, lcid, flags, out): the number a string of Unicode
/// characters ends at its zero, read as VarParseNumFromStr reads one
/// (with the formats of English (United States), whatever the locale),
/// rounded half to even. DISP_E_TYPEMISMATCH if it isn't a number,
/// DISP_E_OVERFLOW if it is outside 0 to FFFFFFFFh; `out` is then left
/// alone. ATL's registrar reads its scripts' DWORD values with it.
pub fn var_ui4_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[text, _lcid, _flags, out] = args else {
        unreachable!()
    };
    if text == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    let Some(units) = wide_z(cpu, text) else {
        return Some(E_INVALIDARG);
    };
    match ui4(&units) {
        Ok(n) => {
            cpu.bus.guest_write_32(out, n);
            Some(S_OK)
        }
        Err(e) => Some(e),
    }
}

fn ui4(units: &[u16]) -> Result<u32, u32> {
    let n = parse_number(units)?;
    Ok(integer(n, 0, u32::MAX as i128)? as u32)
}

/// The Unicode string at `text` up to its zero, or None if it can't be
/// read.
pub(super) fn wide_z(cpu: &mut Cpu, text: u32) -> Option<Vec<u16>> {
    let mut units = Vec::new();
    loop {
        let at = text.wrapping_add(2 * units.len() as u32);
        if !cpu.bus.guest_probe(at, 2, false) {
            return None;
        }
        match cpu.bus.guest_read_16(at) {
            0 => return Some(units),
            c => units.push(c),
        }
    }
}

/// Put the value `v` changed to `vt` at `out`, `size` bytes of it: the
/// Var<type>From<type> functions' work. `out` is left alone on an error.
fn convert_to(cpu: &mut Cpu, v: &Val, vt: u16, flags: u32, out: u32, size: usize) -> u32 {
    if !cpu.bus.guest_probe(out, size, true) {
        return E_INVALIDARG;
    }
    match change(v, vt, flags) {
        Ok(Out::Bits(_, b)) => {
            cpu.bus.guest_write_bytes(out, &b.to_le_bytes()[..size]);
            S_OK
        }
        Ok(_) => DISP_E_TYPEMISMATCH,
        Err(e) => e,
    }
}

/// Var<type>FromStr(text, lcid, flags, out): the string read as
/// VarParseNumFromStr reads a number (in English (United States)'s
/// formats, whatever the locale) and changed as VariantChangeType does.
fn from_str(cpu: &mut Cpu, args: &[u32], vt: u16, size: usize) -> Option<u32> {
    let &[text, _lcid, flags, out] = args else {
        unreachable!()
    };
    if text == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(units) = wide_z(cpu, text) else {
        return Some(E_INVALIDARG);
    };
    Some(convert_to(
        cpu,
        &Val::Str(units),
        vt,
        flags & 0xFFFF,
        out,
        size,
    ))
}

/// VarI2FromStr(text, lcid, flags, out).
pub fn var_i2_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_str(cpu, args, VT_I2, 2)
}

/// VarI4FromStr(text, lcid, flags, out).
pub fn var_i4_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_str(cpu, args, VT_I4, 4)
}

/// VarR4FromStr(text, lcid, flags, out).
pub fn var_r4_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_str(cpu, args, VT_R4, 4)
}

/// VarR8FromStr(text, lcid, flags, out).
pub fn var_r8_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_str(cpu, args, VT_R8, 8)
}

/// VarCyFromStr(text, lcid, flags, out).
pub fn var_cy_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_str(cpu, args, VT_CY, 8)
}

/// VarDateFromStr(text, lcid, flags, out): `out` is left alone on an
/// error, and no text (NULL) is DISP_E_TYPEMISMATCH, as on Windows 98 SE
/// (`fixtures/probe-oleaut32-date`).
pub fn var_date_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[text, lcid, flags, out] = args else {
        unreachable!()
    };
    if text == 0 {
        return Some(DISP_E_TYPEMISMATCH);
    }
    let Some(units) = wide_z(cpu, text) else {
        return Some(E_INVALIDARG);
    };
    if !cpu.bus.guest_probe(out, 8, true) {
        return Some(E_INVALIDARG);
    }
    Some(match date_from_units(cpu, &units, lcid, flags) {
        Ok(date) => {
            cpu.bus.guest_write_bytes(out, &date.to_le_bytes());
            S_OK
        }
        Err(e) => e,
    })
}

/// The date that `units`, the text of a BSTR, has in the locale `lcid`:
/// up to its first NUL, as VarDateFromStr, which gets no length, reads it.
pub(super) fn date_from_units(
    cpu: &Cpu,
    units: &[u16],
    lcid: u32,
    flags: u32,
) -> Result<f64, u32> {
    let text = String::from_utf16_lossy(to_nul(units));
    date_from_text(cpu, &text, lcid, flags, Automation::Win32)
}

/// The locale in whose formats a date of the locale `lcid` is read and
/// written. Windows has formats for more countries than `nls` has tables
/// for, such as English (Canada): another country of the language stands in
/// for those. A country that Windows doesn't have for the language, such as
/// 7C09h's, stays as it is and isn't found
/// (`fixtures/probe-oleaut32-date`, "written" and "number").
pub(super) fn date_lcid(lcid: u32) -> u32 {
    if crate::win32::nls::by_lcid(lcid).is_some() {
        return lcid;
    }
    // How many countries Windows numbers for the language, from 1
    // (Microsoft's list of locale identifiers), and the one here. Most
    // English ones have the day first, as the United Kingdom.
    let (countries, stand_in) = match lcid & 0x3FF {
        0x07 => (5, 0x0407),
        0x09 => (13, 0x0809),
        0x0A => (20, 0x040A),
        0x0C => (6, 0x040C),
        0x10 => (2, 0x0410),
        0x13 => (2, 0x0413),
        0x14 => (2, 0x0414),
        0x1D => (2, 0x041D),
        _ => return lcid,
    };
    if (1..=countries).contains(&(lcid >> 10)) {
        stand_in
    } else {
        lcid
    }
}

/// VarR8FromCy(value, out): the currency's value, a 64-bit integer
/// that is the value times 10000, passed by value.
pub fn var_r8_from_cy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, out] = args else { unreachable!() };
    let cy = (lo as u64 | (hi as u64) << 32) as i64;
    Some(convert_to(cpu, &Val::Cy(cy), VT_R8, 0, out, 8))
}

/// VarI1FromI2(value, out): the SHORT as a signed char,
/// DISP_E_OVERFLOW outside -128 to 127.
pub fn var_i1_from_i2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, out] = args else { unreachable!() };
    Some(convert_to(cpu, &Val::Int(value as u16 as i16 as i64), VT_I1, 0, out, 1))
}

/// VarCyFromI4(value, out): the value times 10000, which always fits.
pub fn var_cy_from_i4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, out] = args else { unreachable!() };
    Some(convert_to(
        cpu,
        &Val::Int(value as i32 as i64),
        VT_CY,
        0,
        out,
        8,
    ))
}

/// VarI4FromR8(value, out): rounded half to even, DISP_E_OVERFLOW
/// outside the range of a LONG.
pub fn var_i4_from_r8(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, out] = args else { unreachable!() };
    let f = f64::from_bits((hi as u64) << 32 | lo as u64);
    Some(convert_to(cpu, &Val::Real(f), VT_I4, 0, out, 4))
}

/// VarBstrFrom<type>: a new BSTR of `v`'s text at `out`, as
/// VariantChangeType makes it.
fn to_bstr(cpu: &mut Cpu, v: Val, flags: u32, out: u32) -> Option<u32> {
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    let units = match change(&v, VT_BSTR, flags & 0xFFFF) {
        Ok(Out::Str(units)) => units,
        Ok(_) => return Some(DISP_E_TYPEMISMATCH),
        Err(e) => return Some(e),
    };
    let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    let s = super::bstr_of_bytes(cpu, &bytes);
    if s == 0 {
        return Some(crate::win32::com::E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(out, s);
    Some(S_OK)
}

/// VarBstrFromI2(value, lcid, flags, out).
pub fn var_bstr_from_i2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, _lcid, flags, out] = args else {
        unreachable!()
    };
    to_bstr(cpu, Val::Int(value as u16 as i16 as i64), flags, out)
}

/// VarBstrFromI4(value, lcid, flags, out).
pub fn var_bstr_from_i4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, _lcid, flags, out] = args else {
        unreachable!()
    };
    to_bstr(cpu, Val::Int(value as i32 as i64), flags, out)
}

/// VarBstrFromBool(value, lcid, flags, out): "False" for VARIANT_FALSE
/// (0), "True" for any other value, where VariantChangeType gives "0"
/// and "-1" unless asked for words (Wine's vartype.c, whose tests were
/// run on Windows).
pub fn var_bstr_from_bool(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, _lcid, _flags, out] = args else {
        unreachable!()
    };
    to_bstr(cpu, Val::Bool(value as u16 as i16), VARIANT_ALPHABOOL, out)
}

/// VarBstrFromR4(value, lcid, flags, out): "%.7G" of the value.
pub fn var_bstr_from_r4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, _lcid, _flags, out] = args else {
        unreachable!()
    };
    let text = format_g(f32::from_bits(value) as f64, 7);
    to_bstr(cpu, Val::Str(text.encode_utf16().collect()), 0, out)
}

/// VarBstrFromR8(value, lcid, flags, out): "%.15G" of the value.
pub fn var_bstr_from_r8(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, _lcid, flags, out] = args else {
        unreachable!()
    };
    let f = f64::from_bits((hi as u64) << 32 | lo as u64);
    to_bstr(cpu, Val::Real(f), flags, out)
}

/// VarBstrFromCy(value, lcid, flags, out): the currency's digits, with
/// as many decimals as it has (none for a whole number).
pub fn var_bstr_from_cy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, _lcid, flags, out] = args else {
        unreachable!()
    };
    to_bstr(
        cpu,
        Val::Cy(((hi as u64) << 32 | lo as u64) as i64),
        flags,
        out,
    )
}

/// VariantTimeToSystemTime(date, out): TRUE with the SYSTEMTIME of the
/// DATE `date` in `out`, FALSE for a date outside 1 January 100 to 31
/// December 9999 (see `date_to_system_time`).
pub fn variant_time_to_system_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, out] = args else { unreachable!() };
    let Some(st) = date_to_system_time(f64::from_bits((hi as u64) << 32 | lo as u64)) else {
        return Some(0);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(0);
    }
    for (i, v) in st.iter().enumerate() {
        cpu.bus.guest_write_16(out + 2 * i as u32, *v);
    }
    Some(1)
}

/// The SYSTEMTIME of a DATE: the whole days from 30 December 1899, and
/// the fraction the time of day, which counts forward from midnight for
/// a day before then too (-1.25 is 29 December 1899, 6:00). The time is
/// rounded to the second, a round up to midnight taking the next day,
/// and the milliseconds are 0, as Windows has them. None outside the
/// dates a DATE holds, 1 January 100 to 31 December 9999.
pub(super) fn date_to_system_time(date: f64) -> Option<crate::win32::convert::SystemTime> {
    use chrono::{NaiveDate, TimeDelta};
    const DATE_MIN: f64 = -657_434.0;
    const DATE_MAX: f64 = 2_958_465.0;
    if !(date > DATE_MIN - 1.0 && date < DATE_MAX + 1.0) {
        return None;
    }
    let day = date.trunc();
    let seconds = ((date - day).abs() * 86_400.0).round() as i64;
    let at = NaiveDate::from_ymd_opt(1899, 12, 30)?.and_hms_opt(0, 0, 0)?
        + TimeDelta::days(day as i64)
        + TimeDelta::seconds(seconds);
    let st = crate::win32::convert::system_time_of(at);
    (100..=9999).contains(&st[0]).then_some(st)
}

/// VarUdateFromDate(date, flags, out): the UDATE of the DATE `date`: its
/// SYSTEMTIME, as `date_to_system_time` makes it, and its day of the
/// year from 1. E_INVALIDARG for a date outside 1 January 100 to 31
/// December 9999. The flags, which ask for another calendar, aren't
/// taken: the date is the Gregorian calendar's.
pub fn var_udate_from_date(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, _flags, out] = args else {
        unreachable!()
    };
    let Some(u) = udate_of(f64::from_bits((hi as u64) << 32 | lo as u64)) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 18, true) {
        return Some(E_INVALIDARG);
    }
    for (i, v) in u.iter().enumerate() {
        cpu.bus.guest_write_16(out + 2 * i as u32, *v);
    }
    Some(S_OK)
}

/// A UDATE: a SYSTEMTIME, then the day of the year.
type Udate = [u16; 9];

pub(super) fn udate_of(date: f64) -> Option<Udate> {
    use chrono::{Datelike, NaiveDate};
    let st = date_to_system_time(date)?;
    let day = NaiveDate::from_ymd_opt(st[0] as i32, st[1] as u32, st[3] as u32)?.ordinal();
    let mut u = [0; 9];
    u[..8].copy_from_slice(&st);
    u[8] = day as u16;
    Some(u)
}

/// VarDateFromUdate(udate, flags, out): the DATE of the UDATE's date
/// and time (see `date_of_udate`), E_INVALIDARG for one it can't be.
/// The flags (VAR_VALIDDATE) change nothing here.
pub fn var_date_from_udate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, _flags, out] = args else {
        unreachable!()
    };
    if at == 0 || !cpu.bus.guest_probe(at, 18, false) {
        return Some(E_INVALIDARG);
    }
    let mut u = [0u16; 9];
    for (i, v) in u.iter_mut().enumerate() {
        *v = cpu.bus.guest_read_16(at + 2 * i as u32);
    }
    let Some(date) = date_of_udate(&u) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 8, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_bytes(out, &date.to_bits().to_le_bytes());
    Some(S_OK)
}

/// The DATE of a UDATE's date and time, as Microsoft's page on
/// VarDateFromUdate says ("Remarks"): a month outside 1 to 12 or a day
/// over 31 is an error, a day past the end of its month moves into the
/// next one, and day 0 is the last of the month before. The day of the
/// week and of the year aren't looked at, and the time is taken to the
/// second, as a DATE holds it; an hour, minute or second out of range
/// is an error too. None for those, and outside the dates a DATE holds,
/// 1 January 100 to 31 December 9999.
fn date_of_udate(u: &Udate) -> Option<f64> {
    use chrono::{Datelike, NaiveDate, TimeDelta};
    let &[year, month, _, day, hour, minute, second, _, _] = u;
    if !(1..=12).contains(&month) || day > 31 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let first = NaiveDate::from_ymd_opt(year as i32, month as u32, 1)?;
    let date = first + TimeDelta::days(day as i64 - 1);
    if !(100..=9999).contains(&date.year()) {
        return None;
    }
    let days = (date - NaiveDate::from_ymd_opt(1899, 12, 30)?).num_days() as f64;
    let time = (hour as u32 * 3600 + minute as u32 * 60 + second as u32) as f64 / 86_400.0;
    // A day before 30 December 1899 counts its time forward from
    // midnight too (`date_to_system_time`).
    Some(if days < 0.0 { days - time } else { days + time })
}

/// The library a date's text is read for. Windows 98 SE's OLE2DISP and
/// OLEAUT32 differ in a year below 100 and in the error for a locale that
/// isn't there (`tests/win16/data/ole-date`,
/// `fixtures/probe-oleaut32-date`).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Automation {
    /// OLE2DISP: 0 to 99 are 2000 to 2099.
    Win16,
    /// OLEAUT32: 0 to 29 are 2000 to 2029, 30 to 99 are 1930 to 1999.
    Win32,
}

/// Parse the calendar and clock fields of an Automation date. Try the
/// locale's date order first, then the other orders when it cannot make
/// a date, as on Windows 98 SE.
pub(crate) fn date_from_text(
    cpu: &Cpu,
    text: &str,
    lcid: u32,
    flags: u32,
    library: Automation,
) -> Result<f64, u32> {
    const VAR_TIMEVALUEONLY: u32 = 1;
    const VAR_DATEVALUEONLY: u32 = 2;
    const OLE16_E_UNKNOWNLCID: u32 = 0x8000_0008;
    use crate::win32::nls;
    use chrono::NaiveDate;

    let locale = nls::locale_of(cpu, date_lcid(lcid)).ok_or(match library {
        Automation::Win16 => OLE16_E_UNKNOWNLCID,
        Automation::Win32 => super::font::E_FAIL,
    })?;
    let info = locale.info;
    let mut words: Vec<_> = text.split_whitespace().collect();
    let meridiem = |word: &str| {
        let marker = word.to_lowercase();
        if marker == "pm" || (!info.pm.is_empty() && marker == info.pm.to_lowercase()) {
            Some(true)
        } else if marker == "am" || (!info.am.is_empty() && marker == info.am.to_lowercase()) {
            Some(false)
        } else {
            None
        }
    };
    let time_separator = |word: &str| {
        if word.contains(':') {
            Some(":")
        } else if info.time_separator != info.date_separator
            && !info.time_separator.is_empty()
            && word.contains(info.time_separator)
        {
            Some(info.time_separator)
        } else if word.contains('.') && !info.date_separator.contains('.') && {
            // "8.30PM" has its marker in the same word.
            let letters = word.find(char::is_alphabetic).unwrap_or(word.len());
            let (time, marker) = word.split_at(letters);
            (marker.is_empty() || meridiem(marker).is_some())
                && time
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        } {
            // Points part a time where they don't part a date: "1.5" is
            // 1:05 in English and 1 May in German, and "10.01.1996" is no
            // date in English (`fixtures/probe-oleaut32-date`, "number", in
            // both libraries).
            Some(".")
        } else {
            None
        }
    };
    let clock = words
        .iter()
        .enumerate()
        .find_map(|(i, word)| time_separator(word).map(|separator| (i, separator)));
    let (mut hour, mut minute, mut second) = (0, 0, 0);
    if let Some((at, separator)) = clock {
        let token = words.remove(at);
        let (time, pm) = if let Some(marker_at) = token.find(char::is_alphabetic) {
            let (time, marker) = token.split_at(marker_at);
            (time, Some(meridiem(marker).ok_or(DISP_E_TYPEMISMATCH)?))
        } else {
            let pm = words.get(at).and_then(|marker| meridiem(marker));
            if pm.is_some() {
                words.remove(at);
            }
            (token, pm)
        };
        let mut parts = time.split(separator);
        let parse = |s: Option<&str>| s.and_then(|s| s.parse::<u16>().ok());
        hour = parse(parts.next()).ok_or(DISP_E_TYPEMISMATCH)?;
        minute = parse(parts.next()).ok_or(DISP_E_TYPEMISMATCH)?;
        if let Some(next) = parts.next() {
            second = parse(Some(next)).ok_or(DISP_E_TYPEMISMATCH)?;
        }
        if parts.next().is_some() {
            return Err(DISP_E_TYPEMISMATCH);
        }
        if let Some(pm) = pm {
            if !(1..=12).contains(&hour) {
                return Err(DISP_E_TYPEMISMATCH);
            }
            hour = hour % 12 + if pm { 12 } else { 0 };
        }
        if hour > 23 || minute > 59 || second > 59 {
            return Err(DISP_E_TYPEMISMATCH);
        }
    }

    let (year, month, day) = if words.is_empty() && clock.is_some() {
        (1899, 12, 30)
    } else {
        use chrono::Datelike;
        let date = words.join(" ");
        let mut rest = date.as_str();
        let is_separator = |c| {
            matches!(c, '/' | '-' | '.' | ',') || info.date_separator.contains(c)
        };
        let mut fields = Vec::new();
        while !rest.is_empty() {
            let end = rest
                .find(|c: char| c.is_whitespace() || is_separator(c))
                .unwrap_or(rest.len());
            if end == 0 {
                return Err(DISP_E_TYPEMISMATCH);
            }
            fields.push(&rest[..end]);
            rest = rest[end..].trim_start();
            if let Some(after) = rest.strip_prefix(is_separator) {
                rest = after.trim_start();
                if rest.is_empty() {
                    return Err(DISP_E_TYPEMISMATCH);
                }
            }
        }
        let year = |field: &str| {
            let year = field.parse::<u16>().ok()?;
            let year = match year {
                30..100 if library == Automation::Win32 => year + 1900,
                0..100 => year + 2000,
                _ => year,
            };
            (year <= 9999).then_some(year)
        };
        let month = |field: &str| {
            field.parse::<u16>().ok().or_else(|| {
                let name = field.to_lowercase();
                info.months
                    .iter()
                    .zip(info.abbrev_months)
                    .position(|(full, short)| {
                        full.to_lowercase() == name
                            || short.trim_end_matches('.').to_lowercase() == name
                    })
                    .map(|index| index as u16 + 1)
            })
        };
        let make_date = |year: u16, month: u16, day: u16| {
            NaiveDate::from_ymd_opt(year.into(), month.into(), day.into())?;
            Some((year, month, day))
        };
        match fields.as_slice() {
            [_, _, _] => {
                let preferred = match info.date_order {
                    "1" => (2, 1, 0),
                    "2" => (0, 1, 2),
                    _ => (2, 0, 1),
                };
                [preferred, (0, 1, 2), (2, 0, 1), (2, 1, 0)]
                    .into_iter()
                    .find_map(|(y, m, d)| {
                        make_date(year(fields[y])?, month(fields[m])?, fields[d].parse().ok()?)
                    })
            }
            [_, _] => {
                let current_year = cpu.bus.cmos.now().year() as u16;
                let month_first = info.date_order != "1";
                let preferred = usize::from(!month_first);
                [preferred, 1 - preferred]
                    .into_iter()
                    .find_map(|m| {
                        make_date(current_year, month(fields[m])?, fields[1 - m].parse().ok()?)
                    })
                    .or_else(|| {
                        let preferred = usize::from(info.date_order == "2");
                        [preferred, 1 - preferred]
                            .into_iter()
                            .find_map(|m| make_date(year(fields[1 - m])?, month(fields[m])?, 1))
                    })
            }
            _ => None,
        }
        .ok_or(DISP_E_TYPEMISMATCH)?
    };
    let (year, month, day) = if flags & VAR_TIMEVALUEONLY != 0 {
        (1899, 12, 30)
    } else {
        if flags & VAR_DATEVALUEONLY != 0 {
            (hour, minute, second) = (0, 0, 0);
        }
        (year, month, day)
    };
    date_of_udate(&[year, month, 0, day, hour, minute, second, 0, 0])
        .ok_or(DISP_E_TYPEMISMATCH)
}

/// GetAltMonthNames(lcid, out): S_OK, with the address of the table of
/// the locale's other month names at `out`, or NULL for a locale that
/// has none. Microsoft's page on GetAltMonthNames says the function is
/// "useful for Hijri, Polish and Russian alternate month names", and
/// these three are the ones given here. Polish's and Russian's are the
/// months' genitive forms, as in a date ("1 stycznia", "1 января");
/// Arabic's the months of the Hijri calendar. The page's "TRUE on
/// success" can't be right for a function declared as returning an
/// HRESULT, whose success is S_OK, 0. The table is 13 pointers, the
/// 13th to an empty name, as LOCALE_SMONTHNAME13 is for a calendar of
/// 12 months. None of this, the names included, is checked against a
/// real Windows. The program doesn't free it, as Windows keeps it: each
/// call makes a new one, which stays (#3628).
pub fn get_alt_month_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lcid, out] = args else { unreachable!() };
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    let Some(names) = alt_month_names(lcid) else {
        cpu.bus.guest_write_32(out, 0);
        return Some(S_OK);
    };
    let mut strings: Vec<Vec<u16>> = names.iter().map(|n| n.encode_utf16().collect()).collect();
    strings.push(Vec::new());
    let table_size = 4 * strings.len() as u32;
    let text_size: u32 = strings.iter().map(|s| 2 * (s.len() as u32 + 1)).sum();
    let block = crate::win32::ole32::task_alloc(cpu, table_size + text_size);
    if block == 0 {
        return Some(crate::win32::com::E_OUTOFMEMORY);
    }
    let mut at = block + table_size;
    for (i, s) in strings.iter().enumerate() {
        cpu.bus.guest_write_32(block + 4 * i as u32, at);
        for &u in s.iter().chain([&0]) {
            cpu.bus.guest_write_16(at, u);
            at += 2;
        }
    }
    cpu.bus.guest_write_32(out, block);
    Some(S_OK)
}

/// The other month names of the locale `lcid`, by its primary language.
fn alt_month_names(lcid: u32) -> Option<[&'static str; 12]> {
    const LANG_ARABIC: u32 = 0x01;
    const LANG_POLISH: u32 = 0x15;
    const LANG_RUSSIAN: u32 = 0x19;
    Some(match lcid & 0x3FF {
        LANG_ARABIC => [
            "محرم",
            "صفر",
            "ربيع الأول",
            "ربيع الثاني",
            "جمادى الأولى",
            "جمادى الثانية",
            "رجب",
            "شعبان",
            "رمضان",
            "شوال",
            "ذو القعدة",
            "ذو الحجة",
        ],
        LANG_POLISH => [
            "stycznia",
            "lutego",
            "marca",
            "kwietnia",
            "maja",
            "czerwca",
            "lipca",
            "sierpnia",
            "września",
            "października",
            "listopada",
            "grudnia",
        ],
        LANG_RUSSIAN => [
            "января",
            "февраля",
            "марта",
            "апреля",
            "мая",
            "июня",
            "июля",
            "августа",
            "сентября",
            "октября",
            "ноября",
            "декабря",
        ],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_become_system_times() {
        let st = date_to_system_time;
        // Year, month, day of the week (0 for Sunday), day, hour, minute,
        // second, ms.
        assert_eq!(st(0.0), Some([1899, 12, 6, 30, 0, 0, 0, 0]));
        assert_eq!(st(36526.5), Some([2000, 1, 6, 1, 12, 0, 0, 0]));
        assert_eq!(st(-1.25), Some([1899, 12, 5, 29, 6, 0, 0, 0]));
        // 23:59:59.9 on 31 December 1899 rounds up to the next midnight,
        // that of Monday 1 January 1900.
        let late = 1.0 + 86_399.9 / 86_400.0;
        assert_eq!(st(late), Some([1900, 1, 1, 1, 0, 0, 0, 0]));
        assert_eq!(st(-657_434.0), Some([100, 1, 5, 1, 0, 0, 0, 0]));
        assert_eq!(st(2_958_465.5), Some([9999, 12, 5, 31, 12, 0, 0, 0]));
        assert_eq!(st(2_958_466.0), None);
        assert_eq!(st(-657_435.0), None);
        assert_eq!(st(f64::NAN), None);
    }

    fn text(v: &Val, vt: u16) -> String {
        match change(v, VT_BSTR, 0).ok() {
            Some(Out::Str(s)) => String::from_utf16_lossy(&s),
            _ => format!("no text of {vt}"),
        }
    }

    #[test]
    fn reals_print_as_percent_g() {
        assert_eq!(format_g(1.5, 15), "1.5");
        assert_eq!(format_g(100.0, 15), "100");
        assert_eq!(format_g(0.1, 15), "0.1");
        assert_eq!(format_g(1e20, 15), "1E+20");
        assert_eq!(format_g(1.25e-7, 15), "1.25E-07");
        assert_eq!(format_g(0.0001, 15), "0.0001");
        assert_eq!(format_g(-2.0 / 3.0, 7), "-0.6666667");
        assert_eq!(text(&Val::Real(3.0), VT_R8), "3");
    }

    #[test]
    fn numbers_round_half_to_even() {
        let int = |v: Val| match change(&v, VT_I4, 0) {
            Ok(Out::Bits(_, b)) => Ok(b as u32 as i32),
            Ok(_) => Err(0),
            Err(e) => Err(e),
        };
        assert_eq!(int(Val::Real(2.5)), Ok(2));
        assert_eq!(int(Val::Real(3.5)), Ok(4));
        assert_eq!(int(Val::Real(-2.5)), Ok(-2));
        assert_eq!(int(Val::Str("  1,234 ".encode_utf16().collect())), Ok(1234));
        assert_eq!(int(Val::Str("&H10".encode_utf16().collect())), Ok(16));
        assert_eq!(
            int(Val::Str("x".encode_utf16().collect())),
            Err(DISP_E_TYPEMISMATCH)
        );
        assert_eq!(int(Val::Real(3e9)), Err(DISP_E_OVERFLOW));
        assert_eq!(int(Val::Null), Err(DISP_E_TYPEMISMATCH));
        assert_eq!(int(Val::Bool(-1)), Ok(-1));
    }

    #[test]
    fn bools_print_as_numbers_unless_asked() {
        assert_eq!(text(&Val::Bool(-1), VT_BOOL), "-1");
        match change(&Val::Bool(0), VT_BSTR, VARIANT_ALPHABOOL) {
            Ok(Out::Str(s)) => assert_eq!(String::from_utf16_lossy(&s), "False"),
            _ => panic!("no text"),
        }
        match change(&Val::Str("True".encode_utf16().collect()), VT_BOOL, 0) {
            Ok(Out::Bits(VT_BOOL, b)) => assert_eq!(b, VARIANT_TRUE),
            _ => panic!("no bool"),
        }
    }

    #[test]
    fn ui4_from_str_takes_unsigned_32_bit_numbers() {
        let ui4 = |s: &str| ui4(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(ui4(" 4294967295 "), Ok(u32::MAX));
        assert_eq!(ui4("&H10"), Ok(16));
        assert_eq!(ui4("2.5"), Ok(2));
        assert_eq!(ui4("4294967296"), Err(DISP_E_OVERFLOW));
        assert_eq!(ui4("-1"), Err(DISP_E_OVERFLOW));
        assert_eq!(ui4("x"), Err(DISP_E_TYPEMISMATCH));
    }

    #[test]
    fn udates_carry_the_day_of_the_year() {
        assert_eq!(udate_of(36526.5), Some([2000, 1, 6, 1, 12, 0, 0, 0, 1]));
        assert_eq!(udate_of(36891.0), Some([2000, 12, 0, 31, 0, 0, 0, 0, 366]));
        assert_eq!(udate_of(2_958_466.0), None);
    }

    #[test]
    fn udates_fix_only_their_days() {
        let date = |y, m, d, h| date_of_udate(&[y, m, 0, d, h, 0, 0, 0, 0]);
        assert_eq!(date(2000, 1, 1, 12), Some(36526.5));
        // 29 February 2001 is 1 March, day 0 the last of the month
        // before (Microsoft's page on VarDateFromUdate).
        assert_eq!(date(2001, 2, 29, 0), date(2001, 3, 1, 0));
        assert_eq!(date(2001, 2, 0, 0), date(2001, 1, 31, 0));
        assert_eq!(date(2000, 13, 1, 0), None);
        assert_eq!(date(2000, 0, 1, 0), None);
        assert_eq!(date(2000, 1, 32, 0), None);
        assert_eq!(date(2000, 1, 1, 24), None);
        // The day of the week and of the year aren't looked at.
        assert_eq!(date_of_udate(&[2000, 1, 3, 1, 0, 0, 0, 500, 77]), Some(36526.0));
        // A day before 30 December 1899 counts its time forward.
        assert_eq!(date(1899, 12, 29, 6), Some(-1.25));
        assert_eq!(date(99, 12, 31, 0), None);
        assert_eq!(date(9999, 12, 31, 0), Some(2_958_465.0));
    }

    /// Points part a time where the locale's dates have none, and a comma
    /// parts a date: OLE2DISP's rows from Windows 98 SE. "1.5" in English
    /// was 5 January.
    #[test]
    fn points_part_a_time_or_a_date_as_the_locale_has_them() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let now = chrono::NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
        cpu.bus.cmos.set_now(now.and_hms_opt(12, 0, 0).unwrap());
        let rows = include_str!("../../../fixtures/probe-oleaut32-date/dots16-win98se-86box.txt");
        let hex = |s: &str| u64::from_str_radix(s, 16).unwrap();
        let mut count = 0;
        for row in rows.lines().filter(|l| l.starts_with("number ")) {
            let fields: Vec<&str> = row.split(' ').collect();
            let (text, lcid) = (fields[1], hex(fields[2]) as u32);
            let wanted = match hex(fields[3]) as u32 {
                0 => Ok(hex(fields[4])),
                error => Err(error),
            };
            let date = date_from_text(&cpu, text, lcid, 0, Automation::Win16);
            assert_eq!(date.map(f64::to_bits), wanted, "{row}");
            count += 1;
        }
        assert_eq!(count, 14);
    }

    /// The same rows of OLEAUT32, but two of French (Canada), which has
    /// the year first and reads as French (France) here.
    #[test]
    fn oleaut32_reads_the_texts_that_could_be_numbers_as_windows_does() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let now = chrono::NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
        cpu.bus.cmos.set_now(now.and_hms_opt(12, 0, 0).unwrap());
        let rows = include_str!("../../../fixtures/probe-oleaut32-date/results-win98se-86box.txt");
        let mut count = 0;
        for row in rows.lines().filter(|l| l.starts_with("number ")) {
            let (row, _) = row.split_once(", variant").unwrap();
            // The date, its result, the locale, then "number" and the text.
            let fields: Vec<&str> = row.rsplitn(4, ' ').collect();
            let text = fields[3].strip_prefix("number ").unwrap();
            let lcid = u32::from_str_radix(fields[2], 16).unwrap();
            if lcid == 0x0C0C && text.starts_with("5/6/") {
                continue;
            }
            let wanted = match u32::from_str_radix(fields[1], 16).unwrap() {
                0 => Ok(fields[0].to_string()),
                error => Err(error),
            };
            let units: Vec<u16> = text.encode_utf16().collect();
            let date = date_from_units(&cpu, &units, lcid, 0);
            assert_eq!(date.map(|d| format!("{d:.4}")), wanted, "{row}");
            count += 1;
        }
        assert_eq!(count, 26);
    }

    #[test]
    fn three_languages_have_other_month_names() {
        assert_eq!(alt_month_names(0x409), None);
        assert_eq!(alt_month_names(0x407), None);
        assert_eq!(alt_month_names(0x415).map(|n| n[0]), Some("stycznia"));
        assert_eq!(alt_month_names(0x419).map(|n| n[11]), Some("декабря"));
        assert_eq!(alt_month_names(0x401).map(|n| n[8]), Some("رمضان"));
        assert_eq!(alt_month_names(0x801).map(|n| n[0]), Some("محرم"));
    }

    #[test]
    fn decimals_change_to_and_from_the_other_types() {
        let dec = |v: Val| match change(&v, VT_DECIMAL, 0) {
            Ok(Out::Dec(d)) => Ok(d),
            Ok(_) => Err(0),
            Err(e) => Err(e),
        };
        let d = |mantissa, scale, negative| Decimal {
            mantissa,
            scale,
            negative,
        };
        assert_eq!(dec(Val::Int(-7)), Ok(d(7, 0, true)));
        assert_eq!(dec(Val::Real(0.1)), Ok(d(1, 1, false)));
        assert_eq!(dec(Val::Cy(15000)), Ok(d(15000, 4, false)));
        assert_eq!(dec(Val::Bool(-1)), Ok(d(1, 0, true)));
        assert_eq!(dec(Val::Str("12.50".encode_utf16().collect())), Ok(d(125, 1, false)));
        assert_eq!(dec(Val::Real(1e30)), Err(DISP_E_OVERFLOW));
        assert_eq!(dec(Val::Null), Err(DISP_E_TYPEMISMATCH));
        let from = Val::Dec(d(25, 1, false));
        match change(&from, VT_I4, 0) {
            Ok(Out::Bits(VT_I4, b)) => assert_eq!(b, 2),
            _ => panic!("no I4"),
        }
        assert_eq!(text(&Val::Dec(d(150, 2, true)), VT_DECIMAL), "-1.50");
        // Integers and currency round by all of a DECIMAL's digits.
        let just_over = Val::Dec(d(250_000_000_000_000_000_001, 20, false));
        match change(&just_over, VT_I4, 0) {
            Ok(Out::Bits(VT_I4, b)) => assert_eq!(b, 3),
            _ => panic!("no I4"),
        }
        let big = Val::Dec(d(92_233_720_368_547_758_065, 5, true));
        match change(&big, VT_CY, 0) {
            Ok(Out::Bits(VT_CY, b)) => assert_eq!(b as i64, -9_223_372_036_854_775_806),
            _ => panic!("no CY"),
        }
    }

    #[test]
    fn strings_read_as_var_parse_num_from_str_reads_them() {
        let int = |s: &str| match change(&Val::Str(s.encode_utf16().collect()), VT_I4, 0) {
            Ok(Out::Bits(_, b)) => Ok(b as u32 as i32),
            Ok(_) => Err(0),
            Err(e) => Err(e),
        };
        assert_eq!(int("(12)"), Ok(-12));
        assert_eq!(int("$5"), Ok(5));
        assert_eq!(int("7-"), Ok(-7));
        assert_eq!(int("1.5e1"), Ok(15));
        assert_eq!(int("12abc"), Err(DISP_E_TYPEMISMATCH));
        assert_eq!(int(""), Err(DISP_E_TYPEMISMATCH));
        // What the parser or VarNumFromParseNum finds too big is an
        // overflow: a hexadecimal number past 32 bits, a number past the
        // type's range. An exponent past an i32 isn't read at all.
        assert_eq!(int("&H100000000"), Err(DISP_E_OVERFLOW));
        assert_eq!(int("1e99999999999"), Err(DISP_E_TYPEMISMATCH));
        let r8 = |s: &str| match change(&Val::Str(s.encode_utf16().collect()), VT_R8, 0) {
            Ok(Out::Bits(_, b)) => Ok(f64::from_bits(b)),
            Ok(_) => Err(0),
            Err(e) => Err(e),
        };
        assert_eq!(r8("&H100000000"), Err(DISP_E_OVERFLOW));
        assert_eq!(r8("1e300"), Ok(1e300));
        // A double past its range is infinity, and a "d" starts an
        // exponent, as on Windows 98 SE (fixtures/probe-msxml-dom,
        // "VarR8FromStr" and "VariantChangeType R8").
        assert_eq!(r8("1e400"), Ok(f64::INFINITY));
        assert_eq!(r8("-1e400"), Ok(f64::NEG_INFINITY));
        assert_eq!(r8("2d0"), Ok(2.0));
        assert_eq!(r8("2D1"), Ok(20.0));
        // Windows prints this one 1.0000000099999999: the nearest double.
        assert_eq!(r8("1.00000001"), Ok(1.00000001));
        assert_eq!(r8("9007199254740993"), Ok(9007199254740992.0));
        // A negative zero keeps its sign (fixtures/probe-msxml-dom, the
        // bytes lines).
        for t in ["-0", "-0.0", "-1e-400", "(0)", "0-"] {
            assert_eq!(r8(t).map(f64::to_bits), Ok((-0.0f64).to_bits()), "{t}");
            let r4 = change(&Val::Str(t.encode_utf16().collect()), VT_R4, 0);
            assert!(matches!(r4, Ok(Out::Bits(VT_R4, 0x8000_0000))), "{t}");
        }
        let r4 = |s: &str| change(&Val::Str(s.encode_utf16().collect()), VT_R4, 0).err();
        assert_eq!(r4("1e400"), Some(DISP_E_OVERFLOW));
        assert_eq!(r4("1e50"), Some(DISP_E_OVERFLOW));
        // "1e400" changed to VT_BOOL is true (fixtures/probe-msxml-dom,
        // "VariantChangeType VT_BOOL").
        let boolean = |s: &str| change(&Val::Str(s.encode_utf16().collect()), VT_BOOL, 0);
        assert!(matches!(
            boolean("1e400"),
            Ok(Out::Bits(VT_BOOL, VARIANT_TRUE))
        ));
        assert!(matches!(boolean("0"), Ok(Out::Bits(VT_BOOL, 0))));
        for t in ["0.4", "0.5", "-0.4", "1.5", "-1e400", "2d-1"] {
            assert!(
                matches!(boolean(t), Ok(Out::Bits(VT_BOOL, VARIANT_TRUE))),
                "{t}"
            );
        }
        assert!(matches!(boolean("1e-400"), Ok(Out::Bits(VT_BOOL, 0))));
        assert_eq!(boolean("1e99999999999").err(), Some(DISP_E_TYPEMISMATCH));
        for t in ["True", "#TRUE#", "1e-310", "1e-320", "4.9e-324"] {
            assert!(
                matches!(boolean(t), Ok(Out::Bits(VT_BOOL, VARIANT_TRUE))),
                "{t}"
            );
        }
        for t in ["false", "FALSE", "#FALSE#"] {
            assert!(matches!(boolean(t), Ok(Out::Bits(VT_BOOL, 0))), "{t}");
        }
        assert_eq!(boolean("#true#").err(), Some(DISP_E_TYPEMISMATCH));
        assert_eq!(boolean("#false#").err(), Some(DISP_E_TYPEMISMATCH));
        assert_eq!(boolean(" TRUE ").err(), Some(DISP_E_TYPEMISMATCH));
        assert_eq!(boolean("\u{a0}True").err(), Some(DISP_E_TYPEMISMATCH));
        let dec = |s: &str| change(&Val::Str(s.encode_utf16().collect()), VT_DECIMAL, 0).err();
        assert_eq!(dec("&H100000000"), Some(DISP_E_OVERFLOW));
        assert_eq!(dec("x"), Some(DISP_E_TYPEMISMATCH));
    }

    #[test]
    fn currency_keeps_four_decimals() {
        assert_eq!(currency_text(15000), "1.5");
        assert_eq!(currency_text(-12345), "-1.2345");
        assert_eq!(currency_text(20000), "2");
    }
}
