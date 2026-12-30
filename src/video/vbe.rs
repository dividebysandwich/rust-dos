//! The Super VGA behind the VESA BIOS Extensions: linear video memory, seen
//! through a 64 KB window at A0000h that banks switch, or whole through a
//! linear frame buffer high in the physical address space, and the modes
//! VBE programs pick from, up to 1024x768 with 32-bit color. It has 4 MB,
//! and more memory and modes where the user sets them (`vesa_setup`).
//!
//! The standard VGA modes keep the VGA's own planar memory; only VBE modes
//! use this memory.

use super::adapter::Adapter;
use super::crt::CrtTiming;

/// Physical address of the linear frame buffer.
pub const LFB_BASE: usize = 0xE000_0000;
/// Video memory: 4 MB, unless the VESA settings give more
/// (`Bus::fit_vesa`). A ToadForce has more too (`Vbe::resize`), which its
/// own modes and commands use; its VESA BIOS knows the first
/// `Vbe::memory` bytes.
pub const VRAM_SIZE: usize = 4 << 20;
/// Size and granularity of the window at A0000h.
pub const WINDOW_SIZE: usize = 0x10000;

/// A VBE mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VbeMode {
    pub number: u16,
    pub width: u16,
    pub height: u16,
    /// 8 (palette), 15, 16 or 32 (direct color).
    pub bpp: u8,
    pub timing: CrtTiming,
}

impl VbeMode {
    pub fn bytes_per_pixel(&self) -> usize {
        (self.bpp as usize).div_ceil(8)
    }

    /// Bytes per scan line, as the mode sets them.
    pub fn pitch(&self) -> u32 {
        pitch_of(self.width, self.bpp)
    }

    /// The bytes of a picture.
    pub fn picture_bytes(&self) -> usize {
        self.pitch() as usize * self.height as usize
    }
}

/// The bytes per scan line of a mode `width` pixels wide at `bpp` bits a
/// pixel: in steps of 8, the units of the line length's register (CRTC
/// 13h). Only widths a user sets need any bytes after the last pixel.
pub fn pitch_of(width: u16, bpp: u8) -> u32 {
    (width as u32 * (bpp as u32).div_ceil(8)).next_multiple_of(8)
}

const fn mode(number: u16, width: u16, height: u16, bpp: u8, timing: CrtTiming) -> VbeMode {
    VbeMode { number, width, height, bpp, timing }
}

/// The modes, in the order the mode list gives them. "24-bit" color is
/// 32 bits per pixel, as on S3 cards.
pub static MODES: [VbeMode; 16] = [
    mode(0x100, 640, 400, 8, CrtTiming::VGA_400),
    mode(0x101, 640, 480, 8, CrtTiming::VESA_480),
    mode(0x103, 800, 600, 8, CrtTiming::VESA_600),
    mode(0x105, 1024, 768, 8, CrtTiming::VESA_768),
    mode(0x10D, 320, 200, 15, CrtTiming::VGA_400),
    mode(0x10E, 320, 200, 16, CrtTiming::VGA_400),
    mode(0x10F, 320, 200, 32, CrtTiming::VGA_400),
    mode(0x110, 640, 480, 15, CrtTiming::VESA_480),
    mode(0x111, 640, 480, 16, CrtTiming::VESA_480),
    mode(0x112, 640, 480, 32, CrtTiming::VESA_480),
    mode(0x113, 800, 600, 15, CrtTiming::VESA_600),
    mode(0x114, 800, 600, 16, CrtTiming::VESA_600),
    mode(0x115, 800, 600, 32, CrtTiming::VESA_600),
    mode(0x116, 1024, 768, 15, CrtTiming::VESA_768),
    mode(0x117, 1024, 768, 16, CrtTiming::VESA_768),
    mode(0x118, 1024, 768, 32, CrtTiming::VESA_768),
];

/// The OEM modes the generic Super VGA (`machine=svga`) lists after the
/// standard ones: 640x400 in truecolour, mode 213h, as BIOSes of S3
/// cards such as Diamond's Stealth64 Video have it (Ralf Brown's
/// Interrupt List, table 00084) and DOSBox-X's S3 lists it. Programs that
/// pick a mode by its size and the most colours, such as SDL3's DOS
/// video, then get 640x400 in truecolour instead of mode 100h's 256
/// colours. The other cards have the BIOS modes of their own chips.
pub static OEM_MODES: [VbeMode; 1] = [mode(0x213, 640, 400, 32, CrtTiming::VGA_400)];

