//! The video BIOS and the VGA as programs see them: the BIOS data area's
//! video fields, display pages, which CRTC answers, and colours going
//! through the palette registers and the DAC in every mode.

use iced_x86::Register;
use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::{self, Frame, bios};
use std::path::PathBuf;

/// INT 10h with the given registers.
fn int10(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16, dx: u16) {
    cpu.set_ax(ax);
    cpu.set_reg16(Register::BX, bx);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
    int10::handle(cpu);
}

fn machine(mode: u8) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    int10(&mut cpu, mode as u16, 0, 0, 0);
    cpu
}

/// The picture, as the CRTC shows it after the next vertical retrace.
fn picture(cpu: &mut Cpu) -> Frame {
    cpu.bus.vga.latch_start_address();
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    cpu.bus.vga.mark_dirty_full();
    video::render_screen(&mut frame, &cpu.bus);
    frame
}

fn pixel(frame: &Frame, x: usize, y: usize) -> (u8, u8, u8) {
    let i = (y * frame.width as usize + x) * 4;
    (frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2])
}

/// The colours in a text cell (8x16 pixels at `col`, `row`).
fn cell_colors(frame: &Frame, col: usize, row: usize) -> Vec<(u8, u8, u8)> {
    let mut colors = Vec::new();
    for y in row * 16..(row + 1) * 16 {
        for x in col * 8..(col + 1) * 8 {
            let c = pixel(frame, x, y);
            if !colors.contains(&c) {
                colors.push(c);
            }
        }
    }
    colors
}

/// A DAC entry as 8-bit RGB.
fn dac(cpu: &Cpu, index: u8) -> (u8, u8, u8) {
    cpu.bus.vga.get_rgb(index)
}

#[test]
fn the_bda_has_the_page_size_and_offset() {
    let mut cpu = machine(0x03);
    assert_eq!(cpu.bus.read_16(0x044C), 0x1000);
    assert_eq!(cpu.bus.read_16(0x044E), 0);
    assert_eq!(cpu.bus.read_8(0x0465), 0x29);
    assert_eq!(cpu.bus.read_8(0x0466), 0x30);
    int10(&mut cpu, 0x0013, 0, 0, 0);
    assert_eq!(cpu.bus.read_16(0x044C), 0xFA00);
    int10(&mut cpu, 0x0006, 0, 0, 0);
    assert_eq!((cpu.bus.read_16(0x044C), cpu.bus.read_8(0x0466)), (0x4000, 0x3F));
}

#[test]
fn text_pages_show_from_the_start_address() {
    let mut cpu = machine(0x03);
    // 'A' on page 0 and 'B' on page 1, through the BIOS.
    int10(&mut cpu, 0x0941, 0x0007, 1, 0);
    int10(&mut cpu, 0x0200, 0x0100, 0, 0);
    int10(&mut cpu, 0x0942, 0x0107, 1, 0);
    assert_eq!(cpu.bus.read_8(0xB8000), b'A');
    assert_eq!(cpu.bus.read_8(0xB9000), b'B');

    int10(&mut cpu, 0x0501, 0, 0, 0);
    assert_eq!(cpu.bus.read_8(0x0462), 1);
    assert_eq!(cpu.bus.read_16(0x044E), 0x1000);
    assert_eq!((cpu.bus.vga.crtc_regs[0x0C], cpu.bus.vga.crtc_regs[0x0D]), (0x08, 0x00));
    let frame = picture(&mut cpu);
    assert_eq!(video::text::geometry(&cpu.bus).unwrap().start, 0x1000);
    assert!(cell_colors(&frame, 0, 0).contains(&(0xA8, 0xA8, 0xA8)), "page 1's B shows");

    // Teletype output goes to the active page.
    let mut cpu = machine(0x03);
    int10(&mut cpu, 0x0501, 0, 0, 0);
    int10(&mut cpu, 0x0E43, 0, 0, 0);
    assert_eq!(cpu.bus.read_8(0xB9000), b'C');
    assert_eq!(cpu.bus.read_8(0xB8000), 0x20);
}

#[test]
fn teletype_keeps_the_cells_attribute() {
    let mut cpu = machine(0x03);
    int10(&mut cpu, 0x0958, 0x001E, 1, 0); // 'X', yellow on blue
    int10(&mut cpu, 0x0E59, 0, 0, 0); // 'Y' over it
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB8001)), (b'Y', 0x1E));
}

/// Mode 3 with each row's cells holding a letter of its own ('A' for row
/// 0), attribute 1Eh, and 'Z' in the memory just past the 25th row.
fn lettered_rows() -> Box<Cpu> {
    let mut cpu = machine(0x03);
    for offset in 0..4096u32 {
        let row = (offset / 160) as u8;
        let byte = if offset % 2 == 1 { 0x1E } else { b'A' + row };
        cpu.bus.write_8(0xB8000 + offset as usize, byte);
    }
    cpu
}

/// The character and attribute at `col`, `row`.
fn cell(cpu: &Cpu, col: usize, row: usize) -> (u8, u8) {
    let at = 0xB8000 + row * 160 + col * 2;
    (cpu.bus.read_8(at), cpu.bus.read_8(at + 1))
}

/// The character and attribute in the first column of `row`.
fn row_start(cpu: &Cpu, row: usize) -> (u8, u8) {
    cell(cpu, 0, row)
}

