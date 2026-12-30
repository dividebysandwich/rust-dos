//! Which pixels a TrueType outline lights, as Windows 98's rasterizer
//! finds them (fixtures/probe-truetype-dropout).
//!
//! A pixel is lit where its center is inside the outline or on it. A
//! stroke thinner than a pixel can pass between the centers, and then
//! dropout control, if the font asks for it (`Dropout`, from
//! `scan_control`), lights a pixel for it. The rows are gone through
//! first, then the columns: where the outline has a part between two
//! neighboring centers and neither of those pixels is lit yet, one of them
//! is. A stub, a part that doesn't go on to the next row or column on both
//! sides, is lit only if the font asks for stubs too.
//!
//! The coordinates are the rasterizer's, 64ths of a pixel.

use super::scan_control::Dropout;

/// A pixel's size in the rasterizer's units, and where its center is.
const PIXEL: i32 = 64;
const CENTER: i32 = 32;

/// The most edges an outline is followed with, and the most places where
/// they cross the lines through the pixels' centers. The glyphs of real
/// fonts stay far below both at the largest size. A broken or crafted
/// font's, of up to 65535 points that each go from one end of the cell to
/// the other, could take all of the memory without them.
const MOST_EDGES: usize = 1 << 20;
const MOST_CROSSINGS: u64 = 1 << 21;

/// A point of an outline, up from the baseline.
pub type Point = (i32, i32);

/// A part of an outline from one point to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment {
    Line(Point, Point),
    /// A curve with its control point in the middle.
    Curve(Point, Point, Point),
}

/// The pixels a glyph's bitmap has: columns or rows from `first` up to
/// `end`, which it doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    first: i32,
    end: i32,
    /// No center is between the outline's edges. The bitmap has one column
    /// or row all the same.
    empty: bool,
}

impl Range {
    /// The pixels whose centers are from `low` to `high`.
    fn of(low: i32, high: i32) -> Range {
        let (first, end) = (at_or_after(low as f64), before(high as f64));
        Range {
            first,
            end: end.max(first + 1),
            empty: end <= first,
        }
    }

    fn has(&self, pixel: i32) -> bool {
        (self.first..self.end).contains(&pixel)
    }
}

/// The first pixel whose center is at `v` or after it.
fn at_or_after(v: f64) -> i32 {
    ((v - CENTER as f64) / PIXEL as f64).ceil() as i32
}

/// The first pixel whose center is after `v`.
fn before(v: f64) -> i32 {
    ((v - CENTER as f64) / PIXEL as f64).floor() as i32 + 1
}

/// Where the outline crosses one line through pixel centers: how far
/// along the line, and which way, 1 or -1.
type Crossings = Vec<(f64, i32)>;

/// The crossings of the lines through the centers of the rows, or of the
/// columns, `range`. A line that only touches a corner or an edge of the
/// outline crosses it or not, by the side it is seen from, and the
/// rasterizer lights the pixels of both: `sides` has the crossings as seen
/// from just after the line and from just before it, the second only where
/// a point of the outline is on the line.
struct Lines {
    range: Range,
    sides: [Vec<Crossings>; 2],
    touched: Vec<bool>,
}

