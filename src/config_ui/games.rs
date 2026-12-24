//! The settings window's Games page: the game profiles, launched with
//! Enter, made from the current settings with Ins, deleted with Del,
//! their manuals shown with M (manual.rs), and taken back to how they
//! were installed with R.

use super::dialog::TextField;
use super::draw::{self, Grid};
use super::{ConfigUi, Hit, Host, Target, UiKey, fit};
use crate::games::NewGame;

/// The new game dialog's controls, in focus order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameField {
    Name,
    Directory,
    Command,
    Year,
    Publisher,
    Notes,
    Create,
    Cancel,
}

const FIELDS: [GameField; 8] = [
    GameField::Name,
    GameField::Directory,
    GameField::Command,
    GameField::Year,
    GameField::Publisher,
    GameField::Notes,
    GameField::Create,
    GameField::Cancel,
];

/// Making a profile of the current settings: the game's name, its
/// directory and its command, and for the almanac its year, publisher
/// and the player's notes.
pub struct GameDialog {
    pub name: TextField,
    pub directory: TextField,
    pub command: TextField,
    pub year: TextField,
    pub publisher: TextField,
    pub notes: TextField,
    pub focus: GameField,
    /// Opened to map the buttons of the game playing, which has no
    /// profile: the mapping's editor opens on the new one.
    pub for_pad: bool,
}

impl GameDialog {
    pub fn new(directory: &str) -> Self {
        Self {
            name: TextField::default(),
            directory: TextField::new(directory),
            command: TextField::default(),
            year: TextField::default(),
            publisher: TextField::default(),
            notes: TextField::default(),
            focus: GameField::Name,
            for_pad: false,
        }
    }

    fn field(&mut self) -> Option<&mut TextField> {
        match self.focus {
            GameField::Name => Some(&mut self.name),
            GameField::Directory => Some(&mut self.directory),
            GameField::Command => Some(&mut self.command),
            GameField::Year => Some(&mut self.year),
            GameField::Publisher => Some(&mut self.publisher),
            GameField::Notes => Some(&mut self.notes),
            _ => None,
        }
    }

    fn step_focus(&mut self, dir: isize) {
        let at = FIELDS.iter().position(|&f| f == self.focus).unwrap_or(0) as isize;
        self.focus = FIELDS[(at + dir).rem_euclid(FIELDS.len() as isize) as usize];
    }

    pub fn game(&self) -> NewGame {
        NewGame {
            name: self.name.text(),
            directory: self.directory.text(),
            command: self.command.text(),
            year: self.year.text(),
            publisher: self.publisher.text(),
            notes: self.notes.text(),
        }
    }
}

impl ConfigUi {
    /// The profiles and the running game as the frontend has them now.
    /// Read the programs Windows setups installed (`Host::
    /// refresh_installed`), once a time the window opens, when the Games
    /// page shows: reading them can mean reading programs whole for
    /// their icons, which the other pages don't need.
    pub fn read_installed(&mut self, host: &mut dyn Host) {
        if self.open && self.page == super::Page::Games && !self.installed_read {
            self.installed_read = true;
            host.refresh_installed();
            self.installed = host.installed_programs();
            self.row = self.row.min(self.row_count().saturating_sub(1));
        }
    }

