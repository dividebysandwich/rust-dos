//! Writing settings, drives and `[autoexec]` back into configuration text and files.

use super::chosen::{default_is_empty, is_default, lines};
use super::settings::entries;
use super::{Config, Section, Settings, TEMPLATE, parse};
use crate::mount::{MountSpec, mount_spec_value, parse_drive_name};
use std::fs;
use std::path::Path;

/// What a line of the file is, for `update_text`.
#[derive(Debug, PartialEq)]
enum Line {
    Header(Section),
    /// `key=value` (the key in lower case), or a drive line in `[drives]`.
    Setting(String),
    /// A commented-out `#key=value`, the template's examples.
    Example(String),
    /// Blank lines, other comments, `[autoexec]` commands.
    Other,
}

/// The section and kind of every line.
fn classify(lines: &[String]) -> Vec<(Section, Line)> {
    let mut section = Section::None;
    let key_of = |section: Section, text: &str| {
        let key = text.split_once('=')?.0.trim();
        (!key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_'))
            .then(|| super::current_name(section, &key.to_ascii_lowercase()).to_string())
    };
    lines
        .iter()
        .map(|raw| {
            let line = raw.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = Section::parse(name);
                return (section, Line::Header(section));
            }
            let kind = match section {
                Section::Emulator
                | Section::Sound
                | Section::Mixer
                | Section::Joystick
                | Section::Network
                | Section::Serial
                | Section::Printer
                | Section::Achievements
                | Section::Shell
                | Section::Vr
                | Section::Vfx1
                | Section::Hotkeys
                | Section::Drives => {
                    if let Some(comment) = line.strip_prefix(['#', ';']) {
                        key_of(section, comment.trim_start_matches(['#', ';']).trim_start())
                            .map_or(Line::Other, Line::Example)
                    } else {
                        key_of(section, line).map_or(Line::Other, Line::Setting)
                    }
                }
                _ => Line::Other,
            };
            (section, kind)
        })
        .collect()
}

/// Index after the last non-blank line of the last `[section]` block, or
/// None if the file has no such section.
fn section_end(lines: &[String], layout: &[(Section, Line)], section: Section) -> Option<usize> {
    let header = layout.iter().rposition(|(_, l)| *l == Line::Header(section))?;
    let mut last = header;
    for (i, (_, line)) in layout.iter().enumerate().skip(header + 1) {
        if matches!(line, Line::Header(_)) {
            break;
        }
        if !lines[i].trim().is_empty() {
            last = i;
        }
    }
    Some(last + 1)
}

/// Where a new line of `section` goes: after the commented example of
/// `key` if there is one, else at the end of the section. Creates the
/// section, before `[autoexec]` or at the end, if the file has none.
fn insertion_point(lines: &mut Vec<String>, section: Section, key: Option<&str>) -> usize {
    let layout = classify(lines);
    if let Some(key) = key
        && let Some(i) = layout.iter().rposition(|(s, l)| *s == section && *l == Line::Example(key.to_string()))
    {
        return i + 1;
    }
    if let Some(end) = section_end(lines, &layout, section) {
        return end;
    }
    let header = format!("[{}]", section.name());
    match layout.iter().position(|(_, l)| *l == Line::Header(Section::Autoexec)) {
        Some(autoexec) => {
            lines.splice(autoexec..autoexec, [header, String::new()]);
            autoexec + 1
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(header);
            lines.len()
        }
    }
}

/// `line`, a `key=value` line, with the key `key`: a setting's line under
/// an old name (`OLD_NAMES`) gets the current one when it is written.
fn with_key(line: &str, key: &str) -> String {
    let eq = line.find('=').unwrap_or(line.len());
    let name = line[..eq].trim();
    if name.eq_ignore_ascii_case(key) {
        return line.to_string();
    }
    let indent = line.len() - line.trim_start().len();
    let gap = line[..eq].len() - line[..eq].trim_end().len();
    format!("{}{}{}{}", &line[..indent], key, &line[eq - gap..eq], &line[eq..])
}

