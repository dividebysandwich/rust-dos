//! Composing a 3D card's picture for the window, with what the window
//! draws over it: the settings window or a message, as the pixels
//! where the screen differs from the card's own picture. A 640x480
//! picture of each card, with nothing over it, with a band of 24 rows
//! (a message's line) and with 360 rows (the settings window).
//!
//! Each iteration waits for the GPU (`glFinish`), so it times the
//! upload of what is drawn over the picture as well as the processor's
//! work. These need an OpenGL 3.3 context, made on a hidden window.

use crate::readback::{HEIGHT, WIDTH, context};
use criterion::Criterion;
use glow::HasContext;
use rust_dos::toadforce::format::{Format, Rect, Surface};
use rust_dos::toadforce::gl::ToadForceGl;
use rust_dos::toadforce::gpu::{Clear, Host, Pages};
use rust_dos::video::Frame;
use rust_dos::video::shader::Glsl;
use rust_dos::voodoo::gl::VoodooGl;
use rust_dos::voodoo::mirror::{Command, Frame as Recording, Layout, Snapshot};
use std::hint::black_box;
use std::rc::Rc;

/// What is drawn over the picture: its name and its rows.
const OVER: [(&str, u32, u32); 3] = [("none", 0, 0), ("message", 440, 24), ("window", 60, 360)];

/// The picture under (`base`) and the screen with `rows` rows from
/// `top` changed over it, in a box inset 40 pixels from each side.
fn frames(top: u32, rows: u32) -> (Frame, Frame) {
    let mut base = Frame::new(WIDTH, HEIGHT);
    for (i, px) in base.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let v = (i as u32).wrapping_mul(40503);
        *px = [v as u8, (v >> 8) as u8, (v >> 16) as u8, 0xFF];
    }
    let mut screen = base.clone();
    for y in top..top + rows {
        for x in 40..WIDTH - 40 {
            let at = ((y * WIDTH + x) * 4) as usize;
            screen.rgba[at..at + 4].copy_from_slice(&[0x20, 0x30, 0x40, 0xFF]);
        }
    }
    (screen, base)
}

pub fn composite(c: &mut Criterion) {
    let Some(context) = context() else {
        eprintln!("render/composite: no OpenGL 3.3 context, skipped");
        return;
    };
    voodoo(c, &context.gl);
    toadforce(c, &context.gl);
}

/// A Voodoo's front buffer at scale 2.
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
    for (name, top, rows) in OVER {
        let (screen, base) = frames(top, rows);
        assert!(renderer.composite(gl, &screen, &base).is_some());
        c.bench_function(&format!("render/composite/voodoo/{name}"), |b| {
            b.iter(|| {
                black_box(renderer.composite(gl, &screen, &base));
                // SAFETY: this thread owns the current context.
                unsafe { gl.finish() };
            })
        });
    }
}

/// A ToadForce's 5-6-5 surface, cleared on the GPU.
fn toadforce(c: &mut Criterion, gl: &Rc<glow::Context>) {
    let mut host = ToadForceGl::new(Rc::clone(gl), Glsl::Gl150).unwrap();
    let surface = Surface {
        offset: 0,
        pitch: WIDTH * 2,
        width: WIDTH,
        height: HEIGHT,
        format: Format::R5G6B5,
    };
    let memory = vec![0u8; (WIDTH * HEIGHT * 2) as usize];
    let all = Rect {
        left: 0,
        top: 0,
        width: WIDTH,
        height: HEIGHT,
    };
    let clear = Clear {
        surface,
        rects: std::slice::from_ref(&all),
        value: 0x1234,
        mask: 0xFFFF_FFFF,
    };
    assert_eq!(
        host.clear(&clear, &memory, &Pages::default()),
        Some(surface)
    );
    for (name, top, rows) in OVER {
        let (screen, base) = frames(top, rows);
        assert!(host.composite(&surface, None, &screen, &base).is_some());
        c.bench_function(&format!("render/composite/toadforce/{name}"), |b| {
            b.iter(|| {
                black_box(host.composite(&surface, None, &screen, &base));
                // SAFETY: this thread owns the current context.
                unsafe { gl.finish() };
            })
        });
    }
}
