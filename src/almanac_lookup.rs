//! Looking a game up in the almanac as it starts, as the program
//! (main_almanac.rs) and the libretro core do it: whether a start asks at
//! all, the request on a thread of its own, and what the answer changes.
//! Each of them says when a game waits, and asks the player.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use chrono::NaiveDate;

use crate::almanac::{self, Candidate, FileInfo, OwnPad};
use crate::almanac_note::{self, Change, Entry, Inputs, Note, Setting};
use crate::config::{self, Settings};
use crate::config_ui::AlmanacQuestion;
use crate::padmap;
use crate::touch::Touch;

/// How long a start waits for the almanac.
pub const WAIT: Duration = Duration::from_secs(3);

/// The program's file, by its MD5, and what the almanac has for it.
pub type Answer = Result<(String, Vec<Candidate>), Trouble>;

/// Why there is no answer.
#[derive(Clone, Debug)]
pub struct Trouble {
    pub why: String,
    /// It was the almanac, which isn't asked again in this run, and not the
    /// program's file.
    pub almanac: bool,
}

impl Trouble {
    pub fn almanac(why: String) -> Self {
        Trouble { why, almanac: true }
    }

    pub fn too_slow() -> Self {
        Trouble::almanac(format!("{} took too long", almanac::SITE))
    }
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Whether the profile `text` in the folder `dir`, which plays with the
/// settings `own`, is to be looked up: not with the settings it was given
/// before, by the almanac, a package or somebody who validated them
/// (`known_good`). What waited for one of the device's `inputs` is asked
/// about with the almanac's settings too.
pub fn profile_waits(
    text: &str,
    dir: &Path,
    own: &Settings,
    known_good: bool,
    inputs: Inputs,
) -> bool {
    // Its installer isn't the game, and what the almanac says of that one
    // would keep the game from being looked up.
    if crate::make_config::installer_only(text).is_some() {
        return false;
    }
    let note = Note::of_profile(text);
    let held = note.holds(own) && !note.waits_for(inputs);
    own.almanac == Setting::Ask
        && note.may_ask(today(), known_good, inputs)
        && !held
        && note.package.as_deref() != Some(&almanac_note::hash(text, dir))
}

/// Find `file`, and what the almanac has for it unless that is among the
/// `known` answers, on a thread of its own.
pub fn ask(
    known: HashMap<String, Vec<Candidate>>,
    file: impl FnOnce() -> Result<FileInfo, String> + Send + 'static,
) -> Option<Receiver<Answer>> {
    let (done, answer) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("almanac".to_string())
        .spawn(move || {
            let unread = |why| Trouble {
                why,
                almanac: false,
            };
            let found = file().map_err(unread).and_then(|file| {
                let md5 = file.md5.clone().unwrap_or_default();
                let candidates = match known.get(&md5) {
                    Some(candidates) => candidates.clone(),
                    None => look_up(file).map_err(Trouble::almanac)?,
                };
                Ok((md5, candidates))
            });
            let _ = done.send(found);
        });
    spawned.ok().map(|_| answer)
}

/// What the almanac has for `file`. A game whose settings it couldn't give
/// isn't one that it doesn't know, which would be kept for days.
fn look_up(file: FileInfo) -> Result<Vec<Candidate>, String> {
    let candidates = almanac::candidates(&[file], "", false)?;
    let missing = |c: &Candidate| c.hash_match && c.recommendation.is_none();
    if almanac::best(&candidates).is_none() && candidates.iter().any(missing) {
        return Err(format!("{} didn't give the game's settings", almanac::SITE));
    }
    Ok(candidates)
}

/// What the player can take.
#[derive(Clone, Debug)]
pub struct Offer {
    pub entry: Entry,
    pub set: BTreeMap<String, String>,
    pub with: Settings,
    /// The almanac's gamepad mapping, if the player hasn't taken it before.
    pub pad: Option<Vec<(String, String)>>,
    /// The almanac's settings for a touchscreen, if the device has one and
    /// the player hasn't taken them before.
    pub touch: Option<Touch>,
    /// It has some, and the device has no touchscreen.
    pub touch_later: bool,
}

impl Offer {
    /// `Doom's settings from the almanac (...)`, for the log and the player.
    pub fn about(&self) -> String {
        let mapping_alone = self.set.is_empty() && self.entry.source == almanac::UNREPORTED;
        let what = match (mapping_alone, &self.pad, self.touch) {
            (false, ..) => "settings",
            (true, None, Some(_)) => "touch settings",
            (true, ..) => "gamepad mapping",
        };
        format!(
            "{}'s {} from the almanac ({})",
            self.entry.game, what, self.entry.source
        )
    }

