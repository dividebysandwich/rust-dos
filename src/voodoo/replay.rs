//! A few pixels the program reads from a colour buffer that only the
//! OpenGL renderer has drawn into, drawn here in software instead of read
//! back from the GPU.
//!
//! Test Drive 4 reads two pixels where the sun is, before and after the
//! cars and the scenery that may hide it, and compares them. A read back
//! waits until the GPU has drawn all that came before it, twice a frame,
//! while the emulated processor stands still.
//!
//! While a program reads its frames so, the triangles and fills left to
//! the renderer are kept in a list as well, from the frame's first fill
//! on. A read then goes through the list for the pixels it is of, with
//! the software rasterizer, which draws them as the card does. All a kept
//! triangle costs is its copy, and a read costs the triangles over its
//! pixels, a few tens of them.
//!
//! The list has to have all that was drawn there. Where it hasn't
//! (`WHY`), the pixels are read back as before, and after a few frames of
//! that no list is kept for a while.

use super::mem::Vram;
use super::raster::{self, RasterState, Stats, Stride};
use super::texture::{PAGE_SHIFT, Tmu};
use super::tracker::PAGE;
use super::workers::Job;
use super::{Voodoo, backlog};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The most bytes a read may be of, a dword from any byte on.
const SPOT: u32 = 8;

/// Frames a list is kept for after a read.
const LISTEN: u32 = 60;

/// The reads of one frame past which the program is taken to read more
/// than a few pixels.
const READS: u32 = 16;

/// The jobs a list holds.
const JOBS: usize = 16384;

/// The most frames without a list after reads it couldn't serve.
const REST: u32 = 1024;

/// Frames with all their reads served after which one failure counts as
/// the odd one out (`Replay::soon`).
const TRUSTED: u32 = 30;

/// The width of the buffers a list draws into, which have one row.
const WIDTH: usize = 4096;

/// A job left to the renderer, with how often the texture units' memory
/// had been written when it was drawn (`Tmu::writes`).
struct Kept {
    job: Job,
    writes: [u32; 2],
}

/// The pixels of a read: `n` of them from column `x` on in row `y` of the
/// colour buffer at word `dest`.
#[derive(Clone, Copy, Debug)]
struct Spot {
    dest: usize,
    x: usize,
    n: usize,
    y: i32,
}

/// The list of what the renderer alone drew, for reads of a few pixels.
#[derive(Default)]
pub struct Replay {
    /// Frames a list is still kept for, 0 for none.
    frames: u32,
    /// The list had a frame's start since it is kept.
    begun: bool,
    /// Frames until a read may start a list again, and how many the last
    /// failure took.
    rest: u32,
    back: u32,
    /// Frames whose reads were all served since the last failure, and
    /// whether that one came after `TRUSTED` of them.
    good: u32,
    trusted: bool,
    /// Frames in a row with reads and none of them served.
    empty: u32,
    /// The program's reads in this frame, and those of them served.
    reads: u32,
    here: u32,
    /// A frame ended, and the next one's first fill hasn't come.
    ended: bool,
    /// The list has all that was drawn since a frame's first fill, which
    /// all went into this colour buffer, None until something drew
    /// colours, and this auxiliary one.
    whole: bool,
    dest: Option<usize>,
    aux: Option<usize>,
    jobs: Vec<Kept>,
    /// The first of the last fills in a row in the list, and whether a
    /// colour was drawn since: another frame may begin there.
    fills: usize,
    drawn: bool,
    /// Why the list lost some of the frame, if it did.
    lost: &'static str,
    /// `Mirror::others` when the list began.
    others: u64,
    /// The row of pixels the list is drawn into: colours, then depths.
    row: Option<Vram>,
    /// Reads served, and those that weren't by why.
    served: u64,
    failed: BTreeMap<&'static str, u64>,
    /// With `RUST_DOS_CHECK_PIXEL_READS`, both values of each read.
    check: Check,
}

/// How the pixels drawn here compare with the GPU's.
#[derive(Default)]
struct Check {
    reads: u64,
    /// Reads whose values differ, and the most any colour of a pixel does.
    differ: u64,
    most: u32,
    /// Reads of the same address in one frame, and those of which one
    /// source says the pixels are unchanged and the other doesn't.
    again: u64,
    answers: u64,
    /// The frame's reads so far: the last values at each address.
    last: BTreeMap<u32, (Vec<u16>, Vec<u16>)>,
}

/// Whether `RUST_DOS_PIXEL_READS=0` leaves the lists out, to compare.
fn off() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("RUST_DOS_PIXEL_READS").is_ok_and(|v| v == "0"))
}

