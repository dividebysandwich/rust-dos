//! The settings window's way to the machine, the display and the speed:
//! `MainHost` and its `Host` implementation.

use std::path::PathBuf;

use crate::config::Settings;
use crate::config_file::{Saved, config_dir, config_warning, drive_changes, games_dir, save_config};
use rust_dos::bus::NextDisc;
use rust_dos::disk::Picked;
use crate::config_ui::Host;
use crate::cpu::Cpu;
use crate::describe_state;
use crate::disk::{DriveInfo, DriveKind, LASTDRIVE};
use crate::display::Display;
use crate::input::apply_keyboard_layout;
use crate::main_almanac::{self, Launch};
use crate::mount::MountSpec;
use crate::timer::{self, CpuSpeed};
use crate::{capture, config, config_ui, disk, games, keyboard, video};
use rust_dos::achievements::Achievements;
use rust_dos::consent::{Answer, Consent, Question, Request};
use rust_dos::games::{ActiveGame, GameEntry, NewGame};
use rust_dos::hardware::Hardware;
use rust_dos::savestate::{self, slots};

/// The settings window's way to the machine, the display and the speed.
pub(crate) struct MainHost<'m, 'd> {
    pub(crate) cpu: &'m mut Cpu,
    pub(crate) display: &'m mut Display<'d>,
    pub(crate) pacer: &'m mut timer::Pacer,
    /// The settings in effect (or waiting, see `Machine`).
    pub(crate) settings: &'m mut Settings,
    pub(crate) machine: &'m mut Hardware,
    pub(crate) saved: &'m mut Saved,
    /// The game launched and not ended yet.
    pub(crate) game: &'m mut Option<ActiveGame>,
    /// A game whose ways to start the window is to offer.
    pub(crate) choose: &'m mut Option<String>,
    pub(crate) confirm_launch: &'m mut Option<String>,
    /// A game to ask about its drives before it starts (outside_box.rs).
    pub(crate) outside: &'m mut Option<String>,
    /// A game that starts once the almanac has answered, and the player's
    /// answer about its settings (main_almanac.rs).
    pub(crate) look_up: &'m mut Option<Launch>,
    pub(crate) almanac_said: &'m mut Option<config_ui::AlmanacAnswer>,
    /// What the player lets Rust-DOS send by itself.
    pub(crate) consent: &'m mut Consent,
    pub(crate) autoinput: &'m mut Option<rust_dos::autoinput::AutoInput>,
    pub(crate) autoinput_fast: &'m mut bool,
    pub(crate) padmap: &'m mut Option<rust_dos::padmap::PadMapper>,
    /// Whether there is a gamepad to play a mapping with.
    pub(crate) pad_connected: bool,
    /// The save states: their folder, the picture the machine shows, for
    /// theirs, and where the thread writing one says it is done.
    pub(crate) states: &'m Option<PathBuf>,
    pub(crate) picture: &'m video::Frame,
    pub(crate) state_done: &'m std::sync::mpsc::Sender<Result<String, String>>,
    /// The slot the hotkeys use, and whether a state was loaded (the
    /// machine's keys and a video recording go).
    pub(crate) slot: &'m mut u8,
    pub(crate) state_loaded: &'m mut bool,
    pub(crate) achievements: &'m mut Achievements,
    /// Deterministic mode: the date and time its clock started at. The
    /// speed stays fixed, and save states record the start.
    pub(crate) deterministic: Option<chrono::NaiveDateTime>,
    pub(crate) args: &'m crate::args::Args,
    pub(crate) clipboard: &'m sdl3::clipboard::ClipboardUtil,
    /// The settings the window, the sound and the headset were opened
    /// with, which a game's profile can't change until the next start
    /// (`hardware::restart_settings`).
    pub(crate) started: &'m Settings,
    pub(crate) disc_notices: &'m mut rust_dos::disc_sets::Notices,
}

impl MainHost<'_, '_> {
    /// The game whose saves folder (`saves/<id>`, where its drives'
    /// changes go with `overlay=true`) the drive `spec` writes to, if
    /// any; a `-overlay` folder of the user's own is none.
    fn game_saves(&self, spec: &MountSpec) -> Option<String> {
        let games = games_dir(self.saved.file.as_deref())?;
        let saves = games::saves_dir(&games);
        let rest = spec.opts.overlay.as_ref()?.strip_prefix(&saves).ok()?;
        let id = rest.components().next()?.as_os_str().to_string_lossy();
        Some(id.into_owned())
    }

    /// The profile of the game `id`, and the games folder.
    fn game_profile(&self, id: &str) -> Result<(String, PathBuf), String> {
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no configuration file for the games folder")?;
        let path = dir.join(format!("{}.conf", id));
        config::rename_in_file(&path);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        Ok((text, dir))
    }

    /// Whether the game running only installs itself yet, and has put a
    /// program on C: that the window can offer once it has ended.
    pub(crate) fn installed_game(&mut self) -> bool {
        use rust_dos::config_ui::Host as _;
        let Some(id) = self.game.as_ref().filter(|g| g.installs).map(|g| g.id.clone()) else {
            return false;
        };
        self.unfinished_install(&id).is_some_and(|items| !items.is_empty())
    }

    /// The file the settings window saves to: the game's profile while one
    /// plays, else the configuration file.
    fn config_path(&self) -> Result<PathBuf, String> {
        let file = self.saved.file.as_deref().ok_or("No configuration file")?;
        Ok(match self.game.as_ref() {
            Some(game) => games_dir(Some(file)).ok_or("No games folder")?.join(format!("{}.conf", game.id)),
            None => file.to_path_buf(),
        })
    }

    /// `start_game`, after the almanac was asked where it is to be. A game
    /// that is still being looked up makes way for this one.
    pub(crate) fn look_up_and_start(&mut self, id: &str, text: &str, dir: &std::path::Path) -> Result<String, String> {
        let launch = Launch { id: id.to_string(), text: text.to_string(), dir: dir.to_path_buf() };
        if main_almanac::looks_up(self, &launch).is_none() {
            return self.start_game(id, text, dir);
        }
        let name = games::entry(id, text).name;
        *self.look_up = Some(launch);
        Ok(format!("Starting {}", name))
    }

    /// Start the game that waited: what to tell the user.
    pub(crate) fn start_looked_up(&mut self, launch: &Launch) -> String {
        self.start_game(&launch.id, &launch.text, &launch.dir).unwrap_or_else(|e| {
            config_warning(self.cpu, &e);
            e
        })
    }

    /// The settings that `launch` starts with, the drives it has then (its
    /// own over those mounted now), the files elsewhere that its images may
    /// use (`games::Prepared::near`), and the program that its `[launch]`
    /// names.
    #[allow(clippy::type_complexity)]
    pub(crate) fn prepared(
        &self,
        launch: &Launch,
    ) -> Option<(Settings, Vec<MountSpec>, Option<Vec<PathBuf>>, Option<String>)> {
        let Launch { id, text, dir } = launch;
        let mut prepared = crate::startup::prepare_game(self.args, id, &self.saved.settings, text, dir).ok()?;
        games::set_saves_overlays(&mut prepared, id, &games::saves_dir(dir));
        let _off = rust_dos::hostfs::keep_off_shares(&[dir]);
        let launch = config::parse(text, dir, rust_dos::hostdirs::home_dir().as_deref()).launch;
        let mut drives = prepared.drives;
        // A game that plays takes its drives with it as this one starts.
        if self.game.is_none() {
            let mounted = crate::config_file::mounted_drives(self.cpu);
            let own: Vec<u8> = drives.iter().map(|d| d.drive).collect();
            let base = mounted.into_iter().filter(|(drive, _)| !own.contains(drive));
            drives.extend(base.map(|(_, spec)| spec));
        }
        Some((prepared.settings, drives, prepared.near, launch.map(|l| l.game)))
    }

    /// Whether the game's settings are the ones somebody validated.
    pub(crate) fn has_known_good(&self, launch: &Launch) -> bool {
        let conf = launch.dir.join(format!("{}.conf", launch.id));
        rust_dos::known_good::validated(&conf)
    }

    /// Whether the settings in use are the configuration file's, which
    /// somebody validated.
    pub(crate) fn own_known_good(&self) -> bool {
        let changes = rust_dos::almanac_note::changes(&self.saved.settings, self.settings);
        let file = self.saved.file.as_deref();
        changes.is_empty() && file.is_some_and(rust_dos::known_good::validated)
    }

    /// Write what `with` changes over `own`, and the note of the almanac,
    /// into the profile of the game that is about to start, as the file is
    /// now: the window can have changed it while the game waited. The game
    /// plays with them also where the file can't be written. The drives
    /// left out of the profile (`config::OUTSIDE`) stay so in either text,
    /// and `start_game` looks for others in it.
    pub(crate) fn keep_in_profile(
        &self,
        launch: &mut Launch,
        own: &Settings,
        with: &Settings,
        note: &rust_dos::almanac_note::Note,
    ) -> Result<(), String> {
        let path = launch.dir.join(format!("{}.conf", launch.id));
        let file = match std::fs::read_to_string(&path) {
            Ok(text) => {
                launch.text = text;
                Ok(())
            }
            Err(e) => Err(format!("cannot read {}: {}", path.display(), e)),
        };
        launch.text = rust_dos::almanac_lookup::noted_profile(&launch.text, own, with, note);
        // A profile that is gone isn't made again.
        file?;
        config::replace_file(&path, launch.text.as_bytes())
    }

    /// Keep the program that the game `id` ran, if its profile doesn't name
    /// one and doesn't only run its installer.
    pub(crate) fn name_program(&self, id: &str, program: &str) -> Result<(), String> {
        let (text, dir) = self.game_profile(id)?;
        let Some(text) = rust_dos::almanac_lookup::with_program(&text, &dir, program) else {
            return Ok(());
        };
        let path = dir.join(format!("{}.conf", id));
        config::replace_file(&path, text.as_bytes())
    }

    /// Whether a game can be looked up in this run, if only after a
    /// question. A game's profile can switch the lookup off, not on: that
    /// the player agreed is in none of the settings (`Consent`).
    pub(crate) fn may_look_up(&self) -> bool {
        self.consent.given(self.settings, Request::Lookups) || self.lookup_open()
    }

    /// Whether the player has to be asked before a game is looked up.
    pub(crate) fn lookup_open(&self) -> bool {
        self.consent.open(&self.saved.settings, Request::Lookups)
    }

    /// What to ask the player before anything goes out: about the check
    /// for a newer version as Rust-DOS starts (`versions`), and about
    /// lookups with it, or once a game `waits` to be looked up. Not for a
    /// game whose configuration somebody validated, which needs none.
    pub(crate) fn consent_due(&self, versions: bool, plays: bool, waits: bool) -> Option<Question> {
        let start = versions && self.consent.open(&self.saved.settings, Request::Versions);
        if !start && !waits {
            return None;
        }
        // The game that starts is in `look_up` if it is to be looked up.
        let starts = match plays {
            true => self.look_up.is_some(),
            false => !self.own_known_good(),
        };
        let wanted = Question { versions: start, lookups: waits || starts };
        let question = self.consent.question(&self.saved.settings, wanted);
        (!question.is_empty()).then_some(question)
    }

