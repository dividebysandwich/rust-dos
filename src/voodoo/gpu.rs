//! 2D operations a Banshee's or Voodoo3's OpenGL renderer does in its
//! copy of the card's memory, for the built-in Windows' DirectDraw and
//! Direct3D: a blit, a fill, a window's Present. The card records the
//! operation for the renderer and leaves its own memory as it was; the
//! pages the operation drew into are then the GPU's (`tracker`), and
//! whatever reads or writes the card's memory there (the program, GDI,
//! a blit done here, the software picture, a save state) has them read
//! back from the GPU first (`gpu_sync`). A blit whose pixels are read
//! again and again from the program goes on in software: the read back
//! would cost more than the blit.
//!
//! The renderer is in the front end, which hands the card a link to it
//! (`GpuLink`) while it draws the card's picture. The operations, and
//! everything recorded before them, go to the renderer as they come, so
//! that its copy of the memory is never behind the operations recorded:
//! a read back then only has to read.

use super::backlog::{self, Access};
use super::mirror::{
    Blit, BlitSource, BufferKey, BufferLoad, COLOR_BUFFERS, Command, LayoutKey, Plane, row_bytes,
    rows_of,
};
use super::raster::RasterState;
use super::tracker::{PAGE, Tracker};
use super::workers::{Buffer, Job, Word};
use super::{NONE, Voodoo};
use std::cell::Cell;

/// The bytes of the memory a job left to the renderer draws into, a range
/// for each buffer (`gpu_job_bytes`): the colour buffers and the auxiliary
/// buffer.
pub(crate) type JobBytes = [Option<(u32, u32)>; SLOTS];

/// The same for a triangle or a fastfill, which draws into one colour
/// buffer and the auxiliary buffer at most (`drawn_bytes`).
type DrawnBytes = [Option<(u32, u32)>; 2];

/// The buffers `ReadRows` and `JobBytes` keep apart: the colour buffers,
/// then the auxiliary buffer in slot `AUX_SLOT`.
const SLOTS: usize = COLOR_BUFFERS + 1;
const AUX_SLOT: usize = COLOR_BUFFERS;

/// Rows a bit each in `ReadRows`: up to 2,048 rows a buffer.
const ROW_WORDS: usize = 32;

/// What the reads back of the buffers (`gpu_catch_up_in`) covered, for
/// the debugger: whether a cache of the rows read, kept until something
/// draws over them, would have saved reads. Each buffer (the colour
/// buffers, then the auxiliary one) has a bit for each of its rows that
/// was drawn since it was last read. Until the first read every bit is
/// set and nothing marks them, so a program that reads nothing back pays
/// nothing.
pub(crate) struct ReadRows {
    drawn: [[u64; ROW_WORDS]; SLOTS],
    armed: bool,
    /// Rows read back, summed over the reads.
    pub rows: u64,
    /// Reads of part of a buffer rather than all its rows.
    pub partial: u64,
    /// Rows read that were drawn since the last read of their buffer,
    /// and those that weren't, which a cache would have had.
    pub drawn_rows: u64,
    pub undrawn_rows: u64,
}

impl Default for ReadRows {
    fn default() -> Self {
        Self {
            drawn: [[!0; ROW_WORDS]; SLOTS],
            armed: false,
            rows: 0,
            partial: 0,
            drawn_rows: 0,
            undrawn_rows: 0,
        }
    }
}

impl ReadRows {
    /// The words of a buffer's bits that rows `top..bottom` are in, with
    /// the mask of each.
    fn words(top: u32, bottom: u32) -> impl Iterator<Item = (usize, u64)> {
        let end = 64 * ROW_WORDS as u32;
        let (top, bottom) = (top.min(end), bottom.min(end));
        (top / 64..bottom.div_ceil(64)).map(move |w| {
            let lo = (w * 64).max(top) - w * 64;
            let hi = (w * 64 + 64).min(bottom) - w * 64;
            let mask = if hi - lo == 64 {
                !0
            } else {
                ((1u64 << (hi - lo)) - 1) << lo
            };
            (w as usize, mask)
        })
    }

    /// Whether drawing has to be marked: something was read back.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Rows `top..bottom` of buffer `slot` were drawn.
    pub fn mark(&mut self, slot: usize, (top, bottom): (u32, u32)) {
        for (w, mask) in Self::words(top, bottom) {
            self.drawn[slot][w] |= mask;
        }
    }

    /// Rows `top..bottom` of buffer `slot`, of `height`, were read back.
    pub fn read(&mut self, slot: usize, (top, bottom): (u32, u32), height: u32) {
        self.armed = true;
        let rows = bottom.saturating_sub(top) as u64;
        self.rows += rows;
        if top > 0 || bottom < height {
            self.partial += 1;
        }
        let mut drawn = 0;
        for (w, mask) in Self::words(top, bottom) {
            drawn += (self.drawn[slot][w] & mask).count_ones() as u64;
            self.drawn[slot][w] &= !mask;
        }
        let drawn = drawn.min(rows);
        self.drawn_rows += drawn;
        self.undrawn_rows += rows - drawn;
    }
}

/// The OpenGL renderer, as the card reaches it between frames.
pub trait GpuLink {
    /// Whether the renderer is there and keeps a copy of the card's
    /// memory to do 2D operations in.
    fn ready(&self) -> bool;

    /// Do `commands`, the recording so far, now.
    fn run(&mut self, commands: Vec<Command>);

    /// Have the GPU start on what `run` gave it, without waiting for more.
    fn start(&mut self) {}

    /// Bytes of the renderer's copy of the card's memory from byte `at`
    /// on, into `out`. False, with `out` as it was, if the renderer has
    /// no copy to read them from (it went).
    fn read(&mut self, at: u32, out: &mut [u8]) -> bool;

    /// Rows `top..bottom` of a buffer's pixels as the renderer drew them,
    /// at the card's resolution, row by row from the top: colour buffer
    /// `dest` (its word offset) in 5-6-5, or with None the depth buffer.
    /// False, with `out` as it was, if it has no such buffer or `out`
    /// isn't the rows' size.
    fn read_buffer(&mut self, _dest: Option<u32>, _rows: (u32, u32), _out: &mut [u16]) -> bool {
        false
    }

    /// The renderer's shader programs made for the registers of a draw:
    /// those there are, those being compiled, and how many were. None
    /// where it has only the common one.
    fn programs(&self) -> Option<[u64; 5]> {
        None
    }
}

/// The renderer's copy of the memory, as the card keeps track of it.
#[derive(Default)]
pub struct Gpu {
    pub(super) tracker: Tracker,
    /// The program's waits for the GPU's 3D (`Voodoo::gpu_wait`).
    waits: Waits,
    link: Option<Box<dyn GpuLink>>,
    /// Why the front end gives the card no link (`set_gpu_link_problem`).
    link_problem: Option<String>,
    /// Host time the card stood still for what the renderer read back,
    /// its drawing before that included.
    read_time: std::time::Duration,
    /// Pages read back from the GPU, for `/api/status`.
    read_back: u64,
    /// 2D operations done on the GPU.
    blits: u64,
    /// Commands of a Banshee's 2D engine drawn on the GPU (`banshee_2d_gpu`).
    pub(super) engine: u64,
    /// Those commands, and the ones left to the CPU, by kind.
    pub(super) engine_counts: EngineCounts,
    /// 2D operations left to the CPU as the program reads or writes
    /// where they draw (the tracker's hot pages).
    pub(super) hot: u64,
    /// Frames since the hot pages last cooled.
    frames: u32,
    /// The period of `HOT_MS` a deterministic run is in, None until its
    /// first tick, and again from a load to the tick after it.
    period: Option<u64>,
    /// Pages only the GPU had were lost, which the log said.
    lost: bool,
    /// Batches of jobs handed over as the program built a frame
    /// (`Voodoo::gpu_batch`).
    batches: u64,
}

/// What needs rows of the 3D buffers back from the GPU
/// (`Voodoo::gpu_catch_up_rows`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    /// The program, with its processor.
    Program,
    /// The program's writes, and what the card's 2D engine reads and
    /// writes.
    Other,
    /// The emulator itself.
    Host,
}

/// The program's waits for the GPU to give back rows of the colour
/// buffers, in the frame it draws (`Voodoo::gpu_wait`), and how long the
/// buffers stay with software when there are too many of them.
#[derive(Default)]
struct Waits {
    /// The program waited in this frame.
    waited: bool,
    /// Something was drawn into the 3D buffers since the last wait.
    drawn: bool,
    /// The first byte of the buffer that wait was for.
    buffer: Option<u32>,
    /// The reads back of that buffer with nothing drawn in between.
    reads: u32,
    /// The rows the program asked for in this frame.
    rows: u32,
    /// Frames, this one included, in which a job or a write that reads
    /// the buffers here (`Voodoo::flush_drawn_here`) counts as a wait.
    flushed: u32,
    /// Colour buffers turned hot for the program's waits, and aren't on
    /// trial since (`cool`).
    turned: bool,
    /// Periods they stay hot from here on while the program reads them.
    left: u32,
    /// The same from the next time they turn hot.
    hold: u32,
    /// Frames, this one included, that the program is taken to read whole,
    /// as it did one lately (`WHOLE_FRAMES`).
    whole: u32,
    /// The jobs left to the GPU since the last batch (`BATCH`).
    jobs: u32,
}

/// Reads back of a buffer with nothing drawn in between after which all of
/// it comes back (`Voodoo::gpu_wait`): more than the source and the
/// destination of a copy.
const MANY_READS: u32 = 3;

/// The most rows a program reads in a frame before the whole buffer comes
/// back: two bands of tiles.
const FEW_ROWS: u32 = 64;

/// Frames that go to the GPU in batches once a program read a whole
/// buffer, the one it read included. In the first half of them, the first
/// read of a buffer brings back all of it. In the second half its reads
/// are counted again, and a frame it still reads whole starts them anew.
pub(crate) const WHOLE_FRAMES: u32 = 30;

/// The jobs of a batch (`Voodoo::gpu_batch`): MechWarrior 3's frames in a
/// fight have about 1500.
pub(crate) const BATCH: u32 = 200;

/// The most periods `Waits::hold` counts.
const HOLD: u32 = 7;

impl Waits {
    /// The card shows the next frame.
    fn frame(&mut self) {
        self.waited = false;
        self.drawn = false;
        self.buffer = None;
        self.rows = 0;
        self.flushed = self.flushed.saturating_sub(1);
        self.whole = self.whole.saturating_sub(1);
        self.jobs = 0;
    }

    /// Colour buffers turn hot.
    fn turn_hot(&mut self) {
        self.whole = 0;
        if !std::mem::replace(&mut self.turned, true) {
            self.left = self.hold;
            self.hold = (self.hold * 2 + 1).min(HOLD);
        }
    }

    /// A period of the hot pages ended. Whether the colour buffers go
    /// back to the GPU though the program reads them, to see if it still
    /// waits too often: after one period hot, and each time that it does,
    /// after about twice as many, up to `HOLD` + 1.
    fn cool(&mut self) -> bool {
        if self.left > 0 {
            self.left -= 1;
            return false;
        }
        if !self.turned {
            self.hold = 0;
        }
        std::mem::take(&mut self.turned)
    }
}

/// For `/api/status`: the commands of a Banshee's 2D engine whose bytes
/// were newer on the GPU (`banshee_2d_gpu`).
#[derive(Default)]
pub(crate) struct EngineCounts {
    /// Those drawn on the GPU, by how.
    pub drawn: std::collections::BTreeMap<&'static str, u64>,
    /// Those drawn on the GPU, by the destination's format.
    pub formats: std::collections::BTreeMap<String, u64>,
    /// Those left to the CPU, by why.
    pub left: std::collections::BTreeMap<&'static str, u64>,
}

