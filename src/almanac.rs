//! The game settings almanac, almanac.rust-dos.com: players' reports of
//! the settings games run well with, and for each game the settings most
//! reports chose, or the ones a moderator blessed, which win.
//!
//! The settings window asks it for a program's settings and reports the
//! ones a game played well with (config_ui/almanac.rs). With
//! `almanac_auto_lookup`, a program started from the prompt waits while
//! the frontend asks it by the program file's name and checksums, and
//! starts with what it answers (`ask_first`, `ShellWait::Almanac`); the
//! frontend puts the user's settings back once it has ended.
//!
//! Only the settings of the emulated machine go back and forth (`KEYS`):
//! never drives, commands or paths. With them goes what the game's
//! profile says of the game (`About`): its year, publisher and the
//! player's notes, and its UUID, with which the almanac replaces the
//! report the profile sent before instead of adding another. A report
//! also names the game fixes that applied in the run
//! (`Bus::game_fixes_applied`), which the almanac shows with it and never
//! hands back as a setting: a player gets the fixes their own Rust-DOS
//! has, under their own `game_fixes` setting.
//!
//! `rust-dos report` (main_report.rs) sends a report from the command
//! line: the settings rust-dos would start with, for a program's file.

use crate::config::{self, SettingKey, Settings};
use crate::cpu::Cpu;
use crate::diskio::CdPregap;
use crate::launch::Launch;
use crate::speedrange::SpeedRange;
use crate::touch::Touch;
use crate::timer::CpuSpeed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The almanac's address, for the messages.
pub const SITE: &str = "almanac.rust-dos.com";
/// The most game fixes a report names, as the almanac takes no more: the
/// first to apply.
pub const MAX_REPORT_FIXES: usize = 32;
/// Its JSON API.
pub const API: &str = "https://almanac.rust-dos.com/api/v1";
/// The variable that names another almanac's API, one's own or a test's.
pub const API_VARIABLE: &str = "RUST_DOS_ALMANAC_API";
/// The variable that holds an almanac staff member's token (from the
/// API's `POST /auth/login`), sent with every request. The almanac
/// limits how many games, versions and reports an address may add
/// without one; a moderator seeding it with many reports sends one.
pub const TOKEN_VARIABLE: &str = "RUST_DOS_ALMANAC_TOKEN";

/// The settings the almanac knows, by section and key: those of the
/// machine a game runs on, the frame rate cap, which some games need
/// (Test Drive 4 misbehaves above 60) and a benchmark's entry turns off,
/// and what draws the 3D cards (`renderer`), as some games draw right
/// with only one of OpenGL and software, how CD drives read the first
/// pregap (`cd_pregap`), as some games run with only one of the two, how
/// fast they read (`cd_speed`), for games that pace themselves by their
/// reads, and the VESA BIOS's extra modes and memory (`extra_vesa_modes`,
/// `vesa_memory`), for a game that stumbles over a longer list of modes or
/// needs more of them.
pub const KEYS: [(&str, &str); 50] = [
    ("emulator", "machine"),
    ("emulator", "cpu"),
    ("emulator", "core"),
    ("emulator", "fpu"),
    ("emulator", "cycles"),
    ("emulator", "memsize"),
    ("emulator", "ems"),
    ("emulator", "umb"),
    ("emulator", "dpmi"),
    ("emulator", "dos_high"),
    ("emulator", "dos_version"),
    ("emulator", "builtin_windows"),
    ("emulator", "windows_version"),
    ("emulator", "windows_color_depth"),
    ("emulator", "windows_resolution"),
    ("emulator", "windows_locale"),
    ("emulator", "windows_shims"),
    ("emulator", "window_timers"),
    ("emulator", "voodoo"),
    ("emulator", "voodoo_model"),
    ("emulator", "voodoo_memory"),
    ("emulator", "powervr"),
    ("emulator", "reelmagic"),
    ("emulator", "composite"),
    ("emulator", "monochrome"),
    ("emulator", "extra_vesa_modes"),
    ("emulator", "vesa_memory"),
    ("emulator", "hard_disk_speed"),
    ("emulator", "floppy_disk_speed"),
    ("emulator", "fps_cap"),
    ("emulator", "renderer"),
    ("emulator", "cd_pregap"),
    ("emulator", "cd_speed"),
    ("sound", "sbtype"),
    ("sound", "sbbase"),
    ("sound", "irq"),
    ("sound", "dma"),
    ("sound", "hdma"),
    ("sound", "awe32ram"),
    ("sound", "opl"),
    ("sound", "gus"),
    ("sound", "gusbase"),
    ("sound", "gusirq"),
    ("sound", "gusdma"),
    ("sound", "midisynth"),
    ("sound", "mt32model"),
    ("sound", "adlibgold"),
    ("sound", "lpt_dac"),
    ("sound", "tandy"),
    ("joystick", "joysticktype"),
];

/// Whether the almanac's setting `key` of `section` is one of `KEYS`,
/// under its current name or an old one (`config::OLD_NAMES`), which a
/// recommendation may still carry and the configuration still reads.
pub fn known(section: &str, key: &str) -> bool {
    let key = config::renamed(section, key);
    KEYS.iter()
        .any(|&(s, k)| s.eq_ignore_ascii_case(section) && k.eq_ignore_ascii_case(key))
}

/// A file of a game's version, as the almanac knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crc32: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
}

/// The file `name` (a DOS path; the almanac takes its name) with the
/// contents `bytes`: its size and checksums.
pub fn file_info(name: &str, bytes: &[u8]) -> FileInfo {
    use md5::{Digest, Md5};
    let base = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    let md5: String = Md5::digest(bytes)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    FileInfo {
        name: base.to_ascii_lowercase(),
        size: Some(bytes.len() as u64),
        crc32: Some(format!("{:08x}", crc32fast::hash(bytes))),
        md5: Some(md5),
    }
}

/// What the program `bytes` are, as the almanac files a version under:
/// `win32` for a Windows 95/98 program (PE), `win16` for a Windows 3.1
/// one (NE, not OS/2's), `dos` for anything else. The Windows ones run on
/// the built-in Windows (`builtin_windows`).
pub fn platform_of(bytes: &[u8]) -> &'static str {
    if rust_dos_pe::is_pe(bytes) {
        "win32"
    } else if crate::win32::is_win16(bytes) {
        "win16"
    } else {
        "dos"
    }
}

/// Whether the program file `name` (lower case, without a directory) is
/// a game's installer: `SETUP.EXE`, `INSTALL.EXE` and the like, or the
/// engine InstallShield's launcher unpacks (`_INS0432._MP`). What an
/// installer is says nothing of the game it installs: a Windows 95 game
/// often comes with a Windows 3.1 setup.
pub fn is_installer(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    matches!(stem, "setup" | "_setup" | "install" | "instal") || stem.starts_with("_ins")
}

/// The program a game starts with, as the settings window asks about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    /// Its file, a DOS path.
    pub path: String,
    pub files: Vec<FileInfo>,
    /// [`platform_of`] its file, when there is one and it isn't an
    /// installer's ([`is_installer`]).
    pub platform: Option<String>,
    /// The name to look the game up by: its profile's, or the program's.
    pub name: String,
    /// What the profile of the game playing says of it, if one plays.
    pub about: Option<About>,
    /// That profile's gamepad mapping.
    pub pad: Option<OwnPad>,
    /// That profile's own settings for a touchscreen, and whether they may
    /// have come with its game, as `OwnPad::imported` says of a mapping.
    pub touch: Option<(Touch, bool)>,
    /// The speed ranges that the almanac gave what plays, which aren't the
    /// player's to report.
    pub taken_ranges: Vec<SpeedRange>,
}

/// What a game profile tells the almanac of its game (`[game]`'s `year`,
/// `publisher`, `notes` and `uuid`, games.rs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub notes: Option<String>,
    /// The profile's UUID, the report's key: a report sent with it
    /// replaces the one sent with it on the same game before.
    pub key: Option<String>,
    /// The lines of the gamepad mapping that goes with the report. No
    /// profile's text puts them here (`of_profile`): `OwnPad` has them, and
    /// they are sent once somebody has chosen so.
    pub gamepad: Vec<String>,
    /// The two speeds that the player played the game at. Sent once
    /// somebody has said so, too.
    pub speed_range: Option<SpeedRange>,
    /// The game's settings for a touchscreen that go with the report, as
    /// the mapping does.
    pub touch: Touch,
}

/// The gamepad mapping that a profile has of its own, for a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnPad {
    /// Its lines, or why a report can't have them.
    pub lines: Result<Vec<String>, String>,
    /// The profile came with a game (`games::came_with`), and so may the
    /// mapping: it isn't sent unless the player says so.
    pub imported: bool,
}

impl OwnPad {
    /// The one in `[gamepad]` of the profile `text`, in the folder `dir`,
    /// if it has any. The almanac's own, in `[almanac]`, isn't the
    /// player's to report.
    pub fn of_profile(text: &str, dir: &Path) -> Option<OwnPad> {
        let config = read_profile(text);
        let lines = crate::padmap::write_shared(&config.game_pad);
        (!config.game_pad.is_empty()).then(|| OwnPad {
            lines,
            imported: crate::games::came_with(&config, dir),
        })
    }

    /// The mapping in a line (`padmap::summary`), None for one that a
    /// report can't have.
    pub fn summary(&self) -> Option<String> {
        let lines = crate::padmap::read_shared(self.lines.as_ref().ok()?).ok()?;
        Some(crate::padmap::summary(&lines))
    }
}

/// The settings for a touchscreen in `[touch]` of the profile `text`. The
/// almanac's own, in `[almanac]`, aren't the player's to report.
pub fn own_touch(text: &str) -> Touch {
    read_profile(text).game_touch
}

/// `own_touch` as a report has it (`Touch::reported`), on the game of the profile `text` in the folder
/// `dir`, None without any: with whether the profile came with a game
/// (`games::came_with`), and so maybe they too.
pub fn touch_to_report(text: &str, dir: &Path) -> Option<(Touch, bool)> {
    let config = read_profile(text);
    let imported = crate::games::came_with(&config, dir);
    let touch = config.game_touch.reported();
    (!touch.is_empty()).then_some((touch, imported))
}

/// The profile `text`, for what it says of its game. It can name drives
/// that the player never allowed, and only looking for one on another
/// computer signs in there, so nothing on those is looked at.
fn read_profile(text: &str) -> config::Config {
    let _off = crate::hostfs::keep_off_shares(&[]);
    config::parse(text, Path::new("/"), None)
}

impl About {
    /// What the profile `text` says.
    pub fn of_profile(text: &str) -> About {
        let config = read_profile(text);
        About {
            year: config.game_year,
            publisher: config.game_publisher,
            notes: config.game_notes,
            key: config.game_uuid,
            gamepad: Vec::new(),
            speed_range: None,
            touch: Default::default(),
        }
    }

    /// The profile `text` saying `self`'s year, publisher and notes (the
    /// ones that are None taken out), and with a UUID of its own.
    pub fn into_profile(&self, text: &str) -> String {
        let year = self.year.map(|y| y.to_string());
        let mut text = text.to_string();
        for (key, value) in [
            ("year", year.as_deref()),
            ("publisher", self.publisher.as_deref()),
            ("notes", self.notes.as_deref()),
        ] {
            text = crate::games::set_game_value(&text, key, value);
        }
        crate::games::with_uuid(&text)
    }
}

