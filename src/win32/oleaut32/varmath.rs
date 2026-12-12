//! The arithmetic, logic and comparison of VARIANTs, which Visual Basic's
//! runtime calls for its operators on Variants: VarAdd, VarSub, VarMul,
//! VarDiv, VarIdiv, VarMod, VarPow, VarAnd, VarOr, VarXor, VarEqv,
//! VarImp, VarAbs, VarFix, VarInt, VarNeg, VarNot, VarRound, VarCmp and
//! VarCat, and the functions of single types they rest on: VarBstrCat,
//! VarBstrCmp, VarDecAdd, VarDecCmp and VarCyMulI4.
//!
//! Each operator picks the type of its result from those of its operands
//! by tables of its own, changes the operands to the type it computes in
//! as VariantChangeType does (variant.rs), and changes an integer result
//! that overflows to a wider type. Which types each one takes, and what
//! it returns for the others, follows Wine's oleaut32/variant.c and
//! vartype.c (LGPL 2.1 or later), whose tests (vartest.c, vartype.c) were
//! run against Windows' OLEAUT32; `tests/conformance/wine/oleaut32` runs
//! them here. OLEAUT32 2.40 has no 64-bit integer type, so VT_I8 and
//! VT_UI8 operands are DISP_E_BADVARTYPE; the operators still compute in
//! 64 bits where Wine's do.
//!
//! An operand of VT_DISPATCH stands for its object's value, which the
//! operator gets from IDispatch::Invoke (DISPID_VALUE, a property get) in
//! a task, then computes with.
//!
//! Copyright 1998 Jean-Claude Cote
//! Copyright 2003 Jon Griffiths
//! Copyright 2005 Daniel Remenak
//! Copyright 2006 Google (Benjamin Arai)

use super::decimal::{self, Decimal};
use super::model::*;
use super::variant::{self, DISP_E_BADVARTYPE, DISP_E_OVERFLOW, DISP_E_TYPEMISMATCH, Out, Val};
use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, E_OUTOFMEMORY, S_OK};
use crate::win32::task::{Next, Task};

const VT_NULL: u16 = 1;
const VT_R4: u16 = 4;
const VT_R8: u16 = 5;
const VT_CY: u16 = 6;
const VT_DATE: u16 = 7;
const VT_DECIMAL: u16 = 14;
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;
const VT_INT_PTR: u16 = 37;
const VT_RECORD: u16 = 36;
const VT_CLSID: u16 = 72;
const VT_ARRAY: u16 = 0x2000;
const VT_BYREF: u16 = 0x4000;
const VT_RESERVED: u16 = 0x8000;
const VT_TYPEMASK: u16 = 0xFFF;

const DISP_E_DIVBYZERO: u32 = 0x8002_0012;
const E_FAIL: u32 = 0x8000_4005;

pub const VARCMP_LT: u32 = 0;
pub const VARCMP_EQ: u32 = 1;
pub const VARCMP_GT: u32 = 2;
pub const VARCMP_NULL: u32 = 3;

/// VariantChangeType's flag that reads "True" and "False" in the user's
/// language.
const VARIANT_LOCALBOOL: u32 = 0x10;

/// A VARIANT's 16 bytes, outside the program's memory: its VARTYPE at 0,
/// its value at 8, a DECIMAL all but its first two bytes. A BSTR in it
/// is a pointer into the program's memory.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct V(pub [u8; 16]);

impl V {
    fn load(cpu: &mut Cpu, at: u32) -> Option<V> {
        if at == 0 || !cpu.bus.guest_probe(at, 16, false) {
            return None;
        }
        let mut b = [0u8; 16];
        cpu.bus.guest_read_bytes(at, &mut b);
        Some(V(b))
    }

    fn vt(&self) -> u16 {
        u16::from_le_bytes([self.0[0], self.0[1]])
    }
    fn set_vt(&mut self, vt: u16) {
        self.0[..2].copy_from_slice(&vt.to_le_bytes());
    }
    fn u8v(&self) -> u8 {
        self.0[8]
    }
    fn u16v(&self) -> u16 {
        u16::from_le_bytes([self.0[8], self.0[9]])
    }
    fn u32v(&self) -> u32 {
        u32::from_le_bytes(self.0[8..12].try_into().unwrap())
    }
    fn u64v(&self) -> u64 {
        u64::from_le_bytes(self.0[8..16].try_into().unwrap())
    }
    fn i2(&self) -> i16 {
        self.u16v() as i16
    }
    fn i4(&self) -> i32 {
        self.u32v() as i32
    }
    fn i8v(&self) -> i64 {
        self.u64v() as i64
    }
    fn r4(&self) -> f32 {
        f32::from_bits(self.u32v())
    }
    fn r8(&self) -> f64 {
        f64::from_bits(self.u64v())
    }
    fn set_u8(&mut self, v: u8) {
        self.0[8] = v;
    }
    fn set_u16(&mut self, v: u16) {
        self.0[8..10].copy_from_slice(&v.to_le_bytes());
    }
    fn set_u32(&mut self, v: u32) {
        self.0[8..12].copy_from_slice(&v.to_le_bytes());
    }
    fn set_u64(&mut self, v: u64) {
        self.0[8..16].copy_from_slice(&v.to_le_bytes());
    }
    fn set_r4(&mut self, f: f32) {
        self.set_u32(f.to_bits());
    }
    fn set_r8(&mut self, f: f64) {
        self.set_u64(f.to_bits());
    }
    /// The DECIMAL, its bytes as they are: a sign other than 0 or 80h is
    /// kept, for the callers that check it.
    fn dec_raw(&self) -> (u128, u8, u8) {
        let hi = u32::from_le_bytes(self.0[4..8].try_into().unwrap()) as u128;
        (hi << 64 | self.u64v() as u128, self.0[2], self.0[3])
    }
    fn set_dec(&mut self, d: Decimal) {
        let b = d.to_bytes();
        self.0[2..].copy_from_slice(&b[2..]);
    }
    /// A VARIANT of `vt` and a value of eight bytes.
    fn of(vt: u16, bits: u64) -> V {
        let mut v = V::default();
        v.set_vt(vt);
        v.set_u64(bits);
        v
    }
    fn of_dec(d: Decimal) -> V {
        let mut v = V(d.to_bytes());
        v.set_vt(VT_DECIMAL);
        v
    }
}

/// The BSTRs an operation made for its own use, freed when it ends.
type Temps = Vec<u32>;

/// What an operation does next.
pub(super) enum Res {
    /// It returns this.
    Done(u32),
    /// It needs the values of the operands that are objects (bit 0 the
    /// left or only one, bit 1 the right), and runs again with them.
    Fetch(u8),
}

/// The value of `v`: Err with the HRESULT where it isn't one.
fn value(cpu: &mut Cpu, v: &V) -> Result<Val, u32> {
    variant::of_bytes(cpu, &v.0)
}

/// VariantChangeType of `v` to `vt`, outside the program's memory; a
/// BSTR it makes is the operation's until it ends.
fn chg(cpu: &mut Cpu, t: &mut Temps, v: &V, flags: u32, vt: u16) -> Result<V, u32> {
    let val = value(cpu, v)?;
    let out = super::varformat::change_value(cpu, &val, v.vt(), vt, flags, LOCALE_USER_DEFAULT)?;
    Ok(match out {
        Out::Bits(vt, b) => V::of(vt, b),
        Out::Dec(d) => V::of_dec(d),
        Out::Iface(vt, p) => V::of(vt, p as u64),
        Out::Str(units) => {
            let s = new_bstr(cpu, &units);
            if s == 0 {
                return Err(E_OUTOFMEMORY);
            }
            t.push(s);
            V::of(VT_BSTR, s as u64)
        }
    })
}

/// A new BSTR of `units`, or 0 when memory is out.
fn new_bstr(cpu: &mut Cpu, units: &[u16]) -> u32 {
    let s = super::alloc(cpu, 0, 2 * units.len() as u32);
    if s != 0 {
        for (i, u) in units.iter().enumerate() {
            cpu.bus.guest_write_16(s + 2 * i as u32, *u);
        }
    }
    s
}

/// The characters of the BSTR in `v`, as a VARIANT's value has them
/// (`variant::bstr_value`).
fn units(cpu: &mut Cpu, v: &V) -> Vec<u16> {
    variant::bstr_value(cpu, v.u32v())
}

/// VarR8FromStr of the BSTR in `v`.
fn r8_from_bstr(cpu: &mut Cpu, v: &V) -> Result<f64, u32> {
    let u = units(cpu, v);
    variant::r8_from_str(&u)
}

/// VarBoolFromStr of the BSTR in `v`, with VAR_LOCALBOOL.
fn bool_from_bstr(cpu: &mut Cpu, v: &V) -> Result<bool, u32> {
    let u = units(cpu, v);
    match variant::change(&Val::Str(u), VT_BOOL, VARIANT_LOCALBOOL)? {
        Out::Bits(_, b) => Ok(b != 0),
        _ => Err(DISP_E_TYPEMISMATCH),
    }
}

/// VarCyFromR8.
fn cy_from_r8(f: f64) -> Result<i64, u32> {
    match variant::change(&Val::Real(f), VT_CY, 0)? {
        Out::Bits(_, b) => Ok(b as i64),
        _ => Err(DISP_E_OVERFLOW),
    }
}

/// The operands to fetch: `Some` for each that is an object whose value
/// the operator takes. A NULL object is DISP_E_TYPEMISMATCH, and so is
/// one with VT_BYREF, VT_ARRAY or another flag, whose value is no
/// IDispatch pointer with an Invoke to call.
fn fetch(left: Option<&V>, right: Option<&V>) -> Option<Res> {
    let mut mask = 0;
    for (i, v) in [left, right].into_iter().enumerate() {
        if let Some(v) = v {
            if v.u32v() == 0 || extra(v) != 0 {
                return Some(Res::Done(DISP_E_TYPEMISMATCH));
            }
            mask |= 1 << i;
        }
    }
    (mask != 0).then_some(Res::Fetch(mask))
}

/// Whether `v` is of a type OLEAUT32 2.40 doesn't have: VT_I8 or VT_UI8.
fn no_such_type(v: &V) -> bool {
    matches!(base(v), VT_I8 | VT_UI8)
}

fn base(v: &V) -> u16 {
    v.vt() & VT_TYPEMASK
}

fn extra(v: &V) -> u16 {
    v.vt() & !VT_TYPEMASK
}

/// Whether the DECIMAL in `v` is 0.
fn dec_zero(v: &V) -> bool {
    v.dec_raw().0 == 0
}

// ---------------------------------------------------------------------
// DECIMAL and CY arithmetic.

/// A whole number of up to 256 bits, four 64-bit words, lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wide([u64; 4]);

