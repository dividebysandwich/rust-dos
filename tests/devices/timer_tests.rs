use rust_dos::bus::Bus;
use rust_dos::cpu::{Cpu, CpuModel};
use rust_dos::timer::{Clock, CpuSpeed, PIT_HZ, Pacer};
use std::time::{Duration, Instant};

fn bus_at(cycles_per_ms: u32) -> Bus {
    let mut bus = Bus::new(std::path::PathBuf::from("."));
    bus.set_cycles_per_ms(cycles_per_ms);
    bus
}

/// Program PIT channel 0 with a control word and a 16-bit count.
fn program_pit0(bus: &mut Bus, control: u8, count: u16) {
    bus.io_write(0x43, control);
    bus.io_write(0x40, count as u8);
    bus.io_write(0x40, (count >> 8) as u8);
}

/// Run `instructions` without executing any, the way the main loop services
/// timer deadlines, acknowledging each IRQ 0 at once. Returns the
/// instruction counts at which IRQ 0 was raised.
fn run_timer(bus: &mut Bus, instructions: u64) -> Vec<u64> {
    let end = bus.clock.icount + instructions;
    bus.start_batch(end);
    let mut edges = Vec::new();
    loop {
        bus.clock.icount = bus.clock.deadline;
        if bus.clock.icount >= end {
            break;
        }
        bus.service_timers();
        if bus.pic.master.irr & 0x01 != 0 {
            bus.pic.master.irr &= !0x01;
            edges.push(bus.clock.icount);
        }
    }
    edges
}

#[test]
fn clock_converts_instructions_to_pit_ticks() {
    let mut clock = Clock::new(1000); // one million instructions per second
    clock.icount = 1_000_000;
    assert_eq!(clock.now_ticks(), PIT_HZ);

    for ticks in [1, 7950, 65536, 1_000_003] {
        let at = clock.icount_at(ticks);
        clock.icount = at;
        assert!(clock.now_ticks() >= ticks);
        clock.icount = at - 1;
        assert!(
            clock.now_ticks() < ticks,
            "icount_at must be the first instruction"
        );
    }
}

#[test]
fn clock_speed_change_keeps_time_continuous() {
    let mut clock = Clock::new(1000);
    clock.icount = 500_000;
    let before = clock.now_ticks();
    clock.set_cycles_per_ms(4000);
    assert_eq!(clock.now_ticks(), before);
    clock.icount += 4_000_000; // one second at the new speed
    assert_eq!(clock.now_ticks(), before + PIT_HZ);
}

#[test]
fn nanoseconds_stay_continuous_across_speed_changes() {
    let mut clock = Clock::new(1000);
    clock.icount = 500_000;
    assert_eq!(clock.now_ns(), 500_000_000);
    clock.set_cycles_per_ms(4000);
    assert_eq!(clock.now_ns(), 500_000_000);
    clock.icount += 4_000; // one millisecond at the new speed
    assert_eq!(clock.now_ns(), 501_000_000);
}

#[test]
fn default_timer_fires_at_18_2_hz() {
    let mut bus = bus_at(1000);
    let edges = run_timer(&mut bus, 10_000_000); // ten emulated seconds
    assert_eq!(edges.len(), 182);
    // At one instruction per microsecond, 65536 ticks at 1193182 Hz
    // take 54925.401 us. Round up at each deadline, without adding
    // the rounding error to the next period.
    assert_eq!(edges[0], 54_926);
    assert_eq!(edges[181], 9_996_424);
}

#[test]
fn reprogrammed_timer_fires_at_the_new_rate() {
    // Carrier Command: control word 34h (mode 2), count 1F0Eh = 150 Hz.
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x34, 0x1F0E);
    let edges = run_timer(&mut bus, 1_000_000);
    assert_eq!(edges.len(), 150);

    // 7950 ticks take 6662.856 us. The 150th edge is at 999428.419 us.
    assert_eq!(edges[0], 6_663);
    assert_eq!(edges[149], 999_429);
    for (i, pair) in edges.windows(2).enumerate() {
        let gap = pair[1] - pair[0];
        assert!((6662..=6663).contains(&gap), "gap {i}: {gap}");
    }
}

#[test]
fn count_written_while_counting_applies_at_the_next_reload() {
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x34, 10_000);
    let first = run_timer(&mut bus, 9_000); // IRQ at 10000 ticks = 8381 instructions
    assert_eq!(first, [8_381]);

    // Mode 2 without a new control word: the running period finishes first.
    bus.io_write(0x40, (20_000u16 & 0xFF) as u8);
    bus.io_write(0x40, (20_000u16 >> 8) as u8);
    let edges = run_timer(&mut bus, 40_000);
    // The next two edges are at 20000 and 40000 ticks from the start.
    assert_eq!(edges, [16_762, 33_524]);
}

#[test]
fn mode_0_fires_once_per_count() {
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x30, 1000); // mode 0, interrupt on terminal count
    assert_eq!(run_timer(&mut bus, 100_000), [839]);

    // Writing a new count re-arms it.
    bus.io_write(0x40, (1000u16 & 0xFF) as u8);
    bus.io_write(0x40, (1000u16 >> 8) as u8);
    // At 100000 us the clock has completed 119318 ticks. Another
    // 1000 ticks put the next edge at 100837.927 us.
    assert_eq!(run_timer(&mut bus, 100_000), [100_838]);
}

#[test]
fn mode_0_count_runs_on_through_zero() {
    // Pinball Fantasies' sound drivers chain one-shot timer interrupts
    // through a frame: in the handler they read the count, which has run
    // past zero by the interrupt latency, and subtract that from the next
    // delay. A count that restarted from the reload value would push the
    // next interrupt a whole period late.
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x30, 1000);
    assert_eq!(run_timer(&mut bus, 1000), [839]);
    bus.io_write(0x43, 0x00);
    let count = bus.io_read(0x40) as u16 | (bus.io_read(0x40) as u16) << 8;
    // At 1000 us, 1193 ticks have elapsed, 193 past zero.
    assert_eq!(count, 0xFF3F);
}

#[test]
fn reprogramming_the_same_rate_logs_it_once() {
    // Civilization's sound drivers write the 70 Hz rate again, control
    // word and count, about twice a second.
    let mut bus = bus_at(1000);
    bus.log_backlog = Some(Vec::new());
    for _ in 0..5 {
        program_pit0(&mut bus, 0x36, 17045);
    }
    program_pit0(&mut bus, 0x36, 0);
    program_pit0(&mut bus, 0x36, 17045);
    assert_eq!(
        pit0_rates_logged(&mut bus),
        [
            "[PIT] Channel 0 Frequency set to 70 Hz",
            "[PIT] Channel 0 Frequency set to 18 Hz",
            "[PIT] Channel 0 Frequency set to 70 Hz",
        ]
    );
}

#[test]
fn a_rate_set_back_after_a_count_rewrite_is_logged() {
    // A count written without a control word isn't logged, but it still
    // changes the rate at the end of the period: setting the old rate
    // again after that is a change, and the log shows it.
    let mut bus = bus_at(1000);
    bus.log_backlog = Some(Vec::new());
    program_pit0(&mut bus, 0x36, 17045);
    bus.io_write(0x40, 0);
    bus.io_write(0x40, 0);
    run_timer(&mut bus, 30_000);
    assert_eq!(bus.pit0.reload(), 0x10000);
    program_pit0(&mut bus, 0x36, 17045);
    assert_eq!(
        pit0_rates_logged(&mut bus),
        [
            "[PIT] Channel 0 Frequency set to 70 Hz",
            "[PIT] Channel 0 Frequency set to 70 Hz",
        ]
    );
}

/// The channel 0 rates logged since the backlog was last taken.
fn pit0_rates_logged(bus: &mut Bus) -> Vec<String> {
    bus.take_log_backlog()
        .into_iter()
        .map(|(_, line)| line)
        .filter(|line| line.starts_with("[PIT] Channel 0"))
        .collect()
}

