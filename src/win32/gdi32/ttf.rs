//! TrueType fonts from files, as AddFontResourceA adds them: a program's
//! own .TTF (or each font of a .TTC). GDI draws them as Windows 98 does
//! without font smoothing: the outlines hinted by the font's own
//! instructions where it has them and its `gasp` table doesn't leave the
//! size out, at the size the logical font asks for, and filled one bit a
//! pixel with the dropout control that the font asks for (`scan`). Each
//! character moves on by its width in the font's `hdmx` table at that
//! size, else by its hinted advance, else by its advance scaled.
//!
//! The metrics are the file's as Windows 98 scales them: usWinAscent and
//! usWinDescent make the cell, the em is the cell less the internal
//! leading, and xAvgCharWidth is tmAveCharWidth.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, Target};
use skrifa::raw::TableProvider;
use skrifa::raw::tables::glyf::{Glyf, Glyph};
use skrifa::raw::tables::loca::Loca;
use skrifa::raw::tables::os2::SelectionFlags;
use skrifa::raw::types::Tag;
use skrifa::string::StringId;
use skrifa::{FontRef, GlyphId, MetadataProvider, instance::LocationRef, instance::Size};

use super::scan;
use super::scan_control::{Dropout, ScanControl};

/// The fonts of a collection read at most.
const MOST_FONTS: u32 = 16;
/// The largest size drawn, in pixels to the em.
pub(super) const MOST_PPEM: i32 = 255;
/// The widest a glyph is drawn, in pixels. The built-in fonts go to
/// 1024 pixels to the em (`truetype::size`), and a width asked for
/// stretches them across to about three times that, as a printer's page
/// asks for.
const MOST_WIDTH: i32 = 4096;

/// A TrueType font of a file: the file's bytes, which a save state
/// keeps, the font's index in them, and what GDI reads of it.
pub struct Ttf {
    pub data: Vec<u8>,
    pub index: u32,
    /// The family's name, which a logical font asks for.
    pub face: String,
    /// The font's full name and its style's ("Bold Italic"), which an
    /// enumeration's ENUMLOGFONT has.
    pub full_name: String,
    pub style: String,
    pub weight: i32,
    /// Whether the font says it is a bold one, which its weight doesn't
    /// tell: Arial Black's Regular weighs 900.
    pub bold: bool,
    pub italic: bool,
    /// The font has a symbol cmap (3,0): its characters are bytes, in
    /// SYMBOL_CHARSET.
    pub symbol: bool,
    /// The family (FF_ROMAN, FF_SWISS...) and VARIABLE_PITCH or
    /// FIXED_PITCH, as a LOGFONT has them.
    pub pitch_family: u8,
    /// ulCodePageRange1: the character sets the font has, as a
    /// FONTSIGNATURE's code page bits (0 when the table has none).
    pub code_pages: u32,
    units_per_em: i32,
    win_ascent: i32,
    win_descent: i32,
    /// The line gap less what usWinAscent and usWinDescent take beyond
    /// the typographic ascent and descent, in font units.
    external: i32,
    average: i32,
    box_width: i32,
    /// The glyphs drawn, by `Size::key` and the code page of the bytes.
    pub(super) drawn: RefCell<HashMap<(SizeKey, u16), Rc<super::font::Glyphs>>>,
    /// The kerning pairs found, by the size across and the code page of
    /// the bytes (`kerning`).
    pub(super) kerned: RefCell<HashMap<(i32, u16), KernPairs>>,
}

/// A kerning pair: the bytes of its two characters, and its amount.
pub type KernPair = (u8, u8, i32);

/// The kerning pairs of a font at a size, shared.
pub type KernPairs = Rc<[KernPair]>;

impl std::fmt::Debug for Ttf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ttf({:?}, font {})", self.face, self.index)
    }
}

/// A size of a font, in pixels: what a glyph's drawing depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SizeKey {
    pub ppem: i32,
    pub x_ppem: i32,
    pub bold: bool,
}

/// A font at a size, as TEXTMETRIC has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub key: SizeKey,
    pub height: i32,
    pub ascent: i32,
    pub internal: i32,
    pub external: i32,
    pub average: i32,
    pub max: i32,
}

/// A glyph drawn: its rows from the cell's top, `stride` words each, the
/// leftmost pixel in bit 0 of a row's first word at `offset` from the
/// pen, and how far it moves on. `clipped` is a glyph wider than
/// `MOST_WIDTH`, which lost its right part.
pub struct Drawn {
    pub rows: Vec<u64>,
    pub stride: usize,
    pub advance: i32,
    pub offset: i32,
    pub clipped: bool,
}

/// A glyph to draw.
#[derive(Clone, Copy)]
enum Pick {
    /// That of a character, or the missing glyph for None.
    Char(Option<u32>),
    /// The font's glyph of this number.
    Index(u16),
}

/// `v` font units at `ppem` pixels to the em, rounded.
fn scale(v: i32, ppem: i32, upem: i32) -> i32 {
    (v * ppem + upem / 2).div_euclid(upem)
}

/// Where the table directory of the font `index` of the collection `data`
/// starts. None if the file isn't a collection.
pub fn collection_font(data: &[u8], index: u32) -> Option<usize> {
    if !data.starts_with(b"ttcf") {
        return None;
    }
    let at = 12 + 4 * index as usize;
    let start = data.get(at..at + 4)?;
    Some(u32::from_be_bytes(start.try_into().ok()?) as usize)
}

/// The bytes of the table `tag` of the font `index` in the file `data`.
pub fn table(data: &[u8], index: u32, tag: [u8; 4]) -> Option<&[u8]> {
    let font = FontRef::from_index(data, index).ok()?;
    let table = font.table_data(Tag::new(&tag))?;
    Some(table.as_bytes())
}

impl Ttf {
    /// The fonts of a TrueType file or collection: none if the bytes are
    /// neither.
    pub fn fonts_of_file(data: &[u8]) -> Vec<Ttf> {
        (0..MOST_FONTS)
            .map_while(|i| FontRef::from_index(data, i).ok().map(|_| i))
            .filter_map(|i| Ttf::parse(data.to_vec(), i))
            .collect()
    }

    /// The first font of the file `data` that `keep` takes. Each font is
    /// parsed, with its own copy of the bytes, only as it is looked at,
    /// so a collection (.ttc) of large fonts isn't copied once a font.
    pub fn first_of_file(data: &[u8], keep: impl Fn(&Ttf) -> bool) -> Option<Ttf> {
        (0..MOST_FONTS)
            .map_while(|i| FontRef::from_index(data, i).ok().map(|_| i))
            .filter_map(|i| Ttf::parse(data.to_vec(), i))
            .find(keep)
    }

    /// The font `index` of the file `data`, or None if it isn't a
    /// TrueType font GDI can draw.
    pub fn parse(data: Vec<u8>, index: u32) -> Option<Ttf> {
        let font = FontRef::from_index(&data, index).ok()?;
        let head = font.head().ok()?;
        let upem = head.units_per_em() as i32;
        if !(16..=16384).contains(&upem) {
            return None;
        }
        // Outlines GDI fills: TrueType's, not CFF's.
        font.glyf().ok()?;
        font.loca(None).ok()?;
        let hhea = font.hhea().ok()?;
        let face = font
            .localized_strings(StringId::FAMILY_NAME)
            .english_or_first()?
            .to_string();
        if face.is_empty() {
            return None;
        }
        let name = |id: StringId| {
            font.localized_strings(id)
                .english_or_first()
                .map(|s| s.to_string())
        };
        let full_name = name(StringId::FULL_NAME).unwrap_or_else(|| face.clone());
        let style = name(StringId::SUBFAMILY_NAME).unwrap_or_else(|| "Regular".to_string());
        let symbol = font.cmap().ok()?.encoding_records().iter().any(|r| {
            r.platform_id() == skrifa::raw::tables::cmap::PlatformId::Windows
                && r.encoding_id() == 0
        });
        let (typo_ascent, typo_descent) = (
            hhea.ascender().to_i16() as i32,
            hhea.descender().to_i16() as i32,
        );
        let line_gap = hhea.line_gap().to_i16() as i32;
        let fixed = font.post().is_ok_and(|p| p.is_fixed_pitch() != 0);
        let os2 = font.os2().ok();
        let (win_ascent, win_descent) = match &os2 {
            Some(o) => (o.us_win_ascent() as i32, o.us_win_descent() as i32),
            None => (typo_ascent, -typo_descent),
        };
        if win_ascent + win_descent <= 0 {
            return None;
        }
        let box_width = head.x_max() as i32 - head.x_min() as i32;
        let family = os2.as_ref().map_or(0, |o| family_of(o.panose_10(), fixed));
        let pitch = if fixed { 1 } else { 2 };
        let average = match &os2 {
            Some(o) if o.x_avg_char_width() > 0 => o.x_avg_char_width() as i32,
            _ => box_width / 2,
        };
        Some(Ttf {
            face,
            full_name,
            style,
            index,
            weight: os2.as_ref().map_or(400, |o| o.us_weight_class() as i32),
            bold: os2
                .as_ref()
                .is_some_and(|o| o.fs_selection().contains(SelectionFlags::BOLD))
                || head.mac_style().bits() & 1 != 0,
            italic: os2
                .as_ref()
                .is_some_and(|o| o.fs_selection().contains(SelectionFlags::ITALIC))
                || head.mac_style().bits() & 2 != 0,
            symbol,
            pitch_family: family | pitch,
            code_pages: os2
                .as_ref()
                .and_then(|o| o.ul_code_page_range_1())
                .unwrap_or(0),
            units_per_em: upem,
            win_ascent,
            win_descent,
            external: (line_gap - ((win_ascent + win_descent) - (typo_ascent - typo_descent)))
                .max(0),
            average,
            box_width,
            drawn: RefCell::new(HashMap::new()),
            kerned: RefCell::new(HashMap::new()),
            data,
        })
    }

