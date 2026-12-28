use super::*;
use super::draw::Grid;
use super::item::Applies;
use crate::config::MidiSynth;
use crate::disk::{MountOptions, Picked, drive_letter};
use crate::games::{GameEntry, NewGame};
use crate::mount::MountSpec;
use crate::sb::SbModel;
use crate::timer::CpuSpeed;
use crate::video::shader::{Shader, Upscaler};
use std::path::Path;

fn drive_info(spec: &MountSpec) -> DriveInfo {
    DriveInfo {
        drive: spec.drive,
        kind: spec.opts.kind,
        root: (!spec.path.is_file()).then(|| spec.path.clone()),
        overlay: None,
        image: spec.path.is_file().then(|| spec.path.clone()),
        label: "RUSTDOS".to_string(),
        read_only: spec.opts.read_only,
        current_dir: String::new(),
        mount: Some(spec.clone()),
        images: Vec::new(),
        image_index: 0,
    }
}

/// C: with nothing on it, as `Bus::shell_unmount` leaves it.
fn empty_c() -> DriveInfo {
    let mut c = drive_info(&MountSpec { drive: 2, path: "/".into(), opts: MountOptions::default() });
    (c.kind, c.root, c.mount, c.label) = (DriveKind::Virtual, None, None, String::new());
    c
}

/// Records what the window asks for.
struct FakeHost {
    /// The Glide overlays chosen (`glide_answer`).
    glide_files: Vec<crate::voodoo::overlay::GlideFile>,
    outside: Option<crate::outside_drives::OutsideDrives>,
    allowed: usize,
    /// The answers to the question about the almanac's settings.
    almanac_answers: Vec<AlmanacAnswer>,
    consents: Vec<Option<crate::consent::Answer>>,
    /// Whether a game's profile keeps the choice.
    keeps_glide_file: bool,
    drives: Vec<DriveInfo>,
    applied: Vec<Settings>,
    /// How many times the machine was reset.
    resets: usize,
    mounts: Vec<(MountSpec, bool)>,
    /// The drives moved, and why nothing can be mounted.
    remounts: Vec<(u8, u8)>,
    mount_error: Option<String>,
    unmounts: Vec<u8>,
    /// The drives booted from.
    booted: Vec<u8>,
    saved: Vec<Settings>,
    /// The settings each save left to the configuration, and the layers of
    /// the game playing.
    inherited: Vec<Vec<crate::config::SettingKey>>,
    layer: Option<crate::games::ProfileLayer>,
    /// The settings the player set (`settings_chosen`).
    chosen: Vec<crate::config::SettingKey>,
    /// What the next save names in the game's profile.
    to_name: Vec<crate::config::SettingKey>,
    /// The speed ranges fetched from the almanac.
    fetched_ranges: Vec<crate::speedrange::SpeedRange>,
    /// The drives `choose_image` was asked for.
    images: Vec<Option<u8>>,
    /// Whether CRT shaders are refused, as without OpenGL 3.
    no_shaders: bool,
    /// The game profiles, and the games launched and made.
    games: Vec<GameEntry>,
    launched: Vec<String>,
    /// The game with launch configurations, and those launched.
    choices: Option<crate::games::LaunchChoices>,
    variants: Vec<(String, Option<String>, bool)>,
    running: bool,
    closed_programs: usize,
    reset: Vec<String>,
    /// The games' manuals.
    manuals: Vec<crate::manuals::Manual>,
    created: Vec<NewGame>,
    /// The machine's memory for the Cheats page, and its frozen values.
    ram: Vec<u8>,
    frozen: Vec<crate::cheats::Freeze>,
    /// The save states in the slots, and the slot the hotkeys use.
    states: Vec<SlotView>,
    slot: u8,
    loaded: Vec<u8>,
    /// The configuration file's `[autoexec]`.
    autoexec: Vec<String>,
    /// The LAN as `lan` shows it, the rooms asked for and joined, and how
    /// often the room was left.
    lan: Option<crate::net::LanView>,
    browsed: Vec<(Option<String>, String)>,
    joined: Vec<(Option<String>, String, String)>,
    left: usize,
    disbanded: usize,
    /// The rooms made on this network, and their passwords.
    hosted: Vec<(String, String)>,
    /// A booted system, and the drives synced and discs made again.
    boot_view: Option<BootView>,
    synced: Vec<u8>,
    reinserted: Vec<u8>,
    /// The program the almanac is asked about.
    almanac: Option<crate::almanac::Program>,
    /// The profile's mapping is the almanac's, and those it was given.
    pad_is_almanacs: bool,
    almanac_pads: Vec<Vec<(String, String)>>,
    /// The almanac's touch settings that wait for a touchscreen.
    almanac_touches: Vec<crate::touch::Touch>,
    /// The almanac's launches the game's profile was given.
    launches: Vec<crate::launch::Launch>,
    /// The note `apply` returns, as the real host's while a program runs.
    note: Option<String>,
    /// What Windows setups installed, the programs started from it and
    /// added to the games, and how often an install was remembered.
    installed: Vec<crate::win32::installed::InstalledGroup>,
    /// How many times the window asked to read them again.
    refreshed: usize,
    started: Vec<String>,
    added: Vec<String>,
    remembered: usize,
    /// Started with --no-config: no profiles can be made.
    no_config: bool,
    /// Whether profiles are made from disc images, what making one
    /// answers to each request (the last one again once used up), the
    /// requests, and the profiles written.
    disc_games: bool,
    disc_answers: Vec<DiscAnswer>,
    disc_requests: Vec<DiscRequest>,
    disc_added: Vec<DiscGame>,
    /// The installers made games of, with their names and folders; what
    /// a game that only installs has on its C:, and the programs picked.
    installs: Vec<(PathBuf, String, PathBuf)>,
    unfinished: Option<Vec<crate::win32::installed::InstalledItem>>,
    finished: Vec<(String, String)>,
    /// The configuration's known-good settings as `known_good` gives
    /// them, and the settings restoring them gives.
    known_good: Option<(String, crate::known_good::Check)>,
    restored: Option<Settings>,
    /// The `[gamepad]` lines of every profile, and the lines saved to
    /// each.
    pad: Vec<(String, String)>,
    pad_saves: Vec<(String, Vec<(String, String)>)>,
    /// Saves and loads say "please wait" in a frame first, as the
    /// desktop's do.
    states_take_time: bool,
    /// The discs put in with the chooser of insert_disc.rs.
    inserted: Vec<(u8, PathBuf)>,
}

impl FakeHost {
    fn new() -> Self {
        let c = MountSpec { drive: 2, path: "/dos".into(), opts: MountOptions::default() };
        let mut z = drive_info(&MountSpec { drive: 25, path: "/".into(), opts: MountOptions::default() });
        z.kind = DriveKind::Virtual;
        z.mount = None;
        Self {
            glide_files: Vec::new(),
            outside: None,
            allowed: 0,
            almanac_answers: Vec::new(),
            consents: Vec::new(),
            keeps_glide_file: false,
            drives: vec![drive_info(&c), z],
            applied: vec![],
            resets: 0,
            mounts: vec![],
            remounts: vec![],
            mount_error: None,
            unmounts: vec![],
            booted: vec![],
            saved: vec![],
            inherited: vec![],
            layer: None,
            chosen: vec![],
            to_name: vec![],
            fetched_ranges: vec![],
            images: vec![],
            no_shaders: false,
            games: vec![],
            launched: vec![],
            choices: None,
            variants: vec![],
            running: false,
            closed_programs: 0,
            reset: vec![],
            manuals: vec![],
            created: vec![],
            ram: vec![],
            frozen: vec![],
            states: vec![],
            slot: 1,
            loaded: vec![],
            autoexec: vec![],
            lan: None,
            browsed: vec![],
            joined: vec![],
            left: 0,
            disbanded: 0,
            hosted: vec![],
            boot_view: None,
            synced: vec![],
            reinserted: vec![],
            almanac: None,
            launches: vec![],
            note: None,
            installed: vec![],
            started: vec![],
            added: vec![],
            remembered: 0,
            no_config: false,
            known_good: None,
            restored: None,
            refreshed: 0,
            disc_games: false,
            disc_answers: vec![],
            disc_requests: vec![],
            disc_added: vec![],
            installs: vec![],
            unfinished: None,
            finished: vec![],
            pad: vec![],
            pad_saves: vec![],
            pad_is_almanacs: false,
            almanac_pads: vec![],
            almanac_touches: vec![],
            states_take_time: false,
            inserted: vec![],
        }
    }
}

impl Host for FakeHost {
    fn outside_drives(&self, _id: &str) -> Option<crate::outside_drives::OutsideDrives> {
        self.outside.clone()
    }

    fn allow_drives(
        &mut self,
        asked: &crate::outside_drives::OutsideDrives,
    ) -> Result<(), String> {
        assert_eq!(self.outside.take().as_ref(), Some(asked));
        self.allowed += 1;
        Ok(())
    }

    fn insert_disc(&mut self, drive: u8, path: &Path, picked: Picked) -> Result<String, String> {
        assert_eq!(picked, Picked::Offered);
        self.inserted.push((drive, path.to_path_buf()));
        Ok("D: disc 2 of 2".to_string())
    }

    fn almanac_answer(&mut self, answer: AlmanacAnswer) {
        self.almanac_answers.push(answer);
    }

    fn consent_answer(&mut self, answer: Option<crate::consent::Answer>) {
        self.consents.push(answer);
    }

    fn glide_answer(&mut self, file: crate::voodoo::overlay::GlideFile) -> Result<bool, String> {
        self.glide_files.push(file);
        Ok(self.keeps_glide_file)
    }

    fn installed_programs(&self) -> Vec<crate::win32::installed::InstalledGroup> {
        self.installed.clone()
    }

    fn start_installed(
        &mut self,
        item: &crate::win32::installed::InstalledItem,
    ) -> Result<String, String> {
        self.started.push(item.title.clone());
        Ok(format!("Starting {}", item.title))
    }

    fn remember_install(&mut self, _groups: &[String]) {
        self.remembered += 1;
    }

    fn refresh_installed(&mut self) {
        self.refreshed += 1;
    }

    fn can_add_games(&self) -> bool {
        !self.no_config
    }

    fn makes_disc_games(&self) -> bool {
        self.disc_games
    }

    fn disc_game(&mut self, request: &DiscRequest) -> Result<DiscJob, String> {
        self.disc_requests.push(request.clone());
        let answer = match self.disc_answers.len() {
            0 => return Err("no answer".to_string()),
            1 => self.disc_answers[0].clone(),
            _ => self.disc_answers.remove(0),
        };
        Ok(Box::new(move || answer))
    }

    fn add_disc_game(&mut self, game: &DiscGame) -> Result<String, String> {
        self.disc_added.push(game.clone());
        let id = game.id().unwrap();
        self.games.push(GameEntry {
            id: id.clone(),
            name: game.name.clone(),
            command: String::new(),
        });
        Ok(id)
    }

    fn add_installer_game(
        &mut self,
        installer: &Path,
        name: &str,
        folder: &Path,
    ) -> Result<String, String> {
        self.installs.push((installer.into(), name.to_string(), folder.into()));
        let id = name.to_lowercase();
        self.games.push(GameEntry {
            id: id.clone(),
            name: name.to_string(),
            command: String::new(),
        });
        Ok(id)
    }

    fn unfinished_install(
        &mut self,
        _id: &str,
    ) -> Option<Vec<crate::win32::installed::InstalledItem>> {
        self.unfinished.clone()
    }

    fn finish_install(
        &mut self,
        id: &str,
        item: &crate::win32::installed::InstalledItem,
    ) -> Result<(), String> {
        self.finished.push((id.to_string(), item.title.clone()));
        self.unfinished = None;
        Ok(())
    }

    fn add_installed_game(
        &mut self,
        item: &crate::win32::installed::InstalledItem,
        _settings: &Settings,
    ) -> Result<(String, String), String> {
        let id = item.title.to_lowercase();
        if self.games.iter().any(|g| g.id == id) {
            return Ok((id, format!("{} is in your games already", item.title)));
        }
        self.added.push(item.title.clone());
        let name = item.title.clone();
        self.games.push(GameEntry {
            id: id.clone(),
            name,
            command: String::new(),
        });
        Ok((id, format!("{} is in your games", item.title)))
    }

    fn reset_machine(&mut self) {
        self.resets += 1;
    }

    fn apply(&mut self, settings: &Settings) -> Result<Option<String>, String> {
        self.applied.push(settings.clone());
        let shades = settings.shader != Shader::None || settings.upscaler != Upscaler::None;
        if self.no_shaders && shades {
            return Err("CRT shaders need OpenGL 3".to_string());
        }
        Ok(self.note.clone())
    }

    fn mount(&mut self, spec: MountSpec, replace: bool) -> Result<PathBuf, String> {
        if let Some(e) = &self.mount_error {
            return Err(e.clone());
        }
        self.drives.retain(|d| d.drive != spec.drive);
        self.drives.push(drive_info(&spec));
        self.drives.sort_by_key(|d| d.drive);
        self.mounts.push((spec.clone(), replace));
        Ok(spec.path)
    }

    fn unmount(&mut self, drive: u8) -> Result<(), String> {
        self.drives.retain(|d| d.drive != drive);
        if drive == 2 {
            self.drives.push(empty_c());
            self.drives.sort_by_key(|d| d.drive);
        }
        self.unmounts.push(drive);
        Ok(())
    }

    fn remount(&mut self, from: u8, to: u8) -> Result<(), String> {
        let at = self.drives.iter().position(|d| d.drive == from).unwrap();
        let mut info = self.drives.remove(at);
        self.drives.retain(|d| d.drive != to);
        info.drive = to;
        info.mount.as_mut().unwrap().drive = to;
        self.drives.push(info);
        if from == 2 {
            self.drives.push(empty_c());
        }
        self.drives.sort_by_key(|d| d.drive);
        self.remounts.push((from, to));
        Ok(())
    }

    fn drives(&self) -> Vec<DriveInfo> {
        self.drives.clone()
    }

    fn booted(&self) -> Option<BootView> {
        self.boot_view.clone()
    }

    fn sync_shared(&mut self, drive: u8) -> Result<String, String> {
        self.synced.push(drive);
        Ok(format!("Drive {}: is copied", drive_letter(drive)))
    }

    fn reinsert(&mut self, drive: u8) -> Result<String, String> {
        self.reinserted.push(drive);
        Ok(format!("Drive {}: is a new CD", drive_letter(drive)))
    }

    fn boot(&mut self, drive: u8) -> Result<String, String> {
        self.booted.push(drive);
        Ok(format!("Booting from drive {}:", drive_letter(drive)))
    }

    fn set_boot(&mut self, drive: u8, boot: bool) -> Result<(), String> {
        for info in &mut self.drives {
            if let Some(spec) = &mut info.mount {
                spec.opts.boot = if info.drive == drive { boot } else { spec.opts.boot && !boot };
            }
        }
        Ok(())
    }

    fn save(
        &mut self,
        settings: &Settings,
        inherit: &[crate::config::SettingKey],
    ) -> Result<(), String> {
        self.saved.push(settings.clone());
        self.inherited.push(inherit.to_vec());
        Ok(())
    }

    fn name_in_profile(&mut self, keys: &[crate::config::SettingKey]) {
        self.to_name.extend_from_slice(keys);
    }

    fn range_fetched(&mut self, range: crate::speedrange::SpeedRange) {
        self.fetched_ranges.push(range);
    }

    fn settings_chosen(&mut self, keys: &[crate::config::SettingKey], _settings: &Settings) {
        self.chosen.extend_from_slice(keys);
    }

    fn profile_layer(&self) -> Option<crate::games::ProfileLayer> {
        self.layer.clone()
    }

    fn choose_image(&mut self, drive: Option<u8>) -> Result<(), String> {
        if drive == Some(2) {
            return Err("C: stays".to_string());
        }
        self.images.push(drive);
        Ok(())
    }

    fn games(&self) -> Vec<GameEntry> {
        self.games.clone()
    }

    fn known_good(&self) -> Option<(String, crate::known_good::Check)> {
        self.known_good.clone()
    }

    fn restore_known_good(&mut self, current: &Settings) -> Result<(Settings, String), String> {
        let mut settings = current.clone();
        settings.cycles = self.restored.take().ok_or("nothing to restore")?.cycles;
        self.known_good = self
            .known_good
            .take()
            .map(|(revision, _)| (revision, crate::known_good::Check::Matches));
        Ok((settings, "Restored".to_string()))
    }

    fn active_game(&self) -> Option<String> {
        self.launched.last().cloned()
    }

    fn config_sources(&self) -> Option<String> {
        Some("Active configuration details".into())
    }

    fn program_running(&self) -> bool {
        self.running
    }

    fn close_program(&mut self) {
        self.closed_programs += 1;
        self.running = false;
    }

    fn launch_game(&mut self, id: &str) -> Result<String, String> {
        self.launched.push(id.to_string());
        self.running = true;
        Ok(format!("Starting {}", id))
    }

    fn launch_choices(&self, _id: &str) -> Option<crate::games::LaunchChoices> {
        self.choices.clone()
    }

    fn launch_variant(&mut self, id: &str, variant: Option<&str>, tool: bool) -> Result<String, String> {
        self.variants.push((id.to_string(), variant.map(str::to_string), tool));
        self.running = true;
        Ok(format!("Starting {}", id))
    }

    fn almanac_program(&mut self) -> Option<crate::almanac::Program> {
        self.almanac.clone()
    }

    fn almanac_save_launch(
        &mut self,
        launch: &crate::launch::Launch,
    ) -> Result<Option<String>, String> {
        self.launches.push(launch.clone());
        Ok(Some("its profile starts EI.EXE from the next start".to_string()))
    }

    fn create_game(&mut self, game: &NewGame, _settings: &Settings) -> Result<String, String> {
        if game.command.is_empty() {
            return Err("The game needs a command".to_string());
        }
        self.created.push(game.clone());
        let id = crate::games::slug(&game.name, &[]);
        self.games.push(GameEntry { id: id.clone(), name: game.name.clone(), command: game.command.clone() });
        Ok(id)
    }

    fn delete_game(&mut self, id: &str) -> Result<(), String> {
        self.games.retain(|g| g.id != id);
        Ok(())
    }

    fn manuals(&self, _id: &str) -> Vec<crate::manuals::Manual> {
        self.manuals.clone()
    }

    fn add_manual(&mut self, _id: &str, path: &Path) -> Result<(), String> {
        self.manuals.push(crate::manuals::Manual { path: path.to_path_buf(), title: crate::manuals::title_of(path) });
        Ok(())
    }

    fn reset_game(&mut self, id: &str) -> Result<(), String> {
        self.reset.push(id.to_string());
        Ok(())
    }

    fn current_directory(&self) -> String {
        "C:\\GAMES".to_string()
    }

    fn memory(&self) -> &[u8] {
        &self.ram
    }

    fn poke(&mut self, addr: usize, bytes: &[u8]) {
        self.ram[addr..addr + bytes.len()].copy_from_slice(bytes);
    }

    fn freezes(&self) -> Vec<crate::cheats::Freeze> {
        self.frozen.clone()
    }

    fn set_freezes(&mut self, freezes: Vec<crate::cheats::Freeze>) {
        self.frozen = freezes;
    }

    fn states_available(&self) -> bool {
        true
    }

    fn states_take_time(&self) -> bool {
        self.states_take_time
    }

    fn states(&self) -> Vec<SlotView> {
        self.states.clone()
    }

    fn current_slot(&self) -> u8 {
        self.slot
    }

    fn save_state(&mut self, slot: u8) -> Result<String, String> {
        self.states.retain(|s| s.slot != slot);
        let header = crate::savestate::slots::Header { saved: "2026-09-26 12:00:00".into(), program: "KEEN4E.EXE".into(), ..Default::default() };
        self.states.push(SlotView { slot, header: Some(header), picture: Some(Frame::new(160, 100)) });
        self.slot = slot;
        Ok(format!("Saved to slot {}", slot))
    }

    fn load_state(&mut self, slot: u8) -> Result<String, String> {
        self.loaded.push(slot);
        self.slot = slot;
        Ok(format!("Loaded slot {}", slot))
    }

    fn delete_state(&mut self, slot: u8) -> Result<(), String> {
        self.states.retain(|s| s.slot != slot);
        Ok(())
    }

    fn autoexec(&self) -> Result<Vec<String>, String> {
        Ok(self.autoexec.clone())
    }

    fn game_pad(&self, _id: &str) -> Result<crate::almanac_note::GamePad, String> {
        Ok(crate::almanac_note::GamePad {
            lines: self.pad.clone(),
            almanac: self.pad_is_almanacs,
        })
    }

    fn almanac_has_touch(&mut self, touch: crate::touch::Touch) {
        self.almanac_touches.push(touch);
    }

    fn almanac_save_pad(&mut self, lines: &[(String, String)]) -> Result<Option<String>, String> {
        self.almanac_pads.push(lines.to_vec());
        Ok(Some("the gamepad plays with its mapping".to_string()))
    }

    fn save_game_pad(&mut self, id: &str, lines: &[(String, String)]) -> Result<PathBuf, String> {
        self.pad_saves.push((id.to_string(), lines.to_vec()));
        self.pad = lines.to_vec();
        Ok(format!("/cfg/games/{}.conf", id).into())
    }

    fn save_autoexec(&mut self, lines: &[String]) -> Result<(), String> {
        self.autoexec = lines.to_vec();
        Ok(())
    }

    fn lan(&self) -> Option<crate::net::LanView> {
        self.lan.clone()
    }

    fn browse_rooms(&mut self, relay: Option<&str>, filter: &str) -> Result<(), String> {
        self.browsed.push((relay.map(String::from), filter.to_string()));
        if let Some(lan) = &mut self.lan {
            lan.listing.asking = true;
        }
        Ok(())
    }

    fn join_room(&mut self, relay: Option<&str>, room: &str, password: &str) -> Result<(), String> {
        self.joined.push((relay.map(String::from), room.to_string(), password.to_string()));
        Ok(())
    }

    fn leave_room(&mut self) {
        self.left += 1;
    }

    fn disband_room(&mut self) {
        self.disbanded += 1;
    }

    fn host_room(&mut self, room: &str, password: &str) -> Result<(), String> {
        self.hosted.push((room.to_string(), password.to_string()));
        Ok(())
    }
}

fn opened(host: &FakeHost) -> ConfigUi {
    let mut ui = ConfigUi::new();
    ui.open(&Settings::default(), Some("/cfg/rust-dos.conf".into()), host);
    ui
}

fn keys(ui: &mut ConfigUi, host: &mut FakeHost, keys: &[UiKey]) {
    for &key in keys {
        ui.key(key, host);
    }
}

/// The values the list Enter opens shows, closed again: without the
/// default at its top, unless no other entry has that value.
fn listed(ui: &mut ConfigUi, host: &mut FakeHost) -> Vec<String> {
    ui.key(UiKey::Enter, host);
    let popup = ui.popup.as_ref().expect("Enter lists the values");
    let mut values: Vec<String> =
        popup.choices.iter().map(|s| popup.item.value(s, None)).collect();
    ui.key(UiKey::Esc, host);
    if ui.item().is_some_and(|item| ui.has_default(item)) && values[1..].contains(&values[0]) {
        values.remove(0);
    }
    values
}

/// Pick `value`, as the window shows it, from the list Enter opens.
fn pick(ui: &mut ConfigUi, host: &mut FakeHost, value: &str) {
    let values = listed(ui, host);
    let at = values.iter().position(|v| v == value).unwrap_or_else(|| panic!("{:?} isn't in {:?}", value, values));
    ui.key(UiKey::Enter, host);
    let at = at + ui.popup.as_ref().unwrap().choices.len() - values.len();
    ui.key(UiKey::Home, host);
    for _ in 0..at {
        ui.key(UiKey::Down, host);
    }
    ui.key(UiKey::Enter, host);
}

fn status(ui: &ConfigUi) -> (&str, bool) {
    ui.status.as_ref().map_or(("", false), |s| (s.text.as_str(), s.error))
}

#[test]
fn the_cpu_follows_the_card_until_one_is_picked() {
    use crate::cpu::CpuModel;
    use crate::video::adapter::Adapter;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    use UiKey::*;
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    assert_eq!(Item::Cpu.value(&ui.settings, None), "486 (auto)");
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    pick(&mut ui, &mut host, Adapter::ToadForce.describe());
    assert_eq!(host.applied.last().unwrap().cpu, None);
    assert_eq!(Item::Cpu.value(&ui.settings, None), "Pentium III (auto)");
    // Left steps from the model the machine has, and sets it.
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(host.applied.last().unwrap().cpu, Some(CpuModel::PentiumII));
    assert_eq!(Item::Cpu.value(&ui.settings, None), "Pentium II");
    // Delete goes back to the card's.
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().cpu, None);
    assert_eq!(host.applied.last().unwrap().cpu_model(), CpuModel::PentiumIII);

    // The list opens on the default, the model the machine has, and that
    // model is there as one to choose, too.
    keys(&mut ui, &mut host, &[Enter]);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!((popup.selected, popup.choices[0].cpu), (0, None));
    keys(&mut ui, &mut host, &[Enter]);
    pick(&mut ui, &mut host, "Pentium III");
    assert_eq!(host.applied.last().unwrap().cpu, Some(CpuModel::PentiumIII));
    keys(&mut ui, &mut host, &[Delete]);

    // Another card brings its processor, and the memory is cut to what
    // that one takes.
    ui.settings.memsize = Some(256);
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    pick(&mut ui, &mut host, Adapter::Vga.describe());
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.cpu_model(), applied.memsize), (CpuModel::I486, Some(128)));
}

/// The settings window opened on `cpu` set to `cpu`, on the emulator
/// page, at the video card's row.
fn at_the_card_with_cpu(host: &FakeHost, cpu: crate::cpu::CpuModel) -> ConfigUi {
    let mut ui = ConfigUi::new();
    let settings = Settings { cpu: Some(cpu), ..Settings::default() };
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    ui
}

#[test]
fn a_toadforce_picked_unsets_a_cpu_its_games_dont_run_on() {
    use crate::cpu::CpuModel;
    use crate::video::adapter::Adapter;
    // The cpu=486 the settings window of an earlier rust-dos saved gives
    // way to the card's default, and the processor row shows it at once.
    let mut host = FakeHost::new();
    let mut ui = at_the_card_with_cpu(&host, CpuModel::I486);
    pick(&mut ui, &mut host, Adapter::ToadForce.describe());
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.cpu, applied.cpu_model()), (None, CpuModel::PentiumIII));
    assert_eq!(Item::Cpu.value(&ui.settings, None), "Pentium III (auto)");

    // A 486 picked afterwards stays a 486, and so does the card.
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    pick(&mut ui, &mut host, CpuModel::I486.describe());
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.cpu, applied.machine), (Some(CpuModel::I486), Adapter::ToadForce));
    assert!(applied.cpu_below_card());
    // The card's list opens on the ToadForce, and picking it again keeps
    // the 486.
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    keys(&mut ui, &mut host, &[UiKey::Enter]);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!(popup.choices[popup.selected].machine, Adapter::ToadForce);
    keys(&mut ui, &mut host, &[UiKey::Enter]);
    assert_eq!(ui.settings.cpu, Some(CpuModel::I486));

    // Away from the ToadForce a set processor stays as it is.
    pick(&mut ui, &mut host, Adapter::Vga.describe());
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.cpu, applied.machine), (Some(CpuModel::I486), Adapter::Vga));
}

#[test]
fn a_toadforce_picked_keeps_a_cpu_its_games_run_on() {
    use crate::cpu::CpuModel;
    use crate::video::adapter::Adapter;
    for cpu in [CpuModel::PentiumII, CpuModel::PentiumIII] {
        let mut host = FakeHost::new();
        let mut ui = at_the_card_with_cpu(&host, cpu);
        pick(&mut ui, &mut host, Adapter::ToadForce.describe());
        let applied = host.applied.last().unwrap();
        assert_eq!((applied.cpu, applied.machine), (Some(cpu), Adapter::ToadForce));
        assert_eq!(Item::Cpu.value(&ui.settings, None), cpu.describe());
    }
}

#[test]
fn auto_speed_target_steps_and_is_typed() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    use UiKey::*;
    // Only at auto speed.
    assert!(ui.items().contains(&Item::AutoFps));
    ui.settings.cycles = CpuSpeed::Fixed(3000);
    assert!(!ui.items().contains(&Item::AutoFps));
    ui.settings.cycles = CpuSpeed::default();
    ui.row = ui.items().iter().position(|&i| i == Item::AutoFps).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("auto (display refresh)"));
    // Right steps up from auto through the rates, Left back to auto.
    keys(&mut ui, &mut host, &[Right, Right]);
    assert_eq!(host.applied.last().unwrap().auto_fps, Some(24));
    keys(&mut ui, &mut host, &[Left, Left, Left]);
    assert_eq!(host.applied.last().unwrap().auto_fps, None);
    // Any rate in range is typed, and auto again.
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace, Backspace, Backspace]);
    ui.text("33", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().auto_fps, Some(33));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("33 fps"));
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace]);
    ui.text("5", &mut host);
    ui.key(Enter, &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    keys(&mut ui, &mut host, &[End, Backspace]);
    ui.text("auto", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().auto_fps, None);
}

#[test]
fn settings_change_live() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;
    // Display: scale up twice with Right, and fullscreen on from its list.
    keys(&mut ui, &mut host, &[Tab, Right, Right, Down]);
    pick(&mut ui, &mut host, "on");
    let last = host.applied.last().unwrap();
    assert_eq!((last.scale, last.fullscreen), (3, true));
    assert_eq!(host.applied.len(), 3);

    // Emulator: type a speed, then a bad one.
    keys(&mut ui, &mut host, &[Tab, Enter, End]);
    for _ in 0.."auto".len() {
        ui.key(Backspace, &mut host);
    }
    ui.text("3000", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().cycles, CpuSpeed::Fixed(3000));
    assert!(ui.edit.is_none());
    keys(&mut ui, &mut host, &[Enter, Home]);
    ui.text("x", &mut host);
    ui.key(Enter, &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert!(ui.edit.is_some());
    ui.key(Esc, &mut host);
    // Left and Right step through some speeds.
    keys(&mut ui, &mut host, &[Right]);
    assert_eq!(host.applied.last().unwrap().cycles, CpuSpeed::Fixed(5000));
    keys(&mut ui, &mut host, &[Left, Left, Left]);
    assert_eq!(host.applied.last().unwrap().cycles, CpuSpeed::Fixed(1000));

    // The CPU core changes at once.
    ui.row = ui.items().iter().position(|&i| i == Item::Core).unwrap();
    pick(&mut ui, &mut host, "dynamic recompiler");
    assert_eq!(host.applied.last().unwrap().core, crate::cpu::CoreMode::Dynamic);
    assert!(!status(&ui).0.contains("prompt"), "{:?}", status(&ui));

    // So does the FPU's arithmetic, exact or fast.
    ui.row = ui.items().iter().position(|&i| i == Item::Fpu).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("exact"));
    pick(&mut ui, &mut host, "fast (not exact)");
    assert!(host.applied.last().unwrap().fpu_fast);
    assert!(!status(&ui).0.contains("prompt"), "{:?}", status(&ui));
    pick(&mut ui, &mut host, "exact");
    assert!(!host.applied.last().unwrap().fpu_fast);

    // Memory steps up to what the 486 takes and waits for the next start.
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 16 MB ■■■■······· (auto)"));
    keys(&mut ui, &mut host, &[Right]);
    assert_eq!(host.applied.last().unwrap().memsize, Some(20));
    assert!(status(&ui).0.contains("next time"), "{:?}", status(&ui));
    // Typed, no further than 2 MB and what the CPU takes, and back to 16
    // with Delete.
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace]);
    ui.text("1", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(status(&ui), ("invalid memsize '1' (2 to 512 MB)", true));
    keys(&mut ui, &mut host, &[End, Backspace]);
    ui.text("256", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(status(&ui), ("A 486 takes up to 128 MB", true));
    keys(&mut ui, &mut host, &[End, Backspace, Backspace, Backspace]);
    ui.text("62", &mut host);
    keys(&mut ui, &mut host, &[Enter, Right, Right, Right]);
    assert_eq!(host.applied.last().unwrap().memsize, Some(128));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("128 MB ■■■■■■■■■■■"));
    for _ in 0..10 {
        ui.key(Left, &mut host);
    }
    assert_eq!(host.applied.last().unwrap().memsize, Some(4));
    keys(&mut ui, &mut host, &[Left, Left]);
    assert_eq!(host.applied.last().unwrap().memsize, Some(2));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("  2 MB ···········"));
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().memsize, None);
    assert_eq!(host.applied.last().unwrap().memory_mb(), 16);

    // While it isn't set, another CPU or display adapter changes the
    // default it shows, for the next start.
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    pick(&mut ui, &mut host, "Pentium II");
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.memsize, applied.memory_mb()), (None, 64));
    assert!(status(&ui).0.contains("default is now 64 MB"), "{:?}", status(&ui));
    assert_eq!(Item::Memsize.value(&ui.settings, None), " 64 MB ■■■■■■■■■······ (auto)");
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    pick(&mut ui, &mut host, crate::video::adapter::Adapter::ToadForce.describe());
    assert_eq!(Item::Memsize.value(&ui.settings, None), "128 MB ■■■■■■■■■■■···· (auto)");
    // The row has room for it: 31 columns on the 80-column window.
    assert!(Item::Memsize.value(&ui.settings, None).chars().count() <= 31);
    assert!(status(&ui).0.contains("default is now 128 MB"), "{:?}", status(&ui));
    // While a program runs the host says the card waits for it to end
    // (`pending_note`), and the memory's note follows its own.
    let running = "Takes effect when the running program ends";
    host.note = Some(running.to_string());
    pick(&mut ui, &mut host, crate::video::adapter::Adapter::default().describe());
    let (note, _) = status(&ui);
    assert_eq!(note, "Takes effect when the running program ends; memory 64 MB at next start");
    // Both fit the status line, 72 columns on the 80-column screen
    // (`fit` cuts the middle out of a longer one), also with a
    // three-digit size.
    assert!(note.chars().count() < 72, "{:?}", note);
    host.note = None;
    pick(&mut ui, &mut host, crate::video::adapter::Adapter::ToadForce.describe());
    // Set by the user, it stays through them, down to what a CPU takes.
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(host.applied.last().unwrap().memsize, Some(96));
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    pick(&mut ui, &mut host, "Pentium III");
    assert_eq!(host.applied.last().unwrap().memory_mb(), 96);
    assert!(!status(&ui).0.contains("default"), "{:?}", status(&ui));
    pick(&mut ui, &mut host, "386");
    assert_eq!(host.applied.last().unwrap().memsize, Some(64));
    // Back to the test's machine.
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    pick(&mut ui, &mut host, crate::video::adapter::Adapter::default().describe());
    ui.row = ui.items().iter().position(|&i| i == Item::Cpu).unwrap();
    pick(&mut ui, &mut host, "486");
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().memsize, None);

    // The disk speed changes at once.
    ui.row = ui.items().iter().position(|&i| i == Item::FloppyDiskSpeed).unwrap();
    pick(&mut ui, &mut host, "slow (~30 kB/s)");
    assert_eq!(host.applied.last().unwrap().disk.floppy_disk_speed, crate::diskio::DiskSpeed::Slow);
    assert!(status(&ui).0.is_empty() || !status(&ui).0.contains("next time"), "{:?}", status(&ui));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("slow (~30 kB/s)"));
}

