//! Tolerant HTML 3.2/4.01 parser for the built-in WebBrowser control.
//!
//! Decodes Windows-1252 or UTF-8 HTML, runs inline and external `<script>`
//! blocks through `script::Engine` (splicing `document.write` output back
//! into the HTML stream), parses basic `<style>` link decoration rules,
//! and produces a clean element tree with decoded HTML entities.

use super::script;
use crate::win32::nls::{self, CodePage};

/// Maximum HTML element nesting depth before further elements attach flatly
/// to the current container, preventing host stack overflow on unclosed tags.
const MAX_HTML_DEPTH: usize = 64;

/// A parsed HTML document.
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub title: String,
    pub body_bgcolor: u32,
    pub body_background: Option<String>,
    pub text_color: u32,
    pub link_color: u32,
    pub link_underline: bool,
    pub top_margin: i32,
    pub left_margin: i32,
    pub code_page: u32,
    pub charset: u8,
    pub refresh: Option<(u32, String)>,
    /// The frame that links without a target of their own open in
    /// (`<base target>`), or empty.
    pub base_target: String,
    /// The external scripts that ran, by the key their bytes are kept under
    /// in the saved state.
    pub scripts: Vec<String>,
    pub script_warnings: Vec<String>,
    pub nodes: Vec<Node>,
}

/// A DOM node.
#[derive(Clone, Debug)]
pub enum Node {
    Text(String),
    Element(Element),
}

/// An HTML element with lowercased tag name and attributes.
#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn attr_i32(&self, name: &str) -> Option<i32> {
        let raw = self.attr(name)?.trim();
        let digits: String = raw
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '+')
            .collect();
        digits.parse::<i32>().ok()
    }
}

/// Decode bytes using `<meta charset>` if present, UTF-8 BOM or valid UTF-8,
/// otherwise `default_cp`. Returns `(text, render_code_page, gdi_charset)`.
pub fn decode_bytes_cp(bytes: &[u8], default_cp: CodePage) -> (String, u32, u8) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let s = String::from_utf8_lossy(rest).into_owned();
        let cp = pick_render_code_page(&s, default_cp.number());
        return (s, cp, charset_for_code_page(cp));
    }
    if let Some((meta_cp, moved)) = detect_meta_charset(bytes) {
        if meta_cp == 65001 {
            let s = String::from_utf8_lossy(bytes).into_owned();
            let cp = pick_render_code_page(&s, default_cp.number());
            return (s, cp, charset_for_code_page(cp));
        }
        if let Some(cp) = CodePage::by_number(meta_cp) {
            let in_cp = |b: &u8| moved.iter().find(|(iso, _)| iso == b).map_or(*b, |m| m.1);
            let bytes: Vec<u8> = bytes.iter().map(in_cp).collect();
            let s = String::from_utf16_lossy(&cp.decode(&bytes));
            return (s, meta_cp, charset_for_code_page(meta_cp));
        }
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        let cp = pick_render_code_page(s, default_cp.number());
        return (s.to_string(), cp, charset_for_code_page(cp));
    }
    let s = String::from_utf16_lossy(&default_cp.decode(bytes));
    let cp_num = default_cp.number();
    (s, cp_num, charset_for_code_page(cp_num))
}

/// Map a Windows code page number to a GDI `lfCharSet` value.
pub fn charset_for_code_page(cp: u32) -> u8 {
    nls::CHARSETS
        .iter()
        .find(|c| c.code_page == cp)
        .map_or(nls::ANSI_CHARSET, |c| c.charset)
}

/// Choose a single-byte/DBCS Windows code page for GDI rendering of UTF-8 text.
/// Prefers `default_cp` unless the text contains Cyrillic, Greek, or other
/// script characters that `default_cp` cannot represent.
fn pick_render_code_page(text: &str, default_cp: u32) -> u32 {
    if let Some(cp) = CodePage::by_number(default_cp) {
        let all_fit = text.chars().filter(|c| !c.is_ascii()).take(64).all(|c| {
            u16::try_from(c as u32)
                .ok()
                .and_then(|u| cp.encoded(u))
                .is_some()
        });
        if all_fit {
            return default_cp;
        }
    }
    for ch in text.chars() {
        let u = ch as u32;
        if (0x0400..=0x04FF).contains(&u) {
            return 1251;
        }
        if (0x0370..=0x03FF).contains(&u) {
            return 1253;
        }
        if (0x3040..=0x30FF).contains(&u) {
            return 932;
        }
        if (0xAC00..=0xD7AF).contains(&u) {
            return 949;
        }
        if (0x0100..=0x017F).contains(&u) {
            return 1250;
        }
    }
    default_cp
}

