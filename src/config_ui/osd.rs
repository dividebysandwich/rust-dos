//! The on-screen message: a line at the top of the picture for what the
//! hotkeys did ("Paused", "CPU speed 20000", "Sound off"), drawn like the
//! settings window over the picture. A message lasts a moment; one that
//! stays, such as "Paused", shows until it is cleared, under the passing
//! ones.
//!
//! Notifications, such as an achievement unlocked, are two lines at the
//! bottom, one after another; and the values of the leaderboards being
//! attempted show in the bottom right corner. The badge of a known-good
//! configuration (badge.rs) shows at the top, the messages under it.

use super::badge::Badge;
use super::draw::{self, Grid, Layout};
use super::rooms::wrap;
use crate::video::Frame;
use web_time::{Duration, Instant};

/// How long a passing message shows.
const SHOWN: Duration = Duration::from_millis(2000);
/// How long a notification shows, and a big one.
const NOTIFIED: Duration = Duration::from_millis(3500);
const NOTIFIED_BIG: Duration = Duration::from_millis(6000);
/// The longest that a notification shows, however long its text is.
const NOTIFIED_MOST: Duration = Duration::from_millis(20_000);
/// The most lines of a notification's details.
const NOTICE_LINES: usize = 12;
/// How long a remark shows, not counting the time something covers it.
const REMARKED: Duration = Duration::from_millis(10_000);

/// A message that has a time of its own to show, which stops while
/// something covers it. A frame drawn without messages (`pass`) counts.
struct Remark {
    text: String,
    left: Duration,
    /// When it was last seen to show, or None while it doesn't.
    seen: Option<Instant>,
}

#[derive(Default)]
pub struct Osd {
    /// What the emulator is busy with, over the other messages, until
    /// `set_busy` takes it away.
    busy: Option<String>,
    /// A message that shows until `clear_lasting`.
    lasting: Option<String>,
    /// A message that shows until the next key (`key_pressed`).
    until_key: Option<String>,
    /// What may help with what the program shows, under the others, for
    /// as long as `set_hint` gives it.
    hint: Option<String>,
    /// A message under all the others (`remark`), and whether it is held
    /// back (`hold_remark`).
    remark: Option<Remark>,
    remark_held: bool,
    /// A message that shows until the time.
    passing: Option<(String, Instant)>,
    /// Messages to pass, each after the one before, and whether the one
    /// passing is one of them (`show_next`).
    next: std::collections::VecDeque<String>,
    passing_next: bool,
    /// Notifications waiting, and the one showing until its time.
    queued: std::collections::VecDeque<(String, String, bool)>,
    notice: Option<(String, String, Instant)>,
    /// What shows in the bottom right corner.
    corner: Vec<String>,
    badge: Option<Badge>,
}

impl Osd {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether nothing shows (or is about to).
    pub fn is_empty(&self) -> bool {
        self.busy.is_none()
            && self.lasting.is_none()
            && self.until_key.is_none()
            && self.hint.is_none()
            && self.remark.is_none()
            && self.passing.is_none()
            && self.next.is_empty()
            && self.queued.is_empty()
            && self.notice.is_none()
            && self.corner.is_empty()
            && self.badge.is_none()
    }

    /// Show `text` for a moment.
    pub fn show(&mut self, text: impl Into<String>) {
        self.show_at(text, Instant::now());
    }

    /// Show `text` for a moment once the messages given to `show_next`
    /// before it have had theirs, so that each of several in a row is
    /// read. Another message passing gives way to it at once, as to
    /// `show`.
    pub fn show_next(&mut self, text: impl Into<String>) {
        self.show_next_at(text, Instant::now());
    }

    fn show_next_at(&mut self, text: impl Into<String>, now: Instant) {
        let waiting = self.passing_next
            && self.passing.as_ref().is_some_and(|(_, until)| now < *until);
        if waiting || !self.next.is_empty() {
            self.next.push_back(text.into());
        } else {
            self.show_at(text, now);
            self.passing_next = true;
        }
    }

    fn show_at(&mut self, text: impl Into<String>, now: Instant) {
        self.passing = Some((text.into(), now + SHOWN));
        self.passing_next = false;
    }

