//! The list of the hotkeys (`hotkey_help`, Ctrl+Shift+H): over the paused
//! picture, the keys bound now to save and load states, open the settings
//! window, take screenshots and the rest, in groups, so that a player
//! finds them without the documentation. The frontend pauses the machine
//! while it shows (`HelpPause`) and draws it with
//! `ConfigUi::draw_hotkey_help`.
//!
//! It takes the roomiest layout that fits the picture: one column in the
//! 8x16 font, else two or three, else the 8x8 font, and on the smallest
//! pictures (320x200, 40 by 25 cells) short names in two columns, with
//! the modifiers as `C+`, `A+` and `S+`.

use super::ConfigUi;
use super::draw::{self, Grid, Layout};
use crate::hotkeys::{Action, Combo, Hotkeys};
use crate::video::Frame;

/// The groups the list shows, in this order, with the titles for the
/// short names' columns where the full one is too wide. The actions in
/// none of them follow under "More", in the order of `Action::ALL`.
const GROUPS: &[(&str, &str, &[Action])] = &[
    (
        "Save states",
        "Save states",
        &[
            Action::SaveState,
            Action::LoadState,
            Action::NextSlot,
            Action::PreviousSlot,
            Action::SaveStatesPage,
        ],
    ),
    (
        "Screenshot and recording",
        "Screenshot, rec.",
        &[
            Action::Screenshot,
            Action::RecordSound,
            Action::RecordVideo,
            Action::RecordAnimation,
        ],
    ),
    (
        "Sound",
        "Sound",
        &[
            Action::VolumeUp,
            Action::VolumeDown,
            Action::Mute,
            Action::SoundOverlay,
        ],
    ),
    (
        "Time",
        "Time",
        &[Action::Rewind, Action::FastForward, Action::Pause],
    ),
    ("Speed", "Speed", &[Action::Slower, Action::Faster]),
    (
        "Window and mouse",
        "Window and mouse",
        &[Action::Fullscreen, Action::MouseCapture],
    ),
];

/// The actions named across the panel above the groups, in this order:
/// the list's own key, then the settings window's, the key used most.
const TOP: [Action; 2] = [Action::HotkeyHelp, Action::SettingsWindow];

/// The group of the actions that no other group has.
const MORE: &str = "More";

/// An action the list shows, and its keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub action: Action,
    pub keys: Vec<Combo>,
    /// Rewind's keys while `rewind` is off, which do nothing then.
    pub off: bool,
}

/// A heading of the list and the actions under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: &'static str,
    /// The title in the short names' columns.
    pub short_title: &'static str,
    pub entries: Vec<Entry>,
}

/// The list for the keys in `table`, as `[hotkeys]` and its profile bind
/// them: the groups in order, each with its actions that have a key. An
/// action without one is left out, as is a group left with none.
/// hotkey_help and the settings window aren't in a group: the list names
/// their keys on top.
/// `rewind` is the setting, without which rewind's key does nothing.
pub fn groups(table: &Hotkeys, rewind: bool) -> Vec<Group> {
    let entry = |action: Action| {
        let keys: Vec<Combo> = table.keys(action).collect();
        (!keys.is_empty()).then_some(Entry {
            action,
            keys,
            off: action == Action::Rewind && !rewind,
        })
    };
    let grouped = |action: &Action| {
        TOP.contains(action) || GROUPS.iter().any(|(.., actions)| actions.contains(action))
    };
    let more: Vec<Action> = Action::ALL.into_iter().filter(|a| !grouped(a)).collect();
    GROUPS
        .iter()
        .copied()
        .chain(std::iter::once((MORE, MORE, more.as_slice())))
        .map(|(title, short_title, actions)| Group {
            title,
            short_title,
            entries: actions.iter().filter_map(|&a| entry(a)).collect(),
        })
        .filter(|group| !group.entries.is_empty())
        .collect()
}

