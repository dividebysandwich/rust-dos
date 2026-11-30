//! The memory the queued jobs use, to tell when the workers have to meet.
//!
//! A worker draws the same rows of every job, in order, so jobs that share
//! memory keep their order where each word is on the same row of them
//! all. It isn't where a triangle takes texels from a buffer that is
//! drawn into (a Banshee's or Voodoo3's, whose texture units read the
//! frame buffer's memory), or where two buffers lie over each other: then
//! another worker may draw the word, and the workers meet between the two
//! jobs. A job that shares memory with itself that way is drawn whole, by
//! one worker.

use super::{Job, Word};
use crate::voodoo::backlog;
use crate::voodoo::mem::Vram;
use crate::voodoo::raster::{RasterState, Stride, TmuRaster, uses_local};

/// Buffers and ranges of texels kept. With more, the workers meet, and
/// the record starts again.
const BUFFERS: usize = 8;
const TEXTURES: usize = 64;

/// Bytes of the memory, first to past the last. An empty range is (0, 0),
/// which overlaps none.
pub(super) type Range = (u64, u64);

const EMPTY: Range = (0, 0);

fn overlap(a: Range, b: Range) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// A buffer's first word and how its rows lie in memory, which together
/// say what word each of its pixels is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    pub base: usize,
    pub stride: Stride,
}

impl Buffer {
    pub fn new(base: usize, stride: Stride) -> Self {
        Self { base, stride }
    }

    /// The bytes from the first of columns `columns` of rows `rows` to the
    /// last, in a memory of `size` bytes, or whole rows of tiles; all of
    /// the memory where the rows aren't known (None). Columns may reach
    /// past the rows' end. Nothing past the end of the memory is drawn.
    fn bytes(self, rows: Option<(i32, i32)>, columns: (i32, i32), size: u64) -> Range {
        let Some(rows) = rows else {
            return (0, size);
        };
        let [r0, r1, x0, x1] = [rows.0, rows.1, columns.0, columns.1].map(|v| v.max(0) as u64);
        if r0 >= r1 || x0 >= x1 {
            return EMPTY;
        }
        let words = self.stride.words as u64;
        let span = || {
            let (start, end) = if self.stride.tiled {
                let width = words.max(x1.div_ceil(64) * 2048);
                let last = ((r1 - 1) / 32).checked_mul(words)?;
                ((r0 / 32).checked_mul(words)?, last.checked_add(width)?)
            } else {
                let last = (r1 - 1).checked_mul(words)?;
                let first = r0.checked_mul(words)?;
                (first.checked_add(x0)?, last.checked_add(x1)?)
            };
            let byte = |word: u64| word.checked_add(self.base as u64)?.checked_mul(2);
            Some((byte(start)?, byte(end)?))
        };
        let (start, end) = span().unwrap_or((0, size));
        if start < end.min(size) {
            (start, end.min(size))
        } else {
            EMPTY
        }
    }

    /// Whether `word` is a pixel of the buffer's on the word's own row.
    fn holds(self, word: &Word) -> bool {
        let row = self.stride.row(word.row as usize);
        let at = (word.at as usize).checked_sub(self.base);
        let Some(at) = at.and_then(|at| at.checked_sub(row)) else {
            return false;
        };
        if self.stride.tiled {
            at % 2048 < 64 && at / 2048 < self.stride.words / 2048
        } else {
            at < self.stride.words
        }
    }
}

/// What a job uses of a buffer.
pub(super) struct Use {
    buffer: Buffer,
    written: bool,
    pub(super) range: Range,
}

type Uses = [Option<Use>; 2];

/// The colour buffer and the auxiliary buffer `st` draws with, if it does,
/// each with whether it is written. A fastfill reads neither. A triangle
/// reads the auxiliary buffer where its value matters: for a depth test
/// other than "never" and "always", and as alpha planes (fbzMode bit 18)
/// for blending. Other blending loads its value but doesn't use it
/// (`raster`), and a Banshee always has the buffer: its address and
/// stride can be left from earlier drawing, or unset.
pub(super) fn buffers(st: &RasterState, reads: bool) -> [Option<(Buffer, bool)>; 2] {
    let fbz = st.fbz_mode;
    let (color, depth) = (fbz & 1 << 9 != 0, fbz & 1 << 10 != 0);
    let blends = reads && st.alpha_mode & 1 << 4 != 0;
    let alpha = blends && fbz & 1 << 18 != 0;
    let tests = reads && fbz & 1 << 4 != 0 && (1..=6).contains(&((fbz >> 5) & 7));
    let aux = st.aux.filter(|_| depth || alpha || tests);
    [
        (color || blends).then_some((Buffer::new(st.dest, st.stride), color)),
        aux.map(|aux| (Buffer::new(aux, st.aux_stride), depth)),
    ]
}

