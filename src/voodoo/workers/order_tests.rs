//! Jobs that share memory keep their order, whichever worker draws each
//! row: a job waits for those before it where one takes texels from, or
//! has another buffer over, what the other writes, and goes on at once
//! where nothing overlaps.
//!
//! Two workers draw each scene, with one held at a gate before the jobs.
//! With the jobs given out, one of two things happens: the other worker
//! waits for it at a meeting, or finishes every batch. No time limit
//! decides which. A watchdog opens the gate after 10 seconds, only to end
//! a test that hangs, and the test then fails whatever else it saw.

use super::super::backlog::Access;
use super::super::banshee::render3d::{
    AUX_BUFFER_ADDR, AUX_BUFFER_STRIDE, COL_BUFFER_ADDR, COL_BUFFER_STRIDE,
};
use super::super::raster::{Stride, TmuRaster};
use super::super::regs::*;
use super::super::{Board, Now};
use super::order::{Range, Recorded};
use super::*;

/// Two buffers of 640 pixels a row, and one a row below A: its row 1 is
/// A's row 0.
const A: u32 = 0x10_0000;
const B: u32 = 0x20_0000;
const BELOW_A: u32 = A - 1280;
/// The first pixels of B's row 1, which `read` draws.
const B_ROW_1: u32 = B + 1280;
/// Memory none of the buffers is in.
const APART: u32 = 0x30_0000;

const RED: u16 = 0xF800;
const GREEN: u16 = 0x07E0;
const BLUE: u16 = 0x001F;

/// fbzMode: clipping, a depth test that always passes, and the colour
/// and depth writes.
const CLIP: u32 = 1;
const DEPTH_ALWAYS: u32 = 1 << 4 | 7 << 5;
/// A depth test that passes where the new depth, 0 here, is less than
/// the one in the buffer.
const DEPTH_LESS: u32 = 1 << 4 | 1 << 5;
const COLOR: u32 = 1 << 9;
const DEPTH: u32 = 1 << 10;
/// fbzColorPath: the texture's colour as it is, and inverted.
const TEXTURED: u32 = 1 | 1 << 27;
const INVERTED: u32 = 1 << 16;
/// textureMode: 5-6-5, the texel as it is.
const DECAL: u32 = 10 << 8 | 1 << 12 | 1 << 18 | 1 << 21 | 1 << 27;

/// What the other worker did while the gate was shut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Waits,
    Finished,
}

/// What was seen while the gate was shut.
#[derive(Debug)]
struct Seen {
    event: Event,
    memory: Vec<u16>,
    /// The gate was still shut after `memory` was read.
    shut: bool,
    /// The watchdog opened the gate.
    late: bool,
}

struct Scene<'a> {
    board: Board,
    /// The worker held at the gate.
    held: usize,
    setup: &'a dyn Fn(&mut Voodoo),
    jobs: &'a dyn Fn(&mut Voodoo),
    expect: Event,
    /// Jobs drawn whole.
    wholes: u64,
    /// Words by their byte address: while the gate is shut, and after.
    shut: &'a [(u32, u16)],
    end: &'a [(u32, u16)],
}

fn word(v: &Voodoo, at: u32) -> u16 {
    v.fbi.ram.get(at as usize / 2)
}

fn poke(v: &Voodoo, at: u32, value: u16) {
    v.fbi.ram.set(at as usize / 2, value);
}

/// The words at `at` and on, all `value`.
fn row(at: u32, value: u16) -> [(u32, u16); 4] {
    [0, 2, 4, 6].map(|x| (at + x, value))
}

/// Register `r` of any card's 3D engine.
fn set(v: &mut Voodoo, r: usize, data: u32) {
    let base = if v.banshee.is_some() { 0x20_0000 } else { 0 };
    v.write(base + ((r as u32) << 2), data, !0, Now::default());
}

fn float(v: &mut Voodoo, r: usize, value: f32) {
    set(v, r, value.to_bits());
}

/// The iterated colour `color` becomes once drawn.
fn color(v: &mut Voodoo, color: u16) {
    let on = |bits: u16| if color & bits != 0 { 255.0 } else { 0.0 };
    float(v, FSTART_R, on(RED));
    float(v, FSTART_G, on(GREEN));
    float(v, FSTART_B, on(BLUE));
}

fn triangle(v: &mut Voodoo, verts: [(f32, f32); 3]) {
    let regs = [
        (FVERTEX_AX, FVERTEX_AY),
        (FVERTEX_BX, FVERTEX_BY),
        (FVERTEX_CX, FVERTEX_CY),
    ];
    for ((x, y), vert) in regs.into_iter().zip(verts) {
        float(v, x, vert.0);
        float(v, y, vert.1);
    }
    set(v, FTRIANGLE_CMD, 0);
}

/// Four pixels of row `y` from pixel `x` on, of the buffer drawn into.
fn four(v: &mut Voodoo, x: u32, y: u32) {
    let (x0, y0) = (x as f32, y as f32);
    let (x1, y1) = (x0 + 4.0, y0 + 1.0);
    triangle(v, [(x0, y0), (x1, y0), (x1, y1)]);
    triangle(v, [(x0, y0), (x1, y1), (x0, y1)]);
}

/// The same in `c`, without a texture, in the buffer at `base`.
fn draw(v: &mut Voodoo, base: u32, (x, y): (u32, u32), c: u16) {
    set(v, COL_BUFFER_ADDR, base);
    set(v, FBZ_COLOR_PATH, 0);
    color(v, c);
    four(v, x, y);
}

/// The first four pixels of B's row 1, all the texture's first texel.
fn read(v: &mut Voodoo) {
    set(v, COL_BUFFER_ADDR, B);
    set(v, FBZ_COLOR_PATH, TEXTURED);
    four(v, 0, 1);
}

fn clip(v: &mut Voodoo, (left, right): (u32, u32), (low, high): (u32, u32)) {
    set(v, CLIP_LEFT_RIGHT, left << 16 | right);
    set(v, CLIP_LOW_Y_HIGH_Y, low << 16 | high);
}

/// A Voodoo3 with linear rows of 640 pixels, which draws colour, and a
/// texture of one 256x256 level at `texture`.
fn voodoo3(v: &mut Voodoo, texture: u32) {
    set(v, COL_BUFFER_STRIDE, 1280);
    set(v, AUX_BUFFER_STRIDE, 1280);
    set(v, T_LOD, 0);
    set(v, TEX_BASE_ADDR, texture);
    set(v, TEXTURE_MODE, DECAL);
    set(v, FBZ_MODE, COLOR);
}