    /// The player's `answer`, for this run and the later ones
    /// (`Consent::keep`). The settings below a game that plays get it too:
    /// they come back as it ends, and the next save would write them over
    /// it, or the answer into the game's profile.
    pub(crate) fn keep_consent(&mut self, answer: Answer) -> Result<(), String> {
        answer.apply(self.settings);
        answer.apply(&mut self.saved.settings);
        if let Some(game) = self.game.as_mut() {
            for settings in [&mut game.base, &mut game.below, &mut game.saved] {
                answer.apply(settings);
            }
        }
        self.consent.keep(answer)
    }

    /// The player wants no game looked up any more.
    pub(crate) fn turn_almanac_off(&mut self) -> Result<(), String> {
        self.keep_consent(Answer {
            versions: None,
            lookups: Some(false),
        })
    }

    /// Launch the game `id` from its profile `text` in the folder `dir`:
    /// its settings over these, its drives over theirs, and the commands
    /// that start it.
    pub(crate) fn start_game(&mut self, id: &str, text: &str, dir: &std::path::Path) -> Result<String, String> {
        // The prompt starts its program before the next `AutoApply::step`,
        // and doesn't wait with it. A game that is still being looked up
        // doesn't start any more.
        self.cpu.almanac.auto = false;
        self.cpu.almanac.looking_up = false;
        self.cpu.almanac.variant = false;
        let base = self.saved.settings.clone();
        let mut prepared = crate::startup::prepare_game(self.args, id, &base, text, dir)?;
        // Keep the effective base's depth for F2. It may have come
        // from the linked launcher. Only a profile's own depth setting
        // replaces a choice made in Display Properties.
        let mut save_base = base.clone();
        save_base.win32_depth = prepared.settings.win32_depth;
        let kept = !prepared.own_win32_depth
            && rust_dos::hardware::keep_depth_pick(self.cpu, &mut prepared.settings, self.settings)
                .is_some();
        // A launcher's --fullscreen or --windowed holds for the whole run,
        // over the profile's `fullscreen` line too. The profile keeps its
        // line, as saving writes only what changed from these settings.
        if let Some(on) = self.args.fullscreen_choice() {
            prepared.settings.fullscreen = on;
        }
        // A missing folder or image is told before anything changes, with
        // the line to change, instead of the game's commands failing at the
        // prompt or running on the drives from before. The Games page's
        // status line and the notice have room for one line, so the whole
        // of it goes to the terminal and the log.
        let file = dir.join(format!("{}.conf", id));
        if let Err(missing) = crate::path_errors::check_profile_drives(&file, &prepared.drives) {
            eprintln!("{}", missing.text);
            self.cpu.bus.log_string(&format!("[CONFIG] {}", missing.text));
            return Err(missing.summary(&format!("games/{}.conf", id)));
        }
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
        crate::config_file::tell_left_out(self.cpu, &prepared.warnings);
        for warning in &prepared.warnings {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, warning));
        }
        let games = self.saved.file.as_deref().and_then(|f| games_dir(Some(f)));
        let saves = games.map(|games| games::saves_dir(&games));
        let game_saves = match &saves {
            Some(saves) => games::overlay_drives(&mut prepared, id, saves)?,
            None => None,
        };
        for name in rust_dos::hardware::restart_settings(self.started, &prepared.settings) {
            let warning =
                format!("games/{}.conf: {} takes effect when rust-dos starts again", id, name);
            config_warning(self.cpu, &warning);
        }
        if let Err(e) = self.apply(&prepared.settings) {
            config_warning(self.cpu, &e);
        }
        if let Some(e) = rust_dos::hardware::resize_memory(self.cpu, &prepared.settings.memory()) {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, e));
        }
        let (lan, problems) = games::start_lan(self.cpu, &prepared.settings);
        for problem in problems {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, problem));
        }
        let programs_before = self.cpu.programs_loaded;
        self.cpu.almanac.last_program = None;
        let replaced = games::drives_before(self.cpu);
        let failed = {
            let (drives, near) = (&prepared.drives, prepared.near.as_deref());
            games::mount_profile_drives(self.cpu, drives, game_saves, near)
        };
        self.cpu.bus.disk.guard.give_drives(&prepared.boots);
        if !failed.is_empty() {
            // A drive that can't be set up ends the start, as a missing
            // path does above: the game would run without it. The rest
            // goes back as it was.
            let text = format!("games/{}.conf: {}", id, failed.join("; "));
            eprintln!("[CONFIG] {}", text);
            self.cpu.bus.log_string(&format!("[CONFIG] {}", text));
            self.end_game(games::ActiveGame {
                to_name: Vec::new(),
                id: id.to_string(),
                name: prepared.name,
                saved: prepared.settings,
                base,
                below: prepared.base,
                replaced,
                programs_before,
                input: None,
                pad: None,
                choose_after: false,
                installs: false,
                saves_lock: prepared.saves_lock,
                lan,
            });
            return Err(text);
        }
        self.cpu.bus.config_dir = std::path::absolute(dir).ok();
        for warning in games::start(self.cpu, &prepared.install, prepared.registry.as_deref()) {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, warning));
        }
        self.cpu.queue_batch_lines(&prepared.autoexec);
        self.cpu.bus.log_string(&format!("[CONFIG] Launching the game {} (games/{}.conf)", prepared.name, id));
        // What RetroAchievements knows the game by.
        let hash = prepared.achievements.as_deref().and_then(|value| {
            games::achievements_hash(value, dir, rust_dos::hostdirs::home_dir().as_deref())
                .map_err(|e| {
                    if self.settings.achievements.enabled {
                        config_warning(self.cpu, &format!("games/{}.conf: achievements: {}", id, e));
                    }
                })
                .ok()
        });
        self.achievements.game_started(hash, &prepared.name);
        let message = format!("Starting {}", prepared.name);
        let (pad, pad_warnings) = rust_dos::padmap::PadMapping::parse(&prepared.pad);
        let (input, warnings) =
            ActiveGame::game_keys(prepared.input.as_deref(), prepared.game_command.as_deref());
        let warnings: Vec<String> = warnings.into_iter().chain(pad_warnings).collect();
        for warning in warnings {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, warning));
        }
        let saved = rust_dos::hardware::profile_started(
            self.cpu,
            &prepared.settings,
            &save_base,
            kept,
            prepared.own_win32_depth,
        );
        self.saved.launcher = prepared.launcher;
        let hotkeys = prepared.settings.hotkeys.table();
        let key = hotkeys.key_text(rust_dos::hotkeys::Action::SettingsWindow);
        let notice = prepared.settings.known_good_notice;
        let meta = rust_dos::metadata::started(self.cpu, &file, notice, key.as_deref());
        self.saved.show_metadata(meta, prepared.settings.known_good_notice);
        self.saved.report_sources(self.cpu, Some(id));
        *self.game = Some(ActiveGame {
            to_name: Vec::new(),
            id: id.to_string(),
            name: prepared.name,
            saved,
            base,
            below: prepared.base,
            replaced,
            programs_before,
            input,
            pad,
            choose_after: false,
            installs: rust_dos::make_config::installer_only(text).is_some(),
            saves_lock: prepared.saves_lock,
            lan,
        });
        Ok(message)
    }

    /// Launch the game `id`, just made from what was dropped, after asking
    /// about drives outside its folder.
    fn launch_new(&mut self, id: &str) -> Result<String, String> {
        if let Some(asked) = self.outside_drives(id) {
            *self.outside = Some(id.to_string());
            return Ok(format!("{}: choose whether it may use its drives", asked.name));
        }
        self.launch_game(id)
    }

    /// A file or folder dropped onto the window: a game set up for DOSBox
    /// is imported and launched, a folder or disk image mounted, a CD image
    /// put in the CD-ROM drive, a floppy in A:, and a program run from its
    /// folder. Returns what to tell the user.
    pub(crate) fn dropped(&mut self, path: &std::path::Path) -> String {
        use rust_dos::import::drop::{DropAction, drop_action};
        // While a batch file runs, such as the startup commands, the letters
        // their MOUNT and IMGMOUNT lines take are kept for them: a TSR or a
        // tool those lines start before a MOUNT would otherwise let a drop
        // take the letter, and the MOUNT fail.
        let reserved: Vec<u8> = if self.cpu.batch.is_active() {
            crate::config_file::startup_mount_drives(self.cpu, self.saved)
        } else {
            Vec::new()
        };
        let free = |cpu: &Cpu| {
            (3..LASTDRIVE - 1).find(|&d| !cpu.bus.disk.is_mounted(d) && !reserved.contains(&d))
        };
        let mount = |host: &mut Self, drive: Option<u8>, path: &std::path::Path, kind: DriveKind| -> Result<u8, String> {
            let drive = drive.ok_or("There is no free drive letter")?;
            let spec = MountSpec { drive, path: path.to_path_buf(), opts: disk::MountOptions { kind, ..Default::default() } };
            host.mount(spec, true).map(|_| drive)
        };
        let name = |path: &std::path::Path| path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let result = match drop_action(path) {
            DropAction::ImportGame(source) => {
                // A game that is imported but can't start says why.
                self.import_game(&source).map(|(id, _)| self.launch_new(&id).unwrap_or_else(|e| e))
            }
            DropAction::MountFolder(dir) => {
                mount(self, free(self.cpu), &dir, DriveKind::HardDisk).map(|d| format!("{}: is {}", disk::drive_letter(d), name(&dir)))
            }
            DropAction::Disc(image) => {
                let cd = self.cpu.bus.disk.drives_of_kind(DriveKind::CdRom).first().copied();
                if let Some(drive) = self.changes_disc(cd) {
                    return self.insert_disc(drive, &image, Picked::Named).unwrap_or_else(|e| e);
                }
                let drive = cd.or_else(|| free(self.cpu));
                mount(self, drive, &image, DriveKind::CdRom).map(|d| format!("{}: has {}", disk::drive_letter(d), name(&image)))
            }
            DropAction::Floppy(image) if self.changes_disc(Some(0)).is_some() => {
                self.insert_disc(0, &image, Picked::Named)
            }
            DropAction::Floppy(image) => mount(self, Some(0), &image, DriveKind::Floppy).map(|_| format!("A: has {}", name(&image))),
            DropAction::HardDisk(image) => {
                mount(self, free(self.cpu), &image, DriveKind::HardDisk).map(|d| format!("{}: is {}", disk::drive_letter(d), name(&image)))
            }
            DropAction::Run(program) => {
                let dir = program.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
                // The drive's root is kept canonical (`\\?\C:\...` on
                // Windows), the program's folder as it was given.
                let canonical = std::fs::canonicalize(&dir).ok();
                let same = |root: &std::path::Path| {
                    root == dir
                        || canonical.is_some() && std::fs::canonicalize(root).ok() == canonical
                };
                let mounted = self
                    .cpu
                    .bus
                    .disk
                    .mounted_drives()
                    .into_iter()
                    .find(|d| d.root.as_deref().is_some_and(same));
                let drive = match mounted {
                    Some(info) => Ok(info.drive),
                    None => mount(self, free(self.cpu), &dir, DriveKind::HardDisk),
                };
                drive.map(|d| {
                    if !self.cpu.shell_idle() || self.cpu.batch.is_active() || self.cpu.shell_wait.is_some() {
                        return format!("{}: is {}; quit the program running to start {}", disk::drive_letter(d), name(&dir), name(&program));
                    }
                    let letter = disk::drive_letter(d);
                    let start = rust_dos::launch::program_commands(
                        &self.cpu.bus.disk,
                        d,
                        &name(&program),
                    );
                    self.cpu.queue_batch_lines(start);
                    format!("Starting {} from {}:", name(&program), letter)
                })
            }
            DropAction::Package(package) => (|| {
                let dir = games_dir(self.saved.file.as_deref())
                    .ok_or("Packages become games in the games folder beside the configuration file, and there is none (--no-config)")?;
                let (id, game, warnings) = games::add_package(&dir, &package)?;
                crate::config_file::tell_left_out(self.cpu, &warnings);
                for warning in &warnings {
                    self.cpu.bus.log_string(&format!("[CONFIG] Import of {}: {}", game, warning));
                }
                Ok(self.launch_new(&id).unwrap_or_else(|e| format!("{} is a game on the Games page: {}", game, e)))
            })(),
            DropAction::Nothing(e) => Err(e),
        };
        result.unwrap_or_else(|e| e)
    }

    /// Ctrl+F4: the next disc. Returns what to tell the player, and the
    /// drive whose disc they have to pick, if one has to be.
    pub(crate) fn next_disc(&mut self) -> (Vec<String>, Option<u8>) {
        let within = self.game_folder();
        let lines = match self.cpu.bus.next_disc(within.as_deref()) {
            NextDisc::Changed(lines) => lines,
            NextDisc::Choose(drive) => return (Vec::new(), Some(drive)),
            NextDisc::Nothing => {
                return (vec![self.cpu.bus.no_disc_text()], None);
            }
        };
        for (_, line) in &lines {
            eprintln!("[DISK] {}", line);
            self.cpu.bus.log_string(&format!("[DISK] {}", line));
        }
        let key = self.swap_key();
        let (bus, key) = (&mut self.cpu.bus, key.as_deref());
        let messages = self
            .disc_notices
            .key_changed(bus, lines, key, within.as_deref());
        (messages, None)
    }

    /// What to tell the player who changed the disc in `drive`.
    fn disc_changed(&mut self, drive: u8) -> String {
        let key = self.swap_key();
        let within = self.game_folder();
        self.disc_notices.changed(&mut self.cpu.bus, drive, key.as_deref(), within.as_deref())
    }

    /// What to tell of the discs that went in at a game's start or by a
    /// command (`Notices::went_in`).
    pub(crate) fn discs_went_in(&mut self) -> Vec<String> {
        if self.cpu.bus.disks_in == 0 {
            return Vec::new();
        }
        let key = self.swap_key();
        let within = self.game_folder();
        self.disc_notices.went_in(&mut self.cpu.bus, key.as_deref(), within.as_deref())
    }

    fn swap_key(&self) -> Option<String> {
        self.settings.hotkeys.table().key_text(rust_dos::hotkeys::Action::SwapDisk)
    }

    /// The drive that a disc or floppy dropped on the window while a
    /// program runs goes into in place of the one in it, if there is one.
    fn changes_disc(&self, drive: Option<u8>) -> Option<u8> {
        drive.filter(|d| self.program_running() && self.cpu.bus.disc_drives().contains(d))
    }

    /// A game has ended: the settings and drives from before it.
    /// The folder of the save states' slots: the game's, or the machine's
    /// without one.
    pub(crate) fn slot_dir(&self) -> Result<PathBuf, String> {
        let root = self.states.as_deref().ok_or("There is no folder for save states")?;
        Ok(slots::slot_dir(root, self.game.as_ref().map(|g| g.id.as_str())))
    }

    /// The machine's state now, with its header and picture.
    fn capture_state(&mut self) -> (slots::Header, video::Frame, Vec<u8>) {
        let game = self.game.as_ref().map(|g| (g.id.as_str(), g.name.as_str()));
        // The hardware in place, not a change waiting for the program to end.
        let hardware = self.machine.settings(self.settings);
        let mut picture = self.picture.clone();
        // The OpenGL renderer draws the 3dfx card's picture: the one in its
        // memory for the thumbnail.
        if let Some(v) = &mut self.cpu.bus.voodoo
            && v.output()
            && !v.picture_wanted()
        {
            v.set_software_picture(true);
            v.prepare_display();
            v.render_memory(&mut picture.rgba, picture.width as usize);
            v.set_software_picture(false);
        }
        let mut header = slots::header(self.cpu, &hardware, game);
        header.deterministic = self.deterministic.map(|start| start.format("%Y-%m-%d %H:%M:%S").to_string());
        (header, picture, savestate::machine::save_to_file(self.cpu))
    }

    /// Save the machine to slot `slot`. Its state is taken now; a thread
    /// packs it and writes the file, and says on `state_done` when it has.
    pub(crate) fn save_slot(&mut self, slot: u8) -> Result<(), String> {
        let path = slots::slot_path(&self.slot_dir()?, slot);
        let (mut header, picture, state) = self.capture_state();
        savestate::overlays::check(self.cpu, &path, false)?;
        // A booted system's disks as they are, beside its state.
        savestate::disks::delete_copies(&path);
        savestate::overlays::delete(&path);
        for note in savestate::disks::save_copies(self.cpu, &path)? {
            self.cpu.bus.log_string(&format!("[STATE] {}", note));
        }
        // An overlay that goes when the emulator ends, beside it too.
        if let Some(media) = header.media.as_mut() {
            for note in savestate::overlays::save(self.cpu, &path, media, false)? {
                self.cpu.bus.log_string(&format!("[STATE] {}", note));
            }
        }
        let done = self.state_done.clone();
        self.cpu.bus.log_string(&format!("[STATE] Saving to {}", path.display()));
        std::thread::spawn(move || {
            let data = slots::encode(&header, &slots::thumbnail(&picture), &state);
            let result = slots::write_file(&path, &data).map(|()| format!("Saved to slot {}", slot));
            let _ = done.send(result);
        });
        Ok(())
    }

    /// Save the machine to the file `path`, now. Returns the state's header.
    /// `contents` records what is on the writable drives as well, which
    /// reads every file on them (a `check_files` save, media.rs).
    /// `overlays` copies the folder drives' overlay folders beside the
    /// state (a debug server's save, savestate/overlays.rs); without it
    /// only those in new folders of the run's, which go when it ends.
    pub(crate) fn save_file(
        &mut self,
        path: &std::path::Path,
        contents: bool,
        overlays: bool,
    ) -> Result<slots::Header, String> {
        let (mut header, picture, state) = self.capture_state();
        savestate::overlays::check(self.cpu, path, overlays)?;
        savestate::disks::delete_copies(path);
        savestate::overlays::delete(path);
        for note in savestate::disks::save_copies(self.cpu, path)? {
            self.cpu.bus.log_string(&format!("[STATE] {}", note));
        }
        // A slot's save copies only those in new folders of the run's.
        if let Some(media) = header.media.as_mut() {
            for note in savestate::overlays::save(self.cpu, path, media, overlays)? {
                self.cpu.bus.log_string(&format!("[STATE] {}", note));
            }
        }
        // After the copies, which make the state's folder.
        if contents && let Some(media) = header.media.as_mut() {
            savestate::media::add_contents(self.cpu, media, path, |_| true);
        }
        slots::write_file(path, &slots::encode(&header, &slots::thumbnail(&picture), &state))?;
        self.cpu.bus.log_string(&format!("[STATE] Saved to {}", path.display()));
        Ok(header)
    }

    /// Load the save state file `path`: the hardware it was saved with
    /// first, as the settings have it, then the machine.
    fn load_file(&mut self, path: &std::path::Path) -> Result<slots::Header, String> {
        let (mut header, state) = self.read_state(path)?;
        // A debug server's state with an overlay: in a new folder.
        let recorded = header.media.clone();
        let placements = savestate::overlays::plan(path, header.media.as_deref_mut(), &[])?;
        savestate::overlays::put(&placements)?;
        self.cpu.bus.disk.overlays_from_state = placements.iter().map(|p| (p.drive, p.folder.clone())).collect();
        let loaded = self.load_state(path, header, &state);
        self.cpu.bus.disk.overlays_from_state.clear();
        if loaded.is_err() {
            savestate::overlays::undo(&placements);
        }
        let mut header = loaded?;
        header.media = recorded;
        Ok(header)
    }

    /// Load the save state file `path` for the debug server. Returns the
    /// header and how the state's hardware settings and media differ from
    /// this machine's. A plain load brings the state's own hardware, as
    /// `load_file` does. A `strict_match` load takes only a state of this
    /// machine: one of other hardware or media, or without a record of its
    /// media, is refused (409) with what differs. A `check_files` load of
    /// a state that records what was on the writable drives (a
    /// `check_files` save's) compares them with the files now, and the
    /// changed files are differences like the others. The third list names
    /// the writable drives a `check_files` load couldn't check, as the
    /// state has no record of what was on them. Without `check_files` no
    /// file is read. `folders` takes the state's folder drives it names as
    /// mounted from other host folders: they are compared (and with
    /// `check_files` their files) as if the state had been saved with them,
    /// and the load leaves the drives mounted from them. A drive's overlay
    /// that the state carries goes in the folder `overlays` names for it,
    /// or a new folder of this run's (savestate/overlays.rs); the fourth
    /// list says where each went. The header returned has the folders the
    /// state records.
    #[allow(clippy::type_complexity)]
    pub(crate) fn load_for_debugger(
        &mut self,
        path: &std::path::Path,
        strict_match: bool,
        check_files: bool,
        folders: &[(u8, PathBuf)],
        overlays: &[(u8, PathBuf)],
    ) -> Result<(slots::Header, Vec<String>, Vec<String>, Vec<(u8, PathBuf)>), (u16, serde_json::Value)> {
        // Whatever failed, the machine, its settings and hardware are as they were.
        let failed = |e: String| (400, serde_json::json!({"error": e, "loaded": false, "unchanged": true}));
        let (mut header, state) = self.read_state(path).map_err(failed)?;
        // The media as the state records them, for the reply.
        let recorded = header.media.clone();
        if !folders.is_empty() {
            let media = header.media.as_mut().ok_or_else(|| {
                failed(format!("the state doesn't record its media (saved by rust-dos {}), so folders can't be taken", header.version))
            })?;
            savestate::media::relocate(media, folders).map_err(failed)?;
        }
        let placements = savestate::overlays::plan(path, header.media.as_deref_mut(), overlays).map_err(failed)?;
        // Outside deterministic mode a load keeps the speed this machine
        // runs at (see `load_state`), so the state's isn't compared. In
        // the mode the load brings it, and it is.
        let mut compared = self.settings.clone();
        if self.deterministic.is_none() {
            compared.cycles = slots::machine_settings(&header.machine, self.settings).cycles;
        }
        let this_machine = self.machine.settings(&compared);
        let mut differences = slots::machine_differences(&header.machine, &this_machine);
        let ram_mb = self.cpu.bus.ram().len() >> 20;
        differences.extend(slots::memory_difference(header.memsize, ram_mb));
        // The machine's clock is the mode's start plus emulated time.
        let start = self.deterministic.map(|start| start.format("%Y-%m-%d %H:%M:%S").to_string());
        differences.extend(slots::mode_difference(header.deterministic.as_deref(), start.as_deref()));
        if strict_match {
            savestate::media::forget(self.cpu);
        }
        let mut unchecked = Vec::new();
        match &header.media {
            Some(media) => {
                let mut now = savestate::media::of(self.cpu);
                if check_files {
                    // What is on the drives the state has a record of, but
                    // for those whose overlay it carries: what they show
                    // once loaded comes next.
                    let recorded = |m: &savestate::media::Medium| {
                        media.iter().any(|saved| saved.drive == m.drive && savestate::media::has_contents(saved))
                            && savestate::overlays::carried(path, media, &m.drive).is_none()
                    };
                    savestate::media::add_contents(self.cpu, &mut now, path, recorded);
                    // A drive whose overlay the state carries shows, once
                    // loaded, its folder with the copy's changes.
                    for saved in media.iter().filter(|m| m.files.is_some()) {
                        let side = savestate::overlays::carried(path, media, &saved.drive);
                        let (Some(side), Some(below)) = (side, &saved.folder) else { continue };
                        if let Some(medium) = now.iter_mut().find(|m| m.drive == saved.drive) {
                            let below = std::path::Path::new(below);
                            let guard = &self.cpu.bus.disk.guard;
                            medium.files =
                                savestate::overlays::shown_files(below, &side, path, guard);
                        }
                    }
                }
                // Without `check_files` the machine's media have no record of
                // their files, so the state's isn't compared.
                differences.extend(savestate::media::differences(media, &now));
                if check_files {
                    let copied = |key: &str| savestate::disks::saved_of(path, key).is_some();
                    unchecked = savestate::media::unrecorded(media, copied);
                }
            }
            None if strict_match => differences.push(format!(
                "the state doesn't record its media (saved by rust-dos {}), so they can't be checked",
                header.version
            )),
            None => {}
        }
        if strict_match && !differences.is_empty() {
            let error = format!("{} doesn't match this machine; nothing was loaded", path.display());
            return Err((409, serde_json::json!({"error": error, "loaded": false, "unchanged": true, "differences": differences})));
        }
        savestate::overlays::put(&placements).map_err(failed)?;
        self.cpu.bus.disk.folders_from_state = folders.to_vec();
        self.cpu.bus.disk.overlays_from_state = placements.iter().map(|p| (p.drive, p.folder.clone())).collect();
        let loaded = self.load_state(path, header, &state);
        self.cpu.bus.disk.folders_from_state.clear();
        self.cpu.bus.disk.overlays_from_state.clear();
        if loaded.is_err() {
            savestate::overlays::undo(&placements);
        }
        let mut header = loaded.map_err(failed)?;
        header.media = recorded;
        let placed = placements.into_iter().map(|p| (p.drive, p.folder)).collect();
        Ok((header, differences, unchecked, placed))
    }

    /// The header and machine's state of the save state file `path`, if
    /// this machine can take it.
    fn read_state(&mut self, path: &std::path::Path) -> Result<(slots::Header, Vec<u8>), String> {
        if self.achievements.hardcore_active() {
            return Err("hardcore mode: no save states while RetroAchievements plays".to_string());
        }
        let data = slots::read_file(path)?;
        slots::decode(&data)
    }

    /// Load the state `state` of the file `path`, with its header: the
    /// hardware it was saved with first, then the machine. A load that
    /// fails puts back the settings and hardware from before it, and the
    /// machine as it was.
    fn load_state(&mut self, path: &std::path::Path, header: slots::Header, state: &[u8]) -> Result<slots::Header, String> {
        let (old_settings, old_hardware) = (self.settings.clone(), self.machine.clone());
        // With the memory the state has, which it brings (bus/state.rs).
        let mut hardware = slots::loaded_settings(&header, self.settings)?;
        // The speed isn't the machine's hardware: outside deterministic
        // mode the machine goes on at the speed it runs at (`--cycles`,
        // the configuration's, the last one the window or /api/speed set).
        if self.deterministic.is_none() {
            hardware.cycles = self.settings.cycles;
        }
        // What `max` had tuned the speed to on this host.
        let rate = self.cpu.bus.clock.cycles_per_ms();
        // A failed `machine::load` puts the machine back by itself; the
        // machine from before is needed only when the hardware changes.
        let changes = hardware != old_settings || self.machine.differs(&hardware);
        let before = changes.then(|| savestate::machine::save(self.cpu));
        if let Err(e) = self.apply(&hardware) {
            config_warning(self.cpu, &e);
        }
        if self.machine.differs(self.settings) {
            for warning in self.machine.apply(self.cpu, self.settings) {
                config_warning(self.cpu, &warning);
            }
        }
        // A booted system's disks come back from what the state file keeps
        // of them, if the journals don't reach back to the state.
        savestate::disks::offer_copies(self.cpu, path);
        let loaded = savestate::machine::load(self.cpu, state).map_err(|e| e.to_string());
        savestate::disks::withdraw(self.cpu);
        if let Err(e) = loaded {
            if let Some(before) = before {
                if let Err(e) = self.apply(&old_settings) {
                    config_warning(self.cpu, &e);
                }
                savestate::machine::roll_back(self.cpu, self.machine, &old_hardware, &old_settings, &before);
            }
            self.cpu.bus.log_string(&format!("[STATE] {} wasn't loaded: {}", path.display(), e));
            return Err(e);
        }
        // `loaded_settings` leaves `memsize` unset only where the state's
        // size is the default for its hardware, and `cpu` unset where the
        // state's processor is the default for its display adapter.
        self.cpu.bus.memory_derived = hardware.memsize.is_none();
        self.cpu.bus.cpu_derived = hardware.cpu.is_none();
        // Deterministic mode runs at the speed the machine's state brought
        // (a state saved at auto or max brings the speed it had then), so
        // the run from the state is the same whatever this machine ran at.
        if self.deterministic.is_some() {
            let speed = CpuSpeed::Fixed(self.cpu.bus.clock.cycles_per_ms());
            if self.settings.cycles != speed {
                self.settings.cycles = speed;
                self.pacer.set_speed(speed);
            }
        } else {
            // The clock came back with the state's rate. A fixed speed
            // and `max` go on at the rate they had; `auto` starts its
            // search over from the state's, the rate it had found for the
            // program at that point (or the one the state was saved at).
            match self.settings.cycles {
                CpuSpeed::Fixed(n) => self.cpu.bus.set_cycles_per_ms(n),
                CpuSpeed::Max => self.cpu.bus.set_cycles_per_ms(rate),
                CpuSpeed::Auto(_) | CpuSpeed::Range(_) => {}
            }
        }
        // The state's time stamp counter goes on at this machine's speed.
        self.cpu.set_tsc_speed(self.settings.cycles);
        self.pacer.rebase(&mut self.cpu.bus, std::time::Instant::now());
        self.pacer.forget_held_sound(&mut self.cpu.bus);
        *self.state_loaded = true;
        self.cpu.bus.log_string(&format!("[STATE] Loaded {} (saved {})", path.display(), header.saved));
        Ok(header)
    }

    /// Load slot `slot`. A slot without a file is "empty", as the slot
    /// list calls it.
    pub(crate) fn load_slot(&mut self, slot: u8) -> Result<slots::Header, String> {
        let path = slots::slot_path(&self.slot_dir()?, slot);
        if !path.exists() {
            return Err("empty".to_string());
        }
        self.load_file(&path)
    }

    /// RetroAchievements' login: kept in the settings, and in the
    /// configuration file (not a game's profile), without the password.
    pub(crate) fn keep_token(&mut self, username: &str, token: &str) -> Result<(), String> {
        let set = |s: &mut Settings| {
            s.achievements.username = username.to_string();
            s.achievements.token = token.to_string();
        };
        set(self.settings);
        if let Some(game) = self.game.as_mut() {
            set(&mut game.base);
            set(&mut game.saved);
        }
        let before = self.saved.settings.clone();
        set(&mut self.saved.settings);
        let Some(path) = self.saved.file.clone() else { return Ok(()) };
        let home = rust_dos::hostdirs::home_dir();
        config::save(&path, &before, &self.saved.settings, &[], home.as_deref(), config::Saving::Changes)
    }

    /// The front end's part of closing the program: the pad mapper and
    /// autoinput stop, the game ends and every key comes up. The settings
    /// window's close and the debug server's reboot_shell both do this.
    pub(crate) fn release_program(&mut self) {
        if let Some(mut mapper) = self.padmap.take() {
            mapper.release(&mut self.cpu.bus);
        }
        if let Some(mut input) = self.autoinput.take() {
            input.stop(self.cpu);
        }
        if std::mem::take(self.autoinput_fast) {
            self.pacer.set_fast_forward(false, &self.cpu.bus.clock, std::time::Instant::now());
            self.cpu.bus.mixer.fast_forward = false;
        }
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
        keyboard::release_all(&mut self.cpu.bus);
    }

    pub(crate) fn end_game(&mut self, game: ActiveGame) {
        self.saved.launcher = None;
        self.saved.title = self.saved.own_title.clone();
        self.saved.report_sources(self.cpu, None);
        self.cpu.bus.log_string(&format!("[CONFIG] The game {} has ended", game.name));
        self.achievements.game_ended();
        self.cpu.bus.config_dir = config_dir(self.saved.file.as_deref());
        let mut base = game.base.clone();
        // Display Properties' pick stays (`hardware::keep_depth_pick`).
        rust_dos::hardware::keep_depth_pick(self.cpu, &mut base, self.settings);
        if let Err(e) = self.apply(&base) {
            config_warning(self.cpu, &e);
        }
        if let Some(e) = rust_dos::hardware::resize_memory(self.cpu, &base.memory()) {
            config_warning(self.cpu, &e);
        }
        games::end_lan(self.cpu, &game);
        for e in games::restore_drives(self.cpu, game.replaced) {
            config_warning(self.cpu, &e);
        }
        games::tell_ended(self.cpu, &game.name);
    }
}

