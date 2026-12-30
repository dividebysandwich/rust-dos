use crate::audio::play_sdl_beep;
use crate::cpu::Cpu;
use crate::video::adapter::Adapter;
use crate::video::bios::{self as video_bios, rom_pointer};
use crate::video::et4000;
use crate::video::{BDA_CURSOR_MODE, BDA_CURSOR_POS, VideoMode, pixels};
use iced_x86::Register;

mod ril;
mod state;

/// The size of the INT 10h AH=1Ch transfer buffer for the requested states.
pub(crate) fn video_state_buffer_size(states: u16) -> u32 {
    state::buffer_size(states)
}

/// Current number of text rows on the screen, read from BDA 0x0484.
/// Programs that load an 8x8 or 8x14 font via INT 10h AH=11h AL=12h change
/// this value to 43 or 50 rows; hard-coding 25 would make the renderer and
/// scroll logic ignore everything below the first 25 rows.
fn active_rows(cpu: &Cpu) -> u8 {
    cpu.bus.text_rows() as u8
}

/// The bytes of video memory a page of `mode` takes (BDA 044Ch).
fn page_size(mode: u8) -> u16 {
    match mode {
        0x00 | 0x01 => 0x0800,
        0x02 | 0x03 | 0x07 => 0x1000,
        0x04..=0x06 | 0x0E => 0x4000,
        // The Tandy's and PCjr's 16-colour and 640x200x4 modes, as DOSBox
        // has their BIOS keep them.
        0x08..=0x0A | 0x0D => 0x2000,
        0x0F | 0x10 => 0x8000,
        0x11 | 0x12 => 0xA000,
        _ => 0xFA00,
    }
}

/// The values of the CGA's Mode Control register (3D8h) the IBM BIOS sets
/// for modes 0-7, which it keeps in BDA 0465h.
const MODE_CONTROL: [u8; 8] = [0x2C, 0x28, 0x2D, 0x29, 0x2A, 0x2E, 0x1E, 0x29];

/// Whether the current mode is a text mode.
fn text_mode(cpu: &Cpu) -> bool {
    matches!(
        cpu.bus.video_mode,
        VideoMode::Text80x25
            | VideoMode::Text80x25Color
            | VideoMode::Text40x25
            | VideoMode::Text40x25Color
            | VideoMode::Mono80x25
    )
}

/// Whether the BIOS's character services write text although the
/// registers show graphics: the BIOS data area says a text mode, as a real
/// BIOS goes by, on an EGA or VGA that maps its memory at B8000h (or
/// B0000h). Windows 95's IO.SYS sets mode 3 there under its boot logo and
/// maps planes 0 and 1 at B8000h, so its messages go into the text screen
/// behind the logo, which its mode 3 set that keeps the memory shows.
fn text_behind_graphics(cpu: &Cpu) -> bool {
    cpu.bus.vga.adapter.ega_bios()
        && matches!(cpu.bus.read_8(0x0449) & 0x7F, 0x00..=0x03 | 0x07)
        && cpu.bus.vga.graphics_regs[0x06] & 0x0C != 0x04
        && pixels::graphics_mode(&cpu.bus)
}

/// Whether the BIOS draws characters as pixels.
pub(crate) fn char_graphics(cpu: &Cpu) -> bool {
    pixels::graphics_mode(&cpu.bus) && !text_behind_graphics(cpu)
}

/// Whether the BIOS writes characters to a text screen.
fn char_text(cpu: &Cpu) -> bool {
    text_mode(cpu) || text_behind_graphics(cpu)
}

/// The characters in a row of the current mode.
fn text_cols(cpu: &Cpu) -> usize {
    match cpu.bus.video_mode {
        VideoMode::Text40x25 | VideoMode::Text40x25Color => 40,
        _ if char_graphics(cpu) => pixels::cells(&cpu.bus).0,
        _ => cpu.bus.text_cols(),
    }
}

/// The VGA's display combination code (INT 10h AH=1Ah): 08h with a colour
/// monitor, 07h with a monochrome one.
fn display_combination(cpu: &Cpu) -> u8 {
    if cpu.bus.vga.mono_monitor { 0x07 } else { 0x08 }
}

/// Point an interrupt vector (INT 1Fh, 43h) at the far pointer `pointer`.
fn set_vector(cpu: &mut Cpu, vector: usize, pointer: u32) {
    cpu.bus.guest_write_16((vector * 4) as u32, pointer as u16);
    cpu.bus.guest_write_16((vector * 4 + 2) as u32, (pointer >> 16) as u16);
}

fn get_vector(cpu: &mut Cpu, vector: usize) -> (u16, u16) {
    (cpu.bus.guest_read_16((vector * 4 + 2) as u32), cpu.bus.guest_read_16((vector * 4) as u32))
}

/// The scanlines the text mode has, over which a font's rows go: the
/// EGA's 350, and on a VGA those its CRTC shows (see
/// `VgaCard::text_scanlines`): 400, 350 or 200 after a mode set, as
/// AH=12h BL=30h selected.
fn text_scanlines(cpu: &Cpu) -> u16 {
    if cpu.bus.vga.adapter == Adapter::Ega {
        return 350;
    }
    cpu.bus.vga.text_scanlines()
}

/// Take a font of `height` for the text mode: as many rows as fit in the
/// scanlines (at least one, though a program's CRTC may show fewer lines
/// than the font has), and a cursor at the bottom of the cell.
fn text_font(cpu: &mut Cpu, height: u16) {
    let rows = (text_scanlines(cpu) / height).max(1);
    cpu.bus.guest_write_8(0x0484, (rows - 1) as u8);
    cpu.bus.guest_write_16(0x0485, height);
    let cursor = match height {
        8 => 0x0607,
        14 => 0x0B0C,
        _ => 0x0D0E,
    };
    cpu.bus.guest_write_16(0x0460, cursor);
    // The CRTC's cursor in the new font's lines too.
    cpu.bus.vga.crtc_regs[0x0A] = (cursor >> 8) as u8;
    cpu.bus.vga.crtc_regs[0x0B] = cursor as u8;
    cpu.bus.vga.crtc_regs[0x09] = (cpu.bus.vga.crtc_regs[0x09] & 0xE0) | (height - 1) as u8;
    cpu.bus.vga.mark_dirty_full();
}

/// INT 10h AH=11h AL=00h-04h, and the glyphs of AL=10h-14h: load glyphs
/// into character map BL in plane 2, as an EGA's or VGA's BIOS does, which
/// the text modes draw with. AL=00h: CX of a program's own from ES:BP, BH
/// bytes each, from character DX on; AL=01h the ROM's 8x14 font, 02h its
/// 8x8, 04h its 8x16. AL=03h selects the maps (Character Map Select,
/// SR03) from BL. Under a booted system's V86 monitor (EMM386 or Windows)
/// the BIOS doesn't write the planes (see `mode_font`), and the text stays
/// in the ROM's fonts.
fn load_glyphs(cpu: &mut Cpu, function: u8) {
    if !cpu.bus.vga.adapter.ega_bios() || cpu.guest_v86() {
        return;
    }
    // Plane 2 holds no font yet: a state saved before rust-dos kept one
    // there, or the last mode set ran under a V86 monitor. The mode's ROM
    // font goes in first, as that mode set would have loaded it, so the
    // characters the program leaves alone keep the glyphs they show now.
    if function != 0x03 && !cpu.bus.vga.font_loaded {
        video_bios::load_text_font(&mut cpu.bus);
    }
    let bl = cpu.get_reg8(Register::BL);
    let map = bl & if cpu.bus.vga.adapter.vga_bios() { 7 } else { 3 };
    match function {
        0x00 => {
            let height = cpu.get_reg8(Register::BH) as usize;
            let count = (cpu.cx() as usize).min(256);
            let base = cpu.seg_cache(crate::cpu::Seg::ES).base;
            let bp = cpu.bp() as u32;
            let glyphs: Vec<u8> = (0..(count * height) as u32)
                .map(|i| {
                    cpu.bus
                        .guest_read_8(base.wrapping_add(bp.wrapping_add(i) & 0xFFFF))
                })
                .collect();
            cpu.bus
                .vga
                .load_font(map, cpu.dx() as usize, height, &glyphs);
        }
        0x01 | 0x02 | 0x04 => {
            let (font, height) = video_bios::rom_font(match function {
                0x01 => 14,
                0x02 => 8,
                _ => 16,
            });
            cpu.bus.vga.load_font(map, 0, height, font);
        }
        0x03 => {
            cpu.bus.vga.sequencer_regs[0x03] = bl & 0x3F;
            cpu.bus.vga.mark_dirty_full();
        }
        _ => {}
    }
}

/// Take a graphics font (INT 43h) of `height`, with the rows BL says: 0
/// DL of them, 1 14, 2 25, 3 43.
fn graphics_font(cpu: &mut Cpu, pointer: u32, height: u16) {
    set_vector(cpu, 0x43, pointer);
    cpu.bus.guest_write_16(0x0485, height);
    let rows = match cpu.get_reg8(Register::BL) {
        0 => cpu.get_reg8(Register::DL),
        1 => 14,
        2 => 25,
        3 => 43,
        _ => return,
    };
    cpu.bus.guest_write_8(0x0484, rows.saturating_sub(1));
}

/// The address of the character at (`col`, `row`) of text page `page`,
/// each page `page_size` (BDA 044Ch) bytes on from the last.
fn cell_addr(cpu: &mut Cpu, page: u8, col: usize, row: usize) -> usize {
    let (base, _, wrap) = cpu.bus.vga.text_window();
    let page_offset = page as usize * cpu.bus.guest_read_16(0x044C) as usize;
    base + ((page_offset + (row * text_cols(cpu) + col) * 2) & wrap)
}

/// Whether the teletype output can write what it may write: the BIOS
/// data area, and in a text mode the active page, as the machine's BIOS
/// data area describes them. False when a page of them isn't there (the
/// fault is kept for `exec::service_trap`), which a V86 monitor's video
/// driver keeps a machine in a window from to see its writes, so a service
/// can stop before it takes input it couldn't echo.
pub fn output_ready(cpu: &mut Cpu) -> bool {
    if !cpu.bus.guest_probe(0x0400, 0x100, true) {
        return false;
    }
    let mode = cpu.bus.guest_read_8(0x0449) & 0x7F;
    if !matches!(mode, 0x00..=0x03 | 0x07) {
        return true;
    }
    let base = if mode == 0x07 { 0xB0000 } else { 0xB8000 };
    let size = cpu.bus.guest_read_16(0x044C).clamp(2000, 0x8000) as u32;
    let start = active_page(cpu) as u32 * size;
    cpu.bus.guest_probe(base + start, size as usize, true)
}