/// An add-on card with rows of 640 pixels and buffers `pages` of 4 KB
/// apart.
fn add_on(v: &mut Voodoo, pages: u32) {
    v.config_write(0x40, 1);
    set(v, FBI_INIT1, 10 << 4);
    set(v, FBI_INIT2, pages << 11);
    set(v, FBZ_MODE, COLOR);
}

/// The buffer at byte `base` with linear rows of `words`.
fn linear(base: u32, words: usize) -> Buffer {
    Buffer::new(base as usize / 2, Stride::linear(words))
}

/// Frame buffer writes as a job, in the buffer at `base` with linear
/// rows of `row_words`.
fn pixels(v: &Voodoo, base: u32, row_words: usize, words: Vec<Word>) -> Job {
    Job::Pixels {
        fb: v.fbi.ram.clone(),
        buffers: [Some(linear(base, row_words)), None],
        words,
    }
}

/// `words` in `v`'s memory, with the scene's jobs drawn at once.
fn alone(scene: &Scene) -> Vec<u16> {
    let mut v = Voodoo::with_workers(scene.board, 0);
    (scene.setup)(&mut v);
    (scene.jobs)(&mut v);
    v.flush();
    scene.end.iter().map(|&(at, _)| word(&v, at)).collect()
}

/// The scene with two workers: what was seen at the gate, the memory
/// after it, the meetings, and the jobs drawn whole.
fn held(scene: &Scene) -> (Seen, Vec<u16>, u64, u64) {
    let mut v = Voodoo::with_workers(scene.board, 2);
    (scene.setup)(&mut v);
    v.flush();

    let (held, other) = (scene.held, 1 - scene.held);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let open = |gate: &(Mutex<bool>, Condvar)| {
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    };
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let seen = std::thread::scope(|s| {
        let gate = &gate;
        let watchdog = s.spawn(move || {
            let late = wait
                .recv_timeout(std::time::Duration::from_secs(10))
                .is_err();
            if late {
                open(gate);
            }
            late
        });
        // Dropped if this panics, which opens the gate as well.
        let done = done;
        v.submit_outside(Job::HoldRow(held as i32, gate.clone()), None);
        let at_gate = v.pool.mark();
        (scene.jobs)(&mut v);
        v.submit_words();
        v.pool.give_out();

        let mut queue = v.pool.queue.shared.queue.lock().unwrap();
        let event = loop {
            if queue.done[other] >= queue.last {
                break Event::Finished;
            }
            if queue.meeting[other] > at_gate && queue.done[held] < at_gate {
                break Event::Waits;
            }
            queue = v.pool.queue.shared.idle.wait(queue).unwrap();
        };
        drop(queue);
        let memory = scene.shut.iter().map(|&(at, _)| word(&v, at)).collect();
        // Read last: shut now, the gate was shut all along.
        let shut = !*gate.0.lock().unwrap();
        let _ = done.send(());
        let late = watchdog.join().unwrap();
        open(gate);
        Seen {
            event,
            memory,
            shut,
            late,
        }
    });
    v.flush();

    let after = scene.end.iter().map(|&(at, _)| word(&v, at)).collect();
    let (meetings, wholes) = v.pool.meetings();
    (seen, after, meetings, wholes)
}

/// Draw the scene with no workers and with two, and check both. Returns
/// how many times the workers met.
fn check(scene: &Scene) -> u64 {
    let values = |words: &[(u32, u16)]| words.iter().map(|w| w.1).collect::<Vec<_>>();
    let alone = alone(scene);
    let (seen, after, meetings, wholes) = held(scene);
    println!("no workers: {alone:04X?}");
    println!("two workers: {seen:04X?}, then {after:04X?}");
    println!("{meetings} meetings, {wholes} jobs drawn whole");
    assert_eq!(alone, values(scene.end), "no workers");
    assert!(!seen.late && seen.shut, "the gate was opened too soon");
    match scene.expect {
        Event::Waits => assert_eq!(seen.event, Event::Waits, "the second job didn't wait"),
        Event::Finished => assert_eq!(seen.event, Event::Finished, "the second job waited"),
    }
    assert_eq!(wholes, scene.wholes, "jobs drawn whole");
    assert_eq!(seen.memory, values(scene.shut), "with the gate shut");
    assert_eq!(after, values(scene.end), "after the gate opened");
    meetings
}

#[test]
fn a_texel_read_waits_for_an_earlier_draw() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, A);
            poke(v, A, RED);
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            read(v);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(B_ROW_1, 0),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, GREEN)].concat(),
    });
}

#[test]
fn a_draw_waits_for_an_earlier_texel_read() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 1,
        setup: &|v| {
            voodoo3(v, A);
            poke(v, A, RED);
        },
        jobs: &|v| {
            read(v);
            draw(v, A, (0, 0), GREEN);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &[(A, RED)],
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, RED)].concat(),
    });
}

#[test]
fn a_texel_read_waits_for_an_earlier_depth_fill() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, A);
            set(v, COL_BUFFER_ADDR, B);
            set(v, AUX_BUFFER_ADDR, A);
            set(v, ZA_COLOR, GREEN as u32);
            clip(v, (0, 4), (0, 1));
            poke(v, A, RED);
        },
        jobs: &|v| {
            set(v, FBZ_MODE, DEPTH);
            set(v, FASTFILL_CMD, 0);
            set(v, FBZ_MODE, COLOR);
            read(v);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(B_ROW_1, 0),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, GREEN)].concat(),
    });
}

#[test]
fn a_texel_read_waits_for_earlier_frame_buffer_writes() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, A);
            set(v, COL_BUFFER_ADDR, A);
            poke(v, A, RED);
        },
        jobs: &|v| {
            v.lfb_write(0, (GREEN as u32) << 16 | GREEN as u32, !0);
            read(v);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(B_ROW_1, 0),
        end: &[
            &[(A, GREEN), (A + 2, GREEN), (A + 4, 0), (A + 6, 0)][..],
            &row(B_ROW_1, GREEN),
        ]
        .concat(),
    });
}

/// The first draw only reads A, as depth, so the texel is red either way.
#[test]
fn a_texel_read_over_an_earlier_depth_test_does_not_wait() {
    let meetings = check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, A);
            set(v, AUX_BUFFER_ADDR, A);
            for (at, value) in row(A, RED) {
                poke(v, at, value);
            }
        },
        jobs: &|v| {
            set(v, FBZ_MODE, COLOR | DEPTH_LESS);
            draw(v, B, (0, 0), GREEN);
            set(v, FBZ_MODE, COLOR);
            read(v);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B_ROW_1, RED),
        end: &[&row(B, GREEN)[..], &row(B_ROW_1, RED)].concat(),
    });
    assert_eq!(meetings, 0);
}