impl Lines {
    /// The crossings of the outline `edges`, whose points have the
    /// distance from line to line second. None for more of them than
    /// `MOST_CROSSINGS`.
    fn of(edges: impl Iterator<Item = [(f64, f64); 2]> + Clone, range: Range) -> Option<Lines> {
        // The lines from the one end of an edge to the other.
        let crossed =
            |low: f64, high: f64| at_or_after(low).max(range.first)..before(high).min(range.end);
        let ends = |[a, b]: [(f64, f64); 2]| (a.1.min(b.1), a.1.max(b.1));
        let all = edges.clone().map(ends);
        let all: u64 = all.map(|(low, high)| crossed(low, high).len() as u64).sum();
        if all > MOST_CROSSINGS {
            return None;
        }
        let count = (range.end - range.first) as usize;
        let mut lines = Lines {
            range,
            sides: [vec![Vec::new(); count], vec![Vec::new(); count]],
            touched: vec![false; count],
        };
        for [a, b] in edges {
            let (low, high) = ends([a, b]);
            for line in crossed(low, high) {
                let at = (line * PIXEL + CENTER) as f64;
                let i = (line - range.first) as usize;
                lines.touched[i] |= low == at || high == at;
                // Along the line, 0 / 0 for an edge that lies on it, which
                // neither side sees.
                let along = a.0 + (b.0 - a.0) * (at - a.1) / (b.1 - a.1);
                let ways = [(a.1 <= at, b.1 <= at), (a.1 < at, b.1 < at)];
                for (side, (a, b)) in lines.sides.iter_mut().zip(ways) {
                    if a != b {
                        side[i].push((along, if a { 1 } else { -1 }));
                    }
                }
            }
        }
        for side in &mut lines.sides {
            for line in side {
                line.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        Some(lines)
    }

    /// The parts of the line `line` that are in the outline, from where to
    /// where, those seen from the one side and then from the other.
    fn parts(&self, line: i32) -> impl Iterator<Item = (f64, f64)> {
        let i = (line - self.range.first) as usize;
        let sides = if self.touched[i] { 2 } else { 1 };
        self.sides[..sides].iter().flat_map(move |side| {
            let (mut winding, mut from) = (0, 0.0);
            side[i].iter().filter_map(move |&(at, way)| {
                if winding == 0 {
                    from = at;
                }
                winding += way;
                (winding == 0).then_some((from, at))
            })
        })
    }

    /// How often the outline crosses the line `line` from the center of the
    /// pixel `pixel` to the next one's, seen from the side with more.
    fn between(&self, line: i32, pixel: i32) -> usize {
        if !self.range.has(line) {
            return 0;
        }
        let from = (pixel * PIXEL + CENTER) as f64;
        let to = from + PIXEL as f64;
        let i = (line - self.range.first) as usize;
        // They are in the order of their places.
        let crossings = |side: &Vec<Crossings>| {
            let before = side[i].partition_point(|c| c.0 < from);
            side[i].partition_point(|c| c.0 <= to) - before
        };
        self.sides.iter().map(crossings).max().unwrap_or(0)
    }
}

/// The pixels of a glyph: `width` columns from the column `left`, in rows
/// from `top` down, `stride` words each, the leftmost pixel in bit 0.
/// `clipped` is a glyph wider than it may be, which lost its right part.
#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub rows: Vec<u64>,
    pub stride: usize,
    pub left: i32,
    pub clipped: bool,
}

/// The outline filled in a cell of `height` rows, whose baseline is
/// `ascent` rows down. The rows have a column to spare right of the glyph.
/// One with more crossings than `MOST_CROSSINGS` with the rows is empty,
/// and one with more with the columns gets no dropout control.
pub fn fill(
    outline: &[Segment],
    dropout: Dropout,
    ascent: i32,
    height: i32,
    most_width: i32,
) -> Pixels {
    let height = height.max(0);
    let mut columns: Option<(i32, i32)> = None;
    let mut rows = columns;
    let mut spread = |(x, y): Point| {
        let grown = |r: Option<(i32, i32)>, v: i32| r.map_or((v, v), |r| (r.0.min(v), r.1.max(v)));
        columns = Some(grown(columns, x));
        rows = Some(grown(rows, y));
    };
    // The control points of the curves count, too.
    for s in outline {
        match *s {
            Segment::Line(a, b) => [a, b].into_iter().for_each(&mut spread),
            Segment::Curve(a, b, c) => [a, b, c].into_iter().for_each(&mut spread),
        }
    }
    let (Some((x0, x1)), Some((y0, y1))) = (columns, rows) else {
        return Pixels {
            rows: vec![0; height as usize],
            stride: 1,
            left: 0,
            clipped: false,
        };
    };
    let (columns, rows) = (Range::of(x0, x1), Range::of(y0, y1));
    // What is far above or below the cell isn't worked out. A row on each
    // side is, as what is lit there decides on the cell's own pixels.
    let near = Range {
        first: rows.first.max(ascent - height - 2),
        end: rows.end.min(ascent + 2),
        ..rows
    };
    let clipped = columns.end - columns.first > most_width;
    let wide = columns.first..columns.end.min(columns.first.saturating_add(most_width));
    let stride = ((wide.end - wide.start) as usize + 1).div_ceil(64);
    let mut pixels = Pixels {
        rows: vec![0; height as usize * stride],
        stride,
        left: columns.first,
        clipped,
    };
    if near.first >= near.end {
        return pixels;
    }
    let mut lit = Grid {
        columns: Range {
            end: wide.end,
            ..columns
        },
        rows: near,
        stride,
        words: vec![0; (near.end - near.first) as usize * stride],
    };
    let edges = edges(outline);
    let Some(across) = Lines::of(edges.iter().copied(), near) else {
        return pixels;
    };
    for y in near.first..near.end {
        for (from, to) in across.parts(y) {
            lit.light(at_or_after(from), before(to), y);
        }
    }
    let turned = edges.iter().map(|&[a, b]| [(a.1, a.0), (b.1, b.0)]);
    if let Dropout::On { smart, stubs } = dropout
        && let Some(down) = Lines::of(turned, lit.columns)
    {
        // A glyph that goes past no center one way has its stubs lit.
        let stubs = stubs || columns.empty || rows.empty;
        for (lines, others, level) in [(&across, &down, true), (&down, &across, false)] {
            let along = if level { columns } else { rows };
            for line in lines.range.first..lines.range.end {
                for (from, to) in lines.parts(line) {
                    let pixel = before(from) - 1;
                    if at_or_after(from) < before(to) {
                        continue;
                    }
                    let place = |p: i32| if level { (p, line) } else { (line, p) };
                    if lit.is_lit(place(pixel)) || lit.is_lit(place(pixel + 1)) {
                        continue;
                    }
                    // The outline goes on where it crosses the next line,
                    // or one of the two lines across on the way there,
                    // twice.
                    let goes_on = |next: i32, between: i32| {
                        lines.between(next, pixel)
                            + others.between(pixel, between)
                            + others.between(pixel + 1, between)
                            >= 2
                    };
                    if !stubs && !(goes_on(line + 1, line) && goes_on(line - 1, line - 1)) {
                        continue;
                    }
                    // Smart dropout control takes the pixel that the
                    // part's middle is in, of the whole units in it, the
                    // other kind the left or the lower one, and both a
                    // pixel of the glyph's bitmap.
                    let middle = (from.ceil() as i32 + to.floor() as i32 - 1) >> 1;
                    let mut chosen = if smart {
                        middle.div_euclid(PIXEL)
                    } else {
                        pixel
                    };
                    if !along.has(chosen) {
                        chosen = if chosen < along.first {
                            pixel + 1
                        } else {
                            pixel
                        };
                    }
                    let (x, y) = place(chosen);
                    lit.light(x, x + 1, y);
                }
            }
        }
    }
    for row in 0..height {
        let y = ascent - 1 - row;
        if near.has(y) {
            let from = (y - near.first) as usize * stride;
            pixels.rows[row as usize * stride..][..stride]
                .copy_from_slice(&lit.words[from..from + stride]);
        }
    }
    pixels
}

/// The pixels lit so far, the lowest row first.
struct Grid {
    columns: Range,
    rows: Range,
    stride: usize,
    words: Vec<u64>,
}

impl Grid {
    /// Light the pixels of the row `y` from the column `from` up to `end`.
    fn light(&mut self, from: i32, end: i32, y: i32) {
        if !self.rows.has(y) {
            return;
        }
        let row = (y - self.rows.first) as usize * self.stride;
        let from = (from.max(self.columns.first) - self.columns.first) as usize;
        let end = (end.min(self.columns.end) - self.columns.first).max(0) as usize;
        let mut x = from;
        while x < end {
            let bits = (64 - x % 64).min(end - x);
            self.words[row + x / 64] |= (u64::MAX >> (64 - bits)) << (x % 64);
            x += bits;
        }
    }