impl Wide {
    fn from(n: u128) -> Wide {
        Wide([n as u64, (n >> 64) as u64, 0, 0])
    }
    fn is_zero(&self) -> bool {
        self.0 == [0; 4]
    }
    fn fits(&self) -> Option<u128> {
        (self.0[2] == 0 && self.0[3] == 0).then(|| (self.0[1] as u128) << 64 | self.0[0] as u128)
    }
    fn mul_small(&self, m: u64) -> Option<Wide> {
        let mut out = [0u64; 4];
        let mut carry = 0u128;
        for (o, w) in out.iter_mut().zip(self.0) {
            let p = w as u128 * m as u128 + carry;
            *o = p as u64;
            carry = p >> 64;
        }
        (carry == 0).then_some(Wide(out))
    }
    fn mul(a: u128, b: u128) -> Wide {
        let (a0, a1) = (a as u64 as u128, a >> 64);
        let (b0, b1) = (b as u64 as u128, b >> 64);
        let mut out = Wide::default();
        for (i, p) in [(0, a0 * b0), (1, a0 * b1), (1, a1 * b0), (2, a1 * b1)] {
            out = out.add(&Wide::from(p).shl64(i));
        }
        out
    }
    fn shl64(&self, words: usize) -> Wide {
        let mut out = [0u64; 4];
        out[words..].copy_from_slice(&self.0[..4 - words]);
        Wide(out)
    }
    fn add(&self, o: &Wide) -> Wide {
        let mut out = [0u64; 4];
        let mut carry = 0u128;
        for (w, (a, b)) in out.iter_mut().zip(self.0.iter().zip(&o.0)) {
            let s = *a as u128 + *b as u128 + carry;
            *w = s as u64;
            carry = s >> 64;
        }
        Wide(out)
    }
    /// `self - o`, `self` at least `o`.
    fn sub(&self, o: &Wide) -> Wide {
        let mut out = [0u64; 4];
        let mut borrow = 0i128;
        for (w, (a, b)) in out.iter_mut().zip(self.0.iter().zip(&o.0)) {
            let d = *a as i128 - *b as i128 - borrow;
            borrow = (d < 0) as i128;
            *w = d as u64;
        }
        Wide(out)
    }
    fn cmp(&self, o: &Wide) -> std::cmp::Ordering {
        for i in (0..4).rev() {
            match self.0[i].cmp(&o.0[i]) {
                std::cmp::Ordering::Equal => {}
                other => return other,
            }
        }
        std::cmp::Ordering::Equal
    }
    /// The quotient by `d` and the remainder.
    fn div_small(&self, d: u64) -> (Wide, u64) {
        let mut out = [0u64; 4];
        let mut rem = 0u128;
        for i in (0..4).rev() {
            let cur = rem << 64 | self.0[i] as u128;
            out[i] = (cur / d as u128) as u64;
            rem = cur % d as u128;
        }
        (Wide(out), rem as u64)
    }
    /// The quotient by `d` and whether there is a remainder, by long
    /// division one bit at a time.
    fn div(&self, d: &Wide) -> (Wide, bool) {
        let mut q = Wide::default();
        let mut r = Wide::default();
        for bit in (0..256).rev() {
            r = r.add(&r);
            if self.0[bit / 64] >> (bit % 64) & 1 == 1 {
                r.0[0] |= 1;
            }
            if r.cmp(d) != std::cmp::Ordering::Less {
                r = r.sub(d);
                q.0[bit / 64] |= 1 << (bit % 64);
            }
        }
        (q, !r.is_zero())
    }
}

/// The DECIMAL `n` / 10^`scale`, its digits past the 28th decimal and
/// those it can't hold in 96 bits dropped and rounded half to even
/// (`sticky` if digits below `n` were dropped already): DISP_E_OVERFLOW
/// if its whole part needs more than 96 bits.
fn fit(negative: bool, mut n: Wide, mut scale: u32, mut sticky: bool) -> Result<Decimal, u32> {
    let mut last = 0u64;
    let mut dropped = false;
    loop {
        let small = n.fits().filter(|&m| m <= decimal::MAX);
        if scale <= decimal::MAX_SCALE as u32 && small.is_some() {
            break;
        }
        if scale == 0 {
            return Err(DISP_E_OVERFLOW);
        }
        sticky |= last != 0;
        let (q, r) = n.div_small(10);
        last = r;
        n = q;
        scale -= 1;
        dropped = true;
    }
    let mut m = n.fits().expect("it fits");
    if dropped && (last > 5 || last == 5 && (sticky || m % 2 == 1)) {
        m += 1;
        if m > decimal::MAX {
            return fit(negative, Wide::from(m), scale, false);
        }
    }
    Ok(Decimal {
        mantissa: m,
        scale: scale as u8,
        negative,
    })
}

/// The DECIMAL in `v`'s bytes, E_INVALIDARG for a scale over 28 or a
/// sign other than 0 or 80h.
fn dec_of(v: &V) -> Result<Decimal, u32> {
    Decimal::from_bytes(&v.0)
}

/// `a` and `b` as whole numbers of the same scale, the larger of theirs.
fn aligned(a: &Decimal, b: &Decimal) -> (Wide, Wide, u32) {
    let scale = a.scale.max(b.scale) as u32;
    let up = |d: &Decimal| {
        let mut w = Wide::from(d.mantissa);
        for _ in d.scale as u32..scale {
            w = w.mul_small(10).expect("28 digits more fit in 256 bits");
        }
        w
    };
    (up(a), up(b), scale)
}

/// VarDecAdd's sum.
fn dec_add(a: &Decimal, b: &Decimal) -> Result<Decimal, u32> {
    let (x, y, scale) = aligned(a, b);
    if a.negative == b.negative {
        return fit(a.negative, x.add(&y), scale, false);
    }
    match x.cmp(&y) {
        std::cmp::Ordering::Less => fit(b.negative, y.sub(&x), scale, false),
        _ => fit(a.negative && x != y, x.sub(&y), scale, false),
    }
}

fn dec_neg(d: &Decimal) -> Decimal {
    Decimal {
        negative: !d.negative,
        ..*d
    }
}

fn dec_sub(a: &Decimal, b: &Decimal) -> Result<Decimal, u32> {
    dec_add(a, &dec_neg(b))
}

fn dec_mul(a: &Decimal, b: &Decimal) -> Result<Decimal, u32> {
    let p = Wide::mul(a.mantissa, b.mantissa);
    let negative = (a.negative != b.negative) && !p.is_zero();
    fit(negative, p, a.scale as u32 + b.scale as u32, false)
}

/// VarDecDiv's quotient: as many decimals as 96 bits hold, at most 28,
/// without the zeros at its end.
fn dec_div(a: &Decimal, b: &Decimal) -> Result<Decimal, u32> {
    if b.mantissa == 0 {
        return Err(DISP_E_DIVBYZERO);
    }
    let negative = a.negative != b.negative && a.mantissa != 0;
    // a/b = (ma / mb) * 10^(sb - sa): take the quotient to 28 decimals
    // and two more, which `fit` rounds by.
    let shift = decimal::MAX_SCALE as i32 + 2 + a.scale as i32 - b.scale as i32;
    let (mut num, mut den) = (Wide::from(a.mantissa), Wide::from(b.mantissa));
    let mut scale = decimal::MAX_SCALE as i32 + 2;
    if shift >= 0 {
        for _ in 0..shift {
            num = num.mul_small(10).expect("fits in 256 bits");
        }
    } else {
        for _ in 0..-shift {
            den = den.mul_small(10).expect("fits in 256 bits");
        }
    }
    let (mut q, sticky) = num.div(&den);
    if !sticky {
        // An exact quotient keeps no zeros at its end.
        while scale > 0 {
            let (q2, r) = q.div_small(10);
            if r != 0 {
                break;
            }
            q = q2;
            scale -= 1;
        }
    }
    fit(negative, q, scale as u32, sticky)
}

/// VarDecCmp: VARCMP_LT, VARCMP_EQ or VARCMP_GT.
fn dec_cmp(a: &Decimal, b: &Decimal) -> u32 {
    let (x, y, _) = aligned(a, b);
    let sign = |d: &Decimal, w: &Wide| {
        if w.is_zero() {
            0
        } else if d.negative {
            -1
        } else {
            1
        }
    };
    let (sa, sb) = (sign(a, &x), sign(b, &y));
    let ord = if sa != sb {
        sa.cmp(&sb)
    } else if sa >= 0 {
        x.cmp(&y)
    } else {
        y.cmp(&x)
    };
    match ord {
        std::cmp::Ordering::Less => VARCMP_LT,
        std::cmp::Ordering::Equal => VARCMP_EQ,
        std::cmp::Ordering::Greater => VARCMP_GT,
    }
}

/// VarDecFix: the whole part, toward 0.
fn dec_fix(d: &Decimal) -> Result<Decimal, u32> {
    if d.scale == 0 {
        return Ok(*d);
    }
    let m = d.mantissa / 10u128.pow(d.scale as u32);
    Ok(Decimal {
        mantissa: m,
        scale: 0,
        negative: d.negative && m != 0,
    })
}

/// VarDecInt: the whole part, toward minus infinity.
fn dec_int(d: &Decimal) -> Result<Decimal, u32> {
    let f = dec_fix(d)?;
    let exact = d.mantissa.is_multiple_of(10u128.pow(d.scale as u32));
    if d.negative && !exact {
        return fit(true, Wide::from(f.mantissa + 1), 0, false);
    }
    Ok(f)
}

/// The VARCMP_ value of two ordered numbers.
fn order<T: PartialOrd>(a: T, b: T) -> u32 {
    if a == b {
        VARCMP_EQ
    } else if a < b {
        VARCMP_LT
    } else {
        VARCMP_GT
    }
}

// ---------------------------------------------------------------------
// The operators.

/// VarAdd: numbers added, strings joined.
fn add(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    let (lb, rb) = (base(&left), base(&right));
    if lb != VT_NULL
        && rb != VT_NULL
        && let Some(r) = fetch(
            (lb == VT_DISPATCH).then_some(&left),
            (rb == VT_DISPATCH).then_some(&right),
        )
    {
        return failed_empty(r, out);
    }
    let hr = add_values(cpu, t, &left, &right, out);
    failed_empty(Res::Done(hr), out)
}

/// The result of VarAdd and VarMul on a failure: VT_EMPTY.
fn failed_empty(r: Res, out: &mut V) -> Res {
    if let Res::Done(hr) = r
        && hr != S_OK
    {
        out.set_vt(VT_EMPTY);
        out.set_u32(0);
    }
    r
}

// VarAdd's priorities of the types, lowest first.
const ADD_PRIO: [u16; 14] = [
    VT_EMPTY,
    VT_UI1,
    VT_I2,
    VT_I4,
    VT_I8,
    VT_BSTR,
    VT_R4,
    VT_R8,
    VT_CY,
    VT_DATE,
    VT_DECIMAL,
    VT_DISPATCH,
    VT_NULL,
    VT_ERROR,
];
/// The priority each type up to VT_I8 has in VarAdd; 13 for those it
/// doesn't take.
const ADD_COERCE: [u8; 21] = [
    0, 12, 2, 3, 6, 7, 8, 9, 5, 11, 13, 2, 13, 13, 10, 13, 13, 1, 13, 13, 13,
];

fn add_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (lvt, rvt) = (base(left), base(right));
    if extra(left) != 0 || extra(right) != 0 || lvt > VT_I8 || rvt > VT_I8 {
        return DISP_E_BADVARTYPE;
    }
    let (lp, rp) = (ADD_COERCE[lvt as usize], ADD_COERCE[rvt as usize]);
    let (mut resvt, tvt0) = if lp > rp {
        (ADD_PRIO[lp as usize], ADD_PRIO[rp as usize])
    } else {
        (ADD_PRIO[rp as usize], ADD_PRIO[lp as usize])
    };
    if resvt == VT_BSTR {
        resvt = if tvt0 == VT_EMPTY || tvt0 == VT_BSTR {
            VT_BSTR
        } else {
            VT_R8
        };
    }
    if resvt == VT_R4 && matches!(tvt0, VT_BSTR | VT_I8 | VT_I4) {
        resvt = VT_R8;
    }
    let tvt = match resvt {
        VT_ERROR => return DISP_E_BADVARTYPE,
        VT_NULL => {
            out.set_vt(VT_NULL);
            return S_OK;
        }
        VT_DISPATCH => return DISP_E_TYPEMISMATCH,
        VT_EMPTY => {
            resvt = VT_I2;
            VT_I8
        }
        VT_UI1 | VT_I2 | VT_I4 | VT_I8 => VT_I8,
        VT_DATE | VT_R4 => VT_R8,
        other => other,
    };
    let lv = match chg(cpu, t, left, 0, tvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, tvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    out.set_vt(resvt);
    let tv = match tvt {
        VT_DECIMAL => {
            return match dec_of(&lv).and_then(|l| dec_add(&l, &dec_of(&rv)?)) {
                Ok(d) => {
                    out.set_dec(d);
                    S_OK
                }
                Err(e) => e,
            };
        }
        VT_CY => {
            return match cy_from_r8(lv.i8v() as f64 / 10000.0 + rv.i8v() as f64 / 10000.0) {
                Ok(c) => {
                    out.set_u64(c as u64);
                    S_OK
                }
                Err(e) => e,
            };
        }
        VT_BSTR => return bstr_cat(cpu, lv.u32v(), rv.u32v(), out),
        VT_I8 => {
            let r8 = lv.i8v() as f64 + rv.i8v() as f64;
            if r8 > i64::MAX as f64 || r8 < i64::MIN as f64 {
                *out = V::of(VT_R8, r8.to_bits());
                return S_OK;
            }
            V::of(VT_I8, lv.i8v().wrapping_add(rv.i8v()) as u64)
        }
        _ => V::of(VT_R8, (lv.r8() + rv.r8()).to_bits()),
    };
    widen(cpu, t, &tv, resvt, out, false)
}

