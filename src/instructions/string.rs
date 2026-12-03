//! String instructions and their REP/REPE/REPNE prefixes, with 16 or 32-bit
//! addressing (SI/DI/CX or ESI/EDI/ECX).
//!
//! Each iteration commits its index and count updates only after its
//! memory accesses succeeded, so a fault leaves the registers at the
//! faulting iteration and re-executing the instruction resumes there.

use iced_x86::{Instruction, OpKind, Register};

use super::operand::mem_seg;
use crate::cpu::{Access, Cpu, CpuFlags, CpuResult, MemRef, Seg};
use crate::ide::ChannelId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrOp {
    Movs,
    Cmps,
    Scas,
    Lods,
    Stos,
    Ins,
    Outs,
}

/// True when the instruction uses 32-bit addressing (ESI/EDI/ECX).
fn addr32(instr: &Instruction) -> bool {
    (0..instr.op_count()).any(|i| {
        matches!(
            instr.op_kind(i),
            OpKind::MemorySegESI | OpKind::MemorySegEDI | OpKind::MemoryESEDI
        )
    })
}

/// The accumulator of an operand size: AL, AX or EAX.
fn accumulator(size: u8) -> Register {
    match size {
        1 => Register::AL,
        2 => Register::AX,
        _ => Register::EAX,
    }
}

/// Addressing of one string instruction.
struct Addr {
    mask: u32,
    delta: u32,
    src_seg: Seg,
}

impl Addr {
    fn get(&self, cpu: &Cpu, reg: Register) -> u32 {
        cpu.reg(reg) & self.mask
    }

    /// Step SI/ESI or DI/EDI by the operand size in the direction DF says.
    fn step(&self, cpu: &mut Cpu, reg: Register) {
        let full = cpu.reg(reg);
        let next = full.wrapping_add(self.delta);
        cpu.set_reg(reg, (full & !self.mask) | (next & self.mask));
    }

    /// Step SI/ESI or DI/EDI by `n` elements, as `n` steps do.
    fn skip(&self, cpu: &mut Cpu, reg: Register, n: u32) {
        let full = cpu.reg(reg);
        let next = full.wrapping_add(self.delta.wrapping_mul(n));
        cpu.set_reg(reg, (full & !self.mask) | (next & self.mask));
    }
}

/// How many of `max` elements of `size` bytes an access at `seg:off` on
/// (down with `backward`) reaches without a fault through the segment or
/// the addressing, and without leaving the page the first is in. 0 where
/// the first can't go without the checks of an iteration.
#[allow(clippy::too_many_arguments)]
fn span(cpu: &Cpu, seg: Seg, off: u32, size: u32, max: u32, backward: bool, mask: u32, write: bool) -> u32 {
    use crate::cpu::layout::{RIGHT_READ, RIGHT_WRITE};
    let c = cpu.seg_cache(seg);
    let need = if write { RIGHT_WRITE } else { RIGHT_READ };
    let last = off.wrapping_add(size - 1);
    if c.rights & need == 0 || last < off || last > mask || off < c.lo || last > c.hi {
        return 0;
    }
    let in_page = c.base.wrapping_add(off) & 0xFFF;
    if in_page > 0x1000 - size {
        return 0;
    }
    let shift = size.trailing_zeros();
    let (by_limit, by_page) = if backward {
        (((off - c.lo) >> shift) + 1, (in_page >> shift) + 1)
    } else {
        (((mask.min(c.hi) - last) >> shift) + 1, (0x1000 - in_page) >> shift)
    };
    max.min(by_limit).min(by_page)
}

/// Element `k` of a run in one page from the checked first one, `delta`
/// bytes apart.
fn element(first: MemRef, delta: u32, k: u32) -> MemRef {
    let step = delta.wrapping_mul(k);
    MemRef { lin: first.lin.wrapping_add(step), phys: first.phys.wrapping_add(step), ..first }
}

/// What `bulk` did.
enum Bulk {
    /// These iterations.
    Done(u32),
    /// None: the next goes on its own.
    One,
}

