//! The 3dfx card drawn again with OpenGL at `voodoo_scale` times its
//! resolution, for the window and the libretro core's hardware rendering
//! (`renderer=opengl`). The card records what it draws (`super::mirror`);
//! here each of its colour buffers is the texture of a framebuffer object,
//! all sharing one depth texture, the triangles go through the card's pixel
//! pipeline in a shader (gl/triangle.frag) with OpenGL's depth test and
//! blending, and the front buffer through the card's gamma table is the
//! picture shown. With `voodoo_dither`, what the game draws dithered
//! (triangles and fastfills) is dithered to 5-6-5 as the card does it
//! (`set_dither`). With `voodoo_msaa`, the buffers are multisampled and
//! resolved into their textures before they are shown. The software
//! rasterizer's memory stays what screenshots, recordings and the debugger
//! see, and what the game reads back; it only draws what those can still
//! see (`super::backlog`).

use glow::HasContext;
use crate::render::compiler::Compiler;
use crate::render::overlay;
use crate::render::program::{Program, compile, compile_with};
use crate::render::readback::{self, Scratch};
use crate::render::saved::Saved;
use crate::video::Frame;
use crate::video::shader::Glsl;
use super::gpu::GpuLink;
use super::mirror::{
    AlphaPlanes, Blit, BlitSource, BufferCopy, BufferLoad, Command, Convert, Draw, DrawState, Fill,
    Frame as Recording, Key, Pixels, Scanout, Snapshot, Surface, Texture, Vertex,
};
use std::borrow::Cow;
use variants::{Variants, Where};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;
use std::rc::Rc;

const TRIANGLE_VERT: &str = include_str!("gl/triangle.vert");
const TRIANGLE_FRAG: &str = include_str!("gl/triangle.frag");
const QUAD_VERT: &str = include_str!("gl/quad.vert");
const PIXELS_FRAG: &str = include_str!("gl/pixels.frag");
const DEPTH_FRAG: &str = include_str!("gl/depth.frag");
const FILL_FRAG: &str = include_str!("gl/fill.frag");
const CLUT_FRAG: &str = include_str!("gl/clut.frag");
const BANSHEE_FRAG: &str = include_str!("gl/banshee.frag");
const BLIT_FRAG: &str = include_str!("gl/blit.frag");
const COPY_FRAG: &str = include_str!("gl/copy.frag");
const LOAD_FRAG: &str = include_str!("gl/load.frag");

mod reads;
mod uniforms;
mod variants;
use reads::Reads;
use uniforms::{Banshee, Blit2d, CopyQuad, FillQuad, LoadQuad, Quad, Triangle};

/// Bytes a row of the textures of the card's memory (`CardMemory`) at
/// most: a page (`tracker::PAGE`).
const MEMORY_ROW: u32 = 4096;

/// Limits below what the host's OpenGL allows, to try the renderer as a
/// smaller driver runs it: `RUST_DOS_GL_MAX_TEXTURE_SIZE=<texels>` lowers
/// the largest texture it assumes, `RUST_DOS_GL_NO_BLIT=1` leaves out the
/// program of the 2D operations, as if it didn't compile, and
/// `RUST_DOS_GL_NO_PER_SAMPLE=1` the program that blends each sample on
/// its own (`VoodooGl::per_sample`), as if the driver had no
/// GL_ARB_sample_shading. `RUST_DOS_GL_NO_READS=1` leaves out the reads
/// back on OpenGL ES (`VoodooGl::reads`), as if they failed there, and
/// `RUST_DOS_GL_NO_FETCH=1` the program that is given the pixel it draws
/// over (`VoodooGl::fetch`), as if the driver had no extension for it.
/// `RUST_DOS_GL_VARIANTS=0` leaves out the programs made for a draw's
/// registers (`gl/variants.rs`), and `RUST_DOS_GL_VARIANTS=now` makes
/// each at its first draw, before that goes on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    pub max_texture_size: Option<u32>,
    pub no_blit: bool,
    pub no_per_sample: bool,
    pub no_reads: bool,
    pub no_fetch: bool,
    pub no_variants: bool,
    pub variants_now: bool,
}

impl Limits {
    pub fn from_env() -> Self {
        Self {
            max_texture_size: std::env::var("RUST_DOS_GL_MAX_TEXTURE_SIZE")
                .ok()
                .and_then(|v| v.trim().parse().ok()),
            no_blit: std::env::var("RUST_DOS_GL_NO_BLIT").is_ok_and(|v| v != "0"),
            no_per_sample: std::env::var("RUST_DOS_GL_NO_PER_SAMPLE").is_ok_and(|v| v != "0"),
            no_reads: std::env::var("RUST_DOS_GL_NO_READS").is_ok_and(|v| v != "0"),
            no_fetch: std::env::var("RUST_DOS_GL_NO_FETCH").is_ok_and(|v| v != "0"),
            no_variants: std::env::var("RUST_DOS_GL_VARIANTS").is_ok_and(|v| v == "0"),
            variants_now: std::env::var("RUST_DOS_GL_VARIANTS").is_ok_and(|v| v == "now"),
        }
    }
}

/// Where the programs made for a draw's registers are kept between
/// starts (`render::saved`): the frontend's folder, the driver with
/// rust-dos's version, and the game, if its programs are to be loaded as
/// the machine starts.
pub struct Keep<'a> {
    pub dir: &'a std::path::Path,
    pub driver: &'a str,
    pub game: Option<&'a str>,
}

/// The triangle program's attributes and their places.
const TRIANGLE_ATTRIBUTES: [(u32, &str); 10] = [
    (0, "a_pos"),
    (1, "a_color"),
    (2, "a_zw"),
    (3, "a_tex0"),
    (4, "a_tex1"),
    (5, "a_lod"),
    (6, "a_dx0"),
    (7, "a_dy0"),
    (8, "a_dx1"),
    (9, "a_dy1"),
];

/// Its samplers and their texture units.
const TRIANGLE_SAMPLERS: [(&str, i32); 3] = [("u_tex0", 1), ("u_tex1", 2), ("u_dst", 3)];

/// The card's depth functions as OpenGL's.
const DEPTH_FUNCS: [u32; 8] =
    [glow::NEVER, glow::LESS, glow::EQUAL, glow::LEQUAL, glow::GREATER, glow::NOTEQUAL, glow::GEQUAL, glow::ALWAYS];
const TEXTURE_MAX_ANISOTROPY: u32 = 0x84FE;
const MAX_TEXTURE_MAX_ANISOTROPY: u32 = 0x84FF;

/// glTextureBarrier, which glow doesn't offer: what draws wrote before it,
/// texture fetches of the same texture after it see. Between two of them a
/// fragment may read the pixel it writes, if nothing else writes that
/// pixel (OpenGL 4.5, ARB_texture_barrier, NV_texture_barrier).
#[derive(Clone, Copy)]
pub struct TextureBarrier(unsafe extern "system" fn());

impl TextureBarrier {
    /// The barrier of `gl`'s context, where it has one, with `address`
    /// the context's own function lookup.
    ///
    /// # Safety
    ///
    /// The context must be current, and `address` must give its
    /// functions, or null.
    pub unsafe fn load(
        gl: &glow::Context,
        mut address: impl FnMut(&str) -> *const c_void,
    ) -> Option<Self> {
        let version = gl.version();
        let extensions = gl.supported_extensions();
        let name = if !version.is_embedded && (version.major, version.minor) >= (4, 5)
            || extensions.contains("GL_ARB_texture_barrier")
        {
            "glTextureBarrier"
        } else if extensions.contains("GL_NV_texture_barrier") {
            "glTextureBarrierNV"
        } else {
            return None;
        };
        let f = address(name);
        if f.is_null() {
            return None;
        }
        // SAFETY: the context has the function, which takes and returns
        // nothing, and `address` gave it.
        Some(Self(unsafe {
            std::mem::transmute::<*const c_void, unsafe extern "system" fn()>(f)
        }))
    }

    fn apply(self) {
        // SAFETY: see `VoodooGl`: the barrier's context is current.
        unsafe { (self.0)() }
    }
}

/// A colour buffer: its texture and the framebuffer object drawing into
/// it, or with multisampling, the one with the samples that is resolved
/// into it, and how many samples a pixel OpenGL gave it.
struct Target {
    fbo: glow::Framebuffer,
    color: glow::Texture,
    samples: Option<(glow::Framebuffer, glow::Renderbuffer, u32)>,
}

impl Target {
    /// The framebuffer to draw into.
    fn draw_fbo(&self) -> glow::Framebuffer {
        self.samples.map_or(self.fbo, |(fbo, _, _)| fbo)
    }

    /// Resolve the samples into the texture.
    fn resolve(&self, gl: &glow::Context, (w, h): (i32, i32)) {
        self.resolve_rows(gl, w, (0, h));
    }

    /// Resolve rows `y0..y1` of the samples, `w` wide, into the texture.
    fn resolve_rows(&self, gl: &glow::Context, w: i32, (y0, y1): (i32, i32)) {
        let Some((samples, _, _)) = self.samples else { return };
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(samples));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.fbo));
            gl.blit_framebuffer(0, y0, w, y1, 0, y0, w, y1, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    fn delete(self, gl: &glow::Context) {
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.delete_framebuffer(self.fbo);
            gl.delete_texture(self.color);
            if let Some((fbo, buffer, _)) = self.samples {
                gl.delete_framebuffer(fbo);
                gl.delete_renderbuffer(buffer);
            }
        }
    }
}

/// The depth buffer the colour buffers share: a texture, or with
/// multisampling a renderbuffer of samples.
#[derive(Clone, Copy)]
enum Depth {
    Texture(glow::Texture),
    Samples(glow::Renderbuffer),
}

/// Pixels frame buffer writes left, waiting to go into a buffer: RGBA of
/// the card's size, alpha where there is one, and the rectangle they are
/// in (left, right, top, bottom).
struct Staging {
    rgba: Vec<u8>,
    dirty: Option<[u32; 4]>,
}

/// Unfiltered texels can still blend mip levels when supported anisotropy
/// is enabled, while magnification remains nearest-neighbour.
fn sampling_filters(mode: u32, unfiltered: bool, anisotropy: Option<f32>) -> (u32, u32) {
    if unfiltered {
        let min = if anisotropy.is_some_and(|n| n > 1.0) {
            glow::NEAREST_MIPMAP_LINEAR
        } else {
            glow::NEAREST_MIPMAP_NEAREST
        };
        (min, glow::NEAREST)
    } else {
        let min = if mode & 2 != 0 { glow::LINEAR_MIPMAP_NEAREST } else { glow::NEAREST_MIPMAP_NEAREST };
        let mag = if mode & 4 != 0 { glow::LINEAR } else { glow::NEAREST };
        (min, mag)
    }
}

/// A texture of the card's, and the sampling it was last set up for.
struct GlTexture {
    texture: glow::Texture,
    levels: Vec<(u32, u32)>,
    level_count: usize,
    params: Option<[u32; 4]>,
    lod: Option<[f32; 2]>,
    anisotropy: Option<f32>,
}

/// How `CardMemory` lays the card's memory out in the layers of a 2D
/// array texture: byte `a` is texel `a % width` of row `a / width % rows`
/// of layer `a / (width * rows)`, all of them powers of two. A row is
/// `MEMORY_ROW` bytes, and a layer as many rows as OpenGL allows, so with
/// textures of 4096 texels or more 16 MB is one layer of 4096 rows. Under
/// a smaller limit (OpenGL 3 promises only 1024) the rows are narrower
/// and the memory takes several layers.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MemoryLayout {
    /// The bytes a row and a layer, as powers of two.
    row_bits: u32,
    layer_bits: u32,
    layers: u32,
}

impl MemoryLayout {
    /// The layout of `size` bytes in textures of at most `most` texels
    /// across and down, with at most `layers` layers.
    fn new(size: u32, most: u32, layers: u32) -> Result<Self, String> {
        let side = 1 << most.max(1).ilog2();
        let width = MEMORY_ROW.min(side);
        let rows = size.div_ceil(width).max(1).next_power_of_two();
        let layer_rows = rows.min(side);
        let layout = Self {
            row_bits: width.ilog2(),
            layer_bits: width.ilog2() + layer_rows.ilog2(),
            layers: rows / layer_rows,
        };
        if layout.layers > layers {
            return Err(format!(
                "OpenGL's textures have at most {most} texels a side and {layers} layers, \
                 too few for the card's memory of {size} bytes"
            ));
        }
        Ok(layout)
    }

    fn width(self) -> u32 {
        1 << self.row_bits
    }

    fn layer_rows(self) -> u32 {
        1 << (self.layer_bits - self.row_bits)
    }

    /// The rows of all the layers.
    fn rows(self) -> u32 {
        self.layers * self.layer_rows()
    }

    /// Rows `first..last` of the memory as the rows of the layers they
    /// are in: each layer's number and its rows `first..last`.
    fn spans(self, first: u32, last: u32) -> impl Iterator<Item = (u32, u32, u32)> {
        let n = self.layer_rows();
        let last = last.min(self.rows());
        (first / n..last.div_ceil(n)).filter_map(move |layer| {
            let (top, bottom) = (first.max(layer * n), last.min(layer * n + n));
            (top < bottom).then(|| (layer, top - layer * n, bottom - layer * n))
        })
    }

    /// `spans` of rows `first..last`, each with the bytes it takes of
    /// those rows' bytes in order.
    fn parts(
        self,
        first: u32,
        last: u32,
    ) -> impl Iterator<Item = (u32, u32, u32, std::ops::Range<usize>)> {
        let (n, w) = (self.layer_rows(), self.width() as usize);
        self.spans(first, last).map(move |(layer, top, bottom)| {
            let from = (layer * n + top - first) as usize * w;
            (layer, top, bottom, from..from + (bottom - top) as usize * w)
        })
    }

    /// What the shaders' `u_mem_layout` takes for memory of `size`
    /// bytes.
    fn uniform(self, size: u32) -> [i32; 3] {
        [
            size.max(1) as i32 - 1,
            self.row_bits as i32,
            self.layer_bits as i32,
        ]
    }
}

/// A Banshee's or Voodoo3's memory as an integer texture array of bytes
/// (`MemoryLayout`), which the picture is composed from.
/// `Command::Memory` brings it the pages the card's memory changed, and
/// 2D operations draw into it (`blit`) through a framebuffer a layer,
/// reading what was there before from a copy of the rows they read
/// (`copy`).
struct CardMemory {
    texture: glow::Texture,
    copy: glow::Texture,
    /// A framebuffer drawing into each layer of `texture`, and of `copy`.
    fbos: Vec<glow::Framebuffer>,
    copy_fbos: Vec<glow::Framebuffer>,
    /// The card's memory in bytes, which the textures have rows for, and
    /// how they hold it.
    size: u32,
    layout: MemoryLayout,
    /// OpenGL's largest texture: texels a side, and layers.
    most: (u32, u32),
}

impl CardMemory {
    fn new(gl: &glow::Context, most: (u32, u32)) -> Result<Self, String> {
        let layout = MemoryLayout::new(MEMORY_ROW, most.0, most.1)?;
        let texture = texture_array(gl)?;
        let copy = match texture_array(gl) {
            Ok(copy) => copy,
            Err(e) => {
                // SAFETY: see `VoodooGl`.
                unsafe { gl.delete_texture(texture) };
                return Err(e);
            }
        };
        let mut memory = Self {
            texture,
            copy,
            fbos: Vec::new(),
            copy_fbos: Vec::new(),
            size: 0,
            layout,
            most,
        };
        // What was made goes again when the memory can't be drawn into.
        if let Err(e) = memory.allocate(gl, MEMORY_ROW) {
            memory.delete(gl);
            return Err(e);
        }
        Ok(memory)
    }

    /// Rows for `size` bytes, their contents not yet known. When OpenGL
    /// can't make them, the memory has no rows (`usable`): nothing goes
    /// into it or is read back, and the card does its 2D operations in
    /// software.
    fn allocate(&mut self, gl: &glow::Context, size: u32) -> Result<(), String> {
        self.size = size;
        let made = MemoryLayout::new(size, self.most.0, self.most.1)
            .and_then(|layout| self.storage(gl, layout).map(|()| layout));
        match made {
            Ok(layout) => {
                self.layout = layout;
                Ok(())
            }
            Err(e) => {
                self.layout.layers = 0;
                Err(e)
            }
        }
    }

    /// Whether the memory has its rows (`allocate`).
    fn usable(&self) -> bool {
        self.layout.layers > 0
    }

    /// The textures and framebuffers for `layout`.
    fn storage(&mut self, gl: &glow::Context, layout: MemoryLayout) -> Result<(), String> {
        let (w, h) = (layout.width() as i32, layout.layer_rows() as i32);
        let layers = layout.layers as usize;
        let (format, kind) = (glow::RED_INTEGER, glow::UNSIGNED_BYTE);
        // SAFETY: see `VoodooGl`.
        unsafe {
            for (texture, fbos) in [
                (self.texture, &mut self.fbos),
                (self.copy, &mut self.copy_fbos),
            ] {
                let none = glow::PixelUnpackData::Slice(None);
                gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(texture));
                let (target, r8ui) = (glow::TEXTURE_2D_ARRAY, glow::R8UI as i32);
                gl.tex_image_3d(target, 0, r8ui, w, h, layers as i32, 0, format, kind, none);
                for fbo in fbos.drain(layers.min(fbos.len())..) {
                    gl.delete_framebuffer(fbo);
                }
                while fbos.len() < layers {
                    fbos.push(gl.create_framebuffer()?);
                }
                for (layer, &fbo) in fbos.iter().enumerate() {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                    let (target, at, layer) =
                        (glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, layer as i32);
                    gl.framebuffer_texture_layer(target, at, Some(texture), 0, layer);
                    let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                    if status != glow::FRAMEBUFFER_COMPLETE {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                        return Err(format!(
                            "the card's memory can't be drawn into ({status:04X}h)"
                        ));
                    }
                }
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
        }
        Ok(())
    }

    /// The row byte `a` is in.
    fn row(&self, a: u32) -> u32 {
        a >> self.layout.row_bits
    }

    /// Copy rows `first..last` into the copy the 2D operations read.
    fn copy_rows(&self, gl: &glow::Context, first: u32, last: u32) {
        let w = self.layout.width() as i32;
        // A blit between framebuffers keeps to the scissor box, which
        // the draw before may have left on: with it, the rows outside
        // the box would keep what an earlier copy saw of them (#3128).
        // SAFETY: see `VoodooGl`.
        unsafe { gl.disable(glow::SCISSOR_TEST) };
        for (layer, top, bottom) in self.layout.spans(first, last) {
            let (top, bottom) = (top as i32, bottom as i32);
            let layer = layer as usize;
            // SAFETY: see `VoodooGl`.
            unsafe {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbos[layer]));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.copy_fbos[layer]));
                let (bits, nearest) = (glow::COLOR_BUFFER_BIT, glow::NEAREST);
                gl.blit_framebuffer(0, top, w, bottom, 0, top, w, bottom, bits, nearest);
            }
        }
        // SAFETY: see `VoodooGl`.
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
    }

    /// Bytes from byte `at` on (which starts a page) into `out`, whole
    /// pages, on OpenGL ES through the pass of `reads`. False, with `out`
    /// as it was, if the texture hasn't them all, or the pass nothing to
    /// draw them into.
    fn read(&self, gl: &glow::Context, reads: Option<&Reads>, at: u32, out: &mut [u8]) -> bool {
        let w = self.layout.width() as usize;
        let (first, rows) = (at as usize / w, out.len() / w);
        let whole = (at as usize).is_multiple_of(w) && out.len().is_multiple_of(w);
        if !whole || first + rows > self.layout.rows() as usize {
            return false;
        }
        let (format, kind) = (glow::RED_INTEGER, glow::UNSIGNED_BYTE);
        let parts = self.layout.parts(first as u32, (first + rows) as u32);
        // SAFETY: see `VoodooGl`.
        unsafe {
            for (layer, top, bottom, bytes) in parts {
                if let Some(reads) = reads {
                    let (from, rows) = ((layer, w as u32), (top, bottom));
                    if !reads.bytes(gl, self.texture, from, rows, &mut out[bytes]) {
                        restore(gl);
                        return false;
                    }
                    continue;
                }
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbos[layer as usize]));
                gl.read_buffer(glow::COLOR_ATTACHMENT0);
                let rect = (0, top as i32, w as i32, (bottom - top) as i32);
                readback::read_rows(gl, rect, format, kind, &mut out[bytes]);
            }
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        }
        true
    }

    /// `bytes` of a memory of `size` bytes, from byte `at` on, which
    /// starts a page.
    fn put(&mut self, gl: &glow::Context, size: u32, at: u32, bytes: &[u8]) {
        if size != self.size
            && let Err(e) = self.allocate(gl, size)
        {
            eprintln!("[DISPLAY] {e}: 2D operations stay on the CPU");
            return;
        }
        let layout = self.layout;
        let w = layout.width() as usize;
        let first = at as usize / w;
        let rows = (size as usize).div_ceil(w).saturating_sub(first);
        let bytes = &bytes[..bytes.len().min(rows * w)];
        let full = bytes.len() / w;
        let put = |first: usize, data: &[u8]| {
            let last = first + data.len() / w;
            for (layer, top, bottom, bytes) in layout.parts(first as u32, last as u32) {
                let pixels = glow::PixelUnpackData::Slice(Some(&data[bytes]));
                let (y, h, z) = (top as i32, (bottom - top) as i32, layer as i32);
                let (target, format, kind) = (
                    glow::TEXTURE_2D_ARRAY,
                    glow::RED_INTEGER,
                    glow::UNSIGNED_BYTE,
                );
                // SAFETY: see `VoodooGl`.
                unsafe {
                    gl.tex_sub_image_3d(target, 0, 0, y, z, w as i32, h, 1, format, kind, pixels)
                };
            }
        };
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.texture));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        }
        if full > 0 {
            put(first, &bytes[..full * w]);
        }
        if bytes.len() > full * w {
            let mut last = bytes[full * w..].to_vec();
            last.resize(w, 0);
            put(first + full, &last);
        }
        // SAFETY: see `VoodooGl`.
        unsafe { gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4) };
    }

    fn delete(&mut self, gl: &glow::Context) {
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.delete_texture(self.texture);
            gl.delete_texture(self.copy);
            for fbo in self.fbos.drain(..).chain(self.copy_fbos.drain(..)) {
                gl.delete_framebuffer(fbo);
            }
        }
    }
}

/// What composes a Banshee's or Voodoo3's picture (`compose`): the
/// program, the card's memory, its cursor's planes and its CLUT as
/// textures, and the texture of what the frame has over the picture.
/// The program of the 2D operations (`blit`), or why there is none: the
/// picture is composed without it, and the card does its 2D operations
/// in software.
struct BansheeGl {
    program: Program<Banshee>,
    blit: Result<Program<Blit2d>, String>,
    /// The program of `BufferLoad`, there when `blit` is: both draw
    /// the card's memory into what the renderer has.
    load: Option<Program<LoadQuad>>,
    memory: CardMemory,
    cursor: glow::Texture,
    clut: glow::Texture,
    screen: Option<(glow::Texture, (u32, u32))>,
}

impl BansheeGl {
    fn new(gl: &glow::Context, glsl: Glsl, limits: Limits) -> Result<Self, String> {
        // SAFETY: see `VoodooGl`.
        let (side, layers) = unsafe {
            let side = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(1) as u32;
            let layers = gl.get_parameter_i32(glow::MAX_ARRAY_TEXTURE_LAYERS).max(1) as u32;
            let side = limits.max_texture_size.map_or(side, |m| m.clamp(1, side));
            (side, layers)
        };
        // All of the card's memory has to fit, not only what it has now.
        MemoryLayout::new(super::banshee::MEMORY as u32, side, layers)?;
        let program: Program<Banshee> = compile(gl, glsl, "3dfx", QUAD_VERT, BANSHEE_FRAG, &[])?;
        let mut blit: Result<Program<Blit2d>, String> = if limits.no_blit {
            Err("RUST_DOS_GL_NO_BLIT is set".to_string())
        } else {
            compile(gl, glsl, "3dfx", QUAD_VERT, BLIT_FRAG, &[])
        };
        let load = match &blit {
            Ok(_) => match compile::<LoadQuad>(gl, glsl, "3dfx", QUAD_VERT, LOAD_FRAG, &[]) {
                Ok(load) => Some(load),
                Err(e) => {
                    if let Ok(b) = std::mem::replace(&mut blit, Err(e)) {
                        // SAFETY: see `VoodooGl`.
                        unsafe { gl.delete_program(b.program) };
                    }
                    None
                }
            },
            Err(_) => None,
        };
        // SAFETY: see `VoodooGl`.
        unsafe {
            if let Ok(blit) = &blit {
                gl.use_program(Some(blit.program));
                for (name, unit) in [("u_mem", 0), ("u_buf", 1)] {
                    gl.uniform_1_i32(gl.get_uniform_location(blit.program, name).as_ref(), unit);
                }
            }
            if let Some(load) = &load {
                gl.use_program(Some(load.program));
                gl.uniform_1_i32(gl.get_uniform_location(load.program, "u_mem").as_ref(), 0);
            }
            gl.use_program(Some(program.program));
            for (name, unit) in [
                ("u_mem", 0),
                ("u_desk_buf", 1),
                ("u_ovl_buf", 2),
                ("u_cursor", 3),
                ("u_clut", 4),
            ] {
                gl.uniform_1_i32(
                    gl.get_uniform_location(program.program, name).as_ref(),
                    unit,
                );
            }
            gl.use_program(None);
            let cursor = texture(gl, glow::NEAREST)?;
            let (format, kind) = (glow::RED_INTEGER, glow::UNSIGNED_BYTE);
            let zeros = glow::PixelUnpackData::Slice(Some(&[0u8; 1024]));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8UI as i32,
                16,
                64,
                0,
                format,
                kind,
                zeros,
            );
            let clut = texture(gl, glow::NEAREST)?;
            let zeros = glow::PixelUnpackData::Slice(Some(&[0u8; 512 * 4]));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                512,
                1,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                zeros,
            );
            Ok(Self {
                program,
                blit,
                load,
                memory: CardMemory::new(gl, (side, layers))?,
                cursor,
                clut,
                screen: None,
            })
        }
    }

    fn destroy(&mut self, gl: &glow::Context) {
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.delete_program(self.program.program);
            if let Ok(blit) = &self.blit {
                gl.delete_program(blit.program);
            }
            if let Some(load) = &self.load {
                gl.delete_program(load.program);
            }
            self.memory.delete(gl);
            for t in [self.cursor, self.clut] {
                gl.delete_texture(t);
            }
            if let Some((t, _)) = self.screen.take() {
                gl.delete_texture(t);
            }
        }
    }
}

// Every `unsafe` below is a call into OpenGL on the context `GlScreen`
// keeps current.
pub struct VoodooGl {
    scale: u32,
    /// Samples a pixel with multisampling, or 1.
    samples: u32,
    /// The requested anisotropy factor.
    anisotropy: u32,
    /// The effective factor when the OpenGL extension is available.
    texture_anisotropy: Option<f32>,
    /// Whether to dither where the game dithers (`set_dither`).
    dither: bool,
    /// The buffers' size in the card's pixels.
    width: u32,
    height: u32,
    /// The colour buffers by word offset in the card's memory, and the
    /// depth texture they share if the card has an auxiliary buffer.
    targets: HashMap<u32, Target>,
    depth: Option<Depth>,
    /// The colour buffer whose alpha holds what the card's auxiliary
    /// buffer has while it keeps alpha planes, followed from the commands
    /// as the recording follows it.
    alpha: AlphaPlanes,
    /// Whether a colour buffer's alpha may hold alpha planes: they stay
    /// there when `alpha` loses their owner, as frame buffer writes to the
    /// auxiliary buffer change only some of them.
    alpha_used: bool,
    /// Frame buffer writes waiting: a colour buffer's, or with None the
    /// auxiliary buffer's.
    staging: HashMap<Option<u32>, Staging>,
    staging_texture: glow::Texture,
    textures: HashMap<u32, GlTexture>,
    texture_bytes: Vec<u8>,
    /// The gamma table as 256 entries a component, and the table it is.
    lut: glow::Texture,
    lut_of: Option<[u32; 33]>,
    /// The picture shown, and its size.
    composite: Option<(Target, (u32, u32))>,
    /// A copy of the pixels a blended draw goes over, which the shader
    /// blends with as the card does (`card_blend`), its size, and its
    /// samples a pixel. With 1 it is a texture of pixels, resolved from
    /// the samples where the buffer has them; with more it is a
    /// multisample texture holding the buffer's samples, which
    /// `per_sample` reads. None in the pair where OpenGL couldn't make one
    /// of that size, which isn't tried again until the size changes.
    blend_copy: BlendCopy,
    /// Where the driver has it, the barrier that lets the shader read the
    /// buffer it draws into, which `card_blend` then does instead of
    /// reading a copy.
    texture_barrier: Option<TextureBarrier>,
    /// The pixels drawn since `card_blend`'s reads last saw the buffer.
    unread: Unread,
    triangle: Program<Triangle>,
    /// With samples, the triangle program that blends each sample with
    /// what that sample holds (`PER_SAMPLE` in gl/triangle.frag), for the
    /// draws that blend as the card does. None without samples, or where
    /// the driver has no GL_ARB_sample_shading or no multisample texture
    /// with the buffer's samples to copy them into: those draws then
    /// blend every sample of a pixel with the pixel's resolved colour.
    per_sample: Option<Program<Triangle>>,
    /// Without samples on OpenGL ES, the triangle program that the driver
    /// gives the pixel it draws over (`fetch`), for the draws that blend as
    /// the card does. A copy of the pixels before each of them would end
    /// the pass, which a GPU that draws in tiles then stores and loads
    /// again.
    fetch: Option<Program<Triangle>>,
    /// `fetch`'s lines for a shader.
    fetch_lines: Option<(&'static str, &'static str)>,
    /// The programs made for a draw's registers (`gl/variants.rs`).
    variants: Option<variants::Variants>,
    glsl: Glsl,
    limits: Limits,
    pixels: Program<Quad>,
    depth_program: Program<Quad>,
    clut_program: Program<Quad>,
    fill_program: Program<FillQuad>,
    copy_program: Program<CopyQuad>,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    /// No attributes: the quads make their corners from the vertex number.
    quad_vao: glow::VertexArray,
    /// What the card shows: its front buffer, and its gamma table.
    front: Option<u32>,
    clut: [u32; 33],
    /// A Banshee's picture instead, which `banshee` composes (or the
    /// reason it can't), without the memory, which is in `banshee`'s
    /// textures.
    scanout: Option<Box<Scanout>>,
    banshee: Result<BansheeGl, String>,
    /// Commands the card handed over before the frame ended
    /// (`run_early`) since the last frame.
    ran_early: bool,
    /// Where `read_buffer` picks one sample of each block of a scaled
    /// colour buffer, and `copy` keeps the rows it moves within one.
    picked: RefCell<Scratch>,
    /// Where `read_buffer` resolves a multisampled depth buffer.
    resolved: RefCell<Scratch>,
    /// The reads back that need a pass of their own on OpenGL ES. None on
    /// desktop OpenGL, and where `read_problem` says why there are none.
    reads: Option<Reads>,
    read_problem: Option<String>,
    /// The bytes of the last read, kept for the next.
    read_bytes: RefCell<Vec<u8>>,
    /// The pixels drawn over the picture last composed, kept from one
    /// picture to the next for their room (`draw_over`).
    over: RefCell<Vec<u8>>,
}

/// The renderer and its context as the card reaches them between frames
/// (`gpu::GpuLink`), shared with the front end that shows the picture.
/// The renderer is None while there is none.
pub struct SharedGl {
    pub gl: Rc<glow::Context>,
    pub renderer: Rc<RefCell<Option<VoodooGl>>>,
}

