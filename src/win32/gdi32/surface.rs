//! What GDI draws on: the screen (the picture in video memory, the
//! desktop's or that of the mode DirectDraw set), a bitmap of GDI's
//! own, or a DIB section in the program's memory. A bitmap of GDI's has
//! its bits in the emulator, or, in Windows 3.1's GDI heap of a program
//! with the shim, where its device BITMAP says in the program's memory
//! (`gdi_heap`). A drawing function loads the rows it draws on into a
//! `Surface` (a blit only the columns it works on), works on their
//! pixels as the bitmap stores them, and stores them back. The screen's
//! rows are 32 bits a pixel here whatever the mode's depth is (16 and 24
//! bits are converted as they are loaded and stored), but in a mode of
//! 256 colours they are its 8-bit pixels, indices into the system
//! palette, as are those of GDI's 8-bit bitmaps (`device`).
//!
//! Colors are COLORREFs (0x00BBGGRR); a pixel's value is what its bits
//! say, an index into the color table for 8 bits a pixel and fewer.

use super::{Rect, gdi};
use crate::cpu::Cpu;
use crate::win32::shims::win31::gdi_heap;

/// What a surface is the pixels of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Screen,
    Bitmap(u32),
    /// Pixels of a DIB a function was given, which aren't stored
    /// anywhere.
    Memory,
}

/// Some rows of a surface's pixels, whole or (`load_area`) some of
/// their columns.
#[derive(Clone, Debug)]
pub struct Surface {
    pub target: Target,
    pub width: i32,
    pub height: i32,
    pub bpp: u32,
    /// Bytes a row of `data`: the target's own rows' unless only some
    /// columns are loaded.
    pub stride: usize,
    /// The first row loaded, and the rows' bytes.
    pub top: i32,
    pub rows: i32,
    pub data: Vec<u8>,
    /// The first column loaded, and how many: all of them unless
    /// `load_area` loaded fewer.
    left: i32,
    cols: i32,
    /// Bytes a row of the target.
    pitch: usize,
    /// The color table, for 8 bits a pixel and fewer.
    pub colors: Vec<u32>,
    /// The masks of 16 and 32 bits a pixel: red, green, blue.
    pub masks: [u32; 3],
    /// A monochrome bitmap of GDI's: its pixels are 0 and 1, which blits
    /// from and to color take as the DCs' colors.
    pub mono: bool,
    /// Its pixels are indices into the system palette, which `colors`
    /// is: the screen at 8 bits a pixel, or an 8-bit bitmap of GDI's.
    /// Colors are matched to them through the DC's logical palette.
    pub device: bool,
    /// A DIB given with DIB_PAL_COLORS: the logical palette's index each
    /// entry of its color table was, which `colors` has the colors of.
    pub pal_indices: Option<Vec<u16>>,
    /// Where a DIB section's bits are, and whether its rows run top
    /// down.
    dib: Option<(u32, bool)>,
    /// Of a bitmap whose bits live in Windows 3.1's GDI heap
    /// (`gdi_heap::rows`): where each row loaded starts in the Win16
    /// process's memory, None for one that isn't there.
    heap: Option<Vec<Option<u32>>>,
    changed: bool,
    /// Of a surface whose pixels weren't read (`area_to_write`): which of
    /// those loaded were put, a row of `cols` after another, the only
    /// ones `store` writes back.
    written: Option<Vec<bool>>,
}

/// The size of the screen GDI draws on (`screen::gdi_mode`), and the
/// depth and pitch of its rows as GDI works on them
/// (`screen::load_area`): the mode's, but 32 bits a pixel for 24.
pub fn screen(cpu: &Cpu) -> (i32, i32, u32, usize) {
    let m = screen_mode(cpu);
    let (w, h) = (m.width as i32, m.height as i32);
    let bytes = crate::win32::screen::gdi_pixel_bytes(m.bpp);
    (w, h, bytes * 8, w as usize * bytes as usize)
}

/// The mode of the screen GDI draws on. While Glide has the display it is
/// Glide's, where nothing GDI draws shows.
pub fn screen_mode(cpu: &Cpu) -> crate::win32::screen::Mode {
    use crate::win32::{ddraw::display, screen};
    screen::gdi_mode(cpu).unwrap_or_else(|| match display::screen_mode(cpu) {
        Some((width, height, bpp)) => screen::Mode {
            width,
            height,
            bpp,
            pitch: width * bpp.div_ceil(8),
        },
        None => screen::desktop(cpu),
    })
}

