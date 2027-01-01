//! Game profiles: a game's own settings and the commands that start it, in
//! a configuration file of its own (`games/<id>.conf` beside the
//! configuration file in use; in the browser, the page keeps them). A
//! profile has `[game]` with its `name=`, the settings that differ from the
//! configuration's in their sections, its `[drives]`, and `[autoexec]` with
//! the commands that start it:
//!
//! ```ini
//! [game]
//! name=Commander Keen 4
//!
//! [emulator]
//! cycles=10000
//!
//! [autoexec]
//! C:
//! CD \KEEN4
//! KEEN4E
//! ```
//!
//! Launching a game layers its settings over the configuration's, mounts
//! its drives and runs its commands; once they are done and the prompt is
//! back, the configuration's settings and drives are.
//!
//! `[game]`'s `achievements=` says which version of the game it is for
//! RetroAchievements: the hash of its archive, or the archive (a zip or a
//! .dosz, relative to the games folder).
//!
//! `[game]`'s `year=`, `publisher=` and `notes=` describe the game for
//! the almanac (almanac.rs), whose reports carry them. `uuid=`, which
//! every new profile gets, is the profile's own: the almanac replaces the
//! report sent with it before instead of adding another, so a game's
//! report can be sent again as its settings change. A package's profile
//! gets one of its own, never the package's.
//!
//! A game's metadata, `<id>.meta` beside its profile (metadata.rs), says
//! which edition and version it is, and whether its configuration was
//! validated.
//!
//! `[game]`'s `overlay=true`, which new profiles have, leaves the game's
//! own drives (its `[drives]`' host directories and disk images) as they
//! are: what the game changes on them goes to `saves/<id>/<drive letter>`
//! (a disk image's to a delta file there, `diskdelta`) beside the
//! games folder (`saves_dir`, `overlay_drives`), and deleting that
//! (`reset`) takes the game back to how it was installed.

use crate::beside::Opening;
use crate::config::{self, DriveChange, Settings};
use crate::cpu::Cpu;
use crate::hostfs;
use crate::metadata;
use crate::mount::MountSpec;
use std::path::{Path, PathBuf};

/// A game in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    /// Its file's name without `.conf`.
    pub id: String,
    pub name: String,
    /// The command that starts it: the last of its `[autoexec]`.
    pub command: String,
}

/// A game to make a profile of (the settings window's dialog): its name,
/// the DOS directory it is in and the command that starts it, and what
/// the almanac is told of it: its year, publisher and the player's notes,
/// each empty if not given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGame {
    pub name: String,
    pub directory: String,
    pub command: String,
    pub year: String,
    pub publisher: String,
    pub notes: String,
}

/// Whether `text` is a UUID as `[game]`'s `uuid` has it: 32 hex digits in
/// groups of 8, 4, 4, 4 and 12, with dashes between.
pub fn valid_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A new random (version 4) UUID, or None where there are no random
/// numbers to be had (the browser, which doesn't report to the almanac).
pub fn new_uuid() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).ok()?;
        b[6] = (b[6] & 0x0F) | 0x40;
        b[8] = (b[8] & 0x3F) | 0x80;
        let hex: String = b.iter().map(|x| format!("{:02x}", x)).collect();
        Some(format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        ))
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// The profile `text` with a `uuid=` of its own in `[game]`, if it has
/// none yet: a new one (`new_uuid`).
pub fn with_uuid(text: &str) -> String {
    if game_value(text, "uuid").is_some_and(|v| valid_uuid(&v)) {
        return text.to_string();
    }
    match new_uuid() {
        Some(uuid) => set_game_key(text, "uuid", &uuid, false),
        None => text.to_string(),
    }
}

/// `[game]`'s `year` as typed: None if nothing is, an error if it isn't a
/// year from 1970 to 2100. The profile, the new game dialog and the
/// almanac's report dialog all take it so.
pub fn parse_year(text: &str) -> Result<Option<i32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<i32>() {
        Ok(year) if (1970..=2100).contains(&year) => Ok(Some(year)),
        _ => Err(format!("The year '{}' isn't a year such as 1993", text)),
    }
}

/// `text` as `[game]`'s `publisher` and `notes` keep it: on one line, each
/// run of white space a single space, or None if it is empty.
pub fn one_line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// The `[game]` lines of what the almanac is told of a game: `year=`,
/// `publisher=` and `notes=`, those given.
fn about_lines(year: &str, publisher: &str, notes: &str) -> Result<String, String> {
    let mut text = String::new();
    if let Some(year) = parse_year(year)? {
        text.push_str(&format!("year={}\n", year));
    }
    for (key, value) in [("publisher", publisher), ("notes", notes)] {
        if let Some(value) = one_line(value) {
            text.push_str(&format!("{}={}\n", key, value));
        }
    }
    Ok(text)
}

/// A profile's name and command, from its text.
pub fn entry(id: &str, text: &str) -> GameEntry {
    // Its drives don't matter here, and reading them looks at them.
    let _off = hostfs::keep_off_shares(&[]);
    let config = config::parse(text, Path::new("/"), None);
    GameEntry {
        id: id.to_string(),
        name: config.game_name.unwrap_or_else(|| id.to_string()),
        command: match &config.launch {
            Some(launch) => launch.command(),
            None => config.autoexec.last().cloned().unwrap_or_default(),
        },
    }
}

/// A file name for a game called `name`: its letters and digits in lower
/// case, the rest dashes, and a number if `taken` has it.
pub fn slug(name: &str, taken: &[String]) -> String {
    let mut base = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let mut base: String = base.trim_end_matches('-').chars().take(32).collect();
    if base.is_empty() {
        base = "game".to_string();
    }
    let mut id = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&id)) {
        id = format!("{}-{}", base, n);
        n += 1;
    }
    id
}

/// A DOS directory's drive letter, upper case, if it names one, and the
/// rest of it.
fn split_directory(dir: &str) -> (Option<char>, &str) {
    let dir = dir.trim();
    match dir.split_once(':') {
        Some((drive, path)) if drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic()) => {
            (drive.chars().next().map(|c| c.to_ascii_uppercase()), path)
        }
        _ => (None, dir),
    }
}

/// The drive `new`'s directory is on (0 for A:): the one it names, or
/// `current`, the drive at the prompt, for a directory without one.
pub fn directory_drive(new: &NewGame, current: u8) -> u8 {
    match split_directory(&new.directory) {
        (Some(letter), _) => letter as u8 - b'A',
        (None, _) => current,
    }
}

/// `new` with its directory on `drive` (0 for A:) where it names no
/// drive, so that its commands change to the drive its profile records,
/// whatever drive the prompt is on when it starts.
pub fn with_drive(new: &NewGame, drive: u8) -> NewGame {
    match split_directory(&new.directory) {
        (Some(_), _) => new.clone(),
        (None, path) => NewGame {
            directory: format!("{}:{}", crate::disk::drive_letter(drive), path),
            ..new.clone()
        },
    }
}

/// The drives a new profile records: `changes`, those that changed since
/// the configuration was read or saved, then each drive of `keep` as
/// `mounted` has it now, also where the configuration mounts it the
/// same, so the game plays with it whatever the configuration mounts
/// later. A folder or image given as a relative path gets its full path,
/// as the profile's folder isn't the one it was relative to. An empty C:
/// isn't a drive that the game plays with, and no line of its profile.
pub fn profile_drives(
    mut changes: Vec<DriveChange>,
    mounted: &std::collections::BTreeMap<u8, MountSpec>,
    keep: impl IntoIterator<Item = u8>,
) -> Vec<DriveChange> {
    changes.retain(|(drive, spec)| *drive != crate::disk::DRIVE_C || spec.is_some());
    for drive in keep {
        if !changes.iter().any(|(d, _)| *d == drive)
            && let Some(spec) = mounted.get(&drive)
        {
            changes.push((drive, Some(spec.clone())));
        }
    }
    for (_, spec) in changes.iter_mut() {
        if let Some(spec) = spec
            && spec.path.is_relative()
            && let Ok(full) = std::path::absolute(&spec.path)
        {
            spec.path = full;
        }
    }
    changes
}

/// The commands that start `new`: to its drive and directory, then the
/// program.
fn commands(new: &NewGame) -> Vec<String> {
    let mut lines = Vec::new();
    let (drive, path) = split_directory(&new.directory);
    if let Some(letter) = drive {
        lines.push(format!("{}:", letter));
    }
    let path = path.trim().trim_end_matches('\\');
    if !path.is_empty() {
        let path = if path.starts_with('\\') { path.to_string() } else { format!("\\{}", path) };
        lines.push(format!("CD {}", path));
    }
    if !new.command.trim().is_empty() {
        lines.push(new.command.trim().to_string());
    }
    lines
}

/// The first lines of a new profile, for a player who opens the file and
/// misses the rest of the settings. They don't name the file the settings
/// come from for certain: the same profile can start over another one
/// (`--config`, `launcher=`).
const PROFILE_NOTE: &str = "\
# Only what this game changes is here. Every other setting comes from the
# main configuration (usually rust-dos.conf).
";

/// The profile of `new`: `PROFILE_NOTE`, its name, the settings of
/// `current` that differ from `base` (the configuration's), the drives
/// that differ, and the commands that start it.
pub fn profile_text(
    new: &NewGame,
    base: &Settings,
    current: &Settings,
    drives: &[DriveChange],
    home: Option<&Path>,
) -> Result<String, String> {
    if new.name.trim().is_empty() {
        return Err("The game needs a name".to_string());
    }
    if new.command.trim().is_empty() {
        return Err("The game needs a command that starts it".to_string());
    }
    let mut text = format!("{}[game]\nname={}\n", PROFILE_NOTE, new.name.trim());
    text.push_str(&about_lines(&new.year, &new.publisher, &new.notes)?);
    text.push_str("overlay=true\n");
    if let Some(uuid) = new_uuid() {
        text.push_str(&format!("uuid={}\n", uuid));
    }
    let settings = config::update_text("", base, current, drives, home);
    if !settings.is_empty() {
        text.push('\n');
        text.push_str(&settings);
    }
    text.push_str("\n[autoexec]\n");
    for line in commands(new) {
        text.push_str(&line);
        text.push('\n');
    }
    Ok(text)
}

/// The text of a new profile named `name` that starts `launch` (a
/// program a setup installed in the built-in Windows): `windows=builtin`,
/// its settings and drives as they differ from `base`, as `profile_text`
/// writes them, and the `[launch]` section in place of `[autoexec]`
/// commands.
pub fn launch_profile_text(
    name: &str,
    base: &Settings,
    current: &Settings,
    drives: &[DriveChange],
    home: Option<&Path>,
    launch: &crate::launch::Launch,
) -> Result<String, String> {
    let name = one_line(name).ok_or("The game needs a name")?;
    let mut text = format!(
        "{}[game]\nname={}\nwindows=builtin\noverlay=true\n",
        PROFILE_NOTE,
        name
    );
    if let Some(uuid) = new_uuid() {
        text.push_str(&format!("uuid={}\n", uuid));
    }
    // `windows=builtin` turns the built-in Windows on while it plays.
    let current = Settings {
        win32: base.win32,
        ..current.clone()
    };
    let settings = config::update_text("", base, &current, drives, home);
    if !settings.is_empty() {
        text.push('\n');
        text.push_str(&settings);
    }
    text.push('\n');
    text.push_str(&launch.to_section());
    Ok(text)
}

/// Of the profiles `profiles` (each its id and text, in the games folder
/// `dir`), the one that starts what the new profile `new` would: the same
/// program in its `[launch]`, whatever installs and patches it there, and
/// each of its drives among the profile's, the same letter, options and
/// folder, however the folder is spelt (`~/`, a relative path, case where
/// the host ignores it). A setup run again, or a program added twice, gets
/// that one instead of a second.
pub fn same_launch<'a>(
    profiles: &'a [(GameEntry, String)],
    new: &str,
    dir: &Path,
    home: Option<&Path>,
) -> Option<&'a GameEntry> {
    let new = config::parse(new, dir, home);
    let launch = new.launch.as_ref()?;
    // The same folder, whatever its spelling (case, links).
    let near = |path: &Path| (!hostfs::is_share(path)).then(|| path.canonicalize().ok())?;
    let same = |a: &Path, b: &Path| a == b || near(a).is_some_and(|a| near(b) == Some(a));
    // Their drives are looked at, and not those of another computer.
    let _off = hostfs::keep_off_shares(&[dir]);
    profiles
        .iter()
        .find(|(_, text)| {
            let have = config::parse(text, dir, home);
            have.launch.as_ref().is_some_and(|have| have.starts_as(launch))
                && new.drives.iter().all(|d| {
                    have.drives
                        .iter()
                        .any(|h| h.drive == d.drive && h.opts == d.opts && same(&h.path, &d.path))
                })
        })
        .map(|(entry, _)| entry)
}

/// A profile ready to launch: the settings it plays with, its drives and
/// the commands that start it.
#[derive(Debug)]
pub struct Prepared {
    /// The machine configuration actually read for this launch.
    pub launcher: Option<PathBuf>,
    pub name: String,
    /// The settings below the profile's: the launcher's, if it has one.
    pub base: Settings,
    pub settings: Settings,
    pub drives: Vec<MountSpec>,
    pub autoexec: Vec<String>,
    /// The one of them that starts the game, if `[launch]` made them.
    pub game_command: Option<String>,
    /// The disk images that its BOOT lines name, which it may use too.
    /// Those outside its folder were left out with their lines
    /// (`config::confine`), unless the player allowed them.
    pub boots: Vec<MountSpec>,
    /// For a profile that came with its game, the files elsewhere that its
    /// images use (`parents=`), which `mount_profile_drives` needs.
    pub near: Option<Vec<PathBuf>>,
    /// What RetroAchievements knows the game by (`achievements=`).
    pub achievements: Option<String>,
    /// Its drives' changes go to its saves folder (`overlay=`,
    /// `overlay_drives`).
    pub overlay: bool,
    /// The keys pressed as it starts (`input=`, autoinput.rs).
    pub input: Option<String>,
    /// Its gamepad mapping's lines (`[gamepad]`, padmap.rs).
    pub pad: Vec<(String, String)>,
    /// How it is played on a touchscreen (`[touch]`, touch.rs), its own
    /// settings over the almanac's.
    pub touch: crate::touch::Touch,
    /// Whether its package has launch configurations to choose from
    /// (`variants=`).
    pub variants: bool,
    /// The installer archives unpacked before it starts (`[install]`,
    /// install.rs).
    pub install: Vec<crate::install::Step>,
    /// The .reg file put into the built-in Windows' registry as it starts
    /// (`<id>.reg` beside the profile).
    pub registry: Option<String>,
    /// Problems in the profile.
    pub warnings: Vec<String>,
    /// Whether the profile has a `windows_color_depth` line of its own,
    /// which ends Display Properties' pick (`hardware::profile_started`).
    pub own_win32_depth: bool,
    /// Its saves folder, held while it plays (`overlay_drives`).
    pub saves_lock: Option<SavesLock>,
}

/// A game's saves folder held by the one rust-dos that plays it: two
/// playing it at once would each write its changes over the other's.
/// The system lets go of it when the game ends, or the program does.
#[derive(Clone, Debug)]
pub struct SavesLock(#[allow(dead_code)] std::sync::Arc<std::fs::File>);

/// Hold the saves folder `saves` (`SavesLock`), or say why not: another
/// rust-dos plays the game. Where locks can't be had (a frontend's
/// storage, a file system without them), the folder isn't held.
fn lock_saves(saves: &Path) -> Result<Option<SavesLock>, String> {
    if hostfs::is_foreign(saves) || std::fs::create_dir_all(saves).is_err() {
        return Ok(None);
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(saves.join(".lock")) else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(SavesLock(std::sync::Arc::new(file)))),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err(format!("the game is being played already, by another Rust-DOS, which writes its changes in {}", saves.display()))
        }
        Err(std::fs::TryLockError::Error(_)) => Ok(None),
    }
}

/// The profile `text` (of the game `id`) over the settings `base`: what it
/// sets, and the rest as `base` has it. Paths in it are relative to `dir`.
pub fn prepare(id: &str, base: &Settings, text: &str, dir: &Path, home: Option<&Path>) -> Result<Prepared, String> {
    prepare_with_launcher(id, base, text, dir, home, None)
}

pub type LauncherOverrides<'a> = dyn Fn(&mut Settings) -> Result<(), String> + 'a;

/// A front end that supports linked launchers supplies the same
/// overrides it applies to the startup file. The profile goes last.
pub fn prepare_with_launcher(
    id: &str,
    base: &Settings,
    text: &str,
    dir: &Path,
    home: Option<&Path>,
    configure: Option<&LauncherOverrides<'_>>,
) -> Result<Prepared, String> {
    let (text, left_out) = checked_profile(id, text, dir, home)?;
    let text = &*text;
    let own = config::parse(text, dir, home);
    // First, as a [launch] with a mistake makes no commands: its errors
    // say why.
    if !own.errors.is_empty() {
        return Err(format!("The profile {}: {}", id, own.errors.join("; ")));
    }
    if own.autoexec.is_empty() {
        let missing = "has no commands to start the game ([autoexec] or [launch])";
        return Err(format!("The profile {} {}", id, missing));
    }
    // Load only settings. Running a launcher's commands again could
    // start the installer in place of the installed shortcut.
    let machine = if let (Some(file), Some(configure)) = (&own.game_launcher, configure) {
        let bytes = hostfs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let folder = file.parent().unwrap_or(dir);
        let config =
            config::parse(&crate::dosstr::decode_cp437(&bytes), folder, home).as_main("");
        if !config.errors.is_empty() {
            return Err(format!("{}: {}", file.display(), config.errors.join("; ")));
        }
        let mut settings = Settings::from_config(&config);
        configure(&mut settings)?;
        Some(settings)
    } else {
        None
    };
    let player = base.almanac;
    let base = machine.as_ref().unwrap_or(base);
    // The configuration's settings as a file would have them, then the
    // profile's, which win.
    let mut base_text =
        format!("{}\n", config::update_text("", &Settings::default(), base, &[], home));
    if crate::almanac_note::Note::is_in(text) {
        base_text.push_str(&crate::almanac::machine_lines());
    }
    let layered = config::parse(&format!("{}{}", base_text, text), dir, home);
    let mut settings = Settings::from_config(&layered);
    // The profile's renderer is its own lines' alone, which replaces the
    // configuration's (`Config::renderer`).
    settings.renderer = own.renderer_over(base.renderer);
    // A game's profile, which can come from anywhere, turns the almanac off
    // for itself and never on.
    if settings.almanac.is_on() {
        settings.almanac = player;
    }
    // `base_text` has no `[phonebook]`, which isn't among the settings
    // `update_text` writes: the base's numbers go after the profile's
    // own, as the first line of a number is the one dialed.
    settings.serial.phonebook.extend_from_slice(&base.serial.phonebook);
    let below = config::parse(&base_text, dir, home);
    let mut warnings = own.warnings_over(&layered, &below);
    warnings.extend(left_out);
    if own.empty_c {
        let warning = "C= without a folder or image is for the configuration file: \
                       the game starts with the C: there is";
        warnings.push(warning.to_string());
    }
    let boot_images = boots_of(&own);
    let came_with = came_with(&own, dir);
    let boots = own.autoexec.iter().any(|line| starts_with_word(line, "BOOT"));
    match own.game_windows.as_deref() {
        // Its .exe runs in the built-in Windows, unless the profile's own
        // `builtin_windows` line turns that off (the settings window writes
        // one there when it is turned off and saved while the game plays).
        Some("builtin") => {
            if own.win32 == Some(config::Win32Mode::Off) {
                let warning = "windows=builtin, but builtin_windows=false: \
                               the game's programs run their DOS stubs";
                warnings.push(warning.to_string());
            } else {
                settings.win32 = config::Win32Mode::On;
            }
            if boots {
                warnings.push("windows=builtin, but [autoexec] boots a system".to_string());
            }
        }
        Some("image") if !boots => {
            let warning = "windows=image needs [autoexec] to BOOT a Windows disk image";
            warnings.push(warning.to_string());
        }
        _ => {}
    }
    let own_win32_depth =
        own.win32_depth.is_some() || own.says_default("emulator", "windows_color_depth");
    // The player's own mapping, with one line even, goes before the
    // almanac's, which they said yes to.
    let mut pad = own.game_pad;
    if pad.is_empty() {
        match crate::almanac_note::Note::pad_of(text) {
            Ok(almanac) => pad = almanac,
            Err(problem) => warnings.push(problem),
        }
    }
    let touch = own.game_touch.over(crate::almanac_note::Note::of_profile(text).touch);
    let (install, install_warnings) = crate::install::parse(&own.game_install);
    warnings.extend(install_warnings);
    let reg = dir.join(format!("{}.reg", id));
    let registry = hostfs::read(reg).ok().map(|bytes| crate::dosstr::from_bytes(&bytes));
    Ok(Prepared {
        near: came_with.then(|| own.game_parents.clone()),
        boots: boot_images,
        launcher: own.game_launcher.filter(|_| machine.is_some()),
        name: own.game_name.clone().unwrap_or_else(|| id.to_string()),
        base: base.clone(),
        settings,
        drives: own.drives,
        game_command: own.launch.as_ref().map(|launch| launch.game_command()),
        autoexec: own.autoexec,
        achievements: own.game_achievements,
        overlay: own.game_overlay,
        // They are the game's, and not for an installer that runs alone.
        input: own.game_input.filter(|_| own.installs.is_none()),
        pad,
        touch,
        variants: own.game_variants,
        install,
        registry,
        warnings,
        own_win32_depth,
        saves_lock: None,
    })
}

/// The text of the profile `id` as it may start, and what it has that
/// isn't used (`config::LEFT_OUT`): the settings that run programs of the
/// host, and what `looked_at` leaves out. A game whose C: is outside
/// doesn't start, as its commands would run on the C: from before.
fn checked_profile<'a>(
    id: &str,
    text: &'a str,
    dir: &Path,
    home: Option<&Path>,
) -> Result<(std::borrow::Cow<'a, str>, Vec<String>), String> {
    let mut left_out = config::host_code_notes(text);
    let LookedAt { text, notes, new } = look_at(text, dir, home);
    if let Some((line, file)) = new.first() {
        let what = needed_for(line);
        let file = crate::outside_drives::shown(&crate::mount::display_host_path(file));
        return Err(format!(
            "{id} doesn't start: {what} now uses {file}, which you weren't asked about. \
             Starting it on the settings window's Games page asks whether to allow it"
        ));
    }
    let outside = config::drives_outside(&text);
    // The player can have given it another C:, or disk to boot, since.
    let missing = |line: &str| {
        let own = config::parse(&text, dir, home);
        match config::is_boot(line) {
            true => !own.autoexec.iter().any(|own| config::is_boot(own)),
            false => own.drive(crate::disk::DRIVE_C).is_none(),
        }
    };
    let needed = outside.iter().find_map(|line| {
        let needed = config::needed_drive(line)?;
        missing(line).then_some((line, needed))
    });
    if let Some((line, needed)) = needed {
        let file = crate::mount::display_host_path(&dir.join(format!("{}.conf", id)));
        let line = crate::outside_drives::shown(line);
        return Err(format!(
            "{id} doesn't start: {needed} is outside its own folder ({line}). Starting it \
             on the settings window's Games page asks whether to allow it (its profile is {file})"
        ));
    }
    left_out.extend(notes);
    Ok((text, left_out))
}

/// The games folder beside a `rust-dos.conf` that isn't the user's own
/// (`keep_profiles_to`).
struct KeptProfiles {
    root: PathBuf,
    /// By the host's own name.
    games: PathBuf,
    /// The drives elsewhere that the player allowed since the start, or
    /// that came with a game they imported.
    allowed: Vec<MountSpec>,
}

impl KeptProfiles {
    fn are_in(&self, dir: &Path) -> bool {
        config::resolved(dir).as_ref() == Some(&self.games)
    }
}

static KEPT: std::sync::Mutex<Option<KeptProfiles>> = std::sync::Mutex::new(None);

/// The profiles in a games folder keep to the folder before it: a download
/// that is started in brought them with its configuration
/// (`config::Config::kept_to`). None where they are the user's own.
pub fn keep_profiles_to(folders: Option<(PathBuf, PathBuf)>) {
    let kept = folders.map(|(root, games)| KeptProfiles {
        root,
        games: config::resolved(&games).unwrap_or(games),
        allowed: Vec::new(),
    });
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = kept;
}

/// The folder that the profiles of the games folder in use keep to
/// (`keep_profiles_to`), if they have to.
pub(crate) fn kept_root() -> Option<PathBuf> {
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    kept.as_ref().map(|kept| kept.root.clone())
}

/// The name for what belongs to the folder of the configuration file
/// `config`, while the profiles beside it keep to that folder
/// (`keep_profiles_to`): the same at each start in it, and another one for
/// another folder of that name.
pub fn kept_name(config: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let real = |path: &Path| config::resolved(path).unwrap_or(path.to_path_buf());
    let folder = hostfs::absolute(config).ok()?;
    let folder = real(folder.parent()?);
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let root = real(&kept.as_ref()?.root);
    if folder != root {
        return None;
    }
    let hash = Sha256::digest(root.as_os_str().as_encoded_bytes());
    let hash: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    Some(format!("{name}-{hash}"))
}

/// The folder that the profiles in `dir` keep to, if they have to, and the
/// drives elsewhere that they may have.
fn kept_profiles(dir: &Path) -> Option<(PathBuf, Vec<MountSpec>)> {
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = kept.as_ref().filter(|kept| kept.are_in(dir))?;
    Some((kept.root.clone(), kept.allowed.clone()))
}

/// Whether the profile read as `own`, in the folder `dir`, came with a
/// game: it was made from a package or another configuration, or is beside
/// a configuration that isn't the user's own (`keep_profiles_to`).
pub(crate) fn came_with(own: &config::Config, dir: &Path) -> bool {
    own.game_source.is_some() || own.game_checked.is_some() || kept_profiles(dir).is_some()
}

/// The drives of the profile `text`, and the images it boots.
fn used_by(text: &str, dir: &Path, home: Option<&Path>) -> Vec<MountSpec> {
    let own = config::parse(text, dir, home);
    let lines = own.autoexec.iter().map(String::as_str);
    let boots = crate::boot_command::images_named(lines, &own.drives);
    own.drives.into_iter().chain(boots).collect()
}

/// The player imported a game whose profile in `dir` has the drives
/// `drives`, or allowed them: they are used until rust-dos ends.
pub(crate) fn allow_kept(dir: &Path, drives: Vec<MountSpec>) {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = kept.as_mut().filter(|kept| kept.are_in(dir)) {
        kept.allowed.extend(drives);
    }
}

/// The profile `text` for its settings alone, whose drives are mounted
/// already: they aren't looked at again.
pub fn for_settings(text: &str) -> String {
    config::without_game_keys(text, &IMPORT_MARKS)
}

/// What a game needs `line` for, one of `config::drives_outside`, as a
/// message names it.
pub(crate) fn needed_for(line: &str) -> String {
    match (config::needed_drive(line), config::drive_of_line(line)) {
        (Some(needed), _) => needed.to_string(),
        (None, Some(drive)) => format!("its drive {}:", crate::disk::drive_key(drive)),
        (None, None) => "a drive".to_string(),
    }
}

