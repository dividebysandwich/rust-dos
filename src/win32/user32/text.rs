//! Text: DrawTextA and the other functions that lay text out, wsprintfA,
//! and the character functions of the ANSI code page.

use super::{FALSE, TRUE, bytes_at, read_words, user, write_words};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect, font};
use crate::win32::nls::{self, CodePage};
use crate::win32::task::{self, Next, Task};

pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_BOTTOM: u32 = 0x0008;
pub const DT_WORDBREAK: u32 = 0x0010;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_EXPANDTABS: u32 = 0x0040;
pub const DT_TABSTOP: u32 = 0x0080;
pub const DT_NOCLIP: u32 = 0x0100;
pub const DT_EXTERNALLEADING: u32 = 0x0200;
pub const DT_CALCRECT: u32 = 0x0400;
pub const DT_NOPREFIX: u32 = 0x0800;
pub const DT_EDITCONTROL: u32 = 0x2000;
pub const DT_PATH_ELLIPSIS: u32 = 0x4000;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_MODIFYSTRING: u32 = 0x1_0000;
pub const DT_WORD_ELLIPSIS: u32 = 0x4_0000;

/// Japanese Windows (code page 932) treats two control bytes as prefixes
/// in prefix-processed text, beside '&': 1Eh underlines the character
/// after it, as '&' does, and 1Fh hides itself and the byte after it,
/// such as a kana mnemonic in "(\x1eX\x1fｼ)". English Windows (code
/// page 1252) draws them as characters. The probe in
/// fixtures/probe-jp-mnemonic-prefix shows what Japanese and English
/// Windows 98 SE do with them; the other code pages are unprobed (#4471)
/// and are treated as 1252.
const CH_ENGLISHPREFIX: u8 = 0x1E;
const CH_KANJIPREFIX: u8 = 0x1F;

/// Whether the code page `page` has 1Eh and 1Fh for prefixes.
fn kanji_prefixes(page: CodePage) -> bool {
    page.number() == 932
}

/// Whether the mnemonic of a dialog control's or menu item's `text` is
/// the character `key`, in either case. The mnemonic is the byte after
/// the first '&' (or, in code page 932, 1Eh) that isn't followed by an
/// '&': "&&" is an ampersand, and a later prefix doesn't count. A
/// double-byte character's lead byte is matched alone. Windows 98 SE
/// matches no mnemonic for 1Fh, which only hides the kana mnemonic it
/// comes before. A 1Eh with an '&' after it is passed over with the '&',
/// and a prefix with another prefix after it gives that prefix, which no
/// key matches.
pub(super) fn matches_mnemonic(page: CodePage, text: &[u8], key: u32) -> bool {
    let up = |c: u32| {
        if c < 0x80 {
            (c as u8).to_ascii_uppercase() as u32
        } else {
            c
        }
    };
    let kanji = kanji_prefixes(page);
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == b'&' || (kanji && c == CH_ENGLISHPREFIX) {
            match text.get(i + 1) {
                Some(b'&') => i += 2,
                Some(&next) => return up(next as u32) == up(key),
                None => return false,
            }
        } else {
            i += 1;
        }
    }
    false
}

const ETO_OPAQUE: u32 = 2;
const ETO_CLIPPED: u32 = 4;

/// The text tasks' place in `task::TASKS`.
const TASK_TEXT: u16 = 17;

/// The width of `text` on the DC, in its logical units.
fn width_of(cpu: &mut Cpu, hdc: u32, text: &[u8]) -> i32 {
    font::text_extent(cpu, hdc, text).map_or(0, |s| s.0)
}

/// A line DrawTextA lays out: its characters (prefixes taken out), where
/// the underlined characters are (see `Scan::underlines`), and its width.
struct Line {
    chars: Vec<u8>,
    underlines: Vec<usize>,
    width: i32,
    /// With DT_EXPANDTABS, where each run after the first starts, from
    /// the line's left. Windows 98 SE finds a run's tab stop from the
    /// width DT_CALCRECT gives the runs before it, which in code page 932
    /// can differ from their drawn width. Empty for a line that a break
    /// or an ellipsis cut, whose runs go by their drawn widths.
    stops: Vec<i32>,
}

/// The width of `chars` with their tabs expanded to `tab` units.
fn tabbed_width(cpu: &mut Cpu, hdc: u32, chars: &[u8], expand: bool, tab: i32) -> i32 {
    if !expand || tab <= 0 {
        return width_of(cpu, hdc, chars);
    }
    let mut x = 0;
    let mut segments = chars.split(|&c| c == b'\t').peekable();
    while let Some(seg) = segments.next() {
        x += width_of(cpu, hdc, seg);
        if segments.peek().is_some() {
            x = (x / tab + 1) * tab;
        }
    }
    x
}

/// A line of DrawTextA's text with its prefixes processed.
struct Scan {
    /// The characters drawn.
    chars: Vec<u8>,
    /// Where each of `chars` came from in the text: for a prefixed one,
    /// its prefix, so a line broken before it starts with the prefix.
    from: Vec<usize>,
    /// The underlined characters' indexes in `chars`, one at most for
    /// each run between tabs with DT_EXPANDTABS and for the line without.
    /// A prefix with nothing after it in its run gives the index of the
    /// tab or of the line's end, and its underline goes after the run.
    underlines: Vec<usize>,
    /// Where the line ends in the text: at its line end, or the text's.
    end: usize,
    /// The bytes whose widths DT_CALCRECT takes off the line's width as
    /// drawn without prefix processing (see `runs_width`), each with
    /// where in the text the prefix that gives it is.
    minus: Vec<(usize, u8)>,
}

/// Take a line of `text` from `start` and process its prefixes, as
/// Windows 98 SE's DrawTextA does unless DT_NOPREFIX is set:
///
/// - '&' is left out and underlines the next character; "&&" draws an
///   ampersand. In code page 932, 1Eh does what '&' does, and 1Fh is
///   left out with the byte after it, a double-byte character's lead
///   byte alone. Where prefixes follow each other, the last one's
///   character is underlined, and a prefix with nothing after it on its
///   line underlines the place after the line's text.
/// - The line is then cut to its length less one byte for each '&',
///   "&&" and 1Eh and two for each 1Fh, so a 1Fh at the end of a line,
///   with no byte of its own to hide, hides the character before it.
/// - Without DT_SINGLELINE a line ends at CR or LF, which no prefix
///   takes; with it they are characters like any other.
fn scan_line(page: CodePage, text: &[u8], start: usize, flags: u32) -> Scan {
    let prefixes = flags & DT_NOPREFIX == 0;
    let kanji = prefixes && kanji_prefixes(page);
    let single = flags & DT_SINGLELINE != 0;
    let breaks = |c: u8| !single && (c == b'\r' || c == b'\n');
    // Windows 98 SE processes each run between expanded tabs on its own.
    let tabs = flags & DT_EXPANDTABS != 0;
    let mut chars = Vec::new();
    let mut from = Vec::new();
    let mut underlines = Vec::new();
    // The run so far: where it starts in the text and in `chars`, its
    // underline, the first of the prefixes before its next character, and
    // how many bytes its prefixes take out.
    let mut run_start = start;
    let mut run_chars = 0;
    let mut prefix = None;
    let mut pending: Option<usize> = None;
    let mut removed = 0;
    // Each run is cut to its length less the bytes its prefixes take out,
    // so a 1Fh at a run's end hides the character before it.
    let end_run = |chars: &mut Vec<u8>,
                   from: &mut Vec<usize>,
                   underlines: &mut Vec<usize>,
                   (run_chars, len, removed): (usize, usize, usize),
                   prefix: Option<usize>| {
        let shown = len.saturating_sub(removed);
        if chars.len() - run_chars > shown {
            chars.truncate(run_chars + shown);
            from.truncate(run_chars + shown);
        }
        underlines.extend(prefix.filter(|&p| p <= chars.len()));
    };
    let mut i = start;
    while i < text.len() && !breaks(text[i]) {
        let c = text[i];
        if prefixes && c == b'&' && text.get(i + 1) != Some(&b'&') {
            pending.get_or_insert(i);
            removed += 1;
            i += 1;
            continue;
        }
        if kanji && c == CH_ENGLISHPREFIX {
            pending.get_or_insert(i);
            removed += 1;
            i += 1;
            continue;
        }
        if kanji && c == CH_KANJIPREFIX {
            removed += 2;
            i += 1;
            // It hides the next byte of its run: not a line end, and with
            // DT_EXPANDTABS not a tab.
            if i < text.len() && !breaks(text[i]) && !(tabs && text[i] == b'\t') {
                i += 1;
            }
            continue;
        }
        let at = i;
        if tabs && c == b'\t' {
            if pending.take().is_some() {
                prefix = Some(chars.len());
            }
            let run = (run_chars, i - run_start, removed);
            end_run(&mut chars, &mut from, &mut underlines, run, prefix.take());
            from.push(at);
            chars.push(c);
            i += 1;
            run_start = i;
            run_chars = chars.len();
            removed = 0;
            continue;
        }
        if prefixes && c == b'&' {
            // "&&": one ampersand.
            removed += 1;
            i += 1;
        }
        i += 1;
        if let Some(p) = pending.take() {
            prefix = Some(chars.len());
            from.push(p);
        } else {
            from.push(at);
        }
        chars.push(c);
    }
    let end = i;
    if pending.is_some() {
        prefix = Some(chars.len());
    }
    let run = (run_chars, end - run_start, removed);
    end_run(&mut chars, &mut from, &mut underlines, run, prefix);
    // What DT_CALCRECT takes off. Windows 98 SE measures the line as it
    // is, then takes off the width of each '&' that isn't one of "&&"
    // (in code page 932) or of one of each "&&" (in 1252), of each
    // 1Eh, and of each 1Fh and the byte after it, a NUL at the text's
    // end. Unlike the drawing, it counts a 1Fh or '&' that a 1Fh hides
    // too.
    let mut minus = Vec::new();
    let mut j = start;
    while prefixes && j < end {
        let c = text[j];
        if c == b'&' && text.get(j + 1) == Some(&b'&') {
            if !kanji {
                minus.push((j, b'&'));
            }
            j += 2;
            continue;
        }
        if c == b'&' || (kanji && c == CH_ENGLISHPREFIX) {
            minus.push((j, c));
        } else if kanji && c == CH_KANJIPREFIX {
            minus.push((j, c));
            minus.push((j, text.get(j + 1).copied().unwrap_or(0)));
        }
        j += 1;
    }
    Scan {
        chars,
        from,
        underlines,
        end,
        minus,
    }
}