/// The size and depth of what `target` is, if it is there.
pub fn dimensions(cpu: &Cpu, target: Target) -> Option<(i32, i32, u32)> {
    match target {
        Target::Screen => {
            let (w, h, bpp, _) = screen(cpu);
            Some((w, h, bpp))
        }
        Target::Bitmap(handle) => {
            let b = cpu.bus.win32.gdi.bitmap(handle)?;
            Some((b.width, b.height, b.bpp as u32 * b.planes as u32))
        }
        Target::Memory => None,
    }
}

/// The bits a pixel and the masks of the bitmap `handle`.
pub fn format(cpu: &Cpu, handle: u32) -> Option<(u32, [u32; 3])> {
    let b = cpu.bus.win32.gdi.bitmap(handle)?;
    let bpp = b.bpp as u32 * b.planes as u32;
    let masks = match &b.dib {
        Some(d) if d.compression == 3 => d.masks,
        Some(_) => default_masks(bpp),
        None => b.pixel_masks().unwrap_or_else(|| ddb_masks(cpu, bpp)),
    };
    Some((bpp, masks))
}

/// Bytes a row of a DIB: doubleword-aligned.
pub fn dib_stride(width: i32, bpp: u32) -> usize {
    (width.max(0) as usize * bpp as usize).div_ceil(32) * 4
}

/// Bytes a row of a bitmap of GDI's: word-aligned.
pub fn ddb_stride(width: i32, bpp: u32) -> usize {
    (width.max(0) as usize * bpp as usize).div_ceil(16) * 2
}

/// Marks a color that came from a pixel of more than 8 bits
/// (`Surface::marked_color`), which Windows doesn't darken at 16 bits a
/// pixel (`Surface::value_of`): a bit that a COLORREF of three channels
/// has clear.
const DEEP_COLOR: u32 = 0x8000_0000;

/// Marks one of those whose green had 5 bits, which leaves 5-6-5's sixth
/// bit 0 (`Surface::value_from`).
const GREEN_OF_5: u32 = 0x4000_0000;

const MASKS_16: [u32; 3] = [0x7C00, 0x03E0, 0x001F];
const MASKS_32: [u32; 3] = [0xFF_0000, 0x00_FF00, 0x00_00FF];

/// The default masks of a depth.
pub fn default_masks(bpp: u32) -> [u32; 3] {
    if bpp == 16 { MASKS_16 } else { MASKS_32 }
}

/// The masks a bitmap of GDI's of a depth is made with: the display's
/// format for its own depth (5-6-5 on a 16-bit desktop or in a 16-bit
/// mode DirectDraw set), else the depth's default. The bitmap keeps
/// them (`Bitmap::masks`) when the mode changes.
pub fn ddb_masks(cpu: &Cpu, bpp: u32) -> [u32; 3] {
    if bpp == 16 && super::dc::device_depth(cpu) == 16 {
        [0xF800, 0x07E0, 0x001F]
    } else {
        default_masks(bpp)
    }
}

/// What a function does with the pixels it loads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Reads them only.
    Read,
    /// Reads them and stores some changed.
    Change,
    /// Puts pixels without reading those there.
    Put,
}

impl Surface {
    /// A surface of pixels in memory, its rows the top first.
    pub fn memory(width: i32, height: i32, bpp: u32, colors: Vec<u32>, masks: [u32; 3]) -> Surface {
        let stride = dib_stride(width, bpp);
        Surface {
            target: Target::Memory,
            width,
            height,
            bpp,
            stride,
            top: 0,
            rows: height,
            data: vec![0; stride * height.max(0) as usize],
            left: 0,
            cols: width,
            pitch: stride,
            colors,
            masks,
            mono: false,
            device: false,
            pal_indices: None,
            dib: None,
            heap: None,
            changed: false,
            written: None,
        }
    }

    /// Load the rows `y0..y1` (cut to the surface) of `target`. None if
    /// it isn't there or a DIB section's memory isn't.
    pub fn load(cpu: &mut Cpu, target: Target, y0: i32, y1: i32) -> Option<Surface> {
        Surface::load_area(cpu, target, Rect::new(0, y0, i32::MAX, y1))
    }

    /// Load what of the rectangle `area` is on `target`: only the
    /// columns it covers, which is what a small blit on a wide surface
    /// needs, but whole rows at fewer than 8 bits a pixel, where columns
    /// share bytes. None as `load` gives.
    pub fn load_area(cpu: &mut Cpu, target: Target, area: Rect) -> Option<Surface> {
        Surface::load_area_as(cpu, target, area, Purpose::Change)
    }

    /// `load_area` for a function that only reads the pixels, and stores
    /// none (a blit's source, GetPixel). Of a DIB section in a
    /// ToadForce's memory (the DC of a surface that the host renderer
    /// draws into), only the rows of `area` are read back from the
    /// host's GPU. A function that reads pixels and puts others has the
    /// whole surface fetched, unless card memory has the rows it reads
    /// already, as the pixels around those put may be needed when they go
    /// to the GPU (`Gpu::push`).
    pub fn area_to_read(cpu: &mut Cpu, target: Target, area: Rect) -> Option<Surface> {
        Surface::load_area_as(cpu, target, area, Purpose::Read)
    }