#[test]
fn sound_conflicts_are_reported() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Sound);
    // The Ultrasound's base port onto the Sound Blaster's 220h.
    ui.row = ui.items().iter().position(|&i| i == Item::GusPorts).unwrap();
    pick(&mut ui, &mut host, "220h");
    assert_eq!(host.applied.last().unwrap().sound.gus.base, 0x220);
    assert!(status(&ui).1 && status(&ui).0.contains("gusbase 220"), "{:?}", status(&ui));

    // The Ultrasound's drive skips the letters that are taken.
    ui.row = ui.items().iter().position(|&i| i == Item::GusDrive).unwrap();
    ui.settings.sound.gus.drive = None;
    assert_eq!(listed(&mut ui, &mut host)[..3], ["none", "D:", "E:"]);
    pick(&mut ui, &mut host, "D:");
    assert_eq!(ui.settings.sound.gus.drive, Some(3));
}

#[test]
fn a_cards_port_irq_and_dma_share_a_row() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    use UiKey::*;
    ui.show_page(Page::Sound);
    ui.row = ui.items().iter().position(|&i| i == Item::SbPorts).unwrap();
    let value = |ui: &ConfigUi| ui.item().map(|i| i.value(&ui.settings, None)).unwrap();
    assert_eq!(value(&ui), "220h, IRQ 7, DMA 1, HDMA 5");

    // Left and Right go to the field beside, no further than the ends,
    // changing none, and Enter lists its values.
    pick(&mut ui, &mut host, "230h");
    assert_eq!(host.applied.last().unwrap().sound.sb.base, 0x230);
    let applied = host.applied.len();
    keys(&mut ui, &mut host, &[Left, Right]);
    assert_eq!((ui.field, host.applied.len()), (1, applied));
    pick(&mut ui, &mut host, "9");
    assert_eq!(host.applied.last().unwrap().sound.sb.irq, 9);
    // In the list, Left and Right go on to the list of the field beside.
    keys(&mut ui, &mut host, &[Enter, Right, Right, Down, Down, Enter]);
    assert_eq!((ui.field, host.applied.last().unwrap().sound.sb.dma16), (3, 6));
    let applied = host.applied.len();
    keys(&mut ui, &mut host, &[Right, Enter, Right, Esc]);
    assert_eq!((ui.field, host.applied.len()), (3, applied));

    // The high DMA channel is the SB16's alone.
    ui.settings.sound.sb.model = SbModel::SbPro2;
    assert_eq!(value(&ui), "230h, IRQ 9, DMA 1");

    // A click on a field's button lists its values, and a click picks one.
    let mut frame = Frame::new(640, 400);
    let mut hit = |ui: &mut ConfigUi, target: fn(&Target) -> bool| {
        ui.draw(&mut frame);
        let h = ui.hits.iter().find(|h| target(&h.target)).unwrap();
        let layout = Layout::for_frame(640, 400);
        ((layout.x + h.col * 8 + 4) as i32, (layout.y + h.row * layout.cell_h + 4) as i32)
    };
    let (x, y) = hit(&mut ui, |t| matches!(t, Target::RowField(_, 2)));
    ui.click(x, y, &mut host);
    assert_eq!((ui.field, ui.popup.as_ref().map(|p| p.item)), (2, Some(Item::SbDma)));
    let (x, y) = hit(&mut ui, |t| matches!(t, Target::PopupRow(3)));
    ui.click(x, y, &mut host);
    assert_eq!(host.applied.last().unwrap().sound.sb.dma8, 3);
    let (x, y) = hit(&mut ui, |t| matches!(t, Target::RowField(_, 1)));
    ui.click(x, y, &mut host);
    let (x, y) = hit(&mut ui, |t| matches!(t, Target::PopupRow(3)));
    ui.click(x, y, &mut host);
    assert!(ui.popup.is_none());
    assert_eq!((ui.field, host.applied.last().unwrap().sound.sb.irq), (1, 5));

    // Another row starts at its first field.
    keys(&mut ui, &mut host, &[Down, Up]);
    assert_eq!(ui.field, 0);
}

#[test]
fn enter_lists_a_settings_values_to_pick_from() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Sound);
    ui.row = ui.items().iter().position(|&i| i == Item::Midi).unwrap();

    // Enter lists the synthesizers, the one set selected; moving about and
    // Esc leave it as it was.
    ui.key(Enter, &mut host);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!((popup.item, popup.selected), (Item::Midi, 0));
    keys(&mut ui, &mut host, &[Down, Esc]);
    assert!(ui.popup.is_none() && host.applied.is_empty());

    // Enter picks the one selected; a letter selects the next that starts
    // with it.
    keys(&mut ui, &mut host, &[Enter, End, Enter]);
    assert_eq!(host.applied.last().unwrap().sound.midisynth, MidiSynth::None);
    ui.key(Enter, &mut host);
    ui.text("u", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().sound.midisynth, MidiSynth::Gus);
    // Picking the value it has changes nothing.
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert_eq!(host.applied.len(), 2);
    // The CPU speed is still typed.
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    ui.key(Enter, &mut host);
    assert!(ui.popup.is_none() && ui.edit.is_some());
    ui.key(Esc, &mut host);

    // A list longer than the page has room for scrolls, in the page's rows.
    let layouts = crate::keylayout::LayoutSetting::all();
    ui.row = ui.items().iter().position(|&i| i == Item::KeyboardLayout).unwrap();
    ui.key(Enter, &mut host);
    let mut frame = Frame::new(640, 350);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let at = |col: usize, row: usize| ((layout.x + col * 8 + 4) as i32, (layout.y + row * layout.cell_h + 4) as i32);
    let shown = |ui: &ConfigUi| -> Vec<(usize, usize, usize)> {
        ui.hits
            .iter()
            .filter_map(|h| match h.target {
                Target::PopupRow(i) => Some((i, h.col, h.row)),
                _ => None,
            })
            .collect()
    };
    let rows = shown(&ui);
    assert!(rows.len() < layouts.len() && rows.len() == ui.popup.as_ref().unwrap().visible);
    assert!(rows.iter().all(|&(_, _, row)| (4..layout.rows - 5).contains(&row)), "{:?}", rows);
    ui.key(End, &mut host);
    ui.draw(&mut frame);
    // The default comes before them.
    assert_eq!(shown(&ui).last().unwrap().0, layouts.len());
    // The wheel moves the selection, and a click picks a value.
    ui.wheel(2, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, layouts.len() - 2);
    ui.draw(&mut frame);
    let (i, col, row) = shown(&ui)[0];
    let (x, y) = at(col + 1, row);
    ui.click(x, y, &mut host);
    assert!(ui.popup.is_none());
    assert_eq!(host.applied.last().unwrap().keyboard_layout, layouts[i - 1]);

    // A click off the list closes it, and does nothing else.
    ui.key(Enter, &mut host);
    ui.draw(&mut frame);
    let applied = host.applied.len();
    let tab = ui.hits.iter().find(|h| matches!(h.target, Target::Tab(Page::Sound))).unwrap();
    let (x, y) = at(tab.col, tab.row);
    ui.click(x, y, &mut host);
    assert!(ui.popup.is_none());
    assert_eq!((ui.page, host.applied.len()), (Page::Emulator, applied));
}

#[test]
fn drives_mount_and_unmount() {
    let dir = std::path::absolute("target/test_config_ui/mount").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;

    // Ins opens the dialog on D:, the path is typed and mounted.
    ui.key(Insert, &mut host);
    assert_eq!(ui.dialog.as_ref().unwrap().drive, 3);
    ui.text(&dir.display().to_string(), &mut host);
    ui.key(Enter, &mut host);
    let (spec, replace) = host.mounts.last().unwrap().clone();
    assert_eq!((spec.drive, spec.path.as_path(), replace), (3, dir.as_path(), false));
    assert!(ui.dialog.is_none());
    assert_eq!(ui.drives.len(), 3);
    assert_eq!(ui.row, 1, "the new drive is selected");
    assert!(status(&ui).0.starts_with("Drive D: is mounted"), "{:?}", status(&ui));

    // Enter changes it, keeping the path; Mount replaces it.
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert!(host.mounts.last().unwrap().1);

    // Another folder as C: is kept once it is saved, and the page says so.
    keys(&mut ui, &mut host, &[Home, Enter, Enter]);
    assert_eq!(host.mounts.last().unwrap().0.drive, 2);
    assert!(status(&ui).0.contains("F2 keeps it for the next start"), "{:?}", status(&ui));

    // Z: stays.
    keys(&mut ui, &mut host, &[Home, Down, Down, Delete]);
    assert!(status(&ui).1);
    keys(&mut ui, &mut host, &[Up, Delete]);
    assert_eq!(host.unmounts, [3]);
    assert_eq!(ui.drives.len(), 2);

    // An empty path is refused. ("+ Mount a drive..." is above "+ Create
    // a disk image...".)
    keys(&mut ui, &mut host, &[End, Up, Enter, Enter]);
    assert!(status(&ui).1);
    assert!(ui.dialog.is_some());
    ui.key(Esc, &mut host);
    assert!(ui.dialog.is_none());
}

/// Issue 4285: C: becomes another letter, and is then free for a folder of
/// the player's own.
#[test]
fn c_moves_to_another_letter_and_gets_another_folder() {
    let dir = std::path::absolute("target/test_config_ui/own-c").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let mut host = FakeHost::new();
    // A folder that is there, by its whole path, as the machine has it.
    let old = std::path::absolute("src").unwrap();
    host.drives[0] =
        drive_info(&MountSpec { drive: 2, path: old, opts: MountOptions::default() });
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;
    ui.key(Enter, &mut host);
    ui.dialog.as_mut().unwrap().focus = Field::Drive;
    keys(&mut ui, &mut host, &[Right, Enter]);
    assert_eq!(host.remounts, [(2, 3)]);
    assert!(host.mounts.is_empty(), "it moved as it was");
    assert!(ui.dialog.is_none());
    // The empty C: is selected, and the page says what to do with it.
    assert_eq!((ui.row, ui.drives[0].kind, ui.drives[1].drive), (0, DriveKind::Virtual, 3));
    let (text, error) = status(&ui);
    assert!(!error && text.starts_with("C: is now D:. Enter"), "{text}");
    assert!(text.contains("F2 keeps it") && text.len() <= 72, "{text}");

    let mut g = draw::Grid::new(80, 23);
    ui.draw_drives(&mut g, 3..19);
    let row: String = (0..g.cols).map(|c| g.cell(c, 3) as char).collect();
    assert!(row.contains("Enter picks a folder or image"), "{row}");

    // Enter on it takes the folder, on C: without another key.
    ui.key(Enter, &mut host);
    assert_eq!(ui.dialog.as_ref().unwrap().drive, 2);
    ui.text(&dir.display().to_string(), &mut host);
    ui.key(Enter, &mut host);
    let (spec, _) = host.mounts.last().unwrap();
    assert_eq!((spec.drive, spec.path.as_path()), (2, dir.as_path()));
    assert!(status(&ui).0.starts_with("Drive C: is mounted; F2 keeps it"), "{:?}", status(&ui));
}

#[test]
fn c_is_unmounted_by_del_and_in_its_dialog() {
    use UiKey::*;
    for in_dialog in [false, true] {
        let mut host = FakeHost::new();
        let mut ui = opened(&host);
        ui.show_page(Page::Drives);
        if in_dialog {
            ui.key(Enter, &mut host);
            ui.dialog.as_mut().unwrap().focus = Field::Unmount;
            ui.key(Enter, &mut host);
        } else {
            ui.key(Delete, &mut host);
        }
        assert_eq!(host.unmounts, [2]);
        assert!(ui.dialog.is_none() && dialog::is_empty_c(&ui.drives[0]));
        let (text, error) = status(&ui);
        assert!(!error && text.starts_with("C: is empty.") && text.len() <= 72, "{text}");
        // It stays in the list, with nothing more to unmount.
        ui.key(Delete, &mut host);
        assert_eq!(host.unmounts, [2]);
    }
    // The browser's C: is where the page keeps the files.
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::for_frontend(Frontend { window: false, host_files: false, osk: false });
    ui.open(&Settings::default(), None, &host);
    ui.show_page(Page::Drives);
    ui.key(Delete, &mut host);
    assert!(status(&ui).1 && host.unmounts.is_empty());
}

/// What the dialog changes besides the letter comes with it, and where that
/// can't be mounted the drive keeps its letter.
#[test]
fn a_drive_that_moves_takes_the_dialogs_other_changes() {
    use UiKey::*;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    ui.key(Enter, &mut host);
    let dialog = ui.dialog.as_mut().unwrap();
    (dialog.focus, dialog.read_only) = (Field::Drive, true);
    ui.key(Right, &mut host);
    host.mount_error = Some("It can't be".to_string());
    ui.key(Enter, &mut host);
    assert_eq!(host.remounts, [(2, 3), (3, 2)]);
    assert_eq!(status(&ui), ("It can't be", true));
    assert!(ui.dialog.is_some() && ui.drives[0].kind == DriveKind::HardDisk);
    host.mount_error = None;
    ui.key(Enter, &mut host);
    let (spec, replace) = host.mounts.last().unwrap();
    assert!(spec.drive == 3 && spec.opts.read_only && *replace);
    assert!(dialog::is_empty_c(&ui.drives[0]));
}

/// A program that runs may have files open on the drive: the window asks,
/// as before it closes a program.
#[test]
fn a_drive_goes_from_under_a_program_only_once_the_player_agrees() {
    use UiKey::*;
    let mut host = FakeHost::new();
    host.running = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    let mut frame = Frame::new(640, 400);
    keys(&mut ui, &mut host, &[Delete]);
    assert!(ui.pull.is_some() && host.unmounts.is_empty());
    ui.draw(&mut frame);
    ui.key(Esc, &mut host);
    assert!(ui.pull.is_none() && ui.open && host.unmounts.is_empty());

    ui.key(Enter, &mut host);
    ui.dialog.as_mut().unwrap().focus = Field::Drive;
    keys(&mut ui, &mut host, &[Right, Enter]);
    assert!(ui.pull.is_some() && host.remounts.is_empty());
    ui.key(Char('n'), &mut host);
    assert!(ui.dialog.is_some(), "back to the dialog");
    keys(&mut ui, &mut host, &[Enter, Char('y')]);
    assert_eq!(host.remounts, [(2, 3)]);
    keys(&mut ui, &mut host, &[Down, Delete, Enter]);
    assert_eq!(host.unmounts, [3]);
}

#[test]
fn images_mount_as_bios_disks() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;
    // Ins, then Drive: left past B: and A: to the BIOS disks, 3 then 2.
    ui.key(Insert, &mut host);
    ui.text("/os/win98.vhd", &mut host);
    let dialog = ui.dialog.as_mut().unwrap();
    dialog.focus = Field::Drive;
    keys(&mut ui, &mut host, &[Left, Left, Left, Left, Enter]);
    let disk = crate::disk::numbered_drive(2);
    let (spec, _) = host.mounts.last().unwrap().clone();
    assert_eq!((spec.drive, spec.opts.kind), (disk, DriveKind::HardDisk));
    // The path is absolute as the host has it: `C:\os\win98.vhd` on
    // Windows, where it is on the current folder's drive.
    let image = std::path::absolute("/os/win98.vhd").unwrap();
    assert_eq!(
        status(&ui).0,
        format!("BIOS disk 2 (80h) is mounted as hdd {}", image.display())
    );
    // Listed after the lettered drives, by number, with its unit.
    assert_eq!(ui.drives.last().map(|d| d.drive), Some(disk));
    assert_eq!(ui.drives[ui.row].drive, disk, "the new disk is selected");
    assert_eq!(ui.drive_flags(&ui.drives[ui.row]), "80h");
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    // Enter changes it as itself; Del unmounts it.
    ui.key(Enter, &mut host);
    assert_eq!(ui.dialog.as_ref().unwrap().title(), "Change BIOS disk 2 (80h)");
    ui.draw(&mut frame);
    ui.key(Esc, &mut host);
    ui.key(Delete, &mut host);
    assert_eq!(host.unmounts, [disk]);
    assert_eq!(status(&ui).0, "BIOS disk 2 (80h) has been unmounted");
}

#[test]
fn the_file_picker_has_a_button_for_each_drive() {
    let dir = std::path::absolute("target/test_config_ui/drive_buttons").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    // Folders stand for the drives' roots, named by their letters alone:
    // a name can't have a colon on Windows, where `dir.join("C:")` is the
    // drive C: itself.
    for d in ["C/GAMES", "D"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;
    ui.key(Insert, &mut host);
    ui.text(&dir.join("C/GAMES").display().to_string(), &mut host);
    ui.open_browser(Pick::MountPath);
    let (browser, _) = ui.browser.as_mut().unwrap();
    // As Windows has them, which the picker only lists there.
    browser.drives = vec![dir.join("C"), dir.join("D"), dir.join("E")];
    assert_eq!(browser.drive(), Some(0));

    // A click on D: lists its root, and Left goes back to C:.
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    let button = ui.hits.iter().find(|h| matches!(h.target, Target::BrowserDrive(1))).unwrap();
    let layout = ui.layout.unwrap();
    let (x, y) = ((layout.x + button.col * 8 + 4) as i32, (layout.y + button.row * layout.cell_h + 4) as i32);
    ui.click(x, y, &mut host);
    assert_eq!(ui.browser.as_ref().unwrap().0.dir, dir.join("D"));
    // Right skips E:, which can't be listed (a CD drive without a disc).
    ui.key(Right, &mut host);
    assert_eq!(ui.browser.as_ref().unwrap().0.dir, dir.join("C"));
    ui.key(Left, &mut host);
    assert_eq!(ui.browser.as_ref().unwrap().0.dir, dir.join("D"));
    ui.draw(&mut frame);
    let row = |g: &Grid, r: usize| (0..g.cols).map(|c| g.cell(c, r) as char).collect::<String>();
    let mut g = Grid::new(76, 23);
    ui.draw_browser(&mut g, 3..19);
    assert!(row(&g, 4).contains("[C] [D] [E]"), "{}", row(&g, 4));
    // A button is named by its drive's root, as Windows gives them.
    assert_eq!(browser::Browser::drive_name(Path::new("C:\\")), "C:");

    // Elsewhere there are no drive letters, and no buttons.
    ui.browser.as_mut().unwrap().0.drives.clear();
    let mut g = Grid::new(76, 23);
    ui.draw_browser(&mut g, 3..19);
    assert!(!row(&g, 4).contains("[C]"));
    ui.key(Esc, &mut host);
    assert!(ui.browser.is_none() && ui.dialog.is_some());

    if let Ok(shots) = std::env::var("RUST_DOS_UI_SHOTS") {
        // As on Windows, for the documentation.
        let save = |ui: &mut ConfigUi, name: &str| {
            for (width, height) in [(640, 400), (1280, 800)] {
                let mut frame = Frame::new(width, height);
                ui.draw(&mut frame);
                let path = format!("{}/{}_{}x{}.png", shots, name, width, height);
                crate::capture::png::save(&frame, Path::new(&path)).unwrap();
            }
        };
        ui.config_file = Some(PathBuf::from("C:\\RUST-DOS\\rust-dos.conf"));
        ui.dialog.as_mut().unwrap().path = dialog::TextField::new("C:\\GAMES\\SAMNMAX");
        ui.dialog.as_mut().unwrap().focus = Field::Browse;
        save(&mut ui, "mount_dialog");
        ui.open_browser(Pick::MountPath);
        let (browser, _) = ui.browser.as_mut().unwrap();
        browser.drives = ["A:\\", "C:\\", "D:\\", "E:\\", "G:\\"].map(PathBuf::from).to_vec();
        browser.dir = PathBuf::from("C:\\GAMES");
        browser.entries = ["..", "DOOM", "KEEN", "SAMNMAX", "TIE", "dott.iso", "win95.img"]
            .map(|name| browser::Entry { name: name.to_string(), is_dir: !name.contains('.') || name == ".." })
            .into_iter()
            .collect();
        browser.select(4);
        save(&mut ui, "file_picker_drives");
    }
}

#[test]
fn drives_boot_now_or_at_startup() {
    let dir = std::path::absolute("target/test_config_ui/boot").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let image = dir.join("win95.img");
    std::fs::write(&image, [0u8; 512]).unwrap();
    let mut host = FakeHost::new();
    host.mount(MountSpec { drive: 3, path: image.clone(), opts: MountOptions::default() }, false).unwrap();
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    use UiKey::*;

    // C: is a directory, which doesn't boot.
    ui.key(Char('b'), &mut host);
    assert!(status(&ui).1 && host.booted.is_empty());

    // The dialog's Auto-boot only marks D:, which stays mounted as it is.
    keys(&mut ui, &mut host, &[Down, Enter]);
    ui.dialog.as_mut().unwrap().focus = Field::BootFlag;
    keys(&mut ui, &mut host, &[Right, Enter]);
    assert!(ui.dialog.is_none());
    assert_eq!(host.mounts.len(), 1);
    assert!(host.drives[1].mount.as_ref().unwrap().opts.boot);
    assert!(ui.drives[1].mount.as_ref().unwrap().opts.boot);
    assert!(status(&ui).0.contains("boots when Rust-DOS starts"), "{:?}", status(&ui));

    // B boots it now, and the window closes on the booted system.
    ui.key(Char('b'), &mut host);
    assert_eq!(host.booted, [3]);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("Booting from drive D:"));

    // So does the dialog's Boot.
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    keys(&mut ui, &mut host, &[Down, Enter]);
    ui.dialog.as_mut().unwrap().focus = Field::Boot;
    ui.key(Enter, &mut host);
    assert_eq!(host.booted, [3, 3]);
    assert!(!ui.is_open());
    assert_eq!(host.mounts.len(), 1, "D: stays mounted as it is");
}

/// Host directories on D: and up are shared with a booted system as hard
/// disks, which S copies back from, and a folder in its CD-ROM drive is a
/// disc R makes again.
#[test]
fn a_booted_systems_drives() {
    use UiKey::*;
    let mut host = FakeHost::new();
    let d = MountSpec { drive: 3, path: "/share".into(), opts: MountOptions::default() };
    let e = MountSpec { drive: 4, path: "/cd".into(), opts: MountOptions { kind: DriveKind::CdRom, read_only: true, ..Default::default() } };
    let f = MountSpec { drive: 5, path: "/mine".into(), opts: MountOptions { share: Some(false), ..Default::default() } };
    host.drives.extend([drive_info(&d), drive_info(&e), drive_info(&f)]);
    host.drives.sort_by_key(|d| d.drive);
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    let flags: Vec<String> = ui.drives.iter().map(|d| ui.drive_flags(d)).collect();
    assert_eq!(flags, ["", "share", "ro", "", ""]);

    host.boot_view = Some(BootView { cd_drive: Some(4), shared: vec![(3, 0x81)] });
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    let flags: Vec<String> = ui.drives.iter().map(|d| ui.drive_flags(d)).collect();
    assert_eq!(flags, ["", "81h", "CD ro", "", ""]);
    keys(&mut ui, &mut host, &[Down, Char('s')]);
    assert_eq!(host.synced, [3]);
    assert_eq!(status(&ui), ("Drive D: is copied", false));
    keys(&mut ui, &mut host, &[Char('r'), Down, Char('s'), Char('r')]);
    assert_eq!((host.synced.len(), host.reinserted.as_slice()), (1, &[4][..]));
}

#[test]
fn save_and_close() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    assert_eq!(ui.page, Page::Games, "the window first opens on the games");
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.saved.len(), 1);
    assert_eq!(status(&ui), ("Saved to /cfg/rust-dos.conf", false));

    // What changed on every page is saved, whichever page F2 is pressed on.
    use UiKey::*;
    ui.show_page(Page::Display);
    pick(&mut ui, &mut host, "2x");
    ui.show_page(Page::Sound);
    pick(&mut ui, &mut host, "SB Pro 2");
    ui.show_page(Page::Games);
    ui.key(Save, &mut host);
    let saved = host.saved.last().unwrap();
    assert_eq!((saved.scale, saved.sound.sb.model), (2, SbModel::SbPro2));

    // Opened again, it is on the page it was left on.
    ui.show_page(Page::Sound);
    ui.close();
    ui.open(&Settings::default(), None, &host);
    assert_eq!(ui.page, Page::Sound);
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.saved.len(), 2);
    assert!(status(&ui).1);

    ui.key(UiKey::Esc, &mut host);
    assert!(!ui.is_open());
}

#[test]
fn every_page_draws_and_clicks() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    for (width, height) in [(640, 400), (640, 350), (400, 300), (1024, 768)] {
        let mut frame = Frame::new(width, height);
        for page in PAGES {
            ui.show_page(page);
            ui.draw(&mut frame);
            // And every setting picked from values lists them.
            for row in 0..ui.items().len() {
                if ui.items()[row].input() == Input::Choice {
                    ui.row = row;
                    ui.key(UiKey::Enter, &mut host);
                    assert!(ui.popup.is_some(), "{:?}", ui.items()[row]);
                    ui.draw(&mut frame);
                    ui.key(UiKey::Esc, &mut host);
                }
            }
        }
        ui.show_page(Page::Drives);
        ui.key(UiKey::Insert, &mut host);
        ui.draw(&mut frame);
        ui.key(UiKey::Esc, &mut host);
    }

    // Clicking the Sound tab, then the button of its first setting and a
    // value in its list.
    let mut frame = Frame::new(640, 400);
    ui.show_page(Page::Drives);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let at = |col: usize, row: usize| ((layout.x + col * 8 + 4) as i32, (layout.y + row * layout.cell_h + 4) as i32);
    let tab = ui.hits.iter().find(|h| matches!(h.target, Target::Tab(Page::Sound))).unwrap();
    let (x, y) = at(tab.col, tab.row);
    ui.click(x, y, &mut host);
    assert_eq!(ui.page, Page::Sound);
    ui.draw(&mut frame);
    let button = ui.hits.iter().find(|h| matches!(h.target, Target::Button(0))).unwrap();
    let (x, y) = at(button.col, button.row);
    ui.click(x, y, &mut host);
    assert_eq!(ui.popup.as_ref().map(|p| p.item), Some(Item::SbType));
    ui.draw(&mut frame);
    let value = ui.hits.iter().find(|h| matches!(h.target, Target::PopupRow(3))).unwrap();
    let (x, y) = at(value.col, value.row);
    ui.click(x, y, &mut host);
    assert_eq!(ui.settings.sound.sb.model, SbModel::SbPro2);
    // Its ► steps it.
    ui.draw(&mut frame);
    let step = ui.hits.iter().find(|h| matches!(h.target, Target::Step(0, 1))).unwrap();
    let (x, y) = at(step.col, step.row);
    ui.click(x, y, &mut host);
    assert_eq!(ui.settings.sound.sb.model, SbModel::SbPro1);

    // And the ► of the Mixer page's first slider.
    ui.show_page(Page::Mixer);
    ui.draw(&mut frame);
    let step = ui.hits.iter().find(|h| matches!(h.target, Target::Step(0, 1))).unwrap();
    let (x, y) = at(step.col, step.row);
    ui.click(x, y, &mut host);
    assert_eq!(ui.settings.mixer.level(Channel::Master), 110);
}

#[test]
fn long_pages_have_a_scroll_bar() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 400);
    let layout = Layout::for_frame(640, 400);
    let at = |col: usize, row: usize| ((layout.x + col * 8 + 4) as i32, (layout.y + row * layout.cell_h + 4) as i32);
    // The scroll bar's rows that page up and down (below the tabs, whose
    // arrow is in the same column).
    let bar = |ui: &ConfigUi| -> Vec<(usize, UiKey)> {
        ui.hits
            .iter()
            .filter(|h| h.col == layout.cols - 2 && h.row > 1)
            .filter_map(|h| match h.target {
                Target::Key(key) => Some((h.row, key)),
                _ => None,
            })
            .collect()
    };

    // The Display and Sound pages fit.
    for page in [Page::Display, Page::Sound] {
        ui.show_page(page);
        ui.draw(&mut frame);
        assert!(bar(&ui).is_empty(), "{:?}", page);
    }

    // The Emulator page doesn't: the thumb is at the top, and below it the
    // bar pages down.
    ui.show_page(Page::Emulator);
    ui.draw(&mut frame);
    let (visible, total) = (ui.visible, ui.items().len());
    assert!(total > visible, "{} rows in {}", total, visible);
    let rows = bar(&ui);
    assert!(rows.iter().all(|&(_, key)| key == UiKey::PageDown), "{:?}", rows);
    assert_eq!(rows.first().unwrap().0, 3 + visible - rows.len());
    let (x, y) = at(layout.cols - 2, rows.last().unwrap().0);
    ui.click(x, y, &mut host);
    assert_eq!(ui.row, visible);
    ui.draw(&mut frame);
    assert_eq!(ui.scroll, 1);
    ui.key(UiKey::End, &mut host);
    ui.draw(&mut frame);
    assert_eq!(ui.scroll, total - visible);

    // At the end, the thumb is at the bottom and the bar above pages up.
    let rows = bar(&ui);
    assert!(rows.iter().all(|&(_, key)| key == UiKey::PageUp), "{:?}", rows);
    assert_eq!(rows.first().unwrap().0, 3);
    let (x, y) = at(layout.cols - 2, 3);
    ui.click(x, y, &mut host);
    assert_eq!(ui.row, total - 1 - visible);
}

#[test]
fn vrr_turns_on_at_once() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Display);
    ui.row = ui.items().iter().position(|&i| i == Item::Vrr).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("off"));
    pick(&mut ui, &mut host, "on");
    assert!(host.applied.last().unwrap().vrr);
}

#[test]
#[cfg(feature = "vr")]
fn the_headset_s_resolution_steps_in_tens_and_its_graphics_apply_at_the_next_start() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.settings.vr.mode = crate::vr::VrMode::Headset;
    ui.show_page(Page::Vr);
    ui.row = ui.items().iter().position(|&i| i == Item::VrResolution).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("auto: adapts on a standalone headset"));
    // From auto, as from 100%.
    keys(&mut ui, &mut host, &[UiKey::Left, UiKey::Left]);
    assert_eq!(host.applied.last().unwrap().vr.resolution, Some(80));
    // From a number typed, to the next ten; never below the least.
    ui.settings.vr.resolution = Some(75);
    keys(&mut ui, &mut host, &[UiKey::Left]);
    assert_eq!(ui.settings.vr.resolution, Some(70));
    keys(&mut ui, &mut host, &[UiKey::Left; 8]);
    assert_eq!(ui.settings.vr.resolution, Some(crate::vr::RESOLUTION_MIN));
    assert_eq!(Item::VrResolution.applies(), Applies::Now);
    ui.row = ui.items().iter().position(|&i| i == Item::VrGraphics).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("automatic"));
    pick(&mut ui, &mut host, "Vulkan bridge");
    assert_eq!(ui.settings.vr.graphics, crate::vr::VrGraphics::Vulkan);
    assert_eq!(Item::VrGraphics.applies(), Applies::NextStart);
    // Only with a headset.
    ui.settings.vr.mode = crate::vr::VrMode::Desktop;
    assert!(!Item::VrGraphics.shown(&ui.settings) && !Item::VrResolution.shown(&ui.settings));
}

#[test]
fn the_shell_s_suggestions_colors_and_history_turn_off_at_once() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    for item in [Item::ShellSuggestions, Item::ShellColors, Item::SaveShellHistory] {
        ui.row = ui.items().iter().position(|&i| i == item).unwrap();
        assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("on"));
        pick(&mut ui, &mut host, "off");
        assert_eq!(item.applies(), Applies::Now);
    }
    let shell = host.applied.last().unwrap().shell;
    assert!(!shell.autosuggest && !shell.colors && !shell.save_history);
}

#[test]
fn the_crt_shader_steps_through_the_looks() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Display);
    ui.row = ui.items().iter().position(|&i| i == Item::Shader).unwrap();
    keys(&mut ui, &mut host, &[Right, Right, Right, Right]);
    let looks: Vec<Shader> = host.applied.iter().map(|s| s.shader).collect();
    assert_eq!(looks, [Shader::Scanlines, Shader::Aperture, Shader::Crt, Shader::None]);
    assert_eq!(listed(&mut ui, &mut host), Shader::ALL.map(Shader::describe));
    pick(&mut ui, &mut host, "CRT");
    assert_eq!(host.applied.last().unwrap().shader, Shader::Crt);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("CRT"));

    // The CRT look has its curvature below it.
    ui.row = ui.items().iter().position(|&i| i == Item::Shader).unwrap();
    assert_eq!(ui.items()[ui.row + 1], Item::CrtCurvature);
    keys(&mut ui, &mut host, &[Down]);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 30% ■■■·······"));
    keys(&mut ui, &mut host, &[Right, Right]);
    assert_eq!(host.applied.last().unwrap().crt.curvature, 50);
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace]);
    ui.text("0", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().crt.curvature, 0);
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().crt.curvature, 30);
    assert_eq!(Item::CrtCurvature.applies(), Applies::Now);
    // And its glow below that.
    keys(&mut ui, &mut host, &[Down]);
    assert_eq!(ui.item(), Some(Item::CrtGlow));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 20% ■■········"));
    for _ in 0..10 {
        ui.key(Right, &mut host);
    }
    assert_eq!(host.applied.last().unwrap().crt.glow, 100);
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace, Backspace]);
    ui.text("150", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(status(&ui), ("The glow goes from 0 to 100%", true));
    keys(&mut ui, &mut host, &[Esc, Left]);
    assert_eq!(host.applied.last().unwrap().crt.glow, 90);
    assert_eq!(Item::CrtGlow.applies(), Applies::Now);
    keys(&mut ui, &mut host, &[Save]);
    assert_eq!(host.saved.last().unwrap().crt, crate::video::shader::CrtSettings { curvature: 30, glow: 90 });
    keys(&mut ui, &mut host, &[Up, Up]);
    pick(&mut ui, &mut host, "aperture grille");
    assert_eq!(host.applied.last().unwrap().shader, Shader::Aperture);
    assert!(!ui.items().contains(&Item::CrtCurvature));

    // Without shaders the window says so, and keeps the setting to save.
    host.no_shaders = true;
    pick(&mut ui, &mut host, "scanlines");
    assert_eq!(status(&ui), ("CRT shaders need OpenGL 3", true));
    assert_eq!(ui.settings.shader, Shader::Scanlines);
    keys(&mut ui, &mut host, &[Save]);
    assert_eq!(host.saved.last().unwrap().shader, Shader::Scanlines);
}

