//! The ToadForce (`rust_dos::toadforce`) in the machine, as a guest
//! reaches it: its PCI function, its three windows in the address
//! space, the screen following its mode registers, its interrupt, the
//! video BIOS beside it, and save states. The card's own rules (what a
//! command does, what is rejected) are tested with the card, in
//! `src/toadforce`.

use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::toadforce::command::{self, encode};
use rust_dos::toadforce::format::{Format, Rect, Surface};
use rust_dos::toadforce::pci::{INITIAL_MEMORY, INITIAL_REGISTERS, INITIAL_RING};
use rust_dos::toadforce::regs;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::{self, Frame, VideoMode, bios};
use std::path::PathBuf;

const REGISTERS: usize = INITIAL_REGISTERS as usize;
const MEMORY: usize = INITIAL_MEMORY as usize;
const RING: usize = INITIAL_RING as usize;

fn machine_with(adapter: Adapter) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    let setup = VideoSetup {
        adapter,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    int10::set_mode(&mut cpu, 0x03);
    cpu
}

fn machine() -> Box<Cpu> {
    machine_with(Adapter::ToadForce)
}

/// INT 10h with AX, BX, CX, DX; returns AX.
fn int10(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16, dx: u16) -> u16 {
    cpu.set_ax(ax);
    cpu.set_bx(bx);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
    int10::handle(cpu);
    cpu.ax()
}

/// A register, through BAR 0.
fn reg(cpu: &Cpu, offset: u32) -> u32 {
    cpu.bus.read_32(REGISTERS + offset as usize)
}

fn set_reg(cpu: &mut Cpu, offset: u32, value: u32) {
    cpu.bus.write_32(REGISTERS + offset as usize, value);
}

/// A doubleword of the card's configuration space, at device 1.
fn config(cpu: &mut Cpu, register: u32) -> u32 {
    cpu.bus.io_write_wide(0xCF8, 0x8000_0800 | register, 4);
    cpu.bus.io_read_wide(0xCFC, 4)
}

fn set_config(cpu: &mut Cpu, register: u32, value: u32) {
    cpu.bus.io_write_wide(0xCF8, 0x8000_0800 | register, 4);
    cpu.bus.io_write_wide(0xCFC, value, 4);
}

/// Put `words` in the ring through BAR 2 from `RING_GET` on, and run
/// them with a write of `RING_PUT`.
fn run(cpu: &mut Cpu, words: &[u32]) {
    let mut at = reg(cpu, regs::RING_GET) as usize;
    for &word in words {
        cpu.bus.write_32(RING + at, word);
        at += 4;
    }
    set_reg(cpu, regs::RING_PUT, at as u32);
}

/// Show a mode of the card's own.
fn show(cpu: &mut Cpu, width: u32, height: u32, format: Format, refresh: u32) {
    for (register, value) in [
        (regs::MODE_WIDTH, width),
        (regs::MODE_HEIGHT, height),
        (regs::MODE_FORMAT, format.code()),
        (regs::MODE_PITCH, width * format.bytes()),
        (regs::MODE_REFRESH, refresh),
        (regs::MODE_ENABLE, 1),
    ] {
        set_reg(cpu, register, value);
    }
    assert_eq!(reg(cpu, regs::ERROR), 0);
    assert_eq!(reg(cpu, regs::MODE_ENABLE), 1);
}

/// Let `ns` nanoseconds of emulated time pass, and the devices' timers
/// with them.
fn pass(cpu: &mut Cpu, ns: u64) {
    let cycles = cpu.bus.clock.cycles_per_ms() as u64;
    cpu.bus.clock.icount += (ns * cycles).div_ceil(1_000_000);
    cpu.bus.service_timers();
}

/// The rendered picture's pixel at (x, y), after the display's next
/// retrace.
fn pixel(cpu: &mut Cpu, x: usize, y: usize) -> (u8, u8, u8) {
    cpu.bus.sync_display();
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    cpu.bus.vga.mark_dirty_full();
    video::render_screen(&mut frame, &cpu.bus);
    let i = (y * width as usize + x) * 4;
    (frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2])
}

#[test]
fn the_card_is_the_display_adapter_on_the_pci_bus() {
    let mut cpu = machine();
    assert!(cpu.bus.pci_present());
    assert_eq!(config(&mut cpu, 0x00), 0x7F01_1234);
    assert_eq!(config(&mut cpu, 0x08), 0x0300_0000);
    assert_eq!(config(&mut cpu, 0x10), INITIAL_REGISTERS);
    assert_eq!(config(&mut cpu, 0x14), INITIAL_MEMORY | 0x08);
    assert_eq!(config(&mut cpu, 0x18), INITIAL_RING);
    assert_eq!(config(&mut cpu, 0x2C), 0x5446_1234);
    assert_eq!(config(&mut cpu, 0x3C), 0x0000_010B);
    // An AGP card: the status register's CAP_LIST bit, and at 44h the
    // AGP capability, revision 2.0, with 1x, 2x and 4x and Fast Writes.
    assert_eq!(config(&mut cpu, 0x04), 0x0010_0003);
    assert_eq!(config(&mut cpu, 0x34), 0x44);
    assert_eq!(config(&mut cpu, 0x44), 0x0020_0002);
    assert_eq!(config(&mut cpu, 0x48), 0x1F00_0017);
    assert_eq!(config(&mut cpu, 0x4C), 0);
    // 64 MB of card memory unless the settings say otherwise.
    set_config(&mut cpu, 0x14, 0xFFFF_FFFF);
    assert_eq!(config(&mut cpu, 0x14), 0xFC00_0008);
    set_config(&mut cpu, 0x14, INITIAL_MEMORY);
    assert_eq!(reg(&cpu, regs::MEMORY), 64 << 20);
    // No other function, and no other display adapter's device.
    cpu.bus.io_write_wide(0xCF8, 0x8000_0900, 4);
    assert_eq!(cpu.bus.io_read_wide(0xCFC, 4), 0xFFFF_FFFF);

    // The other adapters have no such card.
    let mut cpu = machine_with(Adapter::Svga);
    assert!(cpu.bus.toadforce.is_none());
    assert_eq!(cpu.bus.vbe.vram.len(), 4 << 20);
    assert_eq!(config(&mut cpu, 0x00), 0xFFFF_FFFF);
    assert_eq!(cpu.bus.read_32(REGISTERS), 0xFFFF_FFFF);
}

#[test]
fn the_memory_setting_sizes_the_card() {
    for megabytes in [32u32, 128] {
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.toadforce_memory = megabytes << 20;
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        bios::install(&mut cpu.bus, setup);
        assert_eq!(reg(&cpu, regs::MEMORY), megabytes << 20);
        assert_eq!(cpu.bus.vbe.vram.len(), (megabytes as usize) << 20);
        set_config(&mut cpu, 0x14, 0xFFFF_FFFF);
        assert_eq!(config(&mut cpu, 0x14), !((megabytes << 20) - 1) | 0x08);
    }
    // Another adapter put in takes the card out, and its memory.
    let mut cpu = machine();
    let setup = VideoSetup {
        adapter: Adapter::Svga,
        ..Default::default()
    };
    bios::switch(&mut cpu, setup);
    assert!(cpu.bus.toadforce.is_none());
    assert_eq!(cpu.bus.vbe.vram.len(), 4 << 20);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
}

#[test]
fn the_registers_take_whole_words_and_read_by_bytes() {
    let mut cpu = machine();
    assert_eq!(reg(&cpu, regs::ID), 0x4441_4F54);
    let bytes: Vec<u8> = (0..4).map(|i| cpu.bus.read_8(REGISTERS + i)).collect();
    assert_eq!(bytes, b"TOAD");
    assert_eq!(cpu.bus.read_16(REGISTERS + 2), 0x4441);
    // A write of part of a register is ignored.
    cpu.bus.write_8(REGISTERS + regs::MODE_WIDTH as usize, 0x12);
    cpu.bus
        .write_16(REGISTERS + regs::MODE_WIDTH as usize, 0x1234);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 0);
    set_reg(&mut cpu, regs::MODE_WIDTH, 0x1234);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 0x1234);
    assert_eq!(
        cpu.bus.read_8(REGISTERS + regs::MODE_WIDTH as usize + 1),
        0x12
    );
    // The ring is memory: bytes written read back.
    cpu.bus.write_8(RING + 5, 0xAB);
    cpu.bus.write_16(RING + 6, 0xCDEF);
    assert_eq!(cpu.bus.read_32(RING + 4), 0xCDEF_AB00);
    cpu.bus.write_32(RING + 0xF_FFFC, 0x1122_3344);
    assert_eq!(cpu.bus.read_16(RING + 0xF_FFFE), 0x1122);
    assert_eq!(reg(&cpu, regs::ERROR), 0);
}

