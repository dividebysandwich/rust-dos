//! The commands of a Banshee's or Voodoo3's 2D engine that the OpenGL
//! renderer draws, where bytes they touch are newer there than in the
//! card's memory: rectangle fills and screen to screen copies whose
//! pixels are one value or the source's (`blit2d::Plan`). A fill of one
//! of the 3D buffers, or a copy between colour buffers, goes into the
//! renderer's pictures of them at its resolution, and the rows it draws
//! stay newer on the GPU (`gpu_draw_buffer`). One into other memory is
//! a 2D operation in the renderer's copy of the memory (`gpu_blit`),
//! from a colour buffer's picture or from that memory. The engine draws
//! everything else in the card's memory, after the bytes it touches are
//! read back (`banshee_2d_write`).

use super::blit2d::{Op, Plan, Unplanned};
use crate::voodoo::Voodoo;
use crate::voodoo::blit::rgb888;
use crate::voodoo::mirror::{
    Blit, BlitSource, BufferCopy, BufferKey, Command, Convert, Fill, LayoutKey, Plane,
};

/// Where a surface of the engine's lies among the 3D buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// A colour buffer, by its word offset (as `Draw`'s `dest`).
    Colour(u32),
    /// The auxiliary buffer.
    Aux,
    /// Elsewhere: in no buffer, or in a buffer's bytes otherwise than as
    /// its pixels.
    Elsewhere,
}

/// Where pixels `rect` (left, top, right, bottom) of `plane` lie: in
/// one of `key`'s buffers if the plane is that buffer's pixels, 16 bits
/// each from its first byte, its rows as the buffer's, and the rectangle
/// is within the buffer.
fn place(key: &LayoutKey, plane: &Plane, [_, _, right, bottom]: [u32; 4]) -> Place {
    let same = |b: &BufferKey| {
        plane.start == b.at
            && plane.bpp == 2
            && plane.tiled == b.stride.tiled
            && plane.stride as usize == b.stride.words * 2
    };
    let colour = key.colors().map(|b| (b, Place::Colour(b.at / 2)));
    let aux = key.aux.is_some().then_some((&key.aux, Place::Aux));
    colour
        .chain(aux)
        .find(|&(b, _)| same(b))
        .filter(|&(b, _)| right <= b.width && bottom <= key.height)
        .map_or(Place::Elsewhere, |(_, place)| place)
}

impl Voodoo {
    /// Draw on the GPU the command that writing `data` to 2D register
    /// `reg` runs, whose footprint is `spans`, if bytes there are newer on
    /// the GPU and it can be drawn there exactly. True if it was: the
    /// engine then stands where the command leaves it. False leaves the
    /// write to the caller, with nothing changed.
    ///
    /// Where the program reads or writes those bytes (they are hot), the
    /// command is left to the CPU: drawn there it costs less than on the
    /// GPU with a read back after it.
    pub(super) fn banshee_2d_gpu(
        &mut self,
        reg: u32,
        data: u32,
        spans: &[Option<(u32, u32)>; 2],
    ) -> bool {
        let tracker = &self.gpu.get_mut().tracker;
        let touched = || spans.iter().flatten().copied();
        let newer = touched().any(|(a, b)| tracker.buffers_in(a, b) || tracker.gpu_in(a, b));
        if !newer {
            return false;
        }
        let size = self.fbi.ram.bytes() as u32;
        let Some(plan) = self
            .banshee
            .as_ref()
            .map(|b| b.engine.plan(reg, data, size))
        else {
            return false;
        };
        let drawn = match plan {
            Err(Unplanned::NoCommand) => return false,
            Err(why) => Err(why.name()),
            Ok(plan) => self.gpu_draw_planned(&plan, spans),
        };
        let gpu = self.gpu.get_mut();
        let counts = &mut gpu.engine_counts;
        match drawn {
            Err(why) => {
                *counts.left.entry(why).or_default() += 1;
                false
            }
            Ok((how, format)) => {
                *counts.drawn.entry(how).or_default() += 1;
                *counts.formats.entry(format).or_default() += 1;
                gpu.engine += 1;
                if let Some(b) = &mut self.banshee {
                    b.engine.skip(reg, data);
                }
                self.display_dirty = true;
                true
            }
        }
    }

