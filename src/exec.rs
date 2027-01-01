//! The execution loop: timer service, hardware interrupts, the shell's
//! command hand-off, emulator service traps (BOPs), and instruction decode
//! and execution.
//!
//! The front end runs it in batches of emulated time between video frames
//! (`run_batch`); tests step it one instruction at a time (`Cpu::step`).
//! Both go through the same code.

use iced_x86::{Decoder, DecoderOptions, Instruction};

use crate::host_guard::Actor;
use crate::bus::{Bus, GEN_SHIFT};
use crate::command::{CommandDispatcher, split_command, unquote};
use crate::cpu::{ATTR_DB, CR0_PG, Cpu, CpuFlags, CpuState, Fault, IntSource, SHELL_SEGMENT, Seg};
use crate::dynrec::{DynState, Run};
use crate::instr_cache::InstrCache;
use crate::instructions::Handler;
use crate::profile;

/// Why `run_batch` returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// Emulated time reached the end of the batch.
    BatchEnd,
    /// The hook asked to stop before an instruction (breakpoint, step).
    Paused,
    /// A program ended and the shell was reloaded.
    ShellReloaded,
    /// The shell is about to take batch lines that include one the
    /// debugger marked, without the hook: run again with it
    /// (`Batch::marked_line_waits`).
    Hook,
    /// The EXIT command asked to turn the machine off (`Bus::exit_requested`).
    Exit,
}

/// A set of offsets in a page, one bit each. Paging and the A20 gate leave
/// an address's low 12 bits alone, so an instruction has the same one in
/// linear and in physical memory, and wherever its page is mapped.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PageOffsets([u64; 64]);

impl PageOffsets {
    pub const NONE: PageOffsets = PageOffsets([0; 64]);

    /// Add the offset of address `at`.
    pub fn insert(&mut self, at: usize) {
        let at = at & 0xFFF;
        self.0[at / 64] |= 1 << (at % 64);
    }

    /// Whether it has the offset of address `at`.
    #[inline(always)]
    pub fn has(&self, at: usize) -> bool {
        let at = at & 0xFFF;
        self.0[at / 64] & (1 << (at % 64)) != 0
    }

    pub fn is_empty(&self) -> bool {
        *self == PageOffsets::NONE
    }

    /// Those of its offsets that `other` doesn't have.
    pub fn without(&self, other: &PageOffsets) -> PageOffsets {
        PageOffsets(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }
}

impl Default for PageOffsets {
    fn default() -> PageOffsets {
        PageOffsets::NONE
    }
}

/// Observer of the execution loop, such as the debugger.
pub trait ExecHook {
    /// Called before each instruction while `run_batch`'s `hot` is set,
    /// with the instruction's physical address and all of RAM. Returns true
    /// to stop before the instruction executes.
    fn before_exec(&mut self, cpu: &Cpu, phys_ip: usize, ram: &[u8]) -> bool;

    /// Whether `before_exec` has to see every instruction. When it doesn't,
    /// the dynamic recompiler runs blocks of instructions between the
    /// calls: `before_exec` then sees the first instruction of each block
    /// and the instructions the interpreter runs, which include every HLT.
    fn per_instruction(&self) -> bool {
        true
    }

    /// Called while `run_batch`'s `hot` is set and the processor is halted,
    /// before an interrupt can wake it. Returns true to stop: a HLT may
    /// wait forever, and no instruction follows it until then.
    fn while_halted(&mut self, _cpu: &Cpu) -> bool {
        false
    }

    /// Where in a page an instruction can be that `before_exec` has to see
    /// although `per_instruction` is false: no block holds one there. It
    /// is asked as `run_batch` starts, and holds for the batch.
    fn stop_offsets(&self) -> PageOffsets {
        PageOffsets::NONE
    }

    /// Called while `run_batch`'s `hot` is set, before the shell runs its
    /// next command line, which no instruction of the machine's separates
    /// from the program that just ended. Returns true to stop.
    fn before_shell(&mut self, _cpu: &Cpu) -> bool {
        false
    }
}

/// A hook that observes nothing.
pub struct NoHook;

impl ExecHook for NoHook {
    fn before_exec(&mut self, _cpu: &Cpu, _phys_ip: usize, _ram: &[u8]) -> bool {
        false
    }
}

/// Instruction fetch: a decoder reading straight out of RAM, and the
/// decoded-instruction cache, taken out of the CPU while it runs so a
/// cached instruction can be used in place while the CPU executes it.
struct Fetch {
    /// Decoders for 16-bit and 32-bit code segments.
    decoder16: Decoder<'static>,
    decoder32: Decoder<'static>,
    ram: &'static [u8],
    cache: InstrCache,
    window: CodeWindow,
    /// The dynamic recompiler, taken out of the CPU like the cache.
    dynrec: DynState,
}

/// The page instructions are being fetched from: where it is in physical
/// memory, and what that depends on. Inside it, an instruction needs none of
/// the checks and translation `locate` makes: it can't run past the page
/// (the window ends 15 bytes before it does), past RAM, or into the IVT,
/// and a CS limit it would run past sends it through `locate`. The
/// translation holds while the TLB isn't flushed, the privilege level (the
/// pages' user bits) and the A20 gate don't change; CS can change, as the
/// window is linear addresses.
struct CodeWindow {
    /// First linear address, and how many bytes the window has (0: none).
    lin: u32,
    len: u32,
    /// Physical address of `lin`.
    phys: usize,
    tlb_epoch: u32,
    cpl: u8,
    a20_mask: u32,
}

/// Bytes at the end of a page where an instruction can start and run on
/// into the next one (the longest is 15 bytes).
const PAGE_TAIL: u32 = 15;

impl CodeWindow {
    const NONE: CodeWindow = CodeWindow { lin: 0, len: 0, phys: 0, tlb_epoch: 0, cpl: 0, a20_mask: 0 };

    /// The physical address of the instruction at `eip` (linear address
    /// `lin_ip`), if it is inside the window and ends within the CS limit.
    #[inline(always)]
    fn phys(&self, cpu: &Cpu, eip: u32, lin_ip: u32, cs_limit: u32) -> Option<usize> {
        let offset = lin_ip.wrapping_sub(self.lin);
        let inside = offset < self.len
            && eip as u64 + PAGE_TAIL as u64 - 1 <= cs_limit as u64
            && self.tlb_epoch == cpu.tlb.epoch
            && self.cpl == cpu.cpl
            && self.a20_mask == cpu.bus.a20_mask();
        inside.then(|| self.phys + offset as usize)
    }

    /// Translated code ran on into `page` through links (see
    /// `dynrec::Page`): make it the window, as the interpreter would have
    /// when it fetched from it, with what the window depended on then
    /// (`at`: the TLB's epoch, CPL and the A20 gate before the code ran,
    /// which only its last instruction can have changed).
    fn moved(&mut self, page: crate::dynrec::Page, at: (u32, u8, u32)) {
        if self.len != 0 && self.lin == page.lin {
            return;
        }
        let (tlb_epoch, cpl, a20_mask) = at;
        *self = CodeWindow { lin: page.lin, len: 0x1000 - PAGE_TAIL, phys: page.phys, tlb_epoch, cpl, a20_mask };
    }

    /// Make the page of `lin_ip`, which is at `phys_ip`, the window, unless
    /// it is the first page (the tripwire watches the IVT there) or not all
    /// in RAM.
    fn open(&mut self, cpu: &Cpu, lin_ip: u32, phys_ip: usize, ram_len: usize) {
        let offset = lin_ip & 0xFFF;
        let phys = phys_ip - offset as usize;
        if lin_ip < 0x1000 || phys + 0x1000 > ram_len {
            *self = Self::NONE;
            return;
        }
        *self = CodeWindow {
            lin: lin_ip - offset,
            len: 0x1000 - PAGE_TAIL,
            phys,
            tlb_epoch: cpu.tlb.epoch,
            cpl: cpu.cpl,
            a20_mask: cpu.bus.a20_mask(),
        };
    }
}

impl Fetch {
    fn new(cpu: &mut Cpu) -> Self {
        // SAFETY: we build a read-only view of the bus RAM that outlives the
        // mutable borrows of the CPU while instructions execute (which may
        // write RAM through `bus.write_8`). This is sound because:
        //   1. The RAM buffer is reallocated only by a state load, which
        //      happens between batches, so the pointer stays valid while
        //      this view lives.
        //   2. Emulation is single-threaded, so no concurrent access occurs.
        //   3. Reads go through this slice and writes through the bus, one
        //      after the other, never overlapping, and `u8` has no alignment
        //      or validity requirements that aliasing could violate.
        //   4. Self-modifying code works because the decoder reads the bytes
        //      at decode time, and every RAM write bumps the page generation
        //      that invalidates cached decodes.
        let ram = cpu.bus.ram();
        let ram: &'static [u8] = unsafe { std::slice::from_raw_parts(ram.as_ptr(), ram.len()) };
        Self {
            decoder16: Decoder::with_ip(16, ram, 0, DecoderOptions::NONE),
            decoder32: Decoder::with_ip(32, ram, 0, DecoderOptions::NONE),
            ram,
            cache: std::mem::take(&mut cpu.decode_cache),
            window: CodeWindow::NONE,
            dynrec: std::mem::take(&mut cpu.dynrec),
        }
    }