/// The active display page (BDA 0462h).
fn active_page(cpu: &mut Cpu) -> u8 {
    cpu.bus.guest_read_8(0x0462)
}

/// Set Tseng's mode `mode` on an ET4000, in HiColor at `hicolor` bits (15
/// or 16) if given: its registers, the chip's and the DAC's, cleared
/// memory unless `keep`, and the BIOS data, as for a standard mode.
pub fn set_tseng_mode(cpu: &mut Cpu, mode: &et4000::TsengMode, keep: bool, hicolor: Option<u8>) {
    use et4000::Kind;
    let video_mode = match mode.kind {
        Kind::Text => VideoMode::Text80x25Color,
        Kind::Planar => VideoMode::Vga640x480,
        Kind::Packed => VideoMode::Graphics320x200,
    };
    let what = match (mode.kind, hicolor) {
        (Kind::Text, _) => format!("{}x{} text", mode.width / 8, mode.height / mode.char_height as u16),
        (Kind::Planar, _) => format!("{}x{}, 16 colours", mode.width, mode.height),
        (Kind::Packed, None) => format!("{}x{}, 256 colours", mode.width, mode.height),
        (Kind::Packed, Some(bits)) => format!("{}x{}, {} bits a pixel", mode.width, mode.height, bits),
    };
    cpu.bus.log_string(&format!("[BIOS] Switch to Tseng mode {:02X}h ({})", mode.number, what));
    cpu.bus.vbe.reset();
    cpu.bus.video_mode = video_mode;
    let vga = &mut cpu.bus.vga;
    vga.set_video_mode(video_mode);
    let regs = mode.registers(hicolor.is_some());
    vga.misc_output_reg = regs.misc;
    vga.crtc_regs = regs.crtc;
    match mode.kind {
        // Characters 8 dots wide.
        Kind::Text => vga.sequencer_regs[0x01] = 0x01,
        Kind::Planar => {}
        // A pixel a dot (Attribute Mode Control bit 6 off).
        Kind::Packed => vga.attribute_regs[0x10] = 0x01,
    }
    vga.et4000.program(&regs, hicolor.map_or(0, et4000::hicolor_command));
    vga.invalidate_timing();
    let (cols, rows) = (mode.width as usize / 8, (mode.height / mode.char_height as u16) as usize);
    if !keep {
        match mode.kind {
            Kind::Text => {
                for cell in vga.vram_text[..cols * rows * 2].chunks_mut(2) {
                    cell.copy_from_slice(&[0x20, 0x07]);
                }
            }
            _ => vga.vram_graphics.fill(0),
        }
    }
    vga.mark_dirty_full();
    tseng_bios_data(cpu, mode.number, mode.width, mode.height, mode.char_height);
    if mode.kind == Kind::Text {
        // Pages of the screen's size, rounded to 256 bytes.
        cpu.bus.guest_write_16(0x044C, ((cols * rows * 2).next_multiple_of(256)) as u16);
        let cursor = video_bios::cursor_shape(Adapter::Et4000, mode.char_height as u16);
        cpu.bus.guest_write_16(0x0460, cursor);
        mode_font(cpu);
    }
}

/// The text mode's font into plane 2 at a mode set, as an EGA's or VGA's
/// BIOS loads it (`video_bios::load_mode_font`). Under a booted system's
/// V86 monitor the BIOS doesn't write the planes: Windows keeps a DOS
/// box's planes itself, and the BIOS can't tell it from EMM386, whose
/// machine has the card's. That machine's text is drawn with the ROM's
/// fonts (#2063).
fn mode_font(cpu: &mut Cpu) {
    if cpu.guest_v86() {
        cpu.bus.vga.font_loaded = false;
    } else {
        video_bios::load_mode_font(&mut cpu.bus);
    }
}

/// Mode 13h in HiColor at `bits` (15 or 16): 320x200 at two bytes a pixel,
/// through 16-dot characters at twice the clock.
fn set_hicolor_13h(cpu: &mut Cpu, keep: bool, bits: u8) {
    set_mode(cpu, 0x13 | if keep { 0x80 } else { 0 });
    let vga = &mut cpu.bus.vga;
    // The 50 MHz clock (8): CR31 bit 6.
    let regs = et4000::TsengRegs {
        misc: vga.misc_output_reg,
        crtc: vga.crtc_regs,
        cr31: 0x40,
        cr34: 0x00,
        cr35: 0x00,
        cr3f: 0x00,
        atc16: 0x20,
    };
    vga.crtc_regs[0x13] = 0x50;
    vga.et4000.program(&regs, et4000::hicolor_command(bits));
    vga.invalidate_timing();
    vga.mark_dirty_full();
}

/// Set Tseng's mode `mode` in HiColor at `bits`; false if it has none.
pub fn set_hicolor_mode(cpu: &mut Cpu, mode: u8, bits: u8) -> bool {
    let keep = mode & 0x80 != 0;
    match mode & 0x7F {
        0x13 => set_hicolor_13h(cpu, keep, bits),
        number => match et4000::tseng_mode(number).filter(|m| m.has_hicolor()) {
            Some(tseng) => {
                cpu.bus.et4000_program_standard();
                set_cursor(cpu, 0, 0, 0);
                set_tseng_mode(cpu, tseng, keep, Some(bits));
            }
            None => return false,
        },
    }
    true
}

/// The BIOS data of a Tseng graphics mode: its number, the characters
/// across and the rows of `char_height` down, the font INT 43h points to.
fn tseng_bios_data(cpu: &mut Cpu, number: u8, width: u16, height: u16, char_height: u8) {
    cpu.bus.guest_write_8(0x0449, number);
    cpu.bus.guest_write_16(0x044A, width / 8);
    cpu.bus.guest_write_16(0x044C, 0);
    cpu.bus.guest_write_16(0x044E, 0);
    cpu.bus.guest_write_8(0x0462, 0);
    cpu.bus.guest_write_8(0x0484, (height / char_height as u16 - 1) as u8);
    cpu.bus.guest_write_16(0x0485, char_height as u16);
    let font = if char_height == 14 { video_bios::FONT_8X14 } else { video_bios::FONT_8X16 };
    set_vector(cpu, 0x43, rom_pointer(font));
}

/// INT 10h AX=10F0h-10F2h, Tseng's HiColor BIOS: AL=F0h sets mode BL in
/// 32K colours; F1h says which DAC there is (BL=1: a Sierra HiColor DAC);
/// F2h with BL=0 reads which HiColor (BL=0 none, 1 32K, 2 64K), and with
/// BL=1 or 2 switches the HiColor mode it is in to 32K or 64K colours.
/// AX=0010h on success.
fn tseng_hicolor(cpu: &mut Cpu) {
    let bl = cpu.get_reg8(Register::BL);
    match cpu.get_al() {
        0xF0 => {
            let before = mouse_screen(cpu);
            if set_hicolor_mode(cpu, bl, 15) {
                cpu.set_ax(0x0010);
                mode_set_for_mouse(cpu, before, false);
            }
        }
        0xF1 => {
            cpu.set_ax(0x0010);
            cpu.set_reg8(Register::BL, 0x01);
        }
        0xF2 => {
            let chip = &mut cpu.bus.vga.et4000;
            match (bl, chip.hicolor()) {
                (1 | 2, Some(_)) => {
                    chip.dac_command = et4000::hicolor_command(if bl == 2 { 16 } else { 15 });
                    cpu.bus.vga.mark_dirty_full();
                }
                (0, _) => {
                    let current = match chip.hicolor() {
                        Some(16) => 2,
                        Some(_) => 1,
                        None => 0,
                    };
                    cpu.set_reg8(Register::BL, current);
                }
                _ => {}
            }
            cpu.set_ax(0x0010);
        }
        _ => {}
    }
}

/// A standard mode by its number, and its name.
fn standard_mode(mode: u8) -> Option<(VideoMode, &'static str)> {
    match mode {
        0x00 => Some((VideoMode::Text40x25, "Text Mode (40x25)")),
        0x01 => Some((VideoMode::Text40x25Color, "Text Mode (40x25 Color)")),
        0x02 => Some((VideoMode::Text80x25, "Text Mode (80x25)")),
        0x03 => Some((VideoMode::Text80x25Color, "Text Mode (80x25 Color)")),
        0x04 => Some((VideoMode::Cga320x200Color, "CGA Graphics Mode (320x200 Color)")),
        0x05 => Some((VideoMode::Cga320x200, "CGA Graphics Mode (320x200)")),
        0x06 => Some((VideoMode::Cga640x200, "CGA Graphics Mode (640x200)")),
        0x07 => Some((VideoMode::Mono80x25, "Monochrome Text Mode (80x25)")),
        0x08 => Some((VideoMode::Tandy160x200x16, "Tandy/PCjr Graphics Mode (160x200 16-color)")),
        0x09 => Some((VideoMode::Tandy320x200x16, "Tandy/PCjr Graphics Mode (320x200 16-color)")),
        0x0A => Some((VideoMode::Tandy640x200x4, "Tandy/PCjr Graphics Mode (640x200 4-color)")),
        0x0D => Some((VideoMode::Ega320x200, "EGA Graphics Mode (320x200 16-color)")),
        0x0E => Some((VideoMode::Ega640x200, "EGA Graphics Mode (640x200 16-color)")),
        0x0F => Some((VideoMode::Ega640x350Mono, "EGA Graphics Mode (640x350 monochrome)")),
        0x10 => Some((VideoMode::Ega640x350, "EGA Graphics Mode (640x350 16-color)")),
        0x11 => Some((VideoMode::Vga640x480Mono, "VGA Graphics Mode (640x480 2-color)")),
        0x12 => Some((VideoMode::Vga640x480, "VGA Graphics Mode (640x480 16-color)")),
        0x13 => Some((VideoMode::Graphics320x200, "Graphics Mode (320x200)")),
        _ => None,
    }
}

