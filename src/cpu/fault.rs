//! CPU exceptions and interrupt delivery.
//!
//! An instruction that faults returns `Err(Fault)`. The execution loop then
//! puts EIP and ESP back to their values before the instruction (all other
//! state is committed only after the last point at which an instruction can
//! fault) and delivers the exception, so the handler sees the faulting
//! instruction's address, as on a 286 and later.

use std::collections::hash_map::Entry;
use std::num::NonZeroU8;
use super::seg::{
    Descriptor, INT_GATE16, INT_GATE32, TASK_GATE, TRAP_GATE16, TRAP_GATE32, is_null, rpl, sel_error,
};
use super::{Cpu, CpuFlags, CpuModel, Seg, SegCache};

/// The EXT bit of an error code: the fault happened while delivering an
/// event from outside the program (a hardware interrupt or an exception).
pub const EXT: u32 = 1;

/// DR6.BS: the debug exception was the single-step trap.
pub const DR6_BS: u32 = 0x4000;
/// DR6.BD: the debug exception was DR7.GD's, raised by a MOV that
/// reached a debug register.
const DR6_BD: u32 = 0x2000;
/// DR7.GD: a MOV to or from a debug register raises a debug exception
/// before it runs. The processor clears it as it enters a debug
/// exception's handler, so the handler can reach them: Intel SDM volume
/// 3, "Debug Control Register (DR7)".
const DR7_GD: u32 = 0x2000;

/// DR6's reserved bits that read as 1 (4-11 and 16-31), whatever was
/// written: Intel SDM volume 3, "Debug Status Register (DR6)". With
/// nothing set, DR6 reads FFFF0FF0h, its value at reset.
const DR6_ONES: u32 = 0xFFFF_0FF0;
/// DR7's reserved bits that read as 1 (10) and as 0 (11, 14 and 15):
/// Intel SDM volume 3, "Debug Control Register (DR7)". With no
/// breakpoint set, DR7 reads 400h, its value at reset.
const DR7_ONES: u32 = 0x0000_0400;
const DR7_ZEROS: u32 = 0x0000_C800;
/// Bit 12 of DR6 and of DR7, reserved, which reads as 0 on a Pentium and
/// later. An Intel486 keeps a 1 written there: Intel SDM volume 3,
/// "Differences in Debug Register DR6" and "Differences in Debug Register
/// DR7". The emulated 386 does as the 486 does.
const DR_BIT12: u32 = 0x0000_1000;

/// The debug register that MOV to or from DR`n` reaches: DR4 and DR5
/// are DR6 and DR7, as they are while CR4.DE is clear, and the
/// emulated CPU never sets it.
pub const fn debug_reg_index(n: usize) -> usize {
    match n & 7 {
        4 => 6,
        5 => 7,
        n => n,
    }
}

/// The instruction breakpoints DR7 `dr7` enables, a bit for each of DR0-DR3:
/// L or G set, R/W 00 (break on execution) and LEN 00, as an instruction
/// breakpoint must have.
pub const fn code_breakpoint_mask(dr7: u32) -> u32 {
    let mut mask = 0;
    let mut n = 0;
    while n < 4 {
        if dr7 >> (2 * n) & 3 != 0 && dr7 >> (16 + 4 * n) & 0xF == 0 {
            mask |= 1 << n;
        }
        n += 1;
    }
    mask
}

/// An exception: its vector and, for the exceptions that have one, the error
/// code pushed with it (protected mode only). Eight bytes, whose `kind` is
/// never 0, so a `CpuResult<()>` fits in a register and is 0 when it is
/// `Ok`: the handlers return one for every instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub vector: u8,
    /// `PLAIN` or `WITH_ERROR`.
    kind: NonZeroU8,
    code: u32,
}

const PLAIN: NonZeroU8 = NonZeroU8::new(1).unwrap();
const WITH_ERROR: NonZeroU8 = NonZeroU8::new(2).unwrap();

impl std::fmt::Debug for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fault").field("vector", &self.vector).field("error", &self.error()).finish()
    }
}

