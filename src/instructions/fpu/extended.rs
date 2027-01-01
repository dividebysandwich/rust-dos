//! FYL2X, FYL2XP1 and F2XM1 to the 64 bits of an x87 register.
//!
//! Intel gives the error of a Pentium's and later ones' results, rounding
//! to nearest, as less than 1 unit in the last of the register's 64 bits,
//! and as up to 1.35 for FYL2X and FYL2XP1 where y isn't 1 (SDM volume 1,
//! 8.3.10, "Transcendental Instruction Accuracy"). A host double has 53
//! bits. That is too few for a program that puts a power of whole numbers
//! together from FYL2X, FRNDINT, F2XM1 and FSCALE and rounds it to a
//! double: 10^2 came out as 99.99999999999997, which a conversion to an
//! integer cuts to 99, where a Ryzen gives 100.
//!
//! The work is done on pairs of doubles (double-double arithmetic, about
//! 104 bits), with additions, multiplications and divisions only, so
//! every host gives the same bits. The results are rounded once to 64
//! bits, or to a denormal's fewer, as the control word's rounding field
//! says. What a real CPU gives is in
//! `tests/cpu/data/x87-transcendental.txt`.

/// A finite number other than 0 as an x87 register holds a normal one:
/// `mant` (top bit set) times 2^(`exp` - 63), negative if `neg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ext {
    pub neg: bool,
    pub exp: i32,
    pub mant: u64,
}

/// A result rounded to a register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rounded {
    /// The register's 80 bits.
    pub bits: u128,
    /// Whether rounding made it larger in magnitude (C1).
    pub up: bool,
    /// Whether it is too large for a register (OE), which makes it an
    /// infinity or the largest number, or below the normal numbers (UE).
    pub overflow: bool,
    pub underflow: bool,
}

/// The sum of two doubles, the second much smaller than the first.
#[derive(Clone, Copy)]
struct Dd(f64, f64);

const LN2: Dd = Dd(
    f64::from_bits(0x3FE6_2E42_FEFA_39EF),
    f64::from_bits(0x3C7A_BC9E_3B39_803F),
);
const LOG2E: Dd = Dd(
    f64::from_bits(0x3FF7_1547_652B_82FE),
    f64::from_bits(0x3C77_77D0_FFDA_0D24),
);

/// a + b exactly, as a sum and what it left out (Knuth).
#[inline]
const fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// `two_sum` for |a| >= |b|.
#[inline]
const fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    (s, b - (s - a))
}

/// A double as two of 26 bits each (Veltkamp).
#[inline]
const fn split(a: f64) -> (f64, f64) {
    let t = 134_217_729.0 * a;
    let hi = t - (t - a);
    (hi, a - hi)
}

/// a * b exactly, as a product and what it left out (Dekker).
#[inline]
const fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let ((ah, al), (bh, bl)) = (split(a), split(b));
    (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
}

impl Dd {
    const fn add(self, o: Dd) -> Dd {
        let (s, e) = two_sum(self.0, o.0);
        let (t, f) = two_sum(self.1, o.1);
        let (s, e) = quick_two_sum(s, e + t);
        let (s, e) = quick_two_sum(s, e + f);
        Dd(s, e)
    }

    /// `add` in fewer steps. Where the sum is much smaller than the two, it
    /// keeps only the bits that the larger of them has.
    #[inline]
    fn plus(self, o: Dd) -> Dd {
        let (s, e) = two_sum(self.0, o.0);
        let (s, e) = quick_two_sum(s, e + (self.1 + o.1));
        Dd(s, e)
    }

    const fn mul(self, o: Dd) -> Dd {
        let (p, e) = two_prod(self.0, o.0);
        let (p, e) = quick_two_sum(p, e + (self.0 * o.1 + self.1 * o.0));
        Dd(p, e)
    }

    const fn div(self, o: Dd) -> Dd {
        let q1 = self.0 / o.0;
        let r = self.add(o.mul(Dd(-q1, 0.0)));
        let q2 = r.0 / o.0;
        let r = r.add(o.mul(Dd(-q2, 0.0)));
        let q3 = r.0 / o.0;
        let (q, e) = quick_two_sum(q1, q2);
        Dd(q, e).add(Dd(q3, 0.0))
    }

    const fn neg(self) -> Dd {
        Dd(-self.0, -self.1)
    }

