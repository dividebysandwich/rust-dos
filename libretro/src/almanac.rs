//! Looking a game up in the almanac as its content is loaded
//! (rust_dos::almanac_lookup): the game's profile, or a program given by
//! itself. The machine is set up as it would be without the almanac, and
//! its time stands still while the player is asked whether games may be
//! looked up (rust_dos::consent), the almanac answers, and the player is
//! asked about the settings it has. A yes to those keeps them and sets the
//! machine up again; everything else lets it run.
//!
//! A program's answers are kept by its MD5 in the core's folder in the save
//! directory, and a game's in its profile. A state that is loaded meanwhile
//! brings a game that runs, so the question is dropped, and comes with the
//! next start.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use rust_dos::almanac::{self, Candidate, FileInfo};
use rust_dos::almanac_lookup::{self as lookup, Answer, Found, Offer, Trouble};
use rust_dos::almanac_note::{self, Answers, Inputs, Note, Setting};
use rust_dos::config::{self, Settings};
use rust_dos::config_ui::{AlmanacAnswer, AlmanacQuestion};
use rust_dos::consent::{self, Consent, Question, Request};
use rust_dos::disk::{DRIVE_C, MountOptions};
use rust_dos::mount::MountSpec;
use rust_dos::touch::Touch;
use rust_dos::{games, hostfs};

use crate::content::{self, Base, Dirs, Plan, Profile};
use crate::core::Core;
use crate::ffi::RETRO_DEVICE_NONE;
use crate::options::{self, Values};
use crate::touchscreen;

/// What isn't asked again while the frontend runs.
#[derive(Default)]
struct Session {
    /// The player wants to be asked another time whether games may be
    /// looked up.
    later: bool,
    /// The almanac couldn't be reached.
    failed: bool,
    /// The games whose settings the player didn't want, or didn't wait for.
    declined: HashSet<String>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::default();
}

fn session<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with(|session| f(&mut session.borrow_mut()))
}

/// The game that waits.
struct Game {
    /// Its profile, unless it is a program given by itself.
    profile: Option<Profile>,
    /// Its settings without the almanac's.
    own: Settings,
    note: Note,
    file: FileInfo,
}

impl Game {
    /// The game of the profile `profile`, if it is to be looked up.
    fn of_profile(
        profile: &Profile,
        plan: &Plan,
        base: &Base,
        settings: &Settings,
        dirs: &Dirs,
        inputs: Inputs,
    ) -> Option<Game> {
        let Profile {
            id,
            text,
            dir,
            file,
        } = profile;
        let known_good = rust_dos::known_good::validated(file);
        let home = content::home();
        let mut prepared = games::prepare(id, settings, text, dir, home.as_deref()).ok()?;
        if !lookup::profile_waits(text, dir, &prepared.settings, known_good, inputs) {
            return None;
        }
        let note = Note::of_profile(text);
        let launch = {
            // Reading its drives looks at them.
            let _off = hostfs::keep_off_shares(&[dir]);
            config::parse(text, dir, home.as_deref()).launch
        };
        let program = launch.map(|l| l.game).or_else(|| note.program.clone())?;
        games::set_saves_overlays(&mut prepared, id, &dirs.saves());
        let mut drives = prepared.drives;
        let mut add = |spec: MountSpec| {
            if !drives.iter().any(|d| d.drive == spec.drive) {
                drives.push(spec);
            }
        };
        // Below its own drives are rust-dos.conf's, as `Core::new` mounts
        // them: a C: of the content's goes before the one there.
        let content_c = plan.c_root != dirs.drive_c();
        for spec in base.config().drives {
            if spec.drive != DRIVE_C || !content_c {
                add(spec);
            }
        }
        add(MountSpec {
            drive: DRIVE_C,
            path: plan.c_root.clone(),
            opts: MountOptions::default(),
        });
        // It came with its game, as `Machine::start_game` has it. Its file
        // is read here: a frontend's own files (vfs.rs) may be for this
        // thread alone.
        let near = prepared.near.unwrap_or_default();
        let bytes = almanac::read_from_game(&drives, Some(&near), &program).ok()?;
        Some(Game {
            profile: Some(profile.clone()),
            own: prepared.settings,
            note,
            file: almanac::file_info(&program, &bytes),
        })
    }

