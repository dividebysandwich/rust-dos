//! The game port at 201h: nothing plugged in without a controller, the
//! mouse as joystick A,
//! game controllers as one or two joysticks, the deadzone, and the BIOS's
//! INT 15h AH=84h.

use iced_x86::Register;
use rust_dos::bus::Bus;
use rust_dos::cpu::{Cpu, CpuFlags};
use rust_dos::interrupts::int15;
use rust_dos::joystick::{JoystickSettings, JoystickType, PAD_A, PAD_B, PAD_RIGHT, PAD_UP, PAD_X, PAD_Y, PadState};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::video::hercules::CRTC_GRAPHICS;
use std::path::PathBuf;

/// The reads each axis of a controller at rest takes: half the range, and
/// each axis a read later than the one before it.
const CENTRED: [u32; 4] = [230, 231, 232, 233];

/// Fire the one-shots, then read the port until each axis bit goes low:
/// A x, A y, B x, B y. Also return the buttons from the first sample.
fn poll(bus: &mut Bus) -> ([u32; 4], u8) {
    bus.io_write(0x201, 0);
    let mut counts = [0u32; 4];
    let mut first = None;
    for _ in 0..1000 {
        let value = bus.io_read(0x201);
        first.get_or_insert(value);
        for (bit, count) in counts.iter_mut().enumerate() {
            if value & (1 << bit) != 0 {
                *count += 1;
            }
        }
    }
    (counts, first.unwrap() >> 4)
}

/// Read the port as Grand Theft Auto's K.EXE does: count the reads, and
/// at each read where axis bits drop, note the count under those bits
/// taken together. An axis gets a count of its own only if its bit drops
/// alone.
fn poll_by_dropped_bits(bus: &mut Bus) -> [Option<u32>; 4] {
    bus.io_write(0x201, 0);
    let mut counts = [None; 16];
    let mut high = bus.io_read(0x201) & 0x0F;
    for count in 1..1000 {
        let now = bus.io_read(0x201) & 0x0F;
        if now != high {
            counts[usize::from(high - now)] = Some(count);
            high = now;
        }
    }
    [counts[1], counts[2], counts[4], counts[8]]
}

/// A game port with `kind` plugged in, without a deadzone, so the sticks
/// read where they are.
fn bus_with(kind: JoystickType) -> Bus {
    let mut bus = Bus::new(PathBuf::from("."));
    bus.set_joystick(JoystickSettings { kind, deadzone: 0, ..Default::default() });
    bus.set_cycles_per_ms(100_000);
    bus
}

#[test]
fn a_single_read_after_guest_time_sees_centered_axes_discharge() {
    let mut bus = bus_with(JoystickType::FourAxis);
    bus.joystick.set_pad(0, pad([0.0; 4], 0));
    bus.io_write(0x201, 0x05);
    assert_eq!(bus.io_read(0x201) & 0x0F, 0x0F, "axes start charged");

    // A millisecond of guest execution passes without polling the game port.
    bus.clock.icount += 100_000;
    assert_eq!(bus.io_read(0x201) & 0x0F, 0x00, "all centred axes have tripped");
}

#[test]
fn an_unarmed_connected_joystick_is_already_discharged() {
    let mut bus = bus_with(JoystickType::FourAxis);
    bus.joystick.set_pad(0, pad([0.0; 4], 0));

    assert_eq!(bus.io_read(0x201) & 0x0F, 0x00, "no strobe leaves axes discharged");
}

#[test]
fn axes_at_the_same_place_trip_one_at_a_time() {
    // The four timers of a real card reset independently, so axes at the
    // same place needn't trip together. Grand Theft Auto's launcher counts
    // on it.
    for (kind, second) in [(JoystickType::FourAxis, false), (JoystickType::TwoAxis, true)] {
        for (x, y) in [(0.0, 0.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 0.0), (0.0, 1.0)] {
            let mut bus = bus_with(kind);
            bus.joystick.set_pad(0, pad([x, y, x, y], 0));
            if second {
                bus.joystick.set_pad(1, pad([x, y, x, y], 0));
            }
            let counts = poll_by_dropped_bits(&mut bus);
            for (axis, count) in counts.iter().enumerate() {
                let place = [x, y][axis % 2];
                let expected = 10 + ((place + 1.0) / 2.0 * 440.0) as u32;
                let count = count.unwrap_or_else(|| panic!("{x},{y}: axis {axis} never alone"));
                // Within 1% of the travel of where the stick is.
                assert!(
                    (expected..=expected + 4).contains(&count),
                    "{x},{y}: axis {axis} read {count}, not {expected}"
                );
            }
        }
    }
}

