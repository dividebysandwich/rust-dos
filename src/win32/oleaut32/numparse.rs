//! VarParseNumFromStr and VarNumFromParseNum: a number in a string read
//! into its digits, and those digits made a VARIANT of the smallest type
//! a caller allows. The Var<type>FromStr functions and VariantChangeType
//! read a string through the same parser (`variant::parse_number`).
//!
//! The string is read with English (United States)'s formats, whatever
//! the locale: "." for the decimal point, "," between thousands and "$"
//! for the currency. What the parser takes and gives back follows
//! Microsoft's pages on VarParseNumFromStr and NUMPARSE, and the choice
//! of type its page on VarNumFromParseNum; each function says what it
//! does where those pages say nothing.

use super::decimal::Decimal;
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, S_OK};

pub const DISP_E_TYPEMISMATCH: u32 = super::variant::DISP_E_TYPEMISMATCH;
pub const DISP_E_OVERFLOW: u32 = super::variant::DISP_E_OVERFLOW;

/// NUMPARSE's flags (oleauto.h).
pub const NUMPRS_LEADING_WHITE: u32 = 0x0001;
pub const NUMPRS_TRAILING_WHITE: u32 = 0x0002;
pub const NUMPRS_LEADING_PLUS: u32 = 0x0004;
pub const NUMPRS_TRAILING_PLUS: u32 = 0x0008;
pub const NUMPRS_LEADING_MINUS: u32 = 0x0010;
pub const NUMPRS_TRAILING_MINUS: u32 = 0x0020;
pub const NUMPRS_HEX_OCT: u32 = 0x0040;
pub const NUMPRS_PARENS: u32 = 0x0080;
pub const NUMPRS_DECIMAL: u32 = 0x0100;
pub const NUMPRS_THOUSANDS: u32 = 0x0200;
pub const NUMPRS_CURRENCY: u32 = 0x0400;
pub const NUMPRS_EXPONENT: u32 = 0x0800;
pub const NUMPRS_USE_ALL: u32 = 0x1000;
pub const NUMPRS_STD: u32 = 0x1FFF;
pub const NUMPRS_NEG: u32 = 0x10000;
pub const NUMPRS_INEXACT: u32 = 0x20000;

/// What VarParseNumFromStr gives: NUMPARSE's output fields and the
/// digits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// Each digit's value, the most significant first, without leading
    /// zeros (nor trailing ones for a decimal number).
    pub digits: Vec<u8>,
    pub out_flags: u32,
    /// The characters read.
    pub used: u32,
    /// 4 for hexadecimal, 3 for octal, 0 for decimal.
    pub base_shift: u32,
    /// The power of ten of the last digit.
    pub pwr10: i32,
}

fn is_space(c: u16) -> bool {
    matches!(c, 0x09..=0x0D | 0x20)
}

fn is_digit(c: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&c)
}

const PLUS: u16 = b'+' as u16;
const MINUS: u16 = b'-' as u16;
const OPEN: u16 = b'(' as u16;
const CLOSE: u16 = b')' as u16;
const POINT: u16 = b'.' as u16;
const COMMA: u16 = b',' as u16;
const DOLLAR: u16 = b'$' as u16;
const AMP: u16 = b'&' as u16;

/// The value of the digit `c` in base 2^`shift` (decimal for 0).
fn digit_value(c: u16, shift: u32) -> Option<u8> {
    let v = char::from_u32(c as u32)?.to_digit(16)? as u8;
    let base = if shift == 0 { 10 } else { 1 << shift };
    (v < base).then_some(v)
}

