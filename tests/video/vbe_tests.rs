//! The VESA BIOS Extensions: INT 10h AX=4Fxxh, banked and linear video
//! memory, and the picture VESA modes make.

use crate::pmrig;

use iced_x86::Register;
use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::video::vbe::{LFB_BASE, VRAM_SIZE};
use rust_dos::video::vesa_setup::VesaSetup;
use rust_dos::video::{self, Frame, VideoMode};
use std::path::PathBuf;

const BUF: usize = 0x30000; // 3000:0000

fn machine() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_es(0x3000);
    cpu.set_di(0);
    cpu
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

fn set_mode(cpu: &mut Cpu, mode: u16) {
    assert_eq!(int10(cpu, 0x4F02, mode, 0, 0), 0x004F, "mode {:X}", mode);
}

/// The rendered picture's pixel at (x, y).
fn pixel(cpu: &mut Cpu, x: usize, y: usize) -> (u8, u8, u8) {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    cpu.bus.vga.mark_dirty_full();
    video::render_screen(&mut frame, &cpu.bus);
    let i = (y * width as usize + x) * 4;
    (frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2])
}

/// The mode list of the VbeInfoBlock at `BUF`, through its far pointer.
fn mode_list(cpu: &Cpu) -> Vec<u16> {
    let ptr = cpu.bus.read_32(BUF + 14);
    let at = ((ptr >> 16) as usize) * 16 + (ptr & 0xFFFF) as usize;
    (0..)
        .map(|i| cpu.bus.read_16(at + i * 2))
        .take_while(|&m| m != 0xFFFF)
        .collect()
}

/// Function 00h's VbeInfoBlock at `BUF`, of VBE 2.0 with `vbe2`.
fn controller_info(cpu: &mut Cpu, vbe2: bool) {
    let signature = if vbe2 { *b"VBE2" } else { [0; 4] };
    for (i, &b) in signature.iter().enumerate() {
        cpu.bus.write_8(BUF + i, b);
    }
    assert_eq!(int10(cpu, 0x4F00, 0, 0, 0), 0x004F);
}

#[test]
fn controller_info_in_both_sizes() {
    let mut cpu = machine();
    cpu.bus.write_8(BUF + 256, 0xAA);
    assert_eq!(int10(&mut cpu, 0x4F00, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bus.read_32(BUF), u32::from_le_bytes(*b"VESA"));
    assert_eq!(cpu.bus.read_16(BUF + 4), 0x0200);
    assert_eq!(cpu.bus.read_16(BUF + 18), 64, "4 MB");
    assert_eq!(cpu.bus.read_8(BUF + 256), 0xAA, "a VBE 1.x block is 256 bytes");
    let modes = mode_list(&cpu);
    assert_eq!(modes.len(), 17 + 6);
    assert!(modes.contains(&0x101) && modes.contains(&0x118));
    assert_eq!(
        modes[16..18],
        [0x213, 0x107],
        "the OEM mode after the standard ones, then the larger ones"
    );

    // VBE 2.0: 512 bytes, with the list and strings in the buffer.
    for (i, &b) in b"VBE2".iter().enumerate() {
        cpu.bus.write_8(BUF + i, b);
    }
    assert_eq!(int10(&mut cpu, 0x4F00, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bus.read_32(BUF), u32::from_le_bytes(*b"VESA"));
    assert_eq!(cpu.bus.read_32(BUF + 14), 0x3000_0022, "mode list at 3000:0022");
    assert_eq!(mode_list(&cpu), modes);
    let oem = cpu.bus.read_32(BUF + 6);
    assert_eq!(oem >> 16, 0x3000);
    assert_eq!(cpu.bus.read_8(BUF + (oem & 0xFFFF) as usize), b'r');
}

#[test]
fn mode_info() {
    let mut cpu = machine();
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x101, 0), 0x004F);
    assert_eq!(cpu.bus.read_16(BUF), 0x009B);
    assert_eq!(cpu.bus.read_16(BUF + 8), 0xA000);
    assert_eq!((cpu.bus.read_16(BUF + 16), cpu.bus.read_16(BUF + 18), cpu.bus.read_16(BUF + 20)), (640, 640, 480));
    assert_eq!((cpu.bus.read_8(BUF + 25), cpu.bus.read_8(BUF + 27)), (8, 4));
    assert_eq!(cpu.bus.read_32(BUF + 40), LFB_BASE as u32);

    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x111, 0), 0x004F);
    assert_eq!((cpu.bus.read_8(BUF + 25), cpu.bus.read_8(BUF + 27)), (16, 6));
    let masks: Vec<u8> = (31..39).map(|i| cpu.bus.read_8(BUF + i)).collect();
    assert_eq!(masks, [5, 11, 6, 5, 5, 0, 0, 0]);

    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x118, 0), 0x004F);
    assert_eq!((cpu.bus.read_16(BUF + 16), cpu.bus.read_8(BUF + 25)), (4096, 32));

    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x102, 0), 0x014F);
}

/// Function 01h writes the whole 256-byte ModeInfoBlock, the fields past
/// VBE 2.0's zeroed, as VBE 1.1 and later BIOSes do, and nothing after
/// it. Function 00h writes 256 bytes for a VBE 1.x caller and 512 for
/// one that asks for VBE 2.0.
#[test]
fn info_blocks_are_written_whole_and_no_further() {
    let mut cpu = machine();
    let fill = |cpu: &mut Cpu| {
        for i in 0..0x300 {
            cpu.bus.write_8(BUF + i, 0xAA);
        }
    };
    // The last byte of the buffer that changed, if any did.
    let changed = |cpu: &Cpu| {
        (0..0x300)
            .filter(|&i| cpu.bus.read_8(BUF + i) != 0xAA)
            .max()
    };
    fill(&mut cpu);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x100, 0), 0x004F);
    assert_eq!(changed(&cpu), Some(0xFF));
    // Reserved from OffScreenMemSize's end (32h) on: zero.
    assert!((0x32..0x100).all(|i| cpu.bus.read_8(BUF + i) == 0));

    fill(&mut cpu);
    assert_eq!(int10(&mut cpu, 0x4F00, 0, 0, 0), 0x004F);
    assert_eq!(
        changed(&cpu),
        Some(0xFF),
        "a VBE 1.x block, reserved part zeroed"
    );

    fill(&mut cpu);
    controller_info(&mut cpu, true);
    assert_eq!(changed(&cpu), Some(0x1FF), "VBE 2.0's, OemData zeroed");
}

