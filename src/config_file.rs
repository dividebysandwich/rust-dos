//! The configuration file: finding and reading it, the drives it holds,
//! saving to it, and the games folder beside it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::args::Args;
use crate::config::{self, Settings};
use crate::cpu::Cpu;
use crate::disk::{DRIVE_C, DRIVE_SLOTS, DriveKind};
use crate::games;
use crate::mount::{self, MountCmd, MountSpec};
use rust_dos::games::GameEntry;

/// What saving the settings compares against: the settings and drives as
/// the configuration file has them, from startup or the last save. Saving
/// writes what changed since and adds the settings the file has no line
/// for, so the command-line options that weren't changed, drives that
/// failed to mount and the file's own spelling of paths stay as they are.
pub(crate) struct Saved {
    pub(crate) file: Option<PathBuf>,
    pub(crate) launcher: Option<PathBuf>,
    /// The title the configuration file's metadata gives (metadata.rs),
    /// and the one for the window now: a launched game's while it plays.
    pub(crate) own_title: Option<String>,
    pub(crate) title: Option<String>,
    /// As a game starts, the notice of its known-good configuration for
    /// the picture, or Some(None) to take the last game's away.
    pub(crate) known_good: Option<Option<(String, String)>>,
    /// The `[autoexec]` lines, whose MOUNTs aren't copied to `[drives]`.
    pub(crate) autoexec: Vec<String>,
    /// They came with a game (`Config::kept_to`).
    pub(crate) foreign: bool,
    pub(crate) settings: Settings,
    pub(crate) drives: BTreeMap<u8, MountSpec>,
    /// While a program plays with the almanac's settings, the user's own,
    /// which saving writes to.
    pub(crate) almanac: Option<rust_dos::almanac::Run>,
    /// The almanac's speed range that no profile says is the almanac's: the
    /// last one fetched in this run (`Host::range_fetched`), or one that the
    /// profile couldn't be given. With the id of the game, if one played.
    pub(crate) fetched_range: Option<(Option<String>, rust_dos::speedrange::SpeedRange)>,
}

impl Saved {
    /// Show the metadata of the game that starts (metadata.rs), with the
    /// notice of a known-good configuration if `notice`.
    pub(crate) fn show_metadata(
        &mut self,
        meta: Option<rust_dos::metadata::Metadata>,
        notice: bool,
    ) {
        self.known_good = Some(meta.as_ref().filter(|_| notice).and_then(|m| m.notice()));
        self.title = meta.and_then(|m| m.title);
    }

    /// Use the sources actually loaded, even if a file has since changed.
    pub(crate) fn sources(&self, game: Option<&str>) -> String {
        let Some(file) = self.file.as_deref() else {
            return "No configuration file loaded. Saving is disabled.".into();
        };
        let mut lines = Vec::new();
        let base = self.launcher.as_deref().unwrap_or(file);
        let library = games_dir(Some(file)).unwrap_or_default();
        if let Some(id) = game {
            lines.push("Merged settings. The game profile overrides the base.".into());
            if self.launcher.is_some() && base != file {
                lines.push(format!("Startup file only - {}", mount::display_host_path(file)));
            }
            lines.push(format!("Base - {}", mount::display_host_path(base)));
            let profile = library.join(format!("{id}.conf"));
            lines.push(format!(
                "Profile (F2 saves here) - {}",
                mount::display_host_path(&profile)
            ));
        } else {
            lines.push("Single configuration. No files merged.".into());
            lines.push(format!("F2 saves to {}", mount::display_host_path(file)));
        }
        let mode = if rust_dos::hostdirs::portable().is_some() {
            "Portable library"
        } else {
            "Game library"
        };
        lines.push(format!("{mode} - {}", mount::display_host_path(&library)));
        lines.join("\n\n")
    }

    pub(crate) fn report_sources(&self, cpu: &mut Cpu, game: Option<&str>) {
        for line in self.sources(game).split("\n\n") {
            let message = format!("[CONFIG] {line}");
            eprintln!("{message}");
            cpu.bus.log_string(&message);
        }
    }
}

