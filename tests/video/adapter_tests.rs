//! The display adapters (`machine`) as programs find them: the BIOS
//! functions each has, what the BIOS data area says, and the modes it sets.

use iced_x86::Register;
use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::video::{self, overlay, Frame};
use std::path::PathBuf;

/// INT 10h with the given registers.
fn int10(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16, dx: u16) {
    cpu.set_ax(ax);
    cpu.set_reg16(Register::BX, bx);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
    int10::handle(cpu);
}

/// A machine with `adapter`, in its text mode as at the prompt.
fn machine(adapter: Adapter) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    bios::install(&mut cpu.bus, VideoSetup { adapter, ..Default::default() });
    int10::set_mode(&mut cpu, 0x03);
    cpu
}

#[test]
fn vesa_is_only_on_the_super_vga() {
    let mut cpu = machine(Adapter::Svga);
    int10(&mut cpu, 0x4F00, 0, 0, 0);
    assert_eq!(cpu.ax(), 0x004F);

    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x4F00, 0, 0, 0);
    assert_eq!(cpu.ax(), 0x4F00, "no VBE: the registers stay as they were");
    int10(&mut cpu, 0x4F02, 0x0101, 0, 0);
    assert_eq!(cpu.ax(), 0x4F02);
}

#[test]
fn both_vgas_have_the_vga_bios() {
    for adapter in [Adapter::Svga, Adapter::Vga] {
        let mut cpu = machine(adapter);
        int10(&mut cpu, 0x1A00, 0, 0, 0);
        assert_eq!(cpu.get_al(), 0x1A);
        assert_eq!(cpu.get_reg8(Register::BL), 0x08, "VGA with a colour monitor");
        assert_eq!(cpu.bus.read_16(0x0410) & 0x30, 0x20, "80x25 colour in the equipment word");
        assert_eq!(cpu.bus.read_16(0x0463), 0x3D4);
        assert_eq!(cpu.bus.read_8(0xC0000), 0x55);
        assert_eq!(cpu.bus.read_8(0xC0001), 0xAA);
    }
}

#[test]
fn the_vga_state_service_reports_support() {
    for adapter in [
        Adapter::Vga,
        Adapter::Svga,
        Adapter::S3,
        Adapter::S3Virge,
        Adapter::S3VirgeVx,
        Adapter::Et4000,
        Adapter::Verite,
    ] {
        let mut cpu = machine(adapter);
        int10(&mut cpu, 0x1C00, 0, 1, 0);
        assert_eq!(cpu.get_al(), 0x1C, "{:?}", adapter);
        assert_eq!(
            cpu.bx(),
            2,
            "two 64-byte blocks for VGA hardware state: {:?}",
            adapter
        );
    }

    let mut cpu = machine(Adapter::Ega);
    int10(&mut cpu, 0x1C00, 0, 1, 0);
    assert_eq!(cpu.ax(), 0x1C00, "EGA has no VGA state service");
}

#[test]
fn the_vga_state_service_restores_hardware_bios_and_dac_state() {
    let mut cpu = machine(Adapter::Vga);
    cpu.set_es(0x3000);
    cpu.set_bx(0);
    cpu.set_cx(7);
    cpu.bus.vga.sequencer_regs[1] = 0x12;
    cpu.bus.vga.crtc_regs[0x0C] = 0x34;
    cpu.bus.vga.palette[3..6].copy_from_slice(&[0x11, 0x22, 0x33]);
    cpu.bus.vga.dac_mask = 0x7F;
    cpu.bus.write_8(0x0449, 0x13);
    cpu.bus.write_8(0x0484, 0x2A);
    cpu.bus.write_8(0x04A8, 0x56);
    cpu.bus.write_8(0x0463, 0xD4);
    int10(&mut cpu, 0x1C00, 0, 7, 0);
    assert_eq!(cpu.get_al(), 0x1C);
    assert_eq!(cpu.bx(), 16, "the full state fits 16 64-byte blocks");
    int10(&mut cpu, 0x1C01, 0, 7, 0);
    assert_eq!(cpu.get_al(), 0x1C);
    let bios_state = 0x30000 + cpu.bus.read_16(0x30002) as usize;
    assert_eq!(cpu.bus.read_8(bios_state + 0x3B), 0x2A);
    assert_eq!(cpu.bus.read_8(bios_state + 0x5F), 0x56);

    cpu.bus.vga.sequencer_regs[1] = 0xFF;
    cpu.bus.vga.crtc_regs[0x0C] = 0xFF;
    cpu.bus.vga.palette[3..6].copy_from_slice(&[0x3F, 0x3F, 0x3F]);
    cpu.bus.vga.dac_mask = 0xFF;
    cpu.bus.write_8(0x0449, 0x03);
    cpu.bus.write_8(0x0484, 0x55);
    cpu.bus.write_8(0x04A8, 0xAA);
    cpu.bus.write_8(0x0463, 0xB4);

    int10(&mut cpu, 0x1C02, 0, 7, 0);
    assert_eq!(cpu.get_al(), 0x1C);
    assert_eq!(cpu.bus.vga.sequencer_regs[1], 0x12);
    assert_eq!(cpu.bus.vga.crtc_regs[0x0C], 0x34);
    assert_eq!(&cpu.bus.vga.palette[3..6], &[0x11, 0x22, 0x33]);
    assert_eq!(cpu.bus.vga.dac_mask, 0x7F);
    assert_eq!(cpu.bus.read_8(0x0449), 0x13);
    assert_eq!(cpu.bus.read_8(0x0484), 0x2A);
    assert_eq!(cpu.bus.read_8(0x04A8), 0x56);
    assert_eq!(cpu.bus.read_8(0x0463), 0xD4);
    assert_eq!(cpu.bus.video_mode, video::VideoMode::Graphics320x200);
}

