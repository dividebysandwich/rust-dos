//! The Games page's *Make a game from its CD images*: a game profile made
//! from a folder with a game's disc images, as `rust-dos make-config
//! rust-dos` makes it (main_make_config.rs), with the settings the almanac
//! recommends for the game the folder's name finds. The host makes the
//! profile on a thread of its own, as the almanac is asked; the window
//! shows what it found (the game, the discs, the installer, what the
//! almanac had) and writes the profile on Create. Where the almanac has
//! several games of the name, the player picks one, as `--slug` does; the
//! installer is picked among the programs on the first disc that may be
//! one, as `--installer` gives it.

use super::draw::{self, Grid};
use super::rooms::wrap;
use super::{ConfigUi, Hit, Host, Target, UiKey, fit};
use crate::almanac::GameSummary;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

/// What making a game's profile from its disc images asks of the host
/// (`Host::disc_game`): make-config's options that the window gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscRequest {
    /// The folder with the disc images, named `Name (Year)`.
    pub dir: PathBuf,
    /// The almanac's game, by its slug; None finds it by the folder's
    /// name.
    pub slug: Option<String>,
    /// The installer, as a DOS path; None takes the first found.
    pub installer: Option<String>,
    /// Ask the almanac nothing: Rust-DOS's own settings for the game.
    pub offline: bool,
}

/// The profile the host would write, and what it found on the way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscGame {
    /// The game's name, the almanac's or the folder's.
    pub name: String,
    pub discs: Vec<PathBuf>,
    /// The programs on the first disc that may be its installer, as DOS
    /// paths, and the one the profile runs.
    pub installers: Vec<String>,
    pub installer: Option<String>,
    /// The almanac's game whose settings the profile has.
    pub slug: Option<String>,
    /// The files to write, the profile first, and the folder that is C:.
    pub files: Vec<crate::make_config::File>,
    pub c_folder: Option<PathBuf>,
    /// Whether the profile replaces one made for the folder before.
    pub replaces: bool,
    /// What the player should know, as the window says it.
    pub notes: Vec<String>,
}

impl DiscGame {
    /// The profile's id: its file's name.
    pub fn id(&self) -> Option<String> {
        let profile = self.files.first()?;
        Some(profile.path.file_stem()?.to_string_lossy().into_owned())
    }
}

/// What the host made of a `DiscRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscAnswer {
    Made(DiscGame),
    /// The almanac has several games of the name: one is to be picked.
    Several(Vec<GameSummary>),
    Failed(String),
}

/// The work of making it, which the window runs on a thread of its own.
pub type DiscJob = Box<dyn FnOnce() -> DiscAnswer + Send>;

/// A line of the view that the cursor goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiscRow {
    /// The installer, changed with Left and Right.
    Installer,
    /// One of the almanac's games of the name.
    Game(usize),
    /// None of them: Rust-DOS's own settings.
    OwnSettings,
    Create,
    Cancel,
}

pub struct DiscView {
    pub(super) request: DiscRequest,
    /// What the host made last, while it is what the request asks.
    pub(super) made: Option<DiscGame>,
    /// The almanac's games of the name, to pick from.
    pub(super) several: Vec<GameSummary>,
    pub(super) asking: Option<Receiver<DiscAnswer>>,
    /// Why the last request made nothing.
    pub(super) failed: Option<String>,
    pub(super) focus: DiscRow,
}

impl DiscView {
    fn rows(&self) -> Vec<DiscRow> {
        let mut rows = Vec::new();
        // The installer stays while another is asked for, with the cursor
        // on it.
        if self.made.as_ref().is_some_and(|m| m.installers.len() > 1) {
            rows.push(DiscRow::Installer);
        }
        if self.asking.is_none() && !self.several.is_empty() {
            rows.extend((0..self.several.len()).map(DiscRow::Game));
            rows.push(DiscRow::OwnSettings);
        }
        if self.made.is_some() && self.asking.is_none() {
            rows.push(DiscRow::Create);
        }
        rows.push(DiscRow::Cancel);
        rows
    }

