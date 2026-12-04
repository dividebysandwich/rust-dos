//! The raster threads of the 3D cards. Work goes out in numbered
//! batches, which every worker runs in order on the rows it owns (row
//! `r` belongs to worker `r % n`), so a pixel sees the work in the order
//! it came and the picture is the same for any number of workers. The
//! threads stay between batches, since a frame has many.
//!
//! A card's work is a type of its own (`Work`), which says how a worker
//! runs a batch of it on its rows, what the workers count, and which of
//! it the workers meet around: every worker finishes the batches before
//! such a batch, worker 0 alone runs it, and only then does any start
//! the batches after it. The queue has limits (`Work::MAX_JOBS`,
//! `MAX_BATCHES`, `MAX_BYTES`): past one, `publish` waits for a batch to
//! finish, so what a wait for the workers waits for has a bound.
//!
//! The 3dfx cards queue their jobs and go on while the workers draw
//! (`voodoo::workers`). The ToadForce waits for each run of its draws
//! (`Pool::run`), with the calling thread drawing a share of the rows
//! beside the workers, and its run may borrow what the caller holds.
//!
//! With no workers (the browser, a single core) a card draws its work
//! itself.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// A card's work, as the workers run it.
pub trait Work: Send + Sync + Sized + 'static {
    /// What a worker counts as it runs a batch, added up over the
    /// workers (`Pool::stats`).
    type Stats: Default + Send;

    /// How many pieces of work a card puts in a batch. A batch the
    /// workers have finished is kept for the card to fill again
    /// (`Pool::take_pending`) if it has room for this many.
    const BATCH: usize;
    /// Pieces of work the queue may hold before `publish` waits.
    const MAX_JOBS: usize;
    /// Batches the queue may hold, from the slowest worker's, before
    /// `publish` waits.
    const MAX_BATCHES: u64;
    /// Bytes (`bytes`) the queue may hold before `publish` waits.
    const MAX_BYTES: usize;

    /// Whether the workers meet around a batch that starts with this:
    /// worker 0 runs it alone, between the batches before it and those
    /// after.
    fn meets(&self) -> bool;

    /// The bytes it holds, counted against `MAX_BYTES`.
    fn bytes(&self) -> usize;

    /// Run `batch` on the rows of worker `share` of `shares`.
    fn run_batch(batch: &[Self], share: usize, shares: usize, stats: &mut Self::Stats);

    /// Add `part` to `total`.
    fn add_stats(total: &mut Self::Stats, part: &Self::Stats);
}

/// The number of workers a host should have: all its cores but the
/// emulator's, at most `most`, or what the environment variable `var`
/// says (for benchmarks).
pub fn default_workers(var: &str, most: usize) -> usize {
    if let Some(n) = std::env::var(var).ok().and_then(|v| v.parse().ok()) {
        return n;
    }
    std::thread::available_parallelism().map_or(0, |n| n.get().saturating_sub(1).min(most))
}

/// Emptied batches kept for a card to fill again: it fills one at a
/// time, and the workers hand them back as fast as they finish them.
pub(crate) const SPARE_BATCHES: usize = 8;

pub(crate) struct Queue<J: Work> {
    /// Batches not yet run by every worker, with their numbers.
    pub(crate) batches: VecDeque<(u64, Arc<Vec<J>>)>,
    /// The number of the last batch given out.
    pub(crate) last: u64,
    /// The last batch each worker finished.
    pub(crate) done: Vec<u64>,
    /// The pieces of work in `batches`.
    pub(crate) jobs: usize,
    /// Their bytes (`Work::bytes`).
    pub(crate) bytes: usize,
    /// How many times `publish` found the queue full.
    full: u64,
    /// What the workers counted.
    stats: J::Stats,
    shutdown: bool,
    /// A worker's panic, handed on to the next wait.
    panic: Option<Box<dyn std::any::Any + Send>>,
    /// Batches every worker has run, emptied, for the card to fill
    /// again (`Pool::take_pending`).
    pub(crate) spare: Vec<Vec<J>>,
    /// The shared allocations of batches every worker has run, empty,
    /// for the next batches given out (`publish_in`): a run of the
    /// ToadForce gives out a batch of its own each time, which would
    /// otherwise allocate one.
    shells: Vec<Arc<Vec<J>>>,
    /// The batch each worker waits for at a meeting, or 0.
    #[cfg(test)]
    pub(crate) meeting: Vec<u64>,
}