/// The drives the configuration file can hold, by letter: mounts of host
/// directories and CD images, not the drives held in memory, nor a game's
/// music CD (`Bus::music_drive`), which comes with the game each time.
pub(crate) fn mounted_drives(cpu: &Cpu) -> BTreeMap<u8, MountSpec> {
    let music = cpu.bus.music_drive();
    cpu.bus
        .disk
        .all_drives()
        .into_iter()
        .filter(|info| info.kind != DriveKind::Virtual && Some(info.drive) != music)
        .filter_map(|info| info.mount.map(|spec| (info.drive, spec)))
        .collect()
}

/// The MOUNT and IMGMOUNT commands among the startup commands (`[autoexec]`
/// and C:\AUTOEXEC.BAT) that mount or unmount a drive, in the configuration
/// file in `config_dir`.
fn startup_mounts(cpu: &Cpu, saved: &Saved) -> Vec<MountCmd> {
    let config_dir = config_dir(saved.file.as_deref());
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = rust_dos::hostdirs::home_dir();
    let disk = &cpu.bus.disk;
    let mut bat = String::new();
    if let Some(file) = disk.file_data("C:\\AUTOEXEC.BAT")
        && let Ok(bytes) = file.read()
    {
        bat = String::from_utf8_lossy(&bytes).into_owned();
    }
    let locate = |path: &str| disk.resolve_path(path);
    let find = |line: &str, guest: bool| {
        let (command, args) = line.trim().trim_start_matches('@').split_once(char::is_whitespace)?;
        if !command.eq_ignore_ascii_case("MOUNT") && !command.eq_ignore_ascii_case("IMGMOUNT") {
            return None;
        }
        let _off = guest.then(|| disk.guard.off_other_shares());
        let paths = mount::PathContext {
            base: &cwd,
            config_dir: config_dir.as_deref(),
            home: home.as_deref(),
            locate: &locate,
            guard: guest.then_some(&disk.guard),
        };
        match mount::parse_mount_command(args, &paths) {
            Ok(MountCmd::Mount(spec)) => {
                // One that AUTOEXEC.BAT can't mount isn't mounted at the
                // next start either.
                let there = !guest || !cpu.startup.refused.contains(&spec.path);
                there.then_some(MountCmd::Mount(spec))
            }
            Ok(unmount @ MountCmd::Unmount(_)) => Some(unmount),
            _ => None,
        }
    };
    let own = saved.autoexec.iter().filter_map(|line| find(line, saved.foreign));
    own.chain(bat.lines().filter_map(|line| find(line, true))).collect()
}

/// The drive letters the startup commands mount (`startup_mounts`), for
/// the configuration `saved` was read from.
pub(crate) fn startup_mount_drives(cpu: &Cpu, saved: &Saved) -> Vec<u8> {
    let drive = |command: &MountCmd| match command {
        MountCmd::Mount(spec) => Some(spec.drive),
        _ => None,
    };
    startup_mounts(cpu, saved).iter().filter_map(drive).collect()
}

/// The drives that changed since the configuration file was read or last
/// saved, but for those the startup commands mount. None is a drive that
/// isn't there any more, or an empty C:.
pub(crate) fn drive_changes(cpu: &Cpu, saved: &Saved) -> Vec<config::DriveChange> {
    let current = mounted_drives(cpu);
    let startup = startup_mounts(cpu, saved);
    let same_place = |a: &MountSpec, b: &MountSpec| {
        a.drive == b.drive && std::fs::canonicalize(&a.path).ok() == std::fs::canonicalize(&b.path).ok()
    };
    let mounts = |command: &MountCmd, spec: &MountSpec| {
        matches!(command, MountCmd::Mount(startup) if same_place(startup, spec))
    };
    let mut changes = Vec::new();
    for drive in 0..DRIVE_SLOTS {
        let (before, now) = (saved.drives.get(&drive), current.get(&drive));
        match now {
            _ if before == now => {}
            // A startup command empties it again anyway.
            None if drive == DRIVE_C && startup.contains(&MountCmd::Unmount(drive)) => {}
            None => changes.push((drive, None)),
            // A startup command mounts it again anyway.
            Some(spec) if before.is_none() && startup.iter().any(|s| mounts(s, spec)) => {}
            Some(spec) => changes.push((drive, Some(from_anywhere(spec)))),
        }
    }
    changes
}

