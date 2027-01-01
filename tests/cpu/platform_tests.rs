//! The AT platform: memory above 1 MB and the A20 gate, the cascaded PICs,
//! the 8042 keyboard controller, CMOS, CPU reset, and INT 15h.

use iced_x86::Register;
use rust_dos::bus::Bus;
use rust_dos::cpu::{Cpu, CpuFlags, CpuState};
use rust_dos::interrupts::int15;
use std::path::PathBuf;

use crate::testrunners;
use testrunners::run_cpu_code;

fn cpu() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_ss(0);
    cpu.set_sp(0x8000);
    cpu
}

#[test]
fn a20_gate_decides_whether_addresses_wrap_at_1mb() {
    let mut cpu = cpu();
    cpu.bus.write_8(0x0000_0010, 0x11);
    cpu.bus.write_8(0x0010_0010, 0x22);
    cpu.set_es(0xFFFF);
    cpu.set_bx(0x0020);
    // 26 8A 07 -> MOV AL, ES:[BX] (FFFF:0020 = 10_0010h)
    let code = [0x26, 0x8A, 0x07];

    cpu.bus.set_a20(false);
    run_cpu_code(&mut cpu, &code);
    assert_eq!(cpu.get_al(), 0x11, "A20 off: wraps to 0000:0010");

    cpu.set_ip(0x100);
    cpu.bus.set_a20(true);
    run_cpu_code(&mut cpu, &code);
    assert_eq!(cpu.get_al(), 0x22, "A20 on: the HMA");
}

#[test]
fn a20_through_port_92h_and_the_keyboard_controller() {
    let mut bus = Bus::new(PathBuf::from("."));
    bus.io_write(0x92, 0x02);
    assert!(bus.a20());
    assert_eq!(bus.io_read(0x92) & 0x02, 0x02);
    bus.io_write(0x92, 0x00);
    assert!(!bus.a20());

    // 8042: D1h writes the output port; bit 1 is A20, bit 0 must stay set.
    bus.io_write(0x64, 0xD1);
    bus.io_write(0x60, 0xDF);
    assert!(bus.a20());
    assert!(!bus.reset_requested);
    // D0h reads it back.
    bus.io_write(0x64, 0xD0);
    assert_eq!(bus.io_read(0x60), 0xDF);
    bus.io_write(0x64, 0xDD);
    assert!(!bus.a20());
}

#[test]
fn memory_above_1mb_and_past_the_end_of_ram() {
    let mut bus = Bus::with_memory(PathBuf::from("."), 4);
    bus.write_32(0x0030_0000, 0xDEAD_BEEF);
    assert_eq!(bus.read_32(0x0030_0000), 0xDEAD_BEEF);
    // Nothing past the end of RAM: reads float high, writes vanish.
    bus.write_8(0x0040_0000, 0x12);
    assert_eq!(bus.read_8(0x0040_0000), 0xFF);
    // The top of the address space mirrors the BIOS ROM.
    assert_eq!(bus.read_8(0xFFFF_FFFE), 0xFC, "model byte");
}

#[test]
fn vectors_past_the_bios_ones_start_null_as_on_an_at() {
    // An AT BIOS sets up INT 00h-77h and leaves the rest zero. SBFMDRV
    // installs on the first null vector from INT 80h up, and exits with
    // "No interrupt vector available" when there is none.
    let cpu = cpu();
    let vector = |v: usize| cpu.bus.read_32(v * 4);
    let free = (0x80..=0xFF).find(|&v| vector(v) == 0);
    assert_eq!(free, Some(0x80), "INT 80h is free for SBFMDRV");
    for v in 0x78..=0xFF {
        let hle = rust_dos::bios::HLE_VECTORS.contains(&(v as u8));
        assert_eq!(vector(v) == 0, !hle, "INT {v:02X}h");
    }
    for v in 0x70..=0x77 {
        assert_ne!(vector(v), 0, "IRQ {} has a handler", v - 0x68);
    }
}

#[test]
fn pic_initialization_sets_the_vector_base() {
    let mut bus = Bus::new(PathBuf::from("."));
    // Remap the master to 20h, as some protected-mode programs do.
    bus.io_write(0x20, 0x11); // ICW1: ICW4 follows, cascade
    bus.io_write(0x21, 0x20); // ICW2: vector base
    bus.io_write(0x21, 0x04); // ICW3: slave on IRQ 2
    bus.io_write(0x21, 0x01); // ICW4: 8086 mode
    assert_eq!(bus.io_read(0x21), 0x00, "initialization clears the mask");
    bus.pic.raise(0);
    assert_eq!(bus.pic_pending_irq(), Some(0));
    assert_eq!(bus.pic_acknowledge(0), 0x20);
}

#[test]
fn slave_pic_delivers_through_the_cascade() {
    let mut bus = Bus::new(PathBuf::from("."));
    bus.io_write(0xA1, 0x00); // unmask the slave
    bus.pic.raise(10);
    assert_eq!(bus.pic_pending_irq(), Some(10));
    assert_eq!(bus.pic_acknowledge(10), 0x72);
    // In service on both chips until both get an EOI.
    bus.io_write(0x20, 0x0B);
    bus.io_write(0xA0, 0x0B);
    assert_eq!(bus.io_read(0x20), 0x04);
    assert_eq!(bus.io_read(0xA0), 0x04);
    bus.pic.raise(10);
    assert_eq!(bus.pic_pending_irq(), None);
    bus.io_write(0xA0, 0x20);
    bus.io_write(0x20, 0x20);
    assert_eq!(bus.pic_pending_irq(), Some(10));
}