    /// What the player's answers are kept under. A profile's id is its
    /// file's name, which those of games in other folders can have too.
    fn key(&self) -> String {
        match &self.profile {
            Some(profile) => profile.file.display().to_string(),
            None => self.file.md5.clone().unwrap_or_default(),
        }
    }

    /// Keep the note, and in a profile the settings `with`.
    fn keep(&self, with: &Settings, dirs: &Dirs) -> Result<(), String> {
        let Some(profile) = &self.profile else {
            return Answers::open(Some(&dirs.data)).keep(&self.key(), self.note.clone());
        };
        let file = &profile.file;
        let text = hostfs::read_to_string(file)
            .map_err(|e| format!("cannot read {}: {}", file.display(), e))?;
        let text = lookup::noted_profile(&text, &self.own, with, &self.note);
        config::replace_file(file, text.as_bytes())
    }
}

/// Where a lookup is.
enum Stage {
    /// The window is to ask whether games may be looked up, or does
    /// (`true`).
    Consent(bool),
    /// The almanac is asked once the machine runs its first frame.
    Asks,
    Waits {
        answer: Option<Receiver<Answer>>,
        since: Instant,
    },
    /// The window is to ask the question about the offer, or does (None).
    Offers(Box<Offer>, Option<AlmanacQuestion>),
}

/// What a frame's step came to.
enum Step {
    Waits,
    /// The machine runs as it is.
    Runs,
    /// The game has other settings: the machine is set up again.
    Restarts,
}

/// A lookup, which the machine waits for.
pub struct Lookup {
    game: Game,
    stage: Stage,
    consent: Consent,
    /// The player pressed something while the almanac was asked.
    skipped: bool,
}

/// How content starts with the almanac.
#[derive(Default)]
pub struct Start {
    /// What the player took from the almanac for a program before.
    pub kept: Option<Note>,
    pub lookup: Option<Lookup>,
    /// Whether games may be looked up, if only after a question.
    pub possible: bool,
}

/// Whether the player set the core option, which goes before what the
/// files say.
fn is_option_set(options: &Values) -> bool {
    options
        .get("almanac")
        .is_some_and(|value| value != "default")
}

/// What the core options say of a finger, on a device with a touchscreen.
fn touch_options(options: &Values) -> Option<Touch> {
    touchscreen::there().then(|| options.touch())
}

impl Start {
    /// For the content of `plan`, which plays with `settings`. Without
    /// `asks`, nothing is looked up.
    pub fn of(
        plan: &Plan,
        content: Option<&Path>,
        (base, own_base): (&Base, bool),
        options: &Values,
        settings: &Settings,
        dirs: &Dirs,
        asks: bool,
    ) -> Start {
        let mut start = Start::default();
        if !cfg!(feature = "almanac") {
            return start;
        }
        let Ok((mut below, _)) = content::settings(base, options, None) else {
            return start;
        };
        // The core option is the player's word too.
        let chosen = is_option_set(options);
        let own = own_base.then(|| base.file.clone());
        let apart = Some(dirs.data.join("asked"));
        let mut consent = Consent::new(&mut below, own, own_base || chosen, apart, true);
        if session(|s| s.later) {
            consent.ask_later();
        }
        let given = consent.given(&below, Request::Lookups);
        if !given && !consent.open(&below, Request::Lookups) {
            return start;
        }
        start.possible = true;
        let inputs = Inputs {
            gamepad: crate::ports()[0] != RETRO_DEVICE_NONE,
            // With Direct touch chosen, what waited for one goes on waiting.
            touchscreen: touch_options(options).is_some_and(|said| said.direct.is_none()),
        };
        let game = match (&plan.profile, &plan.program, content) {
            (Some(profile), ..) => Game::of_profile(profile, plan, base, settings, dirs, inputs),
            (None, Some(_), Some(file)) => {
                let conf = plan.overlay.as_ref().map_or(&base.file, |own| &own.file);
                start.program(file, conf, settings, dirs, inputs)
            }
            _ => None,
        };
        let Some(game) = game else { return start };
        // A game sold with a Rust-DOS of its own is left alone.
        let declined = session(|s| s.failed || s.declined.contains(&game.key()));
        if !asks || declined || consent::shipped(&game.own) {
            return start;
        }
        let stage = match given {
            true => Stage::Asks,
            false => Stage::Consent(false),
        };
        start.lookup = Some(Lookup {
            game,
            stage,
            consent,
            skipped: false,
        });
        start
    }

