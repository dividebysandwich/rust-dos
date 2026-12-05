//! The text cursor as the screen shows it: on an EGA or VGA, a shape set
//! in a CGA's 8 lines (INT 10h AH=01h, CX=0607h) is the same shape in the
//! font's lines, at the bottom of the cell, not lines 6 and 7 of 16.

use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::{self, Frame};
use std::path::PathBuf;

fn machine(adapter: Adapter) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("target/test_cursor"));
    video::bios::install(&mut cpu.bus, VideoSetup { adapter, ..Default::default() });
    cpu.load_shell();
    cpu
}

fn int10(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16) {
    cpu.set_ax(ax);
    cpu.set_reg16(iced_x86::Register::BX, bx);
    cpu.set_cx(cx);
    int10::handle(cpu);
}

/// The scanlines of the cell at the cursor (0, 0) the cursor lights.
fn cursor_lines(cpu: &Cpu) -> Vec<usize> {
    let geometry = video::text::geometry(&cpu.bus).unwrap();
    let mut frame = Frame::new(video::SCREEN_WIDTH, video::SCREEN_HEIGHT);
    video::overlay::draw_cursors(&mut frame, &cpu.bus, true);
    let width = frame.width as usize;
    let mut lines: Vec<usize> = (0..geometry.cell_h())
        .filter(|&y| frame.rgba[y * width * 4..y * width * 4 + 3] == [0xDD; 3])
        .map(|y| y / geometry.y_scale)
        .collect();
    lines.dedup();
    lines
}

#[test]
fn a_cga_shape_is_at_the_bottom_of_a_vga_cell() {
    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x0003, 0, 0);
    assert_eq!(cursor_lines(&cpu), vec![13, 14], "after a mode set");
    int10(&mut cpu, 0x0100, 0, 0x0607);
    assert_eq!(cursor_lines(&cpu), vec![13, 14], "the CGA's underline");
    int10(&mut cpu, 0x0100, 0, 0x0007);
    assert_eq!(cursor_lines(&cpu), (0..=15).collect::<Vec<_>>(), "the CGA's block");
    int10(&mut cpu, 0x0100, 0, 0x2000);
    assert_eq!(cursor_lines(&cpu), Vec::<usize>::new(), "hidden");
    // BDA 0460h keeps what was asked for.
    int10(&mut cpu, 0x0100, 0, 0x0607);
    assert_eq!(cpu.bus.read_16(0x0460), 0x0607);
}

#[test]
fn an_8_line_font_keeps_its_cursor_at_the_bottom() {
    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x0003, 0, 0);
    // AX=1112h: the 8x8 font, 50 rows.
    int10(&mut cpu, 0x1112, 0, 0);
    assert_eq!(cursor_lines(&cpu), vec![6, 7]);
    int10(&mut cpu, 0x0100, 0, 0x0607);
    assert_eq!(cursor_lines(&cpu), vec![6, 7]);
}

#[test]
fn the_ega_cell_is_14_lines() {
    let mut cpu = machine(Adapter::Ega);
    int10(&mut cpu, 0x0003, 0, 0);
    int10(&mut cpu, 0x0100, 0, 0x0607);
    assert_eq!(cursor_lines(&cpu), vec![11, 12]);
}

#[test]
fn the_cga_takes_the_shape_as_it_is() {
    let mut cpu = machine(Adapter::Cga);
    int10(&mut cpu, 0x0003, 0, 0);
    int10(&mut cpu, 0x0100, 0, 0x0607);
    assert_eq!(cursor_lines(&cpu), vec![6, 7]);
}

#[test]
fn the_prompt_starts_with_the_bottom_cursor() {
    let cpu = machine(Adapter::Vga);
    assert_eq!(cursor_lines(&cpu), vec![13, 14]);
}

/// The mouse driver's call AX with CX and DX.
fn int33(cpu: &mut Cpu, ax: u16, cx: u16, dx: u16) {
    cpu.set_ax(ax);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
    rust_dos::interrupts::int33::handle(cpu);
}