impl Fault {
    /// Divide error.
    pub const DE: Fault = Fault::new(0);
    /// Debug exception.
    pub const DB: Fault = Fault::new(1);
    /// Breakpoint (INT3).
    pub const BP: Fault = Fault::new(3);
    /// Overflow (INTO).
    pub const OF: Fault = Fault::new(4);
    /// BOUND range exceeded.
    pub const BR: Fault = Fault::new(5);
    /// Invalid opcode.
    pub const UD: Fault = Fault::new(6);
    /// Coprocessor not available.
    pub const NM: Fault = Fault::new(7);
    /// SIMD floating-point exception (Pentium III).
    pub const XM: Fault = Fault::new(19);

    pub const fn new(vector: u8) -> Self {
        Fault { vector, kind: PLAIN, code: 0 }
    }

    pub const fn with_error(vector: u8, error: u32) -> Self {
        Fault { vector, kind: WITH_ERROR, code: error }
    }

    /// The error code pushed with it, for the exceptions that have one.
    pub const fn error(&self) -> Option<u32> {
        if self.kind.get() == WITH_ERROR.get() { Some(self.code) } else { None }
    }

    /// Double fault.
    pub const fn df() -> Self {
        Fault::with_error(8, 0)
    }

    /// Invalid TSS.
    pub const fn ts(error: u32) -> Self {
        Fault::with_error(10, error)
    }

    /// Segment not present.
    pub const fn np(error: u32) -> Self {
        Fault::with_error(11, error)
    }

    /// Stack fault.
    pub const fn ss(error: u32) -> Self {
        Fault::with_error(12, error)
    }

    /// General protection fault.
    pub const fn gp(error: u32) -> Self {
        Fault::with_error(13, error)
    }

    /// Page fault.
    pub const fn pf(error: u32) -> Self {
        Fault::with_error(14, error)
    }

    /// Faults that make a fault during their delivery a double fault.
    fn contributory(&self) -> bool {
        matches!(self.vector, 0 | 10 | 11 | 12 | 13)
    }
}

/// An exception the CPU raised, as kept in `Cpu::exception_log`.
#[derive(Clone, Copy, Debug)]
pub struct ExceptionRecord {
    pub vector: u8,
    pub error: Option<u32>,
    /// Where it happened: the faulting instruction for faults.
    pub cs: u16,
    pub eip: u32,
    /// CR2 when it happened: the address of a page fault.
    pub cr2: u32,
    pub protected: bool,
    /// `Cpu::executed` when it happened.
    pub icount: u64,
}

/// Exceptions kept in `Cpu::exception_log`.
pub const EXCEPTION_LOG_LEN: usize = 64;
/// Places (CS:EIP) for each vector whose exceptions are written to the
/// emulator log, and the lines each place gets; later ones are only
/// counted. Systems raise many exceptions on purpose (Windows 9x: ARPL as
/// a breakpoint, the ports and IOPL-sensitive instructions it emulates in
/// virtual-8086 mode, pages it fills on demand from all over its code),
/// and these limits keep them from crowding out the rest.
const PLACES_LOGGED: u16 = 200;
const LINES_PER_PLACE: u8 = 3;

/// Mnemonic of an exception vector, as in #GP.
pub fn exception_name(vector: u8) -> &'static str {
    match vector {
        0 => "#DE",
        1 => "#DB",
        2 => "NMI",
        3 => "#BP",
        4 => "#OF",
        5 => "#BR",
        6 => "#UD",
        7 => "#NM",
        8 => "#DF",
        10 => "#TS",
        11 => "#NP",
        12 => "#SS",
        13 => "#GP",
        14 => "#PF",
        16 => "#MF",
        17 => "#AC",
        19 => "#XM",
        _ => "#??",
    }
}

/// Room for the values an interrupt or far call pushes: at most GS, FS, DS,
/// ES, SS, ESP, EFLAGS, CS, EIP and an error code, or the 31 parameters a
/// call gate copies plus SS, ESP, CS and EIP.
pub(crate) struct Frame {
    values: [u32; 36],
    len: usize,
}

impl Frame {
    pub(crate) fn new() -> Self {
        Self { values: [0; 36], len: 0 }
    }

    pub(crate) fn push(&mut self, value: u32) {
        self.values[self.len] = value;
        self.len += 1;
    }

    pub(crate) fn values(&self) -> &[u32] {
        &self.values[..self.len]
    }
}

/// Result of an operation that can raise an exception.
pub type CpuResult<T = ()> = Result<T, Fault>;

const _: () = assert!(size_of::<CpuResult>() == 8);

