//! The Emulator page's almanac (almanac.rs), opened with Enter on *Fetch
//! settings from Almanac* or *Report settings to Almanac*: the games
//! almanac.rust-dos.com has for the program started last (by its file's
//! name and checksums) and by the name typed, each with the settings it
//! recommends. Fetching, Enter puts the settings of the game picked in
//! place; reporting, Enter tells the almanac how the game played with the
//! settings as they are, to the game picked or to a new one by the name
//! typed. A game takes any number of reports; one from a game profile
//! replaces the one the profile sent on that game before (its `uuid=`).
//! Reporting, the game's year, publisher and the player's notes go too,
//! from the profile of the game playing, and are kept in it. So does the
//! gamepad mapping that the player made for the game, whose row says
//! whether it is sent and shows its lines.

use super::dialog::TextField;
use super::draw::{self, Grid};
use crate::speedrange::SpeedRange;
use crate::touch::Touch;
use super::rooms::wrap;
use super::{ConfigUi, Hit, Host, Target, UiKey, fit};
use crate::almanac::{self, About, Candidate, Program, Rating, Reported, Subject};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Whether this rust-dos asks the almanac.
pub(super) const ASKS: bool = cfg!(all(feature = "almanac", not(target_arch = "wasm32")));

/// What a question to the almanac answered.
enum Answer {
    Candidates(Result<Vec<Candidate>, String>),
    /// A report sent: what the almanac made of it, the game's name, and
    /// why the game's profile couldn't keep what the report said of it.
    Reported(Result<Reported, String>, String, Option<String>),
}

/// What the report says of the game, besides its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AboutField {
    Year,
    Publisher,
    Notes,
}

impl AboutField {
    const ALL: [AboutField; 3] = [AboutField::Year, AboutField::Publisher, AboutField::Notes];

    fn label(self) -> &'static str {
        match self {
            AboutField::Year => "Year",
            AboutField::Publisher => "Publisher",
            AboutField::Notes => "Notes",
        }
    }
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Search,
    Rating,
    About(AboutField),
    /// Reporting: whether the profile's gamepad mapping goes too, and,
    /// opened, its lines.
    Pad,
    Mapped(usize),
    /// Reporting: whether the profile's settings for a touchscreen go too.
    Touch,
    /// Reporting: whether the two speeds of `cycles` go too.
    Range,
    Heading(&'static str),
    Game(usize),
    /// Reporting: a new game, by the name typed.
    NewGame,
    Note(String),
}

impl Line {
    fn selectable(&self) -> bool {
        matches!(
            self,
            Line::Search
                | Line::Rating
                | Line::About(_)
                | Line::Pad
                | Line::Mapped(_)
                | Line::Touch
                | Line::Range
                | Line::Game(_)
                | Line::NewGame
        )
    }
}

pub struct AlmanacView {
    /// Reporting, or fetching settings.
    report: bool,
    /// The program started last, if one did.
    program: Option<Program>,
    search: TextField,
    rating: Rating,
    year: TextField,
    publisher: TextField,
    notes: TextField,
    /// The gamepad mapping's row: it is sent, and its lines show.
    send_pad: bool,
    pad_open: bool,
    /// Whether the profile's settings for a touchscreen are sent.
    send_touch: bool,
    /// The speed range set, if it isn't the almanac's, and whether the
    /// player said that they played at both speeds, which sends it.
    range: Option<SpeedRange>,
    send_range: bool,
    candidates: Vec<Candidate>,
    asking: Option<Receiver<Answer>>,
    /// What the last question or report came to, and whether it failed.
    note: Option<(String, bool)>,
    pub(super) selected: usize,
    scroll: usize,
}

impl ConfigUi {
    /// Enter on *Fetch settings* (`report` false) or *Report settings*:
    /// the almanac's games for the program started last, being asked for.
    pub(super) fn open_almanac(&mut self, report: bool, host: &mut dyn Host) {
        self.status = None;
        let program = host.almanac_program();
        let name = program.as_ref().map_or(String::new(), |p| p.name.clone());
        let about = program
            .as_ref()
            .and_then(|p| p.about.clone())
            .unwrap_or_default();
        let year = about.year.map_or(String::new(), |y| y.to_string());
        let pad = program.as_ref().and_then(|p| p.pad.as_ref());
        let send_pad = pad.is_some_and(|pad| pad.lines.is_ok() && !pad.imported);
        let touch = program.as_ref().and_then(|p| p.touch);
        let send_touch = touch.is_some_and(|(_, imported)| !imported);
        let own = |range: &SpeedRange| {
            program
                .as_ref()
                .is_none_or(|p| !p.taken_ranges.contains(range))
        };
        let range = almanac::range_of(self.settings.cycles).filter(own);
        let mut view = AlmanacView {
            report,
            program,
            search: TextField::new(&name),
            rating: Rating::Green,
            year: TextField::new(&year),
            publisher: TextField::new(about.publisher.as_deref().unwrap_or("")),
            notes: TextField::new(about.notes.as_deref().unwrap_or("")),
            send_pad,
            pad_open: false,
            send_touch,
            range,
            send_range: false,
            candidates: Vec::new(),
            asking: None,
            note: None,
            selected: 0,
            scroll: 0,
        };
        ask(&mut view);
        self.almanac = Some(view);
    }