#[test]
fn the_upscaler_is_chosen_beside_the_crt_shader() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Display);
    ui.row = ui.items().iter().position(|&i| i == Item::Upscaler).unwrap();
    assert_eq!(ui.items()[ui.row + 1], Item::Shader);
    assert_eq!(listed(&mut ui, &mut host), Upscaler::ALL.map(Upscaler::describe));
    pick(&mut ui, &mut host, "xBRZ 2x");
    ui.row += 1;
    pick(&mut ui, &mut host, "CRT");
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.upscaler, applied.shader), (Upscaler::Xbrz, Shader::Crt));
    assert_eq!(Item::Upscaler.applies(), Applies::Now);
}

#[test]
fn the_monochrome_monitor_steps_through_the_phosphors() {
    use crate::video::mono::Monochrome;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Display);
    ui.row = ui.items().iter().position(|&i| i == Item::Monochrome).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("off (colour)"));
    assert_eq!(listed(&mut ui, &mut host), Monochrome::ALL.map(Monochrome::describe));
    pick(&mut ui, &mut host, "green");
    use Monochrome::*;
    assert_eq!(host.applied.last().unwrap().monochrome, Green);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("green"));
    keys(&mut ui, &mut host, &[Save]);
    assert_eq!(host.saved.last().unwrap().monochrome, Green);
    assert_eq!(Item::Monochrome.applies(), Applies::NowAndAtPrompt);

    // Programs see the new monitor at the prompt; the picture is new now.
    let colour = Settings::default().video_setup();
    assert!(pending_note(colour, &ui.settings).starts_with("The picture changed"));
    let cga = Settings { machine: crate::video::adapter::Adapter::Cga, ..ui.settings.clone() };
    assert_eq!(pending_note(colour, &cga), "Takes effect when the running program ends");
}

#[test]
fn the_mixer_page_sets_volumes() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Mixer);
    assert_eq!(ui.items().iter().filter(|i| matches!(i, Item::Volume(_))).count(), crate::mixer::CHANNELS);
    ui.row = ui.items().iter().position(|&i| i == Item::Volume(Channel::Fm)).unwrap();
    let fm = |host: &FakeHost| host.applied.last().unwrap().mixer.level(Channel::Fm);

    // Tens up and down, and no further than 0 and 200.
    keys(&mut ui, &mut host, &[Right]);
    assert_eq!(fm(&host), 110);
    keys(&mut ui, &mut host, &[Left, Left]);
    assert_eq!(fm(&host), 90);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 90% ■■■■■■■■■···········"));

    // A typed volume, then steps to the tens around it.
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace]);
    ui.text("85", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(fm(&host), 85);
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(fm(&host), 80);
    keys(&mut ui, &mut host, &[Right, Right]);
    assert_eq!(fm(&host), 100);

    // Too loud is refused.
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace, Backspace]);
    ui.text("250", &mut host);
    ui.key(Enter, &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert_eq!(ui.settings.mixer.level(Channel::Fm), 100);
    ui.key(Esc, &mut host);

    // Delete puts it back to 100.
    for _ in 0..30 {
        ui.key(Left, &mut host);
    }
    assert_eq!(fm(&host), 0);
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(fm(&host), 100);
    for _ in 0..30 {
        ui.key(Right, &mut host);
    }
    assert_eq!(fm(&host), 200);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(&*format!("200% {}", "■".repeat(20))));
    assert!(ui.items().iter().all(|i| i.applies() == Applies::Now));

    keys(&mut ui, &mut host, &[Save]);
    assert_eq!(host.saved.last().unwrap().mixer.level(Channel::Fm), 200);
}

#[test]
fn the_mixer_page_switches_filters_and_effects() {
    use crate::mixer::{ChorusPreset, ReverbPreset, SbFilter};
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Mixer);
    ui.row = ui.items().iter().position(|&i| i == Item::SpeakerFilter).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("on"));
    pick(&mut ui, &mut host, "off");
    assert!(!host.applied.last().unwrap().mixer.speaker_filter);
    ui.key(Down, &mut host);
    pick(&mut ui, &mut host, "off");
    assert_eq!(host.applied.last().unwrap().mixer.sb_filter, SbFilter::Off);
    ui.key(Down, &mut host);
    assert_eq!(ui.item(), Some(Item::SbCoupling));
    pick(&mut ui, &mut host, "off");
    assert!(!host.applied.last().unwrap().mixer.sb_coupling);
    // The effects' mixes show while they are on.
    assert!(!ui.items().contains(&Item::ReverbMix) && !ui.items().contains(&Item::ChorusMix));
    ui.key(Down, &mut host);
    pick(&mut ui, &mut host, ReverbPreset::Medium.name());
    assert_eq!(host.applied.last().unwrap().mixer.reverb, ReverbPreset::Medium);
    keys(&mut ui, &mut host, &[Down]);
    assert_eq!(ui.item(), Some(Item::ReverbMix));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 50% ■■■■■·····"));
    keys(&mut ui, &mut host, &[Right, Right, Right, Right, Right, Right]);
    assert_eq!(host.applied.last().unwrap().mixer.reverb_mix, 100);
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace, Backspace]);
    ui.text("35", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().mixer.reverb_mix, 35);
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(host.applied.last().unwrap().mixer.reverb_mix, 30);
    ui.key(Down, &mut host);
    pick(&mut ui, &mut host, ChorusPreset::Strong.name());
    assert_eq!(host.applied.last().unwrap().mixer.chorus, ChorusPreset::Strong);
    keys(&mut ui, &mut host, &[Down, Left, Left]);
    assert_eq!(host.applied.last().unwrap().mixer.chorus_mix, 30);
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().mixer.chorus_mix, 50);
    assert_eq!(Item::Reverb.applies(), Applies::Now);
    assert_eq!(Item::ChorusMix.applies(), Applies::Now);
    ui.draw(&mut Frame::new(640, 400));
    keys(&mut ui, &mut host, &[Save]);
    let saved = host.saved.last().unwrap().mixer;
    assert_eq!((saved.reverb_mix, saved.chorus_mix), (30, 50));

    // The MIXER command turning the chorus off takes its mix away.
    let mut mixer = saved;
    mixer.chorus = ChorusPreset::Off;
    ui.sync_mixer(mixer);
    assert!(!ui.items().contains(&Item::ChorusMix));
    assert_eq!(ui.item(), Some(Item::Chorus));
}

/// By default (`pause_in_settings=all`) the window pauses the program on
/// every page, Mixer and Stats included, where a player felt exposed with
/// it running; Space there runs it, and the page changing pauses it again.
#[test]
fn the_machine_waits_on_every_page_and_space_runs_it_on_mixer_and_stats() {
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    assert!(!ui.pauses_machine());
    ui.open(&Settings::default(), None, &host);
    for page in PAGES {
        ui.show_page(page);
        assert!(ui.pauses_machine(), "{page:?}");
    }
    ui.show_page(Page::Mixer);
    assert!(ui.previews_mixer(), "the Mixer page previews the sound while paused");
    ui.key(UiKey::Char(' '), &mut host);
    assert!(!ui.pauses_machine() && !ui.previews_mixer(), "Space runs it");
    ui.key(UiKey::Char(' '), &mut host);
    assert!(ui.pauses_machine(), "and pauses it again");
    ui.key(UiKey::Char(' '), &mut host);
    ui.show_page(Page::Stats);
    assert!(ui.pauses_machine(), "another page starts paused");
    ui.key(UiKey::Char(' '), &mut host);
    assert!(!ui.pauses_machine());
    ui.show_page(Page::Sound);
    ui.key(UiKey::Char(' '), &mut host);
    assert!(ui.pauses_machine(), "Space runs nothing on other pages");
    ui.show_page(Page::Stats);
    ui.key(UiKey::Char(' '), &mut host);
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.show_page(Page::Stats);
    assert!(ui.pauses_machine(), "the window opening again starts paused");
}

/// `pause_in_settings=not_mixer_stats`, as `true` was before `all`: the
/// Mixer and Stats pages run the program, and Space, or a gamepad's
/// button for it, pauses it there.
#[test]
fn the_machine_plays_on_the_mixer_and_stats_pages_with_not_mixer_stats() {
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    let pause_in_settings = PauseInSettings::NotMixerOrStats;
    let settings = Settings { pause_in_settings, ..Settings::default() };
    ui.open(&settings, None, &host);
    assert!(ui.pauses_machine());
    ui.show_page(Page::Mixer);
    assert!(!ui.pauses_machine() && !ui.previews_mixer());
    ui.key(UiKey::Char(' '), &mut host);
    assert!(ui.pauses_machine() && ui.previews_mixer(), "Space pauses it");
    ui.show_page(Page::Sound);
    assert!(ui.pauses_machine());
    ui.show_page(Page::Stats);
    assert!(!ui.pauses_machine(), "the Stats page shows it running");
    ui.key(UiKey::RunGame, &mut host);
    assert!(ui.pauses_machine(), "the pad's Space pauses it too");
}

#[test]
fn the_machine_runs_on_with_pause_in_settings_off() {
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    let settings = Settings { pause_in_settings: PauseInSettings::Never, ..Settings::default() };
    ui.open(&settings, None, &host);
    for page in [Page::Sound, Page::Mixer, Page::Stats] {
        ui.show_page(page);
        ui.key(UiKey::Char(' '), &mut host);
        assert!(!ui.pauses_machine() && !ui.previews_mixer(), "{page:?}");
    }
}

/// The hint names what Space does, and the status line says so while the
/// program runs behind the page.
#[test]
fn space_s_hint_and_the_running_banner_show_on_mixer_and_stats() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 400);
    let space_hint = |ui: &mut ConfigUi, frame: &mut Frame| {
        ui.draw(frame);
        ui.hits.iter().rfind(|h| matches!(h.target, Target::Key(UiKey::Char(' ')))).map(|h| h.width)
    };
    for page in [Page::Mixer, Page::Stats] {
        ui.show_page(page);
        assert_eq!(space_hint(&mut ui, &mut frame), Some("Space Run game".len()), "{page:?}");
        ui.key(UiKey::Char(' '), &mut host);
        assert_eq!(space_hint(&mut ui, &mut frame), Some("Space Pause game".len()), "{page:?}");
        assert!(ui.runs_on_page());
    }
    ui.show_page(Page::Sound);
    assert_eq!(space_hint(&mut ui, &mut frame), None);
}

#[test]
fn the_stats_page_draws_its_numbers_and_graphs() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Stats);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    ui.set_stats(crate::stats::StatsView {
        fps: 35.0,
        refresh_hz: 70.0,
        cycles_per_ms: 100_000,
        mips: 98.5,
        recompiled: 97.0,
        halted: 12.0,
        cpu_use: 40.0,
        emulated_speed: 1.0,
        render_ms: 0.4,
        blocks: 3456,
        code_bytes: 2 << 20,
        fps_history: vec![30.0, 35.0, 70.0],
        cpu_history: vec![40.0; 120],
        cap: None,
    });
    let has = |frame: &Frame, c: Rgb| {
        frame.rgba.as_chunks::<4>().0.iter().any(|px| px[..3] == [c.0, c.1, c.2])
    };
    for (width, height) in [(640, 400), (640, 350), (320, 200), (1024, 768)] {
        let mut frame = Frame::new(width, height);
        ui.draw(&mut frame);
        assert!(has(&frame, draw::GOOD), "the frames graph and digits at {}x{}", width, height);
        assert!(has(&frame, draw::KEY), "the CPU graph at {}x{}", width, height);
    }

    // The values in big digits, labelled, and the details below them.
    let mut g = Grid::new(76, 23);
    ui.draw_stats(&mut g, 3..19);
    let row = |g: &Grid, r: usize| (0..g.cols).map(|c| g.cell(c, r) as char).collect::<String>();
    assert!(row(&g, 3).contains(" FPS ") && row(&g, 3).contains(" CPU ") && row(&g, 3).contains("70 Hz display"));
    assert!((4..8).any(|r| (0..g.cols).any(|c| g.cell(c, r) == 0xDB)), "block digits");
    if let Ok(dir) = std::env::var("RUST_DOS_UI_SHOTS") {
        for (width, height) in [(640, 400), (640, 350), (320, 200), (1024, 768)] {
            let mut frame = Frame::new(width, height);
            for (i, px) in frame.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                px[..3].copy_from_slice(&[(i % 97) as u8, 40, 90]);
            }
            ui.draw(&mut frame);
            crate::capture::png::save(&frame, std::path::Path::new(&format!("{}/stats_{}x{}.png", dir, width, height))).unwrap();
        }
    }
    assert!(row(&g, 4).contains("avg 45"), "{}", row(&g, 4));
    assert!(row(&g, 17).contains("Cycles") && row(&g, 17).contains("100000/ms") && row(&g, 17).contains("98.5"));
    assert!(row(&g, 18).contains("Render") && row(&g, 18).contains("0.4 ms"));
}

#[test]
fn the_meters_fall_slowly() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    let mut peaks = [0.0; crate::mixer::CHANNELS];
    peaks[Channel::Sb as usize] = 0.5;
    ui.set_mixer_status(false, peaks);
    ui.set_mixer_status(true, [0.0; crate::mixer::CHANNELS]);
    assert!((ui.levels[Channel::Sb as usize] - 0.48).abs() < 1e-6);
    assert!(ui.muted);
    // Loud, clipping and muted meters draw.
    peaks[Channel::Master as usize] = 1.5;
    ui.set_mixer_status(true, peaks);
    ui.show_page(Page::Mixer);
    ui.draw(&mut Frame::new(640, 400));
    ui.set_mixer_status(false, peaks);
    ui.draw(&mut Frame::new(640, 400));
}

#[test]
fn the_video_card_changes_at_the_prompt() {
    use crate::video::adapter::Adapter;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    assert_eq!(Item::Machine.applies(), Applies::AtPrompt);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("Super VGA (VESA)"));
    assert_eq!(listed(&mut ui, &mut host), Adapter::ALL.map(Adapter::describe));
    for adapter in [Adapter::S3, Adapter::Et4000, Adapter::Vga, Adapter::Ega, Adapter::Cga, Adapter::Tandy, Adapter::Pcjr, Adapter::Hercules, Adapter::Svga] {
        pick(&mut ui, &mut host, adapter.describe());
        assert_eq!(host.applied.last().unwrap().machine, adapter);
    }
}

#[test]
fn the_joystick_steps_through_the_types() {
    use crate::joystick::JoystickType;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Joystick).unwrap();
    assert_eq!(Item::Joystick.applies(), Applies::Now);
    keys(&mut ui, &mut host, &[Right, Right, Right, Right, Right]);
    let kinds: Vec<JoystickType> = host.applied.iter().map(|s| s.joystick.kind).collect();
    use JoystickType as J;
    assert_eq!(kinds, [J::FourAxis, J::TwoAxis, J::Mouse, J::None, J::Auto]);
    assert_eq!(listed(&mut ui, &mut host), JoystickType::ALL.map(JoystickType::describe));
    pick(&mut ui, &mut host, JoystickType::FourAxis.describe());
    assert_eq!(host.applied.last().unwrap().joystick.kind, JoystickType::FourAxis);

    // The deadzone slides in fives, is typed, and back to 10 with Delete.
    keys(&mut ui, &mut host, &[Down, Right]);
    assert_eq!(host.applied.last().unwrap().joystick.deadzone, 15);
    keys(&mut ui, &mut host, &[Enter, End, Backspace, Backspace]);
    ui.text("12", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().joystick.deadzone, 12);
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(" 10% ■■················"));
    keys(&mut ui, &mut host, &[Left, Left, Left]);
    assert_eq!(host.applied.last().unwrap().joystick.deadzone, 0);
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().joystick.deadzone, 10);
}

#[test]
fn mouse_sensitivity_is_live_typed_and_resettable() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::MouseSensitivity).unwrap();
    assert_eq!(Item::MouseSensitivity.applies(), Applies::Now);
    assert_eq!(Item::MouseSensitivity.input(), Input::Slider);
    assert!(Item::MouseSensitivity.value(&ui.settings, None).starts_with("1.00x "));
    keys(&mut ui, &mut host, &[UiKey::Right, UiKey::Right, UiKey::Left]);
    assert_eq!(host.applied.last().unwrap().mouse_sensitivity, 1.1);
    keys(&mut ui, &mut host, &[UiKey::Enter, UiKey::End, UiKey::Backspace, UiKey::Backspace, UiKey::Backspace]);
    ui.text("0.1", &mut host);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().mouse_sensitivity, 0.1);
    keys(&mut ui, &mut host, &[UiKey::Left, UiKey::Right]);
    assert_eq!(host.applied.last().unwrap().mouse_sensitivity, 0.2);
    keys(&mut ui, &mut host, &[UiKey::Delete]);
    assert_eq!(host.applied.last().unwrap().mouse_sensitivity, 1.0);
}

#[test]
fn the_3dfx_rows_follow_the_card_the_machine_has() {
    use crate::config::Renderer;
    use crate::video::adapter::Adapter;
    let add_on_only = [Item::VoodooMemory, Item::VoodooGamma];
    let every_card = [Item::Renderer, Item::VoodooTextureSampling];
    let opengl = [
        Item::VoodooScale,
        Item::VoodooMsaa,
        Item::VoodooDither,
        Item::VoodooAnisotropy,
    ];
    let shown = |s: &Settings, items: &[Item]| items.iter().map(|i| i.shown(s)).collect::<Vec<_>>();

    // No 3dfx card: only the switch that adds one.
    let mut s = Settings::default();
    assert!(Item::Voodoo.shown(&s));
    assert_eq!(shown(&s, &add_on_only), [false; 2]);
    assert_eq!(shown(&s, &every_card), [false; 2]);
    assert_eq!(shown(&s, &opengl), [false; 4]);

    // The add-on card: its own rows, and the OpenGL ones with auto (the
    // default) and OpenGL, which draw it with OpenGL where the window
    // has it.
    s.voodoo.enabled = true;
    assert_eq!(shown(&s, &add_on_only), [true; 2]);
    assert_eq!(shown(&s, &every_card), [true; 2]);
    for renderer in [Renderer::Auto, Renderer::OpenGl] {
        s.renderer = renderer;
        assert_eq!(shown(&s, &opengl), [true; 4], "{renderer:?}");
    }
    // Software draws the 3dfx cards on the processor.
    s.renderer = Renderer::Software;
    assert_eq!(shown(&s, &opengl), [false; 4]);

    // A Voodoo3 or Banshee as the display adapter: the renderer and its
    // settings, whether `voodoo` is on or not, and none of the add-on's.
    for machine in [Adapter::Voodoo3, Adapter::Banshee] {
        for enabled in [false, true] {
            let mut s = Settings {
                machine,
                ..Settings::default()
            };
            s.voodoo.enabled = enabled;
            assert!(!Item::Voodoo.shown(&s), "{machine:?}");
            assert_eq!(shown(&s, &add_on_only), [false; 2], "{machine:?}");
            assert!(!Item::VoodooOverlay.shown(&s), "{machine:?}");
            assert_eq!(shown(&s, &every_card), [true; 2], "{machine:?}");
            assert_eq!(shown(&s, &opengl), [true; 4], "{machine:?}");
            s.renderer = Renderer::Software;
            assert_eq!(shown(&s, &opengl), [false; 4], "{machine:?}");
            s.renderer = Renderer::OpenGl;
            assert_eq!(shown(&s, &opengl), [true; 4], "{machine:?}");
            assert_eq!(Item::VoodooScaleShader.shown(&s), s.voodoo.scale > 1);
        }
    }
}

#[test]
fn one_renderer_row_draws_every_3d_card() {
    use crate::config::Renderer;
    use crate::video::adapter::Adapter;
    // A ToadForce has the row too, and none of the 3dfx OpenGL rows.
    let s = Settings {
        machine: Adapter::ToadForce,
        renderer: Renderer::OpenGl,
        ..Settings::default()
    };
    assert!(Item::Renderer.shown(&s));
    assert!(!Item::VoodooScale.shown(&s));
    // Its own size, and the CRT look's lines above 1x, unless the
    // processor draws.
    assert!(Item::ToadForceScale.shown(&s) && !Item::VoodooScaleShader.shown(&s));
    let mut scaled = s.clone();
    scaled.toadforce_scale = 2;
    assert!(Item::VoodooScaleShader.shown(&scaled));
    scaled.renderer = Renderer::Software;
    assert!(!Item::ToadForceScale.shown(&scaled) && !Item::VoodooScaleShader.shown(&scaled));
    assert!(!Item::ToadForceScale.shown(&Settings::default()));
    // A machine without a 3D card it draws has none.
    assert!(!Item::Renderer.shown(&Settings::default()));
    assert_eq!(Item::Renderer.applies(), Applies::Now);

    // The row steps through the values and applies them at once, to both
    // cards.
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    let settings = Settings {
        machine: Adapter::ToadForce,
        ..Settings::default()
    };
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Renderer).unwrap();
    assert_eq!(Item::Renderer.value(&ui.settings, None), "Auto");
    keys(&mut ui, &mut host, &[UiKey::Right]);
    let applied = host.applied.last().unwrap();
    assert_eq!(applied.renderer, Renderer::OpenGl);
    assert_eq!(applied.voodoo_renderer(), crate::voodoo::Renderer::OpenGl);
    assert_eq!(applied.toadforce_renderer(), crate::toadforce::Renderer::OpenGl);
    assert_eq!(Item::Renderer.value(&ui.settings, None), "OpenGL");
    keys(&mut ui, &mut host, &[UiKey::Right]);
    assert_eq!(host.applied.last().unwrap().renderer, Renderer::Software);
    assert_eq!(Item::Renderer.value(&ui.settings, None), "Software");
}

/// The ToadForce's size shows the row of the CRT look's lines from 2x
/// up. Were that row above it, the rows would move down under the cursor
/// and the pointer, and a second Right or click would turn on a PowerVR
/// card in place of 3x.
#[test]
fn the_toadforces_size_steps_on_with_the_cursor_where_it_is() {
    use crate::video::adapter::Adapter;
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    let settings = Settings {
        machine: Adapter::ToadForce,
        ..Settings::default()
    };
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    ui.show_page(Page::Emulator);
    let at = |ui: &ConfigUi, item| ui.items().iter().position(|&i| i == item);
    let row = at(&ui, Item::ToadForceScale).unwrap();
    assert_eq!(at(&ui, Item::VoodooScaleShader), None);
    ui.row = row;
    keys(&mut ui, &mut host, &[UiKey::Right]);
    assert_eq!(host.applied.last().unwrap().toadforce_scale, 2);
    assert_eq!(at(&ui, Item::VoodooScaleShader), Some(row + 1));
    keys(&mut ui, &mut host, &[UiKey::Right]);
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.toadforce_scale, applied.powervr), (3, None));
}

#[test]
fn a_voodoo3_or_banshee_picked_turns_the_add_on_card_off() {
    use crate::video::adapter::Adapter;
    for machine in [Adapter::Voodoo3, Adapter::Banshee] {
        let mut host = FakeHost::new();
        let mut ui = ConfigUi::new();
        let mut settings = Settings::default();
        settings.voodoo.enabled = true;
        ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
        ui.show_page(Page::Emulator);
        ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
        pick(&mut ui, &mut host, machine.describe());
        let applied = host.applied.last().unwrap();
        assert_eq!((applied.machine, applied.voodoo.enabled), (machine, false));
        assert!(!ui.items().contains(&Item::Voodoo));
        // Another card brings the switch back, off, for the player to
        // turn on again.
        ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
        pick(&mut ui, &mut host, Adapter::Svga.describe());
        let applied = host.applied.last().unwrap();
        assert_eq!((applied.machine, applied.voodoo.enabled), (Adapter::Svga, false));
        assert!(ui.items().contains(&Item::Voodoo));
    }
}

#[test]
fn a_voodoo3_with_voodoo_on_in_the_file_is_the_card_the_list_opens_on() {
    use crate::video::adapter::Adapter;
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    let mut settings = Settings {
        machine: Adapter::Voodoo3,
        ..Settings::default()
    };
    settings.voodoo.enabled = true;
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    keys(&mut ui, &mut host, &[UiKey::Enter]);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!(popup.choices[popup.selected], settings);
    keys(&mut ui, &mut host, &[UiKey::Esc, UiKey::Right]);
    let applied = host.applied.last().unwrap();
    assert_eq!((applied.machine, applied.voodoo.enabled), (Adapter::Banshee, false));
}

#[test]
fn portable_mode_switch_preserves_layout_and_leaves_this_session_alone() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    let dir = std::env::temp_dir().join(format!("rust-dos-portable-ui-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let marker = dir.join("portable.ini");
    let disabled = dir.join("portable.ini.disabled");
    ui.portable_marker = Some(marker.clone());
    ui.portable_default = false;
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|i| *i == Item::PortableMode).unwrap();
    use UiKey::{Down, Enter, Esc, Up};
    keys(&mut ui, &mut host, &[Enter, Down, Esc]);
    assert!(!marker.exists());
    keys(&mut ui, &mut host, &[Enter, Down, Enter]);
    assert!(ui.portable_default);
    let text = std::fs::read_to_string(&marker).unwrap();
    assert!(text.contains("data_dir=portable-data"));
    let layout = "[portable]\ndata_dir=../data\n";
    std::fs::write(&marker, layout).unwrap();
    std::fs::write(&disabled, "conflict").unwrap();
    keys(&mut ui, &mut host, &[Enter, Up, Enter]);
    assert!(status(&ui).1);
    assert!(ui.portable_default);
    assert_eq!(std::fs::read_to_string(&disabled).unwrap(), "conflict");
    std::fs::remove_file(&disabled).unwrap();
    keys(&mut ui, &mut host, &[Enter, Up, Enter]);
    assert!(!ui.portable_default);
    assert!(!marker.exists());
    keys(&mut ui, &mut host, &[Enter, Down, Enter]);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), layout);
    std::fs::remove_file(&marker).unwrap();
    std::fs::write(dir.join("rust-dos.conf"), "existing").unwrap();
    crate::hostdirs::set_portable_default(&marker, true).unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "");
    assert!(host.applied.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn version_check_never_leaves_the_window_and_the_switch_toggles_on_and_off() {
    use crate::version_check::Setting;
    let item = Item::VersionCheck;
    let mut s = Settings { version_check: Setting::On, ..Settings::default() };
    assert!(item.shown(&s));
    item.step(&mut s, 1, &[], Frontend::DESKTOP);
    assert_eq!(s.version_check, Setting::Off);
    item.step(&mut s, 1, &[], Frontend::DESKTOP);
    assert_eq!(s.version_check, Setting::On);
    s.version_check = Setting::Never;
    assert!(!item.shown(&s));
    let host = FakeHost::new();
    let mut ui = ConfigUi::new();
    ui.open(&Settings::default(), None, &host);
    ui.page = Page::Emulator;
    assert!(ui.items().contains(&item));
    ui.open(&s, None, &host);
    ui.page = Page::Emulator;
    assert!(!ui.items().contains(&item));
}

/// A `game_fixes` list, or `none`, shows as what it allows, and on or off
/// replaces it, so the window can go back to every fix.
#[test]
fn a_game_fixes_list_shows_and_on_or_off_replaces_it() {
    let item = Item::GameFixes;
    let listed = vec!["nfl-football-win31-ticks".to_string()];
    for (only, shown) in [(listed, "only listed"), (Vec::new(), "none")] {
        let list = Settings {
            game_fixes_only: Some(only),
            ..Settings::default()
        };
        assert_eq!(item.value(&list, None), shown);
        let mut s = list.clone();
        item.step(&mut s, 1, &[], Frontend::DESKTOP);
        assert_eq!((s.game_fixes, s.game_fixes_only.clone()), (false, None));
        item.step(&mut s, 1, &[], Frontend::DESKTOP);
        assert_eq!((s.game_fixes, s.game_fixes_only.clone()), (true, None));
        assert_eq!(item.value(&s, None), "on");
        let mut s = list.clone();
        item.step(&mut s, -1, &[], Frontend::DESKTOP);
        assert_eq!((s.game_fixes, s.game_fixes_only.clone()), (true, None));
    }
}

/// Fetched settings that don't name the display adapter: in a game's profile
/// it gets a line with `default`, over a Tandy in the configuration, and
/// without a game the player's own stays, which the window says.
#[test]
fn fetched_settings_put_the_default_machine_into_a_games_profile() {
    use crate::almanac::{Candidate, Ratings, Recommendation, Setting, Source};
    use crate::video::adapter::Adapter;
    let candidate = Candidate {
        slug: "keen-4".into(),
        name: "Keen 4".into(),
        version: None,
        hash_match: true,
        ratings: Ratings::default(),
        recommendation: Some(Recommendation {
            source: Source::Consensus { reports: 2 },
            rating: Ratings::default(),
            settings: vec![Setting {
                section: "emulator".into(),
                key: "cycles".into(),
                value: "3000".into(),
            }],
            notes: Vec::new(),
            launch: None,
            gamepad: None,
            speed_range: None,
            touch: Default::default(),
        }),
    };
    let needs_nothing = Candidate {
        recommendation: candidate.recommendation.clone().map(|r| Recommendation {
            settings: Vec::new(),
            ..r
        }),
        ..candidate.clone()
    };
    let fetched = |candidate: &Candidate, layer: Option<(Settings, crate::games::ProfileLayer)>| {
        let mut host = FakeHost::new();
        let mut ui = opened(&host);
        ui.settings = match layer {
            Some((settings, layer)) => {
                ui.profile_layer = Some(layer);
                settings
            }
            None => Settings { machine: Adapter::Tandy, ..Settings::default() },
        };
        ui.apply_almanac(candidate, &mut host);
        assert_eq!(ui.memory_mb, ui.settings.memory_mb());
        let said = ui.status.as_ref().map(|s| s.text.clone()).unwrap_or_default();
        (ui.settings.machine, host.to_name, said)
    };
    let base = "[emulator]\nmachine=tandy\nmemsize=8\n";
    let keys = |names: &[&'static str]| -> Vec<crate::config::SettingKey> {
        names.iter().map(|&name| ("emulator", name)).collect()
    };
    let (machine, named, _) = fetched(&candidate, Some(layer(base, "[emulator]\nems=false\n")));
    assert_eq!((machine, named), (Adapter::default(), keys(&["machine", "cpu", "memsize"])));
    // Also where the game needs nothing else, which the window says.
    let playing = Some(layer(base, "[emulator]\nems=false\n"));
    let (machine, _, said) = fetched(&needs_nothing, playing);
    assert_eq!(machine, Adapter::default());
    assert!(said.contains("the default machine for Keen 4"), "{said}");
    // The profile's own stays.
    let (machine, named, _) = fetched(&candidate, Some(layer(base, "[emulator]\nmachine=cga\n")));
    assert_eq!((machine, named), (Adapter::Cga, keys(&["cpu", "memsize"])));
    // Nobody has reported on it, so its machine isn't known.
    let unreported = Candidate {
        recommendation: candidate.recommendation.clone().map(|r| Recommendation {
            source: Source::None,
            ..r
        }),
        ..candidate.clone()
    };
    let playing = Some(layer(base, "[emulator]\nems=false\n"));
    let (machine, named, _) = fetched(&unreported, playing);
    assert_eq!((machine, named.len()), (Adapter::Tandy, 0));
    for candidate in [&candidate, &needs_nothing] {
        let (machine, named, said) = fetched(candidate, None);
        assert_eq!((machine, named.len()), (Adapter::Tandy, 0));
        assert!(said.contains("your own machine=tandy stays"), "{said}");
    }
}

#[test]
fn mouse_sensitivity_steps_through_tenths_from_one_tenth_to_ten() {
    let item = Item::MouseSensitivity;
    let mut s = Settings::default();
    item.set_text(&mut s, "0.1").unwrap();
    item.step(&mut s, -1, &[], Frontend::DESKTOP);
    assert_eq!(s.mouse_sensitivity, 0.1);
    for tenth in 2..=100 {
        item.step(&mut s, 1, &[], Frontend::DESKTOP);
        assert_eq!(s.mouse_sensitivity, tenth as f64 / 10.0);
    }
    item.step(&mut s, 1, &[], Frontend::DESKTOP);
    assert_eq!(s.mouse_sensitivity, 10.0);
    for tenth in (1..100).rev() {
        item.step(&mut s, -1, &[], Frontend::DESKTOP);
        assert_eq!(s.mouse_sensitivity, tenth as f64 / 10.0);
    }
    item.step(&mut s, -1, &[], Frontend::DESKTOP);
    assert_eq!(s.mouse_sensitivity, 0.1);
    item.set_text(&mut s, "0.199").unwrap();
    item.step(&mut s, 1, &[], Frontend::DESKTOP);
    assert_eq!(s.mouse_sensitivity, 0.2);
    for value in ["0", "0.099", "10.1", "NaN", "inf", "invalid"] {
        assert!(item.set_text(&mut s, value).is_err());
        assert_eq!(s.mouse_sensitivity, 0.2);
    }
    assert_eq!(item.at_default(&s, &[]).mouse_sensitivity, 1.0);
}

#[test]
fn expanded_memory_changes_at_the_prompt() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Ems).unwrap();
    assert_eq!(Item::Ems.applies(), Applies::AtPrompt);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("on"));
    pick(&mut ui, &mut host, "off");
    assert!(!host.applied.last().unwrap().ems);
    ui.key(UiKey::Down, &mut host);
    pick(&mut ui, &mut host, "off");
    assert_eq!(ui.item(), Some(Item::Umb));
    assert_eq!(Item::Umb.applies(), Applies::AtPrompt);
    assert!(!host.applied.last().unwrap().umb);
}

#[test]
fn the_built_in_windows_comes_after_the_memory_and_changes_at_the_prompt() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    ui.key(UiKey::Down, &mut host);
    assert_eq!(ui.item(), Some(Item::Win32));
    assert_eq!(Item::Win32.label(), "Built-in Windows");
    // It takes away the system directory's DLLs a running Windows
    // program may load (`win32::dll_files::sync`).
    assert_eq!(Item::Win32.applies(), Applies::AtPrompt);
    let auto = "auto (for Windows programs)";
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some(auto));
    assert_eq!(listed(&mut ui, &mut host), [auto, "on", "off"]);
    use crate::config::Win32Mode;
    pick(&mut ui, &mut host, "on");
    assert_eq!(host.applied.last().unwrap().win32, Win32Mode::On);
    pick(&mut ui, &mut host, "off");
    assert_eq!(host.applied.last().unwrap().win32, Win32Mode::Off);
    pick(&mut ui, &mut host, auto);
    assert_eq!(host.applied.last().unwrap().win32, Win32Mode::Auto);
}