/// What raised an interrupt. Protected mode treats them differently: gate
/// privilege checks apply to software interrupts only, and external
/// interrupts set the EXT bit of error codes raised during delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntSource {
    /// An exception raised by the CPU.
    Exception,
    /// INT n, INT3 or INTO.
    Software,
    /// A hardware interrupt from the PIC.
    External,
}

impl Cpu {
    /// Enter the handler of interrupt `vector`. `EIP` is the return
    /// address: the faulting instruction for faults, the next instruction
    /// for traps and hardware interrupts. `error` is the error code
    /// exceptions push in protected mode. The handler runs: an interrupt
    /// or a debug exception ends a HLT (Intel SDM Vol. 2A, HLT). Whether
    /// the single-step trap of a HLT run with TF set comes before the halt
    /// or after an interrupt ends it, no source here says (#4023).
    pub fn deliver_interrupt(&mut self, vector: u8, source: IntSource, error: Option<u32>) -> CpuResult {
        if self.state == super::CpuState::Halted {
            self.state = super::CpuState::Running;
        }
        if self.pe() {
            // From virtual-8086 mode to the built-in monitor, whose level
            // 0 is Rust code (`v86mon`).
            if self.v86() && crate::v86mon::owns(self) {
                return crate::v86mon::event(self, vector, source, error);
            }
            self.deliver_pm(vector, source, error)
        } else {
            self.deliver_real(vector)
        }
    }

    /// Real mode: push the flags and the return address and jump through
    /// the interrupt vector table.
    fn deliver_real(&mut self, vector: u8) -> CpuResult {
        // The IVT at IDTR.base, four bytes per vector.
        let entry = vector as u32 * 4;
        if entry + 3 > self.idtr.limit as u32 {
            return Err(Fault::gp(entry + 2));
        }
        let addr = self.idtr.base.wrapping_add(entry);
        let target_ip = self.read_linear_u16(addr);
        let target_cs = self.read_linear_u16(addr.wrapping_add(2));

        let flags = self.flags16();
        let cs = self.cs();
        let ip = self.ip();
        self.push_sized(2, flags as u32)?;
        self.push_sized(2, cs as u32)?;
        self.push_sized(2, ip as u32)?;

        self.set_cpu_flag(CpuFlags::IF, false);
        self.set_cpu_flag(CpuFlags::TF, false);
        self.set_cpu_flag(CpuFlags::AC, false);
        self.load_seg_real(Seg::CS, target_cs);
        self.set_ip(target_ip);
        Ok(())
    }

