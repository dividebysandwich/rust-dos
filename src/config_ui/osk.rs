//! The on-screen keyboard, for play with a gamepad alone (a handheld, a
//! PC on a TV): a PC keyboard drawn over the bottom or the top of the
//! picture, which types into the machine, or into the settings window's
//! text fields while that is open.
//!
//! The first pad's Select and R held together for a second open it and
//! close it (`pad_keyboard_hold`). While it is open the pad is its own:
//! the D-pad or the left stick moves over the keys, the right face button
//! presses the key and holds it down while it is held, the bottom one
//! closes the keyboard, the top one is Backspace, the left one Space and
//! Start Enter. L latches Shift, R turns to the other page (the function
//! keys, the cursor block and the keypad), and L2 moves the keyboard to
//! the other edge, off the part of the picture it hides. Shift, Ctrl, Alt
//! and AltGr latch until the next key, so that combinations work with one
//! button. A click or a tap on a key presses it too.
//!
//! It sends the PC's scan codes, so the machine's `keyboard_layout` makes
//! the characters, as it does for a real keyboard; the keys show what
//! that layout types with them. It knows nothing of SDL or the machine:
//! the front end feeds it the pad's inputs (`padmap::INPUTS` bits) and
//! carries out what it returns (`Out`).

use super::UiKey;
use super::draw::{self, Grid, Layout};
use super::pad::{HOLD, REPEAT_DELAY, REPEAT_EVERY};
use crate::keylayout::{self, Mods, Typed};
use crate::padmap::input_bit;
use crate::video::{CP437, Frame};
use std::ops::Range;
use std::time::Instant;

/// What a key on the keyboard is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cap {
    /// A PC key: its set-1 scan code, whether E0 comes first, and its
    /// label, or None for the character the layout types with it.
    Key(u8, bool, Option<&'static str>),
    /// Shift, Ctrl, Alt or AltGr, which latch until the next key.
    Mod(Modifier),
    /// Turn to the other page.
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modifier {
    Shift,
    Ctrl,
    Alt,
    /// The right Alt, which types the third character of a key in the
    /// layouts that have one (a German keyboard's \, @, { and |).
    AltGr,
}

impl Modifier {
    const ALL: [Modifier; 4] = [Modifier::Ctrl, Modifier::Alt, Modifier::AltGr, Modifier::Shift];

    fn bit(self) -> u8 {
        match self {
            Modifier::Shift => 1,
            Modifier::Ctrl => 2,
            Modifier::Alt => 4,
            Modifier::AltGr => 8,
        }
    }

    fn scan(self) -> u8 {
        match self {
            Modifier::Shift => 0x2A,
            Modifier::Ctrl => 0x1D,
            Modifier::Alt | Modifier::AltGr => 0x38,
        }
    }

    /// Whether E0 comes first: the right Alt is a grey key.
    fn extended(self) -> bool {
        self == Modifier::AltGr
    }

    fn label(self) -> &'static str {
        match self {
            Modifier::Shift => "Shift",
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::AltGr => "AltGr",
        }
    }
}

const fn key(scan: u8) -> Cap {
    Cap::Key(scan, false, None)
}

const fn named(scan: u8, label: &'static str) -> Cap {
    Cap::Key(scan, false, Some(label))
}

/// A grey key, which sends E0 first.
const fn grey(scan: u8, label: &'static str) -> Cap {
    Cap::Key(scan, true, Some(label))
}

const SHIFT: Cap = Cap::Mod(Modifier::Shift);
const CTRL: Cap = Cap::Mod(Modifier::Ctrl);
const ALT: Cap = Cap::Mod(Modifier::Alt);
const ALTGR: Cap = Cap::Mod(Modifier::AltGr);
const UP: Cap = grey(0x48, "\u{2191}");
const DOWN: Cap = grey(0x50, "\u{2193}");
const LEFT: Cap = grey(0x4B, "\u{2190}");
const RIGHT: Cap = grey(0x4D, "\u{2192}");

/// The typewriter keys, with the cursor keys.
const MAIN: &[&[Cap]] = &[
    &[
        named(0x01, "Esc"),
        key(0x29),
        key(0x02),
        key(0x03),
        key(0x04),
        key(0x05),
        key(0x06),
        key(0x07),
        key(0x08),
        key(0x09),
        key(0x0A),
        key(0x0B),
        key(0x0C),
        key(0x0D),
        named(0x0E, "Bksp"),
    ],
    &[
        named(0x0F, "Tab"),
        key(0x10),
        key(0x11),
        key(0x12),
        key(0x13),
        key(0x14),
        key(0x15),
        key(0x16),
        key(0x17),
        key(0x18),
        key(0x19),
        key(0x1A),
        key(0x1B),
        key(0x2B),
    ],
    &[
        named(0x3A, "Caps"),
        key(0x1E),
        key(0x1F),
        key(0x20),
        key(0x21),
        key(0x22),
        key(0x23),
        key(0x24),
        key(0x25),
        key(0x26),
        key(0x27),
        key(0x28),
        named(0x1C, "Enter"),
    ],
    &[
        SHIFT,
        key(0x56),
        key(0x2C),
        key(0x2D),
        key(0x2E),
        key(0x2F),
        key(0x30),
        key(0x31),
        key(0x32),
        key(0x33),
        key(0x34),
        key(0x35),
        UP,
        Cap::Page,
    ],
    &[CTRL, ALT, named(0x39, "  Space  "), ALTGR, LEFT, DOWN, RIGHT],
];