/// The width DT_CALCRECT gives the line `text[start..scan.end]`, with
/// `width` measuring bytes, and where each run after the first starts
/// (`Line::stops`). With `expand`, each run between tabs is measured less
/// the widths its own prefixes take off before the next run goes to the
/// next tab stop, so a prefix's width doesn't move a tab stop.
fn runs_width(
    text: &[u8],
    start: usize,
    scan: &Scan,
    expand: bool,
    tab: i32,
    mut width: impl FnMut(&[u8]) -> i32,
) -> (i32, Vec<i32>) {
    let mut x = 0;
    let mut at = start;
    let mut stops = Vec::new();
    loop {
        let end = match text[at..scan.end].iter().position(|&c| c == b'\t') {
            Some(p) if expand => at + p,
            _ => scan.end,
        };
        let mut w = width(&text[at..end]);
        for &(_, b) in scan.minus.iter().filter(|m| (at..end).contains(&m.0)) {
            w -= width(&[b]);
        }
        x += w.max(0);
        if end == scan.end {
            return (x, stops);
        }
        x = (x / tab + 1) * tab;
        stops.push(x);
        at = end + 1;
    }
}

/// Take the next line of `text` from `*pos`, as DrawTextA breaks lines:
/// at line ends (unless DT_SINGLELINE) and, with DT_WORDBREAK, where a
/// word doesn't fit in `width`.
fn next_line(
    cpu: &mut Cpu,
    hdc: u32,
    text: &[u8],
    pos: &mut usize,
    flags: u32,
    width: i32,
    tab: i32,
) -> Line {
    let expand = flags & DT_EXPANDTABS != 0;
    let page = nls::ansi(cpu);
    let start = *pos;
    let scan = scan_line(page, text, start, flags);
    let (full, stops) = {
        let expand = expand && tab > 0;
        runs_width(text, start, &scan, expand, tab, |b| width_of(cpu, hdc, b))
    };
    let Scan {
        mut chars,
        from,
        mut underlines,
        end,
        ..
    } = scan;
    let mut line_width = tabbed_width(cpu, hdc, &chars, expand, tab);
    // Whether a break or an ellipsis shortened the line.
    let mut cut = false;
    let mut next = end;
    if flags & DT_WORDBREAK != 0 && line_width > width && !chars.is_empty() {
        // Where characters start: each byte, but for the second byte of a
        // double-byte character.
        let starts = char_starts(page, &chars);
        // How many bytes of whole characters fit.
        let mut fit = 0;
        for &end in starts[1..].iter().chain([&chars.len()]) {
            if tabbed_width(cpu, hdc, &chars[..end], expand, tab) > width {
                break;
            }
            fit = end;
        }
        let (len, used) = dbcs_break(page, &chars, &starts, fit)
            .unwrap_or_else(|| word_break(&chars, fit, flags));
        if len < chars.len() {
            next = from.get(used).copied().unwrap_or(end);
            chars.truncate(len);
            underlines.retain(|&p| p < len);
            line_width = tabbed_width(cpu, hdc, &chars, expand, tab);
            cut = true;
        }
    }
    let ellipsis = flags & (DT_END_ELLIPSIS | DT_PATH_ELLIPSIS | DT_WORD_ELLIPSIS) != 0;
    if ellipsis && line_width > width {
        cut = true;
        while !chars.is_empty() {
            // A whole character goes, both bytes of a double-byte one.
            let last = char_starts(page, &chars).last().copied().unwrap_or(0);
            chars.truncate(last);
            let mut with = chars.clone();
            with.extend_from_slice(b"...");
            line_width = tabbed_width(cpu, hdc, &with, expand, tab);
            if line_width <= width {
                break;
            }
        }
        chars.extend_from_slice(b"...");
        line_width = tabbed_width(cpu, hdc, &chars, expand, tab);
        let kept = chars.len() - 3;
        underlines.retain(|&p| p < kept);
    }
    // A line end goes with the line.
    if next == end && end < text.len() {
        if text[end] == b'\r' {
            next += 1;
            if text.get(next) == Some(&b'\n') {
                next += 1;
            }
        } else if text[end] == b'\n' {
            next += 1;
        }
    }
    *pos = next;
    Line {
        chars,
        underlines,
        // A whole line has the width DT_CALCRECT measures, which can
        // differ from the drawn one (see `scan_line`).
        width: if cut { line_width } else { full },
        stops: if cut { Vec::new() } else { stops },
    }
}

/// Where the characters of `chars` start in the code page `page`.
fn char_starts(page: CodePage, chars: &[u8]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        starts.push(i);
        i += if page.is_lead(chars[i]) && i + 1 < chars.len() {
            2
        } else {
            1
        };
    }
    starts
}

/// Where a line of an East Asian code page's text breaks when `fit` of
/// its bytes fit: as Windows breaks Japanese, Chinese and Korean text,
/// which has no spaces between its words, before or after any
/// double-byte character, at the last such place within the fit that
/// comes before a space does. Where none fits, a double-byte character
/// first takes the line alone. None where no double-byte character
/// gives a break, for `word_break` to break at spaces.
fn dbcs_break(
    page: CodePage,
    chars: &[u8],
    starts: &[usize],
    fit: usize,
) -> Option<(usize, usize)> {
    if page.dbcs().is_none() || fit >= chars.len() {
        return None;
    }
    let double = |at: usize| page.is_lead(chars[at]) && at + 1 < chars.len();
    // Not even the first character fits: a double-byte one takes the
    // line alone, both its bytes, as `word_break` keeps a single byte.
    if fit == 0 {
        if !double(0) {
            return None;
        }
        let n = starts.get(1).copied().unwrap_or(chars.len());
        return Some((n, n + (chars.get(n) == Some(&b' ')) as usize));
    }
    for (k, &at) in starts.iter().enumerate().rev() {
        if at > fit || at == 0 {
            continue;
        }
        if chars[at] == b' ' || chars[at - 1] == b' ' {
            return None;
        }
        if double(at) || double(starts[k - 1]) {
            return Some((at, at));
        }
    }
    None
}

/// Where a line of `chars` breaks when `fit` of them fit: how many it
/// keeps and how many it uses up, as Windows breaks words.
fn word_break(chars: &[u8], fit: usize, flags: u32) -> (usize, usize) {
    let len = chars.len();
    if fit >= len {
        return (len, len);
    }
    let mut p = fit;
    let word_fits = if fit == 0 {
        true
    } else if chars[p] == b' ' {
        p -= 1;
        true
    } else {
        while p > 0 {
            p -= 1;
            if chars[p] == b' ' {
                break;
            }
        }
        p != 0 || chars[0] == b' '
    };
    if word_fits {
        if flags & (DT_RIGHT | DT_CENTER) == 0 || chars[p] != b' ' {
            p += 1;
        }
        let next_is_space = p < len && chars[p] == b' ';
        return (p, p + next_is_space as usize);
    }
    if flags & (DT_EDITCONTROL | DT_WORD_ELLIPSIS | DT_PATH_ELLIPSIS) == DT_EDITCONTROL {
        return (fit.max(1), fit.max(1));
    }
    // The whole word, which runs past the width.
    let mut p = fit;
    while p < len && chars[p] != b' ' {
        p += 1;
    }
    (p, p + (p < len) as usize)
}

/// Draw the line `line` at (`x`, `y`) on the DC, its tabs expanded.
#[allow(clippy::too_many_arguments)]
fn draw_line(
    cpu: &mut Cpu,
    hdc: u32,
    line: &Line,
    (x, y): (i32, i32),
    flags: u32,
    rect: Rect,
    tab: i32,
    ascent: i32,
) {
    let options = if flags & DT_NOCLIP != 0 {
        0
    } else {
        ETO_CLIPPED
    };
    let clip = (flags & DT_NOCLIP == 0).then_some(rect);
    let expand = flags & DT_EXPANDTABS != 0 && tab > 0;
    let mut xseg = x;
    let mut run = 0;
    let mut start = 0;
    let chars = &line.chars;
    loop {
        let end = if expand {
            chars[start..]
                .iter()
                .position(|&c| c == b'\t')
                .map_or(chars.len(), |p| start + p)
        } else {
            chars.len()
        };
        let seg = &chars[start..end];
        font::draw_text(cpu, hdc, (xseg, y), options, Some(rect), seg, None);
        // The underline is as wide as the prefixed byte alone, the lead
        // byte of a double-byte character too, and after the run's text
        // as wide as a NUL, as Windows 98 SE draws them.
        for &p in line.underlines.iter().filter(|&&p| p >= start && p <= end) {
            let left = xseg + width_of(cpu, hdc, &chars[start..p]);
            let byte = if p < end { &chars[p..p + 1] } else { &[0][..] };
            let w = width_of(cpu, hdc, byte);
            underscore(cpu, hdc, left, y + ascent + 1, w, clip);
        }
        if end >= chars.len() {
            break;
        }
        let w = width_of(cpu, hdc, seg);
        xseg = match line.stops.get(run) {
            Some(&stop) => x + stop,
            None => xseg + (w / tab + 1) * tab,
        };
        run += 1;
        start = end + 1;
    }
}