/// `looked_at`'s first two.
pub(crate) fn looked_at<'a>(
    text: &'a str,
    dir: &Path,
    home: Option<&Path>,
) -> (std::borrow::Cow<'a, str>, Vec<String>) {
    let LookedAt { text, notes, .. } = look_at(text, dir, home);
    (text, notes)
}

/// A profile's text as it may be used.
pub(crate) struct LookedAt<'a> {
    pub text: std::borrow::Cow<'a, str>,
    /// What was left out.
    pub notes: Vec<String>,
    /// The lines among those whose images use a file elsewhere that the
    /// player wasn't asked about, and the file: the game can have written
    /// its name since the import.
    pub new: Vec<(String, PathBuf)>,
}

impl<'a> LookedAt<'a> {
    fn of(text: std::borrow::Cow<'a, str>, notes: Vec<String>) -> Self {
        LookedAt {
            text,
            notes,
            new: Vec::new(),
        }
    }
}

/// The profile `text`, which was looked at before, without the lines that
/// use what wasn't there then (`LookedAt::new`).
fn without_new<'a>(text: &'a str, dir: &Path, home: Option<&Path>) -> LookedAt<'a> {
    // Its drives, on other computers too, are those that the player allowed
    // as the game was imported.
    let own = config::parse(text, dir, home);
    let mut near = own.game_parents.clone();
    near.push(dir.to_path_buf());
    let _off = off_other_shares(&own.drives, &near);
    // A link that leads nowhere has only its own name.
    let name = |path: &PathBuf| {
        let shown = || PathBuf::from(crate::mount::display_host_path(path));
        config::resolved(path).unwrap_or_else(shown)
    };
    let seen: Vec<PathBuf> = own.game_parents.iter().map(name).collect();
    let is_new = |path: &PathBuf| !seen.contains(&name(path));
    let new_of = |spec: &MountSpec| far_files(spec).into_iter().find(is_new);
    let drives: Vec<(u8, PathBuf)> = own
        .drives
        .iter()
        .filter_map(|spec| Some((spec.drive, new_of(spec)?)))
        .collect();
    // A DOS path in a BOOT line can be one of the host's once the game
    // deleted the file, and nobody was asked about that one.
    let new_in = |line: &str| {
        if config::is_boot(line) {
            let specs = crate::boot_command::images_named([line], &own.drives);
            let mut images = images_of(&specs).chain(specs.iter().flat_map(far_files));
            return images.find(is_new);
        }
        let drive = config::drive_of_line(line)?;
        let (_, file) = drives.iter().find(|(d, _)| *d == drive)?;
        Some(file.clone())
    };
    let new = std::cell::RefCell::new(Vec::new());
    let left = config::without_mounts(text, &|line| match new_in(line) {
        Some(file) => {
            new.borrow_mut().push((line.to_string(), file));
            true
        }
        None => false,
    });
    let new = new.into_inner();
    if new.is_empty() {
        return LookedAt::of(text.into(), Vec::new());
    }
    let shown = crate::mount::display_host_path;
    let note = |(line, file): &(String, PathBuf)| {
        let drive = config::drive_of_line(line).filter(|_| !config::is_boot(line));
        let what = match drive.and_then(|drive| own.drive(drive)) {
            Some(spec) => {
                let drive = crate::disk::drive_key(spec.drive);
                format!("drive {drive} is {}, which now uses", shown(&spec.path))
            }
            None => "the image of BOOT is".to_string(),
        };
        let file = shown(file);
        format!("{}{what} {file}, which you weren't asked about", config::LEFT_OUT)
    };
    LookedAt {
        text: left.into(),
        notes: new.iter().map(note).collect(),
        new,
    }
}

/// The profile `text` without the drives and paths outside its package,
/// where an older version made it from one and didn't look at them, or
/// outside the folder that all profiles in `dir` keep to
/// (`keep_profiles_to`), or that it wasn't seen to use, and what was left
/// out.
pub(crate) fn look_at<'a>(text: &'a str, dir: &Path, home: Option<&Path>) -> LookedAt<'a> {
    if let Some((root, allowed)) = kept_profiles(dir) {
        // Whatever it says itself (`checked=`).
        let confined = config::confine_but(text, dir, &root, &[], &allowed, home);
        let file = config::FILE_NAME;
        let note = |note| format!("{note} (start with --config {file} to use it)");
        let notes = confined.notes.into_iter().map(note).collect();
        return LookedAt::of(confined.text.into(), notes);
    }
    // The import's own line is the first. An older version left those that
    // a package brought after it.
    let sources = config::game_values(text, "source");
    let Some(&source) = sources.first() else {
        // One made from a configuration alone has only the mark, and one
        // that the player wrote is used as it is.
        return match config::game_values(text, "checked").is_empty() {
            true => LookedAt::of(text.into(), Vec::new()),
            false => without_new(text, dir, home),
        };
    };
    if sources.len() == 1 && config::game_values(text, "checked") == sources {
        return without_new(text, dir, home);
    }
    // Reading its drives looks at them.
    let _off = hostfs::keep_off_shares(&[dir]);
    let own = config::parse(text, dir, home);
    // The games folder has none of its files: where the package isn't
    // found, all it uses is outside, and the player is asked.
    let package = made_package(&own, source);
    let root = package.as_deref().unwrap_or(dir);
    let confined = config::confine_but(text, dir, root, &images_beside(root), &[], home);
    let note = |note| format!("{note} (checked={source} under [game] allows all of them)");
    let notes = confined.notes.into_iter().map(note).collect();
    LookedAt::of(confined.text.into(), notes)
}

/// The profile `text` marked as looked at (`config::Config::game_checked`),
/// and with the images elsewhere that its drives' are over. Every other
/// line with a mark goes: the last one counts, and a package can bring
/// some.
pub(crate) fn mark_checked(text: &str, dir: &Path, home: Option<&Path>) -> String {
    let source = config::game_values(text, "source").first().copied();
    let text = config::without_game_keys(text, &IMPORT_MARKS);
    let text = set_game_value(&text, "source", source);
    let text = set_game_value(&text, "checked", source.or(Some("true")));
    let own = config::parse(&text, dir, home);
    let boots = boots_of(&own);
    let mut far: Vec<PathBuf> = own.drives.iter().chain(&boots).flat_map(far_files).collect();
    far.extend(images_of(&boots));
    set_parents(&text, &far)
}

/// The images of the host that the profile `own` boots.
fn boots_of(own: &config::Config) -> Vec<MountSpec> {
    crate::boot_command::images_named(own.autoexec.iter().map(String::as_str), &own.drives)
}

fn images_of(specs: &[MountSpec]) -> impl Iterator<Item = PathBuf> + '_ {
    let of_spec = |spec: &MountSpec| {
        let first = std::iter::once(spec.path.clone());
        first.chain(spec.opts.more_images.clone()).collect::<Vec<_>>()
    };
    specs.iter().flat_map(of_spec)
}

fn set_parents(text: &str, parents: &[PathBuf]) -> String {
    let shown = |path: &PathBuf| crate::mount::display_host_path(path);
    let shown: Vec<String> = parents.iter().map(shown).collect();
    let value = shown.join("|");
    set_game_value(text, "parents", (!value.is_empty()).then_some(&value))
}

/// The files outside the folders of the drive's images that those use. A
/// game can write its image or its CD's sheet as it plays, and with it the
/// name of another file, which nobody saw when the drives were looked at.
pub(crate) fn far_files(drive: &MountSpec) -> Vec<PathBuf> {
    let images = std::iter::once(&drive.path).chain(&drive.opts.more_images);
    let far = images.filter_map(|image| {
        let archive = crate::archive::split(image).map(|(archive, _)| archive);
        let folder = archive.as_ref().unwrap_or(image).parent()?;
        let mut files = crate::host_guard::files_of(image, drive.opts.kind);
        // The player's own systems are any game's to read.
        let is_system = |file: &Path| {
            config::resolved(file).is_some_and(|file| crate::host_guard::is_system(&file))
        };
        files.retain(|file| !config::is_inside(folder, file) && !is_system(file));
        Some(files)
    });
    far.flatten().collect()
}

/// The keys of `[game]` that say what an import saw.
const IMPORT_MARKS: [&str; 3] = ["source", "checked", "parents"];

/// The package that the profile `own`, with `source` for its `source=`,
/// was made from: the folder or archive with that fingerprint. Its drives
/// are in it, but for those that its configuration takes from elsewhere,
/// so it is one of them or a folder that has one in it. None if it can't
/// be told, as where it was edited since.
fn made_package(own: &config::Config, source: &str) -> Option<PathBuf> {
    let systems: Vec<PathBuf> = crate::os_images::list()
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    let is_archive = |path: &Path| crate::archive::is_archive_name(path) && hostfs::is_file(path);
    // The folder or archive that the drives are, or that their images are in.
    let drives: Vec<PathBuf> = own
        .drives
        .iter()
        .map(|d| &d.path)
        .filter(|path| !systems.contains(path))
        .filter_map(|path| match crate::archive::split(path) {
            Some((archive, _)) => Some(archive),
            None if is_archive(path) || hostfs::is_dir(path) => Some(path.clone()),
            None => path
                .parent()
                .filter(|_| hostfs::is_file(path))
                .map(Path::to_path_buf),
        })
        .collect();
    // The folder of the user's own configuration file is no package.
    let users = config::host_code().file;
    let users = users
        .as_deref()
        .and_then(Path::parent)
        .and_then(config::resolved);
    let is_users = |path: &Path| users.is_some() && config::resolved(path) == users;
    let mut with_conf: Vec<&Path> = drives.iter().flat_map(|path| path.ancestors()).collect();
    with_conf.sort();
    with_conf.dedup();
    with_conf.retain(|path| package_has_conf(path) && !is_users(path));
    // The innermost first.
    with_conf.sort_by_key(|path| std::cmp::Reverse(path.components().count()));

    let made_from = |path: &Path| {
        let parts = SourceParts::of(path, !hostfs::is_dir(path));
        // Older profiles' fingerprints have nothing of `as_c`.
        let without = SourceParts {
            as_c: Vec::new(),
            ..parts.clone()
        };
        // By this import, or by the one before it, which looked at no paths.
        [IMPORT_VERSION, IMPORT_VERSION - 1].iter().any(|version| {
            let os = [own.game_os.as_deref(), None];
            let made = |by: &SourceParts| os.iter().any(|os| by.hash(*version, *os) == source);
            made(&parts) || made(&without)
        })
    };
    // Nothing but the fingerprint tells one from a folder or an archive
    // that the profile takes from elsewhere.
    with_conf
        .into_iter()
        .chain(drives.iter().map(PathBuf::as_path))
        .find(|path| made_from(path))
        .map(Path::to_path_buf)
}

/// The profile `text`, made from what is in `root`, without paths outside
/// it and the files and folders `also` (`config::confine`), and marked as
/// looked at. What was left out goes in `warnings`.
fn confined_profile(
    text: &str,
    dir: &Path,
    root: &Path,
    also: &[PathBuf],
    home: Option<&Path>,
    warnings: &mut Vec<String>,
) -> String {
    let confined = config::confine_but(text, dir, root, also, &[], home);
    let allow = config::OUTSIDE.trim_end();
    let note = |note: String| {
        format!("{note}; take {allow} away from its line in the profile to use it")
    };
    warnings.extend(confined.notes.into_iter().map(note));
    mark_checked(&crate::almanac_note::imported(&confined.text, dir), dir, home)
}

/// The files beside the archive `package` where its DOSBox configuration
/// is one of them (`package_dosbox_conf`): a disk image it mounts can be
/// another. None for a package with a configuration in it.
fn images_beside(package: &Path) -> Vec<PathBuf> {
    let inside = |name| package_entry(package, name).is_some();
    if hostfs::is_dir(package) || inside(PACKAGE_CONF) || inside("dosbox.conf") {
        return Vec::new();
    }
    let folder = package.parent().filter(|_| package_dosbox_conf(package).is_some());
    let entries = folder.and_then(|folder| hostfs::read_dir(folder).ok());
    let entries = entries.into_iter().flatten().filter(|e| !e.is_dir);
    let images = entries.map(|e| e.path);
    images.filter(|path| crate::mount::is_image_name(path)).collect()
}

/// The folder that the paths of the DOSBox configuration imported from
/// `source`, a folder or a file, may be in: its own, or in a collection
/// that follows the eXo layout, whose configurations are apart from the
/// games, the collection's. DOSBox runs in the folder over the collections
/// there, `eXo`, which has what they share, such as the MT-32's ROMs.
fn import_root(source: &Path) -> PathBuf {
    let own = if hostfs::is_dir(source) { source } else { source.parent().unwrap_or(source) };
    let name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().into_owned());
    let shared = |dir: &&Path| name(dir).is_some_and(|n| n.eq_ignore_ascii_case("eXo"));
    own.ancestors()
        .filter(|dir| name(dir).is_some_and(|n| n.starts_with('!')))
        .filter_map(Path::parent)
        .find(|dir| name(dir).is_some_and(|n| crate::make_config::is_exo_collection(&n)))
        .map(|collection| collection.parent().filter(shared).unwrap_or(collection))
        .unwrap_or(own)
        .to_path_buf()
}

/// Whether the command `line` is `word` (in any case) with its arguments.
fn starts_with_word(line: &str, word: &str) -> bool {
    let line = line.trim_start();
    line.get(..word.len()).is_some_and(|w| w.eq_ignore_ascii_case(word))
        && line[word.len()..].chars().next().is_none_or(|c| c.is_whitespace())
}

/// What a prepared game needs done on the emulated machine once its
/// drives are mounted, before its commands run: its `[install]` steps
/// that haven't run (`Prepared::install`, install.rs), then its .reg file
/// put into the registry (`Prepared::registry`). The steps that ran are
/// logged; what went wrong comes back.
pub fn start(
    cpu: &mut Cpu,
    install: &[crate::install::Step],
    registry: Option<&str>,
) -> Vec<String> {
    // The keys that its profile presses are the game's.
    cpu.guest_ran = true;
    let mut outcome = crate::install::run(&mut cpu.bus.disk, install);
    for line in &outcome.installed {
        cpu.bus.log_string(&format!("[CONFIG] {}", line));
    }
    if let Some(text) = registry
        && let Err(e) = crate::win32::import_registry(cpu, text)
    {
        outcome.warnings.push(e);
    }
    outcome.warnings
}

/// The folder of the games' saves, `saves` beside the games folder
/// `games`: a folder for each game, with one for each drive in it.
pub fn saves_dir(games: &Path) -> PathBuf {
    games.parent().unwrap_or(games).join("saves")
}

/// The folder for its changes in the game's saves (`saves`/`id`) for each
/// of the profile's own drives that is an archive or in one, and with `overlay=`
/// each that is a host directory or disk image, unless it has one or is
/// read-only. The saves are held while the game plays (`SavesLock`): an
/// error if another rust-dos plays it.
/// Gives the game's folder there, if a drive keeps its changes in it.
pub fn overlay_drives(
    prepared: &mut Prepared,
    id: &str,
    saves: &Path,
) -> Result<Option<PathBuf>, String> {
    if !set_saves_overlays(prepared, id, saves) {
        return Ok(None);
    }
    let folder = saves.join(id);
    prepared.saves_lock = lock_saves(&folder)?;
    Ok(Some(folder))
}

/// What `overlay_drives` does to the drives, without holding the saves
/// folder or making anything: each drive whose changes go to the game's
/// saves gets its folder there as its overlay. Whether any did.
pub fn set_saves_overlays(prepared: &mut Prepared, id: &str, saves: &Path) -> bool {
    let saves = saves.join(id);
    let mut overlaid = false;
    for spec in &mut prepared.drives {
        let opts = &mut spec.opts;
        // An archive, or a folder or image in one (`game.dosz/automount/c.vhd`).
        let archive = (crate::archive::is_archive_name(&spec.path) && hostfs::is_file(&spec.path))
            || (!hostfs::exists(&spec.path) && crate::archive::split(&spec.path).is_some());
        let folder = prepared.overlay && hostfs::is_dir(&spec.path);
        // A disk image's changes go to a delta file there (`diskdelta`).
        let image = prepared.overlay && !archive && hostfs::is_file(&spec.path);
        if opts.overlay.is_some() || opts.read_only || opts.kind == crate::disk::DriveKind::CdRom || !(archive || folder || image) {
            continue;
        }
        opts.overlay = Some(saves.join(crate::disk::drive_key(spec.drive)));
        overlaid = true;
    }
    overlaid
}

/// Take the game `id` back to how it was installed: its folder in the
/// saves folder `saves` goes.
pub fn reset(saves: &Path, id: &str) -> Result<(), String> {
    let saves = saves.join(id);
    match hostfs::remove_dir_all(&saves) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {}", saves.display(), e)),
        _ => Ok(()),
    }
}

/// The profile `text` with `achievements=value` in its `[game]` section,
/// in place of one there was.
pub fn set_achievements(text: &str, value: &str) -> String {
    set_game_key(text, "achievements", value, false)
}

/// The profile `text` with another `manual=value` line in its `[game]`
/// section.
pub fn add_manual(text: &str, value: &str) -> String {
    set_game_key(text, "manual", value, true)
}

/// The profile `text` with `key=value` in its `[game]` section in place
/// of one there was, or with no `key` there if `value` is None or empty.
pub fn set_game_value(text: &str, key: &str, value: Option<&str>) -> String {
    if let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) {
        return set_game_key(text, key, value, false);
    }
    let mut in_game = false;
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_game = trimmed.eq_ignore_ascii_case("[game]");
        } else if in_game
            && trimmed
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
        {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The profile `text` with `key=value` in its `[game]` section: in place
/// of one there was, or (`add`) after the others.
fn set_game_key(text: &str, key: &str, value: &str, add: bool) -> String {
    let line = format!("{}={}", key, config::on_its_line(value));
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = |l: &str| l.trim().starts_with('[');
    let Some(start) = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[game]")) else {
        return format!("[game]\n{}\n\n{}", line, text);
    };
    let end = lines[start + 1..].iter().position(|l| header(l)).map_or(lines.len(), |p| start + 1 + p);
    let key_of = |l: &str| l.split_once('=').map(|(k, _)| k.trim().to_ascii_lowercase());
    match (start + 1..end).find(|&i| key_of(&lines[i]).as_deref() == Some(key)) {
        Some(i) if !add => lines[i] = line,
        _ => {
            // After the section's last setting.
            let at = (start + 1..end).rev().find(|&i| key_of(&lines[i]).is_some()).map_or(start + 1, |i| i + 1);
            lines.insert(at, line);
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Make `path` one of the manuals of the game `id`, whose profile is in
/// the games folder `dir`: a `manual=` line in it, relative to the folder
/// where it is in it.
pub fn add_manual_file(dir: &Path, id: &str, path: &Path, home: Option<&Path>) -> Result<(), String> {
    let file = dir.join(format!("{}.conf", id));
    let text = hostfs::read_to_string(&file).map_err(|e| format!("{}: {}", file.display(), e))?;
    let value = match path.strip_prefix(dir) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => crate::mount::contract_home(path, home),
    };
    let text = config::output_text(dir, add_manual(&text, &value));
    hostfs::write(&file, text).map_err(|e| format!("{}: {}", file.display(), e))
}

/// The drive C: of the game `id`, whose profile `text` is in the games
/// folder `dir`, as `prepare` and `overlay_drives` have it, without
/// starting the game. A drive that the start would ask about isn't
/// looked at.
pub fn drive_c(id: &str, text: &str, dir: &Path, home: Option<&Path>) -> Option<MountSpec> {
    let config = config::parse(&looked_at(text, dir, home).0, dir, home);
    let mut c = config.drive(crate::disk::DRIVE_C)?.clone();
    if config.game_overlay && c.opts.overlay.is_none() {
        c.opts.overlay = Some(saves_dir(dir).join(id).join("C"));
    }
    Some(c)
}

/// The folder of the game `id`'s extras, beside its profile in the games
/// folder `dir`: the documents and pictures in it are its manuals.
pub fn extras_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.extras", id))
}

/// The manuals and extras of the game `id`, whose profile `text` is in
/// the games folder `dir`: its `manual=` lines, then the files of its
/// extras folder, by name, then those in the `EXTRAS` folders of its
/// drives' packages (`package_extras`).
pub fn manuals(dir: &Path, id: &str, text: &str, home: Option<&Path>) -> Vec<crate::manuals::Manual> {
    use crate::manuals::{Manual, is_manual_name, title_of};
    let config = config::parse(&looked_at(text, dir, home).0, dir, home);
    let mut manuals: Vec<Manual> = config.game_manuals.iter().map(|v| Manual::parse(v, dir, home)).collect();
    let mut extras: Vec<PathBuf> = hostfs::read_dir(extras_dir(dir, id))
        .into_iter()
        .flatten()
        .filter(|e| !e.is_dir && is_manual_name(&e.path))
        .map(|e| e.path)
        .collect();
    extras.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    for path in extras {
        if !manuals.iter().any(|m| m.path == path) {
            manuals.push(Manual { title: title_of(&path), path });
        }
    }
    // The EXTRAS folders of its drives: of the folders and archives, and
    // of the archives the drives are in.
    for spec in &config.drives {
        let root = crate::archive::split(&spec.path).map_or_else(|| spec.path.clone(), |(archive, _)| archive);
        for manual in package_extras(&root) {
            if !manuals.iter().any(|m| m.path == manual.path) {
                manuals.push(manual);
            }
        }
    }
    manuals
}

/// The hash RetroAchievements knows a game by, from its profile's
/// `achievements=`: the hash itself, or the archive's, found from `dir`
/// (the games folder).
pub fn achievements_hash(value: &str, dir: &Path, home: Option<&Path>) -> Result<String, String> {
    let value = value.trim();
    if crate::achievements::hash::is_hash(value) {
        return Ok(value.to_ascii_lowercase());
    }
    crate::achievements::hash::hash_archive(&crate::mount::expand_host_path(value, dir, home))
}

/// The profiles in the directory `dir`: each one's entry and text, by
/// name. A profile with a setting under an old name gets the current one
/// in its file first (`config::rename_in_file`).
pub fn list(dir: &Path) -> Vec<(GameEntry, String)> {
    let Ok(read) = hostfs::read_dir(dir) else { return Vec::new() };
    let mut games: Vec<(GameEntry, String)> = read
        .into_iter()
        .filter_map(|e| {
            let path = e.path;
            let is_conf = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("conf"));
            let id = path.file_stem()?.to_str()?.to_string();
            if !is_conf {
                return None;
            }
            config::rename_in_file(&path);
            let text = hostfs::read_to_string(&path).ok()?;
            Some((entry(&id, &text), text))
        })
        .collect();
    games.sort_by_key(|(e, _)| e.name.to_lowercase());
    games
}

/// The game `query` names: its id, or its name, in any case.
pub fn find<'a>(games: &'a [GameEntry], query: &str) -> Option<&'a GameEntry> {
    let query = query.trim();
    games
        .iter()
        .find(|g| g.id.eq_ignore_ascii_case(query))
        .or_else(|| games.iter().find(|g| g.name.eq_ignore_ascii_case(query)))
}

/// The DOS directory the prompt is in, where a new game likely is.
pub fn prompt_directory(cpu: &Cpu) -> String {
    let drive = cpu.bus.disk.get_current_drive();
    let dir = cpu.bus.disk.mounted_drives().into_iter().find(|d| d.drive == drive).map(|d| d.current_dir).unwrap_or_default();
    format!("{}:\\{}", crate::disk::drive_letter(drive), dir.trim_start_matches('\\'))
}

/// A game set up for DOSBox, made into a profile in the games folder `dir`:
/// a GOG install or a folder with DOSBox configuration files (`source` a
/// directory), or such a file; or a game's package (`add_package`). Returns the profile's id and the game's name
/// and what of the configuration didn't come across.
pub fn import(dir: &Path, source: &Path, home: Option<&Path>) -> Result<(String, String, Vec<String>), String> {
    // Unless it is the player's own, what it names on other computers isn't
    // looked for. It can still be allowed afterwards.
    let own = crate::outside_drives::is_players_dosbox(source);
    let _off = (!own).then(|| hostfs::keep_off_shares(&[dir, source]));
    // A .dosc: the game it goes with.
    if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("dosc")) {
        let package = crate::archive::dosz_of(source)
            .ok_or_else(|| format!("{}: the game it goes with isn't beside it", source.display()))?;
        return add_package(dir, &package);
    }
    // A game's package: its profile, as dropping it makes it.
    if is_package(source) || (crate::archive::is_archive_name(source) && hostfs::is_file(source)) {
        return add_package(dir, source);
    }
    // The profile's paths are absolute: it lives in another folder. They
    // are without Windows' `\\?\`, as the profile writes them.
    let source =
        hostfs::canonicalize_plain(source).map_err(|e| format!("{}: {}", source.display(), e))?;
    let source = source.as_path();
    // A profile of rust-dos's own, which the libretro core runs as it is
    // (`content::plan`): the same profile, its paths taken from its folder,
    // rather than what a DOSBox configuration's import keeps of it (no
    // `windows=`, no `[drives]`).
    if !hostfs::is_dir(source) {
        let text = read_package_file(source)?;
        if is_profile_text(&text) {
            let stem = source.file_stem().map_or("Game".to_string(), |n| n.to_string_lossy().into_owned());
            let from = source.parent().unwrap_or(Path::new("."));
            let named = config::parse(&text, from, home).game_name;
            let name = named.clone().unwrap_or(stem);
            let taken: Vec<String> = list(dir).into_iter().map(|(e, _)| e.id).collect();
            let id = slug(&name, &taken);
            let path = dir.join(format!("{}.conf", id));
            let mut warnings = Vec::new();
            let moved = profile_moved(&text, from, dir, home);
            let moved = confined_profile(&moved, dir, from, &[], home, &mut warnings);
            let moved = known_good_noted(moved, dir, source);
            let mut text = set_game_value(&moved, "uuid", None);
            // The Games page lists a profile by its `name=`, and by its id
            // without one: the name the import reports, from the file's.
            if named.is_none() {
                text = set_game_value(&text, "name", Some(&name));
            }
            // Its registry entries, the `.reg` file beside it
            // (`config::registry_beside`), go beside the copy, where a
            // launch reads them (`prepare`).
            let beside = config::registry_path(source);
            let registry = match hostfs::read(&beside) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("{}: {}", beside.display(), e)),
            };
            hostfs::create_dir_all(dir).map_err(|e| format!("cannot write {}: {}", dir.display(), e))?;
            if let Some(bytes) = registry {
                let reg = dir.join(format!("{}.reg", id));
                hostfs::write(&reg, bytes).map_err(|e| format!("cannot write {}: {}", reg.display(), e))?;
            }
            allow_kept(dir, used_by(&text, dir, home));
            hostfs::write(&path, config::output_text(dir, with_uuid(&text)))
                .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
            warnings.extend(bring_metadata(&path, source).err());
            return Ok((id, name, warnings));
        }
    }
    let mut imported = if hostfs::is_dir(source) {
        crate::import::gog::import(source, home)?
    } else {
        crate::import::gog::import_conf(source, home)?
    };
    let taken: Vec<String> = list(dir).into_iter().map(|(e, _)| e.id).collect();
    let id = slug(&imported.name, &taken);
    let path = dir.join(format!("{}.conf", id));
    let text = imported.profile_text(home);
    // DOSBox's own configuration of this user names the player's folders.
    let text = match crate::outside_drives::is_players_dosbox(source) {
        true => text,
        false => {
            let root = import_root(source);
            confined_profile(&text, dir, &root, &[], home, &mut imported.warnings)
        }
    };
    let text = known_good_noted(text, dir, source);
    allow_kept(dir, used_by(&text, dir, home));
    let text = config::output_text(dir, with_uuid(&text));
    hostfs::create_dir_all(dir)
        .and_then(|()| hostfs::write(&path, text))
        .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    imported.warnings.extend(bring_metadata(&path, source).err());
    Ok((id, imported.name, imported.warnings))
}

