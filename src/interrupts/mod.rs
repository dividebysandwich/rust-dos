use crate::cpu::{Cpu, CpuFlags, CpuState};
pub mod int00;
pub mod int06;
pub mod int08;
pub mod int09;
pub mod int10;
pub mod int11;
pub mod int12;
pub mod int13;
pub mod int14;
pub mod int15;
pub mod int16;
pub mod int17;
pub mod int1a;
pub mod int20;
pub mod int21;
pub mod int25;
pub mod int2f;
pub mod int33;
pub(crate) mod lfn;
pub mod fcb;
pub mod mscdex;
pub mod vbe;
pub mod vbe_tseng;
pub mod utils;

/// Enter an HLE handler with the CF and ZF its caller's INT pushed, so a
/// service that doesn't return a result in them hands them back as they
/// were, as DOS and the BIOS do. A hook chained to the handler with a far
/// jump reaches it with flags of its own (Second Reality's loader compares
/// AH first, and its Microsoft C parts took the carry of that for a failed
/// AH=25h). The hardware interrupts' handlers keep the flags as they are.
pub fn enter_hle(cpu: &mut Cpu, vector: u8) {
    if (0x08..=0x0F).contains(&vector) {
        return;
    }
    let at = cpu.sp().wrapping_add(4) as u32;
    if let Ok(stacked) = cpu.read_u16(crate::cpu::Seg::SS, at) {
        let stacked = CpuFlags::from_bits_truncate(stacked as u32);
        cpu.set_cpu_flag(CpuFlags::CF, stacked.contains(CpuFlags::CF));
        cpu.set_cpu_flag(CpuFlags::ZF, stacked.contains(CpuFlags::ZF));
    }
}

/// Return from an HLE handler as its IRET would. Service interrupts hand
/// their results back in CF and ZF (and clear DF), but the handlers of the
/// hardware interrupts (IRQ 0-7, vectors 08h-0Fh) must restore the
/// interrupted code's flags exactly: games chain their timer and keyboard
/// ISRs to ours, and those can land between any compare and its jump.
///
/// INT 25h/26h return with a RETF instead, leaving the caller's flags on
/// the stack for it to pop, with interrupts enabled as DOS leaves them.
/// INT 1Ah returns with interrupts enabled too: its handlers leave
/// IF set on every function probed on the AMI 286 system BIOS in
/// 86Box (AH=00h to 08h, 80h, 81h and B1h,
/// `fixtures/probe-int1a-sti`), where the probed INT 14h AH=03h and
/// INT 17h AH=02h keep the caller's IF. The PCjr/Tandy sound
/// multiplexer (AH=80h) is the exception: its BIOS returns with the
/// caller's flags. A program delaying on the tick count with
/// interrupts off (5th Fleet's and 3D Hamster's Adventure's sound
/// detection) needs the pending timer interrupt taken on return for
/// the tick to advance.
///
/// In virtual-8086 mode the service returns through the BIOS's IRET, with
/// its results in the flags on the stack: the monitor (Windows' WIN386)
/// sees the IRET a BIOS does and keeps the flags it owns, IF and IOPL. A
/// service that changed hardware the monitor follows through its ports
/// goes through the port accesses that make the changes first
/// (`bios::PORT_ACCESSES`).
pub fn return_from_hle(cpu: &mut Cpu, vector: u8) {
    let hle_cf = cpu.get_cpu_flag(CpuFlags::CF);
    let hle_zf = cpu.get_cpu_flag(CpuFlags::ZF);
    // INT 1Ah returns with IF set, except the PCjr/Tandy sound
    // multiplexer (AH=80h), whose BIOS returns with the caller's
    // flags; AH survives that function, which only writes port 61h.
    let int1a_if = vector == 0x1A
        && !(cpu.get_ah() == 0x80
            && matches!(
                *cpu.bus.vga.adapter,
                crate::video::adapter::Adapter::Pcjr | crate::video::adapter::Adapter::Tandy
            ));

    if cpu.guest_v86() {
        if matches!(vector, 0x25 | 0x26) {
            let ip = cpu.pop();
            cpu.set_ip(ip);
            let cs = cpu.pop();
            cpu.set_cs(cs);
            cpu.set_cpu_flag(CpuFlags::DF, false);
            return;
        }
        if !(0x08..=0x0F).contains(&vector) {
            let at = cpu.sp().wrapping_add(4) as u32;
            if let Ok(stacked) = cpu.read_u16(crate::cpu::Seg::SS, at) {
                let results = (CpuFlags::CF | CpuFlags::ZF | CpuFlags::DF).bits() as u16;
                let mut flags = stacked & !results;
                if hle_cf {
                    flags |= CpuFlags::CF.bits() as u16;
                }
                if hle_zf {
                    flags |= CpuFlags::ZF.bits() as u16;
                }
                if int1a_if {
                    flags |= CpuFlags::IF.bits() as u16;
                }
                let _ = cpu.write_u16(crate::cpu::Seg::SS, at, flags);
            }
        }
        cpu.set_cs(0xF000);
        cpu.set_ip(if !cpu.bus.port_accesses.is_empty() {
            crate::bios::PORT_ACCESSES
        } else {
            crate::bios::IRET_HANDLER
        });
        return;
    }

    let ip = cpu.pop();

    cpu.set_ip(ip);
    let cs = cpu.pop();
    cpu.set_cs(cs);
    let stacked = cpu.pop();
    if matches!(vector, 0x25 | 0x26) {
        cpu.push(stacked);
    }
    let flags = CpuFlags::from_bits_truncate(stacked as u32);
    cpu.set_cpu_flags(flags);
    if matches!(vector, 0x25 | 0x26) {
        cpu.set_cpu_flag(CpuFlags::IF, true);
        cpu.set_cpu_flag(CpuFlags::TF, false);
    }
    if int1a_if {
        cpu.set_cpu_flag(CpuFlags::IF, true);
    }

    if !(0x08..=0x0F).contains(&vector) {
        cpu.set_cpu_flag(CpuFlags::DF, false);
        cpu.set_cpu_flag(CpuFlags::CF, hle_cf);
        cpu.set_cpu_flag(CpuFlags::ZF, hle_zf);
    }
}

