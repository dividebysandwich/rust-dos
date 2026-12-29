//! Keys, the mouse wheel and clicks: page and settings navigation, popups
//! and value entry.

use super::dialog::{Field, TextField};
use super::item::{Applies, Input, Item};
use super::values::module_problem;
use super::{ConfigUi, Host, PAGES, Page, Pick, Popup, Target, UiKey};
use crate::mount::contract_home;

impl ConfigUi {
    /// Typed text, from the keyboard's text input.
    pub fn text(&mut self, text: &str, host: &mut dyn Host) {
        if self.hotkeys_page.typed_by_rebind(text) {
            return;
        }
        for c in text.chars().filter(|c| !c.is_control()) {
            self.key(UiKey::Char(c), host);
        }
    }

    pub fn key(&mut self, key: UiKey, host: &mut dyn Host) {
        self.key_here(key, host);
        // A key that went to the Games page shows what is installed.
        self.read_installed(host);
    }

    fn key_here(&mut self, key: UiKey, host: &mut dyn Host) {
        // Nothing else while a save or load waits to start: its frame
        // is up.
        if !self.open || self.state_job.is_some() {
            return;
        }
        // A key between a rebind's key and its text: that key typed none.
        if !matches!(key, UiKey::Char(_)) {
            self.hotkeys_page.typed = None;
        }
        if self.setup.is_some() {
            return self.setup_key(key, host);
        }
        if self.consent_box.is_some() {
            return self.consent_box_key(key, host);
        }
        if self.glide_box.is_some() {
            return self.glide_box_key(key, host);
        }
        if self.outside_box.is_some() {
            return self.outside_box_key(key, host);
        }
        if self.almanac_box.is_some() {
            return self.almanac_box_key(key, host);
        }
        if key == UiKey::Overlay {
            self.overlay_key();
        } else if key == UiKey::Help {
            self.toggle_help();
        } else if self.help.is_some() {
            self.help_key(key);
        } else if self.suggest.is_some() {
            self.suggest_key(key, host);
        } else if self.confirm_launch.is_some() {
            self.confirm_launch_key(key, host);
        } else if self.pull.is_some() {
            self.pull_key(key, host);
        } else if self.chooser.is_some() {
            self.chooser_key(key, host);
        } else if self.browser.is_some() {
            self.browser_key(key, host);
        } else if self.insert_disc.is_some() {
            self.insert_disc_key(key, host);
        } else if self.manual.is_some() {
            self.manual_key(key, host);
        } else if self.dialog.is_some() {
            self.dialog_key(key, host);
        } else if self.image_dialog.is_some() {
            self.image_dialog_key(key, host);
        } else if self.game_dialog.is_some() {
            self.game_dialog_key(key, host);
        } else if self.autoexec.is_some() {
            self.autoexec_key(key, host);
        } else if self.pad_editor.is_some() {
            self.pad_editor_key(key, host);
        } else if self.rooms.is_some() {
            self.rooms_key(key, host);
        } else if self.scenes.is_some() {
            self.scenes_key(key, host);
        } else if self.phonebook.is_some() {
            self.phonebook_key(key, host);
        } else if self.almanac.is_some() {
            self.almanac_key(key, host);
        } else if self.disc_game.is_some() {
            self.disc_game_key(key, host);
        } else if self.installer_game.is_some() {
            self.installer_game_key(key, host);
        } else if self.cheats.edit.is_some() {
            self.cheats_edit_key(key, host);
        } else if self.achievements.edit.is_some() {
            self.achievements_edit_key(key, host);
        } else if self.hotkeys_page.busy() {
            self.hotkeys_busy_key(key, host);
        } else if self.popup.is_some() {
            self.popup_key(key, host);
        } else if self.edit.is_some() {
            self.edit_key(key, host);
        } else {
            self.page_key(key, host);
        }
    }

