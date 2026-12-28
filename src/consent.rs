//! What Rust-DOS sends by itself, and the player's word on it: the check
//! for a newer version at the start (version_check.rs) and the lookup of a
//! game in the almanac (almanac.rs). Nothing goes out before the player
//! has agreed once. The window asks (config_ui/consent_box.rs), and the
//! answer is a line of the player's own configuration file
//! (`config::own_file`), `version_check` or `almanac_auto_lookup`,
//! whichever file the run has its settings from. Where that file isn't
//! there, or can't be written, the answer is in `asked` in Rust-DOS's own
//! folder.
//!
//! Another file, such as one that came with a game, can switch both off
//! for its runs, but what it switches on is no answer. Nor is a setting
//! that nobody chose: of a file that an earlier Rust-DOS wrote whole, that
//! is every setting at its default (`Config::as_main`). One that is off
//! needs no question.

use std::path::{Path, PathBuf};

use crate::almanac_note::Setting as Almanac;
use crate::config::{self, SettingKey, Settings};
use crate::hostfs;
use crate::version_check::Setting as Versions;

/// The name of `asked_file`.
const FILE: &str = "asked";

/// The file with the answers that the player's own configuration file
/// doesn't have.
pub fn asked_file() -> Option<PathBuf> {
    config::user_dir().map(|dir| dir.join(FILE))
}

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
            Request::Lookups => ("emulator", "almanac_auto_lookup"),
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

    /// The player's answer, as the setting. One that is on already stays as
    /// it is: `almanac_auto_lookup=apply` is on too.
    fn choose(self, on: bool, settings: &mut Settings) {
        if on != self.is_on(settings) {
            match self {
                Request::Versions if on => settings.version_check = Versions::On,
                Request::Versions => settings.version_check = Versions::Off,
                Request::Lookups if on => settings.almanac = Almanac::Ask,
                Request::Lookups => settings.almanac = Almanac::Off,
            }
        }
        settings.choose(&[self.key()]);
    }

    /// What `answer` says to it.
    fn said_in(self, answer: Answer) -> Option<bool> {
        match self {
            Request::Versions => answer.versions,
            Request::Lookups => answer.lookups,
        }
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
    /// What the lines of a configuration file answer, whose settings are
    /// `settings`: one at its default, which nobody chose, answers nothing.
    fn of(settings: &Settings) -> Answer {
        let said = |request: Request| {
            let chosen = !settings.follows_default(&[request.key()]);
            chosen.then(|| request.is_on(settings))
        };
        Answer {
            versions: said(Request::Versions),
            lookups: said(Request::Lookups),
        }
    }

    /// The answers that the file `file` has, if it can be read.
    fn in_file(file: &Path) -> Answer {
        let settings = settings_in(file);
        settings.map(|s| Answer::of(&s)).unwrap_or_default()
    }

    /// These answers, and those of `other` to what they leave open.
    fn or(self, other: Answer) -> Answer {
        Answer {
            versions: self.versions.or(other.versions),
            lookups: self.lookups.or(other.lookups),
        }
    }

    /// The answers to the settings among `keys`.
    fn only(self, keys: &[SettingKey]) -> Answer {
        let named = |request: Request| keys.contains(&request.key());
        Answer {
            versions: self.versions.filter(|_| named(Request::Versions)),
            lookups: self.lookups.filter(|_| named(Request::Lookups)),
        }
    }

    /// Make these the player's settings.
    pub fn apply(self, settings: &mut Settings) {
        for request in Request::ALL {
            if let Some(on) = request.said_in(self) {
                request.choose(on, settings);
            }
        }
    }
}

/// The settings of the configuration file `file`.
fn settings_in(file: &Path) -> Result<Settings, String> {
    let bytes = hostfs::read(file).map_err(|e| format!("cannot read {}: {}", file.display(), e))?;
    let text = crate::dosstr::decode_cp437(&bytes);
    // Nobody looks at its drives here.
    let _off = hostfs::keep_off_shares(&[]);
    let dir = file.parent().unwrap_or(Path::new(""));
    let config = config::parse(&text, dir, None).as_main("");
    Ok(Settings::from_config(&config))
}

/// Write `answer` into the configuration file `file`.
fn write_into(file: &Path, answer: Answer) -> Result<(), String> {
    let before = settings_in(file)?;
    let mut now = before.clone();
    answer.apply(&mut now);
    let home = crate::hostdirs::home_dir();
    let saving = config::Saving::Changes;
    config::save(file, &before, &now, &[], home.as_deref(), saving)
}

