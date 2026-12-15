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
use std::path::{Path, PathBuf};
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
    /// What the player should know, as the window says it.
    pub notes: Vec<String>,
}

impl DiscGame {
    /// The profile's id: its file's name.
    pub fn id(&self) -> Option<String> {
        let profile = self.files.first()?;
        Some(profile.path.file_stem()?.to_string_lossy().into_owned())
    }

    /// Publish a complete new profile. Another preview may have taken
    /// the same name while the player was deciding.
    pub fn save(&self) -> Result<String, String> {
        let id = self.id().ok_or("There is no profile to write")?;
        let profile = &self.files[0];
        let path = &profile.path;
        let error = |e: std::io::Error| format!("{}: {}", path.display(), e);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(error)?;
        }
        if let Some(folder) = &self.c_folder {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {}", folder.display(), e))?;
        }
        create_profile(path, profile.text.as_bytes()).map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                "Profile already exists. Cancel and check the Games list.".to_string()
            }
            _ => error(e),
        })?;
        Ok(id)
    }
}

/// Finish writing beside the destination before exposing the profile
/// to the Games list. Only clean up a temporary file we created.
fn create_profile(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::fs;
    use std::io::Write;

    let id = crate::games::new_uuid().ok_or_else(|| std::io::Error::other("No temporary name"))?;
    let temp = path.with_file_name(format!(".rust-dos-{id}.tmp"));
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(text).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| publish_new(&temp, path));
    let _ = fs::remove_file(temp);
    result
}

/// Publish without replacement, even on a volume without hard links.
/// Where exclusive rename is unavailable, creating a link also fails
/// if the destination has been taken.
#[cfg(not(windows))]
fn publish_new(temp: &Path, path: &Path) -> std::io::Result<()> {
    #[cfg(any(
        target_os = "macos",
        all(target_os = "linux", any(target_env = "gnu", target_env = "musl"))
    ))]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let from = CString::new(temp.as_os_str().as_bytes())?;
        let to = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: Both strings are live and null-terminated.
        #[cfg(target_os = "macos")]
        let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
        #[cfg(target_os = "linux")]
        let result = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP) => {}
            _ => return Err(error),
        }
    }
    std::fs::hard_link(temp, path)
}

/// Windows supports a move without replacement even on FAT volumes,
/// where a hard link would fail.
#[cfg(windows)]
fn publish_new(temp: &Path, path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // canonicalize gives MoveFileW a verbatim path even beyond MAX_PATH.
    // The staging file is a sibling. Reuse its resolved parent without
    // opening the destination, which must still be absent.
    let source = temp.canonicalize()?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("Missing profile filename"))?;
    let from = wide(&source);
    let to = wide(&source.with_file_name(name));
    // SAFETY: Both null-terminated buffers live through the call.
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// What the host made of a `DiscRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscAnswer {
    Made(DiscGame),
    /// A profile for this folder is already in Games, by id.
    Existing(String),
    /// The almanac has several games of the name: one is to be picked.
    Several(Vec<GameSummary>),
    LookupFailed(String),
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
    can_use_local: bool,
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
        if self.asking.is_none() && (self.can_use_local || !self.several.is_empty()) {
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
            .find(|r| matches!(r, DiscRow::Game(_) | DiscRow::OwnSettings | DiscRow::Create))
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
            can_use_local: false,
            focus: DiscRow::Cancel,
        };
        ask(&mut view, host);
        self.disc_game = Some(view);
    }

    /// The host's answer, once it has one.
    pub(super) fn poll_disc_game(&mut self, host: &dyn Host) {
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
            DiscAnswer::Existing(id) => {
                self.disc_game = None;
                self.refresh_games(host);
                if let Some(i) = self.games.iter().position(|g| g.id == id) {
                    self.row = i;
                    self.info("Already listed. Enter starts it. F2 saves changes while playing.");
                } else {
                    self.error("The profile changed. Pick the folder again.");
                }
                return;
            }
            DiscAnswer::Made(made) => {
                view.several.clear();
                view.made = Some(made);
            }
            DiscAnswer::Several(games) => {
                view.made = None;
                view.several = games;
            }
            DiscAnswer::LookupFailed(e) => {
                view.made = None;
                view.failed = Some(e);
                view.can_use_local = true;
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
                    .map(|i| i as isize);
                let next = match key {
                    UiKey::Left => at.unwrap_or(0) - 1,
                    _ => at.unwrap_or(-1) + 1,
                };
                let next = made.installers[next.rem_euclid(n) as usize].clone();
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
                view.request.slug = None;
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
                        let mut message = format!("{} has its profile: Enter starts it", made.name);
                        if let Some(installer) = &made.installer {
                            message.push_str(&format!(", and its first start runs {installer}"));
                        }
                        self.info(message);
                    }
                    Err(e) => {
                        self.refresh_games(host);
                        self.error(e);
                    }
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
                let text = profile.path.display().to_string();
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
                    (DiscRow::Game(i), format!("{}  [{}]", text, game.slug))
                })
                .collect();
            lines.push((
                DiscRow::OwnSettings,
                "None of these: Rust-DOS's own settings".to_string(),
            ));
            let room = content.end.saturating_sub(row + 3);
            let focus = lines.iter().position(|(r, _)| *r == view.focus).unwrap_or(0);
            let first = (focus + 1).saturating_sub(room);
            for (target, text) in lines.into_iter().skip(first).take(room) {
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
        let mut col = if view.can_use_local { 4 } else { value_col };
        let buttons: Vec<(DiscRow, &str)> = view
            .rows()
            .into_iter()
            .filter_map(|r| match r {
                DiscRow::Create => Some((r, "[ Create ]")),
                DiscRow::OwnSettings if view.can_use_local => Some((r, "[ Use local settings ]")),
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
    view.can_use_local = false;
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
        Err(e) => {
            view.made = None;
            view.failed = Some(format!("Can't make the profile: {}", e));
        }
    }
    view.settle_focus();
}