/// Before INT 21h's function runs: let the interrupts through that wait,
/// most often as the caller has them off. True if one does: the call then
/// goes on from `bios::DOS_ENTRY`, once they are taken.
///
/// MS-DOS turns interrupts on before it runs the function, so an interrupt
/// that waits is taken there, and the call's IRET gives the caller its
/// flags back. The interrupt's handler finds DOS busy (InDOS 1), so that a
/// resident program doesn't call it (fixtures/probe-dos-int21-interrupts).
/// A program can rely on that: Crime Patrol's menu waits for the mouse
/// with interrupts off, calling AH=0Bh.
///
/// The order matters for AH=25h: the interrupt that waits goes to the
/// handler from before, and none comes to the new one from this call while
/// the program, with interrupts off, may still be setting it up.
///
/// The mouse's events wait until the handler of an interrupt that outranks
/// the mouse's IRQ 12 has acknowledged it, as a PIC holds back all
/// requests of the same or a lower priority than one in service (Intel's
/// 8259A data sheet, "Fully Nested Mode"): a timer's handler that calls
/// DOS before that isn't interrupted by them.
pub fn let_interrupts_in(cpu: &mut Cpu) -> bool {
    let bus = &cpu.bus;
    if !bus.interrupt_requested()
        || (bus.pic.pending().is_none() && !bus.pic.outranks_service(12))
        || !cpu.dos_mode()
        || (cpu.cs(), cpu.ip()) == (0xF000, crate::bios::DOS_ENTRY_TRAP)
        || !int21::runs_with_interrupts_on(cpu.get_ah(), cpu.bus.dos_version)
    {
        return false;
    }
    cpu.set_cs(0xF000);
    cpu.set_ip(crate::bios::DOS_ENTRY);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    crate::dos_data::count_in_dos(&mut cpu.bus, 1);
    true
}

/// The interrupts INT 21h let in are taken (`let_interrupts_in`), and its
/// function runs next. It runs in one step, which no interrupt sees, so
/// InDOS doesn't count it any more.
fn interrupts_let_in(cpu: &mut Cpu) {
    cpu.set_cpu_flag(CpuFlags::IF, false);
    crate::dos_data::count_in_dos(&mut cpu.bus, -1);
}

