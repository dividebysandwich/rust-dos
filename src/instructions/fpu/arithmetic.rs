use crate::cpu::{Cpu, FpuFlags};
use crate::f80::{F80, F80_EXP_BIAS, REAL_INDEFINITE, canon_f64};
use crate::instructions::fpu::extended::{self, Ext, Rounded};
use crate::instructions::utils::calculate_addr;
use iced_x86::{Instruction, MemorySize, OpKind, Register};

// Get the destination index for Pop instructions (e.g., FADDP ST(i), ST(0))
pub fn get_pop_dst_index(instr: &Instruction) -> usize {
    let reg = instr.op0_register();
    if reg == Register::None || reg == Register::ST1 { 1 } else { reg.number() - Register::ST0.number() }
}

/// a + b as a 387 gives it under control word `control`, where both are
/// doubles and the result is one too: the exact sum rounded once to the
/// precision field's 24, 53 or 64 bits as the rounding field says (what
/// `F80::add` gives, case for case, without its 80 bits). None at 64 bits
/// (and with the reserved precision, which `F80::add` takes as 64) where
/// the sum needs more than a double's 53, and where the sum or its
/// rounding isn't zero or a normal double: the 80 bits add those
/// (`F80::add`). The dynamic recompiler's code does the same
/// (`narrow_addsub` in `dynrec/x64.rs` and `dynrec/a64.rs`), case for
/// case, which keeps the registers' bits (a double alone, or 80 bits) the
/// same on both cores.
///
/// Why it is exact: the double sum `s` and what it left out, `e` (Knuth's
/// two-sum, exact), add up to the exact sum, with |e| at most half of
/// `s`'s last place. At 53 bits `s` is the sum rounded to nearest, and a
/// directed rounding is `s` or its neighbour on `e`'s side. At 24 bits an
/// odd `s` is no single and no halfway point between two, and none lies
/// between it and the exact sum, so it rounds as the exact sum does. An
/// even `s` that isn't exact, moved to its odd neighbour on `e`'s side,
/// rounds the same for the same reason. Only an `s` with its low 28 bits
/// 0 (a single, or halfway between two) can be even and not exact with
/// that making a difference, so only it needs `e`.
#[inline]
pub fn narrow_sum(control: u16, a: f64, b: f64) -> Option<f64> {
    // An infinity or a NaN among the operands makes the sum one.
    let sum = a + b;
    let rc = control >> 10 & 3;
    if sum == 0.0 {
        // Exact: two zeros, or a cancellation, which is +0 (as the host
        // gives it) but -0 rounding down.
        return Some(if rc == 1 {
            f64::from_bits((a.to_bits() | b.to_bits()) & 1 << 63)
        } else {
            sum
        });
    }
    if !sum.is_normal() {
        return None;
    }
    let error = || {
        let part = sum - a;
        (a - (sum - part)) + (b - part)
    };
    // -1 where the exact sum's magnitude is below the double sum's, 0
    // where above.
    let below = |e: f64| ((e.to_bits() ^ sum.to_bits()) as i64 >> 63) as u64;
    let mut bits = sum.to_bits();
    // Rounding away from 0: down for a negative sum, up for a positive.
    let away = rc as u64 + (bits >> 63) == 2;
    match control >> 8 & 3 {
        2 => {
            if rc != 0 {
                let e = error();
                if e != 0.0 {
                    let below = below(e);
                    bits = bits.wrapping_add(if away { below.wrapping_add(1) } else { below });
                }
            }
        }
        0 => {
            const MASK: u64 = (1 << 29) - 1;
            if bits & (MASK >> 1) == 0 {
                let e = error();
                if e != 0.0 {
                    bits = bits.wrapping_add(below(e).wrapping_mul(2).wrapping_add(1));
                }
            }
            bits = match rc {
                0 => (bits + (MASK >> 1) + (bits >> 29 & 1)) & !MASK,
                _ if away => (bits + MASK) & !MASK,
                _ => bits & !MASK,
            };
        }
        // 64 bits, and the reserved setting, which rounds the same.
        _ => return (error() == 0.0).then_some(sum),
    }
    let result = f64::from_bits(bits);
    result.is_normal().then_some(result)
}

/// ST(dst) = ST(a) + ST(b), or - with `sub`: rounded as the control word
/// says, by `narrow_sum` where both are doubles and it has the result,
/// else by the registers' 80 bits (`F80::add`), or with `fpu_fast` as
/// their doubles add (`sum`).
/// The dynamic recompiler's code calls it too.
pub fn addsub_st(cpu: &mut Cpu, dst: usize, a: usize, b: usize, sub: bool) {
    if cpu.fpu_fast {
        let sum = sum(cpu.fpu_get_f64(a), cpu.fpu_get_f64(b), sub);
        cpu.fpu_set_f64(dst, sum);
        return;
    }
    let control = cpu.fpu_control;
    if let (Some(x), Some(y)) = (cpu.fpu_only_double(a), cpu.fpu_only_double(b))
        && let Some(sum) = narrow_sum(control, x, if sub { -y } else { y })
    {
        cpu.fpu_set_f64(dst, sum);
        return;
    }
    let mut x = cpu.fpu_get(a);
    let y = cpu.fpu_get(b);
    let invalid = if sub {
        x.sub(y, control)
    } else {
        x.add(y, control)
    };
    if invalid {
        cpu.set_fpu_flag(FpuFlags::IE, true);
    }
    cpu.fpu_set(dst, x);
}

