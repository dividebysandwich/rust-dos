use super::*;

#[test]
fn new_frames_are_opaque_black_rgba() {
    let frame = Frame::new(3, 2);
    assert_eq!(frame.rgba.len(), 24);
    assert!(
        frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [0, 0, 0, 255])
    );
    assert!(Frame::new(0, 0).rgba.is_empty());
}

#[test]
fn rgb_import_and_clones_keep_four_bytes_per_pixel() {
    let mut frame = Frame::from_rgb(2, 1, vec![1, 2, 3, 4, 5, 6]);
    frame.doubled = true;
    assert_eq!(frame.rgba, [1, 2, 3, 255, 4, 5, 6, 255]);
    let copied = frame.clone();
    assert_eq!(copied, frame);
    assert!(copied.doubled);
    let mut resized = Frame::new(1, 2);
    resized.clone_from(&frame);
    assert_eq!(resized, frame);
    assert!(resized.doubled);
    assert!(!resized.resize(2, 1));
    assert!(resized.resize(1, 1));
    assert_eq!(resized.rgba, [0, 0, 0, 255]);
}

#[test]
fn clearing_invalidates_the_decoders_source_cache() {
    let mut frame = Frame::new(2, 2);
    assert!(!frame.drawn_from.reuse(&[17], 4));
    assert!(frame.drawn_from.reuse(&[17], 4));
    frame.clear([11, 22, 33]);
    assert!(
        frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [11, 22, 33, 255])
    );
    assert!(!frame.drawn_from.reuse(&[17], 4));
}

#[test]
fn overlay_coverage_survives_clones_and_clears_when_base_rows_are_restored() {
    let mut frame = Frame::new(2, 2);
    frame.track_overlays(true);
    frame.mark_overlay(1, 0);
    let mut copy = frame.clone();
    assert_eq!(copy.overlay_mask().unwrap(), &[0, 1, 0, 0]);
    let mut clone_from = Frame::new(1, 1);
    clone_from.clone_from(&frame);
    assert_eq!(clone_from.overlay_mask().unwrap(), &[0, 1, 0, 0]);
    clone_from.mark_overlay(1, 0);
    clone_from.clone_from(&Frame::new(2, 2));
    assert_eq!(clone_from.overlay_mask().unwrap(), &[0, 0, 0, 0]);
    copy.copy_rows_from(&Frame::new(2, 2), 0..1);
    assert_eq!(copy.overlay_mask().unwrap(), &[0, 0, 0, 0]);
    assert!(copy.resize(1, 2));
    assert_eq!(copy.overlay_mask().unwrap(), &[0, 0]);
}

#[test]
fn mode13_sprite_writes_render_only_the_affected_rows() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    crate::interrupts::int10::set_mode(&mut cpu, 0x13);
    let (width, height) = frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    render_screen_rows(&mut frame, &cpu.bus);
    cpu.bus.vga.clear_dirty();

    cpu.bus.write_8(0xA0000 + 40 * 320 + 17, 0x3F);
    assert_eq!((cpu.bus.vga.dirty_y_min, cpu.bus.vga.dirty_y_max), (80, 82));

    let changed = render_screen_rows(&mut frame, &cpu.bus);
    let mut reference = frame.clone();
    let reference_changed = render_screen_rows(&mut reference, &cpu.bus);
    assert_eq!(changed, 80..82);
    assert_eq!(reference_changed, 0..height as usize);
    assert_eq!(frame, reference);
}

#[test]
fn mode13_with_a_scrolled_start_keeps_full_screen_dirty_tracking() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    crate::interrupts::int10::set_mode(&mut cpu, 0x13);
    let mut frame = Frame::new(frame_size(&cpu.bus).0, frame_size(&cpu.bus).1);
    render_screen_rows(&mut frame, &cpu.bus);
    cpu.bus.vga.clear_dirty();

    cpu.bus.vga.latched_start_addr = 80;
    cpu.bus.write_8(0xA0000 + 40 * 320 + 17, 0x3F);

    assert_eq!((cpu.bus.vga.dirty_y_min, cpu.bus.vga.dirty_y_max), (0, u32::MAX));
}

#[test]
fn the_vga_screen_off_bit_blanks_the_picture_until_it_clears() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    crate::interrupts::int10::set_mode(&mut cpu, 0x13);
    cpu.bus.write_8(0xA0000 + 40 * 320 + 17, 0x0F);
    let (width, height) = frame_size(&cpu.bus);
    let mut picture = Frame::new(width, height);
    render_screen_rows(&mut picture, &cpu.bus);
    cpu.bus.vga.clear_dirty();
    assert!(picture.rgba.chunks(4).any(|p| *p != [0, 0, 0, 255]));

    // SR01 bit 5 through the ports: the whole picture goes black.
    let mut frame = picture.clone();
    cpu.bus.io_write(0x3C4, 0x01);
    let clocking = cpu.bus.io_read(0x3C5);
    cpu.bus.io_write(0x3C5, clocking | 0x20);
    assert_eq!(render_screen_rows(&mut frame, &cpu.bus), 0..height as usize);
    cpu.bus.vga.clear_dirty();
    assert!(frame.rgba.chunks(4).all(|p| *p == [0, 0, 0, 255]));

    // Cleared again, the picture comes back whole.
    cpu.bus.io_write(0x3C5, clocking);
    render_screen_rows(&mut frame, &cpu.bus);
    assert_eq!(frame.rgba, picture.rgba);
}