impl<J: Work> Queue<J> {
    /// Whether `publish` has to wait. Batches count from the slowest
    /// worker's; a panic counts as finished, and reaches the card at
    /// its next wait.
    fn full(&self) -> bool {
        self.over(1) && !self.shutdown
    }

    /// Whether the queue holds more than `1 / share` of a limit: of the
    /// batches (from the slowest worker's), the jobs or the bytes.
    pub(crate) fn over(&self, share: usize) -> bool {
        let oldest = self.done.iter().copied().min().unwrap_or(self.last);
        (self.last - oldest) * share as u64 > J::MAX_BATCHES
            || self.jobs * share > J::MAX_JOBS
            || self.bytes * share > J::MAX_BYTES
    }
}

/// The bytes a batch holds.
fn bytes_of<J: Work>(batch: &[J]) -> usize {
    batch.iter().map(J::bytes).sum()
}

pub(crate) struct Shared<J: Work> {
    pub(crate) queue: Mutex<Queue<J>>,
    /// New work, or shut down.
    work: Condvar,
    /// A worker finished a batch.
    pub(crate) idle: Condvar,
}

/// The workers, or none.
pub struct Pool<J: Work> {
    pub(crate) shared: Arc<Shared<J>>,
    workers: usize,
    /// The queue's `last`, read without its lock (`given_out`).
    given_out: AtomicU64,
    #[cfg(not(target_arch = "wasm32"))]
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl<J: Work> Pool<J> {
    /// `workers` threads named `name` and their number, or as many as
    /// the host could start. The browser has none.
    pub fn new(workers: usize, name: &str) -> Self {
        #[cfg(target_arch = "wasm32")]
        let workers = {
            let _ = name;
            0
        };
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                batches: VecDeque::new(),
                last: 0,
                done: vec![0; workers],
                jobs: 0,
                bytes: 0,
                full: 0,
                stats: J::Stats::default(),
                shutdown: false,
                panic: None,
                spare: Vec::new(),
                shells: Vec::new(),
                #[cfg(test)]
                meeting: vec![0; workers],
            }),
            work: Condvar::new(),
            idle: Condvar::new(),
        });
        #[cfg(not(target_arch = "wasm32"))]
        let threads: Vec<_> = (0..workers)
            .map_while(|k| {
                let shared = shared.clone();
                // A host out of threads draws with the ones it gave.
                std::thread::Builder::new()
                    .name(format!("{name}{k}"))
                    .spawn(move || worker(shared, k))
                    .ok()
            })
            .collect();
        #[cfg(not(target_arch = "wasm32"))]
        let workers = {
            // Nothing is given out yet, so no worker counts them.
            let mut queue = shared.queue.lock().unwrap();
            queue.done.truncate(threads.len());
            #[cfg(test)]
            queue.meeting.truncate(threads.len());
            threads.len()
        };
        Self {
            shared,
            workers,
            given_out: AtomicU64::new(0),
            #[cfg(not(target_arch = "wasm32"))]
            threads,
        }
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// The work in `pending`, to give out, leaving in its place a batch
    /// the workers have finished with or a new one with room for
    /// `Work::BATCH`. One that grew from nothing would move its work
    /// each time it doubled. A little work, as goes out before a batch
    /// the workers meet around, moves to a batch of its own size, and
    /// `pending` keeps its room: the queue may hold many such batches
    /// (`Work::MAX_BATCHES`), each of which would keep that room.
    pub fn take_pending(&self, pending: &mut Vec<J>) -> Vec<J> {
        if pending.is_empty() {
            return Vec::new();
        }
        if pending.len() < J::BATCH / 4 {
            // `mem::take` would hand out the room this keeps.
            #[allow(clippy::drain_collect)]
            let few = pending.drain(..).collect();
            pending.reserve(J::BATCH);
            return few;
        }
        let spare = self.shared.queue.lock().unwrap().spare.pop();
        std::mem::replace(
            pending,
            spare.unwrap_or_else(|| Vec::with_capacity(J::BATCH)),
        )
    }

    /// Give out `batch`, unless it is empty, and wait while the queue
    /// is full.
    pub fn publish(&self, batch: Vec<J>) {
        if batch.is_empty() {
            return;
        }
        self.publish_in(self.shared.queue.lock().unwrap(), batch);
    }

    /// Give out `job` alone, in a batch the workers finished with if
    /// there is one, and the batch's number.
    fn publish_one(&self, job: J) -> u64 {
        let mut queue = self.shared.queue.lock().unwrap();
        let mut batch = queue.spare.pop().unwrap_or_default();
        batch.push(job);
        self.publish_in(queue, batch)
    }

    /// `publish` with the queue's lock held, and the batch's number.
    fn publish_in(&self, mut queue: std::sync::MutexGuard<'_, Queue<J>>, batch: Vec<J>) -> u64 {
        queue.last += 1;
        let number = queue.last;
        self.given_out.store(number, Ordering::Relaxed);
        queue.jobs += batch.len();
        queue.bytes += bytes_of(&batch);
        let batch = match queue.shells.pop() {
            Some(mut shell) => {
                // A shell is the queue's alone (`worker`).
                *Arc::get_mut(&mut shell).expect("a shell nobody holds") = batch;
                shell
            }
            None => Arc::new(batch),
        };
        queue.batches.push_back((number, batch));
        if !queue.full() {
            // The workers woken take the lock at once: let go of it
            // first, so they don't wait for it.
            drop(queue);
            self.shared.work.notify_all();
            return number;
        }
        self.shared.work.notify_all();
        // The memory ends up the same however long this takes, and the
        // emulated clock doesn't see it.
        queue.full += 1;
        while queue.full() {
            queue = self.shared.idle.wait(queue).unwrap();
        }
        number
    }

    /// The number of the last batch given out, read without the lock.
    pub fn given_out(&self) -> u64 {
        self.given_out.load(Ordering::Relaxed)
    }

    /// The number of the last batch given out: `wait_for` it waits for
    /// all the work given out so far. 0 without workers.
    pub fn last(&self) -> u64 {
        if self.workers == 0 {
            return 0;
        }
        self.shared.queue.lock().unwrap().last
    }

    /// Wait until every worker ran batch `number` and those before it,
    /// leaving the later ones running, and with `share`, also until the
    /// queue holds at most `1 / share` of each limit. A worker's panic
    /// comes back here.
    pub fn wait_until(&self, number: u64, share: Option<usize>) {
        if self.workers == 0 {
            return;
        }
        let mut queue = self.shared.queue.lock().unwrap();
        while queue.done.iter().any(|&d| d < number)
            || share
                .is_some_and(|share| queue.over(share) && !queue.shutdown && queue.panic.is_none())
        {
            queue = self.shared.idle.wait(queue).unwrap();
        }
        if let Some(panic) = queue.panic.take() {
            drop(queue);
            std::panic::resume_unwind(panic);
        }
    }

    /// Whether given-out work isn't finished.
    pub fn running(&self) -> bool {
        if self.workers == 0 {
            return false;
        }
        let queue = self.shared.queue.lock().unwrap();
        queue.done.iter().any(|&d| d < queue.last)
    }

    /// How many times `publish` waited for room in the queue.
    pub fn full_waits(&self) -> u64 {
        self.shared.queue.lock().unwrap().full
    }

    /// Add what work run outside the workers counted.
    pub fn add_stats(&self, stats: &J::Stats) {
        J::add_stats(&mut self.shared.queue.lock().unwrap().stats, stats);
    }

    pub fn reset_stats(&self) {
        self.shared.queue.lock().unwrap().stats = J::Stats::default();
    }
}

