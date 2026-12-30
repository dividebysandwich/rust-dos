//! What the video card and its BIOS show programs looking for them: the
//! BIOS data area's fields about the adapter and the monitor, and the video
//! BIOS ROM at C000h.

use super::VideoMode;
use super::adapter::{Adapter, VideoSetup};
use crate::bus::Bus;

/// The video BIOS ROM's segment, and where its fonts are in it: the 8x8
/// font (its second half on its own for INT 1Fh), the 8x16 and the 8x14
/// fonts, and the alternate glyphs of the 9-dot wide 14 and 16-line cells.
pub const ROM_SEGMENT: u16 = 0xC000;
pub const FONT_8X8: u16 = 0x1000;
pub const FONT_8X8_HIGH: u16 = 0x1400;
pub const FONT_8X16: u16 = 0x2000;
pub const FONT_8X14: u16 = 0x3000;
pub const FONT_9X14: u16 = 0x3E00;
pub const FONT_9X16: u16 = 0x3F40;
/// The EGA Register Interface's version, major then minor, which INT 10h
/// AH=FAh points at.
pub const RIL_VERSION: u16 = 0x0FF0;
/// Where the PC BIOS keeps the first half of its 8x8 font, for the CGA
/// graphics modes: F000:FA6E.
pub const PC_FONT_8X8: usize = 0xFFA6E;

/// A far pointer (segment:offset) into the video BIOS ROM.
pub fn rom_pointer(offset: u16) -> u32 {
    (ROM_SEGMENT as u32) << 16 | offset as u32
}

/// The graphics font (INT 43h) and its height for a mode: 8x8 in the
/// 200-line modes, 8x14 in the 350-line and 8x16 in the 480-line ones.
pub fn graphics_font(mode: u8) -> (u16, u16) {
    match mode {
        0x0F | 0x10 => (FONT_8X14, 14),
        0x11 | 0x12 => (FONT_8X16, 16),
        _ => (FONT_8X8, 8),
    }
}

/// Put another adapter in at the prompt: its BIOS data and the text mode
/// it starts in, keeping what the screen shows and where the cursor is, so
/// the prompt carries on where it was.
pub fn switch(cpu: &mut crate::cpu::Cpu, setup: VideoSetup) {
    let (col, row) = (cpu.bus.read_8(0x0450), cpu.bus.read_8(0x0451));
    // What the screen shows, for a machine whose text memory is elsewhere.
    let text: Vec<u8> = cpu.bus.display_mem()[..80 * 25 * 2].to_vec();
    let layout = |bus: &Bus| (crate::mcb::first_free(bus), crate::mcb::conventional_end(bus));
    let before = layout(&cpu.bus);
    install(&mut cpu.bus, setup);
    if layout(&cpu.bus) != before {
        // The Tandy's and PCjr's video memory is in DOS's.
        cpu.relayout_conventional();
    }
    crate::interrupts::int10::set_mode(cpu, 0x80 | setup.prompt_mode());
    if cpu.bus.display_mem().len() >= text.len() && setup.prompt_mode() == 0x03 {
        cpu.bus.text_mem_mut()[..text.len()].copy_from_slice(&text);
        cpu.bus.vga.mark_dirty_full();
    }
    let row = row.min(cpu.bus.text_rows() as u8 - 1);
    cpu.bus.set_console_cursor(col as usize, row as usize);
}

/// The text cursor's scanlines for a text mode with `height` scanlines to
/// a character: the two above the bottom one (the CGA's 8: 6 and 7).
pub fn cursor_shape(adapter: Adapter, height: u16) -> u16 {
    match (adapter, height) {
        (Adapter::Cga | Adapter::Tandy | Adapter::Pcjr, _) | (_, 8) => 0x0607,
        (_, 14) => 0x0B0C,
        _ => 0x0D0E,
    }
}

/// The scanlines a VGA BIOS gives the text mode `mode` (0-3, 7) at its
/// next mode set, as INT 10h AH=12h BL=30h selected them in `flags`, BDA
/// 0489h, bits 7 and 4: 200 (10), 350 (00) or 400 (01). Mode 7 has no
/// 200-line form and takes 350. 400 on other adapters and in the graphics
/// modes, whose registers this doesn't change. The caller reads `flags`
/// where its other BIOS data is: through the guest's paging in an
/// INT 10h service, whose BDA may be a DOS box's own copy.
pub fn text_lines(adapter: Adapter, mode: u8, flags: u8) -> u16 {
    if !adapter.vga_bios() {
        return 400;
    }
    match (mode, flags & 0x90) {
        (0x00..=0x03 | 0x07, 0x10) => 400,
        (0x00..=0x03, 0x80) => 200,
        (0x00..=0x03 | 0x07, _) => 350,
        _ => 400,
    }
}