/// The second draw only reads A, as depth.
#[test]
fn a_depth_test_over_an_earlier_texel_read_does_not_wait() {
    let meetings = check(&Scene {
        board: Board::Voodoo3,
        held: 1,
        setup: &|v| {
            voodoo3(v, A);
            set(v, AUX_BUFFER_ADDR, A);
            for (at, value) in row(A, RED) {
                poke(v, at, value);
            }
        },
        jobs: &|v| {
            read(v);
            set(v, FBZ_MODE, COLOR | DEPTH_LESS);
            draw(v, B, (0, 0), GREEN);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B, GREEN),
        end: &[&row(B, GREEN)[..], &row(B_ROW_1, RED)].concat(),
    });
    assert_eq!(meetings, 0);
}

/// The depth B's row 1 is tested against is A's row 0, which the first
/// draw turns from 0, where the test fails, to green, where it passes.
#[test]
fn a_depth_test_waits_for_colour_under_it() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, AUX_BUFFER_ADDR, BELOW_A);
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            set(v, FBZ_MODE, COLOR | DEPTH_LESS);
            draw(v, B, (0, 1), BLUE);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(B_ROW_1, 0),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, BLUE)].concat(),
    });
}

/// Both draws test against A's row 0, one as row 1 below A: neither
/// writes it.
#[test]
fn depth_tests_over_each_other_do_not_wait() {
    let meetings = check(&Scene {
        board: Board::Voodoo3,
        held: 1,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, FBZ_MODE, COLOR | DEPTH_LESS);
            for (at, value) in row(A, RED) {
                poke(v, at, value);
            }
        },
        jobs: &|v| {
            set(v, AUX_BUFFER_ADDR, BELOW_A);
            draw(v, B, (0, 1), GREEN);
            set(v, AUX_BUFFER_ADDR, A);
            draw(v, B, (0, 0), BLUE);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B, BLUE),
        end: &[&row(B, BLUE)[..], &row(B_ROW_1, GREEN), &row(A, RED)].concat(),
    });
    assert_eq!(meetings, 0);
}

/// Row 0 turns the texel from red to its inverse, and row 1 takes that
/// and turns it back.
#[test]
fn a_job_over_its_own_texture_is_drawn_whole() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, A);
            set(v, COL_BUFFER_ADDR, A);
            set(v, FBZ_MODE, CLIP | COLOR);
            set(v, FBZ_COLOR_PATH, TEXTURED | INVERTED);
            clip(v, (0, 1), (0, 2));
            poke(v, A, RED);
        },
        jobs: &|v| triangle(v, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]),
        expect: Event::Waits,
        wholes: 1,
        shut: &[(A + 1280, 0)],
        end: &[(A, !RED), (A + 1280, RED)],
    });
}

#[test]
fn draws_with_no_overlap_do_not_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            poke(v, APART, BLUE);
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            read(v);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B_ROW_1, BLUE),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, BLUE)].concat(),
    });
}

/// The draws' rows 0 and 1 end where the texture starts.
#[test]
fn a_texture_right_after_the_buffer_does_not_wait() {
    const TEXTURE: u32 = A + 2 * 1280;
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, TEXTURE);
            set(v, FBZ_MODE, CLIP | COLOR);
            clip(v, (0, 640), (0, 2));
            poke(v, TEXTURE, BLUE);
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            read(v);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B_ROW_1, BLUE),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, BLUE)].concat(),
    });
}

#[test]
fn an_unused_depth_buffer_does_not_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, AUX_BUFFER_ADDR, APART);
            poke(v, APART, BLUE);
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            read(v);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(B_ROW_1, BLUE),
        end: &[&row(A, GREEN)[..], &row(B_ROW_1, BLUE)].concat(),
    });
}

/// A Voodoo2's texture and buffer are both at 0, each in its own memory.
#[test]
fn separate_texture_memory_does_not_wait() {
    let meetings = check(&Scene {
        board: Board::Voodoo2,
        held: 0,
        setup: &|v| {
            add_on(v, 150);
            set(v, FBI_INIT3, 0x001E_4000);
            set(v, T_LOD, 0);
            set(v, TEX_BASE_ADDR, 0);
            set(v, TEXTURE_MODE, DECAL);
            for tmu in &v.tmu {
                tmu.ram.set(0, BLUE);
            }
        },
        jobs: &|v| {
            set(v, FBZ_COLOR_PATH, 0);
            color(v, GREEN);
            four(v, 0, 0);
            set(v, FBZ_COLOR_PATH, TEXTURED);
            four(v, 0, 1);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(1280, BLUE),
        end: &[&row(0, GREEN)[..], &row(1280, BLUE)].concat(),
    });
    assert_eq!(meetings, 0);
}

#[test]
fn overlapping_buffers_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            draw(v, BELOW_A, (0, 1), BLUE);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A, 0),
        end: &row(A, BLUE),
    });
}

#[test]
fn a_depth_fill_waits_for_colour_under_it() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, AUX_BUFFER_ADDR, BELOW_A);
            set(v, ZA_COLOR, 0x1234);
            clip(v, (0, 4), (1, 2));
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            set(v, FBZ_MODE, DEPTH);
            set(v, FASTFILL_CMD, 0);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A, 0),
        end: &row(A, 0x1234),
    });
}

/// Row 2 of 1280 bytes a row is row 1 of 2560.
#[test]
fn a_stride_change_waits() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| {
            draw(v, A, (0, 2), GREEN);
            set(v, COL_BUFFER_STRIDE, 2560);
            draw(v, A, (0, 1), BLUE);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A + 2560, 0),
        end: &row(A + 2560, BLUE),
    });
}

#[test]
fn pixels_in_an_overlapping_buffer_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            set(v, COL_BUFFER_ADDR, BELOW_A);
            // Row 1: a row is 2048 pixels of the window, two a dword.
            v.lfb_write(1024, (BLUE as u32) << 16 | BLUE as u32, !0);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A, 0),
        end: &[(A, BLUE), (A + 2, BLUE), (A + 4, GREEN), (A + 6, GREEN)],
    });
}

/// Two pixels from pixel `x` of row `y` of the buffer at `base`, both
/// `c`, written through the linear frame buffer with the pixel pipeline
/// on (`Job::Lfb`), which draws them as they are.
fn lfb(v: &mut Voodoo, base: u32, (x, y): (u32, u32), c: u16) {
    set(v, COL_BUFFER_ADDR, base);
    set(v, FBZ_COLOR_PATH, 0);
    set(v, LFB_MODE, 1 << 8);
    let at = 0x100_0000 + 2 * (y * 2048 + x);
    v.write(at, (c as u32) << 16 | c as u32, !0, Now::default());
}