/// The cursor lines an EGA's or VGA's BIOS gives the CRTC for the shape
/// `first` to `last` a program asks for (AH=01h): unless the BIOS data
/// area's video control byte (0487h) turns it off, a CGA's shape (in 8
/// lines) as the same one in the font's lines (0485h). DOSBox-X's
/// `INT10_SetCursorShape`, after IBM's VGA BIOS (int10_char.cpp, under the
/// GPL 2.0 or later: Copyright (C) 2002-2021 The DOSBox Team).
fn emulated_cursor(cpu: &mut Cpu, mut first: u8, mut last: u8) -> (u8, u8) {
    let control = cpu.bus.guest_read_8(0x0487);
    if control & 0x08 != 0 {
        return (first, last);
    }
    // Invisible, CGA style.
    if first & 0x60 == 0x20 {
        return (0x3E, 0x00);
    }
    if control & 0x01 != 0 || first & 0xE0 != 0 || last & 0xE0 != 0 {
        return (first, last);
    }
    let height = cpu.bus.guest_read_8(0x0485).wrapping_sub(1);
    if last < first {
        if last != 0 {
            first = last;
            last = height;
        }
    } else if (first | last) >= height || last != height.wrapping_sub(1) || first != height {
        if last <= 3 {
            return (first, last);
        }
        if first + 2 < last {
            if first > 2 {
                first = height.div_ceil(2);
            }
            last = height;
        } else {
            first = first.wrapping_sub(last).wrapping_add(height);
            last = height;
            if height > 0x0C {
                first = first.wrapping_sub(1);
                last -= 1;
            }
        }
    }
    (first, last)
}

/// Program the card as a machine's BIOS data area describes its display,
/// for a service to a DOS box whose display Windows keeps (the card shows
/// Windows' desktop): the standard registers of its mode (0449h) at the
/// scanlines AH=12h BL=30h selected (0489h), with the font's height
/// (0485h), the start of the active page (044Eh) and the cursor's shape
/// (0460h) and place (0450h).
pub fn assume_machine_display(cpu: &mut Cpu) {
    let number = cpu.bus.guest_read_8(0x0449) & 0x7F;
    let Some((mode, _)) = standard_mode(number) else {
        return;
    };
    let flags = cpu.bus.guest_read_8(0x0489);
    let lines = video_bios::text_lines(*cpu.bus.vga.adapter, number, flags);
    cpu.bus.toadforce_mode_set();
    cpu.bus.end_vesa_mode();
    cpu.bus.video_mode = mode;
    cpu.bus.vga.set_video_mode_lines(mode, lines);
    if text_mode(cpu) {
        let height = cpu.bus.guest_read_8(0x0485);
        if (1..=32).contains(&height) {
            let crtc = &mut cpu.bus.vga.crtc_regs;
            crtc[0x09] = (crtc[0x09] & 0xE0) | (height - 1);
        }
    }
    let offset = cpu.bus.guest_read_16(0x044E) as usize;
    let start = if text_mode(cpu) { offset / 2 } else { offset };
    cpu.bus.vga.crtc_regs[0x0C] = (start >> 8) as u8;
    cpu.bus.vga.crtc_regs[0x0D] = start as u8;
    let shape = cpu.bus.guest_read_16(BDA_CURSOR_MODE as u32);
    let (first, last) = emulated_cursor(cpu, (shape >> 8) as u8, shape as u8);
    cpu.bus.vga.crtc_regs[0x0A] = first;
    cpu.bus.vga.crtc_regs[0x0B] = last;
    let page = active_page(cpu);
    let (col, row) = get_cursor(cpu, page);
    set_cursor(cpu, col, row, page);
}

/// What the mouse driver compares across a mode set: the BIOS mode number,
/// the VBE mode if one is set, and the cursor's screen (`driver_screen`).
type MouseScreen = (u8, Option<u16>, (i32, i32));

fn mouse_screen(cpu: &mut Cpu) -> MouseScreen {
    let bios_mode = cpu.bus.guest_read_8(0x0449) & 0x7F;
    let vbe_mode = cpu.bus.vbe.mode.as_ref().map(|mode| mode.number);
    (bios_mode, vbe_mode, crate::mouse::driver_screen(&cpu.bus))
}

/// Tell the mouse driver a program set a video mode, as a driver hooking
/// INT 10h sees it (see `MouseState::video_mode_set`). `before` is the
/// screen before the call: when the mode and the screen are the same, the
/// program's range stays. `vesa`: the call was VBE function 02h with a
/// VESA mode number (100h and up).
fn mode_set_for_mouse(cpu: &mut Cpu, before: MouseScreen, vesa: bool) {
    use crate::mouse::ModeSet;
    let after = mouse_screen(cpu);
    let change = match (after == before, vesa) {
        (true, _) => ModeSet::Same,
        (false, true) => ModeSet::Vesa,
        (false, false) => ModeSet::Standard,
    };
    cpu.bus.mouse.video_mode_set(after.2, change);
    crate::mouse::update_mickey_scale(&mut cpu.bus);
}

/// INT 10h AH=00h: set the standard video mode AL (bit 7: keep the
/// contents of video memory). This also leaves a VESA mode.
pub fn set_mode(cpu: &mut Cpu, al: u8) {
    let keep = al & 0x80 != 0;
    // A monochrome adapter only has mode 7, whatever a program asks for.
    let mode = if cpu.bus.vga.adapter.mono_only() { 0x07 } else { al & 0x7F };
    // A mode the adapter doesn't have leaves the one it is in.
    if !cpu.bus.vga.setup().supports_mode(mode) {
        cpu.bus.log_string(&format!("[BIOS] Video mode {:02X} isn't on this adapter", mode));
        return;
    }
    // A ToadForce's own mode ends first, which brings back the Super
    // VGA's state as it was before it.
    cpu.bus.toadforce_mode_set();
    cpu.bus.end_vesa_mode();
    let adapter = *cpu.bus.vga.adapter;
    if adapter.is_s3() {
        cpu.bus.s3_program_standard();
    }
    if adapter.is_et4000() {
        cpu.bus.et4000_program_standard();
    }
    // A mach64's accelerator CRTC lets the VGA show the mode, and so does
    // a Vérité's own.
    cpu.bus.mach64_mode_set();
    cpu.bus.verite_mode_set();

    // Reset Cursor
    set_cursor(cpu, 0, 0, 0);

    if adapter.is_et4000()
        && let Some(tseng) = et4000::tseng_mode(mode)
    {
        return set_tseng_mode(cpu, tseng, keep, None);
    }

    // A VGA's text modes at the scanlines AH=12h BL=30h selected.
    let lines = video_bios::text_lines(adapter, mode, cpu.bus.guest_read_8(0x0489));
    let new_mode = standard_mode(mode);
    match new_mode {
        Some((new_mode, name)) => {
            cpu.bus.log_string(&format!("[BIOS] Switch to {}", name));
            cpu.bus.video_mode = new_mode;
            cpu.bus.vga.set_video_mode_lines(new_mode, lines);
        }
        None => {
            cpu.bus.log_string(&format!("[BIOS] Unsupported Video Mode {:02X}", mode));
            // Out of a VESA mode, at least into one there is.
            if cpu.bus.video_mode == VideoMode::Vesa {
                cpu.bus.video_mode = VideoMode::Text80x25Color;
                cpu.bus.vga.set_video_mode(VideoMode::Text80x25Color);
            }
        }
    }
    // A Banshee's own modes end; the VGA's registers make the picture,
    // its timing worked out from the ones the mode just set (the clock
    // select among them).
    cpu.bus.banshee_mode_set();

    // Clear the mode's memory, unless AL bit 7 asks to keep it: spaces in
    // light grey in the text modes, 0 in the graphics modes. The Tandy's
    // and PCjr's is the system memory the picture comes from.
    if !keep && adapter.gate_array() {
        let (base, size) = cpu.bus.vga.crt_range();
        if mode <= 0x03 {
            for addr in (base..base + size).step_by(2) {
                cpu.bus.guest_write_16((addr) as u32, 0x0720);
            }
        } else {
            cpu.bus.fill_ram(base..base + size, 0);
        }
    } else if !keep && cpu.guest_v86() {
        // Under a V86 monitor the BIOS clears the memory the machine has
        // where it maps it, on its way out (Windows gives a DOS box in a
        // window a copy of it, and maps it in a page at a time).
        let (segment, words, value) = match mode {
            0x00..=0x03 | 0x07 => ((cpu.bus.vga.text_window().0 >> 4) as u16, 0x4000, 0x0720),
            0x04..=0x06 => (0xB800, 0x2000, 0),
            _ => (0xA000, 0x8000, 0),
        };
        cpu.bus.port_accesses.push_back(crate::bios::PortAccess::Fill { segment, words, value });
    } else if !keep {
        let vga = &mut cpu.bus.vga;
        match mode {
            0x00..=0x03 | 0x07 => {
                for cell in vga.vram_text[..0x8000].chunks_mut(2) {
                    cell.copy_from_slice(&[0x20, 0x07]);
                }
            }
            0x04..=0x06 => vga.vram_text[..0x4000].fill(0),
            _ => vga.vram_graphics.fill(0),
        }
    }

    cpu.bus.vga.mark_dirty_full();
    cpu.bus.guest_write_8(0x0449, cpu.bus.video_mode as u8); // Update BDA Current Video Mode
    cpu.bus.guest_write_8(0x0462, 0); // Update BDA Active Page to 0
    cpu.bus.guest_write_16(0x044C, page_size(mode));
    cpu.bus.guest_write_16(0x044E, 0);
    // The CGA's mode and colour registers as its BIOS sets them: palette 1
    // at high intensity, and in mode 6 white on black.
    if let Some(&control) = MODE_CONTROL.get(mode as usize) {
        cpu.bus.guest_write_8(0x0465, control);
    }
    cpu.bus.guest_write_8(0x0466, if mode == 0x06 { 0x3F } else { 0x30 });
    if adapter.gate_array() {
        // The Tandy's and PCjr's registers as the mode set them: Mode
        // Control, Color Select and the CRT/processor page register.
        cpu.bus.guest_write_8(0x0465, cpu.bus.vga.cga_mode);
        cpu.bus.guest_write_8(0x0466, cpu.bus.vga.cga_color);
        cpu.bus.guest_write_8(0x048A, cpu.bus.vga.tandy.page);
    }
    let cols: u16 = match mode {
        0x08 => 20,
        0x00 | 0x01 | 0x04 | 0x05 | 0x09 => 40,
        0x13 => 40, // Mode 13h uses 40 columns text
        _ => 80,
    };
    cpu.bus.guest_write_16(0x044A, cols);

    // Update BDA 0x0484 (Rows on Screen minus 1) and 0x0485 (char height).
    // Mode set always resets the cell size to the mode's default.
    let (rows, char_height): (u8, u16) = match mode {
        // Text modes: 25 rows of the 8x14 font on an EGA; on a VGA of
        // the font of its scanlines, 8x16 at 400.
        0x00..=0x03 | 0x07 if cpu.bus.vga.adapter == Adapter::Ega => (24, 14),
        0x00..=0x03 | 0x07 => (24, video_bios::text_lines_font(lines)),
        // CGA 40-col graphics counts as 25 rows.
        0x04 | 0x05 => (24, 8),
        // CGA 640x200 2-color.
        0x06 => (24, 8),
        // EGA/VGA planar modes and 13h: treat as 25-row equivalents.
        0x0D | 0x0E => (24, 8),
        0x0F | 0x10 => (24, 14),
        0x11 | 0x12 => (29, 16), // 30 rows at 640x480
        0x13 => (24, 8),
        _ => (24, 16),
    };
    if mode <= 0x03 || mode == 0x07 {
        let height = if adapter.mono_only() { 14 } else { char_height };
        cpu.bus.guest_write_16(0x0460, video_bios::cursor_shape(adapter, height));
    }
    // A monochrome monitor's VGA sums the colours it loads to grey.
    if video_bios::gray_summing(&cpu.bus) {
        cpu.bus.vga.sum_to_gray(0..256);
    }
    // The CGA's BIOS keeps neither these nor the graphics font.
    if adapter.ega_bios() {
        cpu.bus.guest_write_8(0x0484, rows);
        cpu.bus.guest_write_16(0x0485, char_height);
        // The graphics modes draw characters with the font INT 43h points to.
        let (font, _) = video_bios::graphics_font(mode);
        set_vector(cpu, 0x43, rom_pointer(font));
    }
    mode_font(cpu);
    // A ToadForce counts the retraces of the mode's timing from here.
    cpu.bus.toadforce_retime();
}