#[test]
fn keyboard_controller_queues_every_scan_code_byte() {
    let mut bus = Bus::new(PathBuf::from("."));
    // Right arrow pressed and released: E0 4D, E0 CD.
    rust_dos::keyboard::deliver_key_down(&mut bus, 0x4D00, true);
    rust_dos::keyboard::deliver_key_up(&mut bus, 0x4D, true);

    let mut bytes = Vec::new();
    while bus.io_read(0x64) & 0x01 != 0 {
        // One IRQ 1 per byte.
        assert_eq!(bus.pic_pending_irq(), Some(1));
        bus.pic_acknowledge(1);
        bytes.push(bus.io_read(0x60));
        // Read again, as a handler chaining to the BIOS's has it read: the
        // same byte, the next one not in yet.
        assert_eq!(bus.io_read(0x60), *bytes.last().unwrap());
        assert_eq!(bus.io_read(0x64) & 0x01, 0);
        bus.io_write(0x20, 0x20);
        // The keyboard sends the next byte.
        bus.kbc.release();
        bus.sync_keyboard_irq();
    }
    assert_eq!(bytes, [0xE0, 0x4D, 0xE0, 0xCD]);
    assert_eq!(bus.pic_pending_irq(), None);
}

#[test]
fn keys_the_bios_never_handled_go_when_the_shell_takes_over() {
    use rust_dos::keyboard::{bios_saw_keys, drop_unseen_keys, key_event};
    let mut bus = Bus::new(PathBuf::from("."));
    // A typed while the BIOS's INT 09h runs: typed ahead for the prompt.
    key_event(&mut bus, 0x1E, false, true, None);
    key_event(&mut bus, 0x1E, false, false, None);
    bios_saw_keys(&mut bus);
    // S typed into a program that reads the keyboard itself.
    key_event(&mut bus, 0x1F, false, true, None);
    key_event(&mut bus, 0x1F, false, false, None);
    assert_eq!(bus.keyboard_buffer.len(), 2);
    drop_unseen_keys(&mut bus);
    assert_eq!(bus.keyboard_buffer.iter().copied().collect::<Vec<_>>(), [0x1E61]);
}

/// A state keeps which queued keys the BIOS never saw: loaded in another
/// run, the keys typed into a program that reads the keyboard itself still
/// go when the program ends, the ones typed ahead stay, and the BIOS's
/// keyboard interrupt still moves each make code's keystroke into its
/// buffer. A state saved before the KEYQ section has its queued keys all
/// typed ahead, whatever the machine loading it had queued.
#[test]
fn a_state_keeps_the_keys_the_bios_never_handled() {
    use rust_dos::keyboard::{BiosBuffer, bios_saw_keys, bios_took_scan, drop_unseen_keys, key_event};
    use rust_dos::savestate::machine;
    let queue = |cpu: &Cpu| cpu.bus.keyboard_buffer.iter().copied().collect::<Vec<_>>();
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    key_event(&mut cpu.bus, 0x1E, false, false, None);
    bios_saw_keys(&mut cpu.bus);
    key_event(&mut cpu.bus, 0x1F, false, true, None);
    key_event(&mut cpu.bus, 0x1F, false, false, None);
    let (state, parts) = machine::save_parts(&cpu);

    let mut loaded = Cpu::new(PathBuf::from("."));
    machine::load(&mut loaded, &state).unwrap();
    assert_eq!(queue(&loaded), [0x1E61, 0x1F73]);
    drop_unseen_keys(&mut loaded.bus);
    assert_eq!(queue(&loaded), [0x1E61]);

    // A's make code reaches the BIOS's INT 09h: A goes into its buffer.
    let mut loaded = Cpu::new(PathBuf::from("."));
    machine::load(&mut loaded, &state).unwrap();
    bios_took_scan(&mut loaded.bus, 0x1E);
    assert_eq!(BiosBuffer::keys(&mut loaded.bus), [0x1E61]);
    assert_eq!(queue(&loaded), [0x1F73]);

    // The same state without its KEYQ section, loaded into a machine that
    // has D typed into a program that reads the keyboard itself.
    let keyq = parts.iter().find(|(name, _)| name == "KEYQ").expect("the section").1.clone();
    let mut old = state[..keyq.start].to_vec();
    old.extend_from_slice(&state[keyq.end..]);
    let mut loaded = Cpu::new(PathBuf::from("."));
    key_event(&mut loaded.bus, 0x20, false, true, None);
    key_event(&mut loaded.bus, 0x20, false, false, None);
    machine::load(&mut loaded, &old).unwrap();
    bios_took_scan(&mut loaded.bus, 0x1E);
    assert!(BiosBuffer::keys(&mut loaded.bus).is_empty());
    drop_unseen_keys(&mut loaded.bus);
    assert_eq!(queue(&loaded), [0x1E61, 0x1F73]);
}

/// IRQ 1 for the key's make code goes to a handler: the PIC puts it in
/// service, the handler reads the make code from port 60h, does `then`
/// (hands it to the BIOS, or nothing) and sends EOI.
fn keyboard_irq_handled(cpu: &mut Cpu, then: impl FnOnce(&mut Cpu)) {
    assert_eq!(cpu.bus.pic.pending(), Some(1));
    cpu.bus.pic.acknowledge(1);
    cpu.bus.io_read(0x60);
    then(cpu);
    cpu.bus.io_write(0x20, 0x20);
    cpu.bus.kbc.release();
    cpu.bus.sync_keyboard_irq();
}

/// INT 16h AH=01h: the keystroke waiting, if there is one.
fn int16_peek(cpu: &mut Cpu) -> Option<u16> {
    cpu.set_ax(0x0100);
    rust_dos::interrupts::int16::handle(cpu);
    (!cpu.get_cpu_flag(CpuFlags::ZF)).then(|| cpu.ax())
}

