//! The Stats page: the frames a second the program draws and the host's
//! CPU use in big digits, each in a panel with a graph of its last half
//! minute, and the emulated CPU's numbers below them, with what the frame
//! rate cap does while a program shows its frames through it. And the
//! performance overlay: the two numbers and small graphs of them at the
//! bottom right of the picture while the window is closed
//! (Ctrl+Shift+F12), and a line of what the cap does under them. And the
//! sound overlay at the bottom left (Ctrl+Shift+A): the gaps and skips in
//! the host's sound and its queue.

use super::draw::{self, BigFont, Grid, Layout, Rgb};
use super::{ConfigUi, Plot};
use crate::stats::StatsView;
use crate::video::Frame;

/// The colour the host's CPU use shows in: green, yellow from 75%, red
/// from 98%, more than a program gets that takes all it can of a host that
/// keeps up (`reserve::MOST`): the emulator doesn't keep up, or only just.
fn load_color(percent: f32) -> Rgb {
    if percent >= 98.0 {
        draw::ERROR
    } else if percent >= 75.0 {
        draw::KEY
    } else {
        draw::GOOD
    }
}

/// The top of the frames graph's scale: the display's refresh rate or the
/// most frames a second seen, whichever is more, up to the next ten.
fn fps_scale(view: &StatsView) -> f32 {
    let max = view.fps_history.iter().copied().fold(view.refresh_hz, f32::max).max(1.0);
    (max / 10.0).ceil() * 10.0
}

/// Bytes as KB or MB.
fn size(bytes: u64) -> String {
    if bytes < 1 << 20 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f32 / (1 << 20) as f32) }
}

/// The numbers under the panels: label, short label and value.
fn details(view: &StatsView) -> Vec<(&'static str, &'static str, String)> {
    let mut details = vec![
        ("Cycles", "Cycles", format!("{}/ms", view.cycles_per_ms)),
        ("MIPS", "MIPS", format!("{:.1}", view.mips)),
    ];
    if crate::dynrec::AVAILABLE {
        details.push(("Recompiled", "Recomp.", format!("{:.0}%", view.recompiled)));
    }
    details.push(("Halted", "Halted", format!("{:.0}%", view.halted)));
    details.push(("Render", "Render", format!("{:.1} ms", view.render_ms)));
    if crate::dynrec::AVAILABLE {
        details.push(("Code cache", "Code", size(view.code_bytes)));
    }
    if let Some(cap) = view.cap {
        details.extend([
            ("Cap shown", "Capped", format!("{:.0}/s", cap.shown)),
            ("Cap held", "Held", format!("{:.0}/s", cap.held)),
            ("Cap late", "Late", format!("{:.0}/s", cap.late)),
            ("Cap resets", "Resets", format!("{:.0}/s", cap.reanchors)),
            ("Cap lost", "Lost", format!("{:.1}%", cap.dropped)),
        ]);
    }
    details
}

/// The overlay's line of what the frame rate cap does: the frames it
/// held a second, and the share of the time lost to its schedule's
/// fresh starts.
fn cap_line(cap: &crate::stats::CapView) -> String {
    format!("Held {:.0} lost {:.1}%", cap.held, cap.dropped)
}

/// One of the page's two panels.
struct Panel {
    title: &'static str,
    /// What the top border says on the right.
    note: String,
    value: String,
    color: Rgb,
    history: Vec<f32>,
    max: f32,
    graph: Rgb,
    /// How a value of the history shows beside the digits.
    unit: &'static str,
}

