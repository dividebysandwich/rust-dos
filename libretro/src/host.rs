//! The settings window's way to the machine, its drives and the files the
//! core keeps: rust-dos.conf and the game profiles.

use std::collections::BTreeMap;
use rust_dos::hostfs as fs;
use std::path::{Path, PathBuf};

use rust_dos::almanac_note::{GamePad, Note, Setting as Lookups};
use rust_dos::config::{self, Settings};
use rust_dos::config_ui::{self, AlmanacAnswer, Host};
use rust_dos::consent::{self, Consent};
use rust_dos::cpu::Cpu;
use rust_dos::disk::{self, DriveInfo, DriveKind};
use rust_dos::games::{self, ActiveGame, GameEntry, NewGame};
use rust_dos::hardware::Hardware;
use rust_dos::keylayout::Layout;
use rust_dos::mount::MountSpec;
use rust_dos::padmap::PadMapping;
use rust_dos::timer::Pacer;
use rust_dos::touch::Touch;

use crate::content::{self, Base, Dirs, Overlay, Profile};
use crate::options::Values;
use crate::touchscreen;

/// The machine and what it was set up from.
pub struct Machine {
    /// Boxed, as it is big: frontends may run the core on a small stack.
    pub cpu: Box<Cpu>,
    /// The settings in effect (or waiting, see `Hardware`).
    pub settings: Settings,
    pub hardware: Hardware,
    pub pacer: Pacer,
    pub dirs: Dirs,
    pub base: Base,
    /// Whether `base` is the player's own file, and not one that can have
    /// come with the content.
    pub own_base: bool,
    pub options: Values,
    pub overlay: Option<Overlay>,
    /// The content's own profile, if it is one or comes with one.
    pub profile: Option<Profile>,
    /// The game launched and not ended yet.
    pub game: Option<ActiveGame>,
    /// A game whose ways to start the settings window is to offer.
    pub choose: Option<String>,
    /// A game requested while a DOS program is running.
    pub confirm_launch: Option<String>,
    /// The settings and drives as rust-dos.conf has them, which saving
    /// writes the changes from.
    pub saved: Settings,
    pub saved_drives: BTreeMap<u8, MountSpec>,
    /// Messages for the frontend to show.
    pub notices: Vec<String>,
    /// The hint about too little memory that a program's open message box
    /// got, which is told once (`rust_dos::win32::memory_hint`).
    pub memory_hint: Option<rust_dos::win32::memory_hint::Hint>,
    /// The hint about a file that a program couldn't write, while its
    /// error box is open (`rust_dos::file_trouble`), told once too.
    pub file_hint: Option<String>,
    /// A host request closed the running program, so frontend-held input
    /// sequences must be released too.
    pub program_closed: bool,
    /// What the player took from the almanac for the program that is the
    /// content, whose settings go over the others', and its mapping.
    pub kept: Option<Note>,
    pub kept_pad: Option<PadMapping>,
    /// How the game that plays is played on a touchscreen, by its profile
    /// (`games::Prepared::touch`).
    pub game_touch: Touch,
    /// Whether a game's profile keeps which program it ran, for the next
    /// start to look up.
    pub names_program: bool,
    /// The window's answers, for almanac.rs.
    pub consent_said: Option<Option<consent::Answer>>,
    pub almanac_said: Option<AlmanacAnswer>,
}

/// The drives the configuration file can hold, by letter: mounts of host
/// directories and images, not the drives held in memory, nor a game's
/// music CD (`Bus::music_drive`), which comes with the game each time.
pub fn mounted_drives(cpu: &Cpu) -> BTreeMap<u8, MountSpec> {
    let music = cpu.bus.music_drive();
    cpu.bus
        .disk
        .all_drives()
        .into_iter()
        .filter(|info| info.kind != DriveKind::Virtual && Some(info.drive) != music)
        .filter_map(|info| info.mount.map(|spec| (info.drive, spec)))
        .collect()
}