/// A program whose own INT 09h handler reads the make code and returns
/// without chaining to the BIOS's leaves no keystroke behind: on a PC only
/// the BIOS's handler makes keystrokes. The installer of Druid: Daemons of
/// the Mind takes the path's Enter that way, then starts SETSOUND, whose
/// INT 16h must find no key, or it takes the music card's first entry
/// (#2623).
#[test]
fn a_key_a_program_s_own_keyboard_handler_took_types_nothing() {
    use rust_dos::keyboard::{BiosBuffer, bios_took_scan, key_event};
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1C, false, true, None);
    keyboard_irq_handled(&mut cpu, |_| {});
    key_event(&mut cpu.bus, 0x1C, false, false, None);
    keyboard_irq_handled(&mut cpu, |_| {});

    // A state saved then knows the make code was read and not handled.
    let (state, _) = rust_dos::savestate::machine::save_parts(&cpu);
    let mut loaded = Cpu::new(PathBuf::from("."));
    rust_dos::savestate::machine::load(&mut loaded, &state).unwrap();
    assert_eq!(int16_peek(&mut loaded), None, "Enter never reached the BIOS");
    assert_eq!(int16_peek(&mut cpu), None, "Enter never reached the BIOS");

    // The next key goes through the BIOS's handler: its own keystroke goes
    // into the BIOS's buffer, not Enter's.
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    keyboard_irq_handled(&mut cpu, |cpu| bios_took_scan(&mut cpu.bus, 0x1E));
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x1E61]);
    assert_eq!(int16_peek(&mut cpu), Some(0x1E61));
}

/// A key whose make code a handler read but hasn't passed on yet, while
/// IRQ 1 is still in service, is still on its way to the BIOS: a timer's
/// handler that looks at INT 16h then doesn't lose it.
#[test]
fn a_key_on_its_way_to_the_bios_stays() {
    use rust_dos::keyboard::{BiosBuffer, bios_took_scan, key_event};
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    keyboard_irq_handled(&mut cpu, |cpu| {
        assert_eq!(int16_peek(cpu), None, "the BIOS hasn't made the keystroke yet");
        bios_took_scan(&mut cpu.bus, 0x1E);
    });
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x1E61]);
    assert_eq!(int16_peek(&mut cpu), Some(0x1E61));
}

/// A keystroke with no make code (a character typed as Alt and the keypad
/// type it), queued while a key's make code waits, stays when a program's
/// own handler takes that make code: the taken key's keystroke goes.
#[test]
fn a_keystroke_with_no_make_code_stays_when_a_key_before_it_is_taken() {
    use rust_dos::keyboard::{key_event, queue_keystroke};
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1C, false, true, None);
    assert!(queue_keystroke(&mut cpu.bus, 0x0082));
    keyboard_irq_handled(&mut cpu, |_| {});
    key_event(&mut cpu.bus, 0x1C, false, false, None);
    keyboard_irq_handled(&mut cpu, |_| {});
    assert_eq!(int16_peek(&mut cpu), Some(0x0082), "Enter never reached the BIOS");
}

#[test]
fn keyboard_acknowledges_commands() {
    let mut bus = Bus::new(PathBuf::from("."));
    bus.io_write(0x60, 0xED); // set LEDs
    assert_eq!(bus.io_read(0x60), 0xFA);
    bus.io_write(0x60, 0x02);
    assert_eq!(bus.io_read(0x60), 0xFA);
    bus.io_write(0x64, 0xAA); // controller self test
    assert_eq!(bus.io_read(0x60), 0x55);
}

#[test]
fn the_keyboard_id_is_translated_while_the_controller_translates() {
    let mut cpu = cpu();
    let identify = |cpu: &mut Cpu| {
        cpu.bus.io_write(0x60, 0xF2);
        let mut bytes = Vec::new();
        while cpu.bus.io_read(0x64) & 0x01 != 0 {
            bytes.push(cpu.bus.io_read(0x60));
            // The keyboard's next byte, without waiting for it.
            cpu.bus.kbc.release();
        }
        cpu.set_ax(0x0A00);
        rust_dos::interrupts::int16::handle(cpu);
        (bytes, cpu.bx())
    };
    // An MF2 keyboard answers ABh 83h, and the 8042 turns the 83h into
    // 41h while it translates, as it does by default.
    assert_eq!(identify(&mut cpu), (vec![0xFA, 0xAB, 0x41], 0x41AB));
    cpu.bus.io_write(0x64, 0x60);
    cpu.bus.io_write(0x60, 0x01);
    assert_eq!(identify(&mut cpu), (vec![0xFA, 0xAB, 0x83], 0x83AB));
}

#[test]
fn cmos_reports_memory_and_keeps_the_shutdown_byte() {
    let mut bus = Bus::with_memory(PathBuf::from("."), 8);
    let read = |bus: &mut Bus, index: u8| {
        bus.io_write(0x70, index);
        bus.io_read(0x71)
    };
    let ext_kb = read(&mut bus, 0x17) as u16 | (read(&mut bus, 0x18) as u16) << 8;
    assert_eq!(ext_kb, 7 * 1024);
    assert_eq!(read(&mut bus, 0x15), 0x80, "640 KB base memory");
    bus.io_write(0x70, 0x0F);
    bus.io_write(0x71, 0x0A);
    assert_eq!(read(&mut bus, 0x0F), 0x0A);
    // The clock ticks in BCD.
    assert!(read(&mut bus, 0x00) & 0x0F <= 9);
}

#[test]
fn reset_with_shutdown_code_0ah_resumes_through_40_67() {
    let mut cpu = cpu();
    cpu.bus.io_write(0x70, 0x0F);
    cpu.bus.io_write(0x71, 0x0A);
    cpu.bus.write_16(0x0467, 0x0200);
    cpu.bus.write_16(0x0469, 0x3000);
    // B0 FE -> MOV AL, FEh ; E6 64 -> OUT 64h, AL (pulse the reset line)
    run_cpu_code(&mut cpu, &[0xB0, 0xFE, 0xE6, 0x64]);
    assert_eq!((cpu.cs(), cpu.ip()), (0xF000, 0xFFF0), "reset vector");
    cpu.step(); // the BIOS reset entry
    assert_eq!((cpu.cs(), cpu.ip()), (0x3000, 0x0200));
    assert_eq!(cpu.state, CpuState::Running);
}