/// Put `tv` in `out` as `resvt`; where it doesn't fit, as the next wider
/// type (an I4 as R8), once or, with `again`, until it fits.
fn widen(cpu: &mut Cpu, t: &mut Temps, tv: &V, mut resvt: u16, out: &mut V, again: bool) -> u32 {
    if resvt == tv.vt() {
        *out = *tv;
        return S_OK;
    }
    loop {
        match chg(cpu, t, tv, 0, resvt) {
            Ok(v) => {
                *out = v;
                return S_OK;
            }
            Err(e) => {
                let next = match resvt {
                    VT_UI1 => VT_I2,
                    VT_I2 => VT_I4,
                    VT_I4 => VT_R8,
                    VT_I8 => VT_BSTR,
                    VT_R4 => VT_R8,
                    VT_CY => VT_R4,
                    _ => return e,
                };
                if !again {
                    resvt = next;
                    return match chg(cpu, t, tv, 0, resvt) {
                        Ok(v) => {
                            *out = v;
                            S_OK
                        }
                        Err(e) => e,
                    };
                }
                resvt = next;
            }
        }
    }
}

/// VarBstrCat of two BSTRs into `out`'s value.
fn bstr_cat(cpu: &mut Cpu, a: u32, b: u32, out: &mut V) -> u32 {
    match cat_bstrs(cpu, a, b) {
        Some(s) => {
            out.set_vt(VT_BSTR);
            out.set_u32(s);
            S_OK
        }
        None => E_OUTOFMEMORY,
    }
}

/// A new BSTR of the bytes of `a` and then those of `b` (either may be
/// NULL), by their byte lengths, so an odd one keeps its last byte.
fn cat_bstrs(cpu: &mut Cpu, a: u32, b: u32) -> Option<u32> {
    let la = if a != 0 { super::byte_len(cpu, a) } else { 0 };
    let lb = if b != 0 { super::byte_len(cpu, b) } else { 0 };
    let mut bytes = vec![0u8; (la + lb) as usize];
    if la > 0 {
        cpu.bus.guest_read_bytes(a, &mut bytes[..la as usize]);
    }
    if lb > 0 {
        cpu.bus.guest_read_bytes(b, &mut bytes[la as usize..]);
    }
    let s = super::bstr_of_bytes(cpu, &bytes);
    (s != 0).then_some(s)
}

// VarMul's priorities of the types, lowest first, and those of each type
// up to VT_I8 (9 for the ones it doesn't take).
const MUL_PRIO: [u16; 10] = [
    VT_UI1, VT_I2, VT_I4, VT_I8, VT_CY, VT_R4, VT_R8, VT_DECIMAL, VT_NULL, VT_ERROR,
];
const MUL_COERCE: [u8; 21] = [
    0, 8, 1, 2, 5, 6, 4, 6, 6, 9, 9, 1, 9, 9, 7, 9, 9, 0, 9, 9, 9,
];

/// VarMul.
fn mul(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch(
        (base(&left) == VT_DISPATCH).then_some(&left),
        (base(&right) == VT_DISPATCH).then_some(&right),
    ) {
        return failed_empty(r, out);
    }
    let hr = mul_values(cpu, t, &left, &right, out);
    failed_empty(Res::Done(hr), out)
}

fn mul_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (lvt, rvt) = (base(left), base(right));
    if extra(left) != 0 || extra(right) != 0 || lvt > VT_I8 || rvt > VT_I8 {
        return DISP_E_BADVARTYPE;
    }
    let (lp, rp) = (MUL_COERCE[lvt as usize], MUL_COERCE[rvt as usize]);
    let (mut resvt, tvt0) = if lp > rp {
        (MUL_PRIO[lp as usize], MUL_PRIO[rp as usize])
    } else {
        (MUL_PRIO[rp as usize], MUL_PRIO[lp as usize])
    };
    if resvt == VT_R4 && matches!(tvt0, VT_CY | VT_I8 | VT_I4) {
        resvt = VT_R8;
    }
    if lvt == VT_EMPTY && rvt == VT_EMPTY {
        resvt = VT_I2;
    }
    let tvt = match resvt {
        VT_ERROR => return DISP_E_BADVARTYPE,
        VT_NULL => {
            out.set_vt(VT_NULL);
            return S_OK;
        }
        VT_UI1 | VT_I2 | VT_I4 | VT_I8 => VT_I8,
        VT_R4 => VT_R8,
        other => other,
    };
    let lv = match chg(cpu, t, left, 0, tvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, tvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    out.set_vt(resvt);
    let tv = match tvt {
        VT_DECIMAL => {
            return match dec_of(&lv).and_then(|l| dec_mul(&l, &dec_of(&rv)?)) {
                Ok(d) => {
                    out.set_dec(d);
                    S_OK
                }
                Err(e) => e,
            };
        }
        VT_CY => {
            return match cy_from_r8(lv.i8v() as f64 / 10000.0 * (rv.i8v() as f64 / 10000.0)) {
                Ok(c) => {
                    out.set_u64(c as u64);
                    S_OK
                }
                Err(e) => e,
            };
        }
        VT_I8 => {
            let r8 = lv.i8v() as f64 * rv.i8v() as f64;
            if r8 > i64::MAX as f64 || r8 < i64::MIN as f64 {
                *out = V::of(VT_R8, r8.to_bits());
                return S_OK;
            }
            V::of(VT_I8, lv.i8v().wrapping_mul(rv.i8v()) as u64)
        }
        _ => V::of(VT_R8, (lv.r8() * rv.r8()).to_bits()),
    };
    widen(cpu, t, &tv, resvt, out, true)
}

/// The two operands' fetches, for the operators that fetch both
/// whatever the other is.
fn fetch_both(left: &V, right: &V) -> Option<Res> {
    fetch(
        (base(left) == VT_DISPATCH).then_some(left),
        (base(right) == VT_DISPATCH).then_some(right),
    )
}

/// VarDiv.
fn div(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(div_values(cpu, t, &left, &right, out))
}

fn div_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (base(left), base(right));
    if extra(left) != extra(right) || extra(left) != 0 {
        return DISP_E_BADVARTYPE;
    }
    let either = |vt: u16| l == vt || r == vt;
    let mut resvt = VT_EMPTY;
    if r != VT_EMPTY {
        if either(VT_NULL) {
            out.set_vt(VT_NULL);
            return S_OK;
        } else if either(VT_DECIMAL) {
            resvt = VT_DECIMAL;
        } else if [
            VT_I8, VT_CY, VT_DATE, VT_I4, VT_BSTR, VT_I2, VT_BOOL, VT_R8, VT_UI1,
        ]
        .iter()
        .any(|&vt| either(vt))
        {
            resvt = if (l == VT_UI1 && r == VT_R4)
                || (l == VT_R4 && r == VT_UI1)
                || (l == VT_R4 && (r == VT_BOOL || r == VT_I2))
                || (r == VT_R4 && (l == VT_BOOL || l == VT_I2))
            {
                VT_R4
            } else {
                VT_R8
            };
        } else if either(VT_R4) {
            resvt = VT_R4;
        }
    } else if l == VT_NULL {
        out.set_vt(VT_NULL);
        return S_OK;
    } else {
        return DISP_E_BADVARTYPE;
    }
    let lv = match chg(cpu, t, left, 0, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    out.set_vt(resvt);
    match resvt {
        VT_R4 => {
            let (a, b) = (lv.r4(), rv.r4());
            if a == 0.0 && b == 0.0 {
                out.set_vt(VT_EMPTY);
                DISP_E_OVERFLOW
            } else if b == 0.0 {
                out.set_vt(VT_EMPTY);
                DISP_E_DIVBYZERO
            } else {
                out.set_r4(a / b);
                S_OK
            }
        }
        VT_R8 => {
            let (a, b) = (lv.r8(), rv.r8());
            if a == 0.0 && b == 0.0 {
                out.set_vt(VT_EMPTY);
                DISP_E_OVERFLOW
            } else if b == 0.0 {
                out.set_vt(VT_EMPTY);
                DISP_E_DIVBYZERO
            } else {
                out.set_r8(a / b);
                S_OK
            }
        }
        VT_DECIMAL => match dec_of(&lv).and_then(|a| dec_div(&a, &dec_of(&rv)?)) {
            Ok(d) => {
                out.set_dec(d);
                S_OK
            }
            Err(e) => e,
        },
        _ => S_OK,
    }
}

/// VarSub: a NULL object on either side is refused as Windows refuses
/// it, by the type on the other side.
fn sub(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    let bad_beside_null = |other: &V| {
        let o = base(other);
        o >= VT_INT_PTR
            || (VT_UI8..VT_RECORD).contains(&o)
            || matches!(o, VT_VARIANT | VT_UNKNOWN | 15 | VT_I1 | VT_UI2 | VT_UI4)
    };
    let take = |a: &V, b: &V| base(a) == VT_DISPATCH && extra(a) == 0 && base(b) != VT_NULL;
    let (tl, tr) = (take(&left, &right), take(&right, &left));
    if tl && left.u32v() == 0 && bad_beside_null(&right) {
        return Res::Done(DISP_E_BADVARTYPE);
    }
    if tr && right.u32v() == 0 && bad_beside_null(&left) && !tl {
        return Res::Done(DISP_E_BADVARTYPE);
    }
    if let Some(r) = fetch(tl.then_some(&left), tr.then_some(&right)) {
        return r;
    }
    Res::Done(sub_values(cpu, t, &left, &right, out))
}

fn sub_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (base(left), base(right));
    if extra(left) != extra(right) {
        return DISP_E_BADVARTYPE;
    }
    let x = extra(left);
    let either = |vt: u16| l == vt || r == vt;
    if x != 0 && x & VT_ARRAY == 0 {
        return DISP_E_BADVARTYPE;
    } else if x >= VT_ARRAY {
        return DISP_E_TYPEMISMATCH;
    }
    if [
        VT_CLSID, VT_VARIANT, VT_I1, VT_UI2, VT_UI4, VT_UI8, VT_INT, VT_UINT, VT_UNKNOWN, VT_RECORD,
    ]
    .iter()
    .any(|&vt| either(vt))
    {
        return if (l == VT_RECORD && r == VT_I8)
            || r == VT_RECORD
            || (l == VT_RECORD && r <= VT_UI1)
        {
            DISP_E_TYPEMISMATCH
        } else {
            DISP_E_BADVARTYPE
        };
    }
    let valid = |vt: u16| {
        (vt <= VT_LPWSTR || vt == VT_RECORD || vt == VT_CLSID)
            && vt != 15
            && !(VT_VOID..=VT_LPWSTR).contains(&vt)
    };
    if !valid(l) || !valid(r) {
        return DISP_E_BADVARTYPE;
    }
    let resvt = if (l == VT_NULL && r == VT_DISPATCH) || (l == VT_DISPATCH && r == VT_NULL) {
        VT_NULL
    } else if either(VT_DISPATCH) || either(VT_ERROR) {
        return DISP_E_TYPEMISMATCH;
    } else if either(VT_NULL) {
        VT_NULL
    } else if (l == VT_EMPTY && r == VT_BSTR)
        || (l == VT_DATE && r == VT_DATE)
        || (l == VT_BSTR && r == VT_EMPTY)
        || (l == VT_BSTR && r == VT_BSTR)
    {
        VT_R8
    } else if either(VT_DECIMAL) {
        VT_DECIMAL
    } else if either(VT_DATE) {
        VT_DATE
    } else if either(VT_CY) {
        VT_CY
    } else if either(VT_R8) || either(VT_BSTR) {
        VT_R8
    } else if either(VT_R4) {
        if either(VT_I4) || either(VT_I8) {
            VT_R8
        } else {
            VT_R4
        }
    } else if either(VT_I8) {
        VT_I8
    } else if either(VT_I4) {
        VT_I4
    } else if either(VT_I2) || either(VT_BOOL) || (l == VT_EMPTY && r == VT_EMPTY) {
        VT_I2
    } else if either(VT_UI1) {
        VT_UI1
    } else {
        return DISP_E_TYPEMISMATCH;
    };
    if resvt == VT_NULL {
        out.set_vt(VT_NULL);
        return S_OK;
    }
    let lt = if l == VT_BSTR && r == VT_DATE {
        VT_R8
    } else {
        resvt
    };
    let rt = if l == VT_DATE && r == VT_BSTR {
        VT_R8
    } else {
        resvt
    };
    let lv = match chg(cpu, t, left, 0, lt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, rt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    out.set_vt(resvt);
    match resvt {
        VT_NULL => S_OK,
        VT_DATE => {
            out.set_r8(lv.r8() - rv.r8());
            S_OK
        }
        VT_CY => match cy_from_r8(lv.i8v() as f64 / 10000.0 - rv.i8v() as f64 / 10000.0) {
            Ok(c) => {
                out.set_u64(c as u64);
                S_OK
            }
            Err(e) => e,
        },
        VT_R4 => {
            out.set_r4(lv.r4() - rv.r4());
            S_OK
        }
        VT_I8 => {
            out.set_u64(lv.i8v().wrapping_sub(rv.i8v()) as u64);
            S_OK
        }
        VT_I4 => {
            out.set_u32(lv.i4().wrapping_sub(rv.i4()) as u32);
            S_OK
        }
        VT_I2 => {
            out.set_u16(lv.i2().wrapping_sub(rv.i2()) as u16);
            S_OK
        }
        VT_UI1 => {
            out.set_u8(lv.u8v().wrapping_sub(rv.u8v()));
            S_OK
        }
        VT_R8 => {
            out.set_r8(lv.r8() - rv.r8());
            S_OK
        }
        VT_DECIMAL => match dec_of(&lv).and_then(|a| dec_sub(&a, &dec_of(&rv)?)) {
            Ok(d) => {
                out.set_dec(d);
                S_OK
            }
            Err(e) => e,
        },
        _ => S_OK,
    }
}

