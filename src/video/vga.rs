use super::crt::CrtTiming;
use crate::bus::Device;
use super::palette::{DacTable, VGA_DEFAULT_PALETTE};
use std::cell::Cell;


pub struct VgaCard {
    /// The adapter programs see (`machine`).
    pub adapter: crate::voodoo::watch::Watched<super::adapter::Adapter>,
    /// The S3 Trio64's own registers, on `Adapter::S3`.
    pub s3: super::s3::S3,
    /// The Tseng ET4000's, on `Adapter::Et4000`.
    pub et4000: super::et4000::Et4000,
    pub sequencer_index: u8,
    pub sequencer_regs: [u8; 5],
    pub graphics_index: u8,
    pub graphics_regs: [u8; 9],
    pub crtc_index: u8,
    pub crtc_regs: [u8; 25],
    pub dac_write_index: u8,
    pub dac_read_index: u8,
    pub dac_step: u8,
    pub dac_state: u8,     // 0 = write mode, 3 = read mode (readable via 0x3C7)
    pub dac_mask: u8,      // PEL (pixel) mask register, port 0x3C6 (default 0xFF)
    /// The DAC takes 8 bits per color instead of 6 (VBE function 08h).
    pub dac_8bit: bool,
    pub misc_output_reg: u8,
    /// What a 3dfx Banshee or Voodoo3 adds to the timing registers (its
    /// PLL and CR1Ah/CR1Bh), which the bus keeps up to date.
    pub svga_ext: Option<super::crt::Extension>,
    pub palette: Vec<u8>, // 256 * 3
    pub vram_graphics: Vec<u8>,
    pub vram_text: Vec<u8>,
    pub latches: Cell<[u8; 4]>,

    // Attribute Controller
    pub attribute_index: u8,
    pub attribute_regs: [u8; 21],  // 0-0xF: Palette, 0x10-0x14: Control
    pub attribute_flip_flop: bool, // false = Address, true = Data
    /// The attribute controller's mode register switched between text and
    /// graphics: the mode the registers describe takes over at the next
    /// retrace (`Bus::settle_register_mode`).
    pub mode_switched: bool,

    /// Display-latched Start Address (byte offset after byte/word scaling).
    /// Real CRTCs sample the Start Address register at vertical retrace,
    /// not on every write — so games that page-flip rapidly mid-frame don't
    /// produce tearing. The renderer reads this value; `latch_start_address`
    /// copies `crtc_regs[0x0C]/[0x0D]` here when a vertical retrace begins
    /// in emulated time (`Bus::sync_display`).
    pub latched_start_addr: usize,
    /// Display-latched Horizontal PEL Panning (Attribute register 13h).
    /// The VGA takes the register at the end of each vertical retrace,
    /// after the Start Address it latched at the retrace's start, so a
    /// program sets the Start Address during the display and the panning
    /// during the retrace, and either may be written ahead for the next
    /// frame without the picture pairing the new value with the old
    /// other (`latch_panning`). DOSBox latches the two the same way. An
    /// EGA shows the register as written (`pixel_panning`).
    pub latched_pan: u8,
    /// `CrtTiming::retrace_ends` at the last `retrace_ended`, to notice
    /// when another retrace ended.
    pan_latches: u64,

    /// The display timing the registers describe, computed when first
    /// needed after a timing register changed.
    timing_cache: Option<CrtTiming>,
    /// The last timing the registers described sensibly. Programs that
    /// reprogram the CRTC pass through nonsense on the way; the monitor
    /// keeps the old picture meanwhile.
    good_timing: CrtTiming,
    /// How many times the monitor had to sync to another frequency
    /// (`CrtTiming::resyncs_from`): the front end's power effects click
    /// and blank on each.
    pub resyncs: u32,
    /// A timing that overrides the registers, for modes whose registers
    /// the VGA doesn't model (VESA).
    fixed_timing: Option<CrtTiming>,
    /// Vertical retraces counted so far, to notice when another began.
    retraces: u64,
    /// The timing changed: restart the retrace count.
    rebase: bool,

    /// Set whenever VRAM, palette, or any VGA state that would change the
    /// rendered image is touched. The main loop uses this to skip the
    /// 640x400x3 render pass on frames where nothing moved.
    pub dirty: bool,

    /// Inclusive lower / exclusive upper screen-row bounds of the region
    /// that needs re-rendering this frame (u32::MAX: to the bottom). When
    /// `dirty_y_min >= dirty_y_max` the dirty region is empty. Sites that
    /// can't easily compute an affected row range (palette writes, mode
    /// changes, most planar VRAM writes) widen this to the full screen via
    /// `mark_dirty_full`. Text-VRAM writes, byte writes in standard mode
    /// 13h and standard mode 12h writes narrow it to the affected rows,
    /// which makes incremental drawing cheap.
    pub dirty_y_min: u32,
    pub dirty_y_max: u32,
    /// Standard VGA mode 12h address mapping, invalidated when its layout
    /// registers change.
    mode12_rows: bool,

    /// Whether the program changed the picture since the last retrace, and
    /// whether it flipped pages (the start address), for counting the
    /// frames it draws (`Bus::frames_drawn`).
    pub drawn: bool,
    pub flipped: bool,
    /// Whether the built-in Windows' DirectDraw showed a frame since the
    /// last retrace: a flip of the primary surface, a blit to it, or
    /// writes through a lock or a device context of it
    /// (`Bus::frames_drawn`).
    pub presented: bool,
    /// How many flips of the primary surface DirectDraw made since the
    /// last retrace. On a card that shows a flip at once, one made between
    /// the retrace and the picture's first line shows from that line on,
    /// and the next, which waits for it, comes before the same retrace:
    /// both are frames (`Bus::count_frame`).
    pub page_flips: u32,
    /// Whether the built-in Windows' GDI changed the picture on the
    /// screen since the last retrace: drew pixels other than those there
    /// (`Bus::frames_drawn`).
    pub gdi_changed: bool,

    /// Whether blinking characters show (the blink's phase, which the
    /// front end sets).
    blink_on: bool,

    /// The CGA's Mode Control (3D8h) and Color Select (3D9h) registers,
    /// with `machine=cga` (see cga.rs).
    pub cga_mode: u8,
    pub cga_color: u8,
    /// How the CGA's monitor shows its graphics (`composite`,
    /// `composite_era`), and the composite decoder for the Mode Control
    /// register's colour burst, while one is needed (see composite.rs).
    pub composite: super::composite::CompositeSettings,
    pub(super) composite_decoder: Option<Box<super::composite::Decoder>>,

    /// The Tandy's and PCjr's video gate array (see tandy.rs); Mode
    /// Control and Color Select are `cga_mode` and `cga_color`.
    pub tandy: super::tandy::GateArray,

    /// The EGA's configuration switches (SW1-SW4, bits 0-3), which Input
    /// Status 0 (3C2h) reads one at a time.
    pub switches: u8,

    /// The Hercules card's Mode Control (3B8h) and Configuration Switch
    /// (3BFh) registers, with `machine=hercules` (see hercules.rs).
    pub herc_mode: u8,
    pub herc_config: u8,

    /// A monochrome monitor on the adapter (see `VideoSetup`).
    pub mono_monitor: bool,

    /// Whether plane 2 holds the font the text modes draw with, as on an
    /// EGA or VGA: the BIOS loaded one there (a mode set, INT 10h AH=11h),
    /// so the characters' glyphs are what the planes have, a program's own
    /// included. Without, the text modes draw with the ROM's fonts: a state
    /// saved before rust-dos kept the font there, or a mode set the BIOS
    /// made under a booted system's V86 monitor (Windows, which keeps the
    /// planes itself, or EMM386).
    pub font_loaded: bool,
}

/// The memory text and CGA modes show: 32 KB at B8000h (or B0000h for a
/// monochrome mode), and 64 KB for the Hercules card's two pages.
pub const TEXT_VRAM_SIZE: usize = 64 * 1024;
/// The part of planes 0 and 1 that is an EGA's or VGA's text memory (see
/// `Vga::plane_index`): the 32 KB at B8000h.
const TEXT_PLANE_SIZE: usize = 0x4000;

/// The ports of the VGA with its CRTC at 3D4h (Miscellaneous Output bit 0
/// set, a colour mode) and at 3B4h (a monochrome mode). The other CRTC
/// isn't there: a VGA decodes only one, and programs probe for a second
/// display adapter at the other.
const COLOR_PORTS: &[u16] = &[
    0x3C0, 0x3C1, 0x3C2, 0x3C3, 0x3C4, 0x3C5, 0x3C6, 0x3C7, 0x3C8, 0x3C9, 0x3CC, 0x3CE, 0x3CF, 0x3D4, 0x3D5, 0x3DA,
];
const MONO_PORTS: &[u16] = &[
    0x3B4, 0x3B5, 0x3BA, 0x3C0, 0x3C1, 0x3C2, 0x3C3, 0x3C4, 0x3C5, 0x3C6, 0x3C7, 0x3C8, 0x3C9, 0x3CC, 0x3CE, 0x3CF,
];
/// The EGA's: no DAC, and nothing to read the Miscellaneous Output register
/// or the attribute controller back.
const EGA_COLOR_PORTS: &[u16] = &[0x3C0, 0x3C2, 0x3C4, 0x3C5, 0x3CE, 0x3CF, 0x3D4, 0x3D5, 0x3DA];
const EGA_MONO_PORTS: &[u16] = &[0x3B4, 0x3B5, 0x3BA, 0x3C0, 0x3C2, 0x3C4, 0x3C5, 0x3CE, 0x3CF];