impl GpuLink for SharedGl {
    fn ready(&self) -> bool {
        let renderer = self.renderer.borrow();
        let ready = |b: &BansheeGl| b.blit.is_ok() && b.memory.usable();
        renderer.as_ref().is_some_and(|r| r.banshee.as_ref().is_ok_and(ready))
    }

    fn run(&mut self, commands: Vec<Command>) {
        if let Some(renderer) = self.renderer.borrow_mut().as_mut() {
            renderer.run_early(&self.gl, &commands);
        }
    }

    fn start(&mut self) {
        // SAFETY: see `VoodooGl`.
        unsafe { self.gl.flush() };
    }

    fn read(&mut self, at: u32, out: &mut [u8]) -> bool {
        let renderer = self.renderer.borrow();
        renderer.as_ref().is_some_and(|r| r.read_memory(&self.gl, at, out))
    }

    fn read_buffer(&mut self, dest: Option<u32>, rows: (u32, u32), out: &mut [u16]) -> bool {
        let renderer = self.renderer.borrow();
        renderer
            .as_ref()
            .is_some_and(|r| r.read_buffer(&self.gl, dest, rows, out))
    }

    fn programs(&self) -> Option<[u64; 5]> {
        self.renderer.borrow().as_ref()?.programs()
    }
}

impl VoodooGl {
    /// Draw at `scale` times the card's size with `samples` a pixel (as
    /// many as OpenGL has at most), and the requested texture anisotropy,
    /// within the `Limits` the environment sets.
    pub fn new(
        gl: &glow::Context,
        glsl: Glsl,
        scale: u32,
        samples: u32,
        anisotropy: u32,
    ) -> Result<Self, String> {
        Self::with_limits(gl, glsl, scale, samples, anisotropy, Limits::from_env())
    }

    /// `new` within `limits`.
    pub fn with_limits(
        gl: &glow::Context,
        glsl: Glsl,
        scale: u32,
        samples: u32,
        anisotropy: u32,
        limits: Limits,
    ) -> Result<Self, String> {
        let attributes = TRIANGLE_ATTRIBUTES;
        let triangle: Program<Triangle> =
            compile(gl, glsl, "3dfx", TRIANGLE_VERT, TRIANGLE_FRAG, &attributes)?;
        let fill_program: Program<FillQuad> = compile(gl, glsl, "3dfx", QUAD_VERT, FILL_FRAG, &[])?;
        let pixels: Program<Quad> = compile(gl, glsl, "3dfx", QUAD_VERT, PIXELS_FRAG, &[])?;
        let depth_program: Program<Quad> = compile(gl, glsl, "3dfx", QUAD_VERT, DEPTH_FRAG, &[])?;
        let clut_program: Program<Quad> = compile(gl, glsl, "3dfx", QUAD_VERT, CLUT_FRAG, &[])?;
        let copy_program: Program<CopyQuad> = compile(gl, glsl, "3dfx", QUAD_VERT, COPY_FRAG, &[])?;
        // SAFETY: see `VoodooGl`.
        let most = unsafe { gl.get_parameter_i32(glow::MAX_SAMPLES) };
        let samples = samples.clamp(1, most.max(1) as u32);
        let per_sample = if samples > 1 && !limits.no_per_sample {
            // The program reads the copy as a sampler2DMS (GLSL 1.50) and
            // writes gl_SampleMask (GL_ARB_sample_shading). The copy is a
            // multisample texture, which may allow fewer samples than a
            // renderbuffer. Without one of them the draws blend with the
            // pixels' resolved colours, as they do without the program.
            // The limit is asked only of a context with GLSL 1.50 (OpenGL
            // 3.2), as an older one has no such parameter and would queue
            // an error.
            let sample_shading = gl.supported_extensions().contains("GL_ARB_sample_shading");
            let missing = if glsl != Glsl::Gl150 {
                Some("needs GLSL 1.50".to_string())
            } else if !sample_shading {
                Some("no GL_ARB_sample_shading".to_string())
            } else {
                // SAFETY: see `VoodooGl`.
                let most = unsafe { gl.get_parameter_i32(glow::MAX_COLOR_TEXTURE_SAMPLES) };
                (most < samples as i32).then(|| format!("textures hold at most {most} samples"))
            };
            let program = match missing {
                Some(reason) => Err(reason),
                None => {
                    let defines =
                        "#extension GL_ARB_sample_shading : require\n#define PER_SAMPLE\n";
                    let fragment = format!("{defines}{TRIANGLE_FRAG}");
                    compile::<Triangle>(gl, glsl, "3dfx", TRIANGLE_VERT, &fragment, &attributes)
                }
            };
            program
                .inspect_err(|e| {
                    eprintln!("[VOODOO] blending pixels, not samples, with voodoo_msaa: {e}")
                })
                .ok()
        } else {
            None
        };
        let fetch_lines = fetch(gl, glsl).filter(|_| samples == 1 && !limits.no_fetch);
        let fetch = match fetch_lines {
            Some((extension, define)) => {
                let fragment = format!("{define}{TRIANGLE_FRAG}");
                let extensions = ("", extension);
                let (vertex, card) = (TRIANGLE_VERT, "3dfx");
                compile_with::<Triangle>(gl, glsl, extensions, card, vertex, &fragment, &attributes)
                    .inspect_err(|e| eprintln!("[VOODOO] blending with a copy of the pixels: {e}"))
                    .ok()
            }
            None => None,
        };
        let banshee = BansheeGl::new(gl, glsl, limits);
        let reads = match glsl {
            Glsl::Es300 if limits.no_reads => Err("RUST_DOS_GL_NO_READS is set".to_string()),
            Glsl::Es300 => Reads::new(gl, glsl).map(Some),
            Glsl::Gl130 | Glsl::Gl150 => Ok(None),
        };
        let (reads, read_problem) = match reads {
            Ok(reads) => (reads, None),
            Err(e) => (None, Some(e)),
        };
        // SAFETY: see `VoodooGl`.
        let mut made = unsafe {
            let triangle_samplers = &TRIANGLE_SAMPLERS[..];
            let programs = [
                (triangle.program, triangle_samplers),
                (pixels.program, &[("u_src", 0)][..]),
                (depth_program.program, &[("u_src", 0)][..]),
                (clut_program.program, &[("u_src", 0), ("u_lut", 1)][..]),
                (copy_program.program, &[("u_src", 0)][..]),
            ];
            let per_sample_program = per_sample.as_ref().map(|p| (p.program, triangle_samplers));
            let fetch_program = fetch.as_ref().map(|p| (p.program, triangle_samplers));
            let more = per_sample_program.into_iter().chain(fetch_program);
            for (program, samplers) in programs.into_iter().chain(more) {
                gl.use_program(Some(program));
                for &(name, unit) in samplers {
                    gl.uniform_1_i32(gl.get_uniform_location(program, name).as_ref(), unit);
                }
            }
            if let Some(p) = &per_sample {
                gl.use_program(Some(p.program));
                // Every sample, until a draw picks one.
                p.uniforms.u_sample.set(gl, -1);
            }
            gl.use_program(None);

            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = std::mem::size_of::<Vertex>() as i32;
            // Each attribute where its field of `Vertex` is.
            let tex = std::mem::offset_of!(Vertex, tex);
            let grad = std::mem::offset_of!(Vertex, grad);
            let vec3 = std::mem::size_of::<[f32; 3]>();
            for (index, size, offset) in [
                (0, 2, std::mem::offset_of!(Vertex, pos)),
                (1, 4, std::mem::offset_of!(Vertex, color)),
                (2, 2, std::mem::offset_of!(Vertex, zw)),
                (3, 3, tex),
                (4, 3, tex + vec3),
                (5, 2, std::mem::offset_of!(Vertex, lod)),
                (6, 3, grad),
                (7, 3, grad + vec3),
                (8, 3, grad + 2 * vec3),
                (9, 3, grad + 3 * vec3),
            ] {
                let offset = offset as i32;
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(index, size, glow::FLOAT, false, stride, offset);
            }
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            let quad_vao = gl.create_vertex_array()?;
            let staging_texture = texture(gl, glow::NEAREST)?;
            let lut = texture(gl, glow::NEAREST)?;
            let extensions = gl.supported_extensions();
            let texture_anisotropy = (anisotropy > 1
                && extensions
                    .iter()
                    .any(|e| e == "GL_EXT_texture_filter_anisotropic" || e == "GL_ARB_texture_filter_anisotropic"))
            .then(|| {
                // SAFETY: see `VoodooGl`.
                (anisotropy as f32).min(gl.get_parameter_f32(MAX_TEXTURE_MAX_ANISOTROPY))
            });
            Self {
                scale: scale.max(1),
                samples,
                anisotropy,
                texture_anisotropy,
                dither: true,
                width: 0,
                height: 0,
                targets: HashMap::new(),
                depth: None,
                alpha: AlphaPlanes::default(),
                alpha_used: false,
                staging: HashMap::new(),
                staging_texture,
                textures: HashMap::new(),
                texture_bytes: Vec::new(),
                lut,
                lut_of: None,
                composite: None,
                blend_copy: None,
                texture_barrier: None,
                unread: Unread::default(),
                triangle,
                per_sample,
                fetch,
                fetch_lines,
                variants: limits
                    .variants_now
                    .then(|| Variants::new(gl, glsl, fetch_lines, Where::Here, None)),
                glsl,
                limits,
                pixels,
                depth_program,
                clut_program,
                fill_program,
                copy_program,
                vao,
                vbo,
                quad_vao,
                front: None,
                clut: [0; 33],
                scanout: None,
                banshee,
                ran_early: false,
                picked: RefCell::new(Scratch::colour()),
                resolved: RefCell::new(Scratch::depth()),
                reads,
                read_problem,
                read_bytes: RefCell::new(Vec::new()),
                over: RefCell::new(Vec::new()),
            }
        };
        if made.reads.is_some() {
            let started = web_time::Instant::now();
            made.read_problem = made.check_reads(gl).err();
            if made.read_problem.is_some() {
                // What the driver refused left its errors queued, where the
                // next check of the context's errors (xBRZ's allocation,
                // for one) would take them for its own.
                // SAFETY: see `VoodooGl`.
                unsafe { readback::drop_errors(gl) };
            }
            if let Some(reads) = &mut made.reads {
                reads.tried = started.elapsed();
            }
        }
        Ok(made)
    }

    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// The samples a pixel asked for, which OpenGL may have fewer of.
    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// Whether a draw that blends as the card does blends each sample with
    /// its own value (`per_sample`), rather than with the pixel's.
    pub fn blends_samples(&self) -> bool {
        self.per_sample.is_some()
    }

    pub fn anisotropy(&self) -> u32 {
        self.anisotropy
    }

    /// Dither to 5-6-5 as the card does where the game turns dithering on
    /// (`voodoo_dither`, on when the renderer starts), or keep 8 bits a
    /// colour. It applies to what is drawn from then on.
    pub fn set_dither(&mut self, on: bool) {
        self.dither = on;
    }

    /// Blend with the buffer being drawn into through `barrier`, the
    /// context's (`TextureBarrier::load`), or with None through a copy.
    pub fn set_texture_barrier(&mut self, barrier: Option<TextureBarrier>) {
        self.texture_barrier = barrier;
        self.unread.forget();
    }

    /// Whether `set_compiler` would have a use for a compiler: not where
    /// the environment leaves the programs out, or has them made at their
    /// first draw.
    pub fn wants_compiler(&self) -> bool {
        self.variants.is_none() && !self.limits.no_variants
    }

    /// Have the programs for a draw's registers made (`gl/variants.rs`)
    /// by `compiler`, or with None between two draws, unless the
    /// environment says otherwise, and keep them as `keep` says. False if
    /// two runs ended while they were made, so that none are.
    pub fn make_programs(
        &mut self,
        gl: &glow::Context,
        compiler: Option<Rc<Compiler>>,
        keep: Option<Keep>,
    ) -> bool {
        if !self.wants_compiler() {
            return true;
        }
        let place = compiler.map_or(Where::Between, Where::Beside);
        let saved = match keep {
            Some(Keep { dir, driver, game }) => {
                let text = variants::text(self.glsl, self.fetch_lines);
                let Some(saved) = Saved::open(gl, dir, driver, &[text.as_str()], game) else {
                    self.limits.no_variants = true;
                    return false;
                };
                let pauses = matches!(place, Where::Between) && !variants::has_threads(gl);
                if pauses && !saved.binaries() && self.glsl == Glsl::Gl150 {
                    // Each run would wait for its programs again (macOS).
                    // Graphics chips slow enough to gain from them mostly
                    // have OpenGL ES.
                    self.limits.no_variants = true;
                    return true;
                }
                Some(saved)
            }
            None => None,
        };
        let mut variants = Variants::new(gl, self.glsl, self.fetch_lines, place, saved);
        variants.start(gl);
        self.variants = Some(variants);
        true
    }

    /// `Variants::counts`, where there are any.
    pub fn programs(&self) -> Option<[u64; 5]> {
        self.variants.as_ref().map(Variants::counts)
    }

    /// Give everything back to OpenGL.
    pub fn destroy(mut self, gl: &glow::Context) {
        self.drop_targets(gl);
        // SAFETY: see `VoodooGl`.
        unsafe {
            for (_, t) in self.textures.drain() {
                gl.delete_texture(t.texture);
            }
            if let Some((target, _)) = self.composite.take() {
                target.delete(gl);
            }
            if let Some((Some(target), _)) = self.blend_copy.take() {
                target.delete(gl);
            }
            gl.delete_texture(self.staging_texture);
            gl.delete_texture(self.lut);
            if let Some(variants) = self.variants.take() {
                variants.delete(gl);
            }
            for p in [self.per_sample.take(), self.fetch.take()]
                .into_iter()
                .flatten()
            {
                gl.delete_program(p.program);
            }
            for program in [
                self.triangle.program,
                self.pixels.program,
                self.depth_program.program,
                self.clut_program.program,
                self.fill_program.program,
                self.copy_program.program,
            ] {
                gl.delete_program(program);
            }
            gl.delete_vertex_array(self.vao);
            gl.delete_vertex_array(self.quad_vao);
            gl.delete_buffer(self.vbo);
            self.picked.get_mut().delete(gl);
            self.resolved.get_mut().delete(gl);
        }
        if let Some(reads) = &self.reads {
            reads.delete(gl);
        }
        if let Ok(banshee) = &mut self.banshee {
            banshee.destroy(gl);
        }
    }

    fn drop_targets(&mut self, gl: &glow::Context) {
        // SAFETY: see `VoodooGl`.
        unsafe {
            for (_, target) in self.targets.drain() {
                target.delete(gl);
            }
            match self.depth.take() {
                Some(Depth::Texture(depth)) => gl.delete_texture(depth),
                Some(Depth::Samples(depth)) => gl.delete_renderbuffer(depth),
                None => {}
            }
        }
    }

    /// Why a Banshee's picture can't be composed here, if it can't.
    pub fn banshee_problem(&self) -> Option<&str> {
        self.banshee.as_ref().err().map(String::as_str)
    }

    /// Why a Banshee's 2D operations can't be done here (the card then
    /// does them in software), if its picture can be composed and they
    /// can't.
    pub fn gpu_2d_problem(&self) -> Option<&str> {
        self.banshee.as_ref().ok()?.blit.as_ref().err().map(String::as_str)
    }

    /// Draw `recording`; whether the picture may have changed with it.
    pub fn run(&mut self, gl: &glow::Context, mut recording: Recording) -> bool {
        let mut changed = std::mem::take(&mut self.ran_early)
            || !recording.commands.is_empty()
            || self.front != recording.front
            || self.clut != recording.clut;
        changed |= recording.scanout != self.scanout;
        // What the card shows before its commands, which draw at the
        // levels it asks for (`level_scale`).
        self.scanout = recording.scanout.take();
        self.front = recording.front;
        self.run_commands(gl, &recording.commands);
        self.clut = recording.clut;
        if let Some(variants) = &mut self.variants {
            variants.frame(gl);
        }
        changed
    }

    /// The scale the triangles' texels pick their levels for
    /// (`triangle.frag`). Where the screen shows one of the buffers drawn
    /// into, it shows them at `voodoo_scale`, and the levels are the ones
    /// the card would take at that resolution: sharper above 1x. Where it
    /// shows none of them, the buffers reach the screen only through the
    /// card's memory (a Banshee game that copies its 3D into a desktop of
    /// another format), at the card's resolution, and the levels are the
    /// card's: a game whose smaller levels are other pictures than its
    /// larger ones (Giants fades a terrain texture out with them) would
    /// otherwise look different whenever what OpenGL drew is read back,
    /// and frames the software rasterizer draws would look different from
    /// those OpenGL draws.
    fn level_scale(&self) -> f32 {
        let shown = match &self.scanout {
            Some(s) => {
                let overlay = s.overlay.as_ref().and_then(|o| o.surface.buffer);
                [s.desktop.buffer, overlay]
            }
            None => [self.front, None],
        };
        let drawn = shown
            .into_iter()
            .flatten()
            .any(|b| self.targets.contains_key(&b));
        if drawn { self.scale as f32 } else { 1.0 }
    }

    /// Do `commands`, part of a frame's recording that the card hands
    /// over before the frame ends (`gpu`): the picture may change with
    /// them, which the frame's `run` says.
    pub fn run_early(&mut self, gl: &glow::Context, commands: &[Command]) {
        self.ran_early |= !commands.is_empty();
        self.run_commands(gl, commands);
    }

    /// Bytes of the card's memory from byte `at` on (which starts a
    /// page) as the renderer has them, into `out`. False, with `out` as
    /// it was, if it hasn't them: it keeps no copy of the memory, or one
    /// too small.
    pub fn read_memory(&self, gl: &glow::Context, at: u32, out: &mut [u8]) -> bool {
        let reads = self.reads.as_ref();
        self.banshee
            .as_ref()
            .is_ok_and(|b| b.memory.read(gl, reads, at, out))
    }