    /// Mouse wheel: `dy` > 0 is up.
    pub fn wheel(&mut self, dy: i32, host: &mut dyn Host) {
        if self.manual_page_shown() && self.manual_wheel(dy) {
            return;
        }
        // Down in a field puts the setting at its default, which nobody
        // asks for with the wheel.
        if self.edit.is_some() && self.help.is_none() {
            return;
        }
        let key = if dy > 0 { UiKey::Up } else { UiKey::Down };
        for _ in 0..dy.unsigned_abs().min(5) {
            self.key(key, host);
        }
    }

    /// A left click at frame pixel (`x`, `y`).
    pub fn click(&mut self, x: i32, y: i32, host: &mut dyn Host) {
        self.click_here(x, y, host);
        // A click on the Games page's tab shows what is installed.
        self.read_installed(host);
    }

    fn click_here(&mut self, x: i32, y: i32, host: &mut dyn Host) {
        let (x, y) = (x.div_euclid(self.zoom as i32), y.div_euclid(self.zoom as i32));
        let hit = self.layout.and_then(|l| l.cell_at(x, y)).and_then(|(col, row)| {
            self.hits
                .iter()
                .rev()
                .find(|h| h.row == row && (h.col..h.col + h.width).contains(&col))
                .map(|h| (h.target, col - h.col))
        });
        // A click off the help closes it, as one off the popup list does,
        // and does nothing else; the key hints still work.
        if self.help.is_some() && !matches!(hit, Some((Target::Help | Target::Key(_), _))) {
            self.help = None;
            return;
        }
        if self.popup.is_some() && !matches!(hit, Some((Target::PopupRow(_) | Target::Popup, _))) {
            self.popup = None;
            return;
        }
        let Some((target, into)) = hit else { return };
        if self.consent_box.is_some() {
            return self.consent_box_clicked(target, host);
        }
        if self.glide_box.is_some() {
            return self.glide_box_clicked(target, host);
        }
        if self.outside_box.is_some() {
            return self.outside_box_clicked(target, host);
        }
        if self.almanac_box.is_some() {
            return self.almanac_box_clicked(target, host);
        }
        // The offer to add what a setup installed takes its keys only: a
        // tab clicked under it would change the page its Enter selects
        // the new profile on.
        if self.suggest.is_some() {
            if let Target::Key(key) = target {
                self.key(key, host);
            }
            return;
        }
        if self.chooser.is_some() {
            self.chooser_clicked(target, host);
            return;
        }
        if self.insert_disc.is_some() && self.browser.is_none() {
            self.insert_disc_clicked(target, host);
            return;
        }
        // The list of manuals' rows.
        if let (Some(view), Target::Row(i)) = (&mut self.manual, target)
            && self.browser.is_none()
        {
            if view.select(i) {
                self.key(UiKey::Enter, host);
            }
            return;
        }
        match target {
            Target::Tab(page) => {
                if self.manual.is_none()
                    && self.dialog.is_none()
                    && self.image_dialog.is_none()
                    && self.browser.is_none()
                    && self.game_dialog.is_none()
                    && self.autoexec.is_none()
                    && self.pad_editor.is_none()
                    && self.rooms.is_none()
                    && self.scenes.is_none()
                    && self.phonebook.is_none()
                    && self.almanac.is_none()
                    && self.disc_game.is_none()
                    && self.installer_game.is_none()
                    && !self.hotkeys_page.busy()
                {
                    self.edit = None;
                    self.cheats.edit = None;
                    self.achievements.edit = None;
                    self.show_page(page);
                }
            }
            Target::Row(i) if i == self.row => self.key(UiKey::Enter, host),
            Target::Row(i) => {
                self.edit = None;
                self.cheats.edit = None;
                self.achievements.edit = None;
                self.select(i);
            }
            Target::Button(i) => {
                self.edit = None;
                self.cheats.edit = None;
                self.achievements.edit = None;
                self.select(i);
                self.key(UiKey::Enter, host);
            }
            Target::RowField(i, field) => {
                self.select(i);
                self.field = field;
                self.key(UiKey::Enter, host);
            }
            Target::Step(i, dir) => {
                self.edit = None;
                self.cheats.edit = None;
                self.achievements.edit = None;
                self.row = i;
                self.key(if dir < 0 { UiKey::Left } else { UiKey::Right }, host);
            }
            Target::Key(key) => self.key(key, host),
            Target::Field(field) => {
                if let Some(dialog) = &mut self.dialog {
                    let again = dialog.focus == field;
                    dialog.focus = field;
                    match field {
                        Field::Browse | Field::Mount | Field::Boot | Field::Unmount | Field::Cancel => self.key(UiKey::Enter, host),
                        Field::Drive | Field::Kind | Field::ReadOnly | Field::Ide | Field::BootFlag if again => dialog.step(field, 1),
                        _ => {}
                    }
                }
            }
            Target::GameField(field) => self.game_field_clicked(field, host),
            Target::ImageField(field) => self.image_field_clicked(field, host),
            Target::BrowserRow(i) => {
                if let Some((browser, _)) = &mut self.browser {
                    if browser.selected == i {
                        self.key(UiKey::Enter, host);
                    } else {
                        browser.select(i);
                    }
                }
            }
            Target::BrowserDrive(i) => {
                if let Some((browser, _)) = &mut self.browser {
                    match browser.open_drive(i) {
                        Ok(()) => self.status = None,
                        Err(e) => self.error(e),
                    }
                }
            }
            Target::EditorLine(i) => self.autoexec_clicked(i, into),
            Target::PadRow(i) => self.pad_row_clicked(i, host),
            Target::RoomRow(_) | Target::RoomField(_) | Target::RoomButton(_) | Target::RoomsOnline(_) => {
                self.room_clicked(target, host)
            }
            Target::SceneRow(_) => self.scene_clicked(target, host),
            Target::PhoneRow(_) => self.phone_clicked(target, host),
            Target::AlmanacRow(_) => self.almanac_clicked(target, host),
            Target::DiscRow(row) => self.disc_game_clicked(row, host),
            Target::InstallerField(field) => self.installer_field_clicked(field, host),
            Target::PopupRow(i) => {
                if let Some(popup) = &mut self.popup {
                    popup.selected = i;
                }
                self.key(UiKey::Enter, host);
            }
            Target::Popup | Target::Help => {}
        }
    }