impl Check {
    fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("RUST_DOS_CHECK_PIXEL_READS").is_some())
    }

    fn compare(&mut self, start: u32, here: Vec<u16>, gpu: Vec<u16>) {
        self.reads += 1;
        self.differ += (here != gpu) as u64;
        let colours = |p: u16| [p >> 11, p >> 5 & 0x3F, p & 0x1F];
        for (&a, &b) in here.iter().zip(&gpu) {
            for (a, b) in colours(a).into_iter().zip(colours(b)) {
                self.most = self.most.max(a.abs_diff(b) as u32);
            }
        }
        if let Some((h, g)) = self.last.get(&start) {
            self.again += 1;
            self.answers += ((*h == here) != (*g == gpu)) as u64;
        }
        if std::env::var_os("RUST_DOS_CHECK_PIXEL_READS").is_some_and(|v| v == "log") {
            eprintln!("[3DFX] pixels at {start:06X}: {here:04X?}, OpenGL {gpu:04X?}");
        }
        self.last.insert(start, (here, gpu));
    }
}

impl Replay {
    /// Whether the jobs left to the renderer go into the list.
    pub fn keeps(&self) -> bool {
        self.frames > 0
    }

    /// Keep a list from the next frame on, unless reads failed lately.
    fn listen(&mut self) {
        if self.rest == 0 {
            self.frames = LISTEN;
        }
    }

    /// The card shows the next frame.
    pub fn shown(&mut self) {
        // Only a frame whose reads were all served ends a row of
        // failures: a program that reads whole frames has its first reads
        // served in each.
        if self.here > 0 && self.here == self.reads {
            self.back = 0;
            self.good += 1;
        }
        // After a failure, a list serves the reads from the second frame
        // on, if frames begin with a fill.
        if self.here > 0 {
            self.empty = 0;
        } else if self.reads > 0 {
            self.empty += 1;
            self.trusted &= self.empty <= 2;
        }
        (self.reads, self.here) = (0, 0);
        self.ended = true;
        self.check.last.clear();
        self.rest = self.rest.saturating_sub(1);
        if self.frames > 0 {
            self.frames -= 1;
            if self.frames == 0 {
                self.stop();
            }
        }
    }

    /// No list from here on.
    fn stop(&mut self) {
        self.frames = 0;
        self.begun = false;
        self.whole = false;
        self.jobs = Vec::new();
    }

    /// The list doesn't have all of the frame, by `why`.
    pub fn lose(&mut self, why: &'static str) {
        if self.whole {
            self.lost = why;
        }
        self.whole = false;
        self.jobs.clear();
    }

    /// Whether a triangle, or a fill if `fill`, goes into the list: the
    /// first fill after a frame's end starts it.
    fn takes(&self, fill: bool) -> bool {
        self.whole || fill && self.ended
    }

    /// `job` was left to the renderer.
    fn keep(&mut self, job: Job, tmus: &[Tmu], others: u64) {
        let (st, dest) = match &job {
            Job::Triangle { st, .. } => (st, Some(st.dest)),
            Job::Fastfill { st, .. } => {
                if self.ended {
                    self.jobs.clear();
                    (self.ended, self.whole, self.others) = (false, true, others);
                    (self.dest, self.aux) = (None, st.aux);
                    self.begun = true;
                    (self.lost, self.fills, self.drawn) = ("", 0, false);
                }
                // A fill of the depth alone has no colour buffer
                // (`fastfill`).
                (st, (st.fbz_mode & (1 << 9) != 0).then_some(st.dest))
            }
            _ => return self.lose("other"),
        };
        if matches!(job, Job::Fastfill { .. })
            && !matches!(self.jobs.last(), Some(k) if matches!(k.job, Job::Fastfill { .. }))
        {
            (self.fills, self.drawn) = (self.jobs.len(), false);
        }
        let same = dest.is_none() || self.dest.is_none() || dest == self.dest;
        if !same && !self.drawn {
            // The next frame goes into another buffer before the card
            // shows this one. The list goes on with it: what was there
            // before counts as unknown.
            self.jobs.drain(..self.fills);
            self.fills = 0;
            self.dest = dest;
        } else if !same || st.aux != self.aux {
            return self.lose("buffers");
        }
        self.drawn |= dest.is_some();
        if self.jobs.len() >= JOBS {
            return self.lose("long");
        }
        self.dest = self.dest.or(dest);
        let writes = std::array::from_fn(|unit| tmus.get(unit).map_or(0, |t| t.writes));
        self.jobs.push(Kept { job, writes });
    }

