//! The text of an RTF document, as Rich Edit 1.0 takes it in through
//! EM_STREAMIN with SF_RTF: what it would show, the character formats of
//! its parts, and the colour most of it is written in. The formats of
//! paragraphs are dropped. Paragraphs and line breaks end with CR LF, as
//! the lines of a multi-line edit control do.
//!
//! The reader follows the RTF 1.5 specification: groups in braces,
//! control words (a backslash, letters, an optional number and one
//! optional space) and control symbols (a backslash and one other
//! character). Destinations that hold no text to show are skipped with
//! their groups: the font, colour and style tables, the document's
//! information, pictures, objects, headers and footers, a field's
//! instructions, and every group that starts with `\*`. The colour
//! table's entries are read as it is skipped, for `\cf`, and the font
//! table's for `\f`.

use std::collections::HashMap;

use crate::win32::nls::CodePage;
use crate::win32::user32::controls::edit::rich::{
    CFE_BOLD, CFE_ITALIC, CFE_STRIKEOUT, CFE_UNDERLINE,
};

/// The destinations whose groups hold no text to show.
const SKIPPED: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "fldinst",
    "listtable",
    "listoverridetable",
    "revtbl",
    "rsidtbl",
    "xmlnstbl",
    "themedata",
    "colorschememapping",
    "datastore",
    "latentstyles",
    "generator",
    "filetbl",
    "pgdsctbl",
];

/// A group's state: whether its text is skipped, how many characters
/// stand in for each `\u` character (`\uc`), the format of its
/// characters, and whether it is the colour table or in the font table.
#[derive(Clone, Copy)]
struct Group {
    skip: bool,
    uc: usize,
    chars: Chars,
    colors: bool,
    fonts: bool,
}

/// The font of a document's characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    /// No control word has chosen one yet.
    Unset,
    /// The document's default font (`\plain`).
    Default,
    /// A number of the font table (`\f`).
    Number(i64),
}

/// A character format as the control words set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chars {
    pub face: Face,
    /// `\fs`, the size in half points: 24 at first and after `\plain`.
    pub size: i32,
    /// `\b`, `\i`, `\ul` and `\strike`, as CHARFORMAT's effects.
    pub effects: u32,
    /// The colour table's entry (`\cf`), 0 for the automatic colour.
    pub cf: usize,
    /// `\up`, or `\dn` below 0, in half points.
    pub offset: i32,
}

const PLAIN: Chars = Chars {
    face: Face::Default,
    size: 24,
    effects: 0,
    cf: 0,
    offset: 0,
};

/// An entry of the font table.
#[derive(Clone, Debug, Default)]
pub struct Font {
    pub number: i64,
    pub name: Vec<u8>,
    /// `\fcharset`, or 1 (DEFAULT_CHARSET) without it.
    pub charset: u32,
    /// LOGFONT's pitch and family, from `\fprq` and the family's word.
    pub pitch: u32,
}

/// What an RTF document shows.
pub struct Document {
    /// Each character's byte, with CR LF for each paragraph and line
    /// break.
    pub text: Vec<u8>,
    /// How many bytes of the text have which format, in order.
    pub parts: Vec<(usize, Chars)>,
    pub fonts: Vec<Font>,
    /// The default font's number (`\deff`).
    pub default_font: i64,
    /// The colour table: None for an entry with no colour.
    pub colors: Vec<Option<u32>>,
    /// The colour (a COLORREF) that most of the characters other than
    /// line ends are written in, or None for the automatic colour, the
    /// window text's.
    pub color: Option<u32>,
}

impl Document {
    /// The font table's entry for `face`, the default font's where the
    /// table hasn't its number.
    pub fn font(&self, face: Face) -> Option<&Font> {
        let numbered = |n: i64| self.fonts.iter().find(|f| f.number == n);
        match face {
            Face::Number(n) => numbered(n).or_else(|| numbered(self.default_font)),
            _ => numbered(self.default_font),
        }
    }