#[test]
fn control_word_stops_the_timer_until_a_count_is_written() {
    let mut bus = bus_at(1000);
    bus.io_write(0x43, 0x34);
    assert!(run_timer(&mut bus, 1_000_000).is_empty());
    // The low byte alone must not start counting. Complete a count
    // of 1000 ticks (03E8h) at the two-second mark.
    bus.io_write(0x40, 0xE8);
    assert!(run_timer(&mut bus, 1_000_000).is_empty());
    bus.io_write(0x40, 0x03);
    assert_eq!(run_timer(&mut bus, 1_000), [2_000_839]);
}

#[test]
fn a_control_word_stops_the_count_where_it_got_to() {
    // Second Reality times a frame so: count FFFFh in mode 3 from one
    // retrace, and at the next the control word again, and read the count.
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x36, 0xFFFF);
    let start = bus.clock.now_ticks();
    bus.clock.icount += 10_000;
    bus.io_write(0x43, 0x36);
    let elapsed = bus.clock.now_ticks() - start;
    let read = |bus: &mut Bus| bus.io_read(0x40) as u16 | (bus.io_read(0x40) as u16) << 8;
    let stopped = read(&mut bus);
    // An odd count runs down from the even number below it (the 8254's
    // mode 3).
    assert_eq!(stopped as u64, 0xFFFE - 2 * elapsed);
    bus.clock.icount += 10_000;
    assert_eq!(read(&mut bus), stopped, "still where it stopped");
}

#[test]
fn mode_3_counts_down_by_two_twice_a_period() {
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x36, 1000);
    let mut edges = Vec::new();
    // Two port reads take two instructions between samples. At
    // 100, 502 and 1204 us the PIT has advanced 119, 598 and 1436
    // ticks. Each half-period starts at 1000 and loses two per tick.
    for (wait, expected) in [(100, 762), (400, 804), (700, 128)] {
        edges.extend(run_timer(&mut bus, wait));
        bus.io_write(0x43, 0x00); // latch channel 0
        let count = bus.io_read(0x40) as u16 | (bus.io_read(0x40) as u16) << 8;
        assert_eq!(count, expected, "after waiting {wait} instructions");
    }
    // The first edge falls during the last wait. With six port reads
    // and another 100 ms the run covers 101206 us, or 120 periods
    // plus part of the next one.
    assert_eq!(edges, [839]);
    edges.extend(run_timer(&mut bus, 100_000));
    assert_eq!(edges.len(), 120);
    assert_eq!(edges[119], 100_572);
    for (i, pair) in edges.windows(2).enumerate() {
        let gap = pair[1] - pair[0];
        assert!((838..=839).contains(&gap), "gap {i}: {gap}");
    }
}

#[test]
fn counter_reads_follow_emulated_time() {
    let mut bus = bus_at(1000);
    program_pit0(&mut bus, 0x34, 50_000);
    // Returns the latched count and the emulated time it was latched at.
    let read = |bus: &mut Bus| {
        bus.io_write(0x43, 0x00); // latch channel 0
        let latched_at = bus.clock.now_ticks();
        let lo = bus.io_read(0x40) as u16;
        let hi = bus.io_read(0x40) as u16;
        ((hi << 8) | lo, latched_at)
    };
    let (start, t0) = read(&mut bus);
    bus.clock.icount += 1000; // 1193 PIT ticks
    let (later, t1) = read(&mut bus);
    // The count ran down by exactly the elapsed time: the 1000 instructions
    // plus the time the port accesses took.
    assert_eq!((start - later) as u64, t1 - t0);
    assert!((1193..1200).contains(&(t1 - t0)), "{}", t1 - t0);
}

#[test]
fn port_accesses_take_bus_time() {
    // AdLib detection in the MicroProse driver: start the 80 us timer, then
    // wait by reading the status port 200 times. On an ISA bus that takes
    // about 200 us, however fast the CPU is.
    let mut bus = bus_at(50_000);
    bus.io_write(0x388, 0x02);
    bus.io_write(0x389, 0xFF);
    bus.io_write(0x388, 0x04);
    bus.io_write(0x389, 0x21);
    let start = bus.clock.now_micros();
    let mut status = 0;
    for _ in 0..200 {
        status = bus.io_read(0x388);
        bus.clock.icount += 2; // IN AL,DX / LOOP
    }
    assert!(bus.clock.now_micros() - start >= 200);
    assert_eq!(status & 0xE0, 0xC0, "timer 1 expired during the wait");
}

#[test]
fn pic_blocks_lower_priority_until_eoi() {
    let mut bus = bus_at(1000);
    bus.pic.raise(0);
    bus.pic.raise(1);

    assert_eq!(bus.pic_pending_irq(), Some(0));
    bus.pic_acknowledge(0);
    // Timer in service: the keyboard waits.
    assert_eq!(bus.pic_pending_irq(), None);
    assert_eq!(
        bus.io_read(0x20),
        0x02,
        "IRR shows the waiting keyboard IRQ"
    );

    bus.io_write(0x20, 0x20); // non-specific EOI
    assert_eq!(bus.pic.master.isr, 0);
    assert_eq!(bus.pic_pending_irq(), Some(1));
}

#[test]
fn pic_honours_the_mask_and_reads_it_back() {
    let mut bus = bus_at(1000);
    bus.pic.raise(0);
    bus.io_write(0x21, 0x01);
    assert_eq!(bus.pic_pending_irq(), None);
    assert_eq!(bus.io_read(0x21), 0x01);

    bus.io_write(0x21, 0x00);
    assert_eq!(bus.pic_pending_irq(), Some(0));
}

#[test]
fn pic_ocw3_selects_the_in_service_register() {
    let mut bus = bus_at(1000);
    bus.pic.raise(0);
    bus.pic_acknowledge(0);
    bus.io_write(0x20, 0x0B); // OCW3: read ISR
    assert_eq!(bus.io_read(0x20), 0x01);
    bus.io_write(0x20, 0x61); // specific EOI for IRQ 1: IRQ 0 stays in service
    assert_eq!(bus.io_read(0x20), 0x01);
    bus.io_write(0x20, 0x60); // specific EOI for IRQ 0
    assert_eq!(bus.io_read(0x20), 0x00);
}

#[test]
fn bios_timer_handler_sends_eoi() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_32(0x046C, 0x0001_FFFF);
    cpu.bus.pic.raise(0);
    cpu.bus.pic_acknowledge(0);
    rust_dos::interrupts::handle_hle(&mut cpu, 0x08);
    assert_eq!(cpu.bus.pic.master.isr, 0);
    assert_eq!(cpu.bus.read_32(0x046C), 0x0002_0000);
}

#[test]
fn bios_timer_handler_counts_down_the_diskette_motor() {
    // Lightspeed sets the motor-off count to 1 and waits for a tick to
    // clear it; when it runs out, the motors are off.
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_8(0x0440, 2);
    cpu.bus.write_8(0x043F, 0x81);
    rust_dos::interrupts::handle_hle(&mut cpu, 0x08);
    assert_eq!((cpu.bus.read_8(0x0440), cpu.bus.read_8(0x043F)), (1, 0x81));
    rust_dos::interrupts::handle_hle(&mut cpu, 0x08);
    assert_eq!((cpu.bus.read_8(0x0440), cpu.bus.read_8(0x043F)), (0, 0x80));
    // Run out, it stays at 0.
    rust_dos::interrupts::handle_hle(&mut cpu, 0x08);
    assert_eq!(cpu.bus.read_8(0x0440), 0);
}

#[test]
fn bios_timer_handler_returns_with_the_interrupted_flags() {
    use rust_dos::cpu::CpuFlags;
    // A program's ISR chained to ours: the IRET must restore the flags of
    // the code the tick interrupted, whatever the handler left in them.
    for (vector, service) in [(0x08, false), (0x09, false), (0x21, true)] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.set_ss(0x3000);
        cpu.set_sp(0x0100);
        let interrupted = CpuFlags::IF | CpuFlags::CF | CpuFlags::DF;
        cpu.set_cpu_flags(interrupted);
        cpu.push(cpu.flags16());
        cpu.push(0x1234);
        cpu.push(0x0100);
        cpu.set_cpu_flags(CpuFlags::ZF);

        rust_dos::interrupts::return_from_hle(&mut cpu, vector);

        assert_eq!((cpu.cs(), cpu.ip(), cpu.sp()), (0x1234, 0x0100, 0x0100));
        assert!(cpu.get_cpu_flag(CpuFlags::IF));
        // Services hand back their CF/ZF results and clear DF.
        assert_eq!(cpu.get_cpu_flag(CpuFlags::CF), !service, "CF, INT {vector:02X}h");
        assert_eq!(cpu.get_cpu_flag(CpuFlags::ZF), service, "ZF, INT {vector:02X}h");
        assert_eq!(cpu.get_cpu_flag(CpuFlags::DF), !service, "DF, INT {vector:02X}h");
    }
}