/// The iterations of a REP MOVS or STOS from here on that stay in the pages
/// and segment limits their first elements are in, done at once: they are
/// the iterations one at a time would do, with the first one's checks and
/// page walks (the others' go through the TLB as they did, changing
/// nothing). In plain RAM, the elements are moved together, and so are
/// moves from plain RAM and stores into the VGA's planes, the linear
/// frame buffer or a VESA mode's window at A0000h; elsewhere one by one
/// through the bus, as each iteration would. With `to_deadline`, a run
/// through video memory ends at the element whose bus time passes the
/// timer deadline at the latest (`Bus::video_elements_to_deadline`), so
/// the instruction stops after the element it would stop after one at a
/// time (`repeated`).
fn bulk(
    cpu: &mut Cpu,
    op: StrOp,
    size: u8,
    a: &Addr,
    count: u32,
    to_deadline: bool,
) -> CpuResult<Bulk> {
    let backward = a.delta != size as u32;
    let bytes = size as u32;
    let di = a.get(cpu, Register::EDI);
    let mut n = span(cpu, Seg::ES, di, bytes, count, backward, a.mask, true);
    let si = a.get(cpu, Register::ESI);
    if op == StrOp::Movs {
        n = span(cpu, a.src_seg, si, bytes, n, backward, a.mask, false);
    }
    if n < 2 {
        return Ok(Bulk::One);
    }
    if to_deadline {
        n = n.min(video_run(cpu, op, size, a, n)?);
        if n < 2 {
            return Ok(Bulk::One);
        }
    }
    let len = (n * bytes) as usize;
    // The range from the first element's (up, or down).
    let range = |phys: u32| if backward { phys as usize + bytes as usize - len } else { phys as usize };
    match op {
        StrOp::Movs => {
            let src = cpu.mem_ref(a.src_seg, si, size, Access::Read)?;
            let dst = cpu.mem_ref(Seg::ES, di, size, Access::Write)?;
            let src_ram = cpu.bus.is_plain_ram(range(src.phys), len);
            if src_ram && cpu.bus.is_plain_ram(range(dst.phys), len) {
                cpu.bus.move_elements(src.phys as usize, dst.phys as usize, n as usize, size as usize, backward);
            } else if !(src_ram
                && (cpu.bus.move_to_vga(range(src.phys), range(dst.phys), len)
                    || cpu
                        .bus
                        .move_to_lfb(range(src.phys), range(dst.phys), len, size as usize)
                    || cpu.bus.move_to_vesa_window(
                        range(src.phys),
                        range(dst.phys),
                        len,
                        size as usize,
                    )
                    || cpu.bus.move_to_voodoo(
                        range(src.phys),
                        range(dst.phys),
                        len,
                        size as usize,
                        backward,
                    )))
            {
                for k in 0..n {
                    let value = cpu.mem_read(element(src, a.delta, k));
                    cpu.mem_write(element(dst, a.delta, k), value);
                }
            }
        }
        _ => {
            let dst = cpu.mem_ref(Seg::ES, di, size, Access::Write)?;
            let value = cpu.reg(accumulator(size));
            if cpu.bus.is_plain_ram(range(dst.phys), len) {
                cpu.bus.fill_elements(range(dst.phys), n as usize, size as usize, value);
            } else if !(cpu.bus.fill_vga(range(dst.phys), n as usize, size as usize, value)
                || cpu.bus.fill_lfb(range(dst.phys), n as usize, size as usize, value)
                || cpu
                    .bus
                    .fill_vesa_window(range(dst.phys), n as usize, size as usize, value))
            {
                for k in 0..n {
                    cpu.mem_write(element(dst, a.delta, k), value);
                }
            }
        }
    }
    if op == StrOp::Movs {
        a.skip(cpu, Register::ESI, n);
    }
    a.skip(cpu, Register::EDI, n);
    Ok(Bulk::Done(n))
}

/// The most of `n` elements a run of `bulk` from here on takes before the
/// timer deadline: all of them in plain RAM, which takes no bus time.
fn video_run(cpu: &mut Cpu, op: StrOp, size: u8, a: &Addr, n: u32) -> CpuResult<u32> {
    let len = (n * size as u32) as usize;
    let plain = |cpu: &Cpu, m: MemRef| {
        let first = if a.delta != size as u32 { m.phys as usize + size as usize - len } else { m.phys as usize };
        cpu.bus.is_plain_ram(first, len)
    };
    // The checks in the order `bulk` makes them, which an iteration
    // makes again.
    let src_ram = if op == StrOp::Movs {
        let si = a.get(cpu, Register::ESI);
        let src = cpu.mem_ref(a.src_seg, si, size, Access::Read)?;
        plain(cpu, src)
    } else {
        true
    };
    let dst = cpu.mem_ref(Seg::ES, a.get(cpu, Register::EDI), size, Access::Write)?;
    if src_ram && plain(cpu, dst) {
        return Ok(n);
    }
    Ok(cpu.bus.video_elements_to_deadline(size as usize, !src_ram).unwrap_or(n))
}