/// What the list calls an action: the settings window's names, some
/// shorter, or with `short` at most 10 characters, for the smallest
/// pictures.
fn label(action: Action, short: bool) -> &'static str {
    use Action::*;
    match (action, short) {
        (SettingsWindow, false) => "Settings window",
        (SettingsWindow, true) => "Settings",
        (SaveStatesPage, false) => "Save states page",
        (SaveStatesPage, true) => "Slot list",
        (PerformanceOverlay, false) => "Performance overlay",
        (PerformanceOverlay, true) => "Perf. info",
        (SoundOverlay, false) => "Sound overlay",
        (SoundOverlay, true) => "Sound info",
        (SoundVisualizer, false) => "Sound visualizer",
        (SoundVisualizer, true) => "Visualizer",
        (Manuals, _) => "Manuals",
        (HotkeyHelp, _) => "This list",
        (SaveState, false) => "Save state",
        (SaveState, true) => "Save",
        (LoadState, false) => "Load state",
        (LoadState, true) => "Load",
        (NextSlot, _) => "Next slot",
        (PreviousSlot, false) => "Previous slot",
        (PreviousSlot, true) => "Prev. slot",
        (Pause, _) => "Pause",
        (FastForward, false) => "Fast forward (held)",
        (FastForward, true) => "Fast fwd",
        (Rewind, false) => "Rewind (held)",
        (Rewind, true) => "Rewind",
        (Slower, false) => "CPU slower",
        (Slower, true) => "Slower",
        (Faster, false) => "CPU faster",
        (Faster, true) => "Faster",
        (Fullscreen, _) => "Fullscreen",
        (MouseCapture, false) => "Capture the mouse",
        (MouseCapture, true) => "Mouse grab",
        (Mute, _) => "Mute",
        (VolumeDown, false) => "Volume down",
        (VolumeDown, true) => "Vol. down",
        (VolumeUp, _) => "Volume up",
        (Screenshot, _) => "Screenshot",
        (RecordSound, false) => "Record sound",
        (RecordSound, true) => "Rec. sound",
        (RecordVideo, false) => "Record video",
        (RecordVideo, true) => "Rec. video",
        (RecordAnimation, false) => "Record a GIF",
        (RecordAnimation, true) => "Rec. GIF",
        (SwapDisk, _) => "Next disk",
        (CopyText, _) => "Copy text",
        (PasteText, _) => "Paste text",
        (PrinterEject, false) => "Eject printer page",
        (PrinterEject, true) => "Eject page",
        (Degauss, _) => "Degauss",
        (RecenterView, false) => "Recenter 3D view",
        (RecenterView, true) => "Recenter",
    }
}

/// A key as the list writes it: `Ctrl+Shift+F3`, or with `short`
/// `C+S+F3` and the key's shortest name.
fn key_name(combo: Combo, short: bool) -> String {
    if !short {
        return combo.to_string();
    }
    let mut text = String::new();
    for (held, name) in [(combo.ctrl, "C+"), (combo.alt, "A+"), (combo.shift, "S+")] {
        if held {
            text.push_str(name);
        }
    }
    text.push_str(combo.key.short_name());
    text
}

/// What the list writes after rewind's keys while `rewind` is off.
fn off_note(short: bool) -> &'static str {
    if short { " off" } else { " (off)" }
}

/// `keys` as the list writes them in at most `room` characters: as many
/// as fit, the first first, and "+n" for the n left out. The first alone
/// if not even that fits, which the panel's edge cuts.
fn keys_text(keys: &[Combo], short: bool, room: usize) -> String {
    let names: Vec<String> = keys.iter().map(|&c| key_name(c, short)).collect();
    for shown in (1..=names.len()).rev() {
        let mut text = names[..shown].join(", ");
        if shown < names.len() {
            text.push_str(&format!(" +{}", names.len() - shown));
        }
        if text.len() <= room {
            return text;
        }
    }
    names.first().cloned().unwrap_or_default()
}

/// A line of a column: a heading, or an action and its keys.
#[derive(Clone, Copy)]
enum Line<'a> {
    Heading(&'a Group),
    Entry(&'a Entry),
}

/// A group's title in `style`.
fn group_title(group: &Group, style: Style) -> &'static str {
    if style.short {
        group.short_title
    } else {
        group.title
    }
}

/// How the list is laid out: short names, the font's height and the
/// number of columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style {
    short: bool,
    cell_h: usize,
    columns: usize,
}

impl Style {
    /// Cells between the border and the columns, on each side.
    fn pad(self) -> usize {
        if self.short { 0 } else { 1 }
    }

