//! SetWinMetaFileBits: a Windows metafile's records as an enhanced
//! metafile's.
//!
//! What Windows 98 SE makes of each record is in fixtures/
//! probe-metafile-record ("SetWinMetaFileBits", "each call converted").
//! Objects get their record when something is drawn with them. Bitmaps
//! of BitBlt and StretchBlt, escapes and the spacing of text by
//! SetTextJustification aren't converted there, and aren't here.

use super::metafile::{is_metafile, records};
use super::{FALSE, Kind, Rect, add, dc, font, gdi, set_error};
use crate::cpu::Cpu;

const ERROR_INVALID_DATA: u32 = 13;
const MM_ISOTROPIC: u32 = 7;
const MM_ANISOTROPIC: u32 = 8;
const HORZSIZE: u32 = 4;
const VERTSIZE: u32 = 6;
const HORZRES: u32 = 8;
const VERTRES: u32 = 10;
const HEADER: usize = 88;
/// The stock objects, as an enhanced metafile's records name them.
const STOCK: u32 = 0x8000_0000;
const PATCOPY_STRETCHBLT: usize = 108;

/// An object of the Windows metafile's table.
#[derive(Clone)]
enum Object {
    /// A pen, brush or font (its place in `Selected`), the enhanced
    /// record that makes it without its number, and the number once it
    /// has been made.
    Tool {
        kind: usize,
        function: u32,
        body: Vec<u8>,
        /// A font's LOGFONTA.
        log: Option<Vec<u8>>,
        number: Option<u32>,
    },
    Palette {
        entries: Vec<u8>,
        number: Option<u32>,
    },
    /// Its rectangles.
    Region(Vec<Rect>),
    Unknown,
}

const PEN: usize = 0;
const BRUSH: usize = 1;
const FONT: usize = 2;
const PALETTE: usize = 3;
/// The stock object of each kind that Windows selects at the end.
const STOCK_OF: [u32; 4] = [7, 0, 13, 15];

/// What is selected: for a pen, a brush and a font the object's place in
/// `Converter::made`, None for the DC's own.
type Selected = [Option<usize>; 3];

struct Converter {
    /// A memory DC with the metafile's mapping and font.
    dc: u32,
    out: Vec<u8>,
    count: u32,
    bounds: Option<Rect>,
    /// Every object a record made, and the table's places with theirs.
    made: Vec<Object>,
    table: Vec<Option<usize>>,
    /// The Windows metafile's selection, and the enhanced one's so far.
    wanted: Selected,
    current: Selected,
    saved: Vec<(Selected, Selected)>,
    /// Enhanced object numbers given out, from 1: the kind of each, and
    /// whether it was selected.
    numbers: Vec<(usize, bool)>,
    /// The palette's entries that were selected last.
    palette: Vec<u8>,
    /// A MoveTo that no line has used yet.
    moved: Option<(i32, i32)>,
    /// The fonts made for `dc`.
    fonts: Vec<u32>,
    /// Hundredths of a millimeter in a pixel's width.
    pixel: f32,
}

