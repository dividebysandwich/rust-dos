//! The display adapter as the built-in Windows drives it: the modes it
//! sets, its video memory, where the picture in it starts, and the
//! palette of 8-bit modes. The desktop (USER32), GDI's drawing on the
//! screen and DirectDraw all go through here.
//!
//! There are three kinds of adapter:
//!
//! - Most cards: the VESA BIOS's video memory, 4 MB unless the settings
//!   give the Super VGA more, and its modes, set as the BIOS sets them,
//!   and the VGA's DAC.
//! - The 3dfx Banshee and Voodoo3 (`voodoo::banshee`): the card's own
//!   16 MB, which its 3D engine draws into, in the card's extended modes.
//!   They are set through its registers as 3dfx's Windows driver set
//!   them: the VGA's timing registers with the card's extra bits, its
//!   pixel clock PLL, and the video processor's format, size, stride and
//!   start; 8-bit modes go through its colour lookup table. Programs reach
//!   the memory through BAR1, linear below the tile base, which a mode
//!   set puts at the end of the memory.
//! - The ToadForce (`toadforce`): the card's own memory, 64 MB unless
//!   the settings say otherwise, in the card's own modes, which its
//!   `MODE` registers set and its `PALETTE` registers colour. What the
//!   driver here asks of the card beyond registers (showing another
//!   surface, filling one) are the card's commands, the words a guest's
//!   driver would put in the command ring, handed to it directly
//!   (`Bus::toadforce_submit`). The memory is the Super VGA's, grown,
//!   and BAR 1 its linear frame buffer, so reading and writing it is
//!   the first kind's.
//!
//! The desktop is 32 bits a pixel on the first and third kinds (24 on an S3
//! ViRGE), and 16 (5-6-5) on the second, as Windows 95 with a Voodoo3 was
//! usually set up; it is at the start of video memory. With
//! `windows_color_depth=8` it is 8 bits a pixel on all, its colours GDI's
//! system palette, which the DAC (or the card's lookup table) holds, with
//! `windows_color_depth=16` 16 bits a pixel (5-6-5) on all, and with `24`
//! or `32` that depth where the adapter has it, else the adapter's True
//! Color depth (`true_color`). Its own size is the one of `DESKTOP_SIZES`
//! the `windows_resolution` setting names, as Display Properties set it on
//! Windows, or without the setting the version's: 800x600 under Windows 95,
//! 98 and 98 SE (`DesktopSize::for_version`). ChangeDisplaySettings can
//! make it one of the adapter's other modes (`modes_at_sizes`) until it
//! gives the desktop's own mode back or the process that set it ends.

use crate::config::DesktopSize;
use crate::cpu::Cpu;
use crate::video::crt::CrtTiming;
use crate::toadforce::command::encode;
use crate::toadforce::display::IDENTITY;
use crate::toadforce::format::{Format, Rect as CardRect, Surface};
use crate::toadforce::gpu::Cause;
use crate::toadforce::{caps, regs};
use crate::video::vbe::{self, LFB_BASE, VbeMode};
use crate::voodoo::banshee as card;
use crate::win32::gdi32::Rect;

/// A display mode: its size, bits a pixel and bytes a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    pub pitch: u32,
}

/// The desktop sizes common to every adapter, also available at
/// startup through `windows_resolution`. EnumDisplaySettings and
/// ChangeDisplaySettings also use the adapter's extensions
/// (`modes_at_sizes`).
pub const DESKTOP_SIZES: [(u32, u32); DesktopSize::ALL.len()] = {
    let mut sizes = [(0, 0); DesktopSize::ALL.len()];
    let mut i = 0;
    while i < sizes.len() {
        sizes[i] = DesktopSize::ALL[i].size();
        i += 1;
    }
    sizes
};

/// The sizes of the modes DirectDraw offers, which have numbers of the
/// VESA kind's own where the BIOS's list hasn't them.
pub const SIZES: [(u32, u32); 6] = [
    (320, 200),
    (320, 240),
    (640, 400),
    (640, 480),
    (800, 600),
    (1024, 768),
];

/// The sizes DirectDraw offers on a ToadForce beyond `SIZES`.
pub const TOADFORCE_SIZES: [(u32, u32); 3] = [(1152, 864), (1280, 1024), (1600, 1200)];

/// The sizes of the modes that 3dfx's Windows 98 driver 4.12.01.0666 for a
/// Voodoo3 gives DirectDraw, each at 8, 16 and 32 bits a pixel
/// (fixtures/probe-display-modes), up to the largest that `card_set_mode`
/// sets. The driver has five more, up to 1920x1440 (#5509).
const VOODOO3_SIZES: [(u32, u32); 16] = [
    (320, 200),
    (320, 240),
    (400, 300),
    (512, 384),
    (640, 400),
    (640, 480),
    (720, 480),
    (720, 576),
    (800, 600),
    (960, 720),
    (1024, 768),
    (1152, 864),
    (1280, 960),
    (1280, 1024),
    (1600, 1024),
    (1600, 1200),
];

/// Whether the display adapter is a Voodoo3, whose driver has a list of
/// modes of its own (`voodoo3_modes`).
pub(super) fn is_voodoo3(cpu: &Cpu) -> bool {
    cpu.bus
        .banshee()
        .is_some_and(|b| b.kind == card::Kind::Voodoo3)
}

/// The modes DirectDraw offers on a Voodoo3, in the driver's order: all
/// sizes at 8 bits a pixel, then at 16, then at 32.
pub(super) fn voodoo3_modes() -> Vec<(u32, u32, u32)> {
    [8, 16, 32]
        .into_iter()
        .flat_map(|bpp| VOODOO3_SIZES.map(|(w, h)| (w, h, bpp)))
        .collect()
}

/// The display driver's modes at the given base sizes, followed by
/// the adapter's larger modes. A Voodoo3 has its driver's own list
/// instead (`voodoo3_modes`). DirectDraw and USER32 use the same
/// extensions to their base lists, in the same order.
pub(super) fn modes_at_sizes(cpu: &Cpu, sizes: &[(u32, u32)]) -> Vec<(u32, u32, u32)> {
    let extra_sizes = if is_toadforce(cpu) {
        TOADFORCE_SIZES.as_slice()
    } else {
        &[]
    };
    let depths = [8, 16, true_color(cpu)];
    sizes
        .iter()
        .chain(extra_sizes)
        .flat_map(|&(w, h)| depths.map(|bpp| (w, h, bpp)))
        .collect()
}

/// Whether the display adapter is a Banshee or Voodoo3, whose own memory
/// and modes the screen is in.
pub fn is_card(cpu: &Cpu) -> bool {
    cpu.bus.banshee().is_some()
}

/// Whether the display adapter is a ToadForce, whose own modes the
/// screen is in.
pub fn is_toadforce(cpu: &Cpu) -> bool {
    cpu.bus.toadforce()
}

/// The bytes of video memory.
pub fn memory_size(cpu: &Cpu) -> u32 {
    if is_card(cpu) {
        card::MEMORY as u32
    } else {
        // The VESA BIOS's, or a ToadForce's own.
        cpu.bus.vbe.vram.len() as u32
    }
}

/// The physical address of video memory's first byte: the VESA linear
/// frame buffer (a ToadForce's BAR 1), or the card's BAR1.
pub fn physical_base(cpu: &Cpu) -> u32 {
    match cpu.bus.banshee() {
        Some(b) => b.pci.bar1,
        None => cpu.bus.vbe.lfb_base.unwrap_or(LFB_BASE as u32),
    }
}

/// Make the card's BAR1 linear over all of its memory, as a mode set
/// does, if it isn't over any yet (the tile base still at 0, as at
/// power-on): before a program reaches the memory through it.
pub fn linear_memory(cpu: &mut Cpu) {
    let base = cpu
        .bus
        .banshee()
        .map(|b| b.reg(card::LFB_MEMORY_CONFIG) & 0x1FFF);
    if base == Some(0) {
        cpu.bus
            .voodoo_write_32(card::LFB_MEMORY_CONFIG, (card::MEMORY >> 12) as u32);
    }
}

/// The desktop's mode: its size, its own (`windows_resolution`) unless
/// ChangeDisplaySettings set another (`set_desktop_mode_for`), at the bits
/// a pixel of `windows_color_depth` or of the depth ChangeDisplaySettings
/// set (`desktop_bpp`).
pub fn desktop(cpu: &Cpu) -> Mode {
    let bpp = desktop_bpp(cpu);
    let (width, height) = desktop_size(&cpu.bus.win32);
    Mode {
        width,
        height,
        bpp,
        pitch: width * bpp / 8,
    }
}

/// The desktop's bits a pixel: 8 with `windows_color_depth=8`, 16 with
/// `16`, and with `24` or `32` that depth if the adapter's True Color has
/// it (`true_color`), else the adapter's. With `auto` it is 16 on the card
/// and the True Color depth on the others.
pub fn desktop_bpp(cpu: &Cpu) -> u32 {
    depth_bpp(cpu, cpu.bus.win32.desktop_depth)
}

/// The bits a pixel the desktop has at `depth` on this adapter
/// (`desktop_bpp`).
pub fn depth_bpp(cpu: &Cpu, depth: crate::config::DesktopDepth) -> u32 {
    use crate::config::DesktopDepth;
    match depth {
        DesktopDepth::Palette => 8,
        DesktopDepth::HighColor => 16,
        DesktopDepth::Adapter if is_card(cpu) => 16,
        DesktopDepth::Adapter | DesktopDepth::TrueColor24 | DesktopDepth::TrueColor32 => {
            true_color(cpu)
        }
    }
}