    /// Cells between two columns.
    fn gap(self) -> usize {
        if self.short { 2 } else { 3 }
    }

    /// Cells before an action under its heading.
    fn indent(self) -> usize {
        if self.short { 0 } else { 1 }
    }

    /// The narrowest a column may be.
    fn min_width(self) -> usize {
        if self.short { 16 } else { 30 }
    }
}

/// The layouts tried, roomiest first: the full names before the short
/// ones, the big font before the small one, fewer columns before more.
const STYLES: [Style; 12] = {
    let mut styles = [Style {
        short: false,
        cell_h: 16,
        columns: 1,
    }; 12];
    let mut i = 0;
    while i < 12 {
        styles[i] = Style {
            short: i >= 6,
            cell_h: if i % 6 < 3 { 16 } else { 8 },
            columns: i % 3 + 1,
        };
        i += 1;
    }
    styles
};

/// The most a key cell asks for, which a narrower column cuts down.
const KEY_ROOM: usize = 24;

/// Rows above the columns: the border with the title, a line for each of
/// `TOP`, and a blank line or the short names' legend.
const TOP_ROWS: usize = 2 + TOP.len();

/// The list laid out: its style, the panel's size in cells, the columns'
/// width and their lines.
struct Placed<'a> {
    style: Style,
    cols: usize,
    rows: usize,
    width: usize,
    columns: Vec<Vec<Line<'a>>>,
}

/// The width a line asks for in `style`.
fn line_width(line: Line, style: Style) -> usize {
    match line {
        Line::Heading(group) => group_title(group, style).len(),
        Line::Entry(entry) => {
            let label = label(entry.action, style.short);
            let off = if entry.off {
                off_note(style.short).len()
            } else {
                0
            };
            let keys = keys_text(&entry.keys, style.short, KEY_ROOM.saturating_sub(off)).len();
            style.indent() + label.len() + 2 + keys + off
        }
    }
}

/// The narrowest a line can be in `style` without cutting a word: an
/// action's name, a space and its first key alone, as `entry_line`
/// writes it where no more fit. Narrower, the panel's edge would cut the
/// key's name, and a cut name can read as another key (Ctrl+Shift+F12 as
/// Ctrl+Shift+F1).
fn line_least(line: Line, style: Style) -> usize {
    match line {
        Line::Heading(group) => group_title(group, style).len(),
        Line::Entry(entry) => {
            style.indent() + entry_least(entry.action, &entry.keys, entry.off, style)
        }
    }
}

/// The cells `entry_line` needs for `action` and its first key, with the
/// note that rewind is off.
fn entry_least(action: Action, keys: &[Combo], off: bool, style: Style) -> usize {
    let first = keys
        .first()
        .map_or(0, |&c| key_name(c, style.short).len() + 1);
    let note = if off { off_note(style.short).len() } else { 0 };
    label(action, style.short).len() + first + note
}

/// What the bottom line says closes the list.
fn closes_text(short: bool) -> &'static str {
    if short {
        " Any key closes "
    } else {
        " Any key, click or button closes the list "
    }
}

/// The cells the panel needs, its border in, for the lines across it:
/// the actions of `TOP` with their keys `top` and what closes it at the
/// bottom.
fn across_least(top: &[(Action, Vec<Combo>)], style: Style) -> usize {
    let widest = top
        .iter()
        .map(|(action, keys)| entry_least(*action, keys, false, style))
        .max()
        .unwrap_or(0);
    (2 * (1 + style.pad()) + widest).max(closes_text(style.short).len() + 2)
}