    /// Protected mode: enter the handler through the interrupt or trap gate
    /// in the IDT, switching to the stack in the TSS for a handler at a
    /// more privileged level, or switch tasks through a task gate.
    fn deliver_pm(&mut self, vector: u8, source: IntSource, error: Option<u32>) -> CpuResult {
        let ext = if source == IntSource::Software { 0 } else { EXT };
        let idt_error = vector as u32 * 8 + 2 + ext;
        if vector as u32 * 8 + 7 > self.idtr.limit as u32 {
            return Err(Fault::gp(idt_error));
        }
        let entry = self.idtr.base.wrapping_add(vector as u32 * 8);
        let low = self.sys_read_u32(entry)? as u64;
        let high = self.sys_read_u32(entry.wrapping_add(4))? as u64;
        let gate = Descriptor(low | (high << 32));
        let typ = gate.typ();
        if gate.is_segment() || !matches!(typ, TASK_GATE | INT_GATE16 | TRAP_GATE16 | INT_GATE32 | TRAP_GATE32) {
            return Err(Fault::gp(idt_error));
        }
        // INT n, INT3 and INTO may only use gates of their privilege.
        if source == IntSource::Software && gate.dpl() < self.cpl {
            return Err(Fault::gp(idt_error));
        }
        if !gate.present() {
            return Err(Fault::np(idt_error));
        }
        if typ == TASK_GATE {
            return self.task_gate(gate.gate_selector(), super::task::Switch::Interrupt(error), ext);
        }

        let selector = gate.gate_selector();
        if is_null(selector) {
            return Err(Fault::gp(ext));
        }
        let mut desc = self.fetch_descriptor(selector, ext)?;
        let sel_err = sel_error(selector) | ext;
        if !desc.is_code() || desc.dpl() > self.cpl {
            return Err(Fault::gp(sel_err));
        }
        if !desc.present() {
            return Err(Fault::np(sel_err));
        }
        let size: u8 = if gate.is_32bit_system() { 4 } else { 2 };
        let offset = gate.gate_offset();
        if offset > desc.limit() {
            return Err(Fault::gp(ext));
        }
        let v86 = self.v86();
        let eflags = self.flags.bits();
        let (cs, eip) = (self.cs() as u32, self.eip);

        if !desc.conforming() && desc.dpl() < self.cpl {
            // To a more privileged handler, on the stack the TSS holds for
            // its level. From virtual-8086 mode that must be level 0, and
            // the real-mode segment registers are saved too.
            let new_cpl = desc.dpl();
            if v86 && new_cpl != 0 {
                return Err(Fault::gp(sel_err));
            }
            let (ss_sel, esp) = self.tss_stack(new_cpl, ext)?;
            let ss_cache = self.check_new_stack(ss_sel, new_cpl, ext)?;
            let mut frame = Frame::new();
            if v86 {
                for seg in [Seg::GS, Seg::FS, Seg::DS, Seg::ES] {
                    frame.push(self.seg_cache(seg).selector as u32);
                }
            }
            frame.push(self.ss() as u32);
            frame.push(self.esp());
            frame.push(eflags);
            frame.push(cs);
            frame.push(eip);
            if let Some(code) = error {
                frame.push(code);
            }
            let ss_fault = Fault::ss(sel_error(ss_sel) | ext);
            let sp = self.push_frame(&ss_cache, esp, size, frame.values(), ss_fault, new_cpl == 3)?;
            self.mark_accessed(selector, &mut desc)?;
            self.set_seg_cache(Seg::SS, ss_cache);
            self.set_esp(esp);
            self.set_stack_ptr(sp);
            if v86 {
                for seg in [Seg::GS, Seg::FS, Seg::DS, Seg::ES] {
                    self.set_seg_cache(seg, SegCache::null(0));
                }
            }
            let code32 = self.seg_cache(Seg::CS).attr & super::ATTR_DB != 0;
            self.load_cs_pm(selector, &mut desc, new_cpl)?;
            if crate::profile::any_active() && new_cpl == 0 {
                let cause = match source {
                    IntSource::Software => crate::profile::Cause::Int,
                    IntSource::Exception => crate::profile::Cause::Exception,
                    IntSource::External => crate::profile::Cause::Irq,
                };
                let mode = crate::profile::Mode::of(true, v86, code32);
                crate::profile::note_entry(mode, cs as u16, eip, cause, vector);
            }
        } else {
            if v86 {
                return Err(Fault::gp(sel_err));
            }
            // Same privilege level (or a conforming handler): the current
            // stack.
            let mut frame = Frame::new();
            frame.push(eflags);
            frame.push(cs);
            frame.push(eip);
            if let Some(code) = error {
                frame.push(code);
            }
            let ss_cache = *self.seg_cache(Seg::SS);
            let sp = self.stack_ptr();
            let sp = self.push_frame(&ss_cache, sp, size, frame.values(), Fault::ss(ext), self.cpl == 3)?;
            self.mark_accessed(selector, &mut desc)?;
            self.set_stack_ptr(sp);
            let cpl = self.cpl;
            self.load_cs_pm(selector, &mut desc, cpl)?;
        }
        self.eip = offset;
        self.flags.remove(CpuFlags::TF | CpuFlags::NT | CpuFlags::RF | CpuFlags::VM);
        if matches!(typ, INT_GATE16 | INT_GATE32) {
            self.flags.remove(CpuFlags::IF);
        }
        Ok(())
    }

    /// Check and write the values of a stack frame, the first value at the
    /// highest address, onto the stack `cache` describes, starting below
    /// `sp`. Returns the new stack pointer. Nothing is written unless every
    /// slot can be: a slot outside the segment raises `fault`, one on an
    /// unmapped page a page fault.
    pub(crate) fn push_frame(
        &mut self,
        cache: &SegCache,
        sp: u32,
        size: u8,
        values: &[u32],
        fault: Fault,
        user: bool,
    ) -> CpuResult<u32> {
        let stack32 = cache.attr & super::ATTR_DB != 0;
        let mask = if stack32 { 0xFFFF_FFFF } else { 0xFFFF };
        // (Not cleared for each call: a far call pushes two of the 36.)
        let mut refs = [const { std::mem::MaybeUninit::<super::MemRef>::uninit() }; 36];
        let mut at = sp;
        for (i, _) in values.iter().enumerate() {
            at = at.wrapping_sub(size as u32) & mask;
            let last = at.wrapping_add(size as u32 - 1);
            if at < cache.lo || last > cache.hi || last < at || cache.rights & super::regs::RIGHT_WRITE == 0 {
                return Err(fault);
            }
            let lin = cache.base.wrapping_add(at);
            refs[i].write(self.lin_ref(lin, size, super::Access::Write, user)?);
        }
        for (i, &value) in values.iter().enumerate() {
            // SAFETY: the loop above wrote refs[i] for each value.
            self.mem_write(unsafe { refs[i].assume_init() }, value);
        }
        Ok(at)
    }