#[test]
fn card_memory_is_at_bar_1_and_moves_with_it() {
    let mut cpu = machine();
    let far = (64 << 20) - 4;
    cpu.bus.write_32(MEMORY + far, 0xDEAD_BEEF);
    cpu.bus.write_8(MEMORY + 5_000_000, 0x5A);
    assert_eq!(cpu.bus.vbe.vram[far..], [0xEF, 0xBE, 0xAD, 0xDE]);
    assert_eq!(cpu.bus.read_8(MEMORY + 5_000_000), 0x5A);
    // After the last byte there is nothing.
    assert_eq!(cpu.bus.read_8(MEMORY + (64 << 20)), 0xFF);
    // Moved, the windows are at their new addresses only.
    set_config(&mut cpu, 0x14, 0xC000_0000);
    set_config(&mut cpu, 0x10, 0xC800_0000);
    assert_eq!(cpu.bus.read_32(0xC000_0000 + far), 0xDEAD_BEEF);
    assert_eq!(cpu.bus.read_8(MEMORY + 5_000_000), 0xFF);
    assert_eq!(cpu.bus.read_32(0xC800_0000), regs::ID_VALUE);
    assert_eq!(cpu.bus.read_32(REGISTERS), 0xFFFF_FFFF);
    // The VESA BIOS gives the frame buffer where BAR 1 is.
    cpu.set_es(0x3000);
    cpu.set_di(0);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x101, 0), 0x004F);
    assert_eq!(cpu.bus.read_32(0x30000 + 40), 0xC000_0000);
    // The adapter's BIOS data written again, as when the built-in DOS
    // starts again, leaves the card and its windows where they are.
    let setup = cpu.bus.vga.setup();
    bios::install(&mut cpu.bus, setup);
    assert_eq!(cpu.bus.vbe.lfb_base, Some(0xC000_0000));
    assert_eq!(cpu.bus.read_32(0xC000_0000 + far), 0xDEAD_BEEF);
    assert_eq!(cpu.bus.read_8(MEMORY + 5_000_000), 0xFF);
    // With memory decoding off, none of the windows answers.
    set_config(&mut cpu, 0x04, 0x0001);
    assert_eq!(cpu.bus.read_32(0xC000_0000 + far), 0xFFFF_FFFF);
    assert_eq!(cpu.bus.read_32(0xC800_0000), 0xFFFF_FFFF);
    assert_eq!(cpu.bus.read_32(RING), 0xFFFF_FFFF);
    set_config(&mut cpu, 0x04, 0x0003);
    assert_eq!(cpu.bus.read_32(0xC800_0000), regs::ID_VALUE);
}

#[test]
fn commands_in_the_ring_draw_in_card_memory() {
    let mut cpu = machine();
    let surface = Surface {
        offset: 8 << 20,
        pitch: 256,
        width: 64,
        height: 32,
        format: Format::X8R8G8B8,
    };
    let whole = Rect {
        left: 0,
        top: 0,
        width: 64,
        height: 32,
    };
    let mut words = Vec::new();
    encode::fill(&mut words, &surface, &whole, 0x00C0_FFEE);
    run(&mut cpu, &words);
    assert_eq!(reg(&cpu, regs::ERROR), 0);
    assert_eq!(reg(&cpu, regs::RING_GET), 44);
    assert_eq!(
        cpu.bus.read_32(MEMORY + (8 << 20) + 31 * 256 + 63 * 4),
        0x00C0_FFEE
    );
    assert_eq!(cpu.bus.read_32(MEMORY + (8 << 20) + 32 * 256), 0);
    // A rejected command latches where it was in the ring.
    run(&mut cpu, &[command::header(0x7FFF, 1)]);
    assert_eq!(reg(&cpu, regs::ERROR), regs::Error::BadOpcode as u32);
    assert_eq!(reg(&cpu, regs::ERROR_AT), 44);
    assert_eq!(
        reg(&cpu, regs::STATUS) & regs::STATUS_ERROR,
        regs::STATUS_ERROR
    );
    set_reg(&mut cpu, regs::ERROR, 0);
    assert_eq!(reg(&cpu, regs::STATUS) & regs::STATUS_ERROR, 0);
}

#[test]
fn the_screen_shows_the_cards_mode_and_the_vga_comes_back() {
    let mut cpu = machine();
    cpu.bus.write_8(0xB8000, b'A');
    cpu.bus.write_16(MEMORY, 0xF800);
    cpu.bus.write_16(MEMORY + 2, 0x07E0);
    cpu.bus.write_16(MEMORY + 800 * 2, 0x001F);
    show(&mut cpu, 800, 600, Format::R5G6B5, 75);
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    assert_eq!(video::frame_size(&cpu.bus), (800, 600));
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0, 0));
    assert_eq!(pixel(&mut cpu, 1, 0), (0, 0xFF, 0));
    assert_eq!(pixel(&mut cpu, 0, 1), (0, 0, 0xFF));
    // The machine's timing is the card's: 600 lines and 38 of blank, 75
    // times a second, and port 3DAh says where in them it is.
    let timing = cpu.bus.vga.timing();
    assert_eq!((timing.display, timing.total), (600, 638));
    assert!((timing.hz() - 75.0).abs() < 0.1);
    let frame = timing.frame_ns();
    let into = cpu.bus.clock.now_ns() % frame;
    let line = timing.line_ns as u64;
    pass(&mut cpu, frame - into + 10 * line);
    assert_eq!(reg(&cpu, regs::SCANLINE), 10);
    assert_eq!(reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK, 0);
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x08, 0);
    let frames = reg(&cpu, regs::FRAME);
    pass(&mut cpu, 595 * line);
    assert_eq!(reg(&cpu, regs::SCANLINE), 605);
    assert_eq!(
        reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK,
        regs::STATUS_VBLANK
    );
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x08, 0x08);
    assert_eq!(reg(&cpu, regs::FRAME), frames + 1);

    // Another surface, by the register.
    cpu.bus.write_16(MEMORY + (1 << 20), 0xFFFF);
    set_reg(&mut cpu, regs::MODE_START, 1 << 20);
    // The display takes it at its next retrace.
    pass(&mut cpu, frame);
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0xFF, 0xFF));
    // The VGA's registers take writes and none of it shows: its Start
    // Address, which moves a VESA mode's picture, leaves the card's.
    for (index, value) in [(0x0C, 0x12), (0x0D, 0x34)] {
        cpu.bus.io_write(0x3D4, index);
        cpu.bus.io_write(0x3D5, value);
    }
    assert_eq!(cpu.bus.vga.crtc_regs[0x0C], 0x12);
    assert_eq!(cpu.bus.vbe.start, 1 << 20);
    pass(&mut cpu, frame);
    assert_eq!(reg(&cpu, regs::MODE_START), 1 << 20);
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0xFF, 0xFF));

    // The BIOS's mode set ends the card's mode: the text is back.
    assert_eq!(int10(&mut cpu, 0x0083, 0, 0, 0) & 0xFF00, 0);
    assert_eq!(reg(&cpu, regs::MODE_ENABLE), 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    assert_eq!(cpu.bus.read_8(0xB8000), b'A');
    assert_eq!(cpu.bus.vga.timing().display, 400);
    // The registers keep the mode they described.
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 800);
}

#[test]
fn a_p8_mode_takes_its_colours_from_the_cards_palette() {
    let mut cpu = machine();
    cpu.bus.write_8(MEMORY, 7);
    cpu.bus.write_8(MEMORY + 1, 200);
    set_reg(&mut cpu, regs::PALETTE + 4 * 7, 0xFF10_2030);
    set_reg(&mut cpu, regs::PALETTE + 4 * 200, 0x00AA_BBCC);
    show(&mut cpu, 640, 480, Format::P8, 60);
    assert_eq!(reg(&cpu, regs::PALETTE + 4 * 7), 0x0010_2030);
    assert_eq!(pixel(&mut cpu, 0, 0), (0x10, 0x20, 0x30));
    assert_eq!(pixel(&mut cpu, 1, 0), (0xAA, 0xBB, 0xCC));
    // The VGA's DAC is another palette, which the card's mode ignores.
    cpu.bus.io_write(0x3C8, 7);
    for _ in 0..3 {
        cpu.bus.io_write(0x3C9, 0x3F);
    }
    assert_eq!(pixel(&mut cpu, 0, 0), (0x10, 0x20, 0x30));
    set_reg(&mut cpu, regs::PALETTE + 4 * 7, 0x00FF_0000);
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0, 0));
}