    /// `load_area` for a function that puts pixels without reading the
    /// ones there first (a blit whose raster operation leaves out the
    /// destination). Where reading them can wait for a card, they aren't
    /// read, and `store` writes back only the pixels put: a DIB section
    /// in a Banshee's or Voodoo3's memory (a DirectDraw surface's DC),
    /// whose reads wait for the 3D drawing queued before them, and whose
    /// writes then take their turn behind it (`Bus::guest_write_runs`),
    /// as the card's do; or one in a ToadForce's memory, where a read can
    /// fetch the whole surface from the host's GPU and the writes go to
    /// the GPU by themselves. A ToadForce's isn't read where card memory
    /// has the pixels either: reads take emulated time, which can't
    /// depend on what the host's GPU has. Elsewhere reading costs less
    /// than keeping track of the pixels put, and the pixels are read.
    pub fn area_to_write(cpu: &mut Cpu, target: Target, area: Rect) -> Option<Surface> {
        Surface::load_area_as(cpu, target, area, Purpose::Put)
    }

    /// `area_to_write` for a function that puts single pixels, lines,
    /// shapes or text, on a DIB section with a ToadForce as the display
    /// adapter. Elsewhere it loads the whole rows of `area`, as `load`
    /// does.
    pub fn rows_to_write(cpu: &mut Cpu, target: Target, area: Rect) -> Option<Surface> {
        let section = match target {
            Target::Bitmap(handle) => gdi(cpu).bitmap(handle).is_some_and(|b| b.dib.is_some()),
            _ => false,
        };
        if section && cpu.bus.toadforce() {
            return Surface::area_to_write(cpu, target, area);
        }
        Surface::load(cpu, target, area.top, area.bottom)
    }