/// The groups' lines in `columns` columns of at most `most` lines, as
/// even as they go: a group starts a column of its own where it doesn't
/// fit in what is left of one, and a heading doesn't end a column.
fn split<'a>(groups: &'a [Group], columns: usize, most: usize) -> Option<Vec<Vec<Line<'a>>>> {
    let total: usize = groups.iter().map(|g| g.entries.len() + 1).sum();
    let least = total.div_ceil(columns.max(1));
    (least.max(2)..=most).find_map(|height| {
        let mut placed: Vec<Vec<Line>> = vec![Vec::new()];
        for group in groups {
            let len = group.entries.len() + 1;
            let used = placed.last().map_or(0, Vec::len);
            if used > 0 && used + len > height && len <= height {
                placed.push(Vec::new());
            }
            let lines =
                std::iter::once(Line::Heading(group)).chain(group.entries.iter().map(Line::Entry));
            for line in lines {
                let used = placed.last().map_or(0, Vec::len);
                let heading_last = matches!(line, Line::Heading(_)) && used + 1 == height;
                if used == height || heading_last {
                    placed.push(Vec::new());
                }
                placed.last_mut()?.push(line);
            }
        }
        (placed.len() <= columns).then_some(placed)
    })
}

/// The list in `style` on a picture of `cols` by `rows` cells, if it fits
/// with every line whole: each action's first key, the actions of `TOP`
/// with their keys `top` and the line under the columns.
fn place<'a>(
    groups: &'a [Group],
    top: &[(Action, Vec<Combo>)],
    style: Style,
    cols: usize,
    rows: usize,
) -> Option<Placed<'a>> {
    let most = rows.checked_sub(TOP_ROWS + 1)?;
    let columns = split(groups, style.columns, most)?;
    let n = columns.len().max(1);
    let around = 2 + 2 * style.pad() + style.gap() * (n - 1);
    let across = across_least(top, style);
    let lines = || columns.iter().flatten().copied();
    // The columns widen for the lines across the panel too.
    let wanted = lines()
        .map(|line| line_width(line, style))
        .max()
        .unwrap_or(0)
        .max(across.saturating_sub(around).div_ceil(n));
    let least = lines()
        .map(|line| line_least(line, style))
        .max()
        .unwrap_or(0);
    let room = cols.checked_sub(around)? / n;
    let width = wanted.min(room);
    if width < least || width < style.min_width().min(wanted) || around + width * n < across {
        return None;
    }
    let height = columns.iter().map(Vec::len).max().unwrap_or(0);
    Some(Placed {
        style,
        cols: around + width * n,
        rows: TOP_ROWS + height + 1,
        width,
        columns,
    })
}

/// Draw the list on `frame`, centred: the border with "Hotkeys" in it,
/// the actions of `TOP` with their keys `top`, then `groups`, and under
/// them what closes it.
fn draw_help(frame: &mut Frame, top: &[(Action, Vec<Combo>)], groups: &[Group]) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let cells = |cell_h: usize| (width / 8, height / cell_h);
    let placed = STYLES.iter().find_map(|&style| {
        let (cols, rows) = cells(style.cell_h);
        place(groups, top, style, cols, rows)
    });
    // Smaller than 320x200, which the overlays' zoom keeps them from, or
    // keys too long for it: the smallest layout, cut at the picture's
    // edges.
    let placed = placed.or_else(|| {
        let style = STYLES[STYLES.len() - 2];
        let (cols, _) = cells(style.cell_h);
        let columns = split(groups, style.columns, usize::MAX / 2)?;
        let around = 2 + style.gap();
        let width = cols.saturating_sub(around) / 2;
        let rows = TOP_ROWS + columns.iter().map(Vec::len).max().unwrap_or(0) + 1;
        Some(Placed {
            style,
            cols: around + 2 * width,
            rows,
            width,
            columns,
        })
    });
    let Some(placed) = placed else { return };
    let Placed {
        style,
        cols,
        rows,
        width: col_w,
        ref columns,
    } = placed;
    let mut g = Grid::new(cols, rows);
    g.line(0, 0xC9, 0xCD, 0xBB, draw::BORDER);
    for row in 1..rows - 1 {
        g.char(0, row, 0xBA, draw::BORDER);
        g.char(cols - 1, row, 0xBA, draw::BORDER);
    }
    g.line(rows - 1, 0xC8, 0xCD, 0xBC, draw::BORDER);
    let title = " Hotkeys ";
    g.text(cols.saturating_sub(title.len()) / 2, 0, title, draw::BRIGHT);
    let closes = closes_text(style.short);
    let closes: String = closes.chars().take(cols.saturating_sub(2)).collect();
    g.text(
        cols.saturating_sub(closes.len()) / 2,
        rows - 1,
        &closes,
        draw::TEXT,
    );

    let left = 1 + style.pad();
    let inner = cols.saturating_sub(2 * left);
    // The list's own key and the settings window's, across the whole
    // panel. An action without a key leaves its line blank.
    for (row, (action, keys)) in top.iter().enumerate() {
        if *action == Action::HotkeyHelp || !keys.is_empty() {
            entry_line(&mut g, (left, 1 + row, inner), *action, keys, false, style);
        }
    }
    if style.short {
        let legend = TOP_ROWS - 1;
        g.text_to(left, legend, "C=Ctrl A=Alt S=Shift", draw::DIM, left + inner);
    }
    for (i, column) in columns.iter().enumerate() {
        let x = left + i * (col_w + style.gap());
        for (row, line) in column.iter().enumerate() {
            let y = TOP_ROWS + row;
            match *line {
                Line::Heading(group) => {
                    g.text_to(x, y, group_title(group, style), draw::BRIGHT, x + col_w);
                }
                Line::Entry(entry) => {
                    let at = (x + style.indent(), y, col_w - style.indent());
                    entry_line(&mut g, at, entry.action, &entry.keys, entry.off, style);
                }
            }
        }
    }
    // On the cells' grid, as the settings window's text is.
    let layout = Layout {
        x: (width / 8).saturating_sub(cols) / 2 * 8,
        y: (height / style.cell_h).saturating_sub(rows) / 2 * style.cell_h,
        cell_h: style.cell_h,
        cols: cols.min(width / 8),
        rows: rows.min(height / style.cell_h),
    };
    draw::render(&g, &layout, frame);
}