/// The adapter's True Color depth (`Adapter::true_color_bits`).
pub fn true_color(cpu: &Cpu) -> u32 {
    if is_card(cpu) {
        32
    } else {
        cpu.bus.vga.adapter.true_color_bits()
    }
}

/// Log that the desktop has the adapter's True Color depth instead of
/// the one `windows_color_depth` asks for, which the adapter hasn't: as the
/// first program starts.
pub fn log_depth_fallback(cpu: &mut Cpu) {
    use crate::config::DesktopDepth;
    let asked = match cpu.bus.win32.desktop_depth {
        DesktopDepth::TrueColor24 => 24,
        DesktopDepth::TrueColor32 => 32,
        _ => return,
    };
    let bpp = desktop_bpp(cpu);
    if bpp != asked {
        cpu.bus.log_string(&format!(
            "[W32] windows_color_depth={asked}: the display adapter has no {asked}-bit desktop, so it is \
             {bpp} bits a pixel"
        ));
    }
}

/// The mode the adapter shows now, if it shows one of its own (a VESA
/// mode, or the card's extended one): from its registers.
pub fn mode(cpu: &Cpu) -> Option<Mode> {
    if let Some(b) = cpu.bus.banshee() {
        if !b.extended() {
            return None;
        }
        return Some(Mode {
            width: b.desktop_size().0,
            height: b.desktop_rows(),
            bpp: b.desktop_bytes_per_pixel() * 8,
            pitch: b.reg(card::VID_DESKTOP_OVERLAY_STRIDE) & 0x3FFF,
        });
    }
    if cpu.bus.video_mode != crate::video::VideoMode::Vesa {
        return None;
    }
    let m = cpu.bus.vbe.mode?;
    Some(Mode {
        width: m.width as u32,
        height: m.height as u32,
        bpp: m.bpp as u32,
        pitch: cpu.bus.vbe.pitch,
    })
}

/// Set the mode `width` x `height` at `bpp` bits a pixel, its picture at
/// the start of video memory. The VESA kind sets the sizes of its list
/// and of `SIZES`, at 8, 16 and 32 bits (24 on an S3 ViRGE); the card
/// any size with whole characters (8 pixels) up to 1600x1200 at 8, 16 and
/// 32 bits that fits its memory. The picture is black: the VESA kind
/// clears all of video memory, as the BIOS does, the card the picture's
/// bytes. None if the adapter has no such mode.
pub fn set_mode(cpu: &mut Cpu, width: u32, height: u32, bpp: u32) -> Option<Mode> {
    set_mode_at(cpu, width, height, bpp, 60)
}

/// `set_mode`, the card's modes at `hz` (`card_timing`), as Glide sets
/// them; the other adapters' at their own rate.
pub fn set_mode_at(cpu: &mut Cpu, width: u32, height: u32, bpp: u32, hz: u32) -> Option<Mode> {
    if held_by_dos(cpu) {
        return None;
    }
    if is_card(cpu) {
        card_set_mode(cpu, width, height, bpp, hz)?;
        let len = width * bpp / 8 * height;
        write(cpu, 0, &vec![0; len as usize]);
    } else if is_toadforce(cpu) {
        toadforce_set_mode(cpu, width, height, bpp)?;
    } else {
        let mode = vbe_mode(cpu, width, height, bpp)?;
        crate::interrupts::vbe::enter_mode(&mut cpu.bus, &mode, true, false);
    }
    mode(cpu)
}

/// Set the desktop's mode. At 8 bits a pixel the DAC gets the system
/// palette.
pub fn set_desktop_mode(cpu: &mut Cpu) {
    if held_by_dos(cpu) {
        return;
    }
    let d = desktop(cpu);
    set_mode(cpu, d.width, d.height, d.bpp);
    if super::version::palette_desktop(cpu) {
        super::gdi32::palette::show_system_palette(cpu);
    }
}

/// The bits a pixel of the desktop's own depth, which it has while
/// ChangeDisplaySettings hasn't set another (`set_desktop_mode_for`):
/// `windows_color_depth`'s, or the depth Display Properties set.
pub fn own_bpp(cpu: &Cpu) -> u32 {
    depth_bpp(cpu, *cpu.bus.win32.own_depth)
}

/// Make `depth` the desktop's own depth and the one it has, as Display
/// Properties does (`sysparams::set_desktop_depth`). A size that
/// ChangeDisplaySettings set stays with its owner, unless it is the
/// desktop's own size, which then has nothing of another mode left.
pub fn set_own_depth(cpu: &mut Cpu, depth: crate::config::DesktopDepth) {
    cpu.bus.win32.depth = depth;
    cpu.bus.win32.desktop_depth = depth;
    *cpu.bus.win32.own_depth = depth;
    let own = super::version::own_size(&cpu.bus.win32);
    if cpu.bus.win32.desktop_size.is_some_and(|(w, h, _)| (w, h) == own) {
        cpu.bus.win32.desktop_size = None;
    }
}

/// Make the desktop's mode `mode` (width, height and bits a pixel: one
/// of `sysparams::display_modes`) for the process `pid`, or with None
/// its own size and depth again. Windows 98 changes the depth at once,
/// without a restart, so GDI then draws at the depth asked for, as for
/// Display Properties' depth. Only the settings change: the caller sets
/// the mode on the adapter if the desktop shows. The owner is kept
/// while the size or the depth isn't the desktop's own.
pub fn set_desktop_mode_for(cpu: &mut Cpu, mode: Option<(u32, u32, u32)>, pid: u32) {
    use crate::config::DesktopDepth;
    let own_depth = *cpu.bus.win32.own_depth;
    // 24 bits (an S3 ViRGE's) and 32 are the adapter's True Color.
    let depth = match mode.map(|(_, _, bpp)| bpp) {
        Some(8) => DesktopDepth::Palette,
        Some(16) => DesktopDepth::HighColor,
        Some(_) => DesktopDepth::TrueColor32,
        None => own_depth,
    };
    // A depth that comes out as the desktop's own bits a pixel is its own.
    let depth = if depth_bpp(cpu, depth) == own_bpp(cpu) {
        own_depth
    } else {
        depth
    };
    cpu.bus.win32.desktop_depth = depth;
    let own = super::version::own_size(&cpu.bus.win32);
    cpu.bus.win32.desktop_size = mode
        .filter(|&(w, h, _)| (w, h) != own || depth != own_depth)
        .map(|(w, h, _)| (w, h, pid));
}

/// The desktop's size: the one ChangeDisplaySettings set, else its own.
pub fn desktop_size(win32: &super::Win32) -> (u32, u32) {
    win32
        .desktop_size
        .map_or_else(|| super::version::own_size(win32), |(w, h, _)| (w, h))
}

/// The process that set the desktop's size, if it isn't its own.
pub fn desktop_size_owner(cpu: &Cpu) -> Option<u32> {
    cpu.bus.win32.desktop_size.map(|(_, _, pid)| pid)
}

/// Put the adapter back in text mode (mode 3), as the BIOS sets it: the
/// card's own modes end.
pub fn set_text_mode(cpu: &mut Cpu) {
    // Nothing of Windows' is on a screen that a DOS program kept.
    if super::dosvm::children::keeps_screen(&cpu.bus.win32) {
        return;
    }
    // The BIOS's data it writes is reached by its physical address.
    super::dos(cpu, |cpu| crate::interrupts::int10::set_mode(cpu, 3));
    cpu.bus.win32.last_words.cleared();
    // It is a DOS program's that gave up the screen.
    super::dosvm::children::text_back(cpu);
}

/// Whether a DOS program has the screen while the Windows threads have
/// their turn (`dosvm::windows_turn`) and doesn't give it up for a mode
/// set (`dosvm::children::give_screen`): the adapter is left as it is, and
/// a Windows program's mode set fails. A desktop's mode set is left out,
/// and the program's end sets the desktop's mode again, or the mode a
/// DirectDraw or Glide program had when the DOS program started
/// (`dosvm::ended`).
fn held_by_dos(cpu: &mut Cpu) -> bool {
    if super::dosvm::children::give_screen(cpu) {
        return false;
    }
    cpu.bus
        .log_string("[W32] A DOS program has the screen: the Windows program's mode set fails");
    true
}

/// The format of a ToadForce's surfaces at `bpp` bits a pixel.
pub fn toadforce_format(bpp: u32) -> Option<Format> {
    match bpp {
        8 => Some(Format::P8),
        16 => Some(Format::R5G6B5),
        32 => Some(Format::X8R8G8B8),
        _ => None,
    }
}

/// The refresh rate of the modes the built-in Windows sets on a
/// ToadForce.
pub const TOADFORCE_REFRESH: u32 = 60;

/// Set a ToadForce's own mode through its `MODE` registers, its picture
/// at the start of card memory and black: any size up to the card's
/// largest at 8, 16 and 32 bits a pixel. None if the card has no such
/// mode.
fn toadforce_set_mode(cpu: &mut Cpu, width: u32, height: u32, bpp: u32) -> Option<()> {
    let format = toadforce_format(bpp)?;
    let sizes = 1..=caps::SURFACE_MAX;
    let pitch = width * format.bytes();
    let fits = pitch as u64 * height as u64 <= memory_size(cpu) as u64;
    if !sizes.contains(&width) || !sizes.contains(&height) || !fits {
        return None;
    }
    // A mode set brings the identity ramp back, as on the Banshee
    // (`card_set_mode`): a game's brightness lasts until its mode ends.
    toadforce_load_gamma(cpu, &IDENTITY);
    let bus = &mut cpu.bus;
    for (register, value) in [
        (regs::MODE_ENABLE, 0),
        (regs::MODE_WIDTH, width),
        (regs::MODE_HEIGHT, height),
        (regs::MODE_FORMAT, format.code()),
        (regs::MODE_PITCH, pitch),
        (regs::MODE_START, 0),
        (regs::MODE_REFRESH, TOADFORCE_REFRESH),
        (regs::MODE_ENABLE, 1),
    ] {
        bus.toadforce_register_write(register, value);
    }
    let surface = Surface {
        offset: 0,
        pitch,
        width,
        height,
        format,
    };
    let whole = CardRect {
        left: 0,
        top: 0,
        width,
        height,
    };
    let mut words = Vec::new();
    encode::fill(&mut words, &surface, &whole, 0);
    bus.toadforce_submit(&words);
    // The mode is shown from the next frame: black, and not what card
    // memory held before.
    settle(cpu);
    Some(())
}