/// VarParseNumFromStr's work: `units` read with the features `flags`
/// (NUMPRS_*) allows, at most `room` digits kept. Err with the HRESULT
/// and what was read: DISP_E_TYPEMISMATCH with nothing for no number,
/// or with everything for a "(" that isn't closed; DISP_E_OVERFLOW for
/// more hexadecimal or octal digits than `room` and for an exponent of
/// 10^9 or more, neither of which is read or counted in `used`.
/// Characters left over under NUMPRS_USE_ALL give DISP_E_TYPEMISMATCH
/// before either overflow.
pub fn parse(units: &[u16], flags: u32, room: usize) -> Result<Parsed, (u32, Parsed)> {
    let at = |i: usize| units.get(i).copied().unwrap_or(0);
    let mut p = Parsed::default();
    let mut i = 0;
    let mut open = false;
    // What may come before the number, each once: spaces, a sign, the
    // currency's symbol and an opening parenthesis.
    loop {
        let c = at(i);
        if flags & NUMPRS_LEADING_WHITE != 0 && is_space(c) {
            p.out_flags |= NUMPRS_LEADING_WHITE;
        } else if flags & NUMPRS_LEADING_PLUS != 0
            && c == PLUS
            && p.out_flags & (NUMPRS_LEADING_PLUS | NUMPRS_LEADING_MINUS) == 0
        {
            p.out_flags |= NUMPRS_LEADING_PLUS;
        } else if flags & NUMPRS_LEADING_MINUS != 0
            && c == MINUS
            && p.out_flags & (NUMPRS_LEADING_PLUS | NUMPRS_LEADING_MINUS) == 0
        {
            p.out_flags |= NUMPRS_LEADING_MINUS | NUMPRS_NEG;
        } else if flags & NUMPRS_CURRENCY != 0 && c == DOLLAR && p.out_flags & NUMPRS_CURRENCY == 0
        {
            p.out_flags |= NUMPRS_CURRENCY;
        } else if flags & NUMPRS_PARENS != 0 && c == OPEN && !open {
            open = true;
            p.out_flags |= NUMPRS_PARENS;
        } else {
            break;
        }
        i += 1;
    }
    let none = |p: &Parsed| {
        Err((
            DISP_E_TYPEMISMATCH,
            Parsed {
                out_flags: p.out_flags,
                ..Parsed::default()
            },
        ))
    };
    let mut overflow = false;
    if flags & NUMPRS_HEX_OCT != 0 && at(i) == AMP && matches!(at(i + 1) | 0x20, 0x68 | 0x6F) {
        // &H and &O.
        p.base_shift = if at(i + 1) | 0x20 == 0x68 { 4 } else { 3 };
        let start = i + 2;
        i = start;
        // A digit past the room overflows, and it and what follows are
        // left unread: Windows 98 SE reads "&H123456" with room for two
        // digits as "&H12" (fixtures/probe-msxml-dom, "VarParseNumFromStr
        // \"&H123456\" cDig 2").
        while let Some(v) = digit_value(at(i), p.base_shift) {
            if v != 0 || !p.digits.is_empty() {
                if p.digits.len() == room {
                    overflow = true;
                    break;
                }
                p.digits.push(v);
            }
            i += 1;
        }
        // No digit after "&H" or "&O" is no number. A first digit past a
        // room of none is a digit all the same, which overflows above.
        if digit_value(at(start), p.base_shift).is_none() {
            return none(&p);
        }
        p.out_flags |= NUMPRS_HEX_OCT;
        if p.digits.is_empty() {
            p.digits.push(0);
        }
    } else {
        let mut seen = false;
        let mut point = false;
        let mut exact = true;
        loop {
            let c = at(i);
            if is_digit(c) {
                seen = true;
                let v = (c - b'0' as u16) as u8;
                if v != 0 || !p.digits.is_empty() {
                    if p.digits.len() < room {
                        p.digits.push(v);
                        if point {
                            p.pwr10 -= 1;
                        }
                    } else {
                        exact &= v == 0;
                        if !point {
                            p.pwr10 += 1;
                        }
                    }
                } else if point {
                    p.pwr10 -= 1;
                }
            } else if c == COMMA && flags & NUMPRS_THOUSANDS != 0 && !point {
                p.out_flags |= NUMPRS_THOUSANDS;
            } else if c == POINT && flags & NUMPRS_DECIMAL != 0 && !point {
                point = true;
                p.out_flags |= NUMPRS_DECIMAL;
            } else {
                break;
            }
            i += 1;
        }
        if !seen {
            return none(&p);
        }
        if !exact {
            p.out_flags |= NUMPRS_INEXACT;
        }
        // An exponent: "e", "E", "d" or "D", a sign and digits. Windows
        // 98 SE's VarParseNumFromStr reads "2d1" as 2 with the exponent
        // 1 (fixtures/probe-msxml-dom, "VarParseNumFromStr").
        if flags & NUMPRS_EXPONENT != 0 && matches!(at(i) | 0x20, 0x64 | 0x65) {
            let mut j = i + 1;
            let negative = at(j) == MINUS;
            if matches!(at(j), PLUS | MINUS) {
                j += 1;
            }
            if is_digit(at(j)) {
                let mut e: i64 = 0;
                while is_digit(at(j)) {
                    e = (e * 10 + (at(j) - b'0' as u16) as i64).min(i64::from(i32::MAX) * 4);
                    j += 1;
                }
                // An exponent of 10^9 or more isn't read: it overflows,
                // and it and what follows are left over. Windows 98 SE
                // reads "1e999999999" and "1e-999999999" and stops at the
                // exponent of "1e2000000000", "1e-2147483639" and
                // "1.0e-2147483648", whatever the power of ten before it
                // (fixtures/probe-msxml-dom, "VarParseNumFromStr"). Where
                // between 999999999 and 2000000000 it starts isn't
                // probed: 10^9 is rust-dos's choice (#4008).
                if e < 1_000_000_000 {
                    let e = if negative { -e } else { e };
                    let pwr10 = p.pwr10 as i64 + e;
                    p.pwr10 = pwr10.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
                    p.out_flags |= NUMPRS_EXPONENT;
                    i = j;
                } else {
                    overflow = true;
                }
            }
        }
        if p.digits.is_empty() {
            p.digits.push(0);
            p.pwr10 = 0;
        } else {
            while p.digits.len() > 1 && p.digits.last() == Some(&0) && p.pwr10 < i32::MAX {
                p.digits.pop();
                p.pwr10 += 1;
            }
        }
    }
    // What may come after it.
    loop {
        let c = at(i);
        if flags & NUMPRS_TRAILING_WHITE != 0 && is_space(c) {
            p.out_flags |= NUMPRS_TRAILING_WHITE;
        } else if flags & NUMPRS_TRAILING_PLUS != 0
            && c == PLUS
            && p.out_flags
                & (NUMPRS_LEADING_PLUS
                    | NUMPRS_LEADING_MINUS
                    | NUMPRS_TRAILING_PLUS
                    | NUMPRS_TRAILING_MINUS)
                == 0
        {
            p.out_flags |= NUMPRS_TRAILING_PLUS;
        } else if flags & NUMPRS_TRAILING_MINUS != 0
            && c == MINUS
            && p.out_flags
                & (NUMPRS_LEADING_PLUS
                    | NUMPRS_LEADING_MINUS
                    | NUMPRS_TRAILING_PLUS
                    | NUMPRS_TRAILING_MINUS)
                == 0
        {
            p.out_flags |= NUMPRS_TRAILING_MINUS | NUMPRS_NEG;
        } else if flags & NUMPRS_CURRENCY != 0 && c == DOLLAR && p.out_flags & NUMPRS_CURRENCY == 0
        {
            p.out_flags |= NUMPRS_CURRENCY;
        } else if c == CLOSE && open {
            open = false;
            p.out_flags |= NUMPRS_NEG;
        } else {
            break;
        }
        i += 1;
    }
    p.used = i as u32;
    if open {
        return Err((DISP_E_TYPEMISMATCH, p));
    }
    // Characters left over come before an overflow: Windows 98 SE gives
    // "1e99999999999", and "&H123456" with room for two digits,
    // DISP_E_TYPEMISMATCH with NUMPRS_USE_ALL and DISP_E_OVERFLOW without
    // it (fixtures/probe-msxml-dom).
    if flags & NUMPRS_USE_ALL != 0 && i < units.len() {
        return Err((DISP_E_TYPEMISMATCH, p));
    }
    if overflow {
        return Err((DISP_E_OVERFLOW, p));
    }
    Ok(p)
}