    /// Times 2^n, exact while the result stays a normal double.
    const fn scale(self, n: i32) -> Dd {
        let f = f64::from_bits(((1023 + n) as u64) << 52);
        Dd(self.0 * f, self.1 * f)
    }
}

/// `mant` * 2^-63, which is in [1, 2): all 64 bits.
const fn mant_dd(mant: u64) -> Dd {
    const UNIT: f64 = 1.0 / 9_223_372_036_854_775_808.0;
    Dd((mant & !0x7FF) as f64 * UNIT, (mant & 0x7FF) as f64 * UNIT)
}

/// How many parts of [1, 2) have a logarithm in `LOG2_AT`.
const PARTS: usize = 128;

/// The reciprocal of the middle of the part `i`, to 20 bits. A number of
/// the part times it is within 2^-7.9 of 1, and its product with one of 26
/// bits is exact.
const fn reciprocal(i: usize) -> f64 {
    const BITS: f64 = (1 << 20) as f64;
    let r = 1.0 / (1.0 + (2 * i + 1) as f64 / (2 * PARTS) as f64);
    (r * BITS) as i64 as f64 / BITS
}

/// 1 / 1, 1 / 3, 1 / 5 and so on.
const ODD: [Dd; 40] = {
    let mut t = [Dd(1.0, 0.0); 40];
    let mut k = 1;
    while k < t.len() {
        t[k] = Dd(1.0, 0.0).div(Dd((2 * k + 1) as f64, 0.0));
        k += 1;
    }
    t
};

/// 1 / 1!, 1 / 2!, 1 / 3! and so on.
const INVERSE_FACTORIAL: [Dd; 30] = {
    let mut t = [Dd(1.0, 0.0); 30];
    let mut k = 1;
    while k < t.len() {
        t[k] = t[k - 1].div(Dd((k + 1) as f64, 0.0));
        k += 1;
    }
    t
};

/// Each part's reciprocal, and the logarithm to base 2 of 1 over it.
static LOG2_AT: [(f64, Dd); PARTS] = {
    let mut t = [(0.0, Dd(0.0, 0.0)); PARTS];
    let mut i = 0;
    while i < PARTS {
        let r = reciprocal(i);
        // 1 / r = (1 + s) / (1 - s). s is below 1/3, whose 80th power is
        // under 2^-126.
        let (top, rest) = two_sum(1.0, -r);
        let (below, left) = two_sum(1.0, r);
        let s = Dd(top, rest).div(Dd(below, left));
        t[i] = (r, series(s.mul(s), &ODD).mul(s).scale(1).mul(LOG2E));
        i += 1;
    }
    t
};

/// 2^(j / 32) for j from -32 to 32.
static POWER: [Dd; 65] = {
    let mut t = [Dd(1.0, 0.0); 65];
    let mut i = 0;
    while i < 65 {
        let x = Dd((i as f64 - 32.0) / 32.0, 0.0);
        let t_i = x.mul(LN2);
        t[i] = series(t_i, &INVERSE_FACTORIAL).mul(t_i).add(Dd(1.0, 0.0));
        i += 1;
    }
    t
};

/// The sum of the coefficients `c`, each times a power of `x` from 0 on.
const fn series(x: Dd, c: &[Dd]) -> Dd {
    let mut k = c.len() - 1;
    let mut sum = c[k];
    while k > 0 {
        k -= 1;
        sum = sum.mul(x).add(c[k]);
    }
    sum
}

/// `z` + `half` * `z`^2 + `rest` * `z`^3 for a small `z`. `rest` and its
/// product are doubles: for |z| <= 2^-7 they come to less than 2^-15 of
/// the sum, so what the doubles leave out of them is about 2^-66 of it.
#[inline]
fn cubic(z: Dd, half: f64, rest: f64) -> Dd {
    let (q, e) = two_prod(z.0, z.0);
    let e = e + 2.0 * z.0 * z.1;
    // z^2 * half, exact since `half` is 1/2 or -1/2.
    let (s, t) = quick_two_sum(z.0, q * half);
    let low = t + (z.1 + e * half + q * z.0 * rest);
    let (s, t) = quick_two_sum(s, low);
    Dd(s, t)
}