/// Put the metadata (metadata.rs) of the imported `source` beside its
/// profile `conf`.
fn bring_metadata(conf: &Path, source: &Path) -> Result<(), String> {
    metadata::bring(conf, metadata_of(source)?.as_deref())
}

/// The metadata of the imported `source`: a package's or a folder's
/// `rust-dos.meta` at its root, or the file beside a configuration file,
/// with its name.
fn metadata_of(source: &Path) -> Result<Option<String>, String> {
    let packed = hostfs::is_dir(source) || crate::archive::is_archive_name(source);
    let file = if packed {
        package_entry(source, metadata::PACKAGE_METADATA).map(|name| source.join(name))
    } else {
        Some(metadata::path_of(source)).filter(|file| hostfs::is_file(file))
    };
    file.map(|file| read_package_file(&file)).transpose()
}

/// The profile `text`, just made from `source` for the games folder `dir`,
/// with a note of its settings where the metadata there calls them known
/// good, so that the almanac isn't asked while it has them: the copy of the
/// metadata beside the profile doesn't check them (`known_good::check`).
fn known_good_noted(text: String, dir: &Path, source: &Path) -> String {
    let meta = metadata_of(source).ok().flatten();
    if meta.is_some_and(|meta| metadata::parse(&meta).0.known_good) {
        return crate::almanac_note::unchanged(&text, dir);
    }
    text
}

/// The profile `text`, whose relative paths are from the folder `from`,
/// moved to the folder `to`: its settings, drives, manuals and
/// `achievements=` archive, their relative paths made absolute, so they
/// name the same files from there. The rest of the text (`[game]`'s other
/// keys, `[gamepad]`, `[autoexec]`, comments) stays as it is.
fn profile_moved(text: &str, from: &Path, to: &Path, home: Option<&Path>) -> String {
    let text = &config::with_whole_paths(text, from);
    let there = config::parse(text, from, home);
    let here = config::parse(text, to, home);
    let drives: Vec<DriveChange> = there.drives.iter().map(|d| (d.drive, Some(d.clone()))).collect();
    let text = config::update_text(
        text,
        &Settings::from_config(&here),
        &Settings::from_config(&there),
        &drives,
        home,
    );
    // `[game]`'s paths: the manuals, one a line with a title after `|`
    // if it has one (`manuals::Manual::parse`), and the archive
    // RetroAchievements hashes (`achievements_hash`), unless the value is
    // the hash itself. An absolute or `~` path, and an empty value, stay
    // as they are.
    let moved = |path: &str| {
        let there = crate::mount::expand_host_path(path.trim(), from, home);
        let relative = !path.trim().is_empty() && there != crate::mount::expand_host_path(path.trim(), to, home);
        relative.then(|| there.display().to_string())
    };
    let mut in_game = false;
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_game = trimmed.eq_ignore_ascii_case("[game]");
        }
        let key_value = trimmed.split_once('=').filter(|_| in_game);
        let key = key_value.map(|(k, _)| k.trim().to_ascii_lowercase());
        let new = match (key.as_deref(), key_value) {
            (Some("manual"), Some((_, value))) => {
                let (path, title) = value.split_once('|').map_or((value, None), |(p, t)| (p, Some(t)));
                moved(path).map(|path| match title {
                    Some(title) => format!("manual={}|{}", path, title.trim()),
                    None => format!("manual={}", path),
                })
            }
            (Some("achievements"), Some((_, value))) if !crate::achievements::hash::is_hash(value.trim()) => {
                moved(value).map(|path| format!("achievements={}", path))
            }
            (Some("launcher"), Some((_, value))) => {
                moved(value).map(|path| format!("launcher={path}"))
            }
            _ => None,
        };
        out.push_str(new.as_deref().unwrap_or(line));
        out.push('\n');
    }
    out
}

/// The name of a package's own configuration, at its root.
pub const PACKAGE_CONF: &str = "rust-dos.conf";

/// The folder of a package's manuals and extras, at its root.
pub const PACKAGE_EXTRAS: &str = "EXTRAS";

/// The name of the file or folder at the root of the package `package` (a
/// folder, or a zip or 7z archive) that is `name` in any case.
fn package_entry(package: &Path, name: &str) -> Option<String> {
    let names: Vec<String> = if hostfs::is_dir(package) {
        hostfs::read_dir(package).ok()?.into_iter().map(|e| e.name.to_string_lossy().into_owned()).collect()
    } else {
        let _opening = crate::beside::Opening::as_around();
        let mut names: Vec<String> = crate::archive::open(package).ok()?.files();
        // A folder of it, by the files in it.
        for file in names.clone() {
            if let Some((top, _)) = file.split_once('/') {
                names.push(top.to_string());
            }
        }
        names.into_iter().filter(|n| !n.contains('/')).collect()
    };
    names.into_iter().find(|n| n.eq_ignore_ascii_case(name))
}

/// A configuration file of the package `package` (a folder, or a path
/// into an archive), in UTF-8 or code page 437 (`dosstr::decode_cp437`).
fn read_package_file(path: &Path) -> Result<String, String> {
    let data = match hostfs::read(path) {
        Ok(data) => data,
        Err(e) => crate::archive::read_member(path).unwrap_or_else(|| Err(format!("{}: {}", path.display(), e)))?,
    };
    Ok(crate::dosstr::decode_cp437(&data))
}

/// The DOSBox configuration that goes with the package `package`, which
/// has no `rust-dos.conf`: its `dosbox.conf` at its root, or a file named
/// as it is beside it (`GAME.conf` for `GAME.zip`), as .dosz packages load
/// them.
fn package_dosbox_conf(package: &Path) -> Option<String> {
    if let Some(name) = package_entry(package, "dosbox.conf") {
        return read_package_file(&package.join(name)).ok();
    }
    let stem = package.file_stem()?.to_string_lossy().to_ascii_lowercase();
    let dir = package.parent()?;
    let beside = hostfs::read_dir(dir).ok()?.into_iter().find(|e| {
        let name = e.name.to_string_lossy().to_ascii_lowercase();
        !e.is_dir && name.strip_suffix(".conf") == Some(stem.as_str())
    })?;
    // Not a profile of rust-dos's that happens to be there, which has a
    // [game] and [drives]. Those beside .dosz packages often have only an
    // [autoexec], which runs on the package as C:, and may have rust-dos's
    // own settings (`[rust-dos]`, `[emulator]`) over DOSBox's.
    let text = read_package_file(&beside.path).ok()?;
    (!is_profile_text(&text)).then_some(text)
}

/// Whether `text` is a game profile of rust-dos's: a `[game]` or `[drives]`
/// section, which DOSBox's configurations don't have, and none of DOSBox's
/// own sections (`import::dosbox::is_dosbox_conf`).
pub fn is_profile_text(text: &str) -> bool {
    let profile = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix('[')?.strip_suffix(']'))
        .any(|name| {
            name.trim().eq_ignore_ascii_case("game") || name.trim().eq_ignore_ascii_case("drives")
        });
    profile && !crate::import::dosbox::is_dosbox_conf(text)
}

/// The manuals and extras in the package `root` (a folder, or a zip or
/// 7z archive): the documents and pictures in its `EXTRAS` folder, in
/// any case, by name.
pub fn package_extras(root: &Path) -> Vec<crate::manuals::Manual> {
    use crate::manuals::{Manual, is_manual_name, title_of};
    let Some(extras) = package_entry(root, PACKAGE_EXTRAS) else { return Vec::new() };
    let mut files: Vec<PathBuf> = if hostfs::is_dir(root) {
        hostfs::read_dir(root.join(&extras)).into_iter().flatten().filter(|e| !e.is_dir).map(|e| e.path).collect()
    } else {
        let prefix = format!("{}/", extras);
        let _opening = crate::beside::Opening::as_around();
        crate::archive::open(root)
            .map(|a| a.files())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.starts_with(&prefix) && !f[prefix.len()..].contains('/'))
            .map(|f| root.join(f))
            .collect()
    };
    files.retain(|p| is_manual_name(p));
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    files.into_iter().map(|path| Manual { title: title_of(&path), path }).collect()
}

/// Whether the configuration `text` has the section `[name]`, even an
/// empty one.
fn has_section(text: &str, name: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.lines().map(str::trim).any(|line| {
        line.strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .is_some_and(|section| section.trim().eq_ignore_ascii_case(name))
    })
}

/// Whether the commands `lines` mount drives themselves (`MOUNT`,
/// `IMGMOUNT`, `REMOUNT`), on letters a picked image mustn't take.
fn mounts_itself<'a>(lines: impl IntoIterator<Item = &'a String>) -> bool {
    lines.into_iter().any(|line| {
        let word = line.trim().trim_start_matches('@').split_whitespace().next().unwrap_or("");
        ["MOUNT", "IMGMOUNT", "REMOUNT"].iter().any(|c| word.eq_ignore_ascii_case(c))
    })
}

/// Whether a package's own configuration (the text `own`, read as `conf`)
/// and its automount folder (`scan`) leave its one loose disc image to be
/// picked: neither names a drive, not even with an empty [drives], and no
/// command mounts one.
fn leaves_image_to_pick(own: &str, conf: &config::Config, scan: &crate::automount::Scan) -> bool {
    let launch = conf.launch.as_ref().or(conf.installs.as_ref());
    let launch = launch.map(|l| l.commands()).unwrap_or_default();
    let own_mounts = mounts_itself(conf.autoexec.iter().chain(&launch));
    !own_mounts && !has_section(own, "drives") && scan.mounts.is_empty()
}

/// The files of the package at `package` that the pick of its loose disc
/// image looks at (`disk::loose_image`): `files`, an archive's, or the
/// folder's and below, but none in its automount folder, whose images
/// are systems for `os=`. None for an archive that is its image already on
/// its drive: with no programs, and not as C: (`as_c`), where a CD's image
/// is one of the archive's files. Of a hard disk's images only a `.vhd`
/// counts there, as the pick takes no other.
fn loose_candidates(
    package: &Path,
    is_archive: bool,
    as_c: bool,
    files: &[String],
) -> Vec<String> {
    let is_vhd = || {
        let image = crate::disk::image_of(files);
        image.is_some_and(|i| crate::disk::loose_image_kind(&i) == crate::disk::DriveKind::HardDisk)
    };
    if is_archive && !crate::disk::has_programs(files) && (!as_c || is_vhd()) {
        return Vec::new();
    }
    let all = if is_archive { files.to_vec() } else { folder_files(package) };
    let automount = |p: &str| {
        p.split_once('/').is_some_and(|(top, _)| top.eq_ignore_ascii_case(crate::automount::FOLDER))
    };
    all.into_iter().filter(|p| !automount(p)).collect()
}

/// The files in the folder `folder` and below it, as `/`-separated paths
/// from it.
fn folder_files(folder: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = folders.pop() {
        for entry in hostfs::read_dir(&dir).unwrap_or_default() {
            let path = format!("{}{}", prefix, entry.name.to_string_lossy());
            match entry.is_dir {
                true => folders.push((entry.path.clone(), format!("{}/", path))),
                false => files.push(path),
            }
        }
    }
    files
}

/// `text` without the sections `names` (in lower case).
pub(crate) fn without_sections(text: &str, names: &[&str]) -> String {
    let mut out = String::new();
    let mut skip = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            skip = names.contains(&trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase().as_str());
        }
        if !skip {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The value of `key` in `[game]`, if `text` has it.
fn game_value(text: &str, key: &str) -> Option<String> {
    let mut in_game = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_game = line.eq_ignore_ascii_case("[game]");
        } else if in_game
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// A game's package as a profile in the games folder `dir`: a zip or 7z
/// archive, or a folder, with the game's files and maybe its own
/// `rust-dos.conf` and `EXTRAS` folder at its root (GAME-PACKAGES.md). The
/// package is C:, its changes kept apart (`overlay=true`). Its
/// configuration's settings, drives, manuals and commands go in the
/// profile, its paths taken from the package's root; without commands, the
/// one program there is to start the game (`archive::start_program`)
/// starts, or the prompt is left on C:. Without a `rust-dos.conf`, a
/// DOSBox configuration of the package's (`package_dosbox_conf`) is
/// imported into the profile instead. A profile made for it before is
/// the one. Returns the profile's id and name, and what of a DOSBox
/// configuration didn't come across.
pub fn add_package(dir: &Path, package: &Path) -> Result<(String, String, Vec<String>), String> {
    add_package_in(dir, package, None)
}

/// `add_package`, the game running in the operating system `os` (as
/// `[rust-dos] os=` has it) when its package doesn't name one.
pub fn add_package_in(dir: &Path, package: &Path, os: Option<&str>) -> Result<(String, String, Vec<String>), String> {
    let _off = hostfs::keep_off_shares(&[dir, package]);
    // Without Windows' `\\?\`, as the profile has it, or it isn't found again.
    let package =
        hostfs::canonicalize_plain(package).map_err(|e| format!("{}: {}", package.display(), e))?;
    let profiles = list(dir);
    let is_archive = !hostfs::is_dir(&package);
    let source = package_source(&package, is_archive, os);
    let made_before = profiles.iter().find(|(_, text)| {
        // On C:, or where its configuration's REMOUNT moved it.
        config::parse(text, dir, None).drives.iter().any(|d| d.path.starts_with(&package))
    });
    // Made again when what it was made from has changed: a configuration
    // edited, or a .dosc put beside it, since.
    let remade = match made_before {
        Some((entry, text)) if config::parse(text, dir, None).game_source.as_deref() == Some(source.as_str()) => {
            // Its metadata can change without its configuration.
            let conf = dir.join(format!("{}.conf", entry.id));
            let warnings = bring_metadata(&conf, &package).err().into_iter().collect();
            return Ok((entry.id.clone(), entry.name.clone(), warnings));
        }
        Some((entry, text)) => Some((entry.id.clone(), config::parse(text, dir, None))),
        None => None,
    };
    let (text, name, mut warnings) = package_profile(&package, &source, None, os)?;
    let beside = images_beside(&package);
    let text = confined_profile(&text, dir, &package, &beside, None, &mut warnings);
    let mut text = known_good_noted(text, dir, &package);
    // Made again, it is the same profile to the almanac, and keeps what
    // the player said of the game where the package says nothing.
    if let Some((_, before)) = &remade {
        let now = config::parse(&text, dir, None);
        let year = before
            .game_year
            .filter(|_| now.game_year.is_none())
            .map(|y| y.to_string());
        let kept = [
            ("year", year),
            (
                "publisher",
                before
                    .game_publisher
                    .clone()
                    .filter(|_| now.game_publisher.is_none()),
            ),
            (
                "notes",
                before
                    .game_notes
                    .clone()
                    .filter(|_| now.game_notes.is_none()),
            ),
            ("uuid", before.game_uuid.clone()),
        ];
        for (key, value) in kept {
            if let Some(value) = value {
                text = set_game_key(&text, key, &value, false);
            }
        }
        // So does the program that the player picked after the install,
        // where the package's [launch] still has none.
        if let (Some(launch), Some(waits)) = (&before.launch, &now.installs)
            && launch.installer == waits.installer
            && let crate::make_config::LaunchFit::Added(picked) =
                crate::make_config::finish_install(&text, launch)
        {
            text = picked;
        }
    }
    // So does "Never for this game".
    if let Some((_, before)) = made_before
        && crate::almanac_note::Note::of_profile(before).never
    {
        let mut note = crate::almanac_note::Note::of_profile(&text);
        note.never = true;
        text = note.into_profile(&text);
    }
    let kept = config::parse(&text, dir, None);
    let boots = boots_of(&kept);
    allow_kept(dir, kept.drives.into_iter().chain(boots).collect());
    let text = config::output_text(dir, with_uuid(&text));
    let remade = remade.map(|(id, _)| id);
    // Its profile made before, or neither a profile nor a folder there
    // already.
    let id = remade.unwrap_or_else(|| {
        let taken: Vec<String> = profiles
            .into_iter()
            .map(|(e, _)| e.id)
            .chain(hostfs::read_dir(dir).into_iter().flatten().map(|e| e.name.to_string_lossy().to_lowercase()))
            .collect();
        slug(&name, &taken)
    });
    let path = dir.join(format!("{}.conf", id));
    hostfs::create_dir_all(dir)
        .and_then(|()| hostfs::write(&path, text))
        .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    warnings.extend(bring_metadata(&path, &package).err());
    Ok((id, name, warnings))
}

/// The profile of the package at `package` (its path as the profiles
/// have it), made from `source` (`package_source`), with its .dosc's
/// launch configuration `variant` over it, or the default, in the
/// operating system `os` if it names none: its text, the game's name, and
/// what of its configuration didn't come across. The drives of its
/// `automount` folder are the profile's too (`import::dosbox::arrange`).
fn package_profile(package: &Path, source: &str, variant: Option<&str>, os: Option<&str>) -> Result<(String, String, Vec<String>), String> {
    let package = package.to_path_buf();
    let is_archive = !hostfs::is_dir(&package);
    let variants = if is_archive { crate::archive::variants(&package) } else { Vec::new() };
    let files: Vec<String> = if is_archive {
        let _opening = crate::beside::Opening::as_around();
        crate::archive::open_variant(&package, variant)?.files()
    } else {
        hostfs::read_dir(&package)
            .map_err(|e| format!("{}: {}", package.display(), e))?
            .into_iter()
            .filter(|e| !e.is_dir)
            .map(|e| e.name.to_string_lossy().into_owned())
            .collect()
    };
    let own = match package_entry(&package, PACKAGE_CONF) {
        // `without_sections` would miss a header after a byte order mark.
        Some(name) => read_package_file(&package.join(name))?
            .trim_start_matches('\u{feff}')
            .to_string(),
        None => String::new(),
    };
    // Its paths are from the package's root.
    let mut conf = config::parse(&own, &package, None);
    let stem = package.file_stem().map_or("Game".to_string(), |n| n.to_string_lossy().into_owned());
    let name = conf.game_name.clone().unwrap_or(stem);
    let name = match variant {
        Some(v) => format!("{} ({})", name, crate::archive::Variants::shown(v)),
        None => name,
    };
    // Its paths are from the package, or from the folder beside it, where
    // a .conf of its name is.
    let bases: Vec<PathBuf> = std::iter::once(package.clone()).chain(package.parent().map(Path::to_path_buf)).collect();
    // A package made for DOSBox, or a .dosz: its DOS.YML (in it
    // or its .dosc), then its DOSBox configuration's settings, drives and
    // commands over those.
    let yml = if own.is_empty() && is_archive { crate::archive::dos_yml(&package, variant) } else { Vec::new() };
    let yml = (!yml.is_empty()).then(|| crate::import::dos_yml::import(&yml, &package, &name));
    let os = conf.game_os.clone().or_else(|| os.map(str::to_string));
    let dosbox_conf = if own.is_empty() { package_dosbox_conf(&package) } else { None }.map(|mut text| {
        if let Some(os) = os.as_ref().filter(|_| crate::import::dosbox::conf_os(&text).is_none()) {
            text.push_str(&format!("\n[rust-dos]\nos={}\n", os));
        }
        crate::import::dosbox::import_in(&[&text], &bases, &name, None, Some(&package))
    });
    // A DOSBox configuration's drives come with the automount folder's.
    let arranged = dosbox_conf.is_some();
    let dosbox = match (yml, dosbox_conf) {
        (Some(mut yml), Some(over)) => {
            yml.merge(over);
            Some(yml)
        }
        (yml, over) => over.or(yml),
    };
    if let Some(imported) = &dosbox {
        conf.drives = imported.drives.clone();
        // Only C: from a configuration that runs nothing itself.
        if imported.autoexec.iter().any(|l| !l.eq_ignore_ascii_case("C:")) {
            conf.autoexec = imported.autoexec.clone();
        }
    }
    let mut warnings = dosbox.as_ref().map(|d| d.warnings.clone()).unwrap_or_default();
    if !arranged {
        // The package on C:, and the automount folder's drives and the
        // system around it; the one program there is runs on the
        // package's drive.
        let mut setup = crate::import::Imported { drives: conf.drives.clone(), autoexec: conf.autoexec.clone(), ..Default::default() };
        if !setup.drives.iter().any(|d| d.drive == crate::disk::DRIVE_C || d.path == package) {
            setup.drives.insert(0, MountSpec { drive: crate::disk::DRIVE_C, path: package.clone(), opts: Default::default() });
        }
        let scan = crate::automount::scan(&package);
        crate::import::dosbox::arrange(&mut setup, Some(&package), &scan, os.as_deref());
        // A package whose configuration names no drives, not even with an
        // empty [drives], and whose automount folder has none: its one
        // loose disc image goes in a drive, as in the browser. A DOS.YML
        // that mounts drives names them.
        let yml_drives = dosbox.as_ref().is_some_and(|d| d.drives.iter().any(|s| s.drive != crate::disk::DRIVE_C));
        if !yml_drives && leaves_image_to_pick(&own, &conf, &scan) {
            let on_c = |d: &MountSpec| d.drive == crate::disk::DRIVE_C && d.path == package;
            let as_c = setup.drives.iter().any(on_c);
            let candidates = loose_candidates(&package, is_archive, as_c, &files);
            match crate::disk::loose_image(&candidates) {
                Ok(Some(image)) => {
                    let kind = crate::disk::loose_image_kind(&image);
                    let taken = |d: u8| setup.drives.iter().any(|s| s.drive == d);
                    let free = (crate::disk::DRIVE_D..crate::disk::DRIVE_Z).find(|&d| !taken(d));
                    if let Some(drive) = free {
                        let what = if kind == crate::disk::DriveKind::HardDisk { "hard disk" } else { "CD" };
                        warnings.push(format!(
                            "{} is in drive {}:, as the package's one {} image; an empty \
                             [drives] section in its rust-dos.conf keeps it a file",
                            image,
                            crate::disk::drive_letter(drive),
                            what
                        ));
                        let opts = crate::disk::MountOptions { kind, ..Default::default() };
                        setup.drives.push(MountSpec { drive, path: package.join(&image), opts });
                    }
                }
                Ok(None) => {}
                Err(several) => warnings.push(format!(
                    "the package has several disc images ({}) and no [drives] section or \
                     automount folder to name the ones to mount, so none is mounted",
                    several.join(", ")
                )),
            }
        }
        if conf.autoexec.is_empty() && !setup.autoexec.iter().any(|l| l.starts_with("BOOT")) {
            let lettered = |d: &&MountSpec| d.drive < crate::disk::LASTDRIVE;
            setup.autoexec = match setup.drives.iter().filter(lettered).find(|d| d.path == package) {
                Some(d) => std::iter::once(format!("{}:", crate::disk::drive_letter(d.drive))).chain(crate::archive::start_program(&files)).collect(),
                None if setup.drives.iter().filter(lettered).any(|d| d.drive == crate::disk::DRIVE_C) => vec!["C:".to_string()],
                None => Vec::new(),
            };
        }
        conf.drives = setup.drives;
        conf.autoexec = setup.autoexec;
        warnings.extend(setup.warnings);
    }
    let mut text = format!("[game]\nname={}\nsource={}\n", name, source);
    // What the package says of the game, for the almanac; never its uuid,
    // which each profile has of its own.
    for key in ["year", "publisher", "notes"] {
        if let Some(value) = game_value(&own, key).filter(|v| !v.is_empty()) {
            text.push_str(&format!("{}={}\n", key, value));
        }
    }
    text.push_str(&format!("overlay={}\n", game_value(&own, "overlay").unwrap_or_else(|| "true".to_string())));
    // RetroAchievements knows the game by its archive's hash.
    match game_value(&own, "achievements") {
        Some(value) => text.push_str(&format!("achievements={}\n", value)),
        None if is_archive => {
            if let Ok(hash) = crate::achievements::hash::hash_archive(&package) {
                text.push_str(&format!("achievements={}\n", hash));
            }
        }
        None => {}
    }
    if !variants.is_empty() && variant.is_none() {
        text.push_str("variants=true\n");
    }
    if let Some(os) = &os {
        text.push_str(&format!("os={}\n", os));
    }
    if let Some(windows) = &conf.game_windows {
        text.push_str(&format!("windows={}\n", windows));
    }
    if let Some(input) = dosbox.as_ref().and_then(|d| d.input.as_ref()).or(conf.game_input.as_ref()) {
        text.push_str(&format!("input={}\n", input));
    }
    for value in &conf.game_manuals {
        // Its folder's name stays: that folder can move.
        if crate::frontend_dirs::named(value) {
            text.push_str(&format!("manual={value}\n"));
            continue;
        }
        let manual = crate::manuals::Manual::parse(value, &package, None);
        text.push_str(&format!("manual={}|{}\n", manual.path.display(), manual.title));
    }
    let settings = match &dosbox {
        Some(imported) => imported.settings_text(),
        // A [launch] that reads is written after the commands, below. One
        // with a mistake is copied, so that the profile reports it.
        None if conf.launch.is_some() || conf.installs.is_some() => {
            without_sections(&own, &["game", "gamepad", "touch", "drives", "autoexec", "launch"])
        }
        None => without_sections(&own, &["game", "gamepad", "touch", "drives", "autoexec"]),
    };
    let settings = config::keep_package_almanac(&settings);
    // A path among them is from the package's root too.
    let settings = match package.parent().filter(|_| dosbox.is_none()) {
        Some(beside) => profile_moved(&settings, &package, beside, None),
        None => settings,
    };
    if !settings.trim().is_empty() {
        text.push('\n');
        text.push_str(settings.trim_end());
        text.push('\n');
    }
    let mut drives = conf.drives.clone();
    // The package's drive with the launch configuration's files over it.
    for spec in drives.iter_mut().filter(|d| d.path == package) {
        spec.opts.variant = variant.map(str::to_string);
    }
    let pad = dosbox.as_ref().map(|d| d.pad.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| conf.game_pad.clone());
    if !pad.is_empty() {
        text.push_str("\n[gamepad]\n");
        for (key, value) in &pad {
            text.push_str(&format!("{}={}\n", key, value));
        }
    }
    if !conf.game_touch.is_empty() {
        text.push_str("\n[touch]\n");
        for (key, value) in conf.game_touch.lines() {
            text.push_str(&format!("{key}={value}\n"));
        }
    }
    text.push_str("\n[drives]\n");
    for spec in &drives {
        text.push_str(&format!("{}={}\n", crate::disk::drive_key(spec.drive), crate::mount::mount_spec_value(spec, None)));
    }
    text.push_str("\n[autoexec]\n");
    let autoexec = if conf.autoexec.is_empty() {
        // The program runs on the package's C:, not on the automount
        // folder's.
        let on_c = drives.iter().any(|d| d.drive == crate::disk::DRIVE_C && d.path == package);
        let program = crate::archive::start_program(&files).filter(|_| on_c);
        std::iter::once("C:".to_string()).chain(program).collect()
    } else {
        conf.autoexec.clone()
    };
    // The package's [launch] made the last commands, unless the DOSBox
    // configuration's or a boot took their place. The profile keeps the
    // section, which makes them again, so they aren't written twice, and
    // the games list shows the game's program.
    let launch = conf
        .launch
        .as_ref()
        .or(conf.installs.as_ref())
        .filter(|launch| autoexec.ends_with(&launch.commands()));
    let own_lines = autoexec.len() - launch.map_or(0, |launch| launch.commands().len());
    for line in &autoexec[..own_lines] {
        text.push_str(line);
        text.push('\n');
    }
    if let Some(launch) = launch {
        text.push('\n');
        text.push_str(&launch.to_section());
    }
    Ok((text, name, warnings))
}

/// The ways a game can start, from its package's launch configurations.
#[derive(Clone, Debug)]
pub struct LaunchChoices {
    /// The game's name.
    pub name: String,
    pub variants: crate::archive::Variants,
    /// The launch configurations that are tools (`run_utility`), after
    /// which the choice is offered again.
    pub tools: Vec<String>,
}

/// The package of a game's profile (in the games folder `dir`) that has
/// launch configurations.
fn variant_package(own: &config::Config) -> Option<&Path> {
    own.drives
        .iter()
        .map(|d| d.path.as_path())
        .find(|p| crate::archive::is_archive_name(p) && hostfs::is_file(p) && !crate::archive::variants(p).is_empty())
}

/// The ways the game of the profile `text` can start, if its package has
/// launch configurations (`variants=`).
pub fn launch_choices(dir: &Path, text: &str) -> Option<LaunchChoices> {
    let own = config::parse(&looked_at(text, dir, None).0, dir, None);
    if !own.game_variants {
        return None;
    }
    let package = variant_package(&own)?;
    let dirs = crate::archive::variants(package);
    let tools = dirs
        .iter()
        .filter(|v| {
            let yml = crate::archive::dos_yml(package, Some(v));
            let utility = |text: &String| {
                text.lines().any(|l| {
                    let (k, v) = l.split_once(':').unwrap_or((l, ""));
                    k.trim().eq_ignore_ascii_case("run_utility") && v.trim().eq_ignore_ascii_case("true")
                })
            };
            yml.last().is_some_and(utility)
        })
        .cloned()
        .collect();
    let name = own.game_name.clone().unwrap_or_default();
    Some(LaunchChoices { name, variants: crate::archive::Variants::new(&dirs), tools })
}

/// The profile `text` of a package's game (made by `add_package`, in the
/// games folder `dir`) with its .dosc's launch configuration `variant`
/// over it, and what was left out of it: it can use the package and, with
/// the same options, the drives that the game's profile has. An error if
/// its package has no such thing.
pub fn variant_profile(
    dir: &Path,
    text: &str,
    variant: &str,
) -> Result<(String, Vec<String>), String> {
    let own = config::parse(&looked_at(text, dir, None).0, dir, None);
    let package = variant_package(&own).ok_or("the game's package has no launch configurations")?;
    let source = own.game_source.clone().unwrap_or_default();
    let made = package_profile(package, &source, Some(variant), own.game_os.as_deref())?.0;
    let beside = images_beside(package);
    let allowed: Vec<MountSpec> = own.drives.iter().cloned().chain(boots_of(&own)).collect();
    let confined = config::confine_but(&made, dir, package, &beside, &allowed, None);
    let note = |note| {
        format!("{note}; its line under [drives] in the game's profile lets {variant} use it")
    };
    // Made at each start: what the game wrote since its import counts for
    // nothing.
    let text = mark_checked(&confined.text, dir, None);
    let mut seen = own.game_parents.clone();
    seen.extend(images_of(&boots_of(&config::parse(&text, dir, None))));
    let text = set_parents(&text, &seen);
    Ok((
        text,
        confined.notes.into_iter().map(note).collect(),
    ))
}

/// How packages are imported: a profile made by an older import is made
/// again, with what the newer one reads (DOS.YML's keys, say).
const IMPORT_VERSION: u32 = 7;

/// What a package's profile is made from, fingerprinted: its own
/// rust-dos.conf, a DOSBox configuration in it or beside it, its DOS.YML
/// files (its .dosc's too), what its automount folder holds, and the
/// operating system `os` it is to run in if it names none. A profile with
/// another `source` is made again.
fn package_source(package: &Path, is_archive: bool, os: Option<&str>) -> String {
    SourceParts::of(package, is_archive).hash(IMPORT_VERSION, os)
}

/// What `package_source` hashes of a package: what goes before the
/// operating system and what goes after it.
#[derive(Clone, Default)]
struct SourceParts {
    before: Vec<u8>,
    after: Vec<u8>,
    /// The disc image that the profile mounts beside the package only when
    /// that is C:, in no system (`loose_candidates`). Empty where the
    /// profile is the same without it, so that it isn't made again for
    /// nothing, without what the player changed in it.
    as_c: Vec<u8>,
}

impl SourceParts {
    fn of(package: &Path, is_archive: bool) -> Self {
        let mut parts = Self::default();
        let own = package_entry(package, PACKAGE_CONF)
            .and_then(|name| read_package_file(&package.join(name)).ok());
        let dosbox = package_dosbox_conf(package);
        let listing = crate::automount::listing(package);
        for part in [own.as_deref(), dosbox.as_deref(), Some(listing.as_str())] {
            parts.before.extend(part.unwrap_or_default().as_bytes());
            parts.before.push(0);
        }
        // Its loose disc images, which the profile may mount, when it has
        // any: a profile made before one was added, renamed or taken away is
        // made again.
        let files = match is_archive {
            true => {
                let _opening = crate::beside::Opening::as_around();
                crate::archive::open_variant(package, None).map(|s| s.files())
            }
            false => Ok(Vec::new()),
        };
        let files = files.unwrap_or_default();
        let loose_image = |as_c| {
            let candidates = loose_candidates(package, is_archive, as_c, &files);
            crate::disk::loose_image(&candidates)
        };
        let loose = loose_image(false);
        if !matches!(loose, Ok(None)) {
            parts.after.extend(format!("{:?}", loose).as_bytes());
            parts.after.push(0);
        } else if is_archive && let Ok(Some(image)) = loose_image(true) {
            // As `package_profile` picks it: not for a package with a
            // DOSBox configuration or a DOS.YML that mounts drives, nor for
            // one in the system it names, where there is one of that name.
            let own = own
                .as_deref()
                .unwrap_or_default()
                .trim_start_matches('\u{feff}');
            let conf = config::parse(own, package, None);
            let by_dosbox = own.is_empty() && {
                let yml = crate::archive::dos_yml(package, None);
                let yml = crate::import::dos_yml::import(&yml, package, "");
                dosbox.is_some() || yml.drives.iter().any(|d| d.drive != crate::disk::DRIVE_C)
            };
            let scan = crate::automount::scan(package);
            let in_system = conf
                .game_os
                .as_deref()
                .is_some_and(|os| crate::import::dosbox::os_system(&scan, os).is_some());
            if !by_dosbox && !in_system && leaves_image_to_pick(own, &conf, &scan) {
                parts.as_c.extend(image.as_bytes());
                parts.as_c.push(0);
            }
        }
        if own.is_none() && is_archive {
            // A .dosc keeps the archive's root, DOS.YML or not.
            parts
                .after
                .push(crate::archive::dosc_of(package).is_some() as u8);
            // Its launch configurations, with theirs.
            let variants = crate::archive::variants(package);
            let named = variants.iter().map(|v| Some(v.as_str()));
            for variant in std::iter::once(None).chain(named) {
                parts.after.extend(variant.unwrap_or("").as_bytes());
                for yml in crate::archive::dos_yml(package, variant) {
                    parts.after.extend(yml.as_bytes());
                    parts.after.push(0);
                }
            }
        }
        parts
    }

    /// The fingerprint that the import `version` gives them.
    fn hash(&self, version: u32, os: Option<&str>) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(version.to_le_bytes());
        hasher.update(&self.before);
        hasher.update(os.unwrap_or_default().as_bytes());
        hasher.update([0]);
        hasher.update(&self.after);
        if os.is_none() {
            hasher.update(&self.as_c);
        }
        hasher.finalize()[..12]
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect()
    }
}

