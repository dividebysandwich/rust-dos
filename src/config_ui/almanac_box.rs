//! The box that asks, as a game starts, whether it plays with the settings
//! that the almanac has for it (almanac_note.rs). The game waits for the
//! answer.

use super::draw;
use super::glide_box::QuestionLine;
use super::rooms::wrap;
use super::{ConfigUi, Host, Target, UiKey};
use crate::almanac_note::Change;
use crate::video::Frame;

/// What to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlmanacQuestion {
    /// The game's name in the almanac, and who chose its settings.
    pub game: String,
    pub source: String,
    pub changes: Vec<Change>,
    /// The gamepad mapping that comes with them (`padmap::summary`).
    pub pad: Option<String>,
    /// The settings for a touchscreen that do (`Touch::summary`).
    pub touch: Option<String>,
    /// Whether the settings go into the game's profile. Else they hold for
    /// the program's run.
    pub profile: bool,
}

/// The player's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlmanacAnswer {
    Apply,
    NotNow,
    /// Not for this game, now or later.
    Never,
    /// Look no game up from now on.
    Off,
}

const ANSWERS: [AlmanacAnswer; 4] = [
    AlmanacAnswer::Apply,
    AlmanacAnswer::NotNow,
    AlmanacAnswer::Never,
    AlmanacAnswer::Off,
];

pub(super) struct AlmanacBox {
    question: AlmanacQuestion,
    row: usize,
}

impl ConfigUi {
    /// Ask about the almanac's settings. The window is open.
    pub fn show_almanac_question(&mut self, question: AlmanacQuestion) {
        self.help = None;
        self.status = None;
        self.almanac_box = Some(AlmanacBox { question, row: 0 });
    }

    /// Whether the box shows.
    pub fn asks_almanac_settings(&self) -> bool {
        self.almanac_box.is_some()
    }

    pub(super) fn almanac_box_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(shown) = &mut self.almanac_box else {
            return;
        };
        let answer = match key {
            UiKey::Enter => ANSWERS[shown.row],
            UiKey::Esc => AlmanacAnswer::NotNow,
            _ => {
                if let Some(row) = Self::navigate(key, shown.row, ANSWERS.len(), ANSWERS.len()) {
                    shown.row = row;
                }
                return;
            }
        };
        host.almanac_answer(answer);
        self.close();
    }

    pub(super) fn almanac_box_clicked(&mut self, target: Target, host: &mut dyn Host) {
        match (target, &mut self.almanac_box) {
            (Target::Row(row), Some(shown)) if row < ANSWERS.len() => {
                shown.row = row;
                self.almanac_box_key(UiKey::Enter, host);
            }
            (Target::Key(key), _) => self.almanac_box_key(key, host),
            _ => {}
        }
    }

    pub(super) fn draw_almanac_box(&mut self, frame: &mut Frame) {
        let cols = Self::question_cols(frame);
        let (Some(shown), Some(cols)) = (&self.almanac_box, cols) else {
            self.hits.clear();
            self.layout = None;
            return;
        };
        let width = cols - 6;
        let asked = &shown.question;
        let texts = |texts: &[(&str, draw::Rgb, Option<Target>)]| -> Vec<QuestionLine> {
            let line = |&(text, color, target): &(&str, draw::Rgb, Option<Target>)| {
                wrap(text, width, 99)
                    .into_iter()
                    .map(move |line| (line, color, target))
            };
            texts.iter().flat_map(line).collect()
        };
        let game = format!("{} ({})", asked.game, asked.source);
        let ask = match (asked.changes.is_empty(), &asked.pad, &asked.touch) {
            (false, ..) => "Almanac entry found, apply settings?",
            (true, Some(_), Some(_)) => {
                "Almanac entry found, use its gamepad mapping and touch settings?"
            }
            (true, None, Some(_)) => "Almanac entry found, use its touch settings?",
            (true, ..) => "Almanac entry found, use its gamepad mapping?",
        };
        let head = texts(&[(ask, draw::BRIGHT, None), (&game, draw::TEXT, None)]);
        let mapping_alone = asked.changes.is_empty() && asked.touch.is_none();
        let apply = match (asked.profile, mapping_alone) {
            (true, true) => "Apply, and keep it in the game's profile",
            (true, false) => "Apply, and keep them in the game's profile",
            (false, _) => "Apply for this program",
        };
        let choices = texts(&[
            (apply, draw::BRIGHT, Some(Target::Row(0))),
            ("Not now", draw::BRIGHT, Some(Target::Row(1))),
            ("Never for this game", draw::BRIGHT, Some(Target::Row(2))),
            ("Turn off automatic almanac lookup", draw::BRIGHT, Some(Target::Row(3))),
            ("Up/Down: select   Enter: choose", draw::KEY, None),
        ]);
        // The mapping or the touch settings first, which have a line
        // whatever the picture's size.
        let pad = asked.pad.iter().map(|pad| format!("gamepad: {pad}"));
        let touch = asked.touch.iter().map(|touch| format!("touch: {touch}"));
        let list: Vec<QuestionLine> = pad
            .chain(touch)
            .chain(asked.changes.iter().map(change_text))
            .flat_map(|text| wrap(&text, width, 2))
            .map(|line| (line, draw::DIM, None))
            .collect();
        // As many of the changes as the picture has room for.
        let first = &list[..list.len().min(1)];
        let fixed = [&head[..], first, &choices[..]].concat();
        let room = 1 + Self::question_spare(frame, &fixed);
        let mut lines = head;
        if list.len() > room {
            let kept = room.saturating_sub(1);
            lines.extend_from_slice(&list[..kept]);
            let more = format!("and {} more", list.len() - kept);
            lines.push((more, draw::DIM, None));
        } else {
            lines.extend(list);
        }
        lines.extend(choices);
        let row = shown.row;
        self.draw_question(frame, cols, &lines, row);
    }
}

/// `cpu: 486 -> 386`, as the configuration file names them.
fn change_text(change: &Change) -> String {
    let key = change
        .key
        .split_once('.')
        .map_or(change.key.as_str(), |(_, key)| key);
    let shown = |value: &str| if value.is_empty() { "default" } else { value }.to_string();
    format!("{key}: {} -> {}", shown(&change.from), shown(&change.to))
}