#[test]
fn int_1ah_returns_with_interrupts_enabled() {
    use rust_dos::cpu::CpuFlags;
    // 5th Fleet's sound detection delays in a loop on INT 1Ah's tick
    // count with interrupts off, its caller having disabled them.
    // INT 1Ah returns with IF set (probed on the AMI 286 system BIOS
    // in 86Box: fixtures/probe-int1a-sti), so the pending timer
    // interrupt counts the tick the loop waits for. Restoring the
    // caller's IF=0 left the tick frozen at its start value and the
    // loop running forever on "Looking for Sound Card ...".
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.set_ss(0x3000);
    cpu.set_sp(0x0100);
    cpu.set_cpu_flags(CpuFlags::CF);
    cpu.push(cpu.flags16());
    cpu.push(0x1234);
    cpu.push(0x0100);
    cpu.set_cpu_flags(CpuFlags::ZF);

    rust_dos::interrupts::return_from_hle(&mut cpu, 0x1A);

    assert_eq!((cpu.cs(), cpu.ip(), cpu.sp()), (0x1234, 0x0100, 0x0100));
    assert!(cpu.get_cpu_flag(CpuFlags::IF), "INT 1Ah returns with IF set");
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "the handler's CF stands");
    assert!(cpu.get_cpu_flag(CpuFlags::ZF), "the handler's ZF stands");

    // A plain service still restores the caller's IF=0.
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.set_ss(0x3000);
    cpu.set_sp(0x0100);
    cpu.set_cpu_flags(CpuFlags::empty());
    cpu.push(cpu.flags16());
    cpu.push(0x1234);
    cpu.push(0x0100);
    cpu.set_cpu_flags(CpuFlags::ZF);

    rust_dos::interrupts::return_from_hle(&mut cpu, 0x21);

    assert!(!cpu.get_cpu_flag(CpuFlags::IF), "INT 21h keeps the caller's IF");
}

#[test]
fn int_1ah_v86_return_writes_if_into_the_stacked_flags() {
    use rust_dos::cpu::{CpuFlags, Seg};
    // Under a guest's own v86 monitor the return goes through the
    // BIOS's IRET: the IF result rides in the stacked flags word at
    // SS:SP+4 (the frame INT pushed), not in the live flags.
    for (vector, leaves_if_set) in [(0x1A, true), (0x21, false)] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.set_ss(0x3000);
        cpu.set_sp(0x0100);
        cpu.set_cpu_flags(CpuFlags::CF);
        cpu.push(cpu.flags16());
        cpu.push(0x1234);
        cpu.push(0x0100);
        cpu.set_cpu_flags(CpuFlags::ZF);
        cpu.set_cpu_flag(CpuFlags::VM, true); // v86, with an IDT of the guest's own
        assert!(cpu.guest_v86(), "INT {vector:02X}h setup");

        rust_dos::interrupts::return_from_hle(&mut cpu, vector);

        assert_eq!(
            (cpu.cs(), cpu.ip()),
            (0xF000, rust_dos::bios::IRET_HANDLER),
            "INT {vector:02X}h returns through the BIOS IRET"
        );
        let stacked = cpu
            .read_u16(Seg::SS, cpu.sp().wrapping_add(4) as u32)
            .expect("the stacked flags word");
        assert_eq!(
            stacked & CpuFlags::IF.bits() as u16 != 0,
            leaves_if_set,
            "INT {vector:02X}h stacked IF"
        );
    }
}

/// Whale's Voyage's music player hooks INT 1Ch with PUSHA, PUSH CS, POP
/// DS ... POPA, IRET, and so returns with DS set to its own segment. The
/// IBM AT's timer interrupt saves DS, AX and DX around INT 1Ch, so the
/// code the tick interrupted gets its own back.
#[test]
fn bios_timer_handler_keeps_ds_ax_and_dx_across_int_1ch() {
    use rust_dos::exec::{self, NoHook};
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    // INT 1Ch at 2000:0000: DS = CS, AX and DX zero, and a count of its
    // calls at 2000:0100.
    cpu.bus.load_bytes(
        0x20000,
        &[
            0x0E, 0x1F, // PUSH CS; POP DS
            0x31, 0xC0, // XOR AX, AX
            0x31, 0xD2, // XOR DX, DX
            0xFF, 0x06, 0x00, 0x01, // INC WORD [0100h]
            0xCF, // IRET
        ],
    );
    cpu.bus.write_16(0x1C * 4, 0x0000);
    cpu.bus.write_16(0x1C * 4 + 2, 0x2000);
    // The program the ticks interrupt: STI; JMP $ at 3000:0000.
    cpu.bus.load_bytes(0x30000, &[0xFB, 0xEB, 0xFE]);
    cpu.set_cs(0x3000);
    cpu.set_ip(0);
    cpu.set_ss(0x4000);
    cpu.set_sp(0x1000);
    cpu.set_ds(0x5000);
    cpu.set_ax(0x1234);
    cpu.set_dx(0x5678);
    for _ in 0..1000 {
        let end = cpu.bus.clock.icount + 10_000;
        cpu.bus.start_batch(end);
        exec::run_batch(&mut cpu, &mut NoHook, false);
        if cpu.bus.read_16(0x20100) >= 2 && cpu.cs() == 0x3000 {
            break;
        }
    }
    assert!(cpu.bus.read_16(0x20100) >= 2, "INT 1Ch ran on the ticks");
    assert_eq!(cpu.cs(), 0x3000, "back in the program");
    assert_eq!((cpu.ds(), cpu.ax(), cpu.dx()), (0x5000, 0x1234, 0x5678));
    assert_eq!(cpu.sp(), 0x1000, "the stack as it was");
}

#[test]
fn shell_reload_resets_timer_and_pic() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    program_pit0(&mut cpu.bus, 0x34, 0x1F0E);
    cpu.bus.io_write(0x21, 0xFF);
    cpu.bus.pic.raise(0);
    cpu.bus.pic_acknowledge(0);

    cpu.bus.clock.icount += 5_000_000;

    cpu.load_shell();
    assert_eq!(cpu.bus.pit0.reload(), 0x10000);
    // The BIOS rate restarts from now.
    let now = cpu.bus.clock.now_ticks();
    assert_eq!(cpu.bus.pit0.next_event(), Some(now + 0x10000));
    assert_eq!(
        (cpu.bus.pic.master.imr, cpu.bus.pic.master.isr, cpu.bus.pic.master.irr),
        (0, 0, 0)
    );
}

#[test]
fn adlib_timer_runs_on_emulated_time() {
    // The usual AdLib detection: start timer 1 at FFh (80 us), wait, check
    // the status register for the expired bits.
    let mut bus = bus_at(1000);
    let adlib_write = |bus: &mut Bus, reg: u8, value: u8| {
        bus.io_write(0x388, reg);
        bus.io_write(0x389, value);
    };
    adlib_write(&mut bus, 0x04, 0x60);
    adlib_write(&mut bus, 0x04, 0x80);
    assert_eq!(bus.io_read(0x388) & 0xE0, 0x00);
    adlib_write(&mut bus, 0x02, 0xFF);
    adlib_write(&mut bus, 0x04, 0x21);

    std::thread::sleep(Duration::from_millis(2)); // wall time doesn't count
    assert_eq!(bus.io_read(0x388) & 0xE0, 0x00);
    bus.clock.icount += 100; // 100 us at 1000 instructions per ms
    assert_eq!(bus.io_read(0x388) & 0xE0, 0xC0);
}

#[test]
fn pacer_runs_emulated_time_up_to_the_wall_clock() {
    let start = Instant::now();
    let clock = Clock::new(1000);
    let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
    // 20 ms of wall time at 1000 instructions per ms.
    let end = pacer.batch_end(&clock, start + Duration::from_millis(20));
    assert!((19_999..=20_001).contains(&end), "end {}", end);
}