/// `value` without line breaks, for a line of a configuration file. A
/// shortcut's arguments, and on Linux and macOS a file's name, can hold
/// some, and what follows one would be read as another line.
pub fn on_its_line(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

/// The value of a `[drives]` line for `spec`.
fn drive_value(spec: &MountSpec, home: Option<&Path>) -> String {
    on_its_line(&mount_spec_value(spec, home))
}

/// `line` (`key=value`) with a new value, keeping the key as written and
/// the spacing around the '='.
fn with_value(line: &str, value: &str) -> String {
    let eq = line.find('=').unwrap_or(line.len());
    let rest = line.get(eq + 1..).unwrap_or("");
    let gap = rest.len() - rest.trim_start().len();
    format!("{}={}{}", &line[..eq], &rest[..gap], value)
}

/// The old settings `key` of `section` took the place of, several
/// settings in one (`RENDERER_OLD_NAMES`); the renamed ones of
/// `OLD_NAMES` are `key`'s own lines.
fn replaced_names(section: Section, key: &str) -> &'static [&'static str] {
    match (section, key) {
        (Section::Emulator, "renderer") => &super::RENDERER_OLD_NAMES,
        _ => &[],
    }
}

/// Whether `line` sets one of the settings `key` of `section` took the
/// place of.
fn is_replaced(section: Section, key: &str, line: &Line) -> bool {
    matches!(line, Line::Setting(name) if replaced_names(section, key).contains(&name.as_str()))
}

/// Whether a line of `lines` sets one of the settings `key` of `section`
/// took the place of.
fn has_replaced(lines: &[String], section: Section, key: &str) -> bool {
    // Most settings took the place of none, and need no look at the file.
    !replaced_names(section, key).is_empty()
        && classify(lines)
            .into_iter()
            .any(|(s, line)| s == section && is_replaced(section, key, &line))
}

/// Set `key` in `section` to `value`: the last line that sets it gets the
/// new value, or a new line is added. With None, the lines that set it
/// are commented out. The lines of the settings `key` took the place of
/// count as its own, and only the last line that sets any of them stays:
/// an old line left after the new one would set its card again.
fn set_key(lines: &mut Vec<String>, section: Section, key: &str, value: Option<&str>) {
    let value = value.map(on_its_line);
    let layout = classify(lines);
    let setting = Line::Setting(key.to_string());
    let existing: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            layout[i].0 == section
                && (layout[i].1 == setting || is_replaced(section, key, &layout[i].1))
        })
        .collect();
    match (existing.last(), value.as_deref()) {
        (Some(&i), Some(value)) => {
            lines[i] = with_value(&with_key(&lines[i], key), value);
            for &old in existing.iter().rev() {
                if old != i && is_replaced(section, key, &layout[old].1) {
                    lines.remove(old);
                }
            }
        }
        (Some(_), None) => {
            for i in existing {
                lines[i] = format!("#{}", lines[i]);
            }
        }
        (None, Some(value)) => {
            let at = insertion_point(lines, section, Some(key));
            lines.insert(at, format!("{}={}", key, value));
        }
        (None, None) => {}
    }
}

/// `text` read for its settings alone. Reading a drive's line looks for its
/// folder or image, and one on another computer is left alone here: a
/// profile can have a drive that nobody has allowed yet.
fn parse_settings(text: &str, base_dir: &Path, home: Option<&Path>) -> Config {
    let _off = crate::hostfs::keep_off_shares(&[]);
    parse(text, base_dir, home)
}

/// Write a `shader=xbrz` line, if it is what sets the upscaler, as the two
/// settings it stands for, so that either can change without the other.
fn split_xbrz_shader(lines: &mut Vec<String>) {
    let config = parse_settings(&lines.join("\n"), Path::new("."), None);
    if let Some(upscaler) = config.shader_upscaler {
        set_key(lines, Section::Emulator, "shader", Some("none"));
        set_key(lines, Section::Emulator, "upscaler", Some(upscaler.name()));
    }
}

/// The configuration `text` of a package, with `almanac_auto_lookup=off`
/// in place of an `almanac_auto=false`: the package's maker wants no
/// lookup, where a player's file has that line from any save
/// (`Config::almanac_auto`).
pub(crate) fn keep_package_almanac(text: &str) -> String {
    let config = parse_settings(text, Path::new("."), None);
    if config.almanac_auto != Some(false) || config.almanac.is_some() {
        return text.to_string();
    }
    edit_text(text, &[], None, |lines| {
        set_key(lines, Section::Emulator, "almanac_auto_lookup", Some("off"));
    })
}

