//! The Games page's "Installed in Windows": the programs Windows setups
//! installed (win32::installed), by group, each with its icon. Enter on a
//! group opens or closes it; Enter on a program starts it at the prompt
//! as its shortcut would; A (or Ins) makes a game profile that starts it
//! from its `[launch]`. After a setup that installed programs, the window
//! suggests making one.

use super::draw::{self, Grid, Layout};
use super::{ConfigUi, Hit, Host, Target, UiKey, fit};
use crate::video::Frame;
use crate::win32::installed::{InstalledGroup, InstalledItem};

/// Windows' own programs that show a document: a setup's shortcut to one
/// with a file to open is a Read Me or a help, not the game.
const VIEWERS: [&str; 8] = [
    "NOTEPAD.EXE",
    "WRITE.EXE",
    "WORDPAD.EXE",
    "WINHELP.EXE",
    "WINHLP32.EXE",
    "MPLAYER.EXE",
    "PBRUSH.EXE",
    "MSPAINT.EXE",
];

/// A row of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Header,
    Group(usize),
    Item(usize, usize),
}

/// The offer to add a program a setup installed to the games: the
/// programs, and the one selected.
pub(super) struct Suggest {
    pub items: Vec<InstalledItem>,
    pub row: usize,
}

impl ConfigUi {
    /// The first of the Games page's rows that is the section's.
    pub(super) fn installed_base(&self) -> usize {
        self.games.len() + 1 + self.frontend.host_files as usize + self.disc_games as usize
            + self.restore_row().is_some() as usize
    }