/// What `addsub_value` does with ST(0) and the value.
pub const ADD_VALUE: u32 = 0;
pub const SUB_VALUE: u32 = 1;
pub const SUBR_VALUE: u32 = 2;

/// ST(0) += a memory operand's value, or -=, or the value - ST(0).
pub fn addsub_value(cpu: &mut Cpu, kind: u32, value: f64) {
    if cpu.fpu_fast {
        // (The value as a register would have it, as FMUL's.)
        let (value, st0) = (canon_f64(value), cpu.fpu_get_f64(0));
        let sum = match kind {
            ADD_VALUE => sum(st0, value, false),
            SUB_VALUE => sum(st0, value, true),
            _ => sum(value, st0, true),
        };
        cpu.fpu_set_f64(0, sum);
        return;
    }
    let control = cpu.fpu_control;
    if let Some(st0) = cpu.fpu_only_double(0) {
        let sum = match kind {
            ADD_VALUE => narrow_sum(control, st0, value),
            SUB_VALUE => narrow_sum(control, st0, -value),
            _ => narrow_sum(control, value, -st0),
        };
        if let Some(sum) = sum {
            cpu.fpu_set_f64(0, sum);
            return;
        }
    }
    let mut val = F80::new();
    val.set_f64(value);
    let mut st0 = cpu.fpu_get(0);
    let invalid = match kind {
        ADD_VALUE => st0.add(val, control),
        SUB_VALUE => st0.sub(val, control),
        _ => {
            let invalid = val.sub(st0, control);
            st0 = val;
            invalid
        }
    };
    if invalid {
        cpu.set_fpu_flag(FpuFlags::IE, true);
    }
    cpu.fpu_set(0, st0);
}

/// A real memory operand as a double.
fn real_operand(cpu: &mut Cpu, instr: &Instruction) -> Option<f64> {
    let addr = calculate_addr(cpu, instr);
    match instr.memory_size() {
        MemorySize::Float32 => Some(f32::from_bits(cpu.lin_read_32(addr)) as f64),
        MemorySize::Float64 => Some(f64::from_bits(cpu.lin_read_64(addr))),
        _ => None,
    }
}

/// ST(i) = dividend / divisor as doubles; a division by 0 then as
/// `divided_by_zero` finishes it.
fn divide(cpu: &mut Cpu, i: usize, dividend: f64, divisor: f64) {
    cpu.fpu_set_f64(i, dividend / divisor);
    if divisor == 0.0 {
        divided_by_zero(cpu, i);
    }
}

/// A division by 0 whose quotient as doubles divide (±infinity, or a NaN
/// for 0/0) is in ST(i), finished as a 387 with its exceptions masked
/// does: x/0 is the infinity, with ZE; 0/0 the real indefinite, with IE.
/// (DJGPP's startup tells a 387 from a 287 by 1/0's sign.)
pub fn divided_by_zero(cpu: &mut Cpu, i: usize) {
    let quotient = cpu.fpu_get(i);
    if quotient.is_nan() {
        let mut v = F80::new();
        v.set_real_indefinite();
        cpu.fpu_set(i, v);
        cpu.set_fpu_flag(FpuFlags::IE, true);
    } else {
        cpu.set_fpu_flag(FpuFlags::ZE, true);
    }
}

/// An integer memory operand (a word or a dword) as the double it is.
fn int_operand(cpu: &mut Cpu, instr: &Instruction) -> f64 {
    let addr = calculate_addr(cpu, instr);
    cpu.load_int_to_f80(addr, instr.memory_size()).get_f64()
}

// FIADD: Add Integer
// ST(0) = ST(0) + [mem_int]
pub fn fiadd(cpu: &mut Cpu, instr: &Instruction) {
    let val = int_operand(cpu, instr);
    addsub_value(cpu, ADD_VALUE, val);
}

// FISUB: Subtract Integer
// ST(0) = ST(0) - [mem_int]
pub fn fisub(cpu: &mut Cpu, instr: &Instruction) {
    let val = int_operand(cpu, instr);
    addsub_value(cpu, SUB_VALUE, val);
}

// FISUBR: Subtract Integer Reverse
// ST(0) = [mem_int] - ST(0)
pub fn fisubr(cpu: &mut Cpu, instr: &Instruction) {
    let val = int_operand(cpu, instr);
    addsub_value(cpu, SUBR_VALUE, val);
}

// FIMUL: Multiply Integer
// ST(0) = ST(0) * [mem_int]
pub fn fimul(cpu: &mut Cpu, instr: &Instruction) {
    let addr = calculate_addr(cpu, instr);
    let val = cpu.load_int_to_f80(addr, instr.memory_size()).get_f64();
    // As a double, as FMUL's (which an F80 set to it comes to).
    let st0 = cpu.fpu_get(0).get_f64();
    cpu.fpu_set_f64(0, product(st0, val));
}

// FIDIV: Divide Integer
// ST(0) = ST(0) / [mem_int]
pub fn fidiv(cpu: &mut Cpu, instr: &Instruction) {
    let addr = calculate_addr(cpu, instr);
    let val = cpu.load_int_to_f80(addr, instr.memory_size()).get_f64();
    divide(cpu, 0, cpu.fpu_get_f64(0), val);
}

// FIDIVR: Reverse Integer Divide
// ST(0) = [mem_int] / ST(0)
pub fn fidivr(cpu: &mut Cpu, instr: &Instruction) {
    let addr = calculate_addr(cpu, instr);
    let val = cpu.load_int_to_f80(addr, instr.memory_size()).get_f64();
    divide(cpu, 0, val, cpu.fpu_get_f64(0));
}