/// A report the almanac took: its number, whether it replaced the one
/// the profile sent before, whether the game it was to add as a new one
/// was in the almanac already, so it went to that game, and the slug of
/// the game it went to.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Reported {
    pub id: i64,
    #[serde(default)]
    pub replaced: bool,
    #[serde(skip)]
    pub existing: bool,
    #[serde(skip)]
    pub slug: String,
}

/// The program at the DOS path `path`, read from the machine's drives.
pub fn program(cpu: &mut Cpu, path: &str) -> Option<Program> {
    let bytes = cpu.bus.disk.file_data(path)?.read().ok()?;
    let file = file_info(path, &bytes);
    let name = file
        .name
        .rsplit_once('.')
        .map_or(file.name.as_str(), |(stem, _)| stem)
        .to_ascii_uppercase();
    let platform = (!is_installer(&file.name)).then(|| platform_of(&bytes).to_string());
    Some(Program {
        path: path.to_string(),
        files: vec![file],
        platform,
        name,
        about: None,
        pad: None,
        touch: None,
        taken_ranges: Vec::new(),
    })
}

/// `read_from_drives` for a game that is about to start from its profile:
/// its images lead to no other computer than as they are mounted
/// (`games::mount_profile_drives`, which has `near` too).
pub fn read_from_game(
    drives: &[crate::mount::MountSpec],
    near: Option<&[std::path::PathBuf]>,
    path: &str,
) -> Result<Vec<u8>, String> {
    // It holds for this thread alone, so not where the caller starts one.
    let _off = near.map(|near| crate::games::off_other_shares(drives, near));
    read_from_drives(drives, path)
}

/// The contents of the file at the full DOS path `path` (`D:\GAME.EXE`)
/// on the drive that `drives` mounts there, without starting a machine:
/// a host folder, or a CD or disk image read through the emulator's own
/// image readers, as a program running from it reads it. Nothing is
/// written to the drive. The changes a machine made to it show, as they
/// do in the machine: a disk image's delta file, and the files in the
/// drive's overlay folder (`-overlay`, or a game's saves folder that
/// `games::set_saves_overlays` gave it) if that folder is there.
pub fn read_from_drives(drives: &[crate::mount::MountSpec], path: &str) -> Result<Vec<u8>, String> {
    let path = crate::launch::dos_path(path)?;
    let letter = &path[..1];
    let drive = path.as_bytes()[0] - b'A';
    let spec = drives
        .iter()
        .find(|d| d.drive == drive)
        .ok_or_else(|| format!("{}: drive {}: isn't mounted", path, letter))?;
    let mut opts = spec.opts.clone();
    // A missing overlay folder holds no changes, and isn't made here.
    opts.overlay = opts.overlay.filter(|dir| crate::hostfs::is_dir(dir));
    // A disk image shows its delta read-only. A folder or an archive shows
    // its overlay folder only on a writable mount, as in the machine, and
    // nothing here writes to it.
    let image = crate::hostfs::is_file(&spec.path) && !crate::archive::is_archive_name(&spec.path);
    opts.read_only |= opts.overlay.is_none() || image;
    opts.in_place = false;
    opts.boot = false;
    let mut disk = crate::disk::DiskController::new(std::path::PathBuf::new());
    // Its links are followed as the machine does.
    disk.guard = crate::host_guard::HostGuard::of(drives);
    let mounted = disk.mount(drive, &spec.path, opts, true);
    // What mounting had to tell is for a machine's log, which there isn't.
    let _ = crate::diskdelta::take_notes();
    mounted.map_err(|e| format!("{}: drive {}: {}", path, letter, e))?;
    let data = disk
        .own_file_data(&path)
        .ok_or_else(|| format!("{}: no such file on drive {}:", path, letter))?;
    let bytes = data.read().map_err(|e| format!("{}: {}", path, e))?;
    Ok(bytes.into_owned())
}

/// A report's colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    #[default]
    Green,
    Yellow,
    Red,
}

impl Rating {
    pub const ALL: [Rating; 3] = [Rating::Green, Rating::Yellow, Rating::Red];

    pub fn label(self) -> &'static str {
        match self {
            Rating::Green => "Runs great",
            Rating::Yellow => "Playable, some problems",
            Rating::Red => "Not playable",
        }
    }
}

/// How many reports gave each colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Ratings {
    #[serde(default)]
    pub green: u32,
    #[serde(default)]
    pub yellow: u32,
    #[serde(default)]
    pub red: u32,
}

impl Ratings {
    /// "3 green, 1 yellow", or "no reports".
    pub fn describe(&self) -> String {
        let parts: Vec<String> = [
            (self.green, "green"),
            (self.yellow, "yellow"),
            (self.red, "red"),
        ]
        .into_iter()
        .filter(|&(n, _)| n > 0)
        .map(|(n, colour)| format!("{} {}", n, colour))
        .collect();
        if parts.is_empty() {
            "no reports".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// A version of a game a lookup found (`POST /games/lookup`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Match {
    /// The game's slug.
    pub game: String,
    pub name: String,
    pub version_id: i64,
    pub version_label: String,
    /// Files that matched by name and checksum, and by name alone.
    #[serde(default)]
    pub hash_matches: u32,
    #[serde(default)]
    pub name_matches: u32,
}

/// A game a search found (`GET /games?q=`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GameSummary {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub rating: Ratings,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Setting {
    pub section: String,
    pub key: String,
    pub value: String,
}

/// `Recommendation::describe` for a game that nobody has reported on. Kept
/// notes have it (`almanac_note::Entry::source`), so its words stay.
pub const UNREPORTED: &str = "no settings reported yet";

/// Where the settings recommended come from.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// A moderator picked one report's settings.
    Blessed {
        #[serde(default)]
        blessed_by: Option<String>,
    },
    /// The value most reports chose, setting by setting.
    Consensus { reports: u32 },
    /// No one reported settings yet.
    None,
}

/// What a report the recommendation comes from says: its player's notes,
/// and a moderator's description of how the game plays.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Note {
    pub rating: Rating,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub rust_dos_version: Option<String>,
}

impl Note {
    /// `"Crashes in the menu" (red, 1.8.3)`, a moderator's words first;
    /// None if it says nothing.
    pub fn describe(&self) -> Option<String> {
        let words: Vec<&str> = [self.description.as_deref(), self.notes.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return None;
        }
        let colour = match self.rating {
            Rating::Green => "green",
            Rating::Yellow => "yellow",
            Rating::Red => "red",
        };
        let from = match &self.rust_dos_version {
            Some(v) => format!("{}, {}", colour, v),
            None => colour.to_string(),
        };
        Some(format!("\u{201C}{}\u{201D} ({})", words.join(" "), from))
    }
}

/// A game's recommended settings (`GET /games/{slug}/config`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Recommendation {
    pub source: Source,
    #[serde(default)]
    pub rating: Ratings,
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// The notes of the reports it comes from, newest first: the blessed
    /// one's, or those of the reports the consensus counts, red ones too.
    #[serde(default)]
    pub notes: Vec<Note>,
    /// How the game starts: the launch of the version asked for, or,
    /// asked without one, the launch that every version with one has.
    /// None when nobody entered one, or when the versions differ.
    #[serde(default)]
    pub launch: Option<StoredLaunch>,
    /// A player's gamepad mapping for the game, the lines of a `[gamepad]`
    /// section (`mapping`).
    #[serde(default)]
    pub gamepad: Option<Vec<String>>,
    /// The speeds that players played the game at. A field of its own, as
    /// a Rust-DOS before ranges can't read `cycles=auto 10000-60000`.
    #[serde(default, deserialize_with = "range_or_none")]
    pub speed_range: Option<StoredRange>,
    /// How players play the game on a touchscreen, empty for none.
    #[serde(default, deserialize_with = "touch_or_none")]
    pub touch: Touch,
}

/// The almanac's settings for a touchscreen, without what this Rust-DOS
/// doesn't know: a newer one can have more keys and values.
fn touch_or_none<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Touch, D::Error> {
    let stored = Option::<serde_json::Value>::deserialize(from)?;
    let mut touch = Touch::default();
    for (key, value) in stored.iter().filter_map(|v| v.as_object()).flatten() {
        let _ = touch.set(key, value.as_str().unwrap_or_default());
    }
    Ok(touch)
}

/// The least speed a game is worth playing at and the one it runs as it
/// should at, as the almanac has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRange {
    pub minimum: i64,
    pub ideal: i64,
}

/// A range that isn't two whole numbers costs a game the range alone, and
/// not its other settings.
fn range_or_none<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<Option<StoredRange>, D::Error> {
    let range = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(range).ok())
}

/// How CD drives read a first pregap that the image lacks.
const PREGAP: SettingKey = ("emulator", "cd_pregap");

/// The setting that a speed range is, and whether `setting` is one.
const CYCLES: SettingKey = ("emulator", "cycles");

fn is_range(setting: &Setting) -> bool {
    setting.section.eq_ignore_ascii_case(CYCLES.0)
        && setting.key.eq_ignore_ascii_case(CYCLES.1)
        && matches!(CpuSpeed::parse(&setting.value), Ok(CpuSpeed::Range(_)))
}

/// A version's launch as the almanac keeps it (`launch` in
/// `GET /games/{slug}/config`): the DOS paths of the game's program and
/// its installer, for a `[launch]` section, or notes for a game that
/// starts in a way of its own. The almanac checks the paths as
/// `launch::dos_path` does, and keeps no arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct StoredLaunch {
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub installer: Option<String>,
    /// `structured` (the two paths are enough), `custom` (the game needs
    /// commands of its own, which the notes describe), or none (nobody
    /// said whether the paths are enough).
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl StoredLaunch {
    /// The `[launch]` it gives, for a structured one whose paths read as
    /// a `[launch]` section's: None for a custom one, one whose kind
    /// nobody gave, or one a `[launch]` would refuse.
    pub fn structured(&self) -> Option<Launch> {
        if !self.kind.as_deref().is_some_and(|k| k.eq_ignore_ascii_case("structured")) {
            return None;
        }
        let game = self.game.clone().filter(|g| !g.trim().is_empty())?;
        let mut lines = vec![("game".to_string(), game)];
        if let Some(installer) = self.installer.clone().filter(|i| !i.trim().is_empty()) {
            lines.push(("installer".to_string(), installer));
        }
        let (launch, _, errors) = crate::launch::parse(&lines);
        launch.filter(|_| errors.is_empty())
    }

    /// What the notes of a custom one say the game needs, one line each.
    pub fn custom_notes(&self) -> Vec<String> {
        if !self.kind.as_deref().is_some_and(|k| k.eq_ignore_ascii_case("custom")) {
            return Vec::new();
        }
        let notes = self.notes.as_deref().unwrap_or("");
        notes.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
    }
}

impl Recommendation {
    /// The settings Rust-DOS takes from it.
    pub fn usable(&self) -> Vec<&Setting> {
        self.settings
            .iter()
            .filter(|s| known(&s.section, &s.key))
            .collect()
    }

    /// With its speed range as the setting `cycles`, unless it recommends
    /// another speed than `auto`. One that `cycles` doesn't take is left
    /// out: the game runs at `auto` then.
    pub fn with_range(mut self) -> Self {
        let speed = |n: i64| u32::try_from(n).ok();
        let range = self.speed_range.take();
        let range = range.and_then(|r| SpeedRange::new(speed(r.minimum)?, speed(r.ideal)?));
        let is = |s: &Setting| {
            s.section.eq_ignore_ascii_case(CYCLES.0) && s.key.eq_ignore_ascii_case(CYCLES.1)
        };
        let auto = |s: &Setting| !is(s) || s.value.trim().eq_ignore_ascii_case("auto");
        if let Some(range) = range.filter(|_| self.settings.iter().all(auto)) {
            self.settings.retain(|s| !is(s));
            self.settings.push(Setting {
                section: CYCLES.0.to_string(),
                key: CYCLES.1.to_string(),
                value: CpuSpeed::Range(range).to_string(),
            });
        }
        self
    }