/// The function keys, the cursor block and the keypad.
const FUNCTIONS: &[&[Cap]] = &[
    &[
        named(0x01, "Esc"),
        named(0x3B, "F1"),
        named(0x3C, "F2"),
        named(0x3D, "F3"),
        named(0x3E, "F4"),
        named(0x3F, "F5"),
        named(0x40, "F6"),
        named(0x41, "F7"),
        named(0x42, "F8"),
        named(0x43, "F9"),
        named(0x44, "F10"),
    ],
    &[
        named(0x57, "F11"),
        named(0x58, "F12"),
        grey(0x37, "PrtSc"),
        named(0x46, "ScrLk"),
        named(0x45, "NumLk"),
        grey(0x35, "/"),
        named(0x37, "*"),
        named(0x4A, "-"),
    ],
    &[
        grey(0x52, "Ins"),
        grey(0x47, "Home"),
        grey(0x49, "PgUp"),
        named(0x47, "7"),
        named(0x48, "8"),
        named(0x49, "9"),
        named(0x4E, "+"),
    ],
    &[
        grey(0x53, "Del"),
        grey(0x4F, "End"),
        grey(0x51, "PgDn"),
        named(0x4B, "4"),
        named(0x4C, "5"),
        named(0x4D, "6"),
        named(0x53, "."),
        UP,
        Cap::Page,
    ],
    &[
        SHIFT,
        CTRL,
        ALT,
        named(0x4F, "1"),
        named(0x50, "2"),
        named(0x51, "3"),
        named(0x52, "0"),
        grey(0x1C, "Ent"),
        LEFT,
        DOWN,
        RIGHT,
    ],
];

const PAGES: [&[&[Cap]]; 2] = [MAIN, FUNCTIONS];

/// The widest a page's row is, in cells, keys and the gaps between them
/// counted; the panel adds a border on each side.
const MAX_ROW: usize = 34;

/// What the keyboard asks the front end to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// A key of the machine's goes down or up.
    Key { scan: u8, extended: bool, down: bool },
    /// A key for the settings window.
    Ui(UiKey),
}

/// Where a key pressed goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The machine's keyboard.
    Machine,
    /// The settings window, while it is open.
    Ui,
    /// Nowhere: the machine is paused.
    None,
}

/// The pad's buttons on the open keyboard, by `padmap::INPUTS` name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PadKey {
    Up,
    Down,
    Left,
    Right,
    Press,
    Close,
    Backspace,
    Space,
    Enter,
    Shift,
    Page,
    Move,
}

const PAD_KEYS: [(&[&str], PadKey); 12] = [
    (&["up", "lstick_up"], PadKey::Up),
    (&["down", "lstick_down"], PadKey::Down),
    (&["left", "lstick_left"], PadKey::Left),
    (&["right", "lstick_right"], PadKey::Right),
    (&["a"], PadKey::Press),
    (&["b"], PadKey::Close),
    (&["x"], PadKey::Backspace),
    (&["y"], PadKey::Space),
    (&["start"], PadKey::Enter),
    (&["l"], PadKey::Shift),
    (&["r"], PadKey::Page),
    (&["l2"], PadKey::Move),
];

fn bits(names: &[&str]) -> u32 {
    names.iter().filter_map(|n| input_bit(n)).fold(0, |a, b| a | b)
}

/// Where a frame drew a key: its row and index, and its cells' left and
/// right pixel edges and top and bottom ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    at: (usize, usize),
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

/// What holds a key down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldBy {
    /// The pad's inputs with these bits.
    Pad(u32),
    /// A click or a tap, until the button comes up.
    Click,
}

/// A key held down: what it sent, to whom, and the modifiers it took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    scan: u8,
    extended: bool,
    target: Target,
    mods: u8,
    by: HeldBy,
}

#[derive(Clone, Debug, Default)]
pub struct Osk {
    open: bool,
    /// The page shown, and the selected key's row and index in it.
    page: usize,
    row: usize,
    col: usize,
    /// The modifiers latched for the next key (`Modifier::bit`).
    latched: u8,
    /// At the top of the picture, or at its bottom.
    top: bool,
    /// The key held down, if one is.
    held: Option<Held>,
    /// The pad's inputs at the last update.
    inputs: u32,
    /// When Select and R were both first held, and whether that hold
    /// has toggled the keyboard.
    combo_since: Option<Instant>,
    fired: bool,
    /// The pad is the keyboard's until every input is let go.
    claimed: bool,
    /// The direction that repeats, and when it next does.
    repeat: Option<(PadKey, Instant)>,
    /// The machine's keyboard layout (`set_layout`); US until set.
    layout: Option<&'static keylayout::Layout>,
    /// Where the last frame drew each key.
    hits: Vec<Drawn>,
    /// Where the last frame drew the panel around them, in the same
    /// pixels: columns and rows.
    panel: Option<(Range<i32>, Range<i32>)>,
    /// How many frame pixels each of its pixels took when it was last
    /// drawn (`draw`), 0 before that.
    zoom: usize,
}