impl Host for MainHost<'_, '_> {
    fn apply(&mut self, new: &Settings) -> Result<Option<String>, String> {
        // Deterministic mode keeps the speed it has where the settings (a
        // game's profile, the window) ask for auto or max.
        let pinned;
        let new = match new.cycles {
            CpuSpeed::Auto(_) | CpuSpeed::Range(_) | CpuSpeed::Max if self.deterministic.is_some() => {
                pinned = Settings { cycles: CpuSpeed::Fixed(self.cpu.bus.clock.cycles_per_ms()), ..new.clone() };
                &pinned
            }
            _ => new,
        };
        let old = std::mem::replace(self.settings, new.clone());
        let shown = |s: &Settings| (s.scale, s.fullscreen, s.aspect, s.filter, (s.upscaler, s.shader), s.crt, s.monochrome, s.voodoo.scale_shader);
        if shown(new) != shown(&old) {
            self.display.apply(new)?;
        }
        // The 3D scene opened, closed or changed (a scene file is read again
        // once it is written again, an update downloaded in its place); the
        // first of what it has to say is shown, unless the machine has more
        // to say.
        let mut vr_note = None;
        if new.vr != old.vr || new.vr.scene.is_some() {
            for note in self.display.apply_vr(&new.vr) {
                self.cpu.bus.log_string(&note);
                vr_note.get_or_insert_with(|| note.trim_start_matches("[VR] ").to_string());
            }
        }
        if new.cycles != old.cycles {
            self.pacer.set_speed(new.cycles);
            self.pacer.forget_held_sound(&mut self.cpu.bus);
            self.cpu.set_tsc_speed(new.cycles);
            // A speed `auto` found to go back to isn't the new setting's.
            self.cpu.bus.activity.work_return = None;
            if let Some(rate) = new.cycles.switched_from(self.cpu.bus.clock.cycles_per_ms()) {
                self.cpu.bus.set_cycles_per_ms(rate);
            }
        }
        if new.auto_fps != old.auto_fps {
            self.pacer.set_auto_fps(new.auto_fps);
        }
        if new.auto_busy_os != old.auto_busy_os {
            self.pacer.set_busy_os(new.auto_busy_os);
        }
        rust_dos::hardware::apply_running(self.cpu, new, &old);
        if new.keyboard_layout != old.keyboard_layout {
            apply_keyboard_layout(self.cpu, new.keyboard_layout);
        }
        // The settings window's key, which the box above the prompt and the
        // machine's notices name, and the hotkey list's, which the box
        // names.
        if new.hotkeys != old.hotkeys {
            let table = new.hotkeys.table();
            let window = rust_dos::hotkeys::Action::SettingsWindow;
            self.cpu.startup.settings_key = table.key_text(window);
            let help = rust_dos::hotkeys::Action::HotkeyHelp;
            self.cpu.startup.help_key = table.key_text(help);
        }
        if new.achievements != old.achievements {
            self.achievements.apply(&new.achievements);
        }
        // Last of what applies at once: a device that refuses the new size
        // ends the call with the error, after the other settings above
        // have reached the machine.
        if new.audio_buffer != old.audio_buffer
            && let Some(device) = &mut self.cpu.bus.audio_device
        {
            device.set_buffer(new.audio_buffer)?;
            // A new block size empties the device's queue: no stall of the
            // host to keep the queue longer for, whatever the machine is
            // doing (a game's own settings come in while it runs).
            self.cpu.bus.audio_feed.restart();
        }
        // A MIDI module that can't play takes the ROMs picked for it at once.
        if new.sound != old.sound {
            let sound = &mut self.machine.sound;
            rust_dos::sound::look_for_module(self.cpu, sound, &new.sound);
        }
        if !self.machine.differs(new) {
            return Ok(vr_note);
        }
        if !self.cpu.shell_idle() {
            return Ok(Some(config_ui::pending_note(self.machine.video, new).to_string()));
        }
        match self.machine.apply(self.cpu, new).into_iter().next() {
            Some(problem) => Err(problem),
            None => Ok(None),
        }
    }

