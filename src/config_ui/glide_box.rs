//! The box over the picture when a DOS program opens a GLIDE2X.OVL made
//! for another 3dfx board than the machine's (`voodoo::overlay`): what is
//! wrong, and which file the program gets. The program waits for it, so
//! the box stays until one is chosen.

use super::draw::{self, Grid, Layout};
use super::rooms::wrap;
use super::{ConfigUi, Hit, Host, Target, UiKey};
use crate::video::Frame;
use crate::voodoo::overlay::{GlideFile, Question};

/// What the box shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The two choices.
    Choose,
    /// The question before the card's file is downloaded.
    AskDownload,
    Downloading,
}

/// A line of a question with its color, and the choice it belongs to or
/// the key a click on it presses.
pub(super) type QuestionLine = (String, draw::Rgb, Option<Target>);

pub(super) struct GlideBox {
    question: Question,
    phase: Phase,
    row: usize,
    /// Why the choice before didn't work.
    error: Option<String>,
}

impl ConfigUi {
    /// Ask which overlay the program gets. The window is open.
    pub fn show_glide_question(&mut self, question: &Question) {
        self.help = None;
        self.status = None;
        self.glide_box = Some(GlideBox {
            question: question.clone(),
            phase: Phase::Choose,
            row: 0,
            error: None,
        });
    }

    /// Whether the box shows.
    pub fn asks_glide_file(&self) -> bool {
        self.glide_box.is_some()
    }

    /// What the box says went wrong.
    #[cfg(all(test, not(feature = "downloads")))]
    pub(super) fn glide_box_error(&self) -> Option<&str> {
        self.glide_box.as_ref()?.error.as_deref()
    }

    pub(super) fn glide_box_key(&mut self, key: UiKey, host: &mut dyn Host) {
        let Some(asked) = &mut self.glide_box else {
            return;
        };
        match (asked.phase, key) {
            (Phase::Choose, UiKey::Enter) => {
                asked.error = None;
                if asked.row == 1 {
                    self.glide_answer(GlideFile::Game, host);
                } else if asked.question.there {
                    self.glide_answer(GlideFile::Card, host);
                } else if !crate::DOWNLOADS {
                    // The player may have put it there with the box open.
                    match asked.question.wanted.put_in_place() {
                        Ok(()) => self.glide_answer(GlideFile::Card, host),
                        Err(e) => asked.error = Some(e),
                    }
                } else if self.glide_download.is_some() {
                    asked.phase = Phase::Downloading;
                } else {
                    asked.phase = Phase::AskDownload;
                }
            }
            (Phase::Choose, _) => {
                if let Some(row) = Self::navigate(key, asked.row, 2, 2) {
                    asked.row = row;
                }
            }
            (Phase::AskDownload, UiKey::Enter) => {
                let wanted = asked.question.wanted;
                asked.phase = Phase::Downloading;
                if self.glide_download.is_none()
                    && let Err(e) = self.start_glide_download(wanted)
                {
                    self.glide_download_failed(e);
                }
            }
            // The download goes on.
            (Phase::AskDownload | Phase::Downloading, UiKey::Esc) => asked.phase = Phase::Choose,
            _ => {}
        }
    }

    /// The download has ended: whether there is a box to tell.
    pub(super) fn glide_box_download(
        &mut self,
        result: &Result<std::path::PathBuf, String>,
        host: &mut dyn Host,
    ) -> bool {
        let Some(asked) = &mut self.glide_box else {
            return false;
        };
        match result {
            Ok(_) if asked.phase == Phase::Downloading => {
                self.glide_answer(GlideFile::Card, host);
            }
            // The player went back to the choice.
            Ok(_) => {
                asked.question.there = true;
                asked.phase = Phase::Choose;
            }
            Err(e) => self.glide_download_failed(e.clone()),
        }
        true
    }

    fn glide_download_failed(&mut self, error: String) {
        if let Some(asked) = &mut self.glide_box {
            asked.phase = Phase::Choose;
            asked.error = Some(error);
        }
    }

    /// The program goes on with the file chosen.
    fn glide_answer(&mut self, file: GlideFile, host: &mut dyn Host) {
        let kept = host.glide_answer(file);
        self.close();
        self.notice = match kept {
            Ok(true) => Some(
                "Kept for this game\nTo change it: Another card's GLIDE2X.OVL in its settings"
                    .to_string(),
            ),
            Ok(false) => None,
            Err(e) => Some(format!(
                "The choice wasn't saved to the game's profile: {e}"
            )),
        };
    }