/// A gamma ramp as Windows has it: 256 words of red, then green, then
/// blue, each value's 8 bits in the high byte.
pub type GammaRamp = [u16; 3 * 256];

/// The display's gamma ramp, which SetDeviceGammaRamp, DirectDraw's
/// gamma control and Direct3D 8's SetGammaRamp set. None where the
/// display has none: on adapters without one, and in 8-bit modes, whose
/// table is the palette.
///
/// - A ToadForce's is its `GAMMA` registers, in the card's own modes of
///   direct colour.
/// - A Banshee's or Voodoo3's is the desktop lookup table, which the
///   video processor runs 16-, 24- and 32-bit pixels through when its
///   bypass is off, as 3dfx's driver had it.
///
/// A mode set brings the identity back on both, so a ramp lasts until
/// the mode changes.
pub fn gamma_ramp(cpu: &mut Cpu) -> Option<GammaRamp> {
    let table: [u32; 256] = if cpu.bus.toadforce_direct_colour() {
        std::array::from_fn(|i| cpu.bus.toadforce_register(regs::GAMMA + 4 * i as u32))
    } else {
        let cfg = banshee_ramp_config(cpu)?;
        if cfg & card::VIDPROC_DESKTOP_CLUT_BYPASS != 0 {
            IDENTITY
        } else {
            std::array::from_fn(|i| {
                cpu.bus.voodoo_write_32(card::DAC_ADDR, i as u32);
                cpu.bus.voodoo_read_32(card::DAC_DATA)
            })
        }
    };
    let mut ramp = [0; 3 * 256];
    for (i, rgb) in table.iter().enumerate() {
        for (c, shift) in [16, 8, 0].into_iter().enumerate() {
            ramp[256 * c + i] = (rgb >> shift & 0xFF) as u16 * 0x101;
        }
    }
    Some(ramp)
}

/// Whether the display has a gamma ramp (`gamma_ramp`).
pub fn has_gamma_ramp(cpu: &Cpu) -> bool {
    cpu.bus.toadforce_direct_colour() || banshee_ramp_config(cpu).is_some()
}

/// Whether the display adapter has a gamma ramp in its modes of direct
/// colour: a ToadForce, a Banshee or a Voodoo3. Their drivers' caps say
/// so whatever the mode is (DirectDraw's DDCAPS2_PRIMARYGAMMA, Direct3D
/// 8's D3DCAPS2_FULLSCREENGAMMA), and games read those caps before they
/// set a ramp: Max Payne's Direct3D 8 driver sets none without them.
pub fn adapter_has_gamma_ramp(cpu: &Cpu) -> bool {
    cpu.bus.toadforce() || cpu.bus.banshee().is_some()
}

/// Set the display's gamma ramp (`gamma_ramp`), from the high byte of
/// each word. False where the display has none.
pub fn set_gamma_ramp(cpu: &mut Cpu, ramp: &GammaRamp) -> bool {
    let table: [u32; 256] = std::array::from_fn(|i| {
        let [r, g, b] = [ramp[i], ramp[256 + i], ramp[512 + i]].map(|v| (v >> 8) as u32);
        r << 16 | g << 8 | b
    });
    if cpu.bus.toadforce_direct_colour() {
        toadforce_load_gamma(cpu, &table);
        return true;
    }
    let Some(cfg) = banshee_ramp_config(cpu) else {
        return false;
    };
    for (i, rgb) in table.iter().enumerate() {
        cpu.bus.voodoo_write_32(card::DAC_ADDR, i as u32);
        cpu.bus.voodoo_write_32(card::DAC_DATA, *rgb);
    }
    // The identity ramp is the table bypassed, as after a mode set.
    let cfg = if table == IDENTITY {
        cfg | card::VIDPROC_DESKTOP_CLUT_BYPASS
    } else {
        cfg & !card::VIDPROC_DESKTOP_CLUT_BYPASS
    };
    cpu.bus.voodoo_write_32(card::VID_PROC_CFG, cfg);
    cpu.bus.vga.mark_dirty_full();
    true
}

/// Load `table` into a ToadForce's `GAMMA` registers. Only the entries
/// that differ are written: each is a register write of its own, which
/// runs the queued commands and redraws the screen, and a mode set or a
/// game's fade gives the whole ramp where few entries, or none, change.
fn toadforce_load_gamma(cpu: &mut Cpu, table: &[u32; 256]) {
    for (i, rgb) in table.iter().enumerate() {
        let register = regs::GAMMA + 4 * i as u32;
        if cpu.bus.toadforce_register(register) != *rgb {
            cpu.bus.toadforce_register_write(register, *rgb);
        }
    }
}

/// A Banshee's desktop video processor configuration, if its pixels go
/// through the lookup table that has the ramp (16 bits or more).
fn banshee_ramp_config(cpu: &Cpu) -> Option<u32> {
    let cfg = cpu.bus.banshee()?.reg(card::VID_PROC_CFG);
    let format = cfg >> 18 & 7;
    (format != 0 && cfg & card::VIDPROC_DESKTOP_CLUT_SEL == 0).then_some(cfg)
}

/// The VBE mode of a size and depth, the list's or one of DirectDraw's
/// own (`SIZES`), by a number no mode of the list has.
fn vbe_mode(cpu: &Cpu, w: u32, h: u32, bpp: u32) -> Option<VbeMode> {
    if ![8, 16, true_color(cpu)].contains(&bpp) {
        return None;
    }
    let adapter = *cpu.bus.vga.adapter;
    let listed = vbe::modes(adapter)
        .filter_map(|m| vbe::adapter_mode(m.number, adapter))
        .find(|m| (m.width as u32, m.height as u32, m.bpp as u32) == (w, h, bpp));
    if listed.is_some() {
        return listed;
    }
    let index = SIZES.iter().position(|&s| s == (w, h))?;
    // Small modes are shown doubled, at the timing of the doubled lines.
    let number = 0x1F0
        + index as u16 * 4
        + match bpp {
            8 => 0,
            16 => 1,
            _ => 2,
        };
    let shown = if w < 640 { h * 2 } else { h };
    Some(VbeMode {
        number,
        width: w as u16,
        height: h as u16,
        bpp: bpp as u8,
        timing: vbe::timing_for(shown as u16),
    })
}

// Video memory.

/// Read video memory from byte `offset` into `data`; what is past its end
/// reads as 0. A ToadForce reads back from its host renderer the rows
/// of a surface these bytes lie in, each read its own: code that reads
/// a rectangle a row at a time says so first (`will_read`).
pub fn read(cpu: &mut Cpu, offset: u32, data: &mut [u8]) {
    cpu.bus
        .toadforce_reading(offset as usize, data.len(), Cause::Driver);
    peek(cpu, offset, data);
}

/// Before `read`s of the `len` bytes of video memory at `offset`, a few
/// at a time (the rows of a rectangle): a ToadForce reads back what its
/// host renderer has of them at once, the rows they are in and no more.
pub fn will_read(cpu: &mut Cpu, offset: u32, len: usize) {
    cpu.bus
        .toadforce_reading(offset as usize, len, Cause::Driver);
}

/// `read` of video memory as it is, without what a ToadForce still has
/// queued to draw or its host renderer has drawn and not read back:
/// for a debugger's look, which changes nothing, and so can't have
/// the card bring its memory up to date.
pub fn peek(cpu: &Cpu, offset: u32, data: &mut [u8]) {
    if super::dosvm::read_screen(&cpu.bus.win32, offset, data) {
        return;
    }
    let size = memory_size(cpu) as usize;
    let start = (offset as usize).min(size);
    let end = (start + data.len()).min(size);
    data[end - start..].fill(0);
    let (data, len) = (&mut data[..end - start], end - start);
    if len == 0 {
        return;
    }
    match &cpu.bus.voodoo {
        Some(v) if v.banshee().is_some() => v.banshee_memory_read(start as u32, data),
        _ => cpu.bus.vbe.host_read(start, data),
    }
}

/// Have the display adapter finish what its driver gave it to draw: a
/// ToadForce runs the commands the built-in drivers queued
/// (`Bus::toadforce_submit`). `read` and `write` do it, and so do the
/// program's own writes to video memory (in the bus). What is left is
/// the program reading video memory by itself, which `api_settles`
/// sees to.
#[inline]
pub fn settle(cpu: &mut Cpu) {
    cpu.bus.toadforce_flush();
}

/// `settle`, before the program is given the address of a surface in
/// video memory (a locked surface, a DC's pixels). Nothing is read back
/// from a ToadForce's host renderer: the card answers the program's
/// reads of pixels the host has from the host's, and notes what the
/// program writes (`toadforce::gpu`). So a program that locks a surface
/// to write all of it costs no read-back.
#[inline]
pub fn expose(cpu: &mut Cpu) {
    settle(cpu);
}