/// The font height of a text mode at `lines` scanlines on a VGA: the 8x8
/// font at 200, 8x14 at 350 and 8x16 at 400, 25 rows of each.
pub fn text_lines_font(lines: u16) -> u16 {
    match lines {
        200 => 8,
        350 => 14,
        _ => 16,
    }
}

/// Put the machine in the text mode the DOS prompt runs in (3, or 7 on a
/// monochrome adapter), with the registers, palette and BIOS data a mode
/// set leaves, so a program that exited in another mode, with its own
/// palette or rows, doesn't leave the prompt in it.
pub fn reset_for_shell(bus: &mut Bus) {
    // A ToadForce's own mode ends first, as before the BIOS's mode sets:
    // a program that exited in it would leave the card showing a mode
    // the screen no longer has.
    bus.toadforce_mode_set();
    let adapter = *bus.vga.adapter;
    if adapter.is_s3() {
        bus.s3_program_standard();
    }
    if adapter.is_et4000() {
        bus.et4000_program_standard();
    }
    bus.mach64_mode_set();
    bus.verite_mode_set();
    let mono = bus.vga.setup().mono();
    let mode = if mono { VideoMode::Mono80x25 } else { VideoMode::Text80x25Color };
    bus.write_8(0x0449, mode as u8); // Mode 3 (80x25 color text) or 7
    bus.write_16(0x044A, 80); // 80 columns
    bus.write_16(0x044C, 0x1000); // page size
    bus.write_16(0x044E, 0); // page 0's offset
    bus.write_8(0x0462, 0); // Active page 0
    bus.write_8(0x0450, 0); // Cursor col
    bus.write_8(0x0451, 0); // Cursor row
    bus.write_8(0x0465, 0x29);
    bus.write_8(0x0466, 0x30);
    let lines = text_lines(adapter, mode as u8, bus.read_8(0x0489));
    let height = match adapter {
        Adapter::Cga | Adapter::Tandy | Adapter::Pcjr => 0,
        Adapter::Ega | Adapter::Hercules => 14,
        _ => text_lines_font(lines),
    };
    if adapter.ega_bios() {
        bus.write_8(0x0484, 24); // 25 rows
        bus.write_16(0x0485, height); // the font's cell
    }
    bus.write_16(0x0460, cursor_shape(adapter, if adapter.mono_only() { 14 } else { height }));
    bus.video_mode = mode;
    bus.vga.set_video_mode_lines(mode, lines);
    if gray_summing(bus) {
        bus.vga.sum_to_gray(0..256);
    }
    bus.end_vesa_mode();
    // A state saved before the VESA BIOS had settings left it without the
    // modes and memory they give it, as its program had found it.
    bus.fit_vesa();
    // A Banshee's own modes end after the VGA registers are set back, as
    // INT 10h AH=00h ends them, so its timing matches the text mode.
    bus.banshee_mode_set();
    load_mode_font(bus);
    // A ToadForce counts the retraces of the text mode's timing from
    // here.
    bus.toadforce_retime();
}

/// The ROM font of a character height: 8x8 up to 10 lines, 8x14 up to 14
/// and 8x16 above, as the text modes' cells take them.
pub fn rom_font(height: u16) -> (&'static [u8], usize) {
    match height {
        1..=10 => (super::font_8x8(), 8),
        11..=14 => (super::font_8x14(), 14),
        _ => (super::font_8x16(), 16),
    }
}

/// The text mode's font into plane 2 as an EGA's or VGA's BIOS loads it
/// at a mode set (`load_text_font`), and map 0 selected for all
/// characters. Nothing on other adapters, or in a graphics mode.
pub fn load_mode_font(bus: &mut Bus) {
    if load_text_font(bus) {
        bus.vga.sequencer_regs[0x03] = 0;
    }
}