    /// Give the decoded-instruction cache and the recompiler back to the
    /// CPU.
    fn finish(self, cpu: &mut Cpu) {
        cpu.decode_cache = self.cache;
        cpu.dynrec = self.dynrec;
    }
}

/// Run until emulated time reaches the batch end set with
/// `Bus::start_batch`, the hook stops execution, the shell is reloaded or
/// EXIT turns the machine off.
/// `hot` enables the per-instruction `ExecHook::before_exec` call.
pub fn run_batch(cpu: &mut Cpu, hook: &mut dyn ExecHook, hot: bool) -> StopReason {
    if crate::savestate::machine::chaos() {
        crate::savestate::machine::reload(cpu);
    }
    let mut fetch = Fetch::new(cpu);
    // Copies of the loop: the one without the per-instruction hook doesn't
    // test for it on every instruction, and the interpreter's doesn't look
    // for translated code. The copies for a running profile note each
    // interpreted instruction (`profile::WORD`); the others have no trace
    // of the profiler.
    let dynamic = cpu.dynamic_active() && !(hot && hook.per_instruction());
    if dynamic {
        fetch.dynrec.stop_at(if hot {
            hook.stop_offsets()
        } else {
            PageOffsets::NONE
        });
    }
    let reason = match (hot, dynamic, cpu.bus.profile.is_some()) {
        (false, false, false) => run::<false, false, false>(cpu, &mut fetch, hook),
        (false, true, false) => run::<false, true, false>(cpu, &mut fetch, hook),
        (true, false, false) => run::<true, false, false>(cpu, &mut fetch, hook),
        (true, true, false) => run::<true, true, false>(cpu, &mut fetch, hook),
        (false, false, true) => run::<false, false, true>(cpu, &mut fetch, hook),
        (false, true, true) => run::<false, true, true>(cpu, &mut fetch, hook),
        (true, false, true) => run::<true, false, true>(cpu, &mut fetch, hook),
        (true, true, true) => run::<true, true, true>(cpu, &mut fetch, hook),
    };
    // Watching ends with the batch: the host's time until the next one
    // (drawing, presenting, waiting for the frame) isn't its own
    // (`Observe::take_watched`).
    if cpu.bus.observe.in_watch() {
        cpu.bus.observe.watch_to(cpu.bus.clock.run_count());
    }
    fetch.finish(cpu);
    reason
}

fn run<const HOT: bool, const DYN: bool, const PROF: bool>(cpu: &mut Cpu, fetch: &mut Fetch, hook: &mut dyn ExecHook) -> StopReason {
    loop {
        if cpu.bus.clock.icount >= cpu.bus.clock.deadline {
            if PROF {
                profile::within(profile::Zone::Timers, || crate::idle::at_event(cpu));
            } else {
                crate::idle::at_event(cpu);
            }
            if cpu.bus.clock.icount >= cpu.bus.clock.batch_end() {
                return StopReason::BatchEnd;
            }
            if PROF {
                profile::within(profile::Zone::Timers, || cpu.bus.service_timers());
            } else {
                cpu.bus.service_timers();
            }
            if cpu.bus.win32.due(cpu.bus.clock.now_ticks()) {
                crate::win32::timer(cpu);
                flush_stale_tlb(cpu);
            }
        }

        // A batch that takes the host long hands over its sound so far.
        if cpu.bus.audio_feed.looks.wanted() {
            crate::soundwatch::look(cpu);
            continue;
        }

        if HOT && cpu.state == CpuState::Halted && hook.while_halted(cpu) {
            return StopReason::Paused;
        }

        if deliver_interrupts(cpu) {
            if cpu.bus.observe.watching() {
                crate::idle::interrupted(cpu);
            }
            continue;
        }

        if cpu.bus.hold.is_some() && held(cpu) {
            continue;
        }

        // Fast check first: the shell rarely has anything to do. It hands
        // over command lines from its own code (at SHELL_SEGMENT), and batch
        // lines wait while a program started from the batch file runs, so
        // they only count once the shell is back at its prompt.
        if cpu.state == CpuState::RebootShell
            || (cpu.in_shell_code()
                && (cpu.pending_command.is_some()
                    || (cpu.batch.is_active() && cpu.shell_wait.is_none() && cpu.process_stack.is_empty())))
        {
            // After any pending shell reload, so the stop is at the prompt.
            if HOT && cpu.state != CpuState::RebootShell && hook.before_shell(cpu) {
                return StopReason::Paused;
            }
            if !HOT && cpu.state != CpuState::RebootShell && cpu.batch.marked_line_waits() {
                return StopReason::Hook;
            }
            let shell = if PROF { profile::within(profile::Zone::Shell, || shell_services(cpu)) } else { shell_services(cpu) };
            match shell {
                Shell::Idle => {}
                // Nothing after EXIT runs, not even the rest of its batch file.
                Shell::Handled if cpu.bus.exit_requested => return StopReason::Exit,
                Shell::Handled => continue,
                Shell::Reloaded => return StopReason::ShellReloaded,
            }
        }

        // HLT: the processor stays halted until an interrupt, a debug
        // exception or a reset (Intel SDM Vol. 2A, HLT). A timer event
        // that raised none passes the time to the next one, and the
        // program doesn't go on. A reset the machine's reset button or
        // the debugger asked for comes now: no instruction ends for
        // `finish_instruction` to find it after.
        if cpu.state == CpuState::Halted {
            if cpu.bus.reset_requested {
                finish_instruction(cpu);
            } else if mouse_moved(cpu) {
                cpu.state = CpuState::Running;
            } else {
                cpu.bus.clock.skip_to_deadline();
            }
            continue;
        }

        // An instruction in an interrupt shadow runs on its own, as the
        // loop checks for interrupts again after it, and traced code (TF)
        // and code under instruction breakpoints (DR7) on the
        // interpreter, which raises their debug exceptions. (IRET,
        // which can set TF, ends translated blocks, and POPF stops one
        // where it sets TF.)
        let mut watching = !HOT && cpu.bus.observe.watching();
        // On the way to the head of a loop to look at, an interrupt's
        // handler for one, the program runs translated.
        let ahead = if DYN && watching && translates(cpu) {
            cpu.bus.observe.head_ahead((cpu.cs(), cpu.eip(), cpu.pe()), cpu.bus.clock.icount)
        } else {
            None
        };
        watching &= ahead.is_none();
        if !HOT && watching != cpu.bus.observe.in_watch() {
            // The host time this takes is kept apart (`Observe::watch_from`).
            let run = cpu.bus.clock.run_count();
            if watching {
                cpu.bus.observe.watch_from(run);
            } else {
                cpu.bus.observe.watch_to(run);
            }
        }
        let stop = if watching {
            // A busy-wait loop is looked for or proven (`idle`): one
            // instruction at a time, on the interpreter.
            if PROF {
                profile::within(profile::Zone::IdleProof, || crate::idle::before_instruction(cpu));
            } else {
                crate::idle::before_instruction(cpu);
            }
            if cpu.bus.clock.icount >= cpu.bus.clock.deadline {
                // Passes were skipped up to the next timer event.
                continue;
            }
            instruction::<false, false, PROF>(cpu, fetch, hook)
        } else if DYN && (ahead.is_some() || translates(cpu)) {
            dynamic::<HOT, PROF>(cpu, fetch, hook, Blocks { single: false, ahead })
        } else if !HOT && !DYN {
            instruction::<HOT, true, PROF>(cpu, fetch, hook)
        } else {
            instruction::<HOT, false, PROF>(cpu, fetch, hook)
        };
        if let Some(reason) = stop {
            return reason;
        }
    }
}

/// While a program waits for its swap's turn under the 3dfx frame rate
/// cap (`Bus::hold`): where it is held, time goes on to the next event,
/// as at a HLT, and the interrupts that come run their handlers. True if
/// it waited.
#[cold]
fn held(cpu: &mut Cpu) -> bool {
    let Some(mut hold) = cpu.bus.hold else { return false };
    let waiting = cpu.bus.voodoo.as_ref().and_then(|v| v.deferred_swap()).is_some();
    if !waiting || cpu.bus.clock.now_ticks() >= hold.until {
        cpu.bus.hold = None;
        return false;
    }
    let here = (cpu.cs(), cpu.eip());
    if *hold.at.get_or_insert(here) != here {
        return false;
    }
    cpu.bus.hold = Some(hold);
    cpu.bus.clock.skip_to_deadline();
    true
}

impl Cpu {
    /// Execute one step: service a due timer, deliver a pending hardware
    /// interrupt, or run one instruction or emulator service trap. A
    /// halted CPU that takes no interrupt passes the time to the next
    /// timer event, as `run_batch` passes it. The shell's command hand-off
    /// is left to `run_batch`.
    pub fn step(&mut self) {
        if self.bus.clock.icount >= self.bus.clock.deadline {
            self.bus.service_timers();
            if self.bus.win32.due(self.bus.clock.now_ticks()) {
                crate::win32::timer(self);
                flush_stale_tlb(self);
            }
        }
        // Callers may have raised interrupts or changed the PICs directly.
        self.bus.refresh_irq();
        match self.state {
            CpuState::Running => {}
            // HLT: only an interrupt or a reset resumes execution. Without
            // either, the time goes on to the next timer event, which the
            // next step services. With no event scheduled (a CPU stepped
            // by itself, outside a batch) the time stays where it is.
            CpuState::Halted => {
                if self.bus.reset_requested {
                    finish_instruction(self);
                } else if mouse_moved(self) || deliver_interrupts(self) {
                    self.state = CpuState::Running;
                } else if self.bus.clock.deadline != u64::MAX {
                    self.bus.clock.skip_to_deadline();
                }
                return;
            }
            CpuState::RebootShell => return,
        }
        if deliver_interrupts(self) {
            return;
        }
        let mut fetch = Fetch::new(self);
        let translated = self.dynamic_active()
            && !self.irq_shadow
            && !self.get_cpu_flag(CpuFlags::TF)
            && !self.code_breakpoints();
        match (translated, self.bus.profile.is_some()) {
            (true, false) => dynamic::<false, false>(self, &mut fetch, &mut NoHook, Blocks::SINGLE),
            (true, true) => dynamic::<false, true>(self, &mut fetch, &mut NoHook, Blocks::SINGLE),
            (false, false) => instruction::<false, false, false>(self, &mut fetch, &mut NoHook),
            (false, true) => instruction::<false, false, true>(self, &mut fetch, &mut NoHook),
        };
        fetch.finish(self);
    }

    /// True while the shell runs with no program started from it: the
    /// point at which batch lines and typed commands are dispatched.
    pub fn at_shell_prompt(&self) -> bool {
        self.in_shell_code() && self.process_stack.is_empty()
    }

    /// Whether the shell's code runs: at SHELL_SEGMENT, in real mode. In
    /// protected mode the same number is a selector of a DOS extender's
    /// (DOS/4GW's code is 0070h), whose program is anything but idle. On a
    /// booted system there is no shell (and IO.SYS runs at 0070h). The
    /// IRET that INT 01h, 03h and 04h point at (`shell::dos_iret`) is in
    /// the shell's code too, but whatever raised the interrupt runs it: a
    /// program, or a resident program's handler while the shell waits at
    /// its prompt. A command line taken there would run inside the handler.
    pub fn in_shell_code(&self) -> bool {
        self.dos_mode()
            && self.cs() == SHELL_SEGMENT
            && self.bus.boot.is_none()
            && self.ip() != crate::shell::labels().int_iret
    }

