//! Instruction counts of hot paths, most from the scenarios the Criterion
//! benchmarks time: one slice of the guest loop on each engine, one of an
//! x87 loop on the recompiler at two precisions and of one of logarithms
//! and powers, XMS and EMS block moves, a frame of the AWE32's 32 voices, a
//! sprite drawn and rendered in three VGA modes, a VESA page flip rendered,
//! the Voodoo 3's desktop drawn, triangles drawn through the built-in Glide
//! on a Voodoo3, a triangle's scanlines through the Voodoo software
//! rasterizer, a texture's levels made into the bytes OpenGL uploads, a
//! skinned mesh run through a vertex shader on the processor, a long range
//! of vertices counted in Direct3D's clip status, the 3D cards' raster
//! threads handing out a frame's rows, the band of rows the window draws
//! over their picture, the lookup of a COM interface's vtable, the Win32
//! heap's allocations and frees among thousands of blocks, and sprites and
//! a film's picture drawn through GDI's blits.
//!
//! Gungraun runs each benchmark once under Valgrind's Callgrind and counts
//! the instructions the host executes in it, without its setup. The count
//! repeats exactly from run to run, so a change of one instruction between
//! two builds is the code's own. It runs on Linux only, and by name, as
//! `tools/icount.py` and the Benchmarks workflow run it
//! (docs/benchmarks.md). On other systems the program only says so.

#[cfg(target_os = "linux")]
mod common;

#[cfg(target_os = "linux")]
mod counted {
    use crate::common::{
        awe32, banshee, glide, guest, memory as mem, opengl, overlay, pool, raster, scratch, vga,
        vshader,
    };
    use gungraun::prelude::*;
    use rust_dos::awe32::Emu8000;
    use rust_dos::cpu::{CoreMode, Cpu};
    use rust_dos::toadforce::raster::pool::Pool as ToadPool;
    use rust_dos::video::Frame;
    use rust_dos::voodoo::banshee::Banshee;
    use rust_dos::voodoo::mem::Vram;
    use rust_dos::voodoo::raster::{RasterState, TmuRaster, TriParams};
    use rust_dos::voodoo::workers::Pool as VoodooPool;
    use std::hint::black_box;

    // The comments on the benchmarks are plain ones, as
    // #[library_benchmark] refuses doc comments.

    // One slice (200,000 guest instructions) of the loop of
    // `benches/cpu.rs`, on a machine past its start-up.
    #[library_benchmark]
    #[bench::interpreter(guest::running("icount_interpreter", CoreMode::Normal))]
    #[bench::recompiler(guest::running("icount_recompiler", CoreMode::Dynamic))]
    #[bench::recompiler_voodoo3(guest::running_voodoo3("icount_recompiler_voodoo3"))]
    fn slice(mut cpu: Box<Cpu>) -> Box<Cpu> {
        guest::slice(&mut cpu);
        cpu
    }

    // One slice of a loop of x87 products and sums (a 3D program's
    // transform) on the recompiler, under the control words of 24 bits
    // and of 53 bits, rounding to nearest and chopping.
    #[library_benchmark]
    #[bench::precision_24(guest::running_x87("icount_x87_24", 0x007F))]
    #[bench::precision_53(guest::running_x87("icount_x87_53", 0x027F))]
    #[bench::precision_24_chop(guest::running_x87("icount_x87_24_chop", 0x0C7F))]
    #[bench::precision_53_chop(guest::running_x87("icount_x87_53_chop", 0x0E7F))]
    fn x87_slice(mut cpu: Box<Cpu>) -> Box<Cpu> {
        guest::slice(&mut cpu);
        cpu
    }

    // One slice of a loop of FYL2X and F2XM1, 25,000 of each.
    #[library_benchmark]
    #[bench::recompiler(guest::running_log("icount_x87_log"))]
    fn x87_log_slice(mut cpu: Box<Cpu>) -> Box<Cpu> {
        guest::slice(&mut cpu);
        cpu
    }

    library_benchmark_group!(name = cpu; benchmarks = slice, x87_slice, x87_log_slice);

    // XMS function 0Bh: 64 KB less a word from a block into conventional
    // memory.
    #[library_benchmark]
    #[bench::bytes_65534(mem::xms_machine("icount_xms_to_conventional"))]
    fn xms_to_conventional(machine: (Box<Cpu>, u16, u16)) -> Box<Cpu> {
        let (mut cpu, from, _) = machine;
        mem::xms_move(&mut cpu, 0x1_0000 - 2, from, 0x1000, 0, mem::buffer());
        cpu
    }