/// The built-in Windows' desktop depth (`windows_color_depth`) follows it
/// on the Emulator page while it can run programs (on, or on demand), and
/// changes at the prompt.
#[test]
fn the_windows_color_depth_follows_the_built_in_windows() {
    use crate::config::DesktopDepth;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Emulator);
    assert!(
        ui.items().contains(&Item::Win32Depth),
        "shown with the built-in Windows on demand"
    );
    ui.row = ui.items().iter().position(|&i| i == Item::Win32).unwrap();
    pick(&mut ui, &mut host, "off");
    assert!(
        !ui.items().contains(&Item::Win32Depth),
        "hidden with the built-in Windows off"
    );
    pick(&mut ui, &mut host, "on");
    ui.row = ui.items().iter().position(|&i| i == Item::Win32Depth).unwrap();
    assert_eq!(ui.item(), Some(Item::Win32Depth));
    assert_eq!(Item::Win32Depth.label(), "Windows color depth");
    assert_eq!(Item::Win32Depth.applies(), Applies::AtPrompt);
    assert_eq!(
        listed(&mut ui, &mut host),
        [
            "auto (the display card's)",
            "8-bit, 256 colors",
            "16-bit High Color",
            "32-bit True Color"
        ]
    );
    pick(&mut ui, &mut host, "8-bit, 256 colors");
    assert_eq!(
        host.applied.last().unwrap().win32_depth,
        DesktopDepth::Palette
    );
    pick(&mut ui, &mut host, "auto (the display card's)");
    assert_eq!(
        host.applied.last().unwrap().win32_depth,
        DesktopDepth::Adapter
    );
    // Display Properties' pick is the setting the window shows. A list
    // open then has the settings from before, and closes, so that
    // nothing picked from it takes the depth back.
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.popup.is_some());
    ui.sync_win32_depth(DesktopDepth::HighColor);
    assert_eq!(ui.settings.win32_depth, DesktopDepth::HighColor);
    assert!(ui.popup.is_none(), "the list from before closes");
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, 3, "16-bit selected");
    ui.key(UiKey::Esc, &mut host);
    pick(&mut ui, &mut host, "auto (the display card's)");
    assert_eq!(
        host.applied.last().unwrap().win32_depth,
        DesktopDepth::Adapter
    );
    ui.row = ui.items().iter().position(|&i| i == Item::Win32).unwrap();
    pick(&mut ui, &mut host, "off");
    assert!(!ui.items().contains(&Item::Win32Depth));
}

/// The built-in Windows' version and desktop size are rows on the
/// Emulator page while it can run programs, and change at the prompt.
/// The desktop size, unset, is the default 800x600 and shows as auto.
#[test]
fn the_windows_version_and_desktop_size_are_rows() {
    use crate::config::{DesktopSize, WindowsVersion};
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    let at = |ui: &ConfigUi, item| ui.items().iter().position(|&i| i == item);
    let win32 = at(&ui, Item::Win32).unwrap();
    assert_eq!(at(&ui, Item::Win32Version), Some(win32 + 1), "after the built-in Windows");
    assert_eq!(at(&ui, Item::Win32Locale), Some(win32 + 2));
    assert_eq!(at(&ui, Item::Win32Desktop), Some(win32 + 3));
    assert!(Item::Win32Depth.rare(), "the depth is under More settings");
    for (item, label) in [
        (Item::Win32Version, "Windows version"),
        (Item::Win32Desktop, "Windows resolution"),
    ] {
        assert_eq!(item.label(), label);
        assert_eq!(item.applies(), Applies::AtPrompt);
    }

    // Under the default Windows 95 the desktop is 800x600 too.
    assert_eq!(ui.settings.win32_version, WindowsVersion::Win95);
    ui.row = at(&ui, Item::Win32Desktop).unwrap();
    assert_eq!(Item::Win32Desktop.value(&ui.settings, None), "auto (800x600)");
    assert_eq!(
        listed(&mut ui, &mut host),
        ["auto (800x600)", "640x480", "800x600", "1024x768"]
    );
    pick(&mut ui, &mut host, "640x480");
    let applied = host.applied.last().unwrap();
    assert_eq!(applied.win32_desktop, Some(DesktopSize::Vga));
    assert_eq!(applied.win32_desktop(), DesktopSize::Vga);
    // The list selects the size the row shows.
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, 1);
    ui.key(UiKey::Esc, &mut host);
    // auto leaves the setting unset again: the version's size.
    pick(&mut ui, &mut host, "auto (800x600)");
    let applied = host.applied.last().unwrap();
    assert_eq!(applied.win32_desktop, None);
    assert_eq!(applied.win32_desktop(), DesktopSize::Svga);

    ui.row = at(&ui, Item::Win32Version).unwrap();
    assert_eq!(Item::Win32Version.value(&ui.settings, None), "95");
    assert_eq!(listed(&mut ui, &mut host), ["95", "98", "98 SE"]);
    pick(&mut ui, &mut host, "98 SE");
    assert_eq!(host.applied.last().unwrap().win32_version, WindowsVersion::Win98Se);
    assert_eq!(Item::Win32Version.value(&ui.settings, None), "98 SE");

    ui.row = at(&ui, Item::Win32).unwrap();
    pick(&mut ui, &mut host, "off");
    assert_eq!(at(&ui, Item::Win32Version), None, "hidden with the built-in Windows off");
    assert_eq!(at(&ui, Item::Win32Desktop), None);
}

/// The built-in Windows' language is a row after its version, listing
/// every locale it has by name and language, and the pick is the
/// `windows_locale` the host applies and F2 saves. While a game plays, a
/// profile's own `windows_locale` marks the row as the game's.
#[test]
fn the_windows_language_is_a_row() {
    use crate::config::Win32Locale;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    let at = |ui: &ConfigUi, item| ui.items().iter().position(|&i| i == item);
    let version = at(&ui, Item::Win32Version).unwrap();
    assert_eq!(at(&ui, Item::Win32Locale), Some(version + 1));
    assert_eq!(Item::Win32Locale.label(), "Windows language");
    assert_eq!(Item::Win32Locale.applies(), Applies::AtPrompt);
    assert_eq!(Item::Win32Locale.help(), "windows-locale");
    assert!(super::help::topic("windows-locale").is_some(), "F1 finds its topic");

    ui.row = at(&ui, Item::Win32Locale).unwrap();
    assert_eq!(
        Item::Win32Locale.value(&ui.settings, None),
        "en-US English (United States)"
    );
    let values = listed(&mut ui, &mut host);
    // The 35 locales of the setting, the Western, Central European,
    // Cyrillic, Greek, Turkish, Baltic and East Asian ones.
    assert_eq!(values.len(), 35, "{values:?}");
    for value in [
        "en-US English (United States)",
        "ru-RU Russian",
        "pl-PL Polish",
        "el-GR Greek",
        "tr-TR Turkish",
        "lt-LT Lithuanian",
        "de-DE German (Standard)",
        "ja-JP Japanese",
        "zh-TW Chinese (Taiwan)",
    ] {
        assert!(values.iter().any(|v| v == value), "{value} isn't in {values:?}");
    }
    pick(&mut ui, &mut host, "ru-RU Russian");
    assert_eq!(host.applied.last().unwrap().win32_locale, Win32Locale::RuRu);
    // The list selects the locale the row shows.
    ui.key(UiKey::Enter, &mut host);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!(popup.item.value(&popup.choices[popup.selected], None), "ru-RU Russian");
    ui.key(UiKey::Esc, &mut host);
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.saved.last().unwrap().win32_locale, Win32Locale::RuRu);
    let saved = crate::config::update_text(
        "",
        &Settings::default(),
        host.saved.last().unwrap(),
        &[],
        None,
    );
    assert!(saved.contains("windows_locale=ru-RU\n"), "{saved}");

    ui.row = at(&ui, Item::Win32).unwrap();
    pick(&mut ui, &mut host, "off");
    assert_eq!(at(&ui, Item::Win32Locale), None, "hidden with the built-in Windows off");

    let mut host = FakeHost::new();
    let ui = playing(&mut host, "", "[emulator]\nbuiltin_windows=true\nwindows_locale=ja-JP\n");
    assert_eq!(ui.settings.win32_locale, Win32Locale::JaJp);
    assert_eq!(Item::Win32Locale.value(&ui.settings, None), "ja-JP Japanese");
    let origins = ui.origins(&[Item::Win32Locale, Item::Win32Version]);
    assert_eq!(origins, [super::origin::Origin::Game, super::origin::Origin::Main]);
}

/// An S3 ViRGE's True Color desktop is 24 bits a pixel, and the window
/// lists that one, as Display Properties does; 32 shows as the 24 the
/// card has.
#[test]
fn the_windows_color_depth_lists_the_card_s_true_color() {
    use crate::config::DesktopDepth;
    use crate::video::adapter::Adapter;
    let mut host = FakeHost::new();
    let settings = Settings {
        win32: crate::config::Win32Mode::On,
        machine: Adapter::S3Virge,
        win32_depth: DesktopDepth::TrueColor32,
        ..Settings::default()
    };
    let mut ui = ConfigUi::new();
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Emulator);
    ui.row = ui
        .items()
        .iter()
        .position(|&i| i == Item::Win32Depth)
        .unwrap();
    assert_eq!(
        Item::Win32Depth.value(&ui.settings, None),
        "24-bit True Color"
    );
    assert_eq!(
        listed(&mut ui, &mut host),
        [
            "auto (the display card's)",
            "8-bit, 256 colors",
            "16-bit High Color",
            "24-bit True Color"
        ]
    );
    // The list selects the True Color the row shows.
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, 4);
    ui.key(UiKey::Esc, &mut host);
}

/// The list opened on the default, and Enter there dropped the choice.
#[test]
fn the_windows_color_depth_lists_a_chosen_auto_as_chosen() {
    const DEPTH: [crate::config::SettingKey; 1] = [("emulator", "windows_color_depth")];
    let mut host = FakeHost::new();
    let win32 = crate::config::Win32Mode::On;
    let mut settings = Settings { win32, ..Settings::default() };
    settings.choose(&DEPTH);
    let mut ui = ConfigUi::new();
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Win32Depth).unwrap();
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, 1);
    ui.key(UiKey::Enter, &mut host);
    assert!(!ui.settings.follows_default(&DEPTH));
}

/// A 24 from the configuration file on a card whose True Color is 32
/// shows as that, the list and the steps go from there, and picking
/// it writes the card's 32.
#[test]
fn the_windows_color_depth_steps_from_the_other_true_color() {
    use crate::config::DesktopDepth;
    let mut host = FakeHost::new();
    let settings = Settings {
        win32: crate::config::Win32Mode::On,
        win32_depth: DesktopDepth::TrueColor24,
        ..Settings::default()
    };
    let mut ui = ConfigUi::new();
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Emulator);
    ui.row = ui
        .items()
        .iter()
        .position(|&i| i == Item::Win32Depth)
        .unwrap();
    assert_eq!(
        Item::Win32Depth.value(&ui.settings, None),
        "32-bit True Color"
    );
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().unwrap().selected, 4);
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.popup.is_none());
    assert_eq!(ui.settings.win32_depth, DesktopDepth::TrueColor32);
    ui.settings.win32_depth = DesktopDepth::TrueColor24;
    keys(&mut ui, &mut host, &[UiKey::Left]);
    assert_eq!(ui.settings.win32_depth, DesktopDepth::HighColor);
    keys(&mut ui, &mut host, &[UiKey::Right]);
    assert_eq!(ui.settings.win32_depth, DesktopDepth::TrueColor32);
    keys(&mut ui, &mut host, &[UiKey::Right]);
    assert_eq!(ui.settings.win32_depth, DesktopDepth::Adapter);
}

#[test]
fn the_parallel_port_dac_changes_at_the_prompt() {
    use crate::lpt_dac::LptDacType;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Sound);
    ui.row = ui.items().iter().position(|&i| i == Item::LptDac).unwrap();
    assert_eq!(Item::LptDac.applies(), Applies::AtPrompt);
    pick(&mut ui, &mut host, "Covox Speech Thing");
    assert_eq!(host.applied.last().unwrap().sound.lpt_dac, LptDacType::Covox);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("Covox Speech Thing"));
    ui.show_page(Page::Mixer);
    assert!(ui.items().contains(&Item::Volume(Channel::LptDac)));
}

#[test]
fn the_capture_folder_is_typed() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::CaptureDir).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("capture"));
    keys(&mut ui, &mut host, &[Enter, End]);
    for _ in 0..7 {
        ui.key(Backspace, &mut host);
    }
    ui.text("shots", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().capture_dir, PathBuf::from("shots"));
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(host.applied.last().unwrap().capture_dir, PathBuf::from("capture"));
}

#[test]
fn the_mixer_page_sets_the_sound_buffer() {
    use crate::audio::AudioBuffer;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Mixer);
    ui.row = ui.items().iter().position(|&i| i == Item::AudioBlocksize).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("512 frames (11.6 ms, default)"));
    pick(&mut ui, &mut host, "256 frames (5.8 ms)");
    assert_eq!(host.applied.last().unwrap().audio_buffer, AudioBuffer { blocksize: 256, prebuffer: 20 });
    ui.key(UiKey::Down, &mut host);
    assert_eq!(ui.item(), Some(Item::AudioPrebuffer));
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("20 ms"));
    pick(&mut ui, &mut host, "10 ms");
    assert_eq!(host.applied.last().unwrap().audio_buffer, AudioBuffer { blocksize: 256, prebuffer: 10 });
    assert_eq!(Item::AudioBlocksize.applies(), Applies::Now);
    keys(&mut ui, &mut host, &[UiKey::Save]);
    assert_eq!(host.saved.last().unwrap().audio_buffer, AudioBuffer { blocksize: 256, prebuffer: 10 });

    // The libretro frontend and the browser buffer the sound themselves.
    let mut ui = ConfigUi::for_frontend(Frontend { window: false, host_files: true, osk: true });
    ui.open(&Settings::default(), Some("rust-dos.conf".into()), &host);
    ui.show_page(Page::Mixer);
    assert!(!ui.items().contains(&Item::AudioBlocksize) && !ui.items().contains(&Item::AudioPrebuffer));
}

/// The libretro core's first port plays as `pad` says, which its window hid.
/// It has a core option for the right stick, and the browser plays gamepads
/// as joysticks.
#[test]
fn the_gamepad_s_row_is_where_pad_counts() {
    let host = FakeHost::new();
    let core = Frontend { window: false, host_files: true, osk: true };
    let browser = Frontend { window: false, host_files: false, osk: false };
    for (frontend, rows) in
        [(Frontend::DESKTOP, [true, true]), (core, [true, false]), (browser, [false, false])]
    {
        let mut ui = ConfigUi::for_frontend(frontend);
        ui.open(&Settings::default(), Some("rust-dos.conf".into()), &host);
        ui.show_page(Page::Emulator);
        let shown = [Item::PadMode, Item::PadMouse].map(|item| ui.items().contains(&item));
        assert_eq!(shown, rows, "{frontend:?}");
    }
}

#[test]
fn a_browser_gets_what_it_has() {
    let browser = Frontend { window: false, host_files: false, osk: false };
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::for_frontend(browser);
    ui.open(&Settings::default(), Some("rust-dos.conf".into()), &host);
    use UiKey::*;

    // No window to scale or make fullscreen, no SoundFont to pick. The
    // overlays' size is the browser's to set too.
    ui.show_page(Page::Display);
    assert_eq!(
        ui.items(),
        [
            Item::Aspect,
            Item::UiScale,
            Item::FpsCap,
            Item::Filter,
            Item::Upscaler,
            Item::Shader,
            Item::Monochrome,
            Item::Composite,
            Item::CompositeEra
        ]
    );
    pick(&mut ui, &mut host, "16:9");
    assert_eq!(host.applied.last().unwrap().aspect, crate::config::AspectRatio::SixteenNine);
    ui.show_page(Page::Sound);
    assert!(!ui.items().contains(&Item::SoundFont));
    ui.row = ui.items().iter().position(|&i| i == Item::Midi).unwrap();
    assert_eq!(listed(&mut ui, &mut host), ["auto", "Ultrasound patches", "none"]);
    pick(&mut ui, &mut host, "none");
    assert_eq!(host.applied.last().unwrap().sound.midisynth, MidiSynth::None);
    // The page records the canvas, into files of its own.
    ui.show_page(Page::Emulator);
    assert!(![Item::CaptureDir, Item::RecordUi, Item::RecordShader].iter().any(|i| ui.items().contains(i)));
    // Its page maps no gamepad, and has no profile files to map one in.
    assert!(!ui.items().contains(&Item::PadButtons));

    // Drives come from images the frontend picks, not a dialog of host paths.
    ui.show_page(Page::Drives);
    ui.drives.insert(1, drive_info(&MountSpec { drive: 0, path: "A.IMG".into(), opts: MountOptions::default() }));
    keys(&mut ui, &mut host, &[Insert, Down, Enter, End, Enter]);
    assert!(ui.dialog.is_none());
    assert_eq!(host.images, [None, Some(0), None]);
    // The frontend can refuse, and says why.
    keys(&mut ui, &mut host, &[Home, Enter]);
    assert_eq!(status(&ui), ("C: stays", true));
    keys(&mut ui, &mut host, &[Down, Delete]);
    assert_eq!(host.unmounts, [0]);

    let mut frame = Frame::new(640, 400);
    for page in PAGES {
        ui.show_page(page);
        ui.draw(&mut frame);
    }
}

#[test]
fn captures_show_the_window_overlay_and_shader_when_asked() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::RecordUi).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("off (the picture alone)"));
    pick(&mut ui, &mut host, "on (window and overlay)");
    assert!(host.applied.last().unwrap().record_ui);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("on (window and overlay)"));
    assert_eq!(Item::RecordUi.applies(), Applies::Now);

    ui.row = ui.items().iter().position(|&i| i == Item::RecordShader).unwrap();
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("off (the plain picture)"));
    pick(&mut ui, &mut host, "on (as the window shows it)");
    assert!(host.applied.last().unwrap().record_shader);
    assert_eq!(ui.item().map(|i| i.value(&ui.settings, None)).as_deref(), Some("on (as the window shows it)"));
    assert_eq!(Item::RecordShader.applies(), Applies::Now);
}

#[test]
fn the_drives_page_makes_and_mounts_new_disk_images() {
    let dir = crate::test_dir::path("ui-makeimg");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    // The home folder is the one above, wherever the user's is.
    ui.home = dir.parent().map(Path::to_path_buf);
    ui.show_page(Page::Drives);
    use UiKey::*;
    // The last row, after "+ Mount a drive...".
    assert_eq!(ui.row_count(), 4);
    keys(&mut ui, &mut host, &[End, Enter]);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    assert!(ui.image_dialog.is_some());
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::ImageField(ImageField::Create))), "its buttons can be clicked");

    // A 720 KB floppy, labelled, on A:.
    let path = dir.join("disk1.img");
    let dialog = ui.image_dialog.as_mut().unwrap();
    dialog.path = TextField::new(&path.display().to_string());
    dialog.focus = ImageField::Kind;
    keys(&mut ui, &mut host, &[Left, Left, Tab]);
    ui.text("Saves", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(ui.image_dialog.is_none(), "{:?}", status(&ui));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 737_280);
    let (spec, replace) = host.mounts.last().unwrap();
    assert_eq!((spec.drive, spec.opts.kind, spec.path.as_path(), *replace), (0, DriveKind::Floppy, path.as_path(), false));
    assert!(status(&ui).0.ends_with("disk1.img has been made and mounted as A:"), "{:?}", status(&ui));
    assert_eq!(ui.drives[ui.row].drive, 0, "the new drive is selected");

    // Not over a file; a FAT32 disk mounts.
    keys(&mut ui, &mut host, &[End, Enter]);
    let dialog = ui.image_dialog.as_mut().unwrap();
    dialog.path = TextField::new(&path.display().to_string());
    keys(&mut ui, &mut host, &[Enter]);
    assert_eq!(
        status(&ui),
        (
            "~/ui-makeimg/disk1.img already exists: pick another name",
            true
        )
    );
    let dialog = ui.image_dialog.as_mut().unwrap();
    dialog.path = TextField::new(&dir.join("big.img").display().to_string());
    dialog.kind = crate::makeimg::PRESETS.len();
    dialog.size = TextField::new("3000");
    dialog.mount = Some(3);
    ui.draw(&mut frame);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(status(&ui).0.ends_with("big.img has been made and mounted as D:"), "{:?}", status(&ui));
    assert_eq!(host.mounts.last().map(|(spec, _)| (spec.drive, spec.opts.kind)), Some((3, DriveKind::HardDisk)));
    assert!(ui.image_dialog.is_none());

    // A dynamic VHD, named for its format, which grows as it is written.
    keys(&mut ui, &mut host, &[End, Enter]);
    let dialog = ui.image_dialog.as_mut().unwrap();
    dialog.path = TextField::new(&dir.join("hdd.img").display().to_string());
    dialog.kind = crate::makeimg::PRESETS.len();
    dialog.focus = ImageField::Format;
    keys(&mut ui, &mut host, &[Right]);
    let dialog = ui.image_dialog.as_mut().unwrap();
    let vhd = dir.join("hdd.vhd");
    assert_eq!(
        (dialog.format_name(), dialog.path.text()),
        ("Dynamic VHD (.vhd, grows)", "~/ui-makeimg/hdd.vhd".into())
    );
    dialog.mount = Some(4);
    ui.draw(&mut frame);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(status(&ui).0.ends_with("hdd.vhd has been made and mounted as E:"), "{:?}", status(&ui));
    assert!(crate::vhd::is_vhd(&crate::hostfs::File::open(&vhd).unwrap()));
    assert!(std::fs::metadata(&vhd).unwrap().len() < 8 << 20);

    // The browser doesn't offer it: it has no host files.
    let mut browser =
        ConfigUi::for_frontend(Frontend { window: false, host_files: false, osk: false });
    browser.open(&Settings::default(), None, &host);
    browser.show_page(Page::Drives);
    assert_eq!(browser.row_count(), browser.drives.len() + 1);
}

#[test]
fn long_text_is_shortened_in_the_middle() {
    assert_eq!(fit("/home/user/dos/games", 30), "/home/user/dos/games");
    assert_eq!(fit("/home/user/dos/games/doom.cue", 14), "/ho...doom.cue");
    assert_eq!(fit("abcdef", 2), "ab");
}

#[test]
fn the_games_page_launches_makes_and_deletes_games() {
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "stunts".into(), name: "Stunts".into(), command: "STUNTS".into() });
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Games);
    assert_eq!(ui.row_count(), 3, "the game, a new one and an imported one");
    ui.draw(&mut Frame::new(640, 400));

    // The last row imports a game set up for DOSBox, picked from the host's
    // files.
    keys(&mut ui, &mut host, &[End, Enter]);
    let (browser, _) = ui.browser.as_ref().expect("the file picker is open");
    assert_eq!(browser.title, "Pick a game's package, a GOG game's folder or a DOSBox .conf");
    assert!(browser.pick_dirs);
    keys(&mut ui, &mut host, &[Esc, Home]);

    // Ins: a new game, in the prompt's directory; its command is needed.
    keys(&mut ui, &mut host, &[Insert]);
    assert_eq!(ui.game_dialog.as_ref().unwrap().directory.text(), "C:\\GAMES");
    ui.text("Commander Keen", &mut host);
    keys(&mut ui, &mut host, &[Tab, End, Backspace, Backspace, Backspace, Backspace, Backspace]);
    ui.text("KEEN", &mut host);
    // The year, publisher and notes for the almanac.
    keys(&mut ui, &mut host, &[Tab, Tab]);
    ui.text("1991", &mut host);
    keys(&mut ui, &mut host, &[Tab]);
    ui.text("Apogee", &mut host);
    keys(&mut ui, &mut host, &[Tab]);
    ui.text("Needs EMS", &mut host);
    keys(&mut ui, &mut host, &[Tab, Enter]);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert!(ui.game_dialog.is_some());
    ui.draw(&mut Frame::new(640, 400));
    keys(&mut ui, &mut host, &[BackTab, BackTab, BackTab, BackTab]);
    ui.text("KEEN4E", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(ui.game_dialog.is_none(), "{:?}", status(&ui));
    let created = NewGame {
        name: "Commander Keen".into(),
        directory: "C:\\KEEN".into(),
        command: "KEEN4E".into(),
        year: "1991".into(),
        publisher: "Apogee".into(),
        notes: "Needs EMS".into(),
    };
    assert_eq!(host.created[0], created);
    assert_eq!(ui.games[ui.row].id, "commander-keen");

    // Del asks first; Esc keeps it, Enter deletes it.
    keys(&mut ui, &mut host, &[Delete]);
    assert!(status(&ui).0.starts_with("Delete Commander Keen?"));
    keys(&mut ui, &mut host, &[Esc]);
    assert_eq!(ui.games.len(), 2);
    assert!(ui.is_open());
    keys(&mut ui, &mut host, &[Delete, Enter]);
    assert_eq!(ui.games.len(), 1);

    // R asks too; Enter takes the game back to how it was installed.
    keys(&mut ui, &mut host, &[Home, Char('r')]);
    assert!(status(&ui).0.starts_with("Reset Stunts"));
    keys(&mut ui, &mut host, &[Esc, Char('r'), Enter]);
    assert_eq!((host.reset.as_slice(), ui.games.len()), (["stunts".to_string()].as_slice(), 1));

    // Enter launches the game and closes the window, with a notice.
    keys(&mut ui, &mut host, &[Home, Enter]);
    assert_eq!(host.launched, ["stunts"]);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("Starting stunts"));
    ui.open(&Settings::default(), Some("/cfg/games/stunts.conf".into()), &host);
    assert_eq!(ui.active_game.as_deref(), Some("stunts"));
    ui.show_page(Page::Games);
    ui.draw(&mut Frame::new(640, 400));
    keys(&mut ui, &mut host, &[Char('c')]);
    assert_eq!(ui.help.as_ref().unwrap().body(), "Active configuration details");
    keys(&mut ui, &mut host, &[Esc]);
    assert!(ui.help.is_none());
    assert!(ui.is_open());
}

/// A PNG `width` x `height` big, all `color`.
fn png_file(name: &str, width: u32, height: u32, color: [u8; 3]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-config-ui-manuals");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&color.repeat((width * height) as usize)).unwrap();
    writer.finish().unwrap();
    std::fs::write(&path, data).unwrap();
    path
}

#[test]
fn a_games_manuals_open_over_the_picture() {
    use crate::manuals::Manual;
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "keen".into(), name: "Keen".into(), command: "KEEN".into() });
    let wheel = png_file("wheel.png", 50, 100, [200, 0, 0]);
    host.manuals = vec![
        Manual { path: wheel.clone(), title: "Code wheel".into() },
        Manual { path: "/nowhere/manual.pdf".into(), title: "Manual".into() },
    ];
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Games);
    // M: the list of them, which pauses the machine.
    keys(&mut ui, &mut host, &[Char('m')]);
    assert!(ui.manual.is_some() && ui.pauses_machine());
    ui.draw(&mut Frame::new(640, 400));
    // One that isn't there says so, and stays in the list.
    keys(&mut ui, &mut host, &[Down, Enter]);
    assert!(status(&ui).1 && !ui.manual_page_shown(), "{:?}", status(&ui));
    // The picture, over the whole frame, fit to it.
    keys(&mut ui, &mut host, &[Up, Enter]);
    assert!(ui.manual_page_shown());
    let mut frame = Frame::new(640, 400);
    frame.track_overlays(true);
    ui.draw(&mut frame);
    assert_eq!(frame.overlay_mask().unwrap()[200 * 640 + 320], 1);
    let pixel = |frame: &Frame, x: usize, y: usize| frame.rgba[(y * 640 + x) * 4..][..3].to_vec();
    assert_eq!(pixel(&frame, 320, 200), [200, 0, 0], "the page in the middle");
    assert_eq!(pixel(&frame, 20, 200), [0x18, 0x1C, 0x24], "around it");
    assert!(ui.layer().is_none());
    // Where the frontend has more pixels, the page is a layer of its own.
    ui.set_display((2.0, 2.0), true);
    ui.draw(&mut frame);
    let layer = ui.layer().expect("a layer");
    assert_eq!((layer.picture.width, layer.picture.height), (368, 736), "twice the pixels");
    let (x, _, w, h) = layer.rect;
    assert!((x - 228.0).abs() < 1.0 && (w - 184.0).abs() < 1.0 && (h - 368.0).abs() < 1.0, "{:?}", layer.rect);
    // Screenshots have it: at the picture's size, and at the window's.
    assert_eq!(pixel(&frame, 320, 200), [0x18, 0x1C, 0x24], "the picture has the bars alone");
    let shot = ui.with_layer(&frame, (1.0, 1.0)).expect("the page");
    assert_eq!(pixel(&shot, 320, 200), [200, 0, 0]);
    assert_eq!(pixel(&shot, 20, 200), [0x18, 0x1C, 0x24]);
    let sharp = ui.with_layer(&frame, (2.0, 2.0)).expect("the page");
    assert_eq!((sharp.width, sharp.height), (1280, 800));
    assert_eq!(sharp.rgba[(400 * 1280 + 640) * 4..][..3], [200, 0, 0]);
    // Taller pixels: the page is as tall as it should be still.
    ui.set_display((1.0, 1.2), false);
    ui.draw(&mut frame);
    let page_rows = (0..400).filter(|&y| pixel(&frame, 320, y) == [200, 0, 0]).count();
    let page_cols = (0..640).filter(|&x| pixel(&frame, x, 200) == [200, 0, 0]).count();
    assert!((page_rows as f32 * 1.2 / page_cols as f32 - 2.0).abs() < 0.05, "{} by {}", page_cols, page_rows);
    // A picture has one page; zoom goes as far as it goes.
    keys(&mut ui, &mut host, &[PageDown, Char('+'), Char('+'), Char('+'), Char('+')]);
    ui.draw(&mut frame);
    // Esc: back to the list, then to the Games page.
    keys(&mut ui, &mut host, &[Esc]);
    assert!(!ui.manual_page_shown() && ui.layer().is_none());
    keys(&mut ui, &mut host, &[Esc]);
    assert!(ui.manual.is_none() && ui.is_open());

    // Ctrl+Shift+M: the running game's, its one opened at once.
    host.manuals.truncate(1);
    assert!(ui.show_manuals(&host).is_err(), "no game playing");
    host.launched.push("keen".into());
    ui.show_manuals(&host).unwrap();
    assert!(ui.manual_page_shown());
    keys(&mut ui, &mut host, &[Esc]);
    assert!(!ui.is_open(), "Esc closes the window opened for it");
}

/// A PDF of `pages` empty letter pages.
#[cfg(feature = "manuals")]
fn pdf_file(name: &str, pages: usize) -> PathBuf {
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), String::new()];
    let mut kids = Vec::new();
    for _ in 0..pages {
        kids.push(format!("{} 0 R", objects.len() + 1));
        objects.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_string());
    }
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages);
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, object).bytes());
    }
    let xref = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        pdf.extend(format!("{:010} 00000 n \n", offset).bytes());
    }
    pdf.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", objects.len() + 1, xref).bytes());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-config-ui-manuals");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, pdf).unwrap();
    path
}

#[cfg(feature = "manuals")]
#[test]
fn manuals_open_where_they_were_left() {
    use crate::manuals::Manual;
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "keen".into(), name: "Keen".into(), command: "KEEN".into() });
    host.manuals = vec![
        Manual { path: pdf_file("rules.pdf", 3), title: "Rules".into() },
        Manual { path: png_file("map.png", 20, 20, [0, 0, 200]), title: "Map".into() },
    ];
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Games);
    // The first time, the list; the rules turned to their third page.
    keys(&mut ui, &mut host, &[Char('m')]);
    assert_eq!(ui.manual_page(), None);
    keys(&mut ui, &mut host, &[Enter, PageDown, PageDown, PageDown]);
    assert_eq!(ui.manual_page(), Some(("Rules".to_string(), 2, 0)));
    // The map, zoomed, and back to the rules: on their page.
    keys(&mut ui, &mut host, &[Esc, Down, Enter, Char('+')]);
    assert_eq!(ui.manual_page(), Some(("Map".to_string(), 0, 1)));
    keys(&mut ui, &mut host, &[Esc, Up, Enter]);
    assert_eq!(ui.manual_page(), Some(("Rules".to_string(), 2, 0)));
    keys(&mut ui, &mut host, &[Esc, Down, Enter]);
    assert_eq!(ui.manual_page(), Some(("Map".to_string(), 0, 1)));
    // Closed and opened again (M, Ctrl+Shift+M): the one open last, where
    // it was.
    keys(&mut ui, &mut host, &[PageUp]);
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.show_page(Page::Games);
    keys(&mut ui, &mut host, &[Char('m')]);
    assert_eq!(ui.manual_page(), Some(("Map".to_string(), 0, 1)));
    keys(&mut ui, &mut host, &[Esc, Up, Enter, Esc, Esc]);
    host.launched.push("keen".into());
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.show_manuals(&host).unwrap();
    assert_eq!(ui.manual_page(), Some(("Rules".to_string(), 2, 0)));
    // Esc, then Ctrl+Shift+M: the same page.
    keys(&mut ui, &mut host, &[PageUp]);
    assert_eq!(ui.manual_page(), Some(("Rules".to_string(), 1, 0)));
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.show_manuals(&host).unwrap();
    assert_eq!(ui.manual_page(), Some(("Rules".to_string(), 1, 0)));
}

#[test]
fn the_tabs_fit_or_scroll() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    for (width, height) in [(640, 400), (400, 300), (320, 200)] {
        let mut frame = Frame::new(width, height);
        for page in PAGES {
            ui.show_page(page);
            ui.draw(&mut frame);
            if ui.layout.is_none() {
                continue;
            }
            let tab = ui.hits.iter().find(|h| matches!(h.target, Target::Tab(p) if p == page));
            assert!(tab.is_some(), "{:?} has its tab at {}x{}", page, width, height);
            // And the next one shows, so it's clear there are more.
            let at = PAGES.iter().position(|&p| p == page).unwrap();
            if let Some(&next) = PAGES.get(at + 1) {
                let tab = ui.hits.iter().find(|h| matches!(h.target, Target::Tab(p) if p == next));
                assert!(tab.is_some(), "{:?} shows the next tab, {:?}, at {}x{}", page, next, width, height);
            }
            assert!(ui.hits.iter().filter(|h| h.row == 1).all(|h| h.col + h.width < ui.layout.unwrap().cols));
        }
    }
}

