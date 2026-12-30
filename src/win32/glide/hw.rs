//! The card under Glide: which 3dfx board the machine has, its
//! registers, its texture memory, its linear frame buffer mapped into
//! the process, and its display.
//!
//! A Voodoo Graphics or Voodoo2 is an add-on card beside the display
//! adapter. Glide sets its video timing and the layout of its frame
//! buffer in the fbiInit registers (initEnable in its PCI configuration
//! lets them be written), starts a Voodoo Graphics' video clock, and
//! turns the VGA pass-through off with fbiInit0 bit 0: the card has the
//! monitor until the pass-through is turned back on. Its buffers are
//! where the fbiInit registers put them, and its linear frame buffer,
//! 4 MB from offset 400000h of its window, has rows of 1024 pixels.
//!
//! A Banshee or Voodoo3 is the display adapter. Glide takes the display
//! from the desktop or DirectDraw (`display::take`) in a mode of the
//! size it shows, and the rest of the card's 16 MB as a block of
//! DirectDraw's video memory, so that no surface is put there while
//! Glide has it. The 3D engine's colour buffers and depth buffer are at
//! the top, tiled, and the video processor's overlay shows the front
//! one, which a swap moves to the next one (leftOverlayBuf). Textures
//! take the memory below the buffers, above where the desktop's picture
//! ends. Closing gives the display back (`display::give_back`): the
//! mode of the DirectDraw program that has exclusive mode again, where
//! it is its own and fits, or else the desktop's mode, repainted, or
//! text mode.
//! The linear frame buffer is the tiled aperture of BAR1 from the
//! buffers' start (lfbMemoryConfig), rows of 4096 bytes, as 3dfx's
//! library had it; writes through the pixel pipeline and in other
//! formats go to the 3D engine's linear frame buffer in BAR0, rows of
//! 2048 pixels.

use super::state;
use crate::cpu::Cpu;
use crate::fixed_vec::FixedVec;
use crate::voodoo::banshee::{self as b, render3d};
use crate::voodoo::float_triangle::{FloatTriangle, MAX_WRITES};
use crate::voodoo::regs::*;
use crate::win32::ddraw::display;
use crate::win32::memory::{MEM_MAPPED, PAGE, PAGE_READWRITE, SHARED, SYSTEM, USER, WRITABLE};
use crate::win32::screen;

/// Which chip the board has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Voodoo1,
    Voodoo2,
    /// A Banshee or Voodoo3: the display adapter.
    Banshee,
}

/// The board, as Glide reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub card: Card,
    /// A Voodoo3 (a Banshee with two texture units).
    pub voodoo3: bool,
    /// Its texture units.
    pub tmus: u32,
    /// Bytes of frame buffer memory, and of each texture unit's (on a
    /// Banshee or Voodoo3 the same 16 MB).
    pub fb_bytes: u32,
    pub tmu_bytes: u32,
}

/// The board the machine has, if it has a 3dfx card.
pub fn board(cpu: &Cpu) -> Option<Board> {
    use crate::voodoo::Board as B;
    let v = cpu.bus.voodoo.as_ref()?;
    const MB: u32 = 1 << 20;
    let (card, voodoo3, tmus, fb, tmu) = match v.board {
        B::Standard => (Card::Voodoo1, false, 1, 2 * MB, 2 * MB),
        B::Max => (Card::Voodoo1, false, 2, 4 * MB, 4 * MB),
        B::Voodoo2 => (Card::Voodoo2, false, 2, 4 * MB, 2 * MB),
        B::Voodoo2Max => (Card::Voodoo2, false, 2, 4 * MB, 4 * MB),
        B::Banshee => (Card::Banshee, false, 1, 16 * MB, 16 * MB),
        B::Voodoo3 => (Card::Banshee, true, 2, 16 * MB, 16 * MB),
    };
    Some(Board {
        card,
        voodoo3,
        tmus,
        fb_bytes: fb,
        tmu_bytes: tmu,
    })
}

/// Whether the card is a Banshee or Voodoo3.
pub fn banshee(cpu: &Cpu) -> bool {
    cpu.bus.banshee().is_some()
}

// --- Registers ---

/// The chips a register write goes to (bits 13:10 of its address): all
/// of them, the FBI, or one texture unit.
pub const ALL: u32 = 0;
pub const FBI: u32 = 1;

/// The chip bits of texture unit `tmu`.
pub fn tmu_chip(tmu: u32) -> u32 {
    2 << tmu.min(2)
}

/// The window offset of 3D register `reg` for the chips `chips`.
fn reg_offset(cpu: &Cpu, chips: u32, reg: usize) -> u32 {
    offset_on(banshee(cpu), chips, reg)
}

/// The same on a Banshee or Voodoo3 (`banshee`), or on another card.
fn offset_on(banshee: bool, chips: u32, reg: usize) -> u32 {
    let offset = (chips & 0xF) << 10 | (reg as u32 & 0xFF) << 2;
    if banshee { 0x20_0000 | offset } else { offset }
}

/// Write the 3D register `reg` of the chips `chips`.
pub fn write(cpu: &mut Cpu, chips: u32, reg: usize, value: u32) {
    let offset = reg_offset(cpu, chips, reg);
    cpu.bus.voodoo_write(offset, value, u32::MAX);
}

/// Write a float register.
pub fn write_f(cpu: &mut Cpu, chips: u32, reg: usize, value: f32) {
    write(cpu, chips, reg, value.to_bits());
}

/// Draw a triangle: handed to a Banshee or Voodoo3 whole, or where that
/// could be told from its register writes (`voodoo::float_triangle`),
/// written.
pub fn triangle(cpu: &mut Cpu, t: &FloatTriangle) {
    if !cpu.bus.voodoo_float_triangle(t) {
        write_triangle(cpu, t);
    }
}

/// A triangle's register writes, each as `write_f` makes it, in one call
/// into the bus (`Bus::voodoo_write_run`).
pub(super) fn write_triangle(cpu: &mut Cpu, t: &FloatTriangle) {
    let banshee = banshee(cpu);
    let mut run = FixedVec::<(u32, u32), MAX_WRITES>::new((0, 0));
    for (reg, chips, value) in t.writes() {
        run.push((offset_on(banshee, chips, reg), value.to_bits()));
    }
    cpu.bus.voodoo_write_run(&run);
}

/// Read the 3D register `reg`.
pub fn read(cpu: &Cpu, reg: usize) -> u32 {
    cpu.bus.voodoo_read_32(reg_offset(cpu, 0, reg))
}

