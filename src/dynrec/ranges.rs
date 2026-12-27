//! Which memory operands of a block one check can cover: accesses at
//! constant distances from the same value, such as a routine's locals at
//! `[esp+n]` or the fields of a vertex. ARM64's code checks the range from
//! the lowest to the highest byte of such a run at its first access, and
//! keeps the range's address in RAM in a register for the others
//! (`a64::Gen::ranged`).
//!
//! The plan follows each register's value through the block, as an unknown
//! value plus a constant. Whether a range is plain RAM within a page is
//! found as the code runs.

use super::uop::*;
use crate::cpu::Seg;
use std::collections::HashMap;

/// The most bytes a run spans. A longer range is more often in two pages,
/// where its check fails and each access makes its own.
const SPAN: i64 = 256;

/// The fewest accesses of a run.
const LEAST: usize = 3;

/// The registers a block has for runs.
pub const KEPT: usize = 3;

/// A memory operand (`Uop::MemRef`) of a run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Operand {
    /// The run's register (under `KEPT`).
    pub reg: u8,
    /// How far into the range the operand starts.
    pub at: u32,
    /// The run's first access, which checks the range.
    pub first: bool,
    /// The range's bytes, and whether one of the accesses writes.
    pub span: u32,
    pub write: bool,
}

pub struct Plan {
    /// Per operation of each instruction, its operand's run if it has one.
    pub operands: Vec<Vec<Option<Operand>>>,
    /// Per instruction, the registers (bit `reg`) of the runs that begin,
    /// go on or end there.
    pub kept: Vec<u8>,
}

/// An unknown value (`.0`, or 0 for the constant 0) plus a constant.
type Val = (u32, u32);

/// What is known between two instructions.
#[derive(Clone)]
struct State {
    regs: [Val; 8],
    /// The run (of `Follow::runs`) that goes on for a value.
    open: HashMap<u32, usize>,
}

struct Run {
    /// The constant of the first access's address, and the range as
    /// distances from it.
    origin: u32,
    lo: i64,
    hi: i64,
    write: bool,
    /// Instruction, operation and distance from the first access.
    accesses: Vec<(usize, usize, i64)>,
}

struct Follow {
    last: u32,
    t: [Val; 8],
    state: State,
    runs: Vec<Run>,
    /// The sums of a base and a scaled index, so that the same sum of the
    /// same values is one value.
    sums: HashMap<(Val, Val, u8), u32>,
}

impl Follow {
    fn unknown(&mut self) -> Val {
        self.last += 1;
        (self.last, 0)
    }

    fn lose(&mut self, t: T) {
        self.t[t.0 as usize] = self.unknown();
    }

    fn move_by(&mut self, t: T, by: u32) {
        let v = &mut self.t[t.0 as usize];
        v.1 = v.1.wrapping_add(by);
    }

    /// Nothing is known any more, and no run goes on.
    fn forget(&mut self) {
        for k in 0..8 {
            self.t[k] = self.unknown();
            self.state.regs[k] = self.unknown();
        }
        self.state.open.clear();
    }

    /// Where a jump that left with `from` joins: only what both know.
    fn join(&mut self, from: &State) {
        for k in 0..8 {
            if self.state.regs[k] != from.regs[k] {
                self.state.regs[k] = self.unknown();
            }
        }
        self.state
            .open
            .retain(|v, run| from.open.get(v) == Some(run));
    }

    fn ea(&mut self, base: Option<Gpr>, index: Option<Gpr>, scale: u8, disp: u32) -> Val {
        // XLAT's index is AL, which isn't the value followed for EAX.
        if base.into_iter().chain(index).any(|g| g.size != 4) {
            return self.unknown();
        }
        let reg = |g: Option<Gpr>| g.map_or((0, 0), |g| self.state.regs[g.index as usize]);
        let (b, i) = (reg(base), reg(index));
        let sum = match (b.0, i.0, scale) {
            (_, 0, _) => (b.0, b.1.wrapping_add(i.1.wrapping_mul(scale as u32))),
            (0, _, 1) => (i.0, i.1.wrapping_add(b.1)),
            _ => match self.sums.get(&(b, i, scale)) {
                Some(&id) => (id, 0),
                None => {
                    let v = self.unknown();
                    self.sums.insert((b, i, scale), v.0);
                    v
                }
            },
        };
        (sum.0, sum.1.wrapping_add(disp))
    }

