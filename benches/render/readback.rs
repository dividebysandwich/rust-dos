//! Reading a 3D card's picture back from the host's OpenGL: what the
//! processor waits for when a program reads the frame buffer that the
//! GPU draws. A 640x480 buffer of each card, read whole and as a band of
//! 16 rows, as games read the 3dfx cards' buffers a band at a time.
//!
//! The 3dfx cards keep their buffers at twice the card's size here (the
//! `scale` of 2), so each read first picks one sample of each block of
//! 2 by 2. The ToadForce keeps its copies at the card's size: a 5-6-5
//! copy in 8 bits a channel and an X8R8G8B8 copy.
//!
//! These need an OpenGL 3.3 context, made on a hidden window. They time
//! the GPU's driver too, so they say little on a host whose GPU is busy.

use criterion::Criterion;
use rust_dos::toadforce::format::{Format, Rect, Surface};
use rust_dos::toadforce::gl::ToadForceGl;
use rust_dos::toadforce::gpu::{Clear, Host, Pages};
use rust_dos::video::shader::Glsl;
use rust_dos::voodoo::gl::VoodooGl;
use rust_dos::voodoo::mirror::{Command, Frame as Recording, Layout, Snapshot};
use std::hint::black_box;
use std::rc::Rc;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
const BAND: u32 = 16;

/// A current OpenGL 3.3 core context on a hidden window, and what keeps
/// it alive.
pub struct Context {
    pub gl: Rc<glow::Context>,
    _context: sdl3::video::GLContext,
    _window: sdl3::video::Window,
    _video: sdl3::VideoSubsystem,
    _sdl: sdl3::Sdl,
}

/// The context, or None where the host has no OpenGL 3.3.
pub fn context() -> Option<Context> {
    let sdl = sdl3::init().ok()?;
    let video = sdl.video().ok()?;
    let attrs = video.gl_attr();
    attrs.set_context_profile(sdl3::video::GLProfile::Core);
    attrs.set_context_version(3, 3);
    let window = video
        .window("readback", 8, 8)
        .opengl()
        .hidden()
        .build()
        .ok()?;
    let context = window.gl_create_context().ok()?;
    let address = |name: &str| {
        video
            .gl_get_proc_address(name)
            .map_or(std::ptr::null(), |f| f as *const _)
    };
    // SAFETY: this thread owns the current context.
    let gl = unsafe { glow::Context::from_loader_function(address) };
    Some(Context {
        gl: Rc::new(gl),
        _context: context,
        _window: window,
        _video: video,
        _sdl: sdl,
    })
}

pub fn readback(c: &mut Criterion) {
    let Some(context) = context() else {
        eprintln!("render/readback: no OpenGL 3.3 context, skipped");
        return;
    };
    voodoo(c, &context.gl);
    toadforce(c, &context.gl);
}

/// A Voodoo's colour buffer 0 at scale 2, read as the 5-6-5 values the
/// card holds.
fn voodoo(c: &mut Criterion, gl: &glow::Context) {
    let mut renderer = VoodooGl::new(gl, Glsl::Gl150, 2, 1, 1).unwrap();
    let pixels = (0..WIDTH * HEIGHT)
        .map(|i| i.wrapping_mul(40503) as u16)
        .collect();
    renderer.run(
        gl,
        Recording {
            commands: vec![Command::Resync(Box::new(Snapshot {
                layout: Layout {
                    width: WIDTH,
                    height: HEIGHT,
                    color: vec![0],
                    aux: None,
                },
                color: vec![pixels],
                aux: None,
            }))],
            front: Some(0),
            output: true,
            width: WIDTH,
            height: HEIGHT,
            clut: [0; 33],
            scanout: None,
        },
    );
    let mut out = vec![0u16; (WIDTH * HEIGHT) as usize];
    assert!(renderer.read_buffer(gl, Some(0), (0, HEIGHT), &mut out));
    c.bench_function("render/readback/voodoo/frame", |b| {
        b.iter(|| {
            renderer.read_buffer(gl, Some(0), (0, HEIGHT), &mut out);
            black_box(out[0]);
        })
    });
    let mut band = vec![0u16; (WIDTH * BAND) as usize];
    let mut top = 0;
    c.bench_function("render/readback/voodoo/band", |b| {
        b.iter(|| {
            top = (top + BAND) % HEIGHT;
            renderer.read_buffer(gl, Some(0), (top, top + BAND), &mut band);
            black_box(band[0]);
        })
    });
}

/// A ToadForce copy of a 640x480 surface, cleared on the GPU, read into
/// card memory.
fn toadforce(c: &mut Criterion, gl: &Rc<glow::Context>) {
    for (format, bytes, label) in [
        (Format::R5G6B5, 2, "wide565"),
        (Format::X8R8G8B8, 4, "xrgb"),
    ] {
        let mut host = ToadForceGl::new(Rc::clone(gl), Glsl::Gl150).unwrap();
        let surface = Surface {
            offset: 0,
            pitch: WIDTH * bytes,
            width: WIDTH,
            height: HEIGHT,
            format,
        };
        let mut memory = vec![0u8; (WIDTH * HEIGHT * bytes) as usize];
        let all = Rect {
            left: 0,
            top: 0,
            width: WIDTH,
            height: HEIGHT,
        };
        let clear = Clear {
            surface,
            rects: std::slice::from_ref(&all),
            value: 0xFF10_2030,
            mask: 0xFFFF_FFFF,
            beside: None,
        };
        let pages = Pages::default();
        assert_eq!(host.clear(&clear, &memory, &pages), Some(surface));
        assert!(host.read_back_rows(&surface, (0, HEIGHT), &mut memory, false));
        c.bench_function(&format!("render/readback/toadforce/{label}/frame"), |b| {
            b.iter(|| {
                host.read_back_rows(&surface, (0, HEIGHT), &mut memory, false);
                black_box(memory[0]);
            })
        });
        let mut top = 0;
        c.bench_function(&format!("render/readback/toadforce/{label}/band"), |b| {
            b.iter(|| {
                top = (top + BAND) % HEIGHT;
                host.read_back_rows(&surface, (top, top + BAND), &mut memory, false);
                black_box(memory[0]);
            })
        });
    }
}
