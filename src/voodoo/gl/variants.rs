//! The triangle program with a draw's mode registers compiled in. The one
//! program (`gl/triangle.frag`) can do everything the card's pixel
//! pipeline can, and asks its uniforms at every pixel what to do. With
//! the registers as constants, the driver leaves out what they don't use:
//! on a Mali-G52 a pixel then costs a quarter to a little over half as
//! much. The formulas are the same text, so the pixels are too.
//!
//! A new variant is compiled beside the drawing (`render::compiler`), and
//! the program with uniforms draws until it is ready. The libretro core
//! has only the frontend's context, so there the drawing waits while one
//! is compiled, once: finished programs are kept between starts
//! (`render::saved`), and those of the game's earlier runs are loaded as
//! the machine starts. A driver that doesn't give them out compiles them
//! then, up to a limit (`MOST_COMPILING`).

use super::uniforms::Triangle;
use super::{TRIANGLE_ATTRIBUTES, TRIANGLE_FRAG, TRIANGLE_VERT};
use crate::render::compiler::Compiler;
use crate::render::program::{Linking, Locations, Program, preamble};
use crate::render::saved::Saved;
use crate::video::shader::Glsl;
use glow::HasContext;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The uniforms compiled in, by name, in a key's order.
const NAMES: [&str; 11] = [
    "u_fbzcp",
    "u_fbz",
    "u_alpha",
    "u_fog",
    "u_tmode0",
    "u_tmode1",
    "u_units",
    "u_gl_sampling",
    "u_dither",
    "u_card_blend",
    "u_constant_depth",
];

/// The values of `NAMES` for a draw, without the bits its pixels don't
/// read.
pub(super) type Key = [u32; NAMES.len()];

/// fbzMode's bits that triangle.frag reads: the depth test, the write
/// masks and the buffer drawn to are OpenGL's.
const FBZ_READ: u32 = 0x002B_390E;

/// textureMode's bits that triangle.frag reads. The texels' format (bits 8
/// to 11) and their colour table (bit 5) are in the texture it is given.
const TMODE_READ: u32 = 0x7FFF_F0DF;

/// Draws with a key before it gets a program: a mode seen for a moment
/// isn't worth one.
const DRAWS: u32 = 16;

/// The most time a run spends compiling between two draws, where the
/// finished programs can't be kept (`Saved::keeps`), so that every run
/// has to.
const MOST_COMPILING: Duration = Duration::from_secs(3);

/// Frames that have to be drawn after a program was made or loaded, and
/// after its first draw, for the driver not to have crashed on it.
const CALM: u32 = 3;

/// The programs kept. Past that, the one that drew longest ago goes.
const MOST: usize = 192;

/// The keys counted for. A game has some dozens.
const KEYS: usize = 4096;

/// What a draw's pixels depend on, for its key.
pub(super) struct Modes {
    pub fbzcp: u32,
    pub fbz: u32,
    pub alpha: u32,
    pub fog: u32,
    pub tmode: [u32; 2],
    /// `u_units`.
    pub units: u32,
    pub gl_sampling: bool,
    pub dither: bool,
    /// `u_card_blend`.
    pub card_blend: u32,
}

impl Modes {
    pub fn key(&self) -> Key {
        // The alpha test's function where it tests, and the factors where
        // the shader blends. The reference stays a uniform.
        let mut alpha = self.alpha & 1;
        if alpha != 0 {
            alpha |= self.alpha & 0xE;
        }
        if self.card_blend != 0 {
            alpha |= self.alpha & 0x00FF_FF10;
        }
        let tmode = |unit: usize| {
            if self.units & (1 << unit) != 0 {
                self.tmode[unit] & TMODE_READ
            } else {
                0
            }
        };
        let fog = if self.fog & 1 != 0 { self.fog & 0x7F } else { 0 };
        [
            self.fbzcp & 0x13FF_FFFF,
            self.fbz & FBZ_READ,
            alpha,
            fog,
            tmode(0),
            tmode(1),
            self.units,
            self.gl_sampling as u32,
            self.dither as u32,
            self.card_blend,
            0,
        ]
    }
}

/// triangle.frag with `key` compiled in.
fn source(key: &Key) -> String {
    let mut source = TRIANGLE_FRAG.replace("(u_alpha >> 24) & 0xFF", "u_alpha_ref");
    for (name, value) in NAMES.iter().zip(key) {
        let line = format!("uniform int {name};");
        let mut constant = format!("const int {name} = {};", *value as i32);
        if *name == "u_alpha" {
            constant += "\nuniform int u_alpha_ref;";
        }
        source = source.replace(&line, &constant);
    }
    source
}