    /// The values of the pixels of `spot`, or why the list can't tell.
    fn draw(
        &mut self,
        spot: Spot,
        tmus: &[Tmu],
        unheard: impl Fn(u32, u32) -> bool,
    ) -> Result<Vec<u16>, &'static str> {
        if !self.whole {
            return Err(if self.lost.is_empty() {
                "list"
            } else {
                self.lost
            });
        }
        if self.dest != Some(spot.dest) {
            return Err("buffers");
        }
        let row = self.row.get_or_insert_with(|| Vram::new(WIDTH * 4));
        let over: Vec<&Kept> = self.jobs.iter().filter(|k| meets(&k.job, spot)).collect();
        for kept in &over {
            if !texels_kept(kept, tmus, &unheard) {
                return Err("texture");
            }
        }
        // What the pixels had before the first job over them isn't known:
        // no matter where the same comes out from black and from white.
        let black = draw_over(&over, spot, row, 0)?;
        let filled = match over.first().map(|k| &k.job) {
            Some(Job::Fastfill { st, x0, x1, .. }) => {
                let all = *x0 <= spot.x as i32 && (spot.x + spot.n) as i32 <= *x1;
                all && st.fbz_mode & (1 << 9) != 0
            }
            _ => false,
        };
        if !filled && draw_over(&over, spot, row, 0xFFFF)? != black {
            return Err("colour");
        }
        Ok(black)
    }

    /// The program reads up to `SPOT` bytes that only the renderer has:
    /// whether the list may serve it.
    fn asked(&mut self) -> bool {
        if self.rest > 0 {
            return false;
        }
        self.reads += 1;
        if self.reads > READS {
            self.fail("many");
            return false;
        }
        self.listen();
        // A list that has no frame's start yet isn't one that failed.
        self.begun
    }

    /// Whether the lists are likely to serve the reads again shortly: they
    /// did for a while, and failed once since. The few waits until then
    /// don't call for drawing whole periods here too (`gpu_wait`).
    pub fn soon(&self) -> bool {
        self.trusted
    }

    /// The list gave the read's pixels.
    fn serve(&mut self) {
        self.served += 1;
        self.here += 1;
    }

    fn fail(&mut self, why: &'static str) {
        *self.failed.entry(why).or_default() += 1;
        self.trusted = self.good >= TRUSTED;
        self.good = 0;
        self.back = (self.back * 2 + 1).min(REST);
        self.rest = self.back;
        self.stop();
    }

    /// For `/api/status`.
    pub fn describe(&self) -> serde_json::Value {
        let mut v = serde_json::json!({ "served": self.served, "read_back": self.failed });
        if Check::on() {
            let c = &self.check;
            v["checked"] = serde_json::json!({
                "reads": c.reads, "differ": c.differ, "most": c.most,
                "again": c.again, "answers_differ": c.answers,
            });
        }
        v
    }
}

/// Whether `job` may draw into the pixels of `spot`.
fn meets(job: &Job, spot: Spot) -> bool {
    let (rows, columns) = match job {
        Job::Triangle { st, verts, .. } => {
            let xs = verts.map(|v| v.0);
            let all = xs.iter().all(|x| x.is_finite());
            let left = xs.iter().fold(f32::INFINITY, |a, &x| a.min(x)) - 1.0;
            let right = xs.iter().fold(f32::NEG_INFINITY, |a, &x| a.max(x)) + 1.0;
            let columns = all.then_some((left, right));
            (backlog::triangle_rows(st, verts), columns)
        }
        Job::Fastfill {
            st, x0, x1, y0, y1, ..
        } => {
            let columns = Some((*x0 as f32, *x1 as f32));
            (backlog::fill_rows(st, *y0, *y1), columns)
        }
        _ => return true,
    };
    let (x, end) = (spot.x as f32, (spot.x + spot.n) as f32);
    rows.is_none_or(|(top, bottom)| top <= spot.y && spot.y < bottom)
        && columns.is_none_or(|(left, right)| left < end && x < right)
}

/// Whether the texels `kept` draws with are still in the memory: none of
/// their pages was written since, as far as the texture units heard
/// (`Tmu::page_writes`), and `unheard` knows of no write to them that the
/// units didn't hear of.
fn texels_kept(kept: &Kept, tmus: &[Tmu], unheard: impl Fn(u32, u32) -> bool) -> bool {
    let Job::Triangle { st, texcount, .. } = &kept.job else {
        return true;
    };
    (0..(*texcount).min(2)).all(|unit| {
        let Some(t) = st.tmu[unit].as_ref().filter(|t| t.lodmin < 8 << 8) else {
            return true;
        };
        let Some(tmu) = tmus.get(unit) else {
            return false;
        };
        let (start, end) = t.texel_span();
        let (first, last) = (start >> PAGE_SHIFT, end.saturating_sub(1) >> PAGE_SHIFT);
        let pages = tmu.page_writes.get(first as usize..=last as usize);
        // Writes count up (wrapping).
        let later = |w: &u32| w.wrapping_sub(kept.writes[unit]) as i32 > 0;
        pages.is_some_and(|pages| !pages.iter().any(later)) && !unheard(start as u32, end as u32)
    })
}