/// Underline the prefixed character, `w` wide at (`x`, `y`), in the text
/// color.
fn underscore(cpu: &mut Cpu, hdc: u32, x: i32, y: i32, w: i32, clip: Option<Rect>) {
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    if let Some(r) = clip
        && !(y >= r.top && y < r.bottom)
    {
        return;
    }
    let a = dc.to_device(x, y);
    let b = dc.to_device(x + w, y);
    gdi32::draw::device_line(cpu, hdc, a, b, dc.attrs.text_color);
}

/// DrawTextExA's work on the text `text` (None for a null pointer) of
/// `count` characters (-1: to its 0): the height it drew, and the
/// rectangle back with DT_CALCRECT.
fn draw_text_core(
    cpu: &mut Cpu,
    hdc: u32,
    text: Option<Vec<u8>>,
    count: i32,
    rect: &mut Rect,
    flags: u32,
    params: Option<(i32, i32, i32)>,
) -> (i32, u32) {
    let Some(m) = font::metrics(cpu, hdc) else {
        return (0, 0);
    };
    let lh = m.height;
    let mut flags = flags;
    if flags & DT_SINGLELINE != 0 {
        flags &= !DT_WORDBREAK;
    }
    let empty_rect = |rect: &mut Rect, flags: u32| {
        if flags & DT_CALCRECT != 0 {
            rect.right = rect.left;
            rect.bottom = if flags & DT_SINGLELINE != 0 {
                rect.top + lh
            } else {
                rect.top
            };
        }
    };
    let text = match text {
        None if count > 0 => return (0, 0),
        None if count == 0 => return (lh, 0),
        None => {
            empty_rect(rect, flags);
            return (lh, 0);
        }
        Some(t) => t,
    };
    if count == 0 {
        return (lh, 0);
    }
    if text.is_empty() {
        empty_rect(rect, flags);
        return (lh, 0);
    }
    // A mapping mode whose y runs up lays the lines out downwards from
    // the top all the same.
    let dc = gdi32::gdi(cpu).dc(hdc).cloned().unwrap_or_default();
    let invert = (dc.attrs.window_ext.1 > 0) != (dc.attrs.viewport_ext.1 > 0);
    let (lmargin, rmargin, tab_length) = params.unwrap_or((0, 0, 0));
    let mut x = rect.left;
    if flags & (DT_CENTER | DT_RIGHT) == 0 {
        x += lmargin;
    }
    let width = rect.right - rect.left - lmargin - rmargin;
    let tab = if flags & DT_EXPANDTABS != 0 {
        let stops = if flags & DT_TABSTOP != 0 && params.is_some() {
            tab_length
        } else if flags & DT_TABSTOP != 0 {
            ((flags >> 8) & 0xFF) as i32
        } else {
            8
        };
        m.average_width * stops.max(1)
    } else {
        0
    };
    if flags & DT_CALCRECT != 0 {
        flags |= DT_NOCLIP;
    }
    let mut y = rect.top;
    let mut max_width = 0;
    let mut pos = 0;
    let mut drawn = 0u32;
    loop {
        let last = flags & DT_NOCLIP == 0
            && if invert {
                y - lh < rect.bottom
            } else {
                y + lh > rect.bottom
            };
        let before = pos;
        let line = next_line(cpu, hdc, &text, &mut pos, flags, width, tab);
        let lx = if flags & DT_CENTER != 0 {
            (rect.left + rect.right - line.width) / 2
        } else if flags & DT_RIGHT != 0 {
            rect.right - line.width
        } else {
            x
        };
        let mut ly = y;
        if flags & DT_SINGLELINE != 0 {
            if flags & DT_VCENTER != 0 {
                ly = rect.top + (rect.bottom - rect.top) / 2 - lh / 2;
            } else if flags & DT_BOTTOM != 0 {
                ly = rect.bottom - lh;
            }
        }
        if flags & DT_CALCRECT == 0 {
            draw_line(cpu, hdc, &line, (lx, ly), flags, *rect, tab, m.ascent);
        } else {
            max_width = max_width.max(line.width);
        }
        y += if invert { -lh } else { lh };
        drawn += line.chars.len() as u32;
        if pos >= text.len() || last || pos == before {
            break;
        }
    }
    if flags & DT_CALCRECT != 0 {
        rect.right = rect.left + max_width + lmargin + rmargin;
        rect.bottom = y;
    }
    (y - rect.top, drawn)
}

/// Draw `text` in `rect` of the DC by DrawTextA's `flags`, for USER's
/// own painting: the height it drew.
pub fn draw_text_bytes(cpu: &mut Cpu, hdc: u32, text: &[u8], rect: &mut Rect, flags: u32) -> i32 {
    draw_text_core(
        cpu,
        hdc,
        Some(text.to_vec()),
        text.len() as i32,
        rect,
        flags,
        None,
    )
    .0
}

/// The text DrawTextA was given: `count` bytes, or with -1 to its 0.
fn text_arg(cpu: &mut Cpu, at: u32, count: i32) -> Option<Option<Vec<u8>>> {
    if at == 0 {
        return Some(None);
    }
    if count < 0 {
        return Some(Some(bytes_at(cpu, at)?));
    }
    if !cpu.bus.guest_probe(at, count as usize, false) {
        return None;
    }
    let mut b = vec![0u8; count as usize];
    cpu.bus.guest_read_bytes(at, &mut b);
    (!cpu.bus.guest_faulted()).then_some(Some(b))
}

/// DrawTextA(hdc, text, count, rect, flags).
pub fn draw_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    draw_text_ex(cpu, &[args[0], args[1], args[2], args[3], args[4], 0])
}

/// DrawTextExA(hdc, text, count, rect, flags, params).
pub fn draw_text_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, at, count, rect_at, flags, dtp] = args.try_into().unwrap();
    let count = count as i32;
    let params = if dtp != 0 {
        let w = read_words(cpu, dtp, 5);
        if w[0] != 20 {
            return Some(0);
        }
        Some((w[2] as i32, w[3] as i32, w[1] as i32))
    } else {
        None
    };
    let text = text_arg(cpu, at, count)?;
    let mut rect = Rect::read(cpu, rect_at);
    let (height, drawn) = draw_text_core(cpu, hdc, text, count, &mut rect, flags, params);
    if flags & DT_CALCRECT != 0 {
        rect.write(cpu, rect_at);
    }
    if dtp != 0 && height != 0 {
        cpu.bus.guest_write_32(dtp + 16, drawn);
    }
    Some(height as u32)
}

/// TabbedTextOutA's and GetTabbedTextExtentA's work: the width and
/// height of the text with its tabs at the tab stops, from `origin`.
#[allow(clippy::too_many_arguments)]
pub fn tabbed(
    cpu: &mut Cpu,
    hdc: u32,
    (mut x, y): (i32, i32),
    text: &[u8],
    stops: &[i32],
    origin: i32,
    draw: bool,
) -> u32 {
    let start = x;
    let (mut stops, default) = match stops.len() {
        0 => (
            &[][..],
            8 * font::metrics(cpu, hdc).map_or(0, |m| m.average_width),
        ),
        1 => (&[][..], stops[0]),
        _ => (
            stops,
            8 * font::metrics(cpu, hdc).map_or(0, |m| m.average_width),
        ),
    };
    let mut height = font::metrics(cpu, hdc).map_or(0, |m| m.height);
    let mut rest = text;
    let opaque = gdi32::gdi(cpu)
        .dc(hdc)
        .is_some_and(|d| d.attrs.bk_mode == gdi32::dc::OPAQUE);
    while !rest.is_empty() {
        let mut x0 = x;
        let tabs = rest.iter().take_while(|&&c| c == b'\t').count();
        let len = rest[tabs..].iter().take_while(|&&c| c != b'\t').count();
        let seg = &rest[tabs..tabs + len];
        let (cx, cy) = font::text_extent(cpu, hdc, seg).unwrap_or((0, 0));
        height = cy;
        if tabs > 0 {
            let i = tabs;
            let mut placed = false;
            while stops.len() >= i {
                let p = stops[0];
                if origin + p.abs() > x {
                    let stop = stops[i - 1];
                    if stop >= 0 {
                        x0 = origin + stop;
                        x = x0 + cx;
                        placed = true;
                        break;
                    } else if origin - stop - cx > x {
                        x = origin - stop;
                        x0 = x - cx;
                        placed = true;
                        break;
                    }
                }
                stops = &stops[1..];
            }
            if !placed && stops.len() < i {
                if default > 0 {
                    x0 = origin + ((x - origin) / default + i as i32) * default;
                    x = x0 + cx;
                } else if default < 0 {
                    x = origin + ((x - origin + cx) / -default + i as i32) * -default;
                    x0 = x - cx;
                }
            }
        } else {
            x += cx;
        }
        if draw {
            let r = Rect::new(x0, y, x, y + cy);
            let options = if opaque { ETO_OPAQUE } else { 0 };
            font::draw_text(cpu, hdc, (x0, y), options, Some(r), seg, None);
        }
        rest = &rest[tabs + len..];
    }
    super::make_long(x - start, height)
}

fn read_stops(cpu: &mut Cpu, count: u32, at: u32) -> Vec<i32> {
    if at == 0 || count as i32 <= 0 {
        return Vec::new();
    }
    read_words(cpu, at, count.min(0x1000) as usize)
        .into_iter()
        .map(|v| v as i32)
        .collect()
}

