//! The settings window's editor of a game's gamepad mapping: its
//! profile's `[gamepad]` section (padmap.rs), one row an input of the pad
//! and one an item of the action wheel, with what each presses and the
//! words that say what it does. **P** on the Games page opens it on a
//! game, and the Emulator page's *Map the gamepad's buttons* on the game
//! playing.
//!
//! A row takes up to four keys pressed on the keyboard until Enter,
//! which the front end hands over (`pad_key_pressed`) while the editor
//! waits for them, as the Hotkeys page takes its keys; or an action
//! picked from a list of them all, for a player with a pad alone. While
//! it finds (`finding`), a button pressed on the pad selects its row, and
//! the pad moves nothing else in the window: it finds when opened by the
//! keyboard or the mouse, and not when opened with the pad or the
//! on-screen keyboard it plays, which then moves through it as through
//! the rest of the window. F2 writes the lines into the profile
//! (`config::save_gamepad`), and the game playing takes them at once.
//! For a game that plays with the almanac's mapping (almanac_note.rs) it
//! opens on that, and F2 makes it the profile's own, or, with every row
//! cleared, takes it away.

use super::dialog::TextField;
use super::draw::{self, Grid};
use super::{ConfigUi, Hit, Host, Target, UiKey, fit};
use crate::almanac_note::GamePad;
use crate::padmap::{self, INPUTS};

/// Up to how many actions an input presses, as `padmap` reads them.
const MAX_ACTIONS: usize = 4;

/// What the list of actions offers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice {
    /// Take the row's binding and words away.
    Clear,
    /// Type the row's words.
    Words,
    /// Put every row back as the profile has it.
    Restore,
    /// An action, by the name the mapping writes, and what it is.
    Action(&'static str, String),
}

impl Choice {
    fn text(&self) -> String {
        match self {
            Choice::Clear => "Clear this row".to_string(),
            Choice::Words => "Type what it does...".to_string(),
            Choice::Restore => "Restore the mapping the profile has".to_string(),
            Choice::Action(_, text) => text.clone(),
        }
    }

    /// What a letter typed in the list finds it by.
    fn name(&self) -> &str {
        match self {
            Choice::Action(name, _) => name,
            _ => "",
        }
    }
}

/// The list of actions, the one selected and the first one shown.
struct ActionList {
    choices: Vec<Choice>,
    selected: usize,
    scroll: usize,
}

impl ActionList {
    fn new() -> Self {
        let mut choices = vec![Choice::Clear, Choice::Words, Choice::Restore];
        choices.extend(
            padmap::OTHER_ACTIONS
                .iter()
                .map(|(name, text)| Choice::Action(name, text.to_string())),
        );
        choices.extend(
            crate::keyboard::key_names().map(|name| Choice::Action(name, format!("Key: {}", name))),
        );
        // The first action, so that Enter binds something.
        Self {
            choices,
            selected: 3,
            scroll: 0,
        }
    }
}

/// What the editor waits for.
enum Mode {
    Rows,
    /// Keys pressed on the keyboard, the names of those pressed so far.
    Keys(Vec<&'static str>),
    List(ActionList),
    Words(TextField),
}

/// A game's `[gamepad]` lines being edited.
pub struct PadEditor {
    pub id: String,
    pub name: String,
    /// The lines as the profile has them, and as edited: each key once,
    /// with the value `padmap` reads (a key's last line), in the file's
    /// order, the keys added after them.
    saved: Vec<(String, String)>,
    lines: Vec<(String, String)>,
    /// `saved` is the almanac's.
    almanac: bool,
    pub row: usize,
    scroll: usize,
    mode: Mode,
    /// A pad's button pressed selects its row, and the pad moves
    /// nothing else in the window.
    pub finding: bool,
    /// The pad's inputs at the last frame (`pad_inputs`).
    held: u32,
    /// Esc was pressed with changes: pressed again, it drops them.
    leaving: bool,
}

/// What a key pressed while the editor takes keys did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// It is among the keys now, or was already: more can come.
    More,
    /// Enter or Esc ended the taking, or there was none.
    Ended,
    /// A fifth key, left out: a button presses up to four, which Enter
    /// binds.
    Full,
}