/// Draw the performance overlay at the bottom right of `frame`: the
/// frames a second and the host's CPU use, each over a small graph of its
/// last half minute, side by side on a panel like the window's, but half
/// as opaque, so the picture shows through. While a program shows its
/// frames through the frame rate cap, a line under them says what the
/// cap does (`cap_line`).
fn draw_overlay(frame: &mut Frame, view: &StatsView) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let cell_h = if height >= 300 { 16 } else { 8 };
    let graph = (width / 64).clamp(8, 12);
    let (cols, rows) = (2 * graph + 3, 3 + usize::from(view.cap.is_some()));
    if cols * 8 + 16 > width || (rows + 1) * cell_h > height {
        return;
    }
    let layout = Layout { x: width - cols * 8 - 8, y: height - rows * cell_h - cell_h / 2, cell_h, cols, rows };
    let panels = [
        ("FPS", format!("{:.0}", view.fps), draw::GOOD, &view.fps_history, fps_scale(view), draw::GOOD),
        ("CPU", format!("{:.0}%", view.cpu_use), load_color(view.cpu_use), &view.cpu_history, 100.0, draw::KEY),
    ];
    let mut grid = Grid::new(cols, rows);
    for (i, (label, value, color, ..)) in panels.iter().enumerate() {
        let col = 1 + i * (graph + 1);
        grid.text(col, 0, label, draw::TEXT);
        grid.text(col + graph - value.len(), 0, value, *color);
    }
    if let Some(cap) = &view.cap {
        grid.text_to(1, 3, &cap_line(cap), draw::TEXT, cols - 1);
    }
    draw::render_blended(&grid, &layout, frame, draw::PANEL_ALPHA / 2);
    for (i, (.., history, max, color)) in panels.into_iter().enumerate() {
        draw::plot(
            frame,
            &layout,
            (1 + i * (graph + 1), 1, graph, 2),
            history,
            max,
            color,
            draw::OPAQUE / 2,
        );
    }
}

/// How long ago an event was, short: "now", "12s", "5m", "2h".
fn ago(seconds: f32) -> String {
    match seconds {
        s if s < 1.0 => "now".to_string(),
        s if s < 60.0 => format!("{:.0}s", s.floor()),
        s if s < 3600.0 => format!("{:.0}m", (s / 60.0).floor()),
        s => format!("{:.0}h", (s / 3600.0).floor()),
    }
}

/// The colour of a count of gaps or skips: green while there are none,
/// red for ten seconds after the latest, yellow for the minute after
/// that, then the text's.
fn event_color(count: u64, since: Option<f32>) -> Rgb {
    match since {
        _ if count == 0 => draw::GOOD,
        Some(s) if s < 10.0 => draw::ERROR,
        Some(s) if s < 70.0 => draw::KEY,
        _ => draw::TEXT,
    }
}

/// The sound overlay's lines: label, value and its colour. `short` has
/// shorter labels and leaves "ago" out, for a narrow picture.
fn sound_lines(view: &crate::audio::SoundView, short: bool) -> Vec<(&'static str, String, Rgb)> {
    let count = |n: u64, since: Option<f32>| match since {
        Some(s) if n > 0 && short => format!("{} ({})", n, ago(s)),
        Some(s) if n > 0 => format!("{} ({} ago)", n, ago(s)),
        _ => n.to_string(),
    };
    let label = |long: &'static str, brief: &'static str| if short { brief } else { long };
    vec![
        (
            label("Sound", "Out"),
            view.driver.clone().unwrap_or_else(|| "no device".into()),
            draw::TEXT,
        ),
        (
            "Gaps",
            count(view.underruns, view.since_underrun),
            event_color(view.underruns, view.since_underrun),
        ),
        (label("Empty checks", "Empty"), view.dry_checks.to_string(), draw::TEXT),
        ("Skips", count(view.drops, view.since_drop), event_color(view.drops, view.since_drop)),
        (label("Dropped", "Lost"), format!("{} ms", view.dropped_ms), draw::TEXT),
        ("Queue", format!("{:.0}/{:.0} ms", view.queued_ms, view.target_ms), draw::TEXT),
    ]
}