#[test]
fn the_cheats_page_finds_sets_and_freezes() {
    use crate::cheats::{Freeze, Width};
    let mut host = FakeHost::new();
    host.ram = vec![0; 0x10000];
    host.ram[0x1234] = 3;
    host.ram[0x2000] = 3;
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Cheats);
    assert!(ui.pauses_machine());
    // A new search for 3 finds both.
    ui.row = 2;
    keys(&mut ui, &mut host, &[Enter]);
    ui.text("3", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(status(&ui).0.starts_with("2 addresses hold 3"), "{:?}", status(&ui));
    assert_eq!(ui.row_count(), 6);
    ui.draw(&mut Frame::new(640, 400));

    // The game changed one to 2: narrowing to 2 leaves it.
    host.ram[0x1234] = 2;
    keys(&mut ui, &mut host, &[Down, Enter]);
    ui.text("2", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert_eq!(ui.row_count(), 5);
    assert!(status(&ui).0.starts_with("One address is left"), "{:?}", status(&ui));

    // Set it to 9, then freeze it.
    keys(&mut ui, &mut host, &[Down, Enter, End, Backspace]);
    ui.text("9", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert_eq!(host.ram[0x1234], 9);
    keys(&mut ui, &mut host, &[Insert]);
    assert_eq!(host.frozen, [Freeze { addr: 0x1234, width: Width::Byte, value: 9 }]);
    assert_eq!(ui.row_count(), 6, "the frozen value is listed");
    ui.draw(&mut Frame::new(640, 400));
    keys(&mut ui, &mut host, &[End, Delete]);
    assert!(host.frozen.is_empty());

    // A typo is refused; a bigger value size starts again.
    keys(&mut ui, &mut host, &[Home, Down, Down, Enter]);
    ui.text("lots", &mut host);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(status(&ui).1);
    keys(&mut ui, &mut host, &[Esc, Home, Right]);
    assert_eq!(ui.row_count(), 4);
    // Changed or not, without a search, is an error.
    keys(&mut ui, &mut host, &[Down, Down, Down, Right, Enter]);
    assert!(status(&ui).1, "{:?}", status(&ui));
}

#[test]
fn the_states_page_saves_loads_and_empties_slots() {
    let mut host = FakeHost::new();
    host.slot = 3;
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_states(&host);
    assert_eq!((ui.page, ui.row, ui.states.len()), (Page::States, 2, 9), "on the hotkeys' slot");
    // An empty slot doesn't load; Ins saves to it.
    ui.key(Enter, &mut host);
    assert!(status(&ui).1 && host.loaded.is_empty());
    ui.key(Insert, &mut host);
    assert_eq!(status(&ui), ("Saved to slot 3", false));
    assert!(ui.states[2].header.is_some());
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::Row(2))));
    // Del asks, Enter empties it.
    ui.key(Delete, &mut host);
    assert!(status(&ui).1);
    ui.key(Enter, &mut host);
    assert!(ui.states[2].header.is_none() && host.states.is_empty());
    // Enter on a filled slot loads it and closes the window.
    ui.key(Down, &mut host);
    ui.key(Insert, &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.loaded, [4]);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("Loaded slot 4"));
}

/// A large state takes a while to save or load, which blocks: the page
/// says "please wait" in a frame drawn before it starts, and the result
/// after, so a player doesn't take the still picture for a hang.
#[test]
fn the_states_page_says_please_wait_in_a_frame_before_a_save_or_load() {
    let mut host = FakeHost::new();
    host.states_take_time = true;
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_states(&host);
    let mut frame = Frame::new(640, 400);
    ui.key(Insert, &mut host);
    assert_eq!(status(&ui), ("Saving, please wait", false));
    ui.poll(&mut host);
    assert!(host.states.is_empty(), "nothing saved before a frame shows the message");
    ui.key(Down, &mut host);
    assert_eq!(ui.row, 0, "keys wait too");
    ui.draw(&mut frame);
    assert!(host.states.is_empty());
    ui.poll(&mut host);
    assert_eq!(status(&ui), ("Saved to slot 1", false));
    assert!(ui.states[0].header.is_some());
    ui.key(Enter, &mut host);
    assert_eq!(status(&ui), ("Loading, please wait", false));
    ui.draw(&mut frame);
    assert!(host.loaded.is_empty() && ui.is_open());
    ui.poll(&mut host);
    assert_eq!(host.loaded, [1]);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("Loaded slot 1"));
    // Closed while it waits, the window drops it.
    ui.open(&Settings::default(), None, &host);
    ui.show_states(&host);
    ui.key(Insert, &mut host);
    ui.draw(&mut frame);
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.poll(&mut host);
    assert_eq!(host.states.len(), 1, "no second save");
}

#[test]
fn the_emulator_page_edits_the_autoexec_commands() {
    let mut host = FakeHost::new();
    host.autoexec = vec!["# mine".into(), "MOUNT D ~/d".into()];
    let mut ui = opened(&host);
    use UiKey::*;
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Autoexec).unwrap();
    ui.key(Enter, &mut host);
    assert!(ui.autoexec.is_some());

    // A command after the last line, the comment made a command, and a
    // line joined to the one above and split again. Tab stays here.
    keys(&mut ui, &mut host, &[Down, End, Enter]);
    ui.text("D:", &mut host);
    keys(&mut ui, &mut host, &[Up, Up, Home, Delete, Delete, Down, Home, Backspace, Enter, Tab]);
    assert_eq!(ui.page, Page::Emulator);
    ui.key(Save, &mut host);
    assert!(ui.autoexec.is_none());
    assert_eq!(host.autoexec, ["mine", "MOUNT D ~/d", "D:"]);
    assert!(status(&ui).0.contains("next time"), "{:?}", status(&ui));

    // Esc with changes asks first; without, it just closes.
    ui.key(Enter, &mut host);
    ui.text("x", &mut host);
    ui.key(Esc, &mut host);
    assert!(ui.autoexec.is_some() && status(&ui).1, "{:?}", status(&ui));
    ui.key(Esc, &mut host);
    assert!(ui.autoexec.is_none());
    assert_eq!(host.autoexec, ["mine", "MOUNT D ~/d", "D:"]);
    keys(&mut ui, &mut host, &[Enter, Esc]);
    assert!(ui.autoexec.is_none() && ui.is_open());

    // A click puts the cursor there; a long line scrolls to show it.
    ui.key(Enter, &mut host);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let line = ui.hits.iter().find(|h| matches!(h.target, Target::EditorLine(1))).unwrap();
    let (x, y) = ((layout.x + (line.col + 6) * 8 + 4) as i32, (layout.y + line.row * layout.cell_h + 4) as i32);
    ui.click(x, y, &mut host);
    ui.text(&"y".repeat(200), &mut host);
    ui.draw(&mut frame);
    ui.key(Save, &mut host);
    assert_eq!(host.autoexec[1], format!("MOUNT {}D ~/d", "y".repeat(200)));

    // Without a configuration file there is none to edit.
    let mut ui = ConfigUi::new();
    ui.open(&Settings::default(), None, &host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Autoexec).unwrap();
    ui.key(Enter, &mut host);
    assert!(ui.autoexec.is_none() && status(&ui).1, "{:?}", status(&ui));
}

#[test]
fn the_network_page_finds_joins_and_makes_rooms() {
    use crate::net::tunnel::wire::RoomInfo;
    use crate::net::{LanView, Listing, RoomList};
    use super::rooms::Row;
    use UiKey::*;
    let relay: std::net::SocketAddr = "203.0.113.5:21213".parse().unwrap();
    let mut host = FakeHost::new();
    host.lan = Some(LanView { state: "not joined".into(), ..Default::default() });
    let mut ui = opened(&host);
    ui.show_page(Page::Network);
    let at = |ui: &ConfigUi, item: Item| ui.items().iter().position(|&i| i == item);

    // Rooms are on this network unless online is picked, which shows the
    // relay: the public one unless typed, and Delete brings it back.
    ui.row = at(&ui, Item::Online).unwrap();
    assert_eq!(ui.item().unwrap().value(&ui.settings, None), "on this network");
    assert_eq!(at(&ui, Item::Relay), None);
    pick(&mut ui, &mut host, "via Internet");
    assert!(host.applied.last().unwrap().network.online);
    ui.row = at(&ui, Item::Relay).unwrap();
    assert_eq!(ui.item().unwrap().value(&ui.settings, None), "relay.rust-dos.com");
    ui.key(Enter, &mut host);
    keys(&mut ui, &mut host, &[Backspace; 40]);
    ui.text("192.0.2.9:4000", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.applied.last().unwrap().network.relay, "192.0.2.9:4000");
    ui.key(Delete, &mut host);
    assert_eq!(ui.settings.network.relay, "relay.rust-dos.com");

    // The browser asks the relay online for its rooms.
    ui.row = at(&ui, Item::Rooms).unwrap();
    ui.key(Enter, &mut host);
    assert!(ui.rooms.is_some());
    ui.poll(&mut host);
    assert_eq!(host.browsed, [(Some("relay.rust-dos.com".to_string()), String::new())]);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    let room = |name: &str, members, password| RoomInfo { name: name.into(), members, password };
    let list = RoomList {
        relay,
        name: "rust-dos public relay".into(),
        password: false,
        rooms: vec![room("doom2 dm", 3, true), room("duke", 1, false)],
        total: 2,
    };
    host.lan.as_mut().unwrap().listing = Listing { asking: false, result: Some(Ok(vec![list.clone()])) };
    ui.poll(&mut host);
    ui.draw(&mut frame);
    assert_eq!(ui.rooms.as_ref().unwrap().rows().len(), 3);
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::RoomRow(2))));

    // A search narrows them down at once, and is asked for soon after.
    ui.text("du", &mut host);
    let rows = ui.rooms.as_ref().unwrap().rows();
    assert_eq!(rows, [Row::Room(room("duke", 1, false), relay), Row::Make(Some("du".into()))]);
    ui.poll(&mut host);
    assert_eq!(host.browsed.len(), 1, "not while it is typed");
    ui.rooms.as_mut().unwrap().age_last_question();
    ui.poll(&mut host);
    assert_eq!(host.browsed.last().unwrap().1, "du");

    // Enter joins an open room where it was listed, and the window says
    // when it is in it.
    ui.key(Enter, &mut host);
    assert_eq!(host.joined.last().unwrap(), &(Some("203.0.113.5:21213".into()), "duke".into(), String::new()));
    assert!(status(&ui).0.starts_with("Joining room \"duke\""), "{:?}", status(&ui));
    {
        let lan = host.lan.as_mut().unwrap();
        lan.joined = Some((relay, "duke".into()));
        lan.state = "room \"duke\" at 203.0.113.5:21213, member 2 of 2".into();
        lan.listing = Listing { asking: false, result: Some(Ok(vec![list.clone()])) };
    }
    ui.poll(&mut host);
    assert_eq!(status(&ui), ("In room \"duke\": start the game's network play", false));
    ui.draw(&mut frame);
    // Enter on it again stays; the last row leaves it.
    ui.key(Enter, &mut host);
    assert_eq!(host.joined.len(), 1);
    keys(&mut ui, &mut host, &[Down, Down, Enter]);
    assert_eq!(host.left, 1);

    // A room with a password asks for it.
    keys(&mut ui, &mut host, &[Backspace, Backspace, Up, Up, Up, Enter]);
    assert!(ui.rooms.as_ref().unwrap().prompt.is_some());
    ui.draw(&mut frame);
    ui.text("pw", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.joined.last().unwrap(), &(Some("203.0.113.5:21213".into()), "doom2 dm".into(), "pw".into()));
    assert!(ui.rooms.as_ref().unwrap().prompt.is_none());

    // Ins makes a room, which needs a name, at the relay online.
    ui.key(Insert, &mut host);
    ui.draw(&mut frame);
    keys(&mut ui, &mut host, &[Char(' '), Enter, Enter]);
    assert!(status(&ui).1, "{:?}", status(&ui));
    keys(&mut ui, &mut host, &[BackTab, Backspace]);
    ui.text("ctf", &mut host);
    ui.key(Tab, &mut host);
    ui.text("x", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.joined.last().unwrap(), &(Some("relay.rust-dos.com".into()), "ctf".into(), "x".into()));
    // A search for a room that isn't there makes it, open to all.
    ui.text("new room", &mut host);
    let make = ui.rooms.as_ref().unwrap().rows().iter().position(|r| *r == Row::Make(Some("new room".into())));
    assert_eq!(make, Some(0));
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert_eq!(host.joined.last().unwrap().1, "new room");
    assert_eq!(host.joined.last().unwrap().2, "");

    // A click selects a row, and a second one acts on it.
    keys(&mut ui, &mut host, &[Backspace; 8]);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let click = |ui: &mut ConfigUi, host: &mut FakeHost, target: fn(&Target) -> bool| {
        let hit = ui.hits.iter().find(|h| target(&h.target)).unwrap();
        let (x, y) = ((layout.x + hit.col * 8 + 4) as i32, (layout.y + hit.row * layout.cell_h + 4) as i32);
        ui.click(x, y, host);
    };
    click(&mut ui, &mut host, |t| matches!(t, Target::RoomRow(2)));
    assert_eq!(ui.rooms.as_ref().unwrap().selected, 2);
    assert!(ui.rooms.as_ref().unwrap().prompt.is_none());
    click(&mut ui, &mut host, |t| matches!(t, Target::RoomRow(2)));
    assert!(ui.rooms.as_ref().unwrap().prompt.as_ref().is_some_and(|p| p.making));
    ui.key(Esc, &mut host);
    assert!(ui.rooms.as_ref().unwrap().prompt.is_none());

    // A relay that can't be reached says so.
    host.lan.as_mut().unwrap().listing = Listing { asking: false, result: Some(Err("can't find relay".into())) };
    ui.rooms.as_mut().unwrap().age_last_question();
    ui.poll(&mut host);
    host.lan.as_mut().unwrap().listing.asking = false;
    ui.poll(&mut host);
    ui.draw(&mut frame);

    // Tab goes to the rooms on this network, and the settings with it.
    let asked = host.browsed.len();
    ui.key(Tab, &mut host);
    assert!(!ui.settings.network.online && !host.applied.last().unwrap().network.online);
    ui.poll(&mut host);
    assert_eq!(host.browsed.len(), asked + 1);
    assert_eq!(host.browsed.last().unwrap(), &(None, String::new()));
    ui.draw(&mut frame);
    assert_eq!(ui.room_hints()[2].1, "Online");
    // Those found there are joined where they were found, and made here.
    let local = RoomList { relay, name: "Ranger".into(), password: false, rooms: list.rooms.clone(), total: 2 };
    host.lan.as_mut().unwrap().listing = Listing { asking: false, result: Some(Ok(vec![local])) };
    ui.poll(&mut host);
    ui.draw(&mut frame);
    ui.key(Enter, &mut host);
    ui.text("pw", &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(host.joined.last().unwrap(), &(Some("203.0.113.5:21213".into()), "doom2 dm".into(), "pw".into()));
    ui.key(Insert, &mut host);
    ui.text("lan party", &mut host);
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert_eq!(host.hosted, [("lan party".to_string(), String::new())]);
    // None found yet: the list says how to make one.
    host.lan.as_mut().unwrap().listing = Listing { asking: false, result: Some(Ok(vec![])) };
    ui.rooms.as_mut().unwrap().age_last_question();
    ui.poll(&mut host);
    host.lan.as_mut().unwrap().listing.asking = false;
    ui.poll(&mut host);
    ui.draw(&mut frame);
    assert_eq!(ui.rooms.as_ref().unwrap().rows().len(), 2, "making one, and leaving duke");
    // A click on the Online tab goes back there.
    ui.draw(&mut frame);
    click(&mut ui, &mut host, |t| matches!(t, Target::RoomsOnline(true)));
    assert!(ui.settings.network.online);
    for (width, height) in [(400, 300), (1024, 768)] {
        ui.draw(&mut Frame::new(width, height));
        ui.key(Insert, &mut host);
        ui.draw(&mut Frame::new(width, height));
        ui.key(Esc, &mut host);
    }
    // Esc goes back to the page.
    ui.key(Esc, &mut host);
    assert!(ui.rooms.is_none() && ui.is_open());
    assert_eq!(ui.page, Page::Network);
}

#[test]
fn the_room_this_instance_hosts_shows_who_is_in_it() {
    use crate::net::tunnel::wire::{Member, RoomInfo, Roster};
    use crate::net::{LanView, Listing, RoomList};
    use UiKey::*;
    let relay: std::net::SocketAddr = "203.0.113.5:21213".parse().unwrap();
    let member = |index, name: &str| Member { index, name: name.into() };
    let roster = Roster { version: 3, host: 1, total: 3, members: vec![member(1, "Toumal"), member(2, ""), member(3, "kate")] };
    let list = RoomList {
        relay,
        name: "rust-dos public relay".into(),
        password: false,
        rooms: vec![RoomInfo { name: "doom".into(), members: 3, password: true }],
        total: 1,
    };
    let mut host = FakeHost::new();
    host.lan = Some(LanView {
        state: "room \"doom\" at 203.0.113.5:21213, member 1 of 3".into(),
        joined: Some((relay, "doom".into())),
        index: Some(1),
        roster: Some(roster.clone()),
        listing: Listing { asking: false, result: Some(Ok(vec![list])) },
        serial: Some((2, "COM2 linked".into())),
    });
    let mut ui = opened(&host);
    ui.show_page(Page::Network);
    ui.row = ui.items().iter().position(|&i| i == Item::Rooms).unwrap();
    ui.key(Enter, &mut host);
    ui.poll(&mut host);
    host.lan.as_mut().unwrap().listing.asking = false;
    ui.poll(&mut host);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    // The room instead of the list: its buttons, and no rooms to pick.
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::RoomButton(RoomButton::Disband))));
    assert!(!ui.hits.iter().any(|h| matches!(h.target, Target::RoomRow(_))));
    assert_eq!(ui.room_hints()[0].1, "Leave");

    // Disband asks first; anything but Enter keeps the room.
    keys(&mut ui, &mut host, &[Tab, Enter]);
    assert!(status(&ui).1 && status(&ui).0.starts_with("End room \"doom\""), "{:?}", status(&ui));
    assert_eq!(ui.room_hints()[0].1, "End it");
    ui.key(Esc, &mut host);
    assert_eq!((host.disbanded, status(&ui).0), (0, ""));
    assert!(ui.rooms.is_some(), "Esc only kept the room");
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert_eq!(host.disbanded, 1);
    assert_eq!(status(&ui), ("Ended room \"doom\" for everyone in it", false));
    // Leave says who hosts it next.
    keys(&mut ui, &mut host, &[Left, Enter]);
    assert_eq!(host.left, 1);
    assert_eq!(status(&ui), ("Left room \"doom\": Player 2 hosts it now", false));
    // A click on a button presses it.
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let hit = ui.hits.iter().find(|h| matches!(h.target, Target::RoomButton(RoomButton::Disband))).unwrap();
    let (x, y) = ((layout.x + hit.col * 8 + 4) as i32, (layout.y + hit.row * layout.cell_h + 4) as i32);
    ui.click(x, y, &mut host);
    assert!(ui.rooms.as_ref().unwrap().confirm_disband);
    ui.key(Esc, &mut host);
    for (width, height) in [(400, 300), (1024, 768)] {
        ui.draw(&mut Frame::new(width, height));
    }

    // In a room someone else hosts, the list shows, with the room in it.
    host.lan.as_mut().unwrap().roster = Some(Roster { host: 2, ..roster });
    ui.poll(&mut host);
    ui.draw(&mut frame);
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::RoomRow(0))));
    assert!(!ui.hits.iter().any(|h| matches!(h.target, Target::RoomButton(_))));
}

#[test]
fn every_setting_page_and_dialog_has_help() {
    // The window's keys follow every page's help.
    let mut used = vec![
        "mount",
        "new-image",
        "new-game",
        "autoexec",
        "rooms",
        "vr-scenes",
        "manuals",
        "window-keys",
    ];
    for page in PAGES {
        used.extend(page.help());
        for &item in page.items() {
            used.push(item.help());
            used.extend(item.fields(&Settings::default()).into_iter().map(Item::help));
        }
    }
    used.push(Item::MoreSettings.help());
    for pick in [Pick::MountPath, Pick::SoundFont, Pick::Mt32Roms, Pick::Sc55Roms, Pick::ImportGame, Pick::ImagePath, Pick::AchievementsArchive, Pick::Manual, Pick::OverlayPath, Pick::DiscFolder, Pick::InstallerFile, Pick::InstallFolder] {
        used.push(pick.help());
    }
    for id in &used {
        assert!(help::topic(id).is_some(), "no help on {}", id);
    }
    for topic in help::topics() {
        assert!(used.contains(&topic.id), "nothing shows the help on {}", topic.id);
    }
}

#[test]
fn f1_shows_help_on_the_setting_under_the_cursor() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 350);
    ui.show_page(Page::Sound);
    let midi = ui.items().iter().position(|&i| i == Item::Midi).unwrap();
    ui.select(midi);
    ui.key(UiKey::Help, &mut host);
    assert_eq!(ui.help.as_ref().map(|h| h.topic.id), Some("midi"));
    ui.draw(&mut frame);

    // It scrolls, and takes the keys: Tab doesn't change the page.
    let help = ui.help.as_ref().unwrap();
    assert!(help.max_scroll() > 0, "a long topic scrolls in a small window");
    ui.key(UiKey::Down, &mut host);
    ui.key(UiKey::Tab, &mut host);
    assert_eq!((ui.help.as_ref().unwrap().scroll, ui.page, ui.row), (1, Page::Sound, midi));
    ui.key(UiKey::End, &mut host);
    ui.key(UiKey::Down, &mut host);
    let help = ui.help.as_ref().unwrap();
    let last = help.max_scroll();
    assert_eq!(help.scroll, last);
    ui.wheel(1, &mut host);
    assert_eq!(ui.help.as_ref().unwrap().scroll, last - 1);

    // Esc closes the help alone, and F1 opens and closes it.
    ui.key(UiKey::Esc, &mut host);
    assert!(ui.help.is_none() && ui.is_open());
    ui.key(UiKey::Help, &mut host);
    ui.key(UiKey::Help, &mut host);
    assert!(ui.help.is_none());

    // A click off it closes it; one on it doesn't.
    ui.key(UiKey::Help, &mut host);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let at = |col: usize, row: usize| ((layout.x + col * 8 + 4) as i32, (layout.y + row * layout.cell_h + 4) as i32);
    let inside = ui.hits.iter().rev().find(|h| matches!(h.target, Target::Help)).unwrap();
    let (x, y) = at(inside.col + 3, inside.row);
    ui.click(x, y, &mut host);
    assert!(ui.help.is_some());
    ui.click(layout.x as i32 + 4, layout.y as i32 + 4, &mut host);
    assert!(ui.help.is_none());
    assert_eq!(host.applied.len(), 0, "nothing changed underneath");
}

#[test]
fn f1_shows_help_on_pages_and_dialogs() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 400);
    let mut topic = |ui: &mut ConfigUi, host: &mut FakeHost| {
        ui.key(UiKey::Help, host);
        ui.draw(&mut frame);
        let id = ui.help.as_ref().map(|h| h.topic.id);
        ui.key(UiKey::Esc, host);
        id
    };
    ui.show_page(Page::Drives);
    assert_eq!(topic(&mut ui, &mut host), Some("drives"));
    // A page's help ends with the window's keys; a dialog's, whose Tab
    // goes to its next field, doesn't.
    let keys_shown = |ui: &mut ConfigUi, host: &mut FakeHost| {
        ui.key(UiKey::Help, host);
        let shown = ui.help.as_ref().unwrap().body().contains("**Ctrl+Left**");
        ui.key(UiKey::Esc, host);
        shown
    };
    assert!(keys_shown(&mut ui, &mut host), "the Drives page's help");
    ui.key(UiKey::Insert, &mut host);
    assert!(!keys_shown(&mut ui, &mut host), "the mount dialog's help");
    assert!(ui.dialog.is_some());
    assert_eq!(topic(&mut ui, &mut host), Some("mount"));
    assert!(ui.dialog.is_some(), "Esc closed the help, not the dialog");
    ui.key(UiKey::Esc, &mut host);
    ui.show_page(Page::Stats);
    assert_eq!(topic(&mut ui, &mut host), Some("stats"));
    ui.show_page(Page::Display);
    assert_eq!(topic(&mut ui, &mut host), Some("scale"));
}

#[test]
fn the_help_covers_the_pictures_and_graphs_drawn_in_pixels() {
    let mut host = FakeHost::new();
    host.save_state(1).unwrap();
    host.states[0].picture.as_mut().unwrap().rgba.fill(0xFF);
    let mut ui = opened(&host);
    ui.show_page(Page::States);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    // The picture's first pixel: text is never 16 white pixels in a row.
    let white = frame.rgba.windows(64).step_by(4)
        .position(|run| run.iter().all(|&b| b == 0xFF))
        .expect("the slot's picture");
    ui.key(UiKey::Help, &mut host);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    assert_eq!(
        &frame.rgba[white * 4..][..3],
        [draw::FIELD.0, draw::FIELD.1, draw::FIELD.2],
        "the help's background"
    );
    // Below the help, the picture shows.
    assert!(frame.rgba.as_chunks::<4>().0.iter().skip(white).any(|px| px[..3] == [0xFF; 3]));
}

/// An MT-32 that can't play says so on its ROMs' row and in a line that
/// isn't cut, though the host only notes that the change waits for the
/// program running. With an empty folder no computer plays, whether it has
/// munt or not.
#[test]
fn an_mt32_that_cant_play_says_why() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    if !values::mt32(ui.frontend) {
        return;
    }
    let empty = crate::test_dir::path("config-ui-no-mt32-roms");
    std::fs::create_dir_all(&empty).unwrap();
    ui.settings.sound.mt32roms = Some(empty);
    ui.settings.sound.midisynth = MidiSynth::Gus;
    ui.show_page(Page::Sound);
    ui.changed(Item::Midi, &mut host);
    let told = ui.status.as_ref().is_some_and(|s| s.text.contains("MT-32"));
    assert!(!told, "another synthesizer plays");

    ui.settings.sound.midisynth = MidiSynth::Mt32;
    ui.changed(Item::Midi, &mut host);
    let status = ui.status.as_ref().unwrap();
    assert!(status.error);
    let munt = !status.text.contains("munt's library");
    assert!(
        !munt || status.text.contains("No MT-32 ROMs"),
        "{}",
        status.text
    );
    assert_eq!(fit(&status.text, 72), status.text, "the line shows whole");
    let row = Item::Mt32Roms.value(&ui.settings, None);
    let state = if munt {
        "(none found)"
    } else {
        "(no munt library)"
    };
    assert!(row.ends_with(state), "{row}");

    // The Sound Canvas alike. Its line goes once it isn't true any more.
    let empty = ui.settings.sound.mt32roms.clone();
    ui.settings.sound.sc55roms = empty;
    ui.settings.sound.midisynth = MidiSynth::Sc55;
    ui.changed(Item::Midi, &mut host);
    let status = ui.status.as_ref().unwrap();
    assert!(status.error && status.text.contains("Sound Canvas ROMs"));
    ui.poll(&mut host);
    assert!(ui.status.is_some(), "still missing");
    ui.settings.sound.midisynth = MidiSynth::None;
    ui.poll(&mut host);
    assert!(ui.status.is_none());
}

#[test]
fn the_sound_canvas_download_asks_first() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    // A folder without ROMs, so the download is offered.
    let empty = crate::test_dir::path("sc55-ui");
    std::fs::create_dir_all(&empty).unwrap();
    ui.settings.sound.midisynth = MidiSynth::Sc55;
    ui.settings.sound.sc55roms = Some(empty.clone());
    ui.show_page(Page::Sound);
    let Some(row) = ui.items().iter().position(|&i| i == Item::Sc55Download) else {
        assert!(!crate::DOWNLOADS);
        return;
    };
    ui.row = row;

    // Enter asks; the question takes the page, and nothing downloads yet.
    ui.key(Enter, &mut host);
    assert!(ui.confirm_sc55.is_some() && ui.sc55_download.is_none());
    let mut frame = Frame::new(1024, 768);
    ui.draw(&mut frame);
    assert!(ui.hits.is_empty() || ui.confirm_sc55.is_some());
    // Esc (or any key but Enter) says no.
    ui.key(Esc, &mut host);
    assert!(ui.confirm_sc55.is_none() && ui.sc55_download.is_none());
    assert_eq!(status(&ui), ("Nothing was downloaded", false));
    // The window is still open.
    assert!(ui.open);
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_box_about_another_cards_glide_file_stays_until_one_is_chosen() {
    use crate::voodoo::overlay::{GlideFile, Question};
    let mut host = FakeHost::new();
    let asked = |host: &FakeHost, there| {
        let mut ui = opened(host);
        ui.settings.pause_in_settings = crate::config::PauseInSettings::Never;
        ui.show_glide_question(&Question::sample(there));
        ui
    };
    let mut ui = asked(&host, true);
    assert!(ui.pauses_machine());
    // Nothing but a choice closes it.
    keys(&mut ui, &mut host, &[UiKey::Esc, UiKey::Tab, UiKey::Help]);
    assert!(ui.is_open() && ui.asks_glide_file() && host.glide_files.is_empty());
    // A click on the second choice, at any size of picture.
    for (width, height) in [(320, 200), (640, 480), (1024, 768)] {
        let mut ui = asked(&host, true);
        ui.draw(&mut Frame::new(width, height));
        let (row, col) = ui
            .hits
            .iter()
            .find(|hit| matches!(hit.target, Target::Row(1)))
            .map(|hit| (hit.row, hit.col))
            .unwrap();
        let layout = ui.layout.unwrap();
        let (x, y) = (layout.x + col * 8 + 4, layout.y + row * layout.cell_h + 4);
        ui.click(x as i32, y as i32, &mut host);
        assert_eq!(host.glide_files.pop(), Some(GlideFile::Game));
        assert!(!ui.is_open());
    }
    // The first choice is the card's file.
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Card));
    assert!(!ui.is_open() && ui.take_notice().is_none());
    // Kept in the game's profile: where to change it.
    host.keeps_glide_file = true;
    let mut ui = asked(&host, true);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Card));
    let label = super::item::Item::VoodooGlideFile.label();
    assert!(ui.take_notice().unwrap().contains(label.trim()));
    // Not there yet: the question before the download, whose Esc goes back,
    // or in a build without downloads, where to put the file.
    let mut ui = asked(&host, false);
    keys(&mut ui, &mut host, &[UiKey::Enter, UiKey::Esc]);
    assert!(host.glide_files.is_empty() && ui.glide_download.is_none());
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Enter]);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Game));
}

/// The question about the almanac's settings: Enter applies them, Esc
/// leaves them for this time, each line gives its own answer, and the
/// window closes after it. A small picture shows every answer, whatever the
/// number of changes.
#[test]
fn the_almanacs_settings_are_asked_about() {
    use crate::almanac_note::Change;
    let change = |i: usize| Change {
        key: format!("emulator.key{i}"),
        from: String::new(),
        to: "386".to_string(),
    };
    let question = |changes: usize| AlmanacQuestion {
        game: "Commander Keen 4".to_string(),
        source: "the choice of 4 reports".to_string(),
        changes: (0..changes).map(change).collect(),
        pad: Some("2 buttons (B Fire, START Menu)".to_string()),
        touch: None,
        profile: false,
    };
    let mut host = FakeHost::new();
    use AlmanacAnswer::{Apply, Never, NotNow, Off};
    let (up, down, enter) = (UiKey::Up, UiKey::Down, UiKey::Enter);
    for (pressed, answer) in [
        (&[enter][..], Apply),
        (&[UiKey::Esc], NotNow),
        (&[down, UiKey::Esc], NotNow),
        (&[down, enter], NotNow),
        (&[down, down, enter], Never),
        (&[down, down, down, enter], Off),
        (&[down, up, enter], Apply),
    ] {
        let mut ui = opened(&host);
        ui.show_almanac_question(question(2));
        keys(&mut ui, &mut host, pressed);
        assert_eq!(host.almanac_answers, [answer], "{pressed:?}");
        assert!(!ui.asks_almanac_settings() && !ui.is_open());
        host.almanac_answers.clear();
    }
    for (width, height, changes) in [(320, 200, 1), (320, 200, 30), (640, 400, 30)] {
        let mut ui = opened(&host);
        ui.show_almanac_question(question(changes));
        ui.draw(&mut Frame::new(width, height));
        for row in 0..4 {
            let shows = |hit: &Hit| matches!(hit.target, Target::Row(r) if r == row);
            assert!(ui.hits.iter().any(shows), "{width}x{height}: answer {row}");
        }
    }
}

/// The question before the first request: Enter on a line switches it, "Go
/// on" gives the answer, and Esc none. Only the lines asked for show, in a
/// small picture too, and an answer covers no other.
#[test]
fn what_goes_online_is_asked_about() {
    use crate::consent::{Answer, Question};
    let (down, enter, esc) = (UiKey::Down, UiKey::Enter, UiKey::Esc);
    let answer = |versions, lookups| Some(Answer { versions, lookups });
    let (on, off) = (Some(true), Some(false));
    let mut host = FakeHost::new();
    for (versions, lookups, pressed, said) in [
        (true, true, &[down, down, enter][..], answer(on, on)),
        (true, true, &[enter, down, down, enter], answer(off, on)),
        (true, true, &[down, enter, down, enter], answer(on, off)),
        (true, true, &[enter, esc], None),
        (true, false, &[down, enter], answer(on, None)),
        (false, true, &[enter, down, enter], answer(None, off)),
    ] {
        let mut ui = opened(&host);
        ui.show_consent(Question { versions, lookups });
        assert!(ui.pauses_machine());
        keys(&mut ui, &mut host, pressed);
        assert_eq!(host.consents, [said], "{pressed:?}");
        assert!(!ui.asks_consent() && !ui.is_open());
        host.consents.clear();
    }
    for (width, height) in [(320, 200), (640, 400), (640, 480)] {
        for lookups in [true, false] {
            let mut ui = opened(&host);
            ui.show_consent(Question { versions: true, lookups });
            ui.draw(&mut Frame::new(width, height));
            let rows = ui.hits.iter().filter(|hit| matches!(hit.target, Target::Row(_)));
            let rows: std::collections::BTreeSet<_> = rows.map(|hit| hit.row).collect();
            assert!(rows.len() >= 2 + lookups as usize, "{width}x{height}");
            let leaves = |hit: &Hit| matches!(hit.target, Target::Key(UiKey::Esc));
            assert!(ui.hits.iter().any(leaves), "{width}x{height}");
        }
    }
}