/// An action's line at (`col`, `row`), `width` cells wide: its name on
/// the left, its keys on the right, dim and marked off with `off`.
fn entry_line(
    g: &mut Grid,
    (col, row, width): (usize, usize, usize),
    action: Action,
    keys: &[Combo],
    off: bool,
    style: Style,
) {
    let label = label(action, style.short);
    let end = col + width;
    g.text_to(col, row, label, draw::TEXT, end);
    if keys.is_empty() {
        return;
    }
    let note = if off { off_note(style.short) } else { "" };
    let room = width.saturating_sub(label.len() + 1 + note.len());
    let text = format!("{}{}", keys_text(keys, style.short, room), note);
    let start = end.saturating_sub(text.len()).max(col + label.len() + 1);
    let color = if off { draw::DIM } else { draw::KEY };
    g.text_to(start, row, &text, color, end);
}

impl ConfigUi {
    /// Draw the list of the hotkeys over `frame`, at the overlays' zoom,
    /// with the keys the frontend gave (`set_hotkeys`). `rewind` is the
    /// setting, without which rewind's keys show as off.
    pub fn draw_hotkey_help(&self, frame: &mut Frame, rewind: bool) {
        let groups = groups(&self.hotkeys, rewind);
        let top: Vec<(Action, Vec<Combo>)> = TOP
            .iter()
            .map(|&action| (action, self.hotkeys.keys(action).collect()))
            .collect();
        draw::zoomed(frame, self.zoom, |frame| draw_help(frame, &top, &groups));
    }
}

/// The machine's pause while the list shows: what closes it, and what the
/// machine is left as then. The frontend pauses the machine as Alt+Pause
/// does as the list opens, and swallows the press that closes it: a key
/// (but for a modifier alone, and the key's repeats), a click, or a new
/// button of any gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpPause {
    /// Whether the machine was paused (Alt+Pause) as the list opened,
    /// which it stays as it closes.
    pub was_paused: bool,
    /// The gamepads' buttons held as last seen, or None before the first
    /// look: those held as the list opened don't close it.
    pad: Option<u32>,
}

impl HelpPause {
    /// The list opened, with the machine `paused` or not.
    pub fn open(paused: bool) -> Self {
        HelpPause {
            was_paused: paused,
            pad: None,
        }
    }

    /// Whether a key's press closes the list: any but a modifier alone
    /// (Ctrl, Alt, Shift, the Windows keys) or a repeat of a held key.
    pub fn key_closes(modifier: bool, repeat: bool) -> bool {
        !modifier && !repeat
    }

