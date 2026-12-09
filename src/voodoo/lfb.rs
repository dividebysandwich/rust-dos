//! The linear frame buffer: the host writing pixels (colour, alpha,
//! depth) straight into the frame buffer in the formats lfbMode selects,
//! with or without the pixel pipeline, and reading them back. From
//! DOSBox-X's `lfb_w` and `lfb_r` (voodoo_emu.cpp).

use super::raster;
use super::regs::*;
use super::tables::{extract_1555, extract_555x, extract_565, extract_5551, extract_x555};
use super::workers::{Buffer, Word};
use super::{LOG_RESERVED, NONE, Voodoo};

/// What a write carries for each of its (up to) two pixels, four bits a
/// pixel.
const RGB: u32 = 1;
const ALPHA: u32 = 2;
const DEPTH: u32 = 4;
/// The depth in the upper half of a 32-bit write, for its one pixel.
const DEPTH_MSW: u32 = 8;

/// Where a run of dwords written to the card's window goes, when all of
/// them go to the frame buffer or the card's memory (`memory_run`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryRun {
    /// A Voodoo Graphics' or Voodoo2's linear frame buffer, whose writes
    /// go through its FIFO one by one.
    Fifo,
    /// A Banshee's 3D linear frame buffer, from this dword of the window
    /// (`lfb_run`).
    Lfb(u32),
    /// A Banshee's memory through BAR1, from this address (`linear_run`).
    Linear(u32),
}

/// The rows of a buffer `height` rows high that a read of row `row`
/// brings up to date: the band of 32 the row is in and the next, 32
/// being the height of a row of tiles.
fn lfb_band(row: u32, height: u32) -> (u32, u32) {
    let top = (row / 32 * 32).min(height);
    (top, (top + 64).min(height))
}

/// The words or pixels a string move through the pixel pipeline holds
/// before they go out together (`Voodoo::lfb_pipeline_run`).
const RUN_OUT: usize = 4096;

/// A dword written to the frame buffer, as lfbMode's format reads it:
/// what it carries for each of its (up to) two pixels (`mask`, four bits
/// a pixel), their colours as ARGB and their depths, and where the first
/// is.
#[derive(Clone, Copy)]
struct LfbPixels {
    mask: u32,
    argb: [u32; 2],
    depth: [i32; 2],
    x: i32,
    y: i32,
}

/// What `Voodoo::lfb_pipeline_run` has written and not yet given out:
/// the words for the queue, the pixels for the recording (X, row, the
/// colour and the auxiliary value), and the stipple pattern and pixel
/// counters after them.
struct LfbOut {
    words: Vec<Word>,
    shown: Vec<super::MirrorPixel>,
    stipple: u32,
    stats: raster::Stats,
}

/// Whether lfbMode selects a format, rather than a reserved one.
fn lfb_format_known(lfb_mode: u32) -> bool {
    matches!(lfb_mode & 0xF, 0..=2 | 4 | 5 | 12..=15)
}