#[test]
fn scrolling_by_the_windows_height_or_more_clears_only_the_window() {
    // AX=0619h over the 25-row screen: every row is cleared, none takes
    // the memory past the page.
    let mut cpu = lettered_rows();
    int10(&mut cpu, 0x0619, 0x0700, 0x0000, 0x184F);
    for row in 0..25 {
        assert_eq!(row_start(&cpu, row), (b' ', 0x07), "row {row}");
    }
    // Rows 10 to 12 scrolled up or down by 5: they are cleared, and the
    // rows around them stay.
    for ah in [0x06, 0x07] {
        let mut cpu = lettered_rows();
        int10(&mut cpu, ah << 8 | 5, 0x0700, 0x0A00, 0x0C4F);
        for row in 0..25 {
            let want = if (10..=12).contains(&row) {
                (b' ', 0x07)
            } else {
                (b'A' + row as u8, 0x1E)
            };
            assert_eq!(row_start(&cpu, row), want, "AH={ah:02X}h, row {row}");
        }
    }
    // Columns 5 to 9 of rows 10 to 12, up by 5: only those cells are
    // cleared, and the columns beside them and the rows above keep theirs.
    let mut cpu = lettered_rows();
    int10(&mut cpu, 0x0605, 0x0700, 0x0A05, 0x0C09);
    for row in 8..=13 {
        for col in 3..=11 {
            let want = if (10..=12).contains(&row) && (5..=9).contains(&col) {
                (b' ', 0x07)
            } else {
                (b'A' + row as u8, 0x1E)
            };
            assert_eq!(cell(&cpu, col, row), want, "row {row}, column {col}");
        }
    }
}

#[test]
fn scrolling_a_window_moves_its_rows_within_it() {
    // Rows 10 to 12 up by 1: 11 and 12 move up, 12 is cleared.
    let mut cpu = lettered_rows();
    int10(&mut cpu, 0x0601, 0x0700, 0x0A00, 0x0C4F);
    let rows: Vec<_> = (9..=13).map(|row| row_start(&cpu, row).0).collect();
    assert_eq!(rows, [b'J', b'L', b'M', b' ', b'N']);
    // And down by 2: 10 moves to 12, 10 and 11 are cleared.
    let mut cpu = lettered_rows();
    int10(&mut cpu, 0x0702, 0x0700, 0x0A00, 0x0C4F);
    let rows: Vec<_> = (9..=13).map(|row| row_start(&cpu, row).0).collect();
    assert_eq!(rows, [b'J', b' ', b' ', b'K', b'N']);
}

#[test]
fn teletype_backspace_moves_the_cursor_and_writes_nothing() {
    // 'X' in yellow on blue, then BS: the cursor goes back over it, and
    // the cell keeps its character and colour. In column 0 BS stays.
    let mut cpu = machine(0x03);
    int10(&mut cpu, 0x0E58, 0, 0, 0);
    cpu.bus.write_8(0xB8001, 0x1E);
    int10(&mut cpu, 0x0E08, 0, 0, 0);
    assert_eq!(cpu.bus.read_8(0x0450), 0, "the cursor's column");
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB8001)), (b'X', 0x1E));
    int10(&mut cpu, 0x0E08, 0, 0, 0);
    assert_eq!(cpu.bus.read_8(0x0450), 0, "column 0 stays");
    // AH=13h writes its string's BS the same way.
    int10(&mut cpu, 0x0E59, 0, 0, 0);
    cpu.bus.write_8(0x20000, 0x08);
    cpu.set_es(0x2000);
    cpu.set_reg16(Register::BP, 0);
    int10(&mut cpu, 0x1301, 0x0007, 1, 0x0001);
    assert_eq!(cpu.bus.read_8(0x0450), 0, "AH=13h's cursor");
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB8001)), (b'Y', 0x1E));
}

#[test]
fn teletype_keeps_an_attribute_of_00h() {
    // A cell cleared to black on black takes the character in black on
    // black: the IBM BIOS writes it through AH=0Ah.
    let mut cpu = machine(0x03);
    cpu.bus.write_8(0xB8001, 0x00);
    int10(&mut cpu, 0x0E41, 0, 0, 0);
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB8001)), (b'A', 0x00));
    // A line feed on the bottom row scrolls the screen up in the
    // attribute of the cell at the cursor there, 00h too, which the IBM
    // BIOS reads with AH=08h.
    let row_24 = 0xB8000 + 24 * 160;
    cpu.bus.write_8(row_24 + 1, 0x00);
    int10(&mut cpu, 0x0200, 0, 0, 0x1800);
    int10(&mut cpu, 0x0E0A, 0, 0, 0);
    assert_eq!(cpu.bus.read_8(0x0451), 24, "the cursor's row");
    assert_eq!(cpu.bus.read_8(row_24 + 1), 0x00);
    assert_eq!(cpu.bus.read_8(row_24 + 79 * 2 + 1), 0x00);
    // AH=13h's line feed scrolls through the teletype as well.
    cpu.bus.write_8(row_24 + 1, 0x1E);
    cpu.bus.write_8(0x20000, 0x0A);
    cpu.set_es(0x2000);
    cpu.set_reg16(Register::BP, 0);
    int10(&mut cpu, 0x1300, 0x0007, 1, 0x1800);
    assert_eq!(cpu.bus.read_8(row_24 + 79 * 2 + 1), 0x1E);
}

#[test]
fn the_shell_after_a_graphics_mode_has_light_grey_cells() {
    // A program ends in mode 13h, black on black left in the text
    // memory. The shell's text screen is blank in light grey, as a mode
    // set leaves it, so what the teletype writes there, keeping the
    // cell's attribute, shows.
    let mut cpu = machine(0x13);
    cpu.bus.vga.vram_text[..4].copy_from_slice(&[b'Z', 0x00, b'Z', 0x00]);
    cpu.load_shell();
    int10(&mut cpu, 0x0E41, 0, 0, 0);
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB8001)), (b'A', 0x07));
    assert_eq!((cpu.bus.read_8(0xB8002), cpu.bus.read_8(0xB8003)), (b' ', 0x07));
}

#[test]
fn a_colour_vga_has_no_crtc_at_3b4() {
    let mut cpu = machine(0x03);
    cpu.bus.io_write(0x3D4, 0x0E);
    assert_eq!(cpu.bus.io_read(0x3D5), cpu.bus.vga.crtc_regs[0x0E]);
    cpu.bus.io_write(0x3B4, 0x0F);
    assert_eq!(cpu.bus.io_read(0x3B5), 0xFF);
    assert_eq!(cpu.bus.io_read(0x3BA), 0xFF);
    // A monochrome mode's CRTC moves there (Miscellaneous Output bit 0).
    let misc = cpu.bus.vga.misc_output_reg;
    cpu.bus.io_write(0x3C2, misc & !1);
    cpu.bus.io_write(0x3B4, 0x0E);
    assert_eq!(cpu.bus.io_read(0x3B5), cpu.bus.vga.crtc_regs[0x0E]);
    assert_eq!(cpu.bus.io_read(0x3DA), 0xFF);
    assert_ne!(cpu.bus.io_read(0x3BA), 0xFF);
}

