//! The guest registers a block's code keeps in host registers, which both
//! code generators choose alike.

use super::uop::*;

/// The guest registers a block keeps in host registers: the ones its
/// operations use most. An instruction loads those it uses from the CPU as
/// it starts, if they aren't in their host registers yet, so which are
/// there doesn't change within it; they go back into the CPU where the
/// block leaves, before a handler's call (after which they are loaded
/// again), and where an instruction stops it.
#[derive(Clone, Copy, Default)]
pub struct Cache {
    /// Per guest register (EAX..EDI), its host register, or 0.
    pub host: [u8; 8],
    /// Bits per guest register: in its host register, and changed there
    /// since.
    pub loaded: u8,
    pub dirty: u8,
}

/// The guest registers (bits by index) operation `u` reads or writes.
pub fn uop_gprs(u: &Uop) -> u8 {
    let bit = |g: Gpr| 1u8 << g.index;
    match *u {
        Uop::Get { r, .. } | Uop::Set { r, .. } => bit(r),
        Uop::Ea { base, index, .. } => base.map_or(0, bit) | index.map_or(0, bit),
        Uop::ShiftVar {
            count: Count::Reg(count),
            ..
        }
        | Uop::DoubleShiftVar {
            count: Count::Reg(count),
            ..
        } => bit(count),
        Uop::MulWide { size, .. } | Uop::DivWide { size, .. } => {
            if size == 1 {
                1
            } else {
                1 | 1 << 2
            }
        }
        Uop::ExitIf { commit: Some((g, _)), .. } => bit(g),
        Uop::RepStart { count, .. } => bit(count),
        _ => 0,
    }
}

/// Which guest registers a block keeps in host registers (see `Cache`), of
/// which there are `hosts`: the most used, if twice or more.
pub fn choose_cached(items: &[Option<Vec<Uop>>], hosts: &[u8]) -> [u8; 8] {
    let mut uses = [0u32; 8];
    for u in items.iter().flatten().flatten() {
        let gprs = uop_gprs(u);
        for (i, n) in uses.iter_mut().enumerate() {
            *n += (gprs >> i & 1) as u32;
        }
    }
    let mut order: Vec<usize> = (0..8).filter(|&i| uses[i] >= 2).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(uses[i]));
    let mut host = [0u8; 8];
    for (&i, &h) in order.iter().zip(hosts) {
        host[i] = h;
    }
    host
}