    /// Rows `top..bottom` of a buffer's pixels as drawn, at the card's
    /// resolution, row by row from the top (`GpuLink::read_buffer`):
    /// colour buffer `key` in 5-6-5, or with None the depth buffer's
    /// 16-bit values. Each of the card's pixels is the sample nearest the
    /// middle of its block of `scale` by `scale`, which holds the pixel
    /// the card would draw there: an average would mix the edges of what
    /// was drawn. The colours are picked out on the GPU, so only the
    /// card's pixels come back. False if there is no such buffer, or
    /// `out` isn't the rows' size.
    pub fn read_buffer(
        &self,
        gl: &glow::Context,
        key: Option<u32>,
        (top, bottom): (u32, u32),
        out: &mut [u16],
    ) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        // The auxiliary buffer's alpha planes are in a colour buffer's
        // alpha channel (`AlphaPlanes`), its depth in the depth buffer.
        let alpha = key.is_none() && self.alpha.owner.is_some();
        let target = match key.or(self.alpha.owner) {
            Some(offs) => self.targets.get(&offs),
            None => self.depth.and(self.targets.values().next()),
        };
        let rows = (bottom as usize).saturating_sub(top as usize);
        let Some(target) =
            target.filter(|_| bottom as usize <= h && rows > 0 && out.len() == w * rows)
        else {
            return false;
        };
        let scale = self.scale.max(1) as usize;
        let (sw, sh) = self.scaled();
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            let mut bytes = self.read_bytes.borrow_mut();
            if key.is_some() || alpha {
                // Only the rows asked for: a game reading the buffer
                // reads it a band at a time (`lfb_band`).
                let band = (top as i32 * scale as i32, bottom as i32 * scale as i32);
                target.resolve_rows(gl, sw, band);
                bytes.resize(w * rows * 4, 0);
                let (width, height) = (w as i32, rows as i32);
                // A blit without filtering to the card's size takes the
                // sample at the middle of each block.
                let picked = if scale > 1 {
                    let Some(picked) = pick(
                        gl,
                        &mut self.picked.borrow_mut(),
                        target.fbo,
                        (sw, top as i32 * scale as i32),
                        scale as i32,
                        (width, height),
                    ) else {
                        restore(gl);
                        return false;
                    };
                    Some(picked)
                } else {
                    None
                };
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(picked.unwrap_or(target.fbo)));
                let y = if picked.is_some() { 0 } else { top as i32 };
                let rect = (0, y, width, height);
                readback::read_rows(gl, rect, glow::RGBA, glow::UNSIGNED_BYTE, &mut bytes);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
                // The colours are 5-6-5 values widened by repeating their
                // top bits, which the top bits give back. The alpha planes
                // hold the alpha in a word of its own (`Row::finish`).
                for (value, rgba) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    let [r, g, b, a] = rgba.map(u16::from);
                    *value = if alpha { a } else { (r >> 3) << 11 | (g >> 2) << 5 | b >> 3 };
                }
            } else {
                let band = ((top as usize * scale) as i32, (rows * scale) as i32);
                let Some(from) = self.resolve_depth(gl, target, (sw, sh), band) else {
                    restore(gl);
                    return false;
                };
                if let Some(reads) = &self.reads {
                    let depth = match self.depth {
                        Some(Depth::Texture(depth)) => Some(depth),
                        _ => self.resolved.borrow().texture(),
                    };
                    let size = (w as u32, scale as u32);
                    let read =
                        depth.is_some_and(|d| reads.depths(gl, d, size, (top, bottom), &mut bytes));
                    restore(gl);
                    if !read {
                        return false;
                    }
                    let packed = bytes.as_chunks::<2>().0.chunks_exact(w.next_multiple_of(2));
                    for (out, row) in out.chunks_exact_mut(w).zip(packed) {
                        for (value, &bytes) in out.iter_mut().zip(row) {
                            *value = u16::from_le_bytes(bytes);
                        }
                    }
                    return true;
                }
                bytes.resize(sw as usize * rows * scale * 4, 0);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(from));
                let rect = (0, band.0, sw, band.1);
                readback::read_rows(gl, rect, glow::DEPTH_COMPONENT, glow::FLOAT, &mut bytes);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                let depth = bytes.as_chunks::<4>().0;
                let middle = |x: usize, y: usize| {
                    (y * scale + scale / 2) * sw as usize + x * scale + scale / 2
                };
                // Depth is the card's value over 65535 (`triangle.frag`).
                for (i, value) in out.iter_mut().enumerate() {
                    let depth = f32::from_ne_bytes(depth[middle(i % w, i / w)]);
                    *value = (depth * 65535.0).round().clamp(0.0, 65535.0) as u16;
                }
            }
            restore(gl);
        }
        true
    }

    /// The framebuffer whose depth buffer has the values of the band of
    /// `height` rows from row `y` up of a buffer of size `(w, h)`: with
    /// multisampling the depth scratch, which gets one sample a pixel of
    /// them. None if there is none to resolve them into.
    ///
    /// # Safety
    /// See `VoodooGl`.
    unsafe fn resolve_depth(
        &self,
        gl: &glow::Context,
        target: &Target,
        (w, h): (i32, i32),
        (y, height): (i32, i32),
    ) -> Option<glow::Framebuffer> {
        // SAFETY: the caller's.
        unsafe {
            Some(match target.samples {
                None => target.fbo,
                Some((samples, _, _)) => {
                    let resolved = self.resolved.borrow_mut().bind(gl, (w, h))?;
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(samples));
                    let (top, bottom) = (y, y + height);
                    gl.blit_framebuffer(
                        0,
                        top,
                        w,
                        bottom,
                        0,
                        top,
                        w,
                        bottom,
                        glow::DEPTH_BUFFER_BIT,
                        glow::NEAREST,
                    );
                    resolved
                }
            })
        }
    }

    fn run_commands(&mut self, gl: &glow::Context, commands: &[Command]) {
        self.unread.forget();
        for command in commands {
            self.alpha.command(command);
            self.alpha_used |= self.alpha.owner.is_some();
            // Only triangles draw what `unread` can follow; textures
            // aren't drawn into, and staged pixels are drawn by
            // `flush_staging`, which forgets then.
            let drawn = matches!(
                command,
                Command::Draw(_)
                    | Command::Texture(_)
                    | Command::FreeTexture(_)
                    | Command::Pixels(_)
            );
            if !drawn {
                self.unread.forget();
            }
            match command {
                Command::Resync(snapshot) => self.resync(gl, snapshot),
                Command::Draw(draw) => {
                    self.flush_staging(gl, Some(draw.state.dest));
                    self.flush_staging(gl, None);
                    self.draw(gl, draw);
                }
                Command::Fill(fill) => {
                    self.flush_staging(gl, Some(fill.dest));
                    self.flush_staging(gl, None);
                    self.fill(gl, fill);
                }
                Command::Pixels(pixels) => self.stage(pixels),
                Command::Texture(texture) => self.upload(gl, texture),
                Command::FreeTexture(id) => {
                    if let Some(t) = self.textures.remove(id) {
                        // SAFETY: see `VoodooGl`.
                        unsafe { gl.delete_texture(t.texture) };
                    }
                }
                Command::Memory { size, at, bytes } => {
                    if let Ok(banshee) = &mut self.banshee {
                        banshee.memory.put(gl, *size, *at, bytes);
                    }
                }
                Command::Blit(blit) => {
                    if let BlitSource::Buffer { buffer, .. } = blit.src {
                        self.flush_staging(gl, Some(buffer));
                    }
                    self.blit(gl, blit);
                }
                Command::Copy(copy) => {
                    self.flush_staging(gl, Some(copy.from));
                    self.flush_staging(gl, Some(copy.to));
                    self.copy(gl, copy);
                }
                Command::Load(load) => {
                    self.flush_staging(gl, Some(load.to));
                    self.load(gl, load);
                }
            }
        }
        let keys: Vec<_> = self.staging.keys().copied().collect();
        for key in keys {
            self.flush_staging(gl, key);
        }
        restore(gl);
    }

    /// A 2D operation in the card's memory (`mirror::Blit`).
    fn blit(&mut self, gl: &glow::Context, blit: &Blit) {
        let scaled = self.scaled();
        let buffer = match blit.src {
            BlitSource::Buffer { buffer, .. } => {
                let Some(target) = self.targets.get(&buffer) else { return };
                target.resolve(gl, scaled);
                Some(target.color)
            }
            _ => None,
        };
        let Ok(banshee) = &mut self.banshee else { return };
        let Ok(p) = &banshee.blit else { return };
        let memory = &banshee.memory;
        let layout = memory.layout;
        let rows = |(a, b): (u32, u32)| (memory.row(a), memory.row(b.saturating_sub(1)) + 1);
        // What the blit reads, as it was before it: the source, and the
        // destination only for its key or a conversion that keeps some
        // of its pixels.
        if blit.dst_key.is_some() || blit.convert == Convert::WidenChanged {
            let (first, last) = rows(blit.dst_span());
            memory.copy_rows(gl, first, last);
        }
        if let Some(span) = blit.src_span() {
            let (first, last) = rows(span);
            memory.copy_rows(gl, first, last);
        }
        let i = |v: u32| v as i32;
        let key = |k: &Option<Key>| match k {
            Some(k) => ([i(k.low), i(k.high), 1], k.masks.map(i)),
            None => ([0; 3], [0; 3]),
        };
        let (src_key, src_masks) = key(&blit.src_key);
        let (dst_key, dst_masks) = key(&blit.dst_key);
        let (kind, plane, rect, fill) = match &blit.src {
            BlitSource::Fill(v) => (0, None, [0; 4], *v),
            BlitSource::Memory { plane, rect } => (1, Some(*plane), *rect, 0),
            BlitSource::Buffer { rect, .. } => (2, None, *rect, 0),
        };
        let src = plane.map_or([kind, 0, 0, 1], |p| [kind, i(p.start), i(p.stride), i(p.bpp)]);
        let convert = match blit.convert {
            Convert::None => 0,
            Convert::Widen => 1,
            Convert::Narrow => 2,
            Convert::ClearTop => 3,
            Convert::WidenChanged => 4,
        };
        let (w, h) = (layout.width() as i32, layout.layer_rows() as i32);
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.viewport(0, 0, w, h);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(p.program));
            let u = &p.uniforms;
            u.u_size.set(gl, [w as f32, h as f32]);
            u.u_mem_layout.set(gl, layout.uniform(memory.size));
            let d = &blit.dst;
            u.u_dst.set(gl, [i(d.start), i(d.stride.max(1)), i(d.bpp.clamp(1, 4))]);
            let src_tiled = plane.is_some_and(|p| p.tiled);
            u.u_tiled.set(gl, [d.tiled as i32, src_tiled as i32]);
            u.u_area.set(gl, blit.area);
            u.u_src.set(gl, src);
            u.u_src_rect.set(gl, rect);
            u.u_fill.set(gl, i(fill));
            let [mx, my] = blit.mirror.map(i32::from);
            u.u_mode.set(gl, [mx, my, convert, self.scale as i32]);
            u.u_src_key.set(gl, src_key);
            u.u_src_masks.set(gl, src_masks);
            u.u_dst_key.set(gl, dst_key);
            u.u_dst_masks.set(gl, dst_masks);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(memory.copy));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(buffer.unwrap_or(self.lut)));
            gl.bind_vertex_array(Some(self.quad_vao));
            // The layer drawn into last: most rectangles stay in it.
            let mut bound = None;
            for &r in &blit.rects {
                let (first, last) = rows(blit.dst.span(r));
                u.u_clip.set(gl, r);
                for (layer, top, bottom) in layout.spans(first, last) {
                    if bound != Some(layer) {
                        let fbo = memory.fbos[layer as usize];
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                        u.u_layer.set(gl, layer as i32);
                        bound = Some(layer);
                    }
                    u.u_rect.set(gl, [0.0, top as f32, w as f32, bottom as f32]);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
            }
            gl.active_texture(glow::TEXTURE0);
        }
    }

    /// A surface in the card's memory into a colour buffer
    /// (`mirror::BufferLoad`), from the renderer's copy of the memory.
    fn load(&mut self, gl: &glow::Context, load: &BufferLoad) {
        let [w, h] = load.size.map(|v| v as f32);
        let (Some(target), Ok(banshee)) = (self.targets.get(&load.to), &self.banshee) else {
            return;
        };
        let Some(p) = &banshee.load else { return };
        let fbo = target.draw_fbo();
        let memory = &banshee.memory;
        let plane = &load.plane;
        let i = |v: u32| v as i32;
        // The colours change, and the alpha planes stay.
        self.unread.forget();
        let (sw, sh) = self.scaled();
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.viewport(0, 0, sw, sh);
            gl.disable(glow::BLEND);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DEPTH_TEST);
            gl.color_mask(true, true, true, false);
            gl.use_program(Some(p.program));
            let u = &p.uniforms;
            u.u_rect.set(gl, [0.0, 0.0, w, h]);
            u.u_size.set(gl, [self.width as f32, self.height as f32]);
            u.u_mem_layout.set(gl, memory.layout.uniform(memory.size));
            u.u_plane.set(gl, [i(plane.start), i(plane.stride), i(plane.bpp)]);
            u.u_scale.set(gl, self.scale as f32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(memory.texture));
            gl.bind_vertex_array(Some(self.quad_vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    /// A copy between colour buffers (`mirror::BufferCopy`), block by
    /// block of `scale` by `scale` pixels: every sample of a pixel of the
    /// destination gets the source's pixel as resolved, which is what a
    /// read back of either takes (`read_buffer`). Without samples it is a
    /// blit between the framebuffers, and within one buffer two of them,
    /// through the colour scratch: OpenGL ES refuses a blit from a buffer
    /// into itself, also where the rectangles share no pixel (section
    /// 4.3.3 of its 3.0.6 specification). With samples it is a quad drawn
    /// from the source's texture into the destination's samples, as
    /// OpenGL blits into a framebuffer of samples only from one with the
    /// same rectangle.
    fn copy(&mut self, gl: &glow::Context, copy: &BufferCopy) {
        let [left, right, top, bottom] = copy.rect;
        let [x, y] = copy.src;
        let (w, h) = (right.saturating_sub(left), bottom.saturating_sub(top));
        let within = |x: u32, y: u32| x + w <= self.width && y + h <= self.height;
        if w == 0 || h == 0 || !within(left, top) || !within(x, y) {
            return;
        }
        let (Some(from), Some(to)) = (self.targets.get(&copy.from), self.targets.get(&copy.to))
        else {
            return;
        };
        let quad = [left, top, left + w, top + h].map(|v| v as f32);
        let s = self.scale as i32;
        let (sw, sh) = self.scaled();
        let [left, top, x, y, w, h] = [left, top, x, y, w, h].map(|v| v as i32 * s);
        from.resolve_rows(gl, sw, (y, y + h));
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            if to.samples.is_none() {
                let (source, y) = if copy.from == copy.to {
                    // The rows whole, as `pick` takes them.
                    let mut scratch = self.picked.borrow_mut();
                    match pick(gl, &mut scratch, from.fbo, (sw, y), 1, (sw, h)) {
                        Some(rows) => (rows, 0),
                        None => (from.fbo, y),
                    }
                } else {
                    (from.fbo, y)
                };
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(source));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to.fbo));
                let (bits, nearest) = (glow::COLOR_BUFFER_BIT, glow::NEAREST);
                let (x1, y1, right, bottom) = (x + w, y + h, left + w, top + h);
                gl.blit_framebuffer(x, y, x1, y1, left, top, right, bottom, bits, nearest);
            } else {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.draw_fbo()));
                gl.viewport(0, 0, sw, sh);
                gl.disable(glow::BLEND);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::STENCIL_TEST);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(from.color));
                let program = &self.copy_program;
                gl.use_program(Some(program.program));
                program.uniforms.u_rect.set(gl, quad);
                program.uniforms.u_size.set(gl, [self.width as f32, self.height as f32]);
                program.uniforms.u_offset.set(gl, [x - left, y - top]);
                gl.bind_vertex_array(Some(self.quad_vao));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    /// The buffers as they are in the card's memory, in its layout.
    fn resync(&mut self, gl: &glow::Context, snapshot: &Snapshot) {
        self.drop_targets(gl);
        self.staging.clear();
        self.alpha_used = false;
        let layout = &snapshot.layout;
        (self.width, self.height) = (layout.width.max(1), layout.height.max(1));
        let (w, h) = self.scaled();
        // SAFETY: see `VoodooGl`.
        unsafe {
            self.depth = layout.aux.and_then(|_| {
                if self.samples > 1 {
                    let depth = gl.create_renderbuffer().ok()?;
                    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
                    let samples = self.samples as i32;
                    gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, glow::DEPTH24_STENCIL8, w, h);
                    gl.bind_renderbuffer(glow::RENDERBUFFER, None);
                    return Some(Depth::Samples(depth));
                }
                let depth = texture(gl, glow::NEAREST).ok()?;
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::DEPTH24_STENCIL8 as i32,
                    w,
                    h,
                    0,
                    glow::DEPTH_STENCIL,
                    glow::UNSIGNED_INT_24_8,
                    glow::PixelUnpackData::Slice(None),
                );
                Some(Depth::Texture(depth))
            });
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            for &offs in &layout.color {
                if self.targets.contains_key(&offs) {
                    continue;
                }
                if let Ok(target) = target(gl, (w, h), self.samples, self.depth) {
                    gl.clear_color(0.0, 0.0, 0.0, 1.0);
                    gl.clear_depth(1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                    self.targets.insert(offs, target);
                }
            }
            gl.bind_texture(glow::TEXTURE_2D, Some(self.staging_texture));
            let none = glow::PixelUnpackData::Slice(None);
            let (w, h) = (self.width as i32, self.height as i32);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, none);
        }
        for (&offs, pixels) in layout.color.iter().zip(&snapshot.color) {
            self.stage_rows(Some(offs), pixels);
            self.flush_staging(gl, Some(offs));
        }
        if let Some(aux) = &snapshot.aux {
            self.stage_rows(None, aux);
            self.flush_staging(gl, None);
        }
    }

    fn scaled(&self) -> (i32, i32) {
        ((self.width * self.scale) as i32, (self.height * self.scale) as i32)
    }

    /// The staging area of a buffer.
    fn staging(&mut self, key: Option<u32>) -> &mut Staging {
        let size = (self.width * self.height * 4) as usize;
        self.staging.entry(key).or_insert_with(|| Staging { rgba: vec![0; size], dirty: None })
    }

    /// The whole of a buffer's pixels, `width * height` of them.
    fn stage_rows(&mut self, key: Option<u32>, pixels: &[u16]) {
        let (w, h) = (self.width, self.height);
        let staging = self.staging(key);
        for (out, &value) in staging.rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            out.copy_from_slice(&rgba(key, value));
        }
        staging.dirty = Some([0, w, 0, h]);
    }

    fn stage(&mut self, pixels: &Pixels) {
        let (w, h) = (self.width, self.height);
        if pixels.y >= h || pixels.x >= w {
            return;
        }
        let key = pixels.dest;
        let x1 = (pixels.x + pixels.values.len() as u32).min(w);
        let staging = self.staging(key);
        let row = (pixels.y * w) as usize;
        for (x, &value) in (pixels.x..x1).zip(&pixels.values) {
            let at = (row + x as usize) * 4;
            staging.rgba[at..at + 4].copy_from_slice(&rgba(key, value));
        }
        let rect = [pixels.x, x1, pixels.y, pixels.y + 1];
        staging.dirty = Some(match staging.dirty {
            None => rect,
            Some([l, r, t, b]) => [l.min(rect[0]), r.max(rect[1]), t.min(rect[2]), b.max(rect[3])],
        });
    }

    /// Draw the staged pixels of a buffer into it.
    fn flush_staging(&mut self, gl: &glow::Context, key: Option<u32>) {
        let w = self.width;
        let scale = self.scale;
        let fbo = match key {
            Some(offs) => self.targets.get(&offs).map(Target::draw_fbo),
            None => self.depth.and(self.targets.values().next().map(Target::draw_fbo)),
        };
        let Some(staging) = self.staging.get_mut(&key) else { return };
        let Some([x0, x1, y0, y1]) = staging.dirty.take() else { return };
        let Some(fbo) = fbo else { return };
        // Depth writes leave the colours as they were.
        if key.is_some() {
            self.unread.forget();
        }
        let program = if key.is_some() { &self.pixels } else { &self.depth_program };
        let (sw, sh) = ((self.width * scale) as i32, (self.height * scale) as i32);
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.staging_texture));
            let rows = &staging.rgba[(y0 * w * 4) as usize..(y1 * w * 4) as usize];
            let pixels = glow::PixelUnpackData::Slice(Some(rows));
            let (y, h) = (y0 as i32, (y1 - y0) as i32);
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, y, w as i32, h, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.viewport(0, 0, sw, sh);
            gl.disable(glow::BLEND);
            gl.disable(glow::SCISSOR_TEST);
            if key.is_some() {
                gl.disable(glow::DEPTH_TEST);
                gl.color_mask(true, true, true, false);
            } else {
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(glow::ALWAYS);
                gl.depth_mask(true);
                gl.color_mask(false, false, false, false);
            }
            gl.use_program(Some(program.program));
            program.uniforms.u_rect.set(gl, [x0 as f32, y0 as f32, x1 as f32, y1 as f32]);
            program.uniforms.u_size.set(gl, [self.width as f32, self.height as f32]);
            program.uniforms.u_scale.set(gl, scale as f32);
            gl.bind_vertex_array(Some(self.quad_vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
        for y in y0..y1 {
            for x in x0..x1 {
                staging.rgba[((y * w + x) * 4 + 3) as usize] = 0;
            }
        }
    }

    fn upload(&mut self, gl: &glow::Context, texture: &Texture) {
        if let std::collections::hash_map::Entry::Vacant(e) = self.textures.entry(texture.id) {
            let Ok(t) = self::texture(gl, glow::NEAREST) else { return };
            e.insert(GlTexture {
                texture: t,
                levels: Vec::new(),
                level_count: 0,
                params: None,
                lod: None,
                anisotropy: None,
            });
        }
        let Some(entry) = self.textures.get_mut(&texture.id) else { return };
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(entry.texture));
            if entry.levels.len() < texture.levels.len() {
                entry.levels.resize(texture.levels.len(), (0, 0));
            }
            for (i, level) in texture.levels.iter().enumerate() {
                self.texture_bytes.clear();
                self.texture_bytes.extend(
                    level
                        .argb
                        .iter()
                        .flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]),
                );
                let size = (level.width, level.height);
                if entry.levels[i] == size {
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        i as i32,
                        0,
                        0,
                        level.width as i32,
                        level.height as i32,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&self.texture_bytes)),
                    );
                } else {
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        i as i32,
                        glow::RGBA8 as i32,
                        level.width as i32,
                        level.height as i32,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&self.texture_bytes)),
                    );
                    entry.levels[i] = size;
                }
            }
            if entry.level_count != texture.levels.len() {
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAX_LEVEL,
                    texture.levels.len() as i32 - 1,
                );
                entry.level_count = texture.levels.len();
            }
        }
    }

    fn draw(&mut self, gl: &glow::Context, draw: &Draw) {
        let s = &draw.state;
        let size = self.scaled();
        let Some(target) = self.targets.get(&s.dest) else {
            return;
        };
        // Where the game dithers, the shader blends as the card does,
        // with the pixels underneath: read from the buffer itself behind a
        // texture barrier, or without one (or with samples, which the
        // shader can't read) from a copy made first. With samples the copy
        // keeps them where `per_sample` can read them, and each sample
        // blends with its own value: a pixel on an edge has samples of the
        // triangles on both sides, and blending them all with the pixel's
        // average would blend a triangle's samples with the other's.
        let mut card_blend = self.dither
            && s.alpha_mode & (1 << 4) != 0
            && s.fbz_mode & (1 << 8) != 0
            && s.fbz_mode & (1 << 9) != 0;
        // On OpenGL ES the driver may give the shader that pixel, in the
        // order the triangles come.
        let single = target.samples.is_none();
        let fetch = self.fetch.as_ref().filter(|_| card_blend && single);
        let barrier = self
            .texture_barrier
            .filter(|_| card_blend && single && fetch.is_none());
        let mut copy_samples = match target.samples {
            Some((_, _, n)) if self.per_sample.is_some() => n,
            _ => 1,
        };
        // A new copy has none of the buffer yet. Only a draw that reads
        // the copy makes one: one that doesn't, or one behind the barrier
        // (where there is no copy), leaves `unread` following.
        if card_blend && barrier.is_none() && fetch.is_none() {
            let mut made = blend_copy_ready(&mut self.blend_copy, gl, size, copy_samples);
            if made.is_none() && copy_samples > 1 {
                // OpenGL has no copy of the samples (`blend_copy_ready`
                // said why): blend pixels, as without the program, from
                // now on.
                eprintln!("[VOODOO] blending pixels, not samples, with voodoo_msaa");
                if let Some(p) = self.per_sample.take() {
                    // SAFETY: see `VoodooGl`.
                    unsafe { gl.delete_program(p.program) };
                }
                copy_samples = 1;
                made = blend_copy_ready(&mut self.blend_copy, gl, size, copy_samples);
            }
            if made == Some(true) {
                self.unread.forget();
            }
            card_blend = made.is_some();
        }
        let per_sample = card_blend && barrier.is_none() && copy_samples > 1;
        let fbz = s.fbz_mode;
        let depth_test = fbz & (1 << 4) != 0;
        let func = ((fbz >> 5) & 7) as usize;
        if depth_test && func == 0 {
            return;
        }
        let alpha_planes = fbz & (1 << 18) != 0;
        // The alpha planes are the auxiliary buffer: without one the card
        // keeps no alpha and blends with 255 (`Row::finish`).
        let has_alpha = s.aux && alpha_planes;
        let has_depth = s.aux && !alpha_planes && self.depth.is_some();
        let depth_write = has_depth && fbz & (1 << 10) != 0;
        let constant_depth = has_depth && depth_test && fbz & (1 << 20) != 0;
        let rgb = fbz & (1 << 9) != 0;
        let (w, h) = size;
        let scale = self.scale as f32;
        let p = match (&self.per_sample, fetch) {
            (_, Some(p)) => p,
            (Some(p), None) if per_sample => p,
            _ => &self.triangle,
        };
        // The program made for these registers, once there is one. The
        // depth of a draw with a constant depth to test takes two passes of
        // one program, which stays the common one.
        let mut p = p;
        if !per_sample
            && !constant_depth
            && let Some(variants) = &mut self.variants
        {
            let mut units = 0;
            let mut tmode = [0; 2];
            for (unit, t) in s.tmu.iter().enumerate() {
                if let Some(t) = t.as_ref().filter(|t| self.textures.contains_key(&t.texture)) {
                    units |= 1 << unit;
                    tmode[unit] = t.mode;
                }
            }
            if s.send_config.is_some() && units & 1 != 0 {
                units |= 4;
            }
            let key = variants::Modes {
                fbzcp: s.fbz_color_path,
                fbz: s.fbz_mode,
                alpha: s.alpha_mode,
                fog: s.fog_mode,
                tmode,
                units,
                gl_sampling: self.texture_anisotropy.is_some(),
                dither: self.dither,
                card_blend: if card_blend { 1 + has_alpha as u32 } else { 0 },
            }
            .key();
            if variants.draw(gl, &key, fetch.is_some())
                && let Some(made) = self.variants.as_ref().and_then(|v| v.program(&key))
            {
                p = made;
            }
        }
        let p = p;
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.draw_fbo()));
            gl.viewport(0, 0, w, h);
            self.clip(gl, s.clip);
            gl.disable(glow::STENCIL_TEST);
            if has_depth && (depth_test || depth_write) {
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(if depth_test { DEPTH_FUNCS[func] } else { glow::ALWAYS });
                gl.depth_mask(depth_write);
            } else {
                gl.disable(glow::DEPTH_TEST);
            }
            gl.color_mask(rgb, rgb, rgb, has_alpha && fbz & (1 << 10) != 0);
            let am = s.alpha_mode;
            if card_blend {
                gl.disable(glow::BLEND);
            } else if am & (1 << 4) != 0 {
                let alpha = |f: u32| if f == 4 { glow::ONE } else { glow::ZERO };
                // Without alpha planes the card blends with a destination
                // alpha of 255, whatever the colour buffer's alpha holds.
                let (src, dst) = ((am >> 8) & 15, (am >> 12) & 15);
                let (src, dst) = if has_alpha {
                    (src, dst)
                } else {
                    (opaque_destination(src, true), opaque_destination(dst, false))
                };
                gl.enable(glow::BLEND);
                gl.blend_func_separate(
                    source_factor(src),
                    dest_factor(dst),
                    alpha((am >> 16) & 15),
                    alpha((am >> 20) & 15),
                );
            } else {
                gl.disable(glow::BLEND);
            }

            gl.use_program(Some(p.program));
            p.uniforms.u_size.set(gl, [self.width as f32, self.height as f32]);
            for (uniform, value) in [
                (&p.uniforms.u_fbzcp, s.fbz_color_path),
                (&p.uniforms.u_fbz, s.fbz_mode),
                (&p.uniforms.u_alpha, s.alpha_mode),
                (&p.uniforms.u_alpha_ref, s.alpha_mode >> 24),
                (&p.uniforms.u_fog, s.fog_mode),
                (&p.uniforms.u_color0, s.color0),
                (&p.uniforms.u_color1, s.color1),
                (&p.uniforms.u_chroma, s.chroma_key),
                (&p.uniforms.u_chroma_range, s.chroma_range),
                (&p.uniforms.u_zacolor, s.za_color),
                (&p.uniforms.u_fogcolor, s.fog_color),
                (&p.uniforms.u_stipple, s.stipple),
                (&p.uniforms.u_yorigin, s.yorigin),
                (&p.uniforms.u_config, s.send_config.unwrap_or(0)),
            ] {
                uniform.set(gl, value as i32);
            }
            p.uniforms.u_fogblend.set(gl, s.fogblend);
            p.uniforms.u_fogdelta.set(gl, s.fogdelta);
            p.uniforms.u_scale.set(gl, scale);
            p.uniforms.u_level_scale.set(gl, self.level_scale());
            p.uniforms.u_dither.set(gl, self.dither as i32);
            let mut units = 0;
            for (unit, t) in s.tmu.iter().enumerate() {
                let Some(t) = t else { continue };
                let Some(texture) = self.textures.get_mut(&t.texture) else { continue };
                units |= 1 << unit;
                gl.active_texture(glow::TEXTURE1 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture.texture));
                if let Some(anisotropy) = self.texture_anisotropy
                    && texture.anisotropy != Some(anisotropy)
                {
                    gl.tex_parameter_f32(glow::TEXTURE_2D, TEXTURE_MAX_ANISOTROPY, anisotropy);
                    texture.anisotropy = Some(anisotropy);
                }
                let wrap = |clamp: bool| if clamp { glow::CLAMP_TO_EDGE } else { glow::REPEAT };
                let (min, mag) = sampling_filters(t.mode, t.unfiltered, self.texture_anisotropy);
                let params = [wrap(t.mode & 0x40 != 0), wrap(t.mode & 0x80 != 0), min, mag];
                if texture.params != Some(params) {
                    let names = [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T, glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER];
                    for (name, value) in names.into_iter().zip(params) {
                        gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
                    }
                    texture.params = Some(params);
                }
                let first = t.first_level as f32;
                // lodmax where lodmin is above it, as the card clamps.
                let low = t.lodmin.min(t.lodmax);
                let lod = [low as f32 / 256.0 - first, t.lodmax as f32 / 256.0 - first];
                if texture.lod != Some(lod) {
                    gl.tex_parameter_f32(glow::TEXTURE_2D, glow::TEXTURE_MIN_LOD, lod[0]);
                    gl.tex_parameter_f32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LOD, lod[1]);
                    texture.lod = Some(lod);
                }
                let u = &p.uniforms;
                let (mode, size, lods, levels, detail) = [
                    (&u.u_tmode0, &u.u_tsize0, &u.u_tlod0, &u.u_tlevels0, &u.u_tdetail0),
                    (&u.u_tmode1, &u.u_tsize1, &u.u_tlod1, &u.u_tlevels1, &u.u_tdetail1),
                ][unit];
                mode.set(gl, t.mode as i32);
                size.set(gl, [t.width as f32, t.height as f32]);
                lods.set(gl, [t.lodmin, t.lodmax, t.lodbias]);
                levels.set(gl, [t.first_level, t.lodmask as i32, t.bilinear_mask]);
                detail.set(gl, [t.detailbias, t.detailmax, t.detailscale as i32]);
            }
            // With anisotropy OpenGL filters the texels, at the card's level
            // of detail; without, the shader reads the card's texels.
            p.uniforms.u_gl_sampling.set(gl, self.texture_anisotropy.is_some() as i32);
            if s.send_config.is_some() && units & 1 != 0 {
                units |= 4;
            }
            p.uniforms.u_units.set(gl, units);
            p.uniforms.u_constant_depth.set(gl, constant_depth as i32);
            let card_blend_mode = match (card_blend, has_alpha) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            };
            p.uniforms.u_card_blend.set(gl, card_blend_mode);
            let copy = match &self.blend_copy {
                Some((copy, _)) if card_blend && barrier.is_none() && fetch.is_none() => {
                    copy.as_ref()
                }
                _ => None,
            };
            let read = match barrier {
                Some(_) => Some(target.color),
                None => copy.map(|c| c.color),
            };
            // The copy of the samples is a multisample texture.
            let read_target =
                if per_sample { glow::TEXTURE_2D_MULTISAMPLE } else { glow::TEXTURE_2D };
            if let Some(read) = read {
                gl.active_texture(glow::TEXTURE3);
                gl.bind_texture(read_target, Some(read));
            }
            // At the card's size a point's triangle decides about one place,
            // the pixel's centre, which is on its edges. OpenGL leaves it to
            // the driver which side of an edge gets that place. Those tried
            // draw it on an upper edge, as the card does, and not on a
            // lower one, where it is with the Y origin at the bottom.
            let larger = self.scale > 1 || self.samples > 1;
            let points = if larger || fbz & (1 << 17) != 0 {
                fill_points(&draw.vertices, s)
            } else {
                Cow::Borrowed(&draw.vertices[..])
            };
            let vertices = if larger {
                fill_outer_pixels(&points, s)
            } else {
                points.as_ref().into()
            };
            // The runs of triangles to draw, and before each, what makes the
            // pixels drawn since the last barrier or copy readable for the
            // shader to blend with (`Unread`). A draw that doesn't read the
            // buffer is one run, which `unread` notes.
            let runs = if card_blend && fetch.is_none() {
                self.unread.blend(s.dest, &vertices)
            } else {
                self.unread.draw(s.dest, &vertices);
                vec![(0, vertices.len(), None)]
            };
            let under = |catch: Option<Catch>| {
                let Some(catch) = catch else { return };
                if let Some(barrier) = barrier {
                    barrier.apply();
                    return;
                }
                let Some(copy) = copy else { return };
                let rect = match catch {
                    Catch::All => [0, 0, w, h],
                    Catch::Bounds(bounds) => buffer_rect(bounds, self.scale, (w, h)),
                };
                copy_rect(gl, target.draw_fbo(), copy.fbo, rect);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.draw_fbo()));
                self.clip(gl, s.clip);
            };
            // Draw triangles that read the buffer: per sample, once for
            // each, each run writing that sample and reading it in the
            // copy; the samples are apart, so the runs need no copy
            // between them.
            let blended = |first: i32, count: i32| {
                if !per_sample {
                    gl.draw_arrays(glow::TRIANGLES, first, count);
                    return;
                }
                for sample in 0..copy_samples as i32 {
                    p.uniforms.u_sample.set(gl, sample);
                    gl.draw_arrays(glow::TRIANGLES, first, count);
                }
                p.uniforms.u_sample.set(gl, -1);
            };

            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                vertex_bytes(&vertices),
                glow::STREAM_DRAW,
            );
            if constant_depth && depth_write {
                // The card compares zaColor but stores the interpolated
                // depth. GL uses gl_FragDepth for both: record which samples
                // pass with stencil, then write their real depth separately.
                // Keep overlapping triangles in order, including with MSAA:
                // each gets its own reference, so the buffer is cleared only
                // every 255 triangles.
                gl.enable(glow::STENCIL_TEST);
                let triangles = runs.iter().flat_map(|&(first, count, catch)| {
                    (first..first + count)
                        .step_by(3)
                        .map(move |f| (f as i32, catch.filter(|_| f == first)))
                });
                for (n, (first, catch)) in triangles.enumerate() {
                    let reference = (n % 255) as i32 + 1;
                    gl.stencil_mask(0xFF);
                    if reference == 1 {
                        gl.clear_stencil(0);
                        gl.clear(glow::STENCIL_BUFFER_BIT);
                    }
                    gl.stencil_func(glow::ALWAYS, reference, 0xFF);
                    gl.stencil_op(glow::KEEP, glow::KEEP, glow::REPLACE);
                    gl.depth_func(DEPTH_FUNCS[func]);
                    gl.depth_mask(false);
                    gl.color_mask(rgb, rgb, rgb, false);
                    p.uniforms.u_constant_depth.set(gl, 1);
                    under(catch);
                    blended(first, 3);

                    gl.stencil_mask(0);
                    gl.stencil_func(glow::EQUAL, reference, 0xFF);
                    gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
                    gl.depth_func(glow::ALWAYS);
                    gl.depth_mask(true);
                    gl.color_mask(false, false, false, false);
                    p.uniforms.u_constant_depth.set(gl, 0);
                    gl.draw_arrays(glow::TRIANGLES, first, 3);
                }
                gl.disable(glow::STENCIL_TEST);
                gl.stencil_mask(0xFF);
            } else {
                // Triangles that overlap blend with each other's pixels, so
                // each run of them that don't is drawn on its own.
                for (first, count, catch) in runs {
                    under(catch);
                    blended(first as i32, count as i32);
                }
            }
            if barrier.is_some() || per_sample {
                // The buffer is no texture of the next draws, which don't
                // read it, and the multisample copy is no texture of the
                // program without samples, which reads unit 3 as 2D.
                gl.active_texture(glow::TEXTURE3);
                gl.bind_texture(read_target, None);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
        }
    }

    /// Draw only into `clip` (left, right, top, bottom in the card's
    /// pixels), or everywhere.
    fn clip(&self, gl: &glow::Context, clip: Option<[u32; 4]>) {
        let s = self.scale as i32;
        // SAFETY: see `VoodooGl`.
        unsafe {
            match clip {
                Some([l, r, t, b]) => {
                    let (l, r) = (l.min(self.width) as i32, r.min(self.width) as i32);
                    let (t, b) = (t.min(self.height) as i32, b.min(self.height) as i32);
                    gl.enable(glow::SCISSOR_TEST);
                    gl.scissor(l * s, t * s, (r - l).max(0) * s, (b - t).max(0) * s);
                }
                None => gl.disable(glow::SCISSOR_TEST),
            }
        }
    }

    fn fill(&mut self, gl: &glow::Context, fill: &Fill) {
        let [l, r, t, b] = fill.rect;
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.disable(glow::BLEND);
            // A clear of all of the buffer and all of its planes is free
            // on a GPU that draws in tiles, which loads the tiles for any
            // other: without a clip, with the alpha while it holds no
            // alpha planes (`alpha_used`), and the depth buffer's
            // stencil, which the draws that use it clear themselves.
            let all = l == 0 && t == 0 && r >= self.width && b >= self.height;
            self.clip(gl, (!all).then_some([l, r, t, b]));
            let depth = fill
                .aux
                .filter(|_| !fill.alpha_planes && self.depth.is_some());
            if all && depth.is_some() {
                // Depths took the place of all the alpha planes.
                self.alpha_used = false;
            }
            let alpha = !self.alpha_used;
            let own = self.targets.get(&fill.dest);
            let Some(target) = own.or_else(|| self.targets.values().next()) else {
                return;
            };
            let own = own.is_some();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.draw_fbo()));
            let pattern = fill
                .pattern
                .as_deref()
                .filter(|_| self.dither && fill.color.is_some());
            if let Some(aux) = depth {
                gl.depth_mask(true);
                gl.clear_depth(aux as f64 / 65535.0);
                gl.clear_stencil(0);
                gl.clear(glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
            }
            if let Some(pattern) = pattern {
                if all {
                    // The dithered colour covers it, but its tiles would be
                    // loaded.
                    gl.color_mask(true, true, true, alpha);
                    gl.clear_color(0.0, 0.0, 0.0, 1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
                // The colour as the card dithers it, through the clip.
                gl.color_mask(true, true, true, false);
                gl.disable(glow::DEPTH_TEST);
                let (w, h) = self.scaled();
                gl.viewport(0, 0, w, h);
                let p = &self.fill_program;
                let size = (self.width as f32, self.height as f32);
                gl.use_program(Some(p.program));
                p.uniforms.u_rect.set(gl, [0.0, 0.0, size.0, size.1]);
                p.uniforms.u_size.set(gl, [size.0, size.1]);
                p.uniforms.u_scale.set(gl, self.scale as f32);
                p.uniforms.u_pattern.set(gl, *pattern);
                gl.bind_vertex_array(Some(self.quad_vao));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            } else if let Some(color) = fill.color {
                gl.color_mask(true, true, true, alpha);
                let c = |shift: u32| ((color >> shift) & 0xFF) as f32 / 255.0;
                gl.clear_color(c(16), c(8), c(0), 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            // The alpha planes go into the alpha of the colour buffer the
            // fill is for (`AlphaPlanes`), and of no other.
            if let Some(aux) = fill.aux.filter(|_| fill.alpha_planes && own) {
                gl.color_mask(false, false, false, true);
                gl.clear_color(0.0, 0.0, 0.0, (aux & 0xFF) as f32 / 255.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
        }
    }

    /// The picture the card shows, with `screen`'s pixels over it where
    /// they differ from `base` (the settings window, messages) in the
    /// rows of `over` (`overlay::band`): a texture and its size, or None
    /// if the card shows nothing.
    pub fn composite(
        &mut self,
        gl: &glow::Context,
        screen: &Frame,
        base: &Frame,
        over: Range<usize>,
    ) -> Option<(glow::Texture, (u32, u32))> {
        if self.scanout.is_some() {
            return self.compose(gl, screen, base, over);
        }
        let (w, h) = self.scaled();
        let front = self.targets.get(&self.front?)?;
        front.resolve(gl, (w, h));
        let front = front.color;
        let size = (w as u32, h as u32);
        // SAFETY: see `VoodooGl`.
        unsafe {
            if self.composite.as_ref().is_none_or(|(_, s)| *s != size) {
                if let Some((old, _)) = self.composite.take() {
                    old.delete(gl);
                }
                self.composite = Some((target(gl, size_i32(size), 1, None).ok()?, size));
            }
            if self.lut_of != Some(self.clut) {
                let table = lut(&self.clut);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.lut));
                let pixels = glow::PixelUnpackData::Slice(Some(&table));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 256, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
                self.lut_of = Some(self.clut);
            }
            let (composite, _) = self.composite.as_ref()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(composite.fbo));
            gl.viewport(0, 0, w, h);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            let p = &self.clut_program;
            gl.use_program(Some(p.program));
            p.uniforms.u_rect.set(gl, [0.0, 0.0, self.width as f32, self.height as f32]);
            p.uniforms.u_size.set(gl, [self.width as f32, self.height as f32]);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.lut));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(front));
            gl.bind_vertex_array(Some(self.quad_vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            self.draw_over(
                gl,
                screen,
                base,
                over,
                self.staging_texture,
                (self.width, self.height),
            );
            restore(gl);
            Some((composite.color, size))
        }
    }

    /// The picture last composed (`composite`), read back from the GPU
    /// at the card's resolution: of each block of `scale` by `scale`
    /// pixels, their average. Rows from the top, RGBA.
    pub fn read_picture(&self, gl: &glow::Context) -> Option<Frame> {
        let (target, (w, h)) = self.composite.as_ref()?;
        let (w, h) = (*w, *h);
        let scale = self.scale.max(1);
        let mut rgba = vec![0u8; w as usize * h as usize * 4];
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.fbo));
            let (rw, rh) = size_i32((w, h));
            let rect = (0, 0, rw, rh);
            readback::read_rows(gl, rect, glow::RGBA, glow::UNSIGNED_BYTE, &mut rgba);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        }
        // The composed picture's first row is the picture's top. Each of
        // the card's pixels is the average of its block of scale by scale,
        // as the player sees it at that size.
        let (fw, fh) = (w / scale, h / scale);
        let mut frame = Frame::new(fw, fh);
        let area = scale * scale;
        let mut sums = vec![[0u32; 3]; fw as usize];
        for y in 0..fh {
            sums.fill([0; 3]);
            for row in y * scale..(y + 1) * scale {
                let from = (row * w) as usize * 4;
                for (x, sum) in sums.iter_mut().enumerate() {
                    let at = from + x * scale as usize * 4;
                    for px in rgba[at..at + scale as usize * 4].as_chunks::<4>().0 {
                        sum.iter_mut().zip(px).for_each(|(s, &c)| *s += c as u32);
                    }
                }
            }
            let to = (y * fw) as usize * 4;
            let out = &mut frame.rgba[to..to + fw as usize * 4];
            for (px, sum) in out.as_chunks_mut::<4>().0.iter_mut().zip(&sums) {
                let [r, g, b] = sum.map(|s| ((s + area / 2) / area) as u8);
                *px = [r, g, b, 0xFF];
            }
        }
        Some(frame)
    }

    /// Draw over the picture being composed, of `size` of the card's
    /// pixels, `screen`'s pixels where they differ from `base`, through
    /// `texture`, as big as the picture. Only the band of rows where
    /// they differ is uploaded and drawn (`overlay::band`).
    fn draw_over(
        &self,
        gl: &glow::Context,
        screen: &Frame,
        base: &Frame,
        candidates: Range<usize>,
        texture: glow::Texture,
        size: (u32, u32),
    ) {
        let mut over = self.over.borrow_mut();
        let Some((first, rows)) = overlay::band(screen, base, size, candidates, &mut over) else {
            return;
        };
        let (w, h) = (size.0 as f32, size.1 as f32);
        // SAFETY: see `VoodooGl`.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let pixels = glow::PixelUnpackData::Slice(Some(&over));
            let (nw, top, nh) = (size.0 as i32, first as i32, rows as i32);
            let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, top, nw, nh, format, kind, pixels);
            // The texture's other rows hold what was uploaded before:
            // the quad covers the band alone.
            let p = &self.pixels;
            gl.use_program(Some(p.program));
            let (top, bottom) = (first as f32, (first + rows) as f32);
            p.uniforms.u_rect.set(gl, [0.0, top, w, bottom]);
            p.uniforms.u_size.set(gl, [w, h]);
            p.uniforms.u_scale.set(gl, self.scale as f32);
            gl.bind_vertex_array(Some(self.quad_vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }

    /// A Banshee's or Voodoo3's picture (`Scanout`), composed as its
    /// video processor does: the desktop, the overlay and the cursor, each
    /// surface from the buffer the renderer draws or from the memory that
    /// came with the scanout, at `scale` times the picture's size (the
    /// desktop's, twice as wide when its pixels are wide). Then what
    /// `screen` has over `base`, as `composite`.
    fn compose(
        &mut self,
        gl: &glow::Context,
        screen: &Frame,
        base: &Frame,
        over: Range<usize>,
    ) -> Option<(glow::Texture, (u32, u32))> {
        let scaled = self.scaled();
        let s = self.scanout.as_deref()?;
        let banshee = self.banshee.as_mut().ok()?;
        let across = if s.wide { 2 } else { 1 };
        let (w, h) = (s.width.max(1) * across, s.height.max(1));
        let size = (w * self.scale, h * self.scale);
        // The picture the card shows is the one composed last, while the
        // buffer it shows holds the next frame's drawing.
        if s.held
            && let Some((composite, old)) = &self.composite
            && *old == size
        {
            return Some((composite.color, size));
        }
        let buffer = |surface: &Surface| surface.buffer.and_then(|b| self.targets.get(&b));
        let desktop = buffer(&s.desktop);
        let overlay = s.overlay.as_ref().and_then(|o| buffer(&o.surface));
        for target in [desktop, overlay].into_iter().flatten() {
            target.resolve(gl, scaled);
        }
        let (desktop, overlay) = (desktop.map(|t| t.color), overlay.map(|t| t.color));
        // SAFETY: see `VoodooGl`.
        unsafe {
            if self.composite.as_ref().is_none_or(|(_, old)| *old != size) {
                if let Some((old, _)) = self.composite.take() {
                    old.delete(gl);
                }
                self.composite = Some((target(gl, size_i32(size), 1, None).ok()?, size));
            }
            if banshee
                .screen
                .as_ref()
                .is_none_or(|(_, old)| *old != (w, h))
            {
                if let Some((old, _)) = banshee.screen.take() {
                    gl.delete_texture(old);
                }
                let t = texture(gl, glow::NEAREST).ok()?;
                let none = glow::PixelUnpackData::Slice(None);
                let (nw, nh) = size_i32((w, h));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    nw,
                    nh,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    none,
                );
                banshee.screen = Some((t, (w, h)));
            }
            // The CLUT, and the cursor's planes.
            let clut: Vec<u8> = s
                .clut
                .iter()
                .flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF])
                .collect();
            gl.bind_texture(glow::TEXTURE_2D, Some(banshee.clut));
            let pixels = glow::PixelUnpackData::Slice(Some(&clut));
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                512,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                pixels,
            );
            if let Some(cursor) = s.cursor.as_ref().filter(|c| c.pattern.len() == 1024) {
                gl.bind_texture(glow::TEXTURE_2D, Some(banshee.cursor));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                let pixels = glow::PixelUnpackData::Slice(Some(&cursor.pattern));
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    0,
                    16,
                    64,
                    glow::RED_INTEGER,
                    glow::UNSIGNED_BYTE,
                    pixels,
                );
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            }

            let (composite, _) = self.composite.as_ref()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(composite.fbo));
            gl.viewport(0, 0, size.0 as i32, size.1 as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            let p = &banshee.program;
            gl.use_program(Some(p.program));
            let u = &p.uniforms;
            u.u_rect.set(gl, [0.0, 0.0, w as f32, h as f32]);
            u.u_size.set(gl, [w as f32, h as f32]);
            u.u_scale.set(gl, self.scale as i32);
            u.u_across.set(gl, across as i32);
            let i = |v: u32| v as i32;
            let memory = &banshee.memory;
            u.u_mem_layout.set(gl, memory.layout.uniform(memory.size));
            let d = &s.desktop;
            let bypass = d.bypass as i32;
            u.u_desk.set(gl, [i(d.format), i(d.clut), bypass, desktop.is_some() as i32]);
            let start = i(d.start);
            u.u_desk_layout.set(gl, [i(d.stride), d.tiled as i32, s.half as i32, start]);
            match &s.overlay {
                Some(o) => {
                    let v = &o.surface;
                    let bypass = v.bypass as i32;
                    u.u_ovl.set(gl, [i(v.format), i(v.clut), bypass, overlay.is_some() as i32]);
                    let start = i(v.start);
                    u.u_ovl_layout.set(gl, [i(v.stride), v.tiled as i32, 0, start]);
                    u.u_ovl_rect.set(gl, o.rect.map(i));
                    u.u_ovl_step.set(gl, [i(o.dudx), i(o.dvdy), i(o.v_offset)]);
                }
                None => u.u_ovl.set(gl, [0, 0, 0, -1]),
            }
            match &s.cursor {
                Some(c) => {
                    u.u_cur.set(gl, [c.x, c.y, 1, c.x11 as i32]);
                    let rgb = |c: u32| {
                        [
                            (c >> 16 & 0xFF) as f32 / 255.0,
                            (c >> 8 & 0xFF) as f32 / 255.0,
                            (c & 0xFF) as f32 / 255.0,
                        ]
                    };
                    u.u_cur_c0.set(gl, rgb(c.colors[0]));
                    u.u_cur_c1.set(gl, rgb(c.colors[1]));
                }
                None => u.u_cur.set(gl, [0, 0, 0, 0]),
            }
            // Every sampler has a texture of its kind, used or not: the
            // memory on unit 0, 2D textures on the others.
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(memory.texture));
            let units = [
                desktop.unwrap_or(self.lut),
                overlay.unwrap_or(self.lut),
                banshee.cursor,
                banshee.clut,
            ];
            for (unit, texture) in (1..).zip(units) {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            gl.bind_vertex_array(Some(self.quad_vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let screen_texture = banshee.screen.as_ref()?.0;
            self.draw_over(gl, screen, base, over, screen_texture, (w, h));
            restore(gl);
            Some((composite.color, size))
        }
    }
}

