//! What Rust-DOS sends by itself, and the player's word on it: the check
//! for a newer version at the start (version_check.rs) and the lookup of a
//! game in the almanac (almanac.rs). Nothing goes out before the player
//! has agreed once. The window asks (config_ui/consent_box.rs), and the
//! answer is a setting: `version_check` and `almanac`, in the player's
//! configuration file. Where there is no such file of their own, it is in
//! `asked` in Rust-DOS's own folder.
//!
//! A setting that nobody chose is no answer. Of a file that an earlier
//! Rust-DOS wrote whole, that is every setting at its default
//! (`Config::as_main`). One that is off needs no question.

use std::path::{Path, PathBuf};

use crate::almanac_note::Setting as Almanac;
use crate::config::{self, SettingKey, Settings};
use crate::version_check::Setting as Versions;

/// The file with the answers of a player without a configuration file.
const FILE: &str = "asked";

/// A request that Rust-DOS makes by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// The check for a newer version.
    Versions,
    /// The lookup of a game in the almanac.
    Lookups,
}

impl Request {
    const ALL: [Request; 2] = [Request::Versions, Request::Lookups];

    fn key(self) -> SettingKey {
        match self {
            Request::Versions => ("emulator", "version_check"),
            Request::Lookups => ("emulator", "almanac"),
        }
    }

    fn is_on(self, settings: &Settings) -> bool {
        match self {
            Request::Versions => settings.version_check.is_on(),
            Request::Lookups => settings.almanac.is_on(),
        }
    }

    fn is_never(self, settings: &Settings) -> bool {
        match self {
            Request::Versions => settings.version_check == Versions::Never,
            Request::Lookups => settings.almanac == Almanac::Never,
        }
    }

    /// The player's answer, as the setting.
    fn choose(self, on: bool, settings: &mut Settings) {
        match (self, on) {
            (Request::Versions, true) => settings.version_check = Versions::On,
            (Request::Versions, false) => settings.version_check = Versions::Off,
            (Request::Lookups, true) => settings.almanac = Almanac::Ask,
            (Request::Lookups, false) => settings.almanac = Almanac::Off,
        }
        settings.choose(&[self.key()]);
    }
}

/// Whether `settings` are those of a copy that came with a game: either
/// setting is `never`, which only somebody who ships one writes.
pub fn shipped(settings: &Settings) -> bool {
    Request::ALL
        .iter()
        .any(|request| request.is_never(settings))
}

/// Whether this copy may put a question about Rust-DOS itself to the
/// player. Every such question has to go through here, those that a later
/// version adds too: a copy sold with a game never shows one, whatever its
/// files leave unset. Nor does a run that nobody watches (`watched`), which
/// would stop at it for good.
pub fn may_ask(settings: &Settings, watched: bool) -> bool {
    watched && !shipped(settings)
}

/// Whether the window's lines start switched on, as both settings are by
/// default. The window shows them, and nothing goes out before the player
/// goes on from it.
pub const STARTS_ON: bool = true;

/// The lines of the window that asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Question {
    pub versions: bool,
    pub lookups: bool,
}

impl Question {
    pub fn is_empty(self) -> bool {
        !self.versions && !self.lookups
    }
}

/// What the player said to each line that showed. A line that didn't has
/// no answer, and is asked about when it matters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub versions: Option<bool>,
    pub lookups: Option<bool>,
}

impl Answer {
    /// Make these the player's settings.
    pub fn apply(self, settings: &mut Settings) {
        for (request, on) in [
            (Request::Versions, self.versions),
            (Request::Lookups, self.lookups),
        ] {
            if let Some(on) = on {
                request.choose(on, settings);
            }
        }
    }
}

/// The player's word in this run. The settings it is asked about are those
/// below any game's profile.
#[derive(Debug)]
pub struct Consent {
    /// Where an answer goes without a configuration file of the player's.
    file: Option<PathBuf>,
    watched: bool,
    /// The player wants to be asked another time: nothing goes out in this
    /// run.
    later: bool,
    /// The window's answer, for the front end: None in it means later.
    pub said: Option<Option<Answer>>,
}

impl Consent {
    /// For a run with `settings`, which get the answers kept in the folder
    /// `dir` unless they are from the player's own file (`own`). What
    /// another file switches on, such as one that came with a game, isn't
    /// the player's answer.
    pub fn new(settings: &mut Settings, own: bool, dir: Option<&Path>, watched: bool) -> Self {
        let file = dir.filter(|_| !own).map(|dir| dir.join(FILE));
        if !own {
            let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
            let kept = config::parse(&text.unwrap_or_default(), Path::new(""), None);
            for request in Request::ALL {
                if !request.is_on(settings) {
                    continue;
                }
                let on = match request {
                    Request::Versions => kept.version_check.map(Versions::is_on),
                    Request::Lookups => kept.almanac.map(Almanac::is_on),
                };
                match on {
                    Some(on) => request.choose(on, settings),
                    None => *settings = settings.at_default(&[request.key()], None),
                }
            }
        }
        Consent {
            file,
            watched,
            later: false,
            said: None,
        }
    }

    /// Whether the player agreed to `request`.
    pub fn given(&self, settings: &Settings, request: Request) -> bool {
        request.is_on(settings) && !settings.follows_default(&[request.key()])
    }

    /// Whether the player is to be asked before `request` goes out.
    pub fn open(&self, settings: &Settings, request: Request) -> bool {
        !self.later
            && may_ask(settings, self.watched)
            && request.is_on(settings)
            && !self.given(settings, request)
    }

    /// Whether `request` can go out in this run, if only after a question.
    pub fn possible(&self, settings: &Settings, request: Request) -> bool {
        self.given(settings, request) || self.open(settings, request)
    }

