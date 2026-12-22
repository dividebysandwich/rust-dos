//! FPU instructions as operations: the forms programs run all the time
//! (Quake's inner loops are little else), on the registers' doubles
//! (`f80::FpuRegs`) as their handlers have them. Sums and differences,
//! which the handlers compute on the 80 bits, call the handlers' own code,
//! except in fast mode (`Cpu::fpu_fast`), where they are the doubles' too.
//! Every instruction starts with a `FpuGuard`, which leaves the rare cases
//! (no coprocessor, an empty register) to the handler. Double stores,
//! word and dword integer conversions and compares also leave a register
//! whose 80 bits hold more than its double to the handler
//! (`FBailPrecise`); a single store rounds those 80 bits through the
//! handlers' code and goes on (`Uop::FToSingle`), as games that round
//! down store singles all the time. Compares leave a NaN and a format the
//! FPU doesn't take to the handler too, which sets IE for them. FILD of a
//! qword pushes its exact 80 bits and FISTP of a qword converts them
//! (`Uop::FToInt64`), so the 8-byte copies MSVC makes with the pair stay
//! in translated code.

use iced_x86::{Code, Instruction, OpKind, Register};

use super::translate::mem;
use super::uop::*;
use crate::instructions::fpu::arithmetic::{ADD_VALUE, SUB_VALUE, SUBR_VALUE, get_pop_dst_index};
use crate::instructions::fpu::{comparison, data};

/// ST(i)'s number, for register operand `op`.
fn st(instr: &Instruction, op: u32) -> Option<u8> {
    let reg = instr.op_register(op);
    (Register::ST0..=Register::ST7).contains(&reg).then(|| (reg.number() - Register::ST0.number()) as u8)
}

/// The numbers of the two registers of an instruction on ST(0) and ST(i).
fn st_pair(instr: &Instruction) -> Option<(u8, u8)> {
    Some((st(instr, 0)?, st(instr, 1)?))
}

/// ST(dst) = ST(a) + ST(b), or - with `sub`, on the doubles (fast mode's
/// `arithmetic::addsub_st`).
fn fast_addsub_st(u: &mut Vec<Uop>, dst: u8, a: u8, b: u8, sub: bool) {
    u.push(Uop::FpuGuard { valid: 1 << a | 1 << b });
    u.push(Uop::FGet { x: X0, i: a });
    u.push(Uop::FGet { x: X1, i: b });
    u.push(Uop::FAdd { a: X0, b: X1, sub });
    u.push(Uop::FSet { i: dst, x: X0, canon: true });
}

/// ST(0) and the value in X0 as `kind` says, on the doubles (fast mode's
/// `arithmetic::addsub_value`).
fn fast_addsub_value(u: &mut Vec<Uop>, kind: u32) {
    u.push(Uop::FGet { x: X1, i: 0 });
    let (a, b, sub) = match kind {
        ADD_VALUE => (X1, X0, false),
        SUB_VALUE => (X1, X0, true),
        _ => (X0, X1, true),
    };
    u.push(Uop::FAdd { a, b, sub });
    u.push(Uop::FSet { i: 0, x: a, canon: true });
}