/// 640x400 in truecolour, mode 213h as S3 cards such as Diamond's
/// Stealth64 Video have it: the generic Super VGA lists and sets it, so
/// programs that choose by size and colours (SDL3's DOS video) find it.
/// An S3 Trio64 has its own BIOS's modes, without it.
#[test]
fn the_oem_640x400_truecolour_mode() {
    let mut cpu = machine();
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x213, 0), 0x004F);
    assert_eq!(cpu.bus.read_16(BUF), 0x009B);
    let size = (
        cpu.bus.read_16(BUF + 18),
        cpu.bus.read_16(BUF + 20),
        cpu.bus.read_8(BUF + 25),
    );
    assert_eq!(size, (640, 400, 32));
    assert_eq!(cpu.bus.read_16(BUF + 16), 2560, "bytes per scan line");
    assert_eq!(cpu.bus.read_32(BUF + 40), LFB_BASE as u32);

    set_mode(&mut cpu, 0x4213);
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
    assert!((cpu.bus.vga.timing().hz() - 70.09).abs() < 0.05);
    assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 0x4213);
    cpu.bus.write_32(LFB_BASE + (10 * 640 + 20) * 4, 0x0012_3456);
    assert_eq!(pixel(&mut cpu, 20, 10), (0x12, 0x34, 0x56));

    // Bit 9 belongs to the number: 213h isn't mode 13h.
    set_mode(&mut cpu, 0x03);
    assert_eq!(int10(&mut cpu, 0x4F02, 0x213, 0, 0), 0x004F);
    assert_eq!(cpu.bus.vbe.mode.map(|m| m.number), Some(0x213));

    // The S3's list, in the ROM for VBE 1.x and in the buffer for 2.0.
    let setup = VideoSetup {
        adapter: Adapter::S3,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x213, 0), 0x014F);
    assert_eq!(int10(&mut cpu, 0x4F02, 0x213, 0, 0), 0x014F);
    for vbe2 in [false, true] {
        controller_info(&mut cpu, vbe2);
        let modes = mode_list(&cpu);
        assert_eq!(modes.len(), 16, "VBE 2.0: {vbe2}");
        assert!(!modes.contains(&0x213), "VBE 2.0: {vbe2}");
    }

    // Back on the generic Super VGA, the ROM's list has it again.
    bios::install(&mut cpu.bus, VideoSetup::default());
    controller_info(&mut cpu, false);
    assert_eq!(mode_list(&cpu)[16], 0x213);
}

#[test]
fn modes_switch_and_come_back() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);
    assert_eq!(cpu.bus.display_size(), (640, 480));
    assert_eq!(video::frame_size(&cpu.bus), (640, 480));
    assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 0x101);
    assert!((cpu.bus.vga.timing().hz() - 59.94).abs() < 0.05);

    // Palette writes don't make the VGA side mode 13h.
    cpu.bus.io_write(0x3C8, 1);
    for v in [10, 20, 30] {
        cpu.bus.io_write(0x3C9, v);
    }
    assert_eq!(cpu.bus.video_mode, VideoMode::Vesa);

    // Small modes are doubled.
    set_mode(&mut cpu, 0x10E | 0x4000);
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
    assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 0x410E);

    // A standard mode ends it, through 4F02 or AH=00h.
    set_mode(&mut cpu, 0x03);
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    set_mode(&mut cpu, 0x105);
    int10(&mut cpu, 0x0013, 0, 0, 0);
    assert_eq!(cpu.bus.video_mode, VideoMode::Graphics320x200);
    assert!(cpu.bus.vbe.mode.is_none());
}