/// INT 10h AH=05h AL=80h-83h on a Tandy or PCjr: 80h reads the page the
/// picture comes from into BH and the one the processor sees into BL, 81h
/// sets the processor's, 82h the picture's, 83h both. The PCjr returns
/// them all the same.
fn gate_array_pages(cpu: &mut Cpu) {
    let (al, bh, bl) = (cpu.get_al(), cpu.get_reg8(Register::BH), cpu.get_reg8(Register::BL));
    let mut page = cpu.bus.guest_read_8(0x048A);
    match al {
        0x80 => {
            cpu.set_reg8(Register::BH, page & 7);
            cpu.set_reg8(Register::BL, (page >> 3) & 7);
        }
        0x81 => page = (page & 0xC7) | (bl & 7) << 3,
        0x82 => page = (page & 0xF8) | (bh & 7),
        0x83 => page = (page & 0xC0) | (bh & 7) | (bl & 7) << 3,
        _ => {}
    }
    if cpu.bus.vga.adapter == Adapter::Pcjr {
        cpu.set_reg8(Register::BH, page & 7);
        cpu.set_reg8(Register::BL, (page >> 3) & 7);
    }
    cpu.bus.io_write(0x3DF, page);
    cpu.bus.guest_write_8(0x048A, page);
}

/// INT 10h AH=0Bh on a Tandy or PCjr: the Tandy has the CGA's Color Select
/// register, and in its 16-colour modes also takes the background into
/// palette register 0; the PCjr sets its palette registers: the background
/// (and the border), and mode 4's three colours or mode 6's one.
fn gate_array_color_select(cpu: &mut Cpu, bh: u8, bl: u8, select: u8) {
    let mode = cpu.bus.guest_read_8(0x0449);
    let graphics = !matches!(mode, 0x00..=0x03);
    let tandy = cpu.bus.vga.adapter == Adapter::Tandy;
    if tandy {
        cpu.bus.io_write(0x3D9, select);
    }
    let ga = &mut cpu.bus.vga.tandy;
    match bh {
        0x00 => {
            if !tandy || matches!(mode, 0x08 | 0x09) {
                ga.border = select & 0x0F;
                if graphics {
                    ga.palette[0] = select & 0x0F;
                }
            }
        }
        _ if tandy => {}
        _ => match mode {
            0x04 | 0x05 => {
                let colors = if bl & 1 != 0 { [0x03, 0x05, 0x0F] } else { [0x02, 0x04, 0x06] };
                ga.palette[1..4].copy_from_slice(&colors);
            }
            0x06 => ga.palette[1] = if bl & 1 != 0 { 0x0F } else { 0 },
            _ => {
                for (i, p) in ga.palette.iter_mut().enumerate().skip(1) {
                    *p = i as u8;
                }
            }
        },
    }
    cpu.bus.vga.mark_dirty_full();
}

/// INT 10h AH=10h AL=00h-02h on a Tandy or PCjr: a palette register, the
/// border, or all of them from ES:DX. The Tandy's 320x200 CGA modes take
/// their colours from the bright registers the Color Select register
/// picks, which AL=00h sets for colours 1-3; in 640x200x2 colour 1 is the
/// Color Select register's.
fn gate_array_palette_function(cpu: &mut Cpu) {
    let (al, bh, bl) = (cpu.get_al(), cpu.get_reg8(Register::BH), cpu.get_reg8(Register::BL));
    let tandy = cpu.bus.vga.adapter == Adapter::Tandy;
    let mode = cpu.bus.guest_read_8(0x0449);
    match al {
        0x00 => {
            let reg = match (tandy, mode, bl & 0x0F) {
                (true, 0x04 | 0x05, reg @ 1..=3) => {
                    reg * 2 + 8 + (cpu.bus.guest_read_8(0x0466) >> 5 & 1)
                }
                (true, 0x06, 1) => cpu.bus.vga.cga_color & 0x0F,
                (_, _, reg) => reg,
            };
            cpu.bus.vga.tandy.palette[reg as usize & 0x0F] = bh & 0x0F;
        }
        0x01 => cpu.bus.vga.tandy.border = bh,
        _ => {
            let addr = cpu.get_physical_addr(cpu.es(), cpu.dx());
            for i in 0..16 {
                cpu.bus.vga.tandy.palette[i] = cpu.bus.guest_read_8((addr + i) as u32) & 0x0F;
            }
            cpu.bus.vga.tandy.border = cpu.bus.guest_read_8((addr + 16) as u32);
        }
    }
    cpu.bus.vga.mark_dirty_full();
}