/// The pixels of `data`, written to dword `offset` of the window with
/// `mem_mask` selecting the halves written, in the format `lfb_mode`
/// selects: None in a reserved one. What a format doesn't give comes
/// from zaColor, `za`. A Banshee's rows are 2048 pixels apart, a
/// Voodoo2's 1024.
#[inline(always)]
fn lfb_pixels(
    lfb_mode: u32,
    za: u32,
    banshee: bool,
    offset: u32,
    mut data: u32,
    mut mem_mask: u32,
) -> Option<LfbPixels> {
    if lfb_mode & (1 << 12) != 0 {
        data = data.swap_bytes();
        mem_mask = mem_mask.swap_bytes();
    }
    if lfb_mode & (1 << 11) != 0 {
        data = data.rotate_left(16);
        mem_mask = mem_mask.rotate_left(16);
    }
    let (a, z) = (za >> 24, (za & 0xFFFF) as i32);
    let halves = [data & 0xFFFF, data >> 16];
    let lanes = (lfb_mode >> 9) & 3;
    let argb = |a: u32, (r, g, b): (u32, u32, u32)| {
        let (r, b) = if lanes & 1 != 0 { (b, r) } else { (r, b) };
        a << 24 | r << 16 | g << 8 | b
    };
    let x555 = |half| if lanes < 2 { extract_x555(half) } else { extract_555x(half) };
    let argb1555 = |half| {
        let (a, rgb) = if lanes < 2 {
            let (a, r, g, b) = extract_1555(half);
            (a, (r, g, b))
        } else {
            let (r, g, b, a) = extract_5551(half);
            (a, (r, g, b))
        };
        argb(a, rgb)
    };
    // With two pixels a dword, the 16-bit formats, or one.
    let (mask, argb, depth, two) = match lfb_mode & 0xF {
        // 16-bit colours.
        0 => (RGB | RGB << 4, halves.map(|h| argb(a, extract_565(h))), [z; 2], true),
        1 => (RGB | RGB << 4, halves.map(|h| argb(a, x555(h))), [z; 2], true),
        2 => ((RGB | ALPHA) | (RGB | ALPHA) << 4, halves.map(argb1555), [z; 2], true),
        // 32-bit colours.
        4 => {
            let rgb = if lanes < 2 {
                (data >> 16 & 0xFF, data >> 8 & 0xFF, data & 0xFF)
            } else {
                (data >> 24, data >> 16 & 0xFF, data >> 8 & 0xFF)
            };
            (RGB, [argb(a, rgb), 0], [z; 2], false)
        }
        5 => {
            let bytes = [data >> 24, data >> 16 & 0xFF, data >> 8 & 0xFF, data & 0xFF];
            let pixel = if lanes < 2 {
                argb(bytes[0], (bytes[1], bytes[2], bytes[3]))
            } else {
                argb(bytes[3], (bytes[0], bytes[1], bytes[2]))
            };
            (RGB | ALPHA, [pixel, 0], [z; 2], false)
        }
        // Depth and a 16-bit colour.
        12 => {
            let pixel = argb(a, extract_565(halves[0]));
            (RGB | DEPTH_MSW, [pixel, 0], [(data >> 16) as i32, z], false)
        }
        13 => {
            let pixel = argb(a, x555(halves[0]));
            (RGB | DEPTH_MSW, [pixel, 0], [(data >> 16) as i32, z], false)
        }
        14 => {
            let pixel = argb1555(halves[0]);
            (RGB | ALPHA | DEPTH_MSW, [pixel, 0], [(data >> 16) as i32, z], false)
        }
        // Two 16-bit depths.
        15 => (DEPTH | DEPTH << 4, [a << 24; 2], [halves[0] as i32, halves[1] as i32], true),
        _ => return None,
    };
    let offset = if two { offset << 1 } else { offset };
    let (x, y) = if banshee {
        ((offset & 0x7FF) as i32, ((offset >> 11) & 0x7FF) as i32)
    } else {
        ((offset & 0x3FF) as i32, ((offset >> 10) & 0x3FF) as i32)
    };
    let mut mask = mask;
    if mem_mask & 0xFFFF == 0 {
        mask &= !(0x0F - DEPTH_MSW);
    }
    if mem_mask & 0xFFFF_0000 == 0 {
        mask &= !(0xF0 + DEPTH_MSW);
    }
    Some(LfbPixels { mask, argb, depth, x, y })
}

impl Voodoo {
    /// Where the dwords written to the `len` bytes of the window from
    /// `offset` on go, if all of them go to the frame buffer or the card's
    /// memory, where they change no register or the window's layout. A
    /// string move's writes there can go in one call, in order
    /// (`Bus::move_to_voodoo`).
    pub fn memory_run(&self, offset: u32, len: u32) -> Option<MemoryRun> {
        let end = offset.checked_add(len)?;
        if self.banshee.is_none() {
            return (offset >= 0x40_0000 && end <= 0x80_0000).then_some(MemoryRun::Fifo);
        }
        let lfb = self.lfb_run(offset, len).map(MemoryRun::Lfb);
        lfb.or_else(|| self.linear_run(offset, len).map(MemoryRun::Linear))
    }

    /// Where the `len` bytes of a Banshee's window from `offset` on are in
    /// its 3D engine's linear frame buffer, all of them: the dword
    /// `lfb_write` takes for the first.
    pub fn lfb_run(&self, offset: u32, len: u32) -> Option<u32> {
        let end = offset.checked_add(len)?;
        let lfb = 0x100_0000..=0x200_0000;
        (self.banshee.is_some() && lfb.contains(&offset) && lfb.contains(&end))
            .then_some((offset & 0xFF_FFFC) >> 2)
    }