/// Take out `almanac_auto`, which `almanac_auto_lookup` replaces: `true`
/// becomes `almanac_auto_lookup=apply`, and `false` doesn't count
/// (`Config::almanac_auto`). An `almanac` line that doesn't count goes too
/// (`overridden_almanac`), before a new value could go into it.
fn replace_almanac_auto(lines: &mut Vec<String>) {
    let overridden = super::rename::overridden_almanac(lines.join("\n").as_bytes());
    for index in overridden.into_iter().rev() {
        lines.remove(index);
    }
    let config = parse_settings(&lines.join("\n"), Path::new("."), None);
    if config.almanac_auto == Some(true) && config.almanac.is_none() {
        set_key(lines, Section::Emulator, "almanac_auto_lookup", Some("apply"));
    }
    let layout = classify(lines);
    let old = |(section, line): &(Section, Line)| {
        *section == Section::Emulator
            && matches!(line, Line::Setting(key) if key == "almanac_auto")
    };
    let mut keep = layout.iter().map(|line| !old(line));
    lines.retain(|_| keep.next().unwrap_or(true));
}

/// Set the `[drives]` line of `drive` to `spec`: the last line for the
/// drive gets the new value, or a line is added after the other drives.
/// With None, the drive's lines are removed, but C: gets `C=`: without a
/// line it would be the current folder at the next start, not empty.
fn set_drive(lines: &mut Vec<String>, drive: u8, spec: Option<&MountSpec>, home: Option<&Path>) {
    let value = match spec {
        Some(spec) => Some(drive_value(spec, home)),
        None => (drive == crate::disk::DRIVE_C).then(String::new),
    };
    let layout = classify(lines);
    let is_drive = |(s, l): &(Section, Line)| {
        *s == Section::Drives && matches!(l, Line::Setting(k) if parse_drive_name(k).is_some())
    };
    let existing: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            is_drive(&layout[i])
                && matches!(&layout[i].1, Line::Setting(k) if parse_drive_name(k) == Some(drive))
        })
        .collect();
    match (existing.last(), value) {
        (Some(&i), Some(value)) => {
            lines[i] = with_value(&lines[i], &value).trim_end().to_string()
        }
        (Some(_), None) => {
            for &i in existing.iter().rev() {
                lines.remove(i);
            }
        }
        (None, Some(value)) => {
            let line = format!("{}={}", crate::disk::drive_key(drive), value);
            let at = match layout.iter().rposition(is_drive) {
                Some(last) => last + 1,
                None => insertion_point(lines, Section::Drives, None),
            };
            lines.insert(at, line);
        }
        (None, None) => {}
    }
}

/// Whether a line of `lines` sets `key` in `section`.
pub(super) fn has_key(lines: &[String], section: Section, key: &str) -> bool {
    let setting = Line::Setting(key.to_string());
    classify(lines).into_iter().any(|(s, line)| s == section && line == setting)
}

/// A setting as a configuration file names it: its section and its key.
pub type SettingKey = (&'static str, &'static str);

/// The settings that a line of the file `text` sets, under their current
/// names.
pub fn set_keys(text: &str) -> Vec<SettingKey> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    split_xbrz_shader(&mut lines);
    replace_almanac_auto(&mut lines);
    let layout = classify(&lines);
    let sets = |section: Section, key: &str| {
        layout.iter().any(|(s, line)| {
            *s == section
                && (matches!(line, Line::Setting(name) if name == key)
                    || is_replaced(section, key, line))
        })
    };
    entries(&Settings::default(), None)
        .into_iter()
        .filter(|&(section, key, _)| sets(section, key))
        .map(|(section, key, _)| (section.name(), key))
        .collect()
}

/// `text`, a game's profile, with a line `default` for each of `keys` that
/// it doesn't name and `settings` has at the default: whatever the
/// configuration gets later stays under it.
pub fn with_named_defaults(text: &str, settings: &Settings, keys: &[SettingKey]) -> String {
    let own = set_keys(text);
    let named = |key: &SettingKey| {
        keys.contains(key) && !own.contains(key) && settings.follows_default(&[*key])
    };
    edit_text(text, &[], None, |text| {
        for (section, key, value) in lines(&Settings::default(), None) {
            if named(&(section.name(), key)) {
                set_key(text, section, key, value.as_deref());
            }
        }
    })
}

