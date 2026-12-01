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

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

mod crash;

pub use crash::{REPORT_URL, report_text, set_dialog as set_crash_dialog};

pub const FILE_NAME: &str = "rust-dos.log";
/// Size limit of the log file.
pub const MAX_BYTES: u64 = 64 << 20;

const STOPPED: &str = "[LOG] The log file can't be cut down, not logging more";

/// `<config dir>/rust-dos/rust-dos.log`, e.g.
/// `~/.config/rust-dos/rust-dos.log` on Linux.
pub fn default_path() -> Option<PathBuf> {
    crate::config::user_dir().map(|d| d.join(FILE_NAME))
}

/// The log file. Its lines are behind a lock that a crash can take too
/// (`report_crashes`), to write out the lines buffered before it and
/// then its reason.
pub struct LogFile {
    lines: Arc<Mutex<Lines>>,
    path: PathBuf,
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
        Ok(LogFile {
            lines: Arc::new(Mutex::new(lines)),
            path: path.to_path_buf(),
        })
    }

    pub fn write_line(&mut self, line: &str) {
        lock(&self.lines).write_line(line);
    }

    pub fn flush(&mut self) {
        lock(&self.lines).flush();
    }

    /// Have a crash write its reason to this log: a panic's message and
    /// where it happened, and on Windows an exception's code and the
    /// module it happened in, such as a graphics driver's. Without this
    /// the log of a run that crashed ends at the last line it flushed,
    /// and the reason, if any was printed, went to a console window that
    /// closed with the program.
    pub fn report_crashes(&self) {
        crash::report_to(Arc::downgrade(&self.lines), self.path.clone());
    }
}

/// The lines, also after a panic while they were locked: a log line is
/// worth more than what the panic left half written.
fn lock(lines: &Mutex<Lines>) -> std::sync::MutexGuard<'_, Lines> {
    lines
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
    /// for the disk (its lines are held, as a write that waits for a slow
    /// or busy disk holds them): whether `act` came back within a few
    /// seconds, and the log, once the file is free again.
    fn act_while_the_disk_waits(log: LogFile, act: fn(&mut LogFile)) -> (bool, LogFile) {
        use std::sync::mpsc;
        use std::time::Duration;
        let (done, came_back) = mpsc::channel();
        let file = Arc::clone(&log.lines);
        let held = lock(&file);
        let emulation = std::thread::spawn(move || {
            let mut log = log;
            act(&mut log);
            let _ = done.send(());
            log
        });
        let returned = came_back.recv_timeout(Duration::from_secs(3)).is_ok();
        drop(held);
        (returned, emulation.join().unwrap())
    }

    #[test]
    fn logging_does_not_wait_for_the_disk() {
        let path = temp_path("busy-disk");
        let log = LogFile::create(&path).unwrap();
        // More than a buffer's worth, as a program whose calls are logged
        // every second gives.
        let (returned, log) = act_while_the_disk_waits(log, |log| {
            for i in 0..2000 {
                log.write_line(&format!("[W32] 0041E8D1: USER32.PeekMessageA x{i} more in 1.0 s"));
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
