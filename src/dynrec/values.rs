//! Which host registers hold the doubles of FPU registers within a block
//! (`Values`), so that an instruction takes a value from there instead of
//! loading what an earlier one stored.
//!
//! Every value is still stored in the `Cpu` where it is made: nothing has
//! to be written back at a fault, a handler's call or an exit. What a host
//! register holds here is always the double the `Cpu` has for the same
//! ST(i) (`f80::FpuRegs`), whether or not its 80 bits hold more. Calls into
//! Rust keep ARM64's host registers. On x86-64 they lose them, and the code
//! loads them again after one (`x64::Gen::load_values`).
//!
//! A mistake here gives a program wrong results without a crash. After a
//! change to this file, or to the FPU operations of a64.rs or x64.rs, run
//! the long version of the random test once on each host whose code changed:
//! "Testing" in docs/dynrec.md has the command.

use super::uop::{Uop, Vr, X};

/// The host registers for it: D8 to D15 on ARM64, which calls keep, and
/// XMM6 to XMM14 on x86-64.
const FIRST: u8 = if cfg!(target_arch = "aarch64") { 8 } else { 6 };
const LAST: u8 = if cfg!(target_arch = "aarch64") { 15 } else { 14 };

/// The host registers that hold ST(i)'s doubles and the operations' `X`s.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Values {
    /// Per ST(i), its host register, or 0.
    st: [u8; 8],
    /// Per `X`, its host register, or 0 until an operation of the
    /// instruction gives it a value.
    x: [u8; 2],
    /// The ST(i) and the `X`s (bit i) whose value is a single.
    st_single: u8,
    x_single: u8,
}

impl Values {
    /// The host register with ST(i)'s double.
    pub fn st(&self, i: u8) -> Option<u8> {
        let host = self.st[i as usize];
        (host != 0).then_some(host)
    }

    /// The host register of `x`, which an operation gave a value.
    pub fn x(&self, x: X) -> X {
        let host = self.x[x.0 as usize];
        // (It would name D0 or XMM0.)
        assert_ne!(host, 0, "{x:?} has no value");
        X(host)
    }

    /// Whether `x` holds a single's value.
    pub fn single(&self, x: X) -> bool {
        self.x_single >> x.0 & 1 != 0
    }

    /// A new instruction: the `X`s hold nothing.
    pub fn next_instruction(&mut self) {
        self.x = [0; 2];
        self.x_single = 0;
    }

    /// Forget all ST(i).
    pub fn forget(&mut self) {
        self.st = [0; 8];
        self.st_single = 0;
    }

    /// Keep only the ST(i) with bit i set in `live`.
    pub fn keep(&mut self, live: u8) {
        for i in (0..8).filter(|i| live >> i & 1 == 0) {
            self.st[i] = 0;
        }
        self.st_single &= live;
    }

    /// A host register that holds nothing now. Where all are taken, the
    /// deepest ST(i) that no `X` shares is forgotten.
    pub fn free(&mut self) -> u8 {
        loop {
            let taken = |h: &u8| self.st.contains(h) || self.x.contains(h);
            if let Some(h) = (FIRST..=LAST).find(|h| !taken(h)) {
                return h;
            }
            let i = (0..8)
                .rev()
                .find(|&i| self.st[i] != 0 && !self.x.contains(&self.st[i]));
            // (The two `X`s take at most two of the registers.)
            let host = self.st[i.expect("an ST(i) of its own")];
            for i in 0..8 {
                if self.st[i] == host {
                    self.st[i] = 0;
                    self.st_single &= !(1 << i);
                }
            }
        }
    }

    /// `x` is in host register `host` now, a single's value or not.
    pub fn set_x(&mut self, x: X, host: u8, single: bool) {
        self.x[x.0 as usize] = host;
        self.x_single = self.x_single & !(1 << x.0) | (single as u8) << x.0;
    }

    /// `x` = ST(i), which is in a host register: the same one.
    pub fn x_from_st(&mut self, x: X, i: u8) {
        self.set_x(x, self.st[i as usize], self.st_single(i));
    }

    /// Whether an ST(i) is in host register `host`, so that an operation
    /// can't change it in place.
    pub fn shared(&self, host: u8) -> bool {
        self.st.contains(&host)
    }

    /// ST(i) is in host register `host` now, or (0) in none.
    pub fn set_st(&mut self, i: u8, host: u8, single: bool) {
        self.st[i as usize] = host;
        self.st_single = self.st_single & !(1 << i) | (single as u8) << i;
    }

    /// ST(i) = `x`.
    pub fn st_from_x(&mut self, i: u8, x: X) {
        self.set_st(i, self.x[x.0 as usize], self.single(x));
    }

    /// Whether ST(i)'s host register holds a single's value.
    pub fn st_single(&self, i: u8) -> bool {
        self.st_single >> i & 1 != 0
    }

