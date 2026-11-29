//! CPU scanout composition for the Banshee and Voodoo3 video processor.
//!
//! The addressing, colour conversion and cursor rules match
//! `banshee/display.rs`. GPU buffer images retain their internal scale;
//! memory surfaces and the hardware cursor use nearest pixel replication.

use crate::video::Frame;
use crate::voodoo::mirror::{Scanout, Surface};
use std::collections::HashMap;

type BufferImages = HashMap<u32, ((u32, u32), Vec<u8>)>;

#[derive(Default)]
pub(super) struct ScanoutComposer {
    memory: Vec<u8>,
    revision: u64,
    picture: Option<Frame>,
    needs_presentation: bool,
}

impl ScanoutComposer {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn invalidate_presentation(&mut self) {
        self.needs_presentation = true;
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    /// Memory commands contain nonwrapping page spans. Surface reads wrap
    /// at the card's memory size, as the emulated memory bus does.
    pub(super) fn write(&mut self, size: u32, at: u32, bytes: &[u8]) -> Result<(), String> {
        if size == 0 || !size.is_power_of_two() {
            return Err("scanout memory size must be a nonzero power of two".into());
        }
        let end = (at as usize)
            .checked_add(bytes.len())
            .filter(|&end| end <= size as usize)
            .ok_or("scanout memory write is outside card memory")?;
        let resized = self.memory.len() != size as usize;
        if resized {
            let mut memory = Vec::new();
            memory
                .try_reserve_exact(size as usize)
                .map_err(|e| format!("scanout memory allocation: {e}"))?;
            memory.resize(size as usize, 0);
            self.memory = memory;
        }
        let dest = &mut self.memory[at as usize..end];
        if resized || dest != bytes {
            dest.copy_from_slice(bytes);
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    /// `None` keeps the previously composed picture during a held scanout.
    /// The caller must retain that picture across frames and clear it when
    /// replacing this composer. Buffer dimensions are physical pixels.
    pub(super) fn compose(
        &mut self,
        scanout: &Scanout,
        scale: u32,
        buffers: &BufferImages,
    ) -> Result<Option<Frame>, String> {
        if scale == 0 || scanout.width == 0 || scanout.height == 0 {
            return Err("scanout dimensions and scale must be nonzero".into());
        }
        let across = if scanout.wide { 2 } else { 1 };
        let width = scanout
            .width
            .checked_mul(across)
            .and_then(|w| w.checked_mul(scale));
        let height = scanout.height.checked_mul(scale);
        let (width, height) = width.zip(height).ok_or("scanout dimensions overflow")?;
        // Frame's constructors also require the pixel count to fit u32.
        let len = width
            .checked_mul(height)
            .and_then(|n| (n as usize).checked_mul(4))
            .ok_or("scanout pixel count overflow")?;
        if scanout.held
            && let Some(picture) = &self.picture
            && (picture.width, picture.height) == (width, height)
        {
            return Ok(self.needs_presentation.then(|| {
                self.needs_presentation = false;
                picture.clone()
            }));
        }
        let covered = scanout.overlay.as_ref().is_some_and(|o| {
            o.rect[0] == 0
                && o.rect[1] == 0
                && o.rect[2] >= scanout.width - 1
                && o.rect[3] >= scanout.height - 1
        });
        if !covered {
            self.validate_surface(&scanout.desktop, false, scanout, buffers)?;
        }
        if let Some(overlay) = &scanout.overlay {
            if overlay.dudx > 1 << 20 || overlay.dvdy > 1 << 20 || overlay.v_offset > 0x7_ffff {
                return Err("scanout overlay steps exceed video processor fields".into());
            }
            self.validate_surface(&overlay.surface, true, scanout, buffers)?;
        }
        if scanout
            .cursor
            .as_ref()
            .is_some_and(|c| c.pattern.len() != 1024)
        {
            return Err("scanout cursor requires 1024 pattern bytes".into());
        }
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(len)
            .map_err(|e| format!("scanout allocation: {e}"))?;
        for y in 0..height {
            for x in 0..width {
                let internal_x = x / across;
                let (px, py) = (internal_x / scale, y / scale);
                let mut color = if covered {
                    [0; 3]
                } else {
                    self.surface(
                        &scanout.desktop,
                        internal_x as u64,
                        if scanout.half { y as u64 / 2 } else { y as u64 },
                        scale,
                        false,
                        scanout,
                        buffers,
                    )
                };
                if let Some(overlay) = &scanout.overlay {
                    let [left, top, right, bottom] = overlay.rect;
                    if px >= left && px <= right && py >= top && py <= bottom {
                        let u =
                            (internal_x as u64 - left as u64 * scale as u64) * overlay.dudx as u64;
                        let v = overlay.v_offset as u64 * scale as u64
                            + (y as u64 - top as u64 * scale as u64) * overlay.dvdy as u64;
                        let (u, v) = if overlay.surface.buffer.is_some() {
                            (u >> 20, v >> 20)
                        } else {
                            // Memory scanout picks one source texel per
                            // native output pixel, then replicates it.
                            let u = (px - left) as u64 * overlay.dudx as u64;
                            let v =
                                overlay.v_offset as u64 + (py - top) as u64 * overlay.dvdy as u64;
                            ((u >> 20) * scale as u64, (v >> 20) * scale as u64)
                        };
                        color = self.surface(&overlay.surface, u, v, scale, true, scanout, buffers);
                    }
                }
                if let Some(cursor) = &scanout.cursor {
                    let (cx, cy) = (px as i64 - cursor.x as i64, py as i64 - cursor.y as i64);
                    if (0..64).contains(&cx) && (0..64).contains(&cy) {
                        let at = cy as usize * 16 + cx as usize / 8;
                        let shift = 7 - (cx as u32 & 7);
                        let p0 = (cursor.pattern[at] >> shift) & 1;
                        let p1 = (cursor.pattern[at + 8] >> shift) & 1;
                        if (cursor.x11 && p0 != 0) || (!cursor.x11 && p0 == 0) {
                            color = rgb(cursor.colors[p1 as usize]);
                        } else if !cursor.x11 && p1 != 0 {
                            color = color.map(|c| 255 - c);
                        }
                    }
                }
                rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
        let picture = Frame::from_rgba(width, height, rgba);
        self.picture = Some(picture.clone());
        self.needs_presentation = false;
        Ok(Some(picture))
    }

    fn validate_surface(
        &self,
        surface: &Surface,
        overlay: bool,
        scanout: &Scanout,
        buffers: &BufferImages,
    ) -> Result<(), String> {
        if surface.format > 7 {
            return Err(format!("invalid scanout surface format {}", surface.format));
        }
        if !matches!(surface.clut, 0 | 256) || scanout.clut.len() != 512 {
            return Err("scanout requires two complete 256-entry CLUT banks".into());
        }
        if let Some(id) = surface.buffer {
            // Desktop buffer recognition is RGB565 only. Overlay's
            // reserved RGB encodings use RGB565 too, as on the CPU path.
            if (!overlay && surface.format != 1) || (overlay && matches!(surface.format, 0 | 5 | 6))
            {
                return Err("scanout buffer has a non-RGB565 surface format".into());
            }
            let ((w, h), rgba) = buffers
                .get(&id)
                .ok_or_else(|| format!("missing scanout buffer {id:#x}"))?;
            let expected = (*w as usize)
                .checked_mul(*h as usize)
                .and_then(|n| n.checked_mul(4));
            if *w == 0 || *h == 0 || expected != Some(rgba.len()) {
                return Err(format!("invalid scanout buffer image {id:#x}"));
            }
        } else if self.memory.is_empty() {
            return Err("scanout surface has no card memory snapshot".into());
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn surface(
        &self,
        surface: &Surface,
        x: u64,
        y: u64,
        scale: u32,
        overlay: bool,
        scanout: &Scanout,
        buffers: &BufferImages,
    ) -> [u8; 3] {
        if let Some(id) = surface.buffer {
            let ((w, h), rgba) = &buffers[&id];
            let (x, y) = (x.min(*w as u64 - 1), y.min(*h as u64 - 1));
            let at = (y as usize * *w as usize + x as usize) * 4;
            return through([rgba[at], rgba[at + 1], rgba[at + 2]], surface, scanout);
        }
        let (x, y) = (x / scale as u64, y / scale as u64);
        let byte = |offset| self.byte(surface, offset, y);
        if overlay && matches!(surface.format, 5 | 6) {
            let pair = (x & !1) * 2;
            let b = [0, 1, 2, 3].map(|i| byte(pair + i));
            let odd = (x & 1) as usize;
            return if surface.format == 5 {
                yuv([b[0], b[2]][odd], b[1], b[3])
            } else {
                yuv([b[1], b[3]][odd], b[0], b[2])
            };
        }
        if surface.format == 0 {
            let index = byte(x);
            // Indexed overlays always use the CLUT, matching display.rs.
            return if surface.bypass && !overlay {
                [index; 3]
            } else {
                rgb(scanout.clut[surface.clut as usize + index as usize])
            };
        }
        let color = if overlay || surface.format == 1 {
            let word = u16::from_le_bytes([byte(x * 2), byte(x * 2 + 1)]);
            let r = (word >> 11) as u8;
            let g = ((word >> 5) & 63) as u8;
            let b = (word & 31) as u8;
            [
                (r << 3) | (r >> 2),
                (g << 2) | (g >> 4),
                (b << 3) | (b >> 2),
            ]
        } else {
            // Desktop formats 3..7 alias 32-bit, including the reserved
            // encodings, as in the emulated card's software scanout.
            let at = x * if surface.format == 2 { 3 } else { 4 };
            [byte(at + 2), byte(at + 1), byte(at)]
        };
        through(color, surface, scanout)
    }

    fn byte(&self, surface: &Surface, x: u64, y: u64) -> u8 {
        let offset = if surface.tiled {
            (y & 31) * 128 + (y >> 5) * surface.stride as u64 + (x & 127) + (x >> 7) * 4096
        } else {
            y * surface.stride as u64 + x
        };
        let at = (surface.start as u64 + offset) & (self.memory.len() as u64 - 1);
        self.memory[at as usize]
    }
}

fn rgb(word: u32) -> [u8; 3] {
    [(word >> 16) as u8, (word >> 8) as u8, word as u8]
}

fn through(color: [u8; 3], surface: &Surface, scanout: &Scanout) -> [u8; 3] {
    if surface.bypass {
        return color;
    }
    let bank = surface.clut as usize;
    [
        (scanout.clut[bank + color[0] as usize] >> 16) as u8,
        (scanout.clut[bank + color[1] as usize] >> 8) as u8,
        scanout.clut[bank + color[2] as usize] as u8,
    ]
}

fn yuv(y: u8, u: u8, v: u8) -> [u8; 3] {
    let (y, u, v) = (y as i32 - 16, u as i32 - 128, v as i32 - 128);
    let channel = |v: i32| (v >> 8).clamp(0, 255) as u8;
    [
        channel(298 * y + 409 * v + 128),
        channel(298 * y - 100 * u - 208 * v + 128),
        channel(298 * y + 516 * u + 128),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voodoo::mirror::{Cursor, Overlay};

    fn scanout(format: u32) -> Scanout {
        Scanout {
            width: 2,
            height: 1,
            half: false,
            wide: false,
            desktop: Surface {
                start: 0,
                stride: 8,
                tiled: false,
                format,
                clut: 0,
                bypass: true,
                buffer: None,
            },
            overlay: None,
            cursor: None,
            clut: (0..512).map(|i| (i & 255) * 0x010101).collect(),
            held: false,
        }
    }

    #[test]
    fn memory_formats_wrap_and_revisions_follow_actual_changes() {
        for (format, bytes) in [
            (0, vec![7, 9]),
            (1, vec![0x00, 0xf8, 0xe0, 0x07]),
            (2, vec![3, 2, 1, 6, 5, 4]),
            (3, vec![3, 2, 1, 99, 6, 5, 4, 88]),
        ] {
            let mut composer = ScanoutComposer::new();
            composer.write(16, 0, &bytes).unwrap();
            let revision = composer.revision();
            composer.write(16, 0, &bytes).unwrap();
            assert_eq!(composer.revision(), revision);
            let frame = composer
                .compose(&scanout(format), 1, &HashMap::new())
                .unwrap()
                .unwrap();
            let expected = match format {
                0 => vec![7, 7, 7, 255, 9, 9, 9, 255],
                1 => vec![255, 0, 0, 255, 0, 255, 0, 255],
                _ => vec![1, 2, 3, 255, 4, 5, 6, 255],
            };
            assert_eq!(frame.rgba, expected);
        }
        let mut composer = ScanoutComposer::new();
        composer.write(16, 15, &[7]).unwrap();
        composer.write(16, 0, &[9]).unwrap();
        let mut scanout = scanout(0);
        scanout.desktop.start = 15;
        assert_eq!(
            composer
                .compose(&scanout, 1, &HashMap::new())
                .unwrap()
                .unwrap()
                .rgba,
            [7, 7, 7, 255, 9, 9, 9, 255]
        );
    }

    #[test]
    fn tiled_addressing_and_both_clut_banks() {
        let mut composer = ScanoutComposer::new();
        composer.write(8192, 4096, &[3]).unwrap();
        let mut scanout = scanout(0);
        scanout.width = 129;
        scanout.desktop.tiled = true;
        scanout.desktop.stride = 8192;
        scanout.desktop.bypass = false;
        scanout.desktop.clut = 256;
        scanout.clut[259] = 0x123456;
        let frame = composer
            .compose(&scanout, 1, &HashMap::new())
            .unwrap()
            .unwrap();
        assert_eq!(&frame.rgba[128 * 4..129 * 4], &[0x12, 0x34, 0x56, 255]);
    }

    #[test]
    fn full_overlay_needs_no_desktop_snapshot_and_decodes_both_yuv_orders() {
        for (format, bytes) in [(5, [16, 128, 235, 128]), (6, [128, 16, 128, 235])] {
            let mut composer = ScanoutComposer::new();
            composer.write(16, 0, &bytes).unwrap();
            let mut scanout = scanout(1);
            scanout.overlay = Some(Overlay {
                surface: Surface {
                    format,
                    ..scanout.desktop.clone()
                },
                rect: [0, 0, 1, 0],
                dudx: 1 << 20,
                dvdy: 1 << 20,
                v_offset: 0,
            });
            assert_eq!(
                composer
                    .compose(&scanout, 1, &HashMap::new())
                    .unwrap()
                    .unwrap()
                    .rgba,
                [0, 0, 0, 255, 255, 255, 255, 255]
            );
        }
        let mut composer = ScanoutComposer::new();
        let mut scanout = scanout(1);
        let mut surface = scanout.desktop.clone();
        surface.buffer = Some(17);
        scanout.overlay = Some(Overlay {
            surface,
            rect: [0, 0, 1, 0],
            dudx: 1 << 20,
            dvdy: 1 << 20,
            v_offset: 0,
        });
        let buffers = HashMap::from([(17, ((2, 1), vec![1, 2, 3, 255, 4, 5, 6, 255]))]);
        assert_eq!(
            composer
                .compose(&scanout, 1, &buffers)
                .unwrap()
                .unwrap()
                .rgba,
            [1, 2, 3, 255, 4, 5, 6, 255]
        );
    }

    #[test]
    fn cursor_windows_inversion_and_x11_transparency() {
        let mut composer = ScanoutComposer::new();
        composer.write(16, 0, &[7, 9]).unwrap();
        let mut scanout = scanout(0);
        let mut pattern = vec![0; 1024];
        pattern[0] = 0xc0;
        pattern[8] = 0x80;
        scanout.cursor = Some(Cursor {
            x: 0,
            y: 0,
            x11: false,
            colors: [0x123456, 0xabcdef],
            pattern,
        });
        let frame = composer
            .compose(&scanout, 1, &HashMap::new())
            .unwrap()
            .unwrap();
        assert_eq!(frame.rgba, [248, 248, 248, 255, 9, 9, 9, 255]);
        let cursor = scanout.cursor.as_mut().unwrap();
        cursor.x11 = true;
        cursor.pattern[0] = 0x80;
        let frame = composer
            .compose(&scanout, 1, &HashMap::new())
            .unwrap()
            .unwrap();
        assert_eq!(frame.rgba, [0xab, 0xcd, 0xef, 255, 9, 9, 9, 255]);
    }

    #[test]
    fn scale_wide_half_mode_and_held_picture() {
        let mut composer = ScanoutComposer::new();
        composer.write(16, 0, &[7, 9]).unwrap();
        let mut scanout = scanout(0);
        scanout.height = 2;
        scanout.half = true;
        scanout.wide = true;
        let frame = composer
            .compose(&scanout, 2, &HashMap::new())
            .unwrap()
            .unwrap();
        assert_eq!((frame.width, frame.height), (8, 4));
        for row in frame.rgba.chunks_exact(32) {
            assert_eq!(&row[..16], &[7, 7, 7, 255].repeat(4));
            assert_eq!(&row[16..], &[9, 9, 9, 255].repeat(4));
        }
        scanout.held = true;
        assert!(
            composer
                .compose(&scanout, 2, &HashMap::new())
                .unwrap()
                .is_none()
        );
        assert!(
            composer
                .compose(&scanout, 1, &HashMap::new())
                .unwrap()
                .is_some()
        );
    }
}
