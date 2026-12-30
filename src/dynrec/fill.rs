//! Loops that fill memory with one value: a store, the step of the
//! register that addresses it, and a counter or a comparison that ends
//! them, as compilers make of `while (n--) *p++ = value`. A block that is
//! such a loop, all of it, has its iterations in a page done at once, as
//! REP STOS has them (`instructions::string`), but for the last few, which
//! its code runs. A program fills a buffer or a screen this way: No One
//! Lives Forever's menus write the 1.6 million pixels around their picture
//! a dword at a time in every frame.
//!
//! `run` does whole iterations, and leaves the machine as it is at the
//! loop's start after that many: the registers, the flags, the instruction
//! count with the bus time of the writes, and what the writes count for
//! `cycles=auto`. It does none where one of them would do anything else: a
//! page the TLB doesn't hold, code in the memory it writes, or the timer
//! deadline coming near.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::block::BlockData;
use super::helpers::{JitCtx, NEAR_DEADLINE};
use crate::cpu::alu;
use crate::cpu::{Cpu, Seg};

/// The fewest iterations left for the code to ask for `run`, and the
/// fewest that `run` does at once, so that no call is made for a few.
pub const MIN_LEFT: u32 = 16;
const MIN_RUN: u32 = 8;

/// The most instructions of a loop: a load of the value, the store, a step
/// or two, a comparison and the jump, with some room.
const MAX_LEN: usize = 8;

/// The iterations the code runs without asking again after `run` found
/// memory it doesn't write, or a value it can't load
/// (`BlockData::fill_skip`): a loop may fill other memory next, or be past
/// the code in this one.
const SKIP: u8 = 64;

/// A register's number or a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Reg(u8),
    Imm(u32),
}

/// A memory operand's address in a flat segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Address {
    base: Option<u8>,
    index: Option<(u8, u32)>,
    disp: u32,
}

/// What sets the flags in an iteration, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flags {
    Add(u8, u32),
    Sub(u8, u32),
    Inc(u8),
    Dec(u8),
    /// A register after its step, less a value that stays the same.
    Cmp(u8, Value),
}

/// Whether the loop goes on while the counter isn't its limit, or is below
/// it, unsigned or signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum While {
    Not,
    Below,
    Less,
}

/// A block that is a loop filling memory with one value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FillLoop {
    to: Address,
    size: u8,
    /// What the store writes, unless `load` has it.
    value: Value,
    /// A register loaded with the value, a dword, in each iteration, from an
    /// address that stays the same.
    load: Option<(u8, Address)>,
    /// What each iteration adds to the registers, and to the address.
    steps: [u32; 8],
    down: bool,
    flags: Vec<Flags>,
    /// The register that ends the loop, what it comes to, and how.
    pub counter: u8,
    pub limit: Value,
    goes_on: While,
}

/// The number of a dword register.
fn dword(reg: Register) -> Option<u8> {
    reg.is_gpr32().then(|| reg.number() as u8)
}

/// The address of `instr`'s memory operand, with 32-bit registers in a
/// segment that `flat` says is.
fn address(instr: &Instruction, flat: &impl Fn(Seg) -> bool) -> Option<Address> {
    if !flat(Seg::from_register(instr.memory_segment())?) {
        return None;
    }
    let reg = |r| {
        if r == Register::None {
            Some(None)
        } else {
            dword(r).map(Some)
        }
    };
    let (base, index) = (reg(instr.memory_base())?, reg(instr.memory_index())?);
    if base.is_none() && index.is_none() && instr.memory_displ_size() != 4 {
        return None;
    }
    Some(Address {
        base,
        index: index.map(|i| (i, instr.memory_index_scale())),
        disp: instr.memory_displacement32(),
    })
}

impl Address {
    fn uses(&self, reg: u8) -> bool {
        self.base == Some(reg) || self.index.is_some_and(|(i, _)| i == reg)
    }

    /// The address with the registers' values `of`.
    fn at(&self, of: impl Fn(u8) -> u32) -> u32 {
        let base = self.base.map_or(0, &of);
        let index = self.index.map_or(0, |(i, scale)| of(i).wrapping_mul(scale));
        self.disp.wrapping_add(base).wrapping_add(index)
    }
}