    fn mount(&mut self, spec: MountSpec, replace: bool) -> Result<PathBuf, String> {
        self.cpu.bus.log_string(&format!(
            "[CONFIG] Settings window: mount {} {}",
            disk::drive_name(spec.drive),
            spec.path.display()
        ));
        // The discs a running program had in the drive stay to go back to.
        let one = spec.opts.more_images.is_empty()
            && matches!(spec.opts.kind, DriveKind::CdRom | DriveKind::Floppy);
        let keeps = replace && one && self.program_running();
        let before = self.cpu.bus.disk.discs(spec.drive).filter(|_| keeps);
        let mounted = self.cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts, replace)?;
        if let Some(before) = before {
            self.cpu.bus.keep_discs(spec.drive, &before);
        }
        Ok(mounted)
    }

    fn insert_disc(
        &mut self,
        drive: u8,
        path: &std::path::Path,
        picked: Picked,
    ) -> Result<String, String> {
        let done = self.cpu.bus.insert_disc(drive, path, picked);
        let line = done.clone().unwrap_or_else(|e| e);
        self.cpu.bus.log_string(&format!("[DISK] {}", line));
        done.map(|_| self.disc_changed(drive))
    }

    fn game_folder(&self) -> Option<PathBuf> {
        let game = self.game.as_ref()?;
        // What its own drives were mounted from has it in common: not the
        // drives that were there before it, nor a disc the player put in,
        // either of which can be anywhere.
        let before = |drive: u8| {
            let drive = game.replaced.iter().find(|before| before.drive == drive)?;
            drive.mount.clone()
        };
        let drives = self.cpu.bus.disk.all_drives();
        let mut paths = drives
            .into_iter()
            .filter(|info| info.mount != before(info.drive))
            .filter_map(|info| {
                let path = rust_dos::hostfs::canonicalize_plain(info.mount?.path).ok()?;
                // An image's own folder.
                match rust_dos::hostfs::is_dir(&path) {
                    true => Some(path),
                    false => path.parent().map(std::path::Path::to_path_buf),
                }
            });
        let first = paths.next()?;
        let common = |a: PathBuf, b: PathBuf| {
            a.components().zip(b.components()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
        };
        Some(paths.fold(first, common))
    }

    fn unmount(&mut self, drive: u8) -> Result<(), String> {
        rust_dos::command::unmount_in_window(self.cpu, drive)
    }

    fn remount(&mut self, from: u8, to: u8) -> Result<(), String> {
        rust_dos::command::remount_in_window(self.cpu, from, to)
    }

    fn drives(&self) -> Vec<DriveInfo> {
        self.cpu.bus.disk.all_drives()
    }

    fn booted(&self) -> Option<config_ui::BootView> {
        let bus = &self.cpu.bus;
        bus.boot.as_ref()?;
        let shared =
            bus.disk.shared_drives().into_iter().filter_map(|d| Some((d, rust_dos::boot::drive_unit(bus, d)?))).collect();
        Some(config_ui::BootView { cd_drive: bus.booted_cd_drive(), shared })
    }

    fn reset_machine(&mut self) {
        self.cpu.bus.reset_requested = true;
    }

    fn copy_text(&mut self, text: &str) -> Result<(), String> {
        self.clipboard.set_clipboard_text(text).map_err(|e| e.to_string())
    }

    fn sync_shared(&mut self, drive: u8) -> Result<String, String> {
        self.cpu.bus.sync_shared(Some(drive)).into_iter().next().ok_or_else(|| "Nothing is shared".to_string())
    }

    fn reinsert(&mut self, drive: u8) -> Result<String, String> {
        self.cpu.bus.reinsert_cd(drive)
    }

    fn center_vr(&mut self) -> Result<String, String> {
        if !self.display.has_headset() {
            return Err("No VR headset shows the scene".to_string());
        }
        self.display.recenter();
        Ok("View centered where your head is".to_string())
    }

    fn mark_vr_keyboard(&mut self) -> Result<String, String> {
        if !self.display.mark_vr_keyboard() {
            return Err("No VR headset shows the scene".to_string());
        }
        Ok("In the headset: hold the trigger along the keyboard's front edge, then click at its back edge (grip cancels)".to_string())
    }

    fn boot(&mut self, drive: u8) -> Result<String, String> {
        self.cpu.bus.log_string(&format!("[CONFIG] Settings window: boot {}", disk::drive_name(drive)));
        rust_dos::boot::boot_drive(self.cpu, drive)?;
        Ok(format!("Booting from drive {}", disk::drive_name(drive)))
    }

    fn set_boot(&mut self, drive: u8, boot: bool) -> Result<(), String> {
        self.cpu.bus.disk.set_boots(drive, boot);
        Ok(())
    }

    fn save(&mut self, settings: &Settings, inherit: &[config::SettingKey]) -> Result<(), String> {
        // While a game plays, into its profile.
        if let Some(game) = self.game.as_mut() {
            let dir = games_dir(self.saved.file.as_deref()).ok_or("No configuration file")?;
            let path = dir.join(format!("{}.conf", game.id));
            let home = rust_dos::hostdirs::home_dir();
            let saving = config::Saving::Profile(inherit);
            config::save(&path, &game.saved, settings, &[], home.as_deref(), saving)?;
            game.saved = settings.clone();
            game.to_name.retain(|key| !inherit.contains(key));
            if !game.to_name.is_empty() {
                config::name_defaults(&path, settings, &game.to_name)?;
                // Only now: a write that fails leaves them to the next save.
                game.to_name.clear();
            }
            if let Some((Some(of), range)) = &self.saved.fetched_range
                && *of == game.id
                && settings.cycles == CpuSpeed::Range(*range)
            {
                rust_dos::almanac_note::Note::keep_range(&path, *range)?;
            }
            return Ok(());
        }
        save_config(self.cpu, self.saved, settings)?;
        self.consent.saved()
    }

    fn almanac_answer(&mut self, answer: config_ui::AlmanacAnswer) {
        *self.almanac_said = Some(answer);
    }

    fn consent_answer(&mut self, answer: Option<Answer>) {
        self.consent.said = Some(answer);
    }

    fn name_in_profile(&mut self, keys: &[config::SettingKey]) {
        if let Some(game) = &mut self.game {
            game.to_name.extend_from_slice(keys);
        }
    }

    fn range_fetched(&mut self, range: rust_dos::speedrange::SpeedRange) {
        let game = self.game.as_ref().map(|game| game.id.clone());
        self.saved.fetched_range = Some((game, range));
    }

    fn settings_chosen(&mut self, keys: &[config::SettingKey], settings: &Settings) {
        if let Some(run) = &mut self.saved.almanac {
            run.choose(keys);
        }
        // While a game plays, they are for its profile.
        if self.game.is_none() {
            self.consent.picked(keys, settings);
        }
    }

    fn glide_answer(
        &mut self,
        file: rust_dos::voodoo::overlay::GlideFile,
    ) -> Result<bool, String> {
        // Just downloaded, perhaps.
        rust_dos::voodoo::overlay::provide(&mut self.cpu.bus);
        self.cpu.bus.glide.answer(file);
        let Some(game) = self.game.as_mut() else {
            return Ok(false);
        };
        // For this game's next runs too, apart from other settings changed
        // and not saved.
        self.settings.voodoo.glide_file = file;
        self.cpu.bus.glide.file = file;
        let mut kept = game.saved.clone();
        kept.voodoo.glide_file = file;
        let dir = games_dir(self.saved.file.as_deref()).ok_or("No configuration file")?;
        let path = dir.join(format!("{}.conf", game.id));
        let home = rust_dos::hostdirs::home_dir();
        let saving = config::Saving::Profile(&[]);
        config::save(&path, &game.saved, &kept, &[], home.as_deref(), saving)?;
        game.saved = kept;
        Ok(true)
    }

    fn autoexec(&self) -> Result<Vec<String>, String> {
        config::load_autoexec(&self.config_path()?)
    }

    fn save_autoexec(&mut self, lines: &[String]) -> Result<(), String> {
        let path = self.config_path()?;
        config::save_autoexec(&path, lines)?;
        self.cpu.bus.log_string(&format!("[CONFIG] Saved the [autoexec] commands to {}", path.display()));
        Ok(())
    }

    fn lan(&self) -> Option<rust_dos::net::LanView> {
        Some(self.cpu.bus.net.view())
    }

    fn browse_rooms(&mut self, relay: Option<&str>, filter: &str) -> Result<(), String> {
        self.cpu.bus.net.browse(relay, filter)
    }

    fn join_room(&mut self, relay: Option<&str>, room: &str, password: &str) -> Result<(), String> {
        // As LAN JOIN does, for the games started next.
        self.cpu.bus.install_ipx();
        self.cpu.bus.net.join(relay, room, password)
    }

    fn leave_room(&mut self) {
        self.cpu.bus.net.leave();
    }

    fn disband_room(&mut self) {
        self.cpu.bus.net.disband();
    }

    fn host_room(&mut self, room: &str, password: &str) -> Result<(), String> {
        self.cpu.bus.install_ipx();
        self.cpu.bus.net.make_room(room, password)
    }

    fn games(&self) -> Vec<GameEntry> {
        games_dir(self.saved.file.as_deref()).map_or_else(Vec::new, |dir| games::list(&dir).into_iter().map(|(e, _)| e).collect())
    }

    fn active_game(&self) -> Option<String> {
        self.game.as_ref().map(|g| g.id.clone())
    }

    fn profile_layer(&self) -> Option<games::ProfileLayer> {
        let game = self.game.as_ref()?;
        let bytes = std::fs::read(self.config_path().ok()?).ok()?;
        Some(game.layer(&String::from_utf8_lossy(&bytes)))
    }

    fn known_good(&self) -> Option<(String, rust_dos::known_good::Check)> {
        let (meta, check) = rust_dos::known_good::check_file(&self.config_path().ok()?)?;
        meta.known_good.then_some((meta.revision, check))
    }

    fn restore_known_good(&mut self, current: &Settings) -> Result<(Settings, String), String> {
        let path = self.config_path()?;
        let restored = rust_dos::known_good::restore(&path)?;
        // What the file has now is what F2 compares with.
        let settings = match self.game.as_mut() {
            Some(game) => {
                game.saved = restored.applied_over(&game.saved, &game.below);
                restored.applied_over(current, &game.below)
            }
            None => {
                self.saved.settings = restored.applied_to(&self.saved.settings);
                if let Some(run) = &mut self.saved.almanac {
                    run.own = restored.applied_to(&run.own);
                }
                restored.applied_to(current)
            }
        };
        self.cpu.bus.log_string(&format!(
            "[CONFIG] Restored the known-good settings of {}",
            path.display()
        ));
        let by_hand = rust_dos::known_good::by_hand(&restored.differences).len();
        let mut note = String::from("Restored the known-good settings; some apply at next start");
        if by_hand > 0 {
            note = format!("Restored; {by_hand} drive or launch lines are changed by hand");
        }
        Ok((settings, note))
    }

    fn config_sources(&self) -> Option<String> {
        Some(self.saved.sources(self.game.as_ref().map(|g| g.id.as_str())))
    }

    fn program_running(&self) -> bool {
        !self.cpu.shell_idle() || self.cpu.batch.is_active() || self.cpu.shell_wait.is_some()
    }

    fn close_program(&mut self) {
        // The game ends once the shell is back: with a program running, the
        // memory would stay the game's size (`hardware::resize_memory`).
        self.cpu.close_program();
        self.cpu.load_shell();
        self.release_program();
    }

    fn launch_game(&mut self, id: &str) -> Result<String, String> {
        // The window asks whether to close the program running first.
        if self.program_running() {
            *self.confirm_launch = Some(id.to_string());
            return Ok("Choose whether to close the running program".to_string());
        }
        if self.outside_drives(id).is_some_and(|asked| asked.needed().is_some()) {
            *self.outside = Some(id.to_string());
            return Ok("Choose whether the game may use its drives".to_string());
        }
        let (text, dir) = self.game_profile(id)?;
        // One with launch configurations: the window offers them.
        if let Some(choices) = games::launch_choices(&dir, &text) {
            *self.choose = Some(id.to_string());
            return Ok(format!("Choose how to start {}", choices.name));
        }
        self.look_up_and_start(id, &text, &dir)
    }

    fn game_pad(&self, id: &str) -> Result<rust_dos::almanac_note::GamePad, String> {
        let (text, dir) = self.game_profile(id)?;
        Ok(rust_dos::almanac_note::GamePad::of_profile(&text, &dir))
    }

    fn save_game_pad(&mut self, id: &str, lines: &[(String, String)]) -> Result<PathBuf, String> {
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no games folder")?;
        let path = dir.join(format!("{}.conf", id));
        rust_dos::config::save_gamepad(&path, lines)?;
        rust_dos::almanac_note::Note::drop_pad(&path)?;
        let saved = format!("[CONFIG] Saved the [gamepad] mapping to {}", path.display());
        self.cpu.bus.log_string(&saved);
        // The pad mapper takes the new mapping in the next frame, as it
        // would a new game's.
        if let Some(game) = self.game.as_mut().filter(|g| g.id == id) {
            let (pad, warnings) = rust_dos::padmap::PadMapping::parse(lines);
            for warning in warnings {
                config_warning(self.cpu, &format!("games/{}.conf: {}", id, warning));
            }
            game.pad = pad;
        }
        Ok(path)
    }

    fn launch_choices(&self, id: &str) -> Option<games::LaunchChoices> {
        let (text, dir) = self.game_profile(id).ok()?;
        games::launch_choices(&dir, &text)
    }

    fn launch_variant(&mut self, id: &str, variant: Option<&str>, tool: bool) -> Result<String, String> {
        let (text, dir) = self.game_profile(id)?;
        // The default way, which is the profile itself.
        let Some(variant) = variant else {
            return self.look_up_and_start(id, &text, &dir);
        };
        let (text, left_out) = games::variant_profile(&dir, &text, variant)?;
        crate::config_file::tell_left_out(self.cpu, &left_out);
        for warning in &left_out {
            config_warning(self.cpu, &format!("games/{}.conf: {}", id, warning));
        }
        let message = self.start_game(id, &text, &dir)?;
        self.cpu.almanac.variant = true;
        if let Some(game) = self.game.as_mut() {
            game.choose_after = tool;
        }
        Ok(message)
    }

    fn create_game(&mut self, new: &NewGame, settings: &Settings) -> Result<String, String> {
        let dir = games_dir(self.saved.file.as_deref())
            .ok_or("Game profiles go beside the configuration file, and there is none (--no-config)")?;
        let taken: Vec<String> = games::list(&dir).into_iter().map(|(e, _)| e.id).collect();
        let id = games::slug(&new.name, &taken);
        let base = self.game.as_ref().map_or(&self.saved.settings, |g| &g.base);
        let launcher = portable_launcher(self.saved.file.as_deref());
        let mounted = crate::config_file::mounted_drives(self.cpu);
        // A directory without a drive is on the drive at the prompt: the
        // profile records that drive, and its commands change to it.
        let drive = games::directory_drive(new, self.cpu.bus.disk.get_current_drive());
        let new = &games::with_drive(new, drive);
        // A portable launcher's profile has every drive. Any other has C:,
        // the drive of the game's directory and the CDs in the drives now
        // (the game may play from its CD), as they are now: those mounted
        // at the start (-d, a folder dropped on the program, the
        // configuration's) or saved with F2 are no change, and the game
        // needs them whatever C: is later.
        let keep: Vec<u8> = if launcher.is_some() {
            mounted.keys().copied().collect()
        } else {
            std::iter::once(2u8)
                .chain(Some(drive))
                .chain(cd_drives(&mounted))
                .collect()
        };
        let drives = games::profile_drives(drive_changes(self.cpu, self.saved), &mounted, keep);
        // A game playing now keeps its changes in its saves (its drives'
        // overlays): a second profile sharing them would lose them to its
        // reset (R), and one without them misses what was put there, such
        // as a game installed while it played.
        let saves = drives.iter().flat_map(|(_, s)| s).find_map(|s| self.game_saves(s));
        if let Some(game) = saves {
            return Err(format!(
                "The drives are the game {}'s, with its saves: make the profile once it has ended",
                game
            ));
        }
        let home = rust_dos::hostdirs::home_dir();
        let text = games::profile_text(new, base, settings, &drives, home.as_deref())?;
        let text = match launcher {
            Some(path) => games::set_game_value(&text, "launcher", Some(&path.to_string_lossy())),
            None => text,
        };
        let text = config::output_text(&dir, text);
        let path = dir.join(format!("{}.conf", id));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        self.cpu.bus.log_string(&format!("[CONFIG] Made the game profile {}", path.display()));
        Ok(id)
    }

    fn delete_game(&mut self, id: &str) -> Result<(), String> {
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no games folder")?;
        rust_dos::metadata::delete_profile(&dir.join(format!("{}.conf", id)))
    }

    fn reset_game(&mut self, id: &str) -> Result<(), String> {
        if self.game.as_ref().is_some_and(|g| g.id == id) {
            return Err("The game is running: reset it once it has ended".to_string());
        }
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no games folder")?;
        games::reset(&games::saves_dir(&dir), id)?;
        // Without an overlay the game wrote into its own folder.
        let c = self.game_profile(id).ok().and_then(|(text, dir)| {
            games::drive_c(id, &text, &dir, rust_dos::hostdirs::home_dir().as_deref())
        });
        match c.filter(|c| c.opts.overlay.is_none()) {
            Some(c) => Err(format!(
                "Its C: has no overlay, so what the game wrote there stays: {}",
                c.path.display()
            )),
            None => Ok(()),
        }
    }

    fn import_game(&mut self, source: &std::path::Path) -> Result<(String, String), String> {
        let dir = games_dir(self.saved.file.as_deref())
            .ok_or("Game profiles go beside the configuration file, and there is none (--no-config)")?;
        let (id, name, warnings) = games::import(&dir, source, rust_dos::hostdirs::home_dir().as_deref())?;
        crate::config_file::tell_left_out(self.cpu, &warnings);
        for warning in &warnings {
            self.cpu.bus.log_string(&format!("[CONFIG] Import of {}: {}", name, warning));
        }
        let message = match warnings.len() {
            0 => format!("{} is imported: Enter launches it", name),
            1 => format!("{} is imported, with a warning (see the log)", name),
            n => format!("{} is imported, with {} warnings (see the log)", name, n),
        };
        Ok((id, message))
    }

    fn outside_drives(&self, id: &str) -> Option<rust_dos::outside_drives::OutsideDrives> {
        let (text, dir) = self.game_profile(id).ok()?;
        rust_dos::outside_drives::find(id, &text, &dir, rust_dos::hostdirs::home_dir().as_deref())
    }

    fn allow_drives(
        &mut self,
        asked: &rust_dos::outside_drives::OutsideDrives,
    ) -> Result<(), String> {
        let (text, dir) = self.game_profile(&asked.id)?;
        crate::startup::allow_drives(&text, &dir, asked)
    }

    fn makes_disc_games(&self) -> bool {
        rust_dos::hostdirs::library_dir(self.saved.file.as_deref()).is_some()
    }

    fn disc_game(
        &mut self,
        request: &config_ui::DiscRequest,
    ) -> Result<config_ui::DiscJob, String> {
        // The profile goes in the games folder the Games page lists.
        let library = rust_dos::hostdirs::library_dir(self.saved.file.as_deref()).ok_or(
            "Game profiles go beside the configuration file, and there is none (--no-config)",
        )?;
        Ok(crate::main_make_config::disc_job(library, request.clone()))
    }

    fn add_disc_game(&mut self, game: &config_ui::DiscGame) -> Result<String, String> {
        game.save()
    }

    fn add_installer_game(
        &mut self,
        installer: &std::path::Path,
        name: &str,
        folder: &std::path::Path,
    ) -> Result<String, String> {
        let library = rust_dos::hostdirs::library_dir(self.saved.file.as_deref()).ok_or(
            "Game profiles go beside the configuration file, and there is none (--no-config)",
        )?;
        let made = rust_dos::installer_game::profile(installer, name, folder, &library)?;
        let id = rust_dos::installer_game::save(&made, &library)?;
        self.cpu.bus.log_string(&format!(
            "[CONFIG] Made the game profile {} for {}",
            made.files[0].path.display(),
            installer.display()
        ));
        Ok(id)
    }

    fn unfinished_install(
        &mut self,
        id: &str,
    ) -> Option<Vec<rust_dos::win32::installed::InstalledItem>> {
        let (text, dir) = self.game_profile(id).ok()?;
        let (_, installer) = rust_dos::make_config::installer_only(&text)?;
        let home = rust_dos::hostdirs::home_dir();
        let Some(c) = games::drive_c(id, &text, &dir, home.as_deref()) else {
            return Some(Vec::new());
        };
        let mut items = rust_dos::win32::installed::programs_on(self.cpu, &c);
        // An installer on C: itself, as a package has it, isn't the game.
        items.retain(|item| !item.launch().game.eq_ignore_ascii_case(&installer));
        Some(items)
    }

    fn finish_install(
        &mut self,
        id: &str,
        item: &rust_dos::win32::installed::InstalledItem,
    ) -> Result<(), String> {
        use rust_dos::make_config::LaunchFit;
        let (text, dir) = self.game_profile(id)?;
        match rust_dos::make_config::finish_install(&text, &item.launch()) {
            LaunchFit::Added(new) => {
                let path = dir.join(format!("{}.conf", id));
                rust_dos::config::replace_file(&path, new.as_bytes())?;
                let line = format!("[CONFIG] {} starts {}", path.display(), item.path);
                self.cpu.bus.log_string(&line);
                Ok(())
            }
            LaunchFit::HasLaunch | LaunchFit::OwnCommands => {
                Err("The profile has changed and starts the game its own way".to_string())
            }
            LaunchFit::Unreadable(problem) => Err(problem),
        }
    }

    fn current_directory(&self) -> String {
        games::prompt_directory(self.cpu)
    }

    fn installed_programs(&self) -> Vec<rust_dos::win32::installed::InstalledGroup> {
        self.cpu.bus.installed.groups.clone()
    }

    fn remember_install(&mut self, added: &[String]) {
        let Some(dir) = installs_dir(self.saved.file.as_deref()) else {
            return;
        };
        let mounted = crate::config_file::mounted_drives(self.cpu);
        // A C: folder, as it is: one whose changes go to a game's saves
        // (its overlay) has the install there, which that game starts.
        let Some(c) = mounted
            .get(&2)
            .filter(|c| c.path.is_dir() && self.game_saves(c).is_none())
        else {
            return;
        };
        let c_full = std::path::absolute(&c.path).unwrap_or(c.path.clone());
        let home = rust_dos::hostdirs::home_dir();
        let settings = &self.saved.settings;
        let made = |g: &&rust_dos::win32::installed::InstalledGroup| {
            g.place.is_empty() && added.iter().any(|a| a.eq_ignore_ascii_case(&g.name))
        };
        // Each group with its own drives: C:, the drives its programs are
        // on, and the CDs in the drives now, as the setup ran from one
        // (the game may play from it, with nothing on it in its links).
        let cds: Vec<u8> = cd_drives(&mounted);
        let groups: Vec<_> = self
            .cpu
            .bus
            .installed
            .groups
            .iter()
            .filter(made)
            .cloned()
            .collect();
        for group in &groups {
            let mut letters = vec![2u8];
            for d in group
                .items
                .iter()
                .filter_map(|item| item.drive())
                .chain(cds.iter().copied())
            {
                if !letters.contains(&d) {
                    letters.push(d);
                }
            }
            let drives: Vec<config::DriveChange> = letters
                .into_iter()
                .filter_map(|d| mounted.get(&d).cloned())
                .map(|mut spec| {
                    if let Ok(full) = std::path::absolute(&spec.path) {
                        spec.path = full;
                    }
                    (spec.drive, Some(spec))
                })
                .collect();
            let lines = config::update_text("", settings, settings, &drives, home.as_deref());
            let mut text = format!("# group={}\n{}", config::on_its_line(&group.name), lines);
            if let Some(path) = portable_launcher(self.saved.file.as_deref()) {
                let path = config::on_its_line(&path.to_string_lossy());
                text.push_str(&format!("\n[game]\nlauncher={}\n", path));
            }
            // The folder itself, whatever way to it C: was given.
            let real = c_full.canonicalize().unwrap_or(c_full.clone());
            let key = format!("{}|{}", config::install_key(&real).display(), group.name);
            let text = config::output_text(&dir, text);
            let path = dir.join(format!("{}.conf", install_name(&key)));
            match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text)) {
                Ok(()) => self.cpu.bus.log_string(&format!(
                    "[CONFIG] Remembered {} on C: {} in {}",
                    group.name,
                    c_full.display(),
                    path.display()
                )),
                Err(e) => {
                    config_warning(self.cpu, &format!("cannot write {}: {}", path.display(), e))
                }
            }
        }
    }

    fn start_installed(
        &mut self,
        item: &rust_dos::win32::installed::InstalledItem,
    ) -> Result<String, String> {
        if self.program_running() {
            return Err("A program is running: end it first, then start this one".to_string());
        }
        if !self.cpu.bus.win32.enabled {
            return Err(rust_dos::win32::installed::windows_off(item));
        }
        // An install from an earlier run is launched from a profile,
        // which mounts its drives and gives C: back after.
        if !item.drives.is_empty() {
            return Err(format!(
                "{} needs its own settings or drives. Add it to Games.",
                item.title
            ));
        }
        let commands = item.launch().commands();
        let line = format!("[CONFIG] Starting {}: {}", item.title, commands.join(" | "));
        self.cpu.bus.log_string(&line);
        self.cpu.queue_batch_lines(&commands);
        Ok(format!("Starting {}", item.title))
    }

    fn refresh_installed(&mut self) {
        refresh_installed(self.cpu, self.saved.file.as_deref());
    }

    fn can_add_games(&self) -> bool {
        let mounted = crate::config_file::mounted_drives(self.cpu);
        let in_saves = mounted
            .get(&2)
            .is_some_and(|c| self.game_saves(c).is_some());
        self.saved.file.is_some() && !in_saves
    }

    fn add_installed_game(
        &mut self,
        item: &rust_dos::win32::installed::InstalledItem,
        settings: &Settings,
    ) -> Result<(String, String), String> {
        let dir = games_dir(self.saved.file.as_deref()).ok_or(
            "Game profiles go beside the configuration file, and there is none (--no-config)",
        )?;
        let profiles = games::list(&dir);
        let taken: Vec<String> = profiles.iter().map(|(e, _)| e.id.clone()).collect();
        let id = games::slug(&item.title, &taken);
        let base = self.game.as_ref().map_or(&self.saved.settings, |g| &g.base);
        // C:, where the setup installed it and its shortcut is, and the
        // drive its program is on, go into the profile as they are now,
        // also where the configuration mounts them the same: it plays
        // with them whatever C: is later.
        // The current launcher's CDs and drive changes belong to a
        // different game when adding an earlier portable install.
        let separate = rust_dos::hostdirs::portable().is_some() && !item.drives.is_empty();
        let mut drives = if separate {
            Vec::new()
        } else {
            drive_changes(self.cpu, self.saved)
        };
        // An install from an earlier run brings its own drives.
        for spec in &item.drives {
            drives.retain(|(d, _)| *d != spec.drive);
            drives.push((spec.drive, Some(spec.clone())));
        }
        let mounted = if separate {
            Default::default()
        } else {
            crate::config_file::mounted_drives(self.cpu)
        };
        // C:, its program's drive, and the CDs in the drives now (the
        // game may play from its CD, with nothing on it in its link). A
        // folder as the program found it (C: is `.` without a
        // configuration) gets its full path.
        let cds = cd_drives(&mounted);
        let keep = std::iter::once(2u8).chain(item.drive()).chain(cds);
        let drives = games::profile_drives(drives, &mounted, keep);
        // A setup run while a game played went to that game's saves (its
        // drives' overlay): that game is what has it, and a second
        // profile sharing its saves would lose them to its reset (R).
        let saves = drives
            .iter()
            .flat_map(|(_, s)| s)
            .find_map(|s| self.game_saves(s));
        if let Some(game) = saves {
            return Err(format!(
                "It is in the saves of the game {}: launch that game",
                game
            ));
        }
        let home = rust_dos::hostdirs::home_dir();
        let (launch, home) = (item.launch(), home.as_deref());
        let text = games::launch_profile_text(&item.title, base, settings, &drives, home, &launch)?;
        let launcher = if item.drives.is_empty() {
            portable_launcher(self.saved.file.as_deref())
        } else {
            item.launcher.as_deref()
        };
        let text = match launcher {
            Some(path) => games::set_game_value(&text, "launcher", Some(&path.to_string_lossy())),
            None => text,
        };
        let text = config::output_text(&dir, text);
        if let Some(game) = games::same_launch(&profiles, &text, &dir, home) {
            return Ok((
                game.id.clone(),
                format!("{} is in your games already", game.name),
            ));
        }
        let path = dir.join(format!("{}.conf", id));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        let line = format!(
            "[CONFIG] Made the game profile {} for {}",
            path.display(),
            item.path
        );
        self.cpu.bus.log_string(&line);
        Ok((
            id,
            format!("{} is in your games: Enter launches it", item.title),
        ))
    }

    fn memory(&self) -> &[u8] {
        self.cpu.bus.ram()
    }

    fn game_fixes_applied(&self) -> Vec<String> {
        self.cpu.bus.game_fixes_applied.iter().map(|n| n.to_string()).collect()
    }

    fn cheats_allowed(&self) -> Result<(), String> {
        if self.achievements.hardcore_active() {
            return Err("Hardcore mode: no cheats while RetroAchievements plays".to_string());
        }
        Ok(())
    }

    fn achievements(&self) -> Option<rust_dos::achievements::AchievementsView> {
        Some(self.achievements.view())
    }

    fn achievements_login(&mut self, username: &str, password: &str) -> Result<(), String> {
        self.achievements.login(username, password);
        Ok(())
    }

    fn achievements_logout(&mut self) {
        self.achievements.logout();
    }

    fn almanac_program(&mut self) -> Option<rust_dos::almanac::Program> {
        let last = self.cpu.almanac.last_program.clone();
        let mut program = match last.and_then(|path| rust_dos::almanac::program(self.cpu, &path)) {
            Some(program) => program,
            None => {
                let name = self.game.as_ref()?.name.clone();
                rust_dos::almanac::Program { name, ..Default::default() }
            }
        };
        let run = self.saved.almanac.as_ref();
        let taken = run.and_then(|run| run.taken_range());
        program.taken_ranges.extend(taken);
        // One fetched without a game is under every game's settings.
        if let Some((of, range)) = &self.saved.fetched_range
            && (of.is_none() || of.as_ref() == self.game.as_ref().map(|game| &game.id))
        {
            program.taken_ranges.push(*range);
        }
        if let Some(game) = self.game.as_ref() {
            program.name = game.name.clone();
            let profile = self.game_profile(&game.id).ok();
            if let Some((text, dir)) = profile {
                program.about = Some(rust_dos::almanac::About::of_profile(&text));
                program.pad = rust_dos::almanac::OwnPad::of_profile(&text, &dir);
                program.touch = rust_dos::almanac::touch_to_report(&text, &dir);
                let taken = rust_dos::almanac::taken_range(&text);
                program.taken_ranges.extend(taken);
            }
        }
        Some(program)
    }

    fn almanac_save_about(
        &mut self,
        about: &rust_dos::almanac::About,
    ) -> Result<Option<rust_dos::almanac::About>, String> {
        let Some(game) = self.game.as_ref() else {
            return Ok(None);
        };
        let (text, dir) = self.game_profile(&game.id)?;
        let new = about.into_profile(&text);
        if new != text {
            let path = dir.join(format!("{}.conf", game.id));
            rust_dos::config::replace_file(&path, new.as_bytes())?;
        }
        Ok(Some(rust_dos::almanac::About::of_profile(&new)))
    }

    fn almanac_save_launch(
        &mut self,
        launch: &rust_dos::launch::Launch,
    ) -> Result<Option<String>, String> {
        use rust_dos::make_config::LaunchFit;
        let Some(game) = self.game.as_ref() else {
            return Ok(None);
        };
        let (text, dir) = self.game_profile(&game.id)?;
        Ok(Some(match rust_dos::make_config::with_launch(&text, launch) {
            LaunchFit::Added(new) => {
                // In one step, so a write that fails half way, on a full
                // disk, leaves the profile as it was.
                let path = dir.join(format!("{}.conf", game.id));
                rust_dos::config::replace_file(&path, new.as_bytes())?;
                format!("its profile starts {} from the next start", launch.command())
            }
            LaunchFit::HasLaunch => "its profile keeps its own [launch]".to_string(),
            LaunchFit::OwnCommands => {
                "its profile keeps its own commands, which start the game".to_string()
            }
            LaunchFit::Unreadable(problem) => return Err(problem),
        }))
    }

    fn almanac_save_pad(&mut self, lines: &[(String, String)]) -> Result<Option<String>, String> {
        let Some(id) = self.game.as_ref().map(|game| game.id.clone()) else {
            return Ok(None);
        };
        let (text, dir) = self.game_profile(&id)?;
        if rust_dos::almanac::OwnPad::of_profile(&text, &dir).is_some() {
            return Ok(Some(
                "its profile keeps its own gamepad mapping".to_string(),
            ));
        }
        let mut note = rust_dos::almanac_note::Note::of_profile(&text);
        note.pad = lines.to_vec();
        note.pad_later = false;
        let path = dir.join(format!("{}.conf", id));
        rust_dos::config::replace_file(&path, note.into_profile(&text).as_bytes())?;
        if let Some(game) = self.game.as_mut() {
            game.pad = rust_dos::padmap::PadMapping::parse(lines).0;
        }
        let summary = rust_dos::padmap::summary(lines);
        Ok(Some(format!(
            "the gamepad plays with its mapping, {summary}"
        )))
    }

    fn almanac_has_touch(&mut self, touch: rust_dos::touch::Touch) {
        let Some(id) = self.game.as_ref().map(|game| game.id.clone()) else {
            return;
        };
        let Ok((text, dir)) = self.game_profile(&id) else {
            return;
        };
        let mut note = rust_dos::almanac_note::Note::of_profile(&text);
        let own = rust_dos::almanac::own_touch(&text);
        if note.touch_later == touch || !touch.is_news(own, note.touch) {
            return;
        }
        note.touch_later = touch;
        let path = dir.join(format!("{id}.conf"));
        let text = note.into_profile(&text);
        if let Err(e) = rust_dos::config::replace_file(&path, text.as_bytes()) {
            self.cpu.bus.log_string(&format!("[ALMANAC] {e}"));
        }
    }

    fn identify_game(&mut self, archive: &std::path::Path) -> Result<String, String> {
        let Some(game) = self.game.as_ref() else {
            return Err("Launch the game from its profile first (the Games page)".to_string());
        };
        let hash = rust_dos::achievements::hash::hash_archive(archive)?;
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no games folder")?;
        let path = dir.join(format!("{}.conf", game.id));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        rust_dos::config::replace_file(&path, games::set_achievements(&text, &hash).as_bytes())?;
        let name = game.name.clone();
        self.achievements.game_started(Some(hash.clone()), &name);
        Ok(format!("{} is known by {} now (hash {})", name, archive.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()), hash))
    }

    fn manuals(&self, id: &str) -> Vec<rust_dos::manuals::Manual> {
        let Some(dir) = games_dir(self.saved.file.as_deref()) else { return Vec::new() };
        let text = std::fs::read_to_string(dir.join(format!("{}.conf", id))).unwrap_or_default();
        games::manuals(&dir, id, &text, rust_dos::hostdirs::home_dir().as_deref())
    }

    fn add_manual(&mut self, id: &str, path: &std::path::Path) -> Result<(), String> {
        let dir = games_dir(self.saved.file.as_deref()).ok_or("There is no games folder")?;
        games::add_manual_file(&dir, id, path, rust_dos::hostdirs::home_dir().as_deref())
    }

    fn poke(&mut self, addr: usize, bytes: &[u8]) {
        for (i, &byte) in bytes.iter().enumerate() {
            self.cpu.bus.write_8(addr + i, byte);
        }
    }

    fn freezes(&self) -> Vec<rust_dos::cheats::Freeze> {
        self.cpu.bus.freezes.clone()
    }

    fn set_freezes(&mut self, freezes: Vec<rust_dos::cheats::Freeze>) {
        self.cpu.bus.freezes = freezes;
        self.cpu.bus.apply_freezes();
    }

    fn states_available(&self) -> bool {
        self.states.is_some()
    }

    fn states_take_time(&self) -> bool {
        true
    }

    fn states(&self) -> Vec<config_ui::SlotView> {
        let Ok(dir) = self.slot_dir() else { return Vec::new() };
        slots::list(&dir)
            .into_iter()
            .map(|(slot, header, picture)| config_ui::SlotView {
                slot,
                header: Some(header),
                picture: capture::png::decode(&picture),
            })
            .collect()
    }

    fn current_slot(&self) -> u8 {
        *self.slot
    }

    fn save_state(&mut self, slot: u8) -> Result<String, String> {
        let path = slots::slot_path(&self.slot_dir()?, slot);
        self.save_file(&path, false, false)?;
        *self.slot = slot;
        Ok(format!("Saved to slot {}", slot))
    }

    fn load_state(&mut self, slot: u8) -> Result<String, String> {
        let header = self.load_slot(slot)?;
        *self.slot = slot;
        Ok(format!("Loaded slot {}: {}", slot, describe_state(&header)))
    }

    fn delete_state(&mut self, slot: u8) -> Result<(), String> {
        let path = slots::slot_path(&self.slot_dir()?, slot);
        savestate::disks::delete_copies(&path);
        savestate::overlays::delete(&path);
        std::fs::remove_file(&path).map_err(|e| format!("{}: {}", path.display(), e))
    }
}