/// Whether the value of `v` isn't 0, for the operators that treat NULL
/// beside 0 apart from NULL beside another number.
fn nonzero(v: &V) -> bool {
    match base(v) {
        VT_I1 | VT_UI1 => v.u8v() != 0,
        VT_I2 | VT_UI2 | VT_BOOL => v.u16v() != 0,
        VT_I4 | VT_UI4 | VT_INT | VT_UINT => v.u32v() != 0,
        VT_I8 | VT_UI8 | VT_CY => v.u64v() != 0,
        VT_R4 => v.r4() != 0.0,
        VT_R8 | VT_DATE => v.r8() != 0.0,
        VT_DECIMAL => !dec_zero(v),
        _ => false,
    }
}

/// An operand of a logical operator made ready for `resvt`: a string
/// that isn't a number read as a boolean ("True", "False"), then
/// changed to `resvt`; a VT_UI4 taken as VT_I4.
fn logical(cpu: &mut Cpu, t: &mut Temps, v: &V, resvt: u16) -> Result<V, u32> {
    let mut v = *v;
    // An unsigned LONG takes its bits as they are: 0xFFFFFFFF is -1 on
    // Windows 98 SE (Wine's vartest.c, fixtures/probe-vartest-win98).
    if resvt == VT_I4 && matches!(v.vt(), VT_UI4 | VT_UINT) {
        v.set_vt(VT_I4);
        return Ok(v);
    }
    if v.vt() == VT_BSTR && r8_from_bstr(cpu, &v).is_err() {
        v = chg(cpu, t, &v, VARIANT_LOCALBOOL, VT_BOOL)?;
    }
    if v.vt() != resvt {
        v = chg(cpu, t, &v, 0, resvt)?;
    }
    Ok(v)
}

/// The bitwise result of `f` on two values of `resvt`.
fn bitwise(out: &mut V, resvt: u16, a: &V, b: &V, f: impl Fn(u64, u64) -> u64) {
    out.set_vt(resvt);
    match resvt {
        VT_I8 => out.set_u64(f(a.u64v(), b.u64v())),
        VT_I4 => out.set_u32(f(a.u32v() as u64, b.u32v() as u64) as u32),
        VT_I2 | VT_BOOL => out.set_u16(f(a.u16v() as u64, b.u16v() as u64) as u16),
        VT_UI1 => out.set_u8(f(a.u8v() as u64, b.u8v() as u64) as u8),
        _ => {}
    }
}

/// VarAnd.
fn and(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(and_values(cpu, t, &left, &right, out))
}