    /// True while no program runs: the shell is at its prompt, or in the
    /// BIOS waiting for the keystroke it asked for.
    pub fn shell_idle(&self) -> bool {
        if !self.process_stack.is_empty() || self.bus.boot.is_some() {
            return false;
        }
        let caller_cs = || {
            // A service waiting for slow disk access has its deadline and
            // vector (10 bytes) over the return frame.
            let waiting = self.ip() == crate::bios::IO_WAIT;
            let frame = self.get_physical_addr(self.ss(), self.sp().wrapping_add(if waiting { 12 } else { 2 }));
            self.bus.read_16(frame)
        };
        self.in_shell_code()
            || (self.dos_mode() && self.cs() == 0xF000 && caller_cs() == SHELL_SEGMENT)
    }
}

/// Deliver a pending hardware interrupt, or a mouse event handler call, if
/// interrupts are enabled. Returns true if one was delivered.
#[inline(always)]
fn deliver_interrupts(cpu: &mut Cpu) -> bool {
    // The instruction after STI, MOV SS or POP SS runs before any
    // interrupt, so a program can switch SS:SP without being interrupted
    // halfway.
    cpu.bus.irq_ready
        && cpu.get_cpu_flag(CpuFlags::IF)
        && !cpu.irq_shadow
        && deliver_pending(cpu)
}

fn deliver_pending(cpu: &mut Cpu) -> bool {
    // Deliver at the start of an instruction as a CPU would, when the PIC
    // lets the line through: not masked in the IMR and not blocked by an
    // interrupt still in service.
    if let Some(irq) = cpu.bus.pic_pending_irq() {
        let _profile = profile::zone(profile::Zone::Irq);
        cpu.interrupts_taken += 1;
        if let Some(p) = &mut cpu.bus.profile {
            p.irqs[irq as usize & 15] += 1;
        }
        let vector = cpu.bus.pic.vector(irq);
        if cpu.dos_mode() {
            // Under the monitor, where it reflects the IRQ (`v86mon::event`).
            let real = if cpu.pe() { cpu.bus.vcpi.real_mode_vector(vector) } else { vector };
            let entry = cpu.ivt_base().wrapping_add(real as u32 * 4);
            if cpu.read_linear_u16(entry) == 0 && cpu.read_linear_u16(entry.wrapping_add(2)) == 0 {
                // No handler installed — drop the IRQ rather than spinning on it.
                // The processor took it, which ends a HLT.
                cpu.bus.pic_drop(irq);
                if cpu.state == CpuState::Halted {
                    cpu.state = CpuState::Running;
                }
                return true;
            }
        }
        // Delivery ends a HLT (`Cpu::deliver_interrupt`) and leaves a
        // program's exit (RebootShell) waiting for the shell.
        cpu.bus.pic_acknowledge(irq);
        let (eip, esp) = (cpu.eip(), cpu.esp());
        if let Err(fault) = cpu.deliver_interrupt(vector, IntSource::External, None) {
            cpu.set_eip(eip);
            cpu.set_esp(esp);
            cpu.raise(fault);
        }
        return true;
    }

    // Mouse event handler installed with INT 33h AX=000C, called in real
    // mode (reflected there for a DPMI client in protected mode). The
    // built-in driver calls it in place of the handler of the IRQ a real
    // driver unmasks for the mouse, so a call ends a HLT, whatever the
    // PICs' masks (#4025). Neither it nor the ReelMagic's is called where
    // INT 21h let another interrupt in, with one in service that outranks
    // the mouse's (`interrupts::let_interrupts_in`).
    let held = (cpu.cs(), cpu.ip()) == (0xF000, crate::bios::DOS_ENTRY)
        && !cpu.bus.pic.outranks_service(12);
    let called = !held
        && (crate::mouse::deliver_callback(cpu) || crate::reelmagic::deliver(cpu));
    if called {
        cpu.interrupts_taken += 1;
        if cpu.state == CpuState::Halted {
            cpu.state = CpuState::Running;
        }
    }
    cpu.bus.refresh_irq();
    called
}

enum Shell {
    /// Nothing for the shell to do.
    Idle,
    /// A command line was dispatched.
    Handled,
    /// A program ended and the shell was reloaded.
    Reloaded,
}

/// The emulated time COMMAND.COM takes to read and run a batch line. It
/// also lets the timers run between the lines of a batch file that loops
/// with GOTO and starts no program, which would otherwise never give the
/// front end the machine back.
pub const BATCH_LINE_NS: u64 = 500_000;

/// Feed batch lines to the shell, dispatch the command line it handed over,
/// and reload it after a program ends.
fn shell_services(cpu: &mut Cpu) -> Shell {
    // If the shell is idle at its prompt and batch lines are pending, take
    // the next and feed it through the same path as a typed command. The
    // line is echoed at a synthesized prompt, MS-DOS style, unless ECHO is
    // off or it begins with '@'. Ctrl+C ends the batch files.
    let mut from_batch = None;
    if cpu.pending_command.is_none() && cpu.batch.is_active() && cpu.shell_wait.is_none() && cpu.at_shell_prompt() {
        if take_ctrl_c(cpu) {
            cpu.batch.clear();
            crate::video::print_string(cpu, "^C\r\n");
        } else if let Some(line) = cpu.batch.next_line(&cpu.environment) {
            crate::shell::echo_batch_line(cpu, &line);
            cpu.pending_command = Some(line.text);
            from_batch = Some(line.by);
            cpu.bus.clock.stall(BATCH_LINE_NS);
        }
    }

    // (Checked before taking it: `take` would store None back on every
    // instruction.)
    if cpu.pending_command.is_some() {
        let cmd = cpu.pending_command.take().unwrap();
        cpu.bus.clear_disk_time();
        // The shell may wait at its HLT (PAUSE, CHOICE): the command
        // runs from here, not after an interrupt.
        if cpu.state == CpuState::Halted {
            cpu.state = CpuState::Running;
        }
        // A batch file a batch line starts takes the place of the one
        // running.
        cpu.batch.dispatching = from_batch.is_some();
        // Once a program has run, what is typed can be its.
        let typed = if cpu.guest_ran { Actor::Guest } else { Actor::Host };
        cpu.actor = from_batch.unwrap_or(typed);
        run_command_line(cpu, &cmd);
        cpu.batch.dispatching = false;
        if from_batch.is_some() {
            cpu.batch.settle();
        }
        // A program loaded from a slow disk starts once it's read.
        if cpu.state == CpuState::Running {
            let disk_time = cpu.bus.disk_io.take_pending();
            if disk_time > 0 {
                crate::diskio::wait_before(cpu, disk_time);
            }
        } else {
            cpu.bus.clear_disk_time();
        }
        return Shell::Handled;
    }

    if cpu.state == CpuState::RebootShell && std::mem::take(&mut cpu.reboot) {
        crate::boot::reboot_dos(cpu);
        return Shell::Reloaded;
    }
    if cpu.state == CpuState::RebootShell {
        cpu.load_shell();
        cpu.state = CpuState::Running;
        return Shell::Reloaded;
    }

    Shell::Idle
}

/// Take a Ctrl+C (or Ctrl+Break) keystroke out of the keyboard buffer, if
/// one was pressed.
fn take_ctrl_c(cpu: &mut Cpu) -> bool {
    crate::keyboard::take_keystroke_where(&mut cpu.bus, |key| key & 0xFF == 0x03 || key == 0x0000).is_some()
}

/// Run a command line handed over by the shell (or by IF): a built-in
/// command, or a program or batch file.
pub fn run_command_line(cpu: &mut Cpu, cmd: &str) {
    cpu.bus
        .log_string(&format!("[MAIN] Processing Command: {}", cmd));

    // The files of the pipes that have run.
    for path in cpu.batch.take_expired() {
        let _ = cpu.bus.disk.delete_file(&path);
    }

    // A leading '@' (which hides a batch line's echo) means nothing here.
    let cmd = cmd.trim_start();
    let cmd = cmd.strip_prefix('@').unwrap_or(cmd);
    // COMMAND.COM goes back to its prompt through a CR LF once a command
    // line has run (`shell::prompt_break`).
    if !cmd.trim().is_empty() {
        cpu.batch.crlf.command_ran = true;
    }
    let stages = split_pipes(cmd);
    if stages.len() > 1 {
        return start_pipe(cpu, &stages);
    }
    // The command that an IF or FOR runs makes the redirections of the line.
    // For FOR that is what Windows 98 SE does. For IF it is a chosen
    // departure: there the file after `>` is made before IF looks, so that
    // `IF NOT EXIST X ECHO Y > X` finds X and writes nothing, and one whose
    // condition is false still makes the file (fixtures/probe-quoted-names,
    // [377] to [380]). Here such a line in a player's batch file does what it
    // says, and a false condition empties no file.
    let name = split_command(cmd).0;
    let inner = ["IF", "FOR"].iter().any(|n| name.eq_ignore_ascii_case(n));
    let (typed, mut redirect) = match inner {
        true => (cmd.to_string(), Redirections::default()),
        false => split_redirections(cmd),
    };
    let cmd = typed.trim_end().to_string();
    let (command, args) = split_command(&cmd);
    // What a program gets for its command tail has the blanks at the end
    // of the line too.
    let tail = &typed[cmd.len() - args.len()..];
    if names_nothing(cpu, command, args) {
        return;
    }

    // A built-in's output redirected to CON is still the console, as
    // COMMAND.COM finds with IOCTL: CLS clears it, and DIR /P waits at each
    // screenful.
    let to_console = redirect.output.as_ref().is_some_and(|(path, _)| {
        crate::disk::char_device(path) == Some(crate::disk::CharDevice::Con)
    });
    // The output file is the one that the name means now, before a CD or a
    // change of the drive.
    let folder = redirect.output.as_ref().and_then(|(path, _)| {
        by_names_of(cpu, &redirect, |cpu| cpu.bus.disk.qualify_directory(path))
    });
    if let Some((path, _)) = &mut redirect.output
        && crate::disk::char_device(path).is_none()
        && let Some(folder) = folder
    {
        let name = path.rfind(['\\', '/', ':']).map_or(0, |i| i + 1);
        *path = format!("{}\\{}", folder.trim_end_matches('\\'), &path[name..]);
    }
    // A file to read that isn't there, or one to write that can't be made,
    // and nothing runs (fixtures/probe-quoted-names).
    if let Some(path) = &redirect.input
        && crate::disk::char_device(path).is_none()
        && by_names_of(cpu, &redirect, |cpu| cpu.bus.disk.file_data(path)).is_none()
    {
        crate::video::print_string(cpu, "File not found\r\n");
        return;
    }
    // The output file is made before the command runs and before a program
    // is looked for, as COMMAND.COM and DOSBox make it: for a program, for
    // a batch file (whose output still goes to the screen) and for a
    // command that isn't found, whose message stays on the screen. Wolf
    // runs `POWER.EXE > C:POWERFL` through COMMAND.COM and opens the file
    // whether POWER.EXE was there or not.
    //
    // Before a built-in, a file that is there keeps what it has until the
    // output replaces it. COMMAND.COM empties it first, so that
    // `SORT <LIST.TXT >LIST.TXT` loses the list, which rust-dos has always
    // sorted in place.
    let keeps = crate::command::is_builtin(command);
    if let Some((path, append)) = &redirect.output
        && !by_names_of(cpu, &redirect, |cpu| create_output(&mut cpu.bus, path, *append || keeps))
    {
        crate::video::print_string(cpu, "File creation error\r\n");
        return;
    }
    // What a built-in reads (a CALL passes it on to the command it runs).
    let outer_input = cpu.stdin_redirect.clone();
    if let Some(path) = &redirect.input {
        cpu.stdin_redirect = by_names_of(cpu, &redirect, |cpu| redirected_input(cpu, path));
    }
    if redirect.output.is_some() && !to_console {
        cpu.stdout_capture = Some(Vec::new());
    }
    // What the command mounts, and what lies beside that, is opened for the
    // player or for what the machine was given (beside.rs).
    let _opening = match cpu.actor {
        Actor::Host => crate::beside::Opening::as_player(),
        Actor::Guest => crate::beside::Opening::of_given(&cpu.bus.disk.guard),
    };
    // A built-in that runs another command line hands on all of it.
    let given = if crate::command::runs_a_line(command) { tail } else { args };
    let run = |cpu: &mut Cpu| CommandDispatcher::new().dispatch(cpu, command, given);
    let builtin = match to_console {
        true => crate::video::on_console(cpu, run),
        false => run(cpu),
    };
    cpu.bus.log_listing_notes();
    if builtin
        && redirect.input.is_some()
        && let Some(input) = cpu.stdin_redirect.clone()
    {
        crate::shell::feed_wait(cpu, &input);
    }
    cpu.stdin_redirect = outer_input;
    if let Some(captured) = cpu.stdout_capture.take()
        && builtin
    {
        by_names_of(cpu, &redirect, |cpu| {
            write_redirected(cpu, &redirect, &captured)
        });
    }
    if builtin {
        // Built-in command executed. The shell continues.
        return;
    }

    // With `almanac_auto_lookup`, the program waits for its settings first.
    let plain = redirect.input.is_none() && redirect.output.is_none();
    if plain && crate::almanac::ask_first(cpu, &cmd, command) {
        return;
    }
    match start(cpu, command, tail, false, false) {
        None => bad_command(cpu),
        Some(Started::Program) => {
            by_names_of(cpu, &redirect, |cpu| redirect_program(cpu, &redirect));
        }
        Some(Started::Batch) => {}
    }
}

/// The commands of a command line with pipes (`A | B | C`), split at the
/// '|'s outside quotes; one for a line without. A REM line's '|'s are
/// its text.
pub fn split_pipes(line: &str) -> Vec<String> {
    if split_command(line).0.eq_ignore_ascii_case("REM") {
        return vec![line.to_string()];
    }
    let mut stages = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                stages.last_mut().unwrap().push(c);
            }
            '|' if !quoted => stages.push(String::new()),
            _ => stages.last_mut().unwrap().push(c),
        }
    }
    stages
}

/// Run a command line with pipes as COMMAND.COM does, through files: the
/// first command writes one, which the second reads as its input and so
/// on. The first runs now, the others as batch lines once the one before
/// has (a program has ended), and the files are deleted after the last.
fn start_pipe(cpu: &mut Cpu, stages: &[String]) {
    if stages.iter().any(|stage| stage.trim().is_empty()) {
        return crate::video::print_string(cpu, "Syntax error\r\n");
    }
    let Some(files) = pipe_files(cpu, stages.len() - 1) else {
        return crate::video::print_string(cpu, "Intermediate file error during pipe\r\n");
    };
    // The pipe's redirections go after the command's own, and take their
    // place. No blank comes before them, as a program's command tail would
    // have it.
    let lines = (1..stages.len())
        .map(|i| match files.get(i) {
            Some(output) => format!("{}<{}>{}", stages[i], files[i - 1], output),
            None => format!("{}<{}", stages[i], files[i - 1]),
        })
        .collect();
    // Before the first command runs: a batch file or FOR it starts goes on
    // top, and the pipe on after it.
    cpu.batch.push_pipe(lines, files.clone(), cpu.actor);
    run_command_line(cpu, &format!("{}>{}", stages[0], files[0]));
}