#[test]
fn banked_and_linear_video_memory() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    // Pixel (0, 200) is at 128000: bank 1, offset 62464.
    assert_eq!(int10(&mut cpu, 0x4F05, 0x0000, 0, 1), 0x004F);
    cpu.bus.write_8(0xA0000 + 62464, 0x0F);
    assert_eq!(cpu.bus.vbe.vram[128_000], 0x0F);
    assert_eq!(pixel(&mut cpu, 0, 200), cpu.bus.vga.get_rgb(0x0F));
    assert_eq!(int10(&mut cpu, 0x4F05, 0x0100, 0, 0), 0x004F);
    assert_eq!(cpu.dx(), 1);
    assert_eq!(int10(&mut cpu, 0x4F05, 0x0000, 0, 64), 0x014F, "past the 4 MB");

    // The linear frame buffer, in all access sizes.
    cpu.bus.write_8(LFB_BASE + 5, 0x22);
    cpu.bus.write_16(LFB_BASE + 6, 0x4433);
    cpu.bus.write_32(LFB_BASE + 8, 0x8877_6655);
    assert_eq!(&cpu.bus.vbe.vram[5..12], &[0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    assert_eq!(cpu.bus.read_32(LFB_BASE + 4), 0x4433_2200);
    assert_eq!(cpu.bus.read_16(LFB_BASE + 7), 0x5544);
    assert_eq!(cpu.bus.read_8(LFB_BASE + 11), 0x88);
}

#[test]
fn word_and_dword_writes_into_the_bank_window_are_their_bytes() {
    // Each write lands where its bytes written one at a time would, on a
    // bank in the middle, at the window's end and with the Vérité's byte
    // swapping (`host_xor`), which scatters a dword's bytes.
    for host_xor in [0, 2] {
        let mut whole = machine();
        let mut bytes = machine();
        for cpu in [&mut whole, &mut bytes] {
            set_mode(cpu, 0x101);
            assert_eq!(int10(cpu, 0x4F05, 0x0000, 0, 2), 0x004F);
            cpu.bus.vbe.host_xor = host_xor;
            cpu.bus.vga.dirty = false;
            cpu.bus.vga.dirty_y_min = u32::MAX;
            cpu.bus.vga.dirty_y_max = 0;
        }
        let writes: [(usize, u32, usize); 6] = [
            (0xA0010, 0x8877_6655, 4),
            (0xA7FFE, 0x4433_2211, 4),
            (0xA9001, 0xBBAA, 2),
            (0xAFFFD, 0xDDCC_BBAA, 4),
            (0xAFFFF, 0x1122, 2),
            // With `host_xor` 2, its first and last bytes are 3 apart.
            (0xA3001, 0x0102_0304, 4),
        ];
        for (addr, value, size) in writes {
            if size == 4 {
                whole.bus.write_32(addr, value);
            } else {
                whole.bus.write_16(addr, value as u16);
            }
            for (i, byte) in value.to_le_bytes()[..size].iter().enumerate() {
                bytes.bus.write_8(addr + i, *byte);
            }
        }
        let (p, q) = (&whole.bus.vbe.vram, &bytes.bus.vbe.vram);
        assert_eq!(p.len(), q.len(), "host_xor {host_xor}");
        let differs = p.iter().zip(q.iter()).position(|(x, y)| x != y);
        assert_eq!(differs, None, "host_xor {host_xor}: first differing byte");
        let rows = |cpu: &Cpu| (cpu.bus.vga.dirty_y_min, cpu.bus.vga.dirty_y_max);
        assert_eq!(rows(&whole), rows(&bytes), "host_xor {host_xor}");
        assert_eq!(p[0x20010 ^ host_xor], 0x55, "host_xor {host_xor}");
        // The unaligned dword at A3001h spans two four-byte groups.
        // Swapping the two words of each group leaves holes between
        // the bytes, which a linear four-byte store would overwrite.
        let expected = if host_xor == 0 {
            [0, 4, 3, 2, 1, 0, 0, 0]
        } else {
            [3, 2, 0, 4, 0, 0, 1, 0]
        };
        assert_eq!(p[0x23000..0x23008], expected, "host_xor {host_xor}");
    }
}

#[test]
fn the_window_function_switches_banks_with_a_far_call() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x103);
    assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x103, 0), 0x004F);
    let window_function = cpu.bus.read_32(BUF + 12);
    // CALL FAR [window function]; HLT, with BX=0 and DX=3.
    let code = [0x9A, window_function as u8, (window_function >> 8) as u8, (window_function >> 16) as u8, (window_function >> 24) as u8, 0xF4];
    for (i, &b) in code.iter().enumerate() {
        cpu.bus.write_8(0x20000 + i, b);
    }
    cpu.set_cs(0x2000);
    cpu.set_ip(0);
    cpu.set_ss(0x4000);
    cpu.set_sp(0x1000);
    cpu.set_bx(0);
    cpu.set_dx(3);
    for _ in 0..10 {
        if cpu.cs() == 0x2000 && cpu.ip() == 5 {
            break;
        }
        cpu.step();
    }
    assert_eq!((cpu.cs(), cpu.ip()), (0x2000, 5));
    assert_eq!(cpu.bus.vbe.bank, 3);
}

#[test]
fn scan_lines_and_display_start() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0000, 1024, 0), 0x004F);
    assert_eq!((cpu.bx(), cpu.cx(), cpu.dx()), (1024, 1024, 4096));
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0003, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 8736, "4 MB over 480 lines, in steps of 8 bytes");
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0000, 20000, 0), 0x024F);

    // The display start takes effect at the next retrace.
    cpu.bus.vbe.vram[1024 * 10 + 4] = 9;
    assert_eq!(int10(&mut cpu, 0x4F07, 0x0000, 4, 10), 0x004F);
    assert_eq!(cpu.bus.vbe.start, 1024 * 10 + 4);
    assert_ne!(pixel(&mut cpu, 0, 0), cpu.bus.vga.get_rgb(9));
    let frame_instructions = cpu.bus.vga.timing().frame_ns() * cpu.bus.clock.cycles_per_ms() as u64 / 1_000_000;
    cpu.bus.clock.icount += frame_instructions;
    cpu.bus.sync_display();
    assert_eq!(pixel(&mut cpu, 0, 0), cpu.bus.vga.get_rgb(9));
    assert_eq!(int10(&mut cpu, 0x4F07, 0x0001, 0, 0), 0x004F);
    assert_eq!((cpu.cx(), cpu.dx()), (4, 10));
}

/// The Offset register (CRTC 13h) holds a VESA mode's line length in
/// 8-byte units, and a write of it changes the line length, as a
/// Cirrus GD5434's and an S3 Trio64's BIOSes and cards do
/// (`data/vesa-offset-register.txt`). Are You Afraid of the Dark makes
/// its lines 1024 bytes long this way (#3278).
#[test]
fn the_offset_register_sets_the_line_length_in_vesa_modes() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    let offset = |cpu: &mut Cpu| {
        cpu.bus.io_write(0x3D4, 0x13);
        cpu.bus.io_read(0x3D5)
    };
    assert_eq!(offset(&mut cpu), 80, "the mode set programs it: 640 bytes over 8");

    // The game's own steps: 640 bytes over the register's 80 is 8 bytes
    // a unit, and 1024 bytes are 128 of them.
    cpu.bus.io_write(0x3D4, 0x13);
    cpu.bus.io_write(0x3D5, 128);
    assert_eq!(cpu.bus.vbe.pitch, 1024);
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0001, 0, 0), 0x004F);
    assert_eq!(cpu.bx(), 1024);

    // Function 06h writes it in turn.
    assert_eq!(int10(&mut cpu, 0x4F06, 0x0002, 800, 0), 0x004F);
    assert_eq!(offset(&mut cpu), 100);

    // A pitch past the register's 8 bits keeps its higher units: 2048
    // bytes are 256 of them, with 0 in the register.
    set_mode(&mut cpu, 0x117);
    assert_eq!(cpu.bus.vbe.pitch, 2048);
    assert_eq!(offset(&mut cpu), 0);
    cpu.bus.io_write(0x3D4, 0x13);
    cpu.bus.io_write(0x3D5, 4);
    assert_eq!(cpu.bus.vbe.pitch, 2080);

    // In a VGA mode the register is the VGA's own.
    set_mode(&mut cpu, 0x13);
    cpu.bus.io_write(0x3D4, 0x13);
    cpu.bus.io_write(0x3D5, 0x50);
    assert_eq!(cpu.bus.vbe.pitch, 2080);
}

