//! Which settings somebody chose. A setting says one of three things:
//!
//! - `key=value`: chosen. It stays that value when a later rust-dos has
//!   another default, also where it equals today's.
//! - `key=default`: the default of the rust-dos that runs, over what the
//!   lines before it say, a configuration under a game's profile too.
//! - no line: nothing, and what is below decides.
//!
//! `Settings` has the values, and in `Settings::chosen` the settings that
//! were chosen although they equal the default; one with another value was
//! chosen by itself. `lines` gives each setting as a file says it, which
//! saving, layering and comparing go by, so that no setting needs code of
//! its own for this.

use super::settings::entries;
use super::{Config, OLD_NAMES, Section, SettingKey, Settings};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

/// The word that stands for the default in a file.
pub const DEFAULT: &str = "default";

/// The settings chosen although their value is the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen(BTreeSet<SettingKey>);

/// Settings with which the word `default` is a value: those that take a
/// path, a name or other free text, and the prompt's colours, where it is
/// the terminal's colour. An empty value is their default, and a file
/// written whole has no line for them at it: an earlier rust-dos would
/// take the word, or the empty value, for a path or a name. The test
/// `every_setting_reads_default` finds one that is missing here.
const WORD_IS_VALUE: [SettingKey; 34] = [
    ("emulator", "capture_dir"),
    ("emulator", "verite_rom"),
    ("emulator", "windows_dll_folder"),
    ("emulator", "windows_replaced_dlls"),
    ("emulator", "windows_fonts"),
    ("emulator", "game_fixes_off"),
    ("sound", "awe32rom"),
    ("sound", "soundfont"),
    ("sound", "ultradir"),
    ("sound", "mt32roms"),
    ("sound", "mt32lib"),
    ("sound", "sc55roms"),
    ("sound", "sc55model"),
    ("sound", "midiport"),
    ("network", "relay"),
    ("network", "lan"),
    ("network", "player"),
    ("network", "room"),
    ("network", "password"),
    ("printer", "docpath"),
    ("printer", "fontpath"),
    ("printer", "device"),
    ("printer", "print_command"),
    ("printer", "open_with"),
    ("achievements", "username"),
    ("achievements", "token"),
    ("shell", "prompt_color"),
    ("shell", "command_color"),
    ("shell", "executable_color"),
    ("shell", "unrecognized_color"),
    ("shell", "argument_color"),
    ("shell", "flag_color"),
    ("shell", "suggestion_color"),
    ("vr", "scene"),
];

/// Settings that take the word as the others do, but are written as those
/// of `WORD_IS_VALUE` are: rust-dos 1.11.0 takes it for a fix's name, and
/// doesn't start with a name that no fix has (`Config::errors`).
const WORD_WAS_NAME: [SettingKey; 1] = [("emulator", "game_fixes")];

fn word_is_value(section: Section, key: &str) -> bool {
    WORD_IS_VALUE.contains(&(section.name(), key))
}

/// Whether an empty value says that `key` of `section` is at its default,
/// and a file written whole has no line for it then.
pub(super) fn default_is_empty(section: Section, key: &str) -> bool {
    word_is_value(section, key) || WORD_WAS_NAME.contains(&(section.name(), key))
}

/// The value with which a file says that `key` of `section` is at its
/// default.
pub(super) fn default_word(section: Section, key: &str) -> &'static str {
    if default_is_empty(section, key) { "" } else { DEFAULT }
}

/// The setting that the line `key=value` of `section` leaves at its
/// default, whatever the lines before it say.
fn says_default(section: Section, key: &str, value: &str) -> Option<SettingKey> {
    let (section_name, name) = setting(section, key)?;
    let empty = value.is_empty() && default_is_empty(section, name);
    let word = value.eq_ignore_ascii_case(DEFAULT) && !word_is_value(section, name);
    (empty || word).then_some((section_name, name))
}