/// Inline emulator services (`FE 39 vv`), which ROM code calls in the middle
/// of a routine and which return by continuing with the next instruction.
pub fn handle_inline_bop(cpu: &mut Cpu, service: u8) {
    match service {
        crate::bios::SERVICE_TIMER_TICK => int08::tick(cpu),
        crate::bios::SERVICE_XMS => crate::xms::call(cpu),
        crate::bios::SERVICE_POST => crate::bios::post(cpu),
        crate::bios::SERVICE_CD_STRATEGY => mscdex::strategy(cpu),
        crate::bios::SERVICE_CD_INTERRUPT => mscdex::interrupt(cpu),
        crate::bios::SERVICE_VBE_WINDOW => vbe::window_call(cpu),
        crate::bios::SERVICE_IO_WAIT => crate::diskio::wait(cpu),
        crate::bios::SERVICE_SHELL_KEY => crate::cmdline::key(cpu),
        crate::bios::SERVICE_SHELL_PROMPT => crate::shell::prompt(cpu),
        crate::bios::SERVICE_SHELL_KEY_READY => crate::shell::key_ready(cpu),
        crate::bios::SERVICE_SHELL_TICK => crate::shell::tick(cpu),
        crate::bios::SERVICE_COMMAND => crate::command_com::service(cpu),
        crate::bios::SERVICE_PS2_REPORT => crate::mouse::ps2_report(cpu),
        crate::bios::SERVICE_PORT_ACCESS => crate::bios::next_port_access(cpu),
        crate::bios::SERVICE_MOUSE_CALLBACK_DONE => crate::mouse::clear_callback_busy(&mut cpu.bus),
        crate::bios::SERVICE_MOUSE_IRQ => crate::mouse::irq_service(cpu),
        crate::bios::SERVICE_KBD_SCAN => crate::keyboard::bios_scan(cpu),
        crate::bios::SERVICE_KBD_PAUSED => crate::keyboard::bios_paused(cpu),
        crate::bios::SERVICE_KBD_INTERCEPTED => crate::keyboard::bios_intercepted(cpu),
        crate::bios::SERVICE_IPX => crate::net::ipx::api(cpu),
        crate::bios::SERVICE_IPX_ESR => crate::net::ipx::esr(cpu),
        crate::bios::SERVICE_BREAK_RETURN => int21::break_return(cpu),
        crate::bios::SERVICE_DOS_ENTRY => interrupts_let_in(cpu),
        crate::bios::SERVICE_REELMAGIC_LOAD..=crate::bios::SERVICE_REELMAGIC_ANSWER => {
            crate::reelmagic::service(cpu, service)
        }
        _ => cpu.bus.log_string(&format!(
            "[CPU] Unknown inline emulator service {:02X}",
            service
        )),
    }
}

/// Services (`FE 3A vv`) at the far entry points of the ROM, which RETF
/// after them, called in real or protected mode.
pub fn handle_far_service(cpu: &mut Cpu, service: u8) {
    match service {
        crate::bios::FAR_PNP => crate::pnpbios::entry(cpu),
        crate::bios::FAR_APM => crate::apm::pm_entry(cpu),
        crate::bios::FAR_ATI => crate::mach64::bios::rom_entry(cpu),
        crate::bios::FAR_VCPI => crate::vcpi::pm_entry(cpu),
        crate::bios::FAR_V86_SWITCH => crate::v86mon::windows_switch(cpu),
        _ => cpu.bus.log_string(&format!("[CPU] Unknown far emulator service {:02X}", service)),
    }
}

