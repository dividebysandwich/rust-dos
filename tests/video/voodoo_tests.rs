//! The 3dfx Voodoo Graphics as Glide sees it: the PCI configuration space
//! through ports CF8h/CFCh and the PCI BIOS, BAR0 sizing and relocation,
//! the init registers behind initEnable, the DAC detection, the access
//! sizes the card takes, and what it draws: fastfills, triangles with
//! and without textures, depth, blending, fog, the frame buffer writes
//! and reads, swaps and the picture it shows.

use crate::pmrig;

use iced_x86::code_asm::*;
use pmrig::*;
use rust_dos::bus::Bus;
use rust_dos::voodoo::Board;
use std::path::PathBuf;

const BASE: usize = 0xD000_0000;

// Registers, as byte offsets.
const STATUS: u32 = 0x000;
const VERTEX_AX: u32 = 0x008;
const START_R: u32 = 0x020;
const START_G: u32 = 0x024;
const START_B: u32 = 0x028;
const START_Z: u32 = 0x02C;
const START_A: u32 = 0x030;
const START_S: u32 = 0x034;
const START_T: u32 = 0x038;
const D_R_DX: u32 = 0x040;
const D_S_DX: u32 = 0x054;
const D_T_DX: u32 = 0x058;
const D_R_DY: u32 = 0x060;
const D_S_DY: u32 = 0x074;
const D_T_DY: u32 = 0x078;
const TRIANGLE_CMD: u32 = 0x080;
const FBZ_COLOR_PATH: u32 = 0x104;
const FOG_MODE: u32 = 0x108;
const ALPHA_MODE: u32 = 0x10C;
const FBZ_MODE: u32 = 0x110;
const LFB_MODE: u32 = 0x114;
const CLIP_LEFT_RIGHT: u32 = 0x118;
const CLIP_LOW_Y_HIGH_Y: u32 = 0x11C;
const NOP_CMD: u32 = 0x120;
const FASTFILL_CMD: u32 = 0x124;
const SWAPBUFFER_CMD: u32 = 0x128;
const FOG_COLOR: u32 = 0x12C;
const ZA_COLOR: u32 = 0x130;
const CHROMA_KEY: u32 = 0x134;
const COLOR0: u32 = 0x144;
const COLOR1: u32 = 0x148;
const FBI_PIXELS_IN: u32 = 0x14C;
const FBI_PIXELS_OUT: u32 = 0x15C;
const FOG_TABLE: u32 = 0x160;
const BACK_PORCH: u32 = 0x208;
const VIDEO_DIMENSIONS: u32 = 0x20C;
const FBI_INIT0: u32 = 0x210;
const FBI_INIT1: u32 = 0x214;
const FBI_INIT2: u32 = 0x218;
const FBI_INIT3: u32 = 0x21C;
const H_SYNC: u32 = 0x220;
const V_SYNC: u32 = 0x224;
const CLUT_DATA: u32 = 0x228;
const DAC_DATA: u32 = 0x22C;
const TEXTURE_MODE: u32 = 0x300;
const T_LOD: u32 = 0x304;
const TEX_BASE_ADDR: u32 = 0x30C;
const TREX_INIT1: u32 = 0x320;

// fbzMode bits.
const RGB_WRITE: u32 = 1 << 9;
const AUX_WRITE: u32 = 1 << 10;
const DEPTH_TEST: u32 = 1 << 4;
const CLIPPING: u32 = 1 << 0;
const CHROMA: u32 = 1 << 1;
const DRAW_BACK: u32 = 1 << 14;
const Y_ORIGIN: u32 = 1 << 17;

/// A machine with a 3dfx card.
fn bus(board: Board) -> Bus {
    let mut bus = Bus::new(PathBuf::from("."));
    bus.set_cycles_per_ms(1000);
    bus.configure_voodoo(Some(board));
    bus
}

fn cfg_read(bus: &mut Bus, device: u32, reg: u32) -> u32 {
    bus.io_write_wide(0xCF8, 0x8000_0000 | device << 11 | reg, 4);
    bus.io_read_wide(0xCFC, 4)
}

fn cfg_write(bus: &mut Bus, device: u32, reg: u32, value: u32) {
    bus.io_write_wide(0xCF8, 0x8000_0000 | device << 11 | reg, 4);
    bus.io_write_wide(0xCFC, value, 4);
}

fn w(bus: &mut Bus, reg: u32, value: u32) {
    bus.write_32(BASE + reg as usize, value);
}

fn r(bus: &Bus, reg: u32) -> u32 {
    bus.read_32(BASE + reg as usize)
}

/// Let `ms` milliseconds of emulated time pass, running due timer events.
fn wait_ms(bus: &mut Bus, ms: f64) {
    let target = bus.clock.icount + (ms * 1000.0) as u64;
    while bus.clock.icount < target {
        let step = (target - bus.clock.icount).min(10);
        bus.clock.icount += step;
        if bus.clock.icount >= bus.clock.deadline {
            bus.service_timers();
        }
    }
}

/// Set the card up as Glide does for 640x480: init writes on, 640 pixel
/// rows (10 tiles), the second buffer after 150 pages, the timing, the
/// clock running and the output on.
fn init(bus: &mut Bus) {
    cfg_write(bus, 0, 0x40, 1);
    w(bus, FBI_INIT1, 10 << 4);
    w(bus, FBI_INIT2, 150 << 11);
    w(bus, FBI_INIT3, 0);
    w(bus, BACK_PORCH, 2 << 16 | 40);
    w(bus, H_SYNC, ((800 - 96 - 2) << 16) | (96 - 1));
    w(bus, V_SYNC, (525 - 2) << 16 | 2);
    w(bus, VIDEO_DIMENSIONS, 479 << 16 | 639);
    cfg_write(bus, 0, 0xC0, 0);
    w(bus, FBI_INIT0, 1);
    cfg_write(bus, 0, 0x40, 0);
    // Clip to the screen, write colours.
    w(bus, CLIP_LEFT_RIGHT, 640);
    w(bus, CLIP_LOW_Y_HIGH_Y, 480);
}

/// A pixel of the colour buffer `buffer` (0 or 1 of the two 640x480 ones).
fn pixel(bus: &Bus, buffer: usize, x: usize, y: usize) -> u16 {
    let v = bus.voodoo.as_ref().unwrap();
    v.frame_buffer().get(buffer * 150 * 0x1000 / 2 + y * 640 + x)
}

/// A pixel of the auxiliary (depth) buffer.
fn depth(bus: &Bus, x: usize, y: usize) -> u16 {
    let v = bus.voodoo.as_ref().unwrap();
    v.frame_buffer().get(2 * 150 * 0x1000 / 2 + y * 640 + x)
}

/// A triangle with vertices in pixels.
fn triangle(bus: &mut Bus, verts: [(f32, f32); 3]) {
    for (i, (x, y)) in verts.iter().enumerate() {
        w(bus, VERTEX_AX + 8 * i as u32, (x * 16.0) as i32 as u32);
        w(bus, VERTEX_AX + 4 + 8 * i as u32, (y * 16.0) as i32 as u32);
    }
    w(bus, TRIANGLE_CMD, 0);
}

/// A flat colour for the next triangles: iterated RGBA without slopes.
fn flat(bus: &mut Bus, r_: u32, g: u32, b: u32, a: u32) {
    w(bus, START_R, r_ << 12);
    w(bus, START_G, g << 12);
    w(bus, START_B, b << 12);
    w(bus, START_A, a << 12);
    for reg in [D_R_DX, D_R_DX + 4, D_R_DX + 8, D_R_DX + 16, D_R_DY, D_R_DY + 4, D_R_DY + 8, D_R_DY + 16] {
        w(bus, reg, 0);
    }
}

#[test]
fn the_card_is_device_0_of_the_pci_bus() {
    let mut bus = bus(Board::Max);
    assert!(bus.pci_present());
    assert_eq!(cfg_read(&mut bus, 0, 0x00), 0x0001_121A);
    assert_eq!(cfg_read(&mut bus, 0, 0x08), 0x0400_0002, "revision 2, multimedia video");
    assert_eq!(cfg_read(&mut bus, 0, 0x10), 0xD000_0008, "BAR0, prefetchable");
    assert_eq!(cfg_read(&mut bus, 0, 0x04) & 0xFFFF, 0x0002, "memory decoding on");
    assert_eq!(cfg_read(&mut bus, 0, 0x3C) & 0xFF, 0xFF, "no interrupt");
    // Nothing at device 1 without the S3, or at 2.
    assert_eq!(cfg_read(&mut bus, 1, 0x00), 0xFFFF_FFFF);
    assert_eq!(cfg_read(&mut bus, 2, 0x00), 0xFFFF_FFFF);
}

#[test]
fn the_pci_bios_finds_the_card() {
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    cpu.bus.configure_voodoo(Some(Board::Max));
    // B102h: find device 0001h of vendor 121Ah.
    cpu.set_ax(0xB102);
    cpu.set_cx(0x0001);
    cpu.set_dx(0x121A);
    cpu.set_si(0);
    rust_dos::pci::bios(&mut cpu);
    assert_eq!(cpu.get_reg8(iced_x86::Register::AH), 0);
    assert_eq!(cpu.bx(), 0x0000, "bus 0, device 0, function 0");
    // B10Ah: read its BAR0.
    cpu.set_ax(0xB10A);
    cpu.set_di(0x10);
    rust_dos::pci::bios(&mut cpu);
    assert_eq!(cpu.ecx(), 0xD000_0008);
}

#[test]
fn no_pci_bus_without_the_card_or_the_s3() {
    let mut bus = Bus::new(PathBuf::from("."));
    assert!(!bus.pci_present());
    assert_eq!(cfg_read(&mut bus, 0, 0x00), 0xFFFF_FFFF);
}

#[test]
fn bar0_is_16_mb_and_moves_the_window() {
    let mut bus = bus(Board::Standard);
    cfg_write(&mut bus, 0, 0x10, 0xFFFF_FFFF);
    assert_eq!(cfg_read(&mut bus, 0, 0x10), 0xFF00_0008, "sizing: 16 MB");
    cfg_write(&mut bus, 0, 0x10, 0xE800_0000);
    assert_eq!(cfg_read(&mut bus, 0, 0x10), 0xE800_0008);
    // The registers answer there now, and not at the old place.
    cfg_write(&mut bus, 0, 0x40, 1);
    bus.write_32(0xE800_0000 + FBI_INIT3 as usize, 0x1234_0000);
    assert_eq!(bus.read_32(0xE800_0000 + FBI_INIT3 as usize), 0x1234_0000);
    assert_eq!(bus.read_32(BASE + FBI_INIT3 as usize), 0xFFFF_FFFF);
}

#[test]
fn a_bar_over_the_ram_maps_nothing() {
    let mut bus = bus(Board::Standard);
    cfg_write(&mut bus, 0, 0x10, 0);
    cfg_write(&mut bus, 0, 0x40, 1);
    bus.write_32(0x0010_0000 + FBI_INIT3 as usize, 0x55AA);
    assert_eq!(bus.read_32(0x0010_0000 + FBI_INIT3 as usize), 0x55AA, "RAM, not the card");
    assert_eq!(bus.voodoo.as_ref().unwrap().reg[0x21C / 4], 0x001E_4000);
}

#[test]
fn init_registers_need_init_enable() {
    let mut bus = bus(Board::Standard);
    let before = r(&bus, FBI_INIT1);
    w(&mut bus, FBI_INIT1, 0xAAAA);
    assert_eq!(r(&bus, FBI_INIT1), before, "ignored without initEnable");
    // Glide reads initEnable, sets bit 0 and writes it back.
    let enable = cfg_read(&mut bus, 0, 0x40);
    cfg_write(&mut bus, 0, 0x40, enable | 1);
    assert_eq!(cfg_read(&mut bus, 0, 0x40), 1);
    w(&mut bus, FBI_INIT1, 0xAAAA);
    assert_eq!(r(&bus, FBI_INIT1), 0xAAAA);
}

#[test]
fn the_dac_answers_glides_detection() {
    let mut bus = bus(Board::Max);
    cfg_write(&mut bus, 0, 0x40, 1);
    // Write DAC register 7 (the command register), then read register 5
    // through dacData bit 11 and fbiInit2 with initEnable bit 2.
    for (command, id) in [(0x01, 0x55), (0x07, 0x71), (0x0B, 0x79), (0x00, 0xFF)] {
        w(&mut bus, DAC_DATA, 7 << 8 | command);
        w(&mut bus, DAC_DATA, 1 << 11 | 5 << 8);
        cfg_write(&mut bus, 0, 0x40, 1 | 4);
        assert_eq!(r(&bus, FBI_INIT2) & 0xFF, id, "command {:02X}", command);
        cfg_write(&mut bus, 0, 0x40, 1);
    }
    // Other registers read back what was written.
    w(&mut bus, DAC_DATA, 2 << 8 | 0x5A);
    w(&mut bus, DAC_DATA, 1 << 11 | 2 << 8);
    cfg_write(&mut bus, 0, 0x40, 1 | 4);
    assert_eq!(r(&bus, FBI_INIT2), 0x5A);
}

#[test]
fn access_sizes_as_the_card_takes_them() {
    let mut bus = bus(Board::Standard);
    cfg_write(&mut bus, 0, 0x40, 1);
    w(&mut bus, FBI_INIT3, 0);
    // 16-bit halves of a register: the lower half written alone, the
    // upper half shifted in (as DOSBox-X, which ignores the mask for
    // registers).
    bus.write_16(BASE + COLOR0 as usize, 0x1234);
    assert_eq!(r(&bus, COLOR0), 0x1234);
    bus.write_16(BASE + COLOR0 as usize + 2, 0x5678);
    assert_eq!(r(&bus, COLOR0), 0x5678_0000);
    assert_eq!(bus.read_16(BASE + COLOR0 as usize + 2), 0x5678);
    // A dword at an odd word: the halves of two registers.
    w(&mut bus, COLOR1, 0);
    bus.write_32(BASE + COLOR0 as usize + 2, 0xAAAA_BBBB);
    assert_eq!(r(&bus, COLOR0), 0xBBBB_0000);
    assert_eq!(r(&bus, COLOR1), 0x0000_AAAA);
    // Bytes are ignored and read FFh.
    bus.write_8(BASE + COLOR1 as usize, 0x11);
    assert_eq!(r(&bus, COLOR1), 0x0000_AAAA);
    assert_eq!(bus.read_8(BASE + COLOR1 as usize), 0xFF);
    // Registers that can't be read.
    assert_eq!(r(&bus, TRIANGLE_CMD), 0xFFFF_FFFF);
}

#[test]
fn fstp_stores_a_float_register_whole() {
    let mut rig = Rig::new();
    rig.cpu.bus.configure_voodoo(Some(Board::Standard));
    rig.write32(DATA, 2.5f32.to_bits());
    // fstartR takes 2.5 as 12.12 fixed point: 2800h.
    rig.run(|a| {
        a.fld(dword_ptr(DATA))?;
        a.mov(ebx, (BASE + 0x0A0) as u32)?;
        a.fstp(dword_ptr(ebx))?;
        // And back: an FLD of the colour register reads it whole.
        a.mov(ebx, (BASE + COLOR0 as usize) as u32)?;
        a.mov(dword_ptr(ebx), 0x4020_0000u32)?;
        a.fld(dword_ptr(ebx))?;
        a.fstp(dword_ptr(DATA + 4))?;
        a.hlt()
    });
    assert_eq!(rig.cpu.bus.voodoo.as_ref().unwrap().fbi.startr, 0x2800);
    assert_eq!(f32::from_bits(rig.read32(DATA + 4)), 2.5);
}