#[test]
fn the_index_registers_read_back() {
    let mut cpu = machine(0x12);
    for (port, index) in [(0x3C4, 0x02), (0x3CE, 0x08), (0x3D4, 0x0E)] {
        cpu.bus.io_write(port, index);
        assert_eq!(cpu.bus.io_read(port), index, "port {port:03X}");
    }
    // The attribute controller's, with the palette address source bit.
    cpu.bus.io_read(0x3DA);
    cpu.bus.io_write(0x3C0, 0x31);
    assert_eq!(cpu.bus.io_read(0x3C0), 0x31);
    // Saving the sequencer's index around a read of its registers, as
    // Windows' VDD does, leaves the next data write where it was going.
    cpu.bus.io_write(0x3C4, 0x02);
    let saved = cpu.bus.io_read(0x3C4);
    cpu.bus.io_write(0x3C4, 0x04);
    cpu.bus.io_read(0x3C5);
    cpu.bus.io_write(0x3C4, saved);
    cpu.bus.io_write(0x3C5, 0x0F);
    assert_eq!(cpu.bus.vga.sequencer_regs[2], 0x0F);
}

#[test]
fn a_saved_register_switch_reaches_the_next_retrace_exactly_once() {
    use rust_dos::savestate::machine as state;
    use rust_dos::video::VideoMode::{Text80x25Color, Vga640x480};

    let mut cpu = machine(0x12);
    cpu.bus.sync_display();
    let settled = state::save(&cpu);
    // Select text through the attribute controller while graphics is
    // still displayed. A save must leave the switch for the retrace.
    cpu.bus.io_read(0x3DA);
    cpu.bus.io_write(0x3C0, 0x10);
    cpu.bus.io_write(0x3C0, 0x0C);
    cpu.bus.io_write(0x3D4, 0x01);
    cpu.bus.io_write(0x3D5, 0x4F);
    let pending = state::save(&cpu);
    let advance = |cpu: &mut Cpu| {
        assert_eq!(cpu.bus.video_mode, Vga640x480);
        cpu.bus.clock.icount = cpu.bus.clock.icount_at_ms(25);
        cpu.bus.sync_display();
        assert_eq!(cpu.bus.video_mode, Text80x25Color);
        assert!(!cpu.bus.vga.mode_switched);
        cpu.bus.clock.icount = cpu.bus.clock.icount_at_ms(50);
        cpu.bus.sync_display();
        assert_eq!(cpu.bus.video_mode, Text80x25Color);
    };
    advance(&mut cpu);
    state::load(&mut cpu, &pending).unwrap();
    advance(&mut cpu);
    let mut fresh = machine(0x12);
    state::load(&mut fresh, &pending).unwrap();
    advance(&mut fresh);
    assert!(picture(&mut cpu).rgba == picture(&mut fresh).rgba);

    // A truncated load can consume the video sections before it
    // fails. The original pending change must still happen.
    state::load(&mut cpu, &pending).unwrap();
    assert!(state::load(&mut cpu, &settled[..settled.len() - 1]).is_err());
    advance(&mut cpu);

    // A settled save has the same layout as an older state. Loading
    // it over an unfinished switch must cancel that switch.
    state::load(&mut cpu, &pending).unwrap();
    assert!(cpu.bus.vga.mode_switched);
    state::load(&mut cpu, &settled).unwrap();
    assert!(!cpu.bus.vga.mode_switched);
    cpu.bus.clock.icount = cpu.bus.clock.icount_at_ms(25);
    cpu.bus.sync_display();
    assert_eq!(cpu.bus.video_mode, Vga640x480);
}

#[test]
fn a_missing_or_rejected_mode_marker_never_leaks_a_switch() {
    use rust_dos::savestate::{StateError, machine as state};
    use rust_dos::video::VideoMode::Vga640x480;

    let mut cpu = machine(0x12);
    cpu.bus.sync_display();
    let settled = state::save(&cpu);
    cpu.bus.io_read(0x3DA);
    cpu.bus.io_write(0x3C0, 0x10);
    cpu.bus.io_write(0x3C0, 0x0C);
    let (pending, parts) = state::save_parts(&cpu);
    let marker = parts.iter().find(|(name, _)| name == "VMSW").unwrap();
    let at = marker.1.start;
    let mut legacy = pending.clone();
    legacy.drain(marker.1.clone());

    // An older state captured between the register write and the
    // retrace cannot say that the change was pending. Its destination
    // must give the same answer whether or not a switch was waiting.
    for old in [&pending, &settled] {
        state::load(&mut cpu, old).unwrap();
        state::load(&mut cpu, &legacy).unwrap();
        cpu.bus.clock.icount = cpu.bus.clock.icount_at_ms(25);
        cpu.bus.sync_display();
        assert_eq!(cpu.bus.video_mode, Vga640x480);
    }

    state::load(&mut cpu, &settled).unwrap();
    let before = state::save(&cpu);
    let with_marker = pending.clone();
    let mut newer = pending;
    newer[at + 4..at + 6].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(
        state::load(&mut cpu, &newer),
        Err(StateError::Mismatch(_))
    ));
    assert!(state::save(&cpu) == before);
    // The marker holds nothing. One that says it does is refused, and
    // the machine keeps what it had. Its length ends its header.
    let mut filled = with_marker;
    filled[at + 6] = 1;
    filled.insert(marker.1.end, 0);
    assert!(matches!(
        state::load(&mut cpu, &filled),
        Err(StateError::Invalid(_))
    ));
    assert!(state::save(&cpu) == before);
    cpu.bus.clock.icount = cpu.bus.clock.icount_at_ms(25);
    cpu.bus.sync_display();
    assert_eq!(cpu.bus.video_mode, Vga640x480);
}