/// The ROM font of the text mode's character height (BDA 0485h) into map
/// 0 of plane 2, with the alternate glyphs of 9-dot cells in the
/// monochrome mode, leaving Character Map Select as it is. False, with
/// nothing loaded, on other adapters or in a graphics mode.
pub fn load_text_font(bus: &mut Bus) -> bool {
    if !bus.vga.adapter.ega_bios() || !bus.video_mode.is_text() {
        return false;
    }
    let (font, height) = rom_font(bus.read_16(0x0485));
    bus.vga.load_font(0, 0, height, font);
    let alternate = match height {
        16 => super::FONT_9X16_ALTERNATE,
        14 => super::FONT_9X14_ALTERNATE,
        _ => &[],
    };
    if bus.video_mode == VideoMode::Mono80x25 {
        for entry in alternate
            .chunks_exact(height + 1)
            .take_while(|entry| entry[0] != 0)
        {
            bus.vga.load_font(0, entry[0] as usize, height, &entry[1..]);
        }
    }
    true
}

/// Whether the VGA BIOS sums the palettes it loads to grey (BDA 0489h bit
/// 1, set for a monochrome monitor).
pub fn gray_summing(bus: &Bus) -> bool {
    bus.vga.adapter.vga_bios() && bus.read_8(0x0489) & 0x02 != 0
}

/// The EGA Register Interface's version, 1.00, where INT 10h AH=FAh
/// points.
fn install_ril_version(bus: &mut Bus) {
    bus.write_rom(((ROM_SEGMENT as usize) << 4) + RIL_VERSION as usize, &[1, 0]);
}

/// Write the fonts into the ROMs.
fn install_fonts(bus: &mut Bus) {
    let rom = |offset: u16| ((ROM_SEGMENT as usize) << 4) + offset as usize;
    bus.write_rom(rom(FONT_8X8), super::font_8x8());
    bus.write_rom(rom(FONT_8X16), super::font_8x16());
    bus.write_rom(rom(FONT_8X14), super::font_8x14());
    bus.write_rom(rom(FONT_9X14), super::FONT_9X14_ALTERNATE);
    bus.write_rom(rom(FONT_9X16), super::FONT_9X16_ALTERNATE);
    bus.write_rom(PC_FONT_8X8, &super::font_8x8()[..128 * 8]);
}