    /// Where the `len` bytes of a Banshee's window from `offset` on are in
    /// its memory, all of them through BAR1 below the tile base, one
    /// after the other, and outside the command FIFOs' rings: the first
    /// byte's address, for `banshee_memory_write`.
    pub fn linear_run(&self, offset: u32, len: u32) -> Option<u32> {
        use super::banshee::LINEAR;
        let b = self.banshee.as_ref()?;
        let end = offset.checked_add(len)?;
        if offset < LINEAR || end > 2 * LINEAR {
            return None;
        }
        let addr = b.linear_run(offset - LINEAR, len)?;
        let ring = b
            .fifo
            .iter()
            .any(|f| f.enabled && f.base < addr + len && addr < f.end);
        (!ring).then_some(addr)
    }

    /// A write to the frame buffer at dword `offset` of the window: `data`,
    /// of which `mem_mask` selects the halves written (`lfb_w`).
    pub(crate) fn lfb_write(&mut self, offset: u32, data: u32, mem_mask: u32) {
        self.mirror_sync();
        self.lfb_write_with(offset, data, mem_mask, &mut None);
    }

    /// Whole dwords written to the frame buffer from dword `offset` of
    /// the window on, one after the other, as `lfb_write` writes them:
    /// a string move into the linear frame buffer. Through the pixel
    /// pipeline, the pipeline's state is read once for all of them, and
    /// where the pipeline reads the buffers, the drawing queued before is
    /// done once too, as nothing between the writes changes either. For
    /// the same reason the OpenGL renderer's recording takes the buffers'
    /// layout once (`mirror_sync`), and a pipeline that doesn't read the
    /// buffers takes all the dwords in one call (`lfb_pipeline_run`).
    pub fn lfb_write_run(&mut self, offset: u32, data: impl IntoIterator<Item = u32>) {
        self.mirror_sync();
        let mut data = data.into_iter().peekable();
        if data.peek().is_none() {
            return;
        }
        let mut pipeline = None;
        let lfb_mode = self.reg[LFB_MODE];
        if lfb_mode & (1 << 8) != 0
            && lfb_format_known(lfb_mode)
            && let Some(dest) = self.lfb_dest(lfb_mode)
        {
            self.hold_shown(dest);
            let st = self.raster_state(dest, 0);
            if !raster::lfb_reads_buffers(&st) {
                let (za, banshee) = (self.reg[ZA_COLOR], self.banshee.is_some());
                let pixels = (0..).zip(data).filter_map(|(i, value)| {
                    lfb_pixels(lfb_mode, za, banshee, offset.wrapping_add(i), value, u32::MAX)
                });
                let before = self.lfb_pipeline_dwords;
                self.lfb_pipeline_run(&st, dest, pixels);
                self.lfb_writes += self.lfb_pipeline_dwords - before;
                return;
            }
            self.flush();
            pipeline = Some(st);
        }
        for (i, value) in (0..).zip(data) {
            self.lfb_write_with(offset.wrapping_add(i), value, u32::MAX, &mut pipeline);
        }
    }

    /// The colour buffer lfbMode's writes go to, as a word offset: None
    /// where it isn't in the memory, or lfbMode selects a reserved one.
    fn lfb_dest(&self, lfb_mode: u32) -> Option<usize> {
        let buffer = match (lfb_mode >> 4) & 3 {
            // A Banshee writes where colBufferAddr says.
            _ if self.banshee.is_some() => 0,
            0 => self.fbi.frontbuf,
            1 => self.fbi.backbuf,
            _ => return None,
        };
        let offs = self.fbi.rgboffs[buffer as usize];
        (offs != NONE).then_some(offs as usize / 2)
    }