#[test]
fn a_write_across_the_display_start_repaints_the_top_row() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x111);
    cpu.bus.vbe.latched_start = 0x1202;
    let clean = |cpu: &mut Cpu| {
        cpu.bus.vga.dirty = false;
        cpu.bus.vga.dirty_y_min = u32::MAX;
        cpu.bus.vga.dirty_y_max = 0;
    };
    let rows = |cpu: &Cpu| (cpu.bus.vga.dirty, cpu.bus.vga.dirty_y_min, cpu.bus.vga.dirty_y_max);
    // Wholly before the display start: not shown.
    clean(&mut cpu);
    cpu.bus.write_32(LFB_BASE + 0x11FC, 0x1234_5678);
    assert_eq!(rows(&cpu), (false, u32::MAX, 0));
    // Its last two bytes are the top row's first pixel.
    cpu.bus.write_32(LFB_BASE + 0x1200, 0x1234_5678);
    assert_eq!(rows(&cpu), (true, 0, 1));
}

#[test]
// The literals are grouped by colour channel.
#[allow(clippy::unusual_byte_groupings)]
fn direct_color_pixels() {
    let mut cpu = machine();
    // 15 bits: 0RRRRRGG GGGBBBBB.
    set_mode(&mut cpu, 0x110 | 0x4000);
    cpu.bus.write_16(LFB_BASE + 2, 0b0_11111_00000_10000);
    assert_eq!(pixel(&mut cpu, 1, 0), (0xFF, 0, 0x84));
    // 16 bits: RRRRRGGG GGGBBBBB.
    set_mode(&mut cpu, 0x111 | 0x4000);
    cpu.bus.write_16(LFB_BASE, 0b00000_111111_00000);
    assert_eq!(pixel(&mut cpu, 0, 0), (0, 0xFF, 0));
    // 32 bits: blue, green, red, unused.
    set_mode(&mut cpu, 0x112 | 0x4000);
    cpu.bus.write_32(LFB_BASE + 4 * 641, 0x0012_3456);
    assert_eq!(pixel(&mut cpu, 1, 1), (0x12, 0x34, 0x56));
    // 320x200 is shown doubled.
    set_mode(&mut cpu, 0x10E | 0x4000);
    cpu.bus.write_16(LFB_BASE + 2 * (320 + 1), 0xFFFF);
    assert_eq!(pixel(&mut cpu, 3, 3), (0xFF, 0xFF, 0xFF));
    assert_eq!(pixel(&mut cpu, 1, 1), (0, 0, 0));
}

#[test]
fn every_depth_is_drawn_pixel_for_pixel() {
    // Random video memory in each depth, at 1x and 2x, against the
    // conversion of each pixel.
    let five = |v: u16| ((v << 3) | (v >> 2)) as u8;
    for (mode, width, height, bpp) in
        [(0x101u16, 640usize, 480usize, 8u8), (0x10D, 320, 200, 15), (0x10E, 320, 200, 16), (0x10F, 320, 200, 32), (0x110, 640, 480, 15), (0x111, 640, 480, 16), (0x112, 640, 480, 32)]
    {
        let mut cpu = machine();
        set_mode(&mut cpu, mode | 0x4000);
        let bytes = if bpp == 32 { 4 } else { bpp.div_ceil(8) as usize };
        let mut seed = 0x2545_F491u32 ^ mode as u32;
        let mut mem = vec![0u8; width * height * bytes];
        for (i, b) in mem.iter_mut().enumerate() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *b = seed as u8;
            cpu.bus.write_8(LFB_BASE + i, *b);
        }
        let (fw, fh) = video::frame_size(&cpu.bus);
        let mut frame = Frame::new(fw, fh);
        cpu.bus.vga.mark_dirty_full();
        video::render_screen(&mut frame, &cpu.bus);
        let scale = fw as usize / width;
        for y in 0..height * scale {
            for x in 0..width * scale {
                let at = (y / scale * width + x / scale) * bytes;
                let p = &mem[at..at + bytes];
                let v = u16::from_le_bytes([p[0], *p.get(1).unwrap_or(&0)]);
                let want = match bpp {
                    8 => cpu.bus.vga.get_rgb(p[0] & cpu.bus.vga.dac_mask),
                    15 => (five(v >> 10 & 31), five(v >> 5 & 31), five(v & 31)),
                    16 => (five(v >> 11), (((v >> 5 & 63) << 2) | ((v >> 5 & 63) >> 4)) as u8, five(v & 31)),
                    _ => (p[2], p[1], p[0]),
                };
                let i = (y * fw as usize + x) * 4;
                assert_eq!(
                    (frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]),
                    want,
                    "mode {:X} at {}, {}", mode, x, y
                );
            }
        }
    }
}

#[test]
fn eight_bit_dac_and_palette_data() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    // Entries 1 and 2 as blue, green, red, padding.
    for (i, &b) in [0x3F, 0x00, 0x00, 0, 0x00, 0x20, 0x3F, 0].iter().enumerate() {
        cpu.bus.write_8(BUF + i, b);
    }
    assert_eq!(int10(&mut cpu, 0x4F09, 0x0000, 2, 1), 0x004F);
    assert_eq!(cpu.bus.vga.get_rgb(1), (0, 0, 0xFC));
    assert_eq!(cpu.bus.vga.get_rgb(2), (0xFC, 0x80, 0));

    assert_eq!(int10(&mut cpu, 0x4F08, 0x0800, 0, 0), 0x004F);
    assert_eq!(cpu.get_reg8(Register::BH), 8);
    for (i, &b) in [0xFF, 0x80, 0x01, 0].iter().enumerate() {
        cpu.bus.write_8(BUF + i, b);
    }
    assert_eq!(int10(&mut cpu, 0x4F09, 0x0000, 1, 3), 0x004F);
    assert_eq!(cpu.bus.vga.get_rgb(3), (0x01, 0x80, 0xFF));
    assert_eq!(int10(&mut cpu, 0x4F09, 0x0001, 1, 3), 0x004F);
    assert_eq!((0..4).map(|i| cpu.bus.read_8(BUF + i)).collect::<Vec<_>>(), [0xFF, 0x80, 0x01, 0]);
    // A mode set goes back to 6 bits.
    set_mode(&mut cpu, 0x101);
    assert_eq!(int10(&mut cpu, 0x4F08, 0x0001, 0, 0), 0x004F);
    assert_eq!(cpu.get_reg8(Register::BH), 6);
}