    fn load_area_as(
        cpu: &mut Cpu,
        target: Target,
        area: Rect,
        purpose: Purpose,
    ) -> Option<Surface> {
        if let Target::Bitmap(handle) = target {
            gdi_heap::refresh(cpu, handle);
        }
        let (width, height, bpp) = dimensions(cpu, target)?;
        let y0 = area.top.clamp(0, height);
        let y1 = area.bottom.clamp(y0, height);
        let rows = y1 - y0;
        let (x0, x1) = if bpp < 8 {
            (0, width)
        } else {
            let x0 = area.left.clamp(0, width);
            (x0, area.right.clamp(x0, width))
        };
        let cols = x1 - x0;
        // Where the columns start in a row, and their bytes.
        let skip = x0 as usize * bpp as usize / 8;
        let span = cols as usize * bpp as usize / 8;
        match target {
            Target::Memory => None,
            Target::Screen => {
                let pitch = width as usize * bpp as usize / 8;
                let data = match crate::win32::screen::gdi_mode(cpu) {
                    Some(m) => crate::win32::screen::load_area(
                        cpu,
                        &m,
                        y0 as u32,
                        rows as u32,
                        x0 as u32,
                        cols as u32,
                    ),
                    None => vec![0; span * rows as usize],
                };
                let device = bpp == 8;
                let colors = if device {
                    super::palette::system_colors(cpu)
                } else {
                    Vec::new()
                };
                Some(Surface {
                    target,
                    width,
                    height,
                    bpp,
                    // `pitch` when every column is loaded: the screen's
                    // rows have no padding.
                    stride: span,
                    top: y0,
                    rows,
                    data,
                    left: x0,
                    cols,
                    pitch,
                    colors,
                    masks: ddb_masks(cpu, bpp),
                    mono: false,
                    device,
                    pal_indices: None,
                    dib: None,
                    heap: None,
                    changed: false,
                    written: None,
                })
            }
            Target::Bitmap(handle) => {
                let heap = gdi_heap::rows(cpu, handle, y0, y1);
                let b = gdi(cpu).bitmap(handle)?;
                let pitch = b.stride as usize;
                let kept_masks = b.pixel_masks();
                let dib = b.dib.as_ref().map(|d| (d.bits, d.top_down));
                let table = b.dib.as_ref().map(|d| {
                    let masks = if d.compression == 3 {
                        d.masks
                    } else {
                        default_masks(bpp)
                    };
                    (d.colors.clone(), masks, false)
                });
                let (colors, masks, mono) = match table {
                    Some(t) => t,
                    None if bpp == 1 => (vec![0x000000, 0xFFFFFF], MASKS_32, true),
                    None if bpp == 8 => (super::palette::system_colors(cpu), MASKS_32, false),
                    None => {
                        let masks = kept_masks.unwrap_or_else(|| ddb_masks(cpu, bpp));
                        (Vec::new(), masks, false)
                    }
                };
                let device = dib.is_none() && bpp == 8;
                let stride = if cols == width { pitch } else { span };
                let mut data = vec![0u8; stride * rows as usize];
                // The rows' bytes in a DIB section, from the first in
                // memory. A blit whose source is beside the surface has
                // rows and no columns, and reads none.
                let bytes = dib.filter(|_| bpp >= 8 && rows > 0 && cols > 0);
                let bytes = bytes.map(|(bits, top_down)| {
                    let (first, last) = if top_down {
                        (y0, y1 - 1)
                    } else {
                        (height - y1, height - 1 - y0)
                    };
                    let at = bits.wrapping_add((first as usize * pitch + skip) as u32);
                    (at, (last - first) as usize * pitch + span)
                });
                let unread = match (bytes, purpose) {
                    (Some((at, len)), Purpose::Put) => cpu.bus.guest_in_card_memory(at, len),
                    (Some((at, len)), Purpose::Read) => {
                        cpu.bus.toadforce_will_read(at, len);
                        false
                    }
                    _ => false,
                };
                let written = unread.then(|| vec![false; cols as usize * rows as usize]);
                match dib {
                    Some(_) if unread => {}
                    Some((bits, top_down)) => {
                        for r in 0..rows {
                            let y = y0 + r;
                            let row = if top_down { y } else { height - 1 - y };
                            let at = bits.wrapping_add((row as usize * pitch + skip) as u32);
                            let start = r as usize * stride;
                            cpu.bus
                                .guest_read_bytes(at, &mut data[start..start + stride]);
                        }
                        if cpu.bus.guest_faulted() {
                            return None;
                        }
                    }
                    None if heap.is_some() => {
                        let rows = heap.iter().flatten();
                        for (r, at) in rows.enumerate() {
                            let Some(at) = at else {
                                continue;
                            };
                            let row = &mut data[r * stride..(r + 1) * stride];
                            let at = at.wrapping_add(skip as u32);
                            if let Some(bytes) = crate::win16::peek(cpu, at, stride) {
                                row.copy_from_slice(&bytes);
                            }
                        }
                    }
                    None => {
                        let bits = &gdi(cpu).bitmap(handle)?.bits;
                        for r in 0..rows as usize {
                            let start = (y0 as usize + r) * pitch + skip;
                            let row = &mut data[r * stride..(r + 1) * stride];
                            let from = bits.get(start..).unwrap_or_default();
                            let len = stride.min(from.len());
                            row[..len].copy_from_slice(&from[..len]);
                        }
                    }
                }
                Some(Surface {
                    target,
                    width,
                    height,
                    bpp,
                    stride,
                    top: y0,
                    rows,
                    data,
                    left: x0,
                    cols,
                    pitch,
                    colors,
                    masks,
                    mono,
                    device,
                    pal_indices: None,
                    dib,
                    heap,
                    changed: false,
                    written,
                })
            }
        }
    }

    /// Load the whole surface.
    pub fn load_all(cpu: &mut Cpu, target: Target) -> Option<Surface> {
        Surface::load(cpu, target, 0, i32::MAX)
    }