/// Pixels written through the pipeline on a row the held worker doesn't
/// draw go on, behind the draw before them on its row.
#[test]
fn pipeline_writes_on_another_row_do_not_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            lfb(v, A, (0, 1), BLUE);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &[(A, 0), (A + 1280, BLUE), (A + 1282, BLUE)],
        end: &[(A, GREEN), (A + 1280, BLUE), (A + 1282, BLUE)],
    });
}

/// Pixels 640 and 641 of row 0 are past the row's 640 pixels, on pixels
/// 0 and 1 of row 1, which the other worker draws.
#[test]
fn pipeline_writes_past_the_row_are_drawn_whole() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| lfb(v, A, (640, 0), BLUE),
        expect: Event::Waits,
        wholes: 1,
        shut: &[(A + 1280, 0)],
        end: &[(A + 1280, BLUE), (A + 1282, BLUE)],
    });
}

/// Two writes to one word, one of them on another row than the word's.
#[test]
fn pixels_out_of_step_are_drawn_whole() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| voodoo3(v, APART),
        jobs: &|v| {
            let word = |row, value| Word {
                row,
                at: A / 2,
                value,
            };
            let job = pixels(v, A, 640, vec![word(0, GREEN), word(1, BLUE)]);
            v.submit_outside(job, None);
        },
        expect: Event::Waits,
        wholes: 1,
        shut: &[(A, 0)],
        end: &[(A, BLUE)],
    });
}

/// Pixel 256 of depth row 0 is past the row's 256 pixels, on pixel 0 of
/// row 1. The colour buffer's rows are long enough.
#[test]
fn a_depth_buffer_narrower_than_the_reach_is_drawn_whole() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, COL_BUFFER_ADDR, B);
            set(v, AUX_BUFFER_ADDR, APART);
            set(v, AUX_BUFFER_STRIDE, 512);
            set(v, FBZ_MODE, CLIP | DEPTH_ALWAYS | DEPTH);
            set(v, START_Z, 0x1000 << 12);
            set(v, D_Z_DX, 0);
            set(v, D_Z_DY, 0x1000 << 12);
            clip(v, (0, 257), (0, 2));
        },
        jobs: &|v| triangle(v, [(0.0, 0.0), (1024.0, 0.0), (0.0, 1024.0)]),
        expect: Event::Waits,
        wholes: 1,
        shut: &[(APART + 0x200, 0)],
        end: &[(APART + 0x200, 0x2000)],
    });
}

/// Row 1's depth is on row 0's colour.
#[test]
fn colour_over_its_own_depth_is_drawn_whole() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, COL_BUFFER_ADDR, A);
            set(v, AUX_BUFFER_ADDR, BELOW_A);
            set(v, FBZ_MODE, CLIP | DEPTH_ALWAYS | COLOR | DEPTH);
            set(v, START_Z, 0x1234 << 12);
            set(v, D_Z_DX, 0);
            set(v, D_Z_DY, 0);
            color(v, GREEN);
            clip(v, (0, 1), (0, 2));
        },
        jobs: &|v| triangle(v, [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)]),
        expect: Event::Waits,
        wholes: 1,
        shut: &[(A, 0)],
        end: &[(BELOW_A, 0x1234), (A, 0x1234), (A + 1280, GREEN)],
    });
}

/// Buffer 1 starts on row 3 of buffer 0, at pixel 128.
#[test]
fn a_voodoo_graphics_waits_where_its_buffers_overlap() {
    check(&Scene {
        board: Board::Standard,
        held: 1,
        setup: &|v| add_on(v, 1),
        jobs: &|v| {
            color(v, GREEN);
            four(v, 128, 3);
            set(v, FBZ_MODE, COLOR | 1 << 14);
            color(v, BLUE);
            four(v, 0, 0);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(0x1000, 0),
        end: &row(0x1000, BLUE),
    });
}

#[test]
fn rows_of_one_buffer_do_not_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, AUX_BUFFER_ADDR, A);
            set(v, FBZ_MODE, CLIP | COLOR);
        },
        jobs: &|v| {
            clip(v, (0, 4), (0, 1));
            draw(v, A, (0, 0), GREEN);
            clip(v, (0, 8), (0, 2));
            draw(v, A, (0, 1), BLUE);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(A + 1280, BLUE),
        end: &[&row(A, GREEN)[..], &row(A + 1280, BLUE)].concat(),
    });
}

#[test]
fn buffers_side_by_side_do_not_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, FBZ_MODE, CLIP | COLOR);
            clip(v, (0, 4), (0, 2));
        },
        jobs: &|v| {
            draw(v, A, (0, 0), GREEN);
            draw(v, A + 2560, (0, 1), BLUE);
        },
        expect: Event::Finished,
        wholes: 0,
        shut: &row(A + 3840, BLUE),
        end: &[&row(A, GREEN)[..], &row(A + 3840, BLUE)].concat(),
    });
}

/// Both strides are 2048 words: pixel 64 of row 0 of the linear rows is
/// pixel 0 of row 1 of the tiles.
#[test]
fn linear_and_tiled_rows_with_the_same_words_wait() {
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, FBZ_MODE, CLIP | COLOR);
        },
        jobs: &|v| {
            set(v, COL_BUFFER_STRIDE, 0x1000);
            clip(v, (64, 68), (0, 1));
            draw(v, A, (64, 0), GREEN);
            set(v, COL_BUFFER_STRIDE, 0x8001);
            clip(v, (0, 4), (1, 2));
            draw(v, A, (0, 1), BLUE);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A + 128, 0),
        end: &row(A + 128, BLUE),
    });
}

/// Row 4 of the buffer drawn first is A's row 5. Both draws into A have
/// the same registers, and a clip rectangle that takes in that row. Only
/// the second draws there.
#[test]
fn a_later_triangle_in_the_same_state_waits() {
    const C: u32 = A + 1280;
    check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, FBZ_MODE, CLIP | COLOR);
        },
        jobs: &|v| {
            clip(v, (0, 4), (4, 5));
            draw(v, C, (0, 4), GREEN);
            clip(v, (0, 4), (0, 8));
            draw(v, A, (0, 0), BLUE);
            four(v, 0, 5);
        },
        expect: Event::Waits,
        wholes: 0,
        shut: &row(A + 5 * 1280, 0),
        end: &[&row(A + 5 * 1280, BLUE)[..], &row(A, BLUE)].concat(),
    });
}