/// NUMPARSE's fields.
const NP_DIGITS: u32 = 0;
const NP_IN_FLAGS: u32 = 4;
const NP_OUT_FLAGS: u32 = 8;
const NP_USED: u32 = 12;
const NP_BASE_SHIFT: u32 = 16;
const NP_PWR10: u32 = 20;
const NUMPARSE_SIZE: usize = 24;

/// VarParseNumFromStr(text, lcid, flags, numparse, digits): the number
/// in `text` read as `parse` reads it, with the NUMPARSE's dwInFlags,
/// at most its cDig digits written to `digits`. `flags` are the
/// locale's (LOCALE_NOUSEROVERRIDE), which the formats of English
/// (United States) don't need.
pub fn var_parse_num_from_str(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[text, _lcid, _flags, np, digits] = args else {
        unreachable!()
    };
    if text == 0 || np == 0 || !cpu.bus.guest_probe(np, NUMPARSE_SIZE, true) {
        return Some(E_INVALIDARG);
    }
    let Some(units) = super::variant::wide_z(cpu, text) else {
        return Some(E_INVALIDARG);
    };
    let room = cpu.bus.guest_read_32(np + NP_DIGITS) as i32;
    let in_flags = cpu.bus.guest_read_32(np + NP_IN_FLAGS);
    let room = room.max(0) as usize;
    if room > 0 && !cpu.bus.guest_probe(digits, room, true) {
        return Some(E_INVALIDARG);
    }
    let (hr, p) = match parse(&units, in_flags, room) {
        Ok(p) => (S_OK, p),
        Err((e, p)) => (e, p),
    };
    // `parse` gives zero as one digit even with no room for it: the
    // caller's array, which may be NULL then, gets no more than cDig.
    let count = if p.used == 0 {
        0
    } else {
        p.digits.len().min(room)
    };
    cpu.bus.guest_write_bytes(digits, &p.digits[..count]);
    cpu.bus.guest_write_32(np + NP_DIGITS, count as u32);
    cpu.bus.guest_write_32(np + NP_OUT_FLAGS, p.out_flags);
    cpu.bus.guest_write_32(np + NP_USED, p.used);
    cpu.bus.guest_write_32(np + NP_BASE_SHIFT, p.base_shift);
    cpu.bus.guest_write_32(np + NP_PWR10, p.pwr10 as u32);
    Some(hr)
}