    /// Operation `k` of instruction `ix` accesses `size` bytes at `v`: as
    /// one of the run that goes on for the value, or the first of a new one
    /// (where one may `start`).
    fn access(&mut self, v: Val, size: u8, write: bool, (ix, k): (usize, usize), start: bool) {
        if let Some(&run) = self.state.open.get(&v.0) {
            let r = &mut self.runs[run];
            let at = v.1.wrapping_sub(r.origin) as i32 as i64;
            let (lo, hi) = (r.lo.min(at), r.hi.max(at + size as i64));
            if hi - lo <= SPAN {
                (r.lo, r.hi) = (lo, hi);
                r.write |= write;
                r.accesses.push((ix, k, at));
                return;
            }
        }
        self.state.open.remove(&v.0);
        if start {
            self.state.open.insert(v.0, self.runs.len());
            self.runs.push(Run {
                origin: v.1,
                lo: 0,
                hi: size as i64,
                write,
                accesses: vec![(ix, k, 0)],
            });
        }
    }

    /// Follow the operations of instruction `ix`; `flat` says whether a
    /// segment register is known to be flat there, and `calls` is `plan`'s.
    fn instruction(
        &mut self,
        ix: usize,
        uops: &[Uop],
        flat: &dyn Fn(Seg) -> bool,
        calls: &dyn Fn(&Uop) -> bool,
    ) {
        // A REP loop runs its operations any number of times.
        if uops.iter().any(|u| matches!(u, Uop::RepStart { .. })) {
            return self.forget();
        }
        for k in 0..8 {
            self.t[k] = self.unknown();
        }
        // Whether a run may start: its check must have run wherever the
        // instruction goes on to the next.
        let mut start = true;
        for (k, uop) in uops.iter().enumerate() {
            if calls(uop) {
                self.state.open.clear();
            }
            match *uop {
                Uop::Get { t, r } => {
                    self.t[t.0 as usize] = if r.size == 4 {
                        self.state.regs[r.index as usize]
                    } else {
                        self.unknown()
                    };
                }
                Uop::Set { r, t } => {
                    self.state.regs[r.index as usize] = if r.size == 4 {
                        self.t[t.0 as usize]
                    } else {
                        self.unknown()
                    };
                }
                Uop::Const { t, v } => self.t[t.0 as usize] = (0, v),
                Uop::Copy { dst, src } => self.t[dst.0 as usize] = self.t[src.0 as usize],
                Uop::AddConst { t, v, size: 4 } => self.move_by(t, v),
                Uop::Alu {
                    op: AluOp::Add,
                    size: 4,
                    a,
                    b: Src::Imm(v),
                } => self.move_by(a, v),
                Uop::Alu {
                    op: AluOp::Sub,
                    size: 4,
                    a,
                    b: Src::Imm(v),
                } => self.move_by(a, v.wrapping_neg()),
                Uop::Unary {
                    op: UnOp::Inc,
                    size: 4,
                    t,
                } => self.move_by(t, 1),
                Uop::Unary {
                    op: UnOp::Dec,
                    size: 4,
                    t,
                } => self.move_by(t, 1u32.wrapping_neg()),
                Uop::Ea {
                    t,
                    base,
                    index,
                    scale,
                    disp,
                    a32: true,
                } => {
                    self.t[t.0 as usize] = self.ea(base, index, scale, disp);
                }
                Uop::MemRef {
                    t,
                    seg,
                    size,
                    write,
                    ..
                } => {
                    if flat(seg) {
                        self.access(self.t[t.0 as usize], size, write, (ix, k), start);
                    }
                    self.lose(t);
                }
                Uop::Alu { op, a, .. } => {
                    if op.writes() {
                        self.lose(a);
                    }
                }
                Uop::Load { dst: t, .. }
                | Uop::LoadCode { t, .. }
                | Uop::Ea { t, .. }
                | Uop::AddConst { t, .. }
                | Uop::SarConst { t, .. }
                | Uop::AddShifted { t, .. }
                | Uop::AddDir { t, .. }
                | Uop::Extend { t, .. }
                | Uop::Unary { t, .. }
                | Uop::Bswap { t }
                | Uop::Shift { t, .. }
                | Uop::DoubleShift { dst: t, .. }
                | Uop::Imul { a: t, .. }
                | Uop::BitOp { t, .. }
                | Uop::BitScan { dst: t, .. }
                | Uop::SetCond { t, .. }
                | Uop::CondMove { t, .. }
                | Uop::FToHalf { t, .. }
                | Uop::FToSingle { t, .. }
                | Uop::FToX80 { t, .. }
                | Uop::FToInt { t, .. }
                | Uop::FStatus { t }
                | Uop::FGetControl { t }
                | Uop::VToT { t, .. } => self.lose(t),
                Uop::FToInt64 { lo, hi, .. } => {
                    self.lose(lo);
                    self.lose(hi);
                }
                // The instruction may end here, or its handler run the rest.
                Uop::ShiftVar { t, .. } | Uop::DoubleShiftVar { dst: t, .. } => {
                    self.lose(t);
                    start = false;
                }
                Uop::Bail { .. }
                | Uop::BailUnlessRam { .. }
                | Uop::BailAcrossPages { .. }
                | Uop::BailMisaligned { .. }
                | Uop::BailUnlessStorable { .. }
                | Uop::FBailPrecise { .. }
                | Uop::FCom { .. }
                | Uop::VFloat { .. } => start = false,
                Uop::Store { .. }
                | Uop::Flag { .. }
                | Uop::FlagsFrom { .. }
                | Uop::CheckLimit { .. }
                | Uop::Exit { .. }
                | Uop::ExitIf { commit: None, .. }
                | Uop::FpuGuard { .. }
                | Uop::FGet { .. }
                | Uop::FSet { .. }
                | Uop::FPush { .. }
                | Uop::FPop { .. }
                | Uop::FCopy { .. }
                | Uop::FXch { .. }
                | Uop::FFromT { .. }
                | Uop::FLoad64 { .. }
                | Uop::FPushInt64 { .. }
                | Uop::FMul { .. }
                | Uop::FAdd { .. }
                | Uop::FDiv { .. }
                | Uop::FAddSt { .. }
                | Uop::FAddValue { .. }
                | Uop::FChs
                | Uop::FAbs
                | Uop::FSqrt
                | Uop::FSetControl { .. }
                | Uop::SimdGuard { .. }
                | Uop::VLoad { .. }
                | Uop::VOp { .. }
                | Uop::VSet { .. }
                | Uop::VStore { .. } => {}
                // The others change registers of their own, load a segment
                // register or are rare.
                _ => {
                    self.forget();
                    start = false;
                }
            }
        }
    }
}