fn size_i32((w, h): (u32, u32)) -> (i32, i32) {
    (w as i32, h as i32)
}

/// The card's source blend factors as OpenGL's.
fn source_factor(f: u32) -> u32 {
    match f {
        1 => glow::SRC_ALPHA,
        2 => glow::DST_COLOR,
        3 => glow::DST_ALPHA,
        4 => glow::ONE,
        5 => glow::ONE_MINUS_SRC_ALPHA,
        6 => glow::ONE_MINUS_DST_COLOR,
        7 => glow::ONE_MINUS_DST_ALPHA,
        15 => glow::SRC_ALPHA_SATURATE,
        _ => glow::ZERO,
    }
}

/// The rectangle of the buffer (`size` pixels at `scale` times the
/// card's) that `bounds` (`Unread`'s, in the card's pixels) cover: left,
/// bottom, right and top rows in OpenGL's terms, the right and top ones
/// outside.
fn buffer_rect([x0, y0, x1, y1]: [f32; 4], scale: u32, (w, h): (i32, i32)) -> [i32; 4] {
    let s = scale as f32;
    let at = |v: f32, max: i32| (v * s).clamp(0.0, max as f32) as i32;
    [
        at(x0.floor(), w),
        at(y0.floor(), h),
        at(x1.ceil(), w),
        at(y1.ceil(), h),
    ]
}

/// Copy `rect` (`buffer_rect`) of framebuffer `from` into `to`.
fn copy_rect(gl: &glow::Context, from: glow::Framebuffer, to: glow::Framebuffer, rect: [i32; 4]) {
    let [x0, y0, x1, y1] = rect;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    // SAFETY: see `VoodooGl`.
    unsafe {
        gl.disable(glow::SCISSOR_TEST);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(from));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to));
        let (bits, nearest) = (glow::COLOR_BUFFER_BIT, glow::NEAREST);
        gl.blit_framebuffer(x0, y0, x1, y1, x0, y0, x1, y1, bits, nearest);
    }
}

/// How a fragment shader of the context `gl` of `glsl` gets the pixel it
/// draws over: the `#extension` line, and what triangle.frag wants defined
/// for it. None where OpenGL ES has neither extension, and on desktop
/// OpenGL, where the texture barrier does the same.
fn fetch(gl: &glow::Context, glsl: Glsl) -> Option<(&'static str, &'static str)> {
    let extensions = gl.supported_extensions();
    let has = |name: &str| glsl == Glsl::Es300 && extensions.contains(name);
    if has("GL_EXT_shader_framebuffer_fetch") {
        let line = "#extension GL_EXT_shader_framebuffer_fetch : require\n";
        return Some((line, "#define FETCH_EXT\n"));
    }
    has("GL_ARM_shader_framebuffer_fetch").then_some((
        "#extension GL_ARM_shader_framebuffer_fetch : require\n",
        "#define FETCH_ARM\n",
    ))
}

/// `VoodooGl::blend_copy`: the copy, if OpenGL could make it, its size
/// and its samples a pixel.
type BlendCopy = Option<(Option<Target>, ((i32, i32), u32))>;

/// Whether `copy` (`VoodooGl::blend_copy`) has a copy of `size` with
/// `samples` a pixel for `card_blend`, made if it hadn't and OpenGL can
/// make it: None if it can't, else whether it was made now.
fn blend_copy_ready(
    copy: &mut BlendCopy,
    gl: &glow::Context,
    size: (i32, i32),
    samples: u32,
) -> Option<bool> {
    let key = (size, samples);
    let made = copy.as_ref().is_none_or(|&(_, k)| k != key);
    if made {
        if let Some((Some(old), _)) = copy.take() {
            old.delete(gl);
        }
        let new = if samples > 1 {
            sample_copy(gl, size, samples)
        } else {
            target(gl, size, 1, None)
        };
        if let Err(e) = &new {
            eprintln!("[VOODOO] no copy of the buffer to blend with: {e}");
            // A failed allocation leaves its error queued, where the next
            // check of the context's errors (xBRZ's allocation, for one)
            // would take it for its own.
            // SAFETY: see `VoodooGl`.
            unsafe { readback::drop_errors(gl) };
        }
        *copy = Some((new.ok(), key));
    }
    copy.as_ref().and_then(|(t, _)| t.as_ref()).map(|_| made)
}

/// A framebuffer of `size` whose colour is a multisample texture of
/// `samples` a pixel, exactly: a blit from a buffer's samples into it
/// copies them one by one, which OpenGL does only between the same
/// number. Its `samples` is None, as nothing is resolved into it.
fn sample_copy(gl: &glow::Context, (w, h): (i32, i32), samples: u32) -> Result<Target, String> {
    // SAFETY: see `VoodooGl`.
    unsafe {
        let color = gl.create_texture()?;
        let kind = glow::TEXTURE_2D_MULTISAMPLE;
        gl.bind_texture(kind, Some(color));
        gl.tex_image_2d_multisample(kind, samples as i32, glow::RGBA8 as i32, w, h, true);
        let given = gl.get_tex_level_parameter_i32(kind, 0, glow::TEXTURE_SAMPLES);
        gl.bind_texture(kind, None);
        let fbo = match gl.create_framebuffer() {
            Ok(fbo) => fbo,
            Err(e) => {
                gl.delete_texture(color);
                return Err(e);
            }
        };
        let copy = Target { fbo, color, samples: None };
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, kind, Some(color), 0);
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if status != glow::FRAMEBUFFER_COMPLETE || given != samples as i32 {
            copy.delete(gl);
            return Err(format!("no copy of {samples} samples ({status:04X}h, {given} given)"));
        }
        Ok(copy)
    }
}

/// The most triangles `Unread` keeps, which bounds the overlap tests a
/// triangle takes to as many: a blended triangle after that many takes
/// one more barrier or copy, overlapping or not.
const RUN_TRIANGLES: usize = 64;

/// A triangle's corners in the card's pixels.
type Corners = [[f32; 2]; 3];

/// A triangle and its bounds: left, top, right, bottom.
type Bounded = (Corners, [f32; 4]);

/// The triangles of `vertices`, each with its bounds.
fn bounded(vertices: &[Vertex]) -> impl Iterator<Item = Bounded> + '_ {
    vertices.as_chunks::<3>().0.iter().map(|t| {
        let tri = [t[0].pos, t[1].pos, t[2].pos];
        let xs = tri.map(|v| v[0]);
        let ys = tri.map(|v| v[1]);
        let min = |v: [f32; 3]| v[0].min(v[1]).min(v[2]);
        let max = |v: [f32; 3]| v[0].max(v[1]).max(v[2]);
        (tri, [min(xs), min(ys), max(xs), max(ys)])
    })
}

/// Whether triangles `a` and `b` draw a pixel in common. Triangles that
/// only share an edge don't, as the edge's pixels go to one of them.
fn overlap((a, ab): &Bounded, (b, bb): &Bounded) -> bool {
    // Whether the edges of `a` keep `b` out: for one edge, the vertices of
    // `b` are on the far side of it from `a`'s third vertex, or on it. The
    // card's coordinates have 4 bits of fraction, so in f64 the products
    // are exact, where f32 can round a vertex just inside an edge onto it.
    let apart = |a: &Corners, b: &Corners| {
        (0..3).any(|i| {
            let (p, q, r) = (a[i], a[(i + 1) % 3], a[(i + 2) % 3]);
            let d = |a: f32, b: f32| f64::from(a) - f64::from(b);
            let side = |v: [f32; 2]| d(q[0], p[0]) * d(v[1], p[1]) - d(q[1], p[1]) * d(v[0], p[0]);
            let inner = side(r);
            inner == 0.0 || b.iter().all(|&v| side(v) * inner.signum() <= 0.0)
        })
    };
    ab[0] < bb[2]
        && bb[0] < ab[2]
        && ab[1] < bb[3]
        && bb[1] < ab[3]
        && !apart(a, b)
        && !apart(b, a)
}

/// What a blended draw that reads the buffer it draws into (`card_blend`)
/// does before a run of its triangles: make the pixels drawn since the
/// last barrier or copy readable to the shader.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Catch {
    /// The whole buffer: a barrier, or a copy of all of it.
    All,
    /// A barrier, or a copy of these bounds (`buffer_rect`), which hold
    /// every pixel drawn since the last copy.
    Bounds([f32; 4]),
}

/// The pixels of a colour buffer drawn since the shader's reads of it
/// last saw them, through a texture barrier or a copy (`card_blend`).
/// A blended triangle may read any other pixel without a new barrier or
/// copy: OpenGL leaves a read of a pixel drawn since the last barrier
/// undefined, and the copy doesn't have those pixels. Draws of all kinds
/// go between barriers that way, so a game that blends every triangle,
/// as Test Drive 4 does, takes a barrier or a copy only where one goes
/// over another, rather than one for each draw.
#[derive(Default)]
struct Unread {
    /// The buffer the reads saw, None for none: at the start of each
    /// recording, and after anything other than a triangle drew.
    seen: Option<u32>,
    /// The triangles drawn into it since, `RUN_TRIANGLES` at most.
    drawn: Vec<Bounded>,
    /// Whether more was drawn into it since than `drawn` holds.
    more: bool,
}

impl Unread {
    /// Forget what the reads saw, after pixels were drawn that `drawn`
    /// can't follow (fills, frame buffer writes, copies), or the copy
    /// changed: the next blended triangle catches up with all of it.
    fn forget(&mut self) {
        self.seen = None;
    }

    /// Triangles `vertices` drawn into buffer `dest` without reading it.
    fn draw(&mut self, dest: u32, vertices: &[Vertex]) {
        if self.seen != Some(dest) || self.more {
            return;
        }
        for t in bounded(vertices) {
            if self.drawn.len() == RUN_TRIANGLES {
                self.more = true;
                return;
            }
            self.drawn.push(t);
        }
    }

    /// Blended triangles `vertices` drawn into buffer `dest`, which read
    /// it, in runs that read only pixels the reads saw, as (first vertex,
    /// vertices, and what goes before it, if anything): a run starts
    /// where a triangle goes over one drawn since the last barrier or
    /// copy (by this draw or an earlier one), or where `drawn` is full.
    fn blend(&mut self, dest: u32, vertices: &[Vertex]) -> Vec<(usize, usize, Option<Catch>)> {
        let mut runs: Vec<(usize, usize, Option<Catch>)> = Vec::new();
        for (i, t) in bounded(vertices).enumerate() {
            let catch = if self.seen != Some(dest) || self.more {
                Some(Catch::All)
            } else if self.drawn.len() == RUN_TRIANGLES
                || self.drawn.iter().any(|d| overlap(d, &t))
            {
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for (_, d) in &self.drawn {
                    b = [b[0].min(d[0]), b[1].min(d[1]), b[2].max(d[2]), b[3].max(d[3])];
                }
                Some(Catch::Bounds(b))
            } else {
                None
            };
            if catch.is_some() {
                self.seen = Some(dest);
                self.drawn.clear();
                self.more = false;
                runs.push((i * 3, 0, catch));
            } else if runs.is_empty() {
                runs.push((i * 3, 0, None));
            }
            if let Some(run) = runs.last_mut() {
                run.1 += 3;
            }
            self.drawn.push(t);
        }
        runs
    }
}

/// Blend factor `f` (`source_factor` if `source`, else `dest_factor`)
/// with a destination alpha of 255, as the card blends without alpha
/// planes (`Row::finish`): ADST_ALPHA is AONE, AOMDST_ALPHA AZERO, and so
/// is the source's ASATURATE, which leaves at most 2/256 of the colour.
/// The destination's factor 15 is the colour before fog, which reads no
/// alpha.
fn opaque_destination(f: u32, source: bool) -> u32 {
    match f {
        3 => 4,
        7 => 0,
        15 if source => 0,
        f => f,
    }
}

/// The card's destination blend factors as OpenGL's. 15, the colour
/// before fog, OpenGL hasn't: the colour after it stands in.
fn dest_factor(f: u32) -> u32 {
    match f {
        1 => glow::SRC_ALPHA,
        2 | 15 => glow::SRC_COLOR,
        3 => glow::DST_ALPHA,
        4 => glow::ONE,
        5 => glow::ONE_MINUS_SRC_ALPHA,
        6 => glow::ONE_MINUS_SRC_COLOR,
        7 => glow::ONE_MINUS_DST_ALPHA,
        _ => glow::ZERO,
    }
}

/// A staged pixel: a 5-6-5 colour as RGB, or a depth as its low and high
/// bytes.
fn rgba(key: Option<u32>, value: u16) -> [u8; 4] {
    match key {
        Some(_) => {
            let (r, g, b) = ((value >> 11) as u8, (value >> 5 & 0x3F) as u8, (value & 0x1F) as u8);
            [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2, 0xFF]
        }
        None => [value as u8, (value >> 8) as u8, 0, 0xFF],
    }
}

/// The gamma table as 256 RGBA entries a component takes its value from.
fn lut(clut: &[u32; 33]) -> Vec<u8> {
    super::gamma_table(clut).iter().flat_map(|&[r, g, b]| [r, g, b, 0xFF]).collect()
}

/// The colour scratch's framebuffer, which gets, in its `size` from the
/// corner, the band of `fbo` (a buffer `width` wide, at `scale` times the
/// card's size) from row `y` up, one sample of each block of `scale` by
/// `scale`: the one at its middle, as a blit without filtering takes it.
///
/// # Safety
/// See `VoodooGl`.
unsafe fn pick(
    gl: &glow::Context,
    scratch: &mut Scratch,
    fbo: glow::Framebuffer,
    (width, y): (i32, i32),
    scale: i32,
    (w, h): (i32, i32),
) -> Option<glow::Framebuffer> {
    // SAFETY: the caller's.
    unsafe {
        let picked = scratch.bind(gl, (w, h))?;
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
        gl.blit_framebuffer(
            0,
            y,
            width,
            y + h * scale,
            0,
            0,
            w,
            h,
            glow::COLOR_BUFFER_BIT,
            glow::NEAREST,
        );
        Some(picked)
    }
}

/// The triangles `vertices` of a draw with `state`, with a square of the
/// whole pixel in place of each of Glide's points.
///
/// 3dfx's released Glide for the Voodoo Graphics, Voodoo2 and Voodoo3 draws
/// a point (grDrawPoint) as the same small triangle: a corner on the
/// pixel's centre, one half a pixel to the right and one half a pixel below
/// that ("the pixel center that is drawn is exactly at vertex A", gdraw.c).
/// So does the built-in Glide (`glide::api::draw_point`), which also draws
/// the points of the built-in Windows' Direct3D and OpenGL. The card draws
/// the whole pixel, as its centre is in the triangle. At more than the
/// card's size, or with samples, OpenGL draws only the places in the pixel
/// that the triangle covers: with the Y origin at the top one of the four
/// at 2x, three of the nine at 3x and none of the usual four samples at 1x.
///
/// The square has the values at the centre, which are the ones the card
/// draws the pixel with. The other two corners' mean nothing: the Voodoo
/// Graphics' Glide and the built-in one leave the gradients as they were,
/// and the Voodoo2's and Voodoo3's sends those corners without any values.
fn fill_points<'a>(vertices: &'a [Vertex], state: &DrawState) -> Cow<'a, [Vertex]> {
    // Rows count up from the bottom with the Y origin there (fbzMode bit
    // 17), and the triangle's lower corner is above the centre.
    let below = if state.fbz_mode & (1 << 17) != 0 {
        -0.5
    } else {
        0.5
    };
    let triangles = vertices.as_chunks::<3>().0;
    let Some(first) = triangles.iter().position(|t| point(t, below).is_some()) else {
        return Cow::Borrowed(vertices);
    };
    let mut out = Vec::with_capacity(vertices.len() * 2);
    out.extend_from_slice(triangles[..first].as_flattened());
    for t in &triangles[first..] {
        let Some(centre) = point(t, below) else {
            out.extend_from_slice(t);
            continue;
        };
        let [x, y] = centre.pos;
        let corner = |dx: f32, dy: f32| Vertex {
            pos: [x + dx, y + dy],
            ..*centre
        };
        let [a, b, c, d] = [
            corner(-0.5, -0.5),
            corner(0.5, -0.5),
            corner(-0.5, 0.5),
            corner(0.5, 0.5),
        ];
        out.extend([a, b, c, c, b, d]);
    }
    Cow::Owned(out)
}

/// The corner on the pixel's centre if the triangle is one of Glide's
/// points (`fill_points`), whose lower corner is `below` the centre. The
/// places alone tell: the corners' values can't be compared, since the
/// Voodoo2's and Voodoo3's Glide sends them for the centre only.
fn point(t: &[Vertex; 3], below: f32) -> Option<&Vertex> {
    // Most triangles are larger, which one look settles.
    if (t[0].pos[0] - t[1].pos[0]).abs() > 0.5 {
        return None;
    }
    // Glide's versions send the corners in different orders.
    [[0, 1, 2], [1, 2, 0], [2, 0, 1]]
        .into_iter()
        .find_map(|corners| {
            let [centre, b, c] = corners.map(|i| &t[i]);
            let from = |v: &Vertex| [v.pos[0] - centre.pos[0], v.pos[1] - centre.pos[1]];
            let (b, c) = (from(b), from(c));
            let (right, corner) = ([0.5, 0.0], [0.5, below]);
            let shape = (b == right && c == corner) || (b == corner && c == right);
            (shape && centre.pos.map(|v| v.rem_euclid(1.0)) == [0.5; 2]).then_some(centre)
        })
}

/// The triangles `vertices` of a draw with `state`, with what a renderer
/// that draws a pixel at several points needs for the outermost pixels the
/// clip rectangle lets through.
///
/// Direct3D has its pixels' centres at whole coordinates, the card half a
/// pixel further on, so a Direct3D shape from 0 on starts at the centre of
/// the card's first pixel. The card cuts coordinates off to sixteenths of a
/// pixel, so where the game's 0 came out a little less, the shape starts a
/// sixteenth before the centre. A Glide game can end its shapes a little
/// before the screen does, as Team Apache does at 799.75 of 800. The card
/// draws such a pixel whole, as its centre is in the shape. At more than the
/// card's size, or with samples, the points outside the shape aren't in it,
/// and showed what was there before as a line along the picture's edge.
///
/// So each triangle with an edge between such a pixel's centre and the clip
/// rectangle's edge is followed by a strip from there to the rectangle's
/// edge, with the values at the centres, which are the ones the card draws
/// the pixels with. Only the triangle on the inner side of the edge gets
/// one. Strips meet where their triangles do, so shapes that meet have no
/// gap. A triangle that comes from outside the clip rectangle and ends there
/// with an edge is left out: the card draws none of it, and the strip of the
/// shape it meets would blend with it. The other triangles stay as they are.
fn fill_outer_pixels<'a>(vertices: &'a [Vertex], state: &DrawState) -> Cow<'a, [Vertex]> {
    let sides = Side::all(state);
    // Few draws have a vertex there. A look at each vertex, without a
    // branch, settles the others.
    if !vertices.iter().fold(false, |any, v| {
        sides.iter().fold(any, |any, side| any | side.near(v))
    }) {
        return Cow::Borrowed(vertices);
    }
    // A triangle's edges at a side, each by its ends and the corner across.
    let edges_at = |t: &'a [Vertex; 3], side: &Side| {
        let edges = [[0, 1, 2], [1, 2, 0], [2, 0, 1]].map(|corners| corners.map(|i| &t[i]));
        let (side, mut edges) = (*side, edges.into_iter());
        std::iter::from_fn(move || edges.find(|[a, b, _]| side.near(a) && side.near(b)))
    };
    let triangles = vertices.as_chunks::<3>().0;
    if !triangles
        .iter()
        .any(|t| sides.iter().any(|side| edges_at(t, side).next().is_some()))
    {
        return Cow::Borrowed(vertices);
    }
    let to = |v: Vertex, pos: [f32; 2]| Vertex { pos, ..v };
    let mut out = Vec::with_capacity(vertices.len() + 18);
    for t in triangles {
        // The card draws none of a triangle that doesn't come further in. One
        // with only a corner there stays: it is part of a mesh that goes on
        // past the clip rectangle, which has no strip to fill the hole it
        // would leave.
        if sides
            .iter()
            .any(|side| t.iter().all(|v| side.before(v)) && edges_at(t, side).next().is_some())
        {
            continue;
        }
        out.extend_from_slice(t);
        // Without an area it has no values between its corners.
        if area(t) == 0.0 {
            continue;
        }
        let edges = sides.each_ref().map(|side| {
            let mut edges = edges_at(t, side);
            let inner = edges.find(|[a, b, across]| side.faces([a, b], across));
            inner.map(|[a, b, _]| [a, b])
        });
        for (side, ends) in sides.iter().zip(&edges) {
            let Some(ends) = ends else { continue };
            let [(a, outer_a), (b, outer_b)] = ends.map(|v| {
                let mut pos = v.pos;
                pos[side.axis] = side.centre;
                let values = values_at(t, v, pos);
                pos[side.axis] = side.border;
                (to(values, v.pos), to(values, pos))
            });
            out.extend([a, b, outer_a, outer_a, b, outer_b]);
        }
        // The corner pixels, outside both of their centre lines: past the
        // ends of a column's edge.
        for (column, ends) in sides[..2].iter().zip(&edges) {
            let Some([a, b]) = ends else { continue };
            for row in &sides[2..] {
                let v = if row.inside(a) < row.inside(b) { a } else { b };
                if row.near(v) {
                    let values = values_at(t, v, [column.centre, row.centre]);
                    let ([left, top], [x, y]) = ([column.border, row.border], v.pos);
                    let corners = [[left, top], [x, top], [left, y], [x, y]];
                    let [a, b, c, d] = corners.map(|pos| to(values, pos));
                    out.extend([a, b, c, c, b, d]);
                }
            }
        }
    }
    Cow::Owned(out)
}

/// One side of the clip rectangle, for `fill_outer_pixels`.
#[derive(Clone, Copy)]
struct Side {
    /// 0 for the left and right sides, 1 for the top and bottom ones.
    axis: usize,
    /// 1 where coordinates grow into the rectangle, -1 where they grow out
    /// of it.
    inward: f32,
    /// The side's coordinate.
    border: f32,
    /// The centre of the pixels along the side.
    centre: f32,
    /// The furthest inside that a shape can end for the card to draw those
    /// pixels.
    reach: f32,
}

impl Side {
    /// The left, right, top and bottom sides of `state`'s clip rectangle.
    /// Without one, no vertex is near the right and the bottom.
    ///
    /// The card draws a pixel whose centre is on a shape's left or upper
    /// edge and leaves out one on its right or lower edge. With the Y origin
    /// at the bottom (fbzMode bit 17), it is the upper edge that leaves the
    /// pixel out and the lower one that draws it.
    fn all(state: &DrawState) -> [Side; 4] {
        let [left, right, top, bottom] = match state.clip {
            Some(clip) => clip.map(|c| c as f32),
            None => [0.0, f32::INFINITY, 0.0, f32::INFINITY],
        };
        let flipped = state.fbz_mode & (1 << 17) != 0;
        let side = |axis, inward: f32, border: f32, on_edge| Side {
            axis,
            inward,
            border,
            centre: border + inward * 0.5,
            reach: if on_edge { 0.5 } else { 0.4375 },
        };
        [
            side(0, 1.0, left, true),
            side(0, -1.0, right, false),
            side(1, 1.0, top, !flipped),
            side(1, -1.0, bottom, flipped),
        ]
    }

    /// How far inside the rectangle `v` is.
    fn inside(&self, v: &Vertex) -> f32 {
        (v.pos[self.axis] - self.border) * self.inward
    }

    /// No further in than a shape that ends there may be for the card to
    /// draw the side's pixels, or outside.
    fn before(&self, v: &Vertex) -> bool {
        self.inside(v) <= self.reach
    }

    /// Whether the triangle on the edge `a` to `b` with its other corner
    /// `across` lies on the edge's inner side.
    fn faces(&self, [a, b]: [&Vertex; 2], across: &Vertex) -> bool {
        // Along the side, how far the edge goes, and where it is level with
        // the corner across.
        let along = 1 - self.axis;
        let [from, to, at] = [a, b, across].map(|v| f64::from(v.pos[along]));
        let [a, b, across] = [a, b, across].map(|v| f64::from(self.inside(v)));
        from != to && across > a + (b - a) * (at - from) / (to - from)
    }

    /// `before`, and inside.
    fn near(&self, v: &Vertex) -> bool {
        let inside = self.inside(v);
        (inside > 0.0) & (inside <= self.reach)
    }
}