/// How many of the iterations of a REPE or REPNE CMPS or SCAS from here
/// on, in plain RAM in the pages and segment limits their first elements
/// are in, go on to the next (REPE: the elements equal, REPNE: not equal),
/// skipped at once: they change only the indexes, the count and the
/// flags, which the iteration after them sets again. They are the
/// iterations one at a time would do, with the first one's checks and
/// page walks, as in `bulk`. The last element of the run is left for an
/// iteration of its own, which sets the flags. None where the elements
/// aren't in plain RAM: the rest go one at a time.
fn scan(
    cpu: &mut Cpu,
    op: StrOp,
    size: u8,
    a: &Addr,
    count: u32,
    repe: bool,
) -> CpuResult<Option<u32>> {
    let backward = a.delta != size as u32;
    let bytes = size as u32;
    let cmps = op == StrOp::Cmps;
    let di = a.get(cpu, Register::EDI);
    let mut n = span(cpu, Seg::ES, di, bytes, count, backward, a.mask, false);
    let si = a.get(cpu, Register::ESI);
    if cmps {
        n = span(cpu, a.src_seg, si, bytes, n, backward, a.mask, false);
    }
    if n < 2 {
        return Ok(Some(0));
    }
    let len = (n * bytes) as usize;
    let range = |phys: u32| {
        if backward {
            phys as usize + bytes as usize - len
        } else {
            phys as usize
        }
    };
    // The source's checks before the destination's, as an iteration's.
    let src = cmps
        .then(|| cpu.mem_ref(a.src_seg, si, size, Access::Read))
        .transpose()?;
    let dst = cpu.mem_ref(Seg::ES, di, size, Access::Read)?;
    let plain = |phys: u32| cpu.bus.is_plain_ram(range(phys), len);
    if !plain(dst.phys) || src.is_some_and(|s| !plain(s.phys)) {
        return Ok(None);
    }
    let bus = &cpu.bus;
    let ram = bus.ram();
    let at = |p: usize| match size {
        1 => bus.ram_read::<1>(p),
        2 => bus.ram_read::<2>(p),
        _ => bus.ram_read::<4>(p),
    };
    let value = cpu.reg(accumulator(size));
    let mut k = 0;
    if let (Some(s), true, false) = (src, repe, backward) {
        // REPE CMPS going up, the common case (a frame compared with the
        // last one): the elements before the first byte that differs.
        let x = &ram[s.phys as usize..][..len];
        let y = &ram[dst.phys as usize..][..len];
        let same = if x == y {
            len
        } else {
            x.iter().zip(y).position(|(p, q)| p != q).unwrap_or(len)
        };
        k = (same as u32 / bytes).min(n - 1);
    }
    while k < n - 1 {
        let step = a.delta.wrapping_mul(k);
        let y = at(dst.phys.wrapping_add(step) as usize);
        let x = match src {
            Some(s) => at(s.phys.wrapping_add(step) as usize),
            None => value,
        };
        if (x == y) != repe {
            break;
        }
        k += 1;
    }
    if cmps {
        a.skip(cpu, Register::ESI, k);
    }
    a.skip(cpu, Register::EDI, k);
    Ok(Some(k))
}

/// The iterations of a REP INSW or INSD going up from here on that read
/// the data port of IDE channel `id` while its hard disk has that many
/// words of a block left to give, into plain RAM in the page and segment
/// limit the first element is in, done at once (`Bus::ide_read_run`). The
/// disk's state changes only with the block's last word, so this is what
/// the iterations one at a time do.
fn ins_run(cpu: &mut Cpu, id: ChannelId, size: u8, a: &Addr, count: u32) -> CpuResult<Bulk> {
    let max = count.min((cpu.bus.ide_data_run(id) / size as usize) as u32);
    if max < 2 {
        return Ok(Bulk::One);
    }
    let di = a.get(cpu, Register::EDI);
    let n = span(cpu, Seg::ES, di, size as u32, max, false, a.mask, true);
    if n < 2 {
        return Ok(Bulk::One);
    }
    cpu.check_io(id.base(), size)?;
    let dst = cpu.mem_ref(Seg::ES, di, size, Access::Write)?;
    let (phys, len) = (dst.phys as usize, (n * size as u32) as usize);
    if !cpu.bus.is_plain_ram(phys, len) {
        return Ok(Bulk::One);
    }
    cpu.bus.ide_read_run(id, phys, n as usize, size);
    a.skip(cpu, Register::EDI, n);
    Ok(Bulk::Done(n))
}