#[test]
fn reset_without_shutdown_code_ends_the_program() {
    let mut cpu = cpu();
    // B0 01 -> MOV AL, 1 ; E6 92 -> OUT 92h, AL (fast reset)
    run_cpu_code(&mut cpu, &[0xB0, 0x01, 0xE6, 0x92]);
    cpu.step();
    assert_eq!(cpu.state, CpuState::RebootShell);
}

#[test]
fn bios_timer_calls_int_1ch() {
    let mut cpu = cpu();
    // An INT 1Ch hook that counts in 0000:0600.
    // FF 06 00 06 -> INC WORD [0600] ; CF -> IRET
    cpu.bus.load_bytes(0x0700, &[0xFF, 0x06, 0x00, 0x06, 0xCF]);
    cpu.bus.write_16(0x1C * 4, 0x0700);
    cpu.bus.write_16(0x1C * 4 + 2, 0x0000);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    cpu.bus.load_bytes(0x100, &[0xEB, 0xFE]); // JMP $
    // A count whose low word carries into the high one.
    cpu.bus.write_32(0x046C, 0x0001_FFFF);
    cpu.bus.pic.raise(0);
    for _ in 0..20 {
        cpu.step();
    }
    assert_eq!(cpu.bus.read_16(0x0600), 1);
    assert_eq!(cpu.bus.read_32(0x046C), 0x0002_0000, "BIOS tick count");
    assert_eq!(cpu.bus.pic.master.isr, 0, "EOI sent");
    assert_eq!(cpu.ip(), 0x100, "back in the program");
}

#[test]
fn int_15h_a20_and_memory_functions() {
    let mut cpu = cpu();
    cpu.set_ax(0x2401);
    int15::handle(&mut cpu);
    assert!(cpu.bus.a20() && !cpu.get_cpu_flag(CpuFlags::CF));
    cpu.set_ax(0x2402);
    int15::handle(&mut cpu);
    assert_eq!(cpu.get_al(), 1);

    // The XMS driver owns extended memory: none left for INT 15h users.
    cpu.set_reg8(Register::AH, 0x88);
    int15::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0);

    cpu.set_ax(0xE801);
    int15::handle(&mut cpu);
    assert_eq!((cpu.ax(), cpu.bx()), (15 * 1024, 0));

    // Unknown functions fail the way a BIOS does.
    cpu.set_ax(0xBFDE);
    int15::handle(&mut cpu);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.get_ah(), 0x86);
}

#[test]
fn int_15h_block_move_copies_to_extended_memory() {
    let mut cpu = cpu();
    cpu.bus.load_bytes(0x5000, b"hello, extended memory!!");
    // GDT at 0000:4000: source descriptor at +10h, destination at +18h.
    let gdt = 0x4000;
    let desc = |base: u32| {
        [0xFF, 0xFF, base as u8, (base >> 8) as u8, (base >> 16) as u8, 0x93, 0x00, (base >> 24) as u8]
    };
    cpu.bus.load_bytes(gdt + 0x10, &desc(0x5000));
    cpu.bus.load_bytes(gdt + 0x18, &desc(0x20_0000));
    cpu.set_es(0);
    cpu.set_si(gdt as u16);
    cpu.set_cx(12);
    cpu.set_reg8(Register::AH, 0x87);
    int15::handle(&mut cpu);
    let copied: Vec<u8> = (0..24).map(|i| cpu.bus.read_8(0x20_0000 + i)).collect();
    assert_eq!(&copied, b"hello, extended memory!!");
}

#[test]
fn repeated_presses_of_the_same_key_fill_all_15_slots() {
    let mut cpu = cpu();
    for _ in 0..100 {
        rust_dos::keyboard::deliver_key_down(&mut cpu.bus, 0x1E61, false);
    }
    for i in 1..=15 {
        assert_eq!(read_key(&mut cpu), Some(0x1E61), "press {i}");
    }
    assert_eq!(read_key(&mut cpu), None);
}

#[test]
fn a_full_keyboard_buffer_keeps_the_first_15_keys_and_reuses_a_freed_slot() {
    use rust_dos::keyboard::deliver_key_down;

    let mut cpu = cpu();
    // A game leaves 100 keys unread. Only the first 15 should fit.
    let first = [
        0x1071, 0x1177, 0x1265, 0x1372, 0x1474, 0x1579, 0x1675, 0x1769, 0x186F, 0x1970, 0x1E61,
        0x1F73, 0x2064, 0x2166, 0x2267,
    ];
    for key in first {
        deliver_key_down(&mut cpu.bus, key, false);
    }
    for _ in 0..85 {
        deliver_key_down(&mut cpu.bus, 0x2D78, false); // x
    }
    assert_eq!(read_key(&mut cpu), Some(first[0]));
    deliver_key_down(&mut cpu.bus, 0x1C0D, false); // Enter
    for (i, &key) in first.iter().enumerate().skip(1) {
        assert_eq!(read_key(&mut cpu), Some(key), "key {i}");
    }
    assert_eq!(read_key(&mut cpu), Some(0x1C0D));
    assert_eq!(read_key(&mut cpu), None);
}

