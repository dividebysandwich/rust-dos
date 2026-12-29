//! A rich edit's character formats: the fonts, sizes, styles and colors
//! of the parts of its text (`Formats`, in `Edit::formats`), which the
//! messages of `riched32` set and give.
//!
//! The text is cut into runs of one format each. Without runs all of it
//! has the control's own font and color, as a plain edit's, and a
//! single-line rich edit never has any. A line is as high as the fonts of
//! its characters need, its break's font only counting when the line is
//! empty, and the fonts stand on one base line. The results are the ones
//! fixtures/probe-rich-edit shows on Windows 98 SE.

use super::*;
use crate::savestate::Since;
use crate::win32::riched32::ole;

/// The W32 version that saves `Edit::formats`.
pub const FORMATS_SAVED: u16 = 230;

// CHARFORMAT's dwEffects.
pub const CFE_BOLD: u32 = 0x01;
pub const CFE_ITALIC: u32 = 0x02;
pub const CFE_UNDERLINE: u32 = 0x04;
pub const CFE_STRIKEOUT: u32 = 0x08;
/// The effects a font has, whose dwMask bits are the same.
pub const FONT_EFFECTS: u32 = CFE_BOLD | CFE_ITALIC | CFE_UNDERLINE | CFE_STRIKEOUT;

/// What a character's font is made from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub face: Vec<u8>,
    /// The size, in twentieths of a point.
    pub twips: i32,
    /// Of `FONT_EFFECTS`.
    pub effects: u32,
    pub charset: u32,
    /// LOGFONT's pitch and family.
    pub pitch: u32,
}

/// A font of the text.
#[derive(Clone, Debug, Default)]
pub struct Font {
    pub look: Look,
    pub handle: u32,
    /// Not 0 when the control made it, and deletes it.
    pub made: u32,
    pub widths: Vec<i32>,
    pub char_width: i32,
    pub height: i32,
    pub ascent: i32,
}

/// Characters of one format, up to `end` and from the end of the run
/// before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub end: u32,
    /// Its place in `Formats::fonts`.
    pub font: u32,
    /// As `Edit::fore`.
    pub color: u32,
    /// How far above the base line, in twentieths of a point.
    pub offset: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Formats {
    pub fonts: Vec<Font>,
    /// Empty, or up to the text's end.
    pub runs: Vec<Run>,
    /// The font that EM_SETCHARFORMAT made for the control's own, or 0.
    pub own: u32,
    /// What that font was made from, or none.
    pub own_look: Vec<Look>,
    /// The format of what is put in at the caret next, where
    /// EM_SETCHARFORMAT gave the empty selection one: none or one.
    pub next: Vec<Run>,
    /// The runs of `Edit::undo_text`, or none.
    pub undone: Vec<Run>,
}

impl Formats {
    /// All of the text has the control's own format again.
    pub fn forget(&mut self) {
        self.runs.clear();
        self.next.clear();
        self.undone.clear();
    }
}

/// `Font::made` of a font that no run has yet (`runs_of`).
const RESERVED: u32 = 2;

crate::state_fields!(Look {
    face,
    twips,
    effects,
    charset,
    pitch
});
crate::state_fields!(Font {
    look,
    handle,
    made,
    widths,
    char_width,
    height,
    ascent
});
crate::state_fields!(Run {
    end,
    font,
    color,
    offset
});
crate::state_fields!(Formats {
    fonts,
    runs,
    own,
    own_look,
    next,
    undone
});

/// What a character format changes: the parts that are there.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub face: Option<(Vec<u8>, u32)>,
    pub charset: Option<u32>,
    pub twips: Option<i32>,
    /// The effects it sets or clears, and those it sets.
    pub effects: (u32, u32),
    pub color: Option<u32>,
    pub offset: Option<i32>,
}

impl Change {
    fn of_the_font(&self) -> bool {
        self.face.is_some() || self.charset.is_some() || self.twips.is_some() || self.effects.0 != 0
    }

    fn apply(&self, look: &Look) -> Look {
        let mut look = look.clone();
        if let Some((face, pitch)) = &self.face {
            look.face = face.clone();
            look.pitch = *pitch;
        }
        look.charset = self.charset.unwrap_or(look.charset);
        look.twips = self.twips.unwrap_or(look.twips);
        let (mask, set) = self.effects;
        look.effects = look.effects & !mask | set & mask;
        look
    }
}

/// Twentieths of a point in pixels of the screen's 96 an inch, no more
/// than those of the largest size Rich Edit 1.0 takes.
fn pixels(twips: i32) -> i32 {
    let twips = twips.clamp(-MOST_TWIPS, MOST_TWIPS);
    (twips * 96 + 720 * twips.signum()) / 1440
}

/// 1638 points, the largest size of Rich Edit 1.0.
pub const MOST_TWIPS: i32 = 32760;

impl Font {
    pub fn width_of(&self, b: u8) -> i32 {
        let w = self.widths.get(b as usize).copied();
        w.unwrap_or(self.char_width)
    }

    pub fn is_lead(&self, b: u8) -> bool {
        self.widths.get(256 + b as usize).is_some_and(|&l| l != 0)
    }
}

impl Edit {
    /// The font of the run `at`.
    fn run_font(&self, at: usize) -> Option<&Font> {
        let f = self.formats.runs.get(at)?.font;
        self.formats.fonts.get(f as usize)
    }