/// VarNumFromParseNum(numparse, digits, vt_bits, out): the number the
/// NUMPARSE and its digits describe, as a VARIANT of the first type
/// `value` picks that `vt_bits` allows.
pub fn var_num_from_parse_num(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[np, digits, vt_bits, out] = args else {
        unreachable!()
    };
    if np == 0
        || !cpu.bus.guest_probe(np, NUMPARSE_SIZE, false)
        || !cpu.bus.guest_probe(out, 16, true)
    {
        return Some(E_INVALIDARG);
    }
    let count = (cpu.bus.guest_read_32(np + NP_DIGITS) as i32).max(0) as usize;
    if count > 0 && !cpu.bus.guest_probe(digits, count, false) {
        return Some(E_INVALIDARG);
    }
    let mut d = vec![0u8; count];
    cpu.bus.guest_read_bytes(digits, &mut d);
    let p = Parsed {
        digits: d,
        out_flags: cpu.bus.guest_read_32(np + NP_OUT_FLAGS),
        used: cpu.bus.guest_read_32(np + NP_USED),
        base_shift: cpu.bus.guest_read_32(np + NP_BASE_SHIFT),
        pwr10: cpu.bus.guest_read_32(np + NP_PWR10) as i32,
    };
    // OLEAUT32 2.40 has no 64-bit integer VARIANTs (VariantClear and
    // VariantCopy refuse them), so it makes none here either.
    match value(&p, vt_bits & !(1 << VT_I8 | 1 << VT_UI8)) {
        Ok(n) => {
            cpu.bus.guest_fill(out, 16, 0);
            match n {
                Number::Bits(vt, bits) => {
                    cpu.bus.guest_write_16(out, vt);
                    cpu.bus.guest_write_bytes(out + 8, &bits.to_le_bytes());
                }
                Number::Dec(dec) => {
                    let mut b = dec.to_bytes();
                    b[..2].copy_from_slice(&VT_DECIMAL.to_le_bytes());
                    cpu.bus.guest_write_bytes(out, &b);
                }
            }
            Some(S_OK)
        }
        Err(e) => Some(e),
    }
}

const VT_DECIMAL: u16 = 14;

/// A number VarNumFromParseNum makes: a VARIANT's type and its value's
/// bytes, or a DECIMAL.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Bits(u16, u64),
    Dec(Decimal),
}

/// VTBIT_<type> is 1 << VT_<type> (oleauto.h).
const VT_I2: u16 = 2;
const VT_I4: u16 = 3;
const VT_R4: u16 = 4;
const VT_R8: u16 = 5;
const VT_CY: u16 = 6;
const VT_I1: u16 = 16;
const VT_UI1: u16 = 17;
const VT_UI2: u16 = 18;
const VT_UI4: u16 = 19;
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;

/// The integer types, smallest first, with their ranges.
const INTEGERS: [(u16, i128, i128); 8] = [
    (VT_I1, i8::MIN as i128, i8::MAX as i128),
    (VT_UI1, 0, u8::MAX as i128),
    (VT_I2, i16::MIN as i128, i16::MAX as i128),
    (VT_UI2, 0, u16::MAX as i128),
    (VT_I4, i32::MIN as i128, i32::MAX as i128),
    (VT_UI4, 0, u32::MAX as i128),
    (VT_I8, i64::MIN as i128, i64::MAX as i128),
    (VT_UI8, 0, u64::MAX as i128),
];

/// The exact value `p` describes: its sign, its digits as a whole
/// number, and the power of ten to multiply that by. A hexadecimal or
/// octal number is a whole number of its digits, up to 32 bits:
/// DISP_E_OVERFLOW for one larger, as VarNumFromParseNum takes no more
/// (Microsoft's page on it, "Remarks").
fn exact(p: &Parsed) -> Result<(bool, u128, i32), u32> {
    let negative = p.out_flags & NUMPRS_NEG != 0;
    if p.base_shift != 0 {
        let mut v: u128 = 0;
        for &d in &p.digits {
            v = v << p.base_shift | (d as u128 & ((1 << p.base_shift) - 1));
            if v > u32::MAX as u128 {
                return Err(DISP_E_OVERFLOW);
            }
        }
        return Ok((negative, v, 0));
    }
    // A caller's array may hold more digits than a u128 does: those
    // past the 38th only move the decimal point.
    let mut m: u128 = 0;
    let mut pwr10 = p.pwr10;
    for (i, &d) in p.digits.iter().enumerate() {
        if i < 38 {
            m = m * 10 + (d % 10) as u128;
        } else {
            pwr10 = pwr10.saturating_add(1);
        }
    }
    Ok((negative, m, pwr10))
}

/// 10^`n`, if it fits.
fn pow10(n: u32) -> Option<u128> {
    10u128.checked_pow(n)
}

/// The whole number nearest to `m` × 10^`pwr10` (half to even), and
/// whether that is exact; None if it is too big for an i128.
fn whole(m: u128, pwr10: i32) -> Option<(u128, bool)> {
    if pwr10 >= 0 {
        return Some((m.checked_mul(pow10(pwr10 as u32)?)?, true));
    }
    let Some(div) = pow10(pwr10.unsigned_abs()) else {
        // Smaller than one half.
        return Some((0, m == 0));
    };
    let (q, r) = (m / div, m % div);
    let up = r > div / 2 || r == div / 2 && q % 2 == 1;
    Some((q + up as u128, r == 0))
}

