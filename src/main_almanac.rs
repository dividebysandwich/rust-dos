//! The almanac as a game starts (`almanac_auto_lookup`, almanac_note.rs): a
//! program from the prompt waits (almanac.rs's `ask_first`), and so does a
//! game launched from its profile, while its file is looked up on a thread
//! of its own. If the almanac has settings that differ from the ones in
//! use, the window asks whether to play with them.
//!
//! A game's profile gets the settings it is to play with. A program from the
//! prompt plays with them for its run, and the settings before it come back
//! once it has ended. What was answered is kept (`Note`), so that the next
//! start sends no request.
//!
//! The almanac's gamepad mapping goes the same way, but is a reason to ask
//! by itself only while there is a gamepad. One that the profile has of its
//! own (`[gamepad]`) is never asked about.
//!
//! Without an answer the game starts as it would without the almanac, and
//! the log alone says so.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crate::config::Settings;
use crate::config_file::config_warning;
use crate::config_ui::{AlmanacAnswer, AlmanacQuestion, Host};
use crate::main_host::MainHost;
use rust_dos::almanac::{self, Candidate};
use rust_dos::almanac_lookup::{self as lookup, Answer, Found, Offer, Trouble};
use rust_dos::almanac_note::{self, Answers, Inputs, Note, Setting};
use rust_dos::padmap::{self, PadMapping};

/// After how long a start says that it waits for the almanac.
const SAYS_SO: Duration = Duration::from_secs(1);

/// A game to start from its profile once the almanac has answered.
pub(crate) struct Launch {
    pub(crate) id: String,
    pub(crate) text: String,
    pub(crate) dir: PathBuf,
}

/// What waits for the answer.
enum Waiting {
    /// The program the prompt waits with, by its DOS path.
    Program(String),
    Game(Launch),
}

struct Asking {
    waiting: Waiting,
    /// The player's settings, without the almanac's.
    own: Settings,
    note: Note,
    md5: String,
    answer: Option<Receiver<Answer>>,
    since: Instant,
    said: bool,
    /// The settings that the window asks about.
    offer: Option<Offer>,
}

pub(crate) struct AutoApply {
    asking: Option<Asking>,
    /// The answers so far, by the file's MD5, for programs started again.
    known: HashMap<String, Vec<Candidate>>,
    /// The files (a game's profile by its id) that aren't looked up again
    /// in this run: the player didn't want the settings, or didn't wait.
    declined: HashSet<String>,
    /// The almanac couldn't be reached: nothing more is asked in this run.
    failed: bool,
    kept: Answers,
    /// `Cpu::programs_loaded` as the program that plays with the almanac's
    /// settings was about to start. The settings before it are in
    /// `Saved::almanac`.
    applied: Option<u64>,
    /// The gamepad mapping that program plays with.
    pad: Option<PadMapping>,
    /// The game that plays, and the program it ran last.
    playing: Option<(String, Option<String>)>,
    /// What the window is to ask, and whether it does.
    question: Option<AlmanacQuestion>,
    shown: bool,
    /// Something waits to be looked up that the player hasn't agreed to
    /// yet (consent.rs).
    waits_for_consent: bool,
}

/// Whether this run asks the almanac: not one that a script drives or
/// nobody watches, where the question would stop the machine for good, but
/// for a test with an almanac of its own. Until a player who wants to be
/// asked another time has agreed, no request goes out
/// (`MainHost::may_look_up`), and programs play with what the almanac gave
/// them before.
fn asks_here(host: &MainHost) -> bool {
    host.deterministic.is_none()
        && (own_almanac() || watched(host.args))
        && (host.may_look_up() || host.consent.is_later())
}

/// Whether the environment names an almanac of a test's own.
pub(crate) fn own_almanac() -> bool {
    std::env::var(almanac::API_VARIABLE).is_ok_and(|v| !v.is_empty())
}

/// Whether somebody watches the run, who could answer a question.
pub(crate) fn watched(args: &crate::args::Args) -> bool {
    let driver = crate::crash_dialog::asked_driver();
    let server = args.debug_server.is_some();
    let watched = crate::crash_dialog::wanted(args.hidden, &driver, server);
    let scripted = args.input_script.is_some() || args.record_input.is_some();
    watched && !scripted && !args.deterministic
}

