//! Memory operands of a block that can share one page lookup: those off
//! the same base register, which holds the same value at each of them,
//! through the same segment.
//!
//! The first operand of a group looks up the page of the bytes that all of
//! them cover, and where they are in one page of plain RAM, keeps what the
//! lookup adds to a linear address, with a mark that it is valid
//! (`JitCtx::marks`). The others add that instead of looking the page up,
//! or where the mark isn't set, look it up as an operand by itself does.
//!
//! The mark says that the TLB still holds the page: every function that
//! can walk the page tables and return into the block clears the marks
//! (`JitCtx::forget_pages`), as a walk may push the page's translation out,
//! which the interpreter then looks up again. A flush ends the block
//! (`block::ends_block`).

use super::helpers::GROUPS;
use super::uop::*;
use crate::cpu::Seg;

/// The most bytes a group's operands cover, from the first byte to the
/// last. The more they cover, the more often a page ends among them. The
/// first operand's lookup for all of them then fails, and each looks its
/// page up by itself, with more code run than without a group. At this
/// size a register that points anywhere in a page has that for a quarter
/// of its values. From about 2.5 KB on, a group of any number of operands
/// costs more than it spares, and one far operand would spoil the group of
/// the near ones.
const SPAN: i64 = 0x400;

/// What a memory operand does in its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The first: it looks up the page of the bytes from `lo` to `hi`
    /// (without it), counted from its own offset.
    First {
        slot: u8,
        lo: i32,
        hi: i32,
    },
    Later {
        slot: u8,
    },
}

/// The roles of a block's operands, by instruction and operation.
#[derive(Default)]
pub struct Plan {
    roles: Vec<((usize, usize), Role)>,
}

impl Plan {
    pub fn role(&self, ix: usize, k: usize) -> Option<Role> {
        let found = self.roles.binary_search_by_key(&(ix, k), |&(at, _)| at);
        found.ok().map(|i| self.roles[i].1)
    }
}

struct Group {
    base: Gpr,
    seg: Seg,
    /// Its lookup is a write's. Reads take part in it too, as a page that
    /// can be written can be read.
    write: bool,
    slot: u8,
    lo: i64,
    hi: i64,
    /// Where its operands are, and their displacements.
    members: Vec<((usize, usize), i64)>,
}

/// Find the groups of a block's operations (`items`, None for an
/// instruction that its handler runs). `targets` says which instructions
/// jumps within the block go to, and `gprs` gives the guest registers an
/// operation reads or writes (bits by index).
pub fn plan(items: &[Option<Vec<Uop>>], targets: &[bool], gprs: impl Fn(&Uop) -> u8) -> Plan {
    let mut plan = Plan::default();
    let mut open: Vec<Group> = Vec::new();
    for (ix, item) in items.iter().enumerate() {
        // A jump here may have passed the first operands by, and a handler
        // may change any register.
        if targets[ix] || item.is_none() {
            open.drain(..).for_each(|g| plan.close(g));
        }
        let Some(uops) = item else { continue };
        // A REP instruction's code runs again with its registers changed.
        let repeats = uops.iter().any(|u| matches!(u, Uop::RepStart { .. }));
        let mut always_runs = !repeats;
        for (k, uop) in uops.iter().enumerate() {
            if let (false, Some((base, disp, seg, size, write))) = (repeats, operand(uops, k)) {
                let at = ((ix, k), disp);
                let (lo, hi) = (disp, disp + size as i64);
                let fits = |g: &&mut Group| {
                    g.base.index == base.index
                        && g.seg == seg
                        && (g.write || !write)
                        && g.hi.max(hi) - g.lo.min(lo) <= SPAN
                };
                if let Some(g) = open.iter_mut().find(fits) {
                    (g.lo, g.hi) = (g.lo.min(lo), g.hi.max(hi));
                    g.members.push(at);
                } else if always_runs
                    && let Some(slot) =
                        (0..GROUPS as u8).find(|&s| open.iter().all(|g| g.slot != s))
                {
                    open.push(Group {
                        base,
                        seg,
                        write,
                        slot,
                        lo,
                        hi,
                        members: vec![at],
                    });
                }
            }
            // Only reading a register, by itself or in an address, leaves
            // it as it is for certain.
            if !matches!(uop, Uop::Get { .. } | Uop::Ea { .. }) {
                let used = gprs(uop);
                for g in open.extract_if(.., |g| used >> g.base.index & 1 != 0) {
                    plan.close(g);
                }
            }
            // The segment's base changes.
            if let Uop::LoadSeg { seg, .. } = *uop {
                for g in open.extract_if(.., |g| g.seg == seg) {
                    plan.close(g);
                }
            }
            always_runs &= runs_on(uop);
        }
    }
    open.drain(..).for_each(|g| plan.close(g));
    plan.roles.sort_unstable_by_key(|&(at, _)| at);
    plan
}

impl Plan {
    /// Give a group's operands their roles, if it has two or more.
    fn close(&mut self, g: Group) {
        let (&(first, disp), later) = g.members.split_first().expect("a group's first operand");
        if later.is_empty() {
            return;
        }
        let (lo, hi) = ((g.lo - disp) as i32, (g.hi - disp) as i32);
        self.roles.push((
            first,
            Role::First {
                slot: g.slot,
                lo,
                hi,
            },
        ));
        self.roles.extend(
            later
                .iter()
                .map(|&(at, _)| (at, Role::Later { slot: g.slot })),
        );
    }
}