    /// The run that the character `index` is in, the last one at the
    /// text's end.
    pub fn run_of(&self, index: usize) -> usize {
        let runs = &self.formats.runs;
        let at = runs.partition_point(|r| r.end as usize <= index);
        at.min(runs.len().saturating_sub(1))
    }

    /// Step `at`, the run of a character before `index`, on to that of
    /// `index`, and give its font.
    pub fn step_run(&self, at: &mut usize, index: usize) -> Option<&Font> {
        let runs = &self.formats.runs;
        while *at + 1 < runs.len() && runs[*at].end as usize <= index {
            *at += 1;
        }
        self.run_font(*at)
    }

    /// Set each line's place, its height and its base line, from the
    /// fonts of its characters.
    pub(super) fn place_lines(&self, lines: &mut [Line]) {
        let plain = self.formats.runs.is_empty();
        let mut top = 0;
        for l in lines {
            l.top = top;
            (l.height, l.ascent) = if plain {
                (self.line_height(), 0)
            } else {
                self.line_size(l)
            };
            top += l.height;
        }
    }

    /// The height of `line` and where its base line is. Characters moved
    /// up or down make it higher in Rich Edit 2.0, and not in 1.0
    /// (fixtures/probe-rich-edit, edge.c).
    fn line_size(&self, line: &Line) -> (i32, i32) {
        let rich_10 = self.flags & EF_RICH_10 != 0;
        let end = line.index + line.net.max(1);
        let (mut above, mut below) = (0, 0);
        for at in self.run_of(line.index)..self.formats.runs.len() {
            if let Some(f) = self.run_font(at) {
                let up = if rich_10 {
                    0
                } else {
                    pixels(self.formats.runs[at].offset)
                };
                above = above.max(f.ascent + up.max(0));
                below = below.max(f.height - f.ascent + (-up).max(0));
            }
            if self.formats.runs[at].end as usize >= end {
                break;
            }
        }
        ((above + below).max(1), above)
    }

    /// `from` to `to` cut where the format changes, each part with its
    /// run, or None without runs.
    pub fn pieces(&self, from: usize, to: usize) -> Vec<(usize, usize, Option<usize>)> {
        if self.formats.runs.is_empty() {
            return vec![(from, to, None)];
        }
        let mut out = Vec::new();
        let (mut at, mut start) = (self.run_of(from), from);
        while start < to {
            let last = at + 1 >= self.formats.runs.len();
            let end = if last {
                to
            } else {
                to.min(self.formats.runs[at].end as usize)
            };
            out.push((start, end, Some(at)));
            start = end;
            at += 1;
        }
        out
    }

    /// Where the run `at` is drawn on a line whose top is `y` and whose
    /// base line is `ascent` below it, with its font and its color.
    pub fn run_drawn(&self, at: usize, y: i32, ascent: i32) -> (i32, u32, u32) {
        let r = &self.formats.runs[at];
        let f = self.run_font(at);
        let up = f.map_or(0, |f| f.ascent) + pixels(r.offset);
        (y + ascent - up, f.map_or(0, |f| f.handle), r.color)
    }

    /// The text from `s` to `e` gave way to `n` characters: they have the
    /// format of the first that went, or of the one before them, or the
    /// one that the empty selection was given
    /// (fixtures/probe-rich-edit, change.c).
    pub fn runs_replaced(&mut self, s: usize, e: usize, n: usize) {
        if n != 0
            && s == e
            && let Some(next) = self.formats.next.pop()
        {
            self.splice_runs(s, e, vec![(n, next)]);
            return;
        }
        if self.formats.runs.is_empty() {
            return;
        }
        let from = if e > s { s } else { s.saturating_sub(1) };
        let new = self.formats.runs[self.run_of(from)].clone();
        self.splice_runs(s, e, vec![(n, new)]);
    }

    /// The format that WM_SETTEXT's text gets in Rich Edit 1.0, or None
    /// for the control's own: that of the first character that goes, or
    /// what an empty control was given. An emptied control keeps the last
    /// character's (`emptied`; fixtures/probe-rich-edit, change.c).
    pub fn kept_run(&self, emptied: bool) -> Option<Run> {
        if self.flags & EF_RICH_10 == 0 {
            return None;
        }
        let f = &self.formats;
        let run = if emptied { f.runs.last() } else { f.runs.first() };
        run.or(f.next.first()).cloned()
    }

    /// Give the new text the format `kept_run` gave, or what is put in
    /// next if the text is empty.
    pub fn keep_run(&mut self, kept: Option<Run>) {
        let Some(run) = kept else { return };
        let end = self.len() as u32;
        let run = vec![Run { end, ..run }];
        if end == 0 {
            self.formats.next = run;
        } else {
            self.formats.runs = run;
        }
    }

    /// The runs from `s` to `e` as a text of their own.
    pub fn runs_between(&self, s: usize, e: usize) -> Vec<Run> {
        let part = |(_, end, run): (usize, usize, Option<usize>)| {
            let run = self.formats.runs[run?].clone();
            Some(Run {
                end: (end - s) as u32,
                ..run
            })
        };
        self.pieces(s, e).into_iter().filter_map(part).collect()
    }

    /// Undo put the text back that had `runs`, at `at`.
    pub fn runs_undone(&mut self, at: usize, runs: Vec<Run>) {
        let n = runs.last().map_or(0, |r| r.end as usize);
        let all = n == self.len();
        if n == 0 || at + n > self.len() || self.formats.runs.is_empty() && !all {
            return;
        }
        let mut start = 0;
        let parts = runs
            .into_iter()
            .map(|r| {
                let n = (r.end - start) as usize;
                start = r.end;
                (n, r)
            })
            .collect();
        self.splice_runs(at, at + n, parts);
    }

