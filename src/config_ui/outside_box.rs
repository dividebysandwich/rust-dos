//! The box that asks whether a game may use the drives of its
//! configuration that lie outside its own folder (`outside_drives`). Only
//! the player's keys and clicks reach it, not a program's.

use super::draw;
use super::glide_box::QuestionLine;
use super::rooms::wrap;
use super::{ConfigUi, Host, Target, UiKey};
use crate::outside_drives::OutsideDrives;
use crate::video::Frame;

pub(super) struct OutsideBox {
    asked: OutsideDrives,
    /// Whether the game starts after the answer.
    launch: bool,
    row: usize,
    /// The first line of the list that shows, and the last picture's lines
    /// of it.
    top: usize,
    page: usize,
    /// Whether the list has been on the screen to its end: only then can
    /// the drives be allowed.
    read: bool,
}

impl ConfigUi {
    /// Ask about the drives. The window is open.
    pub fn show_outside_drives(&mut self, asked: OutsideDrives, launch: bool) {
        self.help = None;
        self.status = None;
        self.outside_box = Some(OutsideBox {
            asked,
            launch,
            row: 0,
            top: 0,
            page: 0,
            read: false,
        });
    }

    /// Whether the box shows.
    pub fn asks_outside_drives(&self) -> bool {
        self.outside_box.is_some()
    }

    /// Ask before starting the game `id`, if it can't start without a
    /// drive that was left out: whether it does.
    pub(super) fn asks_for_needed_drive(&mut self, id: &str, host: &dyn Host) -> bool {
        let Some(asked) = host.outside_drives(id).filter(|a| a.needed().is_some()) else {
            return false;
        };
        self.show_outside_drives(asked, true);
        true
    }

    pub(super) fn outside_box_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(shown) = &mut self.outside_box else {
            return;
        };
        match key {
            UiKey::Enter => {
                let allow = shown.row == 1 && shown.read;
                self.outside_answer(allow, host);
            }
            UiKey::Esc => self.outside_answer(false, host),
            // The list first, then the choices under it.
            UiKey::Down | UiKey::PageDown if !shown.read => shown.top += shown.page.max(1),
            UiKey::PageDown => shown.top += shown.page,
            UiKey::PageUp => shown.top = shown.top.saturating_sub(shown.page),
            UiKey::Up if shown.row == 0 => shown.top = shown.top.saturating_sub(shown.page),
            _ => {
                let rows = 1 + shown.read as usize;
                if let Some(row) = Self::navigate(key, shown.row, rows, rows) {
                    shown.row = row;
                }
            }
        }
    }

    fn outside_answer(&mut self, allow: bool, host: &mut dyn Host) {
        let Some(OutsideBox { asked, launch, .. }) = self.outside_box.take() else {
            return;
        };
        if allow && let Err(e) = host.allow_drives(&asked) {
            return self.error(e);
        }
        if !allow && let Some(needed) = asked.needed() {
            return self.error(format!(
                "{} doesn't start without {needed} (starting it asks again)",
                asked.name
            ));
        }
        match (launch, allow) {
            (true, _) => self.launch_selected(&asked.id, host),
            (_, true) => self.info(format!(
                "{} may use its drives: Enter launches it",
                asked.name
            )),
            _ => self.info(format!(
                "{} goes without them: Enter launches it",
                asked.name
            )),
        }
    }

    pub(super) fn draw_outside_box(&mut self, frame: &mut Frame) {
        let cols = Self::question_cols(frame);
        let (Some(shown), Some(cols)) = (&mut self.outside_box, cols) else {
            self.hits.clear();
            self.layout = None;
            return;
        };
        let width = cols - 6;
        let name: String = shown.asked.name.chars().take(40).collect();
        let list: Vec<QuestionLine> = drive_lines(&shown.asked, width);
        let texts = |texts: &[(&str, draw::Rgb, Option<Target>)]| -> Vec<QuestionLine> {
            let line = |&(text, color, target): &(&str, draw::Rgb, Option<Target>)| {
                wrap(text, width, 99)
                    .into_iter()
                    .map(move |line| (line, color, target))
            };
            texts.iter().flat_map(line).collect()
        };
        let head = texts(&[
            (
                "This game wants folders outside its own",
                draw::BRIGHT,
                None,
            ),
            (
                &format!("The configuration of \"{name}\":"),
                draw::DIM,
                None,
            ),
        ]);
        let leave = ("Leave them out", draw::BRIGHT, Some(Target::Row(0)));
        let choices = texts(&[
            leave,
            (
                "Allow them: I trust this game",
                draw::BRIGHT,
                Some(Target::Row(1)),
            ),
            (
                "Up/Down: select   PgUp/PgDn: list   Enter: choose",
                draw::KEY,
                None,
            ),
        ]);
        let more = texts(&[
            leave,
            (
                "The list goes on. Down: more",
                draw::KEY,
                Some(Target::Key(UiKey::Down)),
            ),
        ]);
        // As many lines of the list as the picture has room for.
        let fixed = [&head[..], &list[..1], &choices[..]].concat();
        shown.page = 1 + Self::question_spare(frame, &fixed);
        shown.top = shown.top.min(list.len().saturating_sub(shown.page));
        let end = (shown.top + shown.page).min(list.len());
        shown.read |= end == list.len();
        let foot = if shown.read { &choices } else { &more };
        let lines = [&head[..], &list[shown.top..end], &foot[..]].concat();
        let row = shown.row;
        self.draw_question(frame, cols, &lines, row);
    }

    /// A click on the box's choices.
    pub(super) fn outside_box_clicked(&mut self, target: Target, host: &mut dyn Host) {
        match (target, &mut self.outside_box) {
            (Target::Row(row), Some(shown)) => {
                shown.row = row;
                self.outside_box_key(UiKey::Enter, host);
            }
            (Target::Key(key), _) => self.outside_box_key(key, host),
            _ => {}
        }
    }
}

/// Each drive, whether the game may write there, and its paths in full, in
/// lines of `width`. They are cut anywhere, so that spaces in them stay.
fn drive_lines(asked: &OutsideDrives, width: usize) -> Vec<QuestionLine> {
    let mut lines = Vec::new();
    for drive in &asked.drives {
        lines.push(format!("{} {}:", drive.name, drive.access()));
        for path in &drive.paths {
            let chars: Vec<char> = path.chars().collect();
            let pieces = chars
                .chunks(width - 2)
                .map(|piece| piece.iter().collect::<String>());
            lines.extend(pieces.map(|piece| format!("  {piece}")));
        }
    }
    lines
        .into_iter()
        .map(|line| (line, draw::TEXT, None))
        .collect()
}