    /// The em, the cell's height and the average width in the font's
    /// design units, as NEWTEXTMETRIC's ntmSizeEM, ntmCellHeight and
    /// ntmAvgWidth have them.
    pub fn design_sizes(&self) -> (i32, i32, i32) {
        (
            self.units_per_em,
            self.win_ascent + self.win_descent,
            self.average,
        )
    }

    /// The em in the font's design units.
    pub fn units_per_em(&self) -> i32 {
        self.units_per_em
    }

    /// The height in pixels of the font at `ppem` pixels to the em, and
    /// its ascent.
    fn height_at(&self, ppem: i32) -> (i32, i32) {
        let a = scale(self.win_ascent, ppem, self.units_per_em);
        (a + scale(self.win_descent, ppem, self.units_per_em), a)
    }

    /// The pixel size a cell `height` pixels high gets: the size it
    /// scales to, made smaller while the font is higher than asked and
    /// one larger when that one is exactly as high.
    fn ppem_for_height(&self, height: i32) -> i32 {
        let cell = self.win_ascent + self.win_descent;
        let mut p = ((2 * height * self.units_per_em + cell) / (2 * cell)).max(1);
        while p > 1 && self.height_at(p).0 > height {
            p -= 1;
        }
        if self.height_at(p).0 < height && self.height_at(p + 1).0 == height {
            p += 1;
        }
        p
    }

    /// The font as a logical font `device_height` high (0 its default 12
    /// points, negative its em) and `device_width` wide (0 its own width)
    /// gets it, made bold with `bold`. A width asked for makes the font
    /// that many times its average width wider than its own.
    pub fn metrics(&self, device_height: i32, device_width: i32, bold: bool) -> Metrics {
        let upem = self.units_per_em;
        let ppem = match device_height {
            0 => 16,
            h if h < 0 => h.saturating_neg(),
            h => self.ppem_for_height(h),
        }
        .clamp(1, MOST_PPEM);
        let own = scale(self.average, ppem, upem);
        let (x_ppem, average) = if device_width > 0 && own > 0 {
            let w = device_width.min(1024);
            (stretched(ppem, w, own).clamp(1, MOST_PPEM), w)
        } else {
            (ppem, own)
        };
        let (height, ascent) = self.height_at(ppem);
        Metrics {
            key: SizeKey { ppem, x_ppem, bold },
            height,
            ascent,
            internal: height - ppem,
            external: scale(self.external, ppem, upem),
            average: average + bold as i32,
            max: scale(self.box_width, x_ppem, upem) + bold as i32,
        }
    }

    /// Whether the font has a glyph of the character `c`.
    pub fn has_char(&self, c: u32) -> bool {
        FontRef::from_index(&self.data, self.index)
            .ok()
            .and_then(|f| f.charmap().map(c))
            .is_some()
    }

    /// The glyphs of the 256 characters `chars` gives (a byte's Unicode
    /// character, or its byte in a symbol font; None for one the font
    /// draws with its missing glyph) at the size `m`.
    pub fn draw(&self, m: &Metrics, chars: impl Fn(u8) -> Option<u32>) -> Vec<Drawn> {
        self.draw_chars(m, (0..=255u8).map(chars).collect())
    }

    /// `draw` for a size narrower across than upward, whose glyphs keep
    /// their stems: they are hinted at the size upward and then narrowed,
    /// and a stem that falls between two columns lights the one that it
    /// covers more of. `cells` are the advances that the bytes get, without
    /// a bold font's column. Each glyph is in the middle of its own.
    pub fn draw_condensed(
        &self,
        m: &Metrics,
        chars: impl Fn(u8) -> Option<u32>,
        cells: impl Fn(u8) -> i32,
    ) -> Vec<Drawn> {
        let cells: Vec<i32> = (0..=255u8).map(cells).collect();
        let chars = (0..=255u8).map(|b| Pick::Char(chars(b))).collect();
        self.draw_with(m, chars, Some(&cells))
    }

    /// The glyphs of the characters `chars` (None for one the font draws
    /// with its missing glyph) at the size `m`.
    pub fn draw_chars(&self, m: &Metrics, chars: Vec<Option<u32>>) -> Vec<Drawn> {
        self.draw_with(m, chars.into_iter().map(Pick::Char).collect(), None)
    }

    /// The font's glyph number `index` at the size `m`: None past its last.
    pub fn draw_index(&self, m: &Metrics, index: u16) -> Option<Drawn> {
        let font = FontRef::from_index(&self.data, self.index).ok()?;
        if index >= font.maxp().ok()?.num_glyphs() {
            return None;
        }
        self.draw_with(m, vec![Pick::Index(index)], None).pop()
    }

    /// The numbers of the glyphs of the bytes whose characters `chars`
    /// gives (as for `draw`), 0 for the missing glyph.
    pub fn indices(&self, chars: impl Fn(u8) -> Option<u32>) -> Vec<u16> {
        let charmap = FontRef::from_index(&self.data, self.index)
            .ok()
            .map(|f| f.charmap());
        (0..=255u8)
            .map(|b| {
                let id = charmap.as_ref().and_then(|m| m.map(chars(b)?));
                id.map_or(0, |id| id.to_u32() as u16)
            })
            .collect()
    }