/// Draw the pixels of `spot` with `jobs` into `row`, over `before`: their
/// colours after, or why they can't be known.
fn draw_over(
    jobs: &[&Kept],
    spot: Spot,
    row: &Vram,
    before: u16,
) -> Result<Vec<u16>, &'static str> {
    let (x0, x1) = (spot.x, spot.x + spot.n);
    row.fill(x0..x1, before);
    let mut depth = false;
    // The registers of the last triangle, drawing into the row.
    let mut last: Option<(&Arc<RasterState>, RasterState)> = None;
    let mut stats = Stats::default();
    for kept in jobs {
        let (Job::Triangle { st, .. } | Job::Fastfill { st, .. }) = &kept.job else {
            return Err("list");
        };
        if last.as_ref().is_none_or(|(of, _)| !Arc::ptr_eq(of, st)) {
            last = Some((st, into_row(st, row)));
        }
        let Some((_, to)) = &last else { continue };
        let flip = st.fbz_mode & (1 << 17) != 0;
        let on = |y: i32| raster::screen_y(st, y, flip) == spot.y;
        match &kept.job {
            Job::Triangle {
                p, verts, texcount, ..
            } => {
                if st.aux.is_some() && st.fbz_mode & backlog::USES_AUX != 0 && !depth {
                    return Err("depth");
                }
                let draw = raster::pipeline(raster::variant(to, *texcount), *texcount);
                let mut stipple = st.stipple;
                super::setup::render_triangle(*verts, |y, a, b| {
                    let (a, b) = (a.max(x0 as i32), b.min(x1 as i32));
                    if a < b && on(y) {
                        draw(to, p, y, a, b, &mut stipple, &mut stats);
                    }
                });
            }
            Job::Fastfill {
                dither,
                x0: a,
                x1: b,
                y0,
                y1,
                ..
            } => {
                let (a, b) = ((*a).max(x0 as i32), (*b).min(x1 as i32));
                for y in (*y0..*y1).filter(|&y| on(y)) {
                    if a < b {
                        raster::fastfill_row(to, dither, y, a, b, &mut stats);
                    }
                }
                let all = (a, b) == (x0 as i32, x1 as i32);
                depth |= all && st.fbz_mode & backlog::FILLS_AUX != 0;
            }
            _ => {}
        }
    }
    Ok((x0..x1).map(|x| row.get(x)).collect())
}

/// `st`, drawing every row of its buffers into the one of `row`.
fn into_row(st: &RasterState, row: &Vram) -> RasterState {
    RasterState {
        fb: row.clone(),
        dest: 0,
        aux: st.aux.map(|_| WIDTH),
        stride: Stride::linear(0),
        aux_stride: Stride::linear(0),
        ..st.clone()
    }
}

impl Voodoo {
    /// `job`, a fastfill if `fill` and else a triangle, was left to the
    /// renderer: into the list, if one is kept.
    #[inline]
    pub(crate) fn replay_keep(&self, fill: bool, job: impl FnOnce() -> Job) {
        if !self.replaying.get() || !self.replay.borrow().takes(fill) {
            return;
        }
        let others = self.mirror.borrow().as_ref().map_or(0, |m| m.others());
        self.replay.borrow_mut().keep(job(), &self.tmu, others);
    }

    /// Something else than a job of the list drew into the buffers.
    #[inline]
    pub(crate) fn replay_lose(&self, why: &'static str) {
        if self.replaying.get() {
            self.replay.borrow_mut().lose(why);
        }
    }

    /// The colour buffers go back to the GPU on trial (`Waits::cool`), as
    /// the program reads them: with a list, the reads needn't wait for it.
    pub(crate) fn replay_listen(&self) {
        let mut replay = self.replay.borrow_mut();
        replay.listen();
        self.replaying.set(replay.keeps());
    }

    /// The card shows the next frame.
    pub(crate) fn replay_shown(&mut self) {
        let replay = self.replay.get_mut();
        replay.shown();
        self.replaying.set(replay.keeps());
    }

    /// For tests of the reads that no list serves (`gpu_wait`): none is
    /// kept, until a state is loaded in a deterministic run.
    #[cfg(test)]
    pub(crate) fn replay_off(&mut self) {
        self.replay.get_mut().rest = u32::MAX;
    }

    /// `replay_read` for the dword at byte `at`, if only the renderer has
    /// any of it.
    pub(crate) fn replay_dword(&self, at: u32) -> bool {
        self.gpu_behind.get()
            && self
                .gpu
                .borrow()
                .tracker
                .buffers_in(at, at.saturating_add(4))
            && self.replay_read(at, at + 4)
    }