/// A machine in VESA mode `number`, its first two pages of video memory
/// the same noise, and a frame rendered from the first.
fn vbe_two_pages(number: u16) -> (Box<Cpu>, Frame, usize) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mode = vbe::find_mode(number, false).unwrap();
    crate::interrupts::vbe::enter_mode(&mut cpu.bus, &mode, true, false);
    let page = cpu.bus.vbe.pitch as usize * mode.height as usize;
    let mut seed = 0x2545_F491u32;
    for at in 0..page {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        cpu.bus.vbe.vram[at] = seed as u8;
        cpu.bus.vbe.vram[page + at] = seed as u8;
    }
    let (width, height) = frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    cpu.bus.vga.mark_dirty_full();
    render_screen_rows(&mut frame, &cpu.bus);
    cpu.bus.vga.clear_dirty();
    (cpu, frame, page)
}

/// The picture `frame` should show now: drawn whole into a new frame.
fn drawn_whole(cpu: &mut Cpu, frame: &Frame) -> Frame {
    let mut reference = Frame::new(frame.width, frame.height);
    cpu.bus.vga.mark_dirty_full();
    render_screen_rows(&mut reference, &cpu.bus);
    reference
}

#[test]
fn a_vesa_page_flip_converts_only_the_rows_that_differ() {
    let (mut cpu, mut frame, page) = vbe_two_pages(0x114);
    let pitch = cpu.bus.vbe.pitch as usize;
    // The second page differs in rows 100 and 101, and the program
    // shows it: the whole screen is marked.
    cpu.bus.vbe.vram[page + 100 * pitch + 7] ^= 0xFF;
    cpu.bus.vbe.vram[page + 101 * pitch + 1590] ^= 0x10;
    cpu.bus.vbe.latched_start = page as u32;
    cpu.bus.vga.mark_dirty_full();
    assert_eq!(render_screen_rows(&mut frame, &cpu.bus), 100..102);
    cpu.bus.vga.clear_dirty();
    assert_eq!(frame, drawn_whole(&mut cpu, &frame));

    // Back to the first page: the same two rows again.
    cpu.bus.vbe.latched_start = 0;
    cpu.bus.vga.mark_dirty_full();
    assert_eq!(render_screen_rows(&mut frame, &cpu.bus), 100..102);
    cpu.bus.vga.clear_dirty();
    assert_eq!(frame, drawn_whole(&mut cpu, &frame));

    // Nothing differs: nothing is converted.
    cpu.bus.vga.mark_dirty_full();
    assert!(render_screen_rows(&mut frame, &cpu.bus).is_empty());
}

#[test]
fn a_vesa_row_cache_reads_a_verites_swizzled_bytes() {
    let (mut cpu, mut frame, page) = vbe_two_pages(0x114);
    let pitch = cpu.bus.vbe.pitch as usize;
    // The bytes come in the RISC's order now: each row reads otherwise.
    cpu.bus.vbe.scan_xor = 3;
    cpu.bus.vga.mark_dirty_full();
    render_screen_rows(&mut frame, &cpu.bus);
    cpu.bus.vga.clear_dirty();
    assert_eq!(frame, drawn_whole(&mut cpu, &frame));

    // A flip to a page that differs in row 300: that row alone.
    cpu.bus.vbe.vram[page + 300 * pitch + 40] ^= 0xFF;
    cpu.bus.vbe.latched_start = page as u32;
    cpu.bus.vga.mark_dirty_full();
    assert_eq!(render_screen_rows(&mut frame, &cpu.bus), 300..301);
    cpu.bus.vga.clear_dirty();
    assert_eq!(frame, drawn_whole(&mut cpu, &frame));
}

#[test]
fn a_vesa_palette_change_draws_every_row_again() {
    let (mut cpu, mut frame, _) = vbe_two_pages(0x103);
    let before = frame.clone();
    // DAC colour 40h's red, through the ports.
    cpu.bus.io_write(0x3C8, 0x40);
    for c in [63, 0, 0] {
        cpu.bus.io_write(0x3C9, c);
    }
    // Only row 10 marked: every row shows the colour.
    cpu.bus.vga.clear_dirty();
    cpu.bus.vga.mark_dirty_rows(10, 11);
    render_screen_rows(&mut frame, &cpu.bus);
    assert_ne!(frame, before);
    assert_eq!(frame, drawn_whole(&mut cpu, &frame));
}

#[test]
fn a_filled_frame_has_its_vesa_rows_drawn_again() {
    let (mut cpu, mut frame, _) = vbe_two_pages(0x111);
    let picture = frame.clone();
    frame.fill([1, 2, 3, 0]);
    cpu.bus.vga.mark_dirty_full();
    render_screen_rows(&mut frame, &cpu.bus);
    assert_eq!(frame, picture);
}

#[test]
#[should_panic]
fn rgb_import_rejects_a_pixel_count_that_does_not_fit() {
    Frame::from_rgb(1, 1, vec![1, 2, 3, 4]);
}
