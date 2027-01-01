//! FYL2X, FYL2XP1 and F2XM1 to the 64 bits of an x87 register.
//!
//! A Pentium and later give these results to within one unit in the last
//! of the register's 64 bits, whatever precision the control word asks for
//! (Intel SDM volume 1, 8.3.10, "Transcendental Instruction Accuracy"). A
//! host double has 53, and a program that puts the instructions together
//! to a power of whole numbers, as C runtimes' `pow` do (FYL2X, FRNDINT,
//! F2XM1, FSCALE), rounds the 64 bits to a double and expects the exact
//! power: 10^2 from doubles is 99.99999999999997, which a conversion to an
//! integer cuts to 99.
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
const PARTS: usize = 64;

/// The middle of the part `i`.
const fn middle(i: usize) -> f64 {
    1.0 + (2 * i + 1) as f64 / (2 * PARTS) as f64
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

/// The logarithm to base 2 of each part's middle.
static LOG2_AT: [Dd; PARTS] = {
    let mut t = [Dd(0.0, 0.0); PARTS];
    let mut i = 0;
    while i < PARTS {
        // Below 1/3, whose 80th power is under 2^-126.
        let c = middle(i);
        t[i] = log2_ratio(Dd(c - 1.0, 0.0).div(Dd(c + 1.0, 0.0)), 40, 40);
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
        t[i] = expm1(x.mul(LN2), 30, 30).add(Dd(1.0, 0.0));
        i += 1;
    }
    t
};

/// The logarithm to base 2 of (1 + s) / (1 - s), from `terms` terms of the
/// series of 2 * atanh(s). Those after the first `pairs` are so small that
/// doubles hold what they add.
const fn log2_ratio(s: Dd, terms: usize, pairs: usize) -> Dd {
    let s2 = s.mul(s);
    series(s2, &ODD, terms, pairs).mul(s).scale(1).mul(LOG2E)
}

/// The sum of `terms` of the coefficients `c`, each times a power of `x`
/// from 0 on, the first `pairs` of them worked out on pairs of doubles.
const fn series(x: Dd, c: &[Dd], terms: usize, pairs: usize) -> Dd {
    let mut k = terms - 1;
    let mut last = c[k].0;
    while k > pairs {
        k -= 1;
        last = last * x.0 + c[k].0;
    }
    let mut sum = if k == terms - 1 { c[k] } else { Dd(last, 0.0) };
    while k > 0 {
        k -= 1;
        sum = sum.mul(x).add(c[k]);
    }
    sum
}

/// e^t - 1, from `terms` terms of its series, as `log2_ratio`.
const fn expm1(t: Dd, terms: usize, pairs: usize) -> Dd {
    series(t, &INVERSE_FACTORIAL, terms, pairs).mul(t)
}

/// `v` * 2^`scale`, which isn't 0, rounded to a register as rounding field
/// `rc` says (0 nearest, 1 down, 2 up, 3 to zero).
fn round(v: Dd, scale: i32, rc: u16) -> Rounded {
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
    // a small one keeps its bits: |s| < 2^-7 either way.
    if m.0 < 1.0 + 1.0 / 64.0 {
        let s = m.add(Dd(-1.0, 0.0)).div(m.add(Dd(1.0, 0.0)));
        return Dd(e as f64, 0.0).add(log2_ratio(s, 8, 4));
    }
    if m.0 > 2.0 - 1.0 / 32.0 {
        let s = m.add(Dd(-2.0, 0.0)).div(m.add(Dd(2.0, 0.0)));
        return Dd((e + 1) as f64, 0.0).add(log2_ratio(s, 8, 4));
    }
    // |s| < 2^-8.
    let i = ((m.0 - 1.0) * PARTS as f64) as usize;
    let c = middle(i);
    let s = m.add(Dd(-c, 0.0)).div(m.add(Dd(c, 0.0)));
    let whole = Dd(e as f64, 0.0).add(LOG2_AT[i]);
    whole.add(log2_ratio(s, 7, 4))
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
/// instruction is for |x| < 1 - sqrt(2) / 2, and a real CPU goes on past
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
        // 1 + x = (1 + s) / (1 - s) for s = x / (2 + x).
        let s = v.div(v.add(Dd(2.0, 0.0)));
        return Some(times(log2_ratio(s, 8, 4), y, rc));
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
        return Some(round(expm1(v.mul(LN2), 13, 7), 0, rc));
    }
    let j = (v.0 * 32.0 + 32.5) as usize;
    let r = v.add(Dd(1.0 - j as f64 / 32.0, 0.0));
    let power = POWER[j];
    let small = expm1(r.mul(LN2), 13, 7);
    let v = power.add(Dd(-1.0, 0.0)).add(power.mul(small));
    Some(round(v, 0, rc))
}