#[test]
fn a_reset_gives_the_monitor_back() {
    let mut bus = bus(Board::Max);
    init(&mut bus);
    assert!(bus.voodoo_output());
    assert_eq!(rust_dos::video::frame_size(&bus), (640, 480));
    bus.reset_voodoo();
    assert!(!bus.voodoo_output());
    assert_eq!(cfg_read(&mut bus, 0, 0x10), 0xD000_0008);
    assert_eq!(cfg_read(&mut bus, 0, 0x40), 0);
}

/// Lands of Lore 2's 3dfx mode: VESA mode 100h (640x400) stays set while
/// the card shows 640x480, and the game draws its pointer at the mouse
/// driver's y times 480/400. The driver knows only the VGA's mode, so its
/// screen stays 640x400, and the host's pointer at a place of the
/// Voodoo's picture is that place of the driver's screen.
#[test]
fn the_mouse_driver_keeps_the_vga_modes_screen_under_the_voodoos_picture() {
    use rust_dos::video::{Frame, overlay};
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.configure_voodoo(Some(Board::Max));
    let int10 = |cpu: &mut rust_dos::cpu::Cpu, mode: u16| {
        cpu.set_ax(0x4F02);
        cpu.set_bx(mode);
        rust_dos::interrupts::int10::handle(cpu);
        assert_eq!(cpu.ax(), 0x004F);
    };
    let reset = |cpu: &mut rust_dos::cpu::Cpu| {
        cpu.set_ax(0x0000);
        rust_dos::interrupts::int33::handle(cpu);
    };
    int10(&mut cpu, 0x0100);
    init(&mut cpu.bus);
    assert!(cpu.bus.voodoo_output());
    assert_eq!(rust_dos::video::frame_size(&cpu.bus), (640, 480));

    // A reset while the card shows its picture.
    reset(&mut cpu);
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 399));
    assert_eq!((m.x, m.y), (320, 200));
    assert_eq!(m.virtual_screen(&cpu.bus), (640, 400));

    let frame = Frame::new(640, 480);
    assert_eq!(overlay::frame_to_mouse(&cpu.bus, &frame, (320, 240)), (320, 200));
    assert_eq!(overlay::frame_to_mouse(&cpu.bus, &frame, (100, 120)), (100, 100));
    assert_eq!(overlay::frame_to_mouse(&cpu.bus, &frame, (639, 479)), (639, 399));
    let (x, y) = overlay::mouse_to_frame(&cpu.bus, &frame, (320, 200));
    assert_eq!((x.floor(), y.floor()), (320.0, 240.0));
    assert_eq!(overlay::frame_motion_to_mouse(&cpu.bus, &frame, (6.0, 6.0)), (6.0, 5.0));

    // A mode set while it shows gives the VGA mode's screen too.
    int10(&mut cpu, 0x0101);
    int10(&mut cpu, 0x0100);
    assert!(cpu.bus.voodoo_output());
    let m = &cpu.bus.mouse;
    assert_eq!((m.min_x, m.max_x, m.min_y, m.max_y), (0, 639, 0, 399));
}

#[test]
fn fastfill_clears_colour_and_depth() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, COLOR1, 0x00FF_0000);
    w(&mut bus, ZA_COLOR, 0x1234);
    w(&mut bus, CLIP_LEFT_RIGHT, 10 << 16 | 20);
    w(&mut bus, CLIP_LOW_Y_HIGH_Y, 5 << 16 | 8);
    w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    assert_eq!(pixel(&bus, 0, 10, 5), 0xF800);
    assert_eq!(pixel(&bus, 0, 19, 7), 0xF800);
    assert_eq!(pixel(&bus, 0, 20, 7), 0, "the right edge is exclusive");
    assert_eq!(pixel(&bus, 0, 10, 8), 0, "and the bottom");
    assert_eq!(pixel(&bus, 0, 9, 5), 0);
    assert_eq!(depth(&bus, 15, 6), 0x1234);
    assert_eq!(depth(&bus, 15, 8), 0);
}

#[test]
fn a_flat_triangle_covers_pixel_centres() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    flat(&mut bus, 0, 255, 0, 255);
    // The lower left half of an 8x8 square at (100, 100).
    triangle(&mut bus, [(100.0, 100.0), (100.0, 108.0), (108.0, 108.0)]);
    assert_eq!(pixel(&bus, 0, 100, 100), 0, "row 0 covers no pixel centre");
    assert_eq!(pixel(&bus, 0, 100, 101), 0x07E0);
    assert_eq!(pixel(&bus, 0, 101, 101), 0);
    assert_eq!(pixel(&bus, 0, 106, 107), 0x07E0);
    assert_eq!(pixel(&bus, 0, 107, 107), 0);
    assert_eq!(pixel(&bus, 0, 100, 108), 0, "the bottom edge is exclusive");
    assert_eq!(r(&bus, 0x25C) & 0xFFFF, 0xFFFF, "no triangle counter on a Voodoo Graphics");
    // 1 + 2 + ... + 7 pixels.
    assert_eq!(r(&bus, FBI_PIXELS_OUT), 28);
    w(&mut bus, NOP_CMD, 1);
    assert_eq!(r(&bus, FBI_PIXELS_OUT), 0);
}

#[test]
fn gouraud_shading_follows_the_gradients() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    flat(&mut bus, 0, 0, 0, 0);
    // Red from 0 at x = 0 rising 8 a pixel.
    w(&mut bus, D_R_DX, 8 << 12);
    triangle(&mut bus, [(0.0, 0.0), (32.0, 0.0), (0.0, 32.0)]);
    // Pixel 10 of row 1 is 10 pixels right of vertex A: red 80 -> 10.
    assert_eq!(pixel(&bus, 0, 10, 1) >> 11, 80 >> 3);
    assert_eq!(pixel(&bus, 0, 20, 1) >> 11, 160 >> 3);
}

#[test]
fn the_depth_test_keeps_the_nearer_triangle() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // Clear depth to FFFFh, then draw with depth test "less than".
    w(&mut bus, ZA_COLOR, 0xFFFF);
    w(&mut bus, FBZ_MODE, AUX_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | DEPTH_TEST | 1 << 5);
    let square = |bus: &mut Bus| {
        triangle(bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
        triangle(bus, [(16.0, 0.0), (16.0, 16.0), (0.0, 16.0)]);
    };
    flat(&mut bus, 255, 0, 0, 0);
    w(&mut bus, START_Z, 0x1000 << 12);
    square(&mut bus);
    flat(&mut bus, 0, 0, 255, 0);
    w(&mut bus, START_Z, 0x2000 << 12);
    square(&mut bus);
    assert_eq!(pixel(&bus, 0, 5, 5), 0xF800, "the farther blue one is hidden");
    assert_eq!(depth(&bus, 5, 5), 0x1000);
    flat(&mut bus, 0, 0, 255, 0);
    w(&mut bus, START_Z, 0x0800 << 12);
    square(&mut bus);
    assert_eq!(pixel(&bus, 0, 5, 5), 0x001F);
    assert_eq!(depth(&bus, 5, 5), 0x0800);
}

#[test]
fn alpha_blending_mixes_with_the_frame_buffer() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // White background.
    w(&mut bus, COLOR1, 0x00FF_FFFF);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    // Black at alpha 128: src * alpha + dst * (1 - alpha).
    w(&mut bus, ALPHA_MODE, 1 << 4 | 1 << 8 | 5 << 12);
    flat(&mut bus, 0, 0, 0, 128);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    // 248 * (256 - 128) >> 8 = 124 -> 15 of 31.
    assert_eq!(pixel(&bus, 0, 1, 1) >> 11, 124 >> 3);
}

#[test]
fn fog_from_the_table_blends_towards_the_fog_colour() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FOG_COLOR, 0x00FF_FFFF);
    // Every table entry: blend 255, no delta.
    for i in 0..32 {
        w(&mut bus, FOG_TABLE + 4 * i, 0xFF00_FF00);
    }
    w(&mut bus, FOG_MODE, 1);
    flat(&mut bus, 0, 0, 0, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    // Black fogged to (255 + 1) * 255 >> 8 = 255: white.
    assert_eq!(pixel(&bus, 0, 1, 1), 0xFFFF);
}

#[test]
fn the_chroma_key_and_alpha_test_drop_pixels() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE | CHROMA);
    w(&mut bus, CHROMA_KEY, 0x0000_FF00);
    flat(&mut bus, 0, 255, 0, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 1), 0, "the key colour is not drawn");
    flat(&mut bus, 255, 0, 0, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 1), 0xF800);
    // Alpha test "greater than 100".
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, ALPHA_MODE, 1 | 4 << 1 | 100 << 24);
    flat(&mut bus, 0, 0, 255, 50);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 1), 0xF800, "alpha 50 fails");
    flat(&mut bus, 0, 0, 255, 150);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 1), 0x001F);
}

#[test]
fn pattern_stipple_draws_the_pattern() {
    // On the workers too: the pattern is the stipple register's.
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let pattern = 0xAAAA_5555u32;
    w(&mut bus, 0x140, pattern);
    w(&mut bus, FBZ_MODE, RGB_WRITE | 1 << 2 | 1 << 12);
    flat(&mut bus, 255, 255, 255, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    triangle(&mut bus, [(16.0, 0.0), (16.0, 16.0), (0.0, 16.0)]);
    for y in 0..16usize {
        for x in 0..16usize {
            let index = (y & 3) << 3 | (!x & 7);
            let want = if pattern >> index & 1 != 0 { 0xFFFF } else { 0 };
            assert_eq!(pixel(&bus, 0, x, y), want, "pixel ({}, {})", x, y);
        }
    }
}

#[test]
fn clipping_and_the_y_origin() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, CLIP_LEFT_RIGHT, 2 << 16 | 6);
    w(&mut bus, CLIP_LOW_Y_HIGH_Y, 480);
    w(&mut bus, FBZ_MODE, RGB_WRITE | CLIPPING);
    flat(&mut bus, 255, 255, 255, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 1), 0);
    assert_eq!(pixel(&bus, 0, 2, 1), 0xFFFF);
    assert_eq!(pixel(&bus, 0, 5, 1), 0xFFFF);
    // Pixels left of clipRight are drawn, as Glide's clip window of the
    // whole screen (clipRight the screen's width) has it.
    assert_eq!(pixel(&bus, 0, 6, 1), 0);
    // With the Y origin at the bottom (fbiInit3's 479), row 0 is the
    // bottom row.
    cfg_write(&mut bus, 0, 0x40, 1);
    w(&mut bus, FBI_INIT3, 479 << 22);
    w(&mut bus, FBZ_MODE, RGB_WRITE | Y_ORIGIN);
    flat(&mut bus, 0, 0, 255, 0);
    triangle(&mut bus, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]);
    assert_eq!(pixel(&bus, 0, 1, 479), 0x001F);
    assert_eq!(pixel(&bus, 0, 1, 478), 0x001F);
}

/// An 8x8 16-bit texture at level 5 of TMU 0, texel (x, y) = colour
/// `texel(x, y)`, drawn over the 8x8 square at (0, 0) one texel a pixel.
fn textured_square(bus: &mut Bus, format: u32, bilinear: bool, texel: impl Fn(u32, u32) -> u32) {
    // tLOD: level 5 only (lodmin = lodmax = 5 << 2).
    w(bus, T_LOD, 20 | 20 << 6);
    w(bus, TEX_BASE_ADDR, 0);
    let filter = if bilinear { 3 << 1 } else { 0 };
    // Decal: zero the other, add the local colour and alpha.
    w(bus, TEXTURE_MODE, format << 8 | filter | 1 << 12 | 1 << 18 | 1 << 21 | 1 << 27);
    for y in 0..8u32 {
        for x in (0..8u32).step_by(2) {
            let offset = 0x80_0000 | 5 << 17 | y << 9 | x << 1;
            let value = texel(x, y) | texel(x + 1, y) << 16;
            bus.write_32(BASE + offset as usize, value);
        }
    }
    // S and T in level-0 texels (14.18): 32 of them a level-5 texel,
    // starting at the first texel's centre.
    w(bus, START_S, 16 << 18);
    w(bus, START_T, 16 << 18);
    w(bus, D_S_DX, 32 << 18);
    w(bus, D_T_DX, 0);
    w(bus, D_S_DY, 0);
    w(bus, D_T_DY, 32 << 18);
    // The texture's colour.
    w(bus, FBZ_COLOR_PATH, 1 | 1 << 27);
    w(bus, FBZ_MODE, RGB_WRITE);
    triangle(bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    triangle(bus, [(8.0, 0.0), (8.0, 8.0), (0.0, 8.0)]);
}

#[test]
fn point_sampled_textures() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // RGB565 texels: red rising with X, blue with Y.
    textured_square(&mut bus, 10, false, |x, y| ((x * 4) << 11) | (y * 4));
    for (x, y) in [(0, 0), (3, 2), (7, 7)] {
        assert_eq!(pixel(&bus, 0, x, y), (((x as u16 * 4) << 11) | (y as u16 * 4)), "texel {},{}", x, y);
    }
}

#[test]
fn bilinear_textures_blend_neighbours() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // A checkerboard of black and white RGB565 texels, filtered: at the
    // texel centres the texels themselves, one pixel = one texel.
    textured_square(&mut bus, 10, true, |x, y| if (x + y) % 2 == 0 { 0xFFFF } else { 0 });
    assert_eq!(pixel(&bus, 0, 2, 2), 0xFFFF);
    assert_eq!(pixel(&bus, 0, 3, 2), 0);
}