/// The modes over 1024x768 that have a number of their own, which the
/// plain Super VGA's BIOS lists where they fit in its memory, and the
/// other cards' where the user sets them (`vesa_setup`). VBE 2.0 defines
/// the numbers of 1280x1024. It has none for 1600x1200, which gets the
/// four after its last one, where the standard has a BIOS put modes of
/// its own (VBE 3.0, "VBE Mode Numbers").
pub static HIGHER_MODES: [VbeMode; 8] = [
    mode(0x107, 1280, 1024, 8, CrtTiming::VESA_1024),
    mode(0x119, 1280, 1024, 15, CrtTiming::VESA_1024),
    mode(0x11A, 1280, 1024, 16, CrtTiming::VESA_1024),
    mode(0x11B, 1280, 1024, 32, CrtTiming::VESA_1024),
    mode(0x11C, 1600, 1200, 8, CrtTiming::VESA_1200),
    mode(0x11D, 1600, 1200, 15, CrtTiming::VESA_1200),
    mode(0x11E, 1600, 1200, 16, CrtTiming::VESA_1200),
    mode(0x11F, 1600, 1200, 32, CrtTiming::VESA_1200),
];

/// The first of the numbers of the user's modes, which VESA has none for,
/// up to `USER_NUMBERS_END`. They are in the 9 bits of VESA's numbers, and
/// end before the numbers of DirectDraw's own modes (1F0h).
pub const USER_NUMBERS: u16 = 0x140;
pub const USER_NUMBERS_END: u16 = 0x180;

/// Whether `number` is one of `HIGHER_MODES` or of the user's modes.
pub fn is_large(number: u16) -> bool {
    matches!(number, 0x107 | 0x119..=0x11F) || (USER_NUMBERS..USER_NUMBERS_END).contains(&number)
}

/// The bits of a VBE mode number that name the mode: 0-8 for the
/// standard modes, and 9 and 10 for OEM modes such as S3's 2xxh. Bit 11
/// asks for a CRTC table, 14 for the linear frame buffer, 15 keeps video
/// memory.
pub const MODE_NUMBER: u16 = 0x07FF;

/// The modes the BIOS of `adapter` always lists, in order. The extra ones
/// follow them (`Vbe::added`).
pub fn modes(adapter: Adapter) -> impl Iterator<Item = &'static VbeMode> {
    let oem: &[VbeMode] = if adapter == Adapter::Svga {
        &OEM_MODES
    } else {
        &[]
    };
    MODES.iter().chain(oem)
}

/// Mode `number` of the BIOS of `adapter`, its "24-bit" colour three
/// bytes a pixel on an S3 ViRGE: its Windows drivers only offer packed
/// 24-bit truecolour, and set it through the BIOS.
pub fn adapter_mode(number: u16, adapter: Adapter) -> Option<VbeMode> {
    modes(adapter)
        .find(|m| m.number == number & MODE_NUMBER)
        .map(|m| packed(m, adapter.is_virge()))
}

/// Mode `number` of the lists above, its "24-bit" colour
/// three bytes a pixel with `packed24`.
pub fn find_mode(number: u16, packed24: bool) -> Option<VbeMode> {
    MODES
        .iter()
        .chain(&OEM_MODES)
        .chain(&HIGHER_MODES)
        .find(|m| m.number == number & MODE_NUMBER)
        .map(|m| packed(m, packed24))
}

fn packed(m: &VbeMode, packed24: bool) -> VbeMode {
    let bpp = if packed24 && m.bpp == 32 { 24 } else { m.bpp };
    VbeMode { bpp, ..*m }
}

/// The display timing of a Windows mode `height` lines high, as the modes
/// of the list up to 768 lines have theirs. The BIOS's larger ones have
/// their own (`HIGHER_MODES`, `CrtTiming::for_size`).
pub fn timing_for(height: u16) -> CrtTiming {
    match height {
        ..=400 => CrtTiming::VGA_400,
        401..=480 => CrtTiming::VESA_480,
        481..=600 => CrtTiming::VESA_600,
        _ => CrtTiming::VESA_768,
    }
}