    /// The cursor on a row that is there, the first useful one when it
    /// isn't.
    fn settle_focus(&mut self) {
        if !self.rows().contains(&self.focus) {
            self.focus_first();
        }
    }

    /// The cursor on the first game to pick, else on Create.
    fn focus_first(&mut self) {
        self.focus = self
            .rows()
            .into_iter()
            .find(|r| matches!(r, DiscRow::Game(_) | DiscRow::Create))
            .unwrap_or(DiscRow::Cancel);
    }

    fn step_focus(&mut self, dir: isize) {
        let rows = self.rows();
        let at = rows.iter().position(|&r| r == self.focus).unwrap_or(0) as isize;
        self.focus = rows[(at + dir).rem_euclid(rows.len() as isize) as usize];
    }
}

impl ConfigUi {
    /// A folder picked for *Make a game from its CD images*: ask the host
    /// for its profile.
    pub(super) fn open_disc_game(&mut self, dir: PathBuf, host: &mut dyn Host) {
        self.status = None;
        let mut view = DiscView {
            request: DiscRequest {
                dir,
                ..DiscRequest::default()
            },
            made: None,
            several: Vec::new(),
            asking: None,
            failed: None,
            focus: DiscRow::Cancel,
        };
        ask(&mut view, host);
        self.disc_game = Some(view);
    }