impl Machine {
    /// Whether C:'s changes go to the saves folder: a game's, which
    /// has what a setup installs there.
    fn c_in_saves(&self) -> bool {
        let saves = self.dirs.saves();
        mounted_drives(&self.cpu)
            .get(&2)
            .and_then(|c| c.opts.overlay.as_ref())
            .is_some_and(|overlay| overlay.starts_with(&saves))
    }

    pub fn warn(&mut self, message: &str) {
        self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", message));
    }

    /// The settings the options and the files make now, below the game's,
    /// or the error of a file with lines that contradict each other.
    pub fn base_settings(&self) -> Result<(Settings, Vec<String>), String> {
        content::settings(&self.base, &self.options, self.overlay.as_ref())
    }

    /// Play the content's program with the almanac's settings, which the
    /// player took before: `note` has them, and the machine is set up with
    /// them.
    pub fn play_kept(&mut self, note: Note) {
        if let Some(entry) = &note.entry {
            let about = format!("With {}'s settings from the almanac", entry.game);
            let line = format!("[ALMANAC] {about} ({})", entry.source);
            self.cpu.bus.log_string(&line);
            self.notices.push(about);
        }
        // The file they were kept in can have been changed since.
        let usable = rust_dos::padmap::check_shared(&note.pad).is_ok();
        self.kept_pad = usable.then(|| PadMapping::parse(&note.pad).0).flatten();
        self.kept = Some(note);
    }

    /// The gamepad mapping of what plays.
    pub fn pad_mapping(&self) -> Option<&PadMapping> {
        match &self.game {
            Some(game) => game.pad.as_ref(),
            None => self.kept_pad.as_ref(),
        }
    }

    /// How a finger on a touchscreen plays: as the core options say, and
    /// where those leave it open, as what plays has it in its profile or
    /// from the almanac. That counts on a device with a touchscreen alone.
    pub fn touch(&self) -> Touch {
        let of_game = match (&self.game, &self.kept) {
            _ if !touchscreen::there() => Touch::default(),
            (Some(_), _) => self.game_touch,
            (None, kept) => kept.as_ref().map_or(Touch::default(), |note| note.touch),
        };
        self.options.touch().over(of_game)
    }

    /// Keep the player's word on lookups: in rust-dos.conf, if it is their
    /// own and there, else in `asked` in the core's folder.
    pub fn keep_consent(
        &mut self,
        answer: consent::Answer,
        consent: &mut Consent,
    ) -> Result<(), String> {
        answer.apply(&mut self.settings);
        answer.apply(&mut self.saved);
        // It is no change of the game's for its profile.
        if let Some(game) = &mut self.game {
            for settings in [&mut game.saved, &mut game.base, &mut game.below] {
                answer.apply(settings);
            }
        }
        let kept = consent.keep(answer);
        if let Ok(text) = fs::read_to_string(&self.base.file) {
            self.base.text = text;
        }
        kept
    }

    /// Keep in the content's profile which program its game ran, if the
    /// profile starts it with commands of its own.
    pub fn name_program(&self, id: &str) {
        let Some(program) = &self.cpu.almanac.last_program else { return };
        let profile = self.profile.as_ref().filter(|p| p.id == id);
        let Some(Profile { dir, file, .. }) = profile else { return };
        if !self.names_program || self.settings.almanac != Lookups::Ask {
            return;
        }
        let Ok(text) = fs::read_to_string(file) else { return };
        // One started in another way ran another program.
        if games::launch_choices(dir, &text).is_some() {
            return;
        }
        if let Some(text) = rust_dos::almanac_lookup::with_program(&text, dir, program) {
            let _ = config::replace_file(file, text.as_bytes());
        }
    }

    /// The file of the game profile `id`: the content's, or one in the
    /// games folder.
    fn profile_file(&self, id: &str) -> PathBuf {
        match &self.profile {
            Some(profile) if profile.id == id => profile.file.clone(),
            _ => self.dirs.games().join(format!("{}.conf", id)),
        }
    }

