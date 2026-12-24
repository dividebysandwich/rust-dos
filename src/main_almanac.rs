//! The almanac as a game starts (`almanac`, almanac_note.rs): a program
//! from the prompt waits (almanac.rs's `ask_first`), and so does a game
//! launched from its profile, while its file is looked up on a thread of
//! its own. If the almanac has settings that differ from the ones in use,
//! the window asks whether to play with them.
//!
//! A game's profile gets the settings it is to play with. A program from the
//! prompt plays with them for its run, and the settings before it come back
//! once it has ended. What was answered is kept (`Note`), so that the next
//! start sends no request.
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
use rust_dos::almanac::{self, Candidate, FileInfo};
use rust_dos::almanac_note::{self, Answers, Entry, Note, Setting};

/// How long a start waits for the almanac, and after how long it says so.
const WAIT: Duration = Duration::from_secs(3);
const SAYS_SO: Duration = Duration::from_secs(1);

/// The program's file and what the almanac has for it.
type Answer = Result<(String, Vec<Candidate>), String>;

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

struct Offer {
    entry: Entry,
    set: std::collections::BTreeMap<String, String>,
    with: Settings,
}

pub(crate) struct AutoApply {
    asking: Option<Asking>,
    /// The answers so far, by the file's MD5, for programs started again.
    known: HashMap<String, Vec<Candidate>>,
    /// The files whose settings the player didn't want in this run.
    declined: HashSet<String>,
    /// The almanac couldn't be reached: nothing more is asked in this run.
    failed: bool,
    kept: Answers,
    /// `Cpu::programs_loaded` as the program that plays with the almanac's
    /// settings was about to start. The settings before it are in
    /// `Saved::almanac`.
    applied: Option<u64>,
    /// The game that plays, and the program it ran last.
    playing: Option<(String, Option<String>)>,
    /// What the window is to ask, and whether it does.
    question: Option<AlmanacQuestion>,
    shown: bool,
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Whether this run asks the almanac: not one that a script drives, but for
/// a test with an almanac of its own.
fn asks_here(host: &MainHost) -> bool {
    let own = std::env::var(almanac::API_VARIABLE).is_ok_and(|v| !v.is_empty());
    host.deterministic.is_none() && (own || !host.args.hidden && host.args.debug_server.is_none())
}

/// What looking a game up takes: the settings it starts with, what its
/// profile keeps of the almanac, its drives and its program on them.
pub(crate) struct LookUp {
    pub(crate) own: Settings,
    pub(crate) note: Note,
    pub(crate) drives: Vec<rust_dos::mount::MountSpec>,
    pub(crate) program: String,
}

/// Whether the start of `launch` is to ask the almanac: with `almanac=ask`,
/// unless its settings are the ones it was given before, by the almanac, a
/// package or as known-good ones.
pub(crate) fn looks_up(host: &MainHost, launch: &Launch) -> Option<LookUp> {
    if host.settings.almanac != Setting::Ask || !asks_here(host) {
        return None;
    }
    let note = Note::of_profile(&launch.text);
    if note.quiet(today()) || host.has_known_good(launch) {
        return None;
    }
    let (own, drives, program) = host.prepared(launch)?;
    let package =
        || note.package.as_deref() == Some(&almanac_note::hash(&launch.text, &launch.dir));
    if own.almanac != Setting::Ask || note.holds(&own) || package() {
        return None;
    }
    let program = program.or_else(|| note.program.clone())?;
    Some(LookUp {
        own,
        note,
        drives,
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
            playing: None,
            question: None,
            shown: false,
        }
    }

    /// The question to show, once.
    pub(crate) fn question(&mut self) -> Option<AlmanacQuestion> {
        let question = self.question.take()?;
        self.shown = true;
        Some(question)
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
        host.cpu.almanac.auto = host.settings.almanac.is_on()
            && host.game.is_none()
            && self.applied.is_none()
            && self
                .asking
                .as_ref()
                .is_none_or(|a| matches!(a.waiting, Waiting::Program(_)))
            && asks_here(host);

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
        // The settings window keeps the settings it was opened with, so the
        // almanac's for a program from the prompt wait until it closes: a
        // change there would put the user's back over them, and a save take
        // them for the user's next.
        let game = |a: &Asking| matches!(a.waiting, Waiting::Game(_));
        if window_open && !asks && !self.asking.as_ref().is_some_and(game) {
            return None;
        }
        let program = almanac::waiting(host.cpu).map(str::to_string);
        if let Some(program) = &program
            && host.cpu.almanac.answer.is_none()
            && self.asking.is_none()
        {
            self.program_waits(host, program);
        }
        self.wait(host, program.as_deref(), asks)
    }

    /// The prompt waits with `program`: look it up, or let it start.
    fn program_waits(&mut self, host: &mut MainHost, program: &str) {
        let read = almanac::program(host.cpu, program);
        let Some(file) = read.and_then(|p| p.files.into_iter().next()) else {
            host.cpu.almanac.answer = Some("the program can't be read".to_string());
            return;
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
        let kept = asking
            .note
            .entry
            .clone()
            .filter(|_| asking.note.own_holds(&asking.own));
        if asking.note.quiet(today()) || self.declined.contains(&md5) {
            host.cpu.almanac.answer = Some("your own settings".to_string());
        } else if let Some(entry) = kept {
            // The player said yes before.
            let with = asking.note.over(&asking.own);
            let set = asking.note.set.clone();
            let offer = Offer { entry, set, with };
            self.play(host, asking, offer);
        } else if let Some(candidates) = known {
            self.answered(host, asking, candidates);
        } else if self.failed {
            host.cpu.almanac.answer = Some("the almanac wasn't reached before".to_string());
        } else {
            asking.answer = ask(move || Ok(file));
            self.asking = Some(asking);
        }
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
            program,
        }) = asked
        else {
            return Some(host.start_looked_up(&launch));
        };
        let answer = ask(move || {
            let bytes = almanac::read_from_drives(&drives, &program)?;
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
        let gone = match &asking.waiting {
            Waiting::Program(waits) => program != Some(waits.as_str()),
            Waiting::Game(_) => std::mem::take(&mut host.cpu.almanac.skipped),
        };
        if gone {
            // Skipped, or the machine was reset: the answer isn't waited
            // for.
            let asking = self.asking.take()?;
            self.question = None;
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
            Some(Err(TryRecvError::Empty)) if asking.since.elapsed() < WAIT => {
                if !asking.said && asking.since.elapsed() >= SAYS_SO {
                    asking.said = true;
                    return Some("Looking up settings... Esc skips".to_string());
                }
                return None;
            }
            Some(Err(TryRecvError::Empty)) => Err(format!("{} took too long", almanac::SITE)),
            _ => Err("the question stopped".to_string()),
        };
        let asking = self.asking.take()?;
        match result {
            Ok((md5, candidates)) => {
                self.known.insert(md5, candidates.clone());
                self.answered(host, asking, candidates)
            }
            Err(e) => {
                self.failed = true;
                host.cpu.bus.log_string(&format!("[ALMANAC] {}", e));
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
        let best = almanac::best(&candidates);
        let Some((best, found)) = best.and_then(|b| Some((b, b.recommendation.as_ref()?))) else {
            asking.note.unknown(today());
            self.keep(host, &mut asking);
            return self.start(host, asking);
        };
        let home = rust_dos::hostdirs::home_dir();
        let with = almanac::layer(&asking.own, &found.usable(), home.as_deref());
        let offer = Offer {
            entry: Entry {
                slug: best.slug.clone(),
                version: best.version.as_ref().map(|(id, _)| *id),
                game: best.name.clone(),
                source: found.describe(),
                date: Some(today()),
            },
            set: almanac_note::set_by(&found.usable(), &with),
            with,
        };
        let changes = almanac_note::changes(&asking.own, &offer.with);
        if changes.is_empty() {
            // The game has them already.
            asking.note.accept(offer.entry, offer.set, &asking.own);
            self.keep(host, &mut asking);
            return self.start(host, asking);
        }
        if asking.own.almanac == Setting::Apply {
            return self.play(host, asking, offer);
        }
        self.question = Some(AlmanacQuestion {
            game: offer.entry.game.clone(),
            source: offer.entry.source.clone(),
            changes,
            profile: matches!(asking.waiting, Waiting::Game(_)),
        });
        self.shown = false;
        *host.almanac_said = None;
        asking.offer = Some(offer);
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
        let about = format!(
            "{}'s settings from the almanac ({})",
            offer.entry.game, offer.entry.source
        );
        asking.note.accept(offer.entry, offer.set, &asking.own);
        if let Waiting::Game(launch) = &mut asking.waiting {
            asking.note.own.clear();
            // The settings and the note go into the profile together.
            match host.keep_in_profile(launch, &asking.own, &offer.with, &asking.note) {
                Ok(()) => host
                    .cpu
                    .bus
                    .log_string(&format!("[ALMANAC] games/{}.conf has {}", launch.id, about)),
                Err(e) => config_warning(host.cpu, &e),
            }
            return self.start(host, asking);
        }
        self.keep(host, &mut asking);
        match host.apply(&offer.with) {
            Ok(Some(note)) => host.cpu.bus.log_string(&format!("[ALMANAC] {}", note)),
            Ok(None) => {}
            Err(e) => config_warning(host.cpu, &e),
        }
        self.applied = Some(host.cpu.programs_loaded);
        host.saved.almanac = Some(almanac::Run::new(asking.own, host.settings.clone()));
        host.cpu.almanac.answer = Some(format!("with {}", about));
        Some(format!("With {}", about))
    }

    /// Keep the note of what waits.
    fn keep(&mut self, host: &mut MainHost, asking: &mut Asking) {
        let kept = match &mut asking.waiting {
            Waiting::Program(_) => self.kept.keep(&asking.md5, asking.note.clone()),
            Waiting::Game(launch) => {
                asking.note.own.clear();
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

    /// Keep which program the game that has ended ran, if its profile
    /// starts it with commands of its own: the next start looks that up.
    fn name_program(&mut self, host: &mut MainHost) {
        let now = host.game.as_ref().map(|game| game.id.clone());
        if self.playing.as_ref().map(|(id, _)| id) != now.as_ref() {
            let before = self.playing.take();
            self.playing = now.map(|id| (id, None));
            if let Some((id, Some(program))) = before
                && host.settings.almanac == Setting::Ask
                && asks_here(host)
                && let Err(e) = host.name_program(&id, &program)
            {
                host.cpu.bus.log_string(&format!("[ALMANAC] {}", e));
            }
        }
        if let Some((_, last)) = &mut self.playing
            && *last != host.cpu.almanac.last_program
        {
            last.clone_from(&host.cpu.almanac.last_program);
        }
    }
}

/// Find `file`, and what the almanac has for it, on a thread of its own.
fn ask(
    file: impl FnOnce() -> Result<FileInfo, String> + Send + 'static,
) -> Option<Receiver<Answer>> {
    let (done, answer) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("almanac".to_string())
        .spawn(move || {
            let found = file().and_then(|file| {
                let md5 = file.md5.clone().unwrap_or_default();
                Ok((md5, almanac::candidates(&[file], "", false)?))
            });
            let _ = done.send(found);
        });
    spawned.ok().map(|_| answer)
}