/// Whether `path` is a game's package with its own configuration: a
/// folder or an archive with a `rust-dos.conf` at its root.
pub fn is_package(path: &Path) -> bool {
    package_entry(path, PACKAGE_CONF).is_some()
}

/// Whether the package says how it runs: its rust-dos.conf, or a DOSBox
/// configuration in it or beside it.
pub fn package_has_conf(package: &Path) -> bool {
    is_package(package) || package_dosbox_conf(package).is_some()
}

/// A game that was launched and hasn't ended.
#[derive(Clone, Debug)]
pub struct ActiveGame {
    pub id: String,
    pub name: String,
    /// The settings before it, which come back when it ends.
    pub base: Settings,
    /// The settings its profile is laid over (`Prepared::base`).
    pub below: Settings,
    /// Its settings as its profile has them, which saving compares against.
    pub saved: Settings,
    /// What each drive had before it (`drives_before`), to put back what
    /// it, its commands or its player changed: SUBST and REMOUNT too.
    pub replaced: Vec<DriveBefore>,
    /// `Cpu::programs_loaded` as it was launched.
    pub programs_before: u64,
    /// The keys it presses once its program has started (`input=`), until
    /// the front end takes them (`take_input`).
    pub input: Option<GameKeys>,
    /// Its gamepad mapping (`[gamepad]`), which the first pad plays with.
    pub pad: Option<crate::padmap::PadMapping>,
    /// It is a tool of the game's (its setup program, say): when it ends,
    /// the ways to start the game are offered again.
    pub choose_after: bool,
    /// Its profile only runs the game's installer yet
    /// (`make_config::installer_only`).
    pub installs: bool,
    /// Its saves folder, held while it plays.
    pub saves_lock: Option<SavesLock>,
    /// What it did with the LAN its profile names (`start_lan`), which its
    /// end undoes (`end_lan`).
    pub lan: Option<GameLan>,
    /// The settings that its profile gets a line for at the next save, also
    /// one that says `default` (`config::with_named_defaults`).
    pub to_name: Vec<config::SettingKey>,
}

/// The keys a game's profile presses (`input=`), kept until its program has
/// started.
#[derive(Clone, Debug)]
pub struct GameKeys {
    steps: Vec<crate::autoinput::Step>,
    /// The command that starts the game, if `[launch]` made it, as the
    /// batch file has it. The installer and the patches run before it, and
    /// get no keys.
    command: Option<String>,
    /// `Cpu::programs_loaded` when that command was last seen waiting.
    loaded: u64,
}

/// What the settings window shows of where a running game's settings come
/// from (`ActiveGame::layer`).
#[derive(Clone, Debug)]
pub struct ProfileLayer {
    /// Which run of which game it is: the game's id, and
    /// `ActiveGame::programs_before`.
    pub run: (String, u64),
    /// The settings its profile is laid over.
    pub base: Settings,
    /// Its settings as its profile has them.
    pub saved: Settings,
    /// The settings that lines of its profile set.
    pub own: Vec<config::SettingKey>,
    /// Those that the profile's `windows=` sets, with or without a line,
    /// and with the almanac's settings the machine (`almanac::machine_of`),
    /// which never is `base`'s then.
    pub implied: Vec<config::SettingKey>,
    /// Those without a line whose values in `saved` aren't `base`'s all
    /// the same: the profile's `cpu=386` takes 64 MB of a larger
    /// `memsize`, say.
    pub affected: Vec<config::SettingKey>,
}

/// What a game's start did with the LAN its profile names (`start_lan`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameLan {
    /// It hosted a relay (`lanhost`) and joined its room.
    Hosted,
    /// It joined a room on a relay (`lan`).
    Joined,
}

/// While `drives`, which came with a game, are mounted: an image leads to no
/// other computer than those that they and the files `near` are on.
pub fn off_other_shares(drives: &[MountSpec], near: &[PathBuf]) -> hostfs::OffShares {
    let own = drives.iter().flat_map(|spec| {
        let opts = &spec.opts;
        let more = opts.more_images.iter().chain(&opts.overlay);
        std::iter::once(&spec.path).chain(more).map(PathBuf::as_path)
    });
    let near = near.iter().map(PathBuf::as_path);
    hostfs::keep_off_shares(&own.chain(near).collect::<Vec<_>>())
}

/// Unmount the drives on other letters that have an image of `spec`, which
/// couldn't be mounted otherwise: the player can have moved it there. Those
/// of `keep` stay, and `spec`'s mount then says what is wrong.
pub fn make_way(cpu: &mut Cpu, spec: &MountSpec, keep: &[MountSpec]) {
    for drive in cpu.bus.disk.others_with(spec) {
        let stays = keep.iter().any(|kept| kept.drive == drive);
        if !stays && cpu.bus.shell_unmount(drive).is_ok() {
            let [was, now] = [drive, spec.drive].map(crate::disk::drive_name);
            let path = spec.path.display();
            cpu.bus.log_string(&format!("[DISK] {path} goes from drive {was} to drive {now}"));
        }
    }
}

/// Mount a game profile's `drives` as it starts, each over what the
/// letter had. An image that another letter has leaves it until the game
/// ends. What couldn't be mounted, one line a drive: the front end ends the
/// start with it, since the game would run without the drive.
///
/// `saves` is the game's folder in the saves, for what its batch files
/// mount.
pub fn mount_profile_drives(
    cpu: &mut Cpu,
    drives: &[MountSpec],
    saves: Option<PathBuf>,
    near: Option<&[PathBuf]>,
) -> Vec<String> {
    let _off = near.map(|near| off_other_shares(drives, near));
    let mut failed = Vec::new();
    for (at, spec) in drives.iter().enumerate() {
        make_way(cpu, spec, &drives[..at]);
        if let Err(e) = cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts.clone(), true) {
            let key = crate::disk::drive_key(spec.drive);
            let path = spec.path.display();
            failed.push(format!("drive {}: can't be set up from {}: {}", key, path, e));
        }
    }
    // The folder that rust-dos was started in, a home folder say, isn't the
    // game's to mount from (host_guard.rs).
    cpu.bus.disk.forget_unmounted();
    cpu.bus.disk.guard.keep_changes_in(saves);
    failed
}

/// What a drive had as a game started (`drives_before`).
#[derive(Clone, Debug)]
pub struct DriveBefore {
    pub drive: u8,
    /// Its mount: None for nothing, or a drive held in memory.
    pub mount: Option<MountSpec>,
    /// Whether a batch file or a program mounted it.
    by_guest: bool,
    /// The discs that had joined those of the mount, and which was in
    /// (`DiskController::joined`).
    joined: Option<crate::disk::Discs>,
}

/// What each drive has mounted, as a game starts. The music CD of a game
/// played at the prompt (`Bus::music_drive`) counts as nothing: put back,
/// it would be a CD drive of the player's.
pub fn drives_before(cpu: &Cpu) -> Vec<DriveBefore> {
    let disk = &cpu.bus.disk;
    let music = cpu.bus.music_drive();
    (0..crate::disk::DRIVE_SLOTS)
        .map(|drive| DriveBefore {
            drive,
            mount: disk
                .drive_info(drive)
                .filter(|_| Some(drive) != music)
                .and_then(|info| info.mount),
            by_guest: disk.is_by_guest(drive),
            joined: disk.joined(drive),
        })
        .collect()
}

/// Whether a program has started since `Cpu::programs_loaded` was
/// `programs_before`, the batch files are done and the prompt is back.
pub fn ended(cpu: &Cpu, programs_before: u64) -> bool {
    cpu.programs_loaded > programs_before && commands_ran(cpu)
}

/// Whether the batch files are done and the prompt is back.
fn commands_ran(cpu: &Cpu) -> bool {
    !cpu.batch.is_active()
        && cpu.pending_command.is_none()
        && cpu.shell_wait.is_none()
        && cpu.shell_idle()
}

/// Say at the prompt that the game `name` has ended, its drives and
/// settings as they were before it (`restore_drives`): otherwise a game
/// whose program quit at once (a Windows that wouldn't start) looks as if
/// its drives were never mounted.
pub fn tell_ended(cpu: &mut Cpu, name: &str) {
    let text = format!("{} has ended. Drive mounts restored.", name);
    crate::shell::print_above_prompt(cpu, &text);
}

/// Host or join the LAN a game's profile names (`lanhost`, `lan`) as
/// the game starts: the program does so at startup (`Bus::start_lan`)
/// with the configuration's settings only, before a game's reach the
/// machine, and the libretro core not at all. Nothing happens where the
/// machine is in a LAN already, the configuration's included. `wanted`
/// is the game's settings, which have reached the machine. Returns what
/// it started (`ActiveGame::lan`) and the problems.
pub fn start_lan(cpu: &mut Cpu, wanted: &Settings) -> (Option<GameLan>, Vec<String>) {
    let net = &wanted.network;
    if (net.lan.is_none() && net.lan_host.is_none()) || in_lan(cpu) {
        return (None, Vec::new());
    }
    // `Bus::start_lan` hosts where `lanhost` is set, and joins otherwise.
    let lan = if net.lan_host.is_some() { GameLan::Hosted } else { GameLan::Joined };
    let problems = cpu.bus.start_lan();
    (problems.is_empty().then_some(lan), problems)
}

/// Whether the machine is in a LAN: it runs a relay, or is in a room,
/// on its way into one or looking for its relay. A host request that
/// the network thread hasn't taken yet doesn't count.
fn in_lan(cpu: &Cpu) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(hub) = cpu.bus.net.status().hub {
        use crate::net::hub::LanState;
        return hub.hosting.is_some() || !matches!(hub.lan, LanState::Off | LanState::Failed(_));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = cpu;
    false
}

/// Leave the LAN a game hosted or joined (`start_lan`), as it ends. The
/// relay a game hosted stops, which takes the machine out of its room.
pub fn end_lan(cpu: &mut Cpu, game: &ActiveGame) {
    match game.lan {
        Some(GameLan::Hosted) => cpu.bus.net.stop_hosting(),
        Some(GameLan::Joined) => cpu.bus.net.leave(),
        None => {}
    }
}

/// The drives as they were (`drives_before`) again, where they changed.
/// Returns what couldn't be put back.
pub fn restore_drives(cpu: &mut Cpu, mut before: Vec<DriveBefore>) -> Vec<String> {
    cpu.bus.disk.guard.keep_changes_in(None);
    // What the mount doesn't tell: the discs that joined the drive's, and
    // which one is in.
    let discs_of = |joined: &Option<crate::disk::Discs>| {
        joined
            .as_ref()
            .map(|discs| (discs.images.clone(), discs.at))
    };
    let mut errors = Vec::new();
    let current = cpu.bus.disk.get_current_drive();
    // The player's first: a batch file has the others from those.
    before.sort_by_key(|before| (before.by_guest, std::cmp::Reverse(before.drive)));
    let guard = cpu.bus.disk.guard.clone();
    let mounts: Vec<MountSpec> = before.iter().filter_map(|b| b.mount.clone()).collect();
    for DriveBefore { drive, mount: spec, by_guest, joined } in before {
        let _opening = match by_guest {
            true => Opening::of_given(&guard),
            false => Opening::as_player(),
        };
        let info = cpu.bus.disk.drive_info(drive);
        let now = info.as_ref().and_then(|i| i.mount.clone());
        if now == spec && discs_of(&cpu.bus.disk.joined(drive)) == discs_of(&joined) {
            cpu.bus.disk.set_by_guest(drive, by_guest);
            continue;
        }
        let result = match spec {
            Some(spec) => {
                // The player can have had one archive on two letters.
                let mut back = mounts.clone();
                back.retain(|mount| {
                    let info = cpu.bus.disk.drive_info(mount.drive);
                    info.and_then(|info| info.mount).as_ref() == Some(mount)
                });
                make_way(cpu, &spec, &back);
                match cpu.bus.mount_drive(drive, &spec.path, spec.opts, true) {
                    Ok(_) => joined.map_or(Ok(()), |joined| cpu.bus.rejoin_discs(drive, joined)),
                    Err(e) => Err(e),
                }
            }
            // Drives held in memory (the Ultrasound's patches) are the
            // settings', which are back already.
            None if info.is_some_and(|i| i.kind == crate::disk::DriveKind::Virtual) => continue,
            // C: was empty.
            None => cpu.bus.shell_unmount(drive),
        };
        if let Err(e) = result {
            errors.push(format!("drive {}: {}", crate::disk::drive_key(drive), e));
        }
    }
    // The prompt stays where it was, if there is still something there.
    if !cpu.bus.disk.is_free(current) {
        cpu.bus.disk.set_current_drive(current);
    }
    errors
}

impl ActiveGame {
    /// Where the game's settings come from, its profile's text being `text`.
    pub fn layer(&self, text: &str) -> ProfileLayer {
        let builtin = config::parse(text, Path::new(""), None).game_windows.as_deref()
            == Some("builtin");
        let own = config::set_keys(text);
        let mut affected = config::changed_keys(&self.saved, &self.below, None);
        affected.retain(|key| !own.contains(key));
        let mut implied = if builtin { vec![("emulator", "builtin_windows")] } else { Vec::new() };
        if crate::almanac_note::Note::is_in(text) {
            implied.extend(crate::almanac::machine_unnamed(&[]));
        }
        ProfileLayer {
            run: (self.id.clone(), self.programs_before),
            base: self.below.clone(),
            saved: self.saved.clone(),
            own,
            implied,
            affected,
        }
    }

    /// The keys to press, once the game's program has started.
    pub fn take_input(&mut self, cpu: &Cpu) -> Option<crate::autoinput::AutoInput> {
        let keys = self.input.as_mut()?;
        if let Some(command) = &keys.command
            && cpu.batch.pending_lines().contains(command)
        {
            keys.loaded = cpu.programs_loaded;
        }
        if cpu.programs_loaded <= self.programs_before.max(keys.loaded) {
            return None;
        }
        self.input.take().map(|keys| crate::autoinput::AutoInput::new(keys.steps))
    }

    /// The keys a profile presses (`Prepared::input`) once the program that
    /// `command` starts (`Prepared::game_command`) runs, and what in them
    /// couldn't be read.
    pub fn game_keys(
        input: Option<&str>,
        command: Option<&str>,
    ) -> (Option<GameKeys>, Vec<String>) {
        match input {
            Some(text) => {
                let (steps, warnings) = crate::autoinput::parse(text);
                let command = command
                    .map(|c| crate::dosstr::from_bytes(&crate::dosstr::encode_cp437(c)));
                let keys = GameKeys { steps, command, loaded: 0 };
                ((!keys.steps.is_empty()).then_some(keys), warnings)
            }
            None => (None, Vec::new()),
        }
    }

