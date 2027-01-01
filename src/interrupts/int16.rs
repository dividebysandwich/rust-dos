use crate::cpu::{Cpu, CpuFlags};

// BDA Address for Keyboard Shift Flags
const BDA_SHIFT_FLAGS: usize = 0x0417;

/// INT 16h AH=01h and 11h return with interrupts on, whatever the caller
/// had, so a program that looks for a key with them off gets it. `flags` is
/// where the caller's INT left its flags on the stack. A key whose IRQ 1
/// that lets in is there for the next call, as on an Award BIOS under
/// MS-DOS 6.22. An AMI BIOS, and the INT 16h of Windows 98's DOS, return it
/// in the same call. AH=00h and 10h turn interrupts on only from that DOS,
/// whose IO.SYS has an INT 16h of its own (fixtures/probe-keystroke-irq1).
///
/// Under a V86 monitor of the guest's own too: the service ends with the
/// BIOS's IRET there (`return_from_hle`), which takes the flag from the
/// stack, or has the monitor take it where the monitor traps the IRET.
pub fn return_with_interrupts_on(cpu: &mut Cpu, flags: u32) {
    let bus = &cpu.bus;
    let windows_98 = bus.boot.is_none() && bus.dos_version.at_least(7, 0);
    match cpu.get_ah() {
        0x01 | 0x11 => {}
        0x00 | 0x10 if windows_98 => {}
        _ => return,
    }
    let on = CpuFlags::IF.bits() as u16;
    if let Ok(stacked) = cpu.read_u16(crate::cpu::Seg::SS, flags)
        && stacked & on == 0
    {
        let _ = cpu.write_u16(crate::cpu::Seg::SS, flags, stacked | on);
    }
}

pub fn handle(cpu: &mut Cpu) {
    let ah = cpu.get_ah();
    if keyboard_settings(cpu, ah) {
        return;
    }
    if matches!(ah, 0x00 | 0x01 | 0x10 | 0x11) {
        cpu.bus.kbd.polls += 1;
    }
    if crate::keyboard::bios_keystrokes(&cpu.bus) {
        return booted(cpu, ah);
    }
    match ah {
        // AH = 00h: Read Key (Blocking)
        // AH = 10h: Read Extended Key (Blocking)
        0x00 | 0x10 => {
            if ah == 0x00 {
                drop_enhanced_keys(cpu);
            }
            if let Some(key_code) = crate::keyboard::take_keystroke(&mut cpu.bus) {
                // Key found: Return in AX
                cpu.set_ax(if ah == 0x00 { plain_keystroke(key_code) } else { key_code });
            } else {
                // Buffer empty: wait in the BIOS for a keystroke.
                cpu.key_wait();
            }
        }

        // AH = 01h: Check Key Status (Non-Blocking)
        // Returns: ZF=1 if no key, ZF=0 if key waiting (and AX=Key)
        0x01 => {
            drop_enhanced_keys(cpu);
            if let Some(key_code) = crate::keyboard::peek_keystroke(&mut cpu.bus) {
                cpu.set_cpu_flag(CpuFlags::ZF, false);
                cpu.set_ax(plain_keystroke(key_code));
            } else {
                cpu.set_cpu_flag(CpuFlags::ZF, true);
                cpu.bus.activity.poll();
                cpu.bus.observe.polled = true;
            }
        }
        0x11 => {
            if let Some(key_code) = crate::keyboard::peek_keystroke(&mut cpu.bus) {
                cpu.set_cpu_flag(CpuFlags::ZF, false); // Key available
                cpu.set_ax(key_code); // Preview key (do not remove)
            } else {
                cpu.set_cpu_flag(CpuFlags::ZF, true); // No key
                cpu.bus.activity.poll();
                cpu.bus.observe.polled = true;
            }
        }

        // AH = 02h: Get Shift Status
        // Returns AL = Shift Flag Byte (from BDA 0x0417)
        // Bit 0: Right Shift
        // Bit 1: Left Shift
        // Bit 2: Ctrl
        // Bit 3: Alt
        // Bit 4: Scroll Lock
        // Bit 5: Num Lock
        // Bit 6: Caps Lock
        // Bit 7: Insert
        0x02 => {
            let status = cpu.bus.guest_read_8(BDA_SHIFT_FLAGS as u32);
            cpu.set_reg8(iced_x86::Register::AL, status);
        }

        // AH = 12h: Get Extended Shift Status: AL as AH=02h, AH the keys
        // held: left Ctrl (bit 0) and Alt (1), right Ctrl (2) and Alt
        // (3), Scroll, Num and Caps Lock (4-6) and SysRq (7).
        0x12 => {
            let (flags2, flags3) = (cpu.bus.guest_read_8(0x0418), cpu.bus.guest_read_8(0x0496));
            let high = (flags2 & 0x03) | (flags3 & 0x0C) | (flags2 & 0x70) | ((flags2 & 0x04) << 5);
            let flags = cpu.bus.guest_read_8(BDA_SHIFT_FLAGS as u32);
            cpu.set_ax((high as u16) << 8 | flags as u16);
        }

        // AH = 05h: Store Key (Push to Buffer)
        // CX = Key (CH=Scan, CL=Ascii)
        // Returns AL=0 (Success), AL=1 (Buffer Full)
        0x05 => {
            let key = cpu.cx();
            // Into the BIOS's buffer, after the keystrokes the keyboard
            // interrupt put there, as the BIOS stores it.
            if crate::keyboard::queued_keystrokes(&mut cpu.bus) < crate::keyboard::BIOS_BUFFER_KEYS
                && crate::keyboard::BiosBuffer::push(&mut cpu.bus, key)
            {
                cpu.set_reg8(iced_x86::Register::AL, 0); // Success
            } else {
                cpu.set_reg8(iced_x86::Register::AL, 1); // Full
            }
        }

        _ => {
            cpu.bus
                .log_string(&format!("[BIOS] Unhandled INT 16h AH={:02X}", ah));
        }
    }
}