/// The player's word in this run. The settings that its functions take are
/// those below any game's profile.
#[derive(Debug, Default)]
pub struct Consent {
    /// The player's own configuration file, there or not.
    own: Option<PathBuf>,
    /// The run has its settings from that file.
    uses_own: bool,
    /// `asked_file`.
    asked: Option<PathBuf>,
    watched: bool,
    word: Answer,
    /// What of the player's word was set in the settings window, and isn't
    /// saved yet.
    unsaved: Answer,
    /// The player wants to be asked another time: nothing goes out in this
    /// run.
    later: bool,
    /// The window shows the question.
    pub asking: bool,
    /// The window's answer, for the front end: None in it means later.
    pub said: Option<Option<Answer>>,
}

impl Consent {
    /// For a run with `settings`, which the player's own file `own` has if
    /// `uses_own`, and else another file or none. What the player said no
    /// to is switched off in them. What they agreed to is switched on where
    /// nobody set it: a distribution's build has both off by default.
    pub fn new(
        settings: &mut Settings,
        own: Option<PathBuf>,
        uses_own: bool,
        asked: Option<PathBuf>,
        watched: bool,
    ) -> Self {
        let read = |file: &Option<PathBuf>| file.as_deref().map(Answer::in_file);
        let in_use = uses_own.then(|| Answer::of(settings));
        // What the file of a copy that came with a game doesn't set is off,
        // whatever the player said elsewhere.
        let word = match shipped(settings) {
            true => in_use.unwrap_or_default(),
            false => {
                let own = in_use.or_else(|| read(&own)).unwrap_or_default();
                own.or(read(&asked).unwrap_or_default())
            }
        };
        for request in Request::ALL {
            let on = request.is_on(settings);
            match request.said_in(word) {
                Some(false) if on => request.choose(false, settings),
                Some(true) if !on && settings.follows_default(&[request.key()]) => {
                    request.choose(true, settings);
                }
                _ => {}
            }
        }
        Consent {
            own,
            uses_own,
            asked,
            watched,
            word,
            ..Consent::default()
        }
    }

    /// The almanac is a stand-in that a test runs: no player has to agree.
    pub fn allow_lookups(&mut self) {
        self.word.lookups = Some(true);
    }

    /// Whether the player agreed to `request`.
    pub fn given(&self, settings: &Settings, request: Request) -> bool {
        request.is_on(settings) && request.said_in(self.word) == Some(true)
    }

