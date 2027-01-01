//! A configuration's known-good settings: the settings it had when
//! someone validated that the game runs well with it, kept in the
//! metadata file beside it (metadata.rs) to tell, as the game starts,
//! whether the configuration still has them, and to put them back.
//!
//! ```ini
//! [configuration]
//! known_good=true
//! config_hash=sha256:<hex>
//!
//! [known_good]
//! emulator.cpu=pentium_ii
//! emulator.machine=svga_voodoo3
//! ```
//!
//! `[known_good]` lists the configuration's canonical settings, one
//! `section.key=value` a line, sorted, and `config_hash` is the SHA-256
//! of that list. A setting counts if changing it can change what the
//! emulated machine or the game does; the front end's preferences
//! (window, picture filters, volumes, hotkeys, mouse and gamepad
//! handling, the VR view), host paths and `[gamepad]` don't. The list
//! comes from the parsed settings, so comments, order, whitespace, line
//! endings and whether a default is written out don't change it: it has
//! the settings that differ from rust-dos's defaults, the drives by
//! letter, type and options (not their host paths), `[game]`'s
//! `windows`, and the `[autoexec]` and `[launch]` lines.

use std::collections::BTreeMap;
use std::path::Path;

use crate::config::{self, Settings};
use crate::metadata::Metadata;

/// The metadata section of the known-good settings.
pub const SECTION: &str = "known_good";

/// Sections whose settings are all the player's preferences.
const PREFERENCE_SECTIONS: [&str; 5] = ["mixer", "achievements", "shell", "vr", "hotkeys"];

/// Settings that are the front end's or the player's, or name host files
/// and devices, which differ from one computer to the next.
const PREFERENCES: &[(&str, &str)] = &[
    // The window and how the picture is shown.
    ("emulator", "scale"),
    ("emulator", "fullscreen"),
    ("emulator", "aspect"),
    ("emulator", "vrr"),
    ("emulator", "ui_scale"),
    ("emulator", "filter"),
    ("emulator", "gl_api"),
    ("emulator", "upscaler"),
    ("emulator", "shader"),
    ("emulator", "crt_curvature"),
    ("emulator", "crt_glow"),
    ("emulator", "monochrome"),
    ("emulator", "monitor_effects"),
    ("emulator", "composite"),
    ("emulator", "composite_era"),
    ("emulator", "voodoo_scale"),
    ("emulator", "voodoo_scale_shader"),
    ("emulator", "voodoo_dither"),
    ("emulator", "voodoo_msaa"),
    ("emulator", "voodoo_anisotropy"),
    ("emulator", "voodoo_texture_sampling"),
    ("emulator", "voodoo_gamma"),
    ("emulator", "powervr_filter"),
    ("emulator", "toadforce_scale"),
    ("emulator", "toadforce_gamma"),
    // Recordings, logs and the front end's own.
    ("emulator", "capture_dir"),
    ("emulator", "record_ui"),
    ("emulator", "record_shader"),
    ("emulator", "windows_call_log"),
    ("emulator", "pause_in_settings"),
    ("emulator", "priority"),
    ("emulator", "version_check"),
    ("emulator", "almanac_auto_lookup"),
    ("emulator", "rewind"),
    ("emulator", "rewind_memory"),
    ("emulator", "rewind_interval"),
    ("emulator", "known_good_notice"),
    // Input.
    ("emulator", "keyboard_layout"),
    ("emulator", "mouse_autocapture"),
    ("emulator", "mouse_sensitivity"),
    ("emulator", "mouse_capture_messages"),
    ("emulator", "mouse_menu_hold"),
    ("emulator", "pad_menu_hold"),
    ("emulator", "pad_keyboard_hold"),
    ("joystick", "deadzone"),
    ("joystick", "pad"),
    ("joystick", "padmouse"),
    // Sound levels and the host's sound.
    ("sound", "hard_disk_noise"),
    ("sound", "floppy_disk_noise"),
    ("sound", "midiport"),
    // Host files and folders.
    ("emulator", "verite_rom"),
    ("emulator", "windows_dll_folder"),
    ("emulator", "windows_fonts"),
    ("sound", "awe32rom"),
    ("sound", "soundfont"),
    ("sound", "ultradir"),
    ("sound", "mt32roms"),
    ("sound", "mt32lib"),
    ("emulator", "guest_mounts"),
    ("sound", "sc55roms"),
    ("printer", "docpath"),
    ("printer", "fontpath"),
    ("printer", "device"),
    ("printer", "print_command"),
    ("printer", "open_with"),
    // Who plays online, and where.
    ("network", "online"),
    ("network", "relay"),
    ("network", "player"),
    ("network", "lan"),
    ("network", "lanhost"),
    ("network", "room"),
    ("network", "password"),
];

