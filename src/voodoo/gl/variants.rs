//! The triangle program with a draw's mode registers compiled in. The one
//! program (`gl/triangle.frag`) can do everything the card's pixel
//! pipeline can, and asks its uniforms at every pixel what to do. With
//! the registers as constants, the driver leaves out what they don't use:
//! on a Mali-G52 a pixel then costs a quarter to a little over half as
//! much. The formulas are the same text, so the pixels are too.
//!
//! A new variant is compiled beside the drawing (`render::compiler`), and
//! the program with uniforms draws until it is ready. Without a second
//! context there are no variants.

use super::uniforms::Triangle;
use super::{TRIANGLE_ATTRIBUTES, TRIANGLE_FRAG, TRIANGLE_VERT};
use crate::render::compiler::Compiler;
use crate::render::program::{Program, compile_with};
use crate::video::shader::Glsl;
use glow::HasContext;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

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

fn compile(gl: &glow::Context, glsl: Glsl, key: &Key, fetch: Fetch) -> Result<Program<Triangle>, String> {
    let (extension, define) = fetch.unwrap_or(("", ""));
    let program = compile_with::<Triangle>(
        gl,
        glsl,
        ("", extension),
        "3dfx",
        TRIANGLE_VERT,
        &format!("{define}{}", source(key)),
        &TRIANGLE_ATTRIBUTES,
    )?;
    // SAFETY: the context is current on this thread, and the program its.
    unsafe {
        gl.use_program(Some(program.program));
        for (name, unit) in super::TRIANGLE_SAMPLERS {
            let at = gl.get_uniform_location(program.program, name);
            gl.uniform_1_i32(at.as_ref(), unit);
        }
        gl.use_program(None);
    }
    Ok(program)
}

enum State {
    /// Draws with the key so far.
    Seen(u32),
    /// Being compiled.
    Asked,
    /// The program, and when it last drew (`Variants::draws`).
    Ready(Box<Program<Triangle>>, u64),
    /// The driver refused it.
    Failed,
}

/// Where new programs are compiled.
pub(super) enum Where {
    /// On the thread that draws, at the first draw: for the tests.
    Here,
    Beside(Rc<Compiler>),
}

type Made = (Key, Result<Program<Triangle>, String>);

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
    /// Programs compiled, for the debugger.
    compiled: u64,
}

fn locked(open: &Mutex<bool>) -> MutexGuard<'_, bool> {
    open.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Variants {
    pub fn new(glsl: Glsl, fetch: Fetch, place: Where) -> Self {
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
        }
    }

    /// The programs there are, those being compiled, and how many were.
    pub fn counts(&self) -> [u64; 3] {
        let ready = |s: &&State| matches!(s, State::Ready(..));
        let there = self.keys.values().filter(ready).count();
        [there as u64, self.pending as u64, self.compiled]
    }

    /// A draw with `key`: ask for its program if it is time, and whether
    /// `program` has it. With `fetch` the draw is given the pixel it draws
    /// over.
    pub fn draw(&mut self, gl: &glow::Context, key: &Key, fetch: bool) -> bool {
        self.draws += 1;
        while self.pending > 0
            && let Ok(made) = self.made.1.try_recv()
        {
            self.take(gl, made);
        }
        if self.keys.len() > KEYS {
            self.keys.retain(|_, s| !matches!(s, State::Seen(_)));
        }
        let state = self.keys.entry(*key).or_insert(State::Seen(0));
        let seen = match state {
            State::Ready(_, last) => {
                *last = self.draws;
                return true;
            }
            State::Asked | State::Failed => return false,
            State::Seen(n) => {
                *n += 1;
                *n
            }
        };
        let fetch = self.fetch.filter(|_| fetch);
        match &self.place {
            Where::Here => {
                let program = compile(gl, self.glsl, key, fetch);
                self.pending += 1;
                self.take(gl, (*key, program));
            }
            Where::Beside(compiler) => {
                if seen < DRAWS {
                    return false;
                }
                let (key, made) = (*key, self.made.0.clone());
                let open = Arc::clone(&self.open);
                let asked = compiler.run(move |gl, glsl| {
                    // The renderer went while this waited for its turn.
                    if !*locked(&open) {
                        return;
                    }
                    let program = compile(gl, glsl, &key, fetch);
                    // SAFETY: the thread's context is current. The other
                    // context may use the program once this has finished.
                    unsafe { gl.finish() };
                    // The renderer takes it, or is gone.
                    let taken = locked(&open);
                    let back = if *taken {
                        made.send((key, program)).err().map(|back| back.0.1)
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
                    *state = State::Failed;
                    return false;
                }
                *state = State::Asked;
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
        matches!(self.keys.get(key), Some(State::Ready(..)))
    }

    /// The program for `key`, if it is ready.
    pub fn program(&self, key: &Key) -> Option<&Program<Triangle>> {
        match self.keys.get(key) {
            Some(State::Ready(program, _)) => Some(program),
            _ => None,
        }
    }

    fn take(&mut self, gl: &glow::Context, (key, program): Made) {
        self.pending -= 1;
        self.compiled += 1;
        let state = match program {
            Ok(program) => State::Ready(Box::new(program), self.draws),
            Err(e) => {
                if !self.keys.values().any(|s| matches!(s, State::Failed)) {
                    eprintln!("[3DFX] Drawing without the shader made for a mode: {e}");
                }
                State::Failed
            }
        };
        self.keys.insert(key, state);
        let ready = self.keys.iter().filter_map(|(k, s)| match s {
            State::Ready(_, last) => Some((*last, *k)),
            _ => None,
        });
        if ready.clone().count() > MOST
            && let Some((_, oldest)) = ready.min()
            && let Some(State::Ready(old, _)) = self.keys.remove(&oldest)
        {
            // SAFETY: the renderer's context is current (`VoodooGl`).
            unsafe { gl.delete_program(old.program) };
        }
    }

    /// Give the programs back to OpenGL.
    pub fn delete(self, gl: &glow::Context) {
        // The thread deletes the one it is at and leaves out the others.
        *locked(&self.open) = false;
        while let Ok((_, program)) = self.made.1.try_recv() {
            if let Ok(program) = program {
                // SAFETY: as in `take`.
                unsafe { gl.delete_program(program.program) };
            }
        }
        for state in self.keys.into_values() {
            if let State::Ready(program, _) = state {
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