/// The logarithm to base 2 of 1 + `z`, |z| <= 2^-7.
fn log2_1p(z: Dd) -> Dd {
    // 1/3 - z/4 + z^2/5 and so on. The next term is below 2^-73 of z.
    const C: [f64; 8] = [
        1.0 / 3.0,
        -1.0 / 4.0,
        1.0 / 5.0,
        -1.0 / 6.0,
        1.0 / 7.0,
        -1.0 / 8.0,
        1.0 / 9.0,
        -1.0 / 10.0,
    ];
    let rest = C.iter().rev().fold(0.0, |sum, c| sum * z.0 + c);
    cubic(z, -0.5, rest).mul(LOG2E)
}

/// 2^`x` - 1, |x| <= 2^-6.
fn exp2_small(x: Dd) -> Dd {
    // 1/3! + t/4! + t^2/5! and so on, |t| < 2^-6.5. The next term is below
    // 2^-74 of t.
    const C: [f64; 7] = [
        1.0 / 6.0,
        1.0 / 24.0,
        1.0 / 120.0,
        1.0 / 720.0,
        1.0 / 5040.0,
        1.0 / 40320.0,
        1.0 / 362_880.0,
    ];
    let t = x.mul(LN2);
    let rest = C.iter().rev().fold(0.0, |sum, c| sum * t.0 + c);
    cubic(t, 0.5, rest)
}

/// `v` * 2^`scale`, which isn't 0, rounded to a register as rounding field
/// `rc` says (0 nearest, 1 down, 2 up, 3 to zero).
#[inline]
fn round(v: Dd, scale: i32, rc: u16) -> Rounded {
    match round_normal(v, scale, rc) {
        Some(result) => result,
        None => round_any(v, scale, rc),
    }
}

/// `round` for a result that is a normal number and whose high part has
/// the result's exponent. None for the others.
#[inline]
fn round_normal(Dd(h, l): Dd, scale: i32, rc: u16) -> Option<Rounded> {
    let bits = h.to_bits();
    let e = (bits >> 52 & 0x7FF) as i32 - 1023;
    let exp = e + scale + 0x3FFF;
    if !(-900..=900).contains(&e) || !(1..0x7FFF).contains(&exp) {
        return None;
    }
    let neg = h < 0.0;
    // The low part in units of the register's last place: at most 2^10,
    // and exact, as is what is left of it without its whole units.
    let unit = f64::from_bits(((1023 + 63 - e) as u64) << 52);
    let low = if neg { -l } else { l } * unit;
    let whole = low as i32;
    let rest = low - whole as f64;
    let mant = (bits << 11 | 1 << 63).wrapping_add(whole as i64 as u64);
    let odd = mant & 1 != 0;
    let step = match rc & 3 {
        0 if rest > 0.5 || (rest == 0.5 && odd) => 1,
        0 if rest < -0.5 || (rest == -0.5 && odd) => -1,
        0 => 0,
        // Away from zero, and toward it.
        1 if neg => (rest > 0.0) as i64,
        2 if !neg => (rest > 0.0) as i64,
        _ => -((rest < 0.0) as i64),
    };
    let rounded = mant.wrapping_add(step as u64);
    // Below the power of two, whose exponent the high part has, or rounded
    // up to the next one.
    if mant >> 63 == 0 || (mant == 1 << 63 && rest < 0.0) || rounded >> 63 == 0 {
        return None;
    }
    Some(Rounded {
        bits: (neg as u128) << 79 | (exp as u128) << 64 | rounded as u128,
        up: step > 0 || (step == 0 && rest < 0.0),
        overflow: false,
        underflow: false,
    })
}

