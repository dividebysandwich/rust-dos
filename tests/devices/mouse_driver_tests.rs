use rust_dos::cpu::Cpu;
use rust_dos::cpu::CpuFlags;
use iced_x86::{Register, code_asm::*};
use rust_dos::interrupts::int33;
use std::path::PathBuf;

fn call(cpu: &mut Cpu, function: u16) {
    cpu.set_ax(function);
    int33::handle(cpu);
}

#[test]
fn dos4gw_can_allocate_an_unused_mouse_callback_vector() {
    let cpu = Cpu::new(PathBuf::from("."));
    let ivt = rust_dos::bios::default_ivt();
    for (vector, &entry) in ivt.iter().enumerate().take(0x66).skip(0x60) {
        assert_eq!(entry, 0);
        assert_eq!(cpu.bus.read_32(vector * 4), 0);
    }
    assert_ne!(ivt[0x67], 0, "EMS remains installed");
    assert_ne!(ivt[0x33], 0, "the mouse driver remains installed");
}

/// Wasteland looks at the INT 33h vector before it calls the driver, and
/// takes a zero low byte of its offset or of its segment for no driver.
/// A mouse driver's handler is in low memory, where it was loaded; with
/// it at F000 the game played without the mouse.
#[test]
fn a_program_checking_the_vector_bytes_finds_the_driver() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    let mut a = CodeAssembler::new(16).unwrap();
    let mut none = a.create_label();
    let mut done = a.create_label();
    a.xor(ax, ax).unwrap();
    a.mov(es, ax).unwrap();
    a.mov(di, 0x00CC).unwrap();
    a.cmp(byte_ptr(di).es(), 0).unwrap();
    a.je(none).unwrap();
    a.add(di, 2).unwrap();
    a.cmp(byte_ptr(di).es(), 0).unwrap();
    a.je(none).unwrap();
    a.int(0x33).unwrap();
    a.jmp(done).unwrap();
    a.set_label(&mut none).unwrap();
    a.mov(ax, 0x1234).unwrap();
    a.set_label(&mut done).unwrap();
    a.hlt().unwrap();
    let code = a.assemble(0x100).unwrap();
    for (i, &byte) in code.iter().enumerate() {
        cpu.bus.write_8(0x20100 + i, byte);
    }
    cpu.set_cs(0x2000);
    cpu.set_ip(0x100);
    cpu.set_ss(0x3000);
    cpu.set_sp(0xFF00);
    let end = 0x100 + code.len() as u16 - 1;
    for _ in 0..40 {
        if (cpu.cs(), cpu.ip()) == (0x2000, end) {
            break;
        }
        cpu.step();
    }
    assert_eq!((cpu.cs(), cpu.ip()), (0x2000, end), "the check ran to its end");
    assert_eq!(cpu.ax(), 0xFFFF, "the driver was called and answered");
    assert!(cpu.bus.mouse.installed);
}

#[test]
fn enable_activates_mouse_without_reset() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    assert!(!cpu.bus.mouse.installed);
    cpu.set_bx(0x1234);
    cpu.set_cx(0x5678);
    cpu.set_dx(0x9ABC);
    cpu.set_es(0x2000);

    call(&mut cpu, 0x0020);

    assert_eq!(cpu.ax(), 0xFFFF, "Descent II D2_3DFX.EXE/D2VOODOO.EXE enable check succeeds");
    assert_eq!((cpu.bx(), cpu.cx(), cpu.dx(), cpu.es()), (0x1234, 0x5678, 0x9ABC, 0x2000));
    assert!(cpu.bus.mouse.installed);
    assert!(cpu.bus.mouse.in_use(cpu.bus.clock.now_ns()));

    cpu.bus.mouse.move_by(3.0, 3.0);
    cpu.bus.mouse.button_down(0);
    call(&mut cpu, 0x0003);
    assert_eq!((cpu.bx(), cpu.cx(), cpu.dx()), (1, 3, 3));
    call(&mut cpu, 0x000B);
    assert_eq!((cpu.cx(), cpu.dx()), (2, 4));
}

/// BloodNet resets the driver with the software reset alone, after its
/// setup program left the cursor shown.
#[test]
fn software_reset_resets_the_driver_as_a_reset_does() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    call(&mut cpu, 0x0001);
    cpu.set_cx(0);
    cpu.set_dx(100);
    call(&mut cpu, 0x0007);
    cpu.set_cx(0x0001);
    cpu.set_es(0x1234);
    cpu.set_dx(0x5678);
    call(&mut cpu, 0x000C);
    cpu.bus.mouse.move_by(30.0, 20.0);
    cpu.bus.mouse.installed = false;

    cpu.set_bx(0);
    call(&mut cpu, 0x0021);

    assert_eq!((cpu.ax(), cpu.bx()), (0xFFFF, 3), "installed, three buttons");
    let m = &cpu.bus.mouse;
    assert!(m.installed);
    assert_eq!(m.hide_counter, 1, "the cursor is hidden");
    assert_eq!((m.callback_mask, m.callback_cs, m.callback_ip), (0, 0x1234, 0x5678), "no events");
    assert_eq!((m.mickey_x, m.mickey_y), (0, 0));
    let mut fresh = Cpu::new(PathBuf::from("."));
    call(&mut fresh, 0x0000);
    let f = &fresh.bus.mouse;
    assert_eq!((m.x, m.y), (f.x, f.y), "the cursor is where a reset puts it");
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (f.min_x, f.max_x, f.min_y, f.max_y), "the ranges cover the screen");
}