    // XMS function 0Bh: 1 MB from one block to another.
    #[library_benchmark]
    #[bench::bytes_1048576(mem::xms_machine("icount_xms_to_xms"))]
    fn xms_to_xms(machine: (Box<Cpu>, u16, u16)) -> Box<Cpu> {
        let (mut cpu, from, to) = machine;
        mem::xms_move(&mut cpu, 0x10_0000, from, 0, to, 0);
        cpu
    }

    // EMS function 57h: 64 KB from a logical page into conventional
    // memory.
    #[library_benchmark]
    #[bench::bytes_65536(mem::ems_machine("icount_ems_to_conventional"))]
    fn ems_to_conventional(mut cpu: Box<Cpu>) -> Box<Cpu> {
        black_box(mem::ems_move(&mut cpu));
        cpu
    }

    library_benchmark_group!(
        name = memory;
        benchmarks = xms_to_conventional, xms_to_xms, ems_to_conventional
    );

    // One video frame (735 samples) of the AWE32's 32 voices with each
    // filter preset of `benches/audio.rs`.
    #[library_benchmark]
    #[bench::open(awe32::playing(awe32::PRESETS[0]))]
    #[bench::static_filter(awe32::playing(awe32::PRESETS[1]))]
    #[bench::filter_env(awe32::playing(awe32::PRESETS[2]))]
    #[bench::filter_lfo(awe32::playing(awe32::PRESETS[3]))]
    fn awe32_frame(mut chip: Emu8000) -> Emu8000 {
        black_box(awe32::frame(&mut chip));
        chip
    }

    library_benchmark_group!(name = audio; benchmarks = awe32_frame);

    // A 32x32 sprite drawn a step on through the planes and the frame
    // rendered, in modes 0Dh and 12h.
    #[library_benchmark]
    #[bench::mode_0dh(vga::planar_machine("icount_planar_0dh", 0x0D))]
    #[bench::mode_12h(vga::planar_machine("icount_planar_12h", 0x12))]
    fn planar_sprite(machine: (Box<Cpu>, Frame)) -> (Box<Cpu>, Frame) {
        let (mut cpu, mut frame) = machine;
        vga::planar_sprite_step(&mut cpu, &mut frame, 1);
        (cpu, frame)
    }

    // The same in mode 13h, rendered into the doubled 640x400 frame.
    #[library_benchmark]
    #[bench::mode_13h(vga::mode_13h_machine("icount_mode_13h"))]
    fn sprite_256(machine: (Box<Cpu>, Frame)) -> (Box<Cpu>, Frame) {
        let (mut cpu, mut frame) = machine;
        vga::mode_13h_sprite(&mut cpu, &mut frame, 1);
        (cpu, frame)
    }

    // The Voodoo 3's 800x600 desktop drawn into the display's picture, at
    // 8 and 16 bits a pixel.
    #[library_benchmark]
    #[bench::bits_8(banshee::desktop(1))]
    #[bench::bits_16(banshee::desktop(2))]
    fn banshee_desktop(mut card: (Banshee, Vram, Vec<u8>)) -> (Banshee, Vram, Vec<u8>) {
        banshee::render(&mut card);
        card
    }

    // A page flip at 800x600 in 16 bits a pixel, through the VESA
    // renderer: the pages differ only in a 32x32 sprite.
    #[library_benchmark]
    #[bench::bits_16(vga::vesa_pages_machine("icount_vesa_flip"))]
    fn vesa_flip(machine: (Box<Cpu>, Frame)) -> (Box<Cpu>, Frame) {
        let (mut cpu, mut frame) = machine;
        vga::vesa_flip(&mut cpu, &mut frame, 1);
        (cpu, frame)
    }

    library_benchmark_group!(
        name = video;
        benchmarks = planar_sprite, sprite_256, banshee_desktop, vesa_flip
    );

