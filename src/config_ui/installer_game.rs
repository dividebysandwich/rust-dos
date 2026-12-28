//! The Games page's *Install a game from an installer file*: a game
//! profile made from an installer on the host, with no CD
//! (crate::installer_game). The player gives the game's name and the
//! folder to install into, both filled in to start from, and Install
//! makes the profile and runs the installer. Once that has ended, the
//! window asks which program starts the game (`show_unfinished`).

use super::dialog::TextField;
use super::draw::{self, Grid};
use super::rooms::wrap;
use super::{ConfigUi, Hit, Host, Pick, Target, UiKey, fit};
use crate::installer_game;
use crate::mount::expand_host_path;
use std::path::{Path, PathBuf};

/// The controls, in focus order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InstallerField {
    Name,
    Folder,
    Browse,
    Install,
    Cancel,
}

const FIELDS: [InstallerField; 5] = [
    InstallerField::Name,
    InstallerField::Folder,
    InstallerField::Browse,
    InstallerField::Install,
    InstallerField::Cancel,
];

pub struct InstallerView {
    installer: PathBuf,
    /// Whether the installer is a Windows program, whose profile gets the
    /// settings Windows games want.
    windows: bool,
    pub(super) name: TextField,
    pub(super) folder: TextField,
    /// The folder that the one offered is in (`installer_game::base_for`).
    base: PathBuf,
    /// The folder follows the name until the player gives another.
    own_folder: bool,
    pub(super) focus: InstallerField,
}

impl InstallerView {
    /// Where the folder's browser starts: the folder that the one offered
    /// would be in, as that one isn't there yet.
    pub(super) fn browse_from(&self) -> String {
        self.base.display().to_string()
    }

    /// What Enter does in the field with the cursor.
    pub(super) fn enter_hint(&self) -> &'static str {
        match self.focus {
            InstallerField::Name | InstallerField::Folder => "Next",
            InstallerField::Browse => "Browse",
            InstallerField::Install => "Install",
            InstallerField::Cancel => "Cancel",
        }
    }

    fn step_focus(&mut self, dir: isize) {
        let at = FIELDS.iter().position(|&f| f == self.focus).unwrap_or(0) as isize;
        self.focus = FIELDS[(at + dir).rem_euclid(FIELDS.len() as isize) as usize];
    }

    /// Edit the field with the cursor. False for a key it doesn't take.
    fn edit(&mut self, key: UiKey) -> bool {
        match self.focus {
            InstallerField::Name => {
                let taken = self.name.key(key);
                if taken && !self.own_folder {
                    let folder =
                        installer_game::folder_for(&self.installer, &self.base, &self.name.text());
                    self.folder = TextField::new(&folder.display().to_string());
                }
                taken
            }
            InstallerField::Folder => {
                let taken = self.folder.key(key);
                self.own_folder |= taken;
                taken
            }
            _ => false,
        }
    }
}

impl ConfigUi {
    /// An installer picked: ask for the game's name and folder.
    pub(super) fn open_installer_game(&mut self, installer: &Path) {
        let windows = match installer_game::platform(installer) {
            Ok(platform) => platform.starts_with("win"),
            Err(e) => return self.error(e),
        };
        self.status = None;
        let name = installer_game::name_of(installer);
        let kept = crate::games::kept_root();
        let base = installer_game::base_for(installer, self.home.as_deref(), kept.as_deref());
        let folder = installer_game::folder_for(installer, &base, &name);
        self.installer_game = Some(InstallerView {
            installer: installer.to_path_buf(),
            windows,
            name: TextField::new(&name),
            folder: TextField::new(&folder.display().to_string()),
            base,
            own_folder: false,
            focus: InstallerField::Name,
        });
    }

    pub(super) fn install_folder_picked(&mut self, folder: &Path) {
        if let Some(view) = &mut self.installer_game {
            view.folder = TextField::new(&folder.display().to_string());
            view.own_folder = true;
            view.focus = InstallerField::Install;
        }
    }