#[test]
fn unfiltered_sampling_overrides_bilinear_and_can_be_restored() {
    use rust_dos::voodoo::TextureSampling;
    let draw = |bus: &mut Bus| {
        // Halfway between neighbouring texel centres, so bilinear and
        // nearest-neighbour sampling produce different colours.
        w(bus, START_S, 32 << 18);
        triangle(bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
        triangle(bus, [(8.0, 0.0), (8.0, 8.0), (0.0, 8.0)]);
        pixel(bus, 0, 2, 2)
    };
    for board in [Board::Standard, Board::Max] {
        let mut bus = bus(board);
        init(&mut bus);
        textured_square(&mut bus, 10, false, |x, y| if (x + y) % 2 == 0 { 0xFFFF } else { 0 });
        let point = draw(&mut bus);
        // textureMode is write-only on the card's bus interface.
        let mode = bus.voodoo.as_ref().unwrap().reg[0x100 + TEXTURE_MODE as usize / 4] | 6;
        w(&mut bus, TEXTURE_MODE, mode);
        let filtered = draw(&mut bus);
        assert_ne!(filtered, point, "{:?}: subtexel sampling must blend", board);
        assert_ne!(filtered, 0);
        assert_ne!(filtered, 0xFFFF);

        bus.set_voodoo_texture_sampling(TextureSampling::Unfiltered);
        assert_eq!(draw(&mut bus), point, "{:?}: forced point sampling", board);
        assert_eq!(bus.voodoo.as_ref().unwrap().reg[0x100 + TEXTURE_MODE as usize / 4], mode, "the guest's filter bits stay intact");
        bus.set_voodoo_texture_sampling(TextureSampling::Default);
        assert_eq!(draw(&mut bus), filtered, "{:?}: restore game filtering", board);
    }
}

#[test]
fn the_tmus_hand_out_their_configuration() {
    // trexInit1 bit 18: TMU 0's "texels" are its configuration, which is
    // how Glide counts texture units. Two TMUs: D1h.
    for (board, config) in [(Board::Max, 0xD1u32), (Board::Standard, 0x11)] {
        let mut bus = bus(board);
        init(&mut bus);
        w(&mut bus, TREX_INIT1, 1 << 18);
        w(&mut bus, T_LOD, 0);
        w(&mut bus, FBZ_COLOR_PATH, 1 | 1 << 27);
        w(&mut bus, FBZ_MODE, RGB_WRITE);
        triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
        // The low byte as blue.
        assert_eq!(pixel(&bus, 0, 1, 1) & 0x1F, (config & 0xFF) as u16 >> 3, "{:?}", board);
        w(&mut bus, TREX_INIT1, 0);
    }
}

#[test]
fn a_string_move_into_the_frame_buffer_writes_what_its_dwords_write() {
    // A row of 64 RGB565 pixels in RAM, as a game's 2D picture.
    let row: Vec<u8> = (0..128u32).map(|i| (i * 37 + 5) as u8).collect();
    let lfb = BASE + 0x40_0000 + 5 * 2048 + 8 * 2;
    let (mut one, mut each) = (bus(Board::Standard), bus(Board::Standard));
    for bus in [&mut one, &mut each] {
        init(bus);
        w(bus, LFB_MODE, 0);
        bus.load_bytes(0x1000, &row);
    }
    assert!(one.move_to_voodoo(0x1000, lfb, row.len(), 4, false));
    for i in (0..row.len()).step_by(4) {
        each.write_32(lfb + i, each.read_32(0x1000 + i));
    }
    for x in 0..80 {
        assert_eq!(pixel(&one, 0, x, 5), pixel(&each, 0, x, 5), "pixel {x}");
    }
    assert_eq!(pixel(&one, 0, 8, 5), u16::from_le_bytes([row[0], row[1]]));
    // Registers, words, and moves going down go a dword at a time.
    assert!(!one.move_to_voodoo(0x1000, BASE + 0x100, 16, 4, false));
    assert!(!one.move_to_voodoo(0x1000, lfb, 16, 2, false));
    assert!(!one.move_to_voodoo(0x1000, lfb, 16, 4, true));
}

#[test]
fn a_services_copy_into_the_frame_buffer_goes_in_words_and_dwords() {
    // GDI's rows on the DC of a surface on the card (issue 910) go
    // through the services' copies, which the card has to take as a
    // program's copy would: no bytes, which it ignores. Ten pixels from
    // an odd one (a word, four dwords, a word), read back the same, then
    // four of them filled from another odd one.
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, LFB_MODE, 0);
    let row: Vec<u8> = (0..20u32).map(|i| (i * 37 + 5) as u8).collect();
    let at = |x: usize| (BASE + 0x40_0000 + 3 * 2048 + 2 * x) as u32;
    bus.guest_write_bytes(at(1), &row);
    for x in 0..12 {
        let want = match x {
            1..=10 => u16::from_le_bytes([row[2 * x - 2], row[2 * x - 1]]),
            _ => 0,
        };
        assert_eq!(pixel(&bus, 0, x, 3), want, "pixel {x}");
    }
    let mut back = vec![0; row.len()];
    bus.guest_read_bytes(at(1), &mut back);
    assert_eq!(back, row, "read back");
    bus.guest_fill(at(3), 8, 0x5A);
    for x in 2..8 {
        let want = match x {
            3..=6 => 0x5A5A,
            _ => u16::from_le_bytes([row[2 * x - 2], row[2 * x - 1]]),
        };
        assert_eq!(pixel(&bus, 0, x, 3), want, "filled pixel {x}");
    }
}

#[test]
fn a_string_move_into_a_banshee_writes_what_its_dwords_write() {
    const BAR1: usize = 0xD200_0000;
    const D3: usize = BASE + 0x20_0000;
    // 1-5-5-5 pixels, every fifth dword the chroma key, as Sub Culture
    // writes its overlay through the pixel pipeline.
    let data: Vec<u32> = (0..40u32)
        .map(|i| {
            if i % 5 == 0 {
                0
            } else {
                i.wrapping_mul(0x9E37_79B9) | 0x8000_8000
            }
        })
        .collect();
    let bytes: Vec<u8> = data.iter().flat_map(|d| d.to_le_bytes()).collect();
    // A tiled colour buffer at 4 MB, through BAR1: its first two tiles,
    // and row 3 of each. The pixels written are 6 to 85 of row 3, from
    // 64 on in the second tile.
    let tiles = BAR1 + 0x40_0000;
    let (row, next_tile) = (tiles + 3 * 128, tiles + 4096 + 3 * 128);
    let lfb = BASE + 0x100_0000 + 3 * 4096 + 6 * 2;
    let (mut one, mut each) = (bus(Board::Voodoo3), bus(Board::Voodoo3));
    for bus in [&mut one, &mut each] {
        // lfbMemoryConfig: the tile base at the top, all of BAR1 linear.
        bus.write_32(BASE + 0x0C, 0x1FFF);
        bus.write_32(D3 + 0x1EC, 0x40_0000);
        bus.write_32(D3 + 0x1F0, 1 << 15 | 8);
        bus.write_32(D3 + LFB_MODE as usize, 2 | 1 << 8);
        bus.write_32(D3 + FBZ_MODE as usize, CHROMA | RGB_WRITE);
        bus.write_32(D3 + CHROMA_KEY as usize, 0);
        for i in (0..8192).step_by(4) {
            bus.write_32(tiles + i, 0x1234_1234);
        }
        bus.load_bytes(0x1000, &bytes);
    }
    let read = |bus: &Bus, at: usize, len: usize| -> Vec<u32> {
        (0..len).step_by(4).map(|i| bus.read_32(at + i)).collect()
    };
    // Through the 3D engine's linear frame buffer.
    assert!(one.move_to_voodoo(0x1000, lfb, bytes.len(), 4, false));
    for i in (0..bytes.len()).step_by(4) {
        each.write_32(lfb + i, each.read_32(0x1000 + i));
    }
    assert_eq!(read(&one, tiles, 8192), read(&each, tiles, 8192));
    assert_eq!(one.read_32(row + 12), 0x1234_1234, "keyed");
    assert_ne!(one.read_32(row + 16), 0x1234_1234);
    assert_ne!(one.read_32(next_tile), 0x1234_1234, "pixel 64");
    // Into the memory through BAR1, below the tile base.
    let memory = BAR1 + 0x10_0000;
    assert!(one.move_to_voodoo(0x1000, memory, bytes.len(), 4, false));
    for i in (0..bytes.len()).step_by(4) {
        each.write_32(memory + i, each.read_32(0x1000 + i));
    }
    assert_eq!(read(&one, memory, bytes.len()), data);
    assert_eq!(read(&each, memory, bytes.len()), data);
    // Above the tile base, BAR1 is tiled: a dword at a time.
    one.write_32(BASE + 0x0C, 0);
    assert!(!one.move_to_voodoo(0x1000, memory, bytes.len(), 4, false));
}

#[test]
fn a_services_bytes_reach_a_banshees_memory_as_byte_accesses_do() {
    const BAR1: usize = 0xD200_0000;
    let memory = BAR1 + 0x10_0000;
    // An odd start and length, as a row of a 16-bit surface GDI blits
    // onto from an odd column: 3 bytes into a dword, 37 bytes.
    let at = memory + 3;
    let bytes: Vec<u8> = (0..37u32).map(|i| (i * 53 + 7) as u8).collect();
    let (mut one, mut each) = (bus(Board::Voodoo3), bus(Board::Voodoo3));
    for bus in [&mut one, &mut each] {
        bus.set_a20(true);
        // lfbMemoryConfig: the tile base at the top, all of BAR1 linear.
        bus.write_32(BASE + 0x0C, 0x1FFF);
        for i in (0..64).step_by(4) {
            bus.write_32(memory + i, 0x5A5A_5A5A);
        }
    }
    let dwords = |bus: &Bus| -> Vec<u32> {
        (0..64)
            .step_by(4)
            .map(|i| bus.read_32(memory + i))
            .collect()
    };
    // A service's write in one copy, and the same bytes one at a time.
    one.guest_write_bytes(at as u32, &bytes);
    for (i, &b) in bytes.iter().enumerate() {
        each.write_8(at + i, b);
    }
    assert_eq!(dwords(&one), dwords(&each));
    assert_eq!(one.read_32(memory), 0x075A_5A5A, "before the first");
    assert_eq!(one.read_8(at + 37), 0x5A, "after the last");
    // Read back the same ways, with a byte on each side.
    let mut read = vec![0; bytes.len() + 2];
    one.guest_read_bytes(at as u32 - 1, &mut read);
    let each_read: Vec<u8> = (0..read.len()).map(|i| each.read_8(at - 1 + i)).collect();
    assert_eq!(read, each_read);
    assert_eq!(read[1..=bytes.len()], bytes[..]);
    // Above the tile base BAR1 is tiled: its bytes are where the card
    // lays them out, for a service as for the CPU.
    for bus in [&mut one, &mut each] {
        bus.write_32(BASE + 0x0C, 0x100);
    }
    one.guest_write_bytes(at as u32, &bytes);
    for (i, &b) in bytes.iter().enumerate() {
        each.write_8(at + i, b);
    }
    let mut tiled = vec![0; bytes.len()];
    one.guest_read_bytes(at as u32, &mut tiled);
    assert_eq!(tiled, bytes);
    assert_eq!(dwords(&one), dwords(&each));
}

#[test]
fn frame_buffer_writes_and_reads() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let lfb = |x: usize, y: usize| BASE + 0x40_0000 + y * 2048 + x * 2;
    // Format 0: two RGB565 pixels a dword, into the front buffer.
    w(&mut bus, LFB_MODE, 0);
    bus.write_32(lfb(4, 3), 0x07E0_F800);
    assert_eq!((pixel(&bus, 0, 4, 3), pixel(&bus, 0, 5, 3)), (0xF800, 0x07E0));
    // A 16-bit write: one pixel.
    bus.write_16(lfb(7, 3), 0x001F);
    assert_eq!(pixel(&bus, 0, 7, 3), 0x001F);
    assert_eq!(bus.read_32(lfb(4, 3)), 0x07E0_F800);
    // Format 1 (x555) and format 5 (ARGB 8888).
    w(&mut bus, LFB_MODE, 1);
    bus.write_32(lfb(10, 3), 0x7C00);
    assert_eq!(pixel(&bus, 0, 10, 3), 0xF800);
    w(&mut bus, LFB_MODE, 5);
    bus.write_32(BASE + 0x40_0000 + 3 * 4096 + 12 * 4, 0xFF00_00FF);
    assert_eq!(pixel(&bus, 0, 12, 3), 0x001F);
    // Format 12: depth in the upper half, RGB565 in the lower.
    w(&mut bus, LFB_MODE, 12);
    bus.write_32(BASE + 0x40_0000 + 3 * 4096 + 14 * 4, 0x4321_07E0);
    assert_eq!((pixel(&bus, 0, 14, 3), depth(&bus, 14, 3)), (0x07E0, 0x4321));
    // Format 15: two depths.
    w(&mut bus, LFB_MODE, 15);
    bus.write_32(lfb(16, 3), 0x2222_1111);
    assert_eq!((depth(&bus, 16, 3), depth(&bus, 17, 3)), (0x1111, 0x2222));
    // Reading the auxiliary buffer (read buffer 2).
    w(&mut bus, LFB_MODE, 2 << 6);
    assert_eq!(bus.read_32(lfb(16, 3)), 0x2222_1111);
    // Writes into the back buffer, and the Y origin flip for writes.
    w(&mut bus, LFB_MODE, 1 << 4);
    bus.write_32(lfb(0, 0), 0xF800);
    assert_eq!(pixel(&bus, 1, 0, 0), 0xF800);
}

#[test]
fn frame_buffer_writes_through_the_pixel_pipeline() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // Depth test "less than" against a depth buffer of 1000h, with the
    // write's own depth (format 12) deciding.
    w(&mut bus, ZA_COLOR, 0x1000);
    w(&mut bus, FBZ_MODE, AUX_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    w(&mut bus, FBZ_MODE, RGB_WRITE | DEPTH_TEST | 1 << 5);
    w(&mut bus, LFB_MODE, 12 | 1 << 8);
    let lfb32 = |x: usize, y: usize| BASE + 0x40_0000 + y * 4096 + x * 4;
    bus.write_32(lfb32(1, 1), 0x2000_F800);
    assert_eq!(pixel(&bus, 0, 1, 1), 0, "farther: dropped");
    bus.write_32(lfb32(1, 1), 0x0800_F800);
    assert_eq!(pixel(&bus, 0, 1, 1), 0xF800);
}

#[test]
fn the_front_buffer_is_what_shows() {
    let mut bus = bus(Board::Standard);
    let before = rust_dos::video::frame_size(&bus);
    init(&mut bus);
    assert_eq!(rust_dos::video::frame_size(&bus), (640, 480));
    // Red into the back buffer, then swap.
    w(&mut bus, COLOR1, 0x00FF_0000);
    w(&mut bus, FBZ_MODE, RGB_WRITE | DRAW_BACK);
    w(&mut bus, FASTFILL_CMD, 0);
    w(&mut bus, SWAPBUFFER_CMD, 0);
    bus.sync_display();
    let mut frame = rust_dos::video::Frame::new(640, 480);
    rust_dos::video::render_screen(&mut frame, &bus);
    assert_eq!(&frame.rgba[0..3], &[0xFF, 0, 0]);
    // The output off: the VGA's picture again.
    cfg_write(&mut bus, 0, 0x40, 1);
    w(&mut bus, FBI_INIT0, 0);
    assert_eq!(rust_dos::video::frame_size(&bus), before);
}

#[test]
fn the_gamma_table_brightens_the_picture() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, COLOR1, 0x0080_8080);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    // A table that doubles everything (saturating): entry i = 16 i.
    cfg_write(&mut bus, 0, 0x40, 1);
    w(&mut bus, FBI_INIT1, 10 << 4);
    for i in 0..33u32 {
        let v = (i * 16).min(255);
        w(&mut bus, CLUT_DATA, i << 24 | v << 16 | v << 8 | v);
    }
    bus.sync_display();
    let mut frame = rust_dos::video::Frame::new(640, 480);
    rust_dos::video::render_screen(&mut frame, &bus);
    assert!(frame.rgba[0] >= 0xF0, "red {}", frame.rgba[0]);
}