#[test]
fn the_adapter_keeps_the_floppies_in_the_equipment_word() {
    let mut cpu = machine(Adapter::Vga);
    let floppies = cpu.bus.read_16(0x0410) & !0x30;
    bios::install(&mut cpu.bus, VideoSetup { adapter: Adapter::Svga, ..Default::default() });
    assert_eq!(cpu.bus.read_16(0x0410) & !0x30, floppies);
}

#[test]
fn the_mouse_counts_8_a_character_in_text_on_every_adapter() {
    // INT 33h AX=0000h: reset the driver, and where a click on the
    // picture lands.
    let reset = |cpu: &mut Cpu| {
        cpu.set_ax(0);
        rust_dos::interrupts::int33::handle(cpu);
        (cpu.bus.mouse.max_x, cpu.bus.mouse.max_y)
    };
    let click = |cpu: &Cpu, (x, y): (u32, u32)| {
        let (width, height) = video::frame_size(&cpu.bus);
        let frame = Frame::new(width, height);
        overlay::frame_to_mouse(&cpu.bus, &frame, ((x * width / 80) as i32, (y * height / 25) as i32))
    };
    for adapter in Adapter::ALL {
        let setup = VideoSetup { adapter, ..Default::default() };
        let mut cpu = Cpu::new(PathBuf::from("."));
        bios::install(&mut cpu.bus, setup);
        int10::set_mode(&mut cpu, setup.prompt_mode());
        assert_eq!(reset(&mut cpu), (639, 199), "{:?}", adapter);
        // Column 30, row 12: its top left corner, 8 a character.
        assert_eq!(click(&cpu, (30, 12)), (240, 96), "{:?}", adapter);
    }

    // 80x50 with the 8x8 font (INT 10h AX=1112h) has twice the rows.
    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x1112, 0, 0, 0);
    assert_eq!(reset(&mut cpu), (639, 399));
}

