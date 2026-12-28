//! The `Host` trait: what the settings window asks of the emulator.

use super::{BootView, SlotView};
use crate::config::{SettingKey, Settings};
use crate::disk::{DriveInfo, Picked};
use crate::games::{GameEntry, NewGame, ProfileLayer};
use crate::mount::MountSpec;
use std::path::{Path, PathBuf};

/// What the window needs the emulator to do.
pub trait Host {
    /// Take on changed settings. Returns a note on when they take effect,
    /// or a problem.
    fn apply(&mut self, settings: &Settings) -> Result<Option<String>, String>;
    fn mount(&mut self, spec: MountSpec, replace: bool) -> Result<PathBuf, String>;
    /// Unmount `drive`. C:, which DOS always has, is left empty.
    fn unmount(&mut self, drive: u8) -> Result<(), String>;
    /// The drive `from` as `to`, a free letter, with all it has mounted
    /// (`Bus::remount_drive`). C: is left empty.
    fn remount(&mut self, from: u8, to: u8) -> Result<(), String> {
        let _ = (from, to);
        Err("Drives keep their letters here".to_string())
    }
    fn drives(&self) -> Vec<DriveInfo>;
    /// Save the settings and the drives to the configuration file, or the
    /// settings to the profile of the game playing, whose lines for
    /// `inherit` go: the configuration's values hold for them again.
    fn save(&mut self, settings: &Settings, inherit: &[SettingKey]) -> Result<(), String>;
    /// The player set the settings `keys` in the window, which has them as
    /// in `settings`. While a program plays with the almanac's settings,
    /// saving leaves those out, but for what the player chose
    /// (`almanac::Run`).
    fn settings_chosen(&mut self, _keys: &[SettingKey], _settings: &Settings) {}
    /// While a game plays, the next save names the settings `keys` in its
    /// profile, with `default` where they are at it.
    fn name_in_profile(&mut self, _keys: &[SettingKey]) {}
    /// The player fetched the speed range `range` from the almanac, so it
    /// isn't theirs to report (`almanac::Program::taken_ranges`). The
    /// profile of the game playing says so once it is saved there.
    fn range_fetched(&mut self, _range: crate::speedrange::SpeedRange) {}
    /// Center the VR headset's view where the head is now, as
    /// Ctrl+Shift+Home does. Returns what to tell the user.
    fn center_vr(&mut self) -> Result<String, String> {
        Err("No VR headset shows the scene".to_string())
    }
    /// Start marking the real keyboard with a controller in the headset.
    /// Returns what to tell the user.
    fn mark_vr_keyboard(&mut self) -> Result<String, String> {
        Err("No VR headset shows the scene".to_string())
    }
    /// Boot the system on `drive`'s disk image now, as BOOT -l does.
    /// Returns what to tell the user.
    fn boot(&mut self, drive: u8) -> Result<String, String> {
        let _ = drive;
        Err("Disk images can't be booted here".to_string())
    }
    /// What a system booted from a disk image has of the drives, while
    /// one runs.
    fn booted(&self) -> Option<BootView> {
        None
    }
    /// Reset the machine, as Ctrl+Alt+Del does.
    fn reset_machine(&mut self) {}
    /// The player chose which GLIDE2X.OVL the program that waits for it
    /// gets (glide_box.rs): it goes on, and the choice is kept in the
    /// profile of the game, if it was started from one: whether it was.
    /// The error is about the profile alone.
    fn glide_answer(&mut self, _file: crate::voodoo::overlay::GlideFile) -> Result<bool, String> {
        Ok(false)
    }
    /// The player's answer about the almanac's settings for the game that
    /// waits to start (almanac_box.rs).
    fn almanac_answer(&mut self, _answer: super::AlmanacAnswer) {}
    /// The player's answer about what Rust-DOS may send by itself, or None
    /// to be asked another time (consent_box.rs).
    fn consent_answer(&mut self, _answer: Option<crate::consent::Answer>) {}
    /// Put `text` on the host's clipboard.
    fn copy_text(&mut self, _text: &str) -> Result<(), String> {
        Err("there is no clipboard".to_string())
    }
    /// Copy what the booted system changed on the disk of the host
    /// directory `drive` into it. Returns what to tell the user.
    fn sync_shared(&mut self, drive: u8) -> Result<String, String> {
        let _ = drive;
        Err("No system shares this drive".to_string())
    }
    /// Make the CD of the host folder on `drive` again, with what the
    /// folder holds now, as a new disc in the booted system's drive.
    fn reinsert(&mut self, drive: u8) -> Result<String, String> {
        let _ = drive;
        Err("No system has this drive as a CD".to_string())
    }
    /// Put the image at `path` in `drive`, in place of the one in it, which
    /// stays among the drive's discs. Returns what to tell the user.
    fn insert_disc(&mut self, drive: u8, path: &Path, picked: Picked) -> Result<String, String> {
        let _ = (drive, path, picked);
        Err("Discs can't be changed here".to_string())
    }
    /// The folder of the game playing, out of which no discs are offered
    /// for its drives.
    fn game_folder(&self) -> Option<PathBuf> {
        None
    }
    /// Have `drive` boot when Rust-DOS starts, or not; the drives' saving
    /// keeps it.
    fn set_boot(&mut self, drive: u8, boot: bool) -> Result<(), String> {
        let _ = (drive, boot);
        Err("Disk images can't be booted here".to_string())
    }
    /// Without the host's files: have the user pick a disk or CD image for
    /// `drive`, or for whichever drive suits it (None). The frontend mounts
    /// it once it is picked, and tells the window (`drives_changed`).
    fn choose_image(&mut self, drive: Option<u8>) -> Result<(), String> {
        let _ = drive;
        Err("Disk images are mounted from the host's files here".to_string())
    }
    /// The game profiles (games.rs), by name.
    fn games(&self) -> Vec<GameEntry> {
        Vec::new()
    }
    /// The game launched and not ended yet, by its id.
    fn active_game(&self) -> Option<String> {
        None
    }
    /// Where the settings of the game playing come from.
    fn profile_layer(&self) -> Option<ProfileLayer> {
        None
    }
    /// The known-good settings of the configuration in use, the game's
    /// profile while one plays (known_good.rs): their revision, and how
    /// the file compares with them. None without them.
    fn known_good(&self) -> Option<(String, crate::known_good::Check)> {
        None
    }
    /// Put the known-good settings back into that file. Returns
    /// `current` with what that changed, and what to tell the user.
    fn restore_known_good(&mut self, current: &Settings) -> Result<(Settings, String), String> {
        let _ = current;
        Err("There are no known-good settings here".to_string())
    }
    /// The files supplying the current settings, in precedence order.
    fn config_sources(&self) -> Option<String> {
        None
    }
    /// Whether a DOS program is running instead of waiting at the prompt.
    /// `launch_game` and `launch_variant` still start it; the settings
    /// window asks first and calls `close_program` if the user agrees.
    fn program_running(&self) -> bool {
        false
    }
    /// Close the running program, returning the machine to its DOS shell.
    fn close_program(&mut self) {}
    /// Launch the game `id` at the prompt: its settings, its drives and the
    /// commands that start it. Returns what to tell the user.
    fn launch_game(&mut self, id: &str) -> Result<String, String> {
        let _ = id;
        Err("There are no game profiles here".to_string())
    }
    /// The ways the game `id` can start, if its package has launch
    /// configurations to choose from.
    fn launch_choices(&self, id: &str) -> Option<crate::games::LaunchChoices> {
        let _ = id;
        None
    }
    /// Launch the game `id` with its launch configuration `variant` (None:
    /// the default); a `tool`'s end offers the choice again.
    fn launch_variant(&mut self, id: &str, variant: Option<&str>, tool: bool) -> Result<String, String> {
        let _ = (variant, tool);
        self.launch_game(id)
    }
    /// The gamepad mapping of the game `id`: the `[gamepad]` lines of its
    /// profile, as `config::parse` reads them (each key in lower case, and
    /// its value), else the almanac's.
    fn game_pad(&self, id: &str) -> Result<crate::almanac_note::GamePad, String> {
        let _ = id;
        Err("There are no game profiles here".to_string())
    }
    /// Make `lines` the `[gamepad]` lines of the game `id`'s profile
    /// (`config::save_gamepad`), and the mapping the first pad plays with
    /// if that game plays. The almanac's goes from the profile, also for no
    /// lines. Returns the profile's path.
    fn save_game_pad(&mut self, id: &str, lines: &[(String, String)]) -> Result<PathBuf, String> {
        let _ = (id, lines);
        Err("There are no game profiles here".to_string())
    }
    /// Make a profile of `game` with `settings`. Returns its id.
    fn create_game(&mut self, game: &NewGame, settings: &Settings) -> Result<String, String> {
        let _ = (game, settings);
        Err("There are no game profiles here".to_string())
    }
    fn delete_game(&mut self, id: &str) -> Result<(), String> {
        let _ = id;
        Err("There are no game profiles here".to_string())
    }
    /// Take the game `id` back to how it was installed: the changes its
    /// drives keep apart (games.rs's `reset`) go.
    fn reset_game(&mut self, id: &str) -> Result<(), String> {
        let _ = id;
        Err("There are no game profiles here".to_string())
    }
    /// Make a profile of the game set up for DOSBox at `source` (games.rs's
    /// `import`). Returns its id, and what to tell the user.
    fn import_game(&mut self, source: &Path) -> Result<(String, String), String> {
        let _ = source;
        Err("Games are imported from the host's files".to_string())
    }
    /// The drives left out of the game `id`'s profile, as they are outside
    /// its own folder.
    fn outside_drives(&self, id: &str) -> Option<crate::outside_drives::OutsideDrives> {
        let _ = id;
        None
    }
    /// Let the game use the drives of `asked`, which the player was shown.
    fn allow_drives(
        &mut self,
        asked: &crate::outside_drives::OutsideDrives,
    ) -> Result<(), String> {
        let _ = asked;
        Err("There are no game profiles here".to_string())
    }
    /// Whether `disc_game` and `add_installer_game` make profiles: the
    /// Games page has a row for each.
    fn makes_disc_games(&self) -> bool {
        false
    }
    /// The work of making the profile of the game whose disc images are
    /// in `request.dir`, as `rust-dos make-config rust-dos` makes it,
    /// with the almanac's settings: the window runs it on a thread of its
    /// own, as it asks the almanac, and writes nothing.
    fn disc_game(&mut self, request: &super::DiscRequest) -> Result<super::DiscJob, String> {
        let _ = request;
        Err("Games are made from CD images by Rust-DOS on a computer".to_string())
    }
    /// Write the profile `disc_game` made. Returns its id.
    fn add_disc_game(&mut self, game: &super::DiscGame) -> Result<String, String> {
        let _ = game;
        Err("Games are made from CD images by Rust-DOS on a computer".to_string())
    }
    /// Make the profile of the game `name` that `installer`, a file,
    /// installs into `folder`, and that folder. Returns its id.
    fn add_installer_game(
        &mut self,
        installer: &Path,
        name: &str,
        folder: &Path,
    ) -> Result<String, String> {
        let _ = (installer, name, folder);
        Err("Games are installed from the host's files".to_string())
    }
    /// The programs on the C: of the game `id` whose profile only runs
    /// its installer yet, that may start it; None for any other game.
    fn unfinished_install(
        &mut self,
        id: &str,
    ) -> Option<Vec<crate::win32::installed::InstalledItem>> {
        let _ = id;
        None
    }
    /// Have the profile of that game start `item` from now on.
    fn finish_install(
        &mut self,
        id: &str,
        item: &crate::win32::installed::InstalledItem,
    ) -> Result<(), String> {
        let _ = (id, item);
        Err("There are no game profiles here".to_string())
    }
    /// The programs Windows setups installed (win32::installed), as the
    /// machine read them last.
    fn installed_programs(&self) -> Vec<crate::win32::installed::InstalledGroup> {
        Vec::new()
    }
    /// Start `item` at the prompt, as its shortcut starts it. Returns what
    /// to tell the user.
    fn start_installed(
        &mut self,
        item: &crate::win32::installed::InstalledItem,
    ) -> Result<String, String> {
        let _ = item;
        Err("Programs can't be started from here".to_string())
    }
    /// Remember the install a setup just finished, which made the groups
    /// `groups`: its drives, so the Games page lists it in later runs too,
    /// whatever C: is then.
    fn remember_install(&mut self, groups: &[String]) {
        let _ = groups;
    }