#[test]
fn swaps_that_wait_for_the_retrace() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let front = |bus: &Bus| r(bus, STATUS) >> 10 & 3;
    let pending = |bus: &Bus| r(bus, STATUS) >> 28 & 7;
    // grBufferSwap(1): a swap at the next retrace.
    w(&mut bus, SWAPBUFFER_CMD, 1);
    assert_eq!(front(&bus), 1, "the buffers swap");
    assert_eq!(pending(&bus), 1, "the swap waits for the retrace");
    assert_ne!(r(&bus, STATUS) & 0x380, 0, "busy meanwhile");
    w(&mut bus, SWAPBUFFER_CMD, 1);
    assert_eq!(pending(&bus), 2);
    // A frame at 60 Hz later, the first is done; two frames, both.
    wait_ms(&mut bus, 17.0);
    assert_eq!(pending(&bus), 1);
    wait_ms(&mut bus, 17.0);
    assert_eq!(pending(&bus), 0);
    assert_eq!(r(&bus, STATUS) & 0x380, 0, "idle");
    // Glide's idle wait: several non-busy reads in a row.
    assert!((0..4).all(|_| r(&bus, STATUS) & 0x200 == 0));
    // The retrace bit comes and goes.
    let mut seen = [false; 2];
    for _ in 0..200 {
        seen[(r(&bus, STATUS) >> 6 & 1) as usize] = true;
        wait_ms(&mut bus, 0.1);
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn a_swap_interval_of_two_waits_for_the_second_retrace() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let pending = |bus: &Bus| r(bus, STATUS) >> 28 & 7;
    // A swap at the next retrace, and the time right after it.
    w(&mut bus, SWAPBUFFER_CMD, 1);
    for _ in 0..400 {
        if pending(&bus) == 0 {
            break;
        }
        wait_ms(&mut bus, 0.1);
    }
    assert_eq!(pending(&bus), 0, "the first swap shows within a frame");
    // grBufferSwap(2), as 3dfx's Glide writes it: the field holds the
    // retraces to wait less one, so the swap waits out the retrace about
    // a frame later and shows at the one after it.
    w(&mut bus, SWAPBUFFER_CMD, 1 << 1 | 1);
    wait_ms(&mut bus, 17.0);
    assert_eq!(pending(&bus), 1, "one retrace isn't enough");
    wait_ms(&mut bus, 17.0);
    assert_eq!(pending(&bus), 0, "the second shows it");
}

#[test]
fn its_swaps_are_the_frames_drawn_while_it_shows() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let start = bus.frames_drawn;
    for _ in 0..10 {
        w(&mut bus, SWAPBUFFER_CMD, 1);
        wait_ms(&mut bus, 17.0);
        bus.sync_display();
    }
    wait_ms(&mut bus, 17.0);
    bus.sync_display();
    assert_eq!(bus.frames_drawn - start, 10);
    // With the output off, the VGA's picture shows again, which is a frame,
    // and the swaps don't count.
    cfg_write(&mut bus, 0, 0x40, 1);
    w(&mut bus, FBI_INIT0, 0);
    for _ in 0..3 {
        w(&mut bus, SWAPBUFFER_CMD, 0);
        wait_ms(&mut bus, 17.0);
        bus.sync_display();
    }
    assert_eq!(bus.frames_drawn - start, 11);
}

#[test]
fn the_frame_rate_cap_holds_swaps_a_frame_time_apart() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.set_fps_cap(Some(20));
    let front = |bus: &Bus| r(bus, STATUS) >> 10 & 3;
    let due_ms = |ticks: u64| ticks as f64 * 1000.0 / 1_193_182.0;
    // The first swap happens at once.
    wait_ms(&mut bus, 10.0);
    w(&mut bus, SWAPBUFFER_CMD, 0);
    assert_eq!(front(&bus), 1, "swapped at once");
    assert!(bus.hold.is_none());
    // One soon after waits for its turn, 50 ms after the first, and the
    // program with it.
    w(&mut bus, SWAPBUFFER_CMD, 0);
    assert_eq!(front(&bus), 1, "not swapped yet");
    let hold = bus.hold.expect("the program waits");
    assert!((due_ms(hold.until) - 60.0).abs() < 0.01, "due at {} ms", due_ms(hold.until));
    wait_ms(&mut bus, 51.0);
    assert_eq!(front(&bus), 0, "swapped at its time");
    // One long after its turn happens when it comes, and the turns start
    // again from it as from a swap a frame time late: the next happens
    // at once too, and the one after it waits 50 ms from the late one.
    wait_ms(&mut bus, 270.0);
    let late = bus.clock.now_ns() as f64 / 1e6;
    w(&mut bus, SWAPBUFFER_CMD, 0);
    assert_eq!(front(&bus), 1, "a late swap isn't held");
    wait_ms(&mut bus, 1.0);
    w(&mut bus, SWAPBUFFER_CMD, 0);
    assert_eq!(front(&bus), 0, "nor the one after it");
    w(&mut bus, SWAPBUFFER_CMD, 0);
    let due = due_ms(bus.hold.unwrap().until);
    assert!((due - late - 50.0).abs() < 0.05, "due at {} ms after one at {} ms", due, late);
    // A write behind the held swap waits for it.
    w(&mut bus, COLOR0, 0);
    assert_eq!(front(&bus), 1);
    assert!(bus.clock.now_ns() as f64 / 1e6 >= due - 0.01);
    // Without the cap, swaps happen at once.
    bus.set_fps_cap(None);
    w(&mut bus, SWAPBUFFER_CMD, 0);
    assert_eq!(front(&bus), 0);
}

#[test]
fn a_swap_at_the_retrace_isnt_held_by_a_cap_at_the_cards_rate() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    let hz = bus.voodoo.as_ref().unwrap().refresh_hz();
    // A cap at the card's own rate holds no swap that waits for the
    // retrace: the retrace already keeps them to that rate.
    bus.set_fps_cap(Some(hz.ceil() as u32));
    for _ in 0..10 {
        w(&mut bus, SWAPBUFFER_CMD, 1);
        assert!(bus.hold.is_none(), "held at {} ns", bus.clock.now_ns());
        w(&mut bus, COLOR0, 0);
        wait_ms(&mut bus, 1.0);
    }
    // At half the rate, the swap waits for its turn, and then for a
    // retrace: the one nearest its turn, every other retrace.
    bus.set_fps_cap(Some((hz / 2.0).floor() as u32));
    let mut shown = Vec::new();
    for _ in 0..20 {
        w(&mut bus, SWAPBUFFER_CMD, 1);
        w(&mut bus, COLOR0, 0);
        shown.push(bus.frame_cap.get().last().unwrap());
    }
    let frame = (1e9 / hz) as u64;
    let gaps: Vec<u64> = shown.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps[2..].iter().all(|&gap| gap.abs_diff(2 * frame) < 1000), "{:?} at {} Hz", gaps, hz);
}

#[test]
fn a_full_fifo_waits_for_the_swap() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    // No memory FIFO: 64 entries, the swap command's own and 63 more.
    w(&mut bus, SWAPBUFFER_CMD, 1);
    let start = bus.clock.now_ns();
    for _ in 0..63 {
        w(&mut bus, COLOR0, 0);
    }
    assert!(bus.clock.now_ns() - start < 1_000_000, "the FIFO holds 64");
    w(&mut bus, COLOR0, 0);
    let waited = bus.clock.now_ns() - start;
    assert!(waited > 1_000_000, "the next write waits for the retrace ({} ns)", waited);
    assert_eq!(r(&bus, STATUS) >> 28 & 7, 0);
}

#[test]
fn a_load_keeps_whether_the_program_has_drawn() {
    use rust_dos::savestate::machine;
    use rust_dos::voodoo::banshee::{VGA_INIT0, VID_PROC_CFG};
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    cpu.bus = bus(Board::Voodoo3);
    // The desktop of a Voodoo3's own modes, which a load works out again.
    for (reg, value) in [(VGA_INIT0, 0x0000_1140), (VID_PROC_CFG, 0x0904_0081)] {
        cpu.bus.write_32(BASE + reg as usize, value);
    }
    for drawn in [false, true] {
        cpu.bus.vga.drawn = drawn;
        let saved = machine::save(&cpu);
        cpu.bus.vga.drawn = !drawn;
        machine::load(&mut cpu, &saved).unwrap();
        assert_eq!(cpu.bus.vga.drawn, drawn);
        assert!(cpu.bus.vga.dirty, "the whole picture is shown again");
    }
}

#[test]
fn a_saved_card_comes_back() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, COLOR1, 0x0000_FF00);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    w(&mut bus, SWAPBUFFER_CMD, 1);
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    cpu.bus = bus;
    let state = rust_dos::savestate::machine::save(&cpu);
    // Change everything, then load.
    w(&mut cpu.bus, COLOR1, 0);
    w(&mut cpu.bus, FASTFILL_CMD, 0);
    cpu.bus.reset_voodoo();
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    let bus = &cpu.bus;
    assert!(bus.voodoo_output());
    assert_eq!(pixel(bus, 0, 3, 3), 0x07E0);
    assert_eq!(r(bus, STATUS) >> 28 & 7, 1, "the pending swap too");
    assert_eq!(r(bus, STATUS) >> 10 & 3, 1);
}

#[test]
fn states_need_the_same_card() {
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    let without = rust_dos::savestate::machine::save(&cpu);
    cpu.bus.configure_voodoo(Some(Board::Standard));
    assert!(rust_dos::savestate::machine::load(&mut cpu, &without).is_err());
    let with = rust_dos::savestate::machine::save(&cpu);
    cpu.bus.configure_voodoo(Some(Board::Max));
    assert!(rust_dos::savestate::machine::load(&mut cpu, &with).is_err());
    cpu.bus.configure_voodoo(None);
    assert!(rust_dos::savestate::machine::load(&mut cpu, &with).is_err());
    assert!(rust_dos::savestate::machine::load(&mut cpu, &without).is_ok());
}

#[test]
fn the_debugger_reads_the_window() {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, COLOR0, 0x1122_3344);
    assert_eq!(bus.peek_8(BASE + COLOR0 as usize), 0x44);
    assert_eq!(bus.peek_8(BASE + COLOR0 as usize + 3), 0x11);
    let status = bus.voodoo_status().unwrap();
    assert_eq!(status["output"], true);
    assert_eq!(status["width"], 640);
}

/// Draw a bit of everything: a fastfill, textured, blended, fogged and
/// depth-tested triangles in many strips, frame buffer writes between
/// them, and a stippled triangle.
fn scene(bus: &mut Bus) {
    init(bus);
    w(bus, ZA_COLOR, 0xFFFF);
    w(bus, COLOR1, 0x0020_4060);
    w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | 1 << 8);
    w(bus, FASTFILL_CMD, 0);
    textured_square(bus, 10, true, |x, y| (x * 7 + y * 3) << 11 | (y * 5) << 5 | (x * 3));
    for i in 0..40 {
        let y = (i * 11 % 400) as f32;
        let x = (i * 37 % 500) as f32;
        w(bus, FBZ_COLOR_PATH, if i % 3 == 0 { 1 | 1 << 27 } else { 0 });
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | DEPTH_TEST | 3 << 5 | 1 << 8);
        w(bus, ALPHA_MODE, if i % 2 == 0 { 1 << 4 | 1 << 8 | 5 << 12 } else { 0 });
        w(bus, FOG_MODE, (i % 4 == 0) as u32);
        flat(bus, i * 6 % 256, i * 13 % 256, 255 - i * 5 % 256, 90 + i);
        w(bus, D_R_DX, 3 << 11);
        w(bus, D_R_DY, 2 << 11);
        w(bus, START_Z, (0x4000 + i * 100) << 12);
        w(bus, D_S_DX, (i % 5 + 1) << 17);
        triangle(bus, [(x, y), (x + 120.0, y + 17.0), (x + 30.0, y + 90.0)]);
        if i % 7 == 0 {
            w(bus, LFB_MODE, 0);
            bus.write_32(BASE + 0x40_0000 + (y as usize + 5) * 2048 + (x as usize + 6) * 2, 0x1234_5678);
        }
    }
    for i in 0..32 {
        w(bus, FOG_TABLE + 4 * i, (i * 8) << 24 | (i * 8 + 4) << 8);
    }
    w(bus, FOG_MODE, 1);
    w(bus, FBZ_COLOR_PATH, 0);
    w(bus, 0x140, 0xAAAA_5555);
    w(bus, FBZ_MODE, RGB_WRITE | 1 << 2);
    triangle(bus, [(300.0, 300.0), (400.0, 310.0), (320.0, 420.0)]);
    w(bus, FBZ_MODE, RGB_WRITE | 1 << 2 | 1 << 12);
    triangle(bus, [(100.0, 300.0), (200.0, 310.0), (120.0, 420.0)]);
}

#[test]
fn triangles_past_the_screens_edges_draw_the_same_on_any_number_of_workers() {
    // With the Y origin at the bottom and a clip rectangle of the screen,
    // as Glide programs set them: triangles over each edge, whose rows
    // past the origin wrap around to rows the clip rectangle drops, go to
    // the workers like any other; those far off, and those without
    // clipping, are drawn whole.
    let pictures: Vec<(Vec<u8>, u32, u32)> = [0, 1, 4]
        .into_iter()
        .map(|workers| {
            let mut bus = bus(Board::Max);
            bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Max, workers));
            init(&mut bus);
            cfg_write(&mut bus, 0, 0x40, 1);
            w(&mut bus, FBI_INIT3, 479 << 22);
            w(&mut bus, CLIP_LEFT_RIGHT, 640);
            w(&mut bus, CLIP_LOW_Y_HIGH_Y, 480);
            for i in 0..120u32 {
                let clipped = i % 5 != 4;
                w(&mut bus, FBZ_MODE, RGB_WRITE | Y_ORIGIN | if clipped { CLIPPING } else { 0 });
                flat(&mut bus, i * 9 % 256, 255 - i * 7 % 256, i * 31 % 256, 0);
                let f = i as f32;
                let (x, y) = match i % 6 {
                    0 => (f * 5.0, -40.0 + f),
                    1 => (f * 5.0, 440.0 + f / 2.0),
                    2 => (-60.0 + f, f * 4.0),
                    3 => (590.0 + f / 2.0, f * 4.0),
                    4 => (f * 4.0, 900.0 + f * 9.0),
                    _ => (f * 4.0, -700.0 - f * 3.0),
                };
                triangle(&mut bus, [(x, y), (x + 110.0, y + 23.0), (x + 35.0, y + 95.0)]);
            }
            let v = bus.voodoo.as_ref().unwrap();
            (v.frame_buffer().to_bytes(), r(&bus, FBI_PIXELS_OUT), r(&bus, FBI_PIXELS_IN))
        })
        .collect();
    assert!(pictures[0].1 > 10_000, "the scene draws ({} pixels)", pictures[0].1);
    for (i, p) in pictures.iter().enumerate().skip(1) {
        assert_eq!((p.1, p.2), (pictures[0].1, pictures[0].2), "pixel counts, {} workers", [0, 1, 4][i]);
        assert!(p.0 == pictures[0].0, "frame buffer differs with {} workers", [0, 1, 4][i]);
    }
}

#[test]
fn any_number_of_workers_draws_the_same_picture() {
    let pictures: Vec<(Vec<u8>, u32)> = [0, 1, 4]
        .into_iter()
        .map(|workers| {
            let mut bus = bus(Board::Max);
            bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Max, workers));
            scene(&mut bus);
            let v = bus.voodoo.as_ref().unwrap();
            (v.frame_buffer().to_bytes(), r(&bus, FBI_PIXELS_OUT))
        })
        .collect();
    assert!(pictures[0].1 > 10_000, "the scene draws ({} pixels)", pictures[0].1);
    for (i, p) in pictures.iter().enumerate().skip(1) {
        assert_eq!(p.1, pictures[0].1, "pixel counts, {} workers", [0, 1, 4][i]);
        assert!(p.0 == pictures[0].0, "frame buffer differs with {} workers", [0, 1, 4][i]);
    }
}