    /// The gamepads' buttons in this frame: whether one of them was
    /// pressed since the last, which closes the list. The first look,
    /// in the frame the list opened, finds those held since before.
    pub fn pad_closes(&mut self, buttons: u32) -> bool {
        let pressed = self.pad.map_or(0, |was| buttons & !was);
        self.pad = Some(buttons);
        pressed != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkeys::{HotkeySettings, Profile};

    fn combo(text: &str) -> Combo {
        Combo::parse(text).unwrap()
    }

    /// The groups' titles and, in each, the actions' setting names with
    /// their keys as `[hotkeys]` writes them.
    fn listed(groups: &[Group]) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
        groups
            .iter()
            .map(|g| {
                let entries = g
                    .entries
                    .iter()
                    .map(|e| (e.action.name(), crate::hotkeys::keys_text(&e.keys)))
                    .collect();
                (g.title, entries)
            })
            .collect()
    }

    fn pairs(list: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
        list.iter().map(|&(a, k)| (a, k.to_string())).collect()
    }

    /// The default keys, in the groups and order the list promises,
    /// every action but those on top in one of them, written out here
    /// from REFERENCE.md's table rather than from the profile.
    #[test]
    fn the_default_keys_are_listed_in_their_groups() {
        let table = HotkeySettings::default().table();
        let groups = groups(&table, true);
        let print = "PrintScreen, Shift+PrintScreen, Ctrl+PrintScreen, Alt+PrintScreen, \
                     Ctrl+Alt+PrintScreen";
        let expected = vec![
            (
                "Save states",
                pairs(&[
                    ("save_state", "Ctrl+F1"),
                    ("load_state", "Ctrl+F2"),
                    ("next_slot", "Ctrl+F3"),
                    ("previous_slot", "Ctrl+Shift+F3"),
                    ("save_states_page", "Ctrl+F9"),
                ]),
            ),
            (
                "Screenshot and recording",
                pairs(&[
                    ("screenshot", "Ctrl+F5"),
                    ("record_sound", "Ctrl+F6"),
                    ("record_video", "Ctrl+F7"),
                    ("record_animation", print),
                ]),
            ),
            (
                "Sound",
                pairs(&[
                    ("volume_up", "Ctrl+Shift+F8"),
                    ("volume_down", "Ctrl+Shift+F7"),
                    ("mute", "Ctrl+F8"),
                    ("sound_overlay", "Ctrl+Shift+A"),
                ]),
            ),
            (
                "Time",
                pairs(&[
                    ("rewind", "Alt+F11"),
                    ("fast_forward", "Alt+F12"),
                    ("pause", "Alt+Pause"),
                ]),
            ),
            (
                "Speed",
                pairs(&[("slower", "Ctrl+F11"), ("faster", "Ctrl+Shift+F11")]),
            ),
            (
                "Window and mouse",
                pairs(&[("fullscreen", "Alt+Enter"), ("mouse_capture", "Ctrl+F10")]),
            ),
            (
                "More",
                pairs(&[
                    ("performance_overlay", "Ctrl+Shift+F12"),
                    ("sound_visualizer", "Ctrl+Shift+S"),
                    ("manuals", "Ctrl+Shift+M"),
                    ("swap_disk", "Ctrl+F4"),
                    ("copy_text", "Ctrl+Shift+C"),
                    ("paste_text", "Ctrl+Shift+V"),
                    ("printer_eject", "Ctrl+Shift+F5"),
                    ("degauss", "Ctrl+Shift+D"),
                    ("recenter_view", "Ctrl+Shift+Home, Ctrl+Alt+Shift+Home"),
                ]),
            ),
        ];
        assert_eq!(listed(&groups), expected);
        assert!(groups.iter().flat_map(|g| &g.entries).all(|e| !e.off));
    }