/// `with_named_defaults` for the profile at `path`, in the encoding it has.
pub fn name_defaults(
    path: &Path,
    settings: &Settings,
    keys: &[SettingKey],
) -> Result<(), String> {
    let (text, encoding) = read_or_template(path)?;
    let named = with_named_defaults(&text, settings, keys);
    replace_file(path, &encoding.encode(&named))
}

/// Write the configuration file at `path` as `change` makes its text, in
/// the encoding it has.
pub fn change_text(path: &Path, change: impl FnOnce(&str) -> String) -> Result<(), String> {
    let (text, encoding) = read_or_template(path)?;
    replace_file(path, &encoding.encode(&change(&text)))
}

/// The settings that `a` and `b` would write differently: also one that
/// somebody chose and that equals the other's default.
pub fn changed_keys(a: &Settings, b: &Settings, home: Option<&Path>) -> Vec<SettingKey> {
    differing(lines(a, home), lines(b, home))
}

/// The settings whose values differ between `a` and `b`, whoever chose
/// them.
pub fn changed_values(a: &Settings, b: &Settings, home: Option<&Path>) -> Vec<SettingKey> {
    differing(entries(a, home), entries(b, home))
}

type Entries = Vec<(Section, &'static str, Option<String>)>;

fn differing(a: Entries, b: Entries) -> Vec<SettingKey> {
    a.into_iter()
        .zip(b)
        .filter(|((_, _, a), (_, _, b))| a != b)
        .map(|((section, key, _), _)| (section.name(), key))
        .collect()
}

/// `settings` with the settings `keys` as `base` has them.
pub fn with_keys_of(
    settings: &Settings,
    base: &Settings,
    keys: &[SettingKey],
    home: Option<&Path>,
) -> Settings {
    let mut text = String::new();
    for ((section, key, own), (_, _, theirs)) in
        lines(settings, home).into_iter().zip(lines(base, home))
    {
        let value = if keys.contains(&(section.name(), key)) { theirs } else { own };
        // A setting without a value has no line, as in a file.
        if let Some(value) = value {
            text.push_str(&format!("[{}]\n{}={}\n", section.name(), key, value));
        }
    }
    let mut new = Settings::from_config(&parse(&text, Path::new(""), home));
    // Not among `entries`.
    new.serial.phonebook = settings.serial.phonebook.clone();
    // Reading a file leaves out an Ultrasound or an AdLib Gold on another
    // card's ports (`SoundConfig::check`). `settings` can have one, which
    // the settings window only warns of.
    let sound = |key| {
        if keys.contains(&(Section::Sound.name(), key)) {
            &base.sound
        } else {
            &settings.sound
        }
    };
    new.sound.gus.enabled = sound("gus").gus.enabled;
    new.sound.adlibgold_installed = sound("adlibgold").adlibgold_installed;
    for key in [("sound", "gus"), ("sound", "adlibgold")] {
        let from = if keys.contains(&key) { base } else { settings };
        new.chosen.take(key, &from.chosen);
    }
    new
}

/// A change to `[drives]`: the drive's new mount, or None for no drive.
pub type DriveChange = (u8, Option<MountSpec>);

/// `original` with `write` done to its lines and the drive changes written
/// into it, keeping its byte order mark and line ends.
fn edit_text(
    original: &str,
    drives: &[DriveChange],
    home: Option<&Path>,
    write: impl FnOnce(&mut Vec<String>),
) -> String {
    let (bom, text) = match original.strip_prefix('\u{FEFF}') {
        Some(rest) => ("\u{FEFF}", rest),
        None => ("", original),
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let final_newline = text.is_empty() || text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();

    split_xbrz_shader(&mut lines);
    replace_almanac_auto(&mut lines);
    write(&mut lines);
    for (drive, spec) in drives {
        set_drive(&mut lines, *drive, spec.as_ref(), home);
    }

    let mut out = format!("{}{}", bom, lines.join(newline));
    if final_newline && !lines.is_empty() {
        out.push_str(newline);
    }
    out
}

/// `settings` with `entries` (section, key, value) of a configuration file
/// set over them, as a file with these lines after its own would have
/// them: a game's CONFIG -SET. Relative paths are from `base_dir`. The
/// warnings say what of the entries wasn't taken.
pub fn with_entries(
    settings: &Settings,
    entries: &[(String, String, String)],
    base_dir: &Path,
    home: Option<&Path>,
) -> (Settings, Vec<String>) {
    let base = update_text("", &Settings::default(), settings, &[], home);
    let own: String = entries
        .iter()
        .map(|(section, key, value)| format!("[{}]\n{}={}\n", section, key, value))
        .collect();
    let config = parse(&format!("{}\n{}", base, own), base_dir, home);
    // The entries are a layer over the settings: their renderer is their
    // own lines' alone, which replaces the settings' (`Config::renderer`).
    let entries_alone = parse(&own, base_dir, home);
    let layered_deprecation = config.renderer().and_then(|r| config.renderer_deprecation(r));
    // What the entries brought: the settings' own were taken before. The
    // line numbers are of no file.
    let before = parse(&base, base_dir, home).warnings;
    let mut warnings: Vec<String> = config
        .warnings
        .iter()
        .filter(|w| !before.contains(w) && layered_deprecation.as_ref() != Some(*w))
        .chain(entries_alone.renderer().and_then(|r| entries_alone.renderer_deprecation(r)).iter())
        .map(|w| {
            w.split_once(": ")
                .filter(|(at, _)| at.starts_with("line "))
                .map_or(w.as_str(), |(_, rest)| rest)
                .to_string()
        })
        .collect();
    let mut new = Settings::from_config(&config);
    new.renderer = entries_alone.renderer_over(settings.renderer);
    // `update_text` writes no `[phonebook]`: the settings' numbers go
    // after the entries' own, as the first line of a number is dialed.
    new.serial.phonebook.extend_from_slice(&settings.serial.phonebook);
    // Entries that ask for two renderers together aren't taken, and the
    // renderer stays as it was.
    if let Some(error) = entries_alone.renderer_conflict(|_| "the setting".to_string()) {
        warnings.push(error);
    }
    (new, warnings)
}

/// `original` with what changed from `baseline` to `settings`, and the
/// drive changes, written into it. Everything else in the file (comments,
/// blank lines, `[autoexec]`, the settings that didn't change) stays as it
/// is.
pub fn update_text(
    original: &str,
    baseline: &Settings,
    settings: &Settings,
    drives: &[DriveChange],
    home: Option<&Path>,
) -> String {
    let (before, now) = (lines(baseline, home), lines(settings, home));
    write_changes(original, before, now, None, drives, home)
}

/// `update_text` for a game profile, which leaves the settings `inherit`
/// to the configuration it is laid over: the lines that set them are
/// commented out.
pub fn update_profile(
    original: &str,
    baseline: &Settings,
    settings: &Settings,
    inherit: &[SettingKey],
    home: Option<&Path>,
) -> String {
    update(original, baseline, settings, inherit, &[], home)
}

fn update(
    original: &str,
    baseline: &Settings,
    settings: &Settings,
    inherit: &[SettingKey],
    drives: &[DriveChange],
    home: Option<&Path>,
) -> String {
    let (before, now) = (lines(baseline, home), lines(settings, home));
    write_changes(original, before, now, Some(inherit), drives, home)
}

/// `update_text` for the settings' values alone, whoever chose them: what
/// a machine ran with (a save state's), where the default of the rust-dos
/// that reads it says nothing.
pub fn values_text(baseline: &Settings, settings: &Settings) -> String {
    write_changes("", entries(baseline, None), entries(settings, None), None, &[], None)
}

/// `inherit` is for a game profile, a layer over the configuration
/// (`update_profile`).
fn write_changes(
    original: &str,
    before: Entries,
    now: Entries,
    inherit: Option<&[SettingKey]>,
    drives: &[DriveChange],
    home: Option<&Path>,
) -> String {
    // What the file's own lines stand for, for the settings whose old
    // lines it has: a game profile's are a layer over the configuration,
    // and `settings` has the value the layers give together.
    let file = || {
        let own = Settings::from_config(&parse_settings(original, Path::new("."), home));
        lines(&own, home)
    };
    edit_text(original, drives, home, |lines| {
        let mut in_file = None;
        for (i, ((section, key, value), (_, _, old))) in now.into_iter().zip(before).enumerate() {
            if inherit.is_some_and(|keys| keys.contains(&(section.name(), key))) {
                set_key(lines, section, key, None);
                continue;
            }
            // A path put back to its default is commented out, which keeps
            // it to be read. Only in a profile does it get an empty value,
            // to stand over the configuration's: an earlier rust-dos would
            // take that for a path.
            let cleared = inherit.is_none()
                && default_is_empty(section, key)
                && is_default(section, key, value.as_deref())
                && has_key(lines, section, key);
            if value != old && cleared {
                set_key(lines, section, key, None);
            } else if value != old {
                // A setting put back to its default says so (`default`),
                // and in a profile stands over the configuration's.
                set_key(lines, section, key, value.as_deref());
            } else if has_replaced(lines, section, key) {
                // Lines of the settings `key` took the place of get its
                // line in their place, with the value they stood for in
                // the file: the layers' value would pin the ones below
                // into it.
                let in_file = in_file.get_or_insert_with(file);
                set_key(lines, section, key, in_file[i].2.as_deref());
            }
        }
    })
}

/// `original`, the text of a configuration file whose relative paths are
/// from `base_dir`, with every setting in it: what changed from `baseline`
/// to `settings` is written as `update_text` does, and each setting the
/// file has no line for yet is added with what the file stood for without
/// it: `default`. So the lines already there that didn't change, and the
/// command-line options that stand in for them, stay as they are. A
/// setting whose empty value says that gets no line (`default_is_empty`).
///
/// A file that an earlier rust-dos wrote whole has the default's value
/// where nobody chose one, and gets `default` there (`Config::as_main`).
pub fn complete_text(
    original: &str,
    base_dir: &Path,
    baseline: &Settings,
    settings: &Settings,
    drives: &[DriveChange],
    home: Option<&Path>,
) -> String {
    let file = parse_settings(original, base_dir, home);
    let old_file = file.whole_before_default("");
    let file = Settings::from_config(&file.as_main(""));
    let now = lines(settings, home);
    let before = lines(baseline, home).into_iter().zip(lines(&file, home));
    edit_text(original, drives, home, |text| {
        for ((section, key, value), ((_, _, old), (_, _, in_file))) in now.into_iter().zip(before) {
            let value = if value != old {
                value
            } else if !has_key(text, section, key)
                || has_replaced(text, section, key)
                || (old_file && is_default(section, key, in_file.as_deref()))
            {
                in_file
            } else {
                continue;
            };
            let unwritten =
                default_is_empty(section, key) && is_default(section, key, value.as_deref());
            set_key(text, section, key, value.as_deref().filter(|_| !unwritten));
        }
    })
}

/// What `save` writes of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saving<'a> {
    /// Every setting (`complete_text`): the configuration file.
    All,
    /// What changed (`update_text`). A file that an earlier rust-dos wrote
    /// whole is written as `All`: with its lines left as they are, a
    /// setting just chosen would count as one that nobody chose
    /// (`Config::as_main`).
    Changes,
    /// What changed, in a game profile, which has only the game's own
    /// settings: these are left to the configuration (`update_profile`).
    Profile(&'a [SettingKey]),
}

/// Save the settings, as `saving` says, and the drive changes into the
/// configuration file at `path`. The file is replaced in one step, so a
/// failed write leaves the old one.
pub fn save(
    path: &Path,
    baseline: &Settings,
    settings: &Settings,
    drives: &[DriveChange],
    home: Option<&Path>,
    saving: Saving,
) -> Result<(), String> {
    let (original, encoding) = read_or_template(path)?;
    let absolute = crate::hostfs::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let base_dir = absolute.parent().unwrap_or(Path::new(""));
    let whole = || parse_settings(&original, base_dir, home).whole_before_default("");
    let text = match saving {
        Saving::Changes if !whole() => update_text(&original, baseline, settings, drives, home),
        Saving::All | Saving::Changes => {
            complete_text(&original, base_dir, baseline, settings, drives, home)
        }
        Saving::Profile(inherit) => update(&original, baseline, settings, inherit, drives, home),
    };
    let text = super::output_text(path.parent().unwrap_or(Path::new(".")), text);
    replace_file(path, &encoding.encode(&text))
}

/// The lines of `text`'s `[autoexec]` sections as they are written,
/// comments and blank lines too, without the blank lines at the end.
pub fn autoexec_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut autoexec = Vec::new();
    for ((section, line), text) in classify(&lines).into_iter().zip(lines) {
        if matches!(line, Line::Header(_)) {
            trim_blank_end(&mut autoexec);
        } else if section == Section::Autoexec {
            autoexec.push(text);
        }
    }
    trim_blank_end(&mut autoexec);
    autoexec
}

fn trim_blank_end(lines: &mut Vec<String>) {
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
}

/// Make `autoexec` the lines of the `[autoexec]` section: the first one's,
/// with any later ones taken out, or a new section at the end.
fn replace_autoexec(lines: &mut Vec<String>, autoexec: &[String]) {
    let mut autoexec = autoexec.to_vec();
    trim_blank_end(&mut autoexec);
    let layout = classify(lines);
    let Some(header) = layout.iter().position(|(_, l)| *l == Line::Header(Section::Autoexec)) else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{}]", Section::Autoexec.name()));
        lines.extend(autoexec);
        return;
    };
    let rest: Vec<String> = lines
        .drain(header + 1..)
        .zip(&layout[header + 1..])
        .filter(|(_, (section, _))| *section != Section::Autoexec)
        .map(|(line, _)| line)
        .collect();
    lines.append(&mut autoexec);
    // A blank line before the section after it.
    if rest.first().is_some_and(|l| !l.trim().is_empty()) {
        lines.push(String::new());
    }
    lines.extend(rest);
}