pub fn handle(cpu: &mut Cpu) {
    // The 3D BIOS of shutter glasses, for the VFX1 (AX=4ED0h, 4FD0h).
    if crate::vfx1::bios3d::handle(cpu) {
        return;
    }
    let ah = cpu.get_ah();
    let adapter = *cpu.bus.vga.adapter;

    // What the adapter's BIOS doesn't have returns with the registers as
    // they were, which is how programs tell the adapters apart: the VESA
    // extensions (AH=4Fh), the VGA's display combination code and state
    // information (AH=1Ah-1Ch), its DAC functions (AH=10h AL=07h and up)
    // and its scanline and other options (AH=12h BL=30h-36h).
    let vga_only = match ah {
        0x1A..=0x1C => true,
        0x10 => cpu.get_al() >= 0x07,
        0x12 => (0x30..=0x36).contains(&cpu.get_reg8(Register::BL)),
        _ => false,
    };
    // Before them, the EGA's palette registers, character generator and
    // configuration (AH=10h-12h), which a CGA's BIOS hasn't either.
    let ega_only = matches!(ah, 0x10..=0x12);
    // The Tandy's and PCjr's BIOS has AH=10h's palette registers and border
    // (AL=00h-02h), for their gate array.
    let gate_array_palette = ah == 0x10 && adapter.gate_array() && cpu.get_al() <= 0x02;
    if (vga_only && !adapter.vga_bios())
        || (ega_only && !adapter.ega_bios() && !gate_array_palette)
        || (ah == 0x4F && !adapter.has_vbe())
    {
        return;
    }
    // The EGA Register Interface, which the built-in mouse driver adds to
    // the EGA's and VGA's BIOS. A booted system has no built-in driver
    // (`bios::boot_ivt`), and its own mouse driver brings its own RIL.
    if adapter.ega_bios() && cpu.bus.boot.is_none() && ril::handle(cpu) {
        return;
    }

    match ah {
        // AH = 00h: Set Video Mode
        0x00 => {
            let before = mouse_screen(cpu);
            set_mode(cpu, cpu.get_al());
            mode_set_for_mouse(cpu, before, false);
        }

        // AH = 01h: Set Cursor Type
        0x01 => {
            let cx = cpu.cx();
            cpu.bus.guest_write_16(0x0460, cx);
            // The CRTC's Cursor Start and End, a CGA's shape made the
            // font's.
            if adapter.ega_bios() {
                let (first, last) = emulated_cursor(cpu, (cx >> 8) as u8, cx as u8);
                cpu.bus.vga.crtc_regs[0x0A] = first;
                cpu.bus.vga.crtc_regs[0x0B] = last;
            }
        }

        // AH = 02h: Set Cursor Position
        0x02 => {
            let page = cpu.get_reg8(Register::BH) as usize;
            let row = cpu.get_reg8(Register::DH);
            let col = cpu.get_reg8(Register::DL);

            set_cursor(cpu, col, row, page as u8);
        }

        // AH = 03h: Get Cursor Position
        0x03 => {
            let page = cpu.get_reg8(Register::BH) as usize;
            if page < 8 {
                let cursor_addr = 0x450 + (page * 2);
                let col = cpu.bus.guest_read_8((cursor_addr) as u32);
                let row = cpu.bus.guest_read_8((cursor_addr + 1) as u32);
                cpu.set_reg8(Register::DL, col);
                cpu.set_reg8(Register::DH, row);
                // Also return Cursor Mode (Start/End Scanlines)
                let cursor_shape = cpu.bus.guest_read_16((BDA_CURSOR_MODE) as u32);
                cpu.set_reg16(Register::CX, cursor_shape);
            }
        }

        // AH = 04h: Read Light Pen
        0x04 => {
            cpu.set_cx(0);
            cpu.set_dx(0);
        }

        // AH = 05h: Set Active Page. The CRTC shows the page from its
        // Start Address on, which counts characters in the text modes and
        // bytes of each plane in the 16-color ones.
        // AL=80h-83h on a Tandy or PCjr: read or set the pages the picture
        // comes from (BH) and the processor sees at B8000h (BL).
        0x05 if adapter.gate_array() && cpu.get_al() & 0x80 != 0 => gate_array_pages(cpu),
        0x05 => {
            let page = cpu.get_reg8(Register::AL);
            let offset = page as usize * cpu.bus.guest_read_16(0x044C) as usize;
            cpu.bus.guest_write_8(0x0462, page);
            cpu.bus.guest_write_16(0x044E, offset as u16);
            let start = if text_mode(cpu) { offset / 2 } else { offset };
            cpu.bus.vga.crtc_regs[0x0C] = (start >> 8) as u8;
            cpu.bus.vga.crtc_regs[0x0D] = start as u8;
            let (col, row) = get_cursor(cpu, page);
            set_cursor(cpu, col, row, page);
        }

        // AH = 06h: Scroll Up
        0x06 => {
            let lines = cpu.get_reg8(Register::AL);
            let attr = cpu.get_reg8(Register::BH);
            let row_start = cpu.get_reg8(Register::CH);
            let col_start = cpu.get_reg8(Register::CL);
            let row_end = cpu.get_reg8(Register::DH);
            let col_end = cpu.get_reg8(Register::DL);

            scroll_area(
                cpu, true, lines, attr, row_start, col_start, row_end, col_end,
            );
        }

        // AH = 07h: Scroll Down
        0x07 => {
            let lines = cpu.get_reg8(Register::AL);
            let attr = cpu.get_reg8(Register::BH);
            let row_start = cpu.get_reg8(Register::CH);
            let col_start = cpu.get_reg8(Register::CL);
            let row_end = cpu.get_reg8(Register::DH);
            let col_end = cpu.get_reg8(Register::DL);

            scroll_area(
                cpu, false, lines, attr, row_start, col_start, row_end, col_end,
            );
        }

        // AH = 08h: Read Character and Attribute at Cursor Position
        // BH = Page Number
        // Returns: AH = Attribute, AL = Character
        0x08 => {
            let page = cpu.get_reg8(Register::BH);
            let (col, row) = get_cursor(cpu, page);
            let (char_code, attr) = if char_graphics(cpu) {
                (pixels::read_char(&mut cpu.bus, page, col as usize, row as usize), 0)
            } else {
                read_char_at(cpu, col, row, page)
            };
            cpu.set_reg8(Register::AH, attr);
            cpu.set_reg8(Register::AL, char_code);
        }

        // AH = 0Ah: Write Character at Cursor Position, keeping the
        // attributes (in graphics modes in the colour BL).
        // AL = Char, BH = Page, BL = Color, CX = Count
        0x0A => {
            let char_code = cpu.get_al();
            let page = cpu.get_reg8(Register::BH);
            let color = cpu.get_reg8(Register::BL);
            let (col, row) = get_cursor(cpu, page);
            let cols = text_cols(cpu);
            for i in 0..cpu.cx() as usize {
                let (c, r) = ((col as usize + i) % cols, row as usize + (col as usize + i) / cols);
                if r < active_rows(cpu) as usize {
                    let attr = if char_graphics(cpu) {
                        color
                    } else {
                        read_page_char(cpu, page, c as u8, r as u8).1
                    };
                    write_page_char(cpu, page, c as u8, r as u8, char_code, attr);
                }
            }
        }

        // AH = 09h: Write Character and Attribute at Cursor Position
        // AL = Char, BH = Page, BL = Attribute, CX = Count
        0x09 => {
            let char_code = cpu.get_al();
            let page = cpu.get_reg8(Register::BH);
            let attr = cpu.get_reg8(Register::BL);
            let count = cpu.cx() as usize;

            let (col, row) = get_cursor(cpu, page);

            // Repeat char count times (without moving cursor)
            let cols = text_cols(cpu);
            for i in 0..count {
                // Determine VRAM offset
                // Note: DOS wraps to next line visually for this function, but doesn't scroll
                let temp_col = (col as usize + i) % cols;
                let temp_row = (row as usize) + (col as usize + i) / cols;

                if temp_row < active_rows(cpu) as usize {
                    write_page_char(cpu, page, temp_col as u8, temp_row as u8, char_code, attr);
                }
            }
        }

        // AH = 0Bh: Set Color Palette / Background Color
        // BH = 00h: Set Background/Border Color
        //      BL = Color Value (0-15 for Border, 0-31 for CGA Background)
        // BH = 01h: Set Palette (CGA 320x200 Mode 4/5 only)
        //      BL = Palette ID (0 or 1)
        // BDA 0466h keeps the CGA's Color Select register (3D9h): the
        // background in bits 0-3, the intensity of mode 4's colors in bit 4
        // and its palette in bit 5. An EGA or VGA sets its palette registers
        // to match: the border (11h), and in the CGA graphics modes the
        // background (0) and mode 4's three colors (1-3).
        0x0B => {
            let bh = cpu.get_reg8(Register::BH);
            let bl = cpu.get_reg8(Register::BL);
            let mut select = cpu.bus.guest_read_8(0x0466);
            match bh {
                0x00 => select = (select & 0xE0) | (bl & 0x1F),
                0x01 => select = (select & 0xDF) | if bl & 1 != 0 { 0x20 } else { 0 },
                _ => return,
            }
            cpu.bus.guest_write_8(0x0466, select);
            if cpu.bus.vga.adapter.gate_array() {
                gate_array_color_select(cpu, bh, bl, select);
                return;
            }
            if !cpu.bus.vga.adapter.ega_bios() {
                // A CGA has the register itself.
                cpu.bus.io_write(0x3D9, select);
                return;
            }
            let graphics = cpu.bus.guest_read_8(0x0449) > 3;
            let regs = &mut cpu.bus.vga.attribute_regs;
            if bh == 0x00 {
                // An RGBI color: intensity in bit 4 of a palette register.
                let color = (bl & 0x07) | (bl << 1 & 0x10);
                regs[0x11] = color;
                if graphics {
                    regs[0x00] = color;
                }
            }
            if graphics {
                let first = (select & 0x10) | 0x02 | (select >> 5 & 1);
                for (i, reg) in regs[1..=3].iter_mut().enumerate() {
                    *reg = first + 2 * i as u8;
                }
            }
            cpu.bus.vga.mark_dirty_full();
        }

        // AH = 0Eh: Teletype Output
        0x0E => {
            let char_code = cpu.get_reg8(Register::AL);
            if let Some(console) = cpu.host_console.as_mut() {
                console.write(&[char_code]);
            }
            // On the active page, as the IBM BIOS does whatever BH says.
            // In graphics modes BL is the character's colour.
            let page = active_page(cpu);
            let (mut col, mut row) = get_cursor(cpu, page);
            let cols = text_cols(cpu) as u8;
            let graphics = char_graphics(cpu);
            let color = cpu.get_reg8(Register::BL);

            match char_code {
                0x07 => play_sdl_beep(&mut cpu.bus), // Bell
                // Backspace: a column left, in column 0 none. The IBM BIOS
                // writes nothing, so the cell keeps its character and
                // attribute.
                0x08 => col = col.saturating_sub(1),
                0x0D => {
                    // CR
                    col = 0;
                }
                0x0A => {
                    // LF
                    row += 1;
                }
                _ => {
                    // Printable, in the attribute the cell has, 00h too
                    // (the IBM BIOS writes through AH=0Ah, which keeps
                    // it).
                    let attr = if graphics { color } else { read_page_char(cpu, page, col, row).1 };
                    write_page_char(cpu, page, col, row, char_code, attr);
                    col += 1;
                }
            }

            // Handle Line Wrapping
            if col >= cols {
                col = 0;
                row += 1;
            }

            // Handle Scrolling
            let rows = active_rows(cpu);
            if row >= rows {
                // Scroll entire screen up by 1 line.
                let fill = teletype_scroll_fill(cpu, page, col, cols, rows);
                scroll_area(cpu, true, 1, fill, 0, 0, rows - 1, cols - 1);
                row = rows - 1;
            }

            // Update Cursor (Sync BDA and Internal)
            set_cursor(cpu, col, row, page);
        }

        // AH = 0Fh: Get Video Mode
        0x0F => {
            // Probably safer to use current state from BDA
            let mode = cpu.bus.guest_read_8(0x0449);
            let cols = cpu.bus.guest_read_16(0x044A) as u8;
            let page = cpu.bus.guest_read_8(0x0462);

            cpu.set_reg8(Register::AL, mode);
            cpu.set_reg8(Register::AH, cols);
            cpu.set_reg8(Register::BH, page);

            //  match cpu.bus.video_mode {
            //     VideoMode::Text40x25 | VideoMode::Text40x25Color => {
            //         cpu.set_reg8(Register::AL, 0x01); // Mode 1
            //         cpu.set_reg8(Register::AH, 40);
            //     }
            //     VideoMode::Text80x25 | VideoMode::Text80x25Color => {
            //         cpu.set_reg8(Register::AL, 0x03); // Mode 3
            //         cpu.set_reg8(Register::AH, 80);
            //     }
            //     VideoMode::Cga320x200 | VideoMode::Cga320x200Color => {
            //         cpu.set_reg8(Register::AL, 0x04); // Mode 4
            //         cpu.set_reg8(Register::AH, 40);
            //     }
            //     VideoMode::Cga640x200 => {
            //         cpu.set_reg8(Register::AL, 0x06); // Mode 6
            //         cpu.set_reg8(Register::AH, 80);
            //     }
            //     VideoMode::Graphics320x200 => {
            //         cpu.set_reg8(Register::AL, 0x13); // Mode 13h
            //         cpu.set_reg8(Register::AH, 40);
            //     }
            // }
            // cpu.set_reg8(Register::BH, 0); // Page 0
        }

        // AH = 10h: Palette / Color Registers
        0x10 if adapter.gate_array() => gate_array_palette_function(cpu),
        0x10 if adapter.is_et4000() && cpu.get_al() >= 0xF0 => tseng_hicolor(cpu),
        0x10 => {
            let al = cpu.get_al();
            match al {
                0x00 => {
                    // Set Single Palette Register
                    // BL = Palette Register (0-15)
                    // BH = Color Value
                    let reg = (cpu.bx() & 0xFF) as u8 & 0x0F;
                    let val = (cpu.bx() >> 8) as u8;
                    cpu.bus.vga.attribute_regs[reg as usize] = val;
                    cpu.bus.vga.mark_dirty_full();
                }
                0x01 => {
                    // Set Overscan (Border) Color
                    let val = (cpu.bx() >> 8) as u8; // BH
                    cpu.bus.vga.attribute_regs[0x11] = val;
                    cpu.bus.vga.mark_dirty_full();
                }
                0x02 => {
                    // Set All Palette Registers + Overscan
                    // ES:DX points to 17 byte table (0-15 + Overscan)
                    let es = cpu.es();
                    let dx = cpu.dx();
                    let addr = cpu.get_physical_addr(es, dx);

                    for i in 0..16 {
                        let val = cpu.bus.guest_read_8((addr + i) as u32);
                        cpu.bus.vga.attribute_regs[i] = val;
                    }
                    let border = cpu.bus.guest_read_8((addr + 16) as u32);
                    cpu.bus.vga.attribute_regs[0x11] = border;
                    cpu.bus.vga.mark_dirty_full();
                }
                0x03 => {
                    // Toggle Blinking / Background Intensity
                    // BL = 0 -> Intensity (bit 7 of attribute = intense background)
                    // BL = 1 -> Blinking
                    let bl = cpu.get_reg8(Register::BL);
                    let mode = cpu.bus.vga.attribute_regs[0x10];
                    if bl == 0 {
                        cpu.bus.vga.attribute_regs[0x10] = mode & !0x08;
                    } else {
                        cpu.bus.vga.attribute_regs[0x10] = mode | 0x08;
                    }
                    cpu.bus.vga.mark_dirty_full();
                }
                0x07 => {
                    // Read Individual Palette Register
                    // BL = Register
                    // Return: BH = Value
                    let reg = (cpu.bx() & 0xFF) as u8 & 0x0F;
                    let val = cpu.bus.vga.attribute_regs[reg as usize];
                    cpu.set_reg8(Register::BH, val);
                }
                0x08 => {
                    // Read Overscan Color -> BH
                    let val = cpu.bus.vga.attribute_regs[0x11];
                    cpu.set_reg8(Register::BH, val);
                }
                0x09 => {
                    // Read All Palette Registers + Overscan
                    // ES:DX -> 17-byte buffer (16 palette + overscan)
                    let es = cpu.es();
                    let dx = cpu.dx();
                    let addr = cpu.get_physical_addr(es, dx);
                    for i in 0..16 {
                        let val = cpu.bus.vga.attribute_regs[i];
                        cpu.bus.guest_write_8((addr + i) as u32, val);
                    }
                    let border = cpu.bus.vga.attribute_regs[0x11];
                    cpu.bus.guest_write_8((addr + 16) as u32, border);
                }
                0x10 => {
                    // Set Individual DAC Register
                    // BX = Register (0-255)
                    // DH = Red, CH = Green, CL = Blue (each 6-bit, 0-63)
                    let idx = (cpu.bx() & 0xFF) as usize;
                    let mask = cpu.bus.vga.dac_value_mask();
                    let r = (cpu.dx() >> 8) as u8 & mask; // DH
                    let g = (cpu.cx() >> 8) as u8 & mask; // CH
                    let b = (cpu.cx() & 0xFF) as u8 & mask; // CL

                    let base = idx * 3;
                    if base + 2 < cpu.bus.vga.palette.len() {
                        cpu.bus.vga.palette[base] = r;
                        cpu.bus.vga.palette[base + 1] = g;
                        cpu.bus.vga.palette[base + 2] = b;
                        cpu.bus.vga.mark_dirty_full();
                    }
                    if video_bios::gray_summing(&cpu.bus) {
                        cpu.bus.vga.sum_to_gray(idx..idx + 1);
                    }
                }
                0x12 => {
                    // Set Block of DAC Registers
                    // BX = Starting register, CX = Count
                    // ES:DX -> table of (R,G,B) triplets (6-bit values each)
                    let start = (cpu.bx() & 0xFF) as usize;
                    let count = cpu.cx() as usize;
                    let es = cpu.es();
                    let dx = cpu.dx();
                    let addr = cpu.get_physical_addr(es, dx);

                    let mask = cpu.bus.vga.dac_value_mask();
                    for i in 0..count {
                        let base = (start + i) * 3;
                        if base + 2 >= cpu.bus.vga.palette.len() {
                            break;
                        }
                        let src = addr + i * 3;
                        cpu.bus.vga.palette[base] = cpu.bus.guest_read_8((src) as u32) & mask;
                        cpu.bus.vga.palette[base + 1] = cpu.bus.guest_read_8((src + 1) as u32) & mask;
                        cpu.bus.vga.palette[base + 2] = cpu.bus.guest_read_8((src + 2) as u32) & mask;
                    }
                    cpu.bus.vga.mark_dirty_full();
                    if video_bios::gray_summing(&cpu.bus) {
                        cpu.bus.vga.sum_to_gray(start..start + count);
                    }
                }
                0x13 => {
                    // Select Color Page
                    // BL = 0: Set Paging Mode (BH bit 0 selects 16 pages of 16 / 4 pages of 64)
                    // BL = 1: Set Page Number (BH = page)
                    let bl = cpu.get_reg8(Register::BL);
                    let bh = cpu.get_reg8(Register::BH);
                    if bl == 0 {
                        // Bit 7 of Mode Control Register (attr 0x10) = paging mode
                        let mode = cpu.bus.vga.attribute_regs[0x10];
                        cpu.bus.vga.attribute_regs[0x10] = (mode & !0x80) | ((bh & 1) << 7);
                    } else {
                        cpu.bus.vga.attribute_regs[0x14] = bh;
                    }
                    cpu.bus.vga.mark_dirty_full();
                }
                0x15 => {
                    // Read Individual DAC Register
                    // BX = Register
                    // Return: DH=Red, CH=Green, CL=Blue
                    let idx = (cpu.bx() & 0xFF) as usize;
                    let base = idx * 3;
                    if base + 2 < cpu.bus.vga.palette.len() {
                        let r = cpu.bus.vga.palette[base];
                        let g = cpu.bus.vga.palette[base + 1];
                        let b = cpu.bus.vga.palette[base + 2];
                        cpu.set_reg8(Register::DH, r);
                        cpu.set_reg8(Register::CH, g);
                        cpu.set_reg8(Register::CL, b);
                    }
                }
                0x17 => {
                    // Read Block of DAC Registers
                    // BX = Starting register, CX = Count
                    // ES:DX -> buffer to receive (R,G,B) triplets
                    let start = (cpu.bx() & 0xFF) as usize;
                    let count = cpu.cx() as usize;
                    let es = cpu.es();
                    let dx = cpu.dx();
                    let addr = cpu.get_physical_addr(es, dx);

                    for i in 0..count {
                        let base = (start + i) * 3;
                        if base + 2 >= cpu.bus.vga.palette.len() {
                            break;
                        }
                        let r = cpu.bus.vga.palette[base];
                        let g = cpu.bus.vga.palette[base + 1];
                        let b = cpu.bus.vga.palette[base + 2];
                        let dst = addr + i * 3;
                        cpu.bus.guest_write_8((dst) as u32, r);
                        cpu.bus.guest_write_8((dst + 1) as u32, g);
                        cpu.bus.guest_write_8((dst + 2) as u32, b);
                    }
                }
                0x18 => {
                    // Set PEL Mask
                    // BL = Mask
                    cpu.bus.vga.dac_mask = cpu.get_reg8(Register::BL);
                    cpu.bus.vga.mark_dirty_full();
                }
                0x19 => {
                    // Read PEL Mask -> BL
                    let mask = cpu.bus.vga.dac_mask;
                    cpu.set_reg8(Register::BL, mask);
                }
                0x1A => {
                    // Read Color Page State
                    // Returns: BH = current page, BL = paging mode (0=4x64, 1=16x16)
                    let mode = cpu.bus.vga.attribute_regs[0x10];
                    let page = cpu.bus.vga.attribute_regs[0x14];
                    cpu.set_reg8(Register::BH, page);
                    cpu.set_reg8(Register::BL, (mode >> 7) & 1);
                }
                0x1B => {
                    // Perform Gray-Scale Summing
                    // BX = starting register, CX = count
                    let start = (cpu.bx() & 0xFF) as usize;
                    let count = cpu.cx() as usize;
                    cpu.bus.vga.sum_to_gray(start..start + count);
                }
                _ => {
                    cpu.bus
                        .log_string(&format!("[BIOS] Unhandled INT 10h AH=10 AL={:02X}", al));
                }
            }
        }

        // AH = 11h: Character Generator
        0x11 => {
            let al = cpu.get_al();
            // A text font load (AL=10h-1Fh) can change the rows, and
            // CuteMouse treats it as a mode set: 80x50 gets 0-399.
            let before = (0x10..=0x1F).contains(&al).then(|| mouse_screen(cpu));
            match al {
                // AL=10h/11h/12h/14h: load a font (`load_glyphs`) and take
                // its height: as many rows as fit in the text mode's
                // scanlines (on a VGA's 400: 25 of 16, 28 of 14, 50 of 8).
                0x10 | 0x11 | 0x12 | 0x14 => {
                    let height = match al {
                        0x10 => (cpu.get_reg8(Register::BH) as u16).clamp(1, 32),
                        0x11 => 14,
                        0x12 => 8,
                        _ => 16,
                    };
                    if text_mode(cpu) {
                        load_glyphs(cpu, al & 0x0F);
                        text_font(cpu, height);
                    }
                }
                // AL=00h-04h load glyphs into the character generator
                // without changing the rows, and set its block specifier.
                0x00..=0x04 if text_mode(cpu) => load_glyphs(cpu, al),
                0x00..=0x04 => {}
                // AL=20h: the second half of the 8x8 font for the CGA
                // graphics modes (INT 1Fh) is at ES:BP.
                0x20 => {
                    let pointer = (cpu.es() as u32) << 16 | cpu.bp() as u32;
                    set_vector(cpu, 0x1F, pointer);
                }
                // AL=21h-24h: the graphics font (INT 43h): a program's own at
                // ES:BP with CX bytes a glyph, or the ROM's 8x14, 8x8 and
                // 8x16; BL gives the rows (see `graphics_font`).
                0x21 => {
                    let pointer = (cpu.es() as u32) << 16 | cpu.bp() as u32;
                    graphics_font(cpu, pointer, cpu.cx());
                }
                0x22 => graphics_font(cpu, rom_pointer(video_bios::FONT_8X14), 14),
                0x23 => graphics_font(cpu, rom_pointer(video_bios::FONT_8X8), 8),
                0x24 => graphics_font(cpu, rom_pointer(video_bios::FONT_8X16), 16),
                0x30 => {
                    // Get Font Information
                    // Returns:
                    //   ES:BP -> pointer to the requested font (selected by BH)
                    //   CX    = the height of the font on the screen (BDA
                    //           0485h), whichever font was asked for
                    //   DL    = CURRENT character rows on screen - 1
                    //           (NOT a property of the queried font — programs
                    //           like Norton Commander use DL as the authoritative
                    //           row count for the current mode. Returning the
                    //           queried font's implied row count here would make
                    //           NC draw its UI scaled to 50 rows even in 80x25.)
                    //
                    // BH = 0: Int 1Fh pointer (8x8, second half)
                    //      1: Int 43h pointer (the graphics font)
                    //      2: ROM 8x14 font
                    //      3: ROM 8x8 font (lo)
                    //      4: ROM 8x8 font (hi)
                    //      5: ROM 9x14 alternate font
                    //      6: ROM 8x16 font (VGA)
                    //      7: ROM 9x16 alternate font (VGA)
                    let current_rows_minus_1 = cpu.bus.guest_read_8(0x0484);
                    cpu.set_reg8(Register::DL, current_rows_minus_1);
                    let height = cpu.bus.guest_read_16(0x0485);
                    cpu.set_cx(height);
                    let rom = |offset| (video_bios::ROM_SEGMENT, offset);
                    let (segment, offset) = match cpu.get_reg8(Register::BH) {
                        0x00 => get_vector(cpu, 0x1F),
                        0x01 => get_vector(cpu, 0x43),
                        0x02 => rom(video_bios::FONT_8X14),
                        0x03 => rom(video_bios::FONT_8X8),
                        0x04 => rom(video_bios::FONT_8X8_HIGH),
                        0x05 => rom(video_bios::FONT_9X14),
                        0x07 => rom(video_bios::FONT_9X16),
                        _ => rom(video_bios::FONT_8X16),
                    };
                    cpu.set_es(segment);
                    cpu.set_bp(offset);
                }
                _ => {
                    cpu.bus
                        .log_string(&format!("[BIOS] Unhandled INT 10h AH=11h AL={:02X}", al));
                }
            }
            if let Some(before) = before {
                mode_set_for_mouse(cpu, before, false);
            }
        }

        // AH = 12h: Alternate Function Select
        // BL = 10h: Get Configuration (EGA/VGA)
        0x12 => {
            let bl = cpu.get_reg8(Register::BL);
            match bl {
                0x10 => {
                    // Get Configuration: BH 0 for a color CRTC at 3D4h, BL
                    // the memory (3: 256 KB), CL the switches and CH the
                    // feature bits, from BDA 0488h.
                    let switches = cpu.bus.guest_read_8(0x0488);
                    let mono = cpu.bus.guest_read_16(0x0463) == 0x3B4;
                    cpu.set_reg8(Register::BH, mono as u8);
                    cpu.set_reg8(Register::BL, 3);
                    cpu.set_reg8(Register::CL, switches & 0x0F);
                    cpu.set_reg8(Register::CH, switches >> 4);
                }
                0x20 => {
                    // Alternate Print Screen: the EGA's and VGA's BIOS
                    // point INT 05h at a print screen routine of their own,
                    // which prints the rows the screen has (43, 50) rather
                    // than 25, and return nothing. Rust-DOS's print screen
                    // is the BIOS's IRET, which prints nothing whatever the
                    // rows: INT 05h goes back to it, as a program that
                    // hooked it before loses its hook on a real card.
                    set_vector(cpu, 0x05, 0xF000_0000 | crate::bios::IRET_HANDLER as u32);
                }
                0x30 => {
                    // Select Scan Lines for the text modes' next mode set:
                    // AL 0 200, 1 350, 2 400, kept in BDA 0489h bits 7
                    // and 4 (10, 00, 01), which `set_mode` reads. The
                    // EGA switches in 0488h's low bits follow, as Bochs'
                    // VGABIOS and DOSBox set them: 8, CGA emulation, at
                    // 200 lines, and 9, the enhanced display, at 350 and
                    // 400. AH=12h BL=10h returns them in CL.
                    let al = cpu.get_al();
                    if al <= 2 {
                        let bits = [0x80, 0x00, 0x10][al as usize];
                        let flags = cpu.bus.guest_read_8(0x0489) & !0x90 | bits;
                        cpu.bus.guest_write_8(0x0489, flags);
                        let switch = if al == 0 { 0x08 } else { 0x09 };
                        let switches = cpu.bus.guest_read_8(0x0488) & 0xF0 | switch;
                        cpu.bus.guest_write_8(0x0488, switches);
                        cpu.set_reg8(Register::AL, 0x12);
                    }
                }
                0x33 => {
                    // Gray-Scale Summing: AL 0 on, 1 off, for the palettes
                    // the BIOS loads (BDA 0489h bit 1).
                    let flags = cpu.bus.guest_read_8(0x0489);
                    let flags = if cpu.get_al() == 0 { flags | 0x02 } else { flags & !0x02 };
                    cpu.bus.guest_write_8(0x0489, flags);
                    cpu.set_reg8(Register::AL, 0x12);
                }
                0x34 => {
                    // Cursor Emulation
                    cpu.set_reg8(Register::AL, 0x12); // Supported
                }
                0x36 => {
                    // Video Refresh Control: AL 0 turns the picture on, 1
                    // off, through the sequencer's Clocking Mode register
                    // (SR01) bit 5, Screen Off. Programs blank the screen
                    // with it while they redraw.
                    let al = cpu.get_al();
                    if al <= 1 {
                        let vga = &mut cpu.bus.vga;
                        vga.sequencer_regs[0x01] = (vga.sequencer_regs[0x01] & !0x20) | (al << 5);
                        vga.mark_dirty_full();
                        cpu.set_reg8(Register::AL, 0x12);
                    }
                }
                _ => {
                    cpu.bus
                        .log_string(&format!("[BIOS] Unhandled INT 10h AH=12h BL={:02X}", bl));
                }
            }
        }

        // AH = 13h: Write String
        // AL = Write Mode (0-3)
        // BH = Page Number
        // BL = Attribute (only if AL bit 1 is 0)
        // CX = Length of string
        // DX = Row (DH) / Column (DL)
        // ES:BP = Pointer to string
        0x13 => {
            let mode = cpu.get_al();
            let count = cpu.cx(); // CX is loop count
            let page = cpu.get_reg8(Register::BH);
            let attr = cpu.get_reg8(Register::BL);
            let start_row = cpu.get_reg8(Register::DH);
            let start_col = cpu.get_reg8(Register::DL);

            // Pointers
            let es = cpu.es();
            let bp = cpu.bp();

            // Decode Mode bits
            // Bit 0: Update cursor? (0=No, 1=Yes)
            // Bit 1: String contains attributes? (0=No, 1=Yes)
            let update_cursor = (mode & 0x01) != 0;
            let use_string_attr = (mode & 0x02) != 0;

            // Current simulation position (Start where user asked)
            let mut curr_col = start_col;
            let mut curr_row = start_row;

            for i in 0..count {
                // Fetch Data from Memory
                // If Mode 2/3, string is [Char, Attr, Char, Attr...]
                // If Mode 0/1, string is [Char, Char...] and we use BL for Attr
                let (char_code, char_attr) = if use_string_attr {
                    let offset = i.wrapping_mul(2);
                    let c = cpu
                        .bus
                        .read_8(cpu.get_physical_addr(es, bp.wrapping_add(offset)));
                    let a = cpu
                        .bus
                        .read_8(cpu.get_physical_addr(es, bp.wrapping_add(offset) + 1));
                    (c, a)
                } else {
                    let offset = i;
                    let c = cpu
                        .bus
                        .read_8(cpu.get_physical_addr(es, bp.wrapping_add(offset)));
                    (c, attr)
                };

                // BIOS AH=13h treats characters as Teletype (AH=0Eh), meaning
                // it processes CR, LF, BS, and Bell.
                match char_code {
                    0x0D => {
                        // Carriage Return
                        curr_col = 0;
                    }
                    0x0A => {
                        // Line Feed
                        curr_row += 1;
                    }
                    // Backspace: a column left, writing nothing, as AH=0Eh.
                    0x08 => curr_col = curr_col.saturating_sub(1),
                    0x07 => {
                        // Bell
                        play_sdl_beep(&mut cpu.bus);
                    }
                    _ => {
                        // Printable Character, on the page in BH, which
                        // needn't be the one shown.
                        write_page_char(cpu, page, curr_col, curr_row, char_code, char_attr);
                        curr_col += 1;
                    }
                }

                // Handle Line Wrapping
                let cols = text_cols(cpu) as u8;
                if curr_col >= cols {
                    curr_col = 0;
                    curr_row += 1;
                }

                // Handle Scrolling
                let rows = active_rows(cpu);
                if curr_row >= rows {
                    // Scroll active area up, through the teletype as the
                    // IBM BIOS does, in the attribute it reads.
                    let active = active_page(cpu);
                    let fill = teletype_scroll_fill(cpu, active, curr_col, cols, rows);
                    scroll_area(cpu, true, 1, fill, 0, 0, rows - 1, cols - 1);
                    curr_row = rows - 1;
                }
            }

            // If mode bit 0 is set, the actual BIOS cursor position has to be updated
            if update_cursor {
                set_cursor(cpu, curr_col, curr_row, page);
            }
        }

        // AH = 1Ah: Video Display Combination (VGA/MCGA) for detection
        0x1A => {
            let al = cpu.get_al();
            if al == 0x00 {
                // Get Display Combination Code
                // BL = Active Display (08 = VGA w/ Color Analog, 07 = VGA
                // w/ Monochrome Analog)
                // BH = Inactive Display (00 = None)
                cpu.set_reg8(Register::AL, 0x1A); // Function Supported
                cpu.set_reg8(Register::BL, display_combination(cpu));
                cpu.set_reg8(Register::BH, 0x00);
            } else {
                cpu.bus.log_string("[BIOS] Unhandled INT 10h AH=1Ah with AL != 00h");
            }
        }

        // AH = 1Bh: Get Video State Information
        // ES:DI points to 64-byte buffer
        0x1B => {
            let es = cpu.es();
            let di = cpu.di();
            let addr = cpu.get_physical_addr(es, di);

            // Clear buffer (64 bytes)
            for i in 0..64 {
                cpu.bus.guest_write_8((addr + i) as u32, 0);
            }

            // Populate Fields

            // 00: Static Func Table. We point to F000:E000 (Dummy)
            // Storing Offset (E000) then Segment (F000)
            cpu.bus.guest_write_16((addr) as u32, 0xE000);
            cpu.bus.guest_write_16((addr + 2) as u32, 0xF000);

            // 04h-21h: the BIOS data area's video fields, 0449h-0466h,
            // copied as the IBM VGA BIOS does: the mode, columns, page size
            // and offset, the 8 pages' cursors, the cursor type, active
            // page, CRTC port and the 3x8h and 3x9h settings.
            for i in 0..0x1E {
                let byte = cpu.bus.guest_read_8(0x0449 + i);
                cpu.bus.guest_write_8(addr as u32 + 4 + i, byte);
            }

            // 22h: rows on screen; 23h: character height.
            let rows = cpu.bus.guest_read_8(0x0484).wrapping_add(1);
            cpu.bus.guest_write_8((addr + 0x22) as u32, rows);
            let height = cpu.bus.guest_read_16(0x0485);
            cpu.bus.guest_write_16((addr + 0x23) as u32, height);

            // 25: Active Display Combination Code (DCC)
            cpu.bus.guest_write_8((addr + 0x25) as u32, display_combination(cpu));

            // 26: Alternate DCC (00 = None)
            cpu.bus.guest_write_8((addr + 0x26) as u32, 0x00);

            // 27: Colors supported (Word)
            cpu.bus.guest_write_16((addr + 0x27) as u32, 16);

            // 29: Max Pages
            cpu.bus.guest_write_8((addr + 0x29) as u32, 8);

            // 2A: Scan Lines (0=200, 1=350, 2=400, 3=480). A text mode's
            // are the ones AH=12h BL=30h selected, or a program set in the
            // CRTC; a graphics mode's are fixed.
            let scan_code = match cpu.bus.guest_read_8(0x0449) & 0x7F {
                0x00..=0x03 | 0x07 => match cpu.bus.vga.text_scanlines() {
                    200 => 0,
                    350 => 1,
                    480 => 3,
                    _ => 2,
                },
                0x04..=0x06 | 0x0D | 0x0E | 0x13 => 0,
                0x0F | 0x10 => 1,
                0x11 | 0x12 => 3,
                _ => 2,
            };
            cpu.bus.guest_write_8((addr + 0x2A) as u32, scan_code);

            // 31: Video Mem (3=256K)
            cpu.bus.guest_write_8((addr + 0x31) as u32, 3);

            // Return Success
            cpu.set_reg8(Register::AL, 0x1B);
        }

        // AH = 1Ch: Save/Restore Video State
        0x1C => state::handle(cpu),

        // AH = 4Fh: VESA BIOS Extensions
        0x4F => {
            // Only function 02h sets a mode: the other calls (window
            // switches among them) skip the mouse's bookkeeping. A mode
            // number below 100h is a standard mode, set as AH=00h sets it,
            // and changes the range as AH=00h does.
            let before = (cpu.get_al() == 0x02).then(|| mouse_screen(cpu));
            let vesa = cpu.bx() & crate::video::vbe::MODE_NUMBER >= 0x100;
            super::vbe::handle(cpu);
            if let Some(before) = before
                && cpu.ax() == 0x004F
            {
                mode_set_for_mouse(cpu, before, vesa);
            }
        }
        0x15 if cpu.bus.verite() => crate::bus::verite_bios(cpu),
        0xA0 if cpu.bus.mach64() => crate::bus::mach64_bios(cpu),

        // AH = 0Ch: Write Graphics Pixel, in any standard graphics mode
        // AL = Color Value (bit 7: XOR it with the pixel's)
        // BH = Page Number
        // CX = Column (X)
        // DX = Row (Y)
        0x0C => {
            let (x, y, color) = (cpu.cx() as usize, cpu.dx() as usize, cpu.get_al());
            let page = cpu.get_reg8(Register::BH);
            pixels::put_pixel(&mut cpu.bus, page, x, y, color);
        }

        // AH = 0Dh: Read Graphics Pixel
        // BH = Page Number
        // CX = Column (X)
        // DX = Row (Y)
        // Returns: AL = Color Value
        0x0D => {
            let (x, y, page) = (cpu.cx() as usize, cpu.dx() as usize, cpu.get_reg8(Register::BH));
            let color = pixels::get_pixel(&mut cpu.bus, page, x, y);
            cpu.set_reg8(Register::AL, color);
        }

        0xEF => {
            // Hercules Graphics Card Functions
        }
        0x5F => {
            // Not sure what this is used for
        }

        _ => {
            let line = format!(
                "[BIOS] Unhandled INT 10h AH={:02X} (AX={:04X} BX={:04X} CX={:04X} DX={:04X})",
                cpu.get_ah(),
                cpu.ax(),
                cpu.bx(),
                cpu.cx(),
                cpu.dx()
            );
            cpu.bus.log_string(&line)
        }
    }
}