    /// The program `file`, if it is to be looked up. It may have settings
    /// from the almanac already (`kept`). `conf` is the configuration it
    /// plays with.
    fn program(
        &mut self,
        file: &Path,
        conf: &Path,
        settings: &Settings,
        dirs: &Dirs,
        inputs: Inputs,
    ) -> Option<Game> {
        if !settings.almanac.is_on() || consent::shipped(settings) {
            return None;
        }
        let name = file.file_name()?.to_string_lossy();
        // A batch file isn't the game, as at the prompt
        // (`almanac::ask_first`).
        if name.to_ascii_lowercase().ends_with(".bat") {
            return None;
        }
        let info = almanac::file_info(&name, &hostfs::read(file).ok()?);
        let note = Answers::open(Some(&dirs.data)).of(info.md5.as_deref()?);
        let later = note.waits_for(inputs);
        if note.quiet(lookup::today()) && !later {
            return None;
        }
        if note.entry.is_some() {
            let with = note.over(settings);
            let same = almanac_note::changes(settings, &with).is_empty();
            let taken = same || note.own_holds(settings);
            // It plays with what the player took while the rest is asked
            // for, and without an answer too.
            if taken && !(same && note.pad.is_empty() && note.touch.is_empty()) {
                self.kept = Some(note.clone());
            }
            if taken && !later {
                return None;
            }
        }
        if rust_dos::known_good::validated(conf) {
            return None;
        }
        Some(Game {
            profile: None,
            own: settings.clone(),
            note,
            file: info,
        })
    }
}

/// Ask the almanac about `game`, on a thread.
fn asked(game: &Game) -> Stage {
    stay_loaded();
    let file = game.file.clone();
    Stage::Waits {
        answer: lookup::ask(HashMap::new(), move || Ok(file)),
        since: Instant::now(),
    }
}

/// Keep this library in memory until the frontend ends. A frontend unloads
/// a core with its content, and a thread of the core's that still ran would
/// then run code that is gone. Waiting for it isn't enough: to look up the
/// almanac's address, ureq starts a thread that goes on after its timeout,
/// for as long as the system takes, and that nobody can wait for. What the
/// player said for this run of the frontend (`Session`) stays with it.
fn stay_loaded() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let here = stay_loaded as *const ();
        #[cfg(unix)]
        // SAFETY: dladdr fills in `info` for an address of this library's,
        // and dlopen gets the name it gave.
        unsafe {
            let mut info: libc::Dl_info = std::mem::zeroed();
            if libc::dladdr(here.cast(), &mut info) != 0 && !info.dli_fname.is_null() {
                let flags = libc::RTLD_NOW | libc::RTLD_NOLOAD | libc::RTLD_NODELETE;
                libc::dlopen(info.dli_fname, flags);
            }
        }
        #[cfg(windows)]
        // SAFETY: with FROM_ADDRESS, the name is an address of the module's.
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::*;
            let flags = GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
            let mut module = std::ptr::null_mut();
            GetModuleHandleExW(flags, here.cast(), &mut module);
        }
    });
}