/// The runs of the block. `flat(ix, seg)` says whether segment register
/// `seg` is known to be flat in instruction `ix` (base 0, a limit of 4 GB,
/// readable and writable), and `target(ix)` where a conditional jump of
/// instruction `ix` goes in the block. `calls(uop)` says whether the code
/// of an operation calls a routine each time it runs. No kept address
/// outlives a call, so the runs end there, and the accesses after it make
/// runs of their own or their inline checks.
pub fn plan(
    items: &[Option<Vec<Uop>>],
    flat: impl Fn(usize, Seg) -> bool,
    target: impl Fn(usize) -> Option<usize>,
    calls: impl Fn(&Uop) -> bool,
) -> Plan {
    let state = State {
        regs: [(0, 0); 8],
        open: HashMap::new(),
    };
    let mut f = Follow {
        last: 0,
        t: [(0, 0); 8],
        state,
        runs: Vec::new(),
        sums: HashMap::new(),
    };
    f.forget();
    let mut jumps: Vec<(usize, State)> = Vec::new();
    for (ix, item) in items.iter().enumerate() {
        for (_, from) in jumps.iter().filter(|(to, _)| *to == ix) {
            f.join(from);
        }
        match item {
            Some(uops) => f.instruction(ix, uops, &|seg| flat(ix, seg), &calls),
            None => f.forget(),
        }
        if let Some(to) = target(ix) {
            jumps.push((to, f.state.clone()));
        }
    }
    let mut plan = Plan {
        operands: items
            .iter()
            .map(|i| vec![None; i.as_ref().map_or(0, |u| u.len())])
            .collect(),
        kept: vec![0; items.len()],
    };
    // Those with the most accesses first, each into a register that is free
    // throughout.
    let mut runs: Vec<Run> = f
        .runs
        .into_iter()
        .filter(|r| r.accesses.len() >= LEAST)
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.accesses.len()));
    for run in runs {
        let (from, to) = (run.accesses[0].0, run.accesses[run.accesses.len() - 1].0);
        let taken = plan.kept[from..=to].iter().fold(0, |all, k| all | k);
        let Some(reg) = (0..KEPT as u8).find(|r| taken >> r & 1 == 0) else {
            continue;
        };
        for kept in &mut plan.kept[from..=to] {
            *kept |= 1 << reg;
        }
        let span = (run.hi - run.lo) as u32;
        for (n, (ix, k, at)) in run.accesses.into_iter().enumerate() {
            let at = (at - run.lo) as u32;
            plan.operands[ix][k] = Some(Operand {
                reg,
                at,
                first: n == 0,
                span,
                write: run.write,
            });
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESI: Gpr = Gpr::dword(6);
    const EDI: Gpr = Gpr::dword(7);

    fn at(base: Gpr, disp: u32, write: bool) -> Option<Vec<Uop>> {
        let ea = Uop::Ea {
            t: T2,
            base: Some(base),
            index: None,
            scale: 1,
            disp,
            a32: true,
        };
        let memref = Uop::MemRef {
            t: T2,
            seg: Seg::DS,
            size: 4,
            write,
            slot: 0,
        };
        let access = if write {
            Uop::Store {
                m: T2,
                src: T0,
                size: 4,
            }
        } else {
            Uop::Load {
                dst: T0,
                m: T2,
                size: 4,
            }
        };
        Some(vec![ea, memref, access])
    }

    fn add(r: Gpr, v: u32) -> Option<Vec<Uop>> {
        let add = Uop::Alu {
            op: AluOp::Add,
            size: 4,
            a: T0,
            b: Src::Imm(v),
        };
        Some(vec![Uop::Get { t: T0, r }, add, Uop::Set { r, t: T0 }])
    }

    /// Per instruction, the register, the place in the range and whether it
    /// is the first, of its operand's run.
    fn runs(
        items: &[Option<Vec<Uop>>],
        target: impl Fn(usize) -> Option<usize>,
    ) -> Vec<Option<(u8, u32, bool)>> {
        let plan = plan(items, |_, _| true, target, |u| matches!(u, Uop::FChs));
        let of =
            |o: &Vec<Option<Operand>>| o.iter().flatten().next().map(|o| (o.reg, o.at, o.first));
        plan.operands.iter().map(of).collect()
    }

    #[test]
    fn a_register_moved_by_a_constant_goes_on_with_its_run() {
        let items = [
            at(ESI, 8, false),
            at(ESI, 0, true),
            add(ESI, 12),
            at(ESI, 0, false),
        ];
        let expected = [
            Some((0, 8, true)),
            Some((0, 0, false)),
            None,
            Some((0, 12, false)),
        ];
        assert_eq!(runs(&items, |_| None), expected);
        let plan = plan(&items, |_, _| true, |_| None, |_| false);
        let first = plan.operands[0][1].unwrap();
        assert!(first.write && first.span == 16, "{first:?}");
        assert_eq!(plan.kept, [1; 4]);
    }

    #[test]
    fn a_register_loaded_from_memory_ends_its_run() {
        let mut load = at(ESI, 0, false).unwrap();
        load.push(Uop::Set { r: ESI, t: T0 });
        let items = [
            at(ESI, 4, false),
            Some(load),
            at(ESI, 0, false),
            at(ESI, 4, false),
        ];
        assert_eq!(
            runs(&items, |_| None),
            [None; 4],
            "two accesses through each of its values"
        );
    }

    #[test]
    fn a_handler_ends_every_run() {
        let items = [
            at(ESI, 0, false),
            at(ESI, 4, false),
            None,
            at(ESI, 8, false),
        ];
        assert_eq!(runs(&items, |_| None), [None; 4]);
    }

    #[test]
    fn an_operation_that_calls_a_routine_ends_every_run() {
        let esi = |disp| at(ESI, disp, false);
        let items = [
            esi(0),
            esi(4),
            Some(vec![Uop::FChs]),
            esi(8),
            esi(12),
            esi(16),
        ];
        let after = [0, 4, 8].map(|at| Some((0, at, at == 0)));
        let found = runs(&items, |_| None);
        assert_eq!(found[..3], [None; 3]);
        assert_eq!(
            found[3..],
            after,
            "the accesses after it are a run of their own"
        );
    }

    #[test]
    fn an_address_with_al_isnt_one_with_eax() {
        const EAX: Gpr = Gpr::dword(0);
        const EBX: Gpr = Gpr::dword(3);
        const AL: Gpr = Gpr {
            index: 0,
            high: false,
            size: 1,
        };
        // XLAT reads [EBX+4] here, and [EBX+EAX] would be [EBX+104h].
        let eax = vec![Uop::Const { t: T0, v: 0x104 }, Uop::Set { r: EAX, t: T0 }];
        let ea = Uop::Ea {
            t: T2,
            base: Some(EBX),
            index: Some(AL),
            scale: 1,
            disp: 0,
            a32: true,
        };
        let mut xlat = at(EBX, 0, false).unwrap();
        xlat[0] = ea;
        let ebx = |disp| at(EBX, disp, false);
        let items = [Some(eax), ebx(0x100), Some(xlat), ebx(0x108), ebx(0x10C)];
        let run = |at: u32| Some((0, at, at == 0));
        assert_eq!(
            runs(&items, |_| None),
            [None, run(0), None, run(8), run(12)]
        );
    }

    #[test]
    fn a_run_whose_start_a_jump_skips_isnt_used_where_it_goes() {
        let esi = |disp| at(ESI, disp, false);
        let items = [at(EDI, 0, false), esi(0), esi(4), esi(8), esi(12)];
        assert_eq!(runs(&items, |ix| (ix == 0).then_some(3)), [None; 5]);
        // One that begins before the jump goes on.
        let taken = runs(&items, |ix| (ix == 1).then_some(3));
        assert_eq!(taken[1..], [0, 4, 8, 12].map(|at| Some((0, at, at == 0))));
    }

    #[test]
    fn a_check_that_the_instruction_may_skip_starts_no_run() {
        let mut skip = vec![Uop::Bail { t: T0, mask: 1 }];
        skip.extend(at(ESI, 0, false).unwrap());
        let items = [Some(skip), at(ESI, 4, false), at(ESI, 8, false)];
        assert_eq!(runs(&items, |_| None), [None; 3]);
    }

    #[test]
    fn accesses_far_apart_arent_in_one_run() {
        let esi = |disp| at(ESI, disp, false);
        let items = [esi(0), esi(4), esi(8), esi(0x400)];
        assert_eq!(runs(&items, |_| None)[3], None);
    }
}