    /// Note in `note` that a game with the settings `own` plays with this.
    pub fn accept(self, note: &mut Note, own: &Settings) {
        note.accept(self.entry, self.set, own);
        if let Some(pad) = self.pad {
            note.pad = pad;
        }
        if let Some(touch) = self.touch {
            note.touch = touch;
        }
        note.touch_later = self.touch_later;
    }
}

/// What the almanac's answer means for a game.
#[derive(Clone, Debug)]
pub struct Found {
    pub offer: Offer,
    pub changes: Vec<Change>,
    /// The almanac has settings, and not a mapping alone.
    has_settings: bool,
    /// Why its mapping isn't used, for the log.
    pub trouble: Option<String>,
}

impl Found {
    /// For a game with the settings `own`, from its `profile` (the text and
    /// its folder) or as a program of its own, which has the almanac's
    /// mapping and touch settings in `note` already, on a device with a
    /// `touchscreen` or without. None if the almanac doesn't know it.
    pub fn of(
        candidates: &[Candidate],
        own: &Settings,
        profile: Option<(&str, &Path)>,
        note: &Note,
        touchscreen: bool,
    ) -> Option<Found> {
        let best = almanac::best(candidates)?;
        let found = best.recommendation.as_ref()?;
        let home = crate::hostdirs::home_dir();
        let usable = match profile {
            Some((text, _)) => found.usable_over(text),
            None => found.usable(),
        };
        let with = almanac::layer(own, &usable, home.as_deref());
        // The machine it runs on, which the question shows too. A game's
        // profile doesn't get that: it says so itself at each start
        // (`games::prepare`).
        let mut named = almanac::keys_of(&usable);
        if let Some((text, _)) = profile {
            named.extend(config::set_keys(text));
        }
        let machine = match found.reported() {
            true => almanac::machine_of(&with, &named, home.as_deref()),
            // Nobody has played it on the default machine yet.
            false => with.clone(),
        };
        let changes = almanac_note::changes(own, &machine);
        let with = match profile {
            None => machine,
            Some(_) => with,
        };
        let (mapping, trouble) = match found.mapping() {
            Ok(mapping) => (mapping, None),
            Err(problem) => (Vec::new(), Some(format!("{}: {}", best.name, problem))),
        };
        let has_own = profile.is_some_and(|(text, dir)| OwnPad::of_profile(text, dir).is_some());
        let new = !mapping.is_empty() && !has_own && mapping != note.pad;
        let own_touch = match profile {
            Some((text, _)) => almanac::own_touch(text),
            None => Touch::default(),
        };
        let touch = found.touch.offered_over(own_touch);
        let new_touch = !touch.is_empty() && touch != note.touch;
        let offer = Offer {
            pad: new.then_some(mapping),
            touch: (new_touch && touchscreen).then_some(touch),
            touch_later: new_touch && !touchscreen,
            entry: Entry {
                slug: best.slug.clone(),
                version: best.version.as_ref().map(|(id, _)| *id),
                game: best.name.clone(),
                source: found.describe(),
                date: Some(today()),
            },
            set: almanac_note::set_by(&usable, &with),
            with,
        };
        Some(Found {
            offer,
            changes,
            has_settings: best.has_settings(),
            trouble,
        })
    }

    /// Whether there is something to ask the player about, with a gamepad
    /// there if `pad`. Touch settings are offered on a touchscreen alone.
    pub fn is_new(&self, pad: bool) -> bool {
        let input = pad && self.offer.pad.is_some() || self.offer.touch.is_some();
        !self.changes.is_empty() || input
    }

    /// Nothing is (`is_new`): note in `note` that the game has it all.
    pub fn settle(self, note: &mut Note, own: &Settings) {
        let later = self.offer.pad.is_some();
        let touch_later = self.offer.touch_later;
        match self.has_settings {
            true => note.accept(self.offer.entry, self.offer.set, own),
            // It has a mapping alone. Its settings are asked for again, as
            // for a program that the almanac doesn't know.
            false => note.unknown(today()),
        }
        note.pad_later = later;
        note.touch_later = touch_later;
    }

    /// What to ask, `profile`: about a game with one.
    pub fn question(&self, profile: bool) -> AlmanacQuestion {
        AlmanacQuestion {
            game: self.offer.entry.game.clone(),
            source: self.offer.entry.source.clone(),
            changes: self.changes.clone(),
            pad: self.offer.pad.as_deref().map(padmap::summary),
            touch: self.offer.touch.map(Touch::summary),
            profile,
        }
    }
}

/// The profile `text` with what `with` changes over `own`, and `note`. What
/// the player's own configuration had isn't kept there.
pub fn noted_profile(text: &str, own: &Settings, with: &Settings, note: &Note) -> String {
    let home = crate::hostdirs::home_dir();
    let text = config::update_profile(text, own, with, &[], home.as_deref());
    let note = Note {
        own: BTreeMap::new(),
        ..note.clone()
    };
    note.into_profile(&text)
}

/// The profile `text`, in the folder `dir`, with the program that its game
/// ran. None if it names one, only runs its installer, or was given its
/// settings.
pub fn with_program(text: &str, dir: &Path, program: &str) -> Option<String> {
    let mut note = Note::of_profile(text);
    let _off = crate::hostfs::keep_off_shares(&[dir]);
    let named = config::parse(text, dir, None).launch.is_some()
        || crate::make_config::installer_only(text).is_some();
    if named || note.never || note.entry.is_some() || note.program.as_deref() == Some(program) {
        return None;
    }
    note.program = Some(program.to_string());
    Some(note.into_profile(text))
}