    /// The stack pointer for privilege level `cpl` in the current TSS.
    pub(crate) fn tss_stack(&mut self, cpl: u8, ext: u32) -> CpuResult<(u16, u32)> {
        let tr = self.tr;
        let ts = Fault::ts(sel_error(tr.selector) | ext);
        if tr.attr & 0x80 == 0 {
            return Err(ts);
        }
        if tr.attr & 0x08 != 0 {
            // 32-bit TSS: ESPn at 4 + 8n, SSn at 8 + 8n.
            let at = 4 + 8 * cpl as u32;
            if at + 5 > tr.limit {
                return Err(ts);
            }
            let esp = self.sys_read(tr.base.wrapping_add(at), 4)?;
            let ss = self.sys_read(tr.base.wrapping_add(at + 4), 2)? as u16;
            Ok((ss, esp))
        } else {
            // 16-bit TSS: SPn at 2 + 4n, SSn at 4 + 4n.
            let at = 2 + 4 * cpl as u32;
            if at + 3 > tr.limit {
                return Err(ts);
            }
            let sp = self.sys_read(tr.base.wrapping_add(at), 2)?;
            let ss = self.sys_read(tr.base.wrapping_add(at + 2), 2)? as u16;
            Ok((ss, sp))
        }
    }

    /// Check the stack segment a switch to privilege level `cpl` takes
    /// from the TSS, and return the cache to load.
    pub(crate) fn check_new_stack(&mut self, selector: u16, cpl: u8, ext: u32) -> CpuResult<SegCache> {
        let err = sel_error(selector) | ext;
        if is_null(selector) {
            return Err(Fault::ts(ext));
        }
        let mut desc = self.fetch_descriptor(selector, ext).map_err(|f| {
            if f.vector == 13 { Fault::ts(err) } else { f }
        })?;
        if rpl(selector) != cpl || desc.dpl() != cpl || !desc.writable_data() {
            return Err(Fault::ts(err));
        }
        if !desc.present() {
            return Err(Fault::ss(err));
        }
        self.mark_accessed(selector, &mut desc)?;
        Ok(desc.cache(selector))
    }

    /// The single-step trap after an instruction that began with TF set:
    /// DR6.BS, and the debug exception's handler entered with EIP at the
    /// next instruction. An instruction breakpoint on that instruction
    /// comes with the trap, one exception for both, its B bit set in DR6
    /// with BS. It stays out of the exception log, as a program that
    /// traces itself raises one for every instruction it runs.
    pub fn single_step_trap(&mut self) {
        let next = self.seg_cache(Seg::CS).base.wrapping_add(self.eip);
        let hits = if self.code_breakpoints() && !self.flags.contains(CpuFlags::RF) {
            self.code_breakpoint_hits(next)
        } else {
            0
        };
        if hits != 0 {
            self.dr[6] &= !0xF;
        }
        self.dr[6] |= DR6_BS | hits;
        self.dr[7] &= !DR7_GD;
        let (eip, esp) = (self.eip, self.esp());
        if let Err(fault) = self.deliver_interrupt(Fault::DB.vector, IntSource::Exception, None) {
            self.eip = eip;
            self.set_esp(esp);
            self.raise(fault);
        }
    }

    /// Whether DR7 enables an instruction breakpoint: one of DR0-DR3 with
    /// its L or G bit set and its R/W field 00.
    #[inline(always)]
    pub fn code_breakpoints(&self) -> bool {
        self.dr[7] & 0xFF != 0 && code_breakpoint_mask(self.dr[7]) != 0
    }