/// A Banshee's init or video register at `offset` of BAR0.
fn ext(cpu: &Cpu, offset: u32) -> u32 {
    cpu.bus.banshee().map_or(0, |b| b.reg(offset))
}

fn set_ext(cpu: &mut Cpu, offset: u32, value: u32) {
    cpu.bus.voodoo_write(offset, value, u32::MAX);
}

/// A byte of the PCI configuration of a Voodoo Graphics or Voodoo2
/// written, as the PCI BIOS would.
fn pci_write(cpu: &mut Cpu, reg: u8, value: u8) {
    let moved = cpu
        .bus
        .voodoo
        .as_mut()
        .is_some_and(|v| v.config_write(reg, value));
    if moved {
        cpu.bus.voodoo_moved();
    }
}

fn pci_read_32(cpu: &Cpu, reg: u8) -> u32 {
    let Some(v) = &cpu.bus.voodoo else { return 0 };
    (0..4)
        .map(|i| (v.config_read(reg + i) as u32) << (8 * i))
        .sum()
}

// --- The linear frame buffer and texture memory ---

/// A dword of the 3D engine's linear frame buffer: rows of 1024 pixels
/// on a Voodoo Graphics or Voodoo2, 2048 on a Banshee.
pub fn lfb_read(cpu: &Cpu, offset: u32) -> u32 {
    let (base, span) = if banshee(cpu) {
        (0x100_0000, 0xFF_FFFC)
    } else {
        (0x40_0000, 0x3F_FFFC)
    };
    cpu.bus.voodoo_read_32(base + (offset & span))
}

/// Write the bytes `mask` selects of a dword of the linear frame
/// buffer.
pub fn lfb_write(cpu: &mut Cpu, offset: u32, value: u32, mask: u32) {
    let (base, span) = if banshee(cpu) {
        (0x100_0000, 0xFF_FFFC)
    } else {
        (0x40_0000, 0x3F_FFFC)
    };
    cpu.bus.voodoo_write(base + (offset & span), value, mask);
}

/// Write whole dwords of the linear frame buffer from byte `offset` on,
/// one after another, as `lfb_write` writes each with every byte. A run
/// that would wrap at the end of the window goes a dword at a time.
pub fn lfb_write_run(cpu: &mut Cpu, offset: u32, data: &[u32]) {
    let (base, span) = if banshee(cpu) {
        (0x100_0000, 0xFF_FFFC)
    } else {
        (0x40_0000, 0x3F_FFFC)
    };
    let Some(last) = (4 * data.len() as u32).checked_sub(4) else {
        return;
    };
    let start = offset & span;
    if start + last > span {
        for (i, &value) in (0..).zip(data) {
            lfb_write(cpu, offset.wrapping_add(4 * i), value, u32::MAX);
        }
        return;
    }
    cpu.bus.voodoo_lfb_write_run(base + start, data);
}

/// Write a dword of texture unit `tmu`'s texture space on a Voodoo
/// Graphics or Voodoo2: `offset` is LOD << 17 | t << 9 | s << 1.
pub fn texture_write(cpu: &mut Cpu, tmu: u32, offset: u32, value: u32) {
    let at = 0x80_0000 + (tmu.min(1) << 21) + (offset & 0x1F_FFFC);
    cpu.bus.voodoo_write(at, value, u32::MAX);
}

// --- The display ---

/// A view of the card mapped into the process that has it open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub at: u32,
    pub len: u32,
}

crate::state_fields!(View { at, len });

/// What opening a Voodoo Graphics or Voodoo2 changed, to put back.
#[derive(Clone, Debug, Default)]
pub struct Saved {
    /// initEnable.
    pub init_enable: u32,
}

crate::state_fields!(Saved { init_enable });

/// The display Glide opened and the buffers the card draws into.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    /// Whether the display is open (grSstWinOpen).
    pub open: bool,
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
    /// Colour buffers (2 or 3) and auxiliary buffers (0 or 1).
    pub color_buffers: u32,
    pub aux_buffers: u32,
    /// A Banshee's colour buffers, auxiliary buffer and the tiles a row
    /// of each has (128 bytes by 32 rows each); the bytes of a buffer.
    pub color: [u32; 3],
    pub aux: u32,
    pub tiles: u32,
    pub buffer_bytes: u32,
    /// Which of `color` the front and back buffers are.
    pub front: u32,
    pub back: u32,
    /// The texture memory each texture unit has: where Glide's address
    /// 0 is in the card's memory, and the bytes.
    pub tex_base: [u32; 2],
    pub tex_size: [u32; 2],
    /// The linear frame buffer as the process sees it: a Voodoo
    /// Graphics' or Voodoo2's 4 MB, a Banshee's tiled aperture.
    pub view: View,
    /// A Banshee's 3D linear frame buffer, for writes through the pixel
    /// pipeline.
    pub pipe_view: View,
    pub saved: Saved,
}

crate::state_fields!(Screen {
    open,
    width,
    height,
    refresh,
    color_buffers,
    aux_buffers,
    color,
    aux,
    tiles,
    buffer_bytes,
    front,
    back,
    tex_base,
    tex_size,
    view,
    pipe_view,
    saved
});

/// The texture memory of texture unit `tmu` Glide has: where its
/// address 0 is in the card's memory and how many bytes. Without the
/// display open (Direct3D drawing into DirectDraw's surfaces), the whole
/// of the unit's memory from 0.
pub fn texture_memory(cpu: &mut Cpu, tmu: u32) -> (u32, u32) {
    let screen = &state(cpu).screen;
    if screen.open {
        let t = tmu.min(1) as usize;
        return (screen.tex_base[t], screen.tex_size[t]);
    }
    (0, board(cpu).map_or(0, |b| b.tmu_bytes))
}

/// A Banshee's memory for buffers and for the textures of unit 0, as Glide
/// 3's grGet tells it with 3dfx's driver on a Voodoo3
/// (`fixtures/probe-glide-lfb-extent`): from the first buffer to the
/// memory's end, and the unit's part. Without a display, 10 MB and 2 MB.
pub fn banshee_memory(cpu: &mut Cpu) -> (u32, u32) {
    let s = &state(cpu).screen;
    if s.open {
        (b::MEMORY as u32 - s.color[0], s.tex_size[0])
    } else {
        (10 << 20, 2 << 20)
    }
}