/// A game's drives outside its folder: leaving them out is what Enter and
/// Esc do, and they can be allowed only where the picture shows them all.
#[test]
fn drives_outside_a_games_folder_are_asked_about() {
    let profile = |drives: &str| {
        let dir = std::env::temp_dir();
        let text = format!("[game]\nname=Doom\n[drives]\n{drives}");
        crate::outside_drives::find("doom", &text, &dir, None).unwrap()
    };
    let (c, long) = (profile("#outside C=..\n"), "x".repeat(3000));
    let shown = |ui: &mut ConfigUi, width, height| {
        ui.draw(&mut Frame::new(width, height));
        let rows = ui.hits.iter().filter(|hit| matches!(hit.target, Target::Row(_)));
        rows.count()
    };
    let mut host = FakeHost::new();
    host.outside = Some(c.clone());
    for leave in [&[UiKey::Enter][..], &[UiKey::Esc], &[UiKey::Down, UiKey::Up, UiKey::Enter]] {
        let mut ui = opened(&host);
        ui.show_outside_drives(c.clone(), true);
        assert_eq!(shown(&mut ui, 640, 400), 2);
        keys(&mut ui, &mut host, leave);
        // Without its C:, it doesn't start.
        assert!(!ui.asks_outside_drives() && ui.is_open());
        assert!(host.allowed == 0 && host.launched.is_empty());
    }
    let mut ui = opened(&host);
    ui.show_outside_drives(c.clone(), true);
    shown(&mut ui, 320, 200);
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Enter]);
    assert_eq!((host.allowed, host.launched.pop().as_deref()), (1, Some("doom")));

    // Another drive is left out, and the game starts.
    host.running = false;
    let d = profile("#outside D=..\n");
    host.outside = Some(d.clone());
    let mut ui = opened(&host);
    ui.show_outside_drives(d, true);
    shown(&mut ui, 640, 480);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!((host.allowed, host.launched.pop().as_deref()), (1, Some("doom")));

    // An ordinary configuration of six drives fits the window.
    host.running = false;
    let six: String = ('C'..='H').map(|c| format!("#outside {c}=\"../Old Games/{c}\"\n")).collect();
    let mut ui = opened(&host);
    ui.show_outside_drives(profile(&six), true);
    keys(&mut ui, &mut host, &[UiKey::Down]);
    assert_eq!(shown(&mut ui, 640, 480), 2);

    // A longer list has to be read to its end first, whatever is pressed
    // before a picture has shown it.
    let hidden = profile(&format!("#outside D=../{long}\n"));
    host.outside = Some(hidden.clone());
    let mut ui = opened(&host);
    ui.show_outside_drives(hidden.clone(), true);
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Down, UiKey::Up, UiKey::Up]);
    assert_eq!(shown(&mut ui, 640, 400), 1);
    keys(&mut ui, &mut host, &[UiKey::End, UiKey::Enter]);
    assert_eq!((host.allowed, host.launched.pop().as_deref()), (1, Some("doom")));
    host.running = false;
    let mut ui = opened(&host);
    ui.show_outside_drives(hidden, true);
    let mut pages = 1;
    while shown(&mut ui, 640, 400) == 1 {
        ui.key(UiKey::Down, &mut host);
        pages += 1;
        assert!(pages < 20);
    }
    assert!(pages > 3, "{pages}");
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Enter]);
    assert_eq!(host.allowed, 2);
}

#[test]
#[cfg(feature = "downloads")]
fn the_glide_box_can_be_left_while_the_cards_file_downloads() {
    use crate::voodoo::overlay::{GlideFile, Question};
    let mut host = FakeHost::new();
    // A download under way, for the box's first choice.
    let mut downloading = |host: &mut FakeHost| {
        let mut ui = opened(host);
        ui.show_glide_question(&Question::sample(false));
        let (done, result) = std::sync::mpsc::channel();
        ui.glide_download = Some(result);
        ui.key(UiKey::Enter, host);
        (ui, done)
    };
    // The program gets the file once it is there.
    let (mut ui, done) = downloading(&mut host);
    ui.poll_glide_download(&mut host);
    assert!(ui.asks_glide_file() && host.glide_files.is_empty());
    done.send(Ok("GLIDE2X-VOODOO2.OVL".into())).unwrap();
    ui.poll_glide_download(&mut host);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Card));
    assert!(!ui.is_open());
    // Esc goes back to the choice, which then has the file.
    let (mut ui, done) = downloading(&mut host);
    ui.key(UiKey::Esc, &mut host);
    done.send(Ok("GLIDE2X-VOODOO2.OVL".into())).unwrap();
    ui.poll_glide_download(&mut host);
    assert!(ui.asks_glide_file() && host.glide_files.is_empty());
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Card));
    // One that fails: the choice again, and the game's own still there.
    let (mut ui, done) = downloading(&mut host);
    done.send(Err("no connection".to_string())).unwrap();
    ui.poll_glide_download(&mut host);
    assert!(ui.asks_glide_file() && host.glide_files.is_empty());
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Enter]);
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Game));
}

/// A Linux distribution's build (the `distro` feature) offers no download
/// of files that aren't free, and says where the user puts them instead.
#[test]
#[cfg(not(feature = "downloads"))]
fn a_build_without_downloads_offers_none() {
    use crate::voodoo::overlay::{GlideFile, Question};
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.frontend.window = true;
    for item in [Item::Awe32Download, Item::Sc55Download, Item::VoodooOverlay] {
        assert!(!item.available(ui.frontend), "{item:?}");
    }
    // No ROMs are for this model: the message names a folder for them.
    let error = crate::sc55::Sc55::open(None, "no-such-model", 48_000).err().unwrap();
    assert!(error.contains("sc55-roms") && !error.contains("download"), "{error}");
    let question = Question::sample(false);
    let path = question.wanted.path().unwrap();
    ui.show_glide_question(&question);
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.asks_glide_file() && ui.glide_download.is_none() && host.glide_files.is_empty());
    let error = ui.glide_box_error().unwrap();
    assert!(error.ends_with(&path.display().to_string()), "{error}");
    // Copied there with the box open: the same choice takes it.
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"overlay").unwrap();
    ui.key(UiKey::Enter, &mut host);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    assert_eq!(host.glide_files.pop(), Some(GlideFile::Card));
    assert!(!ui.is_open());
}

#[test]
fn a_game_with_launch_configurations_is_started_as_chosen() {
    let mut host = FakeHost::new();
    let dirs: Vec<String> = ["Adlib + German", "MIDI + English", "MIDI + German", "Setup"].iter().map(|s| s.to_string()).collect();
    host.choices = Some(crate::games::LaunchChoices {
        name: "Game".into(),
        variants: crate::archive::Variants::new(&dirs),
        tools: vec!["Setup".into()],
    });
    let mut ui = opened(&host);
    assert!(ui.show_launch("game", &host));
    assert!(ui.pauses_machine());
    // The default: the first row, the categories as they are.
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.variants.pop(), Some(("game".into(), None, false)));
    host.running = false;
    assert!(!ui.is_open());
    // MIDI and English.
    let mut ui = opened(&host);
    ui.show_launch("game", &host);
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Right, UiKey::Enter]);
    assert_eq!(host.variants.pop(), Some(("game".into(), Some("MIDI + English".into()), false)));
    host.running = false;
    // The setup program, a tool.
    let mut ui = opened(&host);
    ui.show_launch("game", &host);
    keys(&mut ui, &mut host, &[UiKey::End, UiKey::Enter]);
    assert_eq!(host.variants.pop(), Some(("game".into(), Some("Setup".into()), true)));
    host.running = false;
    // Esc launches nothing.
    let mut ui = opened(&host);
    ui.show_launch("game", &host);
    ui.key(UiKey::Esc, &mut host);
    assert!(host.variants.is_empty() && !ui.is_open());
}

/// The chooser for a drive's disc lists those beside the one in it, waits
/// with the machine, and closes with the disc picked or none.
#[test]
fn a_disc_is_picked_from_those_beside_the_one_in_the_drive() {
    let base = std::path::absolute("target/test_insert_disc").unwrap();
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let discs = ["Game (Play CD).iso", "Game (Tactics CD).iso"].map(|name| base.join(name));
    for disc in &discs {
        std::fs::write(disc, b"").unwrap();
    }
    let mut host = FakeHost::new();
    let opts = MountOptions { kind: DriveKind::CdRom, ..MountOptions::default() };
    let mut info = drive_info(&MountSpec { drive: 3, path: discs[0].clone(), opts });
    info.images = vec![discs[0].clone()];
    info.image_index = 0;
    host.drives.push(info);

    let mut ui = opened(&host);
    assert!(!ui.show_insert_disc(2, &host), "C: has no disc");
    assert!(ui.show_insert_disc(3, &host));
    assert!(ui.pauses_machine());
    ui.key(UiKey::Enter, &mut host);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("D: disc 2 of 2"));
    assert_eq!(host.inserted, [(3, discs[1].clone())]);

    // The last row picks another file, and Esc there goes back.
    let mut ui = opened(&host);
    ui.show_insert_disc(3, &host);
    keys(&mut ui, &mut host, &[UiKey::Down, UiKey::Enter]);
    assert!(ui.browser.is_some());
    keys(&mut ui, &mut host, &[UiKey::Esc, UiKey::Esc]);
    assert!(!ui.is_open());
    assert_eq!(host.inserted.len(), 1);

    // The question before a launch and the chooser are never open at once:
    // Enter answers what shows.
    let mut ui = opened(&host);
    ui.confirm_game_launch("doom");
    ui.show_insert_disc(3, &host);
    assert!(!ui.awaiting_launch_confirmation());
    ui.confirm_game_launch("doom");
    assert!(ui.insert_disc.is_none() && ui.awaiting_launch_confirmation());

    // Nor is the question about a drive that a program may need.
    host.running = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    ui.key(UiKey::Delete, &mut host);
    assert!(ui.pull.is_some());
    ui.show_insert_disc(3, &host);
    assert!(ui.pull.is_none() && ui.insert_disc.is_some());
}

/// A game dropped onto the window while it asks about a drive or has a
/// dialog open: what shows is the question that Enter answers.
#[test]
fn a_launch_s_question_shows_over_what_was_open() {
    let mut host = FakeHost::new();
    host.running = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Drives);
    ui.key(UiKey::Enter, &mut host);
    ui.dialog.as_mut().unwrap().focus = Field::Drive;
    keys(&mut ui, &mut host, &[UiKey::Right, UiKey::Enter]);
    assert!(ui.pull.is_some());
    ui.confirm_game_launch("doom");
    assert!(ui.pull.is_none());
    ui.draw(&mut Frame::new(640, 400));
    assert!(!ui.hits.iter().any(|hit| matches!(hit.target, Target::Field(_))));
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.launched, ["doom"]);
    assert!(host.remounts.is_empty());
}

#[test]
fn launching_while_a_program_runs_asks_y_or_n() {
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "game".into(), name: "Game".into(), command: "GAME".into() });
    host.running = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Games);

    ui.key(UiKey::Enter, &mut host);
    assert!(ui.awaiting_launch_confirmation());
    assert_eq!(ui.confirm_launch.as_ref().map(|pending| pending.id.as_str()), Some("game"));
    assert!(host.launched.is_empty());
    ui.key(UiKey::Char('n'), &mut host);
    assert!(!ui.awaiting_launch_confirmation());
    assert_eq!(host.closed_programs, 0);
    assert!(host.launched.is_empty());
    assert!(ui.is_open());

    ui.key(UiKey::Enter, &mut host);
    ui.key(UiKey::Char('Y'), &mut host);
    assert_eq!(host.closed_programs, 1);
    assert_eq!(host.launched, ["game"]);
    assert!(!ui.is_open());
    assert_eq!(ui.take_notice().as_deref(), Some("Starting game"));
}

#[test]
fn launch_configuration_confirmation_keeps_the_selected_variant() {
    let mut host = FakeHost::new();
    host.running = true;
    let dirs = vec!["Default".to_string(), "Setup".to_string()];
    host.choices = Some(crate::games::LaunchChoices {
        name: "Game".into(),
        variants: crate::archive::Variants::new(&dirs),
        tools: vec!["Setup".into()],
    });
    let mut ui = opened(&host);
    assert!(ui.show_launch("game", &host));
    keys(&mut ui, &mut host, &[UiKey::End, UiKey::Enter]);
    assert!(ui.awaiting_launch_confirmation());
    ui.key(UiKey::Char('y'), &mut host);
    assert_eq!(host.closed_programs, 1);
    assert_eq!(host.variants, [("game".into(), Some("Setup".into()), true)]);
}

#[test]
fn dropping_a_game_while_a_program_runs_opens_the_confirmation() {
    let mut host = FakeHost::new();
    host.running = true;
    let mut ui = opened(&host);
    ui.confirm_game_launch("game");
    assert!(ui.awaiting_launch_confirmation());
    assert_eq!(ui.confirm_launch.as_ref().map(|pending| pending.id.as_str()), Some("game"));
    ui.key(UiKey::Char('y'), &mut host);
    assert_eq!(host.closed_programs, 1);
    assert_eq!(host.launched, ["game"]);
}

#[test]
fn the_scene_list_asks_rust_dos_com_only_when_told() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    use UiKey::*;
    ui.settings.vr.mode = crate::vr::VrMode::Headset;
    ui.settings.vr.scene = Some("/rooms/den.glb".into());
    ui.show_page(Page::Vr);
    let Some(row) = ui.items().iter().position(|&i| i == Item::VrScene) else {
        assert!(!cfg!(feature = "vr"));
        return;
    };
    ui.row = row;

    // Enter opens the list, and asks no one.
    ui.key(Enter, &mut host);
    assert!(ui.scenes.is_some() && ui.browser.is_none());
    assert!(matches!(ui.scene_catalog, scenes::Catalog::NotAsked));
    let mut frame = Frame::new(1024, 768);
    ui.draw(&mut frame);
    assert!(ui.hits.iter().any(|h| matches!(h.target, Target::SceneRow(_))));

    // The scenes rust-dos.com lists, as if asked: the one this rust-dos is
    // too old for says so, and Enter on it downloads nothing.
    let scene = |id: &str, requires: &str| -> crate::vr_scenes::SceneInfo {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": format!("Room {}", id), "requires": requires, "scene": "room.glb",
            "files": [{ "path": "room.glb", "url": "https://example.com/room.glb", "size": 2_500_000,
                        "sha256": "bb7ca6c0348d47c862857888c2024d4351df63b73eb5c94e04847c9c85bb7c16" }],
        }))
        .unwrap()
    };
    ui.scene_catalog = scenes::Catalog::Got(Ok(vec![scene("future", "999.0")]));
    ui.draw(&mut frame);
    keys(&mut ui, &mut host, &[End, Enter]);
    assert!(ui.scene_download.is_none());
    assert!(ui.status.as_ref().is_some_and(|s| s.text.contains("needs Rust-DOS 999.0")), "{:?}", ui.status.as_ref().map(|s| &s.text));

    // Home is the test room, which Enter chooses, closing the list.
    keys(&mut ui, &mut host, &[Home, Enter]);
    assert!(ui.scenes.is_none() && ui.settings.vr.scene.is_none());

    // Browse picks a file as before.
    keys(&mut ui, &mut host, &[Enter]);
    let lines = ui.scene_lines(ui.scenes.as_ref().unwrap());
    let browse = lines.iter().position(|l| *l == scenes::Line::Browse).unwrap();
    ui.scenes.as_mut().unwrap().selected = browse;
    ui.key(Enter, &mut host);
    assert!(ui.scenes.is_none() && ui.browser.is_some());
}

#[test]
fn the_modem_phonebook_lists_the_boards_and_copies_a_dial_command() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Serial);
    ui.row = ui.items().iter().position(|&i| i == Item::Phonebook).expect("the phonebook is on the Serial page");
    ui.key(UiKey::Enter, &mut host);
    let list = ui.phonebook.as_ref().expect("Enter opens the phonebook");
    let lines = ui.phone_lines(list);
    assert!(lines.iter().filter(|l| matches!(l, phonebook::Line::Board(_))).count() >= 10);
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    // The first board: FakeHost has no clipboard, so the window says what
    // to type.
    ui.key(UiKey::Enter, &mut host);
    assert!(status(&ui).0.starts_with("Type ATDT "), "{:?}", status(&ui));
    ui.key(UiKey::Esc, &mut host);
    assert!(ui.phonebook.is_none());
}

    #[test]
    fn changes_wait_for_save_and_exit() {
        let mut host = FakeHost::new();
        let mut ui = ConfigUi::new();
        ui.open_setup(&Settings::default(), None, &host);
        assert!(ui.setup_shown());
        let mut frame = Frame::new(640, 400);
        ui.draw(&mut frame);
        // BIOS FEATURES SETUP, the CPU on it, one step.
        ui.key(UiKey::Down, &mut host);
        ui.key(UiKey::Enter, &mut host);
        ui.draw(&mut frame);
        let before = Settings::default().cpu;
        ui.key(UiKey::PageUp, &mut host);
        let changed = ui.setup.as_ref().unwrap().settings.cpu;
        assert_ne!(changed, before);
        assert!(host.applied.is_empty(), "nothing applies yet");
        ui.key(UiKey::F10, &mut host);
        ui.draw(&mut frame);
        ui.key(UiKey::Char('y'), &mut host);
        assert!(!ui.is_open());
        assert_eq!(host.applied.last().map(|s| s.cpu), Some(changed));
        assert_eq!(host.chosen, [("emulator", "cpu")]);
        assert_eq!(host.resets, 1);
    }

    #[test]
    fn quitting_changes_nothing() {
        let mut host = FakeHost::new();
        let mut ui = ConfigUi::new();
        ui.open_setup(&Settings::default(), None, &host);
        ui.key(UiKey::Enter, &mut host);
        ui.key(UiKey::PageUp, &mut host);
        ui.key(UiKey::Esc, &mut host);
        ui.key(UiKey::Esc, &mut host);
        ui.key(UiKey::Char('y'), &mut host);
        assert!(!ui.is_open());
        assert!(host.applied.is_empty() && host.resets == 0);
    }

#[test]
fn crowded_pages_still_show_esc() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 350);
    for page in [Page::Games, Page::Drives] {
        ui.show_page(page);
        ui.draw(&mut frame);
        let keys: Vec<UiKey> = ui
            .hits
            .iter()
            .filter_map(|h| match h.target {
                Target::Key(key) => Some(key),
                _ => None,
            })
            .collect();
        assert!(keys.contains(&UiKey::Esc), "{:?}: {:?}", page, keys);
        assert!(keys.contains(&UiKey::Tab), "{:?}: {:?}", page, keys);
    }
}

#[test]
fn the_almanac_report_says_what_the_profile_says_of_the_game() {
    use crate::almanac::{About, Program};
    use UiKey::*;
    let key = "0f8fad5b-d9cb-469f-a165-70867728950e".to_string();
    let mut host = FakeHost::new();
    // No name, so that no search goes out.
    host.almanac = Some(Program {
        about: Some(About {
            year: Some(1991),
            publisher: Some("Apogee".into()),
            notes: None,
            key: Some(key.clone()),
            gamepad: Vec::new(),
            speed_range: None,
            touch: Default::default(),
        }),
        ..Program::default()
    });
    let mut ui = opened(&host);
    ui.open_almanac(true, &mut host);
    // Search, Rating, then Year, Publisher and Notes: typing goes to the
    // field the cursor is on, not to the name.
    keys(&mut ui, &mut host, &[Down, Down, Down, Down]);
    ui.text("Needs  EMS ", &mut host);
    keys(&mut ui, &mut host, &[Up, Up, End, Backspace]);
    ui.text("2", &mut host);
    let about = ui.almanac.as_ref().unwrap().about();
    let expected = About {
        year: Some(1992),
        publisher: Some("Apogee".into()),
        notes: Some("Needs EMS".into()),
        key: Some(key),
        gamepad: Vec::new(),
        speed_range: None,
        touch: Default::default(),
    };
    assert_eq!(about, Ok(expected));
    // Enter goes on to the next field.
    keys(&mut ui, &mut host, &[Enter]);
    ui.text(" Software", &mut host);
    let about = ui.almanac.as_ref().unwrap().about().unwrap();
    assert_eq!(about.publisher.as_deref(), Some("Apogee Software"));
    // A year that isn't one is refused.
    keys(
        &mut ui,
        &mut host,
        &[Up, End, Backspace, Backspace, Backspace, Backspace],
    );
    ui.text("93", &mut host);
    assert!(ui.almanac.as_ref().unwrap().about().is_err());
}

/// The report's window says before the report goes whether the game's
/// gamepad mapping goes with it, and shows its lines: the player's own is
/// sent, one that may have come with the game isn't, and one the almanac
/// would refuse can't be.
#[test]
fn the_almanac_report_shows_the_gamepad_mapping_it_sends() {
    use crate::almanac::{OwnPad, Program};
    use UiKey::*;
    let mapping = vec!["b=space Fire".to_string(), "start=escape Menu".to_string()];
    let open = |lines: Result<Vec<String>, String>, imported: bool| {
        let mut host = FakeHost::new();
        let pad = Some(OwnPad { lines, imported });
        host.almanac = Some(Program {
            pad,
            ..Program::default()
        });
        let mut ui = opened(&host);
        ui.open_almanac(true, &mut host);
        // Search, Rating, Year, Publisher, Notes, Gamepad.
        keys(&mut ui, &mut host, &[Down; 5]);
        (ui, host)
    };
    let sent = |ui: &ConfigUi| ui.almanac.as_ref().unwrap().pad_to_send();
    let lines = |ui: &ConfigUi| ConfigUi::almanac_lines(ui.almanac.as_ref().unwrap()).len();
    let (mut ui, mut host) = open(Ok(mapping.clone()), false);
    assert_eq!(sent(&ui), mapping);
    let closed = lines(&ui);
    keys(&mut ui, &mut host, &[Enter]);
    assert_eq!(lines(&ui), closed + 2, "Enter shows the lines");
    ui.draw(&mut Frame::new(640, 400));
    keys(&mut ui, &mut host, &[Right]);
    assert!(sent(&ui).is_empty());
    let (mut ui, mut host) = open(Ok(mapping.clone()), true);
    assert!(sent(&ui).is_empty(), "it came with the game");
    keys(&mut ui, &mut host, &[Left]);
    assert_eq!(sent(&ui), mapping);
    let (mut ui, mut host) = open(Err("its line 1: it is too long".to_string()), false);
    keys(&mut ui, &mut host, &[Right]);
    assert!(sent(&ui).is_empty());
    ui.draw(&mut Frame::new(320, 200));
}

/// The report's row for a speed range sends it only once the player has
/// said so, and there is none for the almanac's own.
#[test]
fn a_speed_range_is_sent_once_the_player_says_so() {
    use crate::almanac::{Program, range_of};
    use UiKey::*;
    let set = crate::timer::CpuSpeed::parse("auto 10000-60000").unwrap();
    let range = range_of(set);
    for (cycles, taken, offered) in [
        (set, None, true),
        (set, range, false),
        (crate::timer::CpuSpeed::default(), None, false),
    ] {
        let mut host = FakeHost::new();
        host.almanac = Some(Program {
            touch: None,
            taken_ranges: taken.into_iter().collect(),
            ..Program::default()
        });
        let mut ui = opened(&host);
        ui.settings.cycles = cycles;
        ui.open_almanac(true, &mut host);
        // Search, Rating, Year, Publisher, Notes, Speeds.
        keys(&mut ui, &mut host, &[Down; 5]);
        let sent = |ui: &ConfigUi| ui.almanac.as_ref().unwrap().range_to_send();
        assert_eq!(sent(&ui), None);
        keys(&mut ui, &mut host, &[Right]);
        assert_eq!(sent(&ui), range.filter(|_| offered));
        ui.draw(&mut Frame::new(320, 200));
    }
}

/// The report window has a row for the profile's touch settings, which are
/// sent unless the player says otherwise, or they came with the game.
#[test]
fn touch_settings_are_sent_unless_they_came_with_the_game() {
    use crate::almanac::Program;
    use crate::touch::{Direct, Touch};
    use UiKey::*;
    let own = Touch { direct: Some(Direct::On), hold: None };
    for imported in [false, true] {
        let mut host = FakeHost::new();
        host.almanac = Some(Program { touch: Some((own, imported)), ..Program::default() });
        let mut ui = opened(&host);
        ui.open_almanac(true, &mut host);
        // Search, Rating, Year, Publisher, Notes, Touch.
        keys(&mut ui, &mut host, &[Down; 5]);
        let sent = |ui: &ConfigUi| !ui.almanac.as_ref().unwrap().touch_to_send().is_empty();
        assert_eq!(sent(&ui), !imported);
        ui.draw(&mut Frame::new(320, 200));
        keys(&mut ui, &mut host, &[Right]);
        assert_eq!(sent(&ui), imported);
    }
}

/// A game's touch settings wait for a device that has a touchscreen, if a
/// start there finds the game again: by its file.
#[test]
fn a_fetched_game_s_touch_settings_wait_for_a_touchscreen() {
    use crate::almanac::{Candidate, Ratings, Recommendation, Source};
    use crate::touch::{Direct, Touch};
    let touch = Touch { direct: Some(Direct::On), hold: None };
    for hash_match in [true, false] {
        let candidate = Candidate {
            slug: "game".into(),
            name: "Game".into(),
            version: None,
            hash_match,
            ratings: Ratings::default(),
            recommendation: Some(Recommendation {
                source: Source::Consensus { reports: 1 },
                rating: Ratings::default(),
                settings: Vec::new(),
                notes: Vec::new(),
                launch: None,
                gamepad: None,
                speed_range: None,
                touch,
            }),
        };
        let mut host = FakeHost::new();
        let mut ui = opened(&host);
        ui.open_almanac(false, &mut host);
        ui.almanac.as_mut().unwrap().found(vec![candidate]);
        ui.key(UiKey::Enter, &mut host);
        assert_eq!(host.almanac_touches, Vec::from_iter(hash_match.then_some(touch)));
    }
}

/// A speed range that the player fetches is the almanac's, unless they had
/// set the same one before.
#[test]
fn a_fetched_speed_range_is_the_almanacs() {
    use crate::almanac::{Candidate, Ratings, Recommendation, Setting, Source, range_of};
    use crate::timer::CpuSpeed;
    let candidate = Candidate {
        slug: "keen-4".into(),
        name: "Keen 4".into(),
        version: None,
        hash_match: true,
        ratings: Ratings::default(),
        recommendation: Some(Recommendation {
            source: Source::Consensus { reports: 2 },
            rating: Ratings::default(),
            settings: vec![Setting {
                section: "emulator".into(),
                key: "cycles".into(),
                value: "auto 10000-60000".into(),
            }],
            notes: Vec::new(),
            launch: None,
            gamepad: None,
            speed_range: None,
            touch: Default::default(),
        }),
    };
    let set = CpuSpeed::parse("auto 10000-60000").unwrap();
    for (before, fetched) in [(CpuSpeed::default(), range_of(set)), (set, None)] {
        let mut host = FakeHost::new();
        let mut ui = opened(&host);
        ui.settings.cycles = before;
        ui.apply_almanac(&candidate, &mut host);
        assert_eq!(ui.settings.cycles, set);
        assert_eq!(host.fetched_ranges, Vec::from_iter(fetched));
    }
}

/// Enter on a game in *Fetch settings from Almanac* gives the profile
/// playing the game's launch when the almanac has a structured one, with
/// its settings, and says so; a custom one, which only has notes, isn't
/// given to it, and a game without settings still gives its launch.
#[test]
fn fetching_a_game_gives_its_profile_the_almanac_s_launch() {
    use crate::almanac::{Candidate, Ratings, Recommendation, Setting, Source, StoredLaunch};
    use crate::launch::Launch;
    let candidate = |settings: Vec<Setting>, launch: StoredLaunch| Candidate {
        slug: "enemy-infestation".into(),
        name: "Enemy Infestation".into(),
        version: None,
        hash_match: false,
        ratings: Ratings::default(),
        recommendation: Some(Recommendation {
            source: Source::Consensus { reports: 1 },
            rating: Ratings::default(),
            settings,
            notes: Vec::new(),
            launch: Some(launch),
            gamepad: Some(vec!["b=space Fire".to_string()]),
            speed_range: None,
            touch: Default::default(),
        }),
    };
    let memsize =
        || vec![Setting { section: "emulator".into(), key: "memsize".into(), value: "64".into() }];
    let structured = StoredLaunch {
        game: Some(r"C:\PROGRA~1\ENEMYI~1\EI.EXE".into()),
        installer: Some(r"D:\SETUP.EXE".into()),
        kind: Some("structured".into()),
        notes: None,
    };
    let expected = Launch {
        game: r"C:\PROGRA~1\ENEMYI~1\EI.EXE".into(),
        installer: Some(r"D:\SETUP.EXE".into()),
        ..Launch::default()
    };

    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.open_almanac(false, &mut host);
    ui.almanac.as_mut().unwrap().found(vec![candidate(memsize(), structured.clone())]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.launches, std::slice::from_ref(&expected));
    assert_eq!(host.almanac_pads, [[("b".to_string(), "space Fire".to_string())]]);
    assert_eq!(ui.settings.memsize, Some(64), "the settings are applied too");
    // Saving leaves out the almanac's settings a program started with, but
    // not those the player fetched to keep.
    assert_eq!(host.chosen, [("emulator", "memsize")]);
    let (text, error) = status(&ui);
    assert!(!error && text.contains("its profile starts EI.EXE"), "{text}");
    let both = "Applied 1 settings and the gamepad mapping for Enemy Infestation";
    assert!(text.starts_with(both), "{text}");

    // A custom launch says what the game needs, and gives no section.
    let custom = StoredLaunch {
        kind: Some("custom".into()),
        notes: Some("Start it from the CD's menu".into()),
        ..StoredLaunch::default()
    };
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.open_almanac(false, &mut host);
    ui.almanac.as_mut().unwrap().found(vec![candidate(memsize(), custom)]);
    ui.key(UiKey::Enter, &mut host);
    assert!(host.launches.is_empty());

    // No settings yet, but a launch: the profile still gets it.
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.open_almanac(false, &mut host);
    ui.almanac.as_mut().unwrap().found(vec![candidate(Vec::new(), structured)]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.launches, [expected]);

    // Nor a report of its settings, but a player's gamepad mapping.
    let mut mapped = candidate(Vec::new(), StoredLaunch::default());
    mapped.recommendation.as_mut().unwrap().source = Source::None;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.open_almanac(false, &mut host);
    ui.almanac.as_mut().unwrap().found(vec![mapped]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.almanac_pads.len(), 1);
    let lines = ConfigUi::almanac_lines(ui.almanac.as_ref().unwrap());
    let saved = "Enemy Infestation: the gamepad plays with its mapping".to_string();
    assert!(
        lines.contains(&super::almanac::Line::Note(saved)),
        "{lines:?}"
    );
}