    /// The program reads bytes `start..end`, some of which only the
    /// renderer has: put those pixels, drawn here, into the memory if
    /// they are few and the list has them. The rows stay behind the
    /// renderer. False if they have to be read back.
    pub(crate) fn replay_read(&self, start: u32, end: u32) -> bool {
        if start >= end || end - start > SPOT || self.gpu_reads_whole() || off() {
            return false;
        }
        let asked = self.replay.borrow_mut().asked();
        self.replaying.set(self.replay.borrow().keeps());
        if !asked {
            return false;
        }
        let Some((spot, others)) = self.replay_spot(start, end) else {
            // Depths, or pixels of two rows.
            self.replay.borrow_mut().fail("place");
            self.replaying.set(false);
            return false;
        };
        let mut replay = self.replay.borrow_mut();
        let drawn = if others == replay.others {
            let gpu = self.gpu.borrow();
            // Only a Banshee's units read the memory the tracker tracks.
            let shared = self.banshee.is_some();
            replay.draw(spot, &self.tmu, |start, end| {
                let t = &gpu.tracker;
                shared && (t.unstamped_in(start, end) || t.changed_in(start, end))
            })
        } else {
            Err("other")
        };
        let drawn = match drawn {
            Ok(drawn) => drawn,
            Err(why) => {
                replay.fail(why);
                self.replaying.set(false);
                return false;
            }
        };
        replay.serve();
        drop(replay);
        // The software jobs still queued came before the list's: they go
        // into the memory first, not over these pixels.
        if self.workers_queue() {
            self.catch_up_workers();
        }
        let first = start as usize / 2;
        if Check::on() {
            self.gpu_catch_up_in(Some((start, end)));
            let gpu = (first..first + spot.n)
                .map(|at| self.fbi.ram.get(at))
                .collect();
            self.replay
                .borrow_mut()
                .check
                .compare(start, drawn.clone(), gpu);
            // The whole buffer is behind the renderer again, as without the
            // check: the frame's next reads are compared too, those of
            // other pixels in the rows that just came back among them.
            let key = self.mirror_layout();
            let buffer = key
                .as_ref()
                .and_then(|k| Some(k.bytes(k.color_at(spot.dest as u32 * 2)?)));
            let (first, last) = buffer.unwrap_or((start, end));
            self.gpu.borrow_mut().tracker.drawn_in_buffer(first, last);
            self.gpu_behind.set(true);
        }
        for (at, value) in (first..).zip(drawn) {
            self.fbi.ram.set(at, value);
        }
        if self.banshee.is_some() {
            // A triangle of the list may have texels there. Whole pages,
            // as each read may be of other pixels.
            let (first, last) = (start & !(PAGE - 1), end.next_multiple_of(PAGE));
            self.gpu.borrow_mut().tracker.drawn_in_memory(first, last);
        }
        true
    }

