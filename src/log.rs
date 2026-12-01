//! The emulator log file, `rust-dos.log` in the per-user configuration
//! directory or the file `--log` names: every `Bus::log_string` line, kept
//! so users can attach it to bug reports. It is recreated on every start.
//!
//! It holds at most `MAX_BYTES`, so a program that keeps triggering a log
//! line can't fill the disk, and keeps the lines that matter most: those
//! from the start, and the latest. Its first quarter, the head, stays as
//! written. When the file is full, the lines after the head are cut down
//! to the latest that fill half the room left, behind a line that says
//! how much was left out, and the log goes on after them. The file stays
//! one file with its lines in the order they came.
//!
//! A thread of its own writes the file. The emulation thread only queues
//! the lines and asks for them to be written, once a frame and whenever
//! 8 KB of them wait, so a write that waits for a slow or busy disk
//! doesn't stop the machine (#2633).

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod crash;

pub use crash::{REPORT_URL, report_text, set_dialog as set_crash_dialog};

pub const FILE_NAME: &str = "rust-dos.log";
/// Size limit of the log file.
pub const MAX_BYTES: u64 = 64 << 20;

/// The most bytes of lines the queue holds. A line that takes it past
/// this has the lines written out at once, waiting for the disk, so a
/// disk that holds the writer up for long doesn't make the queue grow
/// without end.
const QUEUE_LIMIT: usize = 1 << 20;

/// The bytes of queued lines that wake the writer before the frame's
/// flush: as many as a buffered file held before it wrote them, so a run
/// that hangs within a frame keeps no more of its lines from the file.
/// Without the writer, the lines are written at once at this size.
const WAKE_BYTES: usize = 8 << 10;

/// The name of the thread that writes the file.
const WRITER: &str = "log writer";

const STOPPED: &str = "[LOG] The log file can't be cut down, not logging more";

/// `<config dir>/rust-dos/rust-dos.log`, e.g.
/// `~/.config/rust-dos/rust-dos.log` on Linux.
pub fn default_path() -> Option<PathBuf> {
    crate::config::user_dir().map(|d| d.join(FILE_NAME))
}

/// The log file. A crash can write to it too (`report_crashes`): the
/// lines queued before it, then its reason.
pub struct LogFile {
    shared: Arc<Shared>,
    /// The thread that writes the queued lines, if it could be started.
    writer: Option<JoinHandle<()>>,
    path: PathBuf,
}

/// What the emulation thread, the writer and a crash share.
struct Shared {
    queue: Mutex<Queue>,
    /// Wakes the writer: lines to write, or the log closes.
    wake: Condvar,
    /// The file. Whoever writes to it takes the queued lines while it
    /// holds the file, so the lines go out in the order they came.
    file: Mutex<Lines>,
}

/// The lines logged and not yet written.
#[derive(Default)]
struct Queue {
    lines: Vec<String>,
    /// Their bytes, with a newline each.
    bytes: usize,
    /// Whether the writer is asked to write them.
    write: bool,
    /// Whether the log closes: the writer writes what is left and ends.
    closing: bool,
}

/// The file and what has been written to it.
struct Lines {
    writer: BufWriter<File>,
    written: u64,
    limit: u64,
    /// Where the head ends once it is written: after the line that
    /// reaches a quarter of `limit`.
    head: Option<u64>,
    /// Where the lines after the head start: after the head and the line
    /// about the lines left out, once there is one.
    tail: u64,
    /// The bytes of lines left out so far.
    dropped: u64,
    /// Whether the log stopped, after it failed to cut the file down.
    stopped: bool,
}

impl LogFile {
    /// Create the log file at `path`, replacing the previous run's, and
    /// start it with the emulator version and the time.
    pub fn create(path: &Path) -> io::Result<Self> {
        Self::create_with_limit(path, MAX_BYTES)
    }