#[test]
fn a_vesa_mode_comes_back_when_the_cards_mode_ends() {
    let mut cpu = machine();
    // 640x480 at 8 bits through the linear frame buffer, scrolled.
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4101, 0, 0), 0x004F);
    assert_eq!(int10(&mut cpu, 0x4F07, 0, 0, 16), 0x004F);
    let (pitch, start) = (cpu.bus.vbe.pitch, cpu.bus.vbe.start);
    assert_eq!(start, 16 * 640);
    cpu.bus.write_8(MEMORY + start as usize, 15);
    let before = pixel(&mut cpu, 0, 0);
    // A byte past the BIOS's 4 MB, which its mode sets leave alone.
    cpu.bus.write_8(MEMORY + (6 << 20), 0x77);

    show(&mut cpu, 1024, 768, Format::X8R8G8B8, 60);
    assert_eq!(video::frame_size(&cpu.bus), (1024, 768));
    set_reg(&mut cpu, regs::MODE_ENABLE, 0);
    let mode = cpu.bus.vbe.mode.unwrap();
    assert_eq!((mode.number, mode.width, mode.bpp), (0x101, 640, 8));
    assert_eq!((cpu.bus.vbe.pitch, cpu.bus.vbe.start), (pitch, start));
    assert!(cpu.bus.vbe.lfb);
    assert_eq!(cpu.bus.vga.timing().display, 480);
    assert_eq!(pixel(&mut cpu, 0, 0), before);

    // A VESA mode set over the card's mode ends it, and clears the
    // BIOS's memory only.
    show(&mut cpu, 1024, 768, Format::X8R8G8B8, 60);
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4111, 0, 0), 0x004F);
    assert_eq!(reg(&cpu, regs::MODE_ENABLE), 0);
    let mode = cpu.bus.vbe.mode.unwrap();
    assert_eq!((mode.number, mode.bpp), (0x111, 16));
    assert_eq!(cpu.bus.read_8(MEMORY + start as usize), 0);
    assert_eq!(cpu.bus.read_8(MEMORY + (6 << 20)), 0x77);

    // A program that ends in the card's mode leaves the prompt its text
    // mode, and the card none: nothing of the VESA mode under it is
    // left to come back.
    show(&mut cpu, 1024, 768, Format::X8R8G8B8, 60);
    bios::reset_for_shell(&mut cpu.bus);
    assert_eq!(reg(&cpu, regs::MODE_ENABLE), 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    assert!(cpu.bus.vbe.mode.is_none());
    assert_eq!(cpu.bus.vga.timing().display, 400);
    let card = cpu.bus.toadforce.as_ref().unwrap();
    assert!(card.display.legacy.is_none());
}

#[test]
fn the_blank_interrupt_goes_up_on_the_cards_line() {
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let frame = cpu.bus.vga.timing().frame_ns();
    // Not enabled: no request, however long.
    pass(&mut cpu, 2 * frame);
    assert_eq!(
        reg(&cpu, regs::IRQ_STATUS) & regs::IRQ_VBLANK,
        regs::IRQ_VBLANK
    );
    assert!(!cpu.bus.pic.busy(11));
    set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_ALL);
    set_reg(&mut cpu, regs::IRQ_ENABLE, regs::IRQ_VBLANK);
    assert!(!cpu.bus.pic.busy(11));
    // The clock's deadline is the blank's, and serving it raises IRQ 11.
    pass(&mut cpu, frame);
    assert!(cpu.bus.pic.busy(11));
    // The system gives the card another line: the request moves.
    cpu.bus.io_write_wide(0xCF8, 0x8000_083C, 4);
    cpu.bus.io_write_wide(0xCFC, 10, 1);
    assert!(!cpu.bus.pic.busy(11));
    assert!(cpu.bus.pic.busy(10));
    // Cleared at the card, it is withdrawn, until the next blank.
    set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_VBLANK);
    assert!(!cpu.bus.pic.busy(10));
    pass(&mut cpu, frame);
    assert!(cpu.bus.pic.busy(10));
    // Disabled, too.
    set_reg(&mut cpu, regs::IRQ_ENABLE, 0);
    assert!(!cpu.bus.pic.busy(10));
}

#[test]
fn a_waiting_flip_shows_at_the_blank() {
    let mut cpu = machine();
    cpu.bus.write_32(MEMORY + (2 << 20), 0x00FF_FFFF);
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let timing = cpu.bus.vga.timing();
    // To the start of a frame, where the blank is 480 lines away.
    let into = cpu.bus.clock.now_ns() % timing.frame_ns();
    pass(&mut cpu, timing.frame_ns() - into + timing.line_ns as u64);
    let mut words = Vec::new();
    encode::flip(&mut words, 2 << 20, true);
    run(&mut cpu, &words);
    assert_eq!(reg(&cpu, regs::ERROR), 0);
    assert_eq!(
        reg(&cpu, regs::STATUS) & regs::STATUS_FLIP_PENDING,
        regs::STATUS_FLIP_PENDING
    );
    assert_eq!(reg(&cpu, regs::MODE_START), 0);
    assert_eq!(pixel(&mut cpu, 0, 0), (0, 0, 0));
    pass(&mut cpu, 400 * timing.line_ns as u64);
    assert_eq!(reg(&cpu, regs::MODE_START), 0);
    assert_eq!(cpu.bus.vbe.start, 0);
    pass(&mut cpu, 80 * timing.line_ns as u64);
    assert_eq!(reg(&cpu, regs::MODE_START), 2 << 20);
    assert_eq!(reg(&cpu, regs::STATUS) & regs::STATUS_FLIP_PENDING, 0);
    assert_eq!(reg(&cpu, regs::IRQ_STATUS) & regs::IRQ_FLIP, regs::IRQ_FLIP);
    assert_eq!(cpu.bus.vbe.start, 2 << 20);
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0xFF, 0xFF));
}

#[test]
fn the_picture_is_the_last_frame_flipped_while_the_next_is_drawn() {
    // Two buffers, as DirectDraw's Flip on the built-in Windows uses
    // them: it flips at once, and the program clears and draws its next
    // frame into the buffer the screen had until then.
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let timing = cpu.bus.vga.timing();
    let line = timing.line_ns as u64;
    let buffer = |offset: u32| Surface {
        offset,
        pitch: 640 * 4,
        width: 640,
        height: 480,
        format: Format::X8R8G8B8,
    };
    let (front, back) = (buffer(0), buffer(2 << 20));
    let whole = Rect {
        left: 0,
        top: 0,
        width: 640,
        height: 480,
    };
    let mut words = Vec::new();
    encode::fill(&mut words, &front, &whole, 0x00FF_FFFF);
    run(&mut cpu, &words);
    // Line 100 of a frame, with the last retrace's picture drawn.
    let into = cpu.bus.clock.now_ns() % timing.frame_ns();
    pass(&mut cpu, timing.frame_ns() - into + 100 * line);
    assert_eq!(pixel(&mut cpu, 0, 0), (0xFF, 0xFF, 0xFF));

    // The next frame, green, finished and flipped to at once.
    let mut words = Vec::new();
    encode::fill(&mut words, &back, &whole, 0x0000_FF00);
    encode::flip(&mut words, back.offset, false);
    run(&mut cpu, &words);
    assert_eq!(reg(&cpu, regs::MODE_START), back.offset);
    // The frame after it begins in the other buffer: its top half
    // cleared to black, and the rest still the old frame's.
    pass(&mut cpu, 100 * line);
    let half = Rect {
        height: 240,
        ..whole
    };
    let mut words = Vec::new();
    encode::fill(&mut words, &front, &half, 0);
    run(&mut cpu, &words);
    pass(&mut cpu, 100 * line);

    // Captured there, before the retrace: the green frame, whole.
    assert_eq!(reg(&cpu, regs::SCANLINE), 300);
    for (x, y) in [(0, 0), (320, 239), (320, 240), (639, 479)] {
        assert_eq!(pixel(&mut cpu, x, y), (0, 0xFF, 0), "({x}, {y})");
    }
    // And after the retrace.
    pass(&mut cpu, 200 * line);
    assert_eq!(pixel(&mut cpu, 0, 0), (0, 0xFF, 0));
    assert_eq!(pixel(&mut cpu, 639, 479), (0, 0xFF, 0));
}