    fn draw_with(
        &self,
        m: &Metrics,
        picks: Vec<Pick>,
        cells: Option<&[i32]>,
    ) -> Vec<Drawn> {
        let condensed = cells.is_some();
        let Ok(font) = FontRef::from_index(&self.data, self.index) else {
            return picks
                .iter()
                .map(|_| Drawn {
                    rows: Vec::new(),
                    stride: 1,
                    advance: 0,
                    offset: 0,
                    clipped: false,
                })
                .collect();
        };
        let SizeKey { ppem, x_ppem, bold } = m.key;
        let size = Size::new(ppem as f32);
        let outlines = font.outline_glyphs();
        let charmap = font.charmap();
        let table = |tag: &[u8; 4]| match font.table_data(Tag::new(tag)) {
            Some(data) => data.as_bytes(),
            None => &[],
        };
        let (fpgm, prep, cvt) = (table(b"fpgm"), table(b"prep"), table(b"cvt "));
        let sizes = (if condensed { ppem } else { x_ppem }, ppem);
        let mut scan = ScanControl::new(fpgm, prep, cvt, self.units_per_em, sizes);
        // Whether the glyphs' instructions move their points at this size:
        // its `gasp` table can leave a small one as it is, and so can `prep`.
        let fitted = outlines.prefer_interpreter()
            && (condensed || grid_fitted(&font, ppem) && !scan.glyphs_off());
        let hinted = |size: Size| {
            let options = HintingOptions {
                engine: Engine::Interpreter,
                target: Target::Mono,
            };
            fitted
                .then(|| HintingInstance::new(&outlines, size, LocationRef::default(), options))
                .and_then(|hinting| hinting.ok())
        };
        let hinting = hinted(size);
        // A stretched font is drawn at its size across, too, hinted or not
        // (`Path::with_columns_of`).
        let across = (x_ppem != ppem && !condensed).then(|| Size::new(x_ppem as f32));
        let wide = across.and_then(hinted);
        let glyphs = Glyphs::of(&font);
        let metrics = font.glyph_metrics(size, LocationRef::default());
        let hdmx = (x_ppem == ppem)
            .then(|| font.hdmx().ok()?.record_for_size(ppem as u8))
            .flatten();
        let stretch = x_ppem as f32 / ppem as f32;
        picks
            .into_iter()
            .enumerate()
            .map(|(i, pick)| {
                let (c, id) = match pick {
                    Pick::Char(c) => (c, c.and_then(|c| charmap.map(c))),
                    Pick::Index(index) => (None, Some(GlyphId::new(index.into()))),
                };
                let id = id.unwrap_or(GlyphId::NOTDEF);
                let mut pen = Path::default();
                let adjusted = outlines.get(id).and_then(|g| {
                    let settings = match &hinting {
                        Some(h) => DrawSettings::hinted(h, false),
                        None => DrawSettings::unhinted(size, LocationRef::default()),
                    };
                    g.draw(settings, &mut pen).ok()
                });
                let (mut adjusted, mut stretch) = (adjusted, stretch);
                if let Some(across) = across
                    && let Some(g) = outlines.get(id)
                {
                    let mut columns = Path::default();
                    let settings = match &wide {
                        Some(h) => DrawSettings::hinted(h, false),
                        None => DrawSettings::unhinted(across, LocationRef::default()),
                    };
                    if let Ok(a) = g.draw(settings, &mut columns)
                        && pen.with_columns_of(&columns)
                    {
                        adjusted = Some(a);
                        stretch = 1.0;
                    }
                }
                let advance = hdmx
                    .as_ref()
                    .and_then(|r| r.widths().get(id.to_u32() as usize).map(|&w| w as i32))
                    .or_else(|| {
                        adjusted
                            .and_then(|a| a.advance_width)
                            .map(|w| (w * stretch).round() as i32)
                    })
                    .unwrap_or_else(|| {
                        (metrics.advance_width(id).unwrap_or(0.0) * stretch).round() as i32
                    });
                let cell = cells.map(|c| c[i]);
                let thin = cell.filter(|_| x_ppem != ppem).map(|width| Cell {
                    width,
                    advance: adjusted
                        .and_then(|a| a.advance_width)
                        .map_or(advance as f32, |w| w * stretch),
                    // "_" and the overline that Shift-JIS has for "~".
                    joins: matches!(c, Some(0x5F | 0xAF | 0x203E)),
                });
                let within = thin.is_some();
                // "_" is lower in the Latin fonts than the cell of the
                // Japanese faces goes: it takes the cell's last row then.
                let mut ascent = m.ascent;
                if cell.is_some() && c == Some(0x5F) {
                    let low = (ascent as f32 - pen.lowest()).ceil() as i32;
                    ascent -= (low - m.height).max(0);
                }
                let (mut rows, stride, mut offset, clipped) = match thin {
                    Some(cell) => pen.fill_condensed(stretch, ascent, m.height, cell),
                    None => {
                        pen.round_joints_up(&glyphs.contours(id));
                        // A glyph that isn't hinted doesn't run its programs.
                        let programs = if fitted {
                            glyphs.programs(id)
                        } else {
                            Vec::new()
                        };
                        let dropout = scan.of_glyph(&programs);
                        pen.fill(stretch, dropout, ascent, m.height)
                    }
                };
                if let Some(cell) = cell
                    && !within
                {
                    offset += (cell - advance).div_euclid(2);
                }
                let advance = cell.unwrap_or(advance);
                if bold {
                    // Each lit pixel lights the one right of it too, the
                    // last column of a word the first of the next.
                    for row in rows.chunks_mut(stride) {
                        let mut carry = 0;
                        for w in row {
                            let next = *w >> 63;
                            *w |= *w << 1 | carry;
                            carry = next;
                        }
                    }
                }
                Drawn {
                    rows,
                    stride,
                    advance: advance + bold as i32,
                    offset,
                    clipped,
                }
            })
            .collect()
    }

    /// `kerning_of`, kept by the size and `page`, the code page whose
    /// characters `chars` gives.
    pub fn kerning(&self, x_ppem: i32, page: u16, chars: impl Fn(u8) -> Option<u32>) -> KernPairs {
        self.kerned
            .borrow_mut()
            .entry((x_ppem, page))
            .or_insert_with(|| self.kerning_of(x_ppem, chars).into())
            .clone()
    }

    /// The kerning pairs of the font's `kern` table, as GetKerningPairsA
    /// gives them for the characters `chars` maps the bytes to (as for
    /// `draw`), in the table's order: the bytes of each pair and its
    /// amount at `x_ppem` pixels to the em across, rounded to the
    /// nearest, halves away from 0. Only the table's horizontal pairs of
    /// format 0 count, which are what Windows reads.
    ///
    /// As on Windows 98 SE (fixtures/probe-get-kerning-pairs), a glyph
    /// that several bytes draw has its pairs once, for the last of them:
    /// Arial draws the space and the no-break space with one glyph, and
    /// Windows gives its 105 pairs in code page 1252, those of that
    /// glyph for A0h alone. Arial's "P." (-264 units) at 128 pixels,
    /// -16.5, is -17: Windows gives -9 for it at 64 logical units of two
    /// pixels.
    fn kerning_of(&self, x_ppem: i32, chars: impl Fn(u8) -> Option<u32>) -> Vec<KernPair> {
        let Ok(font) = FontRef::from_index(&self.data, self.index) else {
            return Vec::new();
        };
        let Some(table) = font.table_data(Tag::new(b"kern")) else {
            return Vec::new();
        };
        let charmap = font.charmap();
        let mut byte_of: HashMap<u16, u8> = HashMap::new();
        for b in 0..=255u8 {
            if let Some(id) = chars(b).and_then(|c| charmap.map(c)) {
                byte_of.insert(id.to_u32() as u16, b);
            }
        }
        kern_pairs(table.as_bytes())
            .into_iter()
            .filter_map(|(left, right, value)| {
                let (l, r) = (*byte_of.get(&left)?, *byte_of.get(&right)?);
                let value = value as i32;
                let amount = value.signum() * scale(value.abs(), x_ppem, self.units_per_em);
                Some((l, r, amount))
            })
            .collect()
    }
}

/// The pairs of glyphs and their amounts in font units of a `kern` table
/// (version 0, Microsoft's): those of its subtables of format 0 whose
/// coverage says horizontal, kerning values (not minimums) and not cross
/// the line. A table cut short gives the pairs before the cut. A pair
/// takes 6 bytes, so the pairs are at most the table's bytes over 6: a
/// broken or crafted table whose subtables overlap, each claiming the
/// rest of the table, could otherwise give billions of them.
fn kern_pairs(t: &[u8]) -> Vec<(u16, u16, i16)> {
    let u16_at = |at: usize| t.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let mut pairs = Vec::new();
    if u16_at(0) != Some(0) {
        return pairs;
    }
    let most = t.len() / 6;
    let tables = u16_at(2).unwrap_or(0);
    let mut at = 4;
    for _ in 0..tables {
        let (Some(length), Some(coverage)) = (u16_at(at + 2), u16_at(at + 4)) else {
            break;
        };
        // Bit 0 horizontal, bit 1 minimum values, bit 2 cross-stream;
        // the high byte is the format.
        if coverage & 0xFF07 == 0x0001 {
            let n = u16_at(at + 6).unwrap_or(0) as usize;
            for i in 0..n {
                if pairs.len() == most {
                    return pairs;
                }
                let p = at + 14 + 6 * i;
                let (Some(l), Some(r), Some(v)) = (u16_at(p), u16_at(p + 2), u16_at(p + 4)) else {
                    break;
                };
                pairs.push((l, r, v as i16));
            }
        }
        if length < 6 {
            break;
        }
        at += length as usize;
    }
    pairs
}