/// TabbedTextOutA(hdc, x, y, text, count, stops, positions, origin).
pub fn tabbed_text_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, x, y, at, count, n, stops, origin] = args.try_into().unwrap();
    let text = text_arg(cpu, at, count as i32)?.unwrap_or_default();
    let stops = read_stops(cpu, n, stops);
    Some(tabbed(
        cpu,
        hdc,
        (x as i32, y as i32),
        &text,
        &stops,
        origin as i32,
        true,
    ))
}

/// GetTabbedTextExtentA(hdc, text, count, stops, positions).
pub fn get_tabbed_text_extent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, at, count, n, stops] = args.try_into().unwrap();
    let text = text_arg(cpu, at, count as i32)?.unwrap_or_default();
    let stops = read_stops(cpu, n, stops);
    Some(tabbed(cpu, hdc, (0, 0), &text, &stops, 0, false))
}

/// Draw `text` at (`x`, `y`) grayed, as a disabled control's text: in
/// the gray text color.
fn draw_gray(cpu: &mut Cpu, hdc: u32, (x, y): (i32, i32), text: &[u8], prefix: bool) {
    let gray = user(cpu).color(super::sysparams::COLOR_GRAYTEXT);
    let old = gdi32::dc::with(cpu, hdc, |d| {
        std::mem::replace(&mut d.attrs.text_color, gray)
    });
    let mode = gdi32::dc::with(cpu, hdc, |d| {
        std::mem::replace(&mut d.attrs.bk_mode, gdi32::dc::TRANSPARENT)
    });
    let mut r = Rect::new(x, y, x + 0x4000, y + 0x4000);
    let flags = DT_NOCLIP | DT_SINGLELINE | if prefix { 0 } else { DT_NOPREFIX };
    draw_text_core(
        cpu,
        hdc,
        Some(text.to_vec()),
        text.len() as i32,
        &mut r,
        flags,
        None,
    );
    gdi32::dc::with(cpu, hdc, |d| {
        if let Some(c) = old {
            d.attrs.text_color = c;
        }
        if let Some(m) = mode {
            d.attrs.bk_mode = m;
        }
    });
}

/// The kinds of the text tasks.
const GRAY_STRING: u32 = 0;
const DRAW_STATE: u32 = 1;

// The variables of a GrayStringA task with an output function.
const GS_PROC: usize = 1;
const GS_MEM: usize = 2;
const GS_DATA: usize = 3;
const GS_COUNT: usize = 4;
const GS_HDC: usize = 5;
const GS_BRUSH: usize = 6;
const GS_X: usize = 7;
const GS_Y: usize = 8;
const GS_CX: usize = 9;
const GS_CY: usize = 10;
const GS_BITMAP: usize = 11;
const GS_OLD_BITMAP: usize = 12;
const GS_OLD_FONT: usize = 13;

// The variables of a DrawStateA task for DST_COMPLEX.
const DS_X: usize = 7;
const DS_Y: usize = 8;

const WHITENESS: u32 = 0x00FF_0062;
/// D | P: a pattern's white pixels made white.
const DPO: u32 = 0x00FA_0089;
/// ((D ^ P) & S) ^ D: the pattern where the source is set, the
/// destination elsewhere.
const DSPDXAX: u32 = 0x00E2_0746;

/// GrayStringA(hdc, brush, proc, data, count, x, y, cx, cy).
///
/// With an output function, as Windows and Wine's TEXT_GrayString do: the
/// function draws on a memory DC with a monochrome bitmap of `cx` by
/// `cy`, black on white in the DC's font, from (0, 0); every other pixel
/// of what it drew is taken out, and the rest is painted at (`x`, `y`)
/// on the DC with `brush`, or the DC's brush for 0. Age of Empires II's
/// setup draws its disabled buttons' labels this way (#2839).
pub fn gray_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, brush, proc, data, count, x, y, cx, cy] = args.try_into().unwrap();
    if proc == 0 {
        let Some(text) = text_arg(cpu, data, if count == 0 { -1 } else { count as i32 })? else {
            return Some(FALSE);
        };
        draw_gray(cpu, hdc, (x as i32, y as i32), &text, false);
        return Some(TRUE);
    }
    if gdi32::gdi(cpu).dc(hdc).is_none() {
        return Some(FALSE);
    }
    // With no count, the function gets the length of the string `data`
    // points to, as Wine's GrayStringA works it out.
    let count = if count == 0 {
        string_length(cpu, data)
    } else {
        count
    };
    let (mut cx, mut cy) = (cx as i32, cy as i32);
    if cx <= 0 || cy <= 0 {
        // The size of the text `data` holds, as Wine measures it.
        let len = if count == 0 { -1 } else { count as i32 };
        let size = text_arg(cpu, data, len)?.and_then(|t| font::text_extent(cpu, hdc, &t));
        let Some((w, h)) = size else {
            return Some(FALSE);
        };
        if cx <= 0 {
            cx = w;
        }
        if cy <= 0 {
            cy = h;
        }
    }
    if cx <= 0 || cy <= 0 {
        return Some(FALSE);
    }
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[hdc]).filter(|&m| m != 0) else {
        return Some(FALSE);
    };
    let bitmap = gdi32::bitmap::new_ddb_with(cpu, cx, cy, 1, &[]);
    let old_bitmap = gdi32::dc::select_object(cpu, &[mem, bitmap]).unwrap_or(0);
    gdi32::draw::pat_blt(cpu, &[mem, 0, 0, cx as u32, cy as u32, WHITENESS]);
    gdi32::dc::set_text_color(cpu, &[mem, 0x00_0000]);
    gdi32::dc::set_bk_color(cpu, &[mem, 0xFF_FFFF]);
    let font = gdi32::get_current_object(cpu, &[hdc, gdi32::OBJ_FONT]).unwrap_or(0);
    let old_font = gdi32::dc::select_object(cpu, &[mem, font]).unwrap_or(0);
    let mut vars = vec![0; GS_OLD_FONT + 1];
    vars[0] = GRAY_STRING;
    vars[GS_PROC] = proc;
    vars[GS_MEM] = mem;
    vars[GS_DATA] = data;
    vars[GS_COUNT] = count;
    vars[GS_HDC] = hdc;
    vars[GS_BRUSH] = brush;
    vars[GS_X] = x;
    vars[GS_Y] = y;
    vars[GS_CX] = cx as u32;
    vars[GS_CY] = cy as u32;
    vars[GS_BITMAP] = bitmap;
    vars[GS_OLD_BITMAP] = old_bitmap;
    vars[GS_OLD_FONT] = old_font;
    task::start(cpu, TASK_TEXT, vars, 0)
}

/// The length of the string at `at`, or 0 where there is none: `data`
/// may be the program's own value, which GrayStringA passes on.
fn string_length(cpu: &mut Cpu, at: u32) -> u32 {
    if at == 0 {
        return 0;
    }
    match bytes_at(cpu, at) {
        Some(bytes) => bytes.len() as u32,
        None => {
            cpu.bus.guest_fault = None;
            0
        }
    }
}

/// The output function of GrayStringA has drawn on the memory DC: gray
/// what it drew, paint it on the DC and let the memory DC go. What the
/// function returned.
fn gray_string_done(cpu: &mut Cpu, t: &Task, value: u32) -> u32 {
    let [mem, hdc, brush] = [t.var(GS_MEM), t.var(GS_HDC), t.var(GS_BRUSH)];
    let [x, y, cx, cy] = [t.var(GS_X), t.var(GS_Y), t.var(GS_CX), t.var(GS_CY)];
    gdi32::dc::select_object(cpu, &[mem, t.var(GS_OLD_FONT)]);
    // Every other pixel white, in a checkerboard: Windows' 50% gray
    // brush, the one scroll bars' tracks take, which is GDI's own.
    let checker = super::sysparams::gray_brush(cpu);
    let old = gdi32::dc::select_object(cpu, &[mem, checker]).unwrap_or(0);
    gdi32::draw::pat_blt(cpu, &[mem, 0, 0, cx, cy, DPO]);
    gdi32::dc::select_object(cpu, &[mem, old]);
    // The black pixels, the text, become the source's set bits.
    let old_brush = (brush != 0).then(|| gdi32::dc::select_object(cpu, &[hdc, brush]));
    let fg = gdi32::dc::set_text_color(cpu, &[hdc, 0xFF_FFFF]).unwrap_or(0);
    let bg = gdi32::dc::set_bk_color(cpu, &[hdc, 0x00_0000]).unwrap_or(0);
    gdi32::draw::bit_blt(cpu, &[hdc, x, y, cx, cy, mem, 0, 0, DSPDXAX]);
    gdi32::dc::set_text_color(cpu, &[hdc, fg]);
    gdi32::dc::set_bk_color(cpu, &[hdc, bg]);
    if let Some(Some(old)) = old_brush {
        gdi32::dc::select_object(cpu, &[hdc, old]);
    }
    gdi32::dc::select_object(cpu, &[mem, t.var(GS_OLD_BITMAP)]);
    // DeleteObject, which also takes a bitmap out of Windows 3.1's GDI
    // heap for a Win16 program (`gdi32::free`).
    gdi32::delete_object(cpu, &[t.var(GS_BITMAP)]);
    gdi32::dc::delete_dc(cpu, &[mem]);
    (value != 0) as u32
}