#[test]
fn enable_preserves_driver_configuration_and_pending_input() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    call(&mut cpu, 0x0001);
    cpu.set_cx(10);
    cpu.set_dx(500);
    call(&mut cpu, 0x0007);
    cpu.set_cx(20);
    cpu.set_dx(150);
    call(&mut cpu, 0x0008);
    cpu.set_cx(100);
    cpu.set_dx(50);
    call(&mut cpu, 0x0004);
    cpu.set_cx(0x0003);
    cpu.set_es(0x1234);
    cpu.set_dx(0x5678);
    call(&mut cpu, 0x000C);
    cpu.bus.mouse.move_by(3.0, 3.0);
    cpu.bus.mouse.button_down(0);

    // Enabling is idempotent, not a reset or a show-cursor request.
    for _ in 0..2 {
        call(&mut cpu, 0x0020);
        assert_eq!(cpu.ax(), 0xFFFF);
    }
    let m = &cpu.bus.mouse;
    assert_eq!((m.x, m.y, m.hide_counter), (103, 53, 0));
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (10, 500, 20, 150));
    assert_eq!((m.callback_mask, m.callback_cs, m.callback_ip), (0x0003, 0x1234, 0x5678));
    assert_eq!((m.buttons, m.press_count[0], m.pending_callback_events), (1, 1, 3));
    assert_eq!((m.mickey_x, m.mickey_y), (2, 4));
    assert!(rust_dos::mouse::deliver_callback(&mut cpu));
}

const POLL_SEG: u16 = 0x2000;
const CALLBACK_IP: u16 = 0x0200;
const CALLBACK_COUNT: usize = 0x20400;
const CALLBACK_ARGS: usize = CALLBACK_COUNT + 2;
/// INT 74h's vector while the driver has it: its IRQ handler in the ROM.
/// The BIOS's own PS/2 handler is at F000 too, so the offset tells them
/// apart.
const DRIVER_IRQ_VECTOR: u32 = 0xF000_0000 | rust_dos::bios::MOUSE_IRQ as u32;

fn polling_cpu() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_cs(POLL_SEG);
    cpu.set_ip(0x100);
    cpu.set_ss(0x3000);
    cpu.set_sp(0xFF00);
    cpu.set_ds(0x4000);
    cpu.set_es(0x5000);
    cpu.set_cpu_flag(CpuFlags::IF, false);
    cpu.bus.mouse.callback_cs = POLL_SEG;
    cpu.bus.mouse.callback_ip = CALLBACK_IP;
    cpu.bus.mouse.callback_mask = 0x007E;
    // Two polls: the second can deliver an event queued during the first
    // callback. No STI anywhere, as in an extender's reflected RM call.
    for (i, byte) in [0xCD, 0x33, 0xCD, 0x33, 0x90].into_iter().enumerate() {
        cpu.bus.write_8(0x20100 + i, byte);
    }
    let mut a = CodeAssembler::new(16).unwrap();
    a.inc(word_ptr(0x400).cs()).unwrap();
    for (i, reg) in [ax, bx, cx, dx, si, di].into_iter().enumerate() {
        a.mov(word_ptr(0x402 + i as i32 * 2).cs(), reg).unwrap();
    }
    // Reentrant polling must not redispatch the still-running callback.
    a.mov(ax, 0x000B).unwrap();
    a.int(0x33).unwrap();
    for reg in [eax, ebx, ecx, edx, esi, edi, ebp] {
        a.mov(reg, 0xDEAD_BEEFu32).unwrap();
    }
    a.mov(ds, ax).unwrap();
    a.mov(es, ax).unwrap();
    a.retf().unwrap();
    for (i, byte) in a.assemble(CALLBACK_IP as u64).unwrap().into_iter().enumerate() {
        cpu.bus.write_8(((POLL_SEG as usize) << 4) + CALLBACK_IP as usize + i, byte);
    }
    cpu
}

fn execute_poll(cpu: &mut Cpu, function: u16) {
    cpu.set_ax(function);
    cpu.step(); // INT 33h: enters the HLE trap with IF clear.
    assert_eq!(cpu.cs(), (rust_dos::mouse::vector() >> 16) as u16);
    assert!(!cpu.get_cpu_flag(CpuFlags::IF));
    cpu.step(); // HLE service: simulated IRET, then synchronous dispatch.
}

fn finish_callback(cpu: &mut Cpu, return_ip: u16) {
    for _ in 0..120 {
        if (cpu.cs(), cpu.ip()) == (POLL_SEG, return_ip) {
            assert!(!rust_dos::mouse::callback_busy(&cpu.bus));
            return;
        }
        cpu.step();
    }
    panic!("callback failed to return: {:04X}:{:04X}", cpu.cs(), cpu.ip());
}

#[test]
fn reflected_motion_poll_delivers_buttons_with_if_clear_and_preserves_full_registers() {
    let mut cpu = polling_cpu();
    let regs = [Register::EAX, Register::EBX, Register::ECX, Register::EDX, Register::ESI, Register::EDI, Register::EBP];
    for (i, reg) in regs.into_iter().enumerate() {
        cpu.set_reg(reg, 0x1234_5000 + i as u32);
    }
    cpu.bus.mouse.move_by(3.0, 3.0);
    cpu.bus.mouse.button_down(0);
    execute_poll(&mut cpu, 0x000B);
    assert_eq!((cpu.cs(), cpu.ip()), (0xF000, 0xF200));
    assert_eq!(cpu.bus.read_16(0x3FEFA), 0x0102, "return is after INT, not its HLE trap");
    assert_eq!(cpu.bus.mouse.pending_callback_events, 1, "unmatched motion stays pending");
    finish_callback(&mut cpu, 0x0102);
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS), 2, "left press callback");
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS + 2), 1, "left button held");
    assert_eq!(cpu.reg(Register::EAX), 0x1234_000B);
    assert_eq!(cpu.reg(Register::EBX), 0x1234_5001);
    assert_eq!(cpu.reg(Register::ECX), 0x1234_0002, "motion poll result survives callback");
    assert_eq!(cpu.reg(Register::EDX), 0x1234_0004);
    for (i, reg) in regs.into_iter().enumerate().skip(4) {
        assert_eq!(cpu.reg(reg), 0x1234_5000 + i as u32);
    }
    assert_eq!((cpu.ds(), cpu.es(), cpu.sp()), (0x4000, 0x5000, 0xFF00));
    assert!(!cpu.get_cpu_flag(CpuFlags::IF));
}