#[test]
fn the_mouse_spans_the_vesa_screen() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x103);
    cpu.set_ax(0);
    rust_dos::interrupts::int33::handle(&mut cpu);
    assert_eq!((cpu.bus.mouse.max_x, cpu.bus.mouse.max_y), (799, 599));
}

#[test]
fn the_shell_takes_back_vesa_and_the_mouse_handler() {
    let mut cpu = machine();
    set_mode(&mut cpu, 0x101);
    // INT 33h AX=000Ch: event handler 2000:0000 for all events.
    cpu.set_ax(0x000C);
    cpu.set_cx(0x7F);
    cpu.set_es(0x2000);
    cpu.set_dx(0);
    rust_dos::interrupts::int33::handle(&mut cpu);
    assert_eq!(cpu.bus.mouse.callback_cs, 0x2000);

    cpu.load_shell();
    assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    assert!(cpu.bus.vbe.mode.is_none());
    assert_eq!((cpu.bus.mouse.callback_cs, cpu.bus.mouse.callback_mask), (0, 0));
}

#[test]
fn the_protected_mode_interface_runs_in_a_32_bit_segment() {
    use iced_x86::code_asm::{bl, cx, dx, eax, edi};
    let mut rig = pmrig::Rig::new();
    let cpu = &mut rig.cpu;
    set_mode(cpu, 0x101);
    assert_eq!(int10(cpu, 0x4F0A, 0, 0, 0), 0x004F);
    let table = (cpu.es() as u32) << 4 | cpu.di() as u32;
    assert!(cpu.cx() > 8);
    let routine = |cpu: &Cpu, i: u32| table + cpu.bus.read_16((table + i * 2) as usize) as u32;
    let (set_window, set_start, set_palette) = (routine(cpu, 0), routine(cpu, 1), routine(cpu, 2));
    let ports = routine(cpu, 3) as usize;
    assert_eq!(cpu.bus.read_16(ports), 0x3D4);

    // Palette entry 7 as blue, green, red, padding.
    rig.write32(pmrig::DATA, 0x0030_2010);
    rig.run(|a| {
        a.mov(bl, 0)?;
        a.mov(dx, 5u32)?;
        a.mov(eax, set_window)?;
        a.call(eax)?;
        // Display start 21234h doublewords.
        a.mov(bl, 0)?;
        a.mov(cx, 0x1234u32)?;
        a.mov(dx, 0x0002u32)?;
        a.mov(eax, set_start)?;
        a.call(eax)?;
        a.mov(bl, 0)?;
        a.mov(cx, 1u32)?;
        a.mov(dx, 7u32)?;
        a.mov(edi, pmrig::DATA)?;
        a.mov(eax, set_palette)?;
        a.call(eax)?;
        // And again, waiting for the retrace.
        a.mov(bl, 0x80)?;
        a.mov(cx, 0x0010u32)?;
        a.mov(dx, 0u32)?;
        a.mov(eax, set_start)?;
        a.call(eax)?;
        a.hlt()?;
        Ok(())
    });
    let cpu = &mut rig.cpu;
    assert_eq!(cpu.bus.vbe.bank, 5);
    assert_eq!(&cpu.bus.vga.palette[21..24], &[0x30, 0x20, 0x10]);
    // The retrace began as the call returned: the new start shows.
    assert_eq!(cpu.bus.vbe.start, 0x40);
    assert_eq!(cpu.bus.vbe.latched_start, 0x40);
    assert_ne!(cpu.bus.io_read(0x3DA) & 0x08, 0, "in the retrace");
}

/// A machine whose `extra_vesa_modes` and `vesa_memory` are `modes` and
/// `memory`.
fn machine_with(adapter: Adapter, modes: &str, memory: &str) -> Box<Cpu> {
    let mut cpu = machine();
    cpu.bus.vesa = VesaSetup {
        modes: VesaSetup::parse_modes(modes).unwrap(),
        memory: VesaSetup::parse_memory(memory).unwrap(),
    };
    let setup = VideoSetup {
        adapter,
        ..Default::default()
    };
    cpu.bus.configure_voodoo(adapter.voodoo_board());
    bios::install(&mut cpu.bus, setup);
    cpu
}

/// The mode's number, and pitch and pages, of the listed mode of a size,
/// as a program looks for it: through the list and each mode's
/// information (VBE 2.0, functions 00h and 01h).
fn listed(cpu: &mut Cpu, width: u16, height: u16, bpp: u8) -> Option<(u16, u16, u8)> {
    controller_info(cpu, false);
    mode_list(cpu).into_iter().find_map(|number| {
        assert_eq!(int10(cpu, 0x4F01, 0, number, 0), 0x004F, "{number:X}");
        let word = |at: usize| cpu.bus.read_16(BUF + at);
        let size = (word(18), word(20), cpu.bus.read_8(BUF + 25));
        (size == (width, height, bpp)).then(|| (number, word(16), cpu.bus.read_8(BUF + 29)))
    })
}