#[test]
fn a_loaded_state_has_the_card_as_it_was() {
    let mut a = machine();
    // A VESA mode under the card's, a flip waiting, an interrupt
    // enabled, a rejection latched, a BAR moved and words in the ring.
    assert_eq!(int10(&mut a, 0x4F02, 0x4101, 0, 0), 0x004F);
    set_config(&mut a, 0x10, 0xC800_0000);
    let registers = 0xC800_0000usize;
    for i in 0..640 * 480 {
        a.bus.write_16(MEMORY + (3 << 20) + 2 * i, (i * 7) as u16);
    }
    let set = |cpu: &mut Cpu, offset: u32, value: u32| {
        cpu.bus.write_32(registers + offset as usize, value);
    };
    for (register, value) in [
        (regs::MODE_WIDTH, 640),
        (regs::MODE_HEIGHT, 480),
        (regs::MODE_FORMAT, Format::R5G6B5.code()),
        (regs::MODE_PITCH, 1280),
        (regs::MODE_REFRESH, 85),
        (regs::MODE_ENABLE, 1),
        (regs::IRQ_ENABLE, regs::IRQ_VBLANK | regs::IRQ_FLIP),
        (regs::PALETTE + 4 * 9, 0x00AB_CDEF),
    ] {
        set(&mut a, register, value);
    }
    let mut words = vec![command::header(0x7FFF, 1)];
    encode::flip(&mut words, 3 << 20, true);
    for (i, &word) in words.iter().enumerate() {
        a.bus.write_32(RING + 4 * i, word);
    }
    set(&mut a, regs::RING_PUT, 4 * words.len() as u32);

    let state = rust_dos::savestate::machine::save(&a);
    let mut b = machine();
    rust_dos::savestate::machine::load(&mut b, &state).unwrap();
    assert!(rust_dos::savestate::machine::save(&b) == state);
    for cpu in [&mut a, &mut b] {
        // Both go on the same way: the flip at the blank, the interrupt
        // with it, and the VESA mode back after.
        assert_eq!(cpu.bus.read_32(registers + regs::ERROR as usize), 1);
        assert_eq!(
            cpu.bus.read_32(registers + regs::PALETTE as usize + 36),
            0xAB_CDEF
        );
        assert_eq!(cpu.bus.read_32(RING + 4), words[1]);
        assert_eq!(video::frame_size(&cpu.bus), (640, 480));
        let timing = cpu.bus.vga.timing();
        assert_eq!((timing.display, timing.total), (480, 511));
        pass(cpu, timing.frame_ns());
        assert_eq!(
            cpu.bus.read_32(registers + regs::MODE_START as usize),
            3 << 20
        );
        assert!(cpu.bus.pic.busy(11));
        assert_eq!(pixel(cpu, 3, 0), (0, 0, 0xAD));
        cpu.bus.write_32(registers + regs::MODE_ENABLE as usize, 0);
        let mode = cpu.bus.vbe.mode.unwrap();
        assert_eq!((mode.number, mode.width, mode.bpp), (0x101, 640, 8));
    }
    assert!(rust_dos::savestate::machine::save(&a) == rust_dos::savestate::machine::save(&b));
}

#[test]
fn a_reset_of_the_machine_resets_the_card() {
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    set_reg(&mut cpu, regs::IRQ_ENABLE, regs::IRQ_ALL);
    let frame = cpu.bus.vga.timing().frame_ns();
    pass(&mut cpu, frame);
    assert!(cpu.bus.pic.busy(11));
    cpu.bus.write_32(MEMORY + 100, 0x1234_5678);
    cpu.bus.reset_toadforce();
    assert_eq!(reg(&cpu, regs::MODE_ENABLE), 0);
    assert_eq!(reg(&cpu, regs::IRQ_ENABLE), 0);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 0);
    assert!(!cpu.bus.pic.busy(11));
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    // Card memory keeps what it held.
    assert_eq!(cpu.bus.read_32(MEMORY + 100), 0x1234_5678);
}

#[test]
fn the_vga_keeps_its_window_and_the_bios_its_mode_under_the_cards_mode() {
    // Mode 13h under the card's mode: A0000h is still the VGA's memory,
    // and no part of card memory.
    let mut cpu = machine();
    int10::set_mode(&mut cpu, 0x13);
    cpu.bus.write_8(MEMORY, 0x11);
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    cpu.bus.write_8(0xA0000, 0x5A);
    cpu.bus.write_16(0xA0002, 0x1234);
    assert_eq!(cpu.bus.read_8(0xA0000), 0x5A);
    assert_eq!(cpu.bus.read_16(0xA0002), 0x1234);
    assert_eq!(cpu.bus.read_32(MEMORY), 0x11);
    // The BIOS reports the mode that comes back, and has no VBE picture
    // to move.
    assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 0x13);
    assert_eq!(int10(&mut cpu, 0x4F07, 0, 0, 16), 0x024F);
    assert_eq!(int10(&mut cpu, 0x4F06, 1, 0, 0), 0x024F);
    assert_eq!(reg(&cpu, regs::MODE_START), 0);
    set_reg(&mut cpu, regs::MODE_ENABLE, 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Graphics320x200);
    assert_eq!(cpu.bus.read_8(0xA0000), 0x5A);
    let index = pixel(&mut cpu, 0, 0);
    cpu.bus.write_8(0xA0000, 0);
    assert_ne!(pixel(&mut cpu, 0, 0), index);

    // A banked VBE mode under the card's mode: A0000h is still the
    // window onto the BIOS's part of card memory.
    let mut cpu = machine();
    assert_eq!(int10(&mut cpu, 0x4F02, 0x0101, 0, 0), 0x004F);
    show(&mut cpu, 800, 600, Format::R5G6B5, 75);
    cpu.bus.write_8(0xA0005, 9);
    assert_eq!(cpu.bus.read_8(MEMORY + 5), 9);
    assert_eq!(cpu.bus.read_8(0xA0005), 9);
    assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 0x0101);
    assert_eq!(int10(&mut cpu, 0x4F07, 0, 0, 16), 0x024F);
    assert_eq!(reg(&cpu, regs::MODE_START), 0);
}

#[test]
fn a_built_in_drivers_commands_wait_and_run_in_their_order() {
    let mut cpu = machine();
    let surface = Surface {
        offset: 8 << 20,
        pitch: 256,
        width: 64,
        height: 32,
        format: Format::X8R8G8B8,
    };
    let at = MEMORY + (8 << 20);
    let fill = |cpu: &mut Cpu, left: u32, colour: u32| {
        let rect = Rect {
            left,
            top: 0,
            width: 8,
            height: 32,
        };
        let mut words = Vec::new();
        encode::fill(&mut words, &surface, &rect, colour);
        cpu.bus.toadforce_submit(&words);
    };
    // Queued, the fill has drawn nothing yet.
    fill(&mut cpu, 0, 0x0011_1111);
    assert!(cpu.bus.toadforce_queued());
    assert_eq!(cpu.bus.vbe.vram[8 << 20..][..4], [0; 4]);
    // A write to card memory comes after it: the fill is under it.
    cpu.bus.write_32(at + 4, 0x00AB_CDEF);
    assert!(!cpu.bus.toadforce_queued());
    assert_eq!(cpu.bus.read_32(at), 0x0011_1111);
    assert_eq!(cpu.bus.read_32(at + 4), 0x00AB_CDEF);
    // So does a write to a register, and a command in the ring.
    fill(&mut cpu, 8, 0x0022_2222);
    set_reg(&mut cpu, regs::ERROR, 0);
    assert_eq!(cpu.bus.read_32(at + 4 * 8), 0x0022_2222);
    fill(&mut cpu, 16, 0x0033_3333);
    let mut words = Vec::new();
    let rect = Rect {
        left: 16,
        top: 0,
        width: 4,
        height: 32,
    };
    encode::fill(&mut words, &surface, &rect, 0x0044_4444);
    run(&mut cpu, &words);
    assert_eq!(cpu.bus.read_32(at + 4 * 16), 0x0044_4444);
    assert_eq!(cpu.bus.read_32(at + 4 * 20), 0x0033_3333);
    // Left alone, the queue runs when its first command has waited
    // `QUEUE_NS`, counted from that command and not from the last.
    fill(&mut cpu, 24, 0x0055_5555);
    pass(&mut cpu, rust_dos::toadforce::QUEUE_NS / 2);
    fill(&mut cpu, 32, 0x0066_6666);
    assert_eq!(cpu.bus.vbe.vram[(8 << 20) + 4 * 24..][..4], [0; 4]);
    pass(&mut cpu, rust_dos::toadforce::QUEUE_NS / 2 + 1_000_000);
    assert!(!cpu.bus.toadforce_queued());
    assert_eq!(cpu.bus.read_32(at + 4 * 24), 0x0055_5555);
    assert_eq!(cpu.bus.read_32(at + 4 * 32), 0x0066_6666);
    // A full queue runs by itself.
    let mut fills = 0;
    loop {
        fill(&mut cpu, 40, 0x0077_7777);
        fills += 1;
        if !cpu.bus.toadforce_queued() {
            break;
        }
        assert!(fills < 100_000);
    }
    assert!(fills > 1000);
    assert_eq!(reg(&cpu, regs::ERROR), 0);
    // A state saved with commands queued goes on as the machine does.
    fill(&mut cpu, 48, 0x0088_8888);
    let state = rust_dos::savestate::machine::save(&cpu);
    let mut loaded = machine();
    rust_dos::savestate::machine::load(&mut loaded, &state).unwrap();
    for cpu in [&mut cpu, &mut loaded] {
        assert!(cpu.bus.toadforce_queued());
        cpu.bus.toadforce_flush();
        assert_eq!(cpu.bus.read_32(at + 4 * 48), 0x0088_8888);
    }
    assert!(
        rust_dos::savestate::machine::save(&cpu) == rust_dos::savestate::machine::save(&loaded)
    );
}