/// The letters that an ISO 8859 character set has at another byte than the
/// Windows code page nearest to it: the byte, and the code page's.
type Moved = &'static [(u8, u8)];

const SAME: Moved = &[];

/// ISO 8859-2 (Central European) and code page 1250.
const MOVED_LATIN2: Moved = &[
    (0xA1, 0xA5),
    (0xA5, 0xBC),
    (0xA6, 0x8C),
    (0xA9, 0x8A),
    (0xAB, 0x8D),
    (0xAC, 0x8F),
    (0xAE, 0x8E),
    (0xB1, 0xB9),
    (0xB5, 0xBE),
    (0xB6, 0x9C),
    (0xB7, 0xA1),
    (0xB9, 0x9A),
    (0xBB, 0x9D),
    (0xBC, 0x9F),
    (0xBE, 0x9E),
];

/// ISO 8859-7 (Greek) and code page 1253.
const MOVED_GREEK: Moved = &[(0xA1, 0x91), (0xA2, 0x92), (0xB5, 0xA1), (0xB6, 0xA2)];

/// ISO 8859-13 (Baltic) and code page 1257.
const MOVED_BALTIC: Moved = &[(0xA1, 0x94), (0xA5, 0x84), (0xB4, 0x93), (0xFF, 0x92)];

/// Scan the first 4 KiB of raw HTML bytes for `<meta ... charset=...>`.
fn detect_meta_charset(bytes: &[u8]) -> Option<(u32, Moved)> {
    let limit = bytes.len().min(4096);
    let head: String = bytes[..limit]
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { ' ' })
        .collect();
    let lower = head.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("<meta") {
        let start = pos + rel;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &lower[start..end];
        if let Some(cs_rel) = tag.find("charset") {
            let after = &tag[cs_rel + 7..];
            let after = after.trim_start();
            if let Some(after) = after.strip_prefix('=') {
                let val = after
                    .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'')
                    .split(|c: char| {
                        c.is_ascii_whitespace() || c == '"' || c == '\'' || c == ';' || c == '>'
                    })
                    .next()
                    .unwrap_or("");
                if let Some(found) = parse_charset_name(val) {
                    return Some(found);
                }
            }
        }
        pos = end.saturating_add(1).min(lower.len());
    }
    None
}

/// The code page for the character set `name`, and the bytes to change first.
fn parse_charset_name(name: &str) -> Option<(u32, Moved)> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => (65001, SAME),
        "windows-1250" | "cp1250" => (1250, SAME),
        "iso-8859-2" => (1250, MOVED_LATIN2),
        "windows-1251" | "cp1251" => (1251, SAME),
        "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "us-ascii" | "ascii" => (1252, SAME),
        "windows-1253" | "cp1253" => (1253, SAME),
        "iso-8859-7" => (1253, MOVED_GREEK),
        "windows-1254" | "cp1254" | "iso-8859-9" => (1254, SAME),
        "windows-1257" | "cp1257" => (1257, SAME),
        "iso-8859-13" => (1257, MOVED_BALTIC),
        "shift_jis" | "shift-jis" | "sjis" | "x-sjis" => (932, SAME),
        "gb2312" | "gbk" | "gb18030" => (936, SAME),
        "euc-kr" | "ks_c_5601-1987" | "cp949" => (949, SAME),
        "big5" => (950, SAME),
        _ => return None,
    })
}

fn win1252_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        other => other as char,
    }
}