impl Osk {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open or close it. Closing lets go of the key held.
    pub fn set_open(&mut self, open: bool) -> Vec<Out> {
        self.open = open;
        self.repeat = None;
        let mut out = Vec::new();
        if !open {
            self.latched = 0;
            self.hits.clear();
            self.panel = None;
            self.release(&mut out);
        }
        out
    }

    /// Forget the key held without letting it go: the front end let go of
    /// every key itself (the settings window opened or closed).
    pub fn forget_held(&mut self) {
        self.held = None;
    }

    /// Let go of the key held, and of the modifiers it took, for a front
    /// end that lets go of only the keys it knows of itself.
    pub fn release_held(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        self.release(&mut out);
        out
    }

    /// Whether the pad's inputs are kept from the machine and from the
    /// settings window: while the keyboard is open, and after a hold
    /// opened or closed it until every input is let go.
    pub fn keeps_pad(&self) -> bool {
        self.open || self.claimed
    }

    /// The pad's inputs now, with the hold turned on or not, and where a
    /// key pressed goes: what the front end has to do.
    pub fn update(&mut self, inputs: u32, hold: bool, target: Target, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        let combo = bits(&["select", "r"]);
        if hold && inputs & combo == combo {
            let since = *self.combo_since.get_or_insert(now);
            if !self.fired && now.duration_since(since) >= HOLD {
                self.fired = true;
                self.claimed = true;
                out.extend(self.set_open(!self.open));
            }
        } else {
            self.combo_since = None;
            self.fired = false;
        }
        let pressed = inputs & !self.inputs;
        self.inputs = inputs;
        if self.claimed {
            self.claimed = inputs != 0;
            return out;
        }
        if !self.open {
            return out;
        }
        // The key held goes up with the button that holds it.
        if let Some(Held { by: HeldBy::Pad(mask), .. }) = self.held
            && inputs & mask == 0
        {
            self.release(&mut out);
        }
        // Select is half of the hold that closes the keyboard: the other
        // buttons do nothing while it is down.
        if inputs & bits(&["select"]) != 0 {
            self.repeat = None;
            return out;
        }
        for (names, key) in PAD_KEYS {
            let mask = bits(names);
            if pressed & mask != 0 {
                self.pad_key(key, HeldBy::Pad(mask), target, &mut out);
                if !self.open {
                    // The bottom button closed it: a button pressed in the
                    // same frame presses nothing, or its key would stay
                    // down with no keyboard to let it go.
                    return out;
                }
                if matches!(key, PadKey::Up | PadKey::Down | PadKey::Left | PadKey::Right) {
                    self.repeat = Some((key, now + REPEAT_DELAY));
                }
            }
        }
        if let Some((key, at)) = self.repeat {
            let mask = PAD_KEYS.iter().find(|(_, k)| *k == key).map_or(0, |(n, _)| bits(n));
            if inputs & mask == 0 {
                self.repeat = None;
            } else if now >= at && pressed & mask == 0 {
                self.pad_key(key, HeldBy::Pad(mask), target, &mut out);
                self.repeat = Some((key, now + REPEAT_EVERY));
            }
        }
        out
    }

    fn pad_key(&mut self, key: PadKey, by: HeldBy, target: Target, out: &mut Vec<Out>) {
        match key {
            PadKey::Up => self.move_row(-1),
            PadKey::Down => self.move_row(1),
            PadKey::Left => self.move_col(-1),
            PadKey::Right => self.move_col(1),
            PadKey::Press => {
                let cap = self.cap(self.row, self.col);
                self.press(cap, by, target, out);
            }
            PadKey::Close => {
                out.extend(self.set_open(false));
                // The game doesn't see the button that closed it.
                self.claimed = true;
            }
            PadKey::Backspace => self.press(named(0x0E, "Bksp"), by, target, out),
            PadKey::Space => self.press(named(0x39, "Space"), by, target, out),
            PadKey::Enter => self.press(named(0x1C, "Enter"), by, target, out),
            PadKey::Shift => self.press(SHIFT, by, target, out),
            PadKey::Page => self.press(Cap::Page, by, target, out),
            PadKey::Move => self.top = !self.top,
        }
    }