    /// Store the pixels back, if they were changed.
    pub fn store(&self, cpu: &mut Cpu) {
        if !self.changed || self.rows == 0 {
            return;
        }
        if let Target::Bitmap(handle) = self.target
            && let Some(b) = gdi(cpu).bitmap_mut(handle)
        {
            *b.fresh = Vec::new();
        }
        let skip = self.left as usize * self.bpp as usize / 8;
        match self.target {
            Target::Memory => {}
            Target::Screen => {
                // In the mode DirectDraw set too; while Glide has the
                // display, nowhere.
                if let Some(m) = crate::win32::screen::gdi_mode(cpu) {
                    crate::win32::screen::store_area(
                        cpu,
                        &m,
                        self.top as u32,
                        self.left as u32,
                        self.cols as u32,
                        &self.data,
                    );
                }
            }
            Target::Bitmap(handle) => match self.dib {
                Some((bits, top_down)) => {
                    let row_at = |r: i32| {
                        let y = self.top + r;
                        let row = if top_down { y } else { self.height - 1 - y };
                        bits.wrapping_add((row as usize * self.pitch + skip) as u32)
                    };
                    let Some(written) = &self.written else {
                        let runs: Vec<_> =
                            (0..self.rows).map(|r| (row_at(r), self.stride)).collect();
                        cpu.bus.guest_write_runs(&runs, &self.data);
                        return;
                    };
                    // The runs of pixels put, and their bytes.
                    let size = self.bpp as usize / 8;
                    let cols = self.cols as usize;
                    let (mut runs, mut data) = (Vec::new(), Vec::new());
                    for (r, row) in (0..self.rows).zip(written.chunks(cols.max(1))) {
                        let mut x = 0;
                        while x < cols {
                            if !row[x] {
                                x += 1;
                                continue;
                            }
                            let end = row[x..].iter().position(|&w| !w).map_or(cols, |n| x + n);
                            let start = r as usize * self.stride + x * size;
                            runs.push((
                                row_at(r).wrapping_add((x * size) as u32),
                                (end - x) * size,
                            ));
                            data.extend_from_slice(&self.data[start..start + (end - x) * size]);
                            x = end;
                        }
                    }
                    cpu.bus.guest_write_runs(&runs, &data);
                }
                None if self.heap.is_some() => {
                    let rows = self.heap.iter().flatten();
                    for (r, at) in rows.enumerate() {
                        if let Some(at) = at {
                            let row = &self.data[r * self.stride..(r + 1) * self.stride];
                            crate::win16::poke(cpu, at.wrapping_add(skip as u32), row);
                        }
                    }
                }
                None => {
                    if let Some(b) = gdi(cpu).bitmap_mut(handle) {
                        for r in 0..self.rows as usize {
                            let start = (self.top as usize + r) * self.pitch + skip;
                            let row = &self.data[r * self.stride..(r + 1) * self.stride];
                            if let Some(to) = b.bits.get_mut(start..) {
                                let len = row.len().min(to.len());
                                to[..len].copy_from_slice(&row[..len]);
                            }
                        }
                    }
                }
            },
        }
    }

    /// The rectangle of the surface.
    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Whether it is a DIB section's pixels.
    pub fn is_dib_section(&self) -> bool {
        self.dib.is_some()
    }

    /// The display driver's pixels rather than GDI's own: the screen, or
    /// a bitmap of GDI's in the screen's format, `depth` bits a pixel. A
    /// DIB, a DIB section and a monochrome bitmap aren't.
    pub fn drivers(&self, depth: u32) -> bool {
        match self.target {
            Target::Screen => true,
            Target::Bitmap(_) => self.dib.is_none() && !self.mono && self.bpp == depth,
            Target::Memory => false,
        }
    }

    /// The rectangle of the pixels loaded.
    pub fn loaded(&self) -> Rect {
        Rect::new(
            self.left,
            self.top,
            self.left + self.cols,
            self.top + self.rows,
        )
    }