    /// The speed range among its settings (`with_range`).
    pub fn range(&self) -> Option<SpeedRange> {
        let setting = self.settings.iter().find(|s| is_range(s))?;
        range_of(CpuSpeed::parse(&setting.value).ok()?)
    }

    /// `usable` for a game whose profile is `text`: without the speed range
    /// where the profile has a speed that the player set.
    pub fn usable_over(&self, text: &str) -> Vec<&Setting> {
        let own = has_own_speed(text);
        self.usable().into_iter().filter(|s| !own || !is_range(s)).collect()
    }

    /// The gamepad mapping, empty without one; an error if it isn't one
    /// that may be played with (`padmap::check_shared`).
    pub fn mapping(&self) -> Result<Vec<(String, String)>, String> {
        crate::padmap::read_shared(self.gamepad.as_deref().unwrap_or_default())
            .map_err(|e| format!("its gamepad mapping can't be used: {e}"))
    }

    /// Whether players have reported on the game: it ran on the default
    /// machine where they name no other (`machine_of`). For a Windows game
    /// without reports the almanac still names `builtin_windows`.
    pub fn reported(&self) -> bool {
        self.source != Source::None
    }

    /// "blessed by a moderator", "the choice of 4 reports".
    pub fn describe(&self) -> String {
        match &self.source {
            Source::Blessed {
                blessed_by: Some(by),
            } => format!("blessed by {}", by),
            Source::Blessed { .. } => "blessed by a moderator".to_string(),
            Source::Consensus { reports: 1 } => "from 1 report".to_string(),
            Source::Consensus { reports } => format!("the choice of {} reports", reports),
            Source::None => UNREPORTED.to_string(),
        }
    }

    /// Its notes, `Note::describe`d, one after the other.
    pub fn notes_text(&self) -> String {
        let notes: Vec<String> = self.notes.iter().filter_map(Note::describe).collect();
        notes.join(" ")
    }
}

/// A game (and version) the almanac has, as the window lists it: found by
/// the program's file or by name, with its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub slug: String,
    pub name: String,
    /// The version the program's file matched, if one did: its id and label.
    pub version: Option<(i64, String)>,
    /// It matched by checksum, not only by name.
    pub hash_match: bool,
    pub ratings: Ratings,
    /// Its settings, None if they couldn't be had.
    pub recommendation: Option<Recommendation>,
}

impl Candidate {
    /// Whether it has settings to apply: none are needed where reports say
    /// that the game runs with the defaults.
    pub fn has_settings(&self) -> bool {
        self.recommendation
            .as_ref()
            .is_some_and(|r| r.reported() || !r.usable().is_empty())
    }

    /// Whether it has a gamepad mapping that may be played with, which an
    /// entry without settings can have too: a report of a mapping alone
    /// doesn't count as one of its settings.
    pub fn has_mapping(&self) -> bool {
        let mapping = self.recommendation.as_ref().map(Recommendation::mapping);
        matches!(mapping, Some(Ok(lines)) if !lines.is_empty())
    }

    /// Whether it has settings for a touchscreen, which an entry without
    /// others can have too.
    pub fn has_touch(&self) -> bool {
        let found = self.recommendation.as_ref();
        found.is_some_and(|found| !found.touch.is_empty())
    }
}

/// The candidate whose settings a program starts with
/// (`almanac_auto_lookup`): one its file matched by checksum, blessed
/// settings before a consensus, and where none has settings, one with a
/// gamepad mapping, then one with touch settings.
pub fn best(candidates: &[Candidate]) -> Option<&Candidate> {
    let usable = || {
        candidates
            .iter()
            .filter(|c| c.hash_match && c.has_settings())
    };
    let blessed = |c: &&Candidate| {
        c.recommendation
            .as_ref()
            .is_some_and(|r| matches!(r.source, Source::Blessed { .. }))
    };
    let having = |has: fn(&Candidate) -> bool| candidates.iter().find(|c| c.hash_match && has(c));
    let mapped = || having(Candidate::has_mapping).or_else(|| having(Candidate::has_touch));
    usable()
        .find(blessed)
        .or_else(|| usable().next())
        .or_else(mapped)
}

/// Where a report from the command line goes (`rust-dos report`), given
/// the candidates for the program's file and the game's `name`: the
/// game and version its file matched by checksum (the one with that
/// name where the file is in several, as a mission pack's is in its
/// game's), else the game with that name (the report adds the file as a
/// version of it), else a new game of that name. None if the file
/// matched nothing and there is no name to add a game by.
pub fn subject_for(candidates: &[Candidate], name: Option<&str>) -> Option<Subject> {
    let words = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let named = |c: &&Candidate| name.is_some_and(|n| words(&c.name) == words(n));
    let matched = || candidates.iter().filter(|c| c.hash_match);
    if let Some(c) = matched().find(named).or_else(|| matched().next()) {
        return Some(Subject::Game {
            slug: c.slug.clone(),
            version: c.version.as_ref().map(|(id, _)| *id),
        });
    }
    let name = name.map(str::trim).filter(|n| !n.is_empty())?;
    Some(
        match candidates.iter().find(|c| words(&c.name) == words(name)) {
            Some(c) => Subject::Game {
                slug: c.slug.clone(),
                version: None,
            },
            None => Subject::New(name.to_string()),
        },
    )
}

/// Whether the profile `text` has a speed that isn't what the almanac gave
/// it: the player's own, which a speed range doesn't replace. `auto` is one
/// only where the almanac gave another: Rust-DOS writes it into the profiles
/// it makes (`config::windows_profile_settings`).
pub fn has_own_speed(text: &str) -> bool {
    let speed = read_profile(text).cycles.unwrap_or_default();
    let given = taken_speed(text).unwrap_or_default();
    config::set_keys(text).contains(&CYCLES) && speed != given
}

/// Whether `settings`, a configuration's, have a speed.
pub fn names_speed(settings: &[crate::make_config::Setting]) -> bool {
    settings.iter().any(|s| {
        s.section.eq_ignore_ascii_case(CYCLES.0) && s.key.eq_ignore_ascii_case(CYCLES.1)
    })
}

/// The line of a profile's `[almanac]` that says that the almanac gave it
/// the speed range `range` (`taken_range`).
pub fn range_note(range: SpeedRange) -> crate::make_config::Setting {
    let key = format!("{}.{}", CYCLES.0, CYCLES.1);
    let value = CpuSpeed::Range(range).to_string();
    crate::make_config::Setting::new(crate::almanac_note::SECTION, &key, &value)
}

/// The speed that the almanac gave the profile `text`.
fn taken_speed(text: &str) -> Option<CpuSpeed> {
    let note = crate::almanac_note::Note::of_profile(text);
    let taken = note.set.get("emulator.cycles")?;
    CpuSpeed::parse(taken).ok()
}

/// The speed range that the almanac gave the profile `text`.
pub fn taken_range(text: &str) -> Option<SpeedRange> {
    range_of(taken_speed(text)?)
}

/// The range of `speed`, if it is one.
pub fn range_of(speed: CpuSpeed) -> Option<SpeedRange> {
    match speed {
        CpuSpeed::Range(range) => Some(range),
        _ => None,
    }
}

/// The settings a report sends: those of `KEYS` that somebody chose, by
/// section. The others were at the default of this rust-dos, which a later
/// one can change, so the report leaves them out and says so (`report`'s
/// `chosen_only`). A value that equals the default is sent if it was
/// chosen (`Settings::chosen`). A speed range goes as `cycles=auto`, which
/// every almanac takes, and has a field of its own (`About::speed_range`).
/// `cd_pregap=auto` is never sent: it says nothing of the game, and the
/// almanac, which knows `zeros` and `unreadable`, turns down a report with
/// a value that it doesn't know.
pub fn report_settings(
    settings: &Settings,
    home: Option<&Path>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (section, key, value) in config::chosen_values(settings, home) {
        let auto_pregap = (section, key) == PREGAP && settings.disk.cd_pregap == CdPregap::Auto;
        if known(section, key) && !auto_pregap {
            let ranged = (section, key) == CYCLES && range_of(settings.cycles).is_some();
            let value = if ranged { "auto".to_string() } else { value };
            map.entry(section.to_string())
                .or_default()
                .insert(key.to_string(), value);
        }
    }
    map
}

/// `settings` with the `-pregap` that a CD drive of `drives` has as their
/// `cd_pregap`: the almanac takes no drives, and a profile may set the
/// pregap on the drive's line alone. It replaces the `cd_pregap` that they
/// have, as the drive's own wins in the machine, `auto` too. Where the
/// drives differ, `unreadable` goes before `zeros`, and that before `auto`.
pub fn with_drives_pregap<'a>(
    settings: &Settings,
    drives: impl IntoIterator<Item = &'a crate::disk::MountOptions>,
) -> Settings {
    let own: Vec<CdPregap> = drives.into_iter().filter_map(|drive| drive.pregap).collect();
    let order = [CdPregap::Unreadable, CdPregap::Zeros, CdPregap::Auto];
    let mut settings = settings.clone();
    if let Some(pregap) = order.into_iter().find(|pregap| own.contains(pregap)) {
        settings.disk.cd_pregap = pregap;
    }
    settings
}

/// The settings of `KEYS` that `settings`, a recommendation's, name.
pub fn keys_of(settings: &[&Setting]) -> Vec<SettingKey> {
    let names = |s: &Setting, section: &str, key: &str| {
        s.section.eq_ignore_ascii_case(section)
            && config::renamed(&s.section, &s.key).eq_ignore_ascii_case(key)
    };
    KEYS.into_iter()
        .filter(|&(section, key)| settings.iter().any(|&s| names(s, section, key)))
        .collect()
}

/// A program playing with the almanac's settings: what the user's own are,
/// which come back once it has ended, and what it started with.
#[derive(Clone, Debug)]
pub struct Run {
    pub own: Settings,
    with: Settings,
    /// The settings the user set since then. Comparing with `with` misses
    /// one set to the almanac's value, and the half of a row that has it
    /// already: a Voodoo Graphics' 12 MB, picked over the almanac's 4 MB,
    /// would go to the user's own Voodoo2.
    chosen: Vec<SettingKey>,
}

impl Run {
    pub fn new(own: Settings, with: Settings) -> Self {
        Self {
            own,
            with,
            chosen: Vec::new(),
        }
    }

    /// The speed range that the program got from the almanac.
    pub fn taken_range(&self) -> Option<SpeedRange> {
        range_of(self.with.cycles).filter(|_| self.with.cycles != self.own.cycles)
    }

    /// The user set the settings `keys`, which saving writes whatever
    /// their value.
    pub fn choose(&mut self, keys: &[SettingKey]) {
        self.chosen.extend_from_slice(keys);
    }