/// The second triangle reaches past the depth rows, as the one in
/// `a_depth_buffer_narrower_than_the_reach_is_drawn_whole` does. The
/// first is drawn with the same registers, but doesn't.
#[test]
fn a_later_triangle_past_its_depth_rows_is_drawn_whole() {
    let meetings = check(&Scene {
        board: Board::Voodoo3,
        held: 0,
        setup: &|v| {
            voodoo3(v, APART);
            set(v, COL_BUFFER_ADDR, B);
            set(v, AUX_BUFFER_ADDR, APART);
            set(v, AUX_BUFFER_STRIDE, 512);
            set(v, FBZ_MODE, CLIP | DEPTH_ALWAYS | DEPTH);
            set(v, START_Z, 0x1000 << 12);
            set(v, D_Z_DX, 0);
            set(v, D_Z_DY, 0x1000 << 12);
            clip(v, (0, 257), (0, 2));
        },
        jobs: &|v| {
            triangle(v, [(0.0, 0.0), (16.0, 0.0), (0.0, 1.0)]);
            triangle(v, [(0.0, 0.0), (1024.0, 0.0), (0.0, 1024.0)]);
        },
        expect: Event::Waits,
        wholes: 1,
        shut: &[(APART + 0x200, 0)],
        end: &[(APART, 0x1000), (APART + 0x200, 0x2000)],
    });
    assert_eq!(meetings, 1);
}

/// How many times the workers were told to meet.
fn meetings(v: &Voodoo) -> u64 {
    v.pool.meetings().0
}

#[test]
fn a_meeting_starts_the_record_again() {
    let run = |workers: usize| {
        let mut v = Voodoo::with_workers(Board::Voodoo3, workers);
        voodoo3(&mut v, A);
        poke(&v, A, RED);
        let mut met = Vec::new();
        draw(&mut v, A, (0, 0), GREEN);
        met.push(meetings(&v));
        read(&mut v);
        met.push(meetings(&v));
        for _ in 0..4 {
            read(&mut v);
        }
        met.push(meetings(&v));
        draw(&mut v, A, (0, 0), BLUE);
        met.push(meetings(&v));
        // A meeting of its own, which isn't counted.
        let bytes = Job::bytes(v.fbi.ram.clone(), APART as usize, vec![7; 4]);
        v.submit_outside(bytes, None);
        read(&mut v);
        met.push(meetings(&v));
        v.flush();
        (met, v.fbi.ram.to_bytes())
    };
    let ((_, alone), (met, memory)) = (run(0), run(2));
    assert_eq!(met, [0, 1, 1, 2, 2]);
    assert!(memory == alone, "the memory is as with no workers");
}

/// A triangle over the first pixels of row `y` of the buffer drawn into:
/// with no texture units in `c`, else as fbzColorPath and they say.
fn job(v: &mut Voodoo, y: u32, c: u16, units: usize) -> Job {
    let on = |bits: u16| if c & bits != 0 { 255 << 12 } else { 0 };
    let mut p = TriParams {
        startr: on(RED),
        startg: on(GREEN),
        startb: on(BLUE),
        ..Default::default()
    };
    for (t, p) in v.tmu.iter_mut().zip(&mut p.tmu).take(units) {
        p.lodbase = t.prepare(&v.reg[..]);
    }
    let st = v.raster_state(v.fbi.rgboffs[0] as usize / 2, units);
    let y = y as f32;
    let verts = [(0.0, y), (16.0, y), (0.0, y + 1.0)];
    Job::Triangle {
        st,
        p,
        verts,
        texcount: units,
    }
}

/// The jobs of `a_texel_read_waits_for_an_earlier_draw`.
fn draw_and_read(v: &mut Voodoo) -> [Job; 2] {
    voodoo3(v, A);
    poke(v, A, RED);
    set(v, COL_BUFFER_ADDR, A);
    let draw = job(v, 0, GREEN, 0);
    set(v, COL_BUFFER_ADDR, B);
    set(v, FBZ_COLOR_PATH, TEXTURED);
    [draw, job(v, 1, 0, 1)]
}

/// The first `words` of the buffer at byte `base`, filled.
fn fill(fb: &Vram, base: u32, words: usize) -> Job {
    Job::Rows {
        fb: fb.clone(),
        base: base as usize / 2,
        rowpixels: words,
        rows: (0, 1),
        columns: (0, words),
        value: GREEN,
    }
}

/// The 65th range of texels joins the one closest to it, with the
/// memory between them, and the workers don't meet for it. The gaps of
/// the others stay out, and a write into the joined one's gap meets.
#[test]
fn a_full_record_joins_the_closest_textures() {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    set(&mut v, FBZ_COLOR_PATH, TEXTURED);
    let fb = v.fbi.ram.clone();
    let Job::Triangle { st, p, verts, .. } = job(&mut v, 0, 0, 1) else {
        unreachable!()
    };
    // 64x64 texels of a byte each, and no buffers.
    let read = |at: u32| {
        let mut st = st.clone();
        let t = st.tmu[0].as_mut().unwrap();
        (t.mode, t.wmask, t.hmask) = (1 << 27, 63, 63);
        t.lodoffset[0] = at;
        Job::Triangle {
            st,
            p,
            verts,
            texcount: 1,
        }
    };
    let mut record = Record::default();
    for i in 0..64 {
        assert_eq!(record.turn(&read(i * 0x2000)), Turn::Queued, "read {i}");
    }
    let gap = fill(&fb, 0x1000, 0x800);
    assert_eq!(record.turn(&gap), Turn::Queued, "the gap");
    // 400h bytes past the last, which ends at 7F000h.
    assert_eq!(record.turn(&read(0x7_F400)), Turn::Queued);
    let mut expect: Vec<Range> = (0..63).map(|i| (i * 0x2000, i * 0x2000 + 0x1000)).collect();
    expect.push((0x7_E000, 0x8_0400));
    assert_eq!(record.textures, expect);
    assert_eq!(record.buffers.len(), 1, "the gap's fill");
    assert_eq!(
        record.turn(&fill(&fb, 0x2_1000, 0x800)),
        Turn::Queued,
        "another gap"
    );
    assert_eq!(
        record.turn(&fill(&fb, 0x7_F000, 0x200)),
        Turn::Meet,
        "the joined gap"
    );
}

#[test]
fn a_ninth_buffer_meets() {
    let fb = Vram::new(0x1_0000);
    let mut record = Record::default();
    for i in 0..8 {
        let turn = record.turn(&fill(&fb, i * 0x1000, 16));
        assert_eq!(turn, Turn::Queued, "buffer {i}");
    }
    assert_eq!(record.turn(&fill(&fb, 0x8000, 16)), Turn::Meet);
    let range = (0x8000, 0x8020);
    let ninth = Recorded {
        buffer: linear(0x8000, 16),
        used: range,
        written: range,
    };
    assert_eq!(record.buffers, [ninth]);
}

#[test]
fn held_back_jobs_meet_when_they_are_released() {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 2);
    for job in draw_and_read(&mut v) {
        let access = Access {
            pinned: true,
            ..Default::default()
        };
        assert!(v.backlog.borrow_mut().push(job, access).is_empty());
    }
    v.release_backlog();
    v.flush();
    assert_eq!(meetings(&v), 1);
    for (at, value) in [row(A, GREEN), row(B_ROW_1, GREEN)].concat() {
        assert_eq!(word(&v, at), value, "{at:X}");
    }
}