    /// The host's answer, once it has one.
    pub(super) fn poll_disc_game(&mut self) {
        let Some(view) = &mut self.disc_game else {
            return;
        };
        let Some(asking) = &view.asking else { return };
        let answer = match asking.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                DiscAnswer::Failed("making the profile stopped".to_string())
            }
        };
        view.asking = None;
        let on_installer = view.focus == DiscRow::Installer;
        match answer {
            DiscAnswer::Made(made) => {
                view.several.clear();
                view.made = Some(made);
            }
            DiscAnswer::Several(games) => {
                view.made = None;
                view.several = games;
            }
            DiscAnswer::Failed(e) => {
                view.made = None;
                view.failed = Some(e);
            }
        }
        // An answer moves the cursor to what it asks of the player, but
        // for one to another installer, which may be changed again.
        match on_installer {
            true => view.settle_focus(),
            false => view.focus_first(),
        }
    }

    pub(super) fn disc_game_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(view) = &mut self.disc_game else {
            return;
        };
        view.settle_focus();
        match (key, view.focus) {
            (UiKey::Esc, _) | (UiKey::Enter, DiscRow::Cancel) => {
                self.disc_game = None;
                self.status = None;
            }
            (UiKey::Up | UiKey::BackTab, _) => view.step_focus(-1),
            (UiKey::Down | UiKey::Tab, _) => view.step_focus(1),
            (UiKey::Left | UiKey::Right, DiscRow::Installer) if view.asking.is_none() => {
                let Some(made) = &view.made else { return };
                let n = made.installers.len() as isize;
                let at = made
                    .installers
                    .iter()
                    .position(|i| Some(i) == made.installer.as_ref())
                    .unwrap_or(0) as isize;
                let dir = if key == UiKey::Left { -1 } else { 1 };
                let next = made.installers[(at + dir).rem_euclid(n) as usize].clone();
                // The game the almanac found stays, without searching again.
                view.request.slug = view.request.slug.take().or(made.slug.clone());
                view.request.installer = Some(next);
                ask(view, host);
            }
            (UiKey::Enter, DiscRow::Game(i)) => {
                let Some(game) = view.several.get(i) else {
                    return;
                };
                view.request.slug = Some(game.slug.clone());
                ask(view, host);
            }
            (UiKey::Enter, DiscRow::OwnSettings) => {
                view.request.offline = true;
                ask(view, host);
            }
            (UiKey::Enter, DiscRow::Create) => {
                let Some(made) = view.made.clone() else {
                    return;
                };
                match host.add_disc_game(&made) {
                    Ok(id) => {
                        self.disc_game = None;
                        self.refresh_games(host);
                        if let Some(i) = self.games.iter().position(|g| g.id == id) {
                            self.row = i;
                        }
                        let first = match &made.installer {
                            Some(installer) => format!("its first start runs {}", installer),
                            None => "it starts at the prompt".to_string(),
                        };
                        self.info(format!(
                            "{} has its profile: Enter starts it, and {}",
                            made.name, first
                        ));
                    }
                    Err(e) => self.error(e),
                }
            }
            _ => {}
        }
    }

    pub(super) fn disc_game_clicked(&mut self, row: DiscRow, host: &mut dyn Host) {
        let Some(view) = &mut self.disc_game else {
            return;
        };
        if view.focus == row || matches!(row, DiscRow::Create | DiscRow::Cancel) {
            view.focus = row;
            let key = if row == DiscRow::Installer {
                UiKey::Right
            } else {
                UiKey::Enter
            };
            self.key(key, host);
        } else {
            view.focus = row;
        }
    }

    pub(super) fn disc_game_hints(&self) -> Vec<(&'static str, &'static str, UiKey)> {
        let Some(view) = &self.disc_game else {
            return Vec::new();
        };
        let mut hints = match view.focus {
            DiscRow::Installer => vec![("\u{2190}\u{2192}", "Installer", UiKey::Right)],
            DiscRow::Game(_) | DiscRow::OwnSettings => vec![("Enter", "Pick", UiKey::Enter)],
            DiscRow::Create => vec![("Enter", "Create", UiKey::Enter)],
            DiscRow::Cancel => Vec::new(),
        };
        hints.push(("Esc", "Cancel", UiKey::Esc));
        hints
    }

    pub(super) fn draw_disc_game(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(view) = &mut self.disc_game else {
            return;
        };
        view.settle_focus();
        let cols = g.cols;
        // After the longest label, "Installer", even in a narrow window.
        let value_col = 14;
        let end = cols - 2;
        let width = end.saturating_sub(value_col);
        let mut hits = Vec::new();
        let mut row = content.start;
        g.text_to(
            2,
            row,
            "Make a game from its CD images, with the almanac's settings",
            draw::BRIGHT,
            end,
        );
        row += 2;
        let field = |g: &mut Grid, row: &mut usize, label: &str, value: &str, color| {
            if *row < content.end {
                g.text(4, *row, label, draw::TEXT);
                g.text_to(value_col, *row, &fit(value, width), color, end);
            }
            *row += 1;
        };
        let folder = view.request.dir.display().to_string();
        field(g, &mut row, "Folder", &folder, draw::BRIGHT);
        if let Some(made) = &view.made {
            field(g, &mut row, "Game", &made.name, draw::BRIGHT);
            let names: Vec<String> = made
                .discs
                .iter()
                .map(|d| {
                    d.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            field(g, &mut row, "Discs", &names.join(", "), draw::TEXT);
            let installer = made.installer.as_deref().unwrap_or("none found");
            if made.installers.len() > 1 {
                let focused = view.focus == DiscRow::Installer;
                if row < content.end {
                    if focused {
                        g.background(value_col, row, width, draw::SELECT);
                    }
                    g.text(
                        4,
                        row,
                        "Installer",
                        if focused { draw::BRIGHT } else { draw::TEXT },
                    );
                    // The installer whole, and how many there are where
                    // that fits too.
                    let mut text = format!("\u{25C4} {} \u{25BA}", installer);
                    let count = format!("  ({} on the disc)", made.installers.len());
                    if text.chars().count() + count.len() <= width {
                        text.push_str(&count);
                    }
                    g.text_to(value_col, row, &fit(&text, width), draw::KEY, end);
                    hits.push(Hit {
                        row,
                        col: value_col,
                        width,
                        target: Target::DiscRow(DiscRow::Installer),
                    });
                }
                row += 1;
            } else {
                field(g, &mut row, "Installer", installer, draw::TEXT);
            }
            let almanac = match &made.slug {
                Some(slug) => format!("{}/games/{}", crate::almanac::SITE, slug),
                None => "Rust-DOS's own settings".to_string(),
            };
            field(g, &mut row, "Settings", &almanac, draw::TEXT);
            if let Some(profile) = made.files.first() {
                let mut text = profile.path.display().to_string();
                if made.replaces {
                    text.push_str(" (replaces it)");
                }
                field(g, &mut row, "Profile", &text, draw::TEXT);
            }
        }
        row += 1;
        if view.asking.is_some() {
            if row < content.end {
                g.text_to(
                    4,
                    row,
                    &format!("Asking {}...", crate::almanac::SITE),
                    draw::NOTE,
                    end,
                );
            }
            row += 1;
        } else if !view.several.is_empty() {
            if row < content.end {
                g.text_to(
                    4,
                    row,
                    "The almanac has several games of this name: pick one",
                    draw::NOTE,
                    end,
                );
            }
            row += 1;
            let mut lines: Vec<(DiscRow, String)> = view
                .several
                .iter()
                .enumerate()
                .map(|(i, game)| {
                    let text = match game.year {
                        Some(year) => format!("{} ({})", game.name, year),
                        None => game.name.clone(),
                    };
                    (DiscRow::Game(i), text)
                })
                .collect();
            lines.push((
                DiscRow::OwnSettings,
                "None of these: Rust-DOS's own settings".to_string(),
            ));
            for (target, text) in lines {
                if row >= content.end.saturating_sub(3) {
                    break;
                }
                if view.focus == target {
                    g.background(4, row, end - 4, draw::SELECT);
                }
                g.text_to(6, row, &fit(&text, end - 6), draw::BRIGHT, end);
                hits.push(Hit {
                    row,
                    col: 4,
                    width: end - 4,
                    target: Target::DiscRow(target),
                });
                row += 1;
            }
        } else if let Some(e) = &view.failed {
            for line in wrap(e, end - 4, 3) {
                if row < content.end {
                    g.text_to(4, row, &line, draw::ERROR, end);
                }
                row += 1;
            }
        } else if let Some(made) = &view.made {
            // The notes in the rows above the buttons.
            for note in &made.notes {
                let room = content.end.saturating_sub(row + 2).max(1);
                for line in wrap(note, end - 4, room) {
                    if row < content.end.saturating_sub(2) {
                        g.text_to(4, row, &line, draw::DIM, end);
                    }
                    row += 1;
                }
            }
        }
        // The buttons, under the rest or at the bottom.
        let row = (row + 1).min(content.end.saturating_sub(1));
        let mut col = value_col;
        let buttons: Vec<(DiscRow, &str)> = view
            .rows()
            .into_iter()
            .filter_map(|r| match r {
                DiscRow::Create => Some((r, "[ Create ]")),
                DiscRow::Cancel => Some((r, "[ Cancel ]")),
                _ => None,
            })
            .collect();
        for (target, text) in buttons {
            let focused = view.focus == target;
            if focused {
                g.background(col, row, text.len(), draw::SELECT);
            }
            g.text(
                col,
                row,
                text,
                if focused { draw::BRIGHT } else { draw::KEY },
            );
            hits.push(Hit {
                row,
                col,
                width: text.len(),
                target: Target::DiscRow(target),
            });
            col += text.len() + 2;
        }
        self.hits.extend(hits);
    }
}

/// Ask the host for the profile `view.request` asks, on a thread of its
/// own.
fn ask(view: &mut DiscView, host: &mut dyn Host) {
    view.failed = None;
    view.several.clear();
    let job = match host.disc_game(&view.request) {
        Ok(job) => job,
        Err(e) => {
            view.made = None;
            view.failed = Some(e);
            view.settle_focus();
            return;
        }
    };
    let (done, answer) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("disc-game".to_string())
        .spawn(move || {
            let _ = done.send(job());
        });
    match spawned {
        Ok(_) => view.asking = Some(answer),
        Err(e) => view.failed = Some(format!("Can't make the profile: {}", e)),
    }
    view.settle_focus();
}