/// An operand's constant.
fn immediate(instr: &Instruction, op: u32) -> Option<u32> {
    match instr.op_kind(op) {
        OpKind::Immediate32 | OpKind::Immediate8to32 => Some(instr.immediate(op) as u32),
        _ => None,
    }
}

impl FillLoop {
    /// The loop that `data`, of 32-bit code, is, if it is one: all of its
    /// instructions, the last a jump back to the first. `flat` says which
    /// segments are flat.
    pub fn of(data: &BlockData, flat: impl Fn(Seg) -> bool) -> Option<FillLoop> {
        let n = data.count();
        if n > MAX_LEN
            || !data.watched.is_empty()
            || (0..n).any(|ix| data.in_tail(ix))
            || data.next_len != 0
        {
            return None;
        }
        Self::from_code(&data.instrs, data.eip, flat)
    }

    fn from_code(
        instrs: &[Instruction],
        head: u32,
        flat: impl Fn(Seg) -> bool,
    ) -> Option<FillLoop> {
        let (jump, body) = instrs.split_last()?;
        if jump.op0_kind() != OpKind::NearBranch32 || jump.near_branch32() != head {
            return None;
        }
        let goes_on = match jump.mnemonic() {
            Mnemonic::Jne => While::Not,
            Mnemonic::Jb => While::Below,
            Mnemonic::Jl => While::Less,
            _ => return None,
        };
        let mut steps = [0u32; 8];
        let mut flags = Vec::new();
        // The store: its address less what the registers were stepped by
        // before it, its size and its source.
        let mut store: Option<(Address, u8, Value)> = None;
        let mut load: Option<(u8, Address)> = None;
        // What the last instruction that set the flags compared, and with
        // what.
        let mut compared = None;
        for instr in body {
            let step = match instr.mnemonic() {
                Mnemonic::Mov if instr.op0_kind() == OpKind::Memory => {
                    if store.is_some() {
                        return None;
                    }
                    let mut to = address(instr, &flat)?;
                    let size = instr.memory_size().size() as u8;
                    if !matches!(size, 1 | 2 | 4) {
                        return None;
                    }
                    let value = match instr.op1_kind() {
                        OpKind::Register => {
                            let reg = instr.op1_register();
                            // (Not AH to BH, nor a segment register.)
                            if !(reg.is_gpr32()
                                || reg.is_gpr16()
                                || matches!(
                                    reg,
                                    Register::AL | Register::CL | Register::DL | Register::BL
                                ))
                            {
                                return None;
                            }
                            Value::Reg(reg.full_register32().number() as u8)
                        }
                        _ => Value::Imm(instr.immediate(1) as u32),
                    };
                    to.disp = to.at(|r| steps[r as usize]);
                    store = Some((to, size, value));
                    continue;
                }
                Mnemonic::Mov if instr.op1_kind() == OpKind::Memory => {
                    let reg = dword(instr.op0_register())?;
                    if load.is_some() || store.is_some() {
                        return None;
                    }
                    load = Some((reg, address(instr, &flat)?));
                    continue;
                }
                Mnemonic::Cmp => {
                    let reg = dword(instr.op0_register())?;
                    let limit = match immediate(instr, 1) {
                        Some(v) => Value::Imm(v),
                        None if instr.op1_kind() == OpKind::Register => {
                            Value::Reg(dword(instr.op1_register())?)
                        }
                        None => return None,
                    };
                    flags.push(Flags::Cmp(reg, limit));
                    compared = Some((reg, limit));
                    continue;
                }
                Mnemonic::Lea if !instr.has_segment_prefix() => {
                    // A register plus a constant.
                    let reg = dword(instr.op0_register())?;
                    let own = instr.memory_base() == instr.op0_register()
                        && instr.memory_index() == Register::None;
                    if !own {
                        return None;
                    }
                    (reg, instr.memory_displacement32(), None)
                }
                Mnemonic::Add | Mnemonic::Sub if instr.op0_kind() == OpKind::Register => {
                    let (reg, v) = (dword(instr.op0_register())?, immediate(instr, 1)?);
                    if instr.mnemonic() == Mnemonic::Add {
                        (reg, v, Some(Flags::Add(reg, v)))
                    } else {
                        (reg, v.wrapping_neg(), Some(Flags::Sub(reg, v)))
                    }
                }
                Mnemonic::Inc if instr.op0_kind() == OpKind::Register => {
                    let reg = dword(instr.op0_register())?;
                    (reg, 1, Some(Flags::Inc(reg)))
                }
                Mnemonic::Dec if instr.op0_kind() == OpKind::Register => {
                    let reg = dword(instr.op0_register())?;
                    (reg, 1u32.wrapping_neg(), Some(Flags::Dec(reg)))
                }
                _ => return None,
            };
            let (reg, by, sets) = step;
            // (A register steps once, before it is compared.)
            if by == 0 || std::mem::replace(&mut steps[reg as usize], by) != 0 {
                return None;
            }
            if let Some(sets) = sets {
                flags.push(sets);
                compared = Some((reg, Value::Imm(0)));
            }
        }
        let (to, size, value) = store?;
        let (counter, limit) = compared?;
        let stays = |v: Value| match v {
            Value::Reg(r) => steps[r as usize] == 0 && load.is_none_or(|(loaded, _)| loaded != r),
            Value::Imm(_) => true,
        };
        // Every comparison is of a register that stepped, before it, with a
        // value that stays.
        let mut stepped = [false; 8];
        for f in &flags {
            match *f {
                Flags::Cmp(r, v) => {
                    // (LEA's step has no entry of its own: only one that is
                    // known to come first counts.)
                    if !stepped[r as usize] || !stays(v) {
                        return None;
                    }
                }
                Flags::Add(r, _) | Flags::Sub(r, _) | Flags::Inc(r) | Flags::Dec(r) => {
                    stepped[r as usize] = true;
                }
            }
        }
        let by = steps[counter as usize];
        // The end: a counter that a step takes to its limit, by 1 or by a
        // step the distance is a multiple of (`left`), or upwards to one
        // that it is compared with.
        let is_cmp = matches!(flags.last(), Some(Flags::Cmp(..)));
        if goes_on != While::Not && (!is_cmp || by as i32 <= 0) {
            return None;
        }
        // The value: a register that stays, or the one loaded.
        let loaded = match (load, value) {
            (Some((reg, from)), Value::Reg(r)) if reg == r => {
                // An address that stays, and a register for nothing else.
                let stays = |r: Option<u8>| r.is_none_or(|r| steps[r as usize] == 0 && r != reg);
                if steps[reg as usize] != 0
                    || !stays(from.base)
                    || !stays(from.index.map(|(i, _)| i))
                    || to.uses(reg)
                {
                    return None;
                }
                true
            }
            (Some(_), _) => return None,
            (None, _) => false,
        };
        if !loaded && !stays(value) {
            return None;
        }
        // Each iteration writes the element after or before the last.
        let mut moves = to.base.map_or(0, |r| steps[r as usize]);
        if let Some((i, scale)) = to.index {
            moves = moves.wrapping_add(steps[i as usize].wrapping_mul(scale));
        }
        let down = moves == (size as u32).wrapping_neg();
        if !down && moves != size as u32 {
            return None;
        }
        Some(FillLoop {
            to,
            size,
            value,
            load,
            steps,
            down,
            flags,
            counter,
            limit,
            goes_on,
        })
    }