#[test]
fn pacer_drops_a_large_backlog() {
    let start = Instant::now();
    let clock = Clock::new(1000);
    let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
    // A two second stall: run one frame, not two seconds' worth.
    let end = pacer.batch_end(&clock, start + Duration::from_secs(2));
    assert!((16_000..=17_000).contains(&end), "end {}", end);
}

#[test]
fn pacer_counts_the_backlog_it_drops_but_not_a_pause() {
    let start = Instant::now();
    let mut bus = bus_at(1000);
    let mut pacer = Pacer::new(CpuSpeed::Fixed(1000), None, start);
    // A frame that runs its batch, at `ms` on the wall clock.
    let frame = |bus: &mut Bus, pacer: &mut Pacer, ms: u64| {
        bus.clock.icount = pacer.batch_end(&bus.clock, start + Duration::from_millis(ms));
        pacer.end_frame(bus, false, 0, Duration::ZERO, Duration::ZERO);
    };
    frame(&mut bus, &mut pacer, 0);
    frame(&mut bus, &mut pacer, 16);
    // The host took a second over the next frame: the backlog past the
    // frame it runs is lost.
    frame(&mut bus, &mut pacer, 1016);
    let lost = pacer.lost();
    assert!((950..1000).contains(&lost.as_millis()), "{:?}", lost);
    // Paused for five seconds, the frontend drawing frames that run
    // nothing: the backlog is the pause's.
    for _ in 0..3 {
        pacer.end_frame(&bus, false, 0, Duration::ZERO, Duration::ZERO);
    }
    frame(&mut bus, &mut pacer, 6016);
    assert_eq!(pacer.lost(), lost);
    // Three seconds with no frames at all (a page in the background): the
    // frontend stopped, and that is no measure of the host.
    frame(&mut bus, &mut pacer, 9016);
    assert_eq!(pacer.lost(), lost);
}

#[test]
fn auto_speed_follows_the_program() {
    let start = Instant::now();
    let fast = Duration::from_millis(2);
    let mut bus = bus_at(3000);
    let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, start);
    // Run `ms` of emulated time, a frame at a time, moving `io` bytes on
    // a drive in each, returning the speed the pacer asks for last.
    let run = |bus: &mut Bus, pacer: &mut Pacer, protected: bool, io: u64, ms: u64| {
        let mut asked = None;
        for _ in 0..ms / 16 {
            bus.clock.icount += bus.clock.cycles_per_ms() as u64 * 16;
            bus.activity.io_bytes += io;
            if let Some(speed) = pacer.end_frame(bus, protected, 333_000, fast, Duration::ZERO) {
                bus.set_cycles_per_ms(speed);
                asked = Some(speed);
            }
        }
        asked
    };
    // A real-mode program that shows nothing stays at the real-mode speed.
    assert_eq!(run(&mut bus, &mut pacer, false, 0, 2000), None);
    assert_eq!(bus.clock.cycles_per_ms(), 3000);
    // A protected-mode one at work (loading) gets what the host has.
    run(&mut bus, &mut pacer, true, 10_000, 2000);
    assert!(bus.clock.cycles_per_ms() > 100_000, "{}", bus.clock.cycles_per_ms());
    // Done, it goes back at once, before a delay loop it times next can
    // run at that speed.
    assert_eq!(run(&mut bus, &mut pacer, true, 0, 160), Some(20_000));
    run(&mut bus, &mut pacer, true, 10_000, 2000);
    assert!(bus.clock.cycles_per_ms() > 100_000, "{}", bus.clock.cycles_per_ms());
    // One that does nothing goes down to a 486's speed.
    run(&mut bus, &mut pacer, true, 0, 20_000);
    assert_eq!(bus.clock.cycles_per_ms(), 20_000);
    // Once it ends, whatever runs next starts from the real-mode speed.
    assert_eq!(run(&mut bus, &mut pacer, false, 0, 16), Some(3000));
}

#[test]
fn auto_speed_keeps_a_real_mode_game_within_its_cpu() {
    // Ultimate Domain's map (#1813): a real-mode game whose frame rate
    // follows the speed, 23 frames a second at 51,000, on a host that runs
    // far more. Past about 78,500 a pass of its main loop can end inside
    // one timer tick, and the game divides by the ticks it counted. The
    // 486 it runs on, a DX2-66, stops short of that.
    let fastest = |model| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.model = model;
        cpu.bus.set_cycles_per_ms(3000);
        let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, Instant::now());
        let (mut frames, mut fastest) = (0.0, 0);
        for _ in 0..60 * 30 {
            let speed = cpu.bus.clock.cycles_per_ms();
            let executed = speed as u64 * 50 / 3;
            cpu.bus.clock.icount += executed;
            frames += speed as f64 * 0.00045 / 60.0;
            cpu.bus.activity.swapped(frames as u64);
            frames = frames.fract();
            // 2 ns an instruction: the host runs about 400,000 a ms.
            let exec = Duration::from_nanos(executed * 2);
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, Duration::ZERO) {
                cpu.bus.set_cycles_per_ms(next);
            }
            fastest = fastest.max(cpu.bus.clock.cycles_per_ms());
        }
        fastest
    };
    let on_a_486 = fastest(CpuModel::I486);
    assert!((40_000..=52_800).contains(&on_a_486), "{on_a_486}");
    // A Pentium runs more than hosts do: the game gets what the host has.
    let on_a_pentium = fastest(CpuModel::Pentium);
    assert!(on_a_pentium > 100_000, "{on_a_pentium}");
}

#[test]
fn a_fixed_speed_past_the_cpus_real_mode_speed_says_so_once() {
    // `cycles=auto` keeps a real-mode game within what its CPU ran
    // (52,800 on a 486). A fixed speed or `max` stays what the user chose,
    // and the log says once that a game timing its loop by the timer may
    // fail there (#1813). Choosing a speed again says it again.
    let lines = |model, speed: CpuSpeed, cycles: u32, frames: usize| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.model = model;
        cpu.bus.set_cycles_per_ms(cycles);
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = log.clone();
        cpu.bus.log_hook = Some(Box::new(move |line: &str| {
            if line.starts_with("[SPEED]") {
                sink.lock().unwrap().push(line.to_string());
            }
        }));
        let mut pacer = Pacer::new(speed, None, Instant::now());
        for i in 0..frames {
            if i == frames / 2 {
                pacer.set_speed(speed);
            }
            let executed = cpu.bus.clock.cycles_per_ms() as u64 * 50 / 3;
            cpu.bus.clock.icount += executed;
            // 2 ns an instruction: the host runs about 400,000 a ms.
            let exec = Duration::from_nanos(executed * 2);
            if let Some(next) = pacer.end_cpu_frame(&mut cpu, executed, exec, Duration::ZERO) {
                cpu.bus.set_cycles_per_ms(next);
            }
        }
        let speed = cpu.bus.clock.cycles_per_ms();
        let lines = log.lock().unwrap().clone();
        (speed, lines)
    };
    let (speed, said) = lines(CpuModel::I486, CpuSpeed::Fixed(100_000), 100_000, 20);
    assert_eq!(speed, 100_000);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains("cycles=100000") && said[0].contains("52800"),
        "{}",
        said[0]
    );
    // `max` goes as far as the host keeps up with, here past 52,800.
    let (speed, said) = lines(CpuModel::I486, CpuSpeed::Max, 20_000, 600);
    assert!(speed > 100_000, "{speed}");
    assert!(
        !said.is_empty() && said[0].contains("cycles=max"),
        "{said:?}"
    );
    // Within the 486's speed, and on a model with no such speed, nothing.
    assert!(
        lines(CpuModel::I486, CpuSpeed::Fixed(40_000), 40_000, 20)
            .1
            .is_empty()
    );
    assert!(
        lines(CpuModel::Pentium, CpuSpeed::Fixed(100_000), 100_000, 20)
            .1
            .is_empty()
    );
    // `auto` keeps within it, and says nothing.
    assert!(
        lines(CpuModel::I486, CpuSpeed::Auto(3000), 3000, 600)
            .1
            .is_empty()
    );
}