/// `original` with `autoexec` as the lines of its `[autoexec]` section,
/// and everything else as it is.
pub fn with_autoexec(original: &str, autoexec: &[String]) -> String {
    edit_text(original, &[], None, |lines| replace_autoexec(lines, autoexec))
}

/// The `[autoexec]` lines of the configuration file at `path` (see
/// `autoexec_lines`), which has the template's text if it isn't there yet.
pub fn load_autoexec(path: &Path) -> Result<Vec<String>, String> {
    read_or_template(path).map(|(text, _)| autoexec_lines(&text))
}

/// Make `autoexec` the `[autoexec]` section of the configuration file at
/// `path` (see `load_autoexec`).
pub fn save_autoexec(path: &Path, autoexec: &[String]) -> Result<(), String> {
    let (original, encoding) = read_or_template(path)?;
    replace_file(path, &encoding.encode(&with_autoexec(&original, autoexec)))
}

/// The key of a `[gamepad]` line, in lower case, as `parse` reads it: None
/// for a comment, a blank line or a line without `=`, which `parse` skips
/// or warns about. A line with nothing before its `=` has the empty key,
/// as `parse` has it: the editor saves that key with the others, and
/// without its line here, each save would add another.
fn gamepad_key(line: &str) -> Option<String> {
    let line = line.trim();
    if line.starts_with(['#', ';']) {
        return None;
    }
    Some(line.split_once('=')?.0.trim().to_ascii_lowercase())
}