pub struct Vbe {
    pub vram: Vec<u8>,
    /// The bytes of it that the VESA BIOS has, a power of two from
    /// `VRAM_SIZE` on: what it reports, banks, clears and shows modes in.
    /// All of `vram` but on a ToadForce, whose own memory goes on after it.
    /// In a larger mode it can be more than `total` (`Bus::mode_memory`).
    pub memory: usize,
    /// What function 00h reports of it, and the modes up to 1024x768 have.
    pub total: usize,
    /// The modes the BIOS lists after its adapter's own (`modes`):
    /// `HIGHER_MODES` and those the user set (`vesa_setup`).
    pub added: Vec<VbeMode>,
    /// The VBE mode set, if one is, or on an S3 the mode its registers
    /// describe (`video::s3`).
    pub mode: Option<VbeMode>,
    /// Where the linear frame buffer is, if it is: always at `LFB_BASE`,
    /// but where an S3's registers put it.
    pub lfb_base: crate::voodoo::watch::Watched<Option<u32>>,
    /// The mode was set with the linear frame buffer (bit 14).
    pub lfb: bool,
    /// Window A's position in video memory, in 64 KB units.
    pub bank: u32,
    /// Bytes per scan line.
    pub pitch: u32,
    /// Byte offset of the displayed picture, as set, and as the display
    /// uses it since the last vertical retrace.
    pub start: u32,
    pub latched_start: u32,
    /// CRTC register 69h: bits 16-23 of the display start in doublewords,
    /// above the VGA's Start Address registers (as on S3 cards).
    pub start_high: u8,
    /// What the host's byte addresses into video memory are XORed with:
    /// a Vérité's MemEndian byte swapping for its big-endian RISC. A swap
    /// sends wider accesses through bytes but for half-words with halves
    /// swapped. Set from the card's registers, not saved.
    pub host_xor: usize,
    /// What the display's byte addresses are XORed with: a Vérité's CRTC
    /// shows pixels in its RISC's byte order.
    pub scan_xor: usize,
}

impl Default for Vbe {
    fn default() -> Self {
        Self::new()
    }
}

impl Vbe {
    pub fn new() -> Self {
        Self {
            vram: vec![0; VRAM_SIZE],
            memory: VRAM_SIZE,
            total: VRAM_SIZE,
            added: Vec::new(),
            mode: None,
            lfb_base: crate::voodoo::watch::Watched::new(Some(LFB_BASE as u32)),
            lfb: false,
            bank: 0,
            pitch: 0,
            start: 0,
            latched_start: 0,
            start_high: 0,
            host_xor: 0,
            scan_xor: 0,
        }
    }

    /// The modes the BIOS of `adapter`, which this memory is on, lists.
    pub fn listed(&self, adapter: Adapter) -> impl Iterator<Item = VbeMode> {
        modes(adapter).copied().chain(self.added.iter().copied())
    }

    /// The BIOS's mode `number`: `adapter_mode`, or one the user added.
    pub fn bios_mode(&self, number: u16, adapter: Adapter) -> Option<VbeMode> {
        let added = || self.added.iter().find(|m| m.number == number & MODE_NUMBER);
        adapter_mode(number, adapter).or_else(|| added().copied())
    }

    /// Switch to `mode`, clearing video memory unless `keep` is set.
    pub fn set_mode(&mut self, mode: &VbeMode, lfb: bool, keep: bool) {
        self.mode = Some(*mode);
        self.lfb = lfb;
        self.bank = 0;
        self.pitch = mode.pitch();
        self.start = 0;
        self.latched_start = 0;
        self.start_high = 0;
        if !keep {
            self.vram[..self.memory].fill(0);
        }
    }

    /// Give the card `bytes` of video memory, a power of two and
    /// `VRAM_SIZE` at least: what is there stays, as far as it fits.
    pub fn resize(&mut self, bytes: usize) {
        debug_assert!(bytes.is_power_of_two() && bytes >= VRAM_SIZE);
        // The memory's size is part of `Bus::banshee_direct`'s answer.
        crate::voodoo::watch::bump();
        self.vram.resize(bytes, 0);
        self.vram.shrink_to_fit();
    }

    /// Back to the standard VGA modes.
    pub fn reset(&mut self) {
        self.mode = None;
        self.lfb = false;
    }

    /// Where a byte of the window at A0000h is in video memory.
    #[inline]
    pub fn window_offset(&self, offset: usize) -> usize {
        ((self.bank as usize * WINDOW_SIZE + offset) & (self.memory - 1)) ^ self.host_xor
    }

    /// Where `len` bytes at physical address `addr` are in the linear
    /// frame buffer, if they are all there.
    #[inline]
    pub fn lfb_offset(&self, addr: usize, len: usize) -> Option<usize> {
        let offset = addr.checked_sub((*self.lfb_base)? as usize)?;
        if offset + len > self.vram.len() {
            return None;
        }
        match self.host_xor {
            0 => Some(offset),
            x if len == 1 || x == 2 && len == 2 && offset & 1 == 0 => Some(offset ^ x),
            _ => None,
        }
    }