    /// Whether the pixel (`x`, `y`) is loaded.
    #[inline]
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.left + self.cols && y >= self.top && y < self.top + self.rows
    }

    /// Where row `y` starts in the rows loaded.
    #[inline]
    fn row_offset(&self, y: i32) -> usize {
        (y - self.top) as usize * self.stride
    }

    /// The value of the pixel (`x`, `y`), which must be loaded.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u32 {
        let row = self.row_offset(y);
        let x = (x - self.left) as usize;
        let d = &self.data;
        match self.bpp {
            1 => (d[row + x / 8] >> (7 - x % 8)) as u32 & 1,
            4 => {
                let b = d[row + x / 2];
                (if x.is_multiple_of(2) { b >> 4 } else { b & 15 }) as u32
            }
            8 => d[row + x] as u32,
            16 => u16::from_le_bytes([d[row + 2 * x], d[row + 2 * x + 1]]) as u32,
            24 => {
                let i = row + 3 * x;
                d[i] as u32 | (d[i + 1] as u32) << 8 | (d[i + 2] as u32) << 16
            }
            _ => {
                let i = row + 4 * x;
                u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
            }
        }
    }

    /// Set the pixel (`x`, `y`), which must be loaded, to `value`.
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, value: u32) {
        let row = self.row_offset(y);
        let x = (x - self.left) as usize;
        self.changed = true;
        self.mark_written(y, x, 1);
        let d = &mut self.data;
        match self.bpp {
            1 => {
                let bit = 0x80u8 >> (x % 8);
                if value & 1 != 0 {
                    d[row + x / 8] |= bit;
                } else {
                    d[row + x / 8] &= !bit;
                }
            }
            4 => {
                let b = &mut d[row + x / 2];
                if x.is_multiple_of(2) {
                    *b = (*b & 0x0F) | ((value as u8 & 15) << 4);
                } else {
                    *b = (*b & 0xF0) | (value as u8 & 15);
                }
            }
            8 => d[row + x] = value as u8,
            16 => d[row + 2 * x..row + 2 * x + 2].copy_from_slice(&(value as u16).to_le_bytes()),
            24 => {
                let i = row + 3 * x;
                d[i] = value as u8;
                d[i + 1] = (value >> 8) as u8;
                d[i + 2] = (value >> 16) as u8;
            }
            _ => {
                let i = row + 4 * x;
                d[i..i + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
    }

    /// The bytes of the pixels from (`x`, `y`) on at 8 bits a pixel or
    /// more, `n` of them, which must be loaded; None for fewer bits.
    fn bytes_at(&self, x: i32, y: i32, n: usize) -> Option<std::ops::Range<usize>> {
        let size = match self.bpp {
            8 | 16 | 24 | 32 => self.bpp as usize / 8,
            _ => return None,
        };
        let start = self.row_offset(y) + (x - self.left) as usize * size;
        Some(start..start + n * size)
    }

    /// The values of the pixels from (`x`, `y`) on, as many as `out`
    /// holds, which must be loaded.
    pub fn get_row(&self, x: i32, y: i32, out: &mut [u32]) {
        let Some(at) = self.bytes_at(x, y, out.len()) else {
            for (i, v) in out.iter_mut().enumerate() {
                *v = self.get(x + i as i32, y);
            }
            return;
        };
        let d = &self.data[at];
        match self.bpp {
            8 => out.iter_mut().zip(d).for_each(|(v, &b)| *v = b as u32),
            16 => out
                .iter_mut()
                .zip(d.as_chunks::<2>().0)
                .for_each(|(v, &p)| *v = u16::from_le_bytes(p) as u32),
            24 => out
                .iter_mut()
                .zip(d.as_chunks::<3>().0)
                .for_each(|(v, &[b, g, r])| *v = u32::from_le_bytes([b, g, r, 0])),
            _ => out
                .iter_mut()
                .zip(d.as_chunks::<4>().0)
                .for_each(|(v, &p)| *v = u32::from_le_bytes(p)),
        }
    }

    /// Set the pixels from (`x`, `y`) on, which must be loaded, to
    /// `values`.
    pub fn put_row(&mut self, x: i32, y: i32, values: &[u32]) {
        let Some(at) = self.bytes_at(x, y, values.len()) else {
            for (i, &v) in values.iter().enumerate() {
                self.put(x + i as i32, y, v);
            }
            return;
        };
        self.changed = true;
        self.mark_written(y, (x - self.left) as usize, values.len());
        let d = &mut self.data[at];
        match self.bpp {
            8 => d.iter_mut().zip(values).for_each(|(b, &v)| *b = v as u8),
            16 => d
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(values)
                .for_each(|(p, &v)| *p = (v as u16).to_le_bytes()),
            24 => d
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(values)
                .for_each(|(p, &v)| {
                    let [b, g, r, _] = v.to_le_bytes();
                    *p = [b, g, r];
                }),
            _ => d
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(values)
                .for_each(|(p, &v)| *p = v.to_le_bytes()),
        }
    }

    /// Count `n` pixels of row `y` as put, the first at index `x` of the
    /// columns loaded, where the surface keeps track of them (`written`).
    #[inline]
    fn mark_written(&mut self, y: i32, x: usize, n: usize) {
        if let Some(w) = &mut self.written {
            let at = (y - self.top) as usize * self.cols as usize + x;
            w[at..at + n].fill(true);
        }
    }

    /// The mask of a pixel's bits.
    pub fn value_mask(&self) -> u32 {
        if self.bpp >= 32 {
            0xFFFF_FFFF
        } else {
            (1u32 << self.bpp) - 1
        }
    }

    /// The color a pixel's value stands for, as Windows 98 SE widens it
    /// into deeper pixels: a channel of 5 or 6 bits gets its lowest bit
    /// in all the new ones (fixtures/probe-dib-to-16bit, `BitBlt to 32
    /// bits` and `GetDIBits`). GetPixel's is `color_ref_of`.
    pub fn color_of(&self, value: u32) -> u32 {
        match self.bpp {
            1 | 4 | 8 => self.colors.get(value as usize).copied().unwrap_or(0),
            _ => {
                let channel = |mask: u32| -> u32 {
                    if mask == 0 {
                        return 0;
                    }
                    let shift = mask.trailing_zeros();
                    let bits = (mask >> shift).count_ones();
                    let v = (value & mask) >> shift;
                    if bits >= 8 {
                        v >> (bits - 8)
                    } else {
                        let new = 8 - bits;
                        v << new | (v & 1) * ((1 << new) - 1)
                    }
                };
                let [r, g, b] = self.masks.map(channel);
                r | g << 8 | b << 16
            }
        }
    }

    /// The COLORREF of a pixel's value, as GetPixel and SetPixel give it
    /// on Windows 98 SE: at 16 bits a pixel, a channel's step after the
    /// value's own, which `value_of` takes back to the value, but 0 for 0
    /// and 255 for the highest (fixtures/probe-dib-to-16bit, `GetPixel`).
    pub fn color_ref_of(&self, value: u32) -> u32 {
        if self.bpp != 16 {
            return self.color_of(value);
        }
        let channel = |mask: u32| -> u32 {
            if mask == 0 {
                return 0;
            }
            let shift = mask.trailing_zeros();
            let bits = (mask >> shift).count_ones().min(8);
            match (value & mask) >> shift {
                0 => 0,
                v => ((v + 1) << (8 - bits)).min(255),
            }
        };
        let [r, g, b] = self.masks.map(channel);
        r | g << 8 | b << 16
    }

    /// The value of the color `color`, a COLORREF or a color table's: for
    /// a color table, the index of the nearest color. Into 16 bits a
    /// pixel Windows 98 SE takes half of a channel's step off first, so
    /// that 4, 4, 4 is black (fixtures/probe-dib-to-16bit). A deeper
    /// pixel's color goes by `value_of_deep`, without that.
    pub fn value_of(&self, color: u32) -> u32 {
        if self.bpp != 16 {
            return self.value_of_deep(color);
        }
        let channel = |mask: u32, v: u32| -> u32 {
            if mask == 0 {
                return 0;
            }
            let shift = mask.trailing_zeros();
            let bits = (mask >> shift).count_ones();
            if bits >= 8 {
                return (v << (bits - 8) << shift) & mask;
            }
            (v.saturating_sub(1 << (7 - bits)) >> (8 - bits)) << shift
        };
        channel(self.masks[0], color & 0xFF)
            | channel(self.masks[1], (color >> 8) & 0xFF)
            | channel(self.masks[2], (color >> 16) & 0xFF)
    }

    /// A 24-bit picture as a 16-bit one of the channels `masks`, each
    /// pixel put as a color table's color is (`value_of`).
    pub fn as_table_colors(&self, masks: [u32; 3]) -> Surface {
        self.to_16(masks, Surface::value_of)
    }

    /// A 24-bit picture as a 16-bit one of the channels `masks`, each
    /// pixel's low bits cut off.
    pub fn as_pixels(&self, masks: [u32; 3]) -> Surface {
        self.to_16(masks, Surface::value_of_deep)
    }

    fn to_16(&self, masks: [u32; 3], value: impl Fn(&Surface, u32) -> u32) -> Surface {
        let mut to = Surface::memory(self.width, self.height, 16, Vec::new(), masks);
        // A film's every frame comes here: each channel by a table, as
        // it goes into the pixel by itself.
        let channels: [[u32; 256]; 3] =
            std::array::from_fn(|c| std::array::from_fn(|v| value(&to, (v as u32) << (8 * c))));
        let mut row = vec![0; self.width as usize];
        for y in 0..self.height {
            self.get_row(0, y, &mut row);
            for v in &mut row {
                let [r, g, b, _] = self.color_of(*v).to_le_bytes();
                *v = channels[0][r as usize] | channels[1][g as usize] | channels[2][b as usize];
            }
            to.put_row(0, y, &row);
        }
        to
    }

    /// The value of the pixel `v` of `src`, by its color.
    pub fn value_from(&self, src: &Surface, v: u32) -> u32 {
        if src.bpp <= 8 {
            return self.value_of(src.color_of(v));
        }
        if src.bpp != 16 || self.bpp != 16 {
            return self.value_of_deep(src.color_of(v));
        }
        // Between two 16-bit formats, 5-6-5's sixth bit of green is 0 of
        // 5-5-5 pixels (fixtures/probe-dib-to-16bit, `SetDIBits of 5:5:5`).
        let mut to = 0;
        for (from, mask) in src.masks.into_iter().zip(self.masks) {
            if from == 0 || mask == 0 {
                continue;
            }
            let channel = (v & from) << from.leading_zeros();
            to |= (channel >> mask.leading_zeros()) & mask;
        }
        to
    }

    /// The color of the pixel `v`, with marks above its three channels
    /// that tell `value_of_marked` which bits it came from: for a brush's
    /// pattern (`Pattern::pixels`) and an icon's image, which are turned
    /// into pixels without this surface.
    pub fn marked_color(&self, v: u32) -> u32 {
        let color = self.color_of(v) & 0xFF_FFFF;
        if self.bpp <= 8 {
            color
        } else if self.bpp == 16 && self.masks[1].count_ones() == 5 {
            DEEP_COLOR | GREEN_OF_5 | color
        } else {
            DEEP_COLOR | color
        }
    }

    /// The value of a color of `marked_color`, or of a COLORREF, as
    /// `value_from` gives the pixel's that it came from.
    pub fn value_of_marked(&self, color: u32) -> u32 {
        let rgb = color & 0xFF_FFFF;
        if color & DEEP_COLOR == 0 {
            self.value_of(rgb)
        } else if color & GREEN_OF_5 != 0 && self.bpp == 16 {
            // Without the low bits that `color_of` gave green.
            self.value_of_deep(rgb & 0xFF_F8FF)
        } else {
            self.value_of_deep(rgb)
        }
    }

    /// The pixel that TransparentBlt leaves out for the color `color` from
    /// a 16-bit source: Windows 98 SE's msimg32 takes 1 off each channel
    /// and cuts it off (fixtures/probe-dib-to-16bit, `TransparentBlt`), so
    /// that GetPixel's color of a pixel names it.
    pub fn transparent_value(&self, color: u32) -> u32 {
        let less = |shift: u32| ((color >> shift) & 0xFF).saturating_sub(1) << shift;
        self.value_of_deep(less(0) | less(8) | less(16))
    }

    /// The value of a color that a pixel of more than 8 bits, or a
    /// calculation, gave: 16-bit pixels keep each channel's top bits.
    pub fn value_of_deep(&self, color: u32) -> u32 {
        let (r, g, b) = (color & 0xFF, (color >> 8) & 0xFF, (color >> 16) & 0xFF);
        match self.bpp {
            1 | 4 | 8 => nearest(&self.colors, color),
            _ => {
                let channel = |mask: u32, v: u32| -> u32 {
                    if mask == 0 {
                        return 0;
                    }
                    let shift = mask.trailing_zeros();
                    let bits = (mask >> shift).count_ones();
                    let v = if bits >= 8 {
                        v << (bits - 8)
                    } else {
                        v >> (8 - bits)
                    };
                    (v << shift) & mask
                };
                channel(self.masks[0], r) | channel(self.masks[1], g) | channel(self.masks[2], b)
            }
        }
    }
}

/// The index of the color in `table` nearest to `color`.
pub fn nearest(table: &[u32], color: u32) -> u32 {
    let (r, g, b) = (
        (color & 0xFF) as i32,
        ((color >> 8) & 0xFF) as i32,
        ((color >> 16) & 0xFF) as i32,
    );
    let mut best = (i32::MAX, 0);
    for (i, &c) in table.iter().enumerate() {
        let dr = (c & 0xFF) as i32 - r;
        let dg = ((c >> 8) & 0xFF) as i32 - g;
        let db = ((c >> 16) & 0xFF) as i32 - b;
        let d = dr * dr + dg * dg + db * db;
        if d < best.0 {
            best = (d, i as u32);
            if d == 0 {
                break;
            }
        }
    }
    best.1
}

impl super::Bitmap {
    /// The bitmap without its pixels, for what reads its layout.
    pub fn clone_header(&self) -> super::Bitmap {
        super::Bitmap {
            bits: Vec::new(),
            ..self.clone_shallow()
        }
    }

    fn clone_shallow(&self) -> super::Bitmap {
        super::Bitmap {
            width: self.width,
            height: self.height,
            bpp: self.bpp,
            planes: self.planes,
            stride: self.stride,
            bits: Vec::new(),
            masks: self.masks,
            display: self.display,
            dib: self.dib.clone(),
            dc: self.dc,
            dimension: self.dimension,
            fresh: self.fresh.clone(),
        }
    }

    /// The masks of a bitmap of GDI's pixels, those it was made with
    /// (`masks`). None for one from a state saved before bitmaps kept
    /// them, whose pixels have the display's format now (`ddb_masks`).
    pub fn pixel_masks(&self) -> Option<[u32; 3]> {
        (*self.masks != [0; 3]).then_some(*self.masks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs of pixels read and written at once are the pixels one at a
    /// time, at each depth of whole bytes a pixel.
    #[test]
    fn rows_are_their_pixels() {
        for bpp in [8, 16, 24, 32] {
            let mut s = Surface::memory(9, 2, bpp, Vec::new(), MASKS_32);
            let mask = s.value_mask();
            let value = |i: u32| 0x9E37_79B9u32.wrapping_mul(i + 1) & mask;
            for x in 0..9 {
                s.put(x, 1, value(x as u32));
            }
            let mut row = vec![0; 6];
            s.get_row(2, 1, &mut row);
            let want: Vec<u32> = (2..8).map(|x| s.get(x, 1)).collect();
            assert_eq!(row, want, "{bpp} bits");
            let values: Vec<u32> = (0..6).map(|i| value(i + 20)).collect();
            s.put_row(3, 0, &values);
            let got: Vec<u32> = (2..9).map(|x| s.get(x, 0)).collect();
            assert_eq!(got[0], 0, "{bpp} bits");
            assert_eq!(got[1..], values, "{bpp} bits");
        }
    }
}