/// Sets the cursor position in the BDA and the CRTC
fn set_cursor(cpu: &mut Cpu, col: u8, row: u8, page: u8) {
    if page < 8 {
        // Update BDA (The Source of Truth for BIOS)
        let addr = BDA_CURSOR_POS + (page as usize * 2);
        cpu.bus.guest_write_8((addr) as u32, col);
        cpu.bus.guest_write_8((addr + 1) as u32, row);
        // The CRTC's cursor, for the page on the screen in a text mode:
        // its cell from the start of video memory (the page's start, BDA
        // 044Eh, counts bytes).
        if cpu.bus.vga.adapter.ega_bios() && text_mode(cpu) && page == active_page(cpu) {
            let start = cpu.bus.guest_read_16(0x044E) as usize / 2;
            let location = start + row as usize * text_cols(cpu) + col as usize;
            cpu.bus.vga.crtc_regs[0x0E] = (location >> 8) as u8;
            cpu.bus.vga.crtc_regs[0x0F] = location as u8;
        }
    }
}

/// Reads the cursor position from BDA
fn get_cursor(cpu: &mut Cpu, page: u8) -> (u8, u8) {
    if page < 8 {
        let addr = BDA_CURSOR_POS + (page as usize * 2);
        let col = cpu.bus.guest_read_8((addr) as u32);
        let row = cpu.bus.guest_read_8((addr + 1) as u32);
        (col, row)
    } else {
        (0, 0)
    }
}