/// `extra_vesa_modes=none` leaves the BIOS as it was before it had larger
/// modes: the list has the same bytes in the same place of the ROM, and
/// no larger mode can be asked for or set.
#[test]
fn without_extra_modes_the_list_is_the_one_up_to_1024x768() {
    const USUAL: [u16; 18] = [
        0x100, 0x101, 0x103, 0x105, 0x10D, 0x10E, 0x10F, 0x110, 0x111, 0x112, 0x113, 0x114,
        0x115, 0x116, 0x117, 0x118, 0x213, 0xFFFF,
    ];
    let mut cpu = machine_with(Adapter::Svga, "none", "auto");
    controller_info(&mut cpu, false);
    assert_eq!(cpu.bus.read_32(BUF + 14), 0xC000_0180);
    assert_eq!(cpu.bus.read_16(BUF + 18), 64, "4 MB");
    let bytes = |cpu: &Cpu, at: usize| -> Vec<u8> {
        (0..2 * USUAL.len()).map(|i| cpu.bus.read_8(at + i)).collect()
    };
    let usual: Vec<u8> = USUAL.iter().flat_map(|m| m.to_le_bytes()).collect();
    assert_eq!(bytes(&cpu, 0xC0180), usual);
    // VBE 2.0's, in the program's buffer.
    controller_info(&mut cpu, true);
    assert_eq!(cpu.bus.read_32(BUF + 14), 0x3000_0022);
    assert_eq!(bytes(&cpu, BUF + 0x22), usual);
    for number in [0x107, 0x119, 0x11C, 0x11E, 0x140] {
        assert_ne!(int10(&mut cpu, 0x4F01, 0, number, 0), 0x004F, "{number:X}");
        assert_ne!(int10(&mut cpu, 0x4F02, number, 0, 0), 0x004F, "{number:X}");
    }
}

/// A larger mode has room for three pictures by itself, as a program that
/// flips between two without waiting for the retrace shows them half
/// drawn. The total and the other modes stay at 4 MB, and so does a
/// `vesa_memory` the user sets.
#[test]
fn a_larger_mode_has_three_pictures_and_the_others_4_mb() {
    let pages = |cpu: &mut Cpu, number: u16| {
        assert_eq!(int10(cpu, 0x4F01, 0, number, 0), 0x004F);
        cpu.bus.read_8(BUF + 29) as u32 + 1
    };
    let total = |cpu: &mut Cpu| {
        controller_info(cpu, false);
        cpu.bus.read_16(BUF + 18)
    };
    let mut cpu = machine_with(Adapter::Svga, "auto", "auto");
    let mut plain = machine_with(Adapter::Svga, "none", "auto");
    for number in [0x100, 0x101, 0x103, 0x105, 0x111, 0x112, 0x115, 0x117, 0x118, 0x213] {
        assert_eq!(pages(&mut cpu, number), pages(&mut plain, number), "{number:X}");
    }
    for number in [0x107, 0x119, 0x11A, 0x11C, 0x11D, 0x11E] {
        assert!(pages(&mut cpu, number) >= 3, "{number:X}");
    }
    assert_eq!(total(&mut cpu), 64);
    set_mode(&mut cpu, 0x411C);
    // The third picture can be written and shown.
    let last = 3 * 1600 * 1200 - 1;
    cpu.bus.write_8(LFB_BASE + last, 0x5A);
    assert_eq!(int10(&mut cpu, 0x4F07, 0x0000, 0, 2400), 0x004F);
    // The same mode with banks, its memory kept.
    set_mode(&mut cpu, 0x811C);
    assert_eq!(int10(&mut cpu, 0x4F05, 0, 0, (last >> 16) as u16), 0x004F);
    assert_eq!(cpu.bus.read_8(0xA0000 + (last & 0xFFFF)), 0x5A);
    assert_eq!(total(&mut cpu), 64);
    // Another mode has 4 MB again, whether a VESA mode or not.
    for next in [0x4101, 0x0003] {
        set_mode(&mut cpu, 0x411C);
        assert_eq!(cpu.bus.vbe.vram.len(), 8 << 20);
        set_mode(&mut cpu, next);
        let vbe = &cpu.bus.vbe;
        assert_eq!((vbe.memory, vbe.vram.len()), (VRAM_SIZE, VRAM_SIZE));
    }
    let mut fixed = machine_with(Adapter::Svga, "auto", "4");
    assert_eq!(pages(&mut fixed, 0x11C), 2);
}

/// Bit 15 of the mode number has a mode set not clear the video memory,
/// also where the next mode has another size of it: what fits stays, what
/// is new is black, and nothing is reached past its end. VBE 2.0 (4.5)
/// leaves the contents undefined, so this is rust-dos's own choice.
#[test]
fn modes_of_other_memory_sizes_keep_what_is_there() {
    const MB: usize = 1 << 20;
    let mut cpu = machine_with(Adapter::Svga, "auto", "auto");
    let marks = [0, 4 * MB - 1, 8 * MB - 1, 16 * MB - 1];
    let mark = |cpu: &mut Cpu, from: usize| {
        let memory = cpu.bus.vbe.memory;
        for &at in marks.iter().filter(|&&at| at >= from && at < memory) {
            cpu.bus.write_8(LFB_BASE + at, 0x5A);
        }
    };
    let set = |cpu: &Cpu| marks.map(|at| cpu.bus.vbe.vram.get(at).copied());
    let (there, black) = (Some(0x5A), Some(0));
    set_mode(&mut cpu, 0x4101);
    mark(&mut cpu, 0);
    assert_eq!(set(&cpu), [there, there, None, None]);
    // To 1600x1200 with 8 bits, and from there to 16 bits.
    set_mode(&mut cpu, 0xC11C);
    assert_eq!(set(&cpu), [there, there, black, None]);
    mark(&mut cpu, 4 * MB);
    set_mode(&mut cpu, 0xC11E);
    assert_eq!(set(&cpu), [there, there, there, black]);
    mark(&mut cpu, 8 * MB);
    // The last page of the 16 MB is shown, and its last bank set, when
    // the next mode has less.
    set_mode(&mut cpu, 0x811E);
    let last = 3 * 1200;
    assert_eq!(int10(&mut cpu, 0x4F07, 0x0000, 0, last), 0x004F);
    assert_eq!(int10(&mut cpu, 0x4F05, 0, 0, 255), 0x004F);
    set_mode(&mut cpu, 0xC11C);
    assert_eq!(set(&cpu), [there, there, there, None]);
    assert_eq!((cpu.bus.vbe.start, cpu.bus.vbe.bank), (0, 0));
    next_picture(&mut cpu);
    assert_eq!(pixel(&mut cpu, 0, 0), cpu.bus.vga.get_rgb(0x5A));
    set_mode(&mut cpu, 0xC101);
    assert_eq!(set(&cpu), [there, there, None, None]);
    assert_eq!(pixel(&mut cpu, 0, 0), cpu.bus.vga.get_rgb(0x5A));
    // Without the bit it is black.
    set_mode(&mut cpu, 0x411C);
    assert_eq!(set(&cpu), [black, black, black, None]);
}

