//! VGA machines with a full picture and a frame rendered from it, and the
//! sprites games move over them: what `benches/video.rs` times and
//! `benches/icount.rs` counts.

use super::{machine, scratch};
use rust_dos::cpu::Cpu;
use rust_dos::interrupts::int10;
use rust_dos::video::{self, Frame};

/// A machine in video mode `mode`, its 64 KB of each plane filled with
/// noise in all 16 colours (so no two rows are alike, the hardest picture
/// to spare work on), and a frame rendered from it.
pub fn planar_machine(name: &str, mode: u8) -> (Box<Cpu>, Frame) {
    let mut cpu = machine(&scratch(name));
    int10::set_mode(&mut cpu, mode);
    let mut seed = 0x2545_F491u32;
    for plane in 0..4u8 {
        map_mask(&mut cpu, 1 << plane);
        for at in 0..0x10000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            cpu.bus.write_8(0xA0000 + at, seed as u8);
        }
    }
    map_mask(&mut cpu, 0x0F);
    let (fw, fh) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(fw, fh);
    render(&mut cpu, &mut frame);
    (cpu, frame)
}

/// Sequencer Map Mask: the planes the next writes go to.
pub fn map_mask(cpu: &mut Cpu, planes: u8) {
    cpu.bus.io_write(0x3C4, 0x02);
    cpu.bus.io_write(0x3C5, planes);
}

/// One frame of the main loop: draw what changed, and start over.
pub fn render(cpu: &mut Cpu, frame: &mut Frame) {
    if cpu.bus.vga.dirty {
        video::render_screen(frame, &cpu.bus);
        cpu.bus.vga.clear_dirty();
    }
}

/// A 32x32 sprite at byte column `column` and row `top`, a plane at a time
/// in `colour`'s pattern, as a 16-colour game draws its cursor or a unit.
pub fn sprite(cpu: &mut Cpu, column: usize, top: usize, colour: u8) {
    let bytes_per_row = cpu.bus.vga.graphics_size().0 / 8;
    for plane in 0..4u8 {
        map_mask(cpu, 1 << plane);
        let fill = if colour & (1 << plane) != 0 {
            0xFF
        } else {
            0x00
        };
        for y in top..top + 32 {
            for x in column..column + 4 {
                cpu.bus.write_8(0xA0000 + y * bytes_per_row + x, fill);
            }
        }
    }
}

/// A machine in mode 13h, its 64 KB filled with a pattern, and a frame
/// rendered from it.
pub fn mode_13h_machine(name: &str) -> (Box<Cpu>, Frame) {
    let mut cpu = machine(&scratch(name));
    int10::set_mode(&mut cpu, 0x13);
    for at in 0..0x10000 {
        cpu.bus.write_8(0xA0000 + at, (at * 13) as u8);
    }
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    render(&mut cpu, &mut frame);
    (cpu, frame)
}

/// Step `step` of a 32x32 sprite moving over a mode 13h screen, drawn and
/// rendered.
pub fn mode_13h_sprite(cpu: &mut Cpu, frame: &mut Frame, step: usize) {
    let (left, top) = (step % 280, (step * 3) % 160);
    for y in top..top + 32 {
        for x in left..left + 32 {
            cpu.bus.write_8(0xA0000 + y * 320 + x, step as u8);
        }
    }
    render(cpu, frame);
}

/// Step `step` of a 32x32 sprite moving over a planar screen, drawn and
/// rendered.
pub fn planar_sprite_step(cpu: &mut Cpu, frame: &mut Frame, step: usize) {
    let (width, rows) = cpu.bus.vga.graphics_size();
    let (columns, tops) = (width / 8 - 4, rows - 32);
    sprite(
        cpu,
        step % columns,
        (step * 3) % tops,
        (step % 15) as u8 + 1,
    );
    render(cpu, frame);
}

/// A machine in VESA mode 114h (800x600, 16 bits a pixel), as The Sims
/// runs on a ToadForce, its first two pages of video memory the same
/// noise, and a frame rendered from the first.
pub fn vesa_pages_machine(name: &str) -> (Box<Cpu>, Frame) {
    let mut cpu = machine(&scratch(name));
    let mode = rust_dos::video::vbe::find_mode(0x114, false).unwrap();
    rust_dos::interrupts::vbe::enter_mode(&mut cpu.bus, &mode, true, false);
    let page = vesa_page(&cpu);
    let mut seed = 0x2545_F491u32;
    for at in 0..page {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        cpu.bus.vbe.vram[at] = seed as u8;
        cpu.bus.vbe.vram[page + at] = seed as u8;
    }
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    render(&mut cpu, &mut frame);
    (cpu, frame)
}

/// The bytes of a page of the VESA mode set.
fn vesa_page(cpu: &Cpu) -> usize {
    let height = cpu.bus.vbe.mode.map_or(0, |m| m.height as usize);
    cpu.bus.vbe.pitch as usize * height
}

/// Step `step` of a game that page flips at 800x600: a 32x32 sprite drawn
/// into the page out of sight, that page shown (the start address moves,
/// which marks the whole screen), the frame rendered, and the sprite drawn
/// into the other page too, so that the two pages differ only while it
/// moves.
pub fn vesa_flip(cpu: &mut Cpu, frame: &mut Frame, step: usize) {
    let page = vesa_page(cpu);
    let pitch = cpu.bus.vbe.pitch as usize;
    let hidden = if cpu.bus.vbe.latched_start == 0 {
        page
    } else {
        0
    };
    let (left, top) = (step * 7 % 760, step * 3 % 560);
    let sprite = |cpu: &mut Cpu, base: usize| {
        for y in top..top + 32 {
            let at = base + y * pitch + left * 2;
            cpu.bus.vbe.vram[at..at + 64].fill(step as u8);
        }
    };
    sprite(cpu, hidden);
    cpu.bus.vbe.latched_start = hidden as u32;
    cpu.bus.vga.mark_dirty_full();
    render(cpu, frame);
    sprite(cpu, page - hidden);
}