/// The family of a font by its PANOSE digits, as a LOGFONT's
/// lfPitchAndFamily has it: Latin text by its serifs (FF_SWISS without,
/// FF_ROMAN with, FF_MODERN monospaced), script (FF_SCRIPT), decorative
/// (FF_DECORATIVE), else FF_DONTCARE.
fn family_of(panose: &[u8], fixed: bool) -> u8 {
    const FF_ROMAN: u8 = 0x10;
    const FF_SWISS: u8 = 0x20;
    const FF_MODERN: u8 = 0x30;
    const FF_SCRIPT: u8 = 0x40;
    const FF_DECORATIVE: u8 = 0x50;
    match panose.first() {
        Some(2) if fixed || panose.get(3) == Some(&9) => FF_MODERN,
        Some(2) if matches!(panose.get(1), Some(11..=13)) => FF_SWISS,
        Some(2) => FF_ROMAN,
        Some(3) => FF_SCRIPT,
        Some(4) => FF_DECORATIVE,
        _ => 0,
    }
}

/// The pixels to the em across of a font `ppem` pixels to the em, whose own
/// average width is `own` there, with the average width `width` asked for:
/// the scale is a fixed point number with 16 bits for the fraction, and
/// what is left of a pixel is dropped, so that 6 / 5 of 10 pixels are 11
/// (fixtures/probe-truetype-dropout).
pub(super) fn stretched(ppem: i32, width: i32, own: i32) -> i32 {
    let (width, own) = (width as i64, own as i64);
    let factor = (width * 65536 * 2 + own) / (2 * own);
    ((ppem as i64 * factor) >> 16) as i32
}

/// The largest size that Windows 98 leaves unhinted in a font without a
/// `gasp` table (fixtures/probe-truetype-dropout).
const LEFT_ALONE: i32 = 8;

/// Whether a font without smoothing is hinted at `ppem` pixels to the em:
/// unless its `gasp` table says that this size isn't, or it has none and
/// the size is one of the smallest.
fn grid_fitted(font: &FontRef, ppem: i32) -> bool {
    const GRIDFIT: u16 = 1;
    let Ok(gasp) = font.gasp() else {
        return ppem > LEFT_ALONE;
    };
    let ranges = gasp.gasp_ranges();
    let range = ranges.iter().find(|r| ppem <= i32::from(r.range_max_ppem()));
    range.is_none_or(|r| r.range_gasp_behavior().bits() & GRIDFIT != 0)
}

/// The most glyphs that one is put together from, more than skrifa draws.
const MOST_PARTS: usize = 4096;

/// The glyphs of a font as its tables have them.
struct Glyphs<'a> {
    tables: Option<(Loca<'a>, Glyf<'a>)>,
}

impl<'a> Glyphs<'a> {
    fn of(font: &FontRef<'a>) -> Glyphs<'a> {
        let tables = font.loca(None).ok().zip(font.glyf().ok());
        Glyphs { tables }
    }

    /// The glyph `id`. None for an empty one, or in a font whose outlines
    /// aren't TrueType's.
    fn glyph(&self, id: GlyphId) -> Option<Glyph<'a>> {
        let (loca, glyf) = self.tables.as_ref()?;
        loca.get_glyf(id, glyf).ok()?
    }

    /// The programs of the glyph `id`, in the order they run: those of a
    /// composite glyph's parts before its own.
    fn programs(&self, id: GlyphId) -> Vec<&'a [u8]> {
        // Last to first, and turned around at the end: each glyph before
        // its parts, which come in from the last one on.
        let mut programs = Vec::new();
        let mut parts = vec![id];
        for _ in 0..MOST_PARTS {
            let Some(id) = parts.pop() else {
                break;
            };
            match self.glyph(id) {
                Some(Glyph::Simple(g)) => programs.push(g.instructions()),
                Some(Glyph::Composite(g)) => {
                    programs.push(g.instructions().unwrap_or_default());
                    parts.extend(g.components().map(|c| GlyphId::from(c.glyph)));
                }
                None => {}
            }
        }
        programs.reverse();
        programs
    }

    /// Whether each point of the glyph `id` is on its outline, or a control
    /// point, contour by contour in the order skrifa draws them. Only those
    /// before the first broken part.
    fn contours(&self, id: GlyphId) -> Vec<Vec<bool>> {
        let mut contours = Vec::new();
        // The parts still to come, the next one last.
        let mut parts = vec![id];
        for _ in 0..MOST_PARTS {
            let Some(id) = parts.pop() else {
                break;
            };
            match self.glyph(id) {
                Some(Glyph::Simple(g)) => {
                    let on: Vec<bool> = g.points().map(|p| p.on_curve).collect();
                    let mut first = 0;
                    for last in g.end_pts_of_contours() {
                        let end = last.get() as usize + 1;
                        let Some(points) = on.get(first..end) else {
                            return contours;
                        };
                        contours.push(points.to_vec());
                        first = end;
                    }
                }
                Some(Glyph::Composite(g)) => {
                    let of: Vec<GlyphId> = g.components().map(|c| c.glyph.into()).collect();
                    parts.extend(of.into_iter().rev());
                }
                None => {}
            }
        }
        contours
    }
}

/// The segments that skrifa makes of a contour whose points are on the
/// outline or not as `on` says, but for the line that closes it: None for a
/// line, and for a curve whether the point it ends at is one that the font
/// leaves out, halfway between two control points.
fn segments_of(on: &[bool]) -> Vec<Option<bool>> {
    let (Some(&first), Some(&last)) = (on.first(), on.last()) else {
        return Vec::new();
    };
    // It starts at the first point or else at the last one, and between the
    // two where neither is on the outline.
    let rest = match (first, last) {
        (true, _) => &on[1..],
        (false, true) => &on[..on.len() - 1],
        (false, false) => on,
    };
    let (mut segments, mut control) = (Vec::with_capacity(on.len()), false);
    for &on in rest {
        if control {
            segments.push(Some(!on));
        } else if on {
            segments.push(None);
        }
        control = !on;
    }
    if control {
        segments.push(Some(!first && !last));
    }
    segments
}

/// An outline's segments in pixels, y up from the baseline.
#[derive(Default)]
struct Path {
    segments: Vec<Segment>,
    /// Where each contour starts in them. It ends with the line that
    /// closes it.
    contours: Vec<usize>,
    first: (f32, f32),
    last: (f32, f32),
}

enum Segment {
    Line([(f32, f32); 2]),
    Quad([(f32, f32); 3]),
    Cubic([(f32, f32); 4]),
}

impl Segment {
    fn points(&self) -> &[(f32, f32)] {
        match self {
            Segment::Line(p) => p,
            Segment::Quad(p) => p,
            Segment::Cubic(p) => p,
        }
    }

    fn points_mut(&mut self) -> &mut [(f32, f32)] {
        match self {
            Segment::Line(p) => p,
            Segment::Quad(p) => p,
            Segment::Cubic(p) => p,
        }
    }

    /// The segment as straight lines, eight for a curve.
    fn lines(&self) -> Vec<[(f32, f32); 2]> {
        let points = self.points();
        let steps = if points.len() == 2 { 1 } else { 8 };
        // De Casteljau's way to the point `i` steps along.
        let at = |i: i32| {
            let part = i as f32 / steps as f32;
            let mut p = points.to_vec();
            while p.len() > 1 {
                p = (p.windows(2))
                    .map(|w| {
                        let mix = |a: f32, b: f32| a + (b - a) * part;
                        (mix(w[0].0, w[1].0), mix(w[0].1, w[1].1))
                    })
                    .collect();
            }
            p[0]
        };
        (0..steps).map(|i| [at(i), at(i + 1)]).collect()
    }
}

/// Where the line across the pixels at `y` is inside the outline `lines`,
/// each part from left to right, with their points put in place by `place`.
fn spans(
    lines: &[[(f32, f32); 2]],
    y: f32,
    place: impl Fn((f32, f32)) -> (f32, f32),
) -> Vec<(f32, f32)> {
    let mut crossings: Vec<(f32, i32)> = lines
        .iter()
        .filter_map(|&[a, b]| {
            let (a, b) = (place(a), place(b));
            if (a.1 <= y) == (b.1 <= y) {
                return None;
            }
            let x = a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1);
            Some((x, if a.1 <= y { 1 } else { -1 }))
        })
        .collect();
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut parts, mut winding, mut from) = (Vec::new(), 0, 0.0);
    for (x, way) in crossings {
        if winding == 0 {
            from = x;
        }
        winding += way;
        if winding == 0 {
            parts.push((from, x));
        }
    }
    parts
}

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(self.segments.len());
        self.first = (x, y);
        self.last = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.segments.push(Segment::Line([self.last, (x, y)]));
        self.last = (x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.segments
            .push(Segment::Quad([self.last, (cx, cy), (x, y)]));
        self.last = (x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.segments
            .push(Segment::Cubic([self.last, (cx0, cy0), (cx1, cy1), (x, y)]));
        self.last = (x, y);
    }

    fn close(&mut self) {
        // Also where the last point is on the first, which one size of a
        // glyph can have and another not (`Path::with_columns_of`).
        self.segments.push(Segment::Line([self.last, self.first]));
        self.last = self.first;
    }
}