fn and_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (base(left), base(right));
    if extra(left) != extra(right) {
        return DISP_E_BADVARTYPE;
    }
    let either = |vt: u16| l == vt || r == vt;
    if (l == VT_I8 && r == VT_INT) || (l == VT_INT && r == VT_I8) || extra(left) != 0 {
        return DISP_E_BADVARTYPE;
    }
    let mut resvt = if either(VT_I8) {
        VT_I8
    } else if [
        VT_I4, VT_UINT, VT_INT, VT_R4, VT_R8, VT_CY, VT_DATE, VT_I1, VT_UI2, VT_UI4, VT_UI8,
        VT_DECIMAL,
    ]
    .iter()
    .any(|&vt| either(vt))
    {
        VT_I4
    } else if either(VT_UI1) || either(VT_I2) || either(VT_EMPTY) {
        if (l == VT_NULL && r == VT_UI1)
            || (l == VT_UI1 && r == VT_NULL)
            || (l == VT_UI1 && r == VT_UI1)
        {
            VT_UI1
        } else {
            VT_I2
        }
    } else if either(VT_BOOL) || (l == VT_BSTR && r == VT_BSTR) {
        VT_BOOL
    } else if either(VT_NULL) || either(VT_BSTR) {
        VT_NULL
    } else {
        return DISP_E_BADVARTYPE;
    };
    if either(VT_NULL) {
        // NULL And 0 is 0; NULL And another value is NULL.
        if l == VT_NULL {
            if r == VT_BSTR {
                return match bool_from_bstr(cpu, right) {
                    Err(e) => e,
                    Ok(true) => {
                        out.set_vt(VT_NULL);
                        S_OK
                    }
                    Ok(false) => {
                        out.set_vt(VT_BOOL);
                        out.set_u16(0);
                        S_OK
                    }
                };
            }
            if nonzero(right) {
                resvt = VT_NULL;
            }
        }
        out.set_vt(resvt);
        return S_OK;
    }
    let lv = match logical(cpu, t, left, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match logical(cpu, t, right, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    bitwise(out, resvt, &lv, &rv, |a, b| a & b);
    S_OK
}

/// VarOr.
fn or(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(or_values(cpu, t, left, right, out))
}

fn or_values(cpu: &mut Cpu, t: &mut Temps, mut left: V, mut right: V, out: &mut V) -> u32 {
    let (l, r) = (left.vt(), right.vt());
    if extra(&left) != 0
        || extra(&right) != 0
        || [VT_UNKNOWN, VT_DISPATCH, VT_RECORD].contains(&l)
        || [VT_UNKNOWN, VT_DISPATCH, VT_RECORD].contains(&r)
    {
        return DISP_E_BADVARTYPE;
    }
    if l == VT_NULL || r == VT_NULL {
        // NULL Or 0 is NULL; NULL Or another value is the value.
        let other = if l == VT_NULL { right } else { left };
        out.set_vt(VT_NULL);
        out.set_u32(0);
        match other.vt() {
            VT_BOOL | VT_UI1 => {
                if nonzero(&other) {
                    *out = other;
                }
                return S_OK;
            }
            VT_DATE | VT_R8 | VT_I2 | VT_UI2 | VT_I1 | VT_R4 | VT_I4 | VT_UI4 | VT_INT
            | VT_UINT | VT_CY | VT_I8 | VT_UI8 | VT_DECIMAL => {
                if !nonzero(&other) {
                    return S_OK;
                }
                return or_as_empty(cpu, t, &other, out);
            }
            VT_BSTR => {
                if other.u32v() == 0 {
                    return DISP_E_BADVARTYPE;
                }
                return match bool_from_bstr(cpu, &other) {
                    Ok(true) => {
                        out.set_vt(VT_BOOL);
                        out.set_u16(0xFFFF);
                        S_OK
                    }
                    Ok(false) => S_OK,
                    Err(e) => e,
                };
            }
            VT_NULL | VT_EMPTY => return S_OK,
            _ => return DISP_E_BADVARTYPE,
        }
    }
    if l == VT_EMPTY || r == VT_EMPTY {
        let other = if l == VT_EMPTY { right } else { left };
        return or_as_empty(cpu, t, &other, out);
    }
    if l == VT_BOOL && r == VT_BOOL {
        bitwise(out, VT_BOOL, &left, &right, |a, b| a | b);
        return S_OK;
    }
    if l == VT_UI1 && r == VT_UI1 {
        bitwise(out, VT_UI1, &left, &right, |a, b| a | b);
        return S_OK;
    }
    if l == VT_BSTR {
        left = match chg(cpu, t, &left, 0, VT_BOOL) {
            Ok(v) => v,
            Err(e) => return e,
        };
    }
    let small = |vt: u16| matches!(vt, VT_BOOL | VT_UI1 | VT_I2 | VT_BSTR);
    let (lt, rt) = (left.vt(), right.vt());
    let vt = if lt == VT_BOOL && (rt == VT_BOOL || rt == VT_BSTR) {
        VT_BOOL
    } else if small(lt) && small(rt) {
        VT_I2
    } else if lt == VT_I8 || rt == VT_I8 {
        if lt == VT_INT || rt == VT_INT {
            return DISP_E_TYPEMISMATCH;
        }
        VT_I8
    } else {
        VT_I4
    };
    left = match logical(cpu, t, &left, vt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    right = match logical(cpu, t, &right, vt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    bitwise(out, vt, &left, &right, |a, b| a | b);
    S_OK
}

/// VarOr of 0 and `v`: `v` as the type the operator gives it.
fn or_as_empty(cpu: &mut Cpu, t: &mut Temps, v: &V, out: &mut V) -> u32 {
    let mut v = *v;
    let vt = match v.vt() {
        VT_BSTR => {
            if v.u32v() == 0 {
                return DISP_E_BADVARTYPE;
            }
            v = match chg(cpu, t, &v, 0, VT_BOOL) {
                Ok(v) => v,
                Err(e) => return e,
            };
            VT_I2
        }
        VT_EMPTY | VT_UI1 | VT_BOOL | VT_I2 => VT_I2,
        VT_DATE | VT_CY | VT_DECIMAL | VT_R4 | VT_R8 | VT_I1 | VT_UI2 | VT_I4 | VT_UI4 | VT_INT
        | VT_UINT | VT_UI8 => VT_I4,
        VT_I8 => VT_I8,
        _ => return DISP_E_BADVARTYPE,
    };
    out.set_vt(vt);
    match chg(cpu, t, &v, 0, vt) {
        Ok(r) => {
            *out = r;
            S_OK
        }
        Err(e) => e,
    }
}

/// VarXor.
fn xor(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    let (l, r) = (left.vt(), right.vt());
    let bad = |vt: u16| vt > VT_UINT || matches!(vt, VT_VARIANT | VT_UNKNOWN | 15 | VT_ERROR);
    if extra(&left) != 0 || extra(&right) != 0 || bad(l) || bad(r) {
        return Res::Done(DISP_E_BADVARTYPE);
    }
    if l == VT_NULL || r == VT_NULL {
        out.set_vt(VT_NULL);
        return Res::Done(S_OK);
    }
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(xor_values(cpu, t, &left, &right, out))
}

fn xor_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let as_number = |cpu: &mut Cpu, t: &mut Temps, v: &V| -> Result<V, u32> {
        if v.vt() != VT_BSTR {
            return Ok(*v);
        }
        let vt = if r8_from_bstr(cpu, v).is_err() {
            VT_BOOL
        } else {
            VT_I4
        };
        chg(cpu, t, v, VARIANT_LOCALBOOL, vt)
    };
    let mut lv = match as_number(cpu, t, left) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut rv = match as_number(cpu, t, right) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (l, r) = (lv.vt(), rv.vt());
    let vt = if l == VT_I8 || r == VT_I8 {
        if left.vt() == VT_INT || right.vt() == VT_INT {
            return DISP_E_TYPEMISMATCH;
        }
        VT_I8
    } else if l == VT_BOOL && r == VT_BOOL {
        VT_BOOL
    } else if l == VT_UI1 && r == VT_UI1 {
        VT_UI1
    } else if matches!(l, VT_EMPTY | VT_UI1 | VT_I2 | VT_BOOL)
        && matches!(r, VT_EMPTY | VT_UI1 | VT_I2 | VT_BOOL)
    {
        VT_I2
    } else {
        VT_I4
    };
    if vt != VT_I8 {
        for v in [&mut lv, &mut rv] {
            // An unsigned LONG keeps its bits (`logical`).
            if matches!(v.vt(), VT_UI4 | VT_UINT) {
                v.set_vt(VT_I4);
            }
        }
    }
    for v in [&mut lv, &mut rv] {
        if v.vt() != vt {
            *v = match chg(cpu, t, v, 0, vt) {
                Ok(c) => c,
                Err(e) => return e,
            };
        }
    }
    bitwise(out, vt, &lv, &rv, |a, b| a ^ b);
    S_OK
}

/// VarEqv: VarXor's result, every bit of its value inverted.
fn eqv(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    let r = xor(cpu, t, left, right, out);
    if let Res::Done(S_OK) = r {
        if out.vt() == VT_I8 {
            out.set_u64(!out.u64v());
        } else {
            out.set_u32(!out.u32v());
        }
    }
    r
}

/// VarImp: Not left Or right.
fn imp(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(imp_values(cpu, t, &left, &right, out))
}

fn imp_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (base(left), base(right));
    if extra(left) != extra(right) || extra(left) != 0 || (l == VT_I8 && r == VT_INT) {
        return DISP_E_BADVARTYPE;
    }
    let either = |vt: u16| l == vt || r == vt;
    if (l == VT_NULL && r == VT_NULL) || (l == VT_NULL && r == VT_EMPTY) {
        out.set_vt(VT_NULL);
        return S_OK;
    }
    let mut resvt = if either(VT_I8) {
        VT_I8
    } else if [
        VT_I4, VT_INT, VT_UINT, VT_UI4, VT_UI8, VT_UI2, VT_DECIMAL, VT_DATE, VT_CY, VT_R8, VT_R4,
        VT_I1,
    ]
    .iter()
    .any(|&vt| either(vt))
    {
        VT_I4
    } else if (l == VT_UI1 && r == VT_UI1)
        || (l == VT_UI1 && r == VT_NULL)
        || (l == VT_NULL && r == VT_UI1)
    {
        VT_UI1
    } else if either(VT_EMPTY) || either(VT_I2) || either(VT_UI1) {
        VT_I2
    } else if either(VT_BOOL) || either(VT_BSTR) {
        VT_BOOL
    } else {
        VT_EMPTY
    };
    if l == VT_NULL {
        // NULL Imp 0 is NULL; NULL Imp another value is the value.
        if r == VT_BSTR {
            return match bool_from_bstr(cpu, right) {
                Err(e) => e,
                Ok(false) => {
                    out.set_vt(VT_NULL);
                    S_OK
                }
                Ok(true) => {
                    out.set_vt(VT_BOOL);
                    out.set_u16(0xFFFF);
                    S_OK
                }
            };
        }
        if [
            VT_I1, VT_UI1, VT_I2, VT_UI2, VT_I4, VT_UI4, VT_I8, VT_UI8, VT_INT, VT_UINT, VT_BOOL,
            VT_R4, VT_R8, VT_DATE, VT_CY, VT_DECIMAL,
        ]
        .contains(&r)
            && !nonzero(right)
        {
            resvt = VT_NULL;
        }
        if resvt == VT_NULL {
            out.set_vt(VT_NULL);
            return S_OK;
        }
        return match chg(cpu, t, right, 0, resvt) {
            Ok(v) => {
                *out = v;
                S_OK
            }
            Err(e) => e,
        };
    }
    if r == VT_NULL {
        // True Imp NULL is NULL; another value Imp NULL is it Imp 0.
        let all_ones = match l {
            VT_I1 | VT_UI1 => left.u8v() == 0xFF,
            VT_I2 | VT_UI2 | VT_BOOL => left.u16v() == 0xFFFF,
            VT_INT | VT_UINT | VT_I4 | VT_UI4 => left.u32v() == u32::MAX,
            VT_I8 | VT_UI8 | VT_CY => left.u64v() == u64::MAX,
            VT_R4 => left.r4() == -1.0,
            VT_R8 => left.r8() == -1.0,
            VT_DECIMAL => left.0[4..8] == [0xFF; 4],
            VT_BSTR => match bool_from_bstr(cpu, left) {
                Err(e) => return e,
                Ok(b) => b,
            },
            _ => false,
        };
        if all_ones {
            out.set_vt(VT_NULL);
            return S_OK;
        }
    }
    let rv0 = if r == VT_NULL {
        V::of(resvt, 0)
    } else {
        *right
    };
    let lv = match logical(cpu, t, left, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match logical(cpu, t, &rv0, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    bitwise(out, resvt, &lv, &rv, |a, b| !a | b);
    S_OK
}

/// VarIdiv: whole numbers divided, toward 0.
fn idiv(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(idiv_values(cpu, t, &left, &right, out))
}

fn idiv_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (base(left), base(right));
    if extra(left) != extra(right) {
        return DISP_E_BADVARTYPE;
    }
    let either = |vt: u16| l == vt || r == vt;
    if (l == VT_I8 && r == VT_INT)
        || (l == VT_INT && r == VT_I8)
        || (r == VT_EMPTY && l != VT_NULL)
        || extra(left) != 0
    {
        return DISP_E_BADVARTYPE;
    }
    let resvt = if either(VT_NULL) {
        out.set_vt(VT_NULL);
        return S_OK;
    } else if either(VT_I8) {
        VT_I8
    } else if [
        VT_I4, VT_INT, VT_UINT, VT_UI8, VT_UI4, VT_UI2, VT_I1, VT_BSTR, VT_DATE, VT_CY, VT_DECIMAL,
        VT_R8, VT_R4,
    ]
    .iter()
    .any(|&vt| either(vt))
    {
        VT_I4
    } else if either(VT_I2) || either(VT_BOOL) || l == VT_EMPTY {
        VT_I2
    } else if either(VT_UI1) {
        VT_UI1
    } else {
        return DISP_E_BADVARTYPE;
    };
    let lv = match chg(cpu, t, left, 0, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, resvt) {
        Ok(v) => v,
        Err(e) => return e,
    };
    out.set_vt(resvt);
    let (a, b) = match resvt {
        VT_UI1 => (lv.u8v() as i64, rv.u8v() as i64),
        VT_I2 => (lv.i2() as i64, rv.i2() as i64),
        VT_I4 => (lv.i4() as i64, rv.i4() as i64),
        _ => (lv.i8v(), rv.i8v()),
    };
    if b == 0 {
        out.set_vt(VT_EMPTY);
        return DISP_E_DIVBYZERO;
    }
    let q = a.wrapping_div(b);
    match resvt {
        VT_UI1 => out.set_u8(q as u8),
        VT_I2 => out.set_u16(q as u16),
        VT_I4 => out.set_u32(q as u32),
        _ => out.set_u64(q as u64),
    }
    S_OK
}

/// VarMod: the remainder of whole numbers.
fn modulo(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    Res::Done(mod_values(cpu, t, &left, &right, out))
}

fn mod_values(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (lfull, rfull) = (left.vt(), right.vt());
    // VT_ARRAY or VT_BYREF of VT_EMPTY or VT_NULL is no type at all.
    let nothing = |vt: u16| vt & (VT_ARRAY | VT_BYREF) != 0 && vt & VT_TYPEMASK <= VT_NULL;
    if nothing(lfull) || nothing(rfull) {
        out.set_vt(VT_EMPTY);
        return DISP_E_BADVARTYPE;
    }
    match base(left) {
        VT_BOOL | VT_I1 | VT_I2 | VT_I4 | VT_I8 | VT_INT | VT_UI1 | VT_UI2 | VT_UI4 | VT_UI8
        | VT_UINT | VT_R4 | VT_R8 | VT_CY | VT_EMPTY | VT_DATE | VT_BSTR | VT_DECIMAL | VT_NULL => {
        }
        VT_VARIANT | VT_UNKNOWN | VT_RECORD => {
            out.set_vt(VT_EMPTY);
            return DISP_E_TYPEMISMATCH;
        }
        VT_ERROR => return DISP_E_TYPEMISMATCH,
        _ => {
            out.set_vt(VT_EMPTY);
            return DISP_E_BADVARTYPE;
        }
    }
    let rb = base(right);
    // The cases fall through to those after them, as in a C switch.
    let mut stage = match rb {
        VT_BOOL | VT_I1 | VT_I2 | VT_I4 | VT_I8 => 0,
        VT_INT => 1,
        VT_UI1 | VT_UI2 | VT_UI4 | VT_UI8 | VT_UINT | VT_R4 | VT_R8 | VT_CY => 2,
        VT_EMPTY | VT_DATE | VT_DECIMAL => 3,
        VT_BSTR => 4,
        VT_VOID => {
            out.set_vt(VT_EMPTY);
            return DISP_E_BADVARTYPE;
        }
        VT_NULL => {
            out.set_vt(VT_NULL);
            return if lfull == VT_VOID {
                out.set_vt(VT_EMPTY);
                DISP_E_BADVARTYPE
            } else {
                S_OK
            };
        }
        VT_VARIANT | VT_UNKNOWN => {
            out.set_vt(VT_EMPTY);
            return DISP_E_TYPEMISMATCH;
        }
        VT_ERROR => return DISP_E_TYPEMISMATCH,
        VT_RECORD => {
            out.set_vt(VT_EMPTY);
            return if lfull == 15 || (24..=35).contains(&lfull) {
                DISP_E_BADVARTYPE
            } else {
                DISP_E_TYPEMISMATCH
            };
        }
        _ => {
            out.set_vt(VT_EMPTY);
            return DISP_E_BADVARTYPE;
        }
    };
    if stage == 0 {
        if lfull == VT_INT && rfull == VT_I8 {
            out.set_vt(VT_EMPTY);
            return DISP_E_TYPEMISMATCH;
        }
        stage = 1;
    }
    if stage == 1 {
        if rfull == VT_INT && lfull == VT_I8 {
            out.set_vt(VT_EMPTY);
            return DISP_E_TYPEMISMATCH;
        }
        stage = 2;
    }
    if stage == 2 {
        if lfull == VT_EMPTY {
            out.set_vt(VT_I4);
            return S_OK;
        }
        stage = 3;
    }
    if stage == 3 && lfull == VT_ERROR {
        out.set_vt(VT_EMPTY);
        return DISP_E_TYPEMISMATCH;
    }
    if lfull == VT_NULL {
        out.set_vt(VT_NULL);
        return S_OK;
    }
    let pair = (lfull, rfull);
    let res_t = if lfull == VT_I8 || rfull == VT_I8 {
        VT_I8
    } else if pair == (VT_UI1, VT_UI1) {
        VT_UI1
    } else if matches!(
        pair,
        (VT_UI1, VT_BOOL)
            | (VT_UI1, VT_I2)
            | (VT_I2, VT_BOOL)
            | (VT_I2, VT_UI1)
            | (VT_I2, VT_I2)
            | (VT_BOOL, VT_BOOL)
            | (VT_BOOL, VT_UI1)
            | (VT_BOOL, VT_I2)
    ) {
        VT_I2
    } else {
        VT_I4
    };
    let lv = match chg(cpu, t, left, 0, VT_I8) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rv = match chg(cpu, t, right, 0, VT_I8) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if rv.i8v() == 0 {
        out.set_vt(VT_EMPTY);
        return DISP_E_DIVBYZERO;
    }
    let m = V::of(VT_I8, lv.i8v().wrapping_rem(rv.i8v()) as u64);
    *out = m;
    match chg(cpu, t, &m, 0, res_t) {
        Ok(v) => {
            *out = v;
            S_OK
        }
        Err(e) => e,
    }
}

/// VarPow: a double raised to a double.
fn pow(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    if let Some(r) = fetch_both(&left, &right) {
        return r;
    }
    let (l, r) = (base(&left), base(&right));
    if extra(&left) != extra(&right) || extra(&left) != 0 {
        return Res::Done(DISP_E_BADVARTYPE);
    }
    if l == VT_NULL || r == VT_NULL {
        out.set_vt(VT_NULL);
        return Res::Done(S_OK);
    }
    let ok = |vt: u16| {
        matches!(
            vt,
            VT_EMPTY
                | VT_I2
                | VT_I4
                | VT_R4
                | VT_R8
                | VT_CY
                | VT_DATE
                | VT_BSTR
                | VT_BOOL
                | VT_DECIMAL
        ) || (VT_I1..=VT_UINT).contains(&vt)
    };
    if !ok(l) || !ok(r) {
        return Res::Done(DISP_E_BADVARTYPE);
    }
    let (Ok(a), Ok(b)) = (chg(cpu, t, &left, 0, VT_R8), chg(cpu, t, &right, 0, VT_R8)) else {
        return Res::Done(E_FAIL);
    };
    *out = V::of(VT_R8, a.r8().powf(b.r8()).to_bits());
    Res::Done(S_OK)
}

/// Why a unary operator refuses `v`: DISP_E_BADVARTYPE for a type a
/// VARIANT can't have (and VT_CLSID), else DISP_E_TYPEMISMATCH.
fn refused(v: &V) -> u32 {
    if base(v) == VT_CLSID || !variant::valid_type(v.vt()) {
        DISP_E_BADVARTYPE
    } else {
        DISP_E_TYPEMISMATCH
    }
}

/// The value of the only operand of a unary operator, fetched if it is
/// an object.
fn fetch_one(v: &V) -> Option<Res> {
    fetch((base(v) == VT_DISPATCH && extra(v) == 0).then_some(v), None)
}

/// VarAbs.
fn abs(cpu: &mut Cpu, _: &mut Temps, v: V, out: &mut V) -> Res {
    if let Some(r) = fetch_one(&v) {
        return r;
    }
    let vt = v.vt();
    if vt & VT_ARRAY != 0 || matches!(vt, VT_UNKNOWN | VT_DISPATCH | VT_RECORD | VT_ERROR) {
        return Res::Done(DISP_E_TYPEMISMATCH);
    }
    *out = v;
    let hr = match vt {
        VT_I1 => {
            let i = v.u8v() as i8;
            if i == i8::MIN {
                DISP_E_OVERFLOW
            } else {
                out.set_u8(i.unsigned_abs());
                S_OK
            }
        }
        VT_BOOL | VT_I2 => {
            out.set_vt(VT_I2);
            let i = v.i2();
            if i == i16::MIN {
                DISP_E_OVERFLOW
            } else {
                out.set_u16(i.unsigned_abs());
                S_OK
            }
        }
        VT_INT | VT_I4 => {
            let i = v.i4();
            if i == i32::MIN {
                DISP_E_OVERFLOW
            } else {
                out.set_u32(i.unsigned_abs());
                S_OK
            }
        }
        VT_R4 => {
            out.set_r4(v.r4().abs());
            S_OK
        }
        VT_BSTR => match r8_from_bstr(cpu, &v) {
            Ok(f) => {
                out.set_vt(VT_R8);
                out.set_r8(f.abs());
                S_OK
            }
            // The result doesn't keep the operand's BSTR, which isn't its
            // to keep: a fetched one is freed when the operator ends.
            Err(e) => {
                *out = V::default();
                e
            }
        },
        VT_DATE | VT_R8 => {
            out.set_r8(v.r8().abs());
            S_OK
        }
        VT_CY => {
            let c = v.i8v();
            if c == i64::MIN {
                DISP_E_OVERFLOW
            } else {
                out.set_u64(c.unsigned_abs());
                S_OK
            }
        }
        VT_DECIMAL => {
            out.0[3] &= !0x80;
            S_OK
        }
        VT_UI1 | VT_UI2 | VT_UINT | VT_UI4 => S_OK,
        VT_EMPTY => {
            out.set_vt(VT_I2);
            out.set_u16(0);
            S_OK
        }
        VT_NULL => {
            out.set_u16(0);
            S_OK
        }
        _ => DISP_E_BADVARTYPE,
    };
    Res::Done(hr)
}

/// VarFix and, with `int`, VarInt: the whole part, toward 0 or toward
/// minus infinity.
fn fix_or_int(cpu: &mut Cpu, v: V, out: &mut V, int: bool) -> Res {
    if let Some(r) = fetch_one(&v) {
        return r;
    }
    let vt = v.vt();
    out.set_vt(vt);
    let round = |f: f64| {
        if int || f >= 0.0 { f.floor() } else { f.ceil() }
    };
    let hr = match vt {
        VT_UI1 => {
            out.set_u8(v.u8v());
            S_OK
        }
        VT_BOOL | VT_I2 => {
            out.set_vt(VT_I2);
            out.set_u16(v.u16v());
            S_OK
        }
        VT_I4 => {
            out.set_u32(v.u32v());
            S_OK
        }
        VT_R4 => {
            out.set_r4(round(v.r4() as f64) as f32);
            S_OK
        }
        VT_BSTR => match r8_from_bstr(cpu, &v) {
            Ok(f) => {
                out.set_vt(VT_R8);
                out.set_r8(round(f));
                S_OK
            }
            Err(e) => {
                out.set_vt(VT_R8);
                e
            }
        },
        VT_DATE | VT_R8 => {
            out.set_r8(round(v.r8()));
            S_OK
        }
        VT_CY => {
            let c = v.i8v();
            let mut w = c / 10000 * 10000;
            if int && c < 0 && c % 10000 != 0 {
                w -= 10000;
            }
            out.set_u64(w as u64);
            S_OK
        }
        VT_DECIMAL => {
            let d = dec_of(&v).and_then(|d| if int { dec_int(&d) } else { dec_fix(&d) });
            match d {
                Ok(d) => {
                    out.set_dec(d);
                    S_OK
                }
                Err(e) => e,
            }
        }
        VT_EMPTY => {
            out.set_vt(VT_I2);
            out.set_u16(0);
            S_OK
        }
        VT_NULL => S_OK,
        _ => refused(&v),
    };
    if hr & 0x8000_0000 != 0 {
        out.set_vt(VT_EMPTY);
    }
    Res::Done(hr)
}

fn fix(cpu: &mut Cpu, _: &mut Temps, v: V, out: &mut V) -> Res {
    fix_or_int(cpu, v, out, false)
}

fn int(cpu: &mut Cpu, _: &mut Temps, v: V, out: &mut V) -> Res {
    fix_or_int(cpu, v, out, true)
}

/// VarNeg.
fn neg(cpu: &mut Cpu, _: &mut Temps, v: V, out: &mut V) -> Res {
    if let Some(r) = fetch_one(&v) {
        return r;
    }
    let vt = v.vt();
    out.set_vt(vt);
    let hr = match vt {
        VT_UI1 => {
            out.set_vt(VT_I2);
            out.set_u16((-(v.u8v() as i16)) as u16);
            S_OK
        }
        VT_BOOL | VT_I2 => {
            out.set_vt(VT_I2);
            let i = v.i2();
            if i == i16::MIN {
                out.set_vt(VT_I4);
                out.set_u32((-(i as i32)) as u32);
            } else {
                out.set_u16((-i) as u16);
            }
            S_OK
        }
        VT_I4 => {
            let i = v.i4();
            if i == i32::MIN {
                out.set_vt(VT_R8);
                out.set_r8(-(i as f64));
            } else {
                out.set_u32((-i) as u32);
            }
            S_OK
        }
        VT_R4 => {
            out.set_r4(-v.r4());
            S_OK
        }
        VT_DATE | VT_R8 => {
            out.set_r8(-v.r8());
            S_OK
        }
        VT_CY => {
            let c = v.i8v();
            if c == i64::MIN {
                DISP_E_OVERFLOW
            } else {
                out.set_u64((-c) as u64);
                S_OK
            }
        }
        VT_DECIMAL => {
            let mut d = v;
            d.0[3] ^= 0x80;
            out.0[2..].copy_from_slice(&d.0[2..]);
            S_OK
        }
        VT_BSTR => {
            out.set_vt(VT_R8);
            match r8_from_bstr(cpu, &v) {
                Ok(f) => {
                    out.set_r8(-f);
                    S_OK
                }
                Err(e) => e,
            }
        }
        VT_EMPTY => {
            out.set_vt(VT_I2);
            out.set_u16(0);
            S_OK
        }
        VT_NULL => S_OK,
        _ => refused(&v),
    };
    if hr & 0x8000_0000 != 0 {
        out.set_vt(VT_EMPTY);
    }
    Res::Done(hr)
}

/// VarNot: the bits of the value inverted, as an integer.
fn not(cpu: &mut Cpu, t: &mut Temps, v: V, out: &mut V) -> Res {
    if let Some(r) = fetch_one(&v) {
        return r;
    }
    let vt = v.vt();
    out.set_vt(vt);
    let as_i4 = |cpu: &mut Cpu, t: &mut Temps, v: &V, out: &mut V| match chg(cpu, t, v, 0, VT_I4) {
        Ok(i) => {
            out.set_vt(VT_I4);
            out.set_u32(!i.u32v());
            S_OK
        }
        Err(e) => {
            out.set_vt(VT_I4);
            e
        }
    };
    let hr = match vt {
        VT_I1 => {
            out.set_vt(VT_I4);
            out.set_u32(!(v.u8v() as i8 as i32) as u32);
            S_OK
        }
        VT_UI1 => {
            out.set_u8(!v.u8v());
            S_OK
        }
        VT_BOOL | VT_I2 => {
            out.set_u16(!v.u16v());
            S_OK
        }
        VT_UI2 => {
            out.set_vt(VT_I4);
            out.set_u32(!(v.u16v() as u32));
            S_OK
        }
        VT_DECIMAL => as_i4(cpu, t, &v, out),
        VT_INT | VT_I4 => {
            out.set_vt(VT_I4);
            out.set_u32(!v.u32v());
            S_OK
        }
        VT_UINT | VT_UI4 => {
            out.set_vt(VT_I4);
            out.set_u32(!v.u32v());
            S_OK
        }
        VT_R4 | VT_DATE | VT_R8 | VT_CY => as_i4(cpu, t, &v, out),
        VT_BSTR => match r8_from_bstr(cpu, &v) {
            Ok(f) => as_i4(cpu, t, &V::of(VT_R8, f.to_bits()), out),
            Err(e) => e,
        },
        VT_EMPTY => {
            out.set_vt(VT_I2);
            out.set_u16(0xFFFF);
            S_OK
        }
        VT_NULL => S_OK,
        _ => refused(&v),
    };
    if hr & 0x8000_0000 != 0 {
        out.set_vt(VT_EMPTY);
    }
    Res::Done(hr)
}

/// VarRound to `deci` decimals, halves away from 0.
fn round(cpu: &mut Cpu, _: &mut Temps, v: V, deci: i32, out: &mut V) -> Res {
    if let Some(r) = fetch_one(&v) {
        return r;
    }
    let scale = 10f64.powi(deci);
    let half_away = |f: f64| {
        if f > 0.0 {
            (f * scale + 0.5).floor() / scale
        } else {
            (f * scale - 0.5).ceil() / scale
        }
    };
    let hr = match v.vt() {
        VT_UI1 | VT_I2 | VT_I4 | VT_NULL => {
            *out = v;
            S_OK
        }
        VT_EMPTY => {
            out.set_vt(VT_I2);
            out.set_u16(0);
            S_OK
        }
        VT_BOOL => {
            out.set_vt(VT_I2);
            out.set_u16(v.u16v());
            S_OK
        }
        VT_BSTR => match r8_from_bstr(cpu, &v) {
            Ok(f) => {
                out.set_vt(VT_R8);
                out.set_r8(half_away(f));
                S_OK
            }
            Err(e) => e,
        },
        VT_R8 | VT_DATE => {
            out.set_vt(v.vt());
            out.set_r8(half_away(v.r8()));
            S_OK
        }
        VT_R4 => {
            out.set_vt(VT_R4);
            out.set_r4(half_away(v.r4() as f64) as f32);
            S_OK
        }
        VT_CY => {
            let factor = if deci > 3 {
                1.0f32
            } else {
                10f64.powi(4 - deci) as f32
            };
            let c = v.i8v();
            let q = (c as f32 / factor) as f64;
            let w = if c > 0 { q.floor() } else { q.ceil() } * factor as f64;
            out.set_vt(VT_CY);
            out.set_u64(w as i64 as u64);
            S_OK
        }
        _ => DISP_E_BADVARTYPE,
    };
    if hr & 0x8000_0000 != 0 {
        out.set_vt(VT_EMPTY);
    }
    Res::Done(hr)
}

// ---------------------------------------------------------------------
// VarCmp, VarCat and the functions of single types.

/// VarBstrCmp: NULL and empty BSTRs are equal and before the others; an
/// LCID of 0 compares the bytes, another compares as CompareString does
/// with `flags`.
pub(super) fn bstr_cmp(cpu: &mut Cpu, a: u32, b: u32, lcid: u32, flags: u32) -> u32 {
    let ua = variant::bstr_units(cpu, a);
    let ub = variant::bstr_units(cpu, b);
    let empty = |s: u32, u: &[u16]| s == 0 || u.first().is_none_or(|&c| c == 0);
    let (ea, eb) = (empty(a, &ua), empty(b, &ub));
    if ea && !eb {
        return VARCMP_LT;
    }
    if !ea && eb {
        return VARCMP_GT;
    }
    if lcid == 0 {
        let bytes = |cpu: &mut Cpu, s: u32| {
            let n = if s == 0 { 0 } else { super::byte_len(cpu, s) };
            let mut v = vec![0u8; n as usize];
            if n > 0 {
                cpu.bus.guest_read_bytes(s, &mut v);
            }
            v
        };
        let (x, y) = (bytes(cpu, a), bytes(cpu, b));
        return order(x, y);
    }
    if ua.is_empty() || ub.is_empty() {
        return order(ua.len(), ub.len());
    }
    match crate::win32::kernel32::sort_compare(flags, &ua, &ub) {
        std::cmp::Ordering::Less => VARCMP_LT,
        std::cmp::Ordering::Equal => VARCMP_EQ,
        std::cmp::Ordering::Greater => VARCMP_GT,
    }
}

/// VarCmp: VARCMP_LT, VARCMP_EQ, VARCMP_GT, VARCMP_NULL, or an error.
fn cmp(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, lcid: u32, flags: u32) -> u32 {
    if no_such_type(left) || no_such_type(right) {
        return DISP_E_BADVARTYPE;
    }
    let (lvt, rvt) = (base(left), base(right));
    let bit = |vt: u16| 1u64.checked_shl(vt as u32).unwrap_or(0);
    let xmask = bit(lvt) | bit(rvt);
    if (left.vt() | right.vt()) & !VT_TYPEMASK & !VT_RESERVED != 0 || lvt > VT_INT || rvt > VT_I8 {
        return DISP_E_BADVARTYPE;
    }
    let banned = [
        VT_I1,
        VT_UI2,
        VT_UI4,
        VT_UI8,
        VT_DISPATCH,
        VT_VARIANT,
        VT_UNKNOWN,
        15,
    ]
    .iter()
    .fold(0u64, |m, &vt| m | bit(vt));
    if rvt == VT_INT || xmask & banned != 0 {
        return DISP_E_TYPEMISMATCH;
    }
    if xmask == bit(VT_ERROR) {
        return VARCMP_EQ;
    } else if xmask & bit(VT_ERROR) != 0 {
        return DISP_E_TYPEMISMATCH;
    }
    if xmask & bit(VT_NULL) != 0 {
        return VARCMP_NULL;
    }
    if xmask == bit(VT_BSTR) {
        return bstr_cmp(cpu, left.u32v(), right.u32v(), lcid, flags);
    }
    // Changes made without the VT_RESERVED flag.
    let plain = |v: &V| {
        let mut p = *v;
        p.set_vt(v.vt() & !VT_RESERVED);
        p
    };
    if xmask & bit(VT_BSTR) != 0 {
        let swap = lvt != VT_BSTR;
        let (bstrv, nonbv) = if swap { (right, left) } else { (left, right) };
        let nonbvt = base(nonbv);
        // The string is read only where it decides: a BSTR is greater
        // than a number without VT_RESERVED, whatever it holds, and Wine's
        // vartest.c compares the pointer 100 so on Windows 98 SE.
        let bstr_empty =
            |cpu: &mut Cpu| bstrv.u32v() == 0 || units(cpu, bstrv).first().is_none_or(|&c| c == 0);
        let rc = if nonbvt == VT_EMPTY {
            if bstr_empty(cpu) {
                VARCMP_EQ
            } else {
                VARCMP_GT
            }
        } else {
            let breserv = extra(bstrv) != 0;
            let nreserv = extra(nonbv) != 0;
            if !breserv && !nreserv {
                VARCMP_GT
            } else if breserv && !nreserv {
                match chg(cpu, t, &plain(nonbv), 0, VT_BSTR) {
                    Ok(s) => bstr_cmp(cpu, bstrv.u32v(), s.u32v(), lcid, flags),
                    Err(e) => return e,
                }
            } else if !bstr_empty(cpu) {
                match chg(cpu, t, &plain(bstrv), 0, VT_R8) {
                    Err(_) => VARCMP_GT,
                    Ok(d) if breserv && nreserv => {
                        if d.r8() >= 0.0 {
                            VARCMP_GT
                        } else {
                            VARCMP_LT
                        }
                    }
                    Ok(_) => VARCMP_NULL,
                }
            } else {
                VARCMP_GT
            }
        };
        let rc = match (swap, rc) {
            (true, VARCMP_GT) => VARCMP_LT,
            (true, VARCMP_LT) => VARCMP_GT,
            (_, rc) => rc,
        };
        if rc != VARCMP_NULL {
            return rc;
        }
    }
    let mut vt = if xmask & bit(VT_DECIMAL) != 0 {
        VT_DECIMAL
    } else if xmask & bit(VT_BSTR) != 0 {
        VT_R8
    } else if xmask & bit(VT_R4) != 0 {
        VT_R4
    } else if xmask & (bit(VT_R8) | bit(VT_DATE)) != 0 {
        VT_R8
    } else if xmask & bit(VT_CY) != 0 {
        VT_CY
    } else {
        VT_I8
    };
    let (pl, pr) = (plain(left), plain(right));
    let mut lv = match chg(cpu, t, &pl, 0, vt) {
        Err(DISP_E_OVERFLOW) if vt != VT_R8 => {
            vt = VT_R8;
            chg(cpu, t, &pl, 0, vt)
        }
        r => r,
    };
    if let Err(e) = lv {
        return e;
    }
    let rv = match chg(cpu, t, &pr, 0, vt) {
        Err(DISP_E_OVERFLOW) if vt != VT_R8 => {
            vt = VT_R8;
            lv = chg(cpu, t, &pl, 0, vt);
            if let Err(e) = lv {
                return e;
            }
            chg(cpu, t, &pr, 0, vt)
        }
        r => r,
    };
    let (lv, rv) = match (lv, rv) {
        (Ok(l), Ok(r)) => (l, r),
        (_, Err(e)) | (Err(e), _) => return e,
    };
    match vt {
        VT_CY => order(lv.i8v(), rv.i8v()),
        VT_DECIMAL => match (dec_of(&lv), dec_of(&rv)) {
            (Ok(a), Ok(b)) => dec_cmp(&a, &b),
            _ => E_INVALIDARG,
        },
        VT_I8 => order(lv.i8v(), rv.i8v()),
        VT_R4 => order(lv.r4(), rv.r4()),
        VT_R8 => order(lv.r8(), rv.r8()),
        _ => E_FAIL,
    }
}

/// The types VarCat joins as text.
fn cat_type(vt: u16) -> bool {
    matches!(
        vt,
        VT_I2
            | VT_I4
            | VT_R4
            | VT_R8
            | VT_CY
            | VT_BOOL
            | VT_BSTR
            | VT_I1
            | VT_UI1
            | VT_UI2
            | VT_UI4
            | VT_I8
            | VT_UI8
            | VT_INT
            | VT_UINT
            | VT_EMPTY
            | VT_NULL
            | VT_DATE
            | VT_DECIMAL
            | VT_DISPATCH
    )
}

/// VarCat: both operands as text, joined; NULL beside NULL is NULL, and
/// a NULL beside another value is empty text.
fn cat(cpu: &mut Cpu, t: &mut Temps, left: &V, right: &V, out: &mut V) -> u32 {
    let (l, r) = (left.vt(), right.vt());
    if l == VT_NULL && r == VT_NULL {
        out.set_vt(VT_NULL);
        return S_OK;
    }
    let numberish = |vt: u16| cat_type(vt) && !matches!(vt, VT_DISPATCH);
    let hr = if l == VT_VARIANT && matches!(r, VT_ERROR | VT_DATE | VT_DECIMAL) {
        DISP_E_TYPEMISMATCH
    } else if cat_type(l) && cat_type(r) {
        S_OK
    } else if (r == VT_ERROR && l < VT_VOID)
        || (l == VT_ERROR && matches!(r, VT_DATE | VT_ERROR | VT_DECIMAL))
    {
        DISP_E_TYPEMISMATCH
    } else if matches!(r, VT_DATE | VT_ERROR | VT_DECIMAL) {
        DISP_E_BADVARTYPE
    } else if l == VT_ERROR || r == VT_ERROR || l == VT_VARIANT || (r == VT_VARIANT && numberish(l))
    {
        DISP_E_TYPEMISMATCH
    } else {
        DISP_E_BADVARTYPE
    };
    if hr != S_OK {
        out.set_vt(VT_EMPTY);
        return hr;
    }
    out.set_vt(VT_BSTR);
    let text = |cpu: &mut Cpu, t: &mut Temps, v: &V, other: u16| -> Result<u32, u32> {
        match v.vt() {
            VT_BSTR => Ok(v.u32v()),
            VT_BOOL => {
                let s: &str = if v.u16v() != 0 { "True" } else { "False" };
                let u: Vec<u16> = s.encode_utf16().collect();
                let b = new_bstr(cpu, &u);
                t.push(b);
                Ok(b)
            }
            VT_NULL => Ok(0),
            _ => match chg(cpu, t, v, 0, VT_BSTR) {
                Ok(s) => Ok(s.u32v()),
                Err(e) => Err(if v.vt() == VT_NULL && numberish(other) {
                    DISP_E_BADVARTYPE
                } else {
                    e
                }),
            },
        }
    };
    let a = match text(cpu, t, left, r) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let b = match text(cpu, t, right, l) {
        Ok(b) => b,
        Err(e) => return e,
    };
    bstr_cat(cpu, a, b, out)
}

// ---------------------------------------------------------------------
// The exported functions.

/// The binary operators, by their number in a fetch task.
type Binary = fn(&mut Cpu, &mut Temps, V, V, &mut V) -> Res;
const BINARY: [Binary; 13] = [
    add, sub, mul, div, idiv, modulo, pow, and, or, xor, eqv, imp, cat_op,
];

fn cat_op(cpu: &mut Cpu, t: &mut Temps, left: V, right: V, out: &mut V) -> Res {
    // An object stands for its value here too, as VariantChangeType's
    // change of it to text fetches that. It is fetched once both types
    // pass VarCat's check; a null object fails in `cat`'s change.
    let (l, r) = (left.vt(), right.vt());
    let object = |v: &V| v.vt() == VT_DISPATCH && v.u32v() != 0;
    if cat_type(l)
        && cat_type(r)
        && let Some(res) = fetch(object(&left).then_some(&left), object(&right).then_some(&right))
    {
        return res;
    }
    Res::Done(cat(cpu, t, &left, &right, out))
}

/// The unary operators, by their number in a fetch task, after the
/// binary ones. VarRound takes its decimals from the task.
type Unary = fn(&mut Cpu, &mut Temps, V, &mut V) -> Res;
const UNARY: [Unary; 5] = [abs, fix, int, neg, not];
const ROUND: usize = BINARY.len() + UNARY.len();

/// Run operator `op` on the VARIANTs at `l` (and `r`, for a binary one)
/// with `fetched` in place of the objects it fetched, and put its result
/// at `out`. Some(Res::Fetch) when it needs objects fetched first.
fn run(cpu: &mut Cpu, op: usize, args: [u32; 4], fetched: [Option<V>; 2]) -> Result<u32, u8> {
    let [l, r, out_at, deci] = args;
    let Some(mut left) = V::load(cpu, l) else {
        return Ok(E_INVALIDARG);
    };
    let unary = op >= BINARY.len();
    let mut right = if unary {
        V::default()
    } else {
        match V::load(cpu, r) {
            Some(v) => v,
            None => return Ok(E_INVALIDARG),
        }
    };
    if let Some(v) = fetched[0] {
        left = v;
    }
    if let Some(v) = fetched[1] {
        right = v;
    }
    let Some(mut out) = V::load(cpu, out_at).filter(|_| cpu.bus.guest_probe(out_at, 16, true))
    else {
        return Ok(E_INVALIDARG);
    };
    // OLEAUT32 2.40 has no 64-bit integers: an operand of VT_I8 or
    // VT_UI8 is DISP_E_BADVARTYPE in every operator on Windows 98 SE
    // (fixtures/probe-vartest-win98). An array, or a VT_RECORD on the
    // right, fails first as with any other type: DISP_E_TYPEMISMATCH in
    // VarSub for VT_I8 less a VT_RECORD, DISP_E_BADVARTYPE the other way.
    let others_first = extra(&left) >= VT_ARRAY
        || (!unary && (extra(&right) >= VT_ARRAY || base(&right) == VT_RECORD));
    if !others_first && (no_such_type(&left) || (!unary && no_such_type(&right))) {
        out.set_vt(VT_EMPTY);
        cpu.bus.guest_write_bytes(out_at, &out.0);
        return Ok(DISP_E_BADVARTYPE);
    }
    let mut temps = Temps::new();
    let res = if op < BINARY.len() {
        BINARY[op](cpu, &mut temps, left, right, &mut out)
    } else if op == ROUND {
        round(cpu, &mut temps, left, deci as i32, &mut out)
    } else {
        UNARY[op - BINARY.len()](cpu, &mut temps, left, &mut out)
    };
    let kept = (out.vt() == VT_BSTR).then(|| out.u32v());
    for s in temps {
        if Some(s) != kept {
            super::free(cpu, s);
        }
    }
    match res {
        Res::Done(hr) => {
            cpu.bus.guest_write_bytes(out_at, &out.0);
            Ok(hr)
        }
        Res::Fetch(mask) => Err(mask),
    }
}

/// Run operator `op`, through a task that fetches its objects' values if
/// it needs them.
fn operate(cpu: &mut Cpu, op: usize, args: [u32; 4]) -> Option<u32> {
    match run(cpu, op, args, [None, None]) {
        Ok(hr) => Some(hr),
        Err(mask) => {
            let mut vars = vec![super::VAR_FETCH, op as u32, mask as u32];
            vars.extend_from_slice(&args);
            vars.push(S_OK);
            crate::win32::task::start(
                cpu,
                crate::win32::task::OLEAUT32_OBJECTS,
                vars,
                FETCH_SCRATCH,
            )
        }
    }
}

// A fetch task's scratch: an empty DISPPARAMS, IID_NULL, and a VARIANT
// for the value of each operand.
const PARAMS: u32 = 0;
const IID_NULL: u32 = 16;
const SLOTS: u32 = 32;
const FETCH_SCRATCH: u32 = 64;
const DISPATCH_PROPERTYGET: u32 = 2;
const LOCALE_USER_DEFAULT: u32 = 0x400;

/// The task of an operator whose operands are objects (variables: the
/// kind, the operator, which operands to fetch, the four arguments, and
/// the result so far): IDispatch::Invoke of DISPID_VALUE on each, the
/// operator on the values, then VariantClear of the values.
pub fn fetch_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (op, mask) = (t.var(1) as usize, t.var(2) as u8);
    let args = [t.var(3), t.var(4), t.var(5), t.var(6)];
    let step = t.step;
    if step >= 3 {
        // VariantClear of the value of operand `step - 3` returned.
        return clear_from(t, step as u32 - 2);
    }
    // Steps 1 and 2 go on after the fetch of the left and the right
    // operand.
    if step >= 1 && value & 0x8000_0000 != 0 {
        t.set(7, value);
        return clear_from(t, 0);
    }
    for side in step as u32..2 {
        if mask >> side & 1 == 0 {
            continue;
        }
        let this = cpu.bus.guest_read_32(args[side as usize] + 8);
        let Some(invoke) = crate::win32::ole32::method(cpu, this, 6) else {
            t.set(7, DISP_E_TYPEMISMATCH);
            return clear_from(t, 0);
        };
        let call = [
            this,
            0,
            t.scratch + IID_NULL,
            LOCALE_USER_DEFAULT,
            DISPATCH_PROPERTYGET,
            t.scratch + PARAMS,
            slot(t, side),
            0,
            0,
        ];
        return Next::call(invoke, &call, side as u16 + 1);
    }
    let mut fetched = [None, None];
    for side in 0..2u32 {
        if mask >> side & 1 == 1 {
            fetched[side as usize] = V::load(cpu, slot(t, side));
        }
    }
    // A value that is an object again isn't fetched again.
    let hr = run(cpu, op, args, fetched).unwrap_or(DISP_E_TYPEMISMATCH);
    t.set(7, hr);
    clear_from(t, 0)
}

/// The VARIANT the value of operand `side` is fetched into.
fn slot(t: &Task, side: u32) -> u32 {
    t.scratch + SLOTS + 16 * side
}

/// VariantClear of the fetched values from operand `side` on, then the
/// result.
fn clear_from(t: &mut Task, side: u32) -> Next {
    let mask = t.var(2);
    for s in side..2 {
        if mask >> s & 1 == 1 {
            return Next::call(
                super::address_of("VariantClear"),
                &[slot(t, s)],
                s as u16 + 3,
            );
        }
    }
    Next::Done(t.var(7))
}

fn binary_args(args: &[u32]) -> [u32; 4] {
    let &[l, r, out] = args else { unreachable!() };
    [l, r, out, 0]
}

fn unary_args(args: &[u32]) -> [u32; 4] {
    let &[v, out] = args else { unreachable!() };
    [v, 0, out, 0]
}

pub fn var_add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 0, binary_args(args))
}
pub fn var_sub(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 1, binary_args(args))
}
pub fn var_mul(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 2, binary_args(args))
}
pub fn var_div(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 3, binary_args(args))
}
pub fn var_idiv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 4, binary_args(args))
}
pub fn var_mod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 5, binary_args(args))
}
pub fn var_pow(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 6, binary_args(args))
}
pub fn var_and(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 7, binary_args(args))
}
pub fn var_or(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 8, binary_args(args))
}
pub fn var_xor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 9, binary_args(args))
}
pub fn var_eqv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 10, binary_args(args))
}
pub fn var_imp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 11, binary_args(args))
}
pub fn var_cat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, 12, binary_args(args))
}
pub fn var_abs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, BINARY.len(), unary_args(args))
}
pub fn var_fix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, BINARY.len() + 1, unary_args(args))
}
pub fn var_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, BINARY.len() + 2, unary_args(args))
}
pub fn var_neg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, BINARY.len() + 3, unary_args(args))
}
pub fn var_not(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    operate(cpu, BINARY.len() + 4, unary_args(args))
}

