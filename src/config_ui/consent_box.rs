//! The box that asks once whether Rust-DOS may check for new versions and
//! look games up in the almanac by itself (consent.rs). Nothing goes out
//! before the player has gone on from it.

use super::draw;
use super::glide_box::QuestionLine;
use super::rooms::wrap;
use super::{ConfigUi, Host, Target, UiKey};
use crate::consent::{Answer, Question, STARTS_ON};
use crate::video::Frame;

/// A line of the box that the player selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Versions,
    Lookups,
    GoOn,
}

pub(super) struct ConsentBox {
    answer: Answer,
    row: usize,
}

impl ConsentBox {
    fn rows(&self) -> Vec<Row> {
        let versions = self.answer.versions.map(|_| Row::Versions);
        let lookups = self.answer.lookups.map(|_| Row::Lookups);
        versions
            .into_iter()
            .chain(lookups)
            .chain([Row::GoOn])
            .collect()
    }
}

impl ConfigUi {
    /// Ask the `question`. The window is open.
    pub fn show_consent(&mut self, question: Question) {
        self.help = None;
        self.status = None;
        let answer = Answer {
            versions: question.versions.then_some(STARTS_ON),
            lookups: question.lookups.then_some(STARTS_ON),
        };
        self.consent_box = Some(ConsentBox { answer, row: 0 });
    }

    /// Whether the box shows.
    pub fn asks_consent(&self) -> bool {
        self.consent_box.is_some()
    }

    pub(super) fn consent_box_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(shown) = &mut self.consent_box else {
            return;
        };
        let rows = shown.rows();
        let answer = match (key, rows[shown.row]) {
            (UiKey::Esc, _) => None,
            (UiKey::Enter, Row::GoOn) => Some(shown.answer),
            (UiKey::Enter | UiKey::Char(' ') | UiKey::Left | UiKey::Right, row) => {
                let line = match row {
                    Row::Versions => &mut shown.answer.versions,
                    Row::Lookups => &mut shown.answer.lookups,
                    Row::GoOn => return,
                };
                *line = line.map(|on| !on);
                return;
            }
            _ => {
                if let Some(row) = Self::navigate(key, shown.row, rows.len(), rows.len()) {
                    shown.row = row;
                }
                return;
            }
        };
        host.consent_answer(answer);
        self.close();
    }

    pub(super) fn consent_box_clicked(&mut self, target: Target, host: &mut dyn Host) {
        match (target, &mut self.consent_box) {
            (Target::Row(row), Some(shown)) if row < shown.rows().len() => {
                shown.row = row;
                self.consent_box_key(UiKey::Enter, host);
            }
            (Target::Key(key), _) => self.consent_box_key(key, host),
            _ => {}
        }
    }

    pub(super) fn draw_consent_box(&mut self, frame: &mut Frame) {
        let cols = Self::question_cols(frame);
        let (Some(shown), Some(cols)) = (&self.consent_box, cols) else {
            self.hits.clear();
            self.layout = None;
            return;
        };
        let width = cols - 6;
        // What each line sends goes where the picture is too small for it.
        let lines = |sends: bool| -> Vec<QuestionLine> {
            let mut lines: Vec<QuestionLine> = Vec::new();
            let mut add = |text: &str, color, target: Option<Target>| {
                lines.extend(
                    wrap(text, width, 99)
                        .into_iter()
                        .map(|line| (line, color, target)),
                );
            };
            add("May Rust-DOS go online by itself?", draw::BRIGHT, None);
            for (i, row) in shown.rows().into_iter().enumerate() {
                let (text, on, sent) = match row {
                    Row::Versions => (
                        "Check for new versions",
                        shown.answer.versions,
                        "At each start. Sends the version you have to rust-dos.com.",
                    ),
                    Row::Lookups => (
                        "Look up games' settings in the Almanac",
                        shown.answer.lookups,
                        "Sends the game file's name, size and checksums to \
                         almanac.rust-dos.com, then reads the game's page.",
                    ),
                    Row::GoOn => ("Go on", None, ""),
                };
                let mark = match on {
                    Some(true) => "[x] ",
                    Some(false) => "[ ] ",
                    None => "",
                };
                let row = Some(Target::Row(i));
                add(&format!("{mark}{text}"), draw::BRIGHT, row);
                if sends && !sent.is_empty() {
                    add(sent, draw::TEXT, None);
                }
            }
            add("Enter: change or go on", draw::KEY, None);
            add(
                "Esc: ask me later",
                draw::KEY,
                Some(Target::Key(UiKey::Esc)),
            );
            lines
        };
        let full = lines(true);
        let fits = Self::question_fits(frame, &full);
        let lines = if fits { full } else { lines(false) };
        let row = shown.row;
        self.draw_question(frame, cols, &lines, row);
    }
}