#[test]
fn one_worker_does_not_meet() {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 1);
    for job in draw_and_read(&mut v) {
        v.pool.submit(job);
    }
    v.flush();
    assert_eq!(meetings(&v), 0);
    for (at, value) in [row(A, GREEN), row(B_ROW_1, GREEN)].concat() {
        assert_eq!(word(&v, at), value, "{at:X}");
    }
}

/// A triangle that starts above row 0 counts the same pixels over its
/// own texture, where it is drawn whole, as with the texture apart.
#[test]
fn a_job_drawn_whole_counts_the_same_pixels() {
    let counted = |texture: u32| {
        let mut v = Voodoo::with_workers(Board::Voodoo3, 2);
        voodoo3(&mut v, texture);
        set(&mut v, COL_BUFFER_ADDR, A);
        set(&mut v, FBZ_MODE, CLIP | COLOR);
        set(&mut v, FBZ_COLOR_PATH, TEXTURED);
        clip(&mut v, (0, 4), (0, 2));
        triangle(&mut v, [(0.0, -8.0), (16.0, -8.0), (0.0, 8.0)]);
        v.flush();
        let wholes = v.pool.meetings().1;
        (wholes, v.pool.stats())
    };
    let (shared, whole) = (counted(APART), counted(A));
    assert_eq!((shared.0, whole.0), (0, 1), "jobs drawn whole");
    assert!(shared.1.pixels_out > 0, "{:?}", shared.1);
    assert_eq!(whole.1, shared.1);
}

/// If the workers hang, the test fails after 10 seconds.
#[test]
fn a_meeting_goes_on_after_a_worker_panics() {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut v = Voodoo::with_workers(Board::Voodoo3, 2);
        let jobs = draw_and_read(&mut v);
        v.pool.submit(Job::Panic);
        for job in jobs {
            v.pool.submit(job);
        }
        let flush = std::panic::AssertUnwindSafe(|| v.pool.flush());
        let panicked = std::panic::catch_unwind(flush).is_err();
        v.pool.flush();
        let _ = done.send((panicked, meetings(&v)));
    });
    let result = wait.recv_timeout(std::time::Duration::from_secs(10));
    assert_eq!(result, Ok((true, 1)));
}

/// The bytes the first unit takes texels from, with `t_lod` and the
/// texture at `base`, after `change`.
fn texels(t_lod: u32, base: u32, change: impl Fn(&mut TmuRaster)) -> Vec<Range> {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, base);
    set(&mut v, T_LOD, t_lod);
    let Job::Triangle { mut st, .. } = job(&mut v, 0, 0, 1) else {
        unreachable!()
    };
    let t = st.tmu[0].as_mut().unwrap();
    change(t);
    let mut ranges = Vec::new();
    order::texels(t, |range| order::join(&mut ranges, range));
    ranges.sort();
    let span = t.texel_span();
    let within = |r: &Range| span.0 <= r.0 && r.1 <= span.1;
    assert!(ranges.iter().all(within), "{span:X?} holds {ranges:X?}");
    ranges
}

#[test]
fn texel_ranges_are_never_smaller() {
    let keep = |_: &mut TmuRaster| ();
    for (t_lod, range) in [
        (0, (0x10_0000, 0x12_0000)),
        (0x104, (0x12_0000, 0x12_8000)),
        (0x208, (0x12_8000, 0x12_A000)),
        (0x200, (0x10_0000, 0x12_A000)),
    ] {
        assert_eq!(texels(t_lod, A, keep), [range], "tLOD {t_lod:X}");
    }
    // The end of the memory, and around to its start.
    let wrapped = [(0, 0x1_0000), (0xFF_0000, 0x100_0000)];
    assert_eq!(texels(0, 0xFF_0000, keep), wrapped);
    // Level 1 away from level 0, with B between them.
    let apart = texels(0x100, A, |t| t.lodoffset[1] = 0x40_0000);
    let levels = [(0x10_0000, 0x12_0000), (0x40_0000, 0x40_8000)];
    assert_eq!(apart, levels);

    // Unit 0 has memory of its own, so only unit 1 reads this one.
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, A);
    set(&mut v, COL_BUFFER_ADDR, B);
    let mut job = job(&mut v, 0, 0, 2);
    if let Job::Triangle { st, .. } = &mut job {
        st.tmu[0].as_mut().unwrap().ram = Vram::new(16);
        st.tmu[1].as_mut().unwrap().lodoffset[0] = APART;
    }
    let mut record = Record::default();
    assert_eq!(record.turn(&job), Turn::Queued);
    let unit_1 = (APART as u64, APART as u64 + 0x2_0000);
    assert_eq!(record.textures, [unit_1]);
}

/// How a triangle goes out, and the texels recorded, after `change`:
/// unit 0's texture is the colour buffer, and unit 1's is apart.
fn two_units(change: impl Fn(&mut RasterState)) -> (Turn, Vec<Range>) {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, A);
    set(&mut v, COL_BUFFER_ADDR, A);
    let mut job = job(&mut v, 0, 0, 2);
    if let Job::Triangle { st, .. } = &mut job {
        st.tmu[1].as_mut().unwrap().lodoffset[0] = APART;
        change(st);
    }
    let mut record = Record::default();
    (record.turn(&job), record.textures)
}

/// Unit 0 passes on unit 1's colour, and unit 1's texels still count.
#[test]
fn a_unit_that_passes_on_a_colour_reads_no_texels() {
    let unit_1 = (APART as u64, APART as u64 + 0x2_0000);
    let passes = two_units(|st| st.tmu[0].as_mut().unwrap().mode = 0);
    assert_eq!(passes, (Turn::Queued, vec![unit_1]));
    assert_eq!(two_units(|_| ()), (Turn::Alone, Vec::new()));
}

/// Only unit 0 sends its configuration, and unit 1's texels still count.
#[test]
fn a_unit_that_sends_its_configuration_reads_no_texels() {
    let unit_1 = (APART as u64, APART as u64 + 0x2_0000);
    let sends = two_units(|st| st.send_config = Some(0));
    assert_eq!(sends, (Turn::Queued, vec![unit_1]));
    assert_eq!(two_units(|_| ()), (Turn::Alone, Vec::new()));
}

/// A triangle over row 0 of a Voodoo3's buffers, after `setup` and then
/// `change`.
fn untextured(setup: impl Fn(&mut Voodoo), change: impl Fn(&mut RasterState)) -> Job {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, APART);
    set(&mut v, COL_BUFFER_ADDR, A);
    setup(&mut v);
    let mut job = job(&mut v, 0, GREEN, 0);
    if let Job::Triangle { st, .. } = &mut job {
        change(st);
    }
    job
}