    pub(super) fn show_page(&mut self, page: Page) {
        if page != self.page {
            self.page = page;
            self.select(0);
            self.scroll = 0;
            self.confirm_delete = None;
            self.pull = None;
            self.confirm_sc55 = None;
            self.confirm_glide = None;
            self.confirm_known_good = false;
            self.run_toggled = false;
            self.hotkeys_page.cancel();
            self.selected_another();
        }
    }

    /// Select row `row`, at its first field.
    pub(super) fn select(&mut self, row: usize) {
        if row != self.row {
            self.row = row;
            self.field = 0;
            self.selected_another();
        }
    }

    /// Up, Down, Page Up and Down, Home and End on a list of `rows` rows.
    pub(super) fn navigate(key: UiKey, selected: usize, rows: usize, page: usize) -> Option<usize> {
        let last = rows.saturating_sub(1);
        Some(match key {
            UiKey::Up => selected.saturating_sub(1),
            UiKey::Down => (selected + 1).min(last),
            UiKey::PageUp => selected.saturating_sub(page.max(1)),
            UiKey::PageDown => (selected + page.max(1)).min(last),
            UiKey::Home => 0,
            UiKey::End => last,
            _ => return None,
        })
    }

    fn page_key(&mut self, key: UiKey, host: &mut dyn Host) {
        if self.confirm_delete.is_some() && self.page == Page::States {
            return self.states_key(key, host);
        }
        if self.confirm_delete.is_some() {
            return self.games_key(key, host);
        }
        if self.confirm_sc55.is_some() {
            return self.sc55_confirm_key(key);
        }
        if self.confirm_glide.is_some() {
            return self.glide_confirm_key(key);
        }
        if self.confirm_known_good {
            return self.known_good_confirm_key(key, host);
        }
        if let Some(row) = Self::navigate(key, self.row, self.row_count(), self.visible) {
            self.select(row);
            return;
        }
        let at = PAGES.iter().position(|&p| p == self.page).unwrap_or(0);
        match key {
            UiKey::Esc => self.close(),
            UiKey::Tab | UiKey::NextPage => self.show_page(PAGES[(at + 1) % PAGES.len()]),
            UiKey::BackTab | UiKey::PrevPage => {
                self.show_page(PAGES[(at + PAGES.len() - 1) % PAGES.len()])
            }
            UiKey::Save => self.save(host),
            UiKey::Char(' ') | UiKey::RunGame if self.page_can_run() => {
                self.run_toggled = !self.run_toggled
            }
            _ if self.page == Page::Drives => self.drives_key(key, host),
            _ if self.page == Page::Games => self.games_key(key, host),
            _ if self.page == Page::States => self.states_key(key, host),
            _ if self.page == Page::Cheats => self.cheats_key(key, host),
            _ if self.page == Page::Achievements => self.achievements_key(key, host),
            _ if self.page == Page::Stats => {}
            _ if self.page == Page::Hotkeys => self.hotkeys_key(key, host),
            _ => self.setting_key(key, host),
        }
    }