    /// Put runs of so many characters each in place of those from `s` to
    /// `e`. Runs next to each other that are alike become one.
    fn splice_runs(&mut self, s: usize, e: usize, new: Vec<(usize, Run)>) {
        let mut parts: Vec<(usize, Run)> = Vec::new();
        let mut after = Vec::new();
        let mut start = 0;
        for r in &self.formats.runs {
            let end = r.end as usize;
            if start < s {
                parts.push((end.min(s) - start, r.clone()));
            }
            if end > e {
                after.push((end - start.max(e), r.clone()));
            }
            start = end;
        }
        parts.extend(new);
        parts.extend(after);
        let mut runs: Vec<Run> = Vec::new();
        let mut end = 0;
        for (n, r) in parts {
            end += n as u32;
            match runs.last_mut() {
                _ if n == 0 => {}
                Some(l) if (l.font, l.color, l.offset) == (r.font, r.color, r.offset) => {
                    l.end = end;
                }
                _ => runs.push(Run { end, ..r }),
            }
        }
        self.formats.runs = runs;
    }
}

/// Put the runs `more`, those of the text after it, at the end of `runs`.
pub fn join(runs: &mut Vec<Run>, more: Vec<Run>) {
    let before = runs.last().map_or(0, |r| r.end);
    runs.extend(more.into_iter().map(|r| Run {
        end: before + r.end,
        ..r
    }));
}

/// The font `handle`'s ascent and internal leading.
fn heights(cpu: &mut Cpu, handle: u32) -> (i32, i32) {
    let hdc = dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    select_font(cpu, hdc, handle);
    let tm = font::text_metric_wide(cpu, hdc);
    dc::delete_dc(cpu, &[hdc]);
    let word = |at: usize| {
        tm.as_ref().map_or(0, |b| {
            i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
        })
    };
    (word(4), word(12))
}

fn measured(cpu: &mut Cpu, look: Look, handle: u32, made: bool) -> Font {
    let (widths, height, char_width) = measure(cpu, handle);
    let ascent = heights(cpu, handle).0;
    Font {
        look,
        handle,
        made: made as u32,
        widths,
        char_width,
        height,
        ascent,
    }
}

/// What the control's own font, `handle`, is made from: the format that
/// EM_SETCHARFORMAT gave, which the font's size in pixels can't tell.
fn own_look_of(cpu: &mut Cpu, hwnd: u32, handle: u32) -> Look {
    let given = edit_of(cpu, hwnd)
        .filter(|e| e.formats.own == handle && handle != 0)
        .and_then(|e| e.formats.own_look.first().cloned());
    given.unwrap_or_else(|| look_of(cpu, handle))
}

/// What the program's font `handle` (0: the system font) is made from.
fn look_of(cpu: &mut Cpu, handle: u32) -> Look {
    let h = if handle != 0 {
        handle
    } else {
        gdi32::gdi(cpu).stock(gdi32::SYSTEM_FONT)
    };
    let log = gdi32::gdi(cpu).font(h).map(|f| f.log.clone());
    let log = log.unwrap_or_else(|| vec![0; 60]);
    let height = measure(cpu, handle).1;
    let inner = heights(cpu, handle).1;
    let set = |on: bool, effect: u32| if on { effect } else { 0 };
    let weight = i32::from_le_bytes([log[16], log[17], log[18], log[19]]);
    Look {
        face: log[28..].iter().copied().take_while(|&b| b != 0).collect(),
        twips: (height - inner) * 15,
        effects: set(weight >= 600, CFE_BOLD)
            | set(log[20] != 0, CFE_ITALIC)
            | set(log[21] != 0, CFE_UNDERLINE)
            | set(log[22] != 0, CFE_STRIKEOUT),
        charset: log[23] as u32,
        pitch: log[27] as u32,
    }
}

/// A GDI font with `look`.
fn made_font(cpu: &mut Cpu, look: &Look) -> u32 {
    let mut log = vec![0u8; 60];
    log[0..4].copy_from_slice(&(-pixels(look.twips).max(1)).to_le_bytes());
    let bold = look.effects & CFE_BOLD != 0;
    log[16..20].copy_from_slice(&(if bold { 700u32 } else { 400 }).to_le_bytes());
    log[20] = (look.effects & CFE_ITALIC != 0) as u8;
    log[21] = (look.effects & CFE_UNDERLINE != 0) as u8;
    log[22] = (look.effects & CFE_STRIKEOUT != 0) as u8;
    log[23] = look.charset as u8;
    log[27] = look.pitch as u8;
    let n = look.face.len().min(31);
    log[28..28 + n].copy_from_slice(&look.face[..n]);
    font::font_from_log(cpu, log)
}

fn edit_of(cpu: &mut Cpu, hwnd: u32) -> Option<&mut Edit> {
    user(cpu).window_mut(hwnd).map(|w| &mut w.control.edit)
}

/// The place of the font with `look` in the list of the edit `hwnd`,
/// where it is put if it isn't there.
fn font_with(cpu: &mut Cpu, hwnd: u32, look: &Look) -> u32 {
    let same = |f: &Font| f.made != 0 && f.look == *look;
    if let Some(at) = edit_of(cpu, hwnd).and_then(|e| e.formats.fonts.iter().position(same)) {
        return at as u32;
    }
    let handle = made_font(cpu, look);
    let new = measured(cpu, look.clone(), handle, true);
    put_font(cpu, hwnd, new)
}