/// Whether the setting `section`.`key` counts.
fn counts(section: &str, key: &str) -> bool {
    !PREFERENCE_SECTIONS.contains(&section) && !PREFERENCES.contains(&(section, key))
}

/// The settings that count, as `settings` has them.
fn setting_values(settings: &Settings) -> Vec<(String, String)> {
    config::setting_entries(settings, None)
        .into_iter()
        .filter(|(section, key, _)| counts(section, key))
        .map(|(section, key, value)| (format!("{section}.{key}"), value.unwrap_or_default()))
        .collect()
}

/// The defaults of the settings that count, which a setting left out
/// falls back to.
pub fn defaults() -> BTreeMap<String, String> {
    setting_values(&Settings::default()).into_iter().collect()
}

/// The `key=value` lines of the section `name` of `text`, as
/// `config::parse` reads them: the key in lower case, without the spaces
/// around `=`. A line without `=` isn't read.
fn section_lines(text: &str, name: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = section.trim().eq_ignore_ascii_case(name);
            continue;
        }
        if !inside || line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_ascii_lowercase();
            lines.push(format!("{key}={}", value.trim()));
        }
    }
    lines
}

/// The `[autoexec]` lines that are commands, trimmed: `config::parse`
/// skips blank lines and comments, which run nothing.
fn commands(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ';']))
        .map(str::to_string)
        .collect()
}

/// A drive's type and options, without the host path, as its
/// `[drives]` line has them.
fn drive_value(spec: &crate::mount::MountSpec) -> String {
    let mut spec = spec.clone();
    spec.path = Default::default();
    let images = spec.opts.more_images.len();
    spec.opts.more_images.clear();
    spec.opts.overlay = None;
    let value = crate::mount::mount_spec_value(&spec, None);
    let mut value = value.trim_start_matches("\"\"").trim().to_string();
    if images > 0 {
        value = format!("{value} +{images} images").trim().to_string();
    }
    if value.is_empty() {
        "hdd".to_string()
    } else {
        value
    }
}

/// The canonical settings of the configuration `text` (in the folder
/// `dir`), sorted: those that count and differ from the defaults, the
/// drives, `[game]`'s `windows`, and the `[autoexec]` and `[launch]`
/// lines, numbered in order.
pub fn canonical(text: &str, dir: &Path) -> Vec<(String, String)> {
    // It may be a game's, whose drives nobody has looked at yet.
    let _off = crate::hostfs::keep_off_shares(&[dir]);
    // A file that an older rust-dos wrote whole has that one's defaults
    // written out. One that is another since is nobody's change.
    let parsed = config::parse(text, dir, None).as_main("");
    let settings = Settings::from_config(&parsed);
    let defaults = defaults();
    let mut list: Vec<(String, String)> = setting_values(&settings)
        .into_iter()
        .filter(|(key, value)| defaults.get(key) != Some(value))
        .collect();
    for spec in &parsed.drives {
        let letter = crate::disk::drive_name(spec.drive)
            .trim_end_matches(':')
            .to_string();
        list.push((format!("drives.{letter}"), drive_value(spec)));
    }
    if let Some(windows) = &parsed.game_windows {
        list.push(("game.windows".to_string(), windows.clone()));
    }
    let autoexec = commands(&config::autoexec_lines(text));
    for (i, line) in autoexec.into_iter().enumerate() {
        list.push((format!("autoexec.{:03}", i + 1), line));
    }
    for (i, line) in section_lines(text, "launch").iter().enumerate() {
        list.push((format!("launch.{:03}", i + 1), line.clone()));
    }
    list.sort();
    list
}