/// One iteration: the memory and port accesses, then the index updates.
fn iteration(cpu: &mut Cpu, op: StrOp, size: u8, a: &Addr) -> CpuResult {
    let (si, di) = (Register::ESI, Register::EDI);
    match op {
        StrOp::Movs => {
            let src = cpu.mem_ref(a.src_seg, a.get(cpu, si), size, Access::Read)?;
            let dst = cpu.mem_ref(Seg::ES, a.get(cpu, di), size, Access::Write)?;
            let value = cpu.mem_read(src);
            cpu.mem_write(dst, value);
            a.step(cpu, si);
            a.step(cpu, di);
        }
        StrOp::Stos => {
            let dst = cpu.mem_ref(Seg::ES, a.get(cpu, di), size, Access::Write)?;
            let value = cpu.reg(accumulator(size));
            cpu.mem_write(dst, value);
            a.step(cpu, di);
        }
        StrOp::Lods => {
            let src = cpu.mem_ref(a.src_seg, a.get(cpu, si), size, Access::Read)?;
            let value = cpu.mem_read(src);
            cpu.set_reg(accumulator(size), value);
            a.step(cpu, si);
        }
        StrOp::Cmps => {
            let src = cpu.mem_ref(a.src_seg, a.get(cpu, si), size, Access::Read)?;
            let dst = cpu.mem_ref(Seg::ES, a.get(cpu, di), size, Access::Read)?;
            let (x, y) = (cpu.mem_read(src), cpu.mem_read(dst));
            cpu.alu_sub(size, x, y, false);
            a.step(cpu, si);
            a.step(cpu, di);
        }
        StrOp::Scas => {
            let dst = cpu.mem_ref(Seg::ES, a.get(cpu, di), size, Access::Read)?;
            let (x, y) = (cpu.reg(accumulator(size)), cpu.mem_read(dst));
            cpu.alu_sub(size, x, y, false);
            a.step(cpu, di);
        }
        StrOp::Ins => {
            let port = cpu.dx();
            cpu.check_io(port, size)?;
            let dst = cpu.mem_ref(Seg::ES, a.get(cpu, di), size, Access::Write)?;
            let value = match size {
                1 => cpu.bus.io_read(port) as u32,
                _ => cpu.bus.io_read_wide(port, size),
            };
            cpu.mem_write(dst, value);
            a.step(cpu, di);
        }
        StrOp::Outs => {
            let port = cpu.dx();
            cpu.check_io(port, size)?;
            let src = cpu.mem_ref(a.src_seg, a.get(cpu, si), size, Access::Read)?;
            let value = cpu.mem_read(src);
            match size {
                1 => cpu.bus.io_write(port, value as u8),
                _ => cpu.bus.io_write_wide(port, value, size),
            }
            a.step(cpu, si);
        }
    }
    Ok(())
}

/// REP string instructions of up to this many elements take the time of
/// one instruction, as the recompiler runs them inline
/// (`dynrec::translate`); longer ones take an instruction's time for each
/// element, as in DOSBox, so a loop of full-screen copies and fills takes
/// the time the copies do, not that of the few instructions around them.
pub(crate) const REP_ONE_INSTRUCTION: u32 = 16;

pub fn string(cpu: &mut Cpu, instr: &Instruction, op: StrOp, size: u8) -> CpuResult {
    if !instr.has_repe_prefix() && !instr.has_repne_prefix() {
        return repeated(cpu, instr, op, size);
    }
    let counter = if addr32(instr) { Register::ECX } else { Register::CX };
    let count = cpu.reg(counter);
    let result = repeated(cpu, instr, op, size);
    if count > REP_ONE_INSTRUCTION {
        let done = count.wrapping_sub(cpu.reg(counter));
        cpu.bus.clock.icount += done.saturating_sub(1) as u64;
    }
    result
}