/// A program that took a key's byte in a form the BIOS doesn't know (its
/// keyboard controller doesn't translate the scan codes, so the A key
/// sends 1Ch) leaves nothing of that key behind: the next key comes with
/// its own IRQ 1, and INT 16h has it then.
#[test]
fn a_key_taken_untranslated_leaves_the_next_key_as_it_is() {
    use rust_dos::keyboard::{deliver_key_down, key_event};
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    cpu.bus.pic.acknowledge(1);
    // What the program reads differs from the make code noted for the key.
    cpu.bus.kbc.read_data();
    cpu.bus.io_write(0x20, 0x20);
    assert_eq!(int16_peek(&mut cpu), None, "the program took A");
    cpu.bus.kbc.release();
    cpu.bus.sync_keyboard_irq();
    deliver_key_down(&mut cpu.bus, 0x3062, false);
    assert_eq!(read_key(&mut cpu), Some(0x3062));
    assert_eq!(read_key(&mut cpu), None);
}

/// A make code without a noted key (one past the 32 that are kept, or the
/// web front end's Caps Lock) doesn't let the key that waits behind it
/// through before that key's own IRQ 1.
#[test]
fn a_make_code_nobody_noted_leaves_the_key_behind_it_waiting() {
    use rust_dos::keyboard::{bios_took_scan, key_event};
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    bios_took_scan(&mut cpu.bus, 0x3A);
    assert_eq!(int16_peek(&mut cpu), None, "A's IRQ 1 hasn't come");
    bios_took_scan(&mut cpu.bus, 0x1E);
    assert_eq!(read_key(&mut cpu), Some(0x1E61));
}

/// A program that ends, or that the front end closes, with the keyboard
/// (command ADh) or its interrupt (bit 0 of the command byte) off at the
/// keyboard controller leaves the prompt a keyboard that types: INT 16h
/// has a key only once its IRQ 1 came.
#[test]
fn the_prompt_gets_keys_after_a_program_turned_the_keyboard_off() {
    use rust_dos::keyboard::deliver_key_down;
    let writes: [&[(u16, u8)]; 2] = [&[(0x64, 0xAD)], &[(0x64, 0x60), (0x60, 0x44)]];
    for writes in writes {
        let mut cpu = cpu();
        cpu.load_shell();
        for &(port, value) in writes {
            cpu.bus.io_write(port, value);
        }
        cpu.load_shell();
        deliver_key_down(&mut cpu.bus, 0x1E61, false);
        assert_eq!(read_key(&mut cpu), Some(0x1E61), "after {writes:02X?}");
    }
}

/// A state saved while the keyboard was still sending a key's make code
/// (the CPU read the byte before it less than 0.3 ms ago) has the key's
/// IRQ 1 come once it is loaded, so INT 16h gets the key.
#[test]
fn a_key_on_its_way_to_the_controller_comes_after_a_state_loads() {
    use rust_dos::keyboard::{bios_took_scan, key_event};
    use rust_dos::savestate::machine;
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x2A, false, true, None); // left Shift
    key_event(&mut cpu.bus, 0x1E, false, true, None); // A
    cpu.bus.pic.acknowledge(1);
    assert_eq!(cpu.bus.io_read(0x60), 0x2A);
    bios_took_scan(&mut cpu.bus, 0x2A);
    cpu.bus.io_write(0x20, 0x20);
    assert_eq!(cpu.bus.pic.pending(), None, "A's make code is on its way");

    let (state, _) = machine::save_parts(&cpu);
    let mut loaded = Cpu::new(PathBuf::from("."));
    machine::load(&mut loaded, &state).unwrap();
    assert_eq!(read_key(&mut loaded), Some(0x1E41));
}

/// The BIOS's keyboard interrupt takes every byte the keyboard controller
/// has, as at a program that leaves INT 09h to it: the scan codes.
fn bios_takes_the_keys(cpu: &mut Cpu) -> Vec<u8> {
    let mut codes = Vec::new();
    while cpu.bus.pic.pending() == Some(1) {
        cpu.bus.pic.acknowledge(1);
        let code = cpu.bus.io_read(0x60);
        rust_dos::keyboard::bios_took_scan(&mut cpu.bus, code);
        cpu.bus.io_write(0x20, 0x20);
        cpu.bus.kbc.release();
        cpu.bus.sync_keyboard_irq();
        codes.push(code);
    }
    codes
}

/// Check for a key before reading so an empty buffer never blocks.
/// The enhanced calls keep the scan and character bytes intact.
fn read_key(cpu: &mut Cpu) -> Option<u16> {
    bios_takes_the_keys(cpu);
    cpu.set_ax(0x1100);
    rust_dos::interrupts::int16::handle(cpu);
    if cpu.get_cpu_flag(CpuFlags::ZF) {
        return None;
    }
    cpu.set_ax(0x1000);
    rust_dos::interrupts::int16::handle(cpu);
    Some(cpu.ax())
}

#[test]
fn bios_translates_shift_ctrl_and_alt_combinations() {
    use rust_dos::keyboard::{bios_keystroke, deliver_key_down};
    const SHIFT: u8 = 0x02;
    const CTRL: u8 = 0x04;
    const ALT: u8 = 0x08;
    for (scan, ascii, flags, keystroke) in [
        (0x2D, b'x', 0, 0x2D78),
        (0x2D, b'x', ALT, 0x2D00),
        (0x2E, b'c', CTRL, 0x2E03),
        (0x3F, 0, ALT, 0x6C00),  // Alt+F5
        (0x43, 0, CTRL, 0x6600), // Ctrl+F9
        (0x3B, 0, SHIFT, 0x5400),
        (0x58, 0, CTRL, 0x8A00), // Ctrl+F12
        (0x57, 0, 0, 0x8500),    // F11
        (0x58, 0, SHIFT, 0x8800),
        (0x57, 0, ALT, 0x8B00),
        (0x02, b'1', ALT, 0x7800),
        (0x4B, 0, CTRL, 0x7300),
        (0x0F, 0x09, SHIFT, 0x0F00),
        (0x1C, 0x0D, CTRL, 0x1C0A),
    ] {
        assert_eq!(bios_keystroke(scan, ascii, flags), keystroke, "{scan:02X} {flags:02X}");
    }

    // Delivered keys follow the shift state at 40:17h.
    let mut cpu = cpu();
    cpu.bus.write_8(0x0417, ALT);
    deliver_key_down(&mut cpu.bus, 0x3F00, false);
    assert_eq!(read_key(&mut cpu), Some(0x6C00));
    assert_eq!(
        cpu.bus.kbc.read_data(),
        0x3F,
        "the controller gets the plain make code"
    );
}