impl Lookup {
    /// Whether the player can skip the wait with any key or button now.
    pub fn is_skippable(&self) -> bool {
        matches!(self.stage, Stage::Asks | Stage::Waits { .. })
    }

    pub fn skip(&mut self) {
        self.skipped = true;
    }

    fn step(&mut self, core: &mut Core) -> Step {
        match &mut self.stage {
            Stage::Consent(shown @ false) => {
                *shown = true;
                core.open_question();
                core.ui.show_consent(Question {
                    versions: false,
                    lookups: true,
                });
                Step::Waits
            }
            Stage::Consent(true) if core.ui.asks_consent() => Step::Waits,
            Stage::Consent(true) => {
                let Some(answer) = core.m.consent_said.take().flatten() else {
                    stay_loaded();
                    session(|s| s.later = true);
                    return Step::Runs;
                };
                self.keep_consent(core, answer);
                if answer.lookups != Some(true) {
                    return Step::Runs;
                }
                self.stage = asked(&self.game);
                core.m.notices.push(WAITS.to_string());
                Step::Waits
            }
            // Not as the content is loaded: run-ahead's second instance is
            // a copy of the core that loads it too, and gets a state before
            // its first frame. That ends the lookup here, so that the copy
            // sends nothing and can be unloaded.
            Stage::Asks => {
                self.stage = asked(&self.game);
                Step::Waits
            }
            Stage::Waits { .. } if self.skipped => {
                self.decline();
                Step::Runs
            }
            Stage::Waits { answer, since } => {
                let result = match answer.as_ref().map(|answer| answer.try_recv()) {
                    Some(Ok(result)) => result,
                    Some(Err(TryRecvError::Empty)) if since.elapsed() < lookup::WAIT => {
                        return Step::Waits;
                    }
                    Some(Err(TryRecvError::Empty)) => Err(Trouble::too_slow()),
                    _ => Err(Trouble::almanac("the question stopped".to_string())),
                };
                match result {
                    Ok((_, candidates)) => self.answered(core, &candidates),
                    Err(trouble) => {
                        session(|s| s.failed |= trouble.almanac);
                        log(core, &trouble.why);
                        Step::Runs
                    }
                }
            }
            Stage::Offers(_, question) => {
                if let Some(question) = question.take() {
                    core.open_question();
                    core.ui.show_almanac_question(question);
                    return Step::Waits;
                }
                if core.ui.asks_almanac_settings() {
                    return Step::Waits;
                }
                // The window can be closed over the question.
                let said = core.m.almanac_said.take();
                self.said(core, said.unwrap_or(AlmanacAnswer::NotNow))
            }
        }
    }

    fn decline(&self) {
        session(|s| s.declined.insert(self.game.key()));
    }

    /// The almanac's `candidates` for the game.
    fn answered(&mut self, core: &mut Core, candidates: &[Candidate]) -> Step {
        let game = &mut self.game;
        let profile = game.profile.as_ref();
        let text = profile.map(|p| (p.text.as_str(), p.dir.as_path()));
        let touchscreen = touch_options(&core.m.options);
        let Some(mut found) = Found::of(candidates, &game.own, text, &game.note, touchscreen) else {
            game.note.unknown(lookup::today());
            return self.keeps(core);
        };
        if let Some(trouble) = &found.trouble {
            log(core, trouble);
        }
        let apply = game.own.almanac == Setting::Apply;
        // Whether there is a gamepad to map: the frontend always has one,
        // unless the player set the port to none. RetroArch says so only
        // after it has loaded the content.
        let pad = core.ports[0] != RETRO_DEVICE_NONE;
        if !found.is_new(pad || apply) {
            // The game has them already.
            let kept = !game.note.pad.is_empty() || !game.note.touch.is_empty();
            if text.is_none() && kept {
                found.offer.pad = None;
                return self.play(core, found.offer);
            }
            found.settle(&mut game.note, &game.own);
            return self.keeps(core);
        }
        if apply {
            return self.play(core, found.offer);
        }
        let question = found.question(text.is_some());
        self.stage = Stage::Offers(Box::new(found.offer), Some(question));
        self.step(core)
    }

