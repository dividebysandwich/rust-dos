//! The disc to put in a drive, picked over the program that asks for it:
//! what Ctrl+F4 opens for a drive whose next disc it can't tell
//! (`Bus::next_disc`). The images beside the one in the drive are listed
//! (disc_sets.rs), and the last row picks another file.

use super::draw::{self, Grid};
use super::{ConfigUi, Hit, Host, Pick, Target, UiKey, fit};
use crate::disc_sets;
use crate::disk::{DriveInfo, DriveKind};
use std::path::{Path, PathBuf};

pub(super) struct InsertDisc {
    /// The drives whose disc can be changed, and the one shown.
    drives: Vec<DriveInfo>,
    at: usize,
    /// The game's folder (`Host::game_folder`).
    within: Option<PathBuf>,
    images: Vec<PathBuf>,
    row: usize,
}

impl InsertDisc {
    fn new(drive: u8, drives: Vec<DriveInfo>, within: Option<PathBuf>) -> Option<Self> {
        let at = drives.iter().position(|d| d.drive == drive)?;
        let mut insert = Self { drives, at, within, images: Vec::new(), row: 0 };
        insert.list();
        Some(insert)
    }

    /// The image in the drive.
    pub(super) fn current(&self) -> &Path {
        let info = &self.drives[self.at];
        &info.images[info.image_index]
    }

    /// List the images for the drive shown: those that were in it, then
    /// the others beside the one in it.
    fn list(&mut self) {
        let info = &self.drives[self.at];
        let current = self.current().to_path_buf();
        let mut images: Vec<PathBuf> =
            info.images.iter().filter(|image| **image != current).cloned().collect();
        for image in disc_sets::choices(&current, info.kind, self.within.as_deref()) {
            if !images.contains(&image) {
                images.push(image);
            }
        }
        self.images = images;
        self.row = 0;
    }

    /// The images and "Pick another file...".
    fn rows(&self) -> usize {
        self.images.len() + 1
    }

    /// Whether Left and Right change the drive.
    pub(super) fn has_drives(&self) -> bool {
        self.drives.len() > 1
    }

    fn step(&mut self, step: usize) {
        self.at = (self.at + step) % self.drives.len();
        self.list();
    }
}

impl ConfigUi {
    /// Offer the discs for `drive`: whether it has one to change. The
    /// window is open.
    pub fn show_insert_disc(&mut self, drive: u8, host: &dyn Host) -> bool {
        let changes = |d: &DriveInfo| {
            matches!(d.kind, DriveKind::CdRom | DriveKind::Floppy) && !d.images.is_empty()
        };
        let drives = host.drives().into_iter().filter(changes).collect();
        self.insert_disc = InsertDisc::new(drive, drives, host.game_folder());
        self.status = None;
        self.insert_disc.is_some()
    }

    pub(super) fn insert_disc_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let visible = self.visible.saturating_sub(4).max(1);
        let Some(insert) = &mut self.insert_disc else { return };
        match key {
            UiKey::Esc => self.close(),
            UiKey::Left => insert.step(insert.drives.len() - 1),
            UiKey::Right => insert.step(1),
            UiKey::Enter => match insert.images.get(insert.row).cloned() {
                Some(image) => self.insert_picked(&image, host),
                None => self.open_browser(Pick::Disc),
            },
            _ => {
                if let Some(row) = Self::navigate(key, insert.row, insert.rows(), visible) {
                    insert.row = row;
                }
            }
        }
    }

    /// Put the image picked in the drive, and go back to the program.
    pub(super) fn insert_picked(&mut self, path: &Path, host: &mut dyn Host) {
        let Some(insert) = &self.insert_disc else { return };
        match host.insert_disc(insert.drives[insert.at].drive, path) {
            Ok(message) => {
                self.close();
                self.notice = Some(message);
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn draw_insert_disc(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(insert) = &self.insert_disc else { return };
        let cols = g.cols;
        let top = content.start;
        let info = &insert.drives[insert.at];
        let what = if info.kind == DriveKind::CdRom { "disc" } else { "disk" };
        let end = g.text(3, top, &format!("Insert a {} in {}", what, info.name()), draw::BRIGHT);
        let mut hits = Vec::new();
        if insert.has_drives() {
            g.char(end + 2, top, 0x11, draw::KEY);
            hits.push(Hit { row: top, col: end + 2, width: 1, target: Target::Key(UiKey::Left) });
            g.char(end + 4, top, 0x10, draw::KEY);
            hits.push(Hit { row: top, col: end + 4, width: 1, target: Target::Key(UiKey::Right) });
        }
        let name = |path: &Path| {
            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let now = format!("In it now: {}", name(insert.current()));
        g.text_to(3, top + 1, &fit(&now, cols - 6), draw::DIM, cols - 3);

        let first_row = top + 3;
        let shown = content.end.saturating_sub(first_row).max(1);
        let scroll = (insert.row + 1).saturating_sub(shown);
        for i in scroll..insert.rows().min(scroll + shown) {
            let row = first_row + i - scroll;
            if i == insert.row {
                g.background(1, row, cols - 2, draw::SELECT);
            }
            hits.push(Hit { row, col: 1, width: cols - 2, target: Target::Row(i) });
            match insert.images.get(i) {
                Some(image) => {
                    // Discs of one name in folders of their own.
                    let twice = insert.images.iter().filter(|p| name(p) == name(image)).count() > 1;
                    let folder = image.parent().map(name).filter(|_| twice);
                    let text = match folder {
                        Some(folder) => format!("{}  [{}]", name(image), folder),
                        None => name(image),
                    };
                    g.text_to(5, row, &fit(&text, cols - 8), draw::BRIGHT, cols - 3);
                }
                None => {
                    g.text(5, row, "Pick another file...", draw::KEY);
                }
            }
        }
        self.hits.extend(hits);
    }

    /// A click on a row of the list, or on one of its arrows.
    pub(super) fn insert_disc_clicked(&mut self, target: Target, host: &mut dyn Host) {
        match target {
            Target::Row(i) => {
                let Some(insert) = &mut self.insert_disc else { return };
                let was = insert.row == i;
                insert.row = i.min(insert.rows() - 1);
                if was {
                    self.insert_disc_key(UiKey::Enter, host);
                }
            }
            Target::Key(key) => self.key(key, host),
            _ => {}
        }
    }
}