impl Default for VgaCard {
    fn default() -> Self {
        Self::new()
    }
}

impl VgaCard {
    pub fn new() -> Self {
        let mut vga = Self {
            adapter: crate::voodoo::watch::Watched::new(super::adapter::Adapter::default()),
            s3: super::s3::S3::new(),
            et4000: super::et4000::Et4000::new(),
            sequencer_index: 0,
            sequencer_regs: [0; 5],
            graphics_index: 0,
            graphics_regs: [0; 9],
            crtc_index: 0,
            crtc_regs: [0; 25],
            dac_write_index: 0,
            dac_read_index: 0,
            dac_step: 0,
            dac_state: 0,
            dac_mask: 0xFF,
            dac_8bit: false,
            svga_ext: None,
            misc_output_reg: 0,
            palette: VGA_DEFAULT_PALETTE.to_vec(),
            vram_graphics: vec![0; 256 * 1024], // 256KB (4 Planes x 64KB)
            vram_text: vec![0; TEXT_VRAM_SIZE],
            latches: Cell::new([0; 4]),
            attribute_index: 0,
            attribute_regs: [0; 21],
            attribute_flip_flop: false,
            mode_switched: false,
            latched_start_addr: 0,
            latched_pan: 0,
            pan_latches: 0,
            timing_cache: None,
            good_timing: CrtTiming::VGA_400,
            resyncs: 0,
            fixed_timing: None,
            retraces: 0,
            rebase: true,
            dirty: true,
            dirty_y_min: 0,
            dirty_y_max: u32::MAX,
            mode12_rows: false,
            drawn: false,
            flipped: false,
            presented: false,
            page_flips: 0,
            gdi_changed: false,
            blink_on: true,
            cga_mode: 0x29,
            cga_color: 0x30,
            composite: super::composite::CompositeSettings::default(),
            composite_decoder: None,
            tandy: super::tandy::GateArray::default(),
            switches: 0b0110,
            herc_mode: 0x29,
            herc_config: 0,
            mono_monitor: false,
            font_loaded: false,
        };
        // The BIOS starts in 80x25 color text mode.
        vga.set_video_mode(super::VideoMode::Text80x25Color);
        vga
    }

    /// The size of each of the four planes: 64 KB on a VGA, 256 KB on a
    /// card with 1 MB.
    #[inline]
    pub fn plane_size(&self) -> usize {
        self.vram_graphics.len() / 4
    }

    /// Where character map `map` (0-7) starts in plane 2: maps 0-3 at
    /// 16 KB apart, and on a VGA maps 4-7 8 KB after each of them.
    fn font_map_offset(&self, map: u8) -> usize {
        let low = (map & 3) as usize * 0x4000;
        if self.adapter.vga_bios() {
            low + (map >> 2 & 1) as usize * 0x2000
        } else {
            low
        }
    }

    /// Where in plane 2 the fonts of the characters with attribute bit 3
    /// clear and set start, as Character Map Select (SR03) picks them:
    /// map B in bits 0, 1 and 4, map A in bits 2, 3 and 5. The two are
    /// the same font unless a program asks for 512 characters.
    pub fn char_maps(&self) -> [usize; 2] {
        let select = self.sequencer_regs[0x03];
        let b = (select & 3) | (select >> 2 & 4);
        let a = (select >> 2 & 3) | (select >> 3 & 4);
        [self.font_map_offset(b), self.font_map_offset(a)]
    }

    /// Row `row` (0-31) of character `ch`'s glyph in the font at `map` in
    /// plane 2 (see `char_maps`): 32 bytes a character.
    #[inline]
    pub fn font_row(&self, map: usize, ch: u8, row: usize) -> u8 {
        let size = self.plane_size();
        self.vram_graphics[2 * size + ((map + ch as usize * 32 + row) & (size - 1))]
    }

    /// Load `glyphs`, `height` bytes each, into character map `map` from
    /// character `first` on, as the BIOS does through the planes: the
    /// rows of each character past `height` stay as they are. The text
    /// modes draw with plane 2's font from then on.
    pub fn load_font(&mut self, map: u8, first: usize, height: usize, glyphs: &[u8]) {
        if height == 0 {
            return;
        }
        let (start, size) = (self.font_map_offset(map), self.plane_size());
        let plane = &mut self.vram_graphics[2 * size..3 * size];
        for (i, glyph) in glyphs
            .chunks_exact(height)
            .enumerate()
            .take(256usize.saturating_sub(first))
        {
            let at = start + (first + i) * 32;
            for (row, &bits) in glyph.iter().take(32).enumerate() {
                plane[(at + row) & (size - 1)] = bits;
            }
        }
        self.font_loaded = true;
        self.mark_dirty_full();
    }

    /// The registers were set from outside the ports (a DOS box's display
    /// put back): mode 12h's rows no longer follow from the last mode set.
    pub(crate) fn forget_layout(&mut self) {
        self.mode12_rows = false;
    }

    /// Give the card four planes of `plane_size` bytes (a power of two),
    /// cleared.
    pub fn set_memory(&mut self, plane_size: usize) {
        self.mode12_rows = false;
        self.vram_graphics = vec![0; plane_size * 4];
        self.font_loaded = false;
    }

    /// Whether a VGA's picture is turned off: the sequencer's Clocking Mode
    /// register (SR01) bit 5, Screen Off, which the VGA has and the EGA
    /// doesn't. The VGA then sends no video data, and the screen is black,
    /// border included, until the bit clears.
    pub fn screen_off(&self) -> bool {
        self.adapter.vga_bios() && self.sequencer_regs[0x01] & 0x20 != 0
    }

    /// Mark the entire screen as needing re-rendering. Use for state changes
    /// (palette, mode, attribute regs, latched start address) where computing
    /// an affected row range would be more work than just repainting.
    #[inline]
    pub fn mark_dirty_full(&mut self) {
        self.drawn = true;
        self.request_repaint();
    }

    /// Rebuild the whole host image. Only the guest can change whether
    /// it has a draw waiting for the next retrace.
    #[inline]
    pub fn request_repaint(&mut self) {
        self.dirty = true;
        self.dirty_y_min = 0;
        self.dirty_y_max = u32::MAX;
    }

    /// Widen the dirty range to include `[y_start, y_end)` (screen rows).
    /// Caller is responsible for clipping to SCREEN_HEIGHT.
    #[inline]
    pub fn mark_dirty_rows(&mut self, y_start: u32, y_end: u32) {
        if y_end <= y_start {
            return;
        }
        self.dirty = true;
        self.drawn = true;
        if self.dirty_y_min > y_start {
            self.dirty_y_min = y_start;
        }
        if self.dirty_y_max < y_end {
            self.dirty_y_max = y_end;
        }
    }