    pub(super) fn almanac_lines(view: &AlmanacView) -> Vec<Line> {
        let mut lines = vec![Line::Search];
        if view.report {
            lines.push(Line::Rating);
            lines.extend(AboutField::ALL.map(Line::About));
            if let Some(pad) = view.pad() {
                lines.push(Line::Pad);
                let shown = pad.lines.as_ref().map_or(0, Vec::len);
                lines.extend((0..shown).filter(|_| view.pad_open).map(Line::Mapped));
            }
            lines.extend(view.touch().map(|_| Line::Touch));
            lines.extend(view.range.map(|_| Line::Range));
        }
        if view.asking.is_some() && view.candidates.is_empty() {
            lines.push(Line::Note(format!("Asking {}...", almanac::SITE)));
        } else if !view.candidates.is_empty() {
            lines.push(Line::Heading(if view.report {
                "Report to"
            } else {
                "Games"
            }));
            lines.extend((0..view.candidates.len()).map(Line::Game));
        }
        if view.report && !view.search.text().trim().is_empty() {
            if view.candidates.is_empty() {
                lines.push(Line::Heading("Report to"));
            }
            lines.push(Line::NewGame);
        }
        if let Some((text, _)) = &view.note {
            lines.push(Line::Note(text.clone()));
        }
        lines
    }

