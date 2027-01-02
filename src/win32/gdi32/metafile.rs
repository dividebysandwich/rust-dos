//! Windows metafiles: a handle for a metafile's bytes
//! (SetMetaFileBitsEx), and PlayMetaFile drawing its records into a DC.
//! Wise's installer keeps the pictures of its dialogs as metafiles.

use super::{Kind, Region, add, gdi, set_error};
use crate::cpu::Cpu;
use crate::win32::kernel32::files;
use std::cell::Cell;

const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_DATA: u32 = 13;

/// A metafile header's size: 9 words.
pub(crate) const HEADER: usize = 18;
/// What GetObjectType says of a region.
const OBJ_REGION: u32 = 8;

/// The records of `data`, a metafile with its header, as (function,
/// parameters); they stop at the end record or where one would run past
/// the data.
pub fn records(data: &[u8]) -> Vec<(u16, Vec<u16>)> {
    let mut out = Vec::new();
    let header_words = data
        .get(2..4)
        .map_or(9, |b| u16::from_le_bytes([b[0], b[1]]));
    let mut at = header_words as usize * 2;
    while let Some((function, end)) = record_header(data, at) {
        let Some(params) = data.get(at + 6..end) else {
            break;
        };
        let params = params
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        out.push((function, params));
        at = end;
    }
    out
}

/// A non-EOF record's function and declared end, if its header is
/// present. Its parameters may still be beyond the bytes read so far.
fn record_header(data: &[u8], at: usize) -> Option<(u16, usize)> {
    let b = data.get(at..at + 6)?;
    let words = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let function = u16::from_le_bytes([b[4], b[5]]);
    if function == 0 || words < 3 {
        return None;
    }
    let end = words.checked_mul(2)?.checked_add(at)?;
    Some((function, end))
}

/// Read the records of a Win16 disk metafile through the guest's DOS
/// filesystem. Use the descriptor's header. The Windows probes play
/// from byte 18 with other header sizes and file types in the file.
/// Stop at EOF or the caller's limit on an unterminated file.
pub(crate) fn read_file(
    cpu: &mut Cpu,
    name: &str,
    header: &[u8; HEADER],
    limit: usize,
) -> Vec<u8> {
    let next = Cell::new(HEADER);
    let Ok(mut data) = files::read_while(cpu, name, |data| {
        if data.len() >= limit {
            return false;
        }
        while next.get() + 6 <= data.len() {
            let Some((_, end)) = record_header(data, next.get()) else {
                return false;
            };
            if end > limit {
                return false;
            }
            if end > data.len() {
                break;
            }
            next.set(end);
        }
        true
    }) else {
        return Vec::new();
    };
    let Some(file_header) = data.get_mut(..HEADER) else {
        return Vec::new();
    };
    file_header.copy_from_slice(header);
    data.truncate(limit);
    data
}

/// Whether `data` starts with a metafile header: in memory (1) or on
/// disk (2), 9 words long.
pub(crate) fn is_metafile(data: &[u8]) -> bool {
    data.len() >= HEADER
        && matches!(u16::from_le_bytes([data[0], data[1]]), 1 | 2)
        && u16::from_le_bytes([data[2], data[3]]) == 9
}

pub(super) fn metafile(cpu: &mut Cpu, handle: u32) -> Option<Vec<u8>> {
    match &gdi(cpu).get(handle)?.kind {
        Kind::MetaFile { data } => Some(data.clone()),
        _ => None,
    }
}

/// SetMetaFileBitsEx(size, data): a metafile handle for a copy of the
/// `size` bytes at `data`, or 0 when they don't start with a metafile
/// header.
pub fn set_meta_file_bits_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[size, at] = args else { unreachable!() };
    // The bytes have to be there before a buffer of their size is made:
    // a wrong size can't make the host allocate gigabytes.
    if !cpu.bus.guest_probe(at, size as usize, false) {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if !is_metafile(&data) {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(0);
    }
    Some(add(cpu, Kind::MetaFile { data }))
}

/// GetMetaFileBitsEx(metafile, size, buffer): the metafile's bytes, or
/// their number when `buffer` is 0.
pub fn get_meta_file_bits_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, size, buffer] = args else {
        unreachable!()
    };
    let Some(data) = metafile(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if buffer == 0 {
        return Some(data.len() as u32);
    }
    let n = data.len().min(size as usize);
    cpu.bus.guest_write_bytes(buffer, &data[..n]);
    Some(n as u32)
}