/// Glide's buffers on a Banshee: the colour buffers and auxiliary
/// buffer's addresses, which of the colour buffers are the front and back
/// ones at first, tiles a row, bytes each, where they start (the textures'
/// end), and the bytes 3dfx's driver has for textures.
struct BansheeLayout {
    color: [u32; 3],
    front: u32,
    back: u32,
    aux: u32,
    tiles: u32,
    bytes: u32,
    start: u32,
    textures: u32,
}

/// What 3dfx's driver leaves out of the texture memory, of all that is in
/// front of the buffers. Its textures start at the memory's first byte.
const DRIVERS_OWN: u32 = 0xF_F000;

/// Glide's buffers on a Banshee, for textures above `floor`: None if they
/// don't fit. They start where 3dfx's driver has its first
/// (`fixtures/probe-glide-lfb-extent`), and so leave as much for textures.
/// It places the buffers from the memory's end down, a colour buffer on an
/// even page and the auxiliary one on an odd page. With `spare`, a display
/// of two colour buffers and no auxiliary buffer has the room of one behind
/// them, as in Glide 2: rows written past the last buffer's end go there.
/// With an auxiliary buffer or its room behind them, the front buffer is
/// the last colour buffer at first and the back one the first, and without
/// the back one is the last and the front one the one before it, as with
/// the driver 4.11.01.1151. Each swap goes on to the next.
///
/// Above a floor that takes more than DRIVERS_OWN, less would be left for
/// textures than with the driver. There the buffers are packed at the
/// memory's end, without spare room.
fn banshee_layout(
    width: u32,
    height: u32,
    colors: u32,
    auxes: u32,
    spare: bool,
    floor: u32,
) -> Option<BansheeLayout> {
    // The largest display Glide opens on a Banshee or Voodoo3.
    if width > 1600 || height > 1200 {
        return None;
    }
    let tiles = (width * 2).div_ceil(128);
    let bytes = tiles * 4096 * height.div_ceil(32);
    let end = b::MEMORY as u32;
    let mut start = end;
    let (mut front, mut back) = (colors - 2, colors - 1);
    if auxes > 0 || (spare && colors == 2) {
        (front, back) = (colors - 1, 0);
        start = start.checked_sub(bytes)?;
        if start & 0x1000 == 0 {
            start = start.checked_sub(0x1000)?;
        }
    }
    for _ in 0..colors {
        start = start.checked_sub(bytes)? & !0x1FFF;
    }
    let textures = start.saturating_sub(DRIVERS_OWN);
    if floor > DRIVERS_OWN {
        start = end - bytes * (colors + auxes);
    }
    // At least 1 MB for textures above `floor`.
    if start < floor + (1 << 20) || tiles > 0x7F {
        return None;
    }
    let mut color = [0; 3];
    for (i, c) in color.iter_mut().enumerate().take(colors as usize) {
        *c = start + i as u32 * bytes;
    }
    Some(BansheeLayout {
        color,
        front,
        back,
        aux: start + colors * bytes,
        tiles,
        bytes,
        start,
        textures,
    })
}

/// Open the card's display at `width` x `height` with `colors` colour
/// buffers and `auxes` auxiliary buffers, at the refresh rate `open_rate`
/// gives for the one the program asks for, in Hz (None for a value that
/// is no GrScreenRefresh_t), and with `spare` as `banshee_layout` says.
/// False if the board can't: no card, a size it doesn't have, not memory
/// enough, or on a Voodoo Graphics a value that is no rate.
pub fn open_display(
    cpu: &mut Cpu,
    width: u32,
    height: u32,
    asked: Option<u32>,
    colors: u32,
    auxes: u32,
    spare: bool,
) -> bool {
    let Some(board) = board(cpu) else {
        return false;
    };
    if !buffers_ok(width, height, colors, auxes) {
        return false;
    }
    let Some(refresh) = open_rate(cpu, board.card, width, height, asked) else {
        return false;
    };
    let ok = match board.card {
        Card::Banshee => open_banshee(cpu, width, height, refresh, colors, auxes, spare),
        _ => open_voodoo(cpu, board, width, height, refresh, colors, auxes),
    };
    if !ok {
        return false;
    }
    let s = &mut state(cpu).screen;
    s.open = true;
    (s.width, s.height, s.refresh) = (width, height, refresh);
    (s.color_buffers, s.aux_buffers) = (colors, auxes);
    true
}

/// The refresh rates besides the size's own (`default_rate`) each card's
/// Glide opens a display of a size at. A Voodoo Graphics' and a
/// Voodoo2's are the modes of 3dfx's open-sourced initialisation code
/// (sst1InitVideo and sst1InitFindVideoTimingStruct). A Banshee's or
/// Voodoo3's are those of the two cards' mode tables (modetabl.h), by
/// the size of the mode that shows the display (`banshee_shown`): its
/// Glide on Windows looks for the mode among those the display driver
/// lists.
const VOODOO1_RATES: &[(u32, u32, &[u32])] = &[
    (512, 384, &[72, 75, 85, 120]),
    (640, 400, &[70, 75, 85, 120]),
    (640, 480, &[75, 85, 120]),
    (800, 600, &[75, 85]),
];
const VOODOO2_RATES: &[(u32, u32, &[u32])] = &[
    (512, 384, &[75, 85, 120]),
    (640, 400, &[70, 75, 85, 120]),
    (640, 480, &[75, 85, 120]),
    (800, 600, &[75, 85, 120]),
    (960, 720, &[75, 85]),
    (1024, 768, &[75, 85]),
];
const BANSHEE_RATES: &[(u32, u32, &[u32])] = &[
    (512, 384, &[70, 72, 75, 85]),
    (640, 400, &[70, 85]),
    (640, 480, &[72, 75, 85, 100, 120]),
    (800, 600, &[72, 75, 85, 100, 120]),
    (960, 720, &[75, 85]),
    (1024, 768, &[70, 72, 75, 85, 100, 120]),
    (1280, 1024, &[75, 85, 100]),
    (1600, 1200, &[70, 75, 80, 85, 100]),
];

/// The rate in Hz of the mode each card's Glide opens a display of
/// `width` x `height` at when the size hasn't the rate asked for. 3dfx's
/// libraries for the Voodoo Graphics and Voodoo2 open 640x400 at 70 Hz,
/// and the Voodoo Graphics' 512x384 at 72 Hz (sst1InitVideo,
/// sst1InitFindVideoTimingStruct); other sizes at 60 Hz. A Banshee's or
/// Voodoo3's Glide on Windows sets the mode at the display's default
/// rate when the driver lists none at the rate asked for (setVideoMode
/// in win_mode.c), which is 60 Hz here; its 640x400 at 60 Hz is VGA's
/// 70 Hz mode (`screen::card_timing`).
fn default_rate(card: Card, width: u32, height: u32) -> u32 {
    match (card, width, height) {
        (Card::Voodoo1 | Card::Voodoo2, 640, 400) => 70,
        (Card::Voodoo1, 512, 384) => 72,
        _ => 60,
    }
}