/// `count` new, empty files for a pipe, PIPEn.$$$: in the directory TEMP
/// (or TMP) names, else at the root of the current drive, else of C:.
/// None if they can't be made. The directory is in 8.3 names, since a
/// redirection's name ends at a blank (`split_redirections`), as
/// `SET TEMP=C:/My Temp` has.
fn pipe_files(cpu: &mut Cpu, count: usize) -> Option<Vec<String>> {
    let current = crate::disk::drive_letter(cpu.bus.disk.get_current_drive());
    let directories = [cpu.get_env("TEMP"), cpu.get_env("TMP")]
        .into_iter()
        .flatten()
        .filter(|dir| cpu.bus.disk.is_directory(dir))
        .map(|dir| crate::win32::kernel32::path::short_path(cpu, dir))
        .map(|dir| dir.trim_end_matches('\\').to_string())
        .chain([format!("{}:", current), "C:".to_string()]);
    for directory in directories.collect::<Vec<_>>() {
        let disk = &mut cpu.bus.disk;
        let mut files = Vec::new();
        for n in 1..1000 {
            if files.len() == count {
                return Some(files);
            }
            let path = format!("{}\\PIPE{}.$$$", directory, n);
            if disk.exists(&path) {
                continue;
            }
            if disk.write_whole_file(&path, &[], None).is_err() {
                break;
            }
            files.push(path);
        }
        for path in &files {
            let _ = disk.delete_file(path);
        }
    }
    None
}

/// Run `call`, which opens or makes the files of `redirect`, as a long-name
/// call if their names are in quotes.
fn by_names_of<R>(cpu: &mut Cpu, redirect: &Redirections, call: impl FnOnce(&mut Cpu) -> R) -> R {
    let was = cpu.bus.disk.set_long_name_call(redirect.quoted);
    let result = call(cpu);
    cpu.bus.disk.set_long_name_call(was);
    result
}

/// What a built-in reads from `<file`: the file, nothing from a device
/// other than CON, or None, the keyboard, from CON.
fn redirected_input(cpu: &Cpu, path: &str) -> Option<Vec<u8>> {
    match crate::disk::char_device(path) {
        Some(crate::disk::CharDevice::Con) => None,
        Some(_) => Some(Vec::new()),
        None => Some(cpu.bus.disk.file_data(path).and_then(|file| file.read().ok()).map(|b| b.to_vec()).unwrap_or_default()),
    }
}

/// Where a command line sends its output and takes its input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Redirections {
    /// `>file`, or `>>file` to add to it (true).
    pub output: Option<(String, bool)>,
    /// `<file`.
    pub input: Option<String>,
    /// Whether one of the names is in double quotes, which go: the files
    /// are then found and made by their long names, as COMMAND.COM in
    /// Windows 98 SE does for `>"My File.txt"`.
    pub quoted: bool,
}

/// A command line without its redirections (`>file`, `>>file`, `<file`),
/// and them. What comes after a '|' is left out (see `split_pipes`).
pub fn take_redirections(line: &str) -> (String, Redirections) {
    let (rest, redirect) = split_redirections(line);
    (rest.trim_end().to_string(), redirect)
}

/// `take_redirections`, with the blanks at the end of the line.
fn split_redirections(line: &str) -> (String, Redirections) {
    let mut redirect = Redirections::default();
    let mut rest = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                rest.push(c);
            }
            '>' | '<' if !quoted => {
                let append = c == '>' && chars.next_if_eq(&'>').is_some();
                while chars.next_if(|&c| " \t,;=".contains(c)).is_some() {}
                // The name ends where a command's argument does
                // (fixtures/probe-quoted-names): `ECHO A>B,C` writes "A,C".
                let mut name = String::new();
                let mut in_quotes = false;
                let mut name_quoted = false;
                // COMMAND.COM ends it at a '/' too. Here that separates
                // folders, as in `ECHO x>C:/GAME/A.TXT`, a line that
                // players' configurations have.
                let ends = |c: char| " \t<>|,;=".contains(c);
                while let Some(c) = chars.next_if(|&c| in_quotes || !ends(c)) {
                    if c == '"' {
                        in_quotes = !in_quotes;
                        name_quoted = true;
                        redirect.quoted = true;
                    } else {
                        name.push(c);
                    }
                }
                // `""` is no name, and redirects nothing.
                if name.is_empty() && name_quoted {
                    continue;
                }
                if c == '>' {
                    redirect.output = Some((name, append));
                } else {
                    redirect.input = Some(name);
                }
            }
            '|' if !quoted => break,
            _ => rest.push(c),
        }
    }
    (rest, redirect)
}

/// Where a built-in command's redirected output goes: into the file
/// (after what it had with >>), or nowhere for NUL.
fn write_redirected(cpu: &mut Cpu, redirect: &Redirections, captured: &[u8]) {
    let Some((path, append)) = &redirect.output else { return };
    match crate::disk::char_device(path) {
        Some(crate::disk::CharDevice::Con) => {
            return crate::video::on_console(cpu, |cpu| {
                crate::video::print_console(cpu, captured)
            });
        }
        Some(device) => {
            if let Some(n) = device.com_port() {
                for &byte in captured {
                    cpu.bus.serial_send(n, byte);
                }
            }
            if device == crate::disk::CharDevice::Prn {
                for &byte in captured {
                    cpu.bus.printer_put(byte);
                }
            }
            return;
        }
        None => {}
    }
    let disk = &mut cpu.bus.disk;
    // A file another program made since a read that lacked it keeps what
    // it has (`look_again`).
    if *append {
        disk.look_again();
    }
    let written = if *append && disk.exists(path) {
        disk.append_to_file(path, captured)
    } else {
        disk.write_whole_file(path, captured, None)
    };
    if written.is_err() {
        crate::video::print_string(cpu, "File creation error\r\n");
    }
}

/// The file a `>` redirection writes to, made empty, or with `keep`, for
/// a `>>` one, made if it isn't there. A device (NUL, CON) is left alone.
/// Whether the file could be made.
fn create_output(bus: &mut Bus, path: &str, keep: bool) -> bool {
    if crate::disk::char_device(path).is_some() {
        return true;
    }
    // A folder's name, and a read-only file, which >> doesn't add to
    // either.
    if bus.disk.get_file_attribute(path).is_ok_and(|attribute| attribute & 0x11 != 0) {
        return false;
    }
    // A file another program made since a read that lacked it is there,
    // and >> leaves it as it is (`look_again`).
    if keep {
        bus.disk.look_again();
    }
    (keep && bus.disk.exists(path))
        || bus.disk.write_whole_file(path, &[], None).is_ok()
}

/// Give a program started from the shell the files its command line
/// redirected: its handle 1 (standard output) and 0 (standard input). The
/// shell made the output file before it looked for the program
/// (`create_output`).
fn redirect_program(cpu: &mut Cpu, redirect: &Redirections) {
    let psp = cpu.current_psp;
    let bus = &mut cpu.bus;
    if let Some((path, append)) = &redirect.output
        && let Ok(sft) = bus.disk.open_file(path, 0x01, psp)
    {
        if *append {
            let _ = bus.disk.seek_file(sft, 0, 2);
        }
        crate::dos_files::replace(bus, psp, 1, sft);
    }
    if let Some(path) = &redirect.input
        && let Ok(sft) = bus.disk.open_file(path, 0x00, psp)
    {
        crate::dos_files::replace(bus, psp, 0, sft);
    }
    crate::dos_files::flush(bus);
}

/// Start a program or batch file from the shell with its command line
/// arguments, in upper memory with `high` (LOADHIGH). With no extension we
/// probe .com, .exe, then .bat, matching COMMAND.COM's precedence. A loaded
/// program starts at the CS:IP the loader set. False if there is none.
pub fn run_program(cpu: &mut Cpu, command: &str, args: &str, high: bool) -> bool {
    start(cpu, command, args, high, false).is_some()
}

/// What `start` started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Started {
    Program,
    Batch,
}

/// CALL: run a command line as the shell does, but a batch file on top of
/// the one running, which goes on after it.
pub fn call(cpu: &mut Cpu, line: &str) {
    let (command, args) = split_command(line);
    if names_nothing(cpu, command, args) {
        return;
    }
    if CommandDispatcher::new().dispatch(cpu, command, args) {
        return;
    }
    if start(cpu, command, args, false, true).is_none() {
        bad_command(cpu);
    }
}

/// `call` for a built-in that has to know whether the program or batch
/// file `command` started, with `args` as they follow the name on a line.
/// It runs no built-in and doesn't ask the almanac. False if there is no
/// such program, or it can't be loaded.
pub(crate) fn call_program(cpu: &mut Cpu, command: &str, args: &str) -> bool {
    start(cpu, command, args, false, true).is_some()
}

/// The command tail a program gets for `args`, what follows its name on
/// the command line: all of it as it was typed, blanks too, as COMMAND.COM
/// of Windows 98 SE gives it (fixtures/probe-dos-command-line). Arguments
/// that came without what set them off from the name get a blank.
pub fn command_tail(args: &str) -> Vec<u8> {
    let mut tail = crate::dosstr::to_bytes(args);
    if tail.first().is_some_and(|c| !b" \t/=,;".contains(c)) {
        tail.insert(0, b' ');
    }
    tail.truncate(126);
    tail
}

/// Whether the command line that `split_command` split into `command`
/// and `args` has no name to run, and then does what such a line does: a
/// line of blanks, or one that starts with a switch (`/X`), does nothing,
/// and so does `""` alone, as on Windows 98. `"" X` names a program that
/// isn't there.
fn names_nothing(cpu: &mut Cpu, command: &str, args: &str) -> bool {
    if !unquote(command).is_empty() {
        return false;
    }
    if !command.is_empty() && !args.trim().is_empty() {
        bad_command(cpu);
    }
    true
}

/// Say that a command line's program wasn't found: on standard error on
/// the host's terminal, where it fails the run (`rust-dos run`).
pub fn bad_command(cpu: &mut Cpu) {
    if let Some(console) = cpu.host_console.as_mut() {
        console.to_stderr = true;
        console.not_found = true;
    }
    // On the screen, also for a CALL with its output in a file.
    crate::video::print_error(cpu, "Bad command or file name.\r\n");
    if let Some(console) = cpu.host_console.as_mut() {
        console.to_stderr = false;
    }
}

/// `run_program`, with `args` as they follow the name on the line, and
/// with `call` a batch file on top of the one running.
fn start(cpu: &mut Cpu, command: &str, args: &str, high: bool, call: bool) -> Option<Started> {
    cpu.bus.disk.look_again();
    let path = find_program(cpu, command)?;
    if path.to_ascii_uppercase().ends_with(".BAT") {
        return cpu
            .start_batch_file(&path, command, args.trim(), call)
            .then_some(Started::Batch);
    }
    if cpu.secondary.is_some() {
        // A secondary COMMAND.COM runs it with EXEC, by its full path in
        // 8.3 names (fixtures/probe-dos-command-line).
        let short = crate::win32::short_path(cpu, &cpu.program_path(&path));
        if let Some(dispatch) = cpu.secondary.as_mut() {
            dispatch.exec = Some((short, args.to_string()));
        }
        return Some(Started::Program);
    }
    crate::shell::plant_transient(cpu);
    let started = load_program(cpu, &path, args, high);
    if !started {
        *cpu.batch.crlf.transient = None;
    }
    started.then_some(Started::Program)
}