#[test]
fn a_key_byte_still_unread_when_a_program_ends_keeps_its_irq() {
    use rust_dos::keyboard::deliver_key_down;
    // A program ends with interrupts off after taking Enter from the BIOS
    // queue, before IRQ 1 for its make code came (ShadowCaster's SETUP).
    let mut cpu = cpu();
    cpu.load_shell();
    deliver_key_down(&mut cpu.bus, 0x1C0D, false);
    assert_eq!(cpu.bus.pic.pending(), Some(1));
    cpu.load_shell();
    // The shell puts the PIC back as the BIOS left it, and the byte the
    // controller holds still asks for IRQ 1, which the BIOS takes at the
    // prompt; without it no later byte would come.
    assert_eq!(cpu.bus.pic.master.imr, 0);
    assert_eq!(cpu.bus.pic.pending(), Some(1));
    assert_eq!(cpu.bus.kbc.read_data(), 0x1C);
    cpu.bus.kbc.release();
    deliver_key_down(&mut cpu.bus, 0x1E61, false);
    assert_eq!(cpu.bus.kbc.read_data(), 0x1E, "the next key reaches port 60h");

    // With nothing in the controller, nothing is requested.
    cpu.load_shell();
    assert_eq!(cpu.bus.pic.pending(), None);
}

#[test]
fn a_mouse_byte_still_unread_when_a_program_ends_lets_the_keys_through() {
    use rust_dos::keyboard::deliver_key_down;
    // A program that read the PS/2 mouse itself ends with a packet in the
    // controller and a key behind it. The shell resets the mouse and masks
    // IRQ 12, so nothing would read the mouse's byte, which keeps the
    // key's out of the output buffer.
    let mut cpu = cpu();
    cpu.load_shell();
    cpu.bus.kbc.push_aux(&[0x08, 0x01, 0x02]);
    cpu.bus.sync_keyboard_irq();
    deliver_key_down(&mut cpu.bus, 0x1C0D, false);
    cpu.load_shell();
    assert!(cpu.bus.kbc.aux_idle(), "the mouse's bytes are gone");
    assert_eq!(cpu.bus.pic.pending(), Some(1));
    assert_eq!(cpu.bus.kbc.read_data(), 0x1C, "the key's make code is at port 60h");
}

#[test]
fn f11_and_f12_send_their_make_codes_and_only_the_enhanced_reads_return_them() {
    use rust_dos::keyboard::{apply_key, lookup};
    let mut cpu = cpu();
    let f12 = lookup("f12").unwrap();
    apply_key(&mut cpu.bus, f12, 0, true);
    apply_key(&mut cpu.bus, f12, 0, false);
    apply_key(&mut cpu.bus, lookup("a").unwrap(), b'a', true);
    assert_eq!(bios_takes_the_keys(&mut cpu), [0x58, 0xD8, 0x1E], "F12's codes, then A's");

    // INT 16h AH=11h and 10h see F12 first...
    cpu.set_ax(0x1100);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x8600);
    // ...AH=01h and 00h skip it, as an AT BIOS does.
    cpu.set_ax(0x0100);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x1E61);
    cpu.set_ax(0x0000);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x1E61);
    assert!(cpu.bus.keyboard_buffer.is_empty());
}

#[test]
fn the_bios_answers_the_keyboard_settings_functions_at_the_dos_prompt() {
    let mut cpu = cpu();
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        log.borrow_mut().push(line.to_string())
    }));

    // AH=03h, AL=05h: set the typematic rate (BL) and delay (BH), as
    // 1830's SOUND.EXE does on its way out. Nothing comes back.
    cpu.set_ax(0x0305);
    cpu.set_bx(0x0000);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!((cpu.ax(), cpu.bx()), (0x0305, 0x0000));
    assert_eq!(cpu.bus.kbc.typematic, 0x00, "250 ms, 30 a second");
    // AH=09h: the functions there are, which the configuration table's
    // feature byte 2 (bit 6) says to ask for.
    cpu.set_ax(0x0900);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(
        cpu.get_al(),
        0x3D,
        "AH=0Ah, AH=10h-12h and AX=0300h, 0305h and 0306h"
    );
    // AH=0Ah: the keyboard's ID, an MF2 keyboard behind the translating
    // controller.
    cpu.set_ax(0x0A00);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.bx(), 0x41AB);

    cpu.bus.log_hook = None;
    let lines = lines.take();
    assert!(
        !lines.iter().any(|l| l.contains("Unhandled INT 16h")),
        "{lines:?}"
    );
}

#[test]
fn the_bios_keeps_left_and_right_ctrl_and_alt_apart() {
    use rust_dos::keyboard::key_event;
    let mut cpu = cpu();
    key_event(&mut cpu.bus, 0x1D, false, true, None); // left Ctrl
    key_event(&mut cpu.bus, 0x38, true, true, None); // right Alt
    assert_eq!(cpu.bus.read_8(0x0417) & 0x0C, 0x0C);
    cpu.set_ax(0x1200);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.get_ah() & 0x0F, 0x09, "left Ctrl and right Alt");
    key_event(&mut cpu.bus, 0x1D, false, false, None);
    key_event(&mut cpu.bus, 0x38, true, false, None);
    assert_eq!(cpu.bus.read_8(0x0417) & 0x0C, 0);
    // Caps Lock toggles once however long it is held.
    let caps = cpu.bus.read_8(0x0417) & 0x40;
    key_event(&mut cpu.bus, 0x3A, false, true, None);
    key_event(&mut cpu.bus, 0x3A, false, true, None);
    key_event(&mut cpu.bus, 0x3A, false, false, None);
    assert_eq!(cpu.bus.read_8(0x0417) & 0x40, caps ^ 0x40);
}