    /// Whether the counter goes up, and how far it is from its limit at
    /// least with `MIN_LEFT` iterations left: what the code asks before it
    /// calls `run`.
    pub fn gate(&self) -> (bool, u32) {
        let by = self.steps[self.counter as usize] as i32;
        (by > 0, by.unsigned_abs().saturating_mul(MIN_LEFT))
    }

    /// The iterations left, the one after which the loop ends too, with
    /// the counter at `counter` and its limit `limit`. 1 where that isn't
    /// worked out.
    fn left(&self, counter: u32, limit: u32) -> u32 {
        let by = self.steps[self.counter as usize] as i32;
        let each = by.unsigned_abs();
        let away = if by > 0 {
            limit.wrapping_sub(counter)
        } else {
            counter.wrapping_sub(limit)
        };
        let left = match self.goes_on {
            While::Not => away.is_multiple_of(each).then_some(away / each),
            While::Below => (counter < limit).then(|| away.div_ceil(each)),
            While::Less => ((counter as i32) < limit as i32).then(|| away.div_ceil(each)),
        };
        left.unwrap_or(1).max(1)
    }

    /// Do as many of the iterations as go at once, of `count` instructions
    /// each, at the loop's start: all but what they do to the flags, which
    /// it returns.
    fn run(&self, cpu: &mut Cpu, count: u32) -> Done {
        let reg = |cpu: &Cpu, r: u8| cpu.gpr[r as usize];
        let of = |cpu: &Cpu, v: Value| match v {
            Value::Reg(r) => reg(cpu, r),
            Value::Imm(v) => v,
        };
        if *cpu.bus.observe.on {
            return Done::None;
        }
        let left = self.left(reg(cpu, self.counter), of(cpu, self.limit));
        // The elements in the page, which the last iteration is not among.
        let size = self.size as u32;
        let lin = self.to.at(|r| reg(cpu, r));
        let at = lin & 0xFFF;
        let in_page = if at + size > 0x1000 {
            0
        } else if self.down {
            at / size + 1
        } else {
            (0x1000 - at) / size
        };
        let n = in_page.min(left - 1);
        if n < MIN_RUN {
            return Done::None;
        }
        let user = cpu.user();
        let Some(phys) = cpu.translated_for(lin, true, user) else {
            return Done::None;
        };
        let (value, from) = match self.load {
            None => (of(cpu, self.value), None),
            Some((_, from)) => {
                // (The address stays the same, and so would the answer at
                // the next iteration: the value goes on in the next page,
                // or the page written has the same place in the TLB, which
                // it takes at each store. Only a page not read yet will be
                // in the TLB then.)
                let lin = from.at(|r| reg(cpu, r));
                if lin & 0xFFF > 0x1000 - 4 {
                    return Done::Miss;
                }
                let Some(from) = cpu.translated(lin, user) else {
                    return Done::Miss;
                };
                if !cpu.bus.is_plain_ram(from as usize, 4) {
                    return Done::Miss;
                }
                (cpu.bus.ram_read::<4>(from as usize), Some(from as usize))
            }
        };
        let first = |n: u32| if self.down { phys - (n - 1) * size } else { phys } as usize;
        let len = |n: u32| (n * size) as usize;
        let ram = cpu.bus.is_plain_ram(first(n), len(n));
        if ram && !cpu.bus.holds_no_code(first(n), len(n)) {
            return Done::Miss;
        }
        if ram && from.is_some_and(|f| f < first(n) + len(n) && first(n) < f + 4) {
            // It writes over the value.
            return Done::Miss;
        }
        if !ram && !cpu.bus.in_lfb(first(n), len(n)) {
            return Done::Miss;
        }
        if !ram && cpu.bus.toadforce_queued() {
            // The first write runs the commands that wait for the card,
            // and with them the next timer event may come sooner than the
            // deadline below: the code's own store runs them.
            return Done::None;
        }
        // The iterations that end before the timer deadline with the bus
        // time of their writes, and leave the next one room, so that no
        // store of theirs and none of its checks comes near it.
        let clock = &cpu.bus.clock;
        let room = clock
            .deadline
            .saturating_sub(clock.icount + count as u64 + NEAR_DEADLINE + 1)
            .min(1 << 32)
            << 16;
        let (pending, each) = if ram {
            (0, 0)
        } else {
            cpu.bus.lfb_write_time(size as usize)
        };
        let fit = room.saturating_sub(pending) / (((count as u64) << 16) + each);
        let n = n.min(fit.min(u32::MAX as u64) as u32);
        if n < MIN_RUN {
            return Done::None;
        }
        if ram {
            cpu.bus
                .fill_elements(first(n), n as usize, size as usize, value);
        } else if !cpu.bus.fill_lfb(first(n), n as usize, size as usize, value) {
            return Done::Miss;
        }
        cpu.bus.clock.icount += n as u64 * count as u64;
        if !ram {
            // The last write was an iteration ago.
            cpu.bus.activity.bus_time((n as u64 - 1) * count as u64);
        }
        // The flags of the last of them, each from the register's value
        // before its step in it.
        let before = |r: u8| reg(cpu, r).wrapping_add(self.steps[r as usize].wrapping_mul(n - 1));
        let mut set = None;
        for f in &self.flags {
            // (INC and DEC leave CF alone.)
            let keep = |f: u32| {
                let old = set.unwrap_or(Carry::Before);
                match old {
                    Carry::Before => Carry::Kept(f & !alu::CF),
                    Carry::Kept(_) => Carry::Kept(f & !alu::CF),
                    Carry::Set(v) => Carry::Set(f & !alu::CF | v & alu::CF),
                }
            };
            set = Some(match *f {
                Flags::Add(r, v) => Carry::Set(alu::add(4, before(r), v, false).1),
                Flags::Sub(r, v) => Carry::Set(alu::sub(4, before(r), v, false).1),
                Flags::Inc(r) => keep(alu::add(4, before(r), 1, false).1),
                Flags::Dec(r) => keep(alu::sub(4, before(r), 1, false).1),
                Flags::Cmp(r, v) => {
                    let after = before(r).wrapping_add(self.steps[r as usize]);
                    Carry::Set(alu::sub(4, after, of(cpu, v), false).1)
                }
            });
        }
        for (r, by) in self.steps.iter().enumerate() {
            cpu.gpr[r] = cpu.gpr[r].wrapping_add(by.wrapping_mul(n));
        }
        if let Some((r, _)) = self.load {
            cpu.gpr[r as usize] = value;
        }
        Done::Some {
            n,
            phys,
            flags: set.unwrap_or(Carry::Before),
            ram,
        }
    }
}