/// How a program is given the pixel it draws over: the `#extension` line
/// and what triangle.frag wants defined (`super::fetch`).
type Fetch = Option<(&'static str, &'static str)>;

/// What a program is kept by (`Saved`): its key, and whether it is given
/// the pixel it draws over.
type Mode = [u32; NAMES.len() + 1];

fn mode(key: &Key, fetch: bool) -> Mode {
    std::array::from_fn(|i| key.get(i).copied().unwrap_or(fetch as u32))
}

/// What the programs are made of beside their modes, for the names of the
/// kept ones: all that `start` gives the driver, with another value for
/// each register.
pub(super) fn text(glsl: Glsl, fetch: Fetch) -> String {
    let key: Key = std::array::from_fn(|i| i as u32 + 1);
    let (extension, define) = fetch.unwrap_or(("", ""));
    let (preamble, source) = (preamble(glsl), source(&key));
    format!("{preamble}{extension}{define}{TRIANGLE_VERT}{source}{TRIANGLE_ATTRIBUTES:?}")
}

/// Whether the driver compiles on threads of its own.
pub(super) fn has_threads(gl: &glow::Context) -> bool {
    let names = [
        "GL_KHR_parallel_shader_compile",
        "GL_ARB_parallel_shader_compile",
    ];
    let has = |name: &&str| gl.supported_extensions().contains(*name);
    names.iter().any(has)
}

/// Have the driver compile the program for `key`.
fn start(gl: &glow::Context, glsl: Glsl, key: &Key, fetch: Fetch) -> Result<Linking, String> {
    let (extension, define) = fetch.unwrap_or(("", ""));
    Linking::start(
        gl,
        glsl,
        ("", extension),
        "3dfx",
        TRIANGLE_VERT,
        &format!("{define}{}", source(key)),
        &TRIANGLE_ATTRIBUTES,
    )
}

/// `program`, just linked, with its textures' units.
fn with_units(gl: &glow::Context, program: Program<Triangle>) -> Program<Triangle> {
    // SAFETY: the context is current on this thread, and the program its.
    unsafe {
        gl.use_program(Some(program.program));
        for (name, unit) in super::TRIANGLE_SAMPLERS {
            let at = gl.get_uniform_location(program.program, name);
            gl.uniform_1_i32(at.as_ref(), unit);
        }
        gl.use_program(None);
    }
    program
}

/// The program `saved` has for `key`, if the driver takes it.
fn load(
    gl: &glow::Context,
    key: &Key,
    fetch: Fetch,
    saved: Option<&Saved>,
) -> Option<Program<Triangle>> {
    let program = saved?.load(gl, &mode(key, fetch.is_some()))?;
    let uniforms = Triangle::resolve(gl, program);
    Some(with_units(gl, Program { program, uniforms }))
}

/// A new program for `key`, which `saved` then keeps.
fn compile(
    gl: &glow::Context,
    glsl: Glsl,
    key: &Key,
    fetch: Fetch,
    saved: Option<&Saved>,
) -> Result<Program<Triangle>, String> {
    let program: Program<Triangle> = start(gl, glsl, key, fetch)?.finish(gl)?;
    if let Some(saved) = saved {
        saved.save(gl, &mode(key, fetch.is_some()), program.program);
    }
    Ok(with_units(gl, program))
}

/// The program `saved` has for `key`, and whether it had one, or a new
/// one, which it then keeps.
fn make(
    gl: &glow::Context,
    glsl: Glsl,
    key: &Key,
    fetch: Fetch,
    saved: Option<&Saved>,
) -> (Result<Program<Triangle>, String>, bool) {
    match load(gl, key, fetch, saved) {
        Some(program) => (Ok(program), true),
        None => (compile(gl, glsl, key, fetch, saved), false),
    }
}

enum State {
    /// Draws with the key so far.
    Seen(u32),
    /// Being compiled.
    Asked,
    /// The program, when it last drew (`Variants::draws`), and until it
    /// is known to have drawn, whether it was a kept one.
    Ready(Box<Program<Triangle>>, u64, Option<bool>),
    /// The driver refused it.
    Failed,
}

/// Where new programs are compiled.
pub(super) enum Where {
    /// On the thread that draws, at the first draw: for the tests.
    Here,
    Beside(Rc<Compiler>),
    /// On the thread that draws, between two draws, one a frame: the
    /// frontend has no other context for one.
    Between,
}

