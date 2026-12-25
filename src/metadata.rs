//! The metadata file that can come with a game's configuration: which game
//! and edition it is, which version of it is used, and whether someone
//! validated that it runs well with that configuration. It is beside the
//! configuration file with its name, `rust-dos.meta` for `rust-dos.conf`:
//!
//! ```ini
//! [game]
//! title=Commander Keen 4
//! developer=id Software
//! release_date=1991-12-15
//! edition=Shareware
//!
//! [patch]
//! version=1.4
//! latest=true
//!
//! [configuration]
//! known_good=true
//! author=Jane Doe
//! revision=1.2.0
//! config_hash=sha256:<hex>
//!
//! [known_good]
//! emulator.cpu=486
//! ```
//!
//! `config_hash` and `[known_good]` are the settings the configuration
//! was validated with, which `rust-dos known-good` writes and a start
//! checks the configuration against (known_good.rs). Every line is
//! optional. A package's file is copied beside the profile
//! made from it (`bring`), where a launch finds it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::cpu::Cpu;
use crate::hostfs;

/// The revision of a configuration whose metadata names none.
pub const DEFAULT_REVISION: &str = "1.0.0";

/// The name of a package's metadata file, at its root.
pub const PACKAGE_METADATA: &str = "rust-dos.meta";

/// The notice of a known-good configuration.
pub const KNOWN_GOOD: &str = "Known-good configuration";

/// The first line of a copy made by `bring`, which a later import may
/// replace or remove. A file without it is the player's own.
const COPIED: &str = "# Copied from the game's package or folder, and replaced on import.\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub title: Option<String>,
    pub developer: Option<String>,
    /// A year, a month (`1991-12`) or a day (`1991-12-15`).
    pub release_date: Option<String>,
    pub edition: Option<String>,
    /// The version of the game that is used.
    pub version: Option<String>,
    /// Whether that version is the last one there is; None where nobody
    /// has checked.
    pub latest: Option<bool>,
    /// Someone validated that the game runs well with the configuration.
    pub known_good: bool,
    /// Who made the configuration and this file.
    pub author: Option<String>,
    /// The revision of the configuration.
    pub revision: String,
    /// The hash of the known-good settings (`config_hash`).
    pub config_hash: Option<String>,
    /// The `[known_good]` settings, in file order.
    pub known_good_settings: Option<Vec<(String, String)>>,
    /// How the configuration compares with them, once `started` has
    /// checked it.
    pub check: Option<crate::known_good::Check>,
    /// The file is the copy an import put beside a game's profile
    /// (`bring`), whose known-good settings are the package's
    /// configuration's, not the profile's.
    pub copied: bool,
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            title: None,
            developer: None,
            release_date: None,
            edition: None,
            version: None,
            latest: None,
            known_good: false,
            author: None,
            revision: DEFAULT_REVISION.to_string(),
            config_hash: None,
            known_good_settings: None,
            check: None,
            copied: false,
        }
    }
}

/// Whether `text` is a year, a month or a day, as `1991-12-15`.
fn valid_date(text: &str) -> bool {
    let digits =
        |part: &str, len: usize| part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = text.split('-').collect();
    let well_formed = digits(parts[0], 4) && parts[1..].iter().all(|p| digits(p, 2));
    let full = match parts.len() {
        1 => format!("{text}-01-01"),
        2 => format!("{text}-01"),
        3 => text.to_string(),
        _ => return false,
    };
    well_formed && chrono::NaiveDate::parse_from_str(&full, "%Y-%m-%d").is_ok()
}