/// The text tasks' steps: a callback that draws.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match (t.var(0), t.step) {
        (GRAY_STRING, 0) => Next::call(
            t.var(GS_PROC),
            &[t.var(GS_MEM), t.var(GS_DATA), t.var(GS_COUNT)],
            1,
        ),
        // A call from a state saved by a build whose function drew on
        // the DC itself: nothing to paint or let go.
        (GRAY_STRING, _) if t.vars.len() <= GS_OLD_FONT => Next::Done((value != 0) as u32),
        (GRAY_STRING, _) => Next::Done(gray_string_done(cpu, t, value)),
        (DRAW_STATE, 0) => {
            // The function draws from (0, 0): the DC's origin moves to
            // (x, y) while it runs, as Wine's UITOOLS_DrawStateJam does.
            let (x, y) = (t.var(DS_X), t.var(DS_Y));
            gdi32::dc::offset_viewport_org_ex(cpu, &[t.var(2), x, y, 0]);
            Next::call(
                t.var(1),
                &[t.var(2), t.var(3), t.var(4), t.var(5), t.var(6)],
                1,
            )
        }
        (DRAW_STATE, _) => {
            let (x, y) = (t.var(DS_X) as i32, t.var(DS_Y) as i32);
            gdi32::dc::offset_viewport_org_ex(cpu, &[t.var(2), (-x) as u32, (-y) as u32, 0]);
            Next::Done((value != 0) as u32)
        }
        _ => Next::Done((value != 0) as u32),
    }
}

const DST_COMPLEX: u32 = 0;
const DST_TEXT: u32 = 1;
const DST_PREFIXTEXT: u32 = 2;
const DST_ICON: u32 = 3;
const DST_BITMAP: u32 = 4;
const DSS_DISABLED: u32 = 0x20;

/// DrawStateA(hdc, brush, proc, lparam, wparam, x, y, cx, cy, flags).
pub fn draw_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, _brush, proc, lp, wp, x, y, cx, cy, flags] = args.try_into().unwrap();
    let (x, y) = (x as i32, y as i32);
    match flags & 0xF {
        DST_TEXT | DST_PREFIXTEXT => {
            if lp == 0 {
                return Some(FALSE);
            }
            let text = text_arg(cpu, lp, if wp == 0 { -1 } else { wp as i32 })?.unwrap_or_default();
            let prefix = flags & 0xF == DST_PREFIXTEXT;
            if flags & DSS_DISABLED != 0 {
                draw_gray(cpu, hdc, (x, y), &text, prefix);
            } else {
                let mut r = Rect::new(x, y, x + 0x4000, y + 0x4000);
                let f = DT_NOCLIP | DT_SINGLELINE | if prefix { 0 } else { DT_NOPREFIX };
                draw_text_core(
                    cpu,
                    hdc,
                    Some(text.clone()),
                    text.len() as i32,
                    &mut r,
                    f,
                    None,
                );
            }
            Some(TRUE)
        }
        DST_ICON => {
            let args = [hdc, x as u32, y as u32, lp, cx, cy, 0, 0, 3];
            super::paint::draw_icon_ex(cpu, &args)
        }
        DST_BITMAP => Some(draw_bitmap(cpu, hdc, lp, (x, y), (cx as i32, cy as i32)) as u32),
        DST_COMPLEX if proc != 0 => task::start(
            cpu,
            TASK_TEXT,
            vec![DRAW_STATE, proc, hdc, lp, wp, cx, cy, x as u32, y as u32],
            0,
        ),
        _ => Some(FALSE),
    }
}

/// Draw the bitmap `bitmap` at (`x`, `y`) on the DC: `size` of it, or
/// all of it for 0.
pub fn draw_bitmap(
    cpu: &mut Cpu,
    hdc: u32,
    bitmap: u32,
    (x, y): (i32, i32),
    size: (i32, i32),
) -> bool {
    let Some(b) = gdi32::gdi(cpu).bitmap(bitmap).map(|b| (b.width, b.height)) else {
        return false;
    };
    let (w, h) = if size.0 == 0 || size.1 == 0 { b } else { size };
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[hdc]) else {
        return false;
    };
    let old = gdi32::dc::select_object(cpu, &[mem, bitmap]).unwrap_or(0);
    let args = [
        hdc,
        x as u32,
        y as u32,
        w as u32,
        h as u32,
        mem,
        0,
        0,
        0x00CC_0020,
    ];
    gdi32::draw::bit_blt(cpu, &args);
    if old != 0 {
        gdi32::dc::select_object(cpu, &[mem, old]);
    }
    gdi32::dc::delete_dc(cpu, &[mem]);
    true
}

// wsprintfA.

/// The most wsprintfA writes, with its 0.
const WSPRINTF_MAX: usize = 1024;

/// Format `format` with the arguments at `args`, as wsprintfA (or
/// wsprintfW, `wide`) does: its characters, without the 0.
fn wsprintf_core(cpu: &mut Cpu, format: &[u16], mut args: u32, wide: bool) -> Option<Vec<u16>> {
    let acp = nls::ansi(cpu);
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    let mut next_arg = |cpu: &mut Cpu| {
        let v = cpu.bus.guest_read_32(args);
        args += 4;
        v
    };
    while i < format.len() && out.len() < WSPRINTF_MAX - 1 {
        let c = format[i];
        i += 1;
        if c != b'%' as u16 {
            out.push(c);
            continue;
        }
        if format.get(i) == Some(&(b'%' as u16)) {
            out.push(c);
            i += 1;
            continue;
        }
        let (mut left, mut zero, mut hex_prefix) = (false, false, false);
        while let Some(&f) = format.get(i) {
            match f {
                0x2D => left = true,
                0x23 => hex_prefix = true,
                0x30 => zero = true,
                _ => break,
            }
            i += 1;
        }
        // A width or precision past what the output holds pads no more
        // than it can.
        let mut width = 0usize;
        while let Some(&d) = format.get(i).filter(|&&d| (0x30..=0x39).contains(&d)) {
            width = (width * 10 + (d - 0x30) as usize).min(WSPRINTF_MAX);
            i += 1;
        }
        let mut precision = None;
        if format.get(i) == Some(&0x2E) {
            i += 1;
            let mut p = 0usize;
            while let Some(&d) = format.get(i).filter(|&&d| (0x30..=0x39).contains(&d)) {
                p = (p * 10 + (d - 0x30) as usize).min(WSPRINTF_MAX);
                i += 1;
            }
            precision = Some(p);
        }
        // The size: 'l' and 'w' make characters and strings wide, 'h'
        // narrow; numbers are 32 bits in any case.
        let mut wide_arg = wide;
        match format.get(i) {
            Some(0x6C | 0x77) => {
                wide_arg = true;
                i += 1;
            }
            Some(0x68) => {
                wide_arg = false;
                i += 1;
            }
            _ => {}
        }
        let Some(&t) = format.get(i) else {
            break;
        };
        i += 1;
        let mut number = false;
        // The 0x of %#x, which the width doesn't count: Windows pads the
        // digits to it, and puts the 0x before them ("%#04x" of 0x409
        // is "0x0409", as InstallShield's LANG.DAT names its sections).
        let mut prefix = 0;
        let mut text: Vec<u16> = match t as u8 {
            b'c' => vec![char_arg(acp, next_arg(cpu), wide_arg)],
            b'C' => vec![char_arg(acp, next_arg(cpu), !wide_arg)],
            b's' => {
                let at = next_arg(cpu);
                string_arg(cpu, at, wide_arg)?
            }
            b'S' => {
                let at = next_arg(cpu);
                string_arg(cpu, at, !wide_arg)?
            }
            b'd' | b'i' | b'u' | b'x' | b'X' => {
                number = true;
                let v = next_arg(cpu);
                let mut s = match t as u8 {
                    b'd' | b'i' => (v as i32).unsigned_abs().to_string(),
                    b'u' => v.to_string(),
                    b'x' => format!("{:x}", v),
                    _ => format!("{:X}", v),
                };
                if let Some(p) = precision.filter(|&p| p > s.len()) {
                    s = "0".repeat(p - s.len()) + &s;
                }
                if hex_prefix && matches!(t as u8, b'x' | b'X') {
                    s.insert_str(0, if t == b'x' as u16 { "0x" } else { "0X" });
                    prefix = 2;
                }
                if matches!(t as u8, b'd' | b'i') && (v as i32) < 0 {
                    s.insert(0, '-');
                }
                s.encode_utf16().collect()
            }
            _ => vec![t],
        };
        if !number && let Some(p) = precision {
            text.truncate(p);
        }
        if text.len() - prefix < width {
            let pad = width - (text.len() - prefix);
            if left {
                text.extend(std::iter::repeat_n(b' ' as u16, pad));
            } else if zero && number {
                // The zeros go after a minus sign or the 0x.
                let at = prefix + (text.first() == Some(&(b'-' as u16))) as usize;
                text.splice(at..at, std::iter::repeat_n(b'0' as u16, pad));
            } else {
                text.splice(0..0, std::iter::repeat_n(b' ' as u16, pad));
            }
        }
        out.extend(text);
    }
    out.truncate(WSPRINTF_MAX - 1);
    Some(out)
}

fn char_arg(acp: CodePage, v: u32, wide: bool) -> u16 {
    if wide { v as u16 } else { acp.char(v as u8) }
}

/// A %s argument's characters: "(null)" for a null pointer.
fn string_arg(cpu: &mut Cpu, at: u32, wide: bool) -> Option<Vec<u16>> {
    if at == 0 {
        return Some("(null)".encode_utf16().collect());
    }
    if wide {
        let mut out = Vec::new();
        let mut p = at;
        loop {
            let c = cpu.bus.guest_read_16(p);
            if cpu.bus.guest_faulted() {
                return None;
            }
            if c == 0 || out.len() >= WSPRINTF_MAX {
                break;
            }
            out.push(c);
            p += 2;
        }
        Some(out)
    } else {
        let acp = nls::ansi(cpu);
        Some(acp.decode(&bytes_at(cpu, at)?))
    }
}

/// Write the ANSI result of wsprintfA to `buffer`: its length.
fn put_ansi(cpu: &mut Cpu, buffer: u32, text: &[u16]) -> u32 {
    let mut b = nls::ansi(cpu).encode(text);
    let n = b.len() as u32;
    b.push(0);
    cpu.bus.guest_write_bytes(buffer, &b);
    n
}