/// From `o` to `p`.
fn from(o: [f32; 2], p: [f32; 2]) -> [f64; 2] {
    [p[0] - o[0], p[1] - o[1]].map(f64::from)
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// Twice a triangle's area, with the sign of its winding.
fn area([a, b, c]: &[Vertex; 3]) -> f64 {
    cross(from(a.pos, b.pos), from(a.pos, c.pos))
}

/// Vertex `v` of the triangle `t`, moved to `pos` with the values the
/// triangle has there, inside it or not: they are linear across the screen.
/// For a thin triangle, less than a pixel away can be far out of its own
/// values, and then it gets some between them.
fn values_at(t: &[Vertex; 3], v: &Vertex, pos: [f32; 2]) -> Vertex {
    let [a, b, c] = t;
    let (ab, ac, moved) = (from(a.pos, b.pos), from(a.pos, c.pos), from(v.pos, pos));
    let area = cross(ab, ac);
    // On the spot, the vertex's own values to the bit. A triangle without
    // area has no others.
    if moved == [0.0; 2] || area == 0.0 {
        return Vertex { pos, ..*v };
    }
    let (to_b, to_c) = (cross(moved, ac) / area, cross(ab, moved) / area);
    // How much of each corner the place has, 1 together.
    let own = t.each_ref().map(|corner| f64::from(corner.pos == v.pos));
    let parts = [own[0] - to_b - to_c, own[1] + to_b, own[2] + to_c];
    let far = parts.iter().any(|part| !(-1.0..=2.0).contains(part));
    let within = parts.map(|part| part.clamp(0.0, 1.0));
    let all: f64 = within.iter().sum();
    let at = |value: &dyn Fn(&Vertex) -> f32| {
        if far {
            let values = t
                .iter()
                .zip(within)
                .map(|(corner, part)| f64::from(value(corner)) * part);
            return (values.sum::<f64>() / all) as f32;
        }
        let [v, a, b, c] = [v, a, b, c].map(|p| f64::from(value(p)));
        (v + (b - a) * to_b + (c - a) * to_c) as f32
    };
    Vertex {
        pos,
        color: std::array::from_fn(|i| at(&|p| p.color[i])),
        zw: std::array::from_fn(|i| at(&|p| p.zw[i])),
        tex: std::array::from_fn(|unit| std::array::from_fn(|i| at(&|p| p.tex[unit][i]))),
        ..*v
    }
}

fn vertex_bytes(vertices: &[Vertex]) -> &[u8] {
    // SAFETY: a Vertex is repr(C) and all f32, so it has no padding, and
    // any bytes may be read as u8.
    unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast::<u8>(), std::mem::size_of_val(vertices)) }
}

/// Put back what the rest of the display expects of OpenGL's state.
fn restore(gl: &glow::Context) {
    // SAFETY: see `VoodooGl`.
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::STENCIL_TEST);
        gl.disable(glow::SCISSOR_TEST);
        gl.color_mask(true, true, true, true);
        gl.depth_mask(true);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_vertex_array(None);
        gl.use_program(None);
    }
}

/// A texture with `filter`, clamped at its edges, bound.
fn texture(gl: &glow::Context, filter: u32) -> Result<glow::Texture, String> {
    texture_of(gl, glow::TEXTURE_2D, filter)
}

/// A 2D array texture, unfiltered and clamped at its edges, bound.
fn texture_array(gl: &glow::Context) -> Result<glow::Texture, String> {
    texture_of(gl, glow::TEXTURE_2D_ARRAY, glow::NEAREST)
}

/// A texture of `target` with `filter`, clamped at its edges, bound.
fn texture_of(gl: &glow::Context, target: u32, filter: u32) -> Result<glow::Texture, String> {
    // SAFETY: see `VoodooGl`.
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(target, Some(texture));
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, filter),
            (glow::TEXTURE_MAG_FILTER, filter),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(target, name, value as i32);
        }
        Ok(texture)
    }
}