    /// The same, holding at most `limit` bytes.
    pub fn create_with_limit(path: &Path, limit: u64) -> io::Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut lines = Lines::new(open(path)?, limit);
        lines.write_line(&format!(
            "rust-dos {} started {}",
            env!("CARGO_PKG_VERSION"),
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        ));
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            wake: Condvar::new(),
            file: Mutex::new(lines),
        });
        // Without the thread, `flush_soon` writes the lines itself.
        let writer = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name(WRITER.into())
                .spawn(move || shared.run_writer())
                .ok()
        };
        Ok(LogFile {
            shared,
            writer,
            path: path.to_path_buf(),
        })
    }

    /// Queue `line`. It is written when the log is next flushed, or by
    /// the writer once `WAKE_BYTES` are queued, or at once, waiting for
    /// the disk, when the queue is full.
    pub fn write_line(&mut self, line: &str) {
        let threaded = self.writer_runs();
        let mut queue = lock(&self.shared.queue);
        queue.bytes += line.len() + 1;
        queue.lines.push(line.to_string());
        let full = if threaded { QUEUE_LIMIT } else { WAKE_BYTES };
        if queue.bytes >= full {
            drop(queue);
            self.flush();
        } else if threaded && queue.bytes >= WAKE_BYTES && !queue.write {
            queue.write = true;
            self.shared.wake.notify_one();
        }
    }

    /// Whether the writer thread runs: it may have failed to start, or
    /// ended in a panic, and then the lines are written here.
    fn writer_runs(&self) -> bool {
        self.writer
            .as_ref()
            .is_some_and(|writer| !writer.is_finished())
    }

    /// Write the queued lines to the file and wait until it has them:
    /// before what may end the program, so they survive it.
    pub fn flush(&mut self) {
        self.shared.write_out();
    }

    /// Have the writer write the queued lines, without waiting for it:
    /// the emulation thread's flush, once a frame.
    pub fn flush_soon(&mut self) {
        if !self.writer_runs() {
            self.flush();
            return;
        }
        let mut queue = lock(&self.shared.queue);
        if !queue.lines.is_empty() && !queue.write {
            queue.write = true;
            self.shared.wake.notify_one();
        }
    }

    /// Have a crash write its reason to this log: a panic's message and
    /// where it happened, and on Windows an exception's code and the
    /// module it happened in, such as a graphics driver's. Without this
    /// the log of a run that crashed ends at the last line it flushed,
    /// and the reason, if any was printed, went to a console window that
    /// closed with the program.
    pub fn report_crashes(&self) {
        crash::report_to(Arc::downgrade(&self.shared), self.path.clone());
    }
}

impl Drop for LogFile {
    /// Write what is queued, and end the writer.
    fn drop(&mut self) {
        lock(&self.shared.queue).closing = true;
        self.shared.wake.notify_one();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        // What a writer that panicked left.
        self.shared.write_out();
    }
}

