//! What is kept of the almanac's answers (almanac.rs), so that a start
//! sends no request that was answered before: in the `[almanac]` section of
//! a game's profile, and for programs from the prompt in the file `Answers`
//! in rust-dos's own folder, with a section for each program's file.
//!
//! ```ini
//! [almanac]
//! entry=commander-keen-4
//! version=12
//! game=Commander Keen 4
//! source=the choice of 4 reports
//! date=2026-12-24
//! emulator.cpu=386
//! gamepad.x=space Jump
//! ```
//!
//! The settings are those that the almanac set, as `config::setting_entries`
//! writes them. While a start has the same ones, wherever they come from,
//! nothing is asked. Once one of them differs, the note no longer counts:
//! nobody has to clear it as a setting changes, in the window or in an
//! editor.
//!
//! `gamepad.` lines are the gamepad mapping that the player took from the
//! almanac. The game plays with them while its profile has no `[gamepad]`
//! section of its own. `touch.` lines are its settings for a touchscreen,
//! below the profile's `[touch]`.

use crate::almanac;
use crate::config::{self, Settings};
use crate::speedrange::SpeedRange;
use crate::touch::Touch;
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The section of a profile.
pub const SECTION: &str = "almanac";
/// How long "the almanac doesn't know this program" is kept.
const UNKNOWN_DAYS: i64 = 7;
/// The file in rust-dos's folder with the answers for programs from the
/// prompt.
const REMEMBERED: &str = "almanac-answers";
/// The most programs it keeps.
const MOST: usize = 1000;

/// The configuration file's `almanac_auto_lookup`: whether a start looks a
/// game up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// Look it up, and ask before its settings are used.
    Ask,
    /// Play programs from the prompt with its settings without asking.
    Apply,
    Off,
    /// Off, and out of the settings window: for a copy shipped with a game.
    Never,
}

impl Setting {
    /// A Linux distribution's package contacts no site by itself, as with
    /// `version_check`.
    pub const DEFAULT: Setting = if cfg!(feature = "distro") {
        Setting::Off
    } else {
        Setting::Ask
    };

    /// Its values, or a switch's words, as `version_check` takes them:
    /// somebody who writes `almanac_auto_lookup=false` wants nothing sent.
    pub fn parse(value: &str) -> Option<Setting> {
        let value = value.trim();
        Some(match value.to_ascii_lowercase().as_str() {
            "ask" => Setting::Ask,
            "apply" => Setting::Apply,
            "never" => Setting::Never,
            _ => match config::parse_bool(value)? {
                true => Setting::Ask,
                false => Setting::Off,
            },
        })
    }

    /// The value as the configuration file has it.
    pub fn name(self) -> &'static str {
        match self {
            Setting::Ask => "ask",
            Setting::Apply => "apply",
            Setting::Off => "off",
            Setting::Never => "never",
        }
    }

    pub fn is_on(self) -> bool {
        matches!(self, Setting::Ask | Setting::Apply)
    }
}

type Values = BTreeMap<String, String>;

/// The settings the almanac knows (`almanac::KEYS`), as `settings` has
/// them: `emulator.cpu` and its value.
pub fn values(settings: &Settings) -> Values {
    config::setting_entries(settings, None)
        .into_iter()
        .filter(|(section, key, _)| almanac::known(section, key))
        .map(|(section, key, value)| (format!("{section}.{key}"), value.unwrap_or_default()))
        .collect()
}

/// `values`, as a note keeps them to find out later whether `settings` are
/// still the same. Defaults are among them, and that of `cd_pregap` was
/// `zeros` in rust-dos 1.11.2 and earlier: `auto` goes by that name here, so
/// that their notes still hold and the almanac isn't asked again.
fn kept_values(settings: &Settings) -> Values {
    let mut kept = values(settings);
    if let Some(pregap) = kept.get_mut("emulator.cd_pregap")
        && pregap == "auto"
    {
        *pregap = "zeros".to_string();
    }
    kept
}

/// A setting that the almanac's answer changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub from: String,
    pub to: String,
}

/// What playing with the settings `with` changes over `own`. A processor or
/// memory at the default in `with` changes nothing where `own` names the
/// default's (`cpu=486`).
pub fn changes(own: &Settings, with: &Settings) -> Vec<Change> {
    let is_default = |key: &str| match key {
        "emulator.cpu" => own.cpu_model() == with.cpu_model(),
        "emulator.memsize" => own.memory_mb() == with.memory_mb(),
        _ => false,
    };
    let own = values(own);
    values(with)
        .into_iter()
        .filter(|(key, to)| !(to.is_empty() && is_default(key)))
        .filter_map(|(key, to)| {
            let from = own.get(&key).cloned().unwrap_or_default();
            (from != to).then_some(Change { key, from, to })
        })
        .collect()
}

/// The settings that the almanac's `settings` name, as `with` has them,
/// which is played with.
pub fn set_by(settings: &[&almanac::Setting], with: &Settings) -> Values {
    let with = values(with);
    settings
        .iter()
        .map(|s| {
            format!(
                "{}.{}",
                s.section.to_ascii_lowercase(),
                config::renamed(&s.section, &s.key.to_ascii_lowercase())
            )
        })
        .filter_map(|key| Some((with.get(&key)?.clone(), key)))
        .map(|(value, key)| (key, value))
        .collect()
}