    /// `lfb_write`, with the pipeline's state from an earlier write of
    /// the same run in `pipeline`, or put there.
    fn lfb_write_with(
        &mut self,
        offset: u32,
        data: u32,
        mem_mask: u32,
        pipeline: &mut Option<raster::RasterState>,
    ) {
        self.lfb_writes += 1;
        let lfb_mode = self.reg[LFB_MODE];
        let (za, banshee) = (self.reg[ZA_COLOR], self.banshee.is_some());
        let Some(pixels) = lfb_pixels(lfb_mode, za, banshee, offset, data, mem_mask) else {
            return;
        };
        let LfbPixels { mut mask, argb, depth, mut x, y } = pixels;
        if !banshee && (lfb_mode >> 4) & 3 > 1 {
            self.log_once(
                LOG_RESERVED,
                "[3DFX] A frame buffer write to a reserved buffer is ignored",
            );
            return;
        }
        let Some(dest) = self.lfb_dest(lfb_mode) else {
            return;
        };
        self.hold_shown(dest);
        let fbz = self.reg[FBZ_MODE];

        if lfb_mode & (1 << 8) == 0 {
            // Straight into the buffers, or behind the jobs queued.
            let scry = if lfb_mode & (1 << 13) != 0 {
                (self.fbi.yorigin as i32 - y) & self.fbi.ymask
            } else {
                y
            };
            if scry < 0 {
                return;
            }
            // Right of the row or below the buffer, in other rows' memory,
            // which other workers draw: after them.
            if (x + 2 > self.fbi.rowpixels as i32 || scry >= self.fbi.height as i32) && self.writes_queue() {
                self.flush();
            }
            let queue = self.writes_queue();
            let mut words = [Word { row: scry as u16, at: 0, value: 0 }; 4];
            let mut queued = 0;
            // The pixels written, for the OpenGL renderer: X, and the
            // colour and auxiliary values.
            let mut written = [(0i32, None, None); 2];
            let mut count = 0;
            let ram = &self.fbi.ram;
            let (stride, aux_stride) = (self.fbi.stride, self.fbi.aux_stride);
            let color_row = dest + stride.row(scry as usize);
            let aux = self.fbi.auxoffs;
            let aux_row = aux as usize / 2 + aux_stride.row(scry as usize);
            let dither = fbz & (1 << 8) != 0;
            let tables = super::tables::tables();
            let lookup = if fbz & (1 << 11) == 0 { &tables.dither4 } else { &tables.dither2 };
            let alpha_planes = fbz & (1 << 18) != 0;
            let mut pix = 0;
            while mask != 0 {
                if mask & 0x0F != 0 {
                    let has_rgb = mask & RGB != 0;
                    let has_alpha = mask & ALPHA != 0 && alpha_planes;
                    let has_depth = mask & (DEPTH | DEPTH_MSW) != 0 && !alpha_planes;
                    let mut put = |at: usize, value: u16| {
                        if queue {
                            words[queued].at = at as u32;
                            words[queued].value = value;
                            queued += 1;
                        } else {
                            ram.set(at, value);
                        }
                    };
                    let mut color = None;
                    let at = color_row + stride.col(x as usize);
                    if has_rgb && at < ram.len() {
                        let c = argb[pix];
                        let (r, g, b) = (c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF);
                        let value = if dither {
                            let at = ((y & 3) as usize) << 11 | ((x & 3) as usize) << 1;
                            (lookup[at | (r as usize) << 3] as u16) << 11
                                | (lookup[at | (g as usize) << 3 | 1] as u16) << 5
                                | lookup[at | (b as usize) << 3] as u16
                        } else {
                            ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
                        };
                        put(at, value);
                        color = Some(value);
                    }
                    let mut auxval = None;
                    let at = aux_row + aux_stride.col(x as usize);
                    if aux != NONE && at < ram.len() && (has_alpha || has_depth) {
                        let value = if has_alpha {
                            (argb[pix] >> 24) as u16
                        } else {
                            depth[pix] as u16
                        };
                        put(at, value);
                        auxval = Some(value);
                    }
                    self.stats.pixels_out += 1;
                    written[count] = (x, color, auxval);
                    count += 1;
                }
                x += 1;
                mask >>= 4;
                pix += 1;
            }
            if queued > 0 {
                let depth = (aux != NONE).then(|| Buffer::new(aux as usize / 2, aux_stride));
                let buffers = [Some(Buffer::new(dest, stride)), depth];
                self.queue_words(&words[..queued], buffers);
            }
            for &(x, color, auxval) in &written[..count] {
                self.mirror_pixel(dest, x, scry, color, auxval);
            }
        } else {
            // Through the pixel pipeline. One that reads the buffers needs
            // them up to date; one that doesn't writes what depends on
            // the write alone, which goes behind the drawing queued as
            // the writes past the pipeline do.
            let st = match pipeline {
                Some(st) => st,
                None => {
                    let st = self.raster_state(dest, 0);
                    if raster::lfb_reads_buffers(&st) {
                        self.flush();
                    }
                    pipeline.insert(st)
                }
            };
            if !raster::lfb_reads_buffers(st) {
                self.lfb_pipeline_run(st, dest, [pixels]);
                return;
            }
            let mut stipple = self.reg[STIPPLE];
            let mut stats = self.stats;
            let mut pix = 0;
            let scry = raster::screen_y(st, y, fbz & (1 << 17) != 0);
            let mut written = [0i32; 2];
            let mut count = 0;
            while mask != 0 {
                if mask & 0x0F != 0 {
                    raster::lfb_pixel(st, x, y, argb[pix], depth[pix], &mut stipple, &mut stats);
                    written[count] = x;
                    count += 1;
                }
                x += 1;
                mask >>= 4;
                pix += 1;
            }
            if stipple != self.reg[STIPPLE] {
                self.reg[STIPPLE] = stipple;
                self.raster_changed();
            }
            self.stats = stats;
            // What the pipeline left, from the memory.
            for &x in &written[..count] {
                self.mirror_written(dest, x, scry, fbz & (1 << 10) != 0);
            }
        }
        self.mark_drawn(dest);
    }