    /// What saving the settings `now` writes: the user's own, with what the
    /// user has changed since the program started. The almanac's stay out
    /// of the configuration file (#5226).
    pub fn to_save(&self, now: &Settings, home: Option<&Path>) -> Settings {
        let mut keys = config::changed_keys(&self.with, now, home);
        keys.extend_from_slice(&self.chosen);
        if keys.is_empty() {
            return self.own.clone();
        }
        let saved = |own: &Settings| config::with_keys_of(own, now, &keys, home);
        let new = saved(&self.own);
        // A ToadForce picked beside the almanac's Pentium III would get the
        // user's own 486, which its games don't run on. That makes way for
        // the card's default, as when the window changes the card.
        let picked = keys.contains(&("emulator", "cpu"));
        if new.cpu_below_card() && !picked && !self.own.cpu_below_card() {
            return saved(&Settings {
                cpu: None,
                ..self.own.clone()
            });
        }
        new
    }

    /// The settings `now` were saved: the user has them after the program
    /// too.
    pub fn saved(&mut self, now: &Settings, home: Option<&Path>) {
        self.own = self.to_save(now, home);
        self.with = now.clone();
        self.chosen.clear();
    }
}

/// `base` with `settings` over it, those of `KEYS` only, as a profile's
/// are layered over the configuration's (games.rs's `prepare`). Each
/// value goes through the configuration's parser, which ignores one it
/// doesn't take (`fps_cap=500`), leaving `base`'s. A setting that the
/// recommendation doesn't name stays `base`'s; `machine_of` has the
/// exceptions.
pub fn layer(base: &Settings, settings: &[&Setting], home: Option<&Path>) -> Settings {
    let clean = |t: &str| !t.is_empty() && !t.contains(['\n', '\r', '[', ']', '=']);
    let mut sections: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for s in settings {
        if known(&s.section, &s.key) && clean(&s.value) {
            let lines = sections.entry(s.section.as_str()).or_default();
            lines.push(format!("{}={}", s.key, s.value.trim()));
        }
    }
    let mut text = config::update_text("", &Settings::default(), base, &[], home);
    for (section, lines) in sections {
        text.push_str(&format!("\n[{}]\n{}\n", section, lines.join("\n")));
    }
    Settings::from_config(&config::parse(&text, Path::new("/"), home))
}

/// The machine that a game with the almanac's settings runs on: where a
/// recommendation leaves one of these out, the game ran on the default,
/// and the one in the player's configuration (`machine=tandy`) can keep it
/// from running. So the game starts with the default, and the start saves
/// nothing of that.
const MACHINE: [SettingKey; 3] =
    [("emulator", "machine"), ("emulator", "cpu"), ("emulator", "memsize")];

/// `settings` with those of `MACHINE` at their default that `named`, the
/// settings of a recommendation and of the game's profile, leaves out.
pub fn machine_of(settings: &Settings, named: &[SettingKey], home: Option<&Path>) -> Settings {
    settings.at_default(&machine_unnamed(named), home)
}

/// Those of `MACHINE` that `named` leaves out.
pub fn machine_unnamed(named: &[SettingKey]) -> Vec<SettingKey> {
    MACHINE.into_iter().filter(|key| !named.contains(key)).collect()
}

/// Those of `MACHINE` that `settings` has chosen and `named` leaves out, as
/// a file says them.
pub fn machine_kept(settings: &Settings, named: &[SettingKey]) -> Vec<String> {
    let chosen = config::chosen_values(settings, None).into_iter();
    chosen
        .filter(|&(section, key, _)| MACHINE.contains(&(section, key)))
        .filter(|&(section, key, _)| !named.contains(&(section, key)))
        .map(|(_, key, value)| format!("{key}={value}"))
        .collect()
}

/// `machine_of` for a profile that is made from a recommendation: a line
/// with `default` for each of `MACHINE` that `settings` leaves out.
pub fn default_machine(settings: &mut Vec<crate::make_config::Setting>) {
    for (section, key) in MACHINE {
        let is = |s: &crate::make_config::Setting| {
            s.section.eq_ignore_ascii_case(section) && s.key.eq_ignore_ascii_case(key)
        };
        if !settings.iter().any(is) {
            settings.push(crate::make_config::Setting::new(section, key, config::DEFAULT));
        }
    }
}

/// Whether `setting` is a line that `default_machine` writes: nothing named
/// the machine then, and whatever does later goes over it.
pub fn is_default_machine(setting: &crate::make_config::Setting) -> bool {
    setting.value.eq_ignore_ascii_case(config::DEFAULT)
        && MACHINE.iter().any(|(section, key)| {
            setting.section.eq_ignore_ascii_case(section) && setting.key.eq_ignore_ascii_case(key)
        })
}

/// What `machine_of` puts under the lines of a game's profile that has
/// the almanac's settings: lines for a configuration, over the player's.
pub fn machine_lines() -> String {
    let lines = MACHINE.map(|(section, key)| format!("[{section}]\n{key}={}\n", config::DEFAULT));
    lines.concat()
}

/// How long a program waits for the almanac at most, in PIT ticks. The
/// frontend gives up sooner, by the host's clock (main_almanac.rs), which
/// the machine can run ahead of while it waits.
const WAIT_TICKS: u64 = 60 * crate::timer::PIT_HZ;

/// The prompt's side of `almanac_auto_lookup`.
#[derive(Clone, Debug, Default)]
pub struct Shell {
    /// Programs started from the prompt wait for the almanac: the frontend
    /// sets it, with `almanac_auto_lookup` on and no game profile playing.
    pub auto: bool,
    /// The game that starts from its profile is being looked up: Esc skips
    /// it, as it does for a program that the prompt waits with.
    pub looking_up: bool,
    /// Esc or a click ended the wait.
    pub skipped: bool,
    /// The game that plays was started in another way than its profile's
    /// (a launch configuration): its program isn't the profile's.
    pub variant: bool,
    /// The program that waited, which runs without asking again.
    pub cleared: Option<String>,
    /// What the frontend made of the answer, which ends the wait.
    pub answer: Option<String>,
    /// The last program the prompt started, a DOS path, for the settings
    /// window to ask about.
    pub last_program: Option<String>,
}

/// Before the command line `line` starts the program `command` from the
/// top-level prompt: with `almanac_auto_lookup`, the prompt waits while the
/// frontend asks the almanac about it, and runs the line once the answer
/// is in. Whether it waits.
pub fn ask_first(cpu: &mut Cpu, line: &str, command: &str) -> bool {
    // Only for the line that waited: a program that has the almanac's
    // settings now runs with `auto` off, and its next start asks again.
    let cleared = cpu.almanac.cleared.take();
    if !cpu.almanac.auto || cpu.secondary.is_some() || !cpu.process_stack.is_empty() {
        return false;
    }
    let Some(path) = crate::exec::find_program(cpu, command) else {
        return false;
    };
    if path.to_ascii_uppercase().ends_with(".BAT") || cleared.is_some_and(|p| p == path) {
        return false;
    }
    let until = cpu.bus.clock.now_ticks() + WAIT_TICKS;
    cpu.almanac.answer = None;
    let wait = crate::shell::ShellWait::Almanac {
        line: line.to_string(),
        program: path,
        until,
    };
    crate::shell::enter_wait(cpu, wait);
    true
}

/// The program the prompt waits to start, if it waits for the almanac.
pub fn waiting(cpu: &Cpu) -> Option<&str> {
    match &cpu.shell_wait {
        Some(crate::shell::ShellWait::Almanac { program, .. }) => Some(program),
        _ => None,
    }
}

/// While the prompt waits for the almanac, every tick: once the frontend
/// answered or the time is up, the command line runs. Whether it waits on.
pub fn tick(cpu: &mut Cpu) -> bool {
    let Some(crate::shell::ShellWait::Almanac { until, .. }) = &cpu.shell_wait else {
        return true;
    };
    let text = match cpu.almanac.answer.take() {
        Some(text) => text,
        None if cpu.bus.clock.now_ticks() >= *until => {
            "no answer".to_string()
        }
        None => return true,
    };
    finish(cpu, &text);
    false
}

/// A key while the prompt waits for the almanac: Esc starts the program
/// with the settings as they are. Whether the wait is over.
pub fn key(cpu: &mut Cpu, key: u8) -> bool {
    if key == 0x1B {
        finish(cpu, "skipped");
        return true;
    }
    false
}

/// Start what waits for the almanac without its answer, whether the prompt
/// waits with a program or a game waits to be launched. Whether one did.
pub fn skip(cpu: &mut Cpu) -> bool {
    let program = waiting(cpu).is_some();
    if program {
        cpu.almanac.answer = Some("skipped".to_string());
    }
    cpu.almanac.skipped |= cpu.almanac.looking_up;
    program || cpu.almanac.looking_up
}

/// The wait is over: run the command line. The log alone says how, as a
/// player whose computer is offline has nothing to do about it.
fn finish(cpu: &mut Cpu, text: &str) {
    let Some(crate::shell::ShellWait::Almanac { line, program, .. }) = cpu.shell_wait.take() else {
        return;
    };
    cpu.bus.log_string(&format!("[ALMANAC] {}: {}", program, text));
    cpu.almanac.cleared = Some(program);
    cpu.pending_command = Some(line);
}

/// What a report is of: a game the almanac has (its slug, and the
/// version the program's file matched), or a new one by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Game { slug: String, version: Option<i64> },
    New(String),
}

/// `client::candidates`, where this rust-dos asks the almanac.
pub fn candidates(
    files: &[FileInfo],
    name: &str,
    with_names: bool,
) -> Result<Vec<Candidate>, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::candidates(files, name, with_names);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = (files, name, with_names);
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// `client::matches`, where this rust-dos asks the almanac.
pub fn matches(files: &[FileInfo], name: &str, with_names: bool) -> Result<Vec<Candidate>, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::matches(files, name, with_names);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = (files, name, with_names);
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// A game as `GET /games/{slug}` gives it: what a configuration made for
/// it says of it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GameInfo {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub publisher: Option<String>,
}

/// `client::search`, where this rust-dos asks the almanac.
pub fn search(query: &str) -> Result<Vec<GameSummary>, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::search(query);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = query;
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// `client::game`, where this rust-dos asks the almanac.
pub fn game(slug: &str) -> Result<GameInfo, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::game(slug);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = slug;
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// `client::recommendation`, where this rust-dos asks the almanac.
pub fn recommendation(slug: &str, version: Option<i64>) -> Result<Recommendation, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::recommendation(slug, version);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = (slug, version);
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// The game of the almanac's search results `found` that has `name`
/// (compared as `make_config::name_key` does) and came out in `year`:
/// the one with that name and year, else the one with that name if only
/// one has it, else the only game found. Else why none can be picked,
/// with the games to choose from by slug.
pub fn pick<'a>(
    found: &'a [GameSummary],
    name: &str,
    year: Option<i32>,
) -> Result<&'a GameSummary, String> {
    let key = crate::make_config::name_key(name);
    let named: Vec<&GameSummary> =
        found.iter().filter(|g| crate::make_config::name_key(&g.name) == key).collect();
    let dated: Vec<&GameSummary> =
        named.iter().copied().filter(|g| year.is_some() && g.year == year).collect();
    let only = match (dated.as_slice(), named.as_slice(), found) {
        ([one], _, _) | ([], [one], _) => Some(*one),
        (_, [], [one]) => Some(one),
        _ => None,
    };
    if let Some(game) = only {
        return Ok(game);
    }
    if found.is_empty() {
        return Err(format!("{} has no game called {}", SITE, name));
    }
    let list: Vec<String> = found
        .iter()
        .take(10)
        .map(|g| match g.year {
            Some(y) => format!("  {}  {} ({})", g.slug, g.name, y),
            None => format!("  {}  {}", g.slug, g.name),
        })
        .collect();
    Err(format!(
        "{} has several games for {}: give one with --slug\n{}",
        SITE,
        name,
        list.join("\n")
    ))
}