    /// The player's own lines show over the profile's keys, an action
    /// left without a key is gone, and so is a group left empty (the
    /// 86Box profile has no speed keys).
    #[test]
    fn the_list_follows_the_keys_bound_now() {
        let mut s = HotkeySettings {
            profile: Profile::Box86,
            ..Default::default()
        };
        s.set("save_state", "F5").unwrap();
        s.set("mute", "none").unwrap();
        let groups = groups(&s.table(), true);
        let list = listed(&groups);
        let titles: Vec<&str> = list.iter().map(|(t, _)| *t).collect();
        assert_eq!(
            titles,
            [
                "Save states",
                "Screenshot and recording",
                "Sound",
                "Time",
                "Window and mouse",
                "More"
            ]
        );
        assert_eq!(list[0].1[0], ("save_state", "F5".to_string()));
        assert_eq!(
            list[2].1,
            pairs(&[
                ("volume_up", "Ctrl+Shift+F8"),
                ("volume_down", "Ctrl+Shift+F7"),
                ("sound_overlay", "Ctrl+Shift+A"),
            ])
        );
        assert_eq!(list[3].1[2], ("pause", "Ctrl+Alt+F1".to_string()));
        assert_eq!(
            list[4].1,
            pairs(&[
                ("fullscreen", "Ctrl+Alt+PageUp"),
                ("mouse_capture", "Ctrl+End")
            ])
        );
    }

    /// With `rewind` off its key is there, marked off; nothing else is.
    #[test]
    fn rewind_is_marked_off_while_the_setting_is() {
        let groups = groups(&HotkeySettings::default().table(), false);
        let off: Vec<Action> = groups
            .iter()
            .flat_map(|g| &g.entries)
            .filter(|e| e.off)
            .map(|e| e.action)
            .collect();
        assert_eq!(off, [Action::Rewind]);
    }

    /// The characters of `frame`'s overlay as text: the list drawn on a
    /// black picture, read back cell by cell against the font.
    fn drawn_text(width: u32, height: u32, groups: &[Group]) -> (Vec<String>, usize) {
        let top = [
            (Action::HotkeyHelp, vec![combo("Ctrl+Shift+H")]),
            (Action::SettingsWindow, vec![combo("Ctrl+F12")]),
        ];
        drawn_text_with(width, height, &top, groups)
    }

    fn drawn_text_with(
        width: u32,
        height: u32,
        top: &[(Action, Vec<Combo>)],
        groups: &[Group],
    ) -> (Vec<String>, usize) {
        let mut frame = Frame::new(width, height);
        draw_help(&mut frame, top, groups);
        let w = width as usize;
        // The font the list took: the one whose glyphs it drew.
        for cell_h in [16, 8] {
            let font = if cell_h == 16 {
                crate::video::font_8x16()
            } else {
                crate::video::font_8x8()
            };
            let mut lines = Vec::new();
            for row in 0..height as usize / cell_h {
                let mut line = String::new();
                for col in 0..w / 8 {
                    let bits: Vec<u8> = (0..cell_h)
                        .map(|gy| {
                            let y = row * cell_h + gy;
                            (0..8).fold(0u8, |b, gx| {
                                let px = (y * w + col * 8 + gx) * 4;
                                let lit = frame.rgba[px..px + 3].iter().any(|&c| c > 0xA0);
                                b << 1 | lit as u8
                            })
                        })
                        .collect();
                    let ch = (32u8..127)
                        .find(|&c| font[c as usize * cell_h..][..cell_h] == bits[..])
                        .map_or(' ', |c| c as char);
                    line.push(ch);
                }
                lines.push(line.trim_end().to_string());
            }
            let text = lines.join("\n");
            if text.contains("Hotkeys") {
                return (lines, cell_h);
            }
        }
        panic!("no list drawn at {}x{}", width, height);
    }

    /// Every action of the default keys shows with its key at the
    /// smallest picture the overlays get (320x200) and at 640x480: in
    /// short names and the 8x8 font there, in full and the 8x16 font
    /// here.
    #[test]
    fn the_whole_list_fits_small_and_large_pictures() {
        let groups = groups(&HotkeySettings::default().table(), false);
        let (small, cell_h) = drawn_text(320, 200, &groups);
        assert_eq!(cell_h, 8);
        let small = small.join("\n");
        for wanted in [
            "This list",
            "C+S+H",
            "Prev. slot",
            "C+S+F3",
            "Screenshot, rec.",
            "Rec. GIF",
            "PrtSc",
            "A+F11 off",
            "Perf. info",
            "C+S+F12",
            "Recenter",
            "C+S+Home",
            "Any key closes",
        ] {
            assert!(small.contains(wanted), "{} in\n{}", wanted, small);
        }
        let (large, cell_h) = drawn_text(640, 480, &groups);
        assert_eq!(cell_h, 16);
        let large = large.join("\n");
        for wanted in [
            "Ctrl+Shift+H",
            "Previous slot",
            "Ctrl+Shift+F3",
            "Record a GIF",
            "PrintScreen +4",
            "Alt+F11 (off)",
            "Eject printer page",
            "Ctrl+Shift+F5",
            "Recenter 3D view",
            "Any key, click or button closes the list",
        ] {
            assert!(large.contains(wanted), "{} in\n{}", wanted, large);
        }
        // Every heading whole, which a column too narrow would cut.
        for group in &groups {
            assert!(
                small.contains(group.short_title),
                "{} in\n{}",
                group.short_title,
                small
            );
            assert!(large.contains(group.title), "{} in\n{}", group.title, large);
        }
    }