/// `original` with `entries` (keys in lower case, each once) as the lines
/// of its `[gamepad]` sections, and everything else as it is. A key's line
/// that `parse` reads last gets the new value after its `=`, and keeps
/// what is before it; one already with that value isn't touched. The
/// lines of keys not in `entries` go, and the new keys go after the last
/// section's last line, or in a new section at the end. Comments, blank
/// lines and lines that name no key stay.
pub fn with_gamepad(original: &str, entries: &[(String, String)]) -> String {
    // As `edit_text` keeps them, but for the rest of the file, which this
    // leaves alone.
    let (bom, text) = match original.strip_prefix('\u{FEFF}') {
        Some(rest) => ("\u{FEFF}", rest),
        None => ("", original),
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let final_newline = text.is_empty() || text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    replace_gamepad(&mut lines, entries);
    let mut out = format!("{}{}", bom, lines.join(newline));
    if final_newline && !lines.is_empty() {
        out.push_str(newline);
    }
    out
}

/// `with_gamepad` on the file's lines.
fn replace_gamepad(lines: &mut Vec<String>, entries: &[(String, String)]) {
    let layout = classify(lines);
    let keys: Vec<Option<String>> = lines
        .iter()
        .zip(&layout)
        .map(|(line, (section, kind))| {
            let other = *section == Section::Gamepad && *kind == Line::Other;
            other.then(|| gamepad_key(line)).flatten()
        })
        .collect();
    // The line of each key that `parse` reads last, which counts.
    let last = |key: &str| keys.iter().rposition(|k| k.as_deref() == Some(key));
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let Some(key) = &keys[i] else {
            out.push(line.clone());
            continue;
        };
        let Some((_, value)) = entries.iter().find(|(k, _)| k == key) else { continue };
        if last(key) != Some(i) {
            // An earlier line of the key, which the last one overrides.
            out.push(line.clone());
            continue;
        }
        let (before, after) = line.split_once('=').unwrap_or((line, ""));
        if after.trim() == value.trim() {
            out.push(line.clone());
        } else {
            let gap = &after[..after.len() - after.trim_start().len()];
            out.push(format!("{}={}{}", before, gap, value.trim()));
        }
    }
    let new: Vec<String> = entries
        .iter()
        .filter(|(key, _)| last(key).is_none())
        .map(|(key, value)| format!("{}={}", key, value.trim()))
        .collect();
    *lines = out;
    if new.is_empty() {
        return;
    }
    let layout = classify(lines);
    match section_end(lines, &layout, Section::Gamepad) {
        Some(end) => {
            lines.splice(end..end, new);
        }
        // A new section goes before [autoexec], as `insertion_point` puts
        // one: a profile's commands come last, and a line added at the
        // end of the file stays one of them.
        None => match layout.iter().position(|(_, l)| *l == Line::Header(Section::Autoexec)) {
            Some(autoexec) => {
                let mut section = vec![format!("[{}]", Section::Gamepad.name())];
                section.extend(new);
                section.push(String::new());
                lines.splice(autoexec..autoexec, section);
            }
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{}]", Section::Gamepad.name()));
                lines.extend(new);
            }
        },
    }
}