    /// Dwords' pixels through a pixel pipeline with state `st` that
    /// doesn't read the buffers (`raster::lfb_reads_buffers`), into colour
    /// buffer `dest`: what it writes goes behind the drawing queued, as
    /// the writes past the pipeline do, and to the OpenGL renderer's
    /// recording. Neither waits for the drawing before it, nor reads the
    /// GPU's pictures back: a game that draws sprites this way between
    /// its triangles (Streets of SimCity's dashboard) would wait for both
    /// several times a frame. A string move's dwords come here together,
    /// and what they write goes out every `RUN_OUT` words or pixels
    /// (`lfb_pipeline_out`), as the dword by dword writes would leave it:
    /// those go out after each dword, and cost more than their pixels.
    fn lfb_pipeline_run(
        &mut self,
        st: &raster::RasterState,
        dest: usize,
        pixels: impl IntoIterator<Item = LfbPixels>,
    ) {
        let flip = st.fbz_mode & (1 << 17) != 0;
        let (rowpixels, height) = (self.fbi.rowpixels as i32, self.fbi.height as i32);
        let len = self.fbi.ram.len();
        let recording = self.recording();
        let mut queue = self.writes_queue();
        let mut out = LfbOut {
            words: std::mem::take(&mut self.lfb_words),
            shown: std::mem::take(&mut self.lfb_shown),
            stipple: self.reg[STIPPLE],
            stats: self.stats,
        };
        let mut dwords = 0;
        for LfbPixels { mut mask, argb, depth, mut x, y } in pixels {
            dwords += 1;
            let scry = raster::screen_y(st, y, flip);
            // Right of the row or below the buffer, in other rows' memory,
            // which other workers draw: after them, and after the writes
            // before it.
            if x + 2 > rowpixels || scry >= height {
                self.lfb_pipeline_out(dest, &mut out);
                if self.writes_queue() {
                    self.flush();
                }
                queue = self.writes_queue();
                (out.stipple, out.stats) = (self.reg[STIPPLE], self.stats);
            }
            let row = scry.max(0) as u16;
            for pix in 0..2 {
                if mask & 0x0F != 0 {
                    let (stipple, stats) = (&mut out.stipple, &mut out.stats);
                    let written =
                        raster::lfb_pixel_out(st, x, y, argb[pix], depth[pix], stipple, stats);
                    // A word past the memory is neither written nor
                    // recorded, as `mirror_written` records none for the
                    // other writes through the pipeline.
                    let written = written.map(|word| word.filter(|&(at, _)| at < len));
                    for (at, value) in written.into_iter().flatten() {
                        if queue {
                            out.words.push(Word { row, at: at as u32, value });
                        } else {
                            self.fbi.ram.set(at, value);
                        }
                    }
                    if recording && written != [None; 2] {
                        let [color, aux] = written.map(|word| word.map(|(_, value)| value));
                        out.shown.push((x, scry, color, aux));
                    }
                }
                x += 1;
                mask >>= 4;
            }
            if out.words.len() + out.shown.len() >= RUN_OUT {
                self.lfb_pipeline_out(dest, &mut out);
                queue = self.writes_queue();
            }
        }
        self.lfb_pipeline_out(dest, &mut out);
        self.lfb_pipeline_dwords += dwords;
        // Empty now: their room for the next call.
        (self.lfb_words, self.lfb_shown) = (out.words, out.shown);
    }