/// The settings that the line `key=value` of `section` sets, its own first.
fn settings_of(section: Section, key: &str, value: &str) -> Vec<SettingKey> {
    let Some(own) = setting(section, key) else { return Vec::new() };
    // Every save of an earlier rust-dos wrote `almanac_auto=false`, which
    // says nothing (`Config::almanac_auto`).
    if key.eq_ignore_ascii_case("almanac_auto") && super::parse_bool(value) == Some(false) {
        return Vec::new();
    }
    // The look `xbrz` of an earlier rust-dos is an upscaler (`parse`).
    let upscaler = own == ("emulator", "shader") && value.eq_ignore_ascii_case("xbrz");
    let upscaler = upscaler.then_some(("emulator", "upscaler"));
    std::iter::once(own).chain(upscaler).collect()
}

/// The setting a line with `key` in `section` sets, under its current
/// name; the lines of the settings that one took the place of are its own.
fn setting(section: Section, key: &str) -> Option<SettingKey> {
    // Settings that a file has and the settings window doesn't write.
    const UNWRITTEN: [SettingKey; 3] =
        [("emulator", "guest_mounts"), ("emulator", "run_lock"), ("network", "hostaccess")];
    static NAMES: OnceLock<BTreeSet<SettingKey>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let written = entries(&Settings::default(), None);
        written.into_iter().map(|(section, key, _)| (section.name(), key)).chain(UNWRITTEN).collect()
    });
    let key = key.to_ascii_lowercase();
    let old = |&&(s, old, _): &&(&str, &str, &str)| s == section.name() && old == key;
    let name = match (section, key.as_str()) {
        (Section::Emulator, "voodoo_renderer" | "toadforce_renderer") => "renderer",
        (Section::Emulator, "almanac_auto") => "almanac_auto_lookup",
        _ => OLD_NAMES.iter().find(old).map_or(key.as_str(), |&(_, _, new)| new),
    };
    names.iter().find(|&&(s, key)| s == section.name() && key == name).copied()
}

/// What `text` says of the settings: for each of its lines, whether it
/// counts, and the settings it leaves at their default.
#[derive(Debug, Default)]
pub(super) struct Said {
    /// The lines that `parse` skips: one that says a setting is at its
    /// default, those before it that set the setting, and an `almanac`
    /// that doesn't count (`overridden_almanac`).
    pub(super) skipped: Vec<bool>,
    /// The settings each line sets, its own first.
    pub(super) sets: Vec<Vec<SettingKey>>,
    pub(super) defaults: BTreeSet<SettingKey>,
}

impl Said {
    pub(super) fn of(text: &str) -> Said {
        let mut said = Said::default();
        let mut section = Section::None;
        let overridden = super::rename::overridden_almanac(text.as_bytes());
        for (index, raw) in text.lines().enumerate() {
            said.skipped.push(overridden.contains(&index));
            said.sets.push(Vec::new());
            if said.skipped[index] {
                continue;
            }
            let line = raw.trim();
            if line.starts_with(['#', ';']) {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = Section::parse(name);
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            if let Some(setting) = says_default(section, key, value) {
                said.skipped[index] = true;
                said.defaults.insert(setting);
                for (skipped, sets) in said.skipped.iter_mut().zip(&mut said.sets) {
                    if sets.first() == Some(&setting) {
                        *skipped = true;
                        sets.clear();
                    }
                    sets.retain(|&set| set != setting);
                }
                continue;
            }
            let sets = settings_of(section, key, value);
            for setting in &sets {
                said.defaults.remove(setting);
            }
            said.sets[index] = sets;
        }
        said
    }
}

/// Each setting as a file says it: its value where somebody chose it or it
/// isn't the default, else `default_word`.
pub(super) fn lines(
    settings: &Settings,
    home: Option<&Path>,
) -> Vec<(Section, &'static str, Option<String>)> {
    let mut lines = entries(settings, home);
    for (line, (_, _, default)) in lines.iter_mut().zip(entries(&Settings::default(), home)) {
        let (section, key, value) = line;
        let chosen = settings.chosen.0.contains(&(section.name(), *key));
        if *value == default && (value.is_none() || !chosen) {
            *value = Some(default_word(*section, key).to_string());
        }
    }
    lines
}

/// The settings that somebody chose, or that aren't at their default, with
/// their values.
pub fn chosen_values(
    settings: &Settings,
    home: Option<&Path>,
) -> Vec<(&'static str, &'static str, String)> {
    let lines = lines(settings, home).into_iter();
    lines
        .filter(|(section, key, value)| !is_default(*section, key, value.as_deref()))
        .filter_map(|(section, key, value)| Some((section.name(), key, value?)))
        .collect()
}

/// Whether `value`, one of `lines`, says that `key` is at its default.
pub(super) fn is_default(section: Section, key: &str, value: Option<&str>) -> bool {
    value == Some(default_word(section, key))
}

impl Chosen {
    /// Of the settings `named` by a file's lines, those that `settings`,
    /// read from it, has at the default.
    pub(super) fn of(named: &BTreeSet<SettingKey>, settings: &Settings) -> Chosen {
        let mut chosen = Chosen::default();
        chosen.set(settings, |key| named.contains(&key));
        chosen
    }