    /// Reset after rendering. The empty range encodes "nothing dirty" as
    /// `dirty_y_min == u32::MAX, dirty_y_max == 0` so the next
    /// `mark_dirty_rows` widens correctly from a clean slate.
    #[inline]
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
        self.dirty_y_min = u32::MAX;
        self.dirty_y_max = 0;
    }

    pub fn get_rgb(&self, index: u8) -> (u8, u8, u8) {
        let base = (index as usize) * 3;
        if base + 2 < self.palette.len() {
            // A 6-bit DAC's values (0-63) shifted to 8 bits: 0-252.
            let shift = if self.dac_8bit { 0 } else { 2 };
            let r = self.palette[base] << shift;
            let g = self.palette[base + 1] << shift;
            let b = self.palette[base + 2] << shift;
            (r, g, b)
        } else {
            (0, 0, 0)
        }
    }

    /// The adapter and the monitor programs see.
    pub fn setup(&self) -> super::adapter::VideoSetup {
        super::adapter::VideoSetup { adapter: *self.adapter, mono_monitor: self.mono_monitor }
    }

    /// Sum DAC entries `range` to shades of grey, 30% red, 59% green and
    /// 11% blue, as the VGA BIOS does for a monochrome monitor, which shows
    /// only how bright a colour is.
    pub fn sum_to_gray(&mut self, range: std::ops::Range<usize>) {
        let max = self.dac_value_mask();
        for entry in range.filter(|&i| i < 256) {
            let rgb = &mut self.palette[entry * 3..entry * 3 + 3];
            let gray = ((rgb[0] as u32 * 30 + rgb[1] as u32 * 59 + rgb[2] as u32 * 11 + 50) / 100) as u8;
            rgb.fill(gray.min(max));
        }
        self.mark_dirty_full();
    }

    /// The DAC entry a palette register's value (`attribute_regs[0..16]`)
    /// selects: its six bits, and the two or four above them from the
    /// Color Select register (14h), as Attribute Mode Control bit 7 says.
    /// The PEL mask applies on the way into the DAC.
    pub fn dac_index(&self, palette_value: u8) -> u8 {
        let color_select = self.attribute_regs[0x14];
        let index = if self.attribute_regs[0x10] & 0x80 != 0 {
            (palette_value & 0x0F) | (color_select & 0x0F) << 4
        } else {
            (palette_value & 0x3F) | (color_select & 0x0C) << 4
        };
        index & self.dac_mask
    }

    /// The colour of attribute (pixel or character colour) `attr`, 0-15,
    /// through the palette registers and the DAC. An EGA has no DAC: its
    /// palette registers drive the monitor, which in the 200-line modes
    /// (positive vertical sync, Miscellaneous Output bit 7 clear) takes
    /// RGB and intensity, and in the 350-line ones rgbRGB.
    pub fn attribute_rgb(&self, attr: u8) -> (u8, u8, u8) {
        let value = self.attribute_regs[(attr & 0x0F) as usize];
        if self.adapter == super::adapter::Adapter::Ega {
            let monitor = match self.misc_output_reg {
                _ if self.mono_monitor => DacTable::Mono,
                misc if misc & 0x80 == 0 => DacTable::Cga,
                _ => DacTable::Ega,
            };
            let [r, g, b] = monitor.color(value & 0x3F);
            return (r << 2 | r >> 4, g << 2 | g >> 4, b << 2 | b >> 4);
        }
        self.get_rgb(self.dac_index(value))
    }

    /// Whether the card answers at A0000h-AFFFFh, its graphics window. An
    /// EGA or VGA decodes the addresses the Graphics Controller's
    /// Miscellaneous register (GR06) maps its memory at: A0000h for 128 KB
    /// or 64 KB (Memory Map Select 00b and 01b), B0000h or B8000h for 32 KB
    /// (10b and 11b, the text modes'). Outside them the processor reaches
    /// no memory of the card: reads find the open bus, and writes go
    /// nowhere. The other adapters keep the window as they had it.
    pub fn maps_graphics_window(&self) -> bool {
        !self.adapter.ega_bios() || self.graphics_regs[0x06] & 0x08 == 0
    }

    /// Where the text and CGA modes' memory is, how big the window onto it
    /// is, and where the memory wraps (a mask): 32 KB at B8000h, or at
    /// B0000h when the Graphics Miscellaneous register maps memory there
    /// (the monochrome text mode 7). The CGA's 16 KB show twice.
    pub fn text_window(&self) -> (usize, usize, usize) {
        match *self.adapter {
            super::adapter::Adapter::Cga | super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => {
                return (0xB8000, 0x8000, 0x3FFF);
            }
            super::adapter::Adapter::Hercules => return self.herc_window(),
            _ => {}
        }
        let base = if self.graphics_regs[0x06] & 0x0C == 0x08 { 0xB0000 } else { 0xB8000 };
        (base, 0x8000, 0x7FFF)
    }

    /// `text_window` while the card answers there: always on the CGA,
    /// Tandy, PCjr and Hercules, and on an EGA or VGA only while GR06's
    /// Memory Map Select maps the memory at B0000h (10b) or B8000h (11b).
    #[inline]
    pub fn decoded_text_window(&self) -> Option<(usize, usize, usize)> {
        if !self.adapter.ega_bios() {
            return Some(self.text_window());
        }
        match self.graphics_regs[0x06] & 0x0C {
            0x08 => Some((0xB0000, 0x8000, 0x7FFF)),
            0x0C => Some((0xB8000, 0x8000, 0x7FFF)),
            _ => None,
        }
    }

    /// Whether GR06 maps an EGA's or VGA's memory at A0000h-BFFFFh, 128 KB
    /// (Memory Map Select 00b): B0000h-BFFFFh reach the planes from offset
    /// 10000h on, as the window from A0000h goes on.
    pub fn maps_128k(&self) -> bool {
        self.adapter.ega_bios() && self.graphics_regs[0x06] & 0x0C == 0
    }

    /// Whether attribute bit 7 makes characters blink rather than select
    /// the bright background colours (Attribute Mode Control bit 3, in a
    /// text mode; the CGA's Mode Control bit 5).
    pub fn blinks(&self) -> bool {
        match *self.adapter {
            super::adapter::Adapter::Cga => return self.cga_mode & 0x22 == 0x20,
            super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => return self.gate_array_blinks(),
            super::adapter::Adapter::Hercules => return self.herc_mode & 0x22 == 0x20,
            _ => {}
        }
        let mode = self.attribute_regs[0x10];
        mode & 0x01 == 0 && mode & 0x08 != 0
    }

    /// Whether blinking characters show now.
    pub fn blink_on(&self) -> bool {
        self.blink_on
    }

    /// Set the blink's phase, as the front end's clock has it. The screen
    /// repaints where characters blink.
    pub fn set_blink(&mut self, on: bool) {
        if on != self.blink_on {
            self.blink_on = on;
            if self.blinks() {
                self.request_repaint();
            }
        }
    }

    /// Whether the card answers at `port`.
    pub fn decodes(&self, port: u16) -> bool {
        self.ports().contains(&port)
    }

    /// The bits of a DAC color value the DAC keeps.
    pub fn dac_value_mask(&self) -> u8 {
        if self.dac_8bit { 0xFF } else { 0x3F }
    }

    /// The mode the registers were programmed for when that differs from
    /// what the BIOS set: 256 colors (Graphics Mode register bit 6) on a
    /// color CRTC is mode 13h or one of its unchained "mode X" variants,
    /// whichever mode the program started from. Some games start from mode
    /// 12h for its 480-line timing and switch to 256 colors themselves.
    /// The mode the registers describe, as far as the renderer tells modes
    /// apart: text or graphics by the attribute controller, the 256-colour
    /// and CGA modes by the graphics controller, and the planar ones by the
    /// lines shown.
    pub fn register_mode(&self) -> Option<super::VideoMode> {
        use super::VideoMode;
        if !self.adapter.ega_bios() {
            return None;
        }
        let crtc = &self.crtc_regs;
        let narrow = crtc[0x01] < 40;
        if self.attribute_regs[0x10] & 0x01 == 0 {
            return Some(match (self.misc_output_reg & 0x01 != 0, narrow) {
                (false, _) => VideoMode::Mono80x25,
                (true, true) => VideoMode::Text40x25Color,
                (true, false) => VideoMode::Text80x25Color,
            });
        }
        let (mode, map) = (self.graphics_regs[0x05], (self.graphics_regs[0x06] >> 2) & 0x03);
        if mode & 0x40 != 0 {
            return Some(VideoMode::Graphics320x200);
        }
        if map == 0x03 {
            return Some(if mode & 0x20 != 0 { VideoMode::Cga320x200Color } else { VideoMode::Cga640x200 });
        }
        let end = crtc[0x12] as u32 | (crtc[0x07] as u32 & 0x02) << 7 | (crtc[0x07] as u32 & 0x40) << 3;
        let scan = ((crtc[0x09] & 0x1F) as u32 + 1) << (crtc[0x09] >> 7);
        Some(match (end + 1) / scan {
            480.. => VideoMode::Vga640x480,
            350 => VideoMode::Ega640x350,
            _ if narrow => VideoMode::Ega320x200,
            _ => VideoMode::Ega640x200,
        })
    }

    pub fn check_video_mode(&self) -> Option<super::VideoMode> {
        if !self.adapter.vga_bios() {
            return None;
        }
        let is_256_color = self.graphics_regs[0x05] & 0x40 != 0;
        let is_color = self.misc_output_reg & 0x01 != 0;
        (is_color && is_256_color).then_some(super::VideoMode::Graphics320x200)
    }

    pub fn read_graphics(&self, offset: usize) -> u8 {
        // Mode 13h Check (Chain 4)
        let seq_mem_mode = self.sequencer_regs[0x04];
        let chain4 = (seq_mem_mode & 0x08) != 0;
        // Sequencer Memory Mode bit 2 is "Odd/Even Disable": 1 = sequential
        // (the standard setup for graphics modes), 0 = odd/even mapping
        // (text modes). Bit 1 is Extended Memory — a totally different thing.
        // Our earlier code checked bit 1, which silently put mode 0Dh into
        // odd/even mode (because 256 KB VRAM is enabled) and halved every
        // plane offset, tiling each drawn scanline horizontally.
        let odd_even = (seq_mem_mode & 0x04) == 0;

        // Latch Loading & Offset Calculation
        let plane_offset = if chain4 {
            offset >> 2
        } else if odd_even {
            offset >> 1
        } else {
            offset
        };

        let mut new_latches = [0u8; 4];
        for (p, latch) in new_latches.iter_mut().enumerate() {
            *latch = self.plane_byte(p, plane_offset).unwrap_or(0);
        }
        self.latches.set(new_latches);

        // Read mode 1 (GR05 bit 3): a bit for each of the byte's pixels,
        // set where its colour matches Color Compare (GR02) in the planes
        // Color Don't Care (GR07) selects.
        if !chain4 && self.graphics_regs[0x05] & 0x08 != 0 {
            let compare = self.graphics_regs[0x02];
            let care = self.graphics_regs[0x07];
            return (0..4).filter(|p| care >> p & 1 != 0).fold(0xFF, |result, p| {
                let want = if compare >> p & 1 != 0 { 0xFF } else { 0x00 };
                result & !(new_latches[p] ^ want)
            });
        }

        let read_map = (self.graphics_regs[0x04] & 0x03) as usize;
        let plane = if chain4 {
            offset & 3
        } else if odd_even {
            // In odd/even mode the address's low bit picks the even or odd
            // plane of the pair Read Map Select names, as it does for
            // writes: a text screen read at A0000h has its attributes at
            // the odd addresses.
            (read_map & 0x02) | (offset & 1)
        } else {
            read_map
        };
        self.plane_byte(plane, plane_offset).unwrap_or(0xFF)
    }

    /// Where the byte of plane `plane` at `offset` in it is kept: in the
    /// text modes' memory (`vram_text`, where the processor sees a
    /// character and its attribute after each other) for the first 16 KB
    /// of planes 0 and 1, which hold them, while the attribute controller
    /// shows text; in the planes otherwise. Windows' VDD saves and
    /// restores a machine's text screen through the planes so.
    #[inline]
    fn plane_index(&self, plane: usize, offset: usize) -> Option<(bool, usize)> {
        if plane < 2 && offset < TEXT_PLANE_SIZE && self.text_in_planes() {
            return Some((true, offset * 2 + plane));
        }
        let size = self.plane_size();
        Some((false, plane * size + (offset & (size - 1))))
    }

    fn plane_byte(&self, plane: usize, offset: usize) -> Option<u8> {
        self.plane_index(plane, offset).map(|(text, i)| if text { self.vram_text[i] } else { self.vram_graphics[i] })
    }

    fn set_plane_byte(&mut self, plane: usize, offset: usize, value: u8) {
        match self.plane_index(plane, offset) {
            Some((true, i)) => self.vram_text[i] = value,
            Some((false, i)) => self.vram_graphics[i] = value,
            None => {}
        }
    }

    /// Whether planes 0 and 1 are the text modes' memory now: the
    /// attribute controller shows text, on an EGA or VGA.
    #[inline]
    fn text_in_planes(&self) -> bool {
        self.attribute_regs[0x10] & 0x01 == 0 && self.adapter.ega_bios()
    }

    /// The attribute controller switched between text and graphics: what
    /// planes 0 and 1 held is where the other kind of mode finds it, as on
    /// a VGA, whose memory the two share.
    fn move_text_planes(&mut self, to_text: bool) {
        if !self.adapter.ega_bios() {
            return;
        }
        for offset in 0..TEXT_PLANE_SIZE {
            for plane in 0..2 {
                let (text, graphics) = (offset * 2 + plane, plane * self.plane_size() + offset);
                if to_text {
                    self.vram_text[text] = self.vram_graphics[graphics];
                } else {
                    self.vram_graphics[graphics] = self.vram_text[text];
                }
            }
        }
    }

    /// Whether a write to the graphics window is a plain one now: write
    /// mode 0 without set/reset, rotation or a logical operation, of all
    /// bits, which puts the byte into each plane written (see
    /// `write_graphics`).
    pub fn plain_writes(&self) -> bool {
        let g = &self.graphics_regs;
        g[0x05] & 0x03 == 0 && g[0x01] & 0x0F == 0 && g[0x03] == 0 && g[0x08] == 0xFF
    }

    /// `write_graphics` of `len` bytes from `offset` on, byte `i` being
    /// `byte(i)`, where the writes are plain (`plain_writes`): each into
    /// the planes the sequencer maps it to, with the registers looked at
    /// once.
    pub fn write_plain_run(&mut self, offset: usize, len: usize, byte: impl Fn(usize) -> u8) {
        debug_assert!(self.plain_writes());
        let seq_mem_mode = self.sequencer_regs[0x04];
        let chain4 = (seq_mem_mode & 0x08) != 0;
        let odd_even = (seq_mem_mode & 0x04) == 0;
        let map_mask = self.sequencer_regs[0x02] & 0x0F;
        if !self.text_in_planes() && (chain4 || !odd_even) {
            // The graphics planes alone (see `plane_index`): chain 4's byte
            // o into plane o & 3 at o >> 2, else each byte into the planes
            // of the map mask.
            let size = self.plane_size();
            let mask = size - 1;
            let planes = &mut self.vram_graphics;
            if chain4 {
                // Whole groups of four (from a multiple of 4) at one index
                // of each plane, the bytes before and after one by one.
                let one = |planes: &mut [u8], i: usize| {
                    let at = offset + i;
                    planes[(at & 3) * size + ((at >> 2) & mask)] = byte(i);
                };
                let head = ((4 - offset % 4) % 4).min(len);
                for i in 0..head {
                    one(planes, i);
                }
                let groups = (len - head) / 4;
                let first = (offset + head) >> 2;
                let (p0, rest) = planes.split_at_mut(size);
                let (p1, rest) = rest.split_at_mut(size);
                let (p2, p3) = rest.split_at_mut(size);
                for g in 0..groups {
                    let (idx, i) = ((first + g) & mask, head + 4 * g);
                    p0[idx] = byte(i);
                    p1[idx] = byte(i + 1);
                    p2[idx] = byte(i + 2);
                    p3[idx] = byte(i + 3);
                }
                for i in head + 4 * groups..len {
                    one(planes, i);
                }
            } else {
                for i in 0..len {
                    let (at, value) = ((offset + i) & mask, byte(i));
                    for p in 0..4 {
                        if map_mask & (1 << p) != 0 {
                            planes[p * size + at] = value;
                        }
                    }
                }
            }
            if len > 0 {
                self.mark_dirty_full();
            }
            return;
        }
        for i in 0..len {
            let at = offset + i;
            let (plane_offset, planes) = if chain4 {
                (at >> 2, 1u8 << (at & 3))
            } else if odd_even {
                (at >> 1, map_mask & if at & 1 == 0 { 0x05 } else { 0x0A })
            } else {
                (at, map_mask)
            };
            let value = byte(i);
            for p in 0..4 {
                if planes & (1 << p) != 0 {
                    self.set_plane_byte(p, plane_offset, value);
                }
            }
        }
        if len > 0 {
            self.mark_dirty_full();
        }
    }

    /// `write_graphics` of the low `size` bytes of `value` at `offset` and
    /// on, where it is the plain write of each into the planes the map
    /// mask selects: the memory in planes one after the other (not chain
    /// 4, not odd/even), write mode 0 without set/reset, rotation, a
    /// logical operation or a bit mask, as mode X programs draw (Doom
    /// writes every pixel so). False, with nothing written, where it isn't.
    #[inline]
    /// Where every write in the graphics window is a plain one into the
    /// planes (see `write_planes_plainly`) wherever it falls: the planes
    /// the map mask selects, the planes' memory and a plane's size, which
    /// is at least the window's 64 KB. None where not.
    #[cfg_attr(not(dynrec), allow(dead_code))]
    pub fn plain_planes(&mut self) -> Option<(u8, *mut u8, usize)> {
        if self.sequencer_regs[0x04] & 0x0C != 0x04 || !self.plain_writes() {
            return None;
        }
        let planes = self.sequencer_regs[0x02] & 0x0F;
        let plane_size = self.plane_size();
        if plane_size < 0x10000 || (planes & 0x03 != 0 && self.text_in_planes()) {
            return None;
        }
        Some((planes, self.vram_graphics.as_mut_ptr(), plane_size))
    }

    pub fn write_planes_plainly(&mut self, offset: usize, value: u32, size: usize) -> bool {
        // Chain 4 off and odd/even off (sequencer memory mode bits 3, 2).
        if self.sequencer_regs[0x04] & 0x0C != 0x04 || !self.plain_writes() {
            return false;
        }
        let planes = self.sequencer_regs[0x02] & 0x0F;
        if offset < TEXT_PLANE_SIZE && planes & 0x03 != 0 && self.text_in_planes() {
            return false;
        }
        let plane_size = self.plane_size();
        for i in 0..size {
            let at = (offset + i) & (plane_size - 1);
            let byte = (value >> (8 * i)) as u8;
            for p in 0..4 {
                if planes & 1 << p != 0 {
                    self.vram_graphics[p * plane_size + at] = byte;
                }
            }
            self.mark_graphics_write(at);
        }
        true
    }

    /// Mark one changed planar byte. Standard 640x480 VGA addressing maps
    /// each byte directly to a scanline; other layouts keep the conservative
    /// full-screen invalidation.
    fn mark_graphics_write(&mut self, offset: usize) {
        if !self.mode12_rows {
            self.mark_dirty_full();
            return;
        }
        let relative = (offset & 0xFFFF).wrapping_sub(self.latched_start_addr & 0xFFFF) & 0xFFFF;
        if relative < 80 * 480 {
            let row = (relative / 80) as u32;
            self.mark_dirty_rows(row, row + 1);
        }
    }

    pub fn write_graphics(&mut self, offset: usize, value: u8) {
        self.write_graphics_with_rows(offset, value, None);
    }

    /// Write a graphics byte, marking only known affected output rows.
    /// `rows` is safe only when the caller can prove the current scanout
    /// maps this write to those rows; otherwise use `write_graphics`.
    pub(crate) fn write_graphics_with_rows(
        &mut self,
        offset: usize,
        value: u8,
        rows: Option<(u32, u32)>,
    ) {
        let seq_mem_mode = self.sequencer_regs[0x04];
        let chain4 = (seq_mem_mode & 0x08) != 0;
        // Sequencer Memory Mode bit 2 is "Odd/Even Disable": 1 = sequential
        // (the standard setup for graphics modes), 0 = odd/even mapping
        // (text modes). Bit 1 is Extended Memory — a totally different thing.
        // Our earlier code checked bit 1, which silently put mode 0Dh into
        // odd/even mode (because 256 KB VRAM is enabled) and halved every
        // plane offset, tiling each drawn scanline horizontally.
        let odd_even = (seq_mem_mode & 0x04) == 0;

        let plane_offset = if chain4 {
            offset >> 2
        } else if odd_even {
            offset >> 1
        } else {
            offset
        };

        let mut planes_to_write = if chain4 {
            1u8 << (offset & 3)
        } else {
            self.sequencer_regs[0x02] & 0x0F
        };

        if odd_even && !chain4 {
            if (offset & 1) == 0 {
                planes_to_write &= 0x05;
            } else {
                planes_to_write &= 0x0A;
            }
        }

        // The plain write of write mode 0, without set/reset, rotation or a
        // logical operation, of all bits (as mode 13h and mode X draw): the
        // byte into each plane written.
        let g = &self.graphics_regs;
        if g[0x05] & 0x03 == 0 && g[0x01] & 0x0F == 0 && g[0x03] == 0 && g[0x08] == 0xFF {
            for p in 0..4 {
                if planes_to_write & (1 << p) != 0 {
                    self.set_plane_byte(p, plane_offset, value);
                }
            }
            self.mark_graphics_dirty(rows, plane_offset);
            return;
        }

        let mode_reg = self.graphics_regs[0x05];
        let write_mode = mode_reg & 0x03;
        let set_reset = self.graphics_regs[0x00] & 0x0F;
        let enable_sr = self.graphics_regs[0x01] & 0x0F;
        let data_rotate = self.graphics_regs[0x03];
        let rotate_count = data_rotate & 0x07;
        let logical_op = (data_rotate >> 3) & 0x03;
        let bit_mask = self.graphics_regs[0x08];
        let latches = self.latches.get();

        let apply_op = |data: u8, latch: u8| -> u8 {
            match logical_op {
                1 => data & latch,
                2 => data | latch,
                3 => data ^ latch,
                _ => data,
            }
        };

        let mut per_plane = [0u8; 4];
        match write_mode {
            0 => {
                let rotated = value.rotate_right(rotate_count as u32);
                for p in 0..4 {
                    let data = if (enable_sr >> p) & 1 == 1 {
                        if (set_reset >> p) & 1 == 1 { 0xFF } else { 0x00 }
                    } else {
                        rotated
                    };
                    let after = apply_op(data, latches[p]);
                    per_plane[p] = (after & bit_mask) | (latches[p] & !bit_mask);
                }
            }
            1 => per_plane = latches,
            2 => {
                for p in 0..4 {
                    let data = if (value >> p) & 1 == 1 { 0xFF } else { 0x00 };
                    let after = apply_op(data, latches[p]);
                    per_plane[p] = (after & bit_mask) | (latches[p] & !bit_mask);
                }
            }
            _ => {
                // Write Mode 3: rotated CPU data is AND'd with bit mask to
                // produce the effective mask; set/reset supplies the value.
                let rotated = value.rotate_right(rotate_count as u32);
                let effective_mask = rotated & bit_mask;
                for p in 0..4 {
                    let data = if (set_reset >> p) & 1 == 1 { 0xFF } else { 0x00 };
                    let after = apply_op(data, latches[p]);
                    per_plane[p] = (after & effective_mask) | (latches[p] & !effective_mask);
                }
            }
        }

        for (p, &byte) in per_plane.iter().enumerate() {
            if (planes_to_write & (1 << p)) != 0 {
                self.set_plane_byte(p, plane_offset, byte);
            }
        }
        self.mark_graphics_dirty(rows, plane_offset);
    }

    /// Mark the rows a graphics write changed: those the caller worked out
    /// (`write_graphics_with_rows`), or else those `mark_graphics_write`
    /// finds for the planar byte at `plane_offset`.
    fn mark_graphics_dirty(&mut self, rows: Option<(u32, u32)>, plane_offset: usize) {
        if let Some((first, end)) = rows {
            self.mark_dirty_rows(first, end);
        } else {
            self.mark_graphics_write(plane_offset);
        }
    }

    /// Snapshot CRTC Start Address High/Low into the display-latched byte
    /// offset. Games overwhelmingly write Start Address as a direct byte
    /// offset (matching what they use for ES:DI when drawing the page),
    /// regardless of the CRTC 0x17 word/byte mode bit — real hardware's
    /// word-mode scaling is a subtle address-bit permutation that most
    /// DOS games didn't know or care about. Treat it as a plain byte
    /// offset so game page-flipping works with byte-mode semantics.
    pub fn latch_start_address(&mut self) {
        let hi = self.crtc_regs[0x0C] as usize;
        let lo = self.crtc_regs[0x0D] as usize;
        let mut new_addr = (hi << 8) | lo;
        if self.adapter.is_et4000() {
            new_addr |= self.et4000.start_high() << 16;
        }
        if new_addr != self.latched_start_addr {
            self.latched_start_addr = new_addr;
            self.mark_dirty_full();
            self.flipped = true;
        }
    }

    /// Snapshot the Horizontal PEL Panning register (Attribute 13h) into
    /// `latched_pan`, which the display shows. `Bus::sync_display` calls
    /// this when a vertical retrace ended since it last looked
    /// (`retrace_ended`). The bus syncs before each write of the register,
    /// so the value latched is the one the register held when the retrace
    /// ended.
    pub fn latch_panning(&mut self) {
        let pan = self.attribute_regs[0x13];
        if pan != self.latched_pan {
            self.latched_pan = pan;
            self.mark_dirty_full();
        }
    }

    /// The bits of a plane address the display uses: those of the plane's
    /// size, less what CRTC Mode Control takes. With its bit 0 clear,
    /// address bit 13 comes from bit 0 of the row scan counter (the two
    /// banks of CGA graphics), and with its bit 1 clear, address bit 14
    /// comes from bit 1 (Hercules' four). The picture draws each row once,
    /// from its first scanline, where the counter is 0, so those bits are
    /// 0. With a row of one scanline, as in mode 0Dh, the display then
    /// wraps at 8 KB: Prehistorik 2 clears bit 0 to scroll its mode screen
    /// around 8 KB of memory.
    ///
    /// The mask replaces bits on the way out of the address counter, which
    /// goes on counting through them: mask an address after adding to it,
    /// or a carry past a bit taken away is lost.
    pub fn display_address_mask(&self) -> usize {
        let control = self.crtc_regs[0x17];
        let mut mask = self.plane_size() - 1;
        if control & 0x01 == 0 {
            mask &= !0x2000;
        }
        if control & 0x02 == 0 {
            mask &= !0x4000;
        }
        mask
    }

    /// The first of the `rows` a mode displays that the split screen shows:
    /// past the scanline in the CRTC Line Compare register, the display
    /// starts again from address 0, as games do for a status bar below a
    /// scrolling playfield. Each row is `(Max Scan Line & 1Fh) + 1`
    /// scanlines, twice that when bit 7 doubles them.
    pub fn split_row(&self) -> usize {
        let crtc = &self.crtc_regs;
        let line_compare = crtc[0x18] as usize
            | (crtc[0x07] as usize & 0x10) << 4
            | (crtc[0x09] as usize & 0x40) << 3;
        let mut scanlines = (crtc[0x09] as usize & 0x1F) + 1;
        if crtc[0x09] & 0x80 != 0 {
            scanlines *= 2;
        }
        line_compare / scanlines + 1
    }

    /// Width and height in pixels of a graphics picture: 8 pixels per
    /// character clock up to Horizontal Display End (4 in 256-color modes),
    /// and the displayed scanlines over the scanlines per row (Maximum Scan
    /// Line, doubled by its bit 7). 320x200 in mode 13h, 640x480 in mode
    /// 12h, and whatever variants games program themselves: 320x240 or
    /// 360x480 in 256 colors, 640x240 in 16.
    pub fn graphics_size(&self) -> (usize, usize) {
        let pixels_per_char = if self.adapter.is_et4000() {
            self.et4000.pixels_per_char(self)
        } else if self.graphics_regs[0x05] & 0x40 != 0 {
            4
        } else {
            8
        };
        let width = (self.crtc_regs[0x01] as usize + 1) * pixels_per_char;
        let mut scanlines = (self.crtc_regs[0x09] as usize & 0x1F) + 1;
        if self.crtc_regs[0x09] & 0x80 != 0 {
            scanlines *= 2;
        }
        let rows = self.peek_timing().display as usize / scanlines;
        (width.clamp(16, 1024), rows.clamp(1, 1024))
    }

    /// The CRTC Offset register: the words (in a plane) from one row of
    /// the picture to the next, with an ET4000's bit 8 (CR3F bit 7).
    pub fn offset_words(&self) -> usize {
        let low = self.crtc_regs[0x13] as usize;
        if self.adapter.is_et4000() { low | self.et4000.offset_high() } else { low }
    }

    /// Pixels the display is shifted left by (Attribute register 13h, Horizontal
    /// PEL Panning): in 256-color modes in steps of half a pixel, of which
    /// only whole pixels show. The value the last retrace's end latched
    /// (`latched_pan`).
    pub fn pixel_panning(&self) -> usize {
        // The EGA has no latch: the register shows as written.
        let live = self.adapter == super::adapter::Adapter::Ega;
        let value = if live { self.attribute_regs[0x13] } else { self.latched_pan } as usize & 0x0F;
        if self.attribute_regs[0x10] & 0x40 != 0 {
            (value & 0x07) >> 1
        } else if value < 8 {
            value
        } else {
            0
        }
    }

    /// Program the registers the way the BIOS does for a mode (see
    /// `modes.rs`), with its palette.
    pub fn set_video_mode(&mut self, mode: super::VideoMode) {
        self.mark_dirty_full();
        self.mode12_rows = false;
        self.latched_start_addr = 0;
        match *self.adapter {
            super::adapter::Adapter::Cga => return self.cga_set_mode(mode),
            super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => return self.tandy_set_mode(mode),
            super::adapter::Adapter::Hercules => return self.herc_set_mode(),
            _ => {}
        }
        let regs = match *self.adapter {
            super::adapter::Adapter::Ega => super::modes::ega_mode_regs(mode),
            _ => super::modes::mode_regs(mode),
        };
        self.load_mode_regs(regs);
        self.fixed_timing = None;
        self.mode12_rows = mode == super::VideoMode::Vga640x480
            && self.adapter.supports_mode(0x12)
            && self.plane_size() == 0x10000;
        self.dac_mask = 0xFF;
        self.dac_8bit = false;
        // The colours the mode's palette registers pick from; the rest of
        // the 256 are mode 13h's, which programs customizing part of the
        // palette rely on.
        DacTable::for_mode(mode).load(&mut self.palette);
    }

    /// Load a mode's registers from the BIOS's table.
    fn load_mode_regs(&mut self, regs: &super::modes::VgaModeRegs) {
        self.misc_output_reg = regs.misc;
        self.sequencer_regs[0] = 0x03;
        self.sequencer_regs[1..].copy_from_slice(&regs.seq);
        self.crtc_regs = regs.crtc;
        self.graphics_regs = regs.gc;
        self.attribute_regs = regs.attr;
        self.latched_pan = regs.attr[0x13];
        self.timing_cache = None;
    }

    /// Program the text mode `mode` the way a VGA BIOS does at `lines`
    /// scanlines (200, 350 or 400; see `bios::text_lines`): the mode's
    /// registers, then for 200 or 350 lines the table of those. Other
    /// adapters and the graphics modes keep the registers of `mode`.
    pub fn set_video_mode_lines(&mut self, mode: super::VideoMode, lines: u16) {
        self.set_video_mode(mode);
        if !self.adapter.vga_bios() {
            return;
        }
        if let Some(regs) = super::modes::text_lines_regs(mode, lines) {
            self.load_mode_regs(regs);
            // Like the 200-line graphics modes, the 200-line text modes
            // take a CGA monitor's colors.
            if lines == 200 {
                DacTable::Cga.load(&mut self.palette);
            }
        }
    }

    /// The scanlines a text mode's rows go over, as a VGA BIOS reads them
    /// from the CRTC: Vertical Display End and its overflow bits, plus
    /// one, halved when Maximum Scan Line (09h bit 7) scans each line
    /// twice. 400, 350 or 200 after a text mode set. The EGA's Maximum
    /// Scan Line has no bit 7, so a program that sets it there changes
    /// nothing.
    pub fn text_scanlines(&self) -> u16 {
        let crtc = &self.crtc_regs;
        let overflow = crtc[0x07] as u16;
        let lines = (crtc[0x12] as u16 | (overflow & 0x02) << 7 | (overflow & 0x40) << 3) + 1;
        if self.adapter.vga_bios() && crtc[0x09] & 0x80 != 0 {
            lines / 2
        } else {
            lines
        }
    }

    /// The timing given the display instead of the registers', if any.
    pub fn fixed_timing(&self) -> Option<CrtTiming> {
        self.fixed_timing
    }

    /// Give the display a timing the registers don't describe (a VESA
    /// mode's), or with None go back to the registers'.
    pub fn set_fixed_timing(&mut self, timing: Option<CrtTiming>) {
        self.fixed_timing = timing;
        self.timing_cache = None;
    }

    /// Invalidate the display timing after a register it depends on changed.
    fn timing_changed(&mut self) {
        self.timing_cache = None;
    }

    pub(crate) fn invalidate_timing(&mut self) {
        self.timing_changed();
    }

    /// The timing the CRTC's registers describe, if it is one a monitor
    /// shows.
    fn registers_timing(&self) -> Option<CrtTiming> {
        match *self.adapter {
            super::adapter::Adapter::Cga | super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => {
                self.cga_timing()
            }
            super::adapter::Adapter::Hercules => self.herc_timing(),
            super::adapter::Adapter::Ega => {
                CrtTiming::from_ega_registers(self.misc_output_reg, self.sequencer_regs[1], &self.crtc_regs)
            }
            super::adapter::Adapter::Et4000 => {
                let chip = &self.et4000;
                let ext = super::crt::Extension {
                    clock: Some(chip.clock_hz(self.misc_output_reg)),
                    wide_chars: chip.wide_chars(),
                    htotal_high: chip.htotal_high(),
                    vertical_high: chip.vertical_high(),
                };
                CrtTiming::from_extended_registers(self.misc_output_reg, self.sequencer_regs[1], &self.crtc_regs, &ext)
            }
            super::adapter::Adapter::Voodoo3 | super::adapter::Adapter::Banshee
                if self.svga_ext.is_some() =>
            {
                let ext = self.svga_ext.unwrap_or_default();
                CrtTiming::from_extended_registers(
                    self.misc_output_reg,
                    self.sequencer_regs[1],
                    &self.crtc_regs,
                    &ext,
                )
            }
            _ => CrtTiming::from_registers(self.misc_output_reg, self.sequencer_regs[1], &self.crtc_regs),
        }
    }

    /// The display timing: the one the registers describe, or the last
    /// sensible one while they describe none.
    pub fn timing(&mut self) -> CrtTiming {
        if let Some(timing) = self.timing_cache {
            return timing;
        }
        let timing = self.fixed_timing.unwrap_or_else(|| self.registers_timing().unwrap_or(self.good_timing));
        if timing != self.good_timing {
            if timing.resyncs_from(&self.good_timing) {
                self.resyncs = self.resyncs.wrapping_add(1);
            }
            self.good_timing = timing;
            self.rebase = true;
        }
        self.timing_cache = Some(timing);
        timing
    }

    /// The display timing, without caching it (for status displays).
    pub fn peek_timing(&self) -> CrtTiming {
        self.timing_cache.or(self.fixed_timing).unwrap_or_else(|| self.registers_timing().unwrap_or(self.good_timing))
    }

    /// Whether a vertical retrace began since the last call, at emulated
    /// time `t_ns`: that is when the CRTC latches the Start Address.
    pub fn retrace_began(&mut self, t_ns: u64) -> bool {
        let retraces = self.timing().retraces(t_ns);
        if self.rebase {
            self.rebase = false;
            self.retraces = retraces;
            return true;
        }
        let began = retraces != self.retraces;
        self.retraces = retraces;
        began
    }

    /// Whether a vertical retrace ended since the last call, at emulated
    /// time `t_ns`: that is when the VGA latches the pixel panning.
    pub fn retrace_ended(&mut self, t_ns: u64) -> bool {
        let ends = self.timing().retrace_ends(t_ns);
        let ended = ends != self.pan_latches;
        self.pan_latches = ends;
        ended
    }
}