/// Writes a character and attribute to the active page (text modes).
fn write_char_at(cpu: &mut Cpu, col: u8, row: u8, char_code: u8, attr: u8) {
    let page = active_page(cpu);
    write_page_char(cpu, page, col, row, char_code, attr);
}

/// Writes a character and attribute to text page `page`.
fn write_page_char(cpu: &mut Cpu, page: u8, col: u8, row: u8, char_code: u8, attr: u8) {
    if char_graphics(cpu) {
        // `attr` is the colour, XORed with bit 7.
        pixels::draw_char(&mut cpu.bus, page, col as usize, row as usize, char_code, attr);
        return;
    }
    if !char_text(cpu) {
        return;
    }
    let addr = cell_addr(cpu, page, col as usize, row as usize);
    cpu.bus.guest_write_8((addr) as u32, char_code);
    cpu.bus.guest_write_8((addr + 1) as u32, attr);
}

/// Reads a character and attribute from text page `page`.
fn read_page_char(cpu: &mut Cpu, page: u8, col: u8, row: u8) -> (u8, u8) {
    if !char_text(cpu) {
        return (0, 0);
    }
    let addr = cell_addr(cpu, page, col as usize, row as usize);
    (cpu.bus.guest_read_8((addr) as u32), cpu.bus.guest_read_8((addr + 1) as u32))
}