/// VarRound(in, decimals, out).
pub fn var_round(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[v, deci, out] = args else {
        unreachable!()
    };
    operate(cpu, ROUND, [v, 0, out, deci])
}

/// VarCmp(left, right, lcid, flags).
pub fn var_cmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[l, r, lcid, flags] = args else {
        unreachable!()
    };
    let (Some(left), Some(right)) = (V::load(cpu, l), V::load(cpu, r)) else {
        return Some(E_INVALIDARG);
    };
    let mut temps = Temps::new();
    let hr = cmp(cpu, &mut temps, &left, &right, lcid, flags);
    for s in temps {
        super::free(cpu, s);
    }
    Some(hr)
}

/// VarBstrCat(left, right, out).
pub fn var_bstr_cat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[a, b, out] = args else { unreachable!() };
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    match cat_bstrs(cpu, a, b) {
        Some(s) => {
            cpu.bus.guest_write_32(out, s);
            Some(S_OK)
        }
        None => Some(E_OUTOFMEMORY),
    }
}

/// VarBstrCmp(left, right, lcid, flags).
pub fn var_bstr_cmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[a, b, lcid, flags] = args else {
        unreachable!()
    };
    Some(bstr_cmp(cpu, a, b, lcid, flags))
}

/// VarDecAdd(left, right, out).
pub fn var_dec_add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[a, b, out] = args else { unreachable!() };
    let sum = decimal::read(cpu, a).and_then(|a| dec_add(&a, &decimal::read(cpu, b)?));
    decimal::write_result(cpu, out, sum)
}