/// The input or wheel item a row is, as the player knows it: the face
/// buttons by where they are, as `padmap::INPUTS` names them, since pads
/// put different letters there.
pub fn input_title(key: &str) -> String {
    let fixed = match key {
        "up" => "D-pad up",
        "down" => "D-pad down",
        "left" => "D-pad left",
        "right" => "D-pad right",
        "b" => "B (bottom button)",
        "a" => "A (right button)",
        "x" => "X (top button)",
        "y" => "Y (left button)",
        "l" => "L (left shoulder)",
        "r" => "R (right shoulder)",
        "l2" => "L2 (left trigger)",
        "r2" => "R2 (right trigger)",
        "l3" => "L3 (left stick in)",
        "r3" => "R3 (right stick in)",
        "select" => "Select (Back, View)",
        "start" => "Start (Menu)",
        "lstick_left" => "Left stick left",
        "lstick_right" => "Left stick right",
        "lstick_up" => "Left stick up",
        "lstick_down" => "Left stick down",
        "rstick_left" => "Right stick left",
        "rstick_right" => "Right stick right",
        "rstick_up" => "Right stick up",
        "rstick_down" => "Right stick down",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    match key.strip_prefix("wheel_") {
        Some(n) => format!("Wheel item {}", n),
        None => key.to_string(),
    }
}

/// A binding's actions and its words: `leftctrl+f10 Open Menu`.
fn split(value: &str) -> (Vec<String>, String) {
    let value = value.trim();
    let (actions, words) = value.split_once(char::is_whitespace).unwrap_or((value, ""));
    let actions = if actions.eq_ignore_ascii_case("none") || actions.is_empty() {
        Vec::new()
    } else {
        actions.split('+').map(str::to_string).collect()
    };
    (actions, words.trim().to_string())
}

/// The value of a binding of `actions` with `words`; None for neither.
fn join(actions: &[String], words: &str) -> Option<String> {
    let actions = if actions.is_empty() {
        "none".to_string()
    } else {
        actions.join("+")
    };
    match words.trim() {
        "" if actions == "none" => None,
        "" => Some(actions),
        words => Some(format!("{} {}", actions, words)),
    }
}

impl PadEditor {
    /// The editor on `pad`, a profile's `[gamepad]` lines as
    /// `config::parse` has them, or the almanac's, a key there twice once,
    /// with its last value.
    pub fn new(id: &str, name: &str, pad: GamePad, finding: bool) -> Self {
        let mut saved: Vec<(String, String)> = Vec::new();
        for (key, value) in pad.lines {
            match saved.iter_mut().find(|(k, _)| *k == key) {
                Some(line) => line.1 = value,
                None => saved.push((key, value)),
            }
        }
        Self {
            id: id.to_string(),
            name: name.to_string(),
            lines: saved.clone(),
            saved,
            almanac: pad.almanac,
            row: 0,
            scroll: 0,
            mode: Mode::Rows,
            finding,
            held: 0,
            leaving: false,
        }
    }

    /// The lines as edited, for saving.
    pub fn lines(&self) -> &[(String, String)] {
        &self.lines
    }

    pub fn changed(&self) -> bool {
        self.lines != self.saved
    }

    /// The rows' keys: the pad's inputs, the wheel's items there are, and
    /// the next one.
    pub fn rows(&self) -> Vec<String> {
        let mut wheel: Vec<u32> = self
            .lines
            .iter()
            .filter_map(|(key, _)| key.strip_prefix("wheel_")?.parse().ok())
            .collect();
        wheel.sort_unstable();
        wheel.dedup();
        let next = wheel.last().map_or(1, |n| n + 1);
        wheel.push(next);
        INPUTS
            .iter()
            .map(|input| input.to_string())
            .chain(wheel.into_iter().map(|n| format!("wheel_{}", n)))
            .collect()
    }

    fn key(&self) -> Option<String> {
        self.rows().get(self.row).cloned()
    }

    /// The value of the row `key`.
    pub fn value(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Make `value` the row `key`'s, or take the row's line away.
    fn set(&mut self, key: &str, value: Option<String>) {
        let at = self.lines.iter().position(|(k, _)| k == key);
        match (at, value) {
            (Some(i), Some(value)) => self.lines[i].1 = value,
            (Some(i), None) => {
                self.lines.remove(i);
            }
            (None, Some(value)) => self.lines.push((key.to_string(), value)),
            (None, None) => {}
        }
        self.leaving = false;
    }

    /// Bind the selected row to `actions`, keeping its words.
    pub fn bind(&mut self, actions: Vec<String>) {
        let Some(key) = self.key() else { return };
        let (_, words) = split(self.value(&key).unwrap_or(""));
        self.set(&key, join(&actions, &words));
    }

    /// Add `action` to the selected row's, up to four. Returns false if
    /// there is no room for it.
    fn add(&mut self, action: &str) -> bool {
        let Some(key) = self.key() else { return false };
        let (mut actions, words) = split(self.value(&key).unwrap_or(""));
        if actions.iter().any(|a| a.eq_ignore_ascii_case(action)) {
            return true;
        }
        if actions.len() >= MAX_ACTIONS {
            return false;
        }
        actions.push(action.to_string());
        self.set(&key, join(&actions, &words));
        true
    }

    pub fn set_words(&mut self, words: &str) {
        let Some(key) = self.key() else { return };
        let (actions, _) = split(self.value(&key).unwrap_or(""));
        self.set(&key, join(&actions, words));
    }

    pub fn clear(&mut self) {
        if let Some(key) = self.key() {
            self.set(&key, None);
        }
    }

    pub fn restore(&mut self) {
        self.lines = self.saved.clone();
        self.row = self.row.min(self.rows().len() - 1);
        self.leaving = false;
    }

    /// Of the almanac's mapping, once every row is cleared, take the lines
    /// that have no row too (the mouse's speeds and its wheel). Kept as the
    /// player's own, they would hold off any other mapping of the
    /// almanac's, and nothing here shows them.
    fn drop_rowless(&mut self) {
        let has_row = |(key, _): &(String, String)| {
            INPUTS.contains(&key.as_str()) || key.starts_with("wheel_")
        };
        if self.almanac && !self.lines.iter().any(has_row) {
            self.lines.clear();
        }
    }

    /// The lines are in the profile now.
    pub fn saved(&mut self) {
        self.saved = self.lines.clone();
        self.almanac = false;
        self.leaving = false;
    }

    /// Whether the editor waits for keys pressed on the keyboard.
    pub fn capturing(&self) -> bool {
        matches!(self.mode, Mode::Keys(_))
    }

    /// The key `name` pressed while taking keys. Enter ends it, binding
    /// the row to the keys taken; Esc ends it and keeps the binding. Only
    /// these end it, as the row says, so that the text the front end
    /// sends after a key always reaches the taking, which drops it: a
    /// fourth key that ended it would type into the rows, where an R
    /// restores the whole mapping.
    fn key_pressed(&mut self, name: &'static str) -> Taken {
        let Mode::Keys(keys) = &mut self.mode else {
            return Taken::Ended;
        };
        match name {
            "escape" => {
                self.mode = Mode::Rows;
                return Taken::Ended;
            }
            "enter" => {}
            _ if keys.contains(&name) => return Taken::More,
            _ if keys.len() >= MAX_ACTIONS => return Taken::Full,
            _ => {
                keys.push(name);
                return Taken::More;
            }
        }
        let Mode::Keys(keys) = std::mem::replace(&mut self.mode, Mode::Rows) else {
            return Taken::Ended;
        };
        if !keys.is_empty() {
            self.bind(keys.into_iter().map(str::to_string).collect());
        }
        Taken::Ended
    }

    /// The pad's inputs now: while finding, a press selects its row.
    /// Returns whether the editor has the pad.
    fn pad_inputs(&mut self, inputs: u32) -> bool {
        let pressed = inputs & !self.held;
        self.held = inputs;
        if !self.finding || !matches!(self.mode, Mode::Rows) {
            return false;
        }
        if pressed != 0 {
            self.row = pressed.trailing_zeros() as usize;
        }
        true
    }
}

impl ConfigUi {
    /// Open the editor on the game `id`'s mapping.
    pub(super) fn open_pad_editor(&mut self, id: &str, name: &str, host: &dyn Host) {
        match host.game_pad(id) {
            Ok(pad) => {
                let finding = !self.from_pad;
                self.pad_editor = Some(PadEditor::new(id, name, pad, finding));
                self.status = None;
            }
            Err(e) => self.error(e),
        }
    }

    /// The Emulator page's row: the editor on the game playing, or a new
    /// profile of it to map first.
    pub(super) fn open_running_pad(&mut self, host: &dyn Host) {
        if let Some(id) = self.active_game.clone() {
            let name = self
                .games
                .iter()
                .find(|g| g.id == id)
                .map_or(id.clone(), |g| g.name.clone());
            return self.open_pad_editor(&id, &name, host);
        }
        let mut dialog = super::games::GameDialog::new(&host.current_directory());
        dialog.for_pad = true;
        self.game_dialog = Some(dialog);
        self.info("A mapping goes in a game's profile: make one of the game, then map its buttons");
    }

    /// Whether the editor waits for keys pressed on the keyboard, which
    /// the front end then hands to `pad_key_pressed`, Enter and Esc too,
    /// instead of acting on them.
    pub fn capturing_pad_keys(&self) -> bool {
        self.open && self.pad_editor.as_ref().is_some_and(|e| e.capturing())
    }

    /// A key pressed on the keyboard while the editor takes keys: its
    /// set-1 scan code, an E0 key's if `extended`.
    pub fn pad_key_pressed(&mut self, scan: u8, extended: bool) {
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        let Some(name) = crate::keyboard::key_name(scan, extended) else {
            return self.error("That key isn't one of the PC's");
        };
        match editor.key_pressed(name) {
            Taken::More => {}
            Taken::Ended => self.status = None,
            Taken::Full => self.error(format!(
                "A button presses up to {} keys: Enter binds these, Esc cancels",
                MAX_ACTIONS
            )),
        }
    }

    /// The first pad's inputs (`PadSnapshot::inputs`), for the front end
    /// to hand over every frame. Returns whether the window has the pad:
    /// while the editor finds, the pad's buttons select their rows, and
    /// the keys they are in the window (`pad::PadNav`) are dropped.
    pub fn pad_inputs(&mut self, inputs: u32) -> bool {
        let shown = self.open && self.help.is_none();
        match &mut self.pad_editor {
            Some(editor) if shown => editor.pad_inputs(inputs),
            Some(editor) => {
                editor.held = inputs;
                false
            }
            None => false,
        }
    }

    /// A key the pad presses in the window, by its buttons (`pad::PadNav`)
    /// or by the on-screen keyboard it plays (osk.rs), the only way a pad
    /// alone reaches the Games page's P: as `key`, but the editor opens
    /// without finding rows by pad, and Enter on a row lists the actions
    /// instead of waiting for the keyboard's keys.
    pub fn pad_key(&mut self, key: UiKey, host: &mut dyn Host) {
        self.from_pad = true;
        self.key(key, host);
        self.from_pad = false;
    }

    pub(super) fn pad_editor_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let page = self.visible.saturating_sub(2);
        let from_pad = self.from_pad;
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        match &mut editor.mode {
            Mode::Keys(_) => {
                // From a click on a hint: the keyboard's keys come
                // through `pad_key_pressed`.
                let name = match key {
                    UiKey::Enter => "enter",
                    UiKey::Esc => "escape",
                    _ => return,
                };
                editor.key_pressed(name);
                self.status = None;
            }
            Mode::Words(field) => {
                if field.key(key) {
                    return;
                }
                match key {
                    UiKey::Enter => {
                        let words = field.text();
                        editor.mode = Mode::Rows;
                        editor.set_words(&words);
                    }
                    UiKey::Esc => editor.mode = Mode::Rows,
                    _ => {}
                }
            }
            Mode::List(list) => {
                if let Some(i) = Self::navigate(key, list.selected, list.choices.len(), page) {
                    list.selected = i;
                    return;
                }
                match key {
                    UiKey::Esc => editor.mode = Mode::Rows,
                    UiKey::Enter | UiKey::Right => {
                        let choice = list.choices[list.selected].clone();
                        self.pad_choice(choice, key == UiKey::Right);
                    }
                    UiKey::Char(c) => {
                        let c = c.to_ascii_lowercase();
                        let n = list.choices.len();
                        let starts = |i: &usize| list.choices[*i].name().starts_with(c);
                        if let Some(i) = (1..=n).map(|k| (list.selected + k) % n).find(starts) {
                            list.selected = i;
                        }
                    }
                    _ => {}
                }
            }
            Mode::Rows => {
                let rows = editor.rows().len();
                if let Some(i) = Self::navigate(key, editor.row, rows, page) {
                    editor.row = i;
                    return;
                }
                match key {
                    UiKey::Enter if from_pad => editor.mode = Mode::List(ActionList::new()),
                    UiKey::Enter => {
                        editor.mode = Mode::Keys(Vec::new());
                        self.status = None;
                    }
                    UiKey::Insert | UiKey::Char('l' | 'L') => {
                        editor.mode = Mode::List(ActionList::new())
                    }
                    UiKey::Char('w' | 'W') => {
                        let key = editor.key().unwrap_or_default();
                        let (_, words) = split(editor.value(&key).unwrap_or(""));
                        editor.mode = Mode::Words(TextField::new(&words));
                    }
                    UiKey::Delete | UiKey::Backspace => editor.clear(),
                    UiKey::Char('r' | 'R') => {
                        editor.restore();
                        self.info("The mapping is as the profile has it");
                    }
                    UiKey::Char('f' | 'F') => {
                        editor.finding = !editor.finding;
                        self.status = None;
                    }
                    UiKey::Save => self.save_pad(host),
                    UiKey::Esc if editor.changed() && !editor.leaving => {
                        editor.leaving = true;
                        self.error("Esc again drops the changes, F2 saves them");
                    }
                    UiKey::Esc => {
                        self.pad_editor = None;
                        self.status = None;
                    }
                    _ => {}
                }
            }
        }
    }

    /// `choice` picked from the list of actions: an action binds the row
    /// to it alone, or is added to what the row has (`add`).
    fn pad_choice(&mut self, choice: Choice, add: bool) {
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        match choice {
            Choice::Clear => {
                editor.clear();
                editor.mode = Mode::Rows;
            }
            Choice::Words => {
                let key = editor.key().unwrap_or_default();
                let (_, words) = split(editor.value(&key).unwrap_or(""));
                editor.mode = Mode::Words(TextField::new(&words));
            }
            Choice::Restore => {
                editor.restore();
                editor.mode = Mode::Rows;
                self.info("The mapping is as the profile has it");
            }
            Choice::Action(name, _) if add => {
                if !editor.add(name) {
                    self.error(format!("A button presses up to {} actions", MAX_ACTIONS));
                }
            }
            Choice::Action(name, _) => {
                editor.bind(vec![name.to_string()]);
                editor.mode = Mode::Rows;
            }
        }
    }

    /// F2: write the lines into the profile.
    fn save_pad(&mut self, host: &mut dyn Host) {
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        editor.drop_rowless();
        match host.save_game_pad(&editor.id, editor.lines()) {
            Ok(path) => {
                editor.saved();
                let shown = crate::mount::contract_home(&path, self.home.as_deref());
                let when = if self.active_game.as_deref() == Some(editor.id.as_str()) {
                    "the pad plays with it now"
                } else {
                    "the pad plays with it once the game starts"
                };
                self.info(format!("Saved to {}: {}", shown, when));
            }
            Err(e) => self.error(e),
        }
    }

    /// A click on row `i` of the editor's list, or of its list of
    /// actions.
    pub(super) fn pad_row_clicked(&mut self, i: usize, host: &mut dyn Host) {
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        match &mut editor.mode {
            Mode::List(list) if list.selected == i => self.key(UiKey::Enter, host),
            Mode::List(list) => list.selected = i,
            Mode::Rows if editor.row == i => {
                // The keyboard's keys are a click away from the mouse;
                // the list is for the pad.
                self.key(UiKey::Enter, host)
            }
            Mode::Rows => editor.row = i,
            _ => {}
        }
    }

    pub(super) fn draw_pad_editor(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(editor) = &mut self.pad_editor else {
            return;
        };
        let cols = g.cols;
        let title = match editor.almanac {
            // Short, to fit whole beside the note: the window's last line
            // names the profile.
            true => "The almanac's mapping: F2 makes it yours".to_string(),
            false => format!(
                "{}'s gamepad: the [gamepad] lines of its profile",
                editor.name
            ),
        };
        let finding = "Pad buttons find their rows";
        // The note goes where there is room for it beside a word of the
        // title; the window draws down to 20 columns.
        let note = editor.finding && cols >= finding.len() + 12;
        let title_end = if note {
            cols - finding.len() - 4
        } else {
            cols.saturating_sub(2)
        };
        g.text_to(
            2,
            content.start,
            &fit(&title, title_end.saturating_sub(3)),
            draw::BRIGHT,
            title_end,
        );
        if note && matches!(editor.mode, Mode::Rows) {
            g.text(cols - finding.len() - 2, content.start, finding, draw::NOTE);
        }
        let list = content.start + 1..content.end;
        let mut hits = Vec::new();
        let rows = editor.rows();
        if let Mode::List(choices) = &mut editor.mode {
            let input = input_title(&rows[editor.row]);
            let ask = format!("{}: Enter binds it to one, Right adds one", input);
            g.text_to(2, list.start, &fit(&ask, cols - 4), draw::TEXT, cols - 2);
            let rows = list.start + 1..list.end;
            Self::keep_visible(&mut choices.scroll, choices.selected, rows.len());
            for (i, row) in (choices.scroll..choices.choices.len()).zip(rows.clone()) {
                if i == choices.selected {
                    g.background(1, row, cols - 2, draw::SELECT);
                }
                let color = match choices.choices[i] {
                    Choice::Action(..) => draw::TEXT,
                    _ => draw::KEY,
                };
                g.text_to(
                    4,
                    row,
                    &fit(&choices.choices[i].text(), cols - 7),
                    color,
                    cols - 3,
                );
                hits.push(Hit {
                    row,
                    col: 1,
                    width: cols - 2,
                    target: Target::PadRow(i),
                });
            }
            let (scroll, total) = (choices.scroll, choices.choices.len());
            self.hits.extend(hits);
            self.draw_scrollbar(g, rows, scroll, total);
            return;
        }
        Self::keep_visible(&mut editor.scroll, editor.row, list.len());
        let bind_col = 22.min(cols / 3);
        let words_col = bind_col + (cols - 3 - bind_col) / 2;
        let selected = editor.row;
        for (i, row) in (editor.scroll..rows.len()).zip(list.clone()) {
            let key = &rows[i];
            if i == selected {
                g.background(1, row, cols - 2, draw::SELECT);
            }
            hits.push(Hit {
                row,
                col: 1,
                width: cols - 2,
                target: Target::PadRow(i),
            });
            let label = if i == selected {
                draw::BRIGHT
            } else {
                draw::TEXT
            };
            g.text_to(2, row, &input_title(key), label, bind_col - 1);
            let (actions, words) = split(editor.value(key).unwrap_or(""));
            if i == selected
                && let Mode::Keys(keys) = &editor.mode
            {
                let width = cols - 3 - bind_col;
                let text = if keys.is_empty() {
                    "Press up to 4 keys, then Enter (Esc: cancel)".to_string()
                } else if keys.len() < MAX_ACTIONS {
                    format!("{}+...  (Enter: done, Esc: cancel)", keys.join("+"))
                } else {
                    format!("{}  (Enter: done, Esc: cancel)", keys.join("+"))
                };
                g.background(bind_col, row, width, draw::FIELD);
                g.text_to(bind_col, row, &fit(&text, width), draw::KEY, cols - 3);
                continue;
            }
            let bound = actions.join("+");
            let (text, color) = if bound.is_empty() {
                ("-".to_string(), draw::DIM)
            } else {
                (bound, draw::BRIGHT)
            };
            g.text_to(
                bind_col,
                row,
                &fit(&text, words_col - bind_col - 1),
                color,
                words_col - 1,
            );
            if i == selected
                && let Mode::Words(field) = &editor.mode
            {
                let width = cols - 3 - words_col;
                let (shown, cursor) = field.view(width);
                g.background(words_col, row, width, draw::FIELD);
                g.text_to(words_col, row, &shown, draw::BRIGHT, cols - 3);
                g.background(words_col + cursor, row, 1, draw::SELECT);
                continue;
            }
            let saved = editor
                .saved
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str());
            let color = if saved == editor.value(key) {
                draw::DIM
            } else {
                draw::NOTE
            };
            g.text_to(
                words_col,
                row,
                &fit(&words, cols - 3 - words_col),
                color,
                cols - 3,
            );
        }
        let (scroll, total) = (editor.scroll, rows.len());
        self.hits.extend(hits);
        self.draw_scrollbar(g, list, scroll, total);
    }

    /// The key hints of the editor.
    pub(super) fn pad_editor_hints(&self) -> Vec<(&'static str, &'static str, UiKey)> {
        use UiKey::*;
        let Some(editor) = &self.pad_editor else {
            return Vec::new();
        };
        match editor.mode {
            Mode::Keys(_) => vec![("Enter", "Done", Enter), ("Esc", "Cancel", Esc)],
            Mode::Words(_) => vec![("Enter", "OK", Enter), ("Esc", "Cancel", Esc)],
            Mode::List(_) => {
                vec![
                    ("Enter", "Bind", Enter),
                    ("\u{2192}", "Add", Right),
                    ("Esc", "Back", Esc),
                ]
            }
            Mode::Rows => vec![
                ("Enter", "Keys", Enter),
                ("L", "List", Char('l')),
                ("W", "Words", Char('w')),
                ("Del", "Clear", Delete),
                ("R", "Restore", Char('r')),
                (
                    "F",
                    if editor.finding {
                        "Stop finding"
                    } else {
                        "Find by pad"
                    },
                    Char('f'),
                ),
                ("F2", "Save", Save),
                ("Esc", "Back", Esc),
            ],
        }
    }
}