    fn is_lit(&self, (x, y): (i32, i32)) -> bool {
        self.columns.has(x) && self.rows.has(y) && {
            let x = (x - self.columns.first) as usize;
            let row = (y - self.rows.first) as usize * self.stride;
            self.words[row + x / 64] >> (x % 64) & 1 != 0
        }
    }
}

/// The outline as straight edges. A curve is cut in two where it turns
/// back up or down, and left or right, with the cut on a whole unit as the
/// rasterizer has it, and then followed closely.
fn edges(outline: &[Segment]) -> Vec<[(f64, f64); 2]> {
    let point = |p: Point| (p.0 as f64, p.1 as f64);
    // A curve is cut in four at most.
    let most = (MOST_EDGES / 4 / outline.len().max(1)).clamp(1, 256) as i32;
    let mut edges = Vec::with_capacity(outline.len() * 4);
    for s in outline {
        match *s {
            Segment::Line(a, b) => edges.push([point(a), point(b)]),
            Segment::Curve(a, b, c) => {
                for half in cut([a, b, c], |p| p.1).into_iter().flatten() {
                    for part in cut(half, |p| p.0).into_iter().flatten() {
                        follow(part.map(point), most, &mut edges);
                    }
                }
            }
        }
    }
    edges
}

/// The curve cut where `of`, a point's distance across or up, turns back.
fn cut(curve: [Point; 3], of: impl Fn(Point) -> i32) -> [Option<[Point; 3]>; 2] {
    let [a, b, c] = curve;
    let (first, second) = ((of(b) - of(a)) as i64, (of(c) - of(b)) as i64);
    if first.signum() * second.signum() >= 0 {
        return [Some(curve), None];
    }
    let part = first as f64 / (first - second) as f64;
    let mix = |a: (f64, f64), b: (f64, f64)| (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
    let float = |p: Point| (p.0 as f64, p.1 as f64);
    let whole = |p: (f64, f64)| ((p.0 + 0.5).floor() as i32, (p.1 + 0.5).floor() as i32);
    let (before, after) = (mix(float(a), float(b)), mix(float(b), float(c)));
    let middle = whole(mix(before, after));
    [
        Some([a, whole(before), middle]),
        Some([middle, whole(after), c]),
    ]
}

/// Add the curve's edges, each within a 100th of a unit of it, or further
/// off where that takes more than `most` of them.
fn follow([a, b, c]: [(f64, f64); 3], most: i32, edges: &mut Vec<[(f64, f64); 2]>) {
    let bend = |a: f64, b: f64, c: f64| (a - 2.0 * b + c).abs();
    let bend = bend(a.0, b.0, c.0).max(bend(a.1, b.1, c.1));
    let steps = ((bend / 4.0 / 0.01).sqrt().ceil() as i32).clamp(1, most);
    let mut last = a;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let at = |a: f64, b: f64, c: f64| {
            (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * c
        };
        let next = if i == steps {
            c
        } else {
            (at(a.0, b.0, c.0), at(a.1, b.1, c.1))
        };
        edges.push([last, next]);
        last = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE: Dropout = Dropout::On {
        smart: false,
        stubs: false,
    };
    const SMART: Dropout = Dropout::On {
        smart: true,
        stubs: false,
    };
    const STUBS: Dropout = Dropout::On {
        smart: false,
        stubs: true,
    };

    /// The outlines through `shapes`' points filled in a cell of 6 rows
    /// above the baseline, from the column 0 to 7.
    fn drawn(shapes: &[&[Point]], dropout: Dropout) -> Vec<String> {
        let around = |s: &&[Point]| -> Vec<Segment> {
            let next = s.iter().cycle().skip(1);
            s.iter()
                .zip(next)
                .map(|(a, b)| Segment::Line(*a, *b))
                .collect()
        };
        let outline: Vec<Segment> = shapes.iter().flat_map(around).collect();
        let p = fill(&outline, dropout, 6, 6, 4096);
        assert_eq!((p.stride, p.clipped), (1, false));
        let lit = |r: u64, x: i32| x >= p.left && r >> (x - p.left) & 1 != 0;
        let row = |r: &u64| (0..8).map(|x| if lit(*r, x) { '#' } else { '.' }).collect();
        p.rows.iter().map(row).collect()
    }

    /// A pixel whose center is on the outline is lit on each side of it.
    #[test]
    fn centers_on_the_outline_are_lit() {
        let square: &[Point] = &[(32, 32), (32, 160), (160, 160), (160, 32)];
        let rows = [
            "........", "........", "........", "###.....", "###.....", "###.....",
        ];
        assert_eq!(drawn(&[square], Dropout::Off), rows);
        let less: &[Point] = &[(33, 33), (33, 159), (159, 159), (159, 33)];
        let rows = [
            "........", "........", "........", "........", ".#......", "........",
        ];
        assert_eq!(drawn(&[less], Dropout::Off), rows);
    }

    /// A slanted stroke thinner than a pixel has gaps without dropout
    /// control and none with it. The stroke doesn't go on past its first
    /// and last row, which makes those stubs.
    #[test]
    fn dropout_control_closes_a_thin_stroke() {
        let stroke: &[Point] = &[(20, 0), (250, 384), (270, 384), (40, 0)];
        let none = drawn(&[stroke], Dropout::Off);
        assert!(none[1..5].iter().any(|r| !r.contains('#')), "{none:?}");
        for dropout in [SIMPLE, SMART] {
            let rows = drawn(&[stroke], dropout);
            assert!(
                rows[1..5].iter().all(|r| r.contains('#')),
                "{dropout:?} {rows:?}"
            );
        }
        let rows = drawn(&[stroke], STUBS);
        assert!(rows.iter().all(|r| r.contains('#')), "{rows:?}");
    }

    /// The simple kind lights the pixel left of a stroke between two
    /// centers, the smart kind the one the stroke is in.
    #[test]
    fn smart_dropout_control_takes_the_nearer_pixel() {
        let stem = |x: i32| [(x, -64), (x, 448), (x + 20, 448), (x + 20, -64)];
        // The outer stems make the bitmap wide enough for both choices.
        let (first, middle, last) = (stem(20), stem(130), stem(400));
        let stems: [&[Point]; 3] = [&first, &middle, &last];
        assert_eq!(drawn(&stems, SIMPLE), vec!["##....#."; 6]);
        assert_eq!(drawn(&stems, SMART), vec!["#.#...#."; 6]);
    }

    /// A tip that ends between two centers is lit only with stubs.
    #[test]
    fn a_stub_is_lit_only_where_asked() {
        // A wedge from a bar up to a point: its last row of the wedge has
        // no crossing above.
        let wedge: &[Point] = &[
            (0, 0),
            (0, 64),
            (180, 64),
            (200, 240),
            (220, 64),
            (384, 64),
            (384, 0),
        ];
        let without = drawn(&[wedge], SIMPLE);
        let with = drawn(&[wedge], STUBS);
        let lit = |rows: &[String]| rows.concat().matches('#').count();
        assert!(lit(&with) > lit(&without), "{with:?} {without:?}");
    }

    /// A crafted font's glyph, whose outline goes from the top of a large
    /// cell to its bottom and back thousands of times, is left empty
    /// instead of taking memory for each crossing. One with as many points
    /// in a small cell is drawn.
    #[test]
    fn an_outline_with_too_many_crossings_is_empty() {
        let zigzag = |height: i32| -> Vec<Segment> {
            let at = |i: i32| (i % 640, i % 2 * height * 64);
            (0..60_000)
                .map(|i| Segment::Line(at(i), at((i + 1) % 60_000)))
                .collect()
        };
        for dropout in [Dropout::Off, STUBS] {
            let p = fill(&zigzag(250), dropout, 250, 250, 4096);
            assert!(p.rows.iter().all(|&r| r == 0));
            let p = fill(&zigzag(6), dropout, 6, 6, 4096);
            assert!(p.rows.iter().any(|&r| r != 0));
        }
    }

    /// A curve is filled up to its middle, past its ends' line.
    #[test]
    fn a_curve_is_followed() {
        let outline = [
            Segment::Curve((0, 0), (192, 512), (384, 0)),
            Segment::Line((384, 0), (0, 0)),
        ];
        let p = fill(&outline, Dropout::Off, 6, 6, 4096);
        let ones: Vec<u32> = p.rows.iter().map(|r| r.count_ones()).collect();
        assert_eq!(ones, [0, 0, 2, 4, 4, 6]);
    }
}