/// DeleteMetaFile(metafile).
pub fn delete_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if metafile(cpu, args[0]).is_none() {
        // Error 87 for any handle but a metafile's, which Windows 98 SE
        // leaves: 0, an enhanced metafile's, a brush's, a deleted
        // brush's, a region's and most stock objects'. The white, grey
        // and black brushes, the white and null pens and the default
        // palette (stock objects 0, 2, 4, 6, 8 and 15) leave none
        // (fixtures/probe-enh-metafile, "DeleteMetaFile" and
        // "DeleteMetaFile of stock object" in results-depth-win98se-
        // 86box.txt).
        let quiet = super::gdi(cpu)
            .stock_index(args[0])
            .is_some_and(|i| matches!(i, 0 | 2 | 4 | 6 | 8 | 15));
        if !quiet {
            set_error(cpu, super::ERROR_INVALID_PARAMETER);
        }
        return Some(0);
    }
    super::delete_object_now(cpu, args[0]);
    Some(1)
}

/// PlayMetaFile(hdc, metafile): draws the metafile's records into the DC
/// through GDI's own functions. The objects its records make are deleted
/// at the end, and the DC gets back the pen, brush, font, palette and clip
/// region it had, as on Windows 98 SE (fixtures/probe-metafile-record,
/// "each call played"). Its other settings stay as the records left them.
/// Records this doesn't know are left out: escapes, changes to a palette's
/// entries, and bitmaps of a device's own format. The bitmap of a BitBlt
/// or StretchBlt is drawn, which Windows didn't do with the probe's of one
/// bit a pixel.
pub fn play_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, handle] = args else { unreachable!() };
    let Some(data) = metafile(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    play_meta_file_data(cpu, hdc, &data)
}

/// Play the records of a memory metafile, including one in a Win16
/// global block. The caller supplies the bytes of its metafile.
pub(crate) fn play_meta_file_data(cpu: &mut Cpu, hdc: u32, data: &[u8]) -> Option<u32> {
    let records = records(data);
    // Guest memory for the records' structures, points, text and DIBs.
    let need = records
        .iter()
        .map(|(_, p)| p.len() * 4 + 64)
        .max()
        .unwrap_or(64);
    let scratch = crate::win32::ole32::task_alloc(cpu, need as u32);
    if scratch == 0 {
        return Some(0);
    }
    let mut player = Player {
        hdc,
        scratch,
        objects: Vec::new(),
        selected: Vec::new(),
        palette: 0,
        saves: MOST_SAVED,
    };
    let clip = gdi(cpu).dc(hdc).map(|d| d.attrs.clip.clone());
    for (function, p) in &records {
        player.play(cpu, *function, p);
    }
    if let (Some(clip), Some(dc)) = (clip, gdi(cpu).dc_mut(hdc)) {
        dc.attrs.clip = clip;
    }
    for (_, original) in std::mem::take(&mut player.selected) {
        super::dc::select_object(cpu, &[hdc, original]);
    }
    if player.palette != 0 {
        super::palette::select_palette(cpu, &[hdc, player.palette, 1]);
    }
    for object in player.objects.into_iter().flatten() {
        if object != 0 {
            super::delete_object(cpu, &[object]);
        }
    }
    crate::win32::ole32::task_free(cpu, scratch);
    Some(1)
}

/// A 16-bit parameter as the signed number it is.
fn signed(word: u16) -> u32 {
    word as i16 as i32 as u32
}