    /// The almanac's answers, as they come.
    pub(super) fn poll_almanac(&mut self) {
        let Some(view) = &mut self.almanac else {
            return;
        };
        let Some(asking) = &view.asking else { return };
        let answer = match asking.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Answer::Candidates(Err("the question stopped".to_string()))
            }
        };
        view.asking = None;
        match answer {
            Answer::Candidates(Ok(candidates)) => {
                view.note = candidates.is_empty().then(|| {
                    let text = if view.report {
                        "The almanac has no such game: report it as a new one"
                    } else {
                        "The almanac has no such game: type its name and press Enter"
                    };
                    (text.to_string(), false)
                });
                view.candidates = candidates;
                view.selected = 0;
                view.scroll = 0;
            }
            Answer::Candidates(Err(e)) => view.note = Some((e, true)),
            Answer::Reported(result, name, unkept) => {
                let (text, failed) = match result {
                    Ok(Reported {
                        id,
                        replaced,
                        existing: true,
                        ..
                    }) => {
                        let done = if replaced { "updated" } else { "added" };
                        let text = format!(
                            "{} was in the almanac already: thank you, report #{} on it is {}",
                            name, id, done
                        );
                        (text, false)
                    }
                    Ok(Reported {
                        id, replaced: true, ..
                    }) => (
                        format!("Thank you! Your report #{} on {} is updated", id, name),
                        false,
                    ),
                    Ok(Reported { id, .. }) => (
                        format!("Thank you! Report #{} on {} is in the almanac", id, name),
                        false,
                    ),
                    Err(e) => (e, true),
                };
                view.note = Some(match unkept {
                    Some(why) => (format!("{}. {}", text, why), true),
                    None => (text, failed),
                });
            }
        }
    }

    pub(super) fn almanac_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(view) = &mut self.almanac else {
            return;
        };
        let lines = Self::almanac_lines(view);
        let selected = view.selected.min(lines.len() - 1);
        let line = lines[selected].clone();
        let field_edits = matches!(
            key,
            UiKey::Char(_)
                | UiKey::Backspace
                | UiKey::Delete
                | UiKey::Left
                | UiKey::Right
                | UiKey::Home
                | UiKey::End
        );
        if let Line::About(field) = line {
            if field_edits && view.about_field(field).key(key) {
                return;
            }
        } else if line == Line::Search || matches!(key, UiKey::Char(_)) {
            // Typing goes to the name, wherever else the cursor is.
            let edits = matches!(
                key,
                UiKey::Char(_) | UiKey::Backspace | UiKey::Delete | UiKey::Left | UiKey::Right
            ) || (line == Line::Search && matches!(key, UiKey::Home | UiKey::End));
            if edits && view.search.key(key) {
                view.selected = 0;
                return;
            }
        }
        match key {
            UiKey::Up
            | UiKey::Down
            | UiKey::PageUp
            | UiKey::PageDown
            | UiKey::Home
            | UiKey::End => {
                let page = self.visible.saturating_sub(8).max(1);
                let last = lines.len() - 1;
                let next = match key {
                    UiKey::Up => (0..selected).rev().find(|&i| lines[i].selectable()),
                    UiKey::Down => (selected + 1..=last).find(|&i| lines[i].selectable()),
                    UiKey::PageUp => (0..=selected.saturating_sub(page))
                        .rev()
                        .find(|&i| lines[i].selectable()),
                    UiKey::PageDown => (selected..=(selected + page).min(last))
                        .rev()
                        .find(|&i| lines[i].selectable()),
                    UiKey::Home => lines.iter().position(Line::selectable),
                    _ => lines.iter().rposition(Line::selectable),
                };
                if let Some(next) = next {
                    view.selected = next;
                }
            }
            UiKey::Esc => {
                self.almanac = None;
                self.status = None;
            }
            UiKey::Left | UiKey::Right | UiKey::Enter if line == Line::Rating => {
                let at = Rating::ALL
                    .iter()
                    .position(|&r| r == view.rating)
                    .unwrap_or(0) as isize;
                let step = if key == UiKey::Left { -1 } else { 1 };
                view.rating =
                    Rating::ALL[(at + step).rem_euclid(Rating::ALL.len() as isize) as usize];
            }
            UiKey::Left | UiKey::Right if line == Line::Pad => {
                view.send_pad = !view.send_pad && view.pad().is_some_and(|pad| pad.lines.is_ok());
            }
            UiKey::Enter if line == Line::Pad => view.pad_open = !view.pad_open,
            UiKey::Left | UiKey::Right | UiKey::Enter if line == Line::Touch => {
                view.send_touch = !view.send_touch;
            }
            UiKey::Left | UiKey::Right | UiKey::Enter if line == Line::Range => {
                view.send_range = !view.send_range;
            }
            UiKey::Enter if matches!(line, Line::Mapped(_)) => {}
            UiKey::Enter if matches!(line, Line::About(_)) => {
                if let Some(next) = (selected + 1..lines.len()).find(|&i| lines[i].selectable()) {
                    view.selected = next;
                }
            }
            UiKey::Enter if view.asking.is_some() => {}
            UiKey::Enter => match line {
                Line::Search => ask(view),
                Line::Game(i) if view.report => {
                    let c = &view.candidates[i];
                    let subject = almanac_subject(c);
                    let name = c.name.clone();
                    self.send_report(subject, name, host);
                }
                Line::Game(i) => {
                    let c = view.candidates[i].clone();
                    self.apply_almanac(&c, host);
                }
                Line::NewGame => {
                    let name = view.search.text().trim().to_string();
                    self.send_report(Subject::New(name.clone()), name, host);
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Fetching: the settings `c` recommends over these, and in the profile
    /// of the game playing its `[launch]`, if that doesn't say how the game
    /// starts, and its gamepad mapping.
    pub(super) fn apply_almanac(&mut self, c: &Candidate, host: &mut dyn Host) {
        let launch = c.recommendation.as_ref().and_then(|r| r.launch.as_ref()?.structured());
        let pad = save_mapping(c, host);
        // A start there finds the game by its file alone.
        if let Some(found) = c.recommendation.as_ref().filter(|_| c.hash_match && c.has_touch()) {
            host.almanac_has_touch(found.touch);
        }
        let Some(recommendation) = c.recommendation.as_ref().filter(|_| c.has_settings()) else {
            // It can have these all the same.
            let launch = launch.and_then(|l| host.almanac_save_launch(&l).transpose());
            let pad = pad.map(|told| told.map(|saved| saved.unwrap_or_else(no_profile)));
            let told: Vec<Result<String, String>> = launch.into_iter().chain(pad).collect();
            let failed = told.is_empty() || told.iter().any(Result::is_err);
            let told: Vec<String> = told.into_iter().map(|t| t.unwrap_or_else(|e| e)).collect();
            let text = match told.is_empty() {
                true => format!("{} has no settings in the almanac yet", c.name),
                false => format!("{}: {}", c.name, told.join("; ")),
            };
            let note = (text, failed);
            if let Some(view) = &mut self.almanac {
                view.note = Some(note);
            }
            return;
        };
        // The line has room for no more than that it came with the settings.
        let mapped = matches!(pad, Some(Ok(Some(_))));
        let pad = match pad {
            None | Some(Ok(Some(_))) => String::new(),
            Some(Ok(None)) => format!("; {}", no_profile()),
            Some(Err(problem)) => format!("; {problem}"),
        };
        let usable = recommendation.usable();
        let before = self.settings.clone();
        self.settings = almanac::layer(&self.settings, &usable, self.home.as_deref());
        // For F2 to save them, also those the program started with.
        let named = almanac::keys_of(&usable);
        host.settings_chosen(&named, &self.settings);
        // One that was set already stays whose it was.
        let had = almanac::range_of(before.cycles);
        if let Some(range) = recommendation.range().filter(|&range| had != Some(range)) {
            host.range_fetched(range);
        }
        self.almanac = None;
        // The reports ran on the default machine. A game's profile says so
        // when it is saved, and the player's own configuration, where
        // these settings go without a game, keeps the machine it has.
        let mut machine = named.clone();
        if let Some(layer) = &self.profile_layer
            && recommendation.reported()
        {
            machine.extend(&layer.own);
            self.settings =
                almanac::machine_of(&self.settings, &machine, self.home.as_deref());
            host.name_in_profile(&almanac::machine_unnamed(&machine));
        }
        // The memory these settings give, so the next change made by hand
        // doesn't report the recommendation's CPU's default as its own.
        self.memory_mb = self.settings.memory_mb();
        let kept = almanac::machine_kept(&self.settings, &machine);
        let kept = match kept.is_empty() {
            true => String::new(),
            false => format!("; your own {} stays", kept.join(", ")),
        };
        let source = recommendation.describe();
        let saved = match launch.map(|l| host.almanac_save_launch(&l)) {
            Some(Ok(Some(saved))) => format!("; {}", saved),
            Some(Err(problem)) => format!("; its launch wasn't saved: {}", problem),
            _ => String::new(),
        };
        // The default machine in a game's profile can be a change of its own.
        let changed =
            !crate::config::changed_keys(&before, &self.settings, self.home.as_deref()).is_empty();
        if usable.is_empty() && !changed {
            let pad = match mapped {
                true => "; its gamepad mapping is saved",
                false => pad.as_str(),
            };
            return self.info(format!(
                "{} needs no settings ({source}){kept}{saved}{pad}",
                c.name
            ));
        }
        let what = match usable.len() {
            0 => "the default machine".to_string(),
            n => format!("{n} settings"),
        };
        let mapping = match mapped {
            true => " and the gamepad mapping",
            false => "",
        };
        let about = format!("{what}{mapping} for {} ({source}){kept}", c.name);
        match host.apply(&self.settings) {
            Err(problem) => self.error(problem),
            Ok(Some(note)) => self.info(format!("Applied {}{}{}. {}", about, saved, pad, note)),
            Ok(None) => self.info(format!("Applied {} (F2 saves them){}{}", about, saved, pad)),
        }
    }

    /// Reporting: the settings as they are, the rating picked, what the
    /// report says of the game (kept in its profile, which gets a UUID if
    /// it has none), the program's file, to `subject`, on a thread of its
    /// own.
    fn send_report(&mut self, subject: Subject, name: String, host: &mut dyn Host) {
        // A CD drive's `-pregap unreadable` goes as `cd_pregap`.
        let drives = host.drives();
        let settings = almanac::with_drives_pregap(
            &self.settings,
            drives.iter().filter_map(|d| d.mount.as_ref()).map(|m| &m.opts),
        );
        let settings = almanac::report_settings(&settings, self.home.as_deref());
        let fixes = host.game_fixes_applied();
        let Some(view) = &mut self.almanac else {
            return;
        };
        let about = match view.about() {
            Ok(about) => about,
            Err(e) => {
                view.note = Some((e, true));
                return;
            }
        };
        // The report doesn't wait on the profile: one that can't be
        // written (a read-only games folder, say) lets it go all the same,
        // with the key the profile had, and the note says why it didn't
        // keep what the report says.
        let (about, unkept) = match host.almanac_save_about(&about) {
            Ok(Some(saved)) => (saved, None),
            Ok(None) => (about, None),
            Err(e) => {
                let why = format!(
                    "The game's profile can't keep the year, publisher and notes: {}",
                    e
                );
                (about, Some(why))
            }
        };
        if let Some(program) = &mut view.program {
            program.about = Some(about.clone());
        }
        let about = About {
            gamepad: view.pad_to_send(),
            speed_range: view.range_to_send(),
            touch: view.touch_to_send(),
            ..about
        };
        let files = view
            .program
            .as_ref()
            .map_or_else(Vec::new, |p| p.files.clone());
        let platform = view.program.as_ref().and_then(|p| p.platform.clone());
        let rating = view.rating;
        view.note = Some((format!("Reporting to {}...", almanac::SITE), false));
        let (done, answer) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("almanac".to_string())
            .spawn(move || {
                let result = almanac::report(
                    &subject,
                    &files,
                    platform.as_deref(),
                    rating,
                    &settings,
                    &about,
                    &fixes,
                );
                let _ = done.send(Answer::Reported(result, name, unkept));
            });
        match spawned {
            Ok(_) => view.asking = Some(answer),
            Err(e) => view.note = Some((format!("Can't ask {}: {}", almanac::SITE, e), true)),
        }
    }

    pub(super) fn almanac_clicked(&mut self, target: Target, host: &mut dyn Host) {
        let Target::AlmanacRow(i) = target else {
            return;
        };
        let Some(view) = &mut self.almanac else {
            return;
        };
        if view.selected == i {
            self.key(UiKey::Enter, host);
        } else {
            view.selected = i;
        }
    }

    pub(super) fn almanac_hints(&self) -> Vec<(&'static str, &'static str, UiKey)> {
        let Some(view) = &self.almanac else {
            return Vec::new();
        };
        let lines = Self::almanac_lines(view);
        let mut hints = match lines.get(view.selected) {
            Some(Line::Search) => vec![("Enter", "Search", UiKey::Enter)],
            Some(Line::Rating) => vec![("\u{2190}\u{2192}", "Change", UiKey::Right)],
            Some(Line::About(_)) => vec![("Enter", "Next", UiKey::Enter)],
            Some(Line::Pad) => vec![
                ("\u{2190}\u{2192}", "Change", UiKey::Right),
                (
                    "Enter",
                    if view.pad_open { "Hide" } else { "Show" },
                    UiKey::Enter,
                ),
            ],
            Some(Line::Touch | Line::Range) => {
                vec![("\u{2190}\u{2192}", "Change", UiKey::Right)]
            }
            Some(Line::Game(_)) if view.report => vec![("Enter", "Report", UiKey::Enter)],
            Some(Line::Game(_)) => vec![("Enter", "Apply", UiKey::Enter)],
            Some(Line::NewGame) => vec![("Enter", "Report", UiKey::Enter)],
            _ => Vec::new(),
        };
        hints.push(("Esc", "Back", UiKey::Esc));
        hints
    }

    pub(super) fn draw_almanac(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some(view) = &self.almanac else { return };
        let lines = Self::almanac_lines(view);
        let cols = g.cols;
        let Some(view) = &mut self.almanac else {
            return;
        };
        view.selected = view.selected.min(lines.len() - 1);
        let top = content.start;
        let title = if view.report {
            "Report settings to the Almanac"
        } else {
            "Fetch settings from the Almanac"
        };
        g.text_to(2, top, title, draw::BRIGHT, cols - 2);

        // What the line selected is, at the bottom: four rows, more for a
        // game's notes, up to half the window.
        let about = about(view, &lines[view.selected]);
        let most = (content.len() / 2).max(4);
        let wrapped = wrap(about.trim(), cols - 4, most);
        let about_rows = wrapped.len().clamp(4, most);
        let about_top = content.end.saturating_sub(about_rows);
        for (line, row) in wrapped.into_iter().zip(about_top..content.end) {
            g.text_to(2, row, &line, draw::DIM, cols - 2);
        }

        let rows = top + 2..about_top.saturating_sub(1);
        Self::keep_visible(&mut view.scroll, view.selected, rows.len());
        let value_col = 12.min(cols / 3);
        let right_col = cols.saturating_sub(24);
        let mut hits = Vec::new();
        for (i, row) in (view.scroll..lines.len()).zip(rows.clone()) {
            let selected = i == view.selected;
            if selected && lines[i] != Line::Search {
                g.background(1, row, cols - 2, draw::SELECT);
            }
            if lines[i].selectable() {
                hits.push(Hit {
                    row,
                    col: 1,
                    width: cols - 2,
                    target: Target::AlmanacRow(i),
                });
            }
            let bright = |color| if selected { draw::BRIGHT } else { color };
            match &lines[i] {
                Line::Search => {
                    g.text(2, row, "Game", bright(draw::TEXT));
                    let width = (cols - 3).saturating_sub(value_col);
                    g.background(value_col, row, width, draw::FIELD);
                    let (shown, cursor) = view.search.view(width);
                    g.text_to(value_col, row, &shown, draw::BRIGHT, value_col + width);
                    if selected {
                        g.background(value_col + cursor, row, 1, draw::SELECT);
                    }
                }
                Line::Rating => {
                    g.text(2, row, "Rating", bright(draw::TEXT));
                    let color = match view.rating {
                        Rating::Green => draw::GOOD,
                        Rating::Yellow => draw::KEY,
                        Rating::Red => draw::ERROR,
                    };
                    g.text_to(
                        value_col,
                        row,
                        &format!("\u{25C4} {} \u{25BA}", view.rating.label()),
                        color,
                        cols - 2,
                    );
                }
                Line::About(field) => {
                    g.text(2, row, field.label(), bright(draw::TEXT));
                    let width = (cols - 3).saturating_sub(value_col);
                    g.background(value_col, row, width, draw::FIELD);
                    let text = match field {
                        AboutField::Year => &view.year,
                        AboutField::Publisher => &view.publisher,
                        AboutField::Notes => &view.notes,
                    };
                    let (shown, cursor) = text.view(width);
                    g.text_to(value_col, row, &shown, draw::BRIGHT, value_col + width);
                    if selected {
                        g.background(value_col + cursor, row, 1, draw::SELECT);
                    }
                }
                Line::Pad => {
                    g.text(2, row, "Gamepad", bright(draw::TEXT));
                    let (sent, color) = match view.send_pad {
                        true => ("sent", draw::GOOD),
                        false => ("not sent", draw::KEY),
                    };
                    let text = match view.pad().and_then(|pad| pad.summary()) {
                        Some(what) => format!("{sent}: {what}"),
                        None => sent.to_string(),
                    };
                    let text = fit(&text, (cols - 7).saturating_sub(value_col));
                    let text = format!("\u{25C4} {text} \u{25BA}");
                    g.text_to(value_col, row, &text, color, cols - 2);
                }
                Line::Mapped(n) => {
                    let lines = view.pad().and_then(|pad| pad.lines.as_ref().ok());
                    let text = lines
                        .and_then(|lines| lines.get(*n))
                        .map_or("", String::as_str);
                    let text = fit(text, (cols - 3).saturating_sub(value_col));
                    g.text_to(value_col, row, &text, bright(draw::DIM), cols - 2);
                }
                Line::Touch => {
                    g.text(2, row, "Touch", bright(draw::TEXT));
                    let (sent, color) = match view.send_touch {
                        true => ("sent", draw::GOOD),
                        false => ("not sent", draw::KEY),
                    };
                    let what = view.touch().map_or(String::new(), |(touch, _)| touch.summary());
                    let text = format!("{sent}: {what}");
                    let text = fit(&text, (cols - 7).saturating_sub(value_col));
                    let text = format!("\u{25C4} {text} \u{25BA}");
                    g.text_to(value_col, row, &text, color, cols - 2);
                }
                Line::Range => {
                    g.text(2, row, "Speeds", bright(draw::TEXT));
                    let range = view.range.map(|r| r.to_string()).unwrap_or_default();
                    let (text, color) = match view.send_range {
                        true => (format!("\u{25C4} {range}: sent \u{25BA}"), draw::GOOD),
                        false => (format!("\u{25C4} {range}: not sent \u{25BA}"), draw::KEY),
                    };
                    g.text_to(value_col, row, &text, color, cols - 2);
                }
                Line::Heading(title) => {
                    g.text_to(2, row, title, draw::NOTE, cols - 2);
                }
                Line::Game(c) => {
                    let c = &view.candidates[*c];
                    let mut name = format!("  {}", c.name);
                    if let Some((_, label)) = &c.version {
                        name.push_str(&format!(" - {}", label));
                    }
                    if c.hash_match {
                        name.push_str(" \u{221A}");
                    }
                    g.text_to(
                        2,
                        row,
                        &fit(&name, right_col.saturating_sub(3)),
                        bright(draw::TEXT),
                        right_col.saturating_sub(1),
                    );
                    let side = match &c.recommendation {
                        Some(r) if matches!(r.source, almanac::Source::Blessed { .. }) => {
                            "blessed".to_string()
                        }
                        _ => c.ratings.describe(),
                    };
                    g.text_to(right_col, row, &fit(&side, 22), bright(draw::DIM), cols - 2);
                }
                Line::NewGame => {
                    let text = format!("  + Add \"{}\" as a new game", view.search.text().trim());
                    g.text_to(2, row, &fit(&text, cols - 5), bright(draw::KEY), cols - 2);
                }
                Line::Note(text) => {
                    let error = view.note.as_ref().is_some_and(|(t, e)| t == text && *e);
                    g.text_to(
                        2,
                        row,
                        &fit(text, cols - 5),
                        if error { draw::ERROR } else { draw::NOTE },
                        cols - 2,
                    );
                }
            }
        }
        let (scroll, total) = (view.scroll, lines.len());
        self.hits.extend(hits);
        self.draw_scrollbar(g, rows, scroll, total);
    }
}

impl AlmanacView {
    fn about_field(&mut self, field: AboutField) -> &mut TextField {
        match field {
            AboutField::Year => &mut self.year,
            AboutField::Publisher => &mut self.publisher,
            AboutField::Notes => &mut self.notes,
        }
    }

    /// Reporting: the gamepad mapping of the profile that plays.
    fn pad(&self) -> Option<&almanac::OwnPad> {
        self.program.as_ref()?.pad.as_ref()
    }

    /// The gamepad mapping's lines that go with the report.
    pub(super) fn pad_to_send(&self) -> Vec<String> {
        let pad = self.pad().filter(|_| self.send_pad);
        pad.and_then(|pad| pad.lines.clone().ok())
            .unwrap_or_default()
    }

    /// Reporting: the profile's own settings for a touchscreen, and whether
    /// they may have come with its game.
    fn touch(&self) -> Option<(Touch, bool)> {
        self.program.as_ref()?.touch
    }

    /// Those that go with the report.
    pub(super) fn touch_to_send(&self) -> Touch {
        let touch = self.touch().filter(|_| self.send_touch);
        touch.map_or_else(Touch::default, |(touch, _)| touch)
    }

    /// The speeds that go with the report.
    pub(super) fn range_to_send(&self) -> Option<SpeedRange> {
        self.range.filter(|_| self.send_range)
    }

    /// What the report says of the game: the fields', and the profile's
    /// key. An error if the year isn't one.
    pub(super) fn about(&self) -> Result<About, String> {
        let year = crate::games::parse_year(&self.year.text())?;
        let key = self
            .program
            .as_ref()
            .and_then(|p| p.about.as_ref())
            .and_then(|a| a.key.clone());
        Ok(About {
            year,
            publisher: crate::games::one_line(&self.publisher.text()),
            notes: crate::games::one_line(&self.notes.text()),
            key,
            gamepad: Vec::new(),
            speed_range: None,
            touch: Default::default(),
        })
    }
}

/// Ask the almanac for the program's games and those named as typed, on
/// a thread of its own.
fn ask(view: &mut AlmanacView) {
    if view.asking.is_some() {
        return;
    }
    let files = view
        .program
        .as_ref()
        .map_or_else(Vec::new, |p| p.files.clone());
    let name = view.search.text();
    if files.is_empty() && name.trim().is_empty() {
        view.note = Some(("Type the game's name and press Enter".to_string(), false));
        return;
    }
    view.note = None;
    let (done, answer) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("almanac".to_string())
        .spawn(move || {
            let _ = done.send(Answer::Candidates(almanac::candidates(&files, &name, true)));
        });
    match spawned {
        Ok(_) => view.asking = Some(answer),
        Err(e) => view.note = Some((format!("Can't ask {}: {}", almanac::SITE, e), true)),
    }
}

/// Keep the gamepad mapping that comes with `c` in the profile of the game
/// playing: what to tell the user, `Ok(None)` without such a profile, None
/// if `c` has no mapping.
fn save_mapping(c: &Candidate, host: &mut dyn Host) -> Option<Result<Option<String>, String>> {
    let lines = match c.recommendation.as_ref()?.mapping() {
        Ok(lines) if lines.is_empty() => return None,
        Ok(lines) => lines,
        Err(problem) => return Some(Err(problem)),
    };
    let saved = host.almanac_save_pad(&lines);
    Some(saved.map_err(|problem| format!("its gamepad mapping wasn't saved: {problem}")))
}

/// What to tell of a mapping that no game's profile can keep.
fn no_profile() -> String {
    "its gamepad mapping needs a game profile".to_string()
}

/// A report on the game `c`, to the version the program matched.
fn almanac_subject(c: &Candidate) -> Subject {
    let version = c
        .version
        .as_ref()
        .filter(|_| c.hash_match)
        .map(|(id, _)| *id);
    Subject::Game {
        slug: c.slug.clone(),
        version,
    }
}

#[cfg(test)]
impl AlmanacView {
    /// The games the almanac found, as an answer would give them, with
    /// the cursor on the first.
    pub(super) fn found(&mut self, candidates: Vec<Candidate>) {
        self.asking = None;
        self.candidates = candidates;
        let lines = ConfigUi::almanac_lines(self);
        self.selected = lines.iter().position(|l| matches!(l, Line::Game(_))).unwrap_or(0);
    }
}

/// What the line `line` of the list is, under it.
fn about(view: &AlmanacView, line: &Line) -> String {
    let program = view.program.as_ref().and_then(|p| p.files.first());
    match line {
        Line::Search => match program {
            Some(file) => format!(
                "Games whose files match {} (the program started last), and those with \
                 the name typed. Enter searches.",
                file.name.to_ascii_uppercase()
            ),
            None => "No program has run yet: type the game's name and press Enter.".to_string(),
        },
        Line::Rating => "How the game plays with the settings as they are now.".to_string(),
        Line::About(field) => {
            let what = match field {
                AboutField::Year => {
                    "The year the game came out, which the almanac takes if it hasn't one."
                }
                AboutField::Publisher => {
                    "Who published it, which the almanac takes if it hasn't one."
                }
                AboutField::Notes => "How it plays, what it needs: shown with your report.",
            };
            let keeps = match view.program.as_ref().and_then(|p| p.about.as_ref()) {
                Some(about) if about.key.is_some() => {
                    "Its profile keeps it, and a report from it replaces the one it sent on \
                     that game before."
                }
                Some(_) => {
                    "Its profile keeps it, and gets a UUID: a report from it replaces the one \
                     it sent on that game before."
                }
                None => "No game profile plays: it goes with this report only.",
            };
            format!("{} {}", what, keeps)
        }
        Line::Pad => match view.pad().map(|pad| (&pad.lines, pad.imported)) {
            Some((Err(why), _)) => format!("The game's gamepad mapping can't be sent: {why}."),
            Some((Ok(_), imported)) => format!(
                "What you made the gamepad's buttons do in this game, with your words for \
                 them, for other players. Enter shows the lines.{}",
                match imported {
                    true => " This profile came with its game, and maybe the mapping too.",
                    false => "",
                }
            ),
            None => String::new(),
        },
        Line::Mapped(n) => {
            let lines = view.pad().and_then(|pad| pad.lines.as_ref().ok());
            lines
                .and_then(|lines| lines.get(*n))
                .cloned()
                .unwrap_or_default()
        }
        Line::Touch => {
            let what = view.touch().map_or(String::new(), |(touch, _)| touch.summary());
            let imported = match view.touch() {
                Some((_, true)) => " This profile came with its game, and maybe these too.",
                _ => "",
            };
            format!("How you play this game on a touchscreen, for other players: {what}.{imported}")
        }
        Line::Range => "Did you play the game at both speeds? Send them if it was worth playing at \
                        the first and ran as it should at the second. Other players' games then \
                        run at the second, or at what their computers hold under it."
            .to_string(),
        Line::Game(i) => {
            let c = &view.candidates[*i];
            let found = match (&c.version, c.hash_match) {
                (Some((_, label)), true) => format!("Its version {} has this very program.", label),
                (Some((_, label)), false) => {
                    format!("Its version {} has a file of the same name.", label)
                }
                _ => "Found by its name.".to_string(),
            };
            let what = match &c.recommendation {
                _ if view.report => {
                    "Enter sends your settings and the rating, with the program's checksums."
                        .to_string()
                }
                Some(r) if c.has_settings() => {
                    let shown: Vec<String> = r
                        .usable()
                        .iter()
                        .take(8)
                        .map(|s| format!("{}={}", crate::config::renamed(&s.section, &s.key), s.value))
                        .collect();
                    if shown.is_empty() {
                        format!("It needs no settings ({}).", r.describe())
                    } else {
                        format!("Settings {}: {}.", r.describe(), shown.join(" "))
                    }
                }
                Some(_) => "No settings reported yet.".to_string(),
                None => "Its settings couldn't be had.".to_string(),
            };
            let notes = match &c.recommendation {
                Some(r) if !view.report && !r.notes_text().is_empty() => {
                    format!(" Players' notes: {}", r.notes_text())
                }
                _ => String::new(),
            };
            let starts = match c.recommendation.as_ref().and_then(|r| r.launch.as_ref()) {
                _ if view.report => String::new(),
                Some(stored) => match stored.structured() {
                    Some(l) => match &l.installer {
                        Some(installer) => {
                            format!(" It starts with {}, installed by {}.", l.game, installer)
                        }
                        None => format!(" It starts with {}.", l.game),
                    },
                    None if !stored.custom_notes().is_empty() => format!(
                        " It starts in a way of its own: {}",
                        stored.custom_notes().join(" ")
                    ),
                    None => String::new(),
                },
                None => String::new(),
            };
            let pad = match c.recommendation.as_ref().map(|r| r.mapping()) {
                Some(Ok(lines)) if !view.report && !lines.is_empty() => {
                    format!(" Gamepad: {}.", crate::padmap::summary(&lines))
                }
                _ => String::new(),
            };
            format!("{} {}{}{}{}", found, what, starts, pad, notes)
        }
        Line::NewGame => "Adds the game to the almanac by this name, with the program's name and \
                          checksums, and your report. If the almanac has a game of this name \
                          already, the report goes to it."
            .to_string(),
        _ => String::new(),
    }
}