/// Where `Path::fill_condensed` puts a narrowed glyph: a cell `width`
/// columns wide, for a glyph whose own advance is `advance`. One that
/// `joins` the next in a line takes the whole cell.
struct Cell {
    width: i32,
    advance: f32,
    joins: bool,
}

impl Path {
    /// The lowest point of the outline, up from the baseline; 0 for an
    /// empty one.
    fn lowest(&self) -> f32 {
        let points = self.segments.iter().flat_map(|s| s.points());
        points.map(|p| p.1).reduce(f32::min).unwrap_or(0.0)
    }

    /// Take each point's place across from `columns`, the same glyph's
    /// outline at another size: the outline that a size with more pixels to
    /// the em one way than the other gets. Instructions move points across
    /// by the one size and up by the other. False, with nothing changed,
    /// if the outlines don't have the same segments.
    fn with_columns_of(&mut self, columns: &Path) -> bool {
        let same = |(a, b): (&Segment, &Segment)| a.points().len() == b.points().len();
        if self.segments.len() != columns.segments.len()
            || !self.segments.iter().zip(&columns.segments).all(same)
        {
            return false;
        }
        for (s, c) in self.segments.iter_mut().zip(&columns.segments) {
            for (to, from) in s.points_mut().iter_mut().zip(c.points()) {
                to.0 = from.0;
            }
        }
        true
    }

    /// Round up the points that the font leaves out, each halfway between
    /// the control points of two curves: skrifa rounds them towards 0. The
    /// points that the glyph has are in the contours `points`
    /// (`Glyphs::contours`). A contour that isn't as those say, as
    /// instructions can make it, stays as it is.
    fn round_joints_up(&mut self, points: &[Vec<bool>]) {
        if points.len() != self.contours.len() {
            return;
        }
        let ends = self.contours.iter().skip(1).copied();
        let ends = ends.chain([self.segments.len()]);
        for ((&first, end), on) in self.contours.iter().zip(ends).zip(points) {
            let Some((closing, segments)) = self.segments[first..end].split_last_mut() else {
                continue;
            };
            let kinds = segments_of(on);
            let same = |(s, kind): (&Segment, &Option<bool>)| {
                matches!(s, Segment::Quad(_)) == kind.is_some()
            };
            if kinds.len() != segments.len() || !segments.iter().zip(&kinds).all(same) {
                continue;
            }
            for i in (0..kinds.len()).filter(|&i| kinds[i] == Some(true)) {
                let next = (i + 1) % kinds.len();
                let (before, after) = (segments[i].points()[1], segments[next].points()[1]);
                let up = |a: f32, b: f32| ((a + b) * 32.0 + 0.5).floor() / 64.0;
                let joint = (up(before.0, after.0), up(before.1, after.1));
                segments[i].points_mut()[2] = joint;
                segments[next].points_mut()[0] = joint;
                if next == 0 {
                    // The contour starts there.
                    *closing = Segment::Line([joint; 2]);
                }
            }
        }
    }

    /// The outline filled one bit a pixel as Windows 98 fills it (`scan`),
    /// stretched across by `stretch`, in a cell `height` rows high whose
    /// baseline is `ascent` rows down: each row's lit pixels from the
    /// column `offset` (the return's third). A row is the return's second
    /// number of words, with a column to spare right of the glyph for a
    /// bold font's smear. A glyph wider than `MOST_WIDTH` loses its right
    /// part, which the return's fourth tells.
    fn fill(
        &self,
        stretch: f32,
        dropout: Dropout,
        ascent: i32,
        height: i32,
    ) -> (Vec<u64>, usize, i32, bool) {
        // The rasterizer's units, far more of them than a glyph has.
        const MOST: f32 = (1 << 24) as f32;
        let unit = |v: f32| (v * 64.0).round().clamp(-MOST, MOST) as i32;
        let at = |(x, y): (f32, f32)| (unit(x * stretch), unit(y));
        let mut outline = Vec::with_capacity(self.segments.len());
        for s in &self.segments {
            match s {
                Segment::Line([a, b]) => outline.push(scan::Segment::Line(at(*a), at(*b))),
                Segment::Quad([a, b, c]) => {
                    outline.push(scan::Segment::Curve(at(*a), at(*b), at(*c)));
                }
                Segment::Cubic(_) => {
                    let lines = s.lines();
                    let line = |l: &[(f32, f32); 2]| scan::Segment::Line(at(l[0]), at(l[1]));
                    outline.extend(lines.iter().map(line));
                }
            }
        }
        let p = scan::fill(&outline, dropout, ascent, height, MOST_WIDTH);
        (p.rows, p.stride, p.left, p.clipped)
    }