/// The SHA-256 of canonical settings, as `config_hash` has it.
pub fn hash(list: &[(String, String)]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for (key, value) in list {
        hasher.update(format!("{key}={value}\n").as_bytes());
    }
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

/// Whether the canonical `key` is a setting, which has a default, and not
/// a drive, `[game]`'s `windows` or a line.
fn is_setting(key: &str) -> bool {
    !["drives.", "game.", "autoexec.", "launch."]
        .iter()
        .any(|p| key.starts_with(p))
}

/// How a configuration's settings differ from its known-good ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// It has another value now.
    Changed {
        key: String,
        was: String,
        now: String,
    },
    /// It is set now, and wasn't.
    Added { key: String, now: String },
    /// It was set, and now falls back to `default` ("" for a setting
    /// whose default has no value, or for a drive or a line, which then
    /// isn't there).
    Removed {
        key: String,
        was: String,
        default: String,
    },
}

impl Difference {
    pub fn key(&self) -> &str {
        match self {
            Difference::Changed { key, .. }
            | Difference::Added { key, .. }
            | Difference::Removed { key, .. } => key,
        }
    }

    /// On one line, for the notice, the log and `known-good --check`.
    pub fn describe(&self) -> String {
        match self {
            Difference::Changed { key, was, now } => format!("{key}: {was} -> {now}"),
            Difference::Added { key, now } => format!("{key}: added ({now})"),
            Difference::Removed { key, was, .. } if !is_setting(key) => {
                format!("{key}: removed (was {was})")
            }
            Difference::Removed { key, was, default } if default.is_empty() => {
                format!("{key}: removed (was {was}, now the default)")
            }
            Difference::Removed { key, was, default } => {
                format!("{key}: removed (was {was}, now the default {default})")
            }
        }
    }
}

/// What the check of a configuration against its known-good settings
/// found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// The metadata has no known-good settings.
    Unrecorded,
    /// `[known_good]` doesn't hash to `config_hash`, or is gone: someone
    /// edited it.
    Edited,
    /// The configuration has its known-good settings.
    Matches,
    /// It doesn't, in these.
    Differs(Vec<Difference>),
}

/// The differences between the known-good settings `was` and the
/// settings `now`, both sorted.
pub fn differences(was: &[(String, String)], now: &[(String, String)]) -> Vec<Difference> {
    let was: BTreeMap<&str, &str> = was.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let now: BTreeMap<&str, &str> = now.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let defaults = defaults();
    let mut keys: Vec<&str> = was.keys().chain(now.keys()).copied().collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|key| match (was.get(key), now.get(key)) {
            (Some(a), Some(b)) if a == b => None,
            (Some(a), Some(b)) => Some(Difference::Changed {
                key: key.to_string(),
                was: a.to_string(),
                now: b.to_string(),
            }),
            (None, Some(b)) => Some(Difference::Added {
                key: key.to_string(),
                now: b.to_string(),
            }),
            (Some(a), None) => Some(Difference::Removed {
                key: key.to_string(),
                was: a.to_string(),
                default: defaults.get(key).cloned().unwrap_or_default(),
            }),
            (None, None) => None,
        })
        .collect()
}

/// Check the configuration `text` (in `dir`) against the known-good
/// settings of its metadata. A copy an import made beside a game's
/// profile has the settings of the package's configuration, which the
/// profile translates, so it has none to check the profile against.
pub fn check(meta: &Metadata, text: &str, dir: &Path) -> Check {
    if meta.copied {
        return Check::Unrecorded;
    }
    let Some(recorded) = &meta.config_hash else {
        return Check::Unrecorded;
    };
    // A hash whose `[known_good]` section was taken out was edited too.
    let Some(settings) = &meta.known_good_settings else {
        return Check::Edited;
    };
    let mut sorted = settings.clone();
    sorted.sort();
    if hash(&sorted) != *recorded || sorted != *settings {
        return Check::Edited;
    }
    let was = current_names(settings);
    let now = canonical(text, dir);
    if now == was {
        return Check::Matches;
    }
    Check::Differs(differences(&was, &now))
}

/// The canonical settings `list` under the settings' current names: a
/// list recorded before a setting was renamed (`config::OLD_NAMES`) has
/// its old name, which `canonical` no longer gives. Sorted.
fn current_names(list: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = list
        .iter()
        .map(|(key, value)| match key.split_once('.') {
            Some((section, name)) if is_setting(key) => {
                (format!("{section}.{}", config::renamed(section, name)), value.clone())
            }
            _ => (key.clone(), value.clone()),
        })
        .collect();
    out.sort();
    out
}

/// Check the configuration file `conf` against the metadata beside it;
/// None without metadata, or when `conf` can't be read.
pub fn check_file(conf: &Path) -> Option<(Metadata, Check)> {
    let (meta, _) = crate::metadata::beside(conf);
    let meta = meta?;
    let text = read_text(conf).ok()?;
    let check = check(&meta, &text, conf.parent().unwrap_or(Path::new(".")));
    Some((meta, check))
}