    /// Whether the game's commands have run, a program among them, and the
    /// prompt is back. A game whose commands only leave it at the prompt
    /// (no program to start) stays with its drives until another is
    /// launched. An installer can be a batch file that only copies, so it
    /// has ended without a program too.
    pub fn done(&self, cpu: &Cpu) -> bool {
        ended(cpu, self.programs_before) || (self.installs && commands_ran(cpu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::CpuSpeed;
    use std::path::PathBuf;

    /// A package's own configuration can't mount what is outside it, nor
    /// can the profile that an older version made of one. The player can
    /// allow it, and a game without its C: doesn't start.
    #[test]
    fn a_package_keeps_to_its_own_folder() {
        let dir = crate::test_dir::path("games").join("own-folder");
        let _ = std::fs::remove_dir_all(&dir);
        let (games, folder) = (dir.join("games"), dir.join("Game"));
        std::fs::create_dir_all(folder.join("CD")).unwrap();
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        std::fs::write(folder.join("GAME.EXE"), b"MZ").unwrap();
        let conf = |drives: &str| {
            let text = format!(
                "[game]\nname=Game\n[printer]\ndocpath=../outside\nopen_with=other\n\
                 [sound]\nsoundfont=CD/A.SF2\n[drives]\n{drives}[autoexec]\nC:\nGAME\n"
            );
            std::fs::write(folder.join("rust-dos.conf"), text).unwrap();
        };
        let left_out = |w: &[String]| w.iter().filter(|w| w.starts_with(config::LEFT_OUT)).count();

        conf("D=CD\nE=../outside\n");
        let (id, _, warnings) = add_package(&games, &folder).unwrap();
        // docpath and E:.
        assert_eq!(left_out(&warnings), 2, "{warnings:?}");
        let file = games.join(format!("{id}.conf"));
        let text = std::fs::read_to_string(&file).unwrap();
        let base = Settings::default();
        let start = |text: &str| prepare(&id, &base, text, &games, None);
        let prepared = start(&text).unwrap();
        let letters: Vec<u8> = prepared.drives.iter().map(|d| d.drive).collect();
        assert_eq!(letters, [2, 3], "{text}");
        let font = prepared.settings.sound.soundfont.clone().unwrap();
        assert!(font.starts_with(crate::hostfs::canonicalize_plain(&folder).unwrap()), "{font:?}");
        // open_with, which the profile keeps a line of, does nothing.
        assert_eq!(left_out(&prepared.warnings), 1, "{:?}", prepared.warnings);
        // The player takes the mark away: the drive is there.
        let allowed = start(&text.replace(config::OUTSIDE, "")).unwrap();
        assert_eq!(allowed.drives.len(), 3);

        // Made before profiles were looked at: looked at as it starts.
        let source = config::parse(&text, &games, None).game_source.unwrap();
        let checked = format!("checked={source}\n");
        let old = text.replace(&checked, "").replace(config::OUTSIDE, "");
        let prepared = start(&old).unwrap();
        assert_eq!(prepared.drives.len(), 2, "{old}");
        assert_eq!(left_out(&prepared.warnings), 3, "{:?}", prepared.warnings);
        // One that copied a line of the package's that says it was.
        for claim in ["checked=true\n", "checked=\n", "checked=0123456789abcdef\n"] {
            let copied = old.replace("[game]\n", &format!("[game]\n{claim}"));
            assert_eq!(start(&copied).unwrap().drives.len(), 2, "{claim}");
        }
        // Or that has them after the import's own: before its sections, or
        // under a header the older version didn't know for one.
        for header in ["", "\u{feff}[game]\n"] {
            let marks = format!("{header}source=z\nchecked=z\n[printer]\n");
            let copied = old.replacen("[printer]\n", &marks, 1);
            assert_eq!(config::parse(&copied, &games, None).game_checked.as_deref(), Some("z"));
            assert_eq!(start(&copied).unwrap().drives.len(), 2, "{copied}");
        }
        let vouched = old.replace("[game]\n", &format!("[game]\n{checked}"));
        assert_eq!(start(&vouched).unwrap().drives.len(), 3);
        // Allowed when asked: the drive, and not the path setting.
        let asked = crate::outside_drives::find(&id, &old, &games, None).unwrap();
        let allowed = crate::outside_drives::allow(&old, &games, None, &asked);
        let prepared = start(&allowed).unwrap();
        assert_eq!(prepared.drives.len(), 3, "{allowed}");
        assert!(allowed.contains("#outside docpath="), "{allowed}");

        // Made by the import before this one, with only a folder of the
        // package among its drives: what isn't the package's is asked about.
        let package = crate::hostfs::canonicalize_plain(&folder).unwrap();
        let other = crate::hostfs::canonicalize_plain(dir.join("outside")).unwrap();
        let before = SourceParts::of(&package, false).hash(IMPORT_VERSION - 1, None);
        let made = |drives: String| {
            format!("[game]\nsource={before}\n[drives]\n{drives}[autoexec]\nC:\nGAME\n")
        };
        let cd = package.join("CD");
        let old = made(format!(
            "C=\"{}\"\nD=\"{}\"\n",
            other.display(),
            cd.display()
        ));
        let asked = crate::outside_drives::find(&id, &old, &games, None).unwrap();
        assert!(asked.needed().is_some() && asked.drives.len() == 1, "{asked:?}");
        assert!(start(&old).is_err());
        // Nor is a C: its folder because nothing else tells where that is.
        let lone = made(format!("C=\"{}\"\n", other.display()));
        assert!(start(&lone).unwrap_err().contains("C: is outside"));
        // Not even one that has a configuration, or that is an archive.
        std::fs::write(other.join("dosbox.conf"), "[autoexec]\nDIR\n").unwrap();
        assert!(start(&lone).unwrap_err().contains("C: is outside"));
        let files = [("NOTES.TXT", b"notes".as_slice(), false)];
        let zip = other.join("backup.zip");
        std::fs::write(&zip, crate::archive::zip::tests::zip(&files)).unwrap();
        let lone = made(format!("C=\"{}\"\n", zip.display()));
        assert!(start(&lone).unwrap_err().contains("C: is outside"));

        // A new one doesn't take the package's line either.
        conf("D=CD\nE=../outside\n[game]\nchecked=true\n");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let made = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        assert!(!made.contains("checked=true"), "{made}");
        // Nor any mark of an import, wherever the package has it.
        let marks = "source=brought\nChecked = brought\nparents=true\n";
        for start in ["[game]\n", "[ Game ]\n", "\u{feff}[game]\n", "\u{feff}\u{feff}[game]\n"] {
            let text = format!(
                "{start}{marks}[sound]\nsbtype=sb16\n\u{feff}[game]\n{marks}[game]\n{marks}\
                 [drives]\nE=../outside\n"
            );
            std::fs::write(folder.join("rust-dos.conf"), text).unwrap();
            let (id, _, _) = add_package(&games, &folder).unwrap();
            let made = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
            let own = config::parse(&made, &games, None);
            assert_eq!(own.game_source, own.game_checked, "{made}");
            assert_ne!(own.game_source.as_deref(), Some("brought"), "{made}");
            assert!(own.game_parents.is_empty(), "{made}");
            assert!(made.contains("#outside E="), "{made}");
        }

        // Its commands would run on the C: from before.
        conf("C=../outside\nD=.\n");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        let refused = prepare(&id, &base, &text, &games, None).unwrap_err();
        assert!(refused.contains("C: is outside its own folder"), "{refused}");
        // Until the player gives it another: the line left out stays.
        let line = format!("[drives]\nC=\"{}\"\n", package.display());
        let given = text.replace("[drives]\n", &line);
        assert!(prepare(&id, &base, &given, &games, None).is_ok(), "{given}");
        assert!(
            crate::outside_drives::find(&id, &given, &games, None).is_none(),
            "{given}"
        );
    }

    /// The profiles beside a `rust-dos.conf` that came with a download keep
    /// to its folder, whatever they say themselves. A game that the player
    /// imports there, and a drive that they allow, are used.
    #[test]
    fn profiles_of_a_download_keep_to_its_folder() {
        let dir = crate::test_dir::path("games").join("download");
        let _ = std::fs::remove_dir_all(&dir);
        let (root, games) = (dir.join("unpacked"), dir.join("unpacked/games"));
        for folder in ["unpacked/games", "unpacked/DOS", "outside", "Game/CD"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("Game/GAME.EXE"), b"MZ").unwrap();
        let base = Settings::default();
        let start = |text: &str| prepare("a", &base, text, &games, None);
        let text = "[game]\nname=A\nsource=1\nchecked=1\n[drives]\nC=../DOS\nE=../../outside\n\
                    [autoexec]\nC:\nA\n";
        let whole = text.replace("C=../DOS", "C=../../outside");
        assert_eq!(start(text).unwrap().drives.len(), 2, "the user's own");
        // Whose gamepad mapping goes with a report, unlike a download's.
        let imported = || {
            let pad = crate::almanac::OwnPad::of_profile("[gamepad]\nx=space\n", &games);
            pad.unwrap().imported
        };
        assert!(!imported());

        keep_profiles_to(Some((root.clone(), games.clone())));
        assert!(imported());
        let kept = start(text).unwrap();
        assert_eq!(kept.drives.len(), 1, "{:?}", kept.drives);
        let told = |w: &String| w.contains("drive E") && w.contains("--config rust-dos.conf");
        assert!(kept.warnings.iter().any(told), "{:?}", kept.warnings);
        assert!(start(&whole).unwrap_err().contains("C: is outside"));

        // Imported now, from elsewhere.
        let (id, _, _) = add_package(&games, &dir.join("Game")).unwrap();
        let made = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        assert!(start(&made).is_ok(), "{made}");

        let asked = crate::outside_drives::find("a", &whole, &games, None).unwrap();
        assert!(asked.needed().is_some());
        let allowed = crate::outside_drives::allow(&whole, &games, None, &asked);
        assert_eq!(start(&allowed).unwrap().drives.len(), 2, "{allowed}");
        // What is kept for it elsewhere has the same name again, and one of
        // its own.
        let file = root.join(config::FILE_NAME);
        let name = kept_name(&file).unwrap();
        keep_profiles_to(Some((root.clone(), games.clone())));
        assert_eq!(kept_name(&file).as_ref(), Some(&name));
        assert_eq!(kept_name(&dir.join(config::FILE_NAME)), None);
        let namesake = dir.join("another").join(root.file_name().unwrap());
        std::fs::create_dir_all(&namesake).unwrap();
        keep_profiles_to(Some((namesake.clone(), namesake.join("games"))));
        assert_ne!(kept_name(&namesake.join(config::FILE_NAME)).unwrap(), name);
        // Until rust-dos starts there again.
        keep_profiles_to(Some((root, games.clone())));
        assert!(start(&allowed).is_err() && start(&made).is_err());
        keep_profiles_to(None);
    }

    /// A game can mount from its own drives, and no longer from the folder
    /// that was C: before it started.
    #[test]
    fn a_game_has_only_its_own_drives_to_mount_from() {
        let dir = crate::test_dir::path("games").join("own_drives");
        for folder in ["home/Game/CD", "home/letters"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        let has = |cpu: &Cpu, path: &str| cpu.bus.disk.guard.access(&dir.join(path)).is_some();
        assert!(has(&cpu, "home/letters"));
        let before = drives_before(&cpu);
        let drives = config::parse("[drives]\nC=home/Game\n", &dir, None).drives;
        assert_eq!(mount_profile_drives(&mut cpu, &drives, None, None), Vec::<String>::new());
        assert!(has(&cpu, "home/Game/CD") && !has(&cpu, "home/letters"));
        assert!(
            cpu.bus.disk.guard.access(&dir.join("home/Game"))
                > Some(crate::host_guard::Access::Read)
        );
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert!(has(&cpu, "home/letters"));
    }

    /// A DOSBox configuration that only boots a disk image: the game has
    /// the image if it is in its folder. The player is asked about another,
    /// whose line is left out until they allow it.
    #[test]
    fn a_booted_image_is_checked_as_a_drive_is() {
        let dir = std::path::absolute(crate::test_dir::path("games")).unwrap().join("booted");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["games", "Game", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        for file in ["Game/own.img", "other/own.img"] {
            std::fs::write(dir.join(file), vec![0; 368_640]).unwrap();
        }
        let games = dir.join("games");
        let base = Settings::default();
        for (image, own) in [("own.img", true), ("../other/own.img", false)] {
            let conf = dir.join("Game/dosbox.conf");
            std::fs::write(&conf, format!("[autoexec]\nmount c .\nboot {image}\n")).unwrap();
            let (id, _, _) = import(&games, &conf, None).unwrap();
            let file = games.join(format!("{id}.conf"));
            let text = std::fs::read_to_string(&file).unwrap();
            let prepared = |text: &str| prepare(&id, &base, text, &games, None);
            let asked = crate::outside_drives::find(&id, &text, &games, None);
            assert_eq!(asked.is_none(), own, "{text}");
            let Some(asked) = asked else {
                assert!(prepared(&text).unwrap().boots[0].path.ends_with("Game/own.img"));
                continue;
            };
            assert!(!text.contains("\nboot"), "{text}");
            // It asks at each start, and says why it doesn't start.
            assert_eq!(asked.needed().as_deref(), Some("the disk it boots"));
            let refused = prepared(&text).err().unwrap();
            assert!(refused.contains("the disk it boots is outside"), "{refused}");
            assert!(asked.drives[0].writes && asked.drives[0].paths[0].contains("other"));
            let text = crate::outside_drives::allow(&text, &games, None, &asked);
            assert_eq!(prepared(&text).unwrap().boots.len(), 1, "{text}");
        }
    }

    /// `BOOT C:\X.IMG` can be a file on the game's C:, and one of the
    /// computer's once the game deleted that. Nobody was asked about it.
    #[cfg(windows)]
    #[test]
    fn a_boot_line_names_no_other_image_later() {
        let dir = std::path::absolute(crate::test_dir::path("games")).unwrap().join("boot_later");
        let _ = std::fs::remove_dir_all(&dir);
        let host = dir.join("other/own.img");
        let shown = host.display().to_string().replace('/', "\\");
        let Some(inside) = shown.strip_prefix("C:\\") else { return };
        let own = dir.join("Game").join(inside);
        for file in [&host, &own] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, vec![0; 368_640]).unwrap();
        }
        let games = dir.join("games");
        std::fs::create_dir_all(&games).unwrap();
        let text =
            format!("[game]\nname=A\nsource=1\n[drives]\nC=../Game\n[autoexec]\nBOOT {shown}\n");
        let checked = mark_checked(&text, &games, None);
        let start = |text: &str| prepare("a", &Settings::default(), text, &games, None);
        assert!(start(&checked).unwrap().boots.is_empty());
        std::fs::remove_file(&own).unwrap();
        let refused = start(&checked).err().unwrap();
        assert!(refused.contains("own.img"), "{refused}");
        let asked = crate::outside_drives::find("a", &checked, &games, None).unwrap();
        assert_eq!(asked.needed().as_deref(), Some("the disk it boots"));
        let allowed = crate::outside_drives::allow(&checked, &games, None, &asked);
        assert_eq!(start(&allowed).unwrap().boots.len(), 1, "{allowed}");
    }

    /// An image that a game wrote anew since its drives were looked at
    /// doesn't bring in one from another folder; one seen then does.
    #[test]
    fn a_parent_image_from_elsewhere_has_to_be_seen_first() {
        let dir = crate::test_dir::path("games").join("rewritten");
        let _ = std::fs::remove_dir_all(&dir);
        let games = dir.join("games");
        for folder in ["games", "Game", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let image = |parent: &str| crate::vhd::make_differencing(4 << 20, 1 << 20, [1; 16], parent);
        for file in ["Game/base.vhd", "other/base.vhd"] {
            std::fs::write(dir.join(file), image("none.vhd")).unwrap();
        }
        let disk = dir.join("Game/disk.vhd");
        std::fs::write(&disk, image("base.vhd")).unwrap();
        let text = "[game]\nname=A\nsource=1\n[drives]\nD=../Game/disk.vhd\n[autoexec]\nD:\n";
        let checked = mark_checked(text, &games, None);
        assert!(!checked.contains("parents="), "{checked}");
        let start = |text: &str| prepare("a", &Settings::default(), text, &games, None);
        let asks = |text: &str| crate::outside_drives::find("a", text, &games, None);
        assert_eq!(start(&checked).unwrap().drives.len(), 1);
        assert_eq!(asks(&checked), None);

        std::fs::write(&disk, image("../other/base.vhd")).unwrap();
        let refused = start(&checked).err().unwrap();
        assert!(refused.contains("doesn't start") && refused.contains("base.vhd"), "{refused}");
        let asked = asks(&checked).unwrap();
        assert_eq!(asked.needed().as_deref(), Some("its drive D:"));
        let named = |path: &String| path.contains("other") && path.contains("only read");
        assert!(asked.drives[0].paths.iter().any(named), "{asked:?}");
        let allowed = crate::outside_drives::allow(&checked, &games, None, &asked);
        assert_eq!(start(&allowed).unwrap().drives.len(), 1, "{allowed}");
        assert_eq!(asks(&allowed), None);

        // Allowed for that image, not for one more.
        std::fs::create_dir_all(dir.join("third")).unwrap();
        std::fs::write(dir.join("third/base.vhd"), image("none.vhd")).unwrap();
        std::fs::write(&disk, image("../third/base.vhd")).unwrap();
        assert!(start(&allowed).is_err() && asks(&allowed).is_some());
    }

    /// The tracks that a CD's sheet names are looked at as a disk's parent
    /// is: as the game is imported, and when the sheet names others since.
    #[test]
    fn the_tracks_of_a_sheet_are_asked_about() {
        let dir = crate::test_dir::path("games").join("tracks");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["games", "Game/cd/tracks", "other", "third"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let games = dir.join("games");
        for file in ["Game/cd/tracks/1.bin", "other/1.bin", "third/1.bin"] {
            std::fs::write(dir.join(file), vec![0; 2352]).unwrap();
        }
        let sheet = |track: &str| {
            let index = "TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
            let text = format!("FILE \"{track}\" BINARY\n  {index}");
            std::fs::write(dir.join("Game/cd/game.cue"), text).unwrap();
        };
        // A sheet names what is below its folder, where there can be a link.
        for folder in ["other", "third"] {
            let name = dir.join("Game/cd").join(folder);
            if !hostfs::tests::link_folder(&dir.join(folder), &name) {
                return;
            }
        }
        let conf = dir.join("Game/dosbox.conf");
        let text = "[autoexec]\nmount c .\nimgmount d cd/game.cue -t cdrom\nc:\ngame\n";
        std::fs::write(&conf, text).unwrap();
        let start = |id: &str, text: &str| prepare(id, &Settings::default(), text, &games, None);
        let asks = |id: &str, text: &str| crate::outside_drives::find(id, text, &games, None);

        sheet("tracks/1.bin");
        let (id, _, _) = import(&games, &conf, None).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        assert_eq!(asks(&id, &text), None, "{text}");
        assert_eq!(start(&id, &text).unwrap().drives.len(), 2);

        sheet("other/1.bin");
        assert!(start(&id, &text).is_err());
        let asked = asks(&id, &text).unwrap();
        assert_eq!(asked.needed().as_deref(), Some("its drive D:"));
        assert!(asked.drives[0].paths.iter().any(|p| p.contains("other")), "{asked:?}");
        let allowed = crate::outside_drives::allow(&text, &games, None, &asked);
        assert!(asks(&id, &allowed).is_none() && start(&id, &allowed).is_ok(), "{allowed}");
        sheet("third/1.bin");
        assert!(asks(&id, &allowed).is_some() && start(&id, &allowed).is_err());

        // Nor is a sheet by another name.
        let other = std::fs::read(dir.join("Game/cd/game.cue")).unwrap();
        std::fs::write(dir.join("Game/cd/game.dat"), other).unwrap();
        let named = text.replace("game.cue", "game.dat");
        assert!(named != text && asks(&id, &named).is_some(), "{named}");

        // One that named a file outside from the start isn't used unasked.
        let _ = std::fs::remove_dir_all(&games);
        std::fs::create_dir_all(&games).unwrap();
        let (id, _, _) = import(&games, &conf, None).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        assert!(!text.contains("\nD="), "{text}");
        assert!(asks(&id, &text).is_some());
    }

    /// A game made from a DOSBox configuration alone is asked about no more
    /// than once: not about images beside it, and not again about a CD in
    /// another folder that was allowed as it was imported.
    #[test]
    fn a_configurations_game_is_asked_about_once() {
        let dir = crate::test_dir::path("games").join("once");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["games", "Game", "CDs", "More"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let games = dir.join("games");
        let sheet = "FILE \"1.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
        for folder in ["Game", "CDs", "More"] {
            std::fs::write(dir.join(folder).join("1.bin"), vec![0; 2352]).unwrap();
            std::fs::write(dir.join(folder).join("game.cue"), sheet).unwrap();
        }
        let made = |cd: &str| {
            let conf = dir.join("Game/dosbox.conf");
            let text = format!("[autoexec]\nmount c .\nimgmount d {cd} -t cdrom\nc:\ngame\n");
            std::fs::write(&conf, text).unwrap();
            let (id, _, _) = import(&games, &conf, None).unwrap();
            let file = games.join(format!("{id}.conf"));
            (id, std::fs::read_to_string(file).unwrap())
        };
        let start = |id: &str, text: &str| prepare(id, &Settings::default(), text, &games, None);
        let asks = |id: &str, text: &str| crate::outside_drives::find(id, text, &games, None);
        let starts_twice = |id: &str, text: &str| {
            for _ in 0..2 {
                assert_eq!(asks(id, text), None, "{text}");
                assert_eq!(start(id, text).unwrap().drives.len(), 2, "{text}");
            }
        };

        let (id, text) = made("game.cue");
        assert!(text.contains("checked=true"), "{text}");
        starts_twice(&id, &text);

        let (id, text) = made("../CDs/game.cue");
        let asked = asks(&id, &text).unwrap();
        assert_eq!(asked.drives.len(), 1);
        let allowed = crate::outside_drives::allow(&text, &games, None, &asked);
        starts_twice(&id, &allowed);

        // Another image that the player writes into the profile is theirs.
        let drive = allowed.lines().find(|line| line.starts_with("D=")).unwrap();
        let edited = allowed.replace(drive, &drive.replace("CDs", "More"));
        assert_ne!(edited, allowed);
        starts_twice(&id, &edited);

        // One that has its data in one more folder is asked about, once.
        let image = |parent: &str| crate::vhd::make_differencing(4 << 20, 1 << 20, [1; 16], parent);
        std::fs::write(dir.join("CDs/base.vhd"), image("none.vhd")).unwrap();
        std::fs::write(dir.join("More/disk.vhd"), image("../CDs/base.vhd")).unwrap();
        let disk = dir.join("More/disk.vhd").display().to_string();
        let edited = allowed.replace(drive, &format!("D={disk}"));
        let asked = asks(&id, &edited).unwrap();
        let allowed = crate::outside_drives::allow(&edited, &games, None, &asked);
        starts_twice(&id, &allowed);
    }

    /// A drive that a batch file mounted is one of a batch file's after a
    /// game too.
    #[test]
    fn the_end_of_a_game_keeps_whose_drives_they_were() {
        let dir = crate::test_dir::path("games").join("whose");
        for folder in ["home/SUB", "game"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        let sub = dir.join("home/SUB");
        let guard = cpu.bus.disk.guard.clone();
        {
            let _opening = Opening::of_given(&guard);
            cpu.bus.mount_drive(4, &sub, Default::default(), false).unwrap();
        }
        let before = drives_before(&cpu);
        let drives = config::parse("[drives]\nC=game\nE=game\n", &dir, None).drives;
        mount_profile_drives(&mut cpu, &drives, None, None);
        assert!(!cpu.bus.disk.is_by_guest(4));
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert!(cpu.bus.disk.is_by_guest(4) && !cpu.bus.disk.is_by_guest(2));
    }

    /// A game with a C: of its own starts from an empty one, which is empty
    /// again after it.
    #[test]
    fn an_empty_c_is_empty_again_after_a_game() {
        let dir = crate::test_dir::path("games").join("empty-c");
        for folder in ["home", "game"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        cpu.bus.remount_drive(2, 3).unwrap();
        let before = drives_before(&cpu);
        let drives = config::parse("[drives]\nC=game\nD=game\n", &dir, None).drives;
        let failed = mount_profile_drives(&mut cpu, &drives, None, None);
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert!(cpu.bus.disk.is_free(2));
        let d = cpu.bus.disk.drive_info(3).unwrap();
        assert!(d.root.unwrap().ends_with("home"));
        // What was moved can go back to it.
        cpu.bus.remount_drive(3, 2).unwrap();
        let c = cpu.bus.disk.drive_info(2).unwrap();
        assert!(c.root.unwrap().ends_with("home") && cpu.bus.disk.is_free(3));
    }

    /// The music CD of a game played at the prompt goes with that game:
    /// put back after another, it would count as the player's CD drive, and
    /// no later game would get its own music.
    #[test]
    fn a_games_music_cd_is_not_put_back_after_another_game() {
        let dir = std::path::absolute(crate::test_dir::path("games"))
            .unwrap()
            .join("music-cd");
        for folder in ["home/Music", "game"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        let drives = |lines: &str| config::parse(&format!("[drives]\n{lines}"), &dir, None).drives;
        let music = drives("D=home/Music cdrom\n").remove(0);
        let opts = music.opts.clone();
        cpu.bus.mount_drive(3, &music.path, opts, false).unwrap();
        cpu.bus.music_cd = Some((3, music.path.clone()));
        let before = drives_before(&cpu);
        let game = drives("C=game\n");
        assert_eq!(mount_profile_drives(&mut cpu, &game, None, None), Vec::<String>::new());
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert!(cpu.bus.disk.is_free(3));
        let c = cpu.bus.disk.drive_info(2).unwrap();
        assert!(c.root.unwrap().ends_with("home"));
    }

    /// A game's disc that the player has moved to another letter since its
    /// profile was made: the game has it on its own letter, and the player
    /// has it back after it.
    #[test]
    fn a_game_gets_its_disc_from_another_letter() {
        let dir = std::path::absolute(crate::test_dir::path("games"))
            .unwrap()
            .join("other-letter");
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let disc = crate::cdrom::iso9660::primary_iso_disc();
        std::fs::write(dir.join("Play.iso"), disc).unwrap();
        let drives = |lines: &str| config::parse(&format!("[drives]\n{lines}"), &dir, None).drives;
        let mut cpu = Cpu::new(dir.join("home"));
        let own = drives("E=Play.iso cdrom\n");
        assert_eq!(mount_profile_drives(&mut cpu, &own, None, None), Vec::<String>::new());
        let before = drives_before(&cpu);
        let game = drives("D=Play.iso cdrom\n");
        assert_eq!(mount_profile_drives(&mut cpu, &game, None, None), Vec::<String>::new());
        assert!(!cpu.bus.disk.is_free(3) && cpu.bus.disk.is_free(4));
        // A profile that has it twice is still wrong.
        let twice = drives("D=Play.iso cdrom\nE=Play.iso cdrom\n");
        assert_eq!(mount_profile_drives(&mut cpu, &twice, None, None).len(), 1);
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert!(cpu.bus.disk.is_free(3) && !cpu.bus.disk.is_free(4));
    }

    /// The same for a disk image in an archive, whose changes are in a
    /// folder: the game finds what was saved on the other letter, and the
    /// player what the game saved. Both letters had the image, each with
    /// changes of its own.
    #[test]
    fn a_game_gets_its_zipped_disk_with_its_changes_from_another_letter() {
        let dir = std::path::absolute(crate::test_dir::path("games"))
            .unwrap()
            .join("other-letter-zip");
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let disk = crate::diskimage::DiskImage::blank_hard_disk("hd.img", 8 << 20, None).unwrap();
        disk.copy_to(&dir.join("hd.img")).unwrap();
        let image = std::fs::read(dir.join("hd.img")).unwrap();
        let zip = crate::archive::zip::tests::zip(&[("hd.img", &image, false)]);
        std::fs::write(dir.join("disk.zip"), zip).unwrap();
        // Read beside the archive, so it has to be said for whom.
        let dosc = crate::archive::zip::tests::zip(&[("NOTE.TXT", b"note", false)]);
        std::fs::write(dir.join("disk.dosc"), dosc).unwrap();
        let drives = |lines: &str| config::parse(&format!("[drives]\n{lines}"), &dir, None).drives;
        let save = |cpu: &mut Cpu, name: &str| {
            let file = cpu.bus.disk.create_file(name, 0x100).unwrap();
            assert!(cpu.bus.disk.close_file(file));
        };
        // By the archive, and by the image in it.
        for (at, path) in ["disk.zip", "disk.zip/hd.img"].into_iter().enumerate() {
            let mut cpu = Cpu::new(dir.join("home"));
            let own = drives(&format!("E=disk.zip -overlay changes{at}\n"));
            assert_eq!(mount_profile_drives(&mut cpu, &own, None, None), Vec::<String>::new());
            save(&mut cpu, "E:\\OWN.SAV");
            let before = drives_before(&cpu);
            let game = drives(&format!("D={path} -overlay changes{at}\n"));
            assert_eq!(mount_profile_drives(&mut cpu, &game, None, None), Vec::<String>::new());
            assert!(cpu.bus.disk.is_free(4) && cpu.bus.disk.exists("D:\\OWN.SAV"), "{path}");
            save(&mut cpu, "D:\\GAME.SAV");
            assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
            assert!(cpu.bus.disk.is_free(3) && cpu.bus.disk.exists("E:\\GAME.SAV"), "{path}");
        }
        // The player's archive on two letters is on both again, whichever
        // of them the game had.
        std::fs::create_dir_all(dir.join("other")).unwrap();
        for game in ["D=other\n", "E=other\n", "D=disk.zip\n", "F=disk.zip -overlay changes2\n"] {
            let mut cpu = Cpu::new(dir.join("home"));
            let own = drives("D=disk.zip\nE=disk.zip -overlay changes2\n");
            for spec in &own {
                let opts = spec.opts.clone();
                cpu.bus.mount_drive(spec.drive, &spec.path, opts, false).unwrap();
            }
            let before = drives_before(&cpu);
            let failed = mount_profile_drives(&mut cpu, &drives(game), None, None);
            assert_eq!(failed, Vec::<String>::new());
            assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
            for spec in &own {
                let info = cpu.bus.disk.drive_info(spec.drive);
                assert_eq!(info.and_then(|info| info.mount).as_ref(), Some(spec), "{game}");
            }
            assert!(cpu.bus.disk.is_free(5), "{game}");
        }
    }

    /// A drive that the player moved to a lower letter while a game played
    /// is on its own again after it: its image was still on the other then,
    /// and couldn't be mounted.
    #[test]
    fn a_drive_moved_during_a_game_goes_back() {
        let dir = std::path::absolute(crate::test_dir::path("games"))
            .unwrap()
            .join("moved");
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let iso = dir.join("Play.iso");
        std::fs::write(&iso, crate::cdrom::iso9660::primary_iso_disc()).unwrap();
        let mut cpu = Cpu::new(dir.join("home"));
        let kind = crate::disk::DriveKind::CdRom;
        let opts = crate::disk::MountOptions {
            kind,
            ..Default::default()
        };
        cpu.bus.mount_drive(4, &iso, opts, false).unwrap();
        let before = drives_before(&cpu);
        cpu.bus.remount_drive(4, 3).unwrap();
        cpu.bus.remount_drive(2, 5).unwrap();
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        let on = |drive| cpu.bus.disk.drive_info(drive).and_then(|info| info.mount);
        assert_eq!(on(4).unwrap().path, iso);
        assert!(on(2).unwrap().path.ends_with("home"));
        assert!(on(3).is_none() && on(5).is_none());
    }

    /// A disc that the player picks while a game plays is in its drive
    /// until the game ends. The drive's mount, which a profile is made of,
    /// doesn't name it, and at the next start the machine hasn't got it.
    #[test]
    fn a_disc_picked_during_a_game_is_gone_at_its_next_start() {
        let dir = std::path::absolute(crate::test_dir::path("games")).unwrap().join("picked");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["home", "Game/discs", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let disc = crate::cdrom::iso9660::primary_iso_disc();
        for name in ["Game/discs/Play.iso", "other/Tactics.iso"] {
            std::fs::write(dir.join(name), &disc).unwrap();
        }
        let picked = dir.join("other/Tactics.iso");
        let mut cpu = Cpu::new(dir.join("home"));
        let lines = "[drives]\nC=Game\nD=Game/discs/Play.iso cdrom\n";
        let drives = config::parse(lines, &dir, None).drives;
        let mount = |cpu: &Cpu| cpu.bus.disk.drive_info(3).and_then(|info| info.mount);
        let has = |cpu: &Cpu| cpu.bus.disk.guard.access(&picked).is_some();
        for _ in 0..2 {
            let before = drives_before(&cpu);
            assert_eq!(mount_profile_drives(&mut cpu, &drives, None, None), Vec::<String>::new());
            assert!(!has(&cpu));
            assert_eq!(cpu.bus.disk.images(3).unwrap().0.len(), 1);
            let asked = mount(&cpu);
            cpu.bus.insert_disc(3, &picked, crate::disk::Picked::Named).unwrap();
            assert!(has(&cpu));
            assert_eq!(mount(&cpu), asked);
            assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
            assert!(!cpu.bus.disk.is_mounted(3));
        }
    }

    /// The disc that a player had put in a batch file's drive is in again
    /// after a game that had that letter.
    #[test]
    fn the_end_of_a_game_puts_a_picked_disc_back() {
        let dir = std::path::absolute(crate::test_dir::path("games")).unwrap().join("picked_back");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["home", "game", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let disc = crate::cdrom::iso9660::primary_iso_disc();
        for name in ["home/Play.iso", "other/Tactics.iso"] {
            std::fs::write(dir.join(name), &disc).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        let guard = cpu.bus.disk.guard.clone();
        let kind = crate::disk::DriveKind::CdRom;
        let opts = crate::disk::MountOptions { kind, ..Default::default() };
        {
            let _opening = Opening::of_given(&guard);
            cpu.bus.mount_drive(3, &dir.join("home/Play.iso"), opts, false).unwrap();
        }
        let picked = dir.join("other/Tactics.iso");
        cpu.bus.insert_disc(3, &picked, crate::disk::Picked::Named).unwrap();
        let before = drives_before(&cpu);
        let drives = config::parse("[drives]\nC=game\nD=game\n", &dir, None).drives;
        assert_eq!(mount_profile_drives(&mut cpu, &drives, None, None), Vec::<String>::new());
        assert!(guard.access(&picked).is_none());
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
        assert!(cpu.bus.disk.is_by_guest(3));
        cpu.bus.select_image(3, 0).unwrap();
        cpu.bus.select_image(3, 1).unwrap();
    }

    /// What the player puts in a drive of their own while a game plays is
    /// gone from it with the game, also with the disc from before in again.
    #[test]
    fn a_disc_that_joined_during_a_game_leaves_with_it() {
        let dir = std::path::absolute(crate::test_dir::path("games"))
            .unwrap()
            .join("picked_own");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["home", "game"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let disc = crate::cdrom::iso9660::primary_iso_disc();
        let discs = ["Play.iso", "Tactics.iso", "Extras.iso"].map(|name| dir.join(name));
        for path in &discs {
            std::fs::write(path, &disc).unwrap();
        }
        let mut cpu = Cpu::new(dir.join("home"));
        let kind = crate::disk::DriveKind::CdRom;
        let opts = crate::disk::MountOptions {
            kind,
            ..Default::default()
        };
        cpu.bus.mount_drive(3, &discs[0], opts, false).unwrap();
        cpu.bus
            .insert_disc(3, &discs[1], crate::disk::Picked::Named)
            .unwrap();
        let before = drives_before(&cpu);
        let drives = config::parse("[drives]\nC=game\n", &dir, None).drives;
        assert_eq!(
            mount_profile_drives(&mut cpu, &drives, None, None),
            Vec::<String>::new()
        );
        cpu.bus
            .insert_disc(3, &discs[2], crate::disk::Picked::Named)
            .unwrap();
        cpu.bus.select_image(3, 1).unwrap();
        assert_eq!(restore_drives(&mut cpu, before), Vec::<String>::new());
        let (images, at) = cpu.bus.disk.images(3).unwrap();
        assert_eq!((images.len(), at), (2, 1));
        // And the next game's machine hasn't got it.
        assert_eq!(
            mount_profile_drives(&mut cpu, &drives, None, None),
            Vec::<String>::new()
        );
        assert!(cpu.bus.disk.guard.access(&discs[1]).is_some());
        assert!(cpu.bus.disk.guard.access(&discs[2]).is_none());
    }

    /// A `.dosz` goes over the archive beside it that it names: another
    /// game's, or the player is asked about it.
    #[test]
    fn the_archive_under_a_package_is_asked_about() {
        let dir = crate::test_dir::path("games").join("parents");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let games = dir.join("games");
        let made = |name: &str, parent: &str| {
            let marker = format!("{parent}.parent");
            let files: [(&str, &[u8], bool); 2] =
                [("GAME.EXE", b"MZ", false), (marker.as_str(), b"", false)];
            let archive = dir.join(name);
            std::fs::write(&archive, crate::archive::zip::tests::zip(&files)).unwrap();
            let (id, _, _) = add_package(&games, &archive).unwrap();
            let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
            crate::outside_drives::find(&id, &text, &games, None)
        };
        let files = [("NOTES.TXT", b"notes".as_slice(), false)];
        for name in ["private.zip", "base.dosz"] {
            let archive = crate::archive::zip::tests::zip(&files);
            std::fs::write(dir.join(name), archive).unwrap();
        }
        let asked = made("Over.dosz", "private.zip").unwrap();
        let shown = &asked.drives[0].paths;
        assert!(shown.iter().any(|p| p.contains("private.zip")), "{shown:?}");
        assert_eq!(made("Game.dosz", "base.dosz"), None);
        // One in another folder isn't a parent.
        assert_eq!(crate::archive::parent_marker("D:private.zip.parent"), None);
    }

    /// A package is dropped onto the window while a machine is there: its
    /// own configuration is read with the .dosc and the archives that go
    /// with it.
    #[test]
    fn a_package_is_read_beside_a_machine() {
        let dir = crate::test_dir::path("games").join("dropped");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _machine = Cpu::new(dir.join("home"));
        let games = dir.join("games");
        let write = |name: &str, files: &[(&str, &[u8], bool)]| {
            std::fs::write(dir.join(name), crate::archive::zip::tests::zip(files)).unwrap();
        };
        let conf = |name: &str| format!("[game]\nname={name}\n[autoexec]\nC:\nGAME\n");
        let (one, two) = (conf("With changes"), conf("Over another"));
        let game = ("GAME.EXE", b"MZ".as_slice(), false);
        write("One.dosz", &[game, ("rust-dos.conf", one.as_bytes(), false)]);
        write("One.dosc", &[("SETUP.CFG", b"changed", false)]);
        let parent = ("base.dosz.parent", b"".as_slice(), false);
        write("Two.dosz", &[game, parent, ("rust-dos.conf", two.as_bytes(), false)]);
        write("base.dosz", &[("DATA.BIN", b"data", false)]);
        for (package, file, name) in [
            ("One.dosz", "SETUP.CFG", "With changes"),
            ("Two.dosz", "DATA.BIN", "Over another"),
        ] {
            let package = dir.join(package);
            let member = crate::archive::read_member(&package.join(file));
            assert!(matches!(member, Some(Ok(_))), "{member:?}");
            let (id, title, warnings) = add_package(&games, &package).unwrap();
            assert_eq!((title.as_str(), warnings.len()), (name, 0), "{warnings:?}");
            let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
            assert_eq!(crate::outside_drives::find(&id, &text, &games, None), None);
            let ready = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
            assert!(ready.autoexec.iter().any(|line| line == "GAME"), "{text}");
            assert_eq!(ready.drives.len(), 1);
        }
    }

    /// Importing a package or a DOSBox configuration, and asking about it,
    /// doesn't look at what it names on another computer.
    #[cfg(windows)]
    #[test]
    fn an_import_stays_off_shares() {
        let dir = crate::test_dir::path("games").join("shares");
        let _ = std::fs::remove_dir_all(&dir);
        let games = dir.join("games");
        let share = r"\\rust-dos.invalid\share";
        let own = format!(
            "[game]\nname=A\nmanual={share}\\m.pdf\n[sound]\nsoundfont={share}\\x.sf2\n\
             [drives]\nD={share}\nE={share}\\*.iso\nF=//rust-dos.invalid/share/a.iso b.iso\n"
        );
        let dosbox = format!(
            "[mt32]\nromdir={share}\n[autoexec]\nmount d {share}\nimgmount e {share}\\*.iso\n\
             boot {share}\\a.img\nc:\n"
        );
        for (name, file, text) in [("a", "rust-dos.conf", &own), ("b", "dosbox.conf", &dosbox)] {
            let folder = dir.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("GAME.EXE"), b"MZ").unwrap();
            std::fs::write(folder.join(file), text).unwrap();
            let before = hostfs::SHARE_CALLS.get();
            let (id, _, _) = import(&games, &folder, None).unwrap();
            let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
            crate::outside_drives::find(&id, &text, &games, None).unwrap();
            let _ = prepare(&id, &Settings::default(), &text, &games, None);
            assert_eq!(hostfs::SHARE_CALLS.get(), before, "{text}");
        }
    }

    /// The configuration of a game in a collection is apart from the game.
    #[test]
    fn an_import_may_use_its_collection() {
        let dir = crate::test_dir::path("games").join("collection");
        let conf = dir.join("eXoDOS/!dos/1990/Game");
        std::fs::create_dir_all(&conf).unwrap();
        assert_eq!(import_root(&conf), dir.join("eXoDOS"));
        // DOSBox runs in the folder over it, where its MT-32 ROMs are.
        let conf = dir.join("eXo/eXoDOS/!dos/Game");
        std::fs::create_dir_all(&conf).unwrap();
        assert_eq!(import_root(&conf), dir.join("eXo"));
        let other = dir.join("Downloads/!dos/Game");
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(import_root(&other), other);
    }

    /// A profile that starts the same program from the same drives is
    /// the one a program added again gets, its drives however written
    /// (`~/` or the full path); another C: or program isn't.
    #[test]
    fn the_same_launch_is_found_among_the_profiles() {
        let new = "[game]\nname=G\n\n[drives]\nC=~/c\nD=~/d.iso cdrom\n\n\
                   [launch]\ngame=D:\\G.EXE\n";
        let entry = |id: &str| GameEntry {
            id: id.into(),
            name: "G".into(),
            command: String::new(),
        };
        let profile = |id: &str, text: &str| (entry(id), text.to_string());
        let profiles = [
            profile("other-c", &new.replace("~/c", "~/other")),
            profile("other-game", &new.replace("G.EXE", "H.EXE")),
            profile(
                "same",
                &format!(
                    "# mine\n{}\n[emulator]\nscale=2\n",
                    new.replace("C=~/c", "c = /home/u/c")
                ),
            ),
        ];
        let (dir, home) = (Path::new("/games"), Some(Path::new("/home/u")));
        assert_eq!(
            same_launch(&profiles, new, dir, home).map(|e| e.id.as_str()),
            Some("same")
        );
        assert_eq!(same_launch(&profiles[..2], new, dir, home), None);
        // The player had its installer and a patch added.
        let set_up = "[launch]\ninstaller=D:\\SETUP.EXE\npatch=D:\\P.EXE\n";
        let set_up = [profile("set-up", &new.replace("[launch]\n", set_up))];
        assert_eq!(
            same_launch(&set_up, new, dir, home).map(|e| e.id.as_str()),
            Some("set-up")
        );
    }

    /// A profile made for a program a setup installed: `windows=builtin` in
    /// place of a `builtin_windows` line, its drives, and its `[launch]`;
    /// it reads back with them.
    #[test]
    fn a_launch_profile_has_its_drives_and_launch() {
        let base = Settings::default();
        let current = Settings {
            win32: config::Win32Mode::On,
            ..Settings::default()
        };
        let spec = |drive, path: &str| MountSpec {
            drive,
            path: PathBuf::from(path),
            opts: crate::disk::MountOptions::default(),
        };
        let drives = [
            (2, Some(spec(2, "/games/c"))),
            (3, Some(spec(3, "/games/d"))),
        ];
        let launch = crate::launch::Launch {
            game: "D:\\GAME\\GAME.EXE".into(),
            folder: Some("D:\\".into()),
            ..Default::default()
        };
        let text = launch_profile_text("A Game", &base, &current, &drives, None, &launch).unwrap();
        assert!(
            text.starts_with(&format!(
                "{PROFILE_NOTE}[game]\nname=A Game\nwindows=builtin\n"
            )),
            "{}",
            text
        );
        assert!(!text.contains("builtin_windows="), "{}", text);
        assert!(
            text.contains("[launch]\ngame=D:\\GAME\\GAME.EXE\nfolder=D:\\\n"),
            "{}",
            text
        );
        let prepared = prepare("a-game", &base, &text, Path::new("/games"), None).unwrap();
        assert_eq!(prepared.settings.win32, config::Win32Mode::On, "windows=builtin turns it on");
        assert!(prepared.settings.memory_mb() >= 64, "and gives it memory for Windows games");
        let letters: Vec<u8> = prepared.drives.iter().map(|d| d.drive).collect();
        assert_eq!(letters, [2, 3]);
        assert!(launch_profile_text(" ", &base, &current, &drives, None, &launch).is_err());
        // The title of a shortcut, and a path, stay on their lines.
        let title = "A\n[drives]\nE=/other";
        let text = launch_profile_text(title, &base, &current, &drives, None, &launch).unwrap();
        let text = set_parents(&text, &[PathBuf::from("/a\n[drives]\nF=/other")]);
        let read = config::parse(&text, Path::new("/games"), None);
        let letters: Vec<u8> = read.drives.iter().map(|d| d.drive).collect();
        assert_eq!(letters, [2, 3], "{text}");
    }

    fn keen() -> NewGame {
        NewGame {
            name: "Commander Keen 4".into(),
            directory: "C:\\KEEN4".into(),
            command: "KEEN4E".into(),
            ..NewGame::default()
        }
    }

    /// `text` without its `uuid=` line, which is new each time.
    fn without_uuid(text: &str) -> String {
        text.lines()
            .filter(|l| !l.starts_with("uuid="))
            .map(|l| format!("{}\n", l))
            .collect()
    }

    #[test]
    fn profile_text_holds_only_the_differences_and_the_commands() {
        let base = Settings::default();
        let current = Settings { cycles: CpuSpeed::Fixed(10000), ems: false, ..Settings::default() };
        let text = profile_text(&keen(), &base, &current, &[], None).unwrap();
        assert_eq!(
            without_uuid(&text),
            format!(
                "{PROFILE_NOTE}[game]\nname=Commander Keen 4\noverlay=true\n\n\
                 [emulator]\ncycles=10000\nems=false\n\n\
                 [autoexec]\nC:\nCD \\KEEN4\nKEEN4E\n"
            )
        );
        let config = config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(entry("keen4", &text), GameEntry { id: "keen4".into(), name: "Commander Keen 4".into(), command: "KEEN4E".into() });

        // In the root of D:, the same settings.
        let root = NewGame { directory: "d:\\".into(), ..keen() };
        let text = profile_text(&root, &base, &base, &[], None).unwrap();
        assert_eq!(
            without_uuid(&text),
            format!(
                "{PROFILE_NOTE}[game]\nname=Commander Keen 4\noverlay=true\n\n\
                 [autoexec]\nD:\nKEEN4E\n"
            )
        );
        assert!(profile_text(&NewGame { name: " ".into(), ..keen() }, &base, &base, &[], None).is_err());
        assert!(profile_text(&NewGame { command: "".into(), ..keen() }, &base, &base, &[], None).is_err());
    }

    /// A game folder given with `-d` is C: from the start, so it isn't a
    /// drive change; nor is one in the configuration, or saved with F2.
    /// The profile still gets C:, the drive of its directory and the CDs,
    /// as mounted now, and the changed drives as they are, or it would
    /// start without its game.
    #[test]
    fn a_new_profile_has_the_drives_its_game_is_on_even_if_unchanged() {
        use crate::disk::{DriveKind, MountOptions};
        let root = std::env::temp_dir();
        let spec = |drive, path: PathBuf, kind| MountSpec {
            drive,
            path,
            opts: MountOptions { kind, ..Default::default() },
        };
        let mounted = std::collections::BTreeMap::from([
            (2, spec(2, root.join("keen"), DriveKind::HardDisk)),
            (3, spec(3, root.join("keen.iso"), DriveKind::CdRom)),
            (4, spec(4, root.join("tools"), DriveKind::HardDisk)),
            (5, spec(5, PathBuf::from("rel"), DriveKind::HardDisk)),
        ]);
        let keep_for = |new: &NewGame, current| {
            let cds = [3u8];
            std::iter::once(2u8).chain(Some(directory_drive(new, current))).chain(cds)
        };

        // Nothing changed since the start: C: and the CD, not E:.
        let drives = profile_drives(Vec::new(), &mounted, keep_for(&keen(), 4));
        let text = profile_text(&keen(), &Settings::default(), &Settings::default(), &drives, None)
            .unwrap();
        let config = config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let have: Vec<(u8, PathBuf)> =
            config.drives.iter().map(|s| (s.drive, s.path.clone())).collect();
        assert_eq!(have, [(2, root.join("keen")), (3, root.join("keen.iso"))], "{}", text);

        // A directory with no drive is on the drive at the prompt (F:);
        // a changed drive (E: unmounted) goes in as it is; a relative
        // folder gets its full path.
        let new = NewGame { directory: "\\KEEN4".into(), ..keen() };
        let drives = profile_drives(vec![(4, None)], &mounted, keep_for(&new, 5));
        let letters: Vec<u8> = drives.iter().map(|(d, _)| *d).collect();
        assert_eq!(letters, [4, 2, 5, 3]);
        let f = drives[2].1.as_ref().unwrap();
        assert!(f.path.is_absolute() && f.path.ends_with("rel"), "{:?}", f.path);
        assert_eq!(directory_drive(&NewGame { directory: "d:\\".into(), ..keen() }, 2), 3);
        // Its commands change to that drive, which may not be the one at
        // the prompt when the game starts.
        assert_eq!(commands(&with_drive(&new, 5)), ["F:", "CD \\KEEN4", "KEEN4E"]);
        assert_eq!(with_drive(&keen(), 5), keen());
    }

    #[test]
    fn a_profile_tells_the_almanac_of_its_game_and_has_a_uuid_of_its_own() {
        let base = Settings::default();
        let new = NewGame {
            year: " 1991 ".into(),
            publisher: "Apogee".into(),
            notes: "Needs  EMS".into(),
            ..keen()
        };
        let text = profile_text(&new, &base, &base, &[], None).unwrap();
        let config = config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.game_year, Some(1991));
        assert_eq!(config.game_publisher.as_deref(), Some("Apogee"));
        assert_eq!(config.game_notes.as_deref(), Some("Needs EMS"));
        let uuid = config.game_uuid.expect("a new profile has a uuid");
        assert!(valid_uuid(&uuid) && uuid.as_bytes()[14] == b'4', "{}", uuid);
        let other = profile_text(&keen(), &base, &base, &[], None).unwrap();
        assert_ne!(
            config::parse(&other, Path::new("/"), None)
                .game_uuid
                .as_deref(),
            Some(uuid.as_str())
        );
        let bad = NewGame {
            year: "nineties".into(),
            ..keen()
        };
        assert!(profile_text(&bad, &base, &base, &[], None).is_err());

        // A profile without one gets one; one with one keeps it.
        let old = "[game]\nname=Keen\noverlay=true\n\n[autoexec]\nKEEN4E\n";
        let given = with_uuid(old);
        let uuid = config::parse(&given, Path::new("/"), None)
            .game_uuid
            .unwrap();
        assert!(
            given.starts_with("[game]\nname=Keen\noverlay=true\nuuid="),
            "{}",
            given
        );
        assert_eq!(with_uuid(&given), given);
        assert!(valid_uuid(&uuid));
        let warned = config::parse("[game]\nuuid=nope\nyear=93\n", Path::new("/"), None);
        assert_eq!(warned.warnings.len(), 2, "{:?}", warned.warnings);
    }

    #[test]
    fn a_linked_launcher_supplies_settings_but_never_commands_or_drives() {
        let file = crate::test_dir::path("launcher.conf");
        std::fs::write(
            &file,
            "[emulator]\nscale=2\ncycles=3000\n[drives]\nC=setup\n[autoexec]\nINSTALL\n",
        )
        .unwrap();
        let profile = "[game]\nlauncher=launcher.conf\n[emulator]\ncycles=9000\n[autoexec]\nPLAY\n";
        let prepared = prepare_with_launcher(
            "game",
            &Settings::default(),
            profile,
            file.parent().unwrap(),
            None,
            Some(&|s| {
                s.fullscreen = true;
                Ok(())
            }),
        )
        .unwrap();
        assert_eq!(prepared.launcher, Some(file));
        assert_eq!(prepared.settings.scale, 2);
        assert!(prepared.settings.fullscreen);
        assert_eq!(prepared.settings.cycles, CpuSpeed::Fixed(9000));
        assert!(prepared.drives.is_empty());
        assert_eq!(prepared.autoexec, ["PLAY"]);
    }

    /// As in the main configuration, which a launcher's file stands in for
    /// (`Config::as_main`).
    #[test]
    fn a_launcher_1_11_0_wrote_whole_chooses_none_of_its_defaults() {
        let file = crate::test_dir::path("whole-launcher.conf");
        std::fs::write(&file, include_str!("config/whole-1.11.0.conf")).unwrap();
        let profile = "[game]\nlauncher=whole-launcher.conf\n[emulator]\nfpu=exact\n[autoexec]\nPLAY\n";
        let (base, dir) = (Settings::default(), file.parent().unwrap());
        let prepared =
            prepare_with_launcher("game", &base, profile, dir, None, Some(&|_| Ok(()))).unwrap();
        assert!(prepared.settings.follows_default(&[("emulator", "cycles"), ("emulator", "core")]));
        assert!(!prepared.settings.follows_default(&[("emulator", "fpu")]));
    }

    #[test]
    fn a_profile_is_layered_over_the_base() {
        let base = Settings { scale: 3, cycles: CpuSpeed::Fixed(3000), ..Settings::default() };
        let text = "[game]\nname=Stunts\n[emulator]\ncycles=20000\n[drives]\nD=/games/stunts\n[autoexec]\nD:\nSTUNTS\n";
        let prepared = prepare("stunts", &base, text, Path::new("/cfg/games"), None).unwrap();
        assert_eq!(prepared.name, "Stunts");
        assert_eq!(prepared.settings.cycles, CpuSpeed::Fixed(20000));
        assert_eq!(prepared.settings.scale, 3, "the base's settings stay");
        assert_eq!(prepared.drives[0].path, PathBuf::from("/games/stunts"));
        assert_eq!(prepared.autoexec, ["D:", "STUNTS"]);
        assert!(prepare("empty", &base, "[game]\nname=Empty\n", Path::new("/"), None).is_err());
    }

    /// A game that has the almanac's settings runs on the default machine
    /// where neither they nor the profile name another, and nothing of that
    /// is written.
    #[test]
    fn a_game_with_the_almanacs_settings_leaves_the_base_s_machine() {
        let own = "[emulator]\nmachine=tandy\ncpu=386\nmemsize=8\nems=false\n";
        let base = Settings::from_config(&config::parse(own, Path::new("/cfg"), None));
        let start = "\n[autoexec]\nKEEN4\n";
        let note = "[almanac]\nentry=keen-4\nemulator.cycles=3000\n";
        let machine = |profile: &str| {
            let text = format!("{profile}{start}");
            let s = prepare("keen4", &base, &text, Path::new("/cfg/games"), None).unwrap().settings;
            (s.machine, s.cpu, s.memsize, s.ems)
        };
        use crate::cpu::CpuModel::I386;
        use crate::video::adapter::Adapter::{Svga, Tandy};
        let own = "[emulator]\ncycles=3000\n";
        assert_eq!(machine(own), (Tandy, Some(I386), Some(8), false));
        assert_eq!(machine(&format!("{own}{note}")), (Svga, None, None, false));
        // A Windows game without reports still has a recommendation.
        let unreported = format!("{own}{note}source={}\n", crate::almanac::UNREPORTED);
        assert_eq!(machine(&unreported), (Tandy, Some(I386), Some(8), false));
        let tandy = format!("{own}machine=tandy\nmemsize=8\n{note}");
        assert_eq!(machine(&tandy), (Tandy, None, Some(8), false));
    }

    /// Each of the profile's own `[touch]` settings goes before the
    /// almanac's, and one that isn't known is a message.
    #[test]
    fn a_game_s_own_touch_settings_go_before_the_almanacs() {
        let touch = |sections: &str| {
            let text = format!("[game]\nname=Doom\n{sections}[autoexec]\nDOOM\n");
            let base = Settings::default();
            let made = prepare("doom", &base, &text, Path::new("/cfg/games"), None).unwrap();
            (made.touch.lines(), made.warnings.len())
        };
        let almanacs = "[almanac]\nentry=doom\ntouch.direct_touch=on\ntouch.touch_hold=right\n";
        let taken = vec![("direct_touch", "on"), ("touch_hold", "right")];
        assert_eq!(touch(almanacs), (taken.clone(), 0));
        let mixed = vec![("direct_touch", "hidden"), ("touch_hold", "right")];
        let own = format!("{almanacs}[touch]\ndirect_touch=hidden\n");
        assert_eq!(touch(&own), (mixed, 0));
        let newer = format!("{almanacs}[touch]\nscroll=two\ntouch_hold=middle\n");
        assert_eq!(touch(&newer), (taken, 2));
        assert_eq!(touch(""), (vec![], 0));
    }

    /// The gamepad plays what the profile's own `[gamepad]` says, else the
    /// almanac's mapping that the player took, never a mix of the two.
    #[test]
    fn a_game_s_own_gamepad_mapping_goes_before_the_almanacs() {
        let pad = |sections: &str| {
            let text = format!("[game]\nname=Doom\n{sections}[autoexec]\nDOOM\n");
            let base = Settings::default();
            let made = prepare("doom", &base, &text, Path::new("/cfg/games"), None).unwrap();
            (made.pad, made.warnings.len())
        };
        let line = |key: &str, value: &str| vec![(key.to_string(), value.to_string())];
        let note = "[almanac]\nentry=doom\ngamepad.b=ctrl Fire\n";
        assert_eq!(pad(note), (line("b", "ctrl Fire"), 0));
        assert_eq!(
            pad(&format!("[gamepad]\nx=space\n{note}")),
            (line("x", "space"), 0)
        );
        // Somebody edited it into something the almanac never sends.
        let (lines, warnings) = pad(&note.replace("ctrl", "quit"));
        assert_eq!((lines.len(), warnings), (0, 1));
    }

    /// The upscaler is a setting of its own, however the configuration
    /// spells it: a profile's look goes with it, before and after the
    /// settings window has rewritten an old `shader=xbrz` line.
    #[test]
    fn a_profile_s_crt_look_goes_with_the_base_s_upscaler() {
        use crate::video::shader::{Shader, Upscaler};
        let looks = |base: &str, own: &str| {
            let base = format!("[emulator]\n{base}\n");
            let base = Settings::from_config(&config::parse(&base, Path::new("/cfg"), None));
            let text = format!("[game]\nname=Game\n[emulator]\n{own}\n[autoexec]\nGAME\n");
            let prepared = prepare("game", &base, &text, Path::new("/cfg/games"), None).unwrap();
            (prepared.settings.upscaler, prepared.settings.shader)
        };
        for base in ["shader=xbrz", "upscaler=xbrz"] {
            assert_eq!(looks(base, "shader=crt"), (Upscaler::Xbrz, Shader::Crt), "{base}");
            let off = looks(base, "shader=crt\nupscaler=none");
            assert_eq!(off, (Upscaler::None, Shader::Crt), "{base}");
        }
        // The old spelling in a profile is xBRZ without a look, as ever.
        assert_eq!(looks("shader=crt", "shader=xbrz"), (Upscaler::Xbrz, Shader::None));
    }

    /// A launch that took the profile's `[phonebook]` alone would leave
    /// the modem without the configuration file's numbers while the game
    /// plays.
    #[test]
    fn a_profile_keeps_the_base_s_phonebook_after_its_own() {
        let base = "[phonebook]\n555-0199 = base.example\n555-0198 = other.example\n";
        let base = Settings::from_config(&config::parse(base, Path::new("/cfg"), None));
        let addresses = |text: &str| -> Vec<String> {
            let prepared = prepare("bbs", &base, text, Path::new("/cfg/games"), None).unwrap();
            prepared.settings.serial.phonebook.into_iter().map(|e| e.address).collect()
        };
        let plain = "[game]\nname=BBS\n[autoexec]\nTERM\n";
        assert_eq!(addresses(plain), ["base.example:23", "other.example:23"]);
        let own = format!("[phonebook]\n555-0199 = own.example\n{plain}");
        assert_eq!(addresses(&own), ["own.example:23", "base.example:23", "other.example:23"]);
    }

    #[test]
    fn a_profile_gets_the_hash_retroachievements_knows_it_by() {
        let text = "[game]\nname=Keen\n\n[autoexec]\nKEEN4E\n";
        let with = set_achievements(text, "abc");
        assert_eq!(with, "[game]\nname=Keen\nachievements=abc\n\n[autoexec]\nKEEN4E\n");
        assert_eq!(set_achievements(&with, "def"), "[game]\nname=Keen\nachievements=def\n\n[autoexec]\nKEEN4E\n");
        assert_eq!(set_achievements("[autoexec]\nX\n", "abc"), "[game]\nachievements=abc\n\n[autoexec]\nX\n");
        let two = add_manual(&add_manual(text, "a.pdf"), "b.png|Map");
        assert_eq!(two, "[game]\nname=Keen\nmanual=a.pdf\nmanual=b.png|Map\n\n[autoexec]\nKEEN4E\n");
        let prepared = prepare("keen", &Settings::default(), &with, Path::new("/"), None).unwrap();
        assert_eq!(prepared.achievements.as_deref(), Some("abc"));
    }

    #[test]
    fn slugs_are_file_names_and_unique() {
        assert_eq!(slug("Commander Keen 4: Secret of the Oracle", &[]), "commander-keen-4-secret-of-the-o");
        assert_eq!(slug("  Stunts  ", &[]), "stunts");
        assert_eq!(slug("Stunts", &["stunts".into(), "stunts-2".into()]), "stunts-3");
        assert_eq!(slug("???", &[]), "game");
    }

    #[test]
    fn games_are_found_by_id_or_name() {
        let games = vec![entry("keen4", "[game]\nname=Commander Keen 4\n[autoexec]\nKEEN4E\n")];
        assert_eq!(find(&games, "KEEN4").map(|g| g.name.as_str()), Some("Commander Keen 4"));
        assert_eq!(find(&games, "commander keen 4").map(|g| g.id.as_str()), Some("keen4"));
        assert!(find(&games, "doom").is_none());
    }

    /// A package without a configuration: its automount folder's drives,
    /// and the system it is to run in, as the Boot OS core option asks.
    #[test]
    fn a_package_s_automount_folder_and_system_go_in_its_profile() {
        let dir = std::path::PathBuf::from("target/test_games_automount");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("os")).unwrap();
        let archive = dir.join("Quest.dosz");
        let data = crate::archive::zip::tests::zip(&[("QUEST.EXE", b"MZ", false), ("automount/d.iso", b"", false), ("automount/d1.iso", b"", false)]);
        std::fs::write(&archive, data).unwrap();
        let games = dir.join("games");
        let (id, _, warnings) = add_package(&games, &archive).unwrap();
        assert!(warnings.is_empty(), "{:?}", warnings);
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        let archive = crate::hostfs::canonicalize_plain(&archive).unwrap();
        let d = prepared.drives.iter().find(|d| d.drive == 3).unwrap();
        assert_eq!(d.path, archive.join("automount/d.iso"));
        assert_eq!(d.opts.more_images, [archive.join("automount/d1.iso")]);
        assert_eq!(prepared.autoexec, ["C:", "QUEST.EXE"]);
        // In a system of files, which is C:; the package is the letter
        // after the disc's.
        std::fs::create_dir_all(dir.join("os/AutoDos")).unwrap();
        crate::os_images::add_search_dir(std::fs::canonicalize(dir.join("os")).unwrap());
        let (again, _, _) = add_package_in(&games, &archive, Some("autodos")).unwrap();
        assert_eq!(again, id, "made again under its id");
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        assert!(text.contains("\nos=autodos\n"), "{}", text);
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!(prepared.drives.iter().find(|d| d.drive == 4).unwrap().path, archive);
        assert_eq!(prepared.autoexec, ["E:", "QUEST.EXE"]);
        // One rust-dos at a time plays it.
        let mut first = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        overlay_drives(&mut first, &id, &saves_dir(&games)).unwrap();
        assert!(first.saves_lock.is_some());
        let mut second = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert!(overlay_drives(&mut second, &id, &saves_dir(&games)).unwrap_err().contains("played already"));
        drop(first);
        overlay_drives(&mut second, &id, &saves_dir(&games)).unwrap();
    }

    /// An archive of nothing but its disc in a system of its own: the
    /// system is C:, and the archive's drive is the disc, once.
    #[test]
    fn a_disc_s_archive_in_a_system_is_in_one_drive() {
        let dir = std::path::PathBuf::from("target/test_games_disc_in_system");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("os/DiscDos")).unwrap();
        crate::os_images::add_search_dir(std::fs::canonicalize(dir.join("os")).unwrap());
        let archive = dir.join("Disc.zip");
        let files: &[(&str, &[u8], bool)] = &[("QUEST.ISO", b"", false)];
        std::fs::write(&archive, crate::archive::zip::tests::zip(files)).unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package_in(&games, &archive, Some("discdos")).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        let archive = crate::hostfs::canonicalize_plain(&archive).unwrap();
        let of_archive = prepared.drives.iter().filter(|d| d.path.starts_with(&archive));
        let found: Vec<_> = of_archive.map(|d| (d.drive, d.path.clone())).collect();
        assert_eq!(found, [(3, archive)], "{:?}", prepared.drives);
    }

    /// Only the disc that a package gets because it is C: makes its profile
    /// again: any other package's played before, and a profile made again
    /// loses what the player changed in it.
    #[test]
    fn a_disc_counts_for_a_package_as_c_only_where_it_is_picked() {
        let dir = crate::test_dir::path("games-disc-counts");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("os/CountDos")).unwrap();
        crate::os_images::add_search_dir(std::fs::canonicalize(dir.join("os")).unwrap());
        let disc: (&str, &[u8], bool) = ("CD/QUEST.ISO", b"", false);
        let package = |name: &str, beside: &[(&str, &[u8], bool)]| {
            let archive = dir.join(name);
            let files = [&[disc][..], beside].concat();
            std::fs::write(&archive, crate::archive::zip::tests::zip(&files)).unwrap();
            crate::hostfs::canonicalize_plain(&archive).unwrap()
        };
        let counts = |archive: &Path| !SourceParts::of(archive, true).as_c.is_empty();
        assert!(counts(&package("Disc.zip", &[])));
        // A system that isn't there leaves the package C:.
        for (name, conf) in [
            ("Named.zip", &b"[game]\nname=Quest\n"[..]),
            ("Absent.zip", &b"[game]\nos=nosuchdos\n"[..]),
        ] {
            assert!(
                counts(&package(name, &[("rust-dos.conf", conf, false)])),
                "{name}"
            );
        }
        let others: [(&str, &str, &[u8]); 7] = [
            ("Drives.zip", "rust-dos.conf", b"[drives]\nD=CD/QUEST.ISO\n"),
            (
                "Mounts.zip",
                "rust-dos.conf",
                b"[autoexec]\nIMGMOUNT D CD\\QUEST.ISO -t iso\n",
            ),
            ("System.zip", "rust-dos.conf", b"[game]\nos=countdos\n"),
            ("Dosbox.zip", "dosbox.conf", b"[autoexec]\nDIR\n"),
            ("Yml.dosz", "DOS.YML", b"run_mount: CD/QUEST.ISO\n"),
            ("Automount.zip", "automount/e.iso", b""),
            ("Two.zip", "CD2/QUEST2.ISO", b""),
        ];
        for (name, file, data) in others {
            assert!(!counts(&package(name, &[(file, data, false)])), "{name}");
        }

        // A profile that 1.11.0 made, which wasn't looked at yet, is still
        // known for its package's, and keeps its drive.
        let archive = package("Old.zip", &[("SAVE.IMG", b"data", false)]);
        let parts = SourceParts::of(&archive, true);
        assert!(!parts.as_c.is_empty());
        let before = SourceParts {
            as_c: Vec::new(),
            ..parts
        }
        .hash(IMPORT_VERSION - 1, None);
        let old = format!(
            "[game]\nsource={before}\n[drives]\nC=\"{}\"\n[autoexec]\nC:\n",
            archive.display()
        );
        let games = dir.join("games");
        let prepared = prepare("old", &Settings::default(), &old, &games, None).unwrap();
        assert_eq!(prepared.drives.len(), 1, "{:?}", prepared.warnings);
    }

    /// A package whose configuration names no drives and whose automount
    /// folder has none gets its one loose disc image in a drive; a game's
    /// data files with image extensions stay files. An empty [drives]
    /// keeps the image a file, and several images mount none.
    #[test]
    fn a_package_s_one_loose_disc_image_goes_in_a_drive() {
        let dir = std::path::PathBuf::from("target/test_games_loose_image");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let games = dir.join("games");
        let profile = |name: &str, files: &[(&str, &[u8], bool)]| {
            let archive = dir.join(name);
            std::fs::write(&archive, crate::archive::zip::tests::zip(files)).unwrap();
            let (id, _, warnings) = add_package(&games, &archive).unwrap();
            let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
            let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
            let archive = crate::hostfs::canonicalize_plain(&archive).unwrap();
            (prepared, warnings, archive)
        };
        let game: Vec<(&str, &[u8], bool)> = vec![
            ("QUEST.EXE", b"MZ", false),
            ("DATA.BIN", b"data", false),
            ("MAPS.IMG", b"maps", false),
            ("CD/QUEST.CUE", b"FILE \"QUEST.BIN\" BINARY\r\n", false),
            ("CD/QUEST.BIN", b"", false),
        ];
        let (prepared, warnings, archive) = profile("Quest.zip", &game);
        let d = prepared.drives.iter().find(|d| d.drive == 3).expect("D: is mounted");
        assert_eq!(d.path, archive.join("CD/QUEST.CUE"));
        assert_eq!(d.opts.kind, crate::disk::DriveKind::CdRom);
        assert_eq!(prepared.drives.len(), 2, "C: and D: only: {:?}", prepared.drives);
        assert_eq!(prepared.autoexec, ["C:", "QUEST.EXE"]);
        assert!(warnings.iter().any(|w| w.starts_with("CD/QUEST.CUE is in drive D:")), "{warnings:?}");

        // An empty [drives] keeps it a file on C:.
        let mut kept = game.clone();
        kept.push(("rust-dos.conf", b"[drives]\n", false));
        let (prepared, warnings, _) = profile("Kept.zip", &kept);
        assert_eq!(prepared.drives.len(), 1, "{:?}", prepared.drives);
        assert!(warnings.is_empty(), "{warnings:?}");

        // The automount folder decides over it.
        let mut auto = game.clone();
        auto.push(("automount/e.iso", b"", false));
        let (prepared, _, archive) = profile("Auto.zip", &auto);
        assert!(prepared.drives.iter().all(|d| d.drive != 3), "{:?}", prepared.drives);
        let e = prepared.drives.iter().find(|d| d.drive == 4).expect("E: is mounted");
        assert_eq!(e.path, archive.join("automount/e.iso"));

        // Two discs: none, and a warning that names them.
        let mut two = game.clone();
        two.push(("CD2/QUEST2.CUE", b"FILE \"QUEST2.BIN\" BINARY\r\n", false));
        let (prepared, warnings, _) = profile("Two.zip", &two);
        assert_eq!(prepared.drives.len(), 1, "{:?}", prepared.drives);
        assert!(warnings.iter().any(|w| w.contains("(CD/QUEST.CUE, CD2/QUEST2.CUE)")), "{warnings:?}");

        // One rip's CUE and CCD are one disc; a Mac's metadata isn't one.
        let mut rip = game.clone();
        rip.push(("CD/QUEST.CCD", b"[CloneCD]", false));
        rip.push(("__MACOSX/CD/._QUEST.CUE", b"mac", false));
        let (prepared, _, archive) = profile("Rip.zip", &rip);
        let d = prepared.drives.iter().find(|d| d.drive == 3).expect("D: is mounted");
        assert_eq!(d.path, archive.join("CD/QUEST.CUE"));

        // Commands that mount drives themselves keep their letters, and an
        // empty [drives] after a byte-order mark counts.
        for (name, conf) in [
            ("Mounts.zip", &b"[autoexec]\nIMGMOUNT D CD\\QUEST.CUE -t iso\nQUEST\n"[..]),
            ("Bom.zip", &b"\xEF\xBB\xBF[drives]\n"[..]),
        ] {
            let mut own = game.clone();
            own.push(("rust-dos.conf", conf, false));
            let (prepared, warnings, _) = profile(name, &own);
            assert_eq!(prepared.drives.len(), 1, "{name}: {:?}", prepared.drives);
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
        }

        // An archive of nothing but its disc: C: can't be a CD-ROM drive,
        // so the archive's files are C: and the disc is in D:.
        let disc: Vec<(&str, &[u8], bool)> =
            vec![("QUEST.CUE", b"FILE \"QUEST.BIN\" BINARY\r\n", false), ("QUEST.BIN", b"", false)];
        let (prepared, warnings, archive) = profile("Disc.zip", &disc);
        let d = prepared.drives.iter().find(|d| d.drive == 3).expect("D: is mounted");
        assert_eq!(d.path, archive.join("QUEST.CUE"));
        assert!(warnings.iter().any(|w| w.starts_with("QUEST.CUE is in drive D:")), "{warnings:?}");

        // One of a hard disk image is that disk as C: already.
        let (prepared, warnings, _) = profile("Hard.zip", &[("WIN.VHD", b"", false)]);
        assert_eq!(prepared.drives.len(), 1, "{:?}", prepared.drives);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_zipped_game_gets_a_profile_with_the_archive_as_c() {
        let dir = std::path::PathBuf::from("target/test_games_archive");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("Commander Keen.zip");
        let data = crate::archive::zip::tests::zip(&[("KEEN/KEEN4E.EXE", b"MZ", true), ("KEEN/SETUP.EXE", b"MZ", false)]);
        std::fs::write(&archive, data).unwrap();
        let games = dir.join("games");
        let (id, name, _) = add_package(&games, &archive).unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("commander-keen", "Commander Keen"));
        let text = std::fs::read_to_string(games.join("commander-keen.conf")).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        // RetroAchievements knows it by the archive's hash.
        let hash = crate::achievements::hash::hash_archive(&archive).unwrap();
        assert_eq!(prepared.achievements.as_deref(), Some(hash.as_str()));
        assert_eq!(achievements_hash(&hash.to_uppercase(), &games, None).unwrap(), hash);
        assert_eq!(achievements_hash("../Commander Keen.zip", &games, None).unwrap(), hash);
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        let archive = crate::hostfs::canonicalize_plain(&archive).unwrap();
        assert_eq!(prepared.drives[0].path, archive, "C: is the archive");
        assert_eq!(prepared.autoexec, ["C:", "KEEN4E.EXE"]);
        // Its changes go to its saves.
        let mut prepared = prepared;
        assert!(prepared.overlay);
        overlay_drives(&mut prepared, &id, &saves_dir(&games)).unwrap();
        let saves = dir.join("saves/commander-keen");
        assert_eq!(prepared.drives[0].opts.overlay.as_deref(), Some(saves.join("C").as_path()));
        std::fs::create_dir_all(saves.join("C")).unwrap();
        reset(&saves_dir(&games), &id).unwrap();
        assert!(!saves.exists());
        reset(&saves_dir(&games), &id).unwrap();
        // Again: the same profile.
        assert_eq!(add_package(&games, &dir.join("Commander Keen.zip")).unwrap().0, "commander-keen");
        assert_eq!(list(&games).len(), 1);
    }

    #[test]
    fn a_package_made_for_dosbox_gets_its_settings_and_commands() {
        let dir = std::path::PathBuf::from("target/test_games_dosbox_package");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conf: &[u8] = b"[sdl]\nfullscreen=true\n[cpu]\ncycles=fixed 8000\n[sblaster]\nsbtype=sbpro1\nirq=4\n[autoexec]\nmount c game\nc:\nloadfix game.exe\nexit\n";
        let data = crate::archive::zip::tests::zip(&[("DOSBOX.CONF", conf, false), ("GAME/GAME.EXE", b"MZ", false), ("GAME/SETUP.EXE", b"MZ", false)]);
        std::fs::write(dir.join("Game.zip"), data).unwrap();
        let games = dir.join("games");
        let (id, name, warnings) = add_package(&games, &dir.join("Game.zip")).unwrap();
        assert_eq!(name, "Game");
        assert!(warnings.iter().any(|w| w.starts_with("irq=4")), "{:?}", warnings);
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}\n{}", prepared.warnings, text);
        assert_eq!(prepared.settings.cycles, crate::timer::CpuSpeed::Fixed(8000));
        assert_eq!(prepared.settings.sound.sb.model, crate::sb::SbModel::SbPro1);
        let archive = crate::hostfs::canonicalize_plain(dir.join("Game.zip")).unwrap();
        assert_eq!(prepared.drives.len(), 1);
        assert_eq!(prepared.drives[0].path, archive.join("game"));
        assert_eq!(prepared.autoexec, ["c:", "game.exe"]);
        assert!(prepared.overlay);

        // GAME.conf beside GAME.zip, with C: the zip.
        let data = crate::archive::zip::tests::zip(&[("RUN.BAT", b"", false), ("PLAY.EXE", b"MZ", false)]);
        std::fs::write(dir.join("Other.zip"), data).unwrap();
        std::fs::write(dir.join("other.conf"), "[dosbox]\nmachine=ega\n[autoexec]\nrun.bat\n").unwrap();
        let (id, _, _) = add_package(&games, &dir.join("Other.zip")).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!(
            prepared.drives[0].path,
            crate::hostfs::canonicalize_plain(dir.join("Other.zip")).unwrap()
        );
        assert_eq!(prepared.autoexec, ["C:", "run.bat"]);
        assert!(text.contains("machine=ega"), "{}", text);

        // One with only an [autoexec].
        std::fs::write(dir.join("Plain.zip"), crate::archive::zip::tests::zip(&[("A.EXE", b"MZ", false), ("B.EXE", b"MZ", false)])).unwrap();
        std::fs::write(dir.join("Plain.conf"), "[autoexec]\n@echo off\nb.exe\n").unwrap();
        let (id, _, _) = add_package(&games, &dir.join("Plain.zip")).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!(prepared.autoexec, ["C:", "@echo off", "b.exe"], "{}", text);
        // Not a rust-dos profile that happens to have the name.
        std::fs::write(dir.join("Mine.zip"), crate::archive::zip::tests::zip(&[("A.EXE", b"MZ", false), ("B.EXE", b"MZ", false)])).unwrap();
        std::fs::write(dir.join("Mine.conf"), "[game]\nname=Mine\n[autoexec]\nb.exe\n").unwrap();
        assert!(!package_has_conf(&dir.join("Mine.zip")));
        // One with rust-dos's own settings and no DOSBox section.
        std::fs::write(
            dir.join("Own.zip"),
            crate::archive::zip::tests::zip(&[("A.EXE", b"MZ", false)]),
        )
        .unwrap();
        let own = "[rust-dos]\nmemsize=32\n[emulator]\nmachine=svga_s3virge\n[autoexec]\na.exe\n";
        std::fs::write(dir.join("Own.conf"), own).unwrap();
        let (own_id, _, _) = add_package(&games, &dir.join("Own.zip")).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", own_id))).unwrap();
        let prepared = prepare(&own_id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!(
            prepared.settings.machine,
            crate::video::adapter::Adapter::S3Virge,
            "{}",
            text
        );
        assert_eq!(prepared.settings.memsize, Some(32));
        assert_eq!(prepared.autoexec, ["C:", "a.exe"]);

        // Edited, it is made again under its id; left alone, it stays as
        // the player changed it.
        let plain = games.join(format!("{}.conf", id));
        std::fs::write(dir.join("Plain.conf"), "[autoexec]\na.exe\n").unwrap();
        assert_eq!(add_package(&games, &dir.join("Plain.zip")).unwrap().0, id);
        let text = std::fs::read_to_string(&plain).unwrap();
        assert!(text.contains("\na.exe\n") && !text.contains("b.exe"), "{}", text);
        std::fs::write(&plain, text.replace("[game]\n", "[game]\n\n[emulator]\ncycles=1234\n\n[game]\n")).unwrap();
        assert_eq!(add_package(&games, &dir.join("Plain.zip")).unwrap().0, id);
        assert!(std::fs::read_to_string(&plain).unwrap().contains("cycles=1234"));
        // One made before profiles said what they were made from is made again.
        let text = std::fs::read_to_string(&plain).unwrap();
        let old: String = text.lines().filter(|l| !l.starts_with("source=")).map(|l| format!("{}\n", l)).collect();
        std::fs::write(&plain, old).unwrap();
        add_package(&games, &dir.join("Plain.zip")).unwrap();
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("cycles=1234"));
        assert_eq!(list(&games).iter().filter(|(e, _)| e.name == "Plain").count(), 1);

        // One with launch configurations: the default's profile says so, and
        // each is made from it on its own.
        std::fs::write(dir.join("Tyr.dosz"), crate::archive::zip::tests::zip(&[("TYR.EXE", b"MZ", false)])).unwrap();
        let changes = crate::archive::zip::tests::zip(&[
            ("DOS.YML", b"run_path: C:\\TYR.EXE\r\n", false),
            ("[Setup Program]/DOS.YML", b"run_path: C:\\SETUP.EXE\r\nrun_utility: true\r\n", false),
            ("[Setup Program]/SETUP.EXE", b"MZ", false),
        ]);
        std::fs::write(dir.join("Tyr.dosc"), changes).unwrap();
        let (id, _, _) = add_package(&games, &dir.join("Tyr.dosz")).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        assert!(prepare(&id, &Settings::default(), &text, &games, None).unwrap().variants, "{}", text);
        let (setup, left_out) = variant_profile(&games, &text, "Setup Program").unwrap();
        assert!(left_out.is_empty(), "{left_out:?}");
        let prepared = prepare(&id, &Settings::default(), &setup, &games, None).unwrap();
        assert_eq!(prepared.name, "Tyr (Setup Program)");
        assert_eq!(prepared.autoexec, ["C:", "CD \\", "SETUP.EXE"]);
        assert_eq!(prepared.drives[0].opts.variant.as_deref(), Some("Setup Program"));
        assert!(!prepared.variants);
        let choices = launch_choices(&games, &text).unwrap();
        assert_eq!(choices.tools, ["Setup Program"]);
        assert_eq!(choices.variants.entries.len(), 1);

        // One that moves the zip to D: and boots Windows from an image beside it.
        std::fs::write(dir.join("Win.dosz"), crate::archive::zip::tests::zip(&[("GAME.EXE", b"MZ", false)])).unwrap();
        std::fs::write(dir.join("win98.img"), b"").unwrap();
        std::fs::write(dir.join("Win.conf"), "[dosbox]\nmachine=svga_s3\n[autoexec]\nremount c d\nimgmount c win98.img\nboot c:\n").unwrap();
        let (id, _, warnings) = add_package(&games, &dir.join("Win.dosz")).unwrap();
        assert!(warnings.is_empty(), "{:?}", warnings);
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        let drive = |letter| prepared.drives.iter().find(|d| d.drive == letter).map(|d| d.path.clone());
        assert_eq!(
            drive(3),
            Some(crate::hostfs::canonicalize_plain(dir.join("Win.dosz")).unwrap()),
            "{}",
            text
        );
        assert_eq!(
            drive(crate::disk::DRIVE_C),
            Some(crate::hostfs::canonicalize_plain(dir.join("win98.img")).unwrap()),
            "{}",
            text
        );
        assert_eq!(prepared.autoexec, ["boot -l C"]);
        // Found again on D:.
        assert_eq!(add_package(&games, &dir.join("Win.dosz")).unwrap().0, id);
    }

    #[test]
    fn a_games_manuals_are_its_lines_and_its_extras() {
        let games = std::path::PathBuf::from("target/test_games_manuals");
        let _ = std::fs::remove_dir_all(&games);
        std::fs::create_dir_all(games.join("keen.extras")).unwrap();
        for name in ["Map.png", "code wheel.JPG", "notes.txt"] {
            std::fs::write(games.join("keen.extras").join(name), b"").unwrap();
        }
        let text = "[game]\nname=Keen\nmanual=keen/Manual.pdf|The manual\n[autoexec]\nKEEN4E\n";
        let manuals = manuals(&games, "keen", text, None);
        let shown: Vec<(&str, &Path)> = manuals.iter().map(|m| (m.title.as_str(), m.path.as_path())).collect();
        assert_eq!(
            shown,
            [
                ("The manual", games.join("keen/Manual.pdf").as_path()),
                ("code wheel", games.join("keen.extras/code wheel.JPG").as_path()),
                ("Map", games.join("keen.extras/Map.png").as_path()),
            ]
        );
    }

    #[test]
    fn a_package_brings_its_settings_drives_and_manuals() {
        let dir = std::path::PathBuf::from("target/test_games_package");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conf = "[game]\nname=Pool of Radiance\nmanual=DOCS/Rules.pdf|Rule book\n\n[emulator]\ncycles=8000\n\n\
                    [touch]\ndirect_touch=on\ntouch_hold=right\n\n\
                    [drives]\nD=CD cdrom\n\n[autoexec]\nC:\nSTART\n";
        let data = crate::archive::zip::tests::zip(&[
            ("POOL/rust-dos.conf", conf.as_bytes(), false),
            ("POOL/START.EXE", b"MZ", false),
            ("POOL/CD/DATA.DAT", b"cd", false),
            ("POOL/DOCS/Rules.pdf", b"%PDF", false),
            ("POOL/Extras/Code Wheel.png", b"", false),
            ("POOL/Extras/notes.txt", b"", false),
        ]);
        let package = dir.join("pool.zip");
        std::fs::write(&package, data).unwrap();
        let games = dir.join("games");
        let (id, name, _) = add_package(&games, &package).unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("pool-of-radiance", "Pool of Radiance"));
        let text = std::fs::read_to_string(games.join("pool-of-radiance.conf")).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}\n{}", prepared.warnings, text);
        let package = crate::hostfs::canonicalize_plain(&package).unwrap();
        let drives: Vec<(u8, PathBuf)> = prepared.drives.iter().map(|d| (d.drive, d.path.clone())).collect();
        assert_eq!(drives, [(2, package.clone()), (3, package.join("CD"))]);
        assert_eq!(prepared.drives[1].opts.kind, crate::disk::DriveKind::CdRom);
        assert_eq!(prepared.settings.cycles, crate::config::Settings::from_config(&config::parse("[emulator]\ncycles=8000\n", &dir, None)).cycles);
        assert_eq!(prepared.autoexec, ["C:", "START"]);
        assert_eq!(prepared.touch.lines(), [("direct_touch", "on"), ("touch_hold", "right")]);
        let (_, imported) = crate::almanac::touch_to_report(&text, &games).unwrap();
        assert!(imported, "they came with the game");
        assert!(prepared.overlay);
        let shown: Vec<(String, PathBuf)> = manuals(&games, &id, &text, None).into_iter().map(|m| (m.title, m.path)).collect();
        assert_eq!(
            shown,
            [("Rule book".to_string(), package.join("DOCS/Rules.pdf")), ("Code Wheel".to_string(), package.join("Extras/Code Wheel.png"))]
        );
        assert_eq!(crate::archive::read_member(&shown[0].1), Some(Ok(b"%PDF".to_vec())));
        // Again: the same profile.
        assert_eq!(add_package(&games, &package).unwrap().0, id);

        // A folder: the same, without its conf's own overlay=false.
        let folder = dir.join("Keen");
        std::fs::create_dir_all(folder.join("extras")).unwrap();
        std::fs::write(folder.join("RUST-DOS.CONF"), "[game]\noverlay=false\n").unwrap();
        std::fs::write(folder.join("KEEN4E.EXE"), b"MZ").unwrap();
        std::fs::write(folder.join("extras/Hint Book.pdf"), b"%PDF").unwrap();
        assert!(is_package(&folder) && !is_package(&dir.join("games")));
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!((prepared.overlay, prepared.autoexec.clone()), (false, vec!["C:".to_string(), "KEEN4E.EXE".to_string()]));
        let titles: Vec<String> = manuals(&games, &id, &text, None).into_iter().map(|m| m.title).collect();
        assert_eq!(titles, ["Hint Book"]);
    }

    /// A profile made from a package whose configuration has a setting
    /// under an old name has it under the current one, and the package's
    /// file stays as it is. A profile the player wrote with an old name
    /// gets the current one in its file when the profiles are listed.
    #[test]
    fn profiles_are_written_and_listed_under_the_current_names() {
        let dir = std::path::PathBuf::from("target/test_games_current_names");
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Jazz");
        std::fs::create_dir_all(&folder).unwrap();
        let conf = "[game]\nname=Jazz\n[emulator]\nwin32_version=95\n";
        std::fs::write(folder.join("rust-dos.conf"), conf).unwrap();
        std::fs::write(folder.join("JAZZ.EXE"), b"MZ").unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        assert!(text.contains("windows_version=95\n") && !text.contains("win32"), "{text}");
        assert_eq!(std::fs::read_to_string(folder.join("rust-dos.conf")).unwrap(), conf);

        let mine = games.join("mine.conf");
        let text = "[game]\nname=Mine\n[emulator]\nwin32=true\n[autoexec]\nb\n";
        std::fs::write(&mine, text).unwrap();
        let listed = list(&games);
        let want = "[game]\nname=Mine\n[emulator]\nbuiltin_windows=true\n[autoexec]\nb\n";
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), want);
        assert!(listed.iter().any(|(e, t)| e.id == "mine" && t == want));
    }

    #[test]
    fn a_package_s_profile_has_its_year_and_a_uuid_of_its_own_which_stays() {
        let dir = std::path::PathBuf::from("target/test_games_package_uuid");
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Jazz");
        std::fs::create_dir_all(&folder).unwrap();
        let shared = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let conf = format!(
            "[game]\nname=Jazz\nyear=1994\npublisher=Epic\nuuid={}\n",
            shared
        );
        std::fs::write(folder.join("rust-dos.conf"), &conf).unwrap();
        std::fs::write(folder.join("JAZZ.EXE"), b"MZ").unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let path = games.join(format!("{}.conf", id));
        let first = config::parse(&std::fs::read_to_string(&path).unwrap(), &games, None);
        assert_eq!(
            (first.game_year, first.game_publisher.as_deref()),
            (Some(1994), Some("Epic"))
        );
        let uuid = first.game_uuid.clone().unwrap();
        assert_ne!(uuid, shared, "every player's profile reports on its own");

        // The player adds notes; the package changes, and its profile is
        // made again: the same uuid, and the notes stay.
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, set_game_key(&text, "notes", "Use the GUS", false)).unwrap();
        std::fs::write(
            folder.join("rust-dos.conf"),
            format!("{}\n[emulator]\ncycles=9000\n", conf),
        )
        .unwrap();
        assert_eq!(add_package(&games, &folder).unwrap().0, id);
        let again = config::parse(&std::fs::read_to_string(&path).unwrap(), &games, None);
        assert_eq!(again.game_uuid, Some(uuid));
        assert_eq!(again.game_notes.as_deref(), Some("Use the GUS"));
        assert_eq!(again.game_year, Some(1994));
    }

    #[test]
    fn a_package_s_launch_section_starts_its_game_once() {
        let dir = std::path::PathBuf::from("target/test_games_package_launch");
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Monster");
        std::fs::create_dir_all(&folder).unwrap();
        let conf = "[game]\nname=Monster\n\n[launch]\ngame=C:\\MONSTER.EXE\nexit=true\n";
        std::fs::write(folder.join("rust-dos.conf"), conf).unwrap();
        std::fs::write(folder.join("MONSTER.EXE"), b"MZ").unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let profile = config::parse(&text, &games, None);
        assert_eq!(profile.autoexec, ["C:", r"CD \", "MONSTER.EXE", "EXIT"], "{}", text);
        assert!(profile.launch.is_some(), "{}", text);
    }

    /// One whose [launch] has an installer and no game yet runs the
    /// installer once, and keeps the section for the game's program. The
    /// keys of its `input=` are the game's, so the installer gets none.
    #[test]
    fn a_package_without_a_game_yet_runs_its_installer_once() {
        let dir = std::path::PathBuf::from("target/test_games_package_install");
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Monster");
        std::fs::create_dir_all(&folder).unwrap();
        let conf = "[game]\nname=Monster\ninput=(ESC)\n\n[launch]\ngame=\n\
                    installer=C:\\SETUP.EXE\npatch=C:\\P.EXE\n";
        std::fs::write(folder.join("rust-dos.conf"), conf).unwrap();
        std::fs::write(folder.join("SETUP.EXE"), b"MZ").unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{}.conf", id))).unwrap();
        let profile = config::parse(&text, &games, None);
        assert_eq!(profile.autoexec, ["C:", r"CD \", "SETUP.EXE"], "{}", text);
        assert_eq!(profile.installs.map(|l| l.patches.len()), Some(1), "{}", text);
        assert!(crate::make_config::installer_only(&text).is_some(), "{}", text);
        let prepared = prepare(&id, &Settings::default(), &text, &games, None).unwrap();
        assert_eq!((prepared.input, prepared.game_command), (None, None));
    }

    /// Its profile, made again as the package has changed, keeps the
    /// program that the player picked after the install: it would run the
    /// installer again.
    #[test]
    fn a_package_made_again_keeps_the_game_picked() {
        use crate::make_config::{LaunchFit, finish_install};
        let dir = std::path::PathBuf::from("target/test_games_package_picked");
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Monster");
        std::fs::create_dir_all(&folder).unwrap();
        let own = folder.join("rust-dos.conf");
        let conf = "[game]\nname=Monster\n\n[launch]\ngame=\ninstaller=C:\\SETUP.EXE\n";
        std::fs::write(&own, conf).unwrap();
        std::fs::write(folder.join("SETUP.EXE"), b"MZ").unwrap();
        let games = dir.join("games");
        let (id, _, _) = add_package(&games, &folder).unwrap();
        let path = games.join(format!("{}.conf", id));
        let launch = crate::launch::Launch {
            game: r"C:\G\G.EXE".to_string(),
            ..Default::default()
        };
        let text = std::fs::read_to_string(&path).unwrap();
        let LaunchFit::Added(picked) = finish_install(&text, &launch) else {
            panic!("no game in {text}");
        };
        std::fs::write(&path, picked).unwrap();
        std::fs::write(&own, format!("{}\n[emulator]\ncycles=9000\n", conf)).unwrap();
        assert_eq!(add_package(&games, &folder).unwrap().0, id);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("cycles=9000"), "{text}");
        let again = config::parse(&text, &games, None);
        assert_eq!(again.launch.map(|l| l.game), Some(launch.game), "{text}");
    }

    #[test]
    fn a_game_is_done_when_its_commands_ran_and_the_prompt_is_back() {
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.load_shell();
        let game = ActiveGame {
            to_name: Vec::new(),
            id: "x".into(),
            name: "X".into(),
            base: Settings::default(),
            below: Settings::default(),
            saved: Settings::default(),
            replaced: Vec::new(),
            programs_before: cpu.programs_loaded,
            input: None,
            pad: None,
            choose_after: false,
            installs: false,
            saves_lock: None,
            lan: None,
        };
        let install = ActiveGame { installs: true, ..game.clone() };
        cpu.queue_batch_lines(["X"]);
        assert!(!install.done(&cpu));
        assert!(!game.done(&cpu));
        cpu.batch.clear();
        assert!(!game.done(&cpu), "it ran no program: it stays at the prompt");
        assert!(install.done(&cpu), "a batch file that only copied has installed it");
        cpu.programs_loaded += 1;
        assert!(game.done(&cpu));
    }

    /// The installer and the patches of `[launch]` run before the game,
    /// and the profile's keys are the game's: ESC would cancel a patch,
    /// which doesn't run a second time.
    #[test]
    fn the_keys_wait_for_the_game_after_its_patches() {
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.load_shell();
        let text = "[game]\nname=X\ninput=(ESC)\n[launch]\npatch=D:\\P.EXE\n\
                    game=C:\\X\\X.EXE\nargs=\u{e9}\n";
        let prepared = prepare("x", &Settings::default(), text, Path::new("/"), None).unwrap();
        let command = prepared.game_command.as_deref();
        assert_eq!(command, Some("X.EXE \u{e9}"));
        let (input, _) = ActiveGame::game_keys(prepared.input.as_deref(), command);
        let mut game = ActiveGame {
            to_name: Vec::new(),
            id: "x".into(),
            name: "X".into(),
            base: Settings::default(),
            below: Settings::default(),
            saved: Settings::default(),
            replaced: Vec::new(),
            programs_before: cpu.programs_loaded,
            input,
            pad: None,
            choose_after: false,
            installs: false,
            saves_lock: None,
            lan: None,
        };
        // The patch runs, with the game's command still to come.
        cpu.queue_batch_lines([command.unwrap()]);
        cpu.programs_loaded += 1;
        assert!(game.take_input(&cpu).is_none(), "the patch");
        // The command went to the shell, and the game isn't loaded yet.
        cpu.batch.clear();
        assert!(game.take_input(&cpu).is_none(), "the prompt");
        cpu.programs_loaded += 1;
        assert!(game.take_input(&cpu).is_some(), "the game");
    }

    #[test]
    fn windows_builtin_runs_the_exe_in_the_built_in_windows() {
        let text = "[game]\nname=Oni\nwindows=builtin\n\n[autoexec]\nC:\nONI.EXE\n";
        let prepared = prepare("oni", &Settings::default(), text, Path::new("/"), None).unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        assert_eq!(prepared.settings.win32, config::Win32Mode::On);
        let booted = "[game]\nwindows=builtin\n[autoexec]\nboot -l c\n";
        let prepared = prepare("x", &Settings::default(), booted, Path::new("/"), None).unwrap();
        assert_eq!(prepared.warnings, ["windows=builtin, but [autoexec] boots a system"]);
        // Turned off in the settings window while the game played and
        // saved to its profile: off it stays, and the profile says why its
        // .exe runs its DOS stub.
        let off = "[game]\nwindows=builtin\n\n[emulator]\nbuiltin_windows=false\n\n[autoexec]\nC:\nONI.EXE\n";
        let prepared = prepare("oni", &Settings::default(), off, Path::new("/"), None).unwrap();
        assert_eq!(prepared.settings.win32, config::Win32Mode::Off);
        let warning = "windows=builtin, but builtin_windows=false: the game's programs run their DOS stubs";
        assert_eq!(prepared.warnings, [warning]);
        let on = Settings { win32: config::Win32Mode::On, ..Settings::default() };
        let prepared = prepare("oni", &on, off, Path::new("/"), None).unwrap();
        assert_eq!(prepared.settings.win32, config::Win32Mode::Off, "the profile's line wins");
    }

    #[test]
    fn windows_image_wants_a_boot() {
        let text = "[game]\nwindows=image\n[autoexec]\nC:\nGAME.EXE\n";
        let prepared = prepare("x", &Settings::default(), text, Path::new("/"), None).unwrap();
        let warning = "windows=image needs [autoexec] to BOOT a Windows disk image";
        assert_eq!(prepared.warnings, [warning]);
        assert_eq!(prepared.settings.win32, config::Win32Mode::Auto, "the configuration's");
        let text = "[game]\nwindows=image\n[autoexec]\nBOOT -l C\n";
        let prepared = prepare("x", &Settings::default(), text, Path::new("/"), None).unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        let text = "[game]\nwindows=wine\n[autoexec]\nX\n";
        let prepared = prepare("x", &Settings::default(), text, Path::new("/"), None).unwrap();
        assert_eq!(prepared.warnings, ["line 2: invalid windows 'wine' (builtin or image)"]);
        assert!(starts_with_word("  Boot", "BOOT"));
        assert!(!starts_with_word("BOOTS", "BOOT"));
    }

    #[test]
    fn importing_a_profile_keeps_every_key_and_drive() {
        let root = crate::test_dir::path("games-import-profile");
        let (from, games) = (root.join("Ace Ventura"), root.join("games"));
        std::fs::create_dir_all(from.join("CD")).unwrap();
        std::fs::create_dir_all(&games).unwrap();
        let zip = crate::archive::zip::tests::zip(&[("Ace Ventura (1996).chd", b"not a CHD", false)]);
        std::fs::write(from.join("disks.zip"), zip).unwrap();
        std::fs::write(from.join("Manual.pdf"), b"%PDF").unwrap();
        let reg = "REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\Software\\Ace]\r\n";
        std::fs::write(from.join("Ace Ventura.reg"), reg).unwrap();
        // The profile of issue #3227, its paths relative to its folder, with
        // a manual and the archive RetroAchievements hashes.
        let text = "[game]\nname= Ace Ventura\nwindows=builtin\nmanual=Manual.pdf|The manual\n\
            achievements=disks.zip\n\n\
            [emulator]\nmachine=svga_s3\ncpu=pentium_mmx\nmemsize=128\ncycles=auto\ncore=dynamic\nfpu=exact\n\
            windows_version=95\nwindows_locale=it-IT\nwindows_color_depth=16\nwindows_resolution=1024x768\n\n\
            [sound]\nsbtype=awe32\nawe32ram=28672\ngus=true\nmidisynth=sc55\nsc55model=mk1-v1.21\nopl=opl3\n\n\
            [network]\nne2000=true\nnicbase=300\nnicirq=10\n\n\
            [mixer]\nmaster=100\nspeaker_filter=on\nsb_filter=auto\nsb_coupling=on\n\n\
            [drives]\nC=\".\"\nD=\"disks.zip\\Ace Ventura (1996).chd\" cdrom\nE=\"CD\" cdrom\n\n\
            [autoexec]\nSET TEMP=C:\\WINDOWS\\TEMP\nD:\nIF NOT EXIST C:\\7THLEVEL\\ACE\\ACE.EXE SETUP.EXE\nC:\n\
            CD \\7THLEVEL\\ACE\\\nACE.EXE\n";
        let conf = from.join("Ace Ventura.conf");
        std::fs::write(&conf, text).unwrap();
        assert!(is_profile_text(text));
        let (id, name, warnings) = import(&games, &conf, None).unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("ace-ventura", "Ace Ventura"));
        assert!(warnings.is_empty(), "{:?}", warnings);
        let made = std::fs::read_to_string(games.join("ace-ventura.conf")).unwrap();
        let from = hostfs::canonicalize_plain(&from).unwrap();
        let (there, here) = (config::parse(text, &from, None), config::parse(&made, &games, None));
        // The same settings, drives, commands and game as the profile where
        // it was, read from the games folder.
        assert_eq!(Settings::from_config(&here), Settings::from_config(&there), "{made}");
        assert_eq!(here.drives, there.drives, "{made}");
        assert_eq!(here.drives.len(), 3);
        assert_eq!(here.autoexec, there.autoexec);
        assert_eq!(here.game_windows.as_deref(), Some("builtin"));
        assert_eq!(here.game_name, there.game_name);
        let manual = crate::manuals::Manual::parse(&here.game_manuals[0], &games, None);
        assert_eq!(manual.path, from.join("Manual.pdf"));
        assert_eq!(manual.title, "The manual");
        let achievements = here.game_achievements.as_deref().unwrap();
        assert_eq!(crate::mount::expand_host_path(achievements, &games, None), from.join("disks.zip"));
        assert!(made.lines().any(|l| l.starts_with("uuid=")));
        // Prepared as a launch does, it has the built-in Windows and the
        // profile's Windows settings.
        let prepared = prepare(&id, &Settings::default(), &made, &games, None).unwrap();
        assert_eq!(prepared.settings.win32, config::Win32Mode::On);
        assert_eq!(prepared.settings.win32_depth, Settings::from_config(&there).win32_depth);
        assert_eq!(
            prepared.settings.win32_desktop(),
            Settings::from_config(&there).win32_desktop()
        );
        // Its registry file came with it.
        assert!(prepared.registry.as_deref().is_some_and(|r| r.contains("Software\\Ace")));
        // A profile without a name gets its file's, which the import
        // reports and the Games page lists.
        let nameless = from.join("Full Throttle.conf");
        std::fs::write(&nameless, "[drives]\nC=\".\"\n\n[autoexec]\nC:\nTHROTTLE\n").unwrap();
        let (id, name, _) = import(&games, &nameless, None).unwrap();
        assert_eq!((id.as_str(), name.as_str()), ("full-throttle", "Full Throttle"));
        let made = std::fs::read_to_string(games.join("full-throttle.conf")).unwrap();
        assert_eq!(entry(&id, &made).name, "Full Throttle", "{made}");
        assert!(!games.join("full-throttle.reg").exists());
        // A DOSBox configuration still goes through the DOSBox import.
        assert!(!is_profile_text("[dosbox]\nmemsize=16\n[autoexec]\nmount c .\n"));
        assert!(!is_profile_text("[autoexec]\nmount c .\nc:\ngame\n"));
    }

    #[test]
    fn an_imported_game_brings_its_metadata() {
        let root = crate::test_dir::path("games-import-metadata");
        let (package, games) = (root.join("Keen"), root.join("games"));
        std::fs::create_dir_all(&package).unwrap();
        let title = |id: &str| {
            let (meta, _) = metadata::beside(&games.join(format!("{id}.conf")));
            meta.and_then(|m| m.title)
        };
        std::fs::write(package.join("rust-dos.conf"), "[game]\nname=Keen\n").unwrap();
        std::fs::write(package.join("KEEN.EXE"), "MZ").unwrap();
        // Any case of the name, as for the package's other files.
        let file = package.join("Rust-DOS.META");
        std::fs::write(&file, "[game]\ntitle=Keen 4\n").unwrap();
        let (id, _, warnings) = import(&games, &package, None).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(title(&id).as_deref(), Some("Keen 4"));
        // New metadata alone reaches the game, whose profile stays.
        let conf = games.join(format!("{id}.conf"));
        let edited = std::fs::read_to_string(&conf).unwrap() + "REM mine\n";
        std::fs::write(&conf, &edited).unwrap();
        std::fs::write(&file, "[game]\ntitle=Keen 4 v1.4\n").unwrap();
        assert_eq!(import(&games, &package, None).unwrap().0, id);
        assert_eq!(title(&id).as_deref(), Some("Keen 4 v1.4"));
        assert_eq!(std::fs::read_to_string(&conf).unwrap(), edited);
        // Gone from the package, it is gone from the game.
        std::fs::remove_file(&file).unwrap();
        import(&games, &package, None).unwrap();
        assert_eq!(title(&id), None);

        // From an archive.
        let zip = crate::archive::zip::tests::zip(&[
            ("DOOM.EXE", b"MZ", false),
            ("rust-dos.meta", b"[game]\ntitle=Doom\n", false),
        ]);
        std::fs::write(root.join("Doom.zip"), zip).unwrap();
        let (id, _, _) = import(&games, &root.join("Doom.zip"), None).unwrap();
        assert_eq!(title(&id).as_deref(), Some("Doom"));

        // Beside a profile, under its name.
        std::fs::write(root.join("Oni.conf"), "[game]\nname=Oni\n[drives]\nC=.\n").unwrap();
        std::fs::write(root.join("Oni.meta"), "[game]\ntitle=Oni (2001)\n").unwrap();
        let (id, _, _) = import(&games, &root.join("Oni.conf"), None).unwrap();
        assert_eq!(title(&id).as_deref(), Some("Oni (2001)"));

        // A folder set up for DOSBox has it at its root, under the same
        // name as a package.
        let folder = root.join("Descent");
        std::fs::create_dir_all(&folder).unwrap();
        let conf = "[autoexec]\nmount c .\nc:\ndescent\n";
        std::fs::write(folder.join("dosboxDescent.conf"), conf).unwrap();
        std::fs::write(folder.join("rust-dos.meta"), "[game]\ntitle=Descent\n").unwrap();
        let (id, _, _) = import(&games, &folder, None).unwrap();
        assert_eq!(title(&id).as_deref(), Some("Descent"));
    }

    /// A package that turned the lookup in the almanac off under the
    /// setting's old name isn't looked up either.
    #[test]
    fn a_packages_old_almanac_switch_counts() {
        let root = crate::test_dir::path("games-package-almanac");
        let games = root.join("games");
        let package = root.join("Oni");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(&package).unwrap();
        let conf = "[game]\nname=Oni\n[emulator]\nalmanac_auto=false\n[autoexec]\nONI\n";
        std::fs::write(package.join("rust-dos.conf"), conf).unwrap();
        let (id, _, _) = add_package(&games, &package).unwrap();
        let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
        let now = config::parse(&text, &games, None).almanac;
        assert_eq!(now, Some(crate::almanac_note::Setting::Off), "{text}");
    }

    /// A profile made from a configuration that its metadata calls known
    /// good has a note of its settings, which keeps the almanac from being
    /// asked. One with other metadata has none.
    #[test]
    fn an_import_notes_known_good_settings() {
        use crate::almanac_note::{Note, hash};
        let root = crate::test_dir::path("games-known-good-note");
        let games = root.join("games");
        std::fs::create_dir_all(&games).unwrap();
        let conf = "[game]\nname=Oni\n[emulator]\ncpu=pentium_ii\n\
                    [drives]\nC=.\n[autoexec]\nONI\n";
        std::fs::write(root.join("Oni.conf"), conf).unwrap();
        let noted = |meta: &str| {
            std::fs::write(root.join("Oni.meta"), meta).unwrap();
            let (id, _, _) = import(&games, &root.join("Oni.conf"), None).unwrap();
            let text = std::fs::read_to_string(games.join(format!("{id}.conf"))).unwrap();
            (Note::of_profile(&text).package, hash(&text, &games))
        };
        let (package, now) = noted("[configuration]\nknown_good=true\n");
        assert_eq!(package, Some(now));
        assert_eq!(noted("[game]\ntitle=Oni\n").0, None);
    }

    #[test]
    fn a_profile_has_its_install_steps_and_reg_file() {
        let games = crate::test_dir::path("games-reg");
        std::fs::create_dir_all(&games).unwrap();
        let reg = "REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\Software\\Oni]\r\n\"Lang\"=\"en\"\r\n";
        std::fs::write(games.join("oni.reg"), reg).unwrap();
        let text = r"[game]
windows=builtin

[install]
from=D:\SETUP\DATA1.HDR
to=C:\ONI
group=Files (Data)|DATA

[autoexec]
C:
CD \ONI
ONI.EXE
";
        let prepared = prepare("oni", &Settings::default(), text, &games, None).unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        assert_eq!(prepared.install.len(), 1);
        assert_eq!(prepared.install[0].groups, [("Files (Data)".to_string(), "DATA".to_string())]);
        assert!(prepared.registry.as_deref().is_some_and(|r| r.contains("Software\\Oni")));
        let other = prepare("other", &Settings::default(), text, &games, None).unwrap();
        assert_eq!(other.registry, None);
    }

    #[test]
    fn starting_a_game_puts_its_reg_file_in_the_registry_file() {
        let dir = crate::test_dir::path("games-start-reg");
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        let reg = r#"REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Myth]
"Path"="C:\\MYTH"
"#;
        let file = dir.join("REGISTRY.REG");
        // The file is in the ANSI code page.
        let read = || crate::dosstr::from_bytes(&std::fs::read(&file).unwrap());
        let warnings = start(&mut cpu, &[], Some(reg));
        assert!(warnings.is_empty(), "{:?}", warnings);
        let saved = read();
        assert!(saved.contains("[HKEY_LOCAL_MACHINE\\Software\\Myth]"), "{}", saved);
        assert!(saved.contains("\"Path\"=\"C:\\\\MYTH\""), "{}", saved);
        // The next import reads the file again and adds to it.
        let more = "REGEDIT4\r\n\r\n[HKEY_LOCAL_MACHINE\\Software\\Other]\r\n";
        assert!(start(&mut cpu, &[], Some(more)).is_empty());
        let saved = read();
        let both = saved.contains(r"Software\Myth]") && saved.contains(r"Software\Other]");
        assert!(both, "{}", saved);
    }
}