/// `m` × 10^`pwr10` as the nearest double.
fn to_f64(m: u128, pwr10: i32) -> f64 {
    format!("{m}e{pwr10}").parse().unwrap_or(f64::INFINITY)
}

/// The number `p` describes, of the first type `vt_bits` (VTBIT_*)
/// allows, in this order: the smallest integer type that holds it
/// exactly; VT_R4 where it is within its range, then VT_R8, infinity
/// past its range; VT_CY and VT_DECIMAL where it fits, rounded to their
/// decimals; then the smallest integer type that holds it rounded half
/// to even.
/// DISP_E_OVERFLOW when none of them holds it. Precision lost to a
/// real type isn't an error (Microsoft's page on VarNumFromParseNum).
pub fn value(p: &Parsed, vt_bits: u32) -> Result<Number, u32> {
    let allows = |vt: u16| vt_bits & (1 << vt) != 0;
    let (negative, m, pwr10) = exact(p)?;
    let rounded = whole(m, pwr10);
    let signed = |w: u128| -> i128 { if negative { -(w as i128) } else { w as i128 } };
    let integer = |w: u128| -> Option<Number> {
        if w > i128::MAX as u128 {
            return None;
        }
        let i = signed(w);
        INTEGERS
            .iter()
            .find(|&&(vt, min, max)| allows(vt) && (min..=max).contains(&i))
            .map(|&(vt, _, _)| Number::Bits(vt, i as u64 & integer_mask(vt)))
    };
    if let Some((w, true)) = rounded
        && let Some(n) = integer(w)
    {
        return Ok(n);
    }
    let f = to_f64(m, pwr10);
    let f = if negative { -f } else { f };
    if allows(VT_R4) && f.abs() <= f32::MAX as f64 {
        return Ok(Number::Bits(VT_R4, (f as f32).to_bits() as u64));
    }
    // A double past its range is infinity, as Windows 98 SE gives
    // "1e400" for VTBIT_R8 alone and with VTBIT_R4, VTBIT_I4 or
    // VTBIT_DECIMAL (fixtures/probe-msxml-dom, "OLE Automation").
    if allows(VT_R8) {
        return Ok(Number::Bits(VT_R8, f.to_bits()));
    }
    if allows(VT_CY)
        && let Some((w, _)) = whole(m, pwr10.saturating_add(4))
        && w <= i64::MAX as u128 + negative as u128
    {
        return Ok(Number::Bits(VT_CY, signed(w) as i64 as u64));
    }
    if allows(VT_DECIMAL)
        && let Ok(d) = super::decimal::from_digits(negative, m, pwr10)
    {
        return Ok(Number::Dec(d));
    }
    if let Some((w, _)) = rounded
        && let Some(n) = integer(w)
    {
        return Ok(n);
    }
    Err(DISP_E_OVERFLOW)
}

/// The bits of a value of the integer type `vt`.
fn integer_mask(vt: u16) -> u64 {
    match vt {
        VT_I1 | VT_UI1 => 0xFF,
        VT_I2 | VT_UI2 => 0xFFFF,
        VT_I4 | VT_UI4 => 0xFFFF_FFFF,
        _ => u64::MAX,
    }
}

/// The number `p` describes as `variant::parse_number` gives it: a
/// whole number when it is one and fits, else the nearest double.
/// DISP_E_OVERFLOW for a hexadecimal or octal number past 32 bits
/// (`exact`), and for one past a double's range.
pub fn number(p: &Parsed) -> Result<super::variant::Num, u32> {
    use super::variant::Num;
    let (negative, m, pwr10) = exact(p)?;
    let sign = |i: i128| if negative { -i } else { i };
    match whole(m, pwr10) {
        Some((w, true)) if w <= i128::MAX as u128 => Ok(Num::Int(sign(w as i128))),
        _ => {
            let f = to_f64(m, pwr10);
            if !f.is_finite() {
                return Err(DISP_E_OVERFLOW);
            }
            Ok(Num::Real(if negative { -f } else { f }))
        }
    }
}

/// The double `p` describes, ±infinity past a double's range, and -0
/// for a negative zero, as Windows 98 SE gives "1e400", "-0" and
/// "-1e-400" (fixtures/probe-msxml-dom, "VarR8FromStr" and the bytes
/// lines).
pub fn real(p: &Parsed) -> Result<f64, u32> {
    let (negative, m, pwr10) = exact(p)?;
    let f = to_f64(m, pwr10);
    Ok(if negative { -f } else { f })
}