    /// Read the programs Windows setups installed again, for
    /// `installed_programs` (the Start Menu, the icons it names).
    fn refresh_installed(&mut self) {}

    /// Whether `add_installed_game` can make profiles (a configuration
    /// file to put them beside).
    fn can_add_games(&self) -> bool {
        true
    }

    /// Make a game profile that starts `item` (its `[launch]`), with
    /// `settings` and the drives as they are. Returns its id and what to
    /// tell the user.
    fn add_installed_game(
        &mut self,
        item: &crate::win32::installed::InstalledItem,
        settings: &Settings,
    ) -> Result<(String, String), String> {
        let _ = (item, settings);
        Err("Game profiles go beside the configuration file, and there is none".to_string())
    }
    /// The DOS directory the prompt is in, where a new game likely is.
    fn current_directory(&self) -> String {
        "C:\\".to_string()
    }
    /// The machine's RAM, for the Cheats page to search.
    fn memory(&self) -> &[u8] {
        &[]
    }
    /// The names of the game fixes that have applied since the prompt
    /// started the program a report is about (`Bus::game_fixes_applied`),
    /// which a report to the almanac names.
    fn game_fixes_applied(&self) -> Vec<String> {
        Vec::new()
    }
    /// Write `bytes` to the machine's memory at `addr`.
    fn poke(&mut self, addr: usize, bytes: &[u8]) {
        let _ = (addr, bytes);
    }
    /// Whether cheats may be used now: not in RetroAchievements' hardcore
    /// mode.
    fn cheats_allowed(&self) -> Result<(), String> {
        Ok(())
    }
    /// The values the machine keeps frozen, and new ones.
    fn freezes(&self) -> Vec<crate::cheats::Freeze> {
        Vec::new()
    }
    fn set_freezes(&mut self, freezes: Vec<crate::cheats::Freeze>) {
        let _ = freezes;
    }
    /// RetroAchievements, as the Achievements page shows it; None where
    /// there is none.
    fn achievements(&self) -> Option<crate::achievements::AchievementsView> {
        None
    }
    /// Log in to RetroAchievements; how it goes shows in `achievements`.
    fn achievements_login(&mut self, username: &str, password: &str) -> Result<(), String> {
        let _ = (username, password);
        Err("There is no RetroAchievements here".to_string())
    }
    fn achievements_logout(&mut self) {}
    /// The program the prompt started last, for the almanac: its file's
    /// name and checksums, and the game's name (its profile's while one
    /// plays). None where no program has run.
    fn almanac_program(&mut self) -> Option<crate::almanac::Program> {
        None
    }
    /// Keep `about`'s year, publisher and notes in the profile of the
    /// game playing, which gets a UUID of its own if it has none: what
    /// the profile says now. None while no game plays.
    fn almanac_save_about(
        &mut self,
        about: &crate::almanac::About,
    ) -> Result<Option<crate::almanac::About>, String> {
        let _ = about;
        Ok(None)
    }
    /// Give the profile of the game playing `launch`, the `[launch]` the
    /// almanac has for the game, where the profile doesn't say how the
    /// game starts (`make_config::with_launch`). What to tell the user,
    /// or None while no game plays.
    fn almanac_save_launch(
        &mut self,
        launch: &crate::launch::Launch,
    ) -> Result<Option<String>, String> {
        let _ = launch;
        Ok(None)
    }
    /// Keep `lines`, the almanac's gamepad mapping, in the profile of the
    /// game playing, which plays with it at once unless it has one of its
    /// own. What to tell the user, or None while no game plays.
    fn almanac_save_pad(&mut self, lines: &[(String, String)]) -> Result<Option<String>, String> {
        let _ = lines;
        Ok(None)
    }
    /// The almanac has the settings `touch` for the game playing, for a
    /// touchscreen: have a device with one ask about them, as its profile
    /// starts there.
    fn almanac_has_touch(&mut self, touch: crate::touch::Touch) {
        let _ = touch;
    }
    /// Tell RetroAchievements which version the game playing is: the zip
    /// or .dosz `archive` it came in, whose hash its profile keeps.
    /// Returns what to tell the user.
    fn identify_game(&mut self, archive: &Path) -> Result<String, String> {
        let _ = archive;
        Err("There is no RetroAchievements here".to_string())
    }
    /// The manuals and extras of the game `id` (games.rs's `manuals`).
    fn manuals(&self, id: &str) -> Vec<crate::manuals::Manual> {
        let _ = id;
        Vec::new()
    }
    /// Make the document or picture `path` one of the game `id`'s manuals.
    fn add_manual(&mut self, id: &str, path: &Path) -> Result<(), String> {
        let _ = (id, path);
        Err("There are no game profiles here".to_string())
    }
    /// Whether save states can be kept (there is somewhere to keep them).
    fn states_available(&self) -> bool {
        false
    }
    /// Whether a save or load from the States page takes long enough to
    /// say "please wait" in a frame of its own first: its call waits for
    /// the next `ConfigUi::poll_state_job` or `ConfigUi::poll` after a
    /// frame drew the message. Only a frontend that calls `poll` every
    /// frame says so.
    fn states_take_time(&self) -> bool {
        false
    }
    /// The save state slots with a state in them, of the game playing or of
    /// the machine without one.
    fn states(&self) -> Vec<SlotView> {
        Vec::new()
    }
    /// The slot the hotkeys save to and load (Ctrl+F1, Ctrl+F2).
    fn current_slot(&self) -> u8 {
        1
    }
    /// Save the machine to `slot`, which the hotkeys use from then on.
    /// Returns what to tell the user.
    fn save_state(&mut self, slot: u8) -> Result<String, String> {
        let _ = slot;
        Err("There are no save states here".to_string())
    }
    /// Load the state in `slot`, which the hotkeys use from then on.
    /// Returns what to tell the user.
    fn load_state(&mut self, slot: u8) -> Result<String, String> {
        let _ = slot;
        Err("There are no save states here".to_string())
    }
    fn delete_state(&mut self, slot: u8) -> Result<(), String> {
        let _ = slot;
        Err("There are no save states here".to_string())
    }
    /// The lines of the `[autoexec]` section of the file `save` writes to,
    /// comments and blank lines too.
    fn autoexec(&self) -> Result<Vec<String>, String> {
        Err("There is no configuration file here".to_string())
    }
    /// Make `lines` that file's `[autoexec]` section.
    fn save_autoexec(&mut self, lines: &[String]) -> Result<(), String> {
        let _ = lines;
        Err("There is no configuration file here".to_string())
    }
    /// The LAN, as the room browser shows it, if there is a network.
    fn lan(&self) -> Option<crate::net::LanView> {
        None
    }
    /// Ask `relay` (`host[:port]`, None for the first that answers on this
    /// network) for its rooms with `filter` in their names; `lan` has them
    /// once they come.
    fn browse_rooms(&mut self, relay: Option<&str>, filter: &str) -> Result<(), String> {
        let _ = (relay, filter);
        Err("There is no network here".to_string())
    }
    /// Join `room` at `relay` with `password` (empty for none), making the
    /// room if it isn't there.
    fn join_room(&mut self, relay: Option<&str>, room: &str, password: &str) -> Result<(), String> {
        let _ = (relay, room, password);
        Err("There is no network here".to_string())
    }
    fn leave_room(&mut self) {}
    /// End the room this instance hosts for everyone in it, and leave it.
    fn disband_room(&mut self) {}
    /// Make `room` on this network, on a relay this instance runs, and
    /// join it.
    fn host_room(&mut self, room: &str, password: &str) -> Result<(), String> {
        let _ = (room, password);
        Err("There is no network here".to_string())
    }
}
