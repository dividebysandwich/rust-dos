//! The badge of a known-good configuration, at the top of the picture as
//! its game starts: a rounded panel with a green check mark, a title and
//! a line under it. It slides in, stays and fades out.

use super::draw::{self, Rgb};
use crate::video::{self, Frame};
use web_time::{Duration, Instant};

/// How long it shows, its way in and out included.
pub const SHOWN: Duration = Duration::from_secs(4);
const IN: f32 = 0.25;
const OUT: f32 = 0.5;

/// The panel's colour at its top and bottom, its edge, and the disc's at
/// its top and bottom.
const TOP: Rgb = Rgb(0x24, 0x34, 0x58);
const BOTTOM: Rgb = Rgb(0x0E, 0x16, 0x2C);
const EDGE: Rgb = Rgb(0x58, 0xB8, 0x78);
const DISC_TOP: Rgb = Rgb(0x50, 0xD0, 0x78);
const DISC_BOTTOM: Rgb = Rgb(0x1C, 0x8C, 0x48);
const DETAIL: Rgb = Rgb(0xA8, 0xB8, 0xD0);
const BLACK: Rgb = Rgb(0, 0, 0);
/// How opaque the panel is.
const PANEL: f32 = 0.93;

pub struct Badge {
    title: String,
    detail: String,
    /// When it was first drawn.
    since: Option<Instant>,
}

/// Where the badge is on a picture, in its pixels.
struct Place {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    cell_h: usize,
    /// The disc's radius, and the space around it and the text.
    disc: usize,
    pad: usize,
    /// How many characters of a line fit.
    cols: usize,
}

impl Place {
    fn on(frame: &Frame, title: &str, detail: &str) -> Option<Self> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let (cell_h, disc, pad) = if height >= 300 {
            (16, 13, 10)
        } else {
            (8, 7, 5)
        };
        // The disc, the text, and the space around both.
        let around = disc * 2 + pad * 3 + pad / 2;
        let room = width.saturating_sub(around + 8) / 8;
        let cols = title.chars().count().max(detail.chars().count()).min(room);
        let badge = Self {
            width: around + cols * 8,
            height: cell_h * 2 + pad,
            x: (width.saturating_sub(around + cols * 8)) / 2,
            y: cell_h / 2,
            cell_h,
            disc,
            pad,
            cols,
        };
        (cols > 0 && badge.y + badge.height + cell_h <= height).then_some(badge)
    }
}