    // A slice (20,000 guest instructions) of a Win32 program that draws
    // a small Gouraud-shaded, depth-tested triangle through the built-in
    // Glide over and over, on a Voodoo3 drawing on this thread: each
    // triangle's trap, handing it to the card, and the card's setup and
    // rasterizing of it. `recorded` has the card record its drawing for
    // an OpenGL renderer that takes every triangle: the setup, the
    // recording and what the card keeps for the renderer, and no
    // rasterizing. `recorded_colour_changes` also writes the constant
    // colour registers before each triangle, which changes what the card
    // draws the next triangle with.
    #[library_benchmark]
    #[bench::gouraud(glide::drawing("icount_glide_triangles"))]
    #[bench::recorded(glide::drawing_recorded("icount_glide_triangles_recorded"))]
    #[bench::recorded_colour_changes(glide::drawing_recorded_colour_changes(
        "icount_glide_triangles_colour_changes"
    ))]
    fn glide_triangles(mut cpu: Box<Cpu>) -> Box<Cpu> {
        glide::slice(&mut cpu);
        cpu
    }

    // The scanlines of a triangle about 38,000 pixels big, with the
    // registers Hardcore 4x4 draws a race with and one texture unit,
    // through the pipeline the rasterizer picks for them: the pixel work
    // of a Voodoo card's raster workers.
    #[library_benchmark]
    #[bench::hardcore_4x4(raster::triangle(raster::HARDCORE_4X4))]
    fn voodoo_scanlines(triangle: (RasterState, TriParams)) -> (RasterState, TriParams) {
        black_box(raster::draw(&triangle, 1));
        triangle
    }

    // A 256x256 texture's nine levels made into the bytes OpenGL uploads,
    // as each texture a game changes is for the OpenGL renderer: texels of
    // 8 bits with a palette, of 16 bits, and of 8 bits of alpha and 8 with a
    // palette.
    #[library_benchmark]
    #[bench::palette(raster::texture(5))]
    #[bench::rgb565(raster::texture(10))]
    #[bench::alpha_palette(raster::texture(14))]
    fn voodoo_texture(texture: TmuRaster) -> TmuRaster {
        black_box(raster::texture_bytes(&texture));
        texture
    }

    // The same textures looked at to see whether the renderer has them
    // already, which a texture written again costs first.
    #[library_benchmark]
    #[bench::palette(raster::texture(5))]
    #[bench::rgb565(raster::texture(10))]
    fn voodoo_texture_hash(texture: TmuRaster) -> TmuRaster {
        black_box(raster::texture_hash(&texture));
        texture
    }

    library_benchmark_group!(
        name = voodoo;
        benchmarks = glide_triangles, voodoo_scanlines, voodoo_texture, voodoo_texture_hash
    );

    // The raster threads handing out a 640x480 frame's rows and the
    // wait for them, on the 3dfx cards' pool and on the ToadForce's
    // (`common::pool`): the whole frame at once and in 64 bands of 7
    // rows (448 of the 480). Only the calling thread counts: the
    // dispatch, the wait and, on the ToadForce, the caller's own share
    // of the rows.
    #[library_benchmark]
    #[bench::frame(pool::voodoo())]
    fn pool_voodoo_frame(p: (VoodooPool, Vram)) -> (VoodooPool, Vram) {
        pool::voodoo_frame(&p, 1);
        p
    }

    #[library_benchmark]
    #[bench::bands(pool::voodoo())]
    fn pool_voodoo_bands(p: (VoodooPool, Vram)) -> (VoodooPool, Vram) {
        pool::voodoo_bands(&p, 1);
        p
    }

    #[library_benchmark]
    #[bench::frame(pool::toadforce())]
    fn pool_toadforce_frame(p: (ToadPool, Vram)) -> (ToadPool, Vram) {
        pool::toadforce_frame(&p, 1);
        p
    }

    #[library_benchmark]
    #[bench::bands(pool::toadforce())]
    fn pool_toadforce_bands(p: (ToadPool, Vram)) -> (ToadPool, Vram) {
        pool::toadforce_bands(&p, 1);
        p
    }

    // The band of rows the window draws over a 640x480 picture, and its
    // pixels, as both 3D cards find it for each picture they compose
    // (`common::overlay`): a message's 24 rows and the settings window's
    // 360.
    #[library_benchmark]
    #[bench::message(overlay::case("message"))]
    #[bench::window(overlay::case("window"))]
    fn overlay_band(mut case: (Frame, Frame, Vec<u8>)) -> (Frame, Frame, Vec<u8>) {
        black_box(overlay::band(&mut case));
        case
    }

    library_benchmark_group!(
        name = render;
        benchmarks = pool_voodoo_frame, pool_voodoo_bands, pool_toadforce_frame,
            pool_toadforce_bands, overlay_band
    );

    // A draw's 1024 vertices of a skinned mesh through a vertex shader
    // on the processor, as software vertex processing runs it: four of
    // 28 bones blended, the position transformed, one light. The vs_1_1
    // form writes the bones out; the vs_2_0 one loops over them with
    // `rep`, as D3DX compiles The Sims 2's skinning shaders.
    #[library_benchmark]
    #[bench::vs_1_1(vshader::ready(&vshader::skinning_vs11()))]
    #[bench::vs_2_0(vshader::ready(&vshader::skinning_vs20()))]
    fn vertex_shader(
        b: (rust_dos::win32::VertexShaderBench, Vec<[u32; 4]>),
    ) -> (rust_dos::win32::VertexShaderBench, Vec<[u32; 4]>) {
        black_box(vshader::draw(&b));
        b
    }

    // A draw of OPENGL32's on a card with two texture units through
    // Direct3D's pipeline: 1024 vertices with a color and two sets of
    // texture coordinates transformed, then 1922 triangles made screen
    // vertices for a rasterizer that only counts them.
    #[library_benchmark]
    #[bench::grid_32(rust_dos::win32::pipeline_bench(32))]
    fn pipeline_draw(b: rust_dos::win32::PipelineBench) -> rust_dos::win32::PipelineBench {
        assert_eq!(black_box(rust_dos::win32::pipeline_bench_run(&b)), 1922);
        b
    }

    // An execute buffer's draws as G-Police makes them: 2048 transformed
    // vertices, then 512 TRIANGLE instructions of two triangles each,
    // every one a draw over the whole array.
    #[library_benchmark]
    #[bench::quads_512(rust_dos::win32::execute_bench(512))]
    fn pipeline_execute(b: rust_dos::win32::ExecuteBench) -> rust_dos::win32::ExecuteBench {
        assert_eq!(black_box(rust_dos::win32::execute_bench_run(&b)), 1024);
        b
    }

    // The extents of a draw's 4096 transformed vertices, of which it
    // uses 64, for the clip status, as Project IGI's draws have them
    // counted (`ddraw::d3d::draw::count_in_place`).
    #[library_benchmark]
    #[bench::range_4096(rust_dos::win32::clip_status_bench(4096))]
    fn clip_status(b: rust_dos::win32::ClipStatusBench) -> rust_dos::win32::ClipStatusBench {
        assert_eq!(
            black_box(rust_dos::win32::clip_status_bench_run(&b)),
            Some([0.0, 639.0, 0.0, 479.0])
        );
        b
    }

    // Every COM interface of the built-in DLL with the most vtables
    // looked up by its vtable's address, as each COM call does
    // (`com::interface_of`).
    #[library_benchmark]
    #[bench::all(rust_dos::win32::com_lookup_bench())]
    fn com_lookup(b: rust_dos::win32::ComLookupBench) -> rust_dos::win32::ComLookupBench {
        black_box(rust_dos::win32::com_lookup_bench_run(&b));
        b
    }

    // A 256x256 texture's eight mipmap levels walked 64 times, as the
    // HALs walk a texture's levels for each draw
    // (`ddraw::d3d::texture::next_level`).
    #[library_benchmark]
    #[bench::levels_9(rust_dos::win32::texture_levels_bench(scratch("icount_texture_levels")))]
    fn texture_levels(
        mut b: rust_dos::win32::TextureLevelsBench,
    ) -> rust_dos::win32::TextureLevelsBench {
        assert_eq!(black_box(rust_dos::win32::texture_levels_bench_run(&mut b)), 512);
        b
    }

    // The vertices of a fixed-function declaration read for a draw
    // (`d3d8::draw::decl_vertices`), each element a type and a register:
    // 4,096 of a position, a normal, a color and texture coordinates in
    // three buffers, 4,096 of ten elements in one buffer, and 200 draws
    // of 12 vertices.
    #[library_benchmark]
    #[bench::streams_3(rust_dos::win32::decl_vertices_bench(
        scratch("icount_decl_vertices"),
        &[&[(2, 0), (2, 3)], &[(4, 5)], &[(1, 7)]],
        4096,
        1,
    ))]
    #[bench::elements_10(rust_dos::win32::decl_vertices_bench(
        scratch("icount_decl_vertices10"),
        &[&[(2, 0), (2, 3), (4, 5), (4, 6), (1, 7), (1, 8), (1, 9), (1, 10), (1, 11), (1, 12)]],
        4096,
        1,
    ))]
    #[bench::small_draws(rust_dos::win32::decl_vertices_bench(
        scratch("icount_decl_vertices_small"),
        &[&[(2, 0), (2, 3), (4, 5), (1, 7)]],
        12,
        200,
    ))]
    fn decl_vertices(
        mut b: rust_dos::win32::DeclVerticesBench,
    ) -> rust_dos::win32::DeclVerticesBench {
        assert!(black_box(rust_dos::win32::decl_vertices_bench_run(&mut b)) > 0.0);
        b
    }

    library_benchmark_group!(
        name = direct3d;
        benchmarks = vertex_shader, pipeline_draw, pipeline_execute, clip_status, com_lookup,
            texture_levels, decl_vertices
    );

    // 4,000 blocks allocated and 4,000 freed, one of each in turn, in a
    // heap of thousands of small blocks with holes among them, as
    // MSVCRT's malloc and free use the process heap
    // (`win32::heap::Heap::alloc`): in a heap of one range, and in one
    // with five full ranges in front of the one with room.
    #[library_benchmark]
    #[bench::one_range(rust_dos::win32::heap_churn_bench(scratch("icount_heap_churn"), 0))]
    #[bench::full_ranges_5(rust_dos::win32::heap_churn_bench(scratch("icount_heap_churn5"), 5))]
    fn heap_churn(mut b: rust_dos::win32::HeapChurnBench) -> rust_dos::win32::HeapChurnBench {
        black_box(rust_dos::win32::heap_churn_bench_run(&mut b));
        b
    }

    // 200 sprites of 32x20 drawn into a 640x320 bitmap, each a mask
    // with SRCAND and the sprite with SRCPAINT, from bitmaps compatible
    // with a screen of 256 colors, as NFL Football draws a play
    // (`gdi32::draw::blit_from`).
    #[library_benchmark]
    #[bench::nfl_play(rust_dos::win32::sprite_blit_bench(scratch("icount_sprite_blit")))]
    fn sprite_blit(mut b: rust_dos::win32::SpriteBlitBench) -> rust_dos::win32::SpriteBlitBench {
        assert_eq!(black_box(rust_dos::win32::sprite_blit_bench_run(&mut b)), 400);
        b
    }

    // 400 `dynamic_cast`s to the eighth of a class's twelve bases, as
    // Star Wars: Force Commander casts its material at nearly every draw
    // (`msvcrt::cxx::rt_dynamic_cast`).
    #[library_benchmark]
    #[bench::bases_12(rust_dos::win32::cast_bench(scratch("icount_dynamic_cast")))]
    fn dynamic_cast(mut b: rust_dos::win32::CastBench) -> rust_dos::win32::CastBench {
        assert_eq!(
            black_box(rust_dos::win32::cast_bench_run(&mut b)),
            400
        );
        b
    }

    // One picture of a film, 320x240 with 24 bits a pixel, drawn over a
    // screen of 640x480 with 16 bits (`gdi32::draw::blit_with`).
    #[library_benchmark]
    #[bench::to_640x480(rust_dos::win32::film_blit_bench(scratch("icount_film_blit")))]
    fn film_blit(mut b: rust_dos::win32::FilmBlitBench) -> rust_dos::win32::FilmBlitBench {
        assert!(black_box(rust_dos::win32::film_blit_bench_run(&mut b)));
        b
    }

    // A slice of a Win32 program that draws small triangles through the
    // built-in OpenGL on a ToadForce drawing on this thread, each with a
    // glBegin and a glEnd of its own and 32 between changes of the state:
    // the way from translated code into each call, and the draws joined.
    #[library_benchmark]
    #[bench::single(opengl::drawing("icount_opengl_triangles"))]
    fn opengl_triangles(mut cpu: Box<Cpu>) -> Box<Cpu> {
        glide::slice(&mut cpu);
        cpu
    }

    library_benchmark_group!(
        name = win32;
        benchmarks = heap_churn, sprite_blit, film_blit, dynamic_cast, opengl_triangles
    );
}

#[cfg(target_os = "linux")]
use counted::{audio, cpu, direct3d, memory, render, video, voodoo, win32};

#[cfg(target_os = "linux")]
gungraun::main!(
    library_benchmark_groups = cpu, memory, audio, video, voodoo, direct3d, render, win32
);

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!(
        "The instruction-count benchmarks run on Linux under Valgrind: run \
         `python tools/icount.py` (docs/benchmarks.md)."
    );
}