/// Words as the bytes they hold.
fn bytes(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

struct Player {
    hdc: u32,
    /// Guest memory big enough for any record's parameters, widened.
    scratch: u32,
    /// The metafile's object table: the handles its records made, by
    /// index; Some(0) for an object this doesn't make (a brush of a
    /// device's bitmap).
    objects: Vec<Option<u32>>,
    /// The objects the DC had selected before a record selected one of
    /// that type: (type, handle).
    selected: Vec<(u32, u32)>,
    /// The palette the DC had before a record selected one, 0 for none.
    palette: u32,
    /// How many more rectangles of clip regions SaveDC may keep.
    saves: usize,
}

/// A malformed metafile could have SaveDC keep copies of a large clip
/// region until the host's memory is gone.
const MOST_SAVED: usize = 0x10_0000;

impl Player {
    /// Put `bytes` in the scratch memory, from its start plus `offset`.
    fn put(&self, cpu: &mut Cpu, offset: u32, bytes: &[u8]) -> u32 {
        cpu.bus.guest_write_bytes(self.scratch + offset, bytes);
        self.scratch + offset
    }

    /// The object made by a record goes in the first free place of the
    /// table.
    fn keep(&mut self, handle: u32) {
        match self.objects.iter().position(Option::is_none) {
            Some(i) => self.objects[i] = Some(handle),
            None => self.objects.push(Some(handle)),
        }
    }

    /// Points as (x, y) pairs of signed words, widened to POINTs.
    fn points(&self, cpu: &mut Cpu, words: &[u16]) -> u32 {
        let wide: Vec<u8> = words
            .iter()
            .flat_map(|&w| signed(w).to_le_bytes())
            .collect();
        self.put(cpu, 0, &wide)
    }

    /// A BITBLT or STRETCHBLT record with a bitmap, the DIB from word `at`
    /// of `p`. For an operation that has no source the bitmap counts as a
    /// source DC's all the same ("BitBlt with a source DC in a metafile"
    /// and "played StretchBlt from twice the size past the source" in
    /// fixtures/probe-patblt-negative).
    fn blit(
        &self,
        cpu: &mut Cpu,
        hdc: u32,
        (p, at): (&[u16], usize),
        (to, from): ([u32; 4], [u32; 4]),
        rop: u32,
    ) {
        let Some((info, bits)) = self.dib(cpu, p, at, 0) else {
            return;
        };
        if !super::draw::uses_source((rop >> 16) as u8) {
            let size = if cpu.bus.guest_read_32(info) == 12 {
                let word = |cpu: &mut Cpu, at| i32::from(cpu.bus.guest_read_16(info + at));
                (word(cpu, 4), word(cpu, 6))
            } else {
                let long = |cpu: &mut Cpu, at| cpu.bus.guest_read_32(info + at) as i32;
                (long(cpu, 4), long(cpu, 8).wrapping_abs())
            };
            let unread = super::draw::Unread {
                rect: from.map(|v| v as i32),
                origin: (0, 0),
                size: Some(size),
                section: false,
            };
            super::draw::fill_beside(cpu, hdc, to.map(|v| v as i32), unread, rop);
            return;
        }
        let [x, y, w, h] = to;
        let [xs, ys, ws, hs] = from;
        let args = [hdc, x, y, w, h, xs, ys, ws, hs, bits, info, 0, rop];
        super::bitmap::play_di_bits(cpu, &args);
    }

    /// A DIB that starts at `p[from]`: its BITMAPINFO and its bits, put
    /// in the scratch memory.
    /// `usage` says whether its colors are palette indices.
    fn dib(&self, cpu: &mut Cpu, p: &[u16], from: usize, usage: u32) -> Option<(u32, u32)> {
        let dib = bytes(p.get(from..)?);
        let word = |at: usize| {
            dib.get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let dword = |at: usize| {
            dib.get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let header = dword(0)?;
        let (bpp, used) = if header == 12 {
            (word(10)?, 0)
        } else {
            (word(14)?, dword(32)?)
        };
        let compression = if header == 12 { 0 } else { dword(16)? };
        let entries = if used != 0 {
            used
        } else if bpp <= 8 {
            1 << bpp
        } else if compression == 3 {
            3
        } else {
            0
        };
        let entry = match (usage, header) {
            (1, _) => 2,
            (_, 12) => 3,
            _ => 4,
        };
        let bits = header.checked_add(entries.checked_mul(entry)?)?;
        if bits as usize > dib.len() {
            return None;
        }
        let at = self.put(cpu, 0, &dib);
        Some((at, at + bits))
    }

    fn play(&mut self, cpu: &mut Cpu, function: u16, p: &[u16]) {
        let hdc = self.hdc;
        let w = |i: usize| p.get(i).copied().unwrap_or(0);
        let s = |i: usize| signed(w(i));
        let dword = |i: usize| w(i) as u32 | (w(i + 1) as u32) << 16;
        // The arguments of a call whose record has the last one first.
        let call =
            |n: usize| -> Vec<u32> { std::iter::once(hdc).chain((0..n).rev().map(s)).collect() };
        use super::{bitmap, dc, draw, font, palette, rgn};
        match function {
            0x001E => {
                let clip = gdi(cpu).dc(hdc).and_then(|d| d.attrs.clip.as_ref());
                let rects = 1 + clip.map_or(0, |c| c.rects.len());
                if let Some(left) = self.saves.checked_sub(rects) {
                    self.saves = left;
                    dc::save_dc(cpu, &[hdc]);
                }
            }
            0x0127 => {
                dc::restore_dc(cpu, &[hdc, s(0)]);
            }
            0x0102 => {
                dc::set_bk_mode(cpu, &[hdc, w(0) as u32]);
            }
            0x0103 => {
                dc::set_map_mode(cpu, &[hdc, w(0) as u32]);
            }
            0x0104 => {
                dc::set_rop2(cpu, &[hdc, w(0) as u32]);
            }
            0x0106 => {
                dc::set_poly_fill_mode(cpu, &[hdc, w(0) as u32]);
            }
            0x0107 => {
                dc::set_stretch_blt_mode(cpu, &[hdc, w(0) as u32]);
            }
            0x012E => {
                dc::set_text_align(cpu, &[hdc, w(0) as u32]);
            }
            0x0201 => {
                dc::set_bk_color(cpu, &[hdc, dword(0)]);
            }
            0x0209 => {
                dc::set_text_color(cpu, &[hdc, dword(0)]);
            }
            0x020B => {
                dc::set_window_org_ex(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x020C => {
                dc::set_window_ext_ex(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x020D => {
                dc::set_viewport_org_ex(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x020E => {
                dc::set_viewport_ext_ex(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x0214 => {
                draw::move_to_ex(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x0213 => {
                draw::line_to(cpu, &[hdc, s(1), s(0)]);
            }
            0x041B => {
                draw::rectangle(cpu, &[hdc, s(3), s(2), s(1), s(0)]);
            }
            0x0418 => {
                draw::ellipse(cpu, &[hdc, s(3), s(2), s(1), s(0)]);
            }
            0x0324 | 0x0325 => {
                let count = w(0) as usize;
                let Some(xy) = p.get(1..1 + count * 2) else {
                    return;
                };
                let at = self.points(cpu, xy);
                if function == 0x0324 {
                    draw::polygon(cpu, &[hdc, at, count as u32]);
                } else {
                    draw::polyline(cpu, &[hdc, at, count as u32]);
                }
            }
            0x061C => {
                draw::round_rect(cpu, &call(6));
            }
            0x0817 => {
                draw::arc(cpu, &call(8));
            }
            0x0830 => {
                draw::chord(cpu, &call(8));
            }
            0x081A => {
                draw::pie(cpu, &call(8));
            }
            0x0538 => {
                let figures = w(0) as usize;
                let Some(counts) = p.get(1..1 + figures) else {
                    return;
                };
                let total: usize = counts.iter().map(|&c| c as usize).sum();
                let from = 1 + figures;
                let Some(xy) = p.get(from..from + total * 2) else {
                    return;
                };
                let at = self.points(cpu, xy);
                let counts: Vec<u8> = counts
                    .iter()
                    .flat_map(|&c| (c as u32).to_le_bytes())
                    .collect();
                let counts = self.put(cpu, 8 * total as u32, &counts);
                draw::poly_polygon(cpu, &[hdc, at, counts, figures as u32]);
            }
            0x041F => {
                draw::set_pixel(cpu, &[hdc, s(3), s(2), dword(0)]);
            }
            0x0419 => {
                draw::flood_fill(cpu, &[hdc, s(3), s(2), dword(0)]);
            }
            0x0548 => {
                draw::ext_flood_fill(cpu, &[hdc, s(4), s(3), dword(1), w(0) as u32]);
            }
            0x0416 => {
                dc::intersect_clip_rect(cpu, &call(4));
            }
            0x0415 => {
                dc::exclude_clip_rect(cpu, &call(4));
            }
            0x0220 => {
                dc::offset_clip_rgn(cpu, &call(2));
            }
            0x020F => {
                dc::offset_window_org_16(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x0211 => {
                dc::offset_viewport_org_16(cpu, &[hdc, s(1), s(0), 0]);
            }
            0x0410 => {
                dc::scale_window_ext_16(cpu, &[hdc, s(3), s(2), s(1), s(0), 0]);
            }
            0x0412 => {
                dc::scale_viewport_ext_16(cpu, &[hdc, s(3), s(2), s(1), s(0), 0]);
            }
            0x0108 => {
                dc::set_text_character_extra(cpu, &call(1));
            }
            0x020A => {
                dc::set_text_justification(cpu, &call(2));
            }
            0x0231 => {
                dc::set_mapper_flags(cpu, &[hdc, dword(0)]);
            }
            0x0228 | 0x0429 | 0x012A | 0x012B => {
                let object = |i: usize| self.objects.get(w(i) as usize).copied().flatten();
                let Some(region) = object(0).filter(|&h| h != 0) else {
                    return;
                };
                match function {
                    0x012A => draw::invert_rgn(cpu, &[hdc, region]),
                    0x012B => draw::paint_rgn(cpu, &[hdc, region]),
                    _ => {
                        let Some(brush) = object(1) else {
                            return;
                        };
                        if function == 0x0228 {
                            draw::fill_rgn(cpu, &[hdc, region, brush])
                        } else {
                            draw::frame_rgn(cpu, &[hdc, region, brush, s(3), s(2)])
                        }
                    }
                };
            }
            // BitBlt and StretchBlt without a source DC. Windows records no
            // such StretchBlt (`record::blt`), and one from elsewhere
            // draws nothing on Windows 98 SE ("played a StretchBlt record
            // made by hand" in fixtures/probe-patblt-negative).
            0x0940 if p.len() == 9 => {
                draw::pat_blt(cpu, &[hdc, s(8), s(7), s(6), s(5), dword(0)]);
            }
            0x0B41 if p.len() == 11 => {}
            0x0D33 => {
                let usage = w(0) as u32;
                if let Some((info, bits)) = self.dib(cpu, p, 9, usage) {
                    let mut args = vec![hdc];
                    args.extend((1..9).rev().map(s));
                    args.extend([bits, info, usage]);
                    bitmap::set_di_bits_to_device(cpu, &args);
                }
            }
            0x061D => {
                draw::pat_blt(cpu, &[hdc, s(5), s(4), s(3), s(2), dword(0)]);
            }
            0x0F43 => {
                if let Some((info, bits)) = self.dib(cpu, p, 11, w(2) as u32) {
                    bitmap::play_di_bits(
                        cpu,
                        &[
                            hdc,
                            s(10),
                            s(9),
                            s(8),
                            s(7),
                            s(6),
                            s(5),
                            s(4),
                            s(3),
                            bits,
                            info,
                            w(2) as u32,
                            dword(0),
                        ],
                    );
                }
            }
            0x0B41 => {
                let to = [s(9), s(8), s(7), s(6)];
                let from = [s(5), s(4), s(3), s(2)];
                self.blit(cpu, hdc, (p, 10), (to, from), dword(0));
            }
            0x0940 => {
                let to = [s(7), s(6), s(5), s(4)];
                let from = [s(3), s(2), s(5), s(4)];
                self.blit(cpu, hdc, (p, 8), (to, from), dword(0));
            }
            0x0521 => {
                let count = w(0) as usize;
                let words = count.div_ceil(2);
                let text = bytes(p.get(1..1 + words).unwrap_or(&[]));
                let at = self.put(cpu, 0, &text[..count.min(text.len())]);
                font::text_out(cpu, &[hdc, s(2 + words), s(1 + words), at, count as u32]);
            }
            0x0A32 => {
                let count = w(2) as usize;
                let options = w(3) as u32;
                let mut at = 4;
                let mut rect = 0;
                if options & 0x6 != 0 {
                    let r: Vec<u8> = (0..4).flat_map(|i| s(4 + i).to_le_bytes()).collect();
                    rect = self.put(cpu, 0, &r);
                    at += 4;
                }
                let words = count.div_ceil(2);
                let text = bytes(p.get(at..at + words).unwrap_or(&[]));
                // The advances, if the record has them, after the text.
                let dx = match p.get(at + words..at + words + count) {
                    Some(dx) if count != 0 => {
                        let wide: Vec<u8> =
                            dx.iter().flat_map(|&d| signed(d).to_le_bytes()).collect();
                        self.put(cpu, 16 + 2 * words as u32, &wide)
                    }
                    _ => 0,
                };
                let text = self.put(cpu, 16, &text[..count.min(text.len())]);
                font::ext_text_out(
                    cpu,
                    &[hdc, s(1), s(0), options, rect, text, count as u32, dx],
                );
            }
            0x02FA => {
                // LOGPEN16 to LOGPEN: style, width, color.
                let pen: Vec<u8> = [w(0) as u32, s(1), s(2), dword(3)]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect();
                let at = self.put(cpu, 0, &pen);
                let handle = super::create_pen_indirect(cpu, &[at]).unwrap_or(0);
                self.keep(handle);
            }
            0x02FC => {
                // LOGBRUSH16 to LOGBRUSH: style, color, hatch.
                let brush: Vec<u8> = [w(0) as u32, dword(1), w(3) as u32]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect();
                let at = self.put(cpu, 0, &brush);
                let handle = super::create_brush_indirect(cpu, &[at]).unwrap_or(0);
                self.keep(handle);
            }
            0x02FB => {
                // LOGFONT16 to LOGFONTA: five numbers widened, then the
                // bytes and the face name as they are.
                let mut logfont: Vec<u8> = (0..5).flat_map(|i| s(i).to_le_bytes()).collect();
                let mut rest = bytes(p.get(5..).unwrap_or(&[]));
                rest.resize(40, 0);
                rest[39] = 0;
                logfont.extend(rest);
                let at = self.put(cpu, 0, &logfont);
                let handle = font::create_font_indirect(cpu, &[at]).unwrap_or(0);
                self.keep(handle);
            }
            0x00F7 => {
                // The record's parameters are a LOGPALETTE.
                let entries = 2 * w(1) as usize;
                let handle = match p.get(..2 + entries) {
                    Some(log) => {
                        let at = self.put(cpu, 0, &bytes(log));
                        palette::create_palette(cpu, &[at]).unwrap_or(0)
                    }
                    None => 0,
                };
                self.keep(handle);
            }
            0x0142 => {
                let usage = w(1) as u32;
                let handle = match self.dib(cpu, p, 2, usage) {
                    Some((info, _)) => {
                        super::create_dib_pattern_brush_pt(cpu, &[info, usage]).unwrap_or(0)
                    }
                    None => 0,
                };
                self.keep(handle);
            }
            0x06FF => {
                let rects = super::convert::region_rects(p);
                let handle = rgn::new_region(cpu, Region { rects });
                self.keep(handle);
            }
            0x01F9 => self.keep(0),
            0x0234 => {
                let Some(&Some(handle)) = self.objects.get(w(0) as usize) else {
                    return;
                };
                if handle == 0 {
                    return;
                }
                let old = palette::select_palette(cpu, &[hdc, handle, 1]).unwrap_or(0);
                if self.palette == 0 {
                    self.palette = old;
                }
            }
            0x0035 => {
                palette::realize_palette(cpu, &[hdc]);
            }
            0x012D => {
                let Some(&Some(handle)) = self.objects.get(w(0) as usize) else {
                    return;
                };
                if handle == 0 {
                    return;
                }
                let kind = super::gdi(cpu).get(handle).map(|o| o.type_of());
                let old = dc::select_object(cpu, &[hdc, handle]).unwrap_or(0);
                if let Some(kind) = kind.filter(|&k| k != OBJ_REGION)
                    && !self.selected.iter().any(|&(k, _)| k == kind)
                {
                    self.selected.push((kind, old));
                }
            }
            0x01F0 => {
                if let Some(slot) = self.objects.get_mut(w(0) as usize)
                    && let Some(handle) = slot.take()
                    && handle != 0
                {
                    super::delete_object(cpu, &[handle]);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A metafile of `records` (function, parameters), with its header
    /// and the end record.
    fn metafile(records: &[(u16, &[u16])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (function, params) in records.iter().chain([(0u16, &[][..])].iter()) {
            body.extend((3 + params.len() as u32).to_le_bytes());
            body.extend(function.to_le_bytes());
            for p in params.iter() {
                body.extend(p.to_le_bytes());
            }
        }
        let mut data = vec![1, 0, 9, 0, 0, 3];
        data.extend((((HEADER + body.len()) / 2) as u32).to_le_bytes());
        data.extend([0u8; 8]);
        data.extend(body);
        data
    }

    #[test]
    fn records_are_read_up_to_the_end_record() {
        let data = metafile(&[(0x020C, &[200, 100]), (0x0107, &[3])]);
        assert!(is_metafile(&data));
        assert_eq!(
            records(&data),
            vec![(0x020C, vec![200, 100]), (0x0107, vec![3])]
        );
    }

    #[test]
    fn a_record_past_the_end_stops_the_list() {
        let mut data = metafile(&[(0x0107, &[3]), (0x020C, &[200, 100])]);
        // The second record says it is longer than what is left.
        let at = HEADER + 8;
        data[at..at + 4].copy_from_slice(&1000u32.to_le_bytes());
        assert_eq!(records(&data), vec![(0x0107, vec![3])]);
        assert!(!is_metafile(&data[..10]));
        assert!(!is_metafile(&[
            3, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
    }
}