#[test]
fn the_crtc_of_the_absent_adapter_is_quietly_not_there() {
    // A program looks for a second display adapter by writing to the
    // CRTC it would have and reading it back: the monochrome one at 3B4h
    // beside a colour card, the colour one at 3D4h beside a Hercules.
    // Nothing answers there, and the log doesn't call it a missing
    // device. The same holds for the rest of the absent adapter's ports.
    let cases = [
        (Adapter::Svga, 0x3B4),
        (Adapter::Vga, 0x3B4),
        (Adapter::Ega, 0x3B4),
        (Adapter::Cga, 0x3B4),
        (Adapter::Hercules, 0x3D4),
    ];
    for (adapter, index_port) in cases {
        let setup = VideoSetup {
            adapter,
            ..Default::default()
        };
        let mut cpu = Cpu::new(PathBuf::from("."));
        bios::install(&mut cpu.bus, setup);
        int10::set_mode(&mut cpu, setup.prompt_mode());
        let crtc = cpu.bus.read_16(0x0463);
        assert_ne!(crtc, index_port, "{:?}", adapter);
        // The card's own cursor location, which the probe's register
        // index (0Fh) would reach if the card answered.
        cpu.bus.io_write(crtc, 0x0F);
        let cursor = cpu.bus.io_read(crtc + 1);

        cpu.bus.log_backlog = Some(Vec::new());
        cpu.bus.io_write(index_port, 0x0F);
        cpu.bus.io_write(index_port + 1, 0x66);
        // The mode control register, and the Hercules' configuration
        // switch beside a colour card.
        cpu.bus.io_write(index_port + 4, 0x00);
        if index_port == 0x3B4 {
            cpu.bus.io_write(0x3BF, 0x01);
        }
        assert_eq!(cpu.bus.io_read(index_port + 1), 0xFF, "{:?}", adapter);
        let unhandled: Vec<String> = cpu
            .bus
            .take_log_backlog()
            .into_iter()
            .map(|(_, line)| line)
            .filter(|line| line.contains("Unhandled"))
            .collect();
        assert!(unhandled.is_empty(), "{:?}: {:?}", adapter, unhandled);

        cpu.bus.io_write(crtc, 0x0F);
        assert_eq!(cpu.bus.io_read(crtc + 1), cursor, "{:?}", adapter);
    }
}

#[test]
fn a_vga_moves_its_crtc_with_the_miscellaneous_output_register() {
    // Bit 0 of the Miscellaneous Output register puts the VGA's CRTC at
    // 3B4h (clear) or 3D4h (set). The one it selects answers; the other
    // is quietly not there.
    for (misc, mine, other) in [(0x67u8, 0x3D4u16, 0x3B4u16), (0x66, 0x3B4, 0x3D4)] {
        let setup = VideoSetup {
            adapter: Adapter::Vga,
            ..Default::default()
        };
        let mut cpu = Cpu::new(PathBuf::from("."));
        bios::install(&mut cpu.bus, setup);
        cpu.bus.io_write(0x3C2, misc);
        cpu.bus.io_write(mine, 0x0F);
        cpu.bus.io_write(mine + 1, 0x34);
        assert_eq!(cpu.bus.io_read(mine + 1), 0x34, "{mine:03X}");

        cpu.bus.log_backlog = Some(Vec::new());
        cpu.bus.io_write(other, 0x0F);
        cpu.bus.io_write(other + 1, 0x66);
        assert_eq!(cpu.bus.io_read(other + 1), 0xFF, "{other:03X}");
        let lines = cpu.bus.take_log_backlog();
        assert!(
            lines.iter().all(|(_, l)| !l.contains("Unhandled")),
            "{lines:?}"
        );
        assert_eq!(cpu.bus.io_read(mine + 1), 0x34, "{mine:03X}");
    }
}