fn put_wide(cpu: &mut Cpu, buffer: u32, text: &[u16]) -> u32 {
    let mut b: Vec<u8> = text.iter().flat_map(|c| c.to_le_bytes()).collect();
    b.extend([0, 0]);
    cpu.bus.guest_write_bytes(buffer, &b);
    text.len() as u32
}

fn ansi_format(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    let acp = nls::ansi(cpu);
    Some(acp.decode(&bytes_at(cpu, at)?))
}

/// wsprintfA(buffer, format, ...): cdecl, the arguments on the stack.
pub fn wsprintf(cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    let sp = cpu.esp();
    let buffer = cpu.bus.guest_read_32(sp + 4);
    let format = cpu.bus.guest_read_32(sp + 8);
    let format = ansi_format(cpu, format)?;
    let text = wsprintf_core(cpu, &format, sp + 12, false)?;
    Some(put_ansi(cpu, buffer, &text))
}

/// wvsprintfA(buffer, format, args).
pub fn wvsprintf(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let format = ansi_format(cpu, args[1])?;
    let text = wsprintf_core(cpu, &format, args[2], false)?;
    Some(put_ansi(cpu, args[0], &text))
}

fn wide_format(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    string_arg(cpu, at, true)
}

/// wsprintfW(buffer, format, ...).
pub fn wsprintf_w(cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    let sp = cpu.esp();
    let buffer = cpu.bus.guest_read_32(sp + 4);
    let format = cpu.bus.guest_read_32(sp + 8);
    let format = wide_format(cpu, format)?;
    let text = wsprintf_core(cpu, &format, sp + 12, true)?;
    Some(put_wide(cpu, buffer, &text))
}

/// wvsprintfW(buffer, format, args).
pub fn wvsprintf_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let format = wide_format(cpu, args[1])?;
    let text = wsprintf_core(cpu, &format, args[2], true)?;
    Some(put_wide(cpu, args[0], &text))
}

// The character functions.

/// The character of the byte `b` of the code page `page`.
fn ansi_char(page: CodePage, b: u8) -> char {
    char::from_u32(page.char(b) as u32).unwrap_or('?')
}

/// The byte of the upper or lower case of the character `b` of the code
/// page `page` (the system's ANSI one), or `b` itself when it has none in
/// the code page. A lead byte of a double-byte code page stays as it is:
/// alone it stands for the default character, which is '?' in code pages
/// 936, 949 and 950 and would come back as 3Fh.
pub(crate) fn ansi_case(page: CodePage, b: u8, upper: bool) -> u8 {
    if page.is_lead(b) {
        return b;
    }
    let c = ansi_char(page, b);
    let mapped: Vec<char> = if upper {
        c.to_uppercase().collect()
    } else {
        c.to_lowercase().collect()
    };
    match mapped[..] {
        [m] if (m as u32) < 0x1_0000 => page.byte(m as u16).unwrap_or(b),
        _ => b,
    }
}

fn wide_case(c: u16, upper: bool) -> u16 {
    let Some(ch) = char::from_u32(c as u32) else {
        return c;
    };
    let mapped: Vec<char> = if upper {
        ch.to_uppercase().collect()
    } else {
        ch.to_lowercase().collect()
    };
    match mapped[..] {
        [m] if (m as u32) < 0x1_0000 => m as u16,
        _ => c,
    }
}

/// The text `bytes` of the code page `page` in upper or lower case: each
/// single byte as `ansi_case` gives it, and each double-byte character
/// of an East Asian code page as it was, as Windows leaves them, so
/// that a trail byte that is a letter's stays as it is.
pub(crate) fn ansi_case_text(page: CodePage, bytes: &[u8], upper: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if page.is_lead(bytes[i]) && i + 1 < bytes.len() {
            out.extend_from_slice(&bytes[i..i + 2]);
            i += 2;
        } else {
            out.push(ansi_case(page, bytes[i], upper));
            i += 1;
        }
    }
    out
}

/// CharUpperA and CharLowerA: a character in the low word, or a string
/// changed where it is.
fn case_a(cpu: &mut Cpu, at: u32, upper: bool) -> Option<u32> {
    let acp = nls::ansi(cpu);
    if at < 0x1_0000 {
        return Some(ansi_case(acp, at as u8, upper) as u32);
    }
    let bytes = bytes_at(cpu, at)?;
    let new = ansi_case_text(acp, &bytes, upper);
    cpu.bus.guest_write_bytes(at, &new);
    Some(at)
}

pub fn char_upper(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_a(cpu, args[0], true)
}

pub fn char_lower(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_a(cpu, args[0], false)
}

fn case_buff_a(cpu: &mut Cpu, at: u32, len: u32, upper: bool) -> Option<u32> {
    if at == 0 {
        return Some(0);
    }
    if !cpu.bus.guest_probe(at, len as usize, true) {
        return None;
    }
    let mut b = vec![0u8; len as usize];
    cpu.bus.guest_read_bytes(at, &mut b);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let acp = nls::ansi(cpu);
    let new = ansi_case_text(acp, &b, upper);
    cpu.bus.guest_write_bytes(at, &new);
    Some(len)
}

pub fn char_upper_buff(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_buff_a(cpu, args[0], args[1], true)
}

pub fn char_lower_buff(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_buff_a(cpu, args[0], args[1], false)
}

fn case_w(cpu: &mut Cpu, at: u32, upper: bool) -> Option<u32> {
    if at < 0x1_0000 {
        return Some(wide_case(at as u16, upper) as u32);
    }
    let mut p = at;
    loop {
        let c = cpu.bus.guest_read_16(p);
        if cpu.bus.guest_faulted() {
            return None;
        }
        if c == 0 {
            break;
        }
        cpu.bus.guest_write_16(p, wide_case(c, upper));
        p += 2;
    }
    Some(at)
}

pub fn char_upper_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_w(cpu, args[0], true)
}

pub fn char_lower_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_w(cpu, args[0], false)
}

fn case_buff_w(cpu: &mut Cpu, at: u32, len: u32, upper: bool) -> Option<u32> {
    if at == 0 {
        return Some(0);
    }
    if !cpu
        .bus
        .guest_probe(at, (len as usize).saturating_mul(2), true)
    {
        return None;
    }
    for i in 0..len {
        let p = at.wrapping_add(i.wrapping_mul(2));
        let c = cpu.bus.guest_read_16(p);
        cpu.bus.guest_write_16(p, wide_case(c, upper));
    }
    (!cpu.bus.guest_faulted()).then_some(len)
}

pub fn char_upper_buff_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_buff_w(cpu, args[0], args[1], true)
}

pub fn char_lower_buff_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    case_buff_w(cpu, args[0], args[1], false)
}

/// CharNextA(p): the next character of the system's ANSI code page, or
/// `p` at the string's end. A lead byte and its trail byte are one
/// character, but a lead byte before the end is one by itself.
pub fn char_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let page = nls::ansi(cpu);
    Some(next_char(cpu, page, args[0]))
}

/// CharPrevA(start, p): the character before `p`, or `start`.
pub fn char_prev(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let page = nls::ansi(cpu);
    Some(prev_char(cpu, page, args[0], args[1]))
}

/// CharNextExA(codepage, p, flags): CharNextA in the code page.
pub fn char_next_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let page = ex_page(cpu, args[0]);
    Some(next_char(cpu, page, args[1]))
}

/// CharPrevExA(codepage, start, p, flags): CharPrevA in the code page.
pub fn char_prev_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let page = ex_page(cpu, args[0]);
    Some(prev_char(cpu, page, args[1], args[2]))
}

/// The code page of CharNextExA and CharPrevExA. Windows asks
/// IsDBCSLeadByteEx, which finds no lead byte in a code page it doesn't
/// know, so such a code page steps one byte at a time, as a single-byte
/// one does.
fn ex_page(cpu: &Cpu, number: u32) -> CodePage {
    nls::code_page(cpu, number).unwrap_or(CodePage::WESTERN)
}

/// The character after the one at `p` in `page`, or `p` at the end.
fn next_char(cpu: &mut Cpu, page: nls::CodePage, p: u32) -> u32 {
    let c = cpu.bus.guest_read_8(p);
    if c == 0 {
        return p;
    }
    if page.is_lead(c) && cpu.bus.guest_read_8(p.wrapping_add(1)) != 0 {
        return p.wrapping_add(2);
    }
    p.wrapping_add(1)
}

/// The start of the character before `p` in the text from `start`, or
/// `start`. In a double-byte code page only a walk from `start` tells
/// where the characters begin, as Windows walks.
fn prev_char(cpu: &mut Cpu, page: nls::CodePage, start: u32, p: u32) -> u32 {
    if p <= start {
        return start;
    }
    if page.dbcs().is_none() {
        return p - 1;
    }
    let mut at = start;
    loop {
        let next = next_char(cpu, page, at);
        if next >= p || next == at {
            return at;
        }
        at = next;
    }
}

pub fn char_next_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let p = args[0];
    let c = cpu.bus.guest_read_16(p);
    Some(if c != 0 { p + 2 } else { p })
}

pub fn char_prev_w(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (start, p) = (args[0], args[1]);
    Some(if p > start { p - 2 } else { start })
}

/// IsCharAlphaA and the like: the character of the system's ANSI code
/// page.
fn test_a(cpu: &Cpu, args: &[u32], f: fn(char) -> bool) -> Option<u32> {
    Some(f(ansi_char(nls::ansi(cpu), args[0] as u8)) as u32)
}

fn test_w(args: &[u32], f: fn(char) -> bool) -> Option<u32> {
    Some(char::from_u32(args[0] & 0xFFFF).is_some_and(f) as u32)
}