/// A colour buffer of `size` with `samples` a pixel and `depth` attached,
/// the framebuffer to draw into bound.
fn target(gl: &glow::Context, (w, h): (i32, i32), samples: u32, depth: Option<Depth>) -> Result<Target, String> {
    // SAFETY: see `VoodooGl`.
    unsafe {
        let color = texture(gl, glow::NEAREST)?;
        let none = glow::PixelUnpackData::Slice(None);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, none);
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(color), 0);
        let mut target = Target { fbo, color, samples: None };
        if samples > 1 {
            let buffer = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples as i32, glow::RGBA8, w, h);
            let given =
                gl.get_renderbuffer_parameter_i32(glow::RENDERBUFFER, glow::RENDERBUFFER_SAMPLES);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            let fbo = gl.create_framebuffer()?;
            target.samples = Some((fbo, buffer, given.max(1) as u32));
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(buffer));
        }
        match depth {
            Some(Depth::Texture(depth)) => {
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::TEXTURE_2D, Some(depth), 0)
            }
            Some(Depth::Samples(depth)) => {
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::RENDERBUFFER, Some(depth))
            }
            None => {}
        }
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            target.delete(gl);
            return Err(format!("the framebuffer is incomplete ({:04X}h)", status));
        }
        gl.viewport(0, 0, w, h);
        Ok(target)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Catch, RUN_TRIANGLES, Unread, Vertex, buffer_rect, sampling_filters};

    /// Every 3dfx shader compiles in every dialect a context may take (the
    /// per-sample program in GLSL 1.50 only, the one `VoodooGl` makes it
    /// in), where glslang's validator is installed. OpenGL ES is what
    /// RetroArch has on Android, and CI runs no OpenGL test on it: run by
    /// hand with `VOODOO_TEST_GLES=1`, the tests that take
    /// `test_context_either` draw on it. CI sets `RUST_DOS_REQUIRE_GLSLANG`,
    /// so that there a missing validator fails the test instead of skipping
    /// it.
    #[test]
    fn sources_compile() {
        use super::*;
        use std::io::Write;
        use std::process::{Command, Stdio};

        if Command::new("glslangValidator").arg("--version").output().is_err() {
            assert!(
                std::env::var_os("RUST_DOS_REQUIRE_GLSLANG").is_none(),
                "RUST_DOS_REQUIRE_GLSLANG is set, but glslangValidator isn't installed"
            );
            eprintln!("glslangValidator isn't installed, not compiling the 3dfx shaders");
            return;
        }
        // As `VoodooGl::with_limits` makes the per-sample program.
        let per_sample = format!(
            "#extension GL_ARB_sample_shading : require\n#define PER_SAMPLE\n{TRIANGLE_FRAG}"
        );
        let quads = [
            ("fill", FILL_FRAG),
            ("pixels", PIXELS_FRAG),
            ("depth", DEPTH_FRAG),
            ("clut", CLUT_FRAG),
            ("copy", COPY_FRAG),
            ("banshee", BANSHEE_FRAG),
            ("blit", BLIT_FRAG),
            ("load", LOAD_FRAG),
            ("bytes", reads::BYTES_FRAG),
            ("depths", reads::DEPTHS_FRAG),
        ];
        for glsl in [Glsl::Gl130, Glsl::Gl150, Glsl::Es300] {
            let mut programs = vec![("triangle", TRIANGLE_VERT, TRIANGLE_FRAG)];
            programs.extend(quads.map(|(name, fragment)| (name, QUAD_VERT, fragment)));
            if glsl == Glsl::Gl150 {
                programs.push(("per-sample triangle", TRIANGLE_VERT, per_sample.as_str()));
            }
            for (name, vertex, fragment) in programs {
                for (stage, source) in [("vert", vertex), ("frag", fragment)] {
                    let mut child = Command::new("glslangValidator")
                        .args(["--stdin", "-S", stage])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn()
                        .unwrap();
                    // As `compile` puts them together.
                    let source = format!("{}{}", crate::render::program::preamble(glsl), source);
                    child.stdin.take().unwrap().write_all(source.as_bytes()).unwrap();
                    let output = child.wait_with_output().unwrap();
                    assert!(
                        output.status.success(),
                        "{name} {glsl:?} {stage}: {}",
                        String::from_utf8_lossy(&output.stdout)
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn texture_updates_replace_pixels_and_resize_mip_storage() {
        use super::*;
        use crate::voodoo::mirror::Level;
        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        let attrs = video.gl_attr();
        attrs.set_context_profile(sdl3::video::GLProfile::Core);
        attrs.set_context_version(3, 3);
        let window = video
            .window("Texture regression", 8, 8)
            .opengl()
            .hidden()
            .build()
            .unwrap();
        let _context = window.gl_create_context().unwrap();
        // SAFETY: this thread owns the current SDL OpenGL context.
        let gl = unsafe { glow::Context::from_loader_function(|name| proc_address(&video, name)) };
        let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, 1, 1, 1).unwrap();
        for (width, height, count, color) in [
            (4, 4, 2, 0xFF11_2233u32),
            (4, 4, 2, 0x8044_5566),
            (2, 2, 1, 0x4077_8899),
            (4, 4, 2, 0xFFAA_BBCC),
        ] {
            let levels: Vec<_> = (0..count)
                .map(|i| Level {
                    width: width >> i,
                    height: height >> i,
                    argb: vec![color; ((width >> i) * (height >> i)) as usize],
                })
                .collect();
            renderer.upload(
                &gl,
                &Texture {
                    id: 7,
                    levels: levels.clone(),
                },
            );
            let entry = &renderer.textures[&7];
            // SAFETY: the context and texture belong to this thread.
            unsafe {
                gl.bind_texture(glow::TEXTURE_2D, Some(entry.texture));
                assert_eq!(
                    gl.get_tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL),
                    count - 1
                );
                for (i, level) in levels.iter().enumerate() {
                    let mut pixels = vec![0; (level.width * level.height * 4) as usize];
                    gl.get_tex_image(
                        glow::TEXTURE_2D,
                        i as i32,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelPackData::Slice(Some(&mut pixels)),
                    );
                    let expected = [
                        (color >> 16) as u8,
                        (color >> 8) as u8,
                        color as u8,
                        (color >> 24) as u8,
                    ];
                    assert!(
                        pixels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .all(|pixel| *pixel == expected)
                    );
                }
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
        }
        renderer.destroy(&gl);
    }

    /// `read_buffer` gives back the 5-6-5 values and the depth that a
    /// resync put in the buffers, at the card's size, scaled and
    /// multisampled, read in bands of two heights and then whole, so the
    /// colour scratch is made, grown twice and reused.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn read_buffer_gives_back_the_buffers() {
        use super::*;
        use crate::voodoo::mirror::Layout;
        let t = test_context_either("Read buffer");
        let gl = t.gl;
        // An odd width, whose last value a pass of `Reads` has alone, and
        // every value of the buffers.
        let (w, h) = (257u32, 256u32);
        let colour: Vec<u16> = (0..w * h).map(|i| (i * 40503) as u16).collect();
        let depth: Vec<u16> = (0..w * h).map(|i| i as u16).collect();
        for (scale, samples) in [(1, 1), (2, 1), (3, 1), (1, 4), (2, 4)] {
            let mut renderer = VoodooGl::new(&gl, t.glsl, scale, samples, 1).unwrap();
            assert_eq!(renderer.read_problem(), None);
            renderer.run(
                &gl,
                Recording {
                    commands: vec![Command::Resync(Box::new(Snapshot {
                        layout: Layout {
                            width: w,
                            height: h,
                            color: vec![0],
                            aux: Some(0x10_0000),
                        },
                        color: vec![colour.clone()],
                        aux: Some(depth.clone()),
                    }))],
                    front: Some(0),
                    output: true,
                    width: w,
                    height: h,
                    clut: [0; 33],
                    scanout: None,
                },
            );
            let case = format!("scale {scale}, {samples} samples");
            // 3 rows, then 7 and 12 grow the colour scratch, and 3 again
            // reuses it.
            for (top, bottom) in [(2, 5), (5, 12), (0, h), (h - 1, h), (2, 5)] {
                let rows = (top * w) as usize..(bottom * w) as usize;
                let mut out = vec![0u16; rows.len()];
                assert!(renderer.read_buffer(&gl, Some(0), (top, bottom), &mut out), "{case}");
                let at = format!("{case}, rows {top}..{bottom}");
                assert!(out == colour[rows.clone()], "colour, {at}");
                assert!(renderer.read_buffer(&gl, None, (top, bottom), &mut out), "{case}");
                assert!(out == depth[rows], "depth, {at}");
            }
            renderer.destroy(&gl);
        }
    }

    /// A fill of the colours leaves the alpha planes that the buffer
    /// holds, also once a write to the auxiliary buffer has changed some
    /// of them. Without any, and once depths took their place, it writes
    /// all of the pixel, for GPUs that draw in tiles.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn a_fill_of_the_colours_leaves_the_alpha_planes() {
        use super::*;
        use crate::voodoo::mirror::{Fill, Layout};
        let t = test_context_either("Alpha planes");
        let gl = &t.gl;
        let mut renderer = VoodooGl::new(gl, t.glsl, 1, 1, 1).unwrap();
        let (w, h) = (16u32, 8u32);
        let layout = Layout {
            width: w,
            height: h,
            color: vec![0],
            aux: Some(0x1_0000),
        };
        let fill = |color: Option<u32>, aux: Option<u16>, alpha_planes: bool| {
            Command::Fill(Fill {
                dest: 0,
                rect: [0, w, 0, h],
                color,
                aux,
                alpha_planes,
                pattern: None,
            })
        };
        let alphas = |renderer: &VoodooGl| {
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(renderer.targets[&0].fbo));
                let pixels = glow::PixelPackData::Slice(Some(&mut rgba));
                let (w, h) = (w as i32, h as i32);
                gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
            rgba.as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .collect::<Vec<u8>>()
        };
        let start = Command::Resync(Box::new(Snapshot {
            layout,
            color: vec![vec![0; (w * h) as usize]],
            aux: Some(vec![0; (w * h) as usize]),
        }));
        renderer.run_early(gl, &[start, fill(Some(0x20_4060), Some(0x40), true)]);
        assert_eq!(alphas(&renderer), vec![0x40; (w * h) as usize]);
        let depth = Command::Pixels(Pixels {
            dest: None,
            x: 3,
            y: 2,
            values: vec![0x1234],
        });
        renderer.run_early(gl, &[depth, fill(Some(0x60_4020), None, false)]);
        assert_eq!(alphas(&renderer), vec![0x40; (w * h) as usize]);
        let depths = fill(Some(0), Some(0xFFFF), false);
        renderer.run_early(gl, &[depths, fill(Some(0x60_4020), None, false)]);
        assert_ne!(alphas(&renderer), vec![0x40; (w * h) as usize]);
        renderer.destroy(gl);
    }

    /// A program with a draw's registers compiled in draws every pixel as
    /// the common one with uniforms does, whatever the registers: both
    /// draw the same triangles over each other with random ones, and
    /// their colours, alphas and depths are equal after each.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn programs_for_a_draws_registers_draw_the_same() {
        use super::*;
        use crate::voodoo::mirror::{Draw, Layout, Level, TexUnit};
        let t = test_context_either("Variants");
        let gl = &t.gl;
        let mut seed = 0x1234_5678u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        let (w, h) = (96u32, 64u32);
        let texture = |id: u32, noise: &mut dyn FnMut() -> u32| {
            let level = |l: u32| {
                let side = 64 >> l;
                let argb = (0..side * side).map(|_| noise() << 16 | noise()).collect();
                Level {
                    width: side,
                    height: side,
                    argb,
                }
            };
            let levels = (0..7).map(level).collect();
            Command::Texture(Box::new(Texture { id, levels }))
        };
        let mut start = vec![
            Command::Resync(Box::new(Snapshot {
                layout: Layout {
                    width: w,
                    height: h,
                    color: vec![0],
                    aux: Some(0x10_0000),
                },
                color: vec![(0..w * h).map(|_| noise() as u16).collect()],
                aux: Some((0..w * h).map(|_| noise() as u16).collect()),
            })),
        ];
        start.extend([1, 2].map(|id| texture(id, &mut noise)));
        let made = [false, true].map(|variants_now| {
            let limits = Limits {
                no_variants: !variants_now,
                variants_now,
                ..Limits::default()
            };
            let mut made = VoodooGl::with_limits(gl, t.glsl, 1, 1, 1, limits).unwrap();
            made.run_early(gl, &start);
            made
        });
        let [mut common, mut variants] = made;
        let picture = |renderer: &VoodooGl| {
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            let mut depth = vec![0u16; (w * h) as usize];
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(renderer.targets[&0].fbo));
                let pixels = glow::PixelPackData::Slice(Some(&mut rgba));
                let (w, h) = (w as i32, h as i32);
                gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
            assert!(renderer.read_buffer(gl, None, (0, h), &mut depth));
            (rgba, depth)
        };
        let mut drew = 0;
        let mut last = Vec::new();
        for n in 0..160 {
            let before = picture(&common);
            let mut word = || noise() << 16 | noise();
            // Any mode, with the stipple and the chroma key seldom on, as
            // they leave out pixels, and a depth test most pass.
            let mut fbz = word() & 0x003F_FF0E | 0x600;
            if n % 8 != 0 {
                fbz &= !(1 << 1 | 1 << 2 | 1 << 13);
            }
            fbz |= [0x10 | 7 << 5, 0x10 | 3 << 5, 0][n % 3];
            // Not a depth to test of its own (bit 20), and depth in the
            // auxiliary buffer rather than alpha (bit 18) in most.
            fbz &= !(1 << 20);
            if n % 5 != 0 {
                fbz &= !(1 << 18);
            }
            let factors = [0, 1, 2, 3, 4, 5, 6, 7, 15];
            let mut factor = || factors[word() as usize % factors.len()];
            let blend = factor() << 8 | factor() << 12 | 4 << 16;
            let alpha = word() & 0xFF00_001E | blend | (n % 4 == 0) as u32;
            let mut unit = |texture| {
                let mode = word() & 0x7FFF_F0DF;
                Some(TexUnit {
                    texture,
                    mode,
                    unfiltered: mode & 6 == 0,
                    width: 64,
                    height: 64,
                    first_level: 0,
                    lodmin: 0,
                    lodmax: 6 << 8,
                    lodbias: (word() & 0x1FF) as i32 - 0x100,
                    lodmask: 0x1FF,
                    bilinear_mask: 0xFF,
                    detailmax: (word() & 0xFF) as i32,
                    detailbias: (word() & 0x7FF) as i32,
                    detailscale: word() & 7,
                })
            };
            let units = [unit(1), unit(2)];
            let state = DrawState {
                dest: 0,
                fbz_color_path: word() & 0x1BFF_FFFF,
                fbz_mode: fbz,
                alpha_mode: alpha,
                fog_mode: word() & 0x7F,
                za_color: word(),
                chroma_key: word(),
                chroma_range: word(),
                color0: word(),
                color1: word(),
                fog_color: word(),
                stipple: word(),
                yorigin: h - 1,
                clip: None,
                aux: true,
                fogblend: std::array::from_fn(|i| i as u8 * 4),
                fogdelta: std::array::from_fn(|i| i as i16 * 3 - 90),
                send_config: (n % 16 == 3).then_some(0x1234_5678),
                tmu: [units[0].filter(|_| n % 7 != 0), units[1].filter(|_| n % 2 == 0)],
            };
            let mut vertices = Vec::new();
            for (x, y) in [(-8.0, -6.0), (150.0, 5.0), (4.0, 120.0)] {
                let mut part = |most: f32| (word() & 0xFFFF) as f32 / 65536.0 * most;
                let q = 0.2 + part(0.7);
                let tex = |s: f32, t: f32| [s * q, t * q, q];
                vertices.push(Vertex {
                    pos: [x, y],
                    color: std::array::from_fn(|_| part(280.0) - 12.0),
                    zw: [part(65535.0), q],
                    tex: [tex(part(400.0), part(400.0)), tex(part(90.0), part(90.0))],
                    lod: [300.0, 100.0],
                    grad: [[[0.9, 0.1, 0.001], [0.2, 1.1, 0.002]]; 2],
                });
            }
            let draw = Command::Draw(Box::new(Draw { state, vertices }));
            for renderer in [&mut common, &mut variants] {
                renderer.run_early(gl, std::slice::from_ref(&draw));
            }
            let (one, other) = (picture(&common), picture(&variants));
            let differ = |a: &[u8], b: &[u8]| {
                let pairs = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
                pairs.filter(|(a, b)| a != b).count()
            };
            let depths = one.1.iter().zip(&other.1).filter(|(a, b)| a != b).count();
            let colours = differ(&one.0, &other.0);
            assert_eq!((colours, depths), (0, 0), "draw {n}: {draw:?}");
            if one != before {
                drew += 1;
                last = vec![draw];
            }
        }
        assert!(drew > 100, "{drew} of the draws drew");
        assert_eq!(common.programs(), None);
        let [there, compiling, compiled, ..] = variants.programs().unwrap();
        assert!(there > 100 && compiling == 0 && compiled >= there, "{there}, {compiled}");
        // A renderer without another context makes the program between two
        // draws, and the next one starts with it, from its file where the
        // driver gives it out. Both draw the same as the common program.
        let dir = std::env::temp_dir();
        let dir = dir.join(format!("rust-dos-kept-shaders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let draw = last.as_slice();
        for run in 0..2 {
            let limits = Limits::default();
            let new = || VoodooGl::with_limits(gl, t.glsl, 1, 1, 1, limits).unwrap();
            let (mut plain, mut kept) = (new(), new());
            let keep = Keep {
                dir: &dir,
                driver: "test",
                game: Some("GAME"),
            };
            assert!(kept.make_programs(gl, None, Some(keep)));
            let mut draws = 0;
            for renderer in [&mut plain, &mut kept] {
                renderer.run_early(gl, &start);
            }
            let ready = |kept: &VoodooGl| kept.programs().unwrap()[0] == 1;
            if run == 0 {
                assert!(!ready(&kept));
            }
            while draws < 20 || !ready(&kept) {
                for renderer in [&mut plain, &mut kept] {
                    renderer.run_early(gl, draw);
                }
                kept.variants.as_mut().unwrap().frame(gl);
                draws += 1;
                assert!(draws < 3000, "no program");
                if draws > 20 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            for renderer in [&mut plain, &mut kept] {
                renderer.run_early(gl, draw);
            }
            assert!(picture(&plain) == picture(&kept), "run {run}");
            let [_, _, compiled, loaded, _] = kept.programs().unwrap();
            eprintln!("Kept shaders, run {run}: {compiled} compiled, {loaded} loaded");
            assert_eq!(compiled + loaded, 1);
            let files = std::fs::read_dir(dir.join("shaders")).unwrap().flatten();
            let programs = files.filter(|f| f.path().extension().is_some_and(|e| e == "prog"));
            let programs = programs.count() as u64;
            // One was written if the driver gives them out, and loaded then.
            assert!(run == 0 || programs == loaded, "{programs} files");
            plain.destroy(gl);
            kept.destroy(gl);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // SAFETY: this thread owns the current context.
        assert_eq!(unsafe { gl.get_error() }, glow::NO_ERROR);
        common.destroy(gl);
        variants.destroy(gl);
    }

    /// What the renderer has of the card's memory after 2D operations,
    /// and its buffers after a surface was loaded and pixels were copied
    /// within a buffer and between two, read back, are what the tests'
    /// model of it works out, with the memory in one layer of the host's
    /// texture and in many.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn memory_and_2d_operations_read_back_as_the_model_has_them() {
        use super::*;
        use crate::voodoo::gpu::Model;
        use crate::voodoo::mirror::{Layout, Plane};
        let t = test_context_either("Read memory");
        let gl = &t.gl;
        let mut seed = 0x1234_5678u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        let size = 1u32 << 20;
        let (w, h) = (64u32, 48u32);
        let plane = |start, stride, bpp, tiled| Plane {
            start,
            stride,
            bpp,
            tiled,
        };
        let blit = |dst: Plane, src: BlitSource, convert: Convert| {
            let area = [3, 2, 60, 45];
            Command::Blit(Box::new(Blit {
                dst,
                area,
                rects: vec![[3, 2, 40, 45], [44, 10, 60, 30]],
                src,
                convert,
                mirror: [false, true],
                src_key: None,
                dst_key: None,
            }))
        };
        let rect = [1, 1, 58, 44];
        let memory = |plane| BlitSource::Memory { plane, rect };
        let commands = [
            Command::Memory {
                size,
                at: 0,
                bytes: (0..size).map(|_| noise() as u8).collect(),
            },
            Command::Resync(Box::new(Snapshot {
                layout: Layout {
                    width: w,
                    height: h,
                    color: vec![0x7_0000, 0x7_8000],
                    aux: Some(0x7_C000),
                },
                color: (0..2)
                    .map(|_| (0..w * h).map(|_| noise() as u16).collect())
                    .collect(),
                aux: Some((0..w * h).map(|_| noise() as u16).collect()),
            })),
            blit(
                plane(0x1002, 300, 2, false),
                BlitSource::Fill(0x1234),
                Convert::None,
            ),
            blit(
                plane(0x8000, 256, 4, false),
                memory(plane(0x2_0000, 130, 2, false)),
                Convert::Widen,
            ),
            blit(
                plane(0x4_0000, 0x4000, 2, true),
                memory(plane(0x8000, 256, 4, false)),
                Convert::Narrow,
            ),
            blit(
                plane(0xF_0123, 256, 4, false),
                BlitSource::Buffer {
                    buffer: 0x7_0000,
                    rect,
                },
                Convert::WidenChanged,
            ),
            Command::Load(BufferLoad {
                to: 0x7_8000,
                plane: plane(0x8000, 256, 4, false),
                size: [w, h],
            }),
            Command::Copy(BufferCopy {
                from: 0x7_0000,
                to: 0x7_0000,
                src: [2, 1],
                rect: [30, 60, 22, 42],
            }),
            Command::Copy(BufferCopy {
                from: 0x7_0000,
                to: 0x7_8000,
                src: [25, 20],
                rect: [10, 45, 3, 28],
            }),
        ];
        let mut model = Model::default();
        model.apply(&commands);
        let cases = [(None, 1, 1), (None, 2, 4), (Some(512), 1, 1), (Some(256), 2, 1)];
        for (most, scale, samples) in cases {
            let limits = Limits {
                max_texture_size: most,
                ..Limits::default()
            };
            let case = format!("textures of {most:?}, scale {scale}, {samples} samples");
            let made = VoodooGl::with_limits(gl, t.glsl, scale, samples, 1, limits);
            let mut renderer = made.unwrap();
            assert_eq!(renderer.read_problem(), None, "{case}");
            assert_eq!(renderer.gpu_2d_problem(), None, "{case}");
            renderer.run_early(gl, &commands);
            // Whole, a page in the middle, and pages across layers.
            for (at, len) in [(0, size), (0x8000, 0x1000), (0xF000, 0x3000)] {
                let mut out = vec![0; len as usize];
                assert!(renderer.read_memory(gl, at, &mut out), "{case}");
                let expected = &model.memory[at as usize..(at + len) as usize];
                let differ = |page: &usize| {
                    let at = page * 0x1000;
                    out[at..at + 0x1000] != expected[at..at + 0x1000]
                };
                let pages: Vec<usize> = (0..out.len() / 0x1000).filter(differ).collect();
                assert_eq!(pages, [0; 0], "pages from {at:X}h, {case}");
            }
            for key in [Some(0x7_0000), Some(0x7_8000), None] {
                let mut out = vec![0; (w * h) as usize];
                assert!(renderer.read_buffer(gl, key, (0, h), &mut out), "{case}");
                let expected: Vec<u16> =
                    (0..w * h).map(|i| model.pixel(key, i % w, i / w)).collect();
                assert!(out == expected, "buffer {key:X?}, {case}");
            }
            // SAFETY: this thread owns the current context.
            assert_eq!(unsafe { gl.get_error() }, glow::NO_ERROR, "{case}");
            renderer.destroy(gl);
        }
    }

    /// Without its reads on OpenGL ES the renderer says why, and draws as
    /// before; desktop OpenGL needs none of them.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn a_renderer_without_reads_says_why() {
        use super::*;
        let t = test_context_either("No reads");
        let limits = Limits {
            no_reads: true,
            ..Limits::default()
        };
        let renderer = VoodooGl::with_limits(&t.gl, t.glsl, 1, 1, 1, limits).unwrap();
        assert_eq!(renderer.read_problem().is_some(), t.glsl == Glsl::Es300);
        renderer.destroy(&t.gl);
    }

    /// What is drawn over the picture covers its band of rows, at the
    /// buffer's scale, and nothing of a band drawn over an earlier
    /// picture stays: each picture uploads its own band alone.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn only_this_pictures_band_is_drawn_over_it() {
        use super::*;
        use crate::voodoo::mirror::Layout;
        let t = test_context("Overlay band");
        let gl = t.gl;
        let (w, h) = (16u32, 12u32);
        let colour: Vec<u16> = (0..w * h).map(|i| (i * 40503) as u16).collect();
        let scale = 2;
        let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, scale, 1, 1).unwrap();
        renderer.run(
            &gl,
            Recording {
                commands: vec![Command::Resync(Box::new(Snapshot {
                    layout: Layout {
                        width: w,
                        height: h,
                        color: vec![0],
                        aux: None,
                    },
                    color: vec![colour],
                    aux: None,
                }))],
                front: Some(0),
                output: true,
                width: w,
                height: h,
                clut: [0; 33],
                scanout: None,
            },
        );
        let (sw, sh) = ((w * scale) as usize, (h * scale) as usize);
        let read = |renderer: &VoodooGl| {
            let mut out = vec![0u8; sw * sh * 4];
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                let fbo = renderer.composite.as_ref().unwrap().0.fbo;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                let pixels = glow::PixelPackData::Slice(Some(&mut out));
                let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                gl.read_pixels(0, 0, sw as i32, sh as i32, format, kind, pixels);
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            }
            out
        };
        let base = Frame::new(w, h);
        // Every row may have something over the picture.
        let all = 0..h as usize;
        renderer.composite(&gl, &base, &base, all.clone()).unwrap();
        let plain = read(&renderer);
        // Rows `rows` of the screen in another colour, one pixel in.
        let over = |rows: std::ops::Range<u32>, rgb: [u8; 3]| {
            let mut screen = base.clone();
            for y in rows {
                for x in 1..w - 1 {
                    let at = ((y * w + x) * 4) as usize;
                    screen.rgba[at..at + 3].copy_from_slice(&rgb);
                }
            }
            screen
        };
        // A box over rows 2 to 9, then a line over row 10 alone.
        let first = over(2..10, [200, 10, 10]);
        renderer.composite(&gl, &first, &base, all.clone()).unwrap();
        let line = over(10..11, [10, 200, 10]);
        renderer.composite(&gl, &line, &base, all).unwrap();
        let got = read(&renderer);
        for y in 0..sh {
            for x in 0..sw {
                let at = (y * sw + x) * 4;
                let (cx, cy) = ((x / scale as usize) as u32, (y / scale as usize) as u32);
                let want = if cy == 10 && (1..w - 1).contains(&cx) {
                    &[10, 200, 10][..]
                } else {
                    &plain[at..at + 3]
                };
                assert_eq!(&got[at..at + 3], want, "({x}, {y})");
            }
        }
        renderer.destroy(&gl);
    }

    /// At 2x, the texels come from one level sharper than the card's
    /// where the screen shows the buffer drawn into, and from the card's
    /// level where it shows none of the buffers, which reach it only
    /// through the card's memory at the card's resolution (Giants'
    /// beach, read back into memory and copied to its desktop).
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn texels_are_the_cards_levels_where_no_buffer_is_shown() {
        use super::*;
        use crate::voodoo::mirror::{DrawState, Layout, Level, Scanout, Surface, TexUnit, Texture};
        let t = test_context("Level scale");
        let gl = t.gl;
        // Level 0 red, level 1 green; the triangles at level 1, point
        // sampled, the texel passed on (`mipmapped_texture`).
        let level = |size: u32, argb: u32| Level {
            width: size,
            height: size,
            argb: vec![argb; (size * size) as usize],
        };
        let texture = Texture {
            id: 1,
            levels: vec![level(8, 0xFFFF_0000), level(4, 0xFF00_FF00)],
        };
        let combine = (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27);
        let unit = TexUnit {
            texture: 1,
            mode: (10 << 8) | combine,
            unfiltered: false,
            width: 8,
            height: 8,
            first_level: 0,
            lodmin: 0,
            lodmax: 8 << 8,
            lodbias: 0,
            lodmask: 0x1FF,
            bilinear_mask: 0xF0,
            detailmax: 0,
            detailbias: 0,
            detailscale: 0,
        };
        let state = DrawState {
            dest: 0,
            fbz_color_path: 1 | (1 << 2) | (1 << 27),
            fbz_mode: 1 << 9,
            alpha_mode: 0,
            fog_mode: 0,
            za_color: 0,
            chroma_key: 0,
            chroma_range: 0,
            color0: 0,
            color1: 0,
            fog_color: 0,
            stipple: 0,
            yorigin: 7,
            clip: None,
            aux: false,
            fogblend: [0; 64],
            fogdelta: [0; 64],
            send_config: None,
            tmu: [Some(unit), None],
        };
        let corner = |x: f32, y: f32| Vertex {
            pos: [x, y],
            color: [0.0, 0.0, 0.0, 255.0],
            tex: [[x, y, 1.0]; 2],
            lod: [256.0, 0.0],
            ..Vertex::default()
        };
        let vertices = [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]
            .into_iter()
            .chain([(8.0, 0.0), (8.0, 8.0), (0.0, 8.0)])
            .map(|(x, y)| corner(x, y))
            .collect::<Vec<_>>();
        let scanout = |buffer: Option<u32>| {
            Some(Box::new(Scanout {
                width: 8,
                height: 8,
                half: false,
                wide: false,
                desktop: Surface {
                    start: 0x1_0000,
                    stride: 32,
                    tiled: false,
                    format: 3,
                    clut: 0,
                    bypass: true,
                    buffer,
                },
                overlay: None,
                cursor: None,
                clut: Vec::new(),
                held: false,
            }))
        };
        let (red, green) = ([255, 0, 0], [0, 255, 0]);
        for (front, scanout, expected, what) in [
            (
                None,
                scanout(None),
                green,
                "a Banshee showing another surface",
            ),
            (
                Some(0),
                scanout(Some(0)),
                red,
                "a Banshee showing the buffer",
            ),
            (Some(0), None, red, "a Voodoo showing the buffer"),
            (None, None, green, "nothing shown"),
        ] {
            let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, 2, 1, 1).unwrap();
            renderer.run(
                &gl,
                Recording {
                    commands: vec![
                        Command::Resync(Box::new(Snapshot {
                            layout: Layout {
                                width: 8,
                                height: 8,
                                color: vec![0],
                                aux: None,
                            },
                            color: vec![vec![0; 64]],
                            aux: None,
                        })),
                        Command::Texture(Box::new(texture.clone())),
                        Command::Draw(Box::new(Draw {
                            state: state.clone(),
                            vertices: vertices.clone(),
                        })),
                    ],
                    front,
                    output: true,
                    width: 8,
                    height: 8,
                    clut: [0; 33],
                    scanout,
                },
            );
            let target = &renderer.targets[&0];
            target.resolve(&gl, (16, 16));
            let mut pixel = [0; 4];
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                let out = glow::PixelPackData::Slice(Some(&mut pixel));
                gl.read_pixels(8, 8, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, out);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
            assert_eq!(pixel[..3], expected, "{what}");
            renderer.destroy(&gl);
        }
    }

    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn constant_depth_comparison_writes_interpolated_depth() {
        use super::*;
        use crate::voodoo::mirror::{DrawState, Layout};
        let t = test_context("Depth regression");
        let gl = t.gl;
        for samples in [1, 4] {
            let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, 1, samples, 1).unwrap();
            let state = DrawState {
                dest: 0, fbz_color_path: 0, fbz_mode: (1 << 4) | (5 << 5) | (1 << 9) | (1 << 10) | (1 << 20),
                alpha_mode: 0, fog_mode: 0, za_color: 0, chroma_key: 0, chroma_range: 0,
                color0: 0, color1: 0, fog_color: 0, stipple: 0, yorigin: 7,
                clip: None, aux: true, fogblend: [0; 64], fogdelta: [0; 64], send_config: None, tmu: [None; 2],
            };
            // Both triangles compare against zero. The second must see
            // the first's interpolated depth (20000), not its reference (0).
            let vertices = [(20000.0, [255.0, 0.0, 0.0, 255.0]), (30000.0, [0.0, 255.0, 0.0, 255.0])]
                .into_iter().flat_map(|(z, color)| {
                    [[0.0, 0.0], [16.0, 0.0], [0.0, 16.0]].map(|pos| Vertex { pos, color, zw: [z, 0.0], ..Vertex::default() })
                }).collect();
            renderer.run(&gl, Recording {
                commands: vec![
                    Command::Resync(Box::new(Snapshot {
                        layout: Layout {
                            width: 8,
                            height: 8,
                            color: vec![0, 64],
                            aux: Some(128),
                        },
                        color: vec![vec![0; 64]; 2], aux: Some(vec![0xFFFF; 64]),
                    })),
                    Command::Draw(Box::new(Draw { state, vertices })),
                ],
                front: Some(0), output: true, width: 8, height: 8, clut: [0; 33], scanout: None,
            });
            let target = &renderer.targets[&0];
            target.resolve(&gl, (8, 8));
            let mut pixel = [0; 4];
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                gl.read_pixels(2, 2, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut pixel)));
                assert_eq!(&pixel[..3], &[0, 255, 0], "samples={samples}");
                if samples == 1 {
                    let mut depth = [0u8; 4];
                    gl.read_pixels(2, 2, 1, 1, glow::DEPTH_COMPONENT, glow::FLOAT, glow::PixelPackData::Slice(Some(&mut depth)));
                    assert!((f32::from_ne_bytes(depth) * 65535.0 - 30000.0).abs() < 1.0);
                }
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
            renderer.destroy(&gl);
        }
    }

    /// zaColor's low 16 bits, signed, are added to the depth that is
    /// compared and stored, by Z and by W: a triangle behind another is
    /// drawn with a bias of as many steps, and isn't from a step further.
    /// `the_depth_bias_is_added_to_the_compared_and_stored_depth` in
    /// `raster.rs` is the software rasterizer's.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn a_depth_bias_is_added_to_the_compared_and_stored_depth() {
        use super::*;
        use crate::voodoo::mirror::{DrawState, Layout};
        use crate::voodoo::raster::tests::{BIASED_GROUND, DEPTH_BIASES, biased_depth};
        let t = test_context("Depth bias");
        let gl = t.gl;
        // LESSEQUAL, the color and depth writes, and the bias.
        let fbz_mode = (1 << 4) | (3 << 5) | (1 << 9) | (1 << 10) | (1 << 16);
        let cases = DEPTH_BIASES.into_iter().flat_map(|bias| {
            [(false, 0), (false, 1), (true, 0), (true, 1)].map(|(by_w, past)| (by_w, bias, past))
        });
        for (by_w, bias, past) in cases {
            let state = |level: i16| DrawState {
                dest: 0,
                fbz_color_path: 0,
                fbz_mode: fbz_mode | if by_w { 1 << 3 } else { 0 },
                alpha_mode: 0,
                fog_mode: 0,
                za_color: level as u16 as u32,
                chroma_key: 0,
                chroma_range: 0,
                color0: 0,
                color1: 0,
                fog_color: 0,
                stipple: 0,
                yorigin: 7,
                clip: None,
                aux: true,
                fogblend: [0; 64],
                fogdelta: [0; 64],
                send_config: None,
                tmu: [None; 2],
            };
            let draw = |level: i16, steps: i32, color: [f32; 4]| {
                let zw = biased_depth(steps);
                let vertices = [[0.0, 0.0], [16.0, 0.0], [0.0, 16.0]].map(|pos| Vertex {
                    pos,
                    color,
                    zw,
                    ..Vertex::default()
                });
                Command::Draw(Box::new(Draw {
                    state: state(level),
                    vertices: vertices.to_vec(),
                }))
            };
            let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, 1, 1, 1).unwrap();
            renderer.run(
                &gl,
                Recording {
                    commands: vec![
                        Command::Resync(Box::new(Snapshot {
                            layout: Layout {
                                width: 8,
                                height: 8,
                                color: vec![0, 64],
                                aux: Some(128),
                            },
                            color: vec![vec![0; 64]; 2],
                            aux: Some(vec![0xFFFF; 64]),
                        })),
                        draw(0, 0, [0.0, 255.0, 0.0, 255.0]),
                        draw(bias, past - bias as i32, [255.0, 0.0, 0.0, 255.0]),
                    ],
                    front: Some(0),
                    output: true,
                    width: 8,
                    height: 8,
                    clut: [0; 33],
                    scanout: None,
                },
            );
            let target = &renderer.targets[&0];
            target.resolve(&gl, (8, 8));
            let (mut pixel, mut depth) = ([0u8; 4], [0u8; 4]);
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                let out = glow::PixelPackData::Slice(Some(&mut pixel));
                gl.read_pixels(2, 2, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, out);
                let out = glow::PixelPackData::Slice(Some(&mut depth));
                gl.read_pixels(2, 2, 1, 1, glow::DEPTH_COMPONENT, glow::FLOAT, out);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
            let what = format!("by_w={by_w}, bias={bias}, {past} past it");
            let expected = if past == 0 { [255, 0, 0] } else { [0, 255, 0] };
            assert_eq!(pixel[..3], expected, "{what}");
            // Drawn or not, the pixel's depth is the first triangle's.
            let depth = (f32::from_ne_bytes(depth) * 65535.0).round() as i32;
            let ground = BIASED_GROUND[by_w as usize];
            assert_eq!(depth, ground, "{what}: the depth");
            renderer.destroy(&gl);
        }
    }

    /// A pixel's colour and 16-bit depth, after drawing it with Z and W
    /// `zw` and a colour with only red over `old_depth`. The fog, if
    /// fogMode turns it on, is white and from `biased_fog_table`.
    fn biased_pixel(
        gl: &glow::Context,
        (fbz_mode, fog_mode, za_color): (u32, u32, u32),
        zw: [f32; 2],
        red: f32,
        old_depth: u16,
    ) -> ([u8; 3], i32) {
        use super::*;
        use crate::voodoo::mirror::{DrawState, Layout};
        use crate::voodoo::raster::tests::biased_fog_table;
        let (fogblend, deltas) = biased_fog_table();
        let state = DrawState {
            dest: 0,
            fbz_color_path: 0,
            fbz_mode,
            alpha_mode: 0,
            fog_mode,
            za_color,
            chroma_key: 0,
            chroma_range: 0,
            color0: 0,
            color1: 0,
            fog_color: 0xFF_FFFF,
            stipple: 0,
            yorigin: 7,
            clip: None,
            aux: true,
            fogblend,
            // As `mirror` sends them with the Voodoo2's mask.
            fogdelta: deltas.map(|d| i16::from(d & 0xFC)),
            send_config: None,
            tmu: [None; 2],
        };
        let vertices = [[0.0, 0.0], [16.0, 0.0], [0.0, 16.0]].map(|pos| Vertex {
            pos,
            color: [red, 0.0, 0.0, 255.0],
            zw,
            ..Vertex::default()
        });
        let mut renderer = VoodooGl::new(gl, Glsl::Gl150, 1, 1, 1).unwrap();
        renderer.run(
            gl,
            Recording {
                commands: vec![
                    Command::Resync(Box::new(Snapshot {
                        layout: Layout {
                            width: 8,
                            height: 8,
                            color: vec![0, 64],
                            aux: Some(128),
                        },
                        color: vec![vec![0; 64]; 2],
                        aux: Some(vec![old_depth; 64]),
                    })),
                    Command::Draw(Box::new(Draw {
                        state,
                        vertices: vertices.to_vec(),
                    })),
                ],
                front: Some(0),
                output: true,
                width: 8,
                height: 8,
                clut: [0; 33],
                scanout: None,
            },
        );
        let target = &renderer.targets[&0];
        target.resolve(gl, (8, 8));
        let (mut pixel, mut depth) = ([0u8; 4], [0u8; 4]);
        // SAFETY: the context and framebuffer belong to this thread.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
            let out = glow::PixelPackData::Slice(Some(&mut pixel));
            gl.read_pixels(2, 2, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, out);
            let out = glow::PixelPackData::Slice(Some(&mut depth));
            gl.read_pixels(2, 2, 1, 1, glow::DEPTH_COMPONENT, glow::FLOAT, out);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            assert_eq!(gl.get_error(), glow::NO_ERROR);
        }
        renderer.destroy(gl);
        let depth = (f32::from_ne_bytes(depth) * 65535.0).round() as i32;
        ([pixel[0], pixel[1], pixel[2]], depth)
    }

    /// The W that looks up the fog table has the depth bias, with the
    /// depth by Z and by W. Without the lower clamp, a lookup's index can
    /// be out of range, which is undefined in OpenGL. This shows that
    /// clamp missing only with a driver that limits the index.
    /// `table_fog_looks_up_the_biased_w` in `raster.rs` is the software
    /// rasterizer's.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn table_fog_looks_up_the_biased_w() {
        use crate::voodoo::raster::tests::FOG_CASES;
        let t = test_context("Biased table fog");
        let mut wrong = Vec::new();
        for by_w in [false, true] {
            for case in FOG_CASES {
                let registers = (case.fbz_mode(by_w), 1, case.za_color());
                let drawn = biased_pixel(&t.gl, registers, case.zw(), 0.0, 0xFFFF);
                if drawn != ([case.color; 3], i32::from(case.depth[by_w as usize])) {
                    wrong.push(format!("by_w={by_w}: {drawn:X?}, {case:X?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// The biased depth is clamped at both ends, by Z and by W, and the
    /// clamped one is stored and compared: with ALWAYS over the other
    /// end, and with EQUAL over the same one. OpenGL can clamp a depth
    /// outside 0 to 1 itself, so this doesn't show that the shader does.
    /// `the_biased_depth_is_clamped_at_both_ends` in `raster.rs` is the
    /// software rasterizer's.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn the_biased_depth_is_clamped_at_both_ends() {
        use crate::voodoo::raster::tests::CLAMPED_DEPTHS;
        let t = test_context("Clamped depth bias");
        let mut wrong = Vec::new();
        for (by_w, zw, level, end) in CLAMPED_DEPTHS {
            for (func, old) in [(7, !end), (2, end)] {
                let fbz_mode = (1 << 4) | (func << 5) | (1 << 9) | (1 << 10) | (1 << 16);
                let registers = (fbz_mode | (by_w as u32) << 3, 0, level as u16 as u32);
                let drawn = biased_pixel(&t.gl, registers, zw, 255.0, old);
                if drawn != ([255, 0, 0], i32::from(end)) {
                    let what = format!("by_w={by_w}, level={level}, function {func}");
                    wrong.push(format!("{what}: {drawn:X?}, the end is {end:X}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// Replay a saved Glide scene without changing the running game.
    /// RUST_DOS_VOODOO_STATE selects the state; images go under target/tmp.
    /// RUST_DOS_VOODOO_DRIVE_C redirects its C: image to a scratch disk.
    /// RUST_DOS_VOODOO_SAMPLES sets the samples a pixel, and with
    /// RUST_DOS_VOODOO_BARRIER=1 blending as the card does reads the
    /// buffer behind a texture barrier where the driver has one, rather
    /// than a copy. RUST_DOS_VOODOO_FRAMES sets the frames (60) and
    /// RUST_DOS_VOODOO_FRAME_INSNS the instructions between two of them
    /// (1,600,000). After each frame it prints a hash of every colour
    /// buffer and how many pixels of the picture differ from the software
    /// rasterizer's.
    #[test]
    #[ignore = "requires a saved Glide scene and a desktop OpenGL context"]
    fn replay_saved_glide_scene() {
        use super::*;
        use crate::cpu::Cpu;
        use crate::exec::{NoHook, run_batch};
        use crate::savestate::{machine, slots};
        use std::hash::{Hash, Hasher};
        use std::{fs, path::PathBuf};

        let path = std::env::var_os("RUST_DOS_VOODOO_STATE").expect("RUST_DOS_VOODOO_STATE");
        let (header, state) = slots::decode(&fs::read(&path).unwrap()).unwrap();
        let settings = slots::machine_settings(&header.machine, &Default::default());
        let mut cpu = Cpu::with_memory(PathBuf::from("."), header.memsize);
        crate::hardware::configure(&mut cpu, &settings, crate::keylayout::Layout::us());
        if let Some(image) = std::env::var_os("RUST_DOS_VOODOO_DRIVE_C") {
            cpu.bus.disk.folders_from_state.push((crate::disk::DRIVE_C, image.into()));
        }
        // A booted system's state wants its disk as it was: a copy beside it.
        crate::savestate::disks::offer_copies(&mut cpu, std::path::Path::new(&path));
        machine::load(&mut cpu, &state).unwrap();
        cpu.bus.voodoo.as_mut().unwrap().set_mirror(true);
        cpu.bus.voodoo.as_mut().unwrap().set_software_picture(true);

        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        let attrs = video.gl_attr();
        attrs.set_context_profile(sdl3::video::GLProfile::Core);
        attrs.set_context_version(3, 3);
        let window = video.window("Glide replay", 640, 480).opengl().hidden().build().unwrap();
        let _context = window.gl_create_context().unwrap();
        // SAFETY: this thread owns the current SDL OpenGL context.
        let gl = unsafe { glow::Context::from_loader_function(|s| proc_address(&video, s)) };
        let samples = std::env::var("RUST_DOS_VOODOO_SAMPLES").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
        let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, 1, samples, 1).unwrap();
        if std::env::var("RUST_DOS_VOODOO_BARRIER").is_ok_and(|v| v == "1") {
            // SAFETY: as above.
            let barrier = unsafe { TextureBarrier::load(&gl, |s| proc_address(&video, s)) };
            println!("texture barrier: {}", barrier.is_some());
            renderer.set_texture_barrier(barrier);
        }
        let save = |name: &str, rgb: &[u8], w, h| {
            let file = fs::File::create(format!("target/tmp/{name}.png")).unwrap();
            let mut encoder = png::Encoder::new(file, w, h);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(rgb).unwrap();
        };
        let number = |name: &str, default: u64| {
            std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default)
        };
        let frames = number("RUST_DOS_VOODOO_FRAMES", 60);
        let instructions = number("RUST_DOS_VOODOO_FRAME_INSNS", 1_600_000);
        for frame in 0..frames {
            if frame != 0 {
                cpu.bus.start_batch(cpu.bus.clock.icount + instructions);
                run_batch(&mut cpu, &mut NoHook, false);
            }
            let card = cpu.bus.voodoo.as_mut().unwrap();
            let recording = card.take_mirror().unwrap();
            let fills: Vec<_> = recording.commands.iter().filter_map(|c| match c {
                Command::Fill(f) => Some(f), _ => None,
            }).collect();
            println!("frame {frame}, front {:?}, commands {}, fills {:?}", recording.front, recording.commands.len(), fills);
            renderer.run(&gl, recording);

            // A hash of each colour buffer, resolved, so that two builds can
            // be compared byte for byte, buffers not shown included.
            let (bw, bh) = renderer.scaled();
            let mut offsets: Vec<u32> = renderer.targets.keys().copied().collect();
            offsets.sort_unstable();
            let mut hashes = String::new();
            for offs in offsets {
                let target = &renderer.targets[&offs];
                target.resolve(&gl, (bw, bh));
                let mut pixels = vec![0u8; (bw * bh * 4) as usize];
                // SAFETY: the context and framebuffer belong to this thread.
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                    gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                    let out = glow::PixelPackData::Slice(Some(&mut pixels));
                    gl.read_pixels(0, 0, bw, bh, glow::RGBA, glow::UNSIGNED_BYTE, out);
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                }
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                pixels.hash(&mut hasher);
                hashes += &format!(" {offs:x}={:016x}", hasher.finish());
            }
            println!("frame {frame} targets:{hashes}");

            // The picture: a Voodoo3's or a Banshee's composed (as the window
            // takes it, through `composite`), a Voodoo Graphics' or a
            // Voodoo2's front buffer through the gamma table.
            let banshee = renderer.scanout.is_some();
            let (w, h) = if banshee { card.picture_size() } else { (card.fbi.width, card.fbi.height) };
            card.frame_buffer();
            card.prepare_display();
            let mut rgba = vec![0; (w * h * 4) as usize];
            card.render(&mut rgba, w as usize);
            let reference: Vec<_> = rgba.as_chunks::<4>().0.iter()
                .flat_map(|&[r, g, b, _]| [r, g, b]).collect();
            let fbo = if banshee {
                let base = Frame::new(w, h);
                match renderer.composite(&gl, &base, &base, 0..h as usize) {
                    Some((_, size)) => {
                        assert_eq!(size, (w, h));
                        renderer.composite.as_ref().map(|(c, _)| c.fbo)
                    }
                    None => None,
                }
            } else {
                renderer.front.map(|front| {
                    let target = &renderer.targets[&front];
                    target.resolve(&gl, (w as i32, h as i32));
                    target.fbo
                })
            };
            let Some(fbo) = fbo else {
                println!("frame {frame}: nothing shown");
                continue;
            };
            let mut rendered = vec![0; reference.len()];
            // GL's lower row is the card's top row (the shader's convention).
            // SAFETY: the context and framebuffer belong to this thread.
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(0, 0, w as i32, h as i32, glow::RGB, glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut rendered)));
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
            if !banshee {
                // The buffer holds the colours before the gamma table, which
                // the presenting pass applies; the software picture has it
                // applied. The composed picture has it too.
                let table = super::super::gamma_table(&renderer.clut);
                for rgb in rendered.as_chunks_mut::<3>().0 {
                    *rgb = [table[rgb[0] as usize][0], table[rgb[1] as usize][1], table[rgb[2] as usize][2]];
                }
            }
            save(&format!("glide-{frame}-software"), &reference, w, h);
            save(&format!("glide-{frame}-opengl"), &rendered, w, h);
            let pairs = || reference.as_chunks::<3>().0.iter().zip(rendered.as_chunks::<3>().0);
            let far = |(a, b): &(&[u8; 3], &[u8; 3])| {
                a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 32)
            };
            let bad = pairs().filter(far).count();
            let differ = pairs().filter(|(a, b)| a != b).count();
            println!("frame {frame}: {differ} pixels differ, {bad} by more than 32");
        }
        renderer.destroy(&gl);
    }

    /// A Banshee's picture composed with OpenGL is the software one, pixel
    /// for pixel: desktops of every format, linear and tiled, the overlay
    /// in YUV, 8 bits and 5-6-5 with and without scaling, the cursor in
    /// both modes, and surfaces that are buffers the renderer draws. So
    /// is it with the memory in many small textures, and without the 2D
    /// operations' program.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn banshee_composition_matches_the_software_picture() {
        use super::*;
        use crate::voodoo::banshee::render3d::{
            COL_BUFFER_ADDR, COL_BUFFER_STRIDE, LEFT_OVERLAY_BUF,
        };
        use crate::voodoo::banshee::*;
        use crate::voodoo::regs::SWAPBUFFER_CMD;
        use crate::voodoo::{Board, Now, Voodoo};

        let t = test_context_either("Banshee composition");
        let (gl, glsl) = (&t.gl, t.glsl);

        // A 160x100 desktop at 1000h, memory and CLUT of noise. It is
        // narrow, so the picture shows each pixel twice across.
        let (w, h) = (160usize, 100usize);
        let card = |cfg: u32, stride: u32, overlay: Option<(u32, u32, [u32; 2])>| {
            let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
            let now = Now::default();
            let mut seed = 0x1234_5678u32;
            let mut noise = move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed >> 24
            };
            for a in 0..0x10_0000 {
                v.fbi.ram.set_byte(a, noise() as u8);
            }
            let b = v.banshee.as_mut().unwrap();
            b.crtc[0x01] = (w / 8 - 1) as u8;
            b.crtc[0x12] = (h - 1) as u8;
            for c in b.clut.iter_mut() {
                *c = noise() << 16 | noise() << 8 | noise();
            }
            let reg = |v: &mut Voodoo, r: u32, value: u32| v.write(r, value, u32::MAX, now);
            reg(&mut v, VGA_INIT0, VGAINIT0_EXTENDED_SHIFT_OUT);
            reg(&mut v, VID_PROC_CFG, VIDPROC_ENABLE | cfg);
            reg(&mut v, VID_DESKTOP_START_ADDR, 0x1000);
            reg(&mut v, HW_CUR_PAT_ADDR, 0x2_0000);
            reg(&mut v, HW_CUR_LOC, (64 + 30) | (64 + 40) << 16);
            reg(&mut v, HW_CUR_C0, 0x12_3456);
            reg(&mut v, HW_CUR_C1, 0xAB_CDEF);
            let mut strides = stride;
            if let Some((addr, overlay_stride, [start, end])) = overlay {
                v.banshee.as_mut().unwrap().overlay_addr = addr;
                strides |= overlay_stride << 16;
                reg(&mut v, VID_OVERLAY_START_COORDS, start);
                reg(&mut v, VID_OVERLAY_END_SCREEN_COORDS, end);
                reg(&mut v, VID_OVERLAY_DUDX, 0x8_0000);
                reg(&mut v, VID_OVERLAY_DVDY, 0x6_0000);
                reg(&mut v, VID_OVERLAY_DVDY_OFFSET, 0x3_0000);
            }
            reg(&mut v, VID_DESKTOP_OVERLAY_STRIDE, strides);
            v
        };
        let at = |x: u32, y: u32| x | y << 12;
        let scaled = VIDPROC_H_SCALE | VIDPROC_V_SCALE;
        let cases: Vec<(&str, Voodoo)> = vec![
            ("8 bits, linear", card(0, 200, None)),
            (
                "5-6-5, tiled, CLUT high",
                card(
                    1 << 18 | VIDPROC_DESKTOP_TILED | VIDPROC_DESKTOP_CLUT_SEL,
                    3,
                    None,
                ),
            ),
            (
                "24 bits, linear, half mode",
                card(2 << 18 | VIDPROC_HALF_MODE, 496, None),
            ),
            (
                "32 bits, tiled, cursor",
                card(3 << 18 | VIDPROC_DESKTOP_TILED | VIDPROC_CURSOR, 5, None),
            ),
            (
                "32 bits, linear, CLUT high, bypassed",
                card(
                    3 << 18 | VIDPROC_DESKTOP_CLUT_SEL | VIDPROC_DESKTOP_CLUT_BYPASS,
                    640,
                    None,
                ),
            ),
            (
                "YUYV overlay, scaled, cursor",
                card(
                    1 << 18
                        | VIDPROC_DESKTOP_CLUT_BYPASS
                        | VIDPROC_OVERLAY_ENABLE
                        | 5 << 21
                        | scaled
                        | VIDPROC_CURSOR,
                    320,
                    Some((0x4_0000, 400, [at(10, 20), at(120, 90)])),
                ),
            ),
            (
                "UYVY overlay, tiled, whole screen, X11 cursor",
                card(
                    1 << 18
                        | VIDPROC_OVERLAY_ENABLE
                        | 6 << 21
                        | VIDPROC_OVERLAY_TILED
                        | VIDPROC_CURSOR
                        | VIDPROC_CURSOR_X11,
                    320,
                    Some((0x6_0000, 4, [at(0, 0), at(159, 99)])),
                ),
            ),
            (
                "8-bit overlay, CLUT high, scaled",
                card(
                    VIDPROC_OVERLAY_ENABLE | VIDPROC_OVERLAY_CLUT_SEL | scaled,
                    160,
                    Some((0x8_0000, 160, [at(40, 10), at(170, 120)])),
                ),
            ),
            (
                "5-6-5 overlay, linear, bypassed",
                card(
                    1 << 18 | VIDPROC_OVERLAY_ENABLE | 1 << 21 | VIDPROC_OVERLAY_CLUT_BYPASS,
                    320,
                    Some((0x8_0000, 320, [at(5, 5), at(100, 60)])),
                ),
            ),
            ("8 bits, 480 pixels across, not widened", {
                let mut v = card(0, 480, None);
                // 60 characters of 8 pixels.
                v.banshee.as_mut().unwrap().crtc[0x01] = 59;
                v
            }),
        ];
        let mut cases = cases;
        // A 3D buffer the overlay shows, as it is and scaled, and one the
        // desktop is.
        let reg3d = |v: &mut Voodoo, r: usize, value: u32| {
            v.write(0x20_0000 + 4 * r as u32, value, u32::MAX, Now::default())
        };
        for (name, scaling) in [
            ("5-6-5 overlay from a 3D buffer", 0),
            ("5-6-5 overlay from a 3D buffer, scaled", scaled),
        ] {
            let mut overlay_buffer = card(
                1 << 18 | VIDPROC_OVERLAY_ENABLE | 1 << 21 | VIDPROC_CURSOR | scaling,
                320,
                Some((0, 320, [at(8, 4), at(150, 95)])),
            );
            reg3d(&mut overlay_buffer, COL_BUFFER_ADDR, 0xA_0000);
            reg3d(&mut overlay_buffer, COL_BUFFER_STRIDE, 320);
            reg3d(&mut overlay_buffer, LEFT_OVERLAY_BUF, 0xA_0000);
            reg3d(&mut overlay_buffer, SWAPBUFFER_CMD, 0);
            cases.push((name, overlay_buffer));
        }
        let mut desktop_buffer = card(1 << 18 | VIDPROC_DESKTOP_TILED, 3, None);
        reg3d(&mut desktop_buffer, COL_BUFFER_ADDR, 0x1000);
        reg3d(&mut desktop_buffer, COL_BUFFER_STRIDE, 1 << 15 | 3);
        cases.push(("tiled 5-6-5 desktop that is a 3D buffer", desktop_buffer));

        let buffers = cases.len() - 3;
        for (n, (name, mut v)) in cases.into_iter().enumerate() {
            v.set_mirror(true);
            v.set_software_picture(false);
            let recording = v.take_mirror().unwrap();
            let s = recording.scanout.as_deref().expect("a scanout");
            let from_buffer = s.desktop.buffer.is_some()
                || s.overlay
                    .as_ref()
                    .is_some_and(|o| o.surface.buffer.is_some());
            assert_eq!(from_buffer, n >= buffers, "{name}: drawn by the renderer");
            // The picture's size: the desktop's, twice as wide when it is
            // less than 400 pixels wide.
            let (w, h) = v.picture_size();
            assert_eq!(s.wide, w == 2 * 160, "{name}: widened");
            let (w, h) = (w as usize, h as usize);
            // The picture as composed by renderers within each of
            // `limits`: the host's OpenGL; textures of 256 texels, which
            // lay the memory out in 256 layers of 64 KB; and no program
            // for 2D operations.
            let limits = [
                Limits::default(),
                Limits {
                    max_texture_size: Some(256),
                    ..Limits::default()
                },
                Limits {
                    no_blit: true,
                    ..Limits::default()
                },
            ];
            let mut pictures = Vec::new();
            for limits in limits {
                let mut renderer = VoodooGl::with_limits(gl, glsl, 1, 1, 1, limits).unwrap();
                assert!(renderer.banshee_problem().is_none(), "{name}: {limits:?}");
                assert_eq!(renderer.gpu_2d_problem().is_some(), limits.no_blit);
                renderer.run(gl, recording.clone());
                // Something drawn over the picture (a message) goes on top.
                let base = Frame::new(w as u32, h as u32);
                // So does a black pixel of Windows' cursor, though `base`,
                // which doesn't have the card's picture, is black there.
                let mut screen = base.clone();
                screen.rgba[..3].copy_from_slice(&[1, 2, 3]);
                screen.cursor_pixels = vec![(h / 2 * w + w / 2) as u32];
                let (_, size) = renderer.composite(gl, &screen, &base, 0..h).unwrap();
                assert_eq!(size, (w as u32, h as u32));
                let mut composed = vec![0; w * h * 4];
                // SAFETY: the context and framebuffer belong to this thread.
                unsafe {
                    let fbo = renderer.composite.as_ref().unwrap().0.fbo;
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                    gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                    let pixels = glow::PixelPackData::Slice(Some(&mut composed));
                    let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                    gl.read_pixels(0, 0, w as i32, h as i32, format, kind, pixels);
                    assert_eq!(gl.get_error(), glow::NO_ERROR);
                }
                renderer.destroy(gl);
                pictures.push((limits, composed));
            }
            v.set_software_picture(true);
            v.prepare_display();
            let mut reference = vec![0; w * h * 4];
            v.render(&mut reference, w);
            reference[..3].copy_from_slice(&[1, 2, 3]);
            reference[(h / 2 * w + w / 2) * 4..][..3].fill(0);
            for (limits, composed) in pictures {
                let bad: Vec<usize> = (0..w * h)
                    .filter(|&i| composed[i * 4..i * 4 + 3] != reference[i * 4..i * 4 + 3])
                    .collect();
                if let Some(&i) = bad.first() {
                    panic!(
                        "{name}, {limits:?}: {} pixels differ, the first at ({}, {}): {:?} composed, {:?} in software",
                        bad.len(),
                        i % w,
                        i / w,
                        &composed[i * 4..i * 4 + 3],
                        &reference[i * 4..i * 4 + 3],
                    );
                }
            }
        }
    }

    /// 16 MB is one layer of 4096 rows of 4096 bytes where OpenGL allows
    /// textures that big, and narrower rows in several layers where it
    /// doesn't; the layers take rows in order.
    #[test]
    fn memory_layout_fits_the_texture_limits() {
        use super::MemoryLayout;
        let mb16 = 16 << 20;
        let layout = |most, layers| MemoryLayout::new(mb16, most, layers).unwrap();
        for (most, width, rows, layers) in [
            (16384, 4096, 4096, 1),
            (4096, 4096, 4096, 1),
            (3000, 2048, 2048, 4),
            (1024, 1024, 1024, 16),
            (256, 256, 256, 256),
        ] {
            let l = layout(most, 2048);
            assert_eq!((l.width(), l.layer_rows(), l.layers), (width, rows, layers), "{most}");
            assert_eq!(l.width() * l.rows(), mb16);
        }
        assert!(MemoryLayout::new(mb16, 1024, 8).is_err());
        // A small memory takes one layer of as many rows as it needs.
        let small = MemoryLayout::new(4096, 1024, 8).unwrap();
        assert_eq!((small.width(), small.layer_rows(), small.layers), (1024, 4, 1));

        let l = layout(1024, 2048);
        let spans: Vec<_> = l.spans(1000, 3100).collect();
        assert_eq!(spans, [(0, 1000, 1024), (1, 0, 1024), (2, 0, 1024), (3, 0, 28)]);
        assert_eq!(l.spans(5, 5).count(), 0);
        assert_eq!(l.spans(16380, 20000).collect::<Vec<_>>(), [(15, 1020, 1024)]);
    }

    #[test]
    fn unfiltered_blends_mip_levels_only_with_supported_anisotropy() {
        for mode in [0, 2, 4, 6] {
            for anisotropy in [None, Some(1.0)] {
                assert_eq!(sampling_filters(mode, true, anisotropy), (glow::NEAREST_MIPMAP_NEAREST, glow::NEAREST));
            }
            for anisotropy in [2.0, 4.0, 8.0, 16.0] {
                assert_eq!(sampling_filters(mode, true, Some(anisotropy)), (glow::NEAREST_MIPMAP_LINEAR, glow::NEAREST));
            }
        }
    }

    #[test]
    fn default_sampling_keeps_the_games_filters() {
        for anisotropy in [None, Some(1.0), Some(16.0)] {
            for (mode, min, mag) in [
                (0, glow::NEAREST_MIPMAP_NEAREST, glow::NEAREST),
                (2, glow::LINEAR_MIPMAP_NEAREST, glow::NEAREST),
                (4, glow::NEAREST_MIPMAP_NEAREST, glow::LINEAR),
                (6, glow::LINEAR_MIPMAP_NEAREST, glow::LINEAR),
            ] {
                assert_eq!(sampling_filters(mode, false, anisotropy), (min, mag));
            }
        }
    }

    /// Vertices at the corners `[x, y, x, y, x, y]` of each triangle.
    fn triangles(corners: &[[f32; 6]]) -> Vec<Vertex> {
        let vertex = |p: &[f32]| Vertex {
            pos: [p[0], p[1]],
            ..Default::default()
        };
        corners
            .iter()
            .flat_map(|t| t.chunks(2).map(vertex))
            .collect()
    }

    /// `Unread::blend`'s runs of `corners` drawn into buffer 0 as the
    /// first draw after a barrier or copy of all of it.
    fn runs(corners: &[[f32; 6]]) -> Vec<(usize, usize, Option<Catch>)> {
        let mut unread = Unread { seen: Some(0), ..Default::default() };
        unread.blend(0, &triangles(corners))
    }

    #[test]
    fn blended_triangles_run_until_one_overlaps() {
        // A quad's two halves share an edge, whose pixels go to one of
        // them, and so do triangles whose boxes overlap but an edge keeps
        // apart, and those with no area: one run.
        for pair in [
            [
                [0.0, 0.0, 8.0, 0.0, 0.0, 8.0],
                [8.0, 0.0, 8.0, 8.0, 0.0, 8.0],
            ],
            [
                [0.0, 0.0, 10.0, 0.0, 0.0, 10.0],
                [10.0, 10.0, 10.0, 2.0, 2.0, 10.0],
            ],
            [
                [0.0, 0.0, 8.0, 8.0, 4.0, 4.0],
                [0.0, 8.0, 8.0, 0.0, 8.0, 8.0],
            ],
        ] {
            assert_eq!(runs(&pair), [(0, 6, None)], "{pair:?}");
        }
        // The second goes over the first, so it starts a run after a
        // catch-up with the first's pixels; the third goes over the first
        // only, which the reads have seen since.
        let over = [
            [0.0, 0.0, 8.0, 0.0, 0.0, 8.0],
            [1.0, 1.0, 6.0, 1.0, 1.0, 6.0],
            [0.0, 0.0, 2.0, 0.0, 0.0, 2.0],
        ];
        let first = Some(Catch::Bounds([0.0, 0.0, 8.0, 8.0]));
        assert_eq!(runs(&over), [(0, 3, None), (3, 6, first)]);
        // The second's first vertex is inside the first, by less than f32
        // tells from its edge: they overlap.
        let tip = [
            [159.125, 220.25, 675.3125, 420.0625, 675.3125, 220.25],
            [671.4375, 418.5625, 600.0, 500.0, 700.0, 500.0],
        ];
        let first = Some(Catch::Bounds([159.125, 220.25, 675.3125, 420.0625]));
        assert_eq!(runs(&tip), [(0, 3, None), (3, 3, first)]);
    }

    #[test]
    fn blended_triangle_runs_have_a_limit() {
        // 100 triangles side by side, none over another.
        let row: Vec<[f32; 6]> = (0..100)
            .map(|i| {
                let x = 2.0 * i as f32;
                [x, 0.0, x + 1.0, 0.0, x, 1.0]
            })
            .collect();
        let (first, rest) = (3 * RUN_TRIANGLES, 3 * (100 - RUN_TRIANGLES));
        let all = Catch::Bounds([0.0, 0.0, 2.0 * RUN_TRIANGLES as f32 - 1.0, 1.0]);
        assert_eq!(runs(&row), [(0, first, None), (first, rest, Some(all))]);
    }

    #[test]
    fn blended_draws_share_a_barrier_until_one_goes_over_another() {
        let left = triangles(&[[0.0, 0.0, 8.0, 0.0, 0.0, 8.0]]);
        let right = triangles(&[[20.0, 0.0, 28.0, 0.0, 20.0, 8.0]]);
        let over_left = triangles(&[[1.0, 1.0, 6.0, 1.0, 1.0, 6.0]]);
        let mut unread = Unread::default();
        // The first draw of a recording catches up with the whole buffer;
        // a later one that goes over none of the pixels drawn since
        // doesn't, whether those were blended or not.
        assert_eq!(unread.blend(0, &left), [(0, 3, Some(Catch::All))]);
        unread.draw(0, &right);
        let catch = Some(Catch::Bounds([0.0, 0.0, 28.0, 8.0]));
        assert_eq!(unread.blend(0, &over_left), [(0, 3, catch)]);
        // Another buffer's draws leave this one's reads as they are, but
        // reads of another buffer catch up with all of it.
        unread.draw(1, &over_left);
        assert_eq!(unread.blend(0, &right), [(0, 3, None)]);
        assert_eq!(unread.blend(1, &right), [(0, 3, Some(Catch::All))]);
        // After pixels drawn otherwise (fills, frame buffer writes), the
        // next blended draw catches up with all of the buffer.
        unread.forget();
        assert_eq!(unread.blend(1, &left), [(0, 3, Some(Catch::All))]);
        // More unblended triangles than it follows: the same.
        let many: Vec<[f32; 6]> = (0..=RUN_TRIANGLES)
            .map(|i| {
                let x = 100.0 + 2.0 * i as f32;
                [x, 0.0, x + 1.0, 0.0, x, 1.0]
            })
            .collect();
        unread.draw(1, &triangles(&many));
        assert_eq!(unread.blend(1, &right), [(0, 3, Some(Catch::All))]);
    }

    #[test]
    fn blended_triangles_copy_the_pixels_they_cover() {
        let bounds = [1.5, 2.25, 10.2, 20.0];
        assert_eq!(buffer_rect(bounds, 1, (30, 30)), [1, 2, 11, 20]);
        assert_eq!(buffer_rect(bounds, 2, (30, 30)), [2, 4, 22, 30]);
        let off = [-4.0, -2.0, -1.0, -1.0];
        assert_eq!(buffer_rect(off, 1, (30, 30)), [0, 0, 0, 0]);
    }

    /// A hidden window's desktop OpenGL 3.3 context, current on this
    /// thread, with the window and SDL that keep it.
    pub(crate) struct TestContext {
        pub gl: glow::Context,
        /// The dialect its shaders are in.
        glsl: super::Glsl,
        barrier: Option<super::TextureBarrier>,
        _context: sdl3::video::GLContext,
        _window: sdl3::video::Window,
        _video: sdl3::VideoSubsystem,
        _sdl: sdl3::Sdl,
    }

    /// glow's loader: the address of OpenGL's function `name` in the
    /// current context, or null.
    fn proc_address(video: &sdl3::VideoSubsystem, name: &str) -> *const std::ffi::c_void {
        video.gl_get_proc_address(name).map_or(std::ptr::null(), |f| f as *const _)
    }

    pub(crate) fn test_context(title: &str) -> TestContext {
        test_context_of(title, (sdl3::video::GLProfile::Core, 3, 3))
    }

    /// `test_context` with OpenGL ES 3.0, from a driver for OpenGL ES
    /// (`libEGL` and `libGLESv2`, on Windows ANGLE's beside the test
    /// program) where there is one.
    pub(crate) fn test_context_es(title: &str) -> TestContext {
        sdl3::hint::set("SDL_OPENGL_ES_DRIVER", "1");
        test_context_of(title, (sdl3::video::GLProfile::GLES, 3, 0))
    }

    /// `test_context`, or with `VOODOO_TEST_GLES` set `test_context_es`,
    /// for the tests of what the renderer does another way there.
    fn test_context_either(title: &str) -> TestContext {
        match std::env::var_os("VOODOO_TEST_GLES") {
            Some(_) => test_context_es(title),
            None => test_context(title),
        }
    }

    fn test_context_of(
        title: &str,
        (profile, major, minor): (sdl3::video::GLProfile, u8, u8),
    ) -> TestContext {
        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        let attrs = video.gl_attr();
        attrs.set_context_profile(profile);
        attrs.set_context_version(major, minor);
        let window = video.window(title, 8, 8).opengl().hidden().build().unwrap();
        let context = window.gl_create_context().unwrap();
        // SAFETY: this thread owns the current SDL OpenGL context.
        let gl = unsafe { glow::Context::from_loader_function(|s| proc_address(&video, s)) };
        // SAFETY: as above.
        let barrier = unsafe { super::TextureBarrier::load(&gl, |s| proc_address(&video, s)) };
        let glsl = match profile {
            sdl3::video::GLProfile::GLES => super::Glsl::Es300,
            _ => super::Glsl::Gl150,
        };
        TestContext {
            gl,
            glsl,
            barrier,
            _context: context,
            _window: window,
            _video: video,
            _sdl: sdl,
        }
    }

    const BASE: usize = 0xD000_0000;

    fn w(bus: &mut crate::bus::Bus, reg: u32, value: u32) {
        bus.write_32(BASE + reg as usize, value);
    }

    /// A Voodoo Graphics set up as Glide sets it for 640x480, with the Y
    /// origin at row 479, recording for OpenGL.
    fn dither_card() -> crate::bus::Bus {
        let mut bus = crate::bus::Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(1000);
        bus.configure_voodoo(Some(crate::voodoo::Board::Standard));
        let cfg = |bus: &mut crate::bus::Bus, reg: u32, value: u32| {
            bus.io_write_wide(0xCF8, 0x8000_0000 | reg, 4);
            bus.io_write_wide(0xCFC, value, 4);
        };
        cfg(&mut bus, 0x40, 1);
        // fbiInit1 to 3: 640 pixel rows, the second buffer after 150
        // pages, the Y origin. Then the timing, and the output on.
        w(&mut bus, 0x214, 10 << 4);
        w(&mut bus, 0x218, 150 << 11);
        w(&mut bus, 0x21C, 479 << 22);
        w(&mut bus, 0x208, 2 << 16 | 40);
        w(&mut bus, 0x220, ((800 - 96 - 2) << 16) | (96 - 1));
        w(&mut bus, 0x224, (525 - 2) << 16 | 2);
        w(&mut bus, 0x20C, 479 << 16 | 639);
        cfg(&mut bus, 0xC0, 0);
        w(&mut bus, 0x210, 1);
        cfg(&mut bus, 0x40, 0);
        // The clip rectangle: the screen.
        w(&mut bus, 0x118, 640);
        w(&mut bus, 0x11C, 480);
        bus.voodoo.as_mut().unwrap().set_mirror(true);
        bus
    }

    /// Draw with fbzMode's `fbz` bits and the colour writes: a fastfill of
    /// the screen with a colour between 5-6-5 steps, then two triangles
    /// making a rectangle of 256 by 64 pixels at (64, 32). With `ramp`,
    /// its red rises and its green falls by 1 a pixel across and its blue
    /// rises by 4 a row; without, it is one colour between steps.
    fn draw_scene(bus: &mut crate::bus::Bus, fbz: u32, ramp: bool) {
        w(bus, 0x110, (1 << 9) | fbz);
        w(bus, 0x148, 0x0084_4A6B);
        w(bus, 0x124, 0);
        w(bus, 0x104, 0);
        let (x0, y0, x1, y1) = (64, 32, 320, 96);
        for verts in [
            [(x0, y0), (x1, y0), (x0, y1)],
            [(x1, y0), (x1, y1), (x0, y1)],
        ] {
            let (ax, ay) = verts[0];
            let (dx, dy) = if ramp { (ax - x0, ay - y0) } else { (0, 0) };
            // 12.12, half way between two values, so that both renderers
            // take the same integer part.
            let start = |v: i32| ((v << 12) | 0x800) as u32;
            let (r, g, b) = if ramp {
                (dx, 255 - dx, 4 * dy)
            } else {
                (123, 61, 149)
            };
            for (reg, v) in [(0x020, r), (0x024, g), (0x028, b), (0x030, 255)] {
                w(bus, reg, start(v));
            }
            let slopes = if ramp {
                [1, -1, 0, 0, 0, 0, 4, 0]
            } else {
                [0; 8]
            };
            for (reg, v) in [0x040, 0x044, 0x048, 0x050, 0x060, 0x064, 0x068, 0x070]
                .into_iter()
                .zip(slopes)
            {
                w(bus, reg, (v << 12) as u32);
            }
            for (i, (x, y)) in verts.into_iter().enumerate() {
                w(bus, 0x008 + 8 * i as u32, (x * 16) as u32);
                w(bus, 0x00C + 8 * i as u32, (y * 16) as u32);
            }
            w(bus, 0x080, 0);
        }
    }

    /// A 5-6-5 pixel widened as the card's picture widens it.
    fn widen(v: u16) -> [u8; 3] {
        let (r, g, b) = ((v >> 11) as u8, (v >> 5 & 0x3F) as u8, (v & 0x1F) as u8);
        [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
    }

    /// The software rasterizer's picture on `dither_card`, through frame
    /// buffer reads of the front buffer, which see everything drawn.
    fn software_picture(bus: &mut crate::bus::Bus) -> Vec<u16> {
        w(bus, 0x114, 0);
        let mut software = Vec::with_capacity(640 * 480);
        for y in 0..480 {
            for x in (0..640).step_by(2) {
                let pair = bus.read_32(BASE + 0x40_0000 + y * 2048 + x * 2);
                software.extend([pair as u16, (pair >> 16) as u16]);
            }
        }
        software
    }

    /// What the software rasterizer and OpenGL at `scale` (with dithering
    /// `on`) draw of what `draw` draws on `dither_card`: the card's
    /// 640x480 pixels, and the buffer's RGB, rows from the top.
    fn both_pictures(
        gl: &glow::Context,
        draw: impl FnOnce(&mut crate::bus::Bus),
        on: bool,
        scale: u32,
    ) -> (Vec<u16>, Vec<[u8; 3]>) {
        both_pictures_with(gl, draw, on, scale, None, 1)
    }

    /// `both_pictures`, with OpenGL blending as the card does through
    /// `barrier`, or with None through a copy, and `samples` a pixel,
    /// resolved before they are read.
    fn both_pictures_with(
        gl: &glow::Context,
        draw: impl FnOnce(&mut crate::bus::Bus),
        on: bool,
        scale: u32,
        barrier: Option<super::TextureBarrier>,
        samples: u32,
    ) -> (Vec<u16>, Vec<[u8; 3]>) {
        use super::*;
        let mut bus = dither_card();
        let card = bus.voodoo.as_mut().unwrap();
        let resync = card.take_mirror().unwrap();
        draw(&mut bus);
        let card = bus.voodoo.as_mut().unwrap();
        let recording = card.take_mirror().unwrap();
        let software = software_picture(&mut bus);
        let glsl = match gl.version().is_embedded {
            true => Glsl::Es300,
            false => Glsl::Gl150,
        };
        let mut renderer = VoodooGl::new(gl, glsl, scale, samples, 1).unwrap();
        renderer.set_dither(on);
        renderer.set_texture_barrier(barrier);
        renderer.run(gl, resync);
        renderer.run(gl, recording);
        let (w, h) = renderer.scaled();
        renderer.targets[&0].resolve(gl, (w, h));
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // SAFETY: the context and framebuffer belong to this thread.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(renderer.targets[&0].fbo));
            let pixels = glow::PixelPackData::Slice(Some(&mut rgba));
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            assert_eq!(gl.get_error(), glow::NO_ERROR);
        }
        renderer.destroy(gl);
        (
            software,
            rgba.as_chunks::<4>()
                .0
                .iter()
                .map(|&[r, g, b, _]| [r, g, b])
                .collect(),
        )
    }

    /// The pixels where `opengl` at `scale` isn't the card's `software`
    /// picture widened, as (x, y, card's, OpenGL's), and how many.
    fn differences(software: &[u16], opengl: &[[u8; 3]], scale: usize) -> (usize, Vec<String>) {
        let mut bad = Vec::new();
        for (i, &v) in software.iter().enumerate() {
            let (x, y) = (i % 640, i / 640);
            for (sx, sy) in (0..scale).flat_map(|sy| (0..scale).map(move |sx| (sx, sy))) {
                let got = opengl[(y * scale + sy) * 640 * scale + x * scale + sx];
                if got != widen(v) {
                    bad.push(format!("({x}, {y}) {:?} {:?}", widen(v), got));
                }
            }
        }
        (bad.len(), bad.into_iter().take(8).collect())
    }

    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn dithering_matches_the_software_rasterizer() {
        let t = test_context("Dither");
        let gl = &t.gl;
        let (dither, dither2, y_origin) = (1 << 8, 1 << 11, 1 << 17);
        // At 1x, the ramp's every value at every place in the matrices is
        // the card's, for the 4x4 and 2x2 matrices and both Y origins.
        for (fbz, what) in [
            (dither, "4x4"),
            (dither | y_origin, "4x4, Y origin at the bottom"),
            (dither | dither2, "2x2"),
            (dither | dither2 | y_origin, "2x2, Y origin at the bottom"),
        ] {
            let (software, opengl) = both_pictures(gl, |bus| draw_scene(bus, fbz, true), true, 1);
            assert_eq!(differences(&software, &opengl, 1), (0, vec![]), "{what}");
        }
        // Above 1x a card pixel's dither covers a block of the buffer's.
        for fbz in [dither, dither | dither2 | y_origin] {
            let (software, opengl) = both_pictures(gl, |bus| draw_scene(bus, fbz, false), true, 2);
            assert_eq!(
                differences(&software, &opengl, 2),
                (0, vec![]),
                "2x, fbzMode {fbz:X}h"
            );
        }

        // A game that doesn't dither keeps 8 bits a colour, which the
        // card's 5-6-5 pixels are the top bits of.
        let (plain, opengl) = both_pictures(gl, |bus| draw_scene(bus, 0, true), true, 1);
        let truncated =
            |&[r, g, b]: &[u8; 3]| (r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3;
        assert!(opengl.iter().map(truncated).eq(plain.iter().copied()));
        assert!(
            differences(&plain, &opengl, 1).0 > 10_000,
            "8 bits, not 5-6-5"
        );
        // With voodoo_dither off, so does a game that dithers.
        let (dithered, undithered) =
            both_pictures(gl, |bus| draw_scene(bus, dither, true), false, 1);
        assert!(undithered == opengl);
        assert_ne!(dithered, plain);
    }

    /// Over `draw_scene`'s dithered rectangle (with `ramp`, its ramp),
    /// blend a rectangle of one colour with `alpha` (source alpha over its
    /// inverse) and fbzMode's `fbz` bits: two triangles of 128 by 32
    /// pixels at (96, 48), and two more over their right half, which blend
    /// with them. `between` says what goes between the two pairs.
    fn draw_blended(
        bus: &mut crate::bus::Bus,
        fbz: u32,
        alpha: i32,
        ramp: bool,
        between: Between,
    ) {
        draw_scene(bus, 1 << 8, ramp);
        w(bus, 0x110, (1 << 9) | fbz);
        let blend = (1 << 4) | (1 << 8) | (5 << 12);
        w(bus, 0x10C, blend);
        let colour = [201, 37, 90, alpha];
        match between {
            Between::Nothing => rectangle(bus, (96, 224), colour),
            Between::Color0 => {
                rectangle(bus, (96, 224), colour);
                w(bus, 0x144, 160);
            }
            Between::Opaque => {
                rectangle(bus, (96, 160), colour);
                w(bus, 0x10C, 0);
                rectangle(bus, (160, 224), [30, 180, 60, 255]);
                w(bus, 0x10C, blend);
            }
        }
        rectangle(bus, (160, 224), colour);
        w(bus, 0x10C, 0);
    }

    /// What `draw_blended` does between its two pairs of triangles.
    #[derive(Clone, Copy, Debug)]
    enum Between {
        /// Nothing: the four triangles are one draw.
        Nothing,
        /// Change color0, which they don't use, so each pair is a draw
        /// of its own.
        Color0,
        /// Draw the first pair over the left half only, then the second
        /// pair's rectangle in another colour without blending: the
        /// second pair goes over none of the first pair's pixels, only
        /// over those of a draw that didn't read the buffer.
        Opaque,
    }

    /// Two triangles from `x0` to `x1` and from row 48 to 80, of one
    /// colour (red, green, blue and alpha).
    fn rectangle(bus: &mut crate::bus::Bus, (x0, x1): (i32, i32), colour: [i32; 4]) {
        let (y0, y1) = (48, 80);
        triangle(bus, [(x0, y0), (x1, y0), (x0, y1)], colour);
        triangle(bus, [(x1, y0), (x1, y1), (x0, y1)], colour);
    }

    /// A triangle with corners `verts` of one colour (red, green, blue and
    /// alpha).
    fn triangle(bus: &mut crate::bus::Bus, verts: [(i32, i32); 3], [r, g, b, a]: [i32; 4]) {
        let start = |v: i32| ((v << 12) | 0x800) as u32;
        for (reg, v) in [(0x020, r), (0x024, g), (0x028, b), (0x030, a)] {
            w(bus, reg, start(v));
        }
        for reg in [0x040, 0x044, 0x048, 0x050, 0x060, 0x064, 0x068, 0x070] {
            w(bus, reg, 0);
        }
        for (i, (x, y)) in verts.into_iter().enumerate() {
            w(bus, 0x008 + 8 * i as u32, (x * 16) as u32);
            w(bus, 0x00C + 8 * i as u32, (y * 16) as u32);
        }
        w(bus, 0x080, 0);
    }

    /// A triangle of one colour with its corners in sixteenths of a pixel.
    fn fine_triangle(bus: &mut crate::bus::Bus, corners: [(i32, i32); 3]) {
        fine_triangle_alpha(bus, corners, 255);
    }

    /// `fine_triangle` with alpha `alpha`.
    fn fine_triangle_alpha(bus: &mut crate::bus::Bus, corners: [(i32, i32); 3], alpha: u32) {
        for (reg, v) in [(0x020, 123), (0x024, 61), (0x028, 149), (0x030, alpha)] {
            w(bus, reg, (v << 12) | 0x800);
        }
        for reg in [0x040, 0x044, 0x048, 0x050, 0x060, 0x064, 0x068, 0x070] {
            w(bus, reg, 0);
        }
        for (i, (x, y)) in corners.into_iter().enumerate() {
            w(bus, 0x008 + 8 * i as u32, x as u32);
            w(bus, 0x00C + 8 * i as u32, y as u32);
        }
        w(bus, 0x080, 0);
    }

    /// Glide's points are whole pixels at every scale and with samples,
    /// opaque and blended, wherever the Y origin is and in whatever order
    /// their corners come. Jane's F-15 draws its cockpit's text with them.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn glides_points_are_whole_pixels() {
        let t = test_context_either("Points");
        let orders = [[0, 1, 2], [2, 1, 0], [1, 2, 0]];
        for (scale, samples) in [(1, 1), (2, 1), (3, 1), (4, 1), (1, 4), (2, 4)] {
            for y_origin in [0, 1 << 17] {
                let draw = |bus: &mut crate::bus::Bus| {
                    draw_scene(bus, 1 << 8 | y_origin, false);
                    for (row, blend) in [(100, 0), (110, (1 << 4) | (1 << 8) | (5 << 12))] {
                        w(bus, 0x10C, blend);
                        // The first and last pixels, two pairs side by side,
                        // and one of each pair again over itself.
                        for (n, x) in [0, 5, 6, 90, 91, 639, 5, 91].into_iter().enumerate() {
                            let (x, y) = (x * 16 + 8, row * 16 + 8);
                            let corners = [(x, y), (x + 8, y), (x + 8, y + 8)];
                            let order = orders[n % 3].map(|i| corners[i]);
                            fine_triangle_alpha(bus, order, 96);
                        }
                    }
                    w(bus, 0x10C, 0);
                };
                let (software, opengl) =
                    both_pictures_with(&t.gl, draw, true, scale, None, samples);
                assert_eq!(
                    differences(&software, &opengl, scale as usize),
                    (0, vec![]),
                    "{scale}x, {samples} samples, Y origin {y_origin:x}"
                );
            }
        }
    }

    /// Only Glide's points get a square of the whole pixel, with the
    /// centre's values, in whatever order their corners come; the triangles
    /// around them stay as they are.
    #[test]
    fn only_glides_points_become_squares() {
        use super::fill_points;
        use crate::voodoo::mirror::Vertex;
        let v = |x: f32, y: f32| Vertex {
            pos: [x, y],
            color: [x * 2.0, y * 3.0, 0.0, 255.0],
            ..Vertex::default()
        };
        let mut state = outer_pixel_state(None);
        let point = [v(7.5, 9.5), v(8.0, 9.5), v(8.0, 10.0)];
        let upwards = [v(7.5, 9.5), v(8.0, 9.5), v(8.0, 9.0)];
        let others = [
            // As large as a point, a sixteenth off the centre.
            [v(7.5625, 9.5), v(8.0625, 9.5), v(8.0625, 10.0)],
            // On the centre, the card's rule leaves it out, or it is
            // another size.
            [v(7.5, 9.5), v(7.0, 9.5), v(7.0, 10.0)],
            [v(7.5, 9.5), v(8.5, 9.5), v(8.5, 10.5)],
            [v(7.5, 9.5), v(7.5, 9.5), v(7.5, 9.5)],
        ];
        // The pixel's two halves, on either side of a diagonal.
        let square = [
            [7.0, 9.0],
            [8.0, 9.0],
            [7.0, 10.0],
            [7.0, 10.0],
            [8.0, 9.0],
            [8.0, 10.0],
        ];
        // The Voodoo Graphics' Glide sends them in the first order, the
        // Voodoo2's and Voodoo3's in the last.
        let orders = [
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [0, 2, 1],
            [1, 0, 2],
            [2, 1, 0],
        ];
        for (flipped, point, not) in [(false, point, upwards), (true, upwards, point)] {
            state.fbz_mode = if flipped { 1 << 17 } else { 0 };
            for order in orders {
                let sent = order.map(|i| point[i]);
                for other in others.iter().chain([&not]) {
                    let drawn = [*other, sent, *other].concat();
                    let filled = fill_points(&drawn, &state);
                    assert_eq!(filled.len(), 12, "{order:?} {other:?}");
                    assert_eq!((&filled[..3], &filled[9..]), (&other[..], &other[..]));
                    for (v, pos) in filled[3..9].iter().zip(square) {
                        assert_eq!((v.pos, v.color), (pos, point[0].color), "{order:?}");
                    }
                    assert_eq!(fill_points(other, &state)[..], *other);
                }
            }
        }
    }

    /// A shape of the whole screen, from `start` sixteenths past its first
    /// corner to `end` sixteenths past its last one. Direct3D's goes from 8,
    /// the middle of the first pixel, or a little less, to 8, the middle of
    /// the one after the last.
    fn whole_screen(bus: &mut crate::bus::Bus, start: i32, end: i32) {
        let (x0, y0, x1, y1) = (start, start, 640 * 16 + end, 480 * 16 + end);
        fine_triangle(bus, [(x0, y0), (x1, y0), (x0, y1)]);
        fine_triangle(bus, [(x1, y0), (x1, y1), (x0, y1)]);
    }

    /// A triangle with an edge on the first pixels' centres, or a little
    /// before them, gets a strip from there to the clip rectangle's edge,
    /// with the values at the centres. The triangles stay, and one that only
    /// touches the centres gets none. One that ends at the centres, of which
    /// the card draws nothing, is left out.
    #[test]
    fn strips_fill_the_first_pixels_before_their_centres() {
        use super::fill_outer_pixels;
        use crate::voodoo::mirror::Vertex;
        let vertex = |x: f32, y: f32| Vertex {
            pos: [x, y],
            color: [x * 2.0, y * 3.0, 0.0, 255.0],
            ..Vertex::default()
        };
        // Twice the area the triangles cover, and each one's vertices.
        let area = |vertices: &[Vertex]| -> f32 {
            let one = |[a, b, c]: &[Vertex; 3]| {
                let d = |v: &Vertex| [v.pos[0] - a.pos[0], v.pos[1] - a.pos[1]];
                let (b, c) = (d(b), d(c));
                (b[0] * c[1] - b[1] * c[0]).abs()
            };
            vertices.as_chunks::<3>().0.iter().map(one).sum()
        };
        let mut state = outer_pixel_state(None);
        for clip in [None, Some([100, 640, 50, 480])] {
            state.clip = clip;
            let (l, t) = clip.map_or((0.0, 0.0), |[l, _, t, _]| (l as f32, t as f32));
            let v = |x: f32, y: f32| vertex(l + x, t + y);
            // The square's halves have the column and the row.
            let square = [
                [v(0.5, 0.5), v(20.5, 0.5), v(20.5, 10.5)],
                [v(0.5, 0.5), v(20.5, 10.5), v(0.5, 10.5)],
            ]
            .concat();
            let filled = fill_outer_pixels(&square, &state);
            assert_eq!(filled[..3], square[..3]);
            assert_eq!(area(&filled), 2.0 * 20.5 * 10.5, "{clip:?}");
            assert!(filled.iter().all(|v| v.pos[0] >= l && v.pos[1] >= t));
            // The strip's values are the ones at the centres.
            for v in filled.iter().filter(|v| v.pos[0] == l) {
                assert_eq!(v.color[0], (l + 0.5) * 2.0, "{v:?}");
            }
            for v in filled.iter().filter(|v| v.pos[1] == t) {
                assert_eq!(v.color[1], (t + 0.5) * 3.0, "{v:?}");
            }
            // A game's edge that isn't quite at 0 at one end: the strip
            // is as wide as the edge is far in, 7 and 8 sixteenths, over 8
            // rows, and has the centres' values all the same.
            let uneven = [v(0.4375, 1.0), v(0.5, 9.0), v(20.5, 9.0)];
            let filled = fill_outer_pixels(&uneven, &state);
            assert_eq!(filled[..3], uneven);
            assert_eq!(area(&filled), area(&uneven) + 7.5, "{clip:?}");
            for v in &filled[3..] {
                assert_eq!(v.color[0], (l + 0.5) * 2.0, "{v:?}");
            }
            // One corner there, on either side, or an edge on the clip
            // rectangle's.
            for other in [
                [v(0.5, 5.0), v(20.5, 0.75), v(20.5, 10.5)],
                [v(0.5, 5.0), v(-3.0, 1.0), v(-3.0, 9.0)],
                [v(0.0, 1.0), v(0.0, 9.0), v(20.5, 9.0)],
            ] {
                assert_eq!(fill_outer_pixels(&other, &state)[..], other, "{clip:?}");
            }
            // A shape from outside that ends there.
            for before in [
                [v(0.5, 1.0), v(0.5, 9.0), v(-3.0, 9.0)],
                [v(9.0, 0.5), v(1.0, 0.5), v(9.0, -3.0)],
            ] {
                assert!(fill_outer_pixels(&before, &state).is_empty(), "{clip:?}");
            }
        }
        // With the Y origin at the bottom the row isn't the card's, unless
        // the edge is before the centres.
        state.clip = None;
        state.fbz_mode |= 1 << 17;
        let row = |y: f32| [vertex(0.5, y), vertex(20.5, y), vertex(9.0, 10.5)];
        assert_eq!(fill_outer_pixels(&row(0.5), &state)[..], row(0.5));
        assert_eq!(fill_outer_pixels(&row(0.4375), &state).len(), 9);
    }

    /// The same on the right and the bottom, where the edge is past the
    /// centres: a strip goes on to the clip rectangle's edge, and one to
    /// the corner. An edge on the centres gets none, as the card doesn't
    /// draw those pixels, and nor does one of a shape that starts there.
    #[test]
    fn strips_fill_the_last_pixels_past_their_centres() {
        use super::fill_outer_pixels;
        use crate::voodoo::mirror::Vertex;
        let v = |x: f32, y: f32| Vertex {
            pos: [x, y],
            color: [x * 2.0, y * 3.0, 0.0, 255.0],
            ..Vertex::default()
        };
        let mut state = outer_pixel_state(None);
        let square = [
            [v(0.0, 0.0), v(639.75, 0.0), v(639.75, 479.75)],
            [v(0.0, 0.0), v(639.75, 479.75), v(0.0, 479.75)],
        ]
        .concat();
        // Without a clip rectangle, no side is known there.
        assert_eq!(fill_outer_pixels(&square, &state)[..], square);
        state.clip = Some([0, 640, 0, 480]);
        let filled = fill_outer_pixels(&square, &state);
        // The square, two strips and the corner, two triangles each.
        assert_eq!(filled.len(), 4 * 6);
        let covers = |x: f32, y: f32| {
            let inside = |[a, b, c]: &[Vertex; 3]| {
                let side = |a: &Vertex, b: &Vertex| {
                    (b.pos[0] - a.pos[0]) * (y - a.pos[1]) - (b.pos[1] - a.pos[1]) * (x - a.pos[0])
                };
                let sides = [side(a, b), side(b, c), side(c, a)];
                sides.iter().all(|s| *s > 0.0) || sides.iter().all(|s| *s < 0.0)
            };
            filled
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| inside(t))
                .count()
        };
        for (x, y) in [(639.875, 100.0), (100.0, 479.875), (639.9, 479.8)] {
            assert_eq!(covers(x, y), 1, "{x}, {y}");
        }
        for v in &filled[6..] {
            assert!(v.pos[0] <= 640.0 && v.pos[1] <= 480.0, "{v:?}");
            if v.pos[0] == 640.0 {
                assert_eq!(v.color[0], 639.5 * 2.0, "{v:?}");
            }
            if v.pos[1] == 480.0 {
                assert_eq!(v.color[1], 479.5 * 3.0, "{v:?}");
            }
        }
        for other in [
            [v(9.0, 1.0), v(639.5, 1.0), v(639.5, 9.0)],
            [v(9.0, 1.0), v(639.75, 1.0), v(9.0, 9.0)],
            [v(9.0, 1.0), v(640.0, 1.0), v(640.0, 9.0)],
        ] {
            assert_eq!(fill_outer_pixels(&other, &state)[..], other);
        }
        // The part of a shape past the right edge, which meets the square,
        // also where the edge is slanted.
        for past in [
            [v(639.75, 1.0), v(700.0, 1.0), v(639.75, 9.0)],
            [v(639.6875, 1.0), v(700.0, 5.0), v(639.75, 9.0)],
        ] {
            assert!(fill_outer_pixels(&past, &state).is_empty());
        }
        // Past the right edge, with an edge at the top alone: it stays.
        let corner = [v(639.75, 0.5), v(700.0, 0.5), v(700.0, 60.0)];
        assert_eq!(fill_outer_pixels(&corner, &state)[..3], corner);
        // Two that share a slanted edge and both come from inside: the one
        // on its inner side has the strip.
        let (a, b) = (v(639.625, 100.0), v(639.875, 101.0));
        assert_eq!(fill_outer_pixels(&[a, b, v(620.0, 150.0)], &state).len(), 9);
        assert_eq!(fill_outer_pixels(&[a, b, v(639.5, 90.0)], &state).len(), 3);
        // No strip and no corner without an area, and none of a thin
        // triangle's values far past its corners' own.
        let last = v(639.75, 479.75);
        assert_eq!(
            fill_outer_pixels(&[v(100.0, 50.0), last, last], &state).len(),
            3
        );
        let red = |x, y, red| Vertex {
            color: [red, 0.0, 0.0, 255.0],
            ..v(x, y)
        };
        let thin = [
            red(639.75, 100.0, 100.0),
            red(639.75, 100.5, 120.0),
            red(639.0, 0.0, 200.0),
        ];
        let filled = fill_outer_pixels(&thin, &state);
        assert_eq!(filled.len(), 9);
        assert!(filled.iter().all(|v| (100.0..=200.0).contains(&v.color[0])));
        // With the Y origin at the bottom, the card draws the last row of a
        // shape that ends on its centres.
        let row = [v(1.0, 470.0), v(20.0, 479.5), v(1.0, 479.5)];
        assert_eq!(fill_outer_pixels(&row, &state)[..], row);
        state.fbz_mode |= 1 << 17;
        assert_eq!(fill_outer_pixels(&row, &state).len(), 9);
    }

    /// The state of a draw without textures, blending or depth.
    fn outer_pixel_state(
        unit: Option<crate::voodoo::mirror::TexUnit>,
    ) -> crate::voodoo::mirror::DrawState {
        crate::voodoo::mirror::DrawState {
            dest: 0,
            fbz_color_path: 1 | (1 << 2) | (1 << 27),
            fbz_mode: 1 << 9,
            alpha_mode: 0,
            fog_mode: 0,
            za_color: 0,
            chroma_key: 0,
            chroma_range: 0,
            color0: 0,
            color1: 0,
            fog_color: 0,
            stipple: 0,
            yorigin: 7,
            clip: None,
            aux: false,
            fogblend: [0; 64],
            fogdelta: [0; 64],
            send_config: None,
            tmu: [unit, None],
        }
    }

    /// A Direct3D shape of the whole screen has no line at its edges at any
    /// scale, also where it starts a little before 0: its pixels are the
    /// card's. So are those of a Glide shape that ends a little before the
    /// screen does.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn a_shape_of_the_whole_screen_fills_the_outer_rows_and_columns() {
        let t = test_context("Outer pixels");
        let settings = [(1, 1), (2, 1), (3, 1), (4, 1), (1, 4), (2, 4)];
        let shapes = [(8, 8), (7, 8), (0, -4), (0, -7)];
        for ((scale, samples), (start, end)) in settings
            .into_iter()
            .flat_map(|s| shapes.map(|shape| (s, shape)))
        {
            let (software, opengl) = both_pictures_with(
                &t.gl,
                |bus| {
                    draw_scene(bus, 1 << 8 | 1, false);
                    whole_screen(bus, start, end);
                },
                true,
                scale,
                None,
                samples,
            );
            assert_eq!(
                differences(&software, &opengl, scale as usize),
                (0, vec![]),
                "{scale}x, {samples} samples, from {start} to {end} sixteenths"
            );
        }
    }

    /// The points before the first pixel's centre show the texel at the
    /// centre, not the other end of a texture that repeats, also where the
    /// shape starts a sixteenth before it and has that end at its edge.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn a_repeating_texture_doesnt_show_its_other_end_at_the_edge() {
        use super::*;
        use crate::voodoo::mirror::{Layout, Level, TexUnit, Texture};
        let t = test_context("Repeat");
        let gl = t.gl;
        // The first column and row red, the others blue.
        let argb = (0..64)
            .map(|i| match (i % 8, i / 8) {
                (0, _) | (_, 0) => 0xFFFF_0000,
                _ => 0xFF00_00FF,
            })
            .collect();
        let texture = Texture {
            id: 1,
            levels: vec![Level {
                width: 8,
                height: 8,
                argb,
            }],
        };
        let combine = (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27);
        let unit = TexUnit {
            texture: 1,
            mode: (10 << 8) | combine,
            unfiltered: true,
            width: 8,
            height: 8,
            first_level: 0,
            lodmin: 0,
            lodmax: 0,
            lodbias: 0,
            lodmask: 1,
            bilinear_mask: 0xF0,
            detailmax: 0,
            detailbias: 0,
            detailscale: 0,
        };
        let state = outer_pixel_state(Some(unit));
        // The card's pixel centres have the texels' first corners.
        let shape = |start: f32| {
            [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]
                .into_iter()
                .chain([(8.0, 0.0), (8.0, 8.0), (0.0, 8.0)])
                .map(|(x, y): (f32, f32)| Vertex {
                    pos: [x + start, y + start],
                    color: [0.0, 0.0, 0.0, 255.0],
                    tex: [[x + start - 0.5, y + start - 0.5, 1.0]; 2],
                    grad: [[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]; 2],
                    ..Vertex::default()
                })
                .collect::<Vec<_>>()
        };
        for (scale, start) in [(2, 0.5), (4, 0.5), (2, 0.4375), (4, 0.4375)] {
            let mut renderer = VoodooGl::new(&gl, Glsl::Gl150, scale, 1, 1).unwrap();
            let layout = Layout {
                width: 8,
                height: 8,
                color: vec![0],
                aux: None,
            };
            renderer.run(
                &gl,
                Recording {
                    commands: vec![
                        Command::Resync(Box::new(Snapshot {
                            layout,
                            color: vec![vec![0; 64]],
                            aux: None,
                        })),
                        Command::Texture(Box::new(texture.clone())),
                        Command::Draw(Box::new(Draw {
                            state: state.clone(),
                            vertices: shape(start),
                        })),
                    ],
                    front: Some(0),
                    output: true,
                    width: 8,
                    height: 8,
                    clut: [0; 33],
                    scanout: None,
                },
            );
            let target = &renderer.targets[&0];
            let side = 8 * scale as i32;
            target.resolve(&gl, (side, side));
            // The first column and row, away from the red ones' corner.
            for (x, y) in [(0, side / 2), (side / 2, 0)] {
                let mut pixel = [0; 4];
                // SAFETY: the context and framebuffer belong to this thread.
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                    let out = glow::PixelPackData::Slice(Some(&mut pixel));
                    gl.read_pixels(x, y, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, out);
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    assert_eq!(gl.get_error(), glow::NO_ERROR);
                }
                assert_eq!(
                    pixel[..3],
                    [255, 0, 0],
                    "{scale}x from {start} at ({x}, {y})"
                );
            }
            renderer.destroy(&gl);
        }
    }

    /// Blended Direct3D shapes that meet at the first row and column leave
    /// no gap there and blend nowhere twice, whether they meet at a pixel's
    /// centre or between two, or share a slanted edge, or one of them is
    /// outside the screen.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn blended_direct3d_shapes_meet_at_the_first_row_and_column() {
        let t = test_context("First pixels blended");
        for (scale, samples) in [(1, 1), (2, 1), (3, 1), (4, 1), (2, 4)] {
            let draw = |bus: &mut crate::bus::Bus| {
                draw_scene(bus, 1 << 8, false);
                w(bus, 0x10C, (1 << 4) | (1 << 8) | (5 << 12));
                let (e, r, b) = (8, 640 * 16 + 8, 480 * 16 + 8);
                let (y, x) = (100 * 16 + 3, 200 * 16 + 8);
                for t in [
                    [(e, e), (x, e), (e, y)],
                    [(x, e), (r, y), (e, y)],
                    [(x, e), (r, e), (r, y)],
                    [(e, y), (r, y), (e, b)],
                    [(r, y), (r, b), (e, b)],
                    // To the left of the screen and above it.
                    [(e, e), (e, b), (-1600, b)],
                    [(e, e), (r, e), (r, -1600)],
                ] {
                    fine_triangle_alpha(bus, t, 96);
                }
                w(bus, 0x10C, 0);
            };
            let (software, opengl) = both_pictures_with(&t.gl, draw, true, scale, None, samples);
            assert_eq!(
                differences(&software, &opengl, scale as usize),
                (0, vec![]),
                "{scale}x, {samples} samples"
            );
        }
    }

    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn dithered_blending_matches_the_software_rasterizer() {
        let t = test_context_either("Blend");
        eprintln!(
            "the shader gets the pixel underneath by {:?}",
            super::fetch(&t.gl, t.glsl)
        );
        let gl = &t.gl;
        let (dither, dither2, subtract) = (1 << 8, 1 << 11, 1 << 19);
        // The card blends with the 5-6-5 pixel under it, takes the
        // dither out of it first with bit 19, and dithers the blend:
        // each pixel is the software rasterizer's, over the ramp at 1x and
        // over one colour at 2x (where the ramp between the card's pixels
        // isn't the card's), through the texture barrier where the driver
        // has one and through a copy. Blended draws after other draws
        // into the buffer, blended or not, read what those drew.
        let barriers = [None].into_iter().chain(t.barrier.map(Some));
        for (barrier, (fbz, what)) in barriers.flat_map(|b| {
            [
                (dither | subtract, "4x4, subtracting"),
                (dither | dither2 | subtract, "2x2, subtracting"),
                (dither, "4x4"),
                (dither | dither2, "2x2"),
            ]
            .map(|f| (b, f))
        }) {
            for (alpha, scale, between) in [
                (96, 1, Between::Nothing),
                (200, 1, Between::Nothing),
                (96, 2, Between::Nothing),
                (200, 2, Between::Nothing),
                (96, 1, Between::Color0),
                (200, 2, Between::Color0),
                (96, 1, Between::Opaque),
                (200, 2, Between::Opaque),
            ] {
                let draw = |bus: &mut crate::bus::Bus| {
                    draw_blended(bus, fbz, alpha, scale == 1, between)
                };
                let (software, opengl) = both_pictures_with(gl, draw, true, scale, barrier, 1);
                assert_eq!(
                    differences(&software, &opengl, scale as usize),
                    (0, vec![]),
                    "{what}, alpha {alpha}, {scale}x, barrier {}, {between:?}",
                    barrier.is_some()
                );
            }
        }
    }

    /// Over `draw_scene`'s dithered rectangle (with `ramp`, its ramp),
    /// blend a rectangle of one colour with `alpha` and fbzMode's `fbz`
    /// bits as `draw_blended` does, one triangle at a time: the upper left
    /// one, a rectangle of another colour inside it, which goes over it,
    /// and then the lower right one, which shares the first's diagonal.
    /// The rectangle inside makes the renderer copy the buffer after the
    /// first triangle, so the last one reads the diagonal's pixels with
    /// the first triangle's samples in them.
    fn draw_seam(bus: &mut crate::bus::Bus, fbz: u32, alpha: i32, ramp: bool) {
        draw_scene(bus, 1 << 8, ramp);
        w(bus, 0x110, (1 << 9) | fbz);
        w(bus, 0x10C, (1 << 4) | (1 << 8) | (5 << 12));
        let colour = [201, 37, 90, alpha];
        let (x0, x1, y0, y1) = (96, 224, 48, 80);
        triangle(bus, [(x0, y0), (x1, y0), (x0, y1)], colour);
        // At row 60 the diagonal is at column 176.
        let (l, r, t, b) = (100, 130, 50, 60);
        let inside = [40, 200, 120, 160];
        triangle(bus, [(l, t), (r, t), (l, b)], inside);
        triangle(bus, [(r, t), (r, b), (l, b)], inside);
        triangle(bus, [(x1, y0), (x1, y1), (x0, y1)], colour);
        w(bus, 0x10C, 0);
    }

    /// With samples, each sample of a pixel on an edge two blended
    /// triangles share blends with what that sample holds, as each pixel
    /// does on the card: the resolved picture is the software
    /// rasterizer's, where the edge's samples would otherwise blend with
    /// the pixel's average, which holds the other triangle's blend. Where
    /// the renderer can't blend samples on their own (a driver without
    /// GL_ARB_sample_shading, or RUST_DOS_GL_NO_PER_SAMPLE=1), it says so
    /// and skips the counts above 1, which it can't draw right.
    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn blended_edges_with_samples_match_the_software_rasterizer() {
        use super::*;
        let t = test_context("Seam");
        let gl = &t.gl;
        // SAFETY: the context is current on this thread.
        let most = unsafe { gl.get_parameter_i32(glow::MAX_SAMPLES) } as u32;
        let (dither, subtract) = (1 << 8, 1 << 19);
        for samples in [1, 4, 8].into_iter().filter(|&n| n <= most) {
            let renderer = VoodooGl::new(gl, Glsl::Gl150, 1, samples, 1).unwrap();
            let blends_samples = renderer.blends_samples();
            renderer.destroy(gl);
            if samples > 1 && !blends_samples {
                println!("{samples} samples skipped: this renderer blends pixels, not samples");
                continue;
            }
            for (fbz, alpha, scale) in [
                (dither | subtract, 96, 1),
                (dither, 200, 1),
                (dither | subtract, 96, 2),
            ] {
                let draw = |bus: &mut crate::bus::Bus| draw_seam(bus, fbz, alpha, scale == 1);
                let (software, opengl) = both_pictures_with(gl, draw, true, scale, None, samples);
                assert_eq!(
                    differences(&software, &opengl, scale as usize),
                    (0, vec![]),
                    "{samples} samples, \
                     fbzMode {fbz:X}h, alpha {alpha}, {scale}x"
                );
            }
        }
    }

    /// tLOD's lodmin 3 and lodmax 8, in quarters of a level: the levels
    /// `mipmapped_texture` has.
    const LEVELS: u32 = 12 | (32 << 6);

    /// Texture unit 0 with a texture of 32 by 32 texels in 5-6-5, the
    /// card's levels 3 to 8, each level a colour of its own in a
    /// checkerboard of it and its half; textureMode `mode` bits besides
    /// the format and the combine that passes the texel on, and tLOD
    /// `lod` (`LEVELS` for all of them). Unit 1 draws nothing.
    fn mipmapped_texture(bus: &mut crate::bus::Bus, mode: u32, lod: u32) {
        let (tmu0, tmu1) = (0x800, 0x1000);
        w(bus, tmu1 | 0x304, 32);
        let combine = (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27);
        w(bus, tmu0 | 0x300, (10 << 8) | combine | mode);
        w(bus, tmu0 | 0x304, lod);
        w(bus, tmu0 | 0x30C, 0);
        let colors = [0xF800u32, 0x07E0, 0x001F, 0xFFE0, 0xF81F, 0x07FF];
        for (level, color) in (3..=8u32).zip(colors) {
            let n = 256 >> level;
            let texel = |s: u32, t: u32| {
                if (s + t) & 1 == 0 { color } else { (color >> 1) & 0x7BEF }
            };
            for t in 0..n {
                for s in (0..n).step_by(2) {
                    let offset = (level << 15) | (t << 7) | (s / 2);
                    let pair = texel(s, t) | (texel(s + 1, t) << 16);
                    w(bus, 0x80_0000 + offset * 4, pair);
                }
            }
        }
    }

    /// A floor going away from the viewer, 256 by 128 pixels at (64, 32),
    /// drawn with `mipmapped_texture` in perspective: 8 level 0 texels a
    /// pixel across and down where W is 1, at the top, and W falling to
    /// about 0.1 at the bottom, with S and T `shift` level 0 texels from
    /// where they start. A shift changes the gradients of S/W and T/W by
    /// `shift` times W's, but not the texels a pixel covers, so the card's
    /// levels of detail stay as they are.
    fn draw_floor(bus: &mut crate::bus::Bus, fbz: u32, shift: f32) {
        w(bus, 0x110, (1 << 9) | fbz);
        // The texture's colour and alpha, with texturing on.
        w(bus, 0x104, 1 | (1 << 2) | (1 << 27));
        let (x0, y0, x1, y1) = (64, 32, 320, 160);
        let dwdy = -0.007f32;
        for verts in [
            [(x0, y0), (x1, y0), (x0, y1)],
            [(x1, y0), (x1, y1), (x0, y1)],
        ] {
            let (ax, ay) = verts[0];
            let (dx, dy) = ((ax - x0) as f32, (ay - y0) as f32);
            let wa = 1.0 + dwdy * dy;
            let f = |v: f32| v.to_bits();
            for (reg, v) in [
                (0x0B4, 8.0 * dx + shift * wa),
                (0x0D4, 8.0),
                (0x0F4, shift * dwdy),
                (0x0B8, 8.0 * dy + shift * wa),
                (0x0D8, 0.0),
                (0x0F8, 8.0 + shift * dwdy),
                (0x0BC, wa),
                (0x0DC, 0.0),
                (0x0FC, dwdy),
            ] {
                w(bus, reg, f(v));
            }
            for (i, (x, y)) in verts.into_iter().enumerate() {
                w(bus, 0x008 + 8 * i as u32, (x * 16) as u32);
                w(bus, 0x00C + 8 * i as u32, (y * 16) as u32);
            }
            w(bus, 0x080, 0);
        }
    }

    /// The pixels where a component of `opengl` at 1x is more than 32 from
    /// the card's `software` picture.
    fn far_apart(software: &[u16], opengl: &[[u8; 3]]) -> usize {
        software
            .iter()
            .zip(opengl)
            .filter(|&(&v, got)| widen(v).iter().zip(got).any(|(a, b)| a.abs_diff(*b) > 32))
            .count()
    }

    /// The card draws `draw_floor` 3072 texels from 0 from the levels it
    /// draws it from near 0. 3072 texels is a whole number of every level's
    /// size, so a pixel changes by a step of the bilinear blend where the
    /// fixed point rounds the other way, not by a level's colour. Through
    /// the registers, `Tmu::prepare` and the rasterizer, without OpenGL.
    #[test]
    fn floor_levels_stay_the_same_far_from_0() {
        let picture = |shift: f32| {
            let mut bus = dither_card();
            mipmapped_texture(&mut bus, 1 | 2 | 4, LEVELS);
            draw_floor(&mut bus, 1 << 8, shift);
            software_picture(&mut bus)
        };
        let far: Vec<[u8; 3]> = picture(3072.0).into_iter().map(widen).collect();
        let moved = far_apart(&picture(0.0), &far);
        assert_eq!(moved, 0, "pixels that change levels 3072 texels away");
    }

    #[test]
    #[ignore = "requires a desktop OpenGL context"]
    fn mipmap_levels_are_the_cards() {
        let t = test_context("Mipmap levels");
        let gl = &t.gl;
        let dither = 1 << 8;
        // Bilinear in perspective, point sampled, clamped; all the levels,
        // with a bias, the LOD split's even or odd levels, and lodmin
        // (level 6) above lodmax (4), where the card reads lodmax.
        let (bilinear, point, clamped) = (1 | 2 | 4, 1, 1 | 2 | 4 | 0x40 | 0x80);
        let (bias, even, odd) = (LEVELS | (4 << 12), LEVELS | (1 << 19), LEVELS | (3 << 18));
        let crossed = 24 | (16 << 6);
        // Near 0 and with coordinates thousands of texels away, where W
        // times the gradients of S/W and T/W nearly cancels S/W and T/W
        // times W's in each pixel's footprint; and with the dithered level
        // of detail (textureMode bit 4).
        let mut results = Vec::new();
        for (shift, mode, lod, what) in [
            (0.0, bilinear, LEVELS, "near 0"),
            (3072.0, bilinear, LEVELS, "3072 texels away"),
            (3072.0, bilinear | (1 << 4), LEVELS, "3072 texels away, LOD dither"),
            // A quarter of a texel off the texels' edges, which the rows
            // where W is 1 are on: there OpenGL's S/W (in single precision,
            // divided exactly) and the card's (with its table's reciprocal)
            // are on either side of an edge as often as not.
            (3072.25, point, LEVELS, "point sampled"),
            (0.0, clamped, LEVELS, "clamped"),
            (3072.0, bilinear, bias, "biased a level"),
            (3072.0, bilinear, even, "even levels"),
            (3072.0, bilinear, odd, "odd levels"),
            (3072.0, bilinear, crossed, "lodmin above lodmax"),
        ] {
            let (software, opengl) = both_pictures(
                gl,
                |bus| {
                    mipmapped_texture(bus, mode, lod);
                    draw_floor(bus, dither, shift);
                },
                true,
                1,
            );
            let (exact, examples) = differences(&software, &opengl, 1);
            let apart = far_apart(&software, &opengl);
            println!("{what}: {exact} pixels not the card's, {apart} far from it, {examples:?}");
            // Point sampled, a pixel whose S/W is that close to a texel's
            // edge takes the texel beside the card's: a few dozen of them.
            let far_allowed = if mode & 6 == 0 { 64 } else { 0 };
            results.push((what, exact, apart, far_allowed));
        }
        // Few far from the card's, and few off it at all: the floor is
        // 32768 pixels, and a wrong fraction or texel would change most.
        let fine = results.iter().all(|&(_, exact, far, allowed)| far <= allowed && exact < 2048);
        assert!(fine, "(case, pixels not the card's, far from it, allowed): {results:?}");
    }

    /// Time OpenGL drawing `draw_floor` 400 times a frame at 2x, from the
    /// mipmapped texture in perspective with bilinear filtering: 13
    /// million card pixels and 52 million buffer pixels a frame.
    /// `cargo test --release`.
    #[test]
    #[ignore = "a benchmark; requires a desktop OpenGL context"]
    fn benchmark_mipmapped_texturing() {
        use super::*;
        let t = test_context("Texturing benchmark");
        let gl = &t.gl;
        let mut bus = dither_card();
        let resync = bus.voodoo.as_mut().unwrap().take_mirror().unwrap();
        mipmapped_texture(&mut bus, 1 | 2 | 4, LEVELS);
        for _ in 0..400 {
            draw_floor(&mut bus, 1 << 8, 3072.0);
        }
        let frame = bus.voodoo.as_mut().unwrap().take_mirror().unwrap();
        let mut renderer = VoodooGl::new(gl, Glsl::Gl150, 2, 1, 1).unwrap();
        renderer.run(gl, resync);
        let mut ms = Vec::new();
        for round in 0..8 {
            // SAFETY: the context belongs to this thread.
            unsafe { gl.finish() };
            let start = std::time::Instant::now();
            for _ in 0..10 {
                renderer.run(gl, frame.clone());
            }
            // SAFETY: as above.
            unsafe { gl.finish() };
            if round > 0 {
                ms.push(start.elapsed().as_secs_f64() * 100.0);
            }
        }
        ms.sort_by(f64::total_cmp);
        println!("texturing: median {:.2} ms a frame {ms:.2?}", ms[ms.len() / 2]);
        renderer.destroy(gl);
    }

    /// Time OpenGL drawing many dithered Gouraud triangles at 2x, with
    /// voodoo_dither on and off, alternately. `cargo test --release`.
    #[test]
    #[ignore = "a benchmark; requires a desktop OpenGL context"]
    fn benchmark_dithering() {
        use super::*;
        use crate::voodoo::mirror::{DrawState, Layout};
        let t = test_context("Dither benchmark");
        let gl = &t.gl;
        let state = DrawState {
            dest: 0,
            fbz_color_path: 0,
            fbz_mode: (1 << 8) | (1 << 9),
            alpha_mode: 0,
            fog_mode: 0,
            za_color: 0,
            chroma_key: 0,
            chroma_range: 0,
            color0: 0,
            color1: 0,
            fog_color: 0,
            stipple: 0,
            yorigin: 479,
            clip: None,
            aux: false,
            fogblend: [0; 64],
            fogdelta: [0; 64],
            send_config: None,
            tmu: [None; 2],
        };
        // 200 screen-sized quads a frame, 61 million card pixels and four
        // times as many buffer pixels at 2x.
        let vertices: Vec<Vertex> = (0..200)
            .flat_map(|i| {
                let c = |x: f32, y: f32| {
                    [
                        (x + i as f32) % 256.0,
                        y * 255.0 / 480.0,
                        255.0 - x * 0.3,
                        255.0,
                    ]
                };
                let v = |x: f32, y: f32| Vertex {
                    pos: [x, y],
                    color: c(x, y),
                    ..Vertex::default()
                };
                let (a, b, c, d) = (v(0.0, 0.0), v(640.0, 0.0), v(0.0, 480.0), v(640.0, 480.0));
                [a, b, c, b, d, c]
            })
            .collect();
        let resync = Recording {
            commands: vec![Command::Resync(Box::new(Snapshot {
                layout: Layout {
                    width: 640,
                    height: 480,
                    color: vec![0],
                    aux: None,
                },
                color: vec![vec![0; 640 * 480]],
                aux: None,
            }))],
            front: Some(0),
            output: true,
            width: 640,
            height: 480,
            clut: [0; 33],
            scanout: None,
        };
        let frame = Recording {
            commands: vec![Command::Draw(Box::new(Draw { state, vertices }))],
            ..resync.clone()
        };
        let mut renderer = VoodooGl::new(gl, Glsl::Gl150, 2, 1, 1).unwrap();
        renderer.run(gl, resync);
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..6 {
            for on in [true, false] {
                renderer.set_dither(on);
                // SAFETY: the context belongs to this thread.
                unsafe { gl.finish() };
                let start = std::time::Instant::now();
                for _ in 0..10 {
                    renderer.run(gl, frame.clone());
                }
                // SAFETY: as above.
                unsafe { gl.finish() };
                let ms = start.elapsed().as_secs_f64() * 100.0;
                if round > 0 {
                    times[on as usize].push(ms);
                }
            }
        }
        for (on, ms) in times.iter().enumerate().rev() {
            let mean = ms.iter().sum::<f64>() / ms.len() as f64;
            println!(
                "dither {}: {mean:.2} ms a frame {ms:.2?}",
                if on == 1 { "on" } else { "off" }
            );
        }
        renderer.destroy(gl);
    }
}