/// A separate launcher's settings follow its shortcuts into the library.
/// The global file is already the base for a normal library launch.
fn portable_launcher(config: Option<&std::path::Path>) -> Option<&std::path::Path> {
    let layout = rust_dos::hostdirs::portable()?;
    config.filter(|path| *path != layout.data.join(config::FILE_NAME))
}

/// The library's records of the installs Windows setups made.
pub(crate) fn installs_dir(config: Option<&std::path::Path>) -> Option<PathBuf> {
    crate::config_file::own_library(config).map(|dir| dir.join("installed"))
}

/// The CD-ROM drives among the drives `mounted`.
fn cd_drives(mounted: &std::collections::BTreeMap<u8, MountSpec>) -> Vec<u8> {
    mounted
        .iter()
        .filter(|(_, spec)| spec.opts.kind == DriveKind::CdRom)
        .map(|(&d, _)| d)
        .collect()
}

/// Read the programs Windows setups installed again: those on the C:
/// mounted now, their icons kept in the folder of installs beside the
/// configuration file `config`, and those remembered from earlier runs.
/// Icons are written there, and those of shortcuts gone deleted, only
/// where installs are remembered: a host folder as C:, and a run that
/// isn't deterministic (`Installed::remember`).
pub(crate) fn refresh_installed(cpu: &mut Cpu, config: Option<&std::path::Path>) {
    cpu.bus.installed.cache = installs_dir(config).map(|d| d.join("icons"));
    let c_folder = crate::config_file::mounted_drives(cpu)
        .get(&2)
        .is_some_and(|c| c.path.is_dir());
    cpu.bus.installed.keep = cpu.bus.installed.remember && c_folder;
    cpu.bus.installed.kept.clear();
    rust_dos::win32::installed::refresh(cpu);
    let more = remembered_installs(cpu, config);
    cpu.bus.installed.groups.extend(more);
    rust_dos::win32::installed::prune_kept(cpu);
}