/// `client::report`, where this rust-dos asks the almanac.
pub fn report(
    subject: &Subject,
    files: &[FileInfo],
    platform: Option<&str>,
    rating: Rating,
    settings: &BTreeMap<String, BTreeMap<String, String>>,
    about: &About,
    fixes: &[String],
) -> Result<Reported, String> {
    #[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
    return client::report(subject, files, platform, rating, settings, about, fixes);
    #[cfg(not(all(feature = "almanac", not(target_arch = "wasm32"))))]
    {
        let _ = (subject, files, platform, rating, settings, about, fixes);
        Err(format!("This Rust-DOS doesn't ask {}", SITE))
    }
}

/// Asking the almanac, over HTTPS.
#[cfg(all(feature = "almanac", not(target_arch = "wasm32")))]
pub mod client {
    use super::*;
    use serde::de::DeserializeOwned;

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(8)))
            .user_agent(format!("rust-dos/{}", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            .build()
            .into()
    }

    /// Why the almanac didn't do what it was asked: the message for the
    /// user, and the game whose name a new game took (`POST /games`
    /// answers 409 with its slug as `game`).
    struct Problem {
        message: String,
        game: Option<String>,
    }

    impl From<String> for Problem {
        fn from(message: String) -> Problem {
            Problem {
                message,
                game: None,
            }
        }
    }

    /// The answer's JSON, or why there is none.
    fn reply<T: DeserializeOwned>(
        result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T, Problem> {
        let mut response = result.map_err(|e| format!("{} didn't answer: {}", SITE, e))?;
        let status = response.status();
        let text = response
            .body_mut()
            .with_config()
            .limit(4 << 20)
            .read_to_string()
            .map_err(|e| format!("{}: {}", SITE, e))?;
        if !status.is_success() {
            #[derive(Deserialize)]
            struct Error {
                error: String,
                #[serde(default)]
                game: Option<String>,
            }
            return Err(match serde_json::from_str::<Error>(&text) {
                Ok(e) => Problem {
                    message: format!("{}: {}", SITE, e.error),
                    game: e.game.filter(|_| status == 409),
                },
                Err(_) => format!("{}: {}", SITE, status).into(),
            });
        }
        Ok(serde_json::from_str(&text).map_err(|e| format!("{}'s answer: {}", SITE, e))?)
    }

    /// The answer's JSON, or the almanac's error.
    fn answer<T: DeserializeOwned>(
        result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T, String> {
        reply(result).map_err(|p| p.message)
    }

    /// The API's address: `API`, or the one `API_VARIABLE` names.
    fn api() -> String {
        std::env::var(API_VARIABLE)
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| API.to_string())
    }

    /// `Authorization`'s value for the token `TOKEN_VARIABLE` holds, if
    /// it holds one.
    fn authorization() -> Option<String> {
        std::env::var(TOKEN_VARIABLE)
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .map(|t| format!("Bearer {}", t))
    }

    fn get<T: DeserializeOwned>(path: &str) -> Result<T, String> {
        let request = agent().get(&format!("{}{}", api(), path));
        answer(match authorization() {
            Some(value) => request.header("Authorization", &value).call(),
            None => request.call(),
        })
    }

    fn post<T: DeserializeOwned>(path: &str, body: &impl Serialize) -> Result<T, String> {
        post_reply(path, body).map_err(|p| p.message)
    }

    /// `post`, with why the almanac said no.
    fn post_reply<T: DeserializeOwned>(path: &str, body: &impl Serialize) -> Result<T, Problem> {
        let body = serde_json::to_string(body).map_err(|e| e.to_string())?;
        let request = agent()
            .post(&format!("{}{}", api(), path))
            .header("Content-Type", "application/json");
        reply(match authorization() {
            Some(value) => request.header("Authorization", &value).send(body),
            None => request.send(body),
        })
    }

    /// `text` for a URL's query.
    fn escape(text: &str) -> String {
        text.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{:02X}", b),
            })
            .collect()
    }

    /// The versions whose files `files` matches, best first.
    pub fn lookup(files: &[FileInfo]) -> Result<Vec<Match>, String> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        post("/games/lookup", &serde_json::json!({ "files": files }))
    }

    /// The games whose names have the words of `query`.
    pub fn search(query: &str) -> Result<Vec<GameSummary>, String> {
        get(&format!("/games?q={}", escape(query.trim())))
    }

    /// The game `slug`.
    pub fn game(slug: &str) -> Result<GameInfo, String> {
        get(&format!("/games/{}", escape(slug)))
    }

    /// The settings recommended for the game `slug`, for its version
    /// `version` if there is one.
    pub fn recommendation(slug: &str, version: Option<i64>) -> Result<Recommendation, String> {
        let version = version.map_or(String::new(), |v| format!("?version={}", v));
        get(&format!("/games/{}/config{}", escape(slug), version))
            .map(Recommendation::with_range)
    }

    /// The games the almanac has for the program's `files`, the ones they
    /// matched first, then those named like `name`, each with its
    /// settings. Without `with_names`, only the matches.
    pub fn candidates(
        files: &[FileInfo],
        name: &str,
        with_names: bool,
    ) -> Result<Vec<Candidate>, String> {
        let mut out = matches(files, name, with_names)?;
        for c in &mut out {
            c.recommendation = recommendation(&c.slug, c.version.as_ref().map(|(id, _)| *id)).ok();
            if let Some(r) = &c.recommendation {
                c.ratings = r.rating.clone();
            }
        }
        Ok(out)
    }

    /// `candidates` without their settings, which a report doesn't need:
    /// one request for each game less.
    pub fn matches(
        files: &[FileInfo],
        name: &str,
        with_names: bool,
    ) -> Result<Vec<Candidate>, String> {
        let mut out: Vec<Candidate> = Vec::new();
        for m in lookup(files)? {
            // A version a name alone matched is only a guess.
            let hash_match = m.hash_matches > 0;
            if !hash_match && !with_names {
                continue;
            }
            if out.iter().any(|c| {
                c.slug == m.game
                    && c.version
                        .as_ref()
                        .is_some_and(|(id, _)| *id == m.version_id)
            }) {
                continue;
            }
            out.push(Candidate {
                slug: m.game,
                name: m.name,
                version: Some((m.version_id, m.version_label)),
                hash_match,
                ratings: Ratings::default(),
                recommendation: None,
            });
        }
        if with_names && !name.trim().is_empty() {
            for game in search(name)?.into_iter().take(20) {
                if out.iter().any(|c| c.slug == game.slug) {
                    continue;
                }
                out.push(Candidate {
                    slug: game.slug,
                    name: game.name,
                    version: None,
                    hash_match: false,
                    ratings: game.rating,
                    recommendation: None,
                });
            }
        }
        out.truncate(25);
        Ok(out)
    }

    #[derive(Deserialize)]
    struct Version {
        id: i64,
        #[serde(default)]
        files: Vec<FileInfo>,
    }

    #[derive(Deserialize)]
    struct Game {
        slug: String,
        #[serde(default)]
        versions: Vec<Version>,
    }

    /// The label of the version a report adds for the program's file.
    fn version_label(files: &[FileInfo]) -> String {
        match files.first() {
            Some(f) => format!(
                "{} ({} bytes), reported from Rust-DOS",
                f.name.to_ascii_uppercase(),
                f.size.unwrap_or(0)
            ),
            None => "Reported from Rust-DOS".to_string(),
        }
    }

    /// The version of the game `slug` that has the program's `files`:
    /// one it has, or one added with the program's `platform` and the
    /// profile's `key`, which lets its holder correct it on the almanac's
    /// site. None without files. The game's slug, as the almanac gives it.
    fn version_of(
        slug: &str,
        files: &[FileInfo],
        platform: Option<&str>,
        key: Option<&str>,
    ) -> Result<(String, Option<i64>), String> {
        let game: Game = get(&format!("/games/{}", escape(slug)))?;
        let same = |f: &FileInfo| files.iter().any(|g| g.md5.is_some() && g.md5 == f.md5);
        let known = game
            .versions
            .iter()
            .find(|v| v.files.iter().any(same))
            .map(|v| v.id);
        let version = match (known, new_version(files, platform, key)) {
            (Some(id), _) => Some(id),
            (None, Some(body)) => {
                let path = format!("/games/{}/versions", escape(&game.slug));
                Some(post::<Version>(&path, &body)?.id)
            }
            (None, None) => None,
        };
        Ok((game.slug, version))
    }

    /// A new version for the program's `files`, None without any.
    fn new_version(
        files: &[FileInfo],
        platform: Option<&str>,
        key: Option<&str>,
    ) -> Option<serde_json::Value> {
        (!files.is_empty()).then(|| {
            serde_json::json!({
                "label": version_label(files),
                "platform": platform,
                "files": files,
                "key": key,
            })
        })
    }

    /// Report that the game played `rating` with `settings`, and what its
    /// profile says of it (`about`): to its version of the program's
    /// `files`, which is added, with the program's `platform`, if the game
    /// doesn't have it yet, and the game too if it is new. A new game
    /// whose name the almanac has already is that game. The almanac
    /// replaces the report sent with `about`'s key on the game before.
    pub fn report(
        subject: &Subject,
        files: &[FileInfo],
        platform: Option<&str>,
        rating: Rating,
        settings: &BTreeMap<String, BTreeMap<String, String>>,
        about: &About,
        fixes: &[String],
    ) -> Result<Reported, String> {
        let key = about.key.as_deref();
        let mut existing = false;
        let (slug, version) = match subject {
            Subject::Game {
                slug,
                version: Some(v),
            } => (slug.clone(), Some(*v)),
            Subject::Game {
                slug,
                version: None,
            } => version_of(slug, files, platform, key)?,
            Subject::New(name) => {
                let body = serde_json::json!({
                    "name": name.trim(),
                    "year": about.year,
                    "publisher": about.publisher,
                    "key": about.key,
                    "version": new_version(files, platform, key),
                });
                match post_reply::<Game>("/games", &body) {
                    Ok(game) => {
                        let version = game.versions.first().map(|v| v.id);
                        (game.slug, version)
                    }
                    Err(Problem {
                        game: Some(slug), ..
                    }) => {
                        existing = true;
                        version_of(&slug, files, platform, key)?
                    }
                    Err(problem) => return Err(problem.message),
                }
            }
        };
        let mut body = serde_json::json!({
            "game": slug,
            "version_id": version,
            "rating": rating,
            "settings": settings,
            "chosen_only": true,
            "rust_dos_version": env!("CARGO_PKG_VERSION"),
            "notes": about.notes,
            "key": about.key,
            "year": about.year,
            "publisher": about.publisher,
            "game_fixes": &fixes[..fixes.len().min(MAX_REPORT_FIXES)],
        });
        if !about.gamepad.is_empty() {
            body["gamepad"] = about.gamepad.as_slice().into();
        }
        if let Some(range) = about.speed_range {
            body["speed_range"] = serde_json::json!({
                "minimum": range.minimum(),
                "ideal": range.ideal(),
            });
        }
        if !about.touch.is_empty() {
            let touch: std::collections::BTreeMap<_, _> = about.touch.lines().into_iter().collect();
            body["touch"] = serde_json::json!(touch);
        }
        let reported: Reported = post("/reports", &body)?;
        Ok(Reported {
            existing,
            slug,
            ..reported
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame_cap::Cap;

    /// The recommendation's `launch`, as the almanac's API sends it
    /// (rust-dos-almanac#3: `GET /games/{slug}/config`), read into the
    /// `[launch]` a profile gets: a structured one's two paths, with no
    /// launch for a custom one, one whose kind nobody gave, one without
    /// it, or one whose paths a `[launch]` refuses.
    #[test]
    fn the_almanac_s_launch_gives_a_launch_section() {
        let read = |launch: &str| -> Recommendation {
            let json = format!(
                r#"{{"source": {{"kind": "none"}}, "settings": [],
                    "launch": {}, "launch_version_id": 1}}"#,
                launch
            );
            serde_json::from_str(&json).unwrap()
        };
        let r = read(
            r#"{"game": "C:\\PROGRA~1\\MICROS~1\\MONSTE~1\\MONSTER.EXE",
                "installer": "D:\\SETUP.EXE", "kind": "structured", "notes": null}"#,
        );
        let launch = r.launch.as_ref().and_then(StoredLaunch::structured).unwrap();
        assert_eq!(launch.game, r"C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE");
        assert_eq!(launch.installer.as_deref(), Some(r"D:\SETUP.EXE"));
        assert_eq!(
            launch.to_section(),
            "[launch]\ngame=C:\\PROGRA~1\\MICROS~1\\MONSTE~1\\MONSTER.EXE\n\
             installer=D:\\SETUP.EXE\n\n"
        );

        // No installer: the game alone.
        let r = read(r#"{"game": "C:\\GAME\\GAME.EXE", "kind": "structured"}"#);
        let launch = r.launch.as_ref().and_then(StoredLaunch::structured).unwrap();
        assert_eq!((launch.game.as_str(), launch.installer), (r"C:\GAME\GAME.EXE", None));

        // A custom one has notes, and no section.
        let r = read(
            r#"{"game": null, "installer": null, "kind": "custom",
                "notes": "Start it from the CD's AUTOPLAY.EXE menu\n\nthen pick Play"}"#,
        );
        let stored = r.launch.unwrap();
        assert_eq!(stored.structured(), None);
        assert_eq!(
            stored.custom_notes(),
            ["Start it from the CD's AUTOPLAY.EXE menu", "then pick Play"]
        );

        // Paths with nobody saying they are enough, and none at all.
        let r = read(r#"{"game": "C:\\GAME\\GAME.EXE", "kind": null}"#);
        assert_eq!(r.launch.as_ref().and_then(StoredLaunch::structured), None);
        assert!(r.launch.unwrap().custom_notes().is_empty());
        let r = read("null");
        assert_eq!(r.launch, None);
        let r: Recommendation =
            serde_json::from_str(r#"{"source": {"kind": "none"}, "settings": []}"#).unwrap();
        assert_eq!(r.launch, None, "an almanac from before launches");

        // A program without its extension can't take an install test.
        let r = read(
            r#"{"game": "C:\\GAME\\GAME", "installer": "D:\\SETUP.EXE", "kind": "structured"}"#,
        );
        assert_eq!(r.launch.as_ref().and_then(StoredLaunch::structured), None);
    }

    #[test]
    fn a_profile_keeps_what_the_report_says_of_its_game() {
        let old = "[game]\nname=Keen\nnotes=Old notes\noverlay=true\n\n[autoexec]\nKEEN4E\n";
        let about = About {
            year: Some(1991),
            publisher: Some("Apogee".into()),
            notes: None,
            key: None,
            gamepad: Vec::new(),
            speed_range: None,
            touch: Default::default(),
        };
        let text = about.into_profile(old);
        let kept = About::of_profile(&text);
        assert_eq!(
            (kept.year, kept.publisher.as_deref()),
            (Some(1991), Some("Apogee"))
        );
        // Notes taken out of the report are taken out of the profile.
        assert_eq!(kept.notes, None);
        assert!(!text.contains("notes="), "{}", text);
        // It gets a UUID, which stays as it is the next time.
        let key = kept.key.clone().expect("the profile gets a UUID");
        assert!(crate::games::valid_uuid(&key));
        let again = About {
            notes: Some("Needs EMS".into()),
            ..kept
        }
        .into_profile(&text);
        assert_eq!(About::of_profile(&again).key, Some(key));
        assert_eq!(About::of_profile(&again).notes.as_deref(), Some("Needs EMS"));
        assert!(again.ends_with("\n[autoexec]\nKEEN4E\n"), "{}", again);
    }

    /// Reading a profile for a report, or for whether it has a mapping of
    /// its own, looks at no drive of it on another computer.
    #[cfg(windows)]
    #[test]
    fn a_profile_s_own_mapping_is_read_off_shares() {
        let share = r"\\rust-dos.invalid\share";
        let text = format!("[game]\nyear=1991\n[gamepad]\nx=space\n[drives]\nD={share}\\a.iso\n");
        let before = crate::hostfs::SHARE_CALLS.get();
        let pad = OwnPad::of_profile(&text, Path::new("/games")).unwrap();
        assert_eq!(pad.lines, Ok(vec!["x=space".to_string()]));
        assert_eq!(About::of_profile(&text).year, Some(1991));
        assert!(!has_own_speed(&text));
        assert_eq!(crate::hostfs::SHARE_CALLS.get(), before);
    }

    #[test]
    fn programs_are_filed_by_platform() {
        let mut pe = vec![0u8; 0x48];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3C] = 0x40;
        pe[0x40..0x44].copy_from_slice(b"PE\0\0");
        assert_eq!(platform_of(&pe), "win32");
        // An NE header that doesn't parse runs as DOS, as its stub would.
        let mut ne = pe.clone();
        ne[0x40..0x44].copy_from_slice(b"NE\0\0");
        assert_eq!(platform_of(&ne), "dos");
        assert_eq!(platform_of(b"MZ\x90\0"), "dos");
        assert_eq!(platform_of(&[0xB4, 0x4C, 0xCD, 0x21]), "dos");
    }

    #[test]
    fn an_installer_says_nothing_of_the_games_platform() {
        for name in [
            "setup.exe",
            "install.exe",
            "_setup.exe",
            "instal.exe",
            "_ins0432._mp",
        ] {
            assert!(is_installer(name), "{}", name);
        }
        for name in ["andretti.exe", "setupx.exe", "keen4e.exe", "installer.exe"] {
            assert!(!is_installer(name), "{}", name);
        }
    }

    #[test]
    fn a_recommendation_brings_its_reports_notes() {
        let text = r#"{"source":{"kind":"consensus","reports":2},"settings":[],
            "notes":[{"report_id":2,"version_id":null,"rating":"red",
                      "notes":"Voodoo 3: crashes in the menu","rust_dos_version":"1.8.3",
                      "updated_at":2},
                     {"report_id":1,"version_id":null,"rating":"green",
                      "description":"Needs the CD in D:","notes":"Fine on Voodoo 2",
                      "rust_dos_version":null,"updated_at":1},
                     {"report_id":3,"version_id":null,"rating":"green","notes":"  ",
                      "rust_dos_version":null,"updated_at":0}]}"#;
        let r: Recommendation = serde_json::from_str(text).unwrap();
        assert_eq!(
            r.notes_text(),
            "\u{201C}Voodoo 3: crashes in the menu\u{201D} (red, 1.8.3) \
             \u{201C}Needs the CD in D: Fine on Voodoo 2\u{201D} (green)"
        );
    }

    fn candidate(slug: &str, name: &str, version: Option<i64>, hash_match: bool) -> Candidate {
        Candidate {
            slug: slug.to_string(),
            name: name.to_string(),
            version: version.map(|id| (id, "LOLG.EXE".to_string())),
            hash_match,
            ratings: Ratings::default(),
            recommendation: None,
        }
    }

    #[test]
    fn a_command_line_report_goes_to_the_game_its_file_matched() {
        let candidates = [
            candidate("lands-of-lore", "Lands of Lore", None, false),
            candidate("lands-of-lore-2", "Lands of Lore 2", Some(7), true),
        ];
        let game = |slug: &str, version| Subject::Game {
            slug: slug.to_string(),
            version,
        };
        // The checksum wins over the name typed.
        assert_eq!(
            subject_for(&candidates, Some("Lands of Lore")),
            Some(game("lands-of-lore-2", Some(7)))
        );
        // Without a match, the game of that name, in any case and
        // punctuation, gets the file as a version of its own.
        let named = &candidates[..1];
        assert_eq!(
            subject_for(named, Some("lands of LORE!")),
            Some(game("lands-of-lore", None))
        );
        // Of two games the file matched, the one named.
        let both = [
            candidate("quake", "Quake", Some(3), true),
            candidate("scourge", "Scourge of Armagon", Some(9), true),
        ];
        assert_eq!(
            subject_for(&both, Some("Scourge of Armagon")),
            Some(game("scourge", Some(9)))
        );
        assert_eq!(subject_for(&both, None), Some(game("quake", Some(3))));
        // A name the almanac hasn't is a new game; no name, no report.
        assert_eq!(
            subject_for(named, Some(" Dune ")),
            Some(Subject::New("Dune".to_string()))
        );
        assert_eq!(subject_for(named, None), None);
        assert_eq!(subject_for(&[], Some("  ")), None);
    }

    #[test]
    fn a_file_is_known_by_its_name_size_and_checksums() {
        let f = file_info("C:\\KEEN4\\KEEN4E.EXE", b"hello");
        assert_eq!(f.name, "keen4e.exe");
        assert_eq!(f.size, Some(5));
        assert_eq!(f.crc32.as_deref(), Some("3610a686"));
        assert_eq!(f.md5.as_deref(), Some("5d41402abc4b2a76b9719d911017c592"));
    }

    fn setting(key: &str, value: &str) -> Setting {
        Setting { section: "emulator".into(), key: key.into(), value: value.into() }
    }

    #[test]
    fn a_report_sends_what_was_chosen() {
        let reported = |text: &str| {
            let settings = Settings::from_config(&config::parse(text, Path::new(""), None));
            let mut sent = Vec::new();
            for (section, keys) in report_settings(&settings, None) {
                sent.extend(keys.iter().map(|(key, value)| format!("{section}.{key}={value}")));
            }
            sent
        };
        assert!(reported("").is_empty());
        // The default is a value like any other once somebody chose it.
        assert_eq!(reported("[emulator]\ncycles=auto\nfpu=default\n"), ["emulator.cycles=auto"]);
        assert_eq!(
            reported("[emulator]\nvoodoo_fps_cap=30\ncpu=pentium_ii\nscale=3\n[drives]\nA=x\n"),
            ["emulator.cpu=pentium_ii", "emulator.fps_cap=30"]
        );
        // What the machine works out of the others isn't sent.
        assert_eq!(
            reported("[emulator]\nmachine=svga_toadforce\nwindows_version=98se\n"),
            ["emulator.machine=svga_toadforce", "emulator.windows_version=98se"]
        );
    }

    /// Each setting goes to the almanac by the value it comes back with.
    /// `cd_pregap` at its default, `auto`, doesn't go (`report_settings`).
    #[test]
    fn a_reported_setting_comes_back_as_it_was() {
        for (section, key, value) in config::setting_entries(&Settings::default(), None) {
            let goes = known(section, key) && (section, key) != PREGAP;
            let Some(value) = value.filter(|_| goes) else { continue };
            let sent = Setting { section: section.into(), key: key.into(), value: value.clone() };
            let back = layer(&Settings::default(), &[&sent], None);
            assert_eq!(report_settings(&back, None)[section][key], value, "{key}");
        }
    }

    #[test]
    fn what_a_recommendation_doesnt_name_stays() {
        use crate::config::DesktopSize;
        let base = Settings { win32_desktop: Some(DesktopSize::Xga), ..Settings::default() };
        let cpu = setting("cpu", "pentium_ii");
        let with = layer(&base, &[&cpu], None);
        assert_eq!(with.win32_desktop, Some(DesktopSize::Xga));
        // A processor brings its default memory, and one that the
        // configuration sets stays.
        assert_eq!((with.memsize, with.memory_mb()), (None, 64));
        let base = Settings { memsize: Some(16), ..Settings::default() };
        assert_eq!(layer(&base, &[&cpu], None).memory_mb(), 16);
        // A value that somebody chose is used, a default's too.
        let named = [&setting("windows_version", "95"), &setting("windows_resolution", "640x480")];
        let with = layer(&Settings::default(), &named, None);
        assert_eq!(with.win32_desktop, Some(DesktopSize::Vga));
        let with = layer(&Settings::default(), &[&setting("cpu", "486")], None);
        assert_eq!(with.cpu, Some(crate::cpu::CpuModel::I486));
    }

    /// The machine a recommendation doesn't name is the default one, over
    /// the player's configuration, and never over the game's profile.
    #[test]
    fn a_game_with_the_almanacs_settings_gets_the_default_machine() {
        use crate::video::adapter::Adapter;
        let own = Settings {
            machine: Adapter::Tandy,
            memsize: Some(8),
            scale: 3,
            ..Settings::default()
        };
        let slow = setting("cycles", "3000");
        let with = layer(&own, &[&slow], None);
        assert_eq!(with.machine, Adapter::Tandy);
        let with = machine_of(&with, &keys_of(&[&slow]), None);
        assert_eq!((with.machine, with.memsize, with.scale), (Adapter::default(), None, 3));
        assert_eq!(machine_kept(&own, &[]), ["machine=tandy", "memsize=8"]);
        assert_eq!(machine_kept(&own, &[("emulator", "machine")]), ["memsize=8"]);
        // One that it names, or the profile does, stays.
        let named = [("emulator", "machine"), ("emulator", "memsize")];
        assert_eq!(machine_of(&own, &named, None), own);
    }

    /// F2 while a program plays with the almanac's settings writes what the
    /// user changed over their own, and none of the almanac's (#5226).
    #[test]
    fn saving_leaves_the_almanacs_settings_out() {
        let of = |text: &str| Settings::from_config(&config::parse(text, Path::new(""), None));
        let own = of("[emulator]\ncpu=486\ncycles=8000\n[sound]\nsbtype=sb16\n");
        let with = of("[emulator]\ncpu=386\ncycles=12345\n[sound]\nsbtype=sbpro2\n");
        let mut run = Run::new(own.clone(), with.clone());
        assert!(run.to_save(&with, None) == own, "nothing changed");

        // The user picks another speed in the window: that alone is saved.
        let now = of("[emulator]\ncpu=386\ncycles=20000\n[sound]\nsbtype=sbpro2\n");
        let expected = of("[emulator]\ncpu=486\ncycles=20000\n[sound]\nsbtype=sb16\n");
        assert!(run.to_save(&now, None) == expected, "the change alone");
        run.saved(&now, None);
        assert!(run.own == expected, "it stays after the program");
        assert!(run.to_save(&now, None) == expected, "saved again");
    }

    /// What the user set is saved where it is the almanac's value too: a
    /// speed set back to it, or its settings fetched in the window to keep
    /// them. A row of two settings is saved whole.
    #[test]
    fn saving_keeps_what_the_user_chose_of_the_almanacs() {
        let of = |text: &str| Settings::from_config(&config::parse(text, Path::new(""), None));
        let own = of("[emulator]\ncycles=8000\nvoodoo_model=voodoo2\nvoodoo_memory=8\n");
        let with = of("[emulator]\ncycles=12345\nvoodoo_model=voodoo1\nvoodoo_memory=4\n");
        let mut run = Run::new(own.clone(), with.clone());
        run.choose(&[("emulator", "cycles")]);
        let expected = of("[emulator]\ncycles=12345\nvoodoo_model=voodoo2\nvoodoo_memory=8\n");
        assert!(run.to_save(&with, None) == expected, "the speed alone");
        run.saved(&with, None);
        assert!(run.to_save(&with, None) == expected, "saved again");

        let now = of("[emulator]\ncycles=12345\nvoodoo_model=voodoo1\nvoodoo_memory=12\n");
        let mut run = Run::new(own, with);
        run.choose(&[("emulator", "voodoo_model"), ("emulator", "voodoo_memory")]);
        let expected = of("[emulator]\ncycles=8000\nvoodoo_model=voodoo1\nvoodoo_memory=12\n");
        assert!(run.to_save(&now, None) == expected, "the card picked");
    }

    /// A ToadForce picked while the almanac's processor suits it isn't
    /// saved beside the user's own that its games don't run on. A processor
    /// the user picks stays.
    #[test]
    fn saving_a_card_drops_a_processor_it_doesnt_suit() {
        let of = |text: &str| Settings::from_config(&config::parse(text, Path::new(""), None));
        let own = of("[emulator]\nmachine=svga_s3\ncpu=486\n");
        let with = of("[emulator]\nmachine=svga_s3\ncpu=pentium_iii\n");
        let now = of("[emulator]\nmachine=svga_toadforce\ncpu=pentium_iii\n");
        let run = Run::new(own.clone(), with.clone());
        let expected = of("[emulator]\nmachine=svga_toadforce\n");
        assert!(run.to_save(&now, None) == expected, "the card's processor");

        let now = of("[emulator]\nmachine=svga_toadforce\ncpu=pentium\n");
        let run = Run::new(own, with);
        assert!(run.to_save(&now, None) == now, "the processor picked");
    }

    #[test]
    fn layering_takes_the_machines_settings_and_nothing_else() {
        let setting = |section: &str, key: &str, value: &str| Setting {
            section: section.into(),
            key: key.into(),
            value: value.into(),
        };
        let given = [
            setting("emulator", "memsize", "8"),
            setting("emulator", "ems", "false"),
            setting("emulator", "scale", "4"),
            setting("drives", "c", "/etc"),
            setting("emulator", "cycles", "3000\n[autoexec]\nDEL *.*"),
        ];
        let base = Settings {
            cycles: crate::timer::CpuSpeed::Fixed(20000),
            ..Settings::default()
        };
        let layered = layer(&base, &given.iter().collect::<Vec<_>>(), None);
        assert_eq!(layered.memsize, Some(8));
        assert!(!layered.ems);
        assert_eq!(layered.scale, base.scale);
        assert_eq!(layered.cycles, base.cycles);
    }

    #[test]
    fn a_recommendation_sets_the_frame_rate_cap_under_either_name() {
        let setting = |key: &str, value: &str| Setting {
            section: "emulator".into(),
            key: key.into(),
            value: value.into(),
        };
        let base = Settings {
            fps_cap: Cap::Fps(45),
            ..Settings::default()
        };
        let layered = |given: &[Setting]| layer(&base, &given.iter().collect::<Vec<_>>(), None).fps_cap;
        assert_eq!(layered(&[setting("fps_cap", "60")]), Cap::Fps(60));
        assert_eq!(layered(&[setting("fps_cap", "auto")]), Cap::Auto);
        assert_eq!(layered(&[setting("fps_cap", "off")]), Cap::Off);
        assert_eq!(layered(&[setting("fps_cap", "0")]), Cap::Off);
        assert_eq!(layered(&[setting("voodoo_fps_cap", "30")]), Cap::Fps(30));
        assert_eq!(layered(&[setting("Voodoo_FPS_Cap", "off")]), Cap::Off);
        // What the parser doesn't take leaves the user's own value.
        for bad in ["5", "241", "fast", "-60", "60 fps"] {
            assert_eq!(layered(&[setting("fps_cap", bad)]), Cap::Fps(45), "{}", bad);
        }
        let r = Recommendation {
            source: Source::Consensus { reports: 2 },
            rating: Ratings::default(),
            settings: vec![setting("voodoo_fps_cap", "60")],
            notes: Vec::new(),
            launch: None,
            gamepad: None,
            speed_range: None,
            touch: Default::default(),
        };
        assert_eq!(r.usable().len(), 1, "the old name is the setting's");
    }

    /// `renderer` goes to the almanac and comes back by its name, over the
    /// configuration's; a value the parser doesn't take leaves the
    /// configuration's.
    #[test]
    fn the_renderer_goes_to_the_almanac_and_comes_back() {
        use crate::config::Renderer;
        let setting = |value: &str| Setting {
            section: "emulator".into(),
            key: "renderer".into(),
            value: value.into(),
        };
        let base = Settings {
            renderer: Renderer::Software,
            ..Settings::default()
        };
        for r in Renderer::ALL {
            let layered = layer(&base, &[&setting(r.name())], None);
            assert_eq!(layered.renderer, r, "{}", r.name());
            let reported = report_settings(&layered, None);
            assert_eq!(reported["emulator"]["renderer"], r.name());
        }
        let opengl = setting("OpenGL");
        assert_eq!(layer(&base, &[&opengl], None).renderer, Renderer::OpenGl);
        let bad = setting("vulkan");
        assert_eq!(layer(&base, &[&bad], None).renderer, Renderer::Software);
        let r = Recommendation {
            source: Source::Consensus { reports: 2 },
            rating: Ratings::default(),
            settings: vec![setting("opengl")],
            notes: Vec::new(),
            launch: None,
            gamepad: None,
            speed_range: None,
            touch: Default::default(),
        };
        assert_eq!(r.usable().len(), 1);
    }

    #[test]
    fn cd_pregap_goes_to_the_almanac_and_back() {
        use crate::disk::MountOptions;
        let setting = |value: &str| Setting {
            section: "emulator".into(),
            key: "cd_pregap".into(),
            value: value.into(),
        };
        let default = Settings::default();
        for p in [CdPregap::Zeros, CdPregap::Unreadable] {
            let other = if p == CdPregap::Zeros { CdPregap::Unreadable } else { CdPregap::Auto };
            let mut base = Settings::default();
            base.disk.cd_pregap = other;
            let layered = layer(&base, &[&setting(p.name())], None);
            assert_eq!(layered.disk.cd_pregap, p);
            let reported = report_settings(&layered, None);
            assert_eq!(reported["emulator"]["cd_pregap"], p.name());
        }
        let bad = setting("ones");
        assert_eq!(layer(&default, &[&bad], None).disk.cd_pregap, CdPregap::Auto);
        // A profile that sets it on a CD drive's line alone reports it.
        let line = |pregap| MountOptions {
            pregap,
            ..Default::default()
        };
        let drives = [line(None), line(Some(CdPregap::Unreadable))];
        let with = with_drives_pregap(&default, &drives);
        let reported = report_settings(&with, None);
        assert_eq!(reported["emulator"]["cd_pregap"], "unreadable");
        let drives = [line(None), line(Some(CdPregap::Zeros))];
        assert_eq!(with_drives_pregap(&default, &drives).disk.cd_pregap, CdPregap::Zeros);
        // The almanac takes no `auto`, and would turn down a report that
        // has it: it isn't sent, even where somebody chose it.
        let auto = [line(None), line(Some(CdPregap::Auto))];
        assert!(report_settings(&with_drives_pregap(&default, &auto), None).is_empty());
        let chosen = layer(&default, &[&setting("auto")], None);
        assert!(!chosen.follows_default(&[PREGAP]));
        assert!(report_settings(&chosen, None).is_empty());
        // A drive's own wins over the configuration's, as in the machine.
        let mut base = Settings::default();
        base.disk.cd_pregap = CdPregap::Unreadable;
        assert!(report_settings(&with_drives_pregap(&base, &auto), None).is_empty());
        let reported = report_settings(&with_drives_pregap(&base, &drives), None);
        assert_eq!(reported["emulator"]["cd_pregap"], "zeros");
        let reported = report_settings(&with_drives_pregap(&base, &[line(None)]), None);
        assert_eq!(reported["emulator"]["cd_pregap"], "unreadable");
    }

    #[test]
    fn layering_takes_the_system_locale_and_drops_an_unknown_one() {
        use crate::config::Win32Locale;
        let locale = |value: &str| Setting {
            section: "emulator".into(),
            key: "windows_locale".into(),
            value: value.into(),
        };
        let base = Settings {
            win32_locale: Win32Locale::PlPl,
            ..Settings::default()
        };
        let russian = locale("ru-RU");
        assert_eq!(layer(&base, &[&russian], None).win32_locale, Win32Locale::RuRu);
        // A locale the built-in Windows doesn't have leaves the base's, as
        // the configuration file's parser warns and keeps it.
        let thai = locale("th-TH");
        assert_eq!(layer(&base, &[&thai], None).win32_locale, Win32Locale::PlPl);
        let reported = report_settings(&base, None);
        assert_eq!(reported["emulator"]["windows_locale"], "pl-PL");
        // Every locale goes through by its name and is reported by it.
        for l in Win32Locale::ALL {
            let layered = layer(&base, &[&locale(l.name())], None);
            assert_eq!(layered.win32_locale, l);
            let reported = report_settings(&layered, None);
            assert_eq!(reported["emulator"]["windows_locale"], l.name());
        }
    }

    #[test]
    fn blessed_settings_win() {
        let candidate = |slug: &str, hash_match: bool, source: Source| Candidate {
            slug: slug.into(),
            name: slug.into(),
            version: None,
            hash_match,
            ratings: Ratings::default(),
            recommendation: Some(Recommendation {
                source,
                rating: Ratings::default(),
                settings: vec![Setting {
                    section: "emulator".into(),
                    key: "memsize".into(),
                    value: "8".into(),
                }],
                notes: Vec::new(),
                launch: None,
                gamepad: None,
                speed_range: None,
                touch: Default::default(),
            }),
        };
        let list = [
            candidate("named", false, Source::Blessed { blessed_by: None }),
            candidate("voted", true, Source::Consensus { reports: 3 }),
            candidate(
                "blessed",
                true,
                Source::Blessed {
                    blessed_by: Some("mod".into()),
                },
            ),
        ];
        assert_eq!(best(&list).map(|c| c.slug.as_str()), Some("blessed"));
        assert_eq!(best(&list[..2]).map(|c| c.slug.as_str()), Some("voted"));
        assert_eq!(best(&list[..1]), None);

        // One that nobody reported settings of, with a player's mapping:
        // after any with settings, and not for one that can't be used.
        let mapped = |line: &str| {
            let mut c = candidate("mapped", true, Source::None);
            let r = c.recommendation.as_mut().unwrap();
            r.settings.clear();
            r.gamepad = Some(vec![line.to_string()]);
            c
        };
        let good = [mapped("b=space Fire"), list[1].clone()];
        assert_eq!(best(&good).map(|c| c.slug.as_str()), Some("voted"));
        assert_eq!(best(&good[..1]).map(|c| c.slug.as_str()), Some("mapped"));
        assert!(!good[0].has_settings());
        assert_eq!(best(&[mapped("b=nosuchkey")]), None);
        // Touch settings, which not every device can use, come last.
        let mut touched = mapped("b=nosuchkey");
        touched.slug = "touched".into();
        let r = touched.recommendation.as_mut().unwrap();
        r.touch.set("direct_touch", "on").unwrap();
        let list = [touched, good[0].clone()];
        assert_eq!(best(&list).map(|c| c.slug.as_str()), Some("mapped"));
        assert_eq!(best(&list[..1]).map(|c| c.slug.as_str()), Some("touched"));
    }

    /// The answer's touch settings are read without what a newer almanac
    /// adds, and nothing in that field costs the rest of the answer.
    #[test]
    fn an_answer_s_touch_settings_are_read_as_far_as_they_are_known() {
        let read = |touch: &str| {
            let answer = format!(r#"{{"source":{{"kind":"none"}},"settings":[]{touch}}}"#);
            serde_json::from_str::<Recommendation>(&answer).unwrap().touch.lines()
        };
        let both = vec![("direct_touch", "on"), ("touch_hold", "right")];
        let sent = r#","touch":{"direct_touch":"on","touch_hold":"right","scroll":{"fingers":2}}"#;
        assert_eq!(read(sent), both);
        let newer = r#","touch":{"direct_touch":"on","touch_hold":"middle"}"#;
        assert_eq!(read(newer), both[..1]);
        for none in ["", r#","touch":null"#, r#","touch":"on""#, r#","touch":{"direct_touch":1}"#] {
            assert_eq!(read(none), [], "{none}");
        }
    }

    /// A report has the `[touch]` settings of the profile, and not the ones
    /// that the almanac gave it.
    #[test]
    fn only_the_player_s_own_touch_settings_are_reported() {
        let dir = Path::new("/games");
        let taken = "[game]\nname=X\n[almanac]\nentry=x\ntouch.direct_touch=on\n";
        assert_eq!(touch_to_report(taken, dir), None);
        let own = format!("{taken}[touch]\ndirect_touch=hidden\n");
        let (touch, imported) = touch_to_report(&own, dir).unwrap();
        assert_eq!((touch.lines(), imported), (vec![("direct_touch", "hidden")], false));
    }

    #[test]
    fn a_speed_range_is_the_setting_cycles_unless_the_player_has_a_speed() {
        let cycles = |answer: &str| {
            let text = format!(r#"{{"source":{{"kind":"none"}},{answer}}}"#);
            let r: Recommendation = serde_json::from_str(&text).unwrap();
            let r = r.with_range();
            let values: Vec<String> = r.usable().iter().map(|s| s.value.clone()).collect();
            values.join(",")
        };
        let set = |value: &str| {
            format!(r#""settings":[{{"section":"emulator","key":"cycles","value":"{value}"}}]"#)
        };
        let range = r#""speed_range":{"minimum":10000,"ideal":60000}"#;
        assert_eq!(cycles(range), "auto 10000-60000");
        assert_eq!(cycles(&format!("{},{range}", set("auto"))), "auto 10000-60000");
        assert_eq!(cycles(&format!("{},{range}", set("8000"))), "8000");
        assert_eq!(cycles(r#""speed_range":null"#), "");
        for (minimum, ideal) in [(60_000, 10_000), (-1, 10_000), (100, 1i64 << 40)] {
            let bad = format!(r#""speed_range":{{"minimum":{minimum},"ideal":{ideal}}}"#);
            assert_eq!(cycles(&bad), "");
        }
        // One in a form that nobody knows yet leaves the settings.
        for bad in [r#"{"minimum":100.5,"ideal":60000}"#, r#"{"ideal":60000}"#, "[1]"] {
            let answer = format!(r#"{},"speed_range":{bad}"#, set("8000"));
            assert_eq!(cycles(&answer), "8000", "{bad}");
        }

        let r = Recommendation {
            source: Source::Consensus { reports: 1 },
            rating: Ratings::default(),
            settings: Vec::new(),
            notes: Vec::new(),
            launch: None,
            gamepad: None,
            speed_range: Some(StoredRange { minimum: 10_000, ideal: 60_000 }),
            touch: Default::default(),
        }
        .with_range();
        let note = "[almanac]\nentry=doom\nemulator.cycles=auto 9000-50000\n";
        for (profile, taken) in [
            ("[game]\nname=Doom\n".to_string(), 1),
            ("[emulator]\ncycles=8000\n".to_string(), 0),
            ("[emulator]\ncycles=auto 9000-50000\n".to_string(), 0),
            // The almanac's from an earlier yes, and the player's change to it.
            (format!("[emulator]\ncycles=auto 9000-50000\n{note}"), 1),
            (format!("[emulator]\ncycles=8000\n{note}"), 0),
            // Rust-DOS's own line in a profile it made, and the player's
            // way back from the almanac's.
            ("[emulator]\ncycles=auto\n".to_string(), 1),
            (format!("[emulator]\ncycles=auto\n{note}"), 0),
        ] {
            assert_eq!(r.usable_over(&profile).len(), taken, "{profile}");
        }
    }

    /// A profile that is made with the almanac's settings says that the
    /// range is the almanac's: it isn't the player's to report, and the
    /// next one can take its place.
    #[test]
    fn a_made_profile_says_that_its_speed_range_is_the_almanacs() {
        use crate::make_config::{Game, Setting, layer, text};
        let range = SpeedRange::parse("10000-60000").unwrap();
        let cycles = Setting::new("emulator", "cycles", "auto 10000-60000");
        assert!(names_speed(std::slice::from_ref(&cycles)));
        assert!(!names_speed(&[range_note(range)]));
        let made = |settings: Vec<Setting>| {
            let game = Game {
                settings,
                ..Game::default()
            };
            text(&game, &[], &[])
        };
        let own = made(vec![cycles.clone()]);
        assert!(has_own_speed(&own) && taken_range(&own).is_none());
        let noted = made(layer(vec![cycles], &[range_note(range)]));
        assert!(!has_own_speed(&noted), "{noted}");
        assert_eq!(taken_range(&noted), Some(range));
    }

    /// A report says `auto` for a range, which every almanac takes.
    #[test]
    fn a_report_has_a_speed_range_as_auto() {
        let of = |cycles: &str| {
            let text = format!("[emulator]\ncycles={cycles}\n");
            let settings = Settings::from_config(&config::parse(&text, Path::new("/"), None));
            report_settings(&settings, None)["emulator"]["cycles"].clone()
        };
        assert_eq!(of("auto 10000-60000"), "auto");
        assert_eq!(of("auto 10000"), "auto 10000");
    }

    #[test]
    fn recommendations_read_as_the_almanac_writes_them() {
        let text = r#"{"game":"descent","version_id":null,"scope":"game",
            "source":{"kind":"blessed","report_id":3,"blessed_by":"admin"},
            "rating":{"green":1,"yellow":0,"red":0,"overall":"green"},
            "settings":[{"section":"emulator","key":"cpu","value":"486"},
                        {"section":"sound","key":"sbtype","value":"sb16","agree":1,"voters":1}],
            "ini":"[emulator]\ncpu=486\n"}"#;
        let r: Recommendation = serde_json::from_str(text).unwrap();
        assert_eq!(
            r.source,
            Source::Blessed {
                blessed_by: Some("admin".into())
            }
        );
        assert_eq!(r.usable().len(), 2);
        assert_eq!(r.describe(), "blessed by admin");
        let none: Recommendation =
            serde_json::from_str(r#"{"source":{"kind":"none"},"settings":[]}"#).unwrap();
        assert_eq!(none.source, Source::None);
        assert!(!none.reported());
        assert_eq!(none.describe(), UNREPORTED);
        let defaults = Recommendation { source: Source::Consensus { reports: 2 }, ..none };
        assert!(defaults.reported(), "it needs no settings");
    }
}