/// `spec` with whole paths: those of `-d` and of the C: that a start
/// without one has are from the current folder, and the file's are from
/// its own.
fn from_anywhere(spec: &MountSpec) -> MountSpec {
    let mut spec = spec.clone();
    let opts = &mut spec.opts;
    for path in std::iter::once(&mut spec.path).chain(&mut opts.more_images).chain(&mut opts.overlay) {
        // `./` too: `absolute` leaves out what isn't needed.
        if path.is_relative()
            && let Ok(whole) = std::path::absolute(&path)
        {
            *path = whole;
        }
    }
    spec
}

/// Save every setting, and the drives that changed since the file was read
/// or last saved.
pub(crate) fn save_config(cpu: &mut Cpu, saved: &mut Saved, settings: &Settings) -> Result<(), String> {
    let Some(path) = saved.file.clone() else {
        return Err("No configuration file".to_string());
    };
    let changes = drive_changes(cpu, saved);
    let home = rust_dos::hostdirs::home_dir();
    let run = saved.almanac.as_ref();
    let own = run.map_or_else(|| settings.clone(), |r| r.to_save(settings, home.as_deref()));
    config::save(&path, &saved.settings, &own, &changes, home.as_deref(), config::Saving::All)?;
    cpu.bus.log_string(&format!("[CONFIG] Saved the settings to {}", path.display()));
    if let Some(run) = &mut saved.almanac {
        run.saved(settings, home.as_deref());
    }
    saved.settings = own;
    saved.drives = mounted_drives(cpu);
    Ok(())
}

/// Game profiles share the portable library when one is selected.
pub(crate) fn games_dir(config: Option<&std::path::Path>) -> Option<PathBuf> {
    rust_dos::hostdirs::library_dir(config).map(|dir| dir.join("games"))
}

/// The folder for what only the user makes, the save states and the
/// installed games that are remembered: beside the configuration file
/// `config`. While that one came with a game (`config::Config::kept_to`),
/// it is a folder of its own beside the user's. Both name drives of the
/// host.
pub(crate) fn own_library(config: Option<&std::path::Path>) -> Option<PathBuf> {
    let Some(name) = config.and_then(games::kept_name) else {
        return rust_dos::hostdirs::library_dir(config);
    };
    let own = config::own_file(config::exe_dir().as_deref(), config::default_path());
    let users = rust_dos::hostdirs::library_dir(own.as_deref()).or_else(config::user_dir)?;
    Some(users.join("folders").join(name))
}

/// The folder of a configuration file, which MOUNT -pr takes relative paths
/// from.
pub(crate) fn config_dir(config: Option<&std::path::Path>) -> Option<PathBuf> {
    std::path::absolute(config?).ok()?.parent().map(std::path::Path::to_path_buf)
}

/// The game profile `query` names: its entry, its text and its folder.
pub(crate) fn find_game(config: Option<&std::path::Path>, query: &str) -> Result<(GameEntry, String, PathBuf), String> {
    let dir = games_dir(config).ok_or("--game needs a configuration file, beside which the games folder is")?;
    let games = games::list(&dir);
    let entries: Vec<GameEntry> = games.iter().map(|(e, _)| e.clone()).collect();
    let entry = match games::find(&entries, query) {
        Some(entry) => entry.clone(),
        None => {
            let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
            return Err(crate::path_errors::game_not_found(query, &dir, config, &ids));
        }
    };
    let text = games.into_iter().find(|(e, _)| e.id == entry.id).map(|(_, t)| t).unwrap_or_default();
    Ok((entry, text, dir))
}