/// The installs remembered from earlier runs whose C: isn't the one
/// mounted now: their groups, read from their folders.
pub(crate) fn remembered_installs(
    cpu: &mut Cpu,
    config: Option<&std::path::Path>,
) -> Vec<rust_dos::win32::installed::InstalledGroup> {
    let Some(dir) = installs_dir(config) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    // The same folder, whatever its spelling (case, links).
    let same = |a: &std::path::Path, b: &std::path::Path| match (a.canonicalize(), b.canonicalize())
    {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    let mounted = crate::config_file::mounted_drives(cpu);
    let current = mounted.get(&2).map(|c| c.path.clone());
    let home = rust_dos::hostdirs::home_dir();
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("conf"))
        })
        .collect();
    files.sort();
    let mut groups = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let name = text.lines().next().and_then(|l| l.strip_prefix("# group="));
        let record = rust_dos::config::parse(&text, &dir, home.as_deref());
        let drives = record.drives;
        let Some(c) = drives.iter().find(|d| d.drive == 2).cloned() else {
            continue;
        };
        if current.as_deref().is_some_and(|now| same(now, &c.path)) {
            // Multiple launchers can share a C: while mounting different
            // CDs. Keep the matching group's original setup in that case.
            if rust_dos::hostdirs::portable().is_some()
                && let Some(name) = name
                && record.game_launcher.as_deref() != portable_launcher(config)
            {
                for group in &mut cpu.bus.installed.groups {
                    if group.name.eq_ignore_ascii_case(name) {
                        for item in &mut group.items {
                            item.launcher.clone_from(&record.game_launcher);
                            item.drives.clone_from(&drives);
                        }
                    }
                }
            }
            continue;
        }
        let place = match home.as_deref().and_then(|h| c.path.strip_prefix(h).ok()) {
            Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
            None => c.path.display().to_string(),
        };
        let found = rust_dos::win32::installed::list_host(cpu, &c, &drives, &place);
        let ours = found
            .into_iter()
            .filter(|g| name.is_none_or(|n| n.eq_ignore_ascii_case(&g.name)));
        // A group two records have (one for its group, one written
        // before records had a group each) is listed once.
        for mut group in ours {
            for item in &mut group.items {
                item.launcher.clone_from(&record.game_launcher);
            }
            let listed = groups
                .iter()
                .any(|g: &rust_dos::win32::installed::InstalledGroup| {
                    g.place == group.place && g.name.eq_ignore_ascii_case(&group.name)
                });
            if !listed {
                groups.push(group);
            }
        }
    }
    groups
}

/// The name of an install's file in `installed`: a hash of `key` (its C:
/// folder and group; case aside where file names ignore it), so any name
/// fits.
fn install_name(key: &str) -> String {
    let key = if cfg!(any(windows, target_os = "macos")) {
        key.to_lowercase()
    } else {
        key.to_string()
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    format!("{:016x}", hash)
}