/// The texture units of `st` that take texels from the frame buffer's
/// memory. A unit takes none (`raster`) where its lodmin is 8 or more or
/// its combine doesn't read its own texel, and unit 0 takes none where it
/// sends its configuration.
fn units(st: &RasterState) -> [Option<&TmuRaster>; 2] {
    let sends = [st.send_config.is_some(), false];
    [0, 1].map(|unit| {
        st.tmu[unit].as_ref().filter(|t| {
            t.lodmin < 8 << 8 && uses_local(t.mode) && !sends[unit] && t.ram.same(&st.fb)
        })
    })
}

/// The bytes unit `t` may take texels from, for `add`: those of each
/// level it reads, in two ranges where the level wraps around the memory.
/// The memory between two levels isn't read (`TmuRaster::texel_span`).
pub(super) fn texels(t: &TmuRaster, mut add: impl FnMut(Range)) {
    let wide = ((t.mode >> 8) & 0xF >= 8) as u32;
    let memory = t.mask as u64 + 1;
    let (first, last) = t.levels();
    for level in (first..=last).map(|level| t.level_read(level) as usize) {
        let texels = ((t.wmask >> level) + 1) as u64 * ((t.hmask >> level) + 1) as u64;
        let base = (t.lodoffset[level] & t.mask) as u64;
        // A 16-bit texel is read from an even byte.
        let (start, end) = (base & !1, base + (texels << wide));
        if end - start >= memory {
            add((0, memory));
        } else if end > memory {
            add((start, memory));
            add((0, end - memory));
        } else {
            add((start, end));
        }
    }
}

/// Add `range` to `ranges`, with those it touches or overlaps as one.
/// Memory between two ranges stays out of them.
pub(super) fn join(ranges: &mut Vec<Range>, range: Range) {
    let (mut start, mut end) = range;
    if ranges.iter().any(|&(a, b)| a <= start && end <= b) {
        return;
    }
    ranges.retain(|&(a, b)| {
        let touches = a <= end && start <= b;
        if touches {
            (start, end) = (start.min(a), end.max(b));
        }
        !touches
    });
    ranges.push((start, end));
}

/// The first column right of those a triangle can draw into, as
/// `backlog::spills` has it: 8194 at most, more than any buffer's rows.
fn reach(st: &RasterState, verts: &[(f32, f32); 3]) -> i32 {
    let reach = if verts.iter().all(|v| v.0.is_finite()) {
        let right = verts.iter().map(|v| v.0).fold(f32::MIN, f32::max);
        right.ceil().clamp(-8192.0, 8192.0) as i32 + 2
    } else {
        i32::MAX
    };
    if st.fbz_mode & 1 != 0 {
        reach.min(st.clip().1)
    } else {
        reach
    }
}

/// What triangles with clipping use, whatever their vertices, other than
/// the memory itself (`Record::memory`): `buffers`, the clip rectangle
/// where clipping is on, and `units`.
#[derive(PartialEq)]
struct State {
    buffers: [Option<(Buffer, bool)>; 2],
    clip: Option<(i32, i32, i32, i32)>,
    units: [Option<Unit>; 2],
}

/// Everything `texels` looks at in a unit.
#[derive(PartialEq)]
struct Unit {
    mask: u32,
    mode: u32,
    lodmin: i32,
    lodmax: i32,
    lodmask: u32,
    lodoffset: [u32; 9],
    wmask: i32,
    hmask: i32,
}

impl State {
    fn of(st: &RasterState) -> Self {
        let unit = |t: &TmuRaster| Unit {
            mask: t.mask,
            mode: t.mode,
            lodmin: t.lodmin,
            lodmax: t.lodmax,
            lodmask: t.lodmask,
            lodoffset: t.lodoffset,
            wmask: t.wmask,
            hmask: t.hmask,
        };
        Self {
            buffers: buffers(st, true),
            clip: (st.fbz_mode & 1 != 0).then(|| st.clip()),
            units: units(st).map(|t| t.map(unit)),
        }
    }
}

/// How a job goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Behind the jobs before it.
    Queued,
    /// The same, once the workers have met.
    Meet,
    /// In a batch of its own, between two meetings.
    Alone,
}