#[test]
fn frame_buffer_reads_see_what_was_just_drawn() {
    let mut bus = bus(Board::Standard);
    bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Standard, 3));
    init(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    flat(&mut bus, 255, 0, 0, 0);
    triangle(&mut bus, [(0.0, 0.0), (64.0, 0.0), (0.0, 64.0)]);
    w(&mut bus, LFB_MODE, 0);
    assert_eq!(bus.read_32(BASE + 0x40_0000 + 10 * 2048 + 4 * 2), 0xF800_F800);
}

/// Rasterizer speed: 2000 textured, bilinear, fogged triangles a frame.
/// `cargo test --release --test video voodoo_tests::benchmark -- --ignored
/// --nocapture`.
#[test]
#[ignore]
fn benchmark_rasterizer() {
    for workers in [0, 1, 2, 4] {
        let mut bus = bus(Board::Standard);
        bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Standard, workers));
        init(&mut bus);
        textured_square(&mut bus, 10, true, |x, y| ((x * 7 + y * 3) << 11) | (x * 3));
        w(&mut bus, FOG_MODE, 1);
        w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | DEPTH_TEST | 7 << 5 | 1 << 8);
        w(&mut bus, D_S_DX, 1 << 17);
        w(&mut bus, D_T_DY, 1 << 17);
        let start = std::time::Instant::now();
        let frames = 10;
        for frame in 0..frames {
            for i in 0..2000u32 {
                let x = ((i * 53 + frame * 7) % 560) as f32;
                let y = ((i * 29) % 420) as f32;
                triangle(&mut bus, [(x, y), (x + 60.0, y + 8.0), (x + 12.0, y + 50.0)]);
            }
            w(&mut bus, SWAPBUFFER_CMD, 0);
        }
        let _ = bus.voodoo.as_ref().unwrap().frame_buffer();
        let per_frame = start.elapsed() / frames;
        println!("{} workers: {:?} a frame ({} pixels)", workers, per_frame, r(&bus, FBI_PIXELS_OUT) / frames);
    }
}

/// DOSBox-X's card and this one, given the same writes, hold the same
/// frame buffer at every swap: a trace recorded by a DOSBox-X built with
/// a `VOODOO_TRACE` hook (13-byte records: kind, then three
/// little-endian dwords; `P` a PCI configuration byte written, `W` a
/// dword written with its mask, `R` a dword read, `S` a swap with the
/// FNV-1a hash of the frame buffer after it) replayed here. rust-dos
/// records its own with `RUST_DOS_VOODOO_RECORD=path` (with a `B` record
/// first, the board), which checks that a change to the rasterizer draws
/// the same, and times it (`RUST_DOS_VOODOO_WORKERS` threads). Local only:
/// `RUST_DOS_VOODOO_TRACE=path cargo test --release --test video
/// voodoo_tests::replays_a_dosbox_x_trace -- --ignored --nocapture`.
#[test]
#[ignore]
fn replays_a_dosbox_x_trace() {
    let Ok(path) = std::env::var("RUST_DOS_VOODOO_TRACE") else { return };
    let data = std::fs::read(path).unwrap();
    let workers = std::env::var("RUST_DOS_VOODOO_WORKERS").map_or(4, |w| w.parse().unwrap());
    let mut v = rust_dos::voodoo::Voodoo::with_workers(Board::Max, workers);
    let started = std::time::Instant::now();
    let now = rust_dos::voodoo::Now::default();
    let fnv = |bytes: &[u8]| bytes.iter().fold(2166136261u32, |h, &b| (h ^ b as u32).wrapping_mul(16777619));
    let (mut swaps, mut bad_swaps, mut reads, mut bad_reads) = (0, 0, 0, 0);
    for (i, record) in data.as_chunks::<13>().0.iter().enumerate() {
        let word = |n: usize| u32::from_le_bytes(record[1 + 4 * n..5 + 4 * n].try_into().unwrap());
        match record[0] {
            // A recording of rust-dos's own starts with the board, its
            // number in `Board::ALL`.
            b'B' => {
                let board = Board::ALL.get(word(0) as usize).copied().unwrap_or(Board::Max);
                v = rust_dos::voodoo::Voodoo::with_workers(board, workers);
            }
            b'P' => {
                v.config_write(word(0) as u8, word(1) as u8);
            }
            b'W' => {
                v.write(word(0) << 2, word(1), word(2), now);
            }
            // Frame buffer reads; the registers' depend on time.
            b'R' if word(0) & (0xC0_0000 / 4) != 0 => {
                reads += 1;
                let got = v.read(word(0) << 2, now);
                if got != word(1) {
                    if bad_reads < 5 {
                        println!("record {}: LFB read {:06X} = {:08X}, DOSBox-X {:08X}", i, word(0) << 2, got, word(1));
                    }
                    bad_reads += 1;
                }
            }
            b'S' => {
                swaps += 1;
                let hash = fnv(&v.frame_buffer().to_bytes());
                if hash != word(1) {
                    if bad_swaps < 5 {
                        println!("record {}: swap {} differs", i, swaps);
                    }
                    bad_swaps += 1;
                }
            }
            _ => {}
        }
    }
    println!(
        "{} swaps, {} differ; {} LFB reads, {} differ; {:.2}s",
        swaps,
        bad_swaps,
        reads,
        bad_reads,
        started.elapsed().as_secs_f64()
    );
    assert_eq!((bad_swaps, bad_reads), (0, 0));
}

/// The OpenGL renderer's recording since it last took it.
fn take_mirror(bus: &mut Bus) -> rust_dos::voodoo::mirror::Frame {
    bus.voodoo.as_mut().unwrap().take_mirror().expect("recording")
}

#[test]
fn the_opengl_renderer_gets_what_is_drawn() {
    use rust_dos::voodoo::mirror::{Command, Fill, Pixels};
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    // First the buffers as they are.
    let frame = take_mirror(&mut bus);
    assert!(frame.output);
    assert_eq!((frame.width, frame.height, frame.front), (640, 480, Some(0)));
    let [Command::Resync(snapshot)] = &frame.commands[..] else { panic!("{:?}", frame.commands) };
    assert_eq!((snapshot.layout.width, snapshot.layout.height), (640, 480));
    assert_eq!(snapshot.layout.color, [0, 150 * 0x1000 / 2]);
    assert_eq!(snapshot.layout.aux, Some(2 * 150 * 0x1000 / 2));
    assert_eq!(snapshot.color[0].len(), 640 * 480);

    // A fastfill, two Gouraud triangles and a frame buffer write.
    w(&mut bus, COLOR1, 0x0012_3456);
    w(&mut bus, ZA_COLOR, 0x1234);
    w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | CLIPPING);
    w(&mut bus, FASTFILL_CMD, 0);
    flat(&mut bus, 100, 0, 0, 255);
    w(&mut bus, D_R_DX, 2 << 12);
    w(&mut bus, FBZ_COLOR_PATH, 0);
    triangle(&mut bus, [(10.0, 10.0), (50.0, 10.0), (10.0, 50.0)]);
    triangle(&mut bus, [(50.0, 10.0), (50.0, 50.0), (10.0, 50.0)]);
    w(&mut bus, LFB_MODE, 0);
    bus.write_32(BASE + 0x40_0000 + 5 * 2048 + 4 * 2, 0xF800_07E0);
    let frame = take_mirror(&mut bus);
    let [Command::Fill(fill), Command::Draw(draw), Command::Pixels(pixels)] = &frame.commands[..] else {
        panic!("{:?}", frame.commands)
    };
    assert_eq!(
        *fill,
        Fill {
            dest: 0,
            rect: [0, 640, 0, 480],
            color: Some(0x12_3456),
            aux: Some(0x1234),
            alpha_planes: false,
            pattern: None,
        }
    );
    assert_eq!(draw.vertices.len(), 6, "the same state: one draw");
    assert_eq!(draw.state.clip, Some([0, 640, 0, 480]));
    // The card samples pixel 10 at its left edge, where red is 100: at
    // the vertex, half a pixel left of the pixel's centre, it is 99.
    let a = draw.vertices[0];
    assert_eq!(a.pos, [10.0, 10.0]);
    assert_eq!(a.color, [99.0, 0.0, 0.0, 255.0]);
    assert_eq!(draw.vertices[1].color[0], 179.0);
    assert_eq!(*pixels, Pixels { dest: Some(0), x: 4, y: 5, values: vec![0x07E0, 0xF800] });
    // The software drew the same.
    assert_eq!(pixel(&bus, 0, 4, 5), 0x07E0);
}

#[test]
fn opengl_mode_reads_back_synchronized_colour_and_depth() {
    for workers in [0, 3] {
        let mut bus = bus(Board::Standard);
        bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Standard, workers));
        init(&mut bus);
        let card = bus.voodoo.as_mut().unwrap();
        card.set_mirror(true);
        card.set_software_picture(false);
        take_mirror(&mut bus);
        w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
        flat(&mut bus, 255, 0, 0, 255);
        w(&mut bus, START_Z, 0x1234 << 12);
        triangle(&mut bus, [(10.0, 10.0), (50.0, 10.0), (10.0, 50.0)]);
        w(&mut bus, LFB_MODE, 0);
        let addr = BASE + 0x40_0000 + 20 * 2048 + 20 * 2;
        assert_eq!(bus.read_32(addr), 0xF800_F800, "colour, workers={workers}");
        w(&mut bus, LFB_MODE, 2 << 6);
        assert_eq!(bus.read_32(addr), 0x1234_1234, "depth, workers={workers}");
    }
}

#[test]
fn lfb_writes_separate_identical_opengl_draws() {
    use rust_dos::voodoo::mirror::Command;
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    flat(&mut bus, 255, 0, 0, 255);
    triangle(&mut bus, [(10.0, 10.0), (50.0, 10.0), (10.0, 50.0)]);
    w(&mut bus, LFB_MODE, 0);
    bus.write_32(BASE + 0x40_0000 + 20 * 2048 + 20 * 2, 0x07E0_07E0);
    triangle(&mut bus, [(10.0, 10.0), (50.0, 10.0), (10.0, 50.0)]);
    let frame = take_mirror(&mut bus);
    let [Command::Draw(first), Command::Pixels(pixels), Command::Draw(last)] = &frame.commands[..] else {
        panic!("LFB writes must precede the second draw: {:?}", frame.commands);
    };
    assert_eq!(first.state, last.state);
    assert_eq!((first.vertices.len(), last.vertices.len()), (3, 3));
    assert_eq!((pixels.x, pixels.y), (20, 20));
    assert_eq!(pixel(&bus, 0, 20, 20), 0xF800);
}

#[test]
fn frame_buffer_writes_are_recorded_a_row_a_buffer() {
    use rust_dos::voodoo::mirror::{Command, Pixels};
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    // Format 12: depth and a 5-6-5 colour, a pixel a dword.
    w(&mut bus, LFB_MODE, 12);
    for y in 7..9u32 {
        for x in 3..7u32 {
            bus.write_32(BASE + 0x40_0000 + (y * 4096 + x * 4) as usize, (0x1000 + x) << 16 | (0x20 + y));
        }
    }
    // Format 15: two depths a dword, no colour.
    w(&mut bus, LFB_MODE, 15);
    bus.write_32(BASE + 0x40_0000 + 20 * 2048 + 8 * 2, 0x0002_0001);
    let frame = take_mirror(&mut bus);
    let mut pixels: Vec<&Pixels> = frame
        .commands
        .iter()
        .map(|c| match c {
            Command::Pixels(p) => p,
            other => panic!("{:?}", other),
        })
        .collect();
    // In any order: each buffer's rows go on top of their own.
    pixels.sort_by_key(|p| (p.y, p.dest.is_none()));
    let colour = |y| Pixels { dest: Some(0), x: 3, y, values: vec![0x20 + y as u16; 4] };
    let depth = |y| Pixels { dest: None, x: 3, y, values: (3..7).map(|x| 0x1000 + x).collect() };
    assert_eq!(
        pixels,
        [&colour(7), &depth(7), &colour(8), &depth(8), &Pixels { dest: None, x: 8, y: 20, values: vec![1, 2] }]
    );
    // A drawing after them breaks the rows: what comes then goes on top.
    w(&mut bus, LFB_MODE, 0);
    bus.write_32(BASE + 0x40_0000 + 30 * 2048, 0x0001_0001);
    w(&mut bus, FASTFILL_CMD, 0);
    bus.write_32(BASE + 0x40_0000 + 30 * 2048 + 4, 0x0001_0001);
    let frame = take_mirror(&mut bus);
    assert!(
        matches!(&frame.commands[..], [Command::Pixels(_), Command::Fill(_), Command::Pixels(p)] if p.x == 2),
        "{:?}",
        frame.commands
    );
}

#[test]
fn lfb_writes_keep_their_order_among_queued_triangles() {
    let pictures: Vec<Vec<u8>> = [0, 1, 3]
        .into_iter()
        .map(|workers| {
            let mut bus = bus(Board::Max);
            bus.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Max, workers));
            init(&mut bus);
            w(&mut bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
            for i in 0..40u32 {
                flat(&mut bus, i * 6, 255 - i * 6, i * 3, 0);
                w(&mut bus, START_Z, (i * 100) << 12);
                triangle(&mut bus, [(0.0, 0.0), (300.0, (i * 10) as f32), (10.0, 200.0 + i as f32)]);
                // Frame buffer writes over the triangles, colour and depth.
                w(&mut bus, LFB_MODE, if i % 2 == 0 { 0 } else { 12 });
                for y in i * 4..i * 4 + 30 {
                    for x in (i..i + 120).step_by(2) {
                        let at = if i % 2 == 0 { y * 2048 + x * 2 } else { y * 4096 + x * 4 };
                        bus.write_32(BASE + 0x40_0000 + at as usize, i << 24 | y << 8 | x);
                    }
                }
            }
            bus.voodoo.as_ref().unwrap().frame_buffer().to_bytes()
        })
        .collect();
    assert!(pictures[0] == pictures[1], "1 worker");
    assert!(pictures[0] == pictures[2], "3 workers");
}

#[test]
fn the_opengl_renderer_gets_the_textures_as_the_card_reads_them() {
    use rust_dos::voodoo::mirror::Command;
    let textures = |frame: &rust_dos::voodoo::mirror::Frame| -> Vec<rust_dos::voodoo::mirror::Texture> {
        frame.commands.iter().filter_map(|c| if let Command::Texture(t) = c { Some((**t).clone()) } else { None }).collect()
    };
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    textured_square(&mut bus, 10, false, |x, y| ((x * 4) << 11) | (y * 4));
    let frame = take_mirror(&mut bus);
    let decoded = textures(&frame);
    assert_eq!(decoded.len(), 1, "one texture for both triangles");
    let level = &decoded[0].levels[0];
    assert_eq!((level.width, level.height), (8, 8), "level 5 of a 256x256 texture");
    // Texel (3, 2): red 12 and blue 8 of 5-6-5, widened to 8 bits.
    assert_eq!(level.argb(2 * 8 + 3), 0xFF63_0042);
    let draw = frame.commands.iter().find_map(|c| if let Command::Draw(d) = c { Some(d) } else { None }).unwrap();
    let unit = draw.state.tmu[0].unwrap();
    assert_eq!((unit.texture, unit.first_level, unit.width, unit.height), (decoded[0].id, 5, 256, 256));
    assert!(draw.state.tmu[1].is_none());

    // Drawn with again: nothing new to decode.
    triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    assert!(textures(&take_mirror(&mut bus)).is_empty());
    // Its texels written: the same texture again, as it is now.
    bus.write_32(BASE + 0x80_0000 + (5 << 17), 0xFFFF_FFFF);
    triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    let again = textures(&take_mirror(&mut bus));
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id, decoded[0].id);
    assert_eq!(again[0].levels[0].argb(0), 0xFFFF_FFFF);
}