#[test]
fn keys_type_in_the_keyboard_layout() {
    use rust_dos::keyboard::key_event;
    use rust_dos::keylayout::Layout;
    let mut cpu = cpu();
    cpu.bus.kbd.layout = Layout::by_code("gr").unwrap();
    let press = |cpu: &mut Cpu, scan: u8, extended: bool| {
        key_event(&mut cpu.bus, scan, extended, true, None);
        key_event(&mut cpu.bus, scan, extended, false, None);
        read_key(cpu)
    };
    assert_eq!(press(&mut cpu, 0x15, false), Some(0x157A), "Z where the US keyboard has Y");
    // AltGr+Q is @, a plain character.
    key_event(&mut cpu.bus, 0x38, true, true, None);
    assert_eq!(press(&mut cpu, 0x10, false), Some(0x1040));
    // AltGr with a key that has nothing there is Alt.
    assert_eq!(press(&mut cpu, 0x1E, false), Some(0x1E00));
    key_event(&mut cpu.bus, 0x38, true, false, None);
    // Ctrl+Z is ^Z, on the German Z key.
    key_event(&mut cpu.bus, 0x1D, false, true, None);
    assert_eq!(press(&mut cpu, 0x15, false), Some(0x151A));
    key_event(&mut cpu.bus, 0x1D, false, false, None);
    // ´ then e is é; ´ then x is both; ´ then space the accent.
    assert_eq!(press(&mut cpu, 0x0D, false), None, "the dead key waits");
    assert_eq!(press(&mut cpu, 0x12, false), Some(0x1282));
    assert_eq!(press(&mut cpu, 0x0D, false), None);
    assert_eq!(press(&mut cpu, 0x2D, false), Some(0x0027));
    assert_eq!(read_key(&mut cpu), Some(0x2D78));
    // The key that types Z still has the US Y key's make code.
    key_event(&mut cpu.bus, 0x15, false, true, None);
    assert_eq!(bios_takes_the_keys(&mut cpu), [0x15]);
}

#[test]
fn the_system_configuration_table_is_in_the_rom() {
    let mut cpu = cpu();
    cpu.set_ax(0xC000);
    int15::handle(&mut cpu);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    let table = cpu.get_physical_addr(cpu.es(), cpu.bx());
    assert!(rust_dos::bus::Bus::is_rom(table));
    let bytes: Vec<u8> = (0..6).map(|i| cpu.bus.read_8(table + i)).collect();
    assert_eq!(
        bytes,
        [0x08, 0x00, 0xFC, 0x01, 0x00, 0x70],
        "an AT with a clock, two PICs and the keyboard intercept"
    );
}

#[test]
fn the_bios_keyboard_interrupt_puts_the_keystroke_in_its_buffer() {
    // HX's Win32 console chains to the BIOS's INT 09h and looks for the
    // keystroke it made at the tail of the buffer at 40:1Eh.
    use rust_dos::keyboard::{BiosBuffer, key_event};
    let mut cpu = cpu();
    let tail = cpu.bus.read_16(0x041C);
    key_event(&mut cpu.bus, 0x1E, false, true, None);
    assert!(BiosBuffer::keys(&mut cpu.bus).is_empty(), "not before the interrupt");
    // A program's handler reads the scan code, then chains to the BIOS's.
    assert_eq!(cpu.bus.io_read(0x60), 0x1E);
    rust_dos::interrupts::int09::handle(&mut cpu);
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x1E61]);
    assert_eq!(cpu.bus.read_16(0x0400 + tail as usize), 0x1E61);
    assert!(cpu.bus.keyboard_buffer.is_empty());
    // INT 16h reads it from there.
    cpu.set_ax(0x0000);
    rust_dos::interrupts::int16::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x1E61);
    assert!(BiosBuffer::keys(&mut cpu.bus).is_empty());
}

/// Run from CS:IP until a HLT, through the ROM's code and service traps.
fn run_to_hlt(cpu: &mut Cpu) {
    for _ in 0..1000 {
        let at = cpu.get_physical_addr(cpu.cs(), cpu.ip());
        if cpu.bus.read_8(at) == 0xF4 {
            return;
        }
        cpu.step();
    }
    panic!("no HLT reached");
}

/// Press and let go of the key `scan`: the make code goes through the
/// BIOS's keyboard interrupt as IRQ 1 (STI, then CLI and HLT once it ran),
/// and the break code goes by unread, as for a program that doesn't care.
fn press_through_the_bios(cpu: &mut Cpu, scan: u8) {
    use rust_dos::keyboard::key_event;
    key_event(&mut cpu.bus, scan, false, true, None);
    cpu.set_cpu_flag(CpuFlags::IF, false);
    cpu.set_ss(0);
    cpu.set_sp(0x8000);
    cpu.set_ds(0);
    cpu.set_cs(0);
    cpu.set_ip(0x100);
    cpu.bus.load_bytes(0x100, &[0xFB, 0x90, 0xFA, 0xF4]); // STI; NOP; CLI; HLT
    run_to_hlt(cpu);
    cpu.bus.kbc.release();
    key_event(&mut cpu.bus, scan, false, false, None);
    cpu.bus.io_read(0x60);
    cpu.bus.kbc.release();
}