    fn rows(&self) -> &'static [&'static [Cap]] {
        PAGES[self.page]
    }

    fn cap(&self, row: usize, col: usize) -> Cap {
        let rows = self.rows();
        let row = &rows[row.min(rows.len() - 1)];
        row[col.min(row.len() - 1)]
    }

    /// Twice the middle of a key, in cells from the panel's inside edge,
    /// as `draw` centres its row.
    fn middle(&self, row: usize, col: usize) -> usize {
        let caps = self.rows()[row];
        let start = row_offset(caps) + caps[..col].iter().map(|c| width_of(*c) + 1).sum::<usize>();
        start * 2 + width_of(caps[col])
    }

    /// Up or down a row, to the key there nearest the selected one.
    fn move_row(&mut self, step: isize) {
        let rows = self.rows().len();
        let middle = self.middle(self.row, self.col);
        self.row = (self.row as isize + step).rem_euclid(rows as isize) as usize;
        let caps = self.rows()[self.row].len();
        self.col = (0..caps)
            .min_by_key(|&c| self.middle(self.row, c).abs_diff(middle))
            .unwrap_or(0);
    }

    fn move_col(&mut self, step: isize) {
        let caps = self.rows()[self.row].len();
        self.col = (self.col as isize + step).rem_euclid(caps as isize) as usize;
    }

    /// Press `cap`, held down by `by`.
    fn press(&mut self, cap: Cap, by: HeldBy, target: Target, out: &mut Vec<Out>) {
        self.release(out);
        match cap {
            Cap::Mod(m) => self.latched ^= m.bit(),
            Cap::Page => {
                self.page = (self.page + 1) % PAGES.len();
                self.row = self.row.min(self.rows().len() - 1);
                self.col = self.col.min(self.rows()[self.row].len() - 1);
            }
            Cap::Key(scan, extended, _) => {
                let mods = std::mem::take(&mut self.latched);
                match target {
                    Target::Machine => {
                        for m in Modifier::ALL.iter().filter(|m| mods & m.bit() != 0) {
                            out.push(Out::Key {
                                scan: m.scan(),
                                extended: m.extended(),
                                down: true,
                            });
                        }
                        out.push(Out::Key { scan, extended, down: true });
                        self.held = Some(Held { scan, extended, target, mods, by });
                    }
                    Target::Ui => {
                        if let Some(key) = ui_key(cap, mods, self.layout()) {
                            out.push(Out::Ui(key));
                        }
                    }
                    Target::None => {}
                }
            }
        }
    }

    /// Let go of the key held, and of the modifiers it took.
    fn release(&mut self, out: &mut Vec<Out>) {
        let Some(held) = self.held.take() else { return };
        if held.target != Target::Machine {
            return;
        }
        out.push(Out::Key { scan: held.scan, extended: held.extended, down: false });
        for m in Modifier::ALL.iter().rev().filter(|m| held.mods & m.bit() != 0) {
            out.push(Out::Key { scan: m.scan(), extended: m.extended(), down: false });
        }
    }

    /// The key at frame pixel `at`, as the last frame drew the keyboard.
    fn key_at(&self, (x, y): (i32, i32)) -> Option<(usize, usize)> {
        let zoom = self.zoom.max(1) as i32;
        let (x, y) = (x.div_euclid(zoom), y.div_euclid(zoom));
        self.hits
            .iter()
            .find(|d| (d.left..d.right).contains(&x) && (d.top..d.bottom).contains(&y))
            .map(|d| d.at)
    }

    /// Whether frame pixel `at` is on a key of the open keyboard.
    pub fn hit(&self, at: (i32, i32)) -> bool {
        self.open && self.key_at(at).is_some()
    }

    /// Whether frame pixel `at` is on the open keyboard's panel, on a key
    /// or between them.
    pub fn covers(&self, (x, y): (i32, i32)) -> bool {
        let zoom = self.zoom.max(1) as i32;
        let (x, y) = (x.div_euclid(zoom), y.div_euclid(zoom));
        let panel = self.panel.as_ref().filter(|_| self.open);
        panel.is_some_and(|(columns, rows)| columns.contains(&x) && rows.contains(&y))
    }

    /// A click or a tap on frame pixel `at` goes down (the key under it
    /// goes down, and is selected) or up (the key a click holds goes up).
    pub fn click(&mut self, at: (i32, i32), down: bool, target: Target) -> Vec<Out> {
        let mut out = Vec::new();
        if !down {
            if self.held.is_some_and(|h| h.by == HeldBy::Click) {
                self.release(&mut out);
            }
            return out;
        }
        if let Some((row, col)) = self.key_at(at) {
            self.row = row;
            self.col = col;
            let cap = self.cap(row, col);
            self.press(cap, HeldBy::Click, target, &mut out);
        }
        out
    }

    /// The keyboard layout the machine types in: the keys show what it
    /// types with them, and the settings window gets those characters.
    pub fn set_layout(&mut self, layout: &'static keylayout::Layout) {
        self.layout = Some(layout);
    }

    fn layout(&self) -> &'static keylayout::Layout {
        self.layout.unwrap_or_else(keylayout::Layout::us)
    }

    /// Draw the keyboard over `frame`, if it is open, `zoom` times bigger
    /// as the other overlays are (`ConfigUi::zoom`); clicks and taps are
    /// taken at that size.
    pub fn draw(&mut self, frame: &mut Frame, zoom: usize) {
        self.zoom = zoom.max(1);
        self.hits.clear();
        self.panel = None;
        if self.open {
            super::draw::zoomed(frame, self.zoom, |frame| self.draw_keys(frame));
        }
    }

    fn draw_keys(&mut self, frame: &mut Frame) {
        let layout = self.layout();
        let (width, height) = (frame.width as usize, frame.height as usize);
        let cell_h = Layout::for_frame(width, height).cell_h;
        let cols = (MAX_ROW + 2).min(width / 8);
        let rows = self.rows().len() + 2;
        if cols < MAX_ROW + 2 || height < rows * cell_h {
            return;
        }
        let x = (width - cols * 8) / 2;
        // A row of cells off the edge, where there is room for it.
        let margin = if height >= (rows + 2) * cell_h { cell_h } else { 0 };
        let y = if self.top { margin } else { height - rows * cell_h - margin };
        let at = Layout { x, y, cell_h, cols, rows };
        self.panel = Some((
            x as i32..(x + cols * 8) as i32,
            y as i32..(y + rows * cell_h) as i32,
        ));
        let mut g = Grid::new(cols, rows);
        g.line(0, 0xDA, 0xC4, 0xBF, draw::BORDER);
        g.line(rows - 1, 0xC0, 0xC4, 0xD9, draw::BORDER);
        for row in 1..rows - 1 {
            g.char(0, row, 0xB3, draw::BORDER);
            g.char(cols - 1, row, 0xB3, draw::BORDER);
        }
        let title = if self.page == 0 { " Keyboard " } else { " Keyboard: keys " };
        g.text(2, 0, title, draw::BRIGHT);
        // The pad's two buttons that the keys don't show.
        let hint = " R page  L2 move ";
        if title.len() + hint.len() + 4 <= cols {
            g.text(cols - 1 - hint.len(), rows - 1, hint, draw::DIM);
        }
        for (r, caps) in self.rows().iter().enumerate() {
            let mut col = 1 + row_offset(caps);
            for (c, cap) in caps.iter().enumerate() {
                let text = label(*cap, self.latched, layout);
                let w = width_of(*cap);
                let selected = (r, c) == (self.row, self.col);
                let down = match *cap {
                    Cap::Key(scan, extended, _) => {
                        self.held.is_some_and(|h| (h.scan, h.extended) == (scan, extended))
                            && selected
                    }
                    Cap::Mod(m) => self.latched & m.bit() != 0,
                    Cap::Page => false,
                };
                let bg = if selected {
                    draw::SELECT
                } else if down {
                    draw::GOOD
                } else {
                    draw::FIELD
                };
                let fg = if selected || down { draw::BRIGHT } else { draw::TEXT };
                g.background(col, r + 1, w, bg);
                let pad = (w - text.chars().count()) / 2;
                g.text(col + pad, r + 1, &text, fg);
                let left = (x + col * 8) as i32;
                let top = (y + (r + 1) * cell_h) as i32;
                // A click between two keys goes to the one on its left.
                self.hits.push(Drawn {
                    at: (r, c),
                    left,
                    right: left + (w as i32 + 1) * 8,
                    top,
                    bottom: top + cell_h as i32,
                });
                col += w + 1;
            }
        }
        draw::render_blended(&g, &at, frame, draw::PANEL_ALPHA);
    }
}