/// The memory used by the jobs since the workers last met or had nothing
/// left to draw.
#[derive(Default)]
pub struct Record {
    /// Where the memory is on the host. Not a `Vram`, which would keep
    /// the memory from being another's alone (`Vram::unique`).
    memory: usize,
    /// The buffers used, each with one range over all that was used of
    /// it, and the texels read. The ranges may hold more than was used.
    pub(super) buffers: Vec<(Buffer, Range)>,
    pub(super) textures: Vec<Range>,
    /// The texels of the job looked at.
    texels: Vec<Range>,
    /// The last job's state, where any triangle drawn with it uses only
    /// what the record has, and only pixels within its buffers' rows.
    last: Option<State>,
}

impl Record {
    /// Start again: every job so far is drawn before the next.
    pub fn clear(&mut self) {
        self.buffers.clear();
        self.textures.clear();
        self.last = None;
    }

    /// How `job` goes out after the jobs recorded, with what it uses added
    /// to the record.
    pub fn turn(&mut self, job: &Job) -> Turn {
        let fb = match job {
            Job::Triangle { st, .. } | Job::Fastfill { st, .. } => &st.fb,
            Job::Pixels { fb, .. } | Job::Rows { fb, .. } => fb,
            Job::Bytes { .. } | Job::Meet | Job::Whole(_) => {
                self.clear();
                return Turn::Alone;
            }
            #[cfg(test)]
            Job::Panic | Job::Hold(_) | Job::HoldRow(..) => {
                self.last = None;
                return Turn::Queued;
            }
        };
        let memory = fb.as_mut_ptr() as usize;
        let mut moved = false;
        if memory != self.memory {
            moved = !self.buffers.is_empty() || !self.textures.is_empty();
            self.clear();
            self.memory = memory;
        }
        match self.turn_in(job, fb) {
            Turn::Queued if moved => Turn::Meet,
            turn => turn,
        }
    }

    /// `turn` for a job in the record's memory, `fb`.
    fn turn_in(&mut self, job: &Job, fb: &Vram) -> Turn {
        let size = fb.bytes() as u64;
        if let Job::Triangle { st, verts, .. } = job {
            return self.triangle(st, verts, size);
        }
        self.last = None;
        self.texels.clear();
        let mut words: &[Word] = &[];
        let (uses, right): (Uses, i32) = match job {
            Job::Fastfill {
                st, x0, x1, y0, y1, ..
            } => {
                let rows = backlog::buffer_rows(st, *y0, *y1);
                let uses = uses(buffers(st, false), rows, (*x0, *x1), size);
                (uses, *x1)
            }
            Job::Rows {
                base,
                rowpixels,
                rows,
                columns,
                ..
            } => {
                let int = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
                let rows = (int(rows.0 as usize), int(rows.1 as usize));
                let columns = (int(columns.0), int(columns.1));
                let buffer = Buffer::new(*base, Stride::linear(*rowpixels));
                let used = [Some((buffer, true)), None];
                (uses(used, Some(rows), columns, size), columns.1)
            }
            Job::Pixels {
                buffers, words: w, ..
            } => {
                words = w;
                let Some(uses) = words_in(buffers, w, size) else {
                    return self.alone();
                };
                (uses, 0)
            }
            _ => return Turn::Queued,
        };
        if !within_rows(uses.iter().flatten().map(|u| u.buffer), right) || self.own(&uses) {
            return self.alone();
        }
        let meet = self.conflicts(&uses, words);
        self.add(&uses, meet)
    }

    /// `turn` for a triangle. With clipping, what it uses is the whole
    /// clip rectangle, so that the next triangles drawn with the same
    /// state use nothing more and needn't be looked at. Where that
    /// overlaps something, and without clipping, it is the triangle's own
    /// rows.
    fn triangle(&mut self, st: &RasterState, verts: &[(f32, f32); 3], size: u64) -> Turn {
        let state = State::of(st);
        if self.last.as_ref() == Some(&state) {
            return Turn::Queued;
        }
        self.last = None;
        self.texels.clear();
        for t in units(st).into_iter().flatten() {
            texels(t, |range| join(&mut self.texels, range));
        }
        let used = state.buffers;
        let in_rows = |right| within_rows(used.iter().flatten().map(|u| u.0), right);
        let reach = reach(st, verts);
        if !in_rows(reach) {
            return self.alone();
        }
        let mut columns = (0, reach);
        if let Some((left, right, low, high)) = state.clip {
            let uses = uses(used, Some((low, high)), (left, right), size);
            if !self.own(&uses) && !self.conflicts(&uses, &[]) {
                let turn = self.add(&uses, false);
                // Another triangle may reach further right than this one.
                self.last = in_rows(right).then_some(state);
                return turn;
            }
            columns.0 = left;
        }
        let uses = uses(used, backlog::triangle_rows(st, verts), columns, size);
        if self.own(&uses) {
            return self.alone();
        }
        let meet = self.conflicts(&uses, &[]);
        self.add(&uses, meet)
    }