#[test]
fn the_bios_keyboard_interrupt_types_the_key_int_15h_4fh_hands_back() {
    // A key remapper's hook hands back another scan code with CF set: the
    // BIOS goes on with that one, as an AT's does with AL after the call.
    use rust_dos::keyboard::BiosBuffer;
    let mut cpu = cpu();
    // The hook at 0000:0500: AH=4Fh with AL the byte at 0603h changes AL
    // to the byte at 0604h; every key goes on to the BIOS (CF set).
    let hook = [
        0x80, 0xFC, 0x4F, // CMP AH, 4Fh
        0x75, 0x0D, // JNE out
        0x3A, 0x06, 0x03, 0x06, // CMP AL, [0603h]
        0x75, 0x03, // JNE keep
        0xA0, 0x04, 0x06, // MOV AL, [0604h]
        0xF9, // keep: STC
        0xCA, 0x02, 0x00, // RETF 2
        0xCF, // out: IRET
    ];
    cpu.bus.load_bytes(0x500, &hook);
    cpu.bus.write_16(0x15 * 4, 0x0500);
    cpu.bus.write_16(0x15 * 4 + 2, 0x0000);

    // A becomes B: B's keystroke, not the A the host typed.
    cpu.bus.load_bytes(0x603, &[0x1E, 0x30]);
    press_through_the_bios(&mut cpu, 0x1E);
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x3062]);
    assert!(cpu.bus.keyboard_buffer.is_empty(), "A is not typed later");
    // A's make code becomes a break code: no keystroke, and the next key
    // still types its own.
    cpu.bus.load_bytes(0x603, &[0x1E, 0x9E]);
    press_through_the_bios(&mut cpu, 0x1E);
    press_through_the_bios(&mut cpu, 0x1F);
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x3062, 0x1F73]);
    assert!(cpu.bus.keyboard_buffer.is_empty());
}

#[test]
fn the_bios_keyboard_interrupt_hands_each_scan_code_to_int_15h_4fh() {
    // Sink or Swim leaves INT 09h to the BIOS and keeps its table of held
    // keys from INT 15h AH=4Fh, which an AT's BIOS calls with each scan
    // code. Its hook takes the key (CF clear), so no keystroke is kept.
    use rust_dos::keyboard::BiosBuffer;
    let mut cpu = cpu();
    // The hook at 0000:0500: AH=4Fh puts AL at 0600h and counts the call
    // at 0601h, then returns with CF from 0602h.
    let hook = [
        0x80, 0xFC, 0x4F, // CMP AH, 4Fh
        0x75, 0x13, // JNE out
        0xA2, 0x00, 0x06, // MOV [0600h], AL
        0xFE, 0x06, 0x01, 0x06, // INC BYTE [0601h]
        0xF8, // CLC
        0x80, 0x3E, 0x02, 0x06, 0x00, // CMP BYTE [0602h], 0
        0x74, 0x01, // JE keep
        0xF9, // STC
        0xCA, 0x02, 0x00, // keep: RETF 2
        0xCF, // out: IRET
    ];
    cpu.bus.load_bytes(0x500, &hook);
    cpu.bus.write_16(0x15 * 4, 0x0500);
    cpu.bus.write_16(0x15 * 4 + 2, 0x0000);
    let press = |cpu: &mut Cpu, scan: u8, pass_on: bool| {
        cpu.bus.write_8(0x602, pass_on as u8);
        press_through_the_bios(cpu, scan);
    };

    press(&mut cpu, 0x1E, false);
    assert_eq!(cpu.bus.read_8(0x600), 0x1E, "the hook saw A's make code");
    assert_eq!(cpu.bus.read_8(0x601), 1);
    assert!(BiosBuffer::keys(&mut cpu.bus).is_empty(), "the hook took the key");
    assert!(cpu.bus.keyboard_buffer.is_empty(), "nor is it typed later");

    press(&mut cpu, 0x1F, true);
    assert_eq!(cpu.bus.read_8(0x600), 0x1F);
    assert_eq!(cpu.bus.read_8(0x601), 2);
    assert_eq!(BiosBuffer::keys(&mut cpu.bus), [0x1F73], "a key passed on is typed");
}

#[test]
fn the_clock_interrupts_periodically_while_status_c_is_read() {
    let mut bus = Bus::new(PathBuf::from("."));
    let wait_ms = |bus: &mut Bus, ms: u64| {
        let target = bus.clock.icount + ms * bus.clock.cycles_per_ms() as u64;
        while bus.clock.icount < target {
            bus.clock.icount += 10;
            if bus.clock.icount >= bus.clock.deadline {
                bus.service_timers();
            }
        }
    };
    let register = |bus: &mut Bus, index: u8| {
        bus.io_write(0x70, index);
        bus.io_read(0x71)
    };
    // Status B's periodic interrupt at status A's 1024 Hz.
    wait_ms(&mut bus, 2);
    assert_eq!(bus.pic.slave.irr & 1, 0);
    let b = register(&mut bus, 0x0B);
    bus.io_write(0x71, b | 0x40);
    wait_ms(&mut bus, 2);
    assert_eq!(bus.pic.slave.irr & 1, 1, "IRQ 8");
    // Until status C is read, no more come.
    bus.pic.slave.irr &= !1;
    wait_ms(&mut bus, 2);
    assert_eq!(bus.pic.slave.irr & 1, 0);
    assert_eq!(register(&mut bus, 0x0C), 0xC0);
    wait_ms(&mut bus, 2);
    assert_eq!(bus.pic.slave.irr & 1, 1);
    // Turned off, it stops.
    register(&mut bus, 0x0C);
    bus.pic.slave.irr &= !1;
    bus.io_write(0x70, 0x0B);
    bus.io_write(0x71, b);
    wait_ms(&mut bus, 2);
    assert_eq!(bus.pic.slave.irr & 1, 0);
    assert_eq!(bus.rtc_next, None);
}