#[test]
fn the_cga_modes_draw_characters_80h_ffh_from_int_1fh_s_table() {
    // The Monuments of Mars points INT 1Fh at a font of its own for
    // characters 80h-FFh and prints its text with them in mode 4. Every
    // BIOS, the CGA's and the EGA's and VGA's alike, takes those glyphs
    // from INT 1Fh's table in modes 4, 5 and 6.
    const SEG: u16 = 0x2000;
    #[rustfmt::skip]
    let code: &[u8] = &[
        0x31, 0xC0, 0x8E, 0xC0,                         // XOR AX, AX; MOV ES, AX
        0x26, 0xC7, 0x06, 0x7C, 0x00, 0x00, 0x01,       // MOV [ES:7Ch], 0100h
        0x26, 0xC7, 0x06, 0x7E, 0x00, 0x00, 0x20,       // MOV [ES:7Eh], 2000h
        0xB4, 0x02, 0xB7, 0x00, 0xBA, 0x00, 0x00, 0xCD, 0x10, // cursor at column 0
        0xB8, 0x80, 0x09, 0xBB, 0x01, 0x00, 0xB9, 0x01, 0x00, 0xCD, 0x10, // AH=09h 80h
        0xB4, 0x02, 0xB7, 0x00, 0xBA, 0x01, 0x00, 0xCD, 0x10, // column 1
        0xB8, 0x81, 0x0A, 0xBB, 0x01, 0x00, 0xB9, 0x01, 0x00, 0xCD, 0x10, // AH=0Ah 81h
        0xB4, 0x02, 0xB7, 0x00, 0xBA, 0x02, 0x00, 0xCD, 0x10, // column 2
        0xB8, 0x82, 0x0E, 0xBB, 0x01, 0x00, 0xCD, 0x10, // AH=0Eh 82h
        0xF4,                                           // HLT
    ];
    // Glyphs 80h, 81h and 82h: the left half, the right half, and every
    // other pixel, on all 8 rows. The ROM's glyphs differ from all three.
    let glyphs = [0xF0u8, 0x0F, 0xAA];
    let adapters =
        [Adapter::Cga, Adapter::Ega, Adapter::Vga, Adapter::Svga, Adapter::S3, Adapter::Voodoo3];
    for adapter in adapters {
        for mode in [0x04u8, 0x05, 0x06] {
            let mut cpu = machine(adapter);
            int10::set_mode(&mut cpu, mode);
            let base = (SEG as usize) << 4;
            for (i, &b) in code.iter().enumerate() {
                cpu.bus.write_8(base + i, b);
            }
            for (i, &row) in glyphs.iter().enumerate() {
                for y in 0..8 {
                    cpu.bus.write_8(base + 0x100 + i * 8 + y, row);
                }
            }
            cpu.set_cs(SEG);
            cpu.set_ip(0);
            cpu.set_ss(0x3000);
            cpu.set_sp(0x1000);
            for _ in 0..200 {
                if cpu.ip() as usize == code.len() - 1 {
                    break;
                }
                cpu.step();
            }
            assert_eq!(
                cpu.ip() as usize,
                code.len() - 1,
                "{adapter:?} mode {mode:X}: the program ran"
            );
            for (cell, &row) in glyphs.iter().enumerate() {
                for y in 0..8u16 {
                    let drawn = (0..8u16).fold(0u8, |bits, x| {
                        int10(&mut cpu, 0x0D00, 0, cell as u16 * 8 + x, y);
                        bits << 1 | (cpu.get_al() != 0) as u8
                    });
                    let glyph = 0x80 + cell;
                    assert_eq!(drawn, row, "{adapter:?} mode {mode:X}: glyph {glyph:X}h row {y}");
                }
            }
            // AH=08h reads them back with the same table.
            int10(&mut cpu, 0x0200, 0, 0, 0);
            int10(&mut cpu, 0x0800, 0, 0, 0);
            assert_eq!(cpu.get_al(), 0x80, "{adapter:?} mode {mode:X}: AH=08h");
        }
    }
}

#[test]
fn the_other_graphics_fonts_draw_characters_80h_ffh_from_int_43h() {
    // Outside modes 4, 5 and 6, and in them with a graphics font that
    // isn't 8 lines high, the EGA's and VGA's BIOS takes all 256 glyphs
    // from the font INT 43h points to. INT 1Fh's table, whose glyph 80h
    // here is the left half on every row, isn't read.
    let cases = [
        (Adapter::Ega, 0x0Du8, None),
        (Adapter::Ega, 0x10, None),
        (Adapter::Vga, 0x12, None),
        (Adapter::Vga, 0x13, None),
        (Adapter::Vga, 0x04, Some(0x1122u16)),
        (Adapter::Vga, 0x06, Some(0x1124)),
    ];
    for (adapter, mode, font) in cases {
        let mut cpu = machine(adapter);
        int10::set_mode(&mut cpu, mode);
        if let Some(ax) = font {
            // AH=11h AL=22h or 24h, the ROM's 8x14 or 8x16 font; BL=1:
            // 14 rows.
            int10(&mut cpu, ax, 0x0001, 0, 0);
        }
        cpu.bus.write_16(0x7C, 0x0100);
        cpu.bus.write_16(0x7E, 0x2000);
        for y in 0..16 {
            cpu.bus.write_8(0x20100 + y, 0xF0);
        }
        int10(&mut cpu, 0x0200, 0, 0, 0);
        int10(&mut cpu, 0x0980, 0x0001, 1, 0);
        let height = cpu.bus.read_16(0x0485) as usize;
        let int43 = cpu.bus.read_16(0x10C) as usize + ((cpu.bus.read_16(0x10E) as usize) << 4);
        for y in 0..height {
            let drawn = (0..8u16).fold(0u8, |bits, x| {
                int10(&mut cpu, 0x0D00, 0, x, y as u16);
                bits << 1 | (cpu.get_al() != 0) as u8
            });
            let glyph = cpu.bus.read_8(int43 + 0x80 * height + y);
            assert_eq!(drawn, glyph, "{adapter:?} mode {mode:X}, {height} lines: row {y}");
        }
    }
}