/// BloodNet's event handler moves its own pointer by SI and DI, then
/// clears the motion counters with AX=000Bh. Each call has to get the
/// motion since that read.
#[test]
fn handler_motion_counts_from_the_last_read_of_the_counters() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.callback_mask = 0x0001;
    for round in 1..=3 {
        cpu.bus.mouse.move_by(3.0, 3.0);
        assert!(rust_dos::mouse::deliver_callback(&mut cpu));
        finish_callback(&mut cpu, 0x0100);
        assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), round);
        let mickeys = (cpu.bus.read_16(CALLBACK_ARGS + 8), cpu.bus.read_16(CALLBACK_ARGS + 10));
        assert_eq!(mickeys, (2, 4), "SI and DI at call {round}");
    }
}

/// A handler that leaves the counters alone gets them as they add up over
/// its calls, until the program reads them with AX=000Bh, as the
/// Microsoft driver, CuteMouse and DOSBox pass them.
#[test]
fn handler_motion_without_reads_is_the_running_counters() {
    const QUIET_IP: u16 = 0x0300;
    let mut cpu = polling_cpu();
    let mut a = CodeAssembler::new(16).unwrap();
    a.inc(word_ptr(0x400).cs()).unwrap();
    a.mov(word_ptr(0x40A).cs(), si).unwrap();
    a.mov(word_ptr(0x40C).cs(), di).unwrap();
    a.retf().unwrap();
    for (i, byte) in a.assemble(QUIET_IP as u64).unwrap().into_iter().enumerate() {
        cpu.bus.write_8(((POLL_SEG as usize) << 4) + QUIET_IP as usize + i, byte);
    }
    cpu.bus.mouse.callback_ip = QUIET_IP;
    cpu.bus.mouse.callback_mask = 0x0001;
    for (round, expected) in [(1, (2, 4)), (2, (4, 8)), (3, (2, 4))] {
        cpu.bus.mouse.move_by(3.0, 3.0);
        if round == 3 {
            cpu.bus.mouse.move_by(3.0, 3.0);
            call(&mut cpu, 0x000B);
            assert_eq!((cpu.cx(), cpu.dx()), (8, 16), "four moves, the handler's calls cleared nothing");
            cpu.bus.mouse.move_by(3.0, 3.0);
        }
        assert!(rust_dos::mouse::deliver_callback(&mut cpu));
        finish_callback(&mut cpu, 0x0100);
        assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), round);
        let mickeys = (cpu.bus.read_16(CALLBACK_ARGS + 8), cpu.bus.read_16(CALLBACK_ARGS + 10));
        assert_eq!(mickeys, expected, "SI and DI at call {round}");
    }
}

#[test]
fn reflected_button_polls_preserve_service_results() {
    for function in [0x0003, 0x0005, 0x0006] {
        let mut cpu = polling_cpu();
        cpu.bus.mouse.warp(100, 50);
        cpu.bus.mouse.button_down(0);
        if function == 0x0006 {
            cpu.bus.mouse.button_up(0);
        }
        cpu.set_bx(0);
        execute_poll(&mut cpu, function);
        assert!(rust_dos::mouse::callback_busy(&cpu.bus));
        finish_callback(&mut cpu, 0x0102);
        let expected_ax = if function == 3 { 3 } else if function == 5 { 1 } else { 0 };
        assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (expected_ax, 1, 100, 50));
        assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
        assert!(!cpu.get_cpu_flag(CpuFlags::IF));
    }
}

#[test]
fn reflected_poll_callback_does_not_reenter_and_leaves_next_event_pending() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.button_down(0);
    execute_poll(&mut cpu, 0x000B);
    cpu.bus.mouse.button_up(0); // Arrives before callback's nested INT 33h.
    finish_callback(&mut cpu, 0x0102);
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
    assert_eq!(cpu.bus.mouse.pending_callback_events, 4);
    execute_poll(&mut cpu, 0x000B);
    finish_callback(&mut cpu, 0x0104);
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 2);
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS), 4, "left release callback");
    assert_eq!(cpu.bus.mouse.pending_callback_events, 0);
}

#[test]
fn non_poll_mouse_service_does_not_dispatch_with_if_clear() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.button_down(0);
    execute_poll(&mut cpu, 0x0020);
    assert_eq!((cpu.cs(), cpu.ip(), cpu.ax()), (POLL_SEG, 0x0102, 0xFFFF));
    assert_eq!(cpu.bus.mouse.pending_callback_events, 2);
    assert!(!rust_dos::mouse::callback_busy(&cpu.bus));
}