/// What looking a game up takes: the settings it starts with, what its
/// profile keeps of the almanac, its drives and its program on them.
pub(crate) struct LookUp {
    pub(crate) own: Settings,
    pub(crate) note: Note,
    pub(crate) drives: Vec<rust_dos::mount::MountSpec>,
    /// `games::Prepared::near`.
    pub(crate) near: Option<Vec<std::path::PathBuf>>,
    pub(crate) program: String,
}

/// What a game can be played with here. Direct touch is the libretro core's
/// alone: what the almanac has for it waits for a start there.
fn inputs(host: &MainHost) -> Inputs {
    Inputs {
        gamepad: host.pad_connected,
        touchscreen: None,
    }
}

/// Whether the start of `launch` is to ask the almanac: with
/// `almanac_auto_lookup=ask`, unless `lookup::profile_waits` says that it
/// needs none.
pub(crate) fn looks_up(host: &MainHost, launch: &Launch) -> Option<LookUp> {
    if host.settings.almanac != Setting::Ask || !asks_here(host) || !host.may_look_up() {
        return None;
    }
    let note = Note::of_profile(&launch.text);
    let (inputs, known_good) = (inputs(host), host.has_known_good(launch));
    // Without the settings, most starts end here.
    if !note.may_ask(lookup::today(), known_good, inputs) {
        return None;
    }
    let (own, drives, near, program) = host.prepared(launch)?;
    if !lookup::profile_waits(&launch.text, &launch.dir, &own, known_good, inputs) {
        return None;
    }
    // A game that came with a configuration to be left alone isn't what
    // the player is first asked at.
    if host.lookup_open() && rust_dos::consent::shipped(&own) {
        return None;
    }
    let program = program.or_else(|| note.program.clone())?;
    Some(LookUp {
        own,
        note,
        drives,
        near,
        program,
    })
}

impl AutoApply {
    pub(crate) fn new() -> Self {
        Self {
            asking: None,
            known: HashMap::new(),
            declined: HashSet::new(),
            failed: false,
            kept: Answers::open(rust_dos::config::user_dir().as_deref()),
            applied: None,
            pad: None,
            playing: None,
            question: None,
            waits_for_consent: false,
            shown: false,
        }
    }

    /// The almanac's gamepad mapping for the program from the prompt that
    /// plays with its settings.
    pub(crate) fn pad(&self) -> Option<&PadMapping> {
        self.pad.as_ref().filter(|_| self.applied.is_some())
    }

    /// Whether something waits for the player to agree to lookups.
    pub(crate) fn waits_for_consent(&mut self) -> bool {
        std::mem::take(&mut self.waits_for_consent)
    }

    /// The question to show, once.
    pub(crate) fn question(&mut self) -> Option<AlmanacQuestion> {
        let question = self.question.take()?;
        self.shown = true;
        Some(question)
    }

    /// Have the prompt wait with the programs it starts, if they are to be
    /// looked up, and return whether they are. Also before the first frame:
    /// that one can run `[autoexec]` up to the game. Nothing is sent here:
    /// `program_waits` and `game_waits` look for the player's agreement as
    /// they send a request.
    pub(crate) fn arm(&self, host: &mut MainHost) -> bool {
        let programs = host.settings.almanac.is_on()
            && host.game.is_none()
            && self.applied.is_none()
            && asks_here(host);
        host.cpu.almanac.auto = programs
            && host.look_up.is_none()
            && self
                .asking
                .as_ref()
                .is_none_or(|a| matches!(a.waiting, Waiting::Program(_)));
        programs
    }

    /// Every frame: ask about a program or a game that waits, take the
    /// answer, and put the settings back after the program. Returns what to
    /// tell the user over the picture. `asks`: the window shows the
    /// question.
    pub(crate) fn step(
        &mut self,
        host: &mut MainHost,
        window_open: bool,
        asks: bool,
    ) -> Option<String> {
        if host.game.is_some() {
            // A game launched from its profile has the settings now, and
            // puts back the configuration's as it ends.
            self.applied = None;
            host.saved.almanac = None;
        }
        self.name_program(host);
        let programs = self.arm(host);
        // What waits, waits on while the player is asked whether it may be
        // looked up.
        if host.consent.asking {
            return None;
        }

        if let Some(before) = self.applied
            && !window_open
            && rust_dos::games::ended(host.cpu, before)
            && let Some(run) = host.saved.almanac.take()
        {
            let mut base = run.own;
            self.applied = None;
            // Display Properties' pick stays (`hardware::keep_depth_pick`).
            rust_dos::hardware::keep_depth_pick(host.cpu, &mut base, host.settings);
            if let Err(e) = host.apply(&base) {
                config_warning(host.cpu, &e);
            }
            return Some("The program has ended: your settings are back".to_string());
        }

        if let Some(launch) = host.look_up.take()
            && let Some(notice) = self.game_waits(host, launch)
        {
            return Some(notice);
        }
        // The settings window keeps the settings it was opened with, so what
        // waits starts once it has closed: a change there would put the
        // user's back over a program's or a game's, and a save write them
        // into the game's profile.
        if window_open && !asks {
            return None;
        }
        let program = almanac::waiting(host.cpu).map(str::to_string);
        if let Some(program) = &program
            && host.cpu.almanac.answer.is_none()
            && self.asking.is_none()
        {
            if !programs {
                // The setting was turned off since, or a state brought it.
                host.cpu.almanac.answer = Some("not looked up".to_string());
            } else if let Some(notice) = self.program_waits(host, program) {
                return Some(notice);
            }
        }
        self.wait(host, program.as_deref(), asks)
    }