    /// The colour of the table's entry `cf`.
    pub fn color_of(&self, cf: usize) -> Option<u32> {
        self.colors.get(cf).copied().flatten()
    }
}

/// The text of `rtf`, in the ANSI code page `page`, as `read` gives it.
#[cfg(test)]
pub fn text(rtf: &[u8], page: CodePage) -> Vec<u8> {
    read(rtf, page).text
}

/// What `rtf` shows, in the ANSI code page `page`. A `\u` character the
/// code page lacks shows as its stand-ins, which are the writer's ANSI
/// text for it.
pub fn read(rtf: &[u8], page: CodePage) -> Document {
    // The byte of the character `c`, or `alt` if the code page lacks it.
    let ansi = |c: u16, alt: u8| page.byte(c).unwrap_or(alt);
    let mut out = Vec::new();
    // The colour table's entries, None for one with no colour (the
    // automatic colour), and the entry being read.
    let mut table: Vec<Option<u32>> = Vec::new();
    let mut rgb: Option<[u8; 3]> = None;
    // How many characters each entry of the table colours.
    let mut counts: HashMap<usize, usize> = HashMap::new();
    let mut parts: Vec<(usize, Chars)> = Vec::new();
    // The font table's entries, the one being read, and the default's
    // number.
    let mut fonts: Vec<Font> = Vec::new();
    let mut entry = Font::default();
    let mut default_font = 0;
    let mut stack: Vec<Group> = Vec::new();
    let mut group = Group {
        skip: false,
        uc: 1,
        chars: Chars {
            face: Face::Unset,
            ..PLAIN
        },
        colors: false,
        fonts: false,
    };
    // Characters still to skip after a `\u` character.
    let mut pending = 0usize;
    // Whether the group just opened, so that `\*` or a destination's
    // word comes first in it.
    let mut first = false;
    let mut i = 0;
    let mut put = |out: &mut Vec<u8>, group: &Group, pending: &mut usize, byte: u8| {
        if *pending > 0 {
            *pending -= 1;
        } else if !group.skip {
            out.push(byte);
            match parts.last_mut() {
                Some((n, chars)) if *chars == group.chars => *n += 1,
                _ => parts.push((1, group.chars)),
            }
            if !matches!(byte, b'\r' | b'\n') {
                *counts.entry(group.chars.cf).or_default() += 1;
            }
        }
    };
    while i < rtf.len() {
        let c = rtf[i];
        i += 1;
        match c {
            b'{' => {
                stack.push(group);
                first = true;
                pending = 0;
                continue;
            }
            b'}' => {
                group = stack.pop().unwrap_or(group);
                pending = 0;
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&next) = rtf.get(i) else { break };
                if next.is_ascii_alphabetic() {
                    let start = i;
                    while i < rtf.len() && rtf[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&rtf[start..i]).unwrap_or("");
                    let negative = rtf.get(i) == Some(&b'-');
                    let digits = i + usize::from(negative);
                    let mut end = digits;
                    while end < rtf.len() && rtf[end].is_ascii_digit() {
                        end += 1;
                    }
                    let number = (end > digits).then(|| {
                        let n = std::str::from_utf8(&rtf[digits..end])
                            .ok()
                            .and_then(|s| s.parse::<i64>().ok())
                            .unwrap_or(0);
                        if negative { -n } else { n }
                    });
                    if end > digits {
                        i = end;
                    }
                    if rtf.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    if first && SKIPPED.contains(&word) {
                        group.skip = true;
                        group.colors = word == "colortbl";
                        group.fonts = word == "fonttbl";
                    }
                    if group.fonts {
                        let n = number.unwrap_or(0);
                        match word {
                            "f" => {
                                entry = Font {
                                    number: n,
                                    charset: 1,
                                    ..Font::default()
                                }
                            }
                            "froman" => entry.pitch |= 0x10,
                            "fswiss" => entry.pitch |= 0x20,
                            "fmodern" => entry.pitch |= 0x30,
                            "fscript" => entry.pitch |= 0x40,
                            "fdecor" => entry.pitch |= 0x50,
                            "fprq" => entry.pitch |= n as u32 & 3,
                            "fcharset" => entry.charset = n as u8 as u32,
                            _ => {}
                        }
                    }
                    let on = |effect: u32, chars: &mut Chars| {
                        if number == Some(0) {
                            chars.effects &= !effect;
                        } else {
                            chars.effects |= effect;
                        }
                    };
                    let chars = &mut group.chars;
                    // A colour table's component, 0 to 255.
                    let part = number.unwrap_or(0).clamp(0, 255) as u8;
                    match word {
                        "red" | "green" | "blue" if group.colors => {
                            let at = match word {
                                "red" => 0,
                                "green" => 1,
                                _ => 2,
                            };
                            rgb.get_or_insert([0; 3])[at] = part;
                        }
                        "cf" => chars.cf = number.unwrap_or(0).max(0) as usize,
                        "plain" => *chars = PLAIN,
                        "deff" => default_font = number.unwrap_or(0),
                        "f" => chars.face = Face::Number(number.unwrap_or(0)),
                        "fs" => chars.size = number.unwrap_or(24).clamp(1, 3276) as i32,
                        "b" => on(CFE_BOLD, chars),
                        "i" => on(CFE_ITALIC, chars),
                        "ul" | "uld" | "uldb" | "ulw" => on(CFE_UNDERLINE, chars),
                        "ulnone" => chars.effects &= !CFE_UNDERLINE,
                        "strike" => on(CFE_STRIKEOUT, chars),
                        "up" => chars.offset = number.unwrap_or(6).clamp(0, 3276) as i32,
                        "dn" => chars.offset = -(number.unwrap_or(6).clamp(0, 3276) as i32),
                        "par" | "line" | "sect" | "page" => {
                            put(&mut out, &group, &mut pending, b'\r');
                            put(&mut out, &group, &mut pending, b'\n');
                        }
                        "tab" => put(&mut out, &group, &mut pending, b'\t'),
                        "emdash" => put(&mut out, &group, &mut pending, ansi(0x2014, b'-')),
                        "endash" => put(&mut out, &group, &mut pending, ansi(0x2013, b'-')),
                        "bullet" => put(&mut out, &group, &mut pending, ansi(0x2022, b'*')),
                        "lquote" => put(&mut out, &group, &mut pending, ansi(0x2018, b'\'')),
                        "rquote" => put(&mut out, &group, &mut pending, ansi(0x2019, b'\'')),
                        "ldblquote" => put(&mut out, &group, &mut pending, ansi(0x201C, b'"')),
                        "rdblquote" => put(&mut out, &group, &mut pending, ansi(0x201D, b'"')),
                        "uc" => group.uc = number.unwrap_or(1).max(0) as usize,
                        "u" => {
                            let n = number.unwrap_or(0);
                            let code = if n < 0 { n + 0x10000 } else { n };
                            let byte = u16::try_from(code)
                                .ok()
                                .filter(|&c| c != 0)
                                .and_then(|c| page.byte(c));
                            if let Some(byte) = byte {
                                put(&mut out, &group, &mut pending, byte);
                                pending = group.uc;
                            } else {
                                // The stand-ins that follow show.
                                pending = 0;
                            }
                        }
                        "bin" => {
                            let n = number.unwrap_or(0).max(0) as usize;
                            i = (i + n).min(rtf.len());
                        }
                        _ => {}
                    }
                } else {
                    i += 1;
                    match next {
                        b'*' => {
                            if first {
                                group.skip = true;
                                group.fonts = false;
                            }
                        }
                        b'\'' => {
                            let hex = rtf.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok());
                            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                                i += 2;
                                if group.fonts {
                                    entry.name.push(byte);
                                } else {
                                    put(&mut out, &group, &mut pending, byte);
                                }
                            }
                        }
                        b'~' => put(&mut out, &group, &mut pending, ansi(0xA0, b' ')),
                        b'_' => put(&mut out, &group, &mut pending, b'-'),
                        b'\r' | b'\n' => {
                            put(&mut out, &group, &mut pending, b'\r');
                            put(&mut out, &group, &mut pending, b'\n');
                        }
                        b'\\' | b'{' | b'}' => put(&mut out, &group, &mut pending, next),
                        // `\-` (an optional hyphen), `\|` and `\:`.
                        _ => {}
                    }
                    if next == b'*' {
                        continue;
                    }
                }
            }
            b';' if group.colors => {
                let entry = rgb.take().map(|[r, g, b]| u32::from_le_bytes([r, g, b, 0]));
                table.push(entry);
            }
            b';' if group.fonts => {
                fonts.push(std::mem::take(&mut entry));
            }
            byte if group.fonts => entry.name.push(byte),
            byte => put(&mut out, &group, &mut pending, byte),
        }
        first = false;
    }
    // The entry that colours the most characters, the lowest of those
    // that tie.
    let most = counts
        .into_iter()
        .max_by_key(|&(cf, n)| (n, std::cmp::Reverse(cf)))
        .map(|(cf, _)| cf);
    let color = most.and_then(|cf| table.get(cf).copied().flatten());
    Document {
        text: out,
        parts,
        fonts,
        default_font,
        colors: table,
        color,
    }
}