#[test]
fn reflected_poll_without_matching_handler_leaves_event_pending() {
    for mask in [0, 1] {
        let mut cpu = polling_cpu();
        cpu.bus.mouse.callback_mask = mask;
        cpu.bus.mouse.button_down(0);
        execute_poll(&mut cpu, 0x000B);
        assert_eq!((cpu.cs(), cpu.ip(), cpu.sp()), (POLL_SEG, 0x0102, 0xFF00));
        assert_eq!(cpu.bus.mouse.pending_callback_events, 2);
        assert!(!rust_dos::mouse::callback_busy(&cpu.bus));
    }
}

/// Phar Lap's 286|DOS-Extender (Ultima VIII) switches the processor
/// itself, without a DPMI host, and reads the mouse only through its event
/// handler. In protected mode the driver raises IRQ 12, which such a
/// system passes down to real mode, and its IRQ handler calls the event
/// handler. From then on it calls it only from there, in real mode too:
/// the extender's real-mode thunk that passes an interrupt down runs with
/// interrupts on and can't be entered again halfway.
#[test]
fn without_the_dpmi_host_protected_mode_gets_the_handler_from_irq_12() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.mouse.button_down(0);
    cpu.cr0 |= 1;
    assert!(!rust_dos::mouse::deliver_callback(&mut cpu));
    assert_eq!(cpu.bus.read_32(0x74 * 4), DRIVER_IRQ_VECTOR, "the driver has INT 74h");
    assert_eq!(cpu.bus.pic.slave.imr & 0x10, 0, "IRQ 12 let through");
    assert_ne!(cpu.bus.pic.slave.irr & 0x10, 0, "IRQ 12 requested");
    cpu.cr0 &= !1;

    cpu.set_cpu_flag(CpuFlags::IF, true);
    assert!(
        !rust_dos::mouse::deliver_callback(&mut cpu),
        "no call between two instructions"
    );
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 0);

    cpu.bus.load_bytes(0x30000, &[0xFB, 0xEB, 0xFE]); // STI; JMP $
    cpu.set_cs(0x3000);
    cpu.set_ip(0);
    for _ in 0..20 {
        let end = cpu.bus.clock.icount + 10_000;
        cpu.bus.start_batch(end);
        rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
    }
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS), 2, "left press");
    assert!(!cpu.bus.pic.busy(12), "acknowledged");
    assert_eq!((cpu.cs(), cpu.sp()), (0x3000, 0xFF00), "back in the loop");
}

/// A program that ends after the driver took INT 74h over leaves the
/// next ones a working driver. The shell's load masks IRQ 12 again, as
/// at boot, so the vector goes back to the BIOS's PS/2 handler with it,
/// and the driver takes it and lets IRQ 12 through again when it next
/// needs it. Aliens: A Comic Book Adventure took no click on its second
/// run: the driver kept raising IRQ 12 under the mask.
#[test]
fn the_next_program_gets_its_handler_called_after_one_that_used_irq_12() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.mouse.button_down(0);
    cpu.cr0 |= 1;
    assert!(!rust_dos::mouse::deliver_callback(&mut cpu));
    assert_eq!(cpu.bus.read_32(0x74 * 4), DRIVER_IRQ_VECTOR, "the driver has INT 74h");
    cpu.cr0 &= !1;
    cpu.load_shell();
    let ps2 = 0xF000_0000 | rust_dos::bios::PS2_HANDLER as u32;
    assert_eq!(cpu.bus.read_32(0x74 * 4), ps2, "the BIOS has INT 74h again");

    // A program in real mode gets its handler called between two of its
    // instructions again, without IRQ 12.
    cpu.bus.mouse.callback_cs = POLL_SEG;
    cpu.bus.mouse.callback_ip = CALLBACK_IP;
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.mouse.button_up(0);
    cpu.bus.mouse.button_down(0);
    assert!(rust_dos::mouse::deliver_callback(&mut cpu), "handler entered");
    assert_eq!(cpu.bus.read_32(0x74 * 4), ps2, "the BIOS keeps INT 74h");
    rust_dos::mouse::clear_callback_busy(&mut cpu.bus);

    // The next program, in protected mode as the first: the driver lets
    // IRQ 12 through again.
    cpu.bus.mouse.callback_cs = POLL_SEG;
    cpu.bus.mouse.callback_ip = CALLBACK_IP;
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.mouse.button_up(0);
    cpu.bus.mouse.button_down(0);
    cpu.cr0 |= 1;
    assert!(!rust_dos::mouse::deliver_callback(&mut cpu));
    assert_eq!(cpu.bus.pic.slave.imr & 0x10, 0, "IRQ 12 let through");
    assert_eq!(cpu.bus.pic.master.imr & 0x04, 0, "the cascade let through");
    assert_ne!(cpu.bus.pic.slave.irr & 0x10, 0, "IRQ 12 requested");
}

/// With EMS, DOS runs in virtual-8086 mode under the built-in monitor,
/// as under EMM386. A DOS program there gets its event handler called as
/// in real mode, between two of its instructions with interrupts on.
#[test]
fn under_the_v86_monitor_a_dos_program_gets_its_handler_called() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.load_bytes(0x30000, &[0xFB, 0xEB, 0xFE]); // STI; JMP $
    cpu.set_cs(0x3000);
    cpu.set_ip(0);
    rust_dos::v86mon::install_rom(&mut cpu.bus);
    rust_dos::v86mon::enter(&mut cpu);
    assert!(cpu.v86() && cpu.dos_mode());
    cpu.bus.mouse.button_down(0);
    for _ in 0..20 {
        let end = cpu.bus.clock.icount + 10_000;
        cpu.bus.start_batch(end);
        rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
    }
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS), 2, "left press");
    assert!(cpu.v86(), "still under the monitor");
    assert_eq!((cpu.cs(), cpu.sp()), (0x3000, 0xFF00), "back in the loop");
}