struct Made {
    key: Key,
    fetch: bool,
    program: Result<Program<Triangle>, String>,
    /// It was a kept one.
    kept: bool,
}

/// A program the driver compiles on threads of its own.
struct AtDriver {
    key: Key,
    fetch: bool,
    linking: Linking,
}

pub(super) struct Variants {
    glsl: Glsl,
    fetch: Fetch,
    place: Where,
    keys: HashMap<Key, State>,
    draws: u64,
    /// Programs asked for and not taken yet.
    pending: usize,
    made: (Sender<Made>, Receiver<Made>),
    /// Whether programs are still taken. The thread sends one with this
    /// locked, so none is sent that `delete` wouldn't see.
    open: Arc<Mutex<bool>>,
    /// Programs compiled, and those loaded, for the debugger.
    compiled: u64,
    loaded: u64,
    /// The programs kept between starts.
    saved: Option<Arc<Saved>>,
    /// The modes that have a program, for the game's next start: in the
    /// order they came in, those of its last run first.
    modes: Vec<Mode>,
    /// `Where::Between`: whether the driver has threads of its own for
    /// this, what it is at there, whether this frame has had its program,
    /// and the time the drawing waited for programs in this run.
    threads: bool,
    linking: Vec<AtDriver>,
    had_one: bool,
    waited: Duration,
    /// The frames since a program was made or loaded, or first drew, until
    /// the mark of that goes (`Saved::mark`), and whether a kept program
    /// drew (a new one, where the driver gives none out).
    calm: u32,
    proved: bool,
}