fn le(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn bytes(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// A pixel rectangle's words, or those of an empty one.
fn bounds_words(r: Option<Rect>) -> [u32; 4] {
    match r {
        Some(r) => [r.left, r.top, r.right, r.bottom].map(|v| v as u32),
        None => [0, 0, u32::MAX, u32::MAX],
    }
}

/// The most bytes an enhanced metafile made here can have: more than any
/// real picture's.
const LARGEST: usize = 0x400_0000;

impl Converter {
    fn emit(&mut self, function: u32, body: &[u8]) {
        let size = (8 + body.len()).next_multiple_of(4);
        self.out.extend(le(&[function, size as u32]));
        self.out.extend(body);
        self.out.resize(self.out.len().next_multiple_of(4), 0);
        self.count += 1;
    }

    fn device(&self, cpu: &mut Cpu, x: i32, y: i32) -> (i32, i32) {
        gdi(cpu).dc(self.dc).map_or((x, y), |d| d.to_device(x, y))
    }

    fn logical(&self, cpu: &mut Cpu, x: i32, y: i32) -> (i32, i32) {
        gdi(cpu).dc(self.dc).map_or((x, y), |d| d.to_logical(x, y))
    }

    /// Take the pixels `r`, its right and bottom ones included, into the
    /// metafile's bounds.
    fn cover(&mut self, r: Rect) {
        self.bounds = Some(match self.bounds {
            None => r,
            Some(b) => Rect::new(
                b.left.min(r.left),
                b.top.min(r.top),
                b.right.max(r.right),
                b.bottom.max(r.bottom),
            ),
        });
    }

    /// The pixels of the logical rectangle from (x, y) to (r, b), the
    /// right and bottom ones left out; None for an empty one.
    fn pixels(&self, cpu: &mut Cpu, x: i32, y: i32, r: i32, b: i32) -> Option<Rect> {
        let (x0, y0) = self.device(cpu, x, y);
        let (x1, y1) = self.device(cpu, r, b);
        let (left, right) = (x0.min(x1), x0.max(x1) - 1);
        let (top, bottom) = (y0.min(y1), y0.max(y1) - 1);
        (left <= right && top <= bottom).then(|| Rect::new(left, top, right, bottom))
    }

    /// The bounds of `points`, which count whole.
    fn around(&mut self, cpu: &mut Cpu, points: &[(i32, i32)]) -> Option<Rect> {
        let mut r: Option<Rect> = None;
        for &(x, y) in points {
            let (x, y) = self.device(cpu, x, y);
            r = Some(r.map_or(Rect::new(x, y, x, y), |r| {
                Rect::new(r.left.min(x), r.top.min(y), r.right.max(x), r.bottom.max(y))
            }));
        }
        if let Some(r) = r {
            self.cover(r);
        }
        r
    }

    /// The enhanced number of the object `made[i]`, with the record that
    /// makes it if it has none yet.
    fn number(&mut self, i: usize) -> Option<u32> {
        let next = self.numbers.len() as u32 + 1;
        let (kind, function, body) = match &mut self.made[i] {
            Object::Tool {
                number: Some(n), ..
            }
            | Object::Palette {
                number: Some(n), ..
            } => {
                return Some(*n);
            }
            Object::Tool {
                kind,
                function,
                body,
                number,
                ..
            } => {
                *number = Some(next);
                (*kind, *function, body.clone())
            }
            Object::Palette { entries, number } => {
                *number = Some(next);
                let mut body = le(&[(entries.len() as u32 / 4) << 16 | 0x300]);
                body.extend(&*entries);
                (PALETTE, 49, body)
            }
            _ => return None,
        };
        self.numbers.push((kind, false));
        let mut record = le(&[next]);
        record.extend(body);
        self.emit(function, &record);
        Some(next)
    }

    fn select_number(&mut self, n: u32) {
        self.numbers[n as usize - 1].1 = true;
        self.emit(37, &le(&[n]));
    }

    /// Before something is drawn with the tools `kinds`: the records that
    /// make and select those the metafile has selected.
    fn use_tools(&mut self, kinds: &[usize]) {
        for &kind in kinds {
            if self.wanted[kind] == self.current[kind] {
                continue;
            }
            match self.wanted[kind] {
                Some(i) => {
                    if let Some(n) = self.number(i) {
                        self.select_number(n);
                    }
                }
                None => self.emit(37, &le(&[STOCK | STOCK_OF[kind]])),
            }
            self.current[kind] = self.wanted[kind];
        }
    }

    fn keep(&mut self, object: Object) {
        self.made.push(object);
        let i = Some(self.made.len() - 1);
        match self.table.iter().position(Option::is_none) {
            Some(free) => self.table[free] = i,
            None => self.table.push(i),
        }
    }

    /// The rectangle, box or arc of `p`, whose last four words are its
    /// rectangle, with `rest` after the box.
    fn shape(&mut self, cpu: &mut Cpu, function: u32, corners: [i32; 4], rest: &[u32]) {
        let [l, t, r, b] = corners;
        self.use_tools(&[PEN, BRUSH]);
        // A shape less than a pixel wide still has its pixel's box.
        let (x0, y0) = self.device(cpu, l, t);
        let (x1, y1) = self.device(cpu, r, b);
        let (x0, x1) = (x0.min(x1), (x0.max(x1) - 1).max(x0.min(x1)));
        let (y0, y1) = (y0.min(y1), (y0.max(y1) - 1).max(y0.min(y1)));
        let pixels = Rect::new(x0, y0, x1, y1);
        self.cover(pixels);
        let (l, t) = self.logical(cpu, pixels.left, pixels.top);
        let (r, b) = self.logical(cpu, pixels.right, pixels.bottom);
        let mut body = le(&[l, t, r, b].map(|v| v as u32));
        body.extend(le(rest));
        self.emit(function, &body);
    }

    /// STRETCHBLT without a source, which PatBlt and a BitBlt of a rop
    /// that reads none become.
    fn pat_blt(&mut self, cpu: &mut Cpu, rop: u32, x: i32, y: i32, w: i32, h: i32) {
        self.use_tools(&[BRUSH]);
        let r = self.pixels(cpu, x, y, x + w, y + h);
        if let Some(r) = r {
            self.cover(r);
        }
        let mut body = le(&bounds_words(r));
        body.extend(le(&[x as u32, y as u32, w as u32, h as u32, rop, 0, 0]));
        // The source's transform is the identity.
        let one = 1.0f32.to_bits();
        body.extend(le(&[one, 0, 0, one, 0, 0]));
        body.resize(PATCOPY_STRETCHBLT - 8, 0);
        self.emit(77, &body);
    }

    /// STRETCHDIBITS of the packed DIB `dib`, for the logical rectangle
    /// `at` and the source's.
    fn stretch_dib(&mut self, cpu: &mut Cpu, dib: &[u8], usage: u32, rop: u32, at: [[i32; 4]; 2]) {
        const START: u32 = 80;
        let Some(info) = info_size(dib, usage).filter(|&n| n <= dib.len()) else {
            return;
        };
        let [[x, y, w, h], src] = at;
        let r = self.pixels(cpu, x, y, x + w, y + h);
        if let Some(r) = r {
            self.cover(r);
        }
        let mut body = le(&bounds_words(r));
        body.extend(le(&[x, y, src[0], src[1], src[2], src[3]].map(|v| v as u32)));
        let (info, bits) = (info as u32, (dib.len() - info) as u32);
        body.extend(le(&[
            START,
            info,
            START + info,
            bits,
            usage,
            rop,
            w as u32,
            h as u32,
        ]));
        body.extend(dib);
        self.emit(81, &body);
    }

    /// EXTTEXTOUTW of `text` at (x, y), with `dx` if the metafile gives
    /// the advances.
    fn text(
        &mut self,
        cpu: &mut Cpu,
        at: (i32, i32),
        options: u32,
        clip: [u32; 4],
        text: &[u8],
        dx: Option<Vec<i32>>,
    ) {
        const START: u32 = 76;
        if !text.is_empty() {
            self.use_tools(&[FONT]);
        }
        let page = font::page_of(cpu, self.dc);
        let wide: Vec<u16> = page.decode(text);
        let mut r = None;
        let mut advances = Vec::new();
        if let Some((own, height)) =
            font::device_advances(cpu, self.dc, text).filter(|_| !text.is_empty())
        {
            // The advances to whole pixels and back: each ends where a
            // pixel does.
            let ends: Vec<i32> = match &dx {
                Some(dx) => running(dx)
                    .into_iter()
                    .map(|v| self.device(cpu, v, 0).0 - self.device(cpu, 0, 0).0)
                    .collect(),
                None => running(&own),
            };
            let origin = self.device(cpu, 0, 0);
            let mut before = 0;
            for &end in &ends {
                let v = self.logical(cpu, origin.0 + end, origin.1).0
                    - self.logical(cpu, origin.0, origin.1).0;
                advances.push((v - before) as u32);
                before = v;
            }
            let (x, y) = self.device(cpu, at.0, at.1);
            let width = ends.last().copied().unwrap_or(0);
            let align = gdi(cpu).dc(self.dc).map_or(0, |d| d.attrs.text_align);
            let left = match align & 6 {
                6 => x - width / 2,
                2 => x - width,
                _ => x,
            };
            let top = match align & 0x18 {
                0x18 => y - height,
                0x08 => y - height,
                _ => y,
            };
            let b = Rect::new(left, top, left + width - 1, top + height - 1);
            self.cover(b);
            r = Some(b);
        }
        let mut body = le(&bounds_words(r));
        // The scale for both ways is the width's, hundredths of a
        // millimeter in a logical unit.
        let unit = (self.device(cpu, 1000, 0).0 - self.device(cpu, 0, 0).0) as f32 / 1000.0;
        let scale = (self.pixel * unit).abs().to_bits();
        body.extend(le(&[1, scale, scale, at.0 as u32, at.1 as u32]));
        let length = wide.len() as u32;
        body.extend(le(&[length, START, options]));
        body.extend(le(&clip));
        body.extend(le(&[(START + 2 * length).next_multiple_of(4)]));
        body.extend(bytes(&wide));
        body.resize(body.len().next_multiple_of(4), 0);
        advances.resize(wide.len(), 0);
        body.extend(le(&advances));
        self.emit(84, &body);
    }

    /// A region's rectangles as RGNDATA, with its bounds.
    fn region_data(rects: &[Rect]) -> Vec<u8> {
        let all = rects
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        let mut data = le(&[32, 1, rects.len() as u32, 16 * rects.len() as u32]);
        data.extend(all.bytes());
        data.extend(rects.iter().flat_map(|r| r.bytes()));
        data
    }

    /// FILLRGN, PAINTRGN and INVERTRGN: `brush` is a fill's brush.
    fn region(&mut self, cpu: &mut Cpu, function: u32, rects: &[Rect], brush: Option<u32>) {
        let all = rects
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        let r = self.pixels(cpu, all.left, all.top, all.right, all.bottom);
        if let Some(r) = r {
            self.cover(r);
        }
        let data = Self::region_data(rects);
        let mut body = le(&bounds_words(r));
        body.extend(le(&[data.len() as u32]));
        body.extend(brush.iter().flat_map(|n| n.to_le_bytes()));
        body.extend(data);
        self.emit(function, &body);
    }

    fn clip_to(&mut self, rects: &[Rect]) {
        const RGN_COPY: u32 = 5;
        let data = Self::region_data(rects);
        let mut body = le(&[data.len() as u32, RGN_COPY]);
        body.extend(data);
        self.emit(75, &body);
    }

    fn convert(&mut self, cpu: &mut Cpu, function: u16, p: &[u16]) {
        let hdc = self.dc;
        let w = |i: usize| p.get(i).copied().unwrap_or(0);
        let s = |i: usize| w(i) as i16 as i32;
        let u = |i: usize| s(i) as u32;
        let dword = |i: usize| w(i) as u32 | (w(i + 1) as u32) << 16;
        let object = |c: &Converter, i: usize| c.table.get(w(i) as usize).copied().flatten();
        match function {
            0x0102 => self.emit(18, &le(&[w(0) as u32])),
            0x0104 => self.emit(20, &le(&[w(0) as u32])),
            0x0106 => self.emit(19, &le(&[w(0) as u32])),
            0x0107 => self.emit(21, &le(&[w(0) as u32])),
            0x0201 => self.emit(25, &le(&[dword(0)])),
            0x0209 => self.emit(24, &le(&[dword(0)])),
            0x0231 => self.emit(16, &le(&[dword(0)])),
            0x012E => {
                dc::set_text_align(cpu, &[hdc, w(0) as u32]);
                self.emit(22, &le(&[w(0) as u32]));
            }
            // SetTextCharacterExtra and SetTextJustification have no
            // record: text has the advances they give.
            0x0108 => {
                dc::set_text_character_extra(cpu, &[hdc, u(0)]);
            }
            0x020A => {
                dc::set_text_justification(cpu, &[hdc, u(1), u(0)]);
            }
            0x0103 => {
                dc::set_map_mode(cpu, &[hdc, w(0) as u32]);
                self.emit(17, &le(&[w(0) as u32]));
            }
            0x020B => {
                dc::set_window_org_16(cpu, &[hdc, u(1), u(0), 0]);
                self.emit(10, &le(&[u(1), u(0)]));
            }
            0x020C => {
                dc::set_window_ext_16(cpu, &[hdc, u(1), u(0), 0]);
                self.emit(9, &le(&[u(1), u(0)]));
            }
            0x020D => {
                dc::set_viewport_org_16(cpu, &[hdc, u(1), u(0), 0]);
                self.emit(12, &le(&[u(1), u(0)]));
            }
            0x020E => {
                dc::set_viewport_ext_16(cpu, &[hdc, u(1), u(0), 0]);
                self.emit(11, &le(&[u(1), u(0)]));
            }
            // The offsets become the origin they lead to.
            0x020F => {
                dc::offset_window_org_16(cpu, &[hdc, u(1), u(0), 0]);
                let (x, y) = gdi(cpu).dc(hdc).map_or((0, 0), |d| d.attrs.window_org);
                self.emit(10, &le(&[x as u32, y as u32]));
            }
            0x0211 => {
                dc::offset_viewport_org_16(cpu, &[hdc, u(1), u(0), 0]);
                let (x, y) = gdi(cpu).dc(hdc).map_or((0, 0), |d| d.attrs.viewport_org);
                self.emit(12, &le(&[x as u32, y as u32]));
            }
            0x0410 => {
                dc::scale_window_ext_16(cpu, &[hdc, u(3), u(2), u(1), u(0), 0]);
                self.emit(32, &le(&[u(3), u(2), u(1), u(0)]));
            }
            0x0412 => {
                dc::scale_viewport_ext_16(cpu, &[hdc, u(3), u(2), u(1), u(0), 0]);
                self.emit(31, &le(&[u(3), u(2), u(1), u(0)]));
            }
            0x001E => {
                dc::save_dc(cpu, &[hdc]);
                self.saved.push((self.wanted, self.current));
                self.emit(33, &[]);
            }
            0x0127 => {
                // How many states back; one that isn't there has no
                // record.
                let level = s(0);
                let depth = self.saved.len() as i32;
                let to = if level < 0 { depth + level } else { level - 1 };
                if !(0..depth).contains(&to) {
                    return;
                }
                dc::restore_dc(cpu, &[hdc, (to - depth) as u32]);
                let state = self.saved[to as usize];
                self.saved.truncate(to as usize);
                (self.wanted, self.current) = state;
                self.emit(34, &le(&[(to - depth) as u32]));
            }
            0x0214 => self.moved = Some((s(1), s(0))),
            0x0213 => {
                self.use_tools(&[PEN]);
                let from = match self.moved.take() {
                    Some(at) => {
                        self.emit(27, &le(&[at.0 as u32, at.1 as u32]));
                        dc_position(cpu, hdc, at);
                        at
                    }
                    None => gdi(cpu).dc(hdc).map_or((0, 0), |d| d.attrs.pos),
                };
                let to = (s(1), s(0));
                self.around(cpu, &[from, to]);
                dc_position(cpu, hdc, to);
                self.emit(54, &le(&[to.0 as u32, to.1 as u32]));
            }
            0x041B => self.shape(cpu, 43, [s(3), s(2), s(1), s(0)], &[]),
            0x0418 => self.shape(cpu, 42, [s(3), s(2), s(1), s(0)], &[]),
            0x061C => self.shape(cpu, 44, [s(5), s(4), s(3), s(2)], &[u(1), u(0)]),
            0x0817 | 0x0830 | 0x081A => {
                let function = match function {
                    0x0817 => 45,
                    0x0830 => 46,
                    _ => 47,
                };
                let ends = [u(3), u(2), u(1), u(0)];
                self.shape(cpu, function, [s(7), s(6), s(5), s(4)], &ends);
            }
            0x0324 | 0x0325 => {
                let count = w(0) as usize;
                let Some(xy) = p.get(1..1 + 2 * count) else {
                    return;
                };
                self.use_tools(&[PEN, BRUSH]);
                let r = self.around(cpu, &points(xy));
                let mut body = le(&bounds_words(r));
                body.extend(le(&[count as u32]));
                body.extend(bytes(xy));
                self.emit(if function == 0x0324 { 86 } else { 87 }, &body);
            }
            0x0538 => {
                let figures = w(0) as usize;
                let Some(counts) = p.get(1..1 + figures) else {
                    return;
                };
                let at = 1 + figures;
                let counts: Vec<u32> = counts.iter().map(|&c| c as u32).collect();
                let total: usize = counts.iter().map(|&c| 2 * c as usize).sum();
                let Some(xy) = p.get(at..at + total) else {
                    return;
                };
                self.use_tools(&[PEN, BRUSH]);
                let r = self.around(cpu, &points(xy));
                let mut body = le(&bounds_words(r));
                body.extend(le(&[figures as u32, xy.len() as u32 / 2]));
                body.extend(le(&counts));
                body.extend(bytes(xy));
                self.emit(91, &body);
            }
            0x061D => self.pat_blt(cpu, dword(0), s(5), s(4), s(3), s(2)),
            // BitBlt and StretchBlt without a source: one with a bitmap
            // isn't converted.
            0x0940 if p.len() == 9 => self.pat_blt(cpu, dword(0), s(8), s(7), s(6), s(5)),
            0x0B41 if p.len() == 11 => self.pat_blt(cpu, dword(0), s(10), s(9), s(8), s(7)),
            0x0F43 => {
                let at = [[s(10), s(9), s(8), s(7)], [s(6), s(5), s(4), s(3)]];
                let dib = bytes(p.get(11..).unwrap_or(&[]));
                self.stretch_dib(cpu, &dib, w(2) as u32, dword(0), at);
            }
            0x0D33 => {
                const SRCCOPY: u32 = 0x00CC_0020;
                // Windows takes the corner for pixels.
                let (x, y) = self.logical(cpu, s(8), s(7));
                let at = [[x, y, s(6), s(5)], [s(4), s(3), s(6), s(5)]];
                let dib = bytes(p.get(9..).unwrap_or(&[]));
                self.stretch_dib(cpu, &dib, w(0) as u32, SRCCOPY, at);
            }
            0x041F => {
                self.around(cpu, &[(s(3), s(2))]);
                self.emit(15, &le(&[u(3), u(2), dword(0)]));
            }
            0x0548 => {
                self.use_tools(&[BRUSH]);
                self.emit(53, &le(&[u(4), u(3), dword(1), w(0) as u32]));
            }
            0x0521 => {
                let count = w(0) as usize;
                let words = count.div_ceil(2);
                let mut text = bytes(p.get(1..1 + words).unwrap_or(&[]));
                text.truncate(count);
                let at = (s(2 + words), s(1 + words));
                self.text(cpu, at, 0, [0; 4], &text, None);
            }
            0x0A32 => {
                let (count, options) = (w(2) as usize, w(3) as u32);
                let mut from = 4;
                let mut clip = [0; 4];
                if options & 6 != 0 {
                    clip = [u(4), u(5), u(6), u(7)];
                    from = 8;
                }
                let words = count.div_ceil(2);
                let mut text = bytes(p.get(from..from + words).unwrap_or(&[]));
                text.truncate(count);
                let dx = p
                    .get(from + words..from + words + count)
                    .filter(|d| !d.is_empty())
                    .map(|d| d.iter().map(|&v| v as i16 as i32).collect());
                self.text(cpu, (s(1), s(0)), options, clip, &text, dx);
            }
            0x0416 => self.emit(30, &le(&[u(3), u(2), u(1), u(0)])),
            0x0415 => self.emit(29, &le(&[u(3), u(2), u(1), u(0)])),
            0x0220 => self.emit(26, &le(&[u(1), u(0)])),
            0x02FA => self.keep(Object::Tool {
                kind: PEN,
                function: 38,
                body: le(&[w(0) as u32, u(1), u(2), dword(3)]),
                log: None,
                number: None,
            }),
            0x02FC => self.keep(Object::Tool {
                kind: BRUSH,
                function: 39,
                body: le(&[w(0) as u32, dword(1), w(3) as u32]),
                log: None,
                number: None,
            }),
            0x0142 => {
                // CREATEDIBPATTERNBRUSHPT: the usage, and where the DIB's
                // two parts are.
                const START: u32 = 32;
                let dib = bytes(p.get(2..).unwrap_or(&[]));
                let usage = w(1) as u32;
                let object = match info_size(&dib, usage).filter(|&n| n <= dib.len()) {
                    Some(info) => {
                        let (info, bits) = (info as u32, (dib.len() - info) as u32);
                        let mut body = le(&[usage, START, info, START + info, bits]);
                        body.extend(dib);
                        Object::Tool {
                            kind: BRUSH,
                            function: 94,
                            body,
                            log: None,
                            number: None,
                        }
                    }
                    None => Object::Unknown,
                };
                self.keep(object);
            }
            0x02FB => {
                // LOGFONT16 as LOGFONTA, then as the LOGFONTW that starts
                // EXTCREATEFONTINDIRECTW's 320 bytes.
                let mut log: Vec<u8> = (0..5).flat_map(|i| s(i).to_le_bytes()).collect();
                log.extend(bytes(p.get(5..).unwrap_or(&[])));
                log.resize(60, 0);
                log[59] = 0;
                let face: Vec<u8> = log[28..].iter().copied().take_while(|&b| b != 0).collect();
                let page = font::page_of(cpu, 0);
                let mut body = log[..28].to_vec();
                body.extend(bytes(&page.decode(&face)));
                body.resize(320, 0);
                self.keep(Object::Tool {
                    kind: FONT,
                    function: 82,
                    body,
                    log: Some(log),
                    number: None,
                });
            }
            0x00F7 => {
                let entries = bytes(p.get(2..2 + 2 * w(1) as usize).unwrap_or(&[]));
                self.keep(Object::Palette {
                    entries,
                    number: None,
                });
            }
            0x06FF => {
                let rects = region_rects(p);
                self.keep(Object::Region(rects));
            }
            0x01F9 => self.keep(Object::Unknown),
            0x01F0 => {
                // The enhanced object stays until the end.
                if let Some(place) = self.table.get_mut(w(0) as usize) {
                    *place = None;
                }
            }
            0x012D => {
                let Some(i) = object(self, 0) else {
                    return;
                };
                match &self.made[i] {
                    Object::Tool { kind, log, .. } => {
                        let kind = *kind;
                        if let Some(log) = log.clone() {
                            let font = font::new_font(cpu, log);
                            dc::select_object(cpu, &[hdc, font]);
                            self.fonts.push(font);
                        }
                        self.wanted[kind] = Some(i);
                    }
                    Object::Region(rects) => {
                        let rects = rects.clone();
                        self.clip_to(&rects);
                    }
                    _ => {}
                }
            }
            0x0234 => {
                let Some(i) = object(self, 0) else {
                    return;
                };
                let Object::Palette { entries, .. } = &self.made[i] else {
                    return;
                };
                self.palette = entries.clone();
                if let Some(n) = self.number(i) {
                    self.numbers[n as usize - 1].1 = true;
                    self.emit(48, &le(&[n]));
                }
            }
            0x0035 => self.emit(52, &[]),
            0x0228 | 0x012A | 0x012B => {
                let Some(Object::Region(rects)) = object(self, 0).map(|i| self.made[i].clone())
                else {
                    return;
                };
                match function {
                    0x0228 => {
                        let brush = object(self, 1).and_then(|i| self.number(i));
                        if brush.is_some() {
                            self.region(cpu, 71, &rects, brush);
                        }
                    }
                    0x012A => self.region(cpu, 73, &rects, None),
                    _ => {
                        self.use_tools(&[BRUSH]);
                        self.region(cpu, 74, &rects, None);
                    }
                }
            }
            _ => {}
        }
    }

    /// The records after the metafile's own: the palette, the clipping
    /// region and the saved states go, then each object.
    fn finish(&mut self) {
        if !self.palette.is_empty() {
            self.emit(48, &le(&[STOCK | STOCK_OF[PALETTE]]));
        }
        self.emit(75, &le(&[0, 5]));
        if !self.saved.is_empty() {
            self.emit(37, &le(&[STOCK | STOCK_OF[FONT]]));
            self.emit(34, &le(&[(self.saved.len() as u32).wrapping_neg()]));
        }
        for (i, (kind, selected)) in self.numbers.clone().into_iter().enumerate() {
            if selected && kind != PALETTE {
                self.emit(37, &le(&[STOCK | STOCK_OF[kind]]));
            }
            self.emit(40, &le(&[i as u32 + 1]));
        }
        // EOF: the palette, and the record's size again.
        let entries = std::mem::take(&mut self.palette);
        let mut body = le(&[entries.len() as u32 / 4, 16]);
        body.extend(&entries);
        body.extend(le(&[20 + entries.len() as u32]));
        self.emit(14, &body);
        self.palette = entries;
    }
}

/// Where each of the advances `dx` ends.
fn running(dx: &[i32]) -> Vec<i32> {
    dx.iter()
        .scan(0, |sum, &v| {
            *sum += v;
            Some(*sum)
        })
        .collect()
}

fn points(xy: &[u16]) -> Vec<(i32, i32)> {
    xy.as_chunks::<2>()
        .0
        .iter()
        .map(|&[x, y]| (x as i16 as i32, y as i16 as i32))
        .collect()
}

fn dc_position(cpu: &mut Cpu, hdc: u32, at: (i32, i32)) {
    if let Some(d) = gdi(cpu).dc_mut(hdc) {
        d.attrs.pos = at;
    }
}

/// The rectangles of a region record's scans.
pub(super) fn region_rects(p: &[u16]) -> Vec<Rect> {
    let mut rects = Vec::new();
    let s = |i: usize| p.get(i).copied().unwrap_or(0) as i16 as i32;
    let mut at = 11;
    for _ in 0..p.get(5).copied().unwrap_or(0) {
        let Some(&ends) = p.get(at) else {
            break;
        };
        for i in 0..ends as usize / 2 {
            let x = at + 3 + 2 * i;
            rects.push(Rect::new(s(x), s(at + 1), s(x + 1), s(at + 2)));
        }
        at += 4 + ends as usize;
    }
    rects
}

/// The bytes of a DIB's header and colors.
fn info_size(dib: &[u8], usage: u32) -> Option<usize> {
    let word = |at: usize| Some(u16::from_le_bytes([*dib.get(at)?, *dib.get(at + 1)?]) as usize);
    let dword = |at: usize| Some(word(at)? | word(at + 2)? << 16);
    let size = dword(0)?;
    let (bpp, compression, used) = match size {
        12 => (word(10)?, 0, 0),
        _ => (word(14)?, dword(16)?, dword(32)?),
    };
    let entries = match (used, bpp) {
        (0, 1..=8) => 1 << bpp,
        (0, _) if compression == 3 => 3,
        _ => used.min(256),
    };
    let entry = match (usage, size) {
        (1, _) => 2,
        (_, 12) => 3,
        _ => 4,
    };
    Some(size + entries * entry)
}

/// SetWinMetaFileBits(size, bits, hdc, METAFILEPICT): an enhanced
/// metafile of the Windows metafile's records.
pub fn set_win_meta_file_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[size, at, reference, picture] = args else {
        unreachable!()
    };
    if !cpu.bus.guest_probe(at, size as usize, false) {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    let (mut mode, mut extent) = (MM_ANISOTROPIC, (0, 0));
    if picture != 0 {
        mode = cpu.bus.guest_read_32(picture);
        extent = (
            cpu.bus.guest_read_32(picture + 4) as i32,
            cpu.bus.guest_read_32(picture + 8) as i32,
        );
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    if !is_metafile(&data) {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(0);
    }
    // The device: the screen for no DC.
    let hdc = dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    if hdc == 0 {
        return Some(FALSE);
    }
    let device = if reference == 0 { hdc } else { reference };
    let mut cap = |which| {
        dc::get_device_caps(cpu, &[device, which])
            .unwrap_or(0)
            .max(1) as i32
    };
    let (width, height) = (cap(HORZRES), cap(VERTRES));
    let (wide_mm, high_mm) = (cap(HORZSIZE), cap(VERTSIZE));
    // The picture's extent, in hundredths of a millimeter, gives the
    // viewport for the two modes that have one; anything else takes the
    // device's.
    let sized = matches!(mode, MM_ISOTROPIC | MM_ANISOTROPIC) && extent.0 > 0 && extent.1 > 0;
    let pixels = |v: i32, res: i32, mm: i32| {
        ((v as i64 * res as i64 + 50 * mm as i64) / (100 * mm as i64)) as i32
    };
    let view = if sized {
        (
            pixels(extent.0, width, wide_mm),
            pixels(extent.1, height, high_mm),
        )
    } else {
        (width, height)
    };
    let mut c = Converter {
        dc: hdc,
        out: vec![0; HEADER],
        count: 1,
        bounds: None,
        made: Vec::new(),
        table: Vec::new(),
        wanted: [None; 3],
        current: [None; 3],
        saved: Vec::new(),
        numbers: Vec::new(),
        palette: Vec::new(),
        moved: None,
        fonts: Vec::new(),
        pixel: 100.0 * wide_mm as f32 / width as f32,
    };
    // A comment with the metafile itself, for one of any aspect.
    let checksum = (mode == MM_ANISOTROPIC).then(|| {
        let mut body = le(&[
            24 + data.len() as u32,
            0x4349_4447,
            0x8000_0001,
            0x300,
            0,
            0,
            data.len() as u32,
        ]);
        body.extend(&data);
        c.emit(70, &body);
        HEADER + 24
    });
    let view_args = [view.0 as u32, view.1 as u32];
    dc::set_map_mode(cpu, &[hdc, mode]);
    c.emit(17, &le(&[mode]));
    dc::set_viewport_ext_16(cpu, &[hdc, view_args[0], view_args[1], 0]);
    c.emit(11, &le(&view_args));
    dc::set_window_ext_16(cpu, &[hdc, view_args[0], view_args[1], 0]);
    c.emit(9, &le(&view_args));
    for (function, params) in records(&data) {
        c.convert(cpu, function, &params);
        // Each fill of a region holds the region again, so a small
        // metafile could fill the host's memory.
        if c.out.len() > LARGEST {
            break;
        }
    }
    c.finish();
    dc::delete_dc(cpu, &[hdc]);
    for font in std::mem::take(&mut c.fonts) {
        super::delete_object(cpu, &[font]);
    }
    if c.out.len() > LARGEST {
        return Some(0);
    }

    let bounds = bounds_words(c.bounds);
    let hundredths = |v: u32, mm: i32, res: i32| {
        (v as i32 as f64 * 100.0 * mm as f64 / res as f64).round() as i32 as u32
    };
    let frame = if sized {
        [0, 0, extent.0 as u32, extent.1 as u32]
    } else {
        [
            hundredths(bounds[0], wide_mm, width),
            hundredths(bounds[1], high_mm, height),
            hundredths(bounds[2], wide_mm, width),
            hundredths(bounds[3], high_mm, height),
        ]
    };
    let mut header = le(&[1, HEADER as u32]);
    header.extend(le(&bounds));
    header.extend(le(&frame));
    header.extend(le(&[
        0x464D_4520,
        0x1_0000,
        c.out.len() as u32,
        c.count,
        c.numbers.len() as u32 + 1,
        0,
        0,
        c.palette.len() as u32 / 4,
        width as u32,
        height as u32,
        wide_mm as u32,
        high_mm as u32,
    ]));
    c.out[..HEADER].copy_from_slice(&header);
    if let Some(at) = checksum {
        // The comment's checksum makes the doublewords' sum 0.
        let sum = c
            .out
            .as_chunks::<4>()
            .0
            .iter()
            .fold(0u32, |sum, w| sum.wrapping_add(u32::from_le_bytes(*w)));
        c.out[at..at + 4].copy_from_slice(&sum.wrapping_neg().to_le_bytes());
    }
    let kind = Kind::EnhMetaFile {
        data: c.out,
        file: String::new(),
    };
    Some(add(cpu, kind))
}