    /// Whether `key` is chosen, as `from` has it.
    pub(super) fn take(&mut self, key: SettingKey, from: &Chosen) {
        if from.0.contains(&key) {
            self.0.insert(key);
        } else {
            self.0.remove(&key);
        }
    }

    fn set(&mut self, settings: &Settings, names: impl Fn(SettingKey) -> bool) {
        let defaults = entries(&Settings::default(), None);
        for ((section, key, value), (_, _, default)) in
            entries(settings, None).into_iter().zip(defaults)
        {
            let key = (section.name(), key);
            if !names(key) {
                continue;
            }
            if value.is_some() && value == default {
                self.0.insert(key);
            } else {
                self.0.remove(&key);
            }
        }
    }
}

impl Settings {
    /// Somebody chose the settings `keys` as they are, which stay so when
    /// the defaults change.
    pub fn choose(&mut self, keys: &[SettingKey]) {
        let mut chosen = std::mem::take(&mut self.chosen);
        chosen.set(self, |key| keys.contains(&key));
        self.chosen = chosen;
    }

    /// The settings `keys` at their defaults, chosen by nobody.
    pub fn at_default(&self, keys: &[SettingKey], home: Option<&Path>) -> Settings {
        super::with_keys_of(self, &Settings::default(), keys, home)
    }

    /// The settings that nobody chose: they are at their defaults, also
    /// when a later rust-dos has others.
    pub fn unchosen(&self) -> Vec<SettingKey> {
        let lines = lines(self, None).into_iter();
        lines
            .filter(|(section, key, value)| is_default(*section, key, value.as_deref()))
            .map(|(section, key, _)| (section.name(), key))
            .collect()
    }

    /// Whether nobody chose any of the settings `keys`.
    pub fn follows_default(&self, keys: &[SettingKey]) -> bool {
        let unchosen = self.unchosen();
        keys.iter().all(|key| unchosen.contains(key))
    }
}

/// The least settings that a file sets to their default's value if an
/// earlier rust-dos wrote it whole, with a line for each setting: 1.8.0
/// wrote over 150. Where nobody chose one, a file written since says
/// `default`, and one written by hand has a few lines.
const WHOLE: usize = 100;

impl Config {
    /// Whether an earlier rust-dos wrote whole what this configuration was
    /// read from, the lines `over` after it left out (`WHOLE`).
    pub(super) fn whole_before_default(&self, over: &str) -> bool {
        let over = said_in(over);
        Settings::from_config(self).chosen.0.difference(&over).count() >= WHOLE
    }

    /// This configuration as the main one, which every other is laid over,
    /// read from the main file with the lines `over` after it. Of a file
    /// that an earlier rust-dos wrote whole, the settings that equal the
    /// default count as chosen by nobody, though somebody may have picked
    /// one: the file doesn't say. A card that another left no room for
    /// isn't at the default in the file (`no_room`). `cd_pregap` was
    /// written as `zeros`, its default until 1.11.2, so that follows
    /// today's default too.
    pub fn as_main(mut self, over: &str) -> Config {
        if self.whole_before_default(over) {
            let chosen = &said_in(over) | &self.no_room;
            use crate::diskio::CdPregap;
            let pregap = ("emulator", "cd_pregap");
            if self.disk.cd_pregap == CdPregap::Zeros && !chosen.contains(&pregap) {
                self.disk.cd_pregap = CdPregap::default();
            }
            self.named = &self.named & &chosen;
        }
        self
    }
}

fn said_in(text: &str) -> BTreeSet<SettingKey> {
    Said::of(text).sets.into_iter().flatten().collect()
}

#[cfg(test)]
#[path = "chosen_tests.rs"]
mod tests;