/// Where the program or batch file `command` is, as COMMAND.COM looks for
/// it: where it says when it names a directory or drive, else in the
/// current directory and then in those of PATH, in order. Without an
/// extension it is a .COM, .EXE or .BAT file, the first of them in the
/// first directory that has one; other extensions don't run. With the
/// built-in Windows on, a screen saver named with its .SCR extension runs
/// too, as Windows starts one (`SCRANTIC.SCR /s`): it is a Windows
/// program under another extension.
pub fn find_program(cpu: &Cpu, command: &str) -> Option<String> {
    const RUNNABLE: [&str; 3] = [".COM", ".EXE", ".BAT"];
    // A name from `split_command` may keep its quotes.
    let command = &*unquote(command);
    let name = command.rsplit(['\\', '/', ':']).next().unwrap_or(command);
    // The extension from its dot on. Names are byte strings turned into
    // chars, so a fixed-length slice from the end can split a char.
    let ext = name.rfind('.').map(|dot| &name[dot..]);
    let is_scr = ext.is_some_and(|ext| ext.eq_ignore_ascii_case(".SCR"));
    let names: Vec<String> = match ext {
        Some(ext) if RUNNABLE.iter().any(|r| ext.eq_ignore_ascii_case(r)) => {
            vec![command.to_string()]
        }
        Some(_) if is_scr && cpu.bus.win32.enabled => vec![command.to_string()],
        Some(_) => return None,
        None => RUNNABLE
            .iter()
            .map(|r| format!("{}{}", command, r))
            .collect(),
    };
    // A saver is a Windows program, so a .SCR file has to be an MZ image;
    // without the check its bytes would run as a .COM.
    let is_mz = |p: &str| {
        cpu.bus
            .disk
            .program_data(p)
            .and_then(|file| file.read().ok())
            .is_some_and(|b| b.starts_with(b"MZ"))
    };
    // A name that 8.3 names don't find on a disk image is looked for by
    // its long name, and runs by its DOS path, as COMMAND.COM in Windows
    // 95 and 98 runs `"Run Me.exe"`.
    let find = |dir: &str| {
        names.iter().map(|n| format!("{}{}", dir, n)).find_map(|p| {
            let path = match cpu.bus.disk.is_program_file(&p) {
                true => p,
                false => cpu.bus.disk.fat_file_by_long_name(&p)?,
            };
            (!is_scr || is_mz(&path)).then_some(path)
        })
    };
    if let Some(path) = find("") {
        return Some(path);
    }
    if name.len() != command.len() {
        return None;
    }
    let path = cpu.get_env("PATH").unwrap_or("");
    // Windows starts DOS with its own folders in PATH, for NOTEPAD and
    // START, say (case CP.OUT of fixtures/probe-dos-starts-windows). PATH
    // here is the user's, so they come after it.
    let windows = if cpu.bus.win32.enabled { "C:\\WINDOWS;C:\\WINDOWS\\COMMAND" } else { "" };
    let dirs = path.split(';').chain(windows.split(';'));
    dirs.map(str::trim).filter(|dir| !dir.is_empty()).find_map(|dir| {
        if dir.ends_with(['\\', ':']) { find(dir) } else { find(&format!("{}\\", dir)) }
    })
}

/// Load a program from the shell with its command line arguments. It is
/// the program a report to the almanac is about (`last_program`), so the
/// game fixes the report names (`Bus::game_fixes_applied`) start afresh
/// with it, before its file loads: those of the programs before it were
/// for them. A program that doesn't load leaves them as they were.
fn load_program(cpu: &mut Cpu, filename: &str, args: &str, high: bool) -> bool {
    crate::wrappers::last_disc_goes(&mut cpu.bus, filename);
    let fixes_before = std::mem::take(&mut cpu.bus.game_fixes_applied);
    let loaded = if high { cpu.load_executable_high(filename) } else { cpu.load_executable(filename, None) };
    if !loaded {
        cpu.bus.game_fixes_applied = fixes_before;
        return false;
    }
    // Its full path, as the current folder is another one later.
    let path = cpu.bus.disk.qualify_path(filename);
    cpu.almanac.last_program = Some(path.unwrap_or_else(|| filename.to_string()));
    cpu.set_command_tail(cpu.current_psp, args);
    let ax = crate::interrupts::fcb::set_psp_fcbs(&mut cpu.bus, cpu.current_psp, &crate::dosstr::to_bytes(args));
    cpu.set_ax(ax);
    true
}

/// Where the instruction at CS:EIP is, as `fetch_location` found it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct At {
    pub eip: u32,
    /// Its linear address.
    pub lin_ip: u32,
    pub cs_limit: u32,
    /// A 32-bit code segment.
    pub code32: bool,
    pub phys_ip: usize,
    /// Its bytes are all in RAM at `phys_ip`, so it can be decoded in place
    /// and cached.
    pub cacheable: bool,
    /// It is in the code window, whose check leaves room for the longest
    /// instruction below the CS limit.
    pub in_window: bool,
}

/// Run one instruction or emulator service trap at CS:IP, and with
/// `CHAIN` the ones after it that `chain` can run.
#[inline(always)]
fn instruction<const HOT: bool, const CHAIN: bool, const PROF: bool>(
    cpu: &mut Cpu,
    fetch: &mut Fetch,
    hook: &mut dyn ExecHook,
) -> Option<StopReason> {
    // This instruction ends the interrupt shadow of the previous one,
    // unless the hook stops the machine before it runs.
    let shadow = std::mem::take(&mut cpu.irq_shadow);
    let at = fetch_location(cpu, fetch)?;
    let before = cpu.executed;
    let stop = execute_at::<HOT, CHAIN, PROF>(cpu, fetch, hook, at);
    if HOT && shadow && stop == Some(StopReason::Paused) && cpu.executed == before {
        cpu.irq_shadow = true;
    }
    stop
}

/// Run translated code from CS:EIP, or the instruction there through the
/// interpreter where there is none: outside the code window, in the shell,
/// and in the page of the mouse driver's stub, which lets the next event
/// handler call in once it clears its busy byte (see `mouse::callback_busy`):
/// the interpreter looks for one after every instruction. With `single`,
/// translated blocks hold one instruction.
#[inline(always)]
fn dynamic<const HOT: bool, const PROF: bool>(
    cpu: &mut Cpu,
    fetch: &mut Fetch,
    hook: &mut dyn ExecHook,
    Blocks { single, ahead }: Blocks,
) -> Option<StopReason> {
    let at = fetch_location(cpu, fetch)?;
    if HOT && hook.before_exec(cpu, at.phys_ip, fetch.ram) {
        return Some(StopReason::Paused);
    }
    // (Outside the code window `locate` just opened one there. An
    // instruction in the page's last 15 bytes is never in it: `locate` has
    // found it, and blocks may start there where the code generator checks
    // the next page as the fetch does.)
    let translatable = (at.in_window
        || fetch.window.phys(cpu, at.eip, at.lin_ip, at.cs_limit).is_some()
        || crate::dynrec::TAIL_STARTS && in_tail(cpu, &at, fetch.ram.len()))
        && at.phys_ip >> 12 != crate::mouse::CALLBACK_STUB >> 12
        && !cpu.in_shell_code()
        && !crate::dynrec::trap_for_interpreter(cpu, at.phys_ip, at.code32);
    if !translatable {
        return execute_at::<false, false, PROF>(cpu, fetch, hook, at);
    }
    // What the code window depends on, before the blocks run.
    let window = (cpu.tlb.epoch, cpu.cpl, cpu.bus.a20_mask());
    let run = match ahead {
        Some(head) => fetch.dynrec.run_ahead(cpu, &at, head),
        None => fetch.dynrec.run(cpu, &at, single),
    };
    match run {
        // No block runs here (or none fits before the timer event, which
        // the interpreter then runs up to): the interpreter goes on through
        // the simple instructions after this one, as on its own, unless
        // a hook has to see one of them, or the HLT that ends them. (On
        // the way to a loop's head the loop looks before each
        // instruction.)
        Run::Interpret if !single && !HOT && ahead.is_none() => {
            execute_at::<false, true, PROF>(cpu, fetch, hook, at)
        }
        Run::Interpret => execute_at::<false, false, PROF>(cpu, fetch, hook, at),
        Run::Ran { page } => {
            fetch.window.moved(page, window);
            finish_instruction(cpu);
            None
        }
        Run::Fault { fault, phys_ip, page } => {
            fetch.window.moved(page, window);
            after_fault(cpu, fault, fetch.ram, phys_ip);
            cpu.bus.clock.icount += 1;
            finish_instruction(cpu);
            None
        }
        Run::Panic(payload) => std::panic::resume_unwind(payload),
    }
}

/// Whether the next instruction can run in translated code, as far as the
/// CPU's state goes. (Whether translated code runs at all is the loop's
/// `DYN`, which `run_batch` works out once a batch.)
#[inline(always)]
fn translates(cpu: &Cpu) -> bool {
    !cpu.irq_shadow && !cpu.get_cpu_flag(CpuFlags::TF) && !cpu.code_breakpoints()
}

/// How `dynamic` runs translated blocks.
#[derive(Clone, Copy)]
struct Blocks {
    /// One instruction each.
    single: bool,
    /// On the way to a loop's head (`Observe::head_ahead`): one block at a
    /// time, none with the head in it.
    ahead: Option<Option<u32>>,
}

impl Blocks {
    const SINGLE: Self = Self { single: true, ahead: None };
}

/// Whether the instruction `locate` found at `at` is in the last 15 bytes
/// of a page all in RAM (`ram_len` bytes): where the code window would
/// have it if it went on to the page's end (see `CodeWindow::open`), and
/// the TLB holds the next page (with paging), which `locate` has just
/// looked up: where it doesn't, that lookup failed, and the block's code
/// would leave before its first instruction (`EXIT_NEXT_PAGE`). The next
/// page needn't follow it in RAM: an instruction that runs on into it
/// takes its bytes there from where the TLB maps it (`BlockData::crosses`).
fn in_tail(cpu: &Cpu, at: &At, ram_len: usize) -> bool {
    at.lin_ip >= 0x1000
        && at.lin_ip & 0xFFF >= 0x1000 - PAGE_TAIL
        && at.eip as u64 + PAGE_TAIL as u64 - 1 <= at.cs_limit as u64
        && (at.phys_ip | 0xFFF) < ram_len
        && cpu.translated((at.lin_ip | 0xFFF).wrapping_add(1), cpu.cpl == 3).is_some()
}

/// Find the instruction at CS:EIP: in the code window, or else through
/// `locate`, which raises the fault an instruction fetch takes (and returns
/// None, as it does when the tripwire goes off).
#[inline(always)]
fn fetch_location(cpu: &mut Cpu, fetch: &mut Fetch) -> Option<At> {
    let eip = cpu.eip();
    let cs = cpu.seg_cache(Seg::CS);
    let (cs_limit, code32, lin_ip) = (cs.limit, cs.attr & ATTR_DB != 0, cs.base.wrapping_add(eip));
    let (phys_ip, cacheable, in_window) = match fetch.window.phys(cpu, eip, lin_ip, cs_limit) {
        Some(phys_ip) => (phys_ip, true, true),
        None => {
            let (phys_ip, cacheable) = locate(cpu, fetch, eip, lin_ip, cs_limit)?;
            (phys_ip, cacheable, false)
        }
    };
    Some(At { eip, lin_ip, cs_limit, code32, phys_ip, cacheable, in_window })
}