#[test]
fn text_and_graphics_switched_through_the_registers_show_at_the_retrace() {
    let mut cpu = machine(0x12);
    let attribute = |cpu: &mut Cpu, index: u8, value: u8| {
        cpu.bus.io_read(0x3DA);
        cpu.bus.io_write(0x3C0, index);
        cpu.bus.io_write(0x3C0, value);
    };
    // Text through the attribute controller, as Windows' VDD shows its
    // messages: the rest of the registers first, the mode at the retrace.
    attribute(&mut cpu, 0x10, 0x0C);
    cpu.bus.io_write(0x3D4, 0x01);
    cpu.bus.io_write(0x3D5, 0x4F);
    assert_eq!(cpu.bus.video_mode, video::VideoMode::Vga640x480);
    cpu.bus.settle_register_mode();
    assert_eq!(cpu.bus.video_mode, video::VideoMode::Text80x25Color);
    // And back to its 640x480.
    attribute(&mut cpu, 0x10, 0x01);
    cpu.bus.settle_register_mode();
    assert_eq!(cpu.bus.video_mode, video::VideoMode::Vga640x480);
    // Nothing switched, nothing changes: a program's own tweak of a
    // graphics mode stays what the BIOS set.
    let mut cpu = machine(0x10);
    cpu.bus.io_write(0x3D4, 0x12);
    cpu.bus.io_write(0x3D5, 0xDF);
    cpu.bus.settle_register_mode();
    assert_eq!(cpu.bus.video_mode, video::VideoMode::Ega640x350);
}

#[test]
fn text_colours_come_through_the_palette_registers_and_the_dac() {
    let mut cpu = machine(0x03);
    // Dark grey on black: palette register 8 holds 38h.
    int10(&mut cpu, 0x0941, 0x0008, 1, 0);
    let frame = picture(&mut cpu);
    assert!(cell_colors(&frame, 0, 0).contains(&dac(&cpu, 0x38)));
    assert_eq!(dac(&cpu, 0x38), (0x54, 0x54, 0x54));

    // A program changing DAC entry 38h changes the dark grey.
    cpu.bus.io_write(0x3C8, 0x38);
    for value in [0x3F, 0, 0] {
        cpu.bus.io_write(0x3C9, value);
    }
    let frame = picture(&mut cpu);
    assert!(cell_colors(&frame, 0, 0).contains(&(0xFC, 0, 0)));

    // Brown is palette register 6: DAC entry 14h.
    int10(&mut cpu, 0x0941, 0x0006, 1, 0);
    let frame = picture(&mut cpu);
    assert!(cell_colors(&frame, 0, 0).contains(&(0xA8, 0x54, 0)));
}

#[test]
fn blinking_characters_and_bright_backgrounds() {
    let mut cpu = machine(0x03);
    // Blinking light grey on blue.
    int10(&mut cpu, 0x0941, 0x0097, 1, 0);
    let blue = (0, 0, 0xA8);
    let grey = (0xA8, 0xA8, 0xA8);
    let frame = picture(&mut cpu);
    let colors = cell_colors(&frame, 0, 0);
    assert!(colors.contains(&grey) && colors.contains(&blue), "{:?}", colors);
    cpu.bus.vga.set_blink(false);
    assert_eq!(cell_colors(&picture(&mut cpu), 0, 0), [blue]);

    // With blinking off, bit 7 picks the bright background instead.
    int10(&mut cpu, 0x1003, 0x0000, 0, 0);
    let colors = cell_colors(&picture(&mut cpu), 0, 0);
    assert!(colors.contains(&grey) && colors.contains(&(0x54, 0x54, 0xFC)), "{:?}", colors);
}

#[test]
fn mode_4_takes_its_palette_from_int_10h_0bh() {
    let mut cpu = machine(0x04);
    // The BIOS starts with palette 1 at high intensity.
    assert_eq!(cpu.bus.vga.attribute_regs[1..4], [0x13, 0x15, 0x17]);
    // Pixels 0-3 in the first byte.
    cpu.bus.write_8(0xB8000, 0b00_01_10_11);
    let frame = picture(&mut cpu);
    assert_eq!(pixel(&frame, 2, 0), (0x54, 0xFC, 0xFC)); // bright cyan
    assert_eq!(pixel(&frame, 6, 0), (0xFC, 0xFC, 0xFC)); // bright white

    // Palette 0, a blue background at low intensity.
    int10(&mut cpu, 0x0B00, 0x0100, 0, 0);
    int10(&mut cpu, 0x0B00, 0x0001, 0, 0);
    assert_eq!(cpu.bus.vga.attribute_regs[0..4], [0x01, 0x02, 0x04, 0x06]);
    assert_eq!(cpu.bus.read_8(0x0466), 0x01);
    let frame = picture(&mut cpu);
    assert_eq!(pixel(&frame, 0, 0), (0, 0, 0xA8)); // background
    assert_eq!(pixel(&frame, 2, 0), (0, 0xA8, 0)); // green
    assert_eq!(pixel(&frame, 4, 0), (0xA8, 0, 0)); // red
    assert_eq!(pixel(&frame, 6, 0), (0xA8, 0x54, 0)); // brown

    // Bit 4 of the background brightens the three colors.
    int10(&mut cpu, 0x0B00, 0x0011, 0, 0);
    assert_eq!(cpu.bus.vga.attribute_regs[1..4], [0x12, 0x14, 0x16]);
}

#[test]
fn the_200_line_modes_have_a_cga_monitors_colours() {
    let mut cpu = machine(0x0D);
    // Palette registers 8-15 are the bright colours: 10h-17h.
    assert_eq!(cpu.bus.vga.attribute_regs[8..16], [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17]);
    // A pixel of each colour at x = colour: set/reset gives the colour,
    // the bit mask the pixel.
    let out = |cpu: &mut Cpu, port: u16, index: u8, value: u8| {
        cpu.bus.io_write(port, index);
        cpu.bus.io_write(port + 1, value);
    };
    out(&mut cpu, 0x3C4, 0x02, 0x0F);
    out(&mut cpu, 0x3CE, 0x01, 0x0F);
    for color in [6u8, 8, 14] {
        out(&mut cpu, 0x3CE, 0x00, color);
        out(&mut cpu, 0x3CE, 0x08, 0x80 >> (color % 8));
        let addr = 0xA0000 + color as usize / 8;
        cpu.bus.read_8(addr);
        cpu.bus.write_8(addr, 0xFF);
    }
    let frame = picture(&mut cpu);
    // 320 pixels drawn twice as wide.
    assert_eq!(pixel(&frame, 12, 0), (0xA8, 0x54, 0)); // brown
    assert_eq!(pixel(&frame, 16, 0), (0x54, 0x54, 0x54)); // dark grey
    assert_eq!(pixel(&frame, 28, 0), (0xFC, 0xFC, 0x54)); // yellow
}