/// Whether the card's Glide opens a display of `width` x `height` at
/// `hz` Hz: the size's own rate (`default_rate`) or one of its table's
/// (`VOODOO1_RATES` and the others).
pub fn has_rate(card: Card, width: u32, height: u32, hz: u32) -> bool {
    let (table, (w, h)) = match card {
        Card::Voodoo1 => (VOODOO1_RATES, (width, height)),
        Card::Voodoo2 => (VOODOO2_RATES, (width, height)),
        Card::Banshee => (BANSHEE_RATES, banshee_shown(width, height)),
    };
    hz == default_rate(card, width, height)
        || table
            .iter()
            .any(|&(tw, th, rates)| (tw, th) == (w, h) && rates.contains(&hz))
}

/// The refresh rate in Hz the card opens a display of `width` x `height`
/// at for a program that asks for `asked` (None for a value that is no
/// GrScreenRefresh_t), or None where Glide fails the call. A rate the
/// size has (`has_rate`) opens at that rate, any other at the size's own
/// (`default_rate`). A Voodoo Graphics' library refuses a value that is
/// no rate, the others take it for 60 Hz.
///
/// The environment overrides the program, as 3dfx's libraries read it:
/// SST_SCREENREFRESH on a Voodoo Graphics (72, 75, 85 or 120, any other
/// number 60), and SSTV2_SCREENREFRESH and then
/// SSTV2_REFRESH_<width>x<height> on a Voodoo2 (75, 85 or 120, any other
/// number 60). Glide 3 on a Voodoo3 takes FX_GLIDE_REFRESH before this
/// (`glide3::gr_sst_win_open`).
pub fn open_rate(
    cpu: &mut Cpu,
    card: Card,
    width: u32,
    height: u32,
    asked: Option<u32>,
) -> Option<u32> {
    let hz = match card {
        Card::Voodoo1 => {
            let mut hz = asked?;
            if let Some(n) = env_number(cpu, "SST_SCREENREFRESH") {
                hz = if [72, 75, 85, 120].contains(&n) { n } else { 60 };
            }
            hz
        }
        Card::Voodoo2 => {
            let mut hz = asked.unwrap_or(60);
            let size = format!("SSTV2_REFRESH_{width}x{height}");
            for name in ["SSTV2_SCREENREFRESH", size.as_str()] {
                if let Some(n) = env_number(cpu, name) {
                    hz = if [75, 85, 120].contains(&n) { n } else { 60 };
                }
            }
            hz
        }
        Card::Banshee => asked.unwrap_or(60),
    };
    Some(if has_rate(card, width, height, hz) {
        hz
    } else {
        default_rate(card, width, height)
    })
}

/// The number the environment variable `name` of the running process
/// starts with, as C's atoi reads it (0 if none), or None without the
/// variable.
pub fn env_number(cpu: &mut Cpu, name: &str) -> Option<u32> {
    let env = &crate::win32::process(cpu).environment;
    let value = crate::win32::variable_value(env, name)?.trim_start();
    let end = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    Some(value[..end].parse().unwrap_or(0))
}

/// Give the monitor to the card (`on`) or back to the 2D picture, as
/// grSstControl does, with the display staying open, and the card going
/// on drawing unseen while it is away. A Voodoo Graphics or Voodoo2
/// turns its pass-through. A Banshee or Voodoo3 has one picture: going
/// off ends the overlay and gives the display back
/// (`display::give_back`), and coming on takes it again in the size the
/// display was opened, from the desktop or a mode DirectDraw set,
/// whichever ended Glide's. False if the card can't take it back.
pub fn set_active(cpu: &mut Cpu, on: bool) -> bool {
    let Some(board) = board(cpu) else {
        return false;
    };
    if !state(cpu).screen.open {
        return true;
    }
    if board.card != Card::Banshee {
        let init0 = read_init(cpu, FBI_INIT0) & !1;
        write(cpu, FBI, FBI_INIT0, init0 | on as u32);
        return true;
    }
    if display::glide_has_display(cpu) == on {
        return true;
    }
    if on {
        return reopen_banshee(cpu);
    }
    let cfg = ext(cpu, b::VID_PROC_CFG);
    set_ext(cpu, b::VID_PROC_CFG, cfg & !b::VIDPROC_OVERLAY_ENABLE);
    display::give_back(cpu);
    true
}

/// A Voodoo Graphics or Voodoo2: the frame buffer's layout and the video
/// timing in the fbiInit and video registers, and the pass-through off.
fn open_voodoo(
    cpu: &mut Cpu,
    board: Board,
    width: u32,
    height: u32,
    refresh: u32,
    colors: u32,
    auxes: u32,
) -> bool {
    let v2 = board.card == Card::Voodoo2;
    let Some((tiles, pages)) = voodoo_layout(board, width, height, colors, auxes) else {
        return false;
    };
    let saved = pci_read_32(cpu, 0x40);
    state(cpu).screen.saved.init_enable = saved;
    pci_write(cpu, 0x40, (saved as u8) | 1);

    // The layout.
    let init1 = read_init(cpu, FBI_INIT1) & !(0xF << 4 | 1 << 24 | 1 << 8);
    let init2 = read_init(cpu, FBI_INIT2) & !(0x1FF << 11 | 1 << 4);
    // fbiInit3 bit 6, which a Voodoo2 comes out of reset with, turns the
    // texture units off.
    let init3 = read_init(cpu, FBI_INIT3) & !(0x3FF << 22 | 1 << 6);
    let triple_alone = colors == 3 && auxes == 0;
    let mut init1 = init1;
    if v2 {
        init1 |= ((tiles >> 1) & 0xF) << 4 | ((tiles >> 5) & 1) << 24;
        let init6 = read_init(cpu, FBI_INIT6) & !(1 << 30);
        write(cpu, FBI, FBI_INIT6, init6 | (tiles & 1) << 30);
        let init5 = read_init(cpu, FBI_INIT5) & !(3 << 9);
        let three_and_aux = if colors == 3 && auxes == 1 { 2 << 9 } else { 0 };
        write(cpu, FBI, FBI_INIT5, init5 | three_and_aux);
    } else {
        init1 |= tiles << 4;
    }
    write(cpu, FBI, FBI_INIT1, init1);
    write(
        cpu,
        FBI,
        FBI_INIT2,
        init2 | pages << 11 | (triple_alone as u32) << 4,
    );
    write(cpu, FBI, FBI_INIT3, init3 | (height - 1) << 22);

    voodoo_timing(cpu, width, height, refresh);
    // The width less one and the height as it is, as 3dfx's libraries
    // write them (sst1InitVideo).
    write(cpu, FBI, VIDEO_DIMENSIONS, height << 16 | (width - 1));
    // A Voodoo Graphics' video clock, then the monitor.
    if !v2 {
        pci_write(cpu, 0xC0, 0);
    }
    let init0 = read_init(cpu, FBI_INIT0);
    write(cpu, FBI, FBI_INIT0, init0 | 1);
    let s = &mut state(cpu).screen;
    (s.front, s.back) = (0, 1);
    s.tex_base = [0, 0];
    s.tex_size = [board.tmu_bytes; 2];
    true
}