    /// What `lfb_pipeline_run` has written since it last came here, out:
    /// the stipple pattern and the pixel counters, the words queued, the
    /// pixels to the recording, and the buffer drawn (`mark_drawn`).
    fn lfb_pipeline_out(&mut self, dest: usize, out: &mut LfbOut) {
        self.lfb_pipeline_outs += 1;
        if out.stipple != self.reg[STIPPLE] {
            self.reg[STIPPLE] = out.stipple;
            self.raster_changed();
        }
        self.stats = out.stats;
        if !out.words.is_empty() {
            let aux = self.fbi.auxoffs;
            let depth = (aux != NONE).then(|| Buffer::new(aux as usize / 2, self.fbi.aux_stride));
            self.queue_words(&out.words, [Some(Buffer::new(dest, self.fbi.stride)), depth]);
            out.words.clear();
        }
        self.mirror_pixels(dest, &out.shown);
        out.shown.clear();
        self.mark_drawn(dest);
    }

    /// A read of the frame buffer at dword `offset` of the window: two
    /// 16-bit pixels of the buffer lfbMode selects (`lfb_r`).
    pub(crate) fn lfb_read(&self, offset: u32) -> u32 {
        let lfb_mode = self.reg[LFB_MODE];
        let (x, y) = if self.banshee.is_some() {
            (((offset << 1) & 0x7FE) as usize, ((offset >> 10) & 0x7FF) as i32)
        } else {
            (((offset << 1) & 0x3FE) as usize, ((offset >> 9) & 0x3FF) as i32)
        };
        let (offs, stride) = match (lfb_mode >> 6) & 3 {
            0 => (self.fbi.rgboffs[self.fbi.frontbuf as usize], self.fbi.stride),
            1 => (self.fbi.rgboffs[self.fbi.backbuf as usize], self.fbi.stride),
            2 => (self.fbi.auxoffs, self.fbi.aux_stride),
            _ => (NONE, self.fbi.stride),
        };
        if offs == NONE {
            return 0xFFFF_FFFF;
        }
        let scry = if lfb_mode & (1 << 13) != 0 {
            (self.fbi.yorigin as i32 - y) & self.fbi.ymask
        } else {
            y
        };
        if scry < 0 {
            return 0xFFFF_FFFF;
        }
        // The rows around the pixel read: a program reading one pixel
        // mostly reads its neighbours after it, and each read back from
        // the OpenGL renderer waits for the GPU. A game that tests a few
        // depths a frame (3DMark 2000's lens flares) then doesn't wait
        // for the whole buffer, and one that reads all of it reads it in
        // a few bands, the GPU idle after the first. A row below the
        // buffer is in another buffer's memory, or none: all of it.
        if scry as u32 >= self.fbi.height {
            self.catch_up();
        } else {
            let (top, bottom) = lfb_band(scry as u32, self.fbi.height);
            let (top, bottom) = (
                super::mirror::span(stride, top) as u32 * 2,
                super::mirror::span(stride, bottom) as u32 * 2,
            );
            self.catch_up_in(Some((
                offs.saturating_add(top),
                offs.saturating_add(bottom),
            )));
        }
        let row = offs as usize / 2 + stride.row(scry as usize);
        let ram = &self.fbi.ram;
        let word = |x: usize| {
            let at = row + stride.col(x);
            if at < ram.len() { ram.get(at) as u32 } else { 0xFFFF }
        };
        if row + stride.col(x) >= ram.len() {
            return 0xFFFF_FFFF;
        }
        let mut data = word(x) | word(x + 1) << 16;
        if lfb_mode & (1 << 15) != 0 {
            data = data.rotate_left(16);
        }
        if lfb_mode & (1 << 16) != 0 {
            data = data.swap_bytes();
        }
        data
    }
}