    /// The job at hand is drawn whole.
    fn alone(&mut self) -> Turn {
        self.clear();
        Turn::Alone
    }

    /// Whether the job at hand shares memory between its own rows: it
    /// writes a buffer its texels are in, or one that lies over the other
    /// it uses.
    fn own(&self, uses: &Uses) -> bool {
        let over = |u: &Use| u.written && self.texels.iter().any(|&t| overlap(t, u.range));
        uses.iter().flatten().any(over)
            || matches!(uses, [Some(a), Some(b)]
                if (a.written || b.written) && overlap(a.range, b.range))
    }

    /// Whether the job at hand may share memory with a job in the record
    /// on another row. Of a job of frame buffer writes, `words` are all
    /// that its buffers' ranges hold.
    fn conflicts(&self, uses: &Uses, words: &[Word]) -> bool {
        let written = |t: Range| {
            let word = |w: &Word| overlap(t, (2 * w.at as u64, 2 * w.at as u64 + 2));
            words.is_empty() || words.iter().any(word)
        };
        let drawn = |t: &Range| self.buffers.iter().any(|&(_, range)| overlap(*t, range));
        self.texels.iter().any(drawn)
            || uses.iter().flatten().any(|u| {
                let read = |&t: &Range| overlap(t, u.range) && written(t);
                let other = |&(buffer, range): &(Buffer, Range)| {
                    buffer != u.buffer && overlap(u.range, range)
                };
                self.textures.iter().any(read) || self.buffers.iter().any(other)
            })
    }

    /// Add what the job at hand uses, after a meeting where it needs one
    /// (`meet`) or the record is full.
    fn add(&mut self, uses: &Uses, meet: bool) -> Turn {
        if meet {
            self.clear();
        }
        if self.insert(uses) {
            return if meet { Turn::Meet } else { Turn::Queued };
        }
        self.clear();
        self.insert(uses);
        Turn::Meet
    }

    /// Put what the job at hand uses in the record; false if that is more
    /// than the record keeps.
    fn insert(&mut self, uses: &Uses) -> bool {
        for u in uses.iter().flatten().filter(|u| u.range != EMPTY) {
            match self.buffers.iter_mut().find(|b| b.0 == u.buffer) {
                Some((_, range)) => {
                    *range = (range.0.min(u.range.0), range.1.max(u.range.1));
                }
                None => self.buffers.push((u.buffer, u.range)),
            }
        }
        for &range in &self.texels {
            join(&mut self.textures, range);
        }
        self.buffers.len() <= BUFFERS && self.textures.len() <= TEXTURES
    }
}

/// `used` buffers with the bytes of rows `rows` and columns `columns`.
pub(super) fn uses(
    used: [Option<(Buffer, bool)>; 2],
    rows: Option<(i32, i32)>,
    columns: (i32, i32),
    size: u64,
) -> Uses {
    used.map(|used| {
        used.map(|(buffer, written)| Use {
            buffer,
            written,
            range: buffer.bytes(rows, columns, size),
        })
    })
}

/// Whether the columns left of `right` are within the rows of each of
/// `buffers`. Those past them are other rows' words, which other workers
/// draw.
fn within_rows(mut buffers: impl Iterator<Item = Buffer>, right: i32) -> bool {
    buffers.all(|buffer| right.max(0) as usize <= buffer.stride.pixels())
}

/// What `words` use of `buffers`: each buffer's bytes from its first word
/// to its last. None if a word isn't in one of them on its own row.
fn words_in(buffers: &[Option<Buffer>; 2], words: &[Word], size: u64) -> Option<Uses> {
    let mut uses: Uses = buffers.map(|buffer| {
        buffer.map(|buffer| Use {
            buffer,
            written: true,
            range: EMPTY,
        })
    });
    // Past the end of the memory, nothing is written.
    for word in words.iter().filter(|w| 2 * (w.at as u64) < size) {
        let held = uses.iter_mut().flatten().find(|u| u.buffer.holds(word))?;
        let at = 2 * word.at as u64;
        held.range = if held.range == EMPTY {
            (at, at + 2)
        } else {
            (held.range.0.min(at), held.range.1.max(at + 2))
        };
    }
    Some(uses)
}