/// Whether a call of the function `name` of the DLL `dll` (its file
/// name) is preceded by `settle`: whether it lets the program read
/// video memory, or is where a program expects the drawing done.
/// `stubs::call` settles before those.
///
/// A program reads video memory through DirectDraw and Direct3D 8 (a
/// locked surface, which stays readable after the call), so every call
/// of theirs settles but those of the Direct3D devices and of what they
/// draw from, which fill the queue, and Direct3D 8's present. GDI and
/// USER show windows and what is in them, but for USER's arithmetic on
/// rectangles, and OpenGL's WGL presents. Everything else leaves a
/// ToadForce's queue to grow: the devices' and OpenGL's drawing and
/// state calls, and the rest of Windows, which a program calls between
/// its draws. A device's call that reads video memory itself reads it
/// through `read`, which settles.
///
/// A Lock, an Unlock and a blit settle themselves, where they need to:
/// a Lock or Unlock of a surface in video memory, and a blit that reads
/// or writes video memory with the processor (through `read` and
/// `write`). A ToadForce's commands read and draw card memory only, so
/// the queue has nothing to do with a surface in system memory: a
/// program that locks a texture there to write it and blits it to one
/// in video memory between its draws (Nocturne, 25 times a frame) has
/// the copy queued behind the draws (`ddraw::toadforce::copy`).
///
/// A scene's end doesn't settle. On a real card EndScene hands the
/// driver's buffer to the card and returns without waiting for it, and
/// the program sees what was drawn only through a call above, which
/// settles (a Lock, a Blt, a Flip, a DC). Some programs make a scene of
/// every object: Phoenix ends 3,600 scenes a second in its menu and
/// up to 48,000 in a fight, and settling at each had the host renderer
/// draw a batch of one or two draws each time.
pub fn api_settles(dll: &str, name: &str) -> bool {
    // A present is where a program has the card catch up.
    let frame_end = name.ends_with("_Present");
    match dll {
        "GDI32.DLL" => true,
        "USER32.DLL" => !RECTANGLE_ARITHMETIC.contains(&name),
        "DDRAW.DLL" => {
            // The Direct3D device and what it draws from, which hold no
            // video memory but through the HAL.
            const DRAWING: [&str; 6] = [
                "IDirect3DDevice",
                "IDirect3DVertexBuffer",
                "IDirect3DViewport",
                "IDirect3DMaterial",
                "IDirect3DLight",
                "IDirect3DExecuteBuffer",
            ];
            const SETTLE_THEMSELVES: [&str; 4] = [
                "Surface_Lock",
                "Surface_Unlock",
                "Surface_Blt",
                "Surface_BltFast",
            ];
            let drawing = DRAWING.iter().any(|prefix| name.starts_with(prefix));
            !(drawing || SETTLE_THEMSELVES.contains(&name)) || frame_end
        }
        "D3D8.DLL" => {
            // The device, and the vertex and index buffers, whose memory
            // is the process's.
            const DRAWING: [&str; 4] = ["Device8_", "Buffer8_", "VertexBuffer8_", "IndexBuffer8_"];
            !DRAWING.iter().any(|prefix| name.starts_with(prefix)) || frame_end
        }
        "D3D9.DLL" => {
            // As D3D8's.
            const DRAWING: [&str; 4] = ["Device9_", "Buffer9_", "VertexBuffer9_", "IndexBuffer9_"];
            !DRAWING.iter().any(|prefix| name.starts_with(prefix)) || frame_end
        }
        "OPENGL32.DLL" => {
            // The pixel transfers to and from the frame buffer, and the
            // two calls that ask for the drawing to be done.
            const SETTLING: [&str; 11] = [
                "glReadPixels",
                "glCopyPixels",
                "glDrawPixels",
                "glBitmap",
                "glAccum",
                "glCopyTexImage1D",
                "glCopyTexImage2D",
                "glCopyTexSubImage1D",
                "glCopyTexSubImage2D",
                "glFinish",
                "glFlush",
            ];
            !name.starts_with("gl") || SETTLING.contains(&name)
        }
        _ => false,
    }
}

/// USER32's functions that only work on RECT and POINT structures in the
/// program's memory, and show nothing.
const RECTANGLE_ARITHMETIC: [&str; 11] = [
    "SetRect",
    "SetRectEmpty",
    "CopyRect",
    "IsRectEmpty",
    "EqualRect",
    "IntersectRect",
    "UnionRect",
    "SubtractRect",
    "OffsetRect",
    "InflateRect",
    "PtInRect",
];

/// Write `data` into video memory at byte `offset`: what is past its end
/// goes nowhere. The picture shows it.
pub fn write(cpu: &mut Cpu, offset: u32, data: &[u8]) {
    write_at(cpu, offset, data, false);
}

/// `write` into a block a driver took for itself with
/// `ddraw::display::alloc_past_queue`, which no command a ToadForce has
/// queued reads or draws: the queue goes on growing, and the commands
/// the driver queues next can read the block.
pub fn write_taken(cpu: &mut Cpu, offset: u32, data: &[u8]) {
    write_at(cpu, offset, data, true);
}

fn write_at(cpu: &mut Cpu, offset: u32, data: &[u8], taken: bool) {
    if let Some(copy) = super::dosvm::screen_copy(&mut cpu.bus.win32) {
        write_copy(copy, offset, data);
        return;
    }
    let size = memory_size(cpu) as usize;
    let start = (offset as usize).min(size);
    let end = (start + data.len()).min(size);
    if start == end {
        return;
    }
    let data = &data[..end - start];
    // Every byte of the range is written, so a ToadForce reads nothing
    // back for it.
    if taken {
        cpu.bus.toadforce_writing_taken(start, end - start);
    } else {
        cpu.bus.toadforce_writing(start, end - start);
    }
    cpu.bus.toadforce_wrote(start, end - start);
    let banshee = cpu.bus.banshee().is_some();
    let drawn = if banshee {
        Drawn::Changed
    } else {
        Drawn::Writes(data)
    };
    drew(cpu, start as u32, end as u32, data.len() as u64, drawn);
    if banshee && let Some(v) = &mut cpu.bus.voodoo {
        v.banshee_memory_write(start as u32, data);
        return;
    }
    cpu.bus.vbe.host_write(start, data);
    if cpu.bus.vbe.mode.is_some()
        && let Some((first, last)) = cpu.bus.vbe.frame_rows(start, end - start)
    {
        cpu.bus.vga.mark_dirty_rows(first, last);
    }
}

/// `write` into the copy of the desktop's memory that GDI draws into
/// while a DOS program shows a VESA mode (`dosvm::screen_copy`): what is
/// past its end goes nowhere.
fn write_copy(copy: &mut [u8], offset: u32, data: &[u8]) {
    let start = (offset as usize).min(copy.len());
    let end = (start + data.len()).min(copy.len());
    copy[start..end].copy_from_slice(&data[..end - start]);
}

/// Runs of bytes written into video memory, each as `write` writes it:
/// run `(offset, len)` takes the next `len` bytes of `data`. The
/// built-in DirectDraw's blits write their rows this way. A Banshee or
/// Voodoo3 gets them all at once (`Voodoo::banshee_memory_write_runs`)
/// and queues them behind its 3D drawing, as its 2D engine would, where
/// a `write` of each would wait for that drawing to be done.
pub fn write_runs(cpu: &mut Cpu, runs: &[(u32, usize)], data: &[u8]) {
    if cpu.bus.banshee().is_none() || super::dosvm::screen_copy(&mut cpu.bus.win32).is_some() {
        let mut from = 0;
        for &(offset, len) in runs {
            write(cpu, offset, &data[from..from + len]);
            from += len;
        }
        return;
    }
    // What is past the end of the memory goes nowhere, as with `write`.
    let size = memory_size(cpu) as usize;
    let mut kept = Vec::with_capacity(runs.len());
    // The bytes of the runs kept, once one was cut short.
    let mut cut: Option<Vec<u8>> = None;
    let mut from = 0;
    for &(offset, len) in runs {
        let start = (offset as usize).min(size);
        let end = (start + len).min(size);
        if end - start < len && cut.is_none() {
            cut = Some(data[..from].to_vec());
        }
        if let Some(bytes) = &mut cut {
            bytes.extend_from_slice(&data[from..from + (end - start)]);
        }
        from += len;
        if start == end {
            continue;
        }
        cpu.bus.toadforce_writing(start, end - start);
        cpu.bus.toadforce_wrote(start, end - start);
        drew(
            cpu,
            start as u32,
            end as u32,
            (end - start) as u64,
            Drawn::Changed,
        );
        kept.push((start as u32, end - start));
    }
    let data = cut.as_deref().unwrap_or(data);
    if let Some(v) = &mut cpu.bus.voodoo {
        v.banshee_memory_write_runs(&kept, data);
    }
}

/// The bytes of video memory the picture the display shows takes: from
/// the display start, the mode's rows. None while the adapter shows
/// none of its own modes.
pub fn shown_bytes(cpu: &Cpu) -> Option<std::ops::Range<u32>> {
    let m = mode(cpu)?;
    let start = match cpu.bus.banshee() {
        Some(b) => b.reg(card::VID_DESKTOP_START_ADDR),
        None => cpu.bus.vbe.start,
    };
    Some(start..start + m.pitch * m.height)
}

/// What a write `drew` counts did to the picture shown.
#[derive(Clone, Copy)]
enum Drawn<'a> {
    /// It is about to write these bytes, which video memory doesn't
    /// hold yet: compare them with what it holds.
    Writes(&'a [u8]),
    /// It changed the picture, or may have: no comparison can tell.
    Changed,
    /// It wrote what the picture already showed.
    Same,
}