/// VarDecCmp(left, right).
pub fn var_dec_cmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[a, b] = args else { unreachable!() };
    if a == 0 || b == 0 {
        return Some(VARCMP_NULL);
    }
    match (decimal::read(cpu, a), decimal::read(cpu, b)) {
        (Ok(x), Ok(y)) => Some(dec_cmp(&x, &y)),
        (Err(e), _) | (_, Err(e)) => Some(e),
    }
}

/// VarCyMulI4(cy, i4, out): the CY, its eight bytes as two arguments,
/// times a LONG.
pub fn var_cy_mul_i4(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lo, hi, i, out] = args else {
        unreachable!()
    };
    let cy = ((hi as u64) << 32 | lo as u64) as i64;
    match cy_from_r8(cy as f64 / 10000.0 * i as i32 as f64) {
        Ok(c) => {
            if out == 0 || !cpu.bus.guest_probe(out, 8, true) {
                return Some(E_INVALIDARG);
            }
            cpu.bus.guest_write_bytes(out, &c.to_le_bytes());
            Some(S_OK)
        }
        Err(e) => Some(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(m: u128, scale: u8, negative: bool) -> Decimal {
        Decimal {
            mantissa: m,
            scale,
            negative,
        }
    }

    #[test]
    fn decimals_add_at_the_larger_scale() {
        // 1.5 + 2.25 = 3.75; 1 - 2.5 = -1.5; -1 + 1 = 0, not negative.
        assert_eq!(
            dec_add(&dec(15, 1, false), &dec(225, 2, false)),
            Ok(dec(375, 2, false))
        );
        assert_eq!(
            dec_add(&dec(1, 0, false), &dec(25, 1, true)),
            Ok(dec(15, 1, true))
        );
        assert_eq!(
            dec_add(&dec(1, 0, true), &dec(1, 0, false)),
            Ok(dec(0, 0, false))
        );
        // The largest DECIMAL plus 1 overflows; plus 0.4 rounds back.
        assert_eq!(
            dec_add(&dec(decimal::MAX, 0, false), &dec(1, 0, false)),
            Err(DISP_E_OVERFLOW)
        );
        assert_eq!(
            dec_add(&dec(decimal::MAX, 0, false), &dec(4, 1, false)),
            Ok(dec(decimal::MAX, 0, false))
        );
    }

    #[test]
    fn decimals_multiply_and_divide() {
        // 1.5 * 1.5 = 2.25; 1 / 4 = 0.25; 10 / 4 = 2.5; 1 / 3 has 28
        // decimals, the last rounded.
        assert_eq!(
            dec_mul(&dec(15, 1, false), &dec(15, 1, false)),
            Ok(dec(225, 2, false))
        );
        assert_eq!(
            dec_div(&dec(1, 0, false), &dec(4, 0, false)),
            Ok(dec(25, 2, false))
        );
        assert_eq!(
            dec_div(&dec(10, 0, false), &dec(4, 0, true)),
            Ok(dec(25, 1, true))
        );
        let third = dec_div(&dec(1, 0, false), &dec(3, 0, false)).unwrap();
        assert_eq!(third, dec(3_333_333_333_333_333_333_333_333_333, 28, false));
        let two_thirds = dec_div(&dec(2, 0, false), &dec(3, 0, false)).unwrap();
        assert_eq!(
            two_thirds,
            dec(6_666_666_666_666_666_666_666_666_667, 28, false)
        );
        assert_eq!(
            dec_div(&dec(1, 0, false), &dec(0, 0, false)),
            Err(DISP_E_DIVBYZERO)
        );
    }

    #[test]
    fn decimals_compare_by_value() {
        assert_eq!(dec_cmp(&dec(10, 1, false), &dec(1, 0, false)), VARCMP_EQ);
        assert_eq!(dec_cmp(&dec(1, 0, true), &dec(0, 0, false)), VARCMP_LT);
        assert_eq!(dec_cmp(&dec(0, 0, true), &dec(0, 0, false)), VARCMP_EQ);
        assert_eq!(dec_cmp(&dec(2, 0, true), &dec(1, 0, true)), VARCMP_LT);
    }
}