    /// Before the instruction at the linear address `lin`: the debug
    /// exception of the instruction breakpoints set there, a fault with
    /// EIP still on the instruction and DR6's B0-B3 saying which ones
    /// matched. RF set skips them for this one instruction, as the
    /// instruction after an IRET that set it runs, and clears RF. True
    /// if the exception was raised.
    #[cold]
    pub fn instruction_breakpoint(&mut self, lin: u32) -> bool {
        if self.flags.contains(CpuFlags::RF) {
            self.flags.remove(CpuFlags::RF);
            return false;
        }
        let hits = self.code_breakpoint_hits(lin);
        if hits == 0 {
            return false;
        }
        self.dr[6] = self.dr[6] & !0xF | hits;
        self.dr[7] &= !DR7_GD;
        let (eip, esp) = (self.eip, self.esp());
        if let Err(fault) = self.deliver_interrupt(Fault::DB.vector, IntSource::Exception, None) {
            self.eip = eip;
            self.set_esp(esp);
            self.raise(fault);
        }
        true
    }

    /// The enabled instruction breakpoints at the linear address `lin`, a
    /// bit for each of DR0-DR3.
    fn code_breakpoint_hits(&self, lin: u32) -> u32 {
        let mask = code_breakpoint_mask(self.dr[7]);
        (0..4)
            .filter(|&n| mask >> n & 1 != 0 && self.dr[n] == lin)
            .fold(0, |hits, n| hits | 1 << n)
    }

    /// The reserved bits of the debug register `n` (DR0-DR3, DR6 or DR7)
    /// that this model reads as 1 and as 0, whatever was written.
    fn debug_reg_fixed_bits(&self, n: usize) -> (u32, u32) {
        let pentium = self.model >= CpuModel::Pentium;
        let bit12 = if pentium { DR_BIT12 } else { 0 };
        match n {
            6 => (DR6_ONES, bit12),
            7 => (DR7_ONES, DR7_ZEROS | bit12),
            _ => (0, 0),
        }
    }

    /// Before a MOV to or from a debug register: with DR7.GD set, the
    /// debug exception it asks for, a fault with DR6.BD set and GD
    /// cleared for the handler.
    pub fn general_detect(&mut self) -> CpuResult {
        if self.dr[7] & DR7_GD == 0 {
            return Ok(());
        }
        self.dr[6] |= DR6_BD;
        self.dr[7] &= !DR7_GD;
        Err(Fault::DB)
    }

    /// What MOV r32, DR`n` reads: the register `debug_reg_index` names,
    /// with DR6's and DR7's reserved bits as the processor reads them.
    pub fn read_debug_reg(&self, n: usize) -> u32 {
        let n = debug_reg_index(n);
        let (ones, zeros) = self.debug_reg_fixed_bits(n);
        self.dr[n] & !zeros | ones
    }

    /// MOV DR`n`, r32: `value` into the register `debug_reg_index`
    /// names, without the reserved bits the processor fixes, which
    /// `read_debug_reg` adds back. So `dr` holds only the bits a program
    /// sets, which a CONTEXT gives (`win32::seh::debug_registers`): a
    /// program that writes back the 400h it read from DR7 leaves 0 there.
    pub fn write_debug_reg(&mut self, n: usize, value: u32) {
        let n = debug_reg_index(n);
        let (ones, zeros) = self.debug_reg_fixed_bits(n);
        self.dr[n] = value & !(ones | zeros);
    }

    /// Deliver the exception raised by an instruction. When its delivery
    /// faults, the second fault is delivered instead, or a double fault
    /// for two contributory faults (or a page fault followed by a
    /// contributory or page fault), and a shutdown when the double fault
    /// can't be delivered either.
    pub fn raise(&mut self, fault: Fault) {
        self.note_exception(fault);
        let mut current = fault;
        for _ in 0..8 {
            let (eip, esp) = (self.eip, self.esp());
            match self.deliver_interrupt(current.vector, IntSource::Exception, self.error_code(current)) {
                Ok(()) => return,
                Err(second) => {
                    self.eip = eip;
                    self.set_esp(esp);
                    if current.vector == 8 {
                        break;
                    }
                    let double = (current.contributory() && second.contributory())
                        || (current.vector == 14 && (second.contributory() || second.vector == 14));
                    current = if double { Fault::df() } else { second };
                }
            }
        }
        self.shutdown();
    }

