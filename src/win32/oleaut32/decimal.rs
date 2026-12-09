//! DECIMAL: a 96-bit whole number, a scale of 0 to 28 that divides it by
//! that power of ten, and a sign. Its 16 bytes are wReserved (where a
//! VARIANT has its VARTYPE), scale, sign (80h for negative), Hi32 (the
//! number's top 32 bits) and Lo64 (its low 64 bits), as wtypes.h lays
//! the structure out.

use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, S_OK};

const DISP_E_OVERFLOW: u32 = super::variant::DISP_E_OVERFLOW;

/// The largest scale.
pub const MAX_SCALE: u8 = 28;
/// The largest number a DECIMAL holds, 2^96 - 1.
pub const MAX: u128 = (1 << 96) - 1;
const DECIMAL_NEG: u8 = 0x80;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decimal {
    /// The whole number, at most `MAX`.
    pub mantissa: u128,
    pub scale: u8,
    pub negative: bool,
}

impl Decimal {
    /// The DECIMAL in `b`, or E_INVALIDARG for a scale over 28 or a sign
    /// that isn't 0 or 80h.
    pub fn from_bytes(b: &[u8; 16]) -> Result<Decimal, u32> {
        let (scale, sign) = (b[2], b[3]);
        if scale > MAX_SCALE || sign & !DECIMAL_NEG != 0 {
            return Err(E_INVALIDARG);
        }
        let hi = u32::from_le_bytes(b[4..8].try_into().unwrap()) as u128;
        let lo = u64::from_le_bytes(b[8..16].try_into().unwrap()) as u128;
        Ok(Decimal {
            mantissa: hi << 64 | lo,
            scale,
            negative: sign != 0,
        })
    }

    /// The 16 bytes, wReserved 0.
    pub fn to_bytes(self) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[2] = self.scale;
        b[3] = if self.negative { DECIMAL_NEG } else { 0 };
        b[4..8].copy_from_slice(&((self.mantissa >> 64) as u32).to_le_bytes());
        b[8..16].copy_from_slice(&(self.mantissa as u64).to_le_bytes());
        b
    }

    pub fn from_i64(i: i64) -> Decimal {
        Decimal {
            mantissa: i.unsigned_abs() as u128,
            scale: 0,
            negative: i < 0,
        }
    }

    /// The number, if it is a whole one.
    pub fn whole(self) -> Option<i128> {
        let div = 10u128.pow(self.scale as u32);
        self.mantissa.is_multiple_of(div).then(|| {
            let w = (self.mantissa / div) as i128;
            if self.negative { -w } else { w }
        })
    }

    /// Its digits, with as many decimals as its scale, and a minus sign
    /// if it is negative and not 0.
    pub fn text(self) -> String {
        let digits = format!(
            "{:0>width$}",
            self.mantissa,
            width = self.scale as usize + 1
        );
        let (whole, fraction) = digits.split_at(digits.len() - self.scale as usize);
        let sign = if self.negative && self.mantissa != 0 {
            "-"
        } else {
            ""
        };
        if fraction.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}.{fraction}")
        }
    }

    /// The nearest double.
    pub fn to_f64(self) -> f64 {
        let f = format!("{}e-{}", self.mantissa, self.scale)
            .parse::<f64>()
            .unwrap_or(0.0);
        if self.negative { -f } else { f }
    }
}

/// The DECIMAL `negative` × `mantissa` × 10^`pwr10`, rounded half to
/// even where the scale would pass 28: DISP_E_OVERFLOW if the whole
/// number doesn't fit in 96 bits.
pub fn from_digits(negative: bool, mantissa: u128, pwr10: i32) -> Result<Decimal, u32> {
    let mut m = mantissa;
    let mut pwr10 = pwr10;
    while pwr10 > 0 {
        m = m.checked_mul(10).ok_or(DISP_E_OVERFLOW)?;
        pwr10 -= 1;
    }
    // Too many decimals: drop them, rounding.
    while pwr10 < -(MAX_SCALE as i32) || m > MAX && pwr10 < 0 {
        m = round_div10(m);
        pwr10 += 1;
    }
    if m > MAX {
        return Err(DISP_E_OVERFLOW);
    }
    Ok(Decimal {
        mantissa: m,
        scale: (-pwr10) as u8,
        negative,
    })
}

/// `m` / 10, rounded half to even.
fn round_div10(m: u128) -> u128 {
    let (q, r) = (m / 10, m % 10);
    if r > 5 || r == 5 && q % 2 == 1 {
        q + 1
    } else {
        q
    }
}

/// The DECIMAL at `at`, if it can be read.
pub fn read(cpu: &mut Cpu, at: u32) -> Result<Decimal, u32> {
    if at == 0 || !cpu.bus.guest_probe(at, 16, false) {
        return Err(E_INVALIDARG);
    }
    let mut b = [0u8; 16];
    cpu.bus.guest_read_bytes(at, &mut b);
    Decimal::from_bytes(&b)
}