/// `round` for any result.
#[cold]
fn round_any(v: Dd, scale: i32, rc: u16) -> Rounded {
    let parts = |x: f64| {
        let bits = x.to_bits();
        let e = (bits >> 52 & 0x7FF) as i32;
        let m = bits & ((1 << 52) - 1);
        // (Mantissa, power of two of its last bit.)
        if e == 0 {
            (m, -1074)
        } else {
            (m | 1 << 52, e - 1075)
        }
    };
    let Dd(h, l) = v;
    let neg = h < 0.0;
    let (mh, eh) = parts(h);
    let (ml, el) = parts(l);
    // In units of 2^(eh - 70): the high part has up to 123 bits, and the
    // low part, at most half of the high part's last place, up to 70.
    let mut value = (mh as i128) << 70;
    let mut sticky = false;
    if ml != 0 {
        let shift = el - eh + 70;
        let low = if shift >= 0 {
            (ml as i128) << shift.min(70)
        } else if shift > -64 {
            sticky = ml & ((1 << -shift) - 1) != 0;
            (ml >> -shift) as i128
        } else {
            sticky = true;
            0
        };
        if (l < 0.0) == neg {
            value += low;
        } else {
            // The bits shifted out make the difference that much smaller.
            value -= low + sticky as i128;
        }
    }
    // The magnitude without its last `drop` bits, and whether it was
    // rounded up. At most 2^64.
    let cut = |drop: i32| -> (u128, bool) {
        let (kept, half, rest) = if drop > 126 {
            (0, false, true)
        } else {
            let bit = 1i128 << (drop - 1);
            (
                (value >> drop) as u128,
                value & bit != 0,
                value & (bit - 1) != 0 || sticky,
            )
        };
        let up = match rc & 3 {
            0 => half && (rest || kept & 1 != 0),
            1 => neg && (half || rest),
            2 => !neg && (half || rest),
            _ => false,
        };
        (kept + up as u128, up)
    };
    let top = 127 - value.leading_zeros() as i32;
    // The register's exponent field.
    let exp = top + eh - 70 + scale + 0x3FFF;
    let (mant, up) = cut(top - 63);
    let (exp, mant) = if mant >> 64 != 0 {
        (exp + 1, mant >> 1)
    } else {
        (exp, mant)
    };
    let sign = (neg as u128) << 79;
    if exp >= 0x7FFF {
        // The infinity, or the largest number toward zero.
        let up = match rc & 3 {
            0 => true,
            1 => neg,
            2 => !neg,
            _ => false,
        };
        let bits = if up {
            0x7FFF_8000_0000_0000_0000
        } else {
            0x7FFE_FFFF_FFFF_FFFF_FFFF
        };
        return Rounded {
            bits: sign | bits,
            up,
            overflow: true,
            underflow: false,
        };
    }
    if exp < 1 {
        // Below the normal numbers: rounded once, to the bits a denormal
        // has there. One that rounds up to 2^63 is the least normal
        // number, whose exponent field is 1.
        let field = top + eh - 70 + scale + 0x3FFF;
        let (mant, up) = cut(top - 63 + 1 - field);
        return Rounded {
            bits: sign | (mant >> 63) << 64 | mant,
            up,
            overflow: false,
            underflow: true,
        };
    }
    Rounded {
        bits: sign | (exp as u128) << 64 | mant,
        up,
        overflow: false,
        underflow: false,
    }
}

/// The logarithm to base 2 of `m` * 2^`e`, `m` in [1, 2).
fn log2(m: Dd, e: i32) -> Dd {
    // Beside a power of two the series gives the logarithm alone, so that
    // a small one keeps its bits.
    if m.0 < 1.0 + 1.0 / 128.0 {
        let (h, l) = quick_two_sum(m.0 - 1.0, m.1);
        return Dd(e as f64, 0.0).plus(log2_1p(Dd(h, l)));
    }
    if m.0 > 2.0 - 1.0 / 64.0 {
        let (h, l) = quick_two_sum(m.0 - 2.0, m.1);
        return Dd((e + 1) as f64, 0.0).plus(log2_1p(Dd(h * 0.5, l * 0.5)));
    }
    let (r, log) = LOG2_AT[((m.0 - 1.0) * PARTS as f64) as usize];
    // m * r - 1. The first product is so near 1 that taking 1 off is exact.
    let (high, low) = split(m.0);
    let (h, l) = two_sum(high * r - 1.0, low * r + m.1 * r);
    Dd(e as f64, 0.0).plus(log).plus(log2_1p(Dd(h, l)))
}

/// A number times `y`, signs and exponents included.
fn times(v: Dd, y: Ext, rc: u16) -> Rounded {
    let product = v.mul(mant_dd(y.mant));
    round(if y.neg { product.neg() } else { product }, y.exp, rc)
}

/// FYL2X: `y` * log2(`x`) for a positive `x`. None for x = 1 (a zero).
pub fn ylog2x(x: Ext, y: Ext, rc: u16) -> Option<Rounded> {
    let v = log2(mant_dd(x.mant), x.exp);
    (v.0 != 0.0).then(|| times(v, y, rc))
}