/// Let the time of a picture pass.
fn next_picture(cpu: &mut Cpu) {
    let cycles = cpu.bus.vga.timing().frame_ns() * cpu.bus.clock.cycles_per_ms() as u64;
    cpu.bus.clock.icount += cycles / 1_000_000;
    cpu.bus.sync_display();
}

/// A size the user adds is a mode like the others: listed, set, banked and
/// linear to its last pixel, and shown with a second page to flip to.
#[test]
fn a_size_of_the_users_is_a_mode_in_every_depth() {
    let mut cpu = machine_with(Adapter::Svga, "1366x768, 1920x1080", "auto");
    controller_info(&mut cpu, false);
    assert_eq!(cpu.bus.read_16(BUF + 18), 512, "32 MB in 64 KB blocks");
    // The usual modes, all eight larger ones, and the two sizes'.
    assert_eq!(mode_list(&cpu).len(), 17 + 8 + 8);
    for (bpp, bytes, pages) in [(8, 1, 16), (15, 2, 8), (16, 2, 8), (32, 4, 4)] {
        let (number, pitch, more_pages) = listed(&mut cpu, 1920, 1080, bpp).unwrap();
        assert_eq!((pitch, more_pages), (1920 * bytes, pages - 1), "{bpp}");
        set_mode(&mut cpu, 0x4000 | number);
        assert_eq!(video::frame_size(&cpu.bus), (1920, 1080));
        assert_eq!(int10(&mut cpu, 0x4F03, 0, 0, 0), 0x004F);
        assert_eq!(cpu.bx() & 0x1FF, number);
        // The last pixel of the second page, linear, then the same byte
        // through the window.
        let page = pitch as usize * 1080;
        let last = 2 * page - bytes as usize;
        for i in 0..bytes as usize {
            cpu.bus.write_8(LFB_BASE + last + i, 0xFF);
        }
        set_mode(&mut cpu, 0x8000 | number);
        let bank = (last >> 16) as u16;
        assert_eq!(int10(&mut cpu, 0x4F05, 0, 0, bank), 0x004F);
        assert_eq!(cpu.bus.read_8(0xA0000 + (last & 0xFFFF)), 0xFF);
        assert_ne!(pixel(&mut cpu, 1919, 1079), (255, 255, 255));
        // Flip to it, which shows from the next retrace on.
        assert_eq!(int10(&mut cpu, 0x4F07, 0x0000, 0, 1080), 0x004F);
        assert_eq!(cpu.bus.vbe.start as usize, page);
        next_picture(&mut cpu);
        if bpp > 8 {
            assert_eq!(pixel(&mut cpu, 1919, 1079), (255, 255, 255), "{bpp}");
        }
        assert_eq!(pixel(&mut cpu, 1918, 1079), pixel(&mut cpu, 0, 0));
    }
    // A width that isn't a multiple of 8 pixels has a longer line, which
    // the line length's register can hold.
    let (number, pitch, _) = listed(&mut cpu, 1366, 768, 8).unwrap();
    assert_eq!(pitch, 1368);
    set_mode(&mut cpu, 0x4000 | number);
    cpu.bus.io_write(0x3D4, 0x13);
    assert_eq!(cpu.bus.io_read(0x3D5) as u32, (1368 / 8) & 0xFF);
    cpu.bus.write_8(LFB_BASE + 1368, 15);
    assert_eq!(pixel(&mut cpu, 0, 1), cpu.bus.vga.get_rgb(15));
    // The mouse spans the picture.
    let (number, ..) = listed(&mut cpu, 1920, 1080, 8).unwrap();
    set_mode(&mut cpu, number);
    assert_eq!(cpu.bus.adapter_display_size(), (1920, 1080));
}

/// Without the settings the plain Super VGA has 1280x1024 and 1600x1200
/// as far as they fit in its 4 MB, and no other card has more than its
/// own list; a card with a list of its own takes no more modes; the 3D
/// cards that show the Super VGA's do.
#[test]
fn the_added_modes_are_on_the_cards_that_take_them() {
    let mut plain = machine();
    controller_info(&mut plain, false);
    assert_eq!(plain.bus.read_16(BUF + 18), 64);
    let higher = [0x107, 0x119, 0x11A, 0x11C, 0x11D, 0x11E];
    assert_eq!(mode_list(&plain)[17..], higher);
    let (number, pitch, more_pages) = listed(&mut plain, 1600, 1200, 16).unwrap();
    assert_eq!((number, pitch, more_pages), (0x11E, 3200, 3));
    for (number, size) in [(0x107, (1280, 1024)), (0x11E, (1600, 1200))] {
        set_mode(&mut plain, 0x4000 | number);
        assert_eq!(video::frame_size(&plain.bus), size);
    }
    assert_eq!(int10(&mut plain, 0x4F01, 0, 0x11B, 0), 0x014F);
    for adapter in [Adapter::Voodoo3, Adapter::ToadForce] {
        let mut cpu = machine_with(adapter, "none", "auto");
        assert_eq!(int10(&mut cpu, 0x4F01, 0, 0x107, 0), 0x014F, "{adapter:?}");
    }
    for adapter in [Adapter::S3, Adapter::Verite, Adapter::Et4000] {
        let mut cpu = machine_with(adapter, "none", "auto");
        let mut set = machine_with(adapter, "1920x1080", "64");
        controller_info(&mut cpu, false);
        controller_info(&mut set, false);
        assert_eq!(mode_list(&cpu), mode_list(&set), "{adapter:?}");
        assert_eq!(cpu.bus.read_16(BUF + 18), set.bus.read_16(BUF + 18));
    }
    // Nor does a card without a VESA BIOS keep those of the Super VGA it
    // takes the place of.
    for adapter in [Adapter::Ega, Adapter::Cga, Adapter::Hercules] {
        let mut cpu = machine_with(Adapter::Svga, "1920x1080", "64");
        let setup = VideoSetup {
            adapter,
            ..Default::default()
        };
        bios::install(&mut cpu.bus, setup);
        let vbe = &cpu.bus.vbe;
        assert!(vbe.added.is_empty(), "{adapter:?}");
        let memory = (vbe.memory, vbe.vram.len());
        assert_eq!(memory, (VRAM_SIZE, VRAM_SIZE), "{adapter:?}");
    }
    for adapter in [
        Adapter::Svga,
        Adapter::Voodoo3,
        Adapter::Banshee,
        Adapter::ToadForce,
    ] {
        // Nothing else is where the list goes that has no room in its
        // usual place.
        let bare = machine_with(adapter, "none", "auto");
        assert!((0xC0600..0xC0700).all(|at| bare.bus.read_8(at) == 0));
        let mut cpu = machine_with(adapter, "1920x1080", "auto");
        let (number, ..) = listed(&mut cpu, 1920, 1080, 32).unwrap();
        set_mode(&mut cpu, 0x4000 | number);
        let base = cpu.bus.vbe.lfb_base.unwrap() as usize;
        for i in 0..4 {
            cpu.bus.write_8(base + 1920 * 1080 * 4 - 4 + i, 0xFF);
        }
        assert_eq!(pixel(&mut cpu, 1919, 1079), (255, 255, 255), "{adapter:?}");
        assert_eq!(pixel(&mut cpu, 1918, 1079), (0, 0, 0));
    }
}