/// The metadata in `text`, and what in it couldn't be read.
pub fn parse(text: &str) -> (Metadata, Vec<String>) {
    let mut meta = Metadata::default();
    let mut warnings = Vec::new();
    let mut section = String::new();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        let mut warn = |message: String| warnings.push(format!("line {}: {}", i + 1, message));
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            if section == crate::known_good::SECTION {
                meta.known_good_settings.get_or_insert_with(Vec::new);
            } else if !["game", "patch", "configuration"].contains(&section.as_str()) {
                warn(format!("unknown section [{}]", name.trim()));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warn(format!("'{line}' is not a key=value line"));
            continue;
        };
        if section == crate::known_good::SECTION {
            let list = meta.known_good_settings.get_or_insert_with(Vec::new);
            list.push((key.trim().to_string(), value.trim().to_string()));
            continue;
        }
        let key = key.trim().to_ascii_lowercase();
        // What is shown on one line can't hold control characters.
        let value: String = value.trim().chars().filter(|c| !c.is_control()).collect();
        if value.is_empty() {
            continue;
        }
        let flag = crate::config::parse_bool(&value);
        match (section.as_str(), key.as_str()) {
            ("game", "title") => meta.title = Some(value),
            ("game", "developer") => meta.developer = Some(value),
            ("game", "edition") => meta.edition = Some(value),
            ("game", "release_date") if valid_date(&value) => meta.release_date = Some(value),
            ("game", "release_date") => warn(format!(
                "invalid release_date '{value}' (1991, 1991-12 or 1991-12-15)"
            )),
            ("patch", "version") => meta.version = Some(value),
            ("patch", "latest") if flag.is_some() => meta.latest = flag,
            ("configuration", "known_good") if flag.is_some() => {
                meta.known_good = flag == Some(true);
            }
            ("patch", "latest") | ("configuration", "known_good") => {
                warn(format!("invalid {key} '{value}' (true or false)"));
            }
            ("configuration", "author") => meta.author = Some(value),
            ("configuration", "revision") => meta.revision = value,
            ("configuration", "config_hash") => meta.config_hash = Some(value),
            // The unknown section has its warning already.
            ("game" | "patch" | "configuration" | "", _) => {
                warn(format!("unknown setting '{key}'"));
            }
            _ => {}
        }
    }
    (meta, warnings)
}

/// The metadata file of the configuration file `conf` (`game.meta` for
/// `game.conf`).
pub fn path_of(conf: &Path) -> PathBuf {
    conf.with_extension("meta")
}

/// The metadata beside the configuration file `conf`, if there is some,
/// and what to warn of.
pub fn beside(conf: &Path) -> (Option<Metadata>, Vec<String>) {
    let file = path_of(conf);
    match hostfs::read(&file) {
        Ok(data) => {
            let text = crate::dosstr::decode_cp437(&data);
            let (mut meta, warnings) = parse(&text);
            meta.copied = text.starts_with(COPIED);
            let named = |w| format!("{}: {}", file.display(), w);
            (Some(meta), warnings.into_iter().map(named).collect())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => (None, Vec::new()),
        Err(e) => (None, vec![format!("cannot read {}: {}", file.display(), e)]),
    }
}

/// Put the metadata `text` that came with an imported game beside its
/// profile `conf`, or with None take away what an import put there. A file
/// the player made there stays as it is.
pub fn bring(conf: &Path, text: Option<&str>) -> Result<(), String> {
    let file = path_of(conf);
    let there = match hostfs::read(&file) {
        Ok(data) => Some(crate::dosstr::decode_cp437(&data)),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(format!("cannot read {}: {}", file.display(), e)),
    };
    if there.as_ref().is_some_and(|t| !t.starts_with(COPIED)) {
        return Ok(());
    }
    let wanted = text.map(|t| format!("{COPIED}{}", t.trim_start_matches('\u{feff}')));
    if there == wanted {
        return Ok(());
    }
    match wanted {
        Some(text) => hostfs::write(&file, text),
        None => hostfs::remove_file(&file),
    }
    .map_err(|e| format!("cannot write {}: {}", file.display(), e))
}

/// Delete the profile `conf` and its metadata, which says nothing of
/// another game that gets the same file name later.
pub fn delete_profile(conf: &Path) -> Result<(), String> {
    hostfs::remove_file(conf).map_err(|e| format!("cannot delete {}: {}", conf.display(), e))?;
    let file = path_of(conf);
    match hostfs::remove_file(&file) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("cannot delete {}: {}", file.display(), e))
        }
        _ => Ok(()),
    }
}

impl Metadata {
    /// The notice of a known-good configuration: its title, and the
    /// revision and author under it.
    pub fn notice(&self) -> Option<(String, String)> {
        let by = self
            .author
            .as_ref()
            .map_or(String::new(), |a| format!(" by {a}"));
        let drifted = matches!(
            self.check,
            Some(crate::known_good::Check::Differs(_) | crate::known_good::Check::Edited)
        );
        (self.known_good && !drifted).then(|| {
            (
                KNOWN_GOOD.to_string(),
                format!("Revision {}{}", self.revision, by),
            )
        })
    }