/// Tell those of `warnings` that say what of a configuration isn't used
/// (`config::LEFT_OUT`) over the picture: who started rust-dos by a double
/// click sees neither the terminal nor the log.
pub(crate) fn tell_left_out(cpu: &mut Cpu, warnings: &[String]) {
    let title = "Part of this game's configuration isn't used";
    for note in warnings.iter().filter_map(|w| w.strip_prefix(config::LEFT_OUT)) {
        let notice = (title.to_string(), note.to_string());
        if !cpu.bus.notices.contains(&notice) {
            cpu.bus.notices.push(notice);
        }
    }
}

/// Say that the save states and the installed games beside the
/// configuration file `config` aren't used, where an earlier version left
/// some and none were made in their new place (`own_library`) yet.
pub(crate) fn tell_unused_library(cpu: &mut Cpu, config: &std::path::Path) {
    let old = rust_dos::hostdirs::library_dir(Some(config));
    let (Some(old), Some(new)) = (old, own_library(Some(config))) else {
        return;
    };
    let Some(what) = unused_library(&old, &new) else {
        return;
    };
    let name = config.file_name().unwrap_or_default().to_string_lossy();
    let text = format!("Start with --config {name} to use {what} in this folder");
    config_warning(cpu, &format!("{text} ({})", mount::display_host_path(&old)));
    let title = "This folder's saves aren't used".to_string();
    cpu.bus.notices.push((title, text));
}

/// What of `old` is no longer used, as `new` is and has nothing yet.
fn unused_library(old: &std::path::Path, new: &std::path::Path) -> Option<&'static str> {
    let has = |dir: &std::path::Path, name: &str| {
        std::fs::read_dir(dir.join(name)).is_ok_and(|mut entries| entries.next().is_some())
    };
    if old == new || has(new, "states") || has(new, "installed") {
        return None;
    }
    match (has(old, "states"), has(old, "installed")) {
        (true, true) => Some("the saves and the installed games"),
        (true, false) => Some("the saves"),
        (false, true) => Some("the installed games"),
        (false, false) => None,
    }
}

/// A configuration problem: shown on the terminal and written to the log.
pub(crate) fn config_warning(cpu: &mut Cpu, msg: &str) {
    eprintln!("[CONFIG] Warning: {}", msg);
    cpu.bus.log_string(&format!("[CONFIG] Warning: {}", msg));
}

/// The note in the box above the first DOS prompt: the configuration
/// file in use.
pub(crate) fn banner_notes(config: &config::Config, no_config: bool) -> Vec<(String, String)> {
    let file = match &config.source {
        Some(path) => {
            let path = mount::display_host_path(&std::path::absolute(path).unwrap_or_else(|_| path.clone()));
            if config.created { format!("{} (new)", path) } else { path }
        }
        None if no_config => "none (--no-config)".to_string(),
        None => "none".to_string(),
    };
    let names = config.left_out.iter().map(|note| short_note(note));
    let names = names.collect::<Vec<_>>().join(", ");
    let left_out = (config::LEFT_OUT.to_string(), names);
    std::iter::once(("Config file: ".to_string(), file))
        .chain((!config.left_out.is_empty()).then_some(left_out))
        .collect()
}

/// What `note` (`config::LEFT_OUT`) says in the few columns that the box
/// has: the drive's letter or the setting's name, and the end of the path
/// after a drive's. The messages over the picture and the log have it all.
fn short_note(note: &str) -> String {
    const PATH_COLUMNS: usize = 24;
    let note = note.strip_prefix(config::LEFT_OUT).unwrap_or(note);
    let Some((name, rest)) = note.split_once(" is ") else {
        return note.to_string();
    };
    if !name.starts_with("drive ") {
        return name.to_string();
    }
    let path = rest.split(", outside ").next().unwrap_or(rest);
    let path = path.split(", a system ").next().unwrap_or(path);
    let columns = path.chars().count();
    match columns > PATH_COLUMNS {
        true => {
            let end: String = path.chars().skip(columns - PATH_COLUMNS + 3).collect();
            format!("{name} (...{end})")
        }
        false => format!("{name} ({path})"),
    }
}