/// A program that waits at STI; HLT gets its handler called at the
/// event, as a real driver calls it from its mouse IRQ, and goes on after
/// the HLT. Calling it while the CPU stayed halted would clear IF for the
/// handler and leave the machine halted for good.
#[test]
fn a_halted_program_gets_its_handler_called_after_the_next_interrupt() {
    let mut cpu = polling_cpu();
    cpu.bus.mouse.callback_mask = 0x0002;
    cpu.bus.load_bytes(0x30000, &[0xFB, 0xF4, 0xEB, 0xFD]); // STI; HLT; JMP to HLT
    cpu.set_cs(0x3000);
    cpu.set_ip(0);
    assert_ne!(cpu.bus.pic.slave.imr & 0x10, 0, "IRQ 12 masked");
    let batch = |cpu: &mut Cpu| {
        let end = cpu.bus.clock.icount + 10_000;
        cpu.bus.start_batch(end);
        rust_dos::exec::run_batch(cpu, &mut rust_dos::exec::NoHook, false);
    };
    batch(&mut cpu);
    assert_eq!(cpu.state, rust_dos::cpu::CpuState::Halted);
    cpu.bus.mouse.button_down(0);
    for _ in 0..200 {
        batch(&mut cpu);
    }
    assert_eq!(cpu.bus.read_16(CALLBACK_COUNT), 1);
    assert_eq!(cpu.bus.read_16(CALLBACK_ARGS), 2, "left press");
    assert_eq!(cpu.cs(), 0x3000, "back in the loop");
}

/// INT 10h with AX and BX, as a program sets a video mode.
fn int10(cpu: &mut Cpu, function: u16, mode: u16) {
    cpu.set_ax(function);
    cpu.set_bx(mode);
    rust_dos::interrupts::int10::handle(cpu);
}

fn range(cpu: &mut Cpu, function: u16, min: u16, max: u16) {
    cpu.set_cx(min);
    cpu.set_dx(max);
    call(cpu, function);
}

#[test]
fn a_video_mode_set_gives_the_cursor_the_new_screens_range() {
    // Conqueror A.D. 1086: its menus in VESA mode 101h set 0-479, its
    // battles in mode 13h read 0-199 and set no range of their own.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x4F02, 0x0101);
    assert_eq!(cpu.ax(), 0x004F);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 639);
    range(&mut cpu, 0x0008, 0, 479);
    cpu.set_cx(320);
    cpu.set_dx(240);
    call(&mut cpu, 0x0004);
    call(&mut cpu, 0x0001);
    assert_eq!(cpu.bus.mouse.hide_counter, 0);

    int10(&mut cpu, 0x0013, 0);
    let m = &cpu.bus.mouse;
    assert_eq!(m.hide_counter, 1, "a mode set hides the cursor, as CuteMouse and DOSBox do");
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 199));
    assert_eq!((m.x, m.y), (320, 199), "the cursor stays, inside the new range");
    assert_eq!(m.virtual_screen(&cpu.bus), (640, 200), "the picture's bottom row is y 199");
    call(&mut cpu, 0x0003);
    assert_eq!((cpu.cx(), cpu.dx()), (320, 199));

    // Back in the menus, through VBE function 02h.
    int10(&mut cpu, 0x4F02, 0x0101);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 479));
    assert_eq!(m.virtual_screen(&cpu.bus), (640, 480));
}

#[test]
fn get_range_returns_the_virtual_coordinates_range() {
    // AX=0031h, Microsoft's driver from 7.05 on: AX, BX = minimum x and
    // y, CX, DX = maximum x and y. Waterworld asks after its mode sets.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x4F02, 0x0101);
    call(&mut cpu, 0x0000);
    cpu.set_bx(0x0003);
    cpu.set_cx(0x49D0);
    cpu.set_dx(0x1BC4);
    call(&mut cpu, 0x0031);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (0, 0, 639, 479));

    // A range the program set, with the bounds given in either order.
    range(&mut cpu, 0x0007, 600, 16);
    range(&mut cpu, 0x0008, 8, 399);
    call(&mut cpu, 0x0031);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (16, 8, 600, 399));

    // A standard mode set gives the new screen's.
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0031);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (0, 0, 639, 199));
}

#[test]
fn get_maximum_returns_the_screen_whatever_the_range() {
    // AX=0026h: BX = 0 while enabled, CX, DX = the largest x and y of the
    // mode's virtual screen. Drivers from 7.05 on return those after a
    // range is set too (RBIL); AX=0031h returns the range.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 319);
    range(&mut cpu, 0x0008, 0, 99);
    cpu.set_bx(0x1234);
    call(&mut cpu, 0x0026);
    assert_eq!((cpu.bx(), cpu.cx(), cpu.dx()), (0, 639, 199));
    call(&mut cpu, 0x0031);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (0, 0, 319, 99));
}

#[test]
fn active_advanced_functions_lists_the_ones_answered() {
    // AX=0032h: bit 15 for AX=0025h down to bit 0 for AX=0034h. This
    // driver answers 0026h (bit 14), 002Ah (bit 10), 0031h (bit 3) and
    // 0032h (bit 2). Unanswered, AX came back 0032h, claiming 002Fh, 0030h
    // and 0033h.
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    cpu.set_bx(0x1111);
    cpu.set_cx(0x2222);
    cpu.set_dx(0x3333);
    call(&mut cpu, 0x0032);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (0x440C, 0, 0, 0));
}