// FADD: Add Real
pub fn fadd(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        let val = real_operand(cpu, instr).unwrap_or(0.0);
        addsub_value(cpu, ADD_VALUE, val);
    } else {
        let dst_reg = instr.op0_register();
        let src_reg = instr.op1_register();
        let idx_src = src_reg.number() - Register::ST0.number();
        let idx_dst = dst_reg.number() - Register::ST0.number();
        addsub_st(cpu, idx_dst, idx_dst, idx_src, false);
    }
}

// FADDP: Add and Pop
pub fn faddp(cpu: &mut Cpu, instr: &Instruction) {
    let dst_reg = instr.op0_register();
    let idx = if dst_reg == Register::None || dst_reg == Register::ST1 {
        1
    } else {
        dst_reg.number() - Register::ST0.number()
    };

    addsub_st(cpu, idx, idx, 0, false);
    cpu.fpu_drop();
}

// FSUB: Subtract Real
// ST(0) = ST(0) - Src  OR  Dest = Dest - ST(0)
pub fn fsub(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        let val = real_operand(cpu, instr).unwrap_or(0.0);
        addsub_value(cpu, SUB_VALUE, val);
    } else {
        let dst_idx = instr.op0_register().number() - Register::ST0.number();
        let src_idx = instr.op1_register().number() - Register::ST0.number();
        addsub_st(cpu, dst_idx, dst_idx, src_idx, true);
    }
}

// FSUBP: Subtract and Pop
// ST(i) = ST(i) - ST(0); Pop ST(0)
pub fn fsubp(cpu: &mut Cpu, instr: &Instruction) {
    let idx = get_pop_dst_index(instr);

    addsub_st(cpu, idx, idx, 0, true);
    cpu.fpu_drop();
}

// FSUBR: Reverse Subtract
// ST(0) = Src - ST(0)  OR  Dest = ST(0) - Dest
pub fn fsubr(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        let val = real_operand(cpu, instr).unwrap_or(0.0);
        addsub_value(cpu, SUBR_VALUE, val);
    } else {
        let dst_idx = instr.op0_register().number() - Register::ST0.number();
        let src_idx = instr.op1_register().number() - Register::ST0.number();
        addsub_st(cpu, dst_idx, src_idx, dst_idx, true);
    }
}

// FSUBRP: Reverse Subtract and Pop
// ST(i) = ST(0) - ST(i); Pop ST(0)
pub fn fsubrp(cpu: &mut Cpu, instr: &Instruction) {
    let idx = get_pop_dst_index(instr);

    addsub_st(cpu, idx, 0, idx, true);
    cpu.fpu_drop();
}

/// a * b, with a NaN of a's where both are NaNs, as SSE2's MULSD and
/// ARM64's FMUL give it with a as the first operand, which the dynamic
/// recompiler's code has it. (The compiler takes `*` as commutative and
/// may swap them, which would make the NaN b's.)
#[inline]
pub fn product(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else {
        a * b
    }
}

/// a + b, or a - b with `sub`, in fast mode (`fpu_fast`): rounded to
/// nearest, whatever the control word says, as the multiplications and
/// divisions are. Where both are NaNs, a's, as SSE2's ADDSD and SUBSD and
/// ARM64's FADD and FSUB give it with a as the first operand (as
/// `product`).
#[inline]
pub fn sum(a: f64, b: f64, sub: bool) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if sub {
        a - b
    } else {
        a + b
    }
}

// FMUL: Multiply Real
pub fn fmul(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        let val = canon_f64(real_operand(cpu, instr).unwrap_or(0.0));
        let product = product(cpu.fpu_get_f64(0), val);
        cpu.fpu_set_f64(0, product);
    } else {
        let dst_idx = instr.op0_register().number() - Register::ST0.number();
        let src_idx = instr.op1_register().number() - Register::ST0.number();
        let product = product(cpu.fpu_get_f64(dst_idx), cpu.fpu_get_f64(src_idx));
        cpu.fpu_set_f64(dst_idx, product);
    }
}

// FMULP: Multiply and Pop
pub fn fmulp(cpu: &mut Cpu, instr: &Instruction) {
    let idx = get_pop_dst_index(instr);
    let product = product(cpu.fpu_get_f64(idx), cpu.fpu_get_f64(0));
    cpu.fpu_set_f64(idx, product);
    cpu.fpu_drop();
}

// FDIV: Floating Point Divide
pub fn fdiv(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        let divisor = canon_f64(real_operand(cpu, instr).unwrap_or(0.0));
        divide(cpu, 0, cpu.fpu_get_f64(0), divisor);
    } else {
        let dst_idx = instr.op0_register().number() - Register::ST0.number();
        let src_idx = instr.op1_register().number() - Register::ST0.number();
        divide(cpu, dst_idx, cpu.fpu_get_f64(dst_idx), cpu.fpu_get_f64(src_idx));
    }
}

// FDIVP: Divide and Pop
pub fn fdivp(cpu: &mut Cpu, instr: &Instruction) {
    let idx = get_pop_dst_index(instr);
    divide(cpu, idx, cpu.fpu_get_f64(idx), cpu.fpu_get_f64(0));
    cpu.fpu_drop();
}

