//! The Games page's *Restore known-good settings* row, shown while the
//! configuration in use (the game's profile while one plays) no longer
//! has the settings its metadata says it was validated with
//! (known_good.rs): Enter lists the differences and asks, and Enter
//! again puts the settings back into the file and the machine.

use super::draw::{self, Grid};
use super::rooms::wrap;
use super::{ConfigUi, Host, UiKey};
use crate::known_good::Check;

impl ConfigUi {
    /// The row's place on the Games page, while there is something to
    /// restore: after *+ New game* and the rows that import and install.
    pub(super) fn restore_row(&self) -> Option<usize> {
        matches!(self.known_good, Some((_, Check::Differs(_))))
            .then(|| {
                self.games.len()
                    + 1
                    + self.frontend.host_files as usize
                    + 2 * self.disc_games as usize
            })
    }

    /// The row's text.
    pub(super) fn restore_label(&self) -> String {
        match &self.known_good {
            Some((_, Check::Differs(list))) => {
                format!("Restore known-good settings ({} changed)...", list.len())
            }
            _ => String::new(),
        }
    }

    /// The answer to the question: Enter restores, anything else
    /// doesn't.
    pub(super) fn known_good_confirm_key(&mut self, key: UiKey, host: &mut dyn Host) {
        self.confirm_known_good = false;
        if key != UiKey::Enter {
            self.status = None;
            return;
        }
        match host.restore_known_good(&self.settings) {
            Ok((settings, note)) => {
                self.settings = settings;
                self.memory_mb = self.settings.memory_mb();
                match host.apply(&self.settings) {
                    Err(problem) => self.error(problem),
                    Ok(_) => self.info(note),
                }
            }
            Err(e) => self.error(e),
        }
        self.known_good = host.known_good();
        self.row = self.row.min(self.row_count().saturating_sub(1));
    }

    /// The question, over the page: what differs, and what restoring
    /// does.
    pub(super) fn draw_known_good_question(&self, g: &mut Grid, content: std::ops::Range<usize>) {
        let Some((revision, Check::Differs(list))) = &self.known_good else {
            return;
        };
        let width = g.cols.saturating_sub(6).min(76);
        let by_hand = crate::known_good::by_hand(list);
        let mut paragraphs = vec![(
            format!("Restore the settings revision {revision} was validated with?"),
            draw::BRIGHT,
        )];
        paragraphs.push((
            "The configuration has changed since. These settings differ:".to_string(),
            draw::TEXT,
        ));
        let mut row = content.start + 1;
        let mut lines: Vec<(String, draw::Rgb)> = Vec::new();
        for (text, color) in paragraphs {
            lines.extend(
                wrap(&text, width, usize::MAX)
                    .into_iter()
                    .map(|l| (l, color)),
            );
            lines.push((String::new(), color));
        }
        for difference in list {
            let color = if by_hand.contains(&difference) {
                draw::DIM
            } else {
                draw::NOTE
            };
            lines.push((format!("  {}", difference.describe()), color));
        }
        lines.push((String::new(), draw::TEXT));
        let mut after = String::from(
            "Restoring writes the known-good values into the configuration file, \
             keeping its comments and the settings that are yours, such as the \
             window, volumes and hotkeys.",
        );
        if !by_hand.is_empty() {
            after.push_str(" The dimmed ones (drives and launch lines) are changed by hand.");
        }
        lines.extend(
            wrap(&after, width, usize::MAX)
                .into_iter()
                .map(|l| (l, draw::TEXT)),
        );
        lines.push((String::new(), draw::TEXT));
        lines.push((
            "Enter restores them, Esc keeps them.".to_string(),
            draw::GOOD,
        ));
        for (line, color) in lines {
            if row >= content.end {
                return;
            }
            g.text_to(3, row, &line, color, g.cols - 2);
            row += 1;
        }
    }
}