impl Shared {
    /// The writer thread: write the lines whenever asked, until the log
    /// closes.
    fn run_writer(&self) {
        loop {
            let closing = {
                let mut queue = lock(&self.queue);
                while !queue.write && !queue.closing {
                    queue = self
                        .wake
                        .wait(queue)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                queue.write = false;
                queue.closing
            };
            self.write_out();
            if closing {
                return;
            }
        }
    }

    /// Write the queued lines to the file and flush it.
    fn write_out(&self) {
        let mut file = lock(&self.file);
        let lines = take(&mut lock(&self.queue));
        for line in &lines {
            file.write_line(line);
        }
        file.flush();
    }

    /// A crash's `line`: write it after the queued lines, and flush. The
    /// crash may have come while the file was being written, on this
    /// thread or by the writer, whose write may wait for the disk. So
    /// this waits for the file a moment at most, and not at all on the
    /// writer's own thread, and leaves the log as it is when it can't
    /// have it. A queue it can't have, held by a thread that crashed
    /// while it queued a line, keeps its lines: the crash's line is
    /// written without them, and they follow it if the program goes on.
    fn write_crash(&self, line: &str) {
        const CRASH_WAIT: Duration = Duration::from_secs(2);
        let on_writer = std::thread::current().name() == Some(WRITER);
        let wait = if on_writer {
            Duration::ZERO
        } else {
            CRASH_WAIT
        };
        let Some(mut file) = try_lock_for(&self.file, wait) else {
            return;
        };
        if let Some(mut queue) = try_lock_for(&self.queue, wait) {
            let lines = take(&mut queue);
            drop(queue);
            for line in &lines {
                file.write_line(line);
            }
        }
        file.write_line(line);
        file.flush();
    }
}

/// The queued lines, which leave the queue.
fn take(queue: &mut Queue) -> Vec<String> {
    queue.bytes = 0;
    std::mem::take(&mut queue.lines)
}

/// What `mutex` guards, also after a panic while it was locked: a log
/// line is worth more than what the panic left half written.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The same, waiting at most `wait` for it, or None.
fn try_lock_for<T>(mutex: &Mutex<T>, wait: Duration) -> Option<MutexGuard<'_, T>> {
    let start = Instant::now();
    loop {
        match mutex.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) if start.elapsed() >= wait => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

impl Lines {
    fn new(file: File, limit: u64) -> Self {
        Self {
            writer: BufWriter::new(file),
            written: 0,
            limit,
            head: None,
            tail: 0,
            dropped: 0,
            stopped: false,
        }
    }

    pub fn write_line(&mut self, line: &str) {
        if self.stopped {
            return;
        }
        let len = line.len() as u64 + 1;
        if self.written + len > self.limit {
            match self.cut(len) {
                Ok(true) => {}
                // The line is longer than a cut can make room for.
                Ok(false) => return,
                Err(_) => {
                    // At the end, wherever the failed cut left the
                    // file's position.
                    let _ = self.writer.seek(SeekFrom::End(0));
                    let _ = writeln!(self.writer, "{}", STOPPED);
                    self.stopped = true;
                    return;
                }
            }
        }
        self.written += len;
        let _ = writeln!(self.writer, "{}", line);
        if self.head.is_none() && self.written >= self.limit / 4 {
            self.head = Some(self.written);
            self.tail = self.written;
        }
    }

    /// Leave out the lines after the head but the latest, to make room
    /// for a line of `len` bytes. False when no cut can.
    fn cut(&mut self, len: u64) -> io::Result<bool> {
        let Some(head) = self.head else {
            return Ok(false);
        };
        // The note's count only grows: the room is measured with the
        // longest one.
        let room = self
            .limit
            .saturating_sub(head + note(u64::MAX).len() as u64);
        if room < len {
            return Ok(false);
        }
        self.writer.flush()?;
        let keep = (room / 2).min(room - len);
        let mut from = self.written.saturating_sub(keep).max(self.tail);
        // From the first whole line on: read the byte before `from` too,
        // so that a line starting at `from` counts as whole.
        let whole = from > self.tail;
        if whole {
            from -= 1;
        }
        let file = self.writer.get_mut();
        file.seek(SeekFrom::Start(from))?;
        let mut latest = Vec::new();
        file.read_to_end(&mut latest)?;
        let skip = if whole {
            latest
                .iter()
                .position(|&b| b == b'\n')
                .map_or(latest.len(), |i| i + 1)
        } else {
            0
        };
        self.dropped += from + skip as u64 - self.tail;
        let note = note(self.dropped);
        file.seek(SeekFrom::Start(head))?;
        file.write_all(note.as_bytes())?;
        file.write_all(&latest[skip..])?;
        self.tail = head + note.len() as u64;
        self.written = self.tail + (latest.len() - skip) as u64;
        file.set_len(self.written)?;
        Ok(true)
    }