/// Run the instruction `fetch_location` found. `HOOK` calls the
/// debugger's `before_exec` first; `CHAIN` goes on with the instructions
/// after a simple one in `chain`; `PROF` notes it for the profiler.
#[inline(always)]
fn execute_at<const HOOK: bool, const CHAIN: bool, const PROF: bool>(
    cpu: &mut Cpu,
    fetch: &mut Fetch,
    hook: &mut dyn ExecHook,
    at: At,
) -> Option<StopReason> {
    let At { eip, lin_ip, cs_limit, code32, phys_ip, cacheable, in_window } = at;
    if HOOK && hook.before_exec(cpu, phys_ip, fetch.ram) {
        return Some(StopReason::Paused);
    }
    let breakpoints = cpu.code_breakpoints();
    if breakpoints && cpu.instruction_breakpoint(lin_ip) {
        return None;
    }
    if PROF {
        note_instruction(cpu, eip, code32);
    }
    cpu.executed += 1;

    // Decode via the decoded-instruction cache. On a hit (the common case
    // inside hot loops) iced's decoder is skipped entirely. An instruction
    // that may continue on a page that isn't next to its own in physical
    // memory, or runs past the end of RAM, is fetched byte by byte and not
    // cached.
    let slow;
    let (instr, handler, simple) = if cacheable {
        // The generations of the blocks holding the first and last byte
        // an instruction can have: a write to either changes the sum.
        let gens = &cpu.bus.page_gen;
        debug_assert!((phys_ip + 14) >> GEN_SHIFT < gens.len());
        // SAFETY: a cacheable instruction's 16 bytes are all in RAM, and
        // there is a generation for every block of RAM.
        let page_gen = unsafe {
            gens.get_unchecked(phys_ip >> GEN_SHIFT).wrapping_add(*gens.get_unchecked((phys_ip + 14) >> GEN_SHIFT))
        };
        match fetch.cache.get(phys_ip, eip, code32, page_gen) {
            Some(hit) => hit,
            None => decode_cached(
                fetch,
                &mut cpu.bus.code_blocks,
                &mut cpu.code386,
                phys_ip,
                eip,
                code32,
                page_gen,
            ),
        }
    } else {
        match fetch_slow(cpu, lin_ip, phys_ip) {
            // All 16 bytes: the decode is kept with them.
            Ok((bytes, 16)) => {
                let (instr, handler) = fetch.cache.get_or_decode_bytes(phys_ip, eip, code32, &bytes, || {
                    Decoder::with_ip(if code32 { 32 } else { 16 }, &bytes, eip as u64, DecoderOptions::NONE).decode()
                });
                (instr, handler, false)
            }
            Ok((bytes, len)) => {
                let mut decoder =
                    Decoder::with_ip(if code32 { 32 } else { 16 }, &bytes[..len], eip as u64, DecoderOptions::NONE);
                slow = decoder.decode();
                // The instruction needs bytes from a page that can't be
                // fetched.
                if decoder.last_error() == iced_x86::DecoderError::NoMoreBytes
                    && let Err(fault) = fetch_second_page(cpu, lin_ip)
                {
                    cpu.raise(fault);
                    return None;
                }
                (&slow, crate::instructions::execute_instruction as Handler, false)
            }
            Err(fault) => {
                cpu.raise(fault);
                return None;
            }
        }
    };

    let next_eip = eip.wrapping_add(instr.len() as u32);
    if !in_window && next_eip - 1 > cs_limit {
        // The instruction's last bytes lie past the segment limit.
        cpu.raise(Fault::gp(0));
        return None;
    }
    let start_esp = cpu.esp();
    // TF as the instruction begins: the single-step trap follows it.
    let traced = cpu.get_cpu_flag(CpuFlags::TF);
    cpu.set_eip(next_eip);
    let mut chains = CHAIN && simple && !traced && !breakpoints;
    match handler(cpu, instr) {
        Ok(()) => {
            if traced {
                trap_after(cpu, instr);
            }
        }
        Err(fault) => {
            chains = false;
            // A fault leaves the instruction undone: EIP back on it, and ESP
            // as it was (the handlers commit everything else last).
            cpu.set_eip(eip);
            cpu.set_esp(start_esp);
            // An emulator service counts as one instruction. One that left
            // TF clear entered a handler, which drops the trap as INT n does
            // (`trap_after`).
            if after_fault(cpu, fault, fetch.ram, phys_ip)
                && traced
                && cpu.get_cpu_flag(CpuFlags::TF)
            {
                cpu.single_step_trap();
            }
        }
    }
    cpu.bus.clock.icount += 1;
    finish_instruction(cpu);
    if chains && cpu.state == CpuState::Running && !cpu.in_shell_code() {
        chain::<PROF>(cpu, fetch, code32);
    }
    None
}

/// Run on from a simple instruction (see `instructions::simple`), which
/// changed nothing the execution loop checks between instructions but EIP,
/// so the ones after it need only what else can change looked at: the next
/// timer event, an interrupt request, the code window, and the decoded-
/// instruction cache. Stops after an instruction that isn't simple or
/// faults, and before one the loop has to find or decode itself.
#[inline(always)]
fn chain<const PROF: bool>(cpu: &mut Cpu, fetch: &mut Fetch, code32: bool) {
    let cs = cpu.seg_cache(Seg::CS);
    let (cs_base, cs_limit) = (cs.base, cs.limit);
    let CodeWindow { lin: window_lin, len: window_len, phys: window_phys, .. } = fetch.window;
    // Interrupts are only delivered with IF set, which stays as it is.
    let interruptible = cpu.get_cpu_flag(CpuFlags::IF);
    loop {
        let clock = &cpu.bus.clock;
        if clock.icount >= clock.deadline || (interruptible && cpu.bus.irq_ready) {
            return;
        }
        let eip = cpu.eip();
        let offset = cs_base.wrapping_add(eip).wrapping_sub(window_lin);
        if offset >= window_len || eip as u64 + PAGE_TAIL as u64 - 1 > cs_limit as u64 {
            return;
        }
        let phys_ip = window_phys + offset as usize;
        let gens = &cpu.bus.page_gen;
        // SAFETY: as in `execute_at`: the window's instructions are all in RAM.
        let page_gen = unsafe {
            gens.get_unchecked(phys_ip >> GEN_SHIFT).wrapping_add(*gens.get_unchecked((phys_ip + 14) >> GEN_SHIFT))
        };
        let Some((instr, handler, simple)) = fetch.cache.get(phys_ip, eip, code32, page_gen) else {
            return;
        };
        if PROF {
            note_instruction(cpu, eip, code32);
        }
        cpu.executed += 1;
        let start_esp = cpu.esp();
        cpu.set_eip(eip.wrapping_add(instr.len() as u32));
        let done = match handler(cpu, instr) {
            Ok(()) => !simple,
            Err(fault) => {
                cpu.set_eip(eip);
                cpu.set_esp(start_esp);
                after_fault(cpu, fault, fetch.ram, phys_ip);
                true
            }
        };
        cpu.bus.clock.icount += 1;
        if done {
            finish_instruction(cpu);
            return;
        }
    }
}

/// Note the interpreter's instruction at CS:EIP for the profiler.
#[inline(always)]
fn note_instruction(cpu: &Cpu, eip: u32, code32: bool) {
    let mode = profile::Mode::of(cpu.pe(), cpu.v86(), code32);
    profile::set_guest(profile::Loc::guest(profile::Engine::Interp, mode, cpu.cs(), eip));
}

/// Decode the instruction at `phys_ip` into the decoded-instruction
/// cache, on a miss, and count in `code386` 16-bit code that uses
/// 32-bit operands or addresses (`Cpu::code386`).
#[cold]
#[inline(never)]
fn decode_cached<'a>(
    fetch: &'a mut Fetch,
    code_blocks: &mut [u8],
    code386: &mut u32,
    phys_ip: usize,
    eip: u32,
    code32: bool,
    page_gen: u32,
) -> crate::instr_cache::Decoded<'a> {
    if !code32 && crate::cpu::program_386_code(phys_ip, &fetch.ram[phys_ip..phys_ip + 15]) {
        *code386 = code386.saturating_add(1);
    }
    let (decoder16, decoder32) = (&mut fetch.decoder16, &mut fetch.decoder32);
    fetch.cache.decode(phys_ip, eip, code32, page_gen, fetch.ram, |slot| {
        let decoder = if code32 { decoder32 } else { decoder16 };
        decoder.set_position(phys_ip).unwrap();
        decoder.set_ip(eip as u64);
        decoder.decode_out(slot);
        // Writes to the blocks the instruction is in must bump their
        // generations from now on (see `Bus::code_blocks`).
        let last = if slot.is_invalid() { 14 } else { slot.len() - 1 };
        for block in &mut code_blocks[(phys_ip >> GEN_SHIFT).saturating_sub(1)..=(phys_ip + last) >> GEN_SHIFT] {
            *block |= crate::bus::CODE_BLOCK;
        }
    })
}

/// The single-step trap after `instr`, which began with TF set, unless the
/// instruction entered an interrupt handler (INT n, INT3, INT1 and INTO
/// clear TF and drop the trap; the handler's IRET brings TF back for the
/// instruction after them), or loaded SS, whose trap waits for the
/// instruction after it, as the interrupts do.
#[cold]
fn trap_after(cpu: &mut Cpu, instr: &Instruction) {
    use iced_x86::{Mnemonic, Register};
    let entered = matches!(instr.mnemonic(), Mnemonic::Int | Mnemonic::Int3 | Mnemonic::Int1 | Mnemonic::Into)
        && !cpu.get_cpu_flag(CpuFlags::TF);
    let loads_ss =
        matches!(instr.mnemonic(), Mnemonic::Mov | Mnemonic::Pop) && instr.op0_register() == Register::SS;
    if !entered && !loads_ss {
        cpu.single_step_trap();
    }
}

/// An instruction at `phys_ip` faulted and was undone: deliver the fault,
/// unless it is the #UD of an emulator service trap, which runs instead.
/// Returns true for a service trap. A trap whose last bytes are on a page
/// that isn't there takes that page's fault instead (`trap_page_missing`).
pub(crate) fn after_fault(cpu: &mut Cpu, fault: Fault, ram: &[u8], phys_ip: usize) -> bool {
    let service = if fault == Fault::UD {
        service_trap(cpu, ram, phys_ip)
    } else {
        Ok(false)
    };
    let service = match service {
        Ok(ran) => ran,
        Err(page_fault) => {
            cpu.raise(page_fault);
            return false;
        }
    };
    if !service {
        cpu.raise(fault);
    }
    service
}

/// After an instruction has run (or faulted): carry out a reset the
/// keyboard controller or port 92h asked for, and skip the time a HLT
/// waits.
#[inline(always)]
pub(crate) fn finish_instruction(cpu: &mut Cpu) {
    if cpu.bus.reset_requested {
        // The keyboard controller or port 92h pulsed the reset line.
        cpu.bus.reset_requested = false;
        cpu.bus.log_string("[CPU] Reset requested");
        cpu.reset();
        cpu.bus.refresh_irq();
    }

    if cpu.state != CpuState::Running {
        halt(cpu);
    }
}

/// A HLT that a level 3 program ran and the built-in DPMI host or the
/// V86 monitor took over. With interrupts on it waits for one, as the
/// processor's own HLT does. With them off it goes on at the next timer
/// event, as main did for every HLT: no probe has shown what these hosts
/// do then, and halting would hang the machine (#4024).
pub(crate) fn trapped_hlt(cpu: &mut Cpu) {
    if cpu.get_cpu_flag(CpuFlags::IF) {
        cpu.state = CpuState::Halted;
    } else if cpu.bus.clock.deadline != u64::MAX {
        cpu.bus.clock.skip_to_deadline();
    }
}

/// After an instruction that left the CPU halted or wanting the shell back.
/// HLT: nothing runs until the next interrupt, so skip ahead to the next
/// timer event. The CPU stays halted until an interrupt or an exception
/// is delivered (`Cpu::deliver_interrupt`, and a mouse handler's call in
/// `deliver_pending`), a reset comes, or the emulator sends it elsewhere
/// (the shell's command hand-off, the debugger's register writes and
/// calls). Until then `run` and `Cpu::step` pass the time from one timer
/// event to the next.
#[cold]
fn halt(cpu: &mut Cpu) {
    if cpu.state != CpuState::Halted {
        return;
    }
    cpu.halt_mouse = mouse_mark(cpu);
    if cpu.bus.clock.deadline != u64::MAX {
        cpu.bus.clock.skip_to_deadline();
    }
}

/// What the mouse's position, buttons and motion counters were.
fn mouse_mark(cpu: &Cpu) -> (i32, i32, u8, i16, i16) {
    let m = &cpu.bus.mouse;
    (m.x, m.y, m.buttons, m.mickey_x, m.mickey_y)
}

/// Take the mouse's mark again after a state was loaded. The mark isn't
/// in the state, and the one the CPU had is the machine's from before,
/// which would end at once a HLT that the state was saved in.
pub(crate) fn mark_halt_mouse(cpu: &mut Cpu) {
    cpu.halt_mouse = mouse_mark(cpu);
}

/// Whether the mouse moved or a button changed since the CPU halted, with
/// the built-in driver installed and interrupts on. A real mouse driver
/// unmasks its mouse's IRQ, which then ends a HLT; the built-in driver
/// raises none, so the change itself ends it, standing in for a driver
/// that unmasked its IRQ: the PICs' masks, which DOS leaves on IRQ 12,
/// don't hold it back (#4025 for a source). With interrupts off the IRQ
/// wouldn't end it either; a move made then is forgotten (#4031). A booted system has none of the built-in
/// driver (`bios::boot_ivt`), and its own driver's IRQ ends its HLTs.
fn mouse_moved(cpu: &Cpu) -> bool {
    cpu.bus.mouse.installed
        && cpu.bus.boot.is_none()
        && cpu.get_cpu_flag(CpuFlags::IF)
        && mouse_mark(cpu) != cpu.halt_mouse
}

