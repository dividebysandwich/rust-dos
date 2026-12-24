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
//! ```
//!
//! The settings are those that the almanac set, as `config::setting_entries`
//! writes them. While a start has the same ones, wherever they come from,
//! nothing is asked. Once one of them differs, the note no longer counts:
//! nobody has to clear it as a setting changes, in the window or in an
//! editor.

use crate::almanac;
use crate::config::{self, Settings};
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

/// The configuration file's `almanac`: whether a start looks a game up.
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

    pub fn parse(value: &str) -> Option<Setting> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "ask" => Setting::Ask,
            "apply" => Setting::Apply,
            "off" => Setting::Off,
            "never" => Setting::Never,
            _ => return None,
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

/// A setting that the almanac's answer changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub from: String,
    pub to: String,
}

/// What playing with the settings `with` changes over `own`.
pub fn changes(own: &Settings, with: &Settings) -> Vec<Change> {
    let own = values(own);
    values(with)
        .into_iter()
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
        .map(|s| format!("{}.{}", s.section.to_ascii_lowercase(), config::renamed(&s.section, &s.key.to_ascii_lowercase())))
        .filter_map(|key| Some((with.get(&key)?.clone(), key)))
        .map(|(value, key)| (key, value))
        .collect()
}

/// The hash of the settings the almanac knows, for a package's profile.
pub fn hash(settings: &Settings) -> String {
    crate::known_good::hash(&values(settings).into_iter().collect::<Vec<_>>())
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

/// What is kept for a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Where its settings came from, with the values the almanac set.
    pub entry: Option<Entry>,
    pub set: Values,
    /// For a program from the prompt: what the player's own configuration
    /// had for them as they said yes.
    pub own: Values,
    /// "Never for this game".
    pub never: bool,
    /// The almanac didn't know the program, and isn't asked until then.
    pub unknown_until: Option<NaiveDate>,
    /// The DOS path of the program that ran, for a profile that starts a
    /// batch file.
    pub program: Option<String>,
    /// The hash of a package's settings as they were imported, if it brought
    /// a note.
    pub package: Option<String>,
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
        lines
    }

    /// The `[almanac]` section of the profile `text`.
    pub fn of_profile(text: &str) -> Note {
        let sections = sections(text);
        let lines = sections.into_iter().filter(|(name, _)| name == SECTION);
        Note::read(&lines.flat_map(|(_, lines)| lines).collect::<Vec<_>>())
    }

    /// The profile `text` with this as its `[almanac]` section, or without
    /// one if there is nothing to keep.
    pub fn into_profile(&self, text: &str) -> String {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut inside = false;
        let mut kept: Vec<&str> = Vec::new();
        for line in text.lines() {
            if let Some(name) = header(line) {
                inside = name == SECTION;
            }
            if !inside {
                kept.push(line);
            }
        }
        while kept.last().is_some_and(|l| l.trim().is_empty()) {
            kept.pop();
        }
        let mut out = kept.join(newline);
        out.push_str(newline);
        let lines = self.lines();
        if !lines.is_empty() {
            let section = format!("[{SECTION}]");
            for line in ["", &section].into_iter().chain(lines.iter().map(String::as_str)) {
                out.push_str(line);
                out.push_str(newline);
            }
        }
        out
    }

    /// Whether the settings in use, `now`, are still the ones that the
    /// almanac set.
    pub fn holds(&self, now: &Settings) -> bool {
        let now = values(now);
        self.entry.is_some() && self.set.iter().all(|(key, value)| now.get(key) == Some(value))
    }

    /// Whether the player's own settings are still the ones they said yes
    /// with.
    pub fn own_holds(&self, own: &Settings) -> bool {
        let own = values(own);
        self.entry.is_some() && self.own.iter().all(|(key, value)| own.get(key) == Some(value))
    }

    /// The player plays with the almanac's settings `set` from now on, with
    /// the settings `own` besides.
    pub fn accept(&mut self, entry: Entry, set: Values, own: &Settings) {
        let own = values(own);
        self.own = set
            .keys()
            .map(|key| (key.clone(), own.get(key).cloned().unwrap_or_default()))
            .collect();
        self.entry = Some(entry);
        self.set = set;
        self.unknown_until = None;
        self.package = None;
    }

    /// The settings `own` with those that the almanac set.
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
        almanac::layer(own, &settings, crate::hostdirs::home_dir().as_deref())
    }

    /// Whether a start on the day `today` leaves the almanac alone,
    /// whatever the settings are.
    pub fn quiet(&self, today: NaiveDate) -> bool {
        // A clock that was wrong doesn't keep it quiet for years.
        let last = today + chrono::Duration::days(UNKNOWN_DAYS);
        self.never || self.unknown_until.is_some_and(|until| today < until && until <= last)
    }

    /// The almanac doesn't know the program.
    pub fn unknown(&mut self, today: NaiveDate) {
        self.unknown_until = Some(today + chrono::Duration::days(UNKNOWN_DAYS));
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
}

impl Answers {
    /// Those kept in the folder `dir`, rust-dos's own.
    pub fn open(dir: Option<&Path>) -> Answers {
        let file = dir.map(|dir| dir.join(REMEMBERED));
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let notes = sections(&text.unwrap_or_default())
            .into_iter()
            .map(|(md5, lines)| (md5, Note::read(&lines)))
            .collect();
        Answers { file, notes }
    }

    pub fn of(&self, md5: &str) -> Note {
        let kept = self.notes.iter().find(|(name, _)| name.eq_ignore_ascii_case(md5));
        kept.map(|(_, note)| note.clone()).unwrap_or_default()
    }

    /// Keep `note`, the newest last: the oldest go once there are many.
    pub fn keep(&mut self, md5: &str, note: Note) -> Result<(), String> {
        self.notes.retain(|(name, _)| !name.eq_ignore_ascii_case(md5));
        self.notes.push((md5.to_ascii_lowercase(), note));
        self.notes.drain(..self.notes.len().saturating_sub(MOST));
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
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::replace_file(file, text.as_bytes())
    }
}