#[test]
fn a_palette_loaded_again_reuses_the_decoded_texture() {
    use rust_dos::voodoo::mirror::Command;
    // Palette entry `entry` through NCC table 0's I or Q registers.
    let palette = |bus: &mut Bus, entry: u32, rgb: u32| {
        let data = 1 << 31 | (entry >> 1) << 24 | rgb;
        w(bus, 0x334 + 4 * (entry & 1), data);
    };
    // The textures decoded since the last frame, and the one drawn with.
    let decoded = |bus: &mut Bus| -> (Vec<u32>, u32) {
        let frame = take_mirror(bus);
        let mut ids = Vec::new();
        let mut drawn = 0;
        for c in &frame.commands {
            match c {
                Command::Texture(t) => ids.push(t.id),
                Command::Draw(d) => drawn = d.state.tmu[0].unwrap().texture,
                _ => {}
            }
        }
        (ids, drawn)
    };
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    // An 8-bit texture of palette entry 1, as a program draws it after
    // loading its palette each time.
    palette(&mut bus, 1, 0xFF_0000);
    textured_square(&mut bus, 5, false, |_, _| 0x0101);
    let (ids, red) = decoded(&mut bus);
    assert_eq!(ids, [red]);
    palette(&mut bus, 1, 0x00_FF00);
    triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    let (ids, green) = decoded(&mut bus);
    assert_eq!(ids, [green], "other colours, decoded again");
    assert_ne!(green, red);
    // The first palette again: the texture decoded with it is good.
    palette(&mut bus, 1, 0xFF_0000);
    triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    assert_eq!(decoded(&mut bus), (vec![], red));
}

/// The textures decoded since the last frame, by number and first texel,
/// and the number of the one drawn with last.
fn decoded_and_drawn(bus: &mut Bus) -> (Vec<(u32, u32)>, u32) {
    use rust_dos::voodoo::mirror::Command;
    let (mut decoded, mut drawn) = (Vec::new(), 0);
    for c in &take_mirror(bus).commands {
        match c {
            Command::Texture(t) => decoded.push((t.id, t.levels[0].argb(0))),
            Command::Draw(d) => drawn = d.state.tmu[0].unwrap().texture,
            _ => {}
        }
    }
    (decoded, drawn)
}

/// A card that records for the OpenGL renderer.
fn recording() -> Bus {
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    bus
}

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

#[test]
fn a_texture_written_again_unchanged_is_not_decoded_again() {
    let mut bus = recording();
    textured_square(&mut bus, 10, false, |_, _| 0xFFFF);
    let (decoded, white) = decoded_and_drawn(&mut bus);
    assert_eq!(decoded, [(white, WHITE)]);
    textured_square(&mut bus, 10, false, |_, _| 0xFFFF);
    assert_eq!(decoded_and_drawn(&mut bus), (vec![], white));
    // The last texel alone changes: it is another texture.
    textured_square(&mut bus, 10, false, |x, y| {
        if (x, y) == (7, 7) { 0 } else { 0xFFFF }
    });
    let (decoded, drawn) = decoded_and_drawn(&mut bus);
    assert_eq!(decoded, [(drawn, WHITE)]);
}

#[test]
fn textures_that_take_turns_in_one_place_are_decoded_until_they_are_known() {
    let mut bus = recording();
    let mut draw = |texel: u32| {
        textured_square(&mut bus, 10, false, |_, _| texel);
        decoded_and_drawn(&mut bus)
    };
    let (_, first) = draw(0xFFFF);
    // The second takes the first one's number, as a texture that a program
    // changes does.
    assert_eq!(draw(0), (vec![(first, BLACK)], first));
    // The first one comes back, and is kept beside the second.
    let (decoded, white) = draw(0xFFFF);
    assert_eq!(decoded, [(white, WHITE)]);
    assert_ne!(white, first);
    for _ in 0..3 {
        assert_eq!(draw(0), (vec![], first));
        assert_eq!(draw(0xFFFF), (vec![], white));
    }
    // A third doesn't take the number of one of those.
    let (decoded, red) = draw(0xF800);
    assert_eq!(decoded, [(red, 0xFFFF_0000)]);
    assert!(![first, white].contains(&red));
    assert_eq!(draw(0), (vec![], first));
}

#[test]
fn a_texture_that_changes_by_way_of_a_known_one_takes_two_numbers() {
    // As a light that flickers and is off between two flickers.
    let mut bus = recording();
    let mut draw = |texel: u32| {
        textured_square(&mut bus, 10, false, |_, _| texel);
        decoded_and_drawn(&mut bus).1
    };
    let mut numbers = std::collections::BTreeSet::new();
    for texel in 1..20 {
        numbers.extend([draw(0), draw(texel)]);
    }
    assert_eq!(numbers.len(), 2);
}

#[test]
fn a_texture_that_changes_keeps_its_number() {
    let mut bus = recording();
    textured_square(&mut bus, 10, false, |_, _| 1);
    let (_, id) = decoded_and_drawn(&mut bus);
    for texel in 2..20 {
        textured_square(&mut bus, 10, false, |_, _| texel);
        let (decoded, drawn) = decoded_and_drawn(&mut bus);
        assert_eq!((decoded.len(), decoded[0].0, drawn), (1, id, id));
    }
}

#[test]
fn the_same_texels_in_two_places_are_one_texture() {
    let mut bus = recording();
    textured_square(&mut bus, 10, false, |_, _| 0xFFFF);
    let (_, id) = decoded_and_drawn(&mut bus);
    // Level 5 of the texture whose base is 64 KB on, written there through
    // the download window, which goes by the base.
    let elsewhere = |bus: &mut Bus, texel: u32| {
        w(bus, TEX_BASE_ADDR, 0x1_0000 >> 3);
        for y in 0..8 {
            for x in (0..8).step_by(2) {
                let at = 0x80_0000 | 5 << 17 | y << 9 | x << 1;
                bus.write_32(BASE + at as usize, texel << 16 | texel);
            }
        }
        triangle(bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    };
    elsewhere(&mut bus, 0xFFFF);
    assert_eq!(decoded_and_drawn(&mut bus), (vec![], id));
    // The second place changes: the first one's texture stays.
    elsewhere(&mut bus, 0);
    let (decoded, black) = decoded_and_drawn(&mut bus);
    assert_eq!(decoded, [(black, BLACK)]);
    assert_ne!(black, id);
    w(&mut bus, TEX_BASE_ADDR, 0);
    triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
    assert_eq!(decoded_and_drawn(&mut bus), (vec![], id));
}

#[test]
fn texture_sampling_changes_reach_both_opengl_texture_units() {
    use rust_dos::voodoo::TextureSampling;
    use rust_dos::voodoo::mirror::Command;
    let mut bus = bus(Board::Max);
    init(&mut bus);
    bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut bus);
    textured_square(&mut bus, 10, true, |x, y| if (x + y) % 2 == 0 { 0xFFFF } else { 0 });
    take_mirror(&mut bus);
    let guest_mode = bus.voodoo.as_ref().unwrap().reg[0x100 + TEXTURE_MODE as usize / 4];
    for sampling in [TextureSampling::Default, TextureSampling::Unfiltered, TextureSampling::Default] {
        bus.set_voodoo_texture_sampling(sampling);
        triangle(&mut bus, [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]);
        let frame = take_mirror(&mut bus);
        assert!(!frame.commands.iter().any(|c| matches!(c, Command::Texture(_))), "reuse decoded textures");
        let draw = frame.commands.iter().find_map(|c| if let Command::Draw(d) = c { Some(d) } else { None }).unwrap();
        let unfiltered = sampling == TextureSampling::Unfiltered;
        for unit in &draw.state.tmu {
            let unit = unit.expect("both TMUs are active");
            assert_eq!(unit.mode, guest_mode & if unfiltered { !6 } else { !0 });
            assert_eq!(unit.unfiltered, unfiltered, "OpenGL must distinguish forced point sampling");
        }
        assert_eq!(bus.voodoo.as_ref().unwrap().reg[0x100 + TEXTURE_MODE as usize / 4], guest_mode);
    }
}

#[test]
fn a_loaded_state_gives_the_opengl_renderer_the_buffers_again() {
    use rust_dos::voodoo::mirror::Command;
    let mut bus = bus(Board::Standard);
    init(&mut bus);
    w(&mut bus, COLOR1, 0x0000_FF00);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
    cpu.bus = bus;
    let state = rust_dos::savestate::machine::save(&cpu);
    cpu.bus.voodoo.as_mut().unwrap().set_mirror(true);
    take_mirror(&mut cpu.bus);
    w(&mut cpu.bus, COLOR1, 0);
    w(&mut cpu.bus, FASTFILL_CMD, 0);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    let frame = take_mirror(&mut cpu.bus);
    let [Command::Resync(snapshot)] = &frame.commands[..] else { panic!("{:?}", frame.commands) };
    assert_eq!(snapshot.color[0][3 * 640 + 3], 0x07E0);
}

// --- Held-back drawing while the OpenGL renderer draws ---

/// A card that records for the OpenGL renderer with `workers` threads,
/// its software picture not wanted: what it draws is held back.
fn gl_bus(board: Board, workers: usize) -> Bus {
    let mut bus = bus(board);
    let mut v = rust_dos::voodoo::Voodoo::with_workers(board, workers);
    v.set_mirror(true);
    v.set_software_picture(false);
    bus.voodoo = Some(v);
    init(&mut bus);
    bus
}

fn status_of(bus: &Bus) -> serde_json::Value {
    bus.voodoo.as_ref().unwrap().describe(rust_dos::voodoo::Now::default())
}

/// Frames of a clear and triangles, drawing into the back buffer.
fn frames(bus: &mut Bus, count: u32) {
    for frame in 0..count {
        w(bus, ZA_COLOR, 0xFFFF);
        w(bus, COLOR1, 0x0010_2030 + frame);
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | DRAW_BACK);
        w(bus, FASTFILL_CMD, 0);
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | DEPTH_TEST | 3 << 5 | CLIPPING | DRAW_BACK);
        for i in 0..50u32 {
            flat(bus, (i * 5 + frame) % 256, i * 3, 200, 255);
            w(bus, START_Z, ((i * 331 + frame * 7) % 0xFFFF) << 12);
            let (x, y) = (((i * 37 + frame * 11) % 560) as f32, ((i * 23) % 400) as f32);
            triangle(bus, [(x, y), (x + 70.0, y + 9.0), (x + 12.0, y + 60.0)]);
        }
        w(bus, SWAPBUFFER_CMD, 0);
    }
}

#[test]
fn frames_nothing_reads_are_not_drawn() {
    let mut gl = gl_bus(Board::Max, 2);
    let mut sw = bus(Board::Max);
    init(&mut sw);
    frames(&mut gl, 10);
    frames(&mut sw, 10);
    let status = status_of(&gl);
    assert!(status["pruned_jobs"].as_u64().unwrap() > 300, "{}", status);
    assert!(gl.voodoo.as_ref().unwrap().frame_buffer().to_bytes() == sw.voodoo.as_ref().unwrap().frame_buffer().to_bytes());
}

#[test]
fn counters_stay_exact_once_read() {
    let mut gl = gl_bus(Board::Standard, 2);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    for bus in [&mut gl, &mut sw] {
        frames(bus, 2);
        // Reading them stops the dropping; resetting starts the count.
        r(bus, FBI_PIXELS_OUT);
        w(bus, NOP_CMD, 1);
        frames(bus, 3);
    }
    assert_eq!(r(&gl, FBI_PIXELS_OUT), r(&sw, FBI_PIXELS_OUT));
    assert_eq!(status_of(&gl)["counters_read"], true);
}

#[test]
fn texture_writes_wait_for_held_back_triangles() {
    let mut gl = gl_bus(Board::Standard, 2);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    for bus in [&mut gl, &mut sw] {
        textured_square(bus, 10, false, |_, _| 0xF800);
        // The square's texture changes after it: it keeps the red.
        bus.write_32(BASE + 0x80_0000 + (5 << 17), 0x07E0_07E0);
        w(bus, FBZ_MODE, RGB_WRITE);
        triangle(bus, [(20.0, 0.0), (28.0, 0.0), (20.0, 8.0)]);
    }
    assert_eq!(pixel(&gl, 0, 0, 0), 0xF800);
    assert_eq!(pixel(&gl, 0, 20, 0), 0x07E0);
    assert!(gl.voodoo.as_ref().unwrap().frame_buffer().to_bytes() == sw.voodoo.as_ref().unwrap().frame_buffer().to_bytes());
}

#[test]
fn a_triangle_after_a_texture_write_reads_the_new_texels() {
    // The write goes into a copy of the texture memory, as the square
    // held back reads the old one. The next triangle, with no register
    // written between, reads the copy.
    let mut gl = gl_bus(Board::Standard, 2);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    for bus in [&mut gl, &mut sw] {
        textured_square(bus, 10, false, |_, _| 0xF800);
        bus.write_32(BASE + 0x80_0000 + (5 << 17), 0x07E0_07E0);
        triangle(bus, [(20.0, 0.0), (28.0, 0.0), (20.0, 8.0)]);
    }
    assert_eq!(pixel(&gl, 0, 0, 0), 0xF800);
    assert_eq!(pixel(&gl, 0, 20, 0), 0x07E0);
    let memory = |bus: &Bus| bus.voodoo.as_ref().unwrap().frame_buffer().to_bytes();
    assert!(memory(&gl) == memory(&sw));
}

#[test]
fn the_picture_comes_back_when_wanted() {
    let mut bus = gl_bus(Board::Standard, 2);
    frames(&mut bus, 1);
    w(&mut bus, COLOR1, 0x0000_FF00);
    w(&mut bus, FBZ_MODE, RGB_WRITE);
    w(&mut bus, FASTFILL_CMD, 0);
    let v = bus.voodoo.as_mut().unwrap();
    v.prepare_display();
    assert!(!v.picture_wanted());
    assert!(status_of(&bus)["held_jobs"].as_u64().unwrap() > 0, "nothing drew the fill");
    let v = bus.voodoo.as_mut().unwrap();
    v.set_software_picture(true);
    assert!(v.prepare_display(), "the picture changed");
    let mut rgb = vec![0u8; 640 * 480 * 4];
    v.render(&mut rgb, 640);
    assert_eq!(&rgb[..3], &[0, 255, 0]);
    assert_eq!(status_of(&bus)["held_jobs"], 0);
}

#[test]
fn a_state_saved_while_held_back_has_everything() {
    let mut gl = gl_bus(Board::Standard, 2);
    frames(&mut gl, 3);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    frames(&mut sw, 3);
    let save = |bus: Bus| {
        let mut cpu = rust_dos::cpu::Cpu::new(PathBuf::from("."));
        cpu.bus = bus;
        let state = rust_dos::savestate::machine::save(&cpu);
        let mut other = rust_dos::cpu::Cpu::new(PathBuf::from("."));
        other.bus.configure_voodoo(Some(Board::Standard));
        rust_dos::savestate::machine::load(&mut other, &state).unwrap();
        other.bus.voodoo.as_ref().unwrap().frame_buffer().to_bytes()
    };
    assert!(save(gl) == save(sw));
}