/// The vertical retraces the timing `t` begins after `from` and up to
/// `to`, in nanoseconds of the emulated clock.
fn retraces(t: &rust_dos::video::crt::CrtTiming, from: u64, to: u64) -> u32 {
    (t.retraces(to) - t.retraces(from)) as u32
}

#[test]
fn frame_counts_the_vgas_retraces_from_the_moment_the_cards_mode_ends() {
    // By a write of 0 to `MODE_ENABLE`, and by `RESET`.
    for register in [regs::MODE_ENABLE, regs::RESET] {
        let mut cpu = machine();
        show(&mut cpu, 640, 480, Format::R5G6B5, 85);
        let card = cpu.bus.vga.timing();
        pass(&mut cpu, 3 * card.frame_ns() + 1_234_567);
        let shown = reg(&cpu, regs::FRAME);
        set_reg(&mut cpu, register, (register == regs::RESET) as u32);
        assert_eq!(reg(&cpu, regs::MODE_ENABLE), 0);
        // The change of mode counts no blank of its own, and `RESET`
        // starts the count again.
        let base = if register == regs::RESET { 0 } else { shown };
        assert_eq!(reg(&cpu, regs::FRAME), base);
        // The text mode's 70 frames a second, with nothing touching the
        // card for a second of them.
        let vga = cpu.bus.vga.timing();
        assert_eq!(vga.display, 400);
        let from = cpu.bus.clock.now_ns();
        pass(&mut cpu, 1_000_000_000);
        let now = cpu.bus.clock.now_ns();
        let began = retraces(&vga, from, now);
        assert!((69..=71).contains(&began), "{began}");
        assert_eq!(reg(&cpu, regs::FRAME), base + began, "{register:X}h");
        // The blank's bit follows the VGA's retrace too.
        set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_VBLANK);
        let next = vga.next_retrace(cpu.bus.clock.now_ns());
        let line = vga.line_ns as u64;
        let early = next - cpu.bus.clock.now_ns() - line;
        pass(&mut cpu, early);
        assert_eq!(reg(&cpu, regs::IRQ_STATUS) & regs::IRQ_VBLANK, 0);
        assert_eq!(reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK, 0);
        pass(&mut cpu, line);
        assert_eq!(
            reg(&cpu, regs::IRQ_STATUS) & regs::IRQ_VBLANK,
            regs::IRQ_VBLANK
        );
        assert_eq!(
            reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK,
            regs::STATUS_VBLANK
        );
        assert_eq!(cpu.bus.io_read(0x3DA) & 0x08, 0x08);
    }
}

#[test]
fn frame_follows_a_change_of_the_vgas_timing() {
    // A card nothing has reached yet counts from the machine's start.
    let mut cpu = machine();
    let (mut expected, mut from) = (0, 0);
    assert_eq!(cpu.bus.clock.now_ns(), 0);
    let text = cpu.bus.vga.timing();
    // Half a second with the timing the VGA has, and nothing touching
    // the card.
    let step = |cpu: &mut Cpu, expected: &mut u32, from: &mut u64| {
        let timing = cpu.bus.vga.timing();
        pass(cpu, 500_000_000);
        let now = cpu.bus.clock.now_ns();
        *expected += retraces(&timing, *from, now);
        *from = now;
        timing
    };
    step(&mut cpu, &mut expected, &mut from);
    assert_eq!(expected, 35);
    assert_eq!(reg(&cpu, regs::FRAME), expected);
    // A mode set by the BIOS: 640 by 480 at 60 Hz after the text mode's
    // 70.
    int10::set_mode(&mut cpu, 0x12);
    let graphics = step(&mut cpu, &mut expected, &mut from);
    assert_ne!(graphics.frame_ns(), text.frame_ns());
    assert_eq!(reg(&cpu, regs::FRAME), expected);
    // The registers by themselves: the Miscellaneous Output register's
    // other clock.
    let misc = cpu.bus.io_read(0x3CC);
    cpu.bus.io_write(0x3C2, misc ^ 0x04);
    let faster = step(&mut cpu, &mut expected, &mut from);
    assert_ne!(faster.frame_ns(), graphics.frame_ns());
    assert_eq!(reg(&cpu, regs::FRAME), expected);
    // A VBE mode.
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4105, 0, 0), 0x004F);
    let vesa = step(&mut cpu, &mut expected, &mut from);
    assert_ne!(vesa.frame_ns(), faster.frame_ns());
    assert_eq!(reg(&cpu, regs::FRAME), expected);
    // The card's interrupt comes at the retrace of the mode set last.
    set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_VBLANK);
    set_reg(&mut cpu, regs::IRQ_ENABLE, regs::IRQ_VBLANK);
    int10::set_mode(&mut cpu, 0x03);
    let text = cpu.bus.vga.timing();
    assert_eq!(text.display, 400);
    set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_VBLANK);
    assert!(!cpu.bus.pic.busy(11));
    let now = cpu.bus.clock.now_ns();
    let next = text.next_retrace(now);
    pass(&mut cpu, next - now - text.line_ns as u64);
    assert!(!cpu.bus.pic.busy(11));
    pass(&mut cpu, 2 * text.line_ns as u64);
    assert!(cpu.bus.pic.busy(11));
}

/// Write `value` to register `index` of the VGA's attribute controller.
fn set_attribute(cpu: &mut Cpu, index: u8, value: u8) {
    cpu.bus.io_read(0x3DA);
    cpu.bus.io_write(0x3C0, index | 0x20);
    cpu.bus.io_write(0x3C0, value);
}

#[test]
fn the_vga_comes_back_in_the_mode_its_registers_describe() {
    // From text to 256 colours by the registers, under the card's mode.
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let mode_control = cpu.bus.vga.attribute_regs[0x10];
    set_attribute(&mut cpu, 0x10, mode_control | 0x01);
    cpu.bus.io_write(0x3CE, 0x05);
    cpu.bus.io_write(0x3CF, 0x40);
    // None of it shows while the card's mode does.
    pass(&mut cpu, 50_000_000);
    cpu.bus.sync_display();
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    assert_eq!(video::frame_size(&cpu.bus), (640, 480));
    set_reg(&mut cpu, regs::MODE_ENABLE, 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Graphics320x200);

    // And from mode 13h to text.
    let mut cpu = machine();
    int10::set_mode(&mut cpu, 0x13);
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let mode_control = cpu.bus.vga.attribute_regs[0x10];
    set_attribute(&mut cpu, 0x10, mode_control & !0x01);
    cpu.bus.io_write(0x3CE, 0x05);
    cpu.bus.io_write(0x3CF, 0x10);
    pass(&mut cpu, 50_000_000);
    cpu.bus.sync_display();
    set_reg(&mut cpu, regs::MODE_ENABLE, 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);

    // Registers nobody wrote bring back the mode the BIOS set, the
    // planar ones among them.
    for (number, mode) in [
        (0x12, VideoMode::Vga640x480),
        (0x0D, VideoMode::Ega320x200),
        (0x06, VideoMode::Cga640x200),
        (0x01, VideoMode::Text40x25Color),
    ] {
        let mut cpu = machine();
        int10::set_mode(&mut cpu, number);
        assert_eq!(cpu.bus.video_mode, mode);
        show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
        set_reg(&mut cpu, regs::MODE_ENABLE, 0);
        assert_eq!(cpu.bus.video_mode, mode, "mode {number:02X}h");
    }
}

/// The byte the ROM's mirror at the top of the address space has for
/// `addr`.
fn mirror(cpu: &Cpu, addr: usize) -> u8 {
    cpu.bus.read_8(0xE0000 + (addr & 0x1FFFF))
}