    /// The warning that a known-good configuration no longer has the
    /// settings it was validated with: the first difference, how many
    /// more there are, and the key of the settings window, whose Games
    /// page puts them back, where the front end has that page.
    pub fn warning(&self, restore_key: Option<&str>) -> Option<(String, String)> {
        use crate::known_good::Check;
        if !self.known_good {
            return None;
        }
        let title = format!(
            "Configuration changed since it was validated (revision {})",
            self.revision
        );
        let detail = match self.check.as_ref()? {
            Check::Edited => "The known-good settings were edited".to_string(),
            Check::Differs(list) => {
                let first = list.first().map(|d| d.describe()).unwrap_or_default();
                let more = match list.len() {
                    0 | 1 => String::new(),
                    n => format!(" and {} more", n - 1),
                };
                match restore_key {
                    Some(key) => format!("{first}{more}. {key} to restore"),
                    None => format!("{first}{more}"),
                }
            }
            Check::Unrecorded | Check::Matches => return None,
        };
        Some((title, detail))
    }

    /// All of it on one line, for the log.
    pub fn summary(&self) -> String {
        let mut parts = vec![self.title.clone().unwrap_or_else(|| "untitled".to_string())];
        parts.extend(self.developer.as_ref().map(|d| format!("developed by {d}")));
        parts.extend(self.release_date.as_ref().map(|d| format!("released {d}")));
        parts.extend(self.edition.as_ref().map(|e| format!("edition {e}")));
        let version = self.version.as_deref().unwrap_or("unknown");
        let latest = match self.latest {
            Some(true) => "confirmed the latest",
            Some(false) => "not the latest",
            None => "not confirmed the latest",
        };
        parts.push(format!("version {version} ({latest})"));
        let good = if self.known_good {
            "known-good configuration"
        } else {
            "configuration"
        };
        parts.push(format!("{good} revision {}", self.revision));
        parts.extend(self.author.as_ref().map(|a| format!("by {a}")));
        parts.join(", ")
    }
}