impl<J: Work> Pool<J>
where
    J::Stats: Copy,
{
    /// What the workers counted (after a wait for all the work, all of
    /// it).
    pub fn stats(&self) -> J::Stats {
        self.shared.queue.lock().unwrap().stats
    }
}

impl<J: Work> Drop for Pool<J> {
    fn drop(&mut self) {
        {
            let mut queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
            queue.shutdown = true;
            self.shared.work.notify_all();
            self.shared.idle.notify_all();
        }
        #[cfg(not(target_arch = "wasm32"))]
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Worker `k`: run its rows of every batch, in order. Around a batch
/// that starts with work that `meets`, worker 0 waits for the others to
/// finish the batch before, runs it, and the others wait for that.
#[cfg(not(target_arch = "wasm32"))]
fn worker<J: Work>(shared: Arc<Shared<J>>, k: usize) {
    let mut queue = shared.queue.lock().unwrap();
    loop {
        if queue.shutdown {
            return;
        }
        let done = queue.done[k];
        let Some((number, batch)) = queue
            .batches
            .iter()
            .find(|(number, _)| *number > done)
            .cloned()
        else {
            queue = shared.work.wait(queue).unwrap();
            continue;
        };
        let meets = batch.first().is_some_and(J::meets);
        while meets
            && !queue.shutdown
            && if k == 0 {
                queue.done.iter().any(|&d| d + 1 < number)
            } else {
                queue.done[0] < number
            }
        {
            #[cfg(test)]
            if queue.meeting[k] != number {
                queue.meeting[k] = number;
                shared.idle.notify_all();
            }
            queue = shared.idle.wait(queue).unwrap();
        }
        #[cfg(test)]
        {
            queue.meeting[k] = 0;
        }
        if queue.shutdown {
            return;
        }
        let n = queue.done.len();
        drop(queue);
        let mut stats = J::Stats::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            J::run_batch(&batch, k, n, &mut stats);
        }));
        queue = shared.queue.lock().unwrap();
        if let Err(panic) = result {
            queue.panic.get_or_insert(panic);
        }
        J::add_stats(&mut queue.stats, &stats);
        queue.done[k] = number;
        // A batch every worker has run can go, emptied for the card to
        // fill again. Each worker lets go of its own here, under the
        // lock, so the queue holds the last one once all have run it.
        drop(batch);
        let oldest = queue.done.iter().copied().min().unwrap_or(0);
        while queue
            .batches
            .front()
            .is_some_and(|(number, _)| *number <= oldest)
        {
            if let Some((_, mut batch)) = queue.batches.pop_front() {
                queue.jobs -= batch.len();
                queue.bytes -= bytes_of(&batch);
                // Every worker has let go of its clone, under the lock,
                // but a clone held outside the workers (a test's) keeps
                // the batch from coming back: it goes as it is.
                let Some(jobs) = Arc::get_mut(&mut batch) else {
                    continue;
                };
                let mut jobs = std::mem::take(jobs);
                if jobs.capacity() >= J::BATCH && queue.spare.len() < SPARE_BATCHES {
                    jobs.clear();
                    queue.spare.push(jobs);
                }
                if queue.shells.len() < SPARE_BATCHES {
                    queue.shells.push(batch);
                }
            }
        }
        // As in `publish`: the threads woken take the lock at once.
        drop(queue);
        shared.idle.notify_all();
        queue = shared.queue.lock().unwrap();
    }
}