#[test]
fn a_bar_over_the_ram_or_the_roms_mirror_decodes_nothing() {
    let mut cpu = machine();
    cpu.bus.write_32(RING + 8, 0x5566_7788);
    // A byte of card memory where the ROM's mirror would be with BAR 1
    // at FC000000h, and another than the ROM has there.
    let top = 0xFFFF_FFF0usize;
    let other = !mirror(&cpu, top);
    cpu.bus.write_8(MEMORY + 0x03FF_FFF0, other);
    // Past what a mode set of the BIOS clears.
    cpu.bus.write_8(MEMORY + 0x0100_0000, 0x5A);

    // Inside the RAM: the RAM answers, and takes the writes.
    set_config(&mut cpu, 0x10, 0x00F0_0000);
    set_config(&mut cpu, 0x18, 0x00E0_0000);
    assert_ne!(cpu.bus.read_32(0x00F0_0000), regs::ID_VALUE);
    assert_ne!(cpu.bus.read_32(0x00E0_0008), 0x5566_7788);
    cpu.bus
        .write_32(0x00F0_0000 + regs::MODE_WIDTH as usize, 640);
    assert_eq!(cpu.bus.ram()[0x00F0_0000 + regs::MODE_WIDTH as usize], 0x80);
    cpu.bus.write_32(0x00E0_0008, 0x0102_0304);
    assert_eq!(cpu.bus.ram()[0x00E0_0008], 0x04);
    // Moved clear of it, each is what it was.
    set_config(&mut cpu, 0x10, INITIAL_REGISTERS);
    set_config(&mut cpu, 0x18, INITIAL_RING);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 0);
    assert_eq!(cpu.bus.read_32(RING + 8), 0x5566_7788);

    // The ring with its last 128 KB over the ROM's mirror: no byte of it
    // decodes, the ones below the mirror included.
    set_config(&mut cpu, 0x18, 0xFFF0_0000);
    assert_eq!(config(&mut cpu, 0x18), 0xFFF0_0000);
    assert_eq!(cpu.bus.read_32(0xFFF0_0008), 0xFFFF_FFFF);
    assert_eq!(cpu.bus.read_8(0xFFFE_0008), mirror(&cpu, 0xFFFE_0008));
    cpu.bus.write_32(0xFFF0_0008, 0);
    set_config(&mut cpu, 0x18, INITIAL_RING);
    assert_eq!(cpu.bus.read_32(RING + 8), 0x5566_7788);
    // The registers on the mirror.
    set_config(&mut cpu, 0x10, 0xFFFF_0000);
    assert_eq!(cpu.bus.read_8(0xFFFF_0000), mirror(&cpu, 0xFFFF_0000));
    assert_eq!(cpu.bus.read_8(top), mirror(&cpu, top));
    set_config(&mut cpu, 0x10, INITIAL_REGISTERS);
    // Card memory reaching the top: none of it decodes, and the ROM
    // keeps its mirror.
    set_config(&mut cpu, 0x14, 0xFC00_0000);
    assert_eq!(config(&mut cpu, 0x14), 0xFC00_0008);
    assert_eq!(cpu.bus.read_8(top), mirror(&cpu, top));
    assert_eq!(cpu.bus.read_8(0xFC00_0100), 0xFF);
    cpu.bus.write_8(0xFC00_0100, 0);
    assert_eq!(cpu.bus.vbe.lfb_base, None);
    // The video BIOS then has no linear frame buffer to give: its modes
    // say so, and a mode set that asks for one fails.
    cpu.set_es(0x3000);
    cpu.set_di(0);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x101, 0), 0x004F);
    assert_eq!(cpu.bus.read_16(0x30000) & 0x0080, 0);
    assert_eq!(cpu.bus.read_16(0x30000) & 0x001B, 0x001B);
    assert_eq!(cpu.bus.read_32(0x30000 + 40), 0);
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4101, 0, 0), 0x014F);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    assert_eq!(int10(&mut cpu, 0x4F02, 0x0101, 0, 0), 0x004F);
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    int10::set_mode(&mut cpu, 0x03);
    // The same with memory decoding off, and with no address.
    set_config(&mut cpu, 0x14, INITIAL_MEMORY);
    assert_eq!(cpu.bus.read_8(MEMORY + 0x0100_0000), 0x5A);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x101, 0), 0x004F);
    assert_eq!(cpu.bus.read_16(0x30000) & 0x0080, 0x0080);
    assert_eq!(cpu.bus.read_32(0x30000 + 40), INITIAL_MEMORY);
    for (register, value, back) in [(0x04, 0x0001, 0x0003), (0x14, 0, INITIAL_MEMORY)] {
        set_config(&mut cpu, register, value);
        assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x101, 0), 0x004F);
        assert_eq!(cpu.bus.read_16(0x30000) & 0x0080, 0);
        assert_eq!(cpu.bus.read_32(0x30000 + 40), 0);
        assert_eq!(int10(&mut cpu, 0x4F02, 0x4101, 0, 0), 0x014F);
        set_config(&mut cpu, register, back);
    }
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4101, 0, 0), 0x004F);
    // Nor does a restored state that asks for one, and nothing of it is
    // restored.
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 1), 0x004F);
    int10::set_mode(&mut cpu, 0x03);
    set_config(&mut cpu, 0x14, 0);
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 2), 0x014F);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    set_config(&mut cpu, 0x14, INITIAL_MEMORY);
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 2), 0x004F);
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    assert!(cpu.bus.vbe.lfb);

    // Card memory with its first half over the RAM of a machine with
    // 96 MB: the half above the RAM doesn't decode either.
    let mut cpu = Cpu::with_memory(PathBuf::from("."), 96);
    let setup = VideoSetup {
        adapter: Adapter::ToadForce,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    cpu.bus.write_8(MEMORY + (40 << 20), 0x5A);
    set_config(&mut cpu, 0x14, 64 << 20);
    assert_eq!(config(&mut cpu, 0x14), (64 << 20) | 0x08);
    assert_eq!(cpu.bus.read_8((64 << 20) + (40 << 20)), 0xFF);
    set_config(&mut cpu, 0x14, 128 << 20);
    assert_eq!(cpu.bus.read_8((128 << 20) + (40 << 20)), 0x5A);
}

#[test]
fn where_two_bars_overlap_card_memory_answers_then_the_registers() {
    let mut cpu = machine();
    cpu.bus.write_32(MEMORY, 0x0BAD_CAFE);
    cpu.bus.write_32(MEMORY + 0x0010_0000, 0x0BAD_F00D);
    cpu.bus.write_32(RING, 0x1234_5678);
    // The registers inside card memory's window: card memory.
    set_config(&mut cpu, 0x10, INITIAL_MEMORY);
    assert_eq!(cpu.bus.read_32(MEMORY), 0x0BAD_CAFE);
    cpu.bus.write_32(MEMORY + regs::MODE_WIDTH as usize, 640);
    set_config(&mut cpu, 0x10, INITIAL_REGISTERS);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 0);
    assert_eq!(cpu.bus.read_32(MEMORY + regs::MODE_WIDTH as usize), 640);
    // The ring inside it, too.
    set_config(&mut cpu, 0x18, INITIAL_MEMORY + 0x0010_0000);
    assert_eq!(cpu.bus.read_32(MEMORY + 0x0010_0000), 0x0BAD_F00D);
    // The ring over the registers: the registers, and past their 64 KB
    // the ring.
    set_config(&mut cpu, 0x18, INITIAL_REGISTERS);
    assert_eq!(cpu.bus.read_32(REGISTERS), regs::ID_VALUE);
    set_reg(&mut cpu, regs::MODE_WIDTH, 800);
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 800);
    cpu.bus.write_32(REGISTERS + 0x1_0000, 0x0A0B_0C0D);
    set_config(&mut cpu, 0x18, INITIAL_RING);
    assert_eq!(cpu.bus.read_32(RING), 0x1234_5678);
    assert_eq!(cpu.bus.read_32(RING + regs::MODE_WIDTH as usize), 0);
    assert_eq!(cpu.bus.read_32(RING + 0x1_0000), 0x0A0B_0C0D);
}

#[test]
fn the_blank_interrupt_goes_up_within_a_timer_tick_of_the_blank() {
    // A tick of the 1 193 182 Hz timer, rounded up.
    const TICK_NS: u64 = 839;
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    set_reg(&mut cpu, regs::IRQ_ENABLE, regs::IRQ_VBLANK);
    let timing = cpu.bus.vga.timing();
    let mut longest = 0;
    for speed in [3000, 777, 20_000, 3000, 100_000, 1234, 315, 60_000] {
        cpu.bus.set_cycles_per_ms(speed);
        let instruction = 1_000_000u64.div_ceil(speed as u64);
        for _ in 0..8 {
            set_reg(&mut cpu, regs::IRQ_STATUS, regs::IRQ_VBLANK);
            assert!(!cpu.bus.pic.busy(11));
            let blank = timing.next_retrace(cpu.bus.clock.now_ns());
            let early = blank - cpu.bus.clock.now_ns();
            if early > 20 * instruction {
                pass(&mut cpu, early - 20 * instruction);
            }
            // One instruction after the other. The status register has
            // the blank at the first instruction it has begun at, and the
            // request follows within a tick of that instruction.
            let mut seen = None;
            loop {
                let now = cpu.bus.clock.now_ns();
                let status = reg(&cpu, regs::IRQ_STATUS) & regs::IRQ_VBLANK != 0;
                assert_eq!(status, now >= blank, "at {now}, blank at {blank}");
                if status {
                    seen.get_or_insert(now);
                }
                if cpu.bus.pic.busy(11) {
                    let seen = seen.expect("the request is up before the blank");
                    assert!(seen - blank < instruction + 1);
                    let late = now - seen;
                    assert!(
                        late <= TICK_NS + instruction,
                        "{late} ns late at {speed} cycles"
                    );
                    longest = longest.max(late);
                    break;
                }
                assert!(now < blank + 1_000_000, "no request");
                cpu.bus.clock.icount += 1;
                cpu.bus.service_timers();
            }
        }
    }
    // The request is later than the bit: never at the instruction the
    // blank began at.
    assert!(longest > 0);
}