/// Where the instruction at `eip` (linear address `lin_ip`) is, when it
/// isn't in the code window: its physical address, and whether its bytes
/// are all in RAM there so it can be decoded in place and cached. Raises
/// the fault an instruction fetch takes and returns None, as it does when
/// the tripwire goes off. Otherwise the page becomes the code window.
#[inline(never)]
fn locate(cpu: &mut Cpu, fetch: &mut Fetch, eip: u32, lin_ip: u32, cs_limit: u32) -> Option<(usize, bool)> {
    // Instruction fetch past the end of the code segment raises #GP(0).
    // (In 16-bit code, EIP runs on past FFFFh rather than wrapping.)
    if eip > cs_limit {
        cpu.raise(Fault::gp(0));
        return None;
    }
    let paging = cpu.cr0 & CR0_PG != 0;
    let phys_ip = if !paging {
        cpu.translate(lin_ip) as usize
    } else {
        let user = cpu.cpl == 3;
        match cpu.lin_to_phys(lin_ip, false, user) {
            Ok(p) => p as usize,
            Err(fault) => {
                cpu.raise(fault);
                return None;
            }
        }
    };

    // Tripwire: arriving in the IVT / BIOS data area with an application
    // context (DS not 0) almost always means a corrupted FAR pointer landed
    // us here.
    if cpu.cs() == 0
        && cpu.ip() < 0x100
        && cpu.dos_mode()
        && cpu.ds() != 0
        && cpu.ds() != cpu.transient_segment()
        && cpu.current_psp != 0
    {
        report_tripwire(cpu);
        cpu.state = CpuState::RebootShell;
        return None;
    }

    fetch.window.open(cpu, lin_ip, phys_ip, fetch.ram.len());
    // An instruction that starts near the end of a page may continue on the
    // next one. Where that page follows in physical memory too, as it
    // mostly does, its bytes lie together in RAM like any other's.
    let contiguous = !paging || lin_ip & 0xFFF <= 0xFF0 || next_page_follows(cpu, lin_ip, phys_ip);
    Some((phys_ip, contiguous && phys_ip + 16 <= fetch.ram.len()))
}

/// Whether the bytes at `phys_ip` are those of an emulator service trap
/// (FE /7 with a register operand): programs that poll the keyboard
/// through the BIOS get here millions of times. No block starts with one,
/// but for the built-in Windows's in a 32-bit program's code
/// (`dynrec::trap_for_interpreter`).
#[inline(always)]
pub(crate) fn is_service_trap(ram: &[u8], phys_ip: usize) -> bool {
    matches!(ram.get(phys_ip..phys_ip + 2), Some(&[0xFE, 0x38..=0x3B | crate::win32::TRAP]))
}

/// Run the emulator service ("BOP") at `phys_ip`, if there is one. BOPs use
/// the invalid FE /7 encodings and only work in real and virtual-8086 mode:
///
/// * `FE 38 vv`: the HLE handler of interrupt vv, entered through the
///   interrupt vector table; returns with a simulated IRET, or in
///   virtual-8086 mode through the BIOS's own (`return_from_hle`).
/// * `FE 39 vv`: an inline service vv; execution continues after it.
/// * `FE 3A vv`: a service the ROM's code calls in any mode, its RETF
///   after it (the Plug and Play BIOS's and APM's entry points).
/// * `FE 3B vv`: the DPMI host's entry points in the ROM (`dpmi::service`),
///   in the modes and at the privilege levels each is for.
/// * `FE 3E nn nn nn`: the built-in Windows's (`win32::service`): its
///   DLLs' functions, and its system's traps in the ROM, the function's
///   id the three bytes after it (`win32::trap`).
///
/// Err with the page fault to raise when the trap's last bytes are on a
/// page that isn't there (`trap_page_missing`).
fn service_trap(cpu: &mut Cpu, ram: &[u8], phys_ip: usize) -> Result<bool, Fault> {
    let [first, kind, vector] = match trap_bytes(cpu, ram, phys_ip) {
        Ok(bytes) => bytes,
        Err(missing) => return trap_page_missing(cpu, ram, phys_ip, missing),
    };
    if first != 0xFE {
        return Ok(false);
    }
    if kind == crate::win32::TRAP {
        return match trap_bytes(cpu, ram, phys_ip) {
            Ok([_, _, b0, b1, b2]) => {
                Ok(win32_trap(cpu, phys_ip, crate::win32::trap_id([b0, b1, b2])))
            }
            Err(missing) => trap_page_missing(cpu, ram, phys_ip, missing),
        };
    }
    if !trap_runs_here(cpu, kind, phys_ip) || kind == 0x3B && !crate::dpmi::accepts(cpu, vector) {
        return Ok(false);
    }
    bop(cpu, kind, vector);
    Ok(true)
}

/// Whether a trap of kind `kind` at `phys_ip` runs where the processor is
/// now, as far as its first two bytes tell. The far-call services work in
/// any mode, from the ROM (the Plug and Play BIOS's and APM's
/// protected-mode entry points); the built-in Windows's from the ROM or
/// the process's pages of stubs; the others in real and virtual-8086
/// mode. The DPMI host's entry points look at their vector too
/// (`dpmi::accepts`), and the built-in Windows at the id
/// (`win32::accepts`).
fn trap_runs_here(cpu: &Cpu, kind: u8, phys_ip: usize) -> bool {
    match kind {
        0x38 | 0x39 => !cpu.pm(),
        0x3A | 0x3B => crate::bus::Bus::is_rom(phys_ip),
        crate::win32::TRAP => {
            crate::bus::Bus::is_rom(phys_ip) || crate::win32::in_stub_page(cpu, phys_ip)
        }
        _ => false,
    }
}

/// The trap at `phys_ip`, whose bytes `trap_bytes` couldn't read
/// (`missing`). Where its last bytes are on a page that isn't there and
/// its first two are those of a trap that runs here, that page's fault,
/// with CR2 its address, as the processor's fetch of an instruction's
/// bytes takes it: the system puts the page there and the trap runs
/// again. Otherwise it is the invalid opcode it encodes.
fn trap_page_missing(
    cpu: &mut Cpu,
    ram: &[u8],
    phys_ip: usize,
    missing: Option<(Fault, u32)>,
) -> Result<bool, Fault> {
    let Some((fault, lin)) = missing else {
        return Ok(false);
    };
    // Both bytes are in the first page unless the trap starts in its last
    // byte, whose fetch takes the fault itself, for the ModR/M byte.
    match ram.get(phys_ip..phys_ip + 2) {
        Some(&[0xFE, kind]) if phys_ip & 0xFFF != 0xFFF && trap_runs_here(cpu, kind, phys_ip) => {
            cpu.cr2 = lin;
            Err(fault)
        }
        _ => Ok(false),
    }
}

/// Run the service of kind `kind` (38h to 3Bh) and vector `vector`, whose
/// trap is at CS:EIP and runs here (`service_trap`).
fn bop(cpu: &mut Cpu, kind: u8, vector: u8) {
    // A loop being proven to change nothing (`idle`) may only use services
    // that work on RAM alone: the others keep state of their own, or reach
    // devices.
    if *cpu.bus.observe.on && !crate::idle::pure_service(cpu, kind, vector) {
        cpu.bus.observe.opaque();
    }
    let trap = (cpu.cs(), cpu.eip());
    let _profile = profile::zone(match kind {
        0x38 => profile::Zone::hle(vector),
        0x39 => profile::Zone::HleInline,
        0x3A => profile::Zone::HleFar,
        _ => profile::Zone::Dpmi,
    });
    let ax = cpu.ax();
    if let Some(p) = &mut cpu.bus.profile {
        match kind {
            0x38 => p.hle[(vector as usize) << 8 | profile::counters::function(vector, ax) as usize] += 1,
            _ => p.services[(kind - 0x39) as usize][vector as usize] += 1,
        }
    }
    // An own-host extender can reflect mouse polls with IF clear throughout
    // the real-mode call. Deliver at the completed poll's return address,
    // never at this trap (which would run the service a second time).
    let mouse_poll =
        kind == 0x38 && vector == 0x33 && matches!(cpu.ax(), 0x0003 | 0x0005 | 0x0006 | 0x000B);
    // With paging on (under Windows, whose virtual machines have memory of
    // their own), the service reaches memory through the page tables, and
    // runs again once the system has put a page it found missing there.
    let paged = cpu.cr0 & crate::cpu::CR0_PG != 0;
    let before = paged.then(|| {
        cpu.bus.guest_paging = Some(cpu.guest_paging(cpu.cpl == 3));
        (cpu.snapshot(), cpu.bus.port_accesses.len())
    });
    if kind == 0x38 && vector == 0x21 && crate::interrupts::let_interrupts_in(cpu) {
        // The function runs after them, from the trap at `DOS_ENTRY`.
        cpu.bus.guest_paging = None;
        cpu.bus.refresh_irq();
        return;
    }
    match kind {
        0x38 => {
            if (*cpu.waits_at).is_some_and(|(cs, eip, _)| (cs, eip) == trap) {
                *cpu.waits_at = None;
            }
            let key_waits = cpu.bus.key_waits;
            cpu.bus.clear_disk_time();
            crate::interrupts::enter_hle(cpu, vector);
            crate::interrupts::handle_hle(cpu, vector);
            if let Some(before) = &before
                && guest_page_fault(cpu, before)
            {
                cpu.bus.clear_disk_time();
                return;
            }
            if cpu.pm() {
                // The service took the caller to protected mode (VCPI's
                // switch, AX=DE0Ch): its frame is gone with the call.
                cpu.bus.clear_disk_time();
                flush_stale_tlb(cpu);
                return;
            }
            // A service that tries again, an interrupt handler's, and one
            // that left the CPU stopped don't wait for their disks.
            let waits = !cpu.hle_retry
                && !(0x08..=0x0F).contains(&vector)
                && cpu.state == CpuState::Running;
            let disk_time = if waits {
                cpu.bus.disk_io.take_pending()
            } else {
                cpu.bus.clear_disk_time();
                0
            };
            if cpu.hle_retry {
                cpu.hle_retry = false;
                if vector == 0x16 && crate::shell::abandon_input(cpu) {
                    // Batch lines came while the prompt waited for a key.
                    cpu.idle = false;
                } else if vector == 0x21 && cpu.guest_v86() {
                    // DOS waiting for a key under a V86 monitor: its idle
                    // calls between the tries, for the monitor to see.
                    cpu.set_ip(crate::bios::DOS_IDLE);
                } else {
                    // Stay on the trap, with interrupts on as the BIOS's own
                    // wait loops have them; the caller's flags come back with
                    // its return frame.
                    cpu.set_cpu_flag(CpuFlags::IF, true);
                    let key = cpu.bus.key_waits != key_waits;
                    *cpu.waits_at = Some((cpu.cs(), cpu.eip(), key));
                }
            } else if disk_time > 0 {
                // Slow disk access: the service returns once it's done.
                crate::diskio::begin_wait(cpu, vector, disk_time);
            } else {
                crate::interrupts::return_from_hle(cpu, vector);
                if mouse_poll && cpu.dos_mode() && !cpu.get_cpu_flag(CpuFlags::IF) {
                    // A synchronous driver call, not a PIC IRQ: no EOI. With
                    // IF set the usual path delivers it. The trampoline
                    // preserves the poll's results, and its busy byte guards
                    // polls made by the callback.
                    crate::mouse::deliver_callback(cpu);
                }
            }
        }
        0x3B => crate::dpmi::service(cpu, vector),
        0x39 => {
            cpu.set_ip(cpu.ip().wrapping_add(3));
            // Only a CD drive's time is waited for here: the hard disk's
            // and the floppy's that these services charge (a secondary
            // COMMAND.COM's loads) stay as they were, for their noise.
            cpu.bus.drop_cd_time();
            crate::interrupts::handle_inline_bop(cpu, vector);
            if let Some(before) = &before
                && guest_page_fault(cpu, before)
            {
                cpu.bus.drop_cd_time();
                return;
            }
            // A read of the CD driver's (MSCDEX's) goes on once the drive
            // has read, with `cd_speed`, as one through INT 2Fh does. The
            // wait's frame is a real-mode one, so a service that left the
            // CPU in protected mode doesn't wait.
            if cpu.state == CpuState::Running && !cpu.pm() {
                let cd_time = cpu.bus.disk_io.take_cd_pending();
                if cd_time > 0 {
                    crate::diskio::wait_before(cpu, cd_time);
                }
            } else {
                cpu.bus.drop_cd_time();
            }
        }
        _ => {
            cpu.set_eip(cpu.eip().wrapping_add(3));
            crate::interrupts::handle_far_service(cpu, vector);
            if let Some(before) = &before
                && guest_page_fault(cpu, before)
            {
                return;
            }
        }
    }
    flush_stale_tlb(cpu);
    cpu.bus.guest_paging = None;
    if std::mem::take(&mut cpu.bus.observe.polled) {
        crate::idle::service_polled(cpu, trap.0, trap.1);
    }
    if cpu.idle {
        // A BIOS service is waiting for input: skip ahead to the next
        // timer event instead of spinning on the retry.
        cpu.idle = false;
        cpu.bus.clock.skip_to_deadline();
    }
    // Services change what may interrupt (INT 33h's mouse event mask).
    cpu.bus.refresh_irq();
}