/// Run `service`, the video BIOS's function AH `ah` (AL `al`), as the
/// ROM's INT 10h handler does. Under a V86 monitor, the BIOS makes its
/// register changes through the ports again on the way out
/// (`return_from_hle`).
fn video_bios(cpu: &mut Cpu, ah: u8, al: u8, service: impl FnOnce(&mut Cpu)) {
    let echo = cpu.guest_v86() && cpu.bus.vga.adapter.ega_bios();
    if echo {
        // The service works in the mode the registers describe, which
        // Windows' VDD may have just set restoring the machine's display,
        // not the one the screen shows until the next retrace.
        cpu.bus.settle_register_mode();
    }
    // One whose ports it traps (a DOS box in a window) doesn't reach the
    // card at all: the monitor keeps that machine's display from the port
    // writes, or passes them on. The service works on the card as the
    // machine's display is, and the card is put back after.
    let display = (echo && cpu.check_io(0x3D4, 1).is_err()).then(|| crate::video::echo::Display::of(&cpu.bus));
    if display.is_some() {
        int10::assume_machine_display(cpu);
    }
    let before = echo.then(|| crate::video::echo::Registers::of(&cpu.bus.vga));
    let queued = cpu.bus.port_accesses.len();
    service(cpu);
    if let Some(mut before) = before {
        // The registers first, then what the service left (a mode set's
        // clearing of the memory the new mode maps).
        let after = crate::video::echo::Registers::of(&cpu.bus.vga);
        if display.is_some() {
            // Registers the machine's BIOS data area doesn't tell, all of
            // them after a mode set or a state restored, the palette's
            // after a palette service.
            match (ah, al) {
                (0x00, _) | (0x1C, 0x02) => before = crate::video::echo::Registers::unknown(&after),
                (0x10, _) => before.forget_palette(&after),
                _ => {}
            }
        }
        let service = cpu.bus.port_accesses.split_off(queued);
        cpu.bus.port_accesses.extend(crate::video::echo::writes(&before, &after));
        cpu.bus.port_accesses.extend(service);
    }
    if let Some(display) = display {
        display.restore(&mut cpu.bus);
    }
    // The service may have left the VGA another timing (a mode set, a
    // state restored), which a ToadForce counts the retraces of.
    cpu.bus.toadforce_retime();
}

/// Write `text` with the video BIOS's teletype output (INT 10h AH=0Eh) on
/// the active page, as DOS's console driver does, keeping the caller's
/// registers: DOS's and the shell's output in a virtual machine of
/// Windows' 386 enhanced mode, whose screen, BIOS data area and cursor are
/// the machine's own.
pub fn teletype(cpu: &mut Cpu, text: &[u8]) {
    let saved = cpu.snapshot();
    video_bios(cpu, 0x0E, 0, |cpu| {
        for &b in text {
            cpu.set_ax(0x0E00 | b as u16);
            cpu.set_bx(0x0007);
            int10::handle(cpu);
        }
    });
    cpu.restore(&saved);
}

/// Call the video BIOS's function AX with BX, CX and DX (INT 10h), keeping
/// the caller's registers.
pub fn video_service(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16, dx: u16) {
    let saved = cpu.snapshot();
    video_bios(cpu, (ax >> 8) as u8, ax as u8, |cpu| {
        cpu.set_ax(ax);
        cpu.set_bx(bx);
        cpu.set_cx(cx);
        cpu.set_dx(dx);
        int10::handle(cpu);
    });
    cpu.restore(&saved);
}

/// Clear the screen through the video BIOS as MS-DOS 6.22's CLS does
/// without ANSI.SYS, keeping the caller's registers. In a text mode (the
/// mode INT 10h AH=0Fh gives, 3 or below, or 7) it sets the border to
/// black (AH=0Bh BX=0), blanks the rows and columns the BIOS data area
/// gives in attribute 07h (AH=06h) and puts page 0's cursor home
/// (AH=02h). In any other mode it sets the same mode again (AH=00h, or
/// VBE function 02h for a VESA mode), which clears the picture's memory
/// and puts back the mode's palette.
/// MS-DOS 4.0's COMMAND.COM source gives the reason: the IBM BIOS's
/// scroll isn't right in a graphics mode. A probe of MS-DOS 6.22 on 86Box
/// showed both (`tests/dos/data/cls-probe.txt`).
pub fn clear_screen(cpu: &mut Cpu) {
    let mode = cpu.bus.guest_read_8(0x0449);
    if mode > 0x03 && mode != 0x07 {
        // In a VESA mode the BIOS data area holds the S3 BIOS's own number
        // for it (68h-80h, `vbe::set_mode`), which that BIOS's AH=00h sets
        // as the same mode, and which this one's AH=00h doesn't know: the
        // mode is set again through VBE function 02h.
        let vesa = (cpu.bus.video_mode == crate::video::VideoMode::Vesa)
            .then_some(cpu.bus.vbe.mode)
            .flatten()
            .map(|vesa| vesa.number | if cpu.bus.vbe.lfb { 0x4000 } else { 0 });
        match vesa {
            Some(number) => video_service(cpu, 0x4F02, number, 0, 0),
            None => video_service(cpu, mode as u16, 0, 0, 0),
        }
        return;
    }
    let rows = cpu.bus.guest_read_8(0x0484).max(24) as u16;
    let cols = cpu.bus.guest_read_16(0x044A).max(40);
    video_service(cpu, 0x0B00, 0, 0, 0);
    video_service(cpu, 0x0600, 0x0700, 0, rows << 8 | (cols - 1));
    video_service(cpu, 0x0200, 0, 0, 0);
}