    /// Read the video memory from byte `offset` on as the PC sees it: with
    /// a Vérité's byte swapping (`host_xor`). All of `data` is inside.
    pub fn host_read(&self, offset: usize, data: &mut [u8]) {
        match self.host_xor {
            0 => data.copy_from_slice(&self.vram[offset..offset + data.len()]),
            x => {
                for (at, byte) in (offset..).zip(data) {
                    *byte = self.vram[at ^ x];
                }
            }
        }
    }

    /// Write `data` into the video memory from byte `offset` on, as
    /// `host_read` reads it.
    pub fn host_write(&mut self, offset: usize, data: &[u8]) {
        match self.host_xor {
            0 => self.vram[offset..offset + data.len()].copy_from_slice(data),
            x => {
                for (at, &byte) in (offset..).zip(data) {
                    self.vram[at ^ x] = byte;
                }
            }
        }
    }

    /// Whether `host_read` from byte `offset` on gives `data`.
    pub fn host_holds(&self, offset: usize, data: &[u8]) -> bool {
        match self.host_xor {
            0 => self.vram.get(offset..offset + data.len()) == Some(data),
            x => (offset..)
                .zip(data)
                .all(|(at, byte)| self.vram.get(at ^ x) == Some(byte)),
        }
    }

    /// The rows of the picture (in frame rows) that `len` bytes of video
    /// memory at `offset` are in, as (first, after last), if they show. A
    /// range that begins before the display start is in the rows of its
    /// bytes from the start on.
    pub fn frame_rows(&self, offset: usize, len: usize) -> Option<(u32, u32)> {
        let mode = self.mode?;
        let pitch = self.pitch.max(1) as usize;
        let start = self.latched_start as usize;
        let end = offset + len;
        if end <= start {
            return None;
        }
        let first = offset.saturating_sub(start) / pitch;
        let last = (end - 1 - start) / pitch;
        if first >= mode.height as usize {
            return None;
        }
        let scale = self.scale() as usize;
        Some(((first * scale) as u32, ((last + 1).min(mode.height as usize) * scale) as u32))
    }

    /// The bytes of video memory the picture shown takes, from its first
    /// to past its last: the mode's rows from the display start.
    pub fn picture(&self) -> Option<(u64, u64)> {
        let mode = self.mode?;
        let start = self.latched_start as u64;
        Some((start, start + self.pitch as u64 * mode.height as u64))
    }

    /// Small modes are shown doubled.
    pub fn scale(&self) -> u32 {
        match self.mode {
            Some(mode) if mode.width < 640 => 2,
            _ => 1,
        }
    }

    /// The size of the picture: the mode's, doubled if it is small.
    pub fn frame_size(&self) -> Option<(u32, u32)> {
        let mode = self.mode?;
        let scale = self.scale();
        Some((mode.width as u32 * scale, mode.height as u32 * scale))
    }

    /// Scan lines of video memory at the current pitch.
    pub fn max_lines(&self) -> u32 {
        (self.memory as u32) / self.pitch.max(1)
    }
}

impl Vbe {
    /// `save`, where `settle` puts what a display adapter that draws on
    /// the host has drawn into the video memory's bytes as written in
    /// the state, so that the memory itself doesn't change.
    pub fn save_settled(&self, w: &mut crate::savestate::Writer, settle: impl FnOnce(&mut [u8])) {
        use crate::savestate::State;
        let Vbe {
            vram,
            // In a section of their own, and only where they aren't 4 MB
            // and none (`save_modes`).
            memory: _,
            total: _,
            added: _,
            mode,
            lfb_base,
            lfb,
            bank,
            pitch,
            start,
            latched_start,
            start_high,
            host_xor: _,
            scan_xor: _,
        } = self;
        vram.save(w);
        let end = w.buf.len();
        settle(&mut w.buf[end - vram.len()..end]);
        mode.map_or(0, |m| m.number).save(w);
        mode.map_or((0, 0, 0), |m| (m.width, m.height, m.bpp)).save(w);
        lfb_base.save(w);
        crate::savestate::State::save(&(*lfb, *bank, *pitch), w);
        crate::savestate::State::save(&(*start, *latched_start, *start_high), w);
    }
}

impl Vbe {
    /// The memory the BIOS has and the modes added to its list, for a
    /// saved state (`Bus::vesa_set`).
    pub fn save_modes(&self, w: &mut crate::savestate::Writer) {
        use crate::savestate::State;
        (self.memory as u32).save(w);
        (self.total as u32).save(w);
        (self.added.len() as u8).save(w);
        for m in &self.added {
            State::save(&(m.number, (m.width, m.height, m.bpp)), w);
        }
    }