/// The columns a panel of `lines` takes: a margin, the widest label, a
/// gap, the widest value and a margin.
fn sound_cols(lines: &[(&'static str, String, Rgb)]) -> usize {
    let label = lines.iter().map(|l| l.0.len()).max().unwrap_or(0);
    let value = lines.iter().map(|l| l.1.chars().count()).max().unwrap_or(0);
    label + value + 3
}

/// Draw the sound overlay at the bottom left of `frame`: how often the
/// host's sound device ran dry (a gap in the sound each time) and how
/// often sound came too late after a slow frame and was dropped (a skip),
/// with how long ago the latest was, and the queue, on a panel like the
/// performance overlay's at the other corner. It keeps to the left half,
/// as the performance overlay keeps to the right half on a picture 320
/// pixels wide or more: where the long labels don't fit, it takes the
/// short ones, and cuts a value that is still too long.
fn draw_sound_overlay(frame: &mut Frame, view: &crate::audio::SoundView) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let cell_h = if height >= 300 { 16 } else { 8 };
    let most = (width / 2).saturating_sub(16) / 8;
    let long = sound_lines(view, false);
    let lines = if sound_cols(&long) <= most {
        long
    } else {
        sound_lines(view, true)
    };
    let label_w = lines.iter().map(|l| l.0.len()).max().unwrap_or(0);
    let (cols, rows) = (sound_cols(&lines).min(most), lines.len());
    // Room for a few characters of each value at least.
    if most < label_w + 3 + 4 || (rows + 1) * cell_h > height {
        return;
    }
    let room = cols - label_w - 3;
    let layout = Layout { x: 8, y: height - rows * cell_h - cell_h / 2, cell_h, cols, rows };
    let mut grid = Grid::new(cols, rows);
    for (row, (label, value, color)) in lines.iter().enumerate() {
        let value: String = value.chars().take(room).collect();
        grid.text(1, row, label, draw::TEXT);
        grid.text(cols - 1 - value.chars().count(), row, &value, *color);
    }
    draw::render_blended(&grid, &layout, frame, draw::PANEL_ALPHA / 2);
}

impl ConfigUi {
    /// Show or hide the sound overlay. Returns whether it shows.
    pub fn toggle_sound_overlay(&mut self) -> bool {
        self.sound_overlay = !self.sound_overlay;
        self.sound_overlay
    }

    /// Whether the sound overlay is on: it shows while the window is
    /// closed, and needs `set_sound_view` every frame.
    pub fn sound_overlay_shown(&self) -> bool {
        self.sound_overlay
    }

    /// What the sound overlay shows, for the frontend to hand over every
    /// frame while it shows (`sound_overlay_shown`).
    pub fn set_sound_view(&mut self, view: crate::audio::SoundView) {
        self.sound_view = Some(view);
    }

    /// sound_overlay's key (Ctrl+Shift+A): show or hide the sound
    /// overlay. Returns what to tell the user over the picture while the
    /// window is closed; open, its status line says it.
    pub fn sound_overlay_key(&mut self) -> Option<String> {
        let on = self.toggle_sound_overlay();
        if self.open {
            self.info(if on {
                "The sound overlay shows while this window is closed"
            } else {
                "The sound overlay is off"
            });
            return None;
        }
        Some(match self.hotkey(crate::hotkeys::Action::SoundOverlay) {
            _ if !on => "Sound overlay off".to_string(),
            Some(key) => format!("Sound overlay on ({} hides it)", key),
            None => "Sound overlay on".to_string(),
        })
    }

    /// Show or hide the performance overlay. Returns whether it shows.
    pub fn toggle_overlay(&mut self) -> bool {
        self.overlay = !self.overlay;
        self.overlay
    }

    /// Whether the performance overlay or the sound overlay is on: they
    /// show over the picture while the window is closed, and the
    /// performance overlay needs the stats every frame (`set_stats`).
    pub fn overlay_shown(&self) -> bool {
        self.overlay || self.sound_overlay
    }

    /// performance_overlay's key (Ctrl+Shift+F12), or its hint on the
    /// Stats page: show or hide the performance overlay. Returns what to
    /// tell the user over the picture while the window is closed; open,
    /// its status line says it.
    pub fn overlay_key(&mut self) -> Option<String> {
        let on = self.toggle_overlay();
        if self.open {
            self.info(if on {
                "The performance overlay shows while this window is closed"
            } else {
                "The performance overlay is off"
            });
            return None;
        }
        Some(match self.hotkey(crate::hotkeys::Action::PerformanceOverlay) {
            _ if !on => "Performance overlay off".to_string(),
            Some(key) => format!("Performance overlay on ({} hides it)", key),
            None => "Performance overlay on".to_string(),
        })
    }

    /// Draw the performance overlay and the sound overlay over `frame`,
    /// those that are on, if the window is closed.
    pub fn draw_overlay(&self, frame: &mut Frame) {
        if self.overlay
            && !self.open
            && let Some(view) = &self.stats
        {
            draw::zoomed(frame, self.zoom, |frame| draw_overlay(frame, view));
        }
        if self.sound_overlay
            && !self.open
            && let Some(view) = &self.sound_view
        {
            draw::zoomed(frame, self.zoom, |frame| draw_sound_overlay(frame, view));
        }
    }

    pub(super) fn draw_stats(&mut self, g: &mut Grid, content: std::ops::Range<usize>) {
        let cols = g.cols;
        let Some(view) = self.stats.clone() else {
            g.text(2, content.start, "Measuring...", draw::DIM);
            return;
        };
        let details = details(&view);
        let across = if cols >= 60 { 3 } else { 2 };
        let mut detail_rows = details.len().div_ceil(across);
        if content.len() < detail_rows + 5 {
            detail_rows = 0;
        }
        let gap = usize::from(detail_rows > 0 && content.len() >= detail_rows + 9);
        let panel_rows = content.len() - detail_rows - gap;

        // Side by side where they fit, else one above the other.
        let top = content.start;
        let side_by_side = cols >= 50;
        let (width, height, places) = if side_by_side {
            let width = (cols - 5) / 2;
            (width, panel_rows, [(2, top), (3 + width, top)])
        } else {
            let height = panel_rows / 2;
            (cols - 4, height, [(2, top), (2, top + height)])
        };
        let scale = fps_scale(&view);
        let panels = [
            Panel {
                title: "FPS",
                note: format!("{:.0} Hz display", view.refresh_hz),
                value: format!("{:.0}", view.fps),
                color: draw::GOOD,
                history: view.fps_history.clone(),
                max: scale,
                graph: draw::GOOD,
                unit: "",
            },
            Panel {
                title: "CPU",
                note: "of one host core".to_string(),
                value: format!("{:.0}%", view.cpu_use),
                color: load_color(view.cpu_use),
                history: view.cpu_history.clone(),
                max: 100.0,
                graph: draw::KEY,
                unit: "%",
            },
        ];
        let span = |max: &str| format!("30 s, 0-{}", max);
        let spans = [span(&format!("{:.0}", scale)), span("100%")];
        for ((panel, (col, row)), span) in panels.into_iter().zip(places).zip(spans) {
            self.draw_panel(g, panel, (col, row, width, height), &span);
        }

        // The details, `across` to a row: in columns of their own width
        // with the values lined up, or where that doesn't fit, with the
        // short labels and each column as wide as it needs.
        let first = content.end - detail_rows;
        let wide = (cols - 4) / across >= 22;
        let mut starts = vec![2; across];
        for column in 1..across {
            starts[column] = if wide {
                2 + column * (cols - 4) / across
            } else {
                let need = details.iter().skip(column - 1).step_by(across).map(|(_, short, value)| short.len() + 1 + value.len());
                starts[column - 1] + need.max().unwrap_or(0) + 2
            };
        }
        for (i, (label, short, value)) in details.iter().enumerate().take(detail_rows * across) {
            let (col, row) = (starts[i % across], first + i / across);
            let end = starts.get(i % across + 1).map_or(cols - 2, |&next| next - 1);
            let after = g.text_to(col, row, if wide { label } else { short }, draw::TEXT, end);
            let at = if wide { col + 11 } else { after + 1 };
            g.text_to(at, row, value, draw::BRIGHT, end);
        }
    }

    /// A panel in the cells `place` (column, row, width, height): a box
    /// with the title and the note in its top border and `span` in its
    /// bottom one, the value in big digits, the history's average, least
    /// and most beside them where there is room, and its graph below them,
    /// or beside them where there is no room below.
    fn draw_panel(&mut self, g: &mut Grid, panel: Panel, place: (usize, usize, usize, usize), span: &str) {
        let (col, row, width, height) = place;
        if width < 8 || height < 3 {
            return;
        }
        let (right, bottom) = (col + width - 1, row + height - 1);
        for x in col..=right {
            let (top_ch, bottom_ch) = match x {
                _ if x == col => (0xDA, 0xC0),
                _ if x == right => (0xBF, 0xD9),
                _ => (0xC4, 0xC4),
            };
            g.char(x, row, top_ch, draw::BORDER);
            g.char(x, bottom, bottom_ch, draw::BORDER);
        }
        for y in row + 1..bottom {
            g.char(col, y, 0xB3, draw::BORDER);
            g.char(right, y, 0xB3, draw::BORDER);
        }
        let title_end = g.text(col + 2, row, &format!(" {} ", panel.title), draw::BRIGHT);
        let in_border = |text: &str, after: usize| {
            let text = format!(" {} ", text);
            (after + 1 + text.len() < right).then(|| (right - 1 - text.len(), text))
        };
        if let Some((at, text)) = in_border(&panel.note, title_end) {
            g.text(at, row, &text, draw::DIM);
        }
        if let Some((at, text)) = in_border(span, col) {
            g.text(at, bottom, &text, draw::DIM);
        }

        // The biggest digits that leave room for the graph, below them or
        // beside them. Their room is kept for the widest value, "100%".
        let (inner, inner_rows) = (width - 4, height - 2);
        let reserve = |font: BigFont| font.width("100%");
        let fits = |font: BigFont| reserve(font) <= inner && font.height() <= inner_rows;
        let graph_room = |font: BigFont| inner_rows - font.height() >= 2 || inner - reserve(font) >= 10;
        let font = [BigFont::Large, BigFont::Small]
            .into_iter()
            .find(|&f| fits(f) && graph_room(f))
            .or_else(|| [BigFont::Large, BigFont::Small].into_iter().find(|&f| fits(f)));
        let (x, y) = (col + 2, row + 1);
        let Some(font) = font else {
            g.text_to(x, y, &panel.value, panel.color, right - 1);
            return;
        };
        let end = draw::big_text(g, x, y, &panel.value, font, panel.color);
        let below = inner_rows - font.height();
        if below >= 2 {
            self.plots.push(Plot {
                cells: (x, y + font.height(), inner, below),
                values: panel.history.clone(),
                max: panel.max,
                color: panel.graph,
            });
            // The last half minute's average, least and most, right of
            // the digits.
            if !panel.history.is_empty() {
                let average = panel.history.iter().sum::<f32>() / panel.history.len() as f32;
                let least = panel.history.iter().copied().fold(f32::MAX, f32::min);
                let most = panel.history.iter().copied().fold(0.0, f32::max);
                let lines = [("avg", average), ("min", least), ("max", most)];
                for (i, (label, value)) in lines.into_iter().enumerate().take(font.height()) {
                    let text = format!("{:.0}{}", value, panel.unit);
                    let at = (x + inner).saturating_sub(text.len() + label.len() + 1);
                    if at > end + 1 {
                        g.text(at, y + i, label, draw::DIM);
                        g.text(at + label.len() + 1, y + i, &text, draw::TEXT);
                    }
                }
            }
        } else if inner - reserve(font) >= 10 {
            let at = x + reserve(font) + 2;
            self.plots.push(Plot {
                cells: (at, y, x + inner - at, inner_rows),
                values: panel.history,
                max: panel.max,
                color: panel.graph,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_shows_at_the_bottom_right_while_the_window_is_closed() {
        let mut ui = ConfigUi::new();
        let view = StatsView { fps: 70.0, refresh_hz: 70.0, cpu_use: 95.0, fps_history: vec![70.0; 120], cpu_history: vec![95.0; 120], ..Default::default() };
        ui.set_stats(view);
        let lit = |frame: &Frame, x: usize, y: usize| {
            frame.rgba[(y * frame.width as usize + x) * 4..][..3] != [0, 0, 0]
        };
        let mut frame = Frame::new(640, 400);
        ui.draw_overlay(&mut frame);
        assert!(!lit(&frame, 600, 380), "off");

        assert_eq!(ui.overlay_key().as_deref(), Some("Performance overlay on (Ctrl+Shift+F12 hides it)"));
        assert!(ui.overlay_shown());
        ui.draw_overlay(&mut frame);
        assert!(lit(&frame, 600, 380) && !lit(&frame, 400, 380) && !lit(&frame, 600, 300));
        let has = |frame: &Frame, c: Rgb| {
        frame.rgba.as_chunks::<4>().0.iter().any(|px| px[..3] == [c.0, c.1, c.2])
    };
        assert!(has(&frame, draw::GOOD) && has(&frame, draw::KEY) && has(&frame, draw::ERROR), "graphs, and the CPU use in red");

        // Half as opaque as the window: over white, its panel is lighter.
        let mut white = Frame::new(640, 400);
        white.rgba.fill(0xFF);
        ui.draw_overlay(&mut white);
        let mut window = Frame::new(640, 400);
        window.rgba.fill(0xFF);
        let layout = Layout { x: 0, y: 0, cell_h: 16, cols: 1, rows: 1 };
        draw::render(&Grid::new(1, 1), &layout, &mut window);
        let (overlay, panel) = (&white.rgba[(390 * 640 + 630) * 4..][..3], &window.rgba[..3]);
        assert!(overlay.iter().zip(panel).all(|(o, p)| o > p), "{:?} over {:?}", overlay, panel);

        // Not over the window, and not on a picture too small for it.
        ui.open = true;
        let mut frame = Frame::new(640, 400);
        ui.draw_overlay(&mut frame);
        assert!(!lit(&frame, 600, 380));
        assert_eq!(ui.overlay_key(), None, "the status line says it");
        assert!(!ui.overlay_shown());
        ui.open = false;
        ui.toggle_overlay();
        ui.draw_overlay(&mut Frame::new(100, 20));
        ui.draw_overlay(&mut Frame::new(320, 200));
    }

    #[test]
    fn what_the_frame_rate_cap_does_shows_while_frames_go_through_it() {
        let mut view = StatsView {
            fps: 60.0,
            refresh_hz: 60.0,
            ..Default::default()
        };
        let cap_rows = |view: &StatsView| {
            details(view)
                .into_iter()
                .filter(|(label, ..)| label.starts_with("Cap "))
                .map(|(label, _, value)| format!("{label} {value}"))
                .collect::<Vec<_>>()
        };
        assert!(cap_rows(&view).is_empty());
        let mut ui = ConfigUi::new();
        ui.toggle_overlay();
        ui.set_stats(view.clone());
        let mut without = Frame::new(640, 400);
        ui.draw_overlay(&mut without);

        view.cap = Some(crate::stats::CapView {
            shown: 60.0,
            held: 58.0,
            late: 1.0,
            reanchors: 0.0,
            dropped: 0.5,
        });
        assert_eq!(
            cap_rows(&view),
            [
                "Cap shown 60/s",
                "Cap held 58/s",
                "Cap late 1/s",
                "Cap resets 0/s",
                "Cap lost 0.5%"
            ]
        );
        assert_eq!(cap_line(view.cap.as_ref().unwrap()), "Held 58 lost 0.5%");
        ui.set_stats(view);
        let mut with = Frame::new(640, 400);
        ui.draw_overlay(&mut with);
        // A row taller, for the cap's line.
        let lit = |frame: &Frame, x: usize, y: usize| {
            frame.rgba[(y * frame.width as usize + x) * 4..][..3] != [0, 0, 0]
        };
        assert!(!lit(&without, 600, 335) && lit(&with, 600, 335));
    }

    #[test]
    fn the_cpu_use_shows_how_close_it_is_to_the_limit() {
        assert_eq!(load_color(40.0), draw::GOOD);
        assert_eq!(load_color(80.0), draw::KEY);
        assert_eq!(load_color(97.0), draw::KEY);
        assert_eq!(load_color(99.0), draw::ERROR);
    }

    #[test]
    fn the_frames_scale_takes_the_refresh_rate_or_more() {
        let mut view = StatsView { refresh_hz: 70.0, fps_history: vec![35.0], ..Default::default() };
        assert_eq!(fps_scale(&view), 70.0);
        view.fps_history.push(143.0);
        assert_eq!(fps_scale(&view), 150.0);
        assert_eq!(size(4096), "4 KB");
        assert_eq!(size(3 << 20), "3.0 MB");
    }

    /// The sound overlay draws at the bottom left, clear of the
    /// performance overlay's corner, with each line's value on it.
    #[test]
    fn the_sound_overlay_shows_its_counts_at_the_bottom_left() {
        let view = crate::audio::SoundView {
            driver: Some("wasapi".into()),
            underruns: 3,
            dry_checks: 7,
            drops: 2,
            dropped_ms: 120,
            queued_ms: 38.4,
            target_ms: 40.0,
            since_underrun: Some(45.0),
            since_drop: Some(4.2),
        };
        let lines = sound_lines(&view, false);
        let values: Vec<&str> = lines.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(values, ["wasapi", "3 (45s ago)", "7", "2 (4s ago)", "120 ms", "38/40 ms"]);
        assert_eq!(lines[3].2, draw::ERROR, "a skip seconds ago shows red");
        assert_eq!(lines[1].2, draw::KEY, "a gap 45 s ago shows yellow");
        assert_eq!(ago(0.4), "now");
        assert_eq!(ago(7300.0), "2h");

        let mut frame = Frame::new(640, 480);
        draw_sound_overlay(&mut frame, &view);
        let touched = |x: usize, y: usize| frame.rgba[(y * 640 + x) * 4..][..3] != [0, 0, 0];
        let drawn: Vec<(usize, usize)> = (0..480)
            .flat_map(|y| (0..640).map(move |x| (x, y)))
            .filter(|&(x, y)| touched(x, y))
            .collect();
        assert!(!drawn.is_empty());
        assert!(drawn.iter().all(|&(x, y)| x < 320 && y >= 240), "only the bottom left");
    }

    /// On a picture 320 pixels wide, where the performance overlay takes
    /// the right half, the sound overlay's long labels would run into it:
    /// the short ones keep it to the left half.
    #[test]
    fn the_sound_overlay_keeps_clear_of_the_performance_overlay_when_narrow() {
        let view = crate::audio::SoundView {
            driver: Some("wasapi".into()),
            underruns: 3,
            dry_checks: 7,
            drops: 2,
            dropped_ms: 120,
            queued_ms: 38.4,
            target_ms: 40.0,
            since_underrun: Some(45.0),
            since_drop: Some(4.2),
        };
        let lines = sound_lines(&view, true);
        let values: Vec<&str> = lines.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(values, ["wasapi", "3 (45s)", "7", "2 (4s)", "120 ms", "38/40 ms"]);

        let mut ui = ConfigUi::new();
        ui.toggle_overlay();
        ui.set_stats(StatsView::default());
        ui.set_sound_view(view);
        let mut alone = Frame::new(320, 200);
        ui.draw_overlay(&mut alone);
        ui.toggle_sound_overlay();
        let mut both = Frame::new(320, 200);
        ui.draw_overlay(&mut both);
        let sound: Vec<usize> = (0..320 * 200)
            .filter(|&i| both.rgba[i * 4..][..4] != alone.rgba[i * 4..][..4])
            .collect();
        assert!(!sound.is_empty());
        assert!(sound.iter().all(|&i| i % 320 < 160), "only the left half");
    }
}