/// The functions about the keyboard itself, which an AT BIOS with an MF2
/// keyboard has, booted or not, the same way. False for the others.
fn keyboard_settings(cpu: &mut Cpu, ah: u8) -> bool {
    match ah {
        // The typematic rate and delay, which the BIOS sends to the
        // keyboard with command F3h: AL=00h the defaults, AL=05h the
        // delay in BH (0-3: 250 ms to 1 s) and the rate in BL (0-1Fh: 30
        // to 2 a second), and AL=06h returns them in BH and BL. Others,
        // such as the PCjr's AL=04h (no repeat), do nothing.
        0x03 => {
            let (al, bx) = (cpu.get_al(), cpu.bx());
            let kbc = &mut cpu.bus.kbc;
            match al {
                0x00 => kbc.typematic = crate::kbc::TYPEMATIC_DEFAULT,
                0x05 => kbc.typematic = ((bx >> 8) as u8 & 3) << 5 | (bx as u8 & 0x1F),
                0x06 => {
                    let typematic = kbc.typematic as u16;
                    cpu.set_bx((typematic >> 5 & 3) << 8 | (typematic & 0x1F));
                }
                _ => {}
            }
        }
        // The functions there are: AH=0Ah and 10h-12h (bits 4 and 5),
        // and AH=03h's AL=00h, 05h and 06h (bits 0, 2 and 3).
        0x09 => cpu.set_reg8(iced_x86::Register::AL, 0x3D),
        // The keyboard's ID, as the identify command returns it.
        0x0A => cpu.set_bx(cpu.bus.kbc.keyboard_id()),
        _ => return false,
    }
    true
}

/// Whether only the enhanced keyboard's functions (AH=10h and 11h) return
/// a keystroke: those of F11 and F12 and of the combinations the older
/// keyboards had no code for (Ctrl+Up, Alt+Tab and the like), whose codes
/// are above 84h. The older functions skip them, as an AT BIOS does.
pub(crate) fn is_enhanced(key: u16) -> bool {
    key >> 8 > 0x84 || (key & 0xFF == 0xF0 && key >> 8 != 0)
}

/// A keystroke as the older functions return it: the grey keys' E0h
/// becomes 00h, as the keys of the keypad they copy have.
fn plain_keystroke(key: u16) -> u16 {
    if key >> 8 != 0 && key & 0xFF == 0xE0 { key & 0xFF00 } else { key }
}

/// Throw away the enhanced keystrokes at the front of the buffer, which
/// AH=00h and 01h skip.
fn drop_enhanced_keys(cpu: &mut Cpu) {
    while crate::keyboard::peek_keystroke(&mut cpu.bus).is_some_and(is_enhanced) {
        crate::keyboard::take_keystroke(&mut cpu.bus);
    }
}

/// INT 16h on a booted system, and in Windows' virtual machines, from the
/// keystrokes the keyboard interrupt keeps in the BIOS data area
/// (`keyboard::BiosBuffer`).
fn booted(cpu: &mut Cpu, ah: u8) {
    use crate::keyboard::BiosBuffer;
    let bus = &mut cpu.bus;
    let old = ah < 0x10;
    // The older functions skip the enhanced keyboard's keystrokes.
    if old && matches!(ah, 0x00 | 0x01) {
        while BiosBuffer::peek(bus).is_some_and(is_enhanced) {
            BiosBuffer::pop(bus);
        }
    }
    let convert = |key: u16| if old { plain_keystroke(key) } else { key };
    match ah {
        0x00 | 0x10 => match BiosBuffer::pop(bus) {
            Some(key) => cpu.set_ax(convert(key)),
            None => cpu.key_wait(),
        },
        0x01 | 0x11 => match BiosBuffer::peek(bus) {
            Some(key) => {
                cpu.set_ax(convert(key));
                cpu.set_cpu_flag(CpuFlags::ZF, false);
            }
            None => {
                cpu.bus.activity.poll();
                cpu.bus.observe.polled = true;
                cpu.set_cpu_flag(CpuFlags::ZF, true);
            }
        },
        0x02 => {
            let flags = bus.guest_read_8(BDA_SHIFT_FLAGS as u32);
            cpu.set_reg8(iced_x86::Register::AL, flags);
        }
        0x12 => {
            let (flags, flags2, flags3) =
                (bus.guest_read_8(BDA_SHIFT_FLAGS as u32), bus.guest_read_8(0x0418), bus.guest_read_8(0x0496));
            let high = (flags2 & 0x03) | (flags3 & 0x0C) | (flags2 & 0x70) | ((flags2 & 0x04) << 5);
            cpu.set_ax((high as u16) << 8 | flags as u16);
        }
        0x05 => {
            let key = cpu.cx();
            let full = !BiosBuffer::push(&mut cpu.bus, key);
            cpu.set_reg8(iced_x86::Register::AL, full as u8);
        }
        _ => cpu.bus.log_string(&format!("[BIOS] Unhandled INT 16h AH={:02X}", ah)),
    }
}