// FDIVR: Reverse Divide
pub fn fdivr(cpu: &mut Cpu, instr: &Instruction) {
    if instr.op0_kind() == OpKind::Memory {
        // FDIVR [mem] -> ST(0) = [mem] / ST(0)
        let val = canon_f64(real_operand(cpu, instr).unwrap_or(1.0));
        divide(cpu, 0, val, cpu.fpu_get_f64(0));
    } else {
        let dst_idx = instr.op0_register().number() - Register::ST0.number();
        let src_idx = instr.op1_register().number() - Register::ST0.number();
        // FDIVR ST(0), ST(i) -> ST(0) = ST(i) / ST(0)
        // FDIVR ST(i), ST(0) -> ST(i) = ST(0) / ST(i)
        divide(cpu, dst_idx, cpu.fpu_get_f64(src_idx), cpu.fpu_get_f64(dst_idx));
    }
}

// FDIVRP: Reverse Divide and Pop
// ST(i) = ST(0) / ST(i); Pop ST(0)
pub fn fdivrp(cpu: &mut Cpu, instr: &Instruction) {
    let idx = get_pop_dst_index(instr);
    divide(cpu, idx, cpu.fpu_get_f64(0), cpu.fpu_get_f64(idx));
    cpu.fpu_drop();
}

// --- ADVANCED ARITHMETIC ---

/// The real indefinite, the NaN the FPU gives for a masked invalid
/// operation.
const INDEFINITE: F80 = F80 { st: REAL_INDEFINITE };

/// What an operation on two registers gives when either is a NaN or a
/// format the FPU doesn't take, with the invalid exception masked: the
/// result and whether the operation is invalid (IE). An unsupported
/// operand gives the real indefinite, a NaN goes through as `nan_result`
/// says. None when both are numbers.
fn unsupported_or_nan(a: F80, b: F80) -> Option<(F80, bool)> {
    if a.is_unsupported() || b.is_unsupported() {
        return Some((INDEFINITE, true));
    }
    a.nan_result(b)
}

/// What FPREM and FPREM1 give for ST(0) and ST(1) when they don't divide
/// one by the other, with the invalid exception masked: the result and
/// whether the operation is invalid (IE). None for a finite dividend and
/// a finite divisor other than 0, which they reduce.
fn fprem_special(st0: F80, st1: F80) -> Option<(F80, bool)> {
    if let Some(nan) = unsupported_or_nan(st0, st1) {
        return Some(nan);
    }
    if st0.is_infinite() || st1.is_zero() {
        return Some((INDEFINITE, true));
    }
    None
}

/// Finish FPREM or FPREM1 on operands it doesn't reduce: ST(0) becomes
/// `result`, IE is set if `invalid`, C1 and C2 are cleared and C0 and C3
/// keep what they had.
fn fprem_unreduced(cpu: &mut Cpu, result: F80, invalid: bool) {
    if invalid {
        cpu.set_fpu_flag(FpuFlags::IE, true);
    }
    cpu.set_fpu_flag(FpuFlags::C1 | FpuFlags::C2, false);
    cpu.fpu_set_valid(0, result);
}

pub fn fprem_internal(cpu: &mut Cpu, ieee: bool) {
    // An operand the FPU doesn't reduce: an empty register (a stack
    // underflow, SF), a NaN, an unsupported format, an infinite dividend
    // or a divisor of 0. As a Ryzen's x87 does with IE masked, ST(0)
    // becomes the result (the real indefinite but for a NaN operand, which
    // goes through), C1 and C2 are cleared and C0 and C3 keep what they
    // had. C2 clear says the reduction is complete, so a loop that repeats
    // FPREM while C2 is set (as fmod's do) ends.
    let special = if cpu.fpu_is_empty(0) || cpu.fpu_is_empty(1) {
        cpu.set_fpu_flag(FpuFlags::SF, true);
        Some((INDEFINITE, true))
    } else {
        fprem_special(cpu.fpu_get(0), cpu.fpu_get(1))
    };
    if let Some((result, invalid)) = special {
        fprem_unreduced(cpu, result, invalid);
        return;
    }

    let st0_obj = cpu.fpu_get(0);
    let st1_obj = cpu.fpu_get(1);
    // An infinite divisor: the dividend as it is, the quotient 0.
    if st1_obj.is_infinite() {
        cpu.set_fpu_flag(
            FpuFlags::C0 | FpuFlags::C1 | FpuFlags::C2 | FpuFlags::C3,
            false,
        );
        return;
    }

    let st0 = st0_obj.get_f64();
    let st1 = st1_obj.get_f64();
    // Operands outside a double's range need the reduction on the 80
    // bits (#913). Until then they give the real indefinite with IE, so
    // that the wrong result is at least flagged: a divisor below the
    // range (a denormal, or a normal number under 2^-1022) comes to 0
    // here, and a dividend above it to an infinity, where the x87 reduces
    // by the one, and part of the way for the other (C2 set).
    if st1 == 0.0 || st0.is_infinite() {
        fprem_unreduced(cpu, INDEFINITE, true);
        return;
    }

    // FPREM spec allows partial reduction if exponent difference is large.
    // However, to avoid complexity and precision issues with large quotients in manual reduction,
    // we perform a "complete" reduction immediately using the underlying f64 remainder.
    // This is compliant as long as we clear C2 (indicating completion).

    // From the magnitudes, as the FPU does: `%` is exact, and so is the
    // quotient's low bits from it; FPREM1 then rounds the quotient to
    // nearest, even on a tie. The remainder has ST(0)'s sign.
    let (a, b) = (st0.abs(), st1.abs());
    let mut rem = a % b;
    let mut q_bits = ((a % (8.0 * b) - rem) / b).round() as i64;
    if ieee && (2.0 * rem > b || (2.0 * rem == b && q_bits & 1 != 0)) {
        rem -= b;
        q_bits += 1;
    }
    let remainder = if st0.is_sign_negative() { -rem } else { rem };

    let mut res = F80::new();
    res.set_f64(remainder);
    cpu.fpu_set(0, res);

    cpu.set_fpu_flag(
        FpuFlags::C0 | FpuFlags::C1 | FpuFlags::C2 | FpuFlags::C3,
        false,
    );

    // Set C0, C3, C1 from Q2, Q1, Q0
    if (q_bits & 4) != 0 {
        cpu.set_fpu_flag(FpuFlags::C0, true);
    }
    if (q_bits & 1) != 0 {
        cpu.set_fpu_flag(FpuFlags::C1, true);
    }
    if (q_bits & 2) != 0 {
        cpu.set_fpu_flag(FpuFlags::C3, true);
    }
}