/// Parse an HTML color string into a Win32 COLORREF (`0x00BBGGRR`).
pub fn parse_color(s: &str) -> Option<u32> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if !hex.is_ascii() {
            return None;
        }
        if hex.len() == 6
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            )
        {
            return Some(rgb(r, g, b));
        }
        if hex.len() == 3
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..1], 16),
                u8::from_str_radix(&hex[1..2], 16),
                u8::from_str_radix(&hex[2..3], 16),
            )
        {
            return Some(rgb(r * 17, g * 17, b * 17));
        }
        return None;
    }
    if t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&t[0..2], 16).ok()?;
        let g = u8::from_str_radix(&t[2..4], 16).ok()?;
        let b = u8::from_str_radix(&t[4..6], 16).ok()?;
        return Some(rgb(r, g, b));
    }
    match t.to_ascii_lowercase().as_str() {
        "black" => Some(rgb(0, 0, 0)),
        "white" => Some(rgb(255, 255, 255)),
        "red" => Some(rgb(255, 0, 0)),
        "green" => Some(rgb(0, 128, 0)),
        "blue" => Some(rgb(0, 0, 255)),
        "yellow" => Some(rgb(255, 255, 0)),
        "gray" | "grey" => Some(rgb(128, 128, 128)),
        "silver" => Some(rgb(192, 192, 192)),
        "maroon" => Some(rgb(128, 0, 0)),
        "navy" => Some(rgb(0, 0, 128)),
        "olive" => Some(rgb(128, 128, 0)),
        "purple" => Some(rgb(128, 0, 128)),
        "teal" => Some(rgb(0, 128, 128)),
        "aqua" | "cyan" => Some(rgb(0, 255, 255)),
        "fuchsia" | "magenta" => Some(rgb(255, 0, 255)),
        "lime" => Some(rgb(0, 255, 0)),
        _ => None,
    }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Parse HTML `source`, executing `<script>` blocks via `load_script` for
/// external `src` files, using `clock` for `new Date()`.
pub fn parse_with_clock(
    source: &str,
    clock: script::Clock,
    mut load_script: impl FnMut(&str) -> Option<String>,
) -> Document {
    let mut engine = script::Engine::with_clock(clock);
    let expanded = expand_scripts(source, &mut engine, &mut load_script);
    let tokens = tokenize(&expanded);
    let mut doc = build_document(&tokens);
    doc.script_warnings = std::mem::take(&mut engine.warnings);
    doc
}

/// Parse HTML `source`, executing `<script>` blocks via `load_script` for
/// external `src` files.
#[cfg(test)]
pub fn parse(source: &str, load_script: impl FnMut(&str) -> Option<String>) -> Document {
    parse_with_clock(source, script::Clock::default(), load_script)
}