#[test]
fn a_read_across_two_registers_has_bytes_of_each() {
    let mut cpu = machine();
    set_reg(&mut cpu, regs::MODE_WIDTH, 0x1122_3344);
    set_reg(&mut cpu, regs::MODE_HEIGHT, 0x5566_7788);
    let at = REGISTERS + regs::MODE_WIDTH as usize;
    assert_eq!(cpu.bus.read_16(at + 3), 0x8811);
    assert_eq!(cpu.bus.read_32(at + 1), 0x8811_2233);
    assert_eq!(cpu.bus.read_32(at + 3), 0x6677_8811);
    assert_eq!(cpu.bus.read_16(at + 1), 0x2233);
    // The last byte of `ID` and the first of `LEVEL_MAX`.
    let level_max = reg(&cpu, regs::LEVEL_MAX);
    assert_eq!(
        cpu.bus.read_16(REGISTERS + 3) as u32,
        0x44 | (level_max & 0xFF) << 8
    );
    // Reading changes nothing, across registers either: the status the
    // read passes over keeps its bits.
    run(&mut cpu, &[command::header(0x7FFF, 1)]);
    let status = reg(&cpu, regs::IRQ_STATUS);
    assert_eq!(status & regs::IRQ_ERROR, regs::IRQ_ERROR);
    cpu.bus.read_32(REGISTERS + regs::STATUS as usize + 2);
    cpu.bus.read_16(REGISTERS + regs::IRQ_STATUS as usize + 3);
    assert_eq!(reg(&cpu, regs::IRQ_STATUS), status);
    assert_eq!(reg(&cpu, regs::ERROR), regs::Error::BadOpcode as u32);
}

#[test]
fn port_3da_has_the_cards_blanking() {
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let timing = cpu.bus.vga.timing();
    let line = timing.line_ns as u64;
    // Display enable goes off for the last fifth of a line.
    assert_eq!(timing.hdisplay_ns as u64, line - line / 5);
    let frame = timing.frame_ns();
    let into = cpu.bus.clock.now_ns() % frame;
    // The middle of line 10, and nine tenths through it.
    pass(&mut cpu, frame - into + 10 * line + line / 2);
    assert_eq!(timing.position(cpu.bus.clock.now_ns()).0, 10);
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x09, 0);
    pass(&mut cpu, line * 2 / 5);
    let (at, column) = timing.position(cpu.bus.clock.now_ns());
    assert!(at == 10 && column >= timing.hdisplay_ns as u64);
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x09, 0x01);
    assert_eq!(reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK, 0);
    // The start of the next line.
    pass(&mut cpu, line / 5);
    assert_eq!(timing.position(cpu.bus.clock.now_ns()).0, 11);
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x09, 0);
    // Through the vertical blank both bits are set, in the part of a
    // line display enable is on for elsewhere too.
    pass(&mut cpu, 470 * line);
    let (at, column) = timing.position(cpu.bus.clock.now_ns());
    assert!(at == 481 && column < timing.hdisplay_ns as u64);
    assert_eq!(cpu.bus.io_read(0x3DA) & 0x09, 0x09);
    assert_eq!(
        reg(&cpu, regs::STATUS) & regs::STATUS_VBLANK,
        regs::STATUS_VBLANK
    );
    assert_eq!(reg(&cpu, regs::SCANLINE), 481);
}

#[test]
fn a_reset_of_the_machine_keeps_configuration_space() {
    let mut cpu = machine();
    set_config(&mut cpu, 0x10, 0xC800_0000);
    set_config(&mut cpu, 0x14, 0xC000_0000);
    set_config(&mut cpu, 0x18, 0xC810_0000);
    cpu.bus.io_write_wide(0xCF8, 0x8000_083C, 4);
    cpu.bus.io_write_wide(0xCFC, 5, 1);
    cpu.bus
        .write_32(0xC800_0000 + regs::MODE_WIDTH as usize, 640);
    cpu.bus.write_32(0xC810_0000, 0x0102_0304);
    cpu.bus.write_32(0xC000_0000 + 64, 0x0A0B_0C0D);
    let resets: [fn(&mut Cpu); 2] = [
        |cpu| cpu.bus.restore_dos_machine(),
        |cpu| cpu.close_program(),
    ];
    for reset in resets {
        reset(&mut cpu);
        assert_eq!(config(&mut cpu, 0x10), 0xC800_0000);
        assert_eq!(config(&mut cpu, 0x14), 0xC000_0008);
        assert_eq!(config(&mut cpu, 0x18), 0xC810_0000);
        assert_eq!(config(&mut cpu, 0x3C), 0x0105);
        assert_eq!(config(&mut cpu, 0x04) & 0xFFFF, 0x0003);
        assert_eq!(cpu.bus.vbe.lfb_base, Some(0xC000_0000));
        // The registers are reset; the ring and card memory keep what
        // they held.
        assert_eq!(cpu.bus.read_32(0xC800_0000), regs::ID_VALUE);
        assert_eq!(cpu.bus.read_32(0xC800_0000 + regs::MODE_WIDTH as usize), 0);
        assert_eq!(cpu.bus.read_32(0xC810_0000), 0x0102_0304);
        assert_eq!(cpu.bus.read_32(0xC000_0000 + 64), 0x0A0B_0C0D);
        cpu.bus
            .write_32(0xC800_0000 + regs::MODE_WIDTH as usize, 640);
    }
}

#[test]
fn a_small_mode_shows_with_its_pixels_doubled() {
    let mut cpu = machine();
    cpu.bus.write_16(MEMORY, 0xF800);
    cpu.bus.write_16(MEMORY + 2, 0x07E0);
    cpu.bus.write_16(MEMORY + 320 * 2, 0x001F);
    show(&mut cpu, 320, 240, Format::R5G6B5, 60);
    assert_eq!(video::frame_size(&cpu.bus), (640, 480));
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_eq!(pixel(&mut cpu, x, y), (0xFF, 0, 0), "({x}, {y})");
        assert_eq!(pixel(&mut cpu, 2 + x, y), (0, 0xFF, 0), "({x}, {y})");
        assert_eq!(pixel(&mut cpu, x, 2 + y), (0, 0, 0xFF), "({x}, {y})");
    }
    // What the guest reads is the mode's own size.
    assert_eq!(reg(&cpu, regs::MODE_WIDTH), 320);
    let timing = cpu.bus.vga.timing();
    assert_eq!((timing.display, timing.total), (240, 256));
    // 639 pixels across are doubled, 640 aren't.
    show(&mut cpu, 639, 400, Format::R5G6B5, 60);
    assert_eq!(video::frame_size(&cpu.bus), (1278, 800));
    show(&mut cpu, 640, 400, Format::R5G6B5, 60);
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
}

#[test]
fn the_bios_keeps_a_restored_picture_inside_its_memory() {
    let mut cpu = machine();
    assert_eq!(int10(&mut cpu, 0x4F02, 0x4101, 0, 0), 0x004F);
    assert_eq!(int10(&mut cpu, 0x4F07, 0, 0, 16), 0x004F);
    cpu.set_es(0x3000);
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 1), 0x004F);
    let (pitch, start) = (cpu.bus.vbe.pitch, cpu.bus.vbe.start);
    assert_eq!(cpu.bus.read_32(0x30000 + 10), start);
    // What the BIOS saved comes back.
    assert_eq!(int10(&mut cpu, 0x4F07, 0, 0, 0), 0x004F);
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 2), 0x004F);
    assert_eq!((cpu.bus.vbe.pitch, cpu.bus.vbe.start), (pitch, start));
    // A block with a picture that reaches past the BIOS's 4 MB of card
    // memory is refused, and the picture stays where it was.
    let last = (4 << 20) - 640 * 480;
    for (at, value) in [(10, 5 << 20), (10, last + 1), (6, 16 << 10)] {
        let good = cpu.bus.read_32(0x30000 + at);
        cpu.bus.write_32(0x30000 + at, value);
        assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 2), 0x014F);
        assert_eq!((cpu.bus.vbe.pitch, cpu.bus.vbe.start), (pitch, start));
        cpu.bus.write_32(0x30000 + at, good);
    }
    // The last start that fits is taken.
    cpu.bus.write_32(0x30000 + 10, last);
    assert_eq!(int10(&mut cpu, 0x4F04, 0, 0x000F, 2), 0x004F);
    assert_eq!(cpu.bus.vbe.start, last);
    // A longer line there would take the picture past the end.
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0002, 648, 0), 0x024F);
    assert_eq!(cpu.bus.vbe.pitch, 640);
}