    /// Keep a record of an exception for debuggers, and log the first ones.
    fn note_exception(&mut self, fault: Fault) {
        self.exceptions += 1;
        if let Some(p) = &mut self.bus.profile {
            p.exceptions[fault.vector as usize & 31] += 1;
        }
        let record = ExceptionRecord {
            vector: fault.vector,
            error: fault.error(),
            cs: self.cs(),
            eip: self.eip,
            cr2: self.cr2,
            protected: self.pe(),
            icount: self.executed,
        };
        if self.exception_log.len() == EXCEPTION_LOG_LEN {
            self.exception_log.pop_front();
        }
        self.exception_log.push_back(record);
        let place = (fault.vector, record.cs, record.eip);
        let places = &mut self.exception_places_per_vector[fault.vector as usize];
        let (lines, last_place) = match self.exception_places.entry(place) {
            Entry::Occupied(entry) => (entry.into_mut(), false),
            Entry::Vacant(entry) => {
                if *places == PLACES_LOGGED {
                    return;
                }
                *places += 1;
                (entry.insert(0), *places == PLACES_LOGGED)
            }
        };
        if *lines == LINES_PER_PLACE {
            return;
        }
        *lines += 1;
        let last_here = *lines == LINES_PER_PLACE;
        let error = match (fault.error(), self.pe()) {
            (Some(e), true) => format!("({:04X})", e),
            _ => String::new(),
        };
        let cr2 = if fault.vector == 14 { format!(" CR2={:08X}", self.cr2) } else { String::new() };
        let v86 = if self.v86() { " in virtual-8086 mode" } else { "" };
        let here = if last_here { " (later ones here not logged)" } else { "" };
        let places = if last_place { " (last place logged for this exception)" } else { "" };
        self.bus.log_string(&format!(
            "[CPU] {}{} at {:04X}:{:08X}{}{}{}{}",
            exception_name(fault.vector),
            error,
            record.cs,
            record.eip,
            cr2,
            v86,
            here,
            places
        ));
    }

    /// The error code an exception pushes: in protected mode only.
    fn error_code(&self, fault: Fault) -> Option<u32> {
        if self.pe() { fault.error() } else { None }
    }

    /// Triple fault: the processor stops, and an AT's chipset turns that
    /// into a reset.
    pub fn shutdown(&mut self) {
        self.bus.log_string(&format!(
            "[CPU] Shutdown (triple fault) at {:04X}:{:08X}",
            self.cs(),
            self.eip()
        ));
        self.reset();
    }

    /// The processor's state after a reset: real mode, interrupts off,
    /// executing the BIOS reset entry at F000:FFF0, which decides from the
    /// CMOS shutdown code whether to resume a program or start over.
    pub fn reset(&mut self) {
        self.gpr = [0; 8];
        // DX holds the processor signature: family, model and stepping.
        self.gpr[super::regs::EDX] = self.model.signature();
        self.flags = CpuFlags::R1;
        // The time stamp counter starts from 0, and the performance
        // counters are cleared.
        self.tsc_offset = self.bus.clock.tsc().wrapping_neg();
        self.perf_msrs = [0; 3];
        self.sysenter = [0; 3];
        self.sse = super::Sse::default();
        self.k6 = super::K6Msrs::default();
        self.reset_to_real_mode();
        self.seg[Seg::CS as usize] = super::SegCache::real(0xF000);
        self.eip = 0xFFF0;
        self.state = super::CpuState::Running;
    }

    /// The system state of a reset, keeping the registers: real mode,
    /// paging off, the descriptor tables at their power-on values and
    /// real-mode segments. The shell starts from it however the last
    /// program left the processor.
    pub fn reset_to_real_mode(&mut self) {
        self.cr0 = super::CR0_ET;
        self.cr2 = 0;
        self.cr3 = 0;
        self.cr4 = 0;
        self.gdtr = super::DescTable { base: 0, limit: 0xFFFF };
        self.idtr = super::DescTable { base: 0, limit: 0x3FF };
        self.ldtr = super::SegCache::null(0);
        self.tr = super::SegCache::null(0);
        self.seg = [super::SegCache::real(0); 6];
        self.flags.remove(CpuFlags::VM | CpuFlags::NT | CpuFlags::RF);
        self.cpl = 0;
        self.tlb.flush();
        self.irq_shadow = false;
    }
}