/// FYL2XP1: `y` * log2(`x` + 1). None for an `x` of -1 and less. The
/// instruction is for |x| < 1 - sqrt(2) / 2, and a Ryzen goes on past
/// that.
pub fn ylog2xp1(x: Ext, y: Ext, rc: u16) -> Option<Rounded> {
    if x.neg && x.exp >= 0 {
        return None;
    }
    let sign = |v: Dd| if x.neg { v.neg() } else { v };
    if x.exp < -80 {
        // log2(1 + x) is x / ln 2 to more than 64 bits.
        let v = sign(mant_dd(x.mant).mul(LOG2E));
        let y = Ext {
            exp: y.exp + x.exp,
            ..y
        };
        return Some(times(v, y, rc));
    }
    if x.exp > 80 {
        return ylog2x(x, y, rc);
    }
    let v = sign(mant_dd(x.mant).scale(x.exp));
    if x.exp < -7 {
        // `log2_1p` wants the low part within half a last place.
        let (h, l) = quick_two_sum(v.0, v.1);
        return Some(times(log2_1p(Dd(h, l)), y, rc));
    }
    let sum = v.add(Dd(1.0, 0.0));
    let e = (sum.0.to_bits() >> 52) as i32 - 1023;
    let m = sum.scale(-e);
    Some(times(log2(m, e), y, rc))
}

/// F2XM1: 2^`x` - 1 for an `x` in the instruction's range, |x| <= 1.
/// None outside it.
pub fn exp2m1(x: Ext, rc: u16) -> Option<Rounded> {
    if x.exp > 0 || (x.exp == 0 && x.mant != 1 << 63) {
        return None;
    }
    let m = mant_dd(x.mant);
    let m = if x.neg { m.neg() } else { m };
    if x.exp < -80 {
        // 2^x - 1 is x * ln 2 to more than 64 bits.
        return Some(round(m.mul(LN2), x.exp, rc));
    }
    let v = m.scale(x.exp);
    // 2^(j/32) * 2^r - 1, and for a small x the series alone, which keeps
    // its bits: |r| <= 2^-6 either way.
    if x.exp < -6 {
        return Some(round(exp2_small(v), 0, rc));
    }
    let j = (v.0 * 32.0 + 32.5) as usize;
    let (h, l) = two_sum(v.0, 1.0 - j as f64 / 32.0);
    let power = POWER[j];
    let small = exp2_small(Dd(h, l + v.1));
    let v = power.plus(Dd(-1.0, 0.0)).plus(power.mul(small));
    Some(round(v, 0, rc))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fast way to round gives what the general one gives: ties, powers
    /// of two and the numbers beside them, low parts of either sign, and
    /// results at both ends of the exponent's range. It once took a number
    /// just below a power of two for the power's exponent.
    #[test]
    fn normal_results_round_as_any() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut fast = 0;
        for i in 0..100_000u64 {
            let (a, b, c) = (next(), next(), next());
            let mantissa = match i % 5 {
                0 => 0,
                1 => (1 << 52) - 1,
                2 => 1,
                _ => a >> 12,
            };
            let e = 1013 + a % 20;
            let h = f64::from_bits((a >> 5 & 1) << 63 | e << 52 | mantissa);
            // At most half of the high part's last place.
            let half = f64::from_bits((e - 53) << 52);
            let l = half
                * match b % 5 {
                    0 => 0.0,
                    1 => (b >> 3 & 0x7FF) as f64 / 2048.0,
                    2 => (b >> 3 & 0x7FF | 1) as f64 / 4096.0,
                    3 => 1e-30,
                    _ => (b >> 12) as f64 / (1u64 << 52) as f64,
                };
            let (h, l) = quick_two_sum(h, if c & 1 != 0 { -l } else { l });
            let scale = match i % 7 {
                0 => 16375 + (c >> 1 & 15) as i32,
                1 => -16385 - (c >> 1 & 63) as i32,
                _ => (c >> 1 & 0x3FFF) as i32 - 0x2000,
            };
            for rc in 0..4 {
                if let Some(result) = round_normal(Dd(h, l), scale, rc) {
                    assert_eq!(result, round_any(Dd(h, l), scale, rc), "{h:e} {l:e} {rc}");
                    fast += 1;
                }
            }
        }
        assert!(fast > 200_000, "{fast}");
    }
}