/// Frames of a period of the hot pages (`Tracker::cool`), about a
/// second: a page read back from the GPU stays hot to the period's end,
/// and through each period after one in which the program read it
/// again. One read back once cools within a period.
pub(crate) const HOT_FRAMES: u32 = 60;

/// The same period in a deterministic run, in emulated milliseconds
/// (`gpu_tick`).
const HOT_MS: u64 = 1000;

/// The jobs drawn here as well as by the renderer, by why
/// (`Voodoo::gpu_drawn_too`).
#[derive(Default)]
pub(crate) struct DrawnToo([Cell<u64>; TOO.len()]);

/// Why, in the order the card asks: there is no link to the renderer
/// (`gpu_link_problem` has the reason, if it is one that lasts), reads get
/// the software rasterizer's pixels (`voodoo_readback=exact`), the
/// renderer lacks alpha planes a triangle read, the display wants the
/// picture from the card's memory, the program read the pixel counters
/// (`Voodoo::deferring`), it reads the buffer often (`gpu_wait`), or the
/// job may draw outside the renderer's buffers or stipples from pixel to
/// pixel.
const TOO: [&str; 7] = [
    "no_link", "exact", "alpha", "picture", "counters", "read", "place",
];

impl DrawnToo {
    pub fn describe(&self) -> serde_json::Value {
        let counts = TOO.iter().zip(&self.0);
        counts
            .map(|(why, count)| (why.to_string(), count.get().into()))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

impl Gpu {
    /// Why the card has no link, if the front end can't give it one.
    pub fn link_problem(&self) -> Option<&str> {
        self.link_problem.as_deref()
    }

    /// `GpuLink::programs`, for `/api/status`.
    pub fn programs(&self) -> serde_json::Value {
        match self.link.as_ref().and_then(|link| link.programs()) {
            Some([there, compiling, compiled, loaded, waited]) => serde_json::json!({
                "there": there,
                "compiling": compiling,
                "compiled": compiled,
                "loaded": loaded,
                "waited_ms": waited,
            }),
            None => serde_json::Value::Null,
        }
    }

    /// Host milliseconds spent waiting for the renderer's reads.
    pub fn read_ms(&self) -> u64 {
        self.read_time.as_millis() as u64
    }

    pub fn new(bytes: usize) -> Self {
        Self {
            tracker: Tracker::new(bytes),
            ..Self::default()
        }
    }
}

impl Voodoo {
    /// Give the card the renderer to do its 2D operations with, or take
    /// it away (the renderer stops): what only the GPU had is read back
    /// first. Taking it away logs how many pages that read back, once
    /// for each time the renderer goes. Either way the reason there was no
    /// link goes, until the front end says it again.
    pub fn set_gpu_link(&mut self, link: Option<Box<dyn GpuLink>>) {
        let before = self.gpu.get_mut().read_back;
        self.gpu_sync_all();
        let gpu = self.gpu.get_mut();
        if link.is_none() && gpu.link.is_some() {
            let pages = gpu.read_back - before;
            eprintln!("[3DFX] the OpenGL renderer let go of the card: {pages} pages read back");
        }
        gpu.link = link;
        gpu.link_problem = None;
    }

    /// Why the front end gives the card no link to the renderer while
    /// that draws, or None: for `/api/status`.
    pub fn set_gpu_link_problem(&mut self, problem: Option<String>) {
        self.gpu.get_mut().link_problem = problem;
    }

    /// A job is drawn here while the renderer draws it too: count why.
    /// `placed` says that the backlog could place it in its tiles, `hot`
    /// that it draws where the program reads (`gpu_job_hot`).
    pub(crate) fn gpu_drawn_too(&self, placed: bool, hot: bool) {
        if !self.recording() {
            return;
        }
        let why = if self.gpu.borrow().link.is_none() {
            0
        } else if !self.gpu_reads {
            1
        } else if self.gpu_alpha() {
            2
        } else if self.banshee.is_some() && self.software_picture {
            3
        } else if self.counters_read.get() {
            4
        } else if placed && hot {
            5
        } else {
            6
        };
        let count = &self.gpu_too.0[why];
        count.set(count.get() + 1);
    }

    /// Whether the card has a link to the renderer (`set_gpu_link`).
    pub fn gpu_linked(&self) -> bool {
        self.gpu.borrow().link.is_some()
    }

    /// Whether reads of the buffers get the renderer's pictures of them
    /// (`voodoo_readback=gpu`) rather than what the software renderer
    /// draws from the same commands. Off, what only the renderer had is
    /// read back first.
    pub fn set_gpu_reads(&mut self, on: bool) {
        if !on && self.gpu_reads {
            self.gpu_catch_up();
        }
        self.gpu_reads = on;
    }

    /// Whether `job`, which the backlog would hold with `access`, is the
    /// renderer's alone: reads of the buffers get the renderer's pictures
    /// of them, the job draws nothing outside them, and the renderer had
    /// the alpha planes every triangle so far read (`gpu_alpha`). On a
    /// Banshee or Voodoo3 the job draws into the recording's buffers and
    /// the software picture isn't wanted (it would read them back every
    /// frame). And on every card, the program didn't read back memory
    /// there lately (it is hot): a program that reads what the 3D draws
    /// several times a frame waits less for the software rasterizer than
    /// for the GPU (`gpu_wait`). Test Drive 4 reads two pixels of the back
    /// buffer twice a frame to see whether the sun shows, and each read
    /// waited 3 to 4 ms for the GPU to finish what came before.
    ///
    /// The bytes the job draws into (`gpu_job_bytes`) if it is, for
    /// `gpu_left`.
    pub(crate) fn gpu_takes(&self, job: &Job, access: &Access) -> Option<JobBytes> {
        // A job the backlog can't place in its tiles may still lie within
        // the recording's buffers, which is all the renderer needs.
        let takes =
            !access.kept && self.gpu_takes_jobs() && (!access.pinned || self.gpu_fill_inside(job));
        if !takes {
            return None;
        }
        let bytes = self.gpu_job_bytes(job)?;
        (!self.gpu_bytes_hot(job_state(job), &bytes)).then_some(bytes)
    }

    /// `gpu_takes` for a triangle drawn with `st` from `verts` that the
    /// backlog can place in its tiles, before there is a job for it: a
    /// triangle the renderer takes needs none. If it takes it, the
    /// triangle is left to it (`gpu_left`).
    pub(crate) fn gpu_takes_triangle(&self, st: &RasterState, verts: &[(f32, f32); 3]) -> bool {
        if !self.gpu_takes_jobs() {
            return false;
        }
        let bytes = {
            let mirror = self.mirror.borrow();
            let Some(key) = mirror.as_ref().and_then(|m| m.layout()) else {
                return false;
            };
            let rows = clamp_rows(backlog::triangle_rows(st, verts), key.height);
            let Some(bytes) = drawn_bytes(key, st, backlog::USES_AUX, rows) else {
                return false;
            };
            bytes
        };
        if self.gpu_bytes_hot(Some(st), &bytes) {
            return false;
        }
        if self.gpu_rows.borrow().armed() {
            self.gpu_mark_triangle(st, verts);
        }
        self.gpu_left_bytes(&bytes);
        true
    }

    /// Whether the renderer takes jobs at all, by what `gpu_takes` asks of
    /// the card rather than of the job.
    fn gpu_takes_jobs(&self) -> bool {
        self.gpu_reads
            && !self.gpu_alpha()
            && self.gpu.borrow().link.is_some()
            && !(self.banshee.is_some() && self.software_picture)
    }

    /// Whether `job` is drawn in software because it draws into memory
    /// the program read back lately (`gpu_takes`).
    pub(crate) fn gpu_job_hot(&self, job: &Job) -> bool {
        self.gpu.borrow().tracker.any_hot()
            && self
                .gpu_job_bytes(job)
                .is_some_and(|bytes| self.gpu_bytes_hot(job_state(job), &bytes))
    }

    /// Whether `bytes`, what a job drawn with `st` (`job_state`) draws
    /// into (`gpu_job_bytes`), or the colour buffer it draws into hold hot
    /// rows. A depth clear goes with the colour buffer it clears for: one
    /// drawn in software has its depth in the memory too, rather than read
    /// back before its first triangle every frame.
    fn gpu_bytes_hot(&self, st: Option<&RasterState>, bytes: &[Option<(u32, u32)>]) -> bool {
        {
            let gpu = self.gpu.borrow();
            if !gpu.tracker.any_hot() {
                return false;
            }
            if bytes
                .iter()
                .flatten()
                .any(|&(a, b)| gpu.tracker.hot_in(a, b))
            {
                return true;
            }
        }
        self.gpu_buffer_hot(st)
    }

    /// Whether the colour buffer a job drawn with `st` (`job_state`) draws
    /// into holds hot rows, in any of its rows: every job into it is drawn
    /// in software until they cool, not only those over the rows read
    /// (`gpu_bytes_hot`). That is the buffer fbzMode selects
    /// (`color_buffer`: colBufferAddr's on a Banshee), which a fill of the
    /// depth alone goes with too, though its dest is 0. A job of another
    /// kind (a Voodoo2's SGRAM fill) has no colour buffer it goes with.
    fn gpu_buffer_hot(&self, st: Option<&RasterState>) -> bool {
        if !self.gpu.borrow().tracker.any_hot() {
            return false;
        }
        let Some(st) = st else {
            return false;
        };
        let Some(at) = self.color_buffer((st.fbz_mode >> 14) & 3) else {
            return false;
        };
        self.mirror_layout()
            .is_some_and(|key| self.buffer_hot(&key, at as u32 * 2))
    }

    /// Whether `job` is a Banshee's fastfill of pixels that all lie within
    /// the recording's buffers it writes, each with its own width: the
    /// backlog's tiles have the width of colBufferAddr's buffer, and the
    /// Direct3D HAL clears the depth buffer with colBufferAddr left at
    /// the last render target, often a narrower texture (Giants, #541),
    /// which the backlog can't hold and the renderer can still draw.
    fn gpu_fill_inside(&self, job: &Job) -> bool {
        let Job::Fastfill {
            st, x0, x1, y0, y1, ..
        } = job
        else {
            return false;
        };
        if self.banshee.is_none() {
            return false;
        }
        let Some(key) = self.mirror_layout() else {
            return false;
        };
        // The buffer rows, as the backlog counts them.
        let Some((top, bottom)) = super::backlog::buffer_rows(st, *y0, *y1) else {
            return false;
        };
        let within = |b: &BufferKey, stride| {
            b.stride == stride
                && *x0 >= 0
                && *x1 <= b.width as i32
                && top >= 0
                && bottom <= key.height as i32
        };
        let rgb = st.fbz_mode & (1 << 9) != 0;
        let aux = st.fbz_mode & (1 << 10) != 0;
        let colour_in = || {
            let buffer = key.color_at(st.dest as u32 * 2);
            buffer.is_some_and(|b| within(b, st.stride))
        };
        let aux_in = |base: usize| {
            let buffer = key.buffer(None).filter(|b| b.at as usize == 2 * base);
            buffer.is_some_and(|b| within(b, st.aux_stride))
        };
        match st.aux.filter(|_| aux) {
            Some(base) => (!rgb || colour_in()) && aux_in(base),
            None => rgb && colour_in(),
        }
    }

    /// Whether the colour buffer the 3D engine draws into (colBufferAddr)
    /// is one of `key`'s with rows hot: its triangles are drawn in
    /// software, and a clear of the depth they test against goes into the
    /// memory with them rather than be read back before them every frame.
    pub(crate) fn gpu_colour_hot(&self, key: &LayoutKey) -> bool {
        self.buffer_hot(key, self.fbi.rgboffs[0])
    }

    /// Whether `key`'s colour buffer at byte `at` has rows hot.
    fn buffer_hot(&self, key: &LayoutKey, at: u32) -> bool {
        key.color_at(at).is_some_and(|b| {
            let (start, end) = row_bytes(b.at / 2, b.stride, (0, key.height));
            self.gpu.borrow().tracker.hot_in(start, end)
        })
    }

    /// `job` is drawn here, in software. The memory is brought up to the
    /// renderer for it in the buffers it draws into, which leaves the
    /// others on the GPU: a Banshee's textures came back before the job
    /// was recorded (`gpu_texels`), and the other cards' are in the
    /// texture units' own memory. All of it comes back for a job into a
    /// buffer the recording doesn't have. On a Banshee the rows it draws
    /// change in the memory the texture units read, which `gpu_texels`
    /// hears of.
    ///
    /// Where rows it draws over are behind and the jobs after it into
    /// the same buffers are drawn here too (its colour buffer is hot,
    /// `gpu_buffer_hot`, or the renderer lacks the alpha planes,
    /// `gpu_alpha`), the buffers come back whole rather than those rows:
    /// each of those jobs would wait for the GPU again for its own rows.
    /// Test Drive 4 reads two pixels of the back buffer in the middle of
    /// each frame, and the frame after the rows cool (`HOT_FRAMES`)
    /// waited for the GPU some 25 times, a band of rows for each triangle
    /// after the read. A job drawn here for reasons of its own (one the
    /// backlog keeps, one that spills into the next rows) and a job over
    /// rows read in a buffer that isn't hot itself get their rows only,
    /// as the jobs after them go back to the GPU.
    pub(crate) fn gpu_draws_here(&self, job: &Job) {
        self.replay_lose("software");
        let Some(bytes) = self.gpu_job_bytes(job) else {
            self.gpu_catch_up();
            return;
        };
        let stays = self.gpu_alpha() || self.gpu_buffer_hot(job_state(job));
        let whole = stays
            .then(|| self.gpu_job_buffers(job))
            .flatten()
            .unwrap_or(bytes);
        for (rows, buffer) in bytes.into_iter().zip(whole) {
            let (Some((start, end)), Some(buffer)) = (rows, buffer) else {
                continue;
            };
            if self.gpu_behind.get() && self.gpu.borrow().tracker.buffers_in(start, end) {
                self.gpu_catch_up_in(Some(buffer));
            }
            self.gpu.borrow_mut().tracker.drawn_in_memory(start, end);
        }
        self.gpu.borrow_mut().waits.drawn = true;
    }

    /// Whether a triangle read alpha planes the renderer doesn't have:
    /// from then on the software rasterizer draws every job into the
    /// memory too. The card keeps them in its one auxiliary buffer, the
    /// renderer in the alpha of the colour buffer drawn into, one for each
    /// colour buffer (`mirror::AlphaPlanes`): its alpha is the card's for
    /// a triangle that blends by them where they were last written with
    /// the colour buffer the triangle draws into, as a program that blends
    /// a second pass by the alpha its first pass wrote does (Lands of Lore
    /// 2's alphaMode 7310h after 410h). A triangle that blends by the
    /// alpha of another colour buffer, or by alpha the CPU or the blitter
    /// wrote, would get other values from the renderer, and so would a
    /// depth test against them, which the renderer doesn't do. A read of
    /// the auxiliary buffer gets the alpha of the colour buffer last
    /// written with it, which is the card's.
    pub(crate) fn gpu_alpha(&self) -> bool {
        self.mirror.borrow().as_ref().is_some_and(|m| m.alpha_lost())
    }

    /// The bytes of the memory a job left to the renderer draws into, as
    /// rows of its buffers: of its colour buffer and the auxiliary buffer
    /// the rows a triangle or a fastfill can write (`job_rows`), or all the
    /// rows of every colour buffer for a job of another kind. They are the
    /// recording's buffers, None if the job draws colours into one the
    /// recording doesn't have.
    fn gpu_job_bytes(&self, job: &Job) -> Option<JobBytes> {
        self.job_bytes(job, false)
    }

    /// The same as whole buffers: every row of the buffers the job draws
    /// into, in the same slots.
    fn gpu_job_buffers(&self, job: &Job) -> Option<JobBytes> {
        self.job_bytes(job, true)
    }

    /// `gpu_job_bytes`, every row of the buffers if `whole`.
    ///
    /// The buffers are the recording's (`mirror_layout`) on every card,
    /// which are the ones the renderer draws and the tracker counts. On a
    /// Voodoo Graphics or Voodoo2 they are the registers' too: the jobs
    /// that come here are recorded after `mirror_sync`, which records the
    /// registers' layout (`mirror_key`) when it changed.
    fn job_bytes(&self, job: &Job, whole: bool) -> Option<JobBytes> {
        let mirror = self.mirror.borrow();
        let key = mirror.as_ref()?.layout()?;
        let mut bytes = [None; SLOTS];
        let mut n = 0;
        let mut mark = |b: &BufferKey, rows: (u32, u32)| {
            if b.is_some() && rows.0 < rows.1 && n < bytes.len() {
                bytes[n] = Some(row_bytes(b.at / 2, b.stride, rows));
                n += 1;
            }
        };
        let all = (0, key.height);
        match job {
            Job::Triangle { st, .. } | Job::Fastfill { st, .. } => {
                let rows = if whole {
                    all
                } else {
                    job_rows(job, key.height)
                };
                let drawn = drawn_bytes(key, st, backlog::aux_bits(job), rows)?;
                bytes[..drawn.len()].copy_from_slice(&drawn);
            }
            // A Voodoo2's SGRAM fill of a buffer's rows (`sgram_fill_rows`).
            Job::Rows { base, rows, .. } => {
                let at = *base as u32 * 2;
                let aux = (key.aux.is_some() && key.aux.at == at).then_some(&key.aux);
                let buffer = key.color_at(at).or(aux)?;
                mark(buffer, if whole { all } else { *rows });
            }
            _ => {
                for b in &key.color {
                    mark(b, all);
                }
                mark(&key.aux, all);
            }
        }
        Some(bytes)
    }

    /// The buffers a job left to the renderer draws into are behind it
    /// in memory: `bytes`, the rows of its colour buffer and the
    /// auxiliary buffer that `gpu_takes` gave, in the tracker.
    pub(crate) fn gpu_left(&self, job: &Job, bytes: JobBytes) {
        if self.gpu_rows.borrow().armed() {
            self.gpu_mark_drawn(job);
        }
        match job {
            Job::Fastfill {
                st,
                dither,
                x0,
                x1,
                y0,
                y1,
            } => self.replay_keep(true, || Job::Fastfill {
                st: st.clone(),
                dither: *dither,
                x0: *x0,
                x1: *x1,
                y0: *y0,
                y1: *y1,
            }),
            _ => self.replay_lose("other"),
        }
        self.gpu_left_bytes(&bytes);
    }

    /// `gpu_left`, but for the rows `ReadRows` keeps.
    fn gpu_left_bytes(&self, bytes: &[Option<(u32, u32)>]) {
        self.gpu_behind.set(true);
        self.gpu_only.set(self.gpu_only.get() + 1);
        let mut gpu = self.gpu.borrow_mut();
        gpu.waits.drawn = true;
        for &(start, end) in bytes.iter().flatten() {
            gpu.tracker.drawn_in_buffer(start, end);
        }
        if gpu.waits.whole > 0 {
            gpu.waits.jobs += 1;
            if gpu.waits.jobs >= BATCH {
                gpu.waits.jobs = 0;
                drop(gpu);
                self.gpu_batch();
            }
        }
    }

    /// Hand the renderer what is recorded so far and have the GPU start on
    /// it, for a program that reads its frames whole (`gpu_wait`): the GPU
    /// draws a frame while the program builds it, so that the read waits
    /// for the last jobs alone. The renderer gets the same commands in the
    /// same order as at the read or the frame's end.
    fn gpu_batch(&self) {
        let Some(commands) = self.mirror.borrow_mut().as_mut().map(|m| m.take_commands()) else {
            return;
        };
        let gpu = &mut *self.gpu.borrow_mut();
        if let Some(link) = gpu.link.as_mut() {
            link.run(commands);
            link.start();
            gpu.batches += 1;
        }
    }

    /// For `/api/status`: the batches so far (`gpu_batch`).
    pub(crate) fn gpu_batches(&self) -> u64 {
        self.gpu.borrow().batches
    }

    /// A Banshee's triangle draws with texels from memory that is or was
    /// one of its 3D buffers (a buffer drawn and then drawn with as a
    /// texture, from this layout or an earlier one): the memory there
    /// gets what was drawn before, read back from the renderer's 3D
    /// buffers where they are newer, and the recording decodes the
    /// texture again from it. The renderer then draws with its own
    /// picture at the card's resolution, never with memory that is
    /// behind it, and so does the software rasterizer. The same goes for
    /// pages a 2D operation drew in the renderer's copy of the memory
    /// (`gpu_blit`): a 2D engine's copy of a buffer into a texture.
    pub(crate) fn gpu_texels(&mut self, st: &RasterState, texcount: usize) {
        let mirror = self.mirror.get_mut().as_ref();
        if mirror.is_none_or(|m| m.layout().is_none()) {
            return;
        }
        // The layout the queued writes go by, from before a unit's read back
        // can end the recording.
        let queued = !self.words.get_mut().is_empty();
        let layout = if queued { self.mirror_layout() } else { None };
        for t in st.tmu.iter().take(texcount.min(self.tmu.len())) {
            // A unit whose lodmin is 8 or more reads no texels (`raster`),
            // as Glide leaves one it doesn't use: its stale base address
            // may lie in a buffer, whose rows needn't come back for it.
            let Some(t) = t.as_ref().filter(|t| t.lodmin < 8 << 8) else {
                continue;
            };
            // The levels the LOD range reads, not the ones Glide's base
            // address puts below the texture: those lie in other memory,
            // often the depth buffer under it, whose rows a textured
            // triangle would otherwise read back every time (#487).
            let (start, end) = t.texel_span();
            let (start, end) = (start as u32, end as u32);
            // Every texture is looked up, not only those under the
            // buffers drawn now: a buffer of the layout before (a texture
            // drawn into as a render target) was read back as the layout
            // changed, and the bytes it left in `changed` are only found
            // here.
            // Read back for the card itself, the rows don't turn hot: the
            // program didn't ask for them.
            if self.gpu.get_mut().tracker.buffers_in(start, end) {
                self.gpu_catch_up_in(Some((start, end)));
            }
            // Pages only the renderer's copy of the memory has come back
            // after the jobs queued before, which read the texels as they
            // were, and the recording looks at the texture again.
            let drawn_2d = self.gpu.get_mut().tracker.gpu_in(start, end);
            if drawn_2d {
                if self.workers_queue() {
                    self.catch_up_workers();
                }
                self.gpu_sync_quiet(start, end);
            }
            // The memory under the texture changed since it was last
            // decoded if rows there were read back (just now, or for the
            // program or the 2D engine), or drawn into in software
            // (`gpu_draws_here`), whether those jobs are drawn yet or not.
            // Frame buffer writes still queued may land there too, if the
            // texture is under the buffers drawn now: they go only into
            // those (colBufferAddr's and the auxiliary buffer, which
            // `mirror_sync` just put in the layout, catching up the
            // writes queued for the layout before). What is queued is
            // drawn first, and the recording looks at it again.
            let changed = self.gpu.get_mut().tracker.take_changed(start, end);
            let words = !self.words.get_mut().is_empty()
                && layout.as_ref().is_some_and(|key| key.overlaps(start, end));
            if changed || words || drawn_2d {
                if words || self.outstanding.get() || !self.backlog.get_mut().is_empty() {
                    self.catch_up_workers();
                }
                for tmu in &mut self.tmu {
                    tmu.note_written(start, end);
                }
            }
        }
    }

    /// The buffer slot of `ReadRows` for a buffer's key in the recording
    /// (a colour buffer's word offset, None for the auxiliary buffer):
    /// the colour buffers in the recording's order, which on a Banshee
    /// isn't the registers' (`banshee_mirror_key`).
    fn gpu_rows_slot(&self, key: Option<u32>) -> usize {
        let colour = match self.mirror_layout() {
            Some(k) => k.color.map(|b| b.at),
            None => std::array::from_fn(|i| self.fbi.rgboffs.get(i).copied().unwrap_or(NONE)),
        };
        key.and_then(|k| colour.iter().position(|&o| o != NONE && o / 2 == k))
            .unwrap_or(AUX_SLOT)
    }

    /// Mark the rows `job` draws into in `ReadRows`, generously.
    fn gpu_mark_drawn(&self, job: &Job) {
        let height = self.fbi.height;
        let mut reads = self.gpu_rows.borrow_mut();
        match job {
            Job::Triangle { st, verts, .. } => {
                drop(reads);
                self.gpu_mark_triangle(st, verts);
            }
            Job::Fastfill { st, y0, y1, .. } => {
                drop(reads);
                self.gpu_mark_rows(st, Some((*y0, *y1)));
            }
            Job::Rows { base, rows, .. } => {
                let aux = self.fbi.auxoffs != super::NONE && *base == self.fbi.auxoffs as usize / 2;
                let slot = if aux {
                    AUX_SLOT
                } else {
                    self.gpu_rows_slot(Some(*base as u32))
                };
                reads.mark(slot, *rows);
            }
            _ => {
                for slot in 0..SLOTS {
                    reads.mark(slot, (0, height));
                }
            }
        }
    }

    /// `gpu_mark_drawn` for a triangle drawn with `st` from `verts`.
    fn gpu_mark_triangle(&self, st: &RasterState, verts: &[(f32, f32); 3]) {
        let ys = verts.iter().map(|v| v.1);
        let low = ys.clone().fold(f32::INFINITY, f32::min);
        let high = ys.fold(f32::NEG_INFINITY, f32::max);
        let known = low.is_finite() && high.is_finite();
        let rows = known.then(|| (low.floor() as i32, high.ceil() as i32 + 1));
        self.gpu_mark_rows(st, rows);
    }

    /// Mark rows `y0..y1`, as the card counts them, of the buffers `st`
    /// draws into, or all their rows.
    fn gpu_mark_rows(&self, st: &RasterState, rows: Option<(i32, i32)>) {
        let height = self.fbi.height;
        let r = rows.map_or((0, height), |(y0, y1)| {
            // As rows of the buffer.
            let (y0, y1) = if st.fbz_mode & (1 << 17) != 0 {
                (st.yorigin as i32 - y1 + 1, st.yorigin as i32 - y0 + 1)
            } else {
                (y0, y1)
            };
            let clamp = |y: i32| y.clamp(0, height as i32) as u32;
            (clamp(y0), clamp(y1))
        });
        let slot = self.gpu_rows_slot(Some(st.dest as u32));
        let mut reads = self.gpu_rows.borrow_mut();
        reads.mark(slot, r);
        reads.mark(AUX_SLOT, r);
    }

    /// Bring the buffers in memory up to the renderer's pictures of them,
    /// if jobs were left to it: what it has recorded goes to it first,
    /// and it reads the buffers back.
    pub(crate) fn gpu_catch_up(&self) {
        self.gpu_catch_up_in(None);
    }

    /// The same for the rows of the buffers bytes `start..end` of the
    /// memory hold, which the program reads or writes: they are hot from
    /// then on (`gpu_takes`) if it waits for the GPU too often
    /// (`gpu_wait`), and those hot already stay hot (`touch`), whether
    /// anything there is behind or not.
    pub(crate) fn gpu_catch_up_hot(&self, start: u32, end: u32) {
        self.gpu.borrow_mut().tracker.touch(start, end);
        self.gpu_catch_up_rows(Some((start, end)), Reader::Other);
    }

    /// `gpu_catch_up_hot` for a read by the program.
    pub(crate) fn gpu_catch_up_read(&self, start: u32, end: u32) {
        self.gpu.borrow_mut().tracker.touch(start, end);
        self.gpu_catch_up_rows(Some((start, end)), Reader::Program);
    }

    /// The same for the rows of the buffers that bytes `start..end` of
    /// the memory hold (with None all of them): only the rows behind
    /// that are asked for are read back, at the card's resolution.
    ///
    /// The software jobs and frame buffer writes still queued came before
    /// the jobs left to the renderer, which drew them too: they go into
    /// the memory first, and the rows read back go over them, not the
    /// other way round.
    pub(crate) fn gpu_catch_up_in(&self, range: Option<(u32, u32)>) {
        self.gpu_catch_up_rows(range, Reader::Host);
    }

    /// What the program's read or write of bytes `start..end`, some of
    /// them behind the renderer's 3D buffers, reads back, and whether that
    /// is hot from then on, so that software draws the buffer.
    ///
    /// One wait in a frame for a few rows of the colour buffers leaves
    /// them to the GPU, as it costs less than drawing all of the frame a
    /// second time in software: MechWarrior 4 reads a byte of every second
    /// frame, to wait for the card. Another wait in the same frame, for
    /// any of them, with drawing in between, turns the rows hot: Test
    /// Drive 4 reads two pixels in the middle of the frame and again
    /// later (`gpu_takes`). A frame ends where the card shows it
    /// (`gpu_shown`). A windowed program copies its frames to the screen
    /// and shows none, so the buffer it reads every frame turns hot.
    ///
    /// A program that reads more of its frames (`MANY_READS`, `FEW_ROWS`)
    /// gets the whole buffer back, as each row would be a trip to the GPU
    /// otherwise. MechWarrior 3 reads every row once a frame, to blend its
    /// cockpit in. That leaves the frames to the GPU too, but the emulated
    /// CPU would stand still while the GPU gets the frame, draws it and
    /// sends it back. So the next frames go to the GPU in batches as the
    /// program builds them (`gpu_batch`), as the workers would get them,
    /// and the first read of one brings back the whole buffer, for one
    /// trip to the GPU a frame (`WHOLE_FRAMES`).
    ///
    /// What the program reads stays hot, which would leave its frames to
    /// software for good after two waits in one of them. So the colour
    /// buffers go back to the GPU on trial (`Waits::cool`). The auxiliary
    /// buffer turns hot at the first wait and stays so while it is read,
    /// and the colour buffers the program reads stay hot with it.
    ///
    /// Only the program's reads leave whole frames to the GPU. A program
    /// that writes or blits as much into each frame turns the buffer hot,
    /// and its next frames don't wait at all.
    fn gpu_wait(&self, start: u32, end: u32, reader: Reader) -> ((u32, u32), bool) {
        let asked = (start, end);
        let Some(key) = self.mirror_layout() else {
            return (asked, true);
        };
        // Where the depth buffer shares bytes with a colour buffer, what
        // the GPU has could go into the wrong one (#4964): the first wait
        // hands the drawing to software, for as long as the program reads.
        if key.aux_overlaps() {
            return (asked, true);
        }
        let soon = self.replay.borrow().soon();
        let gpu = &mut *self.gpu.borrow_mut();
        let waits = &mut gpu.waits;
        let rows = key.rows_in(start, end);
        let one = match rows[..] {
            [(Some(word), top, bottom)] => key.color_at(word * 2).map(|b| (b, top, bottom)),
            _ => None,
        };
        let Some((buffer, top, bottom)) = one else {
            // The auxiliary buffer, or more than one.
            if rows.iter().any(|(dest, ..)| dest.is_some()) {
                waits.turn_hot();
            }
            return (asked, true);
        };
        let (at, (first, last)) = (buffer.at, key.bytes(buffer));
        let more = !waits.drawn && waits.buffer == Some(at);
        waits.reads = if more { waits.reads + 1 } else { 1 };
        waits.rows += bottom - top;
        // A list that failed once serves the reads again in a frame or two.
        // Until then, two of them come to more than `FEW_ROWS`: each one
        // brings back a band of rows.
        let let_off = reader == Reader::Program && soon;
        let counted = waits.reads >= MANY_READS || waits.rows > FEW_ROWS && !let_off;
        // Only counted reads start `whole` again: a program that goes over
        // to a few rows a frame gets those alone after a while.
        let read = reader == Reader::Program;
        let many = counted || read && waits.whole > WHOLE_FRAMES / 2;
        waits.buffer = Some(at);
        let drawn = std::mem::take(&mut waits.drawn);
        let again = std::mem::replace(&mut waits.waited, true) && drawn && !let_off;
        // Every job that tests depth in hot rows is drawn here, over the
        // colours of the jobs before it.
        let depth = gpu.tracker.aux_hot(&key);
        let often = again || depth || waits.flushed > 0 || counted && !read;
        if often {
            waits.turn_hot();
        } else if counted {
            waits.whole = WHOLE_FRAMES;
        }
        let hot = often || gpu.tracker.hot_in(first, last);
        if many {
            return ((start.min(first), end.max(last)), hot);
        }
        (asked, hot)
    }

    /// `gpu_catch_up_in`, for `reader`: the program's count as waits
    /// (`gpu_wait`).
    fn gpu_catch_up_rows(&self, range: Option<(u32, u32)>, reader: Reader) {
        if !self.gpu_behind.get() {
            return;
        }
        let (range, hot) = match range {
            Some((start, end)) if reader != Reader::Host => {
                if !self.gpu.borrow().tracker.buffers_in(start, end) {
                    return;
                }
                if reader == Reader::Program && self.replay_read(start, end) {
                    return;
                }
                let (rows, hot) = self.gpu_wait(start, end, reader);
                (Some(rows), hot)
            }
            _ => (range, false),
        };
        self.catch_up_workers();
        let forget = || {
            self.gpu_behind.set(false);
            self.gpu.borrow_mut().tracker.forget_buffers();
        };
        let (commands, key) = {
            let mut mirror = self.mirror.borrow_mut();
            let Some(mirror) = mirror.as_mut() else {
                forget();
                return;
            };
            (mirror.take_commands(), mirror.layout().copied())
        };
        let Some(key) = key else {
            forget();
            return;
        };
        let mut gpu = self.gpu.borrow_mut();
        let gpu = &mut *gpu;
        let Some(link) = gpu.link.as_mut() else {
            if !std::mem::replace(&mut gpu.lost, true) {
                eprintln!("[3DFX] the OpenGL renderer went with the buffers only it had");
            }
            gpu.tracker.forget_buffers();
            self.gpu_behind.set(false);
            return;
        };
        let _zone = crate::profile::zone(crate::profile::Zone::VoodooReadBack);
        let started = web_time::Instant::now();
        link.run(commands);
        let height = key.height;
        // The rows asked for, buffer by buffer: the buffer's key in the
        // recording (a colour buffer's word offset, None for the auxiliary
        // buffer) and the rows.
        let asked = match range {
            None => {
                let colour = key.colors().map(|b| Some(b.at / 2));
                let aux = key.aux.is_some().then_some(None);
                colour.chain(aux).map(|k| (k, 0, height)).collect()
            }
            Some((start, end)) => key.rows_in(start, end),
        };
        // The renderer's pictures are all as wide as the widest buffer;
        // a buffer's pixels are its own width of them.
        let width = key.width as usize;
        let ram = &self.fbi.ram;
        let mut read = false;
        for (buffer, top, bottom) in asked {
            let Some(&b) = key.buffer(buffer) else {
                continue;
            };
            let (base, stride, own) = (b.at / 2, b.stride, (b.width as usize).min(width));
            // The bytes of those rows that are behind, read back by rows.
            let (start, end) = row_bytes(base, stride, (top, bottom));
            for bytes in gpu.tracker.take_buffers(start, end, hot) {
                let (top, bottom) = rows_of(base, stride, bytes);
                let bottom = bottom.min(height);
                if top >= bottom {
                    continue;
                }
                let mut pixels = vec![0u16; width * (bottom - top) as usize];
                if link.read_buffer(buffer, (top, bottom), &mut pixels) {
                    read = true;
                    let slot = self.gpu_rows_slot(buffer);
                    let mut reads = self.gpu_rows.borrow_mut();
                    reads.read(slot, (top, bottom), height);
                    for (y, row) in (top as usize..).zip(pixels.chunks_exact(width)) {
                        let start = base as usize + stride.row(y);
                        for (x, &value) in row[..own].iter().enumerate() {
                            let at = start + stride.col(x);
                            if at < ram.len() {
                                ram.set(at, value);
                            }
                        }
                    }
                } else if reader != Reader::Host {
                    // The memory keeps the pixels it had. Drawn here, the
                    // next frames are right.
                    gpu.tracker.heat(bytes.0, bytes.1);
                    gpu.waits.turn_hot();
                }
            }
        }
        gpu.read_time += started.elapsed();
        // Read back whole, the memory has what the renderer can give: the
        // rest is in no buffer it has.
        if range.is_none() {
            gpu.tracker.forget_buffers();
        }
        if read {
            self.gpu_read_backs.set(self.gpu_read_backs.get() + 1);
        }
        self.gpu_behind.set(gpu.tracker.any_in_buffers());
    }

    /// Whether the program reads its frames whole (`gpu_wait`).
    pub(crate) fn gpu_reads_whole(&self) -> bool {
        self.gpu.borrow().waits.whole > 0
    }

    /// Whether 2D operations may go to the GPU: the renderer draws the
    /// picture, gave the card a link to it and keeps the card's memory.
    pub fn gpu_ready(&self) -> bool {
        let linked = self
            .gpu
            .borrow()
            .link
            .as_ref()
            .is_some_and(|link| link.ready());
        self.recording() && self.banshee.is_some() && linked
    }

    /// Do `blit` on the GPU, if it can be: the renderer has a link, and
    /// the destination is no buffer of the 3D engine's, which draws into
    /// the card's memory itself. False leaves it to the caller, in
    /// software.
    pub fn gpu_blit(&mut self, blit: Blit) -> bool {
        self.gpu_blit_with(blit, false)
    }

    /// `gpu_blit`, and with `over_hot` even where the destination is hot
    /// (`gpu_store_buffer`).
    fn gpu_blit_with(&mut self, blit: Blit, over_hot: bool) -> bool {
        // While the software picture is wanted (a recording, the settings
        // window), it reads back every page the GPU drew each frame.
        if !self.gpu_ready() || self.software_picture || blit.rects.is_empty() {
            return false;
        }
        let (start, end) = blit.dst_span();
        if start >= end || end as usize > self.fbi.ram.bytes() {
            return false;
        }
        let key = self.mirror_layout();
        // The 3D engine's buffers are on the GPU as pictures of their
        // own, and the software renderer draws them into the memory
        // without a word to `tracker`: a page the blit draws into or reads
        // must hold none of them (`mirror_sync` reads back the pages
        // under buffers that move).
        // Where the program reads or writes the result, a blit on the CPU
        // costs less than one on the GPU read back.
        if !over_hot && self.gpu.get_mut().tracker.hot_in(start, end) {
            self.gpu.get_mut().hot += 1;
            return false;
        }
        let touches = |a: u32, b: u32| {
            key.is_some_and(|k| k.overlaps(a & !(PAGE - 1), b.div_ceil(PAGE) * PAGE))
        };
        if touches(start, end) {
            return false;
        }
        match &blit.src {
            BlitSource::Memory { .. } => {
                let (a, b) = blit.src_span().unwrap_or_default();
                if touches(a, b) || b as usize > self.fbi.ram.bytes() {
                    return false;
                }
            }
            BlitSource::Buffer { buffer, .. } => {
                if !key.is_some_and(|k| k.color_at(buffer * 2).is_some()) {
                    return false;
                }
            }
            BlitSource::Fill(_) => {}
        }
        // What was recorded before goes first, which leaves the recording
        // room for the pages and the blit; then the renderer gets the
        // pages the blit reads and draws into that it lacks.
        let Some(mirror) = self.mirror.get_mut().as_mut() else {
            return false;
        };
        let mut commands = mirror.take_commands();
        self.gpu_resend_dropped();
        let mut spans = vec![(start, end)];
        spans.extend(blit.src_span());
        for (a, b) in spans {
            self.send_pages(a, b);
        }
        let Some(mirror) = self.mirror.get_mut().as_mut() else {
            return false;
        };
        mirror.blit(blit);
        commands.extend(mirror.take_commands());
        let gpu = self.gpu.get_mut();
        if let Some(link) = gpu.link.as_mut() {
            link.run(commands);
        }
        gpu.tracker.drawn_on_gpu(start, end);
        gpu.blits += 1;
        // A software picture, where one is wanted, is drawn again.
        self.display_dirty = true;
        true
    }

    /// Record `command`, a fill (`Command::Fill`) or a copy between colour
    /// buffers (`Command::Copy`) that draws into rows `rows` of one of the
    /// 3D buffers the renderer draws (a colour buffer's word offset, None
    /// for the auxiliary buffer), for the renderer alone: those rows are
    /// newer on the GPU from now on, as a job left to it makes them
    /// (`gpu_left`). False, with nothing recorded, where it can't be: the
    /// buffers' reads don't get the renderer's pictures of them
    /// (`voodoo_readback=exact`), a triangle read alpha planes the
    /// renderer didn't have (`gpu_alpha`), the software picture is
    /// wanted, or the recording has no such buffer.
    pub(crate) fn gpu_draw_buffer(
        &mut self,
        command: Command,
        buffer: Option<u32>,
        rows: (u32, u32),
    ) -> bool {
        let takes = self.gpu_reads
            && !self.gpu_alpha()
            && !self.software_picture
            && self.gpu.get_mut().link.is_some();
        let Some(key) = self.mirror_layout().filter(|_| takes) else {
            return false;
        };
        let Some(&target) = key.buffer(buffer) else {
            return false;
        };
        let (base, stride) = (target.at / 2, target.stride);
        let Some(mirror) = self.mirror.get_mut() else {
            return false;
        };
        match command {
            Command::Fill(fill) => mirror.fill(fill),
            Command::Copy(copy) => mirror.copy(copy),
            Command::Load(load) => mirror.load(load),
            _ => return false,
        }
        self.gpu_behind.set(true);
        if self.gpu_rows.get_mut().armed() {
            let slot = self.gpu_rows_slot(buffer);
            self.gpu_rows.get_mut().mark(slot, rows);
        }
        let (start, end) = row_bytes(base, stride, rows);
        let gpu = self.gpu.get_mut();
        gpu.waits.drawn = true;
        gpu.tracker.drawn_in_buffer(start, end);
        self.display_dirty = true;
        true
    }

    /// Load the colour buffer at byte `at` of the memory, `width` by
    /// `height` pixels from its top left, from the surface `plane` (8
    /// bits a channel, from bit 0 on) on the GPU: the renderer's picture
    /// of the buffer gets the surface's pixels, cut to 5-6-5
    /// (`mirror::BufferLoad`), and the rows drawn are newer there from
    /// now on. The renderer gets the surface's pages it lacks first.
    /// False, with nothing done, where it can't be (`gpu_shadow_buffer`).
    pub fn gpu_load_buffer(&mut self, plane: Plane, at: u32, width: u32, height: u32) -> bool {
        let Some(buffer) = self.gpu_shadow_buffer(&plane, at, width, height) else {
            return false;
        };
        let (start, end) = plane.span([0, 0, width as i32, height as i32]);
        self.gpu_resend_dropped();
        self.send_pages(start, end);
        let load = BufferLoad {
            to: buffer,
            plane,
            size: [width, height],
        };
        self.gpu_draw_buffer(Command::Load(load), Some(buffer), (0, height))
    }

    /// Store the colour buffer at byte `at` of the memory, `width` by
    /// `height` pixels from its top left, into the surface `plane` (8
    /// bits a channel, from bit 0 on) on the GPU, from the renderer's
    /// picture of the buffer: each pixel of the surface whose top 5-6-5
    /// bits differ from the buffer's gets the buffer's, widened, and the
    /// others keep theirs (`Convert::WidenChanged`). It goes to the GPU
    /// even where the surface is hot: on the CPU it would read the
    /// buffer back each time, which keeps the buffer hot, and every
    /// triangle into it would be drawn in software (#3128). False, with
    /// nothing done, where it can't be: as `gpu_load_buffer` can't, or
    /// as `gpu_blit` can't for a reason other than a hot surface.
    pub fn gpu_store_buffer(&mut self, plane: Plane, at: u32, width: u32, height: u32) -> bool {
        let Some(buffer) = self.gpu_shadow_buffer(&plane, at, width, height) else {
            return false;
        };
        let rect = [0, 0, width as i32, height as i32];
        let blit = Blit {
            dst: plane,
            area: rect,
            rects: vec![rect],
            src: BlitSource::Buffer { buffer, rect },
            convert: super::mirror::Convert::WidenChanged,
            mirror: [false; 2],
            src_key: None,
            dst_key: None,
        };
        self.gpu_blit_with(blit, true)
    }

    /// The colour buffer at byte `at` of the memory that the surface
    /// `plane`, `width` by `height` pixels of 8 bits a channel, is loaded
    /// into and stored from on the GPU (`gpu_load_buffer`,
    /// `gpu_store_buffer`): its word offset. None where the renderer's
    /// picture of it isn't what the program gets (`gpu_pictures_read`),
    /// 2D operations can't go to the GPU, the renderer draws no buffer
    /// at `at` with the surface's width for its stride, the surface is
    /// larger than the picture, or it lies in a 3D buffer or past the
    /// memory's end.
    fn gpu_shadow_buffer(&self, plane: &Plane, at: u32, width: u32, height: u32) -> Option<u32> {
        let format = matches!(plane.bpp, 3 | 4) && !plane.tiled;
        if !format || !self.gpu_pictures_read() || !self.gpu_ready() {
            return None;
        }
        let key = self.mirror_layout()?;
        let buffer = self.gpu_color_buffer(at, width * 2)?;
        let (start, end) = plane.span([0, 0, width as i32, height as i32]);
        let wide = key.color_at(at).is_some_and(|b| width <= b.width);
        let inside = start < end && end as usize <= self.fbi.ram.bytes();
        let fits = wide && height <= key.height && inside && !key.overlaps(start, end);
        fits.then_some(buffer)
    }

    /// Whether the renderer's pictures of the 3D buffers are what the
    /// program gets when it reads them: reads go to the renderer
    /// (`voodoo_readback=gpu`), it has the alpha planes the triangles
    /// read (`gpu_alpha`), and no software picture is wanted. Otherwise
    /// the buffers drawn in software are, and a copy between a buffer
    /// and a surface goes on the CPU from them.
    fn gpu_pictures_read(&self) -> bool {
        self.gpu_reads && !self.gpu_alpha() && !self.software_picture
    }

    /// The recording dropped what it had (nobody took it), and the pages
    /// of memory with it: the renderer gets them all again, but for those
    /// it has newer.
    pub(crate) fn gpu_resend_dropped(&mut self) {
        if self
            .mirror
            .get_mut()
            .as_mut()
            .is_some_and(|m| m.take_dropped())
        {
            self.gpu.get_mut().tracker.resend();
        }
    }

    /// The colour buffer of the 3D engine's at byte `at` of the memory,
    /// `stride` bytes a row, for `BlitSource::Buffer`: its word offset,
    /// if the renderer draws one there.
    pub fn gpu_color_buffer(&self, at: u32, stride: u32) -> Option<u32> {
        let key = self.mirror_layout()?;
        let b = key.color_at(at)?;
        let linear = !b.stride.tiled && b.stride.words as u32 * 2 == stride;
        linear.then_some(at / 2)
    }

    /// A frame of the card's picture went by: pages the program hasn't
    /// read for a period may be drawn on the GPU again.
    ///
    /// Not in a deterministic run, which `gpu_tick` cools: what is hot
    /// decides whether the GPU or the software rasterizer draws the
    /// pixels a program reads, and the host draws more frames the longer
    /// a client keeps the machine paused.
    pub(crate) fn gpu_frame(&mut self) {
        if crate::deterministic::active() {
            return;
        }
        let gpu = self.gpu.get_mut();
        gpu.frames += 1;
        if gpu.frames >= HOT_FRAMES {
            gpu.frames = 0;
            self.gpu_cool();
        }
    }

    /// A period of the hot pages ended (`HOT_FRAMES`, `HOT_MS`).
    fn gpu_cool(&mut self) {
        let key = self.mirror_layout();
        let gpu = self.gpu.get_mut();
        gpu.tracker.cool();
        let Some(key) = key else {
            return;
        };
        if !gpu.tracker.aux_hot(&key) && gpu.waits.cool() {
            for b in key.colors() {
                let (start, end) = key.bytes(b);
                gpu.tracker.cool_in(start, end);
            }
            self.replay_listen();
        }
    }

    /// The card shows the frame drawn so far, at a swap or a page flip:
    /// the program's waits (`gpu_wait`) are counted from there.
    pub(crate) fn gpu_shown(&mut self) {
        self.gpu.get_mut().waits.frame();
        self.replay_shown();
    }

    /// `flush` for a job or a write drawn here at once, which reads or
    /// draws over what came before it. All of the buffers come back, as
    /// often as such jobs come between the GPU's, so a program that reads
    /// its frames as well waits too often (`gpu_wait`).
    pub(crate) fn flush_drawn_here(&mut self) {
        if self.gpu_behind.get() {
            self.gpu.get_mut().waits.flushed = 2;
        }
        self.flush();
    }

    /// A deterministic run reached `ms` emulated milliseconds: the hot
    /// pages cool with emulated time there, at each whole period.
    pub(crate) fn gpu_tick(&mut self, ms: u64) {
        let gpu = self.gpu.get_mut();
        let period = ms / HOT_MS;
        let before = gpu.period.replace(period);
        if before.is_some_and(|before| before != period) {
            self.gpu_cool();
        }
    }

    /// A state was loaded in a deterministic run: nothing is hot, and the
    /// next period ends where it does in the run that saved the state.
    /// What the machine drew and read before the load would otherwise
    /// choose what draws after it.
    pub(crate) fn gpu_loaded(&mut self) {
        let gpu = self.gpu.get_mut();
        gpu.tracker.cool_all();
        gpu.waits = Waits::default();
        gpu.period = None;
        self.replay = Default::default();
        self.replaying.set(false);
    }

    /// 16-bit pixels written into buffers of the 3D engine's: each one's
    /// byte address in the memory and its value. While the renderer
    /// draws and the engine's drawing is held back, they go after that
    /// drawing in the same queue, and to the renderer's pictures of the
    /// buffers, without the software renderer drawing all that first:
    /// what reads the memory later still finds them where they belong.
    /// False, with nothing written, if any of them is not on a buffer's
    /// pixel or nothing is held back: the caller writes them into the
    /// memory itself.
    pub fn write_buffer_pixels(&mut self, pixels: &[(u32, u16)]) -> bool {
        if !self.deferring() || pixels.is_empty() {
            return false;
        }
        self.mirror_sync();
        let Some(key) = self.mirror_layout() else {
            return false;
        };
        let mut words = Vec::with_capacity(pixels.len());
        let mut placed = Vec::with_capacity(pixels.len());
        let (mut low, mut high) = (u32::MAX, 0);
        for &(at, value) in pixels {
            let Some((dest, x, y)) = (at % 2 == 0).then(|| key.locate(at / 2)).flatten() else {
                return false;
            };
            let row = u16::try_from(y).unwrap_or(u16::MAX);
            words.push(Word {
                row,
                at: at / 2,
                value,
            });
            placed.push((dest, x, y, value));
            (low, high) = (low.min(at), high.max(at + 2));
        }
        // A job for each run of pixels of one buffer.
        let mut rest = &words[..];
        for run in placed.chunk_by(|a, b| a.0 == b.0) {
            let (new, after) = rest.split_at(run.len());
            let buffer = key.buffer(run[0].0);
            let buffer = buffer.map(|b| Buffer::new(b.at as usize / 2, b.stride));
            self.queue_words(new, [buffer, None]);
            rest = after;
        }
        // The texture units read the same memory.
        for tmu in &mut self.tmu {
            tmu.note_written(low, high);
        }
        if let Some(mirror) = self.mirror.get_mut() {
            for (dest, x, y, value) in placed {
                mirror.pixel(dest, x, y, value, key.width);
            }
        }
        self.display_dirty = true;
        true
    }

    /// Record the dirty pages within bytes `start..end` for the renderer.
    pub(crate) fn send_pages(&mut self, start: u32, end: u32) {
        let size = self.fbi.ram.bytes() as u32;
        let runs = self.gpu.get_mut().tracker.take_dirty(start, end);
        for (a, b) in runs {
            let mut bytes = vec![0; (b - a) as usize];
            self.fbi.ram.read_bytes(a as usize, &mut bytes);
            if let Some(mirror) = self.mirror.get_mut() {
                mirror.memory(size, a, bytes);
            }
        }
    }

    /// Bytes `start..end` of the card's memory are about to be read or
    /// written here for the program: read back the pages there that only
    /// the GPU has, which turn hot, and the rows of the 3D buffers, which
    /// turn hot if the program waits for them too often (`gpu_wait`).
    /// Those hot already stay hot.
    #[inline]
    pub(crate) fn gpu_sync(&self, start: u32, end: u32) {
        self.gpu.borrow_mut().tracker.touch(start, end);
        self.gpu_sync_cooling(start, end);
    }

    /// `gpu_sync` for a read by the program: one that reads its frames
    /// whole leaves them to the GPU all the same (`gpu_wait`).
    #[inline]
    pub(crate) fn gpu_sync_read(&self, start: u32, end: u32) {
        self.gpu.borrow_mut().tracker.touch(start, end);
        self.gpu_sync_rows(start, end, Reader::Program);
    }

    /// `gpu_sync` without keeping the hot bytes there hot: what only the
    /// GPU has is read back as there, and what was hot already cools
    /// at the end of the period unless the program reads it. For a 2D
    /// command the GPU may draw once the bytes cool
    /// (`banshee_2d_keeps_hot`), and for the recording taking the
    /// buffers again (`mirror_sync`).
    #[inline]
    pub(crate) fn gpu_sync_cooling(&self, start: u32, end: u32) {
        self.gpu_sync_rows(start, end, Reader::Other);
    }

    /// What `gpu_sync` reads back, for `reader`.
    #[inline]
    fn gpu_sync_rows(&self, start: u32, end: u32, reader: Reader) {
        self.gpu_sync_buffers(start, end, reader);
        if self.gpu.borrow().tracker.any_gpu() {
            self.read_back(start, end, true);
        }
    }

    /// The rows of the 3D buffers within bytes `start..end` that are
    /// behind the renderer, read back (`gpu_sync`).
    #[inline]
    fn gpu_sync_buffers(&self, start: u32, end: u32, reader: Reader) {
        if self.gpu_behind.get() && self.gpu.borrow().tracker.buffers_in(start, end) {
            self.gpu_catch_up_rows(Some((start, end)), reader);
        }
    }

    /// Whether a program's write of bytes `start..end`, whole 16-bit
    /// words of the 3D buffers, may go into the memory without the rows
    /// there read back first: some of them are behind the renderer's 3D
    /// buffers, none is on a page of its copy of the memory that only
    /// the GPU has, and each word is a pixel of a colour buffer the
    /// recording draws, which the caller tells it of (`mirror_memory`).
    /// Not of the auxiliary buffer: a word written there takes its rows'
    /// alpha planes from the colour buffer that drew them
    /// (`AlphaPlanes`), and a read back after would get depth. The GPU
    /// then has the words as written over what it drew, and the rows
    /// stay newer there: they don't turn hot, and the triangles drawn
    /// into the buffer after stay on the GPU. A read of them still reads
    /// them back, the word just written too. F1 Championship Season 2000
    /// writes its dashboard into the back buffer after each frame's
    /// triangles, and read back for that, every triangle of the race was
    /// drawn in software as well (#4512).
    fn gpu_write_ahead(&self, start: u32, end: u32) -> bool {
        let words = start.is_multiple_of(2) && end.is_multiple_of(2);
        if !words || start >= end || !self.gpu_behind.get() {
            return false;
        }
        {
            let tracker = &self.gpu.borrow().tracker;
            if !tracker.buffers_in(start, end) || tracker.gpu_in(start, end) {
                return false;
            }
        }
        let mut mirror = self.mirror.borrow_mut();
        let Some(mirror) = mirror.as_mut() else {
            return false;
        };
        let mut word = start / 2;
        while word < end / 2 {
            let Some((Some(_), _, _, run)) = mirror.row_at(word) else {
                return false;
            };
            word += run;
        }
        self.gpu_writes_ahead.set(self.gpu_writes_ahead.get() + 1);
        true
    }

    /// Bytes `start..end` of the card's memory are about to be written
    /// here for the program, all of those bytes if `whole` (no byte in
    /// between keeps what the memory has): `gpu_sync` of the dwords they
    /// are in, but for the 3D buffers. Whole pixels there that are behind
    /// the GPU go to it without a read back (`gpu_write_ahead`), and the
    /// rest is read back without keeping the hot bytes there hot
    /// (`gpu_sync_cooling`): while a colour buffer has hot rows, every
    /// job into it is drawn in software too, and a program that writes
    /// into the buffer each frame and reads nothing there would keep
    /// them hot for good, its rows never behind the GPU again for a
    /// write to skip. Hot from a read, they cool a period after the
    /// program's last read, as they do in a buffer nothing writes.
    pub(crate) fn gpu_sync_write(&self, start: u32, end: u32, whole: bool) {
        if whole && self.gpu_write_ahead(start, end) {
            return;
        }
        let dwords = (start & !3, (end as u64).div_ceil(4) as u32 * 4);
        let buffers = self.mirror_layout().is_some_and(|key| key.overlaps(start, end));
        if buffers {
            self.gpu_sync_cooling(dwords.0, dwords.1);
        } else {
            self.gpu_sync(dwords.0, dwords.1);
        }
    }

    /// `len` bytes from byte `addr` on (which wrap at the memory's end)
    /// are about to be written here for the program (`gpu_sync_write`,
    /// none of them ahead of the read back): for runs of bytes, whose
    /// words the recording may get by whole rows from the memory.
    pub(crate) fn gpu_sync_bytes_written(&self, addr: u32, len: usize) {
        let quiet = {
            let tracker = &self.gpu.borrow().tracker;
            !tracker.any_gpu() && !tracker.any_hot()
        };
        if quiet && !self.gpu_behind.get() {
            return;
        }
        let start = addr & *self.fbi.mask;
        let end = start as u64 + len as u64;
        if end > *self.fbi.mask as u64 + 1 {
            self.gpu_sync_write(0, self.fbi.ram.bytes() as u32, false);
        } else {
            self.gpu_sync_write(start, end as u32, false);
        }
    }

    /// Before writing a rectangle of a 3D buffer through linear video
    /// memory, read back the affected rows in one band. A one-row
    /// write does this itself. The 2D copy of memory isn't read here.
    #[inline]
    pub(crate) fn gpu_sync_buffer_rows(&self, start: u32, pitch: u32, rows: u32, len: u32) {
        if rows <= 1 || !self.gpu_behind.get() {
            return;
        }
        let end = u64::from(start) + u64::from(rows - 1) * u64::from(pitch) + u64::from(len);
        let end = end.min(self.fbi.ram.bytes() as u64) as u32;
        if start < end {
            self.gpu_sync_buffers(start, end, Reader::Other);
        }
    }

    /// `len` bytes from byte `addr` on (which wrap at the memory's end)
    /// are about to be read here for the program (`gpu_sync_read`).
    #[inline]
    pub(crate) fn gpu_sync_bytes_read(&self, addr: u32, len: usize) {
        self.gpu_sync_run(addr, len, Self::gpu_sync_read);
    }

    /// `len` bytes from byte `addr` on (which wrap at the memory's end)
    /// are about to be read or written here (`gpu_sync`).
    #[inline]
    pub(crate) fn gpu_sync_bytes(&self, addr: u32, len: usize) {
        self.gpu_sync_run(addr, len, Self::gpu_sync);
    }

    /// `sync` for `len` bytes from byte `addr` on, which wrap at the
    /// memory's end, if anything there can be newer on the GPU or hot.
    #[inline]
    fn gpu_sync_run(&self, addr: u32, len: usize, sync: impl Fn(&Self, u32, u32)) {
        let quiet = {
            let tracker = &self.gpu.borrow().tracker;
            !tracker.any_gpu() && !tracker.any_hot()
        };
        if quiet && !self.gpu_behind.get() {
            return;
        }
        let start = addr & *self.fbi.mask;
        let end = start as u64 + len as u64;
        if end > *self.fbi.mask as u64 + 1 {
            sync(self, 0, self.fbi.ram.bytes() as u32);
        } else {
            sync(self, start, end as u32);
        }
    }

    /// The pages within bytes `start..end` that only the GPU has, read
    /// back for the emulator itself (`Backlog::spare` copying texels).
    /// They don't turn hot, as the program didn't ask for them.
    pub(crate) fn gpu_sync_quiet(&self, start: u32, end: u32) {
        if self.gpu.borrow().tracker.any_gpu() {
            self.read_back(start, end, false);
        }
    }

    /// All the memory only the GPU has, read back for the emulator itself:
    /// a save state, the software picture, the renderer going. It doesn't
    /// turn hot, as the program didn't ask for it.
    pub(crate) fn gpu_sync_all(&self) {
        self.gpu_catch_up();
        if self.gpu.borrow().tracker.any_gpu() {
            self.read_back(0, self.fbi.ram.bytes() as u32, false);
        }
    }

    /// Read back the pages within bytes `start..end` that only the GPU
    /// has, hot from now on if `hot`.
    #[cold]
    fn read_back(&self, start: u32, end: u32, hot: bool) {
        let mut gpu = self.gpu.borrow_mut();
        let gpu = &mut *gpu;
        let runs = gpu.tracker.take_gpu(start, end, hot);
        let started = web_time::Instant::now();
        let _zone = crate::profile::zone(crate::profile::Zone::VoodooReadBack);
        let mut bytes = Vec::new();
        for (a, b) in runs {
            bytes.resize((b - a) as usize, 0);
            let read = gpu
                .link
                .as_mut()
                .is_some_and(|link| link.read(a, &mut bytes));
            if read {
                self.fbi.ram.write_bytes(a as usize, &bytes);
                gpu.read_back += ((b - a) / PAGE) as u64;
            } else if !std::mem::replace(&mut gpu.lost, true) {
                // Without the renderer, its pages are lost: the memory
                // keeps what it had before they were drawn.
                eprintln!("[3DFX] the OpenGL renderer went with pages only it had");
            }
        }
        gpu.read_time += started.elapsed();
    }

    /// For `/api/status`: the 2D operations done on the GPU, and the
    /// pages read back from it.
    pub(crate) fn gpu_describe(&self) -> serde_json::Value {
        let gpu = self.gpu.borrow();
        serde_json::json!({
            "linked": gpu.link.is_some(),
            "blits": gpu.blits,
            "engine_commands": gpu.engine,
            "engine_drawn": gpu.engine_counts.drawn,
            "engine_formats": gpu.engine_counts.formats,
            "engine_left_to_cpu": gpu.engine_counts.left,
            "left_to_cpu": gpu.hot,
            "pages_read_back": gpu.read_back,
            // Pages let a program's reads or writes skip the bookkeeping,
            // and times pages lost it (`Tracker::grant`).
            "direct_grants": gpu.tracker.direct_grants(),
            "direct_revokes": gpu.tracker.direct_generation(),
        })
    }
}

/// For the tests: what the OpenGL renderer keeps of the card, and does
/// with the commands it gets, at the card's resolution: its copy of the
/// memory, and its pictures of the colour buffers (5-6-5) and of the
/// depth buffer. It draws no triangles: a draw gives every pixel of its
/// box a value of its own, which a read back then shows.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Model {
    pub memory: Vec<u8>,
    width: u32,
    height: u32,
    colour: std::collections::HashMap<u32, Vec<u16>>,
    depth: Option<Vec<u16>>,
    draws: u32,
}

#[cfg(test)]
impl Model {
    /// Pixel (`x`, `y`) of colour buffer `dest` (its word offset), or
    /// with None of the depth buffer.
    pub fn pixel(&self, dest: Option<u32>, x: u32, y: u32) -> u16 {
        let buffer = match dest {
            Some(dest) => &self.colour[&dest],
            None => self.depth.as_ref().unwrap(),
        };
        buffer[(y * self.width + x) as usize]
    }