/// The operations of FPU instruction `instr`, or false if its handler
/// runs it. `fast`: for fast mode's arithmetic (`Cpu::fpu_fast`).
pub fn translate(instr: &Instruction, fast: bool, u: &mut Vec<Uop>) -> bool {
    use Code::*;
    let guard = |u: &mut Vec<Uop>, valid: u8| u.push(Uop::FpuGuard { valid });
    // Rounding the registers' doubles would round twice where their 80
    // bits hold more: the handler then has the instruction.
    let precise = |u: &mut Vec<Uop>, regs: u8, when: Precise| u.push(Uop::FBailPrecise { regs, when });
    // A single in memory, into X0.
    let single = |u: &mut Vec<Uop>| -> bool {
        if mem(instr, T1, 4, false, u).is_none() {
            return false;
        }
        u.push(Uop::Load { dst: T0, m: T1, size: 4 });
        u.push(Uop::FFromT { x: X0, t: T0, kind: FKind::Single });
        true
    };
    // A word or dword integer in memory, into X0.
    let int = |u: &mut Vec<Uop>| -> bool {
        let size = if instr.memory_size() == iced_x86::MemorySize::Int16 { 2 } else { 4 };
        if mem(instr, T1, size, false, u).is_none() {
            return false;
        }
        u.push(Uop::Load { dst: T0, m: T1, size });
        if size == 2 {
            u.push(Uop::Extend { t: T0, from: 2, signed: true });
        }
        u.push(Uop::FFromT { x: X0, t: T0, kind: FKind::Int });
        true
    };
    // A qword in memory, its handle into T1, where it is plain RAM (else
    // the handler runs the instruction, which checks the operand as a
    // whole as well).
    let qword = |u: &mut Vec<Uop>| -> bool {
        if mem(instr, T1, 8, false, u).is_none() {
            return false;
        }
        u.push(Uop::BailUnlessRam { t: T1 });
        true
    };
    // A double in memory, into X0 (`qword`). (`canon` as the handler
    // makes the operand: multiplications and divisions do.)
    let double = |u: &mut Vec<Uop>, canon: bool| -> bool {
        if !qword(u) {
            return false;
        }
        u.push(Uop::FLoad64 { x: X0, m: T1, canon });
        true
    };
    match instr.code() {
        Fld_m80fp => {
            guard(u, 0);
            if mem(instr, T1, 10, false, u).is_none() {
                return false;
            }
            u.push(Uop::BailUnlessRam { t: T1 });
            u.push(Uop::FLoad80 { m: T1 });
        }
        Fchs => {
            guard(u, 0);
            u.push(Uop::FChs);
        }
        Fstp_m80fp => {
            guard(u, 1);
            if mem(instr, T1, 10, true, u).is_none() {
                return false;
            }
            u.push(Uop::BailUnlessRam { t: T1 });
            for part in 0..3 {
                u.push(Uop::FToX80 { t: T0, part });
                if part != 0 {
                    u.push(Uop::AddConst { t: T1, v: 4, size: 4 });
                }
                u.push(Uop::Store { m: T1, src: T0, size: if part == 2 { 2 } else { 4 } });
            }
            u.push(Uop::FPop { n: 1 });
        }
        Fld_m64fp => {
            guard(u, 0);
            if !double(u, false) {
                return false;
            }
            u.push(Uop::FPush { x: X0, canon: true });
        }
        Fst_m64fp | Fstp_m64fp => {
            guard(u, 1);
            precise(u, 1, Precise::Directed);
            if mem(instr, T1, 8, true, u).is_none() {
                return false;
            }
            u.push(Uop::BailUnlessRam { t: T1 });
            u.push(Uop::FGet { x: X0, i: 0 });
            if instr.code() == Fstp_m64fp {
                u.push(Uop::FPop { n: 1 });
            }
            // As the handler writes it: the low dword, then the high one.
            u.push(Uop::FToHalf { t: T0, x: X0, high: false });
            u.push(Uop::Store { m: T1, src: T0, size: 4 });
            u.push(Uop::FToHalf { t: T0, x: X0, high: true });
            u.push(Uop::AddConst { t: T1, v: 4, size: 4 });
            u.push(Uop::Store { m: T1, src: T0, size: 4 });
        }
        Fmul_m64fp => {
            guard(u, 1);
            if !double(u, true) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            u.push(Uop::FMul { a: X1, b: X0 });
            u.push(Uop::FSet { i: 0, x: X1, canon: true });
        }
        Fdiv_m64fp | Fdivr_m64fp => {
            let reversed = instr.code() == Fdivr_m64fp;
            guard(u, 1);
            if !double(u, true) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            let (num, den) = if reversed { (X0, X1) } else { (X1, X0) };
            u.push(Uop::FDiv { i: 0, num, den });
        }
        Fadd_m64fp | Fsub_m64fp | Fsubr_m64fp => {
            let kind = match instr.code() {
                Fadd_m64fp => ADD_VALUE,
                Fsub_m64fp => SUB_VALUE,
                _ => SUBR_VALUE,
            };
            guard(u, fast as u8);
            if !double(u, fast) {
                return false;
            }
            if fast {
                fast_addsub_value(u, kind);
            } else {
                u.push(Uop::FAddValue { kind, x: X0 });
            }
        }
        Fcom_m64fp | Fcomp_m64fp => {
            guard(u, 1);
            if !double(u, false) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            precise(u, 1, Precise::Compare(X1, X0));
            u.push(Uop::FCom { a: X1, b: X0 });
            if instr.code() == Fcomp_m64fp {
                u.push(Uop::FPop { n: 1 });
            }
        }
        Fimul_m16int | Fimul_m32int => {
            guard(u, 1);
            if !int(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            u.push(Uop::FMul { a: X1, b: X0 });
            u.push(Uop::FSet { i: 0, x: X1, canon: true });
        }
        Fidiv_m16int | Fidiv_m32int | Fidivr_m16int | Fidivr_m32int => {
            let reversed = matches!(instr.code(), Fidivr_m16int | Fidivr_m32int);
            guard(u, 1);
            if !int(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            let (num, den) = if reversed { (X0, X1) } else { (X1, X0) };
            u.push(Uop::FDiv { i: 0, num, den });
        }
        // The handler takes the root of the double, so a register holding
        // more than its double needs no `FBailPrecise`.
        Fsqrt => {
            guard(u, 1);
            u.push(Uop::FSqrt);
        }
        // The handler rounds by the control word's mode, from the 80 bits
        // where they hold more than the double.
        Frndint => {
            guard(u, 1);
            u.push(Uop::FRndint);
        }
        Fabs => {
            guard(u, 1);
            u.push(Uop::FAbs);
        }
        // The handlers take the double of the 80 bits themselves, and set C2
        // for an operand out of range.
        Fsin | Fcos | Fptan | Fsincos => {
            let op = match instr.code() {
                Fsin => FTrigOp::Sin,
                Fcos => FTrigOp::Cos,
                Fptan => FTrigOp::Tan,
                _ => FTrigOp::SinCos,
            };
            guard(u, 1);
            u.push(Uop::FTrig { op });
        }
        // The handler takes the doubles of the 80 bits, and sees to a NaN,
        // a zero and a negative x, and an infinity times 0.
        Fyl2x => {
            guard(u, 0b11);
            u.push(Uop::FYl2x);
        }
        // The handlers take the registers' values themselves: F2XM1 and
        // FPATAN their doubles, FSCALE all 80 bits and its special values.
        F2xm1 | Fscale | Fpatan => {
            let (op, valid) = match instr.code() {
                F2xm1 => (FHandlerOp::F2xm1, 1),
                Fscale => (FHandlerOp::Fscale, 0b11),
                _ => (FHandlerOp::Fpatan, 0b11),
            };
            guard(u, valid);
            u.push(Uop::FHandler { op });
        }
        // The handlers push the constants' 80 bits, which hold more than
        // their doubles.
        Fldpi | Fldl2e | Fldl2t | Fldlg2 | Fldln2 => {
            let c = match instr.code() {
                Fldpi => FConst::Pi,
                Fldl2e => FConst::L2e,
                Fldl2t => FConst::L2t,
                Fldlg2 => FConst::Lg2,
                _ => FConst::Ln2,
            };
            guard(u, 0);
            u.push(Uop::FLoadConst { c });
        }
        // (The integer comes to the same 80 bits as the double of it.)
        Fiadd_m16int | Fiadd_m32int | Fisub_m16int | Fisub_m32int | Fisubr_m16int | Fisubr_m32int => {
            let kind = match instr.code() {
                Fiadd_m16int | Fiadd_m32int => ADD_VALUE,
                Fisub_m16int | Fisub_m32int => SUB_VALUE,
                _ => SUBR_VALUE,
            };
            guard(u, fast as u8);
            if !int(u) {
                return false;
            }
            if fast {
                fast_addsub_value(u, kind);
            } else {
                u.push(Uop::FAddValue { kind, x: X0 });
            }
        }
        Fld_m32fp => {
            guard(u, 0);
            if !single(u) {
                return false;
            }
            u.push(Uop::FPush { x: X0, canon: false });
        }
        Fld_sti => {
            let Some(i) = st(instr, 0) else { return false };
            guard(u, 1 << i);
            u.push(Uop::FCopy { dst: None, src: i });
        }
        Fld1 | Fldz => {
            guard(u, 0);
            u.push(Uop::Const { t: T0, v: (instr.code() == Fld1) as u32 });
            u.push(Uop::FFromT { x: X0, t: T0, kind: FKind::Int });
            u.push(Uop::FPush { x: X0, canon: false });
        }
        Fild_m16int | Fild_m32int => {
            let size = if instr.code() == Fild_m16int { 2 } else { 4 };
            guard(u, 0);
            if mem(instr, T1, size, false, u).is_none() {
                return false;
            }
            u.push(Uop::Load { dst: T0, m: T1, size });
            if size == 2 {
                u.push(Uop::Extend { t: T0, from: 2, signed: true });
            }
            u.push(Uop::FFromT { x: X0, t: T0, kind: FKind::Int });
            u.push(Uop::FPush { x: X0, canon: false });
        }
        Fst_m32fp | Fstp_m32fp => {
            guard(u, 1);
            if mem(instr, T1, 4, true, u).is_none() {
                return false;
            }
            u.push(Uop::FGet { x: X0, i: 0 });
            u.push(Uop::FToSingle { t: T0, x: X0 });
            if instr.code() == Fstp_m32fp {
                u.push(Uop::FPop { n: 1 });
            }
            u.push(Uop::Store { m: T1, src: T0, size: 4 });
        }
        Fild_m64int => {
            guard(u, 0);
            if !qword(u) {
                return false;
            }
            u.push(Uop::FPushInt64 { m: T1 });
        }
        Fist_m16int | Fist_m32int | Fistp_m16int | Fistp_m32int => {
            let size = if matches!(instr.code(), Fist_m16int | Fistp_m16int) { 2 } else { 4 };
            guard(u, 1);
            if mem(instr, T1, size, true, u).is_none() {
                return false;
            }
            u.push(Uop::FGet { x: X0, i: 0 });
            precise(u, 1, Precise::Int(X0));
            u.push(Uop::FToInt { t: T0, x: X0, size });
            if matches!(instr.code(), Fistp_m16int | Fistp_m32int) {
                u.push(Uop::FPop { n: 1 });
            }
            u.push(Uop::Store { m: T1, src: T0, size });
        }
        Fistp_m64int => {
            guard(u, 1);
            if mem(instr, T1, 8, true, u).is_none() {
                return false;
            }
            // A card's memory too: programs copy pictures into surfaces
            // with FILD and FISTP of qwords (MageSlayer).
            u.push(Uop::BailAcrossPages { t: T1 });
            u.push(Uop::FGet { x: X0, i: 0 });
            // (From the 80 bits where they hold more than the double.)
            u.push(Uop::FToInt64 { lo: T0, hi: T2, x: X0 });
            u.push(Uop::FPop { n: 1 });
            // As the handler writes it: the low dword, then the high one.
            u.push(Uop::Store { m: T1, src: T0, size: 4 });
            u.push(Uop::AddConst { t: T1, v: 4, size: 8 });
            u.push(Uop::Store { m: T1, src: T2, size: 4 });
        }
        // FWAIT: #NM where CR0's MP and TS are set, which the guard leaves
        // to the handler.
        Wait => guard(u, 0),
        Fst_sti | Fstp_sti | Fstpnce_sti | Fstp_sti_DFD0 | Fstp_sti_DFD8 => {
            if instr.op0_kind() != OpKind::Register {
                return false;
            }
            let Some(i) = st(instr, 0) else { return false };
            guard(u, 1);
            if i != 0 {
                u.push(Uop::FCopy { dst: Some(i), src: 0 });
            }
            if instr.code() != Fst_sti {
                u.push(Uop::FPop { n: 1 });
            }
        }
        Fxch_st0_sti | Fxch_st0_sti_DDC8 | Fxch_st0_sti_DFC8 => {
            let i = data::fxch_index(instr) as u8;
            if i == 0 {
                // (The handler does nothing, not even clear C1.)
                guard(u, 0);
            } else {
                guard(u, 1 | 1 << i);
                u.push(Uop::FXch { i, fast });
            }
        }
        Fmul_m32fp => {
            guard(u, 1);
            if !single(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            u.push(Uop::FMul { a: X1, b: X0 });
            u.push(Uop::FSet { i: 0, x: X1, canon: true });
        }
        Fmul_st0_sti | Fmul_sti_st0 | Fmulp_sti_st0 => {
            let pop = instr.code() == Fmulp_sti_st0;
            let Some((dst, src)) = (if pop { Some((get_pop_dst_index(instr) as u8, 0)) } else { st_pair(instr) }) else {
                return false;
            };
            guard(u, 1 << dst | 1 << src);
            u.push(Uop::FGet { x: X0, i: dst });
            u.push(Uop::FGet { x: X1, i: src });
            u.push(Uop::FMul { a: X0, b: X1 });
            u.push(Uop::FSet { i: dst, x: X0, canon: true });
            if pop {
                u.push(Uop::FPop { n: 1 });
            }
        }
        Fdiv_m32fp | Fdivr_m32fp => {
            let reversed = instr.code() == Fdivr_m32fp;
            guard(u, 1);
            if !single(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            let (num, den) = if reversed { (X0, X1) } else { (X1, X0) };
            u.push(Uop::FDiv { i: 0, num, den });
        }
        Fdiv_st0_sti | Fdiv_sti_st0 | Fdivr_st0_sti | Fdivr_sti_st0 | Fdivp_sti_st0 | Fdivrp_sti_st0 => {
            let pop = matches!(instr.code(), Fdivp_sti_st0 | Fdivrp_sti_st0);
            let reversed = matches!(instr.code(), Fdivr_st0_sti | Fdivr_sti_st0 | Fdivrp_sti_st0);
            let Some((dst, src)) = (if pop { Some((get_pop_dst_index(instr) as u8, 0)) } else { st_pair(instr) }) else {
                return false;
            };
            guard(u, 1 << dst | 1 << src);
            u.push(Uop::FGet { x: X0, i: dst });
            u.push(Uop::FGet { x: X1, i: src });
            let (num, den) = if reversed { (X1, X0) } else { (X0, X1) };
            u.push(Uop::FDiv { i: dst, num, den });
            if pop {
                u.push(Uop::FPop { n: 1 });
            }
        }
        Fadd_m32fp | Fsub_m32fp | Fsubr_m32fp => {
            let kind = match instr.code() {
                Fadd_m32fp => ADD_VALUE,
                Fsub_m32fp => SUB_VALUE,
                _ => SUBR_VALUE,
            };
            guard(u, fast as u8);
            if !single(u) {
                return false;
            }
            if fast {
                fast_addsub_value(u, kind);
            } else {
                u.push(Uop::FAddValue { kind, x: X0 });
            }
        }
        Fadd_st0_sti | Fadd_sti_st0 | Fsub_st0_sti | Fsub_sti_st0 => {
            let Some((dst, src)) = st_pair(instr) else { return false };
            let sub = !matches!(instr.code(), Fadd_st0_sti | Fadd_sti_st0);
            if fast {
                fast_addsub_st(u, dst, dst, src, sub);
            } else {
                guard(u, 0);
                u.push(Uop::FAddSt { dst, a: dst, b: src, sub });
            }
        }
        Fsubr_st0_sti | Fsubr_sti_st0 => {
            let Some((dst, src)) = st_pair(instr) else { return false };
            if fast {
                fast_addsub_st(u, dst, src, dst, true);
            } else {
                guard(u, 0);
                u.push(Uop::FAddSt { dst, a: src, b: dst, sub: true });
            }
        }
        Faddp_sti_st0 | Fsubp_sti_st0 | Fsubrp_sti_st0 => {
            // (FADDP reads its register as FSUBP's and FSUBRP's handlers do.)
            let i = get_pop_dst_index(instr) as u8;
            let (a, b) = if instr.code() == Fsubrp_sti_st0 { (0, i) } else { (i, 0) };
            let sub = instr.code() != Faddp_sti_st0;
            if fast {
                fast_addsub_st(u, i, a, b, sub);
            } else {
                guard(u, 0);
                u.push(Uop::FAddSt { dst: i, a, b, sub });
            }
            u.push(Uop::FPop { n: 1 });
        }
        Fcom_m32fp | Fcomp_m32fp => {
            guard(u, 1);
            if !single(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            precise(u, 1, Precise::Compare(X1, X0));
            u.push(Uop::FCom { a: X1, b: X0 });
            if instr.code() == Fcomp_m32fp {
                u.push(Uop::FPop { n: 1 });
            }
        }
        // A word or dword is a double, as a single is: where ST(0) holds
        // more than its double, the doubles compare as the handler's 80
        // bits do unless they are equal or unordered (`Precise::Compare`).
        Ficom_m16int | Ficom_m32int | Ficomp_m16int | Ficomp_m32int => {
            guard(u, 1);
            if !int(u) {
                return false;
            }
            u.push(Uop::FGet { x: X1, i: 0 });
            precise(u, 1, Precise::Compare(X1, X0));
            u.push(Uop::FCom { a: X1, b: X0 });
            if matches!(instr.code(), Ficomp_m16int | Ficomp_m32int) {
                u.push(Uop::FPop { n: 1 });
            }
        }
        Fcom_st0_sti | Fcom_st0_sti_DCD0 | Fcomp_st0_sti | Fcomp_st0_sti_DCD8 | Fcomp_st0_sti_DED0 | Fcompp
        | Fucom_st0_sti | Fucomp_st0_sti | Fucompp => {
            let Some((lhs, rhs, pops)) = comparison::fcom_registers(instr) else { return false };
            guard(u, 1 << lhs | 1 << rhs);
            u.push(Uop::FGet { x: X0, i: lhs as u8 });
            u.push(Uop::FGet { x: X1, i: rhs as u8 });
            precise(u, 1 << lhs | 1 << rhs, Precise::Compare(X0, X1));
            u.push(Uop::FCom { a: X0, b: X1 });
            if pops > 0 {
                u.push(Uop::FPop { n: pops });
            }
        }
        Fnstsw_AX => {
            guard(u, 0);
            u.push(Uop::FStatus { t: T0 });
            u.push(Uop::Set { r: Gpr::word(0), t: T0 });
        }
        Fldcw_m2byte => {
            guard(u, 0);
            if mem(instr, T1, 2, false, u).is_none() {
                return false;
            }
            u.push(Uop::Load { dst: T0, m: T1, size: 2 });
            u.push(Uop::FSetControl { t: T0 });
        }
        Fnstcw_m2byte => {
            guard(u, 0);
            if mem(instr, T1, 2, true, u).is_none() {
                return false;
            }
            u.push(Uop::FGetControl { t: T0 });
            u.push(Uop::Store { m: T1, src: T0, size: 2 });
        }
        _ => return false,
    }
    true
}