#[test]
fn ega_configuration_reports_the_switches() {
    let mut cpu = machine(0x03);
    int10(&mut cpu, 0x1200, 0x0010, 0xFFFF, 0);
    assert_eq!(cpu.get_reg8(Register::BH), 0); // colour
    assert_eq!(cpu.get_reg8(Register::BL), 3); // 256 KB
    assert_eq!(cpu.get_reg8(Register::CL), cpu.bus.read_8(0x0488) & 0x0F);
    assert_eq!(cpu.get_reg8(Register::CH), cpu.bus.read_8(0x0488) >> 4);
}

/// The sequencer's Clocking Mode register (SR01), as a program reads it.
fn clocking_mode(cpu: &mut Cpu) -> u8 {
    cpu.bus.io_write(0x3C4, 0x01);
    cpu.bus.io_read(0x3C5)
}

#[test]
fn video_refresh_control_turns_the_screen_off_and_on() {
    // AH=12h BL=36h: AL=1 sets SR01's Screen Off bit, AL=0 clears it, and
    // AL comes back 12h, the function supported.
    let mut cpu = machine(0x12);
    let on = clocking_mode(&mut cpu);
    assert_eq!(on & 0x20, 0);
    int10(&mut cpu, 0x1201, 0x0036, 0, 0);
    assert_eq!(cpu.get_al(), 0x12);
    assert_eq!(clocking_mode(&mut cpu), on | 0x20);
    int10(&mut cpu, 0x1200, 0x0036, 0, 0);
    assert_eq!(cpu.get_al(), 0x12);
    assert_eq!(clocking_mode(&mut cpu), on);
}

/// The glyph of `ch` in a font of `height` at segment:offset.
fn glyph_at(cpu: &Cpu, segment: u16, offset: u16, ch: u8, height: usize) -> Vec<u8> {
    let base = ((segment as usize) << 4) + offset as usize + ch as usize * height;
    (0..height).map(|i| cpu.bus.read_8(base + i)).collect()
}

#[test]
fn the_rom_fonts_are_where_int_10h_says() {
    let mut cpu = machine(0x03);
    let fonts = [(2u16, 14usize, video::font_8x14()), (3, 8, video::font_8x8()), (6, 16, video::font_8x16())];
    for (bh, height, font) in fonts {
        int10(&mut cpu, 0x1130, bh << 8, 0, 0);
        let glyph = glyph_at(&cpu, cpu.es(), cpu.bp(), b'A', height);
        assert_eq!(glyph, font[b'A' as usize * height..(b'A' as usize + 1) * height], "BH={}", bh);
        assert_eq!(cpu.cx(), 16, "CX is the height of the font on the screen");
        assert_eq!(cpu.get_reg8(Register::DL), 24);
    }
    // The 8x8 font's second half, and INT 1Fh pointing at it.
    int10(&mut cpu, 0x1130, 0x0400, 0, 0);
    let high = (cpu.es(), cpu.bp());
    assert_eq!(glyph_at(&cpu, high.0, high.1, 0x00, 8), video::font_8x8()[0x80 * 8..0x81 * 8]);
    int10(&mut cpu, 0x1130, 0x0000, 0, 0);
    assert_eq!((cpu.es(), cpu.bp()), high);
    // The PC BIOS's 8x8 font at F000:FA6E.
    assert_eq!(glyph_at(&cpu, 0xF000, 0xFA6E, b'A', 8), [0x30, 0x78, 0xCC, 0xCC, 0xFC, 0xCC, 0xCC, 0x00]);
    // The 9-dot alternate glyphs: a character code, 14 bytes, ..., 0.
    int10(&mut cpu, 0x1130, 0x0500, 0, 0);
    assert_eq!(cpu.bus.read_8(((cpu.es() as usize) << 4) + cpu.bp() as usize), 0x1D);
}

#[test]
fn text_fonts_set_the_rows_that_fit() {
    let mut cpu = machine(0x03);
    for (al, rows, height) in [(0x12u8, 50u8, 8u16), (0x11, 28, 14), (0x14, 25, 16)] {
        int10(&mut cpu, 0x1100 | al as u16, 0, 0, 0);
        assert_eq!(cpu.bus.read_8(0x0484) + 1, rows, "AL={:02X}", al);
        assert_eq!(cpu.bus.read_16(0x0485), height);
        let geometry = video::text::geometry(&cpu.bus).unwrap();
        assert_eq!((geometry.rows, geometry.font_h), (rows as usize, height as usize));
    }
}

#[test]
fn the_bios_writes_text_in_graphics_modes() {
    // Mode 13h: teletype in colour BL, from the 8x8 graphics font.
    let mut cpu = machine(0x13);
    int10(&mut cpu, 0x0E41, 0x0004, 0, 0);
    let read = |cpu: &mut Cpu, x: u16, y: u16| {
        int10(cpu, 0x0D00, 0, x, y);
        cpu.get_al()
    };
    // The top row of 'A' is 00110000.
    assert_eq!((read(&mut cpu, 2, 0), read(&mut cpu, 3, 0), read(&mut cpu, 1, 0)), (4, 4, 0));
    assert_eq!(cpu.bus.read_8(0x0450), 1, "the cursor moved on");

    // Mode 4: AH=09h, and AH=08h reads the character back.
    let mut cpu = machine(0x04);
    int10(&mut cpu, 0x0941, 0x0003, 1, 0);
    assert_eq!(read(&mut cpu, 2, 0), 3);
    int10(&mut cpu, 0x0800, 0, 0, 0);
    assert_eq!(cpu.get_al(), b'A');

    // Mode 12h: the 8x16 font, in a plane colour. Row 2 of 'A' is 00010000.
    let mut cpu = machine(0x12);
    int10(&mut cpu, 0x0E41, 0x000F, 0, 0);
    assert_eq!((read(&mut cpu, 3, 2), read(&mut cpu, 2, 2)), (15, 0));
}