#[test]
fn a_depth_test_keeps_the_depths_it_reads() {
    let mut gl = gl_bus(Board::Standard, 2);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    for bus in [&mut gl, &mut sw] {
        w(bus, ZA_COLOR, 0xFFFF);
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
        w(bus, FASTFILL_CMD, 0);
        // Near depths, drawn into the front buffer...
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
        flat(bus, 255, 0, 0, 0);
        w(bus, START_Z, 0x100 << 12);
        triangle(bus, [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        // ...hide what the back buffer's triangle draws behind them...
        w(bus, FBZ_MODE, RGB_WRITE | DEPTH_TEST | 1 << 5 | DRAW_BACK);
        flat(bus, 0, 255, 0, 0);
        w(bus, START_Z, 0x8000 << 12);
        triangle(bus, [(0.0, 0.0), (200.0, 0.0), (0.0, 200.0)]);
        // ...though the front buffer and the depths are cleared after.
        w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE);
        w(bus, FASTFILL_CMD, 0);
    }
    assert_eq!(pixel(&gl, 1, 150, 10), 0x07E0);
    assert_eq!(pixel(&gl, 1, 10, 10), 0, "behind the depths");
    assert!(gl.voodoo.as_ref().unwrap().frame_buffer().to_bytes() == sw.voodoo.as_ref().unwrap().frame_buffer().to_bytes());
}

/// Random drawing, frame buffer writes and reads, texture writes, layout
/// changes and swaps on a card that holds its drawing back and one that
/// draws at once: every read and the memory at the end agree.
#[test]
fn held_back_drawing_leaves_the_memory_as_drawing_at_once() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut rand = move |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as u32
    };
    let mut gl = gl_bus(Board::Max, 2);
    let mut sw = bus(Board::Max);
    sw.voodoo = Some(rust_dos::voodoo::Voodoo::with_workers(Board::Max, 0));
    init(&mut sw);
    for bus in [&mut gl, &mut sw] {
        cfg_write(bus, 0, 0x40, 1);
        w(bus, FBI_INIT3, 479 << 22);
        cfg_write(bus, 0, 0x40, 0);
        textured_square(bus, 10, true, |x, y| ((x * 7 + y * 3) << 11) | (x * 3));
    }
    for step in 0..6000 {
        let op = rand(100);
        let (a, b, c, d) = (rand(700), rand(520), rand(0x1_0000), rand(0x1_0000));
        let fbz_bits = rand(1 << 8);
        let mut read = None;
        for bus in [&mut gl, &mut sw] {
            match op {
                // Clears: whole, a viewport, or depth only.
                0..=7 => {
                    let (lr, ly) = if op < 4 { (640, 480) } else { ((a / 2) << 16 | (a / 2 + 200).min(640), (b / 2) << 16 | (b / 2 + 150).min(480)) };
                    w(bus, CLIP_LEFT_RIGHT, lr);
                    w(bus, CLIP_LOW_Y_HIGH_Y, ly);
                    w(bus, COLOR1, c);
                    w(bus, ZA_COLOR, d);
                    let masks = if op >= 6 { AUX_WRITE } else { RGB_WRITE | AUX_WRITE };
                    w(bus, FBZ_MODE, masks | (fbz_bits & 1) << 14 | (fbz_bits >> 1 & 1) << 17);
                    w(bus, FASTFILL_CMD, 0);
                    w(bus, CLIP_LEFT_RIGHT, 640);
                    w(bus, CLIP_LOW_Y_HIGH_Y, 480);
                }
                // Triangles, in every combination of the bits that decide
                // what they read and write.
                8..=84 => {
                    let mut fbz = RGB_WRITE;
                    if fbz_bits & 1 != 0 { fbz |= AUX_WRITE; }
                    if fbz_bits & 2 != 0 { fbz |= DEPTH_TEST | (fbz_bits >> 5 & 7) << 5; }
                    if fbz_bits & 4 != 0 { fbz |= CLIPPING; }
                    if fbz_bits & 8 != 0 { fbz |= Y_ORIGIN; }
                    if fbz_bits & 16 != 0 { fbz |= 1 << 18; }
                    if fbz_bits & 32 != 0 { fbz |= DRAW_BACK; }
                    if fbz_bits & 64 == 0 && fbz_bits & 128 != 0 { fbz &= !RGB_WRITE; }
                    w(bus, FBZ_MODE, fbz | 1 << 8);
                    w(bus, ALPHA_MODE, if fbz_bits & 64 != 0 { 1 << 4 | 1 << 8 | 5 << 12 } else { 0 });
                    w(bus, FBZ_COLOR_PATH, if c & 1 != 0 { 1 | 1 << 27 } else { 0 });
                    flat(bus, c & 0xFF, c >> 8, d & 0xFF, d >> 8);
                    w(bus, START_Z, d << 12);
                    let (x, y) = (a as f32 - 30.0, b as f32 - 20.0);
                    let size = if c & 2 != 0 { 400.0 } else { 40.0 };
                    triangle(bus, [(x, y), (x + size, y + (c % 17) as f32), (x + (d % 13) as f32, y + size * 0.7)]);
                }
                // Frame buffer writes: 16-bit colours, depth and colour,
                // two depths, and through the pixel pipeline.
                85..=92 => {
                    let format = [0, 12, 15][(c % 3) as usize];
                    w(bus, LFB_MODE, format | (d & 1) << 4 | (d >> 1 & 1) << 13 | if op == 92 { 1 << 8 } else { 0 });
                    w(bus, FBZ_MODE, RGB_WRITE | AUX_WRITE | (fbz_bits & 1) << 18);
                    for k in 0..(c % 40) {
                        let at = if format == 12 { (b % 480) * 4096 + ((a + k) % 700) * 4 } else { (b % 480) * 2048 + ((a + 2 * k) % 700) * 2 };
                        bus.write_32(BASE + 0x40_0000 + at as usize, c.wrapping_mul(k + 1) ^ d << 16);
                    }
                }
                // Reads of the front, back and depth buffers.
                93..=94 => {
                    w(bus, LFB_MODE, (c % 3) << 6 | (d & 1) << 13);
                    let value = bus.read_32(BASE + 0x40_0000 + ((b % 480) * 2048 + (a % 640) * 2) as usize);
                    match read {
                        None => read = Some(value),
                        Some(first) => assert_eq!(value, first, "read at step {}", step),
                    }
                }
                // Texture writes.
                95 => bus.write_32(BASE + 0x80_0000 + (5 << 17) + ((c % 64) << 2) as usize, d << 16 | c),
                // A layout change: other buffer sizes.
                96 => {
                    cfg_write(bus, 0, 0x40, 1);
                    w(bus, FBI_INIT2, [150, 160, 100][(c % 3) as usize] << 11);
                    cfg_write(bus, 0, 0x40, 0);
                }
                _ => w(bus, SWAPBUFFER_CMD, 0),
            }
        }
        if step % 97 == 0 {
            take_mirror(&mut gl);
        }
    }
    let status = status_of(&gl);
    assert!(status["pruned_jobs"].as_u64().unwrap() > 0, "{}", status);
    assert!(
        gl.voodoo.as_ref().unwrap().frame_buffer().to_bytes() == sw.voodoo.as_ref().unwrap().frame_buffer().to_bytes(),
        "{}",
        status
    );
}

/// Pixels written into a buffer while drawing is held back go after that
/// drawing without drawing it first, and the memory ends up as when they
/// are written in order.
#[test]
fn pixels_written_into_a_buffer_wait_behind_the_drawing() {
    let mut gl = gl_bus(Board::Standard, 2);
    let mut sw = bus(Board::Standard);
    init(&mut sw);
    let back = 150 * 0x1000;
    let pixels: Vec<(u32, u16)> = (0..400u32)
        .map(|i| {
            let at = back + ((i * 7 % 480) * 640 + i * 13 % 640) * 2;
            (at, (i.wrapping_mul(2654435761) >> 16) as u16)
        })
        .collect();
    for bus in [&mut gl, &mut sw] {
        frames(bus, 3);
    }
    take_mirror(&mut gl);
    let before = status_of(&gl)["catch_ups"].clone();
    assert!(gl.voodoo.as_mut().unwrap().write_buffer_pixels(&pixels));
    assert_eq!(status_of(&gl)["catch_ups"], before, "drawn first");
    let fb = sw.voodoo.as_ref().unwrap().frame_buffer();
    for &(at, value) in &pixels {
        fb.set(at as usize / 2, value);
    }
    for bus in [&mut gl, &mut sw] {
        frames(bus, 2);
    }
    let picture = |bus: &Bus| bus.voodoo.as_ref().unwrap().frame_buffer().to_bytes();
    assert!(picture(&gl) == picture(&sw));
}

/// Frame buffer write speed, with and without the OpenGL renderer's
/// recording: `cargo test --release --test video
/// voodoo_tests::benchmark_lfb -- --ignored --nocapture`.
#[test]
#[ignore]
fn benchmark_lfb_writes() {
    for mirror in [false, true] {
        let mut bus = bus(Board::Standard);
        init(&mut bus);
        bus.voodoo.as_mut().unwrap().set_mirror(mirror);
        w(&mut bus, LFB_MODE, 1 << 4);
        let start = std::time::Instant::now();
        let frames = 60u32;
        let mut commands = 0;
        for frame in 0..frames {
            for y in 0..480u32 {
                for x in (0..640u32).step_by(2) {
                    bus.write_32(BASE + 0x40_0000 + (y * 2048 + x * 2) as usize, frame.wrapping_mul(0x0021_0021) ^ y);
                }
            }
            w(&mut bus, SWAPBUFFER_CMD, 0);
            if mirror {
                commands += take_mirror(&mut bus).commands.len();
            }
        }
        let per_frame = start.elapsed() / frames;
        println!("mirror {}: {:?} a frame, {} commands a frame", mirror, per_frame, commands as u32 / frames);
    }
}

// --- 2D operations on the GPU ---

/// The pixel of `bpp` bytes at byte `at` of `mem`, little-endian.
#[cfg(feature = "gl")]
fn pixel_in(mem: &[u8], at: usize, bpp: usize) -> u32 {
    mem[at..at + bpp].iter().rev().fold(0, |v, &b| v << 8 | b as u32)
}