/// The hash of the settings of the almanac's that the profile `text` in the
/// folder `dir` has (`kept_values`).
pub fn hash(text: &str, dir: &Path) -> String {
    // Reading its drives looks at them.
    let _off = crate::hostfs::keep_off_shares(&[dir]);
    let settings = Settings::from_config(&config::parse(text, dir, None));
    crate::known_good::hash(&kept_values(&settings).into_iter().collect::<Vec<_>>())
}

/// The imported profile `text`, in the folder `dir`, without what somebody
/// else's `[almanac]` says: that it has a note counts alone, and keeps the
/// almanac from being asked while the settings are the imported ones.
pub fn imported(text: &str, dir: &Path) -> String {
    if !sections(text).iter().any(|(name, _)| name == SECTION) {
        return text.to_string();
    }
    unchanged(text, dir)
}

/// The imported profile `text`, in the folder `dir`, with a note of the
/// settings it has now, which keeps the almanac from being asked while it
/// has them: a package's that brought a note, or that are known good.
pub fn unchanged(text: &str, dir: &Path) -> String {
    let text = Note::default().into_profile(text);
    let note = Note {
        package: Some(hash(&text, dir)),
        ..Note::default()
    };
    note.into_profile(&text)
}

/// A game's gamepad mapping for the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GamePad {
    pub lines: Vec<(String, String)>,
    /// They are the almanac's: the profile has none of its own.
    pub almanac: bool,
}

impl GamePad {
    /// What the game of the profile `text`, in the folder `dir`, plays with.
    pub fn of_profile(text: &str, dir: &Path) -> GamePad {
        // Reading its drives looks at them.
        let _off = crate::hostfs::keep_off_shares(&[dir]);
        let own = config::parse(text, dir, None).game_pad;
        if !own.is_empty() {
            return GamePad {
                lines: own,
                almanac: false,
            };
        }
        let lines = Note::pad_of(text).unwrap_or_default();
        GamePad {
            almanac: !lines.is_empty(),
            lines,
        }
    }
}

/// The entry of the almanac that settings came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// The game's slug, and its version's id if the file matched one.
    pub slug: String,
    pub version: Option<i64>,
    pub game: String,
    /// `Recommendation::describe`: who chose the settings.
    pub source: String,
    /// The day they were fetched.
    pub date: Option<NaiveDate>,
}

/// What the device has that an answer of the almanac's can be for, so that
/// it is asked for once that is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub gamepad: bool,
    /// On a device with a touchscreen, what the player's own settings say
    /// of a finger: the core's options, over the game's profile.
    pub touchscreen: Option<Touch>,
}

/// What is kept for a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Where its settings came from, with the values the almanac set.
    pub entry: Option<Entry>,
    pub set: Values,
    /// For a program from the prompt: what the player's own configuration
    /// had for them, and for the machine (`almanac::machine_of`), as they
    /// said yes.
    pub own: Values,
    /// "Never for this game".
    pub never: bool,
    /// The almanac didn't know the program, and isn't asked until then.
    pub unknown_until: Option<NaiveDate>,
    /// The DOS path of the program that ran, for a profile that starts a
    /// batch file.
    pub program: Option<String>,
    /// The hash of a package's settings as they were imported, if it brought
    /// a note or they are known good.
    pub package: Option<String>,
    /// The gamepad mapping, as `[gamepad]` lines (`padmap::check_shared`).
    pub pad: Vec<(String, String)>,
    /// The almanac has a mapping, and no gamepad was there to ask about it:
    /// a start with one looks the game up again (`gamepad=later`).
    pub pad_later: bool,
    /// The settings for a touchscreen that the player took.
    pub touch: Touch,
    /// Such settings of the almanac's that did nothing as it was asked, for
    /// want of a touchscreen or as the player had chosen otherwise: a start
    /// where they count looks the game up again.
    pub touch_later: Touch,
}

fn date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
}