#[cfg(test)]
mod tests {
    use super::CodePage;

    /// The text of `rtf` in code page 1252.
    fn text(rtf: &[u8]) -> Vec<u8> {
        super::text(rtf, CodePage::WESTERN)
    }

    fn shown(rtf: &str) -> String {
        String::from_utf8_lossy(&text(rtf.as_bytes())).into_owned()
    }

    #[test]
    fn the_tables_and_the_formatting_go() {
        let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0\froman Times New Roman;}}
{\colortbl;\red0\green0\blue0;}
{\info{\title A title}}
\pard\plain\f0\fs20 END-USER LICENSE AGREEMENT\par
\b IMPORTANT\b0 -- READ CAREFULLY.\par
}";
        assert_eq!(
            shown(rtf),
            "END-USER LICENSE AGREEMENT\r\nIMPORTANT-- READ CAREFULLY.\r\n"
        );
    }

    #[test]
    fn symbols_and_escapes() {
        let rtf = r"{\rtf1 a\{b\}c\\d\tab e\~f\-g\_h\line i}";
        assert_eq!(text(rtf.as_bytes()), b"a{b}c\\d\te\xA0fg-h\r\ni".to_vec());
        assert_eq!(
            text(br"{\rtf1 caf\'e9 \'93q\'94}"),
            b"caf\xE9 \x93q\x94".to_vec()
        );
    }

    #[test]
    fn starred_groups_and_field_instructions_are_skipped() {
        let rtf = r#"{\rtf1 a{\*\generator Riched20;}b{\field{\*\fldinst HYPERLINK "x"}{\fldrslt link}}c}"#;
        assert_eq!(shown(rtf), "ablinkc");
    }

    #[test]
    fn unicode_characters_skip_their_stand_ins() {
        assert_eq!(
            text(br"{\rtf1 \u233?x\uc2\u8212--y\emdash}"),
            b"\xE9x\x97y\x97".to_vec()
        );
    }

    #[test]
    fn a_unicode_character_the_code_page_lacks_shows_its_stand_ins() {
        assert_eq!(
            text(br"{\rtf1 a\u12354 Bc\uc2\u-3913 DEf}"),
            b"aBcDEf".to_vec()
        );
    }

    /// The colour of `rtf`'s text in code page 1252.
    fn color(rtf: &str) -> Option<u32> {
        super::read(rtf.as_bytes(), CodePage::WESTERN).color
    }

    #[test]
    fn the_text_takes_the_colour_most_of_it_is_written_in() {
        // Outpost 2's mission objectives: green, table entry 4, on the
        // black background the game gives the control.
        let table = r"{\colortbl;\red0\green0\blue0;\red0\green0\blue255;
\red0\green255\blue255;\red0\green255\blue0;}";
        let rtf = format!(
            r"{{\rtf1\ansi{table}\pard\plain \f4\fs20 {{\f5\cf4 Evacuate a Basic Lab kit.
\par Evacuate the Earthworker.\par }}}}"
        );
        assert_eq!(color(&rtf), Some(0x0000_FF00));
        assert_eq!(
            shown(&rtf),
            "Evacuate a Basic Lab kit.\r\nEvacuate the Earthworker.\r\n"
        );
        // Most of it in blue, a word in red.
        let table = r"{\colortbl;\red255\green0\blue0;\red0\green0\blue255;}";
        let rtf = format!(r"{{\rtf1{table}\cf2 mostly blue {{\cf1 red}} text}}");
        assert_eq!(color(&rtf), Some(0x00FF_0000));
    }

    #[test]
    fn the_automatic_colour_is_none() {
        // No \cf, \cf0 (the table's empty first entry) and \plain all
        // leave the window text's colour.
        assert_eq!(color(r"{\rtf1 plain}"), None);
        let table = r"{\colortbl;\red255\green0\blue0;}";
        assert_eq!(color(&format!(r"{{\rtf1{table}\cf0 auto}}")), None);
        assert_eq!(color(&format!(r"{{\rtf1{table}\cf1\plain auto}}")), None);
        // An entry the table doesn't have.
        assert_eq!(color(&format!(r"{{\rtf1{table}\cf7 none}}")), None);
        assert_eq!(
            color(&format!(r"{{\rtf1{table}{{\cf1 red}}}}")),
            Some(0x0000_00FF)
        );
    }

    /// The parts, fonts and colours as Rich Edit 1.0 takes them
    /// (fixtures/probe-rich-edit): Dark Side of the Moon's dialogue has a
    /// group of its own for each line, and one for each break between
    /// them, which no control word formats.
    #[test]
    fn the_parts_have_their_formats() {
        let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0\fnil Zurich;}
{\f1\fmodern\fcharset2\fprq1{\*\panose 02}Other One;}}
{\colortbl;\red0\green128\blue0;}
{\plain\adjustright\f1\fs36 \cf1 First}{\par}{\b\i0\ul a\b0\dn4 b}\f7 c}";
        let doc = super::read(rtf.as_bytes(), CodePage::WESTERN);
        assert_eq!(doc.text, b"First\r\nabc");
        let unset = super::Chars {
            face: super::Face::Unset,
            ..super::PLAIN
        };
        let first = super::Chars {
            face: super::Face::Number(1),
            size: 36,
            cf: 1,
            ..super::PLAIN
        };
        let a = super::Chars {
            effects: super::CFE_BOLD | super::CFE_UNDERLINE,
            ..unset
        };
        let b = super::Chars {
            effects: super::CFE_UNDERLINE,
            offset: -4,
            ..unset
        };
        let c = super::Chars {
            face: super::Face::Number(7),
            ..unset
        };
        assert_eq!(doc.parts, [(5, first), (2, unset), (1, a), (1, b), (1, c)]);
        assert_eq!(doc.color_of(1), Some(0x0000_8000));
        let font = doc.font(first.face).unwrap();
        assert_eq!(font.name, b"Other One");
        assert_eq!((font.charset, font.pitch), (2, 0x31));
        let name = &doc.font(c.face).unwrap().name;
        assert_eq!(name, b"Zurich", "the default font's");
    }

    #[test]
    fn line_ends_in_the_source_are_not_text() {
        assert_eq!(shown("{\\rtf1 one\r\ntwo\\\r\nthree}"), "onetwo\r\nthree");
    }
}