/// A function that every share of the rows runs once, borrowed from the
/// caller of `Pool::run` for as long as that call lasts.
pub struct Scoped(*const (dyn Fn(usize) + Sync));

// The function is `Sync`, and `run` keeps it alive until every worker
// has returned from it.
unsafe impl Send for Scoped {}
unsafe impl Sync for Scoped {}

impl Work for Scoped {
    type Stats = ();
    const BATCH: usize = 1;
    const MAX_JOBS: usize = usize::MAX;
    const MAX_BATCHES: u64 = u64::MAX;
    const MAX_BYTES: usize = usize::MAX;

    fn meets(&self) -> bool {
        false
    }

    fn bytes(&self) -> usize {
        0
    }

    /// Worker `share` runs share `share + 1`: the caller runs share 0.
    fn run_batch(batch: &[Self], share: usize, _: usize, _: &mut ()) {
        for &Scoped(work) in batch {
            // SAFETY: `run` waits for this thread before the function
            // goes.
            unsafe { (*work)(share + 1) }
        }
    }

    fn add_stats(_: &mut (), _: &()) {}
}

impl Pool<Scoped> {
    /// The threads that run a share: the workers and the caller.
    pub fn shares(&self) -> usize {
        self.workers + 1
    }

    /// Run `work(k)` for every `k` below `shares()`, share 0 on this
    /// thread, and return when all are done, so `work` may borrow what
    /// the caller holds. A panic in any comes back here, after the
    /// others have finished.
    pub fn run(&self, work: &(dyn Fn(usize) + Sync)) {
        if self.workers == 0 {
            return work(0);
        }
        // The lifetime is erased for the workers; `Wait` below doesn't
        // let this call end, by return or by panic, while one has it.
        let erased: *const (dyn Fn(usize) + Sync + 'static) =
            unsafe { std::mem::transmute(work as *const (dyn Fn(usize) + Sync)) };
        let number = self.publish_one(Scoped(erased));

        /// On a panic, of share 0 or out of `wait_until`, waits for the
        /// workers, and lets a panic of theirs go, as one is already on
        /// its way. It stays until `wait_until` has returned, so no
        /// panic ends the call while a worker may still run `work`.
        struct Wait<'a>(&'a Pool<Scoped>, u64);
        impl Drop for Wait<'_> {
            fn drop(&mut self) {
                let shared = &self.0.shared;
                let mut queue = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                while queue.done.iter().any(|&d| d < self.1) {
                    queue = shared.idle.wait(queue).unwrap_or_else(|e| e.into_inner());
                }
                queue.panic = None;
            }
        }
        let wait = Wait(self, number);
        work(0);
        self.wait_until(number, None);
        std::mem::forget(wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn every_share_runs_once_a_run_and_borrows_the_callers_data() {
        for workers in [0, 1, 3] {
            let pool = Pool::<Scoped>::new(workers, "test-");
            assert_eq!(pool.shares(), workers + 1);
            let hits: Vec<AtomicUsize> = (0..pool.shares()).map(|_| AtomicUsize::new(0)).collect();
            for _ in 0..50 {
                pool.run(&|k| {
                    hits[k].fetch_add(1, Ordering::Relaxed);
                });
            }
            for hit in &hits {
                assert_eq!(hit.load(Ordering::Relaxed), 50);
            }
        }
    }

    #[test]
    fn a_run_reuses_the_last_runs_batch() {
        // The ToadForce gives out a batch for every run of its draws:
        // after the first, each takes the allocations the last one let
        // go of, the batch and its shared part.
        let pool = Pool::<Scoped>::new(2, "test-");
        let kept = || {
            let queue = pool.shared.queue.lock().unwrap();
            let shell = queue.shells.last().map(Arc::as_ptr);
            let spare = queue.spare.last().map(Vec::as_ptr);
            (shell.expect("a shell kept"), spare.expect("a batch kept"))
        };
        pool.run(&|_| {});
        let first = kept();
        for _ in 0..10 {
            pool.run(&|_| {});
            assert_eq!(kept(), first);
        }
    }

    #[test]
    fn a_workers_panic_comes_back_after_the_others_finish() {
        let pool = Pool::<Scoped>::new(2, "test-");
        let finished = AtomicUsize::new(0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.run(&|k| {
                if k == 1 {
                    panic!("share 1 fails");
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
                finished.fetch_add(1, Ordering::Relaxed);
            })
        }));
        assert!(result.is_err());
        assert_eq!(finished.load(Ordering::Relaxed), 2);
        // The pool still works.
        pool.run(&|_| {
            finished.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(finished.load(Ordering::Relaxed), 5);
    }

    /// A panic of the caller's own share waits for the workers, and a
    /// worker's panic in the same run doesn't reach the next.
    #[test]
    fn the_callers_panic_waits_for_the_workers() {
        let pool = Pool::<Scoped>::new(2, "test-");
        let finished = AtomicUsize::new(0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.run(&|k| {
                if k != 2 {
                    panic!("share {k} fails");
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
                finished.fetch_add(1, Ordering::Relaxed);
            })
        }));
        assert!(result.is_err());
        assert_eq!(finished.load(Ordering::Relaxed), 1);
        pool.run(&|_| {
            finished.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(finished.load(Ordering::Relaxed), 4);
    }
}