#[test]
fn setting_the_same_mode_again_keeps_the_programs_range() {
    // Dark Sun 2: x 0-319 and y 0-199 in mode 13h, then mode 13h again,
    // with its own cursor drawn at the driver's x as a 320-pixel position.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 0x013F);
    range(&mut cpu, 0x0008, 0, 0x00C7);
    cpu.set_cx(0x9F);
    cpu.set_dx(0x63);
    call(&mut cpu, 0x0004);
    call(&mut cpu, 0x0001);

    int10(&mut cpu, 0x0013, 0);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 319, 0, 199));
    assert_eq!((m.x, m.y), (159, 99));
    assert_eq!(m.hide_counter, 1, "the mode set still hides the cursor");
    cpu.bus.mouse.set_position(10_000, 100);
    call(&mut cpu, 0x0003);
    assert_eq!(cpu.cx(), 319, "the far right is the 320-pixel screen's");

    // A text font load that leaves 25 rows is the same screen too.
    int10(&mut cpu, 0x0003, 0);
    assert_eq!(cpu.bus.mouse.max_x, 639, "another mode resets the range");
    range(&mut cpu, 0x0007, 0, 319);
    int10(&mut cpu, 0x1114, 0);
    assert_eq!(cpu.bus.mouse.max_x, 319);
}

#[test]
fn the_no_clear_bit_and_vbe_flags_leave_the_mode_the_same() {
    // AL bit 7 keeps video memory; it sets the same mode.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 319);
    int10(&mut cpu, 0x0093, 0);
    assert_eq!(cpu.bus.mouse.max_x, 319);

    // VBE: bit 15 (keep memory) and bit 14 (linear frame buffer) don't
    // change the mode either. Another VBE mode keeps the range the
    // program set (y) and gives the other (x) the new screen.
    call(&mut cpu, 0x0000);
    int10(&mut cpu, 0x4F02, 0x0101);
    range(&mut cpu, 0x0008, 0, 399);
    int10(&mut cpu, 0x4F02, 0x8101);
    assert_eq!(cpu.ax(), 0x004F);
    assert_eq!(cpu.bus.mouse.max_y, 399);
    int10(&mut cpu, 0x4F02, 0x4101);
    assert_eq!(cpu.ax(), 0x004F);
    assert_eq!(cpu.bus.mouse.max_y, 399);
    int10(&mut cpu, 0x4F02, 0x0103);
    assert_eq!(cpu.ax(), 0x004F);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 799, 0, 399));
}

#[test]
fn a_vesa_mode_change_keeps_the_range_the_program_set_before_it() {
    // Down by the Laituri: in text mode 3 it resets the driver, sets
    // x 0-1280 and y 0-960, then VESA mode 101h and no range after it,
    // and draws its cursor at half the driver's position.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0003, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 1280);
    range(&mut cpu, 0x0008, 0, 960);
    int10(&mut cpu, 0x4F02, 0x0101);
    assert_eq!(cpu.ax(), 0x004F);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 1280, 0, 960));
    assert_eq!(m.virtual_screen(&cpu.bus), (1281, 961), "the host pointer spans the whole range");
    cpu.bus.mouse.set_position(10_000, 10_000);
    call(&mut cpu, 0x0003);
    assert_eq!((cpu.cx(), cpu.dx()), (1280, 960), "the bottom-right corner of its 640x480 picture");

    // That mode set used the program's range up: the next VESA mode
    // change, with no range set in between, takes the new mode's size.
    int10(&mut cpu, 0x4F02, 0x0103);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 799, 0, 599));
}

#[test]
fn an_oem_vesa_mode_keeps_the_range_as_the_standard_vesa_modes_do() {
    // Mode 213h (640x400 in truecolour) is a VESA mode: bit 9 belongs to
    // its number, so the range set before it stays, as for mode 101h.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0003, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 1280);
    range(&mut cpu, 0x0008, 0, 800);
    int10(&mut cpu, 0x4F02, 0x4213);
    assert_eq!(cpu.ax(), 0x004F);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 1280, 0, 800));
}

#[test]
fn a_vesa_mode_change_with_no_range_set_gives_the_modes_size() {
    // The reset's range is the old screen's (text mode: 640x200), which
    // the program never asked for.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0003, 0);
    call(&mut cpu, 0x0000);
    int10(&mut cpu, 0x4F02, 0x0101);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 479));

    // A range set before a standard mode change goes with it, as
    // Conqueror A.D. 1086's battles need.
    range(&mut cpu, 0x0008, 0, 479);
    int10(&mut cpu, 0x0013, 0);
    assert_eq!(cpu.bus.mouse.max_y, 199);

    // The same for a standard mode set through VBE function 02h.
    int10(&mut cpu, 0x4F02, 0x0101);
    range(&mut cpu, 0x0008, 0, 479);
    int10(&mut cpu, 0x4F02, 0x0013);
    assert_eq!(cpu.ax(), 0x004F);
    assert_eq!(cpu.bus.mouse.max_y, 199);
}

#[test]
fn a_range_set_after_the_mode_stays() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    int10(&mut cpu, 0x0013, 0);
    range(&mut cpu, 0x0008, 0, 399);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_y, m.max_y), (0, 399));
    assert_eq!(m.virtual_screen(&cpu.bus), (640, 400), "a program that halves the coordinates");
    // A VBE call other than a mode set leaves it.
    int10(&mut cpu, 0x4F03, 0);
    assert_eq!(cpu.bus.mouse.max_y, 399);
}