#[test]
fn auto_speed_parses_and_prints() {
    assert_eq!(CpuSpeed::default(), CpuSpeed::Auto(3000));
    assert_eq!(CpuSpeed::parse("auto"), Ok(CpuSpeed::Auto(3000)));
    assert_eq!(CpuSpeed::parse(" Auto  8000 "), Ok(CpuSpeed::Auto(8000)));
    assert!(CpuSpeed::parse("auto 0").is_err());
    assert!(CpuSpeed::parse("auto 3000 max").is_err());
    assert!(CpuSpeed::parse("3000 3000").is_err());
    for speed in [CpuSpeed::Max, CpuSpeed::Fixed(1234), CpuSpeed::Auto(3000), CpuSpeed::Auto(8000)] {
        assert_eq!(CpuSpeed::parse(&speed.to_string()), Ok(speed));
    }
    assert_eq!(CpuSpeed::Auto(3000).to_string(), "auto");
}

#[test]
fn max_speed_tracks_host_throughput() {
    let start = Instant::now();
    let bus = bus_at(20_000);
    let mut pacer = Pacer::new(CpuSpeed::Max, None, start);
    // Plenty of headroom: speed goes up, by at most 10% per frame, once
    // frames took long enough to time.
    let fast = |pacer: &mut Pacer| {
        pacer.end_frame(&bus, false, 333_000, Duration::from_millis(2), Duration::from_millis(1))
    };
    for _ in 0..4 {
        assert_eq!(fast(&mut pacer), None);
    }
    assert_eq!(fast(&mut pacer), Some(22_000));
    // Slower than real time: speed goes down.
    let down = pacer.end_frame(
        &bus,
        false,
        333_000,
        Duration::from_millis(30),
        Duration::from_millis(1),
    );
    assert_eq!(down, Some(18_000));
    // Fixed speed never changes.
    let mut fixed = Pacer::new(CpuSpeed::Fixed(20_000), None, start);
    assert_eq!(
        fixed.end_frame(&bus, true, 333_000, Duration::from_millis(2), Duration::ZERO),
        None
    );
}

#[test]
fn max_speed_comes_back_from_a_speed_too_low_to_time() {
    // A host busy elsewhere pushed the speed down to where a frame runs
    // fewer instructions than a measurement takes (Oni after a state load
    // with the OpenGL renderer, #204): no frame measures the host any
    // more, so the speed has to climb back by itself.
    let start = Instant::now();
    let mut bus = bus_at(150);
    let mut pacer = Pacer::new(CpuSpeed::Max, None, start);
    // A frame (1/60 s) of instructions at the speed, all of them run, on a
    // host that takes 100 ns an instruction, with 1 ms of other work.
    let frame = |pacer: &mut Pacer, bus: &mut Bus| {
        let executed = bus.clock.cycles_per_ms() as u64 * 50 / 3;
        let exec = Duration::from_nanos(executed * 100);
        let next = pacer.end_frame(bus, true, executed, exec, Duration::from_millis(1));
        if let Some(next) = next {
            bus.set_cycles_per_ms(next);
        }
        next
    };
    let mut frames = 0;
    while bus.clock.cycles_per_ms() * 50 / 3 < 10_000 {
        let before = bus.clock.cycles_per_ms();
        assert!(
            frame(&mut pacer, &mut bus).is_some_and(|next| next > before),
            "stuck at {}",
            before
        );
        frames += 1;
    }
    assert!(frames < 20, "{} frames", frames);
    // From there frames are timed again, and the speed settles where the
    // host's measurements put it: 85% of a frame less the other work, at
    // 100 ns an instruction, is about 7,900 instructions per ms.
    for _ in 0..300 {
        frame(&mut pacer, &mut bus);
    }
    let speed = bus.clock.cycles_per_ms();
    assert!((7_500..=8_000).contains(&speed), "settled at {}", speed);
}

#[test]
fn max_speed_comes_back_with_a_guest_that_halts_part_of_each_frame() {
    // At 650 a frame has room for 10,833 instructions, enough to time, but
    // a guest halted for a quarter of it runs about 8,100, and no frame is
    // measured. The speed climbs until what the guest runs can be timed.
    let start = Instant::now();
    let mut bus = bus_at(650);
    let mut pacer = Pacer::new(CpuSpeed::Max, None, start);
    let ran = |bus: &Bus| bus.clock.cycles_per_ms() as u64 * 50 / 3 * 3 / 4;
    let mut frames = 0;
    while ran(&bus) < 10_000 {
        let before = bus.clock.cycles_per_ms();
        let executed = ran(&bus);
        let exec = Duration::from_nanos(executed * 100);
        let next = pacer.end_frame(&bus, true, executed, exec, Duration::from_millis(1));
        assert!(
            next.is_some_and(|next| next > before),
            "stuck at {}",
            before
        );
        bus.set_cycles_per_ms(next.unwrap());
        frames += 1;
        assert!(frames < 10, "{} frames", frames);
    }
    // A frame paused in the settings window runs nothing and leaves the
    // speed alone.
    bus.set_cycles_per_ms(200);
    assert_eq!(
        pacer.end_frame(&bus, true, 0, Duration::ZERO, Duration::ZERO),
        None
    );
}

#[test]
fn auto_speed_is_never_capped_below_a_speed_that_can_be_timed() {
    // `auto 300` in real mode at 2,000, on a host that measures as able to
    // run only about 200 instructions per ms: capped there, a frame would
    // run 3,333 instructions, too few for the host to be measured again,
    // and the cap would stay. It stops at a speed whose frames are timed.
    let start = Instant::now();
    let mut bus = bus_at(2000);
    let mut pacer = Pacer::new(CpuSpeed::Auto(300), None, start);
    for frame in 0..600 {
        let executed = bus.clock.cycles_per_ms() as u64 * 50 / 3;
        bus.clock.icount += executed;
        // A game short of its frame rate: the search wants more.
        bus.activity.swapped((frame % 4 == 0) as u64);
        // 4.2 us an instruction: 85% of a frame fits about 3,400 of them.
        let exec = Duration::from_nanos(executed * 4200);
        if let Some(speed) = pacer.end_frame(&bus, false, executed, exec, Duration::ZERO) {
            bus.set_cycles_per_ms(speed);
        }
    }
    assert_eq!(bus.clock.cycles_per_ms(), 1200);
}

#[test]
fn auto_speed_is_not_taken_down_by_the_host_estimate_alone() {
    // The estimate is noisy, and a stall sinks it for a moment. Only a
    // measurement changes the speed, and it knows if the host fell behind.
    let start = Instant::now();
    let mut bus = bus_at(60_000);
    let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, start);
    for _ in 0..20 {
        pacer.batch_end(&bus.clock, start);
        let executed = 1_000_000;
        bus.clock.icount += executed;
        // About 30,000 instructions per ms fit into a frame.
        let exec = Duration::from_nanos(executed * 28);
        let next = pacer.end_frame(&bus, true, executed, exec, Duration::ZERO);
        assert_eq!(next, None);
    }
}

#[test]
fn auto_speed_goes_by_the_host_estimate_where_frames_do_not_run_by_the_wall_clock() {
    // Libretro's frontend runs the frames, and no backlog is ever dropped:
    // the estimate is all that tells a scene is too heavy for the host.
    let start = Instant::now();
    let mut bus = bus_at(60_000);
    let mut pacer = Pacer::new(CpuSpeed::Auto(3000), None, start);
    let executed = 1_000_000;
    bus.clock.icount += executed;
    let exec = Duration::from_nanos(executed * 28);
    let next = pacer.end_frame(&bus, true, executed, exec, Duration::ZERO);
    assert!(next.is_some_and(|speed| speed < 35_000), "{:?}", next);
}

#[test]
fn cpu_speed_parses_max_and_numbers() {
    assert_eq!(CpuSpeed::parse("max"), Ok(CpuSpeed::Max));
    assert_eq!(CpuSpeed::parse(" MAX "), Ok(CpuSpeed::Max));
    assert_eq!(CpuSpeed::parse("3000"), Ok(CpuSpeed::Fixed(3000)));
    assert!(CpuSpeed::parse("0").is_err());
    assert!(CpuSpeed::parse("fast").is_err());
}

