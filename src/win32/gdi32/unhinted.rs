//! The Liberation fonts without their hinting, as the files of Arial,
//! Times New Roman and Courier New that C:\WINDOWS\FONTS shows when
//! `windows_fonts` finds no file of Windows' (`outlines::font_files`).
//!
//! A program that draws its text with its own TrueType rasterizer reads
//! these files itself, as Civilization: Call to Power does with the
//! FreeType 1 it is built with (#3552). FreeType 1 refuses glyphs whose
//! instructions Liberation's hinting has but a 1990s interpreter
//! doesn't take: E with dieresis stops with "invalid displacement", and
//! the game, which measures all of its font's first 256 characters
//! before it draws any, draws none. Without instructions every glyph
//! loads, and is drawn from its outline as it is, smoothed.
//!
//! The fonts drop the tables of their hinting (fpgm, prep, cvt) and the
//! instructions of each glyph, with nothing else of the outlines
//! changed. They are a modified version of fonts under the SIL Open Font
//! License, which reserves the names Liberation, Arimo, Tinos and
//! Cousine to the original fonts: their names say "Rust DOS" where the
//! originals' say "Liberation". The copyright, trademark and license
//! names stay as they are.

use std::sync::OnceLock;

use super::truetype;

/// The tables of the hinting, which the fonts drop.
const HINTING: [&[u8; 4]; 3] = [b"fpgm", b"prep", b"cvt "];

/// The name IDs that keep their text: the copyright notice, the
/// trademark, and the license's description and address.
const KEPT_NAMES: [u16; 4] = [0, 7, 13, 14];

/// The Liberation font of the style `style` (`truetype::style`'s order)
/// without its hinting, made the first time it is asked for. The
/// bundled font as it is, should it not be made, which a unit test rules
/// out.
pub fn liberation(style: usize) -> &'static [u8] {
    static FONTS: [OnceLock<Vec<u8>>; 12] = [const { OnceLock::new() }; 12];
    let original = truetype::outlines(style);
    FONTS[style].get_or_init(|| unhinted(original).unwrap_or_else(|| original.to_vec()))
}

/// The TrueType font `font` without its hinting, renamed. None for a
/// font this doesn't read: one of a collection, or with a table cut
/// short.
pub fn unhinted(font: &[u8]) -> Option<Vec<u8>> {
    let tables = tables(font)?;
    let get = |tag: &[u8; 4]| tables.iter().find(|(t, _)| t == tag).map(|&(_, d)| d);
    let head = get(b"head")?;
    let maxp = get(b"maxp")?;
    let glyphs = usize::from(u16_at(maxp, 4)?);
    let long = u16_at(head, 50)? != 0;
    let (glyf, loca) = glyf_without_instructions(get(b"glyf")?, get(b"loca")?, glyphs, long)?;
    let mut head = head.to_vec();
    // The new loca's offsets are 32-bit; the checksum is set at the end.
    head.get_mut(50..52)?.copy_from_slice(&1u16.to_be_bytes());
    head.get_mut(8..12)?.copy_from_slice(&[0; 4]);
    let mut maxp = maxp.to_vec();
    if maxp.len() >= 28 {
        // maxSizeOfInstructions.
        maxp[26..28].copy_from_slice(&0u16.to_be_bytes());
    }
    let name = renamed(get(b"name")?)?;
    let mut out: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for &(tag, data) in &tables {
        if HINTING.contains(&&tag) {
            continue;
        }
        let data = match &tag {
            b"head" => head.clone(),
            b"maxp" => maxp.clone(),
            b"glyf" => glyf.clone(),
            b"loca" => loca.clone(),
            b"name" => name.clone(),
            _ => data.to_vec(),
        };
        out.push((tag, data));
    }
    Some(sfnt(u32_at(font, 0)?, out))
}