// FPREM: Partial Remainder (Rounding toward Zero)
// ST(0) = ST(0) % ST(1)
pub fn fprem(cpu: &mut Cpu) {
    fprem_internal(cpu, false);
}

// FPREM1: IEEE Partial Remainder (Rounding to Nearest)
// Difference from FPREM: Uses Round-to-Nearest for the quotient logic
pub fn fprem1(cpu: &mut Cpu) {
    fprem_internal(cpu, true);
}

// FRNDINT: Round to Integer
pub fn frndint(cpu: &mut Cpu) {
    let mut st0 = cpu.fpu_get(0);
    let val = st0.get_f64();
    let rc = (cpu.fpu_control >> 10) & 0x03;
    // Where the 80 bits hold more than the double, from them: the double
    // is rounded to nearest, and rounding it again could cross an integer.
    // And where the double is 0 or infinity, as it is for a value outside
    // its range.
    let precise = cpu.fpu_beyond_double(0) || val == 0.0 || val.is_infinite();
    if precise && st0.is_normal() && st0.get_exponent() as i32 - F80_EXP_BIAS >= 63 {
        // An integer already.
        rounded(cpu, Some(std::cmp::Ordering::Equal));
        return;
    }
    if st0.get_exponent() == 0 && st0.get_mantissa() != 0 {
        // A denormal rounds as the least normal number does.
        st0.set_exponent(1);
        st0.set_mantissa(1 << 63);
    }
    if let Some(n) = precise.then(|| st0.round_int(rc)).flatten() {
        let negative = st0.get_sign();
        let magnitude = n.unsigned_abs() as u64;
        let mut result = F80::new();
        if magnitude != 0 {
            let up = magnitude.leading_zeros();
            result.set_exponent((F80_EXP_BIAS + 63 - up as i32) as u16);
            result.set_mantissa(magnitude << up);
        }
        result.set_sign(negative);
        cpu.fpu_set(0, result);
        let (mut a, mut b) = (result, st0);
        a.set_sign(false);
        b.set_sign(false);
        rounded(cpu, a.compare(&b));
        return;
    }
    let result = match rc {
        0 => val.round_ties_even(), // Nearest
        1 => val.floor(), // Down
        2 => val.ceil(),  // Up
        3 => val.trunc(), // Toward Zero
        _ => val,
    };
    st0.set_f64(result);
    cpu.fpu_set(0, st0);
    rounded(cpu, result.abs().partial_cmp(&val.abs()));
}

/// The status of a value rounded to an integer, its magnitude ordered
/// against the value's as `order` says: an inexact result sets PE, and C1
/// says whether the magnitude went up. (None for a NaN, which is exact.)
fn rounded(cpu: &mut Cpu, order: Option<std::cmp::Ordering>) {
    use std::cmp::Ordering;
    let inexact = order.is_some_and(|o| o != Ordering::Equal);
    if inexact {
        cpu.set_fpu_flag(FpuFlags::PE, true);
    }
    cpu.set_fpu_flag(FpuFlags::C1, order == Some(Ordering::Greater));
    cpu.set_fpu_flag(FpuFlags::C2, false);
}

// FABS: Absolute Value
pub fn fabs(cpu: &mut Cpu) {
    cpu.fpu_abs();
    cpu.set_fpu_flag(FpuFlags::C1, false);
}

// FCHS: Change Sign
pub fn fchs(cpu: &mut Cpu) {
    cpu.fpu_neg();
    cpu.set_fpu_flag(FpuFlags::C1, false);
}

/// What FSCALE gives for ST(0) and ST(1), both numbers, when it doesn't
/// scale a finite number other than 0 by a finite power, with the invalid
/// exception masked: the result and whether the operation is invalid
/// (IE), as the table of FSCALE's results in Intel's manual has them. A
/// zero or an infinity stays as it is, but for 0 * 2^+infinity and
/// infinity * 2^-infinity, which are invalid; a finite number scaled by
/// an infinite power becomes the infinity or the zero of its sign. None
/// for a finite number other than 0 and a finite power, which `fscale`
/// scales.
fn fscale_special(st0: F80, st1: F80) -> Option<(F80, bool)> {
    let up = !st1.get_sign();
    if st0.is_zero() || st0.is_infinite() {
        // A zero scaled up, or an infinity scaled down, without end.
        let invalid = st1.is_infinite() && st0.is_zero() == up;
        return Some(if invalid { (INDEFINITE, true) } else { (st0, false) });
    }
    if st1.is_infinite() {
        let mut out = F80::new();
        if up {
            out.set_exponent(0x7FFF);
            out.set_mantissa(1 << 63);
        }
        out.set_sign(st0.get_sign());
        return Some((out, false));
    }
    None
}