    /// Exchange ST(0) and ST(i).
    pub fn exchange(&mut self, i: u8) {
        self.st.swap(0, i as usize);
        let differ = (self.st_single ^ self.st_single >> i) & 1;
        self.st_single ^= differ | differ << i;
    }

    /// A push: ST(0) is in no host register yet.
    pub fn push(&mut self) {
        self.st.rotate_right(1);
        self.st[0] = 0;
        self.st_single <<= 1;
    }

    /// `n` pops.
    pub fn pop(&mut self, n: u8) {
        self.st.rotate_left(n as usize);
        self.st[8 - n as usize..].fill(0);
        self.st_single >>= n;
    }

    /// The host registers to load again after a handler that may have changed
    /// the FPU registers, each with an ST(i) it holds.
    pub fn reloads(&self) -> impl Iterator<Item = (u8, u8)> + '_ {
        (0..8u8).filter_map(|i| {
            let host = self.st(i)?;
            (!self.st[..i as usize].contains(&host)).then_some((i, host))
        })
    }
}

/// The ST(i) (bit i) whose doubles are still read from here on, before
/// `uop`, where `after` are after it: another operation of the block reads
/// them before they are written, and nothing between them makes the block
/// forget its host registers. It says what is worth keeping; a wrong bit
/// costs an instruction. FXCH, FLD ST(i) and FST ST(i) count as reading a
/// value only where the register it goes to is read later: their code reads
/// it from the `Cpu` if it isn't kept.
///
/// Nothing is live before a handler's instruction or where a jump comes in
/// (`live_after`), so the block has dropped its registers there before
/// `Values::forget` does.
pub fn live_before(after: u8, uop: &Uop) -> u8 {
    match *uop {
        Uop::FGet { i, .. } => after | 1 << i,
        Uop::FSet { i, .. } | Uop::FDiv { i, .. } => after & !(1 << i),
        Uop::FPush { .. } | Uop::FPushInt64 { .. } => after >> 1,
        Uop::FPop { n } => after << n,
        Uop::FCopy { dst: None, src } => after >> 1 | (after & 1) << src,
        Uop::FCopy {
            dst: Some(dst),
            src,
        } => after & !(1 << dst) | (after >> dst & 1) << src,
        Uop::FXch { i, .. } => {
            let differ = (after ^ after >> i) & 1;
            after ^ (differ | differ << i)
        }
        Uop::FAddSt { dst, a, b, .. } => after & !(1 << dst) | 1 << a | 1 << b,
        Uop::FAddValue { .. } | Uop::FSqrt => after | 1,
        Uop::FRndint | Uop::FChs | Uop::FAbs => after & !1,
        // The handler's code runs for each of these.
        Uop::FLoad80 { .. }
        | Uop::FLoadConst { .. }
        | Uop::FTrig { .. }
        | Uop::FYl2x
        | Uop::FHandler { .. }
        | Uop::EnterMmx
        | Uop::Emms
        | Uop::VSet { dst: Vr::Mm(_), .. } => 0,
        // These don't change the registers, or make the block forget its
        // host registers where they do (a handler's call on a slow path).
        // Listed, so that a new operation has to be given its place: one
        // that calls code which may change the FPU goes above, and its
        // translation has to forget the host registers (`Values::forget`).
        Uop::Get { .. }
        | Uop::Set { .. }
        | Uop::Const { .. }
        | Uop::LoadCode { .. }
        | Uop::Copy { .. }
        | Uop::AddConst { .. }
        | Uop::SarConst { .. }
        | Uop::AddDir { .. }
        | Uop::AddShifted { .. }
        | Uop::Extend { .. }
        | Uop::Ea { .. }
        | Uop::MemRef { .. }
        | Uop::Load { .. }
        | Uop::Store { .. }
        | Uop::Alu { .. }
        | Uop::Unary { .. }
        | Uop::Bswap { .. }
        | Uop::Shift { .. }
        | Uop::DoubleShift { .. }
        | Uop::ShiftVar { .. }
        | Uop::DoubleShiftVar { .. }
        | Uop::Bail { .. }
        | Uop::BailUnlessRam { .. }
        | Uop::BailAcrossPages { .. }
        | Uop::Imul { .. }
        | Uop::MulWide { .. }
        | Uop::DivWide { .. }
        | Uop::Flag { .. }
        | Uop::FlagsFrom { .. }
        | Uop::SetCond { .. }
        | Uop::CondMove { .. }
        | Uop::BitOp { .. }
        | Uop::BitScan { .. }
        | Uop::CheckLimit { .. }
        | Uop::CheckIopl
        | Uop::CheckV86Iopl
        | Uop::GetFlags { .. }
        | Uop::GetSeg { .. }
        | Uop::CsReal
        | Uop::LoadCsReal { .. }
        | Uop::FarRetPm { .. }
        | Uop::FarCallCheck { .. }
        | Uop::FarCallLoad { .. }
        | Uop::FarExit
        | Uop::Spill { .. }
        | Uop::Unspill { .. }
        | Uop::Exit { .. }
        | Uop::LoadSeg { .. }
        | Uop::SsLoaded { .. }
        | Uop::Lar { .. }
        | Uop::In { .. }
        | Uop::Out { .. }
        | Uop::LoadFlags { .. }
        | Uop::FlagsLoaded
        | Uop::Sti
        | Uop::ExitIf { .. }
        | Uop::RepStart { .. }
        | Uop::RepEnd { .. }
        | Uop::FpuGuard { .. }
        | Uop::FBailPrecise { .. }
        | Uop::FFromT { .. }
        | Uop::FLoad64 { .. }
        | Uop::FToHalf { .. }
        | Uop::FToSingle { .. }
        | Uop::FToX80 { .. }
        | Uop::FToInt { .. }
        | Uop::FToInt64 { .. }
        | Uop::FMul { .. }
        | Uop::FAdd { .. }
        | Uop::FCom { .. }
        | Uop::FStatus { .. }
        | Uop::FGetControl { .. }
        | Uop::FSetControl { .. }
        | Uop::SimdGuard { .. }
        | Uop::BailMisaligned { .. }
        | Uop::BailUnlessStorable { .. }
        | Uop::VLoad { .. }
        | Uop::VOp { .. }
        | Uop::VFloat { .. }
        | Uop::VToT { .. }
        | Uop::VSet { .. }
        | Uop::VStore { .. } => after,
    }
}