    /// The file the settings window saves to: the game's profile while one
    /// plays, else rust-dos.conf.
    pub fn config_path(&self) -> PathBuf {
        match &self.game {
            Some(game) => self.profile_file(&game.id),
            None => self.base.file.clone(),
        }
    }

    /// Where the player gives the machine more memory, for the hint about
    /// too little of it. The playing game's profile and the content's own
    /// configuration go over the core options, so a `memsize` line there
    /// is the one to change, and with `processor` (the processor takes no
    /// more memory) a `cpu` line too.
    pub fn memory_place(&self, processor: bool) -> String {
        let home = content::home();
        let sets = |text: &str, file: &Path| {
            let dir = file.parent().unwrap_or(Path::new("."));
            let own = config::parse(text, dir, home.as_deref());
            let says = |key: &str| own.says_default("emulator", key);
            own.memsize.is_some()
                || says("memsize")
                || processor && (own.cpu.is_some() || says("cpu"))
        };
        if let Some(game) = &self.game {
            let file = self.profile_file(&game.id);
            let text = fs::read_to_string(&file).unwrap_or_default();
            // With the almanac's settings the core options' memory isn't the
            // game's (`games::prepare`).
            if sets(&text, &file) || rust_dos::almanac_note::Note::is_in(&text) {
                return "the settings window (Ctrl+F12 or L3+R3), save with F2".to_string();
            }
        }
        if let Some(overlay) = self.overlay.as_ref().filter(|o| sets(&o.text, &o.file)) {
            let name = overlay.file.file_name().unwrap_or_default().to_string_lossy();
            let keys = if processor { "cpu and memsize" } else { "memsize" };
            return format!("the content's {name} ({keys})");
        }
        "the core options".to_string()
    }