/// The tables of the font `font`, by their tags, in the directory's
/// order.
fn tables(font: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let version = u32_at(font, 0)?;
    if version != 0x0001_0000 && version != u32::from_be_bytes(*b"true") {
        return None;
    }
    let count = usize::from(u16_at(font, 4)?);
    (0..count)
        .map(|i| {
            let record = font.get(12 + 16 * i..28 + 16 * i)?;
            let tag: [u8; 4] = record[..4].try_into().ok()?;
            let offset = u32_at(record, 8)? as usize;
            let length = u32_at(record, 12)? as usize;
            Some((tag, font.get(offset..offset.checked_add(length)?)?))
        })
        .collect()
}

/// The glyphs of `glyf`, which `loca` finds (32-bit offsets if `long`),
/// without their instructions, and the loca of the new glyf, with 32-bit
/// offsets. A simple glyph keeps its outline with an empty program; a
/// composite glyph keeps its components, none of them saying that
/// instructions follow them.
fn glyf_without_instructions(
    glyf: &[u8],
    loca: &[u8],
    glyphs: usize,
    long: bool,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let offset = |i: usize| -> Option<usize> {
        if long {
            Some(u32_at(loca, 4 * i)? as usize)
        } else {
            Some(usize::from(u16_at(loca, 2 * i)?) * 2)
        }
    };
    let mut new_glyf = Vec::with_capacity(glyf.len());
    let mut new_loca = Vec::with_capacity(4 * (glyphs + 1));
    for i in 0..glyphs {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let (start, end) = (offset(i)?, offset(i + 1)?);
        let glyph = glyf.get(start..end.max(start))?;
        if glyph.is_empty() {
            continue;
        }
        let contours = i16::from_be_bytes(glyph.get(..2)?.try_into().ok()?);
        if contours >= 0 {
            let ends = 10 + 2 * contours as usize;
            let length = usize::from(u16_at(glyph, ends)?);
            let rest = glyph.get(ends + 2 + length..)?;
            new_glyf.extend_from_slice(&glyph[..ends]);
            new_glyf.extend_from_slice(&[0, 0]);
            new_glyf.extend_from_slice(rest);
        } else {
            let mut at = 10;
            new_glyf.extend_from_slice(&glyph[..10]);
            loop {
                let flags = u16_at(glyph, at)?;
                let args = if flags & 0x0001 != 0 { 4 } else { 2 };
                let scale = if flags & 0x0008 != 0 {
                    2
                } else if flags & 0x0040 != 0 {
                    4
                } else if flags & 0x0080 != 0 {
                    8
                } else {
                    0
                };
                let size = 4 + args + scale;
                let component = glyph.get(at..at + size)?;
                // WE_HAVE_INSTRUCTIONS off.
                new_glyf.extend_from_slice(&(flags & !0x0100).to_be_bytes());
                new_glyf.extend_from_slice(&component[2..]);
                at += size;
                if flags & 0x0020 == 0 {
                    break;
                }
            }
        }
        while new_glyf.len() % 4 != 0 {
            new_glyf.push(0);
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    Some((new_glyf, new_loca))
}

/// The name table `name` with "Rust DOS" for "Liberation" in every name
/// but those of `KEPT_NAMES`. Each name keeps its platform's encoding:
/// UTF-16BE, or the Macintosh's bytes, in which the names are ASCII.
fn renamed(name: &[u8]) -> Option<Vec<u8>> {
    let count = usize::from(u16_at(name, 2)?);
    let storage = usize::from(u16_at(name, 4)?);
    let mut records = Vec::with_capacity(count * 12);
    let mut strings: Vec<u8> = Vec::new();
    for i in 0..count {
        let record = name.get(6 + 12 * i..18 + 12 * i)?;
        let platform = u16_at(record, 0)?;
        let id = u16_at(record, 6)?;
        let length = usize::from(u16_at(record, 8)?);
        let offset = storage + usize::from(u16_at(record, 10)?);
        let text = name.get(offset..offset + length)?;
        let text = if KEPT_NAMES.contains(&id) {
            text.to_vec()
        } else if platform == 1 {
            rename_bytes(text)
        } else {
            let units: Vec<u16> = text
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_be_bytes(c))
                .collect();
            let renamed = rename(&String::from_utf16_lossy(&units));
            renamed.encode_utf16().flat_map(u16::to_be_bytes).collect()
        };
        records.extend_from_slice(&record[..8]);
        records.extend_from_slice(&u16::try_from(text.len()).ok()?.to_be_bytes());
        records.extend_from_slice(&u16::try_from(strings.len()).ok()?.to_be_bytes());
        strings.extend_from_slice(&text);
    }
    let mut out = Vec::with_capacity(6 + records.len() + strings.len());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&u16::try_from(count).ok()?.to_be_bytes());
    out.extend_from_slice(&u16::try_from(6 + records.len()).ok()?.to_be_bytes());
    out.extend_from_slice(&records);
    out.extend_from_slice(&strings);
    Some(out)
}