/// The built-in Windows wrote `bytes` bytes of video memory from byte
/// `low` to before byte `high`, for the program: count those in the
/// picture shown as its writes to video memory (`Activity`), which is
/// how `cycles=auto` sees its frames. A blit to the primary surface or
/// GDI's drawing on the screen shows the frame; the copies into
/// surfaces out of sight that make it don't, as a flip of them does.
///
/// A write of what the picture already shows changes nothing in it,
/// and is no frame (`Activity::shown_write`): Star Wars: Galactic
/// Battlegrounds blits the same picture to the screen again on each
/// pass of its main loop, a few times for each picture that changed,
/// and more often the more speed it has (#2796). Card memory isn't
/// compared where a ToadForce's host renderer may have newer pixels
/// than it, and a Banshee's memory, the card's own, isn't compared:
/// those writes count as changes.
fn drew(cpu: &mut Cpu, low: u32, high: u32, bytes: u64, drawn: Drawn) {
    let Some(shown) = shown_bytes(cpu) else {
        return;
    };
    let (from, to) = (low.max(shown.start), high.min(shown.end));
    if from >= to {
        return;
    }
    let bytes = bytes.min((to - from) as u64);
    let changed = match drawn {
        Drawn::Writes(data) => {
            let (start, len) = (from as usize, (to - from) as usize);
            let at = (from - low) as usize;
            cpu.bus.toadforce_ahead_over(start, len)
                || !cpu.bus.vbe.host_holds(start, &data[at..at + len])
        }
        Drawn::Changed => true,
        Drawn::Same => false,
    };
    let at = cpu.bus.clock.icount;
    cpu.bus
        .activity
        .shown_write(at, from as u64, to as u64, bytes, changed);
}

/// `drew` for the rectangles `rects` of a picture from byte `at` of
/// video memory, `pitch` bytes a row and `bytes` a pixel: what a card,
/// or the OpenGL renderer in its own copy of the card's memory, drew
/// there past `write`. `changed` is false where the caller knows the
/// pixels were there already.
pub fn drew_rects(cpu: &mut Cpu, at: u32, pitch: u32, bytes: u32, rects: &[Rect], changed: bool) {
    let drawn = if changed { Drawn::Changed } else { Drawn::Same };
    for r in rects.iter().filter(|r| !r.is_empty()) {
        let row = |y: i32, x: i32| at + y as u32 * pitch + x as u32 * bytes;
        let len = r.width() as u64 * bytes as u64 * r.height() as u64;
        drew(
            cpu,
            row(r.top, r.left),
            row(r.bottom - 1, r.right),
            len,
            drawn,
        );
    }
}

// What the picture is.

/// Show the picture at byte `offset` of video memory: a ToadForce's
/// `FLIP` without the wait or the card's vidDesktopStartAddr, which
/// show at once, or VBE's display start, latched at the next retrace.
pub fn show(cpu: &mut Cpu, offset: u32) {
    if is_toadforce(cpu) {
        let mut words = Vec::new();
        encode::flip(&mut words, offset, false);
        cpu.bus.toadforce_submit(&words);
        // The frame is done: the card draws it and shows it now.
        settle(cpu);
        return;
    }
    if is_card(cpu) {
        // The write is a flip for `cycles=auto` (`Bus::voodoo_write`).
        cpu.bus
            .voodoo_write_32(card::VID_DESKTOP_START_ADDR, offset);
        return;
    }
    cpu.bus.vbe.start = offset;
    cpu.bus.note_display_start();
    cpu.bus.vga.mark_dirty_full();
}

/// The lines the display shows each of the mode's lines on: 2 for the
/// small modes, which are shown doubled.
pub fn line_scale(cpu: &Cpu) -> u32 {
    match cpu.bus.banshee() {
        Some(b) if b.reg(card::VID_PROC_CFG) & card::VIDPROC_HALF_MODE != 0 => 2,
        Some(_) => 1,
        None => cpu.bus.vbe.scale().max(1),
    }
}

/// The display's timing.
pub fn timing(cpu: &mut Cpu) -> CrtTiming {
    cpu.bus.vga.timing()
}

/// The colors of the 8-bit modes' 256, as COLORREFs: the DAC's, the
/// card's colour lookup table's first, or a ToadForce's `PALETTE`.
pub fn colors(cpu: &Cpu) -> Vec<u32> {
    if is_toadforce(cpu) {
        return (0..256)
            .map(|i| cpu.bus.toadforce_register(regs::PALETTE + 4 * i))
            .map(|c| (c >> 16) & 0xFF | c & 0xFF00 | (c & 0xFF) << 16)
            .collect();
    }
    if let Some(b) = cpu.bus.banshee() {
        return b.clut[..256]
            .iter()
            .map(|&c| (c >> 16) & 0xFF | c & 0xFF00 | (c & 0xFF) << 16)
            .collect();
    }
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    (0..256)
        .map(|i| {
            let p = &cpu.bus.vga.palette[i * 3..i * 3 + 3];
            let [r, g, b] = [p[0] << shift, p[1] << shift, p[2] << shift];
            r as u32 | (g as u32) << 8 | (b as u32) << 16
        })
        .collect()
}

/// Set the colors from `first` on to `colors` (COLORREFs): in the DAC,
/// through the card's dacAddr and dacData into its lookup table, or in
/// a ToadForce's `PALETTE`. Where that changes them, the picture shown
/// changes with them, whatever bytes the next blit to it writes there
/// (`Activity::recolored`). While a program owns the raw VGA, or a DOS
/// program has the screen in the Windows threads' turn
/// (`dosvm::children::keeps_screen`), the DAC holds that program's colors and
/// Windows' display driver is off. GDI's palette goes back in the DAC with
/// the desktop's mode (`set_desktop_mode`).
pub fn set_colors(cpu: &mut Cpu, first: usize, colors: &[u32]) {
    if cpu.bus.win32.raw_vga_shown() || super::dosvm::children::keeps_screen(&cpu.bus.win32) {
        return;
    }
    let before = self::colors(cpu);
    put_colors(cpu, first, colors);
    if self::colors(cpu) != before {
        cpu.bus.activity.recolored();
    }
}

fn put_colors(cpu: &mut Cpu, first: usize, colors: &[u32]) {
    let colors = &colors[..colors.len().min(256usize.saturating_sub(first))];
    if is_toadforce(cpu) {
        for (i, &c) in colors.iter().enumerate() {
            let rgb = (c & 0xFF) << 16 | c & 0xFF00 | (c >> 16) & 0xFF;
            let register = regs::PALETTE + 4 * (first + i) as u32;
            cpu.bus.toadforce_register_write(register, rgb);
        }
        return;
    }
    if is_card(cpu) {
        for (i, &c) in colors.iter().enumerate() {
            let rgb = (c & 0xFF) << 16 | c & 0xFF00 | (c >> 16) & 0xFF;
            cpu.bus.voodoo_write_32(card::DAC_ADDR, (first + i) as u32);
            cpu.bus.voodoo_write_32(card::DAC_DATA, rgb);
        }
        return;
    }
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    let vga = &mut cpu.bus.vga;
    for (i, c) in colors.iter().enumerate() {
        let rgb = [*c as u8, (*c >> 8) as u8, (*c >> 16) as u8];
        for (k, v) in rgb.iter().enumerate() {
            vga.palette[(first + i) * 3 + k] = v >> shift;
        }
    }
    vga.mark_dirty_full();
}

// The rows of the picture GDI draws on, which it works on as they are at
// 8, 16 and 32 bits a pixel, and as 32-bit pixels in a mode of 24.

/// The picture GDI draws on, at the start of video memory: the mode
/// DirectDraw set while it has the display, as GDI on Windows 95 and 98
/// draws on the primary surface in whatever mode is set, else the
/// desktop's. None while Glide has the display, where GDI's drawing
/// goes nowhere.
pub fn gdi_mode(cpu: &Cpu) -> Option<Mode> {
    if cpu.bus.win32.ddraw.display.mode.0 == 0 {
        return Some(desktop(cpu));
    }
    if super::ddraw::display::glide_picture(cpu) {
        return None;
    }
    let (width, height, bpp) = super::ddraw::display::screen_mode(cpu)?;
    let pitch = mode(cpu)
        .filter(|m| (m.width, m.height, m.bpp) == (width, height, bpp))
        .map_or(width * bpp / 8, |m| m.pitch);
    Some(Mode {
        width,
        height,
        bpp,
        pitch,
    })
}

/// The desktop's rows `top..top + rows`, as `load_rows` gives them.
pub fn load_desktop(cpu: &mut Cpu, top: u32, rows: u32) -> Vec<u8> {
    let desktop = desktop(cpu);
    load_rows(cpu, &desktop, top, rows)
}

/// The bytes `load_area` gives a pixel in a mode of `bpp` bits.
pub fn gdi_pixel_bytes(bpp: u32) -> u32 {
    if bpp == 24 { 4 } else { bpp / 8 }
}

/// The rows `top..top + rows` of the picture in `mode` at the start of
/// video memory: a byte a pixel at 8 bits, a word (5-6-5) at 16, else
/// 32-bit pixels (0x00RRGGBB).
pub fn load_rows(cpu: &mut Cpu, mode: &Mode, top: u32, rows: u32) -> Vec<u8> {
    load_area(cpu, mode, top, rows, 0, mode.width)
}