/// Make `entries` the `[gamepad]` lines of the game profile at `path`
/// (see `with_gamepad`), which has to be there.
pub fn save_gamepad(path: &Path, entries: &[(String, String)]) -> Result<(), String> {
    let bytes = crate::hostfs::read(path)
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let (original, encoding) = match String::from_utf8(bytes) {
        Ok(text) => (text, Encoding::Utf8),
        Err(e) => (crate::dosstr::decode_cp437(e.as_bytes()), Encoding::Cp437),
    };
    let text = with_gamepad(&original, entries);
    if text == original {
        return Ok(());
    }
    replace_file(path, &encoding.encode(&text))
}

/// How a configuration file is written: UTF-8, or code page 437, as
/// DOSBox's often are (`dosstr::decode_cp437`).
#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Cp437,
}

impl Encoding {
    /// `text` as the file's bytes, the encoding it was read in.
    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Encoding::Utf8 => text.as_bytes().to_vec(),
            Encoding::Cp437 => crate::dosstr::encode_cp437(text),
        }
    }
}

/// The text of the configuration file at `path`, or the template's if it
/// isn't there yet, and the encoding to write it back in.
fn read_or_template(path: &Path) -> Result<(String, Encoding), String> {
    match crate::hostfs::read(path) {
        Ok(bytes) => Ok(match String::from_utf8(bytes) {
            Ok(text) => (text, Encoding::Utf8),
            Err(e) => (crate::dosstr::decode_cp437(e.as_bytes()), Encoding::Cp437),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok((TEMPLATE.to_string(), Encoding::Utf8))
        }
        Err(e) => Err(format!("cannot read {}: {}", path.display(), e)),
    }
}

/// Replace the file at `path` with `text` in one step, so a failed write
/// leaves the old one. Where the frontend keeps the files (`hostfs`), it
/// is written as it is. A setting under an old name is written under its
/// current one (`with_current_names`).
pub fn replace_file(path: &Path, text: &[u8]) -> Result<(), String> {
    let renamed = super::with_current_names(text);
    let text = renamed.as_deref().unwrap_or(text);
    if crate::hostfs::is_foreign(path) {
        return crate::hostfs::write(path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e));
    }
    // Write through a symbolic link rather than replacing it, and keep the
    // file's permissions.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut temp_name = target.file_name().unwrap_or_default().to_os_string();
    temp_name.push(".tmp");
    let temp = target.with_file_name(temp_name);
    let permissions = fs::metadata(&target).map(|m| m.permissions()).ok();
    fs::write(&temp, text)
        .and_then(|()| permissions.map_or(Ok(()), |p| fs::set_permissions(&temp, p)))
        .and_then(|()| fs::rename(&temp, &target))
        .map_err(|e| {
            let _ = fs::remove_file(&temp);
            format!("cannot write {}: {}", target.display(), e)
        })
}
