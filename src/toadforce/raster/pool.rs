//! The renderer's threads: the 3D cards' shared raster threads
//! (`crate::render::pool`), run a batch of draws at a time. `Pool::run`
//! hands a function to the workers, runs it on the calling thread too,
//! and comes back when all have finished, so the function may borrow
//! what the caller holds, as with scoped threads.

use crate::render::pool::{self, Scoped};

pub struct Pool(pool::Pool<Scoped>);

impl Pool {
    /// A pool of `workers` threads beside the caller's, or as many as
    /// the host could start. The browser has none.
    pub fn new(workers: usize) -> Self {
        Pool(pool::Pool::new(workers, "toadforce-"))
    }

    /// The number of workers a machine should have: the cores but the
    /// emulator's, at most 3, which with the emulator's own thread is
    /// four drawing (`RUST_DOS_TOADFORCE_THREADS` overrides it, for
    /// benchmarks).
    pub fn default_workers() -> usize {
        pool::default_workers("RUST_DOS_TOADFORCE_THREADS", 3)
    }

    /// The threads that draw: the workers and the caller.
    pub fn shares(&self) -> usize {
        self.0.shares()
    }

    /// Run `work(k)` for every `k` below `shares()`, share 0 on this
    /// thread, and return when all are done. A panic in any comes back
    /// as a panic here, after the others have finished.
    pub fn run(&self, work: &(dyn Fn(usize) + Sync)) {
        self.0.run(work)
    }
}