/// Run `<script>` blocks in document order and replace them with whatever
/// they passed to `document.write`.
fn expand_scripts(
    source: &str,
    engine: &mut script::Engine,
    load_script: &mut impl FnMut(&str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(source.len());
    let mut pos = 0;
    let bytes = source.as_bytes();
    while pos < bytes.len() {
        let next_comment = find_ascii_ci(&source[pos..], "<!--");
        let Some(rel) = find_ascii_ci(&source[pos..], "<script") else {
            out.push_str(&source[pos..]);
            break;
        };
        if let Some(c_rel) = next_comment
            && c_rel < rel
        {
            let c_start = pos + c_rel;
            let c_end = source[c_start + 4..]
                .find("-->")
                .map_or(bytes.len(), |e| c_start + 4 + e + 3);
            out.push_str(&source[pos..c_end]);
            pos = c_end;
            continue;
        }
        let tag_start = pos + rel;
        // Make sure `<script` is followed by whitespace, `>`, or `/`.
        let after_name = tag_start + 7;
        if after_name < bytes.len()
            && !bytes[after_name].is_ascii_whitespace()
            && bytes[after_name] != b'>'
            && bytes[after_name] != b'/'
        {
            out.push_str(&source[pos..after_name]);
            pos = after_name;
            continue;
        }
        out.push_str(&source[pos..tag_start]);
        let Some(gt_rel) = source[tag_start..].find('>') else {
            break;
        };
        let open_end = tag_start + gt_rel + 1;
        let open_tag = &source[tag_start + 7..open_end - 1];
        let attrs = parse_attrs(open_tag);
        let src_attr = attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("src"))
            .map(|(_, v)| v.as_str());

        let (body, next_pos) = match find_ascii_ci(&source[open_end..], "</script") {
            Some(end_rel) => {
                let close_start = open_end + end_rel;
                let close_end = source[close_start..]
                    .find('>')
                    .map_or(bytes.len(), |g| close_start + g + 1);
                (&source[open_end..close_start], close_end)
            }
            None => ("", open_end),
        };

        if let Some(src) = src_attr {
            if let Some(ext) = load_script(src) {
                out.push_str(&engine.eval(&ext));
            }
        } else if !body.trim().is_empty() {
            out.push_str(&engine.eval(body));
        }
        pos = next_pos;
    }
    out
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    for i in 0..=h.len() - n.len() {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

#[derive(Clone, Debug)]
enum Token {
    Text(String),
    Start {
        tag: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    End(String),
}

fn tokenize(src: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // Comment `<!-- ... -->`.
            if bytes[i..].starts_with(b"<!--") {
                if let Some(end) = src[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                } else {
                    break;
                }
                continue;
            }
            // Doctype / declaration `<!...>`.
            if bytes[i..].starts_with(b"<!") {
                if let Some(end) = src[i..].find('>') {
                    i += end + 1;
                } else {
                    break;
                }
                continue;
            }
            if let Some(gt) = find_tag_end(src, i + 1) {
                let raw = src[i + 1..gt].trim();
                if let Some(rest) = raw.strip_prefix('/') {
                    let tag = rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !tag.is_empty() {
                        out.push(Token::End(tag));
                    }
                } else if !raw.is_empty() {
                    let name_end = raw
                        .find(|c: char| c.is_ascii_whitespace() || c == '/')
                        .unwrap_or(raw.len());
                    let tag = raw[..name_end].to_ascii_lowercase();
                    let attrs = parse_attrs(&raw[name_end..]);
                    let self_closing = is_void_tag(&tag);
                    if !tag.is_empty() {
                        let is_style = tag == "style" && !self_closing;
                        out.push(Token::Start {
                            tag,
                            attrs,
                            self_closing,
                        });
                        if is_style {
                            // Read raw CSS until `</style>` so `<!-- ... -->`
                            // wrappers used in IE4/IE5 pages are preserved.
                            let body_start = gt + 1;
                            if let Some(end_rel) = find_ascii_ci(&src[body_start..], "</style") {
                                let raw_css = &src[body_start..body_start + end_rel];
                                let cleaned = raw_css
                                    .trim()
                                    .strip_prefix("<!--")
                                    .unwrap_or(raw_css)
                                    .trim()
                                    .strip_suffix("-->")
                                    .unwrap_or(raw_css);
                                out.push(Token::Text(cleaned.to_string()));
                                i = body_start + end_rel;
                                continue;
                            }
                        }
                    }
                }
                i = gt + 1;
                continue;
            }
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i] != b'<' {
            i += 1;
        }
        out.push(Token::Text(decode_entities(&src[start..i])));
    }
    out
}

fn find_tag_end(src: &str, mut i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let k_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let key = raw[k_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let v = decode_entities(&raw[v_start..i]);
                if i < bytes.len() {
                    i += 1;
                }
                v
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                decode_entities(&raw[v_start..i])
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s.as_bytes()[i] == b'&'
            && let Some(semi) = s[i + 1..].find(';')
            && semi <= 12
        {
            let name = &s[i + 1..i + 1 + semi];
            if let Some(ch) = lookup_entity(name) {
                out.push(ch);
                i += semi + 2;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn lookup_entity(name: &str) -> Option<char> {
    if let Some(rest) = name.strip_prefix('#') {
        let code = if let Some(hex) = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            rest.parse::<u32>().ok()?
        };
        if (0x80..=0x9F).contains(&code) {
            return Some(win1252_char(code as u8));
        }
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{00A0}',
        "auml" => 'ä',
        "ouml" => 'ö',
        "uuml" => 'ü',
        "Auml" => 'Ä',
        "Ouml" => 'Ö',
        "Uuml" => 'Ü',
        "szlig" => 'ß',
        "eacute" => 'é',
        "Eacute" => 'É',
        "egrave" => 'è',
        "aacute" => 'á',
        "agrave" => 'à',
        "acirc" => 'â',
        "ocirc" => 'ô',
        "ucirc" => 'û',
        "icirc" => 'î',
        "ccedil" => 'ç',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "laquo" => '«',
        "raquo" => '»',
        "bull" => '•',
        "middot" => '·',
        "deg" => '°',
        "euro" => '€',
        _ => return None,
    })
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "br" | "hr"
            | "img"
            | "meta"
            | "link"
            | "input"
            | "area"
            | "base"
            | "col"
            | "param"
            | "frame"
    )
}

fn parse_meta_refresh(content: &str) -> Option<(u32, String)> {
    let trimmed = content.trim();
    let (secs_part, rest) = match trimmed.find(';') {
        Some(idx) => (&trimmed[..idx], trimmed[idx + 1..].trim()),
        None => (trimmed, ""),
    };
    let delay = secs_part.trim().parse::<u32>().ok()?;
    let url = if rest.is_empty() {
        String::new()
    } else {
        let lower = rest.to_ascii_lowercase();
        let after_url = if lower.starts_with("url") {
            let after = rest[3..].trim_start();
            after.strip_prefix('=').unwrap_or(after).trim()
        } else {
            rest
        };
        after_url
            .trim_matches(|c: char| c == '"' || c == '\'' || c.is_ascii_whitespace())
            .to_string()
    };
    Some((delay, url))
}

fn build_document(tokens: &[Token]) -> Document {
    let mut doc = Document {
        body_bgcolor: rgb(255, 255, 255),
        text_color: rgb(0, 0, 0),
        link_color: rgb(0, 0, 255),
        link_underline: true,
        top_margin: 15,
        left_margin: 10,
        code_page: 1252,
        charset: nls::ANSI_CHARSET,
        ..Document::default()
    };

    let mut stack: Vec<Element> = vec![Element {
        tag: "#root".to_string(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];
    let mut in_head = false;
    let mut in_title = false;
    let mut in_style = false;
    let mut in_ignore = false;
    let mut style_text = String::new();

    for tok in tokens {
        match tok {
            Token::Text(t) => {
                if in_title {
                    doc.title.push_str(t);
                } else if in_style {
                    style_text.push_str(t);
                } else if !in_head && !in_ignore {
                    stack
                        .last_mut()
                        .unwrap()
                        .children
                        .push(Node::Text(t.clone()));
                }
            }
            Token::Start {
                tag,
                attrs,
                self_closing,
            } => {
                match tag.as_str() {
                    "html" => continue,
                    "head" => {
                        in_head = true;
                        continue;
                    }
                    "title" => {
                        in_title = true;
                        continue;
                    }
                    "style" => {
                        in_style = true;
                        continue;
                    }
                    "script" | "noscript" => {
                        in_ignore = true;
                        continue;
                    }
                    "meta" => {
                        let meta = Element {
                            tag: "meta".to_string(),
                            attrs: attrs.clone(),
                            children: Vec::new(),
                        };
                        if let Some(he) = meta.attr("http-equiv")
                            && he.eq_ignore_ascii_case("refresh")
                            && let Some(content) = meta.attr("content")
                            && let Some(parsed) = parse_meta_refresh(content)
                        {
                            doc.refresh = Some(parsed);
                        }
                        continue;
                    }
                    "base" => {
                        let target = attrs.iter().find(|(k, _)| k == "target");
                        if let Some((_, target)) = target {
                            doc.base_target = target.trim().to_string();
                        }
                        continue;
                    }
                    "body" => {
                        in_head = false;
                        in_title = false;
                        in_style = false;
                        in_ignore = false;
                        let body = Element {
                            tag: "body".to_string(),
                            attrs: attrs.clone(),
                            children: Vec::new(),
                        };
                        if let Some(c) = body.attr("bgcolor").and_then(parse_color) {
                            doc.body_bgcolor = c;
                        }
                        if let Some(bg) = body.attr("background")
                            && !bg.is_empty()
                        {
                            doc.body_background = Some(bg.to_string());
                        }
                        if let Some(c) = body.attr("text").and_then(parse_color) {
                            doc.text_color = c;
                        }
                        if let Some(c) = body.attr("link").and_then(parse_color) {
                            doc.link_color = c;
                        }
                        if let Some(m) = body
                            .attr_i32("topmargin")
                            .or_else(|| body.attr_i32("marginheight"))
                        {
                            doc.top_margin = m.clamp(0, 16_384);
                        }
                        if let Some(m) = body
                            .attr_i32("leftmargin")
                            .or_else(|| body.attr_i32("marginwidth"))
                        {
                            doc.left_margin = m.clamp(0, 16_384);
                        }
                        continue;
                    }
                    _ => {}
                }
                if in_head
                    && matches!(
                        tag.as_str(),
                        "p" | "div"
                            | "table"
                            | "font"
                            | "img"
                            | "a"
                            | "b"
                            | "strong"
                            | "i"
                            | "em"
                            | "u"
                            | "span"
                            | "center"
                            | "h1"
                            | "h2"
                            | "h3"
                            | "h4"
                            | "h5"
                            | "h6"
                            | "br"
                            | "hr"
                            | "ul"
                            | "ol"
                            | "dl"
                            | "pre"
                            | "blockquote"
                            | "frameset"
                    )
                {
                    in_head = false;
                }
                if in_head || in_style || in_title || in_ignore {
                    continue;
                }
                // Tolerant auto-closing for unclosed table cells, rows,
                // lists, definition items, options, anchors, and paragraphs.
                if matches!(tag.as_str(), "td" | "th") {
                    pop_until_any(&mut stack, &["td", "th"], &["tr", "table"]);
                } else if tag == "tr" {
                    pop_until_any(&mut stack, &["tr"], &["table"]);
                } else if tag == "li" {
                    pop_until_any(&mut stack, &["li"], &["ul", "ol"]);
                } else if matches!(tag.as_str(), "dt" | "dd") {
                    pop_until_any(&mut stack, &["dt", "dd"], &["dl", "td", "th", "table"]);
                } else if tag == "option" {
                    pop_until_any(&mut stack, &["option"], &["select", "td", "th", "table"]);
                } else if tag == "a" {
                    pop_until_any(&mut stack, &["a"], &["td", "th", "table"]);
                } else if tag == "p" {
                    pop_until_any(&mut stack, &["p"], &["td", "th", "div", "table"]);
                }

                let el = Element {
                    tag: tag.clone(),
                    attrs: attrs.clone(),
                    children: Vec::new(),
                };
                if *self_closing || is_void_tag(tag) || stack.len() >= MAX_HTML_DEPTH {
                    stack.last_mut().unwrap().children.push(Node::Element(el));
                } else {
                    stack.push(el);
                }
            }
            Token::End(tag) => match tag.as_str() {
                "head" => in_head = false,
                "title" => in_title = false,
                "style" => in_style = false,
                "script" | "noscript" => in_ignore = false,
                "html" | "body" => {}
                _ => {
                    if in_head || in_style || in_title || in_ignore {
                        continue;
                    }
                    // Pop back to the nearest matching open element, bounded
                    // by table boundaries so a stray `</a>` or `</font>` inside
                    // a cell cannot pop the enclosing `<td>`/`<table>`.
                    let mut found = None;
                    for idx in (1..stack.len()).rev() {
                        if stack[idx].tag == *tag {
                            found = Some(idx);
                            break;
                        }
                        if matches!(stack[idx].tag.as_str(), "table" | "tr" | "td" | "th")
                            && !matches!(tag.as_str(), "table" | "tr" | "td" | "th")
                        {
                            break;
                        }
                    }
                    if let Some(idx) = found {
                        while stack.len() > idx {
                            let done = stack.pop().unwrap();
                            stack.last_mut().unwrap().children.push(Node::Element(done));
                        }
                    }
                }
            },
        }
    }

    while stack.len() > 1 {
        let done = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(Node::Element(done));
    }

    if style_text
        .to_ascii_lowercase()
        .contains("text-decoration: none")
        || style_text
            .to_ascii_lowercase()
            .contains("text-decoration:none")
    {
        doc.link_underline = false;
    }

    doc.title = doc.title.trim().to_string();
    doc.nodes = stack.pop().unwrap().children;
    doc
}

fn pop_until_any(stack: &mut Vec<Element>, close: &[&str], stop: &[&str]) {
    let mut target = None;
    for idx in (1..stack.len()).rev() {
        let t = stack[idx].tag.as_str();
        if close.contains(&t) {
            target = Some(idx);
            break;
        }
        if stop.contains(&t) {
            break;
        }
    }
    if let Some(idx) = target {
        while stack.len() > idx {
            let done = stack.pop().unwrap();
            stack.last_mut().unwrap().children.push(Node::Element(done));
        }
    }
}
