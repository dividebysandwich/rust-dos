//! The raster threads of the 3D cards handing out rows of a frame: what
//! `benches/render.rs` times and `benches/icount.rs` counts. Each
//! scenario fills rows of a 640x480 frame of 16-bit words on `WORKERS`
//! threads, through the 3dfx cards' pool (`voodoo::workers`) and the
//! ToadForce's (`toadforce::raster::pool`), and returns once they are
//! filled: all 480 rows at once, or the 448 rows of `RUNS` bands of
//! `HEIGHT / RUNS` (7) rows each. The fill is a few stores a pixel:
//! what is measured is handing the rows out and waiting for them.

use rust_dos::toadforce::raster::pool::Pool as ToadPool;
use rust_dos::voodoo::mem::Vram;
use rust_dos::voodoo::workers::{Job, Pool as VoodooPool};

/// The frame's size.
pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 480;

/// The threads beside the caller's, as many as a 4-core host has.
pub const WORKERS: usize = 3;

/// Runs of the ToadForce's pool, and jobs of the 3dfx pool, in the
/// scenarios of many small pieces of work: a band of `HEIGHT / RUNS`
/// rows each, 448 of the 480 rows in all.
pub const RUNS: usize = 64;

fn frame() -> Vram {
    Vram::new(WIDTH * HEIGHT * 2)
}

/// A 3dfx pool with its threads started, and the frame.
pub fn voodoo() -> (VoodooPool, Vram) {
    (VoodooPool::new(WORKERS), frame())
}

/// A ToadForce pool with its threads started, and the frame.
pub fn toadforce() -> (ToadPool, Vram) {
    (ToadPool::new(WORKERS), frame())
}

/// Rows `rows` of the frame filled with `value`, as a job.
fn rows(fb: &Vram, rows: (u32, u32), value: u16) -> Job {
    Job::Rows {
        fb: fb.clone(),
        base: 0,
        rowpixels: WIDTH,
        rows,
        columns: (0, WIDTH),
        value,
    }
}

/// The whole frame as one job, each worker filling its rows, and the
/// wait for it.
pub fn voodoo_frame((pool, fb): &(VoodooPool, Vram), value: u16) {
    pool.submit(rows(fb, (0, HEIGHT as u32), value));
    pool.flush();
}

/// `RUNS` jobs of a band of rows each, and the wait for them.
pub fn voodoo_bands((pool, fb): &(VoodooPool, Vram), value: u16) {
    let band = (HEIGHT / RUNS) as u32;
    for k in 0..RUNS as u32 {
        pool.submit(rows(fb, (k * band, (k + 1) * band), value));
    }
    pool.flush();
}

/// The rows of share `share` of `shares` filled.
fn fill_share(fb: &Vram, share: usize, shares: usize, value: u16) {
    for row in (share..HEIGHT).step_by(shares) {
        fb.fill(row * WIDTH..(row + 1) * WIDTH, value);
    }
}

/// The whole frame in one run, each share filling its rows.
pub fn toadforce_frame((pool, fb): &(ToadPool, Vram), value: u16) {
    let shares = pool.shares();
    pool.run(&|share| fill_share(fb, share, shares, value));
}

/// `RUNS` runs of a band of rows each.
pub fn toadforce_bands((pool, fb): &(ToadPool, Vram), value: u16) {
    let shares = pool.shares();
    let band = HEIGHT / RUNS;
    for k in 0..RUNS {
        pool.run(&|share| {
            for row in (k * band + share..(k + 1) * band).step_by(shares) {
                fb.fill(row * WIDTH..(row + 1) * WIDTH, value);
            }
        });
    }
}