    pub(super) fn draw_glide_box(&mut self, frame: &mut Frame) {
        let Some(asked) = &self.glide_box else {
            return;
        };
        let (width, height) = (frame.width as usize, frame.height as usize);
        let cell_h = if height >= 300 { 16 } else { 8 };
        let cols = (width / 8).saturating_sub(2).min(66);
        let most = (height / cell_h).saturating_sub(4);
        self.hits.clear();
        self.layout = None;
        if cols < 20 || most < 8 {
            return;
        }
        let mut lines: Vec<QuestionLine> = Vec::new();
        let mut add = |text: &str, color, target: Option<Target>| {
            for line in wrap(text, cols - 6, most) {
                lines.push((line, color, target));
            }
        };
        let (found, wanted) = (asked.question.found, asked.question.wanted);
        match asked.phase {
            Phase::Choose => {
                add(
                    "This game's 3dfx file is for another card",
                    draw::BRIGHT,
                    None,
                );
                add(
                    &format!(
                        "{} is for the {}, and this PC has a {}. The game won't find the card \
                         and will probably crash.",
                        asked.question.path,
                        found.board(),
                        wanted.board()
                    ),
                    draw::TEXT,
                    None,
                );
                if let Some(error) = &asked.error {
                    add(error, draw::ERROR, None);
                }
                let card = format!(
                    "Use the {}'s file (your game's files don't change)",
                    wanted.board()
                );
                add(&card, draw::BRIGHT, Some(Target::Row(0)));
                add(
                    "Go on with the game's file",
                    draw::BRIGHT,
                    Some(Target::Row(1)),
                );
                add("Up/Down: select   Enter: choose", draw::KEY, None);
                // pad.rs gives the window these keys.
                add(
                    "Or click on one, or use a gamepad's D-pad and right button",
                    draw::KEY,
                    None,
                );
            }
            Phase::AskDownload => {
                let title = format!("Download 3dfx's file for the {}?", wanted.board());
                add(&title, draw::BRIGHT, None);
                add(
                    &format!(
                        "rust-dos can fetch 3dfx's last {} as the Internet Archive keeps it ({}), \
                         and keep only its GLIDE2X.OVL, checked against the known file, in its \
                         configuration directory.",
                        wanted.driver, wanted.source
                    ),
                    draw::TEXT,
                    None,
                );
                add(
                    "Download it only if you have the right to use it, for instance because you \
                     own a 3dfx board.",
                    draw::TEXT,
                    None,
                );
                add(
                    "Enter: download it",
                    draw::KEY,
                    Some(Target::Key(UiKey::Enter)),
                );
                add("Esc: back", draw::KEY, Some(Target::Key(UiKey::Esc)));
            }
            Phase::Downloading => {
                let text = format!("Downloading 3dfx's {}...", wanted.driver);
                add(&text, draw::BRIGHT, None);
                add("Esc: back", draw::KEY, Some(Target::Key(UiKey::Esc)));
            }
        }
        let row = asked.row;
        self.draw_question(frame, cols, &lines, row);
    }

    /// The columns of a question's box over the picture, None where the
    /// picture has no room for one.
    pub(super) fn question_cols(frame: &Frame) -> Option<usize> {
        let cols = (frame.width as usize / 8).saturating_sub(2).min(66);
        (cols >= 20 && Self::question_rows(frame) >= 12).then_some(cols)
    }

    /// The rows of text that the picture has.
    fn question_rows(frame: &Frame) -> usize {
        let height = frame.height as usize;
        height / if height >= 300 { 16 } else { 8 }
    }

    /// The row of each of `lines`, and the rows of the box: a blank line
    /// where the color changes, and around the text.
    fn question_places(lines: &[QuestionLine]) -> (Vec<usize>, usize) {
        let mut rows = 1;
        let mut placed = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 && lines[i - 1].1 != line.1 {
                rows += 1;
            }
            placed.push(rows);
            rows += 1;
        }
        (placed, rows + 1)
    }

    /// Whether the picture has room for a box of all `lines`.
    pub(super) fn question_fits(frame: &Frame, lines: &[QuestionLine]) -> bool {
        Self::question_places(lines).1 <= Self::question_rows(frame)
    }

    /// The rows that the picture has left with a box of `lines`.
    pub(super) fn question_spare(frame: &Frame, lines: &[QuestionLine]) -> usize {
        Self::question_rows(frame).saturating_sub(Self::question_places(lines).1)
    }

    /// Draw a question's `lines` in a box of `cols` columns, with the
    /// choice `selected`.
    pub(super) fn draw_question(
        &mut self,
        frame: &mut Frame,
        cols: usize,
        lines: &[QuestionLine],
        selected: usize,
    ) {
        self.hits.clear();
        let (width, height) = (frame.width as usize, frame.height as usize);
        let cell_h = if height >= 300 { 16 } else { 8 };
        let (placed, rows) = Self::question_places(lines);
        let rows = rows.min(height / cell_h);
        let layout = Layout {
            x: (width - cols * 8) / 2,
            y: (height - rows * cell_h) / 2,
            cell_h,
            cols,
            rows,
        };
        let mut g = Grid::new(cols, rows);
        g.line(0, 0xC9, 0xCD, 0xBB, draw::BORDER);
        for row in 1..rows - 1 {
            g.char(0, row, 0xBA, draw::BORDER);
            g.char(cols - 1, row, 0xBA, draw::BORDER);
        }
        g.line(rows - 1, 0xC8, 0xCD, 0xBC, draw::BORDER);
        for ((text, color, target), row) in lines.iter().zip(placed) {
            if row + 1 >= rows {
                break;
            }
            if let Some(target) = target {
                if matches!(target, Target::Row(i) if *i == selected) {
                    g.background(1, row, cols - 2, draw::SELECT);
                }
                self.hits.push(Hit {
                    row,
                    col: 1,
                    width: cols - 2,
                    target: *target,
                });
            }
            g.text_to(3, row, text, *color, cols - 2);
        }
        draw::render(&g, &layout, frame);
        self.layout = Some(layout);
    }

    /// A click on the box: a choice, or a key it names.
    pub(super) fn glide_box_clicked(&mut self, target: Target, host: &mut dyn Host) {
        match target {
            Target::Row(i) => {
                if let Some(asked) = &mut self.glide_box {
                    asked.row = i;
                }
                self.glide_box_key(UiKey::Enter, host);
            }
            Target::Key(key) => self.glide_box_key(key, host),
            _ => {}
        }
    }
}
