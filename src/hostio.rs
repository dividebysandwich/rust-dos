//! The host's time spent blocked in its own file reads and opens, on the
//! thread that runs the machine. A read of a file the host doesn't have in
//! its cache can take seconds on a spinning disk, all of it inside the
//! frame whose instruction made the call: the frame then looks as if the
//! host ran its instructions that much slower. On a real PC a slow disk
//! makes the program wait for its data, and the processor stays as fast
//! as it was, so `cycles=auto` and `max` leave such a wait out of what they
//! learn of the host's speed (`Pacer::end_cpu_frame`).
//!
//! Only a call that takes `CALL_LEAST` or more counts: one that waited for
//! the disk. The emulator's own work in the calls that don't wait (finding
//! the file, copying its bytes, reading a disk image's FAT) is work it does
//! for each call, which a program that reads a byte at a time makes more
//! of the faster it runs, as it does of its instructions.

use std::cell::Cell;
use std::time::Duration;
use web_time::Instant;

thread_local! {
    static BLOCKED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static TOTAL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// The least time a single call takes to count as blocked. Chosen: reads
/// from the host's cache take about a tenth of a millisecond a megabyte,
/// and DOS reads at most 64 KB at a time; a read from a spinning disk that
/// has to seek takes about 10 ms.
const CALL_LEAST: Duration = Duration::from_millis(1);

/// Run `f`, a call that reads or opens host files, counting its time as
/// time blocked if it took `CALL_LEAST` or more.
pub fn timed<T>(f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let spent = start.elapsed();
    if spent >= CALL_LEAST {
        add_blocked(spent);
    }
    out
}

fn add_blocked(spent: Duration) {
    BLOCKED.with(|blocked| blocked.set(blocked.get() + spent));
    TOTAL.with(|total| total.set(total.get() + spent));
}

/// The time blocked since the last call, and start counting again.
pub fn take() -> Duration {
    BLOCKED.with(|blocked| blocked.replace(Duration::ZERO))
}

/// The time blocked on this thread since it started, which `take` doesn't
/// reset: what a span of other timed work subtracts of it, as the idle
/// skip's watching does (`Observe::watch_to`).
pub fn total() -> Duration {
    TOTAL.with(Cell::get)
}

/// Count `spent` as time blocked, as a call `timed` would: for tests.
#[cfg(test)]
pub fn add(spent: Duration) {
    add_blocked(spent);
}

/// The frames whose blocked time `cycles=auto` or `max` left out of the
/// host's speed, and that time. The host's, and left out of save states.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kept {
    pub frames: u64,
    pub time: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_gives_the_time_blocked_once() {
        take();
        let before = total();
        let n = timed(|| {
            std::thread::sleep(Duration::from_millis(2));
            7
        });
        assert_eq!(n, 7);
        assert!(take() >= Duration::from_millis(2));
        assert_eq!(take(), Duration::ZERO);
        assert!(total() - before >= Duration::from_millis(2));
    }

    /// The calls that don't wait for the disk add nothing, however many.
    #[test]
    fn calls_under_the_least_count_nothing() {
        take();
        for _ in 0..1000 {
            timed(|| ());
        }
        assert_eq!(take(), Duration::ZERO);
    }
}
