//! `toadforce_scale`: the picture on the screen drawn at a whole
//! multiple of the card's resolution ("Scaling the picture" in
//! `docs/toadforce.md`).
//!
//! The copies of surfaces of the screen's size, colour or depth, have
//! `scale` by `scale` host pixels for each of the card's, a block. The
//! card knows nothing of it: whatever it reads back is one pixel of
//! each block (`pick`), which the host samples exactly where the card
//! samples its own ("Sampling points" below), and whatever card memory
//! gives a copy fills whole blocks.
//!
//! - **Which copies.** A draw is scaled when its colour or its depth
//!   buffer has the screen's size, and both are brought to that scale
//!   before it (`ToadForceGl::level`). So what a draw does hangs on the
//!   draw and the mode alone, and not on what the copies were used for
//!   before. A small render target and a window's back buffer stay at
//!   the card's size.
//! - **Pixels from card memory.** The host keeps the card's pixels it
//!   last had in common with card memory (`Held`), and replaces only
//!   those that changed since. A frame has a few draws the software
//!   renderer does, or text the processor writes, over a scene the host
//!   drew: the rest of the scene keeps its detail.
//! - **Sampling points.** A picture drawn as triangles from whole
//!   coordinates has to fill the blocks of its pixels, up to the
//!   screen's right and bottom edges. Direct3D 7 puts the centre of
//!   pixel x at x, so there each block's first pixel samples at the
//!   centre, with the others right of it and below. OpenGL puts the
//!   centre at x + 1/2, so there it is the pixel in the block's middle,
//!   or right of and below the middle at an even scale.
//! - **The last column and row.** A program that clips its triangles
//!   itself may stop short of the edge: Heavy Gear II does at 639.55 of
//!   640. That is past the last pixel's centre, so the card draws it,
//!   but not past the last of its block's at 3 and 4. A strip from such
//!   a side to the edge continues the last pixels (`add_strips`). It has
//!   no centre of the card's in it, so what is read back is the same
//!   without it.

use super::*;

/// The most host pixels a scaled copy has: 1600x1200 at 2 and 1024x768
/// at 4 are within it. At 32 bits a pixel such a copy has 64 MB, and a
/// program has three or four of them.
const MOST_PIXELS: u64 = 16 << 20;

/// The card's pixels of a scaled copy, row after row with nothing
/// between them, as far as they are known without reading them from the
/// host. Nothing at the card's own size.
#[derive(Default)]
pub(super) struct Held {
    pixels: Vec<u8>,
    /// The rows of `pixels` that are the copy's, first to after last.
    rows: (u32, u32),
}

impl Held {
    /// The copy has pixels that `pixels` hasn't.
    pub(super) fn forget(&mut self) {
        self.rows = (0, 0);
    }

    fn has(&self, rows: (u32, u32)) -> bool {
        self.rows.0 <= rows.0 && rows.1 <= self.rows.1
    }
}

/// A rectangle of pixels: its left, top, width and height.
pub(super) type Part = (u32, u32, u32, u32);