/// Knights of Xentar sets mode 12h, has the CRTC show 400 of its 480 lines
/// (Vertical Display End 18Fh), and draws its cursor at the driver's y. A
/// pointer on the picture's row 295 is the driver's y 295, with the
/// game's own range and with the driver's whole-mode range alike: the
/// mode's 480 over the picture's 400 put it at y 354, on "Exit to MSDOS"
/// instead of "Start a new game".
#[test]
fn a_crtc_showing_fewer_rows_maps_the_picture_row_for_row() {
    use rust_dos::video::{Frame, frame_size, overlay};
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0012, 0);
    call(&mut cpu, 0x0000);
    cpu.bus.io_write(0x3D4, 0x12);
    cpu.bus.io_write(0x3D5, 0x8F);
    assert_eq!(frame_size(&cpu.bus), (640, 400));
    let m = &cpu.bus.mouse;
    assert_eq!(
        (m.min_y, m.max_y),
        (0, 479),
        "the reset's range stays the mode's"
    );
    assert_eq!(m.virtual_screen(&cpu.bus), (640, 400));
    let frame = Frame::new(640, 400);
    assert_eq!(
        overlay::frame_to_mouse(&cpu.bus, &frame, (320, 295)),
        (320, 295)
    );
    assert_eq!(
        overlay::screen_to_mouse(&cpu.bus, (320, 295)),
        (320, 295),
        "/api/input/mouse in screenshot pixels maps the same"
    );

    // The game's range for its title menu.
    range(&mut cpu, 0x0007, 194, 445);
    range(&mut cpu, 0x0008, 286, 387);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 400));
    assert_eq!(
        overlay::frame_to_mouse(&cpu.bus, &frame, (320, 295)),
        (320, 295)
    );
    assert_eq!(overlay::screen_to_mouse(&cpu.bus, (320, 295)), (320, 295));
    assert_eq!(
        overlay::frame_motion_to_mouse(&cpu.bus, &frame, (3.0, 3.0)),
        (3.0, 3.0)
    );

    // A range past the picture is still the program's screen.
    range(&mut cpu, 0x0008, 0, 799);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 800));
}

/// A CRTC showing more rows than the mode has (a 320x240 "mode X" set
/// from mode 13h) leaves the driver's 200 rows over the picture until the
/// program sets a range of its own.
#[test]
fn a_crtc_showing_more_rows_keeps_the_modes_range() {
    use rust_dos::video::frame_size;
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    // Mode X's vertical timing: 525 scanlines, 480 shown, 240 rows
    // doubled. CR11 first, to lift the protection of CR00-07.
    for (index, value) in [
        (0x11, 0x2C),
        (0x06, 0x0D),
        (0x07, 0x3E),
        (0x10, 0xEA),
        (0x11, 0xAC),
        (0x12, 0xDF),
        (0x15, 0xE7),
        (0x16, 0x06),
    ] {
        cpu.bus.io_write(0x3D4, index);
        cpu.bus.io_write(0x3D5, value);
    }
    assert_eq!(frame_size(&cpu.bus), (640, 480));
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 200));
    range(&mut cpu, 0x0008, 0, 239);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 240));
}

#[test]
fn a_range_of_a_narrow_modes_width_spans_its_pixels() {
    // Dark Sun 2 sets x 0-319 in mode 13h and draws its cursor at the
    // driver's x: the host pointer spans those 320 pixels, so the right
    // edge of the window is x 319 and its middle 160.
    use rust_dos::video::{Frame, overlay};
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    assert_eq!(
        cpu.bus.mouse.virtual_screen(&cpu.bus),
        (640, 200),
        "the driver's default"
    );
    range(&mut cpu, 0x0007, 0, 319);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (320, 200));
    let frame = Frame::new(640, 400);
    assert_eq!(
        overlay::frame_to_mouse(&cpu.bus, &frame, (320, 200)),
        (160, 100)
    );
    assert_eq!(
        overlay::frame_to_mouse(&cpu.bus, &frame, (639, 399)),
        (319, 199)
    );
    assert_eq!(
        overlay::frame_motion_to_mouse(&cpu.bus, &frame, (2.0, 2.0)),
        (1.0, 1.0)
    );

    // Daggerfall's 0-310 is that screen too.
    range(&mut cpu, 0x0007, 0, 310);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (320, 200));
    // A range that doesn't start at 0, or ends well short of the width,
    // is a window in the driver's 640.
    range(&mut cpu, 0x0007, 8, 319);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 200));
    range(&mut cpu, 0x0007, 0, 199);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (640, 200));
}

#[test]
fn a_scaled_range_past_2048_is_the_screen_the_pointer_spans() {
    // 688 Attack Sub in mode 13h: AX=0007h sets x 0-2432 and AX=0008h
    // y 0-1600, then it divides the driver's position by 8 for its
    // 320x200 screen. The host pointer crossing the picture must span
    // that range on both axes alike; leaving x at the driver's 640
    // made the cursor crawl across, a quarter of the way in at most,
    // while down it moved four times faster.
    use rust_dos::video::{Frame, overlay};
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    range(&mut cpu, 0x0007, 0, 2432);
    range(&mut cpu, 0x0008, 0, 1600);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (2433, 1601));
    let frame = Frame::new(640, 400);
    assert_eq!(
        overlay::frame_to_mouse(&cpu.bus, &frame, (639, 399)),
        (2429, 1596)
    );
    assert_eq!(
        overlay::frame_motion_to_mouse(&cpu.bus, &frame, (640.0, 400.0)),
        (2433.0, 1601.0)
    );
}

#[test]
fn a_font_load_that_changes_the_rows_gives_the_new_range() {
    // 80x25, then the 8x8 font for 80x50: CuteMouse takes AH=11h AL=10h-1Fh
    // for a mode set.
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x0003, 0);
    call(&mut cpu, 0x0000);
    assert_eq!(cpu.bus.mouse.max_y, 199);
    int10(&mut cpu, 0x1112, 0);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 399));
}