/// FSCALE: ST(0) = ST(0) * 2^trunc(ST(1)). The exponent changes and the
/// 64 bits of the significand stay, over the 80 bits' whole range: a
/// result past it is an overflow (OE), and one below the smallest normal
/// number a denormal or a zero, rounded as the control word's RC says
/// (UE when that loses bits), as on the FPU with those exceptions masked.
pub fn fscale(cpu: &mut Cpu) {
    // C1 says whether the result was rounded up (0 on a stack underflow).
    cpu.set_fpu_flag(FpuFlags::C1, false);
    // An empty register: a stack underflow (SF), invalid, and ST(0)
    // becomes the real indefinite.
    if cpu.fpu_is_empty(0) || cpu.fpu_is_empty(1) {
        cpu.set_fpu_flag(FpuFlags::SF | FpuFlags::IE, true);
        cpu.fpu_set_valid(0, INDEFINITE);
        return;
    }
    let (st0, st1) = (cpu.fpu_get(0), cpu.fpu_get(1));
    let nan = unsupported_or_nan(st0, st1);
    // Between numbers, a denormal or pseudo-denormal operand (DE), whatever
    // the other one is, as SoftFloat's and Bochs's FSCALE have it. A zero
    // has exponent 0 too but isn't one.
    let denormal = |x: F80| x.is_denormal() && !x.is_zero();
    if nan.is_none() && (denormal(st0) || denormal(st1)) {
        cpu.set_fpu_flag(FpuFlags::DE, true);
    }
    if let Some((result, invalid)) = nan.or_else(|| fscale_special(st0, st1)) {
        if invalid {
            cpu.set_fpu_flag(FpuFlags::IE, true);
        }
        cpu.fpu_set(0, result);
        return;
    }
    // ST(1) truncated toward 0 from all 64 bits of its significand: as a
    // double, 4 - 2^-62 would round to 4 first. `round_int` gives nothing
    // for a zero (a power of 0) or from 2^63 up. A power past the 80 bits'
    // range either way gives what one just past it does.
    let power = match st1.round_int(3) {
        Some(n) => n.clamp(-70000, 70000) as i32,
        None if st1.is_denormal() => 0,
        None if st1.get_sign() => -70000,
        None => 70000,
    };
    let negative = st0.get_sign();
    let mantissa = st0.get_mantissa();
    // A denormal's significand as a normal one's, with its exponent below
    // the smallest normal one's.
    let shift = mantissa.leading_zeros();
    let exp = st0.get_exponent().max(1) as i32 - shift as i32 + power;
    let mantissa = mantissa << shift;
    let rc = (cpu.fpu_control >> 10) & 0x03;
    // Whether a result rounded as RC says goes away from zero.
    let away = |half: bool, odd: bool, rest: bool| match rc {
        0 => half && (rest || odd),
        1 => negative && (half || rest),
        2 => !negative && (half || rest),
        _ => false,
    };
    let mut out = F80::new();
    out.set_sign(negative);
    if exp >= 0x7FFF {
        // Overflow: the infinity, or the largest number toward zero.
        cpu.set_fpu_flag(FpuFlags::OE | FpuFlags::PE, true);
        let infinite = away(true, true, true);
        out.set_exponent(if infinite { 0x7FFF } else { 0x7FFE });
        out.set_mantissa(if infinite { 1 << 63 } else { u64::MAX });
        cpu.set_fpu_flag(FpuFlags::C1, infinite);
    } else if exp >= 1 {
        out.set_exponent(exp as u16);
        out.set_mantissa(mantissa);
    } else {
        // Below the normal numbers: a denormal, with the bits shifted out
        // rounded.
        let drop = (1 - exp) as u32;
        let (kept, half, rest) = if drop > 64 {
            (0, false, true)
        } else {
            let wide = (mantissa as u128) << 64 >> drop;
            let below = wide as u64;
            ((wide >> 64) as u64, below >> 63 == 1, below << 1 != 0)
        };
        let inexact = half || rest;
        let up = away(half, kept & 1 == 1, rest);
        let kept = if up { kept + 1 } else { kept };
        if inexact {
            cpu.set_fpu_flag(FpuFlags::UE | FpuFlags::PE, true);
        }
        cpu.set_fpu_flag(FpuFlags::C1, up);
        // Rounding up to 1 << 63 makes the smallest normal number.
        out.set_exponent((kept >> 63) as u16);
        out.set_mantissa(kept);
    }
    cpu.fpu_set(0, out);
}

// FSQRT: Square Root
// ST(0) = sqrt(ST(0))
pub fn fsqrt(cpu: &mut Cpu) {
    let mut st0 = cpu.fpu_get(0);
    let val = st0.get_f64();

    // x87 handles -0.0 by returning -0.0
    if st0.is_zero() {
        // Result is already zero, just preserve the sign (usually +0.0 or -0.0)
        cpu.fpu_set(0, st0);
        cpu.set_fpu_flag(FpuFlags::C1, false);
        return;
    }

    if !st0.get_sign() {
        // Case: Positive number
        st0.set_f64(val.sqrt());
        cpu.fpu_set(0, st0);
        cpu.set_fpu_flag(FpuFlags::C1, false); // No rounding-up occurred (simplified)
    } else {
        // Case: Negative number (Invalid Operation)
        cpu.set_fpu_flag(FpuFlags::IE, true); // Set Invalid Operation bit

        // Return "Real Indefinite" (The special NaN for FPU errors)
        st0.set_real_indefinite();
        cpu.fpu_set(0, st0);
    }
}