impl Device for VgaCard {
    fn ports(&self) -> &'static [u16] {
        // Static slices so the bus can check port ownership without
        // allocating on every I/O (palette updates do >1000 port writes).
        let color = self.misc_output_reg & 0x01 != 0;
        match *self.adapter {
            super::adapter::Adapter::Cga => super::cga::PORTS,
            super::adapter::Adapter::Tandy => super::tandy::TANDY_PORTS,
            super::adapter::Adapter::Pcjr => super::tandy::PCJR_PORTS,
            super::adapter::Adapter::Hercules => super::hercules::PORTS,
            super::adapter::Adapter::Ega if color => EGA_COLOR_PORTS,
            super::adapter::Adapter::Ega => EGA_MONO_PORTS,
            _ if color => COLOR_PORTS,
            _ => MONO_PORTS,
        }
    }

    fn io_read(&mut self, port: u16) -> u8 {
        match *self.adapter {
            super::adapter::Adapter::Cga => return self.cga_io_read(port),
            super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => return self.tandy_io_read(port),
            super::adapter::Adapter::Hercules => return self.herc_io_read(port),
            _ => {}
        }
        // The EGA's registers are write-only, but for the switches and the
        // CRTC's start address, cursor and light pen (0Ch-11h).
        if self.adapter == super::adapter::Adapter::Ega
            && !matches!(port, 0x3C2)
            && !(matches!(port, 0x3D5 | 0x3B5) && (0x0C..=0x11).contains(&self.crtc_index))
        {
            return 0xFF;
        }
        // The CRTC at 3B4h in a monochrome mode is the same one (see
        // `ports`). Input Status 1 (3DAh/3BAh) depends on the time; the bus
        // answers it.
        let port = match port {
            0x3B4 => 0x3D4,
            0x3B5 => 0x3D5,
            other => other,
        };
        match port {
            0x3C2 => {
                // Input Status #0
                // Bit 7: IRQ Pending (0=Clear)
                // Bit 4: Switch Sense. Determined by Misc Output (Write) bits 2-3.
                // Switches for "EGA Color 80x25" are typically 0110 (binary) = 6.
                // SW1=Off(1), SW2=Off(1), SW3=On(0), SW4=On(0)? Wait.
                // Common setting: 0110 aka 6.
                // Let's emulate bits 2-3 of Write directing which bit of 0110 to read.
                let select = (self.misc_output_reg >> 2) & 0x03;
                let switch_val = (self.switches >> select) & 0x01;

                switch_val << 4 // Return switch sense in Bit 4
            }
            0x3C1 if self.adapter.is_et4000() && matches!(self.attribute_index, 0x16 | 0x17) => {
                self.et4000.read_atc(self.attribute_index)
            }
            0x3C1 => {
                let val = if (self.attribute_index as usize) < self.attribute_regs.len() {
                    self.attribute_regs[self.attribute_index as usize]
                } else {
                    0
                };
                // println!("[VGA] Read Attr {:02X} -> {:02X}", self.attribute_index, val);
                val
            }
            0x3CC => self.misc_output_reg,
            // The index registers read back, as a VGA's do: Windows' VDD
            // saves and restores them around its own accesses. The
            // attribute controller's has the palette address source bit,
            // on while the screen shows.
            0x3C0 => self.attribute_index | 0x20,
            0x3C4 => self.sequencer_index,
            0x3CE => self.graphics_index,
            0x3D4 => self.crtc_index,
            0x3C5 => {
                if (self.sequencer_index as usize) < self.sequencer_regs.len() {
                    self.sequencer_regs[self.sequencer_index as usize]
                } else {
                    0
                }
            }
            0x3CF => {
                if (self.graphics_index as usize) < self.graphics_regs.len() {
                    self.graphics_regs[self.graphics_index as usize]
                } else {
                    0
                }
            }
            0x3D5 => {
                if (self.crtc_index as usize) < self.crtc_regs.len() {
                    self.crtc_regs[self.crtc_index as usize]
                } else {
                    0
                }
            }
            0x3C6 => self.dac_mask,
            0x3C7 => self.dac_state,
            0x3C8 => self.dac_write_index,
            0x3C9 => {
                let index = (self.dac_read_index as usize) * 3 + (self.dac_step as usize);
                let val = if index < self.palette.len() {
                    self.palette[index]
                } else {
                    0
                };
                self.dac_step += 1;
                if self.dac_step == 3 {
                    self.dac_step = 0;
                    self.dac_read_index = self.dac_read_index.wrapping_add(1);
                }
                val
            }
            _ => 0xFF,
        }
    }

    fn io_write(&mut self, port: u16, value: u8) {
        match *self.adapter {
            super::adapter::Adapter::Cga => return self.cga_io_write(port, value),
            super::adapter::Adapter::Tandy | super::adapter::Adapter::Pcjr => return self.tandy_io_write(port, value),
            super::adapter::Adapter::Hercules => return self.herc_io_write(port, value),
            _ => {}
        }
        let port = match port {
            0x3B4 => 0x3D4,
            0x3B5 => 0x3D5,
            other => other,
        };
        match port {
            0x3C0 => {
                if !self.attribute_flip_flop {
                    // Address Mode
                    self.attribute_index = value & 0x1F;
                    self.attribute_flip_flop = true; // Switch to Data
                // Note: Bit 5 (0x20) controls Video Enable, important for blinking/screen off
                } else {
                    // Data Mode
                    if self.adapter.is_et4000() && matches!(self.attribute_index, 0x16 | 0x17) {
                        self.et4000.write_atc(self.attribute_index, value);
                        self.timing_changed();
                        self.mark_dirty_full();
                    } else if (self.attribute_index as usize) < self.attribute_regs.len() {
                        if self.attribute_index == 0x13
                            || (self.attribute_index == 0x10
                                && (self.attribute_regs[0x10] ^ value) & 0x60 != 0)
                        {
                            self.mode12_rows = false;
                        }
                        if self.attribute_index == 0x10 && (self.attribute_regs[0x10] ^ value) & 0x01 != 0 {
                            self.mode_switched = true;
                            self.move_text_planes(value & 0x01 == 0);
                        }
                        self.attribute_regs[self.attribute_index as usize] = value;
                        // println!("[VGA] Attr Reg {:02X} = {:02X}", self.attribute_index, value);
                        self.mark_dirty_full();
                    }
                    self.attribute_flip_flop = false; // Switch back to Address
                }
            }
            0x3C2 => {
                self.misc_output_reg = value;
                self.timing_changed();
                self.mark_dirty_full();
            }
            0x3C4 => self.sequencer_index = value,
            0x3C5 => {
                if (self.sequencer_index as usize) < self.sequencer_regs.len() {
                    let mut val = value;
                    // Mask Map Mask to 4 bits
                    if self.sequencer_index == 0x02 {
                        val &= 0x0F;
                    }
                    // Mask Memory Mode (Index 4) to 0x0E (Chain4, O/E, Ext)
                    if self.sequencer_index == 0x04 {
                        val &= 0x0E;
                        if val & 0x0C != 0x04 {
                            self.mode12_rows = false;
                        }
                    }

                    self.sequencer_regs[self.sequencer_index as usize] = val;
                    if self.sequencer_index == 0x01 {
                        self.timing_changed();
                    }
                    if self.sequencer_index != 0x02 {
                        self.mark_dirty_full();
                    }
                }
            }
            0x3CE => self.graphics_index = value,
            0x3CF => {
                if (self.graphics_index as usize) < self.graphics_regs.len() {
                    let mut val = value;
                    // Mask Read Map Select to 2 bits
                    // if self.graphics_index == 0x04 {
                    //    val &= 0x03;
                    // }
                    // The Graphics Mode register's bits: all but bit 2,
                    // which the VGA doesn't have. Bit 3 is the read mode.
                    if self.graphics_index == 0x05 {
                        val &= 0x7B;
                        // The write and read modes leave the layout as it is.
                        if (self.graphics_regs[0x05] ^ val) & 0x60 != 0 {
                            self.mode12_rows = false;
                        }
                        // 256 colours on or off: another kind of mode.
                        if (self.graphics_regs[0x05] ^ val) & 0x40 != 0 {
                            self.mode_switched = true;
                        }
                    }

                    self.graphics_regs[self.graphics_index as usize] = val;
                    // println!("[VGA] Gfx Reg {:02X} = {:02X}", self.graphics_index, val);
                    self.mark_dirty_full();
                }
            }
            0x3D4 => self.crtc_index = value,
            0x3D5 => {
                let index = self.crtc_index as usize;
                if index < self.crtc_regs.len() {
                    // Vertical Retrace End bit 7 write-protects the timing
                    // registers 00h-07h, all but the Line Compare bit of
                    // the Overflow register.
                    let value = match index {
                        0x00..=0x06 if self.crtc_regs[0x11] & 0x80 != 0 => return,
                        0x07 if self.crtc_regs[0x11] & 0x80 != 0 => {
                            (self.crtc_regs[0x07] & !0x10) | (value & 0x10)
                        }
                        _ => value,
                    };
                    // The registers that map memory to scanlines; the
                    // cursor, retrace and the start address don't.
                    if matches!(index, 0x01 | 0x07..=0x09 | 0x12..=0x14 | 0x17 | 0x18) {
                        self.mode12_rows = false;
                    }
                    self.crtc_regs[index] = value;
                    if matches!(index, 0x00..=0x07 | 0x10..=0x12 | 0x17) {
                        self.timing_changed();
                    }
                    // Start Address registers (0x0C/0x0D) update a pending
                    // value that the CRTC only picks up at vretrace.
                    // Writing them does NOT trigger a re-render — that
                    // would cause flicker when games rapid-flip buffers
                    // mid-frame.
                    if index != 0x0C && index != 0x0D {
                        self.mark_dirty_full();
                    }
                }
            }
            0x3C6 => {
                self.dac_mask = value;
                self.mark_dirty_full();
            }
            0x3C7 => {
                // Set DAC Read Index. Subsequent reads from 0x3C9 return R,G,B triplets.
                self.dac_read_index = value;
                self.dac_step = 0;
                self.dac_state = 3; // Read mode
            }
            0x3C8 => {
                self.dac_write_index = value;
                self.dac_step = 0;
                self.dac_state = 0; // Write mode
            }
            0x3C9 => {
                let index = (self.dac_write_index as usize) * 3 + (self.dac_step as usize);
                if index < self.palette.len() {
                    self.palette[index] = value & self.dac_value_mask();
                    self.mark_dirty_full();
                }
                self.dac_step += 1;
                if self.dac_step == 3 {
                    self.dac_step = 0;
                    self.dac_write_index = self.dac_write_index.wrapping_add(1);
                }
            }
            _ => {}
        }
    }
}