pub fn is_char_alpha(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_a(cpu, args, char::is_alphabetic)
}

pub fn is_char_alpha_numeric(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_a(cpu, args, char::is_alphanumeric)
}

pub fn is_char_upper(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_a(cpu, args, char::is_uppercase)
}

pub fn is_char_lower(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_a(cpu, args, char::is_lowercase)
}

pub fn is_char_alpha_w(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_w(args, char::is_alphabetic)
}

pub fn is_char_alpha_numeric_w(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_w(args, char::is_alphanumeric)
}

pub fn is_char_upper_w(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_w(args, char::is_uppercase)
}

pub fn is_char_lower_w(_cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    test_w(args, char::is_lowercase)
}

fn convert(cpu: &mut Cpu, src: u32, dst: u32, len: Option<u32>, to_oem: bool) -> Option<u32> {
    if src == 0 || dst == 0 {
        return Some(FALSE);
    }
    let bytes = match len {
        Some(n) => {
            if !cpu.bus.guest_probe(src, n as usize, false) {
                return None;
            }
            let mut b = vec![0u8; n as usize];
            cpu.bus.guest_read_bytes(src, &mut b);
            b
        }
        None => {
            let mut b = bytes_at(cpu, src)?;
            b.push(0);
            b
        }
    };
    let (ansi, oem) = (nls::ansi(cpu), nls::oem(cpu));
    let (from, to) = if to_oem { (ansi, oem) } else { (oem, ansi) };
    // The East Asian Windows have one code page for both, whose double
    // bytes go across as they are.
    if from.number() == to.number() {
        cpu.bus.guest_write_bytes(dst, &bytes);
        return Some(TRUE);
    }
    let out: Vec<u8> = bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                b
            } else {
                // The nearest character `to` has: the letter without its
                // accent, or a question mark.
                to.best_fit(from.char(b)).unwrap_or(b'?')
            }
        })
        .collect();
    cpu.bus.guest_write_bytes(dst, &out);
    Some(TRUE)
}

/// CharToOemA(src, dst).
pub fn char_to_oem(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert(cpu, args[0], args[1], None, true)
}

/// OemToCharA(src, dst).
pub fn oem_to_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert(cpu, args[0], args[1], None, false)
}

/// CharToOemBuffA(src, dst, len).
pub fn char_to_oem_buff(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert(cpu, args[0], args[1], Some(args[2]), true)
}

/// OemToCharBuffA(src, dst, len).
pub fn oem_to_char_buff(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    convert(cpu, args[0], args[1], Some(args[2]), false)
}