/// The pixels of `new` that aren't those of `old`, as rectangles. Both
/// are rows of `width` pixels of `bytes` bytes each. Equal runs of rows
/// that follow each other are one rectangle.
fn changed_parts(old: &[u8], new: &[u8], width: u32, bytes: u32) -> Vec<Part> {
    let len = (width * bytes) as usize;
    let bytes = bytes as usize;
    let mut parts: Vec<Part> = Vec::new();
    // Where the parts that end at the row before begin, in `parts`.
    let mut above = 0;
    for (y, (old, new)) in old.chunks_exact(len).zip(new.chunks_exact(len)).enumerate() {
        let y = y as u32;
        let first = parts.len();
        if old != new {
            let mut start = None;
            for x in 0..=width {
                let at = x as usize * bytes;
                let differs = x < width && old[at..at + bytes] != new[at..at + bytes];
                match (differs, start) {
                    (true, None) => start = Some(x),
                    (false, Some(from)) => {
                        parts.push((from, y, x - from, 1));
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        // The same runs as in the rows above: those grow.
        let (before, now) = parts.split_at_mut(first);
        let before = &mut before[above..];
        let same = !now.is_empty()
            && before.len() == now.len()
            && (before.iter().zip(&*now)).all(|(a, b)| a.0 == b.0 && a.2 == b.2 && a.1 + a.3 == y);
        if same {
            for part in before {
                part.3 += 1;
            }
            parts.truncate(first);
        } else {
            above = first;
        }
    }
    parts
}

/// `parts` as whole tiles of 8 by 8 pixels of an area of `width` by
/// `height`, those side by side as one: fewer rectangles, with pixels
/// that didn't change in them.
fn tiles(parts: &[Part], (width, height): (u32, u32)) -> Vec<Part> {
    const SIDE: u32 = 8;
    let across = width.div_ceil(SIDE);
    let mut hit = vec![false; (across * height.div_ceil(SIDE)) as usize];
    for &(x, y, w, h) in parts {
        for row in y / SIDE..=(y + h - 1) / SIDE {
            for column in x / SIDE..=(x + w - 1) / SIDE {
                hit[(row * across + column) as usize] = true;
            }
        }
    }
    let mut out = Vec::new();
    for (row, hit) in (0..).zip(hit.chunks_exact(across as usize)) {
        let top = row * SIDE;
        let mut column = 0;
        while column < across {
            let run = hit[column as usize..].iter().take_while(|&&h| h).count() as u32;
            if run > 0 {
                let left = column * SIDE;
                let right = (left + run * SIDE).min(width);
                out.push((left, top, right - left, SIDE.min(height - top)));
            }
            column += run + 1;
        }
    }
    out
}

/// Which pixel of a block of `scale` by `scale`, across and down, the
/// host samples where the card samples its own ("Sampling points" in
/// the module's comment): with the card's pixel centres at half
/// coordinates (`half_centre`), or at whole ones.
pub(super) fn pick(half_centre: bool, scale: u32) -> u32 {
    if half_centre { scale / 2 } else { 0 }
}

/// Adds two triangles to `out` for each side of `triangle` that is
/// between the centres of the last pixels and the right or the bottom
/// edge of a target of `size`: a strip from the side to the edge ("The
/// last column and row" in the module's comment).
///
/// It has the values that the triangle has at those centres. The ones
/// at the side can be the texture's end, which wraps to its other side.
pub(super) fn add_strips(
    triangle: &[gpu::Vertex; 3],
    half_centre: bool,
    size: [u32; 2],
    out: &mut Vec<u8>,
) {
    let edge = size.map(|size| size as f32);
    let centre = edge.map(|edge| if half_centre { edge - 0.5 } else { edge - 1.0 });
    let short = |v: &gpu::Vertex, way: usize| {
        let at = snap(v.place[way]);
        centre[way] < at && at < edge[way]
    };
    for way in [0, 1] {
        for i in 0..3 {
            let [a, b, other] = [0, 1, 2].map(|k| &triangle[(i + k) % 3]);
            // The triangle has to reach the centres from the side.
            if !short(a, way) || !short(b, way) || other.place[way] > centre[way] {
                continue;
            }
            let [near_a, near_b] = [a, b].map(|v| {
                // Straight across from the vertex, and in the corner
                // the last pixel's centre.
                let at = [0, 1].map(|way| v.place[way].min(centre[way]));
                with_the_values_at(v, triangle, at)
            });
            // There the strips of both edges meet.
            let [far_a, far_b] = [near_a, near_b].map(|v| {
                let mut far = v;
                for way in [0, 1] {
                    if short(&v, way) {
                        far.place[way] = edge[way];
                    }
                }
                far
            });
            let strip = [near_a, near_b, far_b, near_a, far_b, far_a];
            out.extend_from_slice(gpu::Vertex::bytes(&strip));
        }
    }
}

/// The vertex `v` in its place with the depth, 1 / w, colours and
/// coordinates that `triangle`'s planes have at `at`, which is less than
/// a pixel away each way. For a thin triangle that can be far out of
/// its own values, and then it gets some between them. Where the planes
/// give no vertex (no area, or no positive 1 / w), it keeps its own.
fn with_the_values_at(v: &gpu::Vertex, triangle: &[gpu::Vertex; 3], at: [f32; 2]) -> gpu::Vertex {
    let cross = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1])
    };
    let [a, b, c] = triangle
        .each_ref()
        .map(|v| [0, 1].map(|way| v.place[way] as f64));
    let at = at.map(f64::from);
    // How much of each corner the place has, 1 together.
    let area = cross(a, b, c);
    let mut parts = [cross(at, b, c), cross(a, at, c), cross(a, b, at)].map(|part| part / area);
    if parts.iter().any(|part| !(-1.0..=2.0).contains(part)) {
        parts = parts.map(|part| part.clamp(0.0, 1.0));
        let all: f64 = parts.iter().sum();
        parts = parts.map(|part| part / all);
    }
    let blend = |of: [f64; 3]| -> f64 { of.iter().zip(parts).map(|(of, part)| of * part).sum() };
    let q = blend(triangle.each_ref().map(|v| v.place[3] as f64));
    let mut out = *v;
    if !(q.is_finite() && q > 0.0) {
        return out;
    }
    let depths = triangle.each_ref().map(|v| v.place[2]);
    let least = depths.into_iter().fold(f32::INFINITY, f32::min);
    let most = depths.into_iter().fold(f32::NEG_INFINITY, f32::max);
    let z = blend(depths.map(f64::from)) as f32;
    out.place[2] = z.max(least).min(most);
    out.place[3] = q as f32;
    // What has perspective goes linearly times 1 / w.
    let value = |of: &dyn Fn(&gpu::Vertex) -> f64| {
        blend(triangle.each_ref().map(|v| of(v) * v.place[3] as f64)) / q
    };
    for i in 0..4 {
        out.diffuse[i] = value(&|v| v.diffuse[i] as f64).round() as u8;
        out.specular[i] = value(&|v| v.specular[i] as f64).round() as u8;
    }
    for (slot, tex) in out.tex.iter_mut().enumerate() {
        for (i, number) in tex.iter_mut().enumerate() {
            *number = value(&|v| v.tex[slot][i] as f64) as f32;
        }
    }
    out
}

/// Pixel `pick`, across and down, of each block of `scale` by `scale`
/// of `pixels`, rows of `width` blocks of pixels of `bytes` bytes.
fn picked_of_blocks(pixels: &[u8], width: u32, scale: u32, pick: u32, bytes: u32) -> Vec<u8> {
    let [scale, pick, bytes] = [scale, pick, bytes].map(|v| v as usize);
    let row = width as usize * scale * bytes;
    let mut out = Vec::with_capacity(pixels.len() / (scale * scale));
    for row in pixels.chunks_exact(row).skip(pick).step_by(scale) {
        for block in row.chunks_exact(scale * bytes) {
            out.extend_from_slice(&block[pick * bytes..(pick + 1) * bytes]);
        }
    }
    out
}

/// `CONVERT` between a scaled copy and pixels of the card's size: each
/// pixel is one of the source's block `u_over`th of its own place, the
/// one `u_pick` across and down, so `u_times` picks a copy's pixels and
/// `u_over` enlarges a picture. `u_row` is the source's row the first
/// one drawn is from.
pub(super) fn convert_scaled() -> String {
    let at = "ivec2(gl_FragCoord.xy)";
    debug_assert!(CONVERT.contains(at));
    let scaled = "(ivec2(gl_FragCoord.xy) / u_over + ivec2(0, u_row)) * u_times + u_pick";
    let uniforms = "\nuniform int u_over;\nuniform int u_times;\nuniform int u_row;\
                    \nuniform int u_pick;";
    uniforms.to_string() + &CONVERT.replacen(at, scaled, 1)
}

/// What the renderer has for scaled copies. Empty at `toadforce_scale`
/// 1.
pub(super) struct Scaling {
    /// `toadforce_scale`.
    pub(super) wanted: u32,
    /// The scale of the mode on the screen: `wanted`, or less where the
    /// host can't have that much.
    pub(super) scale: u32,
    /// The host's largest texture, as `set_scale` asked.
    most_side: u64,
    /// The size of the picture on the screen (`Host::screen`).
    screen: Option<(u32, u32)>,
    /// Where the last scaled draw had the card's pixel centres
    /// (`Shape::half_centre`): what `pick` goes by for every copy. The
    /// draws into a screen are one program's, by Direct3D or by OpenGL,
    /// and in the blocks of a clear or of card memory's pixels every
    /// pixel is the same.
    pub(super) half_centre: bool,
    /// `convert_scaled`, made for the first mode that is scaled.
    program: Option<Program<Convert>>,
    /// Where the pixels of a colour copy are picked for a read.
    picked: readback::Scratch,
    /// The card's pixels on their way into a scaled copy, by their
    /// internal format, each as large as was needed.
    staging: HashMap<u32, (glow::Texture, (u32, u32))>,
    /// For the status: the times card memory was compared with what a
    /// copy held, the rows compared, and the pixels replaced.
    compared: u64,
    compared_rows: u64,
    replaced: u64,
}

impl Default for Scaling {
    fn default() -> Self {
        Scaling {
            wanted: 1,
            scale: 1,
            most_side: 0,
            screen: None,
            half_centre: false,
            program: None,
            picked: readback::Scratch::colour(),
            staging: HashMap::new(),
            compared: 0,
            compared_rows: 0,
            replaced: 0,
        }
    }
}

impl Scaling {
    /// Use `convert_scaled`: `u_over`, `u_times` and `u_row`, and the
    /// `pick` of blocks of `u_times`. Gives where its uniforms are, or
    /// None where the host has no such program (`compile_scaled`).
    ///
    /// # Safety
    ///
    /// The context is current.
    pub(super) unsafe fn use_with(
        &self,
        gl: &glow::Context,
        (over, times, row): (u32, u32, u32),
    ) -> Option<&Convert> {
        let program = self.program.as_ref()?;
        let uniforms = &program.uniforms;
        let pick = pick(self.half_centre, times);
        // SAFETY: the caller's.
        unsafe {
            gl.use_program(Some(program.program));
            for (at, value) in uniforms.scaled.iter().zip([over, times, row, pick]) {
                gl.uniform_1_i32(at.as_ref(), value as i32);
            }
        }
        Some(uniforms)
    }
}

impl ToadForceGl {
    /// Draw the screen's picture at `scale` times the card's resolution
    /// from now on (`toadforce_scale`). The caller has read back what is
    /// ahead: the copies go.
    pub fn set_scale(&mut self, scale: u32) {
        let scale = scale.max(1);
        if scale == self.scaling.wanted {
            return;
        }
        self.forget();
        self.scaling.wanted = scale;
        self.scaling.scale = 1;
        self.scaling.screen = None;
        // SAFETY: the context is current (see the module comment).
        let most = unsafe { self.gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
        self.scaling.most_side = most as u64;
    }

    /// `toadforce_scale` as it was set, and the scale the mode on the
    /// screen has.
    pub fn scale(&self) -> (u32, u32) {
        (self.scaling.wanted, self.scaling.scale)
    }

    /// The screen shows a picture of `size` (`Host::screen`): the scale
    /// it gets is the largest up to `toadforce_scale` the host has a
    /// colour and a depth buffer for.
    pub(super) fn set_screen(&mut self, size: Option<(u32, u32)>) {
        if self.scaling.wanted == 1 || size == self.scaling.screen {
            return;
        }
        self.scaling.screen = size;
        self.scaling.scale = 1;
        // The last mode's copies, but those with pixels of their own.
        let old: Vec<glow::Texture> = self
            .copies
            .extract_if(.., |c| !c.ahead)
            .map(|c| c.texture)
            .collect();
        // SAFETY: the context is current (see the module comment).
        unsafe {
            self.delete_copies(&old);
            self.delete_staging();
        }
        let Some((width, height)) = size else {
            return;
        };
        let wanted = self.scaling.wanted;
        let surface = Surface {
            offset: 0,
            pitch: 4 * width,
            width,
            height,
            format: Format::X8R8G8B8,
        };
        let mut scale = if self.compile_scaled() { wanted } else { 1 };
        // SAFETY: as above.
        while scale > 1
            && !(self.fits(&surface, scale) && unsafe { self.has_room(&surface, scale) })
        {
            scale -= 1;
        }
        self.scaling.scale = scale;
        self.note(match scale == wanted {
            true => format!(
                "[TOADFORCE] toadforce_scale: {width}x{height} is drawn at {scale} times its size"
            ),
            false => format!(
                "[TOADFORCE] toadforce_scale: {width}x{height} is drawn at {scale} times its \
                 size, as {wanted} times is more than this GPU or the renderer's limit allows"
            ),
        });
    }

    /// Whether a copy of `surface` at `scale` is within the host's
    /// largest texture and `MOST_PIXELS`.
    pub(super) fn fits(&self, surface: &Surface, scale: u32) -> bool {
        let most = self.scaling.most_side;
        let [w, h] = [surface.width, surface.height].map(|v| u64::from(v) * u64::from(scale));
        w <= most && h <= most && w * h <= MOST_PIXELS
    }

    /// Whether the host makes a colour and a depth buffer of `surface`
    /// at `scale`.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn has_room(&mut self, surface: &Surface, scale: u32) -> bool {
        let depth = Surface {
            format: Format::D24S8,
            ..*surface
        };
        let broken = self.broken;
        let notes = self.notes.borrow().len();
        // SAFETY: the caller's.
        unsafe {
            self.enter();
            let (colour, one) = self.allocate(surface, scale);
            let (depth_texture, two) = match one == scale {
                true => self.allocate(&depth, scale),
                false => (colour, 1),
            };
            let made = one == scale && two == scale;
            let complete = made && self.attach(colour, Some((depth_texture, depth.format)));
            // Without a framebuffer for them the host draws nothing
            // (`attach`), but at a lower scale it may have one.
            self.broken = broken;
            self.notes.borrow_mut().truncate(notes);
            self.delete_copies(&[colour]);
            if depth_texture != colour {
                self.delete_copies(&[depth_texture]);
            }
            self.leave();
            complete
        }
    }

    /// A texture for a copy of `surface` at `scale`, or at the next lower
    /// one the host has memory for: the texture and its scale. A mode
    /// that has more than that is at the lower one from there on.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn allocate(
        &mut self,
        surface: &Surface,
        scale: u32,
    ) -> (glow::Texture, u32) {
        let gl = Rc::clone(&self.gl);
        let (internal, format, kind) = self.formats(surface.format);
        // SAFETY: the caller's.
        unsafe {
            let texture = gl.create_texture().expect("an OpenGL texture");
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let make = |scale: u32| {
                let (w, h) = ((surface.width * scale) as i32, (surface.height * scale) as i32);
                let none = glow::PixelUnpackData::Slice(None);
                let internal = internal as i32;
                gl.tex_image_2d(glow::TEXTURE_2D, 0, internal, w, h, 0, format, kind, none);
            };
            let mut got = scale;
            while got > 1 {
                // Errors of before aren't this one's.
                for _ in 0..8 {
                    if gl.get_error() == glow::NO_ERROR {
                        break;
                    }
                }
                make(got);
                if gl.get_error() == glow::NO_ERROR {
                    break;
                }
                got -= 1;
            }
            if got == 1 {
                make(1);
            }
            // Only ever down: a copy of the last mode's can ask for more
            // than this mode has (`blt`), and get less than it asked.
            if got < scale.min(self.scaling.scale) {
                self.scaling.scale = got;
                self.note(format!(
                    "[TOADFORCE] toadforce_scale: the GPU has no memory for another surface at \
                     {scale} times its size, so the picture is drawn at {got} times its size"
                ));
            }
            for filter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, filter, glow::NEAREST as i32);
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            (texture, got)
        }
    }

    /// The scale `surface` has by itself: the screen's if it has the
    /// screen's size.
    pub(super) fn scale_of(&self, surface: &Surface) -> u32 {
        let own = Some((surface.width, surface.height)) == self.scaling.screen;
        if own { self.scaling.scale } else { 1 }
    }

    /// Bring the copy `at` to `scale`, or as near below it as the host
    /// has room for. Gives the scale it then has. Its pixels stay those
    /// of the card, in blocks if it had fewer.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn bring(&mut self, at: usize, scale: u32) -> u32 {
        let Copy {
            surface,
            texture: old,
            scale: was,
            ..
        } = self.copies[at];
        if scale == was || (scale > was && !self.fits(&surface, scale)) {
            return was;
        }
        // SAFETY: the caller's.
        unsafe {
            let (texture, scale) = self.allocate(&surface, scale);
            let size = (surface.width, surface.height);
            self.transfer(surface, (old, was), (texture, scale), (0, 0), (0, 0), size);
            let copy = &mut self.copies[at];
            (copy.texture, copy.scale) = (texture, scale);
            if scale == 1 {
                copy.held = Held::default();
            }
            self.delete_copies(&[old]);
            scale
        }
    }

    /// The scale of a draw into `colour` and `depth`: the screen's if
    /// either has its size, as far as the host has room for the copies
    /// they are of, or the card's own.
    pub(super) fn draw_scale(&self, colour: &Surface, depth: Option<&Surface>) -> u32 {
        let own = |s| self.scale_of(s);
        let mut scale = own(colour).max(depth.map_or(1, own));
        let fits = |surface: &Surface, scale| {
            let mut copies = self.copies.iter();
            let copy = copies.find(|c| gpu::within(surface, &c.surface));
            self.fits(copy.map_or(surface, |c| &c.surface), scale)
        };
        while scale > 1 && !(fits(colour, scale) && depth.is_none_or(|d| fits(d, scale))) {
            scale -= 1;
        }
        scale
    }

    /// Bring the copies of `colour` and `depth`, which the host has, to
    /// `scale`, or to the next lower one there is memory for both at.
    /// Gives the scale they then have.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn level(
        &mut self,
        colour: &Surface,
        depth: Option<&Surface>,
        mut scale: u32,
    ) -> u32 {
        // Again after a copy that got less, which the other one then has
        // to come down to.
        loop {
            let asked = scale;
            for surface in std::iter::once(colour).chain(depth) {
                let mut copies = self.copies.iter();
                if let Some(at) = copies.position(|c| gpu::within(surface, &c.surface)) {
                    // SAFETY: the caller's.
                    scale = unsafe { self.bring(at, scale) };
                }
            }
            if scale == asked {
                return scale;
            }
        }
    }

    /// Copy `size` of the card's pixels from `src` of one texture to
    /// `dst` of another, or of the same one where they share none, of
    /// surfaces kept as `surface` is, each with its scale. `surface` is
    /// the one read from.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn transfer(
        &mut self,
        surface: Surface,
        from: (glow::Texture, u32),
        to: (glow::Texture, u32),
        src: (u32, u32),
        dst: (u32, u32),
        size: (u32, u32),
    ) {
        // The host's own copy picks no certain pixel where it makes a
        // picture smaller, or larger by a part.
        if from.1 == to.1 || from.1 == 1 {
            if self.caps.es && from.0 == to.0 {
                // SAFETY: the caller's.
                unsafe { self.copy_within(surface.format, from, src, dst, size) };
                return;
            }
            // SAFETY: the caller's.
            unsafe {
                self.blit(surface.format, (from.0, to.0), &[[src, dst, size]], (from.1, to.1));
            }
            return;
        }
        if !self.read_rows(from.0, from.1, &surface, (src.1, src.1 + size.1)) {
            return;
        }
        let bytes = surface.format.bytes() as usize;
        let row = surface.width as usize * bytes;
        let part = src.0 as usize * bytes..(src.0 + size.0) as usize * bytes;
        let rows = self.read_bytes.chunks_exact(row);
        let pixels: Vec<u8> = rows.flat_map(|r| &r[part.clone()]).copied().collect();
        let pixels = self.texture_pixels(surface.format, pixels);
        // SAFETY: the caller's. `read_rows` left OpenGL's reset state.
        unsafe {
            self.enter();
            self.put(surface.format, to, dst, size, &[(0, 0, size.0, size.1)], &pixels);
        }
    }

    /// Put `parts` of a rectangle of `size` of the card's pixels at
    /// `place` of a copy of `format`, whose texture and scale are `to`.
    /// `pixels` are the rectangle's, as the host takes them.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn put(
        &mut self,
        format: Format,
        to: (glow::Texture, u32),
        place: (u32, u32),
        size: (u32, u32),
        parts: &[Part],
        pixels: &[u8],
    ) {
        let (texture, scale) = to;
        let (_, layout, kind) = self.formats(format);
        if scale == 1 {
            let gl = &*self.gl;
            // The bytes of a pixel as the texture takes it.
            let bytes = pixels.len() / (size.0 * size.1).max(1) as usize;
            // SAFETY: the caller's.
            unsafe { gl.bind_texture(glow::TEXTURE_2D, Some(texture)) };
            for &(left, top, w, h) in parts {
                let at = (top * size.0 + left) as usize * bytes;
                let part = &pixels[at..at + (w * h) as usize * bytes];
                let data = glow::PixelUnpackData::Slice(Some(part));
                let (x, y) = ((place.0 + left) as i32, (place.1 + top) as i32);
                let (w, h) = (w as i32, h as i32);
                // SAFETY: the caller's.
                unsafe {
                    gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, layout, kind, data);
                }
            }
            return;
        }
        // SAFETY: the caller's.
        unsafe {
            let staging = self.staging(format, size);
            let (w, h) = (size.0 as i32, size.1 as i32);
            let data = glow::PixelUnpackData::Slice(Some(pixels));
            self.gl
                .tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, layout, kind, data);
            let rects: Vec<_> = parts
                .iter()
                .map(|&(x, y, w, h)| [(x, y), (place.0 + x, place.1 + y), (w, h)])
                .collect();
            self.blit(format, (staging, texture), &rects, (1, scale));
        }
    }

    /// The staging texture for pixels of `format`, of at least `size`,
    /// bound.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn staging(&mut self, format: Format, size: (u32, u32)) -> glow::Texture {
        let internal = self.formats(format).0;
        let had = self.scaling.staging.get(&internal).copied();
        // SAFETY: the caller's.
        unsafe {
            let large = |(_, had): &(_, (u32, u32))| had.0 >= size.0 && had.1 >= size.1;
            if let Some((texture, _)) = had.filter(large) {
                self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                return texture;
            }
            let mut size = size;
            if let Some((old, had)) = had {
                size = (size.0.max(had.0), size.1.max(had.1));
                self.gl.delete_texture(old);
            }
            let surface = Surface {
                offset: 0,
                pitch: 4 * size.0,
                width: size.0,
                height: size.1,
                format,
            };
            let (texture, _) = self.allocate(&surface, 1);
            self.scaling.staging.insert(internal, (texture, size));
            texture
        }
    }

    unsafe fn delete_staging(&mut self) {
        let gl = &*self.gl;
        // SAFETY: the caller's, and the objects are this host's.
        unsafe {
            for (_, (texture, _)) in self.scaling.staging.drain() {
                gl.delete_texture(texture);
            }
            self.scaling.picked.delete(gl);
        }
    }

    /// Delete what the scaling has in the context.
    ///
    /// # Safety
    ///
    /// The context is current.
    pub(super) unsafe fn delete_scaling(&mut self) {
        // SAFETY: the caller's.
        unsafe {
            self.delete_staging();
            if let Some(program) = self.scaling.program.take() {
                self.gl.delete_program(program.program);
            }
        }
    }

    /// Make `convert_scaled` unless it is there. False where the host
    /// doesn't compile it.
    fn compile_scaled(&mut self) -> bool {
        if self.scaling.program.is_none() {
            let text = convert_scaled();
            let made =
                compile::<Convert>(&self.gl, self.glsl, "ToadForce", CONVERT_VERTEX, &text, &[]);
            // `compile` leaves the program in use.
            // SAFETY: the context is current (see the module comment).
            unsafe { self.gl.use_program(None) };
            match made {
                Ok(program) => self.scaling.program = Some(program),
                Err(e) => self.note(format!("[TOADFORCE] {e}")),
            }
        }
        self.scaling.program.is_some()
    }

    /// `read_rows` of a copy at `scale`, more than 1: the pixel `pick`
    /// gives of each block.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn read_scaled(
        &mut self,
        (texture, scale): (glow::Texture, u32),
        surface: &Surface,
        rows: (u32, u32),
        pixels: &mut Vec<u8>,
    ) -> bool {
        let (w, h) = (surface.width, rows.1 - rows.0);
        let (_, format, kind) = self.formats(surface.format);
        // SAFETY: the caller's.
        unsafe {
            if surface.format.in_mask(super::super::caps::DEPTH_FORMATS) {
                // A shader has no way to write stencil: every pixel
                // comes back, and the processor picks.
                let bytes = surface.format.bytes();
                let mut all = vec![0; (w * h * scale * scale * bytes) as usize];
                if self.caps.es {
                    let area = ((w * scale) as i32, (rows.0 * scale, rows.1 * scale));
                    if !self.read_depth(texture, surface.format, area, &mut all) {
                        return false;
                    }
                } else {
                    self.attach_depth(texture, surface.format);
                    let [x, y, w, h] = [0, rows.0, w, h].map(|v| (v * scale) as i32);
                    readback::read_rows(&self.gl, (x, y, w, h), format, kind, &mut all);
                }
                let pick = pick(self.scaling.half_centre, scale);
                *pixels = picked_of_blocks(&all, surface.width, scale, pick, bytes);
                return true;
            }
            let gl = Rc::clone(&self.gl);
            let size = (w as i32, h as i32);
            let Some(buffer) = self.scaling.picked.bind(&gl, size) else {
                return false;
            };
            gl.active_texture(glow::TEXTURE0 + SCRATCH_UNIT);
            gl.viewport(0, 0, size.0, size.1);
            let Some(uniforms) = self.scaling.use_with(&gl, (1, scale, rows.0)) else {
                return false;
            };
            gl.uniform_1_i32(uniforms.mode.as_ref(), 0);
            gl.uniform_1_i32(uniforms.ramp_on.as_ref(), 0);
            gl.bind_vertex_array(Some(self.plain));
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            gl.read_buffer(glow::COLOR_ATTACHMENT0);
            let rect = (0, 0, size.0, size.1);
            let order = if self.caps.es { glow::RGBA } else { glow::BGRA };
            readback::read_rows(&gl, rect, order, glow::UNSIGNED_BYTE, pixels);
            true
        }
    }

    /// The pixels of rows `rows` of `surface`, read just now into
    /// `read_bytes`, are what its scaled copy `at` has.
    pub(super) fn hold_read(&mut self, at: usize, surface: &Surface, rows: (u32, u32)) {
        let copy = &mut self.copies[at];
        if copy.scale == 1 || copy.surface.width != surface.width {
            return;
        }
        let row = (copy.surface.width * copy.surface.format.bytes()) as usize;
        let held = &mut copy.held;
        held.pixels.resize(row * copy.surface.height as usize, 0);
        let (from, to) = (rows.0 as usize * row, rows.1 as usize * row);
        held.pixels[from..to].copy_from_slice(&self.read_bytes);
        // One band: another one that touches it makes it larger.
        let touch = held.rows.0 <= rows.1 && rows.0 <= held.rows.1;
        held.rows = match touch && held.rows.0 < held.rows.1 {
            true => (held.rows.0.min(rows.0), held.rows.1.max(rows.1)),
            false => rows,
        };
    }

    /// Put `rect` of card memory into the scaled copy `at`: only the
    /// pixels that aren't the copy's already, where they are known, and
    /// the whole of it where they aren't. `most` is how many pixels may
    /// change: with more, nothing is put, and it gives false.
    ///
    /// Only the pixels that changed, and not those around them too: a
    /// letter the processor writes over a scene then has the card's
    /// pixels for its own and the host's right up to it. Changes of more
    /// than `KEYED_RUNS` rectangles go in as whole tiles (`tiles`).
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    pub(super) unsafe fn put_changed(
        &mut self,
        at: usize,
        rect: &Rect,
        memory: &[u8],
        most: u64,
    ) -> bool {
        let Copy {
            surface,
            texture,
            scale,
            ..
        } = self.copies[at];
        let bytes = surface.format.bytes();
        let pixels = rect_rows(&surface, rect, memory);
        let row = (surface.width * bytes) as usize;
        let span = (rect.left * bytes) as usize..((rect.left + rect.width) * bytes) as usize;
        let held = &mut self.copies[at].held;
        held.pixels.resize(row * surface.height as usize, 0);
        let known = held.has((rect.top, rect.top + rect.height));
        let whole = vec![(0, 0, rect.width, rect.height)];
        let mut parts = whole;
        if known {
            let old: Vec<u8> = held.pixels[rect.top as usize * row..]
                .chunks_exact(row)
                .take(rect.height as usize)
                .flat_map(|r| &r[span.clone()])
                .copied()
                .collect();
            parts = changed_parts(&old, &pixels, rect.width, bytes);
            self.scaling.compared += 1;
            self.scaling.compared_rows += u64::from(rect.height);
            if parts.len() > KEYED_RUNS {
                parts = tiles(&parts, (rect.width, rect.height));
            }
        }
        let changed: u64 = parts.iter().map(|p| u64::from(p.2 * p.3)).sum();
        if changed > most {
            return false;
        }
        self.scaling.replaced += changed;
        for (y, new) in pixels.chunks_exact(span.len()).enumerate() {
            let at = (rect.top as usize + y) * row;
            held.pixels[at + span.start..at + span.end].copy_from_slice(new);
        }
        if parts.is_empty() {
            return true;
        }
        let pixels = self.texture_pixels(surface.format, pixels);
        let (place, size) = ((rect.left, rect.top), (rect.width, rect.height));
        // SAFETY: the caller's.
        unsafe { self.put(surface.format, (texture, scale), place, size, &parts, &pixels) };
        true
    }

    /// Card memory has every pixel of the copy `at`, and the copy what
    /// `held` has of them.
    pub(super) fn hold_all(&mut self, at: usize) {
        let height = self.copies[at].surface.height;
        self.copies[at].held.rows = (0, height);
    }

    /// Fill the scaled copy `at` from card memory for the screen
    /// (`Host::shows`), unless most of it is new: that is a film or a
    /// picture the processor draws, which is as good from card memory,
    /// and the copy then knows nothing, so the next frame doesn't
    /// compare it.
    pub(super) fn refresh(&mut self, at: usize, memory: &[u8], pages: &Pages) -> bool {
        let surface = self.copies[at].surface;
        if !self.copies[at].held.has((0, surface.height)) {
            return false;
        }
        let all = u64::from(surface.width) * u64::from(surface.height);
        // SAFETY: the context is current (see the module comment).
        unsafe {
            self.enter();
            let done = self.put_changed(at, &all_of(&surface), memory, all / 2);
            self.leave();
            if !done {
                self.copies[at].held.forget();
                return false;
            }
        }
        self.uploads += 1;
        self.changes += 1;
        let copy = &mut self.copies[at];
        copy.stamp = pages.stamp(gpu::range(&surface));
        copy.version = self.changes;
        true
    }

    /// The counts for the status.
    pub(super) fn scaling_status(&self) -> serde_json::Value {
        let s = &self.scaling;
        serde_json::json!({
            "wanted": s.wanted,
            "scale": s.scale,
            "surfaces": self.copies.iter().filter(|c| c.scale > 1).count(),
            "compares": s.compared,
            "compared_rows": s.compared_rows,
            "replaced_pixels": s.replaced,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_that_changed_are_rectangles() {
        let old = vec![0u8; 6 * 5 * 2];
        let mut new = old.clone();
        // A box of 2 by 3 at 1, 1, and a pixel at 5, 2.
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2), (1, 3), (2, 3), (5, 4)] {
            new[(y * 6 + x) * 2] = 1;
        }
        let parts = changed_parts(&old, &new, 6, 2);
        assert_eq!(parts, [(1, 1, 2, 3), (5, 4, 1, 1)]);
        assert!(changed_parts(&old, &old, 6, 2).is_empty());
        // A row between two equal runs keeps them apart.
        let mut new = old.clone();
        new[0] = 1;
        new[2 * 6 * 2] = 1;
        assert_eq!(
            changed_parts(&old, &new, 6, 2),
            [(0, 0, 1, 1), (0, 2, 1, 1)]
        );
    }

    #[test]
    fn tiles_cover_what_changed_and_stay_inside() {
        let parts = [(7, 0, 2, 1), (19, 9, 1, 1)];
        assert_eq!(tiles(&parts, (20, 10)), [(0, 0, 16, 8), (16, 8, 4, 2)]);
    }

    #[test]
    fn one_pixel_of_each_block_is_picked() {
        // 2 by 2 blocks of 2 by 2 pixels of one byte.
        let pixels: Vec<u8> = (0..16).collect();
        assert_eq!(picked_of_blocks(&pixels, 2, 2, 0, 1), [0, 2, 8, 10]);
        assert_eq!(picked_of_blocks(&pixels, 2, 2, 1, 1), [5, 7, 13, 15]);
        // A block of 3 by 3 pixels of two bytes, and its middle one.
        let pixels: Vec<u8> = (0..18).collect();
        assert_eq!(picked_of_blocks(&pixels, 1, 3, 1, 2), [8, 9]);
    }

    /// The strips of a triangle, as their vertices' places and first
    /// two coordinates, which are the place they are the values of.
    fn strips(corners: [(f32, f32); 3], half_centre: bool) -> Vec<((f32, f32), (f32, f32))> {
        let triangle = corners.map(|(x, y)| {
            let q = 0.5 + x / 1280.0;
            gpu::Vertex {
                place: [x, y, 0.5, q],
                diffuse: [255; 4],
                specular: [0; 4],
                tex: [[x / q, y / q, 0.0, 1.0]; pipeline::SLOTS],
            }
        });
        let mut out = Vec::new();
        add_strips(&triangle, half_centre, [640, 480], &mut out);
        let number = |v: &[u8], at: usize| f32::from_ne_bytes(v[at..at + 4].try_into().unwrap());
        let vertices = out.as_chunks::<{ gpu::Vertex::BYTES }>().0.iter();
        vertices
            .map(|v| {
                let [x, y, q, u, t] = [0, 4, 12, 24, 28].map(|at| number(v, at));
                ((x, y), (u * q, t * q))
            })
            .collect()
    }

    #[test]
    fn a_side_short_of_the_edge_gets_a_strip_to_it() {
        for half_centre in [false, true] {
            let centre = if half_centre { 639.5 } else { 639.0 };
            let bottom = if half_centre { 479.5 } else { 479.0 };
            let near = |got: (f32, f32), want: (f32, f32)| {
                (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3
            };
            // The right side of a quad, wide or narrow, whose upper end
            // keeps its y. The lower one is in the corner, where the
            // strip of the bottom side starts too.
            for left in [10.0, 638.0] {
                let (a, b, c) = ((639.55, 100.0), (639.55, 479.55), (left, 479.55));
                let (far_a, far_b, far_c) = ((640.0, 100.0), (640.0, 480.0), (left, 480.0));
                let got = strips([(left, 100.0), a, b], half_centre);
                let places: Vec<_> = got.iter().map(|&(place, _)| place).collect();
                assert_eq!(places, [a, b, far_b, a, far_b, far_a]);
                for (place, of) in got {
                    let want = (centre, place.1.min(bottom));
                    assert!(near(of, want), "{of:?} for {want:?}");
                }
                let got = strips([(left, 100.0), b, c], half_centre);
                let places: Vec<_> = got.iter().map(|&(place, _)| place).collect();
                assert_eq!(places, [b, c, far_c, b, far_c, far_b]);
                for (place, of) in got {
                    let want = (place.0.min(centre), bottom);
                    assert!(near(of, want), "{of:?} for {want:?}");
                }
            }
            // A thin triangle's values stay between its own.
            let thin = [(0.0, 0.0), (639.55, 300.0), (639.55, 300.1)];
            for (_, (x, y)) in strips(thin, half_centre) {
                assert!((0.0..639.6).contains(&x) && (0.0..300.2).contains(&y));
            }
            // One vertex near the edge, a side on the last centre or on
            // the edge, and triangles that don't reach the centre.
            for corners in [
                [(10.0, 100.0), (639.55, 50.0), (600.0, 90.0)],
                [(10.0, 100.0), (centre, 50.0), (centre, 90.0)],
                [(10.0, 100.0), (640.0, 50.0), (640.0, 90.0)],
                [(700.0, 100.0), (639.55, 50.0), (639.55, 90.0)],
                [(639.6, 100.0), (639.55, 50.0), (639.55, 90.0)],
            ] {
                assert_eq!(strips(corners, half_centre), []);
            }
        }
    }

    /// The host's pixel `i` samples at (i + 1/2) / scale - `shift` of
    /// the card's coordinates. The picked pixel of a block samples at
    /// the card pixel's centre, and all of a block's in the pixel's own
    /// width from its left side, so a picture from 0 to the screen's
    /// width covers every host pixel.
    #[test]
    fn a_block_samples_at_the_cards_centre_and_inside_its_pixel() {
        for half_centre in [false, true] {
            let centre = if half_centre { 0.5 } else { 0.0 };
            assert_eq!(shift(half_centre, 1), 0.5 - centre);
            for scale in 1..=4 {
                let at = |i: u32| (i as f32 + 0.5) / scale as f32 - shift(half_centre, scale);
                let picked = at(pick(half_centre, scale));
                assert!((picked - centre).abs() < 1e-6, "{half_centre} at {scale}");
                for i in 0..scale {
                    assert!((-1e-6..0.99).contains(&at(i)), "{half_centre} at {scale}: {i}");
                }
            }
        }
    }
}