/// How far (`x`, `y`) is from the line from `a` to `b`.
fn to_line((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy);
    let t = along.clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// How far (`x`, `y`), from the middle of a `w` x `h` box with corners of
/// the radius `r`, is outside it; negative inside.
fn to_box(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = (x.abs() - w / 2.0 + r, y.abs() - h / 2.0 + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let [r, g, bl] = draw::blend([a.0, a.1, a.2], b, (t.clamp(0.0, 1.0) * 256.0) as u32);
    Rgb(r, g, bl)
}

/// `color` over the pixel (`x`, `y`), `alpha` (0 to 1) opaque.
fn put(frame: &mut Frame, x: usize, y: usize, color: Rgb, alpha: f32) {
    let alpha = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    if alpha == 0 || x >= frame.width as usize || y >= frame.height as usize {
        return;
    }
    frame.mark_overlay(x, y);
    let at = (y * frame.width as usize + x) * 4;
    let px = &mut frame.rgba[at..at + 3];
    px.copy_from_slice(&draw::blend([px[0], px[1], px[2]], color, alpha));
}

impl Badge {
    pub fn new(title: String, detail: String) -> Self {
        Self {
            title,
            detail,
            since: None,
        }
    }

    /// Draw it as it is at `now`. Returns the row below it, or None once
    /// its time is over. A picture too small for it is left as it is.
    pub fn draw(&mut self, frame: &mut Frame, now: Instant) -> Option<usize> {
        let age = now.saturating_duration_since(*self.since.get_or_insert(now));
        if age >= SHOWN {
            return None;
        }
        let Some(place) = Place::on(frame, &self.title, &self.detail) else {
            return Some(0);
        };
        let (age, left) = (age.as_secs_f32(), (SHOWN - age).as_secs_f32());
        // Slower towards its place.
        let coming = 1.0 - (1.0 - (age / IN).min(1.0)).powi(3);
        let opacity = coming.min(left / OUT).min(1.0);
        let up = ((1.0 - coming) * place.y as f32).round() as usize;
        let place = Place {
            y: place.y - up,
            ..place
        };
        panel(frame, &place, opacity);
        let text_x = place.x + place.pad * 2 + place.disc * 2;
        let text_y = place.y + place.pad / 2;
        line(
            frame,
            &place,
            (text_x, text_y),
            &self.title,
            draw::BRIGHT,
            opacity,
        );
        line(
            frame,
            &place,
            (text_x, text_y + place.cell_h),
            &self.detail,
            DETAIL,
            opacity,
        );
        Some(place.y + place.height)
    }
}

/// The panel with its shadow, and the check mark on its disc.
fn panel(frame: &mut Frame, place: &Place, opacity: f32) {
    let (w, h) = (place.width as f32, place.height as f32);
    let radius = h / 4.0;
    let shadow = place.pad / 2;
    let r = place.disc as f32;
    // The disc's middle, and the check mark's corners from there.
    let (cx, cy) = ((place.pad + place.disc) as f32, h / 2.0);
    let check = [(-0.45, 0.02), (-0.12, 0.36), (0.48, -0.32)].map(|(x, y)| (x * r, y * r));
    for y in place.y.saturating_sub(shadow)..place.y + place.height + shadow * 2 {
        for x in place.x.saturating_sub(shadow)..place.x + place.width + shadow {
            // From the panel's corner, to the pixel's middle.
            let px = x as f32 - place.x as f32 + 0.5;
            let py = y as f32 - place.y as f32 + 0.5;
            let out = to_box(px - w / 2.0, py - h / 2.0, w, h, radius);
            let inside = (0.5 - out).clamp(0.0, 1.0);
            if inside < 1.0 {
                // Below the panel by half its width.
                let lower = py - h / 2.0 - shadow as f32 / 2.0;
                let dark = 1.0 - to_box(px - w / 2.0, lower, w, h, radius) / shadow as f32;
                put(
                    frame,
                    x,
                    y,
                    BLACK,
                    dark.clamp(0.0, 1.0) * 0.4 * (1.0 - inside) * opacity,
                );
            }
            let edge = (1.5 + out).clamp(0.0, 1.0);
            let color = mix(mix(TOP, BOTTOM, py / h), EDGE, edge);
            put(frame, x, y, color, inside * PANEL * opacity);
            let at = (px - cx, py - cy);
            let disc = (r + 0.5 - at.0.hypot(at.1)).clamp(0.0, 1.0);
            if disc > 0.0 {
                let color = mix(DISC_TOP, DISC_BOTTOM, (at.1 / r + 1.0) / 2.0);
                let from = to_line(at, check[0], check[1]).min(to_line(at, check[1], check[2]));
                let mark = (r * 0.13 + 0.5 - from).clamp(0.0, 1.0);
                put(frame, x, y, mix(color, draw::BRIGHT, mark), disc * opacity);
            }
        }
    }
}

/// A line of text from (`x`, `y`) with a shadow, cut where the badge ends.
fn line(
    frame: &mut Frame,
    place: &Place,
    at: (usize, usize),
    text: &str,
    color: Rgb,
    opacity: f32,
) {
    let cell_h = place.cell_h;
    let font = if cell_h == 16 {
        video::font_8x16()
    } else {
        video::font_8x8()
    };
    for (offset, color, alpha) in [(1, BLACK, 0.6), (0, color, 1.0)] {
        for (i, c) in text.chars().take(place.cols).enumerate() {
            let glyph = &font[draw::cp437(c) as usize * cell_h..][..cell_h];
            for (gy, bits) in glyph.iter().enumerate() {
                for gx in (0..8).filter(|gx| bits & (0x80 >> gx) != 0) {
                    let (x, y) = (at.0 + i * 8 + gx + offset, at.1 + gy + offset);
                    put(frame, x, y, color, alpha * opacity);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows and columns of `frame` that aren't black, if any.
    fn lit(frame: &Frame) -> Option<(usize, usize, usize, usize)> {
        let width = frame.width as usize;
        let on = frame.rgba.as_chunks::<4>().0.iter().enumerate();
        on.filter(|(_, p)| p[..3].iter().any(|&b| b != 0))
            .map(|(i, _)| (i % width, i / width))
            .fold(None, |area, (x, y)| {
                let (l, r, t, b) = area.unwrap_or((x, x, y, y));
                Some((l.min(x), r.max(x), t.min(y), b.max(y)))
            })
    }

    #[test]
    fn it_shows_at_the_top_for_four_seconds() {
        let start = Instant::now();
        let mut badge = Badge::new("Known-good configuration".into(), "Revision 1.0.0".into());
        let mut at = |ms| {
            let mut frame = Frame::new(640, 400);
            let below = badge.draw(&mut frame, start + Duration::from_millis(ms));
            (below.is_some(), lit(&frame))
        };
        // Its time starts when it is first drawn, with nothing to see yet.
        assert_eq!(at(0), (true, None));
        let (_, area) = at(1000);
        let (left, right, top, bottom) = area.unwrap();
        assert!(top >= 4 && bottom < 100, "rows {top} to {bottom}");
        assert!(left.abs_diff(639 - right) <= 1, "columns {left} to {right}");
        assert!(at(3900).1.is_some());
        assert_eq!(at(4000), (false, None));
    }

    #[test]
    fn it_fits_every_picture_or_leaves_it_alone() {
        let start = Instant::now();
        for (width, height) in [
            (16, 8),
            (160, 100),
            (320, 200),
            (320, 240),
            (640, 480),
            (1600, 1200),
        ] {
            let mut badge = Badge::new("Known-good configuration".into(), "by ".repeat(200));
            badge.draw(&mut Frame::new(width, height), start);
            let mut frame = Frame::new(width, height);
            badge.draw(&mut frame, start + Duration::from_secs(1));
            assert_eq!(lit(&frame).is_some(), width >= 160, "{width}x{height}");
        }
    }
}