crate::state_fields!(VgaCard {
    sequencer_index, sequencer_regs, graphics_index, graphics_regs, crtc_index, crtc_regs,
    dac_write_index, dac_read_index, dac_step, dac_state, dac_mask, dac_8bit, misc_output_reg,
    palette, vram_graphics, vram_text, latches,
    attribute_index, attribute_regs, attribute_flip_flop, latched_start_addr,
    good_timing, fixed_timing, retraces, rebase, drawn, flipped,
    cga_mode, cga_color, tandy, herc_mode, herc_config, s3,
} skip {
    // In a section of its own, on an ET4000 (`bus::state`).
    et4000,
    // In a section of its own (`bus::state`), so states saved before it
    // load, with the panning the register holds.
    latched_pan, pan_latches,
    // Derived from the mode and display layout; reset conservatively on load.
    mode12_rows,
    // Set from the configuration, which a state carries in its header.
    adapter, composite, switches, mono_monitor,
    // Worked out again after a load (`after_load`).
    timing_cache, composite_decoder, dirty, dirty_y_min, dirty_y_max,
    // Pending until retrace, saved separately in bus::state (VMSW).
    mode_switched,
    // The front end's count.
    resyncs,
    // The bus works it out from the 3dfx card's registers.
    svga_ext,
    // The front end's.
    blink_on,
    // Counted at the next retrace, as the frame counter isn't saved.
    presented, page_flips, gdi_changed,
    // In a section of its own (`bus::state`), so states saved before it
    // load with the ROM's fonts.
    font_loaded,
});