    fn save(&mut self, host: &mut dyn Host) {
        let Some(path) = &self.config_file else {
            self.error("No configuration file to save to (Rust-DOS started with --no-config)");
            return;
        };
        let shown = contract_home(path, self.home.as_deref());
        match host.save(&self.settings, &self.inherited()) {
            Ok(()) => {
                self.inherit.clear();
                self.profile_layer = host.profile_layer();
                self.info(format!("Saved to {}", shown));
            }
            Err(e) => self.error(e),
        }
    }

    fn setting_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(item) = self.item() else { return };
        // Enter shows or folds the rare rows, Right shows them and Left
        // folds them, as a gamepad's A and D-pad do.
        if item == Item::MoreSettings {
            let unfolded = self.unfolded.contains(&self.page);
            match key {
                UiKey::Enter => self.set_unfolded(!unfolded),
                UiKey::Right => self.set_unfolded(true),
                UiKey::Left => self.set_unfolded(false),
                _ => {}
            }
            return;
        }
        // Before the rows of several, whose fields it takes together.
        if matches!(key, UiKey::Char('r' | 'R')) {
            return self.follow_configuration(item, host);
        }
        // A row of several: Left and Right go to the field beside, Enter
        // lists its values.
        let fields = item.fields(&self.settings);
        if !fields.is_empty() {
            let field = self.field.min(fields.len() - 1);
            match key {
                UiKey::Left | UiKey::Right => self.field = self.field_beside(fields.len(), key),
                UiKey::Enter => {
                    self.field = field;
                    self.open_popup(fields[field]);
                }
                _ => {}
            }
            return;
        }
        match (key, item.input()) {
            (UiKey::Left, Input::Choice | Input::Slider | Input::Presets) => self.step(item, -1, host),
            (UiKey::Right, Input::Choice | Input::Slider | Input::Presets) => self.step(item, 1, host),
            (UiKey::Enter, Input::Choice) => self.open_popup(item),
            (UiKey::Enter, Input::Slider | Input::Presets | Input::Text) => {
                self.edit = Some(TextField::new(&item.text(&self.settings)));
            }
            (UiKey::Enter, Input::File) if item == Item::Mt32Roms => self.open_browser(Pick::Mt32Roms),
            (UiKey::Enter, Input::File) if item == Item::Awe32Rom => self.open_browser(Pick::Awe32Rom),
            (UiKey::Enter, Input::File) if item == Item::VeriteRom => {
                self.open_browser(Pick::VeriteRom)
            }
            (UiKey::Enter, Input::File) if item == Item::Sc55Roms => self.open_browser(Pick::Sc55Roms),
            (UiKey::Enter, Input::File) if item == Item::VrScene => self.open_scenes(),
            (UiKey::Enter, Input::File) => self.open_browser(Pick::SoundFont),
            (UiKey::Enter, Input::Link) if item == Item::PortableMode => {
                self.popup = Some(Popup {
                    item,
                    choices: vec![self.settings.clone(); 2],
                    labels: Some(vec![
                        "Off - use normal settings on restart".into(),
                        "On - use portable library on restart".into(),
                    ]),
                    selected: usize::from(self.portable_default),
                    scroll: 0,
                    visible: self.visible,
                });
            }
            (UiKey::Enter, Input::Link) if item == Item::Rooms => self.open_rooms(),
            (UiKey::Enter, Input::Link) if item == Item::Phonebook => self.open_phonebook(),
            (UiKey::Enter, Input::Link) if item == Item::AlmanacFetch => {
                self.open_almanac(false, host)
            }
            (UiKey::Enter, Input::Link) if item == Item::AlmanacReport => {
                self.open_almanac(true, host)
            }
            (UiKey::Enter, Input::Link) if item == Item::Awe32Download => self.download_awe32_rom(),
            (UiKey::Enter, Input::Link) if item == Item::Sc55Download => self.ask_sc55_download(),
            (UiKey::Enter, Input::Link) if item == Item::VoodooOverlay => self.ask_glide_download(),
            (UiKey::Enter, Input::Link) if item == Item::VrCenter => match host.center_vr() {
                Ok(message) => self.info(message),
                Err(e) => self.error(e),
            },
            (UiKey::Enter, Input::Link) if item == Item::VrMarkKeyboard => match host.mark_vr_keyboard() {
                Ok(message) => {
                    // What is marked is what is shown from now on.
                    if self.settings.vr.keyboard != crate::vr::VrKeyboard::Marked {
                        self.settings.vr.keyboard = crate::vr::VrKeyboard::Marked;
                        self.changed(Item::VrKeyboard, host);
                    }
                    self.info(message);
                }
                Err(e) => self.error(e),
            },
            (UiKey::Enter, Input::Link) if item == Item::PadButtons => self.open_running_pad(host),
            (UiKey::Enter, Input::Link) => self.open_autoexec(host),
            (UiKey::Delete | UiKey::Backspace, _) | (UiKey::Left, Input::File) => {
                self.set_default(item, host)
            }
            _ => {}
        }
    }

    fn step(&mut self, item: Item, dir: isize, host: &mut dyn Host) {
        item.step(&mut self.settings, dir, &self.drives, self.frontend);
        self.chose(item, host);
    }

    /// Put `item` at its default, which it follows when a later rust-dos
    /// has another.
    fn set_default(&mut self, item: Item, host: &mut dyn Host) {
        if !self.has_default(item) || self.settings.follows_default(&item.keys()) {
            return;
        }
        let choices = item.choices(&self.settings, &self.drives, self.frontend);
        self.settings = item.at_default(&self.settings, &choices);
        self.changed(item, host);
    }

    /// Whether `item` is a setting, which has a default.
    pub(super) fn has_default(&self, item: Item) -> bool {
        item.input() != Input::Link
            && item.fields(&self.settings).is_empty()
            && !item.keys().is_empty()
    }

    /// `changed`, after the player picked or typed `item`'s value, which
    /// they get from then on, also where it equals the default.
    fn chose(&mut self, item: Item, host: &mut dyn Host) {
        self.settings.choose(&item.keys());
        self.changed(item, host);
    }

    /// The field beside the one chosen that Left or Right goes to, in a
    /// row of `fields`; none past the ends.
    fn field_beside(&self, fields: usize, key: UiKey) -> usize {
        let field = self.field.min(fields - 1);
        if key == UiKey::Left { field.saturating_sub(1) } else { (field + 1).min(fields - 1) }
    }

    /// List `item`'s values over the page, the one it has selected.
    fn open_popup(&mut self, item: Item) {
        let mut choices = item.choices(&self.settings, &self.drives, self.frontend);
        if choices.is_empty() {
            return;
        }
        let home = self.home.as_deref();
        let mut labels = None;
        if self.has_default(item) {
            let keys = item.keys();
            let default = item.at_default(&self.settings, &choices);
            for choice in &mut choices {
                choice.choose(&keys);
            }
            // The default first, and not again as a value of its own that
            // stands for it, such as the desktop's size of the version.
            choices.retain(|choice| *choice != default);
            choices.insert(0, default);
            let label = |(i, choice): (usize, &crate::config::Settings)| {
                let value = item.value(choice, home);
                if i == 0 { format!("default ({value})") } else { value }
            };
            labels = Some(choices.iter().enumerate().map(label).collect());
        }
        let mut current = self.settings.clone();
        if item == Item::Win32Depth {
            // A True Color depth the card lacks shows as the card's.
            current.win32_depth = super::values::win32_depth_shown(&current);
        }
        // As the choices have it, also after a program changed the setting
        // under the choice made here (`sync_win32_depth`).
        if !current.follows_default(&item.keys()) {
            current.choose(&item.keys());
        }
        let selected = choices.iter().position(|c| *c == current).unwrap_or(0);
        self.popup = Some(Popup {
            item,
            choices,
            labels,
            selected,
            scroll: 0,
            visible: self.visible,
        });
    }

    /// A setting's values listed: Enter picks the one selected, a letter
    /// selects the next one starting with it, and in a row of several,
    /// Left and Right go on to the next field's.
    fn popup_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let home = self.home.as_deref();
        let Some(popup) = &mut self.popup else { return };
        if let Some(i) = Self::navigate(key, popup.selected, popup.choices.len(), popup.visible) {
            popup.selected = i;
            return;
        }
        match key {
            UiKey::Esc => self.popup = None,
            UiKey::Enter => {
                let Some(Popup {
                    item,
                    mut choices,
                    selected,
                    labels,
                    ..
                }) = self.popup.take()
                else {
                    return;
                };
                if item == Item::PortableMode {
                    let enabled = selected == 1;
                    if enabled == self.portable_default {
                        return;
                    }
                    let Some(marker) = &self.portable_marker else {
                        return self.error("Cannot find the Rust-DOS program folder");
                    };
                    match crate::hostdirs::set_portable_default(marker, enabled) {
                        Ok(()) => {
                            self.portable_default = enabled;
                            self.info("Saved. Restart Rust-DOS to switch. Existing files stay put.");
                        }
                        Err(e) => self.error(format!("Cannot switch portable.ini: {e}")),
                    }
                    return;
                }
                // The hotkeys' profiles, custom ones among them.
                if item == Item::HotkeyProfile && labels.is_some() {
                    return self.pick_hotkeys(selected, host);
                }
                let chosen = choices.swap_remove(selected);
                if chosen != self.settings {
                    self.settings = chosen;
                    self.changed(item, host);
                }
            }
            UiKey::Left | UiKey::Right => {
                let fields = self.item().map_or(Vec::new(), |item| item.fields(&self.settings));
                if !fields.is_empty() {
                    let field = self.field_beside(fields.len(), key);
                    if field != self.field {
                        self.field = field;
                        self.open_popup(fields[field]);
                    }
                }
            }
            UiKey::Char(c) => {
                let c = c.to_lowercase().next().unwrap_or(c);
                let n = popup.choices.len();
                let label = |i: usize| match &popup.labels {
                    Some(labels) => labels[i].clone(),
                    None => popup.item.value(&popup.choices[i], home),
                };
                let starts = |i: &usize| label(*i).to_lowercase().starts_with(c);
                if let Some(i) = (1..=n).map(|k| (popup.selected + k) % n).find(starts) {
                    popup.selected = i;
                }
            }
            _ => {}
        }
    }

    /// Hand changed settings to the emulator and say when they take effect.
    pub(super) fn changed(&mut self, item: Item, host: &mut dyn Host) {
        // A value picked is the game's own, the main configuration's too
        // (`follow_configuration`).
        let keys = item.keys();
        self.inherit.retain(|key| !keys.contains(key));
        // The right button's hold is the only way into this window once
        // the Hotkeys page left settings_window without a key.
        let hold = self.settings.mouse_menu_hold;
        if item == Item::MouseMenuHold && !self.settings.hotkeys.window_reachable(hold) {
            self.settings.mouse_menu_hold = true;
            return self.error("Nothing else opens this window: give settings_window a key first");
        }
        host.settings_chosen(&keys, &self.settings);
        let result = host.apply(&self.settings);
        self.status = None;
        let memory_mb = self.settings.memory_mb();
        let memory_changed = std::mem::replace(&mut self.memory_mb, memory_mb) != memory_mb;
        // Another CPU or display adapter, or the built-in Windows turned on
        // or off, while `memsize` isn't set.
        let memory = (memory_changed && self.settings.memsize.is_none()).then(|| {
            format!("memory's default is now {} MB from the next start (F2 saves it)", memory_mb)
        });
        match (result, memory) {
            (Err(problem), _) => self.error(problem),
            // The host's note (a change that waits for the running
            // program), and the memory's after it, short enough for
            // both to fit the status line's 72 columns.
            (Ok(Some(note)), Some(_)) => {
                self.info(format!("{}; memory {} MB at next start", note, memory_mb))
            }
            (Ok(Some(note)), None) => self.info(note),
            (Ok(None), _) if item.applies() == Applies::NextStart => {
                self.info("Takes effect the next time Rust-DOS starts (F2 saves it)")
            }
            (Ok(None), Some(memory)) => self.info(format!("The {}", memory)),
            (Ok(None), None) => {}
        }
        // A MIDI module that can't play, in a line that fits, also while a
        // program runs and the host has yet to try it. The log has the
        // folders looked in.
        self.module_line = None;
        let of_modules = matches!(
            item,
            Item::Midi | Item::Mt32Roms | Item::Mt32Model | Item::Sc55Roms | Item::Sc55Model
        );
        if of_modules && let Some(problem) = module_problem(&self.settings) {
            self.module_line = Some(problem.clone());
            self.error(problem);
        }
        // Conflicts between the cards, as the configuration file reports them.
        if self.page == Page::Sound
            && let Some(problem) = self.settings.sound.clone().check().into_iter().next()
        {
            self.error(problem.trim_start_matches("[sound]: ").to_string());
        }
    }

    fn edit_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let item = self.item();
        let (Some(field), Some(item)) = (&mut self.edit, item) else {
            self.edit = None;
            return;
        };
        if field.key(key) {
            return;
        }
        match key {
            UiKey::Esc => self.edit = None,
            // A gamepad types nothing, and gets here with its Enter.
            UiKey::Down => {
                self.edit = None;
                self.set_default(item, host);
            }
            UiKey::Enter => {
                let text = field.text();
                let mut settings = self.settings.clone();
                match item.set_text(&mut settings, &text) {
                    Ok(()) => {
                        self.edit = None;
                        if !text.trim().is_empty() {
                            settings.choose(&item.keys());
                        }
                        if settings != self.settings {
                            self.settings = settings;
                            self.changed(item, host);
                        }
                    }
                    Err(e) => self.error(e),
                }
            }
            _ => {}
        }
    }
}