/// The place of the control's own font in its list.
fn own_font(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let own = |f: &Font| f.made == 0 && !f.widths.is_empty();
    if let Some(at) = edit_of(cpu, hwnd).and_then(|e| e.formats.fonts.iter().position(own)) {
        return at as u32;
    }
    let handle = edit_of(cpu, hwnd).map_or(0, |e| e.font);
    let look = own_look_of(cpu, hwnd, handle);
    let new = measured(cpu, look, handle, false);
    put_font(cpu, hwnd, new)
}

/// Put a font in a free place of the list, or at its end.
fn put_font(cpu: &mut Cpu, hwnd: u32, new: Font) -> u32 {
    let Some(e) = edit_of(cpu, hwnd) else {
        return 0;
    };
    let fonts = &mut e.formats.fonts;
    if let Some(at) = fonts.iter().position(|f| f.widths.is_empty()) {
        fonts[at] = new;
        return at as u32;
    }
    fonts.push(new);
    fonts.len() as u32 - 1
}

/// Delete the fonts that no run has, leaving their places free.
fn drop_unused(cpu: &mut Cpu, hwnd: u32) {
    let Some(e) = edit_of(cpu, hwnd) else { return };
    let Formats {
        fonts,
        runs,
        next,
        undone,
        ..
    } = &mut *e.formats;
    let mut gone = Vec::new();
    for (i, f) in fonts.iter_mut().enumerate() {
        let mut used = runs.iter().chain(&*next).chain(&*undone);
        if f.made != RESERVED && !used.any(|r| r.font as usize == i) {
            if f.made != 0 {
                gone.push(f.handle);
            }
            *f = Font::default();
        }
    }
    for handle in gone {
        gdi32::delete_object_now(cpu, handle);
    }
}

/// The reserved fonts whose places `which` names are like the others.
fn unreserve(e: &mut Edit, which: impl Fn(u32) -> bool) {
    for (i, f) in e.formats.fonts.iter_mut().enumerate() {
        if f.made == RESERVED && which(i as u32) {
            f.made = 1;
        }
    }
}