    /// Launch the game `id` from its profile `text`, whose paths are
    /// relative to `dir`: its settings over these, its drives over theirs,
    /// and the commands that start it.
    pub fn start_game(&mut self, id: &str, text: &str, dir: &Path) -> Result<String, String> {
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
        self.kept = None;
        self.kept_pad = None;
        let (base, _) = self.base_settings()?;
        // Display Properties' pick stays under the profile, which only a
        // depth line of its own replaces (`hardware::keep_depth_pick`).
        let mut over = base.clone();
        let pick = rust_dos::hardware::keep_depth_pick(&self.cpu, &mut over, &self.settings);
        let mut prepared = games::prepare(id, &over, text, dir, content::home().as_deref())?;
        for warning in &prepared.warnings {
            self.warn(&format!("{}.conf: {}", id, warning));
        }
        let game_saves = games::overlay_drives(&mut prepared, id, &self.dirs.saves())?;
        let settings = content::frontend_settings(prepared.settings);
        if let Err(e) = self.apply(&settings) {
            self.warn(&e);
        }
        if let Some(e) = rust_dos::hardware::resize_memory(&mut self.cpu, &settings.memory()) {
            self.warn(&format!("{}.conf: {}", id, e));
        }
        let (lan, problems) = games::start_lan(&mut self.cpu, &settings);
        for problem in problems {
            self.warn(&format!("{}.conf: {}", id, problem));
        }
        let programs_before = self.cpu.programs_loaded;
        let replaced = games::drives_before(&self.cpu);
        let drives = &prepared.drives;
        // A .conf loaded as content came with its game.
        let content = self.profile.as_ref().is_some_and(|own| own.id == id);
        let near = prepared.near.clone().or(content.then(Vec::new));
        let failed =
            games::mount_profile_drives(&mut self.cpu, drives, game_saves, near.as_deref());
        self.cpu.bus.disk.guard.give_drives(&prepared.boots);
        if !failed.is_empty() {
            // A drive that can't be set up ends the start: the game would
            // run without it. The rest goes back as it was.
            let text = format!("{}.conf: {}", id, failed.join("; "));
            self.cpu.bus.log_string(&format!("[CONFIG] {}", text));
            self.end_game(ActiveGame {
                to_name: Vec::new(),
                id: id.to_string(),
                name: prepared.name,
                saved: settings,
                below: base.clone(),
                base,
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
        self.cpu.bus.config_dir = fs::absolute(dir).ok();
        // A .conf loaded as content, or a folder's rust-dos.conf, has its
        // keys in the .reg beside it with its own name, which comes before
        // the one named after the profile's id that `prepare` read.
        let own = match &self.profile {
            Some(profile) if profile.id == id => {
                let file = config::registry_path(&profile.file);
                let mut warnings = Vec::new();
                let text = config::registry_beside(&profile.file, &mut warnings);
                for warning in warnings {
                    self.warn(&warning);
                }
                text.map(|text| (file, text))
            }
            _ => None,
        };
        let (label, registry) = match &own {
            Some((file, text)) => (file.display().to_string(), Some(text.as_str())),
            None => (format!("{}.conf", id), prepared.registry.as_deref()),
        };
        for warning in games::start(&mut self.cpu, &prepared.install, registry) {
            self.warn(&format!("{}: {}", label, warning));
        }
        self.cpu.queue_batch_lines(&prepared.autoexec);
        self.cpu.bus.log_string(&format!("[CONFIG] Launching the game {} ({}.conf)", prepared.name, id));
        self.show_metadata(&self.profile_file(id), settings.known_good_notice);
        let message = format!("Starting {}", prepared.name);
        let (pad, pad_warnings) = rust_dos::padmap::PadMapping::parse(&prepared.pad);
        let (input, warnings) =
            ActiveGame::game_keys(prepared.input.as_deref(), prepared.game_command.as_deref());
        let warnings: Vec<String> = warnings.into_iter().chain(pad_warnings).collect();
        for warning in warnings {
            self.warn(&format!("{}.conf: {}", id, warning));
        }
        self.game_touch = prepared.touch;
        let saved = rust_dos::hardware::profile_started(
            &mut self.cpu,
            &settings,
            &base,
            pick.is_some(),
            prepared.own_win32_depth,
        );
        self.game = Some(ActiveGame {
            to_name: Vec::new(),
            id: id.to_string(),
            name: prepared.name,
            saved,
            below: base.clone(),
            base,
            replaced,
            programs_before,
            input,
            pad,
            choose_after: false,
            installs: false,
            saves_lock: prepared.saves_lock,
            lan,
        });
        Ok(message)
    }

    /// As a game starts with the configuration file `conf`: log its
    /// metadata, and with `notice` have the frontend say that it is
    /// known-good.
    pub fn show_metadata(&mut self, conf: &Path, notice: bool) {
        // No hint to restore: the core's settings window has no restore
        // row (`Host::restore_known_good`).
        let meta = rust_dos::metadata::started(&mut self.cpu, conf, notice, None);
        let notice = meta.filter(|_| notice).and_then(|m| m.notice());
        self.notices.extend(notice.map(|(title, detail)| format!("{title}: {detail}")));
    }

    /// The profile of the game `id`, and its folder.
    fn game_profile(&self, id: &str) -> Result<(String, PathBuf), String> {
        let path = self.profile_file(id);
        config::rename_in_file(&path);
        let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        Ok((text, path.parent().unwrap_or(Path::new(".")).to_path_buf()))
    }

    /// A game has ended: the settings and drives from before it.
    pub fn end_game(&mut self, game: ActiveGame) {
        self.name_program(&game.id);
        self.cpu.bus.log_string(&format!("[CONFIG] The game {} has ended", game.name));
        self.cpu.bus.config_dir = Some(self.base.dir().to_path_buf());
        let mut base = game.base.clone();
        // Display Properties' pick stays (`hardware::keep_depth_pick`).
        rust_dos::hardware::keep_depth_pick(&self.cpu, &mut base, &self.settings);
        if let Err(e) = self.apply(&base) {
            self.warn(&e);
        }
        if let Some(e) = rust_dos::hardware::resize_memory(&mut self.cpu, &base.memory()) {
            self.warn(&e);
        }
        games::end_lan(&mut self.cpu, &game);
        for e in games::restore_drives(&mut self.cpu, game.replaced) {
            self.warn(&e);
        }
        games::tell_ended(&mut self.cpu, &game.name);
    }

    /// The core options changed: the settings they make, under the game's.
    pub fn options_changed(&mut self, options: Values) {
        let memsize_before = self.options.get("memsize").map(str::to_string);
        // A change of the Windows color depth option sets the depth, which
        // ends Display Properties' pick, as the settings window's row does.
        let depth = "windows_color_depth";
        let depth_set = options.get(depth) != self.options.get(depth);
        // The warnings of the settings before the change: those it brings,
        // such as an Ultrasound left out for a port the Sound Blaster has,
        // are shown, as the frontend's log is out of the player's sight.
        let warned = self.base_settings().map_or(Vec::new(), |(_, w)| w);
        self.options = options;
        // Each file's renderer replaces the one below it, so the options
        // can't make an error, but a file can have one of its own: one
        // edited since it was read, such as the game profile, read again
        // here. The settings then stay as they are, and the error says
        // which lines to change.
        let new = match self.base_settings() {
            Ok((base, warnings)) => {
                for warning in warnings {
                    if !warned.contains(&warning) {
                        self.notices.push(warning.clone());
                    }
                    self.warn(&warning);
                }
                match self.game.as_ref().map(|g| g.id.clone()) {
                    Some(id) => {
                        let file = self.profile_file(&id);
                        let text = fs::read_to_string(&file).unwrap_or_default();
                        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
                        self.game.as_mut().unwrap().base = base.clone();
                        let home = content::home();
                        let text = games::for_settings(&text);
                        games::prepare(&id, &base, &text, &dir, home.as_deref()).map(|prepared| {
                            let settings = content::frontend_settings(prepared.settings);
                            // The options are below the profile: what they
                            // change isn't for F2 to save into it.
                            let game = self.game.as_mut().unwrap();
                            game.below = base;
                            game.saved = settings.clone();
                            settings
                        })
                    }
                    None => Ok(match &self.kept {
                        Some(note) => content::frontend_settings(note.over(&base)),
                        None => base,
                    }),
                }
            }
            Err(e) => Err(e),
        };
        // Display Properties' pick stays (`hardware::keep_depth_pick`),
        // unless the Windows color depth option changed.
        let new = new.map(|mut new| {
            if !depth_set {
                rust_dos::hardware::keep_depth_pick(&self.cpu, &mut new, &self.settings);
            }
            new
        });
        match new {
            Ok(new) => match self.apply(&new) {
                Ok(Some(note)) => self.notices.push(note),
                Ok(None) => {}
                Err(e) => self.notices.push(e),
            },
            Err(e) => {
                self.warn(&e);
                self.notices.push(e);
            }
        }
        if self.options.get("memsize").map(str::to_string) != memsize_before {
            self.notices.push("The memory size changes when the content is started again".to_string());
        }
    }
}

impl Host for Machine {
    fn apply(&mut self, new: &Settings) -> Result<Option<String>, String> {
        let new = content::frontend_settings(new.clone());
        let old = std::mem::replace(&mut self.settings, new.clone());
        // The menu shows the options of the cards the machine has.
        crate::options::machine_changed(&new, &self.options);
        if new.cycles != old.cycles {
            self.pacer.set_speed(new.cycles);
            self.cpu.set_tsc_speed(new.cycles);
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
        rust_dos::hardware::apply_running(&mut self.cpu, &new, &old);
        if new.keyboard_layout != old.keyboard_layout {
            self.cpu.bus.kbd.layout = new.keyboard_layout.layout(Layout::us());
        }
        // A MIDI module that can't play takes the ROMs picked for it at once.
        if new.sound != old.sound {
            let sound = &mut self.hardware.sound;
            rust_dos::sound::look_for_module(&mut self.cpu, sound, &new.sound);
        }
        if !self.hardware.differs(&new) {
            return Ok(None);
        }
        if !self.cpu.shell_idle() {
            return Ok(Some(config_ui::pending_note(self.hardware.video, &new).to_string()));
        }
        match self.hardware.apply(&mut self.cpu, &new).into_iter().next() {
            Some(problem) => Err(problem),
            None => Ok(None),
        }
    }

    fn consent_answer(&mut self, answer: Option<consent::Answer>) {
        self.consent_said = Some(answer);
    }

    fn almanac_answer(&mut self, answer: AlmanacAnswer) {
        self.almanac_said = Some(answer);
    }

    fn mount(&mut self, spec: MountSpec, replace: bool) -> Result<PathBuf, String> {
        self.cpu.bus.log_string(&format!(
            "[CONFIG] Settings window: mount {} {}",
            disk::drive_name(spec.drive),
            spec.path.display()
        ));
        self.cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts, replace)
    }

    fn unmount(&mut self, drive: u8) -> Result<(), String> {
        rust_dos::command::unmount_in_window(&mut self.cpu, drive)
    }

    fn remount(&mut self, from: u8, to: u8) -> Result<(), String> {
        rust_dos::command::remount_in_window(&mut self.cpu, from, to)
    }

    fn drives(&self) -> Vec<DriveInfo> {
        self.cpu.bus.disk.all_drives()
    }

    fn boot(&mut self, drive: u8) -> Result<String, String> {
        rust_dos::boot::boot_drive(&mut self.cpu, drive)?;
        Ok(format!("Booting from drive {}", rust_dos::disk::drive_name(drive)))
    }

    /// While a game plays, what changed into its profile; else what
    /// changed, and the drives mounted or unmounted since the start, into
    /// rust-dos.conf.
    fn save(&mut self, settings: &Settings, inherit: &[config::SettingKey]) -> Result<(), String> {
        let home = content::home();
        if let Some(game) = self.game.as_ref() {
            let path = self.profile_file(&game.id);
            let saving = config::Saving::Profile(inherit);
            config::save(&path, &game.saved, settings, &[], home.as_deref(), saving)?;
            self.game.as_mut().unwrap().saved = settings.clone();
            return Ok(());
        }
        let current = mounted_drives(&self.cpu);
        let changes: Vec<config::DriveChange> = (0..disk::DRIVE_SLOTS)
            .filter(|d| self.saved_drives.get(d) != current.get(d))
            .map(|d| (d, current.get(&d).cloned()))
            .collect();
        let path = self.base.file.clone();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::save(&path, &self.saved, settings, &changes, home.as_deref(), config::Saving::Changes)?;
        self.cpu.bus.log_string(&format!("[CONFIG] Saved the settings to {}", path.display()));
        self.saved = settings.clone();
        self.saved_drives = current;
        self.base.text = fs::read_to_string(&path).unwrap_or_default();
        Ok(())
    }

    fn autoexec(&self) -> Result<Vec<String>, String> {
        let path = self.config_path();
        if !fs::exists(&path) {
            return Ok(Vec::new());
        }
        config::load_autoexec(&path)
    }

    fn save_autoexec(&mut self, lines: &[String]) -> Result<(), String> {
        let path = self.config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::save_autoexec(&path, lines)?;
        self.cpu.bus.log_string(&format!("[CONFIG] Saved the [autoexec] commands to {}", path.display()));
        Ok(())
    }

    fn games(&self) -> Vec<GameEntry> {
        games::list(&self.dirs.games()).into_iter().map(|(e, _)| e).collect()
    }

    fn active_game(&self) -> Option<String> {
        self.game.as_ref().map(|g| g.id.clone())
    }

    fn profile_layer(&self) -> Option<games::ProfileLayer> {
        let game = self.game.as_ref()?;
        let bytes = fs::read(self.profile_file(&game.id)).ok()?;
        Some(game.layer(&String::from_utf8_lossy(&bytes)))
    }

    fn program_running(&self) -> bool {
        !self.cpu.shell_idle() || self.cpu.batch.is_active() || self.cpu.shell_wait.is_some()
    }

    fn launch_game(&mut self, id: &str) -> Result<String, String> {
        if self.program_running() {
            self.confirm_launch = Some(id.to_string());
            return Ok("Choose whether to close the running program".to_string());
        }
        let (text, dir) = self.game_profile(id)?;
        // One with launch configurations: the window offers them.
        if let Some(choices) = games::launch_choices(&dir, &text) {
            self.choose = Some(id.to_string());
            return Ok(format!("Choose how to start {}", choices.name));
        }
        self.start_game(id, &text, &dir)
    }

    fn close_program(&mut self) {
        self.program_closed = true;
        self.confirm_launch = None;
        rust_dos::keyboard::release_all(&mut self.cpu.bus);
        self.cpu.bus.joystick.set_pad(0, None);
        self.cpu.close_program();
        self.cpu.load_shell();
        // The game ends once the shell is back: with a program running, the
        // memory would stay the game's size (`hardware::resize_memory`).
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
    }

    fn launch_variant(&mut self, id: &str, variant: Option<&str>, tool: bool) -> Result<String, String> {
        let (text, dir) = self.game_profile(id)?;
        let (text, left_out) = match variant {
            Some(variant) => games::variant_profile(&dir, &text, variant)?,
            None => (text, Vec::new()),
        };
        for warning in &left_out {
            self.warn(&format!("{}.conf: {}", id, warning));
        }
        let message = self.start_game(id, &text, &dir)?;
        if let Some(game) = self.game.as_mut() {
            game.choose_after = tool;
        }
        Ok(message)
    }

    fn game_pad(&self, id: &str) -> Result<GamePad, String> {
        let (text, dir) = self.game_profile(id)?;
        Ok(GamePad::of_profile(&text, &dir))
    }

    fn save_game_pad(&mut self, id: &str, lines: &[(String, String)]) -> Result<PathBuf, String> {
        let path = self.profile_file(id);
        config::save_gamepad(&path, lines)?;
        Note::drop_pad(&path)?;
        let saved = format!("[CONFIG] Saved the [gamepad] mapping to {}", path.display());
        self.cpu.bus.log_string(&saved);
        // The pad mapper takes the new mapping in the next frame
        // (`Core::pads`), as it would a new game's.
        if let Some(game) = self.game.as_mut().filter(|g| g.id == id) {
            let (pad, warnings) = rust_dos::padmap::PadMapping::parse(lines);
            for warning in warnings {
                self.cpu.bus.log_string(&format!("[CONFIG] games/{}.conf: {}", id, warning));
            }
            game.pad = pad;
        }
        Ok(path)
    }

    fn launch_choices(&self, id: &str) -> Option<games::LaunchChoices> {
        let (text, dir) = self.game_profile(id).ok()?;
        games::launch_choices(&dir, &text)
    }

    fn installed_programs(&self) -> Vec<rust_dos::win32::installed::InstalledGroup> {
        self.cpu.bus.installed.groups.clone()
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
        self.cpu.queue_batch_lines(item.launch().commands());
        Ok(format!("Starting {}", item.title))
    }

    fn refresh_installed(&mut self) {
        rust_dos::win32::installed::refresh(&mut self.cpu);
    }

    /// Not while C:'s changes go to a game's saves (a package or a
    /// profile playing): the install is that game's, and a profile of
    /// its own would find none of it (`MainHost::game_saves`).
    fn can_add_games(&self) -> bool {
        !self.c_in_saves()
    }

    fn add_installed_game(
        &mut self,
        item: &rust_dos::win32::installed::InstalledItem,
        settings: &Settings,
    ) -> Result<(String, String), String> {
        if self.c_in_saves() {
            return Err("It is in the saves of the game playing: launch that game".to_string());
        }
        let dir = self.dirs.games();
        let profiles = games::list(&dir);
        let taken: Vec<String> = profiles.iter().map(|(e, _)| e.id.clone()).collect();
        let id = games::slug(&item.title, &taken);
        let base = self.game.as_ref().map_or(&self.saved, |g| &g.base);
        // The drives are the content's, as for a new game.
        let home = content::home();
        let launch = item.launch();
        let text =
            games::launch_profile_text(&item.title, base, settings, &[], home.as_deref(), &launch)?;
        if let Some(game) = games::same_launch(&profiles, &text, &dir, home.as_deref()) {
            return Ok((
                game.id.clone(),
                format!("{} is in your games already", game.name),
            ));
        }
        let path = dir.join(format!("{}.conf", id));
        fs::create_dir_all(&dir)
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        self.cpu.bus.log_string(&format!(
            "[CONFIG] Made the game profile {}",
            path.display()
        ));
        Ok((
            id,
            format!("{} is in your games: Enter launches it", item.title),
        ))
    }

    fn create_game(&mut self, new: &NewGame, settings: &Settings) -> Result<String, String> {
        let dir = self.dirs.games();
        let taken: Vec<String> = games::list(&dir).into_iter().map(|(e, _)| e.id).collect();
        let id = games::slug(&new.name, &taken);
        let base = self.game.as_ref().map_or(&self.saved, |g| &g.base);
        let text = games::profile_text(new, base, settings, &[], content::home().as_deref())?;
        let path = dir.join(format!("{}.conf", id));
        fs::create_dir_all(&dir)
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        self.cpu.bus.log_string(&format!("[CONFIG] Made the game profile {}", path.display()));
        Ok(id)
    }

    fn delete_game(&mut self, id: &str) -> Result<(), String> {
        rust_dos::metadata::delete_profile(&self.dirs.games().join(format!("{}.conf", id)))
    }

    fn manuals(&self, id: &str) -> Vec<rust_dos::manuals::Manual> {
        let file = self.profile_file(id);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        games::manuals(&dir, id, &text, content::home().as_deref())
    }

    fn add_manual(&mut self, id: &str, path: &Path) -> Result<(), String> {
        let file = self.profile_file(id);
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        games::add_manual_file(&dir, id, path, content::home().as_deref())
    }

    fn reset_game(&mut self, id: &str) -> Result<(), String> {
        if self.game.as_ref().is_some_and(|g| g.id == id) {
            return Err("The game is running: reset it once it has ended".to_string());
        }
        games::reset(&self.dirs.saves(), id)
    }

    fn import_game(&mut self, source: &Path) -> Result<(String, String), String> {
        let (id, name, warnings) = games::import(&self.dirs.games(), source, content::home().as_deref())?;
        for warning in &warnings {
            self.cpu.bus.log_string(&format!("[CONFIG] Import of {}: {}", name, warning));
        }
        let message = match warnings.len() {
            0 => format!("{} is imported: Enter launches it", name),
            n => format!("{} is imported; {} settings didn't come across (see the log)", name, n),
        };
        Ok((id, message))
    }

    fn outside_drives(&self, id: &str) -> Option<rust_dos::outside_drives::OutsideDrives> {
        let (text, dir) = self.game_profile(id).ok()?;
        rust_dos::outside_drives::find(id, &text, &dir, content::home().as_deref())
    }

    fn allow_drives(
        &mut self,
        asked: &rust_dos::outside_drives::OutsideDrives,
    ) -> Result<(), String> {
        let (text, dir) = self.game_profile(&asked.id)?;
        let home = content::home();
        let text = rust_dos::outside_drives::allow(&text, &dir, home.as_deref(), asked);
        config::replace_file(&self.profile_file(&asked.id), text.as_bytes())
    }

    fn current_directory(&self) -> String {
        games::prompt_directory(&self.cpu)
    }

    fn memory(&self) -> &[u8] {
        self.cpu.bus.ram()
    }

    fn game_fixes_applied(&self) -> Vec<String> {
        self.cpu.bus.game_fixes_applied.iter().map(|n| n.to_string()).collect()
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

    fn lan(&self) -> Option<rust_dos::net::LanView> {
        Some(self.cpu.bus.net.view())
    }

    fn browse_rooms(&mut self, relay: Option<&str>, filter: &str) -> Result<(), String> {
        self.cpu.bus.net.browse(relay, filter)
    }

    fn join_room(&mut self, relay: Option<&str>, room: &str, password: &str) -> Result<(), String> {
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
}
