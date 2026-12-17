//! Tolerant HTML 3.2/4.01 parser for the built-in WebBrowser control.
//!
//! Decodes Windows-1252 or UTF-8 HTML, runs inline and external `<script>`
//! blocks through `script::Engine` (splicing `document.write` output back
//! into the HTML stream), parses basic `<style>` link decoration rules,
//! and produces a clean element tree with decoded HTML entities.

use super::script;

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

/// Decode bytes as UTF-8 if valid, otherwise as Windows-1252.
pub fn decode_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    bytes.iter().map(|&b| win1252_char(b)).collect()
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
/// external `src` files.
pub fn parse(source: &str, mut load_script: impl FnMut(&str) -> Option<String>) -> Document {
    let mut engine = script::Engine::new();
    let expanded = expand_scripts(source, &mut engine, &mut load_script);
    let tokens = tokenize(&expanded);
    build_document(&tokens)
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
                    let self_closing = raw.ends_with('/');
                    let body = raw.strip_suffix('/').unwrap_or(raw).trim();
                    let name_end = body
                        .find(|c: char| c.is_ascii_whitespace() || c == '/')
                        .unwrap_or(body.len());
                    let tag = body[..name_end].to_ascii_lowercase();
                    let attrs = parse_attrs(&body[name_end..]);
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
        "br" | "hr" | "img" | "meta" | "link" | "input" | "area" | "base" | "col" | "param"
    )
}

fn build_document(tokens: &[Token]) -> Document {
    let mut doc = Document {
        body_bgcolor: rgb(255, 255, 255),
        text_color: rgb(0, 0, 0),
        link_color: rgb(0, 0, 238),
        link_underline: true,
        top_margin: 8,
        left_margin: 8,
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
                            doc.top_margin = m.max(0);
                        }
                        if let Some(m) = body
                            .attr_i32("leftmargin")
                            .or_else(|| body.attr_i32("marginwidth"))
                        {
                            doc.left_margin = m.max(0);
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
                    )
                {
                    in_head = false;
                }
                if in_head || in_style || in_title || in_ignore {
                    continue;
                }
                // Tolerant auto-closing for unclosed table cells, rows, and
                // paragraphs.
                if matches!(tag.as_str(), "td" | "th") {
                    pop_until_any(&mut stack, &["td", "th"], &["tr", "table"]);
                } else if tag == "tr" {
                    pop_until_any(&mut stack, &["tr"], &["table"]);
                } else if tag == "li" {
                    pop_until_any(&mut stack, &["li"], &["ul", "ol"]);
                } else if tag == "p" {
                    pop_until_any(&mut stack, &["p"], &["td", "th", "div", "table"]);
                }

                let el = Element {
                    tag: tag.clone(),
                    attrs: attrs.clone(),
                    children: Vec::new(),
                };
                if *self_closing || is_void_tag(tag) {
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