/// The cells a row's keys take, with a cell between each two.
fn row_width(caps: &[Cap]) -> usize {
    caps.iter().map(|c| width_of(*c) + 1).sum::<usize>() - 1
}

/// Where a row starts, centred in the panel's inside.
fn row_offset(caps: &[Cap]) -> usize {
    (MAX_ROW - row_width(caps)) / 2
}

/// The cells a key's label takes.
fn width_of(cap: Cap) -> usize {
    match cap {
        Cap::Key(_, _, Some(label)) => label.chars().count(),
        Cap::Key(_, _, None) => 1,
        Cap::Mod(m) => m.label().len(),
        Cap::Page => 2,
    }
}

/// What `layout` types with a key of the main block, with the latched
/// Shift and AltGr of `mods` (`Modifier::bit`); None if nothing.
fn typed(scan: u8, mods: u8, layout: &keylayout::Layout) -> Option<char> {
    let mods = Mods {
        shift: mods & Modifier::Shift.bit() != 0,
        altgr: mods & Modifier::AltGr.bit() != 0,
        ..Mods::default()
    };
    match layout.translate(scan, false, mods).0 {
        Typed::Char(b) => Some(CP437[b as usize]),
        Typed::Dead(accent) => Some(CP437[keylayout::spacing_accent(accent) as usize]),
        Typed::None => None,
    }
}

/// A key's label: its name, or what the layout types with it and the
/// modifiers latched (`mods`).
fn label(cap: Cap, mods: u8, layout: &keylayout::Layout) -> String {
    match cap {
        Cap::Key(_, _, Some(label)) => label.to_string(),
        Cap::Key(scan, _, None) => typed(scan, mods, layout).unwrap_or(' ').to_string(),
        Cap::Mod(m) => m.label().to_string(),
        Cap::Page => "Fn".to_string(),
    }
}