    /// Draw `plan`, whose footprint is `spans`, on the GPU unless the
    /// program reads or writes those bytes: how it was drawn and the
    /// destination's format, or why it wasn't (`EngineCounts`).
    fn gpu_draw_planned(
        &mut self,
        plan: &Plan,
        spans: &[Option<(u32, u32)>; 2],
    ) -> Result<(&'static str, String), &'static str> {
        let Some(key) = self.mirror_layout() else {
            return Err("no_layout");
        };
        let gpu = self.gpu.get_mut();
        if spans
            .iter()
            .flatten()
            .any(|&(a, b)| gpu.tracker.hot_in(a, b))
        {
            gpu.hot += 1;
            return Err("hot");
        }
        let how = self.gpu_draw_plan(&key, plan)?;
        let layout = if plan.dst.tiled { "tiled" } else { "linear" };
        Ok((how, format!("{} bpp {layout}", 8 * plan.dst.bpp)))
    }

    /// Draw `plan` on the GPU, in the layout `key` the recording has: how
    /// it was drawn, or why it wasn't.
    fn gpu_draw_plan(
        &mut self,
        key: &LayoutKey,
        plan: &Plan,
    ) -> Result<&'static str, &'static str> {
        let done = |drawn: bool, how, why| if drawn { Ok(how) } else { Err(why) };
        let [left, top, right, bottom] = plan.rect;
        let (width, height) = (right - left, bottom - top);
        // The source's pixels, as a rectangle like the destination's.
        let src = match plan.op {
            Op::Copy { src, from: [x, y] } => Some((src, [x, y, x + width, y + height])),
            Op::Fill(_) => None,
        };
        let from = src.map(|(plane, rect)| place(key, &plane, rect));
        // A `Fill`'s and a `BufferCopy`'s rectangle.
        let rect = [left, right, top, bottom];
        match (place(key, &plan.dst, plan.rect), plan.op) {
            (Place::Colour(dest), Op::Fill(value)) => {
                let fill = Fill {
                    dest,
                    rect,
                    color: Some(rgb888(value as u16)),
                    aux: None,
                    alpha_planes: false,
                    pattern: None,
                };
                let drawn = self.gpu_draw_buffer(Command::Fill(fill), Some(dest), (top, bottom));
                done(drawn, "fill_buffer", "renderer")
            }
            (Place::Aux, Op::Fill(value)) => {
                // A depth clear goes with the colour buffer drawn into,
                // as a fastfill's does.
                if self.gpu_colour_hot(key) {
                    return Err("colour_hot");
                }
                // The renderer clears its depth buffer through a colour
                // buffer's picture, which has it.
                let Some(colour) = key.colors().next() else {
                    return Err("no_colour_buffer");
                };
                let fill = Fill {
                    dest: colour.at / 2,
                    rect,
                    color: None,
                    aux: Some(value as u16),
                    alpha_planes: false,
                    pattern: None,
                };
                let drawn = self.gpu_draw_buffer(Command::Fill(fill), None, (top, bottom));
                done(drawn, "fill_depth", "renderer")
            }
            (Place::Colour(to), Op::Copy { from: at, .. }) => {
                let Some(Place::Colour(from)) = from else {
                    return Err("copy_into_buffer");
                };
                let copy = BufferCopy {
                    from,
                    to,
                    src: at,
                    rect,
                };
                let drawn = self.gpu_draw_buffer(Command::Copy(copy), Some(to), (top, bottom));
                done(drawn, "copy_buffer", "renderer")
            }
            (Place::Aux, Op::Copy { .. }) => Err("depth_copy"),
            (Place::Elsewhere, op) => {
                let i = |v: u32| v as i32;
                let area = [left, top, right, bottom].map(i);
                let (source, convert, how) = match (op, src, from) {
                    (Op::Fill(value), _, _) => {
                        (BlitSource::Fill(value), Convert::None, "blit_fill")
                    }
                    // The renderer's picture is 8 bits a channel.
                    (_, Some((_, rect)), Some(Place::Colour(buffer))) => {
                        let rect = rect.map(i);
                        let source = BlitSource::Buffer { buffer, rect };
                        (source, Convert::Narrow, "blit_from_buffer")
                    }
                    (_, Some((plane, rect)), Some(Place::Elsewhere)) => {
                        let rect = rect.map(i);
                        let source = BlitSource::Memory { plane, rect };
                        (source, Convert::None, "blit_from_memory")
                    }
                    _ => return Err("copy_from_depth"),
                };
                let drawn = self.gpu_blit(Blit {
                    dst: plan.dst,
                    area,
                    rects: vec![area],
                    src: source,
                    convert,
                    mirror: [false; 2],
                    src_key: None,
                    dst_key: None,
                });
                done(drawn, how, "blit_refused")
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::blit2d::tests::Numbers;
    use super::super::render3d::tests::{
        A, B, float, gpu_only, mirrored, rectangle, reg3d, textured_from,
    };
    use super::super::render3d::{
        AUX_BUFFER_ADDR, AUX_BUFFER_STRIDE, COL_BUFFER_ADDR, COL_BUFFER_STRIDE,
    };
    use crate::voodoo::gpu::{GpuLink, Model, ModelRenderer};
    use crate::voodoo::mirror::{Frame, Plane};
    use crate::voodoo::raster::Stride;
    use crate::voodoo::regs::{
        CLIP_LEFT_RIGHT, CLIP_LOW_Y_HIGH_Y, FASTFILL_CMD, FBZ_MODE, FSTART_Z, ZA_COLOR,
    };
    use crate::voodoo::{Now, Voodoo};
    use std::cell::RefCell;
    use std::rc::Rc;

    const AUX: u32 = 0x40_0000;
    /// Memory outside the 3D buffers, 16 bits a pixel and 1280 bytes a
    /// row (or 10 tiles), and 32 bits a pixel and 2560 bytes (20 tiles).
    const DESKTOP: u32 = 0x60_0000;
    const WIDE: u32 = 0x70_0000;

    /// The 2D engine's dstBaseAddr and dstFormat for a surface at `base`
    /// with `bpp` bytes a pixel and 640 pixels a row, linear or tiled.
    fn surface(base: u32, bpp: u32, tiled: bool) -> (u32, u32) {
        let format = if bpp == 2 { 3 << 16 } else { 5 << 16 };
        match tiled {
            true => (base | 1 << 31, format | (640 * bpp / 128)),
            false => (base, format | (640 * bpp)),
        }
    }

    /// A card whose renderer is `model`, as `gpu_card` has it: colour
    /// buffers of 640 by 64 at A and B and a depth buffer at `AUX`, in
    /// tiles if `tiled`.
    pub(crate) fn model_card(model: &Rc<RefCell<Model>>, tiled: bool) -> Voodoo {
        card_with(Box::new(ModelRenderer(Rc::clone(model))), tiled)
    }

    /// The same card with `link` for its renderer.
    fn card_with(link: Box<dyn GpuLink>, tiled: bool) -> Voodoo {
        let mut v = mirrored();
        v.set_software_picture(false);
        v.set_gpu_link(Some(link));
        v.set_gpu_reads(true);
        let stride = if tiled { 1 << 15 | 10 } else { 1280 };
        reg3d(&mut v, COL_BUFFER_STRIDE, stride);
        reg3d(&mut v, AUX_BUFFER_ADDR, AUX);
        reg3d(&mut v, AUX_BUFFER_STRIDE, stride);
        reg3d(&mut v, CLIP_LEFT_RIGHT, 640);
        reg3d(&mut v, CLIP_LOW_Y_HIGH_Y, 64);
        reg3d(&mut v, ZA_COLOR, 0xFFFF);
        v
    }

    /// A frame drawn into `buffer` as `draw_frame` draws it, but left
    /// unshown, by the renderer, which gets it.
    pub(crate) fn frame(v: &mut Voodoo, model: &Rc<RefCell<Model>>, buffer: u32) {
        if let Some(frame) = unshown_frame(v, buffer) {
            model.borrow_mut().apply(&frame.commands);
        }
    }

    /// A frame drawn into `buffer` as `draw_frame` draws it, but left
    /// unshown: what the renderer is to draw of it.
    fn unshown_frame(v: &mut Voodoo, buffer: u32) -> Option<Frame> {
        reg3d(v, COL_BUFFER_ADDR, buffer);
        reg3d(v, FBZ_MODE, 1 << 10);
        reg3d(v, FASTFILL_CMD, 0);
        reg3d(v, FBZ_MODE, 1 | 1 << 4 | 3 << 5 | 1 << 9 | 1 << 10);
        float(v, FSTART_Z, 1000.0);
        rectangle(v, (0.0, 0.0, 640.0, 64.0), (200.0, 30.0, 60.0));
        v.take_mirror()
    }

    /// A fill or a copy (`command`, a raster operation and a command
    /// number) of `size` pixels at `to` of `dst`, from `from` of `src`,
    /// within the whole of clip 0.
    #[allow(clippy::too_many_arguments)]
    fn command_2d(
        v: &mut Voodoo,
        command: u32,
        dst: (u32, u32),
        src: (u32, u32),
        to: (u32, u32),
        from: (u32, u32),
        size: (u32, u32),
        colour: u32,
    ) {
        for (reg, value) in [
            (0x08, 0),
            (0x0C, 0x0FFF_0FFF),
            (0x10, dst.0),
            (0x14, dst.1),
            (0x34, src.0),
            (0x54, src.1),
            (0x64, colour),
            (0x5C, from.1 << 16 | from.0),
            (0x68, size.1 << 16 | size.0),
            (0x6C, to.1 << 16 | to.0),
            (0x70, command | 1 << 8),
        ] {
            v.banshee_2d_write(reg, value);
        }
    }

    const FILL: u32 = 0xCC << 24 | 5;
    const COPY: u32 = 0xCC << 24 | 1;

    /// Pixel (`x`, `y`) of the 16-bit surface at `base` in the memory, its
    /// rows as the buffers' (`tiled`), read back first.
    fn memory_pixel(v: &Voodoo, base: u32, tiled: bool, (x, y): (u32, u32)) -> u16 {
        let stride = Stride {
            words: if tiled { 10 * 2048 } else { 640 },
            tiled,
        };
        let at = base as usize / 2 + stride.row(y as usize) + stride.col(x as usize);
        v.frame_buffer().get(at)
    }

    fn status(v: &Voodoo) -> serde_json::Value {
        v.describe(Now::default())
    }

    #[test]
    fn a_buffer_filled_every_frame_stays_on_the_gpu() {
        // A game that clears its buffers with the 2D engine before it
        // draws them (Moto Racer): the fill goes into the renderer's
        // picture of the buffer, nothing is read back, and the frames
        // after it are the renderer's alone. Read back, the memory has
        // the renderer's last frame, and a fill after it.
        for tiled in [false, true] {
            let model = Rc::default();
            let mut v = model_card(&model, tiled);
            let a = surface(A, 2, tiled);
            for n in 1..=4 {
                command_2d(&mut v, FILL, a, a, (0, 0), (0, 0), (640, 64), 0x1234);
                frame(&mut v, &model, A);
                assert_eq!(gpu_only(&v), 3 * n, "frame {n}, tiled {tiled}");
            }
            command_2d(&mut v, FILL, a, a, (8, 4), (0, 0), (2, 1), 0xF800);
            // The first fill came before the renderer drew anything, and
            // went into the memory.
            let s = status(&v);
            assert_eq!(s["gpu_read_backs"], 0, "tiled {tiled}: {s}");
            assert_eq!(s["gpu_2d"]["engine_commands"], 4, "tiled {tiled}: {s}");
            for (x, y) in [(0, 0), (7, 4), (10, 4), (639, 63)] {
                let picture = model.borrow().pixel(Some(A / 2), x, y);
                assert_eq!(memory_pixel(&v, A, tiled, (x, y)), picture, "{x} {y}");
            }
            for x in [8, 9] {
                assert_eq!(memory_pixel(&v, A, tiled, (x, 4)), 0xF800, "{x}");
            }
        }
    }

    #[test]
    fn a_buffer_loaded_from_a_32_bit_surface_stays_on_the_gpu() {
        // Direct3D's shadow of a 32-bit back buffer loaded from it after
        // a flip (`ddraw::d3d::shadow`): the renderer's picture of the
        // buffer gets the surface's pixels, cut to 5-6-5, from its copy
        // of the memory, and nothing is read back for it. Read back, the
        // memory has them.
        let model = Rc::default();
        let mut v = model_card(&model, false);
        frame(&mut v, &model, A);
        let pixel = |x: u32, y: u32| (x * 0x01_0305 + y * 0x07_0B0D) | 0xFF00_0000;
        let rows: Vec<u8> = (0..64)
            .flat_map(|y| (0..640).flat_map(move |x| pixel(x, y).to_le_bytes()))
            .collect();
        v.banshee_memory_write(WIDE, &rows);
        let plane = Plane {
            start: WIDE,
            stride: 2560,
            bpp: 4,
            tiled: false,
        };
        assert!(v.gpu_load_buffer(plane, A, 640, 64));
        assert_eq!(status(&v)["gpu_read_backs"], 0);
        for (x, y) in [(0, 0), (5, 9), (639, 63)] {
            let p = pixel(x, y);
            let want = ((p >> 19 & 31) << 11 | (p >> 10 & 63) << 5 | (p >> 3 & 31)) as u16;
            assert_eq!(memory_pixel(&v, A, false, (x, y)), want, "{x} {y}");
        }
        // A buffer the renderer doesn't draw there isn't loaded.
        assert!(!v.gpu_load_buffer(plane, A + 2, 640, 64));
    }

    #[test]
    fn a_buffer_stored_into_a_32_bit_surface_goes_to_the_gpu() {
        // Direct3D's store of a shadow into its 32-bit surface
        // (`ddraw::d3d::shadow`), from the renderer's picture of the
        // buffer: a pixel of the surface whose top 5-6-5 bits are the
        // buffer's keeps its own, and the others get the buffer's,
        // widened, under the surface's top byte. Nothing is read back for
        // it. With `voodoo_readback=exact` the program gets the buffer
        // drawn in software, and the CPU stores that.
        let model = Rc::default();
        let mut v = model_card(&model, false);
        frame(&mut v, &model, A);
        let widen = |p: u16| {
            let p = u32::from(p);
            let (r, g, b) = (p >> 11, p >> 5 & 63, p & 31);
            (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
        };
        let drawn = |x: u32, y: u32| widen(model.borrow().pixel(Some(A / 2), x, y));
        // Even columns hold the buffer's pixels with more bits below
        // them, odd ones other pixels.
        let surface = |x: u32, y: u32| match x % 2 {
            0 => 0x5A00_0000 | drawn(x, y) | 0x07_0307,
            _ => 0x5A00_0000 | !drawn(x, y) & 0xFF_FFFF,
        };
        let rows: Vec<u8> = (0..64)
            .flat_map(|y| (0..640).flat_map(move |x| surface(x, y).to_le_bytes()))
            .collect();
        v.banshee_memory_write(WIDE, &rows);
        let plane = Plane {
            start: WIDE,
            stride: 2560,
            bpp: 4,
            tiled: false,
        };
        assert!(v.gpu_store_buffer(plane, A, 640, 64));
        assert_eq!(status(&v)["gpu_read_backs"], 0);
        let memory = v.frame_buffer().to_bytes();
        for (x, y) in [(0, 0), (1, 0), (6, 9), (5, 9), (638, 63), (639, 63)] {
            let at = (WIDE + y * 2560 + x * 4) as usize;
            let got = u32::from_le_bytes(memory[at..at + 4].try_into().unwrap());
            let want = match x % 2 {
                0 => surface(x, y),
                _ => 0x5A00_0000 | drawn(x, y),
            };
            assert_eq!(got, want, "{x} {y}");
        }
        v.set_gpu_reads(false);
        assert!(!v.gpu_store_buffer(plane, A, 640, 64));
    }

    #[test]
    fn a_buffer_read_once_and_filled_every_frame_goes_back_to_the_gpu() {
        // A game that clears its buffers with the 2D engine reads a pixel
        // of one twice in a frame, once: the buffer turns hot, its frames
        // are drawn in software and its fills on the CPU. The fills, which
        // the GPU could draw, don't keep it hot: once it cools, the frames
        // and the fills go back to the GPU.
        use crate::voodoo::gpu::HOT_FRAMES;
        let model = Rc::default();
        let mut v = model_card(&model, false);
        let a = surface(A, 2, false);
        frame(&mut v, &model, A);
        v.gpu_sync(A, A + 4);
        frame(&mut v, &model, A);
        v.gpu_sync(A, A + 4);
        for _ in 0..2 * HOT_FRAMES + 1 {
            command_2d(&mut v, FILL, a, a, (0, 0), (0, 0), (640, 64), 0x1234);
            frame(&mut v, &model, A);
        }
        let (jobs, commands) = (gpu_only(&v), status(&v)["gpu_2d"]["engine_commands"].clone());
        command_2d(&mut v, FILL, a, a, (0, 0), (0, 0), (640, 64), 0x1234);
        frame(&mut v, &model, A);
        assert_eq!(gpu_only(&v), jobs + 3, "the frame on the GPU");
        assert_eq!(
            status(&v)["gpu_2d"]["engine_commands"],
            commands.as_u64().unwrap() + 1,
            "the fill on the GPU"
        );
    }

    #[test]
    fn a_depth_buffer_cleared_by_the_2d_engine_stays_on_the_gpu() {
        let model = Rc::default();
        let mut v = model_card(&model, true);
        frame(&mut v, &model, A);
        let aux = surface(AUX, 2, true);
        command_2d(&mut v, FILL, aux, aux, (0, 0), (0, 0), (640, 64), 0xFFFF);
        frame(&mut v, &model, A);
        assert_eq!(gpu_only(&v), 6);
        command_2d(&mut v, FILL, aux, aux, (0, 0), (0, 0), (640, 2), 0xABCD);
        assert_eq!(status(&v)["gpu_read_backs"], 0);
        assert_eq!(memory_pixel(&v, AUX, true, (5, 1)), 0xABCD);
        let depth = model.borrow().pixel(None, 5, 2);
        assert_eq!(memory_pixel(&v, AUX, true, (5, 2)), depth);
    }

    #[test]
    fn a_depth_clear_for_a_colour_buffer_the_program_reads_stays_in_memory() {
        // The program reads the colour buffer it draws into twice a frame,
        // which turns it hot, so its triangles are drawn in software: the
        // depth they test against is cleared in the memory too, as a
        // fastfill's is (`gpu_takes`), rather than read back before them
        // every frame.
        let model = Rc::default();
        let mut v = model_card(&model, false);
        frame(&mut v, &model, A);
        v.gpu_sync(A, A + 4);
        frame(&mut v, &model, A);
        v.gpu_sync(A, A + 4);
        let aux = surface(AUX, 2, false);
        command_2d(&mut v, FILL, aux, aux, (0, 0), (0, 0), (640, 64), 0xFFFF);
        assert_eq!(status(&v)["gpu_2d"]["engine_commands"], 0);
        assert_eq!(memory_pixel(&v, AUX, false, (5, 5)), 0xFFFF);
    }

    #[test]
    fn a_buffer_copied_to_the_desktop_every_frame_stays_on_the_gpu() {
        // A windowed game copies its back buffer to the desktop every
        // frame: the copy is drawn in the renderer's copy of the memory
        // from its picture of the buffer, and the buffer's frames stay
        // the renderer's. Read back, the desktop has the last frame.
        for tiled in [false, true] {
            let model = Rc::default();
            let mut v = model_card(&model, tiled);
            let (a, desktop) = (surface(A, 2, tiled), surface(DESKTOP, 2, tiled));
            for n in 1..=3 {
                frame(&mut v, &model, A);
                command_2d(&mut v, COPY, desktop, a, (0, 0), (0, 0), (640, 64), 0);
                assert_eq!(gpu_only(&v), 3 * n, "frame {n}, tiled {tiled}");
            }
            let s = status(&v);
            assert_eq!(s["gpu_read_backs"], 0, "tiled {tiled}: {s}");
            assert_eq!(s["gpu_2d"]["blits"], 3, "tiled {tiled}: {s}");
            for (x, y) in [(0, 0), (300, 40), (639, 63)] {
                let picture = model.borrow().pixel(Some(A / 2), x, y);
                assert_eq!(memory_pixel(&v, DESKTOP, tiled, (x, y)), picture, "{x} {y}");
            }
        }
    }

    #[test]
    fn a_copy_between_buffers_stays_on_the_gpu() {
        let model = Rc::default();
        let mut v = model_card(&model, false);
        // The recording's layout has both buffers from the second frame
        // into A on: the first into B read A back.
        for buffer in [A, B, A] {
            frame(&mut v, &model, buffer);
        }
        let read_backs = status(&v)["gpu_read_backs"].clone();
        let (a, b) = (surface(A, 2, false), surface(B, 2, false));
        command_2d(&mut v, COPY, b, a, (100, 10), (20, 5), (200, 30), 0);
        assert_eq!(status(&v)["gpu_read_backs"], read_backs);
        assert_eq!(status(&v)["gpu_2d"]["engine_commands"], 1);
        let picture = |dest: u32, x, y| model.borrow().pixel(Some(dest / 2), x, y);
        let (a, b) = (picture(A, 20, 5), picture(A, 219, 34));
        let outside = picture(B, 99, 10);
        assert_eq!(memory_pixel(&v, B, false, (100, 10)), a);
        assert_eq!(memory_pixel(&v, B, false, (299, 39)), b);
        assert_eq!(memory_pixel(&v, B, false, (99, 10)), outside);
    }

    #[test]
    fn a_texture_copied_from_a_buffer_on_the_gpu_is_decoded_again() {
        // A buffer only the renderer drew, copied into memory a texture
        // is decoded from (a picture of the last frame drawn with): the
        // texture units read the memory, which gets the copy back first,
        // and the recording decodes the texture again. A card that read
        // everything back before draws the copy in the memory.
        let models: [Rc<RefCell<Model>>; 2] = Default::default();
        let mut cards = models.each_ref().map(|m| model_card(m, false));
        for (v, model) in cards.iter_mut().zip(&models) {
            // Both buffers in the layout, so that the textured rectangle
            // into B doesn't read A back.
            for buffer in [A, B, A] {
                frame(v, model, buffer);
            }
            textured_from(v, DESKTOP);
        }
        cards[1].gpu_sync_all();
        let (a, desktop) = (surface(A, 2, false), surface(DESKTOP, 2, false));
        let texels = cards.each_mut().map(|v| {
            command_2d(v, COPY, desktop, a, (0, 0), (0, 0), (64, 4), 0);
            textured_from(v, DESKTOP)
        });
        assert_eq!(status(&cards[0])["gpu_2d"]["blits"], 1);
        assert!(texels[1].is_some());
        assert_eq!(texels[0], texels[1]);
    }

    #[test]
    fn commands_the_gpu_cant_draw_read_back_and_draw_in_memory() {
        // An exclusive-or copy, and a fill through a transparent mono
        // pattern, from and into a buffer only the renderer drew: they
        // read back what they touch, as without the GPU path, and draw
        // what the engine draws in the memory read back.
        let ops = [
            (0x66 << 24 | 1, surface(DESKTOP, 2, false), (0, 0)),
            (
                0xF0 << 24 | 1 << 13 | 1 << 16 | 5,
                surface(A, 2, false),
                (0, 0),
            ),
            // A copy into a buffer from other memory.
            (COPY, surface(A, 2, false), (0, 0)),
        ];
        for (n, (command, dst, from)) in ops.into_iter().enumerate() {
            let models: [Rc<RefCell<Model>>; 2] = Default::default();
            let mut cards = models.each_ref().map(|m| model_card(m, false));
            for (v, model) in cards.iter_mut().zip(&models) {
                frame(v, model, A);
                for i in 0..64 {
                    v.banshee_2d_write(0x100 + 4 * i, 0x5A5A_0F0F ^ i);
                }
            }
            let src = if n == 2 {
                surface(WIDE, 2, false)
            } else {
                surface(A, 2, false)
            };
            let [v, sw] = &mut cards;
            sw.gpu_sync_all();
            for v in [v, sw] {
                command_2d(v, command, dst, src, (10, 3), from, (100, 20), 0x7E0);
            }
            let [v, sw] = &cards;
            assert_eq!(status(v)["gpu_2d"]["engine_commands"], 0, "{n}");
            assert!(status(v)["gpu_read_backs"].as_u64() > Some(0), "{n}");
            assert!(
                v.frame_buffer().to_bytes() == sw.frame_buffer().to_bytes(),
                "{n}"
            );
        }
    }

    #[test]
    fn the_status_counts_the_commands_by_how_and_why() {
        // `/api/status` counts the commands whose bytes were newer on the
        // GPU: those drawn there by how and by the destination's format,
        // those left to the CPU by why.
        let model = Rc::default();
        let mut v = model_card(&model, false);
        for buffer in [A, B, A] {
            frame(&mut v, &model, buffer);
        }
        let (a, b) = (surface(A, 2, false), surface(B, 2, false));
        let (aux, desktop) = (surface(AUX, 2, false), surface(DESKTOP, 2, false));
        let wide = surface(WIDE, 2, false);
        let all = (640, 64);
        command_2d(&mut v, FILL, a, a, (0, 0), (0, 0), all, 0x1234);
        command_2d(&mut v, FILL, aux, aux, (0, 0), (0, 0), all, 0xFFFF);
        command_2d(&mut v, COPY, b, a, (0, 0), (0, 0), (100, 10), 0);
        command_2d(&mut v, COPY, desktop, a, (0, 0), (0, 0), all, 0);
        // Each of these reads back the buffer: a frame between them
        // brings it back to the GPU.
        command_2d(&mut v, COPY, a, wide, (0, 0), (0, 0), (100, 10), 0);
        v.gpu.get_mut().tracker.cool_all();
        frame(&mut v, &model, A);
        command_2d(&mut v, 0x66 << 24 | 1, desktop, a, (0, 0), (0, 0), all, 0);
        v.gpu.get_mut().tracker.cool_all();
        frame(&mut v, &model, A);
        v.gpu_sync(A, A + 4);
        v.gpu.get_mut().tracker.heat(A, A + 4);
        command_2d(&mut v, FILL, a, a, (0, 0), (0, 0), all, 0x1234);
        let s = &status(&v)["gpu_2d"];
        let drawn = serde_json::json!({
            "fill_buffer": 1, "fill_depth": 1, "copy_buffer": 1, "blit_from_buffer": 1,
        });
        assert_eq!(s["engine_drawn"], drawn, "{s}");
        assert_eq!(
            s["engine_formats"],
            serde_json::json!({"16 bpp linear": 4}),
            "{s}"
        );
        let left = serde_json::json!({"copy_into_buffer": 1, "rop": 1, "hot": 1});
        assert_eq!(s["engine_left_to_cpu"], left, "{s}");
        assert_eq!(s["engine_commands"], 4, "{s}");
    }

    /// The registers for a fill or a copy at random, between `surfaces`
    /// (dstBaseAddr and dstFormat values): the command, then words for the
    /// launch area.
    fn random_command(n: &mut Numbers, surfaces: &[(u32, u32)]) -> Vec<(u32, u32)> {
        let pick = |n: &mut Numbers| surfaces[n.below(surfaces.len() as u32) as usize];
        let (dst, src) = (pick(n), pick(n));
        let mut words = vec![(0x10, dst.0), (0x14, dst.1), (0x34, src.0), (0x54, src.1)];
        for clip in [0x08, 0x4C] {
            let (min, max) = match n.below(2) {
                0 => (0, 64 << 16 | 640),
                _ => {
                    let (x, y) = (n.below(300), n.below(60));
                    (x | y << 16, (x + n.below(500)) | (y + n.below(60)) << 16)
                }
            };
            words.extend([(clip, min), (clip + 4, max)]);
        }
        let rops = [0xCC, 0xCC, 0xCC, 0xF0, 0x66, 0x00];
        let rop = |n: &mut Numbers| rops[n.below(rops.len() as u32) as usize];
        words.push((0x30, rop(n) | rop(n) << 8 | rop(n) << 16));
        words.push((0x38, if n.below(5) == 0 { n.below(4) } else { 0 }));
        words.push((0x64, n.next()));
        // The whole of a buffer, a rectangle within one, or one that may
        // reach past it.
        let (to, from, size) = match n.below(3) {
            0 => (0, 0, 64 << 16 | 640),
            1 => {
                let at = |n: &mut Numbers| n.below(560) | n.below(56) << 16;
                (at(n), at(n), (1 + n.below(80)) | (1 + n.below(8)) << 16)
            }
            _ => (
                n.xy(660, 70),
                n.xy(660, 70),
                n.below(300) | n.below(70) << 16,
            ),
        };
        words.extend([(0x5C, from), (0x68, size), (0x6C, to)]);
        let mut flags = 1 << 8;
        for flag in [1 << 14, 1 << 15, 1 << 23, 1 << 10, 1 << 11] {
            if n.below(4) == 0 {
                flags |= flag;
            }
        }
        let kind = if n.below(2) == 0 { 5 } else { 1 };
        words.push((0x70, rop(n) << 24 | flags | kind));
        for _ in 0..n.below(3) {
            words.push((0x80 + 4 * n.below(32), n.xy(660, 70)));
        }
        words
    }

    /// A card, and what draws a frame into one of its buffers with the
    /// card's renderer.
    type Drawn = (Voodoo, Box<dyn FnMut(&mut Voodoo, u32)>);

    /// Fills and copies at random between the 3D buffers, and memory
    /// outside them in 16 and 32 bits, linear and tiled, on a card
    /// whose buffers only the renderer drew, and on one that read them
    /// back before each command, which the engine draws in its memory.
    /// Read back, the memory of the two ends up the same, reads of
    /// parts of it between the commands or not. With `buffers_only`,
    /// the commands are only between the two colour buffers. How many
    /// of the commands the renderer drew.
    fn random_commands(
        seed: u64,
        cases: u32,
        buffers_only: bool,
        mut card: impl FnMut(bool) -> Drawn,
    ) -> u64 {
        let mut n = Numbers(seed);
        let mut on_gpu = 0;
        for case in 0..cases {
            let tiled = n.below(2) == 0;
            let mut cards = [card(tiled), card(tiled)];
            for (v, draw) in &mut cards {
                for buffer in [A, B, A] {
                    draw(v, buffer);
                }
            }
            let surfaces = [
                surface(A, 2, tiled),
                surface(B, 2, tiled),
                surface(AUX, 2, tiled),
                surface(DESKTOP, 2, n.below(2) == 0),
                surface(WIDE, 4, n.below(2) == 0),
                surface(WIDE, 2, n.below(2) == 0),
            ];
            let surfaces = if buffers_only {
                &surfaces[..2]
            } else {
                &surfaces[..]
            };
            for _ in 0..10 {
                // Now and then a frame into a buffer, by the renderer
                // alone: what was read back cools first.
                if n.below(3) == 0 {
                    let buffer = if n.below(2) == 0 { A } else { B };
                    for (v, draw) in &mut cards {
                        v.gpu.get_mut().tracker.cool_all();
                        draw(v, buffer);
                    }
                }
                let [(v, _), (sw, _)] = &mut cards;
                let words = random_command(&mut n, surfaces);
                sw.gpu_sync_all();
                for &(reg, value) in &words {
                    v.banshee_2d_write(reg, value);
                    sw.banshee_2d_write(reg, value);
                }
                if n.below(4) == 0 {
                    let at = n.below(0x80_0000);
                    v.gpu_sync(at, at + n.below(0x2000));
                }
            }
            let [(v, _), (sw, _)] = &cards;
            on_gpu += status(v)["gpu_2d"]["engine_commands"].as_u64().unwrap();
            let (a, b) = (v.frame_buffer().to_bytes(), sw.frame_buffer().to_bytes());
            if a != b {
                let at = (0..a.len()).find(|&i| a[i] != b[i]).unwrap();
                panic!(
                    "case {case}: byte {at:#x}, {:#x} against {:#x}",
                    a[at], b[at]
                );
            }
        }
        on_gpu
    }

    #[test]
    fn commands_on_the_gpu_draw_what_the_engine_draws() {
        let on_gpu = random_commands(5020, 40, false, |tiled| {
            let model: Rc<RefCell<Model>> = Rc::default();
            let v = model_card(&model, tiled);
            (v, Box::new(move |v, buffer| frame(v, &model, buffer)))
        });
        assert!(on_gpu > 60, "{on_gpu}");
    }

    /// The same with OpenGL's renderer, at 1 and 2 times the card's size
    /// and with samples: the fills and copies between the buffers in its
    /// buffers, those into the memory in its copy of the memory; then
    /// commands between the buffers alone, which are fewer at random.
    /// Needs
    /// OpenGL 3.3: `cargo test --lib gl_commands_on_the_gpu -- --ignored`.
    #[cfg(feature = "voodoo-gl")]
    #[test]
    #[ignore]
    fn gl_commands_on_the_gpu_draw_what_the_engine_draws() {
        use crate::video::shader::Glsl;
        use crate::voodoo::gl::{SharedGl, VoodooGl, tests::test_context};

        /// The renderer, destroyed with the card's drawer.
        struct Owned(Rc<glow::Context>, Rc<RefCell<Option<VoodooGl>>>);
        impl Drop for Owned {
            fn drop(&mut self) {
                if let Some(r) = self.1.borrow_mut().take() {
                    r.destroy(&self.0);
                }
            }
        }

        let context = test_context("2d on the gpu");
        let gl = Rc::new(context.gl);
        for (scale, samples) in [(1, 1), (2, 1), (2, 4)] {
            let seed = 5021 + 10 * scale as u64 + samples as u64;
            let card = |tiled| {
                let renderer = VoodooGl::new(&gl, Glsl::Gl150, scale, samples, 1).unwrap();
                let renderer = Rc::new(RefCell::new(Some(renderer)));
                let link = SharedGl {
                    gl: Rc::clone(&gl),
                    renderer: Rc::clone(&renderer),
                };
                let v = card_with(Box::new(link), tiled);
                let owned = Owned(Rc::clone(&gl), renderer);
                let draw = move |v: &mut Voodoo, buffer| {
                    let Some(frame) = unshown_frame(v, buffer) else {
                        return;
                    };
                    if let Some(r) = owned.1.borrow_mut().as_mut() {
                        r.run_early(&owned.0, &frame.commands);
                    }
                };
                (v, Box::new(draw) as Box<dyn FnMut(&mut Voodoo, u32)>)
            };
            let mut card = card;
            let on_gpu = random_commands(seed, 24, false, &mut card);
            assert!(on_gpu > 30, "scale {scale}, samples {samples}: {on_gpu}");
            let between = random_commands(seed + 1, 30, true, &mut card);
            assert!(between > 50, "scale {scale}, samples {samples}: {between}");
        }
    }
}