#[test]
fn int_1a_reads_the_bios_tick_count() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_16(0x046C, 0x1234);
    cpu.bus.write_16(0x046E, 0x0005);
    cpu.bus.write_8(0x0470, 1);
    cpu.set_ax(0x0000);
    rust_dos::interrupts::int1a::handle(&mut cpu);
    assert_eq!((cpu.cx(), cpu.dx(), cpu.ax() & 0xFF), (0x0005, 0x1234, 1));
    // The midnight flag is reported once.
    rust_dos::interrupts::int1a::handle(&mut cpu);
    assert_eq!(cpu.ax() & 0xFF, 0);
}

#[test]
fn sound_blaster_irq_stays_raised_until_the_driver_acks_it() {
    let mut bus = bus_at(1000);
    bus.io_write(0x21, 0x01); // mask the timer
    bus.io_write(0x22C, 0xF2); // DSP: force an 8-bit IRQ (IRQ 7)
    assert_eq!(bus.pic_pending_irq(), Some(7));
    bus.pic_acknowledge(7);
    // In service: not delivered again, although the card still raises it.
    assert_eq!(bus.pic_pending_irq(), None);
    assert!(bus.sb.as_ref().unwrap().irq_pending());

    bus.io_read(0x22E); // ISR acknowledges the card...
    bus.io_write(0x20, 0x20); // ...and the PIC
    assert_eq!(bus.pic_pending_irq(), None);
    assert_eq!(bus.pic.master.isr, 0);
}

#[test]
fn sound_blaster_irq_ended_only_at_the_pic_comes_once() {
    // DMX finds the card's IRQ with a handler that notes the IRQ and sends
    // the EOI, leaving the card unacknowledged: the PICs are edge-triggered.
    let mut bus = bus_at(1000);
    bus.io_write(0x21, 0x01); // mask the timer
    bus.io_write(0x22C, 0xF2);
    assert_eq!(bus.pic_pending_irq(), Some(7));
    bus.pic_acknowledge(7);
    bus.io_write(0x20, 0x20);
    assert_eq!(bus.pic_pending_irq(), None);
    // Another interrupt of the same kind before the acknowledge: the line
    // is up already.
    bus.io_write(0x22C, 0xF2);
    assert_eq!(bus.pic_pending_irq(), None);
    // Acknowledged, the next one comes.
    bus.io_read(0x22E);
    bus.io_write(0x22C, 0xF2);
    assert_eq!(bus.pic_pending_irq(), Some(7));
}

#[test]
fn sound_blaster_irq_acknowledged_before_it_is_taken_is_withdrawn() {
    let mut bus = bus_at(1000);
    bus.io_write(0x21, 0x81); // mask the timer and IRQ 7
    bus.io_write(0x22C, 0xF2);
    assert_eq!(bus.pic.master.irr & 0x80, 0x80);
    // The driver polls the card and acknowledges it.
    bus.io_read(0x22E);
    bus.io_write(0x21, 0x01);
    assert_eq!(bus.pic_pending_irq(), None);
}

#[test]
fn bios_wait_passes_emulated_time_with_interrupts_enabled() {
    use rust_dos::cpu::CpuFlags;
    use rust_dos::exec::{self, NoHook};
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.set_cycles_per_ms(1000);
    // MOV AH,86h; XOR CX,CX; MOV DX,20000 (20 ms); INT 15h; HLT
    cpu.bus.load_bytes(0x20000, &[0xB4, 0x86, 0x31, 0xC9, 0xBA, 0x20, 0x4E, 0xCD, 0x15, 0xF4]);
    cpu.set_cs(0x2000);
    cpu.set_ip(0);
    cpu.set_ss(0x3000);
    cpu.set_sp(0x0100);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    let start = cpu.bus.clock.now_micros();
    while cpu.ip() != 0x0A {
        let end = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(end);
        exec::run_batch(&mut cpu, &mut NoHook, false);
        assert!(cpu.bus.clock.now_micros() - start < 100_000, "the wait ends");
    }
    let waited = cpu.bus.clock.now_micros() - start;
    assert!((20_000..25_000).contains(&waited), "waited {} us", waited);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
}

#[test]
fn an_adlib_delay_reads_channel_2_down() {
    // Bloodnet's AdLib driver waits after each register write by reading
    // channel 2 in mode 4: the LSB, then MSB and LSB pairs until the LSB
    // has dropped by more than 4.
    let mut bus = bus_at(20_000);
    bus.io_write(0x43, 0xB8);
    let ppi = bus.io_read(0x61);
    bus.io_write(0x61, ppi | 1);
    bus.io_write(0x42, 0);
    bus.io_write(0x42, 0);
    let start = bus.clock.now_ticks();
    let first = bus.io_read(0x42);
    for reads in 0.. {
        assert!(reads < 1000, "the wait doesn't end");
        bus.io_read(0x42);
        let lsb = bus.io_read(0x42);
        bus.clock.icount += 4;
        if first.wrapping_sub(lsb) > 4 {
            break;
        }
    }
    assert!(bus.clock.now_ticks() - start >= 5);
}

#[test]
fn channel_2_square_wave_follows_its_gate() {
    let mut bus = bus_at(1000);
    let out = |bus: &mut Bus| bus.io_read(0x61) & 0x20 != 0;
    // A tone of 1000 ticks with the gate high: the output is high for the
    // first 500 ticks, low for the next.
    bus.io_write(0x61, 0x01);
    bus.io_write(0x43, 0xB6);
    bus.io_write(0x42, 0xE8);
    bus.io_write(0x42, 0x03);
    assert!(out(&mut bus));
    bus.clock.icount += 600; // about 716 ticks
    assert!(!out(&mut bus));
    // The gate low forces it high and stops the count; up again, the
    // period starts over.
    bus.io_write(0x61, 0x00);
    assert!(out(&mut bus));
    let held = latched_pit2(&mut bus);
    bus.clock.icount += 300;
    let later = latched_pit2(&mut bus);
    assert_eq!(held, later);
    bus.io_write(0x61, 0x01);
    assert!(out(&mut bus));
    let restarted = latched_pit2(&mut bus);
    assert!(restarted > 990, "{}", restarted);
}

#[test]
fn channel_2_mode_1_waits_for_the_gate() {
    let mut bus = bus_at(1000);
    let out = |bus: &mut Bus| bus.io_read(0x61) & 0x20 != 0;
    bus.io_write(0x61, 0x00);
    // Mode 1, count 100: nothing happens until the gate rises.
    bus.io_write(0x43, 0xB2);
    bus.io_write(0x42, 100);
    bus.io_write(0x42, 0);
    bus.clock.icount += 1000;
    assert!(out(&mut bus));
    bus.io_write(0x61, 0x01);
    assert!(!out(&mut bus));
    bus.clock.icount += 200; // about 239 ticks
    assert!(out(&mut bus));
    // Another rising edge fires it again.
    bus.io_write(0x61, 0x00);
    bus.io_write(0x61, 0x01);
    assert!(!out(&mut bus));
}

/// Where the channel 2 program keeps its results, in its segment.
const PIT2_TICKS: u16 = 0x400;
const PIT2_FRESH: u16 = 0x402;
const PIT2_HELD: u16 = 0x404;
const PIT2_OUT_HELD: u16 = 0x406;