/// The settings window's key for a key of the keyboard pressed with the
/// modifiers `mods`; its characters as `layout` types them.
fn ui_key(cap: Cap, mods: u8, layout: &keylayout::Layout) -> Option<UiKey> {
    let Cap::Key(scan, extended, label) = cap else { return None };
    let shift = mods & Modifier::Shift.bit() != 0;
    let ctrl = mods & Modifier::Ctrl.bit() != 0;
    Some(match (scan, extended) {
        (0x01, false) => UiKey::Esc,
        (0x0E, false) => UiKey::Backspace,
        (0x0F, false) if shift => UiKey::BackTab,
        (0x0F, false) => UiKey::Tab,
        (0x1C, _) => UiKey::Enter,
        (0x3B, false) => UiKey::Help,
        (0x3C, false) => UiKey::Save,
        (0x44, false) => UiKey::F10,
        (0x1F, false) if ctrl => UiKey::Save,
        (0x4B | 0x49, true) if ctrl => UiKey::PrevPage,
        (0x4D | 0x51, true) if ctrl => UiKey::NextPage,
        (0x48, true) => UiKey::Up,
        (0x50, true) => UiKey::Down,
        (0x4B, true) => UiKey::Left,
        (0x4D, true) => UiKey::Right,
        (0x47, true) => UiKey::Home,
        (0x4F, true) => UiKey::End,
        (0x49, true) => UiKey::PageUp,
        (0x51, true) => UiKey::PageDown,
        (0x52, true) => UiKey::Insert,
        (0x53, true) => UiKey::Delete,
        (0x39, false) => UiKey::Char(' '),
        _ if ctrl => return None,
        // The keypad's digits and signs, as their labels say.
        (0x37 | 0x4A | 0x4E | 0x47..=0x53, false) | (0x35, true) => {
            UiKey::Char(label?.chars().next()?)
        }
        (_, false) if label.is_none() => UiKey::Char(typed(scan, mods, layout)?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(name: &str) -> u32 {
        input_bit(name).unwrap()
    }

    fn combo() -> u32 {
        bit("select") | bit("r")
    }

    fn opened() -> (Osk, Instant) {
        let t = Instant::now();
        let mut osk = Osk::default();
        osk.update(combo(), true, Target::Machine, t);
        osk.update(combo(), true, Target::Machine, t + HOLD);
        osk.update(0, true, Target::Machine, t + HOLD);
        assert!(osk.is_open());
        (osk, t + HOLD)
    }

    /// Select the key with scan code `scan` on the page shown.
    fn select(osk: &mut Osk, scan: u8) {
        for (r, caps) in osk.rows().iter().enumerate() {
            let at = caps.iter().position(|cap| matches!(cap, Cap::Key(s, false, _) if *s == scan));
            if let Some(c) = at {
                osk.row = r;
                osk.col = c;
                return;
            }
        }
        panic!("no key {scan:02x}");
    }

    #[test]
    fn every_page_fits_the_panel() {
        for page in PAGES {
            for row in page {
                let w = row_width(row);
                assert!(w <= MAX_ROW, "a row {w} cells wide");
            }
        }
        // A 320-pixel picture has the cells for it.
        const { assert!(MAX_ROW + 2 <= 320 / 8) };
    }

    #[test]
    fn select_and_r_held_open_and_close_it() {
        let t = Instant::now();
        let mut osk = Osk::default();
        assert!(osk.update(combo(), true, Target::Machine, t).is_empty());
        osk.update(combo(), true, Target::Machine, t + HOLD / 2);
        assert!(!osk.is_open());
        osk.update(combo(), true, Target::Machine, t + HOLD);
        assert!(osk.is_open());
        assert!(osk.keeps_pad());
        // The hold's buttons press nothing on it.
        osk.update(bit("r"), true, Target::Machine, t + HOLD * 2);
        assert_eq!(osk.page, 0);
        osk.update(0, true, Target::Machine, t + HOLD * 2);
        // Held again: closed, and the pad stays its own until let go.
        osk.update(combo(), true, Target::Machine, t + HOLD * 3);
        osk.update(combo(), true, Target::Machine, t + HOLD * 4);
        assert!(!osk.is_open());
        assert!(osk.keeps_pad());
        osk.update(0, true, Target::Machine, t + HOLD * 5);
        assert!(!osk.keeps_pad());
    }

    #[test]
    fn the_hold_is_off_with_the_setting() {
        let t = Instant::now();
        let mut osk = Osk::default();
        osk.update(combo(), false, Target::Machine, t);
        osk.update(combo(), false, Target::Machine, t + HOLD * 2);
        assert!(!osk.is_open());
        assert!(!osk.keeps_pad());
    }

    #[test]
    fn a_key_is_down_while_the_button_is() {
        let (mut osk, t) = opened();
        select(&mut osk, 0x1E);
        let down = osk.update(bit("a"), true, Target::Machine, t);
        assert_eq!(down, vec![Out::Key { scan: 0x1E, extended: false, down: true }]);
        assert!(osk.update(bit("a"), true, Target::Machine, t + HOLD).is_empty());
        let up = osk.update(0, true, Target::Machine, t + HOLD);
        assert_eq!(up, vec![Out::Key { scan: 0x1E, extended: false, down: false }]);
    }

    #[test]
    fn modifiers_latch_until_the_next_key() {
        let (mut osk, t) = opened();
        let ctrl = osk.rows()[4].iter().position(|c| *c == CTRL).unwrap();
        osk.row = 4;
        osk.col = ctrl;
        assert!(osk.update(bit("a"), true, Target::Machine, t).is_empty());
        osk.update(0, true, Target::Machine, t);
        // L latches Shift too.
        osk.update(bit("l"), true, Target::Machine, t);
        osk.update(0, true, Target::Machine, t);
        select(&mut osk, 0x2E);
        let down = osk.update(bit("a"), true, Target::Machine, t);
        assert_eq!(
            down,
            vec![
                Out::Key { scan: 0x1D, extended: false, down: true },
                Out::Key { scan: 0x2A, extended: false, down: true },
                Out::Key { scan: 0x2E, extended: false, down: true },
            ]
        );
        let up = osk.update(0, true, Target::Machine, t);
        assert_eq!(
            up,
            vec![
                Out::Key { scan: 0x2E, extended: false, down: false },
                Out::Key { scan: 0x2A, extended: false, down: false },
                Out::Key { scan: 0x1D, extended: false, down: false },
            ]
        );
        // Taken by that key: the next goes alone.
        let next = osk.update(bit("a"), true, Target::Machine, t);
        assert_eq!(next, vec![Out::Key { scan: 0x2E, extended: false, down: true }]);
    }

    #[test]
    fn the_face_buttons_type_backspace_space_and_enter() {
        let (mut osk, t) = opened();
        let press = |osk: &mut Osk, name: &str| {
            let out = osk.update(bit(name), true, Target::Machine, t);
            osk.update(0, true, Target::Machine, t);
            out
        };
        let down = |scan| vec![Out::Key { scan, extended: false, down: true }];
        assert_eq!(press(&mut osk, "x"), down(0x0E));
        assert_eq!(press(&mut osk, "y"), down(0x39));
        assert_eq!(press(&mut osk, "start"), down(0x1C));
        assert_eq!(press(&mut osk, "b"), vec![]);
        assert!(!osk.is_open(), "the bottom button closes it");
    }

    #[test]
    fn buttons_pressed_with_the_closing_one_press_nothing() {
        let (mut osk, t) = opened();
        // Start comes after B in the buttons' order.
        assert!(osk.update(bit("b") | bit("start"), true, Target::Machine, t).is_empty());
        assert!(!osk.is_open());
        assert!(osk.held.is_none(), "no key left down");
    }

    #[test]
    fn altgr_latches_as_the_right_alt() {
        let (mut osk, t) = opened();
        osk.set_layout(keylayout::Layout::by_code("gr").unwrap());
        let altgr = osk.rows()[4].iter().position(|c| *c == ALTGR).unwrap();
        osk.row = 4;
        osk.col = altgr;
        osk.update(bit("a"), true, Target::Machine, t);
        osk.update(0, true, Target::Machine, t);
        select(&mut osk, 0x0C);
        let down = osk.update(bit("a"), true, Target::Machine, t);
        assert_eq!(
            down,
            vec![
                Out::Key { scan: 0x38, extended: true, down: true },
                Out::Key { scan: 0x0C, extended: false, down: true },
            ]
        );
        let up = osk.update(0, true, Target::Machine, t);
        assert_eq!(
            up,
            vec![
                Out::Key { scan: 0x0C, extended: false, down: false },
                Out::Key { scan: 0x38, extended: true, down: false },
            ]
        );
        // The settings window gets the AltGr character.
        osk.latched = Modifier::AltGr.bit();
        assert_eq!(
            osk.update(bit("a"), true, Target::Ui, t),
            vec![Out::Ui(UiKey::Char('\\'))]
        );
    }

    #[test]
    fn closing_lets_go_of_the_key_held() {
        let (mut osk, t) = opened();
        select(&mut osk, 0x1E);
        osk.update(bit("a"), true, Target::Machine, t);
        let out = osk.update(bit("a") | bit("b"), true, Target::Machine, t);
        assert_eq!(out, vec![Out::Key { scan: 0x1E, extended: false, down: false }]);
        assert!(!osk.is_open());
    }

    #[test]
    fn moving_goes_to_the_nearest_key_and_wraps() {
        let (mut osk, t) = opened();
        // From Esc down to Tab, and left round to the row's end.
        osk.update(bit("down"), true, Target::Machine, t);
        osk.update(0, true, Target::Machine, t);
        assert_eq!(osk.cap(osk.row, osk.col), named(0x0F, "Tab"));
        osk.update(bit("left"), true, Target::Machine, t);
        osk.update(0, true, Target::Machine, t);
        assert_eq!(osk.cap(osk.row, osk.col), key(0x2B));
        // Up from the top row is the bottom one.
        osk.row = 0;
        osk.col = 0;
        osk.update(bit("lstick_up"), true, Target::Machine, t);
        assert_eq!(osk.row, MAIN.len() - 1);
    }

    #[test]
    fn a_held_direction_repeats() {
        let (mut osk, t) = opened();
        let right = bit("right");
        osk.update(right, true, Target::Machine, t);
        assert_eq!(osk.col, 1);
        osk.update(right, true, Target::Machine, t + REPEAT_DELAY / 2);
        assert_eq!(osk.col, 1);
        osk.update(right, true, Target::Machine, t + REPEAT_DELAY);
        assert_eq!(osk.col, 2);
        osk.update(right, true, Target::Machine, t + REPEAT_DELAY + REPEAT_EVERY);
        assert_eq!(osk.col, 3);
    }

    #[test]
    fn the_settings_window_gets_characters_and_keys() {
        let (mut osk, t) = opened();
        let press = |osk: &mut Osk| {
            let out = osk.update(bit("a"), true, Target::Ui, t);
            osk.update(0, true, Target::Ui, t);
            out
        };
        select(&mut osk, 0x1E);
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Char('a'))]);
        osk.latched = Modifier::Shift.bit();
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Char('A'))]);
        select(&mut osk, 0x03);
        osk.latched = Modifier::Shift.bit();
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Char('@'))]);
        select(&mut osk, 0x0E);
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Backspace)]);
        select(&mut osk, 0x0F);
        osk.latched = Modifier::Shift.bit();
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::BackTab)]);
        osk.page = 1;
        select(&mut osk, 0x4C);
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Char('5'))]);
        select(&mut osk, 0x3B);
        assert_eq!(press(&mut osk), vec![Out::Ui(UiKey::Help)]);
        // Nothing goes to the machine.
        assert!(osk.held.is_none());
    }

    #[test]
    fn the_paused_machine_gets_nothing() {
        let (mut osk, t) = opened();
        select(&mut osk, 0x1E);
        assert!(osk.update(bit("a"), true, Target::None, t).is_empty());
        assert!(osk.update(0, true, Target::None, t).is_empty());
    }

    #[test]
    fn labels_follow_the_layout() {
        let us = keylayout::Layout::us();
        let de = keylayout::Layout::by_code("gr").unwrap();
        assert_eq!(label(key(0x15), 0, us), "y");
        assert_eq!(label(key(0x15), 0, de), "z");
        assert_eq!(label(key(0x03), Modifier::Shift.bit(), us), "@");
        // AltGr shows the third characters.
        assert_eq!(label(key(0x0C), Modifier::AltGr.bit(), de), "\\");
        // The settings window gets what the layout types.
        assert_eq!(ui_key(key(0x15), 0, de), Some(UiKey::Char('z')));
        let (mut osk, t) = opened();
        osk.set_layout(de);
        select(&mut osk, 0x15);
        assert_eq!(osk.update(bit("a"), true, Target::Ui, t), vec![Out::Ui(UiKey::Char('z'))]);
    }

    #[test]
    fn a_click_presses_the_key_under_it() {
        let (mut osk, _) = opened();
        let mut frame = Frame::new(640, 400);
        osk.draw(&mut frame, 1);
        assert!(osk.hits.iter().all(|d| d.top >= 200), "at the bottom");
        let drawn = osk.hits.iter().find(|d| d.at == (2, 1)).copied().unwrap();
        assert_eq!(osk.cap(2, 1), key(0x1E));
        let point = (drawn.left + 2, drawn.top + 2);
        assert!(osk.hit(point));
        let down = osk.click(point, true, Target::Machine);
        assert_eq!(down, vec![Out::Key { scan: 0x1E, extended: false, down: true }]);
        assert_eq!((osk.row, osk.col), (2, 1));
        let up = osk.click(point, false, Target::Machine);
        assert_eq!(up, vec![Out::Key { scan: 0x1E, extended: false, down: false }]);
        assert!(!osk.hit((0, 0)));
    }

    #[test]
    fn a_zoomed_keyboard_takes_clicks_at_its_size() {
        let (mut osk, _) = opened();
        let mut frame = Frame::new(1024, 768);
        osk.draw(&mut frame, 2);
        let drawn = osk.hits.iter().find(|d| d.at == (2, 1)).copied().unwrap();
        // The keys are placed in the half-size copy: a point twice as far
        // is on the key in the frame.
        let point = ((drawn.left + 2) * 2, (drawn.top + 2) * 2);
        assert!(osk.hit(point));
        assert!(!osk.hit((drawn.left + 2, drawn.top + 2)));
        let down = osk.click(point, true, Target::Machine);
        assert_eq!(down, vec![Out::Key { scan: 0x1E, extended: false, down: true }]);
    }

    #[test]
    fn the_panel_covers_what_is_between_its_keys() {
        let (mut osk, _) = opened();
        assert!(!osk.covers((320, 390)), "not drawn yet");
        let mut frame = Frame::new(1024, 768);
        osk.draw(&mut frame, 2);
        let left = osk.hits.iter().map(|d| d.left).min().unwrap();
        let top = osk.hits.iter().map(|d| d.top).min().unwrap();
        // The border left of the keys and the title row above them.
        for at in [((left - 2) * 2, (top + 2) * 2), ((left + 2) * 2, (top - 2) * 2)] {
            assert!(osk.covers(at) && !osk.hit(at), "{at:?}");
        }
        assert!(!osk.covers((left * 2, 10)), "the game above it");
        osk.set_open(false);
        assert!(!osk.covers(((left + 2) * 2, (top + 2) * 2)), "closed");
    }

    #[test]
    fn l2_moves_it_to_the_top() {
        let (mut osk, t) = opened();
        osk.update(bit("l2"), true, Target::Machine, t);
        let mut frame = Frame::new(320, 200);
        osk.draw(&mut frame, 1);
        assert!(osk.hits.iter().all(|d| d.top < 100));
    }
}