    /// Start the game `id`: after the choice of how, or the question about
    /// the program running, where there is one.
    pub(super) fn launch_selected(&mut self, id: &str, host: &mut dyn Host) {
        if self.show_launch(id, host) {
            return;
        }
        if host.program_running() {
            self.status = None;
            return self.confirm_game_launch(id);
        }
        match host.launch_game(id) {
            Ok(message) => {
                self.close();
                self.notice = Some(message);
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn refresh_games(&mut self, host: &dyn Host) {
        self.games = host.games();
        self.active_game = host.active_game();
        self.config_sources = host.config_sources();
        self.disc_games = self.frontend.host_files && host.makes_disc_games();
        let layer = host.profile_layer();
        // What R did and F2 didn't save went with the run it was done in.
        let run = |l: &Option<crate::games::ProfileLayer>| l.as_ref().map(|l| l.run.clone());
        if run(&layer) != run(&self.profile_layer) {
            self.inherit.clear();
        }
        self.profile_layer = layer;
        self.known_good = host.known_good();
        self.installed = host.installed_programs();
        self.row = self.row.min(self.row_count().saturating_sub(1));
    }

    pub(super) fn games_key(&mut self, key: UiKey, host: &mut dyn Host) {
        // Del and R asked first; Enter deletes or resets, anything else
        // keeps the game.
        if let Some(i) = self.confirm_delete.take() {
            if key == UiKey::Enter
                && let Some(game) = self.games.get(i).cloned()
                && std::mem::take(&mut self.confirm_reset)
            {
                match host.reset_game(&game.id) {
                    Ok(()) => self.info(format!("{} is as it was installed", game.name)),
                    Err(e) => self.error(e),
                }
            } else if key == UiKey::Enter
                && let Some(game) = self.games.get(i).cloned()
            {
                match host.delete_game(&game.id) {
                    Ok(()) => {
                        self.refresh_games(host);
                        self.info(format!("{} has been deleted", game.name));
                    }
                    Err(e) => self.error(e),
                }
            } else {
                self.status = None;
            }
            return;
        }
        if matches!(key, UiKey::Char('c' | 'C'))
            && let Some(text) = &self.config_sources
        {
            self.help = Some(super::help::HelpView::of_text(
                "Active configuration".into(),
                text.clone(),
            ));
            return;
        }
        if self.restore_row() == Some(self.row) {
            if key == UiKey::Enter {
                self.confirm_known_good = true;
                self.status = None;
            }
            return;
        }
        if self.row >= self.installed_base() {
            let row = self.row - self.installed_base();
            self.installed_key(key, row, host);
            return;
        }
        let selected = self.games.get(self.row).cloned();
        // The rows after "+ New game": importing one set up for DOSBox,
        // and making one from its disc images.
        if key == UiKey::Enter && self.row == self.games.len() + 1 {
            self.open_browser(super::Pick::ImportGame);
            return;
        }
        if key == UiKey::Enter && self.disc_games && self.row == self.games.len() + 2 {
            self.open_browser(super::Pick::DiscFolder);
            return;
        }
        if key == UiKey::Enter && self.disc_games && self.row == self.games.len() + 3 {
            self.open_browser(super::Pick::InstallerFile);
            return;
        }
        match (key, selected) {
            (UiKey::Insert, _) | (UiKey::Enter, None) => {
                self.status = None;
                self.game_dialog = Some(GameDialog::new(&host.current_directory()));
            }
            (UiKey::Enter, Some(game)) => {
                if !self.asks_for_needed_drive(&game.id, host)
                    && !self.show_unfinished(&game.id, host)
                {
                    self.launch_selected(&game.id, host);
                }
            }
            (UiKey::Delete, Some(game)) => {
                self.confirm_delete = Some(self.row);
                self.confirm_reset = false;
                self.error(format!("Delete {}? Enter deletes it, Esc keeps it", game.name));
            }
            (UiKey::Char('m' | 'M'), Some(game)) => self.open_manuals(&game.id, &game.name, host, false),
            (UiKey::Char('p' | 'P'), Some(game)) => {
                self.open_pad_editor(&game.id, &game.name, host)
            }
            (UiKey::Char('r' | 'R'), Some(game)) => {
                if self.active_game.as_deref() == Some(game.id.as_str()) {
                    self.error(format!("{} is running: reset it once it has ended", game.name));
                    return;
                }
                self.confirm_delete = Some(self.row);
                self.confirm_reset = true;
                self.error(format!("Reset {}, deleting its saves and changes? Enter resets it, Esc keeps them", game.name));
            }
            _ => {}
        }
    }

    pub(super) fn game_dialog_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(dialog) = &mut self.game_dialog else { return };
        if let Some(field) = dialog.field()
            && field.key(key)
        {
            return;
        }
        match key {
            UiKey::Esc => {
                self.game_dialog = None;
                self.status = None;
            }
            UiKey::Tab | UiKey::Down => dialog.step_focus(1),
            UiKey::BackTab | UiKey::Up => dialog.step_focus(-1),
            UiKey::Enter if dialog.focus == GameField::Cancel => {
                self.game_dialog = None;
                self.status = None;
            }
            UiKey::Enter if dialog.focus == GameField::Create || dialog.focus == GameField::Command => {
                let game = dialog.game();
                let for_pad = dialog.for_pad;
                match host.create_game(&game, &self.settings) {
                    Ok(id) => {
                        self.game_dialog = None;
                        self.refresh_games(host);
                        // Opened from the Emulator page, whose row stays.
                        if for_pad {
                            self.open_pad_editor(&id, game.name.trim(), host);
                            if self.pad_editor.is_some() {
                                self.info(format!(
                                    "{} has its profile: its mapping works once Games launches it",
                                    game.name.trim()
                                ));
                            }
                            return;
                        }
                        if let Some(i) = self.games.iter().position(|g| g.id == id) {
                            self.row = i;
                        }
                        self.info(format!("{} has its profile: Enter launches it", game.name.trim()));
                    }
                    Err(e) => self.error(e),
                }
            }
            UiKey::Enter => dialog.step_focus(1),
            _ => {}
        }
    }

    pub(super) fn draw_games(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let cols = g.cols;
        // Under a heading, with a blank row before the new and import rows
        // and before *Installed in Windows*: three rows the list doesn't
        // have.
        Self::keep_visible(&mut self.scroll, self.row, content.len().saturating_sub(3));
        let command_col = 30.min(cols / 2);
        let base = self.installed_base();
        let gaps = [self.games.len(), base];
        let mut screen = content.start + 1;
        let mut placed = Vec::new();
        for i in self.scroll..self.row_count() {
            // A blank row before a part, unless it is the first shown.
            if gaps.contains(&i) && i > self.scroll && i > 0 {
                screen += 1;
            }
            if screen >= content.end {
                break;
            }
            placed.push((i, screen));
            screen += 1;
        }
        // The heading is the profiles' while any of their rows shows.
        if placed.first().is_some_and(|&(i, _)| i < base) {
            g.text(2, content.start, "Game profiles", draw::NOTE);
        }
        if self.config_sources.is_some() {
            let label = if self.active_game.is_some() {
                "[C] Merged config"
            } else if self.config_file.is_some() {
                "[C] Single config"
            } else {
                "[C] No config"
            };
            let col = cols.saturating_sub(label.len() + 2);
            if col > 15 {
                g.text(col, content.start, label, draw::KEY);
                self.hits.push(Hit {
                    row: content.start,
                    col,
                    width: label.len(),
                    target: Target::Key(UiKey::Char('c')),
                });
            }
        }
        let mut installed = Vec::new();
        for (i, row) in placed {
            if i >= base {
                installed.push((i, row));
                continue;
            }
            if i == self.row {
                self.select_row(g, row);
            }
            self.hits.push(Hit { row, col: 1, width: cols - 2, target: Target::Row(i) });
            if self.restore_row() == Some(i) {
                g.text(2, row, &self.restore_label(), draw::ERROR);
                continue;
            }
            let Some(game) = self.games.get(i) else {
                let text = match i - self.games.len() {
                    0 => "+ New game from the current settings...",
                    1 => "+ Import a game's package, a GOG game or DOSBox .conf...",
                    2 => "+ Install a game from its CD images, with the almanac's settings...",
                    _ => "+ Install a game from an installer file, such as SETUP.EXE...",
                };
                g.text(2, row, text, draw::KEY);
                continue;
            };
            let running = self.active_game.as_deref() == Some(game.id.as_str());
            g.text_to(2, row, &fit(&game.name, command_col - 3), draw::BRIGHT, command_col - 1);
            let end = if running { cols - 11 } else { cols - 2 };
            g.text_to(command_col, row, &fit(&game.command, end.saturating_sub(command_col + 1)), draw::DIM, end);
            if running {
                g.text(cols - 10, row, "running", draw::GOOD);
            }
        }
        self.draw_installed(g, &installed);
        self.draw_scrollbar(g, content, self.scroll, self.row_count());
    }

    pub(super) fn draw_game_dialog(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(dialog) = &self.game_dialog else { return };
        let cols = g.cols;
        let top = content.start;
        let value_col = 16.min(cols / 3);
        let width = (cols - 3).saturating_sub(value_col).min(40);
        g.text(2, top, "A new game, with the settings as they are now", draw::BRIGHT);
        let mut hits = Vec::new();
        let rows = [
            (GameField::Name, "Name", &dialog.name, "Commander Keen 4"),
            (GameField::Directory, "Directory", &dialog.directory, "C:\\KEEN4"),
            (GameField::Command, "Command", &dialog.command, "KEEN4E"),
            (
                GameField::Year,
                "Year",
                &dialog.year,
                "1991 (for the almanac)",
            ),
            (
                GameField::Publisher,
                "Publisher",
                &dialog.publisher,
                "Apogee",
            ),
            (
                GameField::Notes,
                "Notes",
                &dialog.notes,
                "How it plays, what it needs",
            ),
        ];
        for (i, (field, label, text, example)) in rows.into_iter().enumerate() {
            let row = top + 2 + i;
            if row >= content.end {
                break;
            }
            let focused = dialog.focus == field;
            g.text(4, row, label, if focused { draw::BRIGHT } else { draw::TEXT });
            g.background(value_col, row, width, draw::FIELD);
            let (shown, cursor) = text.view(width);
            if shown.is_empty() && !focused {
                g.text_to(value_col, row, example, draw::DIM, value_col + width);
            }
            g.text_to(value_col, row, &shown, draw::BRIGHT, value_col + width);
            if focused {
                g.background(value_col + cursor, row, 1, draw::SELECT);
            }
            hits.push(Hit { row, col: value_col, width, target: Target::GameField(field) });
        }
        let row = top + 9;
        if row < content.end {
            let mut col = value_col;
            for (field, text) in [(GameField::Create, "[ Create ]"), (GameField::Cancel, "[ Cancel ]")] {
                let focused = dialog.focus == field;
                if focused {
                    g.background(col, row, text.len(), draw::SELECT);
                }
                g.text(col, row, text, if focused { draw::BRIGHT } else { draw::KEY });
                hits.push(Hit { row, col, width: text.len(), target: Target::GameField(field) });
                col += text.len() + 2;
            }
        }
        let notes = [
            "It keeps the settings that differ from the configuration file's,",
            "the drives changed since, and C:, the game's drive and the CDs.",
            "Every other setting still comes from the configuration file.",
            "While the game plays, F2 saves to it.",
            "Year, publisher and notes go with its reports to the almanac.",
        ];
        for (i, line) in notes.into_iter().enumerate() {
            if top + 11 + i < content.end {
                g.text_to(4, top + 11 + i, line, draw::DIM, cols - 2);
            }
        }
        self.hits.extend(hits);
    }

    /// A click on a control of the new game dialog.
    pub(super) fn game_field_clicked(&mut self, field: GameField, host: &mut dyn Host) {
        if let Some(dialog) = &mut self.game_dialog {
            dialog.focus = field;
            if matches!(field, GameField::Create | GameField::Cancel) {
                self.key(UiKey::Enter, host);
            }
        }
    }
}