/// `blit` done in `mem` as `mirror::Blit` says, one pixel after another.
#[cfg(feature = "gl")]
fn blit_in_software(mem: &mut [u8], blit: &rust_dos::voodoo::mirror::Blit) {
    use rust_dos::voodoo::mirror::{BlitSource, Convert, Key};
    let before = mem.to_vec();
    let keyed = |v: u32, k: &Key| {
        if k.masks == [0; 3] {
            return (k.low..=k.high).contains(&v);
        }
        k.masks.iter().all(|&m| m == 0 || (k.low & m..=k.high & m).contains(&(v & m)))
    };
    let d = blit.dst;
    let [left, top, right, bottom] = blit.area;
    for r in &blit.rects {
        for y in r[1]..r[3] {
            for x in r[0]..r[2] {
                let mut value = match &blit.src {
                    BlitSource::Fill(v) => *v,
                    BlitSource::Memory { plane, rect } => {
                        let (mut u, mut v) = (x - left, y - top);
                        if blit.mirror[0] {
                            u = right - left - 1 - u;
                        }
                        if blit.mirror[1] {
                            v = bottom - top - 1 - v;
                        }
                        let sx = rect[0] + u * (rect[2] - rect[0]) / (right - left);
                        let sy = rect[1] + v * (rect[3] - rect[1]) / (bottom - top);
                        let at = plane.at(sx as u32, sy as u32);
                        pixel_in(&before, at as usize, plane.bpp as usize)
                    }
                    BlitSource::Buffer { .. } => unreachable!(),
                };
                if blit.src_key.is_some_and(|k| keyed(value, &k)) {
                    continue;
                }
                value = match blit.convert {
                    Convert::None => value,
                    Convert::Widen => {
                        let (r, g, b) = ((value >> 11) & 31, (value >> 5) & 63, value & 31);
                        (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
                    }
                    Convert::Narrow => {
                        (value >> 19 & 31) << 11 | (value >> 10 & 63) << 5 | (value >> 3 & 31)
                    }
                    Convert::ClearTop => value & 0xFF_FFFF,
                    Convert::WidenChanged => {
                        let narrow =
                            |v: u32| (v >> 19 & 31) << 11 | (v >> 10 & 63) << 5 | (v >> 3 & 31);
                        let card = narrow(value);
                        let at = d.at(x as u32, y as u32) as usize;
                        let old = pixel_in(&before, at, d.bpp as usize);
                        if narrow(old) == card {
                            continue;
                        }
                        let (r, g, b) = ((card >> 11) & 31, (card >> 5) & 63, card & 31);
                        let (r, g, b) = (r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2);
                        old & 0xFF00_0000 | r << 16 | g << 8 | b
                    }
                };
                let at = d.at(x as u32, y as u32) as usize;
                let bpp = d.bpp as usize;
                if blit.dst_key.is_some_and(|k| !keyed(pixel_in(&before, at, bpp), &k)) {
                    continue;
                }
                mem[at..at + bpp].copy_from_slice(&value.to_le_bytes()[..bpp]);
            }
        }
    }
}

/// The OpenGL renderer's 2D operations in its copy of a Voodoo3's
/// memory (`voodoo::gpu`) leave the memory as the same operations done
/// pixel by pixel do, once it is read back: copies, stretches, mirrors,
/// colour keys, fills and conversions between 16 and 24 or 32 bits, in
/// linear and tiled planes. Needs OpenGL 3.2:
/// `cargo test --test video voodoo_tests::gpu_blits -- --ignored`.
#[cfg(feature = "gl")]
#[test]
#[ignore]
fn gpu_blits_leave_the_memory_as_software_does() {
    gpu_blits_within(rust_dos::voodoo::gl::Limits::default());
}

/// The same with textures of at most 256 texels, as a driver with a
/// small limit has them: the memory is 256 layers of 64 KB, and the
/// operations cross from one into the next.
#[cfg(feature = "gl")]
#[test]
#[ignore]
fn gpu_blits_in_small_textures_leave_the_memory_as_software_does() {
    gpu_blits_within(rust_dos::voodoo::gl::Limits {
        max_texture_size: Some(256),
        ..Default::default()
    });
}

/// Direct3D's load of a 16-bit shadow from its 32-bit surface on the
/// GPU (`Voodoo::gpu_load_buffer`, `gl/load.frag`): the OpenGL
/// renderer's picture of the colour buffer, at twice the card's size,
/// gets the surface's pixels cut to 5-6-5, which a read back of the
/// buffer gives, row 0 at the top. Then a fill with a clip draws into
/// part of the buffer, and the store (`Voodoo::gpu_store_buffer`) puts
/// it back: the filled pixels change, and the others keep all their
/// bits, though the fill left OpenGL's scissor on before the store
/// copied the surface's rows. Needs OpenGL 3.2:
/// `cargo test --test video voodoo_tests::a_gpu_load -- --ignored`.
#[cfg(feature = "gl")]
#[test]
#[ignore]
fn a_gpu_load_and_store_leave_the_memory_as_software_does() {
    use rust_dos::voodoo::gl::{Limits, SharedGl, VoodooGl};
    use rust_dos::voodoo::mirror::Plane;
    use std::cell::RefCell;
    use std::rc::Rc;
    const D3: usize = BASE + 0x20_0000;
    const BUFFER: u32 = 0x10_0000;
    const SURFACE: u32 = 0x60_0000;

    let (_sdl, _window, _context, gl, glsl) = gl_context("gpu load");
    let renderer = VoodooGl::with_limits(&gl, glsl, 2, 1, 1, Limits::default()).unwrap();
    assert!(renderer.gpu_2d_problem().is_none());
    let (gl, renderer) = (Rc::new(gl), Rc::new(RefCell::new(Some(renderer))));
    let mut bus = bus(Board::Voodoo3);
    let card = bus.voodoo.as_mut().unwrap();
    card.set_mirror(true);
    card.set_software_picture(false);
    let link = SharedGl {
        gl: gl.clone(),
        renderer: renderer.clone(),
    };
    card.set_gpu_link(Some(Box::new(link)));
    card.set_gpu_reads(true);
    // A linear colour buffer of 640 by 64, filled by the 3D engine, so
    // that the renderer draws it.
    for (reg, value) in [
        (0x1EC, BUFFER),
        (0x1F0, 1280),
        (CLIP_LEFT_RIGHT, 640),
        (CLIP_LOW_Y_HIGH_Y, 64),
        (COLOR1, 0x0012_3456),
        (FBZ_MODE, RGB_WRITE),
        (FASTFILL_CMD, 0),
    ] {
        bus.write_32(D3 + reg as usize, value);
    }
    let pixel = |x: u32, y: u32| (x * 0x01_0305 + y * 0x07_0B0D) | 0xFF00_0000;
    let rows: Vec<u8> = (0..64)
        .flat_map(|y| (0..640).flat_map(move |x| pixel(x, y).to_le_bytes()))
        .collect();
    let card = bus.voodoo.as_mut().unwrap();
    card.banshee_memory_write(SURFACE, &rows);
    let plane = Plane {
        start: SURFACE,
        stride: 2560,
        bpp: 4,
        tiled: false,
    };
    assert!(card.gpu_load_buffer(plane, BUFFER, 640, 64));
    let mut got = vec![0u8; 1280 * 64];
    card.banshee_memory_read(BUFFER, &mut got);
    for y in 0..64 {
        for x in 0..640 {
            let p = pixel(x, y);
            let want = (p >> 19 & 31) << 11 | (p >> 10 & 63) << 5 | (p >> 3 & 31);
            let at = (y * 1280 + x * 2) as usize;
            let value = u16::from_le_bytes([got[at], got[at + 1]]);
            assert_eq!(u32::from(value), want, "pixel {x}, {y}");
        }
    }

    let narrow = |p: u32| (p >> 19 & 31) << 11 | (p >> 10 & 63) << 5 | (p >> 3 & 31);
    let widen = |c: u32| {
        let (r, g, b) = (c >> 11 & 31, c >> 5 & 63, c & 31);
        (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
    };
    const COLOR: u32 = 0x00AB_CDEF;
    let (left, right, top, bottom) = (100, 200, 10, 30);
    for (reg, value) in [
        (CLIP_LEFT_RIGHT, left << 16 | right),
        (CLIP_LOW_Y_HIGH_Y, top << 16 | bottom),
        (COLOR1, COLOR),
        (FASTFILL_CMD, 0),
    ] {
        bus.write_32(D3 + reg as usize, value);
    }
    let card = bus.voodoo.as_mut().unwrap();
    assert!(card.gpu_store_buffer(plane, BUFFER, 640, 64));
    let mut got = vec![0u8; 2560 * 64];
    card.banshee_memory_read(SURFACE, &mut got);
    for y in 0..64 {
        for x in 0..640 {
            let p = pixel(x, y);
            let filled = (left..right).contains(&x) && (top..bottom).contains(&y);
            let card = narrow(COLOR);
            let want = if filled && narrow(p) != card {
                p & 0xFF00_0000 | widen(card)
            } else {
                p
            };
            let at = (y * 2560 + x * 4) as usize;
            let value = u32::from_le_bytes(got[at..at + 4].try_into().unwrap());
            assert_eq!(value, want, "surface pixel {x}, {y}");
        }
    }
    let status = card.describe(rust_dos::voodoo::Now::default());
    assert!(status["gpu_read_backs"].as_u64().unwrap() > 0, "{status}");
    assert_eq!(status["gpu_2d"]["blits"], 1, "{status}");
    card.set_mirror(false);
    if let Some(r) = renderer.borrow_mut().take() {
        r.destroy(&gl);
    }
}

/// Without the program of the 2D operations (it didn't compile), the
/// card does them in software, and the renderer still has its memory.
#[cfg(feature = "gl")]
#[test]
#[ignore]
fn without_the_blit_program_blits_stay_on_the_cpu() {
    use rust_dos::voodoo::gl::{Limits, SharedGl, VoodooGl};
    use rust_dos::voodoo::mirror::{Blit, BlitSource, Convert, Plane};
    use std::cell::RefCell;
    use std::rc::Rc;

    let (_sdl, _window, _context, gl, glsl) = gl_context("no blit program");
    let limits = Limits {
        no_blit: true,
        ..Default::default()
    };
    let renderer = VoodooGl::with_limits(&gl, glsl, 1, 1, 1, limits).unwrap();
    assert!(renderer.banshee_problem().is_none());
    assert!(renderer.gpu_2d_problem().is_some());
    let (gl, renderer) = (Rc::new(gl), Rc::new(RefCell::new(Some(renderer))));
    let mut bus = bus(Board::Voodoo3);
    let card = bus.voodoo.as_mut().unwrap();
    card.set_mirror(true);
    card.set_software_picture(false);
    let link = SharedGl {
        gl: gl.clone(),
        renderer: renderer.clone(),
    };
    card.set_gpu_link(Some(Box::new(link)));
    assert!(card.gpu_linked());
    assert!(!card.gpu_ready());
    let plane = Plane {
        start: 0x8_0000,
        stride: 1280,
        bpp: 2,
        tiled: false,
    };
    let fill = Blit {
        dst: plane,
        area: [0, 0, 64, 32],
        rects: vec![[0, 0, 64, 32]],
        src: BlitSource::Fill(0x1234),
        convert: Convert::None,
        mirror: [false; 2],
        src_key: None,
        dst_key: None,
    };
    assert!(!card.gpu_blit(fill));
    card.set_mirror(false);
    if let Some(r) = renderer.borrow_mut().take() {
        r.destroy(&gl);
    }
}

/// A hidden window with an OpenGL 3.2 core context, current, and the
/// GLSL that goes with it.
#[cfg(feature = "gl")]
fn gl_context(
    title: &str,
) -> (
    sdl3::Sdl,
    sdl3::video::Window,
    sdl3::video::GLContext,
    glow::Context,
    rust_dos::video::shader::Glsl,
) {
    let sdl = sdl3::init().unwrap();
    let video = sdl.video().unwrap();
    let attr = video.gl_attr();
    attr.set_context_profile(sdl3::video::GLProfile::Core);
    attr.set_context_version(3, 2);
    let window = video.window(title, 64, 64).opengl().hidden().build().unwrap();
    let context = window.gl_create_context().unwrap();
    // SAFETY: the context just made is current.
    let gl = unsafe {
        glow::Context::from_loader_function(|name| {
            video.gl_get_proc_address(name).map_or(std::ptr::null(), |f| f as *const _)
        })
    };
    let v = glow::HasContext::version(&gl);
    let glsl = rust_dos::video::shader::Glsl::for_gl(v.major, v.minor, v.is_embedded).unwrap();
    (sdl, window, context, gl, glsl)
}

#[cfg(feature = "gl")]
fn gpu_blits_within(limits: rust_dos::voodoo::gl::Limits) {
    use rust_dos::voodoo::gl::{SharedGl, VoodooGl};
    use rust_dos::voodoo::mirror::{Blit, BlitSource, Convert, Key, Plane};
    use std::cell::RefCell;
    use std::rc::Rc;

    let (_sdl, _window, _context, gl, glsl) = gl_context("gpu blits");
    let renderer = VoodooGl::with_limits(&gl, glsl, 1, 1, 1, limits).unwrap();
    assert!(renderer.gpu_2d_problem().is_none());
    let (gl, renderer) = (Rc::new(gl), Rc::new(RefCell::new(Some(renderer))));

    let mut bus = bus(Board::Voodoo3);
    let card = bus.voodoo.as_mut().unwrap();
    card.set_mirror(true);
    card.set_software_picture(false);
    let link = SharedGl {
        gl: gl.clone(),
        renderer: renderer.clone(),
    };
    card.set_gpu_link(Some(Box::new(link)));
    // A few byte values over and over, so that the keys match some
    // pixels.
    let size = 0x20_0000;
    let bytes = [0x00, 0x1F, 0xF8, 0x07, 0xE0, 0x55, 0xAA, 0xFF];
    let mut mem: Vec<u8> = (0..size as u32)
        .map(|i| bytes[(i.wrapping_mul(2654435761) >> 29) as usize])
        .collect();
    card.banshee_memory_write(0, &mem);

    let p16 = |start, stride| Plane {
        start,
        stride,
        bpp: 2,
        tiled: false,
    };
    let p32 = Plane {
        start: 0x10_0000,
        stride: 2560,
        bpp: 4,
        tiled: false,
    };
    // Tiled: 5 tiles across, so 320 pixels of 16 bits or 160 of 32.
    let tiled = |start, bpp| Plane {
        start,
        stride: 5 * 4096,
        bpp,
        tiled: true,
    };
    let plain = Blit {
        dst: p16(0x8_0000, 1280),
        area: [10, 10, 74, 42],
        rects: vec![[10, 10, 74, 42]],
        src: BlitSource::Memory {
            plane: p16(0x1_0000, 256),
            rect: [0, 0, 64, 32],
        },
        convert: Convert::None,
        mirror: [false; 2],
        src_key: None,
        dst_key: None,
    };
    let at = |area: [i32; 4]| Blit {
        area,
        rects: vec![area],
        ..plain.clone()
    };
    let blits = [
        plain.clone(),
        // Stretched and mirrored both ways, drawn where two rectangles
        // are.
        Blit {
            rects: vec![[100, 50, 160, 90], [120, 90, 200, 130]],
            src: BlitSource::Memory {
                plane: p16(0x1_0000, 256),
                rect: [3, 5, 40, 30],
            },
            mirror: [true, true],
            ..at([100, 50, 200, 130])
        },
        // Into itself, overlapping: the source as it was before.
        Blit {
            src: BlitSource::Memory {
                plane: p16(0x8_0000, 1280),
                rect: [10, 10, 74, 42],
            },
            ..at([20, 20, 84, 52])
        },
        Blit {
            src_key: Some(Key {
                low: 0x07F8,
                high: 0x07F8,
                masks: [0; 3],
            }),
            ..at([300, 200, 364, 232])
        },
        Blit {
            dst_key: Some(Key {
                low: 0x0000,
                high: 0x1FFF,
                masks: [0xF800, 0x07E0, 0x001F],
            }),
            ..at([400, 200, 464, 232])
        },
        Blit {
            dst: p32,
            src: BlitSource::Fill(0x0012_3456),
            ..at([5, 5, 300, 100])
        },
        Blit {
            dst: p32,
            convert: Convert::Widen,
            ..at([0, 120, 128, 184])
        },
        Blit {
            dst: Plane {
                start: 0x18_0000,
                stride: 1920,
                bpp: 3,
                tiled: false,
            },
            convert: Convert::Widen,
            ..plain.clone()
        },
        Blit {
            src: BlitSource::Memory {
                plane: p32,
                rect: [0, 120, 80, 200],
            },
            convert: Convert::Narrow,
            ..at([500, 300, 540, 340])
        },
        Blit {
            dst: Plane {
                start: 0x14_0000,
                stride: 2560,
                bpp: 4,
                tiled: false,
            },
            src: BlitSource::Memory {
                plane: p32,
                rect: [300, 0, 364, 32],
            },
            convert: Convert::ClearTop,
            ..plain.clone()
        },
        // A Direct3D shadow's store: a surface that holds the source's
        // pixels keeps them all, with the bits below the 5-6-5 ones and
        // the top byte; one that holds others gets the source's 5-6-5
        // widened where it differs, and keeps its top byte.
        Blit {
            dst: Plane {
                start: 0x16_0000,
                stride: 2560,
                bpp: 4,
                tiled: false,
            },
            src: BlitSource::Memory {
                plane: p32,
                rect: [0, 0, 64, 32],
            },
            ..at([0, 0, 64, 32])
        },
        Blit {
            dst: Plane {
                start: 0x16_0000,
                stride: 2560,
                bpp: 4,
                tiled: false,
            },
            src: BlitSource::Memory {
                plane: p32,
                rect: [0, 0, 64, 32],
            },
            convert: Convert::WidenChanged,
            ..at([0, 0, 64, 32])
        },
        Blit {
            dst: Plane {
                start: 0x16_0000,
                stride: 2560,
                bpp: 4,
                tiled: false,
            },
            src: BlitSource::Memory {
                plane: p32,
                rect: [0, 32, 64, 64],
            },
            convert: Convert::WidenChanged,
            ..at([64, 0, 128, 32])
        },
        Blit {
            dst: Plane {
                start: 0x1C_0000,
                stride: 640,
                bpp: 1,
                tiled: false,
            },
            src: BlitSource::Memory {
                plane: Plane {
                    start: 0x2_0000,
                    stride: 640,
                    bpp: 1,
                    tiled: false,
                },
                rect: [0, 0, 64, 32],
            },
            src_key: Some(Key {
                low: 0x55,
                high: 0xAA,
                masks: [0; 3],
            }),
            ..at([0, 0, 64, 32])
        },
        // Tiled, across the edges of tiles both ways.
        Blit {
            dst: tiled(0x1D_0000, 2),
            src: BlitSource::Fill(0xABCD),
            ..at([30, 20, 250, 50])
        },
        Blit {
            dst: tiled(0x1D_0000, 2),
            ..at([50, 10, 114, 42])
        },
        Blit {
            src: BlitSource::Memory {
                plane: tiled(0x1D_0000, 2),
                rect: [40, 15, 140, 60],
            },
            ..at([500, 60, 600, 105])
        },
        Blit {
            dst: tiled(0x1E_0000, 4),
            src: BlitSource::Memory {
                plane: tiled(0x1E_0000, 4),
                rect: [0, 0, 100, 40],
            },
            ..at([20, 25, 120, 65])
        },
    ];
    for blit in &blits {
        assert!(card.gpu_blit(blit.clone()), "{:?}", blit);
        blit_in_software(&mut mem, blit);
    }
    // A write into a page the GPU drew reads it back first, and a blit
    // after it reads what was written.
    let written = 0x8_0000 + 12 * 1280 + 24;
    card.banshee_memory_write(written, &[1, 2, 3, 4]);
    mem[written as usize..][..4].copy_from_slice(&[1, 2, 3, 4]);
    let after = Blit {
        area: [500, 400, 564, 432],
        rects: vec![[500, 400, 564, 432]],
        ..blits[2].clone()
    };
    assert!(card.gpu_blit(after.clone()));
    blit_in_software(&mut mem, &after);

    let mut got = vec![0; size];
    card.banshee_memory_read(0, &mut got);
    if let Some(i) = (0..size).find(|&i| got[i] != mem[i]) {
        panic!("byte {:06X} is {:02X}, not {:02X}", i, got[i], mem[i]);
    }
    let status = card.describe(rust_dos::voodoo::Now::default());
    assert_eq!(status["gpu_2d"]["blits"], blits.len() as u64 + 1, "{}", status);
    card.set_mirror(false);
    if let Some(r) = renderer.borrow_mut().take() {
        r.destroy(&gl);
    }
}