/// The window on its Hotkeys page, with custom profiles kept in a folder
/// of this test's own.
fn hotkeys_ui(host: &FakeHost, settings: &Settings, test: &str) -> (ConfigUi, PathBuf) {
    let name = format!("rust-dos-hotkeys-page-{}-{}", test, std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let mut ui = ConfigUi::new();
    ui.open(settings, Some("/cfg/rust-dos.conf".into()), host);
    ui.hotkeys_page.dir = Some(dir.clone());
    ui.hotkeys_page.refresh();
    ui.show_page(Page::Hotkeys);
    (ui, dir)
}

fn combo(text: &str) -> crate::hotkeys::Combo {
    crate::hotkeys::Combo::parse(text).unwrap()
}

fn action_row(ui: &ConfigUi, action: crate::hotkeys::Action) -> usize {
    use hotkeys_page::HotkeyRow;
    let rows = ui.hotkey_rows();
    rows.iter().position(|&r| r == HotkeyRow::Action(action)).unwrap()
}

#[test]
fn the_hotkeys_page_rebinds_an_action_to_the_keys_pressed() {
    use crate::hotkeys::Action;
    use UiKey::*;
    let mut host = FakeHost::new();
    let (mut ui, dir) = hotkeys_ui(&host, &Settings::default(), "rebind");
    ui.select(action_row(&ui, Action::SaveState));
    ui.key(Enter, &mut host);
    assert!(ui.capturing_hotkey());
    // Typed text is no key to bind, and Esc ends the rebind.
    ui.text("x", &mut host);
    assert!(ui.capturing_hotkey());
    ui.hotkey_pressed(combo("Escape"), &mut host);
    assert!(!ui.capturing_hotkey());
    assert!(host.applied.is_empty());

    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("Shift+F5"), &mut host);
    assert!(!ui.capturing_hotkey());
    let keys_of = |ui: &ConfigUi, action| ui.settings.hotkeys.keys_of(action);
    assert_eq!(keys_of(&ui, Action::SaveState), [combo("Shift+F5")]);
    assert_eq!(host.applied.last().unwrap().hotkeys, ui.settings.hotkeys, "at once");
    assert_eq!(status(&ui), ("save_state is Shift+F5 now", false));
    assert!(ui.settings.hotkeys.is_own(Action::SaveState));

    // Ctrl+F5 is screenshot's: the window asks before taking it, and Esc
    // asks for other keys.
    ui.key(Insert, &mut host);
    ui.hotkey_pressed(combo("Ctrl+F5"), &mut host);
    assert!(ui.hotkeys_page.clash.is_some());
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    ui.key(Esc, &mut host);
    assert!(ui.capturing_hotkey());
    ui.hotkey_pressed(combo("Ctrl+F5"), &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(keys_of(&ui, Action::SaveState), [combo("Shift+F5"), combo("Ctrl+F5")]);
    assert_eq!(keys_of(&ui, Action::Screenshot), []);
    assert_eq!(ui.settings.hotkeys.resolve().1, Vec::<String>::new());

    // The text a letter's key types after it isn't the window's: an R
    // would reset the action, a Y answer the question for the user.
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("R"), &mut host);
    ui.text("r", &mut host);
    assert_eq!(keys_of(&ui, Action::SaveState), [combo("R")]);
    ui.select(action_row(&ui, Action::Pause));
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("R"), &mut host);
    assert!(ui.hotkeys_page.clash.is_some());
    ui.text("r", &mut host);
    assert!(ui.hotkeys_page.clash.is_some());
    // Text after another key, or after the next text, is the window's.
    ui.key(Esc, &mut host);
    assert!(ui.capturing_hotkey());
    ui.hotkey_pressed(combo("R"), &mut host);
    ui.text("x", &mut host);
    ui.text("y", &mut host);
    assert!(ui.hotkeys_page.clash.is_none());
    assert_eq!(keys_of(&ui, Action::Pause), [combo("R")]);
    // The keys as they were.
    ui.select(action_row(&ui, Action::SaveState));
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("Shift+F5"), &mut host);
    ui.key(Insert, &mut host);
    ui.hotkey_pressed(combo("Ctrl+F5"), &mut host);
    ui.select(action_row(&ui, Action::Pause));
    ui.key(Char('r'), &mut host);
    assert!(!ui.settings.hotkeys.is_own(Action::Pause));
    ui.select(action_row(&ui, Action::SaveState));
    assert_eq!(keys_of(&ui, Action::SaveState), [combo("Shift+F5"), combo("Ctrl+F5")]);

    // Del leaves it without a key, R gives it the profile's again.
    ui.key(Delete, &mut host);
    assert_eq!(keys_of(&ui, Action::SaveState), []);
    ui.key(Char('r'), &mut host);
    assert!(!ui.settings.hotkeys.is_own(Action::SaveState));
    assert_eq!(keys_of(&ui, Action::SaveState), [combo("Ctrl+F1")]);
    // F2 saves the lines with the window's other settings.
    ui.key(Save, &mut host);
    let saved = &host.saved.last().unwrap().hotkeys;
    assert_eq!(saved.keys_of(Action::Screenshot), []);
    assert!(saved.is_own(Action::Screenshot));
    // Reset every key.
    ui.select(2);
    ui.key(Enter, &mut host);
    assert_eq!(ui.settings.hotkeys, crate::hotkeys::HotkeySettings::default());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rebind_never_leaves_the_window_without_a_way_to_open_it() {
    use crate::hotkeys::Action;
    use UiKey::*;
    let mut host = FakeHost::new();
    let settings = Settings { mouse_menu_hold: false, ..Settings::default() };
    let (mut ui, dir) = hotkeys_ui(&host, &settings, "lockout");
    let window = action_row(&ui, Action::SettingsWindow);
    let keys_of = |ui: &ConfigUi| ui.settings.hotkeys.keys_of(Action::SettingsWindow);
    ui.select(window);
    // A key the window moves or types with would close it instead.
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("Up"), &mut host);
    assert!(ui.capturing_hotkey());
    assert!(status(&ui).1);
    ui.hotkey_pressed(combo("Ctrl+Shift+F10"), &mut host);
    assert_eq!(keys_of(&ui), [combo("Ctrl+Shift+F10")]);
    // Clearing its key, or giving it to another action, is refused.
    ui.key(Delete, &mut host);
    assert!(status(&ui).1);
    assert_eq!(keys_of(&ui), [combo("Ctrl+Shift+F10")]);
    ui.select(action_row(&ui, Action::Pause));
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("Ctrl+Shift+F10"), &mut host);
    ui.key(Enter, &mut host);
    assert!(status(&ui).1);
    assert_eq!(keys_of(&ui), [combo("Ctrl+Shift+F10")]);
    // With the right button's hold on, the window opens without a key.
    ui.settings.mouse_menu_hold = true;
    ui.select(window);
    ui.key(Delete, &mut host);
    assert_eq!(keys_of(&ui), []);
    // Then the hold stays on.
    ui.show_page(Page::Emulator);
    let hold = ui.items().iter().position(|&i| i == Item::MouseMenuHold).unwrap();
    ui.select(hold);
    ui.key(Left, &mut host);
    assert!(ui.settings.mouse_menu_hold);
    assert!(status(&ui).1);
    // A custom profile's file edited by hand can't give the window a key
    // it moves with either.
    let custom = crate::hotkeys::CustomProfile::parse(
        "hand",
        "profile=rust-dos\nsettings_window=Up\n",
    )
    .unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hand.conf"), custom.text()).unwrap();
    ui.show_page(Page::Hotkeys);
    ui.hotkeys_page.refresh();
    ui.key(Left, &mut host);
    assert!(status(&ui).1);
    assert_eq!(keys_of(&ui), []);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_hotkeys_page_saves_and_loads_custom_profiles() {
    use crate::hotkeys::Action;
    use UiKey::*;
    use hotkeys_page::HotkeyRow;
    let mut host = FakeHost::new();
    let (mut ui, dir) = hotkeys_ui(&host, &Settings::default(), "custom");
    let keys_of = |ui: &ConfigUi| ui.settings.hotkeys.keys_of(Action::SaveState);
    ui.select(action_row(&ui, Action::SaveState));
    ui.key(Enter, &mut host);
    ui.hotkey_pressed(combo("Ctrl+Shift+F9"), &mut host);
    let row = |ui: &ConfigUi, r| ui.hotkey_rows().iter().position(|&x| x == r).unwrap();
    ui.select(row(&ui, HotkeyRow::SaveAs));
    ui.key(Enter, &mut host);
    ui.text("../up", &mut host);
    ui.key(Enter, &mut host);
    assert!(status(&ui).1, "not a name");
    keys(&mut ui, &mut host, &[Backspace, Backspace, Backspace, Backspace, Backspace]);
    ui.text("Mine", &mut host);
    ui.key(Enter, &mut host);
    assert!(dir.join("Mine.conf").is_file());
    assert_eq!(ui.hotkey_profile_text(), "Mine (custom)");

    // Back to the profile's keys, then the custom profile from the list.
    ui.select(row(&ui, HotkeyRow::ResetAll));
    ui.key(Enter, &mut host);
    assert_eq!(ui.hotkey_profile_text(), "Rust-DOS");
    ui.select(0);
    ui.key(Enter, &mut host);
    let popup = ui.popup.as_ref().unwrap();
    assert_eq!(popup.labels.as_ref().unwrap().last().unwrap(), "Mine (custom)");
    ui.key(End, &mut host);
    ui.key(Enter, &mut host);
    assert_eq!(keys_of(&ui), [combo("Ctrl+Shift+F9")]);
    assert_eq!(host.applied.last().unwrap().hotkeys, ui.settings.hotkeys);

    // A window opened later finds it, and Left from the first profile
    // goes round to it.
    let (mut again, _) = hotkeys_ui(&host, &Settings::default(), "custom-again");
    again.hotkeys_page.dir = Some(dir.clone());
    again.hotkeys_page.refresh();
    again.key(Left, &mut host);
    assert_eq!(keys_of(&again), [combo("Ctrl+Shift+F9")]);
    // A built-in profile picked keeps the changed keys.
    again.key(Right, &mut host);
    assert_eq!(again.hotkey_profile_text(), "Rust-DOS, 1 key changed");
    again.key(Left, &mut host);
    assert_eq!(again.hotkey_profile_text(), "Mine (custom)");
    // Del on it deletes its file, once confirmed; the keys stay.
    again.key(Delete, &mut host);
    again.key(Enter, &mut host);
    assert!(!dir.join("Mine.conf").exists());
    assert!(again.hotkeys_page.custom.is_empty());
    assert_eq!(keys_of(&again), [combo("Ctrl+Shift+F9")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_hotkeys_page_draws_and_clicks() {
    use crate::hotkeys::Action;
    use UiKey::*;
    let mut host = FakeHost::new();
    let (mut ui, dir) = hotkeys_ui(&host, &Settings::default(), "click");
    // The profile is picked here, and no longer on the Emulator page.
    assert!(!Page::Emulator.items().contains(&Item::HotkeyProfile));
    assert_eq!(ui.help_topic(), Some("hotkeys"));
    let mut frame = Frame::new(640, 400);
    let layout = Layout::for_frame(640, 400);
    let mut click = |ui: &mut ConfigUi, host: &mut FakeHost, target: &dyn Fn(&Target) -> bool| {
        ui.draw(&mut frame);
        let h = ui.hits.iter().find(|h| target(&h.target)).expect("a target");
        let x = (layout.x + h.col * 8 + 4) as i32;
        let y = (layout.y + h.row * layout.cell_h + 4) as i32;
        ui.click(x, y, host);
    };
    // A click on an action's keys rebinds it.
    let row = action_row(&ui, Action::SaveState);
    ui.select(row);
    click(&mut ui, &mut host, &|t| matches!(t, Target::Button(i) if *i == row));
    assert!(ui.capturing_hotkey());
    // Tabs don't leave a rebind; the hint's Esc ends it.
    click(&mut ui, &mut host, &|t| matches!(t, Target::Tab(Page::Sound)));
    assert_eq!(ui.page, Page::Hotkeys);
    click(&mut ui, &mut host, &|t| matches!(t, Target::Key(UiKey::Esc)));
    assert!(!ui.capturing_hotkey());
    // The profile's arrow steps to the next one.
    ui.select(0);
    click(&mut ui, &mut host, &|t| matches!(t, Target::Step(0, 1)));
    assert_eq!(ui.settings.hotkeys.profile, crate::hotkeys::Profile::Pcsx2);
    for (width, height) in [(640, 400), (400, 300), (320, 200)] {
        let mut frame = Frame::new(width, height);
        ui.draw(&mut frame);
        ui.key(Enter, &mut host);
        ui.draw(&mut frame);
        ui.key(Esc, &mut host);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A group of shortcuts a setup made: a program, then a document.
fn installed_group(name: &str) -> crate::win32::installed::InstalledGroup {
    use crate::win32::installed::{InstalledGroup, InstalledItem};
    let item = |title: &str, path: &str, program: bool| InstalledItem {
        title: title.to_string(),
        path: path.to_string(),
        program,
        ..Default::default()
    };
    InstalledGroup {
        name: name.to_string(),
        items: vec![
            item("The Game", "D:\\GAME\\GAME.EXE", true),
            item("Read Me", "C:\\GAME\\README.TXT", false),
        ],
        place: String::new(),
    }
}

/// After a setup, the window opens at what it installed and offers to
/// add its program to the games, its document left out; Enter adds it,
/// and the new profile is selected.
#[test]
fn after_a_setup_the_window_offers_its_program_as_a_game() {
    let mut host = FakeHost::new();
    // An install of another run, on another C:, has a group of the name.
    let mut remembered = installed_group("Vendor");
    remembered.place = "~\\old".to_string();
    host.installed = vec![
        installed_group("Other"),
        installed_group("Vendor"),
        remembered,
    ];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    assert_eq!(ui.page, Page::Games);
    assert_eq!(host.remembered, 1, "the install is remembered");
    let suggest = ui.suggest.as_ref().expect("the window offers the program");
    let titles: Vec<&str> = suggest.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["The Game"]);
    // Only the group the setup added opens.
    assert_eq!(ui.installed_open, ["Vendor|"]);
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.suggest.is_none());
    assert_eq!(host.added, ["The Game"]);
    assert_eq!(
        ui.games.get(ui.row).map(|g| g.id.as_str()),
        Some("the game")
    );
    assert_eq!(status(&ui), ("The Game is in your games", false));
}

/// A setup's shortcut that opens a document in Windows' own viewer (a
/// Read Me in Notepad, a help in WinHelp) isn't offered as the game,
/// whichever comes first; the list still has it.
#[test]
fn the_offer_leaves_out_a_document_in_a_viewer() {
    use crate::win32::installed::InstalledItem;
    let mut host = FakeHost::new();
    let mut group = installed_group("Vendor");
    let viewer = |title: &str, path: &str, arguments: &str| InstalledItem {
        title: title.to_string(),
        path: path.to_string(),
        arguments: arguments.to_string(),
        program: true,
        ..Default::default()
    };
    group.items.insert(
        0,
        viewer("Help", "C:\\WINDOWS\\WINHELP.EXE", "C:\\GAME\\GAME.HLP"),
    );
    group
        .items
        .insert(1, viewer("Notes", "C:\\WINDOWS\\notepad.exe", "README.TXT"));
    group
        .items
        .push(viewer("Notepad", "C:\\WINDOWS\\NOTEPAD.EXE", ""));
    host.installed = vec![group];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    let suggest = ui.suggest.as_ref().expect("the window offers the game");
    let titles: Vec<&str> = suggest.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        titles,
        ["The Game", "Notepad"],
        "a viewer with no document stays"
    );
}

/// The window reads what Windows setups installed when the Games page
/// shows, once a time it opens: not on another page, and again after a
/// setup added to it.
#[test]
fn the_installed_programs_are_read_when_the_games_page_shows() {
    let mut host = FakeHost::new();
    let mut ui = ConfigUi::new();
    ui.page = Page::Emulator;
    ui.open(&Settings::default(), None, &host);
    ui.read_installed(&mut host);
    assert_eq!(host.refreshed, 0, "not on the Emulator page");
    ui.show_page(Page::Display);
    while ui.page != Page::Games {
        ui.key(UiKey::BackTab, &mut host);
    }
    assert_eq!(host.refreshed, 1, "read as the Games page shows");
    ui.key(UiKey::Down, &mut host);
    ui.key(UiKey::Tab, &mut host);
    ui.key(UiKey::BackTab, &mut host);
    assert_eq!(host.refreshed, 1, "once while the window is open");
    ui.show_installed(&mut host, &[]);
    assert_eq!(host.refreshed, 2, "again after a setup");
    ui.close();
    ui.open(&Settings::default(), None, &host);
    ui.read_installed(&mut host);
    assert_eq!(host.refreshed, 3, "again when the window opens on it");
}

/// Esc at the offer adds nothing and leaves the list.
#[test]
fn esc_at_the_offer_adds_no_game() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("Vendor")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    ui.key(UiKey::Esc, &mut host);
    assert!(ui.suggest.is_none());
    assert!(host.added.is_empty());
    assert!(ui.is_open(), "Esc leaves the offer, not the window");
}

/// WIN opens every group, its first program selected: Enter starts it
/// and closes the window, A adds it to the games; Enter on a group
/// closes it. Nothing is remembered and nothing offered.
#[test]
fn win_lists_every_group_to_start_or_add() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("One"), installed_group("Two")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &[]);
    assert!(ui.suggest.is_none());
    assert_eq!(host.remembered, 0);
    assert_eq!(ui.installed_open, ["One|", "Two|"]);
    ui.key(UiKey::Char('a'), &mut host);
    assert_eq!(host.added, ["The Game"]);
    ui.show_installed(&mut host, &[]);
    ui.key(UiKey::Up, &mut host);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.installed_open, ["Two|"], "Enter on a group closes it");
    ui.show_installed(&mut host, &[]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.started, ["The Game"]);
    assert!(!ui.is_open(), "the window closes for the program");
}

/// WIN with nothing installed says so.
#[test]
fn win_with_nothing_installed_says_so() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &[]);
    assert_eq!(status(&ui).0, "No Windows setup has installed programs yet");
}

/// A setup run again offers its program again; Enter then selects the
/// game made the first time, which the host finds, instead of a second.
#[test]
fn a_program_added_already_is_not_added_twice() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("Vendor")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    ui.key(UiKey::Enter, &mut host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.added, ["The Game"]);
    assert_eq!(
        ui.games.get(ui.row).map(|g| g.id.as_str()),
        Some("the game")
    );
    assert_eq!(status(&ui), ("The Game is in your games already", false));
}

/// The groups a setup added match the list's whatever their case, and
/// the offer goes with the window when it closes.
#[test]
fn the_offer_matches_its_groups_in_any_case_and_closes_with_the_window() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("Vendor")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["VENDOR".to_string()]);
    assert_eq!(ui.installed_open, ["Vendor|"]);
    assert!(ui.suggest.is_some());
    ui.close();
    assert!(ui.suggest.is_none(), "not shown again at the next opening");
}

/// Enter or A on a document starts nothing and makes no game.
#[test]
fn a_document_is_neither_started_nor_added() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("One")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &[]);
    ui.key(UiKey::Down, &mut host);
    for key in [UiKey::Enter, UiKey::Char('a'), UiKey::Insert] {
        ui.key(key, &mut host);
        assert_eq!(status(&ui), ("Read Me is a document, not a program", true));
    }
    assert!(host.started.is_empty() && host.added.is_empty());
    assert!(ui.is_open());
}

/// Without a configuration file no profile can be made: the window
/// opens at the setup's group and offers nothing.
#[test]
fn without_a_configuration_file_nothing_is_offered() {
    let mut host = FakeHost::new();
    host.no_config = true;
    host.installed = vec![installed_group("Vendor")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    assert_eq!(ui.page, Page::Games);
    assert!(ui.suggest.is_none());
}

/// The offer has the game first, the setup's own shortcuts after it.
#[test]
fn the_offer_puts_the_setup_s_own_shortcuts_last() {
    use crate::win32::installed::InstalledItem;
    let mut host = FakeHost::new();
    let mut group = installed_group("Vendor");
    let uninstall = InstalledItem {
        title: "Uninstall The Game".to_string(),
        path: "C:\\GAME\\UNINST.EXE".to_string(),
        program: true,
        ..Default::default()
    };
    group.items.insert(0, uninstall);
    host.installed = vec![group];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    let titles: Vec<&str> = ui
        .suggest
        .as_ref()
        .unwrap()
        .items
        .iter()
        .map(|i| i.title.as_str())
        .collect();
    assert_eq!(titles, ["The Game", "Uninstall The Game"]);
}

/// An install of another run, on another C:, isn't started from the
/// list (it would leave its C: mounted): its profile launches it.
#[test]
fn an_install_on_another_c_is_launched_from_its_profile() {
    let mut host = FakeHost::new();
    let mut group = installed_group("Vendor");
    group.place = "~\\old".to_string();
    group.items[0].drives = vec![MountSpec {
        drive: 2,
        path: "/old".into(),
        opts: MountOptions::default(),
    }];
    host.installed = vec![group];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &[]);
    let keys: Vec<&str> = ui.installed_hints().iter().map(|h| h.1).collect();
    assert_eq!(keys, ["Add to games", "Page", "Close"]);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(
        status(&ui),
        (
            "The Game needs its own settings or drives. Press A to add it to Games.",
            true
        )
    );
    assert!(host.started.is_empty());
    ui.key(UiKey::Char('a'), &mut host);
    assert_eq!(host.added, ["The Game"]);
}

/// A tab clicked while the offer is open leaves the page as it is, and
/// the offer's own keys still work.
#[test]
fn a_click_off_the_offer_s_keys_keeps_its_page() {
    let mut host = FakeHost::new();
    host.installed = vec![installed_group("Vendor")];
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &["Vendor".to_string()]);
    let mut frame = Frame::new(640, 400);
    let layout = Layout::for_frame(640, 400);
    let mut at = |ui: &mut ConfigUi, target: fn(&Target) -> bool| {
        ui.draw(&mut frame);
        let h = ui.hits.iter().find(|h| target(&h.target)).unwrap();
        let x = layout.x + h.col * 8 + 4;
        (x as i32, (layout.y + h.row * layout.cell_h + 4) as i32)
    };
    let (x, y) = at(&mut ui, |t| matches!(t, Target::Tab(Page::Drives)));
    ui.click(x, y, &mut host);
    assert_eq!(ui.page, Page::Games);
    assert!(ui.suggest.is_some());
    let (x, y) = at(&mut ui, |t| matches!(t, Target::Key(UiKey::Enter)));
    ui.click(x, y, &mut host);
    assert_eq!(host.added, ["The Game"]);
    assert_eq!(ui.games.get(ui.row).map(|g| g.id.as_str()), Some("the game"));
}

/// WIN with nothing installed selects a row the page has.
#[test]
fn win_with_nothing_installed_selects_a_row_there_is() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_installed(&mut host, &[]);
    assert!(ui.row < ui.row_count());
}