// The ICS5342 DAC's registers behind dacData, and its PLL's: clock 0's
// first register and the control register, whose bit 5 has clock 0 come
// from the register its bits 2:0 pick; the command register's colour
// mode of one clock a pixel (16 bits).
const DAC_PLL_ADDR: u32 = 4;
const DAC_PLL_DATA: u32 = 5;
const DAC_COMMAND: u32 = 6;
const PLL_CTRL: u32 = 0x0E;
const PLL_CLOCK0_SELECT: u32 = 0x20;
const DAC_16BPP: u32 = 0x50;

/// Write the DAC's register `reg` through dacData.
fn dac_write(cpu: &mut Cpu, reg: u32, value: u32) {
    write(cpu, FBI, DAC_DATA, reg << 8 | value & 0xFF);
}

/// A Voodoo Graphics' or Voodoo2's video timing for `width` x `height` at
/// `refresh` Hz, as its library sets it: the frame in hSync, vSync and
/// backPorch, and the DAC's PLL clock 0 at the mode's pixel clock in the
/// colour mode of one clock a pixel.
fn voodoo_timing(cpu: &mut Cpu, width: u32, height: u32, refresh: u32) {
    let t = screen::card_timing(width, height, refresh);
    let [_, hss, hse, htotal] = t.h;
    let [_, vss, vse, vtotal] = t.v;
    let (hsync, vsync) = (hse - hss, vse - vss);
    // The card counts hSync's two fields one longer each, and the
    // horizontal back porch two longer: 3dfx's tables give 640x480 at
    // 75 Hz an hSync of 63 and 775 and a back porch of 118 for VESA's
    // sync of 64, line of 840 and back porch of 120. vSync's fields and
    // the vertical back porch count as they are.
    write(cpu, FBI, H_SYNC, (htotal - hsync - 1) << 16 | (hsync - 1));
    write(cpu, FBI, V_SYNC, (vtotal - vsync) << 16 | vsync);
    write(
        cpu,
        FBI,
        BACK_PORCH,
        (vtotal - vse) << 16 | (htotal - hse - 2),
    );
    let (m, n, p) = ics_pll(t.clock);
    dac_write(cpu, DAC_COMMAND, DAC_16BPP);
    dac_write(cpu, DAC_PLL_ADDR, 0);
    dac_write(cpu, DAC_PLL_DATA, m);
    dac_write(cpu, DAC_PLL_DATA, p << 5 | n);
    dac_write(cpu, DAC_PLL_ADDR, PLL_CTRL);
    dac_write(cpu, DAC_PLL_DATA, PLL_CLOCK0_SELECT);
}

/// The ICS5342's M, N and P for the clock nearest `hz`: 14.318 MHz x
/// (M + 2) / ((N + 2) x 2^P), with M of 7 bits, N of 5 and P of 2.
fn ics_pll(hz: u64) -> (u32, u32, u32) {
    let mut best = (u64::MAX, (0, 0, 0));
    for p in 0..4u64 {
        for n in 1..32u64 {
            let m2 = (hz * ((n + 2) << p) + 7_159_090) / 14_318_180;
            let m = m2.clamp(2, 129) - 2;
            let f = 14_318_180 * (m + 2) / ((n + 2) << p);
            let off = f.abs_diff(hz);
            if off < best.0 {
                best = (off, (m as u32, n as u32, p as u32));
            }
        }
    }
    best.1
}

/// A Voodoo Graphics' or Voodoo2's frame buffer for a display of
/// `width` x `height` with `colors` and `auxes` buffers: its rows of
/// tiles and each buffer's 4 KB pages, or None if the board can't.
fn voodoo_layout(
    board: Board,
    width: u32,
    height: u32,
    colors: u32,
    auxes: u32,
) -> Option<(u32, u32)> {
    let v2 = board.card == Card::Voodoo2;
    // A Voodoo Graphics' library can't triple buffer; its dimensions are
    // 10 bits, a Voodoo2's 11.
    let max = if v2 { 2047 } else { 1023 };
    if (!v2 && colors == 3) || width > max || height > max {
        return None;
    }
    // Rows of tiles: 64 pixels wide on a Voodoo Graphics, 32 on a
    // Voodoo2; buffers of whole 4 KB pages.
    let tile = if v2 { 32 } else { 64 };
    let tiles = width.div_ceil(tile);
    if (!v2 && tiles > 15) || tiles > 63 {
        return None;
    }
    let pages = (tiles * tile * height * 2).div_ceil(4096);
    if pages > 0x1FF || pages * 4096 * (colors + auxes) > board.fb_bytes {
        return None;
    }
    Some((tiles, pages))
}

/// The lowest address of a Banshee's memory Glide's buffers may start
/// above, for a display of `width` x `height`: the picture of the mode it
/// will show, or the desktop's, which grSstControl can bring back while
/// the textures stay.
fn banshee_floor(cpu: &mut Cpu, width: u32, height: u32) -> u32 {
    let (dw, dh) = banshee_shown(width, height);
    let desktop = screen::desktop(cpu);
    (dw * 2 * dh)
        .max(desktop.pitch * desktop.height)
        .next_multiple_of(0x1000)
}

