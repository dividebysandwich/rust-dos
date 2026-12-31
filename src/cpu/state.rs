//! The CPU's part of a save state: its registers, the FPU, and what the
//! DOS and the shell rust-dos runs in Rust keep in it (the batch file
//! running, the processes, the environment). The bus is saved on its own
//! (bus/state.rs), and the caches of decoded and translated code are
//! thrown away after a load.

use super::{Cpu, CpuFlags, CpuSnapshot, CpuState, DescTable, FpuFlags, K6Msrs, ProcessContext, SegCache, Sse};
use crate::savestate::{Reader, Result, State, Writer};

crate::state_fields!(DescTable { base, limit });
crate::state_enum!(CpuState { CpuState::Running, CpuState::Halted, CpuState::RebootShell });
crate::state_fields!(CpuSnapshot { gpr, eip, flags, seg });
crate::state_fields!(Sse { xmm, mxcsr, psn_off });
crate::state_fields!(K6Msrs { mcar, mctr, tr12, efer, star, whcr });
crate::state_fields!(ProcessContext {
    regs, psp, child, child_at, heap_pointer, dta, program,
} skip {
    code386,
});

impl State for CpuFlags {
    fn save(&self, w: &mut Writer) {
        self.bits().save(w);
    }
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        let mut bits = 0u32;
        bits.load(r)?;
        *self = CpuFlags::from_bits_retain(bits);
        Ok(())
    }
}

impl State for FpuFlags {
    fn save(&self, w: &mut Writer) {
        self.bits().save(w);
    }
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        let mut bits = 0u16;
        bits.load(r)?;
        *self = FpuFlags::from_bits_retain(bits);
        Ok(())
    }
}

impl Default for ProcessContext {
    fn default() -> Self {
        ProcessContext {
            regs: CpuSnapshot { gpr: [0; 8], eip: 0, flags: CpuFlags::empty(), seg: [SegCache::real(0); 6] },
            psp: 0,
            child: 0,
            child_at: 0,
            heap_pointer: 0,
            dta: (0, 0),
            program: String::new(),
            code386: 0,
        }
    }
}

crate::state_fields!(Cpu {
    gpr, eip, seg, cr0, cr2, cr3, cr4, tsc_offset, perf_msrs, dr, gdtr, idtr, ldtr, tr, cpl, flags, state,
    pending_command, shell_wait, shell_prompt_at, secondary_shells, batch,
    environment, current_psp, heap_pointer, resident_end, resident_upper,
    last_child_exit, errorlevel, program, last_dos_error, con_pending_scan, con_line,
    con_pending, alloc_strategy, bios_wait_until,
    fpu_stack, fpu_top, fpu_flags, fpu_control, fpu_tags,
    process_stack, irq_shadow, executed, idle, hle_retry, pm_latched, waits_at,
} skip {
    // Saved in sections of its own (the injector's in savestate/machine.rs).
    bus, env_injector,
    // In sections of their own (savestate/machine.rs), which older states
    // lack.
    sysenter, sse, k6, os_idles, rc_resume, ansi, shell_program,
    // Set from the configuration, which a state carries in its header.
    model, core, string_bulk, fpu_fast,
    // A load gives each register its double (`FpuRegs`), whatever this
    // says then.
    fpu_late, _to_fpu_late,
    // Caches, emptied after a load, and what their decodes note.
    tlb, decode_cache, dynrec, seg_loads, code386,
    // The host's: the lines typed at the prompt stay the user's, and the
    // counts and logs are the debugger's.
    shell_history, shell_completion, null_interrupts, interrupts_taken,
    // Taken again at the next HLT, and after a load (`machine::load`).
    halt_mouse,
    // Found again from the shell's buffer (cmdline::LineEditor::recover).
    line_editor, shell_settings,
    // The session's, and set only from a reset to the shell handling it.
    startup, reboot,
    // As `reboot`: without `ended_itself`, or with `client_aborted`, DOS's
    // memory starts over (`load_shell`).
    ended_itself, client_aborted,
    // The host's, as the history.
    edit_clipboard, mode_switches, exceptions, exception_log, exception_places,
    exception_places_per_vector,
    // Only set while a command runs, never between the batches a state
    // is saved in.
    secondary, stdout_capture, shell_output, stdin_redirect,
    // The host's terminal, and the configuration's POST.
    host_console, post_mode,
    // The session's, as the launched game it is compared with, and the
    // debugger's.
    programs_loaded, programs,
    // The session's: `machine::load` says so.
    actor, guest_ran,
    // The frontend's, which asks the almanac again for a program waiting.
    almanac,
});

impl Cpu {
    /// Throw away what was worked out from the machine's memory and
    /// registers before a load: translated and decoded code, and the
    /// paging's cached translations.
    pub(crate) fn forget_caches(&mut self) {
        self.tlb.flush();
        self.decode_cache = crate::instr_cache::InstrCache::new(16);
        self.seg_loads = [super::seg::SegLoad::NONE; super::seg::SEG_LOADS];
        self.dynrec.flush();
    }
}