/// Poll the window until the host's work for the disc images is done.
fn disc_settled(ui: &mut ConfigUi, host: &mut FakeHost) {
    for _ in 0..5000 {
        ui.poll(host);
        if ui.disc_game.as_ref().is_none_or(|v| v.asking.is_none()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("making the profile didn't end");
}

/// What the view of the disc images shows, a line a row.
fn disc_screen(ui: &mut ConfigUi) -> String {
    let mut g = Grid::new(76, 23);
    ui.draw_disc_game(&mut g, 3..19);
    (0..g.rows)
        .map(|r| {
            (0..g.cols)
                .map(|c| g.cell(c, r) as char)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The profile of Enemy Infestation, as the host makes it with
/// `installer` of AUTO.EXE and SETUP.EXE.
fn enemy_infestation(installer: &str) -> DiscGame {
    DiscGame {
        name: "Enemy Infestation".into(),
        discs: vec!["/games/Enemy Infestation (1998)/EI.iso".into()],
        installers: vec!["D:\\AUTO.EXE".into(), "D:\\SETUP.EXE".into()],
        installer: Some(installer.into()),
        slug: Some("enemy-infestation".into()),
        files: vec![crate::make_config::File {
            path: "/library/games/enemy-infestation.conf".into(),
            text: format!("[autoexec]\n{}\n", installer),
        }],
        c_folder: Some("/games/Enemy Infestation (1998)/installed".into()),
        notes: vec![format!(
            "The game's program isn't known yet, so the profile runs {}",
            installer
        )],
    }
}

#[test]
fn a_game_s_profile_is_made_from_the_folder_with_its_cd_images() {
    use UiKey::*;
    // A host that doesn't make them has no row for it.
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    assert_eq!(ui.row_count(), 2, "a new game and an imported one");
    host.disc_games = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    assert_eq!(ui.row_count(), 4, "and one from CD images or an installer file");

    // The CD images' row picks a folder; an image in it stands for it.
    keys(&mut ui, &mut host, &[End, Up, Enter]);
    let (browser, pick) = ui.browser.as_ref().expect("the file picker is open");
    assert_eq!(*pick, Pick::DiscFolder);
    assert!(browser.pick_dirs);
    let dir = std::env::temp_dir()
        .join(format!("rust-dos-ui-disc-{}", std::process::id()))
        .join("Enemy Infestation (1998)");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("EI.iso"), b"").unwrap();
    let mut browser = browser::Browser::new("t", &dir, true, crate::make_config::DISC_EXTENSIONS);
    let image = (0..browser.rows())
        .find(|&i| matches!(browser.row(i), Some(browser::Row::Entry(e)) if e.name == "EI.iso"))
        .expect("the image is listed");
    browser.select(image);
    ui.browser = Some((browser, Pick::DiscFolder));
    host.disc_answers = vec![
        DiscAnswer::Made(enemy_infestation("D:\\AUTO.EXE")),
        DiscAnswer::Made(enemy_infestation("D:\\SETUP.EXE")),
    ];
    ui.key(Enter, &mut host);
    assert!(ui.browser.is_none());
    let asked = std::fs::canonicalize(&host.disc_requests[0].dir).unwrap();
    assert_eq!(asked, std::fs::canonicalize(&dir).unwrap());
    assert_eq!(
        host.disc_requests[0],
        DiscRequest {
            dir: host.disc_requests[0].dir.clone(),
            ..DiscRequest::default()
        }
    );
    disc_settled(&mut ui, &mut host);
    let shown = disc_screen(&mut ui);
    assert!(shown.contains("Enemy Infestation"), "{shown}");
    assert!(
        shown.contains("D:\\AUTO.EXE") && shown.contains("2 on the disc"),
        "{shown}"
    );
    assert!(
        shown.contains("almanac.rust-dos.com/games/enemy-infestation"),
        "{shown}"
    );
    assert!(
        shown.contains("isn't known yet, so the profile runs D:\\AUTO.EXE"),
        "{shown}"
    );
    assert!(shown.contains("[ Create ]"), "{shown}");
    assert_eq!(ui.disc_game.as_ref().unwrap().focus, DiscRow::Create);

    // Right on the installer asks for the next, for the almanac's game
    // found, without searching again.
    keys(&mut ui, &mut host, &[Up, Right]);
    assert_eq!(
        host.disc_requests[1],
        DiscRequest {
            dir: host.disc_requests[0].dir.clone(),
            slug: Some("enemy-infestation".into()),
            installer: Some("D:\\SETUP.EXE".into()),
            offline: false,
        }
    );
    disc_settled(&mut ui, &mut host);
    assert!(disc_screen(&mut ui).contains("D:\\SETUP.EXE"));

    // Create writes the profile made last, which the page lists and
    // selects.
    assert!(host.disc_added.is_empty());
    keys(&mut ui, &mut host, &[Down, Enter]);
    assert_eq!(host.disc_added, [enemy_infestation("D:\\SETUP.EXE")]);
    assert!(ui.disc_game.is_none());
    assert_eq!(ui.games.len(), 1);
    assert_eq!((ui.row, ui.games[0].id.as_str()), (0, "enemy-infestation"));
    assert_eq!(
        status(&ui),
        ("Enemy Infestation has its profile. Enter starts it.", false)
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_name_the_almanac_has_several_games_of_is_picked_or_left() {
    use UiKey::*;
    let mut host = FakeHost::new();
    host.disc_games = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    let game = |slug: &str, name: &str, year| crate::almanac::GameSummary {
        slug: slug.into(),
        name: name.into(),
        year,
        rating: Default::default(),
    };
    let several = DiscAnswer::Several(vec![
        game("outlaws", "Outlaws", Some(1997)),
        game(
            "outlaws-handful",
            "Outlaws: A Handful of Missions",
            Some(1998),
        ),
    ]);
    host.disc_answers = vec![
        several.clone(),
        DiscAnswer::Made(enemy_infestation("D:\\AUTO.EXE")),
    ];
    ui.open_disc_game("/games/Outlaws".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    let shown = disc_screen(&mut ui);
    assert!(shown.contains("several games of this name"), "{shown}");
    assert!(
        shown.contains("Outlaws (1997)") && shown.contains("Outlaws: A Handful of Missions (1998)"),
        "{shown}"
    );
    assert!(
        shown.contains("None of these") && !shown.contains("[ Create ]"),
        "{shown}"
    );
    // Nothing to create until one is picked.
    keys(&mut ui, &mut host, &[Down, Down, Down]);
    assert_eq!(ui.disc_game.as_ref().unwrap().focus, DiscRow::Cancel);
    keys(&mut ui, &mut host, &[Down, Down, Enter]);
    assert_eq!(
        host.disc_requests[1].slug.as_deref(),
        Some("outlaws-handful")
    );
    assert!(!host.disc_requests[1].offline);
    disc_settled(&mut ui, &mut host);
    assert!(disc_screen(&mut ui).contains("[ Create ]"));

    // None of these: Rust-DOS's own settings, the almanac asked nothing.
    host.disc_answers = vec![several, DiscAnswer::Made(enemy_infestation("D:\\AUTO.EXE"))];
    ui.key(Esc, &mut host);
    assert!(ui.disc_game.is_none() && host.disc_added.is_empty());
    ui.open_disc_game("/games/Outlaws".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    keys(&mut ui, &mut host, &[Down, Down, Enter]);
    let request = host.disc_requests.last().unwrap();
    assert!(request.offline && request.slug.is_none(), "{request:?}");
}

#[test]
fn a_long_disc_game_list_shows_the_selected_slug_and_local_choice() {
    use UiKey::*;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    let games = (0..30)
        .map(|i| crate::almanac::GameSummary {
            slug: format!("outlaws-{i}"),
            name: "Outlaws".into(),
            year: Some(1997),
            rating: Default::default(),
        })
        .collect();
    host.disc_answers = vec![
        DiscAnswer::Several(games),
        DiscAnswer::Made(enemy_infestation("D:\\AUTO.EXE")),
    ];
    ui.open_disc_game("/games/Outlaws".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    keys(&mut ui, &mut host, &[Up, Up]);
    assert!(disc_screen(&mut ui).contains("None of these"));
    ui.key(Up, &mut host);
    assert!(disc_screen(&mut ui).contains("Outlaws (1997)  [outlaws-29]"));
    ui.key(Enter, &mut host);
    assert_eq!(
        host.disc_requests.last().unwrap().slug.as_deref(),
        Some("outlaws-29")
    );
    disc_settled(&mut ui, &mut host);
}

#[test]
fn a_failed_lookup_allows_local_settings() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    host.disc_answers = vec![
        DiscAnswer::LookupFailed("Network unavailable".into()),
        DiscAnswer::Made(enemy_infestation("D:\\AUTO.EXE")),
    ];
    ui.open_disc_game("/games/Game".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    let shown = disc_screen(&mut ui);
    assert!(shown.contains("Network unavailable") && shown.contains("[ Use local settings ]"));
    ui.key(UiKey::Enter, &mut host);
    assert!(host.disc_requests[1].offline);
    disc_settled(&mut ui, &mut host);
    let shown = disc_screen(&mut ui);
    assert!(shown.contains("[ Create ]"), "{shown}");
}

#[test]
fn a_folder_with_a_profile_selects_it_in_games_without_writing() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    for id in ["other", "mine"] {
        host.games.push(GameEntry {
            id: id.into(),
            name: id.into(),
            command: String::new(),
        });
    }
    host.disc_answers = vec![DiscAnswer::Existing("mine".into())];
    ui.open_disc_game("/games/Game".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    assert!(ui.disc_game.is_none() && host.disc_added.is_empty());
    assert_eq!(ui.games[ui.row].id, "mine");
    assert!(status(&ui).0.contains("F2"));
}

#[test]
fn a_disc_preview_never_overwrites_a_profile_created_in_the_meantime() {
    use std::fs;
    let mut profile = enemy_infestation("D:\\AUTO.EXE");
    let dir = crate::test_dir::path("competing-previews");
    let path = dir.join("new.conf");
    profile.files[0].path = path.clone();
    profile.c_folder = None;
    let mut other = profile.clone();
    other.files[0].text = "first writer".into();
    assert_eq!(other.save().unwrap(), "new");
    let error = profile.save().unwrap_err();
    assert!(error.contains("Games list"), "{error}");
    assert_eq!(fs::read_to_string(path).unwrap(), "first writer");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn a_folder_without_a_profile_to_make_says_why() {
    use UiKey::*;
    let mut host = FakeHost::new();
    host.disc_games = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    host.disc_answers = vec![DiscAnswer::Failed("/games/Empty has no disc images".into())];
    ui.open_disc_game("/games/Empty".into(), &mut host);
    disc_settled(&mut ui, &mut host);
    let shown = disc_screen(&mut ui);
    assert!(
        shown.contains("has no disc images") && !shown.contains("[ Create ]"),
        "{shown}"
    );
    ui.key(Enter, &mut host);
    assert!(
        ui.disc_game.is_none() && host.disc_added.is_empty(),
        "Enter on Cancel closes it"
    );

    // A host that can't make them says so at once.
    let mut ui = opened(&host);
    host.disc_answers.clear();
    ui.open_disc_game("/games/Empty".into(), &mut host);
    assert!(ui.disc_game.as_ref().unwrap().asking.is_none());
    assert!(disc_screen(&mut ui).contains("no answer"));
}

/// A row that named the wrong line of the file would say that the game
/// has a value it hasn't, and R would change another setting.
#[test]
fn each_row_names_the_settings_it_changes() {
    let start = Settings::default();
    let drives = FakeHost::new().drives;
    let frontend = ConfigUi::new().frontend;
    let mut rows: Vec<Item> = PAGES.iter().flat_map(|p| p.items().iter().copied()).collect();
    rows.extend([Item::SbBase, Item::SbIrq, Item::SbDma, Item::SbHdma]);
    rows.extend([Item::GusBase, Item::GusIrq, Item::GusDma]);
    let mut wrong = Vec::new();
    for item in rows {
        for (section, key) in item.keys() {
            let line = format!("[{section}]\n{key}=1\n");
            assert_eq!(crate::config::set_keys(&line), [(section, key)], "{item:?}");
        }
        let mut values = item.choices(&start, &drives, frontend);
        for dir in [-1, 1] {
            let mut stepped = start.clone();
            item.step(&mut stepped, dir, &drives, frontend);
            values.push(stepped);
        }
        for text in ["1", "20", "3000", "x.y", "02:00:00:00:00:01"] {
            let mut typed = start.clone();
            if item.input() == Input::Text && item.set_text(&mut typed, text).is_ok() {
                values.push(typed);
            }
        }
        for value in values.into_iter().filter(|v| *v != start) {
            let changed = crate::config::changed_keys(&start, &value, None);
            let back = crate::config::with_keys_of(&value, &start, &item.keys(), None);
            if back != start {
                wrong.push(format!("{item:?}: {:?}, changes {changed:?}", item.keys()));
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A row changed tells the host each of its settings, the ones whose value
/// stayed too: a Voodoo Graphics with more memory is a Voodoo Graphics
/// still, whatever card the player's own settings have.
#[test]
fn a_changed_row_names_all_its_settings_to_the_host() {
    use crate::voodoo::Board;
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.settings.voodoo.enabled = true;
    ui.settings.voodoo.board = Board::Standard;
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::VoodooMemory).unwrap();
    ui.key(UiKey::Right, &mut host);
    assert_eq!(ui.settings.voodoo.board, Board::Max);
    assert_eq!(host.chosen, Item::VoodooMemory.keys());
}

/// The layers of a game whose profile has `text`, over a configuration
/// with `base`.
fn layer(base: &str, text: &str) -> (Settings, crate::games::ProfileLayer) {
    let text = format!("[game]\nname=Keen\n{text}\n[autoexec]\nKEEN\n");
    let base = crate::config::parse(base, std::path::Path::new("/"), None);
    let base = Settings::from_config(&base);
    let dir = std::path::Path::new("/cfg/games");
    let prepared = crate::games::prepare("keen", &base, &text, dir, None).unwrap();
    let game = crate::games::ActiveGame {
        to_name: Vec::new(),
        id: "keen".into(),
        name: prepared.name,
        base,
        below: prepared.base,
        saved: prepared.settings.clone(),
        replaced: Vec::new(),
        programs_before: 0,
        input: None,
        pad: None,
        choose_after: false,
        installs: false,
        saves_lock: None,
        lan: None,
    };
    (prepared.settings, game.layer(&text))
}

/// Opened on the Emulator page while a game with the profile `text` plays.
fn playing(host: &mut FakeHost, base: &str, text: &str) -> ConfigUi {
    let (settings, layer) = layer(base, text);
    host.launched.push("keen".into());
    host.layer = Some(layer);
    let mut ui = ConfigUi::new();
    ui.open(&settings, Some("/cfg/games/keen.conf".into()), host);
    ui.show_page(Page::Emulator);
    ui
}

#[test]
fn rows_say_whether_the_game_or_the_configuration_sets_them() {
    use super::origin::Origin;
    let mut host = FakeHost::new();
    // EMS has a line with the value the configuration has too.
    let profile = "[emulator]\ncycles=10000\nems=true\n";
    let mut ui = playing(&mut host, "[emulator]\ncycles=3000\numb=false\n", profile);
    let rows = [Item::Cycles, Item::Ems, Item::Umb, Item::Autoexec];
    let expected = [Origin::Game, Origin::Game, Origin::Main, Origin::Main];
    assert_eq!(ui.origins(&rows), expected);

    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    let note = ui.origin_note().unwrap();
    assert!(note.starts_with("This game's value. Main configuration: 3000"), "{note}");
    ui.row = ui.items().iter().position(|&i| i == Item::Umb).unwrap();
    assert_eq!(ui.origin_note(), None);
    ui.key(UiKey::Right, &mut host);
    assert_eq!(ui.origins(&rows)[2], Origin::Unsaved);

    let row = |g: &Grid, r: usize| (0..g.cols).map(|c| g.cell(c, r) as char).collect::<String>();
    let mut g = Grid::new(76, 8);
    g.text(27, 0, "10000", super::draw::BRIGHT);
    // A long value keeps its end: the word has no room.
    g.text(27, 1, &"x".repeat(33), super::draw::BRIGHT);
    ui.scroll = 0;
    ui.draw_origins(&mut g, 0..4, &[Item::Cycles, Item::Ems, Item::Umb, Item::Autoexec], (27, 62));
    assert!(row(&g, 0)[27..62].ends_with("this game"), "{}", row(&g, 0));
    assert!(!row(&g, 1).contains("this"), "{}", row(&g, 1));
    assert!(row(&g, 2).contains("not saved"), "{}", row(&g, 2));
    assert_eq!(row(&g, 3).trim(), "");

    // No game plays: nothing is marked, changes included.
    let ui = opened(&FakeHost::new());
    assert_eq!(ui.origins(&rows), [Origin::Main; 4]);
}

#[test]
fn r_leaves_a_setting_to_the_configuration_again() {
    use super::origin::Origin;
    const CYCLES: crate::config::SettingKey = ("emulator", "cycles");
    let base = "[emulator]\ncycles=3000\n";
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, base, "[emulator]\ncycles=10000\nems=false\n");
    let origin = |ui: &ConfigUi| ui.origins(&[Item::Cycles])[0];
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();

    ui.key(UiKey::Char('r'), &mut host);
    assert_eq!(ui.settings.cycles, crate::timer::CpuSpeed::Fixed(3000));
    assert!(!ui.settings.ems, "the other settings stay the game's");
    assert_eq!(origin(&ui), Origin::Unsaved);
    // Closed and opened again before it is saved.
    let settings = ui.settings.clone();
    ui.close();
    ui.open(&settings, Some("/cfg/games/keen.conf".into()), &host);
    host.layer = Some(layer(base, "[emulator]\nems=false\n").1);
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.inherited.last().unwrap(), &[CYCLES]);
    assert_eq!(origin(&ui), Origin::Main);

    // A value picked after R is the game's own.
    host.layer = Some(layer(base, "[emulator]\ncycles=10000\n").1);
    ui.open(&settings, Some("/cfg/games/keen.conf".into()), &host);
    ui.key(UiKey::Char('r'), &mut host);
    ui.key(UiKey::Right, &mut host);
    ui.key(UiKey::Save, &mut host);
    assert!(host.inherited.last().unwrap().is_empty());
}

#[test]
fn r_keeps_the_windows_that_the_profile_asks_for() {
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, "", "windows=builtin\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Win32).unwrap();
    let before = ui.settings.clone();
    ui.key(UiKey::Char('r'), &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert!(ui.settings == before);
}

/// A game with the almanac's settings doesn't start with the main
/// configuration's machine, so R doesn't give it back.
#[test]
fn r_keeps_the_machine_of_the_almanacs_settings() {
    let base = "[emulator]\nmachine=tandy\ncycles=3000\n";
    let own = "[emulator]\ncycles=10000\n[almanac]\nentry=keen-4\n";
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, base, own);
    let before = ui.settings.clone();
    assert_eq!(before.machine, crate::video::adapter::Adapter::default());
    ui.row = ui.items().iter().position(|&i| i == Item::Machine).unwrap();
    ui.key(UiKey::Char('r'), &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert!(ui.settings == before);
    assert!(ui.can_follow(Item::Cycles), "the others are left to it as before");
}

/// The row takes Left, Right and Enter for its fields, and dropped R.
#[test]
fn r_leaves_a_row_of_several_to_the_configuration() {
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, "[sound]\nirq=5\n", "[sound]\nirq=7\n");
    // Its rows are rare ones, under "More settings".
    ui.unfolded.extend(PAGES);
    ui.show_page(Page::Sound);
    ui.row = ui.items().iter().position(|&i| i == Item::SbPorts).unwrap();
    assert!(ui.can_follow(Item::SbPorts), "the key hints offer R");
    ui.key(UiKey::Char('r'), &mut host);
    assert_eq!(ui.settings.sound.sb.irq, 5);
    ui.key(UiKey::Save, &mut host);
    assert!(host.inherited.last().unwrap().contains(&("sound", "irq")));
}

/// The word would look like a part of the value being typed.
#[test]
fn the_value_being_typed_has_no_word_in_its_field() {
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, "", "[emulator]\ncycles=10000\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.edit.is_some());
    let mut g = Grid::new(76, 8);
    g.text(27, 0, "10000", super::draw::BRIGHT);
    let items = ui.items();
    ui.scroll = 0;
    ui.draw_origins(&mut g, 0..4, &items, (27, 62));
    let typed: String = (27..62).map(|c| g.cell(c, 0) as char).collect();
    assert_eq!(typed.trim_end(), "10000");
}

/// The key hints offer the default while a value is typed, and only a
/// key or a click on its hint asks for it: the wheel sends Down too.
#[test]
fn a_value_being_typed_goes_to_the_default_by_its_hint() {
    let mut host = FakeHost::new();
    let settings = Settings { cycles: crate::timer::CpuSpeed::Fixed(3000), ..Settings::default() };
    let mut ui = ConfigUi::new();
    ui.open(&settings, Some("/cfg/rust-dos.conf".into()), &host);
    ui.show_page(Page::Emulator);
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    ui.key(UiKey::Enter, &mut host);
    ui.wheel(-1, &mut host);
    ui.wheel(1, &mut host);
    assert!(ui.edit.is_some());
    assert_eq!(ui.settings, settings);

    ui.draw(&mut Frame::new(640, 400));
    let layout = ui.layout.unwrap();
    let down = |h: &&Hit| h.row > layout.rows - 4 && matches!(h.target, Target::Key(UiKey::Down));
    let hint = ui.hits.iter().rfind(down).expect("no hint for the default");
    let x = (layout.x + hint.col * 8 + 4) as i32;
    let y = (layout.y + hint.row * layout.cell_h + 4) as i32;
    ui.click(x, y, &mut host);
    assert!(ui.edit.is_none());
    assert_eq!(ui.settings, Settings::default());
}

/// A picture 200 pixels wide leaves the values no columns, and the width
/// of the marks went below zero.
#[test]
fn the_marks_fit_a_small_picture() {
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, "", "[emulator]\ncycles=10000\n");
    for width in (160..330).step_by(8) {
        ui.draw(&mut Frame::new(width, 200));
    }
}

/// The status line kept what R or F2 had said of the row before, so it
/// said nothing of where the next one's value comes from.
#[test]
fn the_status_line_tells_of_the_row_selected() {
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, "", "[emulator]\ncycles=10000\nems=false\n");
    let row = |ui: &ConfigUi, item| ui.items().iter().position(|&i| i == item).unwrap();
    for key in [UiKey::Char('r'), UiKey::Save] {
        ui.row = row(&ui, Item::Cycles);
        ui.key(key, &mut host);
        assert_ne!(status(&ui).0, "");
        while ui.row < row(&ui, Item::Ems) {
            ui.key(UiKey::Down, &mut host);
        }
        assert_eq!(status(&ui).0, "", "{key:?}");
        assert!(ui.origin_note().is_some());
    }
}

/// Another game whose profile has the configuration's value on a line of
/// its own lost the line at the next F2.
#[test]
fn r_holds_for_the_game_it_was_pressed_in() {
    let base = "[emulator]\ncycles=3000\n";
    let mut host = FakeHost::new();
    let mut ui = playing(&mut host, base, "[emulator]\ncycles=10000\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    ui.key(UiKey::Char('r'), &mut host);
    ui.close();
    let (settings, mut next) = layer(base, "[emulator]\ncycles=3000\n");
    next.run.0 = "next".into();
    host.layer = Some(next);
    ui.open(&settings, Some("/cfg/games/next.conf".into()), &host);
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.inherited.last().unwrap(), &[]);
}

/// The profile keeps a value picked by hand, the configuration's too.
#[test]
fn a_value_picked_after_r_stays_in_the_profile() {
    let mut host = FakeHost::new();
    let base = "[emulator]\ncycles=3000\n";
    let mut ui = playing(&mut host, base, "[emulator]\ncycles=10000\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    let pressed = [UiKey::Char('r'), UiKey::Right, UiKey::Left];
    keys(&mut ui, &mut host, &pressed);
    assert_eq!(ui.settings.cycles, crate::timer::CpuSpeed::Fixed(3000));
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.inherited.last().unwrap(), &[]);
}

/// The BIOS setup saves the settings as the window has them, R's too.
#[test]
fn the_setup_leaves_what_r_did_to_the_configuration() {
    let mut host = FakeHost::new();
    let base = "[emulator]\ncycles=3000\n";
    let mut ui = playing(&mut host, base, "[emulator]\ncycles=10000\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Cycles).unwrap();
    ui.key(UiKey::Char('r'), &mut host);
    let settings = ui.settings.clone();
    ui.close();
    ui.open_setup(&settings, Some("/cfg/games/keen.conf".into()), &host);
    keys(&mut ui, &mut host, &[UiKey::F10, UiKey::Enter]);
    assert_eq!(host.inherited.last().unwrap(), &[("emulator", "cycles")]);
}

/// A profile that sets nothing changes nothing, whatever the
/// configuration has: a value that came out of `prepare` different would
/// be marked as the game's.
#[test]
fn a_profile_without_settings_marks_no_rows() {
    let start = Settings::default();
    let drives = FakeHost::new().drives;
    let frontend = ConfigUi::new().frontend;
    let mut wrong = Vec::new();
    for item in PAGES.iter().flat_map(|p| p.items().iter().copied()) {
        for base in item.choices(&start, &drives, frontend) {
            let text = crate::config::update_text("", &start, &base, &[], None);
            let (_, layer) = layer(&text, "");
            if !layer.affected.is_empty() {
                wrong.push(format!("{item:?}: {:?}", layer.affected));
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A 386 takes 64 MB, so a game that has one changes a larger `memsize`
/// of the configuration with no line for it.
#[test]
fn a_value_another_of_the_game_s_settings_changes_is_the_game_s() {
    use super::origin::Origin;
    let mut host = FakeHost::new();
    let base = "[emulator]\ncpu=pentium\nmemsize=128\n";
    let mut ui = playing(&mut host, base, "[emulator]\ncpu=386\n");
    assert_eq!(ui.settings.memsize, Some(64));
    assert_eq!(ui.origins(&[Item::Memsize]), [Origin::Game]);
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    ui.key(UiKey::Char('r'), &mut host);
    assert!(status(&ui).1, "{:?}", status(&ui));
    assert_eq!(ui.settings.memsize, Some(64));
}

/// R refused a value that another of the game's settings limits, and the
/// profile's own line for it could only go in a text editor.
#[test]
fn r_takes_out_a_line_whose_main_value_the_game_can_t_have() {
    use super::origin::Origin;
    const MEMSIZE: crate::config::SettingKey = ("emulator", "memsize");
    let mut host = FakeHost::new();
    let base = "[emulator]\ncpu=pentium\nmemsize=128\n";
    let mut ui = playing(&mut host, base, "[emulator]\ncpu=386\nmemsize=32\n");
    ui.row = ui.items().iter().position(|&i| i == Item::Memsize).unwrap();
    assert!(ui.can_follow(Item::Memsize));
    ui.key(UiKey::Char('r'), &mut host);
    // What the next start gives without the line.
    assert_eq!(ui.settings.memsize, Some(64));
    assert_eq!(ui.origins(&[Item::Memsize]), [Origin::Unsaved]);
    assert!(!status(&ui).1, "{:?}", status(&ui));
    ui.key(UiKey::Save, &mut host);
    assert_eq!(host.inherited.last().unwrap(), &[MEMSIZE]);
}

/// The Games page with the profile `keen`, whose `[gamepad]` has `lines`.
fn pad_game(lines: &[(&str, &str)]) -> (ConfigUi, FakeHost) {
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "keen".into(), name: "Keen".into(), command: "KEEN".into() });
    host.pad = lines.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    (ui, host)
}

/// The editor's value of the input `key`.
fn pad_value<'a>(ui: &'a ConfigUi, key: &str) -> Option<&'a str> {
    ui.pad_editor.as_ref().expect("the editor is open").value(key)
}

/// Select the editor's row of the input `key`.
fn pad_row(ui: &mut ConfigUi, host: &mut FakeHost, key: &str) {
    let at = crate::padmap::INPUTS.iter().position(|i| *i == key).unwrap();
    ui.key(UiKey::Home, host);
    for _ in 0..at {
        ui.key(UiKey::Down, host);
    }
}

/// The PC key `name` pressed while the editor takes keys.
fn press_pc_key(ui: &mut ConfigUi, name: &str) {
    let key = crate::keyboard::lookup(name).unwrap();
    ui.pad_key_pressed(key.scan, key.extended);
}

/// The editor opens on the almanac's mapping where the game has no other,
/// and F2 writes the whole of it as the player's.
#[test]
fn the_pad_editor_makes_the_almanacs_mapping_the_players() {
    let (mut ui, mut host) = pad_game(&[("b", "space Fire"), ("x", "a")]);
    host.pad_is_almanacs = true;
    use UiKey::*;
    keys(&mut ui, &mut host, &[Char('p')]);
    pad_row(&mut ui, &mut host, "x");
    keys(&mut ui, &mut host, &[Delete, Save]);
    let kept = vec![("b".to_string(), "space Fire".to_string())];
    assert_eq!(host.pad_saves, vec![("keen".to_string(), kept)]);

    // Every row cleared, nothing of it stays, a speed that has no row
    // included. The player's own speed does.
    for (almanac, left) in [(true, 0), (false, 1)] {
        let (mut ui, mut host) = pad_game(&[("b", "space Fire"), ("mousespeed", "150")]);
        host.pad_is_almanacs = almanac;
        keys(&mut ui, &mut host, &[Char('p')]);
        pad_row(&mut ui, &mut host, "b");
        keys(&mut ui, &mut host, &[Delete, Save]);
        let (_, lines) = host.pad_saves.pop().unwrap();
        assert_eq!(lines.len(), left, "{lines:?}");
    }
}

#[test]
fn the_pad_editor_binds_the_keys_pressed() {
    let (mut ui, mut host) = pad_game(&[("x", "space Jump"), ("padmousespeed", "150")]);
    use UiKey::*;
    // P opens the editor on the game's [gamepad] lines.
    keys(&mut ui, &mut host, &[Char('p')]);
    assert_eq!(pad_value(&ui, "x"), Some("space Jump"));
    pad_row(&mut ui, &mut host, "x");
    // Enter waits for keys: the front end hands them over, Enter too.
    ui.key(Enter, &mut host);
    assert!(ui.capturing_pad_keys());
    ui.draw(&mut Frame::new(640, 400));
    for name in ["leftctrl", "f10", "enter"] {
        press_pc_key(&mut ui, name);
    }
    assert!(!ui.capturing_pad_keys());
    assert_eq!(pad_value(&ui, "x"), Some("leftctrl+f10 Jump"), "the words stay");
    // Esc in the middle leaves the binding as it was.
    keys(&mut ui, &mut host, &[Enter]);
    press_pc_key(&mut ui, "a");
    press_pc_key(&mut ui, "escape");
    assert_eq!(pad_value(&ui, "x"), Some("leftctrl+f10 Jump"));
    // F2 writes every line, the ones the editor has no row for too.
    keys(&mut ui, &mut host, &[Save]);
    let lines = vec![
        ("x".to_string(), "leftctrl+f10 Jump".to_string()),
        ("padmousespeed".to_string(), "150".to_string()),
    ];
    assert_eq!(host.pad_saves, vec![("keen".to_string(), lines)]);
    assert!(!status(&ui).1, "{:?}", status(&ui));
}

/// Only Enter and Esc end the keys taken, as the row asks. A fourth key
/// that ended them left Enter, pressed after it as asked, to wait for keys
/// again; and the text the key typed reached the rows, where an R typed by
/// another layout's key restored the whole mapping.
#[test]
fn enter_binds_up_to_four_keys_and_a_fifth_is_refused() {
    let (mut ui, mut host) = pad_game(&[("b", "leftctrl Fire")]);
    use UiKey::*;
    keys(&mut ui, &mut host, &[Char('p'), Enter]);
    for name in ["q", "w", "e", "o"] {
        press_pc_key(&mut ui, name);
    }
    assert!(ui.capturing_pad_keys());
    // The text the last key types, an R on a Dvorak keyboard, goes to
    // the keys taken, which drop it.
    ui.text("r", &mut host);
    press_pc_key(&mut ui, "t");
    assert!(ui.capturing_pad_keys());
    assert!(status(&ui).1, "a fifth key is refused: {:?}", status(&ui));
    press_pc_key(&mut ui, "enter");
    assert!(!ui.capturing_pad_keys());
    assert_eq!(pad_value(&ui, "up"), Some("q+w+e+o"));
}

#[test]
fn the_pad_picks_actions_from_a_list() {
    let (mut ui, mut host) = pad_game(&[]);
    use UiKey::*;
    keys(&mut ui, &mut host, &[Char('p')]);
    pad_row(&mut ui, &mut host, "a");
    // The pad's Enter lists the actions, as it has no keys to press.
    ui.pad_key(Enter, &mut host);
    assert!(!ui.capturing_pad_keys());
    ui.draw(&mut Frame::new(640, 400));
    // A letter finds the next name with it: J the joystick's.
    keys(&mut ui, &mut host, &[Char('j')]);
    ui.pad_key(Enter, &mut host);
    assert_eq!(pad_value(&ui, "a"), Some("joy_up"));
    // Right adds one to what it has.
    ui.pad_key(Enter, &mut host);
    keys(&mut ui, &mut host, &[Char('j'), Char('j'), Char('j'), Char('j'), Char('j')]);
    ui.pad_key(Right, &mut host);
    ui.pad_key(Esc, &mut host);
    assert_eq!(pad_value(&ui, "a"), Some("joy_up+joy_button1"));
    // The list's first rows type the words and clear the row.
    ui.pad_key(Enter, &mut host);
    keys(&mut ui, &mut host, &[Home, Down, Enter, Char('U'), Char('p'), Enter]);
    assert_eq!(pad_value(&ui, "a"), Some("joy_up+joy_button1 Up"));
    ui.pad_key(Enter, &mut host);
    keys(&mut ui, &mut host, &[Home, Enter]);
    assert_eq!(pad_value(&ui, "a"), None);
}

#[test]
fn the_pad_editor_clears_and_restores_rows() {
    let (mut ui, mut host) = pad_game(&[("start", "enter Menu"), ("x", "space Jump")]);
    use UiKey::*;
    keys(&mut ui, &mut host, &[Char('p')]);
    pad_row(&mut ui, &mut host, "start");
    keys(&mut ui, &mut host, &[Delete]);
    assert_eq!(pad_value(&ui, "start"), None);
    // Esc with a change asks first.
    keys(&mut ui, &mut host, &[Esc]);
    assert!(ui.pad_editor.is_some() && status(&ui).1);
    // R takes the profile's mapping back, and Esc then leaves at once.
    keys(&mut ui, &mut host, &[Char('r')]);
    assert_eq!(pad_value(&ui, "start"), Some("enter Menu"));
    keys(&mut ui, &mut host, &[Esc]);
    assert!(ui.pad_editor.is_none());
    // A row cleared and saved goes from the lines.
    keys(&mut ui, &mut host, &[Char('p')]);
    pad_row(&mut ui, &mut host, "start");
    keys(&mut ui, &mut host, &[Delete, Save]);
    assert_eq!(host.pad_saves.last().unwrap().1, vec![("x".to_string(), "space Jump".to_string())]);
    keys(&mut ui, &mut host, &[Esc]);
    assert!(ui.pad_editor.is_none(), "nothing left unsaved");
}

#[test]
fn a_pad_button_pressed_finds_its_row() {
    let (mut ui, mut host) = pad_game(&[]);
    let bit = |name| crate::padmap::input_bit(name).unwrap();
    // Opened by the keyboard, the editor has the pad's presses.
    keys(&mut ui, &mut host, &[UiKey::Char('p')]);
    assert!(ui.pad_inputs(bit("start")));
    assert_eq!(ui.pad_editor.as_ref().unwrap().row, 15);
    ui.pad_inputs(0);
    assert!(ui.pad_inputs(bit("r3")));
    assert_eq!(ui.pad_editor.as_ref().unwrap().row, 13);
    // F turns it off: the pad moves through the window again.
    keys(&mut ui, &mut host, &[UiKey::Char('f')]);
    assert!(!ui.pad_inputs(bit("x")));
    assert_eq!(ui.pad_editor.as_ref().unwrap().row, 13);
}

#[test]
fn the_emulator_page_maps_the_game_playing() {
    let (mut ui, mut host) = pad_game(&[("b", "leftctrl Fire")]);
    let row = |ui: &ConfigUi| ui.items().iter().position(|&i| i == Item::PadButtons).unwrap();
    // No game plays: a profile is made first, and the editor opens on it.
    ui.show_page(Page::Emulator);
    let at = row(&ui);
    ui.select(at);
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.game_dialog.as_ref().is_some_and(|d| d.for_pad));
    keys(&mut ui, &mut host, &[UiKey::Char('Z'), UiKey::Tab, UiKey::Tab]);
    for c in "ZAP".chars() {
        ui.key(UiKey::Char(c), &mut host);
    }
    keys(&mut ui, &mut host, &[UiKey::Enter]);
    assert_eq!(ui.pad_editor.as_ref().map(|e| e.id.as_str()), Some("z"));
    keys(&mut ui, &mut host, &[UiKey::Esc]);
    // With a game playing, the editor opens on its mapping; opened with
    // the pad, the pad moves through it.
    host.launched.push("keen".into());
    ui.refresh_games(&host);
    ui.pad_key(UiKey::Enter, &mut host);
    let editor = ui.pad_editor.as_ref().expect("the editor");
    assert_eq!((editor.id.as_str(), editor.finding), ("keen", false));
    assert_eq!(pad_value(&ui, "b"), Some("leftctrl Fire"));
}

#[test]
fn the_editor_names_keys_as_a_mapping_writes_them() {
    use crate::keyboard::key_name;
    assert_eq!(key_name(0x1D, false), Some("leftctrl"));
    assert_eq!(key_name(0x1D, true), Some("rightctrl"));
    assert_eq!(key_name(0x01, false), Some("escape"));
    assert_eq!(key_name(0x1C, true), Some("kpenter"));
    assert_eq!(key_name(0x48, true), Some("up"));
    assert_eq!(key_name(0x48, false), Some("kp8"));
    for name in crate::keyboard::key_names() {
        assert!(crate::padmap::is_action(name), "{}", name);
    }
    for (name, _) in crate::padmap::OTHER_ACTIONS {
        assert!(crate::padmap::is_action(name), "{}", name);
    }
}

/// Ctrl+Left and Right (or Ctrl+Page Up and Down) change the page from
/// any row of it, while Left and Right go on changing the value; a
/// dialog's fields leave them alone.
#[test]
fn ctrl_left_and_right_change_the_page_and_left_and_right_the_value() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Sound);
    let at = PAGES.iter().position(|&p| p == Page::Sound).unwrap();
    ui.key(UiKey::NextPage, &mut host);
    assert_eq!(ui.page, PAGES[at + 1]);
    ui.key(UiKey::PrevPage, &mut host);
    ui.key(UiKey::PrevPage, &mut host);
    assert_eq!(ui.page, PAGES[at - 1]);
    ui.show_page(PAGES[0]);
    ui.key(UiKey::PrevPage, &mut host);
    assert_eq!(ui.page, PAGES[PAGES.len() - 1], "round from the first page to the last");

    ui.show_page(Page::Drives);
    ui.key(UiKey::Insert, &mut host);
    assert!(ui.dialog.is_some());
    ui.key(UiKey::NextPage, &mut host);
    assert_eq!((ui.page, ui.dialog.is_some()), (Page::Drives, true), "a dialog keeps its page");
}

/// The hint says Shift+Tab goes back where there is room for it, and
/// gives it up first, before any other hint, on a crowded page.
#[test]
fn the_page_hint_names_shift_tab_where_it_fits() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    let mut frame = Frame::new(640, 400);
    let tab_hint = |ui: &mut ConfigUi, frame: &mut Frame| {
        ui.draw(frame);
        // The last: the tabs' row may have a ► for Tab too.
        ui.hits.iter().rfind(|h| matches!(h.target, Target::Key(UiKey::Tab))).map(|h| h.width)
    };
    ui.show_page(Page::Sound);
    assert_eq!(tab_hint(&mut ui, &mut frame), Some("Tab/Shift+Tab Page".len()));
    ui.show_page(Page::Games);
    assert_eq!(tab_hint(&mut ui, &mut frame), Some("Tab Page".len()));
}

#[test]
fn a_changed_known_good_configuration_can_be_restored_from_the_games_page() {
    use crate::known_good::{Check, Difference};
    use UiKey::*;
    let mut host = FakeHost::new();
    host.games.push(GameEntry { id: "keen".into(), name: "Keen".into(), command: "KEEN".into() });
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    // Without a difference, no row: the games, + New game and the import.
    let rows = ui.row_count();
    host.known_good = Some(("1.2.0".into(), Check::Matches));
    ui.refresh_games(&host);
    assert_eq!(ui.row_count(), rows);
    assert_eq!(ui.restore_row(), None);

    let cycles = Difference::Changed {
        key: "emulator.cycles".into(),
        was: "20000".into(),
        now: "30000".into(),
    };
    let drive = Difference::Added { key: "drives.D".into(), now: "cdrom".into() };
    host.known_good = Some(("1.2.0".into(), Check::Differs(vec![cycles, drive])));
    ui.refresh_games(&host);
    assert_eq!(ui.row_count(), rows + 1);
    let at = ui.restore_row().expect("the row");
    assert_eq!(ui.restore_label(), "Restore known-good settings (2 changed)...");
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);

    // Enter asks first; Esc keeps the settings.
    ui.select(at);
    keys(&mut ui, &mut host, &[Enter]);
    assert!(ui.confirm_known_good);
    ui.draw(&mut frame);
    keys(&mut ui, &mut host, &[Esc]);
    assert!(!ui.confirm_known_good && ui.is_open());
    assert!(host.applied.is_empty());

    // Enter, Enter restores them, into the machine too.
    let good = Settings {
        cycles: crate::timer::CpuSpeed::parse("20000").unwrap(),
        ..Settings::default()
    };
    host.restored = Some(good.clone());
    keys(&mut ui, &mut host, &[Enter, Enter]);
    assert_eq!(ui.settings.cycles, good.cycles);
    assert_eq!(host.applied.last().map(|s| s.cycles), Some(good.cycles));
    assert_eq!(status(&ui), ("Restored", false));
    // The row goes once the configuration has them.
    assert_eq!(ui.restore_row(), None);
    assert_eq!(ui.row_count(), rows);
}

/// The Sound page's rare rows fold under its last row, "More settings":
/// Enter, Right and a click on the selected row show them, Enter and
/// Left fold them again, and each page keeps its own state, also when
/// the window closes and opens again.
#[test]
fn rare_rows_fold_under_more_settings() {
    let mut host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Sound);
    let at = |ui: &ConfigUi, item| ui.items().iter().position(|&i| i == item);
    let fold = at(&ui, Item::MoreSettings).expect("the Sound page has rare rows");
    assert_eq!(fold, ui.items().len() - 1, "the last row");
    assert_eq!(at(&ui, Item::SbPorts), None, "folded at first");
    assert!(at(&ui, Item::SbType).is_some(), "common rows stay");
    assert_eq!(Item::MoreSettings.help(), "more-settings");
    assert!(super::help::topic("more-settings").is_some());

    ui.row = fold;
    ui.key(UiKey::Enter, &mut host);
    let sb_ports = at(&ui, Item::SbPorts).expect("shown under the fold row");
    assert!(sb_ports > fold);
    assert_eq!(ui.item(), Some(Item::MoreSettings), "the cursor stays");
    // Its rows work as anywhere: the Sound Blaster's IRQ is listed.
    ui.row = sb_ports;
    ui.field = 1;
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(ui.popup.as_ref().map(|p| p.item), Some(Item::SbIrq));
    ui.key(UiKey::Esc, &mut host);

    // Another page has its own fold, folded.
    ui.show_page(Page::Emulator);
    assert!(at(&ui, Item::MoreSettings).is_some());
    assert_eq!(at(&ui, Item::FloppyController), None);
    // Closed and opened again, the Sound page still shows its rows.
    ui.close();
    ui.open(&Settings::default(), Some("/cfg/rust-dos.conf".into()), &host);
    ui.show_page(Page::Sound);
    assert!(at(&ui, Item::SbPorts).is_some());
    ui.row = at(&ui, Item::MoreSettings).unwrap();
    ui.key(UiKey::Left, &mut host);
    assert_eq!(at(&ui, Item::SbPorts), None);
    ui.key(UiKey::Right, &mut host);
    assert!(at(&ui, Item::SbPorts).is_some());
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(at(&ui, Item::SbPorts), None);

    // A click on the selected fold row is Enter, as for any row.
    let mut frame = Frame::new(640, 400);
    ui.draw(&mut frame);
    let layout = ui.layout.unwrap();
    let fold = at(&ui, Item::MoreSettings).unwrap();
    let hit = ui.hits.iter().find(|h| matches!(h.target, Target::Row(r) if r == fold)).unwrap();
    let (x, y) = ((layout.x + hit.col * 8 + 4) as i32, (layout.y + hit.row * layout.cell_h + 4) as i32);
    ui.click(x, y, &mut host);
    assert!(at(&ui, Item::SbPorts).is_some());
}

/// The fold row counts the page's rare rows and those that differ from
/// the defaults, so a changed one never hides without a word, and a rare
/// row away from the row it is indented under says whose it is.
#[test]
fn the_fold_row_says_how_many_rare_rows_changed() {
    let host = FakeHost::new();
    let mut ui = opened(&host);
    ui.show_page(Page::Sound);
    let fold = ui.items().iter().position(|&i| i == Item::MoreSettings).unwrap();
    let text = |ui: &mut ConfigUi| {
        let mut g = Grid::new(76, 40);
        ui.row = 0;
        ui.scroll = 0;
        ui.draw_settings(&mut g, 0..40);
        (0..g.cols).map(|c| g.cell(c, fold) as char).collect::<String>()
    };
    let (rows, changed) = ui.folded_rows();
    assert_eq!(changed, 0);
    let line = text(&mut ui);
    assert!(line.contains(&format!("More settings ({rows})")), "{line}");
    assert!(!line.contains("changed"), "{line}");

    ui.settings.sound.sb.irq = 5;
    ui.settings.sound.pit2_gate_at_start = !Settings::default().sound.pit2_gate_at_start;
    assert_eq!(ui.folded_rows(), (rows, 2));
    let line = text(&mut ui);
    assert!(line.contains("2 changed"), "{line}");

    // Shown, the network card's IRQ isn't "IRQ" alone, as under its card.
    let labels: Vec<&str> = [Item::IpxIrq, Item::NicIrq, Item::NicBase, Item::SerialIrq(1)]
        .map(Item::folded_label)
        .to_vec();
    assert_eq!(labels, ["IPX IRQ", "Network card IRQ", "Network card port", "COM2 IRQ"]);
    for page in PAGES {
        let rare: Vec<&str> =
            page.items().iter().filter(|i| i.rare()).map(|i| i.folded_label()).collect();
        for label in &rare {
            assert!(!label.starts_with(' '), "{page:?}: {label:?}");
            assert_eq!(rare.iter().filter(|l| *l == label).count(), 1, "{page:?}: {label:?}");
        }
    }
}

/// The Games page's row for an installer file opens the browser, and the
/// file picked the form: the folder follows the name until the player
/// gives one, and Install makes the profile and starts it.
#[test]
fn an_installer_file_becomes_a_game_that_starts_installing() {
    let dir = std::path::absolute(crate::test_dir::path("ui-installer-game")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let installer = dir.join("dxball19.exe");
    std::fs::write(&installer, "MZ").unwrap();
    let mut host = FakeHost::new();
    host.disc_games = true;
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    ui.row = 3;
    ui.key(UiKey::Enter, &mut host);
    assert!(matches!(ui.browser, Some((_, Pick::InstallerFile))));
    ui.browser = None;
    ui.open_installer_game(&installer);
    for _ in 0.."dxball19".len() {
        ui.key(UiKey::Backspace, &mut host);
    }
    for c in "DX-Ball".chars() {
        ui.key(UiKey::Char(c), &mut host);
    }
    let folder = |ui: &ConfigUi| ui.installer_game.as_ref().unwrap().folder.text();
    let beside = dir.parent().unwrap();
    let hint = |ui: &ConfigUi| ui.installer_game.as_ref().unwrap().enter_hint();
    assert_eq!(hint(&ui), "Next");
    assert_eq!(folder(&ui), beside.join("DX-Ball").display().to_string());
    // Enter goes on to the folder and to Install, and installs only there.
    ui.key(UiKey::Enter, &mut host);
    ui.key(UiKey::Char('2'), &mut host);
    ui.key(UiKey::BackTab, &mut host);
    ui.key(UiKey::Char('!'), &mut host);
    let own = beside.join("DX-Ball2");
    assert_eq!(folder(&ui), own.display().to_string(), "the player's own folder stays");
    let mut g = Grid::new(80, 25);
    ui.draw_installer_game(&mut g, 3..19);
    ui.key(UiKey::Enter, &mut host);
    ui.key(UiKey::Enter, &mut host);
    assert!(host.installs.is_empty(), "the installer waits for Install");
    assert_eq!(hint(&ui), "Install");
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.installer_game.is_none());
    assert_eq!(host.installs, [(installer, "DX-Ball!".to_string(), own)]);
    assert_eq!(host.launched, ["dx-ball!"]);
    assert!(!ui.is_open(), "the window closes for the installer");
}

/// A game whose profile only runs its installer: Enter asks which of the
/// programs installed starts it, and puts the pick into its profile. With
/// nothing installed yet it runs the installer, as I does.
#[test]
fn a_game_that_only_installs_asks_for_its_program() {
    let mut host = FakeHost::new();
    host.games = vec![GameEntry {
        id: "quake".to_string(),
        name: "Quake".to_string(),
        command: String::new(),
    }];
    let program = |title: &str| crate::win32::installed::InstalledItem {
        title: title.to_string(),
        path: format!("C:\\QUAKE\\{}", title),
        program: true,
        ..Default::default()
    };
    host.unfinished = Some(vec![program("QUAKE.EXE"), program("Q95.BAT")]);
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    ui.row = 0;
    ui.key(UiKey::Enter, &mut host);
    assert!(ui.suggest.is_some() && host.launched.is_empty());
    ui.key(UiKey::Esc, &mut host);
    assert!(ui.suggest.is_none() && host.finished.is_empty(), "Esc changes nothing");
    ui.key(UiKey::Enter, &mut host);
    ui.key(UiKey::Down, &mut host);
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.finished, [("quake".to_string(), "Q95.BAT".to_string())]);
    assert!(host.added.is_empty(), "no second profile");
    assert_eq!(status(&ui), ("Quake is ready: Enter launches it", false));
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.launched, ["quake"], "it has its program now");

    host.unfinished = Some(vec![program("QUAKE.EXE")]);
    let mut ui = opened(&host);
    assert!(!ui.show_unfinished("quake", &mut host), "its installer still runs");
    host.running = false;
    assert!(ui.show_unfinished("quake", &mut host), "at the prompt");
    ui.key(UiKey::Char('i'), &mut host);
    assert_eq!(host.launched, ["quake", "quake"], "I runs the installer again");
    host.running = false;
    host.launched.clear();
    host.unfinished = Some(vec![]);
    let mut ui = opened(&host);
    ui.show_page(Page::Games);
    ui.row = 0;
    ui.key(UiKey::Enter, &mut host);
    assert_eq!(host.launched, ["quake"], "nothing is installed yet");
}