#[test]
fn the_vga_decodes_whatever_the_command_register_holds() {
    let mut cpu = machine();
    set_config(&mut cpu, 0x04, 0);
    assert_eq!(config(&mut cpu, 0x04) & 0xFFFF, 0);
    assert_eq!(cpu.bus.read_32(REGISTERS), 0xFFFF_FFFF);
    // The ports: the CRTC's cursor register and the DAC.
    cpu.bus.io_write(0x3D4, 0x0E);
    cpu.bus.io_write(0x3D5, 0x12);
    assert_eq!(cpu.bus.io_read(0x3D5), 0x12);
    cpu.bus.io_write(0x3C8, 5);
    for value in [0x11, 0x22, 0x33] {
        cpu.bus.io_write(0x3C9, value);
    }
    cpu.bus.io_write(0x3C7, 5);
    assert_eq!(cpu.bus.io_read(0x3C9), 0x11);
    // The text mode's memory at B8000h, and mode 13h's at A0000h.
    cpu.bus.write_8(0xB8000, b'Z');
    assert_eq!(cpu.bus.read_8(0xB8000), b'Z');
    int10::set_mode(&mut cpu, 0x13);
    cpu.bus.write_8(0xA0000, 0x5A);
    assert_eq!(cpu.bus.read_8(0xA0000), 0x5A);
}

#[test]
fn the_bios_reports_its_four_megabytes_of_card_memory() {
    let mut cpu = machine();
    assert_eq!(reg(&cpu, regs::MEMORY), 64 << 20);
    cpu.set_es(0x3000);
    cpu.set_di(0);
    assert_eq!(int10(&mut cpu, 0x4F00, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bus.read_32(0x30000), u32::from_le_bytes(*b"VESA"));
    // In blocks of 64 KB.
    assert_eq!(cpu.bus.read_16(0x30000 + 18), 64);
    // The write-only `RESET` reads as 0.
    assert_eq!(reg(&cpu, regs::RESET), 0);
}

#[test]
fn an_access_past_a_windows_end_goes_whole_to_its_first_bytes_window() {
    let mut cpu = machine();
    let last = RING + regs::RING_SIZE as usize - 4;
    let end = MEMORY + reg(&cpu, regs::MEMORY) as usize;
    cpu.bus.write_32(RING, 0xAABB_CCDD);
    cpu.bus.write_32(last, 0x1122_3344);

    // The registers with the ring right after them: a read from their
    // last bytes has no byte of the ring, and a write there is dropped.
    set_config(&mut cpu, 0x10, INITIAL_RING - regs::REGISTERS_SIZE);
    assert_eq!(
        cpu.bus.read_32(RING - regs::REGISTERS_SIZE as usize),
        regs::ID_VALUE
    );
    assert_eq!(cpu.bus.read_32(RING - 2), 0);
    assert_eq!(cpu.bus.read_16(RING - 1), 0);
    cpu.bus.write_32(RING - 2, 0xFFFF_FFFF);
    cpu.bus.write_16(RING - 1, 0xFFFF);
    assert_eq!(cpu.bus.read_32(RING), 0xAABB_CCDD);

    // The ring with the registers right after it: its last bytes, and
    // zeros where the registers' first would be.
    let after = RING + regs::RING_SIZE as usize;
    set_config(&mut cpu, 0x10, after as u32);
    assert_eq!(cpu.bus.read_32(after), regs::ID_VALUE);
    assert_eq!(cpu.bus.read_32(after - 2), 0x0000_1122);
    assert_eq!(cpu.bus.read_16(after - 1), 0x0011);
    cpu.bus.write_32(after - 2, 0xA1B2_C3D4);
    assert_eq!(cpu.bus.read_32(last), 0xC3D4_3344);
    cpu.bus.write_16(after - 1, 0x5566);
    assert_eq!(cpu.bus.read_32(last), 0x66D4_3344);
    assert_eq!(cpu.bus.read_32(after), regs::ID_VALUE);
    cpu.bus.write_32(last, 0x1122_3344);

    // The registers over card memory's last 64 KB. An access with all
    // its bytes in card memory is card memory's. One that runs past the
    // end goes whole to the registers, its first byte being in their
    // window too: it reads no byte of card memory and writes none.
    cpu.bus.write_8(end - 2, 0x77);
    cpu.bus.write_8(end - 1, 0x88);
    set_config(&mut cpu, 0x10, end as u32 - regs::REGISTERS_SIZE);
    assert_eq!(cpu.bus.read_16(end - 2), 0x8877);
    assert_eq!(cpu.bus.read_32(end - 4) >> 16, 0x8877);
    assert_eq!(cpu.bus.read_32(end - 2), 0);
    assert_eq!(cpu.bus.read_16(end - 1), 0);
    cpu.bus.write_32(end - 2, 0xFFFF_FFFF);
    cpu.bus.write_16(end - 1, 0xFFFF);
    assert_eq!(cpu.bus.read_16(end - 2), 0x8877);
    set_config(&mut cpu, 0x10, INITIAL_REGISTERS);

    // The ring over card memory's last megabyte, the same: the ring's
    // last bytes, and its bytes written.
    set_config(&mut cpu, 0x18, end as u32 - regs::RING_SIZE);
    assert_eq!(cpu.bus.read_16(end - 2), 0x8877);
    assert_eq!(cpu.bus.read_32(end - 2), 0x0000_1122);
    assert_eq!(cpu.bus.read_16(end - 1), 0x0011);
    cpu.bus.write_32(end - 2, 0xA1B2_C3D4);
    cpu.bus.write_16(end - 1, 0x5566);
    assert_eq!(cpu.bus.read_16(end - 2), 0x8877);
    set_config(&mut cpu, 0x18, INITIAL_RING);
    assert_eq!(cpu.bus.read_32(last), 0x66D4_3344);

    // An access that begins in card memory alone and runs past its end
    // is made byte by byte: card memory's bytes, and for the others
    // nothing, or the window that is there.
    assert_eq!(cpu.bus.read_32(end - 2), 0xFFFF_8877);
    set_config(&mut cpu, 0x18, end as u32);
    assert_eq!(cpu.bus.read_32(end - 2), 0xCCDD_8877);
    cpu.bus.write_32(end - 2, 0x0102_0304);
    assert_eq!(cpu.bus.read_16(end - 2), 0x0304);
    assert_eq!(cpu.bus.read_32(end), 0xAABB_0102);
}

#[test]
fn the_windows_that_decode_follow_the_bars_the_command_register_and_a_loaded_state() {
    let mut cpu = machine();
    cpu.bus.write_32(RING + 8, 0x5566_7788);
    let (registers, ring) = (0xC800_0000usize, 0xC900_0000usize);
    let here = |cpu: &Cpu, registers: usize, ring: usize| {
        (cpu.bus.read_32(registers), cpu.bus.read_32(ring + 8)) == (regs::ID_VALUE, 0x5566_7788)
    };
    let gone = |cpu: &Cpu, registers: usize, ring: usize| {
        (cpu.bus.read_32(registers), cpu.bus.read_32(ring + 8)) == (u32::MAX, u32::MAX)
    };
    assert!(here(&cpu, REGISTERS, RING));

    // A write to a BAR.
    set_config(&mut cpu, 0x10, registers as u32);
    set_config(&mut cpu, 0x18, ring as u32);
    assert!(here(&cpu, registers, ring));
    assert!(gone(&cpu, REGISTERS, RING));

    // A write to the command register.
    set_config(&mut cpu, 0x04, 0x0001);
    assert!(gone(&cpu, registers, ring));
    set_config(&mut cpu, 0x04, 0x0003);
    assert!(here(&cpu, registers, ring));

    // A loaded state: the windows are where the state has the BARs,
    // whatever the machine it is loaded into had.
    let state = rust_dos::savestate::machine::save(&cpu);
    set_config(&mut cpu, 0x10, INITIAL_REGISTERS);
    set_config(&mut cpu, 0x18, INITIAL_RING);
    assert!(here(&cpu, REGISTERS, RING));
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(here(&cpu, registers, ring));
    assert!(gone(&cpu, REGISTERS, RING));
    // And with memory decoding off in the state.
    set_config(&mut cpu, 0x04, 0x0001);
    let off = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(here(&cpu, registers, ring));
    rust_dos::savestate::machine::load(&mut cpu, &off).unwrap();
    assert!(gone(&cpu, registers, ring));
}

#[test]
fn the_screens_gamma_repaints_without_counting_a_frame() {
    let mut cpu = machine();
    show(&mut cpu, 640, 480, Format::X8R8G8B8, 60);
    let frame = cpu.bus.vga.timing().frame_ns();
    for _ in 0..2 {
        pass(&mut cpu, frame);
        cpu.bus.sync_display();
    }
    cpu.bus.vga.clear_dirty();
    let before = cpu.bus.frames_drawn;
    // The user's setting changes the picture; the program drew nothing.
    cpu.bus.set_toadforce_gamma(Some(2.0));
    assert!(cpu.bus.vga.dirty);
    for _ in 0..2 {
        pass(&mut cpu, frame);
        cpu.bus.sync_display();
    }
    assert_eq!(cpu.bus.frames_drawn, before);
}