/// A machine in `mode` with the registers the probe in
/// `fixtures/probe-vga-int10-registers` sets before each call.
fn scrambled(mode: u8) -> Box<Cpu> {
    let mut cpu = machine(mode);
    cpu.bus.vga.sequencer_index = 0x00;
    cpu.bus.vga.sequencer_regs[2] = 0x08;
    cpu.bus.vga.graphics_index = 0x07;
    for (index, value) in [(0, 0x05), (1, 0x0A), (3, 0x1B), (4, 0x02), (5, 0x02), (8, 0x3C)] {
        cpu.bus.vga.graphics_regs[index] = value;
    }
    cpu
}

/// What the probe stores after each call: the sequencer's and the
/// graphics controller's index, the Map Mask, Set/Reset, Enable
/// Set/Reset, Data Rotate, Read Map Select, Mode and Bit Mask.
fn registers(cpu: &Cpu) -> [u8; 9] {
    let vga = &cpu.bus.vga;
    let gc = &vga.graphics_regs;
    [
        vga.sequencer_index,
        vga.graphics_index,
        vga.sequencer_regs[2],
        gc[0],
        gc[1],
        gc[3],
        gc[4],
        gc[5],
        gc[8],
    ]
}

/// What IBM's VGA BIOS left in the probe's results.txt.
const UNTOUCHED: [u8; 9] = [0x00, 0x07, 0x08, 0x05, 0x0A, 0x1B, 0x02, 0x02, 0x3C];
const CHARACTER: [u8; 9] = [0x02, 0x03, 0x0F, 0x05, 0x0A, 0x00, 0x02, 0x02, 0x3C];
const SCROLL: [u8; 9] = [0x02, 0x05, 0x0F, 0x05, 0x0A, 0x1B, 0x02, 0x00, 0x3C];
const CLEAR: [u8; 9] = [0x02, 0x07, 0x0F, 0x05, 0x0A, 0x1B, 0x02, 0x02, 0x3C];
/// The card keeps four bits of IBM's FFh in the Map Mask.
const PIXEL: [u8; 9] = [0x02, 0x08, 0x0F, 0x05, 0x0A, 0x00, 0x02, 0x02, 0xFF];
const READ_PIXEL: [u8; 9] = [0x00, 0x04, 0x08, 0x05, 0x0A, 0x1B, 0x03, 0x02, 0x3C];
const READ: [u8; 9] = [0x00, 0x05, 0x08, 0x05, 0x0A, 0x1B, 0x02, 0x00, 0x3C];

#[test]
fn planar_bios_calls_leave_the_registers_ibms_bios_leaves() {
    // The probe's tests 0-6, 8-16, 18, 36-42, 44-46, 56 and 57: the mode, AX,
    // BX, CX, DX and the registers after the call.
    #[rustfmt::skip]
    let calls = [
        (0x12, 0x0941, 0x0007, 1, 0, CHARACTER),
        (0x12, 0x0A41, 0x0007, 1, 0, CHARACTER),
        (0x12, 0x0E41, 0x0007, 0, 0, CHARACTER),
        (0x12, 0x0601, 0, 0, 0x1D4F, SCROLL),
        (0x12, 0x0701, 0, 0, 0x1D4F, SCROLL),
        (0x0D, 0x0941, 0x0007, 1, 0, CHARACTER),
        (0x0D, 0x0A41, 0x0007, 1, 0, CHARACTER),
        (0x0D, 0x0E41, 0x0007, 0, 0, CHARACTER),
        (0x0D, 0x0601, 0, 0, 0x1827, SCROLL),
        (0x0D, 0x0701, 0, 0, 0x1827, SCROLL),
        (0x0E, 0x0941, 0x0007, 1, 0, CHARACTER),
        (0x10, 0x0941, 0x0007, 1, 0, CHARACTER),
        (0x11, 0x0941, 0x0007, 1, 0, CHARACTER),
        (0x12, 0x0941, 0x0087, 1, 0, CHARACTER),
        (0x12, 0x0600, 0, 0, 0x1D4F, CLEAR),
        (0x12, 0x0E0D, 0x0007, 0, 0, UNTOUCHED),
        (0x12, 0x061E, 0, 0, 0x1D4F, CLEAR),
        (0x12, 0x061F, 0, 0, 0x1D4F, SCROLL),
        (0x12, 0x0700, 0, 0, 0x1D4F, CLEAR),
        (0x0D, 0x0600, 0, 0, 0x1827, CLEAR),
        (0x12, 0x0600, 0, 0x0101, 0x0505, CLEAR),
        (0x12, 0x0601, 0, 0, 0x004F, CLEAR),
        (0x12, 0x0701, 0, 0, 0x004F, CLEAR),
        (0x12, 0x0800, 0, 0, 0, READ),
        (0x0D, 0x0800, 0, 0, 0, READ),
        (0x12, 0x0601, 0, 0x0A00, 0x054F, SCROLL),
        (0x12, 0x0601, 0, 0x000A, 0x0505, SCROLL),
        (0x12, 0x0C0F, 0, 5, 5, PIXEL),
        (0x12, 0x0D00, 0, 5, 5, READ_PIXEL),
    ];
    for (mode, ax, bx, cx, dx, expected) in calls {
        let mut cpu = scrambled(mode);
        int10(&mut cpu, ax, bx, cx, dx);
        let call = format!("mode {mode:02X}h, AX={ax:04X}h, BX={bx:04X}h, DX={dx:04X}h");
        assert_eq!(registers(&cpu), expected, "{call}");
    }

    // Test 17, AH=13h.
    let mut cpu = scrambled(0x12);
    cpu.set_reg16(Register::ES, 0x2000);
    cpu.set_reg16(Register::BP, 0);
    cpu.bus.write_8(0x20000, b'A');
    int10(&mut cpu, 0x1301, 0x0007, 1, 0);
    assert_eq!(registers(&cpu), CHARACTER, "AH=13h");

    // Test 21, a line feed that scrolls.
    let mut cpu = scrambled(0x12);
    int10(&mut cpu, 0x0200, 0, 0, 0x1D00);
    int10(&mut cpu, 0x0E0A, 0x0007, 0, 0);
    assert_eq!(registers(&cpu), SCROLL, "a line feed on the bottom row");

    // Tests 19, 20, 58 and 59 in mode 13h. The CGA's modes have no planes
    // either.
    for mode in [0x04, 0x13] {
        for ax in [0x0941, 0x0601, 0x0800, 0x0C01, 0x0D00] {
            let mut cpu = scrambled(mode);
            let before = registers(&cpu);
            int10(&mut cpu, ax, 0, 1, 0x1827);
            assert_eq!(registers(&cpu), before, "mode {mode:02X}h, AX={ax:04X}h");
        }
    }
}