    /// The player answered the window.
    fn said(&mut self, core: &mut Core, answer: AlmanacAnswer) -> Step {
        match answer {
            AlmanacAnswer::Apply => {
                if let Stage::Offers(offer, _) = &self.stage {
                    let offer = (**offer).clone();
                    return self.play(core, offer);
                }
            }
            AlmanacAnswer::NotNow => self.decline(),
            AlmanacAnswer::Never => {
                // For this session too where the note can't be written.
                self.decline();
                self.game.note.never = true;
                return self.keeps(core);
            }
            AlmanacAnswer::Off => {
                let off = consent::Answer {
                    versions: None,
                    lookups: Some(false),
                };
                self.keep_consent(core, off);
            }
        }
        Step::Runs
    }

    /// Keep the note, and play as the machine is.
    fn keeps(&self, core: &mut Core) -> Step {
        if let Err(e) = self.game.keep(&self.game.own, &core.m.dirs) {
            log(core, &e);
        }
        Step::Runs
    }

    /// The game plays with the almanac's settings from now on, unless they
    /// can't be kept: the machine reads them from there.
    fn play(&mut self, core: &mut Core, offer: Offer) -> Step {
        if self.game.profile.is_none() {
            // The note holds for the settings below the almanac's, and a
            // core option can have changed them while the game waited.
            // The machine's own can have the almanac's from before in them.
            if let Ok((settings, _)) = core.m.base_settings() {
                self.game.own = settings;
            }
        }
        let about = offer.about();
        let with = offer.with.clone();
        offer.accept(&mut self.game.note, &self.game.own);
        match self.game.keep(&with, &core.m.dirs) {
            Ok(()) => {
                log(core, &format!("{} plays with {about}", self.game.key()));
                Step::Restarts
            }
            Err(e) => {
                self.decline();
                log(core, &e);
                let told = "The almanac's settings can't be kept, so the game plays with yours";
                core.m.notices.push(format!("{told}: {e}"));
                Step::Runs
            }
        }
    }

    /// Keep the player's word on lookups.
    fn keep_consent(&mut self, core: &mut Core, answer: consent::Answer) {
        if let Err(e) = core.m.keep_consent(answer, &mut self.consent) {
            let told = "Your answer can't be kept, and is asked for again next time";
            core.m.notices.push(format!("{told}: {e}"));
        }
        // The core option goes before what was kept.
        let off = answer.lookups == Some(false) && is_option_set(&core.m.options);
        if off && !options::set(crate::callbacks().env, "almanac", "off") {
            let told = "Turn off the core option Almanac lookups too: it goes before your answer";
            core.m.notices.push(told.to_string());
        }
    }
}

/// What the frontend shows while the almanac is asked.
pub const WAITS: &str = "Looking up settings in the Almanac... any button skips";

fn log(core: &mut Core, text: &str) {
    core.m.cpu.bus.log_string(&format!("[ALMANAC] {text}"));
}

impl Core {
    /// Every frame while the game waits for the almanac or the player:
    /// whether the machine has to be set up again for the settings it got.
    pub(crate) fn step_lookup(&mut self) -> bool {
        let Some(mut lookup) = self.lookup.take() else {
            return false;
        };
        match lookup.step(self) {
            Step::Waits => {
                self.lookup = Some(lookup);
                false
            }
            Step::Runs => false,
            Step::Restarts => true,
        }
    }

    /// What waited is over: the machine goes on from a state, run-ahead or
    /// netplay is to go on from this one's, or the player turned lookups
    /// off.
    pub(crate) fn drop_lookup(&mut self) {
        let waited = self.lookup.take().is_some();
        if waited && (self.ui.asks_consent() || self.ui.asks_almanac_settings()) {
            self.ui.close();
        }
    }
}