/// Take the host's programs from the user's own configuration file
/// (`config::host_code`), whichever file is used (`used`), and keep the
/// machine from changing it (`keep_from_machine`).
pub(crate) fn protect_own_files(used: Option<&std::path::Path>) {
    let home = rust_dos::hostdirs::home_dir();
    let own = config::own_file(config::exe_dir().as_deref(), config::default_path());
    config::set_host_code(own.as_deref(), home.as_deref());
    keep_from_machine(used);
}

/// Keep the machine from changing the program, the user's own
/// configuration files, the one used (`used`), and what beside them names
/// folders or other computers: the game profiles, the installed games that
/// are remembered, the save states, the fetched phone book, the prompt's
/// history, what the player lets go online, and the finished shaders, which
/// the host's graphics driver runs (own_files.rs). The per-user file is
/// among them where one beside the program goes before it: another copy of
/// rust-dos reads it.
pub(crate) fn keep_from_machine(used: Option<&std::path::Path>) {
    let own = config::own_file(config::exe_dir().as_deref(), config::default_path());
    let users = own.into_iter().chain(config::default_path());
    let used = used.map(std::path::Path::to_path_buf);
    let mut files: Vec<PathBuf> = users.clone().chain(used).collect();
    let folders: Vec<PathBuf> = files
        .iter()
        .filter_map(|file| own_library(Some(file)))
        .chain(config::user_dir())
        .collect();
    let games = files.iter().filter_map(|file| games_dir(Some(file)));
    // Only the records in it: the C: of a game can have this name.
    let installed = folders.iter().map(|dir| dir.join("installed"));
    let records: Vec<PathBuf> = games.chain(installed).collect();
    // Where `own_library` keeps the states of downloads.
    let downloads = users
        .filter_map(|file| rust_dos::hostdirs::library_dir(Some(&file)))
        .chain(config::user_dir())
        .map(|dir| dir.join("folders"));
    let states = folders.iter().map(|dir| dir.join("states"));
    let shaders = config::user_dir().map(|dir| dir.join(rust_dos::render::SHADERS_FOLDER));
    let states: Vec<PathBuf> = states.chain(downloads).chain(shaders).collect();
    files.extend(rust_dos::serial::phonebook::cache_path());
    files.extend(rust_dos::cmdline::default_history_file());
    files.extend(rust_dos::consent::asked_file());
    rust_dos::own_files::protect(&files, &records, &states);
}