/// A name with the reserved name in it replaced: "Liberation Sans" is
/// "Rust DOS Sans", and the PostScript name "LiberationSans-Bold" is
/// "RustDOSSans-Bold".
fn rename(text: &str) -> String {
    text.replace("Liberation ", "Rust DOS ")
        .replace("Liberation", "RustDOS")
}

/// `rename` for a name in the Macintosh's encoding, byte by byte: the
/// bytes around the name stay as they are.
fn rename_bytes(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if let Some(after) = rest.strip_prefix(b"Liberation ".as_slice()) {
            out.extend_from_slice(b"Rust DOS ");
            at = text.len() - after.len();
        } else if let Some(after) = rest.strip_prefix(b"Liberation".as_slice()) {
            out.extend_from_slice(b"RustDOS");
            at = text.len() - after.len();
        } else {
            out.push(text[at]);
            at += 1;
        }
    }
    out
}

/// A font file of the tables `tables`, with its version `version`: the
/// directory sorted by tag, each table at a multiple of 4, the
/// checksums, and head's checkSumAdjustment.
fn sfnt(version: u32, mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len() as u16;
    let power = if count == 0 {
        0
    } else {
        15 - count.leading_zeros() as u16
    };
    let range = (1u16 << power) * 16;
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    for v in [count, range, power, count * 16 - range] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    let mut head_at = None;
    for (tag, data) in &tables {
        if tag == b"head" {
            head_at = Some(out.len());
        }
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(at) = head_at {
        let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[at + 8..at + 12].copy_from_slice(&adjustment.to_be_bytes());
    }
    out
}

/// The sum of `data`'s big-endian 32-bit words, the last padded with
/// zeros.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::super::ttf::Ttf;
    use super::*;
    use skrifa::outline::{DrawSettings, OutlinePen};
    use skrifa::raw::tables::glyf::Glyph;
    use skrifa::raw::{TableProvider, types::Tag};
    use skrifa::{FontRef, MetadataProvider, instance::LocationRef, instance::Size};

    /// A pen that keeps each command of an outline as text.
    #[derive(Default)]
    struct Commands(Vec<String>);

    impl OutlinePen for Commands {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.push(format!("M{x},{y}"));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.push(format!("L{x},{y}"));
        }
        fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
            self.0.push(format!("Q{cx},{cy},{x},{y}"));
        }
        fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
            self.0.push(format!("C{a},{b},{c},{d},{x},{y}"));
        }
        fn close(&mut self) {
            self.0.push("Z".to_string());
        }
    }

    /// The outline of each glyph of `font` unscaled and unhinted.
    fn outlines(font: &FontRef) -> Vec<Vec<String>> {
        let glyphs = font.outline_glyphs();
        (0..font.maxp().unwrap().num_glyphs())
            .map(|i| {
                let mut pen = Commands::default();
                if let Some(g) = glyphs.get(i.into()) {
                    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
                    g.draw(settings, &mut pen).unwrap();
                }
                pen.0
            })
            .collect()
    }

    /// Each style's font has no hinting tables and no glyph with
    /// instructions, and every glyph has the outline and the width it has
    /// in the bundled font. GDI reads it as a font of its style.
    #[test]
    fn the_fonts_keep_their_outlines_without_hinting() {
        for style in 0..12 {
            let data = liberation(style);
            assert_ne!(data, truetype::outlines(style), "{style}");
            let font = FontRef::new(data).unwrap();
            let original = FontRef::new(truetype::outlines(style)).unwrap();
            for tag in HINTING {
                assert!(font.table_data(Tag::new(tag)).is_none(), "{style}");
            }
            assert_eq!(font.maxp().unwrap().max_size_of_instructions(), Some(0));
            let glyf = font.glyf().unwrap();
            let loca = font.loca(None).unwrap();
            for i in 0..font.maxp().unwrap().num_glyphs() {
                let instructions = match loca.get_glyf(i.into(), &glyf).unwrap() {
                    Some(Glyph::Simple(g)) => g.instructions().len(),
                    Some(Glyph::Composite(g)) => g.instructions().map_or(0, <[u8]>::len),
                    None => 0,
                };
                assert_eq!(instructions, 0, "{style} {i}");
            }
            assert_eq!(outlines(&font), outlines(&original), "{style}");
            let widths = |f: &FontRef| -> Vec<(u16, i16)> {
                let hmtx = f.hmtx().unwrap();
                hmtx.h_metrics()
                    .iter()
                    .map(|m| (m.advance(), m.side_bearing()))
                    .collect()
            };
            assert_eq!(widths(&font), widths(&original), "{style}");
            let ttf = Ttf::parse(data.to_vec(), 0).unwrap();
            assert_eq!(ttf.weight >= 600, style & 1 != 0, "{style}");
            assert_eq!(ttf.italic, style & 2 != 0, "{style}");
        }
    }

    /// Only the copyright, trademark and license names still say
    /// Liberation; the others say Rust DOS where the originals say it.
    #[test]
    fn the_reserved_name_is_left_to_the_original_fonts() {
        for style in 0..12 {
            let font = FontRef::new(liberation(style)).unwrap();
            let name = font.name().unwrap();
            let mut renamed = 0;
            for record in name.name_record() {
                let text = record.string(name.string_data()).unwrap().to_string();
                let id = record.name_id().to_u16();
                if !KEPT_NAMES.contains(&id) {
                    assert!(!text.contains("Liberation"), "{style} {id} {text}");
                    renamed += usize::from(text.contains("Rust DOS") || text.contains("RustDOS"));
                }
            }
            assert!(renamed > 0, "{style}");
            let copyright = font.localized_strings(skrifa::string::StringId::COPYRIGHT_NOTICE);
            assert!(copyright.english_or_first().is_some(), "{style}");
        }
    }

    /// The checksums of the tables and of the whole file are right.
    #[test]
    fn the_file_checksums_are_right() {
        let data = liberation(0);
        let tables = tables(data).unwrap();
        let count = usize::from(u16_at(data, 4).unwrap());
        for i in 0..count {
            let record = &data[12 + 16 * i..28 + 16 * i];
            let (tag, table) = tables[i];
            let mut table = table.to_vec();
            if &tag == b"head" {
                table[8..12].copy_from_slice(&[0; 4]);
            }
            assert_eq!(u32_at(record, 4).unwrap(), checksum(&table));
        }
        assert_eq!(checksum(data), 0xB1B0_AFBA);
    }

    /// A file that isn't a font, or is cut short, gives None.
    #[test]
    fn a_broken_file_gives_none() {
        assert!(unhinted(b"not a font").is_none());
        let whole = truetype::outlines(0);
        for cut in [12, 100, whole.len() / 2] {
            assert!(unhinted(&whole[..cut]).is_none(), "{cut}");
        }
    }
}