// FXTRACT: Extract Exponent and Significand
// Separates ST(0) into exponent and significand.
// ST(0) becomes Exponent (unbiased), Push Significand.
pub fn fxtract(cpu: &mut Cpu) {
    let val = cpu.fpu_get(0);

    // A zero: the exponent -infinity (ZE), the zero as it was. An
    // infinity: the exponent +infinity, the infinity. A NaN: both it.
    if val.is_zero() || val.is_infinite() || val.is_nan() {
        let mut exponent = val;
        if val.is_zero() {
            exponent.set_f64(f64::NEG_INFINITY);
            cpu.set_fpu_flag(FpuFlags::ZE, true);
        } else if val.is_infinite() {
            exponent.set_f64(f64::INFINITY);
        }
        cpu.fpu_set(0, exponent);
        cpu.fpu_push(val);
        return;
    }

    let exp = (val.get_exponent() as i32) - 16383;
    let mut sig = val;
    sig.set_exponent(16383); // Normalize significand to 1.xx

    // ST(0) becomes Exponent
    let mut f_exp = F80::new();
    f_exp.set_f64(exp as f64);
    cpu.fpu_set(0, f_exp);

    // Push Significand (New ST(0))
    cpu.fpu_push(sig);
}

/// A register's finite number other than 0 for `extended`'s functions, a
/// denormal's with its top bit set. None for the others.
fn ext_of(value: F80) -> Option<Ext> {
    let mant = value.get() as u64;
    if value.is_zero() || value.get_exponent() == 0x7FFF || value.is_unsupported() {
        return None;
    }
    let shift = mant.leading_zeros();
    Some(Ext {
        neg: value.is_negative(),
        exp: value.get_exponent().max(1) as i32 - F80_EXP_BIAS - shift as i32,
        mant: mant << shift,
    })
}

/// ST(i) for `extended`'s functions if it is a normal number, which needs
/// none of the instructions' special cases. An empty register reads as a
/// NaN here (`Cpu::fpu_get`), so it gives None too.
#[inline]
fn normal_st(cpu: &Cpu, i: usize) -> Option<Ext> {
    let bits = cpu.fpu_get(i).get();
    let (top, mant) = ((bits >> 64) as u16, bits as u64);
    let exp = (top & 0x7FFF) as i32;
    (exp != 0 && exp != 0x7FFF && mant >> 63 != 0).then_some(Ext {
        neg: top >> 15 != 0,
        exp: exp - F80_EXP_BIAS,
        mant,
    })
}

/// A register with the sign `neg`: an infinity or a zero.
fn signed(neg: bool, magnitude: u128) -> F80 {
    let mut value = F80::new();
    value.set((neg as u128) << 79 | magnitude);
    value
}

/// The infinity's 80 bits without its sign.
const INFINITY: u128 = 0x7FFF_8000_0000_0000_0000;

/// A result of `extended`'s functions as a register, with its flags. PE is
/// set for an exact one too, as a Ryzen's transcendental instructions do
/// (tests/cpu/data/x87-transcendental.txt).
#[inline]
fn transcendental(cpu: &mut Cpu, result: Rounded) -> F80 {
    let mut flags = FpuFlags::PE;
    if result.overflow {
        flags |= FpuFlags::OE;
    }
    if result.underflow {
        flags |= FpuFlags::UE;
    }
    if result.up {
        flags |= FpuFlags::C1;
    }
    cpu.set_fpu_flags(cpu.get_fpu_flags().difference(FpuFlags::C1) | flags);
    F80 { st: (result.top as u128) << 64 | result.mant as u128 }
}

/// The `count` operands of a transcendental instruction, ST(0) and ST(1),
/// with C1 cleared. The error is the result for an operand that isn't a
/// number: an empty register (a stack underflow), an unsupported format or
/// a NaN.
fn operands(cpu: &mut Cpu, count: usize) -> Result<(F80, F80), F80> {
    cpu.set_fpu_flag(FpuFlags::C1, false);
    if (0..count).any(|i| cpu.fpu_is_empty(i)) {
        cpu.set_fpu_flag(FpuFlags::SF | FpuFlags::IE, true);
        return Err(INDEFINITE);
    }
    let x = cpu.fpu_get(0);
    let y = if count > 1 { cpu.fpu_get(1) } else { x };
    if let Some((result, invalid)) = unsupported_or_nan(x, y) {
        if invalid {
            cpu.set_fpu_flag(FpuFlags::IE, true);
        }
        return Err(result);
    }
    Ok((x, y))
}

/// DE for a denormal operand, which an invalid operation and a division
/// by zero don't set.
fn denormal_operand(cpu: &mut Cpu, values: [F80; 2]) {
    if values.iter().any(|v| v.is_denormal() && !v.is_zero()) {
        cpu.set_fpu_flag(FpuFlags::DE, true);
    }
}

/// An invalid operation with IE masked.
fn invalid(cpu: &mut Cpu) -> F80 {
    cpu.set_fpu_flag(FpuFlags::IE, true);
    INDEFINITE
}

/// The control word's rounding field.
fn rounding(cpu: &Cpu) -> u16 {
    cpu.fpu_control >> 10 & 3
}