/// Put the adapter of `setup` in place: the card, and what the BIOS data
/// area and the ROM say about it. The video mode stays as it is; the
/// caller sets the one the adapter starts in.
pub fn install(bus: &mut Bus, setup: VideoSetup) {
    *bus.vga.adapter = setup.adapter;
    bus.vga.mono_monitor = setup.mono_monitor;
    // The ET4000's 1 MB are the planes, 256 KB each.
    let plane_size = if setup.adapter.is_et4000() { 0x40000 } else { 0x10000 };
    if bus.vga.plane_size() != plane_size {
        bus.vga.set_memory(plane_size);
    }
    bus.vga.et4000 = Default::default();

    // Equipment word bits 4-5: the initial video mode, 10 for 80x25 in
    // colour, 11 for monochrome. The other bits are the floppies' and the
    // coprocessor's.
    let mono = setup.mono();
    let equipment = bus.read_16(0x0410) & !0x0130;
    bus.write_16(0x0410, equipment | if mono { 0x0030 } else { 0x0020 });
    // The CRTC's address.
    bus.write_16(0x0463, if mono { 0x03B4 } else { 0x03D4 });
    // The model byte and memory a Tandy's or PCjr's BIOS has.
    crate::bios::set_machine_id(bus);
    if setup.adapter == Adapter::Pcjr {
        // Equipment bit 8: no DMA controller, which programs (The Ancient
        // Art of War) take for a PCjr.
        let equipment = bus.read_16(0x0410);
        bus.write_16(0x0410, equipment | 0x0100);
    }

    if matches!(setup.adapter, Adapter::Cga | Adapter::Hercules | Adapter::Tandy | Adapter::Pcjr) {
        // The PC BIOS keeps neither the rows and the character height
        // (0484h-0486h) nor the EGA's and VGA's information (0487h-048Ah),
        // and there is no video BIOS ROM at C000h.
        for addr in 0x0484..=0x048A {
            bus.write_8(addr, 0);
        }
        bus.write_rom(0xC0000, &[0xFF; 3]);
        bus.load_bytes(0xC001E, &[0xFF; 7]);
        // Without the modes and memory of a Super VGA that was here.
        bus.fit_vesa();
        install_fonts(bus);
        return;
    }
    // 0484h and 0485h: 25 rows of the text font (8x14 on the EGA's 350
    // lines, 8x16 on the VGA's 400).
    let ega = setup.adapter == Adapter::Ega;
    // An EGA's switches for an Enhanced Color Display, or for the IBM
    // Monochrome Display (1011); the VGA reads its monitor instead.
    bus.write_8(0x0484, 24);
    bus.write_16(0x0485, if ega { 14 } else { 16 });
    bus.write_16(0x0460, cursor_shape(setup.adapter, if ega { 14 } else { 16 }));
    bus.vga.switches = match (ega, mono) {
        (true, true) => 0b1011,
        (true, false) => 0b1001,
        _ => 0b0110,
    };
    if ega {
        // 0487h: bits 5-6 the memory (256 KB), bit 1 a monochrome monitor;
        // 0488h: the switches and the feature bits; the VGA's 0489h and
        // 048Ah are 0.
        bus.write_8(0x0487, if mono { 0x62 } else { 0x60 });
        bus.write_8(0x0488, 0xF0 | bus.vga.switches);
        bus.write_8(0x0489, 0x00);
        bus.write_8(0x048A, 0x00);
        // The EGA BIOS ROM: 16 KB (32 blocks), without the VGA's name.
        bus.write_rom(0xC0000, &[0x55, 0xAA, 0x20]);
        bus.load_bytes(0xC001E, b"IBM EGA");
        install_ril_version(bus);
        bus.fit_vesa();
        install_fonts(bus);
        return;
    }

    // 0487h: bits 5-6 the memory (11: 256 KB).
    bus.write_8(0x0487, 0x60);
    // 0488h: the EGA's switch settings and feature bits; 9 is an enhanced
    // colour display.
    bus.write_8(0x0488, 0x09);
    // 0489h: bit 0 the VGA is active; bits 7 and 4 the text modes'
    // scanlines (01: 400); bit 1 gray-scale summing and bit 2 a monochrome
    // monitor, which the BIOS sums the palettes it loads for; bit 3 no
    // palette loading.
    bus.write_8(0x0489, if mono { 0x17 } else { 0x11 });
    // 048Ah: the index of the VGA's entry in the display combination code
    // table (INT 10h AH=1Ah returns the code itself).
    bus.write_8(0x048A, 0x0B);

    // The video BIOS ROM: its signature and size (64 blocks of 512 bytes),
    // and the name that programs look for.
    bus.write_rom(0xC0000, &[0x55, 0xAA, 0x40]);
    bus.load_bytes(0xC001E, b"IBM VGA");
    install_ril_version(bus);
    // An S3's BIOS says which chip it is for.
    let s3 = setup.adapter.is_s3();
    let chip: &[u8; 10] = match setup.adapter {
        Adapter::S3 => b"S3 86C764\0",
        Adapter::S3Virge => b"S3 86C325\0",
        Adapter::S3VirgeVx => b"S3 86C988\0",
        _ => &[0; 10],
    };
    bus.write_rom(0xC003F, chip);
    // Tseng's BIOS names the company and the chip, which programs search
    // the ROM for.
    let tseng: &[u8; 32] = if setup.adapter.is_et4000() { b"Tseng Laboratories, Inc. ET4000\0" } else { &[0; 32] };
    bus.write_rom(0xC0050, tseng);
    // The Vérité's board description, for its BIOS's AX=158Dh.
    if setup.adapter.is_verite() {
        let (segment, offset) = crate::verite::BOARD_DATA;
        let (io, base) = (bus.verite.io_base(), bus.verite.bar0);
        let memory = super::vbe::VRAM_SIZE as u32;
        let data = crate::verite::board_data(memory, bus.verite.irq_line(), io, base);
        bus.write_rom(((segment as usize) << 4) + offset as usize, &data);
    }
    *bus.vbe.lfb_base = if s3 || setup.adapter.is_et4000() {
        None
    } else {
        Some(super::vbe::LFB_BASE as u32)
    };
    // A ToadForce comes and goes with its adapter: its memory is the
    // Super VGA's, and the frame buffer is where its BAR 1 is.
    bus.fit_toadforce();
    bus.fit_vesa();
    // A mach64's BIOS: its data in the ROM, the card as its POST leaves
    // it.
    if setup.adapter.is_mach64() {
        bus.mach64.rage2 = setup.adapter == Adapter::AtiRage2;
        bus.mach64.reset();
        crate::mach64::bios::install_rom(bus);
        crate::mach64::bios::post(bus);
        bus.mach64_moved();
    }
    install_fonts(bus);
}