pub fn handle_hle(cpu: &mut Cpu, vector: u8) {
    match vector {
        0x00 => int00::handle(cpu),
        0x06 => int06::handle(cpu),
        0x08 => int08::handle(cpu),
        0x09 => int09::handle(cpu),
        0x10 => {
            let (ah, al) = (cpu.get_reg8(iced_x86::Register::AH), cpu.get_al());
            video_bios(cpu, ah, al, int10::handle);
        }
        0x11 => int11::handle(cpu),
        0x12 => int12::handle(cpu),
        0x15 => int15::handle(cpu),
        0x16 => int16::handle(cpu),
        0x1A => int1a::handle(cpu),
        0x20 => {
            crate::dos_data::load_process_state(cpu);
            int20::handle(cpu);
            crate::dos_data::store_process_state(cpu);
        }
        0x21 => int21::handle(cpu),
        0x25 => int25::handle(cpu, false),
        0x26 => int25::handle(cpu, true),
        // Terminate and stay resident, keeping the first DX bytes from the
        // PSP: AH=31h with them in paragraphs and exit code 0, as MS-DOS's
        // handler goes on into INT 21h.
        0x27 => {
            cpu.set_dx(((cpu.dx() as u32 + 15) >> 4) as u16);
            cpu.set_ax(0x3100);
            int21::handle(cpu);
        }
        // DOS's fast console output: AL at the cursor, as CON writes it.
        0x29 => {
            let al = cpu.get_al();
            crate::video::console_write(cpu, &[al]);
        }
        // DOS's idle interrupt: the program waits (for `cycles=auto`).
        0x28 => cpu.bus.activity.poll(),
        0x2A => { /* DOS Timer Tick - Do nothing for now */ }
        0x13 => int13::handle(cpu),
        0x14 => int14::handle(cpu),
        0x17 => int17::handle(cpu),
        0x2F => {
            // The running process's handle table (AX=1220h) is the
            // machine's own under Windows.
            if cpu.ax() == 0x1220 {
                crate::dos_data::load_process_state(cpu);
            }
            int2f::handle(cpu);
        }
        // No bootable disk (ROM BASIC on an IBM PC): a booted machine turns
        // off, back to the built-in DOS.
        0x18 => {
            if cpu.bus.boot.is_some() {
                crate::video::print_string(cpu, "No bootable disk\r\n");
                crate::boot::power_off(cpu, "INT 18h, no bootable disk");
            }
        }
        // The bootstrap loader: start over from the disk, as a reset does
        // (the built-in DOS's shell starts again).
        0x19 => {
            cpu.bus.log_string("[BIOS] INT 19h: restarting");
            cpu.bus.reset_requested = true;
        }
        0x67 => crate::ems::handle(cpu),
        0x33 => int33::handle(cpu),
        // The IPX driver's older interface.
        0x7A => crate::net::ipx::api(cpu),
        0x34..=0x3F => {
            /* FPU Vector - IRET */
            // TODO: Implement FPU
        }
        crate::shell::SHELL_COMMAND_BOP => crate::shell::handle_command_bop(cpu),
        0x4C => {
            cpu.bus
                .log_string("[DOS] Program Exited. Rebooting Shell...");
            cpu.state = CpuState::RebootShell;
        }
        _ => {
            cpu.bus.log_string(&format!(
                "[CPU] Unhandled HLE Interrupt Vector {:02X}",
                vector
            ));
        }
    }
    // The files the call opened, closed or moved in, in the file table in
    // DOS memory (which a booted system doesn't have).
    if cpu.bus.boot.is_none() {
        crate::dos_files::flush(&mut cpu.bus);
    }
}