#[test]
fn planar_characters_and_pixels_go_to_the_page_in_bh() {
    // The probe's tests 7, 22-34 and 47-50: page `BH` starts at BH times
    // BDA 044Ch in 16 bits on every BIOS, whether the mode has that page
    // or not, and AH=0Eh draws on the page shown. The mode, the page
    // shown, AX, BX and where the first byte that isn't 0 is in plane 0.
    #[rustfmt::skip]
    let calls = [
        (0x0D, 0, 0x0941, 0x010F, 0x2000),
        (0x12, 0, 0x0941, 0x0007, 0x00A0),
        (0x12, 0, 0x0941, 0x0107, 0xA0A0),
        (0x12, 0, 0x0941, 0x0707, 0x60A0),
        (0x12, 0, 0x0A41, 0x0007, 0x00A0),
        (0x12, 0, 0x0A41, 0x0107, 0xA0A0),
        (0x12, 0, 0x0A41, 0x0707, 0x60A0),
        (0x10, 0, 0x0941, 0x0207, 0x00A0),
        (0x10, 0, 0x0A41, 0x0207, 0x00A0),
        (0x10, 0, 0x0941, 0x0107, 0x80A0),
        (0x0D, 0, 0x0A41, 0x0107, 0x2000),
        (0x0D, 0, 0x0E41, 0x0107, 0x0000),
        (0x0D, 1, 0x0E41, 0x0007, 0x2000),
        (0x0D, 0, 0x1301, 0x0107, 0x2000),
        (0x0D, 0, 0x0C0F, 0x0100, 0x2000),
        (0x12, 0, 0x0C0F, 0x0100, 0xA000),
        (0x12, 0, 0x0C0F, 0x0700, 0x6000),
        (0x12, 0, 0x1301, 0x0107, 0xA0A0),
    ];
    for (mode, shown, ax, bx, expected) in calls {
        let mut cpu = machine(mode);
        int10(&mut cpu, 0x0500 | shown, 0, 0, 0);
        cpu.set_reg16(Register::ES, 0x2000);
        cpu.set_reg16(Register::BP, 0);
        cpu.bus.write_8(0x20000, b'A');
        int10(&mut cpu, ax, bx, 1, 0);
        let first = (0..0x10000).find(|&at| cpu.bus.vga.vram_graphics[at] != 0);
        assert_eq!(first, Some(expected), "mode {mode:02X}h, AX={ax:04X}h, BX={bx:04X}h");
    }
}

#[test]
fn a_page_past_the_first_wraps_at_64_kb() {
    // The probe's test 54, also with an ET4000's bigger planes.
    for adapter in [Adapter::Svga, Adapter::Et4000] {
        let mut cpu = Cpu::new(PathBuf::from("."));
        bios::install(&mut cpu.bus, VideoSetup { adapter, ..Default::default() });
        int10(&mut cpu, 0x0012, 0, 0, 0);
        int10(&mut cpu, 0x0200, 0x0100, 0, 0x1C00);
        int10(&mut cpu, 0x0941, 0x0107, 1, 0);
        let first = cpu.bus.vga.vram_graphics.iter().position(|&b| b != 0);
        assert_eq!(first, Some(0x2CA0), "{adapter:?}");
    }
}

#[test]
fn planar_reads_and_text_strings_use_the_page_in_bh() {
    // The probe's tests 35 and 53: AH=08h.
    for mode in [0x0D, 0x12] {
        let mut cpu = machine(mode);
        int10(&mut cpu, 0x0941, 0x0107, 1, 0);
        int10(&mut cpu, 0x0800, 0x0100, 0, 0);
        assert_eq!(cpu.get_al(), b'A', "mode {mode:02X}h");
        int10(&mut cpu, 0x0800, 0x0000, 0, 0);
        assert_eq!(cpu.get_al(), 0, "mode {mode:02X}h");
    }
    // Test 51: AH=0Dh.
    let mut cpu = machine(0x0D);
    int10(&mut cpu, 0x0C0F, 0x0100, 0, 0);
    int10(&mut cpu, 0x0D00, 0x0100, 0, 0);
    assert_eq!(cpu.get_al(), 0x0F);
    int10(&mut cpu, 0x0D00, 0x0000, 0, 0);
    assert_eq!(cpu.get_al(), 0x00);
    // Test 52: AH=13h in a text mode.
    let mut cpu = machine(0x03);
    cpu.set_reg16(Register::ES, 0x2000);
    cpu.set_reg16(Register::BP, 0);
    cpu.bus.write_8(0x20000, b'A');
    int10(&mut cpu, 0x1301, 0x0107, 1, 0);
    assert_eq!((cpu.bus.read_8(0xB8000), cpu.bus.read_8(0xB9000)), (b' ', b'A'));
}

