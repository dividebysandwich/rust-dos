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

use super::super::banshee::render3d::{
    AUX_BUFFER_ADDR, AUX_BUFFER_STRIDE, COL_BUFFER_ADDR, COL_BUFFER_STRIDE,
};
use super::super::regs::*;
use super::super::{Board, Now};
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

/// Frame buffer writes as a job, in the buffer at `_base` with linear
/// rows of `_words`.
fn pixels(v: &Voodoo, _base: u32, _words: usize, words: Vec<Word>) -> Job {
    Job::Pixels {
        fb: v.fbi.ram.clone(),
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

        let mut queue = v.pool.shared.queue.lock().unwrap();
        let event = loop {
            if queue.done[other] >= queue.last {
                break Event::Finished;
            }
            if queue.meeting[other] > at_gate && queue.done[held] < at_gate {
                break Event::Waits;
            }
            queue = v.pool.shared.idle.wait(queue).unwrap();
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
    let queue = v.pool.shared.queue.lock().unwrap();
    (seen, after, queue.meetings, queue.wholes)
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