/// Whether `text` can stand in a line of the file.
fn line_of(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

impl Note {
    fn read(lines: &[(String, String)]) -> Note {
        let mut note = Note::default();
        let mut entry = Entry::default();
        for (key, value) in lines {
            let value = value.clone();
            match key.as_str() {
                "entry" => entry.slug = value,
                "version" => entry.version = value.parse().ok(),
                "game" => entry.game = value,
                "source" => entry.source = value,
                "date" => entry.date = date(&value),
                "ask" => note.never = value.eq_ignore_ascii_case("never"),
                "unknown_until" => note.unknown_until = date(&value),
                "program" => note.program = Some(value).filter(|v| !v.is_empty()),
                "package" => note.package = Some(value).filter(|v| !v.is_empty()),
                "gamepad" => note.pad_later = value.eq_ignore_ascii_case("later"),
                // A newer Rust-DOS can have written more of them.
                _ if key.starts_with("touch.") => {
                    let _ = note.touch.set(&key["touch.".len()..], &value);
                }
                _ if key.starts_with("touch_later.") => {
                    let _ = note.touch_later.set(&key["touch_later.".len()..], &value);
                }
                _ if key.starts_with("gamepad.") => {
                    note.pad.push((key["gamepad.".len()..].to_string(), value));
                }
                _ => {
                    let (map, name) = match key.strip_prefix("own.") {
                        Some(name) => (&mut note.own, name),
                        None => (&mut note.set, key.as_str()),
                    };
                    let known = |(section, key)| almanac::known(section, key);
                    if name.split_once('.').is_some_and(known) {
                        map.insert(name.to_string(), value);
                    }
                }
            }
        }
        note.entry = Some(entry).filter(|e| !e.slug.is_empty());
        note
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut add = |key: &str, value: &str| lines.push(format!("{key}={}", line_of(value)));
        if let Some(entry) = &self.entry {
            add("entry", &entry.slug);
            if let Some(version) = entry.version {
                add("version", &version.to_string());
            }
            add("game", &entry.game);
            add("source", &entry.source);
            if let Some(date) = entry.date {
                add("date", &date.to_string());
            }
        }
        if self.never {
            add("ask", "never");
        }
        if let Some(until) = self.unknown_until {
            add("unknown_until", &until.to_string());
        }
        if let Some(program) = &self.program {
            add("program", program);
        }
        if let Some(package) = &self.package {
            add("package", package);
        }
        for (key, value) in &self.set {
            add(key, value);
        }
        for (key, value) in &self.own {
            add(&format!("own.{key}"), value);
        }
        if self.pad_later {
            add("gamepad", "later");
        }
        for (key, value) in &self.pad {
            add(&format!("gamepad.{key}"), value);
        }
        for (key, value) in self.touch_later.lines() {
            add(&format!("touch_later.{key}"), value);
        }
        for (key, value) in self.touch.lines() {
            add(&format!("touch.{key}"), value);
        }
        lines
    }

    /// The `[almanac]` section of the profile `text`.
    pub fn of_profile(text: &str) -> Note {
        let sections = sections(text);
        let lines = sections.into_iter().filter(|(name, _)| name == SECTION);
        Note::read(&lines.flat_map(|(_, lines)| lines).collect::<Vec<_>>())
    }

    /// The almanac's gamepad mapping in the profile `text`, for a game
    /// without one of its own; empty for none. Anybody can have written the
    /// lines, so they are checked again.
    pub fn pad_of(text: &str) -> Result<Vec<(String, String)>, String> {
        let pad = Note::of_profile(text).pad;
        crate::padmap::check_shared(&pad)
            .map_err(|e| format!("[almanac]'s gamepad mapping isn't used: {e}"))?;
        Ok(pad)
    }

    /// Take the almanac's gamepad mapping out of the profile at `path`: the
    /// player has made another, or wants none.
    pub fn drop_pad(path: &Path) -> Result<(), String> {
        let bytes = crate::hostfs::read(path)
            .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        // One in code page 437 can't have one (`into_profile`'s callers
        // write UTF-8).
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok(());
        };
        let mut note = Note::of_profile(&text);
        if note.pad.is_empty() {
            return Ok(());
        }
        note.pad.clear();
        config::replace_file(path, note.into_profile(&text).as_bytes())
    }

    /// Say in the profile at `path`, which has the speed range `range` now,
    /// that the almanac gave it (`almanac::taken_range`).
    pub fn keep_range(path: &Path, range: SpeedRange) -> Result<(), String> {
        config::change_text(path, |text| {
            let mut note = Note::of_profile(text);
            let line = almanac::range_note(range);
            note.set.insert(line.key, line.value);
            note.into_profile(text)
        })
    }

    /// The profile `text` with this as its `[almanac]` section, or without
    /// one if there is nothing to keep. The section goes before
    /// `[autoexec]`, as every section that is added does (config/edit.rs):
    /// a command that the player adds at the end of the file stays one. A
    /// comment in it is the player's, and stays.
    pub fn into_profile(&self, text: &str) -> String {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let section = format!("[{SECTION}]");
        let lines = self.lines();
        let mut inside = false;
        let mut kept: Vec<&str> = Vec::new();
        for line in text.lines() {
            if let Some(name) = header(line) {
                inside = name == SECTION;
            }
            if !inside || line.trim().starts_with(['#', ';']) {
                kept.push(line);
            }
        }
        while kept.last().is_some_and(|l| l.trim().is_empty()) {
            kept.pop();
        }
        if !lines.is_empty() {
            let own = std::iter::once(section.as_str()).chain(lines.iter().map(String::as_str));
            let commands = kept
                .iter()
                .position(|line| header(line).is_some_and(|name| name == "autoexec"));
            match commands {
                Some(at) => {
                    let own: Vec<&str> = own.chain([""]).collect();
                    kept.splice(at..at, own);
                }
                None => {
                    kept.push("");
                    kept.extend(own);
                }
            }
        }
        let mut out = kept.join(newline);
        out.push_str(newline);
        out
    }

    /// Whether the settings in use, `now`, are still the ones that the
    /// almanac set.
    pub fn holds(&self, now: &Settings) -> bool {
        let now = values(now);
        self.entry.is_some()
            && self
                .set
                .iter()
                .all(|(key, value)| now.get(key) == Some(value))
    }

    /// Whether the player's own settings are still the ones they said yes
    /// with.
    pub fn own_holds(&self, own: &Settings) -> bool {
        let own = kept_values(own);
        self.entry.is_some()
            && self
                .own
                .iter()
                .all(|(key, value)| own.get(key) == Some(value))
    }

    /// The player plays with the almanac's settings `set` from now on, with
    /// the settings `own` besides.
    pub fn accept(&mut self, entry: Entry, set: Values, own: &Settings) {
        let own = kept_values(own);
        self.entry = Some(entry);
        let machine = match self.has_machine() {
            true => almanac::machine_unnamed(&[]),
            false => Vec::new(),
        };
        let machine = machine.into_iter().map(|(section, key)| format!("{section}.{key}"));
        self.own = set
            .keys()
            .cloned()
            .chain(machine)
            .map(|key| {
                let value = own.get(&key).cloned().unwrap_or_default();
                (key, value)
            })
            .collect();
        self.set = set;
        self.pad_later = false;
        self.touch_later = Touch::default();
        self.unknown_until = None;
        self.package = None;
    }

    /// The settings `own` with those that the almanac set, on its machine
    /// (`almanac::machine_of`): what a program from the prompt runs with.
    pub fn over(&self, own: &Settings) -> Settings {
        let settings: Vec<almanac::Setting> = self
            .set
            .iter()
            .filter_map(|(key, value)| {
                let (section, key) = key.split_once('.')?;
                Some(almanac::Setting {
                    section: section.to_string(),
                    key: key.to_string(),
                    value: value.clone(),
                })
            })
            .collect();
        let settings: Vec<&almanac::Setting> = settings.iter().collect();
        let home = crate::hostdirs::home_dir();
        let with = almanac::layer(own, &settings, home.as_deref());
        if !self.has_machine() {
            return with;
        }
        almanac::machine_of(&with, &almanac::keys_of(&settings), home.as_deref())
    }

    /// Whether its settings are from players' reports, which come with the
    /// machine that the game ran on (`almanac::machine_of`).
    fn has_machine(&self) -> bool {
        self.entry.as_ref().is_some_and(|entry| entry.source != almanac::UNREPORTED)
    }

    /// Whether the profile `text` has settings from the almanac's reports
    /// (`has_machine`).
    pub fn is_in(text: &str) -> bool {
        Note::of_profile(text).has_machine()
    }

    /// Whether a start on the day `today` leaves the almanac alone,
    /// whatever the settings are.
    pub fn quiet(&self, today: NaiveDate) -> bool {
        // A clock that was wrong doesn't keep it quiet for years.
        let last = today + chrono::Duration::days(UNKNOWN_DAYS);
        self.never
            || self
                .unknown_until
                .is_some_and(|until| today < until && until <= last)
    }

    /// Whether a start on the day `today` may ask the almanac, on a device
    /// with `inputs`. A game that is `known_good` has a configuration that
    /// somebody validated: it is never asked about, not for a mapping that
    /// it lacks either.
    pub fn may_ask(&self, today: NaiveDate, known_good: bool, inputs: Inputs) -> bool {
        !known_good && (!self.quiet(today) || self.waits_for(inputs))
    }

    /// The almanac doesn't know the program.
    pub fn unknown(&mut self, today: NaiveDate) {
        self.unknown_until = Some(today + chrono::Duration::days(UNKNOWN_DAYS));
        self.pad_later = false;
        self.touch_later = Touch::default();
    }

    /// Whether what waited for a gamepad (`pad_later`) or a touchscreen
    /// (`touch_later`) is to be asked about now, on a device with `inputs`:
    /// also on a day that is `quiet` for the settings, but not after "Never
    /// for this game".
    pub fn waits_for(&self, inputs: Inputs) -> bool {
        let pad = self.pad_later && inputs.gamepad;
        let touch = inputs.touchscreen;
        let touch = touch.is_some_and(|own| self.touch_later.is_news(own, self.touch));
        (pad || touch) && !self.never
    }
}