/// As a game starts with the configuration file `conf`: log its metadata,
/// check the configuration against its known-good settings and log how
/// it differs, warn of that with `notice` (naming `restore_key`, as
/// `Metadata::warning` does), and return the metadata, for the front end
/// to show.
pub fn started(
    cpu: &mut Cpu,
    conf: &Path,
    notice: bool,
    restore_key: Option<&str>,
) -> Option<Metadata> {
    use crate::known_good::Check;
    let (meta, warnings) = beside(conf);
    for warning in warnings {
        cpu.bus.log_string(&format!("[CONFIG] Warning: {warning}"));
    }
    let mut meta = meta?;
    cpu.bus
        .log_string(&format!("[CONFIG] Game metadata: {}", meta.summary()));
    if meta.config_hash.is_some() || meta.known_good_settings.is_some() {
        let text = hostfs::read(conf).map(|d| crate::dosstr::decode_cp437(&d));
        let dir = conf.parent().unwrap_or(Path::new("."));
        meta.check = text.ok().map(|text| crate::known_good::check(&meta, &text, dir));
    }
    match &meta.check {
        Some(Check::Edited) => cpu.bus.log_string(
            "[CONFIG] The known-good settings were edited: they don't match config_hash",
        ),
        Some(Check::Differs(list)) => {
            cpu.bus.log_string(&format!(
                "[CONFIG] The configuration differs from its known-good settings in {}:",
                list.len()
            ));
            for difference in list {
                cpu.bus.log_string(&format!("[CONFIG]   {}", difference.describe()));
            }
        }
        Some(Check::Matches) => {
            cpu.bus.log_string("[CONFIG] The configuration has its known-good settings")
        }
        _ => {}
    }
    if notice {
        cpu.bus.notices.extend(meta.warning(restore_key));
    }
    Some(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_file_is_read_and_a_revision_defaults() {
        let text = "\u{feff}# Keen\n[Game]\nTitle = Commander Keen 4\nrelease_date=1991-12-15\n\
                    developer=id Software\nedition=Shareware\n[patch]\nversion=1.4\nlatest=yes\n\
                    [configuration]\nknown_good=true\nauthor=Config Team\nrevision=1.2.0\n";
        let (meta, warnings) = parse(text);
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(meta.title.as_deref(), Some("Commander Keen 4"));
        assert_eq!(meta.developer.as_deref(), Some("id Software"));
        assert_eq!(meta.release_date.as_deref(), Some("1991-12-15"));
        assert_eq!(meta.edition.as_deref(), Some("Shareware"));
        assert_eq!(
            (meta.version.as_deref(), meta.latest),
            (Some("1.4"), Some(true))
        );
        assert_eq!(
            meta.summary(),
            "Commander Keen 4, developed by id Software, released 1991-12-15, edition Shareware, \
             version 1.4 (confirmed the latest), known-good configuration \
             revision 1.2.0, by Config Team"
        );
        let (title, detail) = meta.notice().unwrap();
        assert_eq!(title, "Known-good configuration");
        assert_eq!(detail, "Revision 1.2.0 by Config Team");

        let (meta, _) = parse("[configuration]\nknown_good=true\nrevision=\n");
        assert_eq!(meta.notice().unwrap().1, "Revision 1.0.0");
        assert_eq!(meta.latest, None);
        assert_eq!(meta.developer, None);
    }

    #[test]
    fn nothing_is_validated_unless_the_file_says_so() {
        for text in [
            "",
            "[game]\ntitle=X\n",
            "[configuration]\nknown_good=false\n",
            "[configuration]\nknown_good=maybe\n",
            "known_good=true\n",
            "[game]\nknown_good=true\n",
        ] {
            assert_eq!(parse(text).0.notice(), None, "{text}");
        }
        assert_eq!(parse("[configuration]\nknown_good=maybe\n").1.len(), 1);
    }

    #[test]
    fn dates_are_a_year_a_month_or_a_day() {
        for good in ["1991", "1991-12", "1992-02-29"] {
            let (meta, warnings) = parse(&format!("[game]\nrelease_date={good}\n"));
            assert!(warnings.is_empty(), "{good}: {warnings:?}");
            assert_eq!(meta.release_date.as_deref(), Some(good));
            assert_eq!(
                meta.summary(),
                format!(
                    "untitled, released {good}, version unknown (not confirmed the latest), \
                     configuration revision 1.0.0"
                )
            );
        }
        for bad in [
            "91",
            "1991-13",
            "1991-02-29",
            "1991-2-1",
            "1991-12-15-1",
            "Dec 1991",
            "1991-",
        ] {
            assert!(!valid_date(bad), "{bad}");
        }
    }

    #[test]
    fn an_import_replaces_its_own_copy_and_leaves_the_players_file() {
        let dir = crate::test_dir::path("metadata-bring");
        std::fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("keen4.conf");
        let file = dir.join("keen4.meta");
        bring(&conf, Some("[game]\ntitle=Keen\n")).unwrap();
        assert_eq!(beside(&conf).0.unwrap().title.as_deref(), Some("Keen"));
        bring(&conf, Some("[game]\ntitle=Keen 4\n")).unwrap();
        assert_eq!(beside(&conf).0.unwrap().title.as_deref(), Some("Keen 4"));
        bring(&conf, None).unwrap();
        assert!(!file.exists());

        std::fs::write(&file, "[game]\ntitle=Mine\n").unwrap();
        bring(&conf, Some("[game]\ntitle=Theirs\n")).unwrap();
        bring(&conf, None).unwrap();
        assert_eq!(beside(&conf).0.unwrap().title.as_deref(), Some("Mine"));

        std::fs::write(&conf, "").unwrap();
        delete_profile(&conf).unwrap();
        assert!(!conf.exists() && !file.exists());
        assert_eq!(beside(&conf), (None, Vec::new()));
    }

    #[test]
    fn a_profile_the_frontend_keeps_is_deleted_with_its_metadata() {
        // The libretro core's games folder can be the frontend's, at a
        // path `std::fs` can't open.
        let dir = hostfs::tests::mapped("metadata-delete");
        let conf = Path::new("mem://games/keen4.conf");
        hostfs::create_dir_all("mem://games").unwrap();
        hostfs::write(conf, "[game]\nname=Keen\n").unwrap();
        bring(conf, Some("[game]\ntitle=Keen 4\n")).unwrap();
        assert!(dir.join("games/keen4.meta").is_file());
        delete_profile(conf).unwrap();
        assert_eq!(std::fs::read_dir(dir.join("games")).unwrap().count(), 0);
        // One without metadata too.
        hostfs::write(conf, "").unwrap();
        assert_eq!(delete_profile(conf), Ok(()));
        hostfs::set_backend(None);
    }
}
