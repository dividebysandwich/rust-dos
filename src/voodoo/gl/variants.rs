//! The triangle program with a draw's mode registers compiled in: the
//! driver drops what the modes don't use, which makes a pixel cheaper than
//! with the one program that decides from uniforms.

use super::uniforms::Triangle;
use super::{TRIANGLE_FRAG, TRIANGLE_VERT};
use crate::render::program::{Program, compile_with};
use crate::video::shader::Glsl;
use glow::HasContext;
use std::collections::HashMap;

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

pub(super) type Key = [u32; NAMES.len()];

/// fbzMode's bits that triangle.frag reads: the depth test, the write
/// masks and the buffer drawn to are OpenGL's.
const FBZ_READ: u32 = 0x002B_390E;

/// A draw's registers as a key: without the bits its pixels don't read.
#[allow(clippy::too_many_arguments)]
pub(super) fn key(
    fbzcp: u32,
    fbz: u32,
    alpha: u32,
    fog: u32,
    tmode: [u32; 2],
    units: u32,
    gl_sampling: bool,
    dither: bool,
    card_blend: u32,
) -> Key {
    let mut mode = alpha & 1;
    if mode != 0 {
        mode |= alpha & 0xE;
    }
    if card_blend != 0 {
        mode |= alpha & 0x00FF_FF10;
    }
    let tmode = [0, 1].map(|n| if units & (1 << n) != 0 { tmode[n] } else { 0 });
    let fog = if fog & 1 != 0 { fog & 0x7F } else { 0 };
    let fbz = fbz & FBZ_READ;
    [
        fbzcp & 0x13FF_FFFF,
        fbz,
        mode,
        fog,
        tmode[0],
        tmode[1],
        units,
        gl_sampling as u32,
        dither as u32,
        card_blend,
        0,
    ]
}

/// triangle.frag with `key` compiled in.
fn source(key: &Key) -> String {
    let mut source = TRIANGLE_FRAG.replace("(u_alpha >> 24) & 0xFF", "u_alpha_ref");
    for (name, value) in NAMES.iter().zip(key) {
        let line = format!("uniform int {name};");
        debug_assert!(source.contains(&line), "{line}");
        let mut with = format!("const int {name} = {};", *value as i32);
        if *name == "u_alpha" {
            with += "\nuniform int u_alpha_ref;";
        }
        source = source.replace(&line, &with);
    }
    source
}

pub(super) struct Variants {
    glsl: Glsl,
    fetch: Option<(&'static str, &'static str)>,
    made: HashMap<Key, Option<Program<Triangle>>>,
    ms: f64,
}

impl Variants {
    pub fn new(glsl: Glsl, fetch: Option<(&'static str, &'static str)>) -> Option<Self> {
        let on = std::env::var("RUST_DOS_VOODOO_VARIANTS").is_ok_and(|v| v != "0");
        on.then(|| Self {
            glsl,
            fetch,
            made: HashMap::new(),
            ms: 0.0,
        })
    }

    /// Make the program for `key` if it is new; `fetch` gives it the pixel
    /// it draws over.
    pub fn make(
        &mut self,
        gl: &glow::Context,
        key: Key,
        fetch: bool,
        attributes: &[(u32, &str)],
    ) {
        if !self.made.contains_key(&key) {
            let started = std::time::Instant::now();
            let (extension, define) = self.fetch.filter(|_| fetch).unwrap_or(("", ""));
            let program = compile_with::<Triangle>(
                gl,
                self.glsl,
                ("", extension),
                "3dfx",
                TRIANGLE_VERT,
                &format!("{define}{}", source(&key)),
                attributes,
            )
            .inspect_err(|e| eprintln!("[VOODOO] {e}"))
            .ok();
            if let Some(p) = &program {
                // SAFETY: `VoodooGl`'s context is current; the caller picks
                // its program afterwards.
                unsafe {
                    gl.use_program(Some(p.program));
                    for (name, unit) in [("u_tex0", 1), ("u_tex1", 2), ("u_dst", 3)] {
                        let at = gl.get_uniform_location(p.program, name);
                        gl.uniform_1_i32(at.as_ref(), unit);
                    }
                }
            }
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            self.ms += ms;
            self.made.insert(key, program);
            eprintln!(
                "[VOODOO] triangle program {}: {ms:.1} ms, {:.0} ms in all, {key:x?}",
                self.made.len(),
                self.ms
            );
        }
    }

    /// The program for `key`, if there is one.
    pub fn program(&self, key: &Key) -> Option<&Program<Triangle>> {
        self.made.get(key)?.as_ref()
    }

    pub fn delete(&mut self, gl: &glow::Context) {
        for (_, p) in self.made.drain() {
            if let Some(p) = p {
                // SAFETY: as in `get`.
                unsafe { gl.delete_program(p.program) };
            }
        }
    }
}