    /// The section's rows, in order.
    pub(super) fn installed_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if self.installed.is_empty() {
            return rows;
        }
        rows.push(Row::Header);
        for (g, group) in self.installed.iter().enumerate() {
            rows.push(Row::Group(g));
            if self.installed_open.contains(&open_key(group)) {
                rows.extend((0..group.items.len()).map(|i| Row::Item(g, i)));
            }
        }
        rows
    }

    /// The Games page at the programs the groups `added` have, which a
    /// setup just made (none for WIN, which opens every group). After a
    /// setup the install is remembered and the window offers to add its
    /// programs to the games.
    pub fn show_installed(&mut self, host: &mut dyn Host, added: &[String]) {
        self.show_page(super::Page::Games);
        // Read again: the setup has just added to it.
        self.installed_read = false;
        self.read_installed(host);
        self.refresh_games(&*host);
        // The groups the setup made, on the C: mounted now, named as its
        // links' paths were, whose case can differ from the folder's.
        let made = |g: &InstalledGroup| {
            g.place.is_empty() && added.iter().any(|a| a.eq_ignore_ascii_case(&g.name))
        };
        for group in self.installed.iter().filter(|g| made(g)) {
            let key = open_key(group);
            if !self.installed_open.contains(&key) {
                self.installed_open.push(key);
            }
        }
        // WIN shows every group open.
        if added.is_empty() {
            self.installed_open = self.installed.iter().map(open_key).collect();
        }
        let base = self.installed_base();
        let rows = self.installed_rows();
        let first = rows.iter().position(|r| match r {
            Row::Item(g, _) => added.is_empty() || made(&self.installed[*g]),
            _ => false,
        });
        // With nothing listed, the page's last row.
        let at = first.or(rows.iter().position(|r| *r != Row::Header));
        self.row = at.map_or(self.row_count().saturating_sub(1), |at| base + at);
        if added.is_empty() {
            if self.installed.is_empty() {
                self.info("No Windows setup has installed programs yet");
            }
            return;
        }
        host.remember_install(added);
        self.refresh_games(&*host);
        // A shortcut that opens a document in Windows' own viewer (a Read
        // Me in Notepad, a help file in WinHelp) isn't the game: the
        // list has it, the offer doesn't.
        let viewer = |i: &InstalledItem| {
            let program = i.path.rsplit('\\').next().unwrap_or("");
            !i.arguments.trim().is_empty()
                && VIEWERS.iter().any(|v| program.eq_ignore_ascii_case(v))
        };
        let items: Vec<InstalledItem> = self
            .installed
            .iter()
            .filter(|g| made(g))
            .flat_map(|g| g.items.iter().filter(|i| i.program && !viewer(i)).cloned())
            .collect();
        // Its game first: a setup's own shortcuts (to set it up again or
        // take it away) after the rest.
        let mut items = items;
        let setup = |i: &InstalledItem| {
            let name = i.title.to_ascii_lowercase();
            ["setup", "install", "uninst", "remove"]
                .iter()
                .any(|w| name.contains(w))
        };
        items.sort_by_key(|i| setup(i));
        // Without a configuration file there is nowhere for a profile.
        if !items.is_empty() && host.can_add_games() {
            self.suggest = Some(Suggest { items, row: 0 });
        }
    }

    /// The keys the selected row of the section takes: a group opens or
    /// closes; a program starts and is added to the games, one on
    /// another C: only added; a document takes neither.
    pub(super) fn installed_hints(&self) -> Vec<(&'static str, &'static str, UiKey)> {
        let row = self.row.checked_sub(self.installed_base());
        let mut hints = match row.and_then(|r| self.installed_rows().get(r).copied()) {
            Some(Row::Group(_)) => vec![("Enter", "Open / close", UiKey::Enter)],
            Some(Row::Item(g, i)) => {
                let item = &self.installed[g].items[i];
                match (item.program, item.drives.is_empty()) {
                    (false, _) => Vec::new(),
                    (true, false) => vec![("A", "Add to games", UiKey::Char('a'))],
                    (true, true) => vec![
                        ("Enter", "Start", UiKey::Enter),
                        ("A", "Add to games", UiKey::Char('a')),
                    ],
                }
            }
            _ => Vec::new(),
        };
        hints.extend([(super::PAGE_KEYS, "Page", UiKey::Tab), ("Esc", "Close", UiKey::Esc)]);
        hints
    }

    /// A key on one of the section's rows (`row`, from its first).
    pub(super) fn installed_key(&mut self, key: UiKey, row: usize, host: &mut dyn Host) {
        let Some(&r) = self.installed_rows().get(row) else {
            return;
        };
        match (r, key) {
            (Row::Group(g), UiKey::Enter | UiKey::Left | UiKey::Right) => {
                let name = open_key(&self.installed[g]);
                let open = self.installed_open.contains(&name);
                if open && key != UiKey::Right {
                    self.installed_open.retain(|n| *n != name);
                } else if !open && key != UiKey::Left {
                    self.installed_open.push(name);
                }
            }
            (Row::Item(g, _), UiKey::Left) => {
                let name = open_key(&self.installed[g]);
                self.installed_open.retain(|n| *n != name);
                let rows = self.installed_rows();
                if let Some(at) = rows.iter().position(|r| *r == Row::Group(g)) {
                    self.row = self.installed_base() + at;
                }
            }
            // A document (a README.TXT) has no program to start it at
            // the prompt, nor has a program at a path a `[launch]` can't
            // take.
            (Row::Item(g, i), UiKey::Enter | UiKey::Char('a' | 'A') | UiKey::Insert)
                if !self.installed[g].items[i].program =>
            {
                let why = self.installed[g].items[i].not_startable();
                self.error(why);
            }
            // A different launcher can have its own CD on the same C:.
            // The profile restores its settings and drives together.
            (Row::Item(g, i), UiKey::Enter) if !self.installed[g].items[i].drives.is_empty() => {
                let item = &self.installed[g].items[i];
                let title = &item.title;
                self.error(format!(
                    "{} needs its own settings or drives. Press A to add it to Games.",
                    title
                ));
            }
            (Row::Item(g, i), UiKey::Enter) => {
                let item = self.installed[g].items[i].clone();
                match host.start_installed(&item) {
                    Ok(message) => {
                        self.close();
                        self.notice = Some(message);
                    }
                    Err(e) => self.error(e),
                }
            }
            (Row::Item(g, i), UiKey::Char('a' | 'A') | UiKey::Insert) => {
                let item = self.installed[g].items[i].clone();
                self.add_game(&item, host);
            }
            _ => {}
        }
    }

    /// Draw the section's rows `rows`, each the Games page's row and the
    /// screen row it goes on, the selected one shown so.
    pub(super) fn draw_installed(&mut self, g: &mut Grid, rows: &[(usize, usize)]) {
        let cols = g.cols;
        let all = self.installed_rows();
        let base = self.installed_base();
        for &(i, screen) in rows {
            let Some(&r) = all.get(i - base) else {
                continue;
            };
            if i == self.row {
                self.select_row(g, screen);
            }
            self.hits.push(Hit {
                row: screen,
                col: 1,
                width: cols - 2,
                target: Target::Row(i),
            });
            match r {
                Row::Header => {
                    g.text(2, screen, "Installed in Windows", draw::NOTE);
                    let note = "what Windows setups installed";
                    if cols > note.len() + 26 {
                        g.text(cols - 2 - note.len(), screen, note, draw::DIM);
                    }
                }
                Row::Group(n) => {
                    let group = &self.installed[n];
                    let open = self.installed_open.contains(&open_key(group));
                    g.text(
                        2,
                        screen,
                        if open { "\u{25BC}" } else { "\u{25BA}" },
                        draw::KEY,
                    );
                    let text = format!("{} ({})", group.name, group.items.len());
                    let path_col = 40.min(cols / 2);
                    let end = if group.place.is_empty() {
                        cols - 2
                    } else {
                        path_col - 1
                    };
                    g.text_to(4, screen, &fit(&text, end - 5), draw::BRIGHT, end);
                    if !group.place.is_empty() {
                        let place = format!("C: {}", group.place);
                        g.text_to(
                            path_col,
                            screen,
                            &fit(&place, (cols - 2).saturating_sub(path_col + 1)),
                            draw::DIM,
                            cols - 2,
                        );
                    }
                }
                Row::Item(n, k) => {
                    let item = &self.installed[n].items[k];
                    let title_col = 9;
                    let path_col = 40.min(cols / 2);
                    if let Some(icon) = &item.icon {
                        self.icons.push(((6, screen), icon.clone()));
                    }
                    let color = if item.program {
                        draw::BRIGHT
                    } else {
                        draw::TEXT
                    };
                    g.text_to(
                        title_col,
                        screen,
                        &fit(&item.title, path_col - title_col - 1),
                        color,
                        path_col - 1,
                    );
                    let mut line = item.path.clone();
                    if !item.arguments.is_empty() {
                        line = format!("{} {}", line, item.arguments);
                    }
                    let end = cols - 2;
                    g.text_to(
                        path_col,
                        screen,
                        &fit(&line, end.saturating_sub(path_col + 1)),
                        draw::DIM,
                        end,
                    );
                }
            }
        }
    }

    /// Make a game profile that starts `item`, and select it.
    fn add_game(&mut self, item: &InstalledItem, host: &mut dyn Host) {
        match host.add_installed_game(item, &self.settings) {
            Ok((id, message)) => {
                self.refresh_games(&*host);
                if let Some(i) = self.games.iter().position(|g| g.id == id) {
                    self.row = i;
                }
                self.info(message);
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn suggest_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(suggest) = &mut self.suggest else {
            return;
        };
        match key {
            UiKey::Up => suggest.row = suggest.row.saturating_sub(1),
            UiKey::Down => suggest.row = (suggest.row + 1).min(suggest.items.len() - 1),
            UiKey::Enter | UiKey::Char('y' | 'Y') => {
                let item = suggest.items[suggest.row].clone();
                self.suggest = None;
                self.add_game(&item, host);
            }
            UiKey::Esc | UiKey::Char('n' | 'N') => {
                self.suggest = None;
                self.info("No profile made: Installed in Windows lists it");
            }
            _ => {}
        }
    }

    pub(super) fn draw_suggest(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(suggest) = &self.suggest else { return };
        let cols = g.cols;
        let mut row = content.start + 1;
        let n = suggest.items.len();
        let head = format!(
            "The setup installed {} program{}.",
            n,
            if n == 1 { "" } else { "s" }
        );
        g.text_to(3, row, &fit(&head, cols - 6), draw::BRIGHT, cols - 3);
        row += 1;
        g.text_to(
            3,
            row,
            "Add it to your games, as a profile to launch it and set it up?",
            draw::TEXT,
            cols - 3,
        );
        row += 2;
        // The selected program's `[launch]`, shown below the list.
        let launch = suggest.items[suggest.row].launch().to_section();
        let lines: Vec<&str> = launch.lines().filter(|l| !l.is_empty()).collect();
        // The rows there is room for, the selected one among them, above
        // a blank row, the heading, the `[launch]` lines, a blank row and
        // the keys.
        let below = 4 + lines.len();
        let room = content.end.saturating_sub(below).saturating_sub(row).max(1);
        let first = (suggest.row + 1).saturating_sub(room);
        for (i, item) in suggest.items.iter().enumerate().skip(first).take(room) {
            if i == suggest.row {
                g.background(3, row, cols - 6, draw::SELECT);
            }
            if let Some(icon) = &item.icon {
                self.icons.push(((4, row), icon.clone()));
            }
            g.text_to(7, row, &fit(&item.title, 30), draw::BRIGHT, 38);
            g.text_to(
                39,
                row,
                &fit(&item.path, cols.saturating_sub(43)),
                draw::DIM,
                cols - 3,
            );
            row += 1;
        }
        row += 1;
        g.text_to(
            3,
            row,
            "The new profile starts it with:",
            draw::DIM,
            cols - 3,
        );
        for (n, line) in lines.iter().enumerate() {
            g.text_to(3, row + 1 + n, &fit(line, cols - 6), draw::CODE, cols - 3);
        }
        g.text_to(
            3,
            row + 2 + lines.len(),
            "Enter: add it to your games    Esc: not now",
            draw::DIM,
            cols - 3,
        );
    }

    /// Draw the icons the page asked for, in pixels over the panel: 16
    /// by 16 at a cell, every other pixel where cells are 8 high, the
    /// clear ones left out.
    pub(super) fn draw_icons(&mut self, frame: &mut Frame, layout: &Layout) {
        let step = if layout.cell_h >= 16 { 1 } else { 2 };
        let size = 16 / step;
        let (width, height) = (frame.width as usize, frame.height as usize);
        for ((col, row), icon) in std::mem::take(&mut self.icons) {
            let (x0, y0) = (layout.x + col * 8, layout.y + row * layout.cell_h);
            for y in 0..size {
                for x in 0..size {
                    let from = ((y * step) * 16 + x * step) * 4;
                    let px = &icon[from..from + 4];
                    let (fx, fy) = (x0 + x, y0 + y);
                    if px[3] < 128 || fx >= width || fy >= height {
                        continue;
                    }
                    frame.mark_overlay(fx, fy);
                    let to = (fy * width + fx) * 4;
                    frame.rgba[to..to + 3].copy_from_slice(&px[..3]);
                }
            }
        }
    }
}

/// What keeps a group open: its name and where its C: is, as groups of
/// installs on two C:s can have one name.
fn open_key(group: &InstalledGroup) -> String {
    format!("{}|{}", group.name, group.place)
}