/// Whether the board could open a display of `width` x `height` with
/// `colors` colour buffers and `auxes` auxiliary buffers, as
/// `open_display` checks before it changes anything (Glide 3's
/// grQueryResolutions).
pub fn fits(cpu: &mut Cpu, width: u32, height: u32, colors: u32, auxes: u32) -> bool {
    let Some(board) = board(cpu) else {
        return false;
    };
    if !buffers_ok(width, height, colors, auxes) {
        return false;
    }
    match board.card {
        Card::Banshee => {
            let floor = banshee_floor(cpu, width, height);
            banshee_layout(width, height, colors, auxes, false, floor).is_some()
        }
        _ => voodoo_layout(board, width, height, colors, auxes).is_some(),
    }
}

/// Whether any board takes a display of `width` x `height` with
/// `colors` colour buffers and `auxes` auxiliary buffers: double or
/// triple buffered, with one depth or alpha buffer at most.
fn buffers_ok(width: u32, height: u32, colors: u32, auxes: u32) -> bool {
    width != 0 && height != 0 && (2..=3).contains(&colors) && auxes <= 1
}

/// An fbiInit register as the card has it.
fn read_init(cpu: &Cpu, reg: usize) -> u32 {
    cpu.bus.voodoo.as_ref().map_or(0, |v| v.reg[reg])
}

/// A Banshee or Voodoo3: the display taken from the desktop or
/// DirectDraw (`display::take`) in a mode of the size Glide shows, and
/// the rest of the card's memory a block of DirectDraw's video memory,
/// so that no surface gets it while Glide has it. Glide's buffers are at
/// its top, tiled, and the overlay shows the front one over the mode's
/// picture; the textures have the memory below them.
fn open_banshee(
    cpu: &mut Cpu,
    width: u32,
    height: u32,
    refresh: u32,
    colors: u32,
    auxes: u32,
    spare: bool,
) -> bool {
    let (dw, dh) = banshee_shown(width, height);
    // Whether the buffers fit above the picture, before anything
    // changes.
    let floor = banshee_floor(cpu, width, height);
    let Some(layout) = banshee_layout(width, height, colors, auxes, spare, floor) else {
        return false;
    };
    let Some(mode) = display::take(cpu, dw, dh, 16, refresh) else {
        return false;
    };
    if display::alloc_rest(cpu).is_err() {
        display::give_back(cpu);
        return false;
    }

    let tiles = layout.tiles;
    let s = &mut state(cpu).screen;
    (s.width, s.height) = (width, height);
    s.color = layout.color;
    s.aux = layout.aux;
    s.tiles = tiles;
    s.buffer_bytes = layout.bytes;
    s.front = layout.front;
    s.back = layout.back;
    show_banshee(cpu, mode.pitch);

    // The 3D engine's buffers.
    let tiled = 1 << 15 | tiles;
    write(cpu, ALL, render3d::COL_BUFFER_STRIDE, tiled);
    write(cpu, ALL, render3d::AUX_BUFFER_STRIDE, tiled);
    write(cpu, ALL, render3d::AUX_BUFFER_ADDR, layout.aux);
    let back = layout.color[layout.back as usize];
    write(cpu, ALL, render3d::COL_BUFFER_ADDR, back);

    // The textures from the floor, as many bytes as with 3dfx's driver if
    // they fit: half of them for each of two units, and 2 MB at least.
    let tmus = board(cpu).map_or(1, |b| b.tmus);
    let room = (layout.start - floor).min(layout.textures.max(tmus << 21));
    let s = &mut state(cpu).screen;
    if tmus > 1 {
        let half = (room / 2) & !0xF;
        s.tex_base = [floor, floor + half];
        s.tex_size = [half; 2];
    } else {
        s.tex_base = [floor, floor];
        s.tex_size = [room, 0];
    }
    true
}

/// The size of the mode that shows Glide's `width` x `height`: small
/// ones are shown doubled, as the card's library did.
fn banshee_shown(width: u32, height: u32) -> (u32, u32) {
    if width <= 400 {
        (width * 2, height * 2)
    } else {
        (width, height)
    }
}

/// Take the display back for the open buffers (grSstControl): the same
/// mode at the same rate, and the memory above it Glide's again, with
/// the textures and buffers where they were.
fn reopen_banshee(cpu: &mut Cpu) -> bool {
    let s = &state(cpu).screen;
    let ((dw, dh), refresh) = (banshee_shown(s.width, s.height), s.refresh);
    let Some(mode) = display::take(cpu, dw, dh, 16, refresh) else {
        return false;
    };
    if display::alloc_rest(cpu).is_err() {
        display::give_back(cpu);
        return false;
    }
    show_banshee(cpu, mode.pitch);
    true
}

/// A DOS program that had the screen ended while Glide has the display
/// of a Banshee or Voodoo3: the mode is set and the overlay shows the
/// front buffer again. With no room for that, the display is given back.
pub fn display_again(cpu: &mut Cpu) {
    if state(cpu).screen.open {
        reopen_banshee(cpu);
    }
}

/// Point the overlay at the front buffer of the open display, over the
/// picture of a mode with `pitch` bytes a row, and the aperture at the
/// buffers (`set_aperture`).
fn show_banshee(cpu: &mut Cpu, pitch: u32) {
    let s = &state(cpu).screen;
    let (width, height, tiles) = (s.width, s.height, s.tiles);
    let (dw, dh) = banshee_shown(width, height);
    let front = s.color[s.front as usize];
    let stride = tiles << 16 | (pitch & 0x7FFF);
    let mut cfg = ext(cpu, b::VID_PROC_CFG)
        | 1 << 21
        | b::VIDPROC_OVERLAY_TILED
        | b::VIDPROC_OVERLAY_ENABLE
        | b::VIDPROC_OVERLAY_CLUT_SEL;
    if dw != width {
        cfg |= b::VIDPROC_H_SCALE | b::VIDPROC_V_SCALE;
    }
    set_ext(cpu, b::VID_DESKTOP_OVERLAY_STRIDE, stride);
    set_ext(cpu, b::VID_OVERLAY_START_COORDS, 0);
    set_ext(
        cpu,
        b::VID_OVERLAY_END_SCREEN_COORDS,
        (dw - 1) | (dh - 1) << 12,
    );
    set_ext(cpu, b::VID_OVERLAY_DUDX, (width << 20) / dw);
    set_ext(cpu, b::VID_OVERLAY_DVDY, (height << 20) / dh);
    set_ext(cpu, b::VID_OVERLAY_DVDY_OFFSET, 0);
    set_ext(cpu, b::VID_PROC_CFG, cfg);
    set_aperture(cpu);
    let misc = ext(cpu, b::MISC_INIT0) & !(0xFFF << 18);
    set_ext(cpu, b::MISC_INIT0, misc | (height - 1) << 18);

    write(cpu, ALL, render3d::LEFT_OVERLAY_BUF, front);
    write(cpu, ALL, render3d::SWAP_PENDING, 1);
    write(cpu, ALL, SWAPBUFFER_CMD, 0);
}