/// The pixels `left..left + cols` of the rows `top..top + rows` of the
/// picture in `mode`, as `load_rows` gives them: `cols` pixels a row.
pub fn load_area(cpu: &mut Cpu, mode: &Mode, top: u32, rows: u32, left: u32, cols: u32) -> Vec<u8> {
    let bytes = mode.bpp / 8;
    let mut raw = vec![0u8; (cols * bytes) as usize];
    let size = cols * gdi_pixel_bytes(mode.bpp) * rows;
    let mut out = Vec::with_capacity(size as usize);
    for y in top..top + rows {
        read(cpu, y * mode.pitch + left * bytes, &mut raw);
        match mode.bpp {
            24 => out.extend(
                raw.as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|&[b, g, r]| [b, g, r, 0]),
            ),
            _ => out.extend_from_slice(&raw),
        }
    }
    out
}

/// Store pixels as `load_area` gives them, `cols` a row, as the pixels
/// `left..left + cols` of the rows from `top` on of the picture in
/// `mode`: GDI's drawing on the screen.
///
/// A row that is already there isn't written again, so a repaint that
/// changes nothing marks nothing for the display to draw anew and
/// counts as no frame (`Bus::frames_drawn`). `cycles=auto` sees its
/// bytes as the same picture shown again (`drew`), which count where
/// nothing else changed: a program that repaints its still window at
/// its frame rate is at work.
pub fn store_area(cpu: &mut Cpu, mode: &Mode, top: u32, left: u32, cols: u32, data: &[u8]) {
    let row_len = (cols * gdi_pixel_bytes(mode.bpp)) as usize;
    if row_len == 0 {
        return;
    }
    let mut there = Vec::new();
    for (i, row) in data.chunks_exact(row_len).enumerate() {
        let at = (top + i as u32) * mode.pitch + left * mode.bpp / 8;
        let pixels = row.as_chunks::<4>().0.iter();
        let raw: std::borrow::Cow<[u8]> = match mode.bpp {
            24 => pixels.flat_map(|&[b, g, r, _]| [b, g, r]).collect(),
            _ => row.into(),
        };
        there.resize(raw.len(), 0);
        read(cpu, at, &mut there);
        if there[..] == raw[..] {
            rewrote(cpu, at, raw.len());
            continue;
        }
        cpu.bus.vga.gdi_changed = true;
        write(cpu, at, &raw);
    }
}

/// `write` of `len` bytes at `offset` that are there already: only
/// `drew`, for `cycles=auto`.
fn rewrote(cpu: &mut Cpu, offset: u32, len: usize) {
    let size = memory_size(cpu) as usize;
    let start = (offset as usize).min(size);
    let end = (start + len).min(size);
    if start < end {
        drew(
            cpu,
            start as u32,
            end as u32,
            (end - start) as u64,
            Drawn::Same,
        );
    }
}