/// Per operation of a block, the ST(i) read after it (`live_before`).
/// `target`: whether an instruction is one that a jump in the block goes
/// to, where the code comes from two places and forgets them.
pub fn live_after(items: &[Option<Vec<Uop>>], target: impl Fn(usize) -> bool) -> Vec<Vec<u8>> {
    let mut live = 0;
    let mut out: Vec<Vec<u8>> = items
        .iter()
        .enumerate()
        .rev()
        .map(|(ix, item)| {
            let Some(uops) = item else {
                live = 0;
                return Vec::new();
            };
            let mut after: Vec<u8> = uops
                .iter()
                .rev()
                .map(|uop| {
                    let after = live;
                    live = live_before(after, uop);
                    after
                })
                .collect();
            after.reverse();
            if target(ix) {
                live = 0;
            }
            after
        })
        .collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynrec::uop::{X0, X1};

    #[test]
    fn values_move_with_the_stack() {
        let mut v = Values::default();
        let a = v.free();
        v.set_x(X0, a, true);
        v.push();
        v.st_from_x(0, X0);
        v.next_instruction();
        let b = v.free();
        assert_ne!(a, b);
        v.set_x(X1, b, false);
        v.push();
        v.st_from_x(0, X1);
        assert_eq!((v.st(0), v.st(1), v.st(2)), (Some(b), Some(a), None));
        v.exchange(1);
        v.x_from_st(X0, 0);
        v.x_from_st(X1, 1);
        assert_eq!((v.x(X0).0, v.x(X1).0), (a, b));
        assert!(v.single(X0) && !v.single(X1));
        v.pop(1);
        assert_eq!((v.st(0), v.st(1), v.st(7)), (Some(b), None, None));
    }

    /// All registers in use: the deepest ST(i) goes, and never one an
    /// operand is in.
    #[test]
    fn a_full_set_forgets_the_deepest() {
        let mut v = Values::default();
        for i in 0..8 {
            let h = v.free();
            v.set_st(i, h, true);
        }
        v.x_from_st(X0, 7);
        // x86-64 has a register more.
        for host in FIRST + 8..=LAST {
            v.set_x(X1, host, false);
        }
        let six = v.st(6).unwrap();
        assert_eq!(v.free(), six);
        assert_eq!(v.st(6), None);
        assert!(v.st(7).is_some());
        assert_eq!(v.reloads().count(), 7);
    }

    /// fld a; fld b; fxch; fstp m64; fstp st0: only the first value is
    /// read, and its place follows the exchange.
    #[test]
    fn reads_are_found_through_the_stack() {
        let push = Uop::FPush {
            x: X0,
            canon: false,
        };
        let items = [
            Some(vec![push]),
            Some(vec![push]),
            Some(vec![Uop::FXch { i: 1, fast: false }]),
            Some(vec![Uop::FGet { x: X0, i: 0 }, Uop::FPop { n: 1 }]),
            Some(vec![Uop::FPop { n: 1 }]),
        ];
        let live = live_after(&items, |_| false);
        assert_eq!(live, [vec![1], vec![2], vec![1], vec![0, 0], vec![0]]);
        // A jump to the FSTP makes the code there forget them.
        let live = live_after(&items, |ix| ix == 3);
        assert_eq!(live[..3], [vec![0], vec![0], vec![0]]);
    }
}