    /// Of the lines `wanted`, those that are open.
    pub fn question(&self, settings: &Settings, wanted: Question) -> Question {
        Question {
            versions: wanted.versions && self.open(settings, Request::Versions),
            lookups: wanted.lookups && self.open(settings, Request::Lookups),
        }
    }

    /// The player didn't answer: not in this run.
    pub fn ask_later(&mut self) {
        self.later = true;
    }

    /// Keep the answers in `settings` for a player without a configuration
    /// file of their own.
    pub fn keep(&self, settings: &Settings) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Err("there is no folder to keep the answer in".to_string());
        };
        let mut text =
            String::from("# What you let Rust-DOS ask for on the internet.\n[emulator]\n");
        for request in Request::ALL {
            let (_, key) = request.key();
            let value = match request {
                Request::Versions => settings.version_check.name(),
                Request::Lookups => settings.almanac.name(),
            };
            if !settings.follows_default(&[request.key()]) {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::replace_file(file, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Request::{Lookups, Versions as Check};

    fn read(text: &str) -> Settings {
        let text = format!("[emulator]\n{text}");
        Settings::from_config(&config::parse(&text, Path::new(""), None))
    }

    fn own(settings: &mut Settings) -> Consent {
        Consent::new(settings, true, None, true)
    }

    /// What the player's own file leaves open, and what it lets out.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn a_written_setting_is_an_answer() {
        for (text, open, given) in [
            ("", [true, true], [false, false]),
            ("version_check=true\n", [false, true], [true, false]),
            ("version_check=false\n", [false, true], [false, false]),
            ("almanac=ask\n", [true, false], [false, true]),
            ("almanac=apply\n", [true, false], [false, true]),
            ("almanac=off\n", [true, false], [false, false]),
            (
                "version_check=default\nalmanac=default\n",
                [true, true],
                [false, false],
            ),
            // The older line that every save wrote says nothing.
            ("almanac_auto=false\n", [true, true], [false, false]),
        ] {
            let mut settings = read(text);
            let consent = own(&mut settings);
            let all = [Check, Lookups];
            assert_eq!(all.map(|r| consent.open(&settings, r)), open, "{text}");
            assert_eq!(all.map(|r| consent.given(&settings, r)), given, "{text}");
        }
    }

    /// A copy that came with a game asks nothing and sends nothing that its
    /// file doesn't switch on, with either `never` alone too.
    #[test]
    fn a_shipped_copy_never_asks() {
        for text in [
            "version_check=never\nalmanac=never\n",
            "version_check=never\n",
            "almanac=never\n",
        ] {
            let mut settings = read(text);
            assert!(shipped(&settings) && !may_ask(&settings, true));
            let consent = own(&mut settings);
            for request in [Check, Lookups] {
                assert!(!consent.possible(&settings, request), "{text}: {request:?}");
            }
        }
        assert!(!shipped(&read("version_check=false\nalmanac=off\n")));
    }

    /// Only the lines that matter show, and one left out has no answer.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn a_line_left_out_stays_open() {
        let mut settings = read("");
        let mut consent = own(&mut settings);
        let wanted = |versions, lookups| Question { versions, lookups };
        // A game whose configuration is validated.
        let asked = consent.question(&settings, wanted(true, false));
        assert_eq!(asked, wanted(true, false));
        let said = Answer {
            versions: Some(false),
            lookups: None,
        };
        said.apply(&mut settings);
        assert!(!consent.possible(&settings, Check));
        // The next game without one.
        assert_eq!(
            consent.question(&settings, wanted(true, true)),
            wanted(false, true)
        );
        assert!(consent.question(&settings, wanted(true, false)).is_empty());
        // Another time: not in this run, and nothing goes out.
        consent.ask_later();
        assert!(!consent.possible(&settings, Lookups));
        assert!(own(&mut settings).open(&settings, Lookups));
    }

    #[test]
    #[cfg(not(feature = "distro"))]
    fn nobody_is_asked_where_nobody_watches() {
        let mut settings = read("");
        let consent = Consent::new(&mut settings, true, None, false);
        assert!(!consent.possible(&settings, Check) && !consent.possible(&settings, Lookups));
        let mut settings = read("version_check=true\n");
        let consent = Consent::new(&mut settings, true, None, false);
        assert!(consent.given(&settings, Check));
    }

    /// A file that came with a game can switch both off, not on. The answer
    /// is kept beside it, once.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn without_a_file_of_their_own_the_answer_is_kept_apart() {
        let dir = crate::test_dir::path("consent");
        let _ = std::fs::remove_file(dir.join(FILE));
        let start = |text: &str| {
            let mut settings = read(text);
            let consent = Consent::new(&mut settings, false, Some(&dir), true);
            (settings, consent)
        };
        let theirs = "version_check=true\nalmanac=apply\n";
        let (mut settings, consent) = start(theirs);
        assert!(consent.open(&settings, Check) && consent.open(&settings, Lookups));
        Answer {
            versions: Some(true),
            lookups: None,
        }
        .apply(&mut settings);
        consent.keep(&settings).unwrap();
        let (mut settings, consent) = start(theirs);
        assert!(consent.given(&settings, Check) && consent.open(&settings, Lookups));
        Answer {
            versions: None,
            lookups: Some(false),
        }
        .apply(&mut settings);
        consent.keep(&settings).unwrap();
        let (settings, consent) = start(theirs);
        assert!(consent.given(&settings, Check) && !consent.possible(&settings, Lookups));
        let (settings, consent) = start("version_check=false\n");
        assert!(!consent.possible(&settings, Check));
    }
}