/// A 5-6-5 pixel as 0x00RRGGBB, each channel widened by repeating its top
/// bits.
pub fn from_565(p: u16) -> u32 {
    let p = p as u32;
    let r = (p >> 11) & 0x1F;
    let g = (p >> 5) & 0x3F;
    let b = p & 0x1F;
    (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
}

/// 0x00RRGGBB as a 5-6-5 pixel.
pub fn to_565(v: u32) -> u16 {
    ((v >> 8) & 0xF800 | (v >> 5) & 0x07E0 | (v >> 3) & 0x001F) as u16
}

// The card's modes.

/// A mode's timing: the pixel clock in Hz, the horizontal display end,
/// sync start, sync end and total in pixels, the same for lines, and
/// whether the syncs are negative.
pub struct Timing {
    pub clock: u64,
    pub h: [u32; 4],
    pub v: [u32; 4],
    pub negative: bool,
}

/// The timing of a picture `width` x `lines` at `hz`, for a 3dfx card's
/// modes: VESA's (DMT) for the standard sizes at the rates it has them,
/// and for others the clock that gives `hz` with blanking of the
/// picture's proportions. 640x400 at 60 Hz is VGA's 70 Hz mode, as it
/// always was here.
pub fn card_timing(width: u32, lines: u32, hz: u32) -> Timing {
    let t = |clock, h, v, negative| Timing {
        clock,
        h,
        v,
        negative,
    };
    const H640: [u32; 4] = [640, 656, 752, 800];
    const H1600: [u32; 4] = [1600, 1664, 1856, 2160];
    const V1200: [u32; 4] = [1200, 1201, 1204, 1250];
    match (width, lines, hz) {
        (640, 400, 60 | 70) => t(25_175_000, H640, [400, 412, 414, 449], true),
        (640, 400, 85) => t(31_500_000, [640, 672, 736, 832], [400, 401, 404, 445], false),
        (640, 480, 60) => t(25_175_000, H640, [480, 490, 492, 525], true),
        (640, 480, 72) => t(31_500_000, [640, 664, 704, 832], [480, 489, 492, 520], true),
        (640, 480, 75) => t(31_500_000, [640, 656, 720, 840], [480, 481, 484, 500], true),
        (640, 480, 85) => t(36_000_000, [640, 696, 752, 832], [480, 481, 484, 509], true),
        (800, 600, 72) => t(50_000_000, [800, 856, 976, 1040], [600, 637, 643, 666], false),
        (800, 600, 75) => t(49_500_000, [800, 816, 896, 1056], [600, 601, 604, 625], false),
        (800, 600, 85) => t(56_250_000, [800, 832, 896, 1048], [600, 601, 604, 631], false),
        (1024, 768, 70) => t(75_000_000, [1024, 1048, 1184, 1328], [768, 771, 777, 806], true),
        (1024, 768, 75) => t(78_750_000, [1024, 1040, 1136, 1312], [768, 769, 772, 800], false),
        (1024, 768, 85) => t(94_500_000, [1024, 1072, 1168, 1376], [768, 769, 772, 808], false),
        (1280, 1024, 75) => t(
            135_000_000,
            [1280, 1296, 1440, 1688],
            [1024, 1025, 1028, 1066],
            false,
        ),
        (1280, 1024, 85) => t(
            157_500_000,
            [1280, 1344, 1504, 1728],
            [1024, 1025, 1028, 1072],
            false,
        ),
        (1600, 1200, 70) => t(189_000_000, H1600, V1200, false),
        (1600, 1200, 75) => t(202_500_000, H1600, V1200, false),
        (1600, 1200, 85) => t(229_500_000, H1600, V1200, false),
        (800, 600, 60) => t(
            40_000_000,
            [800, 840, 968, 1056],
            [600, 601, 605, 628],
            false,
        ),
        (1024, 768, 60) => t(
            65_000_000,
            [1024, 1048, 1184, 1344],
            [768, 771, 777, 806],
            true,
        ),
        (1280, 1024, 60) => t(
            108_000_000,
            [1280, 1328, 1440, 1688],
            [1024, 1025, 1028, 1066],
            false,
        ),
        (1600, 1200, 60) => t(162_000_000, H1600, V1200, false),
        _ => {
            let blank = (width / 4).next_multiple_of(8).max(64);
            let h = [
                width,
                width + blank / 4,
                width + blank / 4 + blank / 2,
                width + blank,
            ];
            let vblank = (lines / 20).max(12);
            let v = [lines, lines + 3, lines + 7, lines + vblank];
            let clock = h[3] as u64 * v[3] as u64 * hz as u64;
            t(clock, h, v, false)
        }
    }
}

/// The PLL's register value for the clock nearest `hz`: N, M and K for
/// (N + 2) / ((M + 2) * 2^K) times 14.318 MHz.
fn pll(hz: u64) -> u32 {
    let mut best = (u64::MAX, 0);
    for k in 0..4u64 {
        for m in 0..64u64 {
            // The N nearest for this M and K.
            let n2 = (hz * ((m + 2) << k) + 7_159_090) / 14_318_180;
            let n = n2.clamp(2, 257) - 2;
            let f = (n + 2) * 14_318_180 / ((m + 2) << k);
            let off = f.abs_diff(hz);
            if off < best.0 {
                best = (off, (n << 8 | m << 2 | k) as u32);
            }
        }
    }
    best.1
}

/// Set the card's extended mode `width` x `height` at `bpp`, as 3dfx's
/// driver does: the VGA's timing registers and the card's extra bits,
/// the PLL, and the video processor. Modes less than 400 pixels wide run
/// at half the clock, and those less than 300 lines high show each line
/// twice (half mode).
fn card_set_mode(cpu: &mut Cpu, width: u32, height: u32, bpp: u32, hz: u32) -> Option<()> {
    let format = match bpp {
        8 => 0,
        16 => 1,
        32 => 3,
        _ => return None,
    };
    if width == 0 || height == 0 || !width.is_multiple_of(8) || width > 1600 || height > 1200 {
        return None;
    }
    let pitch = width * bpp / 8;
    if pitch as u64 * height as u64 > card::MEMORY as u64 {
        return None;
    }
    let half = height < 300;
    let lines = if half { height * 2 } else { height };
    let narrow = width < card::NARROW_WIDTH;
    let t = if narrow {
        let t = card_timing(width * 2, lines, hz);
        Timing {
            clock: t.clock / 2,
            h: t.h.map(|x| x / 2),
            ..t
        }
    } else {
        card_timing(width, lines, hz)
    };
    let chars = t.h.map(|x| x / 8);
    let [hde, hss, hse, htotal] = chars;
    let [vde, vss, vse, vtotal] = t.v;
    // CRTC values: horizontal in characters, the totals less 5 and 2.
    let ht = htotal - 5;
    let hd = hde - 1;
    let (hbs, hbe) = (hde, htotal - 1);
    let vt = vtotal - 2;
    let vd = vde - 1;
    let (vbs, vbe) = (vde, vtotal - 1);
    let bit = |v: u32, n: u32, to: u32| ((v >> n) & 1) << to;
    let overflow = bit(vt, 8, 0)
        | bit(vd, 8, 1)
        | bit(vss, 8, 2)
        | bit(vbs, 8, 3)
        | 1 << 4
        | bit(vt, 9, 5)
        | bit(vd, 9, 6)
        | bit(vss, 9, 7);
    let crtc: [(u8, u32); 25] = [
        (0x00, ht),
        (0x01, hd),
        (0x02, hbs),
        (0x03, 0x80 | hbe & 0x1F),
        (0x04, hss),
        (0x05, (hbe & 0x20) << 2 | hse & 0x1F),
        (0x06, vt),
        (0x07, overflow),
        (0x08, 0),
        (0x09, bit(vbs, 9, 5) | 1 << 6),
        (0x0A, 0x20),
        (0x0B, 0),
        (0x0C, 0),
        (0x0D, 0),
        (0x0E, 0),
        (0x0F, 0),
        (0x10, vss),
        // The retrace's end, the vertical interrupt held off, and the
        // registers 0-7 writable.
        (0x11, vse & 0x0F | 0x20),
        (0x12, vd),
        (0x13, pitch / 8),
        (0x14, 0),
        (0x15, vbs),
        (0x16, vbe),
        (0x17, 0xC3),
        (0x18, 0xFF),
    ];
    // The card's bits 8 of the horizontal total and display end, and 10
    // of the vertical total, display end and retrace start.
    let ext_h = bit(ht, 8, 0) | bit(hd, 8, 2);
    let ext_v = bit(vt, 10, 0) | bit(vd, 10, 2) | bit(vss, 10, 6);
    let cfg = card::VIDPROC_ENABLE
        | format << 18
        | if format == 0 {
            0
        } else {
            card::VIDPROC_DESKTOP_CLUT_BYPASS
        }
        | if half { card::VIDPROC_HALF_MODE } else { 0 };
    let bus = &mut cpu.bus;
    // The video processor off while the timing changes.
    let old_cfg = bus.banshee().map_or(0, |b| b.reg(card::VID_PROC_CFG));
    bus.voodoo_write_32(card::VID_PROC_CFG, old_cfg & !card::VIDPROC_ENABLE);
    let init0 = bus.banshee().map_or(0, |b| b.reg(card::VGA_INIT0));
    bus.voodoo_write_32(
        card::VGA_INIT0,
        init0 | card::VGAINIT0_EXTENDED_SHIFT_OUT | card::VGAINIT0_DAC_8BIT,
    );
    bus.voodoo_write_32(card::PLL_CTRL0, pll(t.clock));
    bus.voodoo_write_32(card::DAC_MODE, 0);
    // The PLL's clock, colour, and the syncs' polarity.
    let misc = 0x2F | if t.negative { 0xC0 } else { 0 };
    bus.io_write(0x3C2, misc);
    // Characters of 8 pixels.
    bus.io_write(0x3C4, 0x01);
    bus.io_write(0x3C5, 0x01);
    // Registers 0-7 writable first.
    bus.io_write(0x3D4, 0x11);
    bus.io_write(0x3D5, 0x20);
    for (index, value) in crtc {
        bus.io_write(0x3D4, index);
        bus.io_write(0x3D5, value as u8);
    }
    for (index, value) in [(0x1A, ext_h), (0x1B, ext_v)] {
        bus.io_write(0x3D4, index);
        bus.io_write(0x3D5, value as u8);
    }
    bus.vga.set_fixed_timing(None);
    // BAR1 is linear over the whole memory: the tile base at its end.
    bus.voodoo_write_32(card::LFB_MEMORY_CONFIG, (card::MEMORY >> 12) as u32);
    bus.voodoo_write_32(card::VID_SCREEN_SIZE, width | height << 12);
    bus.voodoo_write_32(card::VID_DESKTOP_START_ADDR, 0);
    bus.voodoo_write_32(card::VID_DESKTOP_OVERLAY_STRIDE, pitch);
    bus.voodoo_write_32(card::VID_PROC_CFG, cfg);
    bus.vga.mark_dirty_full();
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_of_565_go_round() {
        for p in [0u16, 0xFFFF, 0xF800, 0x07E0, 0x001F, 0x1234, 0x8410] {
            assert_eq!(to_565(from_565(p)), p);
        }
        assert_eq!(from_565(0xF800), 0xFF_0000);
        assert_eq!(to_565(0x12_3456), 0x11AA);
    }

    #[test]
    fn a_toadforces_gamma_ramp_and_the_screens_gamma_show_in_direct_colour() {
        use crate::video::adapter::{Adapter, VideoSetup};
        use crate::video::{Frame, frame_size, render_screen};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        let first_pixel = |cpu: &Cpu| {
            let (width, height) = frame_size(&cpu.bus);
            let mut frame = Frame::new(width, height);
            render_screen(&mut frame, &cpu.bus);
            [frame.rgba[0], frame.rgba[1], frame.rgba[2]]
        };
        // A ramp that halves red, keeps green and inverts blue.
        let mut ramp = [0u16; 3 * 256];
        for i in 0..256 {
            ramp[i] = (i as u16 / 2) * 0x101;
            ramp[256 + i] = i as u16 * 0x101;
            ramp[512 + i] = (255 - i as u16) * 0x101;
        }
        for (bpp, pixel) in [(32, &[0x10, 0x80, 0xFF, 0][..]), (16, &[0x00, 0xF8][..])] {
            set_mode(&mut cpu, 640, 480, bpp).unwrap();
            write(&mut cpu, 0, pixel);
            let shown = first_pixel(&cpu);
            assert!(has_gamma_ramp(&cpu));
            assert_eq!(gamma_ramp(&mut cpu).map(|r| r[255]), Some(0xFFFF));
            assert!(set_gamma_ramp(&mut cpu, &ramp));
            assert_eq!(gamma_ramp(&mut cpu), Some(ramp));
            assert_eq!(cpu.bus.toadforce_register(regs::GAMMA + 4 * 255), 0x7F_FF00);
            // The screen's colours change, and card memory's don't.
            let [r, g, b] = shown;
            let expected = [r / 2, g, 255 - b];
            assert_eq!(first_pixel(&cpu), expected, "{bpp} bits");
            let mut back = vec![0; pixel.len()];
            read(&mut cpu, 0, &mut back);
            assert_eq!(back, pixel, "{bpp} bits");
        }
        // A mode set brings the identity back.
        set_mode(&mut cpu, 640, 480, 32).unwrap();
        assert_eq!(cpu.bus.toadforce_register(regs::GAMMA + 4 * 255), 0xFF_FFFF);
        // The screen's own gamma goes after the card's ramp, and changes
        // nothing a program reads.
        write(&mut cpu, 0, &[0x40, 0x40, 0x40, 0]);
        assert_eq!(first_pixel(&cpu), [0x40; 3]);
        cpu.bus.set_toadforce_gamma(Some(2.0));
        // (64 / 255)^(1 / 2) of 255 is 127.75.
        assert_eq!(first_pixel(&cpu), [0x80; 3]);
        assert!(set_gamma_ramp(&mut cpu, &ramp));
        // Red halved to 32 first, then (32 / 255)^(1 / 2) of 255 is 90.33.
        assert_eq!(first_pixel(&cpu)[0], 90);
        assert_eq!(gamma_ramp(&mut cpu), Some(ramp));
        cpu.bus.set_toadforce_gamma(None);
        set_mode(&mut cpu, 640, 480, 32).unwrap();
        // 256 colours have the palette and no ramp.
        set_mode(&mut cpu, 640, 480, 8).unwrap();
        assert!(!has_gamma_ramp(&cpu));
        assert_eq!(gamma_ramp(&mut cpu), None);
        assert!(!set_gamma_ramp(&mut cpu, &ramp));
    }

    /// The low-level Vérité keeps the bytes of 8-bit and 16-bit pixels
    /// swapped in its memory: what the driver writes has to be what the
    /// picture shows and what the program reads there, and the other way
    /// round. Written to the memory as it is, the pixels came out swapped
    /// in pairs.
    #[test]
    fn a_verites_swapped_memory_holds_what_the_driver_writes() {
        use crate::video::adapter::{Adapter, VideoSetup};
        use crate::video::{Frame, frame_size, render_screen};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::Verite,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        let settings = crate::verite::VeriteSettings {
            risc: crate::verite::Risc::Lle,
            ..Default::default()
        };
        cpu.bus.configure_verite(&settings);
        for (bpp, swap) in [(8, 3), (16, 2), (32, 0)] {
            set_mode(&mut cpu, 640, 480, bpp).unwrap();
            assert_eq!(cpu.bus.vbe.host_xor, swap, "{bpp} bits");
            // Red, then green, at 16 bits a pixel.
            let data = [0x00, 0xF8, 0xE0, 0x07, 0x1F, 0x00, 0x55];
            write(&mut cpu, 0, &data);
            let lfb = cpu.bus.vbe.lfb_base.unwrap() as usize;
            for (i, &byte) in data.iter().enumerate() {
                assert_eq!(cpu.bus.read_8(lfb + i), byte, "{bpp} bits, byte {i}");
            }
            if bpp == 16 {
                let (width, height) = frame_size(&cpu.bus);
                let mut frame = Frame::new(width, height);
                render_screen(&mut frame, &cpu.bus);
                let shown = [&frame.rgba[..3], &frame.rgba[4..7]];
                assert_eq!(shown, [[0xFF, 0, 0], [0, 0xFF, 0]]);
            }
            for i in 0..8 {
                cpu.bus.write_8(lfb + 101 + i, 0x10 + i as u8);
            }
            let mut back = [0; 8];
            read(&mut cpu, 101, &mut back);
            let program = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17];
            assert_eq!(back, program, "{bpp} bits");
            assert!(cpu.bus.vbe.host_holds(101, &program), "{bpp} bits");
            assert!(!cpu.bus.vbe.host_holds(100, &program), "{bpp} bits");
        }
    }

    #[test]
    fn a_toadforce_sets_any_size_its_memory_holds() {
        use crate::video::adapter::{Adapter, VideoSetup};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        assert!(is_toadforce(&cpu) && !is_card(&cpu));
        assert_eq!(memory_size(&cpu), 64 << 20);
        let big = set_mode(&mut cpu, 1600, 1200, 32).unwrap();
        assert_eq!((big.width, big.height, big.bpp, big.pitch), (1600, 1200, 32, 6400));
        assert_eq!(mode(&cpu), Some(big));
        // The mode is black at once: its fill doesn't wait in the queue.
        assert!(!cpu.bus.toadforce_queued());
        // What the card has no mode for leaves the one it shows, and
        // latches no error: the driver asks for nothing it can't have.
        for (w, h, bpp) in [(4097, 16, 8), (640, 480, 24), (640, 480, 15), (16, 0, 8)] {
            assert_eq!(set_mode(&mut cpu, w, h, bpp), None, "{w}x{h}x{bpp}");
        }
        assert_eq!(mode(&cpu), Some(big));
        assert_eq!(cpu.bus.toadforce_register(regs::ERROR), 0);
        let modes = crate::win32::ddraw::display::modes(&cpu);
        assert!(modes.contains(&(1600, 1200, 32)) && modes.contains(&(320, 200, 8)));
        // Colours go to the card's palette and come back.
        set_colors(&mut cpu, 254, &[0x0012_3456, 0x00AB_CDEF, 0x0011_1111]);
        assert_eq!(cpu.bus.toadforce_register(regs::PALETTE + 4 * 254), 0x56_3412);
        assert_eq!(colors(&cpu)[254..], [0x0012_3456, 0x00AB_CDEF]);
        // Text mode ends the card's mode.
        crate::interrupts::int10::set_mode(&mut cpu, 3);
        assert_eq!(mode(&cpu), None);
        assert_eq!(cpu.bus.toadforce_register(regs::MODE_ENABLE), 0);
    }

    #[test]
    fn the_direct3d_devices_draws_queue_and_what_reads_video_memory_settles() {
        // The names are the DLLs' own, so a renamed method can't drop
        // out of the lists unseen.
        let listed = |dll: &str, name: &str| {
            let d = crate::win32::stubs::DLLS
                .iter()
                .find(|d| d.name == dll)
                .unwrap();
            assert!(d.apis.iter().any(|a| a.name == name), "{dll} {name}");
            api_settles(dll, name)
        };
        for (dll, name, settles) in [
            ("DDRAW.DLL", "IDirect3DDevice7_DrawPrimitive", false),
            ("DDRAW.DLL", "IDirect3DDevice7_EndScene", false),
            ("DDRAW.DLL", "IDirect3DDevice_EndScene", false),
            ("DDRAW.DLL", "Surface_Flip", true),
            ("DDRAW.DLL", "Surface_GetDC", true),
            ("DDRAW.DLL", "Surface_GetSurfaceDesc", true),
            // These settle themselves where they need to.
            ("DDRAW.DLL", "Surface_Blt", false),
            ("DDRAW.DLL", "Surface_BltFast", false),
            ("DDRAW.DLL", "Surface_Lock", false),
            ("DDRAW.DLL", "Surface_Unlock", false),
            ("D3D8.DLL", "Device8_DrawPrimitive", false),
            ("D3D8.DLL", "Device8_SetRenderState", false),
            ("D3D8.DLL", "Buffer8_Lock", false),
            ("D3D8.DLL", "Device8_EndScene", false),
            ("D3D8.DLL", "Device8_Present", true),
            ("D3D8.DLL", "SwapChain8_Present", true),
            ("D3D8.DLL", "Surface8_LockRect", true),
            ("D3D8.DLL", "Texture8_LockRect", true),
            ("D3D9.DLL", "Device9_DrawPrimitive", false),
            ("D3D9.DLL", "Device9_Present", true),
            ("D3D9.DLL", "SwapChain9_Present", true),
            ("OPENGL32.DLL", "glVertex3f", false),
            ("OPENGL32.DLL", "glReadPixels", true),
            ("OPENGL32.DLL", "glFlush", true),
            ("OPENGL32.DLL", "wglSwapBuffers", true),
            ("GDI32.DLL", "SwapBuffers", true),
            ("KERNEL32.DLL", "GetTickCount", false),
            ("USER32.DLL", "PtInRect", false),
            ("USER32.DLL", "IntersectRect", false),
            ("USER32.DLL", "InvalidateRect", true),
            ("USER32.DLL", "GetDC", true),
        ] {
            assert_eq!(listed(dll, name), settles, "{dll} {name}");
        }
        for name in RECTANGLE_ARITHMETIC {
            assert!(!listed("USER32.DLL", name), "USER32.DLL {name}");
        }
    }

    #[test]
    fn the_cards_modes_run_at_the_rate_set() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::video::bios::install(
            &mut cpu.bus,
            crate::video::adapter::VideoSetup {
                adapter: crate::video::adapter::Adapter::Voodoo3,
                ..Default::default()
            },
        );
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        for (w, h, hz) in [
            (640, 480, 60),
            (640, 480, 72),
            (640, 480, 75),
            (800, 600, 60),
            (1024, 768, 100),
        ] {
            card_set_mode(&mut cpu, w, h, 16, hz).unwrap();
            let t = card_timing(w, h, hz);
            let want = t.clock as f64 / (t.h[3] as f64 * t.v[3] as f64);
            let got = cpu.bus.voodoo.as_ref().unwrap().refresh_hz();
            assert!((got - want).abs() < 0.1, "{w}x{h} at {hz}: {got}");
        }
    }

    #[test]
    fn the_desktop_has_24_or_32_bits_where_the_adapter_has_them() {
        use crate::config::DesktopDepth as Depth;
        use crate::video::adapter::{Adapter, VideoSetup};
        // auto, 24 and 32: 3dfx's driver has no 24-bit desktop, the
        // ViRGE's VESA BIOS no 32-bit mode, the ToadForce no 24-bit
        // format.
        for (adapter, depths) in [
            (Adapter::Voodoo3, [16, 32, 32]),
            (Adapter::S3, [32, 32, 32]),
            (Adapter::S3Virge, [24, 24, 24]),
            (Adapter::ToadForce, [32, 32, 32]),
        ] {
            let asked = [Depth::Adapter, Depth::TrueColor24, Depth::TrueColor32];
            let cases = asked
                .into_iter()
                .zip(depths)
                .chain([(Depth::Palette, 8), (Depth::HighColor, 16)]);
            for (depth, bpp) in cases {
                let mut cpu = Cpu::new(std::path::PathBuf::from("."));
                let setup = VideoSetup {
                    adapter,
                    ..Default::default()
                };
                crate::video::bios::install(&mut cpu.bus, setup);
                if adapter == Adapter::Voodoo3 {
                    cpu.bus
                        .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
                }
                cpu.bus.win32.desktop_depth = depth;
                let want = Mode {
                    width: 640,
                    height: 480,
                    bpp,
                    pitch: 640 * bpp / 8,
                };
                assert_eq!(desktop(&cpu), want, "{adapter:?} {depth:?}");
                set_desktop_mode(&mut cpu);
                assert_eq!(mode(&cpu), Some(want), "{adapter:?} {depth:?}");
            }
        }
    }

    #[test]
    fn the_pll_comes_near() {
        for hz in [25_175_000u64, 40_000_000, 65_000_000, 12_587_500] {
            let v = pll(hz) as u64;
            let (k, m, n) = (v & 3, (v >> 2) & 0x3F, (v >> 8) & 0xFF);
            let f = (n + 2) * 14_318_180 / ((m + 2) << k);
            assert!(f.abs_diff(hz) * 200 < hz, "{hz}: {f}");
        }
    }

    #[test]
    fn frames_copied_into_the_desktop_count_for_cycles_auto() {
        // Delta Force locks the primary surface on a Voodoo3 and copies
        // each frame into it itself, with MMX stores (the recompiler's
        // runs) or a dword at a time (the interpreter's writes).
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        card_set_mode(&mut cpu, 640, 480, 32, 60).unwrap();
        let bus = &mut cpu.bus;
        let screen = crate::autospeed::screen_bytes(bus);
        bus.activity
            .set_screen(screen, crate::autospeed::linear_screen(bus));
        let bar1 = card::INITIAL_BAR1 as usize;
        let screen = screen as usize;
        let gap = 100_000;
        // A frame copied with MMX stores, one a dword at a time, and one
        // into the memory after the desktop, out of sight.
        for at in (0..screen).step_by(8) {
            bus.clock.icount += 1;
            assert!(bus.write_to_voodoo(bar1 + at, &[0x55; 8]));
        }
        bus.clock.icount += gap;
        for at in (0..screen).step_by(4) {
            bus.clock.icount += 1;
            bus.write_32(bar1 + at, 0x00AA_AAAA);
        }
        bus.clock.icount += gap;
        for at in (screen..2 * screen).step_by(8) {
            bus.clock.icount += 1;
            assert!(bus.write_to_voodoo(bar1 + at, &[0x55; 8]));
        }
        // A write after them ends the last burst.
        bus.clock.icount += gap;
        bus.write_32(bar1, 0);
        assert_eq!(bus.activity.bursts, 2);
        assert_eq!(bus.activity.copies, 0);
    }
}
