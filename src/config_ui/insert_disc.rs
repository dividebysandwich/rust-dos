//! The disc to put in a drive, picked over the program that asks for it:
//! what Ctrl+F4 opens for a drive whose next disc it can't tell
//! (`Bus::next_disc`). The images beside the one in the drive are listed
//! (disc_sets.rs), and the last row picks another file.

use super::draw::{self, Grid};
use super::{ConfigUi, Hit, Host, Pick, Target, UiKey};
use crate::{disc_names, disc_sets};
use crate::disk::{DriveInfo, DriveKind, Picked};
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

    pub(super) fn drive(&self) -> u8 {
        self.drives[self.at].drive
    }

    /// The image in the drive.
    pub(super) fn current(&self) -> &Path {
        let info = &self.drives[self.at];
        &info.images[info.image_index]
    }

    /// List the images for the drive shown: those that were in it, then
    /// the others beside the one in it that aren't in another drive.
    fn list(&mut self) {
        let others = self.drives.iter().enumerate().filter(|(i, _)| *i != self.at);
        let elsewhere: Vec<&PathBuf> = others.flat_map(|(_, info)| &info.images).collect();
        let info = &self.drives[self.at];
        let current = self.current().to_path_buf();
        let mut images: Vec<PathBuf> =
            info.images.iter().filter(|image| **image != current).cloned().collect();
        for image in disc_sets::choices(&current, info.kind, self.within.as_deref()) {
            if !images.contains(&image) && !elsewhere.contains(&&image) {
                images.push(image);
            }
        }
        self.images = images;
        self.row = 0;
    }

    /// The image in the drive and those listed.
    fn all(&self) -> Vec<PathBuf> {
        let mut all = vec![self.current().to_path_buf()];
        all.extend(self.images.iter().cloned());
        all
    }

    /// The window's title.
    pub(super) fn title(&self) -> String {
        let info = &self.drives[self.at];
        let what = if info.kind == DriveKind::CdRom { "disc" } else { "disk" };
        format!(" Insert a {} in {} ", what, info.name())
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
        // What was open over the window would hide it or take the keys.
        self.put_away_manual();
        self.manual = None;
        self.setup = None;
        self.glide_box = None;
        self.outside_box = None;
        self.suggest = None;
        self.confirm_launch = None;
        self.pull = None;
        self.chooser = None;
        self.browser = None;
        self.popup = None;
        self.help = None;
        self.status = None;
        self.insert_disc.is_some()
    }

    pub(super) fn insert_disc_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let visible = self.visible.max(1);
        let Some(insert) = &mut self.insert_disc else { return };
        match key {
            UiKey::Esc => self.close(),
            UiKey::Left => insert.step(insert.drives.len() - 1),
            UiKey::Right => insert.step(1),
            UiKey::Enter => match insert.images.get(insert.row).cloned() {
                Some(image) => self.insert_picked(&image, Picked::Offered, host),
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
    pub(super) fn insert_picked(&mut self, path: &Path, picked: Picked, host: &mut dyn Host) {
        let Some(insert) = &self.insert_disc else { return };
        match host.insert_disc(insert.drives[insert.at].drive, path, picked) {
            Ok(message) => {
                self.close();
                self.notice = Some(message);
            }
            Err(e) => self.error(e),
        }
    }

    /// The disc in the drive, in the place of the tabs, with the arrows to
    /// the other drives.
    pub(super) fn draw_disc_now(&mut self, g: &mut Grid, row: usize) {
        let Some(insert) = &self.insert_disc else { return };
        let mut col = 2;
        // The file browser has the arrows for the host's drives.
        if insert.has_drives() && self.browser.is_none() {
            for (char, key) in [(0x11, UiKey::Left), (0x10, UiKey::Right)] {
                g.char(col, row, char, draw::KEY);
                self.hits.push(Hit { row, col, width: 1, target: Target::Key(key) });
                col += 2;
            }
        }
        let col = g.text(col, row, "In it now: ", draw::DIM);
        let room = g.cols.saturating_sub(col + 2);
        let name = disc_names::in_list(insert.current(), &insert.all(), room);
        g.text_to(col, row, &name, draw::DIM, g.cols - 2);
    }

    pub(super) fn draw_insert_disc(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(insert) = &self.insert_disc else { return };
        let cols = g.cols;
        let shown = content.len().max(1);
        let scroll = (insert.row + 1).saturating_sub(shown);
        let all = insert.all();
        let mut hits = Vec::new();
        for i in scroll..insert.rows().min(scroll + shown) {
            let row = content.start + i - scroll;
            if i == insert.row {
                g.background(1, row, cols - 2, draw::SELECT);
            }
            hits.push(Hit { row, col: 1, width: cols - 2, target: Target::Row(i) });
            match insert.images.get(i) {
                Some(image) => {
                    let name = disc_names::in_list(image, &all, cols - 4);
                    g.text_to(2, row, &name, draw::BRIGHT, cols - 2);
                }
                None => {
                    g.text(2, row, "Pick another file...", draw::KEY);
                }
            }
        }
        self.hits.extend(hits);
    }

    /// The drives changed outside the window: show the one asked for as it
    /// is now, or the page under it if it is gone.
    pub(super) fn refresh_insert_disc(&mut self, host: &dyn Host) {
        if let Some(drive) = self.insert_disc.as_ref().map(InsertDisc::drive) {
            self.show_insert_disc(drive, host);
        }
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