    pub(super) fn installer_game_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(view) = &mut self.installer_game else {
            return;
        };
        if view.edit(key) {
            return;
        }
        match (key, view.focus) {
            (UiKey::Esc, _) | (UiKey::Enter, InstallerField::Cancel) => {
                self.installer_game = None;
                self.status = None;
            }
            (UiKey::Tab | UiKey::Down, _) => view.step_focus(1),
            (UiKey::BackTab | UiKey::Up, _) => view.step_focus(-1),
            // On to the next field, so that the folder is seen before the
            // installer runs.
            (UiKey::Enter, InstallerField::Name) => view.focus = InstallerField::Folder,
            (UiKey::Enter, InstallerField::Folder) => view.focus = InstallerField::Install,
            (UiKey::Enter, InstallerField::Browse) => self.open_browser(Pick::InstallFolder),
            (UiKey::Enter, _) => {
                let folder = view.folder.text();
                let folder = expand_host_path(folder.trim(), Path::new(""), self.home.as_deref());
                match host.add_installer_game(&view.installer, &view.name.text(), &folder) {
                    Ok(id) => {
                        self.installer_game = None;
                        self.refresh_games(&*host);
                        if let Some(i) = self.games.iter().position(|g| g.id == id) {
                            self.row = i;
                        }
                        self.launch_selected(&id, host);
                    }
                    Err(e) => self.error(e),
                }
            }
            _ => {}
        }
    }

    pub(super) fn installer_field_clicked(&mut self, field: InstallerField, host: &mut dyn Host) {
        let Some(view) = &mut self.installer_game else {
            return;
        };
        view.focus = field;
        if !matches!(field, InstallerField::Name | InstallerField::Folder) {
            self.key(UiKey::Enter, host);
        }
    }

    pub(super) fn draw_installer_game(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(view) = &self.installer_game else {
            return;
        };
        let end = g.cols - 2;
        let value_col = 17;
        let width = end.saturating_sub(value_col + 1);
        let top = content.start;
        let title = "Install a game from an installer file";
        g.text_to(2, top, title, draw::BRIGHT, end);
        let mut hits = Vec::new();
        g.text(4, top + 2, "Installer", draw::TEXT);
        // The end of a long path says which file it is.
        let installer = view.installer.display().to_string();
        let long = installer.chars().count().saturating_sub(width);
        let shown: String = installer.chars().skip(long).collect();
        g.text_to(value_col, top + 2, &shown, draw::TEXT, end);
        let fields = [
            (InstallerField::Name, "Game's name", &view.name),
            (InstallerField::Folder, "Install into", &view.folder),
        ];
        for (i, (field, label, text)) in fields.into_iter().enumerate() {
            let row = top + 3 + i;
            let focused = view.focus == field;
            g.text(
                4,
                row,
                label,
                if focused { draw::BRIGHT } else { draw::TEXT },
            );
            g.background(value_col, row, width, draw::FIELD);
            let (shown, cursor) = text.view(width);
            g.text_to(value_col, row, &shown, draw::BRIGHT, value_col + width);
            if focused {
                g.background(value_col + cursor, row, 1, draw::SELECT);
            }
            hits.push(Hit {
                row,
                col: value_col,
                width,
                target: Target::InstallerField(field),
            });
        }
        let mut button =
            |g: &mut Grid, field: InstallerField, col: usize, row: usize, text: &str| {
                let focused = view.focus == field;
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
                    target: Target::InstallerField(field),
                });
            };
        button(
            g,
            InstallerField::Browse,
            value_col,
            top + 5,
            "[ Browse... ]",
        );
        button(
            g,
            InstallerField::Install,
            value_col,
            top + 7,
            "[ Install ]",
        );
        button(
            g,
            InstallerField::Cancel,
            value_col + 13,
            top + 7,
            "[ Cancel ]",
        );
        let machine = match view.windows {
            true => {
                "It is a Windows program: the game gets a Pentium II with a Voodoo3 and \
                     the built-in Windows 98 SE."
            }
            false => "It is a DOS program: the game gets your own settings.",
        };
        let notes = [
            machine,
            "The folder to install into is the game's drive C:, and the installer's folder its \
             drive D:. If the installer asks for a drive, take C.",
            "Once the installer has ended, pick the program that starts the game. Keep the \
             installer's folder: the game doesn't start without it.",
        ];
        let mut row = top + 9;
        for note in notes {
            for line in wrap(note, end - 4, 3) {
                if row < content.end {
                    g.text_to(4, row, &fit(&line, end - 4), draw::DIM, end);
                }
                row += 1;
            }
        }
        self.hits.extend(hits);
    }
}