/// The buffers the record has after `job`, which is queued.
fn recorded(job: &Job) -> Vec<(Buffer, Range)> {
    let mut record = Record::default();
    assert_eq!(record.turn(job), Turn::Queued);
    record.buffers.iter().map(|r| (r.buffer, r.used)).collect()
}

/// `range` holds `inner` and is within `outer`.
fn check_range(range: Range, inner: Range, outer: Range) {
    let holds = |a: Range, b: Range| a.0 <= b.0 && b.1 <= a.1;
    let right = holds(range, inner) && holds(outer, range);
    assert!(right, "{range:X?} for {inner:X?} to {outer:X?}");
}

#[test]
fn written_ranges_are_never_smaller() {
    let a = A as u64;
    let keep = |_: &mut RasterState| ();

    // Columns and rows of the clip rectangle.
    let clipped = |v: &mut Voodoo| {
        set(v, FBZ_MODE, CLIP | COLOR);
        clip(v, (0, 4), (0, 2));
    };
    let buffers = recorded(&untextured(clipped, keep));
    assert_eq!(buffers.len(), 1);
    assert_eq!(buffers[0].0, linear(A, 640));
    check_range(buffers[0].1, (a, a + 0x508), (a, a + 0xA00));

    // Depth rows of 256 pixels, and columns past their end. The job is
    // drawn whole, so it isn't in a record.
    let narrow = untextured(
        |v| {
            set(v, AUX_BUFFER_ADDR, 0x8_0000);
            set(v, AUX_BUFFER_STRIDE, 512);
            set(v, FBZ_MODE, CLIP | DEPTH);
        },
        keep,
    );
    let Job::Triangle { st, .. } = &narrow else {
        unreachable!()
    };
    let (rows, columns) = (Some((0, 2)), (0, 300));
    let size = st.fb.bytes() as u64;
    let uses = order::uses(order::buffers(st, true), rows, columns, size);
    let [None, Some(depth)] = uses else {
        panic!("depth alone")
    };
    check_range(depth.range, (0x8_0000, 0x8_0458), (0x8_0000, 0x8_0500));

    // Ten tiles a row, and one row of the second row of tiles.
    let tiled = |v: &mut Voodoo| {
        set(v, COL_BUFFER_ADDR, 0);
        set(v, COL_BUFFER_STRIDE, 0x8000 | 10);
        set(v, FBZ_MODE, CLIP | COLOR);
        clip(v, (0, 640), (0, 33));
    };
    let buffers = recorded(&untextured(tiled, keep));
    check_range(buffers[0].1, (0, 0x1_3080), (0, 0x1_4000));

    // Without clipping: its own rows, or all of the memory where they
    // may wrap around.
    let mut two_rows = untextured(|_| (), keep);
    if let Job::Triangle { verts, .. } = &mut two_rows {
        *verts = [(0.0, 0.0), (16.0, 0.0), (0.0, 2.0)];
    }
    let buffers = recorded(&two_rows);
    let first = (a, a + 1280 + 2 * 12);
    check_range(buffers[0].1, first, (0, B as u64));
    let wraps = |st: &mut RasterState| {
        st.fbz_mode |= 1 << 17;
        (st.yorigin, st.ymask) = (0, 0x3FF);
    };
    let buffers = recorded(&untextured(|_| (), wraps));
    assert_eq!(buffers, [(linear(A, 640), (0, size))]);

    // Depth alone.
    let depth = |v: &mut Voodoo| {
        set(v, AUX_BUFFER_ADDR, APART);
        set(v, FBZ_MODE, CLIP | DEPTH);
        clip(v, (0, 4), (0, 2));
    };
    let buffers = recorded(&untextured(depth, keep));
    assert_eq!(buffers.len(), 1, "no colour");
    assert_eq!(buffers[0].0, linear(APART, 640));

    // Words in two buffers: not the memory between them.
    let fb = Vram::new(0x40_0000);
    let (first, second) = (linear(A, 640), linear(APART, 640));
    let words = [A, APART].map(|at| Word {
        row: 0,
        at: at / 2,
        value: GREEN,
    });
    let buffers = recorded(&Job::Pixels {
        fb: fb.clone(),
        buffers: [Some(first), Some(second)],
        words: words.to_vec(),
    });
    let at = APART as u64;
    assert_eq!(buffers, [(first, (a, a + 2)), (second, (at, at + 2))]);

    // Part of row 1.
    let buffers = recorded(&Job::Rows {
        fb,
        base: A as usize / 2,
        rowpixels: 640,
        rows: (1, 2),
        columns: (2, 6),
        value: GREEN,
    });
    let row_1 = (a + 1280, a + 2560);
    check_range(buffers[0].1, (a + 1284, a + 1292), row_1);
}

/// The auxiliary buffer counts where a triangle writes it or needs its
/// value.
#[test]
fn a_depth_buffer_counts_only_where_it_is_used() {
    const BLEND: u32 = 1 << 4;
    const ALPHA_PLANES: u32 = 1 << 18;
    const TEST: u32 = 1 << 4;
    const LESS: u32 = 1 << 5;
    let aux = |fbz: u32, alpha: u32| {
        let job = untextured(
            |v| set(v, AUX_BUFFER_ADDR, APART),
            |st| (st.fbz_mode, st.alpha_mode) = (COLOR | fbz, alpha),
        );
        let Job::Triangle { st, .. } = &job else {
            unreachable!()
        };
        order::buffers(st, true)[1]
    };
    let used = |written| Some((linear(APART, 640), written));
    for (fbz, alpha, expect) in [
        (0, 0, None),
        (LESS, 0, None),
        (ALPHA_PLANES, 0, None),
        (0, BLEND, None),
        // "Never" and "always".
        (TEST, BLEND, None),
        (DEPTH_ALWAYS, BLEND, None),
        (ALPHA_PLANES, BLEND, used(false)),
        (DEPTH, 0, used(true)),
        (DEPTH_ALWAYS | DEPTH, BLEND, used(true)),
    ] {
        assert_eq!(aux(fbz, alpha), expect, "{fbz:X}, {alpha:X}");
    }
    for function in 1..7u32 {
        assert_eq!(aux(TEST | function << 5, 0), used(false), "{function}");
    }
}