/// The aperture of the open display: tiled from the buffers on, rows of
/// 4096 bytes; linear below them.
fn set_aperture(cpu: &mut Cpu) {
    let s = &state(cpu).screen;
    let (start, tiles) = (s.color[0], s.tiles);
    set_ext(
        cpu,
        b::LFB_MEMORY_CONFIG,
        (start >> 12) & 0x1FFF | 2 << 13 | tiles << 16,
    );
}

/// Close the card's display and give the screen back.
pub fn close_display(cpu: &mut Cpu) {
    let Some(board) = board(cpu) else { return };
    if !state(cpu).screen.open {
        return;
    }
    unmap_views(cpu);
    match board.card {
        Card::Banshee => close_banshee(cpu),
        card => {
            let init0 = read_init(cpu, FBI_INIT0);
            write(cpu, FBI, FBI_INIT0, init0 & !1);
            if card == Card::Voodoo1 {
                pci_write(cpu, 0xE0, 0);
            }
            let saved = state(cpu).screen.saved.init_enable;
            pci_write(cpu, 0x40, saved as u8);
        }
    }
    let s = &mut state(cpu).screen;
    s.open = false;
}

/// Give the display back (`display::give_back`): the mode of the
/// DirectDraw program that has exclusive mode again, or the desktop's
/// mode, repainted, or text mode, and the card's memory DirectDraw's
/// again.
fn close_banshee(cpu: &mut Cpu) {
    display::give_back(cpu);
}

/// Set the gamma table: `gamma` 1.0 is linear.
pub fn set_gamma(cpu: &mut Cpu, gamma: f32) {
    set_gamma_rgb(cpu, [gamma; 3]);
}

/// The gamma of red, green and blue each (Glide 3's
/// guGammaCorrectionRGB).
pub fn set_gamma_rgb(cpu: &mut Cpu, gamma: [f32; 3]) {
    let Some(board) = board(cpu) else { return };
    let gamma = gamma.map(|g| {
        if g.is_finite() && g > 0.0 {
            g as f64
        } else {
            1.0
        }
    });
    let n = gamma_levels(board) - 1;
    let level = |i: u32, gamma: f64| -> u8 {
        let v = (i as f64 / n as f64).powf(1.0 / gamma) * 255.0 + 0.5;
        (v as u32).min(255) as u8
    };
    let table: Vec<[u8; 3]> = (0..=n).map(|i| gamma.map(|g| level(i, g))).collect();
    load_gamma(cpu, &table);
}

/// The entries of the board's gamma lookup table: 256 on a Banshee or
/// Voodoo3; 33 on a Voodoo Graphics or Voodoo2, the last of them the
/// level of full intensity.
pub fn gamma_levels(board: Board) -> u32 {
    if board.card == Card::Banshee { 256 } else { 33 }
}

/// Load the gamma lookup table: red, green and blue of each entry, as
/// many as `gamma_levels`; a shorter table's last entry goes on to the
/// end. A Voodoo Graphics' or Voodoo2's 33rd entry is full intensity
/// unless the table gives it: Glide 3 tells programs the table has 32
/// (GR_GAMMA_TABLE_ENTRIES), and the card blends the 32nd towards the
/// 33rd for the brightest levels.
pub fn load_gamma(cpu: &mut Cpu, table: &[[u8; 3]]) {
    let Some(board) = board(cpu) else { return };
    let Some(&last) = table.last() else { return };
    let levels = gamma_levels(board);
    for i in 0..levels {
        let past = if board.card != Card::Banshee && i == levels - 1 {
            [0xFF; 3]
        } else {
            last
        };
        let [r, g, bl] = table.get(i as usize).copied().unwrap_or(past).map(u32::from);
        if board.card == Card::Banshee {
            // The overlay's lookup table, the card's second.
            set_ext(cpu, b::DAC_ADDR, 256 + i);
            set_ext(cpu, b::DAC_DATA, r << 16 | g << 8 | bl);
        } else {
            write(cpu, FBI, CLUT_DATA, i << 24 | r << 16 | g << 8 | bl);
        }
    }
}

// --- Views of the linear frame buffer ---

/// A page of a Banshee's BAR0 with no register in it: writes do nothing,
/// and reads give all ones.
const NOTHING: u32 = 0x80_0000;

/// Map `len` bytes of the card's window into the running process, each
/// page, by its offset, at the physical address `phys` gives: where, or
/// None, with nothing mapped, if its address space has no room or the
/// machine no memory for the page tables.
fn map_view(cpu: &mut Cpu, len: u32, phys: impl Fn(u32) -> u32) -> Option<View> {
    let len = len.next_multiple_of(PAGE);
    let at = crate::win32::with_process(cpu, |p, bus| {
        let at = p
            .memory
            .reserve_region(None, len, SHARED, SYSTEM, PAGE_READWRITE, MEM_MAPPED)?;
        for page in 0..len / PAGE {
            let offset = page * PAGE;
            let mapped = p
                .memory
                .map(bus, at + offset, phys(offset), WRITABLE | USER);
            if mapped.is_none() {
                p.memory.release_region(bus, at);
                return None;
            }
        }
        Some(at)
    })?;
    cpu.tlb.flush();
    Some(View { at, len })
}

fn unmap_view(cpu: &mut Cpu, view: View) {
    if view.at == 0 {
        return;
    }
    crate::win32::with_process(cpu, |p, bus| {
        for page in 0..view.len / PAGE {
            p.memory.unmap(bus, view.at + page * PAGE);
        }
        p.memory.unreserve(view.at);
    });
    cpu.tlb.flush();
}

/// Take the views away from the running process, which has the card
/// open.
fn unmap_views(cpu: &mut Cpu) {
    let s = &mut state(cpu).screen;
    let views = [
        std::mem::take(&mut s.view),
        std::mem::take(&mut s.pipe_view),
    ];
    for view in views {
        unmap_view(cpu, view);
    }
}