/// The edit `hwnd` is destroyed: its fonts and its interface go. The
/// calls release the program's callback, unless the program holds the
/// interface (fixtures/probe-rich-edit-ole). None, with nothing changed,
/// when a page of theirs is missing: the message runs again.
pub(super) fn destroyed(cpu: &mut Cpu, hwnd: u32) -> Option<Calls> {
    let mut calls = Calls::default();
    let Some(e) = edit_of(cpu, hwnd) else {
        return Some(calls);
    };
    let (object, callback) = (e.host.object, e.host.callback);
    if !ole::held(cpu, object) {
        calls.method(cpu, callback, RELEASE);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    ole::control_destroyed(cpu, object);
    let Some(e) = edit_of(cpu, hwnd) else {
        return Some(calls);
    };
    e.formats.forget();
    unreserve(e, |_| true);
    let own = std::mem::take(&mut e.formats.own);
    drop_unused(cpu, hwnd);
    if own != 0 {
        gdi32::delete_object_now(cpu, own);
    }
    Some(calls)
}

/// The control's own font is `font` now: runs that have it change with
/// it.
pub fn own_font_set(cpu: &mut Cpu, e: &mut Edit, font: u32) {
    for i in 0..e.formats.fonts.len() {
        if e.formats.fonts[i].made == 0 && !e.formats.fonts[i].widths.is_empty() {
            let look = look_of(cpu, font);
            e.formats.fonts[i] = measured(cpu, look, font, false);
        }
    }
}

/// Lay the text out again and paint it: the calls that set the scroll
/// bars, which the message's handler has to make.
fn changed(cpu: &mut Cpu, hwnd: u32) -> Calls {
    let Some(mut c) = Ctx::load(cpu, hwnd) else {
        return Calls::default();
    };
    c.adjust_format_rect();
    c.redraw = true;
    c.finish(cpu)
}

/// A run of the control's own format.
fn own_run(cpu: &mut Cpu, hwnd: u32, end: u32) -> Run {
    let font = own_font(cpu, hwnd);
    Run {
        end,
        font,
        color: edit_of(cpu, hwnd).map_or(0, |e| *e.fore),
        offset: 0,
    }
}

/// Give the text one run, of the control's own format, if it has none.
fn with_runs(cpu: &mut Cpu, hwnd: u32) -> bool {
    let Some(e) = edit_of(cpu, hwnd) else {
        return false;
    };
    if e.formats.runs.is_empty() && e.len() != 0 {
        let end = e.len() as u32;
        let run = own_run(cpu, hwnd, end);
        if let Some(e) = edit_of(cpu, hwnd) {
            e.formats.runs = vec![run];
        }
        return true;
    }
    !e.formats.runs.is_empty()
}

/// The look of the format that new text of the edit `hwnd` gets.
pub fn own_look(cpu: &mut Cpu, hwnd: u32) -> Look {
    let handle = edit_of(cpu, hwnd).map_or(0, |e| e.font);
    own_look_of(cpu, hwnd, handle)
}

/// A part of an RTF document's text: how many characters, and their
/// font, color and offset.
pub struct Part {
    pub count: u32,
    pub look: Look,
    pub color: Option<u32>,
    pub offset: i32,
}

/// The runs of `parts`, for `set_runs` once their text is in the rich
/// edit `hwnd`: four words each. Their fonts stay until then, whatever a
/// notification's handler does.
pub fn runs_of(cpu: &mut Cpu, hwnd: u32, parts: &[Part]) -> Vec<u32> {
    let mut out = Vec::new();
    for p in parts {
        let font = font_with(cpu, hwnd, &p.look);
        if let Some(e) = edit_of(cpu, hwnd) {
            e.formats.fonts[font as usize].made = RESERVED;
        }
        let color = p.color.map_or(0, |c| FORE_SET | c & 0x00FF_FFFF);
        out.extend([p.count, font, color, p.offset as u32]);
    }
    out
}

/// The characters of the rich edit `hwnd` from `start` have the formats
/// of `runs` (`runs_of`). The scroll bars are as they were: the next
/// message to the edit sets them.
pub fn set_runs(cpu: &mut Cpu, hwnd: u32, start: u32, runs: &[u32]) {
    let runs = runs.as_chunks::<4>().0;
    if let Some(e) = edit_of(cpu, hwnd) {
        unreserve(e, |font| runs.iter().any(|r| r[1] == font));
    }
    if runs.is_empty() || !with_runs(cpu, hwnd) {
        drop_unused(cpu, hwnd);
        return;
    }
    let Some(e) = edit_of(cpu, hwnd) else { return };
    let len = e.len();
    let start = (start as usize).min(len);
    let mut end = start;
    let mut new = Vec::new();
    for r in runs {
        let n = (r[0] as usize).min(len - end);
        end += n;
        let run = Run {
            end: 0,
            font: r[1],
            color: r[2],
            offset: r[3] as i32,
        };
        new.push((n, run));
    }
    e.splice_runs(start, end, new);
    let bars = e.bars.clone();
    drop_unused(cpu, hwnd);
    changed(cpu, hwnd);
    if let Some(e) = edit_of(cpu, hwnd) {
        e.bars = bars;
    }
}

/// `run` with `change`.
fn run_with(cpu: &mut Cpu, hwnd: u32, mut run: Run, change: &Change) -> Run {
    if change.of_the_font() {
        let look = edit_of(cpu, hwnd)
            .and_then(|e| e.formats.fonts.get(run.font as usize))
            .map(|f| f.look.clone())
            .unwrap_or_default();
        run.font = font_with(cpu, hwnd, &change.apply(&look));
    }
    run.color = change.color.unwrap_or(run.color);
    run.offset = change.offset.unwrap_or(run.offset);
    run
}

/// EM_SETCHARFORMAT's work on the characters from `s` to `e` of the rich
/// edit `hwnd`, and with `default` on the format of new text too.
pub(in crate::win32) fn change_range(
    cpu: &mut Cpu,
    hwnd: u32,
    (s, e): (u32, u32),
    change: &Change,
    default: bool,
    result: u32,
) -> Option<u32> {
    if s >= e || !with_runs(cpu, hwnd) {
        return Some(result);
    }
    let mut calls = Calls::default();
    if default {
        calls = set_default(cpu, hwnd, change, false);
    }
    let edit = edit_of(cpu, hwnd)?;
    let (s, e) = (s as usize, (e as usize).min(edit.len()));
    let mut new: Vec<(usize, Run)> = edit
        .pieces(s, e)
        .into_iter()
        .map(|(a, b, run)| (b - a, edit.formats.runs[run.unwrap_or(0)].clone()))
        .collect();
    for (_, run) in &mut new {
        *run = run_with(cpu, hwnd, run.clone(), change);
    }
    if let Some(edit) = edit_of(cpu, hwnd) {
        edit.splice_runs(s, e, new);
    }
    drop_unused(cpu, hwnd);
    calls.append(changed(cpu, hwnd));
    run(cpu, EDIT, calls, result)
}

/// EM_SETCHARFORMAT's work on the empty selection at `at` of the rich
/// edit `hwnd`: what is put in there next has the format, until the
/// selection moves.
pub fn change_next(cpu: &mut Cpu, hwnd: u32, at: u32, change: &Change) {
    let formatted = with_runs(cpu, hwnd);
    let Some(e) = edit_of(cpu, hwnd) else { return };
    let run = match e.formats.next.pop() {
        Some(next) => next,
        None if formatted => {
            let before = e.run_of((at as usize).saturating_sub(1));
            e.formats.runs[before].clone()
        }
        None => own_run(cpu, hwnd, 0),
    };
    let next = run_with(cpu, hwnd, run, change);
    if let Some(e) = edit_of(cpu, hwnd) {
        e.formats.next = vec![next];
    }
    drop_unused(cpu, hwnd);
}

/// EM_SETCHARFORMAT's work on the format that new text gets in the rich
/// edit `hwnd`: the control's own. Text that is there keeps its look in
/// Rich Edit 2.0. In 1.0 (`rich_10`) the characters of the first run get
/// the new one (fixtures/probe-rich-edit, change.c).
pub(in crate::win32) fn change_default(
    cpu: &mut Cpu,
    hwnd: u32,
    change: &Change,
    rich_10: bool,
    result: u32,
) -> Option<u32> {
    let calls = set_default(cpu, hwnd, change, rich_10);
    run(cpu, EDIT, calls, result)
}

/// `change_default`'s work, and the calls it leaves to make.
fn set_default(cpu: &mut Cpu, hwnd: u32, change: &Change, rich_10: bool) -> Calls {
    let formatted = if rich_10 {
        edit_of(cpu, hwnd).is_some_and(|e| !e.formats.runs.is_empty())
    } else {
        with_runs(cpu, hwnd)
    };
    if formatted {
        // Runs of the control's own font get one of their own.
        let own = own_font(cpu, hwnd);
        let look = own_look(cpu, hwnd);
        let copy = font_with(cpu, hwnd, &look);
        if let Some(e) = edit_of(cpu, hwnd) {
            for r in e.formats.runs.iter_mut().filter(|r| r.font == own) {
                r.font = copy;
            }
        }
    }
    if let (Some(color), Some(e)) = (change.color, edit_of(cpu, hwnd)) {
        *e.fore = color;
    }
    if formatted && rich_10 {
        let own = own_run(cpu, hwnd, 0);
        if let Some(first) = edit_of(cpu, hwnd).and_then(|e| e.formats.runs.first_mut()) {
            *first = Run {
                end: first.end,
                ..own
            };
        }
    }
    let mut calls = Calls::default();
    if change.of_the_font() {
        let look = change.apply(&own_look(cpu, hwnd));
        let font = made_font(cpu, &look);
        if let Some(mut c) = Ctx::load(cpu, hwnd) {
            c.set_font(cpu, font, false);
            let old = std::mem::replace(&mut c.e.formats.own, font);
            // Runs of the font have the size asked for, which a font of
            // fixed sizes, such as System, may not have.
            for f in &mut c.e.formats.fonts {
                if f.made == 0 && !f.widths.is_empty() {
                    f.look = look.clone();
                }
            }
            c.e.formats.own_look = vec![look];
            calls = c.finish(cpu);
            if old != 0 {
                gdi32::delete_object_now(cpu, old);
            }
        }
    }
    drop_unused(cpu, hwnd);
    calls.append(changed(cpu, hwnd));
    calls
}

/// Rich Edit 1.0's WM_SETFONT gives all of the text the font, in the
/// window text's color.
pub fn forget_formats(cpu: &mut Cpu, hwnd: u32) {
    if let Some(e) = edit_of(cpu, hwnd) {
        e.formats.forget();
        *e.fore = 0;
    }
    drop_unused(cpu, hwnd);
}

/// New text of the rich edit `hwnd` has the window text's color.
pub fn forget_color(cpu: &mut Cpu, hwnd: u32) {
    if let Some(e) = edit_of(cpu, hwnd) {
        *e.fore = 0;
    }
}

/// The format of the characters from `s` to `e` of the rich edit `hwnd`,
/// or of the character before `s` when they are none, for
/// EM_GETCHARFORMAT: that of the first one, or in Rich Edit 2.0 of the one
/// at the selection's moving end (fixtures/probe-rich-edit, edge.c), its
/// color (as `Edit::fore`), its offset, and which parts are the same in
/// all of them. With `own`, the format that new text gets.
pub fn format_of(
    cpu: &mut Cpu,
    hwnd: u32,
    (s, e): (u32, u32),
    own: bool,
) -> (Look, u32, i32, Same) {
    let mut same = Same::default();
    let runs = edit_of(cpu, hwnd).map_or(vec![], |edit| {
        if own {
            return vec![];
        }
        if let (true, Some(r)) = (s == e, edit.formats.next.first()) {
            let font = edit.formats.fonts.get(r.font as usize);
            let look = font.map(|f| f.look.clone()).unwrap_or_default();
            return vec![(look, r.color, r.offset)];
        }
        if edit.formats.runs.is_empty() {
            return vec![];
        }
        let (s, e) = (s as usize, e as usize);
        let from = if s < e { s } else { s.saturating_sub(1) };
        edit.pieces(from, e.max(from + 1))
            .into_iter()
            .filter_map(|(_, _, run)| {
                let r = edit.formats.runs[run?].clone();
                let look = edit.formats.fonts.get(r.font as usize)?.look.clone();
                Some((look, r.color, r.offset))
            })
            .collect::<Vec<_>>()
    });
    let last =
        edit_of(cpu, hwnd).is_some_and(|e| e.flags & EF_RICH_10 == 0 && e.sel_end > e.sel_start);
    let shown = if last { runs.last() } else { runs.first() };
    let Some((look, color, offset)) = shown.cloned() else {
        let (handle, fore) = edit_of(cpu, hwnd).map_or((0, 0), |e| (e.font, *e.fore));
        return (own_look_of(cpu, hwnd, handle), fore, 0, same);
    };
    for (l, c, o) in &runs {
        same.face &= l.face == look.face;
        same.size &= l.twips == look.twips;
        same.charset &= l.charset == look.charset;
        same.color &= *c == color;
        same.offset &= *o == offset;
        same.effects &= !(l.effects ^ look.effects);
    }
    (look, color, offset, same)
}

/// The format of the character `at` of the rich edit `hwnd`, and its
/// color: that of new text if there is none. In the system font, which a
/// control has at first, that is at 12 points in Rich Edit 2.0.
pub fn format_at(cpu: &mut Cpu, hwnd: u32, at: u32) -> (Look, u32) {
    let run = edit_of(cpu, hwnd).and_then(|e| {
        if e.formats.runs.is_empty() {
            return None;
        }
        let r = &e.formats.runs[e.run_of(at as usize)];
        let look = e.formats.fonts.get(r.font as usize)?.look.clone();
        Some((look, r.color))
    });
    run.unwrap_or_else(|| {
        let mut look = own_look(cpu, hwnd);
        let (font, fore) = edit_of(cpu, hwnd).map_or((0, 0), |e| (e.font, *e.fore));
        if font == 0 {
            look.twips = 240;
        }
        (look, fore)
    })
}

/// Which parts of a format all the characters of a range share.
#[derive(Clone, Copy, Debug)]
pub struct Same {
    pub face: bool,
    pub size: bool,
    pub charset: bool,
    pub color: bool,
    pub offset: bool,
    pub effects: u32,
}

impl Default for Same {
    fn default() -> Self {
        Same {
            face: true,
            size: true,
            charset: true,
            color: true,
            offset: true,
            effects: u32::MAX,
        }
    }
}

/// `Edit::formats`, which older states don't have.
pub type Saved = Since<FORMATS_SAVED, Formats>;

// What the messages of `riched32` ask of the text.

/// The selection of the edit `hwnd`, in order.
pub fn selection(cpu: &mut Cpu, hwnd: u32) -> (u32, u32) {
    edit_of(cpu, hwnd).map_or((0, 0), |e| order(e.sel_start, e.sel_end))
}

/// The text of the edit `hwnd` from `s` to `e`, as far as it goes.
pub fn text_between(cpu: &mut Cpu, hwnd: u32, (s, e): (u32, u32)) -> Vec<u8> {
    edit_of(cpu, hwnd).map_or(vec![], |edit| {
        let e = (e as usize).min(edit.len());
        edit.text[(s as usize).min(e)..e].to_vec()
    })
}

/// The character at the point (`x`, `y`) of the rich edit `hwnd`. A point
/// outside the text gives the nearest, but above the text Rich Edit 1.0
/// (`rich_10`) gives the first, and below it the text's end.
pub fn char_at(cpu: &mut Cpu, hwnd: u32, (x, y): (i32, i32), rich_10: bool) -> u32 {
    let Some(e) = edit_of(cpu, hwnd) else {
        return 0;
    };
    let lines = e.lines();
    if rich_10 && e.ml() {
        if y < e.format.top {
            return 0;
        }
        let end = lines.last().map_or(0, |l| l.top + l.height);
        if y - e.format.top + e.top_shown(&lines) >= end {
            return e.len() as u32;
        }
    }
    e.char_from_pos(&lines, x, y).0 as u32
}

/// Where the character `index` of the rich edit `hwnd` shows.
pub fn char_place(cpu: &mut Cpu, hwnd: u32, index: u32) -> (i32, i32) {
    edit_of(cpu, hwnd).map_or((0, 0), |e| {
        let index = (index as i32).clamp(0, e.len() as i32);
        e.pos_from_char(&e.lines(), index, false)
    })
}

/// Show or hide the selection of the rich edit `hwnd`. Rich Edit 2.0
/// keeps it while it has the focus.
pub fn hide_selection(cpu: &mut Cpu, hwnd: u32, hide: bool, rich_10: bool) {
    let Some(e) = edit_of(cpu, hwnd) else { return };
    if hide && !rich_10 && e.flags & EF_FOCUSED != 0 {
        return;
    }
    if hide {
        e.flags |= EF_SEL_HIDDEN;
    } else {
        e.flags &= !EF_SEL_HIDDEN;
    }
    paint::invalidate_rect(cpu, &[hwnd, 0, 1]);
}

/// The W32 version that saves `Edit::host`.
pub const HOST_SAVED: u16 = 237;

/// `Edit::host`.
#[derive(Clone, Debug, Default)]
pub struct Host {
    /// The control's IRichEditOle (`riched32::ole`), once a program asked
    /// for it.
    pub object: u32,
    /// The IRichEditOleCallback EM_SETOLECALLBACK gave. The control holds
    /// a reference to it and calls none of its other methods.
    pub callback: u32,
    /// EM_SETOPTIONS's options that aren't a style.
    pub options: u32,
    /// Where EM_SETTARGETDEVICE wraps the lines: `WRAP_STYLE`,
    /// `WRAP_NONE`, `WRAP_WINDOW` or a width in twips.
    pub wrap: u32,
}

pub type SavedHost = Since<HOST_SAVED, Host>;

crate::state_fields!(Host {
    object,
    callback,
    options,
    wrap
});

/// ES_AUTOHSCROLL decides, until EM_SETTARGETDEVICE does.
const WRAP_STYLE: u32 = 0;
const WRAP_NONE: u32 = 1;
const WRAP_WINDOW: u32 = 2;

/// IUnknown's methods after QueryInterface.
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;

impl Edit {
    /// Whether the lines of a multi-line edit wrap.
    pub(super) fn wraps(&self) -> bool {
        match self.host.wrap {
            WRAP_STYLE => self.style & ES_AUTOHSCROLL == 0,
            wrap => wrap != WRAP_NONE,
        }
    }

    /// The width in pixels at which they do.
    pub(super) fn wrap_width(&self) -> i32 {
        match self.host.wrap {
            WRAP_STYLE | WRAP_NONE | WRAP_WINDOW => self.format_width(),
            twips => (twips as i32).saturating_abs().saturating_mul(96) / 1440,
        }
    }
}

/// The interface of the rich edit `hwnd`, or 0.
pub fn ole_object(cpu: &mut Cpu, hwnd: u32) -> u32 {
    edit_of(cpu, hwnd).map_or(0, |e| e.host.object)
}

pub fn set_ole_object(cpu: &mut Cpu, hwnd: u32, object: u32) {
    if let Some(e) = edit_of(cpu, hwnd) {
        e.host.object = object;
    }
}

/// EM_SETOLECALLBACK(0, callback): the one before is released, and the
/// new one gets a reference. Rich Edit 2.0 takes no null pointer and
/// keeps the callback it has (fixtures/probe-rich-edit-ole).
pub fn set_ole_callback(cpu: &mut Cpu, hwnd: u32, callback: u32, rich_10: bool) -> Option<u32> {
    if callback == 0 && !rich_10 {
        return Some(0);
    }
    let Some(before) = edit_of(cpu, hwnd).map(|e| e.host.callback) else {
        return Some(0);
    };
    let mut calls = Calls::default();
    calls.method(cpu, before, RELEASE);
    calls.method(cpu, callback, ADD_REF);
    // Where a page of theirs is missing, the message runs again.
    if cpu.bus.guest_faulted() {
        return Some(0);
    }
    if let Some(e) = edit_of(cpu, hwnd) {
        e.host.callback = callback;
    }
    run(cpu, EDIT, calls, 1)
}

/// The options of EM_SETOPTIONS that are styles with the same bits:
/// ES_AUTOVSCROLL, ES_AUTOHSCROLL, ES_NOHIDESEL, ES_READONLY,
/// ES_WANTRETURN and ES_SAVESEL.
const STYLE_OPTIONS: u32 = 0x0000_99C0;
/// Those that aren't: ECO_AUTOWORDSELECTION, whose bit is ES_CENTER's, and
/// ECO_SELECTIONBAR with two more of Rich Edit 2.0's, whose bits are
/// WS_MAXIMIZE's, WS_SYSMENU's and WS_THICKFRAME's. Windows puts the last
/// three in the window's style too. The control only keeps them.
/// ES_SELECTIONBAR gives a new control the first of them.
pub(super) const ES_SELECTIONBAR: u32 = 0x0100_0000;
const OTHER_OPTIONS_10: u32 = 0x0100_0001;
const OTHER_OPTIONS_20: u32 = 0x010C_0001;

/// EM_GETOPTIONS: the control's own copy of the styles, which
/// SetWindowLong doesn't change. An edit gives its copy ES_AUTOVSCROLL
/// for WS_VSCROLL, so the window's says whether the program asked for it.
pub fn options(cpu: &mut Cpu, hwnd: u32) -> u32 {
    user(cpu).window(hwnd).map_or(0, |w| {
        let e = &w.control.edit;
        let own = e.style & (STYLE_OPTIONS & !ES_AUTOVSCROLL);
        own | w.style & ES_AUTOVSCROLL | e.host.options
    })
}

/// EM_SETOPTIONS(operation, options): the options after it.
pub fn set_options(
    cpu: &mut Cpu,
    hwnd: u32,
    operation: u32,
    given: u32,
    rich_10: bool,
) -> Option<u32> {
    const ECOOP_SET: u32 = 1;
    const ECOOP_OR: u32 = 2;
    const ECOOP_AND: u32 = 3;
    const ECOOP_XOR: u32 = 4;
    let old = options(cpu, hwnd);
    let new = match operation {
        ECOOP_SET => given,
        ECOOP_OR => old | given,
        ECOOP_AND => old & given,
        ECOOP_XOR => old ^ given,
        _ => old,
    };
    let others = if rich_10 {
        OTHER_OPTIONS_10
    } else {
        OTHER_OPTIONS_20
    };
    let new = new & (STYLE_OPTIONS | others);
    if new == old {
        return Some(old);
    }
    if let Some(w) = user(cpu).window_mut(hwnd) {
        w.style = w.style & !STYLE_OPTIONS | new & STYLE_OPTIONS;
        let e = &mut w.control.edit;
        // The lines go on wrapping as they did.
        if e.host.wrap == WRAP_STYLE {
            e.host.wrap = if e.wraps() { WRAP_WINDOW } else { WRAP_NONE };
        }
        e.style = e.style & !STYLE_OPTIONS | new & STYLE_OPTIONS;
        e.host.options = new & others;
        if new & !old & ES_NOHIDESEL != 0 {
            e.flags &= !EF_SEL_HIDDEN;
        }
    }
    let calls = changed(cpu, hwnd);
    run(cpu, EDIT, calls, new)
}

/// EM_SETTARGETDEVICE(device, width): the lines wrap at `width` twips.
/// Without a device they wrap at the window's width for a width of 0, and
/// not at all for another. A width below 1 on a device is the window's in
/// Rich Edit 2.0, and none in 1.0, so that each word has lines of its own.
pub fn set_target_device(
    cpu: &mut Cpu,
    hwnd: u32,
    device: u32,
    width: u32,
    rich_10: bool,
) -> Option<u32> {
    const NARROWEST: u32 = WRAP_WINDOW + 1;
    let wrap = match (device, width as i32) {
        (0, 0) => WRAP_WINDOW,
        (0, _) => WRAP_NONE,
        (_, 1..) => width.max(NARROWEST),
        _ if rich_10 => NARROWEST,
        _ => WRAP_WINDOW,
    };
    if let Some(e) = edit_of(cpu, hwnd) {
        e.host.wrap = wrap;
    }
    let calls = changed(cpu, hwnd);
    run(cpu, EDIT, calls, 1)
}