/// The arithmetic flags after some iterations: as before them, all but CF,
/// or all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carry {
    Before,
    Kept(u32),
    Set(u32),
}

/// What `FillLoop::run` did.
enum Done {
    /// Nothing this time: the next iteration may find more to do.
    None,
    /// Nothing, as this memory isn't one it writes or loads the value from,
    /// which the next iterations would find too.
    Miss,
    /// `n` iterations, the first at `phys`.
    Some {
        n: u32,
        phys: u32,
        flags: Carry,
        ram: bool,
    },
}

/// Do iterations of the loop that `data` is, at its start with the
/// arithmetic flags in `flags`: those they leave, and where in a card's
/// frame buffer they wrote.
pub fn run(
    cpu: &mut Cpu,
    ctx: &mut JitCtx,
    data: &mut BlockData,
    flags: u32,
) -> (u32, Option<u32>) {
    let count = data.count() as u32;
    let Some(fill) = &data.fill else {
        return (flags, None);
    };
    match fill.run(cpu, count) {
        Done::None => (flags, None),
        Done::Miss => {
            data.fill_skip = SKIP;
            (flags, None)
        }
        Done::Some {
            n,
            phys,
            flags: set,
            ram,
        } => {
            ctx.calls.fills += 1;
            ctx.calls.filled += n as u64;
            let flags = match set {
                Carry::Before => flags,
                Carry::Kept(f) => f | flags & alu::CF,
                Carry::Set(f) => f,
            };
            (flags, (!ram).then_some(phys))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::{Decoder, DecoderOptions};

    /// The loop that `code` at 1000h is, with every segment flat.
    fn of(code: &[u8]) -> Option<FillLoop> {
        let decoder = Decoder::with_ip(32, code, 0x1000, DecoderOptions::NONE);
        let instrs: Vec<_> = decoder.into_iter().collect();
        FillLoop::from_code(&instrs, 0x1000, |_| true)
    }

    /// MOV EBP,[ESP+14h]; MOV [EAX],EBP; ADD EAX,4; DEC EDX; JNE: No One
    /// Lives Forever's.
    const NOLF: [u8; 12] = [
        0x8B, 0x6C, 0x24, 0x14, 0x89, 0x28, 0x83, 0xC0, 0x04, 0x4A, 0x75, 0xF4,
    ];

    #[test]
    fn a_loop_that_loads_its_value_each_time_is_a_fill() {
        let fill = of(&NOLF).expect("a fill");
        assert_eq!((fill.counter, fill.limit, fill.size), (2, Value::Imm(0), 4));
        assert_eq!(
            fill.load.map(|(reg, from)| (reg, from.disp)),
            Some((5, 0x14))
        );
        assert_eq!(fill.gate(), (false, MIN_LEFT));
        assert_eq!((fill.left(100, 0), fill.left(1, 0)), (100, 1));
        // A counter of 0 goes round 2^32 times: not worked out.
        assert_eq!(fill.left(0, 0), 1);
    }

    #[test]
    fn a_store_before_its_step_and_after_it_have_their_own_first_address() {
        // MOV [EDI+ECX*2],AX; INC ECX; CMP ECX,ESI; JL.
        let fill = of(&[0x66, 0x89, 0x04, 0x4F, 0x41, 0x3B, 0xCE, 0x7C, 0xF7]).expect("a fill");
        assert_eq!(
            (fill.to.disp, fill.size, fill.gate()),
            (0, 2, (true, MIN_LEFT))
        );
        assert_eq!(
            (fill.left(2, 10), fill.left(10, 10), fill.left(11, 10)),
            (8, 1, 1)
        );
        assert_eq!(fill.left(-3i32 as u32, 10), 13);
        // ADD EDI,4; MOV [EDI-4],EAX; CMP EDI,ESI; JB.
        let fill =
            of(&[0x83, 0xC7, 0x04, 0x89, 0x47, 0xFC, 0x3B, 0xFE, 0x72, 0xF6]).expect("a fill");
        assert_eq!(fill.to.disp, 0);
        // (A distance that isn't a multiple of the step.)
        assert_eq!((fill.left(0x100, 0x10A), fill.left(0x100, 0x100)), (3, 1));
    }

    #[test]
    fn other_loops_are_not_fills() {
        let not = |code: &[u8], why: &str| assert_eq!(of(code), None, "{why}");
        // MOV [EAX],EBP; ADD EAX,8; DEC EDX; JNE.
        not(
            &[0x89, 0x28, 0x83, 0xC0, 0x08, 0x4A, 0x75, 0xF8],
            "leaves gaps",
        );
        // MOV [EAX],EDX; ADD EAX,4; DEC EDX; JNE.
        not(
            &[0x89, 0x10, 0x83, 0xC0, 0x04, 0x4A, 0x75, 0xF8],
            "stores its counter",
        );
        // MOV EBP,[EAX]; MOV [EAX],EBP; ADD EAX,4; DEC EDX; JNE.
        not(
            &[0x8B, 0x28, 0x89, 0x28, 0x83, 0xC0, 0x04, 0x4A, 0x75, 0xF6],
            "loads others",
        );
        // MOV [EAX],AH; INC EAX; DEC EDX; JNE.
        not(
            &[0x88, 0x20, 0x40, 0x4A, 0x75, 0xFA],
            "stores a part of its address",
        );
        // MOV [EAX],EBP; ADD EAX,4; DEC EDX; JNS.
        not(
            &[0x89, 0x28, 0x83, 0xC0, 0x04, 0x4A, 0x79, 0xF8],
            "ends below 0",
        );
        // MOV [EAX],EBP; ADD EAX,4; CMP EAX,EDX; JNE one instruction in.
        not(
            &[0x89, 0x28, 0x83, 0xC0, 0x04, 0x3B, 0xC2, 0x75, 0xF9],
            "starts elsewhere",
        );
        // DEC EDX; ADD EAX,4; MOV [EAX],EBP; JNE: the flags are ADD's.
        let fill = of(&[0x4A, 0x83, 0xC0, 0x04, 0x89, 0x28, 0x75, 0xF8]).expect("a fill");
        assert_eq!((fill.counter, fill.gate()), (0, (true, 4 * MIN_LEFT)));
    }
}