/// The process's view of the linear frame buffer, mapped if it isn't
/// yet: a Voodoo Graphics' or Voodoo2's 4 MB, a Banshee's aperture from
/// Glide's buffers to its end. 3dfx's driver maps the whole aperture, and
/// programs write past a buffer's last row: Myth: The Fallen Lords clears
/// 600 rows of a 640x480 one. As there (`fixtures/probe-glide-lfb-extent`),
/// such rows are the next buffer's.
pub fn view(cpu: &mut Cpu) -> Option<u32> {
    // A mode set while the display is given back makes BAR1 linear.
    if banshee(cpu) && !display::glide_has_display(cpu) {
        set_aperture(cpu);
    }
    let s = &state(cpu).screen;
    if s.view.at != 0 {
        return Some(s.view.at);
    }
    let view = if banshee(cpu) {
        let s = &state(cpu).screen;
        let (start, tile_row) = (s.color[0], s.tiles * 4096);
        let pci = &cpu.bus.banshee()?.pci;
        let (bar0, bar1) = (pci.bar0, pci.bar1);
        // A page is a row of the aperture. A write to a row past the
        // memory's end does nothing on 86Box's card, but our card takes
        // it from address 0 on, where the desktop's picture is. So these
        // rows are a page of the registers' window that has nothing.
        map_view(cpu, b::BAR_SIZE - start, |offset| {
            let end = start + (offset / 4096 / 32 + 1) * tile_row;
            if end <= b::MEMORY as u32 {
                bar1 + start + offset
            } else {
                bar0 + NOTHING
            }
        })?
    } else {
        let base = cpu.bus.voodoo.as_ref()?.base()?;
        map_view(cpu, 0x40_0000, |offset| base + 0x40_0000 + offset)?
    };
    state(cpu).screen.view = view;
    Some(view.at)
}

/// Where buffer `index` of the aperture (colour buffers, then the
/// auxiliary one) starts in a Banshee's view.
pub fn aperture_offset(cpu: &mut Cpu, addr: u32) -> u32 {
    let s = &state(cpu).screen;
    let rows = s.height.div_ceil(32) * 32;
    let index = addr.wrapping_sub(s.color[0]) / s.buffer_bytes.max(1);
    index * rows * 4096
}

/// A Banshee's 3D linear frame buffer in the process, mapped if it
/// isn't yet: rows of 2048 pixels, all 16 MB of it, as the driver maps
/// it. Our card drops writes past its memory's end there, where 86Box's
/// takes them from address 0 on, the driver's textures
/// (`fixtures/probe-glide-lfb-extent`).
pub fn pipe_view(cpu: &mut Cpu) -> Option<u32> {
    let view = state(cpu).screen.pipe_view;
    if view.at != 0 {
        return Some(view.at);
    }
    let phys = cpu.bus.banshee()?.pci.bar0 + 0x100_0000;
    let view = map_view(cpu, 16 << 20, |offset| phys + offset)?;
    state(cpu).screen.pipe_view = view;
    Some(view.at)
}

#[cfg(test)]
mod tests {
    use super::banshee_layout;

    /// Where the buffers start (lfbMemoryConfig, in pages) with 3dfx's
    /// driver on a Voodoo3 (`fixtures/probe-glide-lfb-extent`). This checks
    /// the rule alone, for each display above a desktop of 640x480: a larger
    /// display's own picture takes more than the driver keeps.
    #[test]
    fn a_banshees_buffers_start_where_the_drivers_do() {
        // Two colour buffers without and with an auxiliary one, then three.
        let glide2 = [
            (320, 240, [0xF86, 0xF86, 0xF88, 0xF5E]),
            (640, 480, [0xE3C, 0xE3C, 0xE3E, 0xDA6]),
            (800, 600, [0xD1A, 0xD1A, 0xD18, 0xC22]),
            (960, 720, [0xBF4, 0xBF4, 0xBF2, 0xA9A]),
            (1024, 768, [0xB7E, 0xB7E, 0xB80, 0x9FE]),
            (1600, 1200, [0x4DC, 0x4DC, 0x4DE, 0]),
        ];
        // Glide 3 differs only with two and no auxiliary buffer.
        let glide3 = [0xFB0, 0xED4, 0xE10, 0xD4C, 0xD00, 0x894];
        for ((w, h, starts), start3) in glide2.into_iter().zip(glide3) {
            for (i, start) in starts.into_iter().enumerate() {
                let (colors, auxes) = (2 + i as u32 / 2, i as u32 % 2);
                let pages = |spare| {
                    let floor = 640 * 480 * 2;
                    banshee_layout(w, h, colors, auxes, spare, floor).map_or(0, |l| {
                        assert!(l.aux + auxes * l.bytes <= 16 << 20);
                        l.start >> 12
                    })
                };
                let what = format!("{w}x{h}, {colors} colour, {auxes} auxiliary");
                assert_eq!(pages(true), start, "{what}, Glide 2");
                let start = if i == 0 { start3 } else { start };
                assert_eq!(pages(false), start, "{what}, Glide 3");
            }
        }
    }

    /// Which colour buffers are the front and back ones at first, with
    /// 3dfx's driver 4.11.01.1151 (the probe's "order" lines).
    #[test]
    fn a_banshees_first_front_and_back_buffers_are_the_drivers() {
        // Colour and auxiliary buffers, and the front and back buffer with
        // Glide 2 and Glide 3.
        let displays = [
            (2, 0, [(1, 0), (0, 1)]),
            (2, 1, [(1, 0), (1, 0)]),
            (3, 0, [(1, 2), (1, 2)]),
            (3, 1, [(2, 0), (2, 0)]),
        ];
        for (colors, auxes, orders) in displays {
            for (spare, order) in [true, false].into_iter().zip(orders) {
                let floor = 640 * 480 * 2;
                let l = banshee_layout(640, 480, colors, auxes, spare, floor).unwrap();
                let what = format!("{colors} colour, {auxes} auxiliary, Glide 2: {spare}");
                assert_eq!((l.front, l.back), order, "{what}");
            }
        }
    }

    /// Above a picture larger than what the driver keeps for itself, there
    /// is no spare room, and the driver's texture memory fits.
    #[test]
    fn a_large_picture_takes_the_spare_room() {
        let floor = 1024 * 768 * 2;
        let layout = banshee_layout(1024, 768, 2, 0, true, floor).unwrap();
        assert_eq!(layout.start >> 12, 0xD00);
        assert_eq!(layout.textures / 2 - 16, 0x53_F7F0);
        assert!(layout.start - floor >= layout.textures);
    }
}