/// Put the DECIMAL `d` at `out`: S_OK, or E_INVALIDARG if it can't be
/// written.
fn write(cpu: &mut Cpu, out: u32, d: Result<Decimal, u32>) -> Option<u32> {
    let d = match d {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    if out == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_bytes(out, &d.to_bytes());
    Some(S_OK)
}

/// The DECIMAL of the double `f`, from its first `digits` significant
/// digits, rounded: DISP_E_OVERFLOW if it is too big or not a number.
pub fn from_f64(f: f64, digits: usize) -> Result<Decimal, u32> {
    if !f.is_finite() {
        return Err(DISP_E_OVERFLOW);
    }
    if f == 0.0 {
        return Ok(Decimal::default());
    }
    let text = format!("{:.*e}", digits - 1, f.abs());
    let (mantissa, exponent) = text.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a number");
    let whole: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let mut m: u128 = whole.parse().expect("digits");
    let mut pwr10 = exponent - (digits as i32 - 1);
    while m.is_multiple_of(10) && m != 0 {
        m /= 10;
        pwr10 += 1;
    }
    from_digits(f < 0.0, m, pwr10)
}

/// VarDecFromR4(value, out).
pub fn var_dec_from_r4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, out] = args else { unreachable!() };
    let d = from_f64(f32::from_bits(value) as f64, 7);
    write(cpu, out, d)
}

/// VarDecFromR8(value, out).
pub fn var_dec_from_r8(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, out] = args else { unreachable!() };
    let d = from_f64(f64::from_bits((hi as u64) << 32 | lo as u64), 15);
    write(cpu, out, d)
}

/// VarDecFromDate(value, out): the DATE as the double it is.
pub fn var_dec_from_date(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    var_dec_from_r8(cpu, args)
}

/// VarDecFromI4(value, out).
pub fn var_dec_from_i4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[value, out] = args else { unreachable!() };
    write(cpu, out, Ok(Decimal::from_i64(value as i32 as i64)))
}

/// VarDecFromCy(value, out): the currency's ten-thousandths, scale 4.
pub fn var_dec_from_cy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, out] = args else { unreachable!() };
    let cy = ((hi as u64) << 32 | lo as u64) as i64;
    let d = Decimal {
        mantissa: cy.unsigned_abs() as u128,
        scale: 4,
        negative: cy < 0,
    };
    write(cpu, out, Ok(d))
}

/// VarR4FromDec(value, out): the nearest single.
pub fn var_r4_from_dec(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    let d = match read(cpu, at) {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(out, (d.to_f64() as f32).to_bits());
    Some(S_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(mantissa: u128, scale: u8, negative: bool) -> Decimal {
        Decimal {
            mantissa,
            scale,
            negative,
        }
    }

    #[test]
    fn bytes_are_reserved_scale_sign_hi32_lo64() {
        let d = dec(0x1_0000_0002_0000_0003, 3, true);
        let b = d.to_bytes();
        assert_eq!(b, [0, 0, 3, 0x80, 1, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(Decimal::from_bytes(&b), Ok(d));
        let mut bad = b;
        bad[2] = 29;
        assert_eq!(Decimal::from_bytes(&bad), Err(E_INVALIDARG));
        bad = b;
        bad[3] = 0x01;
        assert_eq!(Decimal::from_bytes(&bad), Err(E_INVALIDARG));
    }

    #[test]
    fn reals_keep_their_significant_digits() {
        assert_eq!(from_f64(0.1, 15), Ok(dec(1, 1, false)));
        assert_eq!(
            from_f64(1.0 / 3.0, 15),
            Ok(dec(333_333_333_333_333, 15, false))
        );
        assert_eq!(from_f64(-2.5, 15), Ok(dec(25, 1, true)));
        assert_eq!(from_f64(1e28, 15), Ok(dec(10u128.pow(28), 0, false)));
        assert_eq!(from_f64(8e28, 15), Err(DISP_E_OVERFLOW));
        assert_eq!(from_f64(f64::NAN, 15), Err(DISP_E_OVERFLOW));
        // Past 28 decimals the digits are rounded off.
        assert_eq!(from_f64(1e-29, 15), Ok(dec(0, 28, false)));
        assert_eq!(from_f64(5.5e-28, 15), Ok(dec(6, 28, false)));
        // A single's first 7.
        assert_eq!(from_f64(0.1f32 as f64, 7), Ok(dec(1, 1, false)));
        assert_eq!(from_f64(0.0, 15), Ok(Decimal::default()));
    }

    #[test]
    fn digits_round_half_to_even_past_the_scale() {
        assert_eq!(from_digits(false, 25, -29), Ok(dec(2, 28, false)));
        assert_eq!(from_digits(false, 35, -29), Ok(dec(4, 28, false)));
        assert_eq!(from_digits(true, 12, 2), Ok(dec(1200, 0, true)));
        assert_eq!(from_digits(false, MAX, 1), Err(DISP_E_OVERFLOW));
        // 30 digits with decimals lose the ones past 96 bits.
        let thirty = 123_456_789_012_345_678_901_234_567_890u128;
        let d = from_digits(false, thirty, -2).unwrap();
        assert_eq!(d, dec(12_345_678_901_234_567_890_123_456_789, 1, false));
    }

    #[test]
    fn text_and_values() {
        assert_eq!(dec(15, 1, false).text(), "1.5");
        assert_eq!(dec(150, 2, true).text(), "-1.50");
        assert_eq!(dec(5, 3, false).text(), "0.005");
        assert_eq!(dec(0, 0, true).text(), "0");
        assert_eq!(dec(1200, 2, true).whole(), Some(-12));
        assert_eq!(dec(1250, 2, false).whole(), None);
        assert_eq!(dec(15, 1, true).to_f64(), -1.5);
        assert_eq!(dec(MAX, 0, false).to_f64(), MAX as f64);
    }
}