#[test]
fn axes_close_to_each_other_trip_one_at_a_time() {
    // A stick pushed one way leans a little the other way too, which takes
    // that axis past the reads where the other stick's axes rest. It still
    // drops alone, or the game would miss it while the stick is held there.
    for lean in -10..=10 {
        let near = lean as f32 / 220.0;
        for axes in [
            [near, -1.0, 0.0, 0.0],
            [1.0, near, 0.0, 0.0],
            [near, near, 0.0, 0.0],
            [near, 0.0, 0.0, near],
            [0.0, near, near, 0.0],
        ] {
            let mut bus = bus_with(JoystickType::FourAxis);
            bus.joystick.set_pad(0, pad(axes, 0));
            let counts = poll_by_dropped_bits(&mut bus);
            for (axis, count) in counts.iter().enumerate() {
                let expected = 10 + ((axes[axis] + 1.0) / 2.0 * 440.0).round() as u32;
                let count = count.unwrap_or_else(|| panic!("{axes:?}: axis {axis} never alone"));
                // At most 3 reads for the axis, and 3 for those before it.
                assert!(
                    (expected..=expected + 6).contains(&count),
                    "{axes:?}: axis {axis} read {count}, not {expected}"
                );
            }
        }
    }
}

fn pad(axes: [f32; 4], buttons: u16) -> Option<PadState> {
    Some(PadState { axes, buttons })
}

#[test]
fn nothing_is_plugged_in_without_a_gamepad() {
    // The one-shots never trip and no button is down, as a port without a
    // joystick reads: a program finds none (Quake would ask to centre it).
    let mut bus = bus_with(JoystickType::Auto);
    bus.mouse.set_position(320, 100);
    bus.mouse.button_down(0);
    assert_eq!(poll(&mut bus), ([1000; 4], 0xF));
    // Until a controller is.
    bus.joystick.set_pad(1, pad([0.0; 4], 0));
    assert_eq!(poll(&mut bus).0, CENTRED);
}

#[test]
fn the_mouse_drives_stick_a_when_asked() {
    let mut bus = bus_with(JoystickType::Mouse);
    bus.mouse.set_position(0, 0);
    // At the top left, each axis is high for the first 10 reads; stick B
    // isn't there.
    assert_eq!(poll(&mut bus).0, [10, 10, 0, 0]);
    bus.mouse.set_position(639, 199);
    assert_eq!(poll(&mut bus).0, [450, 450, 0, 0]);
    bus.mouse.set_position(320, 100);
    assert_eq!(poll(&mut bus).0, [10 + 440 * 320 / 639, 10 + 440 * 100 / 199, 0, 0]);
    // The buttons are low while pressed: left is button 1, right button 2.
    assert_eq!(poll(&mut bus).1, 0xF);
    bus.mouse.button_down(0);
    assert_eq!(poll(&mut bus).1, 0xE);
    bus.mouse.button_down(1);
    assert_eq!(poll(&mut bus).1, 0xC);
}

/// Set the BIOS video mode `mode`, whose screen the driver's range takes.
fn set_mode(cpu: &mut Cpu, mode: u16) {
    cpu.set_ax(mode);
    rust_dos::interrupts::int10::handle(cpu);
}

/// The driver's screen in the program's mode is the stick's travel:
/// 640x200 in the 320x200 modes and 640x480 in mode 12h, whose lower 280
/// lines pinned the stick (#5677).
#[test]
fn the_mouse_joystick_spans_the_dos_mode() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.set_joystick(JoystickSettings {
        kind: JoystickType::Mouse,
        ..Default::default()
    });
    cpu.bus.set_cycles_per_ms(100_000);
    for (mode, height) in [(0x03, 200), (0x13, 200), (0x0D, 200), (0x10, 350), (0x12, 480)] {
        set_mode(&mut cpu, mode);
        let mut at = |x, y| {
            cpu.bus.mouse.set_position(x, y);
            poll(&mut cpu.bus).0
        };
        assert_eq!(at(0, 0), [10, 10, 0, 0], "mode {mode:X}h");
        assert_eq!(at(639, height - 1), [450, 450, 0, 0], "mode {mode:X}h");
        let y = 10 + 440 * (height as u32 / 2) / (height as u32 - 1);
        assert_eq!(at(320, height / 2), [230, y, 0, 0], "mode {mode:X}h");
    }
    // The BIOS's calls read the same stick.
    cpu.bus.mouse.set_position(639, 0);
    cpu.set_ax(0x8400);
    cpu.set_dx(1);
    int15::handle(&mut cpu);
    assert_eq!((cpu.ax(), cpu.bx()), (450, 10));
}

/// A Hercules card's graphics are set without the BIOS, so the driver
/// keeps the text mode's range of 640x200 on a picture of 720x348. The
/// stick still goes all the way: measured by the picture, it would stop at
/// 401 and 262 reads.
#[test]
fn the_mouse_joystick_reaches_its_ends_in_hercules_graphics() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    let setup = VideoSetup {
        adapter: Adapter::Hercules,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    cpu.bus.set_joystick(JoystickSettings {
        kind: JoystickType::Mouse,
        ..Default::default()
    });
    cpu.bus.set_cycles_per_ms(100_000);
    set_mode(&mut cpu, 0x07);
    // Allow the graphics, program the 6845, then turn them on.
    cpu.bus.io_write(0x3BF, 0x01);
    cpu.bus.io_write(0x3B8, 0x02);
    for (index, &value) in CRTC_GRAPHICS.iter().enumerate() {
        cpu.bus.io_write(0x3B4, index as u8);
        cpu.bus.io_write(0x3B5, value);
    }
    cpu.bus.io_write(0x3B8, 0x0A);
    assert_eq!(cpu.bus.mouse.virtual_screen(&cpu.bus), (720, 348));
    cpu.bus.mouse.set_position(0, 0);
    assert_eq!(poll(&mut cpu.bus).0, [10, 10, 0, 0]);
    cpu.bus.mouse.set_position(719, 347);
    assert_eq!(poll(&mut cpu.bus).0, [450, 450, 0, 0]);
}