/// A COM program timing 50 ms twenty times on PIT channel 2 as Memtest86+'s
/// `cpuspeed()` and Linux's TSC calibration do: gate high, speaker off,
/// count 59659 in mode 0, then poll port 61h bit 5 until the output goes
/// high at terminal count. It keeps the BIOS ticks the twenty waits took,
/// then a count of FFFFh latched just after it was written, and one of
/// 1000h latched with the gate low (with the output then).
fn pit2_program() -> Vec<u8> {
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(16).unwrap();
    let asm = |a: &mut CodeAssembler| -> Result<(), IcedError> {
        a.mov(ax, 0x40)?;
        a.mov(es, ax)?;
        let mut sync = a.create_label();
        a.mov(bx, word_ptr(0x6C).es())?;
        a.set_label(&mut sync)?;
        a.cmp(bx, word_ptr(0x6C).es())?;
        a.je(sync)?;
        a.mov(bx, word_ptr(0x6C).es())?;
        a.mov(si, 20)?;
        let mut measure = a.create_label();
        let mut poll = a.create_label();
        a.set_label(&mut measure)?;
        a.in_(al, 0x61)?;
        a.and(al, 0xFD)?;
        a.or(al, 1)?;
        a.out(0x61, al)?;
        a.mov(al, 0xB0)?;
        a.out(0x43, al)?;
        a.mov(al, 0x0B)?;
        a.out(0x42, al)?;
        a.mov(al, 0xE9)?;
        a.out(0x42, al)?;
        a.set_label(&mut poll)?;
        a.in_(al, 0x61)?;
        a.test(al, 0x20)?;
        a.jz(poll)?;
        a.dec(si)?;
        a.jnz(measure)?;
        a.mov(ax, word_ptr(0x6C).es())?;
        a.sub(ax, bx)?;
        a.mov(word_ptr(PIT2_TICKS), ax)?;
        // A fresh count reads back from where it starts.
        a.mov(al, 0xB0)?;
        a.out(0x43, al)?;
        a.mov(al, 0xFF)?;
        a.out(0x42, al)?;
        a.out(0x42, al)?;
        a.mov(al, 0x80)?;
        a.out(0x43, al)?;
        a.in_(al, 0x42)?;
        a.mov(byte_ptr(PIT2_FRESH), al)?;
        a.in_(al, 0x42)?;
        a.mov(byte_ptr(PIT2_FRESH + 1), al)?;
        // With the gate low, the count holds and the output stays low.
        a.in_(al, 0x61)?;
        a.and(al, 0xFC)?;
        a.out(0x61, al)?;
        a.mov(al, 0xB0)?;
        a.out(0x43, al)?;
        a.mov(al, 0x00)?;
        a.out(0x42, al)?;
        a.mov(al, 0x10)?;
        a.out(0x42, al)?;
        a.mov(cx, 5000)?;
        let mut idle = a.create_label();
        a.set_label(&mut idle)?;
        a.loop_(idle)?;
        a.mov(al, 0x80)?;
        a.out(0x43, al)?;
        a.in_(al, 0x42)?;
        a.mov(byte_ptr(PIT2_HELD), al)?;
        a.in_(al, 0x42)?;
        a.mov(byte_ptr(PIT2_HELD + 1), al)?;
        a.in_(al, 0x61)?;
        a.mov(byte_ptr(PIT2_OUT_HELD), al)?;
        // The gate up again, it runs out.
        a.or(al, 1)?;
        a.out(0x61, al)?;
        let mut out = a.create_label();
        a.set_label(&mut out)?;
        a.in_(al, 0x61)?;
        a.test(al, 0x20)?;
        a.jz(out)?;
        a.mov(ax, 0x4C2A)?;
        a.int(0x21)
    };
    asm(&mut a).unwrap();
    let mut image = a.assemble(0x100).unwrap();
    image.resize(0x500 - 0x100, 0);
    image
}

#[test]
fn pit_channel_2_times_a_calibration_loop() {
    use rust_dos::exec::{NoHook, StopReason, run_batch};
    let dir = std::path::PathBuf::from("target/test_timer/pit2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("T.COM"), pit2_program()).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.load_shell();
    assert!(cpu.load_executable("T.COM", None));
    cpu.bus.set_cycles_per_ms(20_000);
    let psp = cpu.current_psp as usize;
    let ended = (0..2000).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded
    });
    assert!(ended, "the program didn't end");
    assert_eq!(cpu.errorlevel, 0x2A);
    let word = |offset: u16| cpu.bus.read_16(psp * 16 + offset as usize);
    // Twenty times 50 ms is a second: 18.2 BIOS ticks.
    assert!((17..=19).contains(&word(PIT2_TICKS)), "{} ticks", word(PIT2_TICKS));
    assert!(word(PIT2_FRESH) >= 0xFF00, "{:04X}", word(PIT2_FRESH));
    assert_eq!(word(PIT2_HELD), 0x1000);
    assert_eq!(word(PIT2_OUT_HELD) & 0x20, 0);
}

#[test]
fn a_mode_0_control_word_still_stops_channel_2() {
    // Tony & Friends in Kellogg's Land times its frames so: mode 0 with the
    // gate low, a count, a latch, then the gate up. The count it reads is
    // the one it wrote, and the control word stops a running count.
    let mut bus = bus_at(20_000);
    bus.io_write(0x61, 0x00);
    bus.io_write(0x43, 0xB0);
    let stopped = latched_pit2(&mut bus);
    bus.clock.icount += 1_000;
    assert_eq!(latched_pit2(&mut bus), stopped);
    bus.io_write(0x42, 0xB2);
    bus.io_write(0x42, 0x41);
    bus.clock.icount += 1_000;
    assert_eq!(latched_pit2(&mut bus), 0x41B2);
    bus.io_write(0x61, 0x01);
    bus.clock.icount += 1_000;
    assert!(latched_pit2(&mut bus) < 0x41B2);
}

/// Bao Xiao San Guo Zhi's random numbers (SANGO.EXE, DOSBox-X issue 1274):
/// a counter latch command, a square wave control word, then the count's
/// two bytes, never writing a count. Returns how many of eight calls
/// differ.
fn sango_rolls(bus: &mut Bus) -> usize {
    let mut rolls = Vec::new();
    for call in 0..8u64 {
        bus.clock.icount += 1_000 + 37 * call;
        bus.io_write(0x43, 0x86);
        bus.io_write(0x43, 0xB6);
        let lsb = bus.io_read(0x42) as u16;
        let msb = bus.io_read(0x42) as u16;
        rolls.push(msb << 8 | lsb);
    }
    rolls.sort_unstable();
    rolls.dedup();
    rolls.len()
}

#[test]
fn channel_2_keeps_counting_after_a_square_wave_control_word() {
    // A square wave already runs with the gate high; the game's control
    // words leave it running, so every roll differs.
    let mut bus = bus_at(20_000);
    bus.io_write(0x61, 0x01);
    bus.io_write(0x43, 0xB6);
    bus.io_write(0x42, 0x00);
    bus.io_write(0x42, 0x00);
    assert_eq!(sango_rolls(&mut bus), 8);
}

/// Channel 2's count, through a counter latch command.
fn latched_pit2(bus: &mut Bus) -> u16 {
    bus.io_write(0x43, 0x80);
    bus.io_read(0x42) as u16 | (bus.io_read(0x42) as u16) << 8
}

#[test]
fn a_count_after_a_square_wave_control_word_loads_at_once() {
    // The control word leaves the rate generator running, but the count
    // written after it starts over at once, as after any control word,
    // without waiting for the running period to end.
    let mut bus = bus_at(20_000);
    bus.io_write(0x61, 0x01);
    bus.io_write(0x43, 0xB4);
    bus.io_write(0x42, 0x00);
    bus.io_write(0x42, 0x00);
    bus.clock.icount += 1_000;
    bus.io_write(0x43, 0xB4);
    bus.io_write(0x42, 0x00);
    bus.io_write(0x42, 0x10);
    let count = latched_pit2(&mut bus);
    assert!((0xF00..=0x1000).contains(&count), "{:04X}", count);
    // A count written while it runs, with no control word before it,
    // waits for the period to end.
    bus.io_write(0x42, 0x00);
    bus.io_write(0x42, 0x20);
    assert!(latched_pit2(&mut bus) <= 0x1000);
}