// F2XM1: 2^x - 1
/// To the register's 64 bits (`extended::exp2m1`). Outside the
/// instruction's range, -1 to 1, Intel's manual leaves the result
/// undefined, and a Ryzen gives the operand.
pub fn f2xm1(cpu: &mut Cpu) {
    if let Some(x) = normal_st(cpu, 0)
        && let Some(result) = extended::exp2m1(x, rounding(cpu))
    {
        let value = transcendental(cpu, result);
        cpu.fpu_set_valid(0, value);
        return;
    }
    let value = match operands(cpu, 1) {
        Err(result) => result,
        Ok((x, _)) => {
            denormal_operand(cpu, [x, x]);
            let rc = rounding(cpu);
            match ext_of(x) {
                // A zero and +infinity stay, and -infinity gives -1.
                None if x.is_infinite() && x.is_negative() => {
                    let mut value = F80::new();
                    value.set_f64(-1.0);
                    value
                }
                None => x,
                Some(e) => match extended::exp2m1(e, rc) {
                    Some(result) => transcendental(cpu, result),
                    None => {
                        cpu.set_fpu_flag(FpuFlags::PE, true);
                        x
                    }
                },
            }
        }
    };
    cpu.fpu_set_valid(0, value);
}

// FYL2X: y * log2(x)
// ST(1) = ST(1) * log2(ST(0)); Pop ST(0)
/// To the register's 64 bits (`extended::ylog2x`). x < 0, 0 * infinity and
/// infinity * 0 are invalid, the real indefinite with IE. x = ±0 is the
/// infinity of y's other sign, with ZE for a finite y.
pub fn fyl2x(cpu: &mut Cpu) {
    if let (Some(x), Some(y)) = (normal_st(cpu, 0), normal_st(cpu, 1))
        && !x.neg
        && let Some(result) = extended::ylog2x(x, y, rounding(cpu))
    {
        let value = transcendental(cpu, result);
        cpu.fpu_set_valid(1, value);
        cpu.fpu_drop();
        return;
    }
    let value = match operands(cpu, 2) {
        Err(result) => result,
        Ok((x, y)) => fyl2x_numbers(cpu, x, y),
    };
    cpu.fpu_set_valid(1, value);
    cpu.fpu_pop();
}

fn fyl2x_numbers(cpu: &mut Cpu, x: F80, y: F80) -> F80 {
    let y_neg = y.is_negative();
    if x.is_zero() {
        if y.is_zero() {
            return invalid(cpu);
        }
        if !y.is_infinite() {
            cpu.set_fpu_flag(FpuFlags::ZE, true);
        }
        return signed(!y_neg, INFINITY);
    }
    if x.is_negative() {
        return invalid(cpu);
    }
    // log2(x)'s sign, or None where it is 0.
    let ex = ext_of(x);
    let log_neg = match ex {
        None => Some(false),
        Some(e) if e.exp == 0 && e.mant == 1 << 63 => None,
        Some(e) => Some(e.exp < 0),
    };
    if (x.is_infinite() && y.is_zero()) || (log_neg.is_none() && y.is_infinite()) {
        return invalid(cpu);
    }
    denormal_operand(cpu, [x, y]);
    let neg = y_neg != log_neg.unwrap_or(false);
    if x.is_infinite() || y.is_infinite() {
        return signed(neg, INFINITY);
    }
    if log_neg.is_none() {
        return signed(neg, 0);
    }
    let rc = rounding(cpu);
    match (ex, ext_of(y)) {
        (Some(x), Some(y)) => match extended::ylog2x(x, y, rc) {
            Some(result) => transcendental(cpu, result),
            None => signed(neg, 0),
        },
        _ => signed(neg, 0),
    }
}

// FYL2XP1: y * log2(x + 1)
/// To the register's 64 bits (`extended::ylog2xp1`), also for an x above
/// the instruction's range, |x| < 1 - sqrt(2) / 2, outside which Intel's
/// manual leaves the result undefined. A Ryzen gives an x of -1 and less
/// back, unless y is a zero, an infinity or a NaN.
pub fn fyl2xp1(cpu: &mut Cpu) {
    if let (Some(x), Some(y)) = (normal_st(cpu, 0), normal_st(cpu, 1))
        && let Some(result) = extended::ylog2xp1(x, y, rounding(cpu))
    {
        let value = transcendental(cpu, result);
        cpu.fpu_set_valid(1, value);
        cpu.fpu_drop();
        return;
    }
    let value = match operands(cpu, 2) {
        Err(result) => result,
        Ok((x, y)) => fyl2xp1_numbers(cpu, x, y),
    };
    cpu.fpu_set_valid(1, value);
    cpu.fpu_pop();
}

fn fyl2xp1_numbers(cpu: &mut Cpu, x: F80, y: F80) -> F80 {
    if (x.is_infinite() && (x.is_negative() || y.is_zero())) || (x.is_zero() && y.is_infinite()) {
        return invalid(cpu);
    }
    denormal_operand(cpu, [x, y]);
    // The logarithm has x's sign.
    let neg = x.is_negative() != y.is_negative();
    if x.is_infinite() || y.is_infinite() {
        return signed(neg, INFINITY);
    }
    let (Some(ex), Some(ey)) = (ext_of(x), ext_of(y)) else {
        return signed(neg, 0);
    };
    let rc = rounding(cpu);
    match extended::ylog2xp1(ex, ey, rc) {
        Some(result) => transcendental(cpu, result),
        None => {
            cpu.set_fpu_flag(FpuFlags::PE, true);
            x
        }
    }
}