    /// The settings window's key, the one used most, was in a group of its
    /// own below the save states: it shows on the line under the list's
    /// own key, at the top, in the small and the large layout.
    #[test]
    fn the_settings_key_is_right_under_the_lists_own() {
        let groups = groups(&HotkeySettings::default().table(), true);
        assert!(
            groups
                .iter()
                .flat_map(|g| &g.entries)
                .all(|e| e.action != Action::SettingsWindow)
        );
        for (width, height, own, settings) in [
            (320, 200, "C+S+H", "C+F12"),
            (640, 480, "Ctrl+Shift+H", "Ctrl+F12"),
        ] {
            let (lines, _) = drawn_text(width, height, &groups);
            let at = |wanted: &str| lines.iter().position(|l| l.contains(wanted));
            let own_row = at(own).expect("the list's own key");
            assert_eq!(at(settings), Some(own_row + 1), "{}", lines.join("\n"));
            assert!(lines[own_row + 1].contains("Settings"));
        }
        // Without a key for the settings window its line stays blank.
        let top = [
            (Action::HotkeyHelp, vec![combo("Ctrl+Shift+H")]),
            (Action::SettingsWindow, vec![]),
        ];
        let (lines, _) = drawn_text_with(640, 480, &top, &groups);
        assert!(!lines.join("\n").contains("Settings window"));
    }

    /// The press that closes the list: a key but for a modifier alone or
    /// a repeat, and a gamepad button pressed while it shows, not one
    /// held since before.
    #[test]
    fn what_closes_the_list() {
        assert!(HelpPause::key_closes(false, false));
        assert!(!HelpPause::key_closes(true, false));
        assert!(!HelpPause::key_closes(false, true));
        let mut pause = HelpPause::open(false);
        assert!(!pause.pad_closes(0b01), "held as it opened");
        assert!(!pause.pad_closes(0b01), "still held");
        assert!(!pause.pad_closes(0b00), "let go");
        assert!(pause.pad_closes(0b01), "pressed again");
        let mut pause = HelpPause::open(true);
        assert!(pause.was_paused);
        assert!(!pause.pad_closes(0));
        assert!(pause.pad_closes(0b10));
    }

    /// At the sizes the overlays get from the machine's modes and the
    /// zoom, every action's first key shows whole, and so does the line
    /// that says what closes the list: a column too narrow would cut
    /// Ctrl+Shift+F12 to Ctrl+Shift+F1, another key, and a panel of one
    /// column the bottom line.
    #[test]
    fn keys_and_the_bottom_line_show_whole_at_every_size() {
        let groups = groups(&HotkeySettings::default().table(), true);
        let sizes = [
            (512, 384),
            (576, 432),
            (640, 400),
            (640, 480),
            (720, 400),
            (800, 600),
            (1024, 768),
        ];
        for (width, height) in sizes {
            let (lines, _) = drawn_text(width, height, &groups);
            let text = lines.join("\n");
            for wanted in [
                "Any key, click or button closes the list",
                "Ctrl+Shift+H",
                "Ctrl+Shift+F12",
                "Ctrl+Shift+F5",
                "Ctrl+Shift+Home",
            ] {
                assert!(
                    text.contains(wanted),
                    "{} at {}x{} in\n{}",
                    wanted,
                    width,
                    height,
                    text
                );
            }
        }
    }
}