/// `parse`'s error as the Var<type>FromStr functions and
/// VariantChangeType give it: DISP_E_OVERFLOW stays, as it is what
/// VarParseNumFromStr returns for too many hexadecimal or octal digits
/// or an exponent of 10^9 or more, and the rest is DISP_E_TYPEMISMATCH.
pub fn parse_error((hr, _): (u32, Parsed)) -> u32 {
    if hr == DISP_E_OVERFLOW {
        DISP_E_OVERFLOW
    } else {
        DISP_E_TYPEMISMATCH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// What `parse` gives for `s`: the HRESULT, the digits, the flags,
    /// the characters read and the power of ten.
    fn parsed(s: &str, flags: u32) -> (u32, Vec<u8>, u32, u32, i32) {
        let (hr, p) = match parse(&units(s), flags, 30) {
            Ok(p) => (S_OK, p),
            Err((e, p)) => (e, p),
        };
        (hr, p.digits, p.out_flags, p.used, p.pwr10)
    }

    /// The dwInFlags the Visual Basic 5 runtime's Val() passes.
    const VB_VAL: u32 = NUMPRS_LEADING_PLUS
        | NUMPRS_LEADING_MINUS
        | NUMPRS_HEX_OCT
        | NUMPRS_DECIMAL
        | NUMPRS_EXPONENT;

    #[test]
    fn decimal_numbers_keep_their_significant_digits() {
        assert_eq!(
            parsed("12.5", VB_VAL),
            (S_OK, vec![1, 2, 5], NUMPRS_DECIMAL, 4, -1)
        );
        assert_eq!(
            parsed("-1.50e3", VB_VAL),
            (
                S_OK,
                vec![1, 5],
                NUMPRS_LEADING_MINUS | NUMPRS_NEG | NUMPRS_DECIMAL | NUMPRS_EXPONENT,
                7,
                2
            )
        );
        // Leading zeros go, and trailing ones move the decimal point.
        assert_eq!(parsed("007", VB_VAL), (S_OK, vec![7], 0, 3, 0));
        assert_eq!(parsed("1500", VB_VAL), (S_OK, vec![1, 5], 0, 4, 2));
        assert_eq!(
            parsed("0.0100", VB_VAL),
            (S_OK, vec![1], NUMPRS_DECIMAL, 6, -2)
        );
        // Zero is one digit, 0.
        assert_eq!(
            parsed("0.000", VB_VAL),
            (S_OK, vec![0], NUMPRS_DECIMAL, 5, 0)
        );
        // Val() reads up to what isn't a number.
        assert_eq!(parsed("12abc", VB_VAL), (S_OK, vec![1, 2], 0, 2, 0));
        // An "e" without digits isn't an exponent.
        assert_eq!(
            parsed("1.5e", VB_VAL),
            (S_OK, vec![1, 5], NUMPRS_DECIMAL, 3, -1)
        );
        // "d" starts one too, and an exponent past a double's range is
        // read, as Windows 98 SE reads them (fixtures/probe-msxml-dom,
        // "VarParseNumFromStr").
        assert_eq!(
            parsed("2d1", NUMPRS_STD),
            (S_OK, vec![2], NUMPRS_EXPONENT, 3, 1)
        );
        assert_eq!(
            parsed("2D1", NUMPRS_STD),
            (S_OK, vec![2], NUMPRS_EXPONENT, 3, 1)
        );
        assert_eq!(
            parsed("-1e400", NUMPRS_STD),
            (
                S_OK,
                vec![1],
                NUMPRS_EXPONENT | NUMPRS_LEADING_MINUS | NUMPRS_NEG,
                6,
                400
            )
        );
    }

    #[test]
    fn features_are_taken_only_when_asked_for() {
        // No flags: decimal digits only.
        assert_eq!(parsed("-5", 0).0, DISP_E_TYPEMISMATCH);
        assert_eq!(parsed("1.5", 0), (S_OK, vec![1], 0, 1, 0));
        assert_eq!(parsed(" 5", 0).0, DISP_E_TYPEMISMATCH);
        let std = parsed(" $1,234.50- ", NUMPRS_STD);
        assert_eq!(std.0, S_OK);
        assert_eq!(std.1, vec![1, 2, 3, 4, 5]);
        assert_eq!(
            std.2,
            NUMPRS_LEADING_WHITE
                | NUMPRS_CURRENCY
                | NUMPRS_THOUSANDS
                | NUMPRS_DECIMAL
                | NUMPRS_TRAILING_MINUS
                | NUMPRS_NEG
                | NUMPRS_TRAILING_WHITE
        );
        assert_eq!((std.3, std.4), (12, -1));
        // With NUMPRS_USE_ALL, what is left over is an error.
        assert_eq!(parsed("12abc", NUMPRS_STD).0, DISP_E_TYPEMISMATCH);
    }

    #[test]
    fn errors_say_what_was_read() {
        // No number: nothing read and no digits.
        assert_eq!(
            parsed("abc", NUMPRS_STD),
            (DISP_E_TYPEMISMATCH, vec![], 0, 0, 0)
        );
        assert_eq!(parsed("", VB_VAL).0, DISP_E_TYPEMISMATCH);
        // A "(" not closed: all of it read, as if it were.
        let open = parsed("(42", NUMPRS_STD);
        assert_eq!(open.0, DISP_E_TYPEMISMATCH);
        assert_eq!((open.1, open.3), (vec![4, 2], 3));
        let closed = parsed("(42)", NUMPRS_STD);
        assert_eq!(closed, (S_OK, vec![4, 2], NUMPRS_PARENS | NUMPRS_NEG, 4, 0));
        // An exponent too big: the digits, but not the exponent, and an
        // overflow, or DISP_E_TYPEMISMATCH with NUMPRS_USE_ALL, as on
        // Windows 98 SE (fixtures/probe-msxml-dom).
        let (hr, p) = parse(&units("1e99999999999"), NUMPRS_STD & !NUMPRS_USE_ALL, 30)
            .err()
            .unwrap();
        assert_eq!(
            (hr, p.digits, p.used, p.out_flags),
            (DISP_E_OVERFLOW, vec![1], 1, 0)
        );
        assert_eq!(parsed("1e2147483648", NUMPRS_STD).0, DISP_E_TYPEMISMATCH);
        assert_eq!(parsed("1e-99999999999", NUMPRS_STD).0, DISP_E_TYPEMISMATCH);
        // "10e2147483647" stops after "10", with the power of ten 1.
        let ten = parsed("10e2147483647", NUMPRS_STD);
        assert_eq!(
            (ten.0, ten.1, ten.3, ten.4),
            (DISP_E_TYPEMISMATCH, vec![1], 2, 1)
        );
        let tenth = parsed("0.1e-2147483648", NUMPRS_STD);
        assert_eq!((tenth.0, tenth.3, tenth.4), (DISP_E_TYPEMISMATCH, 3, -1));
        let one = parsed("1.0e-2147483648", NUMPRS_STD);
        assert_eq!(
            (one.0, one.1, one.3, one.4),
            (DISP_E_TYPEMISMATCH, vec![1], 3, 0)
        );
        // An exponent below 10^9 is read, one of 2000000000 isn't.
        let big = NUMPRS_STD & !NUMPRS_USE_ALL;
        assert_eq!(parsed("1e999999999", big).4, 999999999);
        assert_eq!(parsed("1e-999999999", big).4, -999999999);
        assert_eq!(parsed("1.5e-214748364", big).4, -214748365);
        assert_eq!(parsed("1e0000000000002", big).4, 2);
        let two = parsed("1e2000000000", big);
        assert_eq!((two.0, two.3, two.4), (DISP_E_OVERFLOW, 1, 0));
        // Hexadecimal digits past the room are left unread.
        for (flags, hr) in [(big, DISP_E_OVERFLOW), (NUMPRS_STD, DISP_E_TYPEMISMATCH)] {
            for t in ["&H123456", "&H123456x"] {
                let (e, p) = parse(&units(t), flags, 2).err().unwrap();
                assert_eq!((e, p.digits, p.used), (hr, vec![1, 2], 4), "{t}");
            }
        }
    }

    #[test]
    fn more_digits_than_room() {
        // Decimal digits past the room are dropped and make it inexact;
        // whole ones move the decimal point.
        let p = parse(&units("123456789"), NUMPRS_STD, 5).unwrap();
        assert_eq!(p.digits, vec![1, 2, 3, 4, 5]);
        assert_eq!((p.pwr10, p.out_flags & NUMPRS_INEXACT), (4, NUMPRS_INEXACT));
        let p = parse(&units("1234500000"), NUMPRS_STD, 5).unwrap();
        assert_eq!((p.pwr10, p.out_flags & NUMPRS_INEXACT), (5, 0));
        // Hexadecimal digits past it are an overflow and aren't read, so
        // NUMPRS_USE_ALL finds them left over, as on Windows 98 SE
        // (fixtures/probe-msxml-dom, "&H123456" with room for two).
        let (hr, p) = parse(&units("&H123456"), NUMPRS_STD, 5).err().unwrap();
        assert_eq!(
            (hr, p.digits, p.used),
            (DISP_E_TYPEMISMATCH, vec![1, 2, 3, 4, 5], 7)
        );
        // With no room, the first digit that isn't a leading zero is past
        // it: "&H5" overflows after "&H" as "&H05" does after "&H0", and
        // both are read as hexadecimal (NUMPRS_HEX_OCT).
        let big = NUMPRS_STD & !NUMPRS_USE_ALL;
        for (t, used) in [("&H5", 2), ("&H05", 3)] {
            let (hr, p) = parse(&units(t), big, 0).err().unwrap();
            assert_eq!(
                (hr, p.used, p.out_flags & NUMPRS_HEX_OCT),
                (DISP_E_OVERFLOW, used, NUMPRS_HEX_OCT),
                "{t}"
            );
        }
    }

    #[test]
    fn hexadecimal_and_octal() {
        assert_eq!(
            parsed("&H1F", VB_VAL),
            (S_OK, vec![1, 15], NUMPRS_HEX_OCT, 4, 0)
        );
        let p = parse(&units("&o0777"), VB_VAL, 30).unwrap();
        assert_eq!((p.digits, p.base_shift), (vec![7, 7, 7], 3));
        assert_eq!(parse(&units("&H1F"), VB_VAL, 30).unwrap().base_shift, 4);
        // "&H" with no digits isn't a number.
        assert_eq!(parsed("&H", VB_VAL).0, DISP_E_TYPEMISMATCH);
        assert_eq!(
            parsed("&H10", NUMPRS_STD & !NUMPRS_HEX_OCT).0,
            DISP_E_TYPEMISMATCH
        );
    }

    fn number_of(s: &str, bits: u32) -> Result<Number, u32> {
        let p = parse(&units(s), NUMPRS_STD, 30).unwrap();
        value(&p, bits)
    }

    fn bit(vt: u16) -> u32 {
        1 << vt
    }

    /// The bits the Visual Basic 5 runtime's Val() asks for, for a number
    /// without an exponent: VT_I2, VT_I4, VT_R8, VT_CY and VT_DECIMAL.
    const VB_BITS: u32 = 0x406C;

    #[test]
    fn the_smallest_type_allowed_holds_the_number() {
        assert_eq!(number_of("12", VB_BITS), Ok(Number::Bits(VT_I2, 12)));
        assert_eq!(
            number_of("-40000", VB_BITS),
            Ok(Number::Bits(VT_I4, -40000i32 as u32 as u64))
        );
        assert_eq!(
            number_of("12.5", VB_BITS),
            Ok(Number::Bits(VT_R8, 12.5f64.to_bits()))
        );
        let all = bit(VT_I1) | bit(VT_UI1) | bit(VT_I2) | bit(VT_UI2) | bit(VT_I4) | bit(VT_UI4);
        assert_eq!(number_of("-1", all), Ok(Number::Bits(VT_I1, 0xFF)));
        assert_eq!(number_of("200", all), Ok(Number::Bits(VT_UI1, 200)));
        assert_eq!(number_of("40000", all), Ok(Number::Bits(VT_UI2, 40000)));
        assert_eq!(
            number_of("3000000000", all),
            Ok(Number::Bits(VT_UI4, 3_000_000_000))
        );
        assert_eq!(number_of("5000000000", all), Err(DISP_E_OVERFLOW));
        // Hexadecimal is a whole number of its digits.
        assert_eq!(
            number_of("&HFFFF", bit(VT_I4)),
            Ok(Number::Bits(VT_I4, 0xFFFF))
        );
        assert_eq!(number_of("&H123456789", bit(VT_R8)), Err(DISP_E_OVERFLOW));
    }

    #[test]
    fn reals_currency_and_decimals() {
        let r4 = number_of("0.1", bit(VT_R4)).unwrap();
        assert_eq!(r4, Number::Bits(VT_R4, 0.1f32.to_bits() as u64));
        assert_eq!(number_of("1e39", bit(VT_R4)), Err(DISP_E_OVERFLOW));
        assert_eq!(
            number_of("1e39", bit(VT_R4) | bit(VT_R8)),
            Ok(Number::Bits(VT_R8, 1e39f64.to_bits()))
        );
        // Past a double's range, VT_R8 is infinity on Windows 98 SE
        // (fixtures/probe-msxml-dom, "OLE Automation").
        let inf = Ok(Number::Bits(VT_R8, f64::INFINITY.to_bits()));
        assert_eq!(number_of("1e400", bit(VT_R8)), inf);
        assert_eq!(number_of("1e400", bit(VT_R4) | bit(VT_R8)), inf);
        assert_eq!(number_of("1e400", bit(VT_I4) | bit(VT_R8)), inf);
        assert_eq!(number_of("1e400", bit(VT_DECIMAL) | bit(VT_R8)), inf);
        assert_eq!(number_of("1e400", bit(VT_R4)), Err(DISP_E_OVERFLOW));
        // Currency keeps four decimals, rounded half to even.
        assert_eq!(
            number_of("1.23455", bit(VT_CY)),
            Ok(Number::Bits(VT_CY, 12346))
        );
        assert_eq!(
            number_of("-2.5", bit(VT_CY)),
            Ok(Number::Bits(VT_CY, -25000i64 as u64))
        );
        assert_eq!(
            number_of("922337203685477.5808", bit(VT_CY)),
            Err(DISP_E_OVERFLOW)
        );
        let d = number_of("-1234.5678", bit(VT_DECIMAL)).unwrap();
        let want = Decimal {
            mantissa: 12345678,
            scale: 4,
            negative: true,
        };
        assert_eq!(d, Number::Dec(want));
        assert_eq!(
            number_of("79228162514264337593543950336", bit(VT_DECIMAL)),
            Err(DISP_E_OVERFLOW)
        );
    }

    #[test]
    fn only_integers_round_half_to_even() {
        assert_eq!(number_of("2.5", bit(VT_I4)), Ok(Number::Bits(VT_I4, 2)));
        assert_eq!(number_of("3.5", bit(VT_I4)), Ok(Number::Bits(VT_I4, 4)));
        assert_eq!(
            number_of("-2.5", bit(VT_I2)),
            Ok(Number::Bits(VT_I2, 0xFFFE))
        );
        assert_eq!(number_of("0.4", bit(VT_UI1)), Ok(Number::Bits(VT_UI1, 0)));
        assert_eq!(number_of("1e-40", bit(VT_I4)), Ok(Number::Bits(VT_I4, 0)));
    }
}