/// Write `text` to `at` as a nul-terminated string (for tests' helpers).
#[allow(dead_code)]
fn write_words_of(cpu: &mut Cpu, at: u32, words: &[u32]) {
    write_words(cpu, at, words);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_break_at_spaces() {
        // "aaa bbb": 5 characters fit, so the line keeps "aaa " and
        // the space is used up.
        assert_eq!(word_break(b"aaa bbb", 5, 0), (4, 4));
        // A word longer than the line goes whole.
        assert_eq!(word_break(b"aaaaaa bb", 3, 0), (6, 7));
        // An edit control breaks it.
        assert_eq!(word_break(b"aaaaaa bb", 3, DT_EDITCONTROL), (3, 3));
    }

    /// wsprintfA's output for `format` with the one argument `arg`.
    fn format_one(format: &str, arg: u32) -> String {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.guest_write_bytes(0x1000, &arg.to_le_bytes());
        let format: Vec<u16> = format.encode_utf16().collect();
        let out = wsprintf_core(&mut cpu, &format, 0x1000, false).unwrap();
        String::from_utf16(&out).unwrap()
    }

    #[test]
    fn the_hex_prefix_is_left_out_of_the_width() {
        // As InstallShield 5's setup names LANG.DAT's sections.
        assert_eq!(format_one("%#04x", 0x409), "0x0409");
        assert_eq!(format_one("%#04x", 9), "0x0009");
        assert_eq!(format_one("%#06X", 0xAB), "0X0000AB");
        assert_eq!(format_one("%#6x", 0x409), "   0x409");
        assert_eq!(format_one("%-#6x|", 0x409), "0x409   |");
        assert_eq!(format_one("%#x", 0x409), "0x409");
        assert_eq!(format_one("%04x", 0x9), "0009");
        assert_eq!(format_one("%05d", -42i32 as u32), "-0042");
    }

    /// Japanese text breaks between double-byte characters where it has
    /// no spaces, at the last place that fits, and at a space where one
    /// comes after the last double-byte character. One too wide for the
    /// line isn't split.
    #[test]
    fn east_asian_text_breaks_between_double_bytes() {
        let sjis = CodePage::by_number(932).unwrap();
        // あいう (82h A0h, 82h A2h, 82h A4h), then "ab cd".
        let text = [0x82, 0xA0, 0x82, 0xA2, 0x82, 0xA4, b'a', b'b', b' ', b'c', b'd'];
        let starts = char_starts(sjis, &text);
        assert_eq!(starts, [0, 2, 4, 6, 7, 8, 9, 10]);
        // あい fit, and half of う would: the break is after い.
        assert_eq!(dbcs_break(sjis, &text, &starts, 4), Some((4, 4)));
        // う and "a" fit: the break is after う, before the 'a'.
        assert_eq!(dbcs_break(sjis, &text, &starts, 7), Some((6, 6)));
        // Up to the space: it breaks there, as Windows breaks words.
        assert_eq!(dbcs_break(sjis, &text, &starts, 10), None);
        // Not even あ fits: it takes the line alone, both its bytes.
        assert_eq!(dbcs_break(sjis, &text, &starts, 0), Some((2, 2)));
        // A Western code page breaks at spaces alone.
        let w = CodePage::WESTERN;
        assert_eq!(dbcs_break(w, &text, &char_starts(w, &text), 4), None);
    }

    /// Shift-JIS's ャ (83h 61h) has an 'a' for its trail byte, and ソ
    /// (83h 5Ch) a backslash: both stay as they are.
    #[test]
    fn case_leaves_double_bytes_as_they_are() {
        let sjis = CodePage::by_number(932).unwrap();
        let text = [0x83, 0x61, b'a', 0x83, 0x5C, b'B'];
        assert_eq!(
            ansi_case_text(sjis, &text, true),
            [0x83, 0x61, b'A', 0x83, 0x5C, b'B']
        );
        assert_eq!(
            ansi_case_text(sjis, &text, false),
            [0x83, 0x61, b'a', 0x83, 0x5C, b'b']
        );
    }

    /// A lead byte alone, as CharUpperA's character or a buffer's last
    /// byte, stays as it is, though GBK's default character is '?'.
    #[test]
    fn case_leaves_a_lone_lead_byte() {
        let gbk = CodePage::by_number(936).unwrap();
        assert_eq!(ansi_case(gbk, 0xD6, true), 0xD6);
        assert_eq!(ansi_case_text(gbk, &[b'a', 0xD6], true), [b'A', 0xD6]);
    }

    #[test]
    fn ansi_case_maps_accented_letters() {
        let w = CodePage::WESTERN;
        assert_eq!(ansi_case(w, b'a', true), b'A');
        assert_eq!(ansi_case(w, 0xE9, true), 0xC9);
        assert_eq!(ansi_case(w, 0xFF, true), 0x9F);
        assert_eq!(ansi_case(w, b'1', true), b'1');
        // Cyrillic in code page 1251: я (FFh) and Я (DFh), ё (B8h) and Ё
        // (A8h).
        let cyrillic = CodePage::by_number(1251).unwrap();
        assert_eq!(ansi_case(cyrillic, 0xFF, true), 0xDF);
        assert_eq!(ansi_case(cyrillic, 0xA8, false), 0xB8);
    }

    /// The drawn characters and the underlined one's index, for `text`
    /// as one line with DT_SINGLELINE, or its first line without.
    fn scanned(page: CodePage, text: &[u8], flags: u32) -> (Vec<u8>, Option<usize>) {
        let s = scan_line(page, text, 0, flags);
        let underline = s.underlines.last().copied();
        assert!(s.underlines.len() <= 1, "{:?}", s.underlines);
        (s.chars, underline)
    }

    /// What Windows 98 SE draws for the prefixes of code page 932
    /// (fixtures/probe-jp-mnemonic-prefix, results-win98se-jp-86box.txt).
    #[test]
    fn japanese_prefixes_draw_as_windows_98_does() {
        let sjis = CodePage::by_number(932).unwrap();
        let one = |t: &[u8]| scanned(sjis, t, DT_SINGLELINE);
        // 1Eh underlines X, and 1Fh hides itself and the kana ｼ.
        assert_eq!(one(b"(\x1eX\x1f\xbc)"), (b"(X)".to_vec(), Some(1)));
        // 1Fh hides one byte: a double-byte character's lead byte, and
        // its trail byte is drawn.
        assert_eq!(one(b"A\x1f\x83\x65B"), (b"AeB".to_vec(), None));
        // 1Eh and '&' underline a lead byte.
        assert_eq!(one(b"A\x1e\x83\x65B"), (b"A\x83\x65B".to_vec(), Some(1)));
        assert_eq!(one(b"A&\x82\x82B"), (b"A\x82\x82B".to_vec(), Some(1)));
        // The last of several prefixes gives the underline.
        assert_eq!(one(b"&A\x1eB"), (b"AB".to_vec(), Some(1)));
        assert_eq!(one(b"\x1eA&B"), (b"AB".to_vec(), Some(1)));
        assert_eq!(one(b"A\x1e\x1eXB"), (b"AXB".to_vec(), Some(1)));
        // A prefix before 1Fh underlines what comes after the hidden byte.
        assert_eq!(one(b"A&\x1fXB"), (b"AB".to_vec(), Some(1)));
        // 1Fh hides an '&' or another 1Fh.
        assert_eq!(one(b"A\x1f&XB"), (b"AXB".to_vec(), None));
        assert_eq!(one(b"A\x1f\x1fXB"), (b"AXB".to_vec(), None));
        // A trailing 1Fh hides the character before it, a trailing 1Eh
        // or '&' underlines the place after the text.
        assert_eq!(one(b"AB\x1f"), (b"A".to_vec(), None));
        assert_eq!(one(b"ABC\x1f"), (b"AB".to_vec(), None));
        assert_eq!(one(b"\x1f"), (Vec::new(), None));
        assert_eq!(one(b"AB\x1e"), (b"AB".to_vec(), Some(2)));
        assert_eq!(one(b"&&\x1eX"), (b"&X".to_vec(), Some(1)));
        // With DT_SINGLELINE a prefix takes a line feed like any byte.
        assert_eq!(one(b"A\x1f\nB"), (b"AB".to_vec(), None));
        assert_eq!(one(b"A\x1e\nB"), (b"A\nB".to_vec(), Some(1)));
        // Without it the line ends there: the 1Fh's line is empty, and
        // the 1Eh's underline goes after the A.
        assert_eq!(scanned(sjis, b"A\x1f\nB", 0), (Vec::new(), None));
        assert_eq!(scanned(sjis, b"A\x1e\nB", 0), (b"A".to_vec(), Some(1)));
        let s = scan_line(sjis, b"A\x1f\r\nB", 0, 0);
        assert_eq!(s.end, 2);
        // DT_NOPREFIX draws every byte.
        let text = b"(\x1eX\x1f\xbc)";
        assert_eq!(
            scanned(sjis, text, DT_SINGLELINE | DT_NOPREFIX),
            (text.to_vec(), None)
        );
        // Code page 1252 draws 1Eh and 1Fh as characters.
        assert_eq!(
            scanned(CodePage::WESTERN, text, DT_SINGLELINE),
            (text.to_vec(), None)
        );
        assert_eq!(
            scanned(CodePage::WESTERN, b"AB&", DT_SINGLELINE),
            (b"AB".to_vec(), Some(2))
        );
    }

    /// The bytes DT_CALCRECT takes the widths of off a line's.
    #[test]
    fn calcrect_takes_off_the_prefixes_widths() {
        let sjis = CodePage::by_number(932).unwrap();
        let minus = |page, t: &[u8]| -> Vec<u8> {
            let s = scan_line(page, t, 0, DT_SINGLELINE);
            s.minus.iter().map(|m| m.1).collect()
        };
        assert_eq!(minus(sjis, b"(\x1eX\x1f\xbc)"), b"\x1e\x1f\xbc");
        // Each 1Fh with the byte after it, a hidden one too.
        assert_eq!(minus(sjis, b"A\x1f\x1fXB"), b"\x1f\x1f\x1fX");
        assert_eq!(minus(sjis, b"A\x1f&XB"), b"\x1f&&");
        assert_eq!(minus(sjis, b"AB\x1f"), b"\x1f\0");
        // "&&" takes nothing off in code page 932, an ampersand in others.
        assert_eq!(minus(sjis, b"A&&B"), b"");
        assert_eq!(minus(CodePage::WESTERN, b"A&&B"), b"&");
        assert_eq!(minus(CodePage::WESTERN, b"A\x1fB&"), b"&");
    }

    /// With DT_EXPANDTABS, each run between tabs loses its own prefixes'
    /// widths before the next tab stop is found: the prefixes don't move
    /// a tab stop, and the line measures as it is drawn.
    #[test]
    fn calcrect_takes_prefixes_off_each_tab_run() {
        // Every byte 10 wide, tab stops every 40.
        let width = |b: &[u8]| 10 * b.len() as i32;
        let calc = |page, t: &[u8]| {
            let s = scan_line(page, t, 0, DT_SINGLELINE | DT_EXPANDTABS);
            runs_width(t, 0, &s, true, 40, width).0
        };
        let w = CodePage::WESTERN;
        // "ABC" ends at 30, so "D" goes at the stop at 40. Measured with
        // the '&', the run would reach 40 and put "D" at 80.
        assert_eq!(calc(w, b"&ABC\tD"), 50);
        assert_eq!(calc(w, b"&A\tB&C"), 60);
        let sjis = CodePage::by_number(932).unwrap();
        assert_eq!(calc(sjis, b"\x1eX\x1f\xbc\tY"), 50);
        // Without DT_EXPANDTABS the tab is a character like any other.
        let s = scan_line(w, b"&ABC\tD", 0, DT_SINGLELINE);
        assert_eq!(runs_width(b"&ABC\tD", 0, &s, false, 40, width).0, 50);
        // In code page 932 "&&" takes nothing off, so the run "&&AAAA"
        // reaches 60 and the tab stop for "D" is 80, where the drawn
        // "&AAAA" would put it at 40 (tab-ampamp-5 in the probe).
        let t = b"&&AAAA\tD";
        let s = scan_line(sjis, t, 0, DT_SINGLELINE | DT_EXPANDTABS);
        assert_eq!(runs_width(t, 0, &s, true, 40, width), (90, vec![80]));
    }

    /// With DT_EXPANDTABS a 1Fh at the end of a run hides the character
    /// before it, and leaves the tab (tab-k-before and tab-k-before-2 in
    /// the probe).
    #[test]
    fn a_kanji_prefix_before_a_tab_ends_its_run() {
        let sjis = CodePage::by_number(932).unwrap();
        let flags = DT_SINGLELINE | DT_EXPANDTABS;
        let s = scan_line(sjis, b"AB\x1f\tCD", 0, flags);
        assert_eq!(s.chars, b"A\tCD");
        let s = scan_line(sjis, b"A\x1f\tB", 0, flags);
        assert_eq!(s.chars, b"\tB");
        // Without DT_EXPANDTABS the tab is the byte hidden.
        let s = scan_line(sjis, b"AB\x1f\tCD", 0, DT_SINGLELINE);
        assert_eq!(s.chars, b"ABCD");
    }

    /// With DT_EXPANDTABS each run between tabs gets its own underline
    /// (tab-amp-two in the probe underlines A and C).
    #[test]
    fn each_tab_run_has_its_own_underline() {
        let w = CodePage::WESTERN;
        let flags = DT_SINGLELINE | DT_EXPANDTABS;
        let s = scan_line(w, b"&A\tB&C", 0, flags);
        assert_eq!((s.chars, s.underlines), (b"A\tBC".to_vec(), vec![0, 3]));
        // A prefix before a tab underlines the place after its run.
        let s = scan_line(w, b"AB&\tC", 0, flags);
        assert_eq!((s.chars, s.underlines), (b"AB\tC".to_vec(), vec![2]));
        // Without DT_EXPANDTABS the last prefix of the line wins.
        let s = scan_line(w, b"&A\tB&C", 0, DT_SINGLELINE);
        assert_eq!(s.underlines, vec![3]);
    }

    /// Mnemonics as Windows 98 SE's dialogs and menus match them
    /// (IsDialogMessageA and TrackPopupMenu in the same probe).
    #[test]
    fn mnemonics_match_as_windows_98_does() {
        let sjis = CodePage::by_number(932).unwrap();
        let w = CodePage::WESTERN;
        let text = b"\x8f\x49\x97\xb9 (\x1eX\x1f\xbc)";
        assert!(matches_mnemonic(sjis, text, b'x' as u32));
        assert!(matches_mnemonic(sjis, text, b'X' as u32));
        // The kana after 1Fh is no mnemonic.
        assert!(!matches_mnemonic(sjis, text, 0xBC));
        assert!(!matches_mnemonic(w, text, b'X' as u32));
        // The first prefix decides.
        assert!(matches_mnemonic(sjis, b"(\x1eX\x1eY)", b'x' as u32));
        assert!(!matches_mnemonic(sjis, b"(\x1eX\x1eY)", b'y' as u32));
        assert!(!matches_mnemonic(sjis, b"(&Y\x1eX)", b'x' as u32));
        // 1Fh doesn't hide an '&' from the match, and a prefix before an
        // '&' gives no mnemonic.
        assert!(matches_mnemonic(sjis, b"(\x1f&X)", b'x' as u32));
        assert!(!matches_mnemonic(sjis, b"(\x1e&X)", b'x' as u32));
        assert!(!matches_mnemonic(sjis, b"(\x1e&X)", b'&' as u32));
        assert!(matches_mnemonic(w, b"(\x1e&X)", b'x' as u32));
        // The search goes on after a 1Eh and its '&'.
        assert!(matches_mnemonic(sjis, b"(\x1e&X&Y)", b'y' as u32));
        assert!(!matches_mnemonic(sjis, b"(\x1e&X&Y)", b'x' as u32));
        assert!(matches_mnemonic(w, b"(\x1e&X&Y)", b'x' as u32));
        assert!(matches_mnemonic(sjis, b"(\x1e&&X)", b'x' as u32));
        assert!(!matches_mnemonic(w, b"(\x1e&&X)", b'x' as u32));
        // A prefix before another prefix: no key matches.
        assert!(!matches_mnemonic(sjis, b"(&\x1eX)", b'x' as u32));
        assert!(!matches_mnemonic(sjis, b"(\x1e\x1eX)", b'x' as u32));
        // A double-byte character's lead byte matches alone.
        assert!(matches_mnemonic(sjis, b"(\x1e\x83\x65)", 0x83));
        assert!(!matches_mnemonic(sjis, b"(\x1e\x83\x65)", 0x65));
        assert!(matches_mnemonic(sjis, b"(&\x82\x82)", 0x82));
        assert!(matches_mnemonic(sjis, b"\x83\x65&X", b'x' as u32));
    }
}