    /// Whether the window asks, or is to ask, about something that waits.
    pub(crate) fn has_question(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.offer.is_some())
    }

    /// The prompt waits with `program`: look it up, or let it start. Returns
    /// what to tell the user.
    fn program_waits(&mut self, host: &mut MainHost, program: &str) -> Option<String> {
        let read = almanac::program(host.cpu, program);
        let Some(file) = read.and_then(|p| p.files.into_iter().next()) else {
            host.cpu.almanac.answer = Some("the program can't be read".to_string());
            return None;
        };
        let md5 = file.md5.clone().unwrap_or_default();
        let note = self.kept.of(&md5);
        let own = host.settings.clone();
        let mut asking = Asking {
            waiting: Waiting::Program(program.to_string()),
            own,
            md5: md5.clone(),
            note,
            answer: None,
            since: Instant::now(),
            said: false,
            offer: None,
        };
        let known = self.known.get(&md5).cloned();
        // What it plays with after an earlier yes.
        let with = asking.note.over(&asking.own);
        let same = almanac_note::changes(&asking.own, &with).is_empty();
        let same = same && asking.note.holds(&asking.own);
        // Only settings that are the player's own come with a mapping for
        // later (`answered`): looking it up leaves none out that they took.
        let later = asking.note.waits_for(inputs(host));
        let kept = asking
            .note
            .entry
            .clone()
            .filter(|_| !later && (same || asking.note.own_holds(&asking.own)));
        if asking.note.quiet(lookup::today()) && !later || self.declined.contains(&md5) {
            host.cpu.almanac.answer = Some("your own settings".to_string());
        } else if same && !later && asking.note.pad.is_empty() {
            // The player has made them their own.
            host.cpu.almanac.answer = Some("your settings are the almanac's".to_string());
        } else if let Some(entry) = kept {
            // The player said yes before.
            let set = asking.note.set.clone();
            let offer = Offer {
                entry,
                set,
                with,
                pad: None,
                touch: None,
                touch_later: asking.note.touch_later,
            };
            return self.play(host, asking, offer);
        } else if host.own_known_good() {
            host.cpu.almanac.answer = Some("your known-good settings".to_string());
        } else if let Some(candidates) = known {
            return self.answered(host, asking, candidates);
        } else if self.failed {
            host.cpu.almanac.answer = Some("the almanac wasn't reached before".to_string());
        } else if host.lookup_open() {
            // It waits on, and is here again after the answer.
            self.waits_for_consent = true;
        } else if !host.may_look_up() {
            host.cpu.almanac.answer = Some("not looked up".to_string());
        } else {
            asking.answer = lookup::ask(HashMap::new(), move || Ok(file));
            self.asking = Some(asking);
        }
        None
    }

    /// The game `launch` is to start from its profile: look it up first, or
    /// start it. Returns what to tell the user.
    fn game_waits(&mut self, host: &mut MainHost, launch: Launch) -> Option<String> {
        let asked =
            looks_up(host, &launch).filter(|_| !self.failed && !self.declined.contains(&launch.id));
        let Some(LookUp {
            own,
            note,
            drives,
            near,
            program,
        }) = asked
        else {
            return Some(host.start_looked_up(&launch));
        };
        if host.lookup_open() {
            *host.look_up = Some(launch);
            self.waits_for_consent = true;
            return None;
        }
        let answer = lookup::ask(self.known.clone(), move || {
            let bytes = almanac::read_from_game(&drives, near.as_deref(), &program)?;
            Ok(almanac::file_info(&program, &bytes))
        });
        host.cpu.almanac.looking_up = true;
        host.cpu.almanac.skipped = false;
        self.asking = Some(Asking {
            md5: launch.id.clone(),
            waiting: Waiting::Game(launch),
            own,
            note,
            answer,
            since: Instant::now(),
            said: false,
            offer: None,
        });
        None
    }

    /// While something waits: take the almanac's answer, or the player's.
    fn wait(&mut self, host: &mut MainHost, program: Option<&str>, asks: bool) -> Option<String> {
        let asking = self.asking.as_mut()?;
        if matches!(asking.waiting, Waiting::Game(_)) && !host.cpu.almanac.looking_up {
            // Another game was started in its place (`start_game`).
            self.asking = None;
            self.question = None;
            return None;
        }
        let gone = match &asking.waiting {
            Waiting::Program(waits) => program != Some(waits.as_str()),
            Waiting::Game(_) => std::mem::take(&mut host.cpu.almanac.skipped),
        };
        if gone {
            // Skipped, or the machine was reset: the answer isn't waited
            // for, and the request isn't sent again in this run.
            let asking = self.asking.take()?;
            self.question = None;
            self.declined.insert(asking.md5.clone());
            return self.start(host, asking);
        }
        if asking.offer.is_some() {
            let answer = match host.almanac_said.take() {
                Some(answer) => answer,
                // The window was closed over the question.
                None if self.shown && !asks => AlmanacAnswer::NotNow,
                None => return None,
            };
            self.shown = false;
            let asking = self.asking.take()?;
            return self.said(host, asking, answer);
        }
        let result = match asking.answer.as_ref().map(|answer| answer.try_recv()) {
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Empty)) if asking.since.elapsed() < lookup::WAIT => {
                if !asking.said && asking.since.elapsed() >= SAYS_SO {
                    asking.said = true;
                    return Some("Looking up settings... Esc skips".to_string());
                }
                return None;
            }
            Some(Err(TryRecvError::Empty)) => Err(Trouble::too_slow()),
            _ => Err(Trouble::almanac("the question stopped".to_string())),
        };
        let asking = self.asking.take()?;
        match result {
            Ok((md5, candidates)) => {
                self.known.insert(md5, candidates.clone());
                self.answered(host, asking, candidates)
            }
            Err(trouble) => {
                self.failed |= trouble.almanac;
                let why = format!("[ALMANAC] {}", trouble.why);
                host.cpu.bus.log_string(&why);
                self.start(host, asking)
            }
        }
    }

    /// The almanac's `candidates` for what waits.
    fn answered(
        &mut self,
        host: &mut MainHost,
        mut asking: Asking,
        candidates: Vec<Candidate>,
    ) -> Option<String> {
        // The window can have changed the settings while the answer came.
        if !host.settings.almanac.is_on() {
            return self.start(host, asking);
        }
        if matches!(asking.waiting, Waiting::Program(_)) {
            asking.own = host.settings.clone();
        }
        let profile = match &asking.waiting {
            Waiting::Program(_) => None,
            Waiting::Game(launch) => Some((launch.text.as_str(), launch.dir.as_path())),
        };
        let is_game = profile.is_some();
        let Some(found) = Found::of(&candidates, &asking.own, profile, &asking.note, None) else {
            asking.note.unknown(lookup::today());
            self.keep(host, &mut asking);
            return self.start(host, asking);
        };
        if let Some(trouble) = &found.trouble {
            host.cpu.bus.log_string(&format!("[ALMANAC] {trouble}"));
        }
        let apply = asking.own.almanac == Setting::Apply;
        if !found.is_new(host.pad_connected || apply) {
            // The game has them already.
            if !is_game && !asking.note.pad.is_empty() {
                let offer = Offer {
                    pad: None,
                    ..found.offer
                };
                return self.play(host, asking, offer);
            }
            found.settle(&mut asking.note, &asking.own);
            self.keep(host, &mut asking);
            return self.start(host, asking);
        }
        if apply {
            return self.play(host, asking, found.offer);
        }
        self.question = Some(found.question(is_game));
        self.shown = false;
        *host.almanac_said = None;
        asking.offer = Some(found.offer);
        self.asking = Some(asking);
        None
    }

    /// The player answered the window.
    fn said(
        &mut self,
        host: &mut MainHost,
        mut asking: Asking,
        answer: AlmanacAnswer,
    ) -> Option<String> {
        match answer {
            AlmanacAnswer::Apply => {
                let offer = asking.offer.take()?;
                return self.play(host, asking, offer);
            }
            AlmanacAnswer::NotNow => {
                self.declined.insert(asking.md5.clone());
            }
            AlmanacAnswer::Never => {
                // For this run too where the note can't be written.
                self.declined.insert(asking.md5.clone());
                asking.note.never = true;
                self.keep(host, &mut asking);
            }
            AlmanacAnswer::Off => {
                if let Err(e) = host.turn_almanac_off() {
                    config_warning(host.cpu, &e);
                }
            }
        }
        self.start(host, asking)
    }

    /// What waits plays with the almanac's settings.
    fn play(&mut self, host: &mut MainHost, mut asking: Asking, offer: Offer) -> Option<String> {
        let about = offer.about();
        let with = offer.with.clone();
        offer.accept(&mut asking.note, &asking.own);
        if let Waiting::Game(launch) = &mut asking.waiting {
            // The settings and the note go into the profile together.
            match host.keep_in_profile(launch, &asking.own, &with, &asking.note) {
                Ok(()) => host
                    .cpu
                    .bus
                    .log_string(&format!("[ALMANAC] games/{}.conf has {}", launch.id, about)),
                Err(e) => {
                    config_warning(host.cpu, &e);
                    // The game plays with them all the same, and the file
                    // can't say that its speed range is the almanac's.
                    if let Some(range) = almanac::taken_range(&launch.text) {
                        host.saved.fetched_range = Some((Some(launch.id.clone()), range));
                    }
                }
            }
            return self.start(host, asking);
        }
        self.keep(host, &mut asking);
        match host.apply(&with) {
            Ok(Some(note)) => host.cpu.bus.log_string(&format!("[ALMANAC] {}", note)),
            Ok(None) => {}
            Err(e) => config_warning(host.cpu, &e),
        }
        self.applied = Some(host.cpu.programs_loaded);
        // The file it was kept in can have been changed since.
        let pad = &asking.note.pad;
        self.pad = padmap::check_shared(pad)
            .ok()
            .and_then(|()| PadMapping::parse(pad).0);
        host.saved.almanac = Some(almanac::Run::new(asking.own, host.settings.clone()));
        host.cpu.almanac.answer = Some(format!("with {}", about));
        Some(format!("With {}", about))
    }

    /// Keep the note of what waits.
    fn keep(&mut self, host: &mut MainHost, asking: &mut Asking) {
        let kept = match &mut asking.waiting {
            Waiting::Program(_) => self.kept.keep(&asking.md5, asking.note.clone()),
            Waiting::Game(launch) => {
                let own = &asking.own;
                host.keep_in_profile(launch, own, own, &asking.note)
            }
        };
        if let Err(e) = kept {
            host.cpu.bus.log_string(&format!("[ALMANAC] {}", e));
        }
    }

    /// What waited starts.
    fn start(&mut self, host: &mut MainHost, asking: Asking) -> Option<String> {
        host.cpu.almanac.looking_up = false;
        match asking.waiting {
            Waiting::Program(_) => {
                if host.cpu.almanac.answer.is_none() && almanac::waiting(host.cpu).is_some() {
                    host.cpu.almanac.answer = Some("your own settings".to_string());
                }
                None
            }
            Waiting::Game(launch) => Some(host.start_looked_up(&launch)),
        }
    }

    /// Follow which program the game that plays runs.
    fn name_program(&mut self, host: &mut MainHost) {
        let now = host.game.as_ref().map(|game| game.id.clone());
        if self.playing.as_ref().map(|(id, _)| id) != now.as_ref() {
            self.game_left(host);
            self.playing = now.map(|id| (id, None));
        }
        if let Some((_, last)) = &mut self.playing
            && !host.cpu.almanac.variant
            && *last != host.cpu.almanac.last_program
        {
            last.clone_from(&host.cpu.almanac.last_program);
        }
    }

    /// The game that played has ended, or rust-dos quits with it: keep which
    /// program it ran, if its profile starts it with commands of its own.
    /// The next start looks that up.
    pub(crate) fn game_left(&mut self, host: &mut MainHost) {
        if let Some((id, Some(program))) = self.playing.take()
            && host.settings.almanac == Setting::Ask
            && asks_here(host)
            && let Err(e) = host.name_program(&id, &program)
        {
            host.cpu.bus.log_string(&format!("[ALMANAC] {}", e));
        }
    }
}