#[test]
fn one_pad_is_four_axes_and_four_buttons() {
    let mut bus = bus_with(JoystickType::Auto);
    bus.joystick.set_pad(0, pad([-1.0, 0.0, 1.0, 0.5], PAD_A | PAD_Y));
    let (counts, buttons) = poll(&mut bus);
    assert_eq!(counts, [10, 230 + 1, 450 + 2, 10 + 330 + 3]);
    // A is button 1 (bit 4), Y button 4 (bit 7).
    assert_eq!(buttons, 0b0110);
    // The D-pad moves the left stick while it rests.
    bus.joystick.set_pad(0, pad([0.0; 4], PAD_UP | PAD_RIGHT | PAD_X));
    let (counts, buttons) = poll(&mut bus);
    assert_eq!(counts, [450, 10 + 1, 230 + 2, 230 + 3]);
    assert_eq!(buttons, 0b1011);
}

#[test]
fn two_pads_are_two_joysticks() {
    let mut bus = bus_with(JoystickType::Auto);
    bus.joystick.set_pad(0, pad([1.0, 1.0, -1.0, -1.0], PAD_B));
    bus.joystick.set_pad(1, pad([-1.0, -1.0, 1.0, 1.0], PAD_A | PAD_B));
    let (counts, buttons) = poll(&mut bus);
    // Each pad's left stick; the right sticks are left out.
    assert_eq!(counts, [450, 450 + 1, 10 + 2, 10 + 3]);
    // Pad 1's B is button 2; pad 2's A and B are buttons 3 and 4.
    assert_eq!(buttons, 0b0001);

    // 2axis with one pad: stick B is there, and centred.
    let mut bus = bus_with(JoystickType::TwoAxis);
    bus.joystick.set_pad(0, pad([1.0, 1.0, 0.0, 0.0], 0));
    assert_eq!(poll(&mut bus).0, [450, 450 + 1, 230 + 2, 230 + 3]);
}

#[test]
fn the_deadzone_centres_small_deflections() {
    let mut bus = bus_with(JoystickType::FourAxis);
    bus.set_joystick(JoystickSettings {
        kind: JoystickType::FourAxis,
        deadzone: 10,
        ..Default::default()
    });
    bus.joystick.set_pad(0, pad([0.08, -0.05, 0.3, 0.0], 0));
    let (counts, _) = poll(&mut bus);
    assert_eq!(counts[..2], CENTRED[..2]);
    assert!(counts[2] > 230 && counts[2] < 300, "{:?}", counts);
    bus.set_joystick(JoystickSettings {
        kind: JoystickType::FourAxis,
        deadzone: 40,
        ..Default::default()
    });
    assert_eq!(poll(&mut bus).0, CENTRED);
    // Without a controller, 4axis still has its sticks, centred.
    bus.joystick.set_pad(0, None);
    assert_eq!(poll(&mut bus).0, CENTRED);
}

#[test]
fn no_game_port_reads_ff_and_clears_equipment_bit_12() {
    let mut bus = bus_with(JoystickType::Auto);
    assert_eq!(bus.read_16(0x0410) & 0x1000, 0x1000);
    bus.set_joystick(JoystickSettings {
        kind: JoystickType::None,
        deadzone: 10,
        ..Default::default()
    });
    assert_eq!(bus.read_16(0x0410) & 0x1000, 0);
    bus.io_write(0x201, 0);
    assert_eq!(bus.io_read(0x201), 0xFF);
    assert_eq!(bus.io_read(0x201), 0xFF);
}

#[test]
fn int15_84_reads_switches_and_axes() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.set_joystick(JoystickSettings {
        kind: JoystickType::Auto,
        deadzone: 0,
        ..Default::default()
    });
    cpu.bus.joystick.set_pad(0, pad([1.0, -1.0, 0.0, 0.0], PAD_B));
    cpu.set_reg8(Register::AH, 0x84);
    cpu.set_dx(0);
    int15::handle(&mut cpu);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.get_al() & 0xF0, 0xD0, "button 2 pressed");
    cpu.set_reg8(Register::AH, 0x84);
    cpu.set_dx(1);
    int15::handle(&mut cpu);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (450, 10, 230, 230));

    cpu.bus.set_joystick(JoystickSettings {
        kind: JoystickType::None,
        deadzone: 10,
        ..Default::default()
    });
    cpu.set_reg8(Register::AH, 0x84);
    cpu.set_dx(1);
    int15::handle(&mut cpu);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
}