/// The name of the section that `line` starts, in lower case.
fn header(line: &str) -> Option<String> {
    let name = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    Some(name.trim().to_ascii_lowercase())
}

/// The sections of `text` with their lines, the keys in lower case.
fn sections(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some(name) = header(line) {
            sections.push((name, Vec::new()));
        } else if !line.starts_with(['#', ';'])
            && let Some((key, value)) = line.split_once('=')
            && let Some((_, lines)) = sections.last_mut()
        {
            lines.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    sections
}

/// The answers for programs from the prompt, by the MD5 of their files.
#[derive(Clone, Debug, Default)]
pub struct Answers {
    file: Option<PathBuf>,
    notes: Vec<(String, Note)>,
    /// The last write failed: the file lacks some of `notes`.
    unwritten: bool,
}

/// The answers in the file `file`, if it can be read.
fn read_answers(file: &Path) -> Option<Vec<(String, Note)>> {
    let text = crate::hostfs::read_to_string(file).ok()?;
    let notes = sections(&text).into_iter();
    let notes = notes.map(|(md5, lines)| (md5, Note::read(&lines)));
    Some(notes.collect())
}

impl Answers {
    /// Those kept in the folder `dir`, rust-dos's own.
    pub fn open(dir: Option<&Path>) -> Answers {
        let file = dir.map(|dir| dir.join(REMEMBERED));
        let notes = file.as_deref().and_then(read_answers).unwrap_or_default();
        Answers {
            file,
            notes,
            unwritten: false,
        }
    }

    pub fn of(&self, md5: &str) -> Note {
        let kept = self
            .notes
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(md5));
        kept.map(|(_, note)| note.clone()).unwrap_or_default()
    }

    /// Keep `note`, the newest last: the oldest go once there are many.
    pub fn keep(&mut self, md5: &str, note: Note) -> Result<(), String> {
        // Another rust-dos may have kept some since this one read them.
        if !self.unwritten
            && let Some(notes) = self.file.as_deref().and_then(read_answers)
        {
            self.notes = notes;
        }
        self.notes
            .retain(|(name, _)| !name.eq_ignore_ascii_case(md5));
        self.notes.push((md5.to_ascii_lowercase(), note));
        self.notes.drain(..self.notes.len().saturating_sub(MOST));
        let written = self.write();
        self.unwritten = written.is_err();
        written
    }

    fn write(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut text = String::from("# What almanac.rust-dos.com answered for your programs.\n");
        for (md5, note) in &self.notes {
            text.push_str(&format!("\n[{md5}]\n"));
            for line in note.lines() {
                text.push_str(&line);
                text.push('\n');
            }
        }
        if let Some(dir) = file.parent() {
            crate::hostfs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::replace_file(file, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Settings {
        Settings::from_config(&config::parse(text, Path::new(""), None))
    }

    fn day(text: &str) -> NaiveDate {
        date(text).unwrap()
    }

    /// A note as the player's yes leaves it: cpu and cycles, from the
    /// almanac, over a configuration with others.
    fn noted() -> (Note, Settings, Settings) {
        let own = settings("[emulator]\ncpu=486\ncycles=8000\n");
        let with = settings("[emulator]\ncpu=386\ncycles=12345\n");
        let set = |key: &str, value: &str| almanac::Setting {
            section: "emulator".to_string(),
            key: key.to_string(),
            value: value.to_string(),
        };
        let recommended = [set("cpu", "386"), set("cycles", "12345")];
        let set = set_by(&recommended.iter().collect::<Vec<_>>(), &with);
        let entry = Entry {
            slug: "probe".to_string(),
            version: Some(3),
            game: "Probe = Game".to_string(),
            source: "from 1 report".to_string(),
            date: Some(day("2026-12-24")),
        };
        let mut note = Note::default();
        note.accept(entry, set, &own);
        (note, own, with)
    }

    /// The almanac's gamepad mapping stays in the note, out of
    /// `[gamepad]`, and somebody else's profile brings none.
    #[test]
    fn a_profile_keeps_the_almanac_s_gamepad_mapping() {
        let (mut note, ..) = noted();
        note.pad = vec![
            ("x".to_string(), "space Jump".to_string()),
            ("start".to_string(), "escape Menu".to_string()),
        ];
        let text = note.into_profile("[game]\nname=Probe\n");
        assert!(text.contains("\ngamepad.x=space Jump\n"), "{text}");
        assert_eq!(Note::of_profile(&text), note);
        assert_eq!(Note::pad_of(&text).as_ref(), Ok(&note.pad));
        let own = config::parse(&text, Path::new(""), None);
        assert!(
            own.game_pad.is_empty() && own.warnings.is_empty(),
            "{:?}",
            own.warnings
        );
        assert_eq!(
            Note::pad_of(&imported(&text, Path::new(""))),
            Ok(Vec::new())
        );
        assert!(Note::pad_of(&text.replace("space", "nosuchkey")).is_err());

        let path = crate::test_dir::path("almanac-note-pad").join("probe.conf");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        Note::drop_pad(&path).unwrap();
        note.pad.clear();
        assert_eq!(
            Note::of_profile(&std::fs::read_to_string(&path).unwrap()),
            note
        );

        // One in the libretro frontend's folder, which `std::fs` can't
        // open, and one that isn't there.
        let dir = crate::hostfs::tests::mapped("almanac-note-pad");
        let path = Path::new("mem://probe.conf");
        crate::hostfs::write(path, &text).unwrap();
        Note::drop_pad(path).unwrap();
        let left = std::fs::read_to_string(dir.join("probe.conf")).unwrap();
        assert_eq!(Note::of_profile(&left), note);
        assert!(Note::drop_pad(Path::new("mem://gone.conf")).is_err());
        crate::hostfs::set_backend(None);
    }

    /// A speed range that was fetched in the settings window and saved is
    /// the almanac's, in a profile in code page 437 too.
    #[test]
    fn a_fetched_speed_range_is_noted_in_the_profile() {
        let range = SpeedRange::parse("10000-60000").unwrap();
        let text = "[game]\nname=Prob\u{e9}\n[emulator]\ncycles=auto 10000-60000\n";
        assert!(almanac::has_own_speed(text));
        let path = crate::test_dir::path("almanac-note-range").join("probe.conf");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for bytes in [text.as_bytes().to_vec(), crate::dosstr::encode_cp437(text)] {
            let utf8 = std::str::from_utf8(&bytes).is_ok();
            std::fs::write(&path, &bytes).unwrap();
            Note::keep_range(&path, range).unwrap();
            let kept = std::fs::read(&path).unwrap();
            assert_eq!(std::str::from_utf8(&kept).is_ok(), utf8);
            let kept = match utf8 {
                true => String::from_utf8(kept).unwrap(),
                false => crate::dosstr::decode_cp437(&kept),
            };
            assert!(kept.starts_with(text), "{kept}");
            assert_eq!(almanac::taken_range(&kept), Some(range));
            assert!(!almanac::has_own_speed(&kept));
        }
    }

    /// The libretro core's folder can be the frontend's, which `std::fs`
    /// can't open.
    #[test]
    fn answers_are_kept_in_the_frontends_folder() {
        crate::hostfs::tests::mapped("almanac-answers");
        let dir = Path::new("mem://rust-dos");
        let (note, _, _) = noted();
        let md5 = "0123456789abcdef0123456789abcdef";
        Answers::open(Some(dir)).keep(md5, note.clone()).unwrap();
        assert_eq!(Answers::open(Some(dir)).of(md5), note);
        crate::hostfs::set_backend(None);
    }

    /// Writing the almanac's settings into a profile allows none of the
    /// drives outside its folder: neither one that was left out as it was
    /// imported, nor one that nobody has looked at yet.
    #[test]
    fn a_profile_with_the_note_leaves_the_same_drives_out() {
        let dir = crate::test_dir::path("almanac-note").join("outside");
        let games = dir.join("games");
        std::fs::create_dir_all(games.join("mine")).unwrap();
        std::fs::create_dir_all(dir.join("CD")).unwrap();
        let text = "[game]\nname=Mine\nsource=0123456789abcdef\n[drives]\nC=mine\n\
                    #outside D=../CD\nE=../CD\n[autoexec]\nGAME\n";
        let (note, own, with) = noted();
        let changed = config::update_profile(text, &own, &with, &[], None);
        let changed = note.into_profile(&changed);
        assert!(changed.contains("cycles=12345"), "{changed}");
        for text in [text, &changed] {
            let game = crate::games::prepare("mine", &own, text, &games, None).unwrap();
            let drives: Vec<u8> = game.drives.iter().map(|d| d.drive).collect();
            assert_eq!(drives, [crate::disk::DRIVE_C], "{text}");
        }
    }

    /// The note is read as it was written, in a profile whose other lines
    /// stay, and a second one takes its place.
    #[test]
    fn a_profile_keeps_the_note() {
        let (mut note, ..) = noted();
        let profile = "[game]\r\nname=Probe\r\n\r\n[autoexec]\r\nPROBE\r\n";
        let text = note.into_profile(profile);
        // Before the commands, so that one added at the end stays a command.
        assert!(text.ends_with("\r\n\r\n[autoexec]\r\nPROBE\r\n"), "{text}");
        assert!(!text.replace("\r\n", "").contains('\n'), "{text}");
        assert_eq!(Note::of_profile(&text), note);
        let parsed = config::parse(&text, Path::new(""), None);
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        assert_eq!(parsed.autoexec, ["PROBE"]);
        note.never = true;
        let again = note.into_profile(&text);
        assert_eq!(again.matches("[almanac]").count(), 1);
        assert_eq!(Note::of_profile(&again), note);
        assert_eq!(Note::default().into_profile(&again), profile);
        // The player's comment in it stays, and so does the order of a
        // profile without commands of its own.
        let comment = again.replace("[autoexec]", "# Mine\r\n[autoexec]");
        assert!(note.into_profile(&comment).contains("# Mine\r\n"));
        let launch = "[launch]\ngame=C:\\PROBE.EXE\n";
        assert!(note.into_profile(launch).starts_with(launch));
    }

    /// The settings the almanac set count while they are the ones in use,
    /// whoever changes them. One it didn't set, or doesn't track, doesn't
    /// matter.
    #[test]
    fn a_changed_setting_ends_the_note() {
        let (note, own, with) = noted();
        assert!(note.holds(&with) && !note.holds(&own));
        let more = "[emulator]\ncpu=386\ncycles=12345\nems=false\n[mixer]\nmaster=40\n";
        assert!(note.holds(&settings(more)));
        assert!(!note.holds(&settings("[emulator]\ncpu=386\ncycles=9000\n")));
        // For a program from the prompt: the player's own settings.
        assert!(note.own_holds(&own));
        assert!(!note.own_holds(&settings("[emulator]\ncpu=pentium\ncycles=8000\n")));
        // One of the machine that the almanac didn't name.
        let more = "[emulator]\ncpu=486\ncycles=8000\nmemsize=32\n";
        assert!(!note.own_holds(&settings(more)));
        assert!(note.over(&own) == with);
        // Rust-dos 1.11.2 noted `cd_pregap` at its default as `zeros`.
        let mut older = note.clone();
        older.own.insert("emulator.cd_pregap".into(), "zeros".into());
        assert!(older.own_holds(&own));
        // A Windows game that nobody has reported on says nothing of it.
        let (mut note, _, _) = noted();
        note.entry.as_mut().unwrap().source = almanac::UNREPORTED.to_string();
        assert_eq!(note.over(&settings(more)).memsize, Some(32));
        assert!(!Note::default().holds(&own), "nothing was set");
    }

    /// A configuration that names the default's processor and memory is
    /// asked nothing about them.
    #[test]
    fn a_default_that_is_named_is_no_change() {
        let default = Settings::default();
        let named = settings("[emulator]\ncpu=486\nmemsize=16\n");
        assert_eq!(changes(&named, &default), []);
        let other = settings("[emulator]\ncpu=386\nmemsize=8\n");
        let keys: Vec<String> = changes(&other, &default).into_iter().map(|c| c.key).collect();
        assert_eq!(keys, ["emulator.cpu", "emulator.memsize"]);
    }

    /// "Never" and a program the almanac doesn't know keep it quiet, the
    /// second for some days and not for a date far away.
    #[test]
    fn answers_keep_the_almanac_quiet() {
        let today = day("2026-12-24");
        let mut note = Note::default();
        assert!(!note.quiet(today));
        note.unknown(today);
        assert!(note.quiet(today) && note.quiet(day("2026-12-30")));
        assert!(!note.quiet(day("2026-12-31")) && !note.quiet(day("2020-01-01")));
        note = Note {
            never: true,
            ..Note::default()
        };
        assert!(note.quiet(day("2036-01-01")));
    }

    /// A mapping that waited for a gamepad is asked about once there is
    /// one, though the almanac knew nothing else of the program, unless
    /// the player wants no question about it.
    #[test]
    fn a_mapping_waits_for_a_gamepad() {
        let today = day("2026-12-24");
        let mut note = Note::default();
        note.unknown(today);
        let gamepad = Inputs {
            gamepad: true,
            touchscreen: None,
        };
        let none = Inputs::default();
        assert!(!note.waits_for(gamepad));
        note.pad_later = true;
        let text = note.into_profile("[game]\nname=Probe\n");
        assert!(text.contains("\ngamepad=later\n"), "{text}");
        assert_eq!(Note::of_profile(&text), note);
        assert!(note.quiet(today) && note.waits_for(gamepad) && !note.waits_for(none));
        // A game whose configuration was validated is left alone.
        assert!(note.may_ask(today, false, gamepad) && !note.may_ask(today, true, gamepad));
        assert!(!Note::default().may_ask(today, true, gamepad));
        note.never = true;
        assert!(!note.waits_for(gamepad) && !note.may_ask(today, false, gamepad));
    }

    /// Settings for a touchscreen wait for one, not for a gamepad, and the
    /// ones taken stay in the note with those of a newer Rust-DOS left out.
    #[test]
    fn touch_settings_are_kept_and_wait_for_a_touchscreen() {
        let (mut note, ..) = noted();
        note.touch_later.set("direct_touch", "on").unwrap();
        let text = note.into_profile("[game]\nname=Probe\n");
        assert!(text.contains("\ntouch_later.direct_touch=on\n"), "{text}");
        assert_eq!(Note::of_profile(&text), note);
        let on = |gamepad, touchscreen| {
            note.waits_for(Inputs {
                gamepad,
                touchscreen,
            })
        };
        assert!(on(false, Some(Touch::default())) && !on(true, None));

        note.touch_later = Touch::default();
        note.touch.set("direct_touch", "hidden").unwrap();
        note.touch.set("touch_hold", "right").unwrap();
        let text = note.into_profile("[game]\nname=Probe\n");
        assert!(text.contains("\ntouch.touch_hold=right\n"), "{text}");
        let newer = text.replace("touch.touch_hold", "touch.scroll=two\ntouch.touch_hold");
        assert_eq!(Note::of_profile(&newer), note);
        // Somebody else's note brings none.
        let other = imported(&text, Path::new(""));
        assert!(Note::of_profile(&other).touch.is_empty());
    }

    /// A package's own note says nothing but that it has one: its "never"
    /// and its entry are somebody else's.
    #[test]
    fn an_imported_profile_keeps_no_foreign_answers() {
        let (mut note, ..) = noted();
        note.never = true;
        let plain = "[game]\nname=Probe\n[emulator]\ncpu=386\n";
        let dir = Path::new("");
        assert_eq!(imported(plain, dir), plain);
        let text = imported(&note.into_profile(plain), dir);
        let kept = Note::of_profile(&text);
        let package = Some(hash(&text, dir));
        assert_eq!(
            kept,
            Note {
                package,
                ..Note::default()
            }
        );
        let changed = text.replace("cpu=386", "cpu=486");
        assert_ne!(kept.package, Some(hash(&changed, dir)));
        // A note from rust-dos 1.11.2, where the default was `zeros`.
        let pregap = |value: &str| hash(&format!("{plain}cd_pregap={value}\n"), dir);
        assert_eq!(hash(plain, dir), pregap("zeros"));
        assert_ne!(hash(plain, dir), pregap("unreadable"));
    }

    /// The answers for programs from the prompt come back from the file.
    #[test]
    fn answers_are_kept_in_a_file() {
        let dir = std::env::temp_dir().join(format!("almanac-answers-{}", std::process::id()));
        let (note, ..) = noted();
        let mut answers = Answers::open(Some(&dir));
        answers.keep("ABC", note.clone()).unwrap();
        answers
            .keep(
                "def",
                Note {
                    never: true,
                    ..Note::default()
                },
            )
            .unwrap();
        let read = Answers::open(Some(&dir));
        assert_eq!(read.of("abc"), note);
        assert!(read.of("DEF").never);
        assert_eq!(read.of("123"), Note::default());
        // Two that run at once keep each other's.
        let mut other = read;
        answers.keep("111", note.clone()).unwrap();
        other.keep("222", note.clone()).unwrap();
        let read = Answers::open(Some(&dir));
        assert!(read.of("def").never);
        assert_eq!((read.of("111"), read.of("222")), (note.clone(), note));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `almanac_auto=false` was written by every save, so it says nothing,
    /// and `true` is a yes. Saving takes the old line out.
    #[test]
    fn the_old_switch_becomes_the_setting() {
        let old = |value: &str| format!("[emulator]\nalmanac_auto={value}\n");
        let is = |text: &str| settings(text).almanac;
        assert_eq!(is(&old("false")), Setting::DEFAULT);
        assert_eq!(is(&old("true")), Setting::Apply);
        for word in ["off", "false", "no", "0"] {
            let text = format!("[emulator]\nalmanac_auto_lookup={word}\n");
            assert_eq!(is(&text), Setting::Off, "{word}");
        }
        assert_eq!(
            is("[emulator]\nalmanac_auto_lookup=off\nalmanac_auto=true\n"),
            Setting::Off
        );
        for (value, line) in [("true", "almanac_auto_lookup=apply"), ("false", "")] {
            let text = old(value);
            let now = settings(&text);
            let saved = config::update_text(&text, &now, &now, &[], None);
            assert!(!saved.contains("almanac_auto="), "{saved}");
            assert!(saved.contains(line), "{saved}");
            assert_eq!(settings(&saved).almanac, now.almanac);
        }
    }

    /// Development builds of 1.11.1 wrote the setting as `almanac`: it is
    /// read as the same one. Beside the current name it doesn't count, and
    /// a save leaves only the current one. Saving another setting doesn't
    /// change what it is: an `off` that became `ask` would send lookups
    /// without a question.
    #[test]
    fn a_development_builds_name_is_the_same_setting() {
        assert_eq!(settings("[emulator]\nalmanac=off\n").almanac, Setting::Off);
        let dir = crate::test_dir::path("almanac-development-name");
        // Rust-DOS doesn't rewrite a file in a `fixtures` folder as it
        // loads it, and a save writes it.
        let fixtures = dir.join("fixtures");
        std::fs::create_dir_all(&fixtures).unwrap();
        for path in [dir.join("rust-dos.conf"), fixtures.join("rust-dos.conf")] {
            for (text, value) in [
                ("almanac=off\n", "off"),
                ("almanac=off\nalmanac_auto=true\n", "off"),
                ("almanac=ask\nalmanac_auto_lookup=off\n", "off"),
                ("almanac_auto_lookup=off\nalmanac=ask\n", "off"),
                ("almanac_auto_lookup=ask\nalmanac=off\n", "ask"),
            ] {
                let load = || {
                    let loaded = config::load(Some(&path), &dir, None, None, None).unwrap();
                    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
                    Settings::from_config(&loaded)
                };
                for saving in [config::Saving::Changes, config::Saving::All] {
                    std::fs::write(&path, format!("[emulator]\n{text}")).unwrap();
                    let now = load();
                    assert_eq!(now.almanac.name(), value, "{text}");
                    let changed = Settings {
                        scale: 3,
                        ..now.clone()
                    };
                    config::save(&path, &now, &changed, &[], None, saving).unwrap();
                    let text = std::fs::read_to_string(&path).unwrap();
                    let names = |line: &&str| line.starts_with("almanac");
                    let lines: Vec<&str> = text.lines().filter(names).collect();
                    assert_eq!(lines, [format!("almanac_auto_lookup={value}")]);
                    let saved = load();
                    assert_eq!((saved.scale, saved.almanac.name()), (3, value), "{text}");
                }
            }
        }
        let both = "[emulator]\nalmanac_auto_lookup=off\nalmanac=ask\n";
        let now = settings(both);
        let changed = Settings {
            almanac: Setting::Apply,
            ..now.clone()
        };
        let saved = config::update_text(both, &now, &changed, &[], None);
        assert_eq!(saved, "[emulator]\nalmanac_auto_lookup=apply\n");
        // A game's profile goes over a configuration with the current name.
        let base = settings("[emulator]\nalmanac_auto_lookup=ask\n");
        let text = "[emulator]\nalmanac=off\n[autoexec]\nPROBE\n";
        let prepared = crate::games::prepare("probe", &base, text, Path::new(""), None);
        assert_eq!(prepared.unwrap().settings.almanac, Setting::Off);
    }

    /// A game's profile turns the almanac off for itself, and never on.
    #[test]
    fn a_profile_only_turns_it_off() {
        let start = |base: &str, own: &str| {
            let base = settings(&format!("[emulator]\nalmanac_auto_lookup={base}\n"));
            let text = format!("[emulator]\nalmanac_auto_lookup={own}\n[autoexec]\nPROBE\n");
            let prepared = crate::games::prepare("probe", &base, &text, Path::new(""), None);
            prepared.unwrap().settings.almanac
        };
        assert_eq!(start("off", "apply"), Setting::Off);
        assert_eq!(start("ask", "apply"), Setting::Ask);
        assert_eq!(start("ask", "never"), Setting::Never);
    }
}