    pub fn flush(&mut self) {
        let _ = self.writer.flush();
    }
}

/// The line in place of the lines left out, `dropped` bytes of them.
fn note(dropped: u64) -> String {
    format!(
        "[LOG] {} bytes of lines left out here: the log file keeps its start and its latest lines\n",
        dropped
    )
}

/// The file at `path`, empty, to write and read back.
fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        crate::test_dir::path(&format!("log-{name}"))
    }

    /// What `log` wrote to `path`, which goes.
    fn text(mut log: Lines, path: &Path) -> String {
        log.flush();
        drop(log);
        let text = fs::read_to_string(path).unwrap();
        fs::remove_file(path).unwrap();
        text
    }

    #[test]
    fn create_replaces_the_previous_log() {
        let path = temp_path("replace");
        fs::write(&path, "old run\n").unwrap();
        let mut log = LogFile::create(&path).unwrap();
        log.write_line("[DOS] new run");
        log.flush();
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(text.starts_with("rust-dos "), "{text}");
        assert!(text.ends_with("[DOS] new run\n"), "{text}");
        assert!(!text.contains("old run"), "{text}");
    }

    /// Run `act` on `log` in a thread of its own while the file waits
    /// for the disk (it is held, as a write that waits for a slow or busy
    /// disk holds it): whether `act` came back within `wait`, and the
    /// log, once the file is free again.
    fn act_while_the_disk_waits(
        log: LogFile,
        wait: Duration,
        act: fn(&mut LogFile),
    ) -> (bool, LogFile) {
        let (done, came_back) = std::sync::mpsc::channel();
        let shared = Arc::clone(&log.shared);
        let held = lock(&shared.file);
        let emulation = std::thread::spawn(move || {
            let mut log = log;
            act(&mut log);
            let _ = done.send(());
            log
        });
        let returned = came_back.recv_timeout(wait).is_ok();
        drop(held);
        (returned, emulation.join().unwrap())
    }

    /// The text of the file at `path` once it ends with `end`, or after
    /// a few seconds as it is then.
    fn text_once_it_ends_with(path: &Path, end: &str) -> String {
        let start = Instant::now();
        loop {
            let text = fs::read_to_string(path).unwrap();
            if text.ends_with(end) || start.elapsed() > Duration::from_secs(5) {
                return text;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn logging_does_not_wait_for_the_disk() {
        let path = temp_path("busy-disk");
        let log = LogFile::create(&path).unwrap();
        // More than a buffer's worth, as a program whose calls are logged
        // every second gives.
        let (returned, log) = act_while_the_disk_waits(log, Duration::from_secs(3), |log| {
            for i in 0..2000 {
                log.write_line(&format!(
                    "[W32] 0041E8D1: USER32.PeekMessageA x{i} more in 1.0 s"
                ));
            }
        });
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(returned, "logging waited for the file");
        assert!(text.ends_with("x1999 more in 1.0 s\n"), "{text}");
        assert_eq!(text.lines().count(), 2001);
    }

    #[test]
    fn the_frames_flush_does_not_wait_for_the_disk_and_the_lines_follow() {
        let path = temp_path("flush-soon");
        let log = LogFile::create(&path).unwrap();
        let (returned, mut log) = act_while_the_disk_waits(log, Duration::from_secs(3), |log| {
            log.write_line("[DOS] a frame's line");
            log.flush_soon();
        });
        assert!(returned, "the frame's flush waited for the file");
        // The writer writes it, with the log still open.
        let text = text_once_it_ends_with(&path, "[DOS] a frame's line\n");
        assert!(text.ends_with("[DOS] a frame's line\n"), "{text}");
        log.write_line("[DOS] the next frame's");
        log.flush_soon();
        let text = text_once_it_ends_with(&path, "[DOS] the next frame's\n");
        assert!(text.ends_with("line\n[DOS] the next frame's\n"), "{text}");
        drop(log);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_buffers_worth_of_lines_is_written_before_the_frames_flush() {
        let path = temp_path("wake");
        let mut log = LogFile::create(&path).unwrap();
        // Twice `WAKE_BYTES` of lines, in a frame that hangs before its
        // flush.
        let line = format!("[W32] {}", "x".repeat(57));
        for _ in 0..2 * WAKE_BYTES / 64 {
            log.write_line(&line);
        }
        let start = Instant::now();
        let mut len = 0;
        while len < WAKE_BYTES as u64 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
            len = fs::metadata(&path).unwrap().len();
        }
        drop(log);
        fs::remove_file(&path).unwrap();
        assert!(len >= WAKE_BYTES as u64, "{len} bytes written");
    }

    #[test]
    fn a_full_queue_waits_for_the_disk() {
        let path = temp_path("full-queue");
        let log = LogFile::create(&path).unwrap();
        // 3 MB of lines, three times what the queue holds.
        let (returned, log) = act_while_the_disk_waits(log, Duration::from_millis(500), |log| {
            for i in 0..30_000 {
                log.write_line(&format!("[W32] {i:05} {}", "x".repeat(88)));
            }
        });
        assert!(!returned, "the queue grew past its limit");
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        // Every line, in order.
        assert_eq!(text.lines().count(), 30_001);
        let numbers: Vec<&str> = text.lines().skip(1).map(|l| &l[6..11]).collect();
        assert!(numbers.windows(2).all(|w| w[0] < w[1]), "out of order");
    }

    #[test]
    fn the_queued_lines_are_written_in_order_when_the_log_closes() {
        let path = temp_path("close");
        let mut log = LogFile::create(&path).unwrap();
        log.write_line("[DOS] one");
        log.flush_soon();
        log.write_line("[DOS] two");
        log.flush();
        log.write_line("[DOS] three");
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(
            text.ends_with("\n[DOS] one\n[DOS] two\n[DOS] three\n"),
            "{text}"
        );
    }

    #[test]
    fn a_full_log_keeps_its_head_and_its_latest_lines() {
        let path = temp_path("rolling");
        let limit = 4000;
        let mut log = Lines::new(open(&path).unwrap(), limit);
        let lines: Vec<String> = (0..2000).map(|i| format!("line {i:04}")).collect();
        for line in &lines {
            log.write_line(line);
            assert!(log.written <= limit);
        }
        let text = text(log, &path);
        assert!(text.len() as u64 <= limit, "{}", text.len());
        let kept: Vec<&str> = text.lines().collect();
        // The head: the lines up to a quarter of the limit, 10 bytes each.
        assert_eq!(kept[..100], lines[..100]);
        let note = kept[100];
        assert!(
            note.starts_with("[LOG] ") && note.contains(" bytes of lines left out"),
            "{note}"
        );
        // Then the latest lines, one after the other up to the last.
        let tail = &kept[101..];
        assert!(tail.len() > 100, "{}", tail.len());
        assert_eq!(tail[..], lines[lines.len() - tail.len()..]);
        // The note counts the bytes of the lines between them.
        let dropped: u64 = note[6..].split(' ').next().unwrap().parse().unwrap();
        assert_eq!(dropped, (lines.len() - 100 - tail.len()) as u64 * 10);
    }

    #[test]
    fn a_line_longer_than_a_cut_makes_room_for_is_left_out() {
        let path = temp_path("long");
        let mut log = Lines::new(open(&path).unwrap(), 1000);
        for i in 0..30 {
            log.write_line(&format!("line {i:04}"));
        }
        log.write_line(&"x".repeat(2000));
        log.write_line("after");
        let text = text(log, &path);
        assert!(!text.contains("xxx"), "{text}");
        assert!(text.ends_with("line 0029\nafter\n"), "{text}");
    }

    #[test]
    fn a_log_too_small_to_cut_leaves_out_what_does_not_fit() {
        let path = temp_path("small");
        let mut log = Lines::new(open(&path).unwrap(), 10);
        log.write_line("12345");
        log.write_line("67890");
        log.write_line("abc");
        assert_eq!(text(log, &path), "12345\nabc\n");
    }
}