/// With 64 MB there are 1024 banks, more than the 8 bits of the bank's
/// first register count: the protected-mode interface and the window
/// function reach them all, and the display start's high bits arrive. On
/// a 3dfx card, which has registers of its own, too.
#[test]
fn every_bank_is_reached_in_protected_mode() {
    for (adapter, memory, bank) in [
        (Adapter::Svga, 64, 0x2A5),
        (Adapter::Voodoo3, 64, 0x2A5),
        (Adapter::Voodoo3, 4, 0x25),
        (Adapter::Banshee, 4, 0x25),
        (Adapter::ToadForce, 16, 0xA5),
    ] {
        let mut rig = pmrig::Rig::new();
        let cpu = &mut rig.cpu;
        cpu.bus.vesa.memory = Some(memory);
        let setup = VideoSetup {
            adapter,
            ..Default::default()
        };
        cpu.bus.configure_voodoo(adapter.voodoo_board());
        bios::install(&mut cpu.bus, setup);
        set_mode(cpu, 0x101);
        let banks = memory as u16 * 16;
        assert_eq!(int10(cpu, 0x4F05, 0, 0, banks - 1), 0x004F);
        assert_eq!(int10(cpu, 0x4F05, 0, 0, banks), 0x014F);
        assert_eq!(int10(cpu, 0x4F0A, 0, 0, 0), 0x004F);
        let table = pm_table(cpu);
        // Line 600 of mode 101h: 375 KB, or 96000 times 4 bytes.
        let start = (SET_DISPLAY_START, 96000 & 0xFFFF, 96000 >> 16);
        call_pm(&mut rig, table, &[(SET_WINDOW, 0, bank), start]);
        assert_eq!(rig.cpu.bus.vbe.bank, bank, "{adapter:?}, {memory} MB");
        next_picture(&mut rig.cpu);
        assert_eq!(rig.cpu.bus.vbe.start, 384_000, "{adapter:?}, {memory} MB");
    }
}

/// Where function 0Ah said the table of the routines is.
fn pm_table(cpu: &Cpu) -> u32 {
    (cpu.es() as u32) << 4 | cpu.di() as u32
}

/// Where the offsets of two of its routines are in it.
const SET_WINDOW: u32 = 0;
const SET_DISPLAY_START: u32 = 2;

/// Go into protected mode and call routines of the `table`: each by where
/// its offset is, with BL=0, CX and DX.
fn call_pm(rig: &mut pmrig::Rig, table: u32, calls: &[(u32, u32, u32)]) {
    use iced_x86::code_asm::{bl, dx, eax, ecx};
    let offset = |entry: u32| rig.cpu.bus.read_16((table + entry) as usize) as u32;
    let routines: Vec<u32> = calls.iter().map(|call| table + offset(call.0)).collect();
    rig.run(|a| {
        for (routine, call) in routines.iter().zip(calls) {
            a.mov(bl, 0)?;
            a.mov(ecx, call.1)?;
            a.mov(dx, call.2)?;
            a.mov(eax, *routine)?;
            a.call(eax)?;
        }
        a.hlt()?;
        Ok(())
    });
}

/// A program may ask for the protected-mode routines before it sets its
/// mode, and keep them: they reach the banks of the mode with the most
/// memory, also where the total is less.
#[test]
fn protected_mode_routines_from_before_the_mode_reach_its_banks() {
    let mut rig = pmrig::Rig::new();
    let cpu = &mut rig.cpu;
    cpu.bus.vesa.modes = VesaSetup::parse_modes("1280x1024").unwrap();
    let setup = VideoSetup {
        adapter: Adapter::Svga,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    assert_eq!(int10(cpu, 0x4F0A, 0, 0, 0), 0x004F);
    let table = pm_table(cpu);
    set_mode(cpu, 0x11F);
    assert_eq!((cpu.bus.vbe.total, cpu.bus.vbe.memory), (16 << 20, 32 << 20));
    call_pm(&mut rig, table, &[(SET_WINDOW, 0, 300)]);
    assert_eq!(rig.cpu.bus.vbe.bank, 300);
}

/// The BIOS's mode byte (40:49h) of a larger mode isn't a standard mode's,
/// also with bit 7 masked off, as other parts of the BIOS read it.
#[test]
fn a_larger_modes_byte_is_no_standard_modes() {
    let mut cpu = machine_with(Adapter::Svga, "640x360", "16");
    for number in [0x107, 0x119, 0x11A, 0x11B, 0x11C, 0x11F, 0x140] {
        set_mode(&mut cpu, number);
        let byte = cpu.bus.read_8(0x449);
        assert!((0x68..0x80).contains(&byte), "{number:X}: {byte:X}");
        int10(&mut cpu, 0x4F03, 0, 0, 0);
        assert_eq!(cpu.bx(), number);
    }
}