#[test]
fn a_due_count_and_port_61h_survive_a_save_state() {
    use rust_dos::savestate::machine;
    let machine = || {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(20_000);
        cpu.load_shell();
        cpu
    };
    let mut a = machine();
    a.bus.io_write(0x61, 0x0D);
    a.bus.io_write(0x43, 0xB6);
    a.bus.io_write(0x42, 0x00);
    a.bus.io_write(0x42, 0x00);
    a.bus.clock.icount += 1_000;
    a.bus.io_write(0x43, 0xB6);
    let (bytes, parts) = machine::save_parts(&a);
    let mut b = machine();
    machine::load(&mut b, &bytes).unwrap();
    assert!(b.bus.pit2.count_due);
    assert!(machine::save(&b) == bytes);
    assert_eq!(b.bus.io_read(0x61) & 0x0F, 0x0D);

    // A PIT2 section that ends before the flag, as states saved before it
    // was kept, loads without it.
    let range = |name: &str| parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {}", name)).1.clone();
    let later = range("PIT2.pit2_count_due").start..range("8254").start;
    let mut old = bytes[..later.start].to_vec();
    old.extend_from_slice(&bytes[later.end..]);
    // The section's length follows its tag and version.
    let len_at = range("PIT2").start + 6;
    let len = u32::from_le_bytes(old[len_at..len_at + 4].try_into().unwrap()) - later.len() as u32;
    old[len_at..len_at + 4].copy_from_slice(&len.to_le_bytes());
    let mut c = machine();
    c.bus.io_write(0x61, 0x0C);
    machine::load(&mut c, &old).unwrap();
    assert!(!c.bus.pit2.count_due);
    assert_eq!(c.bus.io_read(0x61) & 0x0C, 0);
}

#[test]
fn the_time_stamp_counter_survives_a_save_state() {
    use rust_dos::savestate::machine;
    let machine = || {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.model = rust_dos::cpu::CpuModel::PentiumII;
        cpu.bus.set_cycles_per_ms(20_000);
        cpu.load_shell();
        cpu
    };
    let mut a = machine();
    a.bus.clock.icount += 1_000;
    a.set_tsc_speed(CpuSpeed::Max);
    a.bus.set_cycles_per_ms(30_000);
    a.bus.clock.icount += 30_000;
    let tsc = a.tsc();
    let (bytes, parts) = machine::save_parts(&a);
    let mut b = machine();
    machine::load(&mut b, &bytes).unwrap();
    assert_eq!(b.tsc(), tsc);
    b.bus.clock.icount += 30_000;
    assert_eq!(b.tsc(), tsc + 450_000_000 / 1000, "1 ms more at the Pentium II's clock");

    // A state saved before the section counted instructions.
    let range = |name: &str| parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {}", name)).1.clone();
    let tsc_section = range("TSC").start..range("VIDE").start;
    let mut old = bytes[..tsc_section.start].to_vec();
    old.extend_from_slice(&bytes[tsc_section.end..]);
    let mut c = machine();
    machine::load(&mut c, &old).unwrap();
    assert_eq!(c.bus.clock.tsc.hz, None);
    assert_eq!(c.tsc(), a.bus.clock.icount.wrapping_add(a.tsc_offset));
}

#[test]
fn channel_2_starts_with_its_gate_low() {
    // As on a real PC: read without being set up, the count holds, and
    // Bao Xiao San Guo Zhi's rolls all come out the same.
    let mut bus = bus_at(20_000);
    assert_eq!(bus.io_read(0x61) & 0x03, 0);
    let first = latched_pit2(&mut bus);
    bus.clock.icount += 1_000;
    assert_eq!(latched_pit2(&mut bus), first);
    assert_eq!(sango_rolls(&mut bus), 1);
}

#[test]
fn pit2_gate_at_start_runs_channel_2() {
    use rust_dos::config::SoundConfig;
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.set_cycles_per_ms(20_000);
    let off = SoundConfig::default();
    let on = SoundConfig { pit2_gate_at_start: true, ..SoundConfig::default() };
    rust_dos::sound::apply_config(&mut cpu, &on, Some(&off));
    // The gate is up and the speaker silent; the count runs.
    assert_eq!(cpu.bus.io_read(0x61) & 0x03, 0x01);
    assert!(!cpu.bus.speaker_on);
    let first = latched_pit2(&mut cpu.bus);
    cpu.bus.clock.icount += 1_000;
    assert_ne!(latched_pit2(&mut cpu.bus), first);
    assert_eq!(sango_rolls(&mut cpu.bus), 8);
    // Turned off again, the gate goes down.
    rust_dos::sound::apply_config(&mut cpu, &off, Some(&on));
    assert_eq!(cpu.bus.io_read(0x61) & 0x03, 0);
    // Turned on after a program left the channel in mode 0 (a game's
    // profile, launched at the DOS prompt), it runs in mode 3 from FFFFh.
    cpu.bus.io_write(0x43, 0xB0);
    cpu.bus.io_write(0x42, 0x34);
    rust_dos::sound::apply_config(&mut cpu, &on, Some(&off));
    assert_eq!(cpu.bus.io_read(0x61) & 0x03, 0x01);
    assert_eq!(sango_rolls(&mut cpu.bus), 8);
}

#[test]
fn a_reboot_puts_back_the_gate_pit2_gate_at_start_asks_for() {
    use rust_dos::config::SoundConfig;
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.set_cycles_per_ms(20_000);
    cpu.load_shell();
    let off = SoundConfig::default();
    let on = SoundConfig { pit2_gate_at_start: true, ..SoundConfig::default() };
    rust_dos::sound::apply_config(&mut cpu, &on, Some(&off));
    // A program beeps, then ends the beep by lowering the gate and the
    // speaker bit; a reboot raises the gate again.
    cpu.bus.io_write(0x61, 0x0F);
    cpu.bus.io_write(0x61, 0x0C);
    rust_dos::boot::reboot_dos(&mut cpu);
    assert_eq!(cpu.bus.io_read(0x61) & 0x0F, 0x01);
    assert_eq!(sango_rolls(&mut cpu.bus), 8);
    // With the setting off, a reboot leaves the speaker off and the gate
    // low, as a real BIOS does after its beep.
    rust_dos::sound::apply_config(&mut cpu, &off, Some(&on));
    cpu.bus.io_write(0x61, 0x0F);
    rust_dos::boot::reboot_dos(&mut cpu);
    assert_eq!(cpu.bus.io_read(0x61) & 0x0F, 0);
    assert!(!cpu.bus.speaker_on);
}

#[test]
fn a_switch_between_modes_2_and_3_stops_channel_2() {
    // Only a control word for the mode that runs leaves the count running;
    // a switch to the other periodic mode stops it until a count comes.
    let mut bus = bus_at(20_000);
    bus.io_write(0x61, 0x01);
    bus.io_write(0x43, 0xB6);
    bus.io_write(0x42, 0xE8);
    bus.io_write(0x42, 0x03);
    bus.clock.icount += 250;
    bus.io_write(0x43, 0xB4);
    let stopped = latched_pit2(&mut bus);
    bus.clock.icount += 1_000;
    assert_eq!(latched_pit2(&mut bus), stopped);
}

#[test]
fn the_tick_count_starts_at_the_time_of_day_and_again_after_a_reboot() {
    // INT 1Ah AH=00h and programs reading 0040:006C take the count for the
    // time of day (Alien Legacy's SETSOUND clock): at 14:30:00 it is
    // 52,200 seconds' worth of ticks.
    let day = chrono::NaiveDate::from_ymd_opt(1995, 4, 11).unwrap();
    rust_dos::hosttime::fix(Some(day.and_hms_opt(14, 30, 0).unwrap()));
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.load_shell();
    assert_eq!(cpu.bus.read_32(0x046C), (52_200 * PIT_HZ / 65536) as u32);
    // A reboot reads the clock again.
    rust_dos::hosttime::fix(Some(day.and_hms_opt(8, 15, 30).unwrap()));
    rust_dos::boot::reboot_dos(&mut cpu);
    rust_dos::hosttime::fix(None);
    assert_eq!(cpu.bus.read_32(0x046C), (29_730 * PIT_HZ / 65536) as u32);
}

#[test]
fn setting_the_time_moves_the_tick_count() {
    // INT 21h AH=2Dh sets the count with the time, as DOS's clock driver
    // does: 09:00:00 is 32,400 seconds' worth of ticks.
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.load_shell();
    cpu.bus.write_8(0x0470, 1);
    cpu.set_ax(0x2D00);
    cpu.set_cx(0x0900);
    cpu.set_dx(0);
    rust_dos::interrupts::handle_hle(&mut cpu, 0x21);
    assert_eq!(cpu.get_al(), 0);
    assert_eq!(cpu.bus.read_32(0x046C), (32_400 * PIT_HZ / 65536) as u32);
    assert_eq!(cpu.bus.read_8(0x0470), 0, "the midnight flag");
}