impl VgaCard {
    /// Save the latched panning (`latched_pan`), in its own section.
    pub fn save_panning(&self, w: &mut crate::savestate::Writer) {
        use crate::savestate::State;
        self.latched_pan.save(w);
        self.pan_latches.save(w);
    }

    /// Load what `save_panning` saved.
    pub fn load_panning(
        &mut self,
        r: &mut crate::savestate::Reader,
    ) -> crate::savestate::Result<()> {
        use crate::savestate::State;
        self.latched_pan.load(r)?;
        self.pan_latches.load(r)
    }

    /// A state saved before the latched panning shows the register's. The
    /// first `Bus::sync_display` after the load latches the register again,
    /// as it holds the same value then, and from there on each retrace's
    /// end does.
    pub fn panning_from_register(&mut self) {
        self.latched_pan = self.attribute_regs[0x13];
        self.pan_latches = 0;
    }

    /// Work out what the registers imply again after a load, and draw the
    /// picture anew.
    pub fn after_load(&mut self) {
        self.timing_cache = None;
        self.mode12_rows = false;
        self.refresh_composite();
        // The save already carries the guest's pending draw and flip.
        self.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::VideoMode;

    #[test]
    fn standard_mode_12_writes_dirty_only_the_visible_row() {
        let mut vga = VgaCard::new();
        vga.set_video_mode(VideoMode::Vga640x480);
        assert_eq!(vga.graphics_size(), (640, 480));
        assert_eq!(vga.offset_words(), 40);
        vga.clear_dirty();

        vga.write_graphics(2 * 80 + 5, 0xFF);
        assert_eq!((vga.dirty_y_min, vga.dirty_y_max), (2, 3));

        vga.clear_dirty();
        vga.write_graphics(40_000, 0xFF);
        assert!(!vga.dirty, "a write outside the displayed page is invisible");

        vga.latched_start_addr = 0x1000;
        vga.write_graphics(0x1000 + 4 * 80, 0xFF);
        assert_eq!((vga.dirty_y_min, vga.dirty_y_max), (4, 5));
    }

    #[test]
    fn changing_the_map_mask_does_not_dirty_the_display() {
        let mut vga = VgaCard::new();
        vga.set_video_mode(VideoMode::Vga640x480);
        vga.clear_dirty();

        vga.io_write(0x3C4, 0x02);
        vga.io_write(0x3C5, 0x01);

        assert!(!vga.dirty);
        assert!(vga.mode12_rows);
    }

    #[test]
    fn mode_12_writes_fall_back_to_full_dirty_for_split_screens() {
        let mut vga = VgaCard::new();
        vga.set_video_mode(VideoMode::Vga640x480);
        vga.io_write(0x3D4, 0x18);
        vga.io_write(0x3D5, 0);
        vga.clear_dirty();

        vga.write_graphics(80, 0xFF);
        assert_eq!((vga.dirty_y_min, vga.dirty_y_max), (0, u32::MAX));
    }

    #[test]
    fn mode_12_writes_fall_back_to_full_dirty_when_panned() {
        let mut vga = VgaCard::new();
        vga.set_video_mode(VideoMode::Vga640x480);
        vga.io_write(0x3C0, 0x13);
        vga.io_write(0x3C0, 1);
        vga.clear_dirty();

        vga.write_graphics(80, 0xFF);
        assert_eq!((vga.dirty_y_min, vga.dirty_y_max), (0, u32::MAX));
    }

    #[test]
    fn mode_12_writes_fall_back_for_larger_vga_planes() {
        let mut vga = VgaCard::new();
        *vga.adapter = super::super::adapter::Adapter::Et4000;
        vga.set_memory(0x40000);
        vga.set_video_mode(VideoMode::Vga640x480);
        vga.clear_dirty();

        vga.write_graphics(80, 0xFF);
        assert_eq!((vga.dirty_y_min, vga.dirty_y_max), (0, u32::MAX));
    }

    /// A run of plain writes leaves the planes as the writes one by one.
    #[test]
    fn plain_runs_write_as_bytes_do() {
        for mem_mode in [0x0E, 0x06, 0x02] {
            for map_mask in [0x0F, 0x01, 0x0A, 0x06] {
                let card = || {
                    let mut v = VgaCard::new();
                    v.sequencer_regs[0x04] = mem_mode;
                    v.sequencer_regs[0x02] = map_mask;
                    v.attribute_regs[0x10] = 0x01;
                    v
                };
                for (start, n) in [(0x1234usize, 3000u32), (0x1235, 3001), (0x1237, 2), (0xFFFE, 9)] {
                    let (mut a, mut b) = (card(), card());
                    assert!(a.plain_writes());
                    let data: Vec<u8> = (0..n).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
                    for (i, &v) in data.iter().enumerate() {
                        a.write_graphics(start + i, v);
                    }
                    b.write_plain_run(start, data.len(), |i| data[i]);
                    assert!(a.vram_graphics == b.vram_graphics && a.vram_text == b.vram_text, "mode {:02X} mask {:X} at {:X}", mem_mode, map_mask, start);
                    assert_eq!((a.dirty, a.dirty_y_min, a.dirty_y_max), (b.dirty, b.dirty_y_min, b.dirty_y_max));
                }
            }
        }
    }

    /// Leaving 256 colours through the Graphics Mode register, as Windows'
    /// VDD passes on a mode set from mode 13h to 12h, is a change of mode
    /// the bus follows (`Bus::settle_register_mode`).
    #[test]
    fn the_256_colour_bit_switches_the_mode() {
        let mut vga = VgaCard::new();
        vga.io_write(0x3CE, 0x05);
        vga.io_write(0x3CF, 0x40);
        vga.mode_switched = false;
        vga.io_write(0x3CF, 0x40);
        assert!(!vga.mode_switched, "the same mode");
        vga.io_write(0x3CF, 0x00);
        assert!(vga.mode_switched);
    }

    /// A text screen, read through the planes as Windows' VDD saves a
    /// machine's screen: characters in plane 0, attributes in plane 1.
    #[test]
    fn a_text_screen_reads_through_the_planes() {
        let mut vga = VgaCard::new();
        vga.vram_text[..4].copy_from_slice(&[b'A', 0x1F, b'B', 0x2E]);
        // Planar, read map 1: the attributes.
        vga.sequencer_regs[0x04] = 0x06;
        vga.graphics_regs[0x05] = 0x00;
        vga.graphics_regs[0x04] = 0x01;
        assert_eq!((vga.read_graphics(0), vga.read_graphics(1)), (0x1F, 0x2E));
        vga.graphics_regs[0x04] = 0x00;
        assert_eq!((vga.read_graphics(0), vga.read_graphics(1)), (b'A', b'B'));
        // Odd/even, as the text mode has it: the odd addresses are plane 1.
        vga.sequencer_regs[0x04] = 0x02;
        vga.graphics_regs[0x05] = 0x10;
        assert_eq!((vga.read_graphics(0), vga.read_graphics(1)), (b'A', 0x1F));
        // Written through the planes, they are the text.
        vga.sequencer_regs[0x04] = 0x06;
        vga.sequencer_regs[0x02] = 0x02;
        vga.graphics_regs[0x05] = 0x00;
        vga.graphics_regs[0x08] = 0xFF;
        vga.write_graphics(1, 0x4E);
        assert_eq!(vga.vram_text[3], 0x4E);
    }

    /// Planes 0 and 1 are the text modes' memory: a switch between text
    /// and graphics through the attribute controller keeps what they hold.
    #[test]
    fn the_text_is_in_the_planes_across_a_switch() {
        let mut vga = VgaCard::new();
        let set_mode = |vga: &mut VgaCard, value: u8| {
            vga.attribute_flip_flop = false;
            vga.io_write(0x3C0, 0x10);
            vga.io_write(0x3C0, value);
        };
        set_mode(&mut vga, 0x01);
        vga.vram_graphics[0] = b'X';
        vga.vram_graphics[65536] = 0x07;
        set_mode(&mut vga, 0x00);
        assert_eq!(vga.vram_text[..2], [b'X', 0x07]);
        vga.vram_text[2] = b'Y';
        set_mode(&mut vga, 0x01);
        assert_eq!(vga.vram_graphics[1], b'Y');
    }

    #[test]
    fn read_mode_1_compares_the_pixels_colours() {
        let mut vga = VgaCard::new();
        // A graphics mode, planar, all planes, read mode 1.
        vga.attribute_regs[0x10] = 0x01;
        vga.sequencer_regs[0x04] = 0x06;
        vga.sequencer_regs[0x02] = 0x0F;
        // Selected through the ports, as Windows' VGA driver does (GR05
        // 0Bh: read mode 1, write mode 3).
        vga.io_write(0x3CE, 0x05);
        vga.io_write(0x3CF, 0x0B);
        assert_eq!(vga.graphics_regs[0x05], 0x0B);
        // Pixels 0-3 in colour 5 (planes 0 and 2), pixels 4-7 in colour 0.
        vga.vram_graphics[0] = 0xF0;
        vga.vram_graphics[2 * 65536] = 0xF0;
        vga.graphics_regs[0x07] = 0x0F;
        vga.graphics_regs[0x02] = 0x05;
        assert_eq!(vga.read_graphics(0), 0xF0);
        vga.graphics_regs[0x02] = 0x00;
        assert_eq!(vga.read_graphics(0), 0x0F);
        // Planes Color Don't Care leaves out match whatever they hold.
        vga.graphics_regs[0x07] = 0x00;
        assert_eq!(vga.read_graphics(0), 0xFF);
        // The latches load as in read mode 0.
        assert_eq!(vga.latches.get(), [0xF0, 0, 0xF0, 0]);
    }
}
