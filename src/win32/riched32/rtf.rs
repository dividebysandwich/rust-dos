//! The text of an RTF document, as Rich Edit 1.0 takes it in through
//! EM_STREAMIN with SF_RTF: what it would show, with the formatting
//! dropped. Paragraphs and line breaks end with CR LF, as the lines of a
//! multi-line edit control do.
//!
//! The reader follows the RTF 1.5 specification: groups in braces,
//! control words (a backslash, letters, an optional number and one
//! optional space) and control symbols (a backslash and one other
//! character). Destinations that hold no text to show are skipped with
//! their groups: the font, colour and style tables, the document's
//! information, pictures, objects, headers and footers, a field's
//! instructions, and every group that starts with `\*`.

use crate::win32::nls::CodePage;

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

/// A group's state: whether its text is skipped, and how many
/// characters stand in for each `\u` character (`\uc`).
#[derive(Clone, Copy)]
struct Group {
    skip: bool,
    uc: usize,
}

/// The text of `rtf`, in the ANSI code page `page`: each character's
/// byte, with CR LF for each paragraph and line break. A `\u` character
/// the code page lacks shows as its stand-ins, which are the writer's
/// ANSI text for it.
pub fn text(rtf: &[u8], page: CodePage) -> Vec<u8> {
    // The byte of the character `c`, or `alt` if the code page lacks it.
    let ansi = |c: u16, alt: u8| page.byte(c).unwrap_or(alt);
    let mut out = Vec::new();
    let mut stack: Vec<Group> = Vec::new();
    let mut group = Group { skip: false, uc: 1 };
    // Characters still to skip after a `\u` character.
    let mut pending = 0usize;
    // Whether the group just opened, so that `\*` or a destination's
    // word comes first in it.
    let mut first = false;
    let mut i = 0;
    let put = |out: &mut Vec<u8>, group: &Group, pending: &mut usize, byte: u8| {
        if *pending > 0 {
            *pending -= 1;
        } else if !group.skip {
            out.push(byte);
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
                    }
                    match word {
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
                            }
                        }
                        b'\'' => {
                            let hex = rtf.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok());
                            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                                i += 2;
                                put(&mut out, &group, &mut pending, byte);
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
            byte => put(&mut out, &group, &mut pending, byte),
        }
        first = false;
    }
    out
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

    #[test]
    fn line_ends_in_the_source_are_not_text() {
        assert_eq!(shown("{\\rtf1 one\r\ntwo\\\r\nthree}"), "onetwo\r\nthree");
    }
}