/// Whether somebody validated the configuration file `conf`, and it still
/// has the settings it had then.
pub fn validated(conf: &Path) -> bool {
    check_file(conf).is_some_and(|(meta, check)| meta.known_good && check == Check::Matches)
}

fn read_text(path: &Path) -> Result<String, String> {
    crate::hostfs::read(path)
        .map(|data| crate::dosstr::decode_cp437(&data))
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))
}

/// The metadata text `old` with `list` as its known-good settings:
/// `known_good=true` and `config_hash` in `[configuration]`, and the
/// `[known_good]` section, the other lines as they were.
pub fn recorded_text(old: &str, list: &[(String, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut configuration_at = None;
    for line in old.trim_start_matches('\u{feff}').lines() {
        // A copy an import made becomes the player's own.
        if out.is_empty() && line.starts_with("# Copied from the game's package") {
            continue;
        }
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            if section == SECTION {
                continue;
            }
            out.push(line.to_string());
            if section == "configuration" {
                configuration_at = Some(out.len());
            }
            continue;
        }
        if section == SECTION {
            continue;
        }
        let key = trimmed
            .split_once('=')
            .map(|(k, _)| k.trim().to_ascii_lowercase());
        if section == "configuration"
            && matches!(key.as_deref(), Some("known_good" | "config_hash"))
        {
            continue;
        }
        out.push(line.to_string());
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let ours = [
        "known_good=true".to_string(),
        format!("config_hash={}", hash(list)),
    ];
    match configuration_at {
        Some(at) => {
            for (i, line) in ours.into_iter().enumerate() {
                out.insert(at + i, line);
            }
        }
        None => {
            if !out.is_empty() {
                out.push(String::new());
            }
            out.push("[configuration]".to_string());
            out.extend(ours);
        }
    }
    out.push(String::new());
    out.push(format!("[{SECTION}]"));
    out.extend(list.iter().map(|(key, value)| format!("{key}={value}")));
    out.join("\n") + "\n"
}

/// Record the settings of the configuration file `conf` as its
/// known-good ones, in the metadata file beside it. Returns the hash.
pub fn record(conf: &Path) -> Result<String, String> {
    let text = read_text(conf)?;
    let list = canonical(&text, conf.parent().unwrap_or(Path::new(".")));
    let file = crate::metadata::path_of(conf);
    let old = match crate::hostfs::read(&file) {
        Ok(data) => crate::dosstr::decode_cp437(&data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {}", file.display(), e)),
    };
    crate::hostfs::write(&file, recorded_text(&old, &list))
        .map_err(|e| format!("cannot write {}: {}", file.display(), e))?;
    Ok(hash(&list))
}

/// The settings `current` with those that count as the known-good
/// `list` has them, the others (preferences, host paths) as they are.
pub fn restored_settings(current: &Settings, list: &[(String, String)]) -> Settings {
    let mut text = String::new();
    for (key, value) in list {
        let Some((section, key)) = key.split_once('.') else {
            continue;
        };
        if !matches!(section, "drives" | "game" | "autoexec" | "launch") {
            text.push_str(&format!("[{section}]\n{key}={value}\n"));
        }
    }
    let good = Settings::from_config(&config::parse(&text, Path::new(""), None));
    // The list has no setting at its default, chosen or not: one that is
    // there still stays as `current` says it.
    let mut keys = config::changed_values(current, &good, None);
    keys.retain(|(section, key)| counts(section, key));
    config::with_keys_of(current, &good, &keys, None)
}

/// The settings that `now` has and the known-good `list` doesn't: those
/// added since it was recorded.
pub fn added_settings(
    now: &[(String, String)],
    list: &[(String, String)],
) -> Vec<config::SettingKey> {
    let recorded: std::collections::BTreeSet<&str> = list.iter().map(|(k, _)| k.as_str()).collect();
    config::setting_entries(&Settings::default(), None)
        .into_iter()
        .filter(|(section, key, _)| counts(section, key))
        .map(|(section, key, _)| (section, key))
        .filter(|(section, key)| {
            let name = format!("{section}.{key}");
            now.iter().any(|(k, _)| *k == name) && !recorded.contains(name.as_str())
        })
        .collect()
}

/// The `[autoexec]` lines of the known-good `list`.
pub fn autoexec_of(list: &[(String, String)]) -> Vec<String> {
    list.iter()
        .filter(|(key, _)| key.starts_with("autoexec."))
        .map(|(_, value)| value.clone())
        .collect()
}

/// The differences that restoring can't undo: a drive, `[game]`'s
/// `windows` and `[launch]`, which name host paths or are the game's
/// own, are changed by hand.
pub fn by_hand(differences: &[Difference]) -> Vec<&Difference> {
    differences
        .iter()
        .filter(|d| {
            ["drives.", "game.", "launch."]
                .iter()
                .any(|p| d.key().starts_with(p))
        })
        .collect()
}

/// The configuration text `text` with its known-good settings `list`
/// put back: the settings that count and the `[autoexec]` lines, through
/// the code the settings window saves with, so comments and the other
/// lines stay.
pub fn restored_text(text: &str, dir: &Path, list: &[(String, String)]) -> String {
    let current = Settings::from_config(&config::parse(text, dir, None));
    let target = restored_settings(&current, list);
    // A setting added since loses its line, so that in a game's profile
    // the configuration below gives it again, as when it was recorded.
    let added = added_settings(&canonical(text, dir), list);
    let text = config::update_profile(text, &current, &target, &added, None);
    let autoexec = autoexec_of(list);
    if commands(&config::autoexec_lines(&text)) == autoexec {
        text
    } else {
        config::with_autoexec(&text, &autoexec)
    }
}

/// What `restore` did.
pub struct Restored {
    /// The differences the file had, those restoring left to be changed
    /// by hand among them.
    pub differences: Vec<Difference>,
    /// The settings the file had before, and has now.
    pub before: Settings,
    pub after: Settings,
    /// The settings whose lines restoring took out, as they were added
    /// since: in a game's profile, the configuration below it gives them.
    pub removed: Vec<config::SettingKey>,
}

impl Restored {
    /// The settings `current`, which the file is laid under or over (a
    /// game's profile over the main file), with what restoring changed
    /// in the file.
    pub fn applied_to(&self, current: &Settings) -> Settings {
        let changed = config::changed_keys(&self.before, &self.after, None);
        config::with_keys_of(current, &self.after, &changed, None)
    }

    /// `applied_to` for a game's profile laid over `below`: the settings
    /// whose lines restoring took out are `below`'s.
    pub fn applied_over(&self, current: &Settings, below: &Settings) -> Settings {
        config::with_keys_of(&self.applied_to(current), below, &self.removed, None)
    }
}

/// Put the known-good settings of the configuration file `conf` back.
pub fn restore(conf: &Path) -> Result<Restored, String> {
    let (meta, check) = check_file(conf).ok_or_else(|| {
        format!(
            "{} has no metadata with known-good settings",
            conf.display()
        )
    })?;
    let differences = match check {
        Check::Unrecorded => {
            return Err(format!("{} has no known-good settings", conf.display()));
        }
        Check::Edited => {
            return Err(
                "the known-good settings were edited: they don't match their hash".to_string(),
            );
        }
        Check::Matches => Vec::new(),
        Check::Differs(differences) => differences,
    };
    let data =
        crate::hostfs::read(conf).map_err(|e| format!("cannot read {}: {}", conf.display(), e))?;
    let text = crate::dosstr::decode_cp437(&data);
    let dir = conf.parent().unwrap_or(Path::new("."));
    let before = Settings::from_config(&config::parse(&text, dir, None));
    if differences.is_empty() {
        return Ok(Restored {
            differences,
            after: before.clone(),
            before,
            removed: Vec::new(),
        });
    }
    let list = current_names(&meta.known_good_settings.unwrap_or_default());
    let removed = added_settings(&canonical(&text, dir), &list);
    let new = restored_text(&text, dir, &list);
    // As the settings window saves: in the encoding the file was read in,
    // and replaced in one step, so a failed write leaves the old file.
    let bytes = match std::str::from_utf8(&data) {
        Ok(_) => new.as_bytes().to_vec(),
        Err(_) => crate::dosstr::encode_cp437(&new),
    };
    config::replace_file(conf, &bytes)?;
    let after = Settings::from_config(&config::parse(&new, dir, None));
    Ok(Restored {
        differences,
        before,
        after,
        removed,
    })
}

#[cfg(test)]
mod tests;