/// A triangle isn't looked at where the one before it had the same state,
/// and is where anything its ranges come from has changed: all of it
/// where its buffers or clip rectangle did, else only its texels. The
/// record is emptied between them, and stays empty where the second
/// isn't looked at.
#[test]
fn a_changed_state_is_looked_at() {
    type Change<'a> = &'a dyn Fn(&mut RasterState);
    fn unit(st: &mut RasterState) -> &mut TmuRaster {
        st.tmu[0].as_mut().unwrap()
    }
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, 0x70_0000);
    set(&mut v, COL_BUFFER_ADDR, A);
    set(&mut v, AUX_BUFFER_ADDR, B);
    set(&mut v, FBZ_MODE, CLIP | COLOR | DEPTH);
    set(&mut v, FBZ_COLOR_PATH, TEXTURED);
    clip(&mut v, (4, 8), (1, 2));
    let Job::Triangle { st, p, verts, .. } = job(&mut v, 1, 0, 1) else {
        unreachable!()
    };
    let turn = |record: &mut Record, change: &dyn Fn(&mut RasterState)| {
        let mut st = st.clone();
        change(&mut st);
        let job = Job::Triangle {
            st,
            p,
            verts,
            texcount: 1,
        };
        assert_eq!(record.turn(&job), Turn::Queued);
    };
    // Whether the second triangle's texels were looked at, and whether
    // all of it was.
    let looked_at = |change: &dyn Fn(&mut RasterState)| {
        let mut record = Record::default();
        turn(&mut record, &|_| ());
        record.buffers.clear();
        record.textures.clear();
        let full = record.full;
        turn(&mut record, change);
        let whole = record.full > full;
        assert_eq!(whole, !record.buffers.is_empty());
        (!record.textures.is_empty(), whole)
    };
    assert_eq!(looked_at(&|_| ()), (false, false), "the same state");
    let dithering = looked_at(&|st| st.fbz_mode ^= 1 << 8);
    assert_eq!(dithering, (false, false), "dithering");

    // The buffers' and the clip rectangle's, and then the texels'.
    let changes: [(&str, Change); 19] = [
        ("dest", &|st| st.dest += 0x1000),
        ("stride", &|st| st.stride = Stride::linear(320)),
        ("aux", &|st| st.aux = Some(APART as usize / 2)),
        ("aux_stride", &|st| st.aux_stride = Stride::linear(320)),
        ("colour writes", &|st| st.fbz_mode ^= COLOR),
        ("depth writes", &|st| st.fbz_mode ^= DEPTH),
        ("clipping", &|st| st.fbz_mode ^= CLIP),
        ("left", &|st| st.clip_left_right = 8),
        ("right", &|st| st.clip_left_right = 4 << 16 | 16),
        ("low", &|st| st.clip_low_y_high_y = 2),
        ("high", &|st| st.clip_low_y_high_y = 1 << 16 | 4),
        ("mask", &|st| unit(st).mask = 0x7F_FFFF),
        ("mode", &|st| unit(st).mode ^= 8 << 8),
        ("lodmin", &|st| unit(st).lodmin = 0x100),
        ("lodmax", &|st| unit(st).lodmax = 0x100),
        ("lodmask", &|st| unit(st).lodmask ^= 1),
        ("lodoffset", &|st| unit(st).lodoffset[0] = APART),
        ("wmask", &|st| unit(st).wmask = 127),
        ("hmask", &|st| unit(st).hmask = 127),
    ];
    for (i, (name, change)) in changes.into_iter().enumerate() {
        let (texels, whole) = looked_at(change);
        assert!(texels, "{name}: texels");
        assert_eq!(whole, i < 11, "{name}: all of it");
    }
}

/// A triangle whose texels alone changed is looked at for them alone:
/// where they are apart from all that was written, that is one
/// comparison, or one for each buffer where they lie between two. Where
/// they are over something written, it gets the whole check, and meets
/// or is drawn whole.
#[test]
fn a_new_texture_in_the_same_buffers_is_looked_at_alone() {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    voodoo3(&mut v, APART);
    set(&mut v, COL_BUFFER_ADDR, B);
    set(&mut v, FBZ_MODE, CLIP | COLOR);
    set(&mut v, FBZ_COLOR_PATH, TEXTURED);
    clip(&mut v, (0, 4), (0, 2));
    let Job::Triangle { st, p, verts, .. } = job(&mut v, 0, 0, 1) else {
        unreachable!()
    };
    // 256x256 texels of two bytes each, at `at`.
    let read = |at: u32| {
        let mut st = st.clone();
        st.tmu[0].as_mut().unwrap().lodoffset[0] = at;
        Job::Triangle {
            st,
            p,
            verts,
            texcount: 1,
        }
    };
    let mut record = Record::default();
    // Row 0 of A, written.
    assert_eq!(record.turn(&fill(&v.fbi.ram, A, 640)), Turn::Queued);
    let mut turns = Vec::new();
    // Apart, between A and B, apart, over A, and over B.
    for at in [APART, A + 0x8_0000, APART + 0x4_0000, A, B] {
        turns.push((record.turn(&read(at)), record.full));
    }
    use Turn::*;
    let expect = [(Queued, 1), (Queued, 1), (Queued, 1), (Meet, 2), (Alone, 3)];
    assert_eq!(turns, expect);
}

/// Frame buffer writes to another buffer send those collected so far, to
/// the workers or held back, so each job has its own buffer.
#[test]
fn words_for_another_buffer_are_a_job_of_their_own() {
    let queue = |v: &Voodoo| {
        for base in [A, B] {
            let word = Word {
                row: 0,
                at: base / 2,
                value: GREEN,
            };
            v.queue_words(&[word], [Some(linear(base, 640)), None]);
        }
        v.submit_words();
    };
    let found = |job: &Job| match job {
        Job::Pixels { buffers, words, .. } => Some((*buffers, words.len())),
        _ => None,
    };
    let each = [A, B].map(|base| ([Some(linear(base, 640)), None], 1));

    let v = Voodoo::with_workers(Board::Voodoo3, 2);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    v.submit_outside(Job::Hold(gate.clone()), None);
    queue(&v);
    let batches = v.pool.queue.shared.queue.lock().unwrap().batches.clone();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    let jobs = batches.iter().flat_map(|(_, batch)| batch.iter());
    assert_eq!(jobs.filter_map(found).collect::<Vec<_>>(), each);

    let mut v = Voodoo::with_workers(Board::Voodoo3, 2);
    voodoo3(&mut v, APART);
    set(&mut v, COL_BUFFER_ADDR, A);
    set(&mut v, AUX_BUFFER_ADDR, APART);
    v.set_mirror(true);
    // The recording has the buffers' height. Without it they overlap,
    // and nothing is held back.
    v.mirror_sync();
    assert!(v.access(|_| Access::default()).is_some(), "held back");
    queue(&v);
    let (jobs, _) = v.backlog.borrow_mut().take();
    assert_eq!(jobs.iter().filter_map(found).collect::<Vec<_>>(), each);
}