/// The attribute the teletype scrolls the screen up in when the cursor
/// passes the bottom row: in a text mode the one of the bottom row's cell
/// in the cursor's column, 00h too, as the IBM BIOS reads it with AH=08h
/// and passes it to AH=06h; colour 0 in a graphics mode.
fn teletype_scroll_fill(cpu: &mut Cpu, page: u8, col: u8, cols: u8, rows: u8) -> u8 {
    if char_graphics(cpu) {
        return 0;
    }
    read_page_char(cpu, page, col.min(cols - 1), rows - 1).1
}

/// Reads a character and attribute from VRAM (Text Mode)
fn read_char_at(cpu: &mut Cpu, col: u8, row: u8, page: u8) -> (u8, u8) {
    read_page_char(cpu, page, col, row)
}

/// Scroll the window from (`col_start`, `row_start`) to (`col_end`,
/// `row_end`) of the active page up or down by `lines` rows, filling the
/// rows that come in with `attr`: INT 10h AH=06h and AH=07h, and the
/// teletype output of AH=0Eh and AH=13h. A count of 0, or of the
/// window's height or more, clears the window.
#[allow(clippy::too_many_arguments)]
fn scroll_area(
    cpu: &mut Cpu,
    up: bool,
    lines: u8,
    attr: u8,
    row_start: u8,
    col_start: u8,
    row_end: u8,
    col_end: u8,
) {
    // Graphics modes scroll pixels, a character cell at a time, and fill
    // with the colour in `attr`.
    if char_graphics(cpu) {
        let (top, left, bottom, right) = (row_start as usize, col_start as usize, row_end as usize, col_end as usize);
        pixels::scroll(&mut cpu.bus, up, lines as usize, attr, top, left, bottom, right);
        return;
    }

    // Safety Clamps for Text Mode Logic
    let max_cols = text_cols(cpu);
    let page = active_page(cpu);

    // Safety Clamps. Use the BDA row count so scrolling respects 80x43/50.
    let rows = active_rows(cpu) as usize;
    let r_start = row_start as usize;
    let r_end = (row_end as usize).min(rows.saturating_sub(1));
    let c_start = col_start as usize;
    let c_end = (col_end as usize).min(max_cols - 1);
    if r_start > r_end || c_start > c_end {
        return;
    }
    // A count of 0, or of the window's height or more, clears the whole
    // window, and only the window changes (INT 10h AH=06h/07h).
    let window = r_end - r_start + 1;
    let count = if lines == 0 { window } else { (lines as usize).min(window) };

    if up {
        // Scroll Up (Copy Lower -> Upper)
        for r in r_start..r_end + 1 - count {
            for c in c_start..=c_end {
                let (val, at) = read_page_char(cpu, page, c as u8, (r + count) as u8);

                // Write to Dest
                write_char_at(cpu, c as u8, r as u8, val, at);
            }
        }
        // Clear new bottom lines
        let clear_start = r_end + 1 - count;
        for r in clear_start..=r_end {
            for c in c_start..=c_end {
                write_char_at(cpu, c as u8, r as u8, 0x20, attr);
            }
        }
    } else {
        // Scroll Down (Copy Upper -> Lower) - Iterate Reverse
        // Used by AH=07
        let effective_start = r_start + count;
        if effective_start <= r_end {
            for r in (effective_start..=r_end).rev() {
                for c in c_start..=c_end {
                    let (val, at) = read_page_char(cpu, page, c as u8, (r - count) as u8);

                    write_char_at(cpu, c as u8, r as u8, val, at);
                }
            }
        }
        // Clear top lines
        let clear_end = (r_start + count).min(r_end + 1);
        for r in r_start..clear_end {
            for c in c_start..=c_end {
                write_char_at(cpu, c as u8, r as u8, 0x20, attr);
            }
        }
    }
}