    /// Show `text` until `clear_lasting`.
    pub fn show_lasting(&mut self, text: impl Into<String>) {
        self.lasting = Some(text.into());
    }

    /// Show `text` until the player presses a key or a button.
    pub fn show_until_key(&mut self, text: impl Into<String>) {
        self.until_key = Some(text.into());
    }

    /// The player pressed a key or a button.
    pub fn key_pressed(&mut self) {
        self.until_key = None;
    }

    pub fn clear_lasting(&mut self) {
        self.lasting = None;
    }

    /// Show `text` while no other message does, until the next call.
    pub fn set_hint(&mut self, text: Option<String>) {
        self.hint = text;
    }

    /// Show `text` for ten seconds in all, not counting the time another
    /// message is in its place or it is held back.
    pub fn remark(&mut self, text: impl Into<String>) {
        self.remark = Some(Remark { text: text.into(), left: REMARKED, seen: None });
    }

    /// Take the remark away, if there is one.
    pub fn clear_remark(&mut self) {
        self.remark = None;
    }

    /// Hold the remark back while `held`, for what it would cover.
    pub fn hold_remark(&mut self, held: bool) {
        self.remark_held = held;
    }

    /// Let the remark's time go by up to `now`, if it shows.
    fn pass_remark(&mut self, now: Instant) {
        let covered = self.busy.is_some()
            || self.passing.is_some()
            || self.lasting.is_some()
            || self.until_key.is_some()
            || self.hint.is_some()
            || self.remark_held;
        let Some(remark) = self.remark.as_mut() else { return };
        if let Some(seen) = remark.seen {
            remark.left = remark.left.saturating_sub(now.saturating_duration_since(seen));
        }
        remark.seen = (!covered).then_some(now);
        if remark.left.is_zero() {
            self.remark = None;
        }
    }

    /// Show `text` over every other message until the next call, which
    /// takes it away with None: what the emulator is busy with, such as
    /// "Saving, please wait". A passing message doesn't hide it, and the
    /// lasting one ("Paused"), which may be set or cleared meanwhile,
    /// shows again after it.
    pub fn set_busy(&mut self, text: Option<String>) {
        self.busy = text;
    }

    /// A notification: `title` over `detail`, shown longer if `big`.
    pub fn notify(&mut self, title: impl Into<String>, detail: impl Into<String>, big: bool) {
        self.queued.push_back((title.into(), detail.into(), big));
    }

    /// Show the badge of a known-good configuration, a title and the line
    /// under it, or with None take away the one that shows.
    pub fn set_badge(&mut self, notice: Option<(String, String)>) {
        self.badge = notice.map(|(title, detail)| Badge::new(title, detail));
    }

    /// Whether the badge shows. It fades in and out and has a shadow, so
    /// it needs the picture under it in memory, a 3D card's too.
    pub fn badge_shown(&self) -> bool {
        self.badge.is_some()
    }

    /// The lines of the bottom right corner (leaderboard values).
    pub fn set_corner(&mut self, lines: Vec<String>) {
        self.corner = lines;
    }

    /// The notification to show at `now`, if any.
    fn notice_at(&mut self, now: Instant) -> Option<(&str, &str)> {
        if self.notice.as_ref().is_some_and(|(_, _, until)| now >= *until) {
            self.notice = None;
        }
        if self.notice.is_none()
            && let Some((title, detail, big)) = self.queued.pop_front()
        {
            // Long enough to be read.
            let letters = title.chars().count() + detail.chars().count();
            let read = Duration::from_millis(50 * letters as u64).min(NOTIFIED_MOST);
            let shown = if big { NOTIFIED_BIG } else { NOTIFIED };
            self.notice = Some((title, detail, now + shown.max(read)));
        }
        self.notice.as_ref().map(|(t, d, _)| (t.as_str(), d.as_str()))
    }