    /// Do `commands`, as `VoodooGl::run_commands` does.
    pub fn apply(&mut self, commands: &[Command]) {
        use super::mirror::Convert;
        for command in commands {
            let (w, h) = (self.width, self.height);
            match command {
                Command::Resync(snapshot) => {
                    let layout = &snapshot.layout;
                    (self.width, self.height) = (layout.width, layout.height);
                    let colour = layout
                        .color
                        .iter()
                        .copied()
                        .zip(snapshot.color.iter().cloned());
                    self.colour = colour.collect();
                    self.depth = snapshot.aux.clone();
                }
                Command::Draw(draw) => {
                    self.draws += 1;
                    let xs = draw.vertices.iter().map(|v| v.pos[0]);
                    let ys = draw.vertices.iter().map(|v| v.pos[1]);
                    let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(0.0, f32::max));
                    let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(0.0, f32::max));
                    let clamp = |v: f32, most: u32| (v.max(0.0) as u32).min(most);
                    let (x0, x1, y0, y1) = (clamp(x0, w), clamp(x1, w), clamp(y0, h), clamp(y1, h));
                    let draws = self.draws;
                    if let Some(buffer) = self.colour.get_mut(&draw.state.dest) {
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let v = (draws * 40503 + x * 31 + y * 1009) as u16;
                                buffer[(y * w + x) as usize] = v;
                            }
                        }
                    }
                    if let Some(depth) = self
                        .depth
                        .as_mut()
                        .filter(|_| draw.state.fbz_mode & 1 << 10 != 0)
                    {
                        for y in y0..y1 {
                            for x in x0..x1 {
                                depth[(y * w + x) as usize] = draws as u16;
                            }
                        }
                    }
                }
                Command::Fill(fill) => {
                    let [l, r, t, b] = fill.rect;
                    let (l, r, t, b) = (l.min(w), r.min(w), t.min(h), b.min(h));
                    let dest = if self.colour.contains_key(&fill.dest) {
                        Some(fill.dest)
                    } else {
                        self.colour.keys().next().copied()
                    };
                    for y in t..b {
                        for x in l..r {
                            let at = (y * w + x) as usize;
                            if let (Some(c), Some(dest)) = (fill.color, dest) {
                                let v = match &fill.pattern {
                                    Some(p) => p[(y as usize & 3) * 4 + (x as usize & 3)],
                                    None => narrow(c) as u16,
                                };
                                self.colour.get_mut(&dest).unwrap()[at] = v;
                            }
                            if let (Some(aux), Some(depth), false) =
                                (fill.aux, self.depth.as_mut(), fill.alpha_planes)
                            {
                                depth[at] = aux;
                            }
                        }
                    }
                }
                Command::Pixels(p) => {
                    let buffer = match p.dest {
                        Some(dest) => self.colour.get_mut(&dest),
                        None => self.depth.as_mut(),
                    };
                    if let Some(buffer) = buffer {
                        let at = (p.y * w + p.x) as usize;
                        buffer[at..at + p.values.len()].copy_from_slice(&p.values);
                    }
                }
                Command::Texture(_) | Command::FreeTexture(_) => {}
                Command::Memory { size, at, bytes } => {
                    if self.memory.len() < *size as usize {
                        self.memory.resize(*size as usize, 0);
                    }
                    let at = *at as usize;
                    self.memory[at..at + bytes.len()].copy_from_slice(bytes);
                }
                Command::Load(load) => {
                    let Some(to) = self.colour.get_mut(&load.to) else {
                        continue;
                    };
                    let [lw, lh] = load.size;
                    for y in 0..lh.min(h) {
                        for x in 0..lw.min(w) {
                            let at = load.plane.at(x, y) as usize;
                            let v = u32::from_le_bytes([
                                self.memory[at],
                                self.memory[at + 1],
                                self.memory[at + 2],
                                0,
                            ]);
                            to[(y * w + x) as usize] = narrow(v) as u16;
                        }
                    }
                }
                Command::Copy(c) => {
                    let [l, r, t, b] = c.rect;
                    let Some(from) = self.colour.get(&c.from).cloned() else {
                        continue;
                    };
                    let Some(to) = self.colour.get_mut(&c.to) else {
                        continue;
                    };
                    for y in t..b {
                        for x in l..r {
                            let (sx, sy) = (c.src[0] + x - l, c.src[1] + y - t);
                            to[(y * w + x) as usize] = from[(sy * w + sx) as usize];
                        }
                    }
                }
                Command::Blit(blit) => {
                    // As blit.frag draws it, from the memory as it was.
                    let before = self.memory.clone();
                    let len = before.len();
                    let address =
                        |p: &Plane, x: i32, y: i32| p.at(x as u32, y as u32) as usize % len;
                    let pixel = |a: usize, bpp: u32| {
                        (0..bpp as usize)
                            .fold(0u32, |v, i| v | (before[(a + i) % len] as u32) << (8 * i))
                    };
                    let keyed = |v: u32, k: &super::mirror::Key| {
                        if k.masks == [0; 3] {
                            return v >= k.low && v <= k.high;
                        }
                        k.masks
                            .iter()
                            .all(|&m| m == 0 || ((v & m) >= (k.low & m) && (v & m) <= (k.high & m)))
                    };
                    let [ax, ay, ar, ab] = blit.area;
                    for r in &blit.rects {
                        for y in r[1].max(0)..r[3] {
                            for x in r[0].max(0)..r[2] {
                                let mut value = 0;
                                let src = match &blit.src {
                                    BlitSource::Fill(v) => {
                                        value = *v;
                                        None
                                    }
                                    BlitSource::Memory { rect, .. }
                                    | BlitSource::Buffer { rect, .. } => Some(*rect),
                                };
                                if let Some([sl, st, sr, sb]) = src {
                                    let (dw, dh, sw, sh) = (ar - ax, ab - ay, sr - sl, sb - st);
                                    let (mut u, mut v) = (x - ax, y - ay);
                                    if blit.mirror[0] {
                                        u = dw - 1 - u;
                                    }
                                    if blit.mirror[1] {
                                        v = dh - 1 - v;
                                    }
                                    let (sx, sy) = (sl + u * sw / dw, st + v * sh / dh);
                                    value = match &blit.src {
                                        BlitSource::Memory { plane, .. } => {
                                            pixel(address(plane, sx, sy), plane.bpp)
                                        }
                                        BlitSource::Buffer { buffer, .. } => {
                                            let b = &self.colour[buffer];
                                            let (sx, sy) = (
                                                sx.clamp(0, w as i32 - 1),
                                                sy.clamp(0, h as i32 - 1),
                                            );
                                            super::blit::rgb888(
                                                b[(sy as u32 * w + sx as u32) as usize],
                                            )
                                        }
                                        BlitSource::Fill(_) => unreachable!(),
                                    };
                                    if blit.src_key.as_ref().is_some_and(|k| keyed(value, k)) {
                                        continue;
                                    }
                                    value = match blit.convert {
                                        Convert::None => value,
                                        Convert::Widen => super::blit::rgb888(value as u16),
                                        Convert::Narrow => narrow(value),
                                        Convert::ClearTop => value & 0xFF_FFFF,
                                        Convert::WidenChanged => {
                                            let card = narrow(value);
                                            let d = &blit.dst;
                                            let old = pixel(address(d, x, y), d.bpp);
                                            if narrow(old) == card {
                                                continue;
                                            }
                                            old & 0xFF00_0000 | super::blit::rgb888(card as u16)
                                        }
                                    };
                                }
                                let d = &blit.dst;
                                let at = address(d, x, y);
                                if blit
                                    .dst_key
                                    .as_ref()
                                    .is_some_and(|k| !keyed(pixel(at, d.bpp), k))
                                {
                                    continue;
                                }
                                for i in 0..d.bpp as usize {
                                    self.memory[(at + i) % len] = (value >> (8 * i)) as u8;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The rows of buffers `height` rows high a triangle or a fastfill can
/// write, within `0..height`: all of them if they could wrap around.
fn job_rows(job: &Job, height: u32) -> (u32, u32) {
    let rows = match job {
        Job::Triangle { st, verts, .. } => backlog::triangle_rows(st, verts),
        Job::Fastfill { st, y0, y1, .. } => backlog::fill_rows(st, *y0, *y1),
        _ => None,
    };
    clamp_rows(rows, height)
}

/// What a triangle or a fastfill is drawn with; None for another job.
fn job_state(job: &Job) -> Option<&RasterState> {
    match job {
        Job::Triangle { st, .. } | Job::Fastfill { st, .. } => Some(st),
        _ => None,
    }
}

/// The bytes a triangle or a fastfill drawn with `st` draws into, `rows`
/// of the buffers of `key`: None if it draws colours into a buffer `key`
/// doesn't have. `aux_bits` are the fbzMode bits with which it touches the
/// auxiliary buffer (`backlog::aux_bits`).
fn drawn_bytes(
    key: &LayoutKey,
    st: &RasterState,
    aux_bits: u32,
    rows: (u32, u32),
) -> Option<DrawnBytes> {
    let bytes = |b: &BufferKey| {
        (b.is_some() && rows.0 < rows.1).then(|| row_bytes(b.at / 2, b.stride, rows))
    };
    // The colour buffer, if the job writes colours: a fill of the depth
    // alone has dest 0 (`fastfill`).
    let color = if st.fbz_mode & (1 << 9) != 0 {
        bytes(key.color_at(st.dest as u32 * 2)?)
    } else {
        None
    };
    // The auxiliary buffer, if a triangle tests or writes depth, or uses
    // alpha planes there (whose alpha it may blend with without writing
    // it), or a fastfill writes it (`fastfill_row`, which tests nothing):
    // a job that doesn't leaves it to whatever reads it.
    let aux = if st.fbz_mode & aux_bits != 0 {
        bytes(&key.aux)
    } else {
        None
    };
    Some([color, aux])
}

/// Rows of a buffer of `height` rows, all of them if they aren't known.
fn clamp_rows(rows: Option<(i32, i32)>, height: u32) -> (u32, u32) {
    let Some((r0, r1)) = rows else {
        return (0, height);
    };
    let clamp = |r: i32| r.clamp(0, height as i32) as u32;
    (clamp(r0), clamp(r1).max(clamp(r0)))
}

/// 8-8-8 as 5-6-5, each channel's top bits.
#[cfg(test)]
fn narrow(p: u32) -> u32 {
    ((p >> 19) & 31) << 11 | ((p >> 10) & 63) << 5 | ((p >> 3) & 31)
}

/// For the tests: a renderer that does what `Model` says, and keeps a
/// copy of the card's memory to do 2D operations in.
#[cfg(test)]
pub(crate) struct ModelRenderer(pub std::rc::Rc<std::cell::RefCell<Model>>);

#[cfg(test)]
impl GpuLink for ModelRenderer {
    fn ready(&self) -> bool {
        true
    }

    fn run(&mut self, commands: Vec<Command>) {
        self.0.borrow_mut().apply(&commands);
    }

    fn read(&mut self, at: u32, out: &mut [u8]) -> bool {
        let model = self.0.borrow();
        let at = at as usize;
        let Some(bytes) = model.memory.get(at..at + out.len()) else {
            return false;
        };
        out.copy_from_slice(bytes);
        true
    }

    fn read_buffer(
        &mut self,
        dest: Option<u32>,
        (top, bottom): (u32, u32),
        out: &mut [u16],
    ) -> bool {
        let model = self.0.borrow();
        let w = model.width as usize;
        let buffer = match dest {
            Some(dest) => model.colour.get(&dest),
            None => model.depth.as_ref(),
        };
        let Some(buffer) = buffer.filter(|_| out.len() == w * (bottom - top) as usize) else {
            return false;
        };
        out.copy_from_slice(&buffer[top as usize * w..bottom as usize * w]);
        true
    }
}

/// For the tests: an OpenGL renderer 640 pixels wide that drew each
/// colour buffer in one colour and the depth buffer at one value, and
/// notes what it is asked.
#[cfg(test)]
pub(crate) struct TestRenderer(pub std::rc::Rc<std::cell::RefCell<Vec<String>>>);

#[cfg(test)]
impl GpuLink for TestRenderer {
    fn ready(&self) -> bool {
        false
    }

    fn run(&mut self, commands: Vec<Command>) {
        self.0.borrow_mut().push(format!("run {}", commands.len()));
    }

    fn start(&mut self) {
        self.0.borrow_mut().push("start".to_string());
    }

    fn read(&mut self, _at: u32, _out: &mut [u8]) -> bool {
        false
    }

    fn read_buffer(&mut self, dest: Option<u32>, (top, bottom): (u32, u32), out: &mut [u16]) -> bool {
        // Whole rows of the renderer's pictures, which are as wide as the
        // layout's widest buffer: 640 pixels in the tests that use it,
        // whatever the width of the buffer read.
        assert_eq!(out.len(), 640 * (bottom - top) as usize);
        out.fill(dest.map_or(0x7777, |d| 0x1234 ^ d as u16));
        self.0
            .borrow_mut()
            .push(format!("read {dest:?} {top}..{bottom}"));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::TestRenderer;
    use crate::voodoo::regs::*;
    use crate::voodoo::{Board, Now, Voodoo};

    fn write(v: &mut Voodoo, reg: usize, data: u32) {
        v.write((reg as u32) << 2, data, u32::MAX, Now::default());
    }

    /// A Voodoo2 set up for 640x480 as Glide sets it (two colour buffers
    /// and the auxiliary buffer), drawn by a renderer whose pictures the
    /// buffers' reads get.
    fn card() -> Voodoo {
        let mut v = Voodoo::with_workers(Board::Voodoo2, 2);
        v.reg[FBI_INIT1] = 10 << 4;
        v.reg[FBI_INIT2] = 150 << 11;
        v.reg[FBI_INIT5] &= !(3 << 9);
        v.reg[FBI_INIT6] &= !(1 << 30);
        v.recompute_video_memory();
        v.set_mirror(true);
        v.set_software_picture(false);
        v.set_gpu_link(Some(Box::new(TestRenderer(std::rc::Rc::default()))));
        v.set_gpu_reads(true);
        v
    }

    /// A triangle with the alpha planes on, writing colours and alpha,
    /// blended by `alpha_mode`.
    fn triangle(v: &mut Voodoo, alpha_mode: u32) {
        write(v, ALPHA_MODE, alpha_mode);
        write(v, FBZ_MODE, 1 << 9 | 1 << 10 | 1 << 18);
        for (i, (x, y)) in [(0, 0), (32, 0), (0, 32)].into_iter().enumerate() {
            write(v, VERTEX_AX + 2 * i, x << 4);
            write(v, VERTEX_AX + 2 * i + 1, y << 4);
        }
        write(v, TRIANGLE_CMD, 0);
    }

    fn gpu_alpha(v: &Voodoo) -> bool {
        v.describe(Now::default())["gpu_alpha"].as_bool().unwrap()
    }

    #[test]
    fn a_pass_blended_by_the_alpha_the_pass_before_wrote_stays_on_the_gpu() {
        // Lands of Lore 2 writes the alpha planes with alphaMode 410h and
        // blends the next pass into the same buffer by them (7310h): the
        // renderer keeps them in that buffer's alpha, as the card has them.
        let mut v = card();
        for _ in 0..2 {
            triangle(&mut v, 0x0410);
            triangle(&mut v, 0x7310);
            write(&mut v, SWAPBUFFER_CMD, 0);
        }
        assert!(!gpu_alpha(&v));
        let status = v.describe(Now::default());
        assert!(status["gpu_only_jobs"].as_u64().unwrap() >= 4, "{status}");
    }

    #[test]
    fn a_pass_blended_by_another_buffers_alpha_goes_to_software() {
        // The card's one auxiliary buffer has the alpha written with the
        // other colour buffer, which the renderer kept in that buffer's
        // alpha: the software rasterizer draws from then on.
        let mut v = card();
        triangle(&mut v, 0x0410);
        write(&mut v, SWAPBUFFER_CMD, 0);
        triangle(&mut v, 0x7310);
        assert!(gpu_alpha(&v));
    }

    #[test]
    fn a_depth_test_with_the_alpha_planes_goes_to_software() {
        // With the alpha planes on, the depth test compares with the alpha
        // there, which the renderer doesn't test against.
        let mut v = card();
        triangle(&mut v, 0x0410);
        write(&mut v, FBZ_MODE, 1 << 4 | 7 << 5 | 1 << 9 | 1 << 18);
        write(&mut v, TRIANGLE_CMD, 0);
        assert!(gpu_alpha(&v));
    }

    #[test]
    fn a_pass_blended_by_alpha_the_cpu_wrote_goes_to_software() {
        // Frame buffer writes with the alpha planes on put the CPU's alpha
        // into the auxiliary buffer, straight or through the pixel
        // pipeline, and the renderer keeps them in its depth buffer.
        for pipeline in [false, true] {
            let mut v = card();
            triangle(&mut v, 0x0410);
            // ARGB 8888, one pixel a word.
            write(&mut v, LFB_MODE, 5 | (pipeline as u32) << 8);
            let pixel = (4 << 10 | 4) << 2;
            v.write(0x40_0000 | pixel, 0x80FF_0000, u32::MAX, Now::default());
            triangle(&mut v, 0x7310);
            assert!(gpu_alpha(&v), "through the pipeline: {pipeline}");
        }
    }

    #[test]
    fn a_fill_of_the_alpha_planes_alone_is_for_the_buffer_drawn_into() {
        // With the colours masked, a fastfill of the alpha planes is for
        // the colour buffer fbzMode draws into (the second one, after the
        // swap), which the pass after it blends into by them.
        let mut v = card();
        write(&mut v, SWAPBUFFER_CMD, 0);
        write(&mut v, CLIP_LEFT_RIGHT, 640);
        write(&mut v, CLIP_LOW_Y_HIGH_Y, 480);
        write(&mut v, ZA_COLOR, 0x80);
        write(&mut v, FBZ_MODE, 1 << 10 | 1 << 18);
        write(&mut v, FASTFILL_CMD, 0);
        triangle(&mut v, 0x7310);
        assert!(!gpu_alpha(&v));
    }
}