/// The first `N` bytes of the trap at `phys_ip`, at CS:EIP, as the
/// processor fetches them: a trap that begins near the end of a page goes
/// on in the page its linear address goes on in, which with paging needn't
/// be the next physical page. Each process has the built-in DLLs in pages
/// of its own, taken from the pool wherever one is free, so a trap at the
/// end of one of KERNEL32's pages can have its id anywhere in RAM. Err
/// when the bytes aren't in RAM, with the fault and the linear address of
/// the next page when that page isn't there (CR2 stays as it was). The
/// debugger's trace reads an instruction's bytes across a page the same
/// way (`debug::run::instruction_bytes`).
fn trap_bytes<const N: usize>(
    cpu: &mut Cpu,
    ram: &[u8],
    phys_ip: usize,
) -> Result<[u8; N], Option<(Fault, u32)>> {
    let mut bytes = [0; N];
    let lin_ip = cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip());
    let paging = cpu.cr0 & CR0_PG != 0;
    let in_page = if paging {
        (0x1000 - (lin_ip & 0xFFF) as usize).min(N)
    } else {
        N
    };
    bytes[..in_page].copy_from_slice(ram.get(phys_ip..phys_ip + in_page).ok_or(None)?);
    if in_page < N {
        // Looking doesn't change CR2, as for the fetch (`fetch_slow`).
        let cr2 = cpu.cr2;
        let user = cpu.cpl == 3;
        let lin = lin_ip.wrapping_add(in_page as u32);
        let next = cpu.lin_to_phys(lin, false, user);
        cpu.cr2 = cr2;
        let next = next.map_err(|fault| Some((fault, lin)))? as usize;
        bytes[in_page..].copy_from_slice(ram.get(next..next + N - in_page).ok_or(None)?);
    }
    Ok(bytes)
}

/// The trap of the built-in Windows with id `id` (`service_trap`).
pub(crate) fn win32_trap(cpu: &mut Cpu, phys_ip: usize, id: u32) -> bool {
    if !crate::win32::accepts(cpu, phys_ip, id) {
        return false;
    }
    // A proof goes through a service only if it says it changed nothing
    // but RAM and registers (`idle::pure_call`), or it reads the clock,
    // which `idle::clock_read` takes after the call.
    let observed = *cpu.bus.observe.on;
    if observed {
        crate::idle::before_service(cpu);
    }
    // 16-bit modules number their functions apart: the id is another
    // function's there.
    let reads_clock = crate::win32::stubs::reads_clock(id) && !crate::win16::in_16bit_code(cpu);
    let trap = (cpu.cs(), cpu.eip());
    let _profile = profile::zone(profile::Zone::Win32);
    if cpu.bus.profile.is_some() {
        let win16 = crate::win16::in_16bit_code(cpu);
        if let Some(p) = &mut cpu.bus.profile {
            let calls = if win16 { &mut p.win16 } else { &mut p.win32 };
            calls[crate::win32::count_slot(id)] += 1;
        }
    }
    // The program's memory is reached through its page tables, as it
    // reaches it itself.
    let paged = cpu.cr0 & crate::cpu::CR0_PG != 0;
    let before = paged.then(|| {
        cpu.bus.guest_paging = Some(cpu.guest_paging(cpu.cpl == 3));
        (cpu.snapshot(), cpu.bus.port_accesses.len())
    });
    // The built-in Windows doesn't hold a thread back for the time its
    // file calls would take on a disk: what one charges sets only how
    // long the drive's noise goes on, so it starts from none and is
    // dropped when the call is done. A CD drive's time with `cd_speed` is
    // the exception (`hold_for_cd`).
    cpu.bus.clear_disk_time();
    // Timed only for `cycles=max` (`Bus::service_time`). A call made while
    // the execution loop watches is in the watching's time already, which
    // counts as the frame's own work (`Observe::take_watched`).
    let timed = cpu.bus.service_time.is_some() && !cpu.bus.observe.in_watch();
    let started = timed.then(web_time::Instant::now);
    // The thread a CD drive's time holds (`hold_for_cd`).
    let caller = crate::win32::thread::caller(&cpu.bus.win32);
    crate::win32::service(cpu, id);
    if let (Some(started), Some(total)) = (started, &mut cpu.bus.service_time) {
        *total += started.elapsed();
    }
    flush_stale_tlb(cpu);
    if observed {
        crate::idle::after_service(cpu);
    }
    cpu.bus.disk_io.clear();
    if let Some(before) = &before
        && guest_page_fault(cpu, before)
    {
        // The service runs again, and starts its DOS program then.
        crate::win32::dosvm::discard_pending(cpu);
        cpu.bus.drop_cd_time();
        return true;
    }
    cpu.bus.guest_paging = None;
    // The thread waits while the CD drive reads what the call read.
    crate::win32::thread::hold_for_cd(cpu, caller);
    // A DOS program a Win16 task's service started runs now, and the task
    // goes on after it ends; a Win32 program's starts later
    // (win32/dosvm.rs).
    crate::win32::dosvm::start_pending(cpu);
    if reads_clock {
        crate::idle::clock_read(cpu, trap.0, trap.1);
    }
    if std::mem::take(&mut cpu.bus.observe.peeked) {
        crate::idle::message_peeked(cpu, trap.0, trap.1);
    }
    if std::mem::take(&mut cpu.bus.observe.yielded) {
        crate::idle::yield_polled(cpu, trap.0, trap.1);
    }
    if std::mem::take(&mut cpu.bus.observe.polled) {
        crate::idle::service_polled(cpu, trap.0, trap.1);
    }
    if cpu.idle {
        // No thread can run: time passes to the next timer event, which
        // is the drive's time while a thread is held for the CD.
        cpu.idle = false;
        let bus = &mut cpu.bus;
        let held = bus.clock.now_micros() < bus.disk_io.cd_held_until;
        let skipped = bus.clock.skip_to_deadline();
        if held {
            bus.clock.disk_wait += skipped;
        }
    }
    cpu.bus.refresh_irq();
    true
}

/// Flush the TLB if a service, or the built-in Windows's timer work,
/// sent a page of a program's memory to the page file
/// (`win32::memory::page_out`): its translation may be there. Any work
/// that takes a page from the pool can, and so can any service that
/// reaches memory through the page tables, when a page it finds in the
/// page file needs a physical page.
fn flush_stale_tlb(cpu: &mut Cpu) {
    if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
        cpu.tlb.flush();
    }
}

/// After a service that ran with paging on: if it found a page missing,
/// undo it (the registers as they were, the port accesses it queued) and
/// raise the page fault on its trap, which runs again once the system's
/// handler has put the page there. True if it did.
fn guest_page_fault(cpu: &mut Cpu, before: &(crate::cpu::CpuSnapshot, usize)) -> bool {
    cpu.bus.guest_paging = None;
    flush_stale_tlb(cpu);
    let Some((lin, error)) = cpu.bus.guest_fault.take() else {
        return false;
    };
    let (regs, ports) = before;
    cpu.restore(regs);
    cpu.bus.port_accesses.truncate(*ports);
    cpu.hle_retry = false;
    cpu.idle = false;
    cpu.bus.log_string(&format!(
        "[HLE] Page fault at {:08X} (error {:X}) in a service at {:04X}:{:04X}: it runs again",
        lin,
        error,
        cpu.cs(),
        cpu.ip()
    ));
    cpu.cr2 = lin;
    cpu.raise(crate::cpu::fault::Fault::pf(error));
    true
}

/// Whether the page after the one `lin_ip` is in maps to the physical page
/// after `phys_ip`'s, so an instruction can run on into it.
pub(crate) fn next_page_follows(cpu: &mut Cpu, lin_ip: u32, phys_ip: usize) -> bool {
    let next = (lin_ip | 0xFFF).wrapping_add(1);
    let user = cpu.cpl == 3;
    // A page that isn't there faults only if the instruction needs bytes
    // from it (`fetch_slow`): looking doesn't change CR2.
    let cr2 = cpu.cr2;
    match cpu.lin_to_phys(next, false, user) {
        Ok(p) => p as usize == (phys_ip | 0xFFF) + 1,
        Err(_) => {
            cpu.cr2 = cr2;
            false
        }
    }
}

/// Fetch the 16 bytes an instruction at `lin_ip` (physical `phys_ip`) may
/// have, one at a time: at the end of RAM, or where the instruction may
/// cross into another page. Returns them and how many could be fetched:
/// the bytes of a next page that can't be translated are missing, and the
/// instruction faults only if it needs them (`fetch_second_page`).
fn fetch_slow(cpu: &mut Cpu, lin_ip: u32, phys_ip: usize) -> Result<([u8; 16], usize), Fault> {
    let mut bytes = [0u8; 16];
    let in_first = (0x1000 - (lin_ip & 0xFFF) as usize).min(16);
    for (i, byte) in bytes[..in_first].iter_mut().enumerate() {
        *byte = cpu.bus.read_8(phys_ip + i);
    }
    if in_first == 16 {
        return Ok((bytes, 16));
    }
    // Looking at a page the instruction turns out not to need doesn't
    // change CR2.
    let cr2 = cpu.cr2;
    let user = cpu.cpl == 3;
    match cpu.lin_to_phys(lin_ip.wrapping_add(in_first as u32), false, user) {
        Ok(p) => {
            for (i, byte) in bytes[in_first..].iter_mut().enumerate() {
                *byte = cpu.bus.read_8(p as usize + i);
            }
            Ok((bytes, 16))
        }
        Err(_) => {
            cpu.cr2 = cr2;
            Ok((bytes, in_first))
        }
    }
}

/// Translate the page after the one `lin_ip` is in for an instruction
/// fetch, for its fault.
fn fetch_second_page(cpu: &mut Cpu, lin_ip: u32) -> Result<u32, Fault> {
    let user = cpu.cpl == 3;
    cpu.lin_to_phys((lin_ip | 0xFFF).wrapping_add(1), false, user)
}

fn report_tripwire(cpu: &mut Cpu) {
    cpu.bus.log_string(&format!(
        "[TRIPWIRE] Entered IVT region CS:IP={:04X}:{:04X} DS={:04X} ES={:04X} SS:SP={:04X}:{:04X} AX={:04X} BX={:04X} CX={:04X} DX={:04X}",
        cpu.cs(), cpu.ip(), cpu.ds(), cpu.es(), cpu.ss(), cpu.sp(), cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()
    ));
    // Dump 64 bytes of stack so we can see remaining return addresses
    // (anything the RETF left unconsumed).
    let ss_base = (cpu.ss() as usize) * 16;
    let mut sbytes = String::new();
    for i in 0..64 {
        let a = ss_base + cpu.sp() as usize + i;
        if a < cpu.bus.ram().len() {
            sbytes.push_str(&format!("{:02X} ", cpu.bus.ram()[a]));
        }
    }
    cpu.bus.log_string(&format!(
        "[TRIPWIRE] stack@SS:SP ({:04X}:{:04X}): {}",
        cpu.ss(),
        cpu.sp(),
        sbytes.trim()
    ));
    cpu.bus.flush_log();
}