    /// The message to show at `now`, if any.
    fn text_at(&mut self, now: Instant) -> Option<&str> {
        // The messages to pass wait their turn under it.
        if self.busy.is_some() {
            self.pass_remark(now);
            return self.busy.as_deref();
        }
        if self.passing.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.passing = None;
        }
        if self.passing.is_none()
            && let Some(text) = self.next.pop_front()
        {
            self.passing = Some((text, now + SHOWN));
            self.passing_next = true;
        }
        self.pass_remark(now);
        self.passing
            .as_ref()
            .map(|(text, _)| text.as_str())
            .or(self.until_key.as_deref())
            .or(self.lasting.as_deref())
            .or(self.hint.as_deref())
            .or(self.remark.as_ref().filter(|_| !self.remark_held).map(|r| r.text.as_str()))
    }

    /// Let the messages' time go by for a frame that is shown without
    /// them: `draw` is what ends them otherwise.
    pub fn pass(&mut self) {
        self.pass_at(Instant::now());
    }

    fn pass_at(&mut self, now: Instant) {
        self.notice_at(now);
        self.text_at(now);
    }

    /// Draw the message, if there is one, over `frame`.
    pub fn draw(&mut self, frame: &mut Frame) {
        self.draw_at(frame, Instant::now());
    }

    fn draw_at(&mut self, frame: &mut Frame, now: Instant) {
        self.draw_notice(frame, now);
        self.draw_corner(frame);
        let below = self.badge.as_mut().and_then(|badge| badge.draw(frame, now));
        if below.is_none() {
            self.badge = None;
        }
        let Some(text) = self.text_at(now) else { return };
        // A message of several lines (rewind's, with the keys that step)
        // shows them under each other, the first bright. A line too long
        // for the picture goes on under itself.
        let (width, height) = (frame.width as usize, frame.height as usize);
        if width / 8 < 3 {
            return;
        }
        let cell_h = if height >= 300 { 16 } else { 8 };
        let most = (height / cell_h).max(1);
        let mut lines = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let color = if i == 0 { draw::BRIGHT } else { draw::TEXT };
            let parts = wrap(line, width / 8 - 2, most);
            lines.extend(parts.into_iter().map(|part| (part, color)));
        }
        let longest = lines.iter().map(|(line, _)| line.chars().count()).max().unwrap_or(0);
        if longest == 0 {
            return;
        }
        let (cols, rows) = (longest + 2, lines.len().min(most));
        let layout = Layout { x: (width - cols * 8) / 2, y: below.unwrap_or(0) + cell_h / 2, cell_h, cols, rows };
        let mut grid = Grid::new(cols, rows);
        for (row, (line, color)) in lines.iter().take(rows).enumerate() {
            grid.text_to(1, row, line, *color, cols - 1);
        }
        draw::render(&grid, &layout, frame);
    }

    fn draw_notice(&mut self, frame: &mut Frame, now: Instant) {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let Some((title, detail)) = self.notice_at(now) else { return };
        let cell_h = if height >= 300 { 16 } else { 8 };
        if width / 8 < 5 {
            return;
        }
        // A line too long for the picture goes on under itself.
        let mut lines = Vec::new();
        // The details may name a folder of the host's, and what to do with
        // it after that, or where to report a game that runs badly: up to
        // twelve lines in a picture 320 pixels wide.
        for (text, color, most) in [(title, draw::KEY, 3), (detail, draw::TEXT, NOTICE_LINES)] {
            let parts = wrap(text, width / 8 - 4, most);
            lines.extend(parts.into_iter().map(|part| (part, color)));
        }
        let rows = lines.len();
        if rows == 0 || height < cell_h * (rows + 2) {
            return;
        }
        let longest = lines.iter().map(|(line, _)| line.chars().count()).max().unwrap_or(0);
        let cols = longest + 4;
        let y = height - cell_h * (rows * 2 + 3) / 2;
        let layout = Layout { x: (width - cols * 8) / 2, y, cell_h, cols, rows };
        let mut grid = Grid::new(cols, rows);
        for (row, (line, color)) in lines.iter().enumerate() {
            grid.text_to(2, row, line, *color, cols - 1);
        }
        draw::render(&grid, &layout, frame);
    }

    fn draw_corner(&mut self, frame: &mut Frame) {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let cell_h = if height >= 300 { 16 } else { 8 };
        for (i, line) in self.corner.iter().rev().enumerate() {
            let cols = (line.chars().count() + 2).min(width / 8);
            let y = height.saturating_sub(cell_h * (i + 1) + cell_h / 2);
            if cols < 3 || y < cell_h {
                break;
            }
            let layout = Layout { x: width - cols * 8 - 8, y, cell_h, cols, rows: 1 };
            let mut grid = Grid::new(cols, 1);
            grid.text_to(1, 0, line, draw::BRIGHT, cols - 1);
            draw::render(&grid, &layout, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(frame: &Frame) -> bool {
        frame.rgba.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|&b| b != 0))
    }

    #[test]
    fn a_hint_shows_under_the_other_messages_until_it_goes() {
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.set_hint(Some("More memory may help".to_string()));
        assert!(!osd.is_empty());
        osd.show_at("Sound off", start);
        assert_eq!(osd.text_at(start), Some("Sound off"));
        assert_eq!(osd.text_at(start + SHOWN), Some("More memory may help"));
        osd.set_hint(None);
        assert_eq!(osd.text_at(start + SHOWN), None);
        assert!(osd.is_empty());
    }

    /// The longest notice: in full, the address too, in a picture of 320 by
    /// 200, and for long enough to be read.
    #[test]
    fn the_warning_of_a_game_that_runs_badly_fits_a_small_picture() {
        let badly = crate::speedrange::RunsBadly {
            held: 100_000,
            minimum: 200_000,
            auto_helps: true,
            pace: 0.89,
            pictures: Some(59.0),
        };
        let (title, detail) = badly.told(true);
        let lines = wrap(&detail, 320 / 8 - 4, NOTICE_LINES);
        let letters = |text: &str| text.replace(char::is_whitespace, "");
        assert_eq!(letters(&lines.concat()), letters(&detail), "{lines:?}");
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.notify(title, detail, true);
        assert!(osd.notice_at(start).is_some());
        // Long enough to read all of it.
        assert!(osd.notice_at(start + Duration::from_secs(18)).is_some());
        assert!(osd.notice_at(start + Duration::from_secs(21)).is_none());
    }

    /// A remark's time stops while another message shows or it is held
    /// back, before it has shown and after.
    #[test]
    fn a_remark_has_its_time_without_the_others() {
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_lasting("Fast forward");
        osd.remark("The game uses more memory");
        assert_eq!(osd.text_at(start), Some("Fast forward"));
        let later = start + 3 * REMARKED;
        assert_eq!(osd.text_at(later), Some("Fast forward"));
        osd.clear_lasting();
        assert_eq!(osd.text_at(later), Some("The game uses more memory"));
        // Paused after 4 seconds, for long, and then in the settings.
        let paused = later + Duration::from_secs(4);
        osd.show_lasting("Paused");
        assert_eq!(osd.text_at(paused), Some("Paused"));
        let settings = paused + 3 * REMARKED;
        osd.clear_lasting();
        osd.hold_remark(true);
        assert_eq!(osd.text_at(settings), None);
        let again = settings + 3 * REMARKED;
        osd.hold_remark(false);
        assert_eq!(osd.text_at(again), Some("The game uses more memory"));
        let last = again + Duration::from_millis(5999);
        assert_eq!(osd.text_at(last), Some("The game uses more memory"));
        assert_eq!(osd.text_at(again + Duration::from_secs(6)), None);
        assert!(osd.is_empty());
    }

    #[test]
    fn a_message_shows_for_a_moment_over_the_lasting_one() {
        let mut osd = Osd::new();
        let start = Instant::now();
        let mut frame = Frame::new(640, 400);
        osd.draw_at(&mut frame, start);
        assert!(!lit(&frame), "nothing to show");

        osd.show_lasting("Paused");
        osd.show_at("CPU speed 20000", start);
        assert_eq!(osd.text_at(start), Some("CPU speed 20000"));
        assert_eq!(osd.text_at(start + SHOWN), Some("Paused"));
        osd.clear_lasting();
        assert_eq!(osd.text_at(start + SHOWN), None);

        osd.show_at("Sound off", start);
        osd.draw_at(&mut frame, start);
        assert!(lit(&frame));
        // At the top, centred.
        let row = |y: usize| {
            frame.rgba[y * 640 * 4..(y + 1) * 640 * 4]
                .as_chunks::<4>().0.iter()
                .any(|p| p[..3].iter().any(|&b| b != 0))
        };
        assert!(row(10) && !row(100));
        // Even on a tiny picture.
        osd.draw_at(&mut Frame::new(16, 8), start);
    }

    #[test]
    fn a_hint_stays_until_a_key() {
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_until_key("The game ended with an error");
        osd.show_at("Game has ended", start);
        assert_eq!(osd.text_at(start), Some("Game has ended"));
        let later = start + Duration::from_secs(600);
        assert_eq!(osd.text_at(later), Some("The game ended with an error"));
        osd.key_pressed();
        assert!(osd.text_at(later).is_none() && osd.is_empty());
    }

    #[test]
    fn messages_that_arent_drawn_end_too() {
        // A deterministic run hides them over a 3dfx card's picture. One
        // that never ended would show once the card's picture goes.
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_at("Sound off", start);
        osd.pass_at(start);
        assert!(!osd.is_empty());
        osd.pass_at(start + SHOWN);
        assert!(osd.is_empty());
    }

    // Rewind's message has the keys that step on lines under it: they
    // were drawn as one line, the line breaks as characters and the rest
    // cut at the picture's edge.
    #[test]
    fn a_message_of_three_lines_shows_three_rows() {
        let start = Instant::now();
        let lit_rows = |text: &str| {
            let mut osd = Osd::new();
            osd.show_lasting(text);
            let mut frame = Frame::new(320, 200);
            osd.draw_at(&mut frame, start);
            (0..200)
                .filter(|&y| {
                    frame.rgba[y * 320 * 4..(y + 1) * 320 * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[..3].iter().any(|&b| b != 0))
                })
                .count()
        };
        let one = lit_rows("Rewind -1.0 s");
        let three = lit_rows("Rewind -1.0 s\nLeft: back, Right: forward\nAny other key");
        assert!(one > 0 && one <= 10, "{} rows", one);
        assert!(three >= 3 * 8 - 2, "{} rows against {}", three, one);
        assert!(three <= 3 * 8 + 4, "{} rows", three);
        // A line too long for the picture goes on under itself: the size
        // that the hint about too little memory names was cut off.
        let two = lit_rows(&"word ".repeat(12));
        assert!((2 * 8 - 2..=2 * 8 + 4).contains(&two), "{} rows", two);
    }

    // The notice that a program ended for want of memory names the size to
    // pick at the end of its second line, which a narrow picture cut off.
    #[test]
    fn a_long_notification_goes_on_under_itself() {
        let top = |detail: &str| {
            let mut osd = Osd::new();
            osd.notify("Title", detail, true);
            let mut frame = Frame::new(320, 200);
            osd.draw_at(&mut frame, Instant::now());
            (0..200)
                .find(|&y| {
                    let row = &frame.rgba[y * 320 * 4..(y + 1) * 320 * 4];
                    row.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|&b| b != 0))
                })
                .expect("drawn")
        };
        assert_eq!(top("Short") - top(&"word ".repeat(12)), 8);
        // Five lines: the end of the message about the Ultrasound's
        // patches, which has a folder's path in the middle, was cut off.
        assert_eq!(top("Short") - top(&"word ".repeat(35)), 4 * 8);
    }

    #[test]
    fn a_busy_message_shows_over_a_passing_one_and_keeps_the_lasting_one() {
        // A save's "please wait" right after a slot hotkey's message, which
        // would hide it in the frame before the save; and a pause taken
        // off while the file is written isn't put back after it.
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_lasting("Paused");
        osd.show_at("Slot 2: empty", start);
        osd.set_busy(Some("Saving, please wait".into()));
        assert_eq!(osd.text_at(start), Some("Saving, please wait"));
        osd.clear_lasting();
        osd.set_busy(None);
        assert_eq!(osd.text_at(start), Some("Slot 2: empty"));
        assert_eq!(osd.text_at(start + SHOWN), None);
        // A pause taken meanwhile shows after it.
        osd.set_busy(Some("Saving, please wait".into()));
        osd.show_lasting("Paused");
        osd.set_busy(None);
        assert_eq!(osd.text_at(start + SHOWN), Some("Paused"));
        // Alone, it is drawn over a picture that stands still.
        let mut busy = Osd::new();
        busy.set_busy(Some("Loading, please wait".into()));
        assert!(!busy.is_empty());
    }

    #[test]
    fn a_message_shows_under_the_badge_until_it_is_gone() {
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.set_badge(Some(("Known-good configuration".into(), "Revision 1.0.0".into())));
        osd.draw_at(&mut Frame::new(640, 400), start);
        // Whether a message drawn at a time is in the top rows, and in
        // those under the badge. It is the wider of the two, so only its
        // panel is in column 40.
        let mut at = |ms: u64| {
            let now = start + Duration::from_millis(ms);
            osd.show_at("x".repeat(70), now);
            let mut frame = Frame::new(640, 400);
            osd.draw_at(&mut frame, now);
            let lit = |y: usize| frame.rgba[(y * 640 + 40) * 4..][..3] != [0, 0, 0];
            ((0..40).any(lit), (40..100).any(lit), osd.badge_shown())
        };
        assert_eq!(at(1000), (false, true, true));
        assert_eq!(at(4000), (true, false, false));
    }

    #[test]
    fn a_game_without_the_notice_takes_the_last_games_badge_away() {
        let mut osd = Osd::new();
        osd.set_badge(Some(("Known-good configuration".into(), "Revision 1.0.0".into())));
        assert!(osd.badge_shown() && !osd.is_empty());
        osd.set_badge(None);
        assert!(!osd.badge_shown() && osd.is_empty());
    }

    #[test]
    fn messages_shown_next_each_get_their_moment() {
        // Several drops at once: each message is read, none replaces
        // the one before.
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_next_at("D: has GAME.CUE", start);
        osd.show_next_at("Starting GAME.EXE from D:", start);
        assert_eq!(osd.text_at(start), Some("D: has GAME.CUE"));
        assert_eq!(osd.text_at(start + SHOWN), Some("Starting GAME.EXE from D:"));
        assert_eq!(osd.text_at(start + SHOWN * 2), None);
        assert!(osd.is_empty());
    }

    #[test]
    fn a_message_shown_next_replaces_another_passing_at_once() {
        // One drop onto the window shows at once, as before drops were
        // queued, rather than after "Mouse captured" or the like.
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.show_at("Mouse captured", start);
        osd.show_next_at("D: is GAME", start);
        assert_eq!(osd.text_at(start), Some("D: is GAME"));
        assert_eq!(osd.text_at(start + SHOWN), None);
    }

    #[test]
    fn notifications_show_one_after_another_at_the_bottom() {
        let mut osd = Osd::new();
        let start = Instant::now();
        osd.notify("Achievement unlocked: First", "Byte 0 is 1 (5 points)", true);
        osd.notify("Leaderboard started", "Fast", false);
        assert_eq!(osd.notice_at(start), Some(("Achievement unlocked: First", "Byte 0 is 1 (5 points)")));
        assert_eq!(osd.notice_at(start + NOTIFIED), Some(("Achievement unlocked: First", "Byte 0 is 1 (5 points)")));
        assert_eq!(osd.notice_at(start + NOTIFIED_BIG), Some(("Leaderboard started", "Fast")));
        assert_eq!(osd.notice_at(start + NOTIFIED_BIG + NOTIFIED), None);
        let mut frame = Frame::new(640, 400);
        osd.notify("A", "B", false);
        osd.set_corner(vec!["1:23.45".into()]);
        osd.draw_at(&mut frame, start);
        let row = |y: usize| {
            frame.rgba[y * 640 * 4..(y + 1) * 640 * 4]
                .as_chunks::<4>().0.iter()
                .any(|p| p[..3].iter().any(|&b| b != 0))
        };
        assert!(row(350) && !row(100) && !row(10));
        osd.draw_at(&mut Frame::new(16, 8), start);
    }
}