/// The base register, displacement, segment, size and kind of the memory
/// operand that operation `k` checks, if its address is a 32-bit base and a
/// displacement as the operation before made it: others, such as a bit
/// test's by a register, may have changed it since.
fn operand(uops: &[Uop], k: usize) -> Option<(Gpr, i64, Seg, u8, bool)> {
    let Uop::MemRef {
        t,
        seg,
        size,
        write,
        ..
    } = uops[k]
    else {
        return None;
    };
    let before = |n: usize| k.checked_sub(n).map(|k| &uops[k]);
    let made = match before(1)? {
        // (It only looks at the offset.)
        Uop::BailMisaligned { .. } => before(2)?,
        made => made,
    };
    match *made {
        Uop::Ea {
            t: to,
            base: Some(base),
            index: None,
            disp,
            a32: true,
            ..
        } if to == t => Some((base, disp as i32 as i64, seg, size, write)),
        _ => None,
    }
}

/// Whether the operations after `uop` in its instruction always run, or
/// where they don't, the instruction's handler runs instead (which clears
/// the marks) or the block ends. An operation not listed only keeps the
/// operands after it from being a group's first.
fn runs_on(uop: &Uop) -> bool {
    matches!(
        uop,
        Uop::Get { .. }
            | Uop::Const { .. }
            | Uop::Copy { .. }
            | Uop::Extend { .. }
            | Uop::Ea { .. }
            | Uop::MemRef { .. }
            | Uop::Load { .. }
            | Uop::Bail { .. }
            | Uop::BailUnlessRam { .. }
            | Uop::BailMisaligned { .. }
            | Uop::FpuGuard { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynrec::uop::{T0, T2};

    fn gprs(u: &Uop) -> u8 {
        match *u {
            Uop::Get { r, .. } | Uop::Set { r, .. } => 1 << r.index,
            Uop::Ea {
                base: Some(base), ..
            } => 1 << base.index,
            _ => 0,
        }
    }

    /// A read or write of a dword at `disp` off register `base`.
    fn access(base: u8, disp: i32, write: bool) -> Vec<Uop> {
        let base = Some(Gpr::dword(base));
        vec![
            Uop::Ea {
                t: T2,
                base,
                index: None,
                scale: 1,
                disp: disp as u32,
                a32: true,
            },
            Uop::MemRef {
                t: T2,
                seg: Seg::DS,
                size: 4,
                write,
                slot: 0,
            },
        ]
    }

    fn roles(items: &[Option<Vec<Uop>>], targets: &[bool]) -> Vec<Option<Role>> {
        let plan = plan(items, targets, gprs);
        (0..items.len()).map(|ix| plan.role(ix, 1)).collect()
    }

    #[test]
    fn a_group_covers_its_operands_and_ends_where_its_register_changes() {
        let set = vec![Uop::Set {
            r: Gpr::dword(6),
            t: T0,
        }];
        let read = |disp| Some(access(6, disp, false));
        let items = [
            read(8),
            read(-4),
            read(0x20),
            Some(set),
            read(8),
            read(12),
            None,
            read(8),
        ];
        let found = roles(&items, &[false; 8]);
        assert_eq!(
            found[0],
            Some(Role::First {
                slot: 0,
                lo: -12,
                hi: 0x1C
            })
        );
        assert_eq!(found[1..3], [Some(Role::Later { slot: 0 }); 2]);
        assert_eq!(
            found[4],
            Some(Role::First {
                slot: 0,
                lo: 0,
                hi: 8
            })
        );
        assert_eq!(found[5], Some(Role::Later { slot: 0 }));
        // By itself after a handler.
        assert_eq!(found[7], None);
        // A jump goes to the third.
        let targets = [false, false, true, false, false, false, false, false];
        assert_eq!(roles(&items, &targets)[2], None);
    }

    #[test]
    fn a_write_after_reads_starts_a_group_and_reads_join_it() {
        let items = [
            Some(access(6, 0, false)),
            Some(access(6, 4, true)),
            Some(access(6, 0x1004, false)),
            Some(access(6, 8, true)),
        ];
        let found = roles(&items, &[false; 4]);
        // The two reads are more than a page apart.
        assert_eq!((found[0], found[2]), (None, None));
        assert_eq!(
            found[1],
            Some(Role::First {
                slot: 1,
                lo: 0,
                hi: 8
            })
        );
        assert_eq!(found[3], Some(Role::Later { slot: 1 }));
    }

    #[test]
    fn a_far_operand_starts_a_group_of_its_own() {
        // In one page with the near ones only where the register points at
        // its start.
        let read = |disp| Some(access(6, disp, false));
        let items = [read(0), read(0xF00), read(4), read(0xF04)];
        let found = roles(&items, &[false; 4]);
        assert_eq!(
            found[0],
            Some(Role::First {
                slot: 0,
                lo: 0,
                hi: 8
            })
        );
        assert_eq!(
            found[1],
            Some(Role::First {
                slot: 1,
                lo: 0,
                hi: 8
            })
        );
        assert_eq!(found[2], Some(Role::Later { slot: 0 }));
        assert_eq!(found[3], Some(Role::Later { slot: 1 }));
    }
}