    /// The pixels bytes `start..end` are, if they are in one row of a
    /// colour buffer, and `Mirror::others`.
    fn replay_spot(&self, start: u32, end: u32) -> Option<(Spot, u64)> {
        let mirror = self.mirror.borrow();
        let mirror = mirror.as_ref()?;
        let key = mirror.layout()?;
        let words = start / 2..end.div_ceil(2);
        let (dest, x, y) = key.locate(words.start)?;
        let last = key.locate(words.end - 1)?;
        let n = words.end - words.start;
        if last != (dest, x + n - 1, y) || (x + n) as usize > WIDTH {
            return None;
        }
        let spot = Spot {
            dest: dest? as usize,
            x: x as usize,
            n: n as usize,
            y: y as i32,
        };
        Some((spot, mirror.others()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::gpu::{HOT_FRAMES, TestRenderer};
    use super::super::regs::*;
    use super::super::{Board, Now, Voodoo};
    use super::TRUSTED;

    fn write(v: &mut Voodoo, reg: usize, data: u32) {
        v.write((reg as u32) << 2, data, u32::MAX, Now::default());
    }

    /// A Voodoo2 set up for 640x480 as Glide sets it, whose reads get the
    /// pictures of a renderer that drew nothing (`TestRenderer`) if
    /// `linked`, and else what the software rasterizer draws.
    fn card(linked: bool) -> Voodoo {
        let mut v = Voodoo::with_workers(Board::Voodoo2, 1);
        v.reg[FBI_INIT1] = 10 << 4;
        v.reg[FBI_INIT2] = 150 << 11;
        // The texture units on.
        v.reg[FBI_INIT3] &= !(1 << 6);
        v.reg[FBI_INIT5] &= !(3 << 9);
        v.reg[FBI_INIT6] &= !(1 << 30);
        v.recompute_video_memory();
        if linked {
            v.set_mirror(true);
            v.set_software_picture(false);
            v.set_gpu_link(Some(Box::new(TestRenderer(Default::default()))));
            v.set_gpu_reads(true);
        }
        write(&mut v, LFB_MODE, 1 << 6);
        write(&mut v, CLIP_LEFT_RIGHT, 640);
        write(&mut v, CLIP_LOW_Y_HIGH_Y, 480);
        // Both units: 5-6-5, the largest level only, each with its own
        // texel for its colour and its alpha.
        let own = 1 << 12 | 1 << 18 | 1 << 21 | 1 << 27;
        write(&mut v, TEXTURE_MODE, 10 << 8 | 1 << 1 | 1 << 2 | own);
        write(&mut v, T_LOD, 0);
        v
    }

    struct Numbers(u32);

    impl Numbers {
        fn next(&mut self, below: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 >> 4) % below
        }
    }

    fn clear(v: &mut Voodoo, color: u32) {
        write(v, FBZ_MODE, 1 | 1 << 9 | 1 << 10 | 1 << 14);
        write(v, COLOR1, color);
        write(v, ZA_COLOR, 0xFFFF);
        write(v, FASTFILL_CMD, 0);
    }

    /// A triangle anywhere on the screen: textured or shaded, opaque or
    /// blended, tested against the depth and writing it or not.
    fn triangle(v: &mut Voodoo, n: &mut Numbers) {
        let depth = [0, 1 << 4 | 3 << 5, 1 << 4 | 3 << 5 | 1 << 10][n.next(3) as usize];
        write(v, FBZ_MODE, 1 | 1 << 8 | 1 << 9 | 1 << 14 | depth);
        write(
            v,
            ALPHA_MODE,
            [0, 1 << 4 | 1 << 8 | 5 << 12][n.next(2) as usize],
        );
        write(v, FBZ_COLOR_PATH, [0, 1 << 27 | 1][n.next(2) as usize]);
        for reg in [START_R, START_G, START_B, START_A] {
            write(v, reg, n.next(256) << 12);
        }
        for reg in [D_R_DX, D_G_DX, D_B_DX, D_R_DY, D_G_DY, D_B_DY] {
            write(v, reg, n.next(800).wrapping_sub(400) & 0xFF_FFFF);
        }
        write(v, START_Z, n.next(0xFFFF) << 12);
        write(v, START_S, n.next(64) << 18);
        write(v, START_T, n.next(64) << 18);
        write(v, D_S_DX, n.next(1 << 18));
        write(v, D_T_DY, n.next(1 << 18));
        for i in 0..3 {
            write(v, VERTEX_AX + 2 * i, n.next(640) << 4);
            write(v, VERTEX_AX + 2 * i + 1, n.next(480) << 4);
        }
        write(v, TRIANGLE_CMD, 0);
    }

    fn texel(v: &mut Voodoo, n: &mut Numbers) {
        let at = n.next(256) << 7 | n.next(128);
        v.texture_write(at, n.next(0x0FFF_FFFF));
    }

    /// Frames of random triangles on both cards, each with `reads` reads
    /// of the back buffer among them: the values read.
    fn frames(cards: &mut [Voodoo; 2], n: &mut Numbers, count: u32, reads: u32) -> [Vec<u32>; 2] {
        let mut values = [Vec::new(), Vec::new()];
        for _ in 0..count {
            let seed = n.next(u32::MAX) | 1;
            for (v, values) in cards.iter_mut().zip(&mut values) {
                let n = &mut Numbers(seed);
                clear(v, n.next(1 << 24));
                for _ in 0..reads {
                    for _ in 0..40 {
                        triangle(v, n);
                    }
                    values.push(v.lfb_read(n.next(480) << 9 | n.next(320)));
                }
                write(v, SWAPBUFFER_CMD, 0);
                v.take_mirror();
            }
        }
        values
    }

    fn served(v: &Voodoo) -> u64 {
        v.replay.borrow().served
    }

    #[test]
    fn pixels_read_in_a_frame_are_those_the_software_rasterizer_draws() {
        // Test Drive 4 reads two pixels of the back buffer, twice in some
        // frames. Two waits for the GPU hand its frames to software, and
        // from the period after on the reads are served without either.
        let mut cards = [card(true), card(false)];
        let n = &mut Numbers(0x1234_5678);
        for _ in 0..4000 {
            let at = Numbers(n.next(u32::MAX) | 1).0;
            for v in &mut cards {
                texel(v, &mut Numbers(at));
            }
        }
        frames(&mut cards, n, HOT_FRAMES + 2, 2);
        let before = (served(&cards[0]), cards[0].gpu_read_backs.get());
        let [here, card] = frames(&mut cards, n, 30, 2);
        assert_eq!(here, card);
        assert_eq!(served(&cards[0]), before.0 + 60);
        assert_eq!(cards[0].gpu_read_backs.get(), before.1, "nothing read back");
    }

    #[test]
    fn a_texture_written_after_a_triangle_drew_with_it_ends_the_list() {
        let mut v = card(true);
        let kept = |v: &mut Voodoo, change: bool| {
            write(v, SWAPBUFFER_CMD, 0);
            clear(v, 0);
            write(v, FBZ_MODE, 1 | 1 << 9 | 1 << 14);
            write(v, FBZ_COLOR_PATH, 1 << 27 | 1);
            for (i, (x, y)) in [(0, 0), (64, 0), (0, 64)].into_iter().enumerate() {
                write(v, VERTEX_AX + 2 * i, x << 4);
                write(v, VERTEX_AX + 2 * i + 1, y << 4);
            }
            write(v, TRIANGLE_CMD, 0);
            if change {
                v.texture_write(0, 0x1234_5678);
            }
            v.lfb_read(1 << 9 | 1);
        };
        kept(&mut v, false);
        kept(&mut v, false);
        assert_eq!(served(&v), 1);
        kept(&mut v, true);
        assert_eq!(served(&v), 1);
        assert_eq!(v.replay.borrow().failed["texture"], 1);
    }

    #[test]
    fn a_frame_written_by_the_processor_too_is_read_back() {
        let mut v = card(true);
        let frame = |v: &mut Voodoo, pixels: bool| {
            write(v, SWAPBUFFER_CMD, 0);
            clear(v, 0x40_8020);
            if pixels {
                write(v, LFB_MODE, 1 << 4);
                v.lfb_write(1 << 9 | 1, 0xF800_F800, !0);
                write(v, LFB_MODE, 1 << 6);
            }
            v.lfb_read(1 << 9 | 1);
        };
        frame(&mut v, false);
        frame(&mut v, false);
        assert_eq!(served(&v), 1);
        frame(&mut v, true);
        assert_eq!(served(&v), 1);
    }

    #[test]
    fn a_frame_that_fails_after_many_leaves_the_drawing_to_the_renderer() {
        let mut v = card(true);
        // Two reads a frame, each after something was drawn.
        let frame = |v: &mut Voodoo, pixels: bool| {
            write(v, SWAPBUFFER_CMD, 0);
            clear(v, 0x40_8020);
            if pixels {
                write(v, LFB_MODE, 1 << 4);
                v.lfb_write(1 << 9 | 1, 0xF800_F800, !0);
                write(v, LFB_MODE, 1 << 6);
            }
            write(v, FBZ_MODE, 1 | 1 << 9 | 1 << 14);
            write(v, FBZ_COLOR_PATH, 0);
            for (i, (x, y)) in [(0, 0), (64, 0), (0, 64)].into_iter().enumerate() {
                write(v, VERTEX_AX + 2 * i, x << 4);
                write(v, VERTEX_AX + 2 * i + 1, y << 4);
            }
            for red in 1..3 {
                write(v, START_R, red << 18);
                write(v, TRIANGLE_CMD, 0);
                v.lfb_read(1 << 9 | 1);
            }
            v.take_mirror();
        };
        let hot = |v: &Voodoo| v.gpu.borrow().tracker.any_hot();
        // Before any list served a read, two waits are enough.
        frame(&mut v, false);
        assert!(hot(&v));
        for _ in 0..2 * HOT_FRAMES + TRUSTED {
            frame(&mut v, false);
        }
        assert!(!hot(&v));
        // One failure, and the frame after it, which has no list yet.
        let before = served(&v);
        frame(&mut v, true);
        frame(&mut v, false);
        assert_eq!((hot(&v), served(&v)), (false, before));
        frame(&mut v, false);
        assert_eq!((hot(&v), served(&v)), (false, before + 2));
        // Another one soon after.
        frame(&mut v, true);
        assert!(hot(&v));
    }

    #[test]
    fn a_program_whose_frames_stop_beginning_with_a_fill_is_drawn_here_again() {
        let mut v = card(true);
        // Two reads a frame, each after something was drawn.
        let frame = |v: &mut Voodoo, fill: bool, pixels: bool| {
            write(v, SWAPBUFFER_CMD, 0);
            if fill {
                clear(v, 0x40_8020);
            }
            if pixels {
                write(v, LFB_MODE, 1 << 4);
                v.lfb_write(1 << 9 | 1, 0xF800_F800, !0);
                write(v, LFB_MODE, 1 << 6);
            }
            write(v, FBZ_MODE, 1 | 1 << 9 | 1 << 14);
            write(v, FBZ_COLOR_PATH, 0);
            for (i, (x, y)) in [(0, 0), (64, 0), (0, 64)].into_iter().enumerate() {
                write(v, VERTEX_AX + 2 * i, x << 4);
                write(v, VERTEX_AX + 2 * i + 1, y << 4);
            }
            for red in 1..3 {
                write(v, START_R, red << 18);
                write(v, TRIANGLE_CMD, 0);
                v.lfb_read(1 << 9 | 1);
            }
            v.take_mirror();
        };
        for _ in 0..2 * HOT_FRAMES + TRUSTED {
            frame(&mut v, true, false);
        }
        // Without a fill no list begins: the waits after the failure are
        // let off for a few frames, and then count.
        frame(&mut v, true, true);
        let hot = |v: &Voodoo| v.gpu.borrow().tracker.any_hot();
        assert!(!hot(&v));
        for _ in 0..4 {
            frame(&mut v, false, false);
        }
        assert!(hot(&v));
    }

    #[test]
    fn a_frame_the_blitter_filled_too_is_read_back() {
        // SGRAM fills drawn at once: a page of the back buffer, part of
        // its rows, which the recording takes as a snapshot, and the last
        // rows of the depth buffer with pages past it, which it takes as a
        // fill. `page` is the buffer's first one filled, `y` a row there.
        let cases = [(false, 0, 0x1FF, 1), (true, 140, 19 << 16 | 0x1FF, 449)];
        for (aux, page, size, y) in cases {
            let mut v = card(true);
            let frame = |v: &mut Voodoo, fill: bool| {
                write(v, SWAPBUFFER_CMD, 0);
                clear(v, 0x40_8020);
                if fill {
                    let back = v.fbi.rgboffs[v.fbi.backbuf as usize];
                    let buffer = if aux { v.fbi.auxoffs } else { back };
                    write(v, BLT_COLOR, 0xF800);
                    write(v, BLT_DST_XY, (buffer / 0x1000 + page) << 16);
                    write(v, BLT_SIZE, size);
                    write(v, BLT_COMMAND, 1 << 31 | 3);
                }
                // A depth test that nothing passes: no pixel changes, and
                // the rows are the renderer's again.
                write(v, FBZ_MODE, 1 | 1 << 4 | 1 << 9 | 1 << 14);
                let corners = [(0, y - 1), (64, y - 1), (0, y + 16)];
                for (i, (x, y)) in corners.into_iter().enumerate() {
                    write(v, VERTEX_AX + 2 * i, x << 4);
                    write(v, VERTEX_AX + 2 * i + 1, y << 4);
                }
                write(v, TRIANGLE_CMD, 0);
                v.lfb_read(y << 9 | 1);
            };
            frame(&mut v, false);
            frame(&mut v, false);
            assert_eq!(served(&v), 1, "row {y}");
            frame(&mut v, true);
            assert_eq!(served(&v), 1, "row {y}");
            assert_eq!(v.replay.borrow().failed["other"], 1, "row {y}");
        }
    }

    #[test]
    fn a_fill_of_one_of_two_pixels_read_leaves_the_other_unknown() {
        let mut v = card(true);
        let frame = |v: &mut Voodoo, left: u32| {
            write(v, SWAPBUFFER_CMD, 0);
            write(v, CLIP_LEFT_RIGHT, left << 16 | 640);
            clear(v, 0x40_8020);
            v.lfb_read(1 << 9 | 1);
        };
        frame(&mut v, 0);
        frame(&mut v, 0);
        assert_eq!(served(&v), 1);
        // Pixels 2 and 3 are read, and the clear starts at pixel 3.
        frame(&mut v, 3);
        assert_eq!(served(&v), 1);
        assert_eq!(v.replay.borrow().failed["colour"], 1);
    }

    #[test]
    fn a_program_that_reads_whole_frames_rests_longer_each_time() {
        let mut r = super::Replay::default();
        let frame = |reads: u32| {
            while r.rest > 0 {
                r.shown();
            }
            // The read that starts a list, and the frame that has one.
            assert!(!r.asked());
            r.shown();
            r.begun = true;
            for _ in 0..reads.min(super::READS) {
                assert!(r.asked());
                r.serve();
            }
            if reads > super::READS {
                assert!(!r.asked());
            }
            let rest = r.rest;
            r.shown();
            r.begun = false;
            rest
        };
        let many = super::READS + 1;
        let rests = [many, many, many, 2, many].map(frame);
        assert_eq!(rests, [1, 3, 7, 0, 1]);
    }

    #[test]
    fn a_program_that_reads_many_pixels_gets_no_list() {
        let mut v = card(true);
        for _ in 0..2 {
            write(&mut v, SWAPBUFFER_CMD, 0);
            clear(&mut v, 0);
            for x in 0..super::READS + 1 {
                v.lfb_read(1 << 9 | x);
                write(&mut v, FASTFILL_CMD, 0);
            }
        }
        assert!(!v.replaying.get());
        assert!(v.replay.borrow().jobs.is_empty());
    }
}