    /// Load what `save_modes` saved, over the memory loaded before.
    pub fn load_modes(
        &mut self,
        r: &mut crate::savestate::Reader,
    ) -> crate::savestate::Result<()> {
        use super::vesa_setup::{DEPTHS, HEIGHTS, WIDTHS};
        use crate::savestate::{State, StateError};
        let (mut memory, mut total, mut count) = (0u32, 0u32, 0u8);
        memory.load(r)?;
        total.load(r)?;
        count.load(r)?;
        let (memory, total) = (memory as usize, total as usize);
        let sizes = memory.is_power_of_two() && total.is_power_of_two();
        if !sizes || total < VRAM_SIZE || memory < total || self.vram.len() < memory {
            let what = "video memory of another size than its VESA BIOS has";
            return Err(StateError::Invalid(what.into()));
        }
        self.memory = memory;
        self.total = total;
        self.added.clear();
        for _ in 0..count {
            let (mut number, mut size) = (0u16, (0u16, 0u16, 0u8));
            number.load(r)?;
            size.load(r)?;
            let (width, height, bpp) = size;
            // Each number once, so the list is no longer than the callers'
            // block has room for.
            let can_be_set = is_large(number)
                && WIDTHS.contains(&u32::from(width))
                && HEIGHTS.contains(&u32::from(height))
                && DEPTHS.contains(&bpp);
            if !can_be_set || self.added.iter().any(|m| m.number == number) {
                let what = "a VESA mode that no setting adds";
                return Err(StateError::Invalid(what.into()));
            }
            let timing = CrtTiming::for_size(width, height);
            let mode = VbeMode { number, width, height, bpp, timing };
            if mode.picture_bytes() > total {
                let what = "a VESA mode that its video memory can't show";
                return Err(StateError::Invalid(what.into()));
            }
            self.added.push(mode);
        }
        // The mode on the screen, saved by its number and size, has the
        // timing of the user's own size.
        if let Some(mode) = &mut self.mode
            && let Some(own) = self.added.iter().find(|m| m.number == mode.number)
        {
            mode.timing = own.timing;
        }
        Ok(())
    }
}

/// The mode is saved by its number, and found again among the modes.
impl crate::savestate::State for Vbe {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.save_settled(w, |_| {});
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let Vbe {
            vram,
            memory: _,
            total: _,
            added: _,
            mode,
            lfb_base,
            lfb,
            bank,
            pitch,
            start,
            latched_start,
            start_high,
            host_xor: _,
            scan_xor: _,
        } = self;
        // The memory's size is part of `Bus::banshee_direct`'s answer.
        crate::voodoo::watch::bump();
        vram.load(r)?;
        let mut number = 0u16;
        number.load(r)?;
        let mut size = (0u16, 0u16, 0u8);
        size.load(r)?;
        lfb_base.load(r)?;
        // A mode of the list, or one an S3's registers made.
        *mode = match (number, size) {
            (_, (0, _, _)) => None,
            (n, (width, height, bpp)) => {
                Some(find_mode(n, bpp == 24).unwrap_or(VbeMode { number: n, width, height, bpp, timing: timing_for(height) }))
            }
        };
        lfb.load(r)?;
        bank.load(r)?;
        pitch.load(r)?;
        start.load(r)?;
        latched_start.load(r)?;
        start_high.load(r)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savestate::{Reader, State, Writer};

    /// A damaged state's modes that no setting makes are refused: the
    /// BIOS would divide by the bytes of a picture without any, and write
    /// a list of too many past the block it answers in.
    #[test]
    fn a_state_brings_only_modes_that_the_settings_make() {
        let load = |modes: &[(u16, (u16, u16, u8))]| {
            let mut w = Writer::new();
            (VRAM_SIZE as u32, VRAM_SIZE as u32).save(&mut w);
            (modes.len() as u8).save(&mut w);
            for mode in modes {
                mode.save(&mut w);
            }
            Vbe::new().load_modes(&mut Reader::new(&w.buf))
        };
        let own = (USER_NUMBERS, (854, 480, 8));
        assert!(load(&[own, (0x107, (1280, 1024, 8))]).is_ok());
        assert!(load(&[own, own]).is_err(), "one number twice");
        for damaged in [
            (USER_NUMBERS, (854, 480, 0)),
            (USER_NUMBERS, (854, 480, 12)),
            (USER_NUMBERS, (0, 0, 8)),
            (USER_NUMBERS, (854, 8, 8)),
            (USER_NUMBERS, (1920, 1080, 32)),
            (USER_NUMBERS_END, (854, 480, 8)),
            (0x13, (854, 480, 8)),
        ] {
            assert!(load(&[damaged]).is_err(), "{damaged:?}");
        }
    }
}