/// The string instruction, with its REP prefix's iterations.
fn repeated(cpu: &mut Cpu, instr: &Instruction, op: StrOp, size: u8) -> CpuResult {
    let a32 = addr32(instr);
    let addr = Addr {
        mask: if a32 { 0xFFFF_FFFF } else { 0xFFFF },
        delta: if cpu.get_cpu_flag(CpuFlags::DF) { (size as u32).wrapping_neg() } else { size as u32 },
        // The source segment can be overridden; the destination is ES.
        src_seg: mem_seg(instr),
    };

    let repe = instr.has_repe_prefix();
    let repne = instr.has_repne_prefix();
    if !repe && !repne {
        return iteration(cpu, op, size, &addr);
    }

    let counter = if a32 { Register::ECX } else { Register::CX };
    let compares = matches!(op, StrOp::Cmps | StrOp::Scas);
    // Traced (TF), the single-step trap follows every iteration, and comes
    // back to the instruction while iterations remain.
    let traced = cpu.get_cpu_flag(CpuFlags::TF);
    let bulky = !traced && cpu.string_bulk && matches!(op, StrOp::Movs | StrOp::Stos);
    let mut scans = !traced && cpu.string_bulk && compares;
    // The IDE channel of a REP INSW or INSD going up from its data port,
    // whose blocks can go at once (DX stays put).
    let forward = addr.delta == size as u32;
    let ins_ide = (!traced && cpu.string_bulk && op == StrOp::Ins && size > 1 && forward)
        .then(|| cpu.bus.ide_data_port(cpu.dx()))
        .flatten();
    // A long REP MOVS or STOS into video memory takes the card's bus time
    // (`bus::video_bus`), 7.7 ms for 64,000 bytes into mode 13h on a VLB
    // card. Once that time passes the deadline, the instruction stops
    // between two iterations, where the real CPU takes an interrupt, and
    // the execution loop comes back to it for the rest (#2885). Without a
    // charge, nothing changes: the iterations go on as one instruction.
    // Only a REP that the recompiler leaves to this handler stops, one of
    // more than `REP_ONE_INSTRUCTION` elements: it runs shorter ones to
    // the end (`dynrec::translate`). The reads of a MOVS from video
    // memory are charged as they go, not with the next write.
    let yields = matches!(op, StrOp::Movs | StrOp::Stos) && cpu.reg(counter) > REP_ONE_INSTRUCTION;
    if yields {
        cpu.bus.charge_video_reads();
    }
    let stalled = cpu.bus.clock.stalled;
    loop {
        let mut count = cpu.reg(counter);
        if count == 0 {
            return Ok(());
        }
        if yields {
            cpu.bus.charge_video_reads();
            if cpu.bus.clock.stalled != stalled && cpu.bus.clock.icount >= cpu.bus.clock.deadline {
                cpu.set_eip(cpu.eip().wrapping_sub(instr.len() as u32));
                // As an interrupt between two iterations leaves it in the
                // flags it saves: the instruction breakpoints at the REP
                // don't stop it again when it goes on.
                if cpu.code_breakpoints() {
                    cpu.set_cpu_flag(CpuFlags::RF, true);
                }
                return Ok(());
            }
        }
        if bulky {
            match bulk(cpu, op, size, &addr, count, yields)? {
                Bulk::Done(n) => {
                    cpu.set_reg(counter, count - n);
                    continue;
                }
                Bulk::One => {}
            }
        }
        if let Some(id) = ins_ide {
            match ins_run(cpu, id, size, &addr, count)? {
                Bulk::Done(n) => {
                    cpu.set_reg(counter, count - n);
                    continue;
                }
                Bulk::One => {}
            }
        }
        if scans {
            match scan(cpu, op, size, &addr, count, repe)? {
                Some(n) => {
                    count -= n;
                    cpu.set_reg(counter, count);
                }
                // Video memory, ROM: no use looking again each element.
                None => scans = false,
            }
        }
        iteration(cpu, op, size, &addr)?;
        cpu.set_reg(counter, count - 1);
        if compares {
            let zf = cpu.get_cpu_flag(CpuFlags::ZF);
            if (repe && !zf) || (repne && zf) {
                return Ok(());
            }
        }
        if traced && count != 1 {
            cpu.set_eip(cpu.eip().wrapping_sub(instr.len() as u32));
            return Ok(());
        }
    }
}