fn locked(open: &Mutex<bool>) -> MutexGuard<'_, bool> {
    open.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Variants {
    pub fn new(
        gl: &glow::Context,
        glsl: Glsl,
        fetch: Fetch,
        place: Where,
        saved: Option<Saved>,
    ) -> Self {
        Self {
            glsl,
            fetch,
            place,
            keys: HashMap::new(),
            draws: 0,
            pending: 0,
            made: channel(),
            open: Arc::new(Mutex::new(true)),
            compiled: 0,
            loaded: 0,
            saved: saved.map(Arc::new),
            modes: Vec::new(),
            // A deterministic run doesn't depend on how long the driver
            // takes.
            threads: has_threads(gl) && !crate::deterministic::active(),
            linking: Vec::new(),
            had_one: false,
            waited: Duration::ZERO,
            calm: 0,
            proved: false,
        }
    }

    /// Get the programs of the game's earlier runs, before it draws: the
    /// kept ones, and where the driver gives none out, new ones.
    pub fn start(&mut self, gl: &glow::Context) {
        let Some(saved) = self.saved.clone() else {
            return;
        };
        self.modes = saved.modes();
        for mode in self.modes.clone() {
            let (key, fetch) = mode.split_at(NAMES.len());
            let Ok(key) = Key::try_from(key) else {
                continue;
            };
            let wanted = saved.has(&mode) || !saved.binaries() && !self.out_of_time();
            if wanted && (fetch[0] == 0 || self.fetch.is_some()) {
                self.keys.insert(key, State::Seen(DRAWS));
                let kept = saved.binaries();
                if !kept {
                    self.had_one = false;
                }
                self.ask(gl, &key, self.fetch.filter(|_| fetch[0] != 0), kept);
            }
        }
        self.had_one = false;
    }

    /// Whether the drawing has waited long enough for programs in a run
    /// that can't keep them.
    fn out_of_time(&self) -> bool {
        let kept = self.saved.as_ref().is_some_and(|s| s.keeps());
        !kept && self.waited >= MOST_COMPILING
    }

    /// A frame was drawn.
    pub fn frame(&mut self, gl: &glow::Context) {
        self.had_one = false;
        self.take_made(gl);
        self.calm = self.calm.saturating_add(1);
        if self.pending == 0
            && self.calm > CALM
            && let Some(saved) = &self.saved
        {
            saved.unmark(self.proved);
        }
    }

    /// Take the programs that are ready.
    fn take_made(&mut self, gl: &glow::Context) {
        while self.pending > 0
            && let Ok(made) = self.made.1.try_recv()
        {
            self.take(gl, made);
        }
        let mut n = 0;
        while n < self.linking.len() {
            if !self.linking[n].linking.done(gl) {
                n += 1;
                continue;
            }
            let AtDriver {
                key,
                fetch,
                linking,
            } = self.linking.swap_remove(n);
            let began = Instant::now();
            let program = linking.finish(gl);
            if let (Some(saved), Ok(program)) = (&self.saved, &program) {
                saved.save(gl, &mode(&key, fetch), program.program);
            }
            self.waited += began.elapsed();
            let made = Made {
                key,
                fetch,
                program: program.map(|p| with_units(gl, p)),
                kept: false,
            };
            self.take(gl, made);
        }
    }

    /// The programs there are, those being compiled, how many were, how
    /// many were loaded, and the milliseconds the drawing waited for
    /// both.
    pub fn counts(&self) -> [u64; 5] {
        let ready = |s: &&State| matches!(s, State::Ready(..));
        let there = self.keys.values().filter(ready).count();
        [
            there as u64,
            self.pending as u64,
            self.compiled,
            self.loaded,
            self.waited.as_millis() as u64,
        ]
    }

    /// A draw with `key`: ask for its program if it is time, and whether
    /// `program` has it. With `fetch` the draw is given the pixel it draws
    /// over.
    pub fn draw(&mut self, gl: &glow::Context, key: &Key, fetch: bool) -> bool {
        self.draws += 1;
        if self.pending > 0 {
            self.take_made(gl);
        }
        if self.keys.len() > KEYS {
            self.keys.retain(|_, s| !matches!(s, State::Seen(_)));
        }
        let state = self.keys.entry(*key).or_insert(State::Seen(0));
        let seen = match state {
            State::Ready(_, last, undrawn) => {
                *last = self.draws;
                if let Some(kept) = undrawn.take()
                    && let Some(saved) = &self.saved
                {
                    // A driver may finish a program only as it draws with
                    // it, which can be long after it was loaded.
                    saved.mark_quickly();
                    self.calm = 0;
                    self.proved |= kept || !saved.binaries();
                }
                return true;
            }
            State::Asked | State::Failed => return false,
            State::Seen(n) => {
                *n += 1;
                *n
            }
        };
        let fetch = self.fetch.filter(|_| fetch);
        let kept = || {
            let saved = self.saved.as_ref();
            saved.is_some_and(|s| s.has(&mode(key, fetch.is_some())))
        };
        // A kept program is looked for once.
        let kept = seen == 1 && kept();
        if matches!(self.place, Where::Here) || seen >= DRAWS || kept {
            self.ask(gl, key, fetch, kept);
        }
        matches!(self.keys.get(key), Some(State::Ready(..)))
    }

    /// Get the program for `key`, whose state is `State::Seen`, at once
    /// or some time later. `saved` has it if `kept`.
    fn ask(&mut self, gl: &glow::Context, key: &Key, fetch: Fetch, kept: bool) {
        if matches!(self.place, Where::Between) && !kept {
            if self.out_of_time() {
                self.keys.insert(*key, State::Failed);
                return;
            }
            if self.had_one {
                return;
            }
            self.had_one = true;
        }
        self.calm = 0;
        let saved = self.saved.clone();
        if !matches!(self.place, Where::Beside(_))
            && let Some(saved) = &saved
        {
            saved.mark();
        }
        match &self.place {
            Where::Here => {
                let (program, kept) = make(gl, self.glsl, key, fetch, saved.as_deref());
                self.pending += 1;
                let (key, fetch) = (*key, fetch.is_some());
                let made = Made {
                    key,
                    fetch,
                    program,
                    kept,
                };
                self.take(gl, made);
            }
            Where::Between => {
                let began = Instant::now();
                let loaded = if kept {
                    load(gl, key, fetch, saved.as_deref())
                } else {
                    None
                };
                if kept && loaded.is_none() {
                    // The driver refused it, as it may refuse all of
                    // them: a new one waits for its turn.
                    self.waited += began.elapsed();
                    self.keys.insert(*key, State::Seen(DRAWS));
                    self.ask(gl, key, fetch, false);
                    return;
                }
                let started = (self.threads && !kept).then(|| start(gl, self.glsl, key, fetch));
                self.pending += 1;
                if let Some(Ok(linking)) = started {
                    self.keys.insert(*key, State::Asked);
                    self.linking.push(AtDriver {
                        key: *key,
                        fetch: fetch.is_some(),
                        linking,
                    });
                    self.waited += began.elapsed();
                } else {
                    let program = match loaded {
                        Some(program) => Ok(program),
                        None => compile(gl, self.glsl, key, fetch, saved.as_deref()),
                    };
                    self.waited += began.elapsed();
                    let (key, fetch) = (*key, fetch.is_some());
                    let made = Made {
                        key,
                        fetch,
                        program,
                        kept,
                    };
                    self.take(gl, made);
                }
            }
            Where::Beside(compiler) => {
                let (key, made) = (*key, self.made.0.clone());
                let open = Arc::clone(&self.open);
                let asked = compiler.run(move |gl, glsl| {
                    // The renderer went while this waited for its turn.
                    if !*locked(&open) {
                        return;
                    }
                    // Here, as the drawing would wait for the disk.
                    if let Some(saved) = &saved {
                        saved.mark();
                    }
                    let (program, kept) = make(gl, glsl, &key, fetch, saved.as_deref());
                    // SAFETY: the thread's context is current. The other
                    // context may use the program once this has finished.
                    unsafe { gl.finish() };
                    // The renderer takes it, or is gone.
                    let taken = locked(&open);
                    let back = if *taken {
                        let done = Made {
                            key,
                            fetch: fetch.is_some(),
                            program,
                            kept,
                        };
                        made.send(done).err().map(|back| back.0.program)
                    } else {
                        Some(program)
                    };
                    if let Some(Ok(program)) = back {
                        // SAFETY: as above.
                        unsafe { gl.delete_program(program.program) };
                    }
                });
                if !asked {
                    // The thread has ended, and none is made any more.
                    self.keys.insert(key, State::Failed);
                    return;
                }
                self.keys.insert(key, State::Asked);
                self.pending += 1;
                // A deterministic run doesn't depend on how long the
                // driver takes.
                if crate::deterministic::active()
                    && let Ok(made) = self.made.1.recv_timeout(std::time::Duration::from_secs(30))
                {
                    self.take(gl, made);
                }
            }
        }
    }

    /// The program for `key`, if it is ready.
    pub fn program(&self, key: &Key) -> Option<&Program<Triangle>> {
        match self.keys.get(key) {
            Some(State::Ready(program, ..)) => Some(program),
            _ => None,
        }
    }

    fn take(&mut self, gl: &glow::Context, made: Made) {
        let Made {
            key,
            fetch,
            program,
            kept,
        } = made;
        self.pending -= 1;
        self.compiled += !kept as u64;
        self.loaded += kept as u64;
        self.calm = 0;
        let state = match program {
            Ok(program) => State::Ready(Box::new(program), self.draws, Some(kept)),
            Err(e) => {
                if !self.keys.values().any(|s| matches!(s, State::Failed)) {
                    eprintln!("[3DFX] Drawing without the shader made for a mode: {e}");
                }
                State::Failed
            }
        };
        if let (Some(saved), State::Ready(..)) = (&self.saved, &state) {
            let mode = mode(&key, fetch);
            if !self.modes.contains(&mode) {
                self.modes.push(mode);
                saved.set_modes(&self.modes);
            }
        }
        self.keys.insert(key, state);
        let ready = self.keys.iter().filter_map(|(k, s)| match s {
            State::Ready(_, last, _) => Some((*last, *k)),
            _ => None,
        });
        if ready.clone().count() > MOST
            && let Some((_, oldest)) = ready.min()
            && let Some(State::Ready(old, ..)) = self.keys.remove(&oldest)
        {
            // SAFETY: the renderer's context is current (`VoodooGl`).
            unsafe { gl.delete_program(old.program) };
        }
    }

    /// Give the programs back to OpenGL.
    pub fn delete(self, gl: &glow::Context) {
        // The thread deletes the one it is at and leaves out the others.
        *locked(&self.open) = false;
        while let Ok(Made { program, .. }) = self.made.1.try_recv() {
            if let Ok(program) = program {
                // SAFETY: as in `take`.
                unsafe { gl.delete_program(program.program) };
            }
        }
        for at in self.linking {
            at.linking.delete(gl);
        }
        if let Some(saved) = &self.saved {
            saved.unmark(false);
        }
        for state in self.keys.into_values() {
            if let State::Ready(program, ..) = state {
                // SAFETY: as in `take`.
                unsafe { gl.delete_program(program.program) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names in `NAMES` are the shader's own, or a constant would be
    /// left out and its uniform keep its value of the draw before.
    #[test]
    fn a_variants_registers_are_constants() {
        let key = std::array::from_fn(|i| i as u32 + 1);
        let source = source(&key);
        for (i, name) in NAMES.iter().enumerate() {
            assert!(!source.contains(&format!("uniform int {name};")), "{name}");
            assert!(source.contains(&format!("const int {name} = {};", i + 1)));
        }
        assert_eq!(source.matches("u_alpha >> 24").count(), 0);
        assert_eq!(source.matches("uniform int u_alpha_ref;").count(), 1);
    }
}