/// Define a crosshair as the mouse cursor (INT 33h AX=0009h): a cross
/// through row and column 7, its hot spot at its centre (7, 7), and the
/// screen kept elsewhere.
fn define_crosshair(cpu: &mut Cpu) {
    let screen: [u16; 16] = std::array::from_fn(|row| if row == 7 { 0x0000 } else { 0xFEFF });
    let cursor: [u16; 16] = std::array::from_fn(|row| if row == 7 { 0xFFFF } else { 0x0100 });
    for (i, word) in screen.iter().chain(&cursor).enumerate() {
        cpu.bus.write_16(0x2000 + i * 2, *word);
    }
    cpu.set_reg16(iced_x86::Register::ES, 0x0200);
    cpu.set_reg16(iced_x86::Register::BX, 7);
    int33(cpu, 0x0009, 7, 0x0000);
}

/// The mouse cursor's frame over a picture of 0x40 grey, and the frame's
/// width.
fn draw_mouse(cpu: &Cpu) -> (Frame, usize) {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    frame.rgba.fill(0x40);
    video::overlay::draw_cursors(&mut frame, &cpu.bus, false);
    (frame, width as usize)
}

fn pixel(frame: &Frame, width: usize, (x, y): (usize, usize)) -> Vec<u8> {
    let at = (y * width + x) * 4;
    frame.rgba[at..at + 3].to_vec()
}

#[test]
fn the_mouse_cursor_a_program_defines_shows_at_its_hot_spot() {
    // Mode 12h, a crosshair whose hot spot is its centre (7, 7), at
    // (100, 100): the cross's pixels are white around that point, and the
    // rest of the bitmap keeps the picture under it.
    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x0012, 0, 0);
    int33(&mut cpu, 0x0000, 0, 0);
    define_crosshair(&mut cpu);
    int33(&mut cpu, 0x0004, 100, 100);
    int33(&mut cpu, 0x0001, 0, 0);

    assert_eq!(video::frame_size(&cpu.bus), (640, 480));
    let (frame, width) = draw_mouse(&cpu);
    for at in [(100, 100), (93, 100), (108, 100), (100, 93), (100, 108)] {
        assert_eq!(pixel(&frame, width, at), [0xFF; 3], "the cross at {at:?}");
    }
    for at in [(94, 94), (106, 106), (92, 100), (100, 92)] {
        assert_eq!(pixel(&frame, width, at), [0x40; 3], "the picture at {at:?}");
    }
}

#[test]
fn the_defined_mouse_cursor_takes_the_mode_s_pixels() {
    // Mode 13h, whose frame doubles each pixel each way: the crosshair is
    // 16 of the mode's pixels across, 32 of the frame's, with its hot spot
    // (7, 7) at the cursor's position, (100, 100) in the mode's pixels
    // (the driver's x is 200 there) and (200, 200) in the frame's.
    let mut cpu = machine(Adapter::Vga);
    int10(&mut cpu, 0x0013, 0, 0);
    int33(&mut cpu, 0x0000, 0, 0);
    define_crosshair(&mut cpu);
    int33(&mut cpu, 0x0004, 200, 100);
    int33(&mut cpu, 0x0001, 0, 0);

    let (frame, width) = draw_mouse(&cpu);
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
    for at in [(200, 200), (186, 200), (217, 201), (200, 186), (201, 217)] {
        assert_eq!(pixel(&frame, width, at), [0xFF; 3], "the cross at {at:?}");
    }
    for at in [(185, 200), (218, 200), (200, 185), (200, 218), (202, 202), (188, 188)] {
        assert_eq!(pixel(&frame, width, at), [0x40; 3], "the picture at {at:?}");
    }
}

#[test]
fn text_modes_keep_the_arrow_for_a_defined_cursor() {
    // The shape AX=0009h defines is the graphics modes' cursor. In a text
    // mode the arrow stands for the driver's text cursor, its tip at the
    // cursor's position, whatever the program defined.
    let mut cpu = machine(Adapter::Vga);
    int33(&mut cpu, 0x0000, 0, 0);
    define_crosshair(&mut cpu);
    int33(&mut cpu, 0x0004, 320, 96);
    int33(&mut cpu, 0x0001, 0, 0);

    let (frame, width) = draw_mouse(&cpu);
    let (frame_w, frame_h) = video::frame_size(&cpu.bus);
    let (x, y) = (320 * frame_w as usize / 640, 96 * frame_h as usize / 200);
    assert_eq!(pixel(&frame, width, (x, y)), [0x00; 3], "the arrow's tip");
    assert_eq!(pixel(&frame, width, (x - 7, y)), [0x40; 3], "no cross left of it");
}