/// Mickeys (AX=000Bh) count the motion on the picture, the same on both
/// axes, as a mouse counts the same distance either way. Birthright's DOS
/// version moves its own cursor a pixel a mickey in VESA mode 101h, so a
/// 2:1 vertical count made it run twice as fast down as across.
#[test]
fn mickeys_count_the_same_across_and_down_on_the_picture() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x4F02, 0x0101);
    call(&mut cpu, 0x0000);
    cpu.bus.mouse.move_by(30.0, 30.0);
    call(&mut cpu, 0x000B);
    assert_eq!((cpu.cx(), cpu.dx()), (20, 20), "640x480: a virtual pixel is a picture pixel");

    // Mode 13h: a virtual pixel down is two lines of the 400-line
    // picture, so it counts twice, as Carrier Command needs.
    int10(&mut cpu, 0x0013, 0);
    call(&mut cpu, 0x0000);
    cpu.bus.mouse.move_by(30.0, 30.0);
    call(&mut cpu, 0x000B);
    assert_eq!((cpu.cx(), cpu.dx()), (20, 40));

    // A program that counts in half pixels with a wider range doesn't
    // make the mouse count more: the pointer crosses the same picture.
    range(&mut cpu, 0x0007, 0, 1279);
    cpu.bus.mouse.move_by(60.0, 0.0);
    call(&mut cpu, 0x000B);
    assert_eq!(cpu.cx(), 20);
}

/// A state doesn't hold the mickeys' scale, which comes from its picture
/// and range: a machine that loads a state of mode 101h counts the same
/// across and down before the program calls the driver again.
#[test]
fn a_loaded_state_counts_mickeys_for_its_picture() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, 0x4F02, 0x0101);
    call(&mut cpu, 0x0000);
    let state = rust_dos::savestate::machine::save(&cpu);

    let mut other = Cpu::new(PathBuf::from("."));
    rust_dos::savestate::machine::load(&mut other, &state).unwrap();
    other.bus.mouse.move_by(30.0, 30.0);
    let m = &other.bus.mouse;
    assert_eq!((m.mickey_x, m.mickey_y), (20, 20));
}

/// A crosshair: the screen kept but for a cross, which the cursor mask
/// draws, with its hot spot at the centre (7, 7).
fn define_crosshair(cpu: &mut Cpu) -> ([u16; 16], [u16; 16]) {
    let screen: [u16; 16] = std::array::from_fn(|row| if row == 7 { 0x0000 } else { 0xFEFF });
    let cursor: [u16; 16] = std::array::from_fn(|row| if row == 7 { 0xFFFF } else { 0x0100 });
    for (i, word) in screen.iter().chain(&cursor).enumerate() {
        cpu.bus.write_16(0x2000 + i * 2, *word);
    }
    cpu.set_reg16(Register::ES, 0x0200);
    cpu.set_bx(7);
    cpu.set_cx(7);
    cpu.set_dx(0x0000);
    call(cpu, 0x0009);
    (screen, cursor)
}

#[test]
fn a_defined_graphics_cursor_keeps_its_masks_and_hot_spot() {
    // AX=0009h: BX, CX = the hot spot, ES:DX = the screen mask and the
    // cursor mask. AX=002Ah gives the hot spot back, with the show/hide
    // counter in AX (-1 after a reset, which hides the cursor) and the
    // mouse type in DX.
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    let (screen, cursor) = define_crosshair(&mut cpu);
    let shape = cpu.bus.mouse.graphics_cursor.expect("the cursor is defined");
    assert_eq!((shape.screen, shape.cursor, shape.hot_x, shape.hot_y), (screen, cursor, 7, 7));
    call(&mut cpu, 0x002A);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (0xFFFF, 7, 7, 4));
    call(&mut cpu, 0x0001);
    call(&mut cpu, 0x002A);
    assert_eq!(cpu.ax(), 0, "shown");

    // A reset goes back to the driver's arrow, its hot spot at 0, 0.
    call(&mut cpu, 0x0000);
    assert_eq!(cpu.bus.mouse.graphics_cursor, None);
    call(&mut cpu, 0x002A);
    assert_eq!((cpu.bx(), cpu.cx()), (0, 0));
}

#[test]
fn the_saved_driver_state_keeps_the_defined_cursor() {
    // AX=0016h saves the cursor a program defined with the rest of the
    // driver's state, and AX=0017h brings it back: a program that saves
    // the state around a child's run keeps its own cursor, whatever the
    // child defines or resets.
    let mut cpu = Cpu::new(PathBuf::from("."));
    call(&mut cpu, 0x0000);
    define_crosshair(&mut cpu);
    let defined = cpu.bus.mouse.graphics_cursor;
    cpu.set_bx(0);
    call(&mut cpu, 0x0015);
    assert_eq!(cpu.bx(), 82);
    cpu.set_reg16(Register::ES, 0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0016);

    call(&mut cpu, 0x0000);
    assert_eq!(cpu.bus.mouse.graphics_cursor, None);
    cpu.set_reg16(Register::ES, 0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0017);
    assert_eq!(cpu.bus.mouse.graphics_cursor, defined);

    // A state saved with the arrow brings the arrow back.
    call(&mut cpu, 0x0000);
    cpu.set_reg16(Register::ES, 0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0016);
    define_crosshair(&mut cpu);
    cpu.set_reg16(Register::ES, 0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0017);
    assert_eq!(cpu.bus.mouse.graphics_cursor, None);
}