/// Find and parse the configuration file (see config.rs for the lookup
/// order). Problems in the file are reported, and only a missing
/// `--config` file or lines that contradict each other
/// (`config::Config::errors`) stop the emulator. The file used goes to the
/// log once there is one (see `create_cpu`).
pub(crate) fn load_config(args: &Args) -> Result<config::Config, String> {
    if args.no_config {
        // They aren't read now, but the next start may read them.
        keep_from_machine(None);
        return Ok(config::Config::default());
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let home = rust_dos::hostdirs::home_dir();
    protect_own_files(None);
    let config = config::load(
        args.config.as_deref(),
        &cwd,
        config::exe_dir().as_deref(),
        config::default_path(),
        home.as_deref(),
    )?;
    // The profiles beside a file that came with a game did too.
    let games = games_dir(config.source.as_deref());
    games::keep_profiles_to(config.kept_to.clone().zip(games));
    // Again: the load can have written the per-user file.
    protect_own_files(config.source.as_deref());
    if config.created
        && let Some(path) = &config.source
    {
        eprintln!("[CONFIG] Created default configuration file {}", path.display());
    }
    for warning in &config.warnings {
        eprintln!("[CONFIG] Warning: {}", warning);
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves that an earlier version made beside a download's
    /// configuration are told of until there are some in the new place.
    #[test]
    fn saves_left_beside_a_download_are_told_of() {
        let dir = crate::test_dir::path("unused-library");
        let _ = std::fs::remove_dir_all(&dir);
        let (old, new) = (dir.join("old"), dir.join("new"));
        assert_eq!(unused_library(&old, &new), None);
        std::fs::create_dir_all(old.join("states")).unwrap();
        assert_eq!(unused_library(&old, &new), None);
        std::fs::create_dir_all(old.join("states/game")).unwrap();
        assert_eq!(unused_library(&old, &new), Some("the saves"));
        assert_eq!(unused_library(&old, &old), None);
        std::fs::create_dir_all(new.join("states/game")).unwrap();
        assert_eq!(unused_library(&old, &new), None);
    }

    /// What AUTOEXEC.BAT couldn't mount isn't there at the next start: a
    /// drive the player mounts in its place is one to save.
    #[test]
    fn a_line_that_couldnt_mount_mounts_nothing_at_the_next_start() {
        let dir = std::path::absolute(crate::test_dir::path("startup-refused")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["c/GAME", "outside"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let outside = dir.join("outside").display().to_string();
        let lines = format!("MOUNT E \"{outside}\"\r\nMOUNT F C:\\GAME\r\n");
        std::fs::write(dir.join("c/AUTOEXEC.BAT"), lines).unwrap();
        let mut cpu = Cpu::new(dir.join("c"));
        let saved = Saved {
            file: None,
            launcher: None,
            own_title: None,
            title: None,
            known_good: None,
            almanac: None,
            fetched_range: None,
            autoexec: Vec::new(),
            foreign: false,
            settings: Settings::default(),
            drives: BTreeMap::new(),
        };
        assert_eq!(startup_mount_drives(&cpu, &saved), [4, 5]);
        cpu.start_dos();
        cpu.queue_batch_file("C:\\AUTOEXEC.BAT");
        for _ in 0..400 {
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
        }
        assert_eq!(startup_mount_drives(&cpu, &saved), [5]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The C: that a start without one has is the current folder, given as
    /// a relative path. As D: it is saved by its whole path, since the
    /// file's paths are from the file's folder, and C: as empty, unless
    /// `[autoexec]` empties it.
    #[test]
    fn c_moved_to_d_is_saved_as_the_folder_it_is() {
        // A folder of the repository, which isn't written to.
        let whole = std::path::absolute("src").unwrap();
        let mut cpu = Cpu::new("src".into());
        let mut saved = Saved {
            file: None,
            launcher: None,
            own_title: None,
            title: None,
            known_good: None,
            almanac: None,
            fetched_range: None,
            autoexec: Vec::new(),
            foreign: false,
            settings: Settings::default(),
            drives: mounted_drives(&cpu),
        };
        cpu.bus.remount_drive(2, 3).unwrap();
        let changes = drive_changes(&cpu, &saved);
        let drives: Vec<_> =
            changes.iter().map(|(d, spec)| (*d, spec.as_ref().map(|s| s.path.clone()))).collect();
        assert_eq!(drives, [(2, None), (3, Some(whole))]);
        saved.autoexec = vec!["MOUNT -u C".to_string()];
        let changes = drive_changes(&cpu, &saved);
        assert_eq!(changes.iter().map(|(d, _)| *d).collect::<Vec<_>>(), [3]);
    }

    /// Saved, the disc of one game would be the player's CD drive for
    /// every other game.
    #[test]
    fn a_games_music_cd_is_not_saved() {
        use rust_dos::disk::MountOptions;
        let dir = std::path::absolute(crate::test_dir::path("music-cd-saved")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Music")).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        let opts = MountOptions {
            kind: DriveKind::CdRom,
            ..Default::default()
        };
        let music = dir.join("Music");
        cpu.bus.mount_drive(3, &music, opts, false).unwrap();
        assert!(mounted_drives(&cpu).contains_key(&3), "the player's");
        cpu.bus.music_cd = Some((3, music));
        assert_eq!(mounted_drives(&cpu).into_keys().collect::<Vec<_>>(), [2]);
    }

    /// A long folder leaves the drive's letter in the box's one line.
    #[test]
    fn the_box_names_the_drive_before_its_shortened_folder() {
        let long = r"Left out: drive E is D:\games\a long folder name\another one\outside, outside D:\g (x)";
        assert_eq!(short_note(long), r"drive E (...e\another one\outside)");
        assert_eq!(short_note(r"Left out: drive E is D:\cd, outside D:\g (x)"), r"drive E (D:\cd)");
        assert_eq!(short_note("Left out: open_with is read only from a.conf"), "open_with");
    }
}