#[test]
fn graphics_pixels_xor_and_scroll() {
    let mut cpu = machine(0x12);
    int10(&mut cpu, 0x0C05, 0, 10, 20);
    int10(&mut cpu, 0x0C83, 0, 10, 20);
    int10(&mut cpu, 0x0D00, 0, 10, 20);
    assert_eq!(cpu.get_al(), 5 ^ 3);
    // In 256 colours bit 7 is part of the colour.
    let mut cpu = machine(0x13);
    int10(&mut cpu, 0x0C05, 0, 10, 20);
    int10(&mut cpu, 0x0C83, 0, 10, 20);
    int10(&mut cpu, 0x0D00, 0, 10, 20);
    assert_eq!(cpu.get_al(), 0x83);

    // A line feed on the last row scrolls the screen up a character row.
    int10(&mut cpu, 0x0C07, 0, 0, 8);
    int10(&mut cpu, 0x0200, 0, 0, 24 << 8);
    int10(&mut cpu, 0x0E0A, 0, 0, 0);
    int10(&mut cpu, 0x0D00, 0, 0, 0);
    assert_eq!(cpu.get_al(), 7);
    int10(&mut cpu, 0x0D00, 0, 0, 8);
    assert_eq!(cpu.get_al(), 0);

    // AH=06h clears a window in the fill colour.
    let mut cpu = machine(0x0D);
    int10(&mut cpu, 0x0600, 0x0200, 0, (24 << 8) | 39);
    int10(&mut cpu, 0x0D00, 0, 100, 100);
    assert_eq!(cpu.get_al(), 2);
}

#[test]
fn alternate_print_screen_points_int_05h_at_the_bios_s_routine() {
    // Ultima VIII's INSTALL selects it at startup: INT 10h AH=12h BL=20h
    // points INT 05h at the video BIOS's print screen, over a hook a
    // program left there, and returns nothing.
    let mut cpu = machine(0x03);
    let routine = (0xF000, rust_dos::bios::IRET_HANDLER);
    cpu.bus.write_16(0x14, 0x5678);
    cpu.bus.write_16(0x16, 0x1234);
    int10(&mut cpu, 0x1200, 0x0020, 0x1111, 0x2222);
    assert_eq!((cpu.bus.read_16(0x16), cpu.bus.read_16(0x14)), routine);
    assert_eq!(
        (cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()),
        (0x1200, 0x0020, 0x1111, 0x2222)
    );
}

#[test]
fn the_text_modes_map_the_memory_at_b8000h_alone() {
    // Mode 3 maps the VGA's memory at B8000h (GR06's Memory Map Select
    // 11b): A0000h reaches none of it. Ultima VIII's INSTALL keeps a
    // block of its own at A000:0000 there, which must not show.
    let mut cpu = machine(0x03);
    int10(&mut cpu, 0x0941, 0x0007, 1, 0);
    let screen: Vec<u8> = (0..16).map(|i| cpu.bus.read_8(0xB8000 + i)).collect();
    cpu.bus.write_32(0xA0000, 0x89AB_CDEF);
    for (i, &b) in b"C:\\0".iter().enumerate() {
        cpu.bus.write_8(0xA0004 + i, b);
    }
    cpu.bus.write_16(0xA0008, 0x1234);
    let after: Vec<u8> = (0..16).map(|i| cpu.bus.read_8(0xB8000 + i)).collect();
    assert_eq!(after, screen, "the text screen is as the BIOS left it");
    assert_eq!(cpu.bus.read_32(0xA0000), 0xFFFF_FFFF, "the open bus");
    assert_eq!(
        cell_colors(&picture(&mut cpu), 1, 0),
        [(0, 0, 0)],
        "the second cell stays blank"
    );

    // Mapped at A0000h (64 KB, as Windows' VDD maps it to read a text
    // screen through the planes), the planes are there in odd/even mode:
    // the character in plane 0, its attribute in plane 1.
    cpu.bus.io_write(0x3CE, 0x06);
    cpu.bus.io_write(0x3CF, 0x06);
    assert_eq!(cpu.bus.read_8(0xA0000), b'A');
    assert_eq!(cpu.bus.read_8(0xA0001), 0x07);
    cpu.bus.write_8(0xA0002, b'B');
    assert_eq!(cpu.bus.vga.vram_text[2], b'B');
}

#[test]
fn b0000h_and_b8000h_answer_only_where_gr06_maps_the_memory() {
    // Mode 13h maps 64 KB at A0000h (Memory Map Select 01b): B0000h and
    // B8000h reach nothing of the VGA. Writes go nowhere, reads find the
    // open bus.
    let mut cpu = machine(0x13);
    let text = cpu.bus.vga.vram_text.clone();
    cpu.bus.write_8(0xB8000, b'A');
    cpu.bus.write_16(0xB8010, 0x1234);
    cpu.bus.write_32(0xB0000, 0x89AB_CDEF);
    assert!(cpu.bus.vga.vram_text == text, "the text memory is as it was");
    assert_eq!(cpu.bus.read_8(0xB8000), 0xFF);
    assert_eq!(cpu.bus.read_16(0xB8010), 0xFFFF);
    assert_eq!(cpu.bus.read_32(0xB0000), 0xFFFF_FFFF);

    // Mode 3 (11b): the 32 KB at B8000h, and nothing at B0000h.
    let mut cpu = machine(0x03);
    cpu.bus.write_8(0xB8000, b'A');
    assert_eq!(cpu.bus.read_8(0xB8000), b'A');
    cpu.bus.write_8(0xB0000, 0x55);
    assert_eq!(cpu.bus.read_8(0xB0000), 0xFF);

    // The monochrome window (10b): B0000h, and nothing at B8000h.
    cpu.bus.io_write(0x3CE, 0x06);
    cpu.bus.io_write(0x3CF, 0x0A);
    cpu.bus.write_8(0xB0002, b'B');
    assert_eq!(cpu.bus.vga.vram_text[2], b'B');
    assert_eq!(cpu.bus.read_8(0xB0000), b'A');
    assert_eq!(cpu.bus.read_8(0xB8000), 0xFF);

    // 128 KB from A0000h (00b): B0000h-BFFFFh go on into the planes, the
    // offsets past 64 KB of the window.
    let mut cpu = machine(0x12);
    cpu.bus.io_write(0x3CE, 0x06);
    cpu.bus.io_write(0x3CF, 0x01);
    cpu.bus.write_8(0xB8005, 0x5A);
    assert_eq!(cpu.bus.read_8(0xB8005), 0x5A);
}