    /// `fill` for a glyph made narrower than its font's (`draw_condensed`),
    /// put in the middle of the cell `cell`, whose last column it leaves
    /// free, unless it joins the next one. Its left and right edges are on
    /// whole columns, where a "0" with one of them between two columns
    /// looked like a "D". A pixel is lit where the outline covers more than
    /// half of it, by a bit, so that a stem half in each of two columns
    /// doesn't light both. A part of it that crosses the middle of a row
    /// without lighting a pixel there lights the one at its middle.
    fn fill_condensed(
        &self,
        stretch: f32,
        ascent: i32,
        height: i32,
        cell: Cell,
    ) -> (Vec<u64>, usize, i32, bool) {
        let height = height.max(0) as usize;
        let all = self.segments.iter().flat_map(|s| s.points());
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for &(x, y) in all {
            let (x, y) = (x * stretch, ascent as f32 - y);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        if self.segments.is_empty() || x1 <= x0 || y1 <= y0 {
            return (vec![0; height], 1, 0, false);
        }
        // Where a point comes across: from its place in the outline.
        let (from, wide) = (x0, x1 - x0);
        let room = (cell.width - 1).max(1) as f32;
        let columns = wide.round().clamp(1.0, room);
        let middle = (cell.width as f32 - cell.advance) / 2.0;
        let edge = (x0 + middle).round().clamp(0.0, room - columns);
        (x0, x1) = if cell.joins {
            (0.0, cell.width.max(1) as f32)
        } else {
            (edge, edge + columns)
        };
        let (edge, columns) = (x0, x1 - x0);
        let across = |x: f32| edge + (x * stretch - from) * columns / wide;
        let (left, top) = (x0.floor(), y0.floor());
        let full = (x1.ceil() - left) as i32;
        let stride = (full.min(MOST_WIDTH) as usize + 1).div_ceil(64);
        let mut rows = vec![0u64; height * stride];
        // The rasterizer keeps its rows in one buffer and sums coverage
        // across it, so a part of a line right of its last column lands
        // in the next row and fills that row where the glyph has a gap.
        // It is as wide as the whole glyph, up to `MOST_WIDTH` columns.
        let width = full.clamp(1, MOST_WIDTH) as usize;
        let depth = ((y1.ceil() - top) as i32).clamp(1, 4 * height.max(1) as i32) as usize;
        // The rasterizer drops the part of a line in its first row that
        // starts left of its first column, and puts it in the row above's
        // last column in the other rows. A point on the glyph's left edge
        // can land there by rounding: the coverage it would have taken
        // off then carries on through every pixel after it, which turned
        // Comic Sans MS Bold's "Y" at 13 pixels to the em inside out in
        // Sorry!'s questions (#2262). A column to the left of the glyph's
        // keeps such a part in the rasterizer, in its own row.
        let at = |(x, y): (f32, f32)| -> Point {
            point(across(x) - left + 1.0, ascent as f32 - y - top)
        };
        let mut r = Rasterizer::new(width + 1, depth);
        for s in &self.segments {
            match s {
                Segment::Line([a, b]) => r.draw_line(at(*a), at(*b)),
                Segment::Quad([a, b, c]) => r.draw_quad(at(*a), at(*b), at(*c)),
                Segment::Cubic([a, b, c, d]) => r.draw_cubic(at(*a), at(*b), at(*c), at(*d)),
            }
        }
        let top = top as i32;
        r.for_each_pixel_2d(|x, y, coverage| {
            let row = top + y as i32;
            if coverage >= 0.56
                && let Some(x) = x.checked_sub(1)
                && x < MOST_WIDTH as u32
                && let Ok(row) = usize::try_from(row)
                && row < height
            {
                let x = x as usize;
                rows[row * stride + x / 64] |= 1 << (x % 64);
            }
        });
        let place = |(x, y): (f32, f32)| (across(x) - left, ascent as f32 - y);
        let lines: Vec<_> = self.segments.iter().flat_map(|s| s.lines()).collect();
        for (y, row) in rows.chunks_mut(stride).enumerate() {
            for (from, to) in spans(&lines, y as f32 + 0.5, place) {
                let lit = |x: i32| row[x as usize / 64] >> (x % 64) & 1 != 0;
                let last = 64 * stride as i32 - 1;
                let (first, end) = (from.floor() as i32, to.floor() as i32);
                if !(first.clamp(0, last)..=end.clamp(0, last)).any(lit) {
                    let x = (((from + to) / 2.0).floor() as i32).clamp(0, last);
                    row[x as usize / 64] |= 1 << (x % 64);
                }
            }
        }
        (rows, stride, left as i32, full > MOST_WIDTH)
    }
}

/// A TrueType font of the family `family`: an em of 1000 units, an
/// ascent of 800 and a descent of 200, a .notdef, a space 250 wide,
/// "A" as a square 500 units a side 600 wide, and in a symbol font
/// (cmap 3,0) the square at F041h instead. Its outlines have no
/// instructions. For the tests, which have no TrueType file of their
/// own (`super::sample_truetype` for those outside the crate).
pub(super) fn sample(family: &str, symbol: bool) -> Vec<u8> {
    // glyf: .notdef and space empty, the square a contour of four
    // on-curve points.
    let mut glyf = Vec::new();
    be16(&mut glyf, 1); // contours
    for v in [100i16, 0, 600, 500] {
        be16(&mut glyf, v as u16);
    }
    be16(&mut glyf, 3); // end of contour 0
    be16(&mut glyf, 0); // instructions
    glyf.extend_from_slice(&[1, 1, 1, 1]); // on curve, long coordinates
    for x in [100i16, 500, 0, -500] {
        be16(&mut glyf, x as u16);
    }
    for y in [0i16, 0, 500, 0] {
        be16(&mut glyf, y as u16);
    }
    // The fourth point is (100, 500): x -500 from (600, 500).
    let square = glyf.len() as u16;
    let mut loca = Vec::new();
    for off in [0u16, 0, 0, square / 2] {
        be16(&mut loca, off);
    }
    let mut hmtx = Vec::new();
    for (adv, lsb) in [(500u16, 0i16), (250, 0), (600, 100)] {
        be16(&mut hmtx, adv);
        be16(&mut hmtx, lsb as u16);
    }
    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0); // checksum adjustment
    be32(&mut head, 0x5F0F_3CF5);
    be16(&mut head, 0);
    be16(&mut head, 1000);
    head.extend_from_slice(&[0; 16]);
    for v in [0i16, -200, 600, 800] {
        be16(&mut head, v as u16);
    }
    be16(&mut head, 0); // macStyle
    be16(&mut head, 8);
    be16(&mut head, 2);
    be16(&mut head, 0); // short loca
    be16(&mut head, 0);
    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    for v in [800i16, -200, 0] {
        be16(&mut hhea, v as u16);
    }
    be16(&mut hhea, 600);
    hhea.extend_from_slice(&[0; 22]);
    be16(&mut hhea, 3);
    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    be16(&mut maxp, 3);
    maxp.extend_from_slice(&[0; 26]);
    // cmap format 4 with one segment for the square and the end one.
    let (first, space) = if symbol {
        (0xF041u16, 0xF020u16)
    } else {
        (0x41, 0x20)
    };
    let mut sub = Vec::new();
    be16(&mut sub, 4);
    be16(&mut sub, 0); // length, set below
    be16(&mut sub, 0);
    be16(&mut sub, 6); // 3 segments
    for v in [4u16, 1, 2] {
        be16(&mut sub, v);
    }
    for v in [space, first, 0xFFFF] {
        be16(&mut sub, v);
    }
    be16(&mut sub, 0);
    for v in [space, first, 0xFFFF] {
        be16(&mut sub, v);
    }
    for v in [1u16.wrapping_sub(space), 2u16.wrapping_sub(first), 1] {
        be16(&mut sub, v);
    }
    for _ in 0..3 {
        be16(&mut sub, 0);
    }
    let len = sub.len() as u16;
    sub[2..4].copy_from_slice(&len.to_be_bytes());
    let mut cmap = Vec::new();
    be16(&mut cmap, 0);
    be16(&mut cmap, 1);
    be16(&mut cmap, 3);
    be16(&mut cmap, if symbol { 0 } else { 1 });
    be32(&mut cmap, 12);
    cmap.extend(sub);
    // name: the family (1) in UTF-16BE for Windows.
    let utf16: Vec<u8> = family
        .encode_utf16()
        .flat_map(|c| c.to_be_bytes())
        .collect();
    let mut name = Vec::new();
    be16(&mut name, 0);
    be16(&mut name, 1);
    be16(&mut name, 18);
    for v in [
        3u16,
        if symbol { 0 } else { 1 },
        0x409,
        1,
        utf16.len() as u16,
        0,
    ] {
        be16(&mut name, v);
    }
    name.extend(utf16);
    let mut os2 = Vec::new();
    be16(&mut os2, 1);
    be16(&mut os2, 500); // xAvgCharWidth
    be16(&mut os2, 400); // weight
    os2.extend_from_slice(&[0; 26]);
    os2.extend_from_slice(&[2, 11, 0, 0, 0, 0, 0, 0, 0, 0]); // PANOSE: sans
    os2.extend_from_slice(&[0; 16]);
    os2.extend_from_slice(b"TEST");
    be16(&mut os2, 0x40); // fsSelection: regular
    os2.extend_from_slice(&[0; 4]);
    for v in [800i16, -200, 0, 800, 200] {
        be16(&mut os2, v as u16);
    }
    be32(&mut os2, 1); // ulCodePageRange1: Latin 1
    be32(&mut os2, 0);
    let mut post = Vec::new();
    be32(&mut post, 0x0003_0000);
    post.extend_from_slice(&[0; 28]);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"OS/2", os2),
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", name),
        (b"post", post),
    ];
    let mut out = Vec::new();
    be32(&mut out, 0x0001_0000);
    be16(&mut out, tables.len() as u16);
    out.extend_from_slice(&[0; 6]);
    let mut at = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in &mut tables {
        out.extend_from_slice(*tag);
        be32(&mut out, 0);
        be32(&mut out, at as u32);
        be32(&mut out, data.len() as u32);
        data.resize(data.len().next_multiple_of(4), 0);
        at += data.len();
        body.extend_from_slice(data);
    }
    out.extend(body);
    out
}

fn be16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_be_bytes());
}

fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The font `sample` makes.
    pub(in super::super) fn ttf(family: &str, symbol: bool) -> Vec<u8> {
        sample(family, symbol)
    }

    /// A thin slanted line, as the digit 2 has in Courier New, lights a
    /// pixel in each row it goes through. In The Tower's fields it had
    /// gaps, since it covers no pixel by half.
    #[test]
    fn a_thin_slanted_line_has_no_gaps() {
        let mut path = Path::default();
        path.move_to(0.0, 0.0);
        path.line_to(7.0, 10.0);
        path.line_to(7.5, 10.0);
        path.line_to(0.5, 0.0);
        path.close();
        let cell = Cell { width: 7, advance: 6.0, joins: false };
        let (thin, stride, ..) = path.fill_condensed(0.8, 10, 10, cell);
        assert_eq!(stride, 1);
        let lit: Vec<u32> = thin.iter().map(|r| r.count_ones()).collect();
        assert_eq!(lit, [1; 10]);
        let (plain, ..) = path.fill(0.8, Dropout::Off, 10, 10);
        assert!(plain.contains(&0));
    }

    /// The characters "!" to "~" of the built-in fonts, as Windows 98 SE
    /// draws them from the same files: its hash of each one's pixels, at the
    /// sizes and widths that the probe's list has hashes for. The few that
    /// differ do by a few pixels. The advances are in the hash of each
    /// size, with accents, whose places differ more often. Fewer that are
    /// the same mean that the rasterizer went further from Windows'.
    #[test]
    fn small_text_is_windows_98s() {
        const LOG: &str =
            include_str!("../../../fixtures/probe-truetype-dropout/results-win98se-86box.txt");
        const FILES: [&str; 12] = [
            "SANS", "SANSB", "SANSI", "SANSZ", "SERF", "SERFB", "SERFI", "SERFZ", "MONO", "MONOB",
            "MONOI", "MONOZ",
        ];
        let hash = |bytes: &[u8]| {
            let one = |h: u32, b: &u8| (h ^ *b as u32).wrapping_mul(16777619);
            let h = bytes.iter().fold(2166136261u32, one);
            (h >> 16 ^ h) as u16
        };
        let mut lines = LOG.lines().peekable();
        let (mut same, mut all) = (0, 0);
        // The lines of a weight or slant that GDI makes itself come after
        // the file's own, for the same sizes.
        let mut seen = std::collections::HashSet::new();
        while let Some(line) = lines.next() {
            let new = seen.insert(line.split(':').next());
            let Some(hashes) = lines.next_if(|l| l.starts_with(' ')) else {
                continue;
            };
            let (name, rest) = line.split_once(".TTF ").unwrap();
            let Some(style) = FILES.iter().position(|f| new && *f == name) else {
                continue;
            };
            let (size, _) = rest.split_once(':').unwrap();
            let (height, width) = size.split_once(" x ").unwrap();
            let font = Ttf::parse(super::super::truetype::outlines(style).to_vec(), 0).unwrap();
            let m = font.metrics(height.parse().unwrap(), width.parse().unwrap(), false);
            let drawn = font.draw(&m, |b| Some(b as u32));
            let mut here = 0;
            for (c, theirs) in (0x21..0x7F).zip(hashes.split_whitespace()) {
                let g = &drawn[c];
                let lit = |x: usize, y: usize| g.rows[y * g.stride + x / 64] >> (x % 64) & 1 != 0;
                let rows = g.rows.len() / g.stride;
                let pixels = (0..rows).flat_map(|y| (0..64 * g.stride).map(move |x| (x, y)));
                let pixels: Vec<_> = pixels.filter(|&(x, y)| lit(x, y)).collect();
                let columns = pixels.iter().map(|p| p.0);
                let (left, right) = (columns.clone().min().unwrap(), columns.max().unwrap());
                let (top, bottom) = (pixels[0].1, pixels[pixels.len() - 1].1);
                let size = [
                    left as i32 + g.offset,
                    top as i32 - m.ascent,
                    (right - left) as i32 + 1,
                    (bottom - top) as i32 + 1,
                ];
                let mut bytes: Vec<u8> =
                    size.iter().flat_map(|v| (*v as i16).to_le_bytes()).collect();
                for y in top..=bottom {
                    let row = bytes.len();
                    bytes.resize(row + (right - left) / 8 + 1, 0);
                    for x in (left..=right).filter(|&x| lit(x, y)) {
                        bytes[row + (x - left) / 8] |= 0x80 >> ((x - left) % 8);
                    }
                }
                here += (hash(&bytes) == u16::from_str_radix(theirs, 16).unwrap()) as i32;
            }
            println!("{name} {size}: {here}");
            same += here;
            all += 94;
        }
        println!("{same} of {all}");
        assert_eq!(all, 12 * 8 * 94);
        assert!(same >= 8900, "{same} of {all} characters");
    }

    /// The points that a font leaves out between two control points are
    /// rounded up, left of the origin and below the baseline too and where
    /// the contour starts, and one that it has halfway between them stays
    /// where it is.
    #[test]
    fn points_left_out_are_rounded_up() {
        let at = |(x, y): (i32, i32)| (x as f32 / 64.0, y as f32 / 64.0);
        let control = [(10, -5), (21, -8), (-3, -14)].map(at);
        // Between the last and the first, the first two and the last two,
        // halves rounded towards 0, as skrifa gives them.
        let joints = [(3, -9), (15, -6), (9, -11)].map(at);
        let drawn = |points: &[bool]| {
            let mut p = Path::default();
            p.move_to(joints[0].0, joints[0].1);
            for (i, c) in control.iter().enumerate() {
                let to = joints[(i + 1) % 3];
                p.quad_to(c.0, c.1, to.0, to.1);
            }
            p.close();
            p.round_joints_up(&[points.to_vec()]);
            let ends = |s: &Segment| (s.points()[0], *s.points().last().unwrap());
            p.segments.iter().map(ends).collect::<Vec<_>>()
        };
        let [start, first, second] = [(4, -9), (16, -6), (9, -11)].map(at);
        let up = [
            (start, first),
            (first, second),
            (second, start),
            (start, start),
        ];
        assert_eq!(drawn(&[false; 3]), up);
        let own = joints[1];
        let kept = [(start, own), (own, second), (second, start), (start, start)];
        assert_eq!(drawn(&[false, true, false, false]), kept);
        // Points of another glyph: nothing moves.
        let [start, first, second] = joints;
        let same = [
            (start, first),
            (first, second),
            (second, start),
            (start, start),
        ];
        assert_eq!(drawn(&[false; 4]), same);
    }

    /// The contours of a composite glyph's points are those that skrifa
    /// draws, in their order, so that the points left out are known in
    /// accented letters too.
    #[test]
    fn a_glyphs_contours_are_as_drawn() {
        let data = super::super::truetype::outlines(0);
        let font = FontRef::from_index(data, 0).unwrap();
        let glyphs = Glyphs::of(&font);
        for c in ['O', '%', '\u{C4}', '\u{E7}', '\u{1EC7}'] {
            let id = font.charmap().map(c).unwrap();
            let mut path = Path::default();
            let settings = DrawSettings::unhinted(Size::new(40.0), LocationRef::default());
            let glyph = font.outline_glyphs().get(id).unwrap();
            glyph.draw(settings, &mut path).unwrap();
            let contours = glyphs.contours(id);
            assert_eq!(contours.len(), path.contours.len(), "{c}");
            // A line closes each of them.
            let kinds = contours.iter().map(|on| segments_of(on));
            let kinds = kinds.flat_map(|k| k.into_iter().chain([None]));
            let curves: Vec<bool> = kinds.map(|k| k.is_some()).collect();
            let quad = |s: &Segment| matches!(s, Segment::Quad(_));
            let drawn: Vec<bool> = path.segments.iter().map(quad).collect();
            assert_eq!(curves, drawn, "{c}");
        }
    }

    /// Liberation Sans's `kern` table gives pairs of the bytes, scaled to
    /// the size and rounded, halves away from 0, and Liberation Mono's
    /// none, as it has no table. A glyph that two bytes draw has its
    /// pairs for the later one. A subtable of another format, or of
    /// minimum values, is left out, and a table whose subtables overlap
    /// gives no more pairs than its bytes hold.
    #[test]
    fn kerning_pairs_come_from_the_kern_table() {
        use super::super::truetype;
        let sans = Ttf::parse(truetype::outlines(0).to_vec(), 0).unwrap();
        let upem = sans.units_per_em;
        let latin = |b: u8| Some(b as u32);
        let amount = |pairs: &[KernPair], l: u8, r: u8| {
            pairs.iter().find(|p| (p.0, p.1) == (l, r)).map(|p| p.2)
        };
        // The bytes as Latin-1 characters, a code page of their own for
        // the cache: 96 of the font's pairs are of those, "AV" -152 units.
        let units = sans.kerning(upem, 1, latin);
        assert_eq!(units.len(), 96);
        assert_eq!(amount(&units, b'A', b'V'), Some(-152));
        assert_eq!(amount(&sans.kerning(16, 1, latin), b'A', b'V'), Some(-1));
        // "P." is -264 units: -16.5 pixels at 128.
        assert_eq!(amount(&sans.kerning(128, 1, latin), b'P', b'.'), Some(-17));
        // With A0h drawn by the space's glyph, as Arial draws it, the
        // space's pairs are A0h's alone.
        let shared = sans.kerning(16, 2, |b| Some(if b == 0xA0 { 0x20 } else { b as u32 }));
        assert_eq!(amount(&shared, 0xA0, b'A'), Some(-1));
        assert!(shared.iter().all(|p| p.0 != b' ' && p.1 != b' '));
        let mono = Ttf::parse(truetype::outlines(8).to_vec(), 0).unwrap();
        assert!(mono.kerning(16, 1, latin).is_empty());
        // A table of two subtables: format 2, then format 0 of minimums.
        let mut t = vec![0, 0, 0, 2];
        t.extend([0, 0, 0, 6, 0x02, 0x01]);
        t.extend([0, 0, 0, 20, 0x00, 0x03, 0, 1, 0, 6, 0, 0, 0, 0]);
        t.extend([0, 36, 0, 57, 0xFF, 0x00]);
        assert!(kern_pairs(&t).is_empty());
        // The same subtable of kerning values counts.
        t[15] = 0x01;
        assert_eq!(kern_pairs(&t), [(36, 57, -256)]);
        // A thousand subtables of their header alone, each claiming
        // 65535 pairs, which are the rest of the table.
        let mut t = vec![0, 0, 0x03, 0xE8];
        for _ in 0..1000 {
            t.extend([0xFF, 0xFF, 0, 6, 0, 1]);
        }
        assert_eq!(kern_pairs(&t).len(), t.len() / 6);
    }

    #[test]
    fn a_ttf_file_gives_its_family_and_metrics() {
        let f = &Ttf::fonts_of_file(&ttf("Test Face", false))[0];
        assert_eq!(f.face, "Test Face");
        assert!(!f.symbol);
        assert_eq!((f.weight, f.italic), (400, false));
        assert_eq!(f.pitch_family, 0x22, "FF_SWISS, variable pitch");
        // 20 pixels to the em: 16 above the baseline, 4 below.
        let m = f.metrics(-20, 0, false);
        assert_eq!((m.height, m.ascent, m.internal), (20, 16, 0));
        assert_eq!(m.average, 10);
        // A cell 30 high is 30 pixels to the em.
        assert_eq!(f.metrics(30, 0, false).key.ppem, 30);
    }

    #[test]
    fn a_glyph_is_its_outline_filled_at_the_size() {
        let f = &Ttf::fonts_of_file(&ttf("Test Face", false))[0];
        let m = f.metrics(-20, 0, false);
        let glyphs = f.draw(&m, |b| Some(b as u32));
        let a = &glyphs[b'A' as usize];
        // 600 units at 20 pixels to the em; the square from x 2 to 12,
        // and from the baseline (row 16) 10 rows up.
        assert_eq!(a.advance, 12);
        assert_eq!(a.offset, 2);
        let lit: Vec<usize> = (0..20).filter(|&r| a.rows[r] != 0).collect();
        assert_eq!(lit, (6..16).collect::<Vec<_>>());
        assert!(a.rows[6..16].iter().all(|&r| r == (1 << 10) - 1));
        assert_eq!(glyphs[b' ' as usize].advance, 5);
        assert!(glyphs[b' ' as usize].rows.iter().all(|&r| r == 0));
    }

    #[test]
    fn a_symbol_font_maps_bytes_to_its_private_use_characters() {
        let f = &Ttf::fonts_of_file(&ttf("Test Symbols", true))[0];
        assert!(f.symbol);
        let m = f.metrics(-20, 0, false);
        let glyphs = f.draw(&m, |b| Some(b as u32));
        assert!(glyphs[b'A' as usize].rows.iter().any(|&r| r != 0));
    }

    #[test]
    fn bytes_that_arent_ttf_give_no_fonts() {
        assert!(Ttf::fonts_of_file(b"not a font at all").is_empty());
        assert!(Ttf::fonts_of_file(&[]).is_empty());
    }

    #[test]
    fn a_line_on_the_left_edge_of_the_first_row_is_kept() {
        // Comic Sans MS Bold's "Y" at 13 pixels to the em as its hinting
        // leaves it. The curve on its left edge from (0, 9.16) to
        // (0.34, 9.77) lies in the glyph's first row, and the rasterizer
        // worked a part of it out a hair left of 0, dropped it, and drew
        // the arms inside out (#2262). FreeType draws this outline as the
        // rows below.
        let q = [
            (7.640625, 8.203125),
            (7.328125, 7.53125),
            (6.375, 5.34375),
            (5.59375, 3.5),
            (5.03125, 2.46875),
            (4.0625, 0.65625),
            (4.0, 0.546875),
            (3.578125, 0.0),
            (3.03125, 0.0),
            (2.625, 0.0),
            (2.328125, 0.21875),
            (2.0, 0.484375),
            (2.0, 0.84375),
            (2.0, 1.15625),
            (3.28125, 3.4375),
            (2.828125, 4.140625),
            (1.984375, 5.5625),
            (1.34375, 6.59375),
            (0.125, 8.703125),
            (0.0, 8.921875),
            (0.0, 9.15625),
            (0.0, 9.515625),
            (0.34375, 9.765625),
            (0.65625, 10.0),
            (1.09375, 10.0),
            (1.59375, 10.0),
            (2.0, 9.578125),
        ];
        let r = [
            (2.359375, 8.828125),
            (2.40625, 8.75),
            (3.203125, 6.984375),
            (3.71875, 5.859375),
            (4.109375, 5.203125),
            (4.578125, 6.171875),
            (5.453125, 8.125),
            (5.640625, 8.546875),
            (6.0, 9.4375),
            (6.28125, 10.0),
            (6.953125, 10.0),
            (7.359375, 10.0),
            (7.65625, 9.78125),
            (8.0, 9.53125),
            (8.0, 9.15625),
            (8.0, 8.9375),
            (7.640625, 8.203125),
        ];
        let mut p = Path::default();
        p.move_to(q[0].0, q[0].1);
        for c in q[1..].chunks(2) {
            p.quad_to(c[0].0, c[0].1, c[1].0, c[1].1);
        }
        p.line_to(r[0].0, r[0].1);
        for c in r[1..].chunks(2) {
            p.quad_to(c[0].0, c[0].1, c[1].0, c[1].1);
        }
        p.close();
        let (rows, stride, offset, _) = p.fill(1.0, Dropout::Off, 14, 18);
        assert_eq!(stride, 1);
        let drawn: Vec<String> = rows[4..14]
            .iter()
            .map(|r| {
                (0..8)
                    .map(|i| if r >> i & 1 != 0 { '#' } else { '.' })
                    .collect()
            })
            .collect();
        let freetype = [
            "##....##", "###...##", ".##..##.", ".##..##.", "..####..", "...###..", "...###..",
            "...##...", "..###...", "..##....",
        ];
        assert_eq!(offset, 0);
        assert_eq!(drawn, freetype);
        assert!(rows[..4].iter().chain(&rows[14..]).all(|&r| r == 0));
    }

    #[test]
    fn a_glyph_wider_than_a_word_keeps_its_right_part() {
        // Two bars 10 pixels wide, 70 apart: the right one is past a
        // word's 64 columns, so a row takes two words, and the right bar
        // is drawn in the second at columns 70 to 79. A row of one word
        // lost it, as Earthworm Jim 3D's text at 192 pixels to the em lost
        // the right part of each letter.
        let mut p = Path::default();
        for x in [0.0, 70.0] {
            p.move_to(x, 0.0);
            p.line_to(x + 10.0, 0.0);
            p.line_to(x + 10.0, 10.0);
            p.line_to(x, 10.0);
            p.close();
        }
        let (rows, stride, offset, clipped) = p.fill(1.0, Dropout::Off, 12, 14);
        assert_eq!((stride, offset, clipped), (2, 0, false));
        let row = |r: usize| &rows[r * stride..][..stride];
        assert!((0..2).chain(12..14).all(|r| row(r) == [0, 0]));
        assert!((2..12).all(|r| row(r) == [0x3FF, 0x3FF << 6]), "{rows:x?}");
    }

    /// The built-in fonts are drawn up to 1024 pixels to the em, and
    /// wider across: a bar 1500 pixels wide, as a glyph that size is,
    /// is lit along all its rows, and none of it lands in the rows
    /// below.
    #[test]
    fn a_glyph_wider_than_1020_columns_keeps_its_rows() {
        let mut p = Path::default();
        p.move_to(0.0, 0.0);
        p.line_to(1500.0, 0.0);
        p.line_to(1500.0, 10.0);
        p.line_to(0.0, 10.0);
        p.close();
        let (rows, stride, offset, clipped) = p.fill(1.0, Dropout::Off, 12, 14);
        assert_eq!((offset, clipped), (0, false));
        let lit: Vec<u32> = rows
            .chunks(stride)
            .map(|row| row.iter().map(|w| w.count_ones()).sum())
            .collect();
        let bar: Vec<u32> = (0..14)
            .map(|r| if (2..12).contains(&r) { 1500 } else { 0 })
            .collect();
        assert_eq!(lit, bar);
    }
}