    /// Whether the player is to be asked before `request` goes out.
    pub fn open(&self, settings: &Settings, request: Request) -> bool {
        !self.later
            && may_ask(settings, self.watched)
            && request.is_on(settings)
            && request.said_in(self.word).is_none()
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

    /// Whether the player wants to be asked another time.
    pub fn is_later(&self) -> bool {
        self.later
    }

    /// The player's `answer`, for this run and the later ones: in their own
    /// configuration file, or in `asked`.
    pub fn keep(&mut self, answer: Answer) -> Result<(), String> {
        self.word = answer.or(self.word);
        let Some(own) = self.own.as_deref().filter(|own| hostfs::is_file(own)) else {
            return self.keep_apart(answer);
        };
        // The error is told in either case: a line that the file has goes
        // before the one in `asked`.
        write_into(own, answer).or_else(|e| self.keep_apart(answer).and(Err(e)))
    }

    /// Write `answer` into `asked`, with the answers that it has.
    fn keep_apart(&self, answer: Answer) -> Result<(), String> {
        let Some(file) = &self.asked else {
            return Err("there is no folder to keep the answer in".to_string());
        };
        let all = answer.or(Answer::in_file(file));
        let mut text =
            String::from("# What you let Rust-DOS ask for on the internet.\n[emulator]\n");
        for request in Request::ALL {
            let value = match (request, request.said_in(all)) {
                (_, None) => continue,
                (Request::Versions, Some(true)) => Versions::On.name(),
                (Request::Versions, Some(false)) => Versions::Off.name(),
                (Request::Lookups, Some(true)) => Almanac::Ask.name(),
                (Request::Lookups, Some(false)) => Almanac::Off.name(),
            };
            let (_, key) = request.key();
            text.push_str(&format!("{key}={value}\n"));
        }
        if let Some(dir) = file.parent() {
            hostfs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        config::replace_file(file, text.as_bytes())
    }

    /// The player set the settings `keys` in the settings window, which has
    /// `settings` now: their word on these two, from here on.
    pub fn picked(&mut self, keys: &[SettingKey], settings: &Settings) {
        let picked = Answer::of(settings).only(keys);
        self.word = picked.or(self.word);
        self.unsaved = picked.or(self.unsaved);
    }

    /// The settings window's settings were saved to the file that the run
    /// uses. Of another file than the player's own that is no answer.
    pub fn saved(&mut self) -> Result<(), String> {
        let picked = std::mem::take(&mut self.unsaved);
        if self.uses_own || picked == Answer::default() {
            return Ok(());
        }
        self.keep(picked)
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
        Consent::new(settings, None, true, None, true)
    }

    fn folder(name: &str) -> PathBuf {
        let dir = crate::test_dir::path("consent").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A start with the settings `text`, from the player's own file in `dir`
    /// or from another one, and `asked` in the same folder.
    fn start(dir: &Path, text: &str, uses_own: bool) -> (Settings, Consent) {
        let mut settings = read(text);
        let (own, asked) = (dir.join("rust-dos.conf"), dir.join(FILE));
        let consent = Consent::new(&mut settings, Some(own), uses_own, Some(asked), true);
        (settings, consent)
    }

    fn answer(versions: Option<bool>, lookups: Option<bool>) -> Answer {
        Answer { versions, lookups }
    }

    fn possible(consent: &Consent, settings: &Settings, request: Request) -> bool {
        consent.given(settings, request) || consent.open(settings, request)
    }

    /// What the player's own file leaves open, and what it lets out.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn a_written_setting_is_an_answer() {
        for (text, open, given) in [
            ("", [true, true], [false, false]),
            ("version_check=true\n", [false, true], [true, false]),
            ("version_check=false\n", [false, true], [false, false]),
            ("almanac_auto_lookup=ask\n", [true, false], [false, true]),
            ("almanac_auto_lookup=apply\n", [true, false], [false, true]),
            ("almanac_auto_lookup=off\n", [true, false], [false, false]),
            (
                "version_check=default\nalmanac_auto_lookup=default\n",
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
    /// file doesn't switch on, with either `never` alone too, and whatever
    /// the player agreed to elsewhere.
    #[test]
    fn a_shipped_copy_never_asks() {
        let dir = folder("shipped");
        let agreed = "[emulator]\nversion_check=true\nalmanac_auto_lookup=ask\n";
        std::fs::write(dir.join(FILE), agreed).unwrap();
        for text in [
            "version_check=never\nalmanac_auto_lookup=never\n",
            "version_check=never\n",
            "almanac_auto_lookup=never\n",
        ] {
            assert!(shipped(&read(text)) && !may_ask(&read(text), true));
            for uses_own in [true, false] {
                let (settings, consent) = start(&dir, text, uses_own);
                for request in [Check, Lookups] {
                    let sends = possible(&consent, &settings, request);
                    assert!(!sends, "{text}: {request:?}");
                }
            }
        }
        assert!(!shipped(&read(
            "version_check=false\nalmanac_auto_lookup=off\n"
        )));
    }

    /// Only the lines that matter show, and one left out has no answer.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn a_line_left_out_stays_open() {
        let dir = folder("left-out");
        let (mut settings, mut consent) = start(&dir, "", true);
        let wanted = |versions, lookups| Question { versions, lookups };
        // A game whose configuration is validated.
        let asked = consent.question(&settings, wanted(true, false));
        assert_eq!(asked, wanted(true, false));
        let said = answer(Some(false), None);
        said.apply(&mut settings);
        consent.keep(said).unwrap();
        assert!(!possible(&consent, &settings, Check));
        // The next game without one.
        assert_eq!(
            consent.question(&settings, wanted(true, true)),
            wanted(false, true)
        );
        assert!(consent.question(&settings, wanted(true, false)).is_empty());
        // Another time: not in this run, and nothing goes out.
        consent.ask_later();
        assert!(!possible(&consent, &settings, Lookups));
        let (settings, consent) = start(&dir, "", true);
        assert!(consent.open(&settings, Lookups) && !possible(&consent, &settings, Check));
    }

    #[test]
    #[cfg(not(feature = "distro"))]
    fn nobody_is_asked_where_nobody_watches() {
        let mut settings = read("");
        let consent = Consent::new(&mut settings, None, true, None, false);
        assert!(!possible(&consent, &settings, Check) && !possible(&consent, &settings, Lookups));
        let mut settings = read("version_check=true\n");
        let consent = Consent::new(&mut settings, None, true, None, false);
        assert!(consent.given(&settings, Check));
    }

    /// A file that came with a game can switch both off, not on, and what
    /// it switches off is no answer for the runs without it. The player is
    /// asked once, whichever file the runs use.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn another_files_lines_are_no_answer() {
        let dir = folder("another");
        let theirs = "version_check=true\nalmanac_auto_lookup=apply\n";
        let (settings, mut consent) = start(&dir, theirs, false);
        assert!(consent.open(&settings, Check) && consent.open(&settings, Lookups));
        consent.keep(answer(Some(true), None)).unwrap();
        for (text, uses_own) in [(theirs, false), ("", true)] {
            let (settings, consent) = start(&dir, text, uses_own);
            assert!(consent.given(&settings, Check) && consent.open(&settings, Lookups));
        }
        let (settings, mut consent) = start(&dir, "version_check=false\n", false);
        assert!(!possible(&consent, &settings, Check));
        consent.keep(answer(None, Some(true))).unwrap();
        let (settings, consent) = start(&dir, theirs, false);
        assert!(consent.given(&settings, Check) && consent.given(&settings, Lookups));
        assert_eq!(settings.almanac, Almanac::Apply);
    }

    /// The player's own file gets the answer, also in a run with another
    /// one, and its lines go before `asked`.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn the_players_own_file_gets_the_answer() {
        let dir = folder("own");
        let file = dir.join("rust-dos.conf");
        std::fs::write(&file, "# Mine\n[emulator]\ncycles=8000\n").unwrap();
        let (_, mut consent) = start(&dir, "", false);
        consent.keep(answer(Some(false), Some(true))).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let kept = [
            "# Mine",
            "cycles=8000",
            "version_check=false",
            "almanac_auto_lookup=ask",
        ];
        for line in kept {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        assert!(!dir.join(FILE).exists());
        let other = "[emulator]\nversion_check=true\nalmanac_auto_lookup=off\n";
        std::fs::write(dir.join(FILE), other).unwrap();
        let (settings, consent) = start(&dir, "", false);
        assert!(!possible(&consent, &settings, Check) && consent.given(&settings, Lookups));
    }

    /// The player's own file can have the setting under a development
    /// build's name too, which doesn't count beside the current one, in a
    /// run with another file either.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn a_development_builds_name_is_an_answer_too() {
        let dir = folder("names");
        for (lines, given) in [
            ("almanac_auto_lookup=off\nalmanac=ask\n", false),
            ("almanac_auto_lookup=ask\nalmanac=off\n", true),
            ("almanac=ask\n", true),
            ("almanac=off\n", false),
        ] {
            let text = format!("[emulator]\n{lines}");
            std::fs::write(dir.join("rust-dos.conf"), text).unwrap();
            let (settings, consent) = start(&dir, "", false);
            assert_eq!(consent.given(&settings, Lookups), given, "{lines}");
            assert!(!consent.open(&settings, Lookups), "{lines}");
        }
    }

    /// The player's yes holds in a run whose file leaves the setting at its
    /// default, also where a distribution's build has it off, and not in
    /// one whose file switches it off.
    #[test]
    fn a_yes_holds_where_the_file_says_nothing() {
        let dir = folder("yes");
        let agreed = "[emulator]\nversion_check=true\nalmanac_auto_lookup=ask\n";
        std::fs::write(dir.join(FILE), agreed).unwrap();
        for uses_own in [true, false] {
            let (settings, consent) = start(&dir, "", uses_own);
            assert!(consent.given(&settings, Check) && consent.given(&settings, Lookups));
            let off = "version_check=false\nalmanac_auto_lookup=off\n";
            let (settings, consent) = start(&dir, off, uses_own);
            assert!(!possible(&consent, &settings, Check));
            assert!(!possible(&consent, &settings, Lookups));
        }
    }

    /// The libretro core's folders can be the frontend's, on Android, which
    /// `std::fs` can't open: an answer is kept there too, in either file.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn an_answer_is_kept_in_the_frontends_folders() {
        let there = crate::hostfs::tests::mapped("consent");
        let dir = Path::new("mem://rust-dos");
        let (settings, mut consent) = start(dir, "", true);
        assert!(consent.open(&settings, Lookups));
        consent.keep(answer(None, Some(true))).unwrap();
        assert!(there.join("rust-dos").join(FILE).is_file());
        let (settings, consent) = start(dir, "", true);
        assert!(consent.given(&settings, Lookups));
        let file = dir.join("rust-dos.conf");
        hostfs::write(&file, "[emulator]\ncycles=8000\n").unwrap();
        let (_, mut consent) = start(dir, "", false);
        consent.keep(answer(None, Some(false))).unwrap();
        let text = hostfs::read_to_string(&file).unwrap();
        assert!(text.contains("almanac_auto_lookup=off"), "{text}");
        hostfs::set_backend(None);
    }

    /// What the player sets in the settings window is their word at once,
    /// and later too once they save it, to whichever file.
    #[test]
    #[cfg(not(feature = "distro"))]
    fn the_settings_window_answers_too() {
        let dir = folder("window");
        let (mut settings, mut consent) = start(&dir, "almanac_auto_lookup=off\n", false);
        assert!(!possible(&consent, &settings, Lookups));
        settings.almanac = Almanac::Ask;
        settings.choose(&[Lookups.key()]);
        consent.picked(&[Lookups.key()], &settings);
        assert!(consent.given(&settings, Lookups));
        let (settings, other) = start(&dir, "", false);
        assert!(other.open(&settings, Lookups));
        consent.saved().unwrap();
        let (settings, other) = start(&dir, "", false);
        assert!(other.given(&settings, Lookups) && other.open(&settings, Check));
    }
}
